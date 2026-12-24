use super::LoweredFunctionKey;
use super::indexed::full::scalar_calls::{ScalarCallObserver, ScalarCallSite, ScalarSite};
use crate::source::{SourceMap, Span};
use rustc_hash::FxHashMap;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SiteKind { Proc, Pure, Module, NativeOperation(xsh_registry::RuntimeOp), RegisteredMethod(xsh_registry::signature::RegisteredMethodId), NamedMethod(xsh_registry::signature::NamedMethodId), ModulePrepare, ModuleInit, PrepareParse, PrepareCheck, PrepareLower, Method, Core, ParMap, Print, Eprint }

impl SiteKind {
    pub fn phase_name(self) -> Option<&'static str> {
        match self { Self::PrepareParse => Some("parse"), Self::PrepareCheck => Some("check"), Self::PrepareLower => Some("lower"), _ => None }
    }

    pub(crate) fn named_method(name: &str) -> Self {
        crate::modules::api_spec().named_method_id(name).map_or(Self::Method, Self::NamedMethod)
    }

    /// Operation or preparation phase reported independently of source spelling.
    pub fn operation_name(self) -> Option<String> {
        match self {
            Self::NativeOperation(op) => {
                let api = crate::modules::signature::api_spec();
                if let Some(name) = api.op_trace_name(op) {
                    return Some(name.to_owned());
                }
                api.method_entries().find_map(|(receiver, methods)| {
                    let method = methods.iter().find(|m| m.overloads.iter().any(|sig| sig.sig.op == op))?;
                    Some(format!("{}.{}", xsh_registry::signature::receiver_name(receiver), method.name))
                })
            }
            Self::NamedMethod(id) => crate::modules::api_spec().named_method_name(id).map(str::to_owned),
            Self::RegisteredMethod(id) => crate::modules::api_spec().registered_method(id).map(|(_, name, _)| name.to_owned()),
            Self::ParMap => Some("par-map".to_owned()),
            Self::Print => Some("print".to_owned()),
            Self::Eprint => Some("eprint".to_owned()),
            _ => self.phase_name().map(str::to_owned),
        }
    }

    pub fn name(self) -> &'static str {
        match self { Self::Proc => "proc", Self::Pure => "pure", Self::Module | Self::NativeOperation(_) => "module", Self::ModulePrepare => "module-prepare", Self::ModuleInit => "module-init", Self::PrepareParse | Self::PrepareCheck | Self::PrepareLower => "prepare-phase", Self::Method | Self::RegisteredMethod(_) | Self::NamedMethod(_) => "method", Self::Core | Self::ParMap | Self::Print | Self::Eprint => "core" }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SiteKey {
    pub kind: SiteKind,
    pub definition: Option<Span>,
    pub call_site: Option<Span>,
    pub module: Option<std::sync::Arc<str>>,
    pub function_name: Option<crate::symbol::Name>,
}

#[derive(Clone, Debug)]
pub struct SiteStats {
    pub key: SiteKey,
    pub calls: u64,
    pub scalar_plan_calls: u64,
    pub inclusive_ns: u64,
    pub exclusive_ns: u64,
    pub blocked_ns: u64,
    pub alloc_count: u64,
    pub alloc_bytes: u64,
    /// Calls grouped by callee after collection finishes.
    pub children: FxHashMap<u32, u64>,
}

#[derive(Clone, Debug)]
pub struct OpaqueRegion {
    pub kind: &'static str,
    pub span: Option<Span>,
    pub wall_ns: u64,
    pub count: u64,
    pub overlapping: bool,
}

#[derive(Clone, Debug)]
pub struct StackPath { pub parent: Option<u32>, pub site: u32, pub calls: u64, pub exclusive_ns: u64, pub inclusive_ns: u64, pub worker: bool }

#[derive(Clone, Debug, Default)]
pub struct WorkerTiming { pub items: u64, pub start_delay_ns: u64, pub setup_ns: u64, pub busy_ns: u64, pub wall_ns: u64, pub worker_alloc_peak_bytes: u64 }

#[derive(Clone, Debug)]
pub struct StageTiming { pub span: Span, pub path: Option<u32>, pub executions: u64, pub items: u64, pub workers: u64, pub worker: Vec<WorkerTiming>, pub critical_ns: u64, pub parent_setup_ns: u64, pub parent_spawn_ns: u64, pub parent_wait_ns: u64, pub buffered_results: u64, pub buffered_bytes: u64, pub buffered_item_max_bytes: u64, pub input_bytes: u64 }

