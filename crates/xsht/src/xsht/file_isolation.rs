//! Linux opt-in file workers. Discovery, test execution and the outer ledger
//! stay in the native test runner. This adapter owns only process lifetimes
//! and the private receipt/admission channel.

use super::{
    CASE_FINISHED, CASE_STARTED, CaseLifecycle, RUN_FINISHED, RUN_STARTED,
    TestCase, TestOptions, TestOutcome, TestOutcomeKind, TestRunEvent,
    TestTerminal, default_test_jobs, format_test_duration, json_number, json_string, test_event_record,
};
use rustix::io::Errno;
use rustix::process::{self, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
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
// The native run ID is a u32 process ID, '-', and a u128 nanosecond count.
// A same-width decimal fixture bounds the actual serialization exactly.
const MAX_RUN_ID: &str = "4294967295-340282366920938463463374607431768211455";
const SUPERVISOR_RUNNER_FAILURE: u8 = 125;
const SUPERVISOR_CLEANUP_FAILURE: u8 = 126;

#[derive(Default)]
pub(super) struct FileResults {
    pub(super) runner: Option<String>,
    pub(super) cleanup: Option<String>,
}

pub(crate) enum FileProblem {
    Runner(String),
    Cleanup(String),
}

impl FileProblem {
    pub(crate) fn detail(&self) -> &str {
        match self { Self::Runner(detail) | Self::Cleanup(detail) => detail }
    }

    pub(crate) fn exit_code(&self) -> u8 {
        match self { Self::Runner(_) => SUPERVISOR_RUNNER_FAILURE, Self::Cleanup(_) => SUPERVISOR_CLEANUP_FAILURE }
    }
}

impl From<String> for FileProblem {
    fn from(detail: String) -> Self { Self::Runner(detail) }
}

impl From<&str> for FileProblem {
    fn from(detail: &str) -> Self { Self::Runner(detail.to_owned()) }
}

impl FileResults {
    fn record(&mut self, file: &str, error: FileProblem) {
        let slot = match &error { FileProblem::Runner(_) => &mut self.runner, FileProblem::Cleanup(_) => &mut self.cleanup };
        slot.get_or_insert_with(|| format!("{file}: {}", error.detail()));
    }
}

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
    let mut frame = record.into_bytes();
    frame.push(b'\n');
    stream.write_all(&frame).map_err(|error| format!("cannot write file worker receipt: {error}"))
}

pub(super) fn expect_admission(stream: &mut UnixStream) -> Result<(), String> {
    let mut permit = [0];
    stream.read_exact(&mut permit).map_err(|error| format!("file worker admission stopped: {error}"))?;
    if permit == [ADMITTED] { Ok(()) } else { Err("invalid file worker admission".into()) }
}

