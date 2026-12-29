//! Optional allocation traffic tracking for frontend/IR diagnostics.
//!
//! Counters only move in a binary whose global allocator is
//! [`CountingAllocator`], and only after that binary calls
//! [`enable_tracking`]. Library callers still run and report zero peak/traffic
//! when tracking is inactive.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static TRACKING_INSTALLED: AtomicBool = AtomicBool::new(false);
static WORKER_COLLECTION: OnceLock<Mutex<WorkerCollection>> = OnceLock::new();

const WORKER_ALLOCATION_SCOPE_COUNT: usize = 4;

/// A named segment within an explicitly instrumented indexed worker.
#[repr(usize)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkerAllocationScope {
    Setup,
    ParMapResults,
    ParMapItem,
    FusedReduceItem,
}

impl WorkerAllocationScope {
    pub const ALL: [Self; WORKER_ALLOCATION_SCOPE_COUNT] = [
        Self::Setup,
        Self::ParMapResults,
        Self::ParMapItem,
        Self::FusedReduceItem,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Setup => "worker_setup",
            Self::ParMapResults => "par_map_results",
            Self::ParMapItem => "par_map_item",
            Self::FusedReduceItem => "fused_reduce_item",
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// Allocation traffic whose ownership cannot be inferred from deallocation.
///
/// Worker values may cross thread boundaries, so scoped counters deliberately
/// record allocation events and bytes only; the enclosing worker stage owns the
/// thread-local live and peak accounting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScopedAllocTraffic {
    pub alloc_count: usize,
    pub alloc_bytes: usize,
}

impl ScopedAllocTraffic {
    const ZERO: Self = Self {
        alloc_count: 0,
        alloc_bytes: 0,
    };

    fn record(&mut self, size: usize) {
        self.alloc_count = self.alloc_count.saturating_add(1);
        self.alloc_bytes = self.alloc_bytes.saturating_add(size);
    }
}

/// This thread's allocation counters, one thread-local cell so the allocation fast path pays
/// one access instead of one per counter.
#[derive(Clone, Copy)]
struct ThreadTraffic {
    enabled: bool,
    live_bytes: usize,
    peak_bytes: usize,
    alloc_count: usize,
    alloc_bytes: usize,
    scope: Option<WorkerAllocationScope>,
    scopes: [ScopedAllocTraffic; WORKER_ALLOCATION_SCOPE_COUNT],
}

impl ThreadTraffic {
    const NEW: Self = Self {
        enabled: false,
        live_bytes: 0,
        peak_bytes: 0,
        alloc_count: 0,
        alloc_bytes: 0,
        scope: None,
        scopes: [ScopedAllocTraffic::ZERO; WORKER_ALLOCATION_SCOPE_COUNT],
    };

    fn record_alloc(&mut self, size: usize) {
        self.alloc_count = self.alloc_count.saturating_add(1);
        self.alloc_bytes = self.alloc_bytes.saturating_add(size);
        if let Some(scope) = self.scope {
            self.scopes[scope.index()].record(size);
        }
        let next = self.live_bytes.saturating_add(size);
        self.live_bytes = next;
        if next > self.peak_bytes {
            self.peak_bytes = next;
        }
    }

    fn record_dealloc(&mut self, size: usize) {
        self.live_bytes = self.live_bytes.saturating_sub(size);
    }

