use rustix::fs::{FileType, Mode, OFlags};
use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub(crate) const PREPARED_CACHE_RECEIPT_ENV: &str = "XSH_PREPARED_CACHE_RECEIPT";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Lookup {
    Disabled,
    Hit,
    HitChecked,
    Miss,
    Rejected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Store {
    Unattempted,
    Stored,
    Failed,
    Declined,
}

/// What became of the persisted semantic proof of an entry image hit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Proof {
    /// No proof was read or written.
    Absent,
    /// The hit ran the full verifier and wrote its proof beside the image.
    Promoted,
    /// The hit ran the structural verifier and installed the persisted proof.
    Trusted,
    /// A persisted proof was refused and the hit ran the full verifier.
    Refused,
    /// The hit ran the full verifier and could not write the proof it derived.
    PromoteFailed,
}

/// A phase of loading a stored image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImagePhase {
    Decode,
    Structure,
    Proof,
    Full,
}

const LOOKUPS: [(Lookup, &str); 5] = [
    (Lookup::Disabled, "disabled"),
    (Lookup::Hit, "hit"),
    (Lookup::HitChecked, "hit_checked"),
    (Lookup::Miss, "miss"),
    (Lookup::Rejected, "rejected"),
];
const STORES: [(Store, &str); 4] =
    [(Store::Unattempted, "none"), (Store::Stored, "stored"), (Store::Failed, "store_failed"), (Store::Declined, "store_declined")];
const PROOFS: [(Proof, &str); 5] = [
    (Proof::Absent, "none"),
    (Proof::Promoted, "promoted"),
    (Proof::Trusted, "trusted"),
    (Proof::Refused, "refused"),
    (Proof::PromoteFailed, "promote_failed"),
];
const PHASES: [(ImagePhase, &str); 4] =
    [(ImagePhase::Decode, "decode"), (ImagePhase::Structure, "structure"), (ImagePhase::Proof, "proof"), (ImagePhase::Full, "full")];
#[derive(Clone, Copy)]
pub(crate) enum PreparationKind {
    Interface,
    Command,
    Whole,
}

impl PreparationKind {
    fn name(self) -> &'static str {
        match self {
            Self::Interface => "interface",
            Self::Command => "command",
            Self::Whole => "whole",
        }
    }
}

#[derive(Clone, Copy)]
struct EntryReceipt {
    kind: PreparationKind,
    lookup: Option<Lookup>,
    store: Store,
    proof: Proof,
}

thread_local! {
    // One entry script is prepared and reported on the calling thread.
    // Keep profiling, embedded checks and unrequested receipts allocation-free.
    static ENTRIES: RefCell<Option<Vec<EntryReceipt>>> = const { RefCell::new(None) };
}

/// Optional detail on one entry image load. This is deliberately narrower
/// than process startup: source restoration/digests and evaluator installation
/// happen outside this scope.
const ENTRY_IMAGE_DETAIL_ENV: &str = "XSH_PREPARED_CACHE_ENTRY_IMAGE_DETAIL";
const MAX_ENTRY_IMAGE_DETAILS: usize = 64;
const DETAIL_PHASE_NAMES: [&str; 6] = ["decode", "structure", "proof_check_install", "full", "persisted_proof_decode", "driver"];

#[derive(Clone, Copy)]
pub(crate) enum EntryImagePhase {
    Decode,
    Structure,
    ProofCheckInstall,
    Full,
    ProofDecode,
    Driver,
}

impl From<ImagePhase> for EntryImagePhase {
    fn from(phase: ImagePhase) -> Self {
        match phase {
            ImagePhase::Decode => Self::Decode,
            ImagePhase::Structure => Self::Structure,
            ImagePhase::Proof => Self::ProofCheckInstall,
            ImagePhase::Full => Self::Full,
        }
    }
}

struct EntryImageLedger {
    counts: [u32; DETAIL_PHASE_NAMES.len()],
    nanos: [u64; DETAIL_PHASE_NAMES.len()],
    accounted: u64,
    valid: bool,
}

impl EntryImageLedger {
    fn new() -> Self {
        Self { counts: [0; DETAIL_PHASE_NAMES.len()], nanos: [0; DETAIL_PHASE_NAMES.len()], accounted: 0, valid: true }
    }

