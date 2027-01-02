use crate::sema::types::Composite;
use super::{IR_NONE, IrBuildError, IrData, IrRange, IrVerifyError, ShapeId, SignatureId, TypeId};
use crate::sema::types::{CallableParamType, CallableType, ModuleExportType, Type};
use crate::sema::validated::{ValidatedType, Validation};
use crate::symbol::{Name, Symbol};
use crate::syntax::node::Effect;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};

const PARAM_DEFAULTED: u32 = 1;
const PARAM_REST: u32 = 1 << 1;
const MODULE_EXPORT_OPTIONAL: u32 = 1 << 2;
const MODULE_EXPORT_CALLABLE: u32 = 1 << 3;
const MODULE_EXPORT_CALLABLE_KIND_SHIFT: u32 = 4;
const MODULE_EXPORT_CALLABLE_KIND_MASK: u32 = 0b11 << MODULE_EXPORT_CALLABLE_KIND_SHIFT;

#[derive(Clone, Copy)]
enum ModuleExportHeader {
    Value { optional: bool },
    Callable { kind: crate::sema::types::CallableKind, optional: bool },
    GenericCallable { optional: bool },
}

impl ModuleExportHeader {
    fn decode(flags: u32) -> Result<Self, IrVerifyError> {
        let optional = flags & MODULE_EXPORT_OPTIONAL != 0;
        let tag = flags & !(MODULE_EXPORT_OPTIONAL | MODULE_EXPORT_CALLABLE_KIND_MASK);
        match tag {
            0 if flags & MODULE_EXPORT_CALLABLE_KIND_MASK == 0 => Ok(Self::Value { optional }),
            3 if flags & MODULE_EXPORT_CALLABLE_KIND_MASK == 0 => Ok(Self::GenericCallable { optional }),
            MODULE_EXPORT_CALLABLE => {
                let kind = crate::sema::types::CallableKind::from_encoded((flags & MODULE_EXPORT_CALLABLE_KIND_MASK) >> MODULE_EXPORT_CALLABLE_KIND_SHIFT)
                    .ok_or_else(|| IrVerifyError::new("module callable kind is invalid"))?;
                Ok(Self::Callable { kind, optional })
            }
            _ => Err(IrVerifyError::new("module export flags are invalid")),
        }
    }

    fn encode(self) -> u32 {
        match self {
            Self::Value { optional } => u32::from(optional) * MODULE_EXPORT_OPTIONAL,
            Self::Callable { kind, optional } => MODULE_EXPORT_CALLABLE | ((kind as u32) << MODULE_EXPORT_CALLABLE_KIND_SHIFT) | (u32::from(optional) * MODULE_EXPORT_OPTIONAL),
            Self::GenericCallable { optional } => 3 | (u32::from(optional) * MODULE_EXPORT_OPTIONAL),
        }
    }

    fn optional(self) -> bool {
        match self { Self::Value { optional } | Self::Callable { optional, .. } | Self::GenericCallable { optional } => optional }
    }
}

const MAX_SEMANTIC_TYPE_DEPTH: usize = crate::sema::constraints::MAX_TYPE_DEPTH;
const MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK: usize = crate::sema::constraints::MAX_TYPE_SIZE;

pub(super) struct TypeMaterializationBudget {
    expanded_nodes: usize,
    limit: usize,
}

impl Default for TypeMaterializationBudget {
    fn default() -> Self { Self { expanded_nodes: 0, limit: MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK } }
}

impl TypeMaterializationBudget {
    pub(super) fn with_limit(limit: usize) -> Self {
        Self { expanded_nodes: 0, limit }
    }

    fn enter(&mut self, depth: usize) -> Result<(), IrVerifyError> {
        if depth > MAX_SEMANTIC_TYPE_DEPTH {
            return Err(IrVerifyError::new("semantic type nesting is too deep"));
        }
        self.charge(1)
    }

    fn charge(&mut self, amount: usize) -> Result<(), IrVerifyError> {
        self.expanded_nodes = self
            .expanded_nodes
            .checked_add(amount)
            .filter(|expanded| *expanded <= self.limit)
            .ok_or_else(|| {
                IrVerifyError::new("semantic type materialization exceeds its work limit")
            })?;
        Ok(())
    }

    /// Charges the expanded node count of a type materialized earlier in the
    /// same pools, so a cached use counts against the same work limit.
    fn charge_expanded(&mut self, amount: usize) -> Result<(), IrVerifyError> {
        self.charge(amount)
    }
}

pub(super) struct MaterializedTypes<'a> {
    pools: &'a SemanticPools,
    types: Box<[std::cell::OnceCell<(std::sync::Arc<Type>, usize)>]>,
}

impl<'a> MaterializedTypes<'a> {
    pub(super) fn new(pools: &'a SemanticPools) -> Self {
        Self { pools, types: std::iter::repeat_with(std::cell::OnceCell::new).take(pools.type_tags.len()).collect() }
    }

    pub(super) fn to_type(&self, id: TypeId) -> Result<std::sync::Arc<Type>, IrVerifyError> {
        self.to_type_with_budget(id, &mut TypeMaterializationBudget::default())
    }

