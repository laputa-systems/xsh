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

pub(crate) fn begin_entry_recording() {
    let requested = std::env::var_os(PREPARED_CACHE_RECEIPT_ENV).is_some();
    ENTRIES.with(|entries| *entries.borrow_mut() = requested.then(Vec::new));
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
    let started = std::time::Instant::now();
    let result = operation();
    let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    PHASE_COUNTS[phase as usize].fetch_add(1, Ordering::Relaxed);
    PHASE_NANOS[phase as usize].fetch_add(elapsed, Ordering::Relaxed);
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
    write_receipt(entries.as_deref().unwrap_or_default(), false);
}

/// Called from a synchronous preparation checkpoint, not a signal handler.
/// Only the CLI runner which requested a receipt owns an active recording.
pub(crate) fn write_canceled() {
    if let Some(entries) = ENTRIES.with(|entries| entries.borrow_mut().take()) {
        write_receipt(&entries, true);
    }
}

fn write_receipt(entries: &[EntryReceipt], canceled: bool) {
    let Some(path) = std::env::var_os(PREPARED_CACHE_RECEIPT_ENV) else { return };
    let line = take_line(std::env::var_os(super::PREPARED_CACHE_ENV).as_deref(), entries, canceled);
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

fn take_line(setting: Option<&std::ffi::OsStr>, entries: &[EntryReceipt], canceled: bool) -> String {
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
    line.push_str("}}\n");
    line
}

fn lookup_name(lookup: Option<Lookup>) -> &'static str {
    lookup.map_or("unreached", |lookup| LOOKUPS[lookup as usize].1)
}

#[cfg(test)]
mod tests {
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