    // The children completed since `before` already contributed exclusive
    // time. Subtract them once, so nested intervals cannot be double counted.
    fn record(&mut self, phase: EntryImagePhase, before: u64, elapsed: u64) {
        if !self.valid { return; }
        if elapsed == u64::MAX { self.valid = false; return; }
        let index = phase as usize;
        let Some(exclusive) = self.accounted.checked_sub(before).and_then(|nested| elapsed.checked_sub(nested)) else { self.valid = false; return; };
        let Some(count) = self.counts[index].checked_add(1) else { self.valid = false; return; };
        let Some(nanos) = self.nanos[index].checked_add(exclusive) else { self.valid = false; return; };
        let Some(accounted) = self.accounted.checked_add(exclusive) else { self.valid = false; return; };
        self.counts[index] = count;
        self.nanos[index] = nanos;
        self.accounted = accounted;
    }

    fn finish(self, total_ns: u64, accepted: bool) -> CompletedEntryImageDetail {
        CompletedEntryImageDetail {
            counts: self.counts,
            nanos: self.nanos,
            total_ns,
            residual_ns: (self.valid && total_ns != u64::MAX).then(|| total_ns.checked_sub(self.accounted)).flatten(),
            accepted,
        }
    }
}

pub(crate) struct CompletedEntryImageDetail {
    pub(crate) counts: [u32; DETAIL_PHASE_NAMES.len()],
    pub(crate) nanos: [u64; DETAIL_PHASE_NAMES.len()],
    pub(crate) total_ns: u64,
    pub(crate) residual_ns: Option<u64>,
    pub(crate) accepted: bool,
}

#[derive(Default)]
struct EntryImageDetails {
    active: Option<EntryImageLedger>,
    loads: Vec<CompletedEntryImageDetail>,
    omitted: bool,
}

thread_local! {
    static ENTRY_IMAGE_DETAILS: RefCell<Option<EntryImageDetails>> = const { RefCell::new(None) };
}

fn detail_before() -> Option<u64> {
    ENTRY_IMAGE_DETAILS.with(|details| details.borrow().as_ref()?.active.as_ref().map(|active| active.accounted))
}

fn detail_after(phase: EntryImagePhase, before: u64, elapsed: u64) {
    ENTRY_IMAGE_DETAILS.with(|details| {
        if let Some(active) = details.borrow_mut().as_mut().and_then(|details| details.active.as_mut()) {
            active.record(phase, before, elapsed);
        }
    });
}

