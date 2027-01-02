use xsh::host::json::Value as JsonValue;
use crate::diagnostic::{DiagnosticRenderer, Severity};
use crate::execution::script::{RunOptions, ScriptOutput, XSH_COVERAGE_COUNTED_V1_DIR, XSH_COVERAGE_TRACE_DIR};
use crate::loader::{
    EntrySource, parse_load_check_entry_source_with_token_table,
    EntryOperand, EntryScope, load_entry_for_run,
};
use crate::mem_track::{self, AllocTraffic, WorkerTrafficTotals};
use crate::prepared_cache::receipt::{self, Lookup, PreparationKind, Proof, Store};
use crate::prepared_cache::{PreparedCache, PreparedCacheEntry, PreparedEntryStore, StoredImage, Unread, replay_manifest};
use crate::runtime::eval::{CliLowering, Evaluator, PreparedCliIndex, PreparedImage, PreparedImageSelection};
use crate::runtime_stats::{PhaseDurationSlot, RuntimePhaseTimes, ScriptProfile};
use crate::runtime::process::{cancellation_requested_signal, path_bytes};
use crate::sema::check::{CheckOptions, Checker, byte_argument_main};
use crate::source::SourceMap;
use crate::syntax::arena::CliEntryProjection;

use crate::syntax::parser::Parser;
use crate::trace::{TraceEvent, TracebackRenderer};
use std::fs;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(feature = "native-lex")]
#[path = "../experiments/native-lex/start.rs"]
pub mod native_program;

#[cfg(test)]
static COMPACT_RUNNER_SUCCESSES: AtomicUsize = AtomicUsize::new(0);

enum RunAttempt {
    Output(ScriptOutput),
    Diagnostics {
        entry_source: EntrySource,
        // The roots the failed preparation loaded with, so rendering its
        // diagnostics resolves the same modules.
        module_roots: Vec<PathBuf>,
    },
}

struct PreparedRun {
    evaluator: Evaluator,
    plan: crate::runtime::eval::CompactIndexedRunPlan,
    source_id: crate::source::SourceId,
    module_roots: Vec<PathBuf>,
    coverage_trace_dir: Option<PathBuf>,
    route_witness: Option<crate::runtime::eval::route_witness::ChildCapture>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RuntimeAllocationPhases {
    pub construction: AllocTraffic,
    pub controller: AllocTraffic,
    pub worker_traffic: WorkerTrafficTotals,
    pub phase_times: RuntimePhaseTimes,
}

impl PreparedRun {
    fn run(self) -> RunAttempt {
        self.run_observed(None)
    }

    fn run_observed(self, execution: Option<PhaseDurationSlot<'_>>) -> RunAttempt {
        self.run_observing_output(execution, |_| {})
    }

    fn run_observing_output(
        self,
        execution: Option<PhaseDurationSlot<'_>>,
        observe: impl FnOnce(&mut crate::runtime::eval::EvalOutput),
    ) -> RunAttempt {
        let route_witness = self.route_witness;
        let route_witness_sink = route_witness
            .as_ref()
            .map(crate::runtime::eval::route_witness::ChildCapture::sink);
        let evaluator = self.evaluator;
        let plan = self.plan;
        let output = observe_phase_time(execution, || evaluator.eval_installed_compact_indexed_only(plan));
        let mut output = match output {
            Ok(output) => output,
            Err(evaluator) => {
                return diagnostic_attempt(
                    evaluator.into_sources(),
                    self.source_id,
                    self.module_roots,
                );
            }
        };
        observe(&mut output);
        if let (Some(route_witness), Some(sink)) = (route_witness, route_witness_sink)
            && let Err(error) = route_witness.write_records(&sink.take_records())
        {
            let mut stderr = output.stderr;
            push_text(&mut stderr, &format!("xsh: failed to write route witness: {error}\n"));
            return RunAttempt::Output(ScriptOutput {
                status: 4,
                stdout: output.stdout,
                stderr,
            });
        }
        RunAttempt::Output(script_output_from_eval(output, self.coverage_trace_dir))
    }
}

#[cfg(feature = "native-tests")]
pub struct PreparedBenchmarkScript {
    prepared: PreparedRun,
    options: RunOptions,
}

#[cfg(feature = "native-tests")]
impl PreparedBenchmarkScript {
    pub fn run(self) -> ScriptOutput {
        finish_run_attempt(&self.options, self.prepared.run())
    }
}

fn text_bytes(text: impl Into<String>) -> Vec<u8> {
    text.into().into_bytes()
}

fn push_text(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(text.as_bytes());
}

/// Boot the full interpreter pipeline (parse, check, build the evaluator and
/// register the standard environment) on an empty program, then exit — running no
/// user code. `xsh --startup` exposes this so the interpreter's fixed startup cost
/// can be measured and subtracted as a benchmarking baseline.
pub fn run_startup() -> ScriptOutput {
    let mut sources = SourceMap::new();
    let source_id = sources.add_file("<startup>", "");
    let parsed = Parser::parse_source_arena_only(source_id, "");
    let mut evaluator = Evaluator::new_with_sources_and_command(Vec::new(), sources, "xsh".into());
    let plan = evaluator
        .prepare_compact_indexed_only(&parsed.arena, source_id)
        .expect("empty startup program must encode as indexed IR");
    let output = evaluator
        .eval_installed_compact_indexed_only(plan)
        .unwrap_or_else(|_| panic!("verified startup IR must execute"));
    ScriptOutput {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
    }
}

/// Runs a binary's work where preparing a script has the stack it needs.
///
/// Parsing, checking, and lowering recurse once per level of source nesting,
/// which the parser limits. An optimized build prepares the deepest source
/// the limit allows in under 2 MiB, so `work` runs where it is called: on the
/// main thread, whose stack is 8 MiB by default on every supported host. Linux
/// grows that stack only up to `RLIMIT_STACK`, and an ordinary command needs
/// about 256 KiB, so under a lower limit `work` runs on a thread of the default
/// size. An unoptimized build has frames several times larger and needs more
/// than 9 MiB, so there it always runs on a thread.
pub fn on_preparation_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    const STACK_BYTES: usize = 8 * 1024 * 1024;
    const UNOPTIMIZED_STACK_BYTES: usize = 64 * 1024 * 1024;
    if cfg!(debug_assertions) {
        crate::runtime::eval::on_stack_of(UNOPTIMIZED_STACK_BYTES, work)
    } else if main_stack_limit_below(STACK_BYTES) {
        crate::runtime::eval::on_stack_of(STACK_BYTES, work)
    } else {
        work()
    }
}

#[cfg(target_os = "linux")]
fn main_stack_limit_below(bytes: usize) -> bool {
    rustix::process::getrlimit(rustix::process::Resource::Stack)
        .current
        .is_some_and(|limit| limit < bytes as u64)
}

/// Darwin sizes the main stack when it starts the program, from the size the
/// `xsh` executable links.
#[cfg(not(target_os = "linux"))]
fn main_stack_limit_below(_bytes: usize) -> bool {
    false
}

pub fn run_script(options: RunOptions) -> ScriptOutput {
    match try_run_program(&options) {
        Ok(attempt) => finish_run_attempt(&options, attempt),
        Err(err) => read_error_output(&options, err),
    }
}

/// Profiles the same selected entry and module roots as a normal script run.
/// A syntactically valid program rejected before execution has an empty profile.
pub fn run_script_with_profile(options: RunOptions) -> (ScriptOutput, Option<ScriptProfile>) {
    let mut parsed = false;
    let mut profile = None;
    let prepared = try_prepare_program_observed(&options, None, CliLowering::SelectedEntry, || parsed = true);
    let attempt = match prepared {
        Ok(Ok(mut prepared)) => {
            prepared.evaluator = prepared.evaluator.with_profiling();
            prepared.run_observing_output(None, |output| {
                profile = output.profile.take().map(|state| ScriptProfile {
                    state,
                    sources: Arc::clone(&output.sources),
                });
            })
        }
        Ok(Err(attempt)) => attempt,
        Err(error) => return (read_error_output(&options, error), None),
    };
    let output = finish_run_attempt(&options, attempt);
    if parsed && profile.is_none() {
        profile = Some(ScriptProfile { state: Default::default(), sources: Arc::new(SourceMap::new()) });
    }
    (output, profile)
}

/// Run one script as this process's program: buffered output is written to
/// the process's stdout and stderr before any child that shares them runs, so
/// script output and child output keep their order.
pub fn run_script_with_shared_stdio(options: RunOptions) -> ScriptOutput {
    receipt::begin_entry_recording();
    let prepared = {
        let _preparing = crate::runtime::process::Preparation::begin();
        try_prepare_program(&options)
    };
    let attempt = match prepared {
        Ok(Ok(mut prepared)) => {
            prepared.evaluator = prepared.evaluator.with_shared_stdio();
            prepared.run()
        }
        Ok(Err(attempt)) => attempt,
        Err(err) => {
            receipt::write_if_requested();
            return read_error_output(&options, err);
        }
    };
    let output = finish_run_attempt(&options, attempt);
    receipt::write_if_requested();
    output
}

/// Run one script like [`run_script_with_shared_stdio`] with the `linux` and
/// `unix` modules replaced by the given test fakes. Only the native test
/// harness calls this.
#[cfg(feature = "native-tests")]
pub fn run_script_with_test_fakes(
    options: RunOptions,
    linux: Option<crate::runtime::eval::LinuxFake>,
    unix: Option<crate::runtime::eval::UnixFake>,
) -> ScriptOutput {
    let replay = unix.clone();
    let network_replay = linux.clone();
    let attempt = match try_prepare_program_observed(&options, None, CliLowering::EveryEntry, || {}) {
        Ok(Ok(mut prepared)) => {
            let mut evaluator = prepared.evaluator.with_shared_stdio();
            if let Some(fake) = linux {
                evaluator = evaluator.with_linux_fake(fake);
            }
            if let Some(fake) = unix {
                evaluator = evaluator.with_unix_fake(fake);
            }
            prepared.evaluator = evaluator;
            prepared.run()
        }
        Ok(Err(attempt)) => attempt,
        Err(err) => return read_error_output(&options, err),
    };
    let mut output = finish_run_attempt(&options, attempt);
    if let Some(fake) = replay
        && let Err(message) = fake.finish_replay()
    {
        output.status = output.status.max(1);
        output
            .stderr
            .extend(text_bytes(format!("xsh: unix-fake-replay: {message}\n")));
    }
    if let Some(fake) = network_replay
        && let Err(message) = fake.finish_replay()
    {
        output.status = output.status.max(1);
        output
            .stderr
            .extend(text_bytes(format!("xsh: linux-netlink-replay: {message}\n")));
    }
    output
}

/// Dynamic names reserved before a measured run, so growth of the process symbol
/// table is never charged to whichever fixture happens to cross a doubling.
const MEASURED_RUN_SYMBOL_RESERVE: usize = 4096;

/// Run one script with allocation traffic and diagnostic wall/CPU boundaries.
/// Ordinary execution through [`run_script`] does not read the phase clock.
pub(crate) fn run_script_with_allocation_stats(
    options: RunOptions,
) -> (ScriptOutput, RuntimeAllocationPhases) {
    let mut phase_times = RuntimePhaseTimes::default();
    let run_start = PhaseClockReading::now();
    crate::symbol::reserve_dynamic_symbols(MEASURED_RUN_SYMBOL_RESERVE);
    mem_track::begin_stage();
    let preparation_start = PhaseClockReading::now();
    let prepared = try_prepare_program_observed(&options, Some(&mut phase_times), CliLowering::SelectedEntry, || {});
    let preparation = preparation_start.elapsed(PhaseClockReading::now());
    phase_times.wall_time_ns.preparation_inclusive = preparation.wall_ns;
    phase_times.cpu_time_ns.preparation_inclusive = preparation.cpu_ns;
    let construction = mem_track::end_stage();

    mem_track::begin_worker_aggregate();
    mem_track::begin_stage();
    let output = match prepared {
        Ok(Ok(prepared)) => {
            let mut execution = RuntimePhaseTimes::default();
            let output = observe_phase_time(
                Some(phase_times.slot(|times| &mut times.execution_finish_exclusive)),
                || finish_run_attempt(&options, prepared.run_observed(Some(execution.slot(|times| &mut times.execution_exclusive)))),
            );
            phase_times.wall_time_ns.execution_exclusive = execution.wall_time_ns.execution_exclusive;
            phase_times.cpu_time_ns.execution_exclusive = execution.cpu_time_ns.execution_exclusive;
            output
        }
        Ok(Err(attempt)) => observe_phase_time(
            Some(phase_times.slot(|times| &mut times.diagnostic_finish_exclusive)),
            || finish_run_attempt(&options, attempt),
        ),
        Err(err) => observe_phase_time(
            Some(phase_times.slot(|times| &mut times.diagnostic_finish_exclusive)),
            || read_error_output(&options, err),
        ),
    };
    let controller = mem_track::end_stage();
    let worker_traffic = mem_track::end_worker_aggregate();
    let run = run_start.elapsed(PhaseClockReading::now());
    phase_times.wall_time_ns.run_inclusive = run.wall_ns;
    phase_times.cpu_time_ns.run_inclusive = run.cpu_ns;

    (
        output,
        RuntimeAllocationPhases {
            construction,
            controller,
            worker_traffic,
            phase_times,
        },
    )
}