#[derive(Clone, Debug)]
struct Frame {
    site: u32,
    path: Option<u32>,
    start: Instant,
    child_ns: u64,
    blocked_ns: u64,
    child_blocked_ns: u64,
    alloc_count: usize,
    alloc_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CallRoute { Frame, ScalarPlan }

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct CallSiteKey {
    kind: SiteKind,
    function: LoweredFunctionKey,
    definition: Span,
    call: Span,
}

fn declared_function_name(sources: &SourceMap, function: LoweredFunctionKey, definition: Span) -> Option<crate::symbol::Name> {
    let text = sources.span_text(definition).unwrap_or("");
    let declared = text
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .take_while(|word| matches!(*word, "export" | "pure" | "proc" | "stream" | "optional"))
        .any(|word| matches!(word, "pure" | "proc" | "stream"));
    declared.then_some(match function {
        LoweredFunctionKey::Name(name) => name,
        LoweredFunctionKey::Qualified(name) => name.member,
    })
}

#[derive(Clone, Debug)]
struct ScalarCallEvent {
    site: Option<ScalarSite>,
    at: Instant,
    alloc_count: usize,
    alloc_bytes: usize,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) enum ScalarCoverageEvent {
    Bool(Span, Option<bool>),
    IfSelection { span: Span, branches: u8, selected: u8 },
    Statement(Span),
}

#[derive(Clone, Debug, Default)]
pub(in crate::runtime::eval) struct ScalarCallRecorder {
    events: Vec<ScalarCallEvent>,
    coverage: Vec<ScalarCoverageEvent>,
    record_coverage: bool,
    open: usize,
}

impl ScalarCallRecorder {
    fn record(&mut self, site: Option<ScalarSite>) {
        let alloc = crate::mem_track::snapshot();
        self.events.push(ScalarCallEvent { site, at: Instant::now(), alloc_count: alloc.alloc_count, alloc_bytes: alloc.alloc_bytes });
    }

    fn close_open(&mut self) {
        while self.open > 0 {
            self.exit();
        }
    }

    pub(in crate::runtime::eval) fn observe_call<T, E>(&mut self, site: ScalarCallSite, coverage: bool, evaluate: impl FnOnce(&mut Self) -> Result<Option<T>, E>) -> Result<Option<T>, E> {
        self.record_coverage = coverage;
        self.events.reserve(16);
        self.enter(ScalarSite::Call(site));
        let result = evaluate(self);
        if matches!(result, Ok(Some(_))) {
            self.exit();
        } else {
            self.events.clear();
            // An unsuccessful speculative plan hands the call to frames.
            // Neither its decisions nor its zero-count registrations survived.
            self.coverage.clear();
        }
        result
    }

    pub(in crate::runtime::eval) fn observe_body<T, E>(&mut self, evaluate: impl FnOnce(&mut Self) -> Result<T, E>) -> (Result<T, E>, usize) {
        self.events.reserve(16);
        let result = evaluate(self);
        let unwind = if result.is_err() { self.open } else { 0 };
        self.close_open();
        (result, unwind)
    }

    pub(in crate::runtime::eval) fn calls(&self) -> impl ExactSizeIterator<Item = (Option<ScalarSite>, Instant)> + '_ {
        self.events.iter().map(|event| (event.site, event.at))
    }

    pub(in crate::runtime::eval) fn coverage_events(&self) -> &[ScalarCoverageEvent] {
        &self.coverage
    }

    pub(in crate::runtime::eval) fn reset(&mut self) {
        self.events.clear();
        self.coverage.clear();
        self.record_coverage = false;
        self.open = 0;
    }
}

impl ScalarCallObserver for ScalarCallRecorder {
    const OBSERVING: bool = true;

    fn enter(&mut self, site: ScalarSite) {
        self.open += 1;
        self.record(Some(site));
    }

    fn exit(&mut self) {
        self.open -= 1;
        self.record(None);
    }

    fn recording_coverage(&self) -> bool { self.record_coverage }

    fn bool_coverage(&mut self, span: Span, value: Option<bool>) {
        if self.record_coverage { self.coverage.push(ScalarCoverageEvent::Bool(span, value)); }
    }

    fn if_coverage(&mut self, span: Span, branches: u8, selected: u8) {
        if self.record_coverage { self.coverage.push(ScalarCoverageEvent::IfSelection { span, branches, selected }); }
    }

