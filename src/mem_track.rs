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

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static LIVE_BYTES: Cell<usize> = const { Cell::new(0) };
    static PEAK_BYTES: Cell<usize> = const { Cell::new(0) };
    static ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
    static ALLOC_BYTES: Cell<usize> = const { Cell::new(0) };
    static WORKER_ALLOCATION_SCOPE: Cell<Option<WorkerAllocationScope>> = const { Cell::new(None) };
    static WORKER_SCOPE_TRAFFIC: Cell<[ScopedAllocTraffic; WORKER_ALLOCATION_SCOPE_COUNT]> = const {
        Cell::new([ScopedAllocTraffic::ZERO; WORKER_ALLOCATION_SCOPE_COUNT])
    };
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
    // Ordinary script runs open a stage on the evaluation thread, so the
    // per-thread flag alone would count in every run of the tooling binary.
    if !tracking_installed() {
        return;
    }
    ENABLED.with(|enabled| {
        if !enabled.get() {
            return;
        }
        ALLOC_COUNT.with(|count| count.set(count.get().saturating_add(1)));
        ALLOC_BYTES.with(|bytes| bytes.set(bytes.get().saturating_add(size)));
        record_worker_scope_alloc(size);
        LIVE_BYTES.with(|live| {
            let next = live.get().saturating_add(size);
            live.set(next);
            PEAK_BYTES.with(|peak| {
                if next > peak.get() {
                    peak.set(next);
                }
            });
        });
    });
}

fn record_dealloc(size: usize) {
    if !tracking_installed() {
        return;
    }
    ENABLED.with(|enabled| {
        if !enabled.get() {
            return;
        }
        LIVE_BYTES.with(|live| live.set(live.get().saturating_sub(size)));
    });
}

fn record_realloc(old_size: usize, new_size: usize) {
    if !tracking_installed() {
        return;
    }
    ENABLED.with(|enabled| {
        if !enabled.get() {
            return;
        }
        if new_size >= old_size {
            let delta = new_size - old_size;
            ALLOC_COUNT.with(|count| count.set(count.get().saturating_add(1)));
            ALLOC_BYTES.with(|bytes| bytes.set(bytes.get().saturating_add(delta)));
            record_worker_scope_alloc(delta);
            LIVE_BYTES.with(|live| {
                let next = live.get().saturating_add(delta);
                live.set(next);
                PEAK_BYTES.with(|peak| {
                    if next > peak.get() {
                        peak.set(next);
                    }
                });
            });
        } else {
            let delta = old_size - new_size;
            LIVE_BYTES.with(|live| live.set(live.get().saturating_sub(delta)));
        }
    });
}

fn record_worker_scope_alloc(size: usize) {
    WORKER_ALLOCATION_SCOPE.with(|scope| {
        let Some(scope) = scope.get() else {
            return;
        };
        WORKER_SCOPE_TRAFFIC.with(|traffic| {
            let mut counters = traffic.get();
            counters[scope.index()].record(size);
            traffic.set(counters);
        });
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
struct WorkerCollection {
    active: bool,
    stages: Vec<WorkerStageTraffic>,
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
    if !tracking_installed() {
        return;
    }
    let mut collection = worker_collection()
        .lock()
        .expect("worker allocation lock poisoned");
    collection.active = true;
    collection.stages.clear();
}

/// Finish a worker collection and return one thread-local traffic sample per
/// participating worker.
pub fn end_worker_collection() -> Vec<WorkerStageTraffic> {
    if !tracking_installed() {
        return Vec::new();
    }
    let mut collection = worker_collection()
        .lock()
        .expect("worker allocation lock poisoned");
    collection.active = false;
    std::mem::take(&mut collection.stages)
}

/// Begin tracking one explicitly instrumented worker.
pub fn begin_worker_stage() -> WorkerStage {
    if !tracking_installed() {
        return WorkerStage { active: false };
    }
    let active = worker_collection()
        .lock()
        .expect("worker allocation lock poisoned")
        .active;
    if active {
        begin_stage();
        WORKER_ALLOCATION_SCOPE.with(|scope| scope.set(None));
        WORKER_SCOPE_TRAFFIC
            .with(|traffic| traffic.set([ScopedAllocTraffic::ZERO; WORKER_ALLOCATION_SCOPE_COUNT]));
    }
    WorkerStage { active }
}

impl Drop for WorkerStage {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let traffic = WorkerStageTraffic {
            traffic: end_stage(),
            scopes: WORKER_SCOPE_TRAFFIC.with(Cell::get),
        };
        WORKER_ALLOCATION_SCOPE.with(|scope| scope.set(None));
        let mut collection = worker_collection()
            .lock()
            .expect("worker allocation lock poisoned");
        if collection.active {
            collection.stages.push(traffic);
        }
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
        let previous = WORKER_ALLOCATION_SCOPE.with(|current| current.replace(Some(scope)));
        WorkerAllocationScopeGuard {
            active: true,
            previous,
        }
    }
}

impl Drop for WorkerAllocationScopeGuard {
    fn drop(&mut self) {
        if self.active {
            WORKER_ALLOCATION_SCOPE.with(|scope| scope.set(self.previous));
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
    ENABLED.with(|enabled| enabled.set(true));
    let live = LIVE_BYTES.with(Cell::get);
    PEAK_BYTES.with(|peak| peak.set(live));
    ALLOC_COUNT.with(|count| count.set(0));
    ALLOC_BYTES.with(|bytes| bytes.set(0));
}

pub fn end_stage() -> AllocTraffic {
    let traffic = snapshot();
    ENABLED.with(|enabled| enabled.set(false));
    traffic
}

pub fn snapshot() -> AllocTraffic {
    AllocTraffic {
        live_bytes: LIVE_BYTES.with(Cell::get),
        peak_bytes: PEAK_BYTES.with(Cell::get),
        alloc_count: ALLOC_COUNT.with(Cell::get),
        alloc_bytes: ALLOC_BYTES.with(Cell::get),
        tracking_active: tracking_installed(),
    }
}

thread_local! {static PREPARE_NUMBER: Cell<usize> = const { Cell::new(0) };}
pub(crate) struct PrepareGuard(usize);
impl Drop for PrepareGuard { fn drop(&mut self) { PREPARE_NUMBER.set(self.0); } }
pub(crate) fn start_prepare_measure(path: &str) -> PrepareGuard {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let prev=PREPARE_NUMBER.replace(id);
    eprintln!("MROOT\t{id}\t{path}");
    PrepareGuard(prev)
}
pub(crate) struct PrepareMeasurement { id: usize, bytes: usize, calls: usize, time: u64 }
fn cpu_now() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
impl PrepareMeasurement {
    pub(crate) fn new() -> Self {
        let a = snapshot();
        Self { id: PREPARE_NUMBER.get(), bytes: a.alloc_bytes, calls: a.alloc_count, time: cpu_now() }
    }
    pub(crate) fn mark(&mut self, label: &str) {
        if self.id != 0 {
            let a = snapshot(); let t=cpu_now();
            eprintln!("MS\t{}\t{}\t{}\t{}\t{}", self.id, label, a.alloc_bytes-self.bytes, a.alloc_count-self.calls, t-self.time);
        }
        *self = Self::new();
    }
    pub(crate) fn unit(&mut self, label: &str, name: &str, span: crate::source::Span) {
        if self.id != 0 {
            let a=snapshot(); let t=cpu_now();
            eprintln!("MU\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.id,label,name,span.start(),a.alloc_bytes-self.bytes,a.alloc_count-self.calls,t-self.time);
        }
        *self = Self::new();
    }
}
