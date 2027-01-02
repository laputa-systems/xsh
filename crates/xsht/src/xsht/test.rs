use crate::xsht::cli::{
    CliOutput, ConfigCache, CoverageCollector, DiscoveryFor, FRONTEND_WORKER_STACK_BYTES,
    cancellation_output, collect_xsh_files, discover_scripts, load_config,
};
use crate::xsht::config::FileToolConfig;
use crate::xsht::trace::{CoverageTraceRenderer, TracebackRenderer};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{IsTerminal, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tempfile::TempDir;
use rustix::fs::{AtFlags, CWD, Dir, Mode, OFlags};
use rustix::io::Errno;
use xsh::diagnostic::{Diagnostic, DiagnosticCode, DiagnosticRenderer, Label};
use xsh::execution::evaluator::{
    Evaluator, ImpactPaths, NativeTestRunKind, NativeTestRunRequest, PreparedTestProgram, TestCancellation,
    NATIVE_TEST_FORCE_FRAMES_ENV,
};
use xsh::execution::script::{XSH_COVERAGE_COUNTED_V1_DIR, XSH_COVERAGE_TRACE_DIR};
use xsh::execution::value::{PathValue, RecordMap, ResultValue, RuntimeError, Value};
use xsh::frontend::check::Type;
use xsh::frontend::check::{CheckOptions, CheckSession, Checker};
use xsh::frontend::load::{
    ArenaEntryInput, LoadCancelled, parse_load_entries_shared_arena_only_with_cancellation,
};
use xsh::frontend::syntax::arena::{ArenaProgram, ArenaRange, ArenaStmtKind, FunctionDefId, StmtId};
use xsh::process::{cancellation_escalated_signal, cancellation_requested_signal, path_bytes};

#[path = "file_isolation.rs"]
mod file_isolation;
#[path = "test/impact/mod.rs"]
mod impact;
pub(crate) use file_isolation::supervise_test_file;

#[derive(Clone, Debug)]
pub(crate) struct TestOptions {
    pub(crate) filters: Vec<String>,
    pub(crate) list: bool,
    pub(crate) list_json: bool,
    pub(crate) exact: bool,
    pub(crate) exact_ids: Vec<String>,
    pub(crate) record_impact: Option<PathBuf>,
    pub(crate) affected: Option<PathBuf>,
    pub(crate) affected_since: Option<String>,
    pub(crate) shadow: bool,
    pub(crate) explain: bool,
    pub(crate) impact_json: Option<PathBuf>,
    pub(crate) isolate_files: bool,
    /// The private directory of a file worker's evaluator.
    pub(crate) worker_directory: Option<PathBuf>,
    pub(crate) exact_ids_file: Option<PathBuf>,
    pub(crate) events_jsonl: Option<std::path::PathBuf>,
    pub(crate) progress: bool,
    pub(crate) nocapture: bool,
    pub(crate) fail_fast: bool,
    pub(crate) keep_temp: bool,
    pub(crate) jobs: Option<usize>,
    /// Per-test time limit; `None` disables timeouts.
    pub(crate) timeout: Option<Duration>,
    pub(crate) coverage: bool,
    pub(crate) api: bool,
    pub(crate) coverage_json_out: Option<String>,
    pub(crate) force_frames: bool,
}

impl TestOptions {
    fn collect_coverage(&self) -> bool {
        self.coverage || self.coverage_json_out.is_some() || self.record_impact.is_some()
    }
}

#[derive(Clone, Debug)]
struct RouteWitnessConfig {
    test_id: String,
    output_dir: PathBuf,
}

fn route_witness_config() -> Result<Option<RouteWitnessConfig>, String> {
    let test_id_name = format!(
        "{}_TEST_ID",
        xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX
    );
    let output_dir_name = format!(
        "{}_OUTPUT_DIR",
        xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX
    );
    let test_id = std::env::var_os(test_id_name);
    let output_dir = std::env::var_os(output_dir_name);
    match (test_id, output_dir) {
        (None, None) => Ok(None),
        (Some(test_id), Some(output_dir)) => {
            let test_id = test_id
                .into_string()
                .map_err(|_| "route-witness harness test identity is not UTF-8".to_string())?;
            if test_id.is_empty() {
                return Err("route-witness harness test identity is empty".to_string());
            }
            let output_dir = PathBuf::from(output_dir);
            fs::create_dir_all(&output_dir).map_err(|error| {
                format!("failed to create route-witness output directory: {error}")
            })?;
            Ok(Some(RouteWitnessConfig {
                test_id,
                output_dir,
            }))
        }
        _ => Err("route-witness harness configuration is incomplete".to_string()),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TestTerminal { Passed, Failed, Skipped, TimedOut, Cancelled, NotExecuted }

impl TestTerminal {
    /// Every outcome, in the order of the final summary's counts.
    const ALL: [Self; 6] = [Self::Passed, Self::Failed, Self::Skipped, Self::TimedOut, Self::Cancelled, Self::NotExecuted];

    fn name(self) -> &'static str {
        match self {
            Self::Passed => "passed", Self::Failed => "failed", Self::Skipped => "skipped",
            Self::TimedOut => "timed_out", Self::Cancelled => "cancelled", Self::NotExecuted => "not_executed",
        }
    }
}

enum RunCompletion {
    Success,
    CaseFailure,
    CaseFailureWithCleanup(String),
    CaseFailureWithRunner(String),
    CoverageFailure(String),
    CleanupFailure(String),
    RunnerFailure(String),
    RequiredSkipped,
    Cancelled,
}

fn combine_run_errors(primary: &str, additional: &[(&str, Option<&str>)]) -> String {
    let mut detail = primary.to_owned();
    for (kind, error) in additional {
        if let Some(error) = error { detail.push_str(&format!("; {kind}: {error}")); }
    }
    detail
}

impl RunCompletion {
    fn select(cancelled: bool, cleanup: Option<&str>, runner: Option<&str>, coverage: Option<&str>, failed: bool, required_skipped: bool) -> Self {
        if cancelled { Self::Cancelled }
        else if let Some(error) = cleanup && failed {
            Self::CaseFailureWithCleanup(combine_run_errors(error, &[("runner failure", runner), ("coverage failure", coverage)]))
        }
        else if let Some(error) = runner && failed {
            Self::CaseFailureWithRunner(combine_run_errors(error, &[("coverage failure", coverage)]))
        }
        else if let (Some(coverage), Some(cleanup)) = (coverage, cleanup) {
            Self::CoverageFailure(combine_run_errors(coverage, &[("cleanup failure", Some(cleanup)), ("runner failure", runner)]))
        }
        else if let (Some(coverage), Some(runner)) = (coverage, runner) {
            Self::CoverageFailure(format!("{coverage}; runner failure: {runner}"))
        }
        else if let Some(error) = cleanup { Self::CleanupFailure(combine_run_errors(error, &[("runner failure", runner)])) }
        else if let Some(error) = runner { Self::RunnerFailure(error.to_owned()) }
        else if let Some(error) = coverage { Self::CoverageFailure(error.to_owned()) }
        else if failed { Self::CaseFailure }
        else if required_skipped { Self::RequiredSkipped }
        else { Self::Success }
    }

    fn status(&self) -> u8 {
        match self {
            Self::Success => 0,
            Self::CaseFailure | Self::CaseFailureWithCleanup(_) | Self::CaseFailureWithRunner(_) | Self::CoverageFailure(_) => 1,
            Self::CleanupFailure(_) | Self::RunnerFailure(_) | Self::RequiredSkipped => 2,
            Self::Cancelled => 130,
        }
    }

    fn reason(&self) -> xsh::host::json::Value {
        let (kind, detail) = match self {
            Self::CoverageFailure(error) => ("coverage_failure", error.as_str()),
            Self::CleanupFailure(error) | Self::CaseFailureWithCleanup(error) => ("cleanup_failure", error.as_str()),
            Self::RunnerFailure(error) | Self::CaseFailureWithRunner(error) => ("runner_failure", error.as_str()),
            Self::Cancelled => ("cancellation", "native test run interrupted"),
            _ => return xsh::host::json::Value::null(),
        };
        json_fields([("kind", json_string(kind)), ("detail", json_string(detail))])
    }
}

fn native_cancellation_output() -> Option<CliOutput> {
    cancellation_output().map(normalize_native_cancellation)
}

fn normalize_native_cancellation(mut output: CliOutput) -> CliOutput {
    output.status = 130;
    output
}

enum CaseLifecycle { Pending, Running, Finished(TestTerminal) }
enum EventOutput {
    Disabled,
    Open(fs::File),
    Failed(String),
    Worker(std::os::unix::net::UnixStream, PathBuf),
}

struct TestRunLedger {
    run_id: String,
    cases: BTreeMap<String, CaseLifecycle>,
    output: EventOutput,
    finished: bool,
}

/// The `event` of each schema-1 test lifecycle record, in stream order.
const RUN_STARTED: &str = "run_started";
const CASE_STARTED: &str = "case_started";
const CASE_FINISHED: &str = "case_finished";
const RUN_FINISHED: &str = "run_finished";
#[cfg(test)]
const EVENT_KINDS: [&str; 4] = [RUN_STARTED, CASE_STARTED, CASE_FINISHED, RUN_FINISHED];

fn json_string(value: impl Into<String>) -> xsh::host::json::Value {
    xsh::host::json::Value::from(value.into())
}
fn json_number(value: u64) -> xsh::host::json::Value {
    xsh::host::json::Value::from(value)
}
fn json_fields(fields: impl IntoIterator<Item = (&'static str, xsh::host::json::Value)>) -> xsh::host::json::Value {
    fields.into_iter().collect()
}
fn duration_ns(duration: Duration) -> Result<xsh::host::json::Value, String> {
    u64::try_from(duration.as_nanos()).map(json_number).map_err(|_| "test duration exceeds the schema-1 nanosecond range".to_owned())
}

fn test_event_record(run_id: &str, event: &'static str, fields: impl IntoIterator<Item = (&'static str, xsh::host::json::Value)>) -> xsh::host::json::Value {
    let mut record = BTreeMap::from([
        ("schema".to_owned(), json_number(1)),
        ("run_id".to_owned(), json_string(run_id)),
        ("event".to_owned(), json_string(event)),
    ]);
    record.extend(fields.into_iter().map(|(key, value)| (key.to_owned(), value)));
    record.into_iter().collect()
}

impl TestRunLedger {
    fn new(run_id: &str, ids: impl IntoIterator<Item = String>, path: Option<&Path>, workers: usize) -> Result<Self, String> {
        let mut cases = BTreeMap::new();
        for id in ids {
            if cases.insert(id.clone(), CaseLifecycle::Pending).is_some() { return Err(format!("duplicate discovered test ID: {id}")); }
        }
        let output = match path {
            Some(path) => EventOutput::Open(fs::OpenOptions::new().write(true).create_new(true).open(path)
                .map_err(|error| format!("cannot create test events {}: {error}", path.display()))?),
            None => EventOutput::Disabled,
        };
        Self::with_output(run_id, cases, output, workers)
    }

    fn with_output(run_id: &str, cases: BTreeMap<String, CaseLifecycle>, output: EventOutput, workers: usize) -> Result<Self, String> {
        let selected = cases.keys().cloned().map(json_string).collect::<xsh::host::json::Value>();
        let mut ledger = Self { run_id: run_id.to_owned(), cases, output, finished: false };
        Self::emit(&mut ledger.output, &ledger.run_id, RUN_STARTED, [("selected", selected), ("workers", json_number(workers as u64))])?;
        Ok(ledger)
    }

    fn emit(output: &mut EventOutput, run_id: &str, event: &'static str, fields: impl IntoIterator<Item = (&'static str, xsh::host::json::Value)>) -> Result<(), String> {
        if matches!(output, EventOutput::Disabled) { return Ok(()); }
        let record = test_event_record(run_id, event, fields);
        match output {
            EventOutput::Worker(stream, _) => file_isolation::write_receipt(stream, &record),
            EventOutput::Disabled => Ok(()),
            EventOutput::Failed(message) => Err(message.clone()),
            EventOutput::Open(file) => {
                let line = xsh::host::json::encode(&record)?;
                if let Err(error) = file.write_all(line.as_bytes()).and_then(|()| file.write_all(b"\n")).and_then(|()| file.flush()) {
                    let message = format!("cannot write test events: {error}");
                    *output = EventOutput::Failed(message.clone());
                    return Err(message);
                }
                Ok(())
            }
        }
    }

    fn start(&mut self, id: &str, worker: usize, offset: Duration) -> Result<(), String> {
        if self.finished { return Err("test started after the final summary".into()); }
        let state = self.cases.get_mut(id).ok_or_else(|| format!("unselected test started: {id}"))?;
        if !matches!(state, CaseLifecycle::Pending) { return Err(format!("test started more than once: {id}")); }
        Self::emit(&mut self.output, &self.run_id, CASE_STARTED, [("case_id", json_string(id)), ("worker", json_number(worker as u64)), ("start_offset_ns", duration_ns(offset)?)])?;
        if let EventOutput::Worker(stream, _) = &mut self.output { file_isolation::expect_admission(stream)?; }
        *state = CaseLifecycle::Running;
        Ok(())
    }

    fn finish(&mut self, id: &str, outcome: &TestOutcome) -> Result<(), String> {
        let terminal = match outcome.kind {
            TestOutcomeKind::Passed => TestTerminal::Passed,
            TestOutcomeKind::Failed(_) => TestTerminal::Failed,
            TestOutcomeKind::Skipped(_) => TestTerminal::Skipped,
            TestOutcomeKind::TimedOut { .. } => TestTerminal::TimedOut,
            TestOutcomeKind::Cancelled(_) => TestTerminal::Cancelled,
        };
        if let EventOutput::Worker(_, directory) = &self.output {
            file_isolation::write_outcome(directory, outcome)?;
            let mut extra = Vec::new();
            if let TestOutcomeKind::TimedOut { limit, .. } = &outcome.kind {
                extra.push(("limit_seconds", json_number(limit.as_secs())));
                extra.push(("limit_subsec_nanos", json_number(u64::from(limit.subsec_nanos()))));
            }
            return self.finish_case_fields(id, terminal, outcome.duration, outcome.kind.reason_with(""), extra);
        }
        self.finish_case(id, terminal, outcome.duration, outcome.kind.reason())
    }

    fn finish_case(&mut self, id: &str, terminal: TestTerminal, duration: Duration, reason: xsh::host::json::Value) -> Result<(), String> {
        self.finish_case_fields(id, terminal, duration, reason, [])
    }

    fn finish_case_fields(&mut self, id: &str, terminal: TestTerminal, duration: Duration, reason: xsh::host::json::Value, extra: impl IntoIterator<Item = (&'static str, xsh::host::json::Value)>) -> Result<(), String> {
        if self.finished { return Err("test finished after the final summary".into()); }
        let state = self.cases.get_mut(id).ok_or_else(|| format!("unselected test finished: {id}"))?;
        if !matches!(state, CaseLifecycle::Running) && !(matches!(state, CaseLifecycle::Pending) && terminal == TestTerminal::NotExecuted) {
            return Err(format!("test has an invalid terminal transition: {id}"));
        }
        *state = CaseLifecycle::Finished(terminal);
        Self::emit(&mut self.output, &self.run_id, CASE_FINISHED, [
            ("case_id", json_string(id)), ("outcome", json_string(terminal.name())),
            ("reason", reason), ("duration_ns", duration_ns(duration)?),
        ].into_iter().chain(extra))
    }

    fn settle(&mut self, reason: &str) -> Result<(), String> {
        let pending = self.cases.iter().filter_map(|(id, state)| match state {
            CaseLifecycle::Pending => Some((id.clone(), TestTerminal::NotExecuted)),
            CaseLifecycle::Running => Some((id.clone(), TestTerminal::Failed)),
            CaseLifecycle::Finished(_) => None,
        }).collect::<Vec<_>>();
        let mut failure = None;
        for (id, terminal) in pending {
            if let Err(error) = self.finish_case(&id, terminal, Duration::ZERO, json_fields([("kind", json_string(if terminal == TestTerminal::NotExecuted { "not_admitted" } else { "missing_result" })), ("detail", json_string(reason))])) {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    fn final_summary(&mut self, completion: RunCompletion, elapsed: Duration) -> Result<(), String> {
        if self.finished { return Err("test run emitted more than one final summary".into()); }
        if self.cases.values().any(|state| !matches!(state, CaseLifecycle::Finished(_))) { return Err("test run is missing mandatory terminal results".into()); }
        let mut counts = [0u64; 6];
        for state in self.cases.values() {
            let CaseLifecycle::Finished(terminal) = state else { unreachable!() };
            counts[*terminal as usize] += 1;
        }
        let status = completion.status();
        match &completion {
            RunCompletion::Success if [TestTerminal::Failed, TestTerminal::TimedOut, TestTerminal::Cancelled, TestTerminal::NotExecuted]
                .into_iter().any(|terminal| counts[terminal as usize] != 0) => {
                    return Err("successful test summary contradicts terminal outcomes".into());
                }
            RunCompletion::CaseFailure | RunCompletion::CaseFailureWithCleanup(_) | RunCompletion::CaseFailureWithRunner(_)
                if counts[TestTerminal::Failed as usize] == 0 && counts[TestTerminal::TimedOut as usize] == 0 => {
                return Err("failed test summary has no failed or timed-out outcome".into());
            }
            _ => {}
        }
        self.finished = true;
        let counts = TestTerminal::ALL.into_iter().zip(counts).map(|(terminal, count)| (terminal.name(), json_number(count)));
        Self::emit(&mut self.output, &self.run_id, RUN_FINISHED, [("status", json_number(u64::from(status))), ("reason", completion.reason()), ("selected", json_number(self.cases.len() as u64)), ("completed", json_number(self.cases.len() as u64)), ("counts", json_fields(counts)), ("duration_ns", duration_ns(elapsed)?)])
    }
}

const EXACT_IDS_FILE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Preparing a module keeps its compiled form alive until the worker discards
/// the entry's cases, so concurrent preparations multiply discovery memory.
const PREPARE_DISCOVERY_WORKERS: usize = 4;

fn read_exact_ids_file(path: &Path) -> Result<String, String> {
    read_manifest(path, "exact IDs file")
}

fn read_manifest(path: &Path, label: &str) -> Result<String, String> {
    let fd = rustix::fs::open(path, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC, Mode::empty()).map_err(|error| format!("cannot read {label} {}: {error}", path.display()))?;
    let file = fs::File::from(fd);
    if !file.metadata().map_err(|error| format!("cannot read {label} {}: {error}", path.display()))?.is_file() {
        return Err(format!("{label} {} must be a regular file", path.display()));
    }
    let mut bytes = Vec::new();
    file.take(EXACT_IDS_FILE_MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|error| format!("cannot read {label} {}: {error}", path.display()))?;
    if bytes.len() as u64 > EXACT_IDS_FILE_MAX_BYTES {
        return Err(format!("{label} {} exceeds 16 MiB", path.display()));
    }
    String::from_utf8(bytes).map_err(|error| format!("cannot read {label} {}: {error}", path.display()))
}

pub(crate) fn test_scripts(mut options: TestOptions) -> CliOutput {
    let command_start = options.impact_json.as_ref().map(|_| Instant::now());
    let mut phases = impact::Phases::default();
    if let Some(output) = native_cancellation_output() {
        return output;
    }
    if let Err(error) = impact::validate(&options) {
        return test_input_error(error);
    }
    if let Some(path) = &options.exact_ids_file {
        if !options.filters.is_empty() || options.exact || !options.exact_ids.is_empty() {
            return test_input_error("`--exact-ids-file` cannot combine with FILTER, `--exact`, or `--exact-id`".into());
        }
        let text = match read_exact_ids_file(path) {
            Ok(text) => text,
            Err(error) => return test_input_error(error),
        };
        let json = match deser_json::from_str::<xsh::host::json::Value>(&text) {
            Ok(json) => json,
            Err(error) => return test_input_error(format!("invalid exact IDs JSON in {}: {error}", path.display())),
        };
        let Some(ids) = json.as_seq() else {
            return test_input_error("exact IDs file must contain a nonempty JSON array of strings".into());
        };
        if ids.is_empty() {
            return test_input_error("exact IDs file must contain a nonempty JSON array of strings".into());
        }
        for id in ids {
            let Some(id) = id.as_str() else {
                return test_input_error("exact IDs file must contain a nonempty JSON array of strings".into());
            };
            options.exact_ids.push(id.to_owned());
        }
    }
    if options.exact && options.filters.is_empty() {
        return CliOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes("xsht: `--exact` requires FILTER\n"),
            trace_text: String::new(),
            syscall_summary: None,
        };
    }

    if !options.exact_ids.is_empty() && (!options.filters.is_empty() || options.exact) {
        return test_input_error("`--exact-id` cannot combine with FILTER or `--exact`".into());
    }
    if options.list && options.list_json {
        return test_input_error("`--list-json` cannot combine with `--list`".into());
    }
    if options.list_json && options.events_jsonl.is_some() {
        return test_input_error("`--events-jsonl` cannot combine with `--list-json`".into());
    }
    if options.list && options.events_jsonl.is_some() {
        return test_input_error("`--events-jsonl` cannot combine with `--list`".into());
    }
    if options.isolate_files && (options.list || options.list_json) {
        let listing = if options.list { "--list" } else { "--list-json" };
        return test_input_error(format!("`--isolate-files` cannot combine with `{listing}`, which runs no test"));
    }
    let selection = match NativeTestSelection::new(&options) {
        Ok(selection) => selection,
        Err(message) => return test_input_error(message),
    };
    let mut cases = Vec::new();
    let mut coverage_source_files: Vec<PathBuf> = Vec::new();
    let mut stdout = String::new();
    let stderr = String::new();

    let route_witness = match route_witness_config() {
        Ok(config) => config,
        Err(message) => {
            return CliOutput {
                status: 2,
                stdout: stdout.into_bytes(),
                stderr: text_bytes(format!("xsht: {message}\n")),
                trace_text: String::new(),
                syscall_summary: None,
            };
        }
    };

    if route_witness.is_some() && (options.isolate_files || options.worker_directory.is_some()) {
        return test_input_error("`--isolate-files` cannot collect route witness data".into());
    }

    let config = match load_config() {
        Ok(config) => config,
        Err(message) => {
            return CliOutput {
                status: 2,
                stdout: stdout.into_bytes(),
                stderr: text_bytes(format!("xsht: {message}\n")),
                trace_text: String::new(),
                syscall_summary: None,
            };
        }
    };
    let coverage_exclude = config.coverage.exclude.clone();
    let configs = ConfigCache::default();
    // A worker sends its traces to the runner, which reports the coverage.
    let report_coverage = options.collect_coverage() && options.worker_directory.is_none();
    if report_coverage && (options.coverage || options.coverage_json_out.is_some()) {
        match discover_scripts(&[], &config, &configs, DiscoveryFor::Scripts) {
            Ok(files) => coverage_source_files = files,
            Err(message) => {
                return CliOutput {
                    status: 2,
                    stdout: stdout.into_bytes(),
                    stderr: text_bytes(format!("xsht: {message}\n")),
                    trace_text: String::new(),
                    syscall_summary: None,
                };
            }
        }
    }
    if let Some(root) = config.test_roots.iter().find(|root| !Path::new(root.as_str()).exists()) {
        return test_input_error(format!("`test_roots` entry does not exist: {root}"));
    }
    let test_roots: Vec<PathBuf> = if let Some(file) = options.worker_directory.as_deref().and_then(file_isolation::worker_file) {
        vec![file]
    } else if config.test_roots.is_empty() {
        vec![PathBuf::from("tests")]
    } else {
        config.test_roots.iter().map(PathBuf::from).collect()
    };
    let prepare_micros = command_start.map(|_| Arc::new(AtomicU64::new(0)));
    // Ordinary execution checks names here and prepares each file lazily at
    // run time; listings and single-file workers validate preparation once.
    let discover_prepare = options.list || options.list_json || options.worker_directory.is_some();
    let retain_prepared = options.worker_directory.is_some();
    match discover_native_tests(&test_roots, &configs, &selection, options.progress, discover_prepare, retain_prepared, prepare_micros.clone(), command_start.map(|_| &mut phases)) {
        Ok(native) => cases.extend(native),
        Err(NativeTestDiscoveryError::Cancelled) => {
            return native_cancellation_output()
                .expect("native test discovery only cancels after a signal request");
        }
        Err(NativeTestDiscoveryError::Failure(message)) => {
            if let Some(output) = native_cancellation_output() {
                return output;
            }
            return CliOutput {
                status: 2,
                stdout: stdout.into_bytes(),
                stderr: text_bytes(format!("xsht: {message}\n")),
                trace_text: String::new(),
                syscall_summary: None,
            };
        }
    }
    cases.sort_unstable_by(|left, right| left.id().cmp(right.id()));

    if options.exact
        && let Some(filter) = options.filters.iter().find(|filter| !cases.iter().any(|case| case.answers_exact_filter(filter)))
    {
        return CliOutput {
            status: 2,
            stdout: stdout.into_bytes(),
            stderr: text_bytes(format!(
                "xsht: no native tests matched exact filter: {filter}\n"
            )),
            trace_text: String::new(),
            syscall_summary: None,
        };
    }

    if !options.exact_ids.is_empty() {
        if let Some(TestCase::Invalid { id, message, .. }) = cases.iter().find(|case| matches!(case, TestCase::Invalid { .. })) {
            if let Some(directory) = &options.worker_directory {
                return file_isolation::report_unprepared(directory, message);
            }
            return test_input_error(format!("invalid selected native test module {id}:\n{message}"));
        }
        let available = cases.iter().map(TestCase::id).collect::<BTreeSet<_>>();
        for id in &options.exact_ids {
            if !available.contains(id.as_str()) {
                return test_input_error(format!("missing exact test ID: {id}"));
            }
        }
    }
    if !options.list && !options.list_json
        && !cases.iter().any(|case| matches!(case, TestCase::Invalid { .. }))
        && let Some(filter) = options.filters.iter().find(|filter| !cases.iter().any(|case| case.id().contains(filter.as_str())))
    {
        return test_input_error(format!("no native tests matched filter: {filter}"));
    }

    // Listing and execution consume the same sorted inventory. In particular,
    // distinct native paths can have the same lossy displayed ID.
    if let Some(pair) = cases.windows(2).find(|pair| pair[0].id() == pair[1].id()) {
        return test_input_error(format!("duplicate discovered test ID: {}", pair[0].id()));
    }
    if options.list_json {
        let mut ids = Vec::with_capacity(cases.len());
        for case in &cases {
            if let Some(output) = native_cancellation_output() { return output; }
            ids.push(json_string(case.id()));
        }
        let json = match xsh::host::json::encode(&ids.into_iter().collect()) {
            Ok(json) => json,
            Err(error) => return test_input_error(format!("cannot encode test IDs: {error}")),
        };
        if let Some(output) = native_cancellation_output() { return output; }
        return CliOutput {
            status: 0,
            stdout: text_bytes(format!("{json}\n")),
            stderr: stderr.into_bytes(),
            trace_text: String::new(),
            syscall_summary: None,
        };
    }
    if options.list {
        for case in &cases {
            if let Some(output) = native_cancellation_output() {
                return output;
            }
            stdout.push_str(case.id());
            stdout.push('\n');
        }
        if let Some(output) = native_cancellation_output() { return output; }
        return CliOutput {
            status: 0,
            stdout: stdout.into_bytes(),
            stderr: stderr.into_bytes(),
            trace_text: String::new(),
            syscall_summary: None,
        };
    }

    if let Some(start) = command_start {
        phases.discovery_us = start.elapsed().as_micros() as u64 - phases.load_us - phases.check_prepare_us;
    }
    let mut impact = match impact::start(&options, &mut cases) {
        Ok(run) => run,
        Err(error) => return native_cancellation_output().unwrap_or_else(|| test_input_error(error)),
    };
    if let Some(output) = native_cancellation_output() { return output; }
    let run_id = test_run_id();
    let started = Instant::now();
    let ledger_workers = test_workers(&options, &cases);
    let ledger = new_test_ledger(&run_id, &cases, &options, ledger_workers);
    let mut ledger = match ledger {
        Ok(ledger) => ledger,
        Err(error) => return test_input_error(error),
    };
    // A worker shares standard output with the runner, which prints the results.
    let reports = options.worker_directory.is_none();
    let write_result = |id: &str, status: &str, duration| if reports { write_test_result(id, status, duration) };
    if reports { write_test_output(&format!("running {} tests\n", cases.len())); }
    let mut lifecycle_error = None;
    let mut cleanup_error = None;
    let mut coverage_error = None;
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut failure_details = Vec::new();
    let mut case_failed = false;
    let mut coverage = report_coverage
        .then(|| CoverageCollector::with_api_and_excludes(options.api, &coverage_exclude));
    if let Some(collector) = coverage.as_mut() {
        collector.register_source_files(&coverage_source_files);
        for case in &cases { collector.register_test(case.id()); }
    }
    let mut interrupted = None;
    let mut on_event = |event| {
        let (id, outcome) = match event {
            TestRunEvent::Started(id, worker, at) => {
                if let Err(error) = ledger.start(&id, worker, at.duration_since(started)) { lifecycle_error.get_or_insert(error); return false; }
                return true;
            }
            TestRunEvent::Finished(id, outcome) => (id, outcome),
        };
        if let Err(error) = ledger.finish(&id, &outcome) { lifecycle_error.get_or_insert(error); }
        if let Some(run) = impact.as_mut() { run.observe(&id, &outcome); }
        case_failed |= matches!(&outcome.kind, TestOutcomeKind::Failed(_) | TestOutcomeKind::TimedOut { .. });
        if let Some(error) = &outcome.cleanup_error { cleanup_error.get_or_insert(error.clone()); }
        if let Some(output) = native_cancellation_output() { interrupted = Some(output); }

        if options.nocapture {
            write_test_output(&bytes_text_lossy(&outcome.stdout));
            write_test_error(&bytes_text_lossy(&outcome.stderr));
        }
        if let Some(collector) = coverage.as_mut()
            && let Err(message) = ingest_coverage_trace(collector, &id, outcome.coverage_trace.as_ref())
        {
            failed += 1;
            coverage_error.get_or_insert(message.clone());
            write_test_output("test coverage ... FAILED\n");
            failure_details.push(("coverage".to_string(), message, Vec::new(), Vec::new()));
            if options.fail_fast {
                return false;
            }
        }
        let stop = match &outcome.kind {
            TestOutcomeKind::Passed => {
                passed += 1;
                write_result(&id, "ok", outcome.duration);
                false
            }
            TestOutcomeKind::Skipped(message) => {
                skipped += 1;
                let status = if message.is_empty() {
                    "skipped".to_string()
                } else {
                    format!("skipped: {message}")
                };
                write_result(&id, &status, outcome.duration);
                false
            }
            TestOutcomeKind::Failed(message) => {
                failed += 1;
                write_result(&id, "FAILED", outcome.duration);
                failure_details.push((id.clone(), message.clone(), outcome.stdout, outcome.stderr));
                options.fail_fast
            }
            TestOutcomeKind::Cancelled(message) => {
                write_result(&id, "CANCELLED", outcome.duration);
                if options.nocapture && !message.is_empty() { write_test_error(message); }
                true
            }
            TestOutcomeKind::TimedOut { limit, detail } => {
                failed += 1;
                write_result(&id, "TIMEOUT", outcome.duration);
                let mut message = format!("TIMEOUT after {}\n", format_test_duration(*limit));
                message.push_str(detail);
                failure_details.push((id.clone(), message, outcome.stdout, outcome.stderr));
                options.fail_fast
            }
        };
        !stop && interrupted.is_none() && lifecycle_error.is_none() && cleanup_error.is_none()
    };
    let execution_start = command_start.map(|_| Instant::now());
    let run_result = if options.isolate_files {
        let results = file_isolation::run_files(cases, &options, &mut on_event);
        if let Some(error) = results.cleanup { cleanup_error.get_or_insert(error); }
        results.runner.map_or(Ok(()), Err)
    } else {
        run_test_cases(cases, &run_id, &options, route_witness.as_ref(), &mut on_event)
    };
    if let Some(start) = execution_start {
        phases.execution_us = start.elapsed().as_micros() as u64;
    }
    terminate_child_groups();
    if let Err(error) = run_result { lifecycle_error.get_or_insert(error); }
    if interrupted.is_none() { interrupted = native_cancellation_output(); }
    let remainder_reason = if interrupted.is_some() { "run cancelled" }
        else if lifecycle_error.is_some() { "runner lifecycle failed" }
        else if cleanup_error.is_some() { "worker cleanup failed" }
        else { "stopped after the first failure" };
    if let Err(error) = ledger.settle(remainder_reason) { lifecycle_error.get_or_insert(error); }

    if let Some(path) = &options.coverage_json_out
        && let Some(collector) = coverage.as_ref()
        && let Err(message) = collector.write_json(path)
    {
        failed += 1;
        coverage_error.get_or_insert(message.clone());
        stdout.push_str("test coverage-json ... FAILED\n");
        failure_details.push(("coverage-json".to_string(), message, Vec::new(), Vec::new()));
    }

    if options.coverage
        && let Some(collector) = coverage.as_mut()
    {
        stdout.push('\n');
        match collector.try_render() {
            Ok(report) => stdout.push_str(&report),
            Err(message) => {
                failed += 1;
                coverage_error.get_or_insert(message.clone());
                stdout.push_str("test coverage ... FAILED\n");
                failure_details.push(("coverage".to_string(), message, Vec::new(), Vec::new()));
            }
        }
    }

    if !failure_details.is_empty() {
        stdout.push_str("\nfailures:\n\n");
        for (id, message, captured_stdout, captured_stderr) in failure_details {
            stdout.push_str(&format!("---- {id} ----\n"));
            if !captured_stdout.is_empty() && !options.nocapture {
                stdout.push_str("stdout:\n");
                stdout.push_str(&bytes_text_lossy(&captured_stdout));
                if !captured_stdout.ends_with(b"\n") {
                    stdout.push('\n');
                }
            }
            if !captured_stderr.is_empty() && !options.nocapture {
                stdout.push_str("stderr:\n");
                stdout.push_str(&bytes_text_lossy(&captured_stderr));
                if !captured_stderr.ends_with(b"\n") {
                    stdout.push('\n');
                }
            }
            stdout.push_str(&message);
            if !message.ends_with('\n') {
                stdout.push('\n');
            }
            stdout.push('\n');
        }
    }

    if interrupted.is_none() { interrupted = native_cancellation_output(); }
    if interrupted.is_none() && lifecycle_error.is_none() && cleanup_error.is_none()
        && let Some(run) = &mut impact
        && let Err(error) = run.recheck(coverage.as_ref())
        && cancellation_requested_signal().is_none()
    {
        lifecycle_error = Some(error);
    }
    if interrupted.is_none() { interrupted = native_cancellation_output(); }
    let required_skipped = skipped > 0 && (!options.exact_ids.is_empty()
        || impact.as_ref().is_some_and(impact::Run::selected_only));
    let completion = RunCompletion::select(interrupted.is_some(), cleanup_error.as_deref(), lifecycle_error.as_deref(),
        coverage_error.as_deref(), case_failed, required_skipped);
    let mut status = completion.status();
    if let Err(error) = ledger.final_summary(completion, started.elapsed()) { lifecycle_error.get_or_insert(error); if status != 130 && status != 1 { status = 2; } }
    let mut stderr = stderr;
    if interrupted.is_none() && lifecycle_error.is_none() && cleanup_error.is_none()
        && let Some(run) = impact
    {
        if let Some(start) = command_start {
            phases.elapsed_us = start.elapsed().as_micros() as u64;
        }
        if let Some(micros) = &prepare_micros {
            phases.prepare_worker_us += micros.load(Ordering::Relaxed);
        }
        let result = run.finish(&options, status == 0, phases);
        if let Some(output) = native_cancellation_output() {
            status = output.status;
            interrupted = Some(output);
        } else if let Err(error) = result {
            stderr.push_str(&format!("xsht: {error}\n"));
            if status == 0 { status = 2; }
        }
    }
    let status_text = if interrupted.is_some() { "CANCELLED" }
        else if failed > 0 { "FAILED" }
        else if status != 0 { "INCOMPLETE" }
        else { "ok" };
    stdout.push_str(&format!(
        "test result: {status_text}. {passed} passed; {failed} failed; {skipped} skipped\n"
    ));
    if let Some(output) = interrupted { stderr.push_str(&bytes_text_lossy(&output.stderr)); }
    for error in lifecycle_error.into_iter().chain(cleanup_error) { stderr.push_str(&format!("xsht: {error}\n")); }
    // The runner reports what a worker's receipt already says.
    if !reports {
        stdout.clear();
        stderr.clear();
    }
    CliOutput {
        status,
        stdout: stdout.into_bytes(),
        stderr: stderr.into_bytes(),
        trace_text: String::new(),
        syscall_summary: None,
    }
}

fn test_input_error(message: String) -> CliOutput {
    CliOutput { status: 2, stdout: Vec::new(), stderr: text_bytes(format!("xsht: {message}\n")), trace_text: String::new(), syscall_summary: None }
}

fn test_workers(options: &TestOptions, cases: &[TestCase]) -> usize {
    if options.isolate_files { return file_isolation::worker_count(options, cases); }
    test_jobs(options, cases.len())
}

fn new_test_ledger(run_id: &str, cases: &[TestCase], options: &TestOptions, workers: usize) -> Result<TestRunLedger, String> {
    if let Some(directory) = &options.worker_directory {
        let output = EventOutput::Worker(file_isolation::connect_worker()?, directory.clone());
        let cases = cases.iter().map(|case| (case.id().to_owned(), CaseLifecycle::Pending)).collect();
        return TestRunLedger::with_output(run_id, cases, output, workers);
    }
    TestRunLedger::new(run_id, cases.iter().map(|case| case.id().to_owned()), options.events_jsonl.as_deref(), workers)
}

enum TestRunEvent { Started(String, usize, Instant), Finished(String, TestOutcome) }

fn run_test_cases<F>(
    cases: Vec<TestCase>, run_id: &str, options: &TestOptions,
    route_witness: Option<&RouteWitnessConfig>, mut on_event: F,
) -> Result<(), String>
where F: FnMut(TestRunEvent) -> bool {
    let stopped = Arc::new(AtomicBool::new(false));
    let jobs = test_jobs(options, cases.len());
    if jobs <= 1 {
        for (index, case) in cases.into_iter().enumerate() {
            if cancellation_requested_signal().is_some() { break; }
            let id = case.id().to_owned();
            if !on_event(TestRunEvent::Started(id.clone(), 0, Instant::now())) { break; }
            let outcome = run_test_case(case, index, run_id, options, route_witness, &stopped)?;
            if !on_event(TestRunEvent::Finished(id, outcome)) { break; }
        }
        return Ok(());
    }
    run_test_cases_parallel(cases, run_id, options, route_witness, jobs, stopped, on_event)
}

fn test_jobs(options: &TestOptions, cases_len: usize) -> usize {
    if cases_len <= 1 || options.fail_fast || options.nocapture {
        return 1;
    }
    options
        .jobs
        .unwrap_or_else(default_test_jobs)
        .min(cases_len)
}

fn default_test_jobs() -> usize {
    let logical = std::thread::available_parallelism().map_or(1, usize::from);
    default_test_jobs_for(logical.min(allowed_physical_cores().unwrap_or(logical)))
}

/// Use one worker per visible core up to a fixed cap to scale large test runs
/// while bounding evaluator stacks and nested test subprocesses.
fn default_test_jobs_for(cores: usize) -> usize {
    cores.clamp(1, 32)
}

#[cfg(target_os = "linux")]
fn allowed_physical_cores() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let allowed = status.lines().find_map(|line| line.strip_prefix("Cpus_allowed_list:"))?;
    distinct_cores(allowed.trim(), |cpu| {
        std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list")).ok()
    })
}

#[cfg(not(target_os = "linux"))]
fn allowed_physical_cores() -> Option<usize> {
    None
}

#[cfg(any(target_os = "linux", test))]
fn distinct_cores(allowed: &str, siblings: impl Fn(usize) -> Option<String>) -> Option<usize> {
    let mut cores = std::collections::BTreeSet::new();
    for range in allowed.split(',') {
        let (start, end) = match range.split_once('-') {
            Some((start, end)) => (start.parse::<usize>().ok()?, end.parse::<usize>().ok()?),
            None => {
                let cpu = range.parse::<usize>().ok()?;
                (cpu, cpu)
            }
        };
        for cpu in start..=end {
            cores.insert(siblings(cpu)?.trim().to_string());
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

fn run_test_cases_parallel<F>(
    cases: Vec<TestCase>, run_id: &str, options: &TestOptions,
    route_witness: Option<&RouteWitnessConfig>, jobs: usize, stopped: Arc<AtomicBool>, mut on_event: F,
) -> Result<(), String>
where F: FnMut(TestRunEvent) -> bool {
    let queue = Arc::new((Mutex::new(ParallelTestQueue::new(cases, jobs)), Condvar::new()));
    let (tx, rx) = mpsc::sync_channel(jobs * 2);
    let options = Arc::new(options.clone());
    let route_witness = Arc::new(route_witness.cloned());
    let run_id = Arc::new(run_id.to_owned());
    let fatal = Arc::new(Mutex::new(None::<String>));
    let mut workers = Vec::new();
    let mut failure = None;
    // With an event file, a queued start isn't enough: an abort in the
    // evaluator could kill the writer before it names the running test.
    // Reuse one reply channel per worker, only when recording events.
    let mut admissions = Vec::new();
    for worker in 0..jobs {
        let admitted = options.events_jsonl.as_ref().map(|_| {
            let (reply, admitted) = mpsc::sync_channel(1);
            admissions.push(reply);
            admitted
        });
        let queue = Arc::clone(&queue);
        let tx = tx.clone();
        let options = Arc::clone(&options);
        let route_witness = Arc::clone(&route_witness);
        let run_id = Arc::clone(&run_id);
        let worker_stopped = Arc::clone(&stopped);
        let fatal = Arc::clone(&fatal);
        match std::thread::Builder::new().name(format!("xsht-test-worker-{worker}")).spawn(move || {
            loop {
                let work = {
                    let (state, available) = &*queue;
                    let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    loop {
                        if worker_stopped.load(Ordering::Acquire) || cancellation_requested_signal().is_some() { break None; }
                        if let Some(work) = state.take_next() { break Some(work); }
                        if state.is_complete() { break None; }
                        state = available.wait_timeout(state, Duration::from_millis(50)).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
                    }
                };
                let Some((file_index, index, case)) = work else { break };
                let _lease = ActiveTestLease { queue: &queue, file_index };
                let id = case.id().to_owned();
                if tx.send(TestRunEvent::Started(id.clone(), worker, Instant::now())).is_err() { break; }
                if let Some(reply) = &admitted && reply.recv() != Ok(true) { break; }
                let outcome = match run_test_case(case, index, &run_id, &options, route_witness.as_ref().as_ref(), &worker_stopped) {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        let mut slot = fatal.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        slot.get_or_insert(error);
                        drop(slot);
                        worker_stopped.store(true, Ordering::Release);
                        queue.1.notify_all();
                        break;
                    }
                };
                if tx.send(TestRunEvent::Finished(id, outcome)).is_err() { break; }
            }
        }) {
            Ok(handle) => workers.push(handle),
            Err(error) => { failure = Some(format!("cannot start native test worker: {error}")); stopped.store(true, Ordering::Release); break; }
        }
    }
    drop(tx);
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(event) => {
                let reply = match &event {
                    TestRunEvent::Started(_, worker, _) => admissions.get(*worker),
                    TestRunEvent::Finished(..) => None,
                };
                let accepted = on_event(event);
                if let Some(reply) = reply { let _ = reply.send(accepted); }
                if !accepted && !stopped.swap(true, Ordering::AcqRel) {
                    queue.1.notify_all();
                    terminate_child_groups();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancellation_escalated_signal().is_some() { unsafe { libc::_exit(130) }; }
                if cancellation_requested_signal().is_some() && !stopped.swap(true, Ordering::AcqRel) {
                    queue.1.notify_all();
                    terminate_child_groups();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    for worker in workers {
        if let Err(panic) = worker.join() { failure.get_or_insert_with(|| format!("native test worker panicked: {}", test_panic_message(panic))); }
    }
    if let Some(error) = fatal.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
        return Err(error);
    }
    failure.map_or(Ok(()), Err)
}

fn test_panic_message(panic: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = panic.downcast_ref::<String>() { message.clone() }
    else if let Some(message) = panic.downcast_ref::<&str>() { (*message).to_owned() }
    else { "non-string panic payload".to_owned() }
}

struct ActiveTestLease<'queue> {
    queue: &'queue Arc<(Mutex<ParallelTestQueue>, Condvar)>,
    file_index: usize,
}

impl Drop for ActiveTestLease<'_> {
    fn drop(&mut self) {
        let (state, work_available) = &**self.queue;
        state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .finish(self.file_index);
        work_available.notify_all();
    }
}

struct TestFileQueue {
    cases: VecDeque<(usize, TestCase)>,
    active: usize,
    ready: bool,
    priority: bool,
}

struct ParallelTestQueue {
    files: Vec<TestFileQueue>,
    ready_files: VecDeque<usize>,
    waiting_files: VecDeque<usize>,
    open_files: usize,
    window: usize,
    pending: usize,
    active: usize,
    per_file_limit: usize,
}

impl ParallelTestQueue {
    fn new(cases: Vec<TestCase>, jobs: usize) -> Self {
        let mut files: Vec<TestFileQueue> = Vec::new();
        let mut file_indexes = BTreeMap::<String, usize>::new();
        for (index, case) in cases.into_iter().enumerate() {
            let file_index = if let Some(&file_index) = file_indexes.get(case.file()) {
                file_index
            } else {
                let file_index = files.len();
                file_indexes.insert(case.file().to_owned(), file_index);
                files.push(TestFileQueue {
                    cases: VecDeque::new(),
                    active: 0,
                    ready: false,
                    priority: false,
                });
                file_index
            };
            files[file_index].cases.push_back((index, case));
        }

        for file in &mut files {
            file.priority = file.cases.len() >= 256;
        }
        let pending = files
            .iter()
            .map(|file| file.cases.len())
            .sum();
        let mut order: Vec<_> = (0..files.len()).collect();
        order.sort_by_key(|&index| std::cmp::Reverse(files[index].cases.len().max(255)));
        let mut queue = Self {
            files,
            ready_files: VecDeque::new(),
            waiting_files: order.into(),
            open_files: 0,
            window: jobs.max(1),
            pending,
            active: 0,
            per_file_limit: (jobs / 2).clamp(8, 16),
        };
        queue.open_waiting();
        queue
    }

    fn take_next(&mut self) -> Option<(usize, usize, TestCase)> {
        let file_index = self.ready_files.pop_front()?;
        let file = &mut self.files[file_index];
        file.ready = false;
        let (index, case) = file
            .cases
            .pop_front()
            .expect("a ready file must have a pending test");
        file.active += 1;
        self.active += 1;
        self.pending -= 1;
        self.enqueue_if_ready(file_index);
        Some((file_index, index, case))
    }

    fn finish(&mut self, file_index: usize) {
        let file = &mut self.files[file_index];
        debug_assert!(file.active > 0);
        file.active -= 1;
        self.active -= 1;
        if file.cases.is_empty() && file.active == 0 {
            self.open_files -= 1;
            self.open_waiting();
        } else {
            self.enqueue_if_ready(file_index);
        }
    }

    /// Keep at most one file per worker open, so each worker's lazily prepared
    /// module is released before the next file's module is prepared.
    fn open_waiting(&mut self) {
        while self.open_files < self.window {
            let Some(file_index) = self.waiting_files.pop_front() else { break };
            self.open_files += 1;
            self.enqueue_if_ready(file_index);
        }
    }

    fn enqueue_if_ready(&mut self, file_index: usize) {
        let file = &mut self.files[file_index];
        if !file.cases.is_empty() && file.active < self.per_file_limit && !file.ready {
            file.ready = true;
            if file.priority {
                self.ready_files.push_front(file_index);
            } else {
                self.ready_files.push_back(file_index);
            }
        }
    }

    fn is_complete(&self) -> bool {
        self.pending == 0 && self.active == 0
    }
}

enum TestCase {
    Native(NativeTestCase),
    /// A checked test whose prepared program is held lazily per source file.
    Listed {
        id: String,
        file: String,
        inputs: Option<impact::Inputs>,
        name: String,
        has_ctx: bool,
        module_path: Option<Arc<OsString>>,
        prepare: Option<Arc<LazyNativeFile>>,
    },
    Invalid { id: String, file: String, message: String },
}

impl TestCase {
    fn without_prepared(self) -> Self {
        match self {
            Self::Native(case) => Self::Listed {
                id: case.id,
                file: case.file,
                inputs: case.inputs,
                name: case.name,
                has_ctx: case.has_ctx,
                module_path: case.module_path,
                prepare: None,
            },
            other => other,
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Native(case) => &case.id,
            Self::Listed { id, .. } | Self::Invalid { id, .. } => id,
        }
    }

    fn file(&self) -> &str {
        match self {
            Self::Native(case) => &case.file,
            Self::Listed { file, .. } | Self::Invalid { file, .. } => file,
        }
    }

    fn answers_exact_filter(&self, filter: &str) -> bool {
        match self {
            Self::Native(NativeTestCase { id, .. }) | Self::Listed { id, .. } => id == filter,
            Self::Invalid { id, .. } => id_is_in_file(filter, id),
        }
    }
}

fn id_is_in_file(id: &str, file: &str) -> bool {
    id.strip_prefix(file).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

#[derive(Clone)]
struct NativeTestCase {
    inputs: Option<impact::Inputs>,
    id: String,
    file: String,
    name: String,
    prepared: Arc<PreparedTestProgram>,
    has_ctx: bool,
    module_path: Option<Arc<OsString>>,
}

struct TestOutcome {
    kind: TestOutcomeKind,
    duration: Duration,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    coverage_trace: Option<CoverageTrace>,
    cleanup_error: Option<String>,
}

struct CoverageTrace {
    paths: Option<ImpactPaths>,
    text: String,
    error: Option<String>,
}

fn ingest_coverage_trace(collector: &mut CoverageCollector, id: &str, trace: Option<&CoverageTrace>) -> Result<(), String> {
    let result = collector.ingest_test(id, trace.map(|trace| trace.text.as_str()));
    if let Some(error) = trace.and_then(|trace| trace.error.as_ref()) {
        collector.mark_test_incomplete(id);
        return result.and(Err(error.clone()));
    }
    result
}

enum TestOutcomeKind {
    Passed,
    Failed(String),
    Skipped(String),
    Cancelled(String),
    TimedOut {
        limit: Duration,
        detail: String,
    },
}

/// Only explicitly registered declarations are harness entrypoints.
fn registered_test_declaration(program: &ArenaProgram, id: StmtId) -> Option<FunctionDefId> {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::ProcDef(def) if program.arena.function_def(def).test_declaration => {
            Some(def)
        }
        _ => None,
    }
}

/// One selection is shared by discovery and by the listing and execution paths
/// that consume its cases. Manifest IDs remain opaque, including their paths.
enum NativeTestSelection<'a> {
    All,
    Impact(&'a [String]),
    Fuzzy(&'a [String]),
    LegacyExact(&'a [String]),
    ExactIds(BTreeSet<&'a str>),
}

impl<'a> NativeTestSelection<'a> {
    fn new(options: &'a TestOptions) -> Result<Self, String> {
        if !options.exact_ids.is_empty() {
            let mut ids = BTreeSet::new();
            for id in &options.exact_ids {
                if id.is_empty() { return Err("exact test ID must not be empty".into()); }
                if !ids.insert(id.as_str()) { return Err(format!("duplicate exact test ID: {id}")); }
            }
            return Ok(Self::ExactIds(ids));
        }
        Ok(if options.record_impact.is_some() || options.affected.is_some() {
            Self::Impact(&options.filters)
        } else if options.filters.is_empty() {
            Self::All
        } else if options.exact {
            Self::LegacyExact(&options.filters)
        } else {
            Self::Fuzzy(&options.filters)
        })
    }

    fn matches_id(&self, id: &str) -> bool {
        match self {
            Self::All | Self::Impact([]) => true,
            Self::Fuzzy(filters) | Self::Impact(filters) => filters.iter().any(|filter| id.contains(filter.as_str())),
            Self::LegacyExact(filters) => filters.iter().any(|filter| id == filter),
            Self::ExactIds(ids) => ids.contains(id),
        }
    }

    fn exact_ids_select_file(ids: &BTreeSet<&str>, file: &str) -> bool {
        use std::ops::Bound::{Included, Unbounded};

        if ids.contains(file) { return true; }
        // Search at the complete prefix, not the first ID starting with FILE.
        // A path may itself contain :: and other identifiers may sort between
        // FILE and FILE::. No ID is split to guess its file name.
        let prefix = format!("{file}::");
        ids.range::<str, _>((Included(prefix.as_str()), Unbounded))
            .next()
            .is_some_and(|id| id.starts_with(&prefix))
    }

    fn matches_invalid_file(&self, file: &str) -> bool {
        match self {
            Self::ExactIds(ids) => Self::exact_ids_select_file(ids, file),
            _ => self.matches_id(file),
        }
    }

    /// Whether a filter can select an ID before parsing the file. A test name
    /// has no `:` and appears verbatim in its source.
    fn may_select_file(&self, file: &str, mut read_source: impl FnMut() -> Option<String>) -> bool {
        match self {
            Self::All | Self::Impact([]) => true,
            Self::ExactIds(ids) => Self::exact_ids_select_file(ids, file),
            Self::LegacyExact(filters) => filters.iter().any(|filter| id_is_in_file(filter, file)),
            Self::Fuzzy(filters) | Self::Impact(filters) => {
                let mut text = None;
                filters.iter().any(|filter| {
                    if file.contains(filter.as_str()) || file.contains(':') {
                        return true;
                    }
                    match filter.split_once(':') {
                        Some((before_separator, _)) => file.ends_with(before_separator),
                        None => text.get_or_insert_with(&mut read_source).as_deref().is_none_or(|text| text.contains(filter.as_str())),
                    }
                })
            }
        }
    }
}

fn test_file_matches(
    program: &ArenaProgram,
    statements: ArenaRange,
    file: &str,
    selection: &NativeTestSelection<'_>,
) -> bool {
    selection.matches_invalid_file(file)
        || program.arena.stmt_ids(statements).any(|id| {
            let kind = match program.arena.stmt(id).kind {
                ArenaStmtKind::Export(inner) => program.arena.stmt(inner).kind,
                kind => kind,
            };
            let ArenaStmtKind::ProcDef(def) = kind else {
                return false;
            };
            let def = program.arena.function_def(def);
            (def.test_declaration || def.name.as_str().starts_with("test_"))
                && selection.matches_id(&format!("{file}::{}", def.name))
        })
}

fn test_top_level_diagnostics(program: &ArenaProgram, statements: ArenaRange) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for id in program.arena.stmt_ids(statements) {
        if !test_top_level_allowed(program, id) {
            let span = program.arena.stmt(id).span;
            diagnostics.push(
                Diagnostic::error(
                    "test files cannot run top-level commands, mutation, or control flow",
                )
                .with_code(DiagnosticCode::CheckTestTopLevel)
                .with_label(Label::primary(span, "not allowed at test file top level")),
            );
        }
    }
    diagnostics
}

fn test_top_level_allowed(program: &ArenaProgram, id: StmtId) -> bool {
    match program.arena.stmt(id).kind {
        ArenaStmtKind::Use(_)
        | ArenaStmtKind::Let { .. }
        | ArenaStmtKind::Const { .. }
        | ArenaStmtKind::TypeDef(_)
        | ArenaStmtKind::ErrorDef(_)
        | ArenaStmtKind::ProcDef(_)
        | ArenaStmtKind::PureDef(_)
        | ArenaStmtKind::StreamDef(_) => true,
        ArenaStmtKind::Export(inner) => test_top_level_allowed(program, inner),
        ArenaStmtKind::Var { .. }
        | ArenaStmtKind::Assign { .. }
        | ArenaStmtKind::CliMain(_)
        | ArenaStmtKind::SignalHook(_)
        | ArenaStmtKind::Return(_)
        | ArenaStmtKind::Yield(_)
        | ArenaStmtKind::YieldDelegate(_)
        | ArenaStmtKind::Defer(_, _)
        | ArenaStmtKind::If { .. }
        | ArenaStmtKind::While { .. }
        | ArenaStmtKind::For { .. }
        | ArenaStmtKind::Loop { .. }
        | ArenaStmtKind::Guard { .. }
        | ArenaStmtKind::Sugar { .. }
        | ArenaStmtKind::Assert { .. }
        | ArenaStmtKind::Break { .. }
        | ArenaStmtKind::Continue
        | ArenaStmtKind::Exit(_)
        | ArenaStmtKind::Match { .. }
        | ArenaStmtKind::Command(_)
        | ArenaStmtKind::TailBareIdent(_)
        | ArenaStmtKind::Expr(_) => false,
    }
}

fn native_test_signature_uses_ctx(
    program: &ArenaProgram,
    id: FunctionDefId,
) -> Result<bool, String> {
    let def = program.arena.function_def(id);
    if !Type::from_arena(&program.arena, def.return_ty).is_result_unit() {
        return Err("native test entrypoint must return Result[Unit]".to_string());
    }
    match program.arena.params(def.params) {
        [] => Ok(false),
        [param]
            if !param.rest
                && param.default.is_none()
                && param
                    .annotation
                    .is_some_and(|ty| program.arena.type_expr_named(ty, "TestContext")) =>
        {
            Ok(true)
        }
        [_] => Err("native test entrypoint parameter must be TestContext".to_string()),
        _ => Err("native test entrypoint accepts at most one TestContext parameter".to_string()),
    }
}

struct NativeTestFile {
    path: PathBuf,
    module_roots: Vec<PathBuf>,
    child_module_path: Option<Arc<OsString>>,
}

struct LazyNativeFile {
    file: Arc<NativeTestFile>,
    prepared: OnceLock<Result<Arc<PreparedTestProgram>, String>>,
    prepare_micros: Option<Arc<AtomicU64>>,
}

impl LazyNativeFile {
    fn new(file: Arc<NativeTestFile>, prepare_micros: Option<Arc<AtomicU64>>) -> Self {
        Self { file, prepared: OnceLock::new(), prepare_micros }
    }

    /// Load, check and prepare this source file once for every case it owns.
    fn prepared(&self) -> Result<Arc<PreparedTestProgram>, String> {
        self.prepared
            .get_or_init(|| {
                let started = Instant::now();
                let prepared = prepare_native_test_file(&self.file);
                if let Some(micros) = &self.prepare_micros {
                    micros.fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
                }
                prepared
            })
            .clone()
    }
}

fn prepare_native_test_file(file: &NativeTestFile) -> Result<Arc<PreparedTestProgram>, String> {
    let file_name = file.path.to_string_lossy().into_owned();
    let bytes = fs::read(&file.path).map_err(|err| format!("failed to read test file: {err}"))?;
    let inputs = vec![ArenaEntryInput {
        path: Some(file.path.clone()),
        file: file_name,
        bytes,
        module_roots: file.module_roots.clone(),
    }];
    let workspace = parse_load_entries_shared_arena_only_with_cancellation(inputs, || {
        cancellation_requested_signal().is_some()
    })
    .map_err(|LoadCancelled| "test preparation cancelled".to_string())?;
    let entry = workspace
        .entries
        .first()
        .ok_or_else(|| "native test file produced no loaded entry".to_string())?;
    if !entry.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&entry.diagnostics, &workspace.sources));
    }
    let session = CheckSession::new(Arc::clone(&workspace.program), Arc::clone(&workspace.sources));
    let view = session.view_for_root(entry.statements, entry.source_id);
    let checked = session.check_view(&view, CheckOptions::for_execution());
    if !checked.diagnostics.is_empty() {
        return Err(DiagnosticRenderer::new().render(&checked.diagnostics, &workspace.sources));
    }
    let program = view.program();
    let declarations = Checker::compact_declarations(program, checked);
    let module_path = file.child_module_path.clone();
    Evaluator::new_with_shared_sources(Vec::new(), Arc::clone(&workspace.sources))
        .with_module_roots(file.module_roots.clone())
        .with_native_test_host(Arc::new(move |request| {
            native_test_host(request, module_path.as_deref())
        }))
        .prepare_test_program_for_view(&view, entry.source_id, declarations)
        .map(Arc::new)
        .map_err(|diagnostic| DiagnosticRenderer::new().render(&[diagnostic], &workspace.sources))
}

enum NativeTestDiscoveryError {
    Cancelled,
    Failure(String),
}

fn discover_native_tests(
    roots: &[PathBuf],
    configs: &ConfigCache,
    selection: &NativeTestSelection<'_>,
    progress: bool,
    prepare: bool,
    retain_prepared: bool,
    prepare_micros: Option<Arc<AtomicU64>>,
    phases: Option<&mut impact::Phases>,
) -> Result<Vec<TestCase>, NativeTestDiscoveryError> {
    if progress {
        write_test_error("xsht: finding native test files\n");
    }
    let mut files = Vec::new();
    for root in roots {
        if root.exists() {
            collect_xsh_files(root, configs, DiscoveryFor::Scripts, &mut files)
                .map_err(NativeTestDiscoveryError::Failure)?;
        }
    }
    files.sort_unstable();
    files.dedup();

    let mut test_files = Vec::new();
    for file in files {
        if cancellation_requested_signal().is_some() {
            return Err(NativeTestDiscoveryError::Cancelled);
        }
        let file_name = file.to_string_lossy().into_owned();
        if !selection.may_select_file(&file_name, || fs::read_to_string(&file).ok()) {
            continue;
        }
        let nearest_config = configs
            .nearest_config_for_file(&file)
            .map_err(NativeTestDiscoveryError::Failure)?;
        let module_roots = FileToolConfig::new(nearest_config).module_roots();
        let child_module_path = child_module_path(&module_roots);
        test_files.push(Arc::new(NativeTestFile {
            path: file,
            module_roots,
            child_module_path,
        }));
    }
    if test_files.is_empty() {
        if progress {
            write_test_error("xsht: no native test files selected\n");
        }
        return Ok(Vec::new());
    }
    if progress {
        write_test_error(&format!("xsht: native test files to load: {}\n", test_files.len()));
    }

    let load_start = phases.as_ref().map(|_| Instant::now());
    let mut reports: Vec<Option<Vec<TestCase>>> =
        (0..test_files.len()).map(|_| None).collect();
    let mut inputs = Vec::new();
    let mut entry_file_indices = Vec::new();
    for (file_index, file) in test_files.iter().enumerate() {
        if cancellation_requested_signal().is_some() {
            return Err(NativeTestDiscoveryError::Cancelled);
        }
        let file_name = file.path.to_string_lossy().into_owned();
        let bytes = match fs::read(&file.path) {
            Ok(bytes) => bytes,
            Err(err) => {
                reports[file_index] = Some(if selection.matches_invalid_file(&file_name) {
                    vec![TestCase::Invalid {
                        file: file_name.clone(),
                        id: file_name,
                        message: format!("failed to read test file: {err}"),
                    }]
                } else {
                    Vec::new()
                });
                continue;
            }
        };
        inputs.push(ArenaEntryInput {
            path: Some(file.path.clone()),
            file: file_name,
            bytes,
            module_roots: file.module_roots.clone(),
        });
        entry_file_indices.push(file_index);
    }

    let workspace = parse_load_entries_shared_arena_only_with_cancellation(inputs, || {
        cancellation_requested_signal().is_some()
    })
    .map_err(|LoadCancelled| NativeTestDiscoveryError::Cancelled)?;
    let check_start = load_start.map(|_| Instant::now());
    let session = CheckSession::new(Arc::clone(&workspace.program), Arc::clone(&workspace.sources));
    assert_eq!(
        workspace.entries.len(),
        entry_file_indices.len(),
        "shared native-test loader returned a different entry count"
    );

    // Loading uses one immutable workspace so roots can share module records.
    // Keep checking bounded and restore sorted file order after workers finish.
    let total = workspace.entries.len();
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(if prepare { PREPARE_DISCOVERY_WORKERS } else { 32 })
        .min(total);
    let next_entry = AtomicUsize::new(0);
    if progress {
        write_test_error(&format!("xsht: native test files to check: {total}\n"));
    }
    let mut entry_reports = std::thread::scope(|scope| {
        let (report_tx, report_rx) = crossbeam_channel::unbounded();
        for _ in 0..worker_count {
            let report_tx = report_tx.clone();
            let (workspace, session, files, entry_file_indices, next_entry, prepare_micros) = (
                &workspace,
                &session,
                &test_files,
                &entry_file_indices,
                &next_entry,
                &prepare_micros,
            );
            std::thread::Builder::new()
                .name("xsht-test-discover".to_string())
                .stack_size(FRONTEND_WORKER_STACK_BYTES)
                .spawn_scoped(scope, move || loop {
                    if native_cancellation_output().is_some() {
                        break;
                    }
                    let entry_index = next_entry.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = workspace.entries.get(entry_index) else {
                        break;
                    };
                    let file_index = entry_file_indices[entry_index];
                    let mut times = EntryTimes::default();
                    let cases = discover_native_test_entry(
                        workspace,
                        session,
                        entry,
                        &files[file_index],
                        selection,
                        prepare,
                        prepare_micros.as_ref().map(Arc::clone),
                        check_start.map(|_| &mut times),
                    );
                    // Listings still prepare and validate each selected module, but
                    // must not hold every compiled form until discovery completes.
                    let cases = if retain_prepared { cases } else {
                        cases.into_iter().map(TestCase::without_prepared).collect()
                    };
                    if report_tx.send((file_index, cases, times)).is_err() {
                        break;
                    }
                })
                .expect("spawn native test discovery worker");
        }
        drop(report_tx);
        if !progress {
            return report_rx.iter().collect::<Vec<_>>();
        }
        let mut last_update = Instant::now();
        report_rx.iter().enumerate().map(|(index, report)| {
            let checked = index + 1;
            if checked < total && last_update.elapsed() >= Duration::from_secs(1) {
                write_test_error(&format!("xsht: checked {checked}/{total} native test files\n"));
                last_update = Instant::now();
            }
            report
        }).collect::<Vec<_>>()
    });
    if native_cancellation_output().is_some() {
        return Err(NativeTestDiscoveryError::Cancelled);
    }
    assert_eq!(
        entry_reports.len(),
        total,
        "native test discovery worker panicked"
    );
    if progress {
        write_test_error(&format!("xsht: checked {total}/{total} native test files\n"));
    }
    if let (Some(phases), Some(load), Some(check)) = (phases, load_start, check_start) {
        phases.load_us = check.duration_since(load).as_micros() as u64;
        phases.check_prepare_us = check.elapsed().as_micros() as u64;
        for (_, _, times) in &entry_reports {
            phases.check_worker_us += times.check_us;
            phases.prepare_worker_us += times.prepare_us;
        }
    }
    entry_reports.sort_unstable_by_key(|(file_index, _, _)| *file_index);
    for (file_index, cases, _) in entry_reports {
        reports[file_index] = Some(cases);
    }

    let mut cases = Vec::new();
    for report in reports {
        cases.extend(report.expect("every native test file must produce a report"));
    }
    Ok(cases)
}

#[derive(Default)]
struct EntryTimes {
    check_us: u64,
    prepare_us: u64,
}

fn discover_native_test_entry(
    workspace: &xsh::frontend::load::LoadedArenaWorkspace,
    session: &CheckSession,
    entry: &xsh::frontend::load::LoadedArenaEntry,
    file: &Arc<NativeTestFile>,
    selection: &NativeTestSelection<'_>,
    prepare: bool,
    prepare_micros: Option<Arc<AtomicU64>>,
    mut times: Option<&mut EntryTimes>,
) -> Vec<TestCase> {
    let file_name = file.path.to_string_lossy().into_owned();
    let program = workspace.program.as_ref();
    let statements = entry.statements;
    let mut cases = Vec::new();
    if !entry.diagnostics.is_empty() {
        if test_file_matches(program, statements, &file_name, selection) {
            cases.push(TestCase::Invalid {
                file: file_name.clone(),
                id: file_name,
                message: DiagnosticRenderer::new()
                    .render(&entry.diagnostics, &workspace.sources),
            });
        }
        return cases;
    }

    let mut top_level_errors = test_top_level_diagnostics(program, statements);
    for stmt_id in program.arena.stmt_ids(statements) {
        let kind = program.arena.stmt(stmt_id).kind;
        let def_id = match kind {
            ArenaStmtKind::ProcDef(def) => Some(def),
            ArenaStmtKind::Export(inner) => match program.arena.stmt(inner).kind {
                ArenaStmtKind::ProcDef(def) => Some(def),
                _ => None,
            },
            _ => None,
        };
        if let Some(def_id) = def_id {
            let def = program.arena.function_def(def_id);
            if !def.test_declaration
                && def.name.as_str().starts_with("test_")
                && native_test_signature_uses_ctx(program, def_id).is_ok()
            {
                top_level_errors.push(
                    Diagnostic::error("legacy native test proc requires migration: replace its signature with `test NAME { |ctx| ... }`; extract callable shared work into an ordinary helper")
                        .with_code(DiagnosticCode::CheckLegacyTestProc)
                        .with_label(Label::primary(program.arena.stmt(stmt_id).span, "keep the exact declared name to preserve the test ID")),
                );
            }
        }
    }

    if !top_level_errors.is_empty() {
        if test_file_matches(program, statements, &file_name, selection) {
            cases.push(TestCase::Invalid {
                file: file_name.clone(),
                id: file_name,
                message: DiagnosticRenderer::new()
                    .render(&top_level_errors, &workspace.sources),
            });
        }
        return cases;
    }

    let check_start = times.as_ref().map(|_| Instant::now());
    let view = session.view_for_root(statements, entry.source_id);
    let checked = session.check_view(&view, CheckOptions::for_execution());
    // The checked output owns the facts this entry needs; keeping the entry's
    // module record in the shared session would hold every file's checked form.
    session.release_root_record(entry.source_id);
    if let (Some(times), Some(start)) = (times.as_mut(), check_start) {
        times.check_us = start.elapsed().as_micros() as u64;
    }
    if !checked.diagnostics.is_empty() {
        if test_file_matches(view.program(), statements, &file_name, selection) {
            cases.push(TestCase::Invalid {
                file: file_name.clone(),
                id: file_name,
                message: DiagnosticRenderer::new()
                    .render(&checked.diagnostics, &workspace.sources),
            });
        }
        return cases;
    }

    let program = view.program();
    let imports = matches!(selection, NativeTestSelection::Impact(_)).then(||
        Arc::new(crate::xsht::cli::import_closure(&file_name, statements, program, &workspace.sources).1)
    );
    let mut matching_tests = Vec::new();
    for stmt_id in view.statement_ids() {
        let Some(def_id) = registered_test_declaration(program, stmt_id) else {
            continue;
        };
        let name = program.arena.function_def(def_id).name;
        let id = format!("{file_name}::{name}");
        if selection.matches_id(&id) {
            let inputs = imports.as_ref().map(|imports| {
                let def = program.arena.function_def(def_id);
                let body = program.arena.span(program.arena.block(def.body).span);
                let declaration = xsh::frontend::check::EffectDeclarationId { namespace: None, body };
                let effects = checked.function_effect_facts.get(&declaration)
                    .and_then(|fact| fact.required.concrete().ok().flatten());
                impact::Inputs::new(Arc::clone(imports), effects.as_deref())
            });
            matching_tests.push((id, name.to_string(), def_id, inputs));
        }
    }
    if matching_tests.is_empty() {
        return cases;
    }
    if !prepare {
        let lazy = Arc::new(LazyNativeFile::new(Arc::clone(file), prepare_micros));
        return matching_tests.into_iter().map(|(id, name, def_id, inputs)| {
            let case_file = file_name.clone();
            match native_test_signature_uses_ctx(program, def_id) {
                Ok(has_ctx) => TestCase::Listed {
                    id,
                    file: case_file,
                    inputs,
                    name,
                    has_ctx,
                    module_path: file.child_module_path.clone(),
                    prepare: Some(Arc::clone(&lazy)),
                },
                Err(message) => TestCase::Invalid { id, file: case_file, message },
            }
        }).collect();
    }

    let prepare_start = times.as_ref().map(|_| Instant::now());
    let prepared = Evaluator::new_with_shared_sources(
        Vec::new(),
        Arc::clone(&workspace.sources),
    )
    .with_module_roots(file.module_roots.clone())
    .with_native_test_host({
        let module_path = file.child_module_path.clone();
        Arc::new(move |request| native_test_host(request, module_path.as_deref()))
    })
    .prepare_test_program_for_view(
        &view,
        entry.source_id,
        Checker::compact_declarations(program, checked),
    );
    if let (Some(times), Some(start)) = (times, prepare_start) {
        times.prepare_us = start.elapsed().as_micros() as u64;
    }
    let prepared = match prepared {
        Ok(prepared) => Arc::new(prepared),
        Err(diagnostic) => {
            let message =
                DiagnosticRenderer::new().render(&[diagnostic], &workspace.sources);
            if selection.matches_id(&file_name) {
                cases.push(TestCase::Invalid {
                    file: file_name.clone(),
                    id: file_name,
                    message,
                });
            } else {
                for (id, _, _, _) in matching_tests {
                    cases.push(TestCase::Invalid {
                        id,
                        file: file_name.clone(),
                        message: message.clone(),
                    });
                }
            }
            return cases;
        }
    };
    for (id, name, def_id, inputs) in matching_tests {
        match native_test_signature_uses_ctx(program, def_id) {
            Ok(has_ctx) => cases.push(TestCase::Native(NativeTestCase {
                inputs,
                id,
                file: file_name.clone(),
                name,
                prepared: Arc::clone(&prepared),
                has_ctx,
                module_path: file.child_module_path.clone(),
            })),
            Err(message) => cases.push(TestCase::Invalid { id, file: file_name.clone(), message }),
        }
    }
    cases
}

fn run_test_case(
    case: TestCase,
    index: usize,
    run_id: &str,
    options: &TestOptions,
    route_witness: Option<&RouteWitnessConfig>,
    stopped: &Arc<AtomicBool>,
) -> Result<TestOutcome, String> {
    let started = Instant::now();
    let mut outcome = match case {
        TestCase::Native(case) => {
            run_native_test_with_timeout(case, index, run_id, options, route_witness, stopped)
        }
        TestCase::Listed { id, file, inputs, name, has_ctx, module_path, prepare } => {
            let Some(prepare) = prepare else {
                unreachable!("a listed test runs in the process of its file");
            };
            match prepare.prepared() {
                Ok(prepared) => run_native_test_with_timeout(
                    NativeTestCase { inputs, id, file, name, prepared, has_ctx, module_path },
                    index,
                    run_id,
                    options,
                    route_witness,
                    stopped,
                ),
                Err(message) => {
                    if !options.exact_ids.is_empty() {
                        return Err(format!("invalid selected native test module {id}:\n{message}"));
                    }
                    TestOutcome {
                        kind: TestOutcomeKind::Failed(message),
                        duration: Duration::ZERO,
                        stdout: Vec::new(),
                        stderr: Vec::new(),
                        coverage_trace: None,
                        cleanup_error: None,
                    }
                }
            }
        }
        TestCase::Invalid { message, .. } => TestOutcome {
            kind: TestOutcomeKind::Failed(message),
            duration: Duration::ZERO,
            stdout: Vec::new(),
            stderr: Vec::new(),
            coverage_trace: None,
            cleanup_error: None,
        },
    };
    outcome.duration = started.elapsed();
    Ok(outcome)
}

const TIMED_OUT_TEST_GRACE: Duration = Duration::from_secs(5);
const FORCED_TEST_GRACE: Duration = Duration::from_secs(1);
const TEST_TIMEOUT_POLL: Duration = Duration::from_millis(20);

enum TestInterruption { Timeout(Duration), Cancelled }

fn run_native_test_with_timeout(
    case: NativeTestCase, index: usize, run_id: &str, options: &TestOptions,
    route_witness: Option<&RouteWitnessConfig>, stopped: &Arc<AtomicBool>,
) -> TestOutcome {
    let route_witness_tempdir = match route_witness.filter(|config| config.test_id == case.id) {
        Some(config) => match TempDir::new_in(&config.output_dir) {
            Ok(tempdir) => Some(tempdir),
            Err(error) => return test_failure(format!("failed to create route-witness invocation directory: {error}")),
        },
        None => None,
    };
    let route_witness_output_dir = route_witness_tempdir.as_ref().map(|tempdir| tempdir.path().to_path_buf());
    let cancellation = TestCancellation::default();
    let (tx, rx) = mpsc::sync_channel(1);
    let spawned = {
        let cancellation = cancellation.clone();
        let run_id = run_id.to_owned();
        let options = options.clone();
        let route_witness_output_dir = route_witness_output_dir.clone();
        std::thread::Builder::new().name(format!("xsht-test-{index}")).spawn(move || {
            let outcome = run_native_test(case, index, &run_id, &options, route_witness_output_dir.as_deref(), cancellation);
            let _ = tx.send(native_test_outcome_for_publication(outcome, cancellation_requested_signal()));
        })
    };
    let handle = match spawned { Ok(handle) => handle, Err(error) => return test_failure(format!("failed to start test thread: {error}")) };
    let outcome = wait_native_test(handle, rx, cancellation, options, stopped);
    finish_route_witness(outcome, route_witness_tempdir)
}

fn native_test_outcome_for_publication(mut outcome: TestOutcome, signal: Option<i32>) -> TestOutcome {
    if signal.is_some() {
        let detail = match outcome.kind {
            TestOutcomeKind::Failed(detail) | TestOutcomeKind::Cancelled(detail) => detail,
            _ => String::new(),
        };
        outcome.kind = TestOutcomeKind::Cancelled(detail);
        outcome.coverage_trace = None;
    }
    outcome
}

fn wait_native_test(
    handle: std::thread::JoinHandle<()>, rx: mpsc::Receiver<TestOutcome>, cancellation: TestCancellation,
    options: &TestOptions, stopped: &AtomicBool,
) -> TestOutcome {
    let timeout = options.timeout;
    let started = Instant::now();
    let mut reported_limit = None;
    let interrupted = loop {
        match rx.try_recv() {
            Ok(outcome) => {
                if let Err(panic) = handle.join() { return test_failure(format!("native test thread panicked: {}", test_panic_message(panic))); }
                return outcome;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                let detail = match handle.join() { Ok(()) => "test thread exited without a result".to_owned(), Err(panic) => format!("test thread panicked: {}", test_panic_message(panic)) };
                return test_failure(detail);
            }
        }
        if cancellation_escalated_signal().is_some() { unsafe { libc::_exit(130) }; }
        if stopped.load(Ordering::Acquire) || cancellation_requested_signal().is_some() { break TestInterruption::Cancelled; }
        if let Some(directory) = &options.worker_directory
            && let requested @ Some(limit) = cancellation.requested_timeout()
            && requested != reported_limit
        {
            file_isolation::write_limit(directory, limit);
            reported_limit = requested;
        }
        let remaining = timeout.map(|run_limit| cancellation.requested_timeout().unwrap_or(run_limit).saturating_sub(started.elapsed()));
        if remaining.is_some_and(|remaining| remaining.is_zero()) {
            break TestInterruption::Timeout(cancellation.requested_timeout().unwrap_or(timeout.unwrap()));
        }
        match rx.recv_timeout(remaining.map_or(TEST_TIMEOUT_POLL, |remaining| remaining.min(TEST_TIMEOUT_POLL))) {
            Ok(outcome) => {
                if let Err(panic) = handle.join() { return test_failure(format!("native test thread panicked: {}", test_panic_message(panic))); }
                return outcome;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let detail = match handle.join() { Ok(()) => "test thread exited without a result".to_owned(), Err(panic) => format!("test thread panicked: {}", test_panic_message(panic)) };
                return test_failure(detail);
            }
        }
    };
    cancellation.cancel();
    stop_child_groups_owned_by(cancellation.id());
    let unwound = rx.recv_timeout(TIMED_OUT_TEST_GRACE).ok().or_else(|| {
        cancellation.force();
        stop_child_groups_owned_by(cancellation.id());
        rx.recv_timeout(FORCED_TEST_GRACE).ok()
    });
    stop_child_groups_owned_by(cancellation.id());
    let returned = unwound.is_some();
    let mut outcome = match unwound {
        Some(outcome) => outcome,
        None => test_failure("test did not produce a result during bounded cancellation".into()),
    };
    if returned || handle.is_finished() {
        if let Err(panic) = handle.join() { outcome.cleanup_error = Some(format!("test thread panicked during cleanup: {}", test_panic_message(panic))); }
    } else {
        outcome.cleanup_error = Some(format!("native test thread remains running after {} of cancellation; process shutdown is required", format_test_duration(TIMED_OUT_TEST_GRACE + FORCED_TEST_GRACE)));
        drop(handle);
    }
    let detail = match outcome.kind { TestOutcomeKind::Failed(detail) | TestOutcomeKind::Cancelled(detail) => detail, _ => String::new() };
    outcome.kind = match interrupted {
        TestInterruption::Timeout(limit) => TestOutcomeKind::TimedOut { limit, detail },
        TestInterruption::Cancelled => TestOutcomeKind::Cancelled(detail),
    };
    outcome.coverage_trace = None;
    outcome
}

fn test_failure(message: String) -> TestOutcome {
    TestOutcome { kind: TestOutcomeKind::Failed(message), duration: Duration::ZERO, stdout: Vec::new(), stderr: Vec::new(), coverage_trace: None, cleanup_error: None }
}

fn finish_route_witness(
    outcome: TestOutcome,
    route_witness_tempdir: Option<TempDir>,
) -> TestOutcome {
    if matches!(&outcome.kind, TestOutcomeKind::Passed)
        && let Some(tempdir) = route_witness_tempdir
    {
        let _ = tempdir.keep();
    }
    outcome
}

fn run_native_test(
    case: NativeTestCase,
    index: usize,
    run_id: &str,
    options: &TestOptions,
    route_witness_output_dir: Option<&Path>,
    cancellation: TestCancellation,
) -> TestOutcome {
    let mut temp_root = std::env::temp_dir().join(format!(
        "xsh-test-{run_id}-{index}-{}",
        sanitize_test_id(&case.name)
    ));
    if let Err(err) = fs::create_dir_all(&temp_root).and_then(|()| temp_root.canonicalize()).map(|resolved| temp_root = resolved) {
        return TestOutcome {
            kind: TestOutcomeKind::Failed(format!(
                "failed to create temp root '{}': {err}",
                temp_root.display()
            )),
            duration: Duration::ZERO,
            stdout: Vec::new(),
            stderr: Vec::new(),
            coverage_trace: None,
            cleanup_error: None,
        };
    }
    if let Err(error) = clear_inherited_setgid(&temp_root) {
        let cleanup = remove_native_test_directory(&temp_root)
            .err()
            .map_or_else(String::new, |cleanup| format!("; cleanup failed: {cleanup}"));
        return test_failure(format!(
            "failed to normalize native test directory permissions for '{}': {error}{cleanup}",
            temp_root.display()
        ));
    }

    let mut outcome = run_native_test_in_directory(case, options, route_witness_output_dir, cancellation, &temp_root);
    if !options.keep_temp
        && let Err(error) = remove_native_test_directory(&temp_root)
    {
        outcome.cleanup_error = Some(format!("cannot remove native test directory {}: {error}", temp_root.display()));
    }
    outcome
}

fn clear_inherited_setgid(directory: &Path) -> std::io::Result<()> {
    const SETGID: u32 = 0o2000;
    let metadata = rustix::fs::statat(CWD, directory, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(std::io::Error::from)?;
    if rustix::fs::FileType::from_raw_mode(metadata.st_mode as _) != rustix::fs::FileType::Directory {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "native test root is not a directory",
        ));
    }
    let mode = metadata.st_mode as u32 & 0o7777;
    if mode & SETGID != 0 {
        set_native_directory_mode_at(CWD, directory.as_os_str(), Mode::from_raw_mode((mode & !SETGID) as _))?;
    }
    Ok(())
}

// Tests run as threads of this process and share its descriptor table, so
// `fs::remove_dir_all`, which holds a descriptor for each level, could leave
// the tests beside it none.
fn remove_native_test_directory(root: &Path) -> std::io::Result<()> {
    let parent_path = root.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "native test directory has no parent",
        )
    })?;
    let name = root.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "native test directory has no name",
        )
    })?;
    let parent = match fs::File::open(parent_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let root_flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let root_fd = match rustix::fs::openat(&parent, name, root_flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(error) if error == Errno::NOENT => return Ok(()),
        Err(error) if error == Errno::NOTDIR || error == Errno::LOOP => {
            let found = rustix::fs::statat(&parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if rustix::fs::FileType::from_raw_mode(found.st_mode as _) != rustix::fs::FileType::Symlink {
                return Err(error.into());
            }
            return rustix::fs::unlinkat(&parent, name, AtFlags::empty()).map_err(Into::into);
        }
        Err(error) if error == Errno::ACCESS || error == Errno::PERM => {
            restore_native_directory_access_at(parent.as_fd(), name)?;
            rustix::fs::openat(&parent, name, root_flags, Mode::empty())
                .map_err(std::io::Error::from)?
        }
        Err(error) => return Err(error.into()),
    };
    restore_native_directory_access_at(parent.as_fd(), name)?;
    remove_native_directory_entries(root_fd)?;
    match rustix::fs::unlinkat(&parent, name, AtFlags::REMOVEDIR) {
        Err(error) if error == Errno::NOENT => Ok(()),
        result => result.map_err(Into::into),
    }
}

// Descends one directory at a time and climbs back through `..`, so cleanup
// holds a bounded number of descriptors however deep the test made its tree;
// macOS starts processes with a soft limit of 256.
fn remove_native_directory_entries(root: rustix::fd::OwnedFd) -> std::io::Result<()> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut current = root;
    let mut ancestors = Vec::new();
    loop {
        match remove_native_files_until_subdirectory(current.as_fd())? {
            Some((name, child)) => {
                let parent = rustix::fs::fstat(&current)?;
                ancestors.push((name, parent.st_dev, parent.st_ino));
                current = child;
            }
            None => {
                let Some((name, dev, ino)) = ancestors.pop() else { return Ok(()) };
                let parent = rustix::fs::openat(&current, "..", flags, Mode::empty())?;
                let identity = rustix::fs::fstat(&parent)?;
                if (identity.st_dev, identity.st_ino) != (dev, ino) {
                    return Err(std::io::Error::other("native test directory moved during cleanup"));
                }
                drop(current);
                match rustix::fs::unlinkat(&parent, &name, AtFlags::REMOVEDIR) {
                    Err(error) if error == Errno::NOENT => {}
                    result => result?,
                }
                current = parent;
            }
        }
    }
}