    fn statement_coverage(&mut self, span: Span) {
        if self.record_coverage { self.coverage.push(ScalarCoverageEvent::Statement(span)); }
    }
}

#[derive(Clone, Copy)]
enum PathParent { Root, Recorded(u32), Omitted }

/// The caller of a queue callback, fixed before the loop consumes it.
#[derive(Clone, Copy)]
pub(in crate::runtime::eval) struct WorkListProfilePath(PathParent);

impl PathParent {
    fn from_frame(path: Option<u32>) -> Self {
        path.map_or(Self::Omitted, Self::Recorded)
    }
}

pub struct SiteStart {
    at: Instant,
    alloc_count: usize,
    alloc_bytes: usize,
}

impl SiteStart {
    pub fn now() -> Self {
        let alloc = crate::mem_track::snapshot();
        Self { at: Instant::now(), alloc_count: alloc.alloc_count, alloc_bytes: alloc.alloc_bytes }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProfileState {
    pub dropped: u64,
    /// Calls whose complete stack path exceeded the per-evaluator path limit.
    pub omitted_path_calls: u64,
    pub sites: Vec<SiteStats>,
    pub opaque: Vec<OpaqueRegion>,
    pub paths: Vec<StackPath>,
    pub stages: Vec<StageTiming>,
    site_index: FxHashMap<SiteKey, u32>,
    names: crate::symbol::SymbolOwner,
    path_index: FxHashMap<(Option<u32>, u32, bool), u32>,
    stack: Vec<Frame>,
    call_sites: FxHashMap<CallSiteKey, u32>,
}

impl ProfileState {
    const PATH_LIMIT: usize = 32_768;

    fn active_path(&self) -> PathParent {
        self.stack.last().map_or(PathParent::Root, |frame| PathParent::from_frame(frame.path))
    }

    fn record_path(&mut self, parent: PathParent, site: u32, worker: bool, calls: u64) -> Option<u32> {
        let parent = match parent {
            PathParent::Root => None,
            PathParent::Recorded(id) => Some(id),
            PathParent::Omitted => return self.omit_path(calls),
        };
        let key = (parent, site, worker);
        let id = if let Some(&id) = self.path_index.get(&key) { id } else {
            if self.paths.len() >= Self::PATH_LIMIT { return self.omit_path(calls); }
            let id = self.paths.len() as u32;
            self.paths.push(StackPath { parent, site, calls: 0, exclusive_ns: 0, inclusive_ns: 0, worker });
            self.path_index.insert(key, id);
            id
        };
        let path = &mut self.paths[id as usize];
        path.calls = path.calls.saturating_add(calls);
        Some(id)
    }

    fn omit_path(&mut self, calls: u64) -> Option<u32> {
        self.omitted_path_calls = self.omitted_path_calls.saturating_add(calls);
        self.dropped = self.dropped.saturating_add(calls);
        None
    }

    pub fn finish(&mut self) {
        self.dropped = self.dropped.saturating_add(self.stack.len() as u64);
        for site in &mut self.sites { site.children.clear(); }
        for path in &self.paths {
            if let Some(parent) = path.parent {
                let caller = self.paths[parent as usize].site;
                let count = self.sites[caller as usize].children.entry(path.site).or_default();
                *count = count.saturating_add(path.calls);
            }
        }
    }

    pub fn merge_worker(&mut self, worker: ProfileState, span: Span, wall_ns: u64) {
        self.merge_worker_paths(worker, self.active_path());
        self.opaque("parallel-workers", Some(span), wall_ns, true);
    }

    pub(in crate::runtime::eval) fn begin_work_list(&mut self, span: Span) -> WorkListProfilePath {
        let site = self.site_id(SiteKey { kind: SiteKind::ParMap, definition: None, call_site: Some(span), module: None, function_name: None });
        self.sites[site as usize].calls = self.sites[site as usize].calls.saturating_add(1);
        // A timing frame would charge the interleaved consumer to the stage.
        WorkListProfilePath(PathParent::from_frame(self.record_path(self.active_path(), site, false, 1)))
    }

    pub(in crate::runtime::eval) fn merge_work_list_item(&mut self, worker: ProfileState, path: WorkListProfilePath) {
        // An item is not the lifetime of its pooled worker.
        self.merge_worker_paths(worker, path.0);
    }

    fn merge_worker_paths(&mut self, worker: ProfileState, root: PathParent) {
        self.dropped = self.dropped.saturating_add(worker.dropped).saturating_add(worker.stack.len() as u64);
        self.omitted_path_calls = self.omitted_path_calls.saturating_add(worker.omitted_path_calls);
        let mut ids = Vec::with_capacity(worker.sites.len());
        for site in &worker.sites {
            let id = self.site_id(site.key.clone());
            ids.push(id);
            let target = &mut self.sites[id as usize];
            target.calls = target.calls.saturating_add(site.calls);
            target.scalar_plan_calls = target.scalar_plan_calls.saturating_add(site.scalar_plan_calls);
            target.inclusive_ns = target.inclusive_ns.saturating_add(site.inclusive_ns);
            target.exclusive_ns = target.exclusive_ns.saturating_add(site.exclusive_ns);
            target.blocked_ns = target.blocked_ns.saturating_add(site.blocked_ns);
            target.alloc_count = target.alloc_count.saturating_add(site.alloc_count);
            target.alloc_bytes = target.alloc_bytes.saturating_add(site.alloc_bytes);
        }
        let mut paths = Vec::with_capacity(worker.paths.len());
        for path in &worker.paths {
            let parent = path.parent.map_or(root, |id| PathParent::from_frame(paths[id as usize]));
            let id = self.record_path(parent, ids[path.site as usize], true, path.calls);
            if let Some(id) = id {
                let target = &mut self.paths[id as usize];
                target.exclusive_ns = target.exclusive_ns.saturating_add(path.exclusive_ns);
                target.inclusive_ns = target.inclusive_ns.saturating_add(path.inclusive_ns);
            }
            paths.push(id);
        }
        for mut stage in worker.stages {
            stage.path = stage.path.and_then(|id| paths[id as usize]);
            self.merge_stage(stage);
        }
        for region in worker.opaque {
            if let Some(existing) = self.opaque.iter_mut().find(|r| r.kind == region.kind && r.span == region.span && r.overlapping == region.overlapping) {
                existing.wall_ns = existing.wall_ns.saturating_add(region.wall_ns);
                existing.count = existing.count.saturating_add(region.count);
            } else { self.opaque.push(region); }
        }
    }

    pub fn stage(&mut self, mut stage: StageTiming) {
        stage.path = self.stack.last().and_then(|frame| frame.path);
        self.merge_stage(stage);
    }

    fn merge_stage(&mut self, stage: StageTiming) {
        if let Some(old) = self.stages.iter_mut().find(|old| old.span == stage.span) {
            old.executions += stage.executions;
            old.items += stage.items;
            old.workers += stage.workers;
            old.critical_ns = old.critical_ns.max(stage.critical_ns);
            old.parent_setup_ns += stage.parent_setup_ns;
            old.parent_spawn_ns += stage.parent_spawn_ns;
            old.parent_wait_ns += stage.parent_wait_ns;
            old.buffered_results += stage.buffered_results;
            old.buffered_bytes += stage.buffered_bytes;
            old.input_bytes += stage.input_bytes;
            old.buffered_item_max_bytes = old.buffered_item_max_bytes.max(stage.buffered_item_max_bytes);
            old.worker.resize_with(old.worker.len().max(stage.worker.len()), WorkerTiming::default);
            for (a, b) in old.worker.iter_mut().zip(stage.worker) {
                a.items += b.items; a.start_delay_ns += b.start_delay_ns; a.setup_ns += b.setup_ns; a.busy_ns += b.busy_ns; a.wall_ns += b.wall_ns; a.worker_alloc_peak_bytes = a.worker_alloc_peak_bytes.max(b.worker_alloc_peak_bytes);
            }
        } else { self.stages.push(stage); }
    }

    fn site_id(&mut self, key: SiteKey) -> u32 {
        if let Some(&id) = self.site_index.get(&key) { return id; }
        if let Some(name) = key.function_name && !name.is_preloaded() {
            self.names.intern(name.as_str().as_str());
        }
        let id = self.sites.len() as u32;
        self.sites.push(SiteStats { key: key.clone(), calls: 0, scalar_plan_calls: 0, inclusive_ns: 0, exclusive_ns: 0, blocked_ns: 0, alloc_count: 0, alloc_bytes: 0, children: FxHashMap::default() });
        self.site_index.insert(key, id);
        id
    }

    pub fn enter(&mut self, key: SiteKey) {
        self.enter_with_clock(key, Instant::now);
    }

    /// Records an already finished phase after its acceptance is known.
    /// Work performed between the end sample and the decision is not part of it.
    pub fn record_completed_between(&mut self, key: SiteKey, started: SiteStart, ended: SiteStart) {
        let site = self.site_id(key);
        self.push_frame(site, CallRoute::Frame, || (started.at, started.alloc_count, started.alloc_bytes));
        self.pop_frame(ended.at, ended.alloc_count, ended.alloc_bytes);
    }

    fn call_site_id(&mut self, kind: SiteKind, function: LoweredFunctionKey, definition: Span, call: Span, sources: &SourceMap) -> u32 {
        let key = CallSiteKey { kind, function, definition, call };
        if let Some(&site) = self.call_sites.get(&key) { return site; }
        let site = self.site_id(Self::call_site_key(key, sources));
        self.call_sites.insert(key, site);
        site
    }

    fn call_site_key(key: CallSiteKey, sources: &SourceMap) -> SiteKey {
        let function_name = declared_function_name(sources, key.function, key.definition);
        SiteKey { kind: key.kind, definition: Some(key.definition), call_site: Some(key.call), module: None, function_name }
    }

    pub(crate) fn enter_call(&mut self, kind: SiteKind, function: LoweredFunctionKey, definition: Span, call: Span, sources: &SourceMap, entry: CallRoute) {
        let site = self.call_site_id(kind, function, definition, call, sources);
        self.push_frame(site, entry, || {
            let alloc = crate::mem_track::snapshot();
            (Instant::now(), alloc.alloc_count, alloc.alloc_bytes)
        });
    }

    fn enter_with_clock(&mut self, key: SiteKey, clock: impl FnOnce() -> Instant) -> u32 {
        let site = self.site_id(key);
        self.push_frame(site, CallRoute::Frame, || {
            let alloc = crate::mem_track::snapshot();
            (clock(), alloc.alloc_count, alloc.alloc_bytes)
        });
        site
    }

    fn push_frame(&mut self, site: u32, entry: CallRoute, start: impl FnOnce() -> (Instant, usize, usize)) {
        let path = self.record_path(self.active_path(), site, false, 1);
        let stats = &mut self.sites[site as usize];
        stats.calls += 1;
        if entry == CallRoute::ScalarPlan { stats.scalar_plan_calls += 1; }
        let (start, alloc_count, alloc_bytes) = start();
        self.stack.push(Frame { site, path, start, child_ns: 0, blocked_ns: 0, child_blocked_ns: 0, alloc_count, alloc_bytes });
    }

    pub fn exit(&mut self) {
        self.exit_with_clock(Instant::now);
    }

    fn exit_with_clock(&mut self, clock: impl FnOnce() -> Instant) {
        if self.stack.is_empty() { return; }
        let end = clock();
        let alloc = crate::mem_track::snapshot();
        self.pop_frame(end, alloc.alloc_count, alloc.alloc_bytes);
    }

    fn pop_frame(&mut self, end: Instant, alloc_count: usize, alloc_bytes: usize) {
        let Some(frame) = self.stack.pop() else { return };
        let elapsed = end.saturating_duration_since(frame.start).as_nanos().try_into().unwrap_or(u64::MAX);
        let active = elapsed.saturating_sub(frame.child_ns).saturating_sub(frame.blocked_ns);
        let site = &mut self.sites[frame.site as usize];
        site.inclusive_ns = site.inclusive_ns.saturating_add(elapsed);
        site.exclusive_ns = site.exclusive_ns.saturating_add(active);
        site.blocked_ns = site.blocked_ns.saturating_add(frame.blocked_ns).saturating_add(frame.child_blocked_ns);
        site.alloc_count = site.alloc_count.saturating_add(alloc_count.saturating_sub(frame.alloc_count) as u64);
        site.alloc_bytes = site.alloc_bytes.saturating_add(alloc_bytes.saturating_sub(frame.alloc_bytes) as u64);
        if let Some(path) = frame.path {
            let path = &mut self.paths[path as usize];
            path.inclusive_ns = path.inclusive_ns.saturating_add(elapsed);
            path.exclusive_ns = path.exclusive_ns.saturating_add(active);
        }
        if let Some(parent) = self.stack.last_mut() {
            parent.child_ns = parent.child_ns.saturating_add(elapsed);
            parent.child_blocked_ns = parent.child_blocked_ns.saturating_add(frame.blocked_ns).saturating_add(frame.child_blocked_ns);
        }
    }

    pub(in crate::runtime::eval) fn replay_scalar_calls(&mut self, recorder: &ScalarCallRecorder, sources: &SourceMap) {
        for event in &recorder.events {
            match event.site {
                Some(ScalarSite::Call(site)) => {
                    let id = self.call_site_id(SiteKind::Pure, site.function, site.definition_span, site.call_span, sources);
                    self.push_frame(id, CallRoute::ScalarPlan, || (event.at, event.alloc_count, event.alloc_bytes));
                }
                Some(ScalarSite::Method(method)) => {
                    let id = self.site_id(SiteKey { kind: SiteKind::named_method(method.name), definition: None, call_site: Some(method.span), module: None, function_name: None });
                    self.push_frame(id, CallRoute::Frame, || (event.at, event.alloc_count, event.alloc_bytes));
                }
                None => self.pop_frame(event.at, event.alloc_count, event.alloc_bytes),
            }
        }
    }

    pub fn opaque(&mut self, kind: &'static str, span: Option<Span>, wall_ns: u64, overlapping: bool) {
        if !overlapping && let Some(frame) = self.stack.last_mut() { frame.blocked_ns = frame.blocked_ns.saturating_add(wall_ns); }
        if let Some(region) = self.opaque.iter_mut().find(|region| region.kind == kind && region.span == span && region.overlapping == overlapping) {
            region.wall_ns = region.wall_ns.saturating_add(wall_ns);
            region.count += 1;
        } else { self.opaque.push(OpaqueRegion { kind, span, wall_ns, count: 1, overlapping }); }
    }
}

pub fn nanos(start: Instant) -> u64 { start.elapsed().as_nanos().try_into().unwrap_or(u64::MAX) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;

    fn key(kind: SiteKind) -> SiteKey {
        SiteKey { kind, definition: None, call_site: None, module: None, function_name: None }
    }

    #[test]
    fn completed_phase_uses_its_end_sample_not_the_later_acceptance_time() {
        let now = Instant::now();
        let mut state = ProfileState::default();
        state.record_completed_between(
            key(SiteKind::PrepareLower),
            SiteStart { at: now, alloc_count: 11, alloc_bytes: 100 },
            SiteStart { at: now + std::time::Duration::from_nanos(17), alloc_count: 13, alloc_bytes: 124 },
        );
        let phase = &state.sites[0];
        assert_eq!((phase.calls, phase.inclusive_ns, phase.exclusive_ns), (1, 17, 17));
        assert_eq!((phase.alloc_count, phase.alloc_bytes), (2, 24));
    }

    #[test]
    fn sleep_attribution_counts_only_recorded_host_waits() {
        let start = Instant::now();
        let end = start + std::time::Duration::from_millis(200);
        let mut state = ProfileState::default();
        let caller = state.site_id(key(SiteKind::Proc));
        let operation = state.site_id(key(SiteKind::NativeOperation(xsh_registry::RuntimeOp::TimeSleep)));
        state.push_frame(caller, CallRoute::Frame, || (start, 0, 0));
        state.push_frame(operation, CallRoute::Frame, || (start, 0, 0));
        // The 35 ms between these observed windows is not reported blocked.
        state.opaque("sleep", None, 70_000_000, false);
        state.opaque("sleep", None, 95_000_000, false);
        state.pop_frame(end, 0, 0);
        state.pop_frame(end, 0, 0);
        let stats = &state.sites[operation as usize];
        assert_eq!((stats.inclusive_ns, stats.exclusive_ns, stats.blocked_ns), (200_000_000, 35_000_000, 165_000_000));
        let stats = &state.sites[caller as usize];
        assert_eq!((stats.inclusive_ns, stats.exclusive_ns, stats.blocked_ns), (200_000_000, 0, 165_000_000));
        let [region] = state.opaque.as_slice() else { panic!("expected one combined sleep region") };
        assert_eq!((region.kind, region.overlapping, region.count, region.wall_ns), ("sleep", false, 2, 165_000_000));
    }

    #[test]
    fn full_path_table_preserves_sites_and_never_reparents_omitted_calls() {
        let span = Span::at(SourceId::new(0), 0);
        let mut state = ProfileState::default();
        let mut worker = ProfileState::default();
        worker.enter(key(SiteKind::Pure));
        worker.exit();
        state.merge_worker(worker.clone(), span, 0);
        for _ in 1..ProfileState::PATH_LIMIT {
            state.enter(key(SiteKind::Proc));
        }
        state.enter(key(SiteKind::Pure));
        state.merge_worker(worker.clone(), span, 0);
        state.enter(key(SiteKind::Proc));
        for _ in 0..=ProfileState::PATH_LIMIT { state.exit(); }
        state.merge_worker(worker, span, 0);
        state.enter(key(SiteKind::Proc));
        state.exit();
        state.finish();

        assert_eq!(state.paths.len(), ProfileState::PATH_LIMIT);
        assert_eq!(state.omitted_path_calls, 3);
        assert_eq!(state.dropped, 3);
        assert_eq!(state.sites[0].calls, 4);
        assert_eq!(state.sites[1].calls, ProfileState::PATH_LIMIT as u64 + 1);
        assert_eq!(state.paths.iter().filter(|p| p.parent.is_none()).count(), 2);
        assert_eq!(state.paths[0].calls, 2);
        assert_eq!(state.paths[1].calls, 2);
    }

    fn timed(state: &mut ProfileState, kind: SiteKind, sleep: std::time::Duration) {
        state.enter(key(kind));
        std::thread::sleep(sleep);
        state.exit();
    }

    #[test]
    fn worker_paths_stay_separate_from_serial_paths_at_the_same_site() {
        let short = std::time::Duration::from_millis(1);
        let long = std::time::Duration::from_millis(40);
        let mut state = ProfileState::default();
        state.enter(key(SiteKind::Proc));
        timed(&mut state, SiteKind::Pure, short);
        let mut worker = ProfileState::default();
        timed(&mut worker, SiteKind::Pure, long);
        state.merge_worker(worker, crate::source::Span::at(SourceId::new(0), 0), long.as_nanos() as u64);
        state.exit();
        state.finish();
        assert_eq!(state.sites[0].children.get(&1), Some(&2));

        let parent = state.paths.iter().position(|path| path.parent.is_none()).expect("parent path") as u32;
        let children: Vec<_> = state.paths.iter().filter(|path| path.parent == Some(parent)).collect();
        assert_eq!(children.len(), 2, "{children:?}");
        let serial = children.iter().find(|path| !path.worker).expect("serial child path");
        let merged = children.iter().find(|path| path.worker).expect("worker child path");
        assert_eq!((serial.calls, merged.calls), (1, 1));
        assert!(serial.inclusive_ns < long.as_nanos() as u64, "serial path absorbed worker time: {serial:?}");
        assert!(merged.inclusive_ns >= long.as_nanos() as u64, "{merged:?}");
        let root = &state.paths[parent as usize];
        assert_eq!(root.inclusive_ns, root.exclusive_ns + serial.inclusive_ns);
    }
    fn profile_test_kind(id: usize) -> SiteKind {
        match id {
            0 => SiteKind::Proc,
            1 => SiteKind::Pure,
            2 => SiteKind::Method,
            3 => SiteKind::Core,
            _ => panic!("unknown profile site {id}"),
        }
    }

    fn profile_path_name(state: &ProfileState, mut path: usize) -> String {
        let mut elements = Vec::new();
        loop {
            let item = &state.paths[path];
            let site = &state.sites[item.site as usize].key;
            let id = match site.kind {
                SiteKind::Proc => 0,
                SiteKind::Pure => 1,
                SiteKind::Method => 2,
                SiteKind::Core => 3,
                _ => panic!("unexpected profile site"),
            };
            elements.push(format!("{id}{}", if item.worker { 'w' } else { 's' }));
            match item.parent {
                Some(parent) => path = parent as usize,
                None => break,
            }
        }
        elements.reverse();
        elements.join("/")
    }

    #[test]
    fn production_matches_lean_profile_transitions() {
        use std::collections::{BTreeMap, BTreeSet};
        let mut lines = crate::lean_corpus::lines("ProfileCases", "XSH_PROFILE_CASES");
        assert_eq!(lines.next().expect("missing header").expect("invalid header"), "profile-transitions-v1");
        let mut names = BTreeSet::new();
        let mut states = [ProfileState::default(), ProfileState::default()];
        let mut clocks = [0_u64, 0_u64];
        let origin = Instant::now();
        let mut current = String::new();
        let mut expected_paths = BTreeMap::new();
        let mut expected_totals = None;
        let mut expected_sites = BTreeMap::new();
        let mut events = 0_usize;
        for line in lines {
            let line = line.expect("invalid corpus input");
            let fields: Vec<_> = line.split(' ').collect();
            let number = |index: usize| -> u64 {
                fields.get(index).expect("missing argument").parse().expect("invalid argument")
            };
            match fields.as_slice() {
                ["scenario", name] => {
                    assert!(current.is_empty() && names.len() < 16 && names.insert((*name).to_owned()), "bad scenario {name}");
                    current = (*name).to_owned();
                    states = [ProfileState::default(), ProfileState::default()];
                    clocks = [0, 0];
                    events = 0;
                }
                ["enter", _, _] => {
                    let actor = number(1) as usize;
                    let now = origin.checked_add(std::time::Duration::from_nanos(clocks[actor])).expect("clock range");
                    states[actor].enter_with_clock(key(profile_test_kind(number(2) as usize)), || now);
                    events += 1;
                }
                ["tick", _, _] => {
                    let actor = number(1) as usize;
                    clocks[actor] = clocks[actor].checked_add(number(2)).expect("clock overflow");
                    events += 1;
                }
                ["blocked", _, _] => {
                    let actor = number(1) as usize;
                    let wall = number(2);
                    clocks[actor] = clocks[actor].checked_add(wall).expect("clock overflow");
                    states[actor].opaque("wait", None, wall, false);
                    events += 1;
                }
                ["overlap", _, _] => {
                    let actor = number(1) as usize;
                    states[actor].opaque("overlap", None, number(2), true);
                    events += 1;
                }
                ["exit", _] => {
                    let actor = number(1) as usize;
                    let now = origin.checked_add(std::time::Duration::from_nanos(clocks[actor])).expect("clock range");
                    states[actor].exit_with_clock(|| now);
                    events += 1;
                }
                ["merge", _] => {
                    let worker = std::mem::take(&mut states[1]);
                    states[0].merge_worker(worker, Span::at(SourceId::new(0), 0), number(1));
                    clocks[1] = 0;
                    events += 1;
                }
                ["finish", _] => { states[number(1) as usize].finish(); events += 1; }
                ["seed", _, _] => {
                    let actor = number(1) as usize;
                    let path = states[actor].stack.last().expect("seed requires an open frame").path.expect("seed requires a retained path") as usize;
                    states[actor].paths[path].inclusive_ns = number(2);
                    states[actor].paths[path].exclusive_ns = number(2);
                    events += 1;
                }
                ["expect", _, _, _, _] => {
                    assert!(expected_totals.replace((number(1), number(2) as usize, number(3) as usize, number(4) as usize)).is_none());
                }
                ["path", path, _, _, _] => {
                    assert!(expected_paths.insert((*path).to_owned(), (number(2), number(3), number(4))).is_none());
                }
                ["site", _, _, _, _, _] => {
                    assert!(expected_sites.insert(number(1), (number(2), number(3), number(4), number(5))).is_none());
                }
                ["end"] => {
                    assert!(!current.is_empty() && events > 0 && events <= 100, "bad scenario {current}");
                    let (dropped, open, paths, sites) = expected_totals.take().expect("missing totals");
                    assert_eq!((states[0].dropped, states[0].stack.len(), states[0].paths.len(), states[0].sites.len()),
                        (dropped, open, paths, sites), "{current}");
                    let actual: BTreeMap<_, _> = states[0].paths.iter().enumerate().map(|(index, path)|
                        (profile_path_name(&states[0], index), (path.calls, path.inclusive_ns, path.exclusive_ns))).collect();
                    assert_eq!(actual, expected_paths, "{current}");
                    let actual_sites: BTreeMap<_, _> = states[0].sites.iter().map(|site| {
                        let id = match site.key.kind {
                            SiteKind::Proc => 0,
                            SiteKind::Pure => 1,
                            SiteKind::Method => 2,
                            SiteKind::Core => 3,
                            _ => panic!("unexpected profile site"),
                        };
                        (id, (site.calls, site.inclusive_ns, site.exclusive_ns, site.blocked_ns))
                    }).collect();
                    assert_eq!(actual_sites, expected_sites, "{current}");
                    expected_paths.clear();
                    expected_sites.clear();
                    current.clear();
                }
                _ => panic!("malformed profile corpus row: {line}"),
            }
        }
        assert!(current.is_empty() && expected_totals.is_none() && expected_paths.is_empty() && expected_sites.is_empty());
        assert_eq!(names, ["nested-waits", "worker-reused", "unfinished-worker", "unfinished-parent",
            "saturated-time", "saturated-worker"].into_iter().map(str::to_owned).collect());
    }

}