fn encode_selection(ids: &[String]) -> Result<String, String> {
    let selected: Value = ids.iter().cloned().map(json_string).collect();
    let encoded = json::encode(&selected)?;
    if encoded.len() as u64 > super::EXACT_IDS_FILE_MAX_BYTES {
        return Err("isolated file selection exceeds the exact ID limit".into());
    }
    let started = test_event_record(MAX_RUN_ID, RUN_STARTED, [
        ("selected", selected),
        ("workers", json_number(1)),
    ]);
    if json::encode(&started)?.len() >= RECORD_CAP {
        return Err("isolated file selection exceeds the private start receipt limit".into());
    }
    Ok(encoded)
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
    final_status: Option<(u8, Option<FileProblem>)>,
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

    fn record(&mut self, line: &[u8]) -> Result<Event, String> {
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
            CASE_FINISHED => self.finish_case(&record),
            RUN_FINISHED => self.finish_run(&record),
            _ => Err("unknown file worker receipt event".into()),
        }
    }

    fn finish_case(&mut self, record: &Value) -> Result<Event, String> {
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
                (TestTerminal::TimedOut, "timeout") => {
                    let seconds = number(record, "limit_seconds")?;
                    let nanos = u32::try_from(number(record, "limit_subsec_nanos")?).map_err(|error| error.to_string())?;
                    if nanos >= 1_000_000_000 { return Err("file worker timeout nanoseconds are out of range".into()); }
                    let limit = Duration::new(seconds, nanos);
                    if text(reason, "limit")? != format_test_duration(limit) {
                        return Err("file worker timeout disagrees with its typed duration".into());
                    }
                    Some(TestOutcomeKind::TimedOut { limit, detail: detail.to_owned() })
                }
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
        let problem = reason_detail.map(|detail| {
            if reason_kind == Some("cleanup_failure") { FileProblem::Cleanup(detail) }
            else { FileProblem::Runner(detail) }
        });
        self.final_status = Some((status, problem));
        Ok(Event::Other)
    }

    fn check_exit(&mut self, status: ExitStatus, cancelled: bool) -> Result<(), FileProblem> {
        if status.code() == Some(i32::from(SUPERVISOR_CLEANUP_FAILURE)) {
            return Err(FileProblem::Cleanup("file supervisor could not verify process-family cleanup".into()));
        }
        let Some((expected, reason)) = self.final_status.take() else {
            return Err(FileProblem::Runner(format!("file worker exited without a complete receipt ({status})")));
        };
        if status.code() != Some(i32::from(expected)) {
            return Err(FileProblem::Runner(format!("file worker exit disagrees with its receipt ({status}, receipt {expected})")));
        }
        if expected == 130 && !cancelled { return Err(FileProblem::Runner("file worker was cancelled independently".into())); }
        if let Some(reason) = reason && expected != 130 { return Err(reason); }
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
    deadline: Instant,
    drain_deadline: Option<Instant>,
    reaped: Option<ExitStatus>,
}

impl FileWorker {
    fn start(file: String, ids: Vec<String>, selection: String, timeout: Duration) -> Result<Self, FileProblem> {
        let directory = tempfile::Builder::new().prefix("xsht-file-").tempdir()
            .map_err(|error| format!("cannot create private file worker directory: {error}"))?;
        fs::write(directory.path().join(IDS), selection).map_err(|error| error.to_string())?;
        let listener = UnixListener::bind(directory.path().join(SOCKET)).map_err(|error| format!("cannot bind file worker receipt socket: {error}"))?;
        listener.set_nonblocking(true).map_err(|error| error.to_string())?;
        let deadline = file_deadline(timeout, ids.len())?;
        let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
            .arg("__test-file-supervisor").arg(directory.path()).arg(format!("{}ms", timeout.as_millis()))
            .arg(process::getpid().as_raw_nonzero().to_string())
            // The outer CLI owns terminal cancellation. Keep a foreground
            // interrupt from reaching both the supervisor and evaluator
            // before the supervisor can forward its single PIDFD signal.
            .process_group(0)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn().map_err(|error| format!("cannot start file supervisor: {error}"))?;
        let pidfd = match child_pidfd(&child) {
            Ok(pidfd) => pidfd,
            Err(error) => {
                // No permit can have been sent. Close the listener and
                // give the owned supervisor a chance to drain, even though
                // it could not be pinned for ordinary operation.
                drop(listener);
                if let Err(cleanup) = stop_unadmitted(&mut child, false) {
                    let retained = directory.keep();
                    return Err(FileProblem::Cleanup(format!("{error}; {cleanup}; retained {}", retained.display())));
                }
                return Err(FileProblem::Runner(error));
            }
        };
        Ok(Self {
            file, child, pidfd, directory: Some(directory), listener, stream: None,
            pending: Vec::new(), receipt: FileReceipt::new(ids), stop: false, eof: false,
            deadline, drain_deadline: None, reaped: None,
        })
    }

    fn stop(&mut self) -> Result<(), FileProblem> {
        if self.stop || self.reaped.is_some() { return Ok(()); }
        self.stop = true;
        self.drain_deadline.get_or_insert(Instant::now() + GRACE * 4);
        match process::pidfd_send_signal(&self.pidfd, Signal::TERM) {
            Ok(()) | Err(Errno::SRCH) => Ok(()),
            Err(error) => Err(FileProblem::Cleanup(format!("cannot stop owned file supervisor: {error}"))),
        }
    }