    fn traffic(&self) -> AllocTraffic {
        AllocTraffic {
            live_bytes: self.live_bytes,
            peak_bytes: self.peak_bytes,
            alloc_count: self.alloc_count,
            alloc_bytes: self.alloc_bytes,
            tracking_active: tracking_installed(),
        }
    }
}

thread_local! {
    static TRAFFIC: Cell<ThreadTraffic> = const { Cell::new(ThreadTraffic::NEW) };
}

/// Global allocator that counts the requests it forwards to `A`.
///
/// The tooling binary installs it around its ordinary allocator, so the
/// counters cost one flag load per request until [`enable_tracking`] runs.
/// Counts and byte totals are the sizes callers request, which do not depend
/// on `A`.
pub struct CountingAllocator<A = System>(A);

impl<A> CountingAllocator<A> {
    pub const fn new(inner: A) -> Self {
        Self(inner)
    }
}

/// Turns the counters on for the rest of the process. Only a binary whose
/// global allocator is [`CountingAllocator`] may call this: reports state
/// `tracking_active` from this flag.
pub fn enable_tracking() {
    TRACKING_INSTALLED.store(true, Ordering::Relaxed);
}

unsafe impl<A: GlobalAlloc> GlobalAlloc for CountingAllocator<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { self.0.alloc(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { self.0.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { self.0.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            record_realloc(layout.size(), new_size);
        }
        new_ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record_dealloc(layout.size());
        unsafe { self.0.dealloc(ptr, layout) }
    }
}

fn record_alloc(size: usize) {
    // The native profiler counts allocations through its own thread state, without
    // mem_track's stage traffic, so this runs before the tracking flag gate.
    #[cfg(feature = "native-lex")]
    crate::runtime::eval::native_profile::record_alloc(size);
    // Ordinary script runs open a stage on the evaluation thread, so the
    // per-thread flag alone would count in every run of the tooling binary.
    if !tracking_installed() {
        return;
    }
    TRAFFIC.with(|cell| {
        let mut traffic = cell.get();
        if !traffic.enabled {
            return;
        }
        traffic.record_alloc(size);
        cell.set(traffic);
    });
}

fn record_dealloc(size: usize) {
    #[cfg(feature = "native-lex")]
    crate::runtime::eval::native_profile::record_dealloc(size);
    if !tracking_installed() {
        return;
    }
    TRAFFIC.with(|cell| {
        let mut traffic = cell.get();
        if !traffic.enabled {
            return;
        }
        traffic.record_dealloc(size);
        cell.set(traffic);
    });
}

fn record_realloc(old_size: usize, new_size: usize) {
    let delta = if new_size >= old_size { new_size - old_size } else { old_size - new_size };
    #[cfg(feature = "native-lex")]
    if new_size >= old_size {
        crate::runtime::eval::native_profile::record_alloc(delta);
    } else {
        crate::runtime::eval::native_profile::record_dealloc(delta);
    }
    if !tracking_installed() {
        return;
    }
    TRAFFIC.with(|cell| {
        let mut traffic = cell.get();
        if !traffic.enabled {
            return;
        }
        if new_size >= old_size {
            traffic.record_alloc(delta);
        } else {
            traffic.record_dealloc(delta);
        }
        cell.set(traffic);
    });
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AllocTraffic {
    pub live_bytes: usize,
    pub peak_bytes: usize,
    pub alloc_count: usize,
    pub alloc_bytes: usize,
    pub tracking_active: bool,
}

#[derive(Default)]
enum WorkerCollection {
    #[default]
    Inactive,
    Unretained,
    Samples(Vec<WorkerStageTraffic>),
    Aggregate(WorkerTrafficTotals),
}

impl WorkerCollection {
    fn record(&mut self, sample: WorkerStageTraffic) {
        match self {
            Self::Inactive | Self::Unretained => {}
            Self::Samples(stages) => stages.push(sample),
            Self::Aggregate(totals) => totals.record(sample),
        }
    }
}

/// Values reported by runtime-stats, folded as each worker stage finishes.
/// Keep no per-stage storage in this mode, even for unbounded stage counts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct WorkerTrafficTotals {
    pub stage_count: usize,
    pub alloc_count: usize,
    pub alloc_bytes: usize,
    pub peak_thread_bytes: usize,
    pub scopes: [ScopedAllocTraffic; WORKER_ALLOCATION_SCOPE_COUNT],
}

impl WorkerTrafficTotals {
    pub(crate) fn record(&mut self, sample: WorkerStageTraffic) {
        self.stage_count = self.stage_count.saturating_add(1);
        self.alloc_count = self.alloc_count.saturating_add(sample.traffic.alloc_count);
        self.alloc_bytes = self.alloc_bytes.saturating_add(sample.traffic.alloc_bytes);
        self.peak_thread_bytes = self.peak_thread_bytes.saturating_add(sample.traffic.peak_bytes);
        for (total, scope) in self.scopes.iter_mut().zip(sample.scopes) {
            total.alloc_count = total.alloc_count.saturating_add(scope.alloc_count);
            total.alloc_bytes = total.alloc_bytes.saturating_add(scope.alloc_bytes);
        }
    }
}

/// Allocation counters from one explicitly instrumented worker thread.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkerStageTraffic {
    pub traffic: AllocTraffic,
    pub scopes: [ScopedAllocTraffic; WORKER_ALLOCATION_SCOPE_COUNT],
}

/// A per-worker allocation scope used by `xsht runtime-stats`.
///
/// Nothing but the statistics commands calls [`enable_tracking`], so creating
/// this scope is a no-op in normal execution. The collected counters remain
/// thread-local: allocation ownership can cross worker boundaries, so callers
/// must treat worker peaks as allocation-pressure evidence rather than process
/// RSS or an exact concurrent-live total.
pub struct WorkerStage {
    active: bool,
}

/// Restores the preceding worker allocation scope when dropped.
pub struct WorkerAllocationScopeGuard {
    active: bool,
    previous: Option<WorkerAllocationScope>,
}

pub fn tracking_installed() -> bool {
    TRACKING_INSTALLED.load(Ordering::Relaxed)
}

/// Start collecting allocation traffic from explicitly instrumented runtime
/// workers. The caller must end the collection after joining every worker.
pub fn begin_worker_collection() {
    begin_collection(WorkerCollection::Samples(Vec::new()));
}

/// Finish a worker collection and return one thread-local traffic sample per
/// participating worker.
pub fn end_worker_collection() -> Vec<WorkerStageTraffic> {
    match end_collection() {
        WorkerCollection::Samples(stages) => stages,
        _ => Vec::new(),
    }
}

/// Enable thread-local worker tracking for a profiler without storing worker
/// samples. Do not nest this with another worker collection; the caller must
/// join its instrumented workers before returning.
pub fn with_unretained_worker_tracking<T>(run: impl FnOnce() -> T) -> T {
    struct EndCollection;
    impl Drop for EndCollection {
        fn drop(&mut self) {
            end_collection();
        }
    }

    begin_collection(WorkerCollection::Unretained);
    let _collection = EndCollection;
    run()
}

pub(crate) fn begin_worker_aggregate() {
    begin_collection(WorkerCollection::Aggregate(WorkerTrafficTotals::default()));
}

pub(crate) fn end_worker_aggregate() -> WorkerTrafficTotals {
    match end_collection() {
        WorkerCollection::Aggregate(totals) => totals,
        _ => WorkerTrafficTotals::default(),
    }
}

fn begin_collection(next: WorkerCollection) {
    if tracking_installed() {
        *worker_collection()
            .lock()
            .expect("worker allocation lock poisoned") = next;
    }
}

fn end_collection() -> WorkerCollection {
    if !tracking_installed() {
        return WorkerCollection::Inactive;
    }
    std::mem::take(&mut *worker_collection()
        .lock()
        .expect("worker allocation lock poisoned"))
}

/// Begin tracking one explicitly instrumented worker.
pub fn begin_worker_stage() -> WorkerStage {
    if !tracking_installed() {
        return WorkerStage { active: false };
    }
    let active = !matches!(
        *worker_collection()
            .lock()
            .expect("worker allocation lock poisoned"),
        WorkerCollection::Inactive
    );
    if active {
        TRAFFIC.with(|cell| {
            let mut traffic = cell.get();
            traffic.live_bytes = 0;
            traffic.enabled = true;
            traffic.peak_bytes = 0;
            traffic.alloc_count = 0;
            traffic.alloc_bytes = 0;
            traffic.scope = None;
            traffic.scopes = [ScopedAllocTraffic::ZERO; WORKER_ALLOCATION_SCOPE_COUNT];
            cell.set(traffic);
        });
    }
    WorkerStage { active }
}

impl Drop for WorkerStage {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let traffic = TRAFFIC.with(|cell| {
            let mut current = cell.get();
            let sample = WorkerStageTraffic { traffic: current.traffic(), scopes: current.scopes };
            current.enabled = false;
            current.scope = None;
            cell.set(current);
            sample
        });
        let mut collection = worker_collection()
            .lock()
            .expect("worker allocation lock poisoned");
        collection.record(traffic);
    }
}

