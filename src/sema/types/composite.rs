use super::{ModuleExportType, ModuleType, Type, TypedCallable};
use crate::symbol::Name;
use smallvec::SmallVec;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

/// A shared composite type payload: record fields, module exports or a typed
/// callable. It caches a summary of the types below it, so repeated searches
/// over the same shared shape stop here. `make_mut` is the only mutable access
/// and drops the cached summary.
pub struct Composite<T>(Arc<Node<T>>);

struct Node<T> {
    value: T,
    summary: OnceLock<TypeSummary>,
    record_flags: OnceLock<RecordFlags>,
}

impl<T: Clone> Clone for Node<T> {
    fn clone(&self) -> Self { Self { value: self.value.clone(), summary: self.summary.clone(), record_flags: self.record_flags.clone() } }
}

impl<T> Composite<T> {
    pub fn new(value: T) -> Self { Self(Arc::new(Node { value, summary: OnceLock::new(), record_flags: OnceLock::new() })) }

    pub fn make_mut(this: &mut Self) -> &mut T where T: Clone {
        let node = Arc::make_mut(&mut this.0);
        node.summary = OnceLock::new();
        node.record_flags = OnceLock::new();
        &mut node.value
    }

    pub fn unwrap_or_clone(this: Self) -> T where T: Clone {
        Arc::unwrap_or_clone(this.0).value
    }

    pub fn ptr_eq(left: &Self, right: &Self) -> bool { Arc::ptr_eq(&left.0, &right.0) }

    pub fn as_ptr(this: &Self) -> *const () { Arc::as_ptr(&this.0).cast() }
}

impl<T> Clone for Composite<T> {
    fn clone(&self) -> Self { Self(Arc::clone(&self.0)) }
}

impl<T> Deref for Composite<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0.value }
}

impl<T: Default> Default for Composite<T> {
    fn default() -> Self { Self::new(T::default()) }
}

impl<T> AsRef<T> for Composite<T> {
    fn as_ref(&self) -> &T { &self.0.value }
}

impl<T> From<T> for Composite<T> {
    fn from(value: T) -> Self { Self::new(value) }
}

impl<T: PartialEq> PartialEq for Composite<T> {
    fn eq(&self, other: &Self) -> bool { Arc::ptr_eq(&self.0, &other.0) || self.0.value == other.0.value }
}

impl<T: Eq> Eq for Composite<T> {}

impl<T: fmt::Debug> fmt::Debug for Composite<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.value.fmt(formatter) }
}

/// What every search over a type's nodes would find. `walk_height` is the
/// deepest node below the type, one level per `Type::for_each_child` step.
/// `resolve_height` counts levels as constraint resolution does, which puts a
/// module's callable export parameters and returns two levels below it.
/// `node_count` is the size of the type expanded as a tree: a shared node
/// contributes its own cached count once per reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TypeSummary {
    pub inference: bool,
    pub scheme_callable: bool,
    /// A module type, even one without a source origin, appears in this shape.
    pub module: bool,
    /// A module type below names the contract it was declared by.
    pub module_contract: bool,
    pub static_module: bool,
    pub walk_height: usize,
    pub resolve_height: usize,
    pub node_count: usize,
}

impl TypeSummary {
    const LEAF: Self = Self { inference: false, scheme_callable: false, module: false, module_contract: false, static_module: false, walk_height: 0, resolve_height: 0, node_count: 1 };

    fn include(&mut self, below: Self, walk: usize, resolve: usize) {
        self.inference |= below.inference;
        self.scheme_callable |= below.scheme_callable;
        self.module |= below.module;
        self.module_contract |= below.module_contract;
        self.static_module |= below.static_module;
        self.walk_height = self.walk_height.max(walk + below.walk_height);
        self.resolve_height = self.resolve_height.max(resolve + below.resolve_height);
        self.node_count = self.node_count.saturating_add(below.node_count);
    }
}

impl Type {
    /// The summary of this type, computed once per shared composite node.
    pub(crate) fn summary(&self) -> TypeSummary {
        if let Some(cell) = summary_cell(self) {
            if let Some(summary) = cell.get() { return *summary; }
            complete(vec![self]);
            return *cell.get().expect("completed composite summary");
        }
        match self {
            Self::Inference(_) => TypeSummary { inference: true, ..TypeSummary::LEAF },
            Self::SchemeCallable(_) => TypeSummary { scheme_callable: true, ..TypeSummary::LEAF },
            Self::List(_) | Self::Stream(_) | Self::Set(_) | Self::Optional(_) | Self::Map(_, _) | Self::Result(_, _)
            | Self::Union(_) | Self::Validated(_) => {
                let mut uncached = Vec::new();
                local_summary(self, &mut uncached).unwrap_or_else(|| {
                    complete(uncached);
                    local_summary(self, &mut Vec::new()).expect("nested composite summaries are complete")
                })
            }
            _ => TypeSummary::LEAF,
        }
    }