    fn drain(&mut self, slot: usize, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> Result<bool, String> {
        let mut permits_allowed = true;
        if self.eof { return Ok(true); }
        if self.stream.is_none() {
            // The supervisor publishes its owned worker only after pinning
            // it. SO_PEERCRED binds the receipt channel to that worker.
            let Some(directory) = &self.directory else { return Err("missing file worker directory".into()); };
            let expected = match fs::read_to_string(directory.path().join(WORKER_PID)) {
                Ok(text) => text.parse::<i32>().ok().and_then(Pid::from_raw).ok_or("invalid supervisor worker identity")?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
                Err(error) => return Err(error.to_string()),
            };
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let peer = rustix::net::sockopt::socket_peercred(&stream).map_err(|error| error.to_string())?;
                    if peer.pid != expected { return Err("file worker connected with a different process identity".into()); }
                    stream.set_nonblocking(true).map_err(|error| error.to_string())?;
                    self.stream = Some(stream);
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(true),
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
                match self.receipt.record(&self.pending[start..end])? {
                    Event::Admit(id) => {
                        if self.stop || self.reaped.is_some() || !permits_allowed || cancellation_requested_signal().is_some()
                            || !on_event(TestRunEvent::Started(id, slot, Instant::now()))
                        {
                            permits_allowed = false;
                        } else {
                            // An admission is one byte. write_all either
                            // transfers that byte or fails without a permit.
                            stream.write_all(&[ADMITTED]).map_err(|error| format!("cannot admit file worker case: {error}"))?;
                        }
                    }
                    Event::Finished(id, outcome) => {
                        permits_allowed &= on_event(TestRunEvent::Finished(id, outcome));
                    }
                    Event::Other => {}
                }
                start = end + 1;
            }
            self.pending.drain(..start);
            if self.pending.len() >= RECORD_CAP { return Err("file worker sent too much data for one receipt".into()); }
        }
        if self.eof && !self.pending.is_empty() { return Err("file worker receipt ended mid-record".into()); }
        Ok(permits_allowed)
    }

    fn retain_directory(&mut self) -> String {
        self.directory.take().map_or_else(
            || "file worker directory already released".into(),
            |directory| format!("retained private state at {}", directory.keep().display()),
        )
    }

    fn finish(mut self, status: ExitStatus, cancelled: bool, results: &mut FileResults) {
        if let Err(problem) = self.receipt.check_exit(status, cancelled) {
            if !cancelled || matches!(&problem, FileProblem::Cleanup(_)) {
                results.record(&self.file, problem);
            }
        }
        self.stream.take();
        if let Some(directory) = self.directory.take() {
            if status.code() == Some(i32::from(SUPERVISOR_CLEANUP_FAILURE)) {
                // Cleanup was explicitly unproven. Keep state for the
                // process family rather than deleting it under live children.
                let retained = directory.keep();
                if let Some(detail) = &mut results.cleanup {
                    detail.push_str(&format!("; retained private state at {}", retained.display()));
                }
            } else if let Err(error) = directory.close() {
                results.record(&self.file, FileProblem::Cleanup(format!("cannot remove file worker directory: {error}")));
            }
        }
    }
}

impl Drop for FileWorker {
    fn drop(&mut self) {
        if self.directory.is_some() && self.reaped.is_none() {
            let _ = self.stop();
            let _ = self.retain_directory();
        }
    }
}

struct FilePlan {
    file: String,
    ids: Vec<String>,
    selection: String,
}

fn prepare_files(cases: Vec<TestCase>) -> Result<Vec<FilePlan>, String> {
    let mut files = BTreeMap::<String, Vec<String>>::new();
    for case in cases {
        let TestCase::Native(case) = case else { return Err("invalid case reached file isolation".into()); };
        files.entry(case.file).or_default().push(case.id);
    }
    files.into_iter().map(|(file, ids)| {
        let selection = encode_selection(&ids).map_err(|error| format!("{file}: {error}"))?;
        Ok(FilePlan { file, ids, selection })
    }).collect()
}