fn read_error_output(options: &RunOptions, err: std::io::Error) -> ScriptOutput {
    ScriptOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: text_bytes(format!("xsh: failed to read '{}': {err}\n", options.script)),
    }
}

fn finish_run_attempt(options: &RunOptions, attempt: RunAttempt) -> ScriptOutput {
    match attempt {
        RunAttempt::Output(output) => {
            #[cfg(test)]
            COMPACT_RUNNER_SUCCESSES.fetch_add(1, Ordering::Relaxed);
            output
        }
        RunAttempt::Diagnostics {
            entry_source,
            module_roots,
        } => render_checked_diagnostics(
            &options.script,
            entry_source,
            module_roots,
            options.args.clone(),
            options.coverage_trace_dir.clone(),
        ),
    }
}

#[cfg(feature = "native-tests")]
pub fn prepare_benchmark_script(
    options: RunOptions,
) -> Result<PreparedBenchmarkScript, ScriptOutput> {
    match try_prepare_program(&options) {
        Ok(Ok(prepared)) => Ok(PreparedBenchmarkScript { prepared, options }),
        Ok(Err(attempt)) => Err(finish_run_attempt(&options, attempt)),
        Err(err) => Err(ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xsh: failed to read '{}': {err}\n", options.script)),
        }),
    }
}

#[cfg(test)]
pub(crate) fn try_run_compact_indexed_script(
    options: &RunOptions,
) -> Result<Option<ScriptOutput>, std::io::Error> {
    match try_run_program(options)? {
        RunAttempt::Output(output) => Ok(Some(output)),
        RunAttempt::Diagnostics { .. } => Ok(None),
    }
}

/// A program that parsed cleanly but did not lower to the compact runtime.
/// Run the checker to surface errors (the common case: the program is invalid).
/// Warning-only programs reach the compact diagnostic path below.
fn render_checked_diagnostics(
    script: &str,
    entry_source: EntrySource,
    module_roots: Vec<PathBuf>,
    args: Vec<OsString>,
    _coverage_trace_dir: Option<PathBuf>,
) -> ScriptOutput {
    let checked_program = parse_load_check_entry_source_with_token_table(
        script,
        entry_source,
        module_roots,
        CheckOptions::default(),
        None,
    );
    if !checked_program.parsed.diagnostics.is_empty() {
        return ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(checked_program.render_parse_diagnostics()),
        };
    }
    if checked_program
        .check_diagnostics()
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(checked_program.render_check_diagnostics()),
        };
    }
    let byte_arguments = checked_program.checked.as_ref().is_some_and(|check| {
        byte_argument_main(&checked_program.parsed.arena, &check.parameter_types)
    });
    let evaluator = match evaluator_with_script_arguments(
        &args, byte_arguments, Arc::new(checked_program.sources.clone()), script_command_name(script),
    ) {
        Ok(evaluator) => evaluator,
        Err(output) => return output,
    };
    let diagnostics = evaluator.compact_indexed_diagnostics_for_evaluator(
        &checked_program.parsed.arena, checked_program.entry_source_id,
    );
    if !diagnostics.is_empty() {
        return ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(
                DiagnosticRenderer::new().render(&diagnostics, &checked_program.sources),
            ),
        };
    }
    ScriptOutput {
        status: 1,
        stdout: Vec::new(),
        stderr: text_bytes(format!(
            "xsh: indexed execution not available for '{script}'\n"
        )),
    }
}

fn evaluator_with_script_arguments(
    arguments: &[OsString],
    byte_arguments: bool,
    sources: Arc<SourceMap>,
    command_name: String,
) -> Result<Evaluator, ScriptOutput> {
    if byte_arguments {
        let words = arguments.iter().map(|word| word.as_bytes().to_vec()).collect();
        return Ok(Evaluator::new_with_byte_sources_and_command(words, sources, command_name));
    }
    let words = arguments.iter().enumerate().map(|(index, word)| {
        word.to_str().map(str::to_owned).ok_or_else(|| ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(format!("xsh: argument {} is not valid UTF-8\n", index + 2)),
        })
    }).collect::<Result<Vec<_>, _>>()?;
    Ok(Evaluator::new_with_shared_sources_and_command(words, sources, command_name))
}

fn try_run_program(options: &RunOptions) -> Result<RunAttempt, std::io::Error> {
    Ok(match try_prepare_program(options)? {
        Ok(prepared) => prepared.run(),
        Err(attempt) => attempt,
    })
}

struct PhaseClockReading {
    wall: Instant,
    process_cpu_ns: u128,
}

struct PhaseElapsed {
    wall_ns: u128,
    cpu_ns: u128,
}

impl PhaseClockReading {
    fn now() -> Self {
        let wall = Instant::now();
        let cpu = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
        let seconds = u128::try_from(cpu.tv_sec).expect("process CPU seconds must be nonnegative");
        let nanos = u128::try_from(cpu.tv_nsec).expect("process CPU nanoseconds must be nonnegative");
        Self { wall, process_cpu_ns: seconds * 1_000_000_000 + nanos }
    }

    fn elapsed(self, end: Self) -> PhaseElapsed {
        PhaseElapsed {
            wall_ns: end.wall.duration_since(self.wall).as_nanos(),
            cpu_ns: end.process_cpu_ns.checked_sub(self.process_cpu_ns)
                .expect("process CPU clock must not go backwards"),
        }
    }
}

pub(crate) fn observe_phase_time<T>(duration: Option<PhaseDurationSlot<'_>>, operation: impl FnOnce() -> T) -> T {
    observe_phase_time_with_clock(duration, PhaseClockReading::now, operation)
}

fn observe_phase_time_with_clock<T>(mut duration: Option<PhaseDurationSlot<'_>>, mut clock: impl FnMut() -> PhaseClockReading, operation: impl FnOnce() -> T) -> T {
    match duration.as_mut() {
        Some(slot) => {
            let start = clock();
            let traffic_before = slot.traffic.as_ref().map(|_| crate::mem_track::snapshot());
            let result = operation();
            let elapsed = start.elapsed(clock());
            *slot.wall_ns.get_or_insert(0) += elapsed.wall_ns;
            *slot.cpu_ns.get_or_insert(0) += elapsed.cpu_ns;
            if let (Some(before), Some(traffic)) = (traffic_before, slot.traffic.as_deref_mut()) {
                traffic.record(&before, &crate::mem_track::snapshot());
            }
            result
        }
        None => operation(),
    }
}

fn try_prepare_program(
    options: &RunOptions,
) -> Result<Result<PreparedRun, RunAttempt>, std::io::Error> {
    try_prepare_program_observed(options, None, CliLowering::SelectedEntry, || {})
}

/// An in-memory witness of the static import resolution used by the very same
/// load that supplied a native package. Cwd and module search are sampled on
/// either side of that load. Project config probes record the actual discovery
/// walk; a bounded selected-config read observation may identify the exact
/// bytes supplying the roots. These non-atomic samples are not revalidated
/// by the witness and never authorize reuse.
/// The observed entry records the opened file's path identity, not a stable
/// file handle or a snapshot of all runtime state. In particular, ordinary
/// manifest replay without ModuleSourceReads checks alias path/inode identity
/// but does not independently compare an alias row's bytes.
/// This is not a cache key or an eligibility decision: aliases, dynamic loads,
/// CLI projections and non-UTF8 paths need separate qualification or refusal.
#[cfg_attr(not(feature = "native-lex"), allow(dead_code))]
#[derive(Debug)]
pub struct EntryManifestWitness {
    pub schema: u32,
    pub operand: PathBuf,
    pub canonical: PathBuf,
    pub importer: PathBuf,
    pub cwd: PathBuf,
    pub module_search: Option<OsString>,
    pub module_roots: Vec<PathBuf>,
    pub project_config: crate::project::ProjectConfigDiscovery,
    pub manifest: Vec<u8>,
    /// Ordered error kinds returned by the original import lookup. The legacy
    /// manifest still merges absence classes; this is not replay authority.
    #[cfg(any(test, feature = "native-lex"))]
    pub absence_observations: Vec<crate::loader::ImportAbsenceObservation>,
    pub source_digests: Vec<(String, [u8; 32])>,
}

fn try_prepare_program_observed(
    options: &RunOptions,
    phase_times: Option<&mut RuntimePhaseTimes>,
    cli_lowering: CliLowering,
    parsed_entry: impl FnOnce(),
) -> Result<Result<PreparedRun, RunAttempt>, std::io::Error> {
    try_prepare_program_observed_with_manifest(options, phase_times, cli_lowering, parsed_entry, None)
}

fn try_prepare_program_observed_with_manifest(
    options: &RunOptions,
    phase_times: Option<&mut RuntimePhaseTimes>,
    cli_lowering: CliLowering,
    parsed_entry: impl FnOnce(),
    manifest_capture: Option<&mut Option<EntryManifestWitness>>,
) -> Result<Result<PreparedRun, RunAttempt>, std::io::Error> {
    let route_witness_context =
        match crate::runtime::eval::route_witness::ChildCaptureContext::from_inherited_descriptor()
        {
            Ok(context) => context,
            Err(message) => return Ok(Err(route_witness_error_attempt(message))),
        };
    let Some((file, bytes)) = read_script_source(Path::new(&options.script))? else {
        return Ok(Err(RunAttempt::Output(ScriptOutput {
            status: 3,
            stdout: Vec::new(),
            stderr: Vec::new(),
        })));
    };
    let route_witness = match route_witness_context
        .map(|context| context.validate_source(&bytes))
        .transpose()
    {
        Ok(route_witness) => route_witness,
        Err(message) => {
            return Ok(Err(route_witness_error_attempt(message)));
        }
    };
    let entry_source = crate::loader::entry_source_from_path(Path::new(&options.script), bytes);
    // The research capture is unavailable to inherited route witnesses.
    // Selected-entry capture is available only to the private unit tests.
    let manifest_capture = if route_witness.is_none() { manifest_capture } else { None };
    Ok(prepare_entry_source(options, &file, entry_source, phase_times, cli_lowering, parsed_entry, manifest_capture).map(|mut prepared| {
        if let Some(capture) = &route_witness {
            prepared.evaluator.install_route_witness_sink(capture.sink());
        }
        prepared.route_witness = route_witness;
        prepared
    }))
}