// Unlinks the non-directories of `directory` until it meets a subdirectory,
// which it returns opened with owner access restored.
fn remove_native_files_until_subdirectory(
    directory: rustix::fd::BorrowedFd<'_>,
) -> std::io::Result<Option<(OsString, rustix::fd::OwnedFd)>> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut entries = Dir::read_from(directory)?;
    while let Some(entry) = entries.read() {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name == OsStr::new(".") || name == OsStr::new("..") {
            continue;
        }
        let opened = match entry.file_type() {
            rustix::fs::FileType::Directory | rustix::fs::FileType::Unknown => {
                rustix::fs::openat(directory, name, flags, Mode::empty())
            }
            _ => Err(Errno::NOTDIR),
        };
        let child = match opened {
            Ok(child) => child,
            Err(error) if error == Errno::NOENT => continue,
            Err(error) if error == Errno::NOTDIR || error == Errno::LOOP => {
                match rustix::fs::unlinkat(directory, name, AtFlags::empty()) {
                    Err(error) if error == Errno::NOENT => {}
                    result => result?,
                }
                continue;
            }
            Err(error) if error == Errno::ACCESS || error == Errno::PERM => {
                restore_native_directory_access_at(directory, name)?;
                rustix::fs::openat(directory, name, flags, Mode::empty())
                    .map_err(std::io::Error::from)?
            }
            Err(error) => return Err(error.into()),
        };
        restore_native_directory_access_at(directory, name)?;
        return Ok(Some((name.to_os_string(), child)));
    }
    Ok(None)
}

