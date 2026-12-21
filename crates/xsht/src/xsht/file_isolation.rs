//! Linux opt-in file workers. Discovery, test execution and the outer ledger
//! stay in the native test runner. This adapter owns only process lifetimes
//! and the private receipt/admission channel.

use super::{
    CASE_FINISHED, CASE_STARTED, CaseLifecycle, RUN_FINISHED, RUN_STARTED,
    TestCase, TestOptions, TestOutcome, TestOutcomeKind, TestRunEvent,
    TestTerminal, default_test_jobs, format_test_duration, json_string,
};
use rustix::io::Errno;
use rustix::process::{self, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use xsh::host::json::{self, Value};
use xsh::process::cancellation_requested_signal;

const POLL: Duration = Duration::from_millis(4);
const STARTUP: Duration = Duration::from_secs(30);
const GRACE: Duration = Duration::from_secs(2);
const CAPTURE_CAP: usize = 64 * 1024;
const RECORD_CAP: usize = 1024 * 1024;
const SOCKET: &str = "events.sock";
const IDS: &str = "ids.json";
const WORKER_PID: &str = "worker.pid";
const ADMITTED: u8 = 1;

pub(super) fn bounded_output(bytes: &[u8]) -> String {
    let mut output = String::from_utf8_lossy(&bytes[..bytes.len().min(CAPTURE_CAP)]).into_owned();
    if bytes.len() > CAPTURE_CAP { output.push_str("\n[isolated worker output truncated]\n"); }
    output
}

pub(super) fn connect_worker(path: &Path) -> Result<UnixStream, String> {
    let stream = UnixStream::connect(path).map_err(|error| format!("cannot connect file worker: {error}"))?;
    stream.set_read_timeout(Some(STARTUP)).map_err(|error| error.to_string())?;
    stream.set_write_timeout(Some(STARTUP)).map_err(|error| error.to_string())?;
    Ok(stream)
}

pub(super) fn write_receipt(stream: &mut UnixStream, value: &Value) -> Result<(), String> {
    let record = json::encode(value)?;
    if record.len() >= RECORD_CAP { return Err("file worker receipt exceeds its record limit".into()); }
    stream.write_all(record.as_bytes()).and_then(|()| stream.write_all(b"\n"))
        .map_err(|error| format!("cannot write file worker receipt: {error}"))
}

pub(super) fn expect_admission(stream: &mut UnixStream) -> Result<(), String> {
    let mut permit = [0];
    stream.read_exact(&mut permit).map_err(|error| format!("file worker admission stopped: {error}"))?;
    if permit == [ADMITTED] { Ok(()) } else { Err("invalid file worker admission".into()) }
}

fn native_files(cases: &[TestCase]) -> BTreeSet<&str> {
    cases.iter().filter_map(|case| match case {
        TestCase::Native(case) => Some(case.file.as_str()),
        TestCase::Invalid { .. } => None,
    }).collect()
}

pub(super) fn worker_count(options: &TestOptions, cases: &[TestCase]) -> usize {
    options.jobs.unwrap_or_else(default_test_jobs).min(32).min(native_files(cases).len())
}

struct FileReceipt {
    states: BTreeMap<String, CaseLifecycle>,
    run: Option<String>,
    final_status: Option<(u8, Option<String>)>,
    settling: bool,
    observed_failure: bool,
}

enum Event {
    Admit(String),
    Finished(String, TestOutcome),
    Other,
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value.get(field).and_then(|value| value.as_str()).ok_or_else(|| format!("missing receipt text field {field}"))
}

fn number(value: &Value, field: &str) -> Result<u64, String> {
    value.get(field).and_then(|value| value.as_u64()).ok_or_else(|| format!("missing receipt integer field {field}"))
}

impl FileReceipt {
    fn new(ids: Vec<String>) -> Self {
        Self {
            states: ids.into_iter().map(|id| (id, CaseLifecycle::Pending)).collect(),
            run: None, final_status: None, settling: false, observed_failure: false,
        }
    }

    fn record(&mut self, line: &[u8], timeout: Duration) -> Result<Event, String> {
        let line = std::str::from_utf8(line).map_err(|error| error.to_string())?;
        let record = json::parse(line)?;
        // This is an internal canonical stream. Round-tripping prevents
        // admitting a decoder-normalized record with duplicated JSON keys.
        if json::encode(&record)? != line { return Err("noncanonical file worker receipt".into()); }
        if number(&record, "schema")? != 1 || self.final_status.is_some() {
            return Err("unknown schema or extra record after final file worker receipt".into());
        }
        let run = text(&record, "run_id")?;
        let event = text(&record, "event")?;
        if event == RUN_STARTED {
            let selected = record.get("selected").and_then(|value| value.as_seq()).ok_or("missing file worker selection")?;
            if self.run.is_some() || run.is_empty() || number(&record, "workers")? != 1
                || !selected.iter().map(|value| value.as_str()).eq(self.states.keys().map(|id| Some(id.as_str())))
            {
                return Err("file worker selection disagrees with the parent".into());
            }
            self.run = Some(run.to_owned());
            return Ok(Event::Other);
        }
        if self.run.as_deref() != Some(run) { return Err("unexpected file worker run identity".into()); }
        match event {
            CASE_STARTED => {
                if self.settling || number(&record, "worker")? != 0
                    || self.states.values().any(|state| matches!(state, CaseLifecycle::Running))
                {
                    return Err("file worker admitted multiple cases at once".into());
                }
                number(&record, "start_offset_ns")?;
                let id = text(&record, "case_id")?;
                let state = self.states.get_mut(id).ok_or("file worker admitted an unselected case")?;
                if !matches!(state, CaseLifecycle::Pending) { return Err("duplicate file worker admission".into()); }
                *state = CaseLifecycle::Running;
                Ok(Event::Admit(id.to_owned()))
            }
            CASE_FINISHED => self.finish_case(&record, timeout),
            RUN_FINISHED => self.finish_run(&record),
            _ => Err("unknown file worker receipt event".into()),
        }
    }

    fn finish_case(&mut self, record: &Value, timeout: Duration) -> Result<Event, String> {
        let id = text(record, "case_id")?;
        let name = text(record, "outcome")?;
        let state = self.states.get_mut(id).ok_or("file worker finished an unselected case")?;
        let terminal = TestTerminal::ALL.into_iter().find(|terminal| terminal.name() == name)
            .ok_or("unknown file worker case outcome")?;
        if if terminal == TestTerminal::NotExecuted { !matches!(state, CaseLifecycle::Pending) }
           else { !matches!(state, CaseLifecycle::Running) }
        {
            return Err("file worker case finished out of order".into());
        }
        let reason = record.get("reason").ok_or("file worker did not provide a case reason")?;
        let duration = Duration::from_nanos(number(record, "duration_ns")?);
        let kind = if reason.is_null() && terminal == TestTerminal::Passed {
            Some(TestOutcomeKind::Passed)
        } else {
            let detail = text(reason, "detail")?;
            match (terminal, text(reason, "kind")?) {
                (TestTerminal::Failed, "test_failure") => Some(TestOutcomeKind::Failed(detail.to_owned())),
                (TestTerminal::Skipped, "test_skip") => Some(TestOutcomeKind::Skipped(detail.to_owned())),
                (TestTerminal::Cancelled, "cancellation") => Some(TestOutcomeKind::Cancelled(detail.to_owned())),
                (TestTerminal::TimedOut, "timeout") if text(reason, "limit")? == format_test_duration(timeout) =>
                    Some(TestOutcomeKind::TimedOut { limit: timeout, detail: detail.to_owned() }),
                (TestTerminal::NotExecuted, "not_admitted") | (TestTerminal::Failed, "missing_result") if duration.is_zero() => None,
                _ => return Err("file worker case reason disagrees with its outcome".into()),
            }
        };
        let event = if let Some(kind) = kind {
            self.observed_failure |= matches!(kind, TestOutcomeKind::Failed(_) | TestOutcomeKind::TimedOut { .. });
            Event::Finished(id.to_owned(), TestOutcome {
                kind, duration,
                stdout: text(record, "captured_stdout")?.as_bytes().to_vec(),
                stderr: text(record, "captured_stderr")?.as_bytes().to_vec(),
                coverage_trace: None, cleanup_error: None,
            })
        } else { self.settling = true; Event::Other };
        *state = CaseLifecycle::Finished(terminal);
        Ok(event)
    }

    fn finish_run(&mut self, record: &Value) -> Result<Event, String> {
        let len = self.states.len() as u64;
        if number(record, "selected")? != len || number(record, "completed")? != len {
            return Err("invalid file worker summary denominator".into());
        }
        let mut counts = [0u64; 6];
        for state in self.states.values() {
            let CaseLifecycle::Finished(terminal) = state else {
                return Err("file worker summary has incomplete cases".into());
            };
            counts[*terminal as usize] += 1;
        }
        let reported = record.get("counts").ok_or("missing file worker summary counts")?;
        for (terminal, expected) in TestTerminal::ALL.into_iter().zip(counts) {
            if number(reported, terminal.name())? != expected { return Err("file worker summary counts disagree".into()); }
        }
        number(record, "duration_ns")?;
        let status = u8::try_from(number(record, "status")?).map_err(|error| error.to_string())?;
        let reason = record.get("reason").ok_or("missing file worker summary reason")?;
        let (reason_kind, reason_detail) = if reason.is_null() { (None, None) } else {
            (Some(text(reason, "kind")?), Some(text(reason, "detail")?.to_owned()))
        };
        let skipped = counts[TestTerminal::Skipped as usize];
        let all_pass_or_skip = counts[TestTerminal::Passed as usize] + skipped == len;
        match (status, reason_kind) {
            (0, None) if counts[TestTerminal::Passed as usize] == len => {}
            (1, None | Some("cleanup_failure" | "runner_failure")) if self.observed_failure => {}
            (2, None) if all_pass_or_skip && skipped > 0 => {}
            (2, Some("cleanup_failure" | "runner_failure")) if !self.observed_failure => {}
            (130, Some("cancellation")) => {}
            _ => return Err("file worker exit policy disagrees with its receipt".into()),
        }
        self.final_status = Some((status, reason_detail));
        Ok(Event::Other)
    }

    fn check_exit(&self, status: ExitStatus, cancelled: bool) -> Result<(), String> {
        let Some((expected, reason)) = &self.final_status else {
            return Err(format!("file worker exited without a complete receipt ({status})"));
        };
        if status.code() != Some(i32::from(*expected)) {
            return Err(format!("file worker exit disagrees with its receipt ({status}, receipt {expected})"));
        }
        if *expected == 130 && !cancelled { return Err("file worker was cancelled independently".into()); }
        if let Some(reason) = reason && *expected != 130 { return Err(reason.clone()); }
        Ok(())
    }
}

struct FileWorker {
    file: String,
    child: Child,
    pidfd: OwnedFd,
    directory: Option<TempDir>,
    listener: UnixListener,
    stream: Option<UnixStream>,
    pending: Vec<u8>,
    receipt: FileReceipt,
    stop: bool,
    eof: bool,
    bound: Instant,
}

impl FileWorker {
    fn start(file: String, ids: Vec<String>, timeout: Duration) -> Result<Self, String> {
        let directory = tempfile::Builder::new().prefix("xsht-file-").tempdir()
            .map_err(|error| format!("cannot create private file worker directory: {error}"))?;
        let selection = json::encode(&ids.iter().cloned().map(json_string).collect())?;
        if selection.len() as u64 > super::EXACT_IDS_FILE_MAX_BYTES {
            return Err("isolated file selection exceeds the exact ID limit".into());
        }
        fs::write(directory.path().join(IDS), selection).map_err(|error| error.to_string())?;
        let listener = UnixListener::bind(directory.path().join(SOCKET)).map_err(|error| format!("cannot bind file worker receipt socket: {error}"))?;
        listener.set_nonblocking(true).map_err(|error| error.to_string())?;
        let bound = file_deadline(timeout, ids.len())?.checked_add(GRACE * 4)
            .ok_or("file worker supervisor bound is too large")?;
        let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
            .arg("__test-file-supervisor").arg(directory.path()).arg(format!("{}ms", timeout.as_millis()))
            .arg(process::getpid().as_raw_nonzero().to_string())
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn().map_err(|error| format!("cannot start file supervisor: {error}"))?;
        let pidfd = match child_pidfd(&child) {
            Ok(pidfd) => pidfd,
            Err(error) => { let _ = child.kill(); let _ = child.wait(); return Err(error); }
        };
        Ok(Self {
            file, child, pidfd, directory: Some(directory), listener, stream: None,
            pending: Vec::new(), receipt: FileReceipt::new(ids), stop: false, eof: false, bound,
        })
    }

    fn stop(&mut self) {
        if !self.stop {
            self.stop = true;
            let _ = process::pidfd_send_signal(&self.pidfd, Signal::TERM);
        }
    }

    fn drain(&mut self, slot: usize, timeout: Duration, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> Result<(), String> {
        if self.eof { return Ok(()); }
        if self.stream.is_none() {
            // The supervisor publishes its owned worker only after pinning
            // it. SO_PEERCRED binds the receipt channel to that worker.
            let Some(directory) = &self.directory else { return Err("missing file worker directory".into()); };
            let expected = match fs::read_to_string(directory.path().join(WORKER_PID)) {
                Ok(text) => text.parse::<i32>().ok().and_then(Pid::from_raw).ok_or("invalid supervisor worker identity")?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error.to_string()),
            };
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let peer = rustix::net::sockopt::socket_peercred(&stream).map_err(|error| error.to_string())?;
                    if peer.pid != expected { return Err("file worker connected with a different process identity".into()); }
                    stream.set_nonblocking(true).map_err(|error| error.to_string())?;
                    self.stream = Some(stream);
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) => return Err(error.to_string()),
            }
        }
        let stream = self.stream.as_mut().unwrap();
        let mut chunk = [0u8; 8192];
        // Give another file a chance to progress even during sustained output.
        for _ in 0..16 {
            let n = match stream.read(&mut chunk) {
                Ok(0) => { self.eof = true; break; }
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.to_string()),
            };
            self.pending.extend_from_slice(&chunk[..n]);
            let mut start = 0;
            for (end, byte) in self.pending.iter().enumerate() {
                if *byte != b'\n' { continue; }
                if end - start >= RECORD_CAP { return Err("file worker receipt exceeds its record limit".into()); }
                match self.receipt.record(&self.pending[start..end], timeout)? {
                    Event::Admit(id) => {
                        if !self.stop && cancellation_requested_signal().is_none() && on_event(TestRunEvent::Started(id, slot, Instant::now())) {
                            stream.write_all(&[ADMITTED]).map_err(|error| error.to_string())?;
                        } else { self.stop = true; let _ = process::pidfd_send_signal(&self.pidfd, Signal::TERM); }
                    }
                    Event::Finished(id, outcome) => {
                        if !on_event(TestRunEvent::Finished(id, outcome)) && !self.stop {
                            self.stop = true;
                            let _ = process::pidfd_send_signal(&self.pidfd, Signal::TERM);
                        }
                    }
                    Event::Other => {}
                }
                start = end + 1;
            }
            self.pending.drain(..start);
            if self.pending.len() >= RECORD_CAP { return Err("file worker sent too much data for one receipt".into()); }
        }
        if self.eof && !self.pending.is_empty() { return Err("file worker receipt ended mid-record".into()); }
        Ok(())
    }

    fn finish(mut self, status: ExitStatus, cancelled: bool) -> Result<(), String> {
        let result = self.receipt.check_exit(status, cancelled);
        self.stream.take();
        let cleanup = self.directory.take().ok_or("missing file worker directory")?
            .close().map_err(|error| format!("cannot remove file worker directory: {error}"));
        result.and(cleanup)
    }
}