impl WorkerStage {
    /// Attribute allocations made while this guard is alive to one execution
    /// segment. Disabled product allocators return an inert guard.
    #[inline]
    pub fn scope(&self, scope: WorkerAllocationScope) -> WorkerAllocationScopeGuard {
        if !self.active {
            return WorkerAllocationScopeGuard {
                active: false,
                previous: None,
            };
        }
        let previous = TRAFFIC.with(|cell| {
            let mut current = cell.get();
            let previous = current.scope.replace(scope);
            cell.set(current);
            previous
        });
        WorkerAllocationScopeGuard {
            active: true,
            previous,
        }
    }
}

impl Drop for WorkerAllocationScopeGuard {
    fn drop(&mut self) {
        if self.active {
            TRAFFIC.with(|cell| {
                let mut current = cell.get();
                current.scope = self.previous;
                cell.set(current);
            });
        }
    }
}

fn worker_collection() -> &'static Mutex<WorkerCollection> {
    WORKER_COLLECTION.get_or_init(|| Mutex::new(WorkerCollection::default()))
}

static EVAL_TRAFFIC: OnceLock<Mutex<Option<AllocTraffic>>> = OnceLock::new();

fn eval_traffic() -> &'static Mutex<Option<AllocTraffic>> {
    EVAL_TRAFFIC.get_or_init(|| Mutex::new(None))
}

