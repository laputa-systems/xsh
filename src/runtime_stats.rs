//! Allocation traffic and observed wall/CPU boundaries for one indexed run.
//!
//! Wall time uses the monotonic clock and includes observer overhead. Allocation
//! traffic remains thread-attributed. CPU covers this process's threads and
//! excludes descendants and waiting; none of these signals measures process RSS.

use crate::execution::script::{RunOptions, ScriptOutput};
use crate::mem_track::{self, AllocTraffic, WorkerAllocationScope, WorkerTrafficTotals};
use crate::runner::{RuntimeAllocationPhases, run_script_with_allocation_stats};

pub use crate::runner::run_script_with_profile;

/// SHA-256 of the source names and text actually loaded in their identity order.
/// The framing is the embedded native-program source bundle: each name and
/// UTF-8 text is prefixed with its little-endian u64 byte length. This is an
/// observation of the loaded source map, not a digest of a later disk read.
pub fn profile_source_bundle_sha256(sources: &crate::source::SourceMap) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for source in sources.files() {
        for part in [source.name().as_bytes(), source.text().as_bytes()] {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        }
    }
    digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Observed calls and the source map that resolves their spans.
pub struct ScriptProfile {
    pub state: crate::runtime::eval::profile::ProfileState,
    pub sources: std::sync::Arc<crate::source::SourceMap>,
}

/// Aggregate allocation traffic from explicitly instrumented runtime workers.
///
/// `peak_thread_bytes` is the sum of each worker's thread-local peak. It is an
/// allocation-pressure signal, not a process RSS measurement or a precise
/// concurrent-live total: values may cross thread boundaries before dropping.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorkerAllocationStats {
    pub stage_count: usize,
    pub alloc_count: usize,
    pub alloc_bytes: usize,
    pub peak_thread_bytes: usize,
    pub attributions: Vec<WorkerAllocationAttribution>,
}

/// Aggregate worker allocation traffic for one execution segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkerAllocationAttribution {
    pub scope: &'static str,
    pub alloc_count: usize,
    pub alloc_bytes: usize,
}

impl WorkerAllocationStats {
    fn from_totals(totals: WorkerTrafficTotals) -> Self {
        Self {
            stage_count: totals.stage_count,
            alloc_count: totals.alloc_count,
            alloc_bytes: totals.alloc_bytes,
            peak_thread_bytes: totals.peak_thread_bytes,
            attributions: WorkerAllocationScope::ALL
                .into_iter()
                .zip(totals.scopes)
                .map(|(scope, traffic)| WorkerAllocationAttribution {
                    scope: scope.label(),
                    alloc_count: traffic.alloc_count,
                    alloc_bytes: traffic.alloc_bytes,
                })
                .collect(),
        }
    }
}

/// Thread-attributed allocation phases for one script run.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuntimeAllocationStats {
    pub tracking_active: bool,
    pub construction: AllocTraffic,
    /// The caller thread's controller stage: what the run did outside the
    /// evaluation thread.
    pub controller: AllocTraffic,
    /// The evaluation thread: where the script's statements actually run, and
    /// therefore where a script's own allocation traffic lands. Live bytes are
    /// a thread-local balance, not retained process memory: a free on another
    /// thread does not debit this thread.
    pub execution: AllocTraffic,
    pub workers: WorkerAllocationStats,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RuntimePhaseTimes {
    pub wall_time_ns: RuntimePhaseDurations,
    pub cpu_time_ns: RuntimePhaseDurations,
    pub allocation: RuntimePhaseAllocation,
    pub checker_detail: Option<CheckerPhaseDetail>,
}

/// Allocation requests one thread made inside a preparation phase.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct PhaseTraffic {
    pub alloc_count: usize,
    pub alloc_bytes: usize,
}

impl PhaseTraffic {
    pub fn record(&mut self, before: &crate::mem_track::AllocTraffic, after: &crate::mem_track::AllocTraffic) {
        self.alloc_count = self.alloc_count.saturating_add(after.alloc_count.saturating_sub(before.alloc_count));
        self.alloc_bytes = self.alloc_bytes.saturating_add(after.alloc_bytes.saturating_sub(before.alloc_bytes));
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RuntimePhaseAllocation {
    pub project_parse_load_exclusive: PhaseTraffic,
    pub check_solve_fact_build_exclusive: PhaseTraffic,
    pub declaration_publication_exclusive: PhaseTraffic,
    pub lower_verify_install_exclusive: PhaseTraffic,
}

pub(crate) struct PhaseDurationSlot<'a> {
    pub wall_ns: &'a mut Option<u128>,
    pub cpu_ns: &'a mut Option<u128>,
    pub traffic: Option<&'a mut PhaseTraffic>,
}

/// Nested elapsed observations for one checked preparation. The outer
/// checker duration owns the entire interval; do not count these again.
#[derive(Clone, Copy)]
pub(crate) enum CheckerPhase {
    ArgsDomain,
    ModuleRecords,
    ModuleCheck,
    EntryCheck,
    OutputPublication,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct CheckerPhaseDetail {
    wall: [Option<u128>; 5],
    cpu: [Option<u128>; 5],
    pub(crate) module_detail: Option<ModulePhaseDetail>,
}

#[derive(Clone, Copy)]
pub(crate) enum ModulePhase { RecordSetup, SolveInclusive, Finalize }

#[derive(Clone, Copy)]
pub(crate) enum ModuleProbePhase { Setup, Body }

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ModuleProbeDetail {
    wall: [Option<u128>; 2],
    cpu: [Option<u128>; 2],
    pub(crate) passes: usize,
}

impl ModuleProbeDetail {
    pub(crate) fn slot(&mut self, phase: ModuleProbePhase) -> PhaseDurationSlot<'_> {
        let index = phase as usize;
        PhaseDurationSlot { wall_ns: &mut self.wall[index], cpu_ns: &mut self.cpu[index], traffic: None }
    }
}

/// Aggregated completed intervals, with no module names or source paths.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ModulePhaseDetail {
    wall: [Option<u128>; 3],
    cpu: [Option<u128>; 3],
    pub(crate) probes: ModuleProbeDetail,
    pub(crate) visits: usize,
    pub(crate) checked: usize,
    pub(crate) finalized: usize,
}