/// A detail-only nested interval; absent a requested active scope, run the
/// original operation without a timer.
pub(crate) fn entry_image_phase<T>(phase: EntryImagePhase, operation: impl FnOnce() -> T) -> T {
    let Some(before) = detail_before() else { return operation(); };
    let started = std::time::Instant::now();
    let result = operation();
    detail_after(phase, before, u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
    result
}

/// Captures one entry image loader, without changing its return or error path.
pub(crate) fn entry_image_load<T>(operation: impl FnOnce() -> Option<T>) -> Option<T> {
    let started = ENTRY_IMAGE_DETAILS.with(|details| {
        let mut details = details.borrow_mut();
        let Some(details) = details.as_mut() else { return false; };
        if let Some(active) = details.active.as_mut() {
            active.valid = false;
            return false;
        }
        if details.loads.len() == MAX_ENTRY_IMAGE_DETAILS {
            details.omitted = true;
            return false;
        }
        details.active = Some(EntryImageLedger::new());
        true
    });
    if !started { return operation(); }
    struct ResetActive;
    impl Drop for ResetActive {
        fn drop(&mut self) {
            ENTRY_IMAGE_DETAILS.with(|details| {
                if let Some(details) = details.borrow_mut().as_mut() {
                    if details.active.take().is_some() { details.omitted = true; }
                }
            });
        }
    }
    let _reset = ResetActive;
    let start = std::time::Instant::now();
    let result = operation();
    let total = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    ENTRY_IMAGE_DETAILS.with(|details| {
        if let Some(details) = details.borrow_mut().as_mut() {
            if let Some(active) = details.active.take() {
                details.loads.push(active.finish(total, result.is_some()));
            }
        }
    });
    result
}

#[cfg(test)]
pub(crate) fn capture_entry_image_details<T>(operation: impl FnOnce() -> T) -> (T, Vec<CompletedEntryImageDetail>) {
    struct ResetCapture;
    impl Drop for ResetCapture {
        fn drop(&mut self) { ENTRY_IMAGE_DETAILS.with(|details| drop(details.borrow_mut().take())); }
    }
    let _reset = ENTRY_IMAGE_DETAILS.with(|details| {
        let mut details = details.borrow_mut();
        assert!(details.is_none(), "nested entry image detail capture");
        *details = Some(EntryImageDetails::default());
        ResetCapture
    });
    let result = operation();
    let details = ENTRY_IMAGE_DETAILS.with(|details| details.borrow_mut().take().expect("active entry image detail capture"));
    assert!(details.active.is_none() && !details.omitted);
    (result, details.loads)
}

fn append_entry_image_details(line: &mut String, details: &EntryImageDetails) {
    let complete = !details.omitted && details.active.is_none() && details.loads.iter().all(|load| load.residual_ns.is_some());
    line.push_str(&format!(",\"entry_image_load_detail\":{{\"version\":1,\"clock\":\"elapsed-wall-clock\",\"recording_complete\":{complete},\"loads\":["));
    for (index, load) in details.loads.iter().enumerate() {
        if index != 0 { line.push(','); }
        let residual = load.residual_ns.map_or("null".to_owned(), |ns| ns.to_string());
        line.push_str(&format!("{{\"accepted\":{},\"total_ns\":{},\"residual_ns\":{residual},\"exclusive_phases\":{{", load.accepted, load.total_ns));
        for (index, name) in DETAIL_PHASE_NAMES.iter().enumerate() {
            if index != 0 { line.push(','); }
            line.push_str(&format!("\"{name}\":{{\"count\":{},\"ns\":{}}}", load.counts[index], load.nanos[index]));
        }
        line.push_str("}}");
    }
    line.push_str("]}");
}

pub(crate) fn begin_entry_recording() {
    let requested = std::env::var_os(PREPARED_CACHE_RECEIPT_ENV).is_some();
    ENTRIES.with(|entries| *entries.borrow_mut() = requested.then(Vec::new));
    let detail_requested = requested && std::env::var_os(ENTRY_IMAGE_DETAIL_ENV).is_some_and(|value| value == "1");
    ENTRY_IMAGE_DETAILS.with(|details| *details.borrow_mut() = detail_requested.then(EntryImageDetails::default));
}

static PHASE_COUNTS: [AtomicU32; PHASES.len()] = [const { AtomicU32::new(0) }; PHASES.len()];
static PHASE_NANOS: [AtomicU64; PHASES.len()] = [const { AtomicU64::new(0) }; PHASES.len()];
static MODULE_LOOKUPS: [AtomicU32; LOOKUPS.len()] = [const { AtomicU32::new(0) }; LOOKUPS.len()];
static MODULE_STORES: [AtomicU32; STORES.len()] = [const { AtomicU32::new(0) }; STORES.len()];

/// Where a module.load preparation obtained the unit of one imported module.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnitLookup {
    /// Already verified by an earlier preparation of this process.
    Shared,
    /// Decoded and verified from a stored unit image.
    Hit,
    /// Checked, lowered and verified in this process, with what became of
    /// its image.
    Built(Store),
}

const UNIT_LOOKUPS: [&str; 3] = ["shared", "hit", "built"];
static UNIT_LOOKUP_COUNTS: [AtomicU32; UNIT_LOOKUPS.len()] = [const { AtomicU32::new(0) }; UNIT_LOOKUPS.len()];
static UNIT_STORES: [AtomicU32; STORES.len()] = [const { AtomicU32::new(0) }; STORES.len()];