/// Records the allocation traffic of the thread a script's execution ran on.
///
/// The engine runs a script on its own thread, so the counters the caller
/// reads describe construction only; the evaluation wrapper hands that
/// thread's traffic here so the diagnostics report can attribute execution.
/// Inert unless the process called [`enable_tracking`].
pub fn record_eval_traffic(traffic: AllocTraffic) {
    if let Ok(mut slot) = eval_traffic().lock() {
        *slot = Some(traffic);
    }
}

/// Takes the recorded execution traffic, if a run recorded any.
pub fn take_eval_traffic() -> Option<AllocTraffic> {
    eval_traffic().lock().ok().and_then(|mut slot| slot.take())
}

pub fn begin_stage() {
    TRAFFIC.with(|cell| {
        let mut traffic = cell.get();
        traffic.enabled = true;
        traffic.peak_bytes = traffic.live_bytes;
        traffic.alloc_count = 0;
        traffic.alloc_bytes = 0;
        cell.set(traffic);
    });
}

pub fn end_stage() -> AllocTraffic {
    let traffic = TRAFFIC.with(|cell| {
        let mut current = cell.get();
        let traffic = current.traffic();
        current.enabled = false;
        cell.set(current);
        traffic
    });
    traffic
}

pub fn snapshot() -> AllocTraffic {
    TRAFFIC.with(|cell| cell.get().traffic())
}

#[cfg(test)]
mod tests {
    use super::{
        AllocTraffic, ScopedAllocTraffic, WorkerAllocationScope, WorkerCollection,
        WorkerStageTraffic, WorkerTrafficTotals,
    };

    #[test]
    fn worker_aggregate_saturates_without_retaining_samples() {
        let sample = WorkerStageTraffic {
            traffic: AllocTraffic {
                alloc_count: 2,
                alloc_bytes: 3,
                peak_bytes: 4,
                ..AllocTraffic::default()
            },
            scopes: [ScopedAllocTraffic { alloc_count: 1, alloc_bytes: 2 }; 4],
        };
        let mut collection = WorkerCollection::Aggregate(WorkerTrafficTotals {
            stage_count: usize::MAX - 1,
            alloc_count: usize::MAX - 1,
            alloc_bytes: usize::MAX - 2,
            peak_thread_bytes: usize::MAX - 3,
            scopes: [ScopedAllocTraffic { alloc_count: usize::MAX - 1, alloc_bytes: usize::MAX - 1 }; 4],
        });
        collection.record(sample);
        collection.record(sample);
        let WorkerCollection::Aggregate(total) = std::mem::take(&mut collection) else {
            panic!("worker samples were not aggregated");
        };
        assert_eq!(total.stage_count, usize::MAX);
        assert_eq!(total.alloc_count, usize::MAX);
        assert_eq!(total.alloc_bytes, usize::MAX);
        assert_eq!(total.peak_thread_bytes, usize::MAX);
        for scope in WorkerAllocationScope::ALL {
            assert_eq!(total.scopes[scope.index()], ScopedAllocTraffic {
                alloc_count: usize::MAX,
                alloc_bytes: usize::MAX,
            });
        }

        collection.record(sample);
        assert!(matches!(collection, WorkerCollection::Inactive));
        collection = WorkerCollection::Unretained;
        collection.record(sample);
        assert!(matches!(collection, WorkerCollection::Unretained));

        collection = WorkerCollection::Samples(Vec::new());
        collection.record(sample);
        collection.record(WorkerStageTraffic::default());
        let WorkerCollection::Samples(raw) = std::mem::take(&mut collection) else {
            panic!("raw worker sample collection changed");
        };
        assert_eq!(raw, [sample, WorkerStageTraffic::default()]);

        collection = WorkerCollection::Aggregate(WorkerTrafficTotals::default());
        for _ in 0..8192 {
            collection.record(sample);
        }
        let WorkerCollection::Aggregate(total) = collection else {
            panic!("worker samples were not aggregated");
        };
        assert_eq!(total.stage_count, 8192);
        assert_eq!(total.alloc_count, 16384);
        assert_eq!(total.alloc_bytes, 24576);
        assert_eq!(total.peak_thread_bytes, 32768);
    }
}
