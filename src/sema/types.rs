use crate::symbol::{Name, Symbol};
use crate::syntax::arena::{ArenaTypeExprTag, AstArena, TypeExprId};
use crate::syntax::node::Effect;
use std::collections::BTreeMap;
use std::fmt;
use xsh_registry::types::BuiltinTypeName;

#[path = "types/composite.rs"]
mod composite;
#[path = "types/resource.rs"]
mod resource;
#[cfg(test)]
#[path = "types/typing_corpus.rs"]
pub(crate) mod typing_corpus;
pub use composite::{Composite, RecordFields, SharedCallable, SharedModule};
pub use xsh_registry::types::BuiltinTypeParameter;
pub use super::effects::CallableEffects;
pub use super::scheme_callable::SchemeCallableId;

fn btree_map<K: Ord, V>(entries: Vec<(K, V)>) -> BTreeMap<K, V> {
    let mut map = BTreeMap::new();
    map.extend(entries);
    map
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
pub enum CallableKind {
    Pure,
    Proc,
    Stream,
}

impl CallableKind {
    pub(crate) fn value_type_name(self) -> &'static str {
        match self { Self::Pure => "Pure", Self::Proc => "Proc", Self::Stream => "StreamProducer" }
    }

    pub(crate) fn from_encoded(value: u32) -> Option<Self> {
        match value { 0 => Some(Self::Pure), 1 => Some(Self::Proc), 2 => Some(Self::Stream), _ => None }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CalleeErrorFlow {
    None,
    Immediate,
    Latent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum ConditionRole {
    Control,
    Boolean,
}

impl ConditionRole {
    pub(crate) fn accepts(self, ty: &Type) -> bool {
        matches!((self, ty), (_, Type::Bool) | (Self::Control, Type::Status))
    }
}

pub(crate) enum MembershipCheck<'a> {
    Expected(&'a Type),
    Compared(&'a Type),
    DynamicOperand,
    DynamicContainer,
    DynamicOperandAndContainer,
    PathPartMismatch,
    EnvironmentPathMismatch,
    Recovery,
    UnsupportedContainer,
}

impl MembershipCheck<'_> {
    pub(crate) fn accepts_producer(&self, actual: &Type) -> bool {
        match self {
            Self::Expected(required) => actual.matches_expected(required)
                && (**required != Type::UInt || actual.unvalidated() == &Type::UInt),
            Self::Compared(required) => actual.matches_expected(required),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Type {
    BuiltinParameter(BuiltinTypeParameter),
    Inference(super::constraints::TypeVariableId),
    Any,
    Unknown,
    Invalid,
    Null,
    Bool,
    Int,
    /// Nonnegative Int constraint; runtime values retain the Int representation.
    UInt,
    Float,
    Duration,
    Str,
    Bytes,
    Digest,
    FsTree,
    Regex,
    Path,
    List(Box<Type>),
    /// Ordered scalar key type followed by homogeneous value type.
    Map(Box<Type>, Box<Type>),
    Stream(Box<Type>),
    /// Distinct elements of one map-key type, held in key order.
    Set(Box<Type>),
    /// A record value whose fields were deliberately erased.
    ErasedRecord,
    Record(RecordFields),
    Module(SharedModule),
    DynamicModule,
    Result(Box<Type>, Box<Type>),
    Status,
    EnvPathList,
    Error,
    ErrorFamily(Name),
    ErrorVariant {
        family: Name,
        variant: Name,
    },
    ErrorFacet(Name),
    ProcessError,
    Function(CallableKind),
    Command,
    ProcessHandle,
    NetJob,
    FsRoot,
    FsLock,
    FsFile,
    SharedMap,
    SshSession,
    SqliteDb,
    TcpListener,
    TcpConnection,
    UdpSocket,
    HttpStream,
    Http2Connection,
    Unit,
    Tag(Name),
    Optional(Box<Type>),
    /// A closed set of member types, in the order written. A value fits when
    /// it fits a member. The members are never simplified, so a resolved
    /// union has at least two members, none of which fits another, and none
    /// of which is `Any`, `Null`, optional, a stream, or itself a union
    /// (`union_member_error`).
    Union(Vec<Type>),
    /// A callable value whose signature and effect bound the checker knows:
    /// `proc(root: Path) [fs] -> Result[Unit]` or `pure(n: Int) -> Int`. At
    /// run time it is the same handle as `Proc` or `Pure`; the signature is a
    /// checked fact about every value that reaches the type, never a runtime
    /// test, so no dynamic value converts to it.
    Callable(SharedCallable),
    SchemeCallable(SchemeCallableId),
    /// A base type narrowed by a validation, such as `NonEmpty[T]` over
    /// `List[T]`. At run time it is a value of the base; the validation is a
    /// checked fact about every value that reaches the type. It fits its base
    /// and never the reverse.
    Validated(Box<super::validated::ValidatedType>),
}

pub(crate) fn merge_list_literal_item_ty(current: &Type, next: &Type) -> Option<Type> {
    let refined_current = refine_list_literal_unknowns(current, next, 0)?;
    let refined_next = refine_list_literal_unknowns(next, current, 0)?;
    if refined_next.matches_expected(refined_current.as_ref()) {
        return Some(refined_current.into_owned());
    }
    if refined_current.matches_expected(refined_next.as_ref()) {
        return Some(refined_next.into_owned());
    }
    if matches!(
        (refined_current.as_ref(), refined_next.as_ref()),
        (Type::Str, Type::Path) | (Type::Path, Type::Str)
    ) {
        return Some(Type::Any);
    }
    None
}

fn refine_list_literal_unknowns<'a>(source: &'a Type, peer: &Type, depth: usize) -> Option<std::borrow::Cow<'a, Type>> {
    use std::borrow::Cow;
    if depth > super::constraints::MAX_TYPE_DEPTH { return None; }
    let refined = match (source, peer) {
        (Type::Unknown, peer) if !peer.is_recovery() => peer.clone(),
        (Type::List(item), Type::List(peer)) => {
            match refine_list_literal_unknowns(item, peer, depth + 1)? {
                Cow::Borrowed(_) => return Some(Cow::Borrowed(source)),
                Cow::Owned(item) => Type::List(Box::new(item)),
            }
        }
        (Type::Map(key, value), Type::Map(peer_key, peer_value)) => {
            let key = refine_list_literal_unknowns(key, peer_key, depth + 1)?;
            let value = refine_list_literal_unknowns(value, peer_value, depth + 1)?;
            if matches!((&key, &value), (Cow::Borrowed(_), Cow::Borrowed(_))) { return Some(Cow::Borrowed(source)); }
            Type::Map(Box::new(key.into_owned()), Box::new(value.into_owned()))
        }
        (Type::Record(fields), Type::Record(peer)) if fields.keys().eq(peer.keys()) => {
            let mut refined = None;
            for (name, ty) in fields.iter() {
                if let Cow::Owned(ty) = refine_list_literal_unknowns(ty, &peer[name], depth + 1)? {
                    refined.get_or_insert_with(|| fields.as_ref().clone()).insert(*name, ty);
                }
            }
            match refined {
                Some(fields) => Type::Record(Composite::new(fields)),
                None => return Some(Cow::Borrowed(source)),
            }
        }
        _ => return Some(Cow::Borrowed(source)),
    };
    Some(Cow::Owned(refined))
}

/// The contract of a callable value. `sig.effects` bounds invocation effects.
/// Declaration-derived values retain parameter labels, defaults, and rest
/// layout. Authored callable type expressions require every listed argument.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypedCallable {
    pub kind: CallableKind,
    pub sig: CallableType,
}

impl TypedCallable {
    /// Builds the contract a callable type expression writes, resolving each
    /// parameter and the return type through `resolve`. Every resolver of
    /// type expressions builds it here, so they agree on its shape.
    pub fn from_type_expr<E>(
        arena: &AstArena,
        id: TypeExprId,
        mut resolve: impl FnMut(TypeExprId) -> Result<Type, E>,
    ) -> Result<Self, E> {
        let callable = arena.callable_type_expr(id);
        let kind = if callable.pure { CallableKind::Pure } else { CallableKind::Proc };
        let effects = CallableEffects::from_clause(callable.effects.map(|effects| arena.effects(effects)));
        Ok(Self {
            kind,
            sig: CallableType {
                params: arena
                    .params(callable.params)
                    .iter()
                    .map(|param| {
                        Ok(CallableParamType {
                            name: param.name,
                            ty: if let Some(annotation) = param.annotation {
                                resolve(annotation)?
                            } else {
                                Type::Unknown
                            },
                            defaulted: false,
                            rest: false,
                        })
                    })
                    .collect::<Result<_, E>>()?,
                return_ty: Box::new(resolve(callable.return_ty)?),
                effects: CallableEffects::from_contract(effects.contract().clone().for_invocation(kind)),
            },
        })
    }

    /// Why a callable type expression is not a callable type, or `None` when
    /// it is one. A call through the type supplies every argument by position
    /// or label, so a parameter is a label and a type and nothing else.
    pub fn type_expr_error(arena: &AstArena, id: TypeExprId) -> Option<String> {
        let params = arena.params(arena.callable_type_expr(id).params);
        for (index, param) in params.iter().enumerate() {
            let name = param.name;
            if param.rest {
                return Some(format!(
                    "a callable type cannot have a rest parameter (`...{name}`)"
                ));
            }
            if param.annotation.is_none() {
                return Some(format!(
                    "parameter `{name}` of a callable type needs a type"
                ));
            }
            if param.default.is_some() {
                return Some(format!(
                    "parameter `{name}` of a callable type cannot have a default"
                ));
            }
            if params[..index].iter().any(|earlier| earlier.name == name) {
                return Some(format!("a callable type names parameter `{name}` twice"));
            }
        }
        None
    }

    /// [`Self::mismatch`] for a module export held to a contract: where a
    /// parameter of `actual` admits what the contract's does
    /// ([`contract_parameter_fits`]), or its return is no wider
    /// ([`contract_return_fits`]), that position is taken as written.
    pub(crate) fn export_mismatch(&self, actual_kind: CallableKind, actual: &CallableType) -> Option<String> {
        let mut widened = self.clone();
        for (expected, found) in widened.sig.params.iter_mut().zip(&actual.params) {
            if contract_parameter_fits(&found.ty, &expected.ty) { expected.ty = found.ty.clone(); }
        }
        if contract_return_fits(&actual.return_ty, &widened.sig.return_ty) { widened.sig.return_ty = actual.return_ty.clone(); }
        widened.mismatch(actual_kind, actual, true)
    }

    /// Why a callable with signature `actual` (`actual_pure` for a pure
    /// function) cannot be used where `self` is expected, or `None` when it
    /// can. The rule is deliberately narrow: the same kind, the same
    /// parameter labels and types in order, the same rest layout, and the
    /// same return type. A required default must exist. The callable may need
    /// fewer effects than the bound allows.
    /// `check_effects` is false while effect summaries are still being
    /// solved, when an inferred callable's effects and types may not be
    /// known yet. Otherwise a type the checker has not resolved does not fit:
    /// an unknown type is not evidence of a matching one. A type that is
    /// invalid was already reported and is not reported again.
    pub fn mismatch(
        &self,
        actual_kind: CallableKind,
        actual: &CallableType,
        check_effects: bool,
    ) -> Option<String> {
        let kind = |kind| match kind { CallableKind::Pure => "pure function", CallableKind::Proc => "proc", CallableKind::Stream => "stream producer" };
        if self.kind != actual_kind {
            return Some(format!(
                "expected a {}, found a {}",
                kind(self.kind),
                kind(actual_kind)
            ));
        }
        if actual.params.len() != self.sig.params.len() {
            return Some(format!(
                "expected {} parameters, found {}",
                self.sig.params.len(),
                actual.params.len()
            ));
        }
        for (index, (found, expected)) in actual.params.iter().zip(&self.sig.params).enumerate() {
            let position = index + 1;
            if found.rest && !expected.rest {
                return Some(format!(
                    "parameter {position} `{}` is a rest parameter",
                    found.name
                ));
            }
            if expected.rest && !found.rest {
                return Some(format!("parameter {position} `{}` is not a rest parameter", found.name));
            }
            if expected.defaulted && !found.defaulted {
                return Some(format!("parameter {position} `{}` has no default", found.name));
            }
            if found.name != expected.name {
                return Some(format!(
                    "parameter {position} is named `{}`, expected `{}`",
                    found.name, expected.name
                ));
            }
            if found.ty == Type::Invalid || expected.ty == Type::Invalid {
                continue;
            }
            if found.ty.is_recovery() || expected.ty.is_recovery() {
                if !check_effects {
                    continue;
                }
                return Some(format!(
                    "the type of parameter `{}` is not known; annotate it",
                    found.name
                ));
            }
            if found.ty != expected.ty {
                return Some(format!(
                    "parameter `{}` has type {}, expected {}",
                    found.name, found.ty, expected.ty
                ));
            }
        }
        let unresolved = actual.return_ty.is_recovery() || self.sig.return_ty.is_recovery();
        let invalid = *actual.return_ty == Type::Invalid || *self.sig.return_ty == Type::Invalid;
        if unresolved && !invalid && check_effects {
            return Some("its return type is not known; annotate it".to_string());
        }
        if !unresolved && !callable_return_fits(&actual.return_ty, &self.sig.return_ty) {
            return Some(format!(
                "it returns {}, expected {}",
                actual.return_ty, self.sig.return_ty
            ));
        }
        if !check_effects || self.kind == CallableKind::Pure {
            return None;
        }
        let Ok(bound) = self.sig.effects.concrete() else {
            return Some("its required effect contract is unresolved".to_string());
        };
        let bound = bound?;
        let Ok(required) = actual.effects.concrete() else {
            return Some("its actual effect contract is unresolved".to_string());
        };
        let Some(required) = required else {
            return Some(format!(
                "its effects are unknown or unrestricted, so it cannot be held to `[{}]`",
                effect_list(&bound)
            ));
        };
        required
            .iter()
            .find(|effect| !crate::sema::check::Checker::effects_covers(&bound, effect))
            .map(|effect| {
                format!(
                    "it requires the `{}` effect, which `[{}]` does not allow",
                    effect.as_str(),
                    effect_list(&bound)
                )
            })
    }
}

pub(crate) fn tail_type_matches_expected(expected: &Type, actual: &Type) -> bool {
    actual.matches_expected(expected)
        || (!actual.is_result()
            && matches!(expected, Type::Result(ok, _) if actual.matches_expected(ok)))
}

/// Whether a callable returning `actual` may stand where one returning
/// `expected` is called. A caller reads the result as `expected` with no
/// conversion, so the value must already be stored as one: the same type, or
/// a validated type where its base is expected. The error of a `Result` may
/// also be narrower, a family or variant where any error of the expected
/// type may come back, because an error value is read through its own
/// identity. Nothing else varies: a domain change such as `Int` to `UInt` or
/// a wider record needs a checked boundary that a call through the type does
/// not run. An unresolved type inside either is not evidence of a fit.
pub(crate) fn callable_return_fits(actual: &Type, expected: &Type) -> bool {
    if actual == expected {
        return true;
    }
    if actual.contains_recovery() || expected.contains_recovery() {
        return false;
    }
    match (actual, expected) {
        (Type::Result(actual_ok, actual_err), Type::Result(expected_ok, expected_err)) => {
            actual_ok.matches_stored(expected_ok) && actual_err.matches_expected(expected_err)
        }
        _ => actual.matches_stored(expected),
    }
}

/// Whether an export returning `actual` satisfies a module contract entry
/// returning `expected`. The caller reads the result at the contract's type
/// and nothing between the export and the caller converts it, so this is
/// `matches_expected` except that `Int` never stands where `UInt` is
/// expected, at any depth: a `UInt` is never negative. A record with more
/// fields than the contract's, a validated type for its base, and a
/// narrower error still fit.
pub(crate) fn contract_return_fits(actual: &Type, expected: &Type) -> bool {
    if actual == expected {
        return true;
    }
    match (actual, expected) {
        (Type::Int, Type::UInt) => false,
        (Type::Validated(actual), Type::Validated(expected)) => {
            actual.validation().implies(expected.validation())
                && contract_return_fits(actual.base(), expected.base())
        }
        (Type::Union(members), Type::Union(_)) => members
            .iter()
            .all(|member| contract_return_fits(member, expected)),
        (actual, Type::Union(members)) => members
            .iter()
            .any(|member| contract_return_fits(actual, member)),
        (Type::Result(actual_ok, actual_err), Type::Result(expected_ok, expected_err)) => {
            contract_return_fits(actual_ok, expected_ok)
                && contract_return_fits(actual_err, expected_err)
        }
        (Type::Record(actual_fields), Type::Record(expected_fields)) => {
            expected_fields.iter().all(|(name, expected)| {
                actual_fields
                    .get(name)
                    .is_some_and(|actual| contract_return_fits(actual, expected))
            })
        }
        (Type::Null | Type::Optional(_), Type::Optional(_)) => actual.matches_expected(expected),
        (actual, Type::Optional(expected)) => contract_return_fits(actual, expected),
        (Type::Validated(actual), expected) => contract_return_fits(actual.base(), expected),
        _ => actual.matches_expected(expected),
    }
}

fn effect_list(effects: &[Effect]) -> String {
    effects
        .iter()
        .map(Effect::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The first member, in the order written, that `accepts` the value at hand.
/// Every place that asks which member of a union a value is — the checker for
/// a static type, the runtime for a dynamic value, schema decoding for a
/// value it may convert — asks through this one function, so they agree when
/// more than one member could accept.
pub fn first_accepting_union_member<'a, M>(
    members: &'a [M],
    mut accepts: impl FnMut(&'a M) -> bool,
) -> Option<&'a M> {
    members.iter().find(|member| accepts(member))
}

/// Why `members` do not form a union type, or `None` when they do. A union is
/// kept exactly as written: nothing is flattened, deduplicated, or absorbed,
/// so each shape a simplifier would rewrite is rejected here instead.
pub fn union_member_error(members: &[Type]) -> Option<String> {
    if members.len() < 2 {
        return Some("a union lists at least two member types".to_string());
    }
    for member in members {
        let reason = match member {
            Type::Any => "`Any` already accepts every value; use `Any` alone",
            Type::Null | Type::Optional(_) => {
                "a member cannot be `Null` or optional; write `Union[...]?` around the non-null members"
            }
            Type::Union(_) => "a member cannot be another union; list its members here",
            Type::Stream(_) => {
                "a member cannot be a stream: a type test cannot inspect the items of a stream"
            }
            Type::Callable(_) | Type::SchemeCallable(_) => {
                "a member cannot be a callable type: a type test cannot inspect a callable's signature"
            }
            _ => continue,
        };
        return Some(reason.to_string());
    }
    for (index, left) in members.iter().enumerate() {
        if left.is_recovery() {
            continue;
        }
        for right in &members[index + 1..] {
            if right.is_recovery() {
                continue;
            }
            if left == right {
                return Some(format!("`{left}` is listed twice"));
            }
            if left.matches_expected(right) {
                return Some(format!(
                    "every `{left}` already fits the member `{right}`; list one of them"
                ));
            }
            if right.matches_expected(left) {
                return Some(format!(
                    "every `{right}` already fits the member `{left}`; list one of them"
                ));
            }
            // A nominal identity is not in the value, so the runtime tells
            // a nominal member from another only by the record's fields.
            for (nominal, other) in [(left, right), (right, left)] {
                if nominal.nominal_name().is_some()
                    && other.unvalidated().matches_expected(nominal.unvalidated())
                {
                    return Some(format!(
                        "a `{other}` has the fields of the nominal type `{nominal}`, and nothing at run time tells them apart; list one of them"
                    ));
                }
            }
        }
    }
    None
}

/// The exports a module type promises. An open type is a lower bound: the
/// module has at least these exports. An exact type is the whole surface: the
/// module exports nothing else. A statically imported module's own type is
/// exact, because the checker has seen every export; an `exact module`
/// contract is exact by declaration.
#[derive(Clone, Debug)]
pub struct ModuleType {
    pub exports: BTreeMap<Name, ModuleExportType>,
    pub exact: bool,
    pub origin: ModuleOrigin,
}

/// Where the checker got a module type, so a statically imported module can
/// be held to a contract's schema declarations, which the exports' ground
/// types do not carry. Two module types with the same exports are the same
/// type whatever their origin; a program image keeps no origin.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ModuleOrigin {
    #[default]
    Unknown,
    /// The module contract declared by this type definition.
    Contract(crate::syntax::arena::TypeDefId),
    /// The statically imported user module with this key.
    Static(Name),
    /// Every statically imported module that can reach this joined type.
    JoinedStatic(std::sync::Arc<[Name]>),
}

impl ModuleOrigin {
    pub(crate) fn static_keys(&self) -> &[Name] {
        match self {
            Self::Static(key) => std::slice::from_ref(key),
            Self::JoinedStatic(keys) => keys,
            _ => &[],
        }
    }
}

impl PartialEq for ModuleType {
    fn eq(&self, other: &Self) -> bool {
        self.exact == other.exact && self.exports == other.exports
    }
}

impl Eq for ModuleType {}

impl ModuleType {
    pub fn open(exports: BTreeMap<Name, ModuleExportType>) -> Self {
        Self {
            exports,
            exact: false,
            origin: ModuleOrigin::Unknown,
        }
    }

    pub fn exact(exports: BTreeMap<Name, ModuleExportType>) -> Self {
        Self {
            exports,
            exact: true,
            origin: ModuleOrigin::Unknown,
        }
    }

    pub fn with_origin(mut self, origin: ModuleOrigin) -> Self {
        self.origin = origin;
        self
    }

    /// Whether the checker holds this statically imported module to the
    /// module contract `expected` once the program is checked, instantiating
    /// each generalized export at the contract's entry.
    fn instantiated_at(&self, expected: &ModuleType) -> bool {
        !self.origin.static_keys().is_empty() && matches!(expected.origin, ModuleOrigin::Contract(_))
    }
}

impl ModuleType {
    /// Why a module of type `actual` does not satisfy `self`, one line per
    /// export, for a diagnostic. Empty when it does.
    pub fn unmet_by(&self, actual: &ModuleType) -> Vec<String> {
        let mut reasons = Vec::new();
        for (name, expected) in self.iter() {
            match actual.get(name) {
                None if expected.optional() => {}
                None => reasons.push(format!("missing export `{name}`")),
                Some(found) => {
                    if let Some(mismatch) = module_export_mismatch(found, expected, actual.instantiated_at(self)) {
                        reasons.push(format!("mismatched export `{name}`: {}", mismatch.reason()));
                    }
                }
            }
        }
        if self.exact {
            if actual.exact {
                reasons.extend(
                    actual
                        .keys()
                        .filter(|name| !self.contains_key(name))
                        .map(|name| {
                            format!(
                                "unexpected export `{name}`: the exact contract does not list it"
                            )
                        }),
                );
            } else {
                reasons.push(
                    "the value's type does not say what else the module exports; an exact contract needs `.require(Contract)`"
                        .to_string(),
                );
            }
        }
        reasons
    }
}

// Reading a module type is reading its exports; exactness matters only where
// two module types are compared or a module value is checked.
impl std::ops::Deref for ModuleType {
    type Target = BTreeMap<Name, ModuleExportType>;

    fn deref(&self) -> &Self::Target {
        &self.exports
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModuleExportType {
    Value { ty: Type, optional: bool },
    Callable { kind: CallableKind, sig: CallableType, optional: bool },
    /// A quantified callable whose scheme is authenticated against its child
    /// module. Its scheme is not part of the export type: `field_type` gives
    /// only `Type::Function(kind)`.
    GenericCallable { kind: CallableKind, optional: bool },
}

impl ModuleExportType {
    pub fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        size_of::<Self>()
            + match self {
                Self::Value { ty, .. } => ty.retained_bytes(),
                Self::Callable { sig, .. } => sig.retained_bytes(),
                Self::GenericCallable { .. } => 0,
            }
    }

    pub fn optional(&self) -> bool {
        match self {
            Self::Value { optional, .. }
            | Self::Callable { optional, .. }
            | Self::GenericCallable { optional, .. } => *optional,
        }
    }

    /// The type of the export as a module field. Every export has one, so
    /// this is always `Some`: a value's type, or `Type::Function(kind)` for a
    /// callable or a generic callable, whose signature or scheme it omits.
    pub fn field_type(&self) -> Option<Type> {
        match self {
            Self::Value { ty, .. } => Some(ty.clone()),
            Self::Callable { kind, .. } => Some(Type::Function(*kind)),
            Self::GenericCallable { kind, .. } => Some(Type::Function(*kind)),
        }
    }

    pub(crate) fn field_value_type(&self) -> Option<Type> {
        match self {
            Self::GenericCallable { .. } => None,
            _ => self.field_type(),
        }
    }

    pub(crate) fn static_callable_value_type(&self) -> Option<Type> {
        let Self::Callable { kind, sig, optional: false } = self else { return None; };
        let mut sig = sig.clone();
        sig.effects = CallableEffects::from_contract(sig.effects.contract().clone().for_invocation(*kind));
        if !sig.effects.concrete().is_ok_and(|effects| effects.is_some()) { return None; }
        let ty = Type::Callable(Composite::new(TypedCallable { kind: *kind, sig }));
        (!ty.contains_inference() && !ty.contains_recovery()).then_some(ty)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallableType {
    pub params: Vec<CallableParamType>,
    pub return_ty: Box<Type>,
    pub effects: CallableEffects,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallableParamType {
    pub name: Name,
    pub ty: Type,
    pub defaulted: bool,
    pub rest: bool,
}

impl CallableType {
    pub fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        let mut total = size_of::<Self>()
            + self.params.capacity() * size_of::<CallableParamType>()
            + size_of::<Type>()
            + self.return_ty.retained_bytes();
        total = total.saturating_add(self.effects.retained_bytes().saturating_sub(size_of::<CallableEffects>()));
        for param in &self.params {
            total = total.saturating_add(param.ty.retained_bytes());
        }
        total
    }
}

impl Type {
    pub(crate) fn can_be_ordering_operand(&self) -> bool {
        matches!(self.unvalidated(), Self::Int | Self::UInt | Self::Float | Self::Duration | Self::Str)
    }

    pub(crate) fn equality_operand_type(&self) -> Self {
        match self {
            Self::Optional(inner) => Self::Optional(Box::new(inner.unvalidated().clone())),
            ty => ty.unvalidated().clone(),
        }
    }

    /// Whether a value of each type can equal one of the other. `Any` admits
    /// every type at any depth, since a stored `Any` keeps no evidence.
    pub(crate) fn may_equal(&self, other: &Self) -> bool {
        let (left, right) = (self.equality_operand_type(), other.equality_operand_type());
        if left.matches_expected(&right) || right.matches_expected(&left) { return true; }
        match (&left, &right) {
            (Self::Any, _) | (_, Self::Any) => true,
            (Self::List(left), Self::List(right)) | (Self::Set(left), Self::Set(right)) => left.may_equal(right),
            (Self::Map(left_key, left), Self::Map(right_key, right)) => left_key.may_equal(right_key) && left.may_equal(right),
            (Self::Record(left), Self::Record(right)) => {
                left.len() == right.len()
                    && left.iter().all(|(name, left)| right.get(name).is_some_and(|right| left.may_equal(right)))
            }
            (Self::Optional(left), Self::Optional(right)) => left.may_equal(right),
            (Self::Optional(inner), other) | (other, Self::Optional(inner)) => inner.may_equal(other),
            _ => false,
        }
    }

    pub(crate) fn set_operator_result(&self, op: crate::syntax::node::BinaryOp, right: &Self) -> Option<Self> {
        if !matches!(op, crate::syntax::node::BinaryOp::Union | crate::syntax::node::BinaryOp::Intersect) { return None; }
        let (Self::Set(left), Self::Set(right_item)) = (self.unvalidated(), right.unvalidated()) else { return None };
        if !left.is_map_key() || !right_item.is_map_key() || !right.unvalidated().matches_expected(self.unvalidated()) { return None; }
        Some(self.unvalidated().clone())
    }

    pub(crate) fn membership_needle_type<'a>(&'a self, needle: &'a Type) -> MembershipCheck<'a> {
        use MembershipCheck as M;
        match self.unvalidated() {
            Self::Map(key, _) => M::Expected(key),
            Self::Set(key) => M::Compared(key),
            Self::List(_) if needle == &Self::Any => M::Compared(&Self::Any),
            Self::List(item) => M::Compared(item.unvalidated()),
            Self::Str | Self::ErasedRecord | Self::Record(_) => M::Expected(&Self::Str),
            Self::Bytes => M::Expected(&Self::Bytes),
            Self::Path => match needle.unvalidated() {
                Self::Str | Self::Path | Self::Unknown => M::Expected(needle.unvalidated()),
                Self::Any => M::DynamicOperand,
                _ => M::PathPartMismatch,
            },
            Self::EnvPathList => match needle.unvalidated() {
                Self::Any => M::Expected(&Self::Path),
                Self::Path | Self::Unknown => M::Expected(needle.unvalidated()),
                _ => M::EnvironmentPathMismatch,
            },
            Self::Any if needle == &Self::Any => M::DynamicOperandAndContainer,
            Self::Any => M::DynamicContainer,
            Self::Unknown => M::Recovery,
            _ => M::UnsupportedContainer,
        }
    }

    pub(crate) fn can_be_env_value(&self) -> bool {
        self.can_be_argv_item()
            || matches!(self.unvalidated(), Self::List(item) if matches!(**item, Self::Path | Self::Unknown))
    }

    pub(crate) fn accepts_context_scope_input(&self, kind: crate::syntax::arena::ContextScopeKind) -> bool {
        use crate::syntax::arena::ContextScopeKind;
        match kind {
            ContextScopeKind::Within => matches!(self, Self::Duration | Self::Unknown | Self::Invalid),
            ContextScopeKind::Cwd => matches!(self.unvalidated(), Self::Path | Self::Str | Self::Unknown | Self::Invalid),
            ContextScopeKind::Env => match self {
                Self::Record(fields) => fields.values().all(Self::can_be_env_value),
                Self::Map(key, value) if **key == Self::Str => value.can_be_env_value(),
                Self::Unknown | Self::Invalid => true,
                _ => false,
            },
        }
    }

    pub(crate) fn core_command_result(command: crate::syntax::node::CoreCommand) -> Self {
        match command {
            crate::syntax::node::CoreCommand::Print | crate::syntax::node::CoreCommand::Eprint => Self::Unit,
        }
    }

    pub(crate) fn run_statement_result() -> Self {
        Self::Result(Box::new(Self::Status), Box::new(Self::ProcessError))
    }

    pub(crate) fn callee_error_flow(&self, effects: Option<&[Effect]>) -> CalleeErrorFlow {
        if !effects.is_some_and(|effects| effects.contains(&Effect::Error)) { return CalleeErrorFlow::None; }
        if matches!(self.unvalidated(), Self::Stream(_)) { CalleeErrorFlow::Latent }
        else if self.is_result() { CalleeErrorFlow::None }
        else { CalleeErrorFlow::Immediate }
    }

    pub(crate) fn assertion_error_family() -> Name {
        Name::intern("AssertionError")
    }

    pub(crate) fn captured_error_type(errors: impl IntoIterator<Item = Self>) -> Self {
        let mut inferred = None;
        for error in errors {
            inferred = Some(match inferred {
                None => error,
                Some(current) if error.matches_expected(&current) => current,
                Some(current) if current.matches_expected(&error) => error,
                Some(current) => match (&current, &error) {
                    (Self::ErrorVariant { family: left, .. } | Self::ErrorFamily(left),
                     Self::ErrorVariant { family: right, .. } | Self::ErrorFamily(right)) if left == right => Self::ErrorFamily(*left),
                    _ => Self::Error,
                },
            });
        }
        inferred.unwrap_or(Self::Error)
    }

    pub(crate) fn run_capture_output(kind: crate::syntax::node::RunKind, assert_success: bool) -> Option<Self> {
        use crate::syntax::node::RunKind;
        match kind {
            RunKind::Plain if assert_success => Some(Self::run_statement_result()),
            RunKind::Plain | RunKind::Status => Some(Self::Status),
            kind => Self::run_capture_result(kind),
        }
    }

    pub(crate) fn run_pipeline_output(head: crate::syntax::node::RunKind, propagate: bool) -> Option<Self> {
        use crate::syntax::node::RunKind;
        match head {
            RunKind::Plain | RunKind::Status if propagate => Some(Self::run_statement_result()),
            RunKind::Plain | RunKind::Status => Some(Self::Status),
            kind => Self::run_capture_result(kind),
        }
    }

    pub(crate) fn run_capture_result(kind: crate::syntax::node::RunKind) -> Option<Self> {
        use crate::syntax::node::RunKind;
        let output = match kind {
            RunKind::CaptureText => Self::Str,
            RunKind::CaptureBytes => Self::Bytes,
            RunKind::CaptureTextRecord | RunKind::CaptureBytesRecord => {
                let output = if kind == RunKind::CaptureTextRecord { Self::Str } else { Self::Bytes };
                Self::Record(Composite::new(BTreeMap::from([
                    (Name::intern("status"), Self::Status),
                    (Name::intern("stdout"), output.clone()),
                    (Name::intern("stderr"), output),
                ])))
            }
            RunKind::StreamText => Self::Stream(Box::new(Self::Str)),
            RunKind::StreamBytes => Self::Stream(Box::new(Self::Bytes)),
            RunKind::Plain | RunKind::Status => return None,
        };
        Some(Self::Result(Box::new(output), Box::new(Self::ProcessError)))
    }

    pub(crate) fn for_each_child<'a>(&'a self, mut visit: impl FnMut(&'a Type)) {
        match self {
            Self::List(inner) | Self::Stream(inner) | Self::Set(inner) | Self::Optional(inner) => visit(inner),
            Self::Map(key, value) | Self::Result(key, value) => { visit(key); visit(value); }
            Self::Record(fields) => { for field in fields.values() { visit(field); } }
            Self::Union(members) => { for member in members { visit(member); } }
            Self::Validated(validated) => visit(validated.base()),
            Self::Callable(callable) => {
                for parameter in &callable.sig.params { visit(&parameter.ty); }
                visit(&callable.sig.return_ty);
            }
            Self::Module(module) => {
                for export in module.values() {
                    match export {
                        ModuleExportType::Value { ty, .. } => visit(ty),
                        ModuleExportType::Callable { sig, .. } => {
                            for parameter in &sig.params { visit(&parameter.ty); }
                            visit(&sig.return_ty);
                        }
                        ModuleExportType::GenericCallable { .. } => {}
                    }
                }
            }
            Self::BuiltinParameter(_) | Self::Inference(_) | Self::Any | Self::Unknown | Self::Invalid
            | Self::Null | Self::Bool | Self::Int | Self::UInt | Self::Float | Self::Duration
            | Self::Str | Self::Bytes | Self::Digest | Self::FsTree | Self::Regex | Self::Path | Self::ErasedRecord
            | Self::DynamicModule | Self::Status | Self::EnvPathList | Self::Error | Self::ErrorFamily(_)
            | Self::ErrorVariant { .. } | Self::ErrorFacet(_) | Self::ProcessError | Self::Function(_) | Self::SchemeCallable(_)
            | Self::Command | Self::ProcessHandle | Self::NetJob | Self::FsRoot | Self::FsLock | Self::FsFile | Self::SshSession | Self::SqliteDb | Self::TcpListener | Self::TcpConnection | Self::UdpSocket | Self::HttpStream| Self::Http2Connection | Self::SharedMap | Self::Unit | Self::Tag(_) => {}
        }
    }

    /// Whether runtime storage must preserve a nonnegative integer constraint.
    pub(crate) fn has_unsigned_constraint(&self) -> bool {
        match self {
            Self::UInt => true,
            Self::List(item) | Self::Stream(item) | Self::Optional(item) | Self::Set(item) => {
                item.has_unsigned_constraint()
            }
            Self::Map(key, value) | Self::Result(key, value) => {
                key.has_unsigned_constraint() || value.has_unsigned_constraint()
            }
            Self::Record(fields) => fields.record_flags().unsigned_constraint,
            Self::Union(members) => members.iter().any(Self::has_unsigned_constraint),
            Self::Validated(validated) => validated.base().has_unsigned_constraint(),
            _ => false,
        }
    }

    pub(crate) fn concatenation_type(
        operands: [Option<super::validated::Validation>; 2], concatenated: Type,
    ) -> Type {
        let kept = operands.into_iter().flatten().find(|validation| validation.survives_concatenation());
        match kept.map(|validation| super::validated::ValidatedType::new(validation, concatenated.clone())) {
            Some(Ok(validated)) => Type::Validated(Box::new(validated)),
            _ => concatenated,
        }
    }

    pub fn is_map_key(&self) -> bool {
        matches!(
            self,
            Self::Str
                | Self::Int
                | Self::UInt
                | Self::Bool
                | Self::Bytes
                | Self::Path
                | Self::Duration
        )
    }

    /// Context restoration cannot outlive a producer or live host handle.
    pub(crate) fn can_escape_context_scope(&self) -> bool {
        match self {
            Self::Stream(_) | Self::ProcessHandle | Self::NetJob => false,
            Self::List(item) | Self::Optional(item) => item.can_escape_context_scope(),
            Self::Map(_, item) => item.can_escape_context_scope(),
            Self::Result(ok, error) => {
                ok.can_escape_context_scope() && error.can_escape_context_scope()
            }
            Self::Record(fields) => fields.values().all(Self::can_escape_context_scope),
            Self::Union(members) => members.iter().all(Self::can_escape_context_scope),
            Self::Validated(validated) => validated.base().can_escape_context_scope(),
            _ => true,
        }
    }

    /// Checked item facts for direct loops and comprehension clauses.
    pub(crate) fn iteration_item_type(&self) -> Option<Type> {
        match self {
            Self::List(item) | Self::Stream(item) | Self::Set(item) => Some((**item).clone()),
            Self::Str => Some(Self::Str),
            Self::Bytes => Some(Self::Int),
            Self::Map(key, item) => Some(Self::Record(
                BTreeMap::from([
                    (Name::intern("key"), (**key).clone()),
                    (Name::intern("value"), (**item).clone()),
                ])
                .into(),
            )),
            Self::Validated(validated) => validated.base().iteration_item_type(),
            Self::Result(ok, _)
                if matches!(
                    ok.unvalidated(),
                    Self::List(_)
                        | Self::Stream(_)
                        | Self::Set(_)
                        | Self::Map(_, _)
                        | Self::Str
                        | Self::Bytes
                ) =>
            {
                ok.iteration_item_type()
            }
            _ => None,
        }
    }

    /// Whether a value of this type can be a stream.
    pub(crate) fn admits_stream(&self) -> bool {
        match self.unvalidated() {
            Self::Stream(_) => true,
            Self::Union(members) => members.iter().any(Self::admits_stream),
            _ => false,
        }
    }

    /// Whether iteration over this result can propagate before yielding items.
    pub(crate) fn is_result_iteration_source(&self) -> bool {
        matches!(self.unvalidated(), Self::Result(_, _)) && self.iteration_item_type().is_some()
    }

    /// Conservative owned-heap estimate for one semantic type tree.
    pub fn retained_bytes(&self) -> usize {
        use std::mem::size_of;
        let mut total = size_of::<Self>();
        match self {
            Self::List(inner) | Self::Stream(inner) | Self::Optional(inner) | Self::Set(inner) => {
                total = total.saturating_add(size_of::<Type>() + inner.retained_bytes());
            }
            Self::Map(key, value) => {
                total = total.saturating_add(
                    2 * size_of::<Type>() + key.retained_bytes() + value.retained_bytes(),
                );
            }
            Self::Result(ok, err) => {
                total = total
                    .saturating_add(size_of::<Type>() + ok.retained_bytes())
                    .saturating_add(size_of::<Type>() + err.retained_bytes());
            }
            Self::Record(fields) => {
                total = total.saturating_add(fields.len() * size_of::<(Name, Type)>());
                for ty in fields.values() {
                    total = total.saturating_add(ty.retained_bytes());
                }
            }
            Self::Module(exports) => {
                total = total.saturating_add(exports.len() * size_of::<(Name, ModuleExportType)>());
                for export in exports.values() {
                    total = total.saturating_add(export.retained_bytes());
                }
            }
            Self::Union(members) => {
                for member in members {
                    total = total.saturating_add(member.retained_bytes());
                }
            }
            Self::Callable(callable) => {
                total = total.saturating_add(callable.sig.retained_bytes());
            }
            Self::Validated(validated) => {
                total = total.saturating_add(validated.base().retained_bytes());
            }
            _ => {}
        }
        total
    }

    pub fn from_arena(arena: &AstArena, id: TypeExprId) -> Self {
        let index = id.index();
        let tag = arena.type_expr_tags[index];
        let data = arena.type_expr_data[index];
        match tag {
            ArenaTypeExprTag::Applied => Type::Unknown,
            ArenaTypeExprTag::Named => {
                Self::from_name(&Name::from_symbol(Symbol::from_raw(data.lhs)).as_str())
            }
            ArenaTypeExprTag::Qualified => Self::Unknown,
            ArenaTypeExprTag::List => Self::List(Box::new(Self::from_arena(
                arena,
                TypeExprId::from_index(data.lhs as usize),
            ))),
            ArenaTypeExprTag::Map => Self::Map(
                Box::new(
                    TypeExprId::from_optional_raw(data.rhs)
                        .map_or(Self::Str, |key| Self::from_arena(arena, key)),
                ),
                Box::new(Self::from_arena(
                    arena,
                    TypeExprId::from_index(data.lhs as usize),
                )),
            ),
            ArenaTypeExprTag::Set => Self::Set(Box::new(Self::from_arena(
                arena,
                TypeExprId::from_index(data.lhs as usize),
            ))),
            ArenaTypeExprTag::Stream => Self::Stream(Box::new(Self::from_arena(
                arena,
                TypeExprId::from_index(data.lhs as usize),
            ))),
            ArenaTypeExprTag::Module => {
                let inner = Self::from_arena(arena, TypeExprId::from_index(data.lhs as usize));
                Self::Module(Composite::new(ModuleType::open(btree_map(vec![(
                    Name::intern("<schema>"),
                    ModuleExportType::Value {
                        ty: inner,
                        optional: false,
                    },
                )]))))
            }
            ArenaTypeExprTag::Result => Self::Result(
                Box::new(Self::from_arena(
                    arena,
                    TypeExprId::from_index(data.lhs as usize),
                )),
                Box::new(
                    TypeExprId::from_optional_raw(data.rhs)
                        .map_or(Self::Error, |err| Self::from_arena(arena, err)),
                ),
            ),
            ArenaTypeExprTag::Optional => Self::Optional(Box::new(Self::from_arena(
                arena,
                TypeExprId::from_index(data.lhs as usize),
            ))),
            ArenaTypeExprTag::Union => Self::Union(
                arena
                    .union_type_members(id)
                    .map(|member| Self::from_arena(arena, member))
                    .collect(),
            ),
            ArenaTypeExprTag::Callable => {
                let Ok(callable) = TypedCallable::from_type_expr(arena, id, |ty| {
                    Ok::<_, !>(Self::from_arena(arena, ty))
                });
                Self::Callable(Composite::new(callable))
            }
            ArenaTypeExprTag::NonEmpty => Self::non_empty(Self::from_arena(
                arena,
                TypeExprId::from_index(data.lhs as usize),
            )),
        }
    }

    pub fn from_name(name: &str) -> Self {
        BuiltinTypeName::parse(name).map_or(Self::Unknown, Self::from_builtin_name)
    }

    pub fn builtin_from_name(name: &str) -> Option<Self> {
        BuiltinTypeName::parse(name).map(Self::from_builtin_name)
    }

    pub fn from_builtin_name(name: BuiltinTypeName) -> Self {
        match name {
            BuiltinTypeName::Unknown => Self::Unknown,
            BuiltinTypeName::Any => Self::Any,
            BuiltinTypeName::Null => Self::Null,
            BuiltinTypeName::Bool => Self::Bool,
            BuiltinTypeName::Int => Self::Int,
            BuiltinTypeName::UInt => Self::UInt,
            BuiltinTypeName::Float => Self::Float,
            BuiltinTypeName::Duration => Self::Duration,
            BuiltinTypeName::Str => Self::Str,
            BuiltinTypeName::Bytes => Self::Bytes,
            BuiltinTypeName::Digest => Self::Digest,
            BuiltinTypeName::FsTree => Self::FsTree,
            BuiltinTypeName::Regex => Self::Regex,
            BuiltinTypeName::Path => Self::Path,
            BuiltinTypeName::Map => Self::Map(Box::new(Self::Str), Box::new(Self::Unknown)),
            BuiltinTypeName::Module => Self::DynamicModule,
            BuiltinTypeName::Record => Self::ErasedRecord,
            BuiltinTypeName::Status => Self::Status,
            BuiltinTypeName::EnvPathList => Self::EnvPathList,
            BuiltinTypeName::Error => Self::Error,
            BuiltinTypeName::ProcessError => Self::ProcessError,
            BuiltinTypeName::Pure => Self::Function(CallableKind::Pure),
            BuiltinTypeName::Proc => Self::Function(CallableKind::Proc),
            BuiltinTypeName::Command => Self::Command,
            BuiltinTypeName::ProcessHandle => Self::ProcessHandle,
            BuiltinTypeName::NetJob => Self::NetJob,
            BuiltinTypeName::FsRoot => Self::FsRoot,
            BuiltinTypeName::FsLock => Self::FsLock,
            BuiltinTypeName::FsFile => Self::FsFile,
            BuiltinTypeName::SharedMap => Self::SharedMap,
            BuiltinTypeName::SshSession => Self::SshSession,
            BuiltinTypeName::SqliteDb => Self::SqliteDb,
            BuiltinTypeName::TcpListener => Self::TcpListener,
            BuiltinTypeName::TcpConnection => Self::TcpConnection,
            BuiltinTypeName::UdpSocket => Self::UdpSocket,
            BuiltinTypeName::HttpStream => Self::HttpStream,
            BuiltinTypeName::Http2Connection => Self::Http2Connection,
            BuiltinTypeName::Result => Self::Result(Box::new(Self::Unknown), Box::new(Self::Error)),
            BuiltinTypeName::Unit => Self::Unit,
            BuiltinTypeName::RelPath => Self::rel_path(),
        }
    }

    pub fn builtin_type_name(&self) -> Option<BuiltinTypeName> {
        match self {
            Self::Any => Some(BuiltinTypeName::Any),
            Self::Unknown => Some(BuiltinTypeName::Unknown),
            Self::Null => Some(BuiltinTypeName::Null),
            Self::Bool => Some(BuiltinTypeName::Bool),
            Self::Int => Some(BuiltinTypeName::Int),
            Self::UInt => Some(BuiltinTypeName::UInt),
            Self::Float => Some(BuiltinTypeName::Float),
            Self::Duration => Some(BuiltinTypeName::Duration),
            Self::Str => Some(BuiltinTypeName::Str),
            Self::Bytes => Some(BuiltinTypeName::Bytes),
            Self::Digest => Some(BuiltinTypeName::Digest),
            Self::FsTree => Some(BuiltinTypeName::FsTree),
            Self::Regex => Some(BuiltinTypeName::Regex),
            Self::Path => Some(BuiltinTypeName::Path),
            Self::Map(_, _) => Some(BuiltinTypeName::Map),
            Self::Module(_) | Self::DynamicModule => Some(BuiltinTypeName::Module),
            Self::ErasedRecord | Self::Record(_) => Some(BuiltinTypeName::Record),
            Self::Status => Some(BuiltinTypeName::Status),
            Self::EnvPathList => Some(BuiltinTypeName::EnvPathList),
            Self::Error => Some(BuiltinTypeName::Error),
            Self::ProcessError => Some(BuiltinTypeName::ProcessError),
            Self::Function(CallableKind::Pure) => Some(BuiltinTypeName::Pure),
            Self::Function(CallableKind::Proc) => Some(BuiltinTypeName::Proc),
            Self::Function(CallableKind::Stream) => None,
            Self::Command => Some(BuiltinTypeName::Command),
            Self::ProcessHandle => Some(BuiltinTypeName::ProcessHandle),
            Self::NetJob => Some(BuiltinTypeName::NetJob),
            Self::FsRoot => Some(BuiltinTypeName::FsRoot),
            Self::FsLock => Some(BuiltinTypeName::FsLock),
            Self::FsFile => Some(BuiltinTypeName::FsFile),
            Self::SharedMap => Some(BuiltinTypeName::SharedMap),
            Self::SshSession => Some(BuiltinTypeName::SshSession),
            Self::SqliteDb => Some(BuiltinTypeName::SqliteDb),
            Self::TcpListener => Some(BuiltinTypeName::TcpListener),
            Self::TcpConnection => Some(BuiltinTypeName::TcpConnection),
            Self::UdpSocket => Some(BuiltinTypeName::UdpSocket),
            Self::HttpStream => Some(BuiltinTypeName::HttpStream),
            Self::Http2Connection => Some(BuiltinTypeName::Http2Connection),
            Self::Result(_, _) => Some(BuiltinTypeName::Result),
            Self::Unit => Some(BuiltinTypeName::Unit),
            Self::BuiltinParameter(_)
            | Self::Inference(_)
            | Self::Invalid
            | Self::List(_)
            | Self::Stream(_)
            | Self::Set(_)
            | Self::ErrorFamily(_)
            | Self::ErrorVariant { .. }
            | Self::ErrorFacet(_)
            | Self::Tag(_)
            | Self::Optional(_)
            | Self::Union(_)
            | Self::Callable(_)
            | Self::SchemeCallable(_)
            | Self::Validated(_) => None,
        }
    }

    pub fn is_recovery(&self) -> bool {
        matches!(self, Self::Unknown | Self::Invalid)
    }

    /// Whether a type the checker did not resolve is this type or sits
    /// inside it.
    pub fn contains_recovery(&self) -> bool {
        match self {
            Self::Unknown | Self::Invalid => true,
            Self::List(inner) | Self::Stream(inner) | Self::Set(inner) | Self::Optional(inner) => {
                inner.contains_recovery()
            }
            Self::Map(key, value) | Self::Result(key, value) => {
                key.contains_recovery() || value.contains_recovery()
            }
            Self::Module(exports) => exports.values().any(|export| match export {
                ModuleExportType::Value { ty, .. } => ty.contains_recovery(),
                ModuleExportType::Callable { sig, .. } => {
                    sig.params
                        .iter()
                        .any(|param| param.ty.contains_recovery())
                        || sig.return_ty.contains_recovery()
                }
                ModuleExportType::GenericCallable { .. } => false,
            }),
            Self::Record(fields) => fields.record_flags().recovery,
            Self::Union(members) => members.iter().any(Self::contains_recovery),
            Self::Validated(validated) => validated.base().contains_recovery(),
            Self::Callable(callable) => {
                callable
                    .sig
                    .params
                    .iter()
                    .any(|param| param.ty.contains_recovery())
                    || callable.sig.return_ty.contains_recovery()
            }
            _ => false,
        }
    }

    pub fn is_dynamic(&self) -> bool {
        matches!(self, Self::Any)
    }

    pub(crate) fn contains_builtin_parameter(&self) -> bool {
        let mut pending = vec![self];
        while let Some(ty) = pending.pop() {
            if matches!(ty, Self::BuiltinParameter(_)) { return true; }
            ty.for_each_child(|child| pending.push(child));
        }
        false
    }

    /// Transient variables must be substituted before publishing signatures,
    /// schema instances, or runtime checks.
    pub fn contains_inference(&self) -> bool { self.summary().inference }

    pub(crate) fn exceeds_type_size_limit(&self) -> bool {
        self.summary().node_count > crate::sema::constraints::MAX_TYPE_SIZE
    }

    /// Whether a callable type appears anywhere a value of this type holds one.
    pub fn contains_typed_callable(&self) -> bool {
        match self {
            Self::Callable(_) | Self::SchemeCallable(_) => true,
            Self::List(inner) | Self::Stream(inner) | Self::Optional(inner) | Self::Set(inner) => {
                inner.contains_typed_callable()
            }
            Self::Map(key, value) | Self::Result(key, value) => {
                key.contains_typed_callable() || value.contains_typed_callable()
            }
            Self::Record(fields) => fields.record_flags().typed_callable,
            Self::Union(members) => members.iter().any(Self::contains_typed_callable),
            Self::Validated(validated) => validated.base().contains_typed_callable(),
            _ => false,
        }
    }

    pub(crate) fn reaches_module_callable_export(&self) -> bool {
        match self {
            Self::Module(module) => module.exports.values().any(|export| match export {
                ModuleExportType::Value { ty, .. } => ty.contains_typed_callable() || ty.reaches_module_callable_export(),
                ModuleExportType::Callable { .. } | ModuleExportType::GenericCallable { .. } => true,
            }),
            Self::List(inner) | Self::Stream(inner) | Self::Optional(inner) | Self::Set(inner) => inner.reaches_module_callable_export(),
            Self::Map(key, value) | Self::Result(key, value) => key.reaches_module_callable_export() || value.reaches_module_callable_export(),
            Self::Record(fields) => fields.record_flags().module_callable_export,
            Self::Union(members) => members.iter().any(Self::reaches_module_callable_export),
            Self::Validated(validated) => validated.base().reaches_module_callable_export(),
            _ => false,
        }
    }

    pub(crate) fn contains_scheme_callable(&self) -> bool { self.summary().scheme_callable }

    pub fn contains_any(&self) -> bool {
        match self {
            Self::Any => true,
            Self::List(inner) | Self::Stream(inner) | Self::Optional(inner) | Self::Set(inner) => {
                inner.contains_any()
            }
            Self::Map(key, value) => key.contains_any() || value.contains_any(),
            Self::Result(ok, err) => ok.contains_any() || err.contains_any(),
            Self::Record(fields) => fields.record_flags().any,
            Self::Union(members) => members.iter().any(Self::contains_any),
            Self::Validated(validated) => validated.base().contains_any(),
            Self::Callable(callable) => {
                callable
                    .sig
                    .params
                    .iter()
                    .any(|param| param.ty.contains_any())
                    || callable.sig.return_ty.contains_any()
            }
            Self::Module(exports) => exports.values().any(|export| match export {
                ModuleExportType::Value { ty, .. } => ty.contains_any(),
                ModuleExportType::Callable { sig, .. } => {
                    sig.params.iter().any(|param| param.ty.contains_any())
                        || sig.return_ty.contains_any()
                }
                ModuleExportType::GenericCallable { .. } => false,
            }),
            _ => false,
        }
    }

    pub fn any_flows_to_concrete(&self, expected: &Type) -> bool {
        if self.is_recovery() || expected.is_recovery() || expected.is_dynamic() {
            return false;
        }
        match (self, expected) {
            (Self::Any, _) => true,
            (Self::ErasedRecord, Self::Record(_)) => true,
            (Self::DynamicModule, Self::Module(_)) => true,
            (Self::List(actual), Self::List(expected))
            | (Self::Stream(actual), Self::Stream(expected))
            | (Self::Set(actual), Self::Set(expected))
            | (Self::Optional(actual), Self::Optional(expected)) => {
                actual.any_flows_to_concrete(expected)
            }
            (Self::Map(ak, av), Self::Map(ek, ev)) => {
                ak.any_flows_to_concrete(ek) || av.any_flows_to_concrete(ev)
            }
            (Self::Result(actual_ok, actual_err), Self::Result(expected_ok, expected_err)) => {
                actual_ok.any_flows_to_concrete(expected_ok)
                    || actual_err.any_flows_to_concrete(expected_err)
            }
            (Self::Record(actual_fields), Self::Record(expected_fields))
                if !actual_fields.is_empty() && !expected_fields.is_empty() =>
            {
                expected_fields.iter().any(|(name, expected)| {
                    actual_fields
                        .get(name)
                        .is_some_and(|actual| actual.any_flows_to_concrete(expected))
                })
            }
            (Self::Module(actual_exports), Self::Module(expected_exports))
                if !actual_exports.is_empty() && !expected_exports.is_empty() =>
            {
                expected_exports.iter().any(|(name, expected)| {
                    actual_exports
                        .get(name)
                        .is_some_and(|actual| module_export_any_flows_to_concrete(actual, expected))
                })
            }
            (Self::Validated(actual), Self::Validated(expected)) => {
                actual.base().any_flows_to_concrete(expected.base())
            }
            (Self::Validated(actual), expected) => actual.base().any_flows_to_concrete(expected),
            (actual, Self::Optional(expected)) => actual.any_flows_to_concrete(expected),
            _ => false,
        }
    }

    pub fn is_result(&self) -> bool {
        matches!(self, Self::Result(_, _))
    }

    pub fn result_ok(&self) -> Option<&Type> {
        match self {
            Self::Result(ok, _) => Some(ok),
            _ => None,
        }
    }

    pub fn is_result_unit(&self) -> bool {
        matches!(self, Self::Result(ok, _) if matches!(ok.as_ref(), Self::Unit))
    }

    pub fn matches_expected(&self, expected: &Type) -> bool {
        let verdict = self.matches_expected_unrecorded(expected);
        #[cfg(test)]
        typing_corpus::record(self, expected, verdict);
        verdict
    }

    fn matches_expected_unrecorded(&self, expected: &Type) -> bool {
        if matches!(self, Self::Unknown | Self::Invalid)
            || matches!(expected, Self::Any | Self::Unknown | Self::Invalid)
        {
            return true;
        }
        if let (Self::Record(actual), Self::Record(expected)) = (self, expected) {
            if Composite::as_ptr(actual) == Composite::as_ptr(expected) {
                return true;
            }
            if actual.len() == expected.len() {
                // A record with the same number of fields holds every expected
                // field only when both tables name the same fields in order,
                // so one pass compares the names and the field types together.
                return actual.iter().zip(expected.iter()).all(|((actual_name, actual), (expected_name, expected))| {
                    actual_name == expected_name && actual.matches_expected(expected)
                });
            }
            return expected.iter().all(|(name, expected)| {
                actual.get(name).is_some_and(|actual| actual.matches_expected(expected))
            });
        }
        if self == expected
            || matches!(
                (self, expected),
                (Self::Int, Self::UInt) | (Self::UInt, Self::Int)
            )
        {
            return true;
        }
        match (self, expected) {
            (Self::Any, _) => false,
            // A validated type fits the same validation over a fitting base.
            // Nothing else fits a validated type: a value of the base has
            // not been validated.
            (Self::Validated(actual), Self::Validated(expected)) => {
                actual.validation().implies(expected.validation())
                    && actual.base().matches_expected(expected.base())
            }
            // A union fits another when each of its members does; it never
            // fits a single member, which needs a narrowing type test.
            (Self::Union(actual), Self::Union(_)) => actual
                .iter()
                .all(|member| member.matches_expected(expected)),
            (actual, Self::Union(members)) => {
                first_accepting_union_member(members, |member| actual.matches_expected(member))
                    .is_some()
            }
            (Self::List(actual), Self::List(expected))
            | (Self::Stream(actual), Self::Stream(expected))
            | (Self::Set(actual), Self::Set(expected)) => actual.matches_stored(expected),
            (Self::Map(ak, actual), Self::Map(ek, expected)) => {
                ak.matches_invariant(ek) && actual.matches_stored(expected)
            }
            (Self::Optional(actual), Self::Optional(expected))
                if actual.matches_stored(expected) =>
            {
                true
            }
            // `T?` fits an optional union as `T` fits the union, except that no
            // member converts it: the test for null has no checked boundary
            // for its payload.
            (Self::Optional(actual), Self::Optional(expected))
                if matches!(expected.as_ref(), Self::Union(_)) && actual.is_stored_member(expected) =>
            {
                true
            }
            (Self::Result(actual_ok, actual_err), Self::Result(expected_ok, expected_err)) => {
                actual_ok.matches_expected(expected_ok) && actual_err.matches_expected(expected_err)
            }
            (Self::Record(_), Self::ErasedRecord) => true,
            (Self::Module(_), Self::Module(expected)) if expected.is_empty() && !expected.exact => {
                true
            }
            (Self::Module(actual), Self::Module(expected)) => {
                // An exact contract needs proof that nothing else is
                // exported, which only an exact actual type gives.
                let no_unexpected_export = !expected.exact
                    || (actual.exact && actual.keys().all(|name| expected.contains_key(name)));
                let instantiated_later = actual.instantiated_at(expected);
                no_unexpected_export
                    && expected
                        .iter()
                        .all(|(name, expected)| match actual.get(name) {
                            Some(found) => module_export_matches_expected(found, expected, instantiated_later),
                            None => expected.optional(),
                        })
            }
            (Self::DynamicModule, Self::Module(_)) => false,
            // A typed callable fits another typed callable under the narrow
            // rule, and either dynamic handle of its own kind. A dynamic
            // handle never fits a typed callable: its signature is unknown.
            (Self::Callable(actual), Self::Callable(expected)) => {
                expected.mismatch(actual.kind, &actual.sig, true).is_none()
            }
            (Self::Callable(actual), Self::Function(kind)) => actual.kind == *kind,
            (Self::Tag(a), Self::Tag(b)) => a == b,
            (Self::ErrorVariant { family, .. }, Self::ErrorFamily(expected)) => family == expected,
            (Self::ErrorVariant { family, .. }, Self::ProcessError) => {
                *family == Name::PROCESS_ERROR
            }
            (Self::ErrorFamily(family), Self::ProcessError) => *family == Name::PROCESS_ERROR,
            (Self::ErrorVariant { .. }, Self::Error) => true,
            (Self::ErrorFamily(_), Self::Error) => true,
            (Self::ErrorFacet(_), Self::Error) => true,
            (Self::ProcessError, Self::Error) => true,
            (
                Self::ErrorVariant { family, variant },
                Self::ErrorVariant {
                    family: ef,
                    variant: ev,
                },
            ) => family == ef && variant == ev,
            (Self::ErrorFamily(a), Self::ErrorFamily(b)) => a == b,
            (Self::ErrorFacet(a), Self::ErrorFacet(b)) => a == b,
            // null matches any Optional
            (Self::Null, Self::Optional(_)) => true,
            // T matches Optional[T]
            (actual, Self::Optional(expected)) => actual.matches_expected(expected),
            // After the union and optional rules, which ask about the
            // validated type itself, it fits whatever its base fits.
            (Self::Validated(actual), expected) => actual.base().matches_expected(expected),
            _ => false,
        }
    }

    // Scalar domain conversions require a checked value boundary. A container
    // cannot apply those checks to its stored or lazily produced elements.
    pub(super) fn matches_invariant(&self, expected: &Type) -> bool {
        match (self, expected) {
            (Self::Int, Self::UInt) | (Self::UInt, Self::Int) => false,
            (Self::List(actual), Self::List(expected))
            | (Self::Stream(actual), Self::Stream(expected))
            | (Self::Set(actual), Self::Set(expected))
            | (Self::Optional(actual), Self::Optional(expected)) => {
                actual.matches_invariant(expected)
            }
            (Self::Map(ak, av), Self::Map(ek, ev)) => {
                ak.matches_invariant(ek) && av.matches_invariant(ev)
            }
            (Self::Result(ao, ae), Self::Result(eo, ee)) => {
                ao.matches_invariant(eo) && ae.matches_invariant(ee)
            }
            (Self::Record(actual), Self::Record(expected)) => {
                actual.len() == expected.len()
                    && expected.iter().all(|(name, ty)| {
                        actual
                            .get(name)
                            .is_some_and(|actual| actual.matches_invariant(ty))
                    })
            }
            (Self::Validated(actual), Self::Validated(expected)) => {
                actual.validation() == expected.validation()
                    && actual.base().matches_invariant(expected.base())
            }
            _ => self.matches_expected(expected) && expected.matches_expected(self),
        }
    }

    /// Whether every value of this type is one that a member of `union` holds
    /// as it stands.
    fn is_stored_member(&self, union: &Type) -> bool {
        match (self, union) {
            (Self::Union(actual), Self::Union(_)) => actual.iter().all(|member| member.is_stored_member(union)),
            (actual, Self::Union(members)) => members.iter().any(|member| actual.matches_stored(member)),
            _ => false,
        }
    }

    /// Whether a value of this type, held inside a structure, may be read as
    /// `expected` held in the same place. The two are the same type except
    /// that a validated type on this side may stand where its base is
    /// expected, at any depth. That is sound for two reasons that hold for
    /// every validation: a validated value is stored exactly as a value of
    /// its base, so no element needs converting, and a structure is a value,
    /// so nothing written through the wider view can reach a holder of the
    /// narrower one. It never runs the other way.
    pub(crate) fn matches_stored(&self, expected: &Type) -> bool {
        match (self, expected) {
            (Self::List(actual), Self::List(expected))
            | (Self::Stream(actual), Self::Stream(expected))
            | (Self::Optional(actual), Self::Optional(expected)) => actual.matches_stored(expected),
            (Self::Map(ak, av), Self::Map(ek, ev)) => {
                ak.matches_invariant(ek) && av.matches_stored(ev)
            }
            (Self::Result(ao, ae), Self::Result(eo, ee)) => {
                ao.matches_stored(eo) && ae.matches_stored(ee)
            }
            (Self::Record(actual), Self::Record(expected)) => {
                actual.len() == expected.len()
                    && expected.iter().all(|(name, ty)| {
                        actual
                            .get(name)
                            .is_some_and(|actual| actual.matches_stored(ty))
                    })
            }
            // Member for member: no member is added, so a list of the
            // narrower union is not read as a list of a wider one.
            (Self::Union(actual), Self::Union(expected)) => {
                actual.len() == expected.len()
                    && actual
                        .iter()
                        .all(|member| expected.iter().any(|wider| member.matches_stored(wider)))
                    && expected
                        .iter()
                        .all(|wider| actual.iter().any(|member| member.matches_stored(wider)))
            }
            (Self::Validated(actual), Self::Validated(expected)) => {
                actual.validation().implies(expected.validation())
                    && actual.base().matches_stored(expected.base())
            }
            (Self::Validated(actual), expected) => actual.base().matches_stored(expected),
            (Self::Callable(actual), Self::Callable(expected)) => {
                expected.mismatch(actual.kind, &actual.sig, true).is_none()
            }
            _ => self.matches_invariant(expected),
        }
    }

    pub fn optional_inner(&self) -> Option<&Type> {
        match self {
            Self::Optional(inner) => Some(inner),
            _ => None,
        }
    }

    pub fn can_display(&self) -> bool {
        matches!(
            self.unvalidated(),
            Self::Str
                | Self::Int
                | Self::UInt
                | Self::Bool
                | Self::Path
                | Self::Duration
                | Self::Float
        )
    }

    pub(crate) fn process_command_argv_item_type() -> &'static Self {
        static ITEM: std::sync::OnceLock<Type> = std::sync::OnceLock::new();
        ITEM.get_or_init(|| Self::Union(vec![Self::Str, Self::Path]))
    }

    /// A declared-key lookup borrows its input and never writes back into a path list.
    /// This argument check is specific to json.declared_keys, not general List subtyping.
    pub(crate) fn accepts_json_declared_key_path(&self, actual: &Self) -> bool {
        matches!(self, Self::List(item) if matches!(&**item, Self::Union(members)
            if members.len() == 2 && members.contains(&Self::Str) && members.contains(&Self::Int)))
            && matches!(actual.unvalidated(), Self::List(item)
                if !item.contains_recovery() && matches!(item.unvalidated(), Self::Str | Self::Int | Self::UInt))
    }

    pub(crate) fn is_readonly_argv_word_list(&self) -> bool {
        matches!(self, Self::List(item)
            if matches!(&**item, Self::Union(members)
                if members.len() == 2 && members.contains(&Self::Str) && members.contains(&Self::Path)))
    }

    pub(crate) fn accepts_readonly_argv_argument(&self, actual: &Self) -> bool {
        self.is_readonly_argv_word_list()
            && matches!(actual, Self::List(item) if item.can_be_process_command_argv_item())
    }

    pub(crate) fn can_be_process_command_argv_item(&self) -> bool {
        match self {
            Self::Union(members) => members.iter().all(Self::can_be_process_command_argv_item),
            _ => {
                let ty = self.unvalidated();
                *ty == Self::Unknown || (!ty.is_recovery() && ty.matches_expected(Self::process_command_argv_item_type()))
            }
        }
    }

    pub fn can_be_argv_item(&self) -> bool {
        match self {
            // Argv conversion reads the runtime value, so a union converts
            // when each member does.
            Self::Union(members) => members.iter().all(Self::can_be_argv_item),
            _ => matches!(
                self.unvalidated(),
                Self::Str | Self::Int | Self::UInt | Self::Bool | Self::Path | Self::Duration
            ),
        }
    }

    /// The members of a union, in the order written.
    pub fn union_members(&self) -> Option<&[Type]> {
        match self {
            Self::Union(members) => Some(members),
            _ => None,
        }
    }

    /// What is left of a union once a type test for `tested` has failed: the
    /// members `tested` does not cover, as the one member or a smaller union.
    /// `None` when `self` is not a union or the test covers every member.
    pub fn union_without(&self, tested: &Type) -> Option<Type> {
        let members = self.union_members()?;
        let mut rest = members
            .iter()
            .filter(|member| !member.matches_expected(tested))
            .cloned()
            .collect::<Vec<_>>();
        match rest.len() {
            0 => None,
            1 => rest.pop(),
            _ => Some(Self::Union(rest)),
        }
    }

    pub fn can_word_convert_to(&self) -> bool {
        matches!(
            self,
            Self::Any
                | Self::Str
                | Self::Path
                | Self::Int
                | Self::UInt
                | Self::Bool
                | Self::Duration
        )
    }

    pub fn is_json_compatible(&self) -> bool {
        self.is_json_compatible_with(&|_| false)
    }

    pub fn is_json_compatible_with(&self, wire_enum: &impl Fn(Name) -> bool) -> bool {
        match self {
            Self::Any
            | Self::Unknown
            | Self::Invalid
            | Self::Null
            | Self::Bool
            | Self::Int
            | Self::UInt
            | Self::Float
            | Self::Str => true,
            Self::List(item) | Self::Stream(item) | Self::Optional(item) | Self::Set(item) => {
                item.is_json_compatible_with(wire_enum)
            }
            Self::ErasedRecord => true,
            Self::Map(key, value) => {
                matches!(key.as_ref(), Self::Str) && value.is_json_compatible_with(wire_enum)
            }
            Self::Record(fields) => fields
                .values()
                .all(|ty| ty.is_json_compatible_with(wire_enum)),
            Self::Tag(name) => wire_enum(*name),
            Self::Union(members) => members
                .iter()
                .all(|member| member.is_json_compatible_with(wire_enum)),
            Self::Validated(validated) => validated.base().is_json_compatible_with(wire_enum),
            _ => false,
        }
    }

    pub fn annotation_source(&self) -> Option<String> {
        match self {
            Self::BuiltinParameter(parameter) => Some(parameter.label().to_string()),
            Self::Inference(_)
            | Self::Any
            | Self::Unknown
            | Self::Invalid
            | Self::EnvPathList
            | Self::Record(_)
            | Self::ErasedRecord
            | Self::Module(_)
            | Self::DynamicModule => None,
            Self::Unit => Some("Unit".to_string()),
            Self::Null => Some("Null".to_string()),
            Self::Bool => Some("Bool".to_string()),
            Self::Int => Some("Int".to_string()),
            Self::UInt => Some("UInt".to_string()),
            Self::Float => Some("Float".to_string()),
            Self::Duration => Some("Duration".to_string()),
            Self::Str => Some("Str".to_string()),
            Self::Bytes => Some("Bytes".to_string()),
            Self::Digest => Some("Digest".to_string()),
            Self::FsTree => Some("FsTree".to_string()),
            Self::Regex => Some("Regex".to_string()),
            Self::Path => Some("Path".to_string()),
            Self::List(inner) => Some(format!("List[{}]", inner.annotation_source()?)),
            Self::Map(key, inner) => Some(if matches!(key.as_ref(), Self::Str) {
                format!("Map[{}]", inner.annotation_source()?)
            } else {
                format!(
                    "Map[{}, {}]",
                    key.annotation_source()?,
                    inner.annotation_source()?
                )
            }),
            Self::Stream(inner) => Some(format!("Stream[{}]", inner.annotation_source()?)),
            Self::Set(inner) => Some(format!("Set[{}]", inner.annotation_source()?)),
            Self::Result(ok, err) => {
                let ok = ok.annotation_source()?;
                if matches!(err.as_ref(), Self::Error) {
                    Some(format!("Result[{ok}]"))
                } else {
                    Some(format!("Result[{ok}, {}]", err.annotation_source()?))
                }
            }
            Self::Status => Some("Status".to_string()),
            Self::Error => Some("Error".to_string()),
            Self::ErrorFamily(name) => Some(name.to_string()),
            Self::ErrorVariant { family, variant } => Some(format!("{family}.{variant}")),
            Self::ErrorFacet(name) => Some(name.to_string()),
            Self::ProcessError => Some("ProcessError".to_string()),
            Self::Function(CallableKind::Pure) => Some("Pure".to_string()),
            Self::Function(CallableKind::Proc) => Some("Proc".to_string()),
            Self::Function(CallableKind::Stream) => None,
            Self::Command => Some("Command".to_string()),
            Self::ProcessHandle => Some("ProcessHandle".to_string()),
            Self::NetJob => Some("NetJob".to_string()),
            Self::FsRoot => Some("FsRoot".to_string()),
            Self::FsLock => Some("FsLock".to_string()),
            Self::FsFile => Some("FsFile".to_string()),
            Self::SharedMap => Some("SharedMap".to_string()),
            Self::SshSession => Some("SshSession".to_string()),
            Self::SqliteDb => Some("SqliteDb".to_string()),
            Self::TcpListener => Some("TcpListener".to_string()),
            Self::TcpConnection => Some("TcpConnection".to_string()),
            Self::UdpSocket => Some("UdpSocket".to_string()),
            Self::HttpStream => Some("HttpStream".to_string()),
            Self::Http2Connection => Some("Http2Connection".to_string()),
            Self::Tag(name) => Some(name.to_string()),
            Self::Optional(inner) => Some(format!("{}?", inner.annotation_source()?)),
            Self::Union(members) => Some(format!(
                "Union[{}]",
                members
                    .iter()
                    .map(Self::annotation_source)
                    .collect::<Option<Vec<_>>>()?
                    .join(", ")
            )),
            Self::Callable(callable) => {
                if callable.kind == CallableKind::Stream { return None; }
                let params = callable
                    .sig
                    .params
                    .iter()
                    .map(|param| Some(format!("{}: {}", param.name, param.ty.annotation_source()?)))
                    .collect::<Option<Vec<_>>>()?
                    .join(", ");
                let effects = callable
                    .sig
                    .effects
                    .concrete().ok()?
                    .as_ref()
                    .map_or(String::new(), |effects| {
                        format!(" [{}]", effect_list(effects))
                    });
                Some(format!(
                    "{}({params}){effects} -> {}",
                    match callable.kind { CallableKind::Pure => "pure", CallableKind::Proc => "proc", CallableKind::Stream => "stream" },
                    callable.sig.return_ty.annotation_source()?
                ))
            }
            Self::SchemeCallable(_) => None,
            Self::Validated(validated) => validated.annotation_source(),
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BuiltinParameter(parameter) => write!(f, "{}", parameter.label()),
            Self::Inference(_) => write!(f, "<type needs an annotation>"),
            Self::Any => write!(f, "Any"),
            Self::Unknown => write!(f, "<unknown>"),
            Self::Invalid => write!(f, "<invalid>"),
            Self::Null => write!(f, "Null"),
            Self::Bool => write!(f, "Bool"),
            Self::Int => write!(f, "Int"),
            Self::UInt => write!(f, "UInt"),
            Self::Float => write!(f, "Float"),
            Self::Duration => write!(f, "Duration"),
            Self::Str => write!(f, "Str"),
            Self::Bytes => write!(f, "Bytes"),
            Self::Digest => write!(f, "Digest"),
            Self::FsTree => write!(f, "FsTree"),
            Self::Regex => write!(f, "Regex"),
            Self::Path => write!(f, "Path"),
            Self::List(inner) => write!(f, "List[{inner}]"),
            Self::Map(key, inner) => {
                if matches!(key.as_ref(), Self::Str) {
                    write!(f, "Map[{inner}]")
                } else {
                    write!(f, "Map[{key}, {inner}]")
                }
            }
            Self::Stream(inner) => write!(f, "Stream[{inner}]"),
            Self::Set(inner) => write!(f, "Set[{inner}]"),
            Self::ErasedRecord | Self::Record(_) => write!(f, "Record"),
            Self::Module(_) => write!(f, "Module"),
            Self::DynamicModule => write!(f, "Module"),
            Self::Result(ok, err) => write!(f, "Result[{ok}, {err}]"),
            Self::Status => write!(f, "Status"),
            Self::EnvPathList => write!(f, "EnvPathList"),
            Self::Error => write!(f, "Error"),
            Self::ErrorFamily(name) => {
                let identity = name.as_str();
                match identity.rsplit_once('.') {
                    Some((owner, family)) if owner.starts_with('/') => {
                        let file = owner.rsplit('/').next().unwrap_or(owner);
                        let module = file.trim_suffix(".xsh");
                        write!(f, "{module}.{family}")
                    }
                    _ => write!(f, "{identity}"),
                }
            }
            Self::ErrorVariant { family, variant } => write!(f, "{}.{variant}", Self::ErrorFamily(*family)),
            Self::ErrorFacet(name) => write!(f, "{name}"),
            Self::ProcessError => write!(f, "ProcessError"),
            Self::Function(CallableKind::Pure) => write!(f, "Pure"),
            Self::SchemeCallable(_) => write!(f, "callable"),
            Self::Function(CallableKind::Proc) => write!(f, "Proc"),
            Self::Function(CallableKind::Stream) => write!(f, "stream producer"),
            Self::Command => write!(f, "Command"),
            Self::ProcessHandle => write!(f, "ProcessHandle"),
            Self::NetJob => write!(f, "NetJob"),
            Self::FsRoot => write!(f, "FsRoot"),
            Self::FsLock => write!(f, "FsLock"),
            Self::FsFile => write!(f, "FsFile"),
            Self::SharedMap => write!(f, "SharedMap"),
            Self::SshSession => write!(f, "SshSession"),
            Self::SqliteDb => write!(f, "SqliteDb"),
            Self::TcpListener => write!(f, "TcpListener"),
            Self::TcpConnection => write!(f, "TcpConnection"),
            Self::UdpSocket => write!(f, "UdpSocket"),
            Self::HttpStream => write!(f, "HttpStream"),
            Self::Http2Connection => write!(f, "Http2Connection"),
            Self::Unit => write!(f, "Unit"),
            Self::Tag(name) => {
                let identity = name.as_str();
                let display = identity.rsplit_once('.').map_or(
                    identity.as_str(),
                    |(owner, name)| if owner.starts_with('/') { name } else { identity.as_str() },
                );
                write!(f, "{display}")
            }
            Self::Optional(inner) => write!(f, "{inner}?"),
            Self::Union(members) => {
                write!(f, "Union[")?;
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{member}")?;
                }
                write!(f, "]")
            }
            Self::Callable(callable) => {
                write!(f, "{}(", match callable.kind { CallableKind::Pure => "pure", CallableKind::Proc => "proc", CallableKind::Stream => "stream" })?;
                for (index, param) in callable.sig.params.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}: {}", param.name, param.ty)?;
                }
                write!(f, ")")?;
                match callable.sig.effects.concrete() {
                    Ok(Some(effects)) => write!(f, " [{}]", effect_list(&effects))?,
                    Ok(None) => {},
                    Err(_) => write!(f, " [<effects need inference>]")?,
                }
                write!(f, " -> {}", callable.sig.return_ty)
            }
            Self::Validated(validated) => write!(f, "{validated}"),
        }
    }
}

fn module_export_any_flows_to_concrete(
    actual: &ModuleExportType,
    expected: &ModuleExportType,
) -> bool {
    match (actual, expected) {
        (
            ModuleExportType::Value { ty: actual, .. },
            ModuleExportType::Value { ty: expected, .. },
        ) => actual.any_flows_to_concrete(expected),
        (
            ModuleExportType::Callable { kind: actual_kind, sig: actual, .. },
            ModuleExportType::Callable { kind: expected_kind, sig: expected, .. },
        ) if actual_kind == expected_kind => callable_any_flows_to_concrete(actual, expected),
        (ModuleExportType::GenericCallable { .. }, ModuleExportType::GenericCallable { .. }) => false,
        _ => false,
    }
}

fn module_export_matches_expected(actual: &ModuleExportType, expected: &ModuleExportType, instantiated_later: bool) -> bool {
    module_export_mismatch(actual, expected, instantiated_later).is_none()
}

/// Why an export of type `actual` does not satisfy the contract entry
/// `expected`, or `None` when it does. An entry the actual type marks
/// optional may be absent, so it never satisfies a required entry.
/// A generalized export meets a callable entry when `instantiated_later`:
/// the checker then instantiates it at the contract as `.require` does.
fn module_export_mismatch<'a>(actual: &'a ModuleExportType, expected: &'a ModuleExportType, instantiated_later: bool) -> Option<ExportMismatch<'a>> {
    if actual.optional() && !expected.optional() {
        return Some(ExportMismatch::Optional);
    }
    match (actual, expected) {
        (ModuleExportType::Value { ty: actual, .. }, ModuleExportType::Value { ty: expected, .. }) => {
            (!actual.matches_expected(expected)).then_some(ExportMismatch::ValueType(actual, expected))
        }
        (ModuleExportType::Callable { kind, sig: actual, .. }, ModuleExportType::Value { ty: Type::Callable(expected), .. }) => {
            if expected.kind != *kind { return Some(ExportMismatch::Kind { expected: expected.kind, found: *kind }); }
            module_signature_mismatch(actual, &expected.sig, expected.kind).map(ExportMismatch::Signature)
        }
        (ModuleExportType::Value { ty: Type::Callable(actual), .. }, ModuleExportType::Callable { kind, sig: expected, .. }) => {
            if actual.kind != *kind { return Some(ExportMismatch::Kind { expected: *kind, found: actual.kind }); }
            module_signature_mismatch(&actual.sig, expected, *kind).map(ExportMismatch::Signature)
        }
        (ModuleExportType::Value { .. }, _) => Some(ExportMismatch::ExpectedCallable),
        (_, ModuleExportType::Value { .. }) => Some(ExportMismatch::ExpectedValue),
        (
            ModuleExportType::Callable { kind: actual, .. } | ModuleExportType::GenericCallable { kind: actual, .. },
            ModuleExportType::Callable { kind: expected, .. } | ModuleExportType::GenericCallable { kind: expected, .. },
        ) if actual != expected => Some(ExportMismatch::Kind { expected: *expected, found: *actual }),
        (ModuleExportType::Callable { sig: actual, .. }, ModuleExportType::Callable { sig: expected, .. }) => {
            contract_signature_mismatch(actual, expected).map(ExportMismatch::Signature)
        }
        (ModuleExportType::GenericCallable { .. }, ModuleExportType::GenericCallable { .. }) => None,
        (ModuleExportType::GenericCallable { .. }, ModuleExportType::Callable { .. }) =>
            (!instantiated_later).then_some(ExportMismatch::Generalized),
        (ModuleExportType::Callable { .. }, ModuleExportType::GenericCallable { .. }) => Some(ExportMismatch::ExpectedGeneric),
    }
}

/// Why an export does not satisfy a contract entry. Matching only asks
/// whether there is one; the text is built for a diagnostic.
enum ExportMismatch<'a> {
    Optional,
    ValueType(&'a Type, &'a Type),
    ExpectedCallable,
    ExpectedValue,
    Kind { expected: CallableKind, found: CallableKind },
    Signature(String),
    Generalized,
    ExpectedGeneric,
}

impl ExportMismatch<'_> {
    fn reason(self) -> String {
        match self {
            Self::Optional => "the value's type marks it optional, the contract requires it".to_string(),
            Self::ValueType(actual, expected) => format!("the value type is {actual}, the contract declares {expected}"),
            Self::ExpectedCallable => "the contract declares a callable, the module exports a value".to_string(),
            Self::ExpectedValue => "the contract declares a value, the module exports a callable".to_string(),
            Self::Kind { expected, found } => callable_kind_mismatch(expected, found),
            Self::Signature(reason) => reason,
            Self::Generalized => "the export is generalized and the contract names a signature".to_string(),
            Self::ExpectedGeneric => "the contract declares a generic callable, the module exports a different value kind".to_string(),
        }
    }
}

