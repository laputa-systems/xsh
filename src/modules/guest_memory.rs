//! Shared mappings that KVM guest-memory slots keep mapped.
//!
//! A slot registered with `linux.kvm_set_memory` names host pages the kernel
//! reads as guest memory. The registration belongs to the `(vm, slot)` pair:
//! it ends when the slot is deleted, when another mapping replaces it in the
//! same slot, or when its VM descriptor closes. A mapping stays mapped while
//! any registration names it. A mapping whose script handle is dropped
//! while a registration still names it stays alive here until the last
//! registration ends, which unmaps it and releases its live-map entry.

use crate::modules::fs::MappingMemory;
use crate::source::{SourceId, Span};
use std::collections::BTreeMap;
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// Identifies one shared mapping to the registry.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct MappingId(u64);

/// What holds a registration: a KVM VM descriptor or a `darwin` VM handle.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Owner {
    Fd(RawFd),
    /// Built only by the aarch64-darwin `darwin.hv_vm_map` path.
    #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
    Vm(i64),
}

impl Owner {
    fn is_vm(self) -> bool {
        match self {
            Self::Fd(_) => false,
            #[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
            Self::Vm(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Pins {
    count: usize,
    /// How many registrations that name the mapping are `darwin` VM mappings.
    mapped_by_vm: usize,
}

/// The range of one mapping that a slot reads as guest memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Registration {
    pub(crate) mapping: MappingId,
    pub(crate) offset: u64,
    pub(crate) length: u64,
}

/// A fresh identity for one mapped range. Identities are never reused, so a
/// stale registration never names a later mapping.
pub(crate) fn new_mapping_id() -> MappingId {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    MappingId(NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Default)]
struct Registry {
    /// Live guest-memory slots, keyed by the owner and slot number.
    slots: BTreeMap<(Owner, u32), Registration>,
    /// How many live slots name each mapping.
    pins: BTreeMap<MappingId, Pins>,
    /// Mappings whose script handle ended while a slot still named them.
    deferred: BTreeMap<MappingId, MappingMemory>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(Registry::default()));

fn lock() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn zero_span() -> Span {
    Span::new(SourceId::new(0), 0, 0)
}

/// Drops one registration's claim on its mapping. Returns the mapping when
/// this was its last claim and its handle already ended, so the caller unmaps
/// it after releasing the lock.
fn unpin(registry: &mut Registry, mapping: MappingId, owner: Owner) -> Option<MappingMemory> {
    let pins = registry
        .pins
        .get_mut(&mapping)
        .expect("every registration counts against its mapping");
    pins.count -= 1;
    if owner.is_vm() {
        pins.mapped_by_vm -= 1;
    }
    if pins.count > 0 {
        return None;
    }
    registry.pins.remove(&mapping);
    registry.deferred.remove(&mapping)
}

fn unmap(memory: MappingMemory) {
    let mut memory = memory;
    let _ = memory.unmap(zero_span());
}

/// Records that `(vm, slot)` reads `offset..offset + length` of the mapping.
/// A registration the slot already held ends first, releasing its claim on
/// the previous mapping.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64"), test))]
pub(crate) fn register_slot(owner: Owner, slot: u32, mapping: MappingId, offset: u64, length: u64) {
    debug_assert!(offset.checked_add(length).is_some(), "a guest-memory range cannot overflow");
    let mapped_by_vm = owner.is_vm();
    let released = {
        let mut registry = lock();
        let released = match registry.slots.remove(&(owner, slot)) {
            Some(previous) => unpin(&mut registry, previous.mapping, owner),
            None => None,
        };
        registry
            .slots
            .insert((owner, slot), Registration { mapping, offset, length });
        let pins = registry.pins.entry(mapping).or_default();
        pins.count += 1;
        if mapped_by_vm {
            pins.mapped_by_vm += 1;
        }
        released
    };
    if let Some(memory) = released {
        unmap(memory);
    }
}

/// Ends the registration of `(owner, slot)` after the kernel or the module released it.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64"), test))]
pub(crate) fn drop_slot(owner: Owner, slot: u32) {
    let released = {
        let mut registry = lock();
        registry
            .slots
            .remove(&(owner, slot))
            .and_then(|previous| unpin(&mut registry, previous.mapping, owner))
    };
    if let Some(memory) = released {
        unmap(memory);
    }
}

/// Ends every registration of a VM after its descriptor closed or the VM was
/// destroyed. A mapping whose handle already ended and whose last registration
/// this was unmaps.
pub(crate) fn close_vm(owner: Owner) {
    let released = {
        let mut registry = lock();
        let slots: Vec<(Owner, u32)> = registry
            .slots
            .range((owner, u32::MIN)..)
            .take_while(|((holder, _), _)| *holder == owner)
            .map(|(key, _)| *key)
            .collect();
        let mut released = Vec::new();
        for key in slots {
            if let Some(previous) = registry.slots.remove(&key)
                && let Some(memory) = unpin(&mut registry, previous.mapping, owner)
            {
                released.push(memory);
            }
        }
        released
    };
    for memory in released {
        unmap(memory);
    }
}

/// Whether any live slot names the mapping.
pub(crate) fn is_pinned(mapping: MappingId) -> bool {
    lock().pins.contains_key(&mapping)
}

/// Whether any live registration that names the mapping is a `darwin` VM mapping.
pub(crate) fn mapped_by_vm(mapping: MappingId) -> bool {
    lock().pins.get(&mapping).is_some_and(|pins| pins.mapped_by_vm > 0)
}

/// Keeps the memory of a mapping whose handle ended while a slot still names
/// it. Returns the memory when no slot names it, so the caller unmaps it.
pub(crate) fn defer_if_pinned(mapping: MappingId, memory: MappingMemory) -> Option<MappingMemory> {
    let mut registry = lock();
    if registry.pins.contains_key(&mapping) {
        registry.deferred.insert(mapping, memory);
        None
    } else {
        Some(memory)
    }
}

/// Serializes tests that register slots in the process-wide registry.
#[cfg(test)]
pub(crate) fn test_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{Owner, Registration, close_vm, drop_slot, is_pinned, mapped_by_vm, new_mapping_id, register_slot, test_lock};
    use crate::modules::fs::{SharedMapping, map_shared, truncate_checked};
    use crate::source::{SourceId, Span};
    use std::fs::{File, OpenOptions};

    const CLOSE_ERROR: &str = "the mapping holds guest memory registered by a KVM slot";

    fn test_span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    fn mapped(directory: &tempfile::TempDir, name: &str, length: u64) -> (File, SharedMapping) {
        let path = directory.path().join(name);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
            .unwrap();
        file.set_len(length).unwrap();
        let mapping = map_shared(&file, length, test_span()).unwrap();
        (file, mapping)
    }

    fn close_error(mapping: &mut SharedMapping) -> String {
        let error = mapping.close(test_span()).unwrap_err();
        assert_eq!(error.variant, "fs-map");
        error.message.clone()
    }

    #[test]
    fn a_slot_records_its_mapping_range_and_replacement_replaces_it() {
        let _guard = test_lock();
        let first = new_mapping_id();
        let second = new_mapping_id();
        register_slot(Owner::Fd(20), 1, first, 4096, 8192);
        assert_eq!(
            super::lock().slots.get(&(Owner::Fd(20), 1)).copied(),
            Some(Registration { mapping: first, offset: 4096, length: 8192 }),
        );
        register_slot(Owner::Fd(20), 1, second, 0, 4096);
        assert_eq!(
            super::lock().slots.get(&(Owner::Fd(20), 1)).copied(),
            Some(Registration { mapping: second, offset: 0, length: 4096 }),
        );
        drop_slot(Owner::Fd(20), 1);
        assert!(super::lock().slots.get(&(Owner::Fd(20), 1)).is_none());
    }

    #[test]
    fn a_registered_mapping_closes_only_after_its_slot_is_deleted() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (_file, mut mapping) = mapped(&directory, "delete", 8192);
        let id = mapping.id();
        register_slot(Owner::Fd(9), 0, id, 0, 8192);
        assert!(is_pinned(id));
        assert_eq!(close_error(&mut mapping), CLOSE_ERROR);
        drop_slot(Owner::Fd(9), 0);
        assert!(!is_pinned(id));
        mapping.close(test_span()).unwrap();
    }

    #[test]
    fn closing_the_vm_descriptor_ends_every_slot_it_registered() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (_file, mut mapping) = mapped(&directory, "vm-close", 16);
        let (_other_file, mut other) = mapped(&directory, "other-vm", 16);
        register_slot(Owner::Fd(11), 0, mapping.id(), 0, 16);
        register_slot(Owner::Fd(11), 2, mapping.id(), 4, 8);
        register_slot(Owner::Fd(12), 0, other.id(), 0, 16);
        assert_eq!(close_error(&mut mapping), CLOSE_ERROR);
        close_vm(Owner::Fd(11));
        assert!(!is_pinned(mapping.id()));
        assert!(is_pinned(other.id()));
        mapping.close(test_span()).unwrap();
        assert_eq!(close_error(&mut other), CLOSE_ERROR);
        close_vm(Owner::Fd(12));
        other.close(test_span()).unwrap();
    }

