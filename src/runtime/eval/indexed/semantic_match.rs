//! Whether a runtime value fits a semantic type without materializing it.
//!
//! `Type` trees cost a map node and a box per nested child; a ground check
//! that materializes each type it sees pays that once per distinct type. This
//! walk reads the same type from the semantic pool and answers the same
//! question for the tags it covers. Any tag or limit it does not cover is
//! reported as `None` so the caller takes the materializing path and its
//! exact rules and errors.

use super::semantic::{SemanticPools, TypeTag};
use super::{IrVerifyError, TypeId};
use super::super::lowered_run::CheckedRecord;
use crate::runtime::eval::type_view::ValueView;
use crate::runtime::eval::{LoweredValue, RecordFieldLookup};
use crate::runtime::value::Value;
use crate::sema::types::{CallableKind, Type};
use crate::sema::validated::{IntRange, Validation};
use crate::symbol::{Name, Symbol};
use std::cell::Cell;
use std::sync::Arc;

const MAX_TYPE_DEPTH: usize = crate::sema::constraints::MAX_TYPE_DEPTH;
const MAX_TYPE_SIZE: usize = crate::sema::constraints::MAX_TYPE_SIZE;

/// Shared containers shorter than this are cheaper to check again than to
/// remember.
const ACCEPTED_SEMANTIC_MIN_LEN: usize = 8;
const ACCEPTED_SEMANTIC_CONTAINERS: usize = 256;
const ACCEPTED_SEMANTIC_SETS: usize = 64;
const ACCEPTED_SEMANTIC_WAYS: usize = ACCEPTED_SEMANTIC_CONTAINERS / ACCEPTED_SEMANTIC_SETS;

/// A shared container that matched a semantic type. The weak reference pins
/// its address and makes every write move it, so a remembered address names
/// the contents that were checked, and the pool identity keeps type ids of
/// another program from naming them.
///
/// A write that stayed in place drops the entry before `Arc::make_mut` and
/// records it again at the container's address with the one changed item in
/// `pending`; the next check validates that item before trusting the entry.
struct AcceptedSemanticContainer {
    container: CheckedRecord,
    store: u64,
    ty: TypeId,
    pending: PendingCheck,
}

/// The unvalidated part of a restored accepted entry. `Clean` entries were
/// proven by a full walk at this address; `Dirty` entries have more than one
/// unvalidated change and fall back to a full walk.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime::eval) enum PendingCheck {
    Clean,
    Index(usize),
    Key(crate::map_key::MapKey),
    Dirty,
}

impl PendingCheck {
    /// Combines a change an entry was already carrying with the change a new
    /// write made. One changed position can be re-validated on the next check;
    /// two distinct changes fall back to a full walk.
    pub(in crate::runtime::eval) fn merge(self, next: PendingCheck) -> PendingCheck {
        match (self, next) {
            (PendingCheck::Clean, next) => next,
            (PendingCheck::Index(left), PendingCheck::Index(right)) if left == right => PendingCheck::Index(left),
            (PendingCheck::Key(left), PendingCheck::Key(right)) if left == right => PendingCheck::Key(left),
            _ => PendingCheck::Dirty,
        }
    }
}

impl AcceptedSemanticContainer {
    fn address(&self) -> usize {
        self.container.address()
    }
}

struct AcceptedSemanticTable {
    entries: [Option<AcceptedSemanticContainer>; ACCEPTED_SEMANTIC_CONTAINERS],
    next: [u8; ACCEPTED_SEMANTIC_SETS],
}

thread_local! {
    static SEMANTIC_ACCEPTED: std::cell::RefCell<AcceptedSemanticTable> =
        const { std::cell::RefCell::new(AcceptedSemanticTable {
            entries: [const { None }; ACCEPTED_SEMANTIC_CONTAINERS],
            next: [0; ACCEPTED_SEMANTIC_SETS],
        }) };
}

fn accepted_set(address: usize) -> usize {
    super::super::allocation_slot(address, ACCEPTED_SEMANTIC_SETS) * ACCEPTED_SEMANTIC_WAYS
}

fn container_was_accepted(store: u64, ty: TypeId, address: usize) -> bool {
    accepted_pending(store, ty, address) == Some(PendingCheck::Clean)
}

fn accepted_pending(store: u64, ty: TypeId, address: usize) -> Option<PendingCheck> {
    let base = accepted_set(address);
    SEMANTIC_ACCEPTED.with_borrow(|table| table.entries[base..base + ACCEPTED_SEMANTIC_WAYS]
        .iter()
        .flatten()
        .find(|entry| entry.address() == address && entry.store == store && entry.ty == ty)
        .map(|entry| entry.pending.clone()))
}

fn clear_accepted_pending(store: u64, ty: TypeId, address: usize) {
    let base = accepted_set(address);
    SEMANTIC_ACCEPTED.with_borrow_mut(|table| {
        if let Some(entry) = table.entries[base..base + ACCEPTED_SEMANTIC_WAYS]
            .iter_mut()
            .flatten()
            .find(|entry| entry.address() == address && entry.store == store && entry.ty == ty)
        {
            entry.pending = PendingCheck::Clean;
        }
    });
}

fn remove_accepted(store: u64, ty: TypeId, address: usize) {
    let base = accepted_set(address);
    SEMANTIC_ACCEPTED.with_borrow_mut(|table| {
        if let Some(slot) = table.entries[base..base + ACCEPTED_SEMANTIC_WAYS]
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|entry| entry.address() == address && entry.store == store && entry.ty == ty))
        {
            *slot = None;
        }
    });
}

/// Gives up the semantic accepted entries that name the container at `address`
/// and returns them with their unvalidated change. A write must drop these
/// weak entries or `Arc::make_mut` copies the container; the caller restores
/// them at the container's new address and the next check validates the one
/// item the write changed.
pub(in crate::runtime::eval) fn take_accepted(address: usize) -> Vec<(u64, TypeId, PendingCheck)> {
    let base = accepted_set(address);
    let mut removed = Vec::new();
    SEMANTIC_ACCEPTED.with_borrow_mut(|table| {
        for slot in table.entries[base..base + ACCEPTED_SEMANTIC_WAYS].iter_mut() {
            if slot.as_ref().is_some_and(|entry| entry.address() == address) {
                let entry = slot.take().expect("accepted entry is present");
                removed.push((entry.store, entry.ty, entry.pending));
            }
        }
    });
    removed
}

pub(in crate::runtime::eval) fn remember_accepted(store: u64, ty: TypeId, address: usize, container: CheckedRecord) {
    remember_entry(store, ty, address, container, PendingCheck::Clean);
}

/// Records an accepted entry again after a write that kept the container
/// fitting its type, marking the one changed item the next check validates.
pub(in crate::runtime::eval) fn remember_restored(
    store: u64, ty: TypeId, address: usize, container: CheckedRecord, pending: PendingCheck,
) {
    remember_entry(store, ty, address, container, pending);
}

fn remember_entry(store: u64, ty: TypeId, address: usize, container: CheckedRecord, pending: PendingCheck) {
    let base = accepted_set(address);
    SEMANTIC_ACCEPTED.with_borrow_mut(|table| {
        let AcceptedSemanticTable { entries, next } = table;
        let set = &mut entries[base..base + ACCEPTED_SEMANTIC_WAYS];
        let way = if let Some(way) = set.iter().position(|slot| slot.as_ref().is_some_and(|known| known.address() == address && known.store == store && known.ty == ty)) {
            way
        } else if let Some(free) = set.iter().position(Option::is_none) {
            free
        } else {
            let way = usize::from(next[base / ACCEPTED_SEMANTIC_WAYS]) % ACCEPTED_SEMANTIC_WAYS;
            next[base / ACCEPTED_SEMANTIC_WAYS] = ((way + 1) % ACCEPTED_SEMANTIC_WAYS) as u8;
            way
        };
        set[way] = Some(AcceptedSemanticContainer { container, store, ty, pending });
    });
}