impl ModulePhaseDetail {
    pub(crate) fn slot(&mut self, phase: ModulePhase) -> PhaseDurationSlot<'_> {
        let index = phase as usize;
        PhaseDurationSlot { wall_ns: &mut self.wall[index], cpu_ns: &mut self.cpu[index], traffic: None }
    }
}

#[cfg(any(test, feature = "native-lex"))]
#[derive(deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct ModulePhaseClockReport {
    module_check_inclusive: u128,
    module_record_setup: u128,
    module_solve_inclusive: u128,
    module_finalize: u128,
    module_orchestration_other: u128,
    probe_setup_aggregate: u128,
    probe_body_aggregate: u128,
    fixedpoint_other: u128,
}

#[cfg(any(test, feature = "native-lex"))]
impl ModulePhaseClockReport {
    fn complete(outer: u128, phases: [Option<u128>; 3], probes: [Option<u128>; 2]) -> Option<Self> {
        let [setup, solve, finalize] = phases;
        let [probe_setup, probe_body] = probes;
        let (setup, solve, finalize) = (setup?, solve?, finalize?);
        let (probe_setup, probe_body) = (probe_setup?, probe_body?);
        let sums = setup.checked_add(solve)?.checked_add(finalize)?;
        Some(Self {
            module_check_inclusive: outer,
            module_record_setup: setup,
            module_solve_inclusive: solve,
            module_finalize: finalize,
            module_orchestration_other: outer.checked_sub(sums)?,
            probe_setup_aggregate: probe_setup,
            probe_body_aggregate: probe_body,
            fixedpoint_other: solve.checked_sub(probe_setup.checked_add(probe_body)?)?,
        })
    }
}

#[cfg(any(test, feature = "native-lex"))]
impl ModulePhaseDetail {
    fn complete_counts(&self) -> bool {
        self.checked > 0 && self.checked <= self.visits && self.finalized == self.checked
            && self.probes.passes >= self.checked
    }
}

#[cfg(any(test, feature = "native-lex"))]
#[derive(deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct CheckerPhaseClockReport {
    outer_check_inclusive: u128,
    args_domain_and_headers: u128,
    module_records_prepare: u128,
    module_check_aggregate: u128,
    entry_check_aggregate: u128,
    check_output_publication: u128,
    other_exclusive: u128,
}

#[cfg(any(test, feature = "native-lex"))]
impl CheckerPhaseClockReport {
    fn complete(outer: Option<u128>, phases: [Option<u128>; 5]) -> Option<Self> {
        let outer = outer?;
        let [a, b, c, d, e] = phases;
        let (a, b, c, d, e) = (a?, b?, c?, d?, e?);
        let sum = [a, b, c, d, e].into_iter().try_fold(0u128, u128::checked_add)?;
        Some(Self {
            outer_check_inclusive: outer,
            args_domain_and_headers: a,
            module_records_prepare: b,
            module_check_aggregate: c,
            entry_check_aggregate: d,
            check_output_publication: e,
            other_exclusive: outer.checked_sub(sum)?,
        })
    }
}

impl CheckerPhaseDetail {
    pub(crate) fn slot(&mut self, phase: CheckerPhase) -> PhaseDurationSlot<'_> {
        let index = phase as usize;
        PhaseDurationSlot { wall_ns: &mut self.wall[index], cpu_ns: &mut self.cpu[index], traffic: None }
    }
}

#[cfg(feature = "native-lex")]
#[derive(deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct CheckerPhaseReport {
    format: String,
    source_bundle_sha256: String,
    image_sha256: String,
    proof_sha256: String,
    compiled_sha256: String,
    proof_identity: Option<String>,
    monotonic_wall_ns: CheckerPhaseClockReport,
    process_cpu_ns: CheckerPhaseClockReport,
}

#[cfg(feature = "native-lex")]
#[derive(deser::Serialize)]
#[cfg_attr(test, derive(deser::Deserialize))]
struct CheckerModulePhaseReport {
    format: String,
    checker: CheckerPhaseReport,
    module_visits: usize,
    module_checked: usize,
    module_cache_hits: usize,
    module_finalized: usize,
    probe_passes: usize,
    monotonic_wall_ns: ModulePhaseClockReport,
    process_cpu_ns: ModulePhaseClockReport,
}