fn check_host() -> Result<(), String> {
    let _ = children()?;
    let fd = process::pidfd_open(process::getpid(), PidfdFlags::empty())
        .map_err(|error| format!("file isolation needs pidfds: {error}"))?;
    // Waiting on ourselves cannot succeed, but ECHILD establishes that
    // the kernel accepts P_PIDFD and did not reject this wait mode.
    if !matches!(process::waitid(WaitId::PidFd(fd.as_fd()), WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT | WaitIdOptions::EXITED), Err(Errno::CHILD)) {
        return Err("file isolation needs pidfd-based child waits".into());
    }
    Ok(())
}

pub(super) fn run_files(cases: Vec<TestCase>, options: &TestOptions, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> FileResults {
    let slots = worker_count(options, &cases);
    let (timeout, mut pending) = match (options.timeout, prepare_files(cases).and_then(|files| {
        check_host()?;
        Ok(files.into_iter())
    })) {
        (Some(timeout), Ok(files)) => (timeout, files),
        (_, Err(error)) => return FileResults { runner: Some(error), cleanup: None },
        (None, Ok(_)) => return FileResults { runner: Some("file isolation requires a finite case timeout".into()), cleanup: None },
    };
    // Every file's exact selection and start receipt passed the byte limit
    // before this loop can launch the first worker.
    let mut active: Vec<Option<FileWorker>> = (0..slots).map(|_| None).collect();
    let mut results = FileResults::default();
    loop {
        let cancelled = cancellation_requested_signal().is_some();
        let mut busy = false;
        for (slot, current) in active.iter_mut().enumerate() {
            if let Some(worker) = current {
                let now = Instant::now();
                if !worker.stop && worker.reaped.is_none() && now >= worker.deadline && !cancelled {
                    results.record(&worker.file, FileProblem::Runner("isolated file exceeded the command's aggregate hard limit".into()));
                }
                if (cancelled || now >= worker.deadline) && let Err(error) = worker.stop() {
                    results.record(&worker.file, error);
                }
                let allow = match worker.drain(slot, on_event) {
                    Ok(allow) => allow,
                    Err(error) => {
                        if !cancelled { results.record(&worker.file, FileProblem::Runner(error)); }
                        worker.stream.take();
                        worker.eof = true;
                        false
                    }
                };
                if !allow && let Err(error) = worker.stop() {
                    results.record(&worker.file, error);
                }
                if worker.reaped.is_none() {
                    match worker.child.try_wait() {
                        Ok(Some(status)) => {
                            worker.reaped = Some(status);
                            worker.drain_deadline.get_or_insert(now + GRACE);
                            if let Err(error) = worker.drain(slot, on_event) {
                                if !cancelled { results.record(&worker.file, FileProblem::Runner(error)); }
                                worker.stream.take();
                                worker.eof = true;
                            }
                        }
                        Ok(None) => {}
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            results.record(&worker.file, FileProblem::Cleanup(format!("cannot observe owned file supervisor: {error}")));
                            if let Err(error) = worker.stop() { results.record(&worker.file, error); }
                        }
                    }
                }
                let expired = worker.drain_deadline.is_some_and(|bound| now >= bound);
                if let Some(status) = worker.reaped {
                    if worker.stream.is_none() || worker.eof || expired {
                        if expired && worker.stream.is_some() && !worker.eof {
                            results.record(&worker.file, FileProblem::Runner("file receipt did not reach EOF after its supervisor exited".into()));
                        }
                        current.take().unwrap().finish(status, cancelled, &mut results);
                    } else {
                        busy = true;
                        continue;
                    }
                } else if expired {
                    // try_wait was attempted above. Never kill the supervisor
                    // as an escape: it may still own unreaped descendants.
                    let retained = worker.retain_directory();
                    results.record(&worker.file, FileProblem::Cleanup(format!("owned file supervisor could not be reaped before the drain deadline; {retained}")));
                    current.take();
                } else {
                    busy = true;
                    continue;
                }
            }
            if !cancelled && let Some(FilePlan { file, ids, selection }) = pending.next() {
                busy = true;
                match FileWorker::start(file.clone(), ids, selection, timeout) {
                    Ok(worker) => *current = Some(worker),
                    Err(error) => results.record(&file, error),
                }
            }
        }
        if !busy { break; }
        std::thread::sleep(POLL);
    }
    results
}

