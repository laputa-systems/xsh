use crate::sema::types::Composite;
use crate::diagnostic::DiagnosticCode;
use crate::map_key::MapKey;
use crate::sema::records::standard_record_type;
use crate::sema::check::CheckBundleView;
use crate::sema::types::{CallableParamType, CallableType, ModuleExportType, Type};
use crate::symbol::{Name, Symbol};
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaExprKind, ArenaExprOrRun, ArenaModuleContractEntryKind,
    ArenaProgram, ArenaRecordFieldKind, ArenaStmtKind, ArenaTypeDefBody, ArenaTypeExprTag,
    AstArena, ExprId, StmtId, TypeDefId, TypeExprId,
};
use crate::syntax::node::UnaryOp;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

/// A bounded literal value, independent of runtime bindings or evaluation.
/// Float bits preserve signed zero when deciding whether an explicit default
/// can be omitted without changing the constructed value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LiteralConstant {
    Null,
    Bool(bool),
    Int(i64),
    Float(u64),
    Duration(u64),
    Str(Arc<str>),
    Path(Arc<str>),
    Bytes(Arc<[u8]>),
    Regex(crate::syntax::arena::ArenaRegexLiteral),
    Tag {
        family: Name,
        variant: Name,
        fields: Arc<Vec<LiteralConstant>>,
    },
    EmptyMap,
    Map(Arc<BTreeMap<MapKey, LiteralConstant>>),
    List(Arc<Vec<LiteralConstant>>),
    Record(Arc<ConstantRecord>),
    /// The distinct elements, in the order a set visits them.
    Set(Arc<BTreeSet<MapKey>>),
}

#[derive(Clone, Debug)]
pub struct ConstantRecord {
    fields: BTreeMap<Name, LiteralConstant>,
    constructor: Option<Arc<ConstantRecordConstructor>>,
}

#[derive(Debug)]
struct ConstantRecordConstructor {
    nominal: Option<Name>,
    checked: OnceLock<CheckedRecordConstructor>,
}

pub(crate) enum ConstantRecordOrigin<'a> {
    Structural,
    Pending { nominal: Option<Name> },
    Checked(&'a CheckedRecordConstructor),
}

impl ConstantRecord {
    pub(super) fn structural(fields: BTreeMap<Name, LiteralConstant>) -> Self { Self { fields, constructor: None } }

    pub(crate) fn constructor_origin(&self) -> ConstantRecordOrigin<'_> {
        match &self.constructor {
            None => ConstantRecordOrigin::Structural,
            Some(constructor) => match constructor.checked.get() {
                None => ConstantRecordOrigin::Pending { nominal: constructor.nominal },
                Some(constructor) => ConstantRecordOrigin::Checked(constructor),
            },
        }
    }
}

impl std::ops::Deref for ConstantRecord {
    type Target = BTreeMap<Name, LiteralConstant>;
    fn deref(&self) -> &Self::Target { &self.fields }
}

impl PartialEq for ConstantRecord {
    fn eq(&self, other: &Self) -> bool { self.fields == other.fields }
}

impl Eq for ConstantRecord {}

fn map_key_retained_bytes(key: &MapKey) -> usize {
    match key {
        MapKey::Str(value) => value.len(),
        MapKey::Bytes(value) | MapKey::Path(value) => value.len(),
        MapKey::Int(_) | MapKey::Bool(_) | MapKey::Duration(_) => 0,
    }
}

impl LiteralConstant {
    fn same_prepared_source(&self, other: &Self) -> bool {
        let mut pending = vec![(self, other)];
        while let Some((left, right)) = pending.pop() {
            match (left, right) {
                (Self::Record(left), Self::Record(right)) => {
                    let same_constructor = match (left.constructor_origin(), right.constructor_origin()) {
                        (ConstantRecordOrigin::Structural, ConstantRecordOrigin::Structural) => true,
                        (ConstantRecordOrigin::Checked(left), ConstantRecordOrigin::Checked(right)) => left == right,
                        _ => false,
                    };
                    if !same_constructor || left.len() != right.len() { return false; }
                    for ((left_name, left), (right_name, right)) in left.iter().zip(right.iter()) {
                        if left_name != right_name { return false; }
                        pending.push((left, right));
                    }
                }
                (Self::List(left), Self::List(right)) => {
                    if left.len() != right.len() { return false; }
                    pending.extend(left.iter().zip(right.iter()));
                }
                (Self::Map(left), Self::Map(right)) => {
                    if left.len() != right.len() { return false; }
                    for ((left_key, left), (right_key, right)) in left.iter().zip(right.iter()) {
                        if left_key != right_key { return false; }
                        pending.push((left, right));
                    }
                }
                (Self::Tag { family: left_family, variant: left_variant, fields: left }, Self::Tag { family: right_family, variant: right_variant, fields: right }) => {
                    if left_family != right_family || left_variant != right_variant || left.len() != right.len() { return false; }
                    pending.extend(left.iter().zip(right.iter()));
                }
                _ if left != right => return false,
                _ => {}
            }
        }
        true
    }

    fn retained_bytes(&self) -> usize {
        use std::mem::size_of;

        let mut bytes = size_of::<Self>();
        match self {
            Self::Str(value) | Self::Path(value) => bytes += value.len(),
            Self::Bytes(value) => bytes += value.len(),
            Self::Regex(regex) => bytes += regex.pattern.len() + regex.source_text.len(),
            Self::List(values) | Self::Tag { fields: values, .. } => {
                bytes += size_of::<Vec<Self>>()
                    + values.capacity() * size_of::<Self>()
                    + values
                        .iter()
                        .map(|value| value.retained_bytes().saturating_sub(size_of::<Self>()))
                        .sum::<usize>();
            }
            Self::Map(values) => {
                bytes += size_of::<BTreeMap<MapKey, Self>>()
                    + values.len() * size_of::<(MapKey, Self)>()
                    + values.keys().map(map_key_retained_bytes).sum::<usize>()
                    + values
                        .values()
                        .map(|value| value.retained_bytes().saturating_sub(size_of::<Self>()))
                        .sum::<usize>();
            }
            Self::Record(values) => {
                bytes += size_of::<ConstantRecord>()
                    + values.constructor.as_ref().map_or(0, |constructor| size_of::<ConstantRecordConstructor>() + constructor.checked.get().map_or(0, |fact| fact.ty.retained_bytes() + fact.instance.arguments.capacity() * size_of::<Type>() + fact.instance.arguments.iter().map(Type::retained_bytes).sum::<usize>()))
                    + values.len() * size_of::<(Name, Self)>()
                    + values
                        .values()
                        .map(|value| value.retained_bytes().saturating_sub(size_of::<Self>()))
                        .sum::<usize>();
            }
            Self::Set(values) => {
                bytes += size_of::<BTreeSet<MapKey>>()
                    + values.len() * size_of::<MapKey>()
                    + values.iter().map(map_key_retained_bytes).sum::<usize>();
            }
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Float(_)
            | Self::Duration(_)
            | Self::EmptyMap => {}
        }
        bytes
    }

    fn map_key(&self) -> Option<MapKey> {
        Some(match self {
            Self::Str(value) => MapKey::Str(value.clone()),
            Self::Int(value) => MapKey::Int(*value),
            Self::Bool(value) => MapKey::Bool(*value),
            Self::Bytes(value) => MapKey::Bytes(value.clone()),
            Self::Path(value) => MapKey::Path(Arc::from(value.as_bytes())),
            Self::Duration(value) => MapKey::Duration(*value),
            _ => return None,
        })
    }

    pub fn in_type(self, expected: &Type) -> Self {
        match (self, expected) {
            (Self::Record(values), Type::Map(key, item)) if matches!(key.as_ref(), Type::Str) => {
                Self::Map(Arc::new(
                    values
                        .iter()
                        .map(|(name, value)| {
                            (
                                MapKey::from(name.as_str().as_str()),
                                value.clone().in_type(item),
                            )
                        })
                        .collect(),
                ))
            }
            (Self::Map(values), Type::Map(_, item)) => Self::Map(Arc::new(
                values
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone().in_type(item)))
                    .collect(),
            )),
            (Self::List(values), Type::List(item)) => Self::List(Arc::new(
                values
                    .iter()
                    .cloned()
                    .map(|value| value.in_type(item))
                    .collect(),
            )),
            (Self::Record(values), Type::Record(fields)) => Self::Record(Arc::new(ConstantRecord {
                fields: values.iter().map(|(name, value)| {
                    (*name, fields.get(name).map_or_else(|| value.clone(), |ty| value.clone().in_type(ty)))
                }).collect(),
                constructor: values.constructor.clone(),
            })),
            (Self::Str(text), Type::Path) => Self::Path(text),
            (value, Type::Optional(inner)) => value.in_type(inner),
            (value, Type::Validated(validated)) => value.in_type(validated.base()),
            (value, _) => value,
        }
    }

    pub fn analyze(
        arena: &AstArena,
        expr: ExprId,
        bindings: &FxHashMap<Name, Self>,
    ) -> Option<Self> {
        Self::analyze_prepared(arena, expr, bindings, &FxHashMap::default())
    }

    fn analyze_prepared(
        arena: &AstArena,
        expr: ExprId,
        bindings: &FxHashMap<Name, Self>,
        prepared: &FxHashMap<ExprId, Self>,
    ) -> Option<Self> {
        Self::analyze_depth(arena, expr, bindings, prepared, 0)
    }

    fn analyze_depth(
        arena: &AstArena,
        expr: ExprId,
        bindings: &FxHashMap<Name, Self>,
        prepared: &FxHashMap<ExprId, Self>,
        depth: usize,
    ) -> Option<Self> {
        if depth > 128 {
            return None;
        }
        if let Some(value) = prepared.get(&expr) {
            return Some(value.clone());
        }
        let value = match arena.expr_kind(expr) {
            ArenaExprKind::Null => Self::Null,
            ArenaExprKind::Bool(value) => Self::Bool(value),
            ArenaExprKind::Int(value) => Self::Int(arena.int_literal(value).value()?),
            ArenaExprKind::Float(value) => {
                Self::Float(arena.float_literal(value).value()?.to_bits())
            }
            ArenaExprKind::Duration(value) => {
                Self::Duration(arena.duration_literal(value).millis()?)
            }
            ArenaExprKind::Str(value) => Self::Str(arena.string_literal(value).clone()),
            ArenaExprKind::PathStr(value) => Self::Path(arena.string_literal(value).clone()),
            ArenaExprKind::Bytes(value) => Self::Bytes(arena.bytes_literal(value).clone()),
            ArenaExprKind::Regex(id) => Self::Regex(arena.regex_literal(id).clone()),
            ArenaExprKind::Ident(name) => bindings.get(&name)?.clone(),
            ArenaExprKind::Field { base, name } => {
                let Self::Record(values) =
                    Self::analyze_depth(arena, base, bindings, prepared, depth + 1)?
                else {
                    return None;
                };
                values.get(&name)?.clone()
            }
            ArenaExprKind::Unary { op, expr } => match (
                op,
                Self::analyze_depth(arena, expr, bindings, prepared, depth + 1)?,
            ) {
                (UnaryOp::Neg, Self::Int(value)) => Self::Int(value.checked_neg()?),
                (UnaryOp::Neg, Self::Float(value)) => {
                    Self::Float((-f64::from_bits(value)).to_bits())
                }
                (UnaryOp::Not, Self::Bool(value)) => Self::Bool(!value),
                _ => return None,
            },
            ArenaExprKind::Binary { op, left, right } => fold_constant_binary(
                op,
                Self::analyze_depth(arena, left, bindings, prepared, depth + 1)?,
                Self::analyze_depth(arena, right, bindings, prepared, depth + 1)?,
            )?,
            ArenaExprKind::List(items) => Self::List(Arc::new(
                arena
                    .list_elements(items)
                    .map(|item| {
                        if item.splice_span.is_some() {
                            None
                        } else {
                            Self::analyze_depth(arena, item.value, bindings, prepared, depth + 1)
                        }
                    })
                    .collect::<Option<Vec<_>>>()?,
            )),
            ArenaExprKind::Record(fields)
                if arena
                    .record_fields(fields)
                    .iter()
                    .any(|field| matches!(field.kind, ArenaRecordFieldKind::Computed { .. })) =>
            {
                let mut values = BTreeMap::new();
                for field in arena.record_fields(fields) {
                    let (key, value) = match field.kind {
                        ArenaRecordFieldKind::Path { .. } => return None,
                        ArenaRecordFieldKind::Computed { key, value, .. } => {
                            let key =
                                Self::analyze_depth(arena, key, bindings, prepared, depth + 1)?
                                    .map_key()?;
                            (
                                key,
                                Self::analyze_depth(arena, value, bindings, prepared, depth + 1)?,
                            )
                        }
                        ArenaRecordFieldKind::Named { name, value, .. } => (
                            MapKey::from(name.as_str().as_str()),
                            Self::analyze_depth(arena, value, bindings, prepared, depth + 1)?,
                        ),
                        ArenaRecordFieldKind::Shorthand { name, .. } => (
                            MapKey::from(name.as_str().as_str()),
                            bindings.get(&name)?.clone(),
                        ),
                        ArenaRecordFieldKind::Spread { expr: value, .. } => {
                            match Self::analyze_depth(arena, value, bindings, prepared, depth + 1)?
                            {
                                Self::Map(entries) => values.extend(
                                    entries
                                        .iter()
                                        .map(|(key, value)| (key.clone(), value.clone())),
                                ),
                                Self::EmptyMap => {}
                                _ => return None,
                            }
                            continue;
                        }
                    };
                    values.insert(key, value);
                }
                Self::Map(Arc::new(values))
            }
            ArenaExprKind::Record(fields) => {
                let mut values = BTreeMap::new();
                for field in arena.record_fields(fields) {
                    let (name, value) = match field.kind {
                        ArenaRecordFieldKind::Named { name, value, .. } => (
                            name,
                            Self::analyze_depth(arena, value, bindings, prepared, depth + 1)?,
                        ),
                        ArenaRecordFieldKind::Shorthand { name, .. } => {
                            (name, bindings.get(&name)?.clone())
                        }
                        ArenaRecordFieldKind::Spread { expr, .. } => {
                            let Self::Record(fields) =
                                Self::analyze_depth(arena, expr, bindings, prepared, depth + 1)?
                            else {
                                return None;
                            };
                            for (name, value) in fields.iter() {
                                if values.insert(*name, value.clone()).is_some() {
                                    return None;
                                }
                            }
                            continue;
                        }
                        ArenaRecordFieldKind::Computed { .. }
                        | ArenaRecordFieldKind::Path { .. } => return None,
                    };
                    if values.insert(name, value).is_some() {
                        return None;
                    }
                }
                Self::Record(Arc::new(ConstantRecord::structural(values)))
            }
            ArenaExprKind::GlobStr(_)
            | ArenaExprKind::FmtString(_)
            | ArenaExprKind::PathFmtString(_)
            | ArenaExprKind::Item
            | ArenaExprKind::ListComp { .. }
            | ArenaExprKind::MapComp { .. }
            | ArenaExprKind::If { .. }
            | ArenaExprKind::Match { .. }
            | ArenaExprKind::PatternTest { .. }
            | ArenaExprKind::PatternCondition { .. }
            | ArenaExprKind::Call { .. }
            | ArenaExprKind::ValuePipelineCall { .. }
            | ArenaExprKind::NullSafeField { .. }
            | ArenaExprKind::Index { .. }
            | ArenaExprKind::Slice { .. }
            | ArenaExprKind::EnvString(_)
            | ArenaExprKind::EnvPathList
            | ArenaExprKind::Pipeline { .. }
            | ArenaExprKind::StructuredPipeline { .. }
            | ArenaExprKind::Run(_)
            | ArenaExprKind::Spawn(_)
            | ArenaExprKind::Wait(_)
            | ArenaExprKind::Try(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ValueBlock(_)
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::ResourceScope { .. } => return None,
        };
        constant_size_within_limit(&value).then_some(value)
    }
}

/// A checked schema application failed before a concrete type was published.
#[derive(Clone, Debug)]
pub struct SchemaTypeError {
    pub code: DiagnosticCode,
    pub message: String,
}