    #[test]
    fn replacing_a_slot_releases_the_mapping_it_named_before() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (first_file, mut first) = mapped(&directory, "first", 16);
        let (_second_file, mut second) = mapped(&directory, "second", 16);
        register_slot(Owner::Fd(3), 0, first.id(), 0, 16);
        register_slot(Owner::Fd(3), 0, second.id(), 0, 16);
        assert!(!is_pinned(first.id()));
        assert!(is_pinned(second.id()));
        first.close(test_span()).unwrap();
        assert_eq!(close_error(&mut second), CLOSE_ERROR);
        drop_slot(Owner::Fd(3), 0);
        second.close(test_span()).unwrap();
        truncate_checked(&first_file, 8, "fs-file", test_span()).unwrap();
    }

    #[test]
    fn a_mapping_stays_pinned_until_the_last_of_its_slots_ends() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (_file, mut mapping) = mapped(&directory, "two-slots", 16);
        register_slot(Owner::Fd(5), 0, mapping.id(), 0, 16);
        register_slot(Owner::Fd(5), 1, mapping.id(), 0, 8);
        drop_slot(Owner::Fd(5), 0);
        assert!(is_pinned(mapping.id()));
        assert_eq!(close_error(&mut mapping), CLOSE_ERROR);
        drop_slot(Owner::Fd(5), 1);
        assert!(!is_pinned(mapping.id()));
        mapping.close(test_span()).unwrap();
    }

    #[test]
    fn dropping_a_pinned_handle_defers_unmap_until_the_last_slot_ends() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (file, mapping) = mapped(&directory, "deferred", 16);
        let id = mapping.id();
        register_slot(Owner::Fd(7), 0, id, 0, 16);
        register_slot(Owner::Fd(7), 1, id, 0, 8);
        drop(mapping);
        assert!(is_pinned(id));
        let error = truncate_checked(&file, 8, "fs-file", test_span()).unwrap_err();
        assert_eq!(error.message, "cannot truncate a file below a live shared mapping of it");
        drop_slot(Owner::Fd(7), 0);
        assert!(is_pinned(id));
        assert!(truncate_checked(&file, 8, "fs-file", test_span()).is_err());
        drop_slot(Owner::Fd(7), 1);
        assert!(!is_pinned(id));
        truncate_checked(&file, 8, "fs-file", test_span()).unwrap();
    }

    #[test]
    fn mixed_vm_and_descriptor_slots_keep_distinct_mapping_claims() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (file, mapping) = mapped(&directory, "mixed-owners", 16);
        let id = mapping.id();
        let fd = Owner::Fd(31);
        let vm = Owner::Vm(31);
        register_slot(fd, 0, id, 0, 16);
        assert!(is_pinned(id));
        assert!(!mapped_by_vm(id));
        register_slot(vm, 0, id, 0, 16);
        register_slot(vm, 1, id, 0, 8);
        assert!(mapped_by_vm(id));

        drop(mapping);
        drop_slot(vm, 0);
        assert!(mapped_by_vm(id));
        assert!(truncate_checked(&file, 8, "fs-file", test_span()).is_err());
        close_vm(vm);
        assert!(is_pinned(id));
        assert!(!mapped_by_vm(id));
        assert!(truncate_checked(&file, 8, "fs-file", test_span()).is_err());
        close_vm(fd);
        assert!(!is_pinned(id));
        assert!(!mapped_by_vm(id));
        truncate_checked(&file, 8, "fs-file", test_span()).unwrap();
    }

    #[test]
    fn replacing_or_closing_a_slot_unmaps_a_deferred_mapping() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (first_file, first) = mapped(&directory, "deferred-replace", 16);
        let (_second_file, second) = mapped(&directory, "replacement", 16);
        let first_id = first.id();
        register_slot(Owner::Fd(4), 0, first_id, 0, 16);
        drop(first);
        register_slot(Owner::Fd(4), 0, second.id(), 0, 16);
        assert!(!is_pinned(first_id));
        truncate_checked(&first_file, 8, "fs-file", test_span()).unwrap();

        let (_third_file, third) = mapped(&directory, "deferred-close", 16);
        let third_id = third.id();
        register_slot(Owner::Fd(8), 0, third_id, 0, 16);
        drop(third);
        close_vm(Owner::Fd(8));
        assert!(!is_pinned(third_id));
    }

    #[test]
    fn closing_an_unregistered_mapping_is_unchanged() {
        let _guard = test_lock();
        let directory = tempfile::tempdir().unwrap();
        let (file, mut mapping) = mapped(&directory, "plain", 16);
        assert!(truncate_checked(&file, 8, "fs-file", test_span()).is_err());
        mapping.close(test_span()).unwrap();
        truncate_checked(&file, 8, "fs-file", test_span()).unwrap();
    }

    #[test]
    fn dropping_an_unregistered_mapping_unmaps_it() {
        let directory = tempfile::tempdir().unwrap();
        let (file, mapping) = mapped(&directory, "not-pinned", 16);
        assert!(!is_pinned(mapping.id()));
        drop(mapping);
        truncate_checked(&file, 8, "fs-file", test_span()).unwrap();
    }

    #[test]
    fn ids_are_never_reused() {
        assert_ne!(new_mapping_id(), new_mapping_id());
    }
}