/// Why an export of kind `found` does not satisfy a contract entry of kind `expected`.
pub(crate) fn callable_kind_mismatch(expected: CallableKind, found: CallableKind) -> String {
    match (expected, found) {
        (CallableKind::Proc, CallableKind::Pure) => "the contract declares a proc, the module exports a pure function".to_string(),
        (CallableKind::Pure, CallableKind::Proc) => "the contract declares a pure function, the module exports a proc".to_string(),
        _ => format!("the contract declares {}, the module exports {}", expected.value_type_name(), found.value_type_name()),
    }
}

/// A callable export's return is the only place `Any` flows into a concrete
/// type: a call through the contract checks each argument against the
/// export's own parameter, so `Any` on either side of a parameter is checked
/// at the call.
fn callable_any_flows_to_concrete(actual: &CallableType, expected: &CallableType) -> bool {
    actual.return_ty.any_flows_to_concrete(&expected.return_ty)
}

/// Why a callable export with signature `found` does not satisfy a module
/// contract entry of kind `kind` with signature `expected`: the rule of
/// [`contract_signature_mismatch`], where a pure export with no effect
/// clause holds no effects.
pub(crate) fn module_signature_mismatch(
    found: &CallableType,
    expected: &CallableType,
    kind: CallableKind,
) -> Option<String> {
    if kind == CallableKind::Pure
        && !matches!(found.effects.concrete(), Ok(Some(_)))
    {
        let mut normalized = found.clone();
        normalized.effects = CallableEffects::finite([]);
        return contract_signature_mismatch(&normalized, expected);
    }
    contract_signature_mismatch(found, expected)
}