/// Reads the script, or returns `None` when SIGINT or SIGTERM arrives first.
/// A FIFO source can block in `open` or `read` until its writer acts, and the
/// standard library retries an interrupted call, which would lose the signal.
fn read_script_source(path: &Path) -> std::io::Result<Option<(fs::File, Vec<u8>)>> {
    use rustix::fs::{Mode, OFlags};
    use rustix::io::Errno;
    let file = loop {
        match rustix::fs::open(path, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()) {
            Ok(file) => break file,
            Err(Errno::INTR) if cancellation_requested_signal().is_some() => return Ok(None),
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let file = fs::File::from(file);
    let mut bytes = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        match rustix::io::read(&file, &mut chunk) {
            Ok(0) => return Ok(Some((file, bytes))),
            Ok(count) => bytes.extend_from_slice(&chunk[..count]),
            Err(Errno::INTR) if cancellation_requested_signal().is_some() => return Ok(None),
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

fn route_witness_error_attempt(message: String) -> RunAttempt {
    RunAttempt::Output(ScriptOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: text_bytes(format!("xsh: invalid route-witness descriptor: {message}\n")),
    })
}

fn diagnostic_attempt(
    sources: SourceMap,
    source_id: crate::source::SourceId,
    module_roots: Vec<PathBuf>,
) -> RunAttempt {
    RunAttempt::Diagnostics {
        entry_source: EntrySource {
            sources,
            source_id,
            diagnostics: Vec::new(),
        },
        module_roots,
    }
}

fn receipt_preparation_kind(scope: EntryScope) -> PreparationKind {
    match scope {
        EntryScope::Complete => PreparationKind::Whole,
        EntryScope::Cli(CliEntryProjection::Interface | CliEntryProjection::DeclaredHelp) => PreparationKind::Interface,
        EntryScope::Cli(CliEntryProjection::Command(_)) => PreparationKind::Command,
    }
}

fn prepare_entry_source(
    options: &RunOptions,
    file: &fs::File,
    entry_source: EntrySource,
    mut phase_times: Option<&mut RuntimePhaseTimes>,
    cli_lowering: CliLowering,
    parsed_entry: impl FnOnce(),
    mut manifest_capture: Option<&mut Option<EntryManifestWitness>>,
) -> Result<PreparedRun, RunAttempt> {
    let source_id = entry_source.source_id;
    if !entry_source.diagnostics.is_empty() {
        let sources = entry_source.sources;
        return Err(RunAttempt::Output(ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(
                DiagnosticRenderer::new().render(&entry_source.diagnostics, &sources),
            ),
        }));
    }
    let selected_capture = cfg!(all(test, feature = "native-lex"))
        && cli_lowering == CliLowering::SelectedEntry && manifest_capture.is_some();
    let observe_manifest = cli_lowering == CliLowering::EveryEntry || selected_capture;
    let mut project_config = (manifest_capture.is_some()
        && observe_manifest && phase_times.is_none())
        .then(crate::project::ProjectConfigDiscovery::default);
    let (module_roots, unread_config) = observe_phase_time(
        phase_times.as_deref_mut().map(|times| times.slot_with_traffic(
            |times| &mut times.project_parse_load_exclusive,
            |allocation| &mut allocation.project_parse_load_exclusive,
        )),
        || match project_config.as_mut() {
            Some(discovery) => crate::project::runnable_project_module_roots_observed(Path::new(&options.script), discovery),
            None => crate::project::runnable_project_module_roots(Path::new(&options.script)),
        },
    ).map_err(|message| RunAttempt::Output(ScriptOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: text_bytes(format!("xsh: {message}\n")),
    }))?;
    let selected_cli = cli_lowering == CliLowering::SelectedEntry
        && entry_source.sources.get(source_id).is_some_and(|source| {
            source.text().lines().map(str::trim)
                .take_while(|line| line.is_empty() || line.starts_with('#'))
                .any(|line| line == "# xsh: selected-cli")
        });
    let requested = if selected_cli {
        EntryScope::Cli(CliEntryProjection::Interface)
    } else if options.args.last().and_then(|last| last.to_str()).is_some_and(crate::modules::cli::is_help_word) {
        EntryScope::Cli(CliEntryProjection::DeclaredHelp)
    } else {
        EntryScope::Complete
    };
    let coverage_trace_dir = options.coverage_trace_dir.clone()
        .or_else(|| std::env::var_os(XSH_COVERAGE_TRACE_DIR).map(PathBuf::from));
    let cache = (phase_times.is_none() && cli_lowering == CliLowering::SelectedEntry && coverage_trace_dir.is_none())
        .then(PreparedCache::from_env).flatten().map(Arc::new);
    let script = Path::new(&options.script);
    let operand = match cache {
        Some(_) => EntryOperand::from_file(script, file),
        None => EntryOperand::uncached(script),
    };
    let operand = &operand;
    // Keep the original operand used for loading. The file-backed operand is
    // only an observation of the already opened entry, never a second load.
    let capture_context = if manifest_capture.is_some()
        && observe_manifest
        && (!selected_capture || cache.is_none())
        && phase_times.is_none()
        && coverage_trace_dir.is_none()
        && unread_config.is_none()
        && matches!(requested, EntryScope::Complete)
    {
        let observed = EntryOperand::from_file(script, file);
        observed.cache_path().filter(|_| observed.importer == operand.importer)
            .and_then(|canonical| Some((
                canonical.to_owned(), std::env::current_dir().ok()?,
                std::env::var_os("XSH_MODULE_PATH"),
            )))
    } else {
        None
    };
    let mut prepare = |requested| {
        receipt::begin_entry(receipt_preparation_kind(requested));
        let locator = cache.as_ref().and_then(|cache| {
            cache.manifest(operand, &module_roots, requested, &entry_source.sources)
        });
        let mut lookup = if cache.is_some() { Lookup::Miss } else { Lookup::Disabled };
        let stored = match locator.as_ref().map(PreparedCacheEntry::read_manifest) {
            Some(Ok(manifest)) => Some(manifest),
            Some(Err(Unread::Refused)) => {
                lookup = Lookup::Rejected;
                None
            }
            Some(Err(Unread::Absent)) | None => None,
        };
        if let (Some(locator), Some(manifest), Some(cache)) = (&locator, &stored, &cache)
            && let Some((sources, scope)) = replay_manifest(entry_source.sources.clone(), manifest, requested)
        {
            let entry = locator.closure_entry(&sources, manifest);
            match prepared_from_cache(options, &Arc::new(sources), &entry, &module_roots, source_id, cache) {
                Ok((prepared, proof)) => {
                    receipt::entry_lookup(Lookup::Hit);
                    receipt::entry_loaded(receipt_preparation_kind(scope), proof, false);
                    return (scope, true, Ok(prepared));
                }
                Err(missed) => lookup = missed,
            }
        }
        receipt::entry_lookup(lookup);
        #[cfg(any(test, feature = "native-lex"))]
        let mut probes = if capture_context.is_some() {
            Some(crate::loader::EntryProbes::observing_absences())
        } else {
            locator.is_some().then(crate::loader::EntryProbes::default)
        };
        #[cfg(not(any(test, feature = "native-lex")))]
        let mut probes = (locator.is_some() || capture_context.is_some())
            .then(crate::loader::EntryProbes::default);
        let (sources, parsed, scope) = observe_phase_time(
            phase_times.as_deref_mut().map(|times| times.slot_with_traffic(
                |times| &mut times.project_parse_load_exclusive,
                |allocation| &mut allocation.project_parse_load_exclusive,
            )),
            || load_entry_for_run(operand, entry_source.clone(), module_roots.clone(), requested, probes.as_mut()),
        );
        if !parsed.diagnostics.is_empty() {
            receipt::entry_loaded(receipt_preparation_kind(scope), Proof::Absent, cache.is_some());
            return (scope, false, Err(diagnostic_attempt(sources, source_id, module_roots.clone())));
        }
        let witness = capture_context.as_ref().and_then(|(canonical, cwd, module_search)| {
            #[cfg(any(test, feature = "native-lex"))]
            let probes = probes.as_mut()?;
            #[cfg(not(any(test, feature = "native-lex")))]
            let probes = probes.as_ref()?;
            let project_config = project_config.as_ref()?;
            // Discovery for a relative entry used its own earlier cwd sample.
            // Do not attach a witness combining two different cwd samples.
            if !project_config.matches_capture_cwd(script, cwd) {
                return None;
            }
            // The observed loader keys file winners by their UTF-8 canonical
            // spelling. Do not return package metadata when that is lossy.
            if !matches!(scope, EntryScope::Complete)
                || !probes.consistent_winner_contents()
                || probes.found.iter().any(|item| item.path.to_str().is_none() || item.canonical.to_str().is_none())
                || std::env::current_dir().ok().as_ref() != Some(cwd)
                || std::env::var_os("XSH_MODULE_PATH").as_ref() != module_search.as_ref()
            {
                return None;
            }
            let manifest = crate::prepared_cache::entry_manifest(&sources, &parsed.arena, probes, scope)?;
            Some(EntryManifestWitness {
                schema: 1,
                operand: script.to_owned(),
                canonical: canonical.clone(),
                importer: operand.importer.clone(),
                cwd: cwd.clone(),
                module_search: module_search.clone(),
                module_roots: module_roots.clone(),
                project_config: project_config.clone(),
                manifest,
                #[cfg(any(test, feature = "native-lex"))]
                absence_observations: probes.take_absence_observations()?,
                source_digests: crate::runtime::eval::source_digests(&sources),
            })
        });
        let store = locator.zip(probes).and_then(|(locator, probes)| {
            locator.prepare_store(&sources, &parsed.arena, &probes, scope, stored.as_deref())
        });
        let result = prepare_parsed_entry(options, sources, source_id, parsed, module_roots.clone(), phase_times.as_deref_mut(),
            cli_lowering, cache.clone(), coverage_trace_dir.clone(), store);
        receipt::entry_loaded(receipt_preparation_kind(scope), Proof::Absent, cache.is_some());
        let capture_checked = result.is_ok();
        #[cfg(all(test, feature = "native-lex"))]
        let capture_checked = capture_checked && (!selected_capture ||
            result.as_ref().is_ok_and(|prepared| prepared.plan.has_no_signature_cli_for_observation()));
        if capture_checked
            && let (Some(capture), Some(witness)) = (manifest_capture.as_deref_mut(), witness)
        {
            *capture = Some(witness);
        }
        (scope, true, result)
    };
    let (scope, mut parsed, mut result) = prepare(requested);
    if matches!(scope, EntryScope::Cli(CliEntryProjection::Interface | CliEntryProjection::DeclaredHelp))
        && !result.as_ref().is_ok_and(|prepared| prepared.plan.has_explicit_help_request(&script_command_name(&options.script)))
    {
        let selected = result.ok().and_then(|prepared| selected_cli.then(|| prepared.plan.selected_cli_statement()).flatten());
        let requested = selected.map_or(EntryScope::Complete, |span| EntryScope::Cli(CliEntryProjection::Command(span)));
        (_, parsed, result) = prepare(requested);
    }
    if parsed {
        parsed_entry();
    }
    match (result, unread_config) {
        (Err(attempt), Some(message)) => {
            let mut output = finish_run_attempt(options, attempt);
            if output.status != 0 {
                push_text(&mut output.stderr, &format!("xsh: {message}; its module roots were not searched\n"));
            }
            Err(RunAttempt::Output(output))
        }
        (result, _) => result,
    }
}

fn prepare_parsed_entry(
    options: &RunOptions,
    sources: SourceMap,
    source_id: crate::source::SourceId,
    parsed: crate::syntax::parser::ArenaParseOutput,
    module_roots: Vec<PathBuf>,
    mut phase_times: Option<&mut RuntimePhaseTimes>,
    cli_lowering: CliLowering,
    cache: Option<Arc<PreparedCache>>,
    coverage_trace_dir: Option<PathBuf>,
    store: Option<PreparedEntryStore<'_>>,
) -> Result<PreparedRun, RunAttempt> {
    let crate::syntax::parser::ArenaParseOutput {
        arena,
        cst,
        diagnostics: _,
    } = parsed;
    drop(cst);
    let arena = Arc::new(arena);
    let sources = Arc::new(sources);
    // Move the nested ledger out while the outer slot borrows phase_times.
    let mut checker_detail = phase_times.as_deref_mut().and_then(|times| times.checker_detail.take());
    let mut check = observe_phase_time(
        phase_times.as_deref_mut().map(|times| times.slot_with_traffic(
            |times| &mut times.check_solve_fact_build_exclusive,
            |allocation| &mut allocation.check_solve_fact_build_exclusive,
        )),
        || match checker_detail.as_mut() {
            Some(detail) => Checker::check_arena_with_sources_and_phase_detail(
                &arena, &sources, source_id, CheckOptions::for_execution(), Arc::clone(&arena), detail,
            ),
            None => Checker::check_arena_with_sources_options_and_type_program(
                &arena, &sources, source_id, CheckOptions::for_execution(), Arc::clone(&arena),
            ),
        },
    );
    if let Some(times) = phase_times.as_deref_mut() {
        times.checker_detail = checker_detail;
    }
    if check
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        crate::loader::offer_missing_imports(&mut check.diagnostics, &sources, &module_roots);
        return Err(RunAttempt::Output(ScriptOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: text_bytes(DiagnosticRenderer::new().render(&check.diagnostics, &sources)),
        }));
    }

    let byte_arguments = byte_argument_main(&arena, &check.parameter_types);
    let mut evaluator = evaluator_with_script_arguments(
        &options.args, byte_arguments, sources, script_command_name(&options.script),
    )
    .map_err(RunAttempt::Output)?
    .with_script_operand(&options.script)
    .with_module_roots(module_roots.clone())
    .without_harness_control_env()
    .with_module_cache(cache.clone());
    if let Some(dir) = &coverage_trace_dir {
        // Only the reader of this directory can opt in. A legacy reader in a
        // nested process may inherit the opt-in path of a different reader.
        let counted = std::env::var_os(XSH_COVERAGE_COUNTED_V1_DIR).as_deref() == Some(dir.as_os_str());
        evaluator = if counted { evaluator.with_coverage_tracing() } else { evaluator.with_tracing().with_coverage() };
        evaluator =
            evaluator.with_env_var(XSH_COVERAGE_TRACE_DIR.as_bytes().to_vec(), path_bytes(dir));
    }
    let (plan, signature_cli) = arena.symbol_owner().with_current(|| {
        let declarations = observe_phase_time(
            phase_times.as_deref_mut().map(|times| times.slot_with_traffic(
                |times| &mut times.declaration_publication_exclusive,
                |allocation| &mut allocation.declaration_publication_exclusive,
            )),
            || Checker::compact_declarations(&arena, check),
        );
        let signature_cli = !declarations.cli_entries.is_empty();
        let plan = observe_phase_time(
            phase_times.map(|times| times.slot_with_traffic(
                |times| &mut times.lower_verify_install_exclusive,
                |allocation| &mut allocation.lower_verify_install_exclusive,
            )),
            || if cli_lowering == CliLowering::SelectedEntry {
                evaluator.prepare_checked_compact_indexed_for_run(&arena, source_id, declarations)
            } else {
                evaluator.prepare_checked_compact_indexed_only(&arena, source_id, false, declarations)
            },
        );
        (plan, signature_cli)
    });
    let plan = match plan {
        Ok(plan) => plan,
        Err(diagnostic) if cli_lowering == CliLowering::SelectedEntry && signature_cli => {
            let sources = evaluator.into_sources();
            return Err(RunAttempt::Output(ScriptOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: text_bytes(DiagnosticRenderer::new().render(&[diagnostic], &sources)),
            }));
        }
        Err(_) => return Err(diagnostic_attempt(evaluator.into_sources(), source_id, module_roots)),
    };
    if let Some(store) = store
        && let Some(prepared) = evaluator.prepared_image(&plan, byte_arguments)
    {
        receipt::entry_store(if store.store(prepared) { Store::Stored } else { Store::Failed });
    }
    drop(arena);
    Ok(PreparedRun {
        evaluator,
        plan,
        source_id,
        module_roots,
        coverage_trace_dir,
        route_witness: None,
    })
}