fn stop_unadmitted(child: &mut Child, evaluator: bool) -> Result<(), String> {
    let deadline = Instant::now() + GRACE * 4;
    let mut signaled = false;
    let mut wait_error = None;
    loop {
        if Instant::now() >= deadline {
            return Err(wait_error.unwrap_or_else(|| "unadmitted owned child did not drain".into()));
        }
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                wait_error = Some(format!("cannot verify unadmitted owned child was reaped: {error}"));
                std::thread::sleep(POLL);
                continue;
            }
        }
        if !signaled {
            // This is a direct, unreaped Child with no other waiter. An
            // evaluator has received no permit yet, so it owns no test
            // descendants. A supervisor may already own the evaluator:
            // only TERM may be sent to it.
            if evaluator {
                child.kill().map_err(|error| format!("cannot stop unadmitted evaluator: {error}"))?;
            } else {
                let pid = Pid::from_child(child);
                match process::kill_process(pid, Signal::TERM) {
                    Ok(()) | Err(Errno::SRCH) => {}
                    Err(error) => return Err(format!("cannot request unadmitted supervisor cleanup: {error}")),
                }
            }
            signaled = true;
        }
        std::thread::sleep(POLL);
    }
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
        if Instant::now() >= deadline { return Err("timed out reaping isolated file descendants".into()); }
        match process::waitid(WaitId::All, WaitIdOptions::NOHANG | WaitIdOptions::EXITED) {
            Err(Errno::CHILD) => return Ok(()),
            Ok(Some(_)) | Err(Errno::INTR) => continue,
            Ok(None) => {}
            Err(error) => return Err(format!("cannot reap isolated file descendants: {error}")),
        }
        for child in children()? {
            if Instant::now() >= deadline { return Err("timed out stopping isolated file descendants".into()); }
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

pub(crate) fn supervise_test_file(directory: &Path, timeout: Duration, parent: Pid) -> Result<u8, FileProblem> {
    if process::getppid() != Some(parent) { return Err("file supervisor lost its parent".into()); }
    process::set_child_subreaper(Some(Pid::INIT)).map_err(|error| format!("cannot own isolated file descendants: {error}"))?;
    check_host()?;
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
        Err(error) => {
            stop_unadmitted(&mut child, true).map_err(FileProblem::Cleanup)?;
            return Err(FileProblem::Runner(error));
        }
    };
    let marker = directory.join("worker.pid.new");
    if let Err(error) = fs::write(&marker, child.id().to_string()).and_then(|()| fs::rename(marker, directory.join(WORKER_PID))) {
        stop_unadmitted(&mut child, true).map_err(FileProblem::Cleanup)?;
        return Err(FileProblem::Runner(format!("cannot publish file worker identity: {error}")));
    }

    let mut stopping = None;
    let mut cleanup_failure = None;
    let mut killed = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                cleanup_failure.get_or_insert_with(|| format!("cannot observe owned isolated evaluator: {error}"));
            }
        }
        let now = Instant::now();
        if cleanup_failure.is_some() || now >= deadline || cancellation_requested_signal().is_some()
            || process::getppid() != Some(parent) || stopping.is_some()
        {
            let signal = match stopping {
                None => { stopping = Some(now); Some(Signal::TERM) }
                Some(since) if now.duration_since(since) >= GRACE * 2 => {
                    return Err(FileProblem::Cleanup("owned isolated file evaluator did not drain".into()));
                }
                Some(since) if !killed && now.duration_since(since) >= GRACE => {
                    killed = true;
                    Some(Signal::KILL)
                }
                Some(_) => None,
            };
            if let Some(signal) = signal {
                match process::pidfd_send_signal(&pidfd, signal) {
                    Ok(()) | Err(Errno::SRCH) => {}
                    Err(error) => {
                        cleanup_failure.get_or_insert_with(|| format!("cannot stop owned isolated evaluator: {error}"));
                    }
                }
            }
        }
        std::thread::sleep(POLL);
    };
    stop_adopted_children(Instant::now() + GRACE).map_err(FileProblem::Cleanup)?;
    if let Some(error) = cleanup_failure { return Err(FileProblem::Cleanup(error)); }
    if Instant::now() >= deadline { return Err("isolated file worker exceeded its deadline".into()); }
    match status.code() {
        Some(code @ (0 | 1 | 2 | 130)) => Ok(u8::try_from(code).expect("known worker status fits u8")),
        _ => Err(FileProblem::Runner(format!("isolated evaluator ended without a native status ({status})"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(receipt: &mut FileReceipt, event: &'static str, fields: impl IntoIterator<Item = (&'static str, Value)>) -> Result<Event, String> {
        let record = test_event_record("fixture", event, fields);
        receipt.record(json::encode(&record)?.as_bytes())
    }

    fn admitted() -> FileReceipt {
        let id = "tests/owned::nested\nfile.xsh::case";
        let mut receipt = FileReceipt::new(vec![id.into()]);
        let _ = send(&mut receipt, RUN_STARTED, [
            ("selected", [json_string(id)].into_iter().collect()),
            ("workers", json_number(1)),
        ]).expect("admit the selected file");
        let event = send(&mut receipt, CASE_STARTED, [
            ("case_id", json_string(id)),
            ("worker", json_number(0)),
            ("start_offset_ns", json_number(0)),
        ]).expect("admit the selected test");
        assert!(matches!(event, Event::Admit(active) if active == id));
        receipt
    }

    #[test]
    fn private_receipt_preserves_shorter_typed_timeout_and_rejects_inconsistency() {
        let id = "tests/owned::nested\nfile.xsh::case";
        let mut receipt = admitted();
        let complete = |nanos| [
            ("case_id", json_string(id)),
            ("duration_ns", json_number(40_100_000)),
            ("outcome", json_string("timed_out")),
            ("reason", super::super::json_fields([
                ("kind", json_string("timeout")),
                ("detail", json_string("owned fixture")),
                ("limit", json_string("40ms")),
            ])),
            ("captured_stdout", json_string("")),
            ("captured_stderr", json_string("")),
            ("limit_seconds", json_number(0)),
            ("limit_subsec_nanos", json_number(nanos)),
        ];
        assert!(send(&mut receipt, CASE_FINISHED, complete(1_000_000_000)).is_err());
        assert!(send(&mut receipt, CASE_FINISHED, complete(50_000_000)).is_err());
        let event = send(&mut receipt, CASE_FINISHED, complete(40_000_000)).unwrap();
        assert!(matches!(event, Event::Finished(_, TestOutcome { kind: TestOutcomeKind::TimedOut { limit, .. }, .. }) if limit == Duration::from_millis(40)));
        assert!(send(&mut receipt, CASE_FINISHED, complete(40_000_000)).is_err());
    }

    #[test]
    fn private_selection_checks_escaped_receipt_size() {
        assert!(encode_selection(&["tests/owned::nested\nfile.xsh::case".into()]).is_ok());
        let ids = vec!["\u{0001}".repeat(RECORD_CAP / 4)];
        let selection = json::encode(&ids.iter().cloned().map(json_string).collect()).unwrap();
        assert!(selection.len() as u64 <= super::super::EXACT_IDS_FILE_MAX_BYTES);
        let error = encode_selection(&ids).unwrap_err();
        assert!(error.contains("private start receipt limit"), "{error}");
    }
}