#[cfg(all(test, feature = "native-lex"))]
pub(crate) fn assert_checker_module_phase_report(bytes: &[u8], hashes: [&str; 4], identity: Option<&str>) {
    let record: CheckerModulePhaseReport = deser_json::from_str(std::str::from_utf8(bytes).expect("UTF-8")).expect("typed module receipt");
    let canonical = deser_json::to_string(&record).expect("canonical module receipt") + "\n";
    assert_eq!(canonical.as_bytes(), bytes);
    assert_eq!(record.format, "xsh-native-checker-module-phases/1");
    let checker = deser_json::to_string(&record.checker).expect("embedded checker receipt") + "\n";
    assert_checker_phase_report(checker.as_bytes(), hashes, identity);
    assert!(record.module_checked > 0 && record.module_checked <= record.module_visits);
    assert_eq!(record.module_cache_hits, record.module_visits - record.module_checked);
    assert_eq!(record.module_finalized, record.module_checked);
    assert!(record.probe_passes >= record.module_checked);
    for (clock, outer) in [
        (record.monotonic_wall_ns, record.checker.monotonic_wall_ns.module_check_aggregate),
        (record.process_cpu_ns, record.checker.process_cpu_ns.module_check_aggregate),
    ] {
        assert_eq!(clock.module_check_inclusive, outer);
        assert_eq!([clock.module_record_setup, clock.module_solve_inclusive, clock.module_finalize, clock.module_orchestration_other]
            .into_iter().try_fold(0u128, u128::checked_add), Some(outer));
        assert_eq!([clock.probe_setup_aggregate, clock.probe_body_aggregate, clock.fixedpoint_other]
            .into_iter().try_fold(0u128, u128::checked_add), Some(clock.module_solve_inclusive));
    }
}

#[cfg(all(test, feature = "native-lex"))]
pub(crate) fn assert_checker_phase_report(bytes: &[u8], hashes: [&str; 4], identity: Option<&str>) {
    let record: CheckerPhaseReport = deser_json::from_str(std::str::from_utf8(bytes).expect("UTF-8")).expect("typed checker receipt");
    let canonical = deser_json::to_string(&record).expect("canonical checker receipt") + "\n";
    assert_eq!(canonical.as_bytes(), bytes);
    assert_eq!(record.format, "xsh-native-checker-phases/1");
    assert_eq!(record.source_bundle_sha256, hashes[0]);
    assert_eq!(record.image_sha256, hashes[1]);
    assert_eq!(record.proof_sha256, hashes[2]);
    assert_eq!(record.compiled_sha256, hashes[3]);
    assert_eq!(record.proof_identity.as_deref(), identity);
    for clock in [record.monotonic_wall_ns, record.process_cpu_ns] {
        let children = [clock.args_domain_and_headers, clock.module_records_prepare, clock.module_check_aggregate,
            clock.entry_check_aggregate, clock.check_output_publication, clock.other_exclusive];
        assert_eq!(children.into_iter().try_fold(0u128, u128::checked_add), Some(clock.outer_check_inclusive));
    }
}

impl RuntimePhaseTimes {
    /// Separate versioned diagnostic receipt; reject partial partitions.
    #[cfg(feature = "native-lex")]
    pub(crate) fn checker_phase_report(&self, source_bundle_sha256: String, image_sha256: String, proof_sha256: String, compiled_sha256: String, proof_identity: Option<String>) -> Result<Vec<u8>, String> {
        let detail = self.checker_detail.as_ref().ok_or("checker phase observation is unavailable")?;
        let report = CheckerPhaseReport {
            format: "xsh-native-checker-phases/1".into(),
            source_bundle_sha256,
            image_sha256,
            proof_sha256,
            compiled_sha256,
            proof_identity,
            monotonic_wall_ns: CheckerPhaseClockReport::complete(self.wall_time_ns.check_solve_fact_build_exclusive, detail.wall)
                .ok_or("checker wall phase observation is incomplete or inconsistent")?,
            process_cpu_ns: CheckerPhaseClockReport::complete(self.cpu_time_ns.check_solve_fact_build_exclusive, detail.cpu)
                .ok_or("checker CPU phase observation is incomplete or inconsistent")?,
        };
        let mut bytes = if let Some(module) = &detail.module_detail {
            if !module.complete_counts() {
                return Err("module checker observation is incomplete or has no checked module".into());
            }
            let module_report = CheckerModulePhaseReport {
                format: "xsh-native-checker-module-phases/1".into(),
                module_visits: module.visits,
                module_checked: module.checked,
                module_cache_hits: module.visits - module.checked,
                module_finalized: module.finalized,
                probe_passes: module.probes.passes,
                monotonic_wall_ns: ModulePhaseClockReport::complete(report.monotonic_wall_ns.module_check_aggregate, module.wall, module.probes.wall)
                    .ok_or("module wall phase observation is incomplete or inconsistent")?,
                process_cpu_ns: ModulePhaseClockReport::complete(report.process_cpu_ns.module_check_aggregate, module.cpu, module.probes.cpu)
                    .ok_or("module CPU phase observation is incomplete or inconsistent")?,
                checker: report,
            };
            deser_json::to_string(&module_report)
        } else {
            deser_json::to_string(&report)
        }.map_err(|error| error.to_string())?.into_bytes();
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn slot(&mut self, select: fn(&mut RuntimePhaseDurations) -> &mut Option<u128>) -> PhaseDurationSlot<'_> {
        PhaseDurationSlot {
            wall_ns: select(&mut self.wall_time_ns),
            cpu_ns: select(&mut self.cpu_time_ns),
            traffic: None,
        }
    }

