//! Native stack sampling and per-function attribution for compiled native and hybrid runs.
//!
//! Only compiled with the `native-lex` feature. A helper thread sends `SIGPROF` to the thread
//! executing the program at a configured rate; the signal handler only captures the interrupted
//! registers into a lock-free ring. The helper thread unwinds the frame-pointer chain of the
//! sampled stack and the samples are symbolized against the executable's own symbol table when
//! the run ends. Allocation, copy-on-write and boundary counters are collected in the same run
//! and written beside the samples as an `xsht-native-profile/1` document. Aggregation into
//! `xsht-profile/1` happens in `xsht profile`.

use crate::runtime::eval::indexed::full::FullProgram;
use crate::sema::types::CallableKind;
use crate::runtime::eval::native_lex::Native;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// The function index of no compiled function.
const NONE_FUNCTION: u32 = u32::MAX;

/// Why a collection was copied.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub enum CowKind {
    /// A shared list or map was copied on a write (`Arc::make_mut` with more than one owner).
    ListCopyOnWrite = 0,
    /// A shared list was copied on an append.
    ListAppendCopyOnWrite = 1,
    /// A shared byte buffer was copied on a patch.
    BytesCopyOnWrite = 2,
}

impl CowKind {
    pub const COUNT: usize = 3;
    pub const ALL: [Self; Self::COUNT] = [
        Self::ListCopyOnWrite,
        Self::ListAppendCopyOnWrite,
        Self::BytesCopyOnWrite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ListCopyOnWrite => "list-copy-on-write",
            Self::ListAppendCopyOnWrite => "list-append-copy-on-write",
            Self::BytesCopyOnWrite => "bytes-copy-on-write",
        }
    }
}

/// One function of the program as the profile attributes samples to it.
#[derive(Clone, Debug)]
struct FunctionInfo {
    index: u32,
    name: String,
    file: String,
    line: usize,
    start: usize,
    end: usize,
    kind: &'static str,
    has_definition: bool,
    compiled: bool,
}

/// Per-function counters, padded so distinct functions' atomics do not share a cache line.
#[repr(align(64))]
#[derive(Default)]
struct FunctionCounters {
    calls: AtomicU64,
    alloc_count: AtomicU64,
    alloc_bytes: AtomicU64,
    /// Attributed live bytes: allocations add, frees debit the function current at the free.
    live_bytes: AtomicI64,
    peak_bytes: AtomicU64,
    cow_events: AtomicU64,
    cow_items: AtomicU64,
    cow_bytes: AtomicU64,
}

struct BoundarySite {
    kind: &'static str,
    function: u32,
    source: u32,
    start: u32,
    end: u32,
    calls: u64,
    ns: u64,
}

struct SessionState {
    functions: Vec<FunctionInfo>,
    source_names: Vec<String>,
    source_bundle_sha256: String,
    mode: String,
    out_path: String,
    rate_hz: u32,
}

/// Per-function counters on the bound thread. Allocation, deallocation and call paths run on
/// one thread and update these plain fields; `unbind_thread` merges them into the shared
/// atomics, so a hot compiled function does not pay an atomic per allocation or per call.
#[derive(Clone, Copy, Default)]
struct LocalCounters {
    calls: u64,
    alloc_count: u64,
    alloc_bytes: u64,
    live_bytes: i64,
    peak_bytes: u64,
    cow_events: u64,
    cow_items: u64,
    cow_bytes: u64,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The evaluating thread's total allocation traffic, merged from its counter table when it
/// unbinds.
static TOTAL_ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static TOTAL_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static TOTAL_LIVE_BYTES: AtomicI64 = AtomicI64::new(0);
static TOTAL_PEAK_BYTES: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<Option<SessionState>> = Mutex::new(None);
static COUNTERS: OnceLock<Box<[FunctionCounters]>> = OnceLock::new();
static BOUNDARY_SITES: OnceLock<Mutex<Vec<BoundarySite>>> = OnceLock::new();
static COW_EVENTS: [AtomicU64; CowKind::COUNT] = [const { AtomicU64::new(0) }; CowKind::COUNT];
static COW_ITEMS: [AtomicU64; CowKind::COUNT] = [const { AtomicU64::new(0) }; CowKind::COUNT];
static COW_BYTES: [AtomicU64; CowKind::COUNT] = [const { AtomicU64::new(0) }; CowKind::COUNT];

/// The high bit of the thread's current-function word marks the thread the sampler samples.
const PUBLISH_BIT: u64 = 1 << 63;
/// The low 32 bits of that word hold the function index.
const FUNCTION_MASK: u64 = u32::MAX as u64;

/// This thread's profile state: the current function (with `PUBLISH_BIT` set when the thread
/// publishes it) and, while bound, its local counter table. One cell keeps the allocation and
/// call paths to a single thread-local access.
#[derive(Clone, Copy)]
struct ThreadState {
    word: u64,
    table: *mut LocalCounters,
    /// Number of function slots; the table holds one more slot at this index for the thread's
    /// total allocation traffic.
    functions: usize,
}

impl ThreadState {
    const NEW: Self = Self { word: NONE_FUNCTION as u64, table: std::ptr::null_mut(), functions: 0 };
}

thread_local! {
    static THREAD: Cell<ThreadState> = const { Cell::new(ThreadState::NEW) };
}

/// The sampled thread's current compiled function, as the signal handler reads it. Only a bound
/// thread writes here, so this is a plain atomic load in the handler and needs no TLS.
static CURRENT_GLOBAL: AtomicU32 = AtomicU32::new(NONE_FUNCTION);

/// Whether a native profile session is collecting.
#[inline(always)]
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The function compiled code is executing on this thread, when one is known.
#[inline(always)]
fn current_function() -> u32 {
    (THREAD.with(Cell::get).word & FUNCTION_MASK) as u32
}

/// Restores the function that was current before a compiled function or boundary call began.
/// Dropping the frame is the single exit path every compiled return takes.
pub struct FunctionFrame {
    previous: u64,
    /// False when no profile session runs: the frame then does nothing and touches no
    /// thread-local state, so ordinary compiled execution pays one flag load per call.
    active: bool,
}

impl Drop for FunctionFrame {
    #[inline(always)]
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        THREAD.with(|state| {
            let mut current = state.get();
            current.word = self.previous;
            state.set(current);
        });
        if self.previous & PUBLISH_BIT != 0 {
            CURRENT_GLOBAL.store((self.previous & FUNCTION_MASK) as u32, Ordering::Relaxed);
        }
    }
}

/// Makes `index` the current function until the returned frame is dropped, counting the call.
#[inline(always)]
pub(crate) fn enter_function(index: u32) -> FunctionFrame {
    let frame = enter_frame_only(index);
    if active() {
        count_call(index as usize);
    }
    frame
}

#[inline(always)]
fn count_call(index: usize) {
    let state = THREAD.with(Cell::get);
    if !state.table.is_null() && index < state.functions {
        // SAFETY: `table` is the bound thread's live counter table, allocated in `bind_thread`
        // and freed in `unbind_thread` on this same thread; `index` is in bounds.
        unsafe { (*state.table.add(index)).calls += 1 };
        return;
    }
    if let Some(counters) = COUNTERS.get()
        && let Some(counter) = counters.get(index)
    {
        counter.calls.fetch_add(1, Ordering::Relaxed);
    }
}

/// Makes `index` the current function until the returned frame is dropped, without counting a
/// call: the compiled body's own profile guard counts the call once it starts.
#[inline(always)]
pub(crate) fn enter_frame_only(index: u32) -> FunctionFrame {
    if !active() {
        return FunctionFrame { previous: 0, active: false };
    }
    let previous = THREAD.with(|state| {
        let mut current = state.get();
        let previous = current.word;
        current.word = (previous & PUBLISH_BIT) | u64::from(index);
        state.set(current);
        previous
    });
    if previous & PUBLISH_BIT != 0 {
        CURRENT_GLOBAL.store(index, Ordering::Relaxed);
    }
    FunctionFrame { previous, active: true }
}