fn prepared_from_cache(
    options: &RunOptions,
    sources: &Arc<SourceMap>,
    entry: &PreparedCacheEntry<'_>,
    module_roots: &[PathBuf],
    source_id: crate::source::SourceId,
    cache: &Arc<PreparedCache>,
) -> Result<(PreparedRun, Proof), Lookup> {
    let cached_evaluator = |byte_arguments| {
        evaluator_with_script_arguments(&options.args, byte_arguments, Arc::clone(sources), script_command_name(&options.script))
            .ok()
            .map(|evaluator| {
                evaluator.with_script_operand(&options.script).with_module_roots(module_roots.to_vec()).without_harness_control_env()
                    .with_module_cache(Some(Arc::clone(cache)))
            })
    };
    let unread = |unread| match unread {
        Unread::Absent => Lookup::Miss,
        Unread::Refused => Lookup::Rejected,
    };
    let policy = cache.proof_policy();
    let load = |stored: &StoredImage| PreparedImage::load(stored.image(), stored.image_digest(), stored.proof(), sources, entry.digests(), source_id, policy);
    let (stored, (image, proof), mut evaluator) = match entry.read_image(PreparedImageSelection::WholeEntry) {
        Ok(stored) => {
            let loaded = load(&stored).ok_or(Lookup::Rejected)?;
            let evaluator = cached_evaluator(loaded.0.byte_arguments()).ok_or(Lookup::Rejected)?;
            (stored, loaded, evaluator)
        }
        Err(whole) => {
            let index = entry.read_cli_index().map_err(|index| unread(if whole == Unread::Refused { whole } else { index }))?;
            let index = PreparedCliIndex::decode(&index).ok_or(Lookup::Rejected)?;
            let evaluator = cached_evaluator(index.byte_arguments()).ok_or(Lookup::Rejected)?;
            let selection = index.selection(&evaluator).ok_or(Lookup::Rejected)?;
            let stored = entry.read_image(selection).map_err(unread)?;
            let loaded = load(&stored).ok_or(Lookup::Rejected)?;
            (loaded.0.byte_arguments() == index.byte_arguments()).then_some(()).ok_or(Lookup::Rejected)?;
            (stored, loaded, evaluator)
        }
    };
    let plan = evaluator.install_prepared_image(image).ok_or(Lookup::Rejected)?;
    let proof = entry.keep_proof(&stored, proof);
    Ok((PreparedRun {
        evaluator,
        plan,
        source_id,
        module_roots: module_roots.to_vec(),
        coverage_trace_dir: None,
        route_witness: None,
    }, proof))
}

fn script_output_from_eval(
    output: crate::runtime::eval::EvalOutput,
    coverage_trace_dir: Option<PathBuf>,
) -> ScriptOutput {
    let sources = output.sources.clone();
    let coverage_trace_result = write_nested_coverage_trace(&output, coverage_trace_dir.as_ref());
    let mut stderr = output.stderr;

    if let Err(message) = coverage_trace_result {
        push_text(&mut stderr, &format!("xsh: {message}\n"));
        return ScriptOutput {
            status: 4,
            stdout: output.stdout,
            stderr,
        };
    }

    if !output.diagnostics.is_empty() {
        push_text(
            &mut stderr,
            &DiagnosticRenderer::new().render(&output.diagnostics, &sources),
        );
    }

    let status = if let Some(traceback) = output.traceback {
        push_text(
            &mut stderr,
            &TracebackRenderer::new().render(&traceback, &sources),
        );
        3
    } else {
        output.status
    };

    ScriptOutput {
        status,
        stdout: output.stdout,
        stderr,
    }
}

pub fn script_command_name(script: &str) -> String {
    let path = std::path::Path::new(script);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(script);
    let stem = name.trim_suffix(".xsh");
    if stem == "main" {
        return path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or(stem)
            .to_string();
    }
    stem.to_string()
}

pub(crate) fn write_nested_coverage_trace(
    output: &crate::runtime::eval::EvalOutput,
    dir: Option<&PathBuf>,
) -> Result<(), String> {
    let Some(dir) = dir else {
        return Ok(());
    };
    fs::create_dir_all(dir).map_err(|err| {
        format!(
            "failed to create coverage trace directory '{}': {err}",
            dir.display()
        )
    })?;
    let rendered = render_coverage_trace_jsonl(&output.trace_events, &output.sources);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0..100u32 {
        let path = dir.join(format!("xsh-{}-{now}-{attempt}.jsonl", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(rendered.as_bytes()).map_err(|err| {
                    format!("failed to write coverage trace '{}': {err}", path.display())
                })?;
                return Ok(());
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(format!(
                    "failed to create coverage trace '{}': {err}",
                    path.display()
                ));
            }
        }
    }
    Err(format!(
        "failed to allocate unique coverage trace file in '{}'",
        dir.display()
    ))
}

fn render_coverage_trace_jsonl(events: &[TraceEvent], sources: &SourceMap) -> String {
    let mut output = String::new();
    for file in sources.files() {
        let value = ([
            (
                "kind".to_string(),
                JsonValue::from("source.file"),
            ),
            (
                "file".to_string(),
                JsonValue::from(file.name()),
            ),
            (
                "line_count".to_string(),
                JsonValue::from(file.line_count()),
            ),
        ]).into_iter().collect::<std::collections::BTreeMap<String, JsonValue>>().into_iter().collect::<JsonValue>();
        output.push_str(&xsh::host::json::encode(&value).expect("host JSON document must be encodable"));
        output.push('\n');
    }
    for event in events {
        let mut fields = vec![(
            "kind".to_string(),
            JsonValue::from(event.kind.as_str()),
        )];

        if let crate::trace::TracePayload::Coverage { count, outcome } = &event.payload {
            fields.push(("count".to_string(), JsonValue::from(*count)));
            if let Some(outcome) = outcome {
                fields.push(("outcome".to_string(), JsonValue::from(outcome.clone())));
            }
        }

        if let Some(api_id) = &event.api_id {
            fields.push((
                "api_id".to_string(),
                JsonValue::from(api_id),
            ));
        }

        if let Some(name) = &event.name {
            fields.push((
                "name".to_string(),
                JsonValue::from(name),
            ));
        }

        if let Some(span) = event.source_span
            && let (Some(start), Some(end)) = (
                sources.location(span.source_id, span.start()),
                sources.location(span.source_id, span.end()),
            )
        {
            fields.push((
                "source_span".to_string(),
                ([
                    (
                        "file".to_string(),
                        JsonValue::from(start.file),
                    ),
                    (
                        "start_line".to_string(),
                        JsonValue::from(start.line),
                    ),
                    (
                        "end_line".to_string(),
                        JsonValue::from(end.line),
                    ),
                    (
                        "start_offset".to_string(),
                        JsonValue::from(span.start()),
                    ),
                    (
                        "end_offset".to_string(),
                        JsonValue::from(span.end()),
                    ),
                ]).into_iter().collect::<std::collections::BTreeMap<String, JsonValue>>().into_iter().collect::<JsonValue>(),
            ));
        }

        if let Some(span) = event.definition_span
            && let (Some(start), Some(end)) = (
                sources.location(span.source_id, span.start()),
                sources.location(span.source_id, span.end()),
            )
        {
            fields.push((
                "definition_span".to_string(),
                ([
                    (
                        "file".to_string(),
                        JsonValue::from(start.file),
                    ),
                    (
                        "start_line".to_string(),
                        JsonValue::from(start.line),
                    ),
                    (
                        "end_line".to_string(),
                        JsonValue::from(end.line),
                    ),
                    (
                        "start_offset".to_string(),
                        JsonValue::from(span.start()),
                    ),
                    (
                        "end_offset".to_string(),
                        JsonValue::from(span.end()),
                    ),
                ]).into_iter().collect::<std::collections::BTreeMap<String, JsonValue>>().into_iter().collect::<JsonValue>(),
            ));
        }

        let value = (fields).into_iter().collect::<std::collections::BTreeMap<String, JsonValue>>().into_iter().collect::<JsonValue>();
        output.push_str(&xsh::host::json::encode(&value).expect("host JSON document must be encodable"));
        output.push('\n');
    }
    output
}
// The ordinary preparation path is exercised without running a user program.
// This is not the launcher or executable-reuse eligibility policy.
#[cfg(all(test, feature = "native-lex"))]
mod selected_entry_observation_tests {
    use super::*;
    use crate::project::{ProjectConfigProbeKind, ProjectConfigResolution};
    use std::os::unix::ffi::OsStringExt;

    const WORKER: &str = "XSH_SELECTED_ENTRY_OBSERVATION_TEST_WORKER";