/// Remembers the shared containers that a materialized check proved fit the
/// semantic type `id`. The semantic walk reports `None` once a value exceeds
/// its work limit, and a list longer than that limit never reaches the
/// remember at the end of its branch; recording the containers the
/// materialized check proved keeps the next check from walking them again.
pub(in crate::runtime::eval) fn remember_accepted_value(value: ValueView<'_>, semantic: &SemanticPools, id: TypeId) {
    let store = semantic.identity();
    remember_accepted_value_at(value, semantic, id, store, 0);
}

fn remember_accepted_value_at(value: ValueView<'_>, semantic: &SemanticPools, id: TypeId, store: u64, depth: usize) {
    if depth > MAX_TYPE_DEPTH { return; }
    let Ok(tag) = semantic.type_tag(id) else { return; };
    match tag {
        TypeTag::List => {
            if let ValueView::Lowered(LoweredValue::SharedList(items)) = value
                && items.len() >= ACCEPTED_SEMANTIC_MIN_LEN
            {
                remember_accepted(store, id, Arc::as_ptr(items) as usize, CheckedRecord::List(Arc::downgrade(items)));
            }
        }
        TypeTag::Map => {
            // A lone map stays uncached: a weak reference would make
            // `Arc::make_mut` clone it on the next write.
            if let ValueView::Lowered(LoweredValue::Map(entries)) = value
                && Arc::strong_count(entries) > 1
                && entries.len() >= ACCEPTED_SEMANTIC_MIN_LEN
            {
                remember_accepted(store, id, Arc::as_ptr(entries) as usize, CheckedRecord::Map(Arc::downgrade(entries)));
            }
        }
        TypeTag::Record => {
            if let ValueView::Lowered(LoweredValue::RecordVec(fields)) = value
                && Arc::strong_count(fields) > 1
                && fields.len() >= ACCEPTED_SEMANTIC_MIN_LEN
            {
                remember_accepted(store, id, Arc::as_ptr(fields) as *const (Name, LoweredValue) as usize, CheckedRecord::Indexed(Arc::downgrade(fields)));
            }
            let Ok((names, types)) = semantic.record_fields(id) else { return; };
            if let ValueView::Lowered(LoweredValue::RecordVec(fields)) = value {
                let lookup = RecordFieldLookup::new(fields);
                for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
                    let (Some(child), Some(field)) = (TypeId::from_raw(raw), lookup.get(name)) else { continue; };
                    remember_accepted_value_at(ValueView::Lowered(field), semantic, child, store, depth + 1);
                }
                return;
            }
            for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
                let (Some(child), Some(field)) = (TypeId::from_raw(raw), value.field(name)) else { continue; };
                remember_accepted_value_at(field, semantic, child, store, depth + 1);
            }
        }
        TypeTag::Optional => {
            if matches!(value, ValueView::Lowered(LoweredValue::Null) | ValueView::Runtime(Value::Null)) { return; }
            if let Ok(data) = semantic.type_payload(id)
                && let Some(child) = TypeId::from_raw(data.lhs)
            {
                remember_accepted_value_at(value, semantic, child, store, depth + 1);
            }
        }
        TypeTag::Result => {
            if let Ok(data) = semantic.type_payload(id)
                && let Some((success, inner)) = value.result()
            {
                let raw = if success { data.lhs } else { data.rhs };
                if let Some(child) = TypeId::from_raw(raw) {
                    remember_accepted_value_at(inner, semantic, child, store, depth + 1);
                }
            }
        }
        TypeTag::Validated | TypeTag::Nominal | TypeTag::Bounded => {
            if let Ok(data) = semantic.type_payload(id)
                && let Some(child) = TypeId::from_raw(data.lhs)
            {
                remember_accepted_value_at(value, semantic, child, store, depth + 1);
            }
        }
        _ => {}
    }
}

struct SemanticFit<'a> {
    semantic: &'a SemanticPools,
    unsupported: Cell<bool>,
    work: Cell<usize>,
}

/// Whether `value` fits the semantic type `id`, or `None` when the type uses
/// a tag or a limit this walk does not cover.
pub(in crate::runtime::eval) fn value_fits_semantic_type(
    value: ValueView<'_>,
    semantic: &SemanticPools,
    id: TypeId,
) -> Result<Option<bool>, IrVerifyError> {
    let fit = SemanticFit { semantic, unsupported: Cell::new(false), work: Cell::new(0) };
    let accepted = fit.fits(value, id, 0)?;
    if fit.unsupported.get() {
        return Ok(None);
    }
    Ok(Some(accepted))
}