/// Records one allocation request attributed to the current function.
#[inline]
pub(crate) fn record_alloc(size: usize) {
    if !active() {
        return;
    }
    let state = THREAD.with(Cell::get);
    let index = (state.word & FUNCTION_MASK) as usize;
    if !state.table.is_null() {
        // SAFETY: `table` points to the bound thread's live counter table, allocated in
        // `bind_thread` and freed in `unbind_thread` on this same thread; the aggregate slot at
        // `state.functions` and function slots below it are in bounds.
        let aggregate = unsafe { &mut *state.table.add(state.functions) };
        aggregate.alloc_count = aggregate.alloc_count.saturating_add(1);
        aggregate.alloc_bytes = aggregate.alloc_bytes.saturating_add(size as u64);
        aggregate.live_bytes = aggregate.live_bytes.saturating_add(size as i64);
        if aggregate.live_bytes > 0 {
            aggregate.peak_bytes = aggregate.peak_bytes.max(aggregate.live_bytes as u64);
        }
        if index < state.functions {
            // SAFETY: `index` is within the function slots of the same live table.
            let counter = unsafe { &mut *state.table.add(index) };
            counter.alloc_count = counter.alloc_count.saturating_add(1);
            counter.alloc_bytes = counter.alloc_bytes.saturating_add(size as u64);
            counter.live_bytes = counter.live_bytes.saturating_add(size as i64);
            if counter.live_bytes > 0 {
                counter.peak_bytes = counter.peak_bytes.max(counter.live_bytes as u64);
            }
        }
        return;
    }
    let Some(counters) = COUNTERS.get() else { return };
    let Some(counter) = counters.get(index) else { return };
    counter.alloc_count.fetch_add(1, Ordering::Relaxed);
    counter.alloc_bytes.fetch_add(size as u64, Ordering::Relaxed);
    let live = counter.live_bytes.fetch_add(size as i64, Ordering::Relaxed) + size as i64;
    if live > 0 {
        let live = live as u64;
        let mut peak = counter.peak_bytes.load(Ordering::Relaxed);
        while live > peak {
            match counter.peak_bytes.compare_exchange_weak(peak, live, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(current) => peak = current,
            }
        }
    }
}

/// Records one deallocation attributed to the function current on the freeing thread.
#[inline]
pub(crate) fn record_dealloc(size: usize) {
    if !active() {
        return;
    }
    let state = THREAD.with(Cell::get);
    let index = (state.word & FUNCTION_MASK) as usize;
    if !state.table.is_null() {
        // SAFETY: `table` points to the bound thread's live counter table, allocated in
        // `bind_thread` and freed in `unbind_thread` on this same thread; the aggregate slot at
        // `state.functions` and function slots below it are in bounds.
        unsafe { (*state.table.add(state.functions)).live_bytes = (*state.table.add(state.functions)).live_bytes.saturating_sub(size as i64) };
        if index < state.functions {
            // SAFETY: `index` is within the function slots of the same live table.
            let counter = unsafe { &mut *state.table.add(index) };
            counter.live_bytes = counter.live_bytes.saturating_sub(size as i64);
        }
        return;
    }
    if let Some(counters) = COUNTERS.get()
        && let Some(counter) = counters.get(index)
    {
        counter.live_bytes.fetch_sub(size as i64, Ordering::Relaxed);
    }
}

/// Records one collection copy or clone: `items` copied values in `bytes`.
#[inline]
pub(crate) fn record_cow(kind: CowKind, items: usize, bytes: usize) {
    if !active() {
        return;
    }
    let slot = kind as usize;
    COW_EVENTS[slot].fetch_add(1, Ordering::Relaxed);
    COW_ITEMS[slot].fetch_add(items as u64, Ordering::Relaxed);
    COW_BYTES[slot].fetch_add(bytes as u64, Ordering::Relaxed);
    let state = THREAD.with(Cell::get);
    let index = (state.word & FUNCTION_MASK) as u32;
    if index == NONE_FUNCTION {
        return;
    }
    let index = index as usize;
    if !state.table.is_null() && index < state.functions {
        // SAFETY: `index` is within the function slots of the bound thread's live table.
        let counter = unsafe { &mut *state.table.add(index) };
        counter.cow_events = counter.cow_events.saturating_add(1);
        counter.cow_items = counter.cow_items.saturating_add(items as u64);
        counter.cow_bytes = counter.cow_bytes.saturating_add(bytes as u64);
        return;
    }
    if let Some(counters) = COUNTERS.get()
        && let Some(counter) = counters.get(index)
    {
        counter.cow_events.fetch_add(1, Ordering::Relaxed);
        counter.cow_items.fetch_add(items as u64, Ordering::Relaxed);
        counter.cow_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

/// Records one boundary crossing between compiled and interpreted code at a call site.
pub(crate) fn record_boundary(kind: &'static str, function: u32, source: u32, start: u32, end: u32, ns: u64) {
    if !active() {
        return;
    }
    let sites = BOUNDARY_SITES.get_or_init(|| Mutex::new(Vec::new()));
    let Ok(mut sites) = sites.lock() else { return };
    if let Some(site) = sites.iter_mut().find(|site| {
        site.kind == kind && site.function == function && site.source == source && site.start == start && site.end == end
    }) {
        site.calls = site.calls.saturating_add(1);
        site.ns = site.ns.saturating_add(ns);
        return;
    }
    sites.push(BoundarySite { kind, function, source, start, end, calls: 1, ns });
}

/// Builds the function table and source names the profile resolves samples and spans against.
/// Runs only when a profile session is requested, so an ordinary native run pays nothing.
pub(in crate::runtime::eval) fn install_functions<I: Send + Sync + 'static>(program: &FullProgram, natives: &[Native<I>]) {
    if std::env::var_os("XSH_NATIVE_PROFILE").is_none_or(|path| path.is_empty()) {
        return;
    }
    let sources = program.shared_sources();
    let source_names: Vec<String> = sources.files().iter().map(|file| file.name().to_string()).collect();
    let source_bundle_sha256 = crate::runtime_stats::profile_source_bundle_sha256(sources.as_ref());
    let count = program.function_identities().map(|identities| identities.len()).unwrap_or(0);
    let compiled: std::collections::BTreeSet<usize> = natives.iter().map(|native| native.index).collect();
    let mut functions = Vec::with_capacity(count);
    for index in 0..count {
        let Ok((key, kind)) = program.function_identity(index) else { continue };
        let view = program.function_view_at(index);
        let span = view.and_then(|view| view.definition_span().ok());
        let location = span.and_then(|span| sources.location(span.source_id, span.start()));
        let (file, line) = match location {
            Some(location) => (location.file, location.line),
            None => (String::new(), 0),
        };
        let kind_name = match kind {
            CallableKind::Pure => "pure",
            CallableKind::Proc => "proc",
            CallableKind::Stream => "stream",
        };
        functions.push(FunctionInfo {
            index: index as u32,
            name: key.display_name(),
            file,
            line,
            start: span.map_or(0, |span| span.start()),
            end: span.map_or(0, |span| span.end()),
            kind: kind_name,
            has_definition: span.is_some(),
            compiled: compiled.contains(&index),
        });
    }
    if let Ok(mut state) = STATE.lock() {
        *state = Some(SessionState { functions, source_names, source_bundle_sha256, mode: String::new(), out_path: String::new(), rate_hz: 0 });
    }
}

#[derive(deser::Serialize)]
struct RawFunction<'a> {
    index: u32,
    name: &'a str,
    file: &'a str,
    line: usize,
    start: usize,
    end: usize,
    kind: &'a str,
    has_definition: bool,
    compiled: bool,
    calls: u64,
}

#[derive(deser::Serialize)]
struct RawStack {
    /// The compiled function responsible for the sample, when the thread was in one.
    leaf: Option<String>,
    frames: Vec<String>,
    count: u64,
}

#[derive(deser::Serialize)]
struct RawFunctionAllocation {
    index: u32,
    alloc_count: u64,
    alloc_bytes: u64,
    live_bytes: i64,
    peak_bytes: u64,
}

#[derive(deser::Serialize)]
struct RawAllocations {
    alloc_count: u64,
    alloc_bytes: u64,
    live_bytes: u64,
    peak_live_bytes: u64,
    by_function: Vec<RawFunctionAllocation>,
}

#[derive(deser::Serialize)]
struct RawFunctionCow {
    index: u32,
    events: u64,
    items: u64,
    bytes: u64,
}

#[derive(deser::Serialize)]
struct RawKindCow {
    kind: &'static str,
    events: u64,
    items: u64,
    bytes: u64,
}

#[derive(deser::Serialize)]
struct RawCow {
    events: u64,
    items: u64,
    bytes: u64,
    by_kind: Vec<RawKindCow>,
    by_function: Vec<RawFunctionCow>,
}

#[derive(deser::Serialize)]
struct RawBoundary<'a> {
    kind: &'a str,
    function: u32,
    file: &'a str,
    start: u32,
    end: u32,
    calls: u64,
    ns: u64,
}

#[derive(deser::Serialize)]
struct LinuxExecutableIdentity { device: u64, inode: u64, size: u64 }

#[derive(deser::Serialize)]
struct RawProfileIdentity<'a> {
    source_bundle_sha256: &'a str,
    runtime_source_revision: Option<&'static str>,
    linux_executable: Option<LinuxExecutableIdentity>,
}