    pub fn slot_with_traffic(
        &mut self,
        select: fn(&mut RuntimePhaseDurations) -> &mut Option<u128>,
        traffic: fn(&mut RuntimePhaseAllocation) -> &mut PhaseTraffic,
    ) -> PhaseDurationSlot<'_> {
        PhaseDurationSlot {
            wall_ns: select(&mut self.wall_time_ns),
            cpu_ns: select(&mut self.cpu_time_ns),
            traffic: Some(traffic(&mut self.allocation)),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RuntimePhaseDurations {
    pub run_inclusive: u128,
    pub preparation_inclusive: u128,
    pub project_parse_load_exclusive: Option<u128>,
    pub check_solve_fact_build_exclusive: Option<u128>,
    pub declaration_publication_exclusive: Option<u128>,
    pub lower_verify_install_exclusive: Option<u128>,
    pub execution_finish_exclusive: Option<u128>,
    pub execution_exclusive: Option<u128>,
    pub diagnostic_finish_exclusive: Option<u128>,
}

impl RuntimePhaseDurations {
    fn finish_exclusive(&self) -> Option<u128> {
        self.execution_finish_exclusive.zip(self.execution_exclusive).map(|(outer, execution)| {
            outer.checked_sub(execution).expect("execution must fit inside execution and finish")
        })
    }

    fn unattributed(&self) -> Option<u128> {
        [
            Some(self.preparation_inclusive),
            self.execution_finish_exclusive,
            self.diagnostic_finish_exclusive,
        ].into_iter().flatten().try_fold(0u128, u128::checked_add)
            .and_then(|observed| self.run_inclusive.checked_sub(observed))
    }

    fn preparation_other_exclusive(&self) -> u128 {
        let observed = [
            self.project_parse_load_exclusive,
            self.check_solve_fact_build_exclusive,
            self.declaration_publication_exclusive,
            self.lower_verify_install_exclusive,
        ].into_iter().flatten().try_fold(0u128, u128::checked_add)
            .expect("exclusive preparation phase sum must fit in nanoseconds");
        self.preparation_inclusive.checked_sub(observed)
            .expect("exclusive preparation phases must fit inside preparation")
    }

    fn report<'a>(&self, clock: &'a str) -> PhaseReport<'a> {
        PhaseReport {
            clock,
            preparation_inclusive: self.preparation_inclusive,
            project_parse_load_exclusive: self.project_parse_load_exclusive,
            check_solve_fact_build_exclusive: self.check_solve_fact_build_exclusive,
            declaration_publication_exclusive: self.declaration_publication_exclusive,
            lower_verify_install_exclusive: self.lower_verify_install_exclusive,
            preparation_other_exclusive: self.preparation_other_exclusive(),
            execution_finish_exclusive: self.execution_finish_exclusive,
            execution_exclusive: self.execution_exclusive,
            finish_exclusive: self.finish_exclusive(),
            diagnostic_finish_exclusive: self.diagnostic_finish_exclusive,
            run_inclusive: self.run_inclusive,
            unattributed: self.unattributed(),
        }
    }
}

#[derive(deser::Serialize)]
struct PhaseReport<'a> {
    clock: &'a str,
    preparation_inclusive: u128,
    project_parse_load_exclusive: Option<u128>,
    check_solve_fact_build_exclusive: Option<u128>,
    declaration_publication_exclusive: Option<u128>,
    lower_verify_install_exclusive: Option<u128>,
    preparation_other_exclusive: u128,
    execution_finish_exclusive: Option<u128>,
    execution_exclusive: Option<u128>,
    finish_exclusive: Option<u128>,
    diagnostic_finish_exclusive: Option<u128>,
    run_inclusive: u128,
    unattributed: Option<u128>,
}

#[derive(deser::Serialize)]
struct TrafficReport {
    live_bytes: usize,
    peak_bytes: usize,
    alloc_count: usize,
    alloc_bytes: usize,
}

impl From<&AllocTraffic> for TrafficReport {
    fn from(traffic: &AllocTraffic) -> Self {
        Self { live_bytes: traffic.live_bytes, peak_bytes: traffic.peak_bytes,
            alloc_count: traffic.alloc_count, alloc_bytes: traffic.alloc_bytes }
    }
}

#[derive(deser::Serialize)]
struct AttributionReport<'a> {
    scope: &'a str,
    alloc_count: usize,
    alloc_bytes: usize,
}

#[derive(deser::Serialize)]
struct WorkerReport<'a> {
    stage_count: usize,
    alloc_count: usize,
    alloc_bytes: usize,
    peak_thread_bytes: usize,
    attributions: Vec<AttributionReport<'a>>,
}