    pub(super) fn to_type_with_budget(&self, id: TypeId, budget: &mut TypeMaterializationBudget) -> Result<std::sync::Arc<Type>, IrVerifyError> {
        let cell = self.types.get(id.index());
        if let Some((ty, work)) = cell.and_then(std::cell::OnceCell::get)
            && let Some(expanded) = budget.expanded_nodes.checked_add(*work).filter(|expanded| *expanded <= budget.limit)
        {
            budget.expanded_nodes = expanded;
            return Ok(std::sync::Arc::clone(ty));
        }
        let start = budget.expanded_nodes;
        let ty = std::sync::Arc::new(self.pools.to_type_with_budget(id, budget)?);
        let Some(cell) = cell else { return Ok(ty) };
        let work = budget.expanded_nodes - start;
        Ok(std::sync::Arc::clone(&cell.get_or_init(|| (ty, work)).0))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub(super) enum TypeTag {
    Any,
    Null,
    Bool,
    Int,
    Float,
    Duration,
    Str,
    Bytes,
    Digest,
    FsTree,
    Regex,
    Path,
    List,
    Map,
    Stream,
    Record,
    Module,
    Result,
    Status,
    EnvPathList,
    Error,
    ErrorFamily,
    ErrorVariant,
    ErrorFacet,
    ProcessError,
    Function,
    Command,
    ProcessHandle,
    NetJob,
    FsRoot,
    FsFile,
    SharedMap,
    Unit,
    Tag,
    Optional,
    UInt,
    ErasedRecord,
    DynamicModule,
    // A module type whose listed exports are the module's whole surface.
    // The payload is the same as `Module`.
    ExactModule,
    // A closed union. `lhs` is the member count and `rhs` the offset of the
    // member type ids in `type_extra`, in the order the union lists them.
    Union,
    Callable,
    // A base type narrowed by a validation. `lhs` is the base type id and
    // `rhs` the validation's code.
    Validated,
    // A nominal record type. `lhs` is the id of the record type it is the
    // identity of and `rhs` the symbol of the declaration's name.
    Nominal,
    // A set. `lhs` is the element type id, an ordered scalar domain.
    Set,
    // An integer type between two constant bounds. `lhs` is the base type
    // id and `rhs` the offset in `type_extra` of the bounds: the low and
    // then the high 32 bits of the lower bound, then of the upper bound.
    Bounded,
    FsLock,
    SchemeCallable,
    SshSession,
    SqliteDb,
    TcpListener,
    TcpConnection,
    UdpSocket,
    HttpStream,
    Http2Connection,
}

impl TypeTag {
    fn has_no_payload(self) -> bool {
        matches!(
            self,
            Self::Any
                | Self::ErasedRecord
                | Self::DynamicModule
                | Self::Null
                | Self::Bool
                | Self::Int
                | Self::UInt
                | Self::Float
                | Self::Duration
                | Self::Str
                | Self::Bytes
                | Self::Digest
                | Self::FsTree
                | Self::Regex
                | Self::Path
                | Self::Status
                | Self::EnvPathList
                | Self::Error
                | Self::ProcessError
                | Self::Command
                | Self::ProcessHandle
                | Self::NetJob
                | Self::FsRoot
                | Self::FsFile
                | Self::SharedMap
                | Self::FsLock
                | Self::SshSession
                | Self::SqliteDb
                | Self::TcpListener
                | Self::TcpConnection
                | Self::UdpSocket
                | Self::HttpStream| Self::Http2Connection
                | Self::Unit
        )
    }

    fn has_one_type(self) -> bool {
        matches!(self, Self::List | Self::Stream | Self::Optional | Self::Set)
    }

    fn has_one_name(self) -> bool {
        matches!(self, Self::ErrorFamily | Self::ErrorFacet | Self::Tag)
    }
}

/// Distinguishes one semantic pool from another so a cached type check
/// cannot be read against another pool's type ids.
static NEXT_SEMANTIC_POOL_IDENTITY: AtomicU64 = AtomicU64::new(1);

pub(super) struct SemanticPools {
    // Copied on clone: a clone holds the same type ids for the same types, so
    // checks cached against the original stay valid for it.
    identity: u64,
    scheme_callable_owner: crate::sema::scheme_callable::SchemeCallableOwner,
    scheme_callable_count: u32,
    type_tags: Vec<TypeTag>,
    type_data: Vec<IrData>,
    type_extra: Vec<u32>,
    signature_data: Vec<IrData>,
    signature_extra: Vec<u32>,
    shapes: Vec<IrRange>,
    shape_fields: Vec<Name>,
    /// The materialized `Type` of each type id, its expanded node count and
    /// its tree height, filled on first materialization so verification and
    /// runtime checks reuse one tree and one record field table per type
    /// instead of building another per check.
    materialized_types: std::sync::OnceLock<Box<[std::sync::OnceLock<(Type, usize, u16)>]>>,
}

impl Clone for SemanticPools {
    fn clone(&self) -> Self {
        Self {
            identity: self.identity,
            scheme_callable_owner: self.scheme_callable_owner,
            scheme_callable_count: self.scheme_callable_count,
            type_tags: self.type_tags.clone(),
            type_data: self.type_data.clone(),
            type_extra: self.type_extra.clone(),
            signature_data: self.signature_data.clone(),
            signature_extra: self.signature_extra.clone(),
            shapes: self.shapes.clone(),
            shape_fields: self.shape_fields.clone(),
            materialized_types: std::sync::OnceLock::new(),
        }
    }
}

impl std::fmt::Debug for SemanticPools {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SemanticPools")
            .field("identity", &self.identity)
            .field("scheme_callable_owner", &self.scheme_callable_owner)
            .field("scheme_callable_count", &self.scheme_callable_count)
            .field("type_tags", &self.type_tags)
            .field("type_data", &self.type_data)
            .field("type_extra", &self.type_extra)
            .field("signature_data", &self.signature_data)
            .field("signature_extra", &self.signature_extra)
            .field("shapes", &self.shapes)
            .field("shape_fields", &self.shape_fields)
            .finish()
    }
}

impl Default for SemanticPools {
    fn default() -> Self {
        Self {
            identity: NEXT_SEMANTIC_POOL_IDENTITY.fetch_add(1, Ordering::Relaxed),
            scheme_callable_owner: Default::default(),
            scheme_callable_count: 0,
            type_tags: Vec::new(),
            type_data: Vec::new(),
            type_extra: Vec::new(),
            signature_data: Vec::new(),
            signature_extra: Vec::new(),
            shapes: Vec::new(),
            shape_fields: Vec::new(),
            materialized_types: std::sync::OnceLock::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RawSemanticTables {
    pub(super) scheme_callable_owner: crate::sema::scheme_callable::SchemeCallableOwner,
    pub(super) scheme_callable_count: u32,
    pub(super) type_tags: Vec<TypeTag>,
    pub(super) type_data: Vec<IrData>,
    pub(super) type_extra: Vec<u32>,
    pub(super) signature_data: Vec<IrData>,
    pub(super) signature_extra: Vec<u32>,
    pub(super) shapes: Vec<IrRange>,
    pub(super) shape_fields: Vec<Name>,
}

#[derive(Clone, Debug)]
pub(super) struct RawSemanticPools {
    pub(super) symbols: crate::symbol::SymbolOwner,
    pub(super) tables: RawSemanticTables,
}

impl SemanticPools {
    pub(super) fn export_raw(&self, symbols: &crate::symbol::SymbolOwner) -> RawSemanticPools {
        RawSemanticPools {
            symbols: symbols.clone(),
            tables: RawSemanticTables {
                scheme_callable_owner: self.scheme_callable_owner,
                scheme_callable_count: self.scheme_callable_count,
                type_tags: self.type_tags.clone(),
                type_data: self.type_data.clone(),
                type_extra: self.type_extra.clone(),
                signature_data: self.signature_data.clone(),
                signature_extra: self.signature_extra.clone(),
                shapes: self.shapes.clone(),
                shape_fields: self.shape_fields.clone(),
            },
        }
    }

    pub(super) fn from_raw(raw: RawSemanticPools) -> (Self, crate::symbol::SymbolOwner) {
        let tables = raw.tables;
        (Self {
            identity: NEXT_SEMANTIC_POOL_IDENTITY.fetch_add(1, Ordering::Relaxed),
            scheme_callable_owner: tables.scheme_callable_owner,
            scheme_callable_count: tables.scheme_callable_count,
            type_tags: tables.type_tags,
            type_data: tables.type_data,
            type_extra: tables.type_extra,
            signature_data: tables.signature_data,
            signature_extra: tables.signature_extra,
            shapes: tables.shapes,
            shape_fields: tables.shape_fields,
            materialized_types: std::sync::OnceLock::new(),
        }, raw.symbols)
    }
}

/// The deepest level below `ty`, one per child relation.
fn type_height(ty: &Type) -> usize {
    let mut height = 0usize;
    ty.for_each_child(|child| {
        let below = 1 + type_height(child);
        if below > height { height = below; }
    });
    height
}

impl SemanticPools {
    pub(super) fn register_scheme_callable(&mut self) -> Result<crate::sema::types::SchemeCallableId, IrBuildError> {
        let index = self.scheme_callable_count;
        self.scheme_callable_count = index.checked_add(1).ok_or_else(|| IrBuildError::format("scheme_callable_overflow", None, 0, 0))?;
        Ok(self.scheme_callable_owner.id(index))
    }

    pub(super) fn scheme_callable_index(&self, id: crate::sema::types::SchemeCallableId) -> Result<u32, IrVerifyError> {
        let index = id.index_in(self.scheme_callable_owner).map_err(|_| IrVerifyError::new("semantic scheme callable belongs to another owner"))?;
        if index >= self.scheme_callable_count { return Err(IrVerifyError::new("semantic scheme callable index is out of bounds")); }
        Ok(index)
    }

    pub(super) fn scheme_callable_count(&self) -> usize { self.scheme_callable_count as usize }

    pub(super) fn scheme_callable_id(&self, index: u32) -> Result<crate::sema::types::SchemeCallableId, IrVerifyError> {
        if index >= self.scheme_callable_count { return Err(IrVerifyError::new("semantic scheme callable index is out of bounds")); }
        Ok(self.scheme_callable_owner.id(index))
    }
    pub(super) fn retained_bytes(&self) -> usize {
        size_of::<Self>()
            + self.type_tags.capacity() * size_of::<TypeTag>()
            + self.type_data.capacity() * size_of::<IrData>()
            + self.type_extra.capacity() * size_of::<u32>()
            + self.signature_data.capacity() * size_of::<IrData>()
            + self.signature_extra.capacity() * size_of::<u32>()
            + self.shapes.capacity() * size_of::<IrRange>()
            + self.shape_fields.capacity() * size_of::<Name>()
    }

    pub(super) fn shrink_to_fit(&mut self) {
        self.type_tags.shrink_to_fit();
        self.type_data.shrink_to_fit();
        self.type_extra.shrink_to_fit();
        self.signature_data.shrink_to_fit();
        self.signature_extra.shrink_to_fit();
        self.shapes.shrink_to_fit();
        self.shape_fields.shrink_to_fit();
    }

    pub(super) fn type_count(&self) -> usize {
        self.type_tags.len()
    }

    pub(super) fn identity(&self) -> u64 {
        self.identity
    }

    #[cfg(test)]
    pub(super) fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    pub(super) fn type_tag(&self, id: TypeId) -> Result<TypeTag, IrVerifyError> {
        self.type_tags
            .get(id.index())
            .copied()
            .ok_or_else(|| IrVerifyError::new("type id is out of bounds"))
    }
    pub(super) fn type_payload(&self, id: TypeId) -> Result<IrData, IrVerifyError> {
        self.type_data
            .get(id.index())
            .copied()
            .ok_or_else(|| IrVerifyError::new("type id is out of bounds"))
    }

    /// Whether a type carries the `UInt` constraint anywhere without
    /// materializing its tree. Wrapped, module and callable tags validate
    /// their payloads only while materializing, so those materialize; the
    /// rest walk the type ids under the same depth and work bounds
    /// `to_type` applies.
    pub(super) fn type_has_unsigned_constraint(&self, id: TypeId) -> Result<bool, IrVerifyError> {
        let mut budget = TypeMaterializationBudget::default();
        match self.unsigned_constraint_by_ids(id, 0, &mut budget)? {
            Some(found) => Ok(found),
            None => Ok(self.to_type(id)?.has_unsigned_constraint()),
        }
    }

    /// `Some(found)` when the walk covered the whole type, `None` when a tag
    /// whose payload a materialized type validates was reached.
    fn unsigned_constraint_by_ids(
        &self, id: TypeId, depth: usize, budget: &mut TypeMaterializationBudget,
    ) -> Result<Option<bool>, IrVerifyError> {
        budget.enter(depth)?;
        let tag = self.type_tag(id)?;
        let data = self.type_payload(id)?;
        let mut found = false;
        match tag {
            TypeTag::UInt => found = true,
            TypeTag::List | TypeTag::Stream | TypeTag::Optional | TypeTag::Set => {
                let Some(inner) = self.unsigned_constraint_child(data.lhs, depth, budget)? else { return Ok(None) };
                found = inner;
            }
            TypeTag::Map | TypeTag::Result => {
                let Some(left) = self.unsigned_constraint_child(data.lhs, depth, budget)? else { return Ok(None) };
                let Some(right) = self.unsigned_constraint_child(data.rhs, depth, budget)? else { return Ok(None) };
                found = left || right;
            }
            TypeTag::Union => {
                for raw in self.union_members(id)? {
                    let Some(member) = self.unsigned_constraint_child(*raw, depth, budget)? else { return Ok(None) };
                    found |= member;
                }
            }
            TypeTag::Record => {
                let (_, types) = self.record_fields(id)?;
                for raw in types {
                    let Some(field) = self.unsigned_constraint_child(*raw, depth, budget)? else { return Ok(None) };
                    found |= field;
                }
            }
            TypeTag::Validated => {
                if crate::sema::validated::Validation::from_code(data.rhs).is_none() { return Ok(None); }
                let Some(base) = self.unsigned_constraint_child(data.lhs, depth, budget)? else { return Ok(None) };
                found = base;
            }
            TypeTag::Nominal => {
                let base = TypeId::from_raw(data.lhs).ok_or_else(|| IrVerifyError::new("type child id is invalid"))?;
                if self.type_tag(base)? != TypeTag::Record { return Ok(None); }
                let Some(inner) = self.unsigned_constraint_child(data.lhs, depth, budget)? else { return Ok(None) };
                found = inner;
            }
            TypeTag::Bounded => {
                let base = TypeId::from_raw(data.lhs).ok_or_else(|| IrVerifyError::new("type child id is invalid"))?;
                if !matches!(self.type_tag(base)?, TypeTag::Int | TypeTag::UInt) { return Ok(None); }
                if crate::sema::validated::IntRange::new(self.bounds(id)?.0, self.bounds(id)?.1).is_none() { return Ok(None); }
                let Some(inner) = self.unsigned_constraint_child(data.lhs, depth, budget)? else { return Ok(None) };
                found = inner;
            }
            TypeTag::Function => {
                if data.rhs != 0 || crate::sema::types::CallableKind::from_encoded(data.lhs).is_none() {
                    return Err(IrVerifyError::new("function marker kind is invalid"));
                }
            }
            TypeTag::Module | TypeTag::ExactModule | TypeTag::Callable | TypeTag::SchemeCallable => {
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(found))
    }

    fn unsigned_constraint_child(
        &self, raw: u32, depth: usize, budget: &mut TypeMaterializationBudget,
    ) -> Result<Option<bool>, IrVerifyError> {
        let id = TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("type child id is invalid"))?;
        self.unsigned_constraint_by_ids(id, depth + 1, budget)
    }

    pub(super) fn unvalidated_type_id(&self, mut id: TypeId) -> Result<TypeId, IrVerifyError> {
        for _ in 0..=MAX_SEMANTIC_TYPE_DEPTH {
            match self.type_tag(id)? {
                TypeTag::Validated | TypeTag::Nominal | TypeTag::Bounded => id = verify_type_raw(self, self.type_data[id.index()].lhs, Some(id.index()))?,
                _ => return Ok(id),
            }
        }
        Err(IrVerifyError::new("semantic type nesting is too deep"))
    }

    pub(super) fn map_key_type_id(&self, id: TypeId) -> Result<Option<TypeId>, IrVerifyError> {
        let id = self.unvalidated_type_id(id)?;
        if self.type_tag(id)? != TypeTag::Map { return Ok(None); }
        verify_type_raw(self, self.type_data[id.index()].lhs, Some(id.index())).map(Some)
    }

    pub(super) fn is_generic_error_result(&self, id: TypeId) -> Result<bool, IrVerifyError> {
        if self.type_tag(id)? != TypeTag::Result {
            return Ok(false);
        }
        let error = TypeId::from_raw(self.type_data[id.index()].rhs)
            .ok_or_else(|| IrVerifyError::new("result error type id is invalid"))?;
        Ok(self.type_tag(error)? == TypeTag::Error)
    }

    #[cfg(test)]
    pub(super) fn set_signature_param_flags_for_test(&mut self, id: SignatureId, index: usize, flags: u32) {
        self.materialized_types = std::sync::OnceLock::new();
        let range = self.signature_data[id.index()].range().bounds(self.signature_extra.len()).unwrap();
        let effects = signature_effect_count(&self.signature_extra[range.clone()]).unwrap();
        self.signature_extra[range.start + 3 + effects + index * 3 + 2] = flags;
    }

    #[cfg(test)]
    pub(super) fn set_module_export_payload_for_test(
        &mut self,
        module: TypeId,
        name: Name,
        payload: u32,
    ) -> Result<(), IrVerifyError> {
        if !matches!(self.type_tag(module)?, TypeTag::Module | TypeTag::ExactModule) {
            return Err(IrVerifyError::new("type id does not denote a module"));
        }
        let data = self.type_data[module.index()];
        let shape = ShapeId::from_raw(data.lhs)
            .ok_or_else(|| IrVerifyError::new("module shape id is invalid"))?;
        let field_index = self
            .shape_fields(shape)?
            .iter()
            .position(|field| *field == name)
            .ok_or_else(|| IrVerifyError::new("module export name is absent"))?;
        let offset = (data.rhs as usize)
            .checked_add(
                field_index
                    .checked_mul(2)
                    .and_then(|index| index.checked_add(1))
                    .ok_or_else(|| IrVerifyError::new("module export payload offset overflows"))?,
            )
            .ok_or_else(|| IrVerifyError::new("module export payload offset overflows"))?;
        let word = self
            .type_extra
            .get_mut(offset)
            .ok_or_else(|| IrVerifyError::new("module export payload is out of bounds"))?;
        *word = payload;
        Ok(())
    }

    pub(super) fn signature_return_type(&self, id: SignatureId) -> Result<TypeId, IrVerifyError> {
        let payload = self.signature_payload(id)?;
        TypeId::from_raw(payload[0])
            .ok_or_else(|| IrVerifyError::new("signature return type id is invalid"))
    }

    pub(super) fn signature_effects(&self, id: SignatureId) -> Result<Option<Vec<Effect>>, IrVerifyError> {
        let payload = self.signature_payload(id)?;
        if payload[1] == IR_NONE { return Ok(None); }
        let effect_count = signature_effect_count(payload)?;
        if effect_count > Effect::ALL.len() {
            return Err(IrVerifyError::new("signature effects exceed the capability set"));
        }
        let effects = payload.get(3..3 + effect_count)
            .ok_or_else(|| IrVerifyError::new("signature effects are out of bounds"))?;
        let mut seen = 0u32;
        effects.iter().map(|raw| {
            let bit = 1u32.checked_shl(*raw).ok_or_else(|| IrVerifyError::new("signature effect is invalid"))?;
            if seen & bit != 0 { return Err(IrVerifyError::new("signature effect is repeated")); }
            seen |= bit;
            Ok(match *raw {
            value if value == EffectCode::Fs as u32 => Effect::Fs,
            value if value == EffectCode::Net as u32 => Effect::Net,
            value if value == EffectCode::Process as u32 => Effect::Process,
            value if value == EffectCode::Env as u32 => Effect::Env,
            value if value == EffectCode::Time as u32 => Effect::Time,
            value if value == EffectCode::Error as u32 => Effect::Error,
            value if value == EffectCode::Io as u32 => Effect::Io,
            _ => return Err(IrVerifyError::new("signature effect is invalid")),
        }) }).collect::<Result<Vec<_>, _>>().map(Some)
    }

    pub(super) fn signature_has_error_effect(
        &self,
        id: SignatureId,
    ) -> Result<bool, IrVerifyError> {
        let payload = self.signature_payload(id)?;
        let effect_count = signature_effect_count(payload)?;
        let effects = payload
            .get(3..3 + effect_count)
            .ok_or_else(|| IrVerifyError::new("signature effects are out of bounds"))?;
        Ok(effects.contains(&(EffectCode::Error as u32)))
    }

    pub(super) fn signature_matches_callable(
        &self,
        id: SignatureId,
        expected: &CallableType,
    ) -> Result<bool, IrVerifyError> {
        Ok(self.to_signature(id, 0)? == *expected)
    }

    pub(super) fn signature_fits_callable(
        &self,
        id: SignatureId,
        actual_kind: crate::sema::types::CallableKind,
        expected: &crate::sema::types::TypedCallable,
    ) -> Result<bool, IrVerifyError> {
        let actual = self.to_signature(id, 0)?;
        Ok(expected
            .mismatch(actual_kind, &actual, true)
            .is_none())
    }

    pub(super) fn callable_type_fits(
        &self,
        actual: &crate::sema::types::TypedCallable,
        expected: &crate::sema::types::TypedCallable,
    ) -> bool {
        expected.mismatch(actual.kind, &actual.sig, true).is_none()
    }

    pub(super) fn signature_param_count(&self, id: SignatureId) -> Result<usize, IrVerifyError> {
        Ok(self.signature_payload(id)?[2] as usize)
    }

    pub(super) fn signature_param(
        &self,
        id: SignatureId,
        index: usize,
    ) -> Result<(Name, TypeId, u32), IrVerifyError> {
        let payload = self.signature_payload(id)?;
        let effects = signature_effect_count(payload)?;
        let params = payload[2] as usize;
        if index >= params {
            return Err(IrVerifyError::new(
                "signature parameter index is out of bounds",
            ));
        }
        let start = 3 + effects + index * 3;
        let ty = TypeId::from_raw(payload[start + 1])
            .ok_or_else(|| IrVerifyError::new("signature parameter type id is invalid"))?;
        Ok((
            Name::from_symbol(Symbol::from_raw(payload[start])),
            ty,
            payload[start + 2],
        ))
    }

    pub(super) fn record_fields(&self, id: TypeId) -> Result<(&[Name], &[u32]), IrVerifyError> {
        if self.type_tag(id)? != TypeTag::Record {
            return Err(IrVerifyError::new("type id does not denote a record"));
        }
        let data = self.type_data[id.index()];
        let shape = ShapeId::from_raw(data.lhs)
            .ok_or_else(|| IrVerifyError::new("record shape id is invalid"))?;
        let fields = self.shape_fields(shape)?;
        let start = data.rhs as usize;
        let end = start
            .checked_add(fields.len())
            .ok_or_else(|| IrVerifyError::new("record type payload overflows"))?;
        let types = self
            .type_extra
            .get(start..end)
            .ok_or_else(|| IrVerifyError::new("record type payload is out of bounds"))?;
        Ok((fields, types))
    }

    pub(super) fn typed_callee_field_type(&self, id: TypeId, field: Name) -> Result<Option<TypeId>, IrVerifyError> {
        let Type::Module(module) = self.to_type(id)?.into_unvalidated() else {
            return self.field_type(id, field);
        };
        let Some(export @ ModuleExportType::Callable { .. }) = module.exports.get(&field) else {
            return self.field_type(id, field);
        };
        let Some(Type::Callable(callable)) = export.static_callable_value_type() else {
            return Ok(None);
        };
        for (index, tag) in self.type_tags.iter().enumerate() {
            if *tag != TypeTag::Callable { continue; }
            let data = self.type_data[index];
            if data.rhs != callable.kind as u32 { continue; }
            let signature = SignatureId::from_raw(data.lhs).ok_or_else(|| IrVerifyError::new("module callable type signature is invalid"))?;
            if self.signature_matches_callable(signature, &callable.sig)? {
                return TypeId::new(index).map(Some).map_err(|_| IrVerifyError::new("module callable type id overflows"));
            }
        }
        Ok(None)
    }

    /// Resolves checked fields on records and statically typed module exports.
    /// Optional module exports cannot prove a direct field read is callable.
    pub(super) fn field_type(
        &self,
        mut id: TypeId,
        field: Name,
    ) -> Result<Option<TypeId>, IrVerifyError> {
        for _ in 0..=self.type_tags.len() {
            let tag = self.type_tag(id)?;
            let data = self.type_data[id.index()];
            match tag {
                TypeTag::Validated | TypeTag::Nominal => {
                    id = TypeId::from_raw(data.lhs)
                        .ok_or_else(|| IrVerifyError::new("record base type id is invalid"))?;
                }
                TypeTag::Record => {
                    let (fields, types) = self.record_fields(id)?;
                    let Some(index) = fields.iter().position(|name| *name == field) else {
                        return Ok(None);
                    };
                    return TypeId::from_raw(types[index])
                        .map(Some)
                        .ok_or_else(|| IrVerifyError::new("record field type id is invalid"));
                }
                TypeTag::Module | TypeTag::ExactModule => {
                    let shape = ShapeId::from_raw(data.lhs)
                        .ok_or_else(|| IrVerifyError::new("module shape id is invalid"))?;
                    let fields = self.shape_fields(shape)?;
                    let Some(index) = fields.iter().position(|name| *name == field) else {
                        return Ok(None);
                    };
                    let index = u32::try_from(index)
                        .map_err(|_| IrVerifyError::new("module export index overflows"))?;
                    let offset = data
                        .rhs
                        .checked_add(index.checked_mul(2).ok_or_else(|| {
                            IrVerifyError::new("module export offset overflows")
                        })?)
                        .ok_or_else(|| IrVerifyError::new("module export offset overflows"))?
                        as usize;
                    let end = offset
                        .checked_add(2)
                        .ok_or_else(|| IrVerifyError::new("module export range overflows"))?;
                    let export = self
                        .type_extra
                        .get(offset..end)
                        .ok_or_else(|| IrVerifyError::new("module export is out of bounds"))?;
                    let header = ModuleExportHeader::decode(export[0])?;
                    if header.optional() {
                        return Ok(None);
                    }
                    return match header {
                        ModuleExportHeader::Value { .. } => TypeId::from_raw(export[1])
                            .map(Some)
                            .ok_or_else(|| IrVerifyError::new("module export type id is invalid")),
                        ModuleExportHeader::Callable { kind: callable_kind, .. } => {
                            let signature = SignatureId::from_raw(export[1]).ok_or_else(|| {
                                IrVerifyError::new("module export signature id is invalid")
                            })?;
                            let Some(index) = self.type_tags.iter().enumerate().find_map(
                                |(index, tag)| {
                                    (*tag == TypeTag::Callable
                                        && self
                                            .type_data
                                            .get(index)
                                            .is_some_and(|data| data.lhs == signature.raw() && data.rhs == callable_kind as u32))
                                    .then_some(index)
                                },
                            ) else {
                                return Ok(None);
                            };
                            TypeId::new(index).map(Some).map_err(|_| {
                                IrVerifyError::new("module callable type id overflows")
                            })
                        }
                        ModuleExportHeader::GenericCallable { .. } => {
                            crate::sema::types::CallableKind::from_encoded(export[1]).ok_or_else(|| IrVerifyError::new("generic module callable kind is invalid"))?;
                            Ok(None)
                        }
                    }
                }
                _ => return Ok(None),
            }
        }
        Err(IrVerifyError::new("field type graph contains a cycle"))
    }

    /// Exposes the payload so callers can prove a non-null branch before
    /// traversing its fields.
    pub(super) fn optional_payload_type(
        &self,
        id: TypeId,
    ) -> Result<Option<TypeId>, IrVerifyError> {
        if self.type_tag(id)? != TypeTag::Optional {
            return Ok(None);
        }
        TypeId::from_raw(self.type_data[id.index()].lhs)
            .map(Some)
            .ok_or_else(|| IrVerifyError::new("optional payload type id is invalid"))
    }

    pub(super) fn list_item_type_id(
        &self,
        mut id: TypeId,
    ) -> Result<Option<TypeId>, IrVerifyError> {
        for depth in 0..=MAX_SEMANTIC_TYPE_DEPTH {
            match self.type_tag(id)? {
                TypeTag::Validated | TypeTag::Nominal => {
                    id = verify_type_raw(self, self.type_data[id.index()].lhs, Some(id.index()))?;
                    if depth == MAX_SEMANTIC_TYPE_DEPTH {
                        return Err(IrVerifyError::new("semantic type nesting is too deep"));
                    }
                }
                TypeTag::List => {
                    return verify_type_raw(
                        self,
                        self.type_data[id.index()].lhs,
                        Some(id.index()),
                    )
                    .map(Some);
                }
                _ => return Ok(None),
            }
        }
        Err(IrVerifyError::new("semantic type nesting is too deep"))
    }

    /// The signature of a typed callable type.
    pub(super) fn typed_callable_signature(
        &self,
        id: TypeId,
    ) -> Result<SignatureId, IrVerifyError> {
        if !matches!(self.type_tag(id)?, TypeTag::Callable) {
            return Err(IrVerifyError::new(
                "type id does not denote a typed callable",
            ));
        }
        let signature = SignatureId::from_raw(self.type_data[id.index()].lhs)
            .ok_or_else(|| IrVerifyError::new("typed callable signature id is invalid"))?;
        if signature.index() >= self.signature_data.len() {
            return Err(IrVerifyError::new(
                "typed callable signature id is out of bounds",
            ));
        }
        Ok(signature)
    }

    pub(super) fn typed_callable_kind(&self, id: TypeId) -> Result<crate::sema::types::CallableKind, IrVerifyError> {
        self.typed_callable_signature(id)?;
        crate::sema::types::CallableKind::from_encoded(self.type_data[id.index()].rhs)
            .ok_or_else(|| IrVerifyError::new("typed callable kind is invalid"))
    }

    /// The member type ids of a union, in the order the union lists them.
    pub(super) fn union_members(&self, id: TypeId) -> Result<&[u32], IrVerifyError> {
        if self.type_tag(id)? != TypeTag::Union {
            return Err(IrVerifyError::new("type id does not denote a union"));
        }
        let data = self.type_data[id.index()];
        let start = data.rhs as usize;
        let end = start
            .checked_add(data.lhs as usize)
            .ok_or_else(|| IrVerifyError::new("union type payload overflows"))?;
        self.type_extra
            .get(start..end)
            .ok_or_else(|| IrVerifyError::new("union type payload is out of bounds"))
    }

    /// The bounds of a bounded integer type, lower and then upper.
    pub(super) fn bounds(&self, id: TypeId) -> Result<(i64, i64), IrVerifyError> {
        if self.type_tag(id)? != TypeTag::Bounded {
            return Err(IrVerifyError::new("type id does not denote a bounded type"));
        }
        let start = self.type_data[id.index()].rhs as usize;
        let words = start
            .checked_add(4)
            .and_then(|end| self.type_extra.get(start..end))
            .ok_or_else(|| IrVerifyError::new("bounded type payload is out of bounds"))?;
        let bound = |low: u32, high: u32| ((u64::from(high) << 32) | u64::from(low)) as i64;
        Ok((bound(words[0], words[1]), bound(words[2], words[3])))
    }

    /// Rewrites the first bounded type in the pool as a corrupted program
    /// would: to bounds that hold no value, or (`rebase`) to bound itself
    /// instead of an integer type. Reports whether the pool has one.
    #[cfg(test)]
    pub(super) fn corrupt_first_bounded_for_test(&mut self, rebase: bool) -> bool {
        self.materialized_types = std::sync::OnceLock::new();
        let Some(index) = self
            .type_tags
            .iter()
            .position(|tag| *tag == TypeTag::Bounded)
        else {
            return false;
        };
        if rebase {
            self.type_data[index].lhs = TypeId::new(index).expect("a type id").raw();
        } else {
            let words = self.type_data[index].rhs as usize;
            let (low, high) = self.type_extra.split_at_mut(words + 2);
            high[0] = low[words].wrapping_sub(1);
            high[1] = low[words + 1];
        }
        true
    }

    /// Rewrites the first union in the pool to claim a single member, as a
    /// corrupted program would, and reports whether the pool has a union.
    #[cfg(test)]
    pub(super) fn truncate_first_union_for_test(&mut self) -> bool {
        self.materialized_types = std::sync::OnceLock::new();
        let Some(index) = self.type_tags.iter().position(|tag| *tag == TypeTag::Union) else {
            return false;
        };
        self.type_data[index].lhs = 1;
        true
    }

    /// Marks the first parameter of the first typed callable's signature as
    /// defaulted, as a corrupted program would, and reports whether the pool
    /// has a typed callable with a parameter.
    #[cfg(test)]
    pub(super) fn default_first_typed_callable_param_for_test(&mut self) -> bool {
        self.materialized_types = std::sync::OnceLock::new();
        let Some(index) = self
            .type_tags
            .iter()
            .position(|tag| matches!(tag, TypeTag::Callable))
        else {
            return false;
        };
        let Some(signature) = SignatureId::from_raw(self.type_data[index].lhs) else {
            return false;
        };
        let range = self.signature_data[signature.index()];
        let Some(bounds) = range.range().bounds(self.signature_extra.len()) else {
            return false;
        };
        let payload = &mut self.signature_extra[bounds];
        let Ok(effects) = signature_effect_count(payload) else {
            return false;
        };
        if payload[2] == 0 {
            return false;
        }
        payload[3 + effects + 2] |= PARAM_DEFAULTED;
        true
    }

    /// Rewrites the first validated type in the pool as a corrupted program
    /// would: to name no validation, or (`rebase`) to validate its own
    /// element type instead of its base. Reports whether the pool has one.
    #[cfg(test)]
    pub(super) fn corrupt_first_validated_for_test(&mut self, rebase: bool) -> bool {
        self.materialized_types = std::sync::OnceLock::new();
        let Some(index) = self
            .type_tags
            .iter()
            .position(|tag| *tag == TypeTag::Validated)
        else {
            return false;
        };
        if rebase {
            let base = TypeId::from_raw(self.type_data[index].lhs).expect("a base type id");
            self.type_data[index].lhs = self.type_data[base.index()].lhs;
        } else {
            self.type_data[index].rhs = 0;
        }
        true
    }

    #[cfg(test)]
    pub(super) fn display_type(&self, id: TypeId) -> Result<String, IrVerifyError> {
        self.display_type_inner(id, 0)
    }

    pub(super) fn to_type(&self, id: TypeId) -> Result<Type, IrVerifyError> {
        self.to_type_with_budget(id, &mut TypeMaterializationBudget::default())
    }

    pub(super) fn to_type_with_budget(
        &self,
        id: TypeId,
        budget: &mut TypeMaterializationBudget,
    ) -> Result<Type, IrVerifyError> {
        self.to_type_cached(id, 0, budget)
    }

    /// Materializes `id` placed at `depth`, reusing a type already
    /// materialized under any other parent. A cached type is charged its
    /// expanded node count and checked for the same depth bound a fresh
    /// expansion would enforce, so sharing changes neither the budget nor the
    /// admitted types.
    fn to_type_cached(
        &self,
        id: TypeId,
        depth: usize,
        budget: &mut TypeMaterializationBudget,
    ) -> Result<Type, IrVerifyError> {
        if depth > MAX_SEMANTIC_TYPE_DEPTH {
            return Err(IrVerifyError::new("semantic type nesting is too deep"));
        }
        let slots = self
            .materialized_types
            .get_or_init(|| (0..self.type_tags.len()).map(|_| std::sync::OnceLock::new()).collect());
        let Some(slot) = slots.get(id.index()) else {
            return self.to_type_inner(id, depth, budget);
        };
        if let Some((ty, work, height)) = slot.get() {
            if depth.saturating_add(usize::from(*height)) > MAX_SEMANTIC_TYPE_DEPTH {
                return Err(IrVerifyError::new("semantic type nesting is too deep"));
            }
            budget.charge_expanded(*work)?;
            return Ok(ty.clone());
        }
        let start = budget.expanded_nodes;
        let ty = self.to_type_inner(id, depth, budget)?;
        let work = budget.expanded_nodes - start;
        let height = u16::try_from(type_height(&ty)).unwrap_or(u16::MAX);
        let (stored, _, _) = slot.get_or_init(|| (ty, work, height));
        Ok(stored.clone())
    }

    fn to_type_inner(
        &self,
        id: TypeId,
        depth: usize,
        budget: &mut TypeMaterializationBudget,
    ) -> Result<Type, IrVerifyError> {
        budget.enter(depth)?;
        let tag = self.type_tag(id)?;
        let data = self.type_data[id.index()];
        Ok(match tag {
            TypeTag::Any => Type::Any,
            TypeTag::ErasedRecord => Type::ErasedRecord,
            TypeTag::DynamicModule => Type::DynamicModule,
            TypeTag::Null => Type::Null,
            TypeTag::Bool => Type::Bool,
            TypeTag::Int => Type::Int,
            TypeTag::UInt => Type::UInt,
            TypeTag::Float => Type::Float,
            TypeTag::Duration => Type::Duration,
            TypeTag::Str => Type::Str,
            TypeTag::Bytes => Type::Bytes,
            TypeTag::Digest => Type::Digest,
            TypeTag::FsTree => Type::FsTree,
            TypeTag::Regex => Type::Regex,
            TypeTag::Path => Type::Path,
            TypeTag::List => Type::List(Box::new(self.to_type_child(data.lhs, depth, budget)?)),
            TypeTag::Map => Type::Map(
                Box::new(self.to_type_child(data.lhs, depth, budget)?),
                Box::new(self.to_type_child(data.rhs, depth, budget)?),
            ),
            TypeTag::Stream => Type::Stream(Box::new(self.to_type_child(data.lhs, depth, budget)?)),
            TypeTag::Set => Type::Set(Box::new(self.to_type_child(data.lhs, depth, budget)?)),
            TypeTag::Record => {
                let (names, raw_types) = self.record_fields(id)?;
                let mut fields = BTreeMap::new();
                for (name, raw) in names.iter().copied().zip(raw_types.iter().copied()) {
                    fields.insert(name, self.to_type_child(raw, depth, budget)?);
                }
                Type::Record(fields.into())
            }
            TypeTag::Module | TypeTag::ExactModule => {
                let shape = ShapeId::from_raw(data.lhs)
                    .ok_or_else(|| IrVerifyError::new("module shape id is invalid"))?;
                let names = self.shape_fields(shape)?;
                let start = data.rhs as usize;
                let len = names
                    .len()
                    .checked_mul(2)
                    .ok_or_else(|| IrVerifyError::new("module payload length overflows"))?;
                let exports = self
                    .type_extra
                    .get(start..start + len)
                    .ok_or_else(|| IrVerifyError::new("module payload is out of bounds"))?;
                let mut fields = BTreeMap::new();
                for (name, export) in names.iter().copied().zip(exports.as_chunks::<2>().0) {
                    let value = match ModuleExportHeader::decode(export[0])? {
                        ModuleExportHeader::Value { optional } => ModuleExportType::Value {
                            ty: self.to_type_child(export[1], depth, budget)?, optional,
                        },
                        ModuleExportHeader::Callable { kind, optional } => ModuleExportType::Callable {
                            kind,
                            sig: self.to_signature_with_budget(SignatureId::from_raw(export[1]).ok_or_else(|| IrVerifyError::new("module callable signature id is invalid"))?, depth + 1, budget)?,
                            optional,
                        },
                        ModuleExportHeader::GenericCallable { optional } => {
                            let kind = crate::sema::types::CallableKind::from_encoded(export[1]).ok_or_else(|| IrVerifyError::new("generic module callable kind is invalid"))?;
                            ModuleExportType::GenericCallable { kind, optional }
                        }
                    };
                    fields.insert(name, value);
                }
                Type::Module(Composite::new(crate::sema::types::ModuleType {
                    exports: fields,
                    exact: tag == TypeTag::ExactModule,
                    origin: crate::sema::types::ModuleOrigin::Unknown,
                }))
            }
            TypeTag::Result => Type::Result(
                Box::new(self.to_type_child(data.lhs, depth, budget)?),
                Box::new(self.to_type_child(data.rhs, depth, budget)?),
            ),
            TypeTag::Status => Type::Status,
            TypeTag::EnvPathList => Type::EnvPathList,
            TypeTag::Error => Type::Error,
            TypeTag::ErrorFamily => {
                Type::ErrorFamily(Name::from_symbol(Symbol::from_raw(data.lhs)))
            }
            TypeTag::ErrorVariant => Type::ErrorVariant {
                family: Name::from_symbol(Symbol::from_raw(data.lhs)),
                variant: Name::from_symbol(Symbol::from_raw(data.rhs)),
            },
            TypeTag::ErrorFacet => Type::ErrorFacet(Name::from_symbol(Symbol::from_raw(data.lhs))),
            TypeTag::ProcessError => Type::ProcessError,
            TypeTag::Function => Type::Function(crate::sema::types::CallableKind::from_encoded(data.lhs)
                .ok_or_else(|| IrVerifyError::new("function kind is invalid"))?),
            TypeTag::SchemeCallable => {
                if data.rhs != 0 { return Err(IrVerifyError::new("semantic scheme callable has invalid reserved data")); }
                Type::SchemeCallable(self.scheme_callable_id(data.lhs)?)
            }
            TypeTag::Callable => {
                Type::Callable(Composite::new(crate::sema::types::TypedCallable {
                    kind: self.typed_callable_kind(id)?,
                    sig: self.to_signature_with_budget(
                        self.typed_callable_signature(id)?,
                        depth + 1,
                        budget,
                    )?,
                }))
            }
            TypeTag::Command => Type::Command,
            TypeTag::ProcessHandle => Type::ProcessHandle,
            TypeTag::NetJob => Type::NetJob,
            TypeTag::FsRoot => Type::FsRoot,
            TypeTag::FsFile => Type::FsFile,
            TypeTag::SharedMap => Type::SharedMap,
            TypeTag::FsLock => Type::FsLock,
            TypeTag::SshSession => Type::SshSession,
            TypeTag::SqliteDb => Type::SqliteDb,
            TypeTag::TcpListener => Type::TcpListener,
            TypeTag::TcpConnection => Type::TcpConnection,
            TypeTag::UdpSocket => Type::UdpSocket,
            TypeTag::HttpStream => Type::HttpStream,
            TypeTag::Http2Connection => Type::Http2Connection,
            TypeTag::Unit => Type::Unit,
            TypeTag::Tag => Type::Tag(Name::from_symbol(Symbol::from_raw(data.lhs))),
            TypeTag::Optional => {
                Type::Optional(Box::new(self.to_type_child(data.lhs, depth, budget)?))
            }
            TypeTag::Validated => {
                let validation = Validation::from_code(data.rhs)
                    .ok_or_else(|| IrVerifyError::new("validated type names no validation"))?;
                Type::Validated(Box::new(
                    ValidatedType::new(
                        validation,
                        self.to_type_child(data.lhs, depth, budget)?,
                    )
                    .map_err(|_| {
                        IrVerifyError::new("validated type has a base its validation rejects")
                    })?,
                ))
            }
            TypeTag::Nominal => Type::Validated(Box::new(
                ValidatedType::new(
                    Validation::Nominal(Name::from_symbol(Symbol::from_raw(data.rhs))),
                    self.to_type_child(data.lhs, depth, budget)?,
                )
                .map_err(|_| IrVerifyError::new("nominal type is not over a record type"))?,
            )),
            TypeTag::Bounded => {
                let (low, high) = self.bounds(id)?;
                let range = crate::sema::validated::IntRange::new(low, high)
                    .ok_or_else(|| IrVerifyError::new("bounded type admits no value"))?;
                Type::bounded(range, self.to_type_child(data.lhs, depth, budget)?).map_err(|_| {
                    IrVerifyError::new("bounded type has a base its bounds do not fit")
                })?
            }
            TypeTag::Union => {
                let mut members = Vec::new();
                for raw in self.union_members(id)? {
                    members.push(self.to_type_child(*raw, depth, budget)?);
                }
                Type::Union(members)
            }
        })
    }

    fn to_type_child(
        &self,
        raw: u32,
        depth: usize,
        budget: &mut TypeMaterializationBudget,
    ) -> Result<Type, IrVerifyError> {
        let id = TypeId::from_raw(raw)
            .ok_or_else(|| IrVerifyError::new("type child id is invalid"))?;
        self.to_type_cached(id, depth + 1, budget)
    }

    fn to_signature(
        &self,
        id: SignatureId,
        depth: usize,
    ) -> Result<CallableType, IrVerifyError> {
        self.to_signature_with_budget(id, depth, &mut TypeMaterializationBudget::default())
    }

    pub(super) fn to_signature_with_budget(
        &self,
        id: SignatureId,
        depth: usize,
        budget: &mut TypeMaterializationBudget,
    ) -> Result<CallableType, IrVerifyError> {
        budget.enter(depth)?;
        let payload = self.signature_payload(id)?;
        let effect_count = signature_effect_count(payload)?;
        let param_count = payload[2] as usize;
        budget.charge(
            effect_count
                .checked_add(param_count)
                .ok_or_else(|| IrVerifyError::new("semantic signature expansion overflows"))?,
        )?;
        let effects = self.signature_effects(id)?;
        let mut params = Vec::with_capacity(param_count);
        for raw in payload[3 + effect_count..].as_chunks::<3>().0 {
            params.push(CallableParamType {
                name: Name::from_symbol(Symbol::from_raw(raw[0])),
                ty: self.to_type_cached(
                    TypeId::from_raw(raw[1])
                        .ok_or_else(|| IrVerifyError::new("parameter type id is invalid"))?,
                    depth + 1,
                    budget,
                )?,
                defaulted: raw[2] & PARAM_DEFAULTED != 0,
                rest: raw[2] & PARAM_REST != 0,
            });
        }
        Ok(CallableType {
            params,
            return_ty: Box::new(
                self.to_type_cached(
                    TypeId::from_raw(payload[0])
                        .ok_or_else(|| IrVerifyError::new("return type id is invalid"))?,
                    depth + 1,
                    budget,
                )?,
            ),
            effects: crate::sema::types::CallableEffects::from_clause(effects),
        })
    }

    #[cfg(test)]
    fn display_type_inner(&self, id: TypeId, depth: usize) -> Result<String, IrVerifyError> {
        if depth > MAX_SEMANTIC_TYPE_DEPTH {
            return Err(IrVerifyError::new("semantic type nesting is too deep"));
        }
        let tag = self.type_tag(id)?;
        let data = self.type_data[id.index()];
        let scalar = match tag {
            TypeTag::Any => Some("Any"),
            TypeTag::ErasedRecord => Some("Record"),
            TypeTag::DynamicModule => Some("Module"),
            TypeTag::Null => Some("Null"),
            TypeTag::Bool => Some("Bool"),
            TypeTag::Int => Some("Int"),
            TypeTag::UInt => Some("UInt"),
            TypeTag::Float => Some("Float"),
            TypeTag::Duration => Some("Duration"),
            TypeTag::Str => Some("Str"),
            TypeTag::Bytes => Some("Bytes"),
            TypeTag::Digest => Some("Digest"),
            TypeTag::FsTree => Some("FsTree"),
            TypeTag::Regex => Some("Regex"),
            TypeTag::Path => Some("Path"),
            TypeTag::Record => Some("Record"),
            TypeTag::Module | TypeTag::ExactModule => Some("Module"),
            TypeTag::Status => Some("Status"),
            TypeTag::EnvPathList => Some("EnvPathList"),
            TypeTag::Error => Some("Error"),
            TypeTag::ProcessError => Some("ProcessError"),
            TypeTag::Function => None,
            TypeTag::Command => Some("Command"),
            TypeTag::ProcessHandle => Some("ProcessHandle"),
            TypeTag::NetJob => Some("NetJob"),
            TypeTag::FsRoot => Some("FsRoot"),
            TypeTag::FsFile => Some("FsFile"),
            TypeTag::SharedMap => Some("SharedMap"),
            TypeTag::FsLock => Some("FsLock"),
            TypeTag::SshSession => Some("SshSession"),
            TypeTag::SqliteDb => Some("SqliteDb"),
            TypeTag::TcpListener => Some("TcpListener"),
            TypeTag::TcpConnection => Some("TcpConnection"),
            TypeTag::UdpSocket => Some("UdpSocket"),
            TypeTag::HttpStream => Some("HttpStream"),
            TypeTag::Http2Connection => Some("Http2Connection"),
            TypeTag::Unit => Some("Unit"),
            _ => None,
        };
        if let Some(name) = scalar {
            return Ok(name.to_string());
        }
        if tag.has_one_type() {
            let inner = TypeId::from_raw(data.lhs)
                .ok_or_else(|| IrVerifyError::new("inner type id is invalid"))?;
            let inner = self.display_type_inner(inner, depth + 1)?;
            return Ok(match tag {
                TypeTag::List => format!("List[{inner}]"),
                TypeTag::Stream => format!("Stream[{inner}]"),
                TypeTag::Set => format!("Set[{inner}]"),
                TypeTag::Optional => format!("{inner}?"),
                _ => unreachable!("one-type tags are exhaustive"),
            });
        }
        if tag.has_one_name() {
            return Ok(Name::from_symbol(Symbol::from_raw(data.lhs)).to_string());
        }
        match tag {
            TypeTag::Map => {
                let key = TypeId::from_raw(data.lhs)
                    .ok_or_else(|| IrVerifyError::new("map key type id is invalid"))?;
                let value = TypeId::from_raw(data.rhs)
                    .ok_or_else(|| IrVerifyError::new("map value type id is invalid"))?;
                let key = self.display_type_inner(key, depth + 1)?;
                let value = self.display_type_inner(value, depth + 1)?;
                Ok(if key == "Str" {
                    format!("Map[{value}]")
                } else {
                    format!("Map[{key}, {value}]")
                })
            }
            TypeTag::Result => {
                let ok = TypeId::from_raw(data.lhs)
                    .ok_or_else(|| IrVerifyError::new("result ok type id is invalid"))?;
                let err = TypeId::from_raw(data.rhs)
                    .ok_or_else(|| IrVerifyError::new("result error type id is invalid"))?;
                Ok(format!(
                    "Result[{}, {}]",
                    self.display_type_inner(ok, depth + 1)?,
                    self.display_type_inner(err, depth + 1)?
                ))
            }
            TypeTag::ErrorVariant => Ok(format!(
                "{}.{}",
                Name::from_symbol(Symbol::from_raw(data.lhs)),
                Name::from_symbol(Symbol::from_raw(data.rhs))
            )),
            TypeTag::Validated | TypeTag::Nominal | TypeTag::Bounded => {
                Ok(self
                    .to_type_inner(id, depth, &mut TypeMaterializationBudget::default())?
                    .to_string())
            }
            TypeTag::Union => {
                let mut members = Vec::new();
                for raw in self.union_members(id)? {
                    let member = TypeId::from_raw(*raw)
                        .ok_or_else(|| IrVerifyError::new("union member type id is invalid"))?;
                    members.push(self.display_type_inner(member, depth + 1)?);
                }
                Ok(format!("Union[{}]", members.join(", ")))
            }
            TypeTag::Function | TypeTag::Callable | TypeTag::SchemeCallable => {
                Ok(self
                    .to_type_inner(id, depth, &mut TypeMaterializationBudget::default())?
                    .to_string())
            }
            _ => Err(IrVerifyError::new("type tag has no display schema")),
        }
    }

    fn signature_payload(&self, id: SignatureId) -> Result<&[u32], IrVerifyError> {
        let range = *self
            .signature_data
            .get(id.index())
            .ok_or_else(|| IrVerifyError::new("signature id is out of bounds"))?;
        let bounds = range
            .range()
            .bounds(self.signature_extra.len())
            .ok_or_else(|| IrVerifyError::new("signature payload is out of bounds"))?;
        Ok(&self.signature_extra[bounds])
    }

    fn shape_fields(&self, id: ShapeId) -> Result<&[Name], IrVerifyError> {
        let range = *self
            .shapes
            .get(id.index())
            .ok_or_else(|| IrVerifyError::new("shape id is out of bounds"))?;
        let bounds = range
            .bounds(self.shape_fields.len())
            .ok_or_else(|| IrVerifyError::new("shape field range is out of bounds"))?;
        Ok(&self.shape_fields[bounds])
    }

    pub(super) fn verify(&self) -> Result<(), IrVerifyError> {
        if self.type_tags.len() != self.type_data.len() {
            return Err(IrVerifyError::new(
                "type tag and data columns have different lengths",
            ));
        }
        for shape in &self.shapes {
            if shape.bounds(self.shape_fields.len()).is_none() {
                return Err(IrVerifyError::new("shape field range is out of bounds"));
            }
        }
        for index in 0..self.signature_data.len() {
            let id = SignatureId::new(index)
                .map_err(|_| IrVerifyError::new("signature id overflows"))?;
            let payload = self.signature_payload(id)?;
            if payload.len() < 3 {
                return Err(IrVerifyError::new("signature payload ended early"));
            }
            verify_type_raw(self, payload[0], None)?;
            let effects = signature_effect_count(payload)?;
            let params = payload[2] as usize;
            let expected = 3usize
                .checked_add(effects)
                .and_then(|len| len.checked_add(params.checked_mul(3)?))
                .ok_or_else(|| IrVerifyError::new("signature payload length overflows"))?;
            if payload.len() != expected {
                return Err(IrVerifyError::new(
                    "signature parameter count does not match payload",
                ));
            }
            if payload[1] != IR_NONE
                && payload[3..3 + effects]
                    .iter()
                    .any(|effect| *effect > EffectCode::Io as u32)
            {
                return Err(IrVerifyError::new("signature effect is invalid"));
            }
            for param in payload[3 + effects..].as_chunks::<3>().0 {
                verify_type_raw(self, param[1], None)?;
                if param[2] & !(PARAM_DEFAULTED | PARAM_REST) != 0 {
                    return Err(IrVerifyError::new("signature parameter flags are invalid"));
                }
            }
        }
        for (index, (tag, data)) in self
            .type_tags
            .iter()
            .copied()
            .zip(self.type_data.iter().copied())
            .enumerate()
        {
            if tag.has_no_payload() {
                if data != IrData::ZERO {
                    return Err(IrVerifyError::new("scalar type has nonzero data"));
                }
                continue;
            }
            if tag.has_one_type() {
                let inner = verify_type_raw(self, data.lhs, Some(index))?;
                if data.rhs != 0 {
                    return Err(IrVerifyError::new("unary type has invalid data"));
                }
                // A set orders and compares its elements as map keys, so its
                // element type is one of the domains a key has. `Any` is the
                // element of a set known only by its kind, as it is the key
                // of such a map.
                if tag == TypeTag::Set
                    && !matches!(
                        self.type_tags[inner.index()],
                        TypeTag::Any
                            | TypeTag::Str
                            | TypeTag::Int
                            | TypeTag::UInt
                            | TypeTag::Bool
                            | TypeTag::Bytes
                            | TypeTag::Path
                            | TypeTag::Duration
                    )
                {
                    return Err(IrVerifyError::new(
                        "Set element type is not an ordered scalar domain",
                    ));
                }
                continue;
            }
            if tag.has_one_name() {
                if data.rhs != 0 {
                    return Err(IrVerifyError::new("named type has invalid data"));
                }
                continue;
            }
            match tag {
                TypeTag::Map | TypeTag::Result => {
                    verify_type_raw(self, data.lhs, Some(index))?;
                    verify_type_raw(self, data.rhs, Some(index))?;
                    if tag == TypeTag::Map {
                        let key = TypeId::from_raw(data.lhs).expect("verified key type id");
                        if !matches!(
                            self.type_tags[key.index()],
                            TypeTag::Any
                                | TypeTag::Str
                                | TypeTag::Int
                                | TypeTag::UInt
                                | TypeTag::Bool
                                | TypeTag::Bytes
                                | TypeTag::Path
                                | TypeTag::Duration
                        ) {
                            return Err(IrVerifyError::new(
                                "Map key type is not an ordered scalar domain",
                            ));
                        }
                    }
                }
                TypeTag::ErrorVariant => {}
                // A validated type is published only for a validation the
                // checker knows, over a base that validation applies to; the
                // runtime test of the type reads the base's representation.
                TypeTag::Validated => {
                    verify_type_raw(self, data.lhs, Some(index))?;
                    let id =
                        TypeId::new(index).map_err(|_| IrVerifyError::new("type id overflows"))?;
                    self.to_type(id)?;
                }
                // A nominal type is stored as the record it names, so its
                // base is a record type and nothing else; the runtime reads
                // a value of the type through that record's shape.
                TypeTag::Nominal => {
                    let base = verify_type_raw(self, data.lhs, Some(index))?;
                    if self.type_tags[base.index()] != TypeTag::Record {
                        return Err(IrVerifyError::new("nominal type is not over a record type"));
                    }
                }
                // A bounded type is stored as its base, so the base is the
                // `Int` or `UInt` row itself and nothing derived from one;
                // the bounds are a range that holds a value and that the
                // base can hold.
                TypeTag::Bounded => {
                    let base = verify_type_raw(self, data.lhs, Some(index))?;
                    if !matches!(self.type_tags[base.index()], TypeTag::Int | TypeTag::UInt) {
                        return Err(IrVerifyError::new(
                            "bounded type is not over an integer type",
                        ));
                    }
                    let id =
                        TypeId::new(index).map_err(|_| IrVerifyError::new("type id overflows"))?;
                    self.to_type(id)?;
                }
                // The checker never publishes a union it would have to
                // simplify, and the runtime tries members in order, so a
                // pool whose union has one member, repeats one, or lists a
                // type that accepts every value, `null`, or another union's
                // values was not produced by lowering. The one stream member is
                // the archive source of the registry, which a function that
                // passes its parameter on as that source takes as its type.
                TypeTag::Union => {
                    let id =
                        TypeId::new(index).map_err(|_| IrVerifyError::new("type id overflows"))?;
                    let members = self.union_members(id)?;
                    if members.len() < 2 {
                        return Err(IrVerifyError::new("union type has fewer than two members"));
                    }
                    for (position, raw) in members.iter().enumerate() {
                        let member = verify_type_raw(self, *raw, Some(index))?;
                        if matches!(
                            self.type_tags[member.index()],
                            TypeTag::Any
                                | TypeTag::Null
                                | TypeTag::Optional
                                | TypeTag::Stream
                                | TypeTag::Union
                        ) && !(self.type_tags[member.index()] == TypeTag::Stream
                            && self.to_type(id)? == crate::modules::signature::convert_type(&xsh_registry::signature::archive_source_type()))
                        {
                            return Err(IrVerifyError::new(
                                "union member type cannot be a member of a union",
                            ));
                        }
                        if members[..position].contains(raw) {
                            return Err(IrVerifyError::new("union type repeats a member"));
                        }
                    }
                }
                TypeTag::Record => {
                    let id =
                        TypeId::new(index).map_err(|_| IrVerifyError::new("type id overflows"))?;
                    let (_, fields) = self.record_fields(id)?;
                    for raw in fields {
                        verify_type_raw(self, *raw, Some(index))?;
                    }
                }
                TypeTag::Module | TypeTag::ExactModule => {
                    let shape = ShapeId::from_raw(data.lhs)
                        .ok_or_else(|| IrVerifyError::new("module shape id is invalid"))?;
                    let fields = self.shape_fields(shape)?;
                    let start = data.rhs as usize;
                    let len = fields
                        .len()
                        .checked_mul(2)
                        .ok_or_else(|| IrVerifyError::new("module payload length overflows"))?;
                    let end = start
                        .checked_add(len)
                        .ok_or_else(|| IrVerifyError::new("module payload range overflows"))?;
                    let exports = self
                        .type_extra
                        .get(start..end)
                        .ok_or_else(|| IrVerifyError::new("module payload is out of bounds"))?;
                    for export in exports.as_chunks::<2>().0 {
                        match ModuleExportHeader::decode(export[0])? {
                            ModuleExportHeader::GenericCallable { .. } => {
                                crate::sema::types::CallableKind::from_encoded(export[1]).ok_or_else(|| IrVerifyError::new("generic module callable kind is invalid"))?;
                            }
                            ModuleExportHeader::Value { .. } => { verify_type_raw(self, export[1], Some(index))?; }
                            ModuleExportHeader::Callable { .. } => {
                                let signature = SignatureId::from_raw(export[1]).ok_or_else(|| IrVerifyError::new("module export signature id is invalid"))?;
                                if signature.index() >= self.signature_data.len() { return Err(IrVerifyError::new("module export signature id is out of bounds")); }
                            }
                        }
                    }
                }
                TypeTag::Function => {
                    if data.rhs != 0 || crate::sema::types::CallableKind::from_encoded(data.lhs).is_none() {
                        return Err(IrVerifyError::new("function marker kind is invalid"));
                    }
                }
                TypeTag::SchemeCallable => {
                    if data.rhs != 0 { return Err(IrVerifyError::new("semantic scheme callable has invalid reserved data")); }
                    self.scheme_callable_id(data.lhs)?;
                }
                TypeTag::Callable => {
                    let id =
                        TypeId::new(index).map_err(|_| IrVerifyError::new("type id overflows"))?;
                    let signature = self.typed_callable_signature(id)?;
                    self.typed_callable_kind(id)?;
                    let count = self.signature_param_count(signature)?;
                    let mut defaulted = false;
                    for param in 0..count {
                        let (_, ty, flags) = self.signature_param(signature, param)?;
                        if flags & PARAM_REST != 0 {
                            if param + 1 != count || flags & PARAM_DEFAULTED != 0 || self.list_item_type_id(ty)?.is_none() {
                                return Err(IrVerifyError::new("typed callable rest parameter has an invalid layout"));
                            }
                        } else if flags & PARAM_DEFAULTED != 0 { defaulted = true; }
                        else if defaulted { return Err(IrVerifyError::new("typed callable required parameter follows a default")); }
                    }
                }
                _ => return Err(IrVerifyError::new("type tag has no verification schema")),
            }
        }
        Ok(())
    }
}

fn signature_effect_count(payload: &[u32]) -> Result<usize, IrVerifyError> {
    let raw = *payload
        .get(1)
        .ok_or_else(|| IrVerifyError::new("signature effect count is missing"))?;
    Ok(if raw == IR_NONE { 0 } else { raw as usize })
}

fn verify_type_raw(
    pools: &SemanticPools,
    raw: u32,
    before: Option<usize>,
) -> Result<TypeId, IrVerifyError> {
    let id = TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("type id is invalid"))?;
    if id.index() >= pools.type_tags.len() {
        return Err(IrVerifyError::new("type id is out of bounds"));
    }
    if before.is_some_and(|before| id.index() >= before) {
        return Err(IrVerifyError::new(
            "type child does not precede its owning type",
        ));
    }
    Ok(id)
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
enum EffectCode {
    Fs,
    Net,
    Process,
    Env,
    Time,
    Error,
    Io,
}

impl From<&Effect> for EffectCode {
    fn from(effect: &Effect) -> Self {
        match effect {
            Effect::Fs => Self::Fs,
            Effect::Net => Self::Net,
            Effect::Process => Self::Process,
            Effect::Env => Self::Env,
            Effect::Time => Self::Time,
            Effect::Error => Self::Error,
            Effect::Io => Self::Io,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum TypeKey {
    Scalar(TypeTag),
    Unary(TypeTag, TypeId),
    Pair(TypeTag, TypeId, TypeId),
    Named(TypeTag, Name),
    NamedPair(TypeTag, Name, Name),
    Aggregate(TypeTag, ShapeId, Box<[u32]>),
    /// Member type ids in the order the union lists them.
    Union(Box<[u32]>),
    Callable(crate::sema::types::CallableKind, SignatureId),
    SchemeCallable(u32),
    Function(crate::sema::types::CallableKind),
    /// A validation code and the base type it narrows.
    Validated(u32, TypeId),
    /// A nominal declaration's name and the record type it names.
    Nominal(Name, TypeId),
    /// The bounds of a bounded integer type and its base.
    Bounded(i64, i64, TypeId),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct SignatureParamKey {
    name: Name,
    ty: TypeId,
    flags: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SignatureParamParts {
    pub(super) name: Name,
    pub(super) ty: TypeId,
    pub(super) defaulted: bool,
    pub(super) rest: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct SignatureKey {
    return_type: TypeId,
    effects: Option<Box<[EffectCode]>>,
    params: Box<[SignatureParamKey]>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct SemanticCheckpoint {
    scheme_callables: u32,
    types: usize,
    type_extra: usize,
    signatures: usize,
    signature_extra: usize,
    shapes: usize,
    shape_fields: usize,
}

#[derive(Default)]
pub(super) struct SemanticPoolBuilder {
    types: FxHashMap<TypeKey, TypeId>,
    signatures: FxHashMap<SignatureKey, SignatureId>,
    shapes: FxHashMap<Box<[Name]>, ShapeId>,
    shared_types: FxHashMap<usize, (SharedTypeNode, TypeId)>,
}

enum SharedTypeNode {
    Record(crate::sema::types::RecordFields),
    Module(crate::sema::types::SharedModule),
    Callable(crate::sema::types::SharedCallable),
}

impl SharedTypeNode {
    fn of(ty: &Type) -> Option<Self> {
        match ty {
            Type::Record(fields) => Some(Self::Record(Composite::clone(fields))),
            Type::Module(module) => Some(Self::Module(Composite::clone(module))),
            Type::Callable(callable) => Some(Self::Callable(Composite::clone(callable))),
            _ => None,
        }
    }

    fn address(&self) -> usize {
        match self {
            Self::Record(fields) => crate::sema::types::Composite::as_ptr(fields) as usize,
            Self::Module(module) => crate::sema::types::Composite::as_ptr(module) as usize,
            Self::Callable(callable) => crate::sema::types::Composite::as_ptr(callable) as usize,
        }
    }
}

impl SemanticPoolBuilder {
    pub(super) fn checkpoint(&self, pools: &SemanticPools) -> SemanticCheckpoint {
        SemanticCheckpoint {
            scheme_callables: pools.scheme_callable_count,
            types: pools.type_tags.len(),
            type_extra: pools.type_extra.len(),
            signatures: pools.signature_data.len(),
            signature_extra: pools.signature_extra.len(),
            shapes: pools.shapes.len(),
            shape_fields: pools.shape_fields.len(),
        }
    }

    pub(super) fn rewind(&mut self, pools: &mut SemanticPools, checkpoint: SemanticCheckpoint) {
        pools.materialized_types = std::sync::OnceLock::new();
        pools.scheme_callable_count = checkpoint.scheme_callables;
        pools.type_tags.truncate(checkpoint.types);
        pools.type_data.truncate(checkpoint.types);
        pools.type_extra.truncate(checkpoint.type_extra);
        pools.signature_data.truncate(checkpoint.signatures);
        pools.signature_extra.truncate(checkpoint.signature_extra);
        pools.shapes.truncate(checkpoint.shapes);
        pools.shape_fields.truncate(checkpoint.shape_fields);
        self.types.retain(|_, id| id.index() < checkpoint.types);
        self.shared_types.retain(|_, (_, id)| id.index() < checkpoint.types);
        self.signatures
            .retain(|_, id| id.index() < checkpoint.signatures);
        self.shapes.retain(|_, id| id.index() < checkpoint.shapes);
    }

    pub(super) fn intern_type(
        &mut self,
        pools: &mut SemanticPools,
        ty: &Type,
    ) -> Result<TypeId, IrBuildError> {
        let Some(node) = SharedTypeNode::of(ty) else {
            return self.intern_type_structure(pools, ty);
        };
        let address = node.address();
        if let Some((_, id)) = self.shared_types.get(&address) {
            return Ok(*id);
        }
        let id = self.intern_type_structure(pools, ty)?;
        self.shared_types.insert(address, (node, id));
        Ok(id)
    }

    fn intern_type_structure(
        &mut self,
        pools: &mut SemanticPools,
        ty: &Type,
    ) -> Result<TypeId, IrBuildError> {
        let (key, data, extra) = match ty {
            Type::Inference(_) => {
                return Err(IrBuildError::format("unresolved_type", None, 0, 0));
            }
            Type::BuiltinParameter(_) | Type::Unknown | Type::Invalid => {
                return Err(IrBuildError::format("recovery_type", None, 0, 0));
            }
            Type::Any => scalar(TypeTag::Any),
            Type::ErasedRecord => scalar(TypeTag::ErasedRecord),
            Type::Null => scalar(TypeTag::Null),
            Type::Bool => scalar(TypeTag::Bool),
            Type::Int => scalar(TypeTag::Int),
            Type::UInt => scalar(TypeTag::UInt),
            Type::Float => scalar(TypeTag::Float),
            Type::Duration => scalar(TypeTag::Duration),
            Type::Str => scalar(TypeTag::Str),
            Type::Bytes => scalar(TypeTag::Bytes),
            Type::Digest => scalar(TypeTag::Digest),
            Type::FsTree => scalar(TypeTag::FsTree),
            Type::Regex => scalar(TypeTag::Regex),
            Type::Path => scalar(TypeTag::Path),
            Type::List(inner) => self.unary(pools, TypeTag::List, inner)?,
            Type::Map(key, value) => {
                let key = self.intern_type(pools, key)?;
                let value = self.intern_type(pools, value)?;
                (
                    TypeKey::Pair(TypeTag::Map, key, value),
                    IrData::new(key.raw(), value.raw()),
                    Vec::new(),
                )
            }
            Type::Stream(inner) => self.unary(pools, TypeTag::Stream, inner)?,
            Type::Set(inner) => self.unary(pools, TypeTag::Set, inner)?,
            Type::Record(fields) => {
                let names = fields.keys().copied().collect::<Vec<_>>();
                let shape = self.intern_shape(pools, &names)?;
                let mut words = Vec::with_capacity(fields.len());
                for field in fields.values() {
                    words.push(self.intern_type(pools, field)?.raw());
                }
                let key =
                    TypeKey::Aggregate(TypeTag::Record, shape, words.clone().into_boxed_slice());
                let start = checked_u32(pools.type_extra.len(), "semantic_extra_overflow")?;
                (key, IrData::new(shape.raw(), start), words)
            }
            Type::Module(exports) => {
                let names = exports.keys().copied().collect::<Vec<_>>();
                let shape = self.intern_shape(pools, &names)?;
                let mut words = Vec::with_capacity(exports.len() * 2);
                for export in exports.values() {
                    match export {
                        ModuleExportType::Value { ty, optional } => {
                            words.push(ModuleExportHeader::Value { optional: *optional }.encode());
                            words.push(self.intern_type(pools, ty)?.raw());
                        }
                        ModuleExportType::Callable { kind, sig, optional } => {
                            words.push(ModuleExportHeader::Callable { kind: *kind, optional: *optional }.encode());
                            words.push(self.intern_signature(pools, sig)?.raw());
                        }
                        ModuleExportType::GenericCallable { kind, optional } => {
                            words.push(ModuleExportHeader::GenericCallable { optional: *optional }.encode());
                            words.push(*kind as u32);
                        }
                    }
                }
                let tag = if exports.exact {
                    TypeTag::ExactModule
                } else {
                    TypeTag::Module
                };
                let key = TypeKey::Aggregate(tag, shape, words.clone().into_boxed_slice());
                let start = checked_u32(pools.type_extra.len(), "semantic_extra_overflow")?;
                (key, IrData::new(shape.raw(), start), words)
            }
            Type::DynamicModule => scalar(TypeTag::DynamicModule),
            Type::Result(ok, err) => {
                let ok = self.intern_type(pools, ok)?;
                let err = self.intern_type(pools, err)?;
                (
                    TypeKey::Pair(TypeTag::Result, ok, err),
                    IrData::new(ok.raw(), err.raw()),
                    Vec::new(),
                )
            }
            Type::Status => scalar(TypeTag::Status),
            Type::EnvPathList => scalar(TypeTag::EnvPathList),
            Type::Error => scalar(TypeTag::Error),
            Type::ErrorFamily(name) => named(TypeTag::ErrorFamily, *name),
            Type::ErrorVariant { family, variant } => (
                TypeKey::NamedPair(TypeTag::ErrorVariant, *family, *variant),
                IrData::new(family.symbol().raw(), variant.symbol().raw()),
                Vec::new(),
            ),
            Type::ErrorFacet(name) => named(TypeTag::ErrorFacet, *name),
            Type::ProcessError => scalar(TypeTag::ProcessError),
            Type::Function(kind) => (TypeKey::Function(*kind), IrData::new(*kind as u32, 0), Vec::new()),
            Type::Command => scalar(TypeTag::Command),
            Type::ProcessHandle => scalar(TypeTag::ProcessHandle),
            Type::NetJob => scalar(TypeTag::NetJob),
            Type::FsRoot => scalar(TypeTag::FsRoot),
            Type::FsFile => scalar(TypeTag::FsFile),
            Type::SharedMap => scalar(TypeTag::SharedMap),
            Type::FsLock => scalar(TypeTag::FsLock),
            Type::SshSession => scalar(TypeTag::SshSession),
            Type::SqliteDb => scalar(TypeTag::SqliteDb),
            Type::TcpListener => scalar(TypeTag::TcpListener),
            Type::TcpConnection => scalar(TypeTag::TcpConnection),
            Type::UdpSocket => scalar(TypeTag::UdpSocket),
            Type::HttpStream => scalar(TypeTag::HttpStream),
            Type::Http2Connection => scalar(TypeTag::Http2Connection),
            Type::Unit => scalar(TypeTag::Unit),
            Type::Tag(name) => named(TypeTag::Tag, *name),
            Type::Optional(inner) => self.unary(pools, TypeTag::Optional, inner)?,
            Type::Union(members) => {
                let mut words = Vec::with_capacity(members.len());
                for member in members {
                    words.push(self.intern_type(pools, member)?.raw());
                }
                let count = checked_u32(words.len(), "semantic_extra_overflow")?;
                let start = checked_u32(pools.type_extra.len(), "semantic_extra_overflow")?;
                (
                    TypeKey::Union(words.clone().into_boxed_slice()),
                    IrData::new(count, start),
                    words,
                )
            }
            Type::Validated(validated) => {
                let base = self.intern_type(pools, validated.base())?;
                match validated.validation() {
                    Validation::Nominal(name) => (
                        TypeKey::Nominal(name, base),
                        IrData::new(base.raw(), name.symbol().raw()),
                        Vec::new(),
                    ),
                    Validation::Range(range) => {
                        let start = checked_u32(pools.type_extra.len(), "semantic_extra_overflow")?;
                        let words = [range.low(), range.high()]
                            .into_iter()
                            .flat_map(|bound| [bound as u32, (bound >> 32) as u32])
                            .collect();
                        (
                            TypeKey::Bounded(range.low(), range.high(), base),
                            IrData::new(base.raw(), start),
                            words,
                        )
                    }
                    validation => {
                        let code = validation
                            .code()
                            .expect("a validation without a payload has a code");
                        (
                            TypeKey::Validated(code, base),
                            IrData::new(base.raw(), code),
                            Vec::new(),
                        )
                    }
                }
            }
            Type::Callable(callable) => {
                let signature = self.intern_signature(pools, &callable.sig)?;
                (
                    TypeKey::Callable(callable.kind, signature),
                    IrData::new(signature.raw(), callable.kind as u32),
                    Vec::new(),
                )
            }
            Type::SchemeCallable(id) => {
                let index = id.index_in(pools.scheme_callable_owner).map_err(|_| IrBuildError::format("foreign_scheme_callable_owner", None, 0, 0))?;
                if index >= pools.scheme_callable_count { return Err(IrBuildError::format("unknown_scheme_callable", None, 0, 0)); }
                (TypeKey::SchemeCallable(index), IrData::new(index, 0), Vec::new())
            }
        };
        if let Some(id) = self.types.get(&key) {
            return Ok(*id);
        }
        let id = TypeId::new(pools.type_tags.len())?;
        let tag = match &key {
            TypeKey::Scalar(tag)
            | TypeKey::Unary(tag, _)
            | TypeKey::Pair(tag, _, _)
            | TypeKey::Named(tag, _)
            | TypeKey::NamedPair(tag, _, _)
            | TypeKey::Aggregate(tag, _, _) => *tag,
            TypeKey::Union(_) => TypeTag::Union,
            TypeKey::Callable(_, _) => TypeTag::Callable,
            TypeKey::SchemeCallable(_) => TypeTag::SchemeCallable,
            TypeKey::Function(_) => TypeTag::Function,
            TypeKey::Validated(_, _) => TypeTag::Validated,
            TypeKey::Nominal(_, _) => TypeTag::Nominal,
            TypeKey::Bounded(_, _, _) => TypeTag::Bounded,
        };
        pools.type_tags.push(tag);
        pools.type_data.push(data);
        pools.type_extra.extend(extra);
        self.types.insert(key, id);
        Ok(id)
    }

    pub(super) fn intern_signature(
        &mut self,
        pools: &mut SemanticPools,
        signature: &CallableType,
    ) -> Result<SignatureId, IrBuildError> {
        let return_type = self.intern_type(pools, &signature.return_ty)?;
        let mut params = Vec::with_capacity(signature.params.len());
        for param in &signature.params {
            params.push(Self::signature_param_key(SignatureParamParts {
                name: param.name,
                ty: self.intern_type(pools, &param.ty)?,
                defaulted: param.defaulted,
                rest: param.rest,
            }));
        }
        let concrete_effects = signature.effects.concrete()
            .map_err(|_| IrBuildError::format("unresolved_effects", None, 0, 0))?;
        let effects = normalized_effects(concrete_effects.as_deref());
        self.intern_signature_key(
            pools,
            SignatureKey {
                return_type,
                effects,
                params: params.into_boxed_slice(),
            },
        )
    }

    pub(super) fn intern_signature_parts(
        &mut self,
        pools: &mut SemanticPools,
        params: &[SignatureParamParts],
        return_type: TypeId,
        effects: Option<&[Effect]>,
    ) -> Result<SignatureId, IrBuildError> {
        let params = params
            .iter()
            .copied()
            .map(Self::signature_param_key)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let effects = normalized_effects(effects);
        self.intern_signature_key(
            pools,
            SignatureKey {
                return_type,
                effects,
                params,
            },
        )
    }

    fn signature_param_key(param: SignatureParamParts) -> SignatureParamKey {
        let flags = (u32::from(param.defaulted) * PARAM_DEFAULTED)
            | (u32::from(param.rest) * PARAM_REST);
        SignatureParamKey {
            name: param.name,
            ty: param.ty,
            flags,
        }
    }

    fn unary(
        &mut self,
        pools: &mut SemanticPools,
        tag: TypeTag,
        inner: &Type,
    ) -> Result<(TypeKey, IrData, Vec<u32>), IrBuildError> {
        let inner = self.intern_type(pools, inner)?;
        Ok((
            TypeKey::Unary(tag, inner),
            IrData::new(inner.raw(), 0),
            Vec::new(),
        ))
    }

    fn intern_signature_key(
        &mut self,
        pools: &mut SemanticPools,
        key: SignatureKey,
    ) -> Result<SignatureId, IrBuildError> {
        if let Some(id) = self.signatures.get(&key) {
            return Ok(*id);
        }
        let id = SignatureId::new(pools.signature_data.len())?;
        let mut words = Vec::with_capacity(
            3 + key.effects.as_ref().map_or(0, |effects| effects.len()) + key.params.len() * 3,
        );
        words.push(key.return_type.raw());
        match &key.effects {
            None => words.push(IR_NONE),
            Some(effects) => {
                words.push(checked_u32(effects.len(), "effect_count_overflow")?);
            }
        }
        words.push(checked_u32(key.params.len(), "parameter_count_overflow")?);
        if let Some(effects) = &key.effects {
            words.extend(effects.iter().map(|effect| *effect as u32));
        }
        for param in &key.params {
            words.push(param.name.symbol().raw());
            words.push(param.ty.raw());
            words.push(param.flags);
        }
        let start = checked_u32(pools.signature_extra.len(), "semantic_extra_overflow")?;
        let len = checked_u32(words.len(), "semantic_extra_overflow")?;
        pools
            .signature_data
            .push(IrData::from_range(IrRange::new(start, len)));
        pools.signature_extra.extend(words);
        self.signatures.insert(key, id);
        Ok(id)
    }

    fn intern_shape(
        &mut self,
        pools: &mut SemanticPools,
        fields: &[Name],
    ) -> Result<ShapeId, IrBuildError> {
        if let Some(id) = self.shapes.get(fields) {
            return Ok(*id);
        }
        let id = ShapeId::new(pools.shapes.len())?;
        let start = checked_u32(pools.shape_fields.len(), "shape_field_overflow")?;
        let len = checked_u32(fields.len(), "shape_field_overflow")?;
        pools.shape_fields.extend_from_slice(fields);
        pools.shapes.push(IrRange::new(start, len));
        self.shapes.insert(fields.into(), id);
        Ok(id)
    }
}

fn scalar(tag: TypeTag) -> (TypeKey, IrData, Vec<u32>) {
    (TypeKey::Scalar(tag), IrData::ZERO, Vec::new())
}

fn named(tag: TypeTag, name: Name) -> (TypeKey, IrData, Vec<u32>) {
    (
        TypeKey::Named(tag, name),
        IrData::new(name.symbol().raw(), 0),
        Vec::new(),
    )
}

fn normalized_effects(effects: Option<&[Effect]>) -> Option<Box<[EffectCode]>> {
    effects.map(|effects| {
        let mut effects = effects.iter().map(EffectCode::from).collect::<Vec<_>>();
        effects.sort_unstable();
        effects.dedup();
        effects.into_boxed_slice()
    })
}

fn checked_u32(value: usize, construct: &'static str) -> Result<u32, IrBuildError> {
    u32::try_from(value).map_err(|_| IrBuildError::format(construct, None, 0, 0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn scheme_callable_pools_reject_foreign_handles_and_decode_destination_owners() {
        let mut source = super::SemanticPools::default();
        let mut destination = super::SemanticPools::default();
        let source_callable = source.register_scheme_callable().unwrap();
        let destination_callable = destination.register_scheme_callable().unwrap();
        assert_ne!(source_callable, destination_callable);
        assert_eq!(source.scheme_callable_index(source_callable).unwrap(), 0);
        assert_eq!(destination.scheme_callable_index(destination_callable).unwrap(), 0);
        assert!(source.scheme_callable_index(destination_callable).is_err());
        assert!(destination.scheme_callable_index(source_callable).is_err());
        let mut builder = super::SemanticPoolBuilder::default();
        let foreign = crate::sema::types::Type::SchemeCallable(source_callable);
        assert!(builder.intern_type(&mut destination, &foreign).is_err());
        let local = crate::sema::types::Type::SchemeCallable(destination_callable);
        let physical = builder.intern_type(&mut destination, &local).unwrap();
        assert_eq!(destination.to_type(physical).unwrap(), local);
        assert_ne!(destination.to_type(physical).unwrap(), foreign);
        assert!(destination.scheme_callable_id(1).is_err());
        destination.verify().unwrap();
    }

    #[test]
    fn typed_map_keys_semantic_pool_retains_both_types_and_rejects_float_keys() {
        let mut pools = super::SemanticPools::default();
        let mut builder = super::SemanticPoolBuilder::default();
        let float = builder
            .intern_type(&mut pools, &crate::sema::types::Type::Float)
            .unwrap();
        let map = crate::sema::types::Type::Map(
            Box::new(crate::sema::types::Type::UInt),
            Box::new(crate::sema::types::Type::Str),
        );
        let id = builder.intern_type(&mut pools, &map).unwrap();
        pools.verify().unwrap();
        assert_eq!(pools.to_type(id).unwrap(), map);
        assert_eq!(pools.display_type(id).unwrap(), "Map[UInt, Str]");
        pools.type_data[id.index()].lhs = float.raw();
        assert!(pools.verify().unwrap_err().message.contains("Map key type"));
    }

    use super::*;
    use crate::sema::types::{CallableParamType, CallableType};
    use std::collections::BTreeMap;

    #[test]
    fn to_type_rejects_semantic_type_graphs_beyond_nesting_limit() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut inner = TypeId::new(0).unwrap();
        for _ in 0..=MAX_SEMANTIC_TYPE_DEPTH {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::List);
            pools.type_data.push(IrData::new(inner.raw(), 0));
            inner = id;
        }
        pools.verify().unwrap();
        assert!(pools
            .to_type(inner)
            .unwrap_err()
            .message
            .contains("type nesting"));
    }

    #[test]
    fn to_type_accepts_semantic_type_graph_at_nesting_limit() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut inner = TypeId::new(0).unwrap();
        for _ in 0..MAX_SEMANTIC_TYPE_DEPTH {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::List);
            pools.type_data.push(IrData::new(inner.raw(), 0));
            inner = id;
        }
        pools.verify().unwrap();
        let mut expected = Type::Int;
        for _ in 0..MAX_SEMANTIC_TYPE_DEPTH {
            expected = Type::List(Box::new(expected));
        }
        assert_eq!(pools.to_type(inner).unwrap(), expected);
    }

    #[test]
    fn materialized_child_type_is_reused_by_another_parent() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let inner_ty = Type::Record(BTreeMap::from([
                (Name::intern("a"), Type::Int),
                (Name::intern("b"), Type::Str),
            ]).into());
            let inner = builder.intern_type(&mut pools, &inner_ty).unwrap();
            let outer_ty = Type::List(Box::new(inner_ty.clone()));
            let outer = builder.intern_type(&mut pools, &outer_ty).unwrap();
            pools.verify().unwrap();
            let cached_record = pools.to_type(inner).unwrap();
            let list = pools.to_type(outer).unwrap();
            let (Type::Record(cached_record), Type::List(item)) = (cached_record, list) else {
                panic!("record and list expected");
            };
            let Type::Record(item_record) = item.as_ref() else {
                panic!("list of record expected");
            };
            assert!(
                crate::sema::types::Composite::ptr_eq(&item_record, &cached_record),
                "materializing a list rebuilt its cached record instead of sharing it",
            );
        });
    }

    #[test]
    fn cached_child_materialization_keeps_the_nesting_limit() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut inner = TypeId::new(0).unwrap();
        for _ in 0..MAX_SEMANTIC_TYPE_DEPTH {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::List);
            pools.type_data.push(IrData::new(inner.raw(), 0));
            inner = id;
        }
        let outer = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::List);
        pools.type_data.push(IrData::new(inner.raw(), 0));
        pools.verify().unwrap();
        assert!(pools.to_type(inner).is_ok(), "a chain at the nesting limit materializes");
        let error = pools.to_type(outer).unwrap_err();
        assert!(error.message.contains("type nesting"), "{}", error.message);
    }

    #[test]
    fn to_type_rejects_exponential_expansion_of_shared_type_graphs() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut inner = TypeId::new(0).unwrap();
        let mut expanded_nodes = 1usize;
        while expanded_nodes <= MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::Result);
            pools
                .type_data
                .push(IrData::new(inner.raw(), inner.raw()));
            inner = id;
            expanded_nodes = 1 + 2 * expanded_nodes;
        }
        pools.verify().unwrap();
        assert!(pools
            .to_type(inner)
            .unwrap_err()
            .message
            .contains("work limit"));
    }

