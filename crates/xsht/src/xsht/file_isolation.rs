//! Opt-in file workers. Discovery, test execution and the outer ledger stay
//! in the native test runner. This adapter owns only process lifetimes and the
//! private receipt/admission channel.
//!
//! Each worker is a supervisor process that leads its own session and runs one
//! evaluator. The evaluator reports on a socket that both hold as standard
//! input, so the runner reads EOF only after the supervisor has exited, which
//! it does once the evaluator's descendants are gone.

use super::{
    CASE_FINISHED, CASE_STARTED, CaseLifecycle, CliOutput, CoverageTrace, NativeTestCase, RUN_FINISHED,
    RUN_STARTED, TestCase, TestOptions, TestOutcome, TestOutcomeKind, TestRunEvent, TestTerminal,
    format_test_duration, json_number, json_string, remove_native_test_directory,
    test_event_record, test_failure, test_input_error, test_jobs,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{self, Pid, Signal, WaitOptions};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use xsh::host::json::{self, Value};
use xsh::process::cancellation_requested_signal;

const POLL: Duration = Duration::from_millis(4);
const IDLE_POLL: Timespec = Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
const STARTUP: Duration = Duration::from_secs(30);
const GRACE: Duration = Duration::from_secs(2);
const RECORD_CAP: usize = 1024 * 1024;
const IDS: &str = "ids.json";
/// The worker's test file, so that it need not search the test roots again.
const FILE: &str = "file";
/// The evaluator's raw wait status, written once its descendants are gone.
const EVALUATOR_STATUS: &str = "evaluator.status";
/// The running test's own limit in milliseconds, when `test.timeout` set one.
const LIMIT: &str = "limit";
/// Why the evaluator could not prepare the worker's test file.
const PREPARATION: &str = "preparation";
const DETAIL: &str = "case.detail";
const STDOUT: &str = "case.stdout";
const STDERR: &str = "case.stderr";
const COVERAGE: &str = "case.coverage";
const COVERAGE_ERROR: &str = "case.coverage-error";
const REFUSED: u8 = 0;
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

/// Takes the runner's socket off standard input, which the tests then read as
/// empty.
pub(super) fn connect_worker() -> Result<UnixStream, String> {
    let stream = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().map_err(|error| format!("cannot take the file worker socket: {error}"))?);
    stream.set_read_timeout(Some(STARTUP)).map_err(|error| format!("file worker input is not a socket: {error}"))?;
    stream.set_write_timeout(Some(STARTUP)).map_err(|error| error.to_string())?;
    let empty = fs::File::open("/dev/null").map_err(|error| error.to_string())?;
    rustix::stdio::dup2_stdin(&empty).map_err(|error| error.to_string())?;
    Ok(stream)
}

/// Leaves a finished case's unbounded parts for the runner. It takes them
/// before it admits the next case, so one set of files is enough.
pub(super) fn write_outcome(directory: &Path, outcome: &TestOutcome) -> Result<(), String> {
    let trace = outcome.coverage_trace.as_ref();
    let parts = [
        (DETAIL, outcome.kind.detail().as_bytes()),
        (STDOUT, &outcome.stdout),
        (STDERR, &outcome.stderr),
        (COVERAGE, trace.map_or(&[], |trace| trace.text.as_bytes())),
        (COVERAGE_ERROR, trace.and_then(|trace| trace.error.as_deref()).unwrap_or_default().as_bytes()),
    ];
    for (name, bytes) in parts {
        if !bytes.is_empty() {
            fs::write(directory.join(name), bytes).map_err(|error| format!("cannot write file worker {name}: {error}"))?;
        }
    }
    Ok(())
}

/// Leaves the reason that no test of the worker's file can start for the runner.
pub(super) fn report_unprepared(directory: &Path, message: &str) -> CliOutput {
    match fs::write(directory.join(PREPARATION), message) {
        Ok(()) => CliOutput { status: 2, stdout: Vec::new(), stderr: Vec::new(), trace_text: String::new(), syscall_summary: None },
        Err(error) => test_input_error(format!("cannot write file worker {PREPARATION}: {error}")),
    }
}

/// The worker's test file. A file whose name is not UTF-8 has a test ID that
/// does not name it, and the worker finds it by its ID like the runner did.
pub(super) fn worker_file(directory: &Path) -> Option<PathBuf> {
    fs::read_to_string(directory.join(FILE)).ok().map(PathBuf::from).filter(|file| file.is_file())
}

pub(super) fn write_limit(directory: &Path, limit: Duration) {
    let new = directory.join("limit.new");
    let _ = fs::write(&new, limit.as_millis().to_string()).and_then(|()| fs::rename(&new, directory.join(LIMIT)));
}