impl<'a> From<&'a WorkerAllocationStats> for WorkerReport<'a> {
    fn from(workers: &'a WorkerAllocationStats) -> Self {
        Self {
            stage_count: workers.stage_count,
            alloc_count: workers.alloc_count,
            alloc_bytes: workers.alloc_bytes,
            peak_thread_bytes: workers.peak_thread_bytes,
            attributions: workers.attributions.iter().map(|attribution| AttributionReport {
                scope: attribution.scope,
                alloc_count: attribution.alloc_count,
                alloc_bytes: attribution.alloc_bytes,
            }).collect(),
        }
    }
}

#[derive(deser::Serialize)]
struct PhaseTrafficReport {
    alloc_count: usize,
    alloc_bytes: usize,
}

#[derive(deser::Serialize)]
struct PhaseAllocationReport {
    project_parse_load_exclusive: PhaseTrafficReport,
    check_solve_fact_build_exclusive: PhaseTrafficReport,
    declaration_publication_exclusive: PhaseTrafficReport,
    lower_verify_install_exclusive: PhaseTrafficReport,
    preparation_other_exclusive: PhaseTrafficReport,
}

impl PhaseAllocationReport {
    fn new(allocation: &RuntimePhaseAllocation, construction: &AllocTraffic) -> Self {
        let report = |traffic: PhaseTraffic| PhaseTrafficReport {
            alloc_count: traffic.alloc_count,
            alloc_bytes: traffic.alloc_bytes,
        };
        let observed_count = [
            allocation.project_parse_load_exclusive.alloc_count,
            allocation.check_solve_fact_build_exclusive.alloc_count,
            allocation.declaration_publication_exclusive.alloc_count,
            allocation.lower_verify_install_exclusive.alloc_count,
        ].into_iter().fold(0usize, usize::saturating_add);
        let observed_bytes = [
            allocation.project_parse_load_exclusive.alloc_bytes,
            allocation.check_solve_fact_build_exclusive.alloc_bytes,
            allocation.declaration_publication_exclusive.alloc_bytes,
            allocation.lower_verify_install_exclusive.alloc_bytes,
        ].into_iter().fold(0usize, usize::saturating_add);
        Self {
            project_parse_load_exclusive: report(allocation.project_parse_load_exclusive),
            check_solve_fact_build_exclusive: report(allocation.check_solve_fact_build_exclusive),
            declaration_publication_exclusive: report(allocation.declaration_publication_exclusive),
            lower_verify_install_exclusive: report(allocation.lower_verify_install_exclusive),
            preparation_other_exclusive: PhaseTrafficReport {
                alloc_count: construction.alloc_count.saturating_sub(observed_count),
                alloc_bytes: construction.alloc_bytes.saturating_sub(observed_bytes),
            },
        }
    }
}

#[derive(deser::Serialize)]
struct MeasurementReport<'a> {
    tracking_active: bool,
    status: u8,
    stdout_bytes: usize,
    stderr_bytes: usize,
    construction: TrafficReport,
    controller: TrafficReport,
    execution: TrafficReport,
    workers: WorkerReport<'a>,
    #[deser(skip_serializing_if = Option::is_none)]
    wall_time_ns: Option<PhaseReport<'a>>,
    #[deser(skip_serializing_if = Option::is_none)]
    cpu_time_ns: Option<PhaseReport<'a>>,
    #[deser(skip_serializing_if = Option::is_none)]
    allocation_by_phase: Option<PhaseAllocationReport>,
}

/// The script result plus allocation evidence collected around it.
#[derive(Clone, Debug)]
pub struct MeasuredScriptRun {
    pub output: ScriptOutput,
    pub allocation: RuntimeAllocationStats,
}

/// Run one ordinary script while splitting construction, controller, and
/// indexed-worker allocation traffic.
pub fn run_script(options: RunOptions) -> MeasuredScriptRun {
    measured_script(options).0
}

/// Run once and return allocation data plus the tooling phase JSON report.
/// Instrumented durations are not unobserved performance samples.
pub fn run_script_with_phase_report(options: RunOptions) -> (MeasuredScriptRun, String) {
    let (measured, phase_times) = measured_script(options);
    let report = measured.json_report(Some(&phase_times));
    (measured, report)
}

fn measured_script(options: RunOptions) -> (MeasuredScriptRun, RuntimePhaseTimes) {
    let (output, phases) = run_script_with_allocation_stats(options);
    let phase_times = phases.phase_times.clone();
    let measured = MeasuredScriptRun {
        output,
        allocation: RuntimeAllocationStats::from_phases(phases),
    };
    (measured, phase_times)
}

impl RuntimeAllocationStats {
    fn from_phases(phases: RuntimeAllocationPhases) -> Self {
        Self {
            tracking_active: mem_track::tracking_installed(),
            construction: phases.construction,
            controller: phases.controller,
            execution: mem_track::take_eval_traffic().unwrap_or_default(),
            workers: WorkerAllocationStats::from_totals(phases.worker_traffic),
        }
    }
}

impl MeasuredScriptRun {
    /// Serialize the measurement without mixing it into the script's stdout.
    pub fn to_json(&self) -> String {
        self.json_report(None)
    }