/// Why an export with signature `found` does not satisfy a module contract
/// entry with signature `expected`, or `None` when it does. Parameter names,
/// rest markers and defaults match exactly. A contract parameter fits the
/// export's, or is wider only where the call checks each argument against
/// the export's own parameter type. Effects match as a set, and the return
/// fits by [`contract_return_fits`]. `.require`, a statically imported
/// module bound to a contract, and a module-typed parameter or return
/// inside a contract all hold an export to this rule.
pub(crate) fn contract_signature_mismatch(found: &CallableType, expected: &CallableType) -> Option<String> {
    if found.params.len() != expected.params.len() {
        return Some(format!(
            "the contract declares {}, the export takes {}",
            parameter_count(expected.params.len()),
            parameter_count(found.params.len()),
        ));
    }
    for (index, (found, expected)) in found.params.iter().zip(&expected.params).enumerate() {
        let position = index + 1;
        if found.rest != expected.rest {
            return Some(format!(
                "parameter {position} is a rest parameter on one side only"
            ));
        }
        if found.name != expected.name {
            return Some(format!(
                "parameter {position} is named `{}`, expected `{}`",
                found.name, expected.name
            ));
        }
        if !contract_parameter_fits(&found.ty, &expected.ty) {
            return Some(format!(
                "parameter {position} has type {}, the contract declares {}",
                found.ty, expected.ty
            ));
        }
        match (found.defaulted, expected.defaulted) {
            (false, true) => {
                return Some(format!(
                    "parameter {position} has a default in the contract, the export has none"
                ));
            }
            (true, false) => {
                return Some(format!(
                    "parameter {position} has a default in the export, the contract declares none"
                ));
            }
            _ => {}
        }
    }
    if !callable_effects_match(&found.effects, &expected.effects) {
        return Some(format!(
            "the effects are {}, the contract declares {}",
            render_effects(found).unwrap_or_else(|| "undeclared".to_string()),
            render_effects(expected).unwrap_or_else(|| "none".to_string()),
        ));
    }
    if !contract_return_fits(&found.return_ty, &expected.return_ty) {
        return Some(format!(
            "the return type is {}, the contract declares {}",
            found.return_ty, expected.return_ty
        ));
    }
    None
}