/// Linux's process-executable link is the object actually mapped into this
/// process, not the caller's build path after it may have been replaced.
fn running_linux_executable() -> Option<LinuxExecutableIdentity> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::metadata("/proc/self/exe").ok()?;
        Some(LinuxExecutableIdentity { device: metadata.dev(), inode: metadata.ino(), size: metadata.len() })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[derive(deser::Serialize)]
struct RawReport<'a> {
    format: &'static str,
    mode: &'a str,
    rate_hz: u32,
    samples: u64,
    dropped: u64,
    identity: RawProfileIdentity<'a>,
    functions: Vec<RawFunction<'a>>,
    stacks: Vec<RawStack>,
    allocations: RawAllocations,
    cow: RawCow,
    boundaries: Vec<RawBoundary<'a>>,
}

const NATIVE_PROFILE_FORMAT: &str = "xsht-native-profile/1";

/// Starts sampling when `XSH_NATIVE_PROFILE` names an output path. Returns whether it started.
pub(crate) fn begin() -> bool {
    let Some(path) = std::env::var_os("XSH_NATIVE_PROFILE") else { return false };
    let path = path.to_string_lossy().into_owned();
    if path.is_empty() {
        return false;
    }
    let rate_hz: u32 = std::env::var("XSH_NATIVE_PROFILE_HZ")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|rate: &u32| *rate > 0 && *rate <= 10_000)
        .unwrap_or(100);
    let mode = std::env::var("XSH_NATIVE_PROFILE_MODE").unwrap_or_else(|_| "native".to_string());
    let Ok(mut guard) = STATE.lock() else { return false };
    let Some(session) = guard.as_mut() else { return false };
    session.out_path = path;
    session.mode = mode;
    session.rate_hz = rate_hz;
    let functions = session.functions.iter().map(|function| function.index as usize + 1).max().unwrap_or(0);
    drop(guard);
    let _ = COUNTERS.set((0..functions).map(|_| FunctionCounters::default()).collect::<Vec<_>>().into_boxed_slice());
    let _ = BOUNDARY_SITES.set(Mutex::new(Vec::new()));
    ACTIVE.store(true, Ordering::SeqCst);
    if !sampler::start(rate_hz) {
        ACTIVE.store(false, Ordering::SeqCst);
        eprintln!("xsh: failed to install the native profile sampler on this target");
        return false;
    }
    true
}

/// Binds this thread as the sampled thread, called on the thread that executes the program.
pub(crate) fn bind_thread() {
    if !active() {
        return;
    }
    let functions = COUNTERS.get().map_or(0, |counters| counters.len());
    let table = Box::leak(vec![LocalCounters::default(); functions + 1].into_boxed_slice());
    let (table, functions) = (table.as_mut_ptr(), functions);
    THREAD.with(|state| {
        let mut current = state.get();
        current.word |= PUBLISH_BIT;
        current.table = table;
        current.functions = functions;
        state.set(current);
    });
    CURRENT_GLOBAL.store(current_function(), Ordering::Relaxed);
    sampler::bind_current_thread();
}

/// Releases the sampled thread at the end of its execution slice and merges its counters.
pub(crate) fn unbind_thread() {
    if !active() {
        return;
    }
    sampler::unbind_current_thread();
    let (table, functions) = THREAD.with(|state| {
        let mut current = state.get();
        let table = current.table;
        let functions = current.functions;
        current.table = std::ptr::null_mut();
        current.functions = 0;
        current.word &= !PUBLISH_BIT;
        state.set(current);
        (table, functions)
    });
    CURRENT_GLOBAL.store(NONE_FUNCTION, Ordering::Relaxed);
    if table.is_null() {
        return;
    }
    // SAFETY: `table` was returned by `Box::leak` in `bind_thread` on this thread with
    // `functions + 1` slots; nothing else touches it after the thread state cleared, so
    // rebuilding the slice and dropping it frees the allocation once.
    let table = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(table, functions + 1)) };
    let aggregate = table[functions];
    TOTAL_ALLOC_COUNT.fetch_add(aggregate.alloc_count, Ordering::Relaxed);
    TOTAL_ALLOC_BYTES.fetch_add(aggregate.alloc_bytes, Ordering::Relaxed);
    let total_live = TOTAL_LIVE_BYTES.fetch_add(aggregate.live_bytes, Ordering::Relaxed) + aggregate.live_bytes;
    if total_live > 0 {
        let total_live = total_live as u64;
        let mut peak = TOTAL_PEAK_BYTES.load(Ordering::Relaxed);
        while total_live > peak {
            match TOTAL_PEAK_BYTES.compare_exchange_weak(peak, total_live, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(current) => peak = current,
            }
        }
    }
    let mut peak = TOTAL_PEAK_BYTES.load(Ordering::Relaxed);
    while aggregate.peak_bytes > peak {
        match TOTAL_PEAK_BYTES.compare_exchange_weak(peak, aggregate.peak_bytes, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(current) => peak = current,
        }
    }
    if let Some(counters) = COUNTERS.get() {
        for (position, local) in table.iter().take(functions).enumerate() {
            if local.calls == 0 && local.alloc_count == 0 && local.live_bytes == 0 && local.cow_events == 0 && local.peak_bytes == 0 {
                continue;
            }
            let Some(counter) = counters.get(position) else { continue };
            counter.calls.fetch_add(local.calls, Ordering::Relaxed);
            counter.alloc_count.fetch_add(local.alloc_count, Ordering::Relaxed);
            counter.alloc_bytes.fetch_add(local.alloc_bytes, Ordering::Relaxed);
            let live = counter.live_bytes.fetch_add(local.live_bytes, Ordering::Relaxed) + local.live_bytes;
            if live > 0 {
                let live = live as u64;
                let mut peak = counter.peak_bytes.load(Ordering::Relaxed);
                while live > peak {
                    match counter.peak_bytes.compare_exchange_weak(peak, live, Ordering::Relaxed, Ordering::Relaxed) {
                        Ok(_) => break,
                        Err(current) => peak = current,
                    }
                }
            }
            let mut peak = counter.peak_bytes.load(Ordering::Relaxed);
            while local.peak_bytes > peak {
                match counter.peak_bytes.compare_exchange_weak(peak, local.peak_bytes, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => break,
                    Err(current) => peak = current,
                }
            }
            counter.cow_events.fetch_add(local.cow_events, Ordering::Relaxed);
            counter.cow_items.fetch_add(local.cow_items, Ordering::Relaxed);
            counter.cow_bytes.fetch_add(local.cow_bytes, Ordering::Relaxed);
        }
    }
}