    fn json_report(&self, phase_times: Option<&RuntimePhaseTimes>) -> String {
        let report = MeasurementReport {
            tracking_active: self.allocation.tracking_active,
            status: self.output.status,
            stdout_bytes: self.output.stdout.len(),
            stderr_bytes: self.output.stderr.len(),
            construction: TrafficReport::from(&self.allocation.construction),
            controller: TrafficReport::from(&self.allocation.controller),
            execution: TrafficReport::from(&self.allocation.execution),
            workers: WorkerReport::from(&self.allocation.workers),
            wall_time_ns: phase_times.map(|times| times.wall_time_ns.report("monotonic_wall")),
            cpu_time_ns: phase_times.map(|times| times.cpu_time_ns.report("process_cpu")),
            allocation_by_phase: phase_times.map(|times| PhaseAllocationReport::new(&times.allocation, &self.allocation.construction)),
        };
        let mut output = deser_json::to_string(&report)
            .expect("allocation reports contain only strings, integers, and booleans");
        output.push('\n');
        output
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AllocTraffic, MeasuredScriptRun, RuntimeAllocationStats, ScriptOutput,
        WorkerAllocationScope, WorkerAllocationStats, WorkerTrafficTotals,
    };
    use crate::mem_track::{ScopedAllocTraffic, WorkerStageTraffic};

    #[test]
    fn profile_source_digest_binds_the_embedded_bundle_order_names_and_text() {
        let mut sources = crate::source::SourceMap::new();
        sources.add_file("a.xsh", "one");
        sources.add_file("b.xsh", "é\n");
        assert_eq!(super::profile_source_bundle_sha256(&sources), "4619924d400acc33fce2210a040d0dbd2fa3d74e76b1ad2a73730beee4caa0d2");
        let mut changed = crate::source::SourceMap::new();
        changed.add_file("a.xsh", "two");
        changed.add_file("b.xsh", "é\n");
        assert_ne!(super::profile_source_bundle_sha256(&sources), super::profile_source_bundle_sha256(&changed));
    }

    #[test]
    fn module_checker_nested_partition_requires_complete_counts_and_sums() {
        let phases = [Some(2), Some(10), Some(3)];
        let probes = [Some(1), Some(6)];
        let row = super::ModulePhaseClockReport::complete(20, phases, probes).unwrap();
        assert_eq!(row.module_orchestration_other, 5);
        assert_eq!(row.fixedpoint_other, 3);
        assert!(super::ModulePhaseClockReport::complete(14, phases, probes).is_none());
        assert!(super::ModulePhaseClockReport::complete(20, phases, [Some(6), Some(6)]).is_none());
        assert!(super::ModulePhaseClockReport::complete(20, phases, [None, Some(6)]).is_none());
        assert!(super::ModulePhaseClockReport::complete(20, [None, Some(10), Some(3)], probes).is_none());
        assert!(super::ModulePhaseClockReport::complete(u128::MAX, [Some(u128::MAX), Some(1), Some(0)], probes).is_none());
        let mut detail = super::ModulePhaseDetail::default();
        assert!(!detail.complete_counts());
        detail.visits = 3;
        detail.checked = 2;
        detail.finalized = 1;
        detail.probes.passes = 3;
        assert!(!detail.complete_counts());
        detail.finalized = 2;
        assert!(detail.complete_counts());
        detail.probes.passes = 1;
        assert!(!detail.complete_counts());
        detail.probes.passes = 3;
        detail.checked = 4;
        assert!(!detail.complete_counts());
    }

    #[test]
    fn checker_nested_phases_require_complete_nonoverlapping_clock_intervals() {
        let complete = [Some(1), Some(2), Some(3), Some(4), Some(5)];
        let report = super::CheckerPhaseClockReport::complete(Some(20), complete).unwrap();
        assert_eq!(report.outer_check_inclusive, 20);
        assert_eq!(report.other_exclusive, 5);
        assert!(super::CheckerPhaseClockReport::complete(None, complete).is_none());
        assert!(super::CheckerPhaseClockReport::complete(Some(14), complete).is_none());
        assert!(super::CheckerPhaseClockReport::complete(Some(20), [None, Some(2), Some(3), Some(4), Some(5)]).is_none());
        assert!(super::CheckerPhaseClockReport::complete(Some(u128::MAX), [Some(u128::MAX), Some(1), Some(0), Some(0), Some(0)]).is_none());
        let mut detail = super::CheckerPhaseDetail::default();
        assert_eq!(detail.wall, [None; 5]);
        let slot = detail.slot(super::CheckerPhase::EntryCheck);
        *slot.wall_ns = Some(7);
        *slot.cpu_ns = Some(11);
        assert_eq!(detail.wall, [None, None, None, Some(7), None]);
        assert_eq!(detail.cpu, [None, None, None, Some(11), None]);
    }