impl SchemaTypeError {
    fn new(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A builtin error family's name denotes the family wherever a type is
/// written, as the checker resolves it, even where a declaration reuses it.
pub(crate) fn is_builtin_error_family(name: Name) -> bool {
    static NAMES: std::sync::LazyLock<Vec<Name>> = std::sync::LazyLock::new(||
        xsh_registry::errors::builtin_error_families().into_iter().map(|family| Name::intern(family.name)).collect());
    NAMES.contains(&name)
}

fn bounded_type_size(ty: Type) -> Result<Type, SchemaTypeError> {
    if ty.exceeds_type_size_limit() {
        return Err(SchemaTypeError::new(
            DiagnosticCode::CheckTypeSize,
            "type exceeds the supported size",
        ));
    }
    Ok(ty)
}

/// Checked application identity is retained separately from the structural
/// record type. Parameters absent from fields still constrain construction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SchemaInstance<T = Type> {
    pub definition: TypeDefId,
    pub arguments: Vec<T>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SchemaComponent {
    Field(Name),
    Item,
    Value,
    Key,
    Optional,
    Success,
    Error,
    CallableParameter(Name),
    CallableReturn,
    /// A union member, by its position in the union as written.
    UnionMember(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckedRecordConstructor<T = Type> {
    pub instance: SchemaInstance<T>,
    pub ty: T,
}

#[derive(Clone, Debug)]
pub struct RecordConstructorInference {
    pub instance: SchemaInstance,
    pub ty: Type,
    pub expectation: SchemaExpectation,
}

/// Application provenance follows the same field and container boundaries as
/// an independently checked annotation, including aliases and private owners.
///
/// The children are shared: expectation trees follow every binding and call
/// signature through the checker's scope snapshots and are cloned far more
/// often than they change, so a clone copies the root and a change copies one
/// level (`Arc::make_mut`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SchemaExpectation<T = Type> {
    pub instances: Vec<SchemaInstance<T>>,
    pub children: Arc<BTreeMap<SchemaComponent, SchemaExpectation<T>>>,
}

impl<T> Default for SchemaExpectation<T> {
    fn default() -> Self { Self { instances: Vec::new(), children: Arc::new(BTreeMap::new()) } }
}

impl SchemaExpectation {
    pub(crate) fn map_ground_types(&mut self, map: &mut impl FnMut(&mut Type)) {
        self.map_arguments(map);
    }
}

impl<T: Clone + PartialEq> SchemaExpectation<T> {
    /// Visits a schema's arguments before its children, and children in
    /// descending component order; callers that intern while mapping rely on it.
    pub(crate) fn map_arguments(&mut self, map: &mut impl FnMut(&mut T)) {
        if let Some(mapped) = self.mapped_arguments(map) { *self = mapped; }
    }

    fn mapped_arguments(&self, map: &mut impl FnMut(&mut T)) -> Option<Self> {
        let mut instances: Option<Vec<SchemaInstance<T>>> = None;
        for (instance_index, instance) in self.instances.iter().enumerate() {
            for (argument_index, argument) in instance.arguments.iter().enumerate() {
                let mut mapped = argument.clone();
                map(&mut mapped);
                if mapped != *argument {
                    instances.get_or_insert_with(|| self.instances.clone())[instance_index].arguments[argument_index] = mapped;
                }
            }
        }
        let mut children: Option<BTreeMap<SchemaComponent, Self>> = None;
        for (component, child) in self.children.iter().rev() {
            if let Some(mapped) = child.mapped_arguments(map) {
                children.get_or_insert_with(|| self.children.as_ref().clone()).insert(*component, mapped);
            }
        }
        if instances.is_none() && children.is_none() { return None; }
        Some(Self {
            instances: instances.unwrap_or_else(|| self.instances.clone()),
            children: children.map_or_else(|| Arc::clone(&self.children), Arc::new),
        })
    }
}

impl<T> SchemaExpectation<T> {
    pub(crate) fn is_vacuous(&self) -> bool {
        let mut pending = vec![self];
        while let Some(schema) = pending.pop() {
            if !schema.instances.is_empty() {
                return false;
            }
            pending.extend(schema.children.values());
        }
        true
    }
}

impl<T: Clone> SchemaExpectation<T> {
    pub(crate) fn map<U>(&self, map: &mut impl FnMut(&T) -> U) -> SchemaExpectation<U> {
        match self.try_map(&mut |ty| Ok::<_, !>(map(ty))) {
            Ok(schema) => schema,
            Err(never) => match never {},
        }
    }

    pub(crate) fn try_map<U, E>(&self, map: &mut impl FnMut(&T) -> Result<U, E>) -> Result<SchemaExpectation<U>, E> {
        let instances = self.instances.iter().map(|instance| Ok(SchemaInstance {
            definition: instance.definition,
            arguments: instance.arguments.iter().map(&mut *map).collect::<Result<_, E>>()?,
        })).collect::<Result<_, E>>()?;
        let children = self.children.iter().map(|(&component, child)| Ok((component, child.try_map(map)?))).collect::<Result<_, E>>()?;
        Ok(SchemaExpectation { instances, children: Arc::new(children) })
    }

    pub fn merge(&mut self, concrete: &Self) {
        let mut instances = concrete.instances.clone();
        instances.extend(
            self.instances
                .iter()
                .filter(|instance| {
                    !concrete
                        .instances
                        .iter()
                        .any(|other| other.definition == instance.definition)
                })
                .cloned(),
        );
        self.instances = instances;
        for (component, context) in concrete.children.iter() {
            Arc::make_mut(&mut self.children)
                .entry(*component)
                .or_default()
                .merge(context);
        }
    }

    pub fn insert_child(&mut self, component: SchemaComponent, child: Self) {
        Arc::make_mut(&mut self.children).insert(component, child);
    }

    pub fn value_context(&self) -> &Self {
        self.children
            .get(&SchemaComponent::Optional)
            .map_or(self, Self::value_context)
    }
}

/// One expectation walk over an annotation. A definition applied to the same
/// arguments and argument expectations has the same expectation, so each
/// application is expanded once: nested applications such as `P[P[T]]` would
/// otherwise expand every level twice.
#[derive(Default)]
struct ExpectationWalk {
    active: Vec<TypeDefId>,
    known: FxHashMap<TypeDefId, Vec<(Vec<Type>, Vec<SchemaExpectation>, SchemaExpectation)>>,
}

impl ExpectationWalk {
    fn known(&self, id: TypeDefId, arguments: &[Type], contexts: &[SchemaExpectation]) -> Option<SchemaExpectation> {
        if arguments.is_empty() { return None; }
        self.known.get(&id)?.iter()
            .find(|(known_arguments, known_contexts, _)| known_arguments == arguments && known_contexts == contexts)
            .map(|(_, _, expectation)| expectation.clone())
    }

    fn remember(&mut self, id: TypeDefId, arguments: &[Type], contexts: &[SchemaExpectation], expectation: &SchemaExpectation) {
        if arguments.is_empty() { return; }
        self.known.entry(id).or_default().push((arguments.to_vec(), contexts.to_vec(), expectation.clone()));
    }
}

/// Schema symbols are resolved in their defining lexical module. Imported
/// aliases select an exported symbol; they never inspect a runtime record.
#[derive(Clone, Debug, Default)]
pub struct RecordConstructors {
    instances: Arc<Mutex<Vec<(TypeDefId, Vec<Type>, Type)>>>,
    definitions: FxHashMap<(Option<Name>, Name), TypeDefId>,
    imports: FxHashMap<(Option<Name>, Name), Name>,
    exports: FxHashSet<(Option<Name>, Name)>,
    error_types: FxHashMap<(Option<Name>, Name), Type>,
    namespaces: FxHashMap<TypeDefId, Option<Name>>,
    nominal_names: FxHashMap<TypeDefId, Name>,
    defaults: FxHashMap<TypeDefId, BTreeMap<Name, LiteralConstant>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RecordConstructorTemplate {
    pub(crate) definition: TypeDefId,
    pub(crate) callable: Arc<crate::sema::schemes::CallableScheme>,
}


impl RecordConstructors {
    pub(crate) fn map_ground_types(&self, map: &mut impl FnMut(&mut Type)) -> Self {
        let mut instances = self.instances.lock().expect("record constructor cache lock poisoned").clone();
        for (_, arguments, result) in &mut instances {
            for argument in arguments { map(argument); }
            map(result);
        }
        let mut mapped = self.clone();
        mapped.instances = Arc::new(Mutex::new(instances));
        for ty in mapped.error_types.values_mut() { map(ty); }
        mapped
    }

    #[cfg(test)]
    pub(crate) fn instance_facts_for_test(&self) -> Vec<(TypeDefId, Vec<Type>, Type)> {
        self.instances
            .lock()
            .expect("record constructor cache lock poisoned")
            .clone()
    }

    pub(super) fn instance_count(&self) -> usize {
        self.instances
            .lock()
            .expect("record constructor cache lock poisoned")
            .len()
    }

    /// Keep only schema instances admitted after the owner's visible facts were installed.
    pub(super) fn instance_facts_since(&self, start: usize) -> Self {
        let instances = self
            .instances
            .lock()
            .expect("record constructor cache lock poisoned");
        let appended = instances
            .get(start..)
            .unwrap_or_else(|| panic!("record constructor cache shrank from {start}"))
            .to_vec();
        Self {
            instances: Arc::new(Mutex::new(appended)),
            ..Self::default()
        }
    }

    pub(super) fn detached(&self) -> Self {
        Self {
            instances: Arc::new(Mutex::new(
                self.instances
                    .lock()
                    .expect("record constructor cache lock poisoned")
                    .clone(),
            )),
            definitions: self.definitions.clone(),
            imports: self.imports.clone(),
            exports: self.exports.clone(),
            error_types: self.error_types.clone(),
            namespaces: self.namespaces.clone(),
            nominal_names: self.nominal_names.clone(),
            defaults: self.defaults.clone(),
        }
    }

    pub(super) fn merge_visible(&mut self, other: &Self) -> Self {
        merge_owned_map(&mut self.definitions, &other.definitions);
        merge_owned_map(&mut self.imports, &other.imports);
        self.exports.extend(other.exports.iter().copied());
        merge_owned_map(&mut self.error_types, &other.error_types);
        merge_owned_map(&mut self.namespaces, &other.namespaces);
        merge_owned_map(&mut self.nominal_names, &other.nominal_names);
        merge_owned_map(&mut self.defaults, &other.defaults);
        self.merge_instance_facts(other)
    }

    pub(super) fn merge_instance_facts(&mut self, other: &Self) -> Self {
        let incoming = other
            .instances
            .lock()
            .expect("record constructor cache lock poisoned")
            .clone();
        let mut instances = self
            .instances
            .lock()
            .expect("record constructor cache lock poisoned");
        let mut added = Vec::new();
        for (definition, arguments, ty) in incoming {
            if let Some((_, _, existing)) = instances
                .iter()
                .find(|(found, found_arguments, _)| *found == definition && *found_arguments == arguments)
            {
                assert_eq!(
                    *existing, ty,
                    "schema instance {definition:?} has conflicting visible owner facts"
                );
            } else {
                instances.push((definition, arguments.clone(), ty.clone()));
                added.push((definition, arguments, ty));
            }
        }
        Self {
            instances: Arc::new(Mutex::new(added)),
            ..Self::default()
        }
    }

    pub(super) fn retaining_instances(
        &self,
        mut keep: impl FnMut(TypeDefId) -> bool,
    ) -> Self {
        let retained = self.detached();
        retained
            .instances
            .lock()
            .expect("record constructor cache lock poisoned")
            .retain(|(definition, _, _)| keep(*definition));
        retained
    }

    pub(super) fn replace_instance_facts(&mut self, facts: &Self) {
        self.instances = Arc::clone(&facts.instances);
    }

    pub(crate) fn retained_type_facts(&self) -> (usize, usize) {
        use std::mem::size_of;

        let mut type_count = 0;
        let mut bytes = size_of::<Self>();
        let instances = self
            .instances
            .lock()
            .expect("record constructor cache lock poisoned");
        bytes += size_of::<Mutex<Vec<(TypeDefId, Vec<Type>, Type)>>>()
            + instances.capacity() * size_of::<(TypeDefId, Vec<Type>, Type)>();
        for (_, arguments, ty) in instances.iter() {
            type_count += arguments.len() + 1;
            bytes += arguments.capacity() * size_of::<Type>()
                + arguments
                    .iter()
                    .map(|ty| ty.retained_bytes().saturating_sub(size_of::<Type>()))
                    .sum::<usize>()
                + ty.retained_bytes().saturating_sub(size_of::<Type>());
        }
        type_count += self.error_types.len();
        bytes += self.definitions.capacity()
            * size_of::<((Option<Name>, Name), TypeDefId)>()
            + self.imports.capacity() * size_of::<((Option<Name>, Name), Name)>()
            + self.exports.capacity() * size_of::<(Option<Name>, Name)>()
            + self.error_types.capacity() * size_of::<((Option<Name>, Name), Type)>()
            + self
                .error_types
                .values()
                .map(|ty| ty.retained_bytes().saturating_sub(size_of::<Type>()))
                .sum::<usize>()
            + self.namespaces.capacity() * size_of::<(TypeDefId, Option<Name>)>()
            + self.nominal_names.capacity() * size_of::<(TypeDefId, Name)>()
            + self.defaults.capacity() * size_of::<(TypeDefId, BTreeMap<Name, LiteralConstant>)>()
            + self
                .defaults
                .values()
                .map(|defaults| {
                    defaults.len() * size_of::<(Name, LiteralConstant)>()
                        + defaults
                            .values()
                            .map(|value| {
                                value
                                    .retained_bytes()
                                    .saturating_sub(size_of::<LiteralConstant>())
                            })
                            .sum::<usize>()
                })
                .sum::<usize>();
        (type_count, bytes)
    }

    pub(crate) fn visit_types(&self, mut visit: impl FnMut(&Type)) {
        let instances = self
            .instances
            .lock()
            .expect("record constructor cache lock poisoned");
        for (_, arguments, ty) in instances.iter() {
            for argument in arguments {
                visit(argument);
            }
            visit(ty);
        }
        for ty in self.error_types.values() {
            visit(ty);
        }
    }

    pub fn collect(program: &ArenaProgram) -> Self {
        Self::collect_bundle(&CheckBundleView::whole_program(program))
    }

    /// Collect constructors visible in the view's root and reachable modules.
    pub fn collect_view(view: &crate::sema::check::CheckBundleView<'_>) -> Self {
        Self::collect_bundle(view)
    }

    pub(super) fn collect_bundle(view: &CheckBundleView<'_>) -> Self {
        let mut index = Self::collect_declarations_bundle(view);
        let program = view.program;
        index.collect_scope(program, None, view.statement_ids().collect());
        for module in view.modules.iter().copied() {
            index.collect_scope(
                program,
                Some(module.name),
                program.module_statements(module).collect(),
            );
        }
        index
    }

    /// Collect only lexical type, import, and error declarations, without schema defaults.
    pub(super) fn collect_declarations_bundle(view: &CheckBundleView<'_>) -> Self {
        let program = view.program;
        let mut index = Self::default();
        index.declare_scope(program, None, view.statement_ids().collect());
        for module in view.modules.iter().copied() {
            index.declare_scope(
                program,
                Some(module.name),
                program.module_statements(module).collect(),
            );
        }
        index
    }

    fn declare_scope(
        &mut self,
        program: &ArenaProgram,
        namespace: Option<Name>,
        statements: Vec<StmtId>,
    ) {
        for statement in statements {
            let (kind, exported) = match program.arena.stmt_kind(statement) {
                ArenaStmtKind::Export(inner) => (program.arena.stmt_kind(inner), true),
                kind => (kind, false),
            };
            match kind {
                ArenaStmtKind::TypeDef(id) => {
                    let name = program.arena.type_def(id).name;
                    self.definitions.insert((namespace, name), id);
                    self.namespaces.insert(id, namespace);
                    self.nominal_names.insert(
                        id,
                        crate::sema::wire_enums::nominal_enum_name(
                            namespace.or(program.root_nominal_namespace),
                            name,
                        ),
                    );
                    if exported {
                        self.exports.insert((namespace, name));
                    }
                }
                ArenaStmtKind::ErrorDef(id) => {
                    let definition = program.arena.error_def(id);
                    self.error_types.insert(
                        (namespace, definition.name),
                        Type::ErrorFamily(namespace.map_or(definition.name, |namespace| {
                            Name::intern(format!("{namespace}.{}", definition.name))
                        })),
                    );
                    for variant in program.arena.error_variants(definition.variants) {
                        for facet in program.arena.names(variant.facets) {
                            self.error_types
                                .insert((namespace, facet), Type::ErrorFacet(facet));
                        }
                    }
                }
                ArenaStmtKind::Use(id) => {
                    let import = program.arena.use_stmt(id);
                    if let Some(alias) = import
                        .alias
                        .or_else(|| program.arena.names(import.path).last())
                        && let Some(key) = import.resolved.as_deref()
                        && let Some(module) = program
                            .modules
                            .iter()
                            .find(|module| module.key.as_str() == key)
                    {
                        self.imports.insert((namespace, alias), module.name);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn definition(&self, namespace: Option<Name>, name: Name) -> Option<TypeDefId> {
        self.definitions.get(&(namespace, name)).copied()
    }

    pub fn apply_prepared_defaults(
        &mut self,
        program: &ArenaProgram,
        prepared: &PreparedConstants,
    ) {
        self.apply_prepared_defaults_bundle(&CheckBundleView::whole_program(program), prepared);
    }

    pub(super) fn apply_prepared_defaults_bundle(
        &mut self,
        view: &CheckBundleView<'_>,
        prepared: &PreparedConstants,
    ) {
        let program = view.program;
        self.collect_scope_prepared(
            program,
            None,
            view.statement_ids().collect(),
            Some(prepared),
        );
        for module in view.modules.iter().copied() {
            self.collect_scope_prepared(
                program,
                Some(module.name),
                program.module_statements(module).collect(),
                Some(prepared),
            );
        }
    }

    fn collect_scope(
        &mut self,
        program: &ArenaProgram,
        namespace: Option<Name>,
        statements: Vec<StmtId>,
    ) {
        self.collect_scope_prepared(program, namespace, statements, None);
    }

    fn collect_scope_prepared(
        &mut self,
        program: &ArenaProgram,
        namespace: Option<Name>,
        statements: Vec<StmtId>,
        prepared: Option<&PreparedConstants>,
    ) {
        let arena = &program.arena;
        let mut constants = FxHashMap::default();
        let empty = FxHashMap::default();
        let prepared_values = prepared.map_or(&empty, |prepared| &prepared.values);
        for statement in &statements {
            let kind = match arena.stmt_kind(*statement) {
                ArenaStmtKind::Export(inner) => arena.stmt_kind(inner),
                kind => kind,
            };
            if let ArenaStmtKind::Const {
                target,
                initializer: ArenaExprOrRun::Expr(expr),
                ..
            } = kind
                && let ArenaBindingTargetKind::Name(name) = arena.binding_target(target).kind
                && let Some(value) = prepared_values.get(&expr)
            {
                constants.insert(name, value.clone());
            }
        }
        for statement in statements {
            let kind = match arena.stmt_kind(statement) {
                ArenaStmtKind::Export(inner) => arena.stmt_kind(inner),
                kind => kind,
            };
            match kind {
                ArenaStmtKind::Let {
                    target,
                    ty,
                    initializer: ArenaExprOrRun::Expr(expr),
                }
                | ArenaStmtKind::Const {
                    target,
                    ty,
                    initializer: ArenaExprOrRun::Expr(expr),
                } => {
                    if let ArenaBindingTargetKind::Name(name) = arena.binding_target(target).kind
                        && let Some(value) = LiteralConstant::analyze_prepared(
                            arena,
                            expr,
                            &constants,
                            prepared_values,
                        )
                    {
                        let value = ty.map_or_else(
                            || value.clone(),
                            |ty| {
                                value
                                    .clone()
                                    .in_type(&self.annotation_type(arena, ty, namespace, 0))
                            },
                        );
                        constants.insert(name, value);
                    }
                }
                ArenaStmtKind::TypeDef(id) => {
                    let definition = arena.type_def(id);
                    if let ArenaTypeDefBody::RecordSchema(fields) = definition.body {
                        let mut defaults = BTreeMap::new();
                        for field in arena.schema_fields(fields) {
                            if let Some(expr) = field.default
                                && let Some(value) = LiteralConstant::analyze_prepared(
                                    arena,
                                    expr,
                                    &constants,
                                    prepared_values,
                                )
                            {
                                defaults.insert(
                                    field.name,
                                    value.in_type(
                                        &self.annotation_type(arena, field.ty, namespace, 0),
                                    ),
                                );
                            }
                        }
                        self.defaults.insert(id, defaults);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn namespace(&self, id: TypeDefId) -> Option<Name> {
        self.namespaces.get(&id).copied().flatten()
    }

    pub fn defaults(&self, id: TypeDefId) -> Option<&BTreeMap<Name, LiteralConstant>> {
        self.defaults.get(&id)
    }

    pub fn resolve_call(
        &self,
        arena: &AstArena,
        callee: ExprId,
        namespace: Option<Name>,
    ) -> Option<TypeDefId> {
        match arena.expr_kind(callee) {
            ArenaExprKind::Ident(name) => self.resolve_name(arena, namespace, name, 0),
            ArenaExprKind::Field { base, name } => {
                let ArenaExprKind::Ident(alias) = arena.expr_kind(base) else {
                    return None;
                };
                let namespace = Some(*self.imports.get(&(namespace, alias))?);
                if !self.exports.contains(&(namespace, name)) {
                    return None;
                }
                self.resolve_name(arena, namespace, name, 0)
            }
            _ => None,
        }
    }

    pub fn resolve_annotation(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
    ) -> Option<TypeDefId> {
        self.resolve_annotation_inner(arena, ty, namespace, 0)
    }

    fn resolve_annotation_inner(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
        depth: usize,
    ) -> Option<TypeDefId> {
        let data = arena.type_expr_data[ty.index()];
        match arena.type_expr_tags[ty.index()] {
            ArenaTypeExprTag::Applied => self.resolve_annotation_inner(
                arena,
                TypeExprId::from_index(data.lhs as usize),
                namespace,
                depth + 1,
            ),
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                self.resolve_name(arena, namespace, name, depth).filter(|_| !is_builtin_error_family(name))
            }
            ArenaTypeExprTag::Qualified => {
                let alias = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let namespace = Some(*self.imports.get(&(namespace, alias))?);
                if !self.exports.contains(&(namespace, name)) {
                    return None;
                }
                self.resolve_name(arena, namespace, name, depth)
            }
            _ => None,
        }
    }

    fn resolve_name(
        &self,
        arena: &AstArena,
        namespace: Option<Name>,
        name: Name,
        depth: usize,
    ) -> Option<TypeDefId> {
        if depth > self.definitions.len() {
            return None;
        }
        let id = *self.definitions.get(&(namespace, name))?;
        match arena.type_def(id).body {
            ArenaTypeDefBody::RecordSchema(_) => Some(id),
            ArenaTypeDefBody::Alias(ty) => {
                self.resolve_annotation_inner(arena, ty, namespace, depth + 1)
            }
            _ => None,
        }
    }

    pub fn resolve_type(&self, arena: &AstArena, ty: TypeExprId, namespace: Option<Name>) -> Type {
        self.resolve_type_checked(arena, ty, namespace)
            .unwrap_or(Type::Invalid)
    }

    pub fn resolve_type_checked(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
    ) -> Result<Type, SchemaTypeError> {
        let ty = self.resolve_instance_annotation(
            arena,
            ty,
            namespace,
            &FxHashMap::default(),
            &mut Vec::new(),
        )?;
        bounded_type_size(ty)
    }

    /// Rigid parameter identities make defaults valid only when they work for every substitution.
    pub fn template_field_types(
        &self,
        arena: &AstArena,
        definition: &crate::syntax::arena::ArenaTypeDef,
        namespace: Option<Name>,
    ) -> Result<BTreeMap<Name, Type>, SchemaTypeError> {
        let bindings = arena
            .names(definition.type_parameters)
            .map(|name| {
                (
                    name,
                    Type::Tag(Name::intern(format!("type parameter {name}"))),
                )
            })
            .collect();
        let mut active = self
            .definition(namespace, definition.name)
            .into_iter()
            .collect();
        match definition.body {
            ArenaTypeDefBody::RecordSchema(fields) => arena
                .schema_fields(fields)
                .iter()
                .map(|field| {
                    self.resolve_instance_annotation(
                        arena,
                        field.ty,
                        namespace,
                        &bindings,
                        &mut active,
                    )
                    .map(|ty| (field.name, ty))
                })
                .collect(),
            ArenaTypeDefBody::Alias(ty) => {
                self.resolve_instance_annotation(arena, ty, namespace, &bindings, &mut active)?;
                Ok(BTreeMap::new())
            }
            _ => Err(SchemaTypeError::new(
                DiagnosticCode::CheckTypeParameters,
                "type parameters are supported only on record schemas and aliases",
            )),
        }
    }

    /// A record schema's fields in declaration order, which positional
    /// constructor arguments fill. Type parameters stay rigid.
    pub fn declared_fields(&self, arena: &AstArena, definition: TypeDefId) -> Vec<(Name, Type)> {
        let def = arena.type_def(definition);
        let ArenaTypeDefBody::RecordSchema(fields) = def.body else {
            return Vec::new();
        };
        let types = self
            .template_field_types(arena, def, self.namespace(definition))
            .unwrap_or_default();
        arena
            .schema_fields(fields)
            .iter()
            .map(|field| {
                (
                    field.name,
                    types.get(&field.name).cloned().unwrap_or(Type::Invalid),
                )
            })
            .collect()
    }

    /// The first two of a schema's leading `count` fields that some value
    /// fits both of. Positional arguments may fill those fields only when
    /// there is none, so swapping two of them is always a type error.
    pub fn positional_conflict(
        &self,
        arena: &AstArena,
        definition: TypeDefId,
        count: usize,
    ) -> Option<(Name, Name)> {
        let fields = self.declared_fields(arena, definition);
        let filled = &fields[..count.min(fields.len())];
        filled
            .iter()
            .enumerate()
            .find_map(|(index, (left, left_ty))| {
                filled[index + 1..]
                    .iter()
                    .find(|(_, right_ty)| types_may_share_a_value(left_ty, right_ty))
                    .map(|(right, _)| (*left, *right))
            })
    }

    pub fn resolve_definition_checked(
        &self,
        arena: &AstArena,
        definition: TypeDefId,
    ) -> Result<Type, SchemaTypeError> {
        self.instantiate(arena, definition, &[], &mut Vec::new())
    }

    /// CLI conversion retains the unsigned parser spelling even though UInt
    /// shares the checker's Int value representation. Aliases are followed in
    /// their defining module without reading executable bindings.
    pub(crate) fn cli_parser_type(&self, arena: &AstArena, ty: TypeExprId) -> Option<String> {
        self.cli_parser_type_inner(arena, ty, None, 0)
    }

    fn cli_parser_type_inner(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
        depth: usize,
    ) -> Option<String> {
        if depth > self.definitions.len() + arena.type_expr_tags.len() {
            return None;
        }
        let data = arena.type_expr_data[ty.index()];
        let definition = match arena.type_expr_tags[ty.index()] {
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                if matches!(
                    name.as_str().as_str(),
                    "Str" | "Int" | "UInt" | "Bool" | "Path" | "Duration"
                ) {
                    return Some(name.to_string());
                }
                *self.definitions.get(&(namespace, name))?
            }
            ArenaTypeExprTag::Qualified => {
                let alias = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let owner = *self.imports.get(&(namespace, alias))?;
                if !self.exports.contains(&(Some(owner), name)) {
                    return None;
                }
                *self.definitions.get(&(Some(owner), name))?
            }
            ArenaTypeExprTag::List => {
                return Some(format!(
                    "List[{}]",
                    self.cli_parser_type_inner(
                        arena,
                        TypeExprId::from_index(data.lhs as usize),
                        namespace,
                        depth + 1
                    )?
                ));
            }
            _ => return None,
        };
        let ArenaTypeDefBody::Alias(target) = arena.type_def(definition).body else {
            return None;
        };
        self.cli_parser_type_inner(arena, target, self.namespace(definition), depth + 1)
    }

    pub fn schema_type(&self, arena: &AstArena, id: TypeDefId) -> Type {
        self.instantiate(arena, id, &[], &mut Vec::new())
            .unwrap_or(Type::Invalid)
    }

    /// Constructor spelling selects its own alias parameters, while defaults
    /// remain owned by the underlying record declaration.
    pub fn constructor_definition(
        &self,
        arena: &AstArena,
        callee: ExprId,
        namespace: Option<Name>,
    ) -> Option<TypeDefId> {
        match arena.expr_kind(callee) {
            ArenaExprKind::Ident(name) => self.definition(namespace, name),
            ArenaExprKind::Field { base, name } => {
                let ArenaExprKind::Ident(alias) = arena.expr_kind(base) else {
                    return None;
                };
                let owner = Some(*self.imports.get(&(namespace, alias))?);
                if !self.exports.contains(&(owner, name)) {
                    return None;
                }
                self.definition(owner, name)
            }
            _ => None,
        }
    }

    pub(crate) fn constructor_template(&self, arena: &AstArena, definition: TypeDefId)
        -> Option<RecordConstructorTemplate>
    {
        use crate::sema::schemes::{CallableScheme, SchemeParameter};
        let names = arena.names(arena.type_def(definition).type_parameters).collect::<Vec<_>>();
        let mut constraints = crate::sema::constraints::TypeConstraints::default();
        let origin = crate::source::Span::at(crate::source::SourceId::new(0), 0);
        let arguments = names.iter().map(|_| constraints.fresh_at_level(origin, 1)).collect::<Vec<_>>();
        let result = self.instantiate_checked(arena, definition, &arguments).ok()?;
        let context = self.instance_expectation(arena, definition, &arguments).ok()?;
        let (generalized, normalized) = constraints.generalize_constructor_template(&CheckedRecordConstructor {
            instance: SchemaInstance { definition, arguments }, ty: result,
        }).ok()?;
        let result = normalized.ty;
        let params = names.into_iter().zip(normalized.instance.arguments).map(|(name, ty)| SchemeParameter {
            name, ty, schema_expectation: None, defaulted: false, rest: false,
        }).collect();
        let context = constraints.generalize_scoped_schema(&context, &generalized).ok()?;
        let callable = CallableScheme::new(generalized.type_parameters, generalized.row_parameters,
            params, result, Some(context), true, generalized.requirements).ok()?;
        Some(RecordConstructorTemplate { definition, callable: Arc::new(callable) })
    }

    pub fn instantiate_checked(
        &self,
        arena: &AstArena,
        definition: TypeDefId,
        arguments: &[Type],
    ) -> Result<Type, SchemaTypeError> {
        self.instantiate(arena, definition, arguments, &mut Vec::new())
    }

    pub fn constructor_type(
        &self,
        arena: &AstArena,
        callee: ExprId,
        namespace: Option<Name>,
    ) -> Option<Type> {
        let id = self.constructor_definition(arena, callee, namespace)?;
        // The fields a constructor takes are those of the record, whether
        // or not the type it returns is nominal.
        let ty = self
            .instantiate_checked(arena, id, &[])
            .ok()?
            .into_unvalidated();
        matches!(ty, Type::Record(_)).then_some(ty)
    }

    pub fn begin_constructor_inference(
        &self,
        arena: &AstArena,
        callee: ExprId,
        namespace: Option<Name>,
        span: crate::source::Span,
        level: u32,
        expected: Option<&Type>,
        context: Option<&SchemaExpectation>,
        constraints: &mut crate::sema::constraints::TypeConstraints,
    ) -> Result<RecordConstructorInference, SchemaTypeError> {
        let definition = self
            .constructor_definition(arena, callee, namespace)
            .ok_or_else(|| {
                SchemaTypeError::new(
                    DiagnosticCode::CheckRecordConstructor,
                    "unknown record constructor",
                )
            })?;
        let arguments = arena
            .names(arena.type_def(definition).type_parameters)
            .map(|_| constraints.fresh_at_level(span, level))
            .collect::<Vec<_>>();
        let ty = self.instantiate_checked(arena, definition, &arguments)?;
        if !matches!(ty.unvalidated(), Type::Record(_))
            || ty.validated().is_some_and(|_| ty.nominal_name().is_none())
        {
            return Err(SchemaTypeError::new(
                DiagnosticCode::CheckRecordConstructor,
                "constructor requires a record schema",
            ));
        }
        if let Some(instance) = context.and_then(|context| {
            context
                .value_context()
                .instances
                .iter()
                .find(|instance| instance.definition == definition)
        }) {
            for (variable, concrete) in arguments.iter().zip(&instance.arguments) {
                let result = if concrete.contains_inference() {
                    constraints.constrain(variable, concrete, span)
                } else {
                    constraints.constrain_annotation(variable, concrete, span)
                };
                result.map_err(|conflict| {
                    SchemaTypeError::new(
                        DiagnosticCode::CheckTypeMismatch,
                        format!("expected {}, found {}", conflict.expected, conflict.actual),
                    )
                })?;
            }
        }
        if let Some(expected) = expected {
            let expected = match expected {
                Type::Optional(inner) => inner.as_ref(),
                other => other,
            };
            if matches!(expected, Type::Record(_) | Type::Inference(_)) {
                constraints
                    .constrain(ty.unvalidated(), expected, span)
                    .map_err(|conflict| {
                        SchemaTypeError::new(
                            DiagnosticCode::CheckTypeMismatch,
                            format!("expected {}, found {}", conflict.expected, conflict.actual),
                        )
                    })?;
            }
        }
        let mut expectation = self.instance_expectation(arena, definition, &arguments)?;
        if let Some(context) = context {
            expectation.merge(context.value_context());
        }
        Ok(RecordConstructorInference {
            instance: SchemaInstance {
                definition,
                arguments,
            },
            ty,
            expectation,
        })
    }

    pub fn finish_constructor_inference(
        &self,
        arena: &AstArena,
        instance: &SchemaInstance,
        constraints: &crate::sema::constraints::TypeConstraints,
    ) -> Result<CheckedRecordConstructor, SchemaTypeError> {
        let definition = arena.type_def(instance.definition);
        let mut arguments = Vec::new();
        for (parameter, variable) in arena
            .names(definition.type_parameters)
            .zip(&instance.arguments)
        {
            let resolved = constraints.resolve(variable).ok().filter(|ty| !ty.contains_inference()).ok_or_else(||
                SchemaTypeError::new(DiagnosticCode::CheckConstructorInference, format!("constructor `{}` cannot infer parameter `{parameter}`; supply a concrete schema annotation or a non-null, non-empty field value", definition.name)))?;
            arguments.push(resolved);
        }
        let ty = self.instantiate_checked(arena, instance.definition, &arguments)?;
        Ok(CheckedRecordConstructor {
            instance: SchemaInstance {
                definition: instance.definition,
                arguments,
            },
            ty,
        })
    }

    pub fn annotation_expectation(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
    ) -> Result<SchemaExpectation, SchemaTypeError> {
        self.expectation_annotation(
            arena,
            ty,
            namespace,
            &FxHashMap::default(),
            &FxHashMap::default(),
            &mut ExpectationWalk::default(),
        )
    }

    pub fn instance_expectation(
        &self,
        arena: &AstArena,
        definition: TypeDefId,
        arguments: &[Type],
    ) -> Result<SchemaExpectation, SchemaTypeError> {
        self.expectation_definition(arena, definition, arguments, &[], &mut ExpectationWalk::default())
    }

    fn expectation_definition(
        &self,
        arena: &AstArena,
        id: TypeDefId,
        arguments: &[Type],
        argument_contexts: &[SchemaExpectation],
        walk: &mut ExpectationWalk,
    ) -> Result<SchemaExpectation, SchemaTypeError> {
        if let Some(known) = walk.known(id, arguments, argument_contexts) {
            return Ok(known);
        }
        crate::runtime::process::preparation_checkpoint();
        // Resolution owns validity and recursion bounds; provenance never
        // manufactures an instance from a structurally equal record shape.
        self.instantiate_checked(arena, id, arguments)?;
        if walk.active.contains(&id) {
            return Err(SchemaTypeError::new(
                DiagnosticCode::CheckRecursiveType,
                "recursive schema expectation",
            ));
        }
        let definition = arena.type_def(id);
        let bindings = arena
            .names(definition.type_parameters)
            .zip(arguments.iter().cloned())
            .collect();
        let contexts = arena
            .names(definition.type_parameters)
            .zip(argument_contexts.iter().cloned())
            .collect();
        let namespace = self.namespace(id);
        walk.active.push(id);
        let mut result = match definition.body {
            ArenaTypeDefBody::RecordSchema(fields) => {
                let mut result = SchemaExpectation::default();
                for field in arena.schema_fields(fields) {
                    let context = self.expectation_annotation(
                        arena, field.ty, namespace, &bindings, &contexts, walk,
                    )?;
                    result.insert_child(SchemaComponent::Field(field.name), context);
                }
                result
            }
            ArenaTypeDefBody::Alias(ty) => {
                self.expectation_annotation(arena, ty, namespace, &bindings, &contexts, walk)?
            }
            ArenaTypeDefBody::ModuleContract { entries, .. } => {
                let mut result = SchemaExpectation::default();
                for entry in arena.module_contract_entries(entries) {
                    let context = match entry.kind {
                        crate::syntax::arena::ArenaModuleContractEntryKind::Value(ty) => {
                            self.expectation_annotation(arena, ty, namespace, &bindings, &contexts, walk)?
                        }
                        crate::syntax::arena::ArenaModuleContractEntryKind::Pure { params, return_ty }
                        | crate::syntax::arena::ArenaModuleContractEntryKind::Proc { params, return_ty, .. } => {
                            let mut callable = SchemaExpectation::default();
                            for parameter in arena.params(params) {
                                if let Some(annotation) = parameter.annotation {
                                    let context = self.expectation_annotation(arena, annotation, namespace, &bindings, &contexts, walk)?;
                                    callable.insert_child(SchemaComponent::CallableParameter(parameter.name), context);
                                }
                            }
                            let context = self.expectation_annotation(arena, return_ty, namespace, &bindings, &contexts, walk)?;
                            callable.insert_child(SchemaComponent::CallableReturn, context);
                            callable
                        }
                    };
                    result.insert_child(SchemaComponent::Field(entry.name), context);
                }
                result
            }
            _ => SchemaExpectation::default(),
        };
        walk.active.pop();
        if matches!(
            definition.body,
            ArenaTypeDefBody::RecordSchema(_) | ArenaTypeDefBody::Alias(_)
        ) {
            result.instances.insert(
                0,
                SchemaInstance {
                    definition: id,
                    arguments: arguments.to_vec(),
                },
            );
        }
        walk.remember(id, arguments, argument_contexts, &result);
        Ok(result)
    }

    fn expectation_annotation(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
        bindings: &FxHashMap<Name, Type>,
        contexts: &FxHashMap<Name, SchemaExpectation>,
        walk: &mut ExpectationWalk,
    ) -> Result<SchemaExpectation, SchemaTypeError> {
        let data = arena.type_expr_data[ty.index()];
        let inner = TypeExprId::from_index(data.lhs as usize);
        let mut result = SchemaExpectation::default();
        match arena.type_expr_tags[ty.index()] {
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                if bindings.contains_key(&name) {
                    return Ok(contexts.get(&name).cloned().unwrap_or_default());
                }
                if let Some(id) = self.definition(namespace, name) && !is_builtin_error_family(name) {
                    return self.expectation_definition(arena, id, &[], &[], walk);
                }
            }
            ArenaTypeExprTag::Qualified => {
                if let Ok(id) = self.application_definition(arena, ty, namespace) {
                    return self.expectation_definition(arena, id, &[], &[], walk);
                }
            }
            ArenaTypeExprTag::Applied => {
                let id = self.application_definition(arena, inner, namespace)?;
                let arguments = arena
                    .applied_type_arguments(ty)
                    .map(|argument| {
                        self.resolve_instance_annotation(
                            arena,
                            argument,
                            namespace,
                            bindings,
                            &mut Vec::new(),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let contexts = arena
                    .applied_type_arguments(ty)
                    .map(|argument| {
                        self.expectation_annotation(
                            arena, argument, namespace, bindings, contexts, walk,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                return self.expectation_definition(arena, id, &arguments, &contexts, walk);
            }
            ArenaTypeExprTag::List
            | ArenaTypeExprTag::Stream
            | ArenaTypeExprTag::NonEmpty
            | ArenaTypeExprTag::Set => {
                result.insert_child(
                    SchemaComponent::Item,
                    self.expectation_annotation(
                        arena, inner, namespace, bindings, contexts, walk,
                    )?,
                );
            }
            ArenaTypeExprTag::Map => {
                if let Some(key) = TypeExprId::from_optional_raw(data.rhs) {
                    result.insert_child(
                        SchemaComponent::Key,
                        self.expectation_annotation(
                            arena, key, namespace, bindings, contexts, walk,
                        )?,
                    );
                }
                result.insert_child(
                    SchemaComponent::Value,
                    self.expectation_annotation(
                        arena, inner, namespace, bindings, contexts, walk,
                    )?,
                );
            }
            ArenaTypeExprTag::Optional => {
                result.insert_child(
                    SchemaComponent::Optional,
                    self.expectation_annotation(
                        arena, inner, namespace, bindings, contexts, walk,
                    )?,
                );
            }
            ArenaTypeExprTag::Result => {
                result.insert_child(
                    SchemaComponent::Success,
                    self.expectation_annotation(
                        arena, inner, namespace, bindings, contexts, walk,
                    )?,
                );
                if let Some(error) = TypeExprId::from_optional_raw(data.rhs) {
                    result.insert_child(
                        SchemaComponent::Error,
                        self.expectation_annotation(
                            arena, error, namespace, bindings, contexts, walk,
                        )?,
                    );
                }
            }
            ArenaTypeExprTag::Module => {
                result = self.expectation_annotation(arena, inner, namespace, bindings, contexts, walk)?;
            }
            ArenaTypeExprTag::Callable => {
                let callable = arena.callable_type_expr(ty);
                for parameter in arena.params(callable.params) {
                    if let Some(annotation) = parameter.annotation {
                        let context = self.expectation_annotation(arena, annotation, namespace, bindings, contexts, walk)?;
                        result.insert_child(SchemaComponent::CallableParameter(parameter.name), context);
                    }
                }
                let context = self.expectation_annotation(arena, callable.return_ty, namespace, bindings, contexts, walk)?;
                result.insert_child(SchemaComponent::CallableReturn, context);
            }
            ArenaTypeExprTag::Union => {
                for (index, member) in arena.union_type_members(ty).enumerate() {
                    let index = u32::try_from(index).map_err(|_| SchemaTypeError::new(DiagnosticCode::CheckTypeSize, "type exceeds the supported size"))?;
                    let context = self.expectation_annotation(arena, member, namespace, bindings, contexts, walk)?;
                    result.insert_child(SchemaComponent::UnionMember(index), context);
                }
            }
        }
        Ok(result)
    }

    fn contains_template_parameter(ty: &Type) -> bool {
        match ty {
            Type::Inference(_) => true,
            Type::Tag(name) => name.as_str().starts_with("type parameter "),
            Type::List(inner) | Type::Stream(inner) | Type::Optional(inner) | Type::Set(inner) => {
                Self::contains_template_parameter(inner)
            }
            Type::Map(key, value) => {
                Self::contains_template_parameter(key) || Self::contains_template_parameter(value)
            }
            Type::Result(ok, error) => {
                Self::contains_template_parameter(ok) || Self::contains_template_parameter(error)
            }
            Type::Record(fields) => fields.values().any(Self::contains_template_parameter),
            Type::Validated(validated) => Self::contains_template_parameter(validated.base()),
            Type::Module(exports) => exports.values().any(|export| match export {
                ModuleExportType::Value { ty, .. } => Self::contains_template_parameter(ty),
                ModuleExportType::Callable { sig, .. } => {
                    Self::contains_template_parameter(&sig.return_ty)
                        || sig
                            .params
                            .iter()
                            .any(|param| Self::contains_template_parameter(&param.ty))
                }
                ModuleExportType::GenericCallable { .. } => false,
            }),
            _ => false,
        }
    }

    fn instantiate(
        &self,
        arena: &AstArena,
        id: TypeDefId,
        arguments: &[Type],
        active: &mut Vec<TypeDefId>,
    ) -> Result<Type, SchemaTypeError> {
        let definition = arena.type_def(id);
        if definition.type_parameters.len() != arguments.len() {
            return Err(SchemaTypeError::new(
                DiagnosticCode::CheckTypeArity,
                format!(
                    "type `{}` requires {} type arguments, found {}",
                    definition.name,
                    definition.type_parameters.len(),
                    arguments.len()
                ),
            ));
        }
        if active.contains(&id) {
            return Err(SchemaTypeError::new(
                DiagnosticCode::CheckRecursiveType,
                format!(
                    "recursive or expanding application of `{}` is not supported",
                    definition.name
                ),
            ));
        }
        let cacheable = !arguments.iter().any(Self::contains_template_parameter);
        if cacheable
            && let Some((_, _, ty)) = self
                .instances
                .lock()
                .expect("schema instance cache")
                .iter()
                .find(|(cached, args, _)| *cached == id && args == arguments)
        {
            return Ok(ty.clone());
        }
        let bindings = arena
            .names(definition.type_parameters)
            .zip(arguments.iter().cloned())
            .collect();
        let namespace = self.namespace(id);
        // A nominal identity names one record type, so the declaration is a
        // record schema without parameters.
        if definition.nominal
            && (!matches!(definition.body, ArenaTypeDefBody::RecordSchema(_))
                || !definition.type_parameters.is_empty())
        {
            return Err(SchemaTypeError::new(
                DiagnosticCode::CheckSchema,
                format!(
                    "`nominal type {}` must be a record schema without type parameters",
                    definition.name
                ),
            ));
        }
        active.push(id);
        let result = match definition.body {
            ArenaTypeDefBody::RecordSchema(fields) => arena
                .schema_fields(fields)
                .iter()
                .map(|field| {
                    self.resolve_instance_annotation(arena, field.ty, namespace, &bindings, active)
                        .map(|ty| (field.name, ty))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()
                .map(|fields| Type::Record(fields.into()))
                .and_then(|record| {
                    if !definition.nominal {
                        return Ok(record);
                    }
                    Type::nominal(self.nominal_names[&id], record)
                        .map_err(|reason| SchemaTypeError::new(DiagnosticCode::CheckSchema, reason))
                }),
            ArenaTypeDefBody::Alias(ty) => self
                .resolve_instance_annotation(arena, ty, namespace, &bindings, active)
                .and_then(|base| bounded_alias_type(arena, definition, base)),
            ArenaTypeDefBody::TagUnion(_) if arguments.is_empty() => {
                Ok(Type::Tag(self.nominal_names[&id]))
            }
            ArenaTypeDefBody::ModuleContract { entries, exact } if arguments.is_empty() => arena
                .module_contract_entries(entries)
                .iter()
                .map(|entry| {
                    let export = match entry.kind {
                        ArenaModuleContractEntryKind::Value(ty) => ModuleExportType::Value {
                            ty: self.resolve_instance_annotation(
                                arena, ty, namespace, &bindings, active,
                            )?,
                            optional: entry.optional,
                        },
                        ArenaModuleContractEntryKind::Proc {
                            params,
                            effects,
                            return_ty,
                        } => ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
                            sig: self.instance_callable_type(
                                arena,
                                params,
                                return_ty,
                                namespace,
                                &bindings,
                                active,
                                effects.map(|effects| arena.effects(effects).collect()),
                            )?,
                            optional: entry.optional,
                        },
                        ArenaModuleContractEntryKind::Pure { params, return_ty } => {
                            ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
                                sig: self.instance_callable_type(
                                    arena, params, return_ty, namespace, &bindings, active, None,
                                )?,
                                optional: entry.optional,
                            }
                        }
                    };
                    Ok((entry.name, export))
                })
                .collect::<Result<BTreeMap<_, _>, SchemaTypeError>>()
                .map(|exports| {
                    Type::Module(Composite::new(crate::sema::types::ModuleType { exports, exact, origin: crate::sema::types::ModuleOrigin::Contract(id) }))
                }),
            _ => Err(SchemaTypeError::new(
                DiagnosticCode::CheckTypeParameters,
                "type parameters are supported only on record schemas and aliases",
            )),
        };
        active.pop();
        let result = result.and_then(bounded_type_size);
        if cacheable && let Ok(ty) = &result {
            self.instances.lock().expect("schema instance cache").push((
                id,
                arguments.to_vec(),
                ty.clone(),
            ));
        }
        result
    }

    /// Diagnostic spelling of a checked application such as `Observation[Int]`.
    /// Structural record types do not retain application identity, so this
    /// consults the instance cache and yields `None` unless exactly one
    /// spelling produced `ty`.
    pub fn application_label(&self, ty: &Type) -> Option<String> {
        let instances = self.instances.lock().expect("schema instance cache");
        let mut labels = instances
            .iter()
            .filter(|(_, arguments, cached)| !arguments.is_empty() && cached == ty)
            .filter_map(|(id, arguments, _)| {
                let ((_, name), _) = self
                    .definitions
                    .iter()
                    .find(|(_, definition)| *definition == id)?;
                Some(format!(
                    "{name}[{}]",
                    arguments
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            });
        let first = labels.next()?;
        labels.all(|label| label == first).then_some(first)
    }

    fn application_definition(
        &self,
        arena: &AstArena,
        base: TypeExprId,
        namespace: Option<Name>,
    ) -> Result<TypeDefId, SchemaTypeError> {
        let data = arena.type_expr_data[base.index()];
        let (owner, name) = match arena.type_expr_tags[base.index()] {
            ArenaTypeExprTag::Named => (namespace, Name::from_symbol(Symbol::from_raw(data.lhs))),
            ArenaTypeExprTag::Qualified => {
                let alias = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let owner = self
                    .imports
                    .get(&(namespace, alias))
                    .copied()
                    .ok_or_else(|| {
                        SchemaTypeError::new(
                            DiagnosticCode::CheckUnknownNamespace,
                            "unknown type namespace",
                        )
                    })?;
                if !self.exports.contains(&(Some(owner), name)) {
                    return Err(SchemaTypeError::new(
                        DiagnosticCode::CheckUnknownType,
                        "unknown exported type",
                    ));
                }
                (Some(owner), name)
            }
            _ => {
                return Err(SchemaTypeError::new(
                    DiagnosticCode::CheckTypeApplication,
                    "type applications require a named record schema or alias",
                ));
            }
        };
        self.definition(owner, name).ok_or_else(|| {
            SchemaTypeError::new(
                DiagnosticCode::CheckTypeApplication,
                format!("`{name}` is not a user record schema or alias"),
            )
        })
    }

    fn resolve_instance_annotation(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
        bindings: &FxHashMap<Name, Type>,
        active: &mut Vec<TypeDefId>,
    ) -> Result<Type, SchemaTypeError> {
        let data = arena.type_expr_data[ty.index()];
        let inner = TypeExprId::from_index(data.lhs as usize);
        Ok(match arena.type_expr_tags[ty.index()] {
            ArenaTypeExprTag::Applied => {
                let id = self.application_definition(arena, inner, namespace)?;
                if !matches!(
                    arena.type_def(id).body,
                    ArenaTypeDefBody::RecordSchema(_) | ArenaTypeDefBody::Alias(_)
                ) {
                    return Err(SchemaTypeError::new(
                        DiagnosticCode::CheckTypeApplication,
                        "only record schemas and aliases accept type arguments",
                    ));
                }
                let arguments = arena
                    .applied_type_arguments(ty)
                    .map(|argument| {
                        self.resolve_instance_annotation(
                            arena, argument, namespace, bindings, active,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.instantiate(arena, id, &arguments, active)?
            }
            ArenaTypeExprTag::Named => {
                let name = Name::from_symbol(Symbol::from_raw(data.lhs));
                if let Some(ty) = bindings.get(&name) {
                    ty.clone()
                } else if let Some(ty) = Type::builtin_from_name(&name.as_str()) {
                    ty
                } else if let Some(ty) = self.error_types.get(&(namespace, name)) {
                    ty.clone()
                } else if let Some(id) = self.definition(namespace, name) && !is_builtin_error_family(name) {
                    self.instantiate(arena, id, &[], active)?
                } else if let Some(ty) = standard_record_type(&name.as_str()) {
                    ty
                } else if is_builtin_error_family(name) {
                    Type::ErrorFamily(name)
                } else if xsh_registry::errors::ErrorFacet::from_name(&name.as_str()).is_some() {
                    Type::ErrorFacet(name)
                } else {
                    return Err(SchemaTypeError::new(
                        DiagnosticCode::CheckUnknownType,
                        format!("unknown type `{name}`"),
                    ));
                }
            }
            ArenaTypeExprTag::Qualified => {
                let alias = Name::from_symbol(Symbol::from_raw(data.lhs));
                let name = Name::from_symbol(Symbol::from_raw(data.rhs));
                let builtin = Name::dotted(alias, name);
                if xsh_registry::enums::builtin_enum(&builtin.as_str()).is_some() {
                    return Ok(Type::Tag(builtin));
                }
                let owner = self
                    .imports
                    .get(&(namespace, alias))
                    .copied()
                    .ok_or_else(|| {
                        SchemaTypeError::new(
                            DiagnosticCode::CheckUnknownNamespace,
                            "unknown type namespace",
                        )
                    })?;
                if let Some(ty) = self.error_types.get(&(Some(owner), name)) {
                    ty.clone()
                } else {
                    let id = self.application_definition(arena, ty, namespace)?;
                    self.instantiate(arena, id, &[], active)?
                }
            }
            ArenaTypeExprTag::List => Type::List(Box::new(
                self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
            )),
            ArenaTypeExprTag::NonEmpty => Type::non_empty(
                self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
            ),
            ArenaTypeExprTag::Set => Type::Set(Box::new(
                self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
            )),
            ArenaTypeExprTag::Map => {
                let key = TypeExprId::from_optional_raw(data.rhs).map_or(Ok(Type::Str), |key| {
                    self.resolve_instance_annotation(arena, key, namespace, bindings, active)
                })?;
                if !key.is_map_key() && !Self::contains_template_parameter(&key) {
                    return Err(SchemaTypeError::new(
                        DiagnosticCode::CheckMapKeyType,
                        "Map keys require a scalar type: Bool, Int, UInt, Str, Bytes, Path, or Duration",
                    ));
                }
                Type::Map(
                    Box::new(key),
                    Box::new(
                        self.resolve_instance_annotation(
                            arena, inner, namespace, bindings, active,
                        )?,
                    ),
                )
            }
            ArenaTypeExprTag::Stream => Type::Stream(Box::new(
                self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
            )),
            ArenaTypeExprTag::Optional => Type::Optional(Box::new(
                self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
            )),
            ArenaTypeExprTag::Union => {
                let members = arena
                    .union_type_members(ty)
                    .map(|member| {
                        self.resolve_instance_annotation(arena, member, namespace, bindings, active)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if let Some(reason) = crate::sema::types::union_member_error(&members) {
                    return Err(SchemaTypeError::new(DiagnosticCode::CheckUnionType, reason));
                }
                Type::Union(members)
            }
            ArenaTypeExprTag::Result => Type::Result(
                Box::new(
                    self.resolve_instance_annotation(arena, inner, namespace, bindings, active)?,
                ),
                Box::new(TypeExprId::from_optional_raw(data.rhs).map_or(
                    Ok(Type::Error),
                    |error| {
                        self.resolve_instance_annotation(arena, error, namespace, bindings, active)
                    },
                )?),
            ),
            ArenaTypeExprTag::Module => {
                match self.resolve_instance_annotation(arena, inner, namespace, bindings, active)? {
                    Type::Module(exports) => Type::Module(exports),
                    Type::Record(fields) => {
                        Type::Module(Composite::new(crate::sema::types::ModuleType::open(
                            fields
                                .iter()
                                .map(|(name, ty)| {
                                    (
                                        *name,
                                        ModuleExportType::Value {
                                            ty: ty.clone(),
                                            optional: false,
                                        },
                                    )
                                })
                                .collect::<BTreeMap<_, _>>(),
                        )))
                    }
                    _ => Type::Invalid,
                }
            }
            ArenaTypeExprTag::Callable => {
                if let Some(reason) = crate::sema::types::TypedCallable::type_expr_error(arena, ty)
                {
                    return Err(SchemaTypeError::new(
                        DiagnosticCode::CheckCallableType,
                        reason,
                    ));
                }
                Type::Callable(Composite::new(crate::sema::types::TypedCallable::from_type_expr(
                    arena,
                    ty,
                    |part| {
                        self.resolve_instance_annotation(arena, part, namespace, bindings, active)
                    },
                )?))
            }
        })
    }

    fn instance_callable_type(
        &self,
        arena: &AstArena,
        params: crate::syntax::arena::ArenaRange,
        return_ty: TypeExprId,
        namespace: Option<Name>,
        bindings: &FxHashMap<Name, Type>,
        active: &mut Vec<TypeDefId>,
        effects: Option<Vec<crate::syntax::node::Effect>>,
    ) -> Result<CallableType, SchemaTypeError> {
        Ok(CallableType {
            params: arena
                .params(params)
                .iter()
                .map(|param| {
                    Ok(CallableParamType {
                        name: param.name,
                        ty: if let Some(annotation) = param.annotation {
                            self.resolve_instance_annotation(
                                arena, annotation, namespace, bindings, active,
                            )?
                        } else {
                            Type::Unknown
                        },
                        defaulted: param.default.is_some(),
                        rest: param.rest,
                    })
                })
                .collect::<Result<_, SchemaTypeError>>()?,
            return_ty: Box::new(
                self.resolve_instance_annotation(arena, return_ty, namespace, bindings, active)?,
            ),
            effects: super::types::CallableEffects::from_clause(effects),
        })
    }

    fn annotation_type(
        &self,
        arena: &AstArena,
        ty: TypeExprId,
        namespace: Option<Name>,
        _depth: usize,
    ) -> Type {
        self.resolve_type(arena, ty, namespace)
    }
}

#[cfg(test)]
mod instance_tests {
    use super::*;
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    #[test]
    fn record_constructor_prototypes_do_not_enter_the_concrete_instance_cache() {
        let source = "type Box[T] = {value: T}\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty());
        parsed.arena.symbol_owner().with_current(|| {
            let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
            let index = RecordConstructors::collect_bundle(&view);
            let definition = index.definition(None, Name::intern("Box")).unwrap();
            let mut constraints = super::super::constraints::TypeConstraints::default();
            let span = crate::source::Span::new(SourceId::new(0), 0, source.len());
            let first = constraints.fresh(span);
            let second = constraints.fresh(span);
            assert_ne!(first, second);
            assert!(
                index
                    .instantiate_checked(
                        &parsed.arena.arena,
                        definition,
                        std::slice::from_ref(&first)
                    )
                    .unwrap()
                    .contains_inference()
            );
            assert!(index.instances.lock().unwrap().is_empty());
            constraints.constrain(&first, &Type::Int, span).unwrap();
            constraints.constrain(&second, &Type::Int, span).unwrap();
            let left = index
                .finish_constructor_inference(
                    &parsed.arena.arena,
                    &SchemaInstance {
                        definition,
                        arguments: vec![first],
                    },
                    &constraints,
                )
                .unwrap();
            let right = index
                .finish_constructor_inference(
                    &parsed.arena.arena,
                    &SchemaInstance {
                        definition,
                        arguments: vec![second],
                    },
                    &constraints,
                )
                .unwrap();
            assert_eq!(left, right);
            assert_eq!(index.instances.lock().unwrap().len(), 1);
        });
    }

    #[test]
    fn record_schema_instances_share_canonical_resolved_arguments() {
        let source = "type Box[T] = {value: T}\ntype Count = Box[Int]\ntype Same = Box[Int]\ntype Nested = Box[Box[Int]]\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty());
        parsed.arena.symbol_owner().with_current(|| {
            let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
            let index = RecordConstructors::collect_bundle(&view);
            let definition = |name: &str| index.definition(None, Name::intern(name)).unwrap();
            let count = index
                .resolve_definition_checked(&parsed.arena.arena, definition("Count"))
                .unwrap();
            let first = index.instances.lock().unwrap().len();
            assert_eq!(
                index
                    .resolve_definition_checked(&parsed.arena.arena, definition("Count"))
                    .unwrap(),
                count
            );
            assert_eq!(index.instances.lock().unwrap().len(), first);
            assert_eq!(
                index
                    .resolve_definition_checked(&parsed.arena.arena, definition("Same"))
                    .unwrap(),
                count
            );
            let box_id = definition("Box");
            assert_eq!(
                index
                    .instances
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(id, arguments, _)| *id == box_id && arguments == &[Type::Int])
                    .count(),
                1
            );
            let nested = index
                .resolve_definition_checked(&parsed.arena.arena, definition("Nested"))
                .unwrap();
            assert_eq!(
                nested,
                Type::Record(BTreeMap::from([(Name::intern("value"), count)]).into())
            );
        });
    }

    #[test]
    fn declared_type_over_the_size_limit_is_rejected() {
        let mut source = String::from(
            "type L0 = {f0: Int, f1: Int, f2: Int, f3: Int, f4: Int, f5: Int, f6: Int, f7: Int, f8: Int, f9: Int, f10: Int, f11: Int, f12: Int, f13: Int, f14: Int, f15: Int}\n",
        );
        for level in 1..=6 {
            let previous = if level == 1 { "L0".to_owned() } else { format!("L{}", level - 1) };
            source.push_str(&format!(
                "type L{level} = {{a0: {previous}, a1: {previous}, a2: {previous}, a3: {previous}}}\n"
            ));
        }
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty());
        parsed.arena.symbol_owner().with_current(|| {
            let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
            let index = RecordConstructors::collect_bundle(&view);
            let definition = |name: &str| index.definition(None, Name::intern(name)).unwrap();
            let accepted = index
                .resolve_definition_checked(&parsed.arena.arena, definition("L4"))
                .unwrap();
            assert_eq!(accepted.summary().node_count, 4_437);
            let rejected = index
                .resolve_definition_checked(&parsed.arena.arena, definition("L6"))
                .unwrap_err();
            assert_eq!(rejected.code, DiagnosticCode::CheckTypeSize);
        });
    }
}

impl LiteralConstant {
    pub fn matches_data_type(&self, expected: &Type) -> bool {
        constant_type_allowed(expected) && constant_matches_type(self, expected)
    }

    pub fn value_type(&self) -> Type {
        match self {
            Self::Null => Type::Null,
            Self::Bool(_) => Type::Bool,
            Self::Int(_) => Type::Int,
            Self::Float(_) => Type::Float,
            Self::Duration(_) => Type::Duration,
            Self::Str(_) => Type::Str,
            Self::Path(_) => Type::Path,
            Self::Bytes(_) => Type::Bytes,
            Self::Regex(_) => Type::Regex,
            Self::Tag { family, .. } => Type::Tag(*family),
            Self::EmptyMap => Type::Map(Box::new(Type::Str), Box::new(Type::Unknown)),
            Self::Map(values) => Type::Map(
                Box::new(constant_map_key_type(values.keys())),
                Box::new(constant_item_type(values.values())),
            ),
            Self::List(values) => Type::List(Box::new(constant_item_type(values.iter()))),
            Self::Set(values) => Type::Set(Box::new(constant_map_key_type(values.iter()))),
            Self::Record(values) if matches!(values.constructor_origin(), ConstantRecordOrigin::Checked(_)) => {
                let ConstantRecordOrigin::Checked(constructor) = values.constructor_origin() else { unreachable!() };
                constructor.ty.clone()
            }
            Self::Record(values) => Type::Record(
                values
                    .iter()
                    .map(|(key, value)| (*key, value.value_type()))
                    .collect::<BTreeMap<_, _>>()
                    .into(),
            ),
        }
    }
}

/// What constant preparation reports for a value that does not fit the type
/// its constant declares. The statement check names the two types, and drops
/// this report where it does.
pub(crate) const CONSTANT_TYPE_FIT_FAILURE: &str =
    "constant value does not match its expected type";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PreparedBinaryOperator {
    pub(crate) operator: crate::syntax::node::BinaryOp,
    pub(crate) left_type: Type,
    pub(crate) right_type: Type,
    pub(crate) result_type: Type,
}

/// Prepared declarations own data only. Lexical runtime bindings remain barriers
/// to constant lookup even when their initializer happens to be a literal.
#[derive(Clone, Debug, Default)]
pub struct PreparedConstants {
    pub values: FxHashMap<ExprId, LiteralConstant>,
    pub types: FxHashMap<ExprId, Type>,
    pub(crate) binary_operators: FxHashMap<ExprId, PreparedBinaryOperator>,
    pub record_constructor_instances: FxHashMap<ExprId, CheckedRecordConstructor>,
    pub origins: FxHashMap<ExprId, ExprId>,
    pub binding_values: FxHashMap<crate::sema::check::BindingId, ExprId>,
    pub diagnostics: Vec<crate::diagnostic::Diagnostic>,
    pub(crate) cli_wire_enums: crate::sema::wire_enums::PreparedWireEnums,
    pub(crate) cli_command_plans: Arc<
        std::sync::Mutex<
            FxHashMap<
                ((ExprId, Option<Name>), Option<(ExprId, Option<Name>)>),
                Result<
                    Arc<crate::modules::cli::CliDescriptorPlan>,
                    crate::runtime::value::RuntimeError,
                >,
            >,
        >,
    >,
    pub(crate) cli_plans: Arc<
        std::sync::Mutex<
            FxHashMap<
                ((ExprId, Option<Name>), bool),
                Result<
                    Arc<crate::modules::cli::CliDescriptorPlan>,
                    crate::runtime::value::RuntimeError,
                >,
            >,
        >,
    >,
}

#[cfg(test)]
mod prepared_constant_tests {
    use super::*;
    use crate::source::SourceId;

    fn cli_plan(default: i64) -> Arc<crate::modules::cli::CliDescriptorPlan> {
        use crate::modules::cli::{CliDescriptorPlan, ParsePolicy};
        use crate::runtime::value::{RecordMap, Value};

        crate::symbol::SymbolOwner::new().with_current(|| {
            let descriptor = RecordMap::from([(
                Arc::from("jobs"),
                Value::Record(RecordMap::from([
                    (Arc::from("kind"), Value::Str(Arc::from("Int"))),
                    (Arc::from("form"), Value::Str(Arc::from("-j --jobs N"))),
                    (Arc::from("default"), Value::Int(default)),
                ])),
            )]);
            Arc::new(
                CliDescriptorPlan::normalize(
                    descriptor,
                    crate::source::Span::new(SourceId::new(0), 0, 1),
                    ParsePolicy::Applet,
                    &BTreeMap::new(),
                )
                .expect("valid descriptor plan"),
            )
        })
    }

    fn cli_plan_constants(
        plan: Arc<crate::modules::cli::CliDescriptorPlan>,
    ) -> PreparedConstants {
        let constants = PreparedConstants::default();
        constants
            .cli_plans
            .lock()
            .expect("descriptor cache lock")
            .insert(((ExprId::from_index(0), None), true), Ok(plan));
        constants
    }

    #[test]
    fn prepared_constant_merge_rejects_equal_data_with_distinct_constructor_origins() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _symbols = symbols.enter();
        let name = Name::intern("Package");
        let fields = BTreeMap::from([(Name::intern("name"), LiteralConstant::Str(Arc::from("core")))]);
        let plain = LiteralConstant::Record(Arc::new(ConstantRecord::structural(fields.clone())));
        let constructor = ConstantRecordConstructor { nominal: Some(name), checked: OnceLock::new() };
        constructor.checked.set(CheckedRecordConstructor {
            instance: SchemaInstance { definition: TypeDefId::from_index(0), arguments: Vec::new() },
            ty: Type::nominal(name, Type::Record(BTreeMap::from([(Name::intern("name"), Type::Str)]).into())).unwrap(),
        }).unwrap();
        let branded = LiteralConstant::Record(Arc::new(ConstantRecord { fields, constructor: Some(Arc::new(constructor)) }));
        assert_eq!(plain, branded);
        let mut existing = PreparedConstants::default();
        existing.values.insert(ExprId::from_index(0), plain);
        let mut other = PreparedConstants::default();
        other.values.insert(ExprId::from_index(0), branded);
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| existing.merge_visible(&other))).is_err());
    }

    #[test]
    fn cli_plan_merge_retains_one_equal_canonical_result() {
        let plan = cli_plan(4);
        let mut output = cli_plan_constants(Arc::clone(&plan));
        let owner = cli_plan_constants(Arc::clone(&plan));
        output.merge_cli_plan_facts(&owner);
        let plans = output.cli_plans.lock().expect("descriptor cache lock");
        assert_eq!(plans.len(), 1);
        let retained = plans
            .get(&((ExprId::from_index(0), None), true))
            .expect("canonical plan was retained")
            .as_ref()
            .expect("plan is valid");
        assert!(Arc::ptr_eq(retained, &plan));
    }

    #[test]
    #[should_panic(expected = "canonical CLI descriptor plan")]
    fn cli_plan_merge_rejects_conflicting_canonical_results() {
        let mut output = cli_plan_constants(cli_plan(4));
        let owner = cli_plan_constants(cli_plan(5));
        output.merge_cli_plan_facts(&owner);
    }

    #[test]
    fn prepared_constants_keep_only_configured_workspace_sources() {
        use crate::syntax::arena::ArenaProgramBuilder;
        use crate::syntax::parser::Parser;
        for source in ["const local = 7\nprint $local\n", "print clean\n"] {
            let mut builder = ArenaProgramBuilder::with_token_capacity(128);
            let unrelated = Parser::parse_source_into_arena_builder(
                SourceId::new(0),
                "const unrelated = 1 / 0\n",
                &mut builder,
            );
            assert!(unrelated.diagnostics.is_empty());
            let root =
                Parser::parse_source_into_arena_builder(SourceId::new(1), source, &mut builder);
            assert!(root.diagnostics.is_empty());
            let program = builder.finish_with_statements(root.statements);
            program.symbol_owner().with_current(|| {
                let view = CheckBundleView::new(&program, None, Some(SourceId::new(1)));
                let constructors = RecordConstructors::collect_bundle(&view);
                let bindings = crate::sema::check::ResolvedBindings::collect(&program);
                let prepared = PreparedConstants::collect_bundle(&view, &constructors, &bindings);
                assert!(
                    prepared.diagnostics.is_empty(),
                    "{:?}",
                    prepared.diagnostics
                );
                assert!(
                    prepared
                        .values
                        .keys()
                        .all(|id| program.arena.expr_span(*id).source_id == SourceId::new(1))
                );
                assert!(prepared.binding_values.iter().all(|(binding, expression)| {
                    bindings
                        .declarations
                        .get(binding)
                        .is_some_and(|declaration| {
                            declaration.span.source_id == SourceId::new(1)
                        })
                        && program.arena.expr_span(*expression).source_id == SourceId::new(1)
                }));
                if source.starts_with("const") {
                    let local = bindings
                        .declarations
                        .iter()
                        .find_map(|(&binding, declaration)| {
                            (declaration.name == Name::intern("local")
                                && declaration.span.source_id == SourceId::new(1))
                            .then_some(binding)
                        })
                        .expect("the configured root declares its local constant");
                    let initializer = prepared.binding_values[&local];
                    assert_eq!(prepared.values[&initializer], LiteralConstant::Int(7));
                } else {
                    assert!(prepared.values.is_empty());
                    assert!(prepared.binding_values.is_empty());
                }
            });
        }
    }

    #[test]
    fn prepared_constants_check_unreachable_declarations_in_configured_sources() {
        use crate::syntax::parser::Parser;
        let parsed = Parser::parse_source_arena_only(
            SourceId::new(0),
            "const valid = 1\nproc unused() { const invalid = 1 / 0 }\n",
        );
        assert!(parsed.diagnostics.is_empty());
        parsed.arena.symbol_owner().with_current(|| {
            let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
            let constructors = RecordConstructors::collect_bundle(&view);
            let bindings = crate::sema::check::ResolvedBindings::collect(&parsed.arena);
            let prepared = PreparedConstants::collect_bundle(&view, &constructors, &bindings);
            assert_eq!(prepared.diagnostics.len(), 1);
            assert_eq!(
                prepared.diagnostics[0].code,
                Some(DiagnosticCode::CheckConst)
            );
        });
    }

    #[test]
    fn prepared_constants_follow_resolved_imports_in_shared_arena() {
        use crate::syntax::arena::ArenaProgramBuilder;
        use crate::syntax::parser::Parser;

        let mut builder = ArenaProgramBuilder::with_token_capacity(256);
        for (source_id, key, name, source) in [
            (0, "unrelated", "unrelated", "const bad = 1 / 0\n"),
            (3, "leaf", "leaf", "const bad = 1 / 0\n"),
        ] {
            let parsed = Parser::parse_source_into_arena_builder(
                SourceId::new(source_id),
                source,
                &mut builder,
            );
            assert!(parsed.diagnostics.is_empty());
            let module_name = builder.symbol_owner().intern(name);
            builder.push_arena_module(
                key.to_string(),
                module_name,
                parsed.source_id(),
                parsed.statements,
            );
        }
        let middle = Parser::parse_source_into_arena_builder(
            SourceId::new(2),
            "use leaf\n",
            &mut builder,
        );
        assert!(middle.diagnostics.is_empty());
        for statement in builder.statement_ids(middle.statements) {
            if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                builder.set_use_resolved(use_id, Arc::from("leaf"));
            }
        }
        let middle_name = builder.symbol_owner().intern("middle");
        builder.push_arena_module(
            "middle".to_string(),
            middle_name,
            middle.source_id(),
            middle.statements,
        );
        let root = Parser::parse_source_into_arena_builder(
            SourceId::new(1),
            "use middle\n",
            &mut builder,
        );
        assert!(root.diagnostics.is_empty());
        for statement in builder.statement_ids(root.statements) {
            if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                builder.set_use_resolved(use_id, Arc::from("middle"));
            }
        }
        let program = builder.finish_with_statements(root.statements);
        program.symbol_owner().with_current(|| {
            let view = CheckBundleView::new(&program, None, Some(SourceId::new(1)));
            assert_eq!(
                view.modules
                    .iter()
                    .map(|module| module.key.as_str())
                    .collect::<Vec<_>>(),
                ["leaf", "middle"]
            );
            let constructors = RecordConstructors::collect_bundle(&view);
            let bindings = crate::sema::check::ResolvedBindings::collect(&program);
            let prepared = PreparedConstants::collect_bundle(&view, &constructors, &bindings);
            assert_eq!(prepared.diagnostics.len(), 1);
            assert_eq!(prepared.diagnostics[0].labels[0].span.source_id, SourceId::new(3));
        });
    }
}

struct ConstantPreparation<'a> {
    program: &'a ArenaProgram,
    constructors: &'a RecordConstructors,
    bindings: &'a crate::sema::check::ResolvedBindings,
    active: FxHashSet<StmtId>,
    prepared: PreparedConstants,
    steps: usize,
    type_constraints: crate::sema::constraints::TypeConstraints,
    expected_schema: Option<SchemaExpectation>,
    constructor_group_depth: usize,
    pending_constructors: Vec<(ExprId, SchemaInstance, LiteralConstant)>,
}

impl PreparedConstants {
    pub(super) fn clear_prepared_declaration_facts(&mut self) {
        self.values.clear();
        self.types.clear();
        self.binary_operators.clear();
        self.record_constructor_instances.clear();
        self.origins.clear();
        self.binding_values.clear();
        self.diagnostics.clear();
        self.cli_wire_enums = Default::default();
    }

    pub(super) fn merge_visible(&mut self, other: &Self) {
        merge_owned_map_by(&mut self.values, &other.values, LiteralConstant::same_prepared_source);
        merge_owned_map(&mut self.types, &other.types);
        merge_owned_map(&mut self.binary_operators, &other.binary_operators);
        merge_owned_map(&mut self.record_constructor_instances, &other.record_constructor_instances);
        merge_owned_map(&mut self.origins, &other.origins);
        merge_owned_map(&mut self.binding_values, &other.binding_values);
        self.diagnostics.extend(other.diagnostics.iter().cloned());
        self.cli_wire_enums
            .merge_visible(&other.cli_wire_enums);
    }

    // Different importing owners can resolve the same immutable descriptor
    // source. Its canonical origin and optional field form one cache key, so
    // equal results are one fact while conflicting results indicate
    // inconsistent checking.
    pub(super) fn merge_cli_plan_facts(&mut self, other: &Self) {
        assert!(
            !Arc::ptr_eq(&self.cli_plans, &other.cli_plans),
            "CLI descriptor caches must remain source-owner scoped"
        );
        let other_plans = other.cli_plans.lock().expect("descriptor cache lock");
        let mut plans = self.cli_plans.lock().expect("descriptor cache lock");
        for (&key, plan) in other_plans.iter() {
            if let Some(existing) = plans.get(&key) {
                assert_eq!(
                    existing, plan,
                    "canonical CLI descriptor plan {key:?} has conflicting results"
                );
            } else {
                plans.insert(key, plan.clone());
            }
        }

        assert!(
            !Arc::ptr_eq(&self.cli_command_plans, &other.cli_command_plans),
            "CLI command descriptor caches must remain source-owner scoped"
        );
        let other_command_plans = other
            .cli_command_plans
            .lock()
            .expect("command descriptor cache lock");
        let mut command_plans = self
            .cli_command_plans
            .lock()
            .expect("command descriptor cache lock");
        for (&key, plan) in other_command_plans.iter() {
            if let Some(existing) = command_plans.get(&key) {
                assert_eq!(
                    existing, plan,
                    "canonical CLI command descriptor plan {key:?} has conflicting results"
                );
            } else {
                command_plans.insert(key, plan.clone());
            }
        }
    }

    pub(super) fn retain_owner_source(
        &mut self,
        program: &ArenaProgram,
        source_id: crate::source::SourceId,
        bindings: &crate::sema::check::ResolvedBindings,
    ) {
        let arena = &program.arena;
        self.values
            .retain(|id, _| arena.expr_span(*id).source_id == source_id);
        self.types
            .retain(|id, _| arena.expr_span(*id).source_id == source_id);
        self.record_constructor_instances
            .retain(|id, _| arena.expr_span(*id).source_id == source_id);
        self.binary_operators.retain(|id, _| arena.expr_span(*id).source_id == source_id);
        self.origins
            .retain(|id, _| arena.expr_span(*id).source_id == source_id);
        self.binding_values.retain(|binding, _| {
            bindings
                .declarations
                .get(binding)
                .is_some_and(|declaration| declaration.span.source_id == source_id)
        });
        self.diagnostics.retain(|diagnostic| {
            diagnostic
                .labels
                .iter()
                .any(|label| label.span.source_id == source_id)
        });
    }

    fn cli_descriptor_origin(&self, arena: &AstArena, expr: ExprId, depth: usize) -> ExprId {
        if depth > 128 {
            return expr;
        }
        if let Some(origin) = self.origins.get(&expr).copied()
            && origin != expr
        {
            return self.cli_descriptor_origin(arena, origin, depth + 1);
        }
        if let ArenaExprKind::Field { base, name } = arena.expr_kind(expr) {
            let base = self.cli_descriptor_origin(arena, base, depth + 1);
            if let ArenaExprKind::Record(fields) = arena.expr_kind(base) {
                for field in arena.record_fields(fields) {
                    if let ArenaRecordFieldKind::Named {
                        name: field_name,
                        value,
                        ..
                    } = field.kind
                        && field_name == name
                    {
                        return self.cli_descriptor_origin(arena, value, depth + 1);
                    }
                }
            }
        }
        expr
    }

    fn cli_descriptor_spans(
        &self,
        arena: &AstArena,
        expr: ExprId,
        spans: &mut BTreeMap<String, crate::source::Span>,
        depth: usize,
    ) {
        if depth > 128 {
            return;
        }
        let origin = self.cli_descriptor_origin(arena, expr, depth);
        if let ArenaExprKind::Record(fields) = arena.expr_kind(origin) {
            for field in arena.record_fields(fields) {
                match field.kind {
                    ArenaRecordFieldKind::Named { name, value, .. } => {
                        let value_origin = self.cli_descriptor_origin(arena, value, depth + 1);
                        spans.insert(name.as_str().to_string(), arena.expr_span(value_origin));
                    }
                    ArenaRecordFieldKind::Spread { expr, .. } => {
                        self.cli_descriptor_spans(arena, expr, spans, depth + 1)
                    }
                    _ => {}
                }
            }
        }
    }

    /// The first two positional fields that a literal schema writes in another
    /// order than the parser binds them, which is field-name order.
    pub(crate) fn cli_misordered_positionals(
        &self,
        arena: &AstArena,
        schema: ExprId,
    ) -> Option<[(Name, crate::source::Span); 2]> {
        let ArenaExprKind::Record(fields) =
            arena.expr_kind(self.cli_descriptor_origin(arena, schema, 0))
        else {
            return None;
        };
        let mut previous: Option<(Name, crate::source::Span)> = None;
        for field in arena.record_fields(fields) {
            let ArenaRecordFieldKind::Named { name, value, .. } = field.kind else {
                continue;
            };
            let descriptor = self.cli_descriptor_origin(arena, value, 0);
            if !self.cli_descriptor_is_positional(arena, descriptor) {
                continue;
            }
            let current = (name, arena.expr_span(descriptor));
            if let Some(previous) = previous
                && *name.as_str() < *previous.0.as_str()
            {
                return Some([previous, current]);
            }
            previous = Some(current);
        }
        None
    }

    fn cli_descriptor_is_positional(&self, arena: &AstArena, descriptor: ExprId) -> bool {
        let ArenaExprKind::Record(fields) = arena.expr_kind(descriptor) else {
            return false;
        };
        let written = |wanted: &str| {
            arena.record_fields(fields).iter().find_map(|field| match field.kind {
                ArenaRecordFieldKind::Named { name, value, .. } if name.as_str() == wanted => Some(value),
                _ => None,
            })
        };
        let known = |value| self.analyze_expression(arena, value);
        let form = written("form").or_else(|| written("use")).and_then(known);
        matches!(written("positional").and_then(known), Some(LiteralConstant::Bool(true)))
            || matches!(form, Some(LiteralConstant::Str(form)) if crate::modules::cli::form_is_positional(&form))
    }

    pub(crate) fn cli_descriptor_plan(
        &self,
        arena: &AstArena,
        expr: ExprId,
        applet: bool,
    ) -> Option<
        Result<Arc<crate::modules::cli::CliDescriptorPlan>, crate::runtime::value::RuntimeError>,
    > {
        self.cli_descriptor_source_plan(
            arena,
            crate::sema::arguments::ArgumentValueSource::Expression(expr),
            applet,
        )
    }

    pub(crate) fn cli_descriptor_source_plan(
        &self,
        arena: &AstArena,
        source: crate::sema::arguments::ArgumentValueSource,
        applet: bool,
    ) -> Option<
        Result<Arc<crate::modules::cli::CliDescriptorPlan>, crate::runtime::value::RuntimeError>,
    > {
        let (constant, origin, field) = self.cli_constant_source(arena, source)?;
        let key = ((origin, field), applet);
        if let Some(plan) = self
            .cli_plans
            .lock()
            .expect("descriptor cache lock")
            .get(&key)
            .cloned()
        {
            return Some(plan);
        }
        let value = cli_constant_value(&constant, &self.cli_wire_enums)?;
        let crate::runtime::value::Value::Record(schema) = value else {
            return None;
        };
        let policy = if applet {
            crate::modules::cli::ParsePolicy::Applet
        } else {
            crate::modules::cli::ParsePolicy::Strict
        };
        let mut descriptor_origins = BTreeMap::new();
        self.cli_descriptor_spans(arena, origin, &mut descriptor_origins, 0);
        let plan = crate::modules::cli::CliDescriptorPlan::normalize(
            schema,
            arena.expr_span(origin),
            policy,
            &descriptor_origins,
        )
        .map(Arc::new);
        self.cli_plans
            .lock()
            .expect("descriptor cache lock")
            .insert(key, plan.clone());
        Some(plan)
    }

    fn cli_constant_source(
        &self,
        arena: &AstArena,
        source: crate::sema::arguments::ArgumentValueSource,
    ) -> Option<(LiteralConstant, ExprId, Option<Name>)> {
        use crate::sema::arguments::ArgumentValueSource;
        match source {
            ArgumentValueSource::Expression(expression) => Some((
                self.analyze_expression(arena, expression)?,
                self.cli_descriptor_origin(arena, expression, 0),
                None,
            )),
            ArgumentValueSource::RecordField { record, field } => {
                let LiteralConstant::Record(fields) = self.analyze_expression(arena, record)?
                else {
                    return None;
                };
                let value = fields.get(&field)?.clone();
                let origin = self.cli_descriptor_origin(arena, record, 0);
                if let ArenaExprKind::Record(entries) = arena.expr_kind(origin) {
                    for entry in arena.record_fields(entries) {
                        if let ArenaRecordFieldKind::Named {
                            name,
                            value: expression,
                            ..
                        } = entry.kind
                            && name == field
                        {
                            return Some((
                                value,
                                self.cli_descriptor_origin(arena, expression, 0),
                                None,
                            ));
                        }
                    }
                }
                Some((value, origin, Some(field)))
            }
            ArgumentValueSource::PositionalSplice(_) => None,
            ArgumentValueSource::CheckedType => None,
        }
    }

    pub(crate) fn cli_commands_plan(
        &self,
        arena: &AstArena,
        commands: crate::sema::arguments::ArgumentValueSource,
        fallback: Option<crate::sema::arguments::ArgumentValueSource>,
    ) -> Option<
        Result<Arc<crate::modules::cli::CliDescriptorPlan>, crate::runtime::value::RuntimeError>,
    > {
        let (constant, origin, field) = self.cli_constant_source(arena, commands)?;
        let fallback = match fallback {
            Some(source) => Some(self.cli_constant_source(arena, source)?),
            None => None,
        };
        let key = (
            (origin, field),
            fallback
                .as_ref()
                .map(|(_, origin, field)| (*origin, *field)),
        );
        if let Some(plan) = self
            .cli_command_plans
            .lock()
            .expect("command descriptor cache lock")
            .get(&key)
            .cloned()
        {
            return Some(plan);
        }
        let crate::runtime::value::Value::Record(schema) =
            cli_constant_value(&constant, &self.cli_wire_enums)?
        else {
            return None;
        };
        let (fallback, fallback_span) = match fallback {
            Some((constant, origin, _)) => {
                let crate::runtime::value::Value::Record(record) =
                    cli_constant_value(&constant, &self.cli_wire_enums)?
                else {
                    return None;
                };
                (Some(record), arena.expr_span(origin))
            }
            None => (None, arena.expr_span(origin)),
        };
        let mut origins = BTreeMap::new();
        self.cli_descriptor_spans(arena, origin, &mut origins, 0);
        let plan = crate::modules::cli::CliDescriptorPlan::normalize_commands(
            schema,
            fallback,
            arena.expr_span(origin),
            &origins,
            fallback_span,
        )
        .map(Arc::new);
        self.cli_command_plans
            .lock()
            .expect("command descriptor cache lock")
            .insert(key, plan.clone());
        Some(plan)
    }

    pub fn analyze_expression(&self, arena: &AstArena, expr: ExprId) -> Option<LiteralConstant> {
        let value =
            LiteralConstant::analyze_prepared(arena, expr, &FxHashMap::default(), &self.values)?;
        constant_size_within_limit(&value).then_some(value)
    }

    pub fn collect(
        program: &ArenaProgram,
        constructors: &RecordConstructors,
        bindings: &crate::sema::check::ResolvedBindings,
    ) -> Self {
        Self::collect_bundle(
            &CheckBundleView::whole_program(program),
            constructors,
            bindings,
        )
    }

    pub(super) fn collect_bundle(
        view: &CheckBundleView<'_>,
        constructors: &RecordConstructors,
        bindings: &crate::sema::check::ResolvedBindings,
    ) -> Self {
        Self::collect_bundle_with_visible_and_diagnostics(
            view,
            constructors,
            bindings,
            bindings,
            &Self::default(),
        )
        .0
    }

    fn view_constant_statements(
        view: &CheckBundleView<'_>,
        bindings: &crate::sema::check::ResolvedBindings,
    ) -> Vec<StmtId> {
        let arena = &view.program.arena;
        let mut statements = bindings.declarations.values().filter_map(|declaration| {
            if let crate::sema::check::BindingKind::Constant(statement) = declaration.kind {
                view.contains_source(arena.stmt_span(statement).source_id).then_some(statement)
            } else { None }
        }).collect::<Vec<_>>();
        statements.sort_unstable();
        statements.dedup();
        statements
    }

    fn view_references(
        view: &CheckBundleView<'_>,
        bindings: &crate::sema::check::ResolvedBindings,
    ) -> Vec<ExprId> {
        let arena = &view.program.arena;
        let mut references = bindings.expression_namespaces.keys().copied().filter(|&id| {
            view.contains_source(arena.expr_span(id).source_id)
                && matches!(arena.expr_kind(id), ArenaExprKind::Ident(_) | ArenaExprKind::Field { .. })
        }).collect::<Vec<_>>();
        references.sort_unstable();
        references
    }

    pub(super) fn collect_bundle_with_visible_and_diagnostics(
        view: &CheckBundleView<'_>,
        constructors: &RecordConstructors,
        bindings: &crate::sema::check::ResolvedBindings,
        owner_bindings: &crate::sema::check::ResolvedBindings,
        visible_constants: &Self,
    ) -> (Self, Vec<crate::diagnostic::Diagnostic>) {
        let program = view.program;
        let arena = &program.arena;
        let statements = Self::view_constant_statements(view, owner_bindings);
        #[cfg(test)]
        assert_eq!(
            statements,
            Self::view_constant_statements(view, bindings),
            "owner constants differ from the visible constants of the view"
        );
        let mut preparation = ConstantPreparation {
            program, constructors, bindings,
            active: FxHashSet::default(), prepared: visible_constants.clone(), steps: 0,
            type_constraints: crate::sema::constraints::TypeConstraints::default(),
            expected_schema: None, constructor_group_depth: 0, pending_constructors: Vec::new(),
        };
        for statement in statements {
            preparation.steps = 0;
            if let Err((span, message)) = preparation.declaration(statement, 0) {
                preparation.prepared.diagnostics.push(
                    crate::diagnostic::Diagnostic::error(message)
                        .with_code(DiagnosticCode::CheckConst)
                        .with_label(crate::diagnostic::Label::primary(span, "constant preparation failed")),
                );
            }
        }
        let has_visible_constants = !preparation.prepared.values.is_empty()
            || !preparation.prepared.diagnostics.is_empty();
        if has_visible_constants {
            let references = Self::view_references(view, owner_bindings);
            #[cfg(test)]
            assert_eq!(
                references,
                Self::view_references(view, bindings),
                "owner references differ from the visible references of the view"
            );
            for id in references {
                preparation.steps = 0;
                if let Ok(value) = preparation.expression(id, bindings.expression_namespaces[&id], None, 0) {
                    preparation.prepared.types.entry(id).or_insert_with(|| value.value_type());
                    preparation.prepared.values.insert(id, value);
                }
            }
            for &id in owner_bindings.declarations.keys() {
                if let Some(statement) = bindings.constant(id)
                    && view.contains_source(arena.stmt_span(statement).source_id)
                    && let ArenaStmtKind::Const { initializer: ArenaExprOrRun::Expr(expr), .. } = arena.stmt_kind(statement)
                {
                    preparation.prepared.binding_values.insert(id, expr);
                }
            }
        }
        let (wire_enums, wire_diagnostics) =
            crate::sema::wire_enums::PreparedWireEnums::prepare_bundle(view, |expr| {
                preparation.prepared.analyze_expression(arena, expr)
            });
        preparation.prepared.cli_wire_enums = wire_enums;
        preparation.prepared.types.retain(|_, ty| !ty.contains_inference());
        (preparation.prepared, wire_diagnostics)
    }
}

fn merge_owned_map<K, V>(target: &mut FxHashMap<K, V>, source: &FxHashMap<K, V>)
where
    K: Copy + Eq + std::hash::Hash + std::fmt::Debug,
    V: Clone + Eq + std::fmt::Debug,
{
    merge_owned_map_by(target, source, PartialEq::eq);
}

fn merge_owned_map_by<K, V>(target: &mut FxHashMap<K, V>, source: &FxHashMap<K, V>, same: impl Fn(&V, &V) -> bool)
where
    K: Copy + Eq + std::hash::Hash + std::fmt::Debug,
    V: Clone + std::fmt::Debug,
{
    for (&key, value) in source {
        if let Some(existing) = target.get(&key) {
            assert!(same(existing, value), "prepared fact {key:?} has conflicting owner records: {existing:?} vs {value:?}");
        } else {
            target.insert(key, value.clone());
        }
    }
}

pub(crate) fn cli_constant_value(
    value: &LiteralConstant,
    enums: &crate::sema::wire_enums::PreparedWireEnums,
) -> Option<crate::runtime::value::Value> {
    use crate::runtime::value::{DurationValue, FloatValue, PathValue, RegexValue, Value};
    Some(match value {
        LiteralConstant::Null => Value::Null,
        LiteralConstant::Bool(value) => Value::Bool(*value),
        LiteralConstant::Int(value) => Value::Int(*value),
        LiteralConstant::Float(value) => Value::Float(FloatValue::new(f64::from_bits(*value))),
        LiteralConstant::Duration(millis) => Value::Duration(DurationValue { millis: *millis }),
        LiteralConstant::Str(value) => Value::Str(value.clone()),
        LiteralConstant::Bytes(value) => Value::Bytes(value.as_ref().to_vec()),
        LiteralConstant::Path(value) => Value::Path(PathValue::from_text(value).ok()?),
        LiteralConstant::Regex(literal) => Value::Regex(RegexValue {
            pattern: literal.pattern.to_string(),
            regex: literal.prepared.get()?.as_ref().ok()?.clone(),
        }),
        LiteralConstant::Tag {
            family,
            variant,
            fields,
        } => Value::Tag {
            type_name: *family,
            wire: enums.mappings.get(family).cloned(),
            name: Arc::from(variant.as_str().as_str()),
            fields: fields
                .iter()
                .map(|value| cli_constant_value(value, enums))
                .collect::<Option<Vec<_>>>()?,
        },
        LiteralConstant::EmptyMap => Value::Map(BTreeMap::new()),
        LiteralConstant::Map(values) => Value::Map(
            values
                .iter()
                .map(|(name, value)| Some((name.clone(), cli_constant_value(value, enums)?)))
                .collect::<Option<_>>()?,
        ),
        LiteralConstant::List(values) => Value::List(
            values
                .iter()
                .map(|value| cli_constant_value(value, enums))
                .collect::<Option<Vec<_>>>()?,
        ),
        LiteralConstant::Set(values) => Value::Set(values.as_ref().clone()),
        LiteralConstant::Record(values) => Value::Record(
            values
                .iter()
                .map(|(name, value)| {
                    Some((
                        Arc::<str>::from(name.as_str().as_str()),
                        cli_constant_value(value, enums)?,
                    ))
                })
                .collect::<Option<_>>()?,
        ),
    })
}

impl ConstantPreparation<'_> {
    /// The enum variant a leading-dot `.name` selects from an expected enum
    /// type, by the enum's nominal identity rather than a visible spelling.
    fn set_from_argument(&self, callee: ExprId, args: crate::syntax::arena::ArenaRange) -> Option<ExprId> {
        use crate::syntax::arena::ArenaCallArgKind;
        let arena = &self.program.arena;
        let ArenaExprKind::Field { base, name } = arena.expr_kind(callee) else {
            return None;
        };
        let ArenaExprKind::Ident(module) = arena.expr_kind(base) else {
            return None;
        };
        if module != "set" || name != "from" || self.bindings.expressions.contains_key(&base) {
            return None;
        }
        match arena.call_args(args) {
            [arg] => match arg.kind {
                ArenaCallArgKind::Positional(items) => Some(items),
                _ => None,
            },
            _ => None,
        }
    }

    fn inferred_tag_constructor(
        &self,
        callee: ExprId,
        expected: Option<&Type>,
    ) -> Option<(Name, Name, Vec<TypeExprId>)> {
        let arena = &self.program.arena;
        let ArenaExprKind::Field { base, name } = arena.expr_kind(callee) else {
            return None;
        };
        if !matches!(arena.expr_kind(base), ArenaExprKind::Item) {
            return None;
        }
        let mut expected = expected?;
        while let Type::Optional(inner) = expected {
            expected = inner;
        }
        let Type::Tag(type_name) = expected else {
            return None;
        };
        self.constructors
            .nominal_names
            .iter()
            .filter(|(_, nominal)| *nominal == type_name)
            .find_map(|(definition, _)| {
                let ArenaTypeDefBody::TagUnion(variants) = arena.type_def(*definition).body else {
                    return None;
                };
                arena
                    .tag_variants(variants)
                    .iter()
                    .find(|variant| variant.name == name)
                    .map(|variant| {
                        (
                            *type_name,
                            name,
                            arena
                                .extra_range(variant.fields)
                                .iter()
                                .map(|raw| TypeExprId::from_index(*raw as usize))
                                .collect(),
                        )
                    })
            })
    }

    fn tag_constructor(
        &self,
        callee: ExprId,
        namespace: Option<Name>,
    ) -> Option<(Name, Name, Vec<TypeExprId>)> {
        let arena = &self.program.arena;
        let (namespace, name, qualified) = match arena.expr_kind(callee) {
            ArenaExprKind::Ident(_) if self.bindings.expressions.contains_key(&callee) => return None,
            ArenaExprKind::Ident(name) => (namespace, name, false),
            ArenaExprKind::Field { base, name } => {
                let ArenaExprKind::Ident(alias) = arena.expr_kind(base) else {
                    return None;
                };
                (
                    Some(
                        *self
                            .constructors
                            .imports
                            .get(&(namespace, alias))?,
                    ),
                    name,
                    true,
                )
            }
            _ => return None,
        };
        for ((owner, family), definition) in &self.constructors.definitions {
            if *owner != namespace
                || (qualified && !self.constructors.exports.contains(&(*owner, *family)))
            {
                continue;
            }
            if let ArenaTypeDefBody::TagUnion(variants) = arena.type_def(*definition).body {
                for variant in arena.tag_variants(variants) {
                    if variant.name == name {
                        return Some((
                            self.constructors.nominal_names[definition],
                            name,
                            arena
                                .extra_range(variant.fields)
                                .iter()
                                .map(|raw| TypeExprId::from_index(*raw as usize))
                                .collect(),
                        ));
                    }
                }
            }
        }
        None
    }

    fn declaration(
        &mut self,
        id: StmtId,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        let statement = self.program.arena.stmt(id);
        let ArenaStmtKind::Const {
            target,
            ty,
            initializer: ArenaExprOrRun::Expr(expr),
        } = statement.kind
        else {
            return Err((statement.span, "const requires a data expression".into()));
        };
        if let Some(value) = self.prepared.values.get(&expr) {
            return Ok(value.clone());
        }
        if !matches!(self.program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name.as_str().as_str() != "_")
        {
            return Err((statement.span, "const requires one ordinary name".into()));
        }
        if !self.active.insert(id) {
            return Err((statement.span, "constant dependency cycle".into()));
        }
        let namespace = self.bindings.expression_namespaces[&expr];
        let expected = ty.map(|ty| {
            self.constructors
                .resolve_type(&self.program.arena, ty, namespace)
        });
        let schema = ty.and_then(|ty| {
            self.constructors
                .annotation_expectation(&self.program.arena, ty, namespace)
                .ok()
        });
        // A referenced declaration must infer its own constructors before its
        // value is checked. Only syntactically nested constructors share the
        // caller's group (e.g. an empty field anchored by a later argument).
        let caller_depth = std::mem::take(&mut self.constructor_group_depth);
        let caller_pending = std::mem::take(&mut self.pending_constructors);
        let result = self.expression_with_schema(expr, namespace, expected.as_ref(), schema, depth + 1);
        self.pending_constructors = caller_pending;
        self.constructor_group_depth = caller_depth;
        self.active.remove(&id);
        let value = result?;
        if expected
            .as_ref()
            .is_some_and(|ty| !constant_type_allowed(ty))
        {
            return Err((statement.span, "const requires a concrete data type".into()));
        }
        if expected.is_none()
            && !constant_type_allowed(
                self.prepared
                    .types
                    .get(&expr)
                    .unwrap_or(&value.value_type()),
            )
        {
            return Err((
                statement.span,
                "const empty containers require a concrete type annotation".into(),
            ));
        }
        if expected
            .as_ref()
            .is_some_and(|ty| !constant_matches_type(&value, ty))
        {
            return Err((
                statement.span,
                "constant value does not match its declared type".into(),
            ));
        }
        let inferred = self
            .prepared
            .types
            .get(&expr)
            .cloned()
            .unwrap_or_else(|| value.value_type());
        self.prepared
            .types
            .insert(expr, expected.unwrap_or(inferred));
        self.prepared.origins.entry(expr).or_insert(expr);
        self.prepared.values.insert(expr, value.clone());
        Ok(value)
    }

    fn reference(
        &mut self,
        binding: Option<crate::sema::check::BindingId>,
        span: crate::source::Span,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        let Some(binding) = binding else {
            return Err((span, "const reference must resolve to a const declaration".into()));
        };
        let Some(statement) = self.bindings.constant(binding) else {
            return Err((span, "const cannot reference a runtime binding".into()));
        };
        self.declaration(statement, depth + 1)
    }

    fn expression_reference(
        &mut self,
        id: ExprId,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        let arena = &self.program.arena;
        let binding = self.bindings.expressions.get(&id).copied();
        let value = self.reference(binding, arena.expr_span(id), depth)?;
        let statement = self.bindings.constant(binding.expect("reference succeeded")).expect("constant reference");
        if let ArenaStmtKind::Const { initializer: ArenaExprOrRun::Expr(initializer), .. } = arena.stmt_kind(statement) {
            if let Some(ty) = self.prepared.types.get(&initializer).cloned() {
                self.prepared.types.insert(id, ty);
            }
            self.prepared.origins.insert(id, self.prepared.origins.get(&initializer).copied().unwrap_or(initializer));
        }
        Ok(value)
    }

    fn expression_with_schema(
        &mut self,
        id: ExprId,
        namespace: Option<Name>,
        expected: Option<&Type>,
        schema: Option<SchemaExpectation>,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        let previous = std::mem::replace(&mut self.expected_schema, schema);
        let result = self.expression(id, namespace, expected, depth);
        self.expected_schema = previous;
        result
    }

    fn expression(
        &mut self,
        id: ExprId,
        namespace: Option<Name>,
        expected: Option<&Type>,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        let group_depth = self.constructor_group_depth;
        let pending_length = self.pending_constructors.len();
        let previous_schema = self.expected_schema.clone();
        if expected.is_none() {
            self.expected_schema = None;
        }
        let resolved = expected.and_then(|ty| self.type_constraints.resolve(ty).ok());
        let result = self.expression_inner(id, namespace, resolved.as_ref().or(expected), depth);
        self.expected_schema = previous_schema;
        if result.is_err() {
            self.constructor_group_depth = group_depth;
            self.pending_constructors.truncate(pending_length);
        }
        result
    }

    /// The type an element of an untyped list, map, or record literal was
    /// prepared with, when it says more than the element's value does: a
    /// size literal is `UInt` although its value is an integer. A written
    /// type for the collection decides instead.
    fn declared_literal_type(
        &self,
        element: Option<ExprId>,
        expected: Option<&Type>,
    ) -> Option<Type> {
        if expected.is_some_and(|ty| !ty.contains_inference()) {
            return None;
        }
        self.prepared
            .types
            .get(&element?)
            .filter(|ty| !ty.contains_inference())
            .cloned()
    }

    fn expression_inner(
        &mut self,
        id: ExprId,
        namespace: Option<Name>,
        expected: Option<&Type>,
        depth: usize,
    ) -> Result<LiteralConstant, (crate::source::Span, String)> {
        use crate::syntax::arena::ArenaCallArgKind;
        let arena = &self.program.arena;
        let expr = arena.expr(id);
        let failure = || {
            (
                expr.span,
                "expression is outside the bounded constant data subset".to_string(),
            )
        };
        self.steps += 1;
        if depth > 128 || self.steps > 100_000 {
            return Err((expr.span, "constant preparation limit exceeded".into()));
        }
        let value = match expr.kind {
            ArenaExprKind::Ident(_) => {
                if let Some((family, variant, fields)) = self.tag_constructor(id, namespace) {
                    if !fields.is_empty() {
                        return Err(failure());
                    }
                    LiteralConstant::Tag {
                        family,
                        variant,
                        fields: Arc::new(Vec::new()),
                    }
                } else {
                    self.expression_reference(id, depth)?
                }
            }
            ArenaExprKind::Field { base, .. }
                if matches!(arena.expr_kind(base), ArenaExprKind::Item) =>
            {
                let (family, variant, fields) = self
                    .inferred_tag_constructor(id, expected)
                    .ok_or_else(failure)?;
                if !fields.is_empty() {
                    return Err(failure());
                }
                LiteralConstant::Tag {
                    family,
                    variant,
                    fields: Arc::new(Vec::new()),
                }
            }
            ArenaExprKind::Field { base, name } => {
                let module_reference = self.bindings.expressions.get(&base)
                    .is_some_and(|binding| matches!(self.bindings.declarations[binding].kind,
                        crate::sema::check::BindingKind::Module(_)));
                if module_reference {
                    if let Some((family, variant, fields)) = self.tag_constructor(id, namespace) {
                        if !fields.is_empty() {
                            return Err(failure());
                        }
                        return Ok(LiteralConstant::Tag {
                            family,
                            variant,
                            fields: Arc::new(Vec::new()),
                        });
                    }
                    let binding = self.bindings.expressions.get(&id).copied().ok_or_else(failure)?;
                    if !self.bindings.declarations[&binding].exported {
                        return Err((expr.span, "constant is private to its module".into()));
                    }
                    self.expression_reference(id, depth)?
                } else {
                    let value = self.expression(base, namespace, None, depth + 1)?;
                    let source_type = self
                        .prepared
                        .types
                        .get(&base)
                        .cloned()
                        .unwrap_or_else(|| value.value_type());
                    let (Type::Record(fields), LiteralConstant::Record(values)) =
                        (source_type, value)
                    else {
                        return Err(failure());
                    };
                    let ty = fields.get(&name).ok_or_else(failure)?.clone();
                    self.prepared.types.insert(id, ty);
                    values.get(&name).ok_or_else(failure)?.clone()
                }
            }
            ArenaExprKind::Unary { op, expr: child } => {
                let child = self.expression(child, namespace, None, depth + 1)?;
                match (op, child) {
                    (UnaryOp::Not, LiteralConstant::Bool(value)) => LiteralConstant::Bool(!value),
                    (UnaryOp::Neg, LiteralConstant::Int(value)) => {
                        LiteralConstant::Int(value.checked_neg().ok_or_else(failure)?)
                    }
                    (UnaryOp::Neg, LiteralConstant::Float(value)) => {
                        LiteralConstant::Float((-f64::from_bits(value)).to_bits())
                    }
                    _ => return Err(failure()),
                }
            }
            ArenaExprKind::Binary { op, left, right } => {
                let (left_id, right_id) = (left, right);
                let left = self.expression(left, namespace, None, depth + 1)?;
                let right = self.expression(right, namespace, None, depth + 1)?;
                let left_type = self.prepared.types.get(&left_id).cloned().unwrap_or_else(|| left.value_type());
                let right_type = self.prepared.types.get(&right_id).cloned().unwrap_or_else(|| right.value_type());
                let value = if matches!(
                    op,
                    crate::syntax::node::BinaryOp::Eq | crate::syntax::node::BinaryOp::Ne
                ) {
                    if !right_type.matches_expected(&left_type) {
                        return Err((
                            expr.span,
                            "constant equality operands have incompatible types".into(),
                        ));
                    }
                    let equal = constant_values_equal(&left, &right);
                    LiteralConstant::Bool(if op == crate::syntax::node::BinaryOp::Eq {
                        equal
                    } else {
                        !equal
                    })
                } else {
                    fold_constant_binary(op, left, right).ok_or_else(|| {
                        (
                            expr.span,
                            "invalid constant operation or arithmetic overflow".into(),
                        )
                    })?
                };
                self.prepared.binary_operators.insert(id, PreparedBinaryOperator { operator: op, left_type, right_type, result_type: value.value_type() });
                value
            }
            ArenaExprKind::List(items) => {
                // The elements and spreads are read against the base; the
                // finished value is judged against a validation below.
                let list_expected = expected.map(Type::unvalidated);
                let item_ty = match list_expected {
                    Some(Type::List(item)) => Some(item.as_ref()),
                    _ => None,
                };
                let mut values = Vec::new();
                // The first element decides an untyped list's item type, as
                // it does for a runtime list.
                let mut first_item = None;
                for item in arena.list_elements(items) {
                    if item.splice_span.is_some() {
                        let LiteralConstant::List(items) =
                            self.expression(item.value, namespace, list_expected, depth + 1)?
                        else {
                            return Err(failure());
                        };
                        values.extend(items.iter().cloned());
                    } else {
                        if values.is_empty() {
                            first_item = Some(item.value);
                        }
                        let schema = self
                            .expected_schema
                            .as_ref()
                            .and_then(|schema| {
                                schema.value_context().children.get(&SchemaComponent::Item)
                            })
                            .cloned();
                        values.push(self.expression_with_schema(
                            item.value,
                            namespace,
                            item_ty,
                            schema,
                            depth + 1,
                        )?);
                    }
                }
                if let Some(item) = self.declared_literal_type(first_item, expected)
                    && values
                        .iter()
                        .all(|value| constant_matches_type(value, &item))
                {
                    self.prepared.types.insert(id, Type::List(Box::new(item)));
                }
                LiteralConstant::List(Arc::new(values))
            }
            ArenaExprKind::Record(fields) => {
                let map = matches!(expected, Some(Type::Map(_, _)))
                    || arena
                        .record_fields(fields)
                        .iter()
                        .any(|field| matches!(field.kind, ArenaRecordFieldKind::Computed { .. }));
                let mut values = BTreeMap::new();
                let mut map_values = BTreeMap::new();
                let mut first_map_value = None;
                let mut field_values = Vec::new();
                let (key_context, value_context) = match expected {
                    Some(Type::Map(key, value)) => (Some(key.as_ref()), Some(value.as_ref())),
                    _ => (None, None),
                };
                for field in arena.record_fields(fields) {
                    let (name, key, value) = match field.kind {
                        ArenaRecordFieldKind::Path { .. } => return Err(failure()),
                        ArenaRecordFieldKind::Computed { key, value, .. } => {
                            let key = self
                                .expression(key, namespace, key_context, depth + 1)?
                                .map_key()
                                .ok_or_else(failure)?;
                            (None, key, value)
                        }
                        ArenaRecordFieldKind::Named { name, value, .. } => {
                            (Some(name), MapKey::from(name.as_str().as_str()), value)
                        }
                        ArenaRecordFieldKind::Shorthand { name, .. } => {
                            let value = self.reference(self.bindings.at(expr.span, name), expr.span, depth + 1)?;
                            if map {
                                map_values.insert(MapKey::from(name.as_str().as_str()), value);
                            } else if values.insert(name, value).is_some() {
                                return Err(failure());
                            }
                            continue;
                        }
                        ArenaRecordFieldKind::Spread { expr: child, .. } => {
                            match self.expression(child, namespace, expected, depth + 1)? {
                                LiteralConstant::Record(entries) if !map => values.extend(
                                    entries.iter().map(|(key, value)| (*key, value.clone())),
                                ),
                                LiteralConstant::Map(entries) if map => map_values.extend(
                                    entries
                                        .iter()
                                        .map(|(key, value)| (key.clone(), value.clone())),
                                ),
                                _ => return Err(failure()),
                            }
                            continue;
                        }
                    };
                    let child_ty = if map {
                        value_context
                    } else {
                        match (expected, name) {
                            (Some(Type::Record(fields)), Some(name)) => fields.get(&name),
                            _ => None,
                        }
                    };
                    let component = if map {
                        Some(SchemaComponent::Value)
                    } else {
                        name.map(SchemaComponent::Field)
                    };
                    let schema = component
                        .and_then(|component| {
                            self.expected_schema
                                .as_ref()
                                .and_then(|schema| schema.value_context().children.get(&component))
                        })
                        .cloned();
                    let value_expr = value;
                    let value =
                        self.expression_with_schema(value, namespace, child_ty, schema, depth + 1)?;
                    if map {
                        if map_values.is_empty() {
                            first_map_value = Some(value_expr);
                        }
                        map_values.insert(key, value);
                    } else {
                        let name = name.ok_or_else(failure)?;
                        field_values.push((name, value_expr));
                        if values.insert(name, value).is_some() {
                            return Err(failure());
                        }
                    }
                }
                if map {
                    if !map_values.is_empty()
                        && !constant_map_key_type(map_values.keys()).is_map_key()
                    {
                        return Err((
                            expr.span,
                            "constant Map keys must have one scalar domain".into(),
                        ));
                    }
                    if let Some(value) = self.declared_literal_type(first_map_value, expected)
                        && map_values
                            .values()
                            .all(|entry| constant_matches_type(entry, &value))
                    {
                        self.prepared.types.insert(
                            id,
                            Type::Map(
                                Box::new(constant_map_key_type(map_values.keys())),
                                Box::new(value),
                            ),
                        );
                    }
                    LiteralConstant::Map(Arc::new(map_values))
                } else {
                    let value = LiteralConstant::Record(Arc::new(ConstantRecord::structural(values)));
                    let declared: Vec<(Name, Type)> = field_values
                        .into_iter()
                        .filter_map(|(name, field)| {
                            Some((name, self.declared_literal_type(Some(field), expected)?))
                        })
                        .collect();
                    if !declared.is_empty()
                        && let Type::Record(mut fields) = value.value_type()
                    {
                        Composite::make_mut(&mut fields).extend(declared);
                        self.prepared.types.insert(id, Type::Record(fields));
                    }
                    value
                }
            }
            ArenaExprKind::Call { callee, args } => {
                if let Some(items) = self.set_from_argument(callee, args) {
                    let list_expected = match expected.map(Type::unvalidated) {
                        Some(Type::Set(element)) => Some(Type::List(element.clone())),
                        _ => None,
                    };
                    let LiteralConstant::List(values) =
                        self.expression(items, namespace, list_expected.as_ref(), depth + 1)?
                    else {
                        return Err(failure());
                    };
                    let mut elements = BTreeSet::new();
                    for value in values.iter() {
                        elements.insert(value.map_key().ok_or_else(failure)?);
                    }
                    return Ok(LiteralConstant::Set(Arc::new(elements)));
                }
                if let Some((family, variant, fields)) = self
                    .inferred_tag_constructor(callee, expected)
                    .or_else(|| self.tag_constructor(callee, namespace))
                {
                    let args = arena.call_args(args);
                    if args.len() != fields.len() {
                        return Err(failure());
                    }
                    let mut values = Vec::new();
                    for (arg, field) in args.iter().zip(fields) {
                        let ArenaCallArgKind::Positional(value) = arg.kind else {
                            return Err(failure());
                        };
                        let ty = self.constructors.resolve_type(
                            arena,
                            field,
                            namespace,
                        );
                        let value = self.expression(value, namespace, Some(&ty), depth + 1)?;
                        if !constant_matches_type(&value, &ty) {
                            return Err(failure());
                        }
                        values.push(value);
                    }
                    return Ok(LiteralConstant::Tag {
                        family,
                        variant,
                        fields: Arc::new(values),
                    });
                }
                let definition = self
                    .constructors
                    .resolve_call(arena, callee, namespace)
                    .ok_or_else(failure)?;
                let inference = self
                    .constructors
                    .begin_constructor_inference(
                        arena,
                        callee,
                        namespace,
                        expr.span,
                        0,
                        expected,
                        self.expected_schema.as_ref(),
                        &mut self.type_constraints,
                    )
                    .map_err(|error| (expr.span, error.message))?;
                let constructor_nominal = inference.ty.nominal_name();
                let Type::Record(field_types) = inference.ty.into_unvalidated() else {
                    return Err(failure());
                };
                self.constructor_group_depth += 1;
                let mut values = self
                    .constructors
                    .defaults(definition)
                    .cloned()
                    .unwrap_or_default();
                let default_namespace = self.constructors.namespace(definition);
                if let ArenaTypeDefBody::RecordSchema(fields) = arena.type_def(definition).body {
                    for field in arena.schema_fields(fields) {
                        if let Some(default) = field.default
                            && let std::collections::btree_map::Entry::Vacant(entry) =
                                values.entry(field.name)
                        {
                            entry.insert(self.expression(
                                default,
                                default_namespace,
                                field_types.get(&field.name),
                                depth + 1,
                            )?);
                        }
                    }
                }
                let mut supplied = FxHashSet::default();
                let declared = self.constructors.declared_fields(arena, definition);
                let mut positional = 0usize;
                for arg in arena.call_args(args) {
                    let named = match arg.kind {
                        ArenaCallArgKind::Named { name, value, .. } => Some((name, value)),
                        // Positional fields come first, in declaration order.
                        ArenaCallArgKind::Positional(value) if positional == supplied.len() => {
                            let (name, _) = declared.get(positional).ok_or_else(failure)?;
                            positional += 1;
                            Some((*name, value))
                        }
                        _ => None,
                    };
                    match (named, &arg.kind) {
                        (Some((name, value)), _) => {
                            let ty = field_types.get(&name).ok_or_else(failure)?;
                            if !supplied.insert(name) {
                                return Err(failure());
                            }
                            let schema = inference
                                .expectation
                                .children
                                .get(&SchemaComponent::Field(name))
                                .cloned();
                            values.insert(
                                name,
                                self.expression_with_schema(
                                    value,
                                    namespace,
                                    Some(ty),
                                    schema,
                                    depth + 1,
                                )?,
                            );
                        }
                        (None, &ArenaCallArgKind::NamedSpread { value, .. }) => {
                            let prepared = self.expression(value, namespace, None, depth + 1)?;
                            let visible = self
                                .prepared
                                .types
                                .get(&value)
                                .cloned()
                                .unwrap_or_else(|| prepared.value_type());
                            let (Type::Record(visible), LiteralConstant::Record(record)) =
                                (visible, prepared)
                            else {
                                return Err(failure());
                            };
                            for (name, actual) in visible.iter() {
                                let name = *name;
                                let ty = field_types.get(&name).ok_or_else(failure)?;
                                if !supplied.insert(name) {
                                    return Err(failure());
                                }
                                self.type_constraints
                                    .constrain(ty, actual, arena.expr_span(value))
                                    .map_err(|conflict| {
                                        (
                                            arena.expr_span(value),
                                            format!(
                                                "expected {}, found {}",
                                                conflict.expected, conflict.actual
                                            ),
                                        )
                                    })?;
                                let value =
                                    record.get(&name).ok_or_else(failure)?.clone().in_type(ty);
                                if !ty.contains_inference() && !constant_matches_type(&value, ty) {
                                    return Err(failure());
                                }
                                values.insert(name, value);
                            }
                        }
                        _ => return Err(failure()),
                    }
                }
                if let Some((left, right)) = self
                    .constructors
                    .positional_conflict(arena, definition, positional)
                {
                    return Err((
                        expr.span,
                        format!(
                            "fields `{left}` and `{right}` can hold the same value, so they must be passed by name"
                        ),
                    ));
                }
                if field_types.keys().any(|name| !values.contains_key(name)) {
                    return Err(failure());
                }
                for (name, value) in &mut values {
                    let ty = field_types.get(name).ok_or_else(failure)?;
                    *value = value.clone().in_type(ty);
                    if !ty.contains_inference() && !constant_matches_type(value, ty) {
                        return Err(failure());
                    }
                }
                let value = LiteralConstant::Record(Arc::new(ConstantRecord {
                    fields: values,
                    constructor: Some(Arc::new(ConstantRecordConstructor { nominal: constructor_nominal, checked: OnceLock::new() })),
                }));
                self.prepared.types.insert(id, Type::Record(field_types));
                self.pending_constructors
                    .push((id, inference.instance, value.clone()));
                self.constructor_group_depth -= 1;
                if self.constructor_group_depth == 0 {
                    for (expression, instance, value) in
                        std::mem::take(&mut self.pending_constructors)
                    {
                        let fact = self
                            .constructors
                            .finish_constructor_inference(arena, &instance, &self.type_constraints)
                            .map_err(|error| (arena.expr_span(expression), error.message))?;
                        let LiteralConstant::Record(record) = &value else { unreachable!() };
                        let constructor = record.constructor.as_ref().expect("constructor record retains its source proof");
                        if constructor.nominal != fact.ty.nominal_name() { return Err((arena.expr_span(expression), "constant constructor nominal identity changed during inference".into())); }
                        constructor.checked.set(fact.clone()).map_err(|_| (arena.expr_span(expression), "constant constructor proof was finalized twice".into()))?;
                        let value = value.in_type(&fact.ty);
                        if !constant_matches_type(&value, &fact.ty) {
                            return Err((
                                arena.expr_span(expression),
                                "constant constructor fields do not match its inferred instance"
                                    .into(),
                            ));
                        }
                        self.prepared.types.insert(expression, fact.ty.clone());
                        self.prepared.values.insert(expression, value);
                        self.prepared
                            .record_constructor_instances
                            .insert(expression, fact);
                    }
                    for ty in self.prepared.types.values_mut().chain(self.prepared.binary_operators.values_mut().flat_map(|operation| [&mut operation.left_type, &mut operation.right_type, &mut operation.result_type])) {
                        if ty.contains_inference() {
                            *ty = self.type_constraints.resolve(ty).map_err(|_| {
                                (
                                    expr.span,
                                    "constant constructor type cannot be resolved".into(),
                                )
                            })?;
                        }
                    }
                    self.prepared.values.get(&id).cloned().unwrap_or(value)
                } else {
                    value
                }
            }
            // A size literal is `UInt`, which its integer value alone does
            // not say; a concrete expected type still decides the constant's.
            ArenaExprKind::Int(literal) if arena.int_literal(literal).is_size() => {
                let bytes = arena.int_literal(literal).value().ok_or_else(failure)?;
                if expected.is_none_or(Type::contains_inference) {
                    self.prepared.types.insert(id, Type::UInt);
                }
                LiteralConstant::Int(bytes)
            }
            ArenaExprKind::Null
            | ArenaExprKind::Bool(_)
            | ArenaExprKind::Float(_)
            | ArenaExprKind::Duration(_)
            | ArenaExprKind::Str(_)
            | ArenaExprKind::PathStr(_)
            | ArenaExprKind::GlobStr(_)
            | ArenaExprKind::FmtString(_)
            | ArenaExprKind::PathFmtString(_)
            | ArenaExprKind::Int(_)
            | ArenaExprKind::Bytes(_)
            | ArenaExprKind::Regex(_)
            | ArenaExprKind::Item
            | ArenaExprKind::ListComp { .. }
            | ArenaExprKind::MapComp { .. }
            | ArenaExprKind::If { .. }
            | ArenaExprKind::Match { .. }
            | ArenaExprKind::PatternTest { .. }
            | ArenaExprKind::PatternCondition { .. }
            | ArenaExprKind::ValuePipelineCall { .. }
            | ArenaExprKind::NullSafeField { .. }
            | ArenaExprKind::Index { .. }
            | ArenaExprKind::Slice { .. }
            | ArenaExprKind::EnvString(_)
            | ArenaExprKind::EnvPathList
            | ArenaExprKind::Pipeline { .. }
            | ArenaExprKind::StructuredPipeline { .. }
            | ArenaExprKind::Run(_)
            | ArenaExprKind::Spawn(_)
            | ArenaExprKind::Wait(_)
            | ArenaExprKind::Try(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ValueBlock(_)
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::ResourceScope { .. } => {
                LiteralConstant::analyze(arena, id, &FxHashMap::default()).ok_or_else(failure)?
            }
        };
        // An expected type that still holds an inference variable, such as a
        // generic constructor's field before its argument binds `T`, is not a
        // type to match against: the constraint below binds and checks it.
        if matches!(
            expr.kind,
            ArenaExprKind::Ident(_) | ArenaExprKind::Field { .. }
        ) && let (Some(expected), Some(actual)) = (expected, self.prepared.types.get(&id))
            && !expected.contains_inference()
            && !actual.matches_expected(expected)
        {
            return Err((
                expr.span,
                "constant reference does not match its expected type".into(),
            ));
        }
        let value = expected.map_or_else(|| value.clone(), |ty| value.clone().in_type(ty));
        if let Some(expected) = expected {
            if expected.contains_inference() {
                let actual = self
                    .prepared
                    .types
                    .get(&id)
                    .cloned()
                    .filter(|ty| !ty.contains_inference())
                    .unwrap_or_else(|| value.value_type());
                self.type_constraints
                    .constrain(expected, &actual, expr.span)
                    .map_err(|conflict| {
                        (
                            expr.span,
                            format!("expected {}, found {}", conflict.expected, conflict.actual),
                        )
                    })?;
            } else if !constant_matches_type(&value, expected) {
                return Err((expr.span, CONSTANT_TYPE_FIT_FAILURE.into()));
            }
        }
        if let Some(ty) = expected {
            self.prepared.types.insert(id, ty.clone());
        }
        if self.constructor_group_depth == 0
            && expected.is_none()
            && !constant_type_allowed(self.prepared.types.get(&id).unwrap_or(&value.value_type()))
        {
            return Err((
                expr.span,
                "constant containers require concrete type context".into(),
            ));
        }
        if !constant_size_within_limit(&value) {
            return Err((
                expr.span,
                "constant data exceeds the preparation limit".into(),
            ));
        }
        if let LiteralConstant::Path(path) = &value
            && path.as_bytes().contains(&0)
        {
            return Err((expr.span, "constant path contains a NUL byte".into()));
        }
        Ok(value)
    }
}

fn constant_type_allowed(ty: &Type) -> bool {
    match ty {
        Type::Null
        | Type::Bool
        | Type::Int
        | Type::UInt
        | Type::Float
        | Type::Duration
        | Type::Str
        | Type::Bytes
        | Type::Path
        | Type::Regex
        | Type::Tag(_) => true,
        Type::List(item) | Type::Optional(item) => constant_type_allowed(item),
        Type::Validated(validated) => constant_type_allowed(validated.base()),
        Type::Map(key, value) => key.is_map_key() && constant_type_allowed(value),
        Type::Set(element) => element.is_map_key(),
        Type::Record(fields) => fields.values().all(constant_type_allowed),
        _ => false,
    }
}

fn fold_constant_binary(
    op: crate::syntax::node::BinaryOp,
    left: LiteralConstant,
    right: LiteralConstant,
) -> Option<LiteralConstant> {
    use crate::syntax::node::BinaryOp as B;
    use LiteralConstant as C;
    if matches!(op, B::Add | B::Sub | B::Mul | B::Div)
        && (matches!(left, C::Duration(_)) || matches!(right, C::Duration(_)))
    {
        use crate::duration::{DurationOperand as D, DurationResult, checked_duration_binary};
        let operand = |value: C| match value {
            C::Duration(ms) => Some(D::Millis(ms)),
            C::Int(count) => Some(D::Count(count)),
            _ => None,
        };
        return match checked_duration_binary(op, operand(left)?, operand(right)?).ok()? {
            DurationResult::Millis(ms) => Some(C::Duration(ms)),
            DurationResult::Count(count) => Some(C::Int(count)),
        };
    }
    Some(match (op, left, right) {
        (B::Lt, C::Duration(a), C::Duration(b)) => C::Bool(a < b),
        (B::Le, C::Duration(a), C::Duration(b)) => C::Bool(a <= b),
        (B::Gt, C::Duration(a), C::Duration(b)) => C::Bool(a > b),
        (B::Ge, C::Duration(a), C::Duration(b)) => C::Bool(a >= b),
        (B::Add | B::Sub | B::Mul | B::Div | B::Rem, C::Int(a), C::Int(b)) => {
            C::Int(crate::arith::checked_int_binary(op, a, b)?.ok()?)
        }
        (B::Lt, C::Int(a), C::Int(b)) => C::Bool(a < b),
        (B::Le, C::Int(a), C::Int(b)) => C::Bool(a <= b),
        (B::Gt, C::Int(a), C::Int(b)) => C::Bool(a > b),
        (B::Ge, C::Int(a), C::Int(b)) => C::Bool(a >= b),
        (B::And, C::Bool(a), C::Bool(b)) => C::Bool(a && b),
        (B::Or, C::Bool(a), C::Bool(b)) => C::Bool(a || b),
        (B::Add, C::Str(a), C::Str(b)) => C::Str(Arc::from(format!("{a}{b}"))),
        (B::Lt, C::Str(a), C::Str(b)) => C::Bool(a < b),
        (B::Le, C::Str(a), C::Str(b)) => C::Bool(a <= b),
        (B::Gt, C::Str(a), C::Str(b)) => C::Bool(a > b),
        (B::Ge, C::Str(a), C::Str(b)) => C::Bool(a >= b),
        (B::In, C::Str(a), C::Str(b)) => C::Bool(b.contains(a.as_ref())),
        (B::NotIn, C::Str(a), C::Str(b)) => C::Bool(!b.contains(a.as_ref())),
        (B::Eq, C::Float(a), C::Float(b)) => C::Bool(f64::from_bits(a) == f64::from_bits(b)),
        (B::Ne, C::Float(a), C::Float(b)) => C::Bool(f64::from_bits(a) != f64::from_bits(b)),
        (B::Eq, a, b) if b.value_type().matches_expected(&a.value_type()) => {
            C::Bool(constant_values_equal(&a, &b))
        }
        (B::Ne, a, b) if b.value_type().matches_expected(&a.value_type()) => {
            C::Bool(!constant_values_equal(&a, &b))
        }
        (op, C::Float(a), C::Float(b)) => {
            let (a, b) = (f64::from_bits(a), f64::from_bits(b));
            match op {
                B::Add => C::Float((a + b).to_bits()),
                B::Sub => C::Float((a - b).to_bits()),
                B::Mul => C::Float((a * b).to_bits()),
                B::Div => C::Float((a / b).to_bits()),
                B::Lt => C::Bool(a < b),
                B::Le => C::Bool(a <= b),
                B::Gt => C::Bool(a > b),
                B::Ge => C::Bool(a >= b),
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn constant_item_type<'a>(mut values: impl Iterator<Item = &'a LiteralConstant>) -> Type {
    let Some(first) = values.next() else {
        return Type::Unknown;
    };
    let ty = first.value_type();
    if values.all(|value| value.value_type() == ty) {
        ty
    } else {
        Type::Unknown
    }
}

fn constant_map_key_type<'a>(mut keys: impl Iterator<Item = &'a MapKey>) -> Type {
    let Some(first) = keys.next() else {
        return Type::Str;
    };
    let ty = constant_key_type(first);
    if keys.all(|key| constant_key_type(key) == ty) {
        ty
    } else {
        Type::Unknown
    }
}

fn constant_key_type(key: &MapKey) -> Type {
    match key {
        MapKey::Str(_) => Type::Str,
        MapKey::Int(_) => Type::Int,
        MapKey::Bool(_) => Type::Bool,
        MapKey::Bytes(_) => Type::Bytes,
        MapKey::Path(_) => Type::Path,
        MapKey::Duration(_) => Type::Duration,
    }
}

fn constant_key_matches_type(key: &MapKey, ty: &Type) -> bool {
    if let (MapKey::Int(value), Type::UInt) = (key, ty) {
        *value >= 0
    } else {
        constant_key_type(key) == *ty
    }
}

fn constant_key_size(key: &MapKey) -> usize {
    match key {
        MapKey::Str(value) => value.len(),
        MapKey::Bytes(value) | MapKey::Path(value) => value.len(),
        MapKey::Int(_) | MapKey::Duration(_) => 8,
        MapKey::Bool(_) => 1,
    }
}

fn constant_matches_type(value: &LiteralConstant, ty: &Type) -> bool {
    match (value, ty) {
        (LiteralConstant::List(values), Type::List(item)) => values
            .iter()
            .all(|value| constant_matches_type(value, item)),
        (LiteralConstant::Map(values), Type::Map(key, item)) => {
            values.iter().all(|(actual_key, value)| {
                constant_key_matches_type(actual_key, key) && constant_matches_type(value, item)
            })
        }
        (LiteralConstant::EmptyMap, Type::Map(_, _)) => true,
        (LiteralConstant::Set(values), Type::Set(element)) => values
            .iter()
            .all(|value| constant_key_matches_type(value, element)),
        (LiteralConstant::Int(value), Type::UInt) => *value >= 0,
        (LiteralConstant::Record(values), Type::Record(fields)) => {
            fields.len() == values.len()
                && fields.iter().all(|(name, ty)| {
                    values
                        .get(name)
                        .is_some_and(|value| constant_matches_type(value, ty))
                })
        }
        (LiteralConstant::Null, Type::Optional(_)) => true,
        (value, Type::Optional(inner)) => constant_matches_type(value, inner),
        (value, Type::Validated(validated)) => {
            constant_matches_type(value, validated.base())
                && constant_passes_validation(validated.validation(), value)
        }
        (value, ty) => &value.value_type() == ty,
    }
}

/// The type an alias declaration names: the aliased type, between the bounds
/// the declaration writes after it when it writes any. This is the one place
/// a bounded integer type is made from a declaration.
pub(crate) fn bounded_alias_type(
    arena: &AstArena,
    definition: &crate::syntax::arena::ArenaTypeDef,
    base: Type,
) -> Result<Type, SchemaTypeError> {
    let Some(bounds) = definition.bounds else {
        return Ok(base);
    };
    // The aliased type has its own diagnostic.
    if base.is_recovery() {
        return Ok(base);
    }
    let name = definition.name;
    let failure = |reason: String| SchemaTypeError::new(DiagnosticCode::CheckSchema, reason);
    if !definition.type_parameters.is_empty() {
        return Err(failure(format!(
            "`type {name}` has a range, so it takes no type parameters"
        )));
    }
    let (Some(low), Some(high)) = (
        arena.int_bound_value(bounds.low),
        arena.int_bound_value(bounds.high),
    ) else {
        return Err(failure(format!(
            "a bound of `type {name}` is outside the 64-bit signed range"
        )));
    };
    let range = arena
        .int_bounds_values(bounds)
        .and_then(|(low, high)| crate::sema::validated::IntRange::new(low, high))
        .ok_or_else(|| {
            failure(format!(
                "the range of `type {name}` holds no value: {low}{}{high} is empty",
                if bounds.inclusive { "..=" } else { ".." }
            ))
        })?;
    Type::bounded(range, base).map_err(|reason| failure(format!("`type {name}`: {reason}")))
}

/// A constant is a known value, so whether it passes a validation is decided
/// from the value itself, as a literal's is.
fn constant_passes_validation(
    validation: crate::sema::validated::Validation,
    value: &LiteralConstant,
) -> bool {
    match validation {
        crate::sema::validated::Validation::NonEmpty => {
            matches!(value, LiteralConstant::List(values) if !values.is_empty())
        }
        crate::sema::validated::Validation::RelPath => {
            matches!(value, LiteralConstant::Path(text) if crate::sema::validated::is_rel_path(text.as_bytes()))
        }
        crate::sema::validated::Validation::Nominal(name) => {
            let LiteralConstant::Record(record) = value else { return false };
            match record.constructor_origin() {
                ConstantRecordOrigin::Structural => false,
                ConstantRecordOrigin::Pending { nominal } => nominal == Some(name),
                ConstantRecordOrigin::Checked(constructor) => constructor.ty.nominal_name() == Some(name),
            }
        }
        crate::sema::validated::Validation::Range(range) => {
            matches!(value, LiteralConstant::Int(value) if range.contains(*value))
        }
    }
}

fn constant_size_within_limit(value: &LiteralConstant) -> bool {
    let mut pending = vec![value];
    let mut units = 0usize;
    while let Some(value) = pending.pop() {
        units = units.saturating_add(1);
        match value {
            LiteralConstant::Str(text) | LiteralConstant::Path(text) => {
                units = units.saturating_add(text.len())
            }
            LiteralConstant::Bytes(bytes) => units = units.saturating_add(bytes.len()),
            LiteralConstant::Regex(regex) => units = units.saturating_add(regex.pattern.len()),
            LiteralConstant::List(values) | LiteralConstant::Tag { fields: values, .. } => {
                pending.extend(values.iter())
            }
            LiteralConstant::Record(values) => pending.extend(values.values()),
            LiteralConstant::Map(values) => {
                units = units.saturating_add(values.keys().map(constant_key_size).sum::<usize>());
                pending.extend(values.values());
            }
            LiteralConstant::Set(values) => {
                units = units
                    .saturating_add(values.len())
                    .saturating_add(values.iter().map(constant_key_size).sum::<usize>());
            }
            _ => {}
        }
        if units > 1_048_576 {
            return false;
        }
    }
    true
}

fn constant_values_equal(left: &LiteralConstant, right: &LiteralConstant) -> bool {
    use LiteralConstant as C;
    match (left, right) {
        (C::Float(a), C::Float(b)) => f64::from_bits(*a) == f64::from_bits(*b),
        (C::Regex(a), C::Regex(b)) => a.pattern == b.pattern,
        (C::List(a), C::List(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(a, b)| constant_values_equal(a, b))
        }
        (C::Record(a), C::Record(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.get(key)
                        .is_some_and(|other| constant_values_equal(value, other))
                })
        }
        (C::Map(a), C::Map(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.get(key)
                        .is_some_and(|other| constant_values_equal(value, other))
                })
        }
        (
            C::Tag {
                family: a,
                variant: av,
                fields: af,
            },
            C::Tag {
                family: b,
                variant: bv,
                fields: bf,
            },
        ) => {
            a == b
                && av == bv
                && af.len() == bf.len()
                && af
                    .iter()
                    .zip(bf.iter())
                    .all(|(a, b)| constant_values_equal(a, b))
        }
        (a, b) => a == b,
    }
}

/// A coarse partition of runtime values: no value of one class fits a type
/// whose classes exclude it. Classes merge kinds that one literal can fill,
/// such as a string literal where a `Path` is expected or `{}` where a `Map`
/// is expected, and every list type shares `[]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ValueClass {
    Null,
    Unit,
    Bool,
    Integer,
    Float,
    Duration,
    Text,
    Bytes,
    Digest,
    FsTree,
    Regex,
    List,
    Fields,
    Stream,
    Set,
    Result,
    Status,
    Error,
    Callable,
    Command,
    ProcessHandle,
    NetJob,
    FsRoot,
    FsFile,
    SharedMap,
    EnvPathList,
    Module,
    Tag(Name),
    FsLock,
    TcpListener,
    TcpConnection,
    UdpSocket,
    HttpStream,
    Http2Connection,
    SshSession,
    SqliteDb,
}

/// `None` means any value may fit: `Any`, rigid type parameters, and types
/// the checker has not resolved.
fn value_classes(ty: &Type) -> Option<Vec<ValueClass>> {
    Some(vec![match ty {
        Type::Optional(inner) => {
            let mut classes = value_classes(inner)?;
            classes.push(ValueClass::Null);
            return Some(classes);
        }
        Type::Union(members) => {
            let mut classes = Vec::new();
            for member in members {
                classes.extend(value_classes(member)?);
            }
            return Some(classes);
        }
        Type::Validated(validated) => return value_classes(validated.base()),
        Type::Tag(name) if name.as_str().starts_with("type parameter ") => return None,
        Type::BuiltinParameter(_)
        | Type::Inference(_)
        | Type::Any
        | Type::Unknown
        | Type::Invalid => return None,
        Type::Null => ValueClass::Null,
        Type::Unit => ValueClass::Unit,
        Type::Bool => ValueClass::Bool,
        Type::Int | Type::UInt => ValueClass::Integer,
        Type::Float => ValueClass::Float,
        Type::Duration => ValueClass::Duration,
        Type::Str | Type::Path => ValueClass::Text,
        Type::Bytes => ValueClass::Bytes,
        Type::Digest => ValueClass::Digest,
        Type::FsTree => ValueClass::FsTree,
        Type::Regex => ValueClass::Regex,
        Type::List(_) => ValueClass::List,
        Type::Map(_, _) | Type::Record(_) | Type::ErasedRecord => ValueClass::Fields,
        Type::Stream(_) => ValueClass::Stream,
        Type::Set(_) => ValueClass::Set,
        Type::Result(_, _) => ValueClass::Result,
        Type::Status => ValueClass::Status,
        Type::Error
        | Type::ErrorFamily(_)
        | Type::ErrorVariant { .. }
        | Type::ErrorFacet(_)
        | Type::ProcessError => ValueClass::Error,
        Type::Function(_) | Type::Callable(_) | Type::SchemeCallable(_) => ValueClass::Callable,
        Type::Command => ValueClass::Command,
        Type::ProcessHandle => ValueClass::ProcessHandle,
        Type::NetJob => ValueClass::NetJob,
        Type::FsRoot => ValueClass::FsRoot,
        Type::FsFile => ValueClass::FsFile,
        Type::SharedMap => ValueClass::SharedMap,
        Type::FsLock => ValueClass::FsLock,
        Type::TcpListener => ValueClass::TcpListener,
        Type::TcpConnection => ValueClass::TcpConnection,
        Type::UdpSocket => ValueClass::UdpSocket,
        Type::HttpStream => ValueClass::HttpStream,
        Type::Http2Connection => ValueClass::Http2Connection,
        Type::SshSession => ValueClass::SshSession,
        Type::SqliteDb => ValueClass::SqliteDb,
        Type::EnvPathList => ValueClass::EnvPathList,
        Type::Module(_) | Type::DynamicModule => ValueClass::Module,
        Type::Tag(name) => ValueClass::Tag(*name),
    }])
}

/// Whether some value (a literal included) fits both types, so exchanging
/// two arguments between fields of these types could still check.
pub fn types_may_share_a_value(left: &Type, right: &Type) -> bool {
    match (value_classes(left), value_classes(right)) {
        (Some(left), Some(right)) => left.iter().any(|class| right.contains(class)),
        _ => true,
    }
}