fn restore_native_directory_access_at(
    parent: rustix::fd::BorrowedFd<'_>,
    name: &OsStr,
) -> std::io::Result<()> {
    const OWNER_ACCESS: u32 = 0o700;
    let metadata = rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(std::io::Error::from)?;
    if rustix::fs::FileType::from_raw_mode(metadata.st_mode as _) != rustix::fs::FileType::Directory {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "native test cleanup entry is not a directory",
        ));
    }
    let mode = metadata.st_mode as u32 & 0o7777;
    if mode & OWNER_ACCESS == OWNER_ACCESS {
        return Ok(());
    }
    set_native_directory_mode_at(parent, name, Mode::from_raw_mode((mode | OWNER_ACCESS) as _))
}

fn set_native_directory_mode_at(
    parent: impl AsFd,
    name: &OsStr,
    mode: Mode,
) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let pinned = rustix::fs::openat(
            parent,
            name,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(std::io::Error::from)?;
        if rustix::fs::FileType::from_raw_mode(rustix::fs::fstat(&pinned).map_err(std::io::Error::from)?.st_mode as _)
            != rustix::fs::FileType::Directory
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "native test directory changed type",
            ));
        }
        rustix::fs::chmod(
            format!("/proc/self/fd/{}", pinned.as_raw_fd()),
            mode,
        )
        .map_err(std::io::Error::from)
    }
    #[cfg(not(target_os = "linux"))]
    {
        rustix::fs::chmodat(parent, name, mode, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(std::io::Error::from)
    }
}