    // Reuse the sidecar's strict row/spelling scope. This test-only restriction
    // is not evidence of absence of dynamic loads, a runtime cache key, or a
    // statement of executable eligibility.
    fn supported_context(witness: &EntryManifestWitness) -> bool {
        let config = &witness.project_config;
        let Some(parent) = witness.operand.parent() else { return false };
        let paths: Vec<_> = parent.ancestors().map(|path|
            path.join(crate::project::PROJECT_CONFIG_FILE_NAME)).collect();
        witness.schema == 1
            && crate::prepared_cache::entry_observation_absolute_spelling(&witness.operand)
            && witness.operand.to_str().is_some()
            && witness.operand.as_os_str() == witness.canonical.as_os_str()
            && witness.operand.as_os_str() == witness.importer.as_os_str()
            && crate::prepared_cache::entry_observation_absolute_spelling(&witness.cwd)
            && witness.module_search.is_none() && witness.module_roots.is_empty()
            && config.cwd.is_none() && config.cwd_error.is_none() && config.selected.is_none()
            && config.reached_filesystem_root
            && config.resolution == Some(ProjectConfigResolution::NoSelectedConfig)
            && !config.probes.is_empty()
            && config.probes.iter().map(|probe| probe.path.as_os_str())
                .eq(paths.iter().map(|path| path.as_os_str()))
            && config.probes.iter().all(|probe|
                probe.followed == ProjectConfigProbeKind::NotFound
                && probe.no_follow_after_not_found == Some(ProjectConfigProbeKind::NotFound))
            && !witness.source_digests.is_empty()
            && crate::prepared_cache::entry_manifest_observation_supported(
                &witness.manifest, witness.source_digests.len() - 1)
    }

    // Pure comparison of two captured rows, not a fresh filesystem check or
    // an executable-eligibility decision. Path equality normalizes spelling;
    // preserve the exact strings used by each observed lookup instead.
    fn same_loader_observation(a: &EntryManifestWitness, b: &EntryManifestWitness) -> bool {
        let ac = &a.project_config;
        let bc = &b.project_config;
        a.schema == 1 && b.schema == 1
            && a.operand.as_os_str() == b.operand.as_os_str()
            && a.canonical.as_os_str() == b.canonical.as_os_str()
            && a.importer.as_os_str() == b.importer.as_os_str()
            && a.cwd.as_os_str() == b.cwd.as_os_str()
            && a.module_search == b.module_search
            && a.module_roots.iter().map(|path| path.as_os_str())
                .eq(b.module_roots.iter().map(|path| path.as_os_str()))
            && ac.cwd.as_ref().map(|path| path.as_os_str()) == bc.cwd.as_ref().map(|path| path.as_os_str())
            && ac.cwd_error == bc.cwd_error
            && ac.selected.as_ref().map(|path| path.as_os_str()) == bc.selected.as_ref().map(|path| path.as_os_str())
            && ac.reached_filesystem_root == bc.reached_filesystem_root
            && ac.resolution == bc.resolution
            && ac.probes.iter().map(|probe| (probe.path.as_os_str(), probe.followed, probe.no_follow_after_not_found))
                .eq(bc.probes.iter().map(|probe| (probe.path.as_os_str(), probe.followed, probe.no_follow_after_not_found)))
            && a.manifest == b.manifest
            && a.source_digests == b.source_digests
            && a.absence_observations.iter().map(|event| (event.path.as_os_str(), event.kind, event.route))
                .eq(b.absence_observations.iter().map(|event| (event.path.as_os_str(), event.kind, event.route)))
    }

    fn inspect(options: &RunOptions, after_load: impl FnOnce())
        -> (Result<PreparedRun, RunAttempt>, Option<EntryManifestWitness>)
    {
        assert_eq!(std::env::var_os(crate::prepared_cache::PREPARED_CACHE_ENV).as_deref(),
            Some(std::ffi::OsStr::new("off")));
        let mut witness = None;
        let prepared = try_prepare_program_observed_with_manifest(
            options, None, CliLowering::SelectedEntry, after_load, Some(&mut witness)
        ).expect("read entry");
        (prepared, witness)
    }

    fn worker(root: &Path) {
        let script = root.join("main.xsh");
        let helper = root.join("helper.xsh");
        const HELPER: &str = "##! Capture helper fixture.\n## Append a label suffix.\nexport pure label(value: Str) -> Str { return value + \"!\" }\n";
        let options = |args, coverage_trace_dir| RunOptions {
            script: script.to_str().expect("UTF-8 fixture path").to_owned(),
            args, coverage_trace_dir,
        };
        // Compare the checked evaluator binding itself, not merely RunOptions.
        // Both fixtures would fail if run with these arguments; no PreparedRun
        // is executed by the test.
        for (kind, words, byte_entry) in [
            ("Str", vec![OsString::from("--"), OsString::from("a b"), OsString::from("")], false),
            ("Bytes", vec![OsString::from("--"), OsString::from_vec(vec![0xff, b'a']), OsString::from("")], true),
        ] {
            let source = format!("use helper\nproc main(...argv: List[{kind}]) {{\n  assert argv.len() == 999\n  assert helper.label(\"ok\") == \"never\"\n}}\n");
            fs::write(&helper, HELPER).expect("write helper");
            fs::write(&script, &source).expect("write entry");
            let options = options(words, None);
            let (prepared, witness) = inspect(&options, || {
                // This callback is after the actual preparation; no second
                // source load may silently replace the observation.
                fs::write(&script, "print \"replacement\"\n").expect("change entry after preparation");
                fs::write(&helper, HELPER.replace("\"!\"", "\"?\"")).expect("change helper after preparation");
            });
            let prepared = prepared.unwrap_or_else(|_| panic!("checked {kind} preparation failed"));
            let witness = witness.expect("complete ordinary manifest");
            assert!(supported_context(&witness), "{witness:?}");
            assert_eq!(witness.operand.as_os_str(), script.as_os_str());
            assert!(prepared.plan.has_no_signature_cli_for_observation());
            assert!(prepared.route_witness.is_none());
            assert!(prepared.coverage_trace_dir.is_none());
            prepared.evaluator.assert_prepared_argument_observation(
                byte_entry, &options.args, &options.script, &script_command_name(&options.script));
            let sources = prepared.evaluator.into_sources();
            assert_eq!(sources.get(prepared.source_id).expect("entry source").text(), source);
            assert!(sources.files().iter().any(|file| file.text() == HELPER),
                "retained helper has the loaded bytes, not the later edit");
            assert_eq!(witness.source_digests.len(), 2);
            assert_eq!(witness.source_digests, crate::runtime::eval::source_digests(&sources));
        }

        // EveryEntry packaging currently receives empty arguments only.
        // Compare that exact shared loader context against actual checked
        // SelectedEntry preparation. Each route uses its own same-load
        // witness; the comparator itself never reopens any source.
        fs::write(&helper, HELPER).expect("write cross-route helper");
        fs::write(&script, "use helper\nproc main(...argv: List[Str]) {\n  assert argv.len() == 999\n  assert helper.label(\"ok\") == \"never\"\n}\n")
            .expect("write cross-route entry");
        let empty_options = options(Vec::new(), None);
        let (_package, native) = super::native_program::package_with_entry_manifest(&empty_options.script)
            .expect("EveryEntry package with captured loader");
        let (prepared, ordinary) = inspect(&empty_options, || {});
        let prepared = prepared.unwrap_or_else(|_| panic!("SelectedEntry preparation failed"));
        prepared.evaluator.assert_prepared_argument_observation(
            false, &empty_options.args, &empty_options.script, &script_command_name(&empty_options.script));
        let mut ordinary = ordinary.expect("SelectedEntry captured loader");
        assert!(supported_context(&ordinary) && supported_context(&native));
        assert!(same_loader_observation(&ordinary, &native));
        let original_operand = ordinary.operand.clone();
        let alternative = format!("{}//main.xsh", root.display());
        ordinary.operand = PathBuf::from(alternative);
        assert_eq!(ordinary.operand, native.operand, "Path equality loses the spelling");
        assert!(!same_loader_observation(&ordinary, &native));
        ordinary.operand = original_operand;
        assert!(same_loader_observation(&ordinary, &native));
        ordinary.module_search = Some(OsString::from(""));
        assert!(!same_loader_observation(&ordinary, &native), "absent and empty search differ");
        ordinary.module_search = None;
        let original_cwd = ordinary.cwd.clone();
        ordinary.cwd = root.join("different-cwd");
        assert!(!same_loader_observation(&ordinary, &native));
        ordinary.cwd = original_cwd;
        assert!(same_loader_observation(&ordinary, &native));
        // Change the actual retained bytes of the next independent load.
        // Matching names/layout alone cannot establish captured source parity.
        fs::write(&helper, HELPER.replace("\"!\"", "\"?\"")).expect("change cross-route helper");
        let (prepared, changed) = inspect(&empty_options, || {});
        assert!(prepared.is_ok());
        let changed = changed.expect("changed source witness");
        assert_ne!(changed.source_digests, native.source_digests);
        assert!(!same_loader_observation(&changed, &native));

        // The same invalid OS word is not silently converted by a checked text
        // entry, and no manifest is published for failed preparation.
        fs::write(&script, "proc main(...argv: List[Str]) { assert argv.len() == 999 }\n")
            .expect("write text entry");
        let (prepared, witness) = inspect(&options(vec![OsString::from_vec(vec![0xff])], None), || {});
        let Err(RunAttempt::Output(output)) = prepared else { panic!("expected text argument refusal") };
        assert_eq!(output.status, 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains("not valid UTF-8"));
        assert!(witness.is_none());

        fs::write(&script, "let value: Int = \"wrong\"\n").expect("write ill-typed entry");
        let (prepared, witness) = inspect(&options(Vec::new(), None), || {});
        assert!(prepared.is_err());
        assert!(witness.is_none());

        fs::write(&script, "print \"ok\"\n").expect("write ordinary fixture");
        for options in [
            options(vec![OsString::from("--help")], None),
            options(Vec::new(), Some(root.join("coverage"))),
        ] {
            let (prepared, witness) = inspect(&options, || {});
            assert!(prepared.is_ok(), "ordinary route still prepares");
            assert!(witness.is_none(), "help or coverage route has no capture");
        }
        assert!(!root.join("coverage").exists(), "preparation did not write a coverage trace");

        // Complete loading alone is not enough: a real signature CLI plan is
        // refused even without the source pragma requesting a projection.
        for prefix in ["", "# xsh: selected-cli\n"] {
            fs::write(&script, format!("{prefix}cli main() {{ print \"ok\" }}\n"))
                .expect("write signature CLI fixture");
            let (prepared, witness) = inspect(&options(Vec::new(), None), || {});
            let prepared = prepared.unwrap_or_else(|_| panic!("signature CLI preparation failed"));
            assert!(!prepared.plan.has_no_signature_cli_for_observation());
            assert!(witness.is_none(), "CLI plan is outside observation scope");
        }

        fs::write(&script, "print \"ok\"\n").expect("restore ordinary fixture");
        let alias = root.join("alias.xsh");
        std::os::unix::fs::symlink(&script, &alias).expect("fixture alias");
        let (prepared, witness) = inspect(&RunOptions {
            script: alias.to_str().expect("UTF-8 alias").to_owned(),
            args: Vec::new(), coverage_trace_dir: None,
        }, || {});
        assert!(prepared.is_ok(), "ordinary alias still prepares");
        assert!(witness.as_ref().is_none_or(|witness| !supported_context(witness)),
            "alias cannot acquire strict observation");

        // A successfully loaded project can have a raw research observation,
        // but is outside the strict first sidecar context.
        let lib = root.join("lib");
        fs::create_dir(&lib).expect("create project module root");
        fs::remove_file(&helper).expect("remove earlier helper");
        fs::write(lib.join("helper.xsh"), HELPER).expect("write project helper");
        let blocked = root.join("blocked");
        fs::write(&blocked, "not a directory").expect("blocked module root");
        fs::write(&script, "use helper\nlet value = helper.label(\"ok\")\nprint ${value}\n")
            .expect("write project entry");
        fs::write(root.join(crate::project::PROJECT_CONFIG_FILE_NAME), "module_path = blocked\n  lib\n")
            .expect("write project config");
        let (prepared, witness) = inspect(&options(Vec::new(), None), || {});
        assert!(prepared.is_ok(), "ordinary project preparation still works");
        let witness = witness.expect("raw project observation");
        let (_package, native_project) = super::native_program::package_with_entry_manifest(script.to_str().expect("script path"))
            .expect("EveryEntry raw project observation");
        assert!(same_loader_observation(&witness, &native_project));
        assert!(!supported_context(&native_project), "raw agreement is not strict support");
        let mut altered = native_project;
        let missing_index = altered.absence_observations.iter().position(|event|
            event.path.as_os_str() == helper.as_os_str()
                && event.kind == crate::loader::ImportAbsenceKind::NotFound)
            .expect("observed missing direct helper");
        let blocked_path = blocked.join("helper.xsh");
        let blocked_index = altered.absence_observations.iter().position(|event|
            event.path.as_os_str() == blocked_path.as_os_str()
                && event.kind == crate::loader::ImportAbsenceKind::NotADirectory)
            .expect("observed non-directory helper parent");
        assert_ne!(missing_index, blocked_index);
        altered.absence_observations.swap(missing_index, blocked_index);
        assert!(!same_loader_observation(&witness, &altered), "raw lookup order is distinct");
        altered.absence_observations.swap(missing_index, blocked_index);
        assert!(same_loader_observation(&witness, &altered));
        let event = altered.absence_observations.iter_mut().find(|event| event.kind == crate::loader::ImportAbsenceKind::NotADirectory)
            .expect("observed non-directory lookup");
        event.kind = crate::loader::ImportAbsenceKind::NotFound;
        assert_eq!(altered.manifest, witness.manifest, "legacy byte rows merge both absence kinds");
        assert!(!same_loader_observation(&witness, &altered), "raw lookup outcome is distinct");
        assert!(witness.project_config.selected.is_some());
        assert!(!supported_context(&witness));
        let blocked_candidate = blocked.join("helper.xsh");
        let actual = witness.absence_observations.iter()
            .filter(|event| event.path.as_os_str() == helper.as_os_str() || event.path.as_os_str() == blocked_candidate.as_os_str())
            .map(|event| (event.path.clone(), event.kind, event.route)).collect::<Vec<_>>();
        use crate::loader::{ImportAbsenceKind, ImportAbsenceRoute};
        assert_eq!(actual, [
            (helper, ImportAbsenceKind::NotFound, ImportAbsenceRoute::UserLookup),
            (blocked_candidate, ImportAbsenceKind::NotADirectory, ImportAbsenceRoute::UserLookup),
        ]);
    }