impl Drop for FileWorker {
    fn drop(&mut self) {
        if self.directory.is_some() { self.stop(); }
    }
}

pub(super) fn run_files(cases: Vec<TestCase>, options: &TestOptions, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> Result<(), String> {
    let timeout = options.timeout.ok_or("file isolation requires a finite case timeout")?;
    let slots = worker_count(options, &cases);
    let mut files = BTreeMap::<String, Vec<String>>::new();
    for case in cases {
        let TestCase::Native(case) = case else { return Err("invalid case reached file isolation".into()); };
        files.entry(case.file).or_default().push(case.id);
    }
    // Check the platform before starting a test. Never degrade to a group
    // signal or the in-process runner if ownership cannot be established.
    let _ = children()?;
    let _ = process::pidfd_open(process::getpid(), PidfdFlags::empty()).map_err(|error| format!("file isolation needs pidfds: {error}"))?;
    let mut pending = files.into_iter();
    let mut active: Vec<Option<FileWorker>> = (0..slots).map(|_| None).collect();
    let mut failure = None;
    loop {
        let cancelled = cancellation_requested_signal().is_some();
        let mut busy = false;
        for (slot, active) in active.iter_mut().enumerate() {
            if let Some(worker) = active {
                if cancelled { worker.stop(); }
                if let Err(error) = worker.drain(slot, timeout, on_event) {
                    failure.get_or_insert_with(|| format!("{}: {error}", worker.file));
                    worker.stop();
                    worker.stream.take();
                    worker.eof = true;
                }
                match worker.child.try_wait() {
                    Ok(Some(status)) => {
                        let file = worker.file.clone();
                        // The supervisor has waited for the evaluator and its
                        // descendants. Drain the socket to EOF before reducing.
                        if let Err(error) = worker.drain(slot, timeout, on_event) {
                            failure.get_or_insert_with(|| format!("{file}: {error}"));
                        }
                        if worker.stream.is_some() && !worker.eof {
                            busy = true;
                            continue;
                        }
                        if let Err(error) = active.take().unwrap().finish(status, cancelled) && !cancelled {
                            failure.get_or_insert_with(|| format!("{file}: {error}"));
                        }
                    }
                    Ok(None) if Instant::now() >= worker.bound => {
                        failure.get_or_insert_with(|| format!("{}: file supervisor failed to drain before its bound", worker.file));
                        // Do not kill a supervisor that may still own
                        // descendants. Request cleanup and fail this scope.
                        active.take();
                    }
                    Ok(None) => { busy = true; continue; }
                    Err(error) => {
                        worker.stop();
                        failure.get_or_insert_with(|| format!("cannot wait for file worker {}: {error}", worker.file));
                        // Child ownership is no longer observable; do not
                        // admit additional work or report a completed scope.
                        return Err(failure.unwrap());
                    }
                }
            }
            if !cancelled && let Some((file, ids)) = pending.next() {
                busy = true;
                match FileWorker::start(file, ids, timeout) {
                    Ok(worker) => *active = Some(worker),
                    Err(error) => { failure.get_or_insert(error); }
                }
            }
        }
        if !busy { break; }
        std::thread::sleep(POLL);
    }
    failure.map_or(Ok(()), Err)
}

fn child_pidfd(child: &Child) -> Result<OwnedFd, String> {
    let pid = i32::try_from(child.id()).ok().and_then(Pid::from_raw).ok_or("invalid file worker PID")?;
    process::pidfd_open(pid, PidfdFlags::empty()).map_err(|error| format!("cannot pin file worker PID: {error}"))
}

fn children() -> Result<Vec<Pid>, String> {
    fs::read_to_string("/proc/thread-self/children")
        .map_err(|error| format!("file isolation requires procfs child metadata: {error}"))?
        .split_ascii_whitespace().map(|part| {
            part.parse::<i32>().ok().and_then(Pid::from_raw).ok_or_else(|| "invalid procfs child PID".to_owned())
        }).collect()
}

fn stop_adopted_children(deadline: Instant) -> Result<(), String> {
    loop {
        match process::waitid(WaitId::All, WaitIdOptions::NOHANG | WaitIdOptions::EXITED) {
            Err(Errno::CHILD) => return Ok(()),
            Ok(Some(_)) | Err(Errno::INTR) => continue,
            Ok(None) => {}
            Err(error) => return Err(format!("cannot reap isolated file descendants: {error}")),
        }
        if Instant::now() >= deadline { return Err("timed out reaping isolated file descendants".into()); }
        for child in children()? {
            let fd = match process::pidfd_open(child, PidfdFlags::empty()) {
                Ok(fd) => fd,
                Err(Errno::SRCH) => continue,
                Err(error) => return Err(format!("cannot pin an adopted file descendant: {error}")),
            };
            // The process snapshot is advisory. The pinned process must
            // still be waitable by this private single-worker supervisor.
            match process::waitid(WaitId::PidFd(fd.as_fd()), WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT | WaitIdOptions::EXITED) {
                Ok(None) => match process::pidfd_send_signal(&fd, Signal::KILL) {
                    Ok(()) | Err(Errno::SRCH) => {}
                    Err(error) => return Err(format!("cannot stop an adopted file descendant: {error}")),
                },
                Ok(Some(_)) | Err(Errno::CHILD | Errno::INTR) => {}
                Err(error) => return Err(format!("cannot verify an adopted file descendant: {error}")),
            }
        }
        std::thread::sleep(POLL);
    }
}

fn file_deadline(timeout: Duration, count: usize) -> Result<Instant, String> {
    let count = u32::try_from(count).map_err(|error| error.to_string())?;
    let allotted = timeout.checked_mul(count).and_then(|limit| limit.checked_add(STARTUP))
        .ok_or("file worker deadline is too large")?;
    Instant::now().checked_add(allotted).ok_or_else(|| "file worker deadline is too large".into())
}

pub(crate) fn supervise_test_file(directory: &Path, timeout: Duration, parent: Pid) -> Result<u8, String> {
    if process::getppid() != Some(parent) { return Err("file supervisor lost its parent".into()); }
    process::set_child_subreaper(Some(Pid::INIT)).map_err(|error| format!("cannot own isolated file descendants: {error}"))?;
    let _ = children()?;
    let selection = super::read_exact_ids_file(&directory.join(IDS))?;
    let parsed = json::parse(&selection)?;
    let count = parsed.as_seq().ok_or("invalid file worker selection")?.len();
    let deadline = file_deadline(timeout, count)?;

    let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
        .arg("__test-file-worker").arg(directory.join(SOCKET))
        .args(["--exact-ids-file"]).arg(directory.join(IDS))
        .args(["--timeout", &format!("{}ms", timeout.as_millis()), "--jobs", "1"])
        .env("TMPDIR", directory)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|error| format!("cannot start isolated native test file: {error}"))?;
    let pidfd = match child_pidfd(&child) {
        Ok(fd) => fd,
        Err(error) => { let _ = child.kill(); let _ = child.wait(); return Err(error); }
    };
    let marker = directory.join("worker.pid.new");
    if let Err(error) = fs::write(&marker, child.id().to_string()).and_then(|()| fs::rename(marker, directory.join(WORKER_PID))) {
        let _ = child.kill();
        let _ = child.wait();
        let _ = stop_adopted_children(Instant::now() + GRACE);
        return Err(format!("cannot publish file worker identity: {error}"));
    }
    let mut stopping = None;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? { break status; }
        if Instant::now() >= deadline || cancellation_requested_signal().is_some() || process::getppid() != Some(parent) {
            let now = Instant::now();
            match stopping {
                None => {
                    let _ = process::pidfd_send_signal(&pidfd, Signal::TERM);
                    stopping = Some(now);
                }
                Some(since) if now.duration_since(since) >= GRACE => {
                    let _ = process::pidfd_send_signal(&pidfd, Signal::KILL);
                    if now.duration_since(since) >= GRACE * 2 { return Err("isolated file worker did not stop".into()); }
                }
                Some(_) => {}
            }
        }
        std::thread::sleep(POLL);
    };
    stop_adopted_children(Instant::now() + GRACE)?;
    if Instant::now() >= deadline { return Err("isolated file worker exceeded its deadline".into()); }
    let status = status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
    u8::try_from(status).map_err(|error| error.to_string())
}