fn run_native_test_in_directory(
    case: NativeTestCase, options: &TestOptions,
    route_witness_output_dir: Option<&Path>, cancellation: TestCancellation, temp_root: &Path,
) -> TestOutcome {
    let xsh_binary = absolute_path(&test_binary("xsh"));
    let ctx = if case.has_ctx {
        match test_context_value(&case.id, &case.file, temp_root, &xsh_binary) {
            Ok(ctx) => ctx,
            Err(message) => {
                return TestOutcome {
                    kind: TestOutcomeKind::Failed(message),
                    duration: Duration::ZERO,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                    coverage_trace: None,
                    cleanup_error: None,
                };
            }
        }
    } else {
        Value::Unit
    };

    let record_inputs = options.record_impact.is_some()
        && case.inputs.as_ref().is_some_and(impact::Inputs::needs_trace);
    let trace = record_inputs || options.coverage || options.coverage_json_out.is_some();
    let nested_coverage_dir = trace.then(|| temp_root.join("coverage-traces"));
    let mut env_overlay = Vec::new();
    env_overlay.push((b"CARGO_BIN_EXE_xsh".to_vec(), path_bytes(&xsh_binary)));
    if let Some(tool_dir) = xsh_binary.parent() {
        let mut path_entries = vec![tool_dir.to_path_buf()];
        if let Some(path) = std::env::var_os("PATH") {
            path_entries.extend(std::env::split_paths(&path));
        }
        if let Ok(path) = std::env::join_paths(path_entries) {
            env_overlay.push((b"PATH".to_vec(), path.into_vec()));
        }
    }
    if let Some(module_path) = &case.module_path {
        env_overlay.push((
            XSH_MODULE_PATH.as_bytes().to_vec(),
            module_path.as_bytes().to_vec(),
        ));
    }
    if let Some(dir) = &nested_coverage_dir {
        let bytes = path_bytes(dir);
        env_overlay.push((XSH_COVERAGE_TRACE_DIR.as_bytes().to_vec(), bytes.clone()));
        env_overlay.push((XSH_COVERAGE_COUNTED_V1_DIR.as_bytes().to_vec(), bytes));
    }
    if let Some(output_dir) = route_witness_output_dir {
        env_overlay.push((
            xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_TEST_ID_OVERLAY.to_vec(),
            case.id.as_bytes().to_vec(),
        ));
        env_overlay.push((
            xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_OUTPUT_DIR_OVERLAY.to_vec(),
            path_bytes(output_dir),
        ));
    }
    let (evaluated, paths) = if record_inputs {
        case.prepared.eval_test_for_impact(&case.name, ctx, options.force_frames, env_overlay, cancellation)
    } else if trace {
        (case.prepared.eval_test_for_coverage(&case.name, ctx, options.force_frames, env_overlay, cancellation), None)
    } else {
        (case.prepared.eval_test(&case.name, ctx, false, options.force_frames, env_overlay, cancellation), None)
    };

    let mut detail = String::new();
    if !evaluated.output.diagnostics.is_empty() {
        detail.push_str(
            &DiagnosticRenderer::new()
                .render(&evaluated.output.diagnostics, &evaluated.output.sources),
        );
    }
    if let Some(traceback) = &evaluated.output.traceback {
        detail.push_str(&TracebackRenderer::new().render(traceback, &evaluated.output.sources));
    }

    let coverage_trace = if trace {
        let mut trace = CoverageTrace {
            paths,
            text: CoverageTraceRenderer::new().render_events(&evaluated.output.trace_events, &evaluated.output.sources),
            error: None,
        };
        if let Some(dir) = &nested_coverage_dir {
            match read_nested_coverage_traces(dir) {
                Ok(nested) => {
                    if !nested.text.is_empty() { trace.paths = None; }
                    trace.text.push_str(&nested.text);
                    trace.error = nested.error;
                }
                Err(message) => trace.error = Some(message),
            }
        }
        if let Some(message) = &trace.error { detail.push_str(&format!("coverage: {message}\n")); }
        Some(trace)
    } else {
        None
    };

    let kind = if !detail.is_empty() {
        TestOutcomeKind::Failed(detail)
    } else {
        classify_native_test_result(evaluated.result)
    };

    TestOutcome {
        kind,
        duration: Duration::ZERO,
        stdout: evaluated.output.stdout,
        stderr: evaluated.output.stderr,
        coverage_trace,
        cleanup_error: None,
    }
}