    #[test]
    fn ordinary_selected_entry_observes_checked_arguments_and_refuses_other_routes() {
        if std::env::var_os(WORKER).as_deref() == Some(std::ffi::OsStr::new("1")) {
            // No path supplied by the environment can select a file to write.
            let directory = tempfile::TempDir::new().expect("create worker fixture");
            worker(&fs::canonicalize(directory.path()).expect("canonical worker fixture"));
            return;
        }
        // Isolate the opt-out in a child Rust test process; never change the
        // parent test process's current directory or environment.
        let directory = tempfile::TempDir::new().expect("create observation fixture");
        let root = fs::canonicalize(directory.path()).expect("canonical fixture");
        let name = "runner::selected_entry_observation_tests::ordinary_selected_entry_observes_checked_arguments_and_refuses_other_routes";
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .arg("--exact").arg(name).arg("--nocapture").arg("--format").arg("pretty")
            .current_dir(&root)
            .env(WORKER, "1")
            .env(crate::prepared_cache::PREPARED_CACHE_ENV, "off")
            .env_remove("XSH_MODULE_PATH")
            .env_remove(XSH_COVERAGE_TRACE_DIR)
            .env_remove(XSH_COVERAGE_COUNTED_V1_DIR)
            // These are precisely the selector/transport keys recognized by
            // route_witness::is_harness_control_env_name_bytes. This child is
            // the ordinary preparation test, not a route-witness invocation.
            .env_remove("XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER")
            .env_remove("XSHT_INTERNAL_ROUTE_WITNESS_TEST_ID")
            .env_remove("XSHT_INTERNAL_ROUTE_WITNESS_OUTPUT_DIR")
            .stdin(std::process::Stdio::null())
            .output().expect("run only the named Rust observation test");
        assert_eq!(output.status.code(), Some(0),
            "observation test failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        let stdout = std::str::from_utf8(&output.stdout).expect("UTF-8 Rust test receipt");
        let rows: Vec<_> = stdout.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(rows.len(), 3, "unexpected Rust test receipt: {stdout}");
        assert_eq!(rows[0], "running 1 test");
        assert_eq!(rows[1], format!("test {name} ... ok"));
        let (filtered, elapsed) = rows[2]
            .strip_prefix("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; ")
            .and_then(|tail| tail.split_once(" filtered out; finished in "))
            .expect("exact successful one-test summary");
        assert!(filtered.parse::<usize>().is_ok());
        assert!(elapsed.strip_suffix('s').and_then(|seconds| seconds.parse::<f64>().ok())
            .is_some_and(|seconds| seconds.is_finite() && seconds >= 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_script(name: &str, source: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xsh-runner-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("create temp script dir");
        let path = dir.join(format!("{name}.xsh"));
        fs::write(&path, source).expect("write temp script");
        path
    }

    #[test]
    fn a_cached_generic_callable_value_is_refused_like_a_direct_one() {
        for (name, callee) in [("cache-direct", "render"), ("cache-value", "f")] {
            let source = format!("use utils\npure render(value) -> Str {{ if value == null {{ \"\" }} else {{ f\"{{value}}\" }} }}\nlet f = render\nprint ${{utils.cache({callee}, [null]).require(Str)?}}\n");
            let path = temp_script(name, &source);
            let output = run_script(RunOptions { script: path.to_string_lossy().into_owned(), args: Vec::new(), coverage_trace_dir: None });
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status, 2, "{callee}");
            assert!(stderr.contains("check.callable-mismatch") && stderr.contains("type parameter T0 of generic `render`"), "{callee}: {stderr}");
        }
    }

    #[test]
    fn phase_observation_preserves_output_and_failed_preparation_boundaries() {
        for (name, source, status, stdout, checked) in [
            ("phase-success", "print \"phase output\"\n", 0, b"phase output\n".as_slice(), true),
            ("phase-check-error", "let value: Int = \"wrong\"\n", 2, b"".as_slice(), true),
            ("phase-parse-error", "let =\n", 2, b"".as_slice(), false),
        ] {
            let path = temp_script(name, source);
            let options = RunOptions {
                script: path.to_string_lossy().into_owned(),
                args: Vec::new(),
                coverage_trace_dir: None,
            };
            let ordinary = run_script(options.clone());
            let (observed, phases) = run_script_with_allocation_stats(options);
            assert_eq!(observed.status, status);
            assert_eq!(observed.stdout, stdout);
            assert_eq!(observed.status, ordinary.status);
            assert_eq!(observed.stdout, ordinary.stdout);
            assert_eq!(observed.stderr, ordinary.stderr);
            for times in [phases.phase_times.wall_time_ns, phases.phase_times.cpu_time_ns] {
                assert!(times.project_parse_load_exclusive.is_some());
                assert_eq!(times.check_solve_fact_build_exclusive.is_some(), checked);
                assert_eq!(times.declaration_publication_exclusive.is_some(), status == 0);
                assert_eq!(times.lower_verify_install_exclusive.is_some(), status == 0);
                assert_eq!(times.execution_finish_exclusive.is_some(), status == 0);
                assert_eq!(times.execution_exclusive.is_some(), status == 0);
                if let (Some(outer), Some(execution)) = (times.execution_finish_exclusive, times.execution_exclusive) {
                    assert!(execution <= outer);
                }
                let top_level = times.preparation_inclusive
                    + times.execution_finish_exclusive.unwrap_or(0)
                    + times.diagnostic_finish_exclusive.unwrap_or(0);
                assert!(top_level <= times.run_inclusive);
                assert_eq!(times.diagnostic_finish_exclusive.is_some(), status != 0);
            }
            fs::remove_dir_all(path.parent().expect("temporary script parent"))
                .expect("remove phase fixture");
        }
    }

    #[test]
    fn phase_clock_records_independent_cpu_and_wall_deltas() {
        let wall = Instant::now();
        let mut readings = [
            PhaseClockReading { wall, process_cpu_ns: 100 },
            PhaseClockReading { wall: wall + std::time::Duration::from_nanos(10), process_cpu_ns: 125 },
        ].into_iter();
        let mut times = RuntimePhaseTimes::default();
        let result = observe_phase_time_with_clock(
            Some(times.slot(|times| &mut times.execution_finish_exclusive)),
            || readings.next().expect("exactly two phase clock reads"),
            || 42,
        );
        assert_eq!(result, 42);
        assert!(readings.next().is_none());
        assert_eq!(times.wall_time_ns.execution_finish_exclusive, Some(10));
        assert_eq!(times.cpu_time_ns.execution_finish_exclusive, Some(25));
        assert!(times.cpu_time_ns.diagnostic_finish_exclusive.is_none());
    }

    #[test]
    fn disabled_phase_observation_does_not_read_either_clock() {
        assert_eq!(observe_phase_time_with_clock(None, || panic!("disabled observer read a clock"), || 42), 42);
    }

    #[test]
    fn compact_indexed_runner_attempt_executes_covered_script() {
        let path = temp_script(
            "compact-runner",
            "pure double(n: Int) -> Int {
  return n * 2
}

pure add_one(n: Int) -> Int {
  return double(n) + 1
}

add_one(4)
",
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("covered compact script");
        assert_eq!(output.status, 9);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn prepared_test_full_trace_stays_expanded_with_coverage_environment() {
        use crate::runtime::{eval::TestCancellation, value::Value};
        use crate::trace::{TraceKind, TracePayload};

        let name = "prepared-coverage-trace.xsh";
        let source = r#"test coverage_trace {
  var index = 0
  while index < 4 {
    assert bytes.unpack_be(b"\x01", 1)? == 1
    index += 1
  }
}
"#;
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            name, crate::loader::entry_source_from_text(name, source.to_owned()), Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let id = parsed.arena.source_text_source_id().expect("script source");
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(Arc::new(parsed.arena), id, checked).expect("test program");
        let overlay = || vec![(XSH_COVERAGE_TRACE_DIR.as_bytes().to_vec(), b"unused".to_vec())];
        for force_frames in [false, true] {
            let full = prepared.eval_test("coverage_trace", Value::Unit, true, force_frames, overlay(), TestCancellation::default());
            let compact = prepared.eval_test_for_coverage("coverage_trace", Value::Unit, force_frames, overlay(), TestCancellation::default());
            for result in [&full, &compact] {
                assert_eq!(result.output.status, 0, "{:?} {:?}", result.output.diagnostics, result.output.traceback);
                assert!(result.output.trace_events.iter().any(|event| event.kind == TraceKind::CoverageBranch));
            }
            let is_unpack = |row: &&TraceEvent| {
                row.kind == TraceKind::ModuleCall && row.api_id.as_deref() == Some("module.bytes.unpack_be")
            };
            let expanded = full.output.trace_events.iter().filter(is_unpack).collect::<Vec<_>>();
            assert_eq!(expanded.len(), 4);
            assert!(expanded.iter().all(|event| matches!(&event.payload, TracePayload::None)));
            assert!(expanded.iter().all(|event| event.parent_event_id.is_some()));
            assert!(expanded.windows(2).all(|rows| rows[0].event_id < rows[1].event_id));
            let mut counted = compact.output.trace_events.iter().filter(is_unpack);
            let event = counted.next().expect("counted call site");
            assert!(matches!(&event.payload, TracePayload::Coverage { count: 4, outcome: None }));
            assert!(counted.next().is_none());
        }
    }

    #[test]
    fn compact_indexed_coverage_trace_preserves_function_definition_span() {
        let path = temp_script(
            "compact-definition-span",
            "pure double(n: Int) -> Int {\n  return n * 2\n}\n\nproc main() [error] {\n  test.eq(double(4), 8)?\n}\n",
        );
        let trace_dir = path
            .parent()
            .expect("temporary script parent")
            .join("coverage-traces");
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: Some(trace_dir.clone()),
        })
        .expect("compact runner attempt")
        .expect("definition-span script should run");
        assert_eq!(output.status, 0);

        let trace_path = fs::read_dir(&trace_dir)
            .expect("coverage trace directory")
            .map(|entry| entry.expect("coverage trace entry").path())
            .find(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "jsonl")
            })
            .expect("coverage trace file");
        let trace = fs::read_to_string(trace_path).expect("read coverage trace");
        let pure_enter = trace
            .lines()
            .find(|line| line.contains("\"kind\":\"pure.enter\""))
            .expect("pure enter event");
        assert!(
            pure_enter.contains("\"definition_span\":") && pure_enter.contains("\"start_line\":1"),
            "{pure_enter}"
        );

