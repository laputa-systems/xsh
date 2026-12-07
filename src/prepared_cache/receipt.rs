use rustix::fs::{FileType, Mode, OFlags};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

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

const LOOKUPS: [(Lookup, &str); 5] = [
    (Lookup::Disabled, "disabled"),
    (Lookup::Hit, "hit"),
    (Lookup::HitChecked, "hit_checked"),
    (Lookup::Miss, "miss"),
    (Lookup::Rejected, "rejected"),
];
const STORES: [(Store, &str); 4] =
    [(Store::Unattempted, "none"), (Store::Stored, "stored"), (Store::Failed, "store_failed"), (Store::Declined, "store_declined")];
const UNREACHED: u8 = u8::MAX;

static ENTRY_LOOKUP: AtomicU8 = AtomicU8::new(UNREACHED);
static ENTRY_STORE: AtomicU8 = AtomicU8::new(UNREACHED);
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

pub(crate) fn entry(lookup: Lookup, store: Store) {
    ENTRY_LOOKUP.store(lookup as u8, Ordering::Relaxed);
    ENTRY_STORE.store(store as u8, Ordering::Relaxed);
}

pub(crate) fn entry_store(store: Store) {
    ENTRY_STORE.store(store as u8, Ordering::Relaxed);
}

pub(crate) fn module(lookup: Lookup, store: Store) {
    MODULE_LOOKUPS[lookup as usize].fetch_add(1, Ordering::Relaxed);
    MODULE_STORES[store as usize].fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn write_if_requested() {
    let Some(path) = std::env::var_os(PREPARED_CACHE_RECEIPT_ENV) else { return };
    let line = take_line(std::env::var_os(super::PREPARED_CACHE_ENV).as_deref());
    let path = Path::new(&path);
    if !path.is_absolute() || inside_cache_directory(path) {
        return;
    }
    let Ok(file) = rustix::fs::open(
        path,
        OFlags::WRONLY | OFlags::APPEND | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC,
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

fn take_line(setting: Option<&std::ffi::OsStr>) -> String {
    let policy = match setting {
        None => "default",
        Some(value) if Path::new(value).is_absolute() => "directory",
        Some(_) => "off",
    };
    let lookup = LOOKUPS.get(usize::from(ENTRY_LOOKUP.swap(UNREACHED, Ordering::Relaxed))).map_or("unreached", |(_, name)| *name);
    let store = STORES.get(usize::from(ENTRY_STORE.swap(UNREACHED, Ordering::Relaxed))).map_or("unreached", |(_, name)| *name);
    let mut line = format!(
        "{{\"receipt\":\"xsh-prepared-cache\",\"version\":1,\"pid\":{},\"policy\":\"{policy}\",\"entry\":{{\"lookup\":\"{lookup}\",\"store\":\"{store}\"}},\"modules\":{{",
        std::process::id(),
    );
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
    line.push_str("}}\n");
    line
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
    }
}