    #[test]
    fn list_item_type_id_reads_outer_shape_without_expanding_shared_item() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut item = TypeId::new(0).unwrap();
        let mut expanded_nodes = 1usize;
        while expanded_nodes <= MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::Result);
            pools
                .type_data
                .push(IrData::new(item.raw(), item.raw()));
            item = id;
            expanded_nodes = 1 + 2 * expanded_nodes;
        }
        let list = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::List);
        pools.type_data.push(IrData::new(item.raw(), 0));
        pools.verify().unwrap();

        assert!(pools
            .to_type(list)
            .unwrap_err()
            .message
            .contains("work limit"));
        assert_eq!(pools.list_item_type_id(list).unwrap(), Some(item));
    }

    #[test]
    fn list_item_type_id_unwraps_validated_lists_and_returns_none_for_other_types() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let int = TypeId::new(0).unwrap();
        let list = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::List);
        pools.type_data.push(IrData::new(int.raw(), 0));
        let validated = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::Validated);
        pools.type_data.push(IrData::new(
            list.raw(),
            Validation::NonEmpty.code().unwrap(),
        ));
        pools.verify().unwrap();

        assert_eq!(pools.list_item_type_id(validated).unwrap(), Some(int));
        assert_eq!(pools.list_item_type_id(int).unwrap(), None);
    }

    #[test]
    fn list_item_type_id_rejects_invalid_and_cyclic_type_references() {
        let pools = SemanticPools::default();
        assert!(pools
            .list_item_type_id(TypeId::new(0).unwrap())
            .unwrap_err()
            .message
            .contains("out of bounds"));

        let mut cyclic = SemanticPools::default();
        let id = TypeId::new(0).unwrap();
        cyclic.type_tags.push(TypeTag::Validated);
        cyclic.type_data.push(IrData::new(
            id.raw(),
            Validation::NonEmpty.code().unwrap(),
        ));
        assert!(cyclic
            .list_item_type_id(id)
            .unwrap_err()
            .message
            .contains("does not precede"));
    }

    #[test]
    fn list_item_type_id_enforces_semantic_nesting_limit() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let int = TypeId::new(0).unwrap();
        let mut nested = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::List);
        pools.type_data.push(IrData::new(int.raw(), 0));
        let validation = Validation::NonEmpty.code().unwrap();
        for _ in 0..=MAX_SEMANTIC_TYPE_DEPTH {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::Validated);
            pools.type_data.push(IrData::new(nested.raw(), validation));
            nested = id;
        }

        assert!(pools
            .list_item_type_id(nested)
            .unwrap_err()
            .message
            .contains("nesting is too deep"));
    }

    #[test]
    fn to_type_shared_budget_limits_aggregate_type_materialization() {
        let mut pools = SemanticPools::default();
        pools.type_tags.push(TypeTag::Int);
        pools.type_data.push(IrData::ZERO);
        let mut inner = TypeId::new(0).unwrap();
        let mut expanded_nodes = 1usize;
        while expanded_nodes <= MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK / 2 {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::Result);
            pools
                .type_data
                .push(IrData::new(inner.raw(), inner.raw()));
            inner = id;
            expanded_nodes = 1 + 2 * expanded_nodes;
        }
        pools.verify().unwrap();

        let mut budget = TypeMaterializationBudget::default();
        assert!(pools.to_type_with_budget(inner, &mut budget).is_ok());
        assert!(pools.to_type(inner).is_ok());
        assert!(pools
            .to_type_with_budget(inner, &mut budget)
            .unwrap_err()
            .message
            .contains("work limit"));
    }

    #[test]
    fn to_type_rejects_wide_union_beyond_materialization_work_limit() {
        let mut pools = SemanticPools::default();
        let member_count = MAX_SEMANTIC_TYPE_MATERIALIZATION_WORK;
        let offset = pools.type_extra.len() as u32;
        for index in 0..member_count {
            let id = TypeId::new(pools.type_tags.len()).unwrap();
            pools.type_tags.push(TypeTag::Tag);
            pools.type_data.push(IrData::new(index as u32 + 32, 0));
            pools.type_extra.push(id.raw());
        }
        let union = TypeId::new(pools.type_tags.len()).unwrap();
        pools.type_tags.push(TypeTag::Union);
        pools.type_data.push(IrData::new(member_count as u32, offset));

        assert!(pools
            .to_type(union)
            .unwrap_err()
            .message
            .contains("work limit"));
    }

    fn module_type(
        exports: BTreeMap<Name, ModuleExportType>,
    ) -> crate::sema::types::SharedModule {
        Composite::new(crate::sema::types::ModuleType::open(exports))
    }

    fn callable() -> CallableType {
        CallableType {
            params: vec![
                CallableParamType {
                    name: Name::intern("path"),
                    ty: Type::Path,
                    defaulted: false,
                    rest: false,
                },
                CallableParamType {
                    name: Name::intern("flags"),
                    ty: Type::List(Box::new(Type::Str)),
                    defaulted: true,
                    rest: false,
                },
            ],
            return_ty: Box::new(Type::Result(Box::new(Type::Int), Box::new(Type::Error))),
            effects: crate::sema::types::CallableEffects::finite([Effect::Fs, Effect::Error]),
        }
    }

    #[test]
    fn callable_kind_codec_preserves_markers_contracts_and_rejects_foreign_tags() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            for kind in [crate::sema::types::CallableKind::Pure, crate::sema::types::CallableKind::Proc, crate::sema::types::CallableKind::Stream] {
                let marker = Type::Function(kind);
                let marker_id = builder.intern_type(&mut pools, &marker).unwrap();
                let mut signature = callable();
                if kind == crate::sema::types::CallableKind::Stream {
                    signature.return_ty = Box::new(Type::Stream(Box::new(Type::Int)));
                    signature.effects = crate::sema::types::CallableEffects::finite([]);
                }
                let typed = Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind, sig: signature }));
                let typed_id = builder.intern_type(&mut pools, &typed).unwrap();
                pools.verify().unwrap();
                assert_eq!(pools.to_type(marker_id).unwrap(), marker);
                assert_eq!(pools.to_type(typed_id).unwrap(), typed);
                assert_eq!(pools.typed_callable_kind(typed_id).unwrap(), kind);
                let mut invalid = pools.clone();
                invalid.type_data[marker_id.index()].lhs = 3;
                assert!(invalid.verify().unwrap_err().message.contains("function marker kind"));
                let mut invalid = pools.clone();
                invalid.type_data[typed_id.index()].rhs = 3;
                assert!(invalid.verify().unwrap_err().message.contains("callable kind"));
            }
        });
    }

    #[test]
    fn module_callee_projection_uses_exact_invocation_contracts() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            for kind in [crate::sema::types::CallableKind::Pure, crate::sema::types::CallableKind::Proc] {
                let name = Name::intern("forwarded");
                let invocation = CallableType {
                    params: vec![CallableParamType { name: Name::intern("value"), ty: Type::Int, defaulted: false, rest: false }],
                    return_ty: Box::new(Type::Int),
                    effects: if kind == crate::sema::types::CallableKind::Pure { crate::sema::types::CallableEffects::finite([]) } else { crate::sema::types::CallableEffects::finite([Effect::Io, Effect::Error]) },
                };
                let mut declaration = invocation.clone();
                if kind == crate::sema::types::CallableKind::Pure { declaration.effects = crate::sema::types::CallableEffects::unknown(); }
                let module = Type::Module(Composite::new(crate::sema::types::ModuleType::exact(BTreeMap::from([(name, ModuleExportType::Callable { kind, sig: declaration, optional: false })]))));
                let mut pools = SemanticPools::default();
                let mut builder = SemanticPoolBuilder::default();
                let module_id = builder.intern_type(&mut pools, &module).unwrap();
                for mutation in 0..7 {
                    let mut wrong = crate::sema::types::TypedCallable { kind, sig: invocation.clone() };
                    match mutation {
                        0 => wrong.kind = if kind == crate::sema::types::CallableKind::Pure { crate::sema::types::CallableKind::Proc } else { crate::sema::types::CallableKind::Pure },
                        1 => wrong.sig.params[0].name = Name::intern("other"),
                        2 => wrong.sig.params[0].ty = Type::Str,
                        3 => wrong.sig.params[0].defaulted = true,
                        4 => { wrong.sig.params[0].rest = true; wrong.sig.params[0].ty = Type::List(Box::new(Type::Int)); },
                        5 => wrong.sig.return_ty = Box::new(Type::Str),
                        6 => wrong.sig.effects = if kind == crate::sema::types::CallableKind::Pure { crate::sema::types::CallableEffects::finite([Effect::Io]) } else { crate::sema::types::CallableEffects::finite([]) },
                        _ => unreachable!(),
                    }
                    builder.intern_type(&mut pools, &Type::Callable(Composite::new(wrong))).unwrap();
                    assert_eq!(pools.typed_callee_field_type(module_id, name).unwrap(), None, "{kind:?} mutation={mutation}");
                }
                let expected = builder.intern_type(&mut pools, &Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind, sig: invocation }))).unwrap();
                pools.verify().unwrap();
                assert_eq!(pools.typed_callee_field_type(module_id, name).unwrap(), Some(expected));
            }
        });
    }

    #[test]
    fn module_value_fields_resolve_exact_checked_callable_types() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let callable = CallableType {
                params: Vec::new(),
                return_ty: Box::new(Type::Unit),
                effects: crate::sema::types::CallableEffects::finite([]),
            };
            let typed = |pure| {
                Type::Callable(Composite::new(crate::sema::types::TypedCallable {
                    kind: if pure { crate::sema::types::CallableKind::Pure } else { crate::sema::types::CallableKind::Proc },
                    sig: callable.clone(),
                }))
            };
            let module = Type::Module(Composite::new(
                crate::sema::types::ModuleType::exact(BTreeMap::from([
                    (
                        Name::intern("handler"),
                        ModuleExportType::Value {
                            ty: typed(false),
                            optional: false,
                        },
                    ),
                    (
                        Name::intern("optional"),
                        ModuleExportType::Value {
                            ty: typed(false),
                            optional: true,
                        },
                    ),
                    (
                        Name::intern("proc_export"),
                        ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
                            sig: callable.clone(),
                            optional: false,
                        },
                    ),
                    (
                        Name::intern("pure_export"),
                        ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
                            sig: callable.clone(),
                            optional: false,
                        },
                    ),
                ])),
            ));
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let module_id = builder.intern_type(&mut pools, &module).unwrap();
            let proc_type = builder.intern_type(&mut pools, &typed(false)).unwrap();
            let pure_type = builder.intern_type(&mut pools, &typed(true)).unwrap();

            assert_eq!(
                pools.field_type(module_id, Name::intern("handler")),
                Ok(Some(proc_type))
            );
            assert_eq!(
                pools.field_type(module_id, Name::intern("proc_export")),
                Ok(Some(proc_type))
            );
            assert_eq!(
                pools.field_type(module_id, Name::intern("pure_export")),
                Ok(Some(pure_type))
            );
            assert_eq!(
                pools.field_type(module_id, Name::intern("optional")),
                Ok(None)
            );
        });
    }


    #[test]
    fn equal_types_signatures_and_shapes_share_compact_ids() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let fields = BTreeMap::from([
            (Name::intern("count"), Type::Int),
            (Name::intern("name"), Type::Str),
        ]);
        let record = Type::Record(fields.clone().into());
        let first = builder.intern_type(&mut pools, &record).unwrap();
        let second = builder
            .intern_type(&mut pools, &Type::Record(fields.into()))
            .unwrap();
        assert_eq!(first, second);

        let signature = callable();
        let first_signature = builder.intern_signature(&mut pools, &signature).unwrap();
        let second_signature = builder.intern_signature(&mut pools, &signature).unwrap();
        assert_eq!(first_signature, second_signature);
        let mut reordered_effects = signature.clone();
        reordered_effects.effects = crate::sema::types::CallableEffects::finite([Effect::Error, Effect::Fs, Effect::Fs]);
        assert_eq!(
            builder
                .intern_signature(&mut pools, &reordered_effects)
                .unwrap(),
            first_signature
        );

        let module = Type::Module(module_type(BTreeMap::from([
            (
                Name::intern("count"),
                ModuleExportType::Value {
                    ty: Type::Int,
                    optional: false,
                },
            ),
            (
                Name::intern("name"),
                ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
                    sig: callable(),
                    optional: false,
                },
            ),
        ])));
        let module_id = builder.intern_type(&mut pools, &module).unwrap();
        let record_shape = ShapeId::from_raw(pools.type_data[first.index()].lhs).unwrap();
        let module_shape = ShapeId::from_raw(pools.type_data[module_id.index()].lhs).unwrap();
        assert_eq!(record_shape, module_shape);
        assert_eq!(pools.shape_count(), 1);
        pools.verify().unwrap();
    }

    #[test]
    fn exact_module_types_keep_their_exactness_and_are_verified() {
        use crate::sema::types::ModuleType;
        let exports = BTreeMap::from([(
            Name::intern("count"),
            ModuleExportType::Value {
                ty: Type::Int,
                optional: false,
            },
        )]);
        let open = Type::Module(Composite::new(ModuleType::open(exports.clone())));
        let exact = Type::Module(Composite::new(ModuleType::exact(exports)));
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let open_id = builder.intern_type(&mut pools, &open).unwrap();
        let exact_id = builder.intern_type(&mut pools, &exact).unwrap();
        assert_ne!(open_id, exact_id);
        assert_eq!(pools.to_type(open_id).unwrap(), open);
        assert_eq!(pools.to_type(exact_id).unwrap(), exact);
        pools.verify().unwrap();

        let mut corrupted = pools.clone();
        let payload = corrupted.type_data[exact_id.index()].rhs as usize;
        corrupted.type_extra[payload] = 1 << 6;
        assert!(
            corrupted
                .verify()
                .unwrap_err()
                .message
                .contains("module export flags are invalid")
        );
    }

    #[test]
    fn module_callable_exports_round_trip_actual_kinds_and_reject_invalid_headers() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            for kind in [crate::sema::types::CallableKind::Pure, crate::sema::types::CallableKind::Proc, crate::sema::types::CallableKind::Stream] {
                let name = Name::intern("create");
                let module = Type::Module(Composite::new(crate::sema::types::ModuleType::exact(BTreeMap::from([(
                    name, ModuleExportType::Callable { kind, sig: callable(), optional: false },
                )]))));
                let mut pools = SemanticPools::default();
                let mut builder = SemanticPoolBuilder::default();
                let id = builder.intern_type(&mut pools, &module).unwrap();
                let expected = builder.intern_type(&mut pools, &Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind, sig: callable() }))).unwrap();
                pools.verify().unwrap();
                assert_eq!(pools.to_type(id).unwrap(), module);
                assert_eq!(pools.field_type(id, name).unwrap(), Some(expected));
                let payload = pools.type_data[id.index()].rhs as usize;
                for invalid in [1, 2, MODULE_EXPORT_CALLABLE | (3 << MODULE_EXPORT_CALLABLE_KIND_SHIFT), MODULE_EXPORT_CALLABLE | (1 << 6)] {
                    let mut forged = pools.clone();
                    forged.type_extra[payload] = invalid;
                    assert!(forged.verify().is_err());
                    assert!(forged.to_type(id).is_err());
                    assert!(forged.field_type(id, name).is_err());
                }
                let mut optional = pools.clone();
                optional.type_extra[payload] |= MODULE_EXPORT_OPTIONAL;
                optional.verify().unwrap();
                assert_eq!(optional.field_type(id, name).unwrap(), None);
            }
        });
    }

    #[test]
    fn generic_callable_module_exports_reject_invalid_kinds() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let module = Type::Module(Composite::new(crate::sema::types::ModuleType::exact(
                BTreeMap::from([(
                    Name::intern("identity"),
                    ModuleExportType::GenericCallable { kind: crate::sema::types::CallableKind::Pure, optional: false },
                )]),
            )));
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let id = builder.intern_type(&mut pools, &module).unwrap();
            pools.verify().unwrap();
            assert_eq!(pools.to_type(id).unwrap(), module);

            let payload = pools.type_data[id.index()].rhs as usize + 1;
            assert_eq!(pools.type_extra[payload], crate::sema::types::CallableKind::Pure as u32);
            let mut corrupted = pools.clone();
            corrupted.type_extra[payload] = IR_NONE;
            assert_eq!(
                corrupted.verify().unwrap_err().message,
                "generic module callable kind is invalid"
            );
        });
    }

    #[test]
    fn erased_record_and_module_facts_remain_distinct_from_empty_shapes() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let erased_record = builder
            .intern_type(&mut pools, &Type::ErasedRecord)
            .unwrap();
        let empty_record = builder
            .intern_type(&mut pools, &Type::Record(BTreeMap::new().into()))
            .unwrap();
        let dynamic_module = builder
            .intern_type(&mut pools, &Type::DynamicModule)
            .unwrap();
        let empty_module = builder
            .intern_type(&mut pools, &Type::Module(module_type(BTreeMap::new())))
            .unwrap();
        assert_ne!(erased_record, empty_record);
        assert_ne!(dynamic_module, empty_module);
        assert_eq!(pools.to_type(erased_record).unwrap(), Type::ErasedRecord);
        assert_eq!(
            pools.to_type(empty_record).unwrap(),
            Type::Record(BTreeMap::new().into())
        );
        assert_eq!(pools.to_type(dynamic_module).unwrap(), Type::DynamicModule);
        assert_eq!(
            pools.to_type(empty_module).unwrap(),
            Type::Module(module_type(BTreeMap::new()))
        );
        pools.verify().unwrap();
    }

    #[test]
    fn compact_types_render_like_owned_semantic_types() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let types = [
                Type::List(Box::new(Type::Optional(Box::new(Type::Path)))),
                Type::Result(Box::new(Type::Int), Box::new(Type::ProcessError)),
                Type::ErrorVariant {
                    family: Name::intern("BuildError"),
                    variant: Name::intern("Failed"),
                },
                Type::Record(BTreeMap::from([(Name::intern("value"), Type::Str)]).into()),
            ];
            for ty in types {
                let id = builder.intern_type(&mut pools, &ty).unwrap();
                assert_eq!(pools.display_type(id).unwrap(), ty.to_string());
            }
            pools.verify().unwrap();
        });
    }

    #[test]
    fn union_types_round_trip_in_member_order_and_reject_corruption() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let words = Type::Union(vec![Type::Str, Type::Path]);
        let reversed = Type::Union(vec![Type::Path, Type::Str]);
        let id = builder
            .intern_type(&mut pools, &Type::List(Box::new(words.clone())))
            .unwrap();
        let union = builder.intern_type(&mut pools, &words).unwrap();
        let other = builder.intern_type(&mut pools, &reversed).unwrap();
        // Member order is part of the type the runtime tries members in.
        assert_ne!(union, other);
        assert_eq!(builder.intern_type(&mut pools, &words).unwrap(), union);
        assert_eq!(pools.to_type(union).unwrap(), words);
        assert_eq!(pools.to_type(other).unwrap(), reversed);
        assert_eq!(pools.display_type(id).unwrap(), "List[Union[Str, Path]]");
        pools.verify().unwrap();

        let data = pools.type_data[union.index()];
        let any = builder.intern_type(&mut pools, &Type::Any).unwrap();
        let optional = builder
            .intern_type(&mut pools, &Type::Optional(Box::new(Type::Str)))
            .unwrap();
        pools.verify().unwrap();

        let mut one_member = pools.clone();
        one_member.type_data[union.index()].lhs = 1;
        assert!(one_member.verify().is_err());

        let mut out_of_bounds = pools.clone();
        out_of_bounds.type_data[union.index()].lhs = u32::MAX;
        assert!(out_of_bounds.verify().is_err());

        let mut repeated = pools.clone();
        repeated.type_extra[data.rhs as usize + 1] = repeated.type_extra[data.rhs as usize];
        assert!(repeated.verify().is_err());

        // A member must be a type lowering could have listed, and must
        // precede the union that lists it.
        for member in [any.raw(), optional.raw(), other.raw(), union.raw()] {
            let mut bad_member = pools.clone();
            bad_member.type_extra[data.rhs as usize] = member;
            assert!(bad_member.verify().is_err());
        }
    }

    #[test]
    fn only_the_archive_source_union_lists_a_stream() {
        let bytes = || Type::Stream(Box::new(Type::Bytes));
        let verifies = |members: Vec<Type>| {
            let mut pools = SemanticPools::default();
            SemanticPoolBuilder::default().intern_type(&mut pools, &Type::Union(members)).unwrap();
            pools.verify()
        };
        verifies(vec![Type::Path, Type::Bytes, bytes()]).unwrap();
        for members in [
            vec![Type::Path, bytes()],
            vec![Type::Bytes, Type::Path, bytes()],
            vec![Type::Path, Type::Bytes, Type::Str, bytes()],
            vec![Type::Path, Type::Bytes, Type::Stream(Box::new(Type::Str))],
            vec![Type::Path, Type::Bytes, bytes(), bytes()],
        ] {
            assert_eq!(verifies(members).unwrap_err().message, "union member type cannot be a member of a union");
        }
    }

    #[test]
    fn validated_types_round_trip_and_reject_corruption() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let names = Type::non_empty(Type::Str);
        let list = builder
            .intern_type(&mut pools, &Type::List(Box::new(Type::Str)))
            .unwrap();
        let id = builder.intern_type(&mut pools, &names).unwrap();
        // The validated type and its base are different types to the runtime.
        assert_ne!(id, list);
        assert_eq!(builder.intern_type(&mut pools, &names).unwrap(), id);
        assert_eq!(pools.to_type(id).unwrap(), names);
        assert_eq!(pools.display_type(id).unwrap(), "NonEmpty[Str]");
        pools.verify().unwrap();

        // A validation the checker does not know.
        let mut unknown_validation = pools.clone();
        unknown_validation.type_data[id.index()].rhs = 0;
        assert!(unknown_validation.verify().is_err());
        unknown_validation.type_data[id.index()].rhs = u32::MAX;
        assert!(unknown_validation.verify().is_err());

        // A base the validation does not apply to: `Str` is not a list.
        let text = builder.intern_type(&mut pools, &Type::Str).unwrap();
        let mut wrong_base = pools.clone();
        wrong_base.type_data[id.index()].lhs = text.raw();
        assert!(wrong_base.verify().is_err());

        // A base that does not precede the type, or is no type at all.
        for base in [id.raw(), 0, u32::MAX] {
            let mut bad_base = pools.clone();
            bad_base.type_data[id.index()].lhs = base;
            assert!(bad_base.verify().is_err());
        }

        // A validation over a scalar base round-trips the same way, and its
        // row cannot be read as the validation of another base.
        let rel = Type::rel_path();
        let rel_id = builder.intern_type(&mut pools, &rel).unwrap();
        pools.verify().unwrap();
        assert_eq!(pools.to_type(rel_id).unwrap(), rel);
        assert_eq!(pools.display_type(rel_id).unwrap(), "RelPath");
        assert_ne!(
            rel_id,
            builder.intern_type(&mut pools, &Type::Path).unwrap()
        );
        let mut swapped = pools.clone();
        swapped.type_data[rel_id.index()].rhs = Validation::NonEmpty.code().unwrap();
        assert!(swapped.verify().is_err());
    }

    // A nominal type's row names its declaration and the record type it is
    // the identity of. Two declarations over one record are two types, and
    // neither is the record.
    #[test]
    fn nominal_types_round_trip_and_reject_corruption() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut pools = SemanticPools::default();
            let mut builder = SemanticPoolBuilder::default();
            let record = Type::Record(
                [
                    (Name::intern("id"), Type::Str),
                    (Name::intern("version"), Type::Str),
                ]
                .into_iter()
                .collect::<BTreeMap<_, _>>()
                .into(),
            );
            let package = Type::nominal(Name::intern("Package"), record.clone()).unwrap();
            let release = Type::nominal(Name::intern("Release"), record.clone()).unwrap();
            let text = builder.intern_type(&mut pools, &Type::Str).unwrap();
            let list = builder
                .intern_type(&mut pools, &Type::List(Box::new(Type::Str)))
                .unwrap();
            let record_id = builder.intern_type(&mut pools, &record).unwrap();
            let package_id = builder.intern_type(&mut pools, &package).unwrap();
            let release_id = builder.intern_type(&mut pools, &release).unwrap();
            assert_ne!(package_id, record_id);
            assert_ne!(package_id, release_id);
            assert_eq!(
                builder.intern_type(&mut pools, &package).unwrap(),
                package_id
            );
            assert_eq!(pools.to_type(package_id).unwrap(), package);
            assert_eq!(pools.to_type(release_id).unwrap(), release);
            assert_eq!(pools.display_type(package_id).unwrap(), "Package");
            pools.verify().unwrap();

            // The row's name is the identity: renamed, it is the other type.
            let mut renamed = pools.clone();
            renamed.type_data[package_id.index()].rhs = Name::intern("Release").symbol().raw();
            assert_eq!(renamed.to_type(package_id).unwrap(), release);

            // A base that is not a record type.
            for base in [text, list] {
                let mut wrong_base = pools.clone();
                wrong_base.type_data[package_id.index()].lhs = base.raw();
                let error = wrong_base.verify().unwrap_err();
                assert!(
                    error
                        .message
                        .contains("nominal type is not over a record type"),
                    "{}",
                    error.message
                );
                assert!(wrong_base.to_type(package_id).is_err());
            }

            // A base that does not precede the type, or is no type at all.
            for base in [package_id.raw(), release_id.raw(), 0, u32::MAX] {
                let mut bad_base = pools.clone();
                bad_base.type_data[package_id.index()].lhs = base;
                assert!(bad_base.verify().is_err());
            }

            // A nominal row cannot be read as a validation by code, nor a
            // validation row as a nominal type.
            let mut as_validation = pools.clone();
            as_validation.type_tags[package_id.index()] = TypeTag::Validated;
            assert!(as_validation.verify().is_err());
            let names = builder
                .intern_type(&mut pools, &Type::non_empty(Type::Str))
                .unwrap();
            pools.verify().unwrap();
            let mut as_nominal = pools.clone();
            as_nominal.type_tags[names.index()] = TypeTag::Nominal;
            assert!(as_nominal.verify().is_err());
        });
    }

    #[test]
    fn set_types_round_trip_and_reject_corruption() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let names = Type::Set(Box::new(Type::Str));
        let id = builder.intern_type(&mut pools, &names).unwrap();
        let list = builder
            .intern_type(&mut pools, &Type::List(Box::new(Type::Str)))
            .unwrap();
        assert_ne!(id, list);
        assert_eq!(builder.intern_type(&mut pools, &names).unwrap(), id);
        assert_eq!(pools.to_type(id).unwrap(), names);
        assert_eq!(pools.display_type(id).unwrap(), "Set[Str]");
        pools.verify().unwrap();

        // An element type a set cannot order: a collection, a float, a
        // record.
        let float = builder.intern_type(&mut pools, &Type::Float).unwrap();
        let record = builder
            .intern_type(&mut pools, &Type::ErasedRecord)
            .unwrap();
        let other = builder
            .intern_type(&mut pools, &Type::Set(Box::new(Type::Int)))
            .unwrap();
        pools.verify().unwrap();
        for element in [list.raw(), float.raw(), record.raw()] {
            let mut bad_element = pools.clone();
            bad_element.type_data[other.index()].lhs = element;
            assert!(bad_element.verify().is_err());
        }

        // An element that does not precede the set, or is no type at all,
        // and a second data word the row does not have.
        for element in [id.raw(), 0, u32::MAX] {
            let mut bad_element = pools.clone();
            bad_element.type_data[id.index()].lhs = element;
            assert!(bad_element.verify().is_err());
        }
        let mut extra_word = pools.clone();
        extra_word.type_data[id.index()].rhs = 1;
        assert!(extra_word.verify().is_err());
    }

    // A bounded type's row names its base and its bounds. Other bounds, or
    // the same bounds over the other integer type, are another type.
    #[test]
    fn bounded_types_round_trip_and_reject_corruption() {
        use crate::sema::validated::IntRange;
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let bounded = |low, high, base| Type::bounded(IntRange::new(low, high).unwrap(), base);
        let port = bounded(1, 65535, Type::Int).unwrap();
        let offset = bounded(i64::MIN, -1, Type::Int).unwrap();
        let byte = bounded(0, 255, Type::UInt).unwrap();
        let int = builder.intern_type(&mut pools, &Type::Int).unwrap();
        let uint = builder.intern_type(&mut pools, &Type::UInt).unwrap();
        let text = builder.intern_type(&mut pools, &Type::Str).unwrap();
        let port_id = builder.intern_type(&mut pools, &port).unwrap();
        let offset_id = builder.intern_type(&mut pools, &offset).unwrap();
        let byte_id = builder.intern_type(&mut pools, &byte).unwrap();
        assert_ne!(port_id, int);
        assert_ne!(port_id, offset_id);
        assert_eq!(builder.intern_type(&mut pools, &port).unwrap(), port_id);
        assert_ne!(
            builder
                .intern_type(&mut pools, &bounded(0, 255, Type::Int).unwrap())
                .unwrap(),
            byte_id
        );
        for (id, ty) in [(port_id, &port), (offset_id, &offset), (byte_id, &byte)] {
            assert_eq!(&pools.to_type(id).unwrap(), ty);
        }
        assert_eq!(pools.display_type(port_id).unwrap(), "Int range 1..=65535");
        assert_eq!(pools.display_type(byte_id).unwrap(), "UInt range 0..=255");
        pools.verify().unwrap();

        // The row's bounds are the type: changed, it is another type.
        let words = pools.type_data[port_id.index()].rhs as usize;
        let mut narrowed = pools.clone();
        narrowed.type_extra[words + 2] = 1023;
        narrowed.verify().unwrap();
        assert_eq!(
            narrowed.to_type(port_id).unwrap(),
            bounded(1, 1023, Type::Int).unwrap()
        );

        // Bounds that hold no value.
        let mut empty = pools.clone();
        empty.type_extra[words + 2] = 0;
        assert!(empty.verify().is_err());
        assert!(empty.to_type(port_id).is_err());

        // Bounds the base cannot hold: a `UInt` is never negative.
        let mut negative = pools.clone();
        let byte_words = pools.type_data[byte_id.index()].rhs as usize;
        negative.type_extra[byte_words] = u32::MAX;
        negative.type_extra[byte_words + 1] = u32::MAX;
        assert!(negative.verify().is_err());

        // Bounds that are not in the pool.
        for offset in [pools.type_extra.len() as u32 - 3, u32::MAX] {
            let mut out_of_bounds = pools.clone();
            out_of_bounds.type_data[port_id.index()].rhs = offset;
            assert!(out_of_bounds.verify().is_err());
        }

        // A base that is not an integer type, including another bounded
        // type, that does not precede the type, or that is no type at all.
        for base in [
            text.raw(),
            port_id.raw(),
            offset_id.raw(),
            byte_id.raw(),
            0,
            u32::MAX,
        ] {
            let mut wrong_base = pools.clone();
            wrong_base.type_data[offset_id.index()].lhs = base;
            assert!(wrong_base.verify().is_err(), "base {base}");
        }
        let mut rebased = pools.clone();
        rebased.type_data[port_id.index()].lhs = uint.raw();
        rebased.verify().unwrap();
        assert_eq!(
            rebased.to_type(port_id).unwrap(),
            bounded(1, 65535, Type::UInt).unwrap()
        );

        // A bounded row cannot be read as a validation by code, nor a
        // validation row as a bounded type.
        let mut as_validation = pools.clone();
        as_validation.type_tags[port_id.index()] = TypeTag::Validated;
        assert!(as_validation.verify().is_err());
        let rel = builder.intern_type(&mut pools, &Type::rel_path()).unwrap();
        pools.verify().unwrap();
        let mut as_bounded = pools.clone();
        as_bounded.type_tags[rel.index()] = TypeTag::Bounded;
        assert!(as_bounded.verify().is_err());
    }

    #[test]
    fn recovery_types_never_become_executable_facts() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        for ty in [Type::Unknown, Type::Invalid] {
            let error = builder.intern_type(&mut pools, &ty).unwrap_err();
            assert_eq!(error.construct, "recovery_type");
        }
        assert_eq!(pools.type_count(), 0);
    }

    #[test]
    fn semantic_rewind_removes_rows_and_canonical_entries() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let int = builder.intern_type(&mut pools, &Type::Int).unwrap();
        let checkpoint = builder.checkpoint(&pools);
        let list = builder
            .intern_type(&mut pools, &Type::List(Box::new(Type::Int)))
            .unwrap();
        assert_ne!(int, list);
        builder.rewind(&mut pools, checkpoint);
        assert_eq!(pools.type_count(), 1);
        let rebuilt = builder
            .intern_type(&mut pools, &Type::List(Box::new(Type::Int)))
            .unwrap();
        assert_eq!(rebuilt, list);
        pools.verify().unwrap();
    }

    #[test]
    fn malformed_semantic_ids_and_ranges_are_rejected() {
        let mut pools = SemanticPools::default();
        let mut builder = SemanticPoolBuilder::default();
        let list = builder
            .intern_type(&mut pools, &Type::List(Box::new(Type::Int)))
            .unwrap();
        let signature = builder.intern_signature(&mut pools, &callable()).unwrap();
        builder
            .intern_type(
                &mut pools,
                &Type::Record(BTreeMap::from([(Name::intern("value"), Type::Int)]).into()),
            )
            .unwrap();
        pools.verify().unwrap();

        let mut bad_type = pools.clone();
        bad_type.type_data[list.index()].lhs = u32::MAX;
        assert!(bad_type.verify().is_err());

        let mut bad_signature = pools.clone();
        let range = bad_signature.signature_data[signature.index()].range();
        bad_signature.signature_extra[range.start as usize] = u32::MAX;
        assert!(bad_signature.verify().is_err());

        let mut bad_shape = pools;
        bad_shape.shapes[0].len = u32::MAX;
        assert!(bad_shape.verify().is_err());
    }
}