        let _ = fs::remove_dir_all(path.parent().expect("temporary script parent"));
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_path_parse_and_print() {
        let path = temp_script(
            "compact-path-print",
            r#"let root = fp"{args[0]}"
print $root
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["/tmp/xsh-compact".into()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("path parse and print should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"/tmp/xsh-compact\n");
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_path_constructor_binding_inference() {
        let path = temp_script(
            "compact-path-constructor",
            r#"let root = Path(args[0])
let child = fp"{root}/child"
print $child
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["/tmp/xsh-compact".into()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("Path constructor binding should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"/tmp/xsh-compact/child\n");
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_path_constructor_param_default() {
        let path = temp_script(
            "compact-path-default",
            r#"proc main(root: Path = Path("/tmp/xsh-compact")) -> Result[Unit] {
  print $root
}
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("Path constructor default should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"/tmp/xsh-compact\n");
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_result_unit_fallthrough() {
        let path = temp_script(
            "compact-result-unit-fallthrough",
            r#"proc main() [error] {
  test.eq(1, 1)?
}
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("Result[Unit] fallthrough should be compact-covered");

        assert_eq!(output.status, 0);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_named_helper_call() {
        let path = temp_script(
            "compact-named-helper-call",
            r#"pure label(value: Str, suffix: Str = "!") -> Str {
  return value + suffix
}

proc main() [error] {
  test.eq(label(value: "ok"), "ok!")?
}
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("named helper call should be compact-covered");

        assert_eq!(output.status, 0);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_propagates_top_level_result_err() {
        let path = temp_script(
            "compact-top-level-result-err",
            r#"proc fail() [process, error] {
  run false
}

fail()
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("top-level Result error should be compact-covered");

        assert_eq!(output.status, 3);
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.starts_with("err: `false` exited 1\n"),
            "stderr: {stderr}"
        );
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_skips_standard_use() {
        let path = temp_script(
            "compact-standard-use",
            r#"use fs
let root = fp"{args[0]}"
print $root
"#,
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["/tmp/xsh-compact-use".into()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("standard use should stay on the executable program path");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"/tmp/xsh-compact-use\n");
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_loads_user_module_without_compat_program() {
        let path = temp_script(
            "compact-user-use",
            r#"use compact_user_helper

let value = compact_user_helper.label("ok")
print ${value}
"#,
        );
        let helper = path
            .parent()
            .expect("temp script has parent")
            .join("compact_user_helper.xsh");
        fs::write(
            &helper,
            r#"##! Compact runner helper module.
## Labels a value.
export pure label(value: Str) -> Str {
  return value + "!"
}
"#,
        )
        .expect("write helper module");
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("user module use should stay on the executable program path");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"ok!\n");
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&helper);
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_implicit_rest_main() {
        let path = temp_script(
            "compact-auto-main",
            "proc main(...argv: List[Str]) [error] -> Int {
  return argv.len()
}
",
        );
        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["one".into(), "two".into()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("implicit rest main should be compact-covered");

        assert_eq!(output.status, 2);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn run_script_uses_compact_runner_by_default_for_covered_scripts() {
        let path = temp_script(
            "compact-default-runner",
            r#"let root = fp"{args[0]}"
print $root
"#,
        );
        let before = COMPACT_RUNNER_SUCCESSES.load(Ordering::Relaxed);
        let output = run_script(RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["/tmp/xsh-compact-default".into()],
            coverage_trace_dir: None,
        });
        let after = COMPACT_RUNNER_SUCCESSES.load(Ordering::Relaxed);

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"/tmp/xsh-compact-default\n");
        assert!(output.stderr.is_empty());
        assert!(
            after > before,
            "covered run_script invocation should return through compact runner"
        );
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn runner_renders_shared_module_diagnostics_once() {
        let script = temp_script(
            "shared-module-docs",
            "use helper
use left
use right
",
        );
        let root = script.parent().expect("temporary script parent");
        fs::write(
            root.join("helper.xsh"),
            "##! Helper module.\n## This comment is not attached to an export.\nlet value = 1\n\n## Exports a value.\nexport let exported: Int = value\n",
        )
        .expect("write helper module");
        fs::write(
            root.join("left.xsh"),
            "##! Left module.\n## Exports a value.\nexport let value: Int = 1\n",
        )
        .expect("write left module");
        fs::write(
            root.join("right.xsh"),
            "##! Right module.\n## Exports a value.\nexport let value: Int = 2\n",
        )
        .expect("write right module");
        let output = run_script(RunOptions {
            script: script.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status, 2);
        assert_eq!(
            stderr.matches("check.orphan-doc-comment").count(),
            1,
            "shared-module diagnostics should render once: {stderr}"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn prepared_benchmark_script_matches_normal_execution() {
        let path = temp_script(
            "prepared-benchmark-script",
            r#"let root = fp"{args[0]}"
print $root
"#,
        );
        let options = RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec!["/tmp/xsh-prepared-benchmark".into()],
            coverage_trace_dir: None,
        };
        let expected = run_script(options.clone());
        let actual = prepare_benchmark_script(options)
            .expect("prepare benchmark script")
            .run();

        assert_eq!(actual.status, expected.status);
        assert_eq!(actual.stdout, expected.stdout);
        assert_eq!(actual.stderr, expected.stderr);
        let _ = fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn diagnostic_attempt_reuses_loaded_entry_source() {
        let source = "proc main(...argv: List[Str]) {\n  let _ = argv\n";
        let path = temp_script("diagnostic-attempt-source", source);
        let script = path.to_string_lossy().into_owned();
        let attempt = try_run_program(&RunOptions {
            script: script.clone(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt");
        let RunAttempt::Diagnostics { entry_source, .. } = attempt else {
            panic!("syntax diagnostics should preserve the already loaded source");
        };
        fs::remove_file(&path).expect("remove original script after diagnostics preparation");

        let checked_program = parse_load_check_entry_source_with_token_table(
            &script,
            entry_source,
            Vec::new(),
            CheckOptions::default(),
            None,
        );
        assert!(!checked_program.parsed.diagnostics.is_empty());
        assert_eq!(
            checked_program
                .sources
                .get(checked_program.entry_source_id)
                .unwrap()
                .text(),
            source,
        );
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_extension_count_shape() {
        let path = temp_script(
            "compact-extension-count",
            r#"let root = fp"{args[0]}"

let stats = fs.files(root, gitignore: false, stat: false)
  |> where .ext != ""
  |> count { |entry|
    entry.ext.lower()
  }

let counts = stats.keys()
  |> map { |ext|
    {count: stats.get(ext) ?? 0, ext: ext}
  }
  |> sort-by .count

for row in counts {
  print f"{row.count} {row.ext}"
}
"#,
        );
        let corpus = path.parent().expect("script parent").join("corpus");
        fs::create_dir_all(corpus.join("nested")).expect("create corpus");
        fs::write(corpus.join("one.rs"), b"").expect("write corpus file");
        fs::write(corpus.join("nested").join("two.rs"), b"").expect("write corpus file");
        fs::write(corpus.join("readme.md"), b"").expect("write corpus file");
        fs::write(corpus.join("no_ext"), b"").expect("write corpus file");

        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec![corpus.as_os_str().to_owned()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("extension-count shape should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"1 md\n2 rs\n");
        assert!(output.stderr.is_empty());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_range_flat_map_sum_collect() {
        let path = temp_script(
            "compact-range-stream",
            "pure expand(seed: Int) -> List[Int] {
  return [seed, seed + 1]
}

let rows = range(0, 4)
  |> flat-map { |seed|
    expand(seed)
  }
  |> collect()

let total = rows |> sum
print $total
",
        );

        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("range/flat-map/sum/collect shape should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"16\n");
        assert!(output.stderr.is_empty());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_json_log_rollup_shape() {
        let path = temp_script(
            "compact-json-rollup",
            r#"type LogLine = {service: Str, level: Str, duration_ms: Int}
let root = fp"{args[0]}"
let logs = fp"{root}/logs"

let log_texts = fs.walk(logs, gitignore: false)
  |> where .kind == "file" and .ext == "jsonl"
  |> sort-by .path
  |> map { |entry|
    entry.path.read_text()?
  }

let rows = log_texts.join()
  |> json.lines
  |> map { |line| line.require(LogLine)? }
  |> where .level != "debug"
  |> group-by f"{.service}:{.level}"
  |> map { |bucket|
    {
      key: bucket.key,
      count: bucket.items |> count(),
      duration_ms: bucket.items
        |> map .duration_ms
        |> sum,
    }
  }
  |> sort-by .key

for row in rows {
  print f"{row.key} {row.count} {row.duration_ms}"
}
"#,
        );
        let corpus = path.parent().expect("script parent").join("corpus");
        let logs = corpus.join("logs");
        fs::create_dir_all(&logs).expect("create logs");
        fs::write(
            logs.join("a.jsonl"),
            b"{\"service\":\"api\",\"level\":\"info\",\"duration_ms\":11}\n{\"service\":\"api\",\"level\":\"debug\",\"duration_ms\":99}\n",
        )
        .expect("write log");
        fs::write(
            logs.join("b.jsonl"),
            b"{\"service\":\"worker\",\"level\":\"warn\",\"duration_ms\":3}\n{\"service\":\"api\",\"level\":\"error\",\"duration_ms\":7}\n",
        )
        .expect("write log");
        fs::write(logs.join("ignore.txt"), b"not json").expect("write ignored file");

        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec![corpus.as_os_str().to_owned()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("json-log-rollup shape should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(
            output.stdout,
            b"api:error 1 7\napi:info 1 11\nworker:warn 1 3\n"
        );
        assert!(output.stderr.is_empty());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_manifest_hash_shape() {
        let path = temp_script(
            "compact-manifest-hash",
            r#"let root = fp"{args[0]}"
let pkgroot = fp"{root}/pkgroot"

let manifest = fs.files(pkgroot, gitignore: false)
  |> map { |entry|
    let data = entry.path.read_bytes()?

    {
      path: entry.path.strip_prefix(pkgroot)?.display(),
      sha256: data.sha256().hex(),
      size: data.len(),
      executable: entry.mode % 512 == 493,
    }
  }
  |> sort-by .path

let manifest_json = json.encode(manifest)?

let total_size = manifest
  |> map .size
  |> sum

print ${manifest |> count()} $total_size manifest[0].path manifest[0].sha256 manifest_json.count_lines()
"#,
        );
        let corpus = path.parent().expect("script parent").join("corpus");
        let pkgroot = corpus.join("pkgroot");
        let config = b"name = \"demo\"\n";
        let payload = b"payload";
        fs::create_dir_all(pkgroot.join("etc").join("demo")).expect("create config dir");
        fs::create_dir_all(pkgroot.join("usr").join("share").join("demo"))
            .expect("create payload dir");
        fs::write(pkgroot.join("etc").join("demo").join("config.toml"), config)
            .expect("write config");
        fs::write(
            pkgroot
                .join("usr")
                .join("share")
                .join("demo")
                .join("payload.txt"),
            payload,
        )
        .expect("write payload");

        let digest =
            crate::modules::hash::digest_bytes(crate::modules::hash::HashAlgorithm::Sha256, config);
        let expected = format!(
            "2 {} etc/demo/config.toml {} 1\n",
            config.len() + payload.len(),
            crate::modules::hash::digest_hex(&digest),
        );

        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec![corpus.as_os_str().to_owned()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("manifest-hash shape should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, expected.as_bytes());
        assert!(output.stderr.is_empty());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn compact_indexed_runner_attempt_covers_archive_package_shape() {
        let path = temp_script(
            "compact-archive-package",
            r#"let root = fp"{args[0]}"
let pkgroot = fp"{root}/pkgroot"
let work_root = fs.tempdir()?
defer work_root.close()?
let work = work_root.host_path()?
let tarball = fp"{work}/package.tar.gz"
archive.create(tarball, pkgroot, [p"."], .Tar, compression: .Gzip, collision: .Replace)?
let entries = archive.list(tarball, .Tar)?.collect()
let extracted = fp"{work}/extracted"
archive.extract(tarball, extracted, .Tar)?
let config = fp"{extracted}/etc/demo/config.toml".read_text()?
let payload = fp"{extracted}/usr/share/demo/payload.txt".read_bytes()?
print ${entries |> count()} config.count_lines() payload.sha256().hex()
"#,
        );
        let corpus = path.parent().expect("script parent").join("corpus");
        let pkgroot = corpus.join("pkgroot");
        let config = b"name = \"demo\"\n";
        let payload = b"payload";
        fs::create_dir_all(pkgroot.join("etc").join("demo")).expect("create config dir");
        fs::create_dir_all(pkgroot.join("usr").join("share").join("demo"))
            .expect("create payload dir");
        fs::write(pkgroot.join("etc").join("demo").join("config.toml"), config)
            .expect("write config");
        fs::write(
            pkgroot
                .join("usr")
                .join("share")
                .join("demo")
                .join("payload.txt"),
            payload,
        )
        .expect("write payload");

        let digest = crate::modules::hash::digest_bytes(
            crate::modules::hash::HashAlgorithm::Sha256,
            payload,
        );
        let expected = format!("7 1 {}\n", crate::modules::hash::digest_hex(&digest));

        let output = try_run_compact_indexed_script(&RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: vec![corpus.as_os_str().to_owned()],
            coverage_trace_dir: None,
        })
        .expect("compact runner attempt")
        .expect("archive-package shape should be compact-covered");

        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, expected.as_bytes());
        assert!(output.stderr.is_empty());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    // A call that spreads a record into named arguments binds the record
    // once and reads each field where it is passed, so the stack it takes to
    // prepare and run does not grow with the record's width. It once bound a
    // slot per field, each binding nested in the one before, and every pass
    // over the lowered program recursed through that nesting: a few thousand
    // fields overflowed the stack. The preparing thread is given a fixed
    // stack here, so the bound holds whatever limit the host gives a main
    // thread.
    #[test]
    fn a_wide_named_spread_is_prepared_within_a_fixed_stack() {
        const FIELDS: usize = 4000;
        let declared = (0..FIELDS)
            .map(|index| format!("f{index}: Int"))
            .collect::<Vec<_>>()
            .join(", ");
        let values = (0..FIELDS)
            .map(|index| format!("f{index}: {index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let path = temp_script(
            "wide-named-spread",
            &format!(
                "type Wide = {{{declared}}}\n\nproc rebuild(wide: Wide) -> Wide {{\n  Wide(...wide)\n}}\n\nlet wide: Wide = {{{values}}}\nlet again = rebuild(wide)\nprint ${{again.f{}}}\n",
                FIELDS - 1
            ),
        );
        let options = RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        };
        let output = std::thread::Builder::new()
            .stack_size(3 * 1024 * 1024)
            .spawn(move || run_script(options))
            .expect("spawn the preparing thread")
            .join()
            .expect("the run finishes");

        assert_eq!(
            output.status,
            0,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, format!("{}\n", FIELDS - 1).as_bytes());
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    /// Source that repeats one nesting construct `levels` times, with the
    /// number of repetitions that reaches the nesting limit exactly.
    fn nested_source(family: &str, levels: usize) -> String {
        let open = |text: &str| text.repeat(levels);
        match family {
            "list" => format!("let x = {}1{}\nprint \"ok\"\n", open("["), open("]")),
            "record" => format!("let x = {}1{}\nprint \"ok\"\n", open("{a: "), open("}")),
            "call" => format!(
                "pure f(v: Int) -> Int {{\n  v + 1\n}}\n\nlet x = {}1{}\nprint \"ok\"\n",
                open("f("),
                open(")")
            ),
            "method" => format!("let x = \" a \"{}\nprint \"ok\"\n", open(".trim()")),
            "sum" => format!("let x = 1{}\nprint \"ok\"\n", open(" + 1")),
            "not" => format!("let x = {}true\nprint \"ok\"\n", open("! ")),
            "type" => format!(
                "let x: {}Int{} = {}{}\nprint \"ok\"\n",
                open("List["),
                open("]"),
                open("["),
                open("]")
            ),
            "pattern" => format!(
                "let v = {}1{}\nmatch v {{\n  {}x{} => print \"ok\"\n  else => print \"no\"\n}}\n",
                open("["),
                open("]"),
                open("["),
                open("]")
            ),
            "if" => format!("{}print \"ok\"\n{}", open("if true {\n"), open("}\n")),
            "if value" => format!(
                "let x = {}1{}\nprint \"ok\"\n",
                open("if true { "),
                open(" } else { 0 }")
            ),
            "stage block" => format!(
                "let x = {}1{}\nprint \"ok\"\n",
                open("[1] |> map { "),
                open(" }")
            ),
            "destructure" => {
                let mut source = "let r0 = 1\n".to_string();
                for level in 1..=levels {
                    source.push_str(&format!("let r{level} = {{a: r{}}}\n", level - 1));
                }
                format!("{source}let {}x{} = r{levels}\nprint \"ok\"\n", open("{a: "), open("}"))
            }
            "interpolation" => {
                let mut value = "1".to_string();
                for _ in 0..levels {
                    value = format!("f\"{{{value}}}\"");
                }
                format!("let x = {value}\nprint \"ok\"\n")
            }
            other => panic!("unknown family {other}"),
        }
    }

    /// Runs `source` the way `xsh` does, preparing it on a thread whose stack
    /// is the 8 MiB of a main thread at most, whatever the host's limit is.
    /// An unoptimized build prepares on the larger stack `xsh` gives it.
    fn run_on_fixed_stack(name: &str, source: &str) -> ScriptOutput {
        let path = temp_script(name, source);
        let options = RunOptions {
            script: path.to_string_lossy().into_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        };
        let output = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(move || on_preparation_stack(move || run_script(options)))
            .expect("spawn the main-thread stand-in")
            .join()
            .expect("the run finishes");
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
        output
    }

    // Each family reaches the limit of 128 levels with the count given here:
    // a script that deep is prepared and evaluated, and one more repetition
    // is the nesting diagnostic. The counts differ because a repetition is
    // one level for a list and several for a block, which holds a statement
    // that holds an expression.
    #[test]
    fn nesting_runs_at_the_limit_and_is_a_diagnostic_one_level_past_it() {
        for (family, at_limit) in [
            ("list", 126),
            ("record", 126),
            ("call", 126),
            ("method", 63),
            ("sum", 126),
            ("not", 126),
            ("type", 126),
            ("pattern", 126),
            ("if", 63),
            ("if value", 62),
            ("stage block", 42),
            ("destructure", 127),
        ] {
            let name = family.replace(' ', "-");
            let output = run_on_fixed_stack(&name, &nested_source(family, at_limit));
            assert_eq!(
                (output.status, output.stdout.as_slice()),
                (0, b"ok\n".as_slice()),
                "{family} at {at_limit}: {}",
                String::from_utf8_lossy(&output.stderr)
            );

            let output = run_on_fixed_stack(&name, &nested_source(family, at_limit + 1));
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status, 2, "{family} at {}: {stderr}", at_limit + 1);
            assert!(
                stderr.starts_with("err[parse.nesting-depth]: nesting is deeper than 128 levels"),
                "{family} at {}: {stderr}",
                at_limit + 1
            );
            assert_eq!(stderr.matches("err[").count(), 1, "{family}: {stderr}");
            assert!(output.stdout.is_empty(), "{family}");
        }
    }

    const MODULE_CACHE_WORKER: &str = "XSH_RUNNER_MODULE_CACHE_WORKER";

    fn module_images(cache: &Path) -> Vec<(OsString, u64, i64, i64)> {
        use std::os::unix::fs::MetadataExt;
        let mut images = fs::read_dir(cache)
            .expect("read the prepared cache")
            .map(|entry| entry.expect("read a cache entry"))
            .filter(|entry| entry.file_name().as_bytes().ends_with(b".module.xshprep"))
            .map(|entry| {
                let metadata = entry.metadata().expect("stat a module image");
                (entry.file_name(), metadata.ino(), metadata.mtime(), metadata.mtime_nsec())
            })
            .collect::<Vec<_>>();
        images.sort();
        images
    }

    fn run_module_cache_worker(root: &Path) {
        let cache = root.join("cache");
        let plugin = root.join("plugin.xsh");
        let loader = root.join("loader.xsh");
        let write_plugin = |value: u32| {
            fs::write(&plugin, format!("##! Plugin.\n\n## Value.\nexport let value = {value}\n")).expect("write the plugin");
        };
        let script = loader.to_string_lossy().into_owned();
        fs::write(
            &loader,
            format!(
                "type Plugin = module {{ export let value: Int }}\nlet plugin = module.load(p\"{}\")?.require(Plugin)?\nprint ${{plugin.value}}\n",
                plugin.display()
            ),
        )
        .expect("write the loader");
        let options = RunOptions { script: script.clone(), args: Vec::new(), coverage_trace_dir: None };

        write_plugin(1);
        let cached = run_script(options.clone());
        assert_eq!((cached.status, cached.stdout.as_slice()), (0, b"1\n".as_slice()), "{}", String::from_utf8_lossy(&cached.stderr));
        let stored = module_images(&cache);
        assert_eq!(stored.len(), 1, "the run with the cache stores its module program");

        write_plugin(2);
        let entry = crate::loader::entry_source_from_bytes(&script, fs::read(&loader).expect("read the loader"));
        let entry_id = entry.source_id;
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(&script, entry, Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let direct = Evaluator::new_with_sources(Vec::new(), sources).with_script_operand(&script).eval(&parsed.arena, entry_id);
        assert_eq!((direct.status, direct.stdout.as_slice()), (0, b"2\n".as_slice()), "{}", String::from_utf8_lossy(&direct.stderr));
        assert_eq!(module_images(&cache), stored, "a direct evaluation used the cache of an earlier run");

        write_plugin(3);
        let (timed, _) = run_script_with_allocation_stats(options);
        assert_eq!((timed.status, timed.stdout.as_slice()), (0, b"3\n".as_slice()), "{}", String::from_utf8_lossy(&timed.stderr));
        assert_eq!(module_images(&cache), stored, "a phase-timed run used the cache of an earlier run");
    }

    #[test]
    fn module_cache_stays_with_the_run_that_enabled_it() {
        if let Some(root) = std::env::var_os(MODULE_CACHE_WORKER) {
            let root = PathBuf::from(root);
            std::thread::Builder::new()
                .stack_size(16 * 1024 * 1024)
                .spawn(move || run_module_cache_worker(&root))
                .expect("spawn the module cache worker")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
            return;
        }
        let root = tempfile::TempDir::new().expect("create the module cache fixture");
        let test_name = std::thread::current().name().expect("named test thread").to_string();
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .arg("--exact")
            .arg(&test_name)
            .arg("--nocapture")
            .env(MODULE_CACHE_WORKER, root.path())
            .env(crate::prepared_cache::PREPARED_CACHE_ENV, root.path().join("cache"))
            .stdin(std::process::Stdio::null())
            .output()
            .expect("run the module cache worker");
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "worker failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // The parser stops at the limit instead of recursing through the whole
    // input, in a string's interpolations as in the file itself, so input far
    // past the limit costs no more stack than input just past it.
    #[test]
    fn a_destructuring_target_far_past_the_limit_is_the_nesting_diagnostic() {
        let levels = 200_000;
        let source = format!("let r = {{a: 1}}\nlet {}x{} = r\n", "{a: ".repeat(levels), "}".repeat(levels));
        let output = run_on_fixed_stack("far-destructure", &source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status, 2, "{}", &stderr[..stderr.len().min(300)]);
        assert!(stderr.starts_with("err[parse.nesting-depth]"), "{}", &stderr[..stderr.len().min(300)]);
        assert_eq!(stderr.matches("err[").count(), 1);
    }

    #[test]
    fn nesting_far_past_the_limit_is_the_same_diagnostic() {
        for family in ["list", "call", "if", "sum", "method", "interpolation"] {
            let output =
                run_on_fixed_stack(&format!("far-{family}"), &nested_source(family, 50_000));
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status, 2, "{family}: {stderr}");
            assert!(
                stderr.starts_with("err[parse.nesting-depth]"),
                "{family}: {}",
                &stderr[..stderr.len().min(300)]
            );
            assert_eq!(stderr.matches("err[").count(), 1, "{family}");
        }
    }
}