/// Whether an export's parameter of type `found` takes every argument a
/// contract's parameter of type `expected` admits, or is narrower only where
/// the call checks each argument against `found`.
pub(crate) fn contract_parameter_fits(found: &Type, expected: &Type) -> bool {
    expected.matches_expected(found) || found.matches_expected(expected) && argument_checked_at_call(found)
}

fn argument_checked_at_call(ty: &Type) -> bool {
    match ty {
        Type::Callable(_) | Type::SchemeCallable(_) | Type::Module(_) | Type::Stream(_) => false,
        Type::Validated(validated) => {
            !matches!(validated.validation(), crate::sema::validated::Validation::Nominal(_))
                && argument_checked_at_call(validated.base())
        }
        Type::List(inner) | Type::Optional(inner) | Type::Set(inner) => argument_checked_at_call(inner),
        Type::Map(key, value) | Type::Result(key, value) => {
            argument_checked_at_call(key) && argument_checked_at_call(value)
        }
        Type::Record(fields) => fields.values().all(argument_checked_at_call),
        Type::Union(members) => members.iter().all(argument_checked_at_call),
        _ => true,
    }
}

fn parameter_count(count: usize) -> String {
    if count == 1 {
        "1 parameter".to_string()
    } else {
        format!("{count} parameters")
    }
}