/// Stops sampling and writes the raw profile document. Returns false when no session ran.
pub(crate) fn finish() -> bool {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return false;
    }
    let samples = sampler::stop();
    let Ok(state) = STATE.lock() else { return true };
    let Some(state) = state.as_ref() else { return true };
    let counters = COUNTERS.get().map(|counters| counters.as_ref());
    let mut symbols = SymbolTable::load();
    let mut stacks: BTreeMap<(Option<String>, Vec<String>), u64> = BTreeMap::new();
    for (current, frames) in &samples.frames {
        let leaf = if *current == NONE_FUNCTION { None } else { Some(format!("xsh:{current}")) };
        let mut resolved: Vec<String> = Vec::with_capacity(frames.len().min(32));
        for (depth, &pc) in frames.iter().enumerate() {
            if depth >= 64 {
                break;
            }
            let token = symbols.resolve(pc);
            if resolved.last().is_none_or(|last| last != &token) {
                resolved.push(token);
            }
        }
        *stacks.entry((leaf, resolved)).or_default() += 1;
    }
    let stacks: Vec<RawStack> = stacks.into_iter().filter(|((leaf, frames), _)| leaf.is_some() || !frames.is_empty()).map(|((leaf, frames), count)| RawStack { leaf, frames, count }).collect();
    let alloc_count = TOTAL_ALLOC_COUNT.load(Ordering::Relaxed);
    let alloc_bytes = TOTAL_ALLOC_BYTES.load(Ordering::Relaxed);
    let live_bytes = TOTAL_LIVE_BYTES.load(Ordering::Relaxed).max(0) as u64;
    let peak_live_bytes = TOTAL_PEAK_BYTES.load(Ordering::Relaxed);
    let mut by_function = Vec::new();
    let mut cow_by_function = Vec::new();
    let mut functions = Vec::with_capacity(state.functions.len());
    for function in &state.functions {
        let (calls, alloc, bytes, live, peak, cow_events, cow_items, cow_bytes) = match counters.and_then(|counters| counters.get(function.index as usize)) {
            Some(counter) => (
                counter.calls.load(Ordering::Relaxed),
                counter.alloc_count.load(Ordering::Relaxed),
                counter.alloc_bytes.load(Ordering::Relaxed),
                counter.live_bytes.load(Ordering::Relaxed),
                counter.peak_bytes.load(Ordering::Relaxed),
                counter.cow_events.load(Ordering::Relaxed),
                counter.cow_items.load(Ordering::Relaxed),
                counter.cow_bytes.load(Ordering::Relaxed),
            ),
            None => (0, 0, 0, 0, 0, 0, 0, 0),
        };
        functions.push(RawFunction {
            index: function.index,
            name: &function.name,
            file: &function.file,
            line: function.line,
            start: function.start,
            end: function.end,
            kind: function.kind,
            has_definition: function.has_definition,
            compiled: function.compiled,
            calls,
        });
        if alloc > 0 || bytes > 0 || live != 0 || peak > 0 {
            by_function.push(RawFunctionAllocation { index: function.index, alloc_count: alloc, alloc_bytes: bytes, live_bytes: live, peak_bytes: peak });
        }
        if cow_events > 0 {
            cow_by_function.push(RawFunctionCow { index: function.index, events: cow_events, items: cow_items, bytes: cow_bytes });
        }
    }
    let events_list: Vec<u64> = (0..CowKind::COUNT).map(|index| COW_EVENTS[index].load(Ordering::Relaxed)).collect();
    let items_list: Vec<u64> = (0..CowKind::COUNT).map(|index| COW_ITEMS[index].load(Ordering::Relaxed)).collect();
    let cow_bytes_list: Vec<u64> = (0..CowKind::COUNT).map(|index| COW_BYTES[index].load(Ordering::Relaxed)).collect();
    let total_cow_events: u64 = events_list.iter().sum();
    let total_cow_items: u64 = items_list.iter().sum();
    let total_cow_bytes: u64 = cow_bytes_list.iter().sum();
    let by_kind = CowKind::ALL.iter().enumerate().map(|(index, kind)| RawKindCow {
        kind: kind.name(),
        events: events_list[index],
        items: items_list[index],
        bytes: cow_bytes_list[index],
    }).collect();
    let mut boundaries = Vec::new();
    if let Some(sites) = BOUNDARY_SITES.get() {
        if let Ok(mut sites) = sites.lock() {
            sites.sort_by_key(|site| (site.kind, site.function, site.start, site.end));
            for site in sites.drain(..) {
                let file = state.source_names.get(site.source as usize).map(String::as_str).unwrap_or("");
                boundaries.push(RawBoundary { kind: site.kind, function: site.function, file, start: site.start, end: site.end, calls: site.calls, ns: site.ns });
            }
        }
    }
    let report = RawReport {
        format: NATIVE_PROFILE_FORMAT,
        mode: &state.mode,
        rate_hz: state.rate_hz,
        samples: samples.recorded,
        dropped: samples.dropped,
        identity: RawProfileIdentity {
            source_bundle_sha256: &state.source_bundle_sha256,
            runtime_source_revision: crate::version::source_revision(),
            linux_executable: running_linux_executable(),
        },
        functions,
        stacks,
        allocations: RawAllocations { alloc_count, alloc_bytes, live_bytes, peak_live_bytes, by_function },
        cow: RawCow { events: total_cow_events, items: total_cow_items, bytes: total_cow_bytes, by_kind, by_function: cow_by_function },
        boundaries,
    };
    match deser_json::to_string(&report) {
        Ok(mut text) => {
            text.push('\n');
            if let Err(error) = std::fs::write(&state.out_path, text) {
                eprintln!("xsh: failed to write native profile '{}': {error}", state.out_path);
            }
        }
        Err(error) => eprintln!("xsh: failed to encode native profile: {error}"),
    }
    true
}

#[path = "native_profile/sampler.rs"]
mod sampler;

/// One entry of the executable's symbol table, with its raw name.
#[derive(Clone, Debug)]
struct Symbol {
    start: u64,
    end: u64,
    name: String,
}

/// The main executable's symbol table, sorted by address, with the load bias applied. Symbol
/// names are classified only when a sampled address resolves to them, so a run's symbolization
/// cost follows its samples rather than the executable's full symbol count.
struct SymbolTable {
    symbols: Vec<Symbol>,
    tokens: HashMap<usize, String>,
}

impl SymbolTable {
    fn load() -> Self {
        let Some(path) = executable_path() else { return Self { symbols: Vec::new(), tokens: HashMap::new() } };
        let Ok(file) = std::fs::File::open(&path) else { return Self { symbols: Vec::new(), tokens: HashMap::new() } };
        let slide = executable_load_bias(&file);
        let mut symbols = match elf_symbols(&file, slide) {
            Some(found) => found,
            None => mach_o_symbols(&file, slide).unwrap_or_default(),
        };
        symbols.sort_by_key(|symbol| symbol.start);
        symbols.dedup_by_key(|symbol| symbol.start);
        Self { symbols, tokens: HashMap::new() }
    }

    fn resolve(&mut self, pc: u64) -> String {
        if pc == 0 {
            return "unknown".into();
        }
        let position = self.symbols.partition_point(|symbol| symbol.start <= pc);
        if position == 0 {
            return format!("unknown:{pc:x}");
        }
        let index = position - 1;
        let end = {
            let symbol = &self.symbols[index];
            // A symbol without a recorded size (Mach-O nlist entries) ends where the next one starts.
            if symbol.end != 0 { symbol.end } else { self.symbols.get(position).map_or(u64::MAX, |next| next.start) }
        };
        if pc >= end {
            return format!("unknown:{pc:x}");
        }
        if let Some(token) = self.tokens.get(&index) {
            return token.clone();
        }
        let token = classify_symbol(&self.symbols[index].name).unwrap_or_else(|| format!("unknown:{pc:x}"));
        self.tokens.insert(index, token.clone());
        token
    }
}

fn executable_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // Linux only: /proc/self/exe names the running executable without a capability check.
        std::fs::read_link("/proc/self/exe").ok()
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn _NSGetExecutablePath(buffer: *mut libc::c_char, size: *mut u32) -> libc::c_int;
        }
        let mut buffer = vec![0u8; 4096];
        let mut size = buffer.len() as u32;
        // SAFETY: `buffer` is writable for `size` bytes and `size` is a live in/out length;
        // a non-zero result means the path did not fit and the buffer is not used.
        let result = unsafe { _NSGetExecutablePath(buffer.as_mut_ptr().cast(), &mut size) };
        if result != 0 {
            return None;
        }
        let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
        std::str::from_utf8(&buffer[..end]).ok().map(std::path::PathBuf::from)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Reads exactly `size` bytes at `offset` from the executable file. Only the header, section
/// headers and the chosen symbol table are read, so a large executable is never loaded whole.
fn read_exact_at(file: &std::fs::File, offset: u64, size: usize) -> Option<Vec<u8>> {
    use std::os::unix::fs::FileExt;
    let mut buffer = vec![0u8; size];
    let mut read = 0usize;
    while read < size {
        let position = offset.checked_add(read as u64)?;
        let count = file.read_at(&mut buffer[read..], position).ok()?;
        if count == 0 {
            return None;
        }
        read += count;
    }
    Some(buffer)
}

/// The first `PT_LOAD` segment's file offset and virtual address in a little-endian 64-bit ELF file.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct FirstLoad {
    offset: u64,
    vaddr: u64,
}

/// Which executable a `/proc/self/maps` line names: its device and inode, or its path
/// when the metadata was not available.
#[cfg(target_os = "linux")]
struct ExecutableFile<'a> {
    path: Option<&'a str>,
    dev: u64,
    ino: u64,
}

#[cfg(target_os = "linux")]
fn elf_first_load(file: &std::fs::File) -> Option<FirstLoad> {
    let header = read_exact_at(file, 0, 64)?;
    if header.len() < 64 || &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let program_offset = read_u64(&header, 32)?;
    let entry_size = read_u16(&header, 54)? as usize;
    let program_count = read_u16(&header, 56)? as usize;
    if entry_size < 56 || program_offset == 0 || program_count == 0 {
        return None;
    }
    let table = read_exact_at(file, program_offset, entry_size.checked_mul(program_count)?)?;
    let mut first: Option<FirstLoad> = None;
    for index in 0..program_count {
        let entry = table.get(index * entry_size..(index + 1) * entry_size)?;
        if read_u32(entry, 0)? != 1 {
            continue;
        }
        let load = FirstLoad { offset: read_u64(entry, 8)?, vaddr: read_u64(entry, 16)? };
        if first.is_none_or(|found| load.offset < found.offset) {
            first = Some(load);
        }
    }
    first
}