impl SemanticFit<'_> {
    fn unsupported(&self) -> bool {
        self.unsupported.set(true);
        false
    }

    fn child(&self, raw: u32) -> Result<TypeId, IrVerifyError> {
        TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("type child id is invalid"))
    }

    fn fits(&self, value: ValueView<'_>, id: TypeId, depth: usize) -> Result<bool, IrVerifyError> {
        let work = self.work.get() + 1;
        if depth > MAX_TYPE_DEPTH || work > MAX_TYPE_SIZE {
            return Ok(self.unsupported());
        }
        self.work.set(work);
        let tag = self.semantic.type_tag(id)?;
        if matches!(value, ValueView::Key(_))
            && !matches!(
                tag,
                TypeTag::Str
                    | TypeTag::Int
                    | TypeTag::UInt
                    | TypeTag::Bool
                    | TypeTag::Bytes
                    | TypeTag::Path
                    | TypeTag::Duration
                    | TypeTag::Any
            )
        {
            return Ok(false);
        }
        let data = self.semantic.type_payload(id)?;
        match tag {
            TypeTag::Any => Ok(true),
            TypeTag::UInt => Ok(value.integer().is_some_and(|found| found >= 0)),
            TypeTag::Null => Ok(value.scalar_type() == Some(Type::Null)),
            TypeTag::Bool => Ok(value.scalar_type() == Some(Type::Bool)),
            TypeTag::Int => Ok(value.scalar_type() == Some(Type::Int)),
            TypeTag::Float => Ok(value.scalar_type() == Some(Type::Float)),
            TypeTag::Duration => Ok(value.scalar_type() == Some(Type::Duration)),
            TypeTag::Str => Ok(value.scalar_type() == Some(Type::Str)),
            TypeTag::Bytes => Ok(value.scalar_type() == Some(Type::Bytes)),
            TypeTag::Digest => Ok(value.scalar_type() == Some(Type::Digest)),
            TypeTag::FsTree => Ok(value.scalar_type() == Some(Type::FsTree)),
            TypeTag::Regex => Ok(value.scalar_type() == Some(Type::Regex)),
            TypeTag::Path => Ok(value.scalar_type() == Some(Type::Path)),
            TypeTag::Status => Ok(value.scalar_type() == Some(Type::Status)),
            TypeTag::ProcessError => Ok(value.scalar_type() == Some(Type::ProcessError)),
            TypeTag::Command => Ok(value.scalar_type() == Some(Type::Command)),
            TypeTag::ProcessHandle => Ok(value.scalar_type() == Some(Type::ProcessHandle)),
            TypeTag::NetJob => Ok(value.scalar_type() == Some(Type::NetJob)),
            TypeTag::FsRoot => Ok(value.scalar_type() == Some(Type::FsRoot)),
            TypeTag::FsFile => Ok(value.scalar_type() == Some(Type::FsFile)),
            TypeTag::SharedMap => Ok(value.scalar_type() == Some(Type::SharedMap)),
            TypeTag::FsLock => Ok(value.scalar_type() == Some(Type::FsLock)),
            TypeTag::SshSession => Ok(value.scalar_type() == Some(Type::SshSession)),
            TypeTag::SqliteDb => Ok(value.scalar_type() == Some(Type::SqliteDb)),
            TypeTag::TcpListener => Ok(value.scalar_type() == Some(Type::TcpListener)),
            TypeTag::TcpConnection => Ok(value.scalar_type() == Some(Type::TcpConnection)),
            TypeTag::UdpSocket => Ok(value.scalar_type() == Some(Type::UdpSocket)),
            TypeTag::HttpStream => Ok(value.scalar_type() == Some(Type::HttpStream)),
            TypeTag::Http2Connection => Ok(value.scalar_type() == Some(Type::Http2Connection)),
            TypeTag::Unit => Ok(value.scalar_type() == Some(Type::Unit)),
            TypeTag::Tag => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.scalar_type() == Some(Type::Tag(name)))
            }
            TypeTag::Function => {
                let Some(kind) = CallableKind::from_encoded(data.lhs) else {
                    return Err(IrVerifyError::new("function kind is invalid"));
                };
                Ok(value.scalar_type() == Some(Type::Function(kind)))
            }
            TypeTag::Error => Ok(matches!(value.scalar_type(), Some(Type::Error | Type::ProcessError))),
            TypeTag::ErrorFamily => {
                let family = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.error().is_some_and(|error| {
                    crate::runtime::value::error_family_matches(error.family_identity(), family)
                }))
            }
            TypeTag::ErrorVariant => {
                let family = Name::from_symbol(Symbol::from_raw(data.lhs));
                let variant = Name::from_symbol(Symbol::from_raw(data.rhs));
                Ok(value.error().is_some_and(|error| {
                    crate::runtime::value::error_family_matches(error.family_identity(), family)
                        && error.variant_name() == variant
                }))
            }
            TypeTag::ErrorFacet => {
                let facet = Name::from_symbol(Symbol::from_raw(data.lhs));
                Ok(value.error().is_some_and(|error| {
                    facet.with_str(|facet| error.facets.iter().any(|value| value == facet))
                }))
            }
            TypeTag::EnvPathList => Ok(value.environment_path_snapshot().is_some()),
            TypeTag::ErasedRecord => Ok(value.is_record()),
            TypeTag::DynamicModule => Ok(value.module_len().is_some()),
            TypeTag::Module | TypeTag::ExactModule => Ok(self.unsupported()),
            TypeTag::List => {
                let item = self.child(data.lhs)?;
                match value {
                    ValueView::Lowered(LoweredValue::DenseList(dense)) => {
                        if dense.has_int()
                            && !self.fits(ValueView::Lowered(&LoweredValue::Int(0)), item, depth + 1)?
                        {
                            return Ok(false);
                        }
                        if dense.has_null()
                            && !self.fits(ValueView::Lowered(&LoweredValue::Null), item, depth + 1)?
                        {
                            return Ok(false);
                        }
                        if dense.has_bool()
                            && !self.fits(ValueView::Lowered(&LoweredValue::Bool(true)), item, depth + 1)?
                        {
                            return Ok(false);
                        }
                        Ok(true)
                    }
                    ValueView::Lowered(LoweredValue::SharedList(items)) => {
                        // A list inside a shared record still has one owner of
                        // its own, so any list here is cacheable; the shared
                        // record's clone shares it before a write can happen.
                        let long = items.len() >= ACCEPTED_SEMANTIC_MIN_LEN;
                        let address = Arc::as_ptr(items) as usize;
                        let store = self.semantic.identity();
                        if long && let Some(accepted) = self.accepted_list(items, item, store, id, address, depth)? {
                            return Ok(accepted);
                        }
                        for element in items.iter() {
                            if !self.element_fits(ValueView::Lowered(element), item, depth + 1)? {
                                return Ok(false);
                            }
                        }
                        if long {
                            remember_accepted(store, id, address, CheckedRecord::List(Arc::downgrade(items)));
                        }
                        Ok(true)
                    }
                    ValueView::Lowered(LoweredValue::List(items)) => {
                        for element in items.iter() {
                            if !self.element_fits(ValueView::Lowered(element), item, depth + 1)? {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    ValueView::Lowered(LoweredValue::EnvPathList(paths))
                    | ValueView::Runtime(Value::EnvPathList(paths)) => {
                        for path in paths.entries() {
                            if !self.fits(ValueView::Path(&path.bytes), item, depth + 1)? {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    ValueView::Runtime(Value::List(items)) => {
                        for element in items {
                            if !self.fits(ValueView::Runtime(element), item, depth + 1)? {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    _ => Ok(false),
                }
            }
            TypeTag::Map => {
                let key = self.child(data.lhs)?;
                let item = self.child(data.rhs)?;
                if value.map_fields() {
                    if self.semantic.type_tag(key)? != TypeTag::Str {
                        return Ok(false);
                    }
                    match value {
                        ValueView::Runtime(Value::Record(fields)) => {
                            for field in fields.values() {
                                if !self.element_fits(ValueView::Runtime(field), item, depth + 1)? {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        }
                        ValueView::Lowered(LoweredValue::Record(fields)) => {
                            for field in fields.values() {
                                if !self.element_fits(ValueView::Lowered(field), item, depth + 1)? {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        }
                        ValueView::Lowered(LoweredValue::RecordVec(fields)) => {
                            for (_, field) in fields.iter() {
                                if !self.element_fits(ValueView::Lowered(field), item, depth + 1)? {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        }
                        _ => Ok(false),
                    }
                } else {
                    match value {
                        ValueView::Lowered(LoweredValue::Map(entries)) => {
                            // A lone map stays uncached: a weak reference would make
                            // `Arc::make_mut` clone it on the next write.
                            let remember = Arc::strong_count(entries) > 1 && entries.len() >= ACCEPTED_SEMANTIC_MIN_LEN;
                            let address = Arc::as_ptr(entries) as usize;
                            let store = self.semantic.identity();
                            if remember && let Some(accepted) = self.accepted_map(entries, key, item, store, id, address, depth)? {
                                return Ok(accepted);
                            }
                            for (found, entry) in entries.iter() {
                                if !self.fits(ValueView::Key(found.as_ref()), key, depth + 1)?
                                    || !self.element_fits(ValueView::Lowered(entry), item, depth + 1)?
                                {
                                    return Ok(false);
                                }
                            }
                            if remember {
                                remember_accepted(store, id, address, CheckedRecord::Map(Arc::downgrade(entries)));
                            }
                            Ok(true)
                        }
                        ValueView::Runtime(Value::Map(entries)) => {
                            for (found, entry) in entries.iter() {
                                if !self.fits(ValueView::Key(found.as_ref()), key, depth + 1)?
                                    || !self.fits(ValueView::Runtime(entry), item, depth + 1)?
                                {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        }
                        ValueView::Map(entries) => {
                            for (found, entry) in entries.iter() {
                                if !self.fits(ValueView::Key(found.as_ref()), key, depth + 1)?
                                    || !self.element_fits(ValueView::Lowered(entry), item, depth + 1)?
                                {
                                    return Ok(false);
                                }
                            }
                            Ok(true)
                        }
                        ValueView::EmptyMap => Ok(true),
                        ValueView::Runtime(Value::FsEntry(_)) | ValueView::Lowered(LoweredValue::FsEntry(_)) => Ok(false),
                        _ => Ok(false),
                    }
                }
            }
            TypeTag::Set => {
                let item = self.child(data.lhs)?;
                let Some(items) = value.set() else { return Ok(false); };
                for key in items {
                    if !self.fits(ValueView::Key(key.as_ref()), item, depth + 1)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            TypeTag::Stream => Ok(value.stream().is_some()),
            TypeTag::Record => {
                let (names, types) = self.semantic.record_fields(id)?;
                if !value.is_record() {
                    return Ok(false);
                }
                let shared = match value {
                    ValueView::Lowered(LoweredValue::RecordVec(fields))
                        if fields.len() >= ACCEPTED_SEMANTIC_MIN_LEN
                            && Arc::strong_count(fields) > 1 =>
                    {
                        let address = Arc::as_ptr(fields) as *const (Name, LoweredValue) as usize;
                        let store = self.semantic.identity();
                        if container_was_accepted(store, id, address) {
                            return Ok(true);
                        }
                        Some((fields, address, store))
                    }
                    _ => None,
                };
                let remember = |shared: Option<(&Arc<[(Name, LoweredValue)]>, usize, u64)>| {
                    if let Some((fields, address, store)) = shared {
                        remember_accepted(store, id, address, CheckedRecord::Indexed(Arc::downgrade(fields)));
                    }
                };
                if let ValueView::Lowered(LoweredValue::RecordVec(fields)) = value {
                    let accepted = self.record_fits_fields(fields, names, types, depth)?;
                    if accepted && !self.unsupported.get() {
                        remember(shared);
                    }
                    return Ok(accepted);
                }
                for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
                    let field_type = self.child(raw)?;
                    let Some(field) = value.field(name) else { return Ok(false); };
                    if !self.element_fits(field, field_type, depth + 1)? {
                        return Ok(false);
                    }
                }
                if !self.unsupported.get() {
                    remember(shared);
                }
                Ok(true)
            }
            TypeTag::Optional => {
                if matches!(value, ValueView::Lowered(LoweredValue::Null) | ValueView::Runtime(Value::Null)) {
                    return Ok(true);
                }
                let inner = self.child(data.lhs)?;
                self.fits(value, inner, depth + 1)
            }
            TypeTag::Result => {
                let (ok, error) = (self.child(data.lhs)?, self.child(data.rhs)?);
                let Some((success, inner)) = value.result() else { return Ok(false); };
                self.fits(inner, if success { ok } else { error }, depth + 1)
            }
            TypeTag::Union => {
                for raw in self.semantic.union_members(id)?.iter().copied() {
                    let member = self.child(raw)?;
                    if self.fits(value, member, depth + 1)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            TypeTag::Validated => {
                let Some(validation) = Validation::from_code(data.rhs) else {
                    return Err(IrVerifyError::new("validated type names no validation"));
                };
                let base = self.child(data.lhs)?;
                if !self.validation_base_supported(validation, base)? {
                    return Ok(self.unsupported());
                }
                Ok(self.fits(value, base, depth + 1)? && value.passes(validation))
            }
            TypeTag::Nominal => {
                let base = self.child(data.lhs)?;
                if self.semantic.type_tag(base)? != TypeTag::Record {
                    return Ok(self.unsupported());
                }
                self.fits(value, base, depth + 1)
            }
            TypeTag::Bounded => {
                let (low, high) = self.semantic.bounds(id)?;
                let Some(range) = IntRange::new(low, high) else {
                    return Ok(self.unsupported());
                };
                let base = self.child(data.lhs)?;
                let supported = match self.semantic.type_tag(base)? {
                    TypeTag::Int => true,
                    TypeTag::UInt => range.low() >= 0,
                    _ => false,
                };
                if !supported {
                    return Ok(self.unsupported());
                }
                Ok(self.fits(value, base, depth + 1)? && value.passes(Validation::Range(range)))
            }
            TypeTag::Callable => {
                let kind = self.semantic.typed_callable_kind(id)?;
                Ok(kind != CallableKind::Stream && value.scalar_type() == Some(Type::Function(kind)))
            }
            TypeTag::SchemeCallable => Ok(false),
        }
    }

    fn validation_base_supported(
        &self,
        validation: Validation,
        base: TypeId,
    ) -> Result<bool, IrVerifyError> {
        let tag = self.semantic.type_tag(base)?;
        Ok(match validation {
            Validation::NonEmpty => tag == TypeTag::List,
            Validation::RelPath => tag == TypeTag::Path,
            Validation::Nominal(_) => tag == TypeTag::Record,
            Validation::Range(range) => match tag {
                TypeTag::Int => true,
                TypeTag::UInt => range.low() >= 0,
                _ => false,
            },
        })
    }

    /// Whether a compact record fits a record type. A record in the type's
    /// own field order is walked positionally, a `Name` ordered one by
    /// merging it with the type's names, and any other order through a
    /// [`RecordFieldLookup`], so a wide record costs its own field count
    /// instead of a scan per type field.
    fn record_fits_fields(
        &self,
        fields: &[(Name, LoweredValue)],
        names: &[Name],
        types: &[u32],
        depth: usize,
    ) -> Result<bool, IrVerifyError> {
        if fields.len() == names.len()
            && fields.iter().zip(names).all(|((held, _), name)| held == name)
        {
            for ((_, value), raw) in fields.iter().zip(types.iter().copied()) {
                let field_type = self.child(raw)?;
                if !self.element_fits(ValueView::Lowered(value), field_type, depth + 1)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let lookup = RecordFieldLookup::new(fields);
        if lookup.is_ascending() {
            // Both sequences are `Name` ordered, so one pass walks them
            // together and names the field the record lacks where they part.
            let mut next = 0usize;
            for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
                while next < fields.len() && fields[next].0 < name {
                    next += 1;
                }
                let Some((held, value)) = fields.get(next) else { return Ok(false); };
                if *held != name {
                    return Ok(false);
                }
                let field_type = self.child(raw)?;
                if !self.element_fits(ValueView::Lowered(value), field_type, depth + 1)? {
                    return Ok(false);
                }
                next += 1;
            }
            return Ok(true);
        }
        for (name, raw) in names.iter().copied().zip(types.iter().copied()) {
            let field_type = self.child(raw)?;
            let Some(value) = lookup.get(name) else { return Ok(false); };
            if !self.element_fits(ValueView::Lowered(value), field_type, depth + 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Answers a `SharedList` from its accepted entry. `None` asks the caller
    /// to walk the list; a restored entry with one changed item is validated
    /// there and made clean once the item fits.
    fn accepted_list(
        &self,
        items: &Arc<Vec<LoweredValue>>,
        item: TypeId,
        store: u64,
        id: TypeId,
        address: usize,
        depth: usize,
    ) -> Result<Option<bool>, IrVerifyError> {
        let Some(pending) = accepted_pending(store, id, address) else { return Ok(None); };
        match pending {
            PendingCheck::Clean => Ok(Some(true)),
            PendingCheck::Index(index) => {
                let Some(element) = items.get(index) else {
                    remove_accepted(store, id, address);
                    return Ok(None);
                };
                if self.element_fits(ValueView::Lowered(element), item, depth + 1)? {
                    clear_accepted_pending(store, id, address);
                    Ok(Some(true))
                } else {
                    remove_accepted(store, id, address);
                    Ok(Some(false))
                }
            }
            PendingCheck::Key(_) | PendingCheck::Dirty => {
                remove_accepted(store, id, address);
                Ok(None)
            }
        }
    }

    /// Answers a `Map` from its accepted entry, validating the one key a
    /// restored write changed before trusting it.
    fn accepted_map(
        &self,
        entries: &Arc<std::collections::BTreeMap<crate::map_key::MapKey, LoweredValue>>,
        key: TypeId,
        item: TypeId,
        store: u64,
        id: TypeId,
        address: usize,
        depth: usize,
    ) -> Result<Option<bool>, IrVerifyError> {
        let Some(pending) = accepted_pending(store, id, address) else { return Ok(None); };
        match pending {
            PendingCheck::Clean => Ok(Some(true)),
            PendingCheck::Key(changed) => {
                let Some(entry) = entries.get(&changed) else {
                    remove_accepted(store, id, address);
                    return Ok(None);
                };
                let key_fits = self.fits(ValueView::Key(changed.as_ref()), key, depth + 1)?;
                let fits = key_fits && self.element_fits(ValueView::Lowered(entry), item, depth + 1)?;
                if fits {
                    clear_accepted_pending(store, id, address);
                    Ok(Some(true))
                } else {
                    remove_accepted(store, id, address);
                    Ok(Some(false))
                }
            }
            PendingCheck::Index(_) | PendingCheck::Dirty => {
                remove_accepted(store, id, address);
                Ok(None)
            }
        }
    }

    #[inline]
    fn element_fits(&self, value: ValueView<'_>, id: TypeId, depth: usize) -> Result<bool, IrVerifyError> {
        if let ValueView::Lowered(element) = value
            && let Some(accepted) = self.scalar_field_fits(element, id, depth)?
        {
            return Ok(accepted);
        }
        self.fits(value, id, depth)
    }

    /// Answers a scalar field against a lowered value without recursing into
    /// the type walk; `None` leaves non-scalar tags and limit overflows to `fits`.
    #[inline]
    fn scalar_field_fits(
        &self,
        value: &LoweredValue,
        id: TypeId,
        depth: usize,
    ) -> Result<Option<bool>, IrVerifyError> {
        let work = self.work.get() + 1;
        if depth > MAX_TYPE_DEPTH || work > MAX_TYPE_SIZE {
            return Ok(None);
        }
        let accepted = match self.semantic.type_tag(id)? {
            TypeTag::Any => true,
            TypeTag::UInt => matches!(value, LoweredValue::Int(number) if *number >= 0),
            TypeTag::Null => matches!(value, LoweredValue::Null),
            TypeTag::Bool => matches!(value, LoweredValue::Bool(_)),
            TypeTag::Int => matches!(value, LoweredValue::Int(_)),
            TypeTag::Float => matches!(value, LoweredValue::Float(_)),
            TypeTag::Duration => matches!(value, LoweredValue::Duration(_)),
            TypeTag::Str => matches!(value, LoweredValue::Str(_) | LoweredValue::StrView(_)),
            TypeTag::Bytes => matches!(value, LoweredValue::Bytes(_) | LoweredValue::BytesView(_)),
            TypeTag::Digest => matches!(value, LoweredValue::Digest(_)),
            TypeTag::FsTree => matches!(value, LoweredValue::FsTree(_)),
            TypeTag::Regex => matches!(value, LoweredValue::Regex(_)),
            TypeTag::Path => matches!(value, LoweredValue::Path(_)),
            TypeTag::Status => matches!(value, LoweredValue::Status(_)),
            TypeTag::Command => matches!(value, LoweredValue::Command(_)),
            TypeTag::ProcessHandle => matches!(value, LoweredValue::ProcessHandle(_)),
            TypeTag::NetJob => matches!(value, LoweredValue::NetJob(_)),
            TypeTag::FsRoot => matches!(value, LoweredValue::FsRoot(_)),
            TypeTag::FsFile => matches!(value, LoweredValue::FsFile(_)),
            TypeTag::SharedMap => matches!(value, LoweredValue::SharedMap(_)),
            TypeTag::FsLock => matches!(value, LoweredValue::FsLock(_)),
            TypeTag::SshSession => matches!(value, LoweredValue::SshSession(_)),
            TypeTag::SqliteDb => matches!(value, LoweredValue::SqliteDb(_)),
            TypeTag::Unit => matches!(value, LoweredValue::Unit),
            TypeTag::Error => matches!(value, LoweredValue::Error(_)),
            TypeTag::ProcessError => matches!(value, LoweredValue::Error(error) if matches!(error.as_ref(), Value::RunError(_))),
            TypeTag::Tag => {
                let data = self.semantic.type_payload(id)?;
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                matches!(value, LoweredValue::Tag(tag) if tag.type_name == name)
            }
            _ => return Ok(None),
        };
        self.work.set(work);
        Ok(Some(accepted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::indexed::semantic::SemanticPoolBuilder;
    use crate::runtime::eval::record_fields_from_vec;
    use crate::sema::types::Composite;
    use crate::symbol::SymbolOwner;
    use std::collections::BTreeMap;

    fn record_type(fields: &[(Name, Type)]) -> Type {
        Type::Record(Composite::new(fields.iter().cloned().collect::<BTreeMap<_, _>>()))
    }

    fn record_fits(ty: &Type, fields: Vec<(Name, LoweredValue)>) -> Option<bool> {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let id = builder.intern_type(&mut pools, ty).unwrap();
        pools.verify().unwrap();
        let value = LoweredValue::RecordVec(record_fields_from_vec(fields));
        value_fits_semantic_type(ValueView::Lowered(&value), &pools, id).unwrap()
    }

    #[test]
    fn compact_records_fit_by_order_and_extra_fields() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let (a, b, c, z) = (
                Name::intern("alpha"),
                Name::intern("beta"),
                Name::intern("gamma"),
                Name::intern("zeta"),
            );
            let ty = record_type(&[(a, Type::Int), (z, Type::Str)]);
            assert_eq!(
                record_fits(&ty, vec![(a, LoweredValue::Int(1)), (z, LoweredValue::Str("x".into()))]),
                Some(true),
            );
            // Extra fields, between and after the type's names, still fit.
            assert_eq!(
                record_fits(
                    &ty,
                    vec![
                        (a, LoweredValue::Int(1)),
                        (b, LoweredValue::Bool(true)),
                        (z, LoweredValue::Str("x".into())),
                    ],
                ),
                Some(true),
            );
            assert_eq!(
                record_fits(
                    &ty,
                    vec![
                        (a, LoweredValue::Int(1)),
                        (z, LoweredValue::Str("x".into())),
                        (c, LoweredValue::Int(2)),
                    ],
                ),
                Some(true),
            );
            // A missing field, a wrong field type, and a wrong nested field.
            assert_eq!(record_fits(&ty, vec![(a, LoweredValue::Int(1))]), Some(false));
            assert_eq!(
                record_fits(
                    &ty,
                    vec![(a, LoweredValue::Int(1)), (b, LoweredValue::Bool(true)), (z, LoweredValue::Int(2))],
                ),
                Some(false),
            );
            let nested = record_type(&[(a, record_type(&[(b, Type::Int)]))]);
            assert_eq!(
                record_fits(
                    &nested,
                    vec![(a, LoweredValue::RecordVec(record_fields_from_vec(vec![(b, LoweredValue::Int(1))])))]
                ),
                Some(true),
            );
            assert_eq!(
                record_fits(
                    &nested,
                    vec![(a, LoweredValue::RecordVec(record_fields_from_vec(vec![(b, LoweredValue::Str("x".into()))])))]
                ),
                Some(false),
            );
            // Insertion-ordered records keep the per-field scan's answer.
            assert_eq!(
                record_fits(&ty, vec![(z, LoweredValue::Str("x".into())), (a, LoweredValue::Int(1))]),
                Some(true),
            );
            assert_eq!(
                record_fits(
                    &ty,
                    vec![
                        (z, LoweredValue::Str("x".into())),
                        (c, LoweredValue::Int(2)),
                        (a, LoweredValue::Int(1)),
                    ],
                ),
                Some(true),
            );
            assert_eq!(
                record_fits(&ty, vec![(z, LoweredValue::Str("x".into())), (c, LoweredValue::Int(2))]),
                Some(false),
            );
            assert_eq!(
                record_fits(&ty, vec![(z, LoweredValue::Int(2)), (a, LoweredValue::Int(1))]),
                Some(false),
            );
        });
    }

    #[test]
    fn wide_compact_records_fit_in_either_order() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            // A record as wide as a parser cursor context: every field fits and
            // one late mismatch rejects, whether the value is in Name order or not.
            let names: Vec<Name> = (0..190).map(|index| Name::intern(format!("field_{index:03}"))).collect();
            let ty = record_type(&names.iter().map(|name| (*name, Type::Int)).collect::<Vec<_>>());
            let values: Vec<(Name, LoweredValue)> = names.iter().map(|name| (*name, LoweredValue::Int(1))).collect();
            assert_eq!(record_fits(&ty, values.clone()), Some(true));
            let mut reversed = values.clone();
            reversed.reverse();
            assert_eq!(record_fits(&ty, reversed), Some(true));
            let mut wrong = values;
            wrong[185].1 = LoweredValue::Bool(false);
            assert_eq!(record_fits(&ty, wrong), Some(false));
        });
    }

    #[test]
    fn records_outside_name_order_take_the_scan_answers() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            // Ten fields are enough for the record check to index an unsorted
            // record instead of scanning it per type field.
            let names: Vec<Name> = (0..10).map(|index| Name::intern(format!("field_{index:02}"))).collect();
            let ty = record_type(&names.iter().map(|name| (*name, Type::Int)).collect::<Vec<_>>());
            let values: Vec<(Name, LoweredValue)> = names.iter().map(|name| (*name, LoweredValue::Int(1))).collect();
            let mut reversed = values.clone();
            reversed.reverse();
            assert_eq!(record_fits(&ty, reversed.clone()), Some(true));
            // An extra field anywhere still fits.
            let mut extra = reversed.clone();
            extra.push((Name::intern("field_99"), LoweredValue::Bool(true)));
            assert_eq!(record_fits(&ty, extra), Some(true));
            // A missing type field rejects, whether the record is in name
            // order or not.
            let mut missing = reversed.clone();
            missing.retain(|(name, _)| *name != names[5]);
            assert_eq!(record_fits(&ty, missing), Some(false));
            let sorted_missing = values.iter().cloned().filter(|(name, _)| *name != names[5]).collect::<Vec<_>>();
            assert_eq!(record_fits(&ty, sorted_missing), Some(false));
            // A repeated field name is checked at its first position, as a
            // scan over the record finds it.
            let mut shadowed = reversed.clone();
            let first = shadowed.iter().position(|(name, _)| *name == names[5]).unwrap();
            shadowed.insert(first, (names[5], LoweredValue::Str("x".into())));
            assert_eq!(record_fits(&ty, shadowed), Some(false));
            let mut trailing = reversed;
            trailing.push((names[5], LoweredValue::Str("x".into())));
            assert_eq!(record_fits(&ty, trailing), Some(true));
        });
    }

    #[test]
    fn sorted_records_with_an_extra_or_wrong_middle_field() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let names: Vec<Name> = (0..10).map(|index| Name::intern(format!("field_{index:02}"))).collect();
            let ty = record_type(&names.iter().map(|name| (*name, Type::Int)).collect::<Vec<_>>());
            let mut values: Vec<(Name, LoweredValue)> = names.iter().map(|name| (*name, LoweredValue::Int(1))).collect();
            values.push((Name::intern("field_05b"), LoweredValue::Str("x".into())));
            values.sort_unstable_by_key(|(name, _)| *name);
            assert_eq!(record_fits(&ty, values.clone()), Some(true));
            // A wrong field in a record whose order differs from the type's
            // still rejects.
            let mut reversed = values;
            reversed.reverse();
            let index = reversed.iter().position(|(name, _)| *name == names[7]).unwrap();
            reversed[index].1 = LoweredValue::Bool(false);
            assert_eq!(record_fits(&ty, reversed), Some(false));
        });
    }

    #[test]
    fn scalar_fields_fit_by_their_tag() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let field = |name: &str| Name::intern(name);
            let tag_name = Name::intern("Kind");
            let ty = record_type(&[
                (field("flag"), Type::Bool),
                (field("count"), Type::UInt),
                (field("maybe"), Type::Optional(Box::new(Type::Int))),
                (field("ratio"), Type::Float),
                (field("tag"), Type::Tag(tag_name)),
                (field("text"), Type::Str),
                (field("items"), Type::List(Box::new(Type::Int))),
            ]);
            let tag = LoweredValue::Tag(Arc::new(crate::runtime::eval::LoweredTagValue {
                type_name: tag_name,
                name: Arc::from("Word"),
                fields: crate::runtime::eval::LoweredTagFields::new(),
                wire: None,
            }));
            let good = vec![
                (field("flag"), LoweredValue::Bool(true)),
                (field("count"), LoweredValue::Int(3)),
                (field("maybe"), LoweredValue::Null),
                (field("ratio"), LoweredValue::Float(crate::runtime::value::FloatValue::new(0.5))),
                (field("tag"), tag.clone()),
                (field("text"), LoweredValue::StrView(crate::runtime::eval::LoweredStrView::try_new(Arc::from("abc"), 1, 3).unwrap())),
                (field("items"), LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]))),
            ];
            assert_eq!(record_fits(&ty, good.clone()), Some(true));
            let wrong = |name: &str, value: LoweredValue| {
                good.iter().map(|(held, current)| if held == &field(name) { (*held, value.clone()) } else { (*held, current.clone()) }).collect::<Vec<_>>()
            };
            assert_eq!(record_fits(&ty, wrong("flag", LoweredValue::Int(1))), Some(false));
            assert_eq!(record_fits(&ty, wrong("count", LoweredValue::Int(-1))), Some(false));
            assert_eq!(record_fits(&ty, wrong("maybe", LoweredValue::Bool(true))), Some(false));
            assert_eq!(record_fits(&ty, wrong("ratio", LoweredValue::Int(1))), Some(false));
            assert_eq!(record_fits(&ty, wrong("tag", LoweredValue::Int(1))), Some(false));
            assert_eq!(record_fits(&ty, wrong("text", LoweredValue::Int(1))), Some(false));
            assert_eq!(record_fits(&ty, wrong("items", LoweredValue::List(vec![LoweredValue::Str("x".into())]))), Some(false));
        });
    }

    #[test]
    fn semantic_memo_occupancy_changes_mutation_allocation_not_checked_result() {
        use crate::mem_track::{begin_stage, enable_tracking, end_stage};
        SymbolOwner::new().with_current(|| {
            let mut pools = SemanticPools::default();
            let list_id = SemanticPoolBuilder::default().intern_type(&mut pools, &Type::List(Box::new(Type::Int))).unwrap();
            pools.verify().unwrap();
            let check = |items: &Arc<Vec<LoweredValue>>| {
                let value = LoweredValue::SharedList(Arc::clone(items));
                value_fits_semantic_type(ValueView::Lowered(&value), &pools, list_id).unwrap()
            };
            // The bounded set associativity guarantees a set with one more
            // live distinct address than it has ways. Keep every allocation
            // alive while selecting colliders; do not assume allocator layout.
            let run = |evict: bool| {
                let reset = || SEMANTIC_ACCEPTED.with_borrow_mut(|table| {
                    *table = AcceptedSemanticTable {
                        entries: [const { None }; ACCEPTED_SEMANTIC_CONTAINERS],
                        next: [0; ACCEPTED_SEMANTIC_SETS],
                    };
                });
                reset();
                let mut lists: Vec<_> = (0..=ACCEPTED_SEMANTIC_CONTAINERS)
                    .map(|_| Some(Arc::new(vec![LoweredValue::Int(1); ACCEPTED_SEMANTIC_MIN_LEN])))
                    .collect();
                let mut sets = BTreeMap::<usize, Vec<usize>>::new();
                let selected = lists.iter().enumerate().find_map(|(index, items)| {
                    let address = Arc::as_ptr(items.as_ref().unwrap()) as usize;
                    let members = sets.entry(accepted_set(address)).or_default();
                    members.push(index);
                    (members.len() == ACCEPTED_SEMANTIC_WAYS + 1).then(|| members.clone())
                }).expect("live addresses must fill a set beyond its capacity");
                let mut target = lists[selected[0]].take().unwrap();
                let before = Arc::as_ptr(&target) as usize;
                assert_eq!(check(&target), Some(true));
                assert!(container_was_accepted(pools.identity(), list_id, before));
                if evict {
                    // Fill the remaining ways, then use the first replacement
                    // slot. Round-robin selects the target's original way.
                    for &index in &selected[1..] {
                        assert_eq!(check(lists[index].as_ref().unwrap()), Some(true));
                    }
                }
                assert_eq!(container_was_accepted(pools.identity(), list_id, before), !evict);
                assert_eq!(Arc::strong_count(&target), 1);
                assert_eq!(Arc::weak_count(&target), if evict { 0 } else { 1 });
                // Only the existing runtime mutation is inside the execution
                // allocation stage. Setup and correctness checks are outside.
                enable_tracking();
                begin_stage();
                super::super::super::replace_shared_list_item(&mut target, 0, LoweredValue::Int(2));
                let traffic = end_stage();
                let moved = Arc::as_ptr(&target) as usize != before;
                assert!(traffic.tracking_active);
                assert_eq!(target.len(), ACCEPTED_SEMANTIC_MIN_LEN);
                assert!(matches!(target[0], LoweredValue::Int(2)));
                assert!(target[1..].iter().all(|item| matches!(item, LoweredValue::Int(1))));
                assert_eq!(check(&target), Some(true));
                super::super::super::replace_shared_list_item(&mut target, 0, LoweredValue::Bool(false));
                assert_eq!(check(&target), Some(false), "a remembered valid value must not hide an invalid write");
                reset();
                (traffic, moved)
            };
            // Fresh local candidates and freshly reset sets for every arm.
            // Neither first-use effects nor a fixed retained-first ordering
            // may be the only explanation for the measured difference.
            for first_evict in [false, true] {
                let first = run(first_evict);
                let second = run(!first_evict);
                let ((retained, retained_moved), (evicted, evicted_moved)) =
                    if first_evict { (second, first) } else { (first, second) };
                assert!(!retained_moved && !evicted_moved, "current mutation takes semantic evidence before writing");
                assert!(retained.alloc_count > evicted.alloc_count, "allocation count must differ in both orders");
                assert!(retained.alloc_bytes > evicted.alloc_bytes, "allocation bytes must differ in both orders");
            }
        });
    }

    #[test]
    fn a_lone_map_is_not_pinned_by_the_check() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let map_id = builder.intern_type(&mut pools, &Type::Map(Box::new(Type::Str), Box::new(Type::Int))).unwrap();
            pools.verify().unwrap();
            let entries = (0..16).map(|index| (crate::map_key::MapKey::Str(format!("key_{index:02}").into()), LoweredValue::Int(index))).collect::<BTreeMap<_, _>>();
            let mut map = LoweredValue::Map(Arc::new(entries));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&map), &pools, map_id).unwrap(), Some(true));
            let LoweredValue::Map(entries) = &mut map else { unreachable!() };
            let before = Arc::as_ptr(entries) as usize;
            Arc::make_mut(entries).insert(crate::map_key::MapKey::Str("key_00".into()), LoweredValue::Int(9));
            assert_eq!(Arc::as_ptr(entries) as usize, before, "a checked but lone map stays uniquely owned");
        });
    }

    #[test]
    fn shared_records_remember_a_check_until_a_write_moves_them() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let names: Vec<Name> = (0..12).map(|index| Name::intern(format!("field_{index:02}"))).collect();
            let ty = record_type(&names.iter().map(|name| (*name, Type::Int)).collect::<Vec<_>>());
            let record_id = builder.intern_type(&mut pools, &ty).unwrap();
            pools.verify().unwrap();
            let fields = record_fields_from_vec(names.iter().map(|name| (*name, LoweredValue::Int(1))).collect::<Vec<_>>());
            let mut value = LoweredValue::RecordVec(Arc::clone(&fields));
            let keep = value.clone();
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&value), &pools, record_id).unwrap(), Some(true));
            let LoweredValue::RecordVec(records) = &mut value else { unreachable!() };
            Arc::make_mut(records)[0].1 = LoweredValue::Bool(false);
            assert!(!Arc::ptr_eq(&fields, records));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&value), &pools, record_id).unwrap(), Some(false));
            drop(keep);
            // A lone record is not pinned: checking it leaves its only allocation in place.
            let mut lone = LoweredValue::RecordVec(record_fields_from_vec(
                names.iter().map(|name| (*name, LoweredValue::Int(2))).collect::<Vec<_>>(),
            ));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&lone), &pools, record_id).unwrap(), Some(true));
            let LoweredValue::RecordVec(records) = &mut lone else { unreachable!() };
            let before = Arc::as_ptr(records) as *const (Name, LoweredValue) as usize;
            Arc::make_mut(records)[0].1 = LoweredValue::Int(3);
            assert_eq!(Arc::as_ptr(records) as *const (Name, LoweredValue) as usize, before);
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&lone), &pools, record_id).unwrap(), Some(true));
        });
    }

    #[test]
    fn shared_lists_and_maps_remember_a_check_until_a_write_moves_them() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let list_id = builder.intern_type(&mut pools, &Type::List(Box::new(Type::Int))).unwrap();
            let map_id = builder.intern_type(&mut pools, &Type::Map(Box::new(Type::Str), Box::new(Type::Int))).unwrap();
            pools.verify().unwrap();
            let items = Arc::new(vec![LoweredValue::Int(2); 16]);
            let mut list = LoweredValue::SharedList(Arc::clone(&items));
            let keep = list.clone();
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&list), &pools, list_id).unwrap(), Some(true));
            // The remembered allocation answers again until a write moves it.
            let same = LoweredValue::SharedList(Arc::clone(&items));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&same), &pools, list_id).unwrap(), Some(true));
            let LoweredValue::SharedList(shared_items) = &mut list else { unreachable!() };
            Arc::make_mut(shared_items)[0] = LoweredValue::Str("bad".into());
            assert!(!Arc::ptr_eq(&items, shared_items));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&list), &pools, list_id).unwrap(), Some(false));
            drop(keep);
            // A map of a long accepted allocation is checked again after its write.
            let entries = (0..16).map(|index| (crate::map_key::MapKey::Str(format!("key_{index:02}").into()), LoweredValue::Int(index))).collect::<BTreeMap<_, _>>();
            let map = Arc::new(entries);
            let mut value = LoweredValue::Map(Arc::clone(&map));
            let keep = value.clone();
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&value), &pools, map_id).unwrap(), Some(true));
            let LoweredValue::Map(entries) = &mut value else { unreachable!() };
            Arc::make_mut(entries).insert(crate::map_key::MapKey::Str("key_00".into()), LoweredValue::Bool(false));
            assert!(!Arc::ptr_eq(&map, entries));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&value), &pools, map_id).unwrap(), Some(false));
            drop(keep);
            // A pin from another pool shares no type ids with this one.
            let mut other = SemanticPools::default();
            assert_ne!(pools.identity(), other.identity());
            let other_id = SemanticPoolBuilder::default().intern_type(&mut other, &Type::List(Box::new(Type::Str))).unwrap();
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&same), &other, other_id).unwrap(), Some(false));
        });
    }

    #[test]
    fn a_restored_entry_validates_the_one_changed_item_before_it_is_trusted() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let list_id = builder.intern_type(&mut pools, &Type::List(Box::new(Type::Int))).unwrap();
            pools.verify().unwrap();
            let mut items = Arc::new(vec![LoweredValue::Int(2); 16]);
            let address = Arc::as_ptr(&items) as usize;
            let check = |items: &Arc<Vec<LoweredValue>>| {
                let value = LoweredValue::SharedList(Arc::clone(items));
                value_fits_semantic_type(ValueView::Lowered(&value), &pools, list_id).unwrap()
            };
            assert_eq!(check(&items), Some(true));
            assert!(container_was_accepted(pools.identity(), list_id, address));
            let taken = take_accepted(address);
            assert_eq!(taken.len(), 1);
            let (store, ty, pending) = taken[0].clone();
            assert!(pending == PendingCheck::Clean);
            assert!(!container_was_accepted(pools.identity(), list_id, address));
            // A fitting change restored with its index is validated once and clean again.
            Arc::make_mut(&mut items)[3] = LoweredValue::Int(9);
            let address = Arc::as_ptr(&items) as usize;
            remember_restored(store, ty, address, CheckedRecord::List(Arc::downgrade(&items)), pending.merge(PendingCheck::Index(3)));
            assert!(!container_was_accepted(pools.identity(), list_id, address));
            assert_eq!(check(&items), Some(true));
            assert!(container_was_accepted(pools.identity(), list_id, address));
            // A change that breaks the item type turns the restored entry invalid.
            let (store, ty, pending) = take_accepted(address)[0].clone();
            Arc::make_mut(&mut items)[4] = LoweredValue::Bool(false);
            let address = Arc::as_ptr(&items) as usize;
            remember_restored(store, ty, address, CheckedRecord::List(Arc::downgrade(&items)), pending.merge(PendingCheck::Index(4)));
            assert_eq!(check(&items), Some(false));
            assert!(!container_was_accepted(pools.identity(), list_id, address));
            // Two distinct unvalidated changes fall back to a walk that answers correctly.
            Arc::make_mut(&mut items)[4] = LoweredValue::Int(5);
            assert_eq!(check(&items), Some(true));
            let (store, ty, pending) = take_accepted(address)[0].clone();
            Arc::make_mut(&mut items)[1] = LoweredValue::Int(7);
            remember_restored(store, ty, address, CheckedRecord::List(Arc::downgrade(&items)), pending.merge(PendingCheck::Index(1)));
            let (store, ty, pending) = take_accepted(address)[0].clone();
            Arc::make_mut(&mut items)[2] = LoweredValue::Bool(false);
            let address = Arc::as_ptr(&items) as usize;
            let pending = pending.merge(PendingCheck::Index(2));
            assert!(matches!(pending, PendingCheck::Dirty));
            remember_restored(store, ty, address, CheckedRecord::List(Arc::downgrade(&items)), pending);
            assert_eq!(check(&items), Some(false));
        });
    }

    #[test]
    fn a_long_list_the_walk_declines_is_remembered_after_the_materialized_check() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let list_id = builder.intern_type(&mut pools, &Type::List(Box::new(Type::Int))).unwrap();
            let rows = Name::intern("rows");
            let record_id = builder.intern_type(&mut pools, &record_type(&[(rows, Type::List(Box::new(Type::Int)))])).unwrap();
            pools.verify().unwrap();
            // The walk counts every list item against its work limit, so this
            // list cannot finish and the check reports `None` for the fallback.
            let items = Arc::new(vec![LoweredValue::Int(2); 70_000]);
            let list = LoweredValue::SharedList(Arc::clone(&items));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&list), &pools, list_id).unwrap(), None);
            let address = Arc::as_ptr(&items) as usize;
            assert!(!container_was_accepted(pools.identity(), list_id, address));
            remember_accepted_value(ValueView::Lowered(&list), &pools, list_id);
            assert!(container_was_accepted(pools.identity(), list_id, address));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&list), &pools, list_id).unwrap(), Some(true));
            // A record field that holds the long list is remembered too, so a
            // check of the record answers without the bounded walk.
            let record = LoweredValue::RecordVec(record_fields_from_vec(vec![
                (rows, LoweredValue::SharedList(Arc::clone(&items))),
            ]));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&record), &pools, record_id).unwrap(), Some(true));
            let address = Arc::as_ptr(&items) as usize;
            take_accepted(address);
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&record), &pools, record_id).unwrap(), None);
            remember_accepted_value(ValueView::Lowered(&record), &pools, record_id);
            assert!(container_was_accepted(pools.identity(), list_id, address));
            assert_eq!(value_fits_semantic_type(ValueView::Lowered(&record), &pools, record_id).unwrap(), Some(true));
        });
    }

    #[test]
    fn a_restored_map_entry_validates_the_changed_key_and_value() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let map_id = builder.intern_type(&mut pools, &Type::Map(Box::new(Type::Str), Box::new(Type::Int))).unwrap();
            pools.verify().unwrap();
            let key = crate::map_key::MapKey::Str("key_00".into());
            let mut entries = Arc::new((0..16).map(|index| (crate::map_key::MapKey::Str(format!("key_{index:02}").into()), LoweredValue::Int(index))).collect::<BTreeMap<_, _>>());
            let keep = LoweredValue::Map(Arc::clone(&entries));
            let check = |entries: &Arc<BTreeMap<crate::map_key::MapKey, LoweredValue>>| {
                let value = LoweredValue::Map(Arc::clone(entries));
                value_fits_semantic_type(ValueView::Lowered(&value), &pools, map_id).unwrap()
            };
            assert_eq!(check(&entries), Some(true));
            let address = Arc::as_ptr(&entries) as usize;
            assert!(container_was_accepted(pools.identity(), map_id, address));
            let taken = take_accepted(address);
            assert_eq!(taken.len(), 1);
            let (store, ty, pending) = taken[0].clone();
            assert!(pending == PendingCheck::Clean);
            // The only strong holder writes in place once the entry's weak is gone.
            drop(keep);
            Arc::make_mut(&mut entries).insert(key.clone(), LoweredValue::Bool(false));
            let address = Arc::as_ptr(&entries) as usize;
            remember_restored(store, ty, address, CheckedRecord::Map(Arc::downgrade(&entries)), pending.merge(PendingCheck::Key(key.clone())));
            assert_eq!(check(&entries), Some(false));
            assert!(!container_was_accepted(pools.identity(), map_id, address));
            // A valid value re-accepted after the failure validates clean when carried across a write.
            Arc::make_mut(&mut entries).insert(key.clone(), LoweredValue::Int(4));
            assert_eq!(check(&entries), Some(true));
            assert!(container_was_accepted(pools.identity(), map_id, address));
            let taken = take_accepted(address);
            let (store, ty, pending) = taken[0].clone();
            Arc::make_mut(&mut entries).insert(key.clone(), LoweredValue::Int(5));
            let address = Arc::as_ptr(&entries) as usize;
            remember_restored(store, ty, address, CheckedRecord::Map(Arc::downgrade(&entries)), pending.merge(PendingCheck::Key(key.clone())));
            assert!(!container_was_accepted(pools.identity(), map_id, address));
            assert_eq!(check(&entries), Some(true));
            assert!(container_was_accepted(pools.identity(), map_id, address));
        });
    }
}