impl TestOutcomeKind {
    fn detail(&self) -> &str {
        match self {
            Self::Passed => "",
            Self::Failed(detail) | Self::Skipped(detail) | Self::Cancelled(detail) | Self::TimedOut { detail, .. } => detail,
        }
    }

    fn reason(&self) -> xsh::host::json::Value {
        self.reason_with(self.detail())
    }

    fn reason_with(&self, detail: &str) -> xsh::host::json::Value {
        match self {
            Self::Passed => xsh::host::json::Value::null(),
            Self::Failed(_) => json_fields([("kind", json_string("test_failure")), ("detail", json_string(detail))]),
            Self::Skipped(_) => json_fields([("kind", json_string("test_skip")), ("detail", json_string(detail))]),
            Self::Cancelled(_) => json_fields([("kind", json_string("cancellation")), ("detail", json_string(detail))]),
            Self::TimedOut { limit, .. } => json_fields([("kind", json_string("timeout")), ("limit", json_string(format_test_duration(*limit))), ("detail", json_string(detail))]),
        }
    }
}

fn native_test_host(
    request: NativeTestRunRequest,
    module_path: Option<&OsString>,
) -> Result<Value, RuntimeError> {
    if request.env.contains_key(NATIVE_TEST_FORCE_FRAMES_ENV) {
        return Err(RuntimeError::new(
            native_test_error_kind(request.kind),
            "the frame-scheduler test marker is reserved for the test harness",
        )
        .with_span(request.span));
    }
    let script_path = PathBuf::from(OsString::from_vec(request.script_path.bytes.clone()));
    if let Some(parent) = script_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            RuntimeError::new(native_test_error_kind(request.kind), error.to_string())
                .with_span(request.span)
        })?;
    }
    fs::write(&script_path, request.source.as_bytes()).map_err(|error| {
        RuntimeError::new(native_test_error_kind(request.kind), error.to_string())
            .with_span(request.span)
    })?;

    let faked = request.linux_fake.is_some() || request.unix_fake.is_some();
    let test_xsh = (request.kind == NativeTestRunKind::Xsh && !faked)
        .then(native_test_xsh_binary)
        .flatten();
    let first_binary = if test_xsh.is_some() && child_uses_native_test_seam(&request.env) {
        test_xsh.clone().unwrap()
    } else {
        test_binary("xsh")
    };
    let build_command = |xsh_binary: &Path| -> Result<Command, RuntimeError> {
        let mut command = match (request.kind, faked) {
            (NativeTestRunKind::Xsh, true) => {
                if !request.tool_args.iter().all(|arg| arg == "--") {
                    return Err(RuntimeError::new(
                        native_test_error_kind(request.kind),
                        "xsh options are not supported while a test fake is installed",
                    )
                    .with_span(request.span));
                }
                let mut command = Command::new(test_binary("xsht"));
                command.arg(crate::xsht::app::TEST_FAKE_RUN);
                if let Some(fake) = &request.linux_fake {
                    command.arg("--fake").arg("linux");
                    for (key, value) in fake.settings() {
                        command.arg("--fake").arg(format!("linux.{key}={value}"));
                    }
                }
                if let Some(fake) = &request.unix_fake {
                    command.arg("--fake").arg("unix");
                    for (key, value) in fake.settings() {
                        command.arg("--fake").arg(format!("unix.{key}={value}"));
                    }
                }
                command.arg(&script_path);
                command
            }
            (NativeTestRunKind::XshtTrace, true) => {
                return Err(RuntimeError::new(
                    native_test_error_kind(request.kind),
                    "test fakes do not cover `xsht trace` runs",
                )
                .with_span(request.span));
            }
            (NativeTestRunKind::Xsh, false) => {
                let mut command = Command::new(xsh_binary);
                command.args(&request.tool_args);
                command.arg(&script_path);
                command
            }
            (NativeTestRunKind::XshtTrace, false) => {
                let mut command = Command::new(test_binary("xsht"));
                command.arg("trace");
                command.args(
                    request
                        .tool_args
                        .iter()
                        .filter(|arg| arg.as_str() != "--trace"),
                );
                command.arg(&script_path);
                command
            }
        };
        // Fixture arguments are already script data. Protect a leading `--`
        // from the host CLI's optional compatibility separator.
        if faked
            || request.kind != NativeTestRunKind::Xsh
            || request.tool_args.last().is_none_or(|arg| arg != "--")
        {
            command.arg("--");
        }
        command.args(&request.script_args);
        if let Some(module_path) = module_path {
            command.env(XSH_MODULE_PATH, module_path);
        }
        for (name, value) in &request.env {
            let value: &std::ffi::OsStr = std::os::unix::ffi::OsStrExt::from_bytes(value);
            command.env(name, value);
        }
        let route_witness_harness_prefix =
            xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX;
        command.env_remove(format!("{route_witness_harness_prefix}_TEST_ID"));
        command.env_remove(format!("{route_witness_harness_prefix}_OUTPUT_DIR"));
        if request.force_frames {
            command.env(NATIVE_TEST_FORCE_FRAMES_ENV, "1");
        } else {
            command.env_remove(NATIVE_TEST_FORCE_FRAMES_ENV);
        }
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        if request.stdin.is_empty() {
            command.stdin(Stdio::null());
        } else {
            command.stdin(Stdio::piped());
        }

        let has_route_witness_transport = request
            .attach_route_witness_transport(&mut command)
            .map_err(|error| {
                RuntimeError::new(
                    native_test_error_kind(request.kind),
                    format!("failed to attach route-witness descriptor: {error}"),
                )
                .with_span(request.span)
            })?;
        if has_route_witness_transport && (request.kind != NativeTestRunKind::Xsh || faked) {
            return Err(RuntimeError::new(
                native_test_error_kind(request.kind),
                "route-witness descriptor is only valid for a direct xsh child without test fakes",
            )
            .with_span(request.span));
        }
        Ok(command)
    };
    let mut output = run_native_test_child(build_command(&first_binary)?, &request)?;
    if let Some(fallback) = test_xsh.as_ref()
        && fallback != &first_binary
        && !route_witness_configured()
        && output.status.code() == Some(2)
        && native_test_check_requires_feature(&output.stderr)
    {
        output = run_native_test_child(build_command(fallback)?, &request)?;
    }
    let status = output
        .status
        .code()
        .or_else(|| output.status.signal().map(|signal| 128 + signal))
        .unwrap_or(-1) as i64;

    Ok(Value::Record(RecordMap::from([
        (Arc::from("success"), Value::Bool(output.status.success())),
        (Arc::from("status"), Value::Int(status)),
        (
            Arc::from("stdout"),
            Value::Str(String::from_utf8_lossy(&output.stdout).into()),
        ),
        (
            Arc::from("stderr"),
            Value::Str(String::from_utf8_lossy(&output.stderr).into()),
        ),
        (Arc::from("stdout_bytes"), Value::Bytes(output.stdout)),
        (Arc::from("stderr_bytes"), Value::Bytes(output.stderr)),
    ])))
}