    #[test]
    fn phase_wall_times_reconcile_exclusive_work_without_counting_execution_twice() {
        let times = super::RuntimePhaseDurations {
            run_inclusive: 620,
            preparation_inclusive: 100,
            project_parse_load_exclusive: Some(10),
            check_solve_fact_build_exclusive: Some(20),
            declaration_publication_exclusive: Some(30),
            lower_verify_install_exclusive: Some(25),
            execution_finish_exclusive: Some(500),
            execution_exclusive: Some(470),
            diagnostic_finish_exclusive: None,
        };
        assert_eq!(times.preparation_other_exclusive(), 15);
        assert_eq!(times.finish_exclusive(), Some(30));
        assert_eq!(times.unattributed(), Some(20));
        let json = deser_json::to_string(&times.report("monotonic_wall")).expect("phase JSON");
        assert!(json.contains("\"execution_finish_exclusive\":500"));
        assert!(json.contains("\"execution_exclusive\":470"));
        assert!(json.contains("\"finish_exclusive\":30"));
        assert!(json.contains("\"run_inclusive\":620"));
        assert!(json.contains("\"unattributed\":20"));
        assert!(json.contains("\"diagnostic_finish_exclusive\":null"));
        let interrupted = super::RuntimePhaseDurations {
            run_inclusive: 50,
            preparation_inclusive: 45,
            project_parse_load_exclusive: Some(10),
            check_solve_fact_build_exclusive: Some(20),
            diagnostic_finish_exclusive: Some(5),
            ..super::RuntimePhaseDurations::default()
        };
        assert_eq!(interrupted.preparation_other_exclusive(), 15);
        assert!(deser_json::to_string(&interrupted.report("monotonic_wall")).expect("phase JSON").contains("\"declaration_publication_exclusive\":null"));
    }

    #[test]
    fn phase_wall_times_leave_unattributed_unknown_when_top_level_phases_exceed_the_run() {
        let times = super::RuntimePhaseDurations {
            run_inclusive: 10,
            preparation_inclusive: 8,
            execution_finish_exclusive: Some(5),
            ..super::RuntimePhaseDurations::default()
        };
        assert_eq!(times.unattributed(), None);
        let json = deser_json::to_string(&times.report("monotonic_wall")).expect("phase JSON");
        assert!(json.contains("\"unattributed\":null"));
    }

    #[test]
    #[should_panic(expected = "exclusive preparation phases must fit inside preparation")]
    fn phase_wall_times_reject_overlapping_or_out_of_parent_measurements() {
        let times = super::RuntimePhaseDurations {
            preparation_inclusive: 10,
            project_parse_load_exclusive: Some(11),
            ..super::RuntimePhaseDurations::default()
        };
        times.preparation_other_exclusive();
    }

    #[test]
    fn worker_stats_sum_thread_local_traffic() {
        let mut totals = WorkerTrafficTotals::default();
        for sample in [
            WorkerStageTraffic {
                traffic: AllocTraffic {
                    alloc_count: 2,
                    alloc_bytes: 16,
                    peak_bytes: 8,
                    ..AllocTraffic::default()
                },
                scopes: [
                    ScopedAllocTraffic {
                        alloc_count: 1,
                        alloc_bytes: 8,
                    },
                    ScopedAllocTraffic::default(),
                    ScopedAllocTraffic::default(),
                    ScopedAllocTraffic::default(),
                ],
            },
            WorkerStageTraffic {
                traffic: AllocTraffic {
                    alloc_count: 3,
                    alloc_bytes: 32,
                    peak_bytes: 24,
                    ..AllocTraffic::default()
                },
                scopes: [
                    ScopedAllocTraffic::default(),
                    ScopedAllocTraffic::default(),
                    ScopedAllocTraffic {
                        alloc_count: 3,
                        alloc_bytes: 32,
                    },
                    ScopedAllocTraffic::default(),
                ],
            },
        ] {
            totals.record(sample);
        }
        let workers = WorkerAllocationStats::from_totals(totals);

        assert_eq!(workers.stage_count, 2);
        assert_eq!(workers.alloc_count, 5);
        assert_eq!(workers.alloc_bytes, 48);
        assert_eq!(workers.peak_thread_bytes, 32);
        assert_eq!(workers.attributions.len(), WorkerAllocationScope::ALL.len());
        assert_eq!(workers.attributions[0].scope, "worker_setup");
        assert_eq!(workers.attributions[0].alloc_bytes, 8);
        assert_eq!(workers.attributions[1].scope, "par_map_results");
        assert_eq!(workers.attributions[1].alloc_count, 0);
        assert_eq!(workers.attributions[1].alloc_bytes, 0);
        assert_eq!(workers.attributions[2].scope, "par_map_item");
        assert_eq!(workers.attributions[2].alloc_bytes, 32);
        assert_eq!(workers.attributions[3].scope, "fused_reduce_item");
        assert_eq!(workers.attributions[3].alloc_count, 0);
        assert_eq!(workers.attributions[3].alloc_bytes, 0);
    }