    /// The summary of a shared composite node; `None` for every other type.
    pub(crate) fn shared_summary(&self) -> Option<TypeSummary> {
        summary_cell(self).is_some().then(|| self.summary())
    }
}

fn summary_cell(ty: &Type) -> Option<&OnceLock<TypeSummary>> {
    match ty {
        Type::Record(fields) => Some(&fields.0.summary),
        Type::Module(module) => Some(&module.0.summary),
        Type::Callable(callable) => Some(&callable.0.summary),
        _ => None,
    }
}

fn complete(mut pending: Vec<&Type>) {
    let mut uncached = Vec::new();
    while let Some(&ty) = pending.last() {
        let Some(cell) = summary_cell(ty).filter(|cell| cell.get().is_none()) else { pending.pop(); continue; };
        uncached.clear();
        match local_summary(ty, &mut uncached) {
            Some(summary) => {
                let _ = cell.set(summary);
                pending.pop();
            }
            None => pending.append(&mut uncached),
        }
    }
}

fn local_summary<'a>(root: &'a Type, uncached: &mut Vec<&'a Type>) -> Option<TypeSummary> {
    let mut summary = TypeSummary { node_count: 0, ..TypeSummary::LEAF };
    let mut stack: SummaryStack<'a> = SmallVec::new();
    visit_node(root, 0, 0, &mut summary, &mut stack);
    while let Some((ty, walk, resolve)) = stack.pop() {
        match summary_cell(ty) {
            Some(cell) => match cell.get() {
                Some(below) => summary.include(*below, walk, resolve),
                None => uncached.push(ty),
            },
            None => visit_node(ty, walk, resolve, &mut summary, &mut stack),
        }
    }
    uncached.is_empty().then_some(summary)
}

type SummaryStack<'a> = SmallVec<[(&'a Type, usize, usize); 16]>;

fn visit_node<'a>(
    ty: &'a Type,
    walk: usize,
    resolve: usize,
    summary: &mut TypeSummary,
    stack: &mut SummaryStack<'a>,
) {
    summary.walk_height = summary.walk_height.max(walk);
    summary.resolve_height = summary.resolve_height.max(resolve);
    summary.node_count = summary.node_count.saturating_add(1);
    match ty {
        Type::Inference(_) => summary.inference = true,
        Type::SchemeCallable(_) => summary.scheme_callable = true,
        Type::Callable(callable) => summary.inference |= callable.sig.effects.has_inference(),
        Type::Module(module) => {
            summary.module = true;
            summary.module_contract |= matches!(module.origin, super::ModuleOrigin::Contract(_));
            summary.static_module |= !module.origin.static_keys().is_empty();
            for export in module.values() {
                match export {
                    ModuleExportType::Value { ty, .. } => stack.push((ty, walk + 1, resolve + 1)),
                    ModuleExportType::Callable { sig, .. } => {
                        summary.inference |= sig.effects.has_inference();
                        for parameter in &sig.params { stack.push((&parameter.ty, walk + 1, resolve + 2)); }
                        stack.push((&sig.return_ty, walk + 1, resolve + 2));
                    }
                    ModuleExportType::GenericCallable { .. } => {}
                }
            }
            return;
        }
        _ => {}
    }
    ty.for_each_child(|child| stack.push((child, walk + 1, resolve + 1)));
}

/// What searches over a record's shared field table would find. Cached on
/// the shared node so repeated verification walks stop at the field map.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct RecordFlags {
    pub unsigned_constraint: bool,
    pub typed_callable: bool,
    pub module_callable_export: bool,
    pub recovery: bool,
    pub any: bool,
    pub validated: bool,
}

impl Composite<BTreeMap<Name, Type>> {
    pub(crate) fn record_flags(&self) -> RecordFlags {
        *self.0.record_flags.get_or_init(|| {
            let fields = &self.0.value;
            RecordFlags {
                unsigned_constraint: fields.values().any(Type::has_unsigned_constraint),
                typed_callable: fields.values().any(Type::contains_typed_callable),
                module_callable_export: fields.values().any(Type::reaches_module_callable_export),
                recovery: fields.values().any(Type::contains_recovery),
                any: fields.values().any(Type::contains_any),
                validated: fields.values().any(Type::holds_validated),
            }
        })
    }
}