pub(crate) fn render_effects(sig: &CallableType) -> Option<String> {
    let effects = match sig.effects.concrete() {
        Ok(effects) => effects,
        Err(_) => return Some("[<effects need inference>]".to_string()),
    };
    effects.as_ref().map(|effects| {
        format!(
            "[{}]",
            effects
                .iter()
                .map(|effect| effect.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

pub(crate) fn callable_effects_match(
    actual: &CallableEffects,
    expected: &CallableEffects,
) -> bool {
    match (actual.concrete(), expected.concrete()) {
        (Ok(_), Ok(None)) => true,
        (Ok(Some(actual)), Ok(Some(expected))) => {
            actual.iter().all(|effect| expected.contains(effect))
                && expected.iter().all(|effect| actual.contains(effect))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn inference_search_handles_shallow_and_large_types() {
        use super::Type;
        let mut constraints = crate::sema::constraints::TypeConstraints::default();
        let span = crate::source::Span::new(crate::source::SourceId::new(0), 1, 2);
        let variable = constraints.fresh(span);
        assert!(!Type::List(Box::new(Type::Int)).contains_inference());
        assert!(Type::List(Box::new(variable.clone())).contains_inference());
        assert!(!Type::Union(vec![Type::Int; 64]).contains_inference());
        let mut members = vec![Type::Int; 64];
        members[0] = variable;
        assert!(Type::Union(members).contains_inference());
    }

    #[test]
    fn scheme_callable_search_handles_shallow_and_large_types() {
        use super::Type;
        let callable = Type::SchemeCallable(crate::sema::scheme_callable::SchemeCallableOwner::fresh().id(0));
        assert!(!Type::List(Box::new(Type::Int)).contains_scheme_callable());
        assert!(Type::List(Box::new(callable.clone())).contains_scheme_callable());
        let plain = Type::Union(vec![Type::Int; 256]);
        assert!(!plain.contains_scheme_callable());
        let mut members = vec![Type::Int; 256];
        members[0] = callable;
        assert!(Type::Union(members).contains_scheme_callable());
        crate::symbol::SymbolOwner::new().with_current(|| {
            let name = crate::symbol::Name::intern("item");
            let shared = Type::Record(crate::sema::types::Composite::new(std::collections::BTreeMap::from([(name, Type::Int)])));
            assert!(!Type::Union(vec![shared; 256]).contains_scheme_callable());
            let callable = Type::SchemeCallable(crate::sema::scheme_callable::SchemeCallableOwner::fresh().id(0));
            let shared = Type::Record(crate::sema::types::Composite::new(std::collections::BTreeMap::from([(name, callable)])));
            assert!(Type::Union(vec![shared; 256]).contains_scheme_callable());
        });
    }

    use super::{CallableEffects, CallableKind, CallableParamType, CallableType, ModuleExportType, Type};
    use crate::symbol::{Name, SymbolOwner};
    use crate::syntax::node::Effect;
    use std::collections::BTreeMap;

    #[test]
    fn equality_admits_any_at_every_depth_and_no_other_mismatch() {
        let list = |item| Type::List(Box::new(item));
        let map = |item| Type::Map(Box::new(Type::Str), Box::new(item));
        let optional = |item| Type::Optional(Box::new(item));
        for (left, right) in [
            (list(Type::Any), list(Type::Int)),
            (map(list(Type::Any)), map(list(Type::Str))),
            (optional(list(Type::Any)), list(Type::Int)),
            (list(Type::Int), list(Type::Int)),
        ] {
            assert!(left.may_equal(&right) && right.may_equal(&left), "{left} {right}");
        }
        for (left, right) in [
            (list(Type::Int), list(Type::Str)),
            (list(Type::Any), Type::Int),
            (list(Type::Any), map(Type::Int)),
            (map(list(Type::Int)), map(list(Type::Str))),
            (optional(Type::Int), optional(Type::Str)),
        ] {
            assert!(!left.may_equal(&right) && !right.may_equal(&left), "{left} {right}");
        }
        SymbolOwner::new().with_current(|| {
            let record = |name: &str, item| Type::Record(crate::sema::types::Composite::new(BTreeMap::from([(Name::intern(name), item)])));
            assert!(record("a", list(Type::Any)).may_equal(&record("a", list(Type::Int))));
            assert!(!record("a", list(Type::Any)).may_equal(&record("b", list(Type::Int))));
            assert!(!record("a", list(Type::Str)).may_equal(&record("a", list(Type::Int))));
        });
    }

    #[test]
    fn readonly_argv_compatibility_preserves_container_invariance() {
        let expected = Type::List(Box::new(Type::process_command_argv_item_type().clone()));
        for item in [Type::Str, Type::Path, Type::Unknown, Type::Union(vec![Type::Str, Type::Path])] {
            assert!(expected.accepts_readonly_argv_argument(&Type::List(Box::new(item))));
        }
        for item in [Type::Int, Type::Any, Type::Invalid] {
            assert!(!expected.accepts_readonly_argv_argument(&Type::List(Box::new(item))));
        }
        assert!(!Type::List(Box::new(Type::Str)).matches_expected(&expected));
        assert!(!Type::Map(Box::new(Type::Str), Box::new(Type::Str)).matches_expected(&Type::Map(Box::new(Type::Str), Box::new(Type::Any))));
        assert!(!expected.accepts_readonly_argv_argument(&Type::Stream(Box::new(Type::Str))));
        assert!(!Type::List(Box::new(Type::Any)).accepts_readonly_argv_argument(&Type::List(Box::new(Type::Str))));
    }

    #[test]
    fn nominal_family_display_hides_only_filesystem_owned_identities() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            for (identity, display) in [
                ("/tmp/module.with.dots.xsh.Kind", "Kind"),
                ("Kind", "Kind"),
                ("module.Kind", "module.Kind"),
                ("type parameter T", "type parameter T"),
                ("<tag>", "<tag>"),
            ] {
                assert_eq!(Type::Tag(Name::intern(identity)).to_string(), display);
                let family_display = if identity.starts_with('/') { "module.with.dots.Kind" } else { display };
                assert_eq!(Type::ErrorFamily(Name::intern(identity)).to_string(), family_display);
                assert_eq!(Type::ErrorVariant { family: Name::intern(identity), variant: Name::intern("Missing") }.to_string(), format!("{family_display}.Missing"));
            }
        });
    }

    #[test]
    fn set_types_retain_recovery_status_from_their_element() {
        assert!(Type::Set(Box::new(Type::Unknown)).contains_recovery());
        assert!(Type::Set(Box::new(Type::Invalid)).contains_recovery());
    }

    #[test]
    fn module_exports_retain_recovery_status_from_values_and_signatures() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let value = Type::Module(module_type(BTreeMap::from([(
                Name::intern("value"),
                ModuleExportType::Value {
                    ty: Type::Unknown,
                    optional: false,
                },
            )])));
            let proc = Type::Module(module_type(BTreeMap::from([(
                Name::intern("proc"),
                ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
                    sig: CallableType {
                        params: vec![CallableParamType {
                            name: Name::intern("argument"),
                            ty: Type::Invalid,
                            defaulted: false,
                            rest: false,
                        }],
                        return_ty: Box::new(Type::Int),
                        effects: CallableEffects::unknown(),
                    },
                    optional: false,
                },
            )])));
            let pure = Type::Module(module_type(BTreeMap::from([(
                Name::intern("pure"),
                ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
                    sig: CallableType {
                        params: Vec::new(),
                        return_ty: Box::new(Type::Unknown),
                        effects: CallableEffects::finite([]),
                    },
                    optional: false,
                },
            )])));

            assert!(value.contains_recovery());
            assert!(proc.contains_recovery());
            assert!(pure.contains_recovery());
        });
    }

    fn module_type(exports: BTreeMap<Name, ModuleExportType>) -> super::SharedModule {
        super::Composite::new(super::ModuleType::open(exports))
    }

    // An exact contract accepts only a type that proves the module exports
    // nothing else: an exact type whose exports the contract lists.
    #[test]
    fn exact_module_contract_needs_an_exact_type_without_other_exports() {
        let value = |ty| ModuleExportType::Value {
            ty,
            optional: false,
        };
        let name = Name::intern("name");
        let extra = Name::intern("status");
        let listed = BTreeMap::from([(name, value(Type::Str))]);
        let with_extra = BTreeMap::from([(name, value(Type::Str)), (extra, value(Type::Int))]);
        let exact = |exports: &BTreeMap<_, _>| {
            Type::Module(crate::sema::types::Composite::new(super::ModuleType::exact(
                exports.clone(),
            )))
        };
        let open = |exports: &BTreeMap<_, _>| Type::Module(module_type(exports.clone()));

        assert!(exact(&listed).matches_expected(&exact(&listed)));
        assert!(!exact(&with_extra).matches_expected(&exact(&listed)));
        assert!(!open(&listed).matches_expected(&exact(&listed)));
        // The open contract keeps accepting extras from either kind of type.
        assert!(exact(&with_extra).matches_expected(&open(&listed)));
        assert!(open(&with_extra).matches_expected(&open(&listed)));

        let Type::Module(contract) = exact(&listed) else {
            unreachable!()
        };
        let Type::Module(actual) = exact(&with_extra) else {
            unreachable!()
        };
        assert_eq!(
            contract.unmet_by(&actual),
            ["unexpected export `status`: the exact contract does not list it"]
        );
    }

    // A member fits its union and a union fits a wider one, in any order;
    // nothing takes a union back to a member, and containers stay invariant.
    #[test]
    fn union_accepts_members_and_wider_unions_but_never_a_member() {
        let words = Type::Union(vec![Type::Str, Type::Path]);
        let reordered = Type::Union(vec![Type::Path, Type::Str]);
        let wide = Type::Union(vec![Type::Str, Type::Path, Type::Int]);
        let list = |item: &Type| Type::List(Box::new(item.clone()));

        assert!(Type::Str.matches_expected(&words));
        assert!(Type::Path.matches_expected(&words));
        assert!(!Type::Int.matches_expected(&words));
        assert!(!Type::Null.matches_expected(&words));
        assert!(!Type::Any.matches_expected(&words));
        assert!(Type::Any.any_flows_to_concrete(&words));

        assert!(words.matches_expected(&wide));
        assert!(words.matches_expected(&reordered));
        assert!(!wide.matches_expected(&words));
        assert!(!words.matches_expected(&Type::Str));
        assert!(words.matches_expected(&Type::Any));
        assert!(words.matches_expected(&Type::Optional(Box::new(words.clone()))));
        assert!(Type::Null.matches_expected(&Type::Optional(Box::new(words.clone()))));

        assert!(!list(&Type::Str).matches_expected(&list(&words)));
        assert!(!list(&words).matches_expected(&list(&wide)));
        assert!(list(&words).matches_expected(&list(&reordered)));

        assert_eq!(words.union_without(&Type::Str), Some(Type::Path));
        assert_eq!(
            wide.union_without(&Type::Int),
            Some(Type::Union(vec![Type::Str, Type::Path]))
        );
        assert_eq!(words.union_without(&reordered), None);
        assert_eq!(Type::Str.union_without(&Type::Str), None);
        assert_eq!(words.to_string(), "Union[Str, Path]");
        assert_eq!(
            list(&words).annotation_source().as_deref(),
            Some("List[Union[Str, Path]]")
        );
        assert!(words.can_be_argv_item());
        assert!(!Type::Union(vec![Type::Int, Type::Float]).can_be_argv_item());
    }

    #[test]
    fn process_error_accepts_only_its_variants_and_family() {
        SymbolOwner::new().with_current(|| {
            let family = Name::PROCESS_ERROR;
            let variant = Type::ErrorVariant {
                family,
                variant: Name::intern("NotFound"),
            };

            assert!(variant.matches_expected(&Type::ProcessError));
            assert!(Type::ErrorFamily(family).matches_expected(&Type::ProcessError));
            assert!(!Type::ErrorFamily(Name::intern("LocalError"))
                .matches_expected(&Type::ProcessError));
        });
    }

    // Every shape a simplifier would rewrite is an error, and the order the
    // members are written in is the order they are asked in.
    #[test]
    fn union_members_are_validated_and_asked_in_written_order() {
        let optional = Type::Optional(Box::new(Type::Int));
        let nested = Type::Union(vec![Type::Str, Type::Path]);
        let stream = Type::Stream(Box::new(Type::Int));
        for members in [
            vec![Type::Str],
            vec![Type::Str, Type::Str],
            vec![Type::Int, Type::UInt],
            vec![Type::Str, Type::Any],
            vec![Type::Str, Type::Null],
            vec![Type::Str, optional],
            vec![nested, Type::Int],
            vec![Type::Str, stream],
            vec![Type::Error, Type::ProcessError],
        ] {
            assert!(super::union_member_error(&members).is_some(), "{members:?}");
        }
        assert_eq!(super::union_member_error(&[Type::Str, Type::Path]), None);
        assert_eq!(
            super::union_member_error(&[Type::Int, Type::Float, Type::Str]),
            None
        );
        // A recovery member already has its own diagnostic.
        assert_eq!(
            super::union_member_error(&[Type::Invalid, Type::Invalid]),
            None
        );

        let members = [Type::Int, Type::Str, Type::Path];
        let mut asked = Vec::new();
        let chosen = super::first_accepting_union_member(&members, |member| {
            asked.push(member.clone());
            matches!(member, Type::Str | Type::Path)
        });
        assert_eq!(chosen, Some(&Type::Str));
        assert_eq!(asked, [Type::Int, Type::Str]);
    }

    fn proc(effects: Option<Vec<Effect>>) -> ModuleExportType {
        ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
            sig: CallableType {
                params: vec![CallableParamType {
                    name: Name::intern("value"),
                    ty: Type::Str,
                    defaulted: false,
                    rest: false,
                }],
                return_ty: Box::new(Type::Unit),
                effects: CallableEffects::from_clause(effects),
            },
            optional: false,
        }
    }

    fn pure() -> ModuleExportType {
        ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Pure,
            sig: CallableType {
                params: vec![CallableParamType {
                    name: Name::intern("value"),
                    ty: Type::Str,
                    defaulted: false,
                    rest: false,
                }],
                return_ty: Box::new(Type::Unit),
                effects: CallableEffects::unknown(),
            },
            optional: false,
        }
    }

    fn value(ty: Type, optional: bool) -> ModuleExportType {
        ModuleExportType::Value { ty, optional }
    }

    #[test]
    fn empty_module_does_not_satisfy_concrete_contract() {
        let expected = Type::Module(module_type(BTreeMap::from([(
            Name::intern("run"),
            proc(Some(vec![Effect::Error])),
        )])));
        assert!(!Type::Module(module_type(BTreeMap::new())).matches_expected(&expected));
    }

    #[test]
    fn callable_kind_identity_preserves_stream_and_authored_boundaries() {
        for expected_kind in [CallableKind::Pure, CallableKind::Proc, CallableKind::Stream] {
            let signature = CallableType {
                params: Vec::new(), return_ty: Box::new(Type::Int),
                effects: CallableEffects::finite([]),
            };
            let expected = super::TypedCallable { kind: expected_kind, sig: signature.clone() };
            for actual_kind in [CallableKind::Pure, CallableKind::Proc, CallableKind::Stream] {
                assert_eq!(expected.mismatch(actual_kind, &signature, true).is_none(), expected_kind == actual_kind);
                let actual = Type::Callable(crate::sema::types::Composite::new(super::TypedCallable { kind: actual_kind, sig: signature.clone() }));
                assert_eq!(actual.matches_expected(&Type::Function(expected_kind)), expected_kind == actual_kind);
            }
        }
        assert_eq!(Type::Function(CallableKind::Pure).annotation_source().as_deref(), Some("Pure"));
        assert_eq!(Type::Function(CallableKind::Proc).annotation_source().as_deref(), Some("Proc"));
        assert_eq!(Type::Function(CallableKind::Stream).annotation_source(), None);
    }

    #[test]
    fn materialized_callable_layouts_preserve_default_and_rest_guarantees() {
        SymbolOwner::new().with_current(|| {
            let mut signature = CallableType {
                params: vec![CallableParamType { name: Name::intern("items"), ty: Type::List(Box::new(Type::Int)), defaulted: false, rest: true }],
                return_ty: Box::new(Type::Int), effects: super::CallableEffects::finite([]),
            };
            let expected = super::TypedCallable { kind: crate::sema::types::CallableKind::Pure, sig: signature.clone() };
            assert!(expected.mismatch(CallableKind::Pure, &signature, true).is_none());
            signature.params[0].rest = false;
            assert!(expected.mismatch(CallableKind::Pure, &signature, true).unwrap().contains("not a rest parameter"));
            assert!(expected.mismatch(CallableKind::Proc, &expected.sig, true).unwrap().contains("found a proc"));
            signature.params[0].ty = Type::Int;
            signature.params[0].defaulted = true;
            let mut expected = super::TypedCallable { kind: crate::sema::types::CallableKind::Pure, sig: signature.clone() };
            assert!(expected.mismatch(CallableKind::Pure, &signature, true).is_none());
            signature.params[0].defaulted = false;
            assert!(expected.mismatch(CallableKind::Pure, &signature, true).unwrap().contains("has no default"));
            expected.sig.params[0].defaulted = false;
            signature.params[0].defaulted = true;
            assert!(expected.mismatch(CallableKind::Pure, &signature, true).is_none());
        });
    }

    #[test]
    fn callable_effects_must_match_exactly() {
        let expected = Type::Module(module_type(BTreeMap::from([(
            Name::intern("run"),
            proc(Some(vec![Effect::Error])),
        )])));
        let actual = Type::Module(module_type(BTreeMap::from([(
            Name::intern("run"),
            proc(Some(vec![Effect::Error, Effect::Fs])),
        )])));
        assert!(!actual.matches_expected(&expected));
    }

    #[test]
    fn unrestricted_contract_entry_accepts_any_export_effects() {
        let expected = Type::Module(crate::sema::types::Composite::new(super::ModuleType::open(
            BTreeMap::from([(Name::intern("run"), proc(None))]),
        )));
        for effects in [
            None,
            Some(Vec::new()),
            Some(vec![Effect::Fs, Effect::Error]),
        ] {
            let actual = Type::Module(crate::sema::types::Composite::new(super::ModuleType::open(
                BTreeMap::from([(Name::intern("run"), proc(effects.clone()))]),
            )));
            assert!(actual.matches_expected(&expected), "{effects:?}");
        }
        let restricted = Type::Module(crate::sema::types::Composite::new(super::ModuleType::open(
            BTreeMap::from([(Name::intern("run"), proc(Some(vec![Effect::Error])))]),
        )));
        let unrestricted = Type::Module(crate::sema::types::Composite::new(super::ModuleType::open(
            BTreeMap::from([(Name::intern("run"), proc(None))]),
        )));
        assert!(!unrestricted.matches_expected(&restricted));
    }

    #[test]
    fn module_contract_checks_member_kind_and_value_type() {
        let name = Name::intern("run");
        let expected = Type::Module(module_type(BTreeMap::from([(
            name,
            value(Type::Str, false),
        )])));
        assert!(!Type::Module(module_type(BTreeMap::new())).matches_expected(&expected));
        assert!(
            !Type::Module(module_type(BTreeMap::from([(
                name,
                value(Type::Int, false)
            )])))
            .matches_expected(&expected)
        );
        assert!(
            !Type::Module(module_type(BTreeMap::from([(name, proc(None))])))
                .matches_expected(&expected)
        );

        let actual = Type::Module(module_type(BTreeMap::from([
            (name, value(Type::Str, false)),
            (Name::intern("value"), value(Type::Bool, false)),
        ])));
        assert!(actual.matches_expected(&expected));
    }

    #[test]
    fn module_contract_checks_callable_kind_and_signature_invariantly() {
        let name = Name::intern("run");
        let expected = Type::Module(module_type(BTreeMap::from([(
            name,
            proc(Some(vec![Effect::Error])),
        )])));
        assert!(
            !Type::Module(module_type(BTreeMap::from([(name, pure())])))
                .matches_expected(&expected)
        );

        let wrong_count = ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
            sig: CallableType {
                params: Vec::new(),
                return_ty: Box::new(Type::Unit),
                effects: CallableEffects::finite([Effect::Error]),
            },
            optional: false,
        };
        assert!(
            !Type::Module(module_type(BTreeMap::from([(name, wrong_count)])))
                .matches_expected(&expected)
        );

        let wrong_parameter = ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
            sig: CallableType {
                params: vec![CallableParamType {
                    name: Name::intern("value"),
                    ty: Type::Int,
                    defaulted: false,
                    rest: false,
                }],
                return_ty: Box::new(Type::Unit),
                effects: CallableEffects::finite([Effect::Error]),
            },
            optional: false,
        };
        assert!(
            !Type::Module(module_type(BTreeMap::from([(name, wrong_parameter)])))
                .matches_expected(&expected)
        );

        let wrong_return = ModuleExportType::Callable { kind: crate::sema::types::CallableKind::Proc,
            sig: CallableType {
                params: vec![CallableParamType {
                    name: Name::intern("value"),
                    ty: Type::Str,
                    defaulted: false,
                    rest: false,
                }],
                return_ty: Box::new(Type::Str),
                effects: CallableEffects::finite([Effect::Error]),
            },
            optional: false,
        };
        assert!(
            !Type::Module(module_type(BTreeMap::from([(name, wrong_return)])))
                .matches_expected(&expected)
        );
    }

    #[test]
    fn optional_module_export_must_match_when_present() {
        let name = Name::intern("description");
        let expected = Type::Module(module_type(BTreeMap::from([(
            name,
            value(Type::Str, true),
        )])));
        assert!(Type::Module(module_type(BTreeMap::new())).matches_expected(&expected));
        assert!(
            Type::Module(module_type(BTreeMap::from([(
                name,
                value(Type::Str, false)
            )])))
            .matches_expected(&expected)
        );
        assert!(
            !Type::Module(module_type(BTreeMap::from([(
                name,
                value(Type::Int, false)
            )])))
            .matches_expected(&expected)
        );
    }
}