/// Counts the units of one preparation that succeeded.
pub(crate) fn units(lookups: impl IntoIterator<Item = UnitLookup>) {
    for lookup in lookups {
        let index = match lookup {
            UnitLookup::Shared => 0,
            UnitLookup::Hit => 1,
            UnitLookup::Built(store) => {
                UNIT_STORES[store as usize].fetch_add(1, Ordering::Relaxed);
                2
            }
        };
        UNIT_LOOKUP_COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) fn begin_entry(kind: PreparationKind) {
    ENTRIES.with(|entries| {
        if let Some(entries) = entries.borrow_mut().as_mut() {
            entries.push(EntryReceipt { kind, lookup: None, store: Store::Unattempted, proof: Proof::Absent });
        }
    });
}

pub(crate) fn entry_lookup(lookup: Lookup) {
    ENTRIES.with(|entries| {
        if let Some(entry) = entries.borrow_mut().as_mut().and_then(|entries| entries.last_mut()) {
            entry.lookup = Some(lookup);
        }
    });
}

pub(crate) fn entry_loaded(kind: PreparationKind, proof: Proof, cache_enabled: bool) {
    ENTRIES.with(|entries| {
        if let Some(entry) = entries.borrow_mut().as_mut().and_then(|entries| entries.last_mut()) {
            entry.kind = kind;
            entry.proof = proof;
            if cache_enabled && entry.store == Store::Unattempted && entry.lookup != Some(Lookup::Hit) {
                entry.store = Store::Declined;
            }
        }
    });
}

pub(crate) fn entry_store(store: Store) {
    ENTRIES.with(|entries| {
        if let Some(entry) = entries.borrow_mut().as_mut().and_then(|entries| entries.last_mut()) {
            entry.store = store;
        }
    });
}

/// Runs one phase of loading a stored image, counting it and its monotonic
/// duration.
pub(crate) fn image_phase<T>(phase: ImagePhase, operation: impl FnOnce() -> T) -> T {
    let before = detail_before();
    let started = std::time::Instant::now();
    let result = operation();
    let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    PHASE_COUNTS[phase as usize].fetch_add(1, Ordering::Relaxed);
    PHASE_NANOS[phase as usize].fetch_add(elapsed, Ordering::Relaxed);
    if let Some(before) = before { detail_after(phase.into(), before, elapsed); }
    result
}

pub(crate) fn module(lookup: Lookup, store: Store) {
    MODULE_LOOKUPS[lookup as usize].fetch_add(1, Ordering::Relaxed);
    MODULE_STORES[store as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(test)]
    MODULE_RECEIPT_TEST_CAPTURE.with(|capture| {
        if let Some(events) = capture.borrow_mut().as_mut() {
            events.push((lookup, store));
        }
    });
}

#[cfg(test)]
thread_local! {
    // Isolate assertions on one preparation from other tests using the
    // process-wide receipt counters.
    static MODULE_RECEIPT_TEST_CAPTURE: RefCell<Option<Vec<(Lookup, Store)>>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn capture_module_receipts<T>(operation: impl FnOnce() -> T) -> (T, Vec<(Lookup, Store)>) {
    struct ResetCapture;
    impl Drop for ResetCapture {
        fn drop(&mut self) {
            MODULE_RECEIPT_TEST_CAPTURE.with(|capture| drop(capture.take()));
        }
    }
    let _reset = MODULE_RECEIPT_TEST_CAPTURE.with(|capture| {
        let mut capture = capture.borrow_mut();
        assert!(capture.is_none(), "nested module receipt capture");
        *capture = Some(Vec::new());
        ResetCapture
    });
    let result = operation();
    let events = MODULE_RECEIPT_TEST_CAPTURE.with(|capture| capture.take().expect("active module receipt capture"));
    (result, events)
}

pub(crate) fn write_if_requested() {
    let entries = ENTRIES.with(|entries| entries.borrow_mut().take());
    let details = ENTRY_IMAGE_DETAILS.with(|details| details.borrow_mut().take());
    write_receipt(entries.as_deref().unwrap_or_default(), details.as_ref(), false);
}

/// Called from a synchronous preparation checkpoint, not a signal handler.
/// Only the CLI runner which requested a receipt owns an active recording.
pub(crate) fn write_canceled() {
    if let Some(entries) = ENTRIES.with(|entries| entries.borrow_mut().take()) {
        let details = ENTRY_IMAGE_DETAILS.with(|details| details.borrow_mut().take());
        write_receipt(&entries, details.as_ref(), true);
    }
}

fn write_receipt(entries: &[EntryReceipt], details: Option<&EntryImageDetails>, canceled: bool) {
    let Some(path) = std::env::var_os(PREPARED_CACHE_RECEIPT_ENV) else { return };
    let line = take_line(std::env::var_os(super::PREPARED_CACHE_ENV).as_deref(), entries, details, canceled);
    let path = Path::new(&path);
    if !path.is_absolute() || inside_cache_directory(path) {
        return;
    }
    let Ok(file) = rustix::fs::open(
        path,
        OFlags::WRONLY | OFlags::APPEND | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::from_raw_mode(0o600),
    ) else {
        return;
    };
    let Ok(stat) = rustix::fs::fstat(&file) else { return };
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_mode & 0o077 != 0
    {
        return;
    }
    let _ = std::fs::File::from(file).write_all(line.as_bytes());
}

fn inside_cache_directory(path: &Path) -> bool {
    let Some(directory) = super::cache_directory(std::env::var_os(super::PREPARED_CACHE_ENV).as_deref(), |name| std::env::var_os(name)) else {
        return false;
    };
    if path.starts_with(&directory.path) {
        return true;
    }
    let canonical_parent = path.parent().and_then(|parent| parent.canonicalize().ok());
    let canonical_directory = directory.path.canonicalize().ok();
    matches!((canonical_parent, canonical_directory), (Some(parent), Some(directory)) if parent.starts_with(&directory))
}

fn take_line(setting: Option<&std::ffi::OsStr>, entries: &[EntryReceipt], details: Option<&EntryImageDetails>, canceled: bool) -> String {
    let policy = match setting {
        None => "default",
        Some(value) if Path::new(value).is_absolute() => "directory",
        Some(_) => "off",
    };
    let (lookup, store, proof) = entries.last().map_or(("unreached", "unreached", "none"), |entry|
        (lookup_name(entry.lookup), STORES[entry.store as usize].1, PROOFS[entry.proof as usize].1));
    let store = if canceled && lookup == "unreached" { "none" } else { store };
    let mut line = format!(
        "{{\"receipt\":\"xsh-prepared-cache\",\"version\":1,\"pid\":{},\"policy\":\"{policy}\",\"entry\":{{\"lookup\":\"{lookup}\",\"store\":\"{store}\",\"proof\":\"{proof}\"}}",
        std::process::id(),
    );
    if canceled {
        line.push_str(",\"canceled\":true");
    }
    if entries.len() > 1 {
        line.push_str(",\"preparations\":[");
        for (index, entry) in entries.iter().enumerate() {
            if index != 0 { line.push(','); }
            let kind = entry.kind.name();
            let lookup = lookup_name(entry.lookup);
            let store = STORES[entry.store as usize].1;
            let proof = PROOFS[entry.proof as usize].1;
            line.push_str(&format!("{{\"kind\":\"{kind}\",\"lookup\":\"{lookup}\",\"store\":\"{store}\",\"proof\":\"{proof}\"}}"));
        }
        line.push(']');
    }
    line.push_str(",\"modules\":{");
    let counts = LOOKUPS.iter().map(|(_, name)| name).zip(&MODULE_LOOKUPS)
        .chain(STORES.iter().map(|(_, name)| name).zip(&MODULE_STORES))
        .map(|(name, count)| format!("\"{name}\":{}", count.swap(0, Ordering::Relaxed)))
        .collect::<Vec<_>>();
    line.push_str(&counts.join(","));
    line.push_str("},\"units\":{");
    let units = UNIT_LOOKUPS.iter().zip(&UNIT_LOOKUP_COUNTS)
        .chain(STORES.iter().map(|(_, name)| name).zip(&UNIT_STORES))
        .map(|(name, count)| format!("\"{name}\":{}", count.swap(0, Ordering::Relaxed)))
        .collect::<Vec<_>>();
    line.push_str(&units.join(","));
    line.push_str("},\"phases\":{");
    let phases = PHASES.iter().zip(PHASE_COUNTS.iter().zip(&PHASE_NANOS))
        .map(|((_, name), (count, nanos))| {
            format!("\"{name}\":{{\"count\":{},\"ns\":{}}}", count.swap(0, Ordering::Relaxed), nanos.swap(0, Ordering::Relaxed))
        })
        .collect::<Vec<_>>();
    line.push_str(&phases.join(","));
    finish_receipt_line(&mut line, details);
    line
}

fn finish_receipt_line(line: &mut String, details: Option<&EntryImageDetails>) {
    line.push('}');
    if let Some(details) = details { append_entry_image_details(line, details); }
    line.push_str("}\n");
}

fn lookup_name(lookup: Option<Lookup>) -> &'static str {
    lookup.map_or("unreached", |lookup| LOOKUPS[lookup as usize].1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn entry_image_ledger_is_exclusive_and_fail_closed() {
        use super::{EntryImageLedger as Ledger, EntryImagePhase as P};
        let mut ledger = Ledger::new();
        ledger.record(P::Decode, 0, 5);
        ledger.record(P::ProofDecode, 5, 3);
        ledger.record(P::ProofCheckInstall, 5, 10);
        let complete = ledger.finish(20, true);
        assert_eq!(complete.counts, [1, 0, 1, 0, 1, 0]);
        assert_eq!(complete.nanos, [5, 0, 7, 0, 3, 0]);
        assert_eq!(complete.residual_ns, Some(5));
        assert_eq!(complete.nanos.iter().sum::<u64>() + complete.residual_ns.unwrap(), complete.total_ns);
        let mut invalid = Ledger::new();
        invalid.record(P::ProofDecode, 0, 3);
        invalid.record(P::ProofCheckInstall, 0, 2);
        assert_eq!(invalid.finish(4, false).residual_ns, None);
        let mut outside = Ledger::new();
        outside.record(P::Decode, 0, 5);
        assert_eq!(outside.finish(4, false).residual_ns, None);
        let mut saturated = Ledger::new();
        saturated.record(P::Decode, 0, u64::MAX);
        assert_eq!(saturated.finish(u64::MAX, false).residual_ns, None);
        assert_eq!(Ledger::new().finish(u64::MAX, false).residual_ns, None);
    }

    #[test]
    fn entry_image_detail_serialization_distinguishes_invalid_and_omitted() {
        use super::{EntryImageDetails, EntryImageLedger as Ledger, EntryImagePhase as P, append_entry_image_details};
        let mut ledger = Ledger::new();
        ledger.record(P::Decode, 0, 5);
        let mut details = EntryImageDetails::default();
        details.loads.push(ledger.finish(8, true));
        let mut line = String::new();
        append_entry_image_details(&mut line, &details);
        assert!(line.contains("\"recording_complete\":true"));
        assert!(line.contains("\"total_ns\":8,\"residual_ns\":3"));
        details.omitted = true;
        let mut line = String::new();
        append_entry_image_details(&mut line, &details);
        assert!(line.contains("\"recording_complete\":false"));
        details.omitted = false;
        details.loads[0].residual_ns = None;
        let mut line = String::new();
        append_entry_image_details(&mut line, &details);
        assert!(line.contains("\"recording_complete\":false"));
        assert!(line.contains("\"residual_ns\":null"));
    }

    // A test-only capture that permits omitted/invalid/active snapshots
    // instead of requiring a successful detail collection.
    fn with_detail_state<T>(operation: impl FnOnce() -> T) -> (T, Option<super::EntryImageDetails>) {
        use super::{ENTRY_IMAGE_DETAILS, EntryImageDetails};
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) { ENTRY_IMAGE_DETAILS.with(|details| drop(details.borrow_mut().take())); }
        }
        let _reset = ENTRY_IMAGE_DETAILS.with(|details| {
            let mut details = details.borrow_mut();
            assert!(details.is_none());
            *details = Some(EntryImageDetails::default());
            Reset
        });
        let result = operation();
        let details = ENTRY_IMAGE_DETAILS.with(|details| details.borrow_mut().take());
        (result, details)
    }

    #[test]
    fn entry_image_detail_cap_omits_65th_without_changing_result() {
        use super::{MAX_ENTRY_IMAGE_DETAILS as CAP, append_entry_image_details, entry_image_load};
        let (_, details) = with_detail_state(|| {
            for index in 0..=CAP {
                assert_eq!(entry_image_load(|| Some(index)), Some(index));
            }
        });
        let details = details.unwrap();
        assert_eq!(CAP, 64);
        assert_eq!(details.loads.len(), CAP);
        assert!(details.omitted && details.active.is_none());
        assert!(details.loads.iter().all(|load| load.accepted && load.residual_ns.is_some()));
        let mut text = String::new();
        append_entry_image_details(&mut text, &details);
        assert!(text.contains("\"recording_complete\":false"));
    }

    #[test]
    fn nested_entry_image_detail_is_invalid_without_changing_results() {
        use super::{append_entry_image_details, entry_image_load};
        let (result, details) = with_detail_state(|| entry_image_load(|| {
            assert_eq!(entry_image_load(|| Some(7)), Some(7));
            Some(8)
        }));
        assert_eq!(result, Some(8));
        let details = details.unwrap();
        assert_eq!(details.loads.len(), 1);
        assert!(details.active.is_none());
        assert!(details.loads[0].accepted);
        assert_eq!(details.loads[0].residual_ns, None);
        let mut text = String::new();
        append_entry_image_details(&mut text, &details);
        assert!(text.contains("\"recording_complete\":false"));
    }

    #[test]
    fn entry_image_detail_unwind_clears_active_scope() {
        use super::{ENTRY_IMAGE_DETAILS, entry_image_load};
        let (_, details) = with_detail_state(|| {
            let fault = std::panic::catch_unwind(|| entry_image_load::<()>(|| panic!("entry detail test")));
            assert!(fault.is_err());
            ENTRY_IMAGE_DETAILS.with(|details| {
                let details = details.borrow();
                let current = details.as_ref().unwrap();
                assert!(current.active.is_none() && current.omitted && current.loads.is_empty());
            });
            assert_eq!(entry_image_load(|| Some(9)), Some(9));
        });
        let details = details.unwrap();
        assert!(details.omitted && details.active.is_none());
        assert_eq!(details.loads.len(), 1);
        assert!(details.loads[0].accepted && details.loads[0].residual_ns.is_some());
    }

    #[test]
    fn entry_image_detail_canceled_active_snapshot_is_incomplete() {
        use super::{ENTRY_IMAGE_DETAILS, append_entry_image_details, capture_entry_image_details, entry_image_load};
        let (result, remaining) = with_detail_state(|| entry_image_load(|| {
            // The same active-state take as write_canceled, without touching
            // process-wide receipt counters, environment, or file output.
            let canceled = ENTRY_IMAGE_DETAILS.with(|details| details.borrow_mut().take()).unwrap();
            assert!(canceled.active.is_some() && canceled.loads.is_empty());
            let mut text = String::new();
            append_entry_image_details(&mut text, &canceled);
            assert!(text.contains("\"recording_complete\":false,\"loads\":[]"));
            Some(11)
        }));
        assert_eq!(result, Some(11));
        assert!(remaining.is_none());
        let (next, loads) = capture_entry_image_details(|| entry_image_load(|| Some(12)));
        assert_eq!(next, Some(12));
        assert_eq!(loads.len(), 1);
        assert!(loads[0].accepted && loads[0].residual_ns.is_some());
    }

    #[test]
    fn disabled_detail_finishes_receipt_with_exact_original_suffix() {
        use super::finish_receipt_line;
        let prefix = "{\"receipt\":\"xsh-prepared-cache\",\"version\":1,\"phases\":{\"decode\":{\"count\":1,\"ns\":2}";
        let mut text = prefix.to_owned();
        finish_receipt_line(&mut text, None);
        assert_eq!(text, [prefix, "}}\n"].concat());
    }

    #[test]
    fn entry_image_detail_disabled_returns_original_result() {
        use super::{ENTRY_IMAGE_DETAILS, EntryImagePhase as P, entry_image_load, entry_image_phase};
        assert!(ENTRY_IMAGE_DETAILS.with(|details| details.borrow().is_none()));
        assert_eq!(entry_image_load(|| entry_image_phase(P::Driver, || Some(37))), Some(37));
        assert_eq!(entry_image_load::<()>(|| None), None);
        assert!(ENTRY_IMAGE_DETAILS.with(|details| details.borrow().is_none()));
    }

    #[test]
    fn variants_index_their_names() {
        for (index, (lookup, _)) in super::LOOKUPS.iter().enumerate() {
            assert_eq!(*lookup as usize, index);
        }
        for (index, (store, _)) in super::STORES.iter().enumerate() {
            assert_eq!(*store as usize, index);
        }
        for (index, (proof, _)) in super::PROOFS.iter().enumerate() {
            assert_eq!(*proof as usize, index);
        }
        for (index, (phase, _)) in super::PHASES.iter().enumerate() {
            assert_eq!(*phase as usize, index);
        }
    }
}