pub type RecordFields = Composite<BTreeMap<Name, Type>>;
pub type SharedModule = Composite<ModuleType>;
pub type SharedCallable = Composite<TypedCallable>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sema::constraints::TypeVariableId;
    use crate::sema::types::{CallableEffects, CallableKind, CallableParamType, CallableType};
    use crate::symbol::SymbolOwner;

    fn record(fields: Vec<(&str, Type)>) -> Type {
        Type::Record(Composite::new(fields.into_iter().map(|(name, ty)| (Name::intern(name), ty)).collect()))
    }

    fn variable() -> Type { Type::Inference(TypeVariableId::from_image_raw(3)) }

    #[test]
    fn summary_reports_inference_and_heights_through_wrappers() {
        SymbolOwner::new().with_current(|| {
            let plain = record(vec![("a", Type::List(Box::new(Type::Int)))]);
            assert_eq!(plain.summary(), TypeSummary { inference: false, scheme_callable: false, module: false, module_contract: false, static_module: false, walk_height: 2, resolve_height: 2, node_count: 3 });
            let nested = Type::Optional(Box::new(record(vec![("a", record(vec![("b", variable())]))])));
            assert_eq!(nested.summary(), TypeSummary { inference: true, scheme_callable: false, module: false, module_contract: false, static_module: false, walk_height: 3, resolve_height: 3, node_count: 4 });
        });
    }

    #[test]
    fn module_callable_exports_sit_two_resolution_levels_down() {
        SymbolOwner::new().with_current(|| {
            let sig = CallableType {
                params: vec![CallableParamType { name: Name::intern("p"), ty: Type::List(Box::new(Type::Int)), defaulted: false, rest: false }],
                return_ty: Box::new(Type::Unit),
                effects: CallableEffects::finite([]),
            };
            let module = Type::Module(Composite::new(ModuleType::open(BTreeMap::from([
                (Name::intern("f"), ModuleExportType::Callable { kind: CallableKind::Pure, sig, optional: false }),
                (Name::intern("v"), ModuleExportType::Value { ty: Type::Int, optional: false }),
            ]))));
            let summary = module.summary();
            assert_eq!((summary.walk_height, summary.resolve_height), (2, 3));
        });
    }

    #[test]
    fn record_flags_cache_nested_records_and_follow_mutation() {
        SymbolOwner::new().with_current(|| {
            let nested = record(vec![("inner", record(vec![("u", Type::UInt)]))]);
            assert!(nested.has_unsigned_constraint());
            assert!(nested.summary().node_count >= 2);
            let mut ty = record(vec![("a", Type::Int)]);
            let shared = ty.clone();
            assert!(!ty.has_unsigned_constraint());
            assert!(!ty.contains_typed_callable());
            let Type::Record(fields) = &mut ty else { unreachable!() };
            Composite::make_mut(fields).insert(Name::intern("b"), Type::UInt);
            assert!(ty.has_unsigned_constraint());
            assert!(!shared.has_unsigned_constraint());
            let callable = Type::Callable(Composite::new(TypedCallable {
                kind: CallableKind::Pure,
                sig: CallableType { params: Vec::new(), return_ty: Box::new(Type::Unit), effects: CallableEffects::finite([]) },
            }));
            let Type::Record(fields) = &mut ty else { unreachable!() };
            Composite::make_mut(fields).insert(Name::intern("c"), callable);
            assert!(ty.contains_typed_callable());
            assert!(!shared.contains_typed_callable());
        });
    }

    #[test]
    fn summary_follows_mutation() {
        SymbolOwner::new().with_current(|| {
            let mut ty = record(vec![("a", Type::Int)]);
            let shared = ty.clone();
            assert!(!ty.summary().inference);
            let Type::Record(fields) = &mut ty else { unreachable!() };
            Composite::make_mut(fields).insert(Name::intern("b"), variable());
            assert!(ty.summary().inference);
            assert!(!shared.summary().inference);
        });
    }

    #[test]
    fn summary_of_a_shared_diamond_chain_is_linear() {
        SymbolOwner::new().with_current(|| {
            let mut ty = Type::Int;
            for _ in 0..200 { ty = record(vec![("left", ty.clone()), ("right", ty)]); }
            let summary = ty.summary();
            assert_eq!(summary.walk_height, 200);
            assert_eq!(summary.node_count, usize::MAX);
            assert!(!summary.inference);
        });
    }

    #[test]
    fn summary_walks_deep_chains_without_recursion() {
        SymbolOwner::new().with_current(|| {
            let mut ty = Type::Int;
            for _ in 0..100_000 { ty = record(vec![("next", ty)]); }
            let summary = ty.summary();
            assert_eq!(summary.walk_height, 100_000);
            assert_eq!(summary.node_count, 100_001);
            while let Type::Record(fields) = ty {
                let mut fields = Composite::unwrap_or_clone(fields);
                ty = fields.pop_first().map_or(Type::Int, |(_, next)| next);
            }
        });
    }
}