/// The load bias of the executable named in `/proc/self/maps` text.
///
/// The mapping that starts at the page holding the first `PT_LOAD` segment begins at
/// `bias + aligned_vaddr`, so the bias is the mapping's start minus that virtual address. The
/// segment's offset and virtual address are aligned down to `page_size`, the system page the
/// loader mapped on. The executable is recognized by the mapping's device and inode, or by
/// its pathname when the metadata was not available.
#[cfg(target_os = "linux")]
fn executable_slide_from_maps(maps: &str, executable: &ExecutableFile<'_>, first_load: FirstLoad, page_size: u64) -> Option<u64> {
    let FirstLoad { offset, vaddr } = first_load;
    if !page_size.is_power_of_two() {
        return None;
    }
    let page_mask = page_size - 1;
    let mapped_offset = offset & !page_mask;
    let aligned_vaddr = vaddr.checked_sub(offset & page_mask)?;
    for line in maps.lines() {
        let mut fields = line.splitn(6, ' ');
        let Some(range) = fields.next() else { continue };
        let Some(_perms) = fields.next() else { continue };
        let Some(map_offset) = fields.next() else { continue };
        let Some(map_dev) = fields.next() else { continue };
        let Some(map_ino) = fields.next() else { continue };
        let map_path = fields.next().unwrap_or("").trim_start_matches(' ').trim_end();
        let (Some((start, _end)), Ok(map_offset)) = (range.split_once('-'), u64::from_str_radix(map_offset, 16)) else { continue };
        let Ok(start) = u64::from_str_radix(start, 16) else { continue };
        if map_offset != mapped_offset {
            continue;
        }
        let named = if executable.dev != 0 || executable.ino != 0 {
            let mut halves = map_dev.split(':');
            let (Some(major), Some(minor)) = (halves.next(), halves.next()) else { continue };
            let (Ok(major), Ok(minor)) = (u32::from_str_radix(major, 16), u32::from_str_radix(minor, 16)) else { continue };
            let Ok(inode) = map_ino.trim().parse::<u64>() else { continue };
            inode == executable.ino && rustix::fs::makedev(major, minor) == executable.dev
        } else {
            executable.path.is_some_and(|path| map_path == path || map_path == format!("{path} (deleted)"))
        };
        if named {
            return start.checked_sub(aligned_vaddr);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn executable_load_bias(file: &std::fs::File) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // A static-PIE executable is mapped at a randomized address that `dl_iterate_phdr` reports
    // with a zero base on musl, leaving every symbol at its link-time address. The executable's
    // own mapping in /proc/self/maps carries the load bias, so prefer it when it names the file.
    let mapped = elf_first_load(file).and_then(|first_load| {
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        let exe = executable_path()?;
        let metadata = std::fs::metadata(&exe).ok();
        let (dev, ino) = metadata.as_ref().map_or((0, 0), |metadata| (metadata.dev(), metadata.ino()));
        let executable = ExecutableFile { path: exe.to_str(), dev, ino };
        executable_slide_from_maps(&maps, &executable, first_load, rustix::param::page_size() as u64)
    });
    if let Some(slide) = mapped {
        return slide;
    }
    dl_iterate_phdr_bias()
}

#[cfg(target_os = "linux")]
fn dl_iterate_phdr_bias() -> u64 {
    // The loader's `struct dl_phdr_info` starts with these fields; glibc and musl share the
    // layout through `dlpi_phnum`. Only the first three and the count are read.
    #[repr(C)]
    struct DlPhdrInfo {
        dlpi_addr: u64,
        dlpi_name: *const libc::c_char,
        dlpi_phdr: *const libc::c_void,
        dlpi_phnum: u16,
    }
    unsafe extern "C" {
        fn dl_iterate_phdr(
            callback: unsafe extern "C" fn(*mut DlPhdrInfo, usize, *mut libc::c_void) -> libc::c_int,
            data: *mut libc::c_void,
        ) -> libc::c_int;
    }
    unsafe extern "C" fn callback(info: *mut DlPhdrInfo, _size: usize, data: *mut libc::c_void) -> libc::c_int {
        // SAFETY: `dl_iterate_phdr` passes a valid `DlPhdrInfo*` for each loaded object and
        // the `data` pointer supplied below, which points to `base` for this call's duration.
        let info = unsafe { &*info };
        let name = info.dlpi_name;
        // SAFETY: the loader's name pointer is either null or a NUL-terminated C string valid
        // for the duration of the callback.
        if name.is_null() || unsafe { *name == 0 } {
            // The main program is the first object with an empty name.
            // SAFETY: `data` is the pointer to `base` passed from `dl_iterate_phdr_bias`.
            unsafe { *(data as *mut u64) = info.dlpi_addr };
            return 1;
        }
        0
    }
    let mut base = 0u64;
    // SAFETY: `callback` matches the expected signature and `base` stays alive across the call.
    unsafe {
        dl_iterate_phdr(callback, (&mut base as *mut u64).cast());
    }
    base
}

#[cfg(target_os = "macos")]
fn executable_load_bias(_file: &std::fs::File) -> u64 {
    unsafe extern "C" {
        fn _dyld_get_image_vmaddr_slide(index: u32) -> usize;
    }
    // SAFETY: image 0 is always the main executable and the call has no other preconditions.
    unsafe { _dyld_get_image_vmaddr_slide(0) as u64 }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn executable_load_bias(_file: &std::fs::File) -> u64 {
    0
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    data.get(offset..offset + 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    data.get(offset..offset + 4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    data.get(offset..offset + 8).map(|bytes| u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]))
}

fn string_at(table: &[u8], offset: usize) -> Option<&str> {
    let tail = table.get(offset..)?;
    let end = tail.iter().position(|byte| *byte == 0).unwrap_or(tail.len());
    std::str::from_utf8(&tail[..end]).ok()
}

fn elf_symbols(file: &std::fs::File, slide: u64) -> Option<Vec<Symbol>> {
    let header = read_exact_at(file, 0, 64)?;
    if header.len() < 64 || &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let section_offset = read_u64(&header, 40)?;
    let entry_size = read_u16(&header, 58)? as usize;
    let section_count = read_u16(&header, 60)? as usize;
    if entry_size < 64 || section_offset == 0 || section_count == 0 {
        return Some(Vec::new());
    }
    let table_size = entry_size.checked_mul(section_count)?;
    let table = read_exact_at(file, section_offset, table_size)?;
    let section = |index: usize| -> Option<&[u8]> {
        let start = index.checked_mul(entry_size)?;
        table.get(start..start + entry_size)
    };
    let mut symbols = Vec::new();
    for index in 0..section_count {
        let Some(section_header) = section(index) else { continue };
        if read_u32(section_header, 4)? != 2 {
            continue;
        }
        let offset = read_u64(section_header, 24)?;
        let size = usize::try_from(read_u64(section_header, 32)?).ok()?;
        let link = read_u32(section_header, 40)? as usize;
        let mut entry = read_u64(section_header, 56)? as usize;
        if entry < 24 {
            entry = 24;
        }
        if size < entry {
            continue;
        }
        let Some(strings_header) = section(link) else { continue };
        let string_offset = read_u64(strings_header, 24)?;
        let string_size = usize::try_from(read_u64(strings_header, 32)?).ok()?;
        let Some(symbol_bytes) = read_exact_at(file, offset, size) else { continue };
        let Some(strings) = read_exact_at(file, string_offset, string_size) else { continue };
        for table in symbol_bytes.chunks_exact(entry) {
            let name_offset = read_u32(table, 0).unwrap_or(0) as usize;
            let info = table[4];
            let section_index = read_u16(table, 6).unwrap_or(0);
            let value = read_u64(table, 8).unwrap_or(0);
            let symbol_size = read_u64(table, 16).unwrap_or(0);
            if value == 0 || section_index == 0 || info & 0x0f != 2 {
                continue;
            }
            let Some(raw) = string_at(&strings, name_offset) else { continue };
            if let Some(symbol) = make_symbol(raw, value.wrapping_add(slide), symbol_size) {
                symbols.push(symbol);
            }
        }
    }
    Some(symbols)
}

/// Reads the `LC_SYMTAB` symbol table of a little-endian 64-bit Mach-O executable.
fn mach_o_symbols(file: &std::fs::File, slide: u64) -> Option<Vec<Symbol>> {
    let header = read_exact_at(file, 0, 32)?;
    if header.len() < 32 || u32::from_le_bytes([header[0], header[1], header[2], header[3]]) != 0xfeed_facf {
        return None;
    }
    let command_count = read_u32(&header, 16)?;
    let mut position = 32u64;
    let mut symbols = Vec::new();
    for _ in 0..command_count {
        let command = read_exact_at(file, position, 8)?;
        let kind = read_u32(&command, 0)?;
        let size = read_u32(&command, 4)? as u64;
        if kind == 2 {
            let body = read_exact_at(file, position, 24)?;
            let symbol_offset = read_u32(&body, 8)? as u64;
            let symbol_count = read_u32(&body, 12)? as usize;
            let string_offset = read_u32(&body, 16)? as u64;
            let string_size = read_u32(&body, 20)? as usize;
            let syms = read_exact_at(file, symbol_offset, symbol_count.checked_mul(16)?)?;
            let strings = read_exact_at(file, string_offset, string_size)?;
            for table in syms.chunks_exact(16) {
                let name_offset = read_u32(table, 0).unwrap_or(0) as usize;
                let n_type = table[4];
                let section = table[5];
                let value = read_u64(table, 8).unwrap_or(0);
                // Skip STAB debug entries (N_STAB) and anything not a defined section symbol.
                if n_type & 0xe0 != 0 || n_type & 0x0e != 0x0e || section == 0 || value == 0 {
                    continue;
                }
                let Some(raw) = string_at(&strings, name_offset) else { continue };
                // Mach-O symbol tables also name assembler-local labels (`ltmp0`, `L...`) and
                // section symbols without the leading underscore C and Rust names carry.
                if !raw.starts_with('_') || raw.starts_with("__MergedGlobals") || raw.starts_with("l_") || raw.starts_with("L_") {
                    continue;
                }
                if let Some(symbol) = make_symbol(raw, value.wrapping_add(slide), 0) {
                    symbols.push(symbol);
                }
            }
            break;
        }
        if size < 8 {
            break;
        }
        position = position.saturating_add(size);
    }
    Some(symbols)
}

fn make_symbol(raw: &str, start: u64, size: u64) -> Option<Symbol> {
    if raw.is_empty() {
        return None;
    }
    // A symbol without a recorded size ends where the next symbol starts.
    let end = if size == 0 { 0 } else { start.saturating_add(size) };
    Some(Symbol { start, end, name: raw.to_string() })
}

/// Classifies one raw symbol name into an `xsh:<index>`, `helper:<name>` or `lib:<name>` token.
fn classify_symbol(raw: &str) -> Option<String> {
    if let Some(index) = scan_xsh_token(raw) {
        return Some(format!("xsh:{index}"));
    }
    // A symbol table can name a generated function without mangling (`xsh_5_foo`, `_xsh_5_foo`).
    if let Some(index) = raw.trim_start_matches('_').strip_prefix("xsh_").and_then(|rest| parse_after_prefix(rest)).map(|(index, _)| index) {
        return Some(format!("xsh:{index}"));
    }
    if let Some(components) = legacy_components(raw) {
        if let Some(component) = components.iter().find(|component| component.starts_with("xsh_")) {
            if let Some((index, _name)) = parse_generated(component) {
                return Some(format!("xsh:{index}"));
            }
        }
        return Some(describe_components(&components.iter().map(String::as_str).collect::<Vec<_>>(), true));
    }
    if let Some(components) = v0_components(raw) {
        let runtime = raw.contains("3xsh") || raw.contains("native_program") || raw.contains("xsh_net") || raw.contains("xsh_root");
        return Some(describe_components(&components.iter().map(String::as_str).collect::<Vec<_>>(), runtime));
    }
    let name = raw.trim_start_matches('_');
    if name.is_empty() {
        return None;
    }
    let runtime = raw.contains("3xsh") || raw.contains("native_program") || raw.contains("xsh_net") || raw.contains("xsh_root");
    Some(format!("{}:{}", if runtime { "helper" } else { "lib" }, truncate(name, 96)))
}

/// Finds a generated function token `xsh_<digits>_<name>` in a mangled symbol and returns its
/// function index. Both Rust mangling schemes encode every path segment as a decimal length
/// followed by its text, so the length prefix before `xsh_` must equal the token's length.
fn scan_xsh_token(raw: &str) -> Option<u32> {
    let bytes = raw.as_bytes();
    let mut position = 0usize;
    while let Some(offset) = raw[position..].find("xsh_") {
        let start = position + offset;
        position = start + 4;
        if start == 0 || !bytes[start - 1].is_ascii_digit() {
            continue;
        }
        let index_start = start + 4;
        let digits = bytes[index_start..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        if digits == 0 || bytes.get(index_start + digits) != Some(&b'_') {
            continue;
        }
        let mut end = index_start + digits + 1;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        let token = &raw[start..end];
        let mut prefix_start = start - 1;
        while prefix_start > 0 && bytes[prefix_start - 1].is_ascii_digit() {
            prefix_start -= 1;
        }
        let Ok(prefix) = raw[prefix_start..start].parse::<usize>() else { continue };
        if prefix != token.len() {
            continue;
        }
        if let Ok(index) = raw[index_start..index_start + digits].parse::<u32>() {
            return Some(index);
        }
    }
    None
}

fn describe_components(components: &[&str], runtime_hint: bool) -> String {
    let runtime = runtime_hint || components.first().is_some_and(|first| {
        first.starts_with("xsh") || *first == "native_program"
    });
    let displayed = if components.len() >= 2 {
        let start = components.len() - 2;
        components[start..].join("::")
    } else {
        components.first().copied().unwrap_or("").to_string()
    };
    format!("{}:{}", if runtime { "helper" } else { "lib" }, truncate(&displayed, 96))
}

fn parse_generated(component: &str) -> Option<(u32, &str)> {
    component.strip_prefix("xsh_").and_then(parse_after_prefix)
}

fn parse_after_prefix(text: &str) -> Option<(u32, &str)> {
    let digits = text.as_bytes().iter().take_while(|byte| byte.is_ascii_digit()).count();
    if digits == 0 || text.as_bytes().get(digits) != Some(&b'_') {
        return None;
    }
    let index: u32 = text[..digits].parse().ok()?;
    Some((index, &text[digits + 1..]))
}

/// Decodes a Rust legacy-mangled symbol into its path components.
fn legacy_components(raw: &str) -> Option<Vec<String>> {
    let stripped = raw.strip_prefix("__ZN").or_else(|| raw.strip_prefix("_ZN")).or_else(|| raw.strip_prefix("ZN"));
    let body = match stripped {
        Some(body) => body,
        None => {
            // Only legacy Rust symbols are decomposed here; other names fall through to v0 or raw.
            return None;
        }
    };
    let mut components = Vec::new();
    let bytes = body.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'E' || byte == b'.' {
            break;
        }
        if !byte.is_ascii_digit() {
            return None;
        }
        let mut length = 0usize;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            length = length.checked_mul(10)?.checked_add((bytes[index] - b'0') as usize)?;
            index += 1;
        }
        if index.checked_add(length)? > bytes.len() {
            return None;
        }
        components.push(body[index..index + length].to_string());
        index += length;
    }
    if let Some(last) = components.last() {
        if last.len() == 17 && last.starts_with('h') && last[1..].bytes().all(|byte| byte.is_ascii_hexdigit()) {
            components.pop();
        }
    }
    if components.is_empty() { None } else { Some(components) }
}

/// Decodes the path components of a Rust v0-mangled symbol (`_R...` or macOS's `__R...`),
/// without formatting generics: enough to name a runtime helper or library function.
fn v0_components(raw: &str) -> Option<Vec<String>> {
    let inner = raw.strip_prefix("__R").or_else(|| raw.strip_prefix("_R")).or_else(|| raw.strip_prefix('R'))?;
    let bytes = inner.as_bytes();
    if bytes.first().is_none_or(|first| !first.is_ascii_uppercase()) {
        return None;
    }
    let mut parser = V0 { bytes, next: 0, depth: 0 };
    let mut components = Vec::new();
    parser.path(&mut components)?;
    if components.is_empty() { None } else { Some(components) }
}

/// A parser for the Rust v0 symbol grammar, limited to walking paths and skipping types.
struct V0<'a> {
    bytes: &'a [u8],
    next: usize,
    depth: u32,
}

impl<'a> V0<'a> {
    fn next(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.next)?;
        self.next += 1;
        Some(byte)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.next).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.next += 1;
            true
        } else {
            false
        }
    }

    fn decimal(&mut self) -> Option<usize> {
        let mut value = 0usize;
        let mut digits = 0usize;
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_digit() {
                break;
            }
            value = value.checked_mul(10)?.checked_add((byte - b'0') as usize)?;
            digits += 1;
            self.next += 1;
        }
        (digits > 0).then_some(value)
    }

    fn integer_62(&mut self) -> Option<u64> {
        if self.eat(b'_') {
            return Some(0);
        }
        let mut value = 0u64;
        loop {
            let byte = self.peek()?;
            self.next += 1;
            if byte == b'_' {
                break;
            }
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'z' => 10 + (byte - b'a'),
                b'A'..=b'Z' => 36 + (byte - b'A'),
                _ => return None,
            };
            value = value.checked_mul(62)?.checked_add(u64::from(digit))?;
        }
        value.checked_add(1)
    }

    fn disambiguator(&mut self) -> Option<u64> {
        if self.eat(b's') {
            Some(self.integer_62()?.checked_add(1)?)
        } else {
            Some(0)
        }
    }

    fn namespace(&mut self) -> Option<Option<char>> {
        let byte = self.next()?;
        match byte {
            b'A'..=b'Z' => Some(Some(byte as char)),
            b'a'..=b'z' => Some(None),
            _ => None,
        }
    }

    fn ident(&mut self) -> Option<&'a str> {
        if self.eat(b'u') {
            // Punycode identifiers are not needed for a helper's display name.
            let length = self.decimal()?;
            self.eat(b'_');
            self.next = self.next.checked_add(length)?;
            (self.next <= self.bytes.len()).then_some("")
        } else {
            let length = self.decimal()?;
            self.eat(b'_');
            let start = self.next;
            self.next = self.next.checked_add(length)?;
            if self.next > self.bytes.len() {
                return None;
            }
            std::str::from_utf8(&self.bytes[start..self.next]).ok()
        }
    }

    fn enter(&mut self) -> Option<()> {
        self.depth = self.depth.checked_add(1)?;
        (self.depth <= 64).then_some(())
    }

    fn path(&mut self, components: &mut Vec<String>) -> Option<()> {
        self.enter()?;
        let tag = self.next()?;
        match tag {
            b'C' => {
                self.disambiguator()?;
                let name = self.ident()?;
                if !name.is_empty() {
                    components.push(name.to_string());
                }
            }
            b'N' => {
                let ns = self.namespace()?;
                self.path(components)?;
                self.disambiguator()?;
                let name = self.ident()?;
                if !name.is_empty() {
                    components.push(name.to_string());
                } else if let Some(ns) = ns {
                    components.push(format!("{ns} closure"));
                }
            }
            b'M' | b'X' | b'Y' => {
                if tag != b'Y' {
                    self.disambiguator()?;
                    let mut own = Vec::new();
                    self.path(&mut own)?;
                    if let Some(last) = own.last() {
                        components.push(last.clone());
                    }
                }
                self.skip_type()?;
                if tag != b'M' {
                    let mut trait_path = Vec::new();
                    self.path(&mut trait_path)?;
                    if let Some(last) = trait_path.last() {
                        components.push(last.clone());
                    }
                }
            }
            b'I' => {
                self.path(components)?;
                self.generic_args()?;
            }
            b'B' => {
                let start = self.next - 1;
                let position = usize::try_from(self.integer_62()?).ok()?;
                if position >= start {
                    return None;
                }
                let depth = self.depth;
                let mut sub = V0 { bytes: self.bytes, next: position, depth };
                sub.path(components)?;
            }
            _ => return None,
        }
        self.depth -= 1;
        Some(())
    }

    fn generic_args(&mut self) -> Option<()> {
        loop {
            if self.eat(b'E') {
                return Some(());
            }
            self.enter()?;
            if self.eat(b'L') {
                self.integer_62()?;
            } else if self.eat(b'K') {
                self.skip_const()?;
            } else {
                self.skip_type()?;
            }
            self.depth -= 1;
        }
    }

    fn skip_type(&mut self) -> Option<()> {
        self.enter()?;
        self.eat(b'w');
        let tag = self.peek()?;
        let basic = matches!(
            tag,
            b'b' | b'c' | b'e' | b'u' | b'a' | b's' | b'l' | b'x' | b'n' | b'i' | b'h' | b't' | b'm' | b'y'
                | b'o' | b'j' | b'f' | b'd' | b'z' | b'v'
        );
        if basic {
            self.next += 1;
            self.depth -= 1;
            return Some(());
        }
        match self.next()? {
            b'R' | b'Q' => {
                if self.eat(b'L') {
                    self.integer_62()?;
                }
                self.skip_type()?;
            }
            b'P' | b'O' => {
                self.skip_type()?;
            }
            b'A' | b'S' => {
                self.skip_type()?;
                if tag == b'A' {
                    self.skip_const()?;
                }
            }
            b'T' => loop {
                if self.eat(b'E') {
                    break;
                }
                self.skip_type()?;
            },
            b'F' => {
                if self.eat(b'G') {
                    self.integer_62()?;
                }
                self.eat(b'U');
                if self.eat(b'K') {
                    if !self.eat(b'C') {
                        self.ident()?;
                    }
                }
                loop {
                    if self.eat(b'E') {
                        break;
                    }
                    self.skip_type()?;
                }
                if !self.eat(b'u') {
                    self.skip_type()?;
                }
            }
            b'B' => {
                let start = self.next - 1;
                let position = usize::try_from(self.integer_62()?).ok()?;
                if position >= start {
                    return None;
                }
                let depth = self.depth;
                let mut sub = V0 { bytes: self.bytes, next: position, depth };
                sub.skip_type()?;
            }
            b'D' => {
                if self.eat(b'G') {
                    self.integer_62()?;
                }
                loop {
                    if self.eat(b'E') {
                        break;
                    }
                    self.skip_dyn_trait()?;
                }
            }
            b'W' => {
                self.skip_type()?;
                self.skip_type()?;
            }
            _ => {
                self.next -= 1;
                let mut ignored = Vec::new();
                self.path(&mut ignored)?;
            }
        }
        self.depth -= 1;
        Some(())
    }

    fn skip_dyn_trait(&mut self) -> Option<()> {
        if self.eat(b'B') {
            let start = self.next - 1;
            let position = usize::try_from(self.integer_62()?).ok()?;
            if position >= start {
                return None;
            }
            let depth = self.depth;
            let mut sub = V0 { bytes: self.bytes, next: position, depth };
            return sub.skip_dyn_trait();
        }
        if self.eat(b'I') {
            let mut ignored = Vec::new();
            self.path(&mut ignored)?;
            self.generic_args()?;
        } else {
            let mut ignored = Vec::new();
            self.path(&mut ignored)?;
        }
        while self.eat(b'p') {
            self.ident()?;
            if !self.eat(b'=') {
                return None;
            }
            if self.eat(b'K') {
                self.skip_const()?;
            } else {
                self.skip_type()?;
            }
        }
        Some(())
    }

    fn skip_const(&mut self) -> Option<()> {
        self.enter()?;
        let tag = self.next()?;
        match tag {
            b'p' => {}
            b'B' => {
                self.integer_62()?;
            }
            b'h' | b't' | b'm' | b'y' | b'o' | b'j' | b'u' => {
                self.hex_nibbles()?;
            }
            b'a' | b's' | b'l' | b'x' | b'n' | b'i' => {
                self.eat(b'n');
                self.hex_nibbles()?;
            }
            b'b' | b'c' => {
                self.hex_nibbles()?;
            }
            b'e' => {
                self.hex_nibbles()?;
            }
            b'R' | b'Q' => {
                if tag == b'R' && self.eat(b'e') {
                    self.hex_nibbles()?;
                } else {
                    self.skip_const()?;
                }
            }
            b'A' => loop {
                if self.eat(b'E') {
                    break;
                }
                self.skip_const()?;
            },
            b'T' => loop {
                if self.eat(b'E') {
                    break;
                }
                self.skip_const()?;
            },
            b'V' => {
                let mut ignored = Vec::new();
                self.path(&mut ignored)?;
                match self.next()? {
                    b'U' => {}
                    b'T' => loop {
                        if self.eat(b'E') {
                            break;
                        }
                        self.skip_const()?;
                    },
                    b'S' => loop {
                        if self.eat(b'E') {
                            break;
                        }
                        self.disambiguator()?;
                        self.ident()?;
                        if !self.eat(b'=') {
                            return None;
                        }
                        self.skip_const()?;
                    },
                    _ => return None,
                }
            }
            _ => return None,
        }
        self.depth -= 1;
        Some(())
    }

    /// Skips one `_`-terminated hexadecimal literal.
    fn hex_nibbles(&mut self) -> Option<()> {
        loop {
            let byte = self.next()?;
            if byte == b'_' {
                return Some(());
            }
            if !byte.is_ascii_hexdigit() {
                return None;
            }
        }
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_u16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u64(data: &mut [u8], offset: usize, value: u64) {
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn elf_symbol_table_reads_function_symbols_from_the_file() {
        let strings = b"\0xsh_5_foo\0xsh_6_bar\0";
        let mut image = vec![0u8; 512];
        image[..4].copy_from_slice(b"\x7fELF");
        image[4] = 2;
        image[5] = 1;
        put_u64(&mut image, 40, 64);
        put_u16(&mut image, 58, 64);
        put_u16(&mut image, 60, 3);
        // Section 1 at byte 128: SHT_SYMTAB over the two symbols at byte 256, linked to section 2.
        put_u32(&mut image, 128 + 4, 2);
        put_u64(&mut image, 128 + 24, 256);
        put_u64(&mut image, 128 + 32, 48);
        put_u32(&mut image, 128 + 40, 2);
        put_u64(&mut image, 128 + 56, 24);
        // Section 2 at byte 192: SHT_STRTAB holding the symbol names at byte 320.
        put_u32(&mut image, 192 + 4, 3);
        put_u64(&mut image, 192 + 24, 320);
        put_u64(&mut image, 192 + 32, strings.len() as u64);
        for (index, (name, value, size)) in [(1u32, 0x1000u64, 0x20u64), (11, 0x1040, 0x10)].into_iter().enumerate() {
            let entry = 256 + index * 24;
            put_u32(&mut image, entry, name);
            image[entry + 4] = 0x12;
            put_u16(&mut image, entry + 6, 1);
            put_u64(&mut image, entry + 8, value);
            put_u64(&mut image, entry + 16, size);
        }
        image[320..320 + strings.len()].copy_from_slice(strings);
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("fixture.elf");
        std::fs::write(&path, &image).expect("write fixture");
        let file = std::fs::File::open(&path).expect("open fixture");
        let symbols = elf_symbols(&file, 0).expect("elf symbols");
        assert_eq!(symbols.len(), 2, "{symbols:?}");
        assert_eq!((symbols[0].start, symbols[0].end, symbols[0].name.as_str()), (0x1000, 0x1020, "xsh_5_foo"));
        assert_eq!(classify_symbol(&symbols[0].name), Some("xsh:5".into()));
        assert_eq!((symbols[1].start, symbols[1].end, symbols[1].name.as_str()), (0x1040, 0x1050, "xsh_6_bar"));
        assert_eq!(classify_symbol(&symbols[1].name), Some("xsh:6".into()));
    }

    #[test]
    fn mach_o_symbol_table_reads_function_symbols_from_the_file() {
        let strings = b"\0_xsh_7_bar\0";
        let mut image = vec![0u8; 256];
        image[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
        put_u32(&mut image, 16, 1);
        put_u32(&mut image, 32, 2);
        put_u32(&mut image, 36, 24);
        put_u32(&mut image, 40, 56);
        put_u32(&mut image, 44, 1);
        put_u32(&mut image, 48, 72);
        put_u32(&mut image, 52, strings.len() as u32);
        put_u32(&mut image, 56, 1);
        image[60] = 0x0f;
        image[61] = 1;
        put_u64(&mut image, 64, 0x2000);
        image[72..72 + strings.len()].copy_from_slice(strings);
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("fixture.macho");
        std::fs::write(&path, &image).expect("write fixture");
        let file = std::fs::File::open(&path).expect("open fixture");
        let symbols = mach_o_symbols(&file, 0).expect("mach-o symbols");
        assert_eq!(symbols.len(), 1, "{symbols:?}");
        assert_eq!((symbols[0].start, symbols[0].end, symbols[0].name.as_str()), (0x2000, 0, "_xsh_7_bar"));
        assert_eq!(classify_symbol(&symbols[0].name), Some("xsh:7".into()));
    }

    #[test]
    fn legacy_mangling_recovers_components_and_generated_functions() {
        let raw = "_ZN14native_program8compiled17xsh_693_relocated17h0123456789abcdefE";
        let components = legacy_components(raw).expect("components");
        assert_eq!(components, ["native_program", "compiled", "xsh_693_relocated"]);
        assert_eq!(parse_generated("xsh_693_relocated"), Some((693, "relocated")));
        assert_eq!(parse_generated("xsh_12_assign"), Some((12, "assign")));
        assert_eq!(parse_generated("xsh__bad"), None);
        let token = classify_symbol(raw).expect("token");
        assert_eq!(token, "xsh:693");
    }

    fn raw_symbol(start: u64, end: u64, name: &str) -> Symbol {
        Symbol { start, end, name: name.into() }
    }

    #[test]
    fn symbol_ranges_bracket_addresses_and_stop_at_the_next_symbol() {
        let mut table = SymbolTable {
            symbols: vec![
                raw_symbol(0x1000, 0x1040, "xsh_1_foo"),
                raw_symbol(0x2000, 0, "xsh_2_bar"),
                raw_symbol(0x2100, 0, "_memcpy"),
            ],
            tokens: HashMap::new(),
        };
        assert_eq!(table.resolve(0x0fff), "unknown:fff");
        assert_eq!(table.resolve(0x1000), "xsh:1");
        assert_eq!(table.resolve(0x103f), "xsh:1");
        assert_eq!(table.resolve(0x1040), "unknown:1040");
        assert_eq!(table.resolve(0x2080), "xsh:2");
        assert_eq!(table.resolve(0x2100), "lib:memcpy");
        assert_eq!(table.resolve(0x2101), "lib:memcpy");
    }

    #[test]
    fn runtime_helpers_keep_short_names_and_libraries_are_libraries() {
        let raw = "_ZN3xsh7runtime4eval7Runtime10list_store17h0123456789abcdefE";
        let token = classify_symbol(raw).expect("token");
        assert!(token.starts_with("helper:"), "{token}");
        assert!(token.ends_with("Runtime::list_store"), "{token}");
        let raw = "_ZN3xsh7runtime4eval11lowered_run15store_list_item17h0123456789abcdefE";
        let token = classify_symbol(raw).expect("token");
        assert!(token.ends_with("lowered_run::store_list_item"), "{token}");
        assert_eq!(classify_symbol("_memcpy"), Some("lib:memcpy".into()));
    }

    #[test]
    fn v0_symbols_name_generated_functions_and_runtime_helpers() {
        // Real symbols from a profiling native-program executable, which rustc mangles as v0.
        let generated = "__RNvNtCs0Ghv7WESXId_14native_program8compiled9xsh_4_hot";
        assert_eq!(scan_xsh_token(generated), Some(4));
        assert_eq!(classify_symbol(generated), Some("xsh:4".into()));
        assert_eq!(v0_components(generated), Some(vec!["native_program".into(), "compiled".into(), "xsh_4_hot".into()]));
        let generic = "__RINvMsb_NtNtNtCs4h3zlRkfd0C_3xsh7runtime4eval10native_lexNtB8_9Evaluator14install_nativeNtNtCs0Ghv7WESXId_14native_program8compiled5ImageEB1s_";
        let components = v0_components(generic).expect("generic components");
        assert!(components.ends_with(&["native_lex".into(), "install_native".into()]), "{components:?}");
        assert!(classify_symbol(generic).expect("token").starts_with("helper:"), "{generic}");
        let store = "__RNvNtNtNtCs4h3zlRkfd0C_3xsh7runtime4eval11lowered_run15store_list_item";
        assert_eq!(classify_symbol(store), Some("helper:lowered_run::store_list_item".into()));
        let with_lifetime = "__RINvCs7CnArTar8hL_7xsh_net15response_reasonNtNtNtCslRcM2qWOdka_5hyper4body8incoming8IncomingEB2_";
        let token = classify_symbol(with_lifetime).expect("lifetime generic token");
        assert!(token.starts_with("helper:"), "{token}");
        assert!(token.contains("response_reason"), "{token}");
        let thread = "__RNvMsk_NtNtCs78i73f2DSr8_3std3sys6thread4unixNtB7_6Thread3new12thread_start";
        assert!(classify_symbol(thread).expect("token").starts_with("lib:"), "{thread}");
    }

    #[test]
    fn allocated_bytes_are_attributed_to_the_current_function() {
        // This test drives the attribution directly, without a sampler session.
        assert!(!active());
        let counters: Box<[FunctionCounters]> = (0..3).map(|_| FunctionCounters::default()).collect::<Vec<_>>().into_boxed_slice();
        // Only when the process-wide statics are unset can the test install them; other tests in
        // this binary do not start a sampler session.
        let _ = COUNTERS.set(counters);
        ACTIVE.store(true, Ordering::SeqCst);
        let outer = enter_function(1);
        record_alloc(64);
        let inner = enter_function(2);
        record_alloc(32);
        record_cow(CowKind::ListCopyOnWrite, 4, 128);
        drop(inner);
        record_alloc(16);
        drop(outer);
        record_dealloc(16);
        ACTIVE.store(false, Ordering::SeqCst);
        let counters = COUNTERS.get().expect("counters");
        assert_eq!(counters[1].calls.load(Ordering::Relaxed), 1);
        assert_eq!(counters[2].calls.load(Ordering::Relaxed), 1);
        assert_eq!(counters[1].alloc_count.load(Ordering::Relaxed), 2);
        assert_eq!(counters[1].alloc_bytes.load(Ordering::Relaxed), 80);
        assert_eq!(counters[2].alloc_count.load(Ordering::Relaxed), 1);
        assert_eq!(counters[2].alloc_bytes.load(Ordering::Relaxed), 32);
        assert_eq!(counters[2].peak_bytes.load(Ordering::Relaxed), 32);
        assert_eq!(counters[2].cow_events.load(Ordering::Relaxed), 1);
        assert_eq!(counters[2].cow_bytes.load(Ordering::Relaxed), 128);
    }
}