fn run_native_test_child(
    mut command: Command,
    request: &NativeTestRunRequest,
) -> Result<std::process::Output, RuntimeError> {
    // Each child leads a runner-owned process group so cancellation can stop
    // it and every descendant that stays in its group.
    command.process_group(0);
    let mut child = command.spawn().map_err(|error| {
        RuntimeError::new(native_test_error_kind(request.kind), error.to_string())
            .with_span(request.span)
    })?;
    let _group = ChildGroupRegistration::new(
        child.id() as libc::pid_t,
        request
            .cancellation
            .as_ref()
            .map_or(0, TestCancellation::id),
    );
    if !request.stdin.is_empty()
        && let Some(mut child_stdin) = child.stdin.take()
    {
        child_stdin.write_all(&request.stdin).map_err(|error| {
            RuntimeError::new(native_test_error_kind(request.kind), error.to_string())
                .with_span(request.span)
        })?;
    }
    child.wait_with_output().map_err(|error| {
        RuntimeError::new(native_test_error_kind(request.kind), error.to_string())
            .with_span(request.span)
    })
}

const CHILD_GROUP_SLOTS: usize = 256;
const CHILD_GROUP_GRACE: Duration = Duration::from_secs(1);
const CHILD_GROUP_POLL: Duration = Duration::from_millis(10);
/// Process groups of live test subprocesses. Slots are atomics so the signal
/// handler can read them without locking.
static CHILD_GROUPS: [AtomicI32; CHILD_GROUP_SLOTS] =
    [const { AtomicI32::new(0) }; CHILD_GROUP_SLOTS];
/// `TestCancellation::id` of the test that started each `CHILD_GROUPS` entry.
static CHILD_GROUP_OWNERS: [AtomicUsize; CHILD_GROUP_SLOTS] =
    [const { AtomicUsize::new(0) }; CHILD_GROUP_SLOTS];
static PREVIOUS_SIGNAL_HANDLER: AtomicUsize = AtomicUsize::new(libc::SIG_DFL);

struct ChildGroupRegistration {
    slot: Option<usize>,
}

impl ChildGroupRegistration {
    fn new(pgid: libc::pid_t, owner: usize) -> Self {
        let slot = CHILD_GROUPS.iter().position(|slot| {
            slot.compare_exchange(0, pgid, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        });
        if let Some(slot) = slot {
            CHILD_GROUP_OWNERS[slot].store(owner, Ordering::SeqCst);
        }
        Self { slot }
    }
}

impl Drop for ChildGroupRegistration {
    fn drop(&mut self) {
        if let Some(slot) = self.slot {
            CHILD_GROUP_OWNERS[slot].store(0, Ordering::SeqCst);
            CHILD_GROUPS[slot].store(0, Ordering::SeqCst);
        }
    }
}

/// Signals the registered groups, or only those `owner` started when it is
/// nonzero. Async-signal-safe: uses only atomics and `killpg`.
fn signal_child_groups(signal: i32, owner: usize) -> bool {
    let mut alive = false;
    for (slot, slot_owner) in CHILD_GROUPS.iter().zip(&CHILD_GROUP_OWNERS) {
        let pgid = slot.load(Ordering::SeqCst);
        if pgid > 0
            && (owner == 0 || slot_owner.load(Ordering::SeqCst) == owner)
            && unsafe { libc::killpg(pgid, signal) } == 0
        {
            alive = true;
        }
    }
    alive
}

/// Asks test subprocess groups to stop so `xsh` children can forward the
/// signal to process groups they created, then kills whatever remains.
/// Async-signal-safe: uses only atomics, `killpg`, and `nanosleep`.
fn stop_child_groups(signal: i32, min_grace: Duration, owner: usize) {
    let mut waited = Duration::ZERO;
    let mut alive = signal_child_groups(signal, owner);
    while (alive || waited < min_grace) && waited < CHILD_GROUP_GRACE {
        let pause = libc::timespec {
            tv_sec: 0,
            tv_nsec: CHILD_GROUP_POLL.as_nanos() as libc::c_long,
        };
        unsafe { libc::nanosleep(&pause, std::ptr::null_mut()) };
        waited += CHILD_GROUP_POLL;
        alive = signal_child_groups(0, owner);
    }
    signal_child_groups(libc::SIGKILL, owner);
}

fn terminate_child_groups() {
    stop_child_groups(libc::SIGTERM, Duration::ZERO, 0);
}

fn stop_child_groups_owned_by(owner: usize) {
    stop_child_groups(libc::SIGTERM, Duration::ZERO, owner);
}

extern "C" fn handle_test_cancellation_signal(signal: i32) {
    let previous = PREVIOUS_SIGNAL_HANDLER.load(Ordering::SeqCst);
    if previous != libc::SIG_DFL && previous != libc::SIG_IGN {
        let previous: extern "C" fn(i32) = unsafe { std::mem::transmute(previous) };
        previous(signal);
    }
    signal_child_groups(libc::SIGTERM, 0);
    if cancellation_escalated_signal().is_some() {
        signal_child_groups(libc::SIGKILL, 0);
        unsafe { libc::_exit(130) };
    }
}

/// Installs native-test cancellation handlers. The first signal requests
/// cleanup; a subsequent signal aborts without completing the event stream.
pub(crate) fn install_test_cancellation_signal_handlers() -> std::io::Result<()> {
    // A shell ignores SIGQUIT in the jobs it starts with `&`, and exec would
    // pass that on to every script under test.
    if unsafe { libc::signal(libc::SIGQUIT, libc::SIG_DFL) } == libc::SIG_ERR {
        return Err(std::io::Error::last_os_error());
    }
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = handle_test_cancellation_signal as *const () as usize;
        action.sa_flags = 0;
        let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
        unsafe {
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaddset(&mut action.sa_mask, libc::SIGINT);
            libc::sigaddset(&mut action.sa_mask, libc::SIGTERM);
            if libc::sigaction(signal, &action, &mut previous) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        if previous.sa_sigaction != handle_test_cancellation_signal as *const () as usize {
            PREVIOUS_SIGNAL_HANDLER.store(previous.sa_sigaction, Ordering::SeqCst);
        }
    }
    Ok(())
}

fn native_test_error_kind(kind: NativeTestRunKind) -> &'static str {
    match kind {
        NativeTestRunKind::Xsh => "test-run-xsh",
        NativeTestRunKind::XshtTrace => "test-run-xsht-trace",
    }
}

/// A binary that native tests spawn: the path a Cargo test passes in, else the
/// sibling of the running `xsht`, so children share the runner's build profile.
fn test_binary(name: &str) -> PathBuf {
    let env_name = format!("CARGO_BIN_EXE_{name}");
    if let Some(path) = std::env::var_os(env_name) {
        return PathBuf::from(path);
    }
    if let Ok(current) = std::env::current_exe()
        && let Some(dir) = current.parent()
    {
        let sibling = dir.join(name);
        if sibling.exists() {
            return sibling;
        }
    }
    PathBuf::from(name)
}

const XSH_TEST_XSH_BIN: &str = "XSH_TEST_XSH_BIN";

const NATIVE_TEST_SEAM_ENV_NAMES: &[&str] = &[
    "XSH_PASSWD_FILE",
    "XSH_SHADOW_FILE",
    "XSH_GROUP_FILE",
    "XSH_HOSTS_FILE",
    "XSH_SERVICES_FILE",
    "XSH_PROTOCOLS_FILE",
    "XSH_UTMP_FILE",
    "XSH_NOLOGIN_FILE",
    "XSH_MODULES_DIR",
    "XSH_UNIX_TTY_DIR",
    "SEED_INIT_TTY_DIR",
    "XSH_TEST_SMALL_EVAL_STACK",
    "XSH_INTERNAL_TEST_SIGNAL_HOOK_ARMING",
];

fn native_test_xsh_binary() -> Option<PathBuf> {
    std::env::var_os(XSH_TEST_XSH_BIN)
        .filter(|value| !value.is_empty())
        .map(|value| absolute_path(Path::new(&value)))
}

fn child_uses_native_test_seam(env: &BTreeMap<String, Vec<u8>>) -> bool {
    env.keys().any(|name| NATIVE_TEST_SEAM_ENV_NAMES.contains(&name.as_str()))
}

fn native_test_check_requires_feature(stderr: &[u8]) -> bool {
    let text = String::from_utf8_lossy(stderr);
    text.contains("err[check.test-feature-disabled]")
        || text.contains("unresolved name `test`")
        || (text.contains("err[check.unknown-type]") && text.contains("TestContext"))
}

fn route_witness_configured() -> bool {
    let prefix = xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX;
    std::env::var_os(format!("{prefix}_TEST_ID")).is_some()
        || std::env::var_os(format!("{prefix}_OUTPUT_DIR")).is_some()
}

const XSH_MODULE_PATH: &str = "XSH_MODULE_PATH";

/// Search path for `xsh` children of tests: the inherited `XSH_MODULE_PATH`
/// followed by the configured module roots as absolute paths, deduplicated.
/// The runner's own environment is unchanged, so lint discovery still ignores
/// these roots.
fn child_module_path(module_roots: &[PathBuf]) -> Option<Arc<OsString>> {
    let mut entries: Vec<PathBuf> = std::env::var_os(XSH_MODULE_PATH)
        .map(|inherited| std::env::split_paths(&inherited).collect())
        .unwrap_or_default();
    for root in module_roots {
        let root: PathBuf = absolute_path(root).components().collect();
        if !entries.contains(&root) {
            entries.push(root);
        }
    }
    if entries.is_empty() {
        return None;
    }
    std::env::join_paths(entries).ok().map(Arc::new)
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

fn text_bytes(text: impl Into<String>) -> Vec<u8> {
    text.into().into_bytes()
}

fn write_test_output(text: &str) {
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn write_test_error(text: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.flush();
}

fn write_test_result(id: &str, status: &str, duration: Duration) {
    let status = if test_color_enabled() {
        let color = match status {
            "ok" => "\x1b[32m",
            "FAILED" | "TIMEOUT" => "\x1b[31m",
            _ => "\x1b[33m",
        };
        format!("{color}{status}\x1b[0m")
    } else {
        status.to_string()
    };
    let duration_text = format_test_duration(duration);
    let duration_text = if test_color_enabled() {
        let color = if duration < Duration::from_millis(500) {
            "\x1b[90m"
        } else if duration < Duration::from_secs(1) {
            "\x1b[33m"
        } else {
            "\x1b[31m"
        };
        format!("{color}{duration_text}\x1b[0m")
    } else {
        duration_text
    };
    write_test_output(&format!("{id} ... {status} {duration_text}\n"));
}

fn test_color_enabled() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn format_test_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1_000 {
        return format!("{millis}ms");
    }

    let seconds = millis / 1_000;
    if seconds < 60 {
        if millis.is_multiple_of(1_000) {
            return format!("{seconds}s");
        }
        return format!("{:.1}s", millis as f64 / 1_000.0);
    }

    let minutes = seconds / 60;
    let remaining_seconds = seconds % 60;
    if minutes < 60 {
        return if remaining_seconds == 0 {
            format!("{minutes}m")
        } else {
            format!("{minutes}m{remaining_seconds}s")
        };
    }

    let hours = minutes / 60;
    let remaining_minutes = minutes % 60;
    if remaining_minutes == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h{remaining_minutes}m")
    }
}

fn bytes_text_lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn test_run_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("{}-{nanos}", std::process::id())
}

fn sanitize_test_id(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn test_context_value(
    id: &str,
    file: &str,
    temp_root: &Path,
    xsh_binary: &Path,
) -> Result<Value, String> {
    let file = PathValue::from_text(file)
        .map_err(|error| format!("invalid test file path: {}", error.message))?;
    let temp_root = PathValue::from_text(temp_root.to_string_lossy())
        .map_err(|error| format!("invalid temp root path: {}", error.message))?;
    let core_dir = Path::new(&file.display())
        .parent()
        .and_then(Path::parent)
        .map(absolute_path)
        .unwrap_or_else(|| absolute_path(Path::new(".")));
    let core_dir = PathValue::from_text(core_dir.to_string_lossy())
        .map_err(|error| format!("invalid core directory path: {}", error.message))?;
    let xsh_bin = PathValue::from_text(xsh_binary.to_string_lossy())
        .map_err(|error| format!("invalid xsh binary path: {}", error.message))?;
    Ok(Value::Record(RecordMap::from([
        (Arc::from("name"), Value::Str(id.into())),
        (Arc::from("file"), Value::Path(file)),
        (Arc::from("temp_root"), Value::Path(temp_root)),
        (Arc::from("core_dir"), Value::Path(core_dir)),
        (Arc::from("xsh_bin"), Value::Path(xsh_bin)),
    ])))
}

fn read_nested_coverage_traces(dir: &Path) -> Result<CoverageTrace, String> {
    if !dir.exists() {
        return Ok(CoverageTrace { paths: None, text: String::new(), error: None });
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|err| {
        format!(
            "failed to read nested coverage directory '{}': {err}",
            dir.display()
        )
    })? {
        let entry = entry.map_err(|err| format!("failed to read nested coverage entry: {err}"))?;
        let path = entry.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort_unstable();

    let mut output = CoverageTrace { paths: None, text: String::new(), error: None };
    for file in files {
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(err) => {
                output.error.get_or_insert_with(|| format!("failed to read nested coverage trace '{}': {err}", file.display()));
                continue;
            }
        };
        if bytes.is_empty() {
            output.error.get_or_insert_with(|| format!("truncated nested coverage trace '{}'", file.display()));
        }
        for (index, row) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
            if !row.ends_with(b"\n") {
                output.error.get_or_insert_with(|| format!("truncated nested coverage trace '{}'", file.display()));
                continue;
            }
            match std::str::from_utf8(row) {
                Ok(row) => output.text.push_str(row),
                Err(err) => { output.error.get_or_insert_with(|| format!("invalid UTF-8 in nested coverage trace '{}' line {}: {err}", file.display(), index + 1)); }
            }
        }
    }
    Ok(output)
}