    #[test]
    fn phase_report_runs_once_and_preserves_allocation_json_fields() {


        let root = tempfile::tempdir().expect("create phase report fixture");
        let script = root.path().join("once.xsh");
        let counter = root.path().join("counter");
        std::fs::write(&counter, "0").expect("initialize execution counter");
        std::fs::write(&script, r#"let counter = fp"{args[0]}"
let count = counter.read_text()?.parse_int()?
counter.write(f"{count + 1}")?
print "once"
"#).expect("write phase report fixture");
        let (measured, report) = super::run_script_with_phase_report(crate::execution::script::RunOptions {
            script: script.display().to_string(),
            args: vec![counter.into_os_string()],
            coverage_trace_dir: None,
        });
        assert_eq!(measured.output.status, 0, "{:?}", measured.output.stderr);
        assert_eq!(measured.output.stdout, b"once\n");
        assert!(measured.output.stderr.is_empty());
        assert_eq!(std::fs::read_to_string(root.path().join("counter")).expect("read execution counter"), "1");
        let allocation = xsh::host::json::parse(&measured.to_json()).expect("allocation JSON");
        let mut report = xsh::host::json::parse(&report).expect("phase JSON");
        let report_fields = report.as_map_mut().expect("phase report must be an object");
        let phases = report_fields.remove("wall_time_ns").expect("phase report adds wall times");
        let cpu = report_fields.remove("cpu_time_ns").expect("phase report adds CPU times");
        let phase_allocation = report_fields.remove("allocation_by_phase").expect("phase report adds allocation by phase");
        assert_eq!(xsh::host::json::encode(&report).expect("host JSON document must be encodable"), xsh::host::json::encode(&allocation).expect("host JSON document must be encodable"));
        assert!(allocation.get("wall_time_ns").is_none());
        assert!(allocation.get("cpu_time_ns").is_none());
        for name in ["project_parse_load_exclusive", "check_solve_fact_build_exclusive", "declaration_publication_exclusive", "lower_verify_install_exclusive", "preparation_other_exclusive"] {
            assert!(phase_allocation.get(name).and_then(|value| value.get("alloc_count")).and_then(|value| value.as_u64()).is_some(), "{name}");
        }
        let construction = measured.allocation.construction.clone();
        let observed: usize = ["project_parse_load_exclusive", "check_solve_fact_build_exclusive", "declaration_publication_exclusive", "lower_verify_install_exclusive"]
            .into_iter()
            .map(|name| phase_allocation.get(name).and_then(|value| value.get("alloc_count")).and_then(|value| value.as_u64()).expect("phase count") as usize)
            .sum();
        let other = phase_allocation.get("preparation_other_exclusive").and_then(|value| value.get("alloc_count")).and_then(|value| value.as_u64()).expect("other count") as usize;
        assert_eq!(observed + other, construction.alloc_count);
        assert!(phases.get("preparation_inclusive").and_then(|value| value.as_u64()).is_some());
        assert!(phases.get("execution_finish_exclusive").and_then(|value| value.as_u64()).is_some());
        assert!(phases.get("diagnostic_finish_exclusive").is_some_and(|value| value.is_null()));
        assert!(cpu.get("clock").and_then(|value| value.as_str()) == Some("process_cpu"));
        for key in ["preparation_inclusive", "project_parse_load_exclusive", "check_solve_fact_build_exclusive", "declaration_publication_exclusive", "lower_verify_install_exclusive", "preparation_other_exclusive", "execution_finish_exclusive"] {
            assert!(cpu.get(key).and_then(|value| value.as_u64()).is_some(), "{key}");
        }
        assert!(cpu.get("diagnostic_finish_exclusive").is_some_and(|value| value.is_null()));
    }

    #[test]
    fn phase_json_preserves_the_full_nanosecond_domain() {
        let times = super::RuntimePhaseDurations {
            preparation_inclusive: u128::MAX,
            execution_finish_exclusive: Some(u128::MAX),
            ..super::RuntimePhaseDurations::default()
        };
        let json = deser_json::to_string(&times.report("process_cpu")).expect("phase JSON");
        let value = crate::host::json::parse(&json).expect("phase document");
        for name in ["preparation_inclusive", "preparation_other_exclusive", "execution_finish_exclusive"] {
            assert_eq!(value.get(name).and_then(|value| value.as_u128()), Some(u128::MAX));
        }
        assert!(value.get("diagnostic_finish_exclusive").is_some_and(|value| value.is_null()));
    }

    #[test]
    fn allocation_literal_and_json_remain_compatible() {
        let measured = MeasuredScriptRun {
            output: ScriptOutput {
                status: 0,
                stdout: b"ok\n".to_vec(),
                stderr: Vec::new(),
            },
            allocation: RuntimeAllocationStats {
                tracking_active: true,
                workers: WorkerAllocationStats {
                    stage_count: 2,
                    ..WorkerAllocationStats::default()
                },
                ..RuntimeAllocationStats::default()
            },
        };

        assert_eq!(
            measured.to_json(),
            "{\"tracking_active\":true,\"status\":0,\"stdout_bytes\":3,\"stderr_bytes\":0,\"construction\":{\"live_bytes\":0,\"peak_bytes\":0,\"alloc_count\":0,\"alloc_bytes\":0},\"controller\":{\"live_bytes\":0,\"peak_bytes\":0,\"alloc_count\":0,\"alloc_bytes\":0},\"execution\":{\"live_bytes\":0,\"peak_bytes\":0,\"alloc_count\":0,\"alloc_bytes\":0},\"workers\":{\"stage_count\":2,\"alloc_count\":0,\"alloc_bytes\":0,\"peak_thread_bytes\":0,\"attributions\":[]}}\n"
        );
    }
}