fn take_part(directory: &Path, name: &str) -> Result<Vec<u8>, String> {
    let path = directory.join(name);
    match fs::read(&path).and_then(|bytes| fs::remove_file(&path).map(|()| bytes)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        result => result.map_err(|error| format!("cannot read file worker {name}: {error}")),
    }
}

fn take_text(directory: &Path, name: &str) -> Result<String, String> {
    String::from_utf8(take_part(directory, name)?).map_err(|error| format!("invalid file worker {name}: {error}"))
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
    match permit {
        [ADMITTED] => Ok(()),
        [REFUSED] => Err("file worker admission refused".into()),
        _ => Err("invalid file worker admission".into()),
    }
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

pub(super) fn worker_count(options: &TestOptions, cases: &[TestCase]) -> usize {
    let files = cases.iter().map(TestCase::file).collect::<BTreeSet<_>>();
    test_jobs(options, files.len())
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

    fn record(&mut self, line: &[u8], directory: &Path) -> Result<Event, String> {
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
            CASE_FINISHED => self.finish_case(&record, directory),
            RUN_FINISHED => self.finish_run(&record),
            _ => Err("unknown file worker receipt event".into()),
        }
    }

    /// The evaluator settles a test that it was refused as never started.
    fn refuse(&mut self, id: &str) {
        if let Some(state) = self.states.get_mut(id) { *state = CaseLifecycle::Pending; }
    }

    fn finish_case(&mut self, record: &Value, directory: &Path) -> Result<Event, String> {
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
            match (terminal, text(reason, "kind")?) {
                (TestTerminal::Failed, "test_failure") => Some(TestOutcomeKind::Failed(take_text(directory, DETAIL)?)),
                (TestTerminal::Skipped, "test_skip") => Some(TestOutcomeKind::Skipped(take_text(directory, DETAIL)?)),
                (TestTerminal::Cancelled, "cancellation") => Some(TestOutcomeKind::Cancelled(take_text(directory, DETAIL)?)),
                (TestTerminal::TimedOut, "timeout") => {
                    let seconds = number(record, "limit_seconds")?;
                    let nanos = u32::try_from(number(record, "limit_subsec_nanos")?).map_err(|error| error.to_string())?;
                    if nanos >= 1_000_000_000 { return Err("file worker timeout nanoseconds are out of range".into()); }
                    let limit = Duration::new(seconds, nanos);
                    if text(reason, "limit")? != format_test_duration(limit) {
                        return Err("file worker timeout disagrees with its typed duration".into());
                    }
                    Some(TestOutcomeKind::TimedOut { limit, detail: take_text(directory, DETAIL)? })
                }
                (TestTerminal::NotExecuted, "not_admitted") | (TestTerminal::Failed, "missing_result") if duration.is_zero() => None,
                _ => return Err("file worker case reason disagrees with its outcome".into()),
            }
        };
        let event = if let Some(kind) = kind {
            self.observed_failure |= matches!(kind, TestOutcomeKind::Failed(_) | TestOutcomeKind::TimedOut { .. });
            let text = take_text(directory, COVERAGE)?;
            let error = Some(take_text(directory, COVERAGE_ERROR)?).filter(|error| !error.is_empty());
            Event::Finished(id.to_owned(), TestOutcome {
                kind, duration,
                stdout: take_part(directory, STDOUT)?,
                stderr: take_part(directory, STDERR)?,
                coverage_trace: (!text.is_empty() || error.is_some()).then_some(CoverageTrace { paths: None, text, error }),
                cleanup_error: None,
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

    /// Checks the evaluator's exit against its final receipt. `explained` says
    /// that a test already failed for the way this evaluator ended.
    fn check_exit(&mut self, status: ExitStatus, explained: bool) -> Result<(), FileProblem> {
        let Some((expected, reason)) = self.final_status.take() else {
            if explained { return Ok(()); }
            return Err(FileProblem::Runner(format!("the test process {} without a complete receipt", describe_exit(status))));
        };
        if status.code() != Some(i32::from(expected)) {
            return Err(FileProblem::Runner(format!("the test process {}, which disagrees with its receipt ({expected})", describe_exit(status))));
        }
        if expected == 130 {
            return if explained { Ok(()) } else { Err(FileProblem::Runner("the test process was told to stop between tests".into())) };
        }
        reason.map_or(Ok(()), Err)
    }
}

fn describe_exit(status: ExitStatus) -> String {
    let Some(signal) = status.signal() else {
        return format!("exited with status {}", status.code().unwrap_or_default());
    };
    let name = match signal {
        libc::SIGABRT => "SIGABRT",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGILL => "SIGILL",
        libc::SIGKILL => "SIGKILL",
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGSYS => "SIGSYS",
        libc::SIGTRAP => "SIGTRAP",
        _ => return format!("was ended by signal {signal}"),
    };
    format!("was ended by {name} (signal {signal})")
}

struct FileWorker {
    file: String,
    child: Child,
    directory: Option<TempDir>,
    stream: Option<UnixStream>,
    pending: Vec<u8>,
    receipt: FileReceipt,
    selected: usize,
    /// Selected tests this worker was never permitted to start.
    unstarted: BTreeSet<String>,
    running: Option<(String, Instant)>,
    timeout: Option<Duration>,
    limit: Option<Duration>,
    /// Bounds the current phase: the start, one test, or the time between two.
    /// The evaluator enforces a test's own limit; this catches an evaluator
    /// that cannot.
    deadline: Option<Instant>,
    /// This worker ended a test early, and the outcome names the cause.
    explained: bool,
    overran: bool,
    broken: bool,
    stop: bool,
    drain_deadline: Option<Instant>,
    reaped: Option<ExitStatus>,
}

fn phase_deadline(start: Instant, limit: Option<Duration>) -> Option<Instant> {
    start.checked_add(limit?)?.checked_add(STARTUP)
}

impl FileWorker {
    fn start(plan: FilePlan, options: &TestOptions) -> Result<Self, FileProblem> {
        let FilePlan { file, ids, selection } = plan;
        let directory = tempfile::Builder::new().prefix("xsht-file-").tempdir()
            .map_err(|error| format!("cannot create private file worker directory: {error}"))?;
        fs::write(directory.path().join(IDS), selection)
            .and_then(|()| fs::write(directory.path().join(FILE), &file))
            .map_err(|error| format!("cannot write the file worker selection: {error}"))?;
        let (stream, socket) = UnixStream::pair().map_err(|error| format!("cannot create file worker socket: {error}"))?;
        stream.set_nonblocking(true).map_err(|error| error.to_string())?;
        let mut command = Command::new(std::env::current_exe().map_err(|error| error.to_string())?);
        command.arg("__test-file-supervisor").arg(directory.path())
            .arg(process::getpid().as_raw_nonzero().to_string())
            .args(["--jobs", "1", "--timeout"])
            .arg(options.timeout.map_or_else(|| "none".into(), |timeout| format!("{}ms", timeout.as_millis())));
        if options.collect_coverage() { command.arg("--cov"); }
        if options.keep_temp { command.arg("--keep-temp"); }
        if options.force_frames { command.arg("--force-frames"); }
        let child = command.stdin(OwnedFd::from(socket))
            .spawn().map_err(|error| format!("cannot start file supervisor: {error}"))?;
        Ok(Self {
            file, child, directory: Some(directory), stream: Some(stream), pending: Vec::new(),
            selected: ids.len(), unstarted: ids.iter().cloned().collect(), receipt: FileReceipt::new(ids),
            running: None, timeout: options.timeout, limit: options.timeout,
            deadline: phase_deadline(Instant::now(), options.timeout),
            explained: false, overran: false, broken: false, stop: false,
            drain_deadline: None, reaped: None,
        })
    }

    fn directory(&self) -> Result<&Path, String> {
        self.directory.as_ref().map(TempDir::path).ok_or_else(|| "missing file worker directory".into())
    }

    /// Why this worker could not prepare its file, with the tests that it
    /// therefore never started.
    fn take_unprepared(&mut self) -> Option<(String, BTreeSet<String>)> {
        let message = take_text(self.directory().ok()?, PREPARATION).ok().filter(|message| !message.is_empty())?;
        self.explained = true;
        Some((message, std::mem::take(&mut self.unstarted)))
    }

    fn stop(&mut self) -> Result<(), FileProblem> {
        if self.stop || self.reaped.is_some() { return Ok(()); }
        self.stop = true;
        self.drain_deadline.get_or_insert(Instant::now() + GRACE * 4);
        // The supervisor is this process's unreaped child, so its PID cannot
        // have been reused.
        match process::kill_process(Pid::from_child(&self.child), Signal::TERM) {
            Ok(()) | Err(Errno::SRCH) => Ok(()),
            Err(error) => Err(FileProblem::Cleanup(format!("cannot stop owned file supervisor: {error}"))),
        }
    }

    fn overdue(&mut self, now: Instant) -> bool {
        if self.stop || self.reaped.is_some() || self.deadline.is_none_or(|deadline| now < deadline) { return false; }
        if let Some((_, started)) = &self.running
            && let Some(directory) = &self.directory
            && let Ok(limit) = fs::read_to_string(directory.path().join(LIMIT))
            && let Ok(limit) = limit.parse()
        {
            self.limit = Some(Duration::from_millis(limit));
            self.deadline = phase_deadline(*started, self.limit);
        }
        self.overran = self.deadline.is_some_and(|deadline| now >= deadline);
        self.overran
    }

    /// Reads what the evaluator has sent. Sets `halted` when the run must admit
    /// no more tests, also when a later receipt is an error.
    fn drain(&mut self, slot: usize, halted: &mut bool, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> Result<(), String> {
        let mut chunk = [0u8; 8192];
        // Give another file a chance to progress even during sustained output.
        for _ in 0..16 {
            let Some(stream) = self.stream.as_mut() else { break };
            let n = match stream.read(&mut chunk) {
                Ok(0) => { self.stream = None; break; }
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                // The evaluator's end closed with our reply unread.
                Err(error) if error.kind() == io::ErrorKind::ConnectionReset => { self.stream = None; break; }
                Err(error) => return Err(error.to_string()),
            };
            self.pending.extend_from_slice(&chunk[..n]);
            while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
                let line = self.pending.drain(..=end).collect::<Vec<_>>();
                if end >= RECORD_CAP { return Err("file worker receipt exceeds its record limit".into()); }
                *halted |= !self.receive(&line[..end], slot, *halted, on_event)?;
            }
            if self.pending.len() >= RECORD_CAP { return Err("file worker sent too much data for one receipt".into()); }
        }
        Ok(())
    }

    fn receive(&mut self, line: &[u8], slot: usize, halted: bool, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> Result<bool, String> {
        let directory = self.directory.as_ref().ok_or("missing file worker directory")?.path();
        match self.receipt.record(line, directory)? {
            Event::Admit(id) => {
                let now = Instant::now();
                let proceed = halted || self.stop || cancellation_requested_signal().is_some()
                    || on_event(TestRunEvent::Started(id.clone(), slot, now));
                let admitted = proceed && !halted && !self.stop && cancellation_requested_signal().is_none();
                if admitted {
                    let _ = fs::remove_file(directory.join(LIMIT));
                    self.unstarted.remove(&id);
                    self.running = Some((id, now));
                    self.limit = self.timeout;
                    self.deadline = phase_deadline(now, self.limit);
                } else {
                    self.receipt.refuse(&id);
                }
                // An admission is one byte. write_all either transfers that
                // byte or fails without a permit.
                if let Some(stream) = &mut self.stream
                    && let Err(error) = stream.write_all(&[if admitted { ADMITTED } else { REFUSED }])
                    && !matches!(error.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset)
                {
                    return Err(format!("cannot answer file worker: {error}"));
                }
                Ok(proceed)
            }
            Event::Finished(id, mut outcome) => {
                self.running = None;
                self.deadline = phase_deadline(Instant::now(), self.timeout);
                if !halted && let TestOutcomeKind::Cancelled(detail) = &outcome.kind {
                    self.explained = true;
                    outcome.kind = match self.limit {
                        Some(limit) if self.overran => TestOutcomeKind::TimedOut { limit, detail: detail.clone() },
                        _ => TestOutcomeKind::Failed(format!("the test process got a signal to stop that the runner did not send\n{detail}")),
                    };
                }
                Ok(on_event(TestRunEvent::Finished(id, outcome)))
            }
            Event::Other => Ok(true),
        }
    }

    fn retain_directory(&mut self) -> String {
        self.directory.take().map_or_else(
            || "file worker directory already released".into(),
            |directory| format!("retained private state at {}", directory.keep().display()),
        )
    }

    /// Settles a worker whose supervisor was reaped. Returns the tests that a
    /// replacement must run, and whether the run may admit more tests.
    fn finish(mut self, supervisor: ExitStatus, halted: bool, options: &TestOptions, results: &mut FileResults, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> (Vec<String>, bool) {
        let evaluator = match supervisor.code() {
            Some(0) => self.directory().and_then(|directory| take_text(directory, EVALUATOR_STATUS))
                .and_then(|status| status.parse().map_err(|error| format!("invalid evaluator status: {error}")))
                .map(ExitStatus::from_raw).map_err(FileProblem::Runner),
            // Only a supervisor without its signal handlers dies this way, and
            // it installs them before it starts the evaluator.
            _ if halted && supervisor.signal() == Some(libc::SIGTERM) => return (Vec::new(), false),
            Some(code) if code != i32::from(SUPERVISOR_CLEANUP_FAILURE) =>
                Err(FileProblem::Runner(format!("the file supervisor failed ({supervisor})"))),
            _ => {
                // Cleanup was not proven. Keep state for the process family
                // rather than deleting it under live children.
                let retained = self.retain_directory();
                Err(FileProblem::Cleanup(format!("the file supervisor could not verify process-family cleanup ({supervisor}); {retained}")))
            }
        };
        let mut proceed = !halted;
        let evaluator = match evaluator {
            Ok(status) => Some(status),
            Err(problem) => {
                results.record(&self.file, problem);
                self.broken = true;
                None
            }
        };
        if !halted && let Some((id, started)) = self.running.take() {
            self.explained = true;
            let kind = match (self.limit, evaluator) {
                (Some(limit), _) if self.overran => TestOutcomeKind::TimedOut { limit, detail: "the test process did not stop at its limit and was killed".into() },
                (_, Some(status)) => TestOutcomeKind::Failed(format!("the test process {} before the test finished", describe_exit(status))),
                (_, None) => TestOutcomeKind::Failed("the test process was lost before the test finished".into()),
            };
            proceed &= on_event(TestRunEvent::Finished(id, TestOutcome { kind, duration: started.elapsed(), ..test_failure(String::new()) }));
        }
        if let Some(status) = evaluator {
            let run = self.receipt.run.clone();
            let complete = self.receipt.final_status.as_ref().is_some_and(|(_, problem)| problem.is_none());
            if let Err(problem) = self.receipt.check_exit(status, self.explained)
                && (!halted || matches!(problem, FileProblem::Cleanup(_)))
                && !self.broken
            {
                results.record(&self.file, problem);
            }
            if !complete && !options.keep_temp && let Some(run) = run
                && let Err(error) = remove_test_directories(&run)
            {
                results.record(&self.file, FileProblem::Cleanup(error));
            }
        }
        if let Some(directory) = self.directory.take() && let Err(error) = directory.close() {
            results.record(&self.file, FileProblem::Cleanup(format!("cannot remove file worker directory: {error}")));
        }
        // A worker that ended before its first test would end the same way
        // again, so each replacement has fewer tests than the worker before it.
        let replace = proceed && !self.broken && self.unstarted.len() < self.selected;
        (if replace { std::mem::take(&mut self.unstarted).into_iter().collect() } else { Vec::new() }, proceed)
    }
}

/// Removes the temporary roots of tests whose process ended before it could.
fn remove_test_directories(run: &str) -> Result<(), String> {
    let prefix = format!("xsh-test-{run}-");
    let root = std::env::temp_dir();
    let entries = fs::read_dir(&root).map_err(|error| format!("cannot read {}: {error}", root.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", root.display()))?;
        if entry.file_name().as_encoded_bytes().starts_with(prefix.as_bytes()) {
            remove_native_test_directory(&entry.path())
                .map_err(|error| format!("cannot remove native test directory {}: {error}", entry.path().display()))?;
        }
    }
    Ok(())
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

impl FilePlan {
    fn new(file: String, ids: Vec<String>) -> Result<Self, String> {
        let selection = encode_selection(&ids).map_err(|error| format!("{file}: {error}"))?;
        Ok(Self { file, ids, selection })
    }
}

enum Work {
    File(FilePlan),
    Invalid { id: String, message: String },
}

/// Plans one worker per file, in the order the shared runner starts them.
/// Every file's selection is checked before the first worker starts.
fn plan_files(cases: Vec<TestCase>) -> Result<VecDeque<Work>, String> {
    let mut files = Vec::<(String, Vec<String>)>::new();
    let mut slots = BTreeMap::<String, usize>::new();
    let mut invalid = Vec::new();
    for case in cases {
        match case {
            TestCase::Native(NativeTestCase { id, file, .. }) | TestCase::Listed { id, file, .. } => {
                let slot = *slots.entry(file.clone()).or_insert_with(|| {
                    files.push((file, Vec::new()));
                    files.len() - 1
                });
                files[slot].1.push(id);
            }
            TestCase::Invalid { id, message, .. } => invalid.push((files.len(), Work::Invalid { id, message })),
        }
    }
    let mut work = VecDeque::new();
    let mut invalid = invalid.into_iter().peekable();
    for (index, (file, ids)) in files.into_iter().enumerate() {
        while let Some((_, case)) = invalid.next_if(|(before, _)| *before <= index) { work.push_back(case); }
        work.push_back(Work::File(FilePlan::new(file, ids)?));
    }
    work.extend(invalid.map(|(_, case)| case));
    Ok(work)
}

// Empty selections and discovery failures never spawn a file supervisor.
// Only a plan that can spawn one needs the Linux descendant-cleanup check.
#[cfg(target_os = "linux")]
fn require_worker_capability(work: VecDeque<Work>, check: impl FnOnce() -> Result<(), String>) -> Result<VecDeque<Work>, String> {
    if work.iter().any(|item| matches!(item, Work::File(_))) {
        check()?;
    }
    Ok(work)
}

pub(super) fn run_files(cases: Vec<TestCase>, options: &TestOptions, on_event: &mut impl FnMut(TestRunEvent) -> bool) -> FileResults {
    let mut active: Vec<Option<FileWorker>> = (0..worker_count(options, &cases)).map(|_| None).collect();
    let plan = plan_files(cases);
    #[cfg(target_os = "linux")]
    let plan = plan.and_then(|work| require_worker_capability(work, || children().map(drop)));
    let mut work = match plan {
        Ok(work) => work,
        Err(error) => return FileResults { runner: Some(error), cleanup: None },
    };
    let mut results = FileResults::default();
    let mut halted = false;
    loop {
        let mut busy = false;
        for (slot, current) in active.iter_mut().enumerate() {
            halted |= cancellation_requested_signal().is_some();
            if let Some(worker) = current {
                let now = Instant::now();
                let overdue = !halted && worker.overdue(now);
                if overdue && worker.running.is_none() {
                    results.record(&worker.file, FileProblem::Runner("the test process stopped responding between tests".into()));
                }
                if (halted || overdue) && let Err(error) = worker.stop() {
                    results.record(&worker.file, error);
                }
                if worker.reaped.is_none() {
                    match worker.child.try_wait() {
                        Ok(Some(status)) => {
                            worker.reaped = Some(status);
                            worker.drain_deadline = Some(now + GRACE);
                        }
                        Ok(None) => {}
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            results.record(&worker.file, FileProblem::Cleanup(format!("cannot observe owned file supervisor: {error}")));
                            if let Err(error) = worker.stop() { results.record(&worker.file, error); }
                        }
                    }
                }
                if let Err(error) = worker.drain(slot, &mut halted, on_event) {
                    if !halted { results.record(&worker.file, FileProblem::Runner(error)); }
                    worker.stream = None;
                    worker.broken = true;
                    if let Err(error) = worker.stop() { results.record(&worker.file, error); }
                }
                let expired = worker.drain_deadline.is_some_and(|bound| now >= bound);
                if let Some(status) = worker.reaped {
                    if worker.stream.is_some() && !expired {
                        busy = true;
                        continue;
                    }
                    if worker.stream.is_some() {
                        results.record(&worker.file, FileProblem::Runner("file receipt did not reach EOF after its supervisor exited".into()));
                        worker.broken = true;
                    }
                    if let Some(mut worker) = current.take() {
                        let file = worker.file.clone();
                        match worker.take_unprepared() {
                            Some((message, _)) if !options.exact_ids.is_empty() => {
                                results.record(&file, FileProblem::Runner(format!("invalid selected native test module:\n{message}")));
                            }
                            Some((message, ids)) => {
                                for id in ids.into_iter().rev() { work.push_front(Work::Invalid { id, message: message.clone() }); }
                            }
                            None => {}
                        }
                        let (left, proceed) = worker.finish(status, halted, options, &mut results, on_event);
                        halted |= !proceed;
                        if !left.is_empty() {
                            match FilePlan::new(file.clone(), left) {
                                Ok(plan) => work.push_front(Work::File(plan)),
                                Err(error) => results.record(&file, FileProblem::Runner(error)),
                            }
                        }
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
            while !halted && current.is_none() && let Some(next) = work.pop_front() {
                busy = true;
                match next {
                    Work::Invalid { id, message } => {
                        halted = !on_event(TestRunEvent::Started(id.clone(), slot, Instant::now()))
                            || !on_event(TestRunEvent::Finished(id, test_failure(message)));
                    }
                    Work::File(plan) => {
                        let file = plan.file.clone();
                        match FileWorker::start(plan, options) {
                            Ok(worker) => *current = Some(worker),
                            Err(error) => results.record(&file, error),
                        }
                    }
                }
            }
        }
        if !busy { break; }
        wait_for_workers(&active);
    }
    results
}

/// Waits for a worker to send something or exit. A signal ends the wait too.
fn wait_for_workers(active: &[Option<FileWorker>]) {
    if active.iter().flatten().next().is_none() { return; }
    let mut streams = active.iter().flatten().filter_map(|worker| worker.stream.as_ref())
        .map(|stream| PollFd::new(stream, PollFlags::IN)).collect::<Vec<_>>();
    if streams.len() < active.iter().flatten().count() || poll(&mut streams, Some(&IDLE_POLL)).is_err() {
        std::thread::sleep(POLL);
    }
}

/// Makes this process the parent of its descendants' orphans.
#[cfg(target_os = "linux")]
fn adopt_descendants() -> Result<(), String> {
    process::set_child_subreaper(Some(Pid::INIT)).map_err(|error| format!("cannot own isolated file descendants: {error}"))?;
    children().map(drop)
}

/// macOS has no subreaper, so the supervisor's session identifies its
/// descendants instead. One that starts its own session escapes.
#[cfg(target_os = "macos")]
fn adopt_descendants() -> Result<(), String> {
    descendants().map(drop)
}

#[cfg(target_os = "linux")]
fn children() -> Result<Vec<Pid>, String> {
    fs::read_to_string("/proc/thread-self/children")
        .map_err(|error| format!("file isolation requires procfs child metadata: {error}"))?
        .split_ascii_whitespace().map(|part| {
            part.parse::<i32>().ok().and_then(Pid::from_raw).ok_or_else(|| "invalid procfs child PID".to_owned())
        }).collect()
}

/// The live descendants, or `None` when there are none left to wait for.
#[cfg(target_os = "linux")]
fn descendants() -> Result<Option<Vec<Pid>>, String> {
    loop {
        match process::wait(WaitOptions::NOHANG) {
            Err(Errno::CHILD) => return Ok(None),
            Ok(Some(_)) | Err(Errno::INTR) => {}
            // Only this thread reaps, so a listed child keeps its PID until
            // the next call.
            Ok(None) => return children().map(Some),
            Err(error) => return Err(format!("cannot reap isolated file descendants: {error}")),
        }
    }
}

#[cfg(target_os = "macos")]
fn descendants() -> Result<Option<Vec<Pid>>, String> {
    let members = xsh::process::session_members(process::getpid().as_raw_nonzero().get())
        .map_err(|error| format!("cannot list isolated file descendants: {error}"))?;
    let members = members.into_iter().filter_map(Pid::from_raw).filter(|pid| *pid != process::getpid()).collect::<Vec<_>>();
    Ok((!members.is_empty()).then_some(members))
}

fn stop_descendants() -> Result<(), String> {
    let deadline = Instant::now() + GRACE;
    while let Some(left) = descendants()? {
        if Instant::now() >= deadline { return Err("timed out stopping isolated file descendants".into()); }
        for pid in left {
            match process::kill_process(pid, Signal::KILL) {
                Ok(()) | Err(Errno::SRCH) => {}
                Err(error) => return Err(format!("cannot stop an isolated file descendant: {error}")),
            }
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

pub(crate) fn supervise_test_file(directory: &Path, parent: Pid, options: &[String]) -> Result<(), FileProblem> {
    // The outer CLI owns terminal cancellation. A session of its own keeps a
    // terminal interrupt from reaching the evaluator before the supervisor
    // forwards its single signal.
    process::setsid().map_err(|error| format!("cannot start a file worker session: {error}"))?;
    if process::getppid() != Some(parent) { return Err("file supervisor lost its parent".into()); }
    adopt_descendants()?;
    let evaluator = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
        .arg("__test-file-worker").arg(directory)
        .arg("--exact-ids-file").arg(directory.join(IDS)).args(options)
        .spawn().map_err(|error| format!("cannot start isolated native test file: {error}"))?;
    let evaluator = Pid::from_child(&evaluator);

    let mut stopping = None;
    let mut killed = false;
    let status = loop {
        // Reap orphans too: a test may wait for a process it left behind.
        match process::wait(WaitOptions::NOHANG) {
            Ok(Some((pid, status))) if pid == evaluator => break status,
            Ok(Some(_)) | Err(Errno::INTR) => continue,
            Ok(None) => {}
            Err(error) => return Err(FileProblem::Cleanup(format!("cannot observe owned isolated evaluator: {error}"))),
        }
        let now = Instant::now();
        let signal = match stopping {
            None if cancellation_requested_signal().is_some() || process::getppid() != Some(parent) => {
                stopping = Some(now);
                Some(Signal::TERM)
            }
            Some(since) if now.duration_since(since) >= GRACE * 2 => {
                return Err(FileProblem::Cleanup("owned isolated file evaluator did not drain".into()));
            }
            Some(since) if !killed && now.duration_since(since) >= GRACE => {
                killed = true;
                Some(Signal::KILL)
            }
            _ => None,
        };
        if let Some(signal) = signal
            && let Err(error) = process::kill_process(evaluator, signal)
            && error != Errno::SRCH
        {
            return Err(FileProblem::Cleanup(format!("cannot stop owned isolated evaluator: {error}")));
        }
        std::thread::sleep(POLL);
    };
    stop_descendants().map_err(FileProblem::Cleanup)?;
    fs::write(directory.join(EVALUATOR_STATUS), status.as_raw().to_string())
        .map_err(|error| FileProblem::Runner(format!("cannot record the evaluator status: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(receipt: &mut FileReceipt, directory: &Path, event: &'static str, fields: impl IntoIterator<Item = (&'static str, Value)>) -> Result<Event, String> {
        let record = test_event_record("fixture", event, fields);
        receipt.record(json::encode(&record)?.as_bytes(), directory)
    }

    fn admitted(directory: &Path) -> FileReceipt {
        let id = "tests/owned::nested\nfile.xsh::case";
        let mut receipt = FileReceipt::new(vec![id.into()]);
        let _ = send(&mut receipt, directory, RUN_STARTED, [
            ("selected", [json_string(id)].into_iter().collect()),
            ("workers", json_number(1)),
        ]).expect("admit the selected file");
        let event = send(&mut receipt, directory, CASE_STARTED, [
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
        let directory = tempfile::tempdir().unwrap();
        let directory = directory.path();
        fs::write(directory.join(DETAIL), "owned fixture").unwrap();
        fs::write(directory.join(STDOUT), b"printed\xff").unwrap();
        let mut receipt = admitted(directory);
        let complete = |nanos| [
            ("case_id", json_string(id)),
            ("duration_ns", json_number(40_100_000)),
            ("outcome", json_string("timed_out")),
            ("reason", super::super::json_fields([
                ("kind", json_string("timeout")),
                ("limit", json_string("40ms")),
            ])),
            ("limit_seconds", json_number(0)),
            ("limit_subsec_nanos", json_number(nanos)),
        ];
        assert!(send(&mut receipt, directory, CASE_FINISHED, complete(1_000_000_000)).is_err());
        assert!(send(&mut receipt, directory, CASE_FINISHED, complete(50_000_000)).is_err());
        let event = send(&mut receipt, directory, CASE_FINISHED, complete(40_000_000)).unwrap();
        let Event::Finished(_, outcome) = event else { panic!("the timeout was not reported") };
        assert!(matches!(outcome.kind, TestOutcomeKind::TimedOut { limit, detail } if limit == Duration::from_millis(40) && detail == "owned fixture"));
        assert_eq!(outcome.stdout, b"printed\xff");
        assert_eq!(fs::read_dir(directory).unwrap().count(), 0, "the runner left a part for the next case");
        assert!(send(&mut receipt, directory, CASE_FINISHED, complete(40_000_000)).is_err());
    }

    #[test]
    fn a_refused_test_is_settled_as_never_started() {
        let directory = tempfile::tempdir().unwrap();
        let id = "tests/owned::nested\nfile.xsh::case";
        let settled = [
            ("case_id", json_string(id)),
            ("duration_ns", json_number(0)),
            ("outcome", json_string("not_executed")),
            ("reason", super::super::json_fields([("kind", json_string("not_admitted"))])),
        ];
        let mut receipt = admitted(directory.path());
        assert!(send(&mut receipt, directory.path(), CASE_FINISHED, settled.clone()).is_err());
        receipt.refuse(id);
        assert!(matches!(send(&mut receipt, directory.path(), CASE_FINISHED, settled), Ok(Event::Other)));
        assert!(send(&mut receipt, directory.path(), CASE_STARTED, [
            ("case_id", json_string(id)),
            ("worker", json_number(0)),
            ("start_offset_ns", json_number(1)),
        ]).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn child_metadata_is_required_only_for_a_plan_with_workers() {
        let unavailable = || Err("child metadata unavailable".into());
        assert!(require_worker_capability(VecDeque::new(), unavailable).unwrap().is_empty());
        let invalid = || Work::Invalid { id: "tests/broken.xsh".into(), message: "invalid".into() };
        let plan = require_worker_capability(VecDeque::from([invalid()]), unavailable);
        assert!(matches!(plan, Ok(work) if work.len() == 1 && matches!(work.front(), Some(Work::Invalid { .. }))));
        let file = FilePlan::new("tests/peer.xsh".into(), vec!["tests/peer.xsh::peer".into()]).unwrap();
        let plan = require_worker_capability(VecDeque::from([invalid(), Work::File(file)]), unavailable);
        assert!(matches!(plan, Err(message) if message == "child metadata unavailable"));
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