fn classify_native_test_result(result: Option<Value>) -> TestOutcomeKind {
    match result {
        Some(Value::Result(ResultValue::Ok(value))) if matches!(value.as_ref(), Value::Unit) => {
            TestOutcomeKind::Passed
        }
        Some(Value::Result(ResultValue::Err(error))) => {
            let kind = error.error_kind().unwrap_or("error").to_string();
            let message = error.error_message().unwrap_or("").to_string();
            if kind == "test-skip" {
                TestOutcomeKind::Skipped(message)
            } else {
                TestOutcomeKind::Failed(format!("{kind}: {message}"))
            }
        }
        Some(Value::Unit) => TestOutcomeKind::Passed,
        Some(value) => TestOutcomeKind::Failed(format!(
            "test declaration returned {}, expected Result[Unit]",
            value.type_name()
        )),
        None => TestOutcomeKind::Failed("test declaration did not return a value".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Duration, ParallelTestQueue, TestCase, default_test_jobs_for, distinct_cores, format_test_duration,
    };

    #[test]
    fn nested_coverage_preserves_complete_records_and_marks_incomplete() {
        let dir = tempfile::tempdir().unwrap();
        let event = |line| format!("{{\"kind\":\"coverage.statement\",\"source_span\":{{\"file\":\"/missing.xsh\",\"start_line\":{line},\"end_line\":{line}}}}}\n");
        std::fs::write(dir.path().join("a"), event(1)).unwrap();
        std::fs::write(dir.path().join("b"), format!("{}{{\"kind\":", event(2))).unwrap();
        std::fs::write(dir.path().join("c"), format!("invalid\n{}", event(3))).unwrap();
        std::fs::write(dir.path().join("d"), event(4)).unwrap();
        let mut bad_utf8 = event(5).into_bytes();
        bad_utf8.extend_from_slice(b"\xff\n");
        bad_utf8.extend_from_slice(event(6).as_bytes());
        std::fs::write(dir.path().join("e"), bad_utf8).unwrap();
        let mut truncated_utf8 = event(7).into_bytes();
        truncated_utf8.extend_from_slice(b"\xc3");
        std::fs::write(dir.path().join("f"), truncated_utf8).unwrap();
        let nested = super::read_nested_coverage_traces(dir.path()).unwrap();
        let mut collector = super::CoverageCollector::with_api_and_excludes(false, &[]);
        assert!(super::ingest_coverage_trace(&mut collector, "case", Some(&nested)).is_err());
        let report = dir.path().join("report.json");
        collector.write_json(report.to_str().unwrap()).unwrap();
        let report = xsh::host::json::parse(&std::fs::read_to_string(report).unwrap()).unwrap();
        assert_eq!(report.get("test_collection").unwrap().get("case").unwrap().as_str(), Some("incomplete"));
        let source = report.get("unavailable_sources").unwrap().as_seq().unwrap().iter().find(|source| source.get("file").and_then(|v| v.as_str()) == Some("/missing.xsh")).unwrap();
        for line in ["1", "2", "3", "4", "5", "6", "7"] {
            assert!(source.get("line_tests").unwrap().get(line).unwrap().as_seq().unwrap().iter().any(|id| id.as_str() == Some("case")));
        }
        let utf8_dir = tempfile::tempdir().unwrap();
        let mut bytes = event(5).into_bytes();
        bytes.extend_from_slice(b"\xff\n");
        bytes.extend_from_slice(event(6).as_bytes());
        std::fs::write(utf8_dir.path().join("child"), bytes).unwrap();
        let utf8 = super::read_nested_coverage_traces(utf8_dir.path()).unwrap();
        assert!(utf8.error.unwrap().contains("invalid UTF-8"));
        assert_eq!(utf8.text, format!("{}{}", event(5), event(6)));
        let malformed = super::CoverageTrace { paths: None, text: format!("{}invalid\n{}", event(1), event(4)), error: None };
        let mut collector = super::CoverageCollector::with_api_and_excludes(false, &[]);
        let error = super::ingest_coverage_trace(&mut collector, "malformed", Some(&malformed)).unwrap_err();
        assert!(error.contains("failed to parse trace JSONL"), "{error}");
        collector.write_json(dir.path().join("malformed.json").to_str().unwrap()).unwrap();
        let report = xsh::host::json::parse(&std::fs::read_to_string(dir.path().join("malformed.json")).unwrap()).unwrap();
        assert_eq!(report.get("test_collection").unwrap().get("malformed").unwrap().as_str(), Some("incomplete"));
        let source = &report.get("unavailable_sources").unwrap().as_seq().unwrap()[0];
        assert!(source.get("line_tests").unwrap().get("4").is_some());
        let missing_kind = super::CoverageTrace { paths: None, text: format!("{{}}\n{}", event(4)), error: None };
        let error = super::ingest_coverage_trace(&mut collector, "missing-kind", Some(&missing_kind)).unwrap_err();
        assert!(error.contains("no event kind"), "{error}");
        let blank = super::CoverageTrace { paths: None, text: format!("\n{}", event(4)), error: None };
        let error = super::ingest_coverage_trace(&mut collector, "blank", Some(&blank)).unwrap_err();
        assert!(error.contains("line 1 is empty"), "{error}");
    }

    fn invalid_case(id: &str) -> TestCase {
        TestCase::Invalid {
            id: id.to_string(),
            file: id.split_once("::").map_or(id, |(file, _)| file).to_owned(),
            message: String::new(),
        }
    }

    fn runner_options() -> super::TestOptions {
        super::TestOptions { filters: Vec::new(), list: false, list_json: false, exact: false, exact_ids: Vec::new(), isolate_files: false, worker_directory: None, exact_ids_file: None, events_jsonl: None,
            record_impact: None, affected: None, affected_since: None, shadow: false, explain: false, impact_json: None,
            progress: false, nocapture: false, fail_fast: false, keep_temp: false, jobs: Some(2), timeout: None,
            coverage: false, api: false, coverage_json_out: None, force_frames: false }
    }

    #[test]
    fn test_ledger_rejects_missing_duplicate_and_out_of_order_results() {
        let mut ledger = super::TestRunLedger::new("owned-run", ["a".to_owned(), "b".to_owned()], None, 1).unwrap();
        let outcome = super::test_failure("actual assertion failure".into());
        assert!(ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).is_err());
        assert!(ledger.finish("a", &outcome).is_err());
        assert!(ledger.start("unknown", 0, Duration::ZERO).is_err());
        ledger.start("a", 0, Duration::ZERO).unwrap();
        assert!(ledger.start("a", 0, Duration::ZERO).is_err());
        ledger.finish("a", &outcome).unwrap();
        assert!(ledger.finish("a", &outcome).is_err());
        ledger.settle("fail-fast").unwrap();
        assert!(matches!(ledger.cases["b"], super::CaseLifecycle::Finished(super::TestTerminal::NotExecuted)));
        assert!(ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).is_err());
        ledger.final_summary(super::RunCompletion::CaseFailure, Duration::ZERO).unwrap();
        assert!(ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).is_err());
        assert!(ledger.start("b", 0, Duration::ZERO).is_err());
    }

    #[test]
    fn test_ledger_rejects_success_with_unsuccessful_terminal_outcomes() {
        for terminal in [super::TestTerminal::Failed, super::TestTerminal::TimedOut,
            super::TestTerminal::Cancelled, super::TestTerminal::NotExecuted] {
            let mut ledger = super::TestRunLedger::new("contradictory-summary", ["case".to_owned()], None, 1).unwrap();
            if terminal != super::TestTerminal::NotExecuted { ledger.start("case", 0, Duration::ZERO).unwrap(); }
            ledger.finish_case("case", terminal, Duration::ZERO, xsh::host::json::Value::null()).unwrap();
            assert!(ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).is_err(), "{terminal:?}");
            let completion = match terminal {
                super::TestTerminal::Failed | super::TestTerminal::TimedOut => super::RunCompletion::CaseFailure,
                super::TestTerminal::Cancelled => super::RunCompletion::Cancelled,
                _ => super::RunCompletion::RunnerFailure("not admitted".into()),
            };
            ledger.final_summary(completion, Duration::ZERO).unwrap();
        }
        let mut ledger = super::TestRunLedger::new("legacy-skip", ["case".to_owned()], None, 1).unwrap();
        ledger.start("case", 0, Duration::ZERO).unwrap();
        ledger.finish_case("case", super::TestTerminal::Skipped, Duration::ZERO, xsh::host::json::Value::null()).unwrap();
        assert!(ledger.final_summary(super::RunCompletion::CaseFailure, Duration::ZERO).is_err());
        ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).unwrap();
    }

    #[test]
    fn native_run_completion_keeps_late_cancellation_and_required_failures() {
        let coverage = super::RunCompletion::select(false, None, None, Some("cannot write coverage"), false, true);
        assert_eq!(coverage.status(), 1);
        let mut ledger = super::TestRunLedger::new("coverage-only", ["case".to_owned()], None, 1).unwrap();
        ledger.start("case", 0, Duration::ZERO).unwrap();
        ledger.finish_case("case", super::TestTerminal::Passed, Duration::ZERO, xsh::host::json::Value::null()).unwrap();
        ledger.final_summary(coverage, Duration::ZERO).unwrap();
        assert!(matches!(super::RunCompletion::select(true, Some("cleanup"), None, Some("coverage"), true, true), super::RunCompletion::Cancelled));
        assert!(matches!(super::RunCompletion::select(false, None, None, None, true, true), super::RunCompletion::CaseFailure));
        for failed in [false, true] {
            let completion = super::RunCompletion::select(false, Some("cleanup"), Some("runner"), Some("coverage"), failed, false);
            assert_eq!(completion.status(), 1);
            let reason = xsh::host::json::encode(&completion.reason()).unwrap();
            for detail in ["cleanup", "runner", "coverage"] { assert!(reason.contains(detail), "{reason}"); }
        }
        let output = super::CliOutput { status: 143, stdout: vec![1], stderr: vec![2], trace_text: String::new(), syscall_summary: None };
        let normalized = super::normalize_native_cancellation(output);
        assert_eq!(normalized.status, 130);
        assert_eq!(normalized.stdout, [1]);
        assert_eq!(normalized.stderr, [2]);
    }

    /// `xsht help test` names every lifecycle event, every outcome and the
    /// exact-IDs file limit the runner enforces.
    #[test]
    fn test_help_names_the_event_schema_and_limits() {
        let help = crate::xsht::help::command_help("test").expect("test help");
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for kind in super::EVENT_KINDS {
            assert!(help.contains(&format!("`{kind}`")), "test help lacks event {kind}");
        }
        for terminal in super::TestTerminal::ALL {
            assert!(help.contains(&format!("`{}`", terminal.name())), "test help lacks outcome {}", terminal.name());
        }
        let mib = super::EXACT_IDS_FILE_MAX_BYTES / (1024 * 1024);
        assert_eq!(mib * 1024 * 1024, super::EXACT_IDS_FILE_MAX_BYTES);
        assert!(help.contains(&format!("at most {mib} MiB")), "test help lacks the exact-IDs file limit");
    }

    #[test]
    fn event_write_failure_cannot_publish_a_successful_final_summary() {
        let (writer, reader) = std::os::unix::net::UnixStream::pair().unwrap();
        let fd: std::os::fd::OwnedFd = writer.into();
        let mut ledger = super::TestRunLedger::new("broken-output", ["case".to_owned()], None, 1).unwrap();
        ledger.output = super::EventOutput::Open(std::fs::File::from(fd));
        drop(reader);
        assert!(ledger.start("case", 0, Duration::ZERO).is_err());
        assert!(matches!(ledger.output, super::EventOutput::Failed(_)));
        assert!(ledger.settle("event output failed").is_err());
        assert!(ledger.final_summary(super::RunCompletion::Success, Duration::ZERO).is_err());
    }

    #[test]
    fn parallel_runner_never_runs_a_case_whose_start_could_not_be_recorded() {
        let ids = ["a::one", "b::two"];
        let cases = ids.map(invalid_case).into_iter().collect();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.jsonl");
        let mut options = runner_options();
        options.events_jsonl = Some(path.clone());
        let mut ledger = super::TestRunLedger::new("rejected-start", ids.map(str::to_owned), Some(&path), 2).unwrap();
        // Keep the run header, then force the first case write to fail.
        ledger.output = super::EventOutput::Open(std::fs::File::open(&path).unwrap());
        let mut finishes = 0;
        super::run_test_cases(cases, "rejected-start", &options, None, |event| {
            match event {
                super::TestRunEvent::Started(id, worker, _) => ledger.start(&id, worker, Duration::ZERO).is_ok(),
                super::TestRunEvent::Finished(..) => { finishes += 1; false }
            }
        }).unwrap();
        assert_eq!(finishes, 0);
        assert!(matches!(ledger.output, super::EventOutput::Failed(_)));
        assert!(ledger.cases.values().all(|state| matches!(state, super::CaseLifecycle::Pending)));
        assert!(ledger.settle("runner lifecycle failed").is_err());
        assert!(ledger.cases.values().all(|state| matches!(state, super::CaseLifecycle::Finished(super::TestTerminal::NotExecuted))));
        assert_eq!(std::fs::read_to_string(path).unwrap().lines().count(), 1);
    }

    #[test]
    fn parallel_runner_reuses_admission_replies_for_later_cases() {
        let cases = (0..32).map(|i| invalid_case(&format!("a::{i}"))).collect();
        let mut options = runner_options();
        options.events_jsonl = Some("events.jsonl".into());
        let mut active = std::collections::BTreeSet::new();
        let mut finishes = 0;
        super::run_test_cases(cases, "accepted-starts", &options, None, |event| {
            match event {
                super::TestRunEvent::Started(id, ..) => assert!(active.insert(id)),
                super::TestRunEvent::Finished(id, _) => {
                    assert!(active.remove(&id));
                    finishes += 1;
                }
            }
            true
        }).unwrap();
        assert_eq!(finishes, 32);
        assert!(active.is_empty());
    }

    #[test]
    fn parallel_runner_drains_fast_results_before_releasing_its_workers() {
        let cases = ["a::one", "a::two", "b::three"].map(invalid_case).into_iter().collect();
        let mut ledger = super::TestRunLedger::new("fast-workers", ["a::one", "a::two", "b::three"].map(str::to_owned), None, 1).unwrap();
        let mut finished = 0;
        super::run_test_cases(cases, "fast-workers", &runner_options(), None, |event| {
            match event {
                super::TestRunEvent::Started(id, worker, _) => ledger.start(&id, worker, Duration::ZERO).unwrap(),
                super::TestRunEvent::Finished(id, outcome) => { ledger.finish(&id, &outcome).unwrap(); finished += 1; }
            }
            true
        }).unwrap();
        assert_eq!(finished, 3);
        ledger.final_summary(super::RunCompletion::CaseFailure, Duration::ZERO).unwrap();
    }

    #[test]
    fn completed_native_result_precedes_a_later_run_stop() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let (finished_tx, finished_rx) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            let mut outcome = super::test_failure(String::new());
            outcome.kind = super::TestOutcomeKind::Passed;
            tx.send(outcome).unwrap();
            finished_tx.send(()).unwrap();
        });
        finished_rx.recv().unwrap();
        let stopped = std::sync::atomic::AtomicBool::new(true);
        let outcome = super::wait_native_test(worker, rx, xsh::execution::evaluator::TestCancellation::default(), &runner_options(), &stopped);
        assert!(matches!(outcome.kind, super::TestOutcomeKind::Passed));
        assert!(outcome.cleanup_error.is_none());
    }

    #[test]
    fn native_child_failure_publication_retains_cancellation_origin() {
        for signal in [Some(libc::SIGTERM), Some(libc::SIGINT), None] {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let (finished_tx, finished_rx) = std::sync::mpsc::sync_channel(1);
            let worker = std::thread::spawn(move || {
                let outcome = super::test_failure("owned child terminated".into());
                tx.send(super::native_test_outcome_for_publication(outcome, signal)).unwrap();
                finished_tx.send(()).unwrap();
            });
            finished_rx.recv().unwrap();
            let stopped = std::sync::atomic::AtomicBool::new(true);
            let outcome = super::wait_native_test(worker, rx, xsh::execution::evaluator::TestCancellation::default(), &runner_options(), &stopped);
            let expected = if signal.is_some() { super::TestTerminal::Cancelled } else { super::TestTerminal::Failed };
            let mut ledger = super::TestRunLedger::new("publication", ["case".to_owned()], None, 1).unwrap();
            ledger.start("case", 0, Duration::ZERO).unwrap();
            ledger.finish("case", &outcome).unwrap();
            assert!(matches!(ledger.cases["case"], super::CaseLifecycle::Finished(actual) if actual == expected));
            assert!(outcome.cleanup_error.is_none());
        }
    }

    #[test]
    fn native_test_directory_removal_repairs_restricted_modes_without_following_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let sandbox = tempfile::TempDir::new_in(scratch).unwrap();
        let outside = sandbox.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("kept"), "kept").unwrap();
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o500)).unwrap();
        let root = sandbox.path().join("root");
        let nested = root.join("read-only").join("sealed");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("file"), "contents").unwrap();
        std::fs::write(root.join("read-only").join("file"), "contents").unwrap();
        symlink(&outside, root.join("read-only").join("link")).unwrap();
        std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o000)).unwrap();
        std::fs::set_permissions(root.join("read-only"), std::fs::Permissions::from_mode(0o550)).unwrap();
        super::remove_native_test_directory(&root).unwrap();
        assert!(!root.exists());
        assert_eq!(std::fs::metadata(&outside).unwrap().permissions().mode() & 0o7777, 0o500);
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(std::fs::read_to_string(outside.join("kept")).unwrap(), "kept");
    }

    #[test]
    fn native_test_directory_removal_holds_bounded_descriptors_for_deep_trees() {
        const CHILD: &str = "XSHT_REMOVAL_DESCRIPTOR_LIMIT_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let module = module_path!().split_once("::").unwrap().1;
            let name = format!("{module}::native_test_directory_removal_holds_bounded_descriptors_for_deep_trees");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name.as_str(), "--exact", "--test-threads=1"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let sandbox = tempfile::TempDir::new_in(scratch).unwrap();
        let root = sandbox.path().join("root");
        let deep_trees = |count: usize| {
            for tree in 0..count {
                let mut deepest = root.join(tree.to_string());
                for _ in 0..100 {
                    deepest.push("a");
                }
                std::fs::create_dir_all(&deepest).unwrap();
                std::fs::write(deepest.join("file"), "contents").unwrap();
            }
        };
        let limit_descriptors = |soft: libc::rlim_t| {
            let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            // SAFETY: both calls receive a valid, exclusively borrowed rlimit,
            // and this child process runs only this test.
            assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) }, 0);
            limit.rlim_cur = soft;
            // SAFETY: as above.
            assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
        };
        // SAFETY: F_GETFD only asks whether a descriptor is open.
        let open_descriptors = || (0..160).filter(|fd| unsafe { libc::fcntl(*fd, libc::F_GETFD) } != -1).count();

        deep_trees(20);
        limit_descriptors(160);
        let before = open_descriptors();
        let removed = std::sync::atomic::AtomicBool::new(false);
        let peak = std::thread::scope(|scope| {
            let sampler = scope.spawn(|| {
                let mut peak = 0;
                while !removed.load(std::sync::atomic::Ordering::Acquire) {
                    peak = peak.max(open_descriptors());
                }
                peak
            });
            let result = super::remove_native_test_directory(&root);
            removed.store(true, std::sync::atomic::Ordering::Release);
            result.unwrap();
            sampler.join().unwrap()
        });
        assert!(!root.exists());
        assert!(peak <= before + 8, "removal held {} descriptors", peak - before);

        deep_trees(1);
        limit_descriptors(32);
        super::remove_native_test_directory(&root).unwrap();
        assert!(!root.exists());
    }

    #[test]
    fn native_test_directory_removal_unlinks_a_link_at_its_root_and_refuses_a_file() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let sandbox = tempfile::TempDir::new_in(scratch).unwrap();
        let target = sandbox.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("kept"), "kept").unwrap();
        let root = sandbox.path().join("root");
        std::os::unix::fs::symlink(&target, &root).unwrap();
        super::remove_native_test_directory(&root).unwrap();
        assert!(std::fs::symlink_metadata(&root).is_err());
        assert_eq!(std::fs::read_to_string(target.join("kept")).unwrap(), "kept");
        std::fs::write(&root, "file").unwrap();
        super::remove_native_test_directory(&root).unwrap_err();
        assert_eq!(std::fs::read_to_string(&root).unwrap(), "file");
        super::remove_native_test_directory(&sandbox.path().join("absent/root")).unwrap();
    }

    #[test]
    fn native_test_directory_removal_handles_paths_longer_than_path_max() {
        use std::os::unix::ffi::OsStringExt;
        use std::os::unix::fs::{PermissionsExt, symlink};
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let sandbox = tempfile::TempDir::new_in(scratch).unwrap();
        let sandbox_dir = std::fs::File::open(sandbox.path()).unwrap();
        let outside = sandbox.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("kept"), "kept").unwrap();
        rustix::fs::mkdirat(&sandbox_dir, "root", rustix::fs::Mode::from_raw_mode(0o700)).unwrap();
        let restricted = sandbox.path().join("root/restricted");
        std::fs::create_dir(&restricted).unwrap();
        std::fs::set_permissions(&restricted, std::fs::Permissions::from_mode(0o000)).unwrap();
        let root_fd = rustix::fs::openat(
            &sandbox_dir,
            "root",
            rustix::fs::OFlags::RDONLY
                | rustix::fs::OFlags::DIRECTORY
                | rustix::fs::OFlags::NOFOLLOW
                | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        )
        .unwrap();
        symlink(&outside, sandbox.path().join("root/outside-link")).unwrap();
        // APFS refuses names that are not UTF-8, so macOS removes a
        // non-ASCII name instead of a raw byte name.
        let leaf = if cfg!(target_os = "macos") {
            std::ffi::OsString::from("leaf-\u{e9}")
        } else {
            std::ffi::OsString::from_vec(b"leaf-\xff".to_vec())
        };
        std::fs::write(sandbox.path().join("root").join(leaf), "kept").unwrap();
        let flags = rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::CLOEXEC;
        let mut parent = root_fd;
        let component = "0123456789".repeat(20);
        for suffix in 0..20 {
            let name = format!("{component}{suffix}");
            rustix::fs::mkdirat(&parent, &name, rustix::fs::Mode::from_raw_mode(0o755)).unwrap();
            parent = rustix::fs::openat(&parent, &name, flags, rustix::fs::Mode::empty()).unwrap();
        }
        drop(parent);

        let root = sandbox.path().join("root");
        super::remove_native_test_directory(&root).unwrap();
        assert!(!root.exists());
        assert_eq!(std::fs::read_to_string(outside.join("kept")).unwrap(), "kept");
    }

    #[test]
    fn native_test_root_clears_inherited_setgid_without_changing_access() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let sandbox = tempfile::TempDir::new_in(scratch).unwrap();
        let root = sandbox.path().join("root");
        let link = sandbox.path().join("link");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o2755)).unwrap();
        symlink(&root, &link).unwrap();

        assert!(super::clear_inherited_setgid(&link).is_err());
        assert_eq!(std::fs::metadata(&root).unwrap().permissions().mode() & 0o7777, 0o2755);

        super::clear_inherited_setgid(&root).unwrap();

        assert_eq!(std::fs::metadata(&root).unwrap().permissions().mode() & 0o7777, 0o755);
        for mode in [0o2377, 0o2300, 0o377] {
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(mode)).unwrap();
            super::clear_inherited_setgid(&root).unwrap();
            assert_eq!(std::fs::metadata(&root).unwrap().permissions().mode() & 0o7777, mode & !0o2000);
        }
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn native_selection_keeps_fuzzy_probe_order_and_memoization() {
        use super::NativeTestSelection;

        let probes = std::cell::Cell::new(0);
        let read = || {
            probes.set(probes.get() + 1);
            Some("test hit { |_| }".to_owned())
        };
        let path_first = vec!["file.xsh".to_owned(), "miss".to_owned()];
        assert!(NativeTestSelection::Fuzzy(&path_first).may_select_file("tests/file.xsh", read));
        assert_eq!(probes.get(), 0);

        let ordered = vec!["miss".to_owned(), "hit".to_owned(), "file.xsh".to_owned()];
        assert!(NativeTestSelection::Fuzzy(&ordered).may_select_file("tests/file.xsh", read));
        assert_eq!(probes.get(), 1);

        let mut failed_probes = 0;
        assert!(NativeTestSelection::Fuzzy(&ordered).may_select_file("tests/file.xsh", || {
            failed_probes += 1;
            None
        }));
        assert_eq!(failed_probes, 1);
    }

    #[test]
    fn selected_tests_share_preparation_once_per_source_module() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        let first = root.path().join("first.xsh");
        let second = root.path().join("second.xsh");
        std::fs::write(&first, "test one { |_| }\ntest two { |_| }\n").unwrap();
        std::fs::write(&second, "test three { |_| }\n").unwrap();
        std::fs::write(root.path().join("unselected.xsh"), "test broken { this is invalid").unwrap();
        let mut options = runner_options();
        options.exact_ids = vec![format!("{}::one", first.display()), format!("{}::two", first.display()), format!("{}::three", second.display())];
        let selection = super::NativeTestSelection::new(&options).unwrap();
        let cases = super::discover_native_tests(&[root.path().to_owned()], &super::ConfigCache::default(), &selection, false, true, true, None, None).unwrap_or_else(|_| panic!("selected native discovery failed"));
        assert_eq!(cases.len(), 3);
        let mut modules = std::collections::BTreeMap::<String, std::sync::Arc<xsh::execution::evaluator::PreparedTestProgram>>::new();
        for case in cases {
            let super::TestCase::Native(case) = case else { panic!("the selected module must prepare successfully") };
            if let Some(previous) = modules.get(&case.file) { assert!(std::sync::Arc::ptr_eq(previous, &case.prepared)); }
            else { modules.insert(case.file, case.prepared); }
        }
        assert_eq!(modules.len(), 2);
        let programs = modules.values().collect::<Vec<_>>();
        assert!(!std::sync::Arc::ptr_eq(programs[0], programs[1]));
    }

    #[test]
    fn listing_validates_but_does_not_retain_prepared_programs() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        std::fs::write(root.path().join("first.xsh"), "test one { |_| }\ntest two { |_| }\n").unwrap();
        std::fs::write(root.path().join("second.xsh"), "test three { |_| }\n").unwrap();
        std::fs::write(root.path().join("broken.xsh"), "test broken { this is invalid").unwrap();
        let roots = [root.path().to_owned()];
        let selection = super::NativeTestSelection::All;
        let discover = |retain_prepared| super::discover_native_tests(
            &roots, &super::ConfigCache::default(), &selection, false, true, retain_prepared, None, None,
        ).unwrap_or_else(|_| panic!("native discovery failed"));
        let native = discover(true);
        let weak: Vec<_> = native.iter().filter_map(|case| match case {
            super::TestCase::Native(case) => Some(std::sync::Arc::downgrade(&case.prepared)),
            _ => None,
        }).collect();
        assert_eq!(weak.len(), 3);
        assert!(weak.iter().all(|program| program.upgrade().is_some()));
        let stripped: Vec<_> = native.into_iter().map(super::TestCase::without_prepared).collect();
        assert!(weak.iter().all(|program| program.upgrade().is_none()));
        let listed = discover(false);
        assert_eq!(listed.len(), 4);
        assert_eq!(stripped.len(), listed.len());
        for (expected, actual) in stripped.iter().zip(&listed) {
            assert_eq!(expected.id(), actual.id());
            assert_eq!(expected.file(), actual.file());
            match (expected, actual) {
                (super::TestCase::Listed { .. }, super::TestCase::Listed { .. }) => {}
                (super::TestCase::Invalid { message: a, .. }, super::TestCase::Invalid { message: b, .. }) => assert_eq!(a, b),
                _ => panic!("listing must have the same validated identities and diagnostics"),
            }
        }
    }

    #[test]
    fn execution_discovery_defers_preparation_and_releases_it_with_each_file() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::TempDir::new_in(scratch).unwrap();
        for name in ["first", "second"] {
            std::fs::write(
                root.path().join(format!("{name}.xsh")),
                "test one { |_| assert true }\ntest two { |_| assert true }\n",
            ).unwrap();
        }
        let roots = [root.path().to_owned()];
        let selection = super::NativeTestSelection::All;
        let cases = super::discover_native_tests(
            &roots, &super::ConfigCache::default(), &selection, false, false, false, None, None,
        ).unwrap_or_else(|_| panic!("native discovery failed"));
        assert_eq!(cases.len(), 4);
        // Discovery checked each file's names without compiling any module.
        assert!(cases.iter().all(|case| matches!(case, super::TestCase::Listed { prepare: Some(_), .. })));
        let mut modules = std::collections::BTreeMap::<String, std::sync::Arc<xsh::execution::evaluator::PreparedTestProgram>>::new();
        let mut weak = Vec::new();
        for case in &cases {
            let super::TestCase::Listed { file, prepare: Some(prepare), .. } = case else {
                panic!("execution discovery must leave every valid test lazy");
            };
            let prepared = prepare.prepared().unwrap_or_else(|error| panic!("prepare failed: {error}"));
            if let Some(previous) = modules.get(file) {
                assert!(std::sync::Arc::ptr_eq(previous, &prepared));
            } else {
                weak.push((file.clone(), std::sync::Arc::downgrade(&prepared)));
                modules.insert(file.clone(), prepared);
            }
        }
        assert_eq!(modules.len(), 2);
        let programs = modules.values().collect::<Vec<_>>();
        assert!(!std::sync::Arc::ptr_eq(programs[0], programs[1]));
        assert!(cases.iter().all(|case| match case {
            super::TestCase::Listed { prepare: Some(prepare), .. } =>
                prepare.prepared().is_ok_and(|program| modules.values().any(|known| std::sync::Arc::ptr_eq(known, &program))),
            _ => false,
        }));
        drop(modules);
        drop(cases);
        assert!(weak.iter().all(|(_, program)| program.upgrade().is_none()), "prepared modules were retained after their cases dropped");
    }

    #[test]
    fn parallel_queue_opens_at_most_one_file_per_worker() {
        let cases = vec![
            invalid_case("a.xsh::a"),
            invalid_case("b.xsh::b"),
            invalid_case("c.xsh::c"),
        ];
        let mut queue = ParallelTestQueue::new(cases, 2);
        assert_eq!(queue.take_next().unwrap().2.id(), "a.xsh::a");
        assert_eq!(queue.take_next().unwrap().2.id(), "b.xsh::b");
        assert!(queue.take_next().is_none());
        queue.finish(0);
        assert_eq!(queue.take_next().unwrap().2.id(), "c.xsh::c");
    }

    #[test]
    fn allowed_cpus_that_share_a_core_count_once() {
        let siblings = |cpu: usize| Some(format!("{},{}\n", cpu % 16, cpu % 16 + 16));
        assert_eq!(distinct_cores("0-31", siblings), Some(16));
        assert_eq!(distinct_cores("0-11", siblings), Some(12));
        assert_eq!(distinct_cores("0-3,16-19", siblings), Some(4));
        assert_eq!(distinct_cores("5", siblings), Some(1));
        assert_eq!(distinct_cores("0-3", |_| None), None);
        assert_eq!(distinct_cores("x", siblings), None);
    }

    #[test]
    fn default_test_jobs_use_visible_cpus_up_to_32() {
        assert_eq!(default_test_jobs_for(1), 1);
        assert_eq!(default_test_jobs_for(2), 2);
        assert_eq!(default_test_jobs_for(8), 8);
        assert_eq!(default_test_jobs_for(11), 11);
        assert_eq!(default_test_jobs_for(32), 32);
        assert_eq!(default_test_jobs_for(64), 32);
    }

    #[test]
    fn parallel_queue_prioritizes_large_files_and_scales_the_limit() {
        let mut cases = vec![invalid_case("core/small.xsh::test_first")];
        for index in 0..256 {
            cases.push(invalid_case(&format!("core/large.xsh::test_{index}")));
        }
        let mut queue = ParallelTestQueue::new(cases, 32);
        for index in 0..16 {
            assert_eq!(queue.take_next().unwrap().2.id(), format!("core/large.xsh::test_{index}"));
        }
        assert_eq!(queue.take_next().unwrap().2.id(), "core/small.xsh::test_first");
        assert!(queue.take_next().is_none());
        queue.finish(1);
        assert_eq!(queue.take_next().unwrap().2.id(), "core/large.xsh::test_16");
    }

    #[test]
    fn parallel_queue_keeps_interleaved_opaque_ids_in_their_source_files() {
        let cases = [
            ("a.xsh::a", "a.xsh"),
            ("a.xsh::aa.xsh::p", "a.xsh::aa.xsh"),
            ("a.xsh::b", "a.xsh"),
        ].map(|(id, file)| TestCase::Invalid {
            id: id.into(),
            file: file.into(),
            message: String::new(),
        }).into();
        let mut queue = ParallelTestQueue::new(cases, 16);
        let first = queue.take_next().unwrap();
        let second = queue.take_next().unwrap();
        let third = queue.take_next().unwrap();
        assert_eq!([first.0, second.0, third.0], [0, 1, 0]);
        assert_eq!([first.1, second.1, third.1], [0, 1, 2]);
        assert!(queue.take_next().is_none());
    }

    #[test]
    fn parallel_queue_fairly_admits_files_with_per_file_cap_and_stable_order() {
        let cases = vec![
            invalid_case("core/a.xsh::test_a1"),
            invalid_case("core/a.xsh::test_a2"),
            invalid_case("core/a.xsh::test_a3"),
            invalid_case("core/a.xsh::test_a4"),
            invalid_case("core/a.xsh::test_a5"),
            invalid_case("core/a.xsh::test_a6"),
            invalid_case("core/a.xsh::test_a7"),
            invalid_case("core/a.xsh::test_a8"),
            invalid_case("core/a.xsh::test_a9"),
            invalid_case("core/a.xsh::test_a10"),
            invalid_case("core/b.xsh::test_b1"),
            invalid_case("core/b.xsh::test_b2"),
            invalid_case("core/b.xsh::test_b3"),
            invalid_case("core/b.xsh::test_b4"),
            invalid_case("core/b.xsh::test_b5"),
            invalid_case("core/b.xsh::test_b6"),
            invalid_case("core/b.xsh::test_b7"),
            invalid_case("core/b.xsh::test_b8"),
            invalid_case("core/b.xsh::test_b9"),
            invalid_case("core/b.xsh::test_b10"),
            invalid_case("core/c.xsh::test_c1"),
            invalid_case("core/c.xsh::test_c2"),
        ];

        let mut queue = ParallelTestQueue::new(cases, 16);
        let mut scheduled = Vec::new();
        while let Some((file_index, index, case)) = queue.take_next() {
            scheduled.push((file_index, index, case.id().to_string()));
        }

        assert_eq!(
            scheduled
                .iter()
                .map(|(_, index, id)| (*index, id.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (0, "core/a.xsh::test_a1"),
                (10, "core/b.xsh::test_b1"),
                (20, "core/c.xsh::test_c1"),
                (1, "core/a.xsh::test_a2"),
                (11, "core/b.xsh::test_b2"),
                (21, "core/c.xsh::test_c2"),
                (2, "core/a.xsh::test_a3"),
                (12, "core/b.xsh::test_b3"),
                (3, "core/a.xsh::test_a4"),
                (13, "core/b.xsh::test_b4"),
                (4, "core/a.xsh::test_a5"),
                (14, "core/b.xsh::test_b5"),
                (5, "core/a.xsh::test_a6"),
                (15, "core/b.xsh::test_b6"),
                (6, "core/a.xsh::test_a7"),
                (16, "core/b.xsh::test_b7"),
                (7, "core/a.xsh::test_a8"),
                (17, "core/b.xsh::test_b8"),
            ]
        );
        assert_eq!(scheduled.len(), 18);
        assert!(!queue.is_complete());

        queue.finish(0);
        assert_eq!(
            queue
                .take_next()
                .map(|(_, index, case)| (index, case.id().to_string())),
            Some((8, "core/a.xsh::test_a9".to_string()))
        );
        queue.finish(1);
        assert_eq!(
            queue
                .take_next()
                .map(|(_, index, case)| (index, case.id().to_string())),
            Some((18, "core/b.xsh::test_b9".to_string()))
        );
    }

    #[test]
    fn native_test_seams_and_feature_diagnostics_choose_the_test_xsh() {
        let seam = std::collections::BTreeMap::from([
            ("XSH_MODULES_DIR".to_string(), b"/modules".to_vec()),
        ]);
        assert!(super::child_uses_native_test_seam(&seam));
        let ordinary = std::collections::BTreeMap::from([
            ("XSH_MODULE_PATH".to_string(), b"/modules".to_vec()),
        ]);
        assert!(!super::child_uses_native_test_seam(&ordinary));
        for stderr in [
            b"err[check.test-feature-disabled]: test declarations require native-test support\n".as_slice(),
            b"err[check.unresolved-name]: unresolved name `test`\n".as_slice(),
            b"err[check.unknown-type]: unknown type `TestContext`\n".as_slice(),
        ] {
            assert!(super::native_test_check_requires_feature(stderr));
        }
        for stderr in [
            b"err[check.unknown-type]: unknown type `Other`\n".as_slice(),
            b"err[check.type-mismatch]: expected Int\n".as_slice(),
        ] {
            assert!(!super::native_test_check_requires_feature(stderr));
        }
    }

    #[test]
    fn formats_test_durations_for_humans() {
        assert_eq!(format_test_duration(Duration::from_millis(5)), "5ms");
        assert_eq!(format_test_duration(Duration::from_millis(1_500)), "1.5s");
        assert_eq!(
            format_test_duration(Duration::from_secs(2 * 60 + 5)),
            "2m5s"
        );
    }
}
