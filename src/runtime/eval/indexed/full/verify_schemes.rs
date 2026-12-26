use crate::sema::types::Composite;
use crate::runtime::eval::indexed::full::decode::ValueCheckView;
mod producers;
mod constructors;
mod body;
mod effects;
mod guards;
mod guard_calls;
pub(super) use guard_calls::{resolve as resolve_guard_call, ResolvedGuardCall};
pub(super) use guard_calls::source_target as guard_call_source_target;
mod applications;
mod operations;
mod methods;
mod wrappers;
mod references;
mod materializations;
mod commands;
mod driver_bindings;
pub(super) use effects::ScopedEffectProof;
pub(super) use producers::ProducerContexts;
pub(super) use producers::{GroundProducerIndex, ProducerPrefixContext};

use super::schema::{self, FullSchemeTypeTag, FullSchemeValidationTag};
use super::schemes::{
    FullCallableContract, FullScheme, FullSchemeBodyFactKind, FullSchemeId,
    FullSchemeRowParameter, FullSchemeTypeParameter, FullTypeArgument, SchemeTypeId,
};
use super::{
    driver_owner, FullDecoder, FullFunction, FullStore, FullTag, IrBlockId, IrFunctionId, IrRange,
    IrVerifyError, TypeId, IR_NONE,
};
use super::super::semantic::TypeMaterializationBudget;
use crate::sema::types::{Type, merge_list_literal_item_ty};
use crate::sema::effects::{EffectContract, EffectPredicate};
use crate::sema::schemes::{SchemeEffectParameterId, ValueConversion, ValueConversionSet};
use crate::sema::schemes::{CallableMonotype, SchemeParameter, SchemeRowParameterId, SchemeRowTail, SchemeType, SchemeTypeParameterId};
use crate::sema::validated::{IntRange, ValidatedType, Validation};
use crate::symbol::Name;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

#[cfg(test)]
mod scalar_predicate_tests;
mod scheme_values;

const SCHEME_TYPE_WORK_PER_NODE: usize = 8;
const SCHEME_TYPE_WORK_BASE: usize = 128;
const PRODUCER_WORK_PER_INSTRUCTION: usize = 32;
const SEMANTIC_TYPE_WORK_PER_INSTRUCTION: usize = 8;

#[derive(Clone)]
pub(super) struct SchemeScope {
    applications: IrRange,
    operations: IrRange,
    methods: IrRange,
    wrappers: IrRange,
    guard_calls: IrRange,
    bindings: Arc<SchemeBinders>,
    guards: guards::GuardScopes,
    active_guard: Option<crate::sema::guarded_requirements::GuardScopeId>,
}

#[derive(Clone, Default)]
pub(super) struct SchemeBinders {
    type_parameters: Vec<FullSchemeTypeParameter>,
    row_parameters: Vec<FullSchemeRowParameter>,
    type_binders: BTreeMap<u32, usize>,
    row_binders: BTreeMap<u32, usize>,
    row_lacks: Vec<BTreeSet<Name>>,
    effects: effects::EffectScope,
}

impl std::ops::Deref for SchemeScope {
    type Target = SchemeBinders;
    fn deref(&self) -> &Self::Target { &self.bindings }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct CallSubstitution {
    owner: Option<FullSchemeId>,
    pub(super) types: Vec<Type>,
    pub(super) rows: Vec<BTreeMap<Name, Type>>,
    pub(super) effects: Vec<EffectContract<SchemeEffectParameterId>>,
    origin: CallSubstitutionOrigin,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
enum CallSubstitutionOrigin {
    #[default]
    Root,
    Guard { scope: crate::sema::guarded_requirements::GuardScopeId, pack: guards::BinderPack, parent: Arc<CallSubstitution> },
}

impl CallSubstitution {
    pub(super) fn rekey_prepared_scope(&self, store: &FullStore, mapping: super::scheme_values::NamespaceCorrespondence,
        scope: Option<crate::sema::guarded_requirements::GuardScopeId>, parent: Option<Arc<CallSubstitution>>, budget: &mut SchemeInstantiationBudget,
    ) -> Result<Self, IrVerifyError> {
        let invalid = || IrVerifyError::new("scheme callable prepared scope has another owner or parent");
        if !self.owns_prepared_scope(mapping.canonical, scope) { return Err(invalid()); }
        let source = store.scheme(mapping.canonical)?;
        let actual = store.scheme(mapping.actual)?;
        let pack = |scheme: &FullScheme, scope: Option<crate::sema::guarded_requirements::GuardScopeId>| -> Result<(guards::BinderPack, Option<crate::sema::guarded_requirements::GuardScopeId>), IrVerifyError> {
            if let Some(scope) = scope {
                let rows = bounded(scheme.guards, &store.scheme_guards, "prepared correspondence guards are invalid")?;
                let guard = rows.get(scope.index()).filter(|guard| guard.id == scope.raw()).ok_or_else(invalid)?;
                let starts = guard.binding_starts.map(|start| start as usize);
                let parent = if guard.parent == IR_NONE { None } else { Some(crate::sema::guarded_requirements::GuardScopeId::from_index(guard.parent as usize).map_err(|_| invalid())?) };
                Ok((guards::BinderPack { types: starts[0]..starts[0] + guard.type_parameters.len as usize, rows: starts[1]..starts[1] + guard.row_parameters.len as usize, effects: starts[2]..starts[2] + guard.effect_parameters.len as usize }, parent))
            } else {
                Ok((guards::BinderPack { types: 0..scheme.type_parameters.len as usize, rows: 0..scheme.row_parameters.len as usize, effects: 0..scheme.effect_parameters.len as usize }, None))
            }
        };
        let (source_pack, source_parent) = pack(source, scope)?;
        let (actual_pack, actual_parent) = pack(actual, scope)?;
        let origin = match (&self.origin, scope, parent) {
            (CallSubstitutionOrigin::Root, None, None) => CallSubstitutionOrigin::Root,
            (CallSubstitutionOrigin::Guard { scope: old, parent: old_parent, pack, .. }, Some(scope), Some(parent))
                if *old == scope && *pack == source_pack
                    && old_parent.owns_prepared_scope(mapping.canonical, source_parent)
                    && parent.owns_prepared_scope(mapping.actual, actual_parent) => CallSubstitutionOrigin::Guard { scope, pack: actual_pack.clone(), parent },
            _ => return Err(invalid()),
        };
        budget.charge(self.types.len() + self.rows.len() + self.effects.len())?;
        for ty in &self.types { budget.charge_clone(ty)?; }
        for row in &self.rows { budget.charge(row.len())?; for ty in row.values() { budget.charge_clone(ty)?; } }
        for effects in &self.effects { if let EffectContract::Known(expression) = effects { budget.charge(expression.variables().count())?; } }
        let types = super::scheme_values::reorder_scoped_binders(store, mapping.types, source_pack.types, actual_pack.types, self.types.clone(), budget)?;
        let rows = super::scheme_values::reorder_scoped_binders(store, mapping.rows, source_pack.rows, actual_pack.rows, self.rows.clone(), budget)?;
        let effects = super::scheme_values::reorder_scoped_binders(store, mapping.effects, source_pack.effects, actual_pack.effects, self.effects.clone(), budget)?;
        Ok(Self { owner: Some(mapping.actual), origin, types, rows, effects })
    }

    pub(super) fn transport_prepared_scope(&self, store: &FullStore, source: FullSchemeId, target: FullSchemeId, scope: crate::sema::guarded_requirements::GuardScopeId,
        source_parent: &CallSubstitution, parent: Arc<CallSubstitution>, budget: &mut SchemeInstantiationBudget,
    ) -> Result<Self, IrVerifyError> {
        let invalid = || IrVerifyError::new("component guard packet has another owner, parent or shape");
        if !self.owns_prepared_scope(source, Some(scope)) || !self.inherits_prepared_parent(source_parent) { return Err(invalid()); }
        let guard = *bounded(store.scheme(target)?.guards, &store.scheme_guards, "component guard range is invalid")?.get(scope.index()).filter(|guard| guard.id == scope.raw()).ok_or_else(invalid)?;
        let parent_scope = if guard.parent == IR_NONE { None } else { Some(crate::sema::guarded_requirements::GuardScopeId::from_index(guard.parent as usize).map_err(|_| invalid())?) };
        if !parent.owns_prepared_scope(target, parent_scope) { return Err(invalid()); }
        let starts = guard.binding_starts.map(|start| start as usize);
        let pack = guards::BinderPack { types: starts[0]..starts[0] + guard.type_parameters.len as usize, rows: starts[1]..starts[1] + guard.row_parameters.len as usize, effects: starts[2]..starts[2] + guard.effect_parameters.len as usize };
        if pack.types.len() != self.types.len() || pack.rows.len() != self.rows.len() || pack.effects.len() != self.effects.len() { return Err(invalid()); }
        budget.charge(self.types.len() + self.rows.len() + self.effects.len())?;
        for ty in &self.types { budget.charge_clone(ty)?; }
        for row in &self.rows { budget.charge(row.len())?; for ty in row.values() { budget.charge_clone(ty)?; } }
        Ok(Self { owner: Some(target), origin: CallSubstitutionOrigin::Guard { scope, pack, parent }, types: self.types.clone(), rows: self.rows.clone(), effects: self.effects.clone() })
    }

    pub(super) fn type_argument(&self, ordinal: usize) -> Option<&Type> {
        match &self.origin {
            CallSubstitutionOrigin::Root => self.types.get(ordinal),
            CallSubstitutionOrigin::Guard { pack, parent, .. } => if pack.types.contains(&ordinal) {
                self.types.get(ordinal - pack.types.start)
            } else { parent.type_argument(ordinal) },
        }
    }

    pub(super) fn owns_prepared_scope(&self, owner: FullSchemeId, scope: Option<crate::sema::guarded_requirements::GuardScopeId>) -> bool {
        self.owner == Some(owner) && match (&self.origin, scope) {
            (CallSubstitutionOrigin::Root, None) => true,
            (CallSubstitutionOrigin::Guard { scope: actual, .. }, Some(expected)) => *actual == expected,
            _ => false,
        }
    }

    pub(super) fn prepared_owner(&self) -> Option<FullSchemeId> { self.owner }

    pub(super) fn prepared_guard(&self) -> Option<crate::sema::guarded_requirements::GuardScopeId> {
        match self.origin { CallSubstitutionOrigin::Root => None, CallSubstitutionOrigin::Guard { scope, .. } => Some(scope) }
    }

    pub(super) fn inherits_prepared_parent(&self, expected: &CallSubstitution) -> bool {
        match &self.origin { CallSubstitutionOrigin::Guard { parent, .. } => parent.as_ref() == expected, CallSubstitutionOrigin::Root => false }
    }

    fn row_argument(&self, ordinal: usize) -> Option<&BTreeMap<Name, Type>> {
        match &self.origin {
            CallSubstitutionOrigin::Root => self.rows.get(ordinal),
            CallSubstitutionOrigin::Guard { pack, parent, .. } => if pack.rows.contains(&ordinal) {
                self.rows.get(ordinal - pack.rows.start)
            } else { parent.row_argument(ordinal) },
        }
    }

    fn effect_argument(&self, ordinal: usize) -> Option<&EffectContract<SchemeEffectParameterId>> {
        match &self.origin {
            CallSubstitutionOrigin::Root => self.effects.get(ordinal),
            CallSubstitutionOrigin::Guard { pack, parent, .. } => if pack.effects.contains(&ordinal) {
                self.effects.get(ordinal - pack.effects.start)
            } else { parent.effect_argument(ordinal) },
        }
    }
}

#[derive(Clone)]
struct SchemeRowSubstitution {
    fields: BTreeMap<Name, SchemeType>,
    tail: SchemeRowTail,
}

struct SymbolicCallSubstitution {
    types: Vec<SchemeType>,
    rows: Vec<SchemeRowSubstitution>,
    effects: Vec<EffectContract<SchemeEffectParameterId>>,
}

impl SymbolicCallSubstitution {
    fn is_identity(&self, scope: &SchemeScope) -> bool {
        self.types.iter().zip(&scope.type_parameters).all(|(ty, parameter)| matches!(ty, SchemeType::Parameter(id) if id.0 == parameter.id))
            && self.rows.iter().zip(&scope.row_parameters).all(|(row, parameter)| row.fields.is_empty() && matches!(row.tail, SchemeRowTail::Parameter(id) if id.0 == parameter.id))
            && self.effects.iter().zip(&scope.effects.parameters).all(|(effect, parameter)| *effect == EffectContract::variable(SchemeEffectParameterId(parameter.id)))
    }
}

enum SchemeTypeExpectation {
    Encoded(SchemeTypeId),
    Ground(Type),
}

enum CheckedArgumentType {
    Known(Type),
    ListItems(Vec<Type>),
    EmptyList(Option<Type>),
    EmptyMap,
}

#[derive(Clone, Default)]
struct SchemeBinderEvidence {
    types: BTreeSet<usize>,
    rows: BTreeSet<usize>,
}

pub(super) struct SchemeInstantiationBudget {
    remaining: usize,
    semantic_types: TypeMaterializationBudget,
}

impl SchemeInstantiationBudget {
    pub(super) fn new(store: &FullStore) -> Self {
        Self {
            remaining: scheme_type_work_limit(store)
                .saturating_add(store.tags.len().saturating_mul(PRODUCER_WORK_PER_INSTRUCTION))
                .saturating_add(store.extra.len())
                .saturating_add(store.semantic.type_count().saturating_mul(crate::sema::constraints::MAX_TYPE_SIZE)),
            semantic_types: TypeMaterializationBudget::with_limit(
                crate::sema::constraints::MAX_TYPE_SIZE
                    .saturating_mul(store.semantic.type_count().max(1))
                    .saturating_add(store.tags.len().saturating_mul(SEMANTIC_TYPE_WORK_PER_INSTRUCTION)),
            ),
        }
    }

    pub(super) fn for_prepared_constants(store: &FullStore, verified_work: usize) -> Self {
        let mut budget = Self::new(store);
        budget.remaining = budget.remaining.saturating_add(verified_work.saturating_mul(SCHEME_TYPE_WORK_PER_NODE));
        budget
    }

    pub(super) fn charge(&mut self, amount: usize) -> Result<(), IrVerifyError> {
        self.remaining = self
            .remaining
            .checked_sub(amount)
            .ok_or_else(|| IrVerifyError::new("generic call type materialization exceeds its work bound"))?;
        Ok(())
    }

    pub(super) fn charge_clone(&mut self, ty: &Type) -> Result<(), IrVerifyError> {
        Self::charge_clone_with(ty, &mut |amount| self.charge(amount))
    }

    fn charge_clone_with(ty: &Type, charge: &mut dyn FnMut(usize) -> Result<(), IrVerifyError>) -> Result<(), IrVerifyError> {
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            charge(1)?;
            match ty {
                Type::List(inner)
                | Type::Stream(inner)
                | Type::Set(inner)
                | Type::Optional(inner) => pending.push(inner),
                Type::Map(key, value) | Type::Result(key, value) => {
                    pending.push(key);
                    pending.push(value);
                }
                Type::Union(members) => pending.extend(members),
                Type::Validated(validated) => pending.push(validated.base()),
                _ => {}
            }
        }
        Ok(())
    }

    fn charge_scheme_clone(&mut self, ty: &SchemeType) -> Result<(), IrVerifyError> {
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            self.charge(1)?;
            match ty {
                SchemeType::Ground(ty) => self.charge_clone(ty)?,
                SchemeType::SchemeCallable(_) | SchemeType::Parameter(_) => {}
                SchemeType::Callable { monotype, effects, .. } => {
                    if let crate::sema::effects::EffectContract::Known(expression) = effects { self.charge(expression.variables().count())?; }
                    pending.push(monotype.return_type());
                    pending.extend(monotype.params().iter().map(|parameter| &parameter.ty));
                }
                SchemeType::List(inner)
                | SchemeType::Stream(inner)
                | SchemeType::Set(inner)
                | SchemeType::Optional(inner)
                | SchemeType::Validated(_, inner) => pending.push(inner),
                SchemeType::Map(key, value) | SchemeType::Result(key, value) => {
                    pending.push(key);
                    pending.push(value);
                }
                SchemeType::Record { fields, .. } => pending.extend(fields.values()),
                SchemeType::Union(members) => pending.extend(members),
            }
        }
        Ok(())
    }
}

struct SchemaCoverage {
    expectations: Vec<bool>,
    instances: Vec<bool>,
    arguments: Vec<bool>,
    children: Vec<bool>,
}

struct VerifiedInvocationEffects {
    contract: EffectContract<SchemeEffectParameterId>,
    predicates: Vec<EffectPredicate<SchemeEffectParameterId>>,
}

pub(super) struct VerifiedSchemeScopes {
    scopes: Vec<Option<SchemeScope>>,
    invocations: Vec<Option<VerifiedInvocationEffects>>,
    constructor_parameters: BTreeMap<u32, Vec<bool>>,
}

impl VerifiedSchemeScopes {
    pub(super) fn get(&self, id: FullSchemeId) -> Result<&SchemeScope, IrVerifyError> {
        self.scopes.get(id.index()).and_then(Option::as_ref)
            .ok_or_else(|| IrVerifyError::new("generic callable has no verified binder scope"))
    }

    #[cfg(test)]
    pub(super) fn temporary_payload_bytes(&self) -> usize {
        use std::mem::size_of;
        size_of::<Self>() + self.scopes.capacity() * size_of::<Option<SchemeScope>>()
            + self.scopes.iter().flatten().map(|scope| {
                size_of::<SchemeBinders>() + 2 * size_of::<usize>() + scope.guards.retained_bytes()
                    + scope.type_parameters.capacity() * size_of::<FullSchemeTypeParameter>()
                    + scope.row_parameters.capacity() * size_of::<FullSchemeRowParameter>()
                    + (scope.type_binders.len() + scope.row_binders.len() + scope.effects.binders.len()) * size_of::<(u32, usize)>()
                    + scope.row_lacks.capacity() * size_of::<BTreeSet<Name>>()
                    + scope.row_lacks.iter().map(|lacks| lacks.len() * size_of::<Name>()).sum::<usize>()
                    + scope.effects.parameters.capacity() * size_of::<super::schemes::FullEffectParameter>()
            }).sum::<usize>()
            + self.constructor_parameters.len() * size_of::<(u32, Vec<bool>)>()
            + self.constructor_parameters.values().map(|parameters| parameters.capacity() * size_of::<bool>()).sum::<usize>()
            + self.invocations.capacity() * size_of::<Option<VerifiedInvocationEffects>>()
            + self.invocations.iter().flatten().map(|invocation| {
                invocation.contract.retained_bytes().saturating_sub(size_of::<EffectContract<SchemeEffectParameterId>>())
                    + invocation.predicates.capacity() * size_of::<EffectPredicate<SchemeEffectParameterId>>()
                    + invocation.predicates.iter().flat_map(EffectPredicate::contracts)
                        .map(|contract| contract.retained_bytes().saturating_sub(size_of::<EffectContract<SchemeEffectParameterId>>())).sum::<usize>()
            }).sum::<usize>()
    }
}

pub(super) fn prepare_tables(store: &FullStore) -> Result<VerifiedSchemeScopes, IrVerifyError> {
    let mut effects = effects::EffectCoverage::new(store);
    let scopes = verify_function_schemes(store, &mut effects)?;
    let constructor_parameters = verify_scheme_tables(store, &scopes, &mut effects)?;
    effects.finish(&scopes)?;
    let mut budget = SchemeInstantiationBudget::new(store);
    budget.charge(scopes.len())?;
    let mut invocations = Vec::with_capacity(scopes.len());
    for (index, scope) in scopes.iter().enumerate() {
        let invocation = if let Some(scope) = scope {
            let scheme = &store.schemes[index];
            let contract = effects::decode_contract(store, scope, scheme.effects, &mut budget)?;
            budget.charge(scheme.effect_predicates.len as usize)?;
            let mut predicates = Vec::new();
            for predicate in bounded(scheme.effect_predicates, &store.scheme_effect_predicates, "scheme effect predicate range is invalid")? {
                predicates.push(effects::decode_predicate(store, scope, *predicate, &mut budget)?);
            }
            Some(VerifiedInvocationEffects { contract, predicates })
        } else { None };
        invocations.push(invocation);
    }
    Ok(VerifiedSchemeScopes { scopes, invocations, constructor_parameters })
}

pub(super) fn verify<'a>(store: &'a FullStore, producer_index: &'a GroundProducerIndex, contexts: producers::ProducerContexts<'a>, function_signatures: &Rc<super::FunctionSignatureIndex>, tables: &'a super::VerificationTables<'a>) -> Result<Vec<(u32, super::ExecutableOwner, Arc<Type>)>, IrVerifyError> {
    let scopes = &producer_index.scheme_scopes(store)?.scopes;
    scheme_values::verify_relationships(store, scopes)?;
    let mut requests = verify_scheme_body_facts(store, scopes, producer_index, function_signatures)?;
    let mut proof = producers::ProducerProof::new(store, producer_index, contexts, std::mem::take(&mut requests.applications), Some(tables));
    verify_call_instantiations(store, scopes, &mut requests, function_signatures, &mut proof)?;
    producers::verify(proof, requests)
}

fn verify_function_schemes(store: &FullStore, effects: &mut effects::EffectCoverage) -> Result<Vec<Option<SchemeScope>>, IrVerifyError> {
    let mut scheme_owners = vec![None; store.schemes.len()];
    let mut scopes = (0..store.schemes.len()).map(|_| None).collect::<Vec<_>>();
    let mut type_parameter_coverage = vec![false; store.scheme_type_parameters.len()];
    let mut row_parameter_coverage = vec![false; store.scheme_row_parameters.len()];
    let mut row_lacks_coverage = vec![false; store.scheme_row_lacks.len()];
    let mut parameter_coverage = vec![false; store.scheme_params.len()];
    let mut body_fact_coverage = vec![false; store.scheme_body_facts.len()];
    let mut operation_coverage = vec![false; store.scheme_operations.len()];
    let mut method_coverage = vec![false; store.scheme_methods.len()];
    let mut method_slot_coverage = vec![false; store.scheme_method_slots.len()];
    let mut method_argument_coverage = vec![false; store.scheme_method_arguments.len()];
    let mut wrapper_coverage = wrappers::Coverage::new(store);
    let mut guard_coverage = vec![false; store.scheme_guards.len()];
    let mut guard_read_coverage = vec![false; store.scheme_guard_reads.len()];
    let mut guard_call_coverage = vec![false; store.scheme_guard_calls.len()];

    for (function_index, function) in store.functions.iter().enumerate() {
        crate::runtime::process::preparation_checkpoint();
        let FullCallableContract::Scheme(scheme_id) = function.contract else {
            continue;
        };
        let scheme_index = scheme_id.index();
        let Some(owner) = scheme_owners.get_mut(scheme_index) else {
            return Err(IrVerifyError::new("full function scheme id is out of bounds"));
        };
        if owner.replace(function_index).is_some() {
            return Err(IrVerifyError::new("full scheme belongs to multiple functions"));
        }
        let scheme = store.scheme(scheme_id)?;
        if scheme.reserved != [0; 3]
            || match scheme.callable_kind {
                crate::sema::types::CallableKind::Pure => store.function_metadata[function_index].flags & 1 != 0 || scheme.inferred_effects || scheme.effects.direct.len != 0 || scheme.effects.terms.len != 0,
                crate::sema::types::CallableKind::Proc => store.function_metadata[function_index].flags & 1 == 0 || !scheme.effects.known,
                crate::sema::types::CallableKind::Stream => store.function_metadata[function_index].flags & 1 != 0 || !scheme.effects.known,
            }
        {
            return Err(IrVerifyError::new("generic function contract is invalid"));
        }
        if !scheme.is_quantified(store)? {
            return Err(IrVerifyError::new("generic function contract quantifies nothing"));
        }
        let mut type_parameters = mark_range(
            scheme.type_parameters,
            &store.scheme_type_parameters,
            &mut type_parameter_coverage,
            "scheme type parameter range is invalid or overlaps",
        )?
        .to_vec();
        let mut row_parameters = mark_range(
            scheme.row_parameters,
            &store.scheme_row_parameters,
            &mut row_parameter_coverage,
            "scheme row parameter range is invalid or overlaps",
        )?
        .to_vec();
        for parameter in &row_parameters {
            mark_range(
                parameter.lacks,
                &store.scheme_row_lacks,
                &mut row_lacks_coverage,
                "scheme row lacks range is invalid or overlaps",
            )?;
        }
        let params = mark_range(
            scheme.params,
            &store.scheme_params,
            &mut parameter_coverage,
            "scheme parameter range is invalid or overlaps",
        )?
        .to_vec();
        let _facts = mark_range(
            scheme.body_facts,
            &store.scheme_body_facts,
            &mut body_fact_coverage,
            "scheme body fact range is invalid or overlaps",
        )?;
        if !scheme.effects.known && scheme.effects.direct.len != 0 {
            return Err(IrVerifyError::new("generic scheme has effects without an effect clause"));
        }
        let function_params = bounded(function.params, &store.params, "function parameter range is invalid")?;
        if params.len() != function_params.len() {
            return Err(IrVerifyError::new("generic scheme parameters do not match the function"));
        }
        for (index, (function_param, scheme_param)) in
            function_params.iter().zip(&params).enumerate()
        {
            if function_param.reserved != [0; 3] {
                return Err(IrVerifyError::new("generic function parameter metadata is invalid"));
            }
            if function_param.flags & 1 != 0 {
                if index + 1 != function_params.len() {
                    return Err(IrVerifyError::new("generic rest parameter is not final"));
                }
                verify_scheme_list_shape(store, scheme_param.ty)?;
            }
        }
        let mut effect_parameters = effects.parameter_rows(store, scheme.effect_parameters)?;
        let root_pack = guards::BinderPack { types: 0..type_parameters.len(), rows: 0..row_parameters.len(), effects: 0..effect_parameters.len() };
        let guard_rows = mark_range(scheme.guards, &store.scheme_guards, &mut guard_coverage, "guard scope range is invalid or overlaps")?;
        let mut guard_packs = Vec::with_capacity(guard_rows.len());
        let instruction_range = store.function_instruction_range(function_index)?;
        for (index, metadata) in guard_rows.iter().enumerate() {
            if metadata.id as usize != index || metadata.parent != IR_NONE && metadata.parent >= metadata.id {
                return Err(IrVerifyError::new("guard scope ancestry is forward or cyclic"));
            }
            let reads = mark_range(metadata.reads, &store.scheme_guard_reads, &mut guard_read_coverage, "guard read range is invalid or overlaps")?;
            if metadata.parent != IR_NONE && guard_rows[metadata.parent as usize].has_body() != metadata.has_body() {
                return Err(IrVerifyError::new("guard scope and its parent disagree about their body"));
            }
            if !metadata.has_body() {
                if metadata.comparison_instruction != IR_NONE || metadata.output.is_some_and(|output| output.instruction != IR_NONE) || reads.iter().any(|read| read.instruction != IR_NONE) || metadata.guard_calls.len != 0 {
                    return Err(IrVerifyError::new("transported guard scope has a body site"));
                }
            } else {
                for instruction in [metadata.source_instruction, metadata.comparison_instruction] {
                    if !instruction_range.contains(&(instruction as usize)) || store.tags[instruction as usize].kind() != schema::InstructionKind::Expr {
                        return Err(IrVerifyError::new("guard source or comparison leaves its callable"));
                    }
                }
                if let Some(output) = metadata.output && (!instruction_range.contains(&(output.instruction as usize)) || store.tags[output.instruction as usize].kind() != schema::InstructionKind::Expr) {
                    return Err(IrVerifyError::new("guard output leaves its callable"));
                }
                for read in reads {
                    if !instruction_range.contains(&(read.instruction as usize)) || store.tags[read.instruction as usize].kind() != schema::InstructionKind::Expr {
                        return Err(IrVerifyError::new("guard read leaves its callable"));
                    }
                }
            }
            let starts = (type_parameters.len(), row_parameters.len(), effect_parameters.len());
            if metadata.binding_starts.map(|start| start as usize) != [starts.0, starts.1, starts.2] { return Err(IrVerifyError::new("guard binding starts disagree with its callable census")); }
            type_parameters.extend_from_slice(mark_range(metadata.type_parameters, &store.scheme_type_parameters, &mut type_parameter_coverage, "guard type parameters are invalid or overlap")?);
            let rows = mark_range(metadata.row_parameters, &store.scheme_row_parameters, &mut row_parameter_coverage, "guard row parameters are invalid or overlap")?;
            for row in rows { mark_range(row.lacks, &store.scheme_row_lacks, &mut row_lacks_coverage, "guard row lacks are invalid or overlap")?; }
            row_parameters.extend_from_slice(rows);
            effect_parameters.extend(effects.parameter_rows(store, metadata.effect_parameters)?);
            guard_packs.push(guards::GuardPack { metadata: *metadata, bindings: guards::BinderPack { types: starts.0..type_parameters.len(), rows: starts.1..row_parameters.len(), effects: starts.2..effect_parameters.len() } });
        }
        let mut scope = make_scope(store, type_parameters, row_parameters, effects::EffectScope::new(effect_parameters)?)?;
        if !guard_packs.is_empty() || scheme.guard_calls.len != 0 {
            let mut memberships = BTreeMap::new();
            for fact in bounded(scheme.body_facts, &store.scheme_body_facts, "guard body facts are invalid")? {
                if let super::schemes::FullSchemeBodyFactValue::GuardScope(id) = fact.value {
                    let id = crate::sema::guarded_requirements::GuardScopeId::from_index(id as usize).map_err(|_| IrVerifyError::new("guard body scope id is invalid"))?;
                    if id.index() >= guard_packs.len() || !guard_packs[id.index()].metadata.has_body() || fact.function.index() != function_index || !instruction_range.contains(&(fact.instruction as usize)) || memberships.insert(fact.instruction as usize, id).is_some() {
                        return Err(IrVerifyError::new("guard body membership has invalid or duplicated ownership"));
                    }
                }
            }
            let mut outputs = BTreeMap::new();
            let mut children = BTreeMap::<_, Vec<_>>::new();
            for pack in &guard_packs {
                let parent = if pack.metadata.parent == IR_NONE { None } else { Some(crate::sema::guarded_requirements::GuardScopeId::from_index(pack.metadata.parent as usize).map_err(|_| IrVerifyError::new("guard parent id is invalid"))?) };
                let id = crate::sema::guarded_requirements::GuardScopeId::from_index(pack.metadata.id as usize).map_err(|_| IrVerifyError::new("guard scope id is invalid"))?;
                if let Some(output) = pack.metadata.output.filter(|_| pack.metadata.has_body()) && (memberships.get(&(output.instruction as usize)).copied() != parent || outputs.insert(output.instruction as usize, id).is_some()) {
                    return Err(IrVerifyError::new("guard output has another parent or duplicate ownership"));
                }
                let children = children.entry(parent).or_default();
                if pack.metadata.binding_ordinal as usize != children.len() { return Err(IrVerifyError::new("guard binding ordinal disagrees with its lexical parent")); }
                children.push(id);
            }
            scope.guards = guards::GuardScopes::Scoped(Arc::new(guards::GuardCensus { owner: scheme_id, root: root_pack, root_applications: scheme.applications, root_operations: scheme.operations, root_methods: scheme.methods, root_wrappers: scheme.wrappers, root_guard_calls: scheme.guard_calls, scopes: guard_packs, memberships, children, outputs }));
        }
        scope.applications = scheme.applications;
        scope.operations = scheme.operations;
        scope.methods = scheme.methods;
        scope.wrappers = scheme.wrappers;
        scope.guard_calls = scheme.guard_calls;
        for active in std::iter::once(None).chain((0..guard_rows.len()).map(|index| Some(crate::sema::guarded_requirements::GuardScopeId::from_index(index).expect("encoded guard index")))) {
            let pack_scope = scope.with_guard(active)?;
            for (ordinal, call) in mark_range(pack_scope.guard_calls, &store.scheme_guard_calls, &mut guard_call_coverage, "guard call range is invalid or overlaps")?.iter().enumerate() {
                if call.function != IrFunctionId::new(function_index).map_err(|_| IrVerifyError::new("guard call owner is invalid"))?.raw()
                    || !instruction_range.contains(&(call.instruction as usize))
                    || scope.at_instruction(call.instruction as usize)?.active_guard != active
                { return Err(IrVerifyError::new("guard call source belongs to another callable or requirement scope")); }
                guard_calls::verify_origin(store, *call, u32::try_from(ordinal).map_err(|_| IrVerifyError::new("guard call ordinal is invalid"))?, &mut SchemeInstantiationBudget::new(store))?;
            }

        mark_range(pack_scope.operations, &store.scheme_operations, &mut operation_coverage, "scheme operation range is invalid or overlaps")?;
        for method in mark_range(pack_scope.methods, &store.scheme_methods, &mut method_coverage, "scheme method range is invalid or overlaps")? {
            if let crate::sema::schemes::MethodRequirementKind::Named(named) = method.kind
                && crate::modules::api_spec().named_method_name(named).is_none()
            { return Err(IrVerifyError::new("scheme method names no registered method")); }
            if let crate::sema::schemes::MethodRequirementKind::Function(function) = method.kind
                && crate::modules::api_spec().overloaded_function_name(function).is_none()
            { return Err(IrVerifyError::new("scheme method names no overloaded registry function")); }
            let slots = mark_range(method.argument_slots, &store.scheme_method_slots, &mut method_slot_coverage, "scheme method argument slot range is invalid or overlaps")?;
            let arguments = mark_range(method.arguments, &store.scheme_method_arguments, &mut method_argument_coverage, "scheme method argument range is invalid or overlaps")?;
            if slots.len() != arguments.len() || slots.iter().copied().collect::<BTreeSet<_>>().len() != slots.len() {
                return Err(IrVerifyError::new("scheme method argument layout is invalid"));
            }
        }
        wrapper_coverage.owner(store, pack_scope.wrappers, &pack_scope, scheme_index, effects)?;
        let predicates = match pack_scope.active_guard {
            None => scheme.effect_predicates,
            Some(id) => guard_rows[id.index()].effect_predicates,
        };
        effects.predicates(store, scheme_index, &pack_scope, predicates)?;
        if let Some(id) = pack_scope.active_guard
            && let Some(exports) = guard_rows[id.index()].effects
        {
            let parent = guard_rows[id.index()].parent;
            let parent = if parent == IR_NONE { None } else { Some(crate::sema::guarded_requirements::GuardScopeId::from_index(parent as usize).map_err(|_| IrVerifyError::new("guard effect parent is invalid"))?) };
            effects.contract(store, scheme_index, &scope.with_guard(parent)?, exports.outward)?;
            effects.contract(store, scheme_index, &pack_scope, exports.local)?;
        }
        }
        effects.contract(store, scheme_index, &scope, scheme.effects)?;
        if function.checked_return_type != IR_NONE {
            return Err(IrVerifyError::new(
                "generic function duplicates its scheme return type",
            ));
        }
        scopes[scheme_index] = Some(scope);
    }

    let mut callable_coverage = vec![false; store.scheme_callable_monotypes.len()];
    let mut callable_parameter_coverage = vec![false; store.scheme_callable_parameters.len()];
    for node in &store.scheme_types {
        if node.tag != FullSchemeTypeTag::Callable { continue; }
        let covered = callable_coverage.get_mut(node.first as usize)
            .ok_or_else(|| IrVerifyError::new("scheme callable monotype id is out of bounds"))?;
        if std::mem::replace(covered, true) {
            return Err(IrVerifyError::new("scheme callable monotype belongs to multiple type nodes"));
        }
        let callable = store.scheme_callable_monotype(node.first)?;
        if callable.reserved != [0; 3] {
            return Err(IrVerifyError::new("scheme callable monotype kind or metadata is invalid"));
        }
        if !callable.effects.known && callable.effects.direct.len != 0 {
            return Err(IrVerifyError::new("scheme callable has effects without an effect bound"));
        }
        let parameters = mark_range(callable.params, &store.scheme_callable_parameters, &mut callable_parameter_coverage,
            "scheme callable parameter range is invalid or overlaps")?;
        let mut names = BTreeSet::new();
        for (index, parameter) in parameters.iter().enumerate() {
            let name = store.string(parameter.name)?;
            if name.is_empty() || !names.insert(name) || parameter.reserved != [0; 3]
                || parameter.flags & !3 != 0 || parameter.flags & 1 != 0 && (index + 1 != parameters.len() || parameter.flags & 2 != 0)
            {
                return Err(IrVerifyError::new("scheme callable parameter layout is invalid"));
            }
            if parameter.flags & 1 != 0 { verify_scheme_list_shape(store, parameter.ty)?; }
        }
        let effects = bounded(callable.effects.direct, &store.scheme_effects, "scheme callable effect range is invalid")?;
        for (index, effect) in effects.iter().enumerate() {
            if effects[..index].contains(effect) {
                return Err(IrVerifyError::new("scheme callable effects are duplicated"));
            }
        }
    }
    for application in &store.scheme_applications {
        let super::schemes::FullSchemeApplication::KnownArguments { parameters, .. } = application else { continue; };
        let parameters = mark_range(*parameters, &store.scheme_callable_parameters, &mut callable_parameter_coverage,
            "known argument parameter range is invalid or overlaps")?;
        for (index, parameter) in parameters.iter().enumerate() {
            if store.string(parameter.name)?.is_empty() || parameter.reserved != [0; 3] || parameter.schema.is_some()
                || parameter.flags & !3 != 0 || parameter.flags & 1 != 0 && (index + 1 != parameters.len() || parameter.flags & 2 != 0)
            { return Err(IrVerifyError::new("known argument parameter layout is invalid")); }
            if parameter.flags & 1 != 0 { verify_scheme_list_shape(store, parameter.ty)?; }
        }
    }
    if callable_coverage.iter().any(|covered| !covered)
        || callable_parameter_coverage.iter().any(|covered| !covered)
        || scheme_owners.iter().any(Option::is_none)
        || type_parameter_coverage.iter().any(|covered| !covered)
        || row_parameter_coverage.iter().any(|covered| !covered)
        || row_lacks_coverage.iter().any(|covered| !covered)
        || parameter_coverage.iter().any(|covered| !covered)
        || body_fact_coverage.iter().any(|covered| !covered)
        || operation_coverage.iter().any(|covered| !covered)
        || method_coverage.iter().any(|covered| !covered)
        || method_slot_coverage.iter().any(|covered| !covered)
        || method_argument_coverage.iter().any(|covered| !covered)
        || guard_coverage.iter().any(|covered| !covered)
        || guard_read_coverage.iter().any(|covered| !covered)
        || guard_call_coverage.iter().any(|covered| !covered)
    {
        return Err(IrVerifyError::new("full scheme tables contain unowned rows"));
    }
    wrapper_coverage.finish()?;
    Ok(scopes)
}

fn make_scope(
    store: &FullStore,
    type_parameters: Vec<FullSchemeTypeParameter>,
    row_parameters: Vec<FullSchemeRowParameter>,
    effects: effects::EffectScope,
) -> Result<SchemeScope, IrVerifyError> {
    let mut type_binders = BTreeMap::new();
    for (index, parameter) in type_parameters.iter().enumerate() {
        parameter.iteration()?;
        if parameter.id == IR_NONE
            || !ValueConversionSet::from_bits(parameter.conversions).is_some_and(|set| set.is_satisfiable(parameter.map_key))
            || parameter.binder as usize != index
            || type_binders.insert(parameter.id, index).is_some()
        {
            return Err(IrVerifyError::new("scheme type binders are duplicated or out of scope"));
        }
    }
    let mut row_binders = BTreeMap::new();
    let mut row_lacks = Vec::with_capacity(row_parameters.len());
    for (index, parameter) in row_parameters.iter().enumerate() {
        if parameter.id == IR_NONE
            || parameter.binder as usize != index
            || row_binders.insert(parameter.id, index).is_some()
        {
            return Err(IrVerifyError::new("scheme row binders are duplicated or out of scope"));
        }
        let mut lacks = BTreeSet::new();
        let mut previous = None;
        for &raw in bounded(
            parameter.lacks,
            &store.scheme_row_lacks,
            "scheme row lacks range is invalid",
        )? {
            let text = store.string(raw)?;
            if text.is_empty() || previous.is_some_and(|previous: &str| previous >= text) {
                return Err(IrVerifyError::new("scheme row lacks labels are not sorted unique"));
            }
            previous = Some(text);
            if !lacks.insert(Name::intern(text)) {
                return Err(IrVerifyError::new("scheme row lacks labels are duplicated"));
            }
        }
        row_lacks.push(lacks);
    }
    Ok(SchemeScope {
        applications: IrRange::default(),
        operations: IrRange::default(),
        methods: IrRange::default(),
        wrappers: IrRange::default(),
        guard_calls: IrRange::default(),
        bindings: std::sync::Arc::new(SchemeBinders {type_parameters,
        row_parameters,
        type_binders,
        row_binders,
        row_lacks,
        effects,
    }), guards: Default::default(), active_guard: None,
})
}

fn verify_scheme_tables(
    store: &FullStore,
    scopes: &[Option<SchemeScope>],
    effects: &mut effects::EffectCoverage,
) -> Result<BTreeMap<u32, Vec<bool>>, IrVerifyError> {
    let mut type_owners = vec![None; store.scheme_types.len()];
    let mut type_states = vec![(0u8, None); store.scheme_types.len()];
    let mut field_coverage = vec![false; store.scheme_fields.len()];
    let mut child_coverage = vec![false; store.scheme_children.len()];
    let mut validation_coverage = vec![false; store.scheme_validations.len()];
    let mut schema_coverage = SchemaCoverage {
        expectations: vec![false; store.scheme_schema_expectations.len()],
        instances: vec![false; store.scheme_schema_instances.len()],
        arguments: vec![false; store.scheme_schema_arguments.len()],
        children: vec![false; store.scheme_schema_children.len()],
    };
    let constructor_roots = record_constructor_roots(store, scopes)?;
    let used_templates = store.scheme_schema_expectations.iter().filter(|root| root.constructor_instruction != IR_NONE)
        .map(|root| root.constructor_template as usize).collect::<BTreeSet<_>>();
    if used_templates.iter().any(|index| *index >= store.scheme_schema_definitions.len()) {
        return Err(IrVerifyError::new("record constructor template is out of bounds"));
    }
    let mut definitions = BTreeSet::new();
    if used_templates.len() != store.scheme_schema_definitions.len()
        || store.scheme_schema_definitions.iter().enumerate().any(|(index, template)|
            !used_templates.contains(&index) || !definitions.insert(template.definition))
    { return Err(IrVerifyError::new("record constructor template inventory is incomplete or repeated")); }
    let mut default_constants = BTreeSet::new();
    for template in &store.scheme_schema_definitions {
        for index in template.defaults.values() {
            if store.prepared_constants.get(*index as usize).is_none() || !default_constants.insert(*index) {
                return Err(IrVerifyError::new("record constructor default constant has no unique template owner"));
            }
        }
    }
    for (instruction, tag) in store.tags.iter().enumerate() {
        if *tag != FullTag::ExprPreparedConstant { continue; }
        let payload = store.payload(store.data[instruction].range())?;
        if payload.first().is_some_and(|index| default_constants.contains(index)) {
            return Err(IrVerifyError::new("record constructor default contract is used as an executable constant"));
        }
    }

    let mut type_binder_uses = scopes
        .iter()
        .map(|scope| scope.as_ref().map_or(Vec::new(), |scope| vec![false; scope.type_parameters.len()]))
        .collect::<Vec<_>>();
    let mut row_binder_uses = scopes
        .iter()
        .map(|scope| scope.as_ref().map_or(Vec::new(), |scope| vec![false; scope.row_parameters.len()]))
        .collect::<Vec<_>>();
    for template in &store.scheme_schema_definitions {
        type_binder_uses.push(vec![false; template.parameters.len()]);
        row_binder_uses.push(Vec::new());
    }
    let mut validation_references = vec![false; store.scheme_validations.len()];
    let mut application_budget = SchemeInstantiationBudget::new(store);
    let mut application_coverage = vec![false; store.scheme_applications.len()];
    let mut argument_coverage = vec![false; store.scheme_application_arguments.len()];
    let mut return_coverage = vec![false; store.scheme_proc_returns.len()];
    let mut binding_coverage = vec![false; store.call_application_bindings.len()];
    let mut operation_binding_coverage = vec![false; store.call_operation_bindings.len()];
    let mut method_binding_coverage = vec![false; store.call_method_bindings.len()];
    let mut wrapper_binding_coverage = vec![false; store.call_wrapper_bindings.len()];
    let mut guard_binding_coverage = vec![false; store.call_guard_bindings.len()];
    let mut slot_coverage = vec![false; store.call_application_slots.len()];

    for (scheme_index, scope) in scopes.iter().enumerate() {
        let Some(scope) = scope else {
            continue;
        };
        let scheme = store
            .schemes
            .get(scheme_index)
            .ok_or_else(|| IrVerifyError::new("full scheme id is out of bounds"))?;
        let params = bounded(scheme.params, &store.scheme_params, "scheme parameter range is invalid")?;
        let mut body_roots = BTreeMap::<_, Vec<SchemeTypeId>>::new();
        for fact in bounded(scheme.body_facts, &store.scheme_body_facts, "scheme body fact range is invalid")? {
            if let Some(ty) = fact.ty() { body_roots.entry(scope.at_instruction(fact.instruction as usize)?.active_guard).or_default().push(ty); }
        }
        if let guards::GuardScopes::Scoped(census) = &scope.guards {
            for pack in &census.scopes {
                let parent = if pack.metadata.parent == IR_NONE { None } else { Some(crate::sema::guarded_requirements::GuardScopeId::from_index(pack.metadata.parent as usize).map_err(|_| IrVerifyError::new("guard parent id is invalid"))?) };
                let id = crate::sema::guarded_requirements::GuardScopeId::from_index(pack.metadata.id as usize).map_err(|_| IrVerifyError::new("guard scope id is invalid"))?;
                if let Some(output) = pack.metadata.output {
                    body_roots.entry(parent).or_default().extend([output.outward, output.absent]);
                    body_roots.entry(Some(id)).or_default().push(output.present);
                }
                body_roots.entry(parent).or_default().push(pack.metadata.source);
                body_roots.entry(Some(id)).or_default().push(pack.metadata.view);
                for read in bounded(pack.metadata.reads, &store.scheme_guard_reads, "guard read range is invalid")? {
                    body_roots.entry(parent).or_default().push(read.source);
                    body_roots.entry(Some(id)).or_default().push(read.view);
                }
            }
        }
        let guard_count = match &scope.guards { guards::GuardScopes::Root => 0, guards::GuardScopes::Scoped(census) => census.scopes.len() };
        for active in std::iter::once(None).chain((0..guard_count).map(|index| Some(crate::sema::guarded_requirements::GuardScopeId::from_index(index).expect("encoded guard index")))) {
            let pack_scope = scope.with_guard(active)?;
            let scope = &pack_scope;
        let mut roots = Vec::new();
        for operation in bounded(scope.operations, &store.scheme_operations, "scheme operation range is invalid")? {
            if let super::schemes::FullSealedOperation::Field { name, .. } = operation
                && store.string(*name)?.is_empty() { return Err(IrVerifyError::new("field operation name is empty")); }
            if let super::schemes::FullSealedOperation::TargetVariant { subject, name, families, .. } = operation {
                if store.string(*name)?.is_empty() { return Err(IrVerifyError::new("target variant name is empty")); }
                let fields = mark_range(*families, &store.scheme_fields, &mut field_coverage, "target variant families overlap or are out of bounds")?;
                application_budget.charge(fields.len())?;
                let mut seen = BTreeSet::new();
                for field in fields {
                    if field.ty != *subject || store.string(field.name)?.is_empty() || !seen.insert(field.name) { return Err(IrVerifyError::new("target variant family entry is invalid")); }
                }
            }
            if let super::schemes::FullSealedOperation::RecordOverride { overrides, .. } = operation {
                let fields = mark_range(*overrides, &store.scheme_fields, &mut field_coverage, "record override fields overlap or are out of bounds")?;
                application_budget.charge(fields.len())?;
                for field in fields { if store.string(field.name)?.is_empty() { return Err(IrVerifyError::new("record override field name is empty")); } }
            }
            for root in operation.types(store)? { application_budget.charge(1)?; roots.push(root); }
        }
        for method in bounded(scope.methods, &store.scheme_methods, "scheme method range is invalid")? {
            application_budget.charge(2 + method.arguments.len as usize)?;
            roots.extend([method.receiver, method.result]);
            roots.extend(bounded(method.arguments, &store.scheme_method_arguments, "scheme method argument range is invalid")?.iter().copied());
        }
        for wrapper in bounded(scope.wrappers, &store.scheme_wrappers, "scheme wrapper range is invalid")? {
            roots.extend(wrappers::encoded_types(store, *wrapper)?);
        }
        if active.is_none() { roots.extend(params.iter().map(|param| param.ty)); roots.push(scheme.return_type); }
        for parameter in &scope.type_parameters[scope.binding_pack()?.types] {
            if let Some(iteration) = parameter.iteration()? { roots.extend(iteration.types().copied()); }
        }
        application_budget.charge(scope.applications.len as usize)?;
        for application in mark_range(scope.applications, &store.scheme_applications, &mut application_coverage,
            "scheme application range is invalid or overlaps")?
        {
            if let super::schemes::FullSchemeApplication::KnownArguments { parameters, arguments } = application {
                let parameters = bounded(*parameters, &store.scheme_callable_parameters, "known argument parameter range is invalid")?;
                application_budget.charge(parameters.len() + arguments.len as usize)?;
                roots.extend(parameters.iter().map(|parameter| parameter.ty));
                for argument in mark_range(*arguments, &store.scheme_application_arguments, &mut argument_coverage,
                    "known argument range is invalid or overlaps")?
                {
                    if let super::schemes::FullApplicationArgumentKind::Named(name) = argument.kind
                        && store.string(name)?.is_empty()
                    { return Err(IrVerifyError::new("known argument name is empty")); }
                    roots.push(argument.ty);
                }
                continue;
            }
            let super::schemes::FullSchemeApplication::Invocation(application) = application else { unreachable!() };
            application_budget.charge(2 + application.arguments.len as usize + application.proc_returns.len as usize)?;
            roots.push(application.callee);
            roots.push(application.result);
            effects.contract(store, scheme_index, scope, application.effects)?;
            for argument in mark_range(application.arguments, &store.scheme_application_arguments, &mut argument_coverage,
                "scheme application argument range is invalid or overlaps")?
            {
                if let super::schemes::FullApplicationArgumentKind::Named(name) = argument.kind
                    && store.string(name)?.is_empty()
                { return Err(IrVerifyError::new("scheme application argument name is empty")); }
                roots.push(argument.ty);
            }
            for envelope in mark_range(application.proc_returns, &store.scheme_proc_returns, &mut return_coverage,
                "scheme application return range is invalid or overlaps")?
            {
                application_budget.charge(1 + envelope.propagated_errors.len as usize)?;
                roots.push(envelope.result);
                roots.extend(mark_range(envelope.propagated_errors, &store.scheme_children, &mut child_coverage,
                    "scheme application error range is invalid or overlaps")?.iter().copied());
            }
        }
        roots.extend(body_roots.get(&active).into_iter().flatten().copied());
        if active.is_none() {
            for schema in params.iter().filter_map(|parameter| parameter.schema).chain(scheme.return_schema) {
                roots.extend(schema_argument_types(store, schema, 0)?);
            }
        }
        for &(instruction, schema) in constructor_roots.get(&scheme_index).into_iter().flatten() {
            if scope.at_instruction(instruction as usize)?.active_guard != active { continue; }
            verify_schema_expectation(store, schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Constructor(instruction), 0)?;
            roots.extend(schema_argument_types(store, schema, 0)?);
        }
        for root in roots {
            visit_scheme_type(
                store,
                scheme_index,
                root,
                scope,
                &mut type_owners,
                &mut type_states,
                &mut field_coverage,
                &mut child_coverage,
                &mut validation_coverage,
                &mut validation_references,
                &mut type_binder_uses,
                &mut row_binder_uses,
                effects,
                0,
            )?;
        }
        }
        if type_binder_uses[scheme_index].iter().any(|used| !used)
            || row_binder_uses[scheme_index].iter().any(|used| !used)
        {
            return Err(IrVerifyError::new("generic scheme contains an unused binder"));
        }
        let mut effects = Vec::new();
        for effect in bounded(scheme.effects.direct, &store.scheme_effects, "scheme effect range is invalid")? {
            if effects.contains(effect) {
                return Err(IrVerifyError::new("generic scheme effects are duplicated"));
            }
            effects.push(effect.clone());
        }
        for (slot, param) in params.iter().enumerate() {
            super::scheme_type_physical_kind(store, param.ty)?;
            if let Some(schema) = param.schema
                && verify_schema_expectation(
                    store,
                    schema,
                    &mut schema_coverage,
                    &mut BTreeSet::new(),
                    SchemaRootOwner::SchemeParameter(scheme_index, u32::try_from(slot).map_err(|_| IrVerifyError::new("scheme parameter index overflows"))?),
                    0,
                )?
            {
                let decoded = decode_scheme_schema(store, scope, schema, &mut application_budget, 0)?;
                verify_schema_positions(&decoded, &decode_scheme_type(store, scope, param.ty, &mut application_budget, 0)?, 0)?;
            }
        }
        super::scheme_return_kind(store, scheme.return_type)?;
        if let Some(schema) = scheme.return_schema
            && verify_schema_expectation(
                store,
                schema,
                &mut schema_coverage,
                &mut BTreeSet::new(),
                SchemaRootOwner::SchemeResult(scheme_index),
                0,
            )?
        {
            let decoded = decode_scheme_schema(store, scope, schema, &mut application_budget, 0)?;
            verify_schema_positions(&decoded, &decode_scheme_type(store, scope, scheme.return_type, &mut application_budget, 0)?, 0)?;
        }
    }
    let mut constructor_parameters = BTreeMap::new();
    for (index, template) in store.scheme_schema_definitions.iter().enumerate() {
        let scope = constructor_template_scope(store, template)?;
        visit_scheme_type(store, scopes.len() + index, template.result, &scope, &mut type_owners, &mut type_states,
            &mut field_coverage, &mut child_coverage, &mut validation_coverage, &mut validation_references,
            &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
        if constructor_parameters.insert(template.definition, type_binder_uses[scopes.len() + index].clone()).is_some() {
            return Err(IrVerifyError::new("record constructor parameter roles repeat a canonical definition"));
        }
        let union_member = verify_schema_expectation(store, template.context, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Header, 0)?;
        let roots = schema_argument_types(store, template.context, 0)?;
        for root in roots {
            visit_scheme_type(store, scopes.len() + index, root, &scope, &mut type_owners, &mut type_states,
                &mut field_coverage, &mut child_coverage, &mut validation_coverage, &mut validation_references,
                &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
        }
        let context = decode_scheme_schema(store, &scope, template.context, &mut application_budget, 0)?;
        if union_member { verify_schema_positions(&context, &decode_scheme_type(store, &scope, template.result, &mut application_budget, 0)?, 0)?; }
        if context.instances.first().is_none_or(|instance| instance.definition.index() != template.definition as usize
            || instance.arguments != scope.type_parameters.iter().map(|parameter| SchemeType::Parameter(SchemeTypeParameterId(parameter.id))).collect::<Vec<_>>())
        { return Err(IrVerifyError::new("record constructor template context disagrees with its canonical parameters")); }
    }
    let empty_scope = SchemeScope {
        applications: IrRange::default(),
        operations: IrRange::default(),
        methods: IrRange::default(),
        wrappers: IrRange::default(),
        guard_calls: IrRange::default(),
        bindings: std::sync::Arc::new(SchemeBinders {type_parameters: Vec::new(),
        row_parameters: Vec::new(),
        type_binders: BTreeMap::new(),
        row_binders: BTreeMap::new(),
        row_lacks: Vec::new(),
        effects: effects::EffectScope::default(),
    }), guards: Default::default(), active_guard: None,
};
    let expected_requirement_indices = store.prepared_schemas.iter().enumerate().filter_map(|(index, schema)|
        matches!(schema.as_ref(), crate::runtime::eval::require::PreparedSchema::Module(_)).then_some(index)).collect::<Vec<_>>();
    if expected_requirement_indices.len() != store.requirement_schema_roots.len() {
        return Err(IrVerifyError::new("requirement schema root inventory is incomplete"));
    }
    for (expected_index, (owner, root)) in expected_requirement_indices.iter().zip(&store.requirement_schema_roots) {
        if *owner as usize != *expected_index { return Err(IrVerifyError::new("requirement schema root belongs to another owner")); }
        let crate::runtime::eval::require::PreparedSchema::Module(schema) = store.prepared_schemas[*expected_index].as_ref() else { unreachable!() };
        let union_member = verify_schema_expectation(store, *root, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Requirement(*owner), 0)?;
        for argument in schema_argument_types(store, *root, 0)? {
            visit_scheme_type(store, scopes.len() + store.scheme_schema_definitions.len(), argument, &empty_scope,
                &mut type_owners, &mut type_states, &mut field_coverage, &mut child_coverage,
                &mut validation_coverage, &mut validation_references, &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
        }
        if schema.identities.iter().any(|(definition, identity)| store.schema_identities.get(definition) != Some(identity)) {
            return Err(IrVerifyError::new("requirement schema identity differs from its owned declaration"));
        }
        let decoded = decode_scheme_schema(store, &empty_scope, *root, &mut application_budget, 0)?;
        if union_member { verify_schema_positions(&decoded, &SchemeType::Ground(schema.ty.clone()), 0)?; }
        if decoded != schema.context.map(&mut |ty| SchemeType::Ground(ty.clone())) {
            return Err(IrVerifyError::new("requirement schema differs from its owned graph"));
        }
    }
    if store.function_parameter_schemas.len() != store.functions.len() {
        return Err(IrVerifyError::new("ground parameter schema column is not aligned with functions"));
    }
    for (index, function) in store.functions.iter().enumerate() {
        let schemas = &store.function_parameter_schemas[index];
        match function.contract {
            FullCallableContract::Ground(_) if !schemas.is_empty() && schemas.len() != function.params.len as usize =>
                return Err(IrVerifyError::new("ground parameter schema count differs from the function")),
            FullCallableContract::Scheme(_) if !schemas.is_empty() =>
                return Err(IrVerifyError::new("generic function carries ground parameter schemas")),
            _ => {}
        }
        let function = IrFunctionId::new(index).map_err(|_| IrVerifyError::new("ground parameter schema owner is out of bounds"))?;
        for (slot, schema) in schemas.iter().enumerate() {
            let Some(schema) = schema else { continue; };
            let slot = u32::try_from(slot).map_err(|_| IrVerifyError::new("ground parameter schema slot overflows"))?;
            let union_member = verify_schema_expectation(store, *schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::GroundParameter(function, slot), 0)?;
            for root in schema_argument_types(store, *schema, 0)? {
                visit_scheme_type(store, scopes.len() + store.scheme_schema_definitions.len(), root, &empty_scope,
                    &mut type_owners, &mut type_states, &mut field_coverage, &mut child_coverage,
                    &mut validation_coverage, &mut validation_references, &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
            }
            let decoded = decode_scheme_schema(store, &empty_scope, *schema, &mut application_budget, 0)?;
            if union_member
                && let FullCallableContract::Ground(signature) = store.functions[index].contract
                && let Some(parameter) = store.semantic.to_signature_with_budget(signature, 0, &mut application_budget.semantic_types)?.params.get(slot as usize)
            { verify_schema_positions(&decoded, &SchemeType::Ground(parameter.ty.clone()), 0)?; }
        }
    }
    if store.function_return_schemas.len() != store.functions.len() { return Err(IrVerifyError::new("ground return schema column is not aligned with functions")); }
    for (index, function) in store.functions.iter().enumerate() {
        let Some(schema) = store.function_return_schemas[index] else { continue; };
        if !matches!(function.contract, FullCallableContract::Ground(_)) { return Err(IrVerifyError::new("generic function carries a ground return schema")); }
        let owner = IrFunctionId::new(index).map_err(|_| IrVerifyError::new("ground return schema owner is out of bounds"))?;
        let union_member = verify_schema_expectation(store, schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::GroundReturn(owner), 0)?;
        for root in schema_argument_types(store, schema, 0)? {
            visit_scheme_type(store, scopes.len() + store.scheme_schema_definitions.len(), root, &empty_scope,
                &mut type_owners, &mut type_states, &mut field_coverage, &mut child_coverage,
                &mut validation_coverage, &mut validation_references, &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
        }
        let decoded = decode_scheme_schema(store, &empty_scope, schema, &mut application_budget, 0)?;
        if union_member && let FullCallableContract::Ground(signature) = function.contract {
            let signature = store.semantic.to_signature_with_budget(signature, 0, &mut application_budget.semantic_types)?;
            verify_schema_positions(&decoded, &SchemeType::Ground(*signature.return_ty), 0)?;
        }
    }
    if store.link_parameter_schemas.len() != store.links.len() || store.link_return_schemas.len() != store.links.len() {
        return Err(IrVerifyError::new("link schema columns are not aligned with links"));
    }
    for (index, parameters) in store.link_parameter_schemas.iter().enumerate() {
        let (_, sig) = store.link_signature(index)?;
        if !parameters.is_empty() && parameters.len() != sig.params.len() {
            return Err(IrVerifyError::new("link parameter schema count differs from its contract"));
        }
        for schema in parameters.iter().flatten().chain(&store.link_return_schemas[index]) {
            verify_schema_expectation(store, *schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Header, 0)?;
            for root in schema_argument_types(store, *schema, 0)? {
                visit_scheme_type(store, scopes.len() + store.scheme_schema_definitions.len(), root, &empty_scope,
                    &mut type_owners, &mut type_states, &mut field_coverage, &mut child_coverage,
                    &mut validation_coverage, &mut validation_references, &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
            }
            decode_scheme_schema(store, &empty_scope, *schema, &mut application_budget, 0)?;
        }
    }
    for plan in &store.value_materializations {
        let caller = caller_scheme_for_instruction(store, plan.instruction as usize, scopes)?;
        let (owner, scope) = caller.map_or((scopes.len() + store.scheme_schema_definitions.len(), &empty_scope), |(id, scope)| (id.index(), scope));
        let active = scope.at_instruction(plan.instruction as usize)?;
        let scope = &active;
        for endpoint in [plan.source, plan.destination] {
            visit_scheme_type(store, owner, endpoint, scope, &mut type_owners, &mut type_states,
                &mut field_coverage, &mut child_coverage, &mut validation_coverage, &mut validation_references,
                &mut type_binder_uses, &mut row_binder_uses, effects, 0)?;
        }
    }
    let materialization_instances = materializations::owned_instances(store, &mut application_budget)?;
    let mut pending_instantiations = store.call_instantiations.iter().map(|instance| (instance.instruction, instance.arguments)).chain(materialization_instances).collect::<Vec<_>>();
    while let Some((instruction, arguments)) = pending_instantiations.pop() {
        application_budget.charge(1 + arguments.guard_bindings.len as usize + arguments.guard_call_bindings.len as usize)?;
        for binding in mark_range(arguments.guard_bindings, &store.call_guard_bindings, &mut guard_binding_coverage, "generic guard binding range is invalid or overlaps")?.iter()
            .chain(mark_range(arguments.guard_call_bindings, &store.call_guard_bindings, &mut guard_binding_coverage, "generic guard call binding range is invalid or overlaps")?)
        {
            match binding {
                super::guard_schemes::FullGuardBinding::NonNull(local) | super::guard_schemes::FullGuardBinding::Optional(local) => pending_instantiations.push((instruction, *local)),
                super::guard_schemes::FullGuardBinding::Null | super::guard_schemes::FullGuardBinding::Call(_) | super::guard_schemes::FullGuardBinding::Recursive => {},
            }
        }
        let caller = caller_scheme_for_instruction(
            store,
            instruction as usize,
            scopes,
        )?;
        let (owner, scope) = caller.map_or((scopes.len() + store.scheme_schema_definitions.len(), &empty_scope), |(id, scope)| {
            (id.index(), scope)
        });
        let active_scope = scope.at_instruction(instruction as usize)?;
        let scope = &active_scope;
        effects.arguments(store, owner, scope, arguments.effect_arguments)?;
        mark_range(arguments.wrapper_bindings, &store.call_wrapper_bindings, &mut wrapper_binding_coverage, "generic call wrapper binding range is invalid or overlaps")?;
        for binding in mark_range(arguments.operation_bindings, &store.call_operation_bindings, &mut operation_binding_coverage, "generic call operation binding range is invalid or overlaps")? {
            application_budget.charge(1)?;
            if let super::schemes::FullOperationBinding::Forwarded(ordinal) = *binding {
                if caller.is_none() { return Err(IrVerifyError::new("ground generic call forwards an operation requirement")); }
                if ordinal >= scope.operations.len { return Err(IrVerifyError::new("generic call operation ordinal is out of scope")); }
            }
        }
        for binding in mark_range(arguments.method_bindings, &store.call_method_bindings, &mut method_binding_coverage, "generic call method binding range is invalid or overlaps")? {
            application_budget.charge(1)?;
            if let super::schemes::FullMethodBinding::Forwarded(ordinal) = *binding {
                if caller.is_none() { return Err(IrVerifyError::new("ground generic call forwards a method family")); }
                if ordinal >= scope.methods.len { return Err(IrVerifyError::new("generic call method ordinal is out of scope")); }
            }
        }
        application_budget.charge(arguments.application_bindings.len as usize)?;
        for binding in mark_range(arguments.application_bindings, &store.call_application_bindings, &mut binding_coverage,
            "generic call application binding range is invalid or overlaps")?
        {
            match *binding {
                super::schemes::FullApplicationBinding::Selected { argument_slots, omitted_slots } => {
                    for range in [argument_slots, omitted_slots] {
                        application_budget.charge(range.len as usize)?;
                        if mark_range(range, &store.call_application_slots, &mut slot_coverage,
                            "generic call application slot range is invalid or overlaps")?.contains(&IR_NONE)
                        { return Err(IrVerifyError::new("generic call application slot is invalid")); }
                    }
                }
                super::schemes::FullApplicationBinding::Forwarded(ordinal) => {
                    if caller.is_none() {
                        return Err(IrVerifyError::new("ground generic call forwards an application requirement"));
                    }
                    if ordinal >= scope.applications.len {
                        return Err(IrVerifyError::new("generic call application ordinal is out of scope"));
                    }
                }
            }
        }
        let type_rows = bounded(
            arguments.type_arguments,
            &store.call_type_arguments,
            "generic call type argument range is invalid",
        )?;
        let row_rows = bounded(
            arguments.row_arguments,
            &store.call_row_arguments,
            "generic call row argument range is invalid",
        )?;
        for argument in type_rows {
            visit_scheme_type(
                store,
                owner,
                argument.ty,
                scope,
                &mut type_owners,
                &mut type_states,
                &mut field_coverage,
                &mut child_coverage,
                &mut validation_coverage,
                &mut validation_references,
                &mut type_binder_uses,
                &mut row_binder_uses,
                effects,
                0,
            )?;
        }
        for row in row_rows {
            for field in bounded(
                row.fields,
                &store.call_row_fields,
                "generic call row evidence range is invalid",
            )? {
                visit_scheme_type(
                    store,
                    owner,
                    field.ty,
                    scope,
                    &mut type_owners,
                    &mut type_states,
                    &mut field_coverage,
                    &mut child_coverage,
                    &mut validation_coverage,
                    &mut validation_references,
                    &mut type_binder_uses,
                    &mut row_binder_uses,
                    effects,
                    0,
                )?;
            }
        }
    }
    let mut previous_application_call = None;
    for site in &store.scheme_application_calls {
        if previous_application_call.is_some_and(|previous| previous >= site.instruction)
            || store.tags.get(site.instruction as usize) != Some(&FullTag::ExprDynamicCall)
        { return Err(IrVerifyError::new("scheme application calls are unordered or have an invalid instruction")); }
        previous_application_call = Some(site.instruction);
        let Some((owner, scope)) = caller_scheme_for_instruction(store, site.instruction as usize, scopes)? else {
            return Err(IrVerifyError::new("scheme application call has no generic owner"));
        };
        if site.application >= scope.at_instruction(site.instruction as usize)?.owned_requirements(store.scheme(owner)?)?.applications.len {
            return Err(IrVerifyError::new("scheme application call ordinal is out of scope"));
        }
    }
    let mut previous_return = None;
    for site in &store.scheme_application_returns {
        if previous_return.is_some_and(|previous| previous >= site.instruction)
            || store.tags.get(site.instruction as usize) != Some(&FullTag::StmtReturn)
        { return Err(IrVerifyError::new("scheme application returns are unordered or have an invalid instruction")); }
        previous_return = Some(site.instruction);
        let function = store.functions.get(site.function.index()).ok_or_else(|| IrVerifyError::new("scheme application return owner is out of bounds"))?;
        if !store.function_instruction_range(site.function.index())?.contains(&(site.instruction as usize)) {
            return Err(IrVerifyError::new("scheme application return belongs to another owner"));
        }
        let FullCallableContract::Scheme(id) = function.contract else { return Err(IrVerifyError::new("scheme application return has no generic owner")) };
        let scheme = store.scheme(id)?;
        if scheme.callable_kind != crate::sema::types::CallableKind::Proc { return Err(IrVerifyError::new("scheme application return owner is not a proc")); }
        let scope = scopes.get(id.index()).and_then(Option::as_ref).ok_or_else(|| IrVerifyError::new("application return has no verified scope"))?.at_instruction(site.instruction as usize)?;
        let application = bounded(scope.owned_requirements(scheme)?.applications, &store.scheme_applications, "scheme application range is invalid")?
            .get(site.application as usize).and_then(|application| application.invocation()).ok_or_else(|| IrVerifyError::new("scheme return application ordinal is out of scope"))?;
        if site.envelope >= application.proc_returns.len { return Err(IrVerifyError::new("scheme return envelope ordinal is out of scope")); }
    }
    for callable in &store.scheme_callable_monotypes {
        for parameter in bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")? {
            if let Some(schema) = parameter.schema {
                verify_schema_expectation(store, schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Header, 0)?;
            }
        }
        if let Some(schema) = callable.return_schema {
            verify_schema_expectation(store, schema, &mut schema_coverage, &mut BTreeSet::new(), SchemaRootOwner::Header, 0)?;
        }
    }
    if type_owners.iter().any(Option::is_none)
        || type_states.iter().any(|state| state.0 != 2)
        || field_coverage.iter().any(|covered| !covered)
        || child_coverage.iter().any(|covered| !covered)
        || validation_coverage.iter().any(|covered| !covered)
        || validation_references.iter().any(|referenced| !referenced)
        || schema_coverage.expectations.iter().any(|covered| !covered)
        || schema_coverage.instances.iter().any(|covered| !covered)
        || schema_coverage.arguments.iter().any(|covered| !covered)
        || schema_coverage.children.iter().any(|covered| !covered)
        || application_coverage.iter().any(|covered| !covered)
        || argument_coverage.iter().any(|covered| !covered)
        || return_coverage.iter().any(|covered| !covered)
        || binding_coverage.iter().any(|covered| !covered)
        || operation_binding_coverage.iter().any(|covered| !covered)
        || method_binding_coverage.iter().any(|covered| !covered)
        || wrapper_binding_coverage.iter().any(|covered| !covered)
        || guard_binding_coverage.iter().any(|covered| !covered)
        || slot_coverage.iter().any(|covered| !covered)
    {
        return Err(IrVerifyError::new("scheme type tables contain unowned rows"));
    }
    Ok(constructor_parameters)
}

fn visit_scheme_type(
    store: &FullStore,
    scheme_index: usize,
    id: SchemeTypeId,
    scope: &SchemeScope,
    type_owners: &mut [Option<usize>],
    type_states: &mut [(u8, Option<crate::sema::guarded_requirements::GuardScopeId>)],
    field_coverage: &mut [bool],
    child_coverage: &mut [bool],
    validation_coverage: &mut [bool],
    validation_references: &mut [bool],
    type_binder_uses: &mut [Vec<bool>],
    row_binder_uses: &mut [Vec<bool>],
    effects: &mut effects::EffectCoverage,
    depth: usize,
) -> Result<Option<crate::sema::guarded_requirements::GuardScopeId>, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("scheme type nesting is too deep"));
    }
    let index = id.index();
    let Some(owner) = type_owners.get_mut(index) else {
        return Err(IrVerifyError::new("scheme type id is out of bounds"));
    };
    if owner.is_some_and(|owner| owner != scheme_index) {
        return Err(IrVerifyError::new("scheme type node escaped its binder scope"));
    }
    *owner = Some(scheme_index);
    match type_states[index].0 {
        1 => return Err(IrVerifyError::new("scheme type graph contains a cycle")),
        2 => { scope.check_guard_visibility(type_states[index].1)?; return Ok(type_states[index].1); },
        _ => {}
    }
    type_states[index].0 = 1;
    let mut requirement = None;
    let node = *store.scheme_type(id)?;
    if node.reserved != [0; 3] {
        return Err(IrVerifyError::new("scheme type node has reserved bits set"));
    }
    match node.tag {
        FullSchemeTypeTag::SchemeCallable => {
            require_empty_children(node.children)?;
            if node.second != 0 || node.first as usize >= store.scheme_callable_values.len() { return Err(IrVerifyError::new("scheme callable relationship leaf is invalid")); }
        }
        FullSchemeTypeTag::Callable => {
            require_empty_children(node.children)?;
            if node.second != 0 { return Err(IrVerifyError::new("scheme callable type has payload bits set")); }
            let callable = store.scheme_callable_monotype(node.first)?;
            let parameters = bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")?;
            effects.contract(store, scheme_index, scope, callable.effects)?;
            for term in bounded(callable.effects.terms, &store.scheme_effect_terms, "callable effect terms are invalid")? {
                requirement = scope.combine_guard_requirements(requirement, scope.check_effect_binder(term.binder as usize)?)?;
            }
            let mut children = parameters.iter().map(|parameter| parameter.ty).chain(std::iter::once(callable.return_type)).collect::<Vec<_>>();
            for schema in parameters.iter().filter_map(|parameter| parameter.schema).chain(callable.return_schema) {
                children.extend(schema_argument_types(store, schema, depth + 1)?);
            }
            for child in children {
                let child_requirement = visit_scheme_type(store, scheme_index, child, scope, type_owners, type_states, field_coverage, child_coverage,
                    validation_coverage, validation_references, type_binder_uses, row_binder_uses, effects, depth + 1)?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
            }
        }
        FullSchemeTypeTag::Ground => {
            require_empty_children(node.children)?;
            if node.second != 0 {
                return Err(IrVerifyError::new("ground scheme type has payload bits set"));
            }
            let raw = TypeId::from_raw(node.first)
                .ok_or_else(|| IrVerifyError::new("ground scheme type id is invalid"))?;
            ensure_closed_type(&store.semantic.to_type(raw)?)?;
        }
        FullSchemeTypeTag::Parameter => {
            require_empty_children(node.children)?;
            if node.second != 0 {
                return Err(IrVerifyError::new("scheme type parameter has payload bits set"));
            }
            let binder = node.first as usize;
            requirement = scope.check_type_binder(binder)?;
            type_binder_uses[scheme_index][binder] = true;
        }
        FullSchemeTypeTag::List
        | FullSchemeTypeTag::Stream
        | FullSchemeTypeTag::Set
        | FullSchemeTypeTag::Optional => {
            require_empty_children(node.children)?;
            if node.second != 0 {
                return Err(IrVerifyError::new("unary scheme type has payload bits set"));
            }
            let child_requirement = visit_scheme_type(
                store,
                scheme_index,
                SchemeTypeId::from_raw(node.first)?,
                scope,
                type_owners,
                type_states,
                field_coverage,
                child_coverage,
                validation_coverage,
                validation_references,
                type_binder_uses,
                row_binder_uses,
                effects,
                depth + 1,
            )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
        }
        FullSchemeTypeTag::Map | FullSchemeTypeTag::Result => {
            require_empty_children(node.children)?;
            let child_requirement = visit_scheme_type(
                store,
                scheme_index,
                SchemeTypeId::from_raw(node.first)?,
                scope,
                type_owners,
                type_states,
                field_coverage,
                child_coverage,
                validation_coverage,
                validation_references,
                type_binder_uses,
                row_binder_uses,
                effects,
                depth + 1,
            )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
            let child_requirement = visit_scheme_type(
                store,
                scheme_index,
                SchemeTypeId::from_raw(node.second)?,
                scope,
                type_owners,
                type_states,
                field_coverage,
                child_coverage,
                validation_coverage,
                validation_references,
                type_binder_uses,
                row_binder_uses,
                effects,
                depth + 1,
            )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
        }
        FullSchemeTypeTag::Record => {
            if node.second != 0 {
                return Err(IrVerifyError::new("scheme record has payload bits set"));
            }
            let fields = mark_range(
                node.children,
                &store.scheme_fields,
                field_coverage,
                "scheme record field range is invalid or overlaps",
            )?;
            let mut names = BTreeSet::new();
            let mut previous = None;
            for field in fields {
                let text = store.string(field.name)?;
                let name = Name::intern(text);
                if text.is_empty() || !names.insert(name) {
                    return Err(IrVerifyError::new("scheme record fields are duplicated or empty"));
                }
                if previous.is_some_and(|previous: Name| previous >= name) {
                    return Err(IrVerifyError::new("scheme record fields are not sorted"));
                }
                previous = Some(name);
                let child_requirement = visit_scheme_type(
                    store,
                    scheme_index,
                    field.ty,
                    scope,
                    type_owners,
                    type_states,
                    field_coverage,
                    child_coverage,
                    validation_coverage,
                    validation_references,
                    type_binder_uses,
                    row_binder_uses,
                    effects,
                    depth + 1,
                )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
            }
            if node.first != IR_NONE {
                let binder = node.first as usize;
                requirement = scope.combine_guard_requirements(requirement, scope.check_row_binder(binder)?)?;
                row_binder_uses[scheme_index][binder] = true;
                if names.iter().any(|name| !scope.row_lacks[binder].contains(name)) {
                    return Err(IrVerifyError::new("scheme row lacks omit a required field"));
                }
            }
        }
        FullSchemeTypeTag::Union => {
            if node.first != 0 || node.second != 0 {
                return Err(IrVerifyError::new("scheme union has payload bits set"));
            }
            let children = mark_range(
                node.children,
                &store.scheme_children,
                child_coverage,
                "scheme union child range is invalid or overlaps",
            )?;
            if children.len() < 2 {
                return Err(IrVerifyError::new("scheme union has too few members"));
            }
            for child in children {
                let child_requirement = visit_scheme_type(
                    store,
                    scheme_index,
                    *child,
                    scope,
                    type_owners,
                    type_states,
                    field_coverage,
                    child_coverage,
                    validation_coverage,
                    validation_references,
                    type_binder_uses,
                    row_binder_uses,
                    effects,
                    depth + 1,
                )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
            }
        }
        FullSchemeTypeTag::Validated => {
            require_empty_children(node.children)?;
            let validation_index = node.second as usize;
            let validation = store
                .scheme_validations
                .get(validation_index)
                .ok_or_else(|| IrVerifyError::new("scheme validation id is out of bounds"))?;
            verify_validation_row(store, *validation)?;
            validation_coverage[validation_index] = true;
            validation_references[validation_index] = true;
            let child_requirement = visit_scheme_type(
                store,
                scheme_index,
                SchemeTypeId::from_raw(node.first)?,
                scope,
                type_owners,
                type_states,
                field_coverage,
                child_coverage,
                validation_coverage,
                validation_references,
                type_binder_uses,
                row_binder_uses,
                effects,
                depth + 1,
            )?;
                requirement = scope.combine_guard_requirements(requirement, child_requirement)?;
        }
    }
    type_states[index] = (2, requirement);
    Ok(requirement)
}

fn verify_validation_row(
    store: &FullStore,
    row: super::schemes::FullSchemeValidation,
) -> Result<Validation, IrVerifyError> {
    if row.reserved != [0; 7] {
        return Err(IrVerifyError::new("scheme validation has reserved bits set"));
    }
    match row.tag {
        FullSchemeValidationTag::NonEmpty if row.name == IR_NONE && row.low == 0 && row.high == 0 => {
            Ok(Validation::NonEmpty)
        }
        FullSchemeValidationTag::RelPath if row.name == IR_NONE && row.low == 0 && row.high == 0 => {
            Ok(Validation::RelPath)
        }
        FullSchemeValidationTag::Nominal if row.low == 0 && row.high == 0 => {
            let name = store.string(row.name)?;
            if name.is_empty() {
                return Err(IrVerifyError::new("scheme nominal validation has an empty name"));
            }
            Ok(Validation::Nominal(Name::intern(name)))
        }
        FullSchemeValidationTag::Range if row.name == IR_NONE => Ok(Validation::Range(
            IntRange::new(row.low, row.high)
                .ok_or_else(|| IrVerifyError::new("scheme validation range is empty"))?,
        )),
        _ => Err(IrVerifyError::new("scheme validation payload is invalid")),
    }
}

fn schema_argument_types(store: &FullStore, id: super::schemes::FullSchemeSchemaExpectationId, depth: usize) -> Result<Vec<SchemeTypeId>, IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("scheme schema expectation nesting is too deep")); }
    let schema = store.scheme_schema_expectations.get(id.index()).ok_or_else(|| IrVerifyError::new("scheme schema expectation id is out of bounds"))?;
    let mut types = Vec::new();
    for instance in bounded(schema.instances, &store.scheme_schema_instances, "scheme schema instance range is invalid")? {
        types.extend_from_slice(bounded(instance.arguments, &store.scheme_schema_arguments, "scheme schema argument range is invalid")?);
    }
    for child in bounded(schema.children, &store.scheme_schema_children, "scheme schema child range is invalid")? {
        types.extend(schema_argument_types(store, child.expectation, depth + 1)?);
    }
    Ok(types)
}

fn constructor_template_scope(store: &FullStore, template: &super::schemes::FullSchemeSchemaDefinition) -> Result<SchemeScope, IrVerifyError> {
    if template.definition == IR_NONE || template.parameters.iter().enumerate().any(|(index, parameter)|
        parameter.id as usize != index || parameter.binder as usize != index)
    { return Err(IrVerifyError::new("record constructor template binder order is invalid")); }
    make_scope(store, template.parameters.to_vec(), Vec::new(), effects::EffectScope::default())
}

fn constructor_default_matches(decoder: &FullDecoder<'_>, instruction: usize, literal: &super::super::super::LoweredValue,
    budget: &mut SchemeInstantiationBudget, depth: usize) -> Result<bool, IrVerifyError>
{
    if depth > 128 { return Err(IrVerifyError::new("record constructor default is too deep")); }
    budget.charge(1)?;
    use super::super::super::LoweredValue;
    Ok(match (decoder.expression_view(instruction)?, literal) {
        (schema::ExprView::PreparedConstant(actual), expected) => {
            &actual.0 == expected
        }
        (schema::ExprView::Null, LoweredValue::Null) => true,
        (schema::ExprView::EmptyMap, LoweredValue::Map(expected)) => expected.is_empty(),
        (schema::ExprView::List(values), expected) => {
            let dense;
            let expected = match expected {
                LoweredValue::List(items) => items.as_slice(),
                LoweredValue::SharedList(items) => items.as_slice(),
                LoweredValue::DenseList(items) => { dense = items.to_values(); dense.as_slice() }
                _ => return Ok(false),
            };
            if values.len() != expected.len() { return Ok(false); }
            let mut matches = true;
            for (actual, expected) in values.zip(expected.iter()) {
                matches &= constructor_default_matches(decoder, actual?.raw() as usize, expected, budget, depth + 1)?;
            }
            matches
        }
        (schema::ExprView::Record(entries), LoweredValue::Record(expected)) if entries.len() == expected.len() => {
            let mut fields = BTreeSet::new();
            let mut matches = true;
            for entry in entries {
                let super::decode::RecordEntryView::Field(name, value) = entry? else { return Ok(false); };
                let Some(expected) = expected.get(name.as_str().as_str()) else { return Ok(false); };
                matches &= fields.insert(name) && constructor_default_matches(decoder, value.raw() as usize, expected, budget, depth + 1)?;
            }
            matches
        }
        _ => false,
    })
}

fn verify_constructor_defaults(store: &FullStore, decoder: &FullDecoder<'_>, record: usize,
    root: &super::schemes::FullSchemeSchemaExpectation, template: &super::schemes::FullSchemeSchemaDefinition,
    budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError>
{
    let schema::ExprView::Record(entries) = decoder.expression_view(record)? else {
        return Err(IrVerifyError::new("record constructor defaults have no fresh record producer"));
    };
    let mut remaining = root.constructor_defaults.iter().copied().collect::<BTreeSet<_>>();
    for entry in entries {
        let super::decode::RecordEntryView::Field(name, value) = entry? else { return Err(IrVerifyError::new("record constructor defaults contain a spread")); };
        if remaining.remove(&name) {
            let literal = template.defaults.get(&name).and_then(|index| store.prepared_constants.get(*index as usize))
                .ok_or_else(|| IrVerifyError::new("record constructor default is not declared"))?;
            if !constructor_default_matches(decoder, value.raw() as usize, &literal.0, budget, 0)? {
                return Err(IrVerifyError::new("record constructor default disagrees with its canonical literal"));
            }
        }
    }
    if !remaining.is_empty() { return Err(IrVerifyError::new("record constructor default field is missing")); }
    Ok(())
}

fn actual_constructor_context(
    store: &FullStore, decoder: &FullDecoder<'_>, mut instruction: usize, scheme_scope: &SchemeScope,
    mut slots: body::LexicalScope, scopes: &body::LexicalScopes, effect_scopes: &VerifiedSchemeScopes,
    budget: &mut SchemeInstantiationBudget, depth: usize,
) -> Result<Option<crate::sema::constants::SchemaExpectation<SchemeType>>, IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("record constructor provenance is too deep")); }
    let mut seen = BTreeSet::new();
    loop {
        budget.charge(1)?;
        if seen.len() > 128 || !seen.insert(instruction) { return Err(IrVerifyError::new("record constructor initializer is cyclic or too deep")); }
        match decoder.expression_view(instruction)? {
            schema::ExprView::Param(slot) => {
                if let Some((initializer, scope)) = slots.immutable_initializer_context(scopes, slot, budget)? {
                    instruction = initializer;
                    slots = scope;
                    continue;
                }
                if slots.immutable_slot_type(scopes, slot, budget)?.is_none() { return Ok(None); }
                let Some((owner, owner_scope)) = caller_scheme_for_instruction(store, instruction, &effect_scopes.scopes)? else { return Ok(None); };
                let parameter = bounded(store.scheme(owner)?.params, &store.scheme_params, "record constructor parameter range is invalid")?.get(slot);
                return parameter.and_then(|parameter| parameter.schema).map(|schema| decode_scheme_schema(store, owner_scope, schema, budget, 0)).transpose();
            }
            schema::ExprView::CheckedValue { check: ValueCheckView::RecordConstructor(root), .. } => {
                let root_row = store.scheme_schema_expectations.get(root.index()).ok_or_else(|| IrVerifyError::new("record constructor schema is out of bounds"))?;
                if root_row.constructor_instruction as usize != instruction { return Err(IrVerifyError::new("record constructor schema belongs to another instruction")); }
                let application = decode_scheme_schema(store, scheme_scope, root, budget, 0)?;
                let template = store.scheme_schema_definitions.get(root_row.constructor_template as usize).ok_or_else(|| IrVerifyError::new("record constructor template is out of bounds"))?;
                let [instance] = application.instances.as_slice() else { return Err(IrVerifyError::new("record constructor has no canonical schema application")); };
                if instance.definition.index() != template.definition as usize || instance.arguments.len() != template.parameters.len() {
                    return Err(IrVerifyError::new("record constructor identity or arity disagrees with its canonical template"));
                }
                let scope = constructor_template_scope(store, template)?;
                let substitution = SymbolicCallSubstitution { types: instance.arguments.clone(), rows: Vec::new(), effects: Vec::new() };
                return applications::ApplicationSubstitution::Symbolic(&substitution).schema(store, &scope, template.context, budget).map(Some);
            }
            schema::ExprView::Field { base, name, .. } => {
                let context = actual_constructor_context(store, decoder, base.raw() as usize, scheme_scope, slots, scopes, effect_scopes, budget, depth + 1)?;
                return Ok(context.and_then(|context| context.value_context().children.get(&crate::sema::constants::SchemaComponent::Field(name)).cloned()));
            }
            schema::ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), .. } => {
                if check.schema.is_some() { return Ok(Some(Default::default())); }
                instruction = value.raw() as usize;
            }
            schema::ExprView::Call { function, .. } | schema::ExprView::DirectPureCall { function, .. } => {
                let callee = store.functions.get(function.id.index()).ok_or_else(|| IrVerifyError::new("record constructor call target is invalid"))?;
                let FullCallableContract::Scheme(callee) = callee.contract else {
                    let Some(schema) = store.function_return_schemas.get(function.id.index()).copied().flatten() else { return Ok(None); };
                    let scope = make_scope(store, Vec::new(), Vec::new(), effects::EffectScope::default())?;
                    return decode_scheme_schema(store, &scope, schema, budget, 0).map(Some);
                };
                let callee_scope = effect_scopes.scopes.get(callee.index()).and_then(Option::as_ref)
                    .ok_or_else(|| IrVerifyError::new("record constructor call has no callee binder scope"))?;
                let index = store.call_instantiations.binary_search_by_key(&(instruction as u32), |site| site.instruction)
                    .map_err(|_| IrVerifyError::new("record constructor call has no checked instantiation"))?;
                let arguments = store.call_instantiations[index].arguments;
                let substitution = build_symbolic_substitution(store, callee_scope, scheme_scope,
                    bounded(arguments.type_arguments, &store.call_type_arguments, "record constructor call type arguments are invalid")?,
                    bounded(arguments.row_arguments, &store.call_row_arguments, "record constructor call row arguments are invalid")?,
                    bounded(arguments.effect_arguments, &store.call_effect_arguments, "record constructor call effect arguments are invalid")?, None, budget)?;
                return store.scheme(callee)?.return_schema.map(|schema|
                    applications::ApplicationSubstitution::Symbolic(&substitution).schema(store, callee_scope, schema, budget)).transpose();
            }
            schema::ExprView::ExternalCall { function, .. } => {
                let Some(schema) = store.link_return_schema(function)? else { return Ok(None); };
                let scope = make_scope(store, Vec::new(), Vec::new(), effects::EffectScope::default())?;
                return decode_scheme_schema(store, &scope, schema, budget, 0).map(Some);
            }
            _ => return Ok(None),
        }
    }
}

fn constructor_context_matches(
    effect_scopes: &VerifiedSchemeScopes, actual: &crate::sema::constants::SchemaExpectation<SchemeType>, expected: &crate::sema::constants::SchemaExpectation<SchemeType>,
    budget: &mut SchemeInstantiationBudget, depth: usize,
) -> Result<bool, IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("record constructor context is too deep")); }
    budget.charge(1)?;
    for actual in &actual.instances {
        budget.charge(1)?;
        if let Some(expected) = expected.instances.iter().find(|expected| expected.definition == actual.definition) {
            if actual.arguments.len() != expected.arguments.len() { return Ok(false); }
            if actual.arguments == expected.arguments { continue; }
            let definition = u32::try_from(actual.definition.index()).map_err(|_| IrVerifyError::new("record constructor definition is out of bounds"))?;
            budget.charge(actual.arguments.len().saturating_add(1))?;
            match effect_scopes.constructor_parameters.get(&definition) {
                Some(parameters) => {
                    if parameters.len() != actual.arguments.len() { return Err(IrVerifyError::new("record constructor has no verified parameter roles")); }
                    if actual.arguments.iter().zip(&expected.arguments).zip(parameters).any(|((actual, expected), used)| !used && actual != expected) { return Ok(false); }
                }
                None if actual.arguments.iter().chain(&expected.arguments).any(|argument| argument.closed_ground_type().is_none()) =>
                    return Err(IrVerifyError::new("record constructor field has no independent scoped parameter provenance")),
                None => {}
            }
        }
    }
    for (component, actual) in actual.children.iter() {
        if let Some(expected) = expected.children.get(component)
            && !constructor_context_matches(effect_scopes, actual, expected, budget, depth + 1)? { return Ok(false); }
    }
    Ok(true)
}

fn schema_context_has_scoped_arguments(context: &crate::sema::constants::SchemaExpectation<SchemeType>, budget: &mut SchemeInstantiationBudget, depth: usize) -> Result<bool, IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("record constructor context is too deep")); }
    budget.charge(1)?;
    for instance in &context.instances {
        budget.charge(instance.arguments.len())?;
        if instance.arguments.iter().any(|argument| argument.closed_ground_type().is_none()) { return Ok(true); }
    }
    for child in context.children.values() {
        if schema_context_has_scoped_arguments(child, budget, depth + 1)? { return Ok(true); }
    }
    Ok(false)
}

fn verify_constructor_field_contexts(
    store: &FullStore, decoder: &FullDecoder<'_>, record: usize, context: &crate::sema::constants::SchemaExpectation<SchemeType>,
    scheme_scope: &SchemeScope, slots: &body::LexicalScope, scopes: &body::LexicalScopes,
    effect_scopes: &VerifiedSchemeScopes, budget: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let schema::ExprView::Record(entries) = decoder.expression_view(record)? else { return Err(IrVerifyError::new("record constructor field context has no fresh producer")); };
    for entry in entries {
        let super::decode::RecordEntryView::Field(name, value) = entry? else { return Err(IrVerifyError::new("record constructor field context contains a spread")); };
        let Some(expected) = context.value_context().children.get(&crate::sema::constants::SchemaComponent::Field(name)) else { continue; };
        if !schema_context_has_scoped_arguments(expected, budget, 0)? { continue; }
        match actual_constructor_context(store, decoder, value.raw() as usize, scheme_scope, *slots, scopes, effect_scopes, budget, 0)? {
            Some(actual) if !constructor_context_matches(effect_scopes, actual.value_context(), expected.value_context(), budget, 0)? =>
                return Err(IrVerifyError::new("record constructor argument disagrees with its canonical containing field context")),
            None if schema_context_has_scoped_arguments(expected, budget, 0)? =>
                return Err(IrVerifyError::new("record constructor field has no independent scoped schema provenance")),
            _ => {}
        }
    }
    Ok(())
}

fn record_constructor_roots(store: &FullStore, scopes: &[Option<SchemeScope>]) -> Result<BTreeMap<usize, Vec<(u32, super::schemes::FullSchemeSchemaExpectationId)>>, IrVerifyError> {
    let mut roots = BTreeMap::<_, Vec<_>>::new();
    for (instruction, tag) in store.tags.iter().enumerate() {
        if *tag != FullTag::ExprCheckedValue { continue; }
        let payload = store.payload(store.data[instruction].range())?;
        if payload.get(1) != Some(&(super::decode::ValueCheckTag::RecordConstructor as u32)) { continue; }
        let schema = super::schemes::FullSchemeSchemaExpectationId::from_raw(*payload.get(2).ok_or_else(|| IrVerifyError::new("record constructor schema is absent"))?)?;
        let (owner, _) = caller_scheme_for_instruction(store, instruction, scopes)?.ok_or_else(|| IrVerifyError::new("record constructor has no generic owner"))?;
        roots.entry(owner.index()).or_default().push((u32::try_from(instruction).map_err(|_| IrVerifyError::new("record constructor instruction is out of bounds"))?, schema));
    }
    Ok(roots)
}

fn holds_union_member<T>(schema: &crate::sema::constants::SchemaExpectation<T>) -> bool {
    schema.children.iter().any(|(component, child)|
        matches!(component, crate::sema::constants::SchemaComponent::UnionMember(_)) || holds_union_member(child))
}

fn verify_schema_positions(
    schema: &crate::sema::constants::SchemaExpectation<SchemeType>,
    ty: &SchemeType,
    depth: usize,
) -> Result<(), IrVerifyError> {
    use crate::sema::constants::SchemaComponent;
    if depth > 128 { return Err(IrVerifyError::new("scheme schema expectation graph is cyclic")); }
    let mut ty = ty;
    let peeled;
    while let SchemeType::Validated(_, base) = ty { ty = base; }
    if let SchemeType::Ground(Type::Validated(validated)) = ty {
        let mut base = validated.base();
        while let Type::Validated(validated) = base { base = validated.base(); }
        peeled = SchemeType::Ground(base.clone());
        ty = &peeled;
    }
    for (component, child) in schema.children.iter() {
        let child_ty = match (component, ty) {
            (SchemaComponent::UnionMember(index), SchemeType::Union(members)) => Some(members.get(*index as usize).cloned()
                .ok_or_else(|| IrVerifyError::new("scheme schema union member position is out of range"))?),
            (SchemaComponent::UnionMember(index), SchemeType::Ground(Type::Union(members))) => Some(members.get(*index as usize)
                .map(|member| SchemeType::Ground(member.clone()))
                .ok_or_else(|| IrVerifyError::new("scheme schema union member position is out of range"))?),
            (SchemaComponent::UnionMember(_), SchemeType::Parameter(_) | SchemeType::SchemeCallable(_)) => None,
            (SchemaComponent::UnionMember(_), _) => return Err(IrVerifyError::new("scheme schema union member has no union parent")),
            (SchemaComponent::Item, SchemeType::List(item)) | (SchemaComponent::Optional, SchemeType::Optional(item))
            | (SchemaComponent::Key, SchemeType::Map(item, _)) | (SchemaComponent::Value, SchemeType::Map(_, item))
            | (SchemaComponent::Success, SchemeType::Result(item, _)) | (SchemaComponent::Error, SchemeType::Result(_, item)) => Some(item.as_ref().clone()),
            (SchemaComponent::Field(name), SchemeType::Record { fields, .. }) => fields.get(name).cloned(),
            (SchemaComponent::CallableParameter(name), SchemeType::Callable { monotype, .. }) =>
                monotype.params().iter().find(|parameter| parameter.name == *name).map(|parameter| parameter.ty.clone()),
            (SchemaComponent::CallableReturn, SchemeType::Callable { monotype, .. }) => Some(monotype.return_type().clone()),
            (component, SchemeType::Ground(ty)) => match (component, ty) {
                (SchemaComponent::Field(name), Type::Record(fields)) => fields.get(name),
                (SchemaComponent::Field(name), Type::Module(exports)) => exports.get(name).and_then(|export| match export {
                    crate::sema::types::ModuleExportType::Value { ty, .. } => Some(ty),
                    _ => None,
                }),
                (SchemaComponent::CallableParameter(name), Type::Callable(callable)) =>
                    callable.sig.params.iter().find(|parameter| parameter.name == *name).map(|parameter| &parameter.ty),
                (SchemaComponent::CallableReturn, Type::Callable(callable)) => Some(callable.sig.return_ty.as_ref()),
                (SchemaComponent::Item, Type::List(item)) | (SchemaComponent::Optional, Type::Optional(item))
                | (SchemaComponent::Success, Type::Result(item, _)) | (SchemaComponent::Error, Type::Result(_, item))
                | (SchemaComponent::Value, Type::Map(_, item)) | (SchemaComponent::Key, Type::Map(item, _)) => Some(item.as_ref()),
                _ => None,
            }.map(|ty| SchemeType::Ground(ty.clone())),
            _ => None,
        };
        if let Some(child_ty) = child_ty { verify_schema_positions(child, &child_ty, depth + 1)?; }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum SchemaRootOwner { Header, SchemeParameter(usize, u32), SchemeResult(usize), Constructor(u32), GroundReturn(IrFunctionId), GroundParameter(IrFunctionId, u32), Requirement(u32) }

fn verify_schema_expectation(
    store: &FullStore,
    id: super::schemes::FullSchemeSchemaExpectationId,
    coverage: &mut SchemaCoverage,
    active: &mut BTreeSet<usize>,
    owner: SchemaRootOwner,
    depth: usize,
) -> Result<bool, IrVerifyError> {
    if depth > 128 || !active.insert(id.index()) {
        return Err(IrVerifyError::new("scheme schema expectation graph is cyclic"));
    }
    let Some(expectation_covered) = coverage.expectations.get_mut(id.index()) else {
        return Err(IrVerifyError::new("scheme schema expectation id is out of bounds"));
    };
    if *expectation_covered {
        return Err(IrVerifyError::new("scheme schema expectation is shared by multiple owners"));
    }
    *expectation_covered = true;
    let expectation = store
        .scheme_schema_expectations
        .get(id.index())
        .ok_or_else(|| IrVerifyError::new("scheme schema expectation id is out of bounds"))?;
    let constructor = match owner { SchemaRootOwner::Constructor(instruction) => Some(instruction), _ => None };
    let ground_return = match owner { SchemaRootOwner::GroundReturn(function) => Some(function), _ => None };
    let (scheme_owner, scheme_parameter) = match owner {
        SchemaRootOwner::SchemeParameter(scheme, slot) => (u32::try_from(scheme).map_err(|_| IrVerifyError::new("scheme schema owner overflows"))?, slot),
        SchemaRootOwner::SchemeResult(scheme) => (u32::try_from(scheme).map_err(|_| IrVerifyError::new("scheme schema owner overflows"))?, IR_NONE),
        _ => (IR_NONE, IR_NONE),
    };
    if expectation.scheme_owner != scheme_owner || expectation.scheme_parameter != scheme_parameter {
        return Err(IrVerifyError::new("scheme schema belongs to another callable boundary"));
    }
    let requirement_owner = match owner { SchemaRootOwner::Requirement(index) => index, _ => IR_NONE };
    if expectation.requirement_owner != requirement_owner {
        return Err(IrVerifyError::new("schema belongs to another requirement boundary"));
    }
    if expectation.ground_return_function != ground_return { return Err(IrVerifyError::new("ground return schema belongs to another function")); }
    let (ground_parameter_function, ground_parameter_slot) = match owner {
        SchemaRootOwner::GroundParameter(function, slot) => (Some(function), slot),
        _ => (None, IR_NONE),
    };
    if expectation.ground_parameter_function != ground_parameter_function || expectation.ground_parameter_slot != ground_parameter_slot {
        return Err(IrVerifyError::new("ground parameter schema belongs to another function or slot"));
    }
    if expectation.constructor_instruction != constructor.unwrap_or(IR_NONE) { return Err(IrVerifyError::new("record constructor schema belongs to another instruction")); }
    match constructor {
        Some(_) => {
            let template = store.scheme_schema_definitions.get(expectation.constructor_template as usize)
                .ok_or_else(|| IrVerifyError::new("record constructor template is out of bounds"))?;
            constructor_template_scope(store, template)?;
            if expectation.constructor_defaults.windows(2).any(|pair| pair[0] >= pair[1])
                || template.defaults.values().any(|index| store.prepared_constants.get(*index as usize).is_none())
                || expectation.constructor_defaults.iter().any(|field| !template.defaults.contains_key(field))
            { return Err(IrVerifyError::new("record constructor template contract is invalid")); }
        }
        None if expectation.constructor_template != IR_NONE || !expectation.constructor_defaults.is_empty() =>
            return Err(IrVerifyError::new("header schema contains constructor application evidence")),
        None => {}
    }

    let instances = mark_range(
        expectation.instances,
        &store.scheme_schema_instances,
        &mut coverage.instances,
        "scheme schema instance range is invalid",
    )?;
    for type_id in instances {
        if type_id.definition == IR_NONE {
            return Err(IrVerifyError::new("scheme schema definition id is invalid"));
        }
        let arguments = mark_range(
            type_id.arguments,
            &store.scheme_schema_arguments,
            &mut coverage.arguments,
            "scheme schema argument range is invalid",
        )?;
        for &argument in arguments {
            store.scheme_type(argument)?;
        }
    }
    let children = mark_range(
        expectation.children,
        &store.scheme_schema_children,
        &mut coverage.children,
        "scheme schema child range is invalid",
    )?;
    let mut previous = None;
    let mut union_member = false;
    for child in children {
        if child.reserved != [0; 3] {
            return Err(IrVerifyError::new("scheme schema child has reserved bits set"));
        }
        let (name, member) = match child.component {
            super::schema::FullSchemeSchemaComponentTag::Field | super::schema::FullSchemeSchemaComponentTag::CallableParameter => {
                let text = store.string(child.name)?;
                if text.is_empty() {
                    return Err(IrVerifyError::new("scheme schema field is empty"));
                }
                (Some(Name::intern(text)), 0)
            }
            super::schema::FullSchemeSchemaComponentTag::UnionMember if child.name == IR_NONE => {
                return Err(IrVerifyError::new("scheme schema union member has no position"));
            }
            super::schema::FullSchemeSchemaComponentTag::UnionMember => { union_member = true; (None, child.name) }
            _ if child.name == IR_NONE => (None, 0),
            _ => return Err(IrVerifyError::new("scheme schema child name is invalid")),
        };
        let component = (child.component as u8, name, member);
        if previous.is_some_and(|previous| previous >= component) {
            return Err(IrVerifyError::new("scheme schema children are duplicated or unsorted"));
        }
        previous = Some(component);
        union_member |= verify_schema_expectation(store, child.expectation, coverage, active, SchemaRootOwner::Header, depth + 1)?;
    }
    active.remove(&id.index());
    Ok(union_member)
}

fn verify_scheme_body_facts(
    store: &FullStore,
    scopes: &[Option<SchemeScope>],
    producer_index: &GroundProducerIndex,
    function_signatures: &Rc<super::FunctionSignatureIndex>,
) -> Result<producers::SchemeProducerRequests, IrVerifyError> {
    let mut requests = producers::SchemeProducerRequests::default();
    let mut covered = vec![false; store.scheme_body_facts.len()];
    let mut registered_coverage = BTreeSet::new();
    let mut owners = vec![None; scopes.len()];
    for (index, function) in store.functions.iter().enumerate() {
        if let FullCallableContract::Scheme(scheme) = function.contract {
            let owner = owners.get_mut(scheme.index()).ok_or_else(|| IrVerifyError::new("generic scheme owner is out of bounds"))?;
            if owner.replace(index).is_some() { return Err(IrVerifyError::new("generic scheme has multiple function owners")); }
        }
    }
    for (scheme_index, scope) in scopes.iter().enumerate() {
        let Some(scope) = scope else { continue };
        let scheme_id = FullSchemeId::from_raw(u32::try_from(scheme_index).map_err(|_| IrVerifyError::new("full scheme id is out of bounds"))?)?;
        let scheme = store.scheme(scheme_id)?;
        let function_index = owners[scheme_index].ok_or_else(|| IrVerifyError::new("generic scheme has no function owner"))?;
        let _verifying = super::super::Verifying::function(function_index);
        let function_id = IrFunctionId::new(function_index).map_err(|_| IrVerifyError::new("generic function id is invalid"))?;
        let function = store.functions[function_index];
        let instruction_range = store.function_instruction_range(function_index)?;
        let facts_range = scheme.body_facts.bounds(store.scheme_body_facts.len()).ok_or_else(|| IrVerifyError::new("scheme body fact range is invalid"))?;
        let mut budget = SchemeInstantiationBudget::new(store);
        let mut types = BTreeMap::new();
        let mut noncompleting = BTreeSet::new();
        let mut constructors = BTreeMap::new();
        let mut operation_sites = BTreeMap::new();
        let mut method_sites = BTreeMap::new();
        let mut wrapper_sites = BTreeMap::new();
        let mut completion_sources = BTreeMap::new();
        let mut tails = BTreeMap::new();
        let mut declarations = BTreeMap::new();
        let mut assignment_types = BTreeMap::new();
        let mut previous_fact = None;
        for (offset, fact) in store.scheme_body_facts[facts_range.clone()].iter().enumerate() {
            budget.charge(1)?;
            let key = (fact.instruction, fact.kind() as u8);
            if previous_fact == Some(key) { return Err(IrVerifyError::new("generic body fact is duplicated")); }
            if previous_fact.is_some_and(|previous| previous > key) { return Err(IrVerifyError::new("generic body fact order is invalid")); }
            previous_fact = Some(key);
            covered[facts_range.start + offset] = true;
            let instruction = fact.instruction as usize;
            if fact.function != function_id || !instruction_range.contains(&instruction) { return Err(IrVerifyError::new("generic body fact has invalid ownership")); }
            if fact.value == super::schemes::FullSchemeBodyFactValue::NoCompletion {
                if !noncompleting.insert(instruction) { return Err(IrVerifyError::new("generic completion fact is duplicated")); }
                continue;
            }
            if matches!(fact.value, super::schemes::FullSchemeBodyFactValue::GuardScope(_)) { continue; }
            let active_scope = scope.at_instruction(instruction)?;
            let scope = &active_scope;
            if let super::schemes::FullSchemeBodyFactValue::Operation(ordinal) = fact.value {
                if !matches!(store.tags[instruction], FullTag::ExprBinary | FullTag::ExprTargetVariant | FullTag::ExprField | FullTag::ExprIndex | FullTag::ExprSlice | FullTag::ExprRecord | FullTag::ExprCheckedValue) || ordinal >= scope.operations.len || operation_sites.insert(instruction, ordinal).is_some() { return Err(IrVerifyError::new("body operation has invalid or duplicated ownership")); }
                continue;
            }
            if let super::schemes::FullSchemeBodyFactValue::Method(ordinal) = fact.value {
                let expected_tag = match bounded(scope.methods, &store.scheme_methods, "scheme method range is invalid")?.get(ordinal as usize).map(|method| method.kind) {
                    Some(crate::sema::schemes::MethodRequirementKind::Function(_)) => FullTag::ExprModuleCall,
                    _ => FullTag::ExprMethod,
                };
                if store.tags[instruction] != expected_tag || ordinal >= scope.methods.len || method_sites.insert(instruction, ordinal).is_some() {
                    return Err(IrVerifyError::new("body method has invalid or duplicated ownership"));
                }
                continue;
            }
            if let super::schemes::FullSchemeBodyFactValue::Wrapper(ordinal) = fact.value {
                if ordinal >= scope.wrappers.len || wrapper_sites.insert(instruction, ordinal).is_some() { return Err(IrVerifyError::new("body wrapper has invalid or duplicated ownership")); }
                let requirement = bounded(scope.wrappers, &store.scheme_wrappers, "scheme wrapper range is invalid")?[ordinal as usize];
                let tag = match requirement {
                    super::schemes::FullWrapper::Propagation { .. } => FullTag::ExprTry,
                    super::schemes::FullWrapper::Field { .. } => FullTag::ExprField,
                    super::schemes::FullWrapper::Fallback { .. } => FullTag::ExprResultFallback,
                    super::schemes::FullWrapper::Handler { .. } => FullTag::ExprMatch,
                    super::schemes::FullWrapper::KeyValidation { operation, .. } => {
                        let operations = bounded(scope.operations, &store.scheme_operations, "key validation operation range is invalid")?;
                        match operations.get(operation as usize) {
                            Some(super::schemes::FullSealedOperation::Index { .. }) => FullTag::ExprIndex,
                            Some(super::schemes::FullSealedOperation::Membership { .. }) => FullTag::ExprBinary,
                            Some(super::schemes::FullSealedOperation::MapKey { .. }) => FullTag::ExprCheckedValue,
                            _ => return Err(IrVerifyError::new("key validation names another operation")),
                        }
                    },
                    super::schemes::FullWrapper::Capture { .. } if matches!(store.tags[instruction], FullTag::ExprCapture | FullTag::ExprRetry) => store.tags[instruction],
                    super::schemes::FullWrapper::Capture { .. } => return Err(IrVerifyError::new("capture wrapper has no capture instruction")),
                    super::schemes::FullWrapper::ProcCompletion { .. } => return Err(IrVerifyError::new("proc completion relationship has no executable instruction")),
                };
                if store.tags[instruction] != tag { return Err(IrVerifyError::new("body wrapper disagrees with its instruction")); }
                continue;
            }
            if let Some(source) = fact.value.completion_source() {
                let producer = source.producer as usize;
                if store.tags[instruction] != FullTag::StmtReturn
                    || producer == instruction
                    || !instruction_range.contains(&producer)
                    || store.tags[producer].kind() != schema::InstructionKind::Expr
                    || completion_sources.insert(instruction, source).is_some()
                {
                    return Err(IrVerifyError::new("generic completion source has invalid or duplicated ownership"));
                }
                continue;
            }
            let Some(type_id) = fact.ty() else {
                if store.tags[instruction].kind() != schema::InstructionKind::Expr || constructors.insert(instruction, fact.kind()).is_some() { return Err(IrVerifyError::new("constructor body fact has invalid or duplicated ownership")); }
                continue;
            };
            let ty = decode_scheme_type(store, scope, type_id, &mut budget, 0)?;
            match fact.kind() {
                FullSchemeBodyFactKind::Expression if store.tags[instruction].kind() == schema::InstructionKind::Expr => {
                    if types.insert(instruction, ty).is_some() { return Err(IrVerifyError::new("generic body expression fact is duplicated")); }
                }
                FullSchemeBodyFactKind::Tail if store.tags[instruction] == FullTag::StmtReturn => {
                    if tails.insert(instruction, ty).is_some() { return Err(IrVerifyError::new("generic body tail fact is duplicated")); }
                }
                FullSchemeBodyFactKind::Assignment if store.tags[instruction] == FullTag::StmtAssignPath => {
                    if assignment_types.insert(instruction, ty).is_some() { return Err(IrVerifyError::new("generic assignment type fact is duplicated")); }
                }
                FullSchemeBodyFactKind::LocalImmutable | FullSchemeBodyFactKind::LocalMutable if matches!(store.tags[instruction], FullTag::StmtLet | FullTag::StmtLetRecord) => {
                    if declarations.insert(instruction, (ty, fact.kind() == FullSchemeBodyFactKind::LocalMutable)).is_some() { return Err(IrVerifyError::new("generic local declaration fact is duplicated")); }
                }
                _ => return Err(IrVerifyError::new("generic body fact has an invalid instruction kind")),
            }
        }
        let mut decoder = decoder_for_function(store, function_index)?;
        decoder.function_signature_index = Some(Rc::clone(function_signatures));
        decoder.producer_demand = producer_index.demand();
        let producer_prefix = producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?;
        decoder.borrowed_instruction_parents = producer_prefix.as_ref().map(ProducerPrefixContext::instruction_forest);
        guards::verify_body_sources(store, &decoder, scope, &types, producer_prefix.as_ref(), &mut budget)?;
        if completion_sources.values().any(|source| !types.contains_key(&(source.producer as usize))) {
            return Err(IrVerifyError::new("generic completion source has no authenticated producer type"));
        }
        let operations = bounded(scope.operations, &store.scheme_operations, "scheme operation range is invalid")?;
        let mut membership_checks = BTreeMap::new();
        for (&instruction, &ordinal) in &operation_sites {
            budget.charge(1)?;
            let active_scope = scope.at_instruction(instruction)?;
            let operations = bounded(active_scope.operations, &store.scheme_operations, "scheme operation range is invalid")?;
            if !matches!(operations[ordinal as usize], super::schemes::FullSealedOperation::Membership { .. }) { continue; }
            let schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::In | crate::syntax::node::BinaryOp::NotIn, left, .. } = decoder.expression_view(instruction)? else {
                return Err(IrVerifyError::new("membership requirement has no physical membership operation"));
            };
            let schema::ExprView::CheckedValue { check: ValueCheckView::MembershipKey(actual), .. } = decoder.expression_view(left.raw() as usize)? else {
                return Err(IrVerifyError::new("membership operation has no selected key check"));
            };
            if actual != ordinal || membership_checks.insert(left.raw() as usize, ordinal).is_some() {
                return Err(IrVerifyError::new("membership key check differs from its operation"));
            }
        }
        budget.charge(operations.len())?;
        let guard_rows = scheme.guards.bounds(store.scheme_guards.len()).ok_or_else(|| IrVerifyError::new("scheme guard range is invalid"))?;
        let mut packs = std::iter::once(scheme.operations).chain(store.scheme_guards[guard_rows].iter().map(|guard| guard.operations));
        if packs.try_fold(false, |found, pack| Ok::<_, IrVerifyError>(found || bounded(pack, &store.scheme_operations, "scheme operation range is invalid")?.iter().any(|operation| matches!(operation, super::schemes::FullSealedOperation::Membership { .. }))))? {
            for &instruction in types.keys() {
                budget.charge(1)?;
                if let schema::ExprView::CheckedValue { check: ValueCheckView::MembershipKey(ordinal), .. } = decoder.expression_view(instruction)?
                    && membership_checks.remove(&instruction) != Some(ordinal)
                { return Err(IrVerifyError::new("membership key check has no unique physical operation")); }
            }
        }
        if !membership_checks.is_empty() { return Err(IrVerifyError::new("membership key check has no body type")); }
        let mut method_key_checks = BTreeSet::new();
        for &instruction in method_sites.keys() {
            if let schema::ExprView::Method { args, .. } = decoder.expression_view(instruction)? {
                for argument in args {
                    let argument = argument?.raw() as usize;
                    if matches!(decoder.expression_view(argument)?, schema::ExprView::CheckedValue { check: ValueCheckView::MapKey(_), .. }) {
                        method_key_checks.insert(argument);
                    }
                }
            }
        }
        for instruction in instruction_range.clone() {
            if let Ok(schema::StmtView::AssignPath { path, .. }) = decoder.statement_view(instruction) {
                for step in path {
                    if let super::decode::AssignStepView::IndexStore(index, _) = step? {
                        let index = index.raw() as usize;
                        if matches!(decoder.expression_view(index)?, schema::ExprView::CheckedValue { check: ValueCheckView::MapKey(_), .. }) {
                            method_key_checks.insert(index);
                        }
                    }
                }
            }
        }
        for &instruction in types.keys() {
            if let schema::ExprView::CheckedValue { check: ValueCheckView::MapKey(ordinal), .. } = decoder.expression_view(instruction)? {
                if operation_sites.get(&instruction) != Some(&ordinal) { return Err(IrVerifyError::new("map key check has no authenticated operation")); }
                let active_scope = scope.at_instruction(instruction)?;
                let encoded = *bounded(active_scope.operations, &store.scheme_operations, "map key operation range is invalid")?.get(ordinal as usize).ok_or_else(|| IrVerifyError::new("map key operation is out of scope"))?;
                let operation = operations::decode(store, &active_scope, encoded, &applications::ApplicationSubstitution::Identity, &mut budget)?;
                let crate::sema::sealed_operation::SealedOperation::MapKey { receiver, .. } = operation else { return Err(IrVerifyError::new("map key check names another operation")); };
                let unsigned_map = match &receiver {
                    SchemeType::Map(key, _) => body_type_matches_ground(key, &Type::UInt),
                    SchemeType::Ground(Type::Map(key, _)) => **key == Type::UInt,
                    _ => false,
                };
                if !unsigned_map && !method_key_checks.contains(&instruction) { return Err(IrVerifyError::new("conditional map key check has no retained method")); }
            }
        }
        let mut slots = BTreeMap::new();
        for (slot, parameter) in bounded(scheme.params, &store.scheme_params, "scheme parameter range is invalid")?.iter().enumerate() {
            slots.insert(slot, body::InitialBinding { ty: decode_scheme_type(store, scope, parameter.ty, &mut budget, 0)?, mutable: false, access: body::BindingAccess::Value, capture_use: None });
        }
        for capture in bounded(function.captures, &store.captures, "generic capture range is invalid")? {
            let slot = (capture.slot_and_flags & !(1 << 31)) as usize;
            let capture_use = store.capture_use_span(capture);
            let ty = store.semantic.to_type_with_budget(capture.type_id, &mut budget.semantic_types)?;
            ensure_closed_type(&ty)?;
            let namespace = capture.slot_and_flags & (1 << 31) == 0 && matches!(&ty, Type::Module(_))
                && producer_index.static_namespace_capture(store, capture.binding_identity, &ty, &mut budget)?;
            if ty.may_hold_resource() && !namespace && !(capture.slot_and_flags & (1 << 31) == 0 && matches!(&ty, Type::Record(_))) { return Err(IrVerifyError::at(capture_use, "generic body captures resource state")); }
            if namespace && producer_index.demand() != crate::runtime::eval::ProducerDemand::Needed { return Err(IrVerifyError::new("generic callable namespace has no mandatory storage proof")); }
            if matches!(&ty, Type::Record(_)) && producer_index.demand() != crate::runtime::eval::ProducerDemand::Needed { return Err(IrVerifyError::new("generic record capture has no mandatory literal payload proof")); }
            if capture.slot_and_flags & (1 << 31) != 0 {
                if producer_index.demand() != crate::runtime::eval::ProducerDemand::Needed { return Err(IrVerifyError::new("mutable generic capture has no mandatory storage proof")); }
            } else {
                match decoder.checked_slot_type(slot)? {
                    Some(actual) => {
                        if store.semantic.to_type_with_budget(actual, &mut budget.semantic_types)? != ty { return Err(IrVerifyError::new("generic capture type disagrees with its lexical writer")); }
                    }
                    None if producer_index.demand() == crate::runtime::eval::ProducerDemand::Needed => {
                        budget.charge_clone(&ty)?;
                        requests.capture_writers.push((capture.binding_identity, ty.clone()));
                    }
                    None => return Err(IrVerifyError::new("generic capture has no authenticated lexical writer type")),
                }
            }
            if slots.insert(slot, body::InitialBinding { ty: SchemeType::Ground(ty), mutable: capture.slot_and_flags & (1 << 31) != 0, access: if namespace { body::BindingAccess::StaticCallableNamespace } else { body::BindingAccess::Value }, capture_use }).is_some() { return Err(IrVerifyError::new("generic capture shares a parameter slot")); }
        }
        let body_id = IrBlockId::from_raw(function.body).ok_or_else(|| IrVerifyError::new("generic body block is invalid"))?;
        let block = store.blocks.get(body_id.index()).ok_or_else(|| IrVerifyError::new("generic body block is out of bounds"))?;
        let statements = store.payload(block.instructions)?;
        let expected_return = decode_scheme_type(store, scope, scheme.return_type, &mut budget, 0)?;
        if noncompleting.iter().any(|instruction| types.contains_key(instruction) || constructors.contains_key(instruction)) {
            return Err(IrVerifyError::new("generic completion fact overlaps a value fact"));
        }
        let completion_group = wrappers::verify_completion_groups(store, scheme, scope, &wrapper_sites, &expected_return, &mut budget)?;
        let analysis = producer_index.scheme_return_analysis(function_id)?;
        let mut constant_budget = SchemeInstantiationBudget::for_prepared_constants(store, producer_index.scheme_prepared_constant_work(function_id)?);
        let body::BodyProof { expressions: visited, writers, statements: visited_statements, streams: stream_sources, captures, applications, checked_accumulators, completion_contributions, callable_projections } = body::verify_body(store, &decoder, &types, &noncompleting, &constructors, &operation_sites, &method_sites, &wrapper_sites, &mut completion_sources, &mut tails, &mut declarations, &mut assignment_types, slots, scope, producer_index.scheme_scopes(store)?, &expected_return, completion_group, statements.iter().skip(1).map(|raw| *raw as usize).collect(), &analysis, producer_index, &mut registered_coverage, &mut budget, &mut constant_budget)?;
        let slot_facts = bounded(function.slot_type_facts, &store.slot_type_facts, "generic slot type fact range is invalid")?;
        for (slot, &raw) in slot_facts.iter().enumerate().filter(|(_, raw)| **raw != IR_NONE) {
            let ty = TypeId::from_raw(raw).ok_or_else(|| IrVerifyError::new("generic slot type fact is invalid"))?;
            let ground = store.semantic.to_type_with_budget(ty, &mut budget.semantic_types)?;
            let actual = writers.get(&slot).ok_or_else(|| IrVerifyError::new("generic slot type fact has no initialized writer"))?;
            let equal = match actual {
                SchemeType::Ground(actual) => actual == &ground,
                actual => actual.closed_ground_type().is_some_and(|actual| actual == ground),
            };
            if !equal { return Err(IrVerifyError::new("generic slot type fact disagrees with its initialized value")); }
        }
        if operation_sites.keys().any(|instruction| !visited.contains(instruction)) { return Err(IrVerifyError::new("generic body operation has no authenticated expression")); }
        if method_sites.keys().any(|instruction| !visited.contains(instruction)) { return Err(IrVerifyError::new("generic body method has no authenticated expression")); }
        if wrapper_sites.keys().any(|instruction| !visited.contains(instruction)) { return Err(IrVerifyError::new("generic body wrapper has no authenticated expression")); }
        if !tails.is_empty() || !declarations.is_empty() || !assignment_types.is_empty() || visited.len() != types.len() + constructors.len() + noncompleting.len() { return Err(IrVerifyError::new("generic body contains an unchecked or escaped expression")); }
        let mut encoded_expressions = BTreeSet::new();
        let mut encoded_statements = BTreeSet::new();
        for instruction in instruction_range {
            budget.charge(1)?;
            match store.tags[instruction].kind() {
                schema::InstructionKind::Expr => { encoded_expressions.insert(instruction); }
                schema::InstructionKind::Stmt => { encoded_statements.insert(instruction); }
                _ => return Err(IrVerifyError::new("generic body contains an unchecked scalar instruction")),
            }
        }
        if visited != encoded_expressions || visited_statements != encoded_statements { return Err(IrVerifyError::new("generic body contains an unchecked instruction")); }
        budget.charge(stream_sources.len() + captures.len() + applications.len() + method_sites.len())?;
        requests.streams.extend(stream_sources.into_iter().map(|(source, boundary)| producers::StreamIteration { owner: decoder.owner, source, boundary }));
        requests.captures.extend(captures);
        requests.checked_accumulators.extend(checked_accumulators.into_iter().map(|instruction| (decoder.owner, instruction)));
        requests.callable_projections.extend(callable_projections.into_iter().map(|(instruction, ty)| (decoder.owner, instruction, ty)));
        requests.applications.extend(applications.into_iter().map(|instruction| (decoder.owner, instruction)));
        match completion_group {
            Some(group) => requests.completions.push(producers::CompletionContributionsRequest { owner: decoder.owner, group, actual: completion_contributions }),
            None if completion_contributions.is_empty() => {}
            None => return Err(IrVerifyError::new("generic body has completion contributions without an owner group")),
        }
        requests.methods.extend(method_sites.keys()
            .filter(|instruction| store.tags[**instruction] == FullTag::ExprMethod && !store.registered_calls.contains_key(&(**instruction as u32)))
            .map(|&instruction| (decoder.owner, instruction)));
    }
    if covered.iter().any(|covered| !covered) || store.registered_calls.keys().any(|instruction| !registered_coverage.contains(instruction)) { return Err(IrVerifyError::new("generic body metadata contains unowned rows")); }
    Ok(requests)
}

fn body_types_equal(actual: &SchemeType, expected: &SchemeType) -> bool {
    actual == expected || matches!((actual.closed_ground_type(), expected.closed_ground_type()), (Some(actual), Some(expected)) if actual == expected)
}

fn list_item_matches(actual: &SchemeType, item: &SchemeType, scope: &SchemeScope, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    if body_type_matches(actual, item, budget)? { return Ok(true); }
    if item.closed_ground_type().as_ref() == Some(Type::process_command_argv_item_type()) {
        return scheme_conversion(actual, ValueConversion::ProcessWord, scope, budget);
    }
    Ok(false)
}

fn body_type_matches(actual: &SchemeType, expected: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    if let SchemeType::Optional(inner) = expected {
        budget.charge(1)?;
        if actual == &SchemeType::Ground(Type::Null) { return Ok(true); }
        if !matches!(actual, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_))) { return body_type_matches(actual, inner, budget); }
    }
    if actual == expected { return Ok(true); }
    match (actual.closed_ground_type(), expected.closed_ground_type()) {
        (Some(actual), Some(expected)) => initializer_type_matches_annotation(&actual, &expected, budget, 0),
        _ => Ok(false),
    }
}

fn body_assignment_matches(store: &FullStore, owner: u32, scope: &SchemeScope, actual: &SchemeType, expected: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    Ok(body_type_matches(actual, expected, budget)? || applications::known_argument_assignment_matches(store, owner, scope, actual, expected, budget)?)
}

fn branch_value_matches(store: &FullStore, owner: u32, scope: &SchemeScope, actual: &SchemeType, claimed: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    Ok(body_assignment_matches(store, owner, scope, actual, claimed, budget)? || body::record_width_join_matches(body::BodyTypeRef::Scheme(actual), body::BodyTypeRef::Scheme(claimed), budget, 0)?)
}

fn checked_uint_index_source_key(
    decoder: &FullDecoder<'_>,
    index: super::decode::ExprInstructionId<'_>,
    receiver: &SchemeType,
    physical_key: &SchemeType,
    types: &BTreeMap<usize, SchemeType>,
    slots: &body::LexicalScope,
    scopes: &body::LexicalScopes,
    budget: &mut SchemeInstantiationBudget,
) -> Result<Option<SchemeType>, IrVerifyError> {
    if !receiver.closed_ground_type().is_some_and(|receiver| matches!(receiver.unvalidated(), Type::Map(key, _) if **key == Type::UInt)) {
        return Ok(None);
    }
    if physical_key.closed_ground_type() != Some(Type::UInt) { return Ok(None); }
    let index_instruction = index.raw() as usize;
    let schema::ExprView::Param(slot) = decoder.expression_view(index_instruction)? else { return Ok(None) };
    let Some(initializer) = slots.immutable_initializer(scopes, slot, budget)? else { return Ok(None) };
    let schema::ExprView::Try { value: required, .. } = decoder.expression_view(initializer)? else { return Ok(None) };
    let required_instruction = required.raw() as usize;
    let schema::ExprView::Require { value: source, check, .. } = decoder.expression_view(required_instruction)? else { return Ok(None) };
    if check.schema.is_some() || check.ty.materialize()? != Type::UInt { return Ok(None); }
    let expected_slot = slots.slot_type(scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("UInt index temporary has no lexical type"))?;
    let physical_slot = types.get(&index_instruction).ok_or_else(|| IrVerifyError::new("UInt index temporary has no checked expression type"))?;
    if !body_types_equal(expected_slot, physical_key) || !body_types_equal(physical_slot, physical_key) {
        return Err(IrVerifyError::new("UInt index temporary disagrees with its checked local binding"));
    }
    let required_type = types.get(&required_instruction).ok_or_else(|| IrVerifyError::new("UInt index require has no checked expression type"))?;
    let expected_required = SchemeType::Result(Box::new(SchemeType::Ground(Type::UInt)), Box::new(SchemeType::Ground(Type::Error)));
    if !body_types_equal(required_type, &expected_required) {
        return Err(IrVerifyError::new("UInt index require disagrees with its checked result"));
    }
    let actual = types.get(&(source.raw() as usize)).ok_or_else(|| IrVerifyError::new("UInt index require has no checked source type"))?;
    budget.charge_scheme_clone(actual)?;
    Ok(Some(actual.clone()))
}

#[derive(Clone)]
enum PropagationBoundary {
    ResultError(Arc<SchemeType>),
    ProcErrorEffect { owner: IrFunctionId, scheme: FullSchemeId },
    InferredProcError {
        owner: IrFunctionId,
        scheme: FullSchemeId,
        return_type: SchemeTypeId,
        completion_group: Option<u32>,
    },
    CaptureRelationship { instruction: usize, request: usize },
    StreamProducer(IrFunctionId),
    ProcApplication { owner: IrFunctionId, errors: Arc<[SchemeType]> },
    /// A pure function whose return is not a `Result`: a propagated failure
    /// leaves it the way a proc declared `-> T` fails.
    PureFailure(IrFunctionId),
    Unavailable,
}

impl PropagationBoundary {
    fn for_result(ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<Self, IrVerifyError> {
        let error = match ty {
            SchemeType::Result(_, error) => { budget.charge_scheme_clone(error)?; (**error).clone() }
            SchemeType::Ground(Type::Result(_, error)) => { budget.charge_clone(error)?; SchemeType::Ground((**error).clone()) }
            _ => return Ok(Self::Unavailable),
        };
        Ok(Self::ResultError(Arc::new(error)))
    }

    fn for_scheme_function(store: &FullStore, owner: u32, ty: &SchemeType, scope: &SchemeScope, completion_group: Option<u32>, budget: &mut SchemeInstantiationBudget) -> Result<Self, IrVerifyError> {
        let function_id = IrFunctionId::from_raw(owner).ok_or_else(|| IrVerifyError::new("propagation boundary has no function owner"))?;
        let function = store.functions.get(function_id.index()).ok_or_else(|| IrVerifyError::new("propagation boundary owner is out of bounds"))?;
        let metadata = store.function_metadata.get(function_id.index()).ok_or_else(|| IrVerifyError::new("propagation boundary owner has no metadata"))?;
        if metadata.defaulted_proc_return() {
            let FullCallableContract::Scheme(scheme_id) = function.contract else {
                return Err(IrVerifyError::new("defaulted Proc return has no scheme owner"));
            };
            let scheme = store.scheme(scheme_id)?;
            let actual_return = decode_scheme_type(store, scope, scheme.return_type, budget, 0)?;
            if metadata.callable_kind != crate::sema::types::CallableKind::Proc
                || scheme.callable_kind != crate::sema::types::CallableKind::Proc
                || scheme.explicit_return
                || !body_types_equal(&actual_return, ty)
            {
                return Err(IrVerifyError::new("defaulted Proc return disagrees with its checked scheme"));
            }
            if let Some(ordinal) = completion_group {
                let wrapper = *bounded(scheme.wrappers, &store.scheme_wrappers, "scheme wrapper range is invalid")?.get(ordinal as usize)
                    .ok_or_else(|| IrVerifyError::new("proc completion group ordinal is out of scope"))?;
                if !matches!(wrapper, super::schemes::FullWrapper::ProcCompletion { group, .. } if group == ordinal) {
                    return Err(IrVerifyError::new("proc completion group ordinal is invalid"));
                }
                return Ok(Self::InferredProcError {
                    owner: function_id,
                    scheme: scheme_id,
                    return_type: scheme.return_type,
                    completion_group: Some(ordinal),
                });
            }
            if super::scheme_return_has_generic_error_result(store, scheme.return_type)? {
                return Ok(Self::InferredProcError {
                    owner: function_id,
                    scheme: scheme_id,
                    return_type: scheme.return_type,
                    completion_group: None,
                });
            }
        }
        let boundary = Self::for_function(store, owner, ty, budget)?;
        if !matches!(boundary, Self::Unavailable) { return Ok(boundary); }
        let declaration = store.functions.get(function_id.index()).ok_or_else(|| IrVerifyError::new("application propagation boundary owner is out of bounds"))?;
        let metadata = store.function_metadata.get(function_id.index()).ok_or_else(|| IrVerifyError::new("application propagation boundary has no owner metadata"))?;
        if metadata.callable_kind == crate::sema::types::CallableKind::Pure { return Ok(Self::PureFailure(function_id)); }
        if metadata.callable_kind != crate::sema::types::CallableKind::Proc { return Ok(Self::Unavailable); }
        let FullCallableContract::Scheme(id) = declaration.contract else { return Ok(Self::Unavailable) };
        let scheme = store.scheme(id)?;
        if scheme.callable_kind != crate::sema::types::CallableKind::Proc {
            return Err(IrVerifyError::new("propagation boundary kind disagrees with its actual scheme"));
        }
        let returned = decode_scheme_type(store, scope, scheme.return_type, budget, 0)?;
        if !body_types_equal(&returned, ty) { return Err(IrVerifyError::new("application propagation boundary disagrees with its owner return")); }
        if scheme.explicit_return && scheme_has_known_direct_error_effect(store, scheme)? {
            return Ok(Self::ProcErrorEffect { owner: function_id, scheme: id });
        }
        let instruction_range = store.function_instruction_range(function_id.index())?;
        let first_return = store.scheme_application_returns
            .partition_point(|site| (site.instruction as usize) < instruction_range.start);
        let end_return = store.scheme_application_returns
            .partition_point(|site| (site.instruction as usize) < instruction_range.end);
        let mut errors = Vec::new();
        for site in &store.scheme_application_returns[first_return..end_return] {
            budget.charge(1)?;
            if site.function != function_id {
                return Err(IrVerifyError::new("application propagation return belongs to another function"));
            }
            let application = bounded(scheme.applications, &store.scheme_applications, "application propagation boundary has an invalid requirement range")?
                .get(site.application as usize).and_then(|application| application.invocation())
                .ok_or_else(|| IrVerifyError::new("application propagation return is out of scope"))?;
            let envelope = bounded(application.proc_returns, &store.scheme_proc_returns, "application propagation boundary has an invalid return envelope range")?
                .get(site.envelope as usize)
                .ok_or_else(|| IrVerifyError::new("application propagation return envelope is out of scope"))?;
            let result = decode_scheme_type(store, scope, envelope.result, budget, 0)?;
            if !body_types_equal(&result, ty) {
                return Err(IrVerifyError::new("application propagation return disagrees with its checked owner result"));
            }
            for error in bounded(envelope.propagated_errors, &store.scheme_children, "application propagation boundary has an invalid error range")? {
                budget.charge(1)?;
                errors.push(decode_scheme_type(store, scope, *error, budget, 0)?);
            }
        }
        if errors.is_empty() { return Ok(Self::Unavailable); }
        Ok(Self::ProcApplication { owner: function_id, errors: errors.into() })
    }

    fn for_function(store: &FullStore, owner: u32, ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<Self, IrVerifyError> {
        let function = IrFunctionId::from_raw(owner).ok_or_else(|| IrVerifyError::new("propagation boundary has no function owner"))?;
        let declaration = store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("propagation boundary owner is out of bounds"))?;
        let metadata = store.function_metadata.get(function.index()).ok_or_else(|| IrVerifyError::new("propagation boundary owner has no metadata"))?;
        if let FullCallableContract::Scheme(id) = declaration.contract
            && store.scheme(id)?.callable_kind != metadata.callable_kind { return Err(IrVerifyError::new("propagation boundary kind disagrees with its actual scheme")); }
        if metadata.callable_kind == crate::sema::types::CallableKind::Stream {
            if !matches!(ty, SchemeType::Stream(_) | SchemeType::Ground(Type::Stream(_))) { return Err(IrVerifyError::new("stream propagation boundary has no actual stream return")); }
            return Ok(Self::StreamProducer(function));
        }
        Self::for_result(ty, budget)
    }
}

fn body_propagated_error_matches_owner(store: &FullStore, scope: Option<&SchemeScope>, error: &SchemeType, boundary: &PropagationBoundary, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    let compatible = match boundary {
        PropagationBoundary::ResultError(expected_error) => body_type_matches(error, expected_error, budget)?,
        PropagationBoundary::InferredProcError { owner, scheme: expected_scheme, return_type, completion_group } => {
            let function = store.functions.get(owner.index()).ok_or_else(|| IrVerifyError::new("inferred Proc error boundary owner is out of bounds"))?;
            let metadata = store.function_metadata.get(owner.index()).ok_or_else(|| IrVerifyError::new("inferred Proc error boundary owner has no metadata"))?;
            let FullCallableContract::Scheme(scheme_id) = function.contract else {
                return Err(IrVerifyError::new("inferred Proc error boundary has no scheme owner"));
            };
            let scheme = store.scheme(scheme_id)?;
            if scheme_id != *expected_scheme
                || scheme.return_type != *return_type
                || metadata.callable_kind != crate::sema::types::CallableKind::Proc
                || !metadata.defaulted_proc_return()
                || scheme.callable_kind != crate::sema::types::CallableKind::Proc
                || scheme.explicit_return
                || completion_group.is_none() && !super::scheme_return_has_generic_error_result(store, scheme.return_type)?
            {
                return Err(IrVerifyError::new("inferred Proc error boundary disagrees with its checked scheme"));
            }
            if let Some(group) = completion_group {
                let scope = scope.ok_or_else(|| IrVerifyError::new("inferred Proc completion has no verified scheme scope"))?;
                wrappers::completion_accepts_propagation(store, scope, *group, error, budget)?;
            }
            true
        }
        PropagationBoundary::ProcErrorEffect { owner, scheme: expected_scheme } => {
            let function = store.functions.get(owner.index()).ok_or_else(|| IrVerifyError::new("Proc error-effect boundary owner is out of bounds"))?;
            let metadata = store.function_metadata.get(owner.index()).ok_or_else(|| IrVerifyError::new("Proc error-effect boundary owner has no metadata"))?;
            let FullCallableContract::Scheme(scheme_id) = function.contract else {
                return Err(IrVerifyError::new("Proc error-effect boundary has no scheme owner"));
            };
            let scheme = store.scheme(scheme_id)?;
            if scheme_id != *expected_scheme
                || metadata.callable_kind != crate::sema::types::CallableKind::Proc
                || scheme.callable_kind != crate::sema::types::CallableKind::Proc
                || !scheme.explicit_return
                || !scheme_has_known_direct_error_effect(store, scheme)?
            {
                return Err(IrVerifyError::new("Proc error-effect boundary disagrees with its checked owner"));
            }
            true
        }
        PropagationBoundary::CaptureRelationship { .. } => true,
        PropagationBoundary::StreamProducer(owner) => {
            if !store.function_metadata.get(owner.index()).is_some_and(|metadata| metadata.callable_kind == crate::sema::types::CallableKind::Stream) {
                return Err(IrVerifyError::new("stream propagation boundary has no actual producer owner"));
            }
            // A producer's failure leaves its stream through
            // `runtime_error_from_value`, which keeps an `Error` and turns any
            // other failure value into one, as the checker allows for every
            // propagated error type. A generic error is therefore admitted.
            true
        }
        PropagationBoundary::ProcApplication { owner, errors } => {
            if !store.function_metadata.get(owner.index()).is_some_and(|metadata| metadata.callable_kind == crate::sema::types::CallableKind::Proc) {
                return Err(IrVerifyError::new("application propagation boundary has no actual Proc owner"));
            }
            let mut compatible = false;
            for expected in errors.iter() {
                budget.charge(1)?;
                compatible |= body_type_matches(error, expected, budget)?;
            }
            compatible
        }
        PropagationBoundary::PureFailure(owner) => {
            if !store.function_metadata.get(owner.index()).is_some_and(|metadata| metadata.callable_kind == crate::sema::types::CallableKind::Pure) {
                return Err(IrVerifyError::new("pure failure boundary has no actual pure owner"));
            }
            true
        }
        PropagationBoundary::Unavailable => return Err(IrVerifyError::new("generic propagation has no owner result boundary")),
    };
    if !compatible { return Err(IrVerifyError::new("generic propagated error disagrees with its owner boundary")); }
    Ok(())
}

fn completion_boundary_matches(boundary: &PropagationBoundary, group: Option<u32>) -> bool {
    matches!(boundary, PropagationBoundary::InferredProcError { completion_group: Some(actual), .. } if Some(*actual) == group)
}

/// The checker records one completion failure for each `--accept`, and for
/// each `--timeout` and each redirection of a status form, which then fails
/// instead of yielding its `RunError`.
fn process_completion_policy_count(decoder: &FullDecoder<'_>, instruction: usize, budget: &mut SchemeInstantiationBudget) -> Result<usize, IrVerifyError> {
    let mut count = 0;
    let status_head = |kind| matches!(kind, crate::syntax::node::RunKind::Plain | crate::syntax::node::RunKind::Status);
    match decoder.expression_view(instruction)? {
        schema::ExprView::RunCapture(run) => {
            let tail = run.operands.tail;
            for option in run.operands.options {
                budget.charge(1)?;
                match option? {
                    super::decode::RunOptionView::Accept(_) => count += 1,
                    super::decode::RunOptionView::Timeout(_) if status_head(run.kind) => count += 1,
                    _ => {}
                }
            }
            if status_head(run.kind) { count += redirection_count(tail, budget)?; }
        }
        schema::ExprView::RunPipeline { mut segments, .. } => {
            let mut head = None;
            for segment in &mut segments {
                budget.charge(1)?;
                let segment = segment?;
                let head = *head.get_or_insert(segment.kind);
                let tail = segment.operands.tail;
                for option in segment.operands.options {
                    budget.charge(1)?;
                    match option? {
                        super::decode::RunOptionView::Accept(_) => count += 1,
                        super::decode::RunOptionView::Timeout(_) if status_head(head) => count += 1,
                        _ => {}
                    }
                }
                if status_head(head) { count += redirection_count(tail, budget)?; }
            }
        }
        _ => {}
    }
    Ok(count)
}

fn redirection_count<'view>(tail: impl IntoIterator<Item = Result<super::decode::RunTailOperandView<'view>, IrVerifyError>>, budget: &mut SchemeInstantiationBudget) -> Result<usize, IrVerifyError> {
    let mut count = 0;
    for operand in tail {
        budget.charge(1)?;
        if matches!(operand?, super::decode::RunTailOperandView::Redirection(_)) { count += 1; }
    }
    Ok(count)
}

fn scheme_has_known_direct_error_effect(store: &FullStore, scheme: &FullScheme) -> Result<bool, IrVerifyError> {
    if !scheme.effects.known {
        return Ok(false);
    }
    let direct = bounded(scheme.effects.direct, &store.scheme_effects, "scheme direct effect range is invalid")?;
    Ok(direct.contains(&crate::syntax::node::Effect::Error))
}

fn body_ordering_matches(store: &FullStore, scope: &SchemeScope, left: &SchemeType, right: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    if left.closed_ground_type().is_none() && right.closed_ground_type().is_none() {
        if !body_types_equal(left, right) { return Err(IrVerifyError::new("generic ordering operands have incompatible domains")); }
        return operations::verify_key_domain(store, scope, crate::sema::sealed_operation::TypeDomain::OrderingOperand, left, budget);
    }
    let left = left.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic ordering operand has no closed domain"))?;
    let right = right.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic ordering operand has no closed domain"))?;
    if !left.can_be_ordering_operand() || !right.can_be_ordering_operand() || !right.unvalidated().matches_expected(left.unvalidated()) { return Err(IrVerifyError::new("generic ordering operands have incompatible domains")); }
    Ok(())
}

fn body_equality_matches(left: &SchemeType, right: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    budget.charge(1)?;
    if body_types_equal(left, right) { return Ok(true); }
    budget.charge_scheme_clone(left)?;
    budget.charge_scheme_clone(right)?;
    if let (Some(left), Some(right)) = (left.closed_ground_type(), right.closed_ground_type()) {
        budget.charge_clone(&left)?;
        budget.charge_clone(&right)?;
        return Ok(left.may_equal(&right));
    }
    match (left, right) {
        (SchemeType::Ground(Type::Any), _) | (_, SchemeType::Ground(Type::Any)) => Ok(true),
        (SchemeType::Parameter(_), SchemeType::Ground(Type::Null))
        | (SchemeType::Ground(Type::Null), SchemeType::Parameter(_)) => Ok(true),
        (SchemeType::Validated(_, inner), right) => body_equality_matches(inner, right, budget),
        (left, SchemeType::Validated(_, inner)) => body_equality_matches(left, inner, budget),
        (SchemeType::Optional(_), SchemeType::Ground(Type::Null)) | (SchemeType::Ground(Type::Null), SchemeType::Optional(_)) => Ok(true),
        (SchemeType::Optional(left), SchemeType::Optional(right)) => body_equality_matches(left, right, budget),
        (SchemeType::Optional(left), right) => body_equality_matches(left, right, budget),
        (left, SchemeType::Optional(right)) => body_equality_matches(left, right, budget),
        _ => Ok(false),
    }
}

fn body_type_matches_ground(actual: &SchemeType, expected: &Type) -> bool {
    if let Some(actual) = actual.closed_ground_type() { return actual.matches_expected(expected); }
    match (actual, expected) {
        (SchemeType::Record { fields, .. }, Type::Record(expected)) => expected.iter().all(|(name, expected)| fields.get(name).is_some_and(|actual| body_type_matches_ground(actual, expected))),
        (SchemeType::Record { .. }, Type::ErasedRecord) => true,
        (actual, Type::Union(members)) => members.iter().any(|member| body_type_matches_ground(actual, member)),
        _ => false,
    }
}

fn scheme_stored_type(actual: SchemeType, annotation: Option<Type>) -> Result<SchemeType, IrVerifyError> {
    let Some(annotation) = annotation else { return Ok(actual); };
    if !body_type_matches_ground(&actual, &annotation) || annotation.has_unsigned_constraint() && actual.closed_ground_type() != Some(annotation.clone()) {
        return Err(IrVerifyError::new("generic local storage disagrees with its checked type"));
    }
    Ok(SchemeType::Ground(annotation))
}

/// A read of a value with a closed type holds the same type-test evidence in a
/// scheme body as in a ground body.
fn type_tests_prove_body_read(
    decoder: &FullDecoder<'_>, producer_index: &GroundProducerIndex, instruction: usize,
    actual: &SchemeType, required: &SchemeType, budget: &mut SchemeInstantiationBudget,
) -> Result<bool, IrVerifyError> {
    budget.charge_scheme_clone(actual)?;
    budget.charge_scheme_clone(required)?;
    let (Some(actual), Some(required)) = (actual.closed_ground_type(), required.closed_ground_type()) else { return Ok(false) };
    match producer_index.prefix_context(decoder.owner, &decoder.instruction_range)? {
        Some(prefix) => prefix.type_tests_prove_read(decoder, instruction, &actual, &required),
        None => Ok(false),
    }
}

fn verify_body_expression(
    store: &FullStore,
    decoder: &FullDecoder<'_>,
    producer_index: &GroundProducerIndex,
    instruction: usize,
    types: &BTreeMap<usize, SchemeType>,
    constructors: &constructors::ConstructorFacts,
    operation_sites: &BTreeMap<usize, u32>,
    method_sites: &BTreeMap<usize, u32>,
    wrapper_sites: &BTreeMap<usize, u32>,
    scheme_scope: &SchemeScope,
    effect_scopes: &VerifiedSchemeScopes,
    slots: &body::LexicalScope,
    scopes: &body::LexicalScopes,
    pending: &mut Vec<usize>,
    visited: &mut BTreeSet<usize>,
    registered_coverage: &mut BTreeSet<u32>,
    boundary: &PropagationBoundary,
    expected_return: &SchemeType,
    completion_group: Option<u32>,
    completion_contributions: &mut Vec<crate::sema::wrapper_operation::WrapperCompletionContribution<SchemeType>>,
    checked_accumulators: &mut Vec<usize>,
    budget: &mut SchemeInstantiationBudget,
    constant_budget: &mut SchemeInstantiationBudget,
) -> Result<SchemeType, IrVerifyError> {
    budget.charge(1)?;
    if !visited.insert(instruction) { return Err(IrVerifyError::new("generic body expression is shared or cyclic")); }
    let ty = types.get(&instruction).ok_or_else(|| IrVerifyError::new("generic expression has no checked body fact"))?;
    let mut child = |value: super::decode::ExprInstructionId<'_>, budget: &mut SchemeInstantiationBudget| {
        let instruction = value.raw() as usize;
        let ty = types.get(&instruction).ok_or_else(|| IrVerifyError::new("generic child has no checked body fact"))?;
        budget.charge_scheme_clone(ty)?;
        pending.push(instruction);
        Ok::<SchemeType, IrVerifyError>(ty.clone())
    };
    let expected = match decoder.expression_view(instruction)? {
        schema::ExprView::Binary { op, left, right, .. } if operation_sites.contains_key(&instruction) => {
            let left = child(left, budget)?;
            let right = child(right, budget)?;
            operations::verify_body_site(store, scheme_scope, operation_sites[&instruction], op, &left, &right, ty, budget)?;
            if matches!(op, crate::syntax::node::BinaryOp::In | crate::syntax::node::BinaryOp::NotIn)
                && let Some(contribution) = wrappers::verify_key_validation_site(
                    store, decoder.owner, scheme_scope, effect_scopes, wrapper_sites.get(&instruction).copied(), operation_sites[&instruction],
                    &right, &left, expected_return, boundary, completion_group, budget,
                )?
            { completion_contributions.push(contribution); }
            budget.charge_scheme_clone(ty)?;
            ty.clone()
        }
        schema::ExprView::ResultFallback { left, right } if wrapper_sites.contains_key(&instruction) => {
            let left = child(left, budget)?;
            let right = child(right, budget)?;
            wrappers::verify_fallback_site(store, scheme_scope, wrapper_sites[&instruction], &left, &right, ty, budget)?;
            budget.charge_scheme_clone(ty)?;
            ty.clone()
        }
        schema::ExprView::ResultFallback { left, right } => {
            let left = child(left, budget)?;
            let right = child(right, budget)?;
            let source = left.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic fallback has no closed source envelope"))?;
            ensure_closed_type(&source)?;
            let null = match &right {
                SchemeType::Ground(right) => crate::sema::wrapper_operation::null_fallback_type(&source, right),
                _ => None,
            };
            if let Some(ty) = null {
                SchemeType::Ground(ty)
            } else {
                let crate::sema::wrapper_operation::WrapperProjection::Result { value, .. } = crate::sema::wrapper_operation::fallback_projection(&source, crate::sema::wrapper_operation::FallbackKind::Value)
                    .map_err(|_| IrVerifyError::new("generic fallback has no actual result source"))? else {
                        return Err(IrVerifyError::new("generic fallback has no actual result source"));
                    };
                let value = SchemeType::Ground(value);
                if !body_type_matches(&right, &value, budget)? { return Err(IrVerifyError::new("generic fallback value disagrees with its actual payload")); }
                value
            }
        }
        schema::ExprView::Param(slot) => {
            let actual = slots.slot_type(scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("generic body reads an uninitialized slot"))?;
            if body_types_equal(actual, ty) {
                budget.charge_scheme_clone(actual)?;
                actual.clone()
            } else if guards::authenticates_read(store, decoder, scheme_scope, instruction, actual, ty,
                producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?.as_ref(), budget)?
                || guards::authenticates_record_read(store, decoder, scheme_scope, instruction, actual, ty,
                producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?.as_ref(), budget)?
            {
                budget.charge_scheme_clone(ty)?;
                ty.clone()
            } else if let SchemeType::Optional(payload) = actual
                && body_types_equal(payload, ty)
                && match producer_index.prefix_context(decoder.owner, &decoder.instruction_range)? {
                    Some(prefix) => prefix.slot_read_is_nonnull(decoder, instruction, &mut |amount| budget.charge(amount))?,
                    None => false,
                }
            {
                budget.charge_scheme_clone(ty)?;
                ty.clone()
            } else if matches!(ty, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_)))
                && !matches!(actual, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_)))
                && body_type_matches(actual, ty, budget)?
            {
                budget.charge_scheme_clone(ty)?;
                ty.clone()
            } else {
                let narrowed = if matches!(ty, SchemeType::Record { .. } | SchemeType::Ground(Type::Record(_)))
                    || matches!(actual, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_)))
                        && !matches!(ty, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_)))
                {
                    budget.charge_scheme_clone(actual)?;
                    budget.charge_scheme_clone(ty)?;
                    match (actual.closed_ground_type(), ty.closed_ground_type()) {
                        (Some(actual), Some(expected)) => producer_index.guarded_record_read_matches_type(decoder, instruction, &actual, &expected, budget)?,
                        _ => false,
                    }
                } else { false } || type_tests_prove_body_read(decoder, producer_index, instruction, actual, ty, budget)?;
                let proven = if narrowed { ty } else { actual };
                budget.charge_scheme_clone(proven)?;
                proven.clone()
            }
        },
        schema::ExprView::Null => match ty {
            SchemeType::Optional(_) => { budget.charge_scheme_clone(ty)?; ty.clone() }
            _ => SchemeType::Ground(Type::Null),
        },
        schema::ExprView::Unit => SchemeType::Ground(Type::Unit),
        schema::ExprView::Bool(_) => SchemeType::Ground(Type::Bool),
        schema::ExprView::Int(_) => SchemeType::Ground(Type::Int),
        schema::ExprView::UInt(_) => SchemeType::Ground(Type::UInt),
        schema::ExprView::Float(_) => SchemeType::Ground(Type::Float),
        schema::ExprView::Str(_) => SchemeType::Ground(Type::Str),
        schema::ExprView::Bytes(_) => SchemeType::Ground(Type::Bytes),
        schema::ExprView::Duration(_) => SchemeType::Ground(Type::Duration),
        schema::ExprView::PreparedRegex(_) => SchemeType::Ground(Type::Regex),
        schema::ExprView::FunctionRef { function, kind } => {
            let (target, contract, target_kind) = decoder.function_reference_contract(function)?;
            let metadata_kind = store.function_metadata[target.index()].callable_kind;
            match ty {
                SchemeType::Ground(Type::Function(expected_kind))
                    if *expected_kind == kind && target_kind == kind && metadata_kind == kind && matches!(contract, FullCallableContract::Ground(_)) => ty.clone(),
                closed @ (SchemeType::Callable { .. } | SchemeType::Ground(Type::Callable(_)))
                    if matches!(contract, FullCallableContract::Ground(_)) =>
                {
                    let Some(Type::Callable(expected)) = closed.closed_ground_type() else { return Err(IrVerifyError::new("generic ground callable value has an unresolved signature")); };
                    if expected.kind != kind || target_kind != kind || metadata_kind != kind { return Err(IrVerifyError::new("generic ground callable value disagrees with its actual kind")); }
                    let FullCallableContract::Ground(signature) = contract else { unreachable!() };
                    let mut comparisons = 0;
                    let selected = store.checked_call_targets.binary_search_by_key(&(instruction as u32), |fact| { comparisons += 1; fact.instruction })
                        .ok().map(|index| store.checked_call_targets[index].function);
                    budget.charge(comparisons)?;
                    if selected != Some(target) { return Err(IrVerifyError::new("generic ground callable value has no authenticated target")); }
                    let mut actual = store.semantic.to_signature_with_budget(signature, 0, &mut budget.semantic_types)?;
                    if kind == crate::sema::types::CallableKind::Pure { actual.effects = crate::sema::types::CallableEffects::finite([]); }
                    if expected.sig != actual { return Err(IrVerifyError::new("generic ground callable value disagrees with its actual target signature")); }
                    ty.clone()
                }
                SchemeType::SchemeCallable(relationship) | SchemeType::Ground(Type::SchemeCallable(relationship)) => {
                    let relationship = store.semantic.scheme_callable_index(*relationship)?;
                    let relationship = store.scheme_callable_values.get(relationship as usize).ok_or_else(|| IrVerifyError::new("generic function value relationship is out of bounds"))?;
                    let targets = bounded(relationship.targets, &store.scheme_callable_targets, "generic function value targets are invalid")?;
                    budget.charge(targets.len())?;
                    if targets.len() != 1 || targets[0].function != target || target_kind != kind || metadata_kind != kind {
                        return Err(IrVerifyError::new("generic function value disagrees with its owned relationship"));
                    }
                    ty.clone()
                }
                SchemeType::Callable { kind: expected_kind, .. }
                    if *expected_kind == kind && target_kind == kind && metadata_kind == kind && matches!(contract, FullCallableContract::Scheme(_)) =>
                {
                    let mut comparisons = 0;
                    let checked_target = store.checked_call_targets.binary_search_by_key(&(instruction as u32), |fact| { comparisons += 1; fact.instruction })
                        .ok().map(|index| store.checked_call_targets[index].function);
                    let instance = store.call_instantiations.binary_search_by_key(&(instruction as u32), |instance| { comparisons += 1; instance.instruction });
                    budget.charge(comparisons)?;
                    if checked_target != Some(target) || instance.is_err() {
                        return Err(IrVerifyError::new("generic callable value has no authenticated target and fresh instance"));
                    }
                    ty.clone()
                }
                _ => return Err(IrVerifyError::new("generic function value disagrees with its ground executable target")),
            }
        }
        schema::ExprView::PreparedConstant(value) => {
            budget.charge_scheme_clone(ty)?;
            let expected = ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic prepared constant has no closed contract"))?;
            ensure_closed_type(&expected)?;
            decoder.verify_prepared_constant_type(value, &expected, &mut |amount| constant_budget.charge(amount))?;
            ty.clone()
        }
        schema::ExprView::TargetVariant { variant, mut families } => {
            budget.charge(families.len())?;
            let families = families.by_ref().collect::<Result<Vec<_>, _>>()?;
            let ordinal = *operation_sites.get(&instruction).ok_or_else(|| IrVerifyError::new("target variant has no owned requirement"))?;
            operations::verify_target_variant_site(store, scheme_scope, ordinal, variant, &families, ty, budget)?;
            ty.clone()
        }
        schema::ExprView::Tag { type_name, name, mut fields, .. } => {
            budget.charge(fields.len().saturating_add(1))?;
            let key = super::CheckedPatternVariantKey { kind: super::CheckedPatternVariantKind::Tag, owner: type_name, variant: Name::intern(name) };
            let layout = store.declared_pattern_variants.get(&key).ok_or_else(|| IrVerifyError::new("generic tag producer has no declared variant layout"))?;
            budget.charge(layout.fields.len())?;
            if fields.len() != layout.fields.len() { return Err(IrVerifyError::new("generic tag producer disagrees with its declared payload layout")); }
            for (declared, value) in layout.fields.iter().zip(&mut fields) {
                let expected = store.semantic.to_type_with_budget(declared.type_id, &mut budget.semantic_types)?;
                let actual = child(value?, budget)?;
                if expected.has_unsigned_constraint() && actual.closed_ground_type().as_ref() != Some(&expected)
                    || !applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, &actual, &expected, budget)? { return Err(IrVerifyError::new("generic tag payload disagrees with its declared field type")); }
            }
            SchemeType::Ground(Type::Tag(type_name))
        }
        schema::ExprView::Path(path) => SchemeType::Ground(if ty.closed_ground_type() == Some(Type::rel_path())
            && crate::sema::validated::is_rel_path(path)
        { Type::rel_path() } else { Type::Path }),
        schema::ExprView::List(mut values) => {
            let SchemeType::List(item) = ty else { return Err(IrVerifyError::new("generic list producer has no item contract")); };
            for value in &mut values {
                if !list_item_matches(&child(value?, budget)?, item, scheme_scope, budget)? { return Err(IrVerifyError::new("generic list item disagrees with its checked contract")); }
            }
            ty.clone()
        }
        schema::ExprView::ListBuild(mut values) => {
            let SchemeType::List(item) = ty else { return Err(IrVerifyError::new("generic list builder has no item contract")); };
            for entry in &mut values {
                let (splice, value, _) = entry?;
                let mut actual = child(value, budget)?;
                let actual = if splice {
                    while let SchemeType::Validated(_, inner) = actual { budget.charge(1)?; actual = *inner; }
                    match actual {
                        SchemeType::List(item) => *item,
                        SchemeType::Ground(source) => {
                            let Type::List(item) = source.unvalidated() else { return Err(IrVerifyError::new("generic list splice has no list producer")) };
                            budget.charge_clone(item)?;
                            SchemeType::Ground((**item).clone())
                        }
                        _ => return Err(IrVerifyError::new("generic list splice has no list producer")),
                    }
                } else { actual };
                if !list_item_matches(&actual, item, scheme_scope, budget)? { return Err(IrVerifyError::new("generic list splice disagrees with its item contract")); }
            }
            ty.clone()
        }
        schema::ExprView::FmtString(mut parts) | schema::ExprView::PathFmtString { mut parts, .. } => {
            while parts.len() != 0 {
                budget.charge(1)?;
                let part = parts.next().ok_or_else(|| IrVerifyError::new("generic interpolation part is absent"))??;
                if let super::decode::FmtPartView::Expr(value, _, _) = part {
                    let actual = child(value, budget)?;
                    if !scheme_conversion(&actual, ValueConversion::Display, scheme_scope, budget)? { return Err(IrVerifyError::new("generic interpolation producer cannot be displayed")); }
                }
            }
            SchemeType::Ground(if store.tags[instruction] == FullTag::ExprPathFmtString { Type::Path } else { Type::Str })
        }
        schema::ExprView::MapLiteral(mut entries) => {
            let SchemeType::Map(key, item) = ty else { return Err(IrVerifyError::new("generic map producer has no key and value contract")); };
            if !scheme_map_key(key, scheme_scope) { return Err(IrVerifyError::new("generic map key domain is invalid")); }
            for entry in &mut entries {
                let (entry_key, value, _) = entry?;
                if let Some(entry_key) = entry_key {
                    if !body_type_matches(&child(entry_key, budget)?, key, budget)? || !body_type_matches(&child(value, budget)?, item, budget)? {
                        return Err(IrVerifyError::new("generic map entry disagrees with its checked domain"));
                    }
                } else if !body_type_matches(&child(value, budget)?, ty, budget)? {
                    return Err(IrVerifyError::new("generic map spread disagrees with its checked domain"));
                }
            }
            ty.clone()
        }
        schema::ExprView::Record(mut entries) if operation_sites.contains_key(&instruction) => {
            let Some(Ok(super::decode::RecordEntryView::Spread(source))) = entries.next() else { return Err(IrVerifyError::new("record override has no leading physical spread")); };
            let source = child(source, budget)?;
            let mut overrides = Vec::new();
            for entry in &mut entries {
                budget.charge(1)?;
                let super::decode::RecordEntryView::Field(name, value) = entry? else { return Err(IrVerifyError::new("record override contains another spread")); };
                overrides.push((name, child(value, budget)?));
            }
            operations::verify_record_override_site(store, scheme_scope, operation_sites[&instruction], &source, &overrides, ty, budget)?;
            ty.clone()
        }
        schema::ExprView::Record(_) => constructors::record_type(decoder, instruction, constructors, visited, budget, |instruction, budget| {
            let ty = types.get(&instruction).ok_or_else(|| IrVerifyError::new("generic record child has no checked body fact"))?;
            budget.charge_scheme_clone(ty)?;
            pending.push(instruction);
            Ok(ty.clone())
        })?,
        schema::ExprView::RecordUpdate { base, mut updates, .. } => {
            let source = child(base, budget)?;
            if !matches!(source, SchemeType::Record { .. } | SchemeType::Ground(Type::Record(_))) { return Err(IrVerifyError::new("generic record update has no record base")); }
            for update in &mut updates {
                let (path, value, _) = update?;
                budget.charge(path.len())?;
                let path = path.collect::<Result<Vec<_>, _>>()?;
                let selected = body::record_path(&source, &path, budget)?.ok_or_else(|| IrVerifyError::new("generic record update target has no checked field"))?;
                if !body_type_matches(&child(value, budget)?, &selected, budget)? { return Err(IrVerifyError::new("generic record update replacement disagrees with its field")); }
            }
            source
        }
        schema::ExprView::Ok(value) => {
            let SchemeType::Result(ok, _) = ty else { return Err(IrVerifyError::new("generic success producer has no result contract")); };
            if !body_type_matches(&child(value, budget)?, ok, budget)? { return Err(IrVerifyError::new("generic success payload disagrees with its checked contract")); }
            ty.clone()
        }
        schema::ExprView::Err { value, cause } => {
            let SchemeType::Result(_, error) = ty else { return Err(IrVerifyError::new("generic failure producer has no result contract")); };
            if !body_type_matches(&child(value, budget)?, error, budget)? { return Err(IrVerifyError::new("generic failure payload disagrees with its checked contract")); }
            if let Some(cause) = cause && !body_type_matches_ground(&child(cause, budget)?, &Type::Error) { return Err(IrVerifyError::new("generic failure cause is not an error")); }
            ty.clone()
        }
        schema::ExprView::IfExpr { mut branches, else_value, .. } => {
            if let Some((id, output)) = scheme_scope.guard_output_at(instruction)? {
                let (condition, value) = branches.next().transpose()?.ok_or_else(|| IrVerifyError::new("guarded output has no branch"))?;
                if branches.next().is_some() { return Err(IrVerifyError::new("guarded output has multiple conditions")); }
                guards::verify_output_types(store, scheme_scope, id, output, guards::GuardOutputTypes {
                    result: ty, condition: &child(condition, budget)?,
                    branch: &child(value, budget)?, fallback: &child(else_value, budget)?,
                }, budget)?;
                ty.clone()
            } else {
            let matches_value = |actual: &SchemeType, budget: &mut SchemeInstantiationBudget| {
                match (actual, ty) {
                    (SchemeType::SchemeCallable(actual) | SchemeType::Ground(Type::SchemeCallable(actual)), SchemeType::SchemeCallable(expected) | SchemeType::Ground(Type::SchemeCallable(expected))) =>
                        super::scheme_values::relationship_type_fits(store, &Type::SchemeCallable(*actual), &Type::SchemeCallable(*expected), budget, 0),
                    _ => branch_value_matches(store, decoder.owner, scheme_scope, actual, ty, budget),
                }
            };
            for branch in &mut branches {
                let (condition, value) = branch?;
                if !matches!(child(condition, budget)?.closed_ground_type(), Some(Type::Bool | Type::Status)) { return Err(IrVerifyError::new("generic branch condition has no checked boolean contract")); }
                if !matches_value(&child(value, budget)?, budget)? { return Err(IrVerifyError::new("generic branch value disagrees with its checked contract")); }
            }
            if !matches_value(&child(else_value, budget)?, budget)? { return Err(IrVerifyError::new("generic fallback value disagrees with its checked contract")); }
            ty.clone()
            }
        }
        schema::ExprView::Index { base, index, .. } if operation_sites.contains_key(&instruction) => {
            let receiver = child(base, budget)?;
            let (key, syntax, constant_key) = match index {
                crate::runtime::eval::IndexOperand::Ordinary(index) => {
                    let key = child(index, budget)?;
                    let constant = slots.literal_string(scopes, decoder, index.raw() as usize, budget)?.map(|name| Name::intern(&name));
                    let operation_key = checked_uint_index_source_key(decoder, index, &receiver, &key, types, slots, scopes, budget)?.unwrap_or_else(|| key.clone());
                    (operation_key, crate::sema::sealed_operation::IndexSyntax::Ordinary, constant)
                }
                crate::runtime::eval::IndexOperand::NegativeLiteral(distance) => (SchemeType::Ground(Type::Int), crate::sema::sealed_operation::IndexSyntax::NegativeLiteral(std::num::NonZeroU32::new(distance.get() as u32).ok_or_else(|| IrVerifyError::new("literal index distance is invalid"))?), None),
            };
            operations::verify_index_site(store, scheme_scope, operation_sites[&instruction], &receiver, &key, ty, syntax, constant_key, budget)?;
            let wrapper = wrapper_sites.get(&instruction).copied();
            if let Some(contribution) = wrappers::verify_key_validation_site(
                store, decoder.owner, scheme_scope, effect_scopes, wrapper, operation_sites[&instruction],
                &receiver, &key, expected_return, boundary, completion_group, budget,
            )? {
                completion_contributions.push(contribution);
            }
            ty.clone()
        }
        schema::ExprView::Index { base, index, .. } => {
            if wrapper_sites.contains_key(&instruction) { return Err(IrVerifyError::new("index validation wrapper has no sealed operation")); }
            let crate::runtime::eval::IndexOperand::Ordinary(index) = index else { return Err(IrVerifyError::new("literal generic index has no retained operation")); };
            let mut source = child(base, budget)?;
            while let SchemeType::Validated(_, base) = source { budget.charge(1)?; source = *base; }
            let key = child(index, budget)?;
            match source {
                SchemeType::Map(expected_key, item) if body_type_matches(&key, &expected_key, budget)? => *item,
                SchemeType::Ground(Type::Map(expected_key, item)) => {
                    if !body_type_matches(&key, &SchemeType::Ground(*expected_key), budget)? { return Err(IrVerifyError::new("generic map index has an incompatible key producer")); }
                    SchemeType::Ground(*item)
                }
                SchemeType::List(item) if body_type_matches_ground(&key, &Type::Int) => *item,
                SchemeType::Ground(Type::List(item)) if body_type_matches_ground(&key, &Type::Int) => SchemeType::Ground(*item),
                SchemeType::Record { fields, .. } if body_type_matches_ground(&key, &Type::Str) => {
                    let key = slots.literal_string(scopes, decoder, index.raw() as usize, budget)?.ok_or_else(|| IrVerifyError::new("generic record index has no constant key producer"))?;
                    fields.get(&Name::intern(&key)).cloned().ok_or_else(|| IrVerifyError::new("generic record index has no selected field"))?
                }
                _ => return Err(IrVerifyError::new("generic index operands have no collection contract")),
            }
        }
        schema::ExprView::IndexFromEnd { base, .. } => {
            let mut source = child(base, budget)?;
            while let SchemeType::Validated(_, base) = source { budget.charge(1)?; source = *base; }
            let SchemeType::List(item) = source else { return Err(IrVerifyError::new("generic from-end index has no list contract")) };
            *item
        }
        schema::ExprView::Slice { base, start, end, .. } if operation_sites.contains_key(&instruction) => {
            let receiver = child(base, budget)?;
            let bounds = match (start.is_some(), end.is_some()) {
                (false, false) => crate::sema::sealed_operation::SliceBounds::Unbounded,
                (true, false) => crate::sema::sealed_operation::SliceBounds::Start,
                (false, true) => crate::sema::sealed_operation::SliceBounds::End,
                (true, true) => crate::sema::sealed_operation::SliceBounds::Both,
            };
            for bound in [start, end].into_iter().flatten() {
                if !body_type_matches_ground(&child(bound, budget)?, &Type::Int) { return Err(IrVerifyError::new("generic slice bound has no Int producer")); }
            }
            operations::verify_slice_site(store, scheme_scope, operation_sites[&instruction], &receiver, ty, bounds, budget)?;
            ty.clone()
        }
        schema::ExprView::Slice { base, start, end, .. } => {
            let mut source = child(base, budget)?;
            while let SchemeType::Validated(_, base) = source { budget.charge(1)?; source = *base; }
            for bound in [start, end].into_iter().flatten() {
                if !body_type_matches_ground(&child(bound, budget)?, &Type::Int) { return Err(IrVerifyError::new("generic slice bound is not an integer")); }
            }
            match source {
                SchemeType::List(_) => source,
                SchemeType::Ground(ty) => SchemeType::Ground(FullDecoder::checked_slice_type(ty)?),
                _ => return Err(IrVerifyError::new("generic slice has no collection contract")),
            }
        }
        schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq | crate::syntax::node::BinaryOp::Ne, left, right, .. } => {
            if !body_equality_matches(&child(left, budget)?, &child(right, budget)?, budget)? { return Err(IrVerifyError::new("generic equality operands have incompatible domains")); }
            SchemeType::Ground(Type::Bool)
        }
        schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Lt | crate::syntax::node::BinaryOp::Le | crate::syntax::node::BinaryOp::Gt | crate::syntax::node::BinaryOp::Ge, left, right, .. } => {
            let (left, right) = (child(left, budget)?, child(right, budget)?);
            body_ordering_matches(store, scheme_scope, &left, &right, budget)?;
            SchemeType::Ground(Type::Bool)
        }
        schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::In | crate::syntax::node::BinaryOp::NotIn, left, right, .. } => {
            let needle = child(left, budget)?;
            let mut container = child(right, budget)?;
            while let SchemeType::Validated(_, inner) = container { budget.charge(1)?; container = *inner; }
            let compatible = match &container {
                SchemeType::List(item) => body_equality_matches(&needle, item, budget)?,
                SchemeType::Map(key, _) => match (key.closed_ground_type(), needle.closed_ground_type()) {
                    (Some(key), Some(needle)) if key.is_map_key() && !key.contains_recovery() => crate::sema::types::MembershipCheck::Expected(&key).accepts_producer(&needle),
                    _ => false,
                },
                SchemeType::Record { .. } => needle.closed_ground_type() == Some(Type::Str),
                _ => match (container.closed_ground_type(), needle.closed_ground_type()) {
                    (Some(container), Some(needle)) => container.membership_needle_type(&needle).accepts_producer(&needle),
                    _ => false,
                },
            };
            if !compatible { return Err(IrVerifyError::new("generic membership operands have incompatible domains")); }
            SchemeType::Ground(Type::Bool)
        }
        schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::And | crate::syntax::node::BinaryOp::Or, left, right, .. } => {
            for value in [left, right] {
                let actual = child(value, budget)?.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic logical operand has no Boolean contract"))?;
                if !crate::sema::types::ConditionRole::Boolean.accepts(&actual) { return Err(IrVerifyError::new("generic logical operand has no Boolean contract")); }
            }
            SchemeType::Ground(Type::Bool)
        }
        schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Sub, left, right, .. }
            if matches!(decoder.expression_view(left.raw() as usize)?, schema::ExprView::Int(0))
                && types.get(&(right.raw() as usize)).is_some_and(|operand| operand.closed_ground_type().is_none()) =>
        {
            child(left, budget)?;
            let operand = child(right, budget)?;
            operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::NegationOperand, &operand, budget)?;
            operand
        }
        schema::ExprView::Binary { op, left, right, .. } => {
            let left = child(left, budget)?.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic binary operand has no closed operation contract"))?;
            let right = child(right, budget)?.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic binary operand has no closed operation contract"))?;
            if matches!(op, crate::syntax::node::BinaryOp::Union | crate::syntax::node::BinaryOp::Intersect | crate::syntax::node::BinaryOp::Sub) && matches!(left.unvalidated(), Type::Set(_)) {
                if !initializer_type_matches_annotation(right.unvalidated(), left.unvalidated(), budget, 0)? { return Err(IrVerifyError::new("generic set operands have incompatible domains")); }
                SchemeType::Ground(left.into_unvalidated())
            } else if op == crate::syntax::node::BinaryOp::Add && matches!(left.unvalidated(), Type::List(_)) {
                let expected = ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic concatenation has no closed item contract"))?;
                budget.charge_clone(&expected)?;
                let expected = expected.into_unvalidated();
                if !matches!(expected, Type::List(_))
                    || !initializer_type_matches_annotation(left.unvalidated(), &expected, budget, 0)?
                    || !initializer_type_matches_annotation(right.unvalidated(), &expected, budget, 0)?
                { return Err(IrVerifyError::new("generic binary operands disagree with the operation")); }
                SchemeType::Ground(Type::concatenation_type([left.validated().map(|ty| ty.validation()), right.validated().map(|ty| ty.validation())], expected))
            } else {
                SchemeType::Ground(FullDecoder::checked_binary_result_type(op, left.unvalidated(), right.unvalidated()).ok_or_else(|| IrVerifyError::new("generic binary operands disagree with the operation"))?)
            }
        }
        schema::ExprView::Error(super::ErrorExprView::Structured { family_identity, variant, fields, .. }) => {
            let family = Name::intern(family_identity);
            let variant = Name::intern(variant);
            let key = crate::runtime::eval::CheckedPatternVariantKey {
                kind: crate::runtime::eval::CheckedPatternVariantKind::Error,
                owner: family,
                variant,
            };
            let declaration = store.checked_pattern_variants.get(&key)
                .ok_or_else(|| IrVerifyError::new("generic error constructor has no canonical variant declaration"))?;
            let mut supplied = BTreeSet::new();
            for field in fields {
                budget.charge(1)?;
                let (name, value) = field?;
                let name = Name::intern(name);
                if !supplied.insert(name) { return Err(IrVerifyError::new("generic error constructor repeats a payload field")); }
                let mut expected = None;
                for field in &declaration.fields {
                    budget.charge(1)?;
                    if field.name == Some(name) { expected = Some(field.type_id); break; }
                }
                let expected = expected.ok_or_else(|| IrVerifyError::new("generic error constructor supplies an undeclared payload field"))?;
                let expected = store.semantic.to_type_with_budget(expected, &mut budget.semantic_types)?;
                if !body_type_matches_ground(&child(value, budget)?, &expected) {
                    return Err(IrVerifyError::new("generic error payload disagrees with its declared field contract"));
                }
            }
            if supplied.len() != declaration.fields.len() { return Err(IrVerifyError::new("generic error constructor omits a declared payload field")); }
            SchemeType::Ground(Type::ErrorVariant { family, variant })
        }
        schema::ExprView::Field { base, name, .. } if wrapper_sites.contains_key(&instruction) => {
            let base = child(base, budget)?;
            if let Some(contribution) = wrappers::verify_field_site(store, decoder.owner, scheme_scope, effect_scopes, instruction, wrapper_sites[&instruction], &base, name, ty, slots.captures_error(), boundary, budget)? {
                completion_contributions.push(contribution);
            }
            budget.charge_scheme_clone(ty)?;
            ty.clone()
        }
        schema::ExprView::Field { base, name, .. } if operation_sites.contains_key(&instruction) => {
            let receiver = child(base, budget)?;
            let actual = operations::verify_field_site(store, scheme_scope, operation_sites[&instruction], &receiver, name, budget)?;
            if !body_types_equal(&actual, ty) && (guards::authenticates_read(store, decoder, scheme_scope, instruction, &actual, ty,
                producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?.as_ref(), budget)?
                || type_tests_prove_body_read(decoder, producer_index, instruction, &actual, ty, budget)?)
            {
                budget.charge_scheme_clone(ty)?;
                ty.clone()
            } else {
                actual
            }
        }
        schema::ExprView::Field { base, name, .. } => {
            let mut base = child(base, budget)?;
            while let SchemeType::Validated(_, inner) = base { budget.charge(1)?; base = *inner; }
            let actual = match base {
                SchemeType::Record { fields, .. } => fields.get(&name).cloned(),
                _ => match base.closed_ground_type() {
                    Some(ty) => match ty.unvalidated() {
                        Type::Record(fields) => fields.get(&name).cloned().map(SchemeType::Ground),
                        receiver => crate::sema::check::Checker::fixed_field_type(receiver, name).flatten().map(SchemeType::Ground),
                    },
                    None => None,
                },
            }.ok_or_else(|| IrVerifyError::new("generic field projection has no required field contract"))?;
            if !body_types_equal(&actual, ty) && (guards::authenticates_read(store, decoder, scheme_scope, instruction, &actual, ty,
                producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?.as_ref(), budget)?
                || type_tests_prove_body_read(decoder, producer_index, instruction, &actual, ty, budget)?)
            {
                budget.charge_scheme_clone(ty)?;
                ty.clone()
            } else {
                actual
            }
        }
        schema::ExprView::TypedCall { callee, kind, signature, args, .. } => {
            let actual = child(callee, budget)?;
            let expected = store.semantic.to_type_with_budget(signature.id, &mut budget.semantic_types)?;
            let Type::Callable(callable) = &expected else { return Err(IrVerifyError::new("generic typed call has no callable signature")); };
            budget.charge_scheme_clone(&actual)?;
            if kind != callable.kind || actual.closed_ground_type().as_ref() != Some(&expected) {
                return Err(IrVerifyError::new("generic typed call disagrees with its actual callee contract"));
            }
            let rest = callable.sig.params.iter().position(|parameter| parameter.rest);
            let fixed = rest.unwrap_or(callable.sig.params.len());
            if rest.is_some_and(|slot| slot + 1 != callable.sig.params.len()) { return Err(IrVerifyError::new("generic typed rest parameter is not final")); }
            let required = callable.sig.params[..fixed].iter().rposition(|parameter| !parameter.defaulted).map_or(0, |slot| slot + 1);
            let mut supplied = 0;
            for argument in args {
                budget.charge(1)?;
                if rest.is_none() && supplied >= fixed { return Err(IrVerifyError::new("generic typed call has too many arguments")); }
                let parameter = &callable.sig.params[supplied.min(fixed)];
                match argument? {
                    super::decode::CallArgView::Default(slot) => {
                        if slot != supplied || supplied >= fixed || !parameter.defaulted { return Err(IrVerifyError::new("generic typed default has no actual parameter default")); }
                    }
                    argument => {
                        let (value, splice) = match argument {
                            super::decode::CallArgView::Single(value) => (value, false),
                            super::decode::CallArgView::Splice(value) => (value, true),
                            super::decode::CallArgView::Default(_) => unreachable!(),
                        };
                        let actual = child(value, budget)?;
                        let expected = if supplied >= fixed && !splice {
                            let Type::List(item) = &parameter.ty else { return Err(IrVerifyError::new("generic typed rest parameter has no list domain")); };
                            item.as_ref()
                        } else { &parameter.ty };
                        if splice && supplied < fixed || !applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, &actual, expected, budget)? { return Err(IrVerifyError::new("generic typed argument disagrees with its actual parameter")); }
                    }
                }
                supplied += 1;
            }
            if supplied < required { return Err(IrVerifyError::new("generic typed call is missing a required argument")); }
            budget.charge_clone(&callable.sig.return_ty)?;
            SchemeType::Ground(callable.sig.return_ty.as_ref().clone())
        }
        schema::ExprView::Call { args, .. } | schema::ExprView::DirectPureCall { args, .. } | schema::ExprView::SelfCall { args, .. } => {
            let function = match decoder.expression_view(instruction)? {
                schema::ExprView::Call { function, .. } | schema::ExprView::DirectPureCall { function, .. } => function.id,
                schema::ExprView::SelfCall { .. } => IrFunctionId::from_raw(decoder.owner)
                    .ok_or_else(|| IrVerifyError::new("generic self call has no function owner"))?,
                _ => unreachable!("call argument view has a call target"),
            };
            let mut arguments = Vec::new();
            for argument in args {
                arguments.push(match argument? {
                    super::decode::CallArgView::Single(value) => Some((child(value, budget)?, false)),
                    super::decode::CallArgView::Splice(value) => Some((child(value, budget)?, true)),
                    super::decode::CallArgView::Default(slot) => { budget.charge(1)?; if slot != arguments.len() { return Err(IrVerifyError::new("generic default argument has an invalid slot")); } None },
                });
            }
            let target = store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("generic body call target is invalid"))?;
            match target.contract {
                FullCallableContract::Scheme(_) => ty.clone(),
                FullCallableContract::Ground(signature) => {
                    let count = store.semantic.signature_param_count(signature)?;
                    budget.charge(count)?;
                    let parameters = (0..count).map(|slot| store.semantic.signature_param(signature, slot)).collect::<Result<Vec<_>, _>>()?;
                    let rest = parameters.iter().position(|(_, _, flags)| flags & 2 != 0);
                    if rest.is_some_and(|slot| slot + 1 != count) { return Err(IrVerifyError::new("generic rest parameter is not final")); }
                    let fixed = rest.unwrap_or(count);
                    let required = parameters[..fixed].iter().rposition(|(_, _, flags)| flags & 1 == 0).map_or(0, |slot| slot + 1);
                    if arguments.len() < required || rest.is_none() && arguments.len() > count { return Err(IrVerifyError::new("generic body call signature has incompatible arguments or effects")); }
                    for (index, actual) in arguments.iter().enumerate() {
                        let (_, expected, flags) = parameters[index.min(fixed)];
                        let Some((actual, splice)) = actual else {
                            if index >= fixed || flags & 1 == 0 { return Err(IrVerifyError::new("generic default argument has no matching parameter")); }
                            continue;
                        };
                        let expected = store.semantic.to_type_with_budget(expected, &mut budget.semantic_types)?;
                        let expected = if index >= fixed && !splice {
                            let Type::List(item) = expected else { return Err(IrVerifyError::new("generic rest parameter has no list domain")) };
                            *item
                        } else { expected };
                        if *splice && index < fixed || !applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, actual, &expected, budget)? { return Err(IrVerifyError::new("generic body call argument disagrees with its checked parameter")); }
                    }
                    let result = if target.checked_return_type != IR_NONE { TypeId::from_raw(target.checked_return_type).ok_or_else(|| IrVerifyError::new("generic body call result is invalid"))? } else { store.semantic.signature_return_type(signature)? };
                    SchemeType::Ground(store.semantic.to_type_with_budget(result, &mut budget.semantic_types)?)
                }
            }
        }
        schema::ExprView::ExternalCall { function, args, .. } if store.link_contract(function)?.is_none() => {
            let implementation = crate::stdlib::find_by_namespace(&function.namespace.as_str()).and_then(|module| {
                let member = function.member.as_str();
                Some((crate::modules::signature::script_implementation_parameters(module.identity, &member)?,
                    crate::modules::signature::script_implementation_return_type(module.identity, &member)?))
            });
            let (parameters, result) = implementation.ok_or_else(|| IrVerifyError::new("generic embedded call has no registered contract"))?;
            budget.charge(parameters.len().saturating_add(1))?;
            let mut supplied = 0;
            for argument in args {
                budget.charge(1)?;
                let parameter = parameters.get(supplied).ok_or_else(|| IrVerifyError::new("generic embedded call has too many arguments"))?;
                match argument? {
                    super::decode::CallArgView::Single(value) => {
                        let actual = child(value, budget)?;
                        if !applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, &actual, &parameter.ty, budget)? {
                            return Err(IrVerifyError::new("generic embedded call argument disagrees with its registered parameter"));
                        }
                    }
                    super::decode::CallArgView::Default(slot) if slot == supplied && parameter.defaulted => {}
                    _ => return Err(IrVerifyError::new("generic embedded call argument has no registered parameter")),
                }
                supplied += 1;
            }
            if parameters[supplied..].iter().any(|parameter| !parameter.defaulted) { return Err(IrVerifyError::new("generic embedded call is missing a required argument")); }
            budget.charge_clone(&result)?;
            SchemeType::Ground(result)
        }
        schema::ExprView::CheckedValue { value, check: ValueCheckView::RecordConstructor(schema), .. } => {
            let root = store.scheme_schema_expectations.get(schema.index()).ok_or_else(|| IrVerifyError::new("record constructor schema is out of bounds"))?;
            if root.constructor_instruction as usize != instruction { return Err(IrVerifyError::new("record constructor schema belongs to another instruction")); }
            let schema = decode_scheme_schema(store, scheme_scope, schema, budget, 0)?;
            if schema.instances.len() != 1 || !schema.children.is_empty()
                || !schema.instances[0].arguments.iter().any(|argument| argument.closed_ground_type().is_none())
            { return Err(IrVerifyError::new("record constructor has no scoped schema application")); }
            let template = store.scheme_schema_definitions.get(root.constructor_template as usize)
                .ok_or_else(|| IrVerifyError::new("record constructor template is out of bounds"))?;
            let instance = &schema.instances[0];
            if instance.definition.index() != template.definition as usize || instance.arguments.len() != template.parameters.len() {
                return Err(IrVerifyError::new("record constructor identity or arity disagrees with its canonical template"));
            }
            let scope = constructor_template_scope(store, template)?;
            let substitution = SymbolicCallSubstitution { types: instance.arguments.clone(), rows: Vec::new(), effects: Vec::new() };
            let result = decode_scheme_type(store, &scope, template.result, budget, 0)?;
            let instantiated = substitute_scheme_type(&result, &scope, &substitution, budget, 0)?;
            if !body_types_equal(&instantiated, ty) { return Err(IrVerifyError::new("record constructor arguments disagree with its canonical field template")); }
            let actual = child(value, budget)?;
            let record = if let Some(expected) = ty.closed_ground_type() {
                let schema::ExprView::CheckedValue { value: record, check: ValueCheckView::Ground(check), .. } = decoder.expression_view(value.raw() as usize)? else {
                    return Err(IrVerifyError::new("ground constructor storage has no ordinary schema check"));
                };
                if check.schema.is_none() || check.ty.materialize()? != expected
                    || !body_type_matches_ground(&actual, &expected)
                    || !matches!(decoder.expression_view(record.raw() as usize)?, schema::ExprView::Record(_))
                { return Err(IrVerifyError::new("ground constructor storage disagrees with its actual producer")); }
                record
            } else {
                let SchemeType::Record { fields, tail: SchemeRowTail::Closed } = ty else { return Err(IrVerifyError::new("scoped constructor has no closed record contract")); };
                let SchemeType::Record { fields: actual, tail: SchemeRowTail::Closed } = actual else { return Err(IrVerifyError::new("scoped constructor has no fresh record producer")); };
                if !matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Record(_)) || actual.len() != fields.len() {
                    return Err(IrVerifyError::new("scoped constructor field inventory disagrees with its fresh record"));
                }
                for (name, expected) in fields {
                    budget.charge(1)?;
                    if !actual.get(name).map(|actual| body_assignment_matches(store, decoder.owner, scheme_scope, actual, expected, budget)).transpose()?.unwrap_or(false) {
                        return Err(IrVerifyError::new("scoped constructor disagrees with its actual field producers"));
                    }
                }
                value
            };
            let context = applications::ApplicationSubstitution::Symbolic(&substitution).schema(store, &scope, template.context, budget)?;
            verify_constructor_field_contexts(store, decoder, record.raw() as usize, &context, scheme_scope, slots, scopes, effect_scopes, budget)?;
            verify_constructor_defaults(store, decoder, record.raw() as usize, root, template, budget)?;
            ty.clone()
        }
        schema::ExprView::CheckedValue { value, check: ValueCheckView::MembershipKey(_), .. } => child(value, budget)?,
        schema::ExprView::CheckedValue { value, check: ValueCheckView::FatalUIntKey, .. } => {
            let key = child(value, budget)?;
            if !body_type_matches_ground(&key, &Type::Int) && !body_type_matches_ground(&key, &Type::UInt) { return Err(IrVerifyError::new("fatal UInt key check has an incompatible producer")); }
            SchemeType::Ground(Type::UInt)
        },
        schema::ExprView::CheckedValue { value, check: ValueCheckView::MapKey(ordinal), .. } => {
            if operation_sites.get(&instruction) != Some(&ordinal) { return Err(IrVerifyError::new("map key check has no matching operation")); }
            let key = child(value, budget)?;
            let encoded = *bounded(scheme_scope.operations, &store.scheme_operations, "map key operation range is invalid")?.get(ordinal as usize).ok_or_else(|| IrVerifyError::new("map key operation is out of scope"))?;
            let operation = operations::decode(store, scheme_scope, encoded, &applications::ApplicationSubstitution::Identity, budget)?;
            let crate::sema::sealed_operation::SealedOperation::MapKey { receiver, key: required, .. } = operation else { return Err(IrVerifyError::new("map key check names another operation")); };
            let unsigned_map = match &receiver {
                SchemeType::Map(key, _) => body_type_matches_ground(key, &Type::UInt),
                SchemeType::Ground(Type::Map(key, _)) => **key == Type::UInt,
                _ => false,
            };
            if !body_types_equal(&key, &required) || !operations::may_require_uint_key_validation(&receiver, &key) { return Err(IrVerifyError::new("map key check disagrees with its producer")); }
            if let Some(contribution) = wrappers::verify_key_validation_site(store, decoder.owner, scheme_scope, effect_scopes, wrapper_sites.get(&instruction).copied(), ordinal, &receiver, &key, expected_return, boundary, completion_group, budget)? { completion_contributions.push(contribution); }
            if unsigned_map { SchemeType::Ground(Type::UInt) } else { key }
        },
        schema::ExprView::CheckedValue { value, check: ValueCheckView::Materialization(id), .. } => {
            let actual = child(value, budget)?;
            let (source, destination) = materializations::endpoints(store, id, instruction, Some(scheme_scope), budget)?;
            if !body_types_equal(&actual, &source) { return Err(IrVerifyError::new("materialization source disagrees with its actual generic producer")); }
            destination
        }
        schema::ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), .. } => {
            let actual = child(value, budget)?;
            let expected = store.semantic.to_type_with_budget(check.ty.id, &mut budget.semantic_types)?;
            if check.schema.is_some() {
                ensure_closed_type(&expected)?;
                let Type::Record(fields) = expected.unvalidated() else { return Err(IrVerifyError::new("generic record constructor has no record contract")); };
                budget.charge(fields.len())?;
                let exact_fields = match &actual {
                    SchemeType::Record { fields: actual, tail: SchemeRowTail::Closed } => actual.len() == fields.len(),
                    SchemeType::Ground(Type::Record(actual)) => actual.len() == fields.len(),
                    _ => false,
                };
                let fields_match = match (&actual, expected.unvalidated()) {
                    (SchemeType::Record { fields: actual, .. }, Type::Record(expected)) => {
                        let mut all = true;
                        for (name, expected) in expected.iter() {
                            let Some(actual) = actual.get(name) else { all = false; break };
                            if !applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, actual, expected, budget)? { all = false; break; }
                        }
                        all
                    }
                    _ => body_type_matches_ground(&actual, expected.unvalidated()),
                };
                if !matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Record(_))
                    || !exact_fields
                    || !fields_match
                { return Err(IrVerifyError::new("generic record constructor disagrees with its actual field producers")); }
                SchemeType::Ground(expected)
            } else {
                let materialized = store.scheme_callable_calls.binary_search_by_key(&(instruction as u32), |site| site.instruction).is_ok();
                let source_matches = if materialized {
                    matches!(actual, SchemeType::SchemeCallable(_) | SchemeType::Ground(Type::SchemeCallable(_))) && matches!(expected, Type::Callable(_))
                } else if matches!(expected, Type::Optional(_)) && expected.has_unsigned_constraint() {
                    applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, &actual, &expected, budget)?
                } else { body_type_matches_ground(&actual, &expected) };
                let checked_accumulator = !source_matches && matches!(&expected, Type::List(_)) && expected.has_unsigned_constraint()
                    && actual.closed_ground_type().is_some_and(|actual| matches!(actual, Type::List(_)) && !actual.contains_any() && !actual.contains_recovery());
                let source_type = actual.closed_ground_type();
                // A source already proven to have the checked type leaves the runtime check nothing to establish.
                let complete_storage = source_type.as_ref() == Some(&expected)
                    || runtime_complete_value_check_type(&expected, budget, 0)?
                    || match source_type.as_ref() {
                        Some(source) => runtime_complete_check_type(&expected, budget, 0, false, Some(source))?,
                        None => false,
                    };
                if (!source_matches && !checked_accumulator) || !complete_storage { return Err(IrVerifyError::new("generic checked value is not a complete storage contract")); }
                if checked_accumulator { checked_accumulators.push(instruction); }
                SchemeType::Ground(expected)
            }
        }
        schema::ExprView::CodecSchema { op, format, input, check, .. } => {
            let signature = FullDecoder::codec_schema_signature(op)?;
            for (value, parameter) in [(format, &signature.params[0]), (input, &signature.params[1])] {
                if !body_type_matches_ground(&child(value, budget)?, &parameter.ty) { return Err(IrVerifyError::new("typed codec operand has an incompatible contract")); }
            }
            let expected = check.ty.materialize()?;
            ensure_closed_type(&expected)?;
            SchemeType::Result(Box::new(SchemeType::Ground(expected)), Box::new(SchemeType::Ground(Type::Error)))
        }
        schema::ExprView::Require { value, check, .. } => {
            let actual = child(value, budget)?;
            let expected = store.semantic.to_type_with_budget(check.ty.id, &mut budget.semantic_types)?;
            ensure_closed_type(&expected)?;
            if check.schema.is_some() && expected.contains_typed_callable() && !body_type_matches_ground(&actual, &expected) { return Err(IrVerifyError::new("generic runtime requirement cannot establish a callable signature")); }
            if check.schema.is_none() && (expected.contains_any() || expected.may_hold_resource() || !body_type_matches_ground(&actual, &expected)) { return Err(IrVerifyError::new("generic storage check has an invalid ground contract")); }
            SchemeType::Result(Box::new(SchemeType::Ground(expected)), Box::new(SchemeType::Ground(Type::Error)))
        }
        schema::ExprView::PathFrom { value, .. } => {
            let actual = child(value, budget)?;
            if !body_type_matches_ground(&actual, &Type::Str) { return Err(IrVerifyError::new("generic path constructor has no actual text contract")); }
            SchemeType::Ground(Type::Path)
        }
        schema::ExprView::Fail { message, .. } => {
            let actual = child(message, budget)?;
            if !body_type_matches_ground(&actual, &Type::Str) { return Err(IrVerifyError::new("generic failure constructor has no actual text contract")); }
            SchemeType::Ground(Type::Result(Box::new(Type::Unit), Box::new(Type::Error)))
        }
        schema::ExprView::Range { start, end, .. } => {
            for value in [start, end] {
                let actual = child(value, budget)?;
                if !body_type_matches(&actual, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic range bound has no actual integer contract")); }
            }
            SchemeType::Ground(Type::Stream(Box::new(Type::Int)))
        }
        schema::ExprView::Try { value, .. } => {
            let actual = child(value, budget)?;
            if let Some(&ordinal) = wrapper_sites.get(&instruction) {
                wrappers::verify_propagation_site(store, decoder.owner, scheme_scope, ordinal, &actual, ty, boundary, budget)?;
            }
            let deferred_error = wrapper_sites.contains_key(&instruction);
            let (ok, error) = match actual {
                SchemeType::Result(ok, error) => (*ok, *error),
                SchemeType::Ground(Type::Result(ok, error)) => (SchemeType::Ground(*ok), SchemeType::Ground(*error)),
                _ => return Err(IrVerifyError::new("generic propagation source is not a result")),
            };
            let owner_required = if let schema::ExprView::Require { value: input, check, .. } = decoder.expression_view(value.raw() as usize)? {
                let required = check.ty.materialize()?;
                if check.schema.is_none() {
                    if required.may_hold_resource() || error != SchemeType::Ground(Type::Error) { return Err(IrVerifyError::new("generic propagation has an invalid ground storage contract")); }
                    let actual_input = types.get(&(input.raw() as usize)).ok_or_else(|| IrVerifyError::new("generic requirement has no checked input contract"))?;
                    !body_type_matches(actual_input, &SchemeType::Ground(required), budget)?
                        && matches!(boundary, PropagationBoundary::ResultError(_))
                } else { true }
            } else { true };
            if owner_required {
                if !deferred_error { body_propagated_error_matches_owner(store, Some(scheme_scope), &error, boundary, budget)?; }
                if let PropagationBoundary::InferredProcError { completion_group: Some(group), .. } = boundary
                    && Some(*group) == completion_group
                {
                    budget.charge_scheme_clone(&error)?;
                    completion_contributions.push(crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError(error.clone()));
                }
            }
            ok
        }
        schema::ExprView::Method { receiver, name, args, .. } => {
            let receiver_ty = child(receiver, budget)?;
            let mut arguments = Vec::new();
            let mut argument_instructions = Vec::new();
            for argument in args {
                let argument = argument?;
                argument_instructions.push(argument.raw() as usize);
                arguments.push(Some(child(argument, budget)?));
            }
            if let Some(&ordinal) = method_sites.get(&instruction) {
                let physical_arguments = arguments.iter().map(|argument| argument.as_ref().expect("method arguments are present").clone()).collect::<Vec<_>>();
                methods::verify_body_site(store, scheme_scope, ordinal, name, &receiver_ty, &physical_arguments, ty, budget)?;
                let encoded = *bounded(scheme_scope.methods, &store.scheme_methods, "scheme method range is invalid")?.get(ordinal as usize).ok_or_else(|| IrVerifyError::new("body method ordinal is out of scope"))?;
                let requirement = methods::decode(store, scheme_scope, encoded, &applications::ApplicationSubstitution::Identity, budget)?;
                for (key, &slot) in requirement.arguments.iter().zip(&requirement.argument_slots) {
                    let is_map_key = methods::may_validate_map_key(&requirement, slot, budget)?;
                    let argument = *argument_instructions.get(slot as usize).ok_or_else(|| IrVerifyError::new("generic method key slot is invalid"))?;
                    if !is_map_key || !operations::may_require_uint_key_validation(&requirement.receiver, key) {
                        if matches!(decoder.expression_view(argument)?, schema::ExprView::CheckedValue { check: ValueCheckView::MapKey(_), .. }) { return Err(IrVerifyError::new("generic method validation has another argument contract")); }
                        continue;
                    }
                    let schema::ExprView::CheckedValue { check: ValueCheckView::MapKey(operation), .. } = decoder.expression_view(argument)? else { return Err(IrVerifyError::new("generic method key has no physical validation")); };
                    if operation_sites.get(&argument) != Some(&operation) { return Err(IrVerifyError::new("generic method key has no owned validation")); }
                    let encoded = *bounded(scheme_scope.operations, &store.scheme_operations, "map key operation range is invalid")?.get(operation as usize).ok_or_else(|| IrVerifyError::new("map key operation is out of scope"))?;
                    let operation = operations::decode(store, scheme_scope, encoded, &applications::ApplicationSubstitution::Identity, budget)?;
                    let crate::sema::sealed_operation::SealedOperation::MapKey { receiver, key: actual, .. } = operation else { return Err(IrVerifyError::new("generic method key names another operation")); };
                    if !body_types_equal(&receiver, &requirement.receiver) || !body_types_equal(&actual, key) { return Err(IrVerifyError::new("generic method key validation disagrees with its contract")); }
                }
                ty.clone()
            } else {
                if let Some(plan) = store.registered_calls.get(&(instruction as u32)) {
                    if plan.name.as_ref() != name || plan.receiver.is_none() { return Err(IrVerifyError::new("generic host method identity disagrees with its plan")); }
                    let mut references = arguments.iter().map(Option::as_ref).collect::<Vec<_>>();
                    if crate::sema::builtin_templates::compacts_omitted_arguments(plan) {
                        let supplied = plan.argument_slots.iter().copied().collect::<BTreeSet<_>>();
                        if supplied.len() != references.len() { return Err(IrVerifyError::new("generic host method arguments disagree with its plan")); }
                        let mut placed = vec![None; supplied.last().map_or(0, |slot| slot + 1).min(plan.signature.params.len())];
                        for (slot, argument) in supplied.into_iter().zip(references) {
                            *placed.get_mut(slot).ok_or_else(|| IrVerifyError::new("generic host method arguments disagree with its plan"))? = argument;
                        }
                        references = placed;
                    }
                    if crate::sema::builtin_templates::registered_record_get(plan) {
                        budget.charge_clone(&plan.signature.return_ty)?;
                        let unrefined = SchemeType::Ground(plan.signature.return_ty.clone());
                        if !crate::sema::builtin_templates::verify_registered_call(plan, Some(&receiver_ty), &references, &unrefined, &|_| false) { return Err(IrVerifyError::new("generic record get disagrees with its selected registry signature")); }
                        if !body_types_equal(ty, &unrefined) {
                            let argument = *argument_instructions.first().ok_or_else(|| IrVerifyError::new("generic record get has no key producer"))?;
                            let field = slots.record_get_key(scopes, decoder, argument, budget)?.ok_or_else(|| IrVerifyError::new("generic record get has no constant key producer"))?;
                            let field = Name::intern(&field);
                            let selected = match &receiver_ty {
                                SchemeType::Record { fields, .. } => fields.get(&field).map(|ty| body::BodyTypeRef::Scheme(ty).materialize(budget)).transpose()?,
                                SchemeType::Ground(Type::Record(fields)) => fields.get(&field).map(|ty| body::BodyTypeRef::Ground(ty).materialize(budget)).transpose()?,
                                SchemeType::Ground(Type::Module(module)) => module.get(&field).and_then(|export| match export {
                                    crate::sema::types::ModuleExportType::Value { ty, .. } => Some(body::BodyTypeRef::Ground(ty).materialize(budget)),
                                    crate::sema::types::ModuleExportType::Callable { kind, .. }
                                    | crate::sema::types::ModuleExportType::GenericCallable { kind, optional: false } => Some(budget.charge(1).map(|()| SchemeType::Ground(Type::Function(*kind)))),
                                    _ => None,
                                }).transpose()?,
                                _ => None,
                            }.ok_or_else(|| IrVerifyError::new("generic record get has no selected field contract"))?;
                            let expected = SchemeType::Result(Box::new(selected), Box::new(SchemeType::Ground(Type::Error)));
                            if !body_types_equal(ty, &expected) { return Err(IrVerifyError::new("generic record get disagrees with its selected field")); }
                        }
                    } else if !crate::sema::builtin_templates::verify_registered_call(plan, Some(&receiver_ty), &references, ty, &|_| false) { return Err(IrVerifyError::new("generic host method disagrees with its selected registry signature")); }
                    registered_coverage.insert(instruction as u32);
                    ty.clone()
                } else { SchemeType::Ground(commands::nullary_method(&receiver_ty, name, &arguments, budget)?) }
            }
        }
        schema::ExprView::RunCapture(run) => {
            commands::operands(run.operands, scheme_scope, &mut child, budget)?;
            let output = SchemeType::Ground(Type::run_capture_output(run.kind, run.assert_success).ok_or_else(|| IrVerifyError::new("generic process capture has no output contract"))?);
            if completion_boundary_matches(boundary, completion_group) {
                if run.propagate {
                    let error = body::completion_result_error(&output, budget)?.unwrap_or(SchemeType::Ground(Type::ProcessError));
                    budget.charge_scheme_clone(&error)?;
                    completion_contributions.push(crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError(error));
                }
                if run.assert_success || process_completion_policy_count(decoder, instruction, budget)? != 0 {
                    let error = SchemeType::Ground(Type::ProcessError);
                    budget.charge_scheme_clone(&error)?;
                    completion_contributions.push(crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError(error));
                }
            }
            output
        }
        schema::ExprView::RunPipeline { segments, propagate, .. } => {
            let mut head = None;
            for segment in segments {
                budget.charge(1)?;
                let segment = segment?;
                head.get_or_insert(segment.kind);
                commands::operands(segment.operands, scheme_scope, &mut child, budget)?;
            }
            let head = head.ok_or_else(|| IrVerifyError::new("generic process pipeline has no head"))?;
            let output = SchemeType::Ground(Type::run_pipeline_output(head, propagate).ok_or_else(|| IrVerifyError::new("generic process pipeline has no output contract"))?);
            if completion_boundary_matches(boundary, completion_group) {
                if propagate {
                    let error = SchemeType::Ground(Type::ProcessError);
                    budget.charge_scheme_clone(&error)?;
                    completion_contributions.push(crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError(error));
                }
                for _ in 0..process_completion_policy_count(decoder, instruction, budget)? {
                    let error = SchemeType::Ground(Type::ProcessError);
                    budget.charge_scheme_clone(&error)?;
                    completion_contributions.push(crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError(error));
                }
            }
            output
        }
        schema::ExprView::SpawnRun(run) => {
            commands::operands(run.operands, scheme_scope, &mut child, budget)?;
            SchemeType::Ground(Type::Result(Box::new(Type::ProcessHandle), Box::new(Type::ProcessError)))
        }
        schema::ExprView::SpawnCommand { command, .. } => {
            let command = child(command, budget)?;
            if !body_types_equal(&command, &SchemeType::Ground(Type::Command)) { return Err(IrVerifyError::new("generic spawn target is not a command")); }
            SchemeType::Ground(Type::Result(Box::new(Type::ProcessHandle), Box::new(Type::ProcessError)))
        }
        schema::ExprView::Wait { target, .. } => {
            let target = child(target, budget)?;
            let payload = match target.closed_ground_type().as_ref().map(Type::unvalidated) {
                Some(Type::ProcessHandle) => Type::Status,
                Some(Type::List(item)) if item.unvalidated() == &Type::ProcessHandle => Type::List(Box::new(Type::Status)),
                _ => return Err(IrVerifyError::new("generic wait target is neither ProcessHandle nor List[ProcessHandle]")),
            };
            SchemeType::Ground(Type::Result(Box::new(payload), Box::new(Type::ProcessError)))
        }
        schema::ExprView::Abort { status, .. } => {
            let status = child(status, budget)?;
            if status.closed_ground_type().is_none_or(|ty| !ty.matches_expected(&Type::Int)) { return Err(IrVerifyError::new("generic exit status has no Int producer")); }
            SchemeType::Ground(Type::Unit)
        }
        schema::ExprView::FsTempDir { .. } => {
            SchemeType::Ground(commands::native_call(decoder, crate::modules::RuntimeOp::FsTempDir, &[], budget)?)
        }
        schema::ExprView::FsFiles { root, gitignore, stat, hidden, exts, result_wrapped, .. }
        | schema::ExprView::FsWalk { root, gitignore, stat, hidden, exts, result_wrapped, .. } => {
            if !result_wrapped { return Err(IrVerifyError::new("generic filesystem stream has no Result contract")); }
            let (op, operands) = if store.tags[instruction] == FullTag::ExprFsFiles {
                (crate::modules::RuntimeOp::FsFiles, vec![Some(root), gitignore, stat, exts, hidden])
            } else {
                if exts.is_some() { return Err(IrVerifyError::new("filesystem walk has an unregistered extension option")); }
                (crate::modules::RuntimeOp::FsWalk, vec![Some(root), gitignore, stat, hidden])
            };
            let mut arguments = Vec::with_capacity(operands.len());
            for operand in operands { arguments.push(operand.map(|value| child(value, budget)).transpose()?); }
            while arguments.last() == Some(&None) { arguments.pop(); }
            SchemeType::Ground(commands::native_call(decoder, op, &arguments, budget)?)
        }
        schema::ExprView::FsMkdir { path, parents, .. } => {
            let arguments = [Some(child(path, budget)?), parents.map(|value| child(value, budget)).transpose()?];
            SchemeType::Ground(commands::native_call(decoder, crate::modules::RuntimeOp::FsMkdir, &arguments, budget)?)
        }
        schema::ExprView::FsRemove { path, missing_ok, .. } => {
            let arguments = [Some(child(path, budget)?), missing_ok.map(|value| child(value, budget)).transpose()?];
            SchemeType::Ground(commands::native_call(decoder, crate::modules::RuntimeOp::FsRemove, &arguments, budget)?)
        }
        schema::ExprView::ProcessCommandArgv(command) => {
            let arguments = [Some(command.target), Some(command.argv), command.cwd, command.env,
                command.stdin, command.stdout, command.stderr, command.stdout_append, command.stderr_append,
                command.timeout, command.detach, command.new_session, command.ignore_hup, command.cpu_max,
                command.accept, command.same_group, command.env_clear];
            let mut actual = Vec::with_capacity(arguments.len());
            for argument in arguments { actual.push(argument.map(|value| child(value, budget)).transpose()?); }
            SchemeType::Ground(commands::process_command_argv(&actual, scheme_scope, budget)?)
        }
        schema::ExprView::ModuleCall { op, call_plan, args, .. } => {
            let mut arguments = Vec::new();
            for argument in args { arguments.push(argument?.map(|argument| child(argument, budget)).transpose()?); }
            if let Some(&ordinal) = method_sites.get(&instruction) {
                if call_plan.is_some() || store.registered_calls.contains_key(&(instruction as u32)) { return Err(IrVerifyError::new("generic function site has a selected registry plan")); }
                methods::verify_function_body_site(store, scheme_scope, ordinal, op, &arguments, ty, budget)?;
                ty.clone()
            } else if let Some(plan) = store.registered_calls.get(&(instruction as u32)) {
                let mut verified_arguments = vec![None; arguments.len()];
                for (slot, actual) in arguments.iter().enumerate() {
                    let Some(actual @ SchemeType::Parameter(_)) = actual else { continue; };
                    let Some(parameter) = plan.signature.params.get(slot) else { continue; };
                    if let Some(argument) = operations::cache_callback_registry_argument(store, scheme_scope, op, slot, actual, budget)? {
                        verified_arguments[slot] = Some(argument);
                        continue;
                    }
                    if !matches!(parameter.ty, Type::Optional(_)) || parameter.ty.has_unsigned_constraint()
                        || parameter.ty.contains_any() || parameter.ty.contains_recovery()
                        || parameter.ty.contains_inference() || parameter.ty.contains_builtin_parameter() || parameter.ty.contains_scheme_callable()
                        || plan.argument_checks.get(slot) != Some(&None) { continue; }
                    if applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, actual, &parameter.ty, budget)? {
                        budget.charge_clone(&parameter.ty)?;
                        verified_arguments[slot] = Some(SchemeType::Ground(parameter.ty.clone()));
                    }
                }
                let references = arguments.iter().zip(&verified_arguments).map(|(actual, verified)| verified.as_ref().or(actual.as_ref())).collect::<Vec<_>>();
                let wire_types = if op == crate::modules::RuntimeOp::JsonEncode {
                    if let Some(Some(actual)) = arguments.first() {
                        budget.charge_scheme_clone(actual)?;
                        if let Some(actual) = actual.closed_ground_type() { closed_type_contains_any(&actual, &mut |amount| budget.charge(amount))?; }
                    }
                    budget.charge(store.wire_enums.len())?;
                    store.wire_enums.iter().map(|mapping| mapping.type_name).collect::<rustc_hash::FxHashSet<_>>()
                } else { rustc_hash::FxHashSet::default() };
                if call_plan.is_some() || plan.receiver.is_some() || plan.signature.op != op || !crate::sema::builtin_templates::verify_registered_call(plan, None, &references, ty, &|name| wire_types.contains(&name)) { return Err(IrVerifyError::new("generic module call disagrees with its selected registry signature")); }
                registered_coverage.insert(instruction as u32);
                ty.clone()
            } else if call_plan.is_none() && op == crate::modules::RuntimeOp::EnvSet {
                commands::environment_assignment(&arguments, scheme_scope, budget)?;
                SchemeType::Ground(Type::Unit)
            } else if call_plan.is_none() && op == crate::modules::RuntimeOp::PathParseSource {
                let [Some(operand)] = arguments.as_slice() else { return Err(IrVerifyError::new("generic Path conversion has no single operand")); };
                if !scheme_conversion(operand, ValueConversion::PathOperand, scheme_scope, budget)? { return Err(IrVerifyError::new("generic Path conversion operand is not required to be Str or Bytes")); }
                SchemeType::Ground(Type::Result(Box::new(Type::Path), Box::new(Type::Error)))
            } else if call_plan.is_none() {
                SchemeType::Ground(commands::native_call(decoder, op, &arguments, budget)?)
            } else {
                return Err(IrVerifyError::new("generic module call has no selected registry plan"));
            }
        }
        _ => return Err(IrVerifyError::new("generic body contains an unsupported executable expression")),
    };
    if !body_types_equal(ty, &expected) {
        let admitted = match ty.closed_ground_type() {
            Some(required) => producers::bounded_integer_literal(store, decoder, instruction, &required)?,
            None => false,
        };
        if !admitted { return Err(IrVerifyError::new("generic body expression disagrees with its checked type")); }
    }
    Ok(ty.clone())
}

pub(super) fn materialization_contract(
    store: &FullStore, scopes: &VerifiedSchemeScopes, id: u32, instruction: usize, budget: &mut SchemeInstantiationBudget,
) -> Result<(SchemeType, SchemeType), IrVerifyError> {
    let scope = caller_scheme_for_instruction(store, instruction, &scopes.scopes)?.map(|(_, scope)| scope.at_instruction(instruction)).transpose()?;
    materializations::endpoints(store, id, instruction, scope.as_ref(), budget)
}

pub(super) fn materialization_endpoints(
    store: &FullStore, id: u32, instruction: usize, budget: &mut SchemeInstantiationBudget,
) -> Result<(Type, Type), IrVerifyError> {
    let (source, destination) = materializations::endpoints(store, id, instruction, None, budget)?;
    Ok((source.closed_ground_type().ok_or_else(|| IrVerifyError::new("ground materialization source has symbolic binders"))?,
        destination.closed_ground_type().ok_or_else(|| IrVerifyError::new("ground materialization destination has symbolic binders"))?))
}

fn verify_call_instantiations(
    store: &FullStore,
    scopes: &[Option<SchemeScope>],
    requests: &mut producers::SchemeProducerRequests,
    function_signatures: &Rc<super::FunctionSignatureIndex>,
    producer_proof: &mut producers::ProducerProof<'_>,
) -> Result<(), IrVerifyError> {
    let decoders = InstructionDecoders::new(store, function_signatures);
    let mut target_by_instruction = BTreeMap::new();
    for fact in &store.checked_call_targets {
        if target_by_instruction.insert(fact.instruction, fact.function).is_some() {
            return Err(IrVerifyError::new("checked call targets are duplicated"));
        }
    }
    let mut value_targets = BTreeMap::new();
    let mut previous_value_call = None;
    for call in &store.scheme_callable_calls {
        if previous_value_call.is_some_and(|previous| previous >= call.instruction) || target_by_instruction.contains_key(&call.instruction) { return Err(IrVerifyError::new("scheme callable call authority is duplicated")); }
        previous_value_call = Some(call.instruction);
        let decoder = decoders.decoder(call.instruction as usize)?;
        let callee = match decoder.expression_view(call.instruction as usize)? {
            schema::ExprView::DynamicCall { callee, .. } => callee,
            schema::ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), .. } if check.schema.is_none() => value,
            _ => return Err(IrVerifyError::new("scheme callable invocation has no physical value callee")),
        };
        let mut budget = SchemeInstantiationBudget::new(store);
        if scheme_callable_source_relationship(store, &decoder, callee.raw(), scopes, &mut budget)? != call.relationship { return Err(IrVerifyError::new("scheme callable call relationship disagrees with its callee")); }
        let relationship = store.scheme_callable_values.get(call.relationship as usize).ok_or_else(|| IrVerifyError::new("scheme callable call relationship is out of bounds"))?;
        value_targets.insert(call.instruction, relationship.canonical);
        if store.call_instantiations.binary_search_by_key(&call.instruction, |instance| instance.instruction).is_err() { return Err(IrVerifyError::new("scheme callable call has no fresh instantiation")); }
    }
    let mut instantiation_coverage = vec![false; store.call_instantiations.len()];
    let mut type_argument_coverage = vec![false; store.call_type_arguments.len()];
    let mut row_argument_coverage = vec![false; store.call_row_arguments.len()];
    let mut row_field_coverage = vec![false; store.call_row_fields.len()];
    let mut instantiations = BTreeMap::new();
    let mut previous_instantiation = None;

    for (index, instantiation) in store.call_instantiations.iter().copied().enumerate() {
        if previous_instantiation.is_some_and(|previous| previous >= instantiation.instruction) {
            return Err(IrVerifyError::new("generic call instantiations are not strictly ordered"));
        }
        previous_instantiation = Some(instantiation.instruction);
        instantiation_coverage[index] = true;
        if instantiations.insert(instantiation.instruction, index).is_some() {
            return Err(IrVerifyError::new("generic call instantiations are duplicated"));
        }
        let instruction = instantiation.instruction as usize;
        let _verifying = super::super::Verifying::instruction(instruction);
        if instruction >= store.tags.len()
            || !matches!(
                store.tags[instruction],
                FullTag::ExprCall | FullTag::ExprDirectPureCall | FullTag::ExprSelfCall | FullTag::ExprFunctionRef | FullTag::ExprParam | FullTag::ExprDynamicCall | FullTag::ExprCheckedValue | FullTag::ExprField
            )
        {
            return Err(IrVerifyError::new("generic call instantiation has no direct call"));
        }
        let target = *target_by_instruction.get(&instantiation.instruction).or_else(|| value_targets.get(&instantiation.instruction))
            .ok_or_else(|| IrVerifyError::new("generic call has no checked target"))?;
        let target_function = store
            .functions
            .get(target.index())
            .ok_or_else(|| IrVerifyError::new("generic call target is out of bounds"))?;
        let FullCallableContract::Scheme(scheme_id) = target_function.contract else {
            return Err(IrVerifyError::new("ground call carries generic substitution evidence"));
        };
        let scope = scopes
            .get(scheme_id.index())
            .and_then(Option::as_ref)
            .ok_or_else(|| IrVerifyError::new("generic call target has no binder scope"))?;
        let scheme = store.scheme(scheme_id)?;
        let reference = matches!(store.tags[instruction], FullTag::ExprFunctionRef | FullTag::ExprParam | FullTag::ExprCheckedValue | FullTag::ExprField);
        if instantiation.arguments.operation_bindings.len != scheme.operations.len { return Err(IrVerifyError::new("generic call operation binding is incomplete")); }
        if instantiation.arguments.method_bindings.len != scheme.methods.len { return Err(IrVerifyError::new("generic call method binding is incomplete")); }
        if instantiation.arguments.application_bindings.len != scheme.applications.len {
            return Err(IrVerifyError::new("generic call application binding is incomplete"));
        }
        let type_rows = mark_range(
            instantiation.arguments.type_arguments,
            &store.call_type_arguments,
            &mut type_argument_coverage,
            "generic call type argument range is invalid or overlaps",
        )?;
        let row_rows = mark_range(
            instantiation.arguments.row_arguments,
            &store.call_row_arguments,
            &mut row_argument_coverage,
            "generic call row argument range is invalid or overlaps",
        )?;
        let effect_rows = bounded(instantiation.arguments.effect_arguments, &store.call_effect_arguments,
            "generic call effect argument range is invalid")?;
        let mut budget = SchemeInstantiationBudget::new(store);
        if let Some((caller_scheme, caller_scope)) =
            caller_scheme_for_instruction(store, instruction, scopes)?
        {
            let active = caller_scope.at_instruction(instruction)?;
            let caller_scope = &active;
            let substitution = build_symbolic_substitution(
                store,
                scope,
                caller_scope,
                type_rows,
                row_rows,
                effect_rows,
                Some(&mut row_field_coverage),
                &mut budget,
            )?;
            let recursion = if scheme_id == caller_scheme { guard_calls::Recursion::Own(&substitution) } else { guard_calls::Recursion::Peer { caller: store.scheme(caller_scheme)?, substitution: &substitution } };
            if !guard_calls::verify_forwarded_bindings(store, scheme, scope, caller_scope, instantiation.instruction, instantiation.arguments, recursion, &mut budget)? {
                let closed = closed_symbolic_substitution(scope, &substitution, &mut budget)?;
                guards::verify_ground_bindings(store, scheme, scope, scopes, instantiation.arguments, &closed, &mut type_argument_coverage, &mut row_argument_coverage, &mut row_field_coverage, &mut budget)?;
            }
            effects::verify_predicates(store, scheme, scope, &substitution.effects,
                Some((store.scheme(caller_scheme)?, caller_scope)), &mut budget)?;
            applications::verify_bindings(store, scheme, scope,
                applications::ApplicationSubstitution::Symbolic(&substitution),
                Some((store.scheme(caller_scheme)?, caller_scope)),
                bounded(instantiation.arguments.application_bindings, &store.call_application_bindings, "generic call application binding range is invalid")?, &mut budget)?;
            let operation_bindings = bounded(instantiation.arguments.operation_bindings, &store.call_operation_bindings, "generic call operation binding range is invalid")?;
            operations::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Symbolic(&substitution), Some((store.scheme(caller_scheme)?, caller_scope)), operation_bindings, &mut budget)?;
            methods::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Symbolic(&substitution), Some((store.scheme(caller_scheme)?, caller_scope)), bounded(instantiation.arguments.method_bindings, &store.call_method_bindings, "generic call method binding range is invalid")?, &mut budget)?;
            wrappers::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Symbolic(&substitution), Some((store.scheme(caller_scheme)?, caller_scope)), operation_bindings, bounded(instantiation.arguments.wrapper_bindings, &store.call_wrapper_bindings, "generic call wrapper binding range is invalid")?, &mut budget)?;
            if reference {
                let fact = scheme_body_fact_type(store, caller_scheme, instantiation.instruction, FullSchemeBodyFactKind::Expression)?
                    .ok_or_else(|| IrVerifyError::new("callable reference has no checked scheme type"))?;
                let claimed = decode_scheme_type(store, caller_scope, fact, &mut budget, 0)?;
                references::verify(store, target_function, scheme, scope,
                    applications::ApplicationSubstitution::Symbolic(&substitution), &claimed, &mut budget)?;
                continue;
            }
            verify_symbolic_call_arguments(
                store,
                instruction,
                target_function,
                scheme,
                scope,
                caller_scheme,
                caller_scope,
                &substitution,
                &mut budget,
                &decoders,
            )?;
            let result = scheme_body_fact_type(
                store,
                caller_scheme,
                instantiation.instruction,
                FullSchemeBodyFactKind::Expression,
            )?
            .ok_or_else(|| IrVerifyError::new("generic call has no checked scheme result"))?;
            let actual = decode_scheme_type(store, caller_scope, result, &mut budget, 0)?;
            let expected = substitute_scheme_type(
                &decode_scheme_type(store, scope, scheme.return_type, &mut budget, 0)?,
                scope,
                &substitution,
                &mut budget,
                0,
            )?;
            if actual != expected && !matches!((actual.closed_ground_type(), expected.closed_ground_type()), (Some(actual), Some(expected)) if actual == expected) {
                return Err(IrVerifyError::new(
                    "generic call result does not match its checked scheme fact",
                ));
            }
        } else {
            let substitution = build_substitution(
                store,
                scope,
                type_rows,
                row_rows,
                effect_rows,
                &mut row_field_coverage,
            )?;
            let mut materialization = SchemeInstantiationBudget::new(store);
            let guard_evidence = guards::verify_ground_bindings(store, scheme, scope, scopes, instantiation.arguments, &substitution,
                &mut type_argument_coverage, &mut row_argument_coverage, &mut row_field_coverage, &mut materialization)?;
            effects::verify_predicates(store, scheme, scope, &substitution.effects, None, &mut materialization)?;
            let validated = ValidatedCallSubstitution::new(store, scope, &substitution, &mut materialization)?;
            applications::verify_bindings(store, scheme, scope,
                applications::ApplicationSubstitution::Ground(&validated), None,
                bounded(instantiation.arguments.application_bindings, &store.call_application_bindings, "generic call application binding range is invalid")?, &mut materialization)?;
            let operation_bindings = bounded(instantiation.arguments.operation_bindings, &store.call_operation_bindings, "generic call operation binding range is invalid")?;
            operations::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Ground(&validated), None, operation_bindings, &mut materialization)?;
            methods::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Ground(&validated), None, bounded(instantiation.arguments.method_bindings, &store.call_method_bindings, "generic call method binding range is invalid")?, &mut materialization)?;
            wrappers::verify_bindings(store, scheme, scope, applications::ApplicationSubstitution::Ground(&validated), None, operation_bindings, bounded(instantiation.arguments.wrapper_bindings, &store.call_wrapper_bindings, "generic call wrapper binding range is invalid")?, &mut materialization)?;
            if reference {
                let fact = checked_expression_type_id(store, instantiation.instruction)
                    .ok_or_else(|| IrVerifyError::new("callable reference has no checked type"))?;
                let claimed = store.semantic.to_type_with_budget(fact, &mut materialization.semantic_types)?;
                ensure_closed_type(&claimed)?;
                references::verify(store, target_function, scheme, scope,
                    applications::ApplicationSubstitution::Ground(&validated), &SchemeType::Ground(claimed), &mut materialization)?;
                continue;
            }
            requests.ground_arguments.extend(verify_instantiated_call_arguments(
                store,
                instruction,
                target_function,
                scheme,
                scope,
                &substitution,
                &mut materialization,
                &decoders,
                producer_proof,
                guard_evidence,
            )?);
            let result = checked_expression_type_id(store, instantiation.instruction)
                .ok_or_else(|| IrVerifyError::new("generic call has no checked result type"))?;
            let checked_result = store
                .semantic
                .to_type_with_budget(result, &mut materialization.semantic_types)?;
            ensure_closed_type(&checked_result)?;
            let expected_result = validated.instantiate(scope, scheme.return_type, &mut materialization, 0)?;
            if checked_result != expected_result {
                return Err(IrVerifyError::new(
                    "generic call result does not match its checked instantiation",
                ));
            }
        }
    }

    for (&instruction, &target) in &target_by_instruction {
        let target_function = store
            .functions
            .get(target.index())
            .ok_or_else(|| IrVerifyError::new("checked call target is out of bounds"))?;
        let generic = matches!(target_function.contract, FullCallableContract::Scheme(_));
        if generic != instantiations.contains_key(&instruction) {
            return Err(IrVerifyError::new(if generic {
                "generic direct call has no substitution evidence"
            } else {
                "ground direct call has generic substitution evidence"
            }));
        }
        if generic
            && checked_expression_type_id(store, instruction).is_none()
            && caller_scheme_for_instruction(store, instruction as usize, scopes)?.is_none()
        {
            return Err(IrVerifyError::new("generic direct call has no checked result fact"));
        }
    }
    for instruction in 0..store.tags.len() {
        if !matches!(
            store.tags[instruction],
            FullTag::ExprCall | FullTag::ExprDirectPureCall | FullTag::ExprSelfCall
        ) {
            continue;
        }
        let decoder = decoders.decoder(instruction)?;
        let target = match decoder.expression_view(instruction)? {
            schema::ExprView::Call { function, .. }
            | schema::ExprView::DirectPureCall { function, .. } => function.id,
            schema::ExprView::SelfCall { .. } => IrFunctionId::from_raw(decoder.owner)
                .ok_or_else(|| IrVerifyError::new("generic self call has no function owner"))?,
            _ => return Err(IrVerifyError::new("direct call tag has an invalid view")),
        };
        let target_function = store
            .functions
            .get(target.index())
            .ok_or_else(|| IrVerifyError::new("generic call target is out of bounds"))?;
        if matches!(target_function.contract, FullCallableContract::Scheme(_)) {
            let instruction = u32::try_from(instruction)
                .map_err(|_| IrVerifyError::new("generic call instruction is out of bounds"))?;
            if !target_by_instruction.contains_key(&instruction)
                || !instantiations.contains_key(&instruction)
                || (checked_expression_type_id(store, instruction).is_none()
                    && caller_scheme_for_instruction(store, instruction as usize, scopes)?.is_none())
            {
                return Err(IrVerifyError::new(
                    "generic direct call has incomplete checked evidence",
                ));
            }
        }
    }
    materializations::verify(store, scopes, &decoders, producer_proof, &mut type_argument_coverage, &mut row_argument_coverage, &mut row_field_coverage)?;
    if instantiation_coverage.iter().any(|covered| !covered)
        || type_argument_coverage.iter().any(|covered| !covered)
        || row_argument_coverage.iter().any(|covered| !covered)
        || row_field_coverage.iter().any(|covered| !covered)
    {
        return Err(IrVerifyError::new("generic call evidence contains unowned rows"));
    }
    Ok(())
}

fn build_substitution(
    store: &FullStore,
    scope: &SchemeScope,
    type_rows: &[FullTypeArgument],
    row_rows: &[super::schemes::FullRowArgument],
    effect_rows: &[super::schemes::FullEffectArgument],
    row_field_coverage: &mut [bool],
) -> Result<CallSubstitution, IrVerifyError> {
    build_pack_substitution(store, scope, type_rows, row_rows, effect_rows, row_field_coverage, None)
}

fn build_pack_substitution(
    store: &FullStore,
    scope: &SchemeScope,
    type_rows: &[FullTypeArgument],
    row_rows: &[super::schemes::FullRowArgument],
    effect_rows: &[super::schemes::FullEffectArgument],
    row_field_coverage: &mut [bool],
    parent: Option<Arc<CallSubstitution>>,
) -> Result<CallSubstitution, IrVerifyError> {
    let pack = scope.binding_pack()?;
    let origin = match (scope.active_guard, parent) {
        (None, None) => CallSubstitutionOrigin::Root,
        (Some(id), Some(parent)) => {
            let guards::GuardScopes::Scoped(census) = &scope.guards else { return Err(IrVerifyError::new("guard substitution has no callable owner")); };
            let expected = census.parent(id)?;
            let actual = match &parent.origin { CallSubstitutionOrigin::Root => None, CallSubstitutionOrigin::Guard { scope, .. } => Some(*scope) };
            if expected != actual || parent.owner != Some(census.owner) { return Err(IrVerifyError::new("guard substitution inherits another lexical scope")); }
            CallSubstitutionOrigin::Guard { scope: id, pack: pack.clone(), parent }
        },
        _ => return Err(IrVerifyError::new("generic substitution has another root or guard owner")),
    };
    let mut types = vec![None; pack.types.len()];
    let mut materialization = TypeMaterializationBudget::default();
    let mut type_ids = BTreeSet::new();
    for row in type_rows {
        if !type_ids.insert(row.binder) {
            return Err(IrVerifyError::new("generic call type binder is duplicated"));
        }
        let Some(&binder) = scope.type_binders.get(&row.binder) else {
            return Err(IrVerifyError::new("generic call type binder is out of scope"));
        };
        if !pack.types.contains(&binder) { return Err(IrVerifyError::new("generic call type binder belongs to another scope")); }
        let ty = ground_call_type_argument_type(store, row.ty, &mut materialization)?;
        ground_conversions(&scope.type_parameters[binder], &ty)?;
        if scope.type_parameters[binder].map_key && !ty.is_map_key() {
            return Err(IrVerifyError::new("generic call violates its MapKey requirement"));
        }
        if types[binder - pack.types.start].replace(ty).is_some() {
            return Err(IrVerifyError::new("generic call type binder is duplicated"));
        }
    }
    if types.iter().any(Option::is_none) {
        return Err(IrVerifyError::new("generic call type substitution is incomplete"));
    }

    let mut rows = vec![None; pack.rows.len()];
    let mut row_ids = BTreeSet::new();
    for row in row_rows {
        if !row_ids.insert(row.binder) {
            return Err(IrVerifyError::new("generic call row binder is duplicated"));
        }
        let Some(&binder) = scope.row_binders.get(&row.binder) else {
            return Err(IrVerifyError::new("generic call row binder is out of scope"));
        };
        if !pack.rows.contains(&binder) { return Err(IrVerifyError::new("generic call row binder belongs to another scope")); }
        if row.tail != IR_NONE {
            return Err(IrVerifyError::new(
                "ground generic call carries a symbolic row tail",
            ));
        }
        let mut fields = BTreeMap::new();
        let mut previous = None;
        for field in mark_range(
            row.fields,
            &store.call_row_fields,
            row_field_coverage,
            "generic call row evidence range is invalid or overlaps",
        )? {
            let text = store.string(field.name)?;
            if text.is_empty() || previous.is_some_and(|previous: &str| previous >= text) {
                return Err(IrVerifyError::new("generic call row fields are not sorted unique"));
            }
            previous = Some(text);
            let name = Name::intern(text);
            if scope.row_lacks[binder].contains(&name) {
                return Err(IrVerifyError::new("generic call row evidence violates a lacks constraint"));
            }
            let ty = ground_call_type_argument_type(store, field.ty, &mut materialization)?;
            ensure_closed_type(&ty)?;
            if fields.insert(name, ty).is_some() {
                return Err(IrVerifyError::new("generic call row field is duplicated"));
            }
        }
        if rows[binder - pack.rows.start].replace(fields).is_some() {
            return Err(IrVerifyError::new("generic call row binder is duplicated"));
        }
    }
    if rows.iter().any(Option::is_none) {
        return Err(IrVerifyError::new("generic call row substitution is incomplete"));
    }
    let effects = effects::build_substitution(store, scope, None, effect_rows,
        &mut SchemeInstantiationBudget::new(store))?;
    let substitution = CallSubstitution {
        owner: match &scope.guards { guards::GuardScopes::Root => None, guards::GuardScopes::Scoped(census) => Some(census.owner) },
        origin,
        effects,
        types: types.into_iter().map(Option::unwrap).collect(),
        rows: rows.into_iter().map(Option::unwrap).collect(),
    };
    verify_ground_iterations(store, scope, &substitution, &mut SchemeInstantiationBudget::new(store))?;
    operations::verify_ground(store, scope, &substitution, &mut SchemeInstantiationBudget::new(store))?;
    wrappers::verify_ground(store, scope, &substitution, &mut SchemeInstantiationBudget::new(store))?;
    Ok(substitution)
}


fn ground_call_type_argument_type(
    store: &FullStore,
    id: SchemeTypeId,
    budget: &mut TypeMaterializationBudget,
) -> Result<Type, IrVerifyError> {
    let node = store.scheme_type(id)?;
    if node.tag != FullSchemeTypeTag::Ground {
        return Err(IrVerifyError::new(
            "ground generic call carries a symbolic type substitution",
        ));
    }
    let type_id = TypeId::from_raw(node.first)
        .ok_or_else(|| IrVerifyError::new("ground scheme type id is invalid"))?;
    let ty = store.semantic.to_type_with_budget(type_id, budget)?;
    ensure_closed_type(&ty)?;
    Ok(ty)
}

fn closed_symbolic_substitution(scope: &SchemeScope, substitution: &SymbolicCallSubstitution, budget: &mut SchemeInstantiationBudget) -> Result<CallSubstitution, IrVerifyError> {
    let mut result = CallSubstitution { owner: match &scope.guards { guards::GuardScopes::Root => None, guards::GuardScopes::Scoped(census) => Some(census.owner) }, ..CallSubstitution::default() };
    budget.charge(substitution.types.len() + substitution.rows.len() + substitution.effects.len())?;
    for ty in &substitution.types {
        budget.charge_scheme_clone(ty)?;
        result.types.push(ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("concrete guard call retains a symbolic root type"))?);
    }
    for row in &substitution.rows {
        if row.tail != SchemeRowTail::Closed { return Err(IrVerifyError::new("concrete guard call retains a symbolic root row")); }
        let mut fields = BTreeMap::new();
        for (&name, ty) in &row.fields {
            budget.charge_scheme_clone(ty)?;
            fields.insert(name, ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("concrete guard call retains a symbolic root field"))?);
        }
        result.rows.push(fields);
    }
    for contract in &substitution.effects {
        contract.concrete().map_err(|_| IrVerifyError::new("concrete guard call retains symbolic root effects"))?;
        result.effects.push(contract.clone());
    }
    Ok(result)
}

fn caller_scheme_for_instruction<'a>(
    store: &FullStore,
    instruction: usize,
    scopes: &'a [Option<SchemeScope>],
) -> Result<Option<(FullSchemeId, &'a SchemeScope)>, IrVerifyError> {
    for (index, function) in store.functions.iter().enumerate() {
        if !store.function_instruction_range(index)?.contains(&instruction) {
            continue;
        }
        let FullCallableContract::Scheme(id) = function.contract else {
            return Ok(None);
        };
        let scope = scopes
            .get(id.index())
            .and_then(Option::as_ref)
            .ok_or_else(|| IrVerifyError::new("generic caller has no binder scope"))?;
        return Ok(Some((id, scope)));
    }
    Ok(None)
}

pub(super) fn scoped_no_completion_fact(store: &FullStore, decoder: &FullDecoder<'_>, instruction: usize) -> Result<bool, IrVerifyError> {
    if !decoder.instruction_range.contains(&instruction) { return Err(IrVerifyError::new("completion fact query belongs to another owner")); }
    let function = IrFunctionId::from_raw(decoder.owner).ok_or_else(|| IrVerifyError::new("completion fact query has no function owner"))?;
    let function_contract = store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("completion fact owner is invalid"))?.contract;
    let FullCallableContract::Scheme(id) = function_contract else { return Ok(false) };
    let scheme = store.scheme(id)?;
    let facts = bounded(scheme.body_facts, &store.scheme_body_facts, "completion fact range is invalid")?;
    let key = (instruction as u32, FullSchemeBodyFactKind::NoCompletion as u8);
    let Ok(index) = facts.binary_search_by_key(&key, |fact| (fact.instruction, fact.kind() as u8)) else { return Ok(false) };
    if facts[index].function != function { return Err(IrVerifyError::new("completion fact belongs to another function")); }
    Ok(true)
}

pub(super) fn scoped_discard_is_result(store: &FullStore, decoder: &FullDecoder<'_>, instruction: usize) -> Result<Option<bool>, IrVerifyError> {
    if !decoder.instruction_range.contains(&instruction) { return Err(IrVerifyError::new("discard fact query belongs to another owner")); }
    let function = IrFunctionId::from_raw(decoder.owner).ok_or_else(|| IrVerifyError::new("discard fact query has no function owner"))?;
    let function_contract = store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("discard fact owner is invalid"))?.contract;
    let FullCallableContract::Scheme(id) = function_contract else { return Ok(None) };
    let Some(fact) = scheme_body_fact_type(store, id, instruction as u32, FullSchemeBodyFactKind::Expression)? else { return Ok(None) };
    let node = store.scheme_types.get(fact.index()).ok_or_else(|| IrVerifyError::new("discard fact type is out of bounds"))?;
    Ok(match node.tag {
        FullSchemeTypeTag::Result => Some(true),
        FullSchemeTypeTag::Ground => {
            let ty = TypeId::from_raw(node.first).ok_or_else(|| IrVerifyError::new("discard fact ground type is invalid"))?;
            Some(matches!(store.semantic.type_tag(ty)?, super::super::semantic::TypeTag::Result | super::super::semantic::TypeTag::Any))
        }
        FullSchemeTypeTag::Parameter => None,
        _ => Some(false),
    })
}

fn scheme_body_fact_type(
    store: &FullStore,
    scheme_id: FullSchemeId,
    instruction: u32,
    kind: FullSchemeBodyFactKind,
) -> Result<Option<SchemeTypeId>, IrVerifyError> {
    let scheme = store.scheme(scheme_id)?;
    let mut found = None;
    for fact in bounded(
        scheme.body_facts,
        &store.scheme_body_facts,
        "scheme body fact range is invalid",
    )? {
        if fact.instruction == instruction
            && fact.kind() == kind
            && found.replace(fact.ty().ok_or_else(|| IrVerifyError::new("constructor fact has no semantic type"))?).is_some()
        {
            return Err(IrVerifyError::new("generic body fact is duplicated"));
        }
    }
    Ok(found)
}

fn scheme_conversion(ty: &SchemeType, conversion: ValueConversion, scope: &SchemeScope, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    budget.charge_scheme_clone(ty)?;
    Ok(ty.satisfies_conversion(conversion, &|parameter: SchemeTypeParameterId| {
        scope.type_binders.get(&parameter.0)
            .and_then(|&binder| scope.type_parameters.get(binder))
            .and_then(|parameter| ValueConversionSet::from_bits(parameter.conversions))
    }))
}

fn iteration_contract(
    store: &FullStore, source: &SchemeType, scope: &SchemeScope, budget: &mut SchemeInstantiationBudget,
) -> Result<crate::sema::schemes::IterationRequirement<SchemeType>, IrVerifyError> {
    use crate::sema::schemes::{IterationPolicy, IterationRequirement, IterationSourceKind};
    budget.charge(1)?;
    let (item, policy, source_kind) = match source {
        SchemeType::Parameter(parameter) => {
            let binder = scope.type_binders.get(&parameter.0).ok_or_else(|| IrVerifyError::new("iteration source binder is out of scope"))?;
            let iteration = scope.type_parameters[*binder].iteration()?.ok_or_else(|| IrVerifyError::new("generic iteration source has no iterable contract"))?;
            return Ok(IterationRequirement {
                item: decode_scheme_type(store, scope, iteration.item, budget, 0)?,
                policy: iteration.policy.try_map(|error| decode_scheme_type(store, scope, *error, budget, 0))?,
                source_kind: iteration.source_kind,
            });
        }
        SchemeType::List(item) | SchemeType::Set(item) => {
            budget.charge_scheme_clone(item)?;
            ((**item).clone(), IterationPolicy::PipelineInfallible, IterationSourceKind::Direct)
        }
        SchemeType::Stream(item) => {
            budget.charge_scheme_clone(item)?;
            ((**item).clone(), IterationPolicy::PipelinePropagates(SchemeType::Ground(Type::Error)), IterationSourceKind::Direct)
        }
        SchemeType::Map(key, value) => {
            budget.charge_scheme_clone(key)?;
            budget.charge_scheme_clone(value)?;
            (SchemeType::Record { fields: BTreeMap::from([(Name::intern("key"), (**key).clone()), (Name::intern("value"), (**value).clone())]), tail: SchemeRowTail::Closed }, IterationPolicy::IterableInfallible, IterationSourceKind::Direct)
        }
        SchemeType::Result(ok, error) => {
            if matches!(ok.as_ref(), SchemeType::Result(_, _) | SchemeType::Ground(Type::Result(_, _))) { return Err(IrVerifyError::new("iteration source has a nested Result")); }
            let inner = iteration_contract(store, ok, scope, budget)?;
            if inner.source_kind == IterationSourceKind::DirectOrResult && !matches!(inner.policy, IterationPolicy::IterableInfallible | IterationPolicy::PipelineInfallible) { return Err(IrVerifyError::new("iteration source permits a nested Result")); }
            budget.charge_scheme_clone(error)?;
            let mut bound = (**error).clone();
            if let Some(latent) = inner.policy.error()
                && !body_type_matches(latent, error, budget)? {
                if body_type_matches(error, latent, budget)? { budget.charge_scheme_clone(latent)?; bound = latent.clone(); }
                else { return Err(IrVerifyError::new("iteration source and its stream fail with unrelated errors")); }
            }
            let policy = if inner.policy.is_pipeline() { IterationPolicy::PipelinePropagates(bound) } else { IterationPolicy::IterablePropagates(bound) };
            return Ok(IterationRequirement { item: inner.item, policy, source_kind: IterationSourceKind::DirectOrResult });
        }
        SchemeType::Validated(_, source) => return iteration_contract(store, source, scope, budget),
        SchemeType::Ground(source) => {
            budget.charge_clone(source)?;
            let item = source.iteration_item_type().ok_or_else(|| IrVerifyError::new("iteration source has no iterable contract"))?;
            let (direct, error) = match source.unvalidated() {
                Type::Result(ok, error) => (ok.unvalidated(), Some(error.as_ref())),
                direct => (direct, None),
            };
            let pipeline = matches!(direct, Type::List(_) | Type::Set(_) | Type::Stream(_));
            let bound = if matches!(direct, Type::Stream(_)) {
                if error.is_some_and(|error| !error.matches_expected(&Type::Error)) { return Err(IrVerifyError::new("iteration source and its stream fail with unrelated errors")); }
                Some(Type::Error)
            } else { error.cloned() };
            let policy = match (pipeline, bound) {
                (true, Some(error)) => IterationPolicy::PipelinePropagates(SchemeType::Ground(error)),
                (true, None) => IterationPolicy::PipelineInfallible,
                (false, Some(error)) => IterationPolicy::IterablePropagates(SchemeType::Ground(error)),
                (false, None) => IterationPolicy::IterableInfallible,
            };
            return Ok(IterationRequirement { item: SchemeType::Ground(item), policy, source_kind: if error.is_some() { IterationSourceKind::DirectOrResult } else { IterationSourceKind::Direct } });
        }
        _ => return Err(IrVerifyError::new("iteration source has no iterable contract")),
    };
    Ok(IterationRequirement { item, policy, source_kind })
}

fn iteration_contract_matches(actual: &crate::sema::schemes::IterationRequirement<SchemeType>, expected: &crate::sema::schemes::IterationRequirement<SchemeType>, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    use crate::sema::schemes::{IterationPolicy, IterationSourceKind};
    if expected.policy.is_pipeline() && !actual.policy.is_pipeline() || !body_type_matches(&actual.item, &expected.item, budget)? { return Ok(false); }
    if expected.source_kind == IterationSourceKind::Direct && actual.source_kind == IterationSourceKind::DirectOrResult && !matches!(actual.policy, IterationPolicy::IterableInfallible | IterationPolicy::PipelineInfallible) { return Ok(false); }
    match (&actual.policy, &expected.policy) {
        (IterationPolicy::IterableInfallible | IterationPolicy::PipelineInfallible, _) => Ok(true),
        (actual, expected) => match (actual.error(), expected.error()) {
            (Some(actual), Some(expected)) => body_type_matches(actual, expected, budget),
            _ => Ok(false),
        },
    }
}

fn verify_ground_iterations(store: &FullStore, scope: &SchemeScope, substitution: &CallSubstitution, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    use crate::sema::schemes::IterationRequirement;
    for index in scope.binding_pack()?.types {
        let parameter = &scope.type_parameters[index];
        let Some(iteration) = parameter.iteration()? else { continue };
        let item = SchemeType::Ground(instantiate_bound_type(store, iteration.item, substitution, budget, 0)?);
        let policy = iteration.policy.try_map(|error| instantiate_bound_type(store, *error, substitution, budget, 0).map(SchemeType::Ground))?;
        let source = substitution.type_argument(index).ok_or_else(|| IrVerifyError::new("iteration substitution has no owned source argument"))?;
        budget.charge_clone(source)?;
        let actual = iteration_contract(store, &SchemeType::Ground(source.clone()), scope, budget)?;
        if !iteration_contract_matches(&actual, &IterationRequirement { item, policy, source_kind: iteration.source_kind }, budget)? { return Err(IrVerifyError::new("generic substitution violates its iteration relationship")); }
    }
    Ok(())
}

fn verify_symbolic_iterations(store: &FullStore, callee: &SchemeScope, caller: &SchemeScope, substitution: &SymbolicCallSubstitution, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    use crate::sema::schemes::IterationRequirement;
    for index in callee.binding_pack()?.types {
        let parameter = &callee.type_parameters[index];
        let Some(iteration) = parameter.iteration()? else { continue };
        let item = decode_scheme_type(store, callee, iteration.item, budget, 0)?;
        let item = substitute_scheme_type(&item, callee, substitution, budget, 0)?;
        let policy = iteration.policy.try_map(|error| {
            let error = decode_scheme_type(store, callee, *error, budget, 0)?;
            substitute_scheme_type(&error, callee, substitution, budget, 0)
        })?;
        let actual = iteration_contract(store, &substitution.types[index], caller, budget)?;
        if !iteration_contract_matches(&actual, &IterationRequirement { item, policy, source_kind: iteration.source_kind }, budget)? { return Err(IrVerifyError::new("generic call does not retain its iteration relationship")); }
    }
    Ok(())
}

fn ground_conversions(parameter: &FullSchemeTypeParameter, ty: &Type) -> Result<(), IrVerifyError> {
    let set = ValueConversionSet::from_bits(parameter.conversions).ok_or_else(|| IrVerifyError::new("scheme conversion requirements are invalid"))?;
    if !set.is_satisfiable(parameter.map_key) || !set.accepts(ty) {
        return Err(IrVerifyError::new("generic substitution violates its conversion requirements"));
    }
    Ok(())
}

fn scheme_map_key(ty: &SchemeType, scope: &SchemeScope) -> bool {
    match ty {
        SchemeType::Parameter(parameter) => scope.type_binders.get(&parameter.0)
            .is_some_and(|&binder| scope.type_parameters[binder].map_key),
        actual => actual.closed_ground_type().is_some_and(|actual| actual.is_map_key()),
    }
}

fn build_symbolic_substitution(
    store: &FullStore,
    callee_scope: &SchemeScope,
    caller_scope: &SchemeScope,
    type_rows: &[FullTypeArgument],
    row_rows: &[super::schemes::FullRowArgument],
    effect_rows: &[super::schemes::FullEffectArgument],
    mut row_field_coverage: Option<&mut [bool]>,
    budget: &mut SchemeInstantiationBudget,
) -> Result<SymbolicCallSubstitution, IrVerifyError> {
    let pack = callee_scope.binding_pack()?;
    if pack.types.start != 0 || pack.rows.start != 0 || pack.effects.start != 0 { return Err(IrVerifyError::new("local symbolic substitution requires an owned ancestor view")); }
    let mut types = vec![None; pack.types.len()];
    let mut type_ids = BTreeSet::new();
    for row in type_rows {
        if !type_ids.insert(row.binder) {
            return Err(IrVerifyError::new("generic call type binder is duplicated"));
        }
        let Some(&binder) = callee_scope.type_binders.get(&row.binder) else {
            return Err(IrVerifyError::new("generic call type binder is out of scope"));
        };
        if !pack.types.contains(&binder) { return Err(IrVerifyError::new("generic call type binder belongs to another scope")); }
        let ty = decode_scheme_type(store, caller_scope, row.ty, budget, 0)?;
        validate_symbolic_call_type_argument(&ty, caller_scope, 0)?;
        let conversions = ValueConversionSet::from_bits(callee_scope.type_parameters[binder].conversions).ok_or_else(|| IrVerifyError::new("scheme conversion requirements are invalid"))?;
        for conversion in ValueConversion::ALL {
            if conversions.contains(conversion) && !scheme_conversion(&ty, conversion, caller_scope, budget)? {
                return Err(IrVerifyError::new("generic call does not retain its conversion requirement"));
            }
        }
        if callee_scope.type_parameters[binder].map_key && !scheme_map_key(&ty, caller_scope) {
            return Err(IrVerifyError::new("generic call does not retain its MapKey requirement"));
        }
        if types[binder].replace(ty).is_some() {
            return Err(IrVerifyError::new("generic call type binder is duplicated"));
        }
    }
    if types.iter().any(Option::is_none) {
        return Err(IrVerifyError::new("generic call type substitution is incomplete"));
    }

    let mut rows = vec![None; pack.rows.len()];
    let mut row_ids = BTreeSet::new();
    for row in row_rows {
        if !row_ids.insert(row.binder) {
            return Err(IrVerifyError::new("generic call row binder is duplicated"));
        }
        let Some(&callee_binder) = callee_scope.row_binders.get(&row.binder) else {
            return Err(IrVerifyError::new("generic call row binder is out of scope"));
        };
        if !pack.rows.contains(&callee_binder) { return Err(IrVerifyError::new("generic call row binder belongs to another scope")); }
        let mut fields = BTreeMap::new();
        let mut previous = None;
        let encoded_fields = match row_field_coverage.as_deref_mut() {
            Some(coverage) => mark_range(row.fields, &store.call_row_fields, coverage, "generic call row evidence range is invalid or overlaps")?,
            None => bounded(row.fields, &store.call_row_fields, "generic call row evidence range is invalid")?,
        };
        for field in encoded_fields {
            let text = store.string(field.name)?;
            if text.is_empty() || previous.is_some_and(|previous: &str| previous >= text) {
                return Err(IrVerifyError::new("generic call row fields are not sorted unique"));
            }
            previous = Some(text);
            let name = Name::intern(text);
            if callee_scope.row_lacks[callee_binder].contains(&name) {
                return Err(IrVerifyError::new(
                    "generic call row evidence violates a lacks constraint",
                ));
            }
            let ty = decode_scheme_type(store, caller_scope, field.ty, budget, 0)?;
            validate_symbolic_call_type_argument(&ty, caller_scope, 0)?;
            if fields.insert(name, ty).is_some() {
                return Err(IrVerifyError::new("generic call row field is duplicated"));
            }
        }
        let tail = if row.tail == IR_NONE {
            SchemeRowTail::Closed
        } else {
            let caller_binder = row.tail as usize;
            caller_scope.check_row_binder(caller_binder)?;
            let caller = caller_scope
                .row_parameters
                .get(caller_binder)
                .ok_or_else(|| IrVerifyError::new("generic call row tail is out of scope"))?;
            if !callee_scope.row_lacks[callee_binder]
                .iter()
                .chain(fields.keys())
                .all(|name| caller_scope.row_lacks[caller_binder].contains(name))
            {
                return Err(IrVerifyError::new(
                    "generic call row tail lacks do not cover the callee contract",
                ));
            }
            SchemeRowTail::Parameter(SchemeRowParameterId(caller.id))
        };
        if rows[callee_binder]
            .replace(SchemeRowSubstitution { fields, tail })
            .is_some()
        {
            return Err(IrVerifyError::new("generic call row binder is duplicated"));
        }
    }
    if rows.iter().any(Option::is_none) {
        return Err(IrVerifyError::new("generic call row substitution is incomplete"));
    }
    let effects = effects::build_substitution(store, callee_scope, Some(caller_scope), effect_rows, budget)?;
    let substitution = SymbolicCallSubstitution {
        effects,
        types: types.into_iter().map(Option::unwrap).collect(),
        rows: rows.into_iter().map(Option::unwrap).collect(),
    };
    verify_symbolic_iterations(store, callee_scope, caller_scope, &substitution, budget)?;
    Ok(substitution)
}

fn decode_scheme_type(
    store: &FullStore,
    scope: &SchemeScope,
    id: SchemeTypeId,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<SchemeType, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("scheme substitution type nesting is too deep"));
    }
    budget.charge(1)?;
    let node = *store.scheme_type(id)?;
    if node.reserved != [0; 3] {
        return Err(IrVerifyError::new("scheme substitution type has reserved bits set"));
    }
    let nested = |id, budget: &mut SchemeInstantiationBudget| {
        decode_scheme_type(store, scope, id, budget, depth + 1)
    };
    let ty = match node.tag {
        FullSchemeTypeTag::SchemeCallable => SchemeType::SchemeCallable(store.semantic.scheme_callable_id(node.first)?),
        FullSchemeTypeTag::Callable => {
            let callable = store.scheme_callable_monotype(node.first)?;
            let params = bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")?
                .iter().map(|parameter| {
                    budget.charge(1)?;
                    Ok(SchemeParameter {
                        name: Name::intern(store.string(parameter.name)?),
                        ty: nested(parameter.ty, budget)?,
                        schema_expectation: parameter.schema.map(|schema| decode_scheme_schema(store, scope, schema, budget, depth + 1)).transpose()?,
                        defaulted: parameter.flags & 2 != 0,
                        rest: parameter.flags & 1 != 0,
                    })
                }).collect::<Result<Vec<_>, IrVerifyError>>()?;
            let return_type = nested(callable.return_type, budget)?;
            let return_schema = callable.return_schema.map(|schema| decode_scheme_schema(store, scope, schema, budget, depth + 1)).transpose()?;
            for (schema, ty) in params.iter().filter_map(|parameter: &SchemeParameter| parameter.schema_expectation.as_ref().map(|schema| (schema, &parameter.ty)))
                .chain(return_schema.as_ref().map(|schema| (schema, &return_type)))
            { if holds_union_member(schema) { verify_schema_positions(schema, ty, depth + 1)?; } }
            let effects = effects::decode_contract(store, scope, callable.effects, budget)?;
            SchemeType::Callable {
                kind: callable.kind,
                monotype: Arc::new(CallableMonotype::new(params, return_type, return_schema)),
                effects,
            }
        }
        FullSchemeTypeTag::Ground => {
            let id = TypeId::from_raw(node.first)
                .ok_or_else(|| IrVerifyError::new("ground scheme type id is invalid"))?;
            let ty = store.semantic.to_type_with_budget(id, &mut budget.semantic_types)?;
            ensure_closed_type(&ty)?;
            SchemeType::Ground(ty)
        }
        FullSchemeTypeTag::Parameter => {
            scope.check_type_binder(node.first as usize)?;
            let parameter = scope
                .type_parameters
                .get(node.first as usize)
                .ok_or_else(|| IrVerifyError::new("scheme type parameter is out of scope"))?;
            SchemeType::Parameter(SchemeTypeParameterId(parameter.id))
        }
        FullSchemeTypeTag::List => SchemeType::List(Box::new(nested(
            SchemeTypeId::from_raw(node.first)?,
            budget,
        )?)),
        FullSchemeTypeTag::Map => {
            let key = nested(SchemeTypeId::from_raw(node.first)?, budget)?;
            if !scheme_map_key(&key, scope) { return Err(IrVerifyError::new("generic Map key has no MapKey requirement")); }
            SchemeType::Map(Box::new(key), Box::new(nested(SchemeTypeId::from_raw(node.second)?, budget)?))
        }
        FullSchemeTypeTag::Stream => SchemeType::Stream(Box::new(nested(
            SchemeTypeId::from_raw(node.first)?,
            budget,
        )?)),
        FullSchemeTypeTag::Set => {
            let item = nested(SchemeTypeId::from_raw(node.first)?, budget)?;
            if !scheme_map_key(&item, scope) { return Err(IrVerifyError::new("generic Set element has no MapKey requirement")); }
            SchemeType::Set(Box::new(item))
        }
        FullSchemeTypeTag::Result => SchemeType::Result(
            Box::new(nested(SchemeTypeId::from_raw(node.first)?, budget)?),
            Box::new(nested(SchemeTypeId::from_raw(node.second)?, budget)?),
        ),
        FullSchemeTypeTag::Optional => SchemeType::Optional(Box::new(nested(
            SchemeTypeId::from_raw(node.first)?,
            budget,
        )?)),
        FullSchemeTypeTag::Record => {
            let mut fields = BTreeMap::new();
            let mut previous = None;
            for field in bounded(
                node.children,
                &store.scheme_fields,
                "scheme record field range is invalid",
            )? {
                let text = store.string(field.name)?;
                if text.is_empty() || previous.is_some_and(|previous: &str| previous >= text) {
                    return Err(IrVerifyError::new("scheme record fields are not sorted unique"));
                }
                previous = Some(text);
                let name = Name::intern(text);
                let field_type = nested(field.ty, budget)?;
                if fields.insert(name, field_type).is_some() {
                    return Err(IrVerifyError::new("scheme record fields are duplicated"));
                }
            }
            let tail = if node.first == IR_NONE {
                SchemeRowTail::Closed
            } else {
                scope.check_row_binder(node.first as usize)?;
                let parameter = scope
                    .row_parameters
                    .get(node.first as usize)
                    .ok_or_else(|| IrVerifyError::new("scheme row parameter is out of scope"))?;
                SchemeRowTail::Parameter(SchemeRowParameterId(parameter.id))
            };
            SchemeType::Record { fields, tail }
        }
        FullSchemeTypeTag::Union => SchemeType::Union(
            bounded(
                node.children,
                &store.scheme_children,
                "scheme union child range is invalid",
            )?
            .iter()
            .map(|child| nested(*child, budget))
            .collect::<Result<Vec<_>, _>>()?,
        ),
        FullSchemeTypeTag::Validated => {
            let base = nested(SchemeTypeId::from_raw(node.first)?, budget)?;
            let validation = verify_validation_row(
                store,
                *store
                    .scheme_validations
                    .get(node.second as usize)
                    .ok_or_else(|| IrVerifyError::new("scheme validation id is out of bounds"))?,
            )?;
            SchemeType::Validated(validation, Box::new(base))
        }
    };
    Ok(ty)
}

fn decode_scheme_schema(
    store: &FullStore,
    scope: &SchemeScope,
    id: super::schemes::FullSchemeSchemaExpectationId,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<crate::sema::constants::SchemaExpectation<SchemeType>, IrVerifyError> {
    decode_schema_with(store, id, budget, depth, &mut |argument, budget| decode_scheme_type(store, scope, argument, budget, depth + 1))
}

fn decode_schema_with(
    store: &FullStore,
    id: super::schemes::FullSchemeSchemaExpectationId,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
    argument: &mut impl FnMut(SchemeTypeId, &mut SchemeInstantiationBudget) -> Result<SchemeType, IrVerifyError>,
) -> Result<crate::sema::constants::SchemaExpectation<SchemeType>, IrVerifyError> {
    use crate::sema::constants::{SchemaComponent, SchemaExpectation, SchemaInstance};
    use super::schema::FullSchemeSchemaComponentTag;
    if depth > 128 { return Err(IrVerifyError::new("scheme callable schema nesting is too deep")); }
    budget.charge(1)?;
    let schema = store.scheme_schema_expectations.get(id.index())
        .ok_or_else(|| IrVerifyError::new("scheme callable schema id is out of bounds"))?;
    let instances = bounded(schema.instances, &store.scheme_schema_instances, "scheme callable schema instance range is invalid")?
        .iter().map(|instance| {
            budget.charge(1)?;
            let arguments = bounded(instance.arguments, &store.scheme_schema_arguments, "scheme callable schema argument range is invalid")?
                .iter().map(|ty| argument(*ty, budget))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(SchemaInstance { definition: crate::syntax::arena::TypeDefId::from_index(instance.definition as usize), arguments })
        }).collect::<Result<Vec<_>, IrVerifyError>>()?;
    let mut children = BTreeMap::new();
    for child in bounded(schema.children, &store.scheme_schema_children, "scheme callable schema child range is invalid")? {
        let component = match child.component {
            FullSchemeSchemaComponentTag::Field => SchemaComponent::Field(Name::intern(store.string(child.name)?)),
            FullSchemeSchemaComponentTag::Item => SchemaComponent::Item,
            FullSchemeSchemaComponentTag::Key => SchemaComponent::Key,
            FullSchemeSchemaComponentTag::Value => SchemaComponent::Value,
            FullSchemeSchemaComponentTag::Optional => SchemaComponent::Optional,
            FullSchemeSchemaComponentTag::Success => SchemaComponent::Success,
            FullSchemeSchemaComponentTag::Error => SchemaComponent::Error,
            FullSchemeSchemaComponentTag::CallableParameter => SchemaComponent::CallableParameter(Name::intern(store.string(child.name)?)),
            FullSchemeSchemaComponentTag::CallableReturn => SchemaComponent::CallableReturn,
            FullSchemeSchemaComponentTag::UnionMember => SchemaComponent::UnionMember(child.name),
        };
        let value = decode_schema_with(store, child.expectation, budget, depth + 1, argument)?;
        if children.insert(component, value).is_some() { return Err(IrVerifyError::new("scheme callable schema repeats a child")); }
    }
    Ok(SchemaExpectation { instances, children: Arc::new(children) })
}


fn validate_symbolic_call_type_argument(
    ty: &SchemeType,
    caller_scope: &SchemeScope,
    depth: usize,
) -> Result<(), IrVerifyError> {
    validate_symbolic_argument_type(ty, caller_scope, depth, ensure_closed_type)
}

fn validate_symbolic_argument_type(
    ty: &SchemeType,
    caller_scope: &SchemeScope,
    depth: usize,
    ground: fn(&Type) -> Result<(), IrVerifyError>,
) -> Result<(), IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("scheme substitution type nesting is too deep"));
    }
    match ty {
        SchemeType::Callable { monotype, effects, .. } => {
            effects::validate_contract(effects, &caller_scope.effects)?;
            for parameter in monotype.params() {
                validate_symbolic_argument_type(&parameter.ty, caller_scope, depth + 1, ground)?;
            }
            validate_symbolic_argument_type(monotype.return_type(), caller_scope, depth + 1, ground)
        }
        SchemeType::SchemeCallable(id) => ground(&Type::SchemeCallable(*id)),
        SchemeType::Ground(ty) => ground(ty),
        SchemeType::Parameter(id) => caller_scope
            .type_binders
            .contains_key(&id.0)
            .then_some(())
            .ok_or_else(|| IrVerifyError::new("scheme substitution type binder is out of scope")),
        SchemeType::List(inner)
        | SchemeType::Stream(inner)
        | SchemeType::Set(inner)
        | SchemeType::Optional(inner)
        | SchemeType::Validated(_, inner) => {
            validate_symbolic_argument_type(inner, caller_scope, depth + 1, ground)
        }
        SchemeType::Map(key, value) | SchemeType::Result(key, value) => {
            validate_symbolic_argument_type(key, caller_scope, depth + 1, ground)?;
            validate_symbolic_argument_type(value, caller_scope, depth + 1, ground)
        }
        SchemeType::Record { fields, tail } => {
            for ty in fields.values() {
                validate_symbolic_argument_type(ty, caller_scope, depth + 1, ground)?;
            }
            if let SchemeRowTail::Parameter(id) = tail {
                let Some(&binder) = caller_scope.row_binders.get(&id.0) else {
                    return Err(IrVerifyError::new("scheme substitution row binder is out of scope"));
                };
                if fields
                    .keys()
                    .any(|name| !caller_scope.row_lacks[binder].contains(name))
                {
                    return Err(IrVerifyError::new(
                        "scheme substitution row lacks do not cover its explicit fields",
                    ));
                }
            }
            Ok(())
        }
        SchemeType::Union(members) => {
            for member in members {
                validate_symbolic_argument_type(member, caller_scope, depth + 1, ground)?;
            }
            Ok(())
        }
    }
}

fn substitute_scheme_type(
    ty: &SchemeType,
    callee_scope: &SchemeScope,
    substitution: &SymbolicCallSubstitution,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<SchemeType, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("generic call scheme substitution is too deep"));
    }
    budget.charge(1)?;
    let nested = |ty, budget: &mut SchemeInstantiationBudget| {
        substitute_scheme_type(ty, callee_scope, substitution, budget, depth + 1)
    };
    Ok(match ty {
        SchemeType::Callable { kind, monotype, effects } => {
            let params = monotype.params().iter().map(|parameter| {
                budget.charge(1)?;
                Ok(SchemeParameter {
                    name: parameter.name,
                    ty: nested(&parameter.ty, budget)?,
                    schema_expectation: parameter.schema_expectation.as_ref().map(|schema| schema.try_map(&mut |ty| substitute_scheme_type(ty, callee_scope, substitution, budget, depth + 1))).transpose()?,
                    defaulted: parameter.defaulted,
                    rest: parameter.rest,
                })
            }).collect::<Result<Vec<_>, IrVerifyError>>()?;
            SchemeType::Callable {
                kind: *kind,
                monotype: Arc::new(CallableMonotype::new(params, nested(monotype.return_type(), budget)?, monotype.return_schema().map(|schema| schema.try_map(&mut |ty| substitute_scheme_type(ty, callee_scope, substitution, budget, depth + 1))).transpose()?)),
                effects: effects::substitute_contract(effects, callee_scope, &substitution.effects, budget)?,
            }
        }
        SchemeType::SchemeCallable(id) => SchemeType::SchemeCallable(*id),
        SchemeType::Ground(ty) => {
            budget.charge_clone(ty)?;
            SchemeType::Ground(ty.clone())
        }
        SchemeType::Parameter(id) => {
            let Some(&binder) = callee_scope.type_binders.get(&id.0) else {
                return Err(IrVerifyError::new("scheme type parameter is out of scope"));
            };
            let ty = &substitution.types[binder];
            budget.charge_scheme_clone(ty)?;
            ty.clone()
        }
        SchemeType::List(inner) => SchemeType::List(Box::new(nested(inner, budget)?)),
        SchemeType::Map(key, value) => SchemeType::Map(
            Box::new(nested(key, budget)?),
            Box::new(nested(value, budget)?),
        ),
        SchemeType::Stream(inner) => SchemeType::Stream(Box::new(nested(inner, budget)?)),
        SchemeType::Set(inner) => SchemeType::Set(Box::new(nested(inner, budget)?)),
        SchemeType::Result(ok, error) => SchemeType::Result(
            Box::new(nested(ok, budget)?),
            Box::new(nested(error, budget)?),
        ),
        SchemeType::Optional(inner) => SchemeType::Optional(Box::new(nested(inner, budget)?)),
        SchemeType::Record { fields, tail } => {
            let mut substituted = fields
                .iter()
                .map(|(&name, ty)| Ok((name, nested(ty, budget)?)))
                .collect::<Result<BTreeMap<_, _>, IrVerifyError>>()?;
            let tail = match tail {
                SchemeRowTail::Closed => SchemeRowTail::Closed,
                SchemeRowTail::Parameter(id) => {
                    let Some(&binder) = callee_scope.row_binders.get(&id.0) else {
                        return Err(IrVerifyError::new("scheme row parameter is out of scope"));
                    };
                    let evidence = &substitution.rows[binder];
                    for (&name, ty) in &evidence.fields {
                        budget.charge(1)?;
                        budget.charge_scheme_clone(ty)?;
                        if substituted.insert(name, ty.clone()).is_some() {
                            return Err(IrVerifyError::new(
                                "generic row evidence repeats a required field",
                            ));
                        }
                    }
                    evidence.tail
                }
            };
            SchemeType::Record {
                fields: substituted,
                tail,
            }
        }
        SchemeType::Union(members) => SchemeType::Union(
            members
                .iter()
                .map(|member| nested(member, budget))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        SchemeType::Validated(validation, base) => {
            SchemeType::Validated(*validation, Box::new(nested(base, budget)?))
        }
    })
}

fn verify_symbolic_call_arguments(
    store: &FullStore,
    instruction: usize,
    target: &FullFunction,
    scheme: &FullScheme,
    callee_scope: &SchemeScope,
    caller_scheme: FullSchemeId,
    caller_scope: &SchemeScope,
    substitution: &SymbolicCallSubstitution,
    budget: &mut SchemeInstantiationBudget,
    decoders: &InstructionDecoders<'_>,
) -> Result<(), IrVerifyError> {
    let decoder = decoders.decoder(instruction)?;
    let args = match decoder.expression_view(instruction)? {
        schema::ExprView::Call { args, .. }
        | schema::ExprView::DirectPureCall { args, .. }
        | schema::ExprView::SelfCall { args, .. }
        | schema::ExprView::DynamicCall { args, .. } => args,
        _ => return Err(IrVerifyError::new("generic call instruction has an invalid view")),
    };
    let arguments = args.collect::<Result<Vec<_>, _>>()?;
    let params = bounded(target.params, &store.params, "generic target parameter range is invalid")?;
    let scheme_params = bounded(scheme.params, &store.scheme_params, "scheme parameter range is invalid")?;
    if params.len() != scheme_params.len() {
        return Err(IrVerifyError::new("generic call parameters do not match checked parameter slots"));
    }
    let rest = params.iter().position(|parameter| parameter.flags & 1 != 0);
    if rest.is_some_and(|slot| slot + 1 != params.len()) { return Err(IrVerifyError::new("generic rest parameter is not final")); }
    let fixed = rest.unwrap_or(params.len());
    let required = params[..fixed].iter().rposition(|parameter| parameter.flags & 2 == 0).map_or(0, |slot| slot + 1);
    if arguments.len() < required || rest.is_none() && arguments.len() > fixed {
        return Err(IrVerifyError::new("generic call arguments do not match checked parameter slots"));
    }
    let mut binder_evidence = BTreeSet::new();
    let mut row_evidence = BTreeSet::new();
    for (slot, argument) in arguments.iter().enumerate() {
        budget.charge(1)?;
        let parameter = &scheme_params[slot.min(fixed)];
        let mut parameter_type = decode_scheme_type(store, callee_scope, parameter.ty, budget, 0)?;
        let mut expected = substitute_scheme_type(&parameter_type, callee_scope, substitution, budget, 0)?;
        let value = match argument {
            super::decode::CallArgView::Default(actual) if slot < fixed && *actual == slot && params[slot].flags & 2 != 0 => continue,
            super::decode::CallArgView::Default(_) => return Err(IrVerifyError::new("generic default argument has no matching parameter")),
            super::decode::CallArgView::Single(value) if slot < fixed => value,
            super::decode::CallArgView::Single(value) => {
                parameter_type = match parameter_type {
                    SchemeType::List(item) => *item,
                    SchemeType::Ground(Type::List(item)) => SchemeType::Ground(*item),
                    _ => return Err(IrVerifyError::new("generic rest parameter has no list domain")),
                };
                expected = match expected {
                    SchemeType::List(item) => *item,
                    SchemeType::Ground(Type::List(item)) => SchemeType::Ground(*item),
                    _ => return Err(IrVerifyError::new("generic rest parameter has no list domain")),
                };
                value
            }
            super::decode::CallArgView::Splice(value) if slot >= fixed && rest.is_some() => value,
            super::decode::CallArgView::Splice(_) => return Err(IrVerifyError::new("generic fixed parameter cannot be supplied by a splice")),
        };
        let actual = scheme_body_fact_type(store, caller_scheme, value.raw(), FullSchemeBodyFactKind::Expression)?.ok_or_else(|| IrVerifyError::new("generic call argument has no checked scheme fact"))?;
        let actual = decode_scheme_type(store, caller_scope, actual, budget, 0)?;
        let direct = actual == expected || actual == SchemeType::Ground(Type::Null) && matches!(expected, SchemeType::Optional(_)) || matches!((actual.closed_ground_type(), expected.closed_ground_type()), (Some(actual), Some(expected)) if actual.matches_expected(&expected)) || expected.closed_ground_type().is_some_and(|expected| body_type_matches_ground(&actual, &expected));
        let known = !direct && applications::known_symbolic_call_argument_matches(store, decoder.owner, caller_scope, &actual, &expected, budget)?;
        if !direct && !known { return Err(IrVerifyError::new("generic call argument does not match its checked scheme fact")); }
        let source = if known { SymbolicEvidenceSource::KnownArgument } else { SymbolicEvidenceSource::Argument };
        verify_symbolic_argument_evidence(&parameter_type, &actual, callee_scope, substitution, source, &mut binder_evidence, budget, 0)?;
        row_evidence.extend(scheme_type_binders(store, parameter.ty, budget)?.1);
    }
    extend_symbolic_iteration_evidence(store, callee_scope, caller_scope, substitution, &mut binder_evidence, budget)?;
    let mut evidence = SchemeBinderEvidence { types: binder_evidence, rows: row_evidence };
    applications::extend_call_binder_evidence(store, scheme, callee_scope, applications::ApplicationSubstitution::Symbolic(substitution), &mut evidence, budget)?;
    let binder_evidence = evidence.types;
    for (binder, ty) in substitution.types.iter().enumerate() {
        if !binder_evidence.contains(&binder) && scheme_type_contains_any(ty, budget)? {
            return Err(IrVerifyError::new("dynamic generic type binder has no checked input evidence"));
        }
    }
    Ok(())
}

fn store_widens_binder(
    store: &FullStore,
    scope: &SchemeScope,
    scheme: &FullScheme,
    substitution: &ValidatedCallSubstitution<'_>,
    parameter: SchemeTypeId,
    binder_type: &Type,
    actual: &Type,
    budget: &mut SchemeInstantiationBudget,
) -> Result<bool, IrVerifyError> {
    let node = store.scheme_type(parameter)?;
    if node.tag != FullSchemeTypeTag::Parameter
        || !matches!(binder_type, Type::Record(_)) || !matches!(actual, Type::Record(_))
        || !actual.matches_expected(binder_type) || binder_type.matches_expected(actual)
    { return Ok(false); }
    for encoded in bounded(scope.owned_requirements(scheme)?.operations, &store.scheme_operations, "scheme operation range is invalid")? {
        budget.charge(1)?;
        let super::schemes::FullSealedOperation::StoreValue { storage, replacement } = encoded else { continue };
        let storage = store.scheme_type(*storage)?;
        if storage.tag == FullSchemeTypeTag::Parameter && storage.first == node.first
            && substitution.instantiate(scope, *replacement, budget, 0)? == *binder_type
        { return Ok(true); }
    }
    Ok(false)
}

fn scheme_type_contains_any(ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        budget.charge(1)?;
        match ty {
            SchemeType::Ground(ty) if ty.contains_any() => return Ok(true),
            SchemeType::Callable { monotype, .. } => { pending.extend(monotype.params().iter().map(|parameter| &parameter.ty)); pending.push(monotype.return_type()); }
            SchemeType::List(inner) | SchemeType::Stream(inner) | SchemeType::Set(inner) | SchemeType::Optional(inner) | SchemeType::Validated(_, inner) => pending.push(inner),
            SchemeType::Map(key, value) | SchemeType::Result(key, value) => { pending.push(key); pending.push(value); }
            SchemeType::Record { fields, .. } => pending.extend(fields.values()),
            SchemeType::Union(members) => pending.extend(members),
            _ => {}
        }
    }
    Ok(false)
}

fn extend_symbolic_iteration_evidence(
    store: &FullStore,
    callee: &SchemeScope,
    caller: &SchemeScope,
    substitution: &SymbolicCallSubstitution,
    evidence: &mut BTreeSet<usize>,
    budget: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let mut pending = evidence.iter().copied().collect::<Vec<_>>();
    while let Some(source) = pending.pop() {
        budget.charge(1)?;
        let Some(iteration) = callee.type_parameters[source].iteration()? else { continue };
        let actual = iteration_contract(store, &substitution.types[source], caller, budget)?;
        let item = decode_scheme_type(store, callee, iteration.item, budget, 0)?;
        let mut derived = BTreeSet::new();
        verify_symbolic_argument_evidence(&item, &actual.item, callee, substitution, SymbolicEvidenceSource::Iteration, &mut derived, budget, 0)?;
        match (iteration.policy.error(), actual.policy.error()) {
            (Some(expected), Some(actual)) => {
                let expected = decode_scheme_type(store, callee, *expected, budget, 0)?;
                verify_symbolic_argument_evidence(&expected, actual, callee, substitution, SymbolicEvidenceSource::Iteration, &mut derived, budget, 0)?;
            }
            (_, None) => {},
            _ => return Err(IrVerifyError::new("generic call does not retain its iteration failure domain")),
        }
        for binder in derived {
            if evidence.insert(binder) { pending.push(binder); }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum SymbolicEvidenceSource {
    Argument,
    KnownArgument,
    Iteration,
    Projection,
}

fn verify_symbolic_argument_evidence(
    parameter: &SchemeType,
    actual: &SchemeType,
    scope: &SchemeScope,
    substitution: &SymbolicCallSubstitution,
    source: SymbolicEvidenceSource,
    evidence: &mut BTreeSet<usize>,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<(), IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("generic call argument type nesting is too deep")); }
    budget.charge(1)?;
    if let SchemeType::Parameter(id) = parameter {
        let binder = *scope.type_binders.get(&id.0).ok_or_else(|| IrVerifyError::new("scheme type parameter is out of scope"))?;
        if source == SymbolicEvidenceSource::KnownArgument {
            evidence.insert(binder);
            return Ok(());
        }
        if !body_types_equal(actual, &substitution.types[binder]) {
            if source == SymbolicEvidenceSource::Projection { return Ok(()); }
            if source == SymbolicEvidenceSource::Iteration && !scheme_type_contains_any(&substitution.types[binder], budget)? && body_type_matches(actual, &substitution.types[binder], budget)? { return Ok(()); }
            return Err(IrVerifyError::new("generic type binder disagrees with the checked argument"));
        }
        evidence.insert(binder);
        return Ok(());
    }
    if !parameter.contains_parameter() { return Ok(()); }
    let expanded;
    let actual = if let SchemeType::Ground(ty) = actual {
        budget.charge_clone(ty)?;
        let ground = |ty: &Type| Box::new(SchemeType::Ground(ty.clone()));
        expanded = match ty.unvalidated() {
            Type::List(inner) => SchemeType::List(ground(inner)),
            Type::Stream(inner) => SchemeType::Stream(ground(inner)),
            Type::Set(inner) => SchemeType::Set(ground(inner)),
            Type::Optional(inner) => SchemeType::Optional(ground(inner)),
            Type::Map(key, value) => SchemeType::Map(ground(key), ground(value)),
            Type::Result(ok, error) => SchemeType::Result(ground(ok), ground(error)),
            Type::Record(fields) => SchemeType::Record { fields: fields.iter().map(|(&name, ty)| (name, SchemeType::Ground(ty.clone()))).collect(), tail: SchemeRowTail::Closed },
            Type::Union(members) => SchemeType::Union(members.iter().cloned().map(SchemeType::Ground).collect()),
            Type::Callable(callable) => SchemeType::Callable {
                kind: callable.kind,
                monotype: Arc::new(CallableMonotype::new(callable.sig.params.iter().map(|parameter| SchemeParameter {
                    name: parameter.name, ty: SchemeType::Ground(parameter.ty.clone()), schema_expectation: None, defaulted: parameter.defaulted, rest: parameter.rest,
                }).collect(), SchemeType::Ground((*callable.sig.return_ty).clone()), None)),
                effects: EffectContract::from_clause(callable.sig.effects.concrete().map_err(|_| IrVerifyError::new("generic callable argument has unresolved effects"))?),
            },
            _ => SchemeType::Ground(ty.clone()),
        };
        &expanded
    } else { actual };
    let mut nested = |parameter: &SchemeType, actual: &SchemeType| verify_symbolic_argument_evidence(parameter, actual, scope, substitution, source, evidence, budget, depth + 1);
    match (parameter, actual) {
        (SchemeType::Validated(_, inner), _) => nested(inner, actual),
        (_, SchemeType::Validated(_, inner)) => nested(parameter, inner),
        (SchemeType::List(parameter), SchemeType::List(actual))
        | (SchemeType::Stream(parameter), SchemeType::Stream(actual))
        | (SchemeType::Set(parameter), SchemeType::Set(actual)) => nested(parameter, actual),
        (SchemeType::Optional(_), SchemeType::Ground(Type::Null)) => Ok(()),
        (SchemeType::Optional(parameter), SchemeType::Optional(actual)) => nested(parameter, actual),
        (SchemeType::Optional(parameter), _) => nested(parameter, actual),
        (SchemeType::Map(key, value), SchemeType::Map(actual_key, actual_value))
        | (SchemeType::Result(key, value), SchemeType::Result(actual_key, actual_value)) => { nested(key, actual_key)?; nested(value, actual_value) }
        (SchemeType::Record { fields, .. }, SchemeType::Record { fields: actual, .. }) => {
            for (name, parameter) in fields {
                let Some(actual) = actual.get(name) else {
                    return if source == SymbolicEvidenceSource::Projection { Ok(()) } else { Err(IrVerifyError::new("generic call is missing a required record field")) };
                };
                nested(parameter, actual)?;
            }
            Ok(())
        }
        (SchemeType::Callable { monotype, .. }, SchemeType::Callable { monotype: actual, .. }) => {
            if monotype.params().len() != actual.params().len() { return if source == SymbolicEvidenceSource::Projection { Ok(()) } else { Err(IrVerifyError::new("generic callable argument arity disagrees with its contract")) }; }
            for (parameter, actual) in monotype.params().iter().zip(actual.params()) { nested(&parameter.ty, &actual.ty)?; }
            nested(monotype.return_type(), actual.return_type())
        }
        (SchemeType::Union(parameters), _) => {
            let members = match actual { SchemeType::Union(members) => members.iter().collect(), actual => vec![actual] };
            for actual in members {
                let mut best = None;
                for parameter in parameters {
                    let expected = substitute_scheme_type(parameter, scope, substitution, budget, depth + 1)?;
                    if !body_types_equal(actual, &expected) && !matches!((actual.closed_ground_type(), expected.closed_ground_type()), (Some(actual), Some(expected)) if actual.matches_expected(&expected)) { continue; }
                    let mut candidate = evidence.clone();
                    if verify_symbolic_argument_evidence(parameter, actual, scope, substitution, source, &mut candidate, budget, depth + 1).is_ok() && best.as_ref().is_none_or(|best: &BTreeSet<usize>| candidate.len() > best.len()) { best = Some(candidate); }
                }
                *evidence = best.ok_or_else(|| IrVerifyError::new("generic union argument disagrees with its checked substitution"))?;
            }
            Ok(())
        }
        _ if source == SymbolicEvidenceSource::Projection => Ok(()),
        _ => Err(IrVerifyError::new("generic argument has no checked type binder shape")),
    }
}

fn verify_instantiated_call_arguments(
    store: &FullStore,
    instruction: usize,
    target: &FullFunction,
    scheme: &FullScheme,
    scope: &SchemeScope,
    substitution: &CallSubstitution,
    materialization: &mut SchemeInstantiationBudget,
    decoders: &InstructionDecoders<'_>,
    producer_proof: &mut producers::ProducerProof<'_>,
    guard_evidence: SchemeBinderEvidence,
) -> Result<Vec<producers::GroundArgumentRequest>, IrVerifyError> {
    let decoder = decoders.decoder(instruction)?;
    let view = decoder.expression_view(instruction)?;
    let args = match view {
        schema::ExprView::Call { args, .. }
        | schema::ExprView::DirectPureCall { args, .. }
        | schema::ExprView::SelfCall { args, .. }
        | schema::ExprView::DynamicCall { args, .. } => args,
        _ => return Err(IrVerifyError::new("generic call instruction has an invalid view")),
    };
    let mut arguments = Vec::new();
    for arg in args {
        arguments.push(arg?);
    }
    let params = bounded(target.params, &store.params, "generic target parameter range is invalid")?;
    let scheme_params = bounded(
        scheme.params,
        &store.scheme_params,
        "scheme parameter range is invalid",
    )?;
    if params.len() != scheme_params.len() {
        return Err(IrVerifyError::new(
            "generic call parameters do not match checked parameter slots",
        ));
    }
    let rest_index = params.iter().position(|param| param.flags & 1 != 0);
    if rest_index.is_some_and(|index| index + 1 != params.len()) {
        return Err(IrVerifyError::new("generic rest parameter is not final"));
    }
    let fixed_count = rest_index.unwrap_or(params.len());
    let required = params[..fixed_count].iter().rposition(|parameter| parameter.flags & 2 == 0).map_or(0, |slot| slot + 1);
    if arguments.len() < required || (rest_index.is_none() && arguments.len() > params.len()) {
        return Err(IrVerifyError::new("generic call arguments do not match checked parameter slots"));
    }
    let rest_item = rest_index
        .map(|index| {
            scheme_list_item(
                store,
                scheme_params[index].ty,
                &mut materialization.semantic_types,
            )
        })
        .transpose()?;
    let validated = ValidatedCallSubstitution::new(store, scope, substitution, materialization)?;
    let mut checked_arguments = Vec::with_capacity(arguments.len());
    let mut ground_arguments = Vec::new();
    for (index, argument) in arguments.iter().enumerate() {
        let (value, expected_scheme_type, expected_ground_type, is_splice) = match argument {
            super::decode::CallArgView::Default(slot) if index < fixed_count && *slot == index && params[index].flags & 2 != 0 => continue,
            super::decode::CallArgView::Default(_) => return Err(IrVerifyError::new("generic default argument has no matching parameter")),
            super::decode::CallArgView::Single(value) if index < fixed_count => {
                (value, Some(scheme_params[index].ty), None, false)
            }
            super::decode::CallArgView::Single(value) => {
                let item = rest_item.as_ref().ok_or_else(|| {
                    IrVerifyError::new("generic extra argument has no rest parameter")
                })?;
                match item {
                    SchemeTypeExpectation::Encoded(id) => (value, Some(*id), None, false),
                    SchemeTypeExpectation::Ground(ty) => (value, None, Some(ty), false),
                }
            }
            super::decode::CallArgView::Splice(_) if index < fixed_count => {
                return Err(IrVerifyError::new(
                    "generic fixed parameter cannot be supplied by a splice",
                ));
            }
            super::decode::CallArgView::Splice(value) => {
                let rest = rest_index
                    .ok_or_else(|| IrVerifyError::new("generic splice has no rest parameter"))?;
                (value, Some(scheme_params[rest].ty), None, true)
            }
        };
        let expected = expected_scheme_type
            .map(|id| {
                validated.instantiate(scope, id, materialization, 0)
            })
            .transpose()?;
        let expected = expected
            .or_else(|| expected_ground_type.cloned())
            .ok_or_else(|| IrVerifyError::new("generic call argument type is invalid"))?;
        let mut producer_argument = if is_splice { None } else { producer_proof.pipeline_item_argument_type(decoder.owner, value.raw() as usize)? };
        let literal_context = if producer_argument.is_some() { None } else { producer_proof.literal_argument_type(decoder.owner, instruction, value.raw() as usize)? };
        let has_literal_context = literal_context.is_some();
        let actual = if producer_proof.contextual_relative_path_argument(decoder.owner, value.raw() as usize, &expected)? {
            materialization.charge_clone(&expected)?;
            Some(CheckedArgumentType::Known(expected.clone()))
        } else if let Some(actual) = literal_context { Some(actual) }
        else {
            if producer_argument.is_none() && !is_splice {
                producer_argument = producer_proof.driver_scoped_argument_type(decoder.owner, value.raw() as usize)?;
            }
            if producer_argument.is_some() { None } else {
                checked_argument_type(store, &decoder, instruction, value.raw() as usize, materialization, 0)?
            }
        };
        let mut producer_contract = None;
        let mut actual = match actual {
            Some(actual) => actual,
            None if !is_splice => {
                let derived = match producer_argument {
                    Some(actual) => Some(actual),
                    None => producer_proof.derived_argument_type(decoder.owner, value.raw() as usize)?,
                };
                let actual = match derived {
                    Some(actual) => actual,
                    None => match annotated_local_argument_type(store, &decoder, value.raw() as usize, materialization)? {
                        Some(actual) => actual,
                        None if producer_proof.fresh_collection_argument(decoder.owner, value.raw() as usize, &expected)? => {
                            materialization.charge_clone(&expected)?;
                            expected.clone()
                        }
                        None => checked_record_argument_type(store, &decoder, value.raw() as usize, &expected, materialization, 0, &mut |field| producer_proof.derived_argument_type(decoder.owner, field))?
                            .ok_or_else(|| IrVerifyError::new("generic call argument has no closed checked type"))?,
                    },
                };
                ensure_closed_type(&actual)?;
                materialization.charge_clone(&actual)?;
                producer_contract = Some(actual.clone());
                CheckedArgumentType::Known(actual)
            }
            None => {
                return Err(IrVerifyError::new(
                    "generic call argument has no closed checked type",
                ));
            }
        };
        if has_literal_context && let CheckedArgumentType::Known(actual) = &actual {
            materialization.charge_clone(actual)?;
            producer_contract = Some(actual.clone());
        }
        if let CheckedArgumentType::Known(stored) = &actual
            && !stored.matches_expected(&expected)
            && producer_proof.narrowed_argument(decoder.owner, value.raw() as usize, stored, &expected)?
        {
            materialization.charge_clone(&expected)?;
            producer_contract = Some(expected.clone());
            actual = CheckedArgumentType::Known(expected.clone());
        }
        if producer_contract.is_none() && (matches!(actual, CheckedArgumentType::EmptyList(None) | CheckedArgumentType::EmptyMap)
            || (matches!(actual, CheckedArgumentType::ListItems(_))
                && matches!(store.tags.get(value.raw() as usize), Some(FullTag::ExprList | FullTag::ExprListBuild)))
            || matches!(expected.unvalidated(), Type::Result(..)))
        {
            materialization.charge_clone(&expected)?;
            producer_contract = Some(expected.clone());
        }
        if let Some(producer_contract) = producer_contract {
            materialization.charge(1)?;
            ground_arguments.push(producers::GroundArgumentRequest {
                owner: decoder.owner, call: instruction, argument: value.raw() as usize, expected: producer_contract,
            });
        }
        checked_arguments.push((expected, expected_scheme_type, is_splice, actual));
    }
    let mut binder_evidence = guard_evidence;
    for (expected, expected_scheme_type, is_splice, actual) in &checked_arguments {
        match actual {
            CheckedArgumentType::Known(actual) => {
                ensure_closed_type(actual)?;
                if !actual.matches_expected(expected) {
                    return Err(IrVerifyError::new(
                        "generic call argument does not match its checked parameter slot",
                    ));
                }
                if let Some(id) = expected_scheme_type {
                    let widened = actual != expected && store_widens_binder(store, scope, scheme, &validated, *id, expected, actual, materialization)?;
                    verify_scheme_argument_evidence(
                        store,
                        scope,
                        *id,
                        if widened { expected } else { actual },
                        &validated,
                        &mut binder_evidence,
                        materialization,
                        0,
                    )?;
                }
            }
            CheckedArgumentType::ListItems(items) if *is_splice => {
                let expected_item = expected_list_item(expected, !items.is_empty())
                    .ok_or_else(|| {
                        IrVerifyError::new(
                            "generic list literal does not match a list parameter",
                        )
                    })?;
                for item in items {
                    ensure_closed_type(item)?;
                    if !item.matches_expected(expected_item) {
                        return Err(IrVerifyError::new(
                            "generic list item does not match its checked parameter slot",
                        ));
                    }
                }
                if let Some(id) = expected_scheme_type
                    && let SchemeTypeExpectation::Encoded(item_id) = scheme_list_item(
                        store,
                        *id,
                        &mut materialization.semantic_types,
                    )?
                {
                    for item in items {
                        verify_scheme_argument_evidence(
                            store,
                            scope,
                            item_id,
                            item,
                            &validated,
                            &mut binder_evidence,
                            materialization,
                            0,
                        )?;
                    }
                }
            }
            CheckedArgumentType::ListItems(items) => {
                let expected_item = expected_list_item(expected, !items.is_empty())
                    .ok_or_else(|| {
                        IrVerifyError::new(
                            "generic list literal does not match a list parameter",
                        )
                    })?;
                for item in items {
                    ensure_closed_type(item)?;
                    if !item.matches_expected(expected_item) {
                        return Err(IrVerifyError::new(
                            "generic list item does not match its checked parameter slot",
                        ));
                    }
                }
                if let Some(id) = expected_scheme_type {
                    if let Some(item_scheme) = scheme_list_item_for_argument(
                        store,
                        *id,
                        &mut materialization.semantic_types,
                    )? {
                        if let SchemeTypeExpectation::Encoded(item_id) = item_scheme {
                            for item in items {
                                verify_scheme_argument_evidence(
                                    store,
                                    scope,
                                    item_id,
                                    item,
                                    &validated,
                                    &mut binder_evidence,
                                    materialization,
                                    0,
                                )?;
                            }
                        }
                    } else {
                        let actual = merge_list_item_types(items, materialization)?.ok_or_else(|| {
                            IrVerifyError::new("generic list literal has no closed checked type")
                        })?;
                        verify_scheme_argument_evidence(
                            store,
                            scope,
                            *id,
                            &actual,
                            &validated,
                            &mut binder_evidence,
                            materialization,
                            0,
                        )?;
                    }
                }
            }
            CheckedArgumentType::EmptyList(Some(actual)) => {
                ensure_closed_type(actual)?;
                if !actual.matches_expected(expected) {
                    return Err(IrVerifyError::new(
                        "generic empty list argument does not match its checked parameter slot",
                    ));
                }
                if let Some(id) = expected_scheme_type {
                    verify_scheme_argument_evidence(
                        store,
                        scope,
                        *id,
                        actual,
                        &validated,
                        &mut binder_evidence,
                        materialization,
                        0,
                    )?;
                }
            }
            CheckedArgumentType::EmptyList(None) | CheckedArgumentType::EmptyMap => {}
        }
    }
    applications::extend_call_binder_evidence(store, scheme, scope, applications::ApplicationSubstitution::Ground(&validated), &mut binder_evidence, materialization)?;
    for (expected, expected_scheme_type, _, actual) in &checked_arguments {
        let declared = match actual {
            CheckedArgumentType::EmptyList(declared) => {
                if expected_list_item(expected, false).is_none() {
                    return Err(IrVerifyError::new("empty generic list argument has no concrete list contract"));
                }
                declared.as_ref()
            }
            CheckedArgumentType::EmptyMap => {
                if !matches!(expected, Type::Map(_, _)) {
                    return Err(IrVerifyError::new("empty generic map argument has no concrete map contract"));
                }
                None
            }
            _ => continue,
        };
        if let Some(id) = expected_scheme_type {
            let (required_types, required_rows) = scheme_type_binders(
                store,
                *id,
                materialization,
            )?;
            if !required_types.is_subset(&binder_evidence.types)
                || !required_rows.is_subset(&binder_evidence.rows)
            {
                return Err(IrVerifyError::new(
                    "empty generic collection argument has no independently checked binder evidence",
                ));
            }
        }
        if let Some(declared) = declared {
            ensure_closed_type(declared)?;
            if !matches!(declared, Type::List(_)) || !declared.matches_expected(expected) {
                return Err(IrVerifyError::new(
                    "empty list initializer disagrees with its checked slot type",
                ));
            }
        }
    }
    let required = scope.binding_pack()?;
    let required_types = required.types.collect::<BTreeSet<_>>();
    let required_rows = required.rows.collect::<BTreeSet<_>>();
    if !required_types.is_subset(&binder_evidence.types)
        || !required_rows.is_subset(&binder_evidence.rows)
    {
        return Err(IrVerifyError::new(
            "generic call substitution has no independently checked argument evidence",
        ));
    }
    Ok(ground_arguments)
}

fn scheme_list_item(
    store: &FullStore,
    id: SchemeTypeId,
    materialization: &mut TypeMaterializationBudget,
) -> Result<SchemeTypeExpectation, IrVerifyError> {
    let mut current = id;
    for _ in 0..=128 {
        let node = store.scheme_type(current)?;
        match node.tag {
            FullSchemeTypeTag::List => {
                return Ok(SchemeTypeExpectation::Encoded(SchemeTypeId::from_raw(
                    node.first,
                )?));
            }
            FullSchemeTypeTag::Validated => current = SchemeTypeId::from_raw(node.first)?,
            FullSchemeTypeTag::Ground => {
                let type_id = TypeId::from_raw(node.first)
                    .ok_or_else(|| IrVerifyError::new("scheme ground type id is invalid"))?;
                let ty = store
                    .semantic
                    .to_type_with_budget(type_id, materialization)?
                    .into_unvalidated();
                return match ty {
                    Type::List(item) => Ok(SchemeTypeExpectation::Ground(*item)),
                    _ => Err(IrVerifyError::new(
                        "generic rest parameter does not have a List type",
                    )),
                };
            }
            _ => {
                return Err(IrVerifyError::new(
                    "generic rest parameter does not have a List type",
                ));
            }
        }
    }
    Err(IrVerifyError::new("generic rest parameter type is too deep"))
}

fn scheme_list_item_for_argument(
    store: &FullStore,
    id: SchemeTypeId,
    materialization: &mut TypeMaterializationBudget,
) -> Result<Option<SchemeTypeExpectation>, IrVerifyError> {
    let mut current = id;
    for _ in 0..=128 {
        let node = store.scheme_type(current)?;
        match node.tag {
            FullSchemeTypeTag::List => {
                return scheme_list_item(store, id, materialization).map(Some);
            }
            FullSchemeTypeTag::Ground => {
                let type_id = TypeId::from_raw(node.first)
                    .ok_or_else(|| IrVerifyError::new("scheme ground type id is invalid"))?;
                let actual = store
                    .semantic
                    .to_type_with_budget(type_id, materialization)?
                    .into_unvalidated();
                return Ok(match actual {
                    Type::List(item) => Some(SchemeTypeExpectation::Ground(*item)),
                    _ => None,
                });
            }
            FullSchemeTypeTag::Validated => {
                current = SchemeTypeId::from_raw(node.first)?;
            }
            _ => return Ok(None),
        }
    }
    Err(IrVerifyError::new("generic list argument type is too deep"))
}

fn verify_scheme_list_shape(store: &FullStore, id: SchemeTypeId) -> Result<(), IrVerifyError> {
    let mut current = id;
    for _ in 0..=128 {
        let node = store.scheme_type(current)?;
        match node.tag {
            FullSchemeTypeTag::List => return Ok(()),
            FullSchemeTypeTag::Validated => current = SchemeTypeId::from_raw(node.first)?,
            FullSchemeTypeTag::Ground => {
                let type_id = TypeId::from_raw(node.first)
                    .ok_or_else(|| IrVerifyError::new("scheme ground type id is invalid"))?;
                return store
                    .semantic
                    .list_item_type_id(type_id)?
                    .map(|_| ())
                    .ok_or_else(|| {
                        IrVerifyError::new("generic rest parameter does not have a List type")
                    });
            }
            _ => {
                return Err(IrVerifyError::new(
                    "generic rest parameter does not have a List type",
                ));
            }
        }
    }
    Err(IrVerifyError::new("generic rest parameter type is too deep"))
}

enum ArgumentAliasCheck {
    DriverValidatedAnnotation(TypeId),
    Annotation(TypeId),
    Declared(TypeId),
}

fn checked_argument_type<'store>(
    store: &'store FullStore,
    decoder: &FullDecoder<'store>,
    mut use_instruction: usize,
    mut instruction: usize,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<Option<CheckedArgumentType>, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("generic call argument nesting is too deep"));
    }
    let mut owned_decoder = None;
    let mut aliases = BTreeSet::new();
    let mut checks = Vec::new();
    let actual = loop {
        let current = owned_decoder.as_ref().unwrap_or(decoder);
        materialization.charge(1)?;
        if !aliases.insert((current.owner, instruction)) {
            return Err(IrVerifyError::new("generic argument alias chain contains a cycle"));
        }
        if store.tags.get(instruction) == Some(&FullTag::ExprParam)
            && store.call_instantiations.binary_search_by_key(&(instruction as u32), |instance| instance.instruction).is_ok()
        {
            let type_id = checked_expression_type_id(store, instruction as u32)
                .ok_or_else(|| IrVerifyError::new("materialized callable argument has no checked type"))?;
            let actual = store.semantic.to_type_with_budget(type_id, &mut materialization.semantic_types)?;
            ensure_closed_type(&actual)?;
            break Some(CheckedArgumentType::Known(actual));
        }
        let constructor = match current.expression_view(instruction)? {
            schema::ExprView::Ok(value) => Some((value, true)),
            schema::ExprView::Err { value, .. } => Some((value, false)),
            _ => None,
        };
        if let Some((value, success)) = constructor
            && let Some(check) = checks.last()
        {
            let type_id = match check {
                ArgumentAliasCheck::DriverValidatedAnnotation(type_id)
                | ArgumentAliasCheck::Annotation(type_id)
                | ArgumentAliasCheck::Declared(type_id) => *type_id,
            };
            let declared = store.semantic.to_type_with_budget(type_id, &mut materialization.semantic_types)?;
            if let Type::Result(ok, error) = declared.unvalidated() {
                let expected = if success { ok.as_ref() } else { error.as_ref() };
                let Some(payload) = checked_argument_type(store, current, use_instruction, value.raw() as usize, materialization, depth + 1)? else { return Ok(None) };
                let runtime_validated = matches!(check, ArgumentAliasCheck::DriverValidatedAnnotation(_))
                    && matches!(&payload, CheckedArgumentType::Known(actual) if actual.matches_expected(expected));
                if !runtime_validated && !initializer_matches_annotation(&payload, expected, materialization)? {
                    return Err(IrVerifyError::new("local initializer disagrees with its declaration annotation"));
                }
                break Some(CheckedArgumentType::Known(declared));
            }
        }
        let schema::ExprView::Param(slot) = current.expression_view(instruction)? else {
            break checked_argument_type_inner(
                store, current, use_instruction, instruction, materialization, depth,
            )?;
        };
        if super::driver_owner_index(current.owner).is_some()
            && let Some(source) = current.driver_local_let_source(
                slot,
                |amount| materialization.charge(amount),
            )?
        {
            let mut next = decoder_for_driver_step(store, source.step)?;
            next.function_signature_index.clone_from(&current.function_signature_index);
            if !next.instruction_range.contains(&source.initializer) {
                return Err(IrVerifyError::new(
                    "driver local initializer belongs to another step",
                ));
            }
            if let Some(annotation) = source.annotation {
                let annotated = store.semantic.to_type_with_budget(
                    annotation, &mut materialization.semantic_types,
                )?;
                let checked = store.semantic.to_type_with_budget(
                    source.checked_type, &mut materialization.semantic_types,
                )?;
                if checked != annotated {
                    return Err(IrVerifyError::new(
                        "driver slot type fact disagrees with its declaration annotation",
                    ));
                }
                verify_driver_annotation_runtime_type(
                    store, source.runtime_type, source.validation_type, &annotated, &checked, materialization,
                )?;
                checks.push(if source.validation_type.is_some() {
                    ArgumentAliasCheck::DriverValidatedAnnotation(annotation)
                } else {
                    ArgumentAliasCheck::Annotation(annotation)
                });
            } else {
                checks.push(ArgumentAliasCheck::Declared(source.checked_type));
            }
            instruction = source.initializer;
            use_instruction = source.initializer;
            owned_decoder = Some(next);
            continue;
        }
        let (has_local_write, initializer) = current.local_immutable_let_initializer(slot)?;
        let Some(initializer) = initializer.filter(|_| has_local_write) else {
            break checked_argument_type_inner(
                store, current, use_instruction, instruction, materialization, depth,
            )?;
        };
        let annotation = current.local_immutable_let_annotation(slot)?;
        let slot_type = current.slot_type_fact(slot)?;
        if let Some(annotation) = annotation {
            let annotated = store.semantic.to_type_with_budget(
                annotation, &mut materialization.semantic_types,
            )?;
            if let Some(slot_type) = slot_type {
                let checked = store.semantic.to_type_with_budget(
                    slot_type, &mut materialization.semantic_types,
                )?;
                if checked != annotated {
                    return Err(IrVerifyError::new(
                        "local slot type fact disagrees with its declaration annotation",
                    ));
                }
            } else if annotated != Type::Any {
                return Err(IrVerifyError::new("annotated local has no checked slot type"));
            }
            checks.push(ArgumentAliasCheck::Annotation(annotation));
        } else if let Some(slot_type) = slot_type {
            checks.push(ArgumentAliasCheck::Declared(slot_type));
        }
        instruction = initializer;
    };
    let Some(mut actual) = actual else {
        return Ok(None);
    };
    // The innermost annotation describes the initializer itself. Each other
    // one reads the type that the check before it established.
    let mut initializer = Some(instruction);
    for check in checks.into_iter().rev() {
        let literal = initializer.take();
        let type_id = match &check {
            ArgumentAliasCheck::DriverValidatedAnnotation(type_id)
            | ArgumentAliasCheck::Annotation(type_id)
            | ArgumentAliasCheck::Declared(type_id) => *type_id,
        };
        let declared = store.semantic.to_type_with_budget(
            type_id, &mut materialization.semantic_types,
        )?;
        actual = match check {
            ArgumentAliasCheck::DriverValidatedAnnotation(_) | ArgumentAliasCheck::Annotation(_) => {
                let matches = match &actual {
                    CheckedArgumentType::Known(input) if matches!(check, ArgumentAliasCheck::DriverValidatedAnnotation(_)) => {
                        ensure_closed_type(input)?;
                        input.matches_expected(&declared)
                    }
                    actual => initializer_matches_annotation(actual, &declared, materialization)?,
                };
                if !matches {
                    let current = owned_decoder.as_ref().unwrap_or(decoder);
                    let proven = match literal {
                        Some(literal) => literal_proves_type(store, current, literal, &declared, materialization, depth)?,
                        None => false,
                    };
                    if !proven { return Err(IrVerifyError::new("local initializer disagrees with its declaration annotation")); }
                }
                materialization.charge_clone(&declared)?;
                CheckedArgumentType::Known(declared)
            }
            ArgumentAliasCheck::Declared(_) => match actual {
                CheckedArgumentType::Known(actual) if actual.matches_expected(&declared) => {
                    CheckedArgumentType::Known(actual)
                }
                CheckedArgumentType::ListItems(items) => {
                    let Some(expected_item) = expected_list_item(&declared, !items.is_empty()) else {
                        return Ok(None);
                    };
                    if !items.iter().all(|item| item.matches_expected(expected_item)) {
                        return Ok(None);
                    }
                    CheckedArgumentType::ListItems(items)
                }
                CheckedArgumentType::EmptyList(_) => CheckedArgumentType::EmptyList(None),
                CheckedArgumentType::EmptyMap => CheckedArgumentType::EmptyMap,
                _ => return Ok(None),
            },
        };
    }
    Ok(Some(actual))
}

fn checked_record_argument_type<'store>(
    store: &'store FullStore,
    decoder: &FullDecoder<'store>,
    instruction: usize,
    expected: &Type,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
    derive_field: &mut dyn FnMut(usize) -> Result<Option<Type>, IrVerifyError>,
) -> Result<Option<Type>, IrVerifyError> {
    let Type::Record(expected_fields) = expected.unvalidated() else { return Ok(None) };
    let schema::ExprView::Record(mut entries) = decoder.expression_view(instruction)? else { return Ok(None) };
    let mut spread_failure = None;
    let writers = decoder.checked_record_field_writers(&mut entries, |spread| {
        match checked_argument_type(store, decoder, instruction, spread, materialization, depth) {
            Ok(Some(CheckedArgumentType::Known(source))) if matches!(source.unvalidated(), Type::Record(_)) => Ok(Arc::new(source)),
            Ok(_) => Err(IrVerifyError::new("checked record spread has no closed record type")),
            Err(error) => {
                spread_failure = Some(error.clone());
                Err(error)
            }
        }
    });
    if let Some(error) = spread_failure { return Err(error); }
    let Ok(writers) = writers else { return Ok(None) };
    let mut fields = BTreeMap::new();
    for (name, writer) in writers {
        let Some(expected_field) = expected_fields.get(&name) else { return Ok(None) };
        let value = match writer {
            super::CheckedRecordFieldWriter::Value(value) => value,
            super::CheckedRecordFieldWriter::Spread { fields: source, .. } => {
                let Type::Record(source_fields) = source.unvalidated() else { return Ok(None) };
                match source_fields.get(&name) {
                    Some(actual) if actual.matches_expected(expected_field) => {
                        fields.insert(name, expected_field.clone());
                        continue;
                    }
                    _ => return Ok(None),
                }
            }
        };
        match checked_argument_type(store, decoder, instruction, value, materialization, depth + 1)? {
            Some(CheckedArgumentType::Known(actual)) if actual.matches_expected(expected_field) => {}
            Some(CheckedArgumentType::EmptyList(None)) if matches!(expected_field.unvalidated(), Type::List(_)) => {}
            Some(CheckedArgumentType::EmptyList(Some(actual))) if actual.matches_expected(expected_field) => {}
            Some(CheckedArgumentType::EmptyMap) if matches!(expected_field.unvalidated(), Type::Map(_, _)) => {}
            Some(CheckedArgumentType::ListItems(items)) => {
                let Some(actual) = merge_list_item_types(&items, materialization)? else { return Ok(None) };
                if !actual.matches_expected(expected_field) { return Ok(None); }
            }
            None => match derive_field(value)? {
                Some(actual) if actual.matches_expected(expected_field) => {}
                _ => return Ok(None),
            },
            _ if literal_proves_type(store, decoder, value, expected_field, materialization, depth + 1)? => {}
            _ => return Ok(None),
        };
        fields.insert(name, expected_field.clone());
    }
    if fields.len() != expected_fields.len() { return Ok(None); }
    let actual = Type::Record(Composite::new(fields));
    ensure_closed_type(&actual)?;
    Ok(Some(actual))
}

fn annotated_local_argument_type(
    store: &FullStore,
    decoder: &FullDecoder<'_>,
    instruction: usize,
    materialization: &mut SchemeInstantiationBudget,
) -> Result<Option<Type>, IrVerifyError> {
    let schema::ExprView::Param(slot) = decoder.expression_view(instruction)? else {
        return Ok(None);
    };
    let (annotation, checked_type, initializer, initializer_step) = if super::driver_owner_index(decoder.owner).is_some() {
        let Some(source) = decoder.driver_local_let_source(slot, |amount| materialization.charge(amount))? else {
            return Ok(None);
        };
        (source.annotation, Some(source.checked_type), source.initializer, Some(source.step))
    } else {
        let (has_local_write, initializer) = decoder.local_immutable_let_initializer(slot)?;
        if !has_local_write { return Ok(None); }
        let Some(initializer) = initializer else { return Ok(None) };
        (
            decoder.local_immutable_let_annotation(slot)?,
            decoder.checked_slot_type(slot)?,
            initializer,
            None,
        )
    };
    let Some(annotation) = annotation else { return Ok(None) };
    if checked_type.is_some_and(|checked| checked != annotation) {
        return Err(IrVerifyError::new(
            "local slot type fact disagrees with its declaration annotation",
        ));
    }
    let annotation = store.semantic.to_type_with_budget(
        annotation,
        &mut materialization.semantic_types,
    )?;
    ensure_closed_type(&annotation)?;
    if annotation.contains_any() { return Ok(None); }
    if matches!(annotation.unvalidated(), Type::Set(_) | Type::Map(_, _)) {
        let empty = match initializer_step {
            Some(step) => decoder_for_driver_step(store, step)?.is_empty_collection_module_call(initializer, &annotation)?,
            None => decoder.is_empty_collection_module_call(initializer, &annotation)?,
        };
        return Ok(empty.then_some(annotation));
    }
    let records = match annotation.unvalidated() {
        Type::Record(_) => true,
        Type::Optional(payload) => matches!(payload.as_ref(), Type::Record(_)),
        _ => false,
    };
    if !records || store.tags.get(initializer) != Some(&FullTag::ExprRecord) {
        return Ok(None);
    }
    Ok(Some(annotation))
}

/// Whether the literal at `instruction` holds a `required` where its own type
/// does not say so: an integer within the bounds, a relative path, or a list,
/// record, map or branch whose parts each do.
fn literal_proves_type<'store>(
    store: &'store FullStore,
    decoder: &FullDecoder<'store>,
    instruction: usize,
    required: &Type,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<bool, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("annotated initializer nesting is too deep"));
    }
    materialization.charge(1)?;
    if producers::bounded_integer_literal(store, decoder, instruction, required)? { return Ok(true); }
    let mut part = |value: usize, required: &Type| {
        if let Some(actual) = checked_argument_type(store, decoder, value, value, materialization, depth + 1)?
            && initializer_matches_annotation(&actual, required, materialization)?
        { return Ok(true); }
        literal_proves_type(store, decoder, value, required, materialization, depth + 1)
    };
    let payload = match required { Type::Optional(payload) => payload.as_ref(), required => required };
    match decoder.expression_view(instruction)? {
        schema::ExprView::Path(path) => return Ok(payload == &Type::rel_path() && crate::sema::validated::is_rel_path(path)),
        schema::ExprView::List(items) => {
            let Some(item_type) = expected_list_item(payload, items.len() != 0) else { return Ok(false) };
            for item in items {
                if !part(item?.raw() as usize, item_type)? { return Ok(false); }
            }
            return Ok(true);
        }
        schema::ExprView::MapLiteral(entries) => {
            let Type::Map(key_type, value_type) = payload else { return Ok(false) };
            for entry in entries {
                let (key, value, _) = entry?;
                let Some(key) = key else { return Ok(false) };
                if !part(key.raw() as usize, key_type)? || !part(value.raw() as usize, value_type)? { return Ok(false); }
            }
            return Ok(true);
        }
        schema::ExprView::Record(_) =>
            return Ok(checked_record_argument_type(store, decoder, instruction, payload, materialization, depth + 1, &mut |_| Ok(None))?.is_some()),
        _ => {}
    }
    let mut results = Vec::new();
    if !producers::push_selected_results(decoder, instruction, &mut results)? || results.is_empty() { return Ok(false); }
    for result in results {
        if !part(result, required)? { return Ok(false); }
    }
    Ok(true)
}

fn closed_literal_argument_type(actual: CheckedArgumentType, materialization: &mut SchemeInstantiationBudget) -> Result<Option<Type>, IrVerifyError> {
    match actual {
        CheckedArgumentType::Known(actual) | CheckedArgumentType::EmptyList(Some(actual)) => {
            ensure_closed_type(&actual)?;
            Ok(Some(actual))
        }
        CheckedArgumentType::ListItems(items) => merge_list_item_types(&items, materialization),
        CheckedArgumentType::EmptyList(None) | CheckedArgumentType::EmptyMap => Ok(None),
    }
}

fn checked_argument_type_inner<'store>(
    store: &'store FullStore,
    decoder: &FullDecoder<'store>,
    use_instruction: usize,
    instruction: usize,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<Option<CheckedArgumentType>, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new(
            "generic call argument nesting is too deep",
        ));
    }
    materialization.charge(1)?;
    if let schema::ExprView::CheckedValue { check: ValueCheckView::Ground(check), .. } =
        decoder.expression_view(instruction)?
    {
        let checked_type = store
            .semantic
            .to_type_with_budget(check.ty.id, &mut materialization.semantic_types)?;
        ensure_closed_type(&checked_type)?;
        return Ok(Some(CheckedArgumentType::Known(checked_type)));
    }
    if decoder.is_empty_list_literal_expression(instruction)? {
        return Ok(Some(CheckedArgumentType::EmptyList(None)));
    }
    match decoder.expression_view(instruction)? {
        schema::ExprView::Null => return Ok(Some(CheckedArgumentType::Known(Type::Null))),
        schema::ExprView::ValueBlock { mut body, .. } => {
            materialization.charge(body.len())?;
            return match decoder.checked_value_block_result(&mut body)? {
                super::CheckedValueBlockResult::Tail(tail) => checked_argument_type(store, decoder, tail, tail, materialization, depth + 1),
                super::CheckedValueBlockResult::Unit => Ok(Some(CheckedArgumentType::Known(Type::Unit))),
                super::CheckedValueBlockResult::DoesNotComplete => Ok(None),
            };
        }

        schema::ExprView::IfExpr { branches, else_value, .. } => {
            let mut joined = producers::ConditionalProducerType::new();
            for arm in branches.map(|branch| branch.map(|(_, value)| value.raw() as usize))
                .chain(std::iter::once(Ok(else_value.raw() as usize)))
            {
                materialization.charge(1)?;
                let Some(arm) = decoder.checked_branch_value_instruction(arm?)? else { continue };
                let Some(actual) = checked_argument_type(store, decoder, arm, arm, materialization, depth + 1)? else { return Ok(None) };
                let Some(actual) = closed_literal_argument_type(actual, materialization)? else { return Ok(None) };
                joined.observe(Some(Arc::new(actual)));
            }
            let (actual, unknown) = joined.finish(materialization)?;
            if unknown { return Ok(None); }
            return actual.map(|actual| {
                materialization.charge_clone(&actual)?;
                Ok(CheckedArgumentType::Known(Arc::unwrap_or_clone(actual)))
            }).transpose();
        }

        schema::ExprView::Record(entries) if super::driver_owner_index(decoder.owner).is_some() => {
            for entry in entries {
                materialization.charge(1)?;
                let (super::decode::RecordEntryView::Field(_, value) | super::decode::RecordEntryView::Spread(value)) = entry?;
                let value = value.raw() as usize;
                let unproven = match decoder.expression_view(value)? {
                    schema::ExprView::Param(slot) => decoder.is_driver_block_local(slot, &mut |amount| materialization.charge(amount))?,
                    schema::ExprView::Record(_) | schema::ExprView::List(_) =>
                        checked_argument_type(store, decoder, use_instruction, value, materialization, depth + 1)?.is_none(),
                    _ => false,
                };
                if unproven { return Ok(None); }
            }
        }
        schema::ExprView::EmptyMap => return Ok(Some(CheckedArgumentType::EmptyMap)),
        schema::ExprView::MapLiteral(mut entries) => {
            let mut key_type = None;
            let mut values = Vec::new();
            while entries.len() != 0 {
                materialization.charge(1)?;
                let (key, value, _) = entries.next().transpose()?.ok_or_else(|| IrVerifyError::new("map literal entry is missing"))?;
                let Some(value) = checked_argument_type(store, decoder, use_instruction, value.raw() as usize, materialization, depth + 1)? else { return Ok(None) };
                let (key, value) = if let Some(key) = key {
                    let Some(key) = checked_argument_type(store, decoder, use_instruction, key.raw() as usize, materialization, depth + 1)? else { return Ok(None) };
                    let Some(key) = closed_literal_argument_type(key, materialization)? else { return Ok(None) };
                    let Some(value) = closed_literal_argument_type(value, materialization)? else { return Ok(None) };
                    (key, value)
                } else {
                    if matches!(value, CheckedArgumentType::EmptyMap) { continue; }
                    let Some(value) = closed_literal_argument_type(value, materialization)? else { return Ok(None) };
                    let Type::Map(key, value) = value.into_unvalidated() else { return Ok(None) };
                    (*key, *value)
                };
                if !key.is_map_key() { return Ok(None); }
                if let Some(expected) = &key_type {
                    if !initializer_type_matches_annotation(&key, expected, materialization, 0)? { return Ok(None); }
                } else { key_type = Some(key); }
                values.push(value);
            }
            let Some(key) = key_type else { return Ok(Some(CheckedArgumentType::EmptyMap)) };
            let Some(Type::List(value)) = merge_list_item_types(&values, materialization)? else { return Ok(None) };
            for actual in &values {
                if !initializer_type_matches_annotation(actual, &value, materialization, 0)? { return Ok(None); }
            }
            ensure_closed_type(&value)?;
            materialization.charge(3)?;
            return Ok(Some(CheckedArgumentType::Known(Type::Map(Box::new(key), value))));
        }
        schema::ExprView::List(mut values) => {
            let mut item_types = Vec::new();
            for value in &mut values {
                let Some(item) = checked_argument_type(
                    store,
                    decoder,
                    use_instruction,
                    value?.raw() as usize,
                    materialization,
                    depth + 1,
                )?
                else {
                    return Ok(None);
                };
                match item {
                    CheckedArgumentType::Known(ty) => item_types.push(ty),
                    CheckedArgumentType::ListItems(items) => {
                        let Some(ty) = merge_list_item_types(&items, materialization)? else {
                            return Ok(None);
                        };
                        item_types.push(ty);
                    }
                    CheckedArgumentType::EmptyList(_) | CheckedArgumentType::EmptyMap => return Ok(None),
                }
            }
            return Ok(Some(CheckedArgumentType::ListItems(item_types)));
        }
        schema::ExprView::ListBuild(mut values) => {
            let mut item_types = Vec::new();
            for entry in &mut values {
                let (splice, value, _) = entry?;
                let Some(actual) = checked_argument_type(
                    store,
                    decoder,
                    use_instruction,
                    value.raw() as usize,
                    materialization,
                    depth + 1,
                )?
                else {
                    return Ok(None);
                };
                match (splice, actual) {
                    (true, CheckedArgumentType::EmptyList(None)) => {}
                    (true, CheckedArgumentType::EmptyList(Some(actual))) => {
                        let Type::List(item) = actual.unvalidated() else {
                            return Ok(None);
                        };
                        materialization.charge_clone(item)?;
                        item_types.push(item.as_ref().clone());
                    }
                    (true, CheckedArgumentType::Known(actual)) => {
                        let Type::List(item) = actual.unvalidated() else {
                            return Ok(None);
                        };
                        materialization.charge_clone(item)?;
                        item_types.push(item.as_ref().clone());
                    }
                    (true, CheckedArgumentType::ListItems(items)) => {
                        let Some(Type::List(item)) =
                            merge_list_item_types(&items, materialization)?
                        else {
                            if items.is_empty() {
                                continue;
                            }
                            return Ok(None);
                        };
                        item_types.push(*item);
                    }
                    (false, CheckedArgumentType::Known(actual)) => item_types.push(actual),
                    (false, CheckedArgumentType::ListItems(items)) => {
                        let Some(actual) = merge_list_item_types(&items, materialization)? else {
                            return Ok(None);
                        };
                        item_types.push(actual);
                    }
                    (false, CheckedArgumentType::EmptyList(Some(actual))) => {
                        item_types.push(actual);
                    }
                    (false, CheckedArgumentType::EmptyList(None)) | (_, CheckedArgumentType::EmptyMap) => return Ok(None),
                }
            }
            if item_types.is_empty() {
                return Ok(Some(CheckedArgumentType::EmptyList(None)));
            }
            return Ok(Some(CheckedArgumentType::ListItems(item_types)));
        }
        schema::ExprView::Param(slot) => {
            if super::driver_owner_index(decoder.owner).is_none() {
                let (has_local_write, initializer) = decoder.local_immutable_let_initializer(slot)?;
                if has_local_write {
                    if initializer.is_some() {
                        return Err(IrVerifyError::new("generic argument alias was not resolved"));
                    }
                    let Some(actual) = decoder.local_immutable_let_scalar_type(slot)? else {
                        return Ok(None);
                    };
                    materialization.charge_clone(&actual)?;
                    if let Some(slot_type) = decoder.checked_slot_type(slot)?
                        && store.semantic.to_type_with_budget(
                            slot_type,
                            &mut materialization.semantic_types,
                        )? != actual
                    {
                        return Err(IrVerifyError::new(
                            "local scalar writer disagrees with its checked slot type",
                        ));
                    }
                    return Ok(Some(CheckedArgumentType::Known(actual)));
                }
            }
            let mut charge = |amount| materialization.charge(amount);
            // Only the producer proof relates a block local to all its writers.
            if decoder.is_driver_block_local(slot, &mut charge)? { return Ok(None); }
            let initializer = decoder.match_bind_initializer_for_use(use_instruction, slot, &mut charge)?;
            if let Some(initializer) = initializer {
                return checked_argument_type(
                    store,
                    decoder,
                    use_instruction,
                    initializer,
                    materialization,
                    depth + 1,
                );
            }
            if super::driver_owner_index(decoder.owner).is_none()
                && let Some(type_id) = decoder.checked_slot_type(slot)?
            {
                return store
                    .semantic
                    .to_type_with_budget(type_id, &mut materialization.semantic_types)
                    .map(|ty| Some(CheckedArgumentType::Known(ty)));
            }
        }
        schema::ExprView::Binary {
            op: crate::syntax::node::BinaryOp::Eq | crate::syntax::node::BinaryOp::Ne | crate::syntax::node::BinaryOp::Lt
                | crate::syntax::node::BinaryOp::Le | crate::syntax::node::BinaryOp::Gt | crate::syntax::node::BinaryOp::Ge
                | crate::syntax::node::BinaryOp::In | crate::syntax::node::BinaryOp::NotIn
                | crate::syntax::node::BinaryOp::And | crate::syntax::node::BinaryOp::Or,
            ..
        } => return Ok(Some(CheckedArgumentType::Known(Type::Bool))),
        schema::ExprView::Slice { base, .. } => {
            if let Some(CheckedArgumentType::Known(base_type)) = checked_argument_type(
                store,
                decoder,
                use_instruction,
                base.raw() as usize,
                materialization,
                depth + 1,
            )? {
                ensure_closed_type(&base_type)?;
                if matches!(base_type.unvalidated(), Type::List(_) | Type::Str | Type::Bytes) {
                    materialization.charge_clone(&base_type)?;
                    return Ok(Some(CheckedArgumentType::Known(base_type.into_unvalidated())));
                }
            }
        }
        schema::ExprView::Field { base, name, .. } => {
            let base_instruction = base.raw() as usize;
            if decoder.instruction_range.contains(&instruction)
                && decoder.instruction_range.contains(&base_instruction)
                && decoder.store.tags.get(base_instruction) == Some(&FullTag::ExprParam)
            {
                let Some(CheckedArgumentType::Known(base_type)) = checked_argument_type(
                    store,
                    decoder,
                    use_instruction,
                    base_instruction,
                    materialization,
                    depth + 1,
                )?
                else {
                    return Ok(None);
                };
                ensure_closed_type(&base_type)?;
                match base_type.into_unvalidated() {
                    Type::Record(fields) => {
                        let field = name;
                        let Some(field_type) = fields.get(&field) else {
                            return Ok(None);
                        };
                        materialization.charge_clone(field_type)?;
                        return Ok(Some(CheckedArgumentType::Known(field_type.clone())));
                    }
                    Type::Module(_) => {}
                    _ => return Ok(None),
                }
            }
        }
        _ => {}
    }
    let instruction = u32::try_from(instruction)
        .map_err(|_| IrVerifyError::new("checked argument instruction is out of bounds"))?;
    if let Some(type_id) = checked_expression_type_id(store, instruction) {
        return store
            .semantic
            .to_type_with_budget(type_id, &mut materialization.semantic_types)
            .map(|ty| Some(CheckedArgumentType::Known(ty)));
    }
    decoder
        .derive_checked_expression_type(instruction as usize)
        .map(|ty| ty.map(CheckedArgumentType::Known))
}

fn verify_driver_annotation_runtime_type(
    store: &FullStore,
    runtime_type: Option<super::LoweredType>,
    validation_type: Option<TypeId>,
    annotation: &Type,
    checked: &Type,
    materialization: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let validation_type = validation_type.map(|id| {
        store.semantic.to_type_with_budget(id, &mut materialization.semantic_types)
    }).transpose()?;
    super::verify_driver_annotation(annotation, runtime_type, validation_type.as_ref(), Some(checked))
}

fn initializer_matches_annotation(
    actual: &CheckedArgumentType,
    annotation: &Type,
    materialization: &mut SchemeInstantiationBudget,
) -> Result<bool, IrVerifyError> {
    // A collection literal has no one type of its own: it is each list or map
    // that takes its parts, and a value of any wider type that holds one.
    if !matches!(actual, CheckedArgumentType::Known(_)) {
        match annotation {
            Type::Any => {
                if let CheckedArgumentType::ListItems(items) = actual {
                    for item in items { ensure_closed_type(item)?; }
                }
                return Ok(true);
            }
            Type::Optional(payload) => {
                materialization.charge(1)?;
                return initializer_matches_annotation(actual, payload, materialization);
            }
            Type::Union(members) => {
                for member in members {
                    materialization.charge(1)?;
                    if initializer_matches_annotation(actual, member, materialization)? { return Ok(true); }
                }
                return Ok(false);
            }
            _ => {}
        }
    }
    Ok(match actual {
        CheckedArgumentType::Known(actual) | CheckedArgumentType::EmptyList(Some(actual)) => {
            ensure_closed_type(actual)?;
            initializer_type_matches_annotation(actual, annotation, materialization, 0)?
        }
        CheckedArgumentType::ListItems(items) => {
            let Some(expected_item) = expected_list_item(annotation, !items.is_empty()) else { return Ok(false) };
            let mut matches = true;
            for item in items {
                ensure_closed_type(item)?;
                if !initializer_type_matches_annotation(
                    item,
                    expected_item,
                    materialization,
                    0,
                )? {
                    matches = false;
                    break;
                }
            }
            matches
        }
        CheckedArgumentType::EmptyList(None) => matches!(annotation, Type::List(_)),
        CheckedArgumentType::EmptyMap => matches!(annotation, Type::Map(_, _)),
    })
}

fn initializer_type_matches_annotation(
    actual: &Type,
    annotation: &Type,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<bool, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new(
            "annotated initializer type nesting is too deep",
        ));
    }
    materialization.charge(1)?;
    match (actual, annotation) {
        (Type::Int, Type::UInt) => Ok(false),
        (Type::Validated(actual), Type::Validated(annotation)) => {
            Ok(actual.validation().implies(annotation.validation())
                && initializer_type_matches_annotation(
                    actual.base(),
                    annotation.base(),
                    materialization,
                    depth + 1,
                )?)
        }
        (Type::Validated(actual), annotation) => initializer_type_matches_annotation(
            actual.base(),
            annotation,
            materialization,
            depth + 1,
        ),
        (Type::Union(actual), Type::Union(annotation)) => {
            for actual_member in actual {
                let mut matched = false;
                for annotation_member in annotation {
                    if initializer_type_matches_annotation(
                        actual_member,
                        annotation_member,
                        materialization,
                        depth + 1,
                    )? {
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (actual, Type::Union(members)) => {
            for member in members {
                if initializer_type_matches_annotation(
                    actual,
                    member,
                    materialization,
                    depth + 1,
                )? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        (Type::Union(members), annotation) => {
            for member in members {
                if !initializer_type_matches_annotation(
                    member,
                    annotation,
                    materialization,
                    depth + 1,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Type::List(actual), Type::List(annotation))
        | (Type::Stream(actual), Type::Stream(annotation))
        | (Type::Set(actual), Type::Set(annotation))
        | (Type::Optional(actual), Type::Optional(annotation)) => {
            initializer_type_matches_annotation(
                actual,
                annotation,
                materialization,
                depth + 1,
            )
        }
        (Type::Map(actual_key, actual_value), Type::Map(annotation_key, annotation_value)) => {
            Ok(initializer_types_match_invariant(
                actual_key,
                annotation_key,
                materialization,
                depth + 1,
            )? && initializer_type_matches_annotation(
                actual_value,
                annotation_value,
                materialization,
                depth + 1,
            )?)
        }
        (Type::Null, Type::Optional(_)) => Ok(true),
        (actual, Type::Optional(annotation)) => initializer_type_matches_annotation(
            actual,
            annotation,
            materialization,
            depth + 1,
        ),
        (Type::Result(actual_ok, actual_error), Type::Result(annotation_ok, annotation_error)) => {
            Ok(initializer_type_matches_annotation(
                actual_ok,
                annotation_ok,
                materialization,
                depth + 1,
            )? && initializer_type_matches_annotation(
                actual_error,
                annotation_error,
                materialization,
                depth + 1,
            )?)
        }
        (Type::Record(actual_fields), Type::Record(annotation_fields)) => {
            for (name, annotation_field) in annotation_fields.iter() {
                let Some(actual_field) = actual_fields.get(name) else {
                    return Ok(false);
                };
                if !initializer_type_matches_annotation(
                    actual_field,
                    annotation_field,
                    materialization,
                    depth + 1,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(actual.matches_expected(annotation)),
    }
}

fn initializer_types_match_invariant(
    actual: &Type,
    annotation: &Type,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<bool, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new(
            "annotated initializer type nesting is too deep",
        ));
    }
    materialization.charge(1)?;
    if actual == annotation {
        return Ok(true);
    }
    match (actual, annotation) {
        (Type::Validated(actual), Type::Validated(annotation)) => {
            Ok(actual.validation() == annotation.validation()
                && initializer_types_match_invariant(
                    actual.base(),
                    annotation.base(),
                    materialization,
                    depth + 1,
                )?)
        }
        (Type::List(actual), Type::List(annotation))
        | (Type::Stream(actual), Type::Stream(annotation))
        | (Type::Set(actual), Type::Set(annotation))
        | (Type::Optional(actual), Type::Optional(annotation)) => {
            initializer_types_match_invariant(
                actual,
                annotation,
                materialization,
                depth + 1,
            )
        }
        (Type::Map(actual_key, actual_value), Type::Map(annotation_key, annotation_value))
        | (
            Type::Result(actual_key, actual_value),
            Type::Result(annotation_key, annotation_value),
        ) => Ok(initializer_types_match_invariant(
            actual_key,
            annotation_key,
            materialization,
            depth + 1,
        )? && initializer_types_match_invariant(
            actual_value,
            annotation_value,
            materialization,
            depth + 1,
        )?),
        (Type::Record(actual_fields), Type::Record(annotation_fields)) => {
            if actual_fields.len() != annotation_fields.len() {
                return Ok(false);
            }
            for (name, actual_field) in actual_fields.iter() {
                let Some(annotation_field) = annotation_fields.get(name) else {
                    return Ok(false);
                };
                if !initializer_types_match_invariant(
                    actual_field,
                    annotation_field,
                    materialization,
                    depth + 1,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Type::Union(actual_members), Type::Union(annotation_members)) => {
            if actual_members.len() != annotation_members.len() {
                return Ok(false);
            }
            for actual_member in actual_members {
                let mut matched = false;
                for annotation_member in annotation_members {
                    if initializer_types_match_invariant(
                        actual_member,
                        annotation_member,
                        materialization,
                        depth + 1,
                    )? {
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn runtime_complete_value_check_type(ty: &Type, materialization: &mut SchemeInstantiationBudget, depth: usize) -> Result<bool, IrVerifyError> {
    runtime_complete_check_type(ty, materialization, depth, false, None)
}

fn runtime_complete_storage_check_type(ty: &Type, materialization: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    runtime_complete_check_type(ty, materialization, 0, true, None)
}

fn runtime_complete_storage_check_from_source(actual: &Type, checked: &Type, materialization: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    let actual_dynamic = closed_type_contains_any(actual, &mut |amount| materialization.charge(amount))?;
    let checked_dynamic = closed_type_contains_any(checked, &mut |amount| materialization.charge(amount))?;
    if actual_dynamic || checked_dynamic { return Ok(false); }
    runtime_complete_check_type(checked, materialization, 0, true, Some(actual))
}

fn runtime_complete_check_type(
    ty: &Type,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
    allow_dynamic: bool,
    source: Option<&Type>,
) -> Result<bool, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new(
            "generic checked-value type nesting is too deep",
        ));
    }
    materialization.charge(1)?;
    Ok(match ty {
        Type::Null
        | Type::Bool
        | Type::Int
        | Type::UInt
        | Type::Float
        | Type::Duration
        | Type::Str
        | Type::Bytes
        | Type::Digest
        | Type::FsTree
        | Type::Regex
        | Type::Path
        | Type::ErasedRecord
        | Type::Status
        | Type::EnvPathList
        | Type::Error
        | Type::ProcessError
        | Type::Function(_)
        | Type::SchemeCallable(_)
        | Type::Command
        | Type::ProcessHandle
        | Type::NetJob
        | Type::FsRoot
        | Type::FsFile
        | Type::SharedMap
        | Type::FsLock
        | Type::SshSession
        | Type::SqliteDb
        | Type::TcpListener
        | Type::TcpConnection
        | Type::UdpSocket
        | Type::HttpStream| Type::Http2Connection
        | Type::Unit
        => true,
        Type::Optional(_) if source == Some(&Type::Null) => true,
        Type::List(item) | Type::Optional(item) => {
            let source = match (ty, source) {
                (Type::List(_), Some(Type::List(source))) | (Type::Optional(_), Some(Type::Optional(source))) => Some(source.as_ref()),
                (_, Some(Type::Any)) => Some(&Type::Any),
                _ => None,
            };
            runtime_complete_check_type(item, materialization, depth + 1, allow_dynamic, source)?
        }
        Type::Map(key, value) => {
            key.is_map_key()
                && runtime_complete_check_type(value, materialization, depth + 1, allow_dynamic,
                    match source { Some(Type::Map(_, value)) => Some(value.as_ref()), Some(Type::Any) => Some(&Type::Any), _ => None })?
        }
        Type::Set(item) => item.is_map_key(),
        Type::Record(fields) => {
            let mut complete = true;
            for (name, field_type) in fields.iter() {
                if source.is_some() { materialization.charge(1)?; }
                let source = match source { Some(Type::Record(fields)) => fields.get(name), _ => None };
                complete &= runtime_complete_check_type(field_type, materialization, depth + 1, allow_dynamic, source)?;
            }
            complete
        }
        Type::Result(success, error) => {
            let (source_success, source_error) = match source {
                Some(Type::Result(success, error)) => (Some(success.as_ref()), Some(error.as_ref())),
                _ => (None, None),
            };
            runtime_complete_check_type(success, materialization, depth + 1, allow_dynamic, source_success)?
                && runtime_complete_check_type(error, materialization, depth + 1, allow_dynamic, source_error)?
        }
        Type::Union(members) => {
            if members.is_empty() {
                false
            } else {
                let mut complete = true;
                for member in members {
                    complete &=
                        runtime_complete_check_type(member, materialization, depth + 1, allow_dynamic, None)?;
                }
                complete
            }
        }
        Type::Validated(validated) => match validated.validation() {
            Validation::Nominal(_) => false,
            _ => runtime_complete_check_type(
                validated.base(),
                materialization,
                depth + 1,
                allow_dynamic,
                source.map(Type::unvalidated),
            )?,
        },
        Type::Tag(_) => source == Some(ty),
        Type::Any => allow_dynamic || source == Some(&Type::Any),
        Type::BuiltinParameter(_)
        | Type::Inference(_)
        | Type::Unknown
        | Type::Invalid
        | Type::Stream(_)
        | Type::Module(_)
        | Type::DynamicModule
        | Type::Callable(_)
        | Type::ErrorFamily(_)
        | Type::ErrorVariant { .. }
        | Type::ErrorFacet(_) => false,
    })
}

fn merge_list_item_types(
    items: &[Type],
    materialization: &mut SchemeInstantiationBudget,
) -> Result<Option<Type>, IrVerifyError> {
    let mut items = items.iter();
    let Some(first) = items.next() else {
        return Ok(None);
    };
    materialization.charge_clone(first)?;
    let mut item = first.clone();
    for next in items {
        materialization.charge_clone(&item)?;
        materialization.charge_clone(next)?;
        let Some(merged) = merge_list_literal_item_ty(&item, next) else {
            return Ok(None);
        };
        item = merged;
    }
    materialization.charge(1)?;
    Ok(Some(Type::List(Box::new(item))))
}

/// The item contract of a list produced where `ty` is expected. A list given
/// away as `Any` promises nothing about its items.
fn produced_list_item(ty: &Type, nonempty: bool) -> Option<&Type> {
    if matches!(ty, Type::Any) { Some(ty) } else { expected_list_item(ty, nonempty) }
}

fn expected_list_item(ty: &Type, nonempty: bool) -> Option<&Type> {
    match ty {
        Type::List(item) => Some(item),
        Type::Validated(validated)
            if nonempty && validated.validation() == Validation::NonEmpty =>
        {
            let Type::List(item) = validated.base() else {
                return None;
            };
            Some(item)
        }
        Type::Optional(inner) => expected_list_item(inner, nonempty),
        Type::Union(members) => {
            let mut found = None;
            for member in members {
                if let Some(item) = expected_list_item(member, nonempty)
                    && found.replace(item).is_some()
                {
                    return None;
                }
            }
            found
        }
        _ => None,
    }
}

fn scheme_type_binders(
    store: &FullStore,
    root: SchemeTypeId,
    materialization: &mut SchemeInstantiationBudget,
) -> Result<(BTreeSet<usize>, BTreeSet<usize>), IrVerifyError> {
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    let mut types = BTreeSet::new();
    let mut rows = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        materialization.charge(1)?;
        let node = store.scheme_type(id)?;
        match node.tag {
            FullSchemeTypeTag::Callable => {
                let callable = store.scheme_callable_monotype(node.first)?;
                pending.push(callable.return_type);
                for parameter in bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")? {
                    pending.push(parameter.ty);
                }
            }
            FullSchemeTypeTag::Parameter => {
                types.insert(node.first as usize);
            }
            FullSchemeTypeTag::List
            | FullSchemeTypeTag::Stream
            | FullSchemeTypeTag::Set
            | FullSchemeTypeTag::Optional => pending.push(SchemeTypeId::from_raw(node.first)?),
            FullSchemeTypeTag::Map | FullSchemeTypeTag::Result => {
                pending.push(SchemeTypeId::from_raw(node.first)?);
                pending.push(SchemeTypeId::from_raw(node.second)?);
            }
            FullSchemeTypeTag::Record => {
                if node.first != IR_NONE {
                    rows.insert(node.first as usize);
                }
                for field in bounded(
                    node.children,
                    &store.scheme_fields,
                    "scheme record field range is invalid",
                )? {
                    pending.push(field.ty);
                }
            }
            FullSchemeTypeTag::Union => {
                for child in bounded(
                    node.children,
                    &store.scheme_children,
                    "scheme child range is invalid",
                )? {
                    pending.push(*child);
                }
            }
            FullSchemeTypeTag::Validated => pending.push(SchemeTypeId::from_raw(node.first)?),
            FullSchemeTypeTag::SchemeCallable | FullSchemeTypeTag::Ground => {}
        }
    }
    Ok((types, rows))
}

pub(super) fn scoped_expression_type(store: &FullStore, decoder: &FullDecoder<'_>, instruction: u32, scopes: &[Option<SchemeScope>], budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    Ok(scoped_expression_in_scope(store, decoder, instruction, scopes, budget)?.map(|(ty, _)| ty))
}

pub(super) fn scoped_expression_conversion(store: &FullStore, decoder: &FullDecoder<'_>, instruction: u32, scopes: &[Option<SchemeScope>], conversion: ValueConversion, budget: &mut SchemeInstantiationBudget) -> Result<Option<bool>, IrVerifyError> {
    let Some((ty, scope)) = scoped_expression_in_scope(store, decoder, instruction, scopes, budget)? else { return Ok(None) };
    scheme_conversion(&ty, conversion, &scope, budget).map(Some)
}

fn scoped_expression_in_scope(store: &FullStore, decoder: &FullDecoder<'_>, instruction: u32, scopes: &[Option<SchemeScope>], budget: &mut SchemeInstantiationBudget) -> Result<Option<(SchemeType, SchemeScope)>, IrVerifyError> {
    budget.charge(1)?;
    if !decoder.instruction_range.contains(&(instruction as usize)) { return Err(IrVerifyError::new("scoped expression belongs to another executable owner")); }
    let super::ExecutableOwner::Function(function) = super::ExecutableOwner::from_raw(decoder.owner)? else { return Ok(None); };
    let FullCallableContract::Scheme(id) = store.functions.get(function.index()).ok_or_else(|| IrVerifyError::new("scoped expression owner is invalid"))?.contract else { return Ok(None); };
    if decoder.instruction_range != store.function_instruction_range(function.index())? { return Err(IrVerifyError::new("scoped expression range disagrees with its owner")); }
    let facts = bounded(store.scheme(id)?.body_facts, &store.scheme_body_facts, "scoped expression fact range is invalid")?;
    let key = (instruction, FullSchemeBodyFactKind::Expression as u8);
    let mut comparisons = 0;
    let found = facts.binary_search_by_key(&key, |fact| { comparisons += 1; (fact.instruction, fact.kind() as u8) });
    budget.charge(comparisons)?;
    let fact = &facts[found.map_err(|_| IrVerifyError::new("scoped expression has no mandatory expression fact"))?];
    if fact.function != function { return Err(IrVerifyError::new("scoped expression fact belongs to another function")); }
    let ty = fact.ty().ok_or_else(|| IrVerifyError::new("scoped expression fact has no semantic type"))?;
    let scope = scopes.get(id.index()).and_then(Option::as_ref).ok_or_else(|| IrVerifyError::new("scoped expression owner has no binder scope"))?;
    let scope = scope.at_instruction(instruction as usize)?;
    let ty = decode_scheme_type(store, &scope, ty, budget, 0)?;
    Ok(Some((ty, scope)))
}

fn scheme_callable_source_relationship(store: &FullStore, decoder: &FullDecoder<'_>, instruction: u32, scopes: &[Option<SchemeScope>], budget: &mut SchemeInstantiationBudget) -> Result<u32, IrVerifyError> {
    match scoped_expression_type(store, decoder, instruction, scopes, budget)? {
        Some(SchemeType::SchemeCallable(id) | SchemeType::Ground(Type::SchemeCallable(id))) => store.semantic.scheme_callable_index(id),
        Some(_) => Err(IrVerifyError::new("scheme callable source expression has no relationship type")),
        None => {
            let ty = checked_expression_type_id(store, instruction).ok_or_else(|| IrVerifyError::new("scheme callable source has no checked contract"))?;
            let Type::SchemeCallable(id) = store.semantic.to_type_with_budget(ty, &mut budget.semantic_types)? else { return Err(IrVerifyError::new("scheme callable source is not quantified")); };
            store.semantic.scheme_callable_index(id)
        }
    }
}

fn checked_expression_type_id(store: &FullStore, instruction: u32) -> Option<TypeId> {
    store
        .checked_expr_types
        .binary_search_by_key(&instruction, |fact| fact.instruction)
        .ok()
        .and_then(|index| { let fact = store.checked_expr_types[index]; fact.is_contract().then_some(fact.type_id) })
}

fn verify_scheme_argument_evidence(
    store: &FullStore,
    scope: &SchemeScope,
    scheme_type: SchemeTypeId,
    actual: &Type,
    substitution: &ValidatedCallSubstitution<'_>,
    evidence: &mut SchemeBinderEvidence,
    materialization: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<(), IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("generic call argument type nesting is too deep"));
    }
    materialization.charge(1)?;
    let node = store.scheme_type(scheme_type)?;
    let actual_shape = actual.unvalidated();
    match node.tag {
        FullSchemeTypeTag::Callable => {
            let Type::Callable(actual) = actual_shape else {
                return Err(IrVerifyError::new("generic callable argument has no checked callable contract"));
            };
            let callable = store.scheme_callable_monotype(node.first)?;
            let parameters = bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")?;
            if actual.kind != callable.kind || actual.sig.params.len() != parameters.len() {
                return Err(IrVerifyError::new("generic callable argument kind or arity disagrees with its contract"));
            }
            for (parameter, actual) in parameters.iter().zip(&actual.sig.params) {
                if store.string(parameter.name)? != actual.name.as_str()
                    || (parameter.flags & 1 != 0) != actual.rest || (parameter.flags & 2 != 0) != actual.defaulted
                {
                    return Err(IrVerifyError::new("generic callable argument layout disagrees with its contract"));
                }
                verify_scheme_argument_evidence(store, scope, parameter.ty, &actual.ty, substitution, evidence, materialization, depth + 1)?;
            }
            verify_scheme_argument_evidence(store, scope, callable.return_type, &actual.sig.return_ty, substitution, evidence, materialization, depth + 1)?;
        }
        FullSchemeTypeTag::Parameter => {
            let binder = node.first as usize;
            if binder >= scope.type_parameters.len() {
                return Err(IrVerifyError::new("scheme type parameter is out of scope"));
            }
            if substitution.type_argument(binder) != Some(actual) {
                return Err(IrVerifyError::new(
                    "generic type binder disagrees with the checked argument",
                ));
            }
            evidence.types.insert(binder);
        }
        FullSchemeTypeTag::Record if node.first != IR_NONE => {
            let Type::Record(actual_fields) = actual_shape else {
                return Err(IrVerifyError::new("generic row argument is not a checked record"));
            };
            let binder = node.first as usize;
            if binder >= scope.row_parameters.len() {
                return Err(IrVerifyError::new("scheme row parameter is out of scope"));
            }
            let row_evidence = substitution.row_argument(binder).ok_or_else(|| IrVerifyError::new("generic row argument is out of scope"))?;
            let fields = bounded(node.children, &store.scheme_fields, "scheme record field range is invalid")?;
            let explicit = fields
                .iter()
                .map(|field| Ok((Name::intern(store.string(field.name)?), field.ty)))
                .collect::<Result<BTreeMap<_, _>, IrVerifyError>>()?;
            let actual_extras = actual_fields
                .iter()
                .filter(|(name, _)| !explicit.contains_key(name))
                .map(|(name, ty)| (*name, ty))
                .collect::<BTreeMap<_, _>>();
            if actual_extras.len() != row_evidence.len()
                || actual_extras
                    .iter()
                    .any(|(name, ty)| row_evidence.get(name).is_none_or(|expected| expected != *ty))
            {
                return Err(IrVerifyError::new("generic row substitution disagrees with the checked argument"));
            }
            evidence.rows.insert(binder);
            for (name, field_type) in explicit {
                let actual_field = actual_fields
                    .get(&name)
                    .ok_or_else(|| IrVerifyError::new("generic call is missing a required record field"))?;
                verify_scheme_argument_evidence(
                    store,
                    scope,
                    field_type,
                    actual_field,
                    substitution,
                    evidence,
                    materialization,
                    depth + 1,
                )?;
            }
            return Ok(());
        }
        FullSchemeTypeTag::Record => {
            if let Type::Record(actual_fields) = actual_shape {
                for field in bounded(node.children, &store.scheme_fields, "scheme record field range is invalid")? {
                    let name = Name::intern(store.string(field.name)?);
                    if let Some(actual_field) = actual_fields.get(&name) {
                        verify_scheme_argument_evidence(
                            store,
                            scope,
                            field.ty,
                            actual_field,
                            substitution,
                            evidence,
                            materialization,
                            depth + 1,
                        )?;
                    }
                }
            }
        }
        FullSchemeTypeTag::List | FullSchemeTypeTag::Stream | FullSchemeTypeTag::Set => {
            let inner = match (node.tag, actual_shape) {
                (FullSchemeTypeTag::List, Type::List(inner))
                | (FullSchemeTypeTag::Stream, Type::Stream(inner))
                | (FullSchemeTypeTag::Set, Type::Set(inner)) => inner,
                _ => return Ok(()),
            };
            verify_scheme_argument_evidence(
                store,
                scope,
                SchemeTypeId::from_raw(node.first)?,
                inner,
                substitution,
                evidence,
                materialization,
                depth + 1,
            )?;
        }
        FullSchemeTypeTag::Optional => {
            if matches!(actual_shape, Type::Null) {
                return Ok(());
            }
            let inner = match actual_shape {
                Type::Optional(inner) => inner,
                actual => actual,
            };
            verify_scheme_argument_evidence(
                store,
                scope,
                SchemeTypeId::from_raw(node.first)?,
                inner,
                substitution,
                evidence,
                materialization,
                depth + 1,
            )?;
        }
        FullSchemeTypeTag::Map => {
            if let Type::Map(key, value) = actual_shape {
                verify_scheme_argument_evidence(store, scope, SchemeTypeId::from_raw(node.first)?, key, substitution, evidence, materialization, depth + 1)?;
                verify_scheme_argument_evidence(store, scope, SchemeTypeId::from_raw(node.second)?, value, substitution, evidence, materialization, depth + 1)?;
            }
        }
        FullSchemeTypeTag::Result => {
            if let Type::Result(ok, error) = actual_shape {
                verify_scheme_argument_evidence(store, scope, SchemeTypeId::from_raw(node.first)?, ok, substitution, evidence, materialization, depth + 1)?;
                verify_scheme_argument_evidence(store, scope, SchemeTypeId::from_raw(node.second)?, error, substitution, evidence, materialization, depth + 1)?;
            }
        }
        FullSchemeTypeTag::Validated => {
            verify_scheme_argument_evidence(
                store,
                scope,
                SchemeTypeId::from_raw(node.first)?,
                actual_shape,
                substitution,
                evidence,
                materialization,
                depth + 1,
            )?;
        }
        FullSchemeTypeTag::Union => {
            let members = match actual_shape {
                Type::Union(members) => members.iter().collect(),
                actual => vec![actual],
            };
            let children = bounded(
                node.children,
                &store.scheme_children,
                "scheme union child range is invalid",
            )?;
            for actual_member in members {
                let mut best = None;
                let mut best_evidence = evidence.types.len() + evidence.rows.len();
                for child in children {
                    let child_expected = substitution.instantiate(scope, *child, materialization, depth + 1)?;
                    if !actual_member.matches_expected(&child_expected) {
                        continue;
                    }
                    let mut candidate = evidence.clone();
                    if verify_scheme_argument_evidence(
                        store,
                        scope,
                        *child,
                        actual_member,
                        substitution,
                        &mut candidate,
                        materialization,
                        depth + 1,
                    )
                    .is_ok()
                    {
                        let candidate_count = candidate.types.len() + candidate.rows.len();
                        if best.is_none() || candidate_count > best_evidence {
                            best = Some(candidate);
                            best_evidence = candidate_count;
                        }
                    }
                }
                let Some(best) = best else {
                    return Err(IrVerifyError::new(
                        "generic union argument disagrees with its checked substitution",
                    ));
                };
                *evidence = best;
            }
        }
        _ => {}
    }
    Ok(())
}

fn scheme_type_work_limit(store: &FullStore) -> usize {
    store
        .scheme_types
        .len()
        .saturating_add(store.scheme_effect_parameters.len())
        .saturating_add(store.scheme_effect_terms.len())
        .saturating_add(store.scheme_effect_predicates.len())
        .saturating_add(store.scheme_applications.len())
        .saturating_add(store.scheme_operations.len())
        .saturating_add(store.scheme_callable_values.len())
        .saturating_add(store.scheme_callable_targets.len())
        .saturating_add(store.scheme_callable_binders.len())
        .saturating_add(store.scheme_callable_calls.len())
        .saturating_add(store.value_materializations.len())
        .saturating_add(store.materialization_nodes.len())
        .saturating_add(store.materialization_edges.len())
        .saturating_add(store.materialization_leaves.len())
        .saturating_add(store.scheme_guards.len())
        .saturating_add(store.scheme_guard_reads.len())
        .saturating_add(store.call_guard_bindings.len())
        .saturating_add(store.scheme_methods.len())
        .saturating_add(store.scheme_method_slots.len())
        .saturating_add(store.scheme_method_arguments.len())
        .saturating_add(store.scheme_wrappers.len())
        .saturating_add(store.wrapper_contributions.len())
        .saturating_add(store.wrapper_completions.len())
        .saturating_add(store.call_operation_bindings.len())
        .saturating_add(store.call_method_bindings.len())
        .saturating_add(store.scheme_application_calls.len())
        .saturating_add(store.scheme_application_returns.len())
        .saturating_add(store.scheme_application_arguments.len())
        .saturating_add(store.scheme_proc_returns.len())
        .saturating_add(store.call_application_bindings.len())
        .saturating_add(store.call_application_slots.len())
        .saturating_add(store.call_effect_arguments.len())
        .saturating_add(store.scheme_effects.len())
        .saturating_mul(SCHEME_TYPE_WORK_PER_NODE)
        .saturating_add(SCHEME_TYPE_WORK_BASE)
}

pub(super) struct ValidatedCallSubstitution<'a> {
    store: &'a FullStore,
    substitution: &'a CallSubstitution,
    pack: guards::BinderPack,
    active_guard: Option<crate::sema::guarded_requirements::GuardScopeId>,
}

impl std::ops::Deref for ValidatedCallSubstitution<'_> {
    type Target = CallSubstitution;

    fn deref(&self) -> &CallSubstitution {
        self.substitution
    }
}

impl<'a> ValidatedCallSubstitution<'a> {
    pub(super) fn new(store: &'a FullStore, scope: &SchemeScope, substitution: &'a CallSubstitution, budget: &mut SchemeInstantiationBudget) -> Result<Self, IrVerifyError> {
        let pack = scope.binding_pack()?;
        let same_owner = match (&substitution.origin, scope.active_guard) {
            (CallSubstitutionOrigin::Root, None) => true,
            (CallSubstitutionOrigin::Guard { scope: id, pack: actual, .. }, Some(expected)) => *id == expected && actual == &pack,
            _ => false,
        };
        let callable_matches = match &scope.guards { guards::GuardScopes::Root => true, guards::GuardScopes::Scoped(census) => substitution.owner == Some(census.owner) };
        if !same_owner || !callable_matches || pack.types.len() != substitution.types.len()
            || pack.rows.len() != substitution.rows.len()
            || pack.effects.len() != substitution.effects.len()
        {
            return Err(IrVerifyError::new("generic call substitution does not match its binder scope"));
        }
        budget.charge(pack.types.len())?;
        for (parameter, actual) in scope.type_parameters[pack.types.clone()].iter().zip(&substitution.types) {
            ground_conversions(parameter, actual)?;
            if parameter.map_key && !actual.is_map_key() {
                return Err(IrVerifyError::new("generic substitution violates its MapKey requirement"));
            }
        }
        verify_ground_iterations(store, scope, substitution, budget)?;
        Ok(Self { store, substitution, pack, active_guard: scope.active_guard })
    }

    pub(super) fn instantiate(&self, scope: &SchemeScope, id: SchemeTypeId, budget: &mut SchemeInstantiationBudget, depth: usize) -> Result<Type, IrVerifyError> {
        if scope.active_guard != self.active_guard || scope.binding_pack()? != self.pack {
            return Err(IrVerifyError::new("generic call substitution does not match its binder scope"));
        }
        instantiate_bound_type(self.store, id, self.substitution, budget, depth)
    }
}

pub(super) fn verify_external_invocation(
    scopes: &VerifiedSchemeScopes, store: &FullStore, target: usize, instance: &super::schemes::FullInstantiation,
) -> Result<(CallSubstitution, crate::sema::types::TypedCallable), IrVerifyError> {
    let (substitution, signature) = verify_external_invocation_signature(scopes, store, target, instance)?;
    Ok((substitution, signature.into_erased()?))
}

pub(super) fn verify_external_invocation_signature(
    scopes: &VerifiedSchemeScopes, store: &FullStore, target: usize, instance: &super::schemes::FullInstantiation,
) -> Result<(CallSubstitution, VerifiedCallableSignature), IrVerifyError> {
    let function = store.functions.get(target).ok_or_else(|| IrVerifyError::new("external callable target is out of bounds"))?;
    let FullCallableContract::Scheme(id) = function.contract else { return Err(IrVerifyError::new("external callable target has no scheme")); };
    let scope = scopes.scopes.get(id.index()).and_then(Option::as_ref).ok_or_else(|| IrVerifyError::new("external callable has no verified scope"))?;
    let scheme = store.scheme(id)?;
    let mut type_coverage = vec![false; store.call_type_arguments.len()];
    let mut row_coverage = vec![false; store.call_row_arguments.len()];
    let types = mark_range(instance.type_arguments, &store.call_type_arguments, &mut type_coverage, "external type arguments are invalid")?;
    let rows = mark_range(instance.row_arguments, &store.call_row_arguments, &mut row_coverage, "external row arguments are invalid")?;
    let effects = bounded(instance.effect_arguments, &store.call_effect_arguments, "external effect arguments are invalid")?;
    let mut fields = vec![false; store.call_row_fields.len()];
    let mut substitution = build_substitution(store, scope, types, rows, effects, &mut fields)?;
    substitution.owner = Some(id);
    let mut budget = SchemeInstantiationBudget::new(store);
    guards::verify_ground_bindings(store, scheme, scope, &scopes.scopes, *instance, &substitution,
        &mut type_coverage, &mut row_coverage, &mut fields, &mut budget)?;
    effects::verify_predicates(store, scheme, scope, &substitution.effects, None, &mut budget)?;
    let validated = ValidatedCallSubstitution::new(store, scope, &substitution, &mut budget)?;
    let binding = applications::ApplicationSubstitution::Ground(&validated);
    applications::verify_bindings(store, scheme, scope, binding, None,
        bounded(instance.application_bindings, &store.call_application_bindings, "external application bindings are invalid")?, &mut budget)?;
    let operations = bounded(instance.operation_bindings, &store.call_operation_bindings, "external operation bindings are invalid")?;
    operations::verify_bindings(store, scheme, scope, binding, None, operations, &mut budget)?;
    methods::verify_bindings(store, scheme, scope, binding, None,
        bounded(instance.method_bindings, &store.call_method_bindings, "external method bindings are invalid")?, &mut budget)?;
    wrappers::verify_bindings(store, scheme, scope, binding, None, operations,
        bounded(instance.wrapper_bindings, &store.call_wrapper_bindings, "external wrapper bindings are invalid")?, &mut budget)?;
    let actual = invocation_callable_signature(store, target, &substitution)?;
    let claimed = if actual.result.iter().chain(actual.parameters.iter().flatten()).all(|schema| schema.is_vacuous()) {
        SchemeType::Ground(Type::Callable(crate::sema::types::Composite::new(actual.ty.clone())))
    } else {
        let parameters = actual.ty.sig.params.iter().zip(&actual.parameters).map(|(parameter, schema)|
            crate::sema::schemes::SchemeParameter {
                name: parameter.name,
                ty: SchemeType::Ground(parameter.ty.clone()),
                schema_expectation: schema.clone(),
                defaulted: parameter.defaulted,
                rest: parameter.rest,
            }).collect();
        let effects = actual.ty.sig.effects.contract().substitute(|_| Err(IrVerifyError::new("prepared callable effects remain unresolved")))?;
        SchemeType::Callable {
            kind: actual.ty.kind,
            monotype: Arc::new(crate::sema::schemes::CallableMonotype::new(parameters,
                SchemeType::Ground((*actual.ty.sig.return_ty).clone()), actual.result.clone())),
            effects,
        }
    };
    references::verify(store, function, scheme, scope, binding, &claimed, &mut budget)?;
    Ok((substitution, actual))
}

pub(super) fn invocation_parameter_types(
    store: &FullStore, function: usize, substitution: &CallSubstitution,
) -> Result<Vec<Type>, IrVerifyError> {
    let target = store.functions.get(function).ok_or_else(|| IrVerifyError::new("invocation parameter owner is out of bounds"))?;
    let mut budget = SchemeInstantiationBudget::new(store);
    match target.contract {
        FullCallableContract::Ground(signature) => {
            let count = store.semantic.signature_param_count(signature)?;
            budget.charge(count)?;
            (0..count).map(|slot| {
                let (_, ty, _) = store.semantic.signature_param(signature, slot)?;
                store.semantic.to_type_with_budget(ty, &mut budget.semantic_types)
            }).collect()
        }
        FullCallableContract::Scheme(id) => {
            let scheme = store.scheme(id)?;
            let parameters = scheme.params.bounds(store.scheme_params.len())
                .ok_or_else(|| IrVerifyError::new("invocation parameter range is invalid"))?;
            budget.charge(parameters.len())?;
            store.scheme_params[parameters].iter().map(|parameter| {
                instantiate_bound_type(store, parameter.ty, substitution, &mut budget, 0)
            }).collect()
        }
    }
}

pub(super) fn invocation_parameter_schemas(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
) -> Result<Vec<Option<crate::sema::constants::SchemaExpectation>>, IrVerifyError> {
    let mut schemas = Vec::new();
    let count = visit_invocation_parameter_schemas(store, target, substitution, |slot, schema| {
        schemas.resize_with(slot + 1, || None);
        schemas[slot] = Some(schema);
        Ok(())
    })?;
    schemas.resize_with(count, || None);
    Ok(schemas)
}

pub(super) fn visit_invocation_parameter_schemas(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
    mut visit: impl FnMut(usize, crate::sema::constants::SchemaExpectation) -> Result<(), IrVerifyError>,
) -> Result<usize, IrVerifyError> {
    let function = store.functions.get(target).ok_or_else(|| IrVerifyError::new("parameter schema owner is out of bounds"))?;
    let mut budget = SchemeInstantiationBudget::new(store);
    let mut decode = |slot, schema| {
        let Some(schema) = schema else { return Ok(()); };
        let decoded = decode_schema_with(store, schema, &mut budget, 0, &mut |ty, budget|
            instantiate_bound_type(store, ty, substitution, budget, 0).map(SchemeType::Ground))?;
        let schema = decoded.try_map(&mut |ty| ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("parameter schema remains unresolved")))?;
        if !schema.is_vacuous() { visit(slot, schema)?; }
        Ok(())
    };
    match function.contract {
        FullCallableContract::Ground(_) => {
            let schemas = store.function_parameter_schemas.get(target)
                .ok_or_else(|| IrVerifyError::new("ground parameter schema owner is absent"))?;
            if schemas.is_empty() { return Ok(function.params.len as usize); }
            for (slot, schema) in schemas.iter().enumerate() {
                decode(slot, *schema)?;
            }
            Ok(schemas.len())
        }
        FullCallableContract::Scheme(id) => {
            let scheme = store.scheme(id)?;
            let params = scheme.params.bounds(store.scheme_params.len()).ok_or_else(|| IrVerifyError::new("scheme parameter range is invalid"))?;
            for (slot, parameter) in store.scheme_params[params.clone()].iter().enumerate() {
                decode(slot, parameter.schema)?;
            }
            Ok(params.len())
        }
    }
}

/// A closed schema expectation of this program's pools, as the checker
/// states one.
pub(super) fn ground_schema(
    store: &FullStore, schema: super::schemes::FullSchemeSchemaExpectationId,
) -> Result<crate::sema::constants::SchemaExpectation, IrVerifyError> {
    let mut budget = SchemeInstantiationBudget::new(store);
    let substitution = CallSubstitution::default();
    decode_schema_with(store, schema, &mut budget, 0, &mut |ty, budget| instantiate_bound_type(store, ty, &substitution, budget, 0).map(SchemeType::Ground))?
        .try_map(&mut |ty| ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("link schema is not closed")))
}

pub(super) fn invocation_return_schema(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
) -> Result<Option<crate::sema::constants::SchemaExpectation>, IrVerifyError> {
    let function = store.functions.get(target).ok_or_else(|| IrVerifyError::new("return schema owner is out of bounds"))?;
    let schema = match function.contract {
        FullCallableContract::Ground(_) => store.function_return_schemas.get(target).copied()
            .ok_or_else(|| IrVerifyError::new("ground return schema owner is absent"))?,
        FullCallableContract::Scheme(id) => store.scheme(id)?.return_schema,
    };
    let mut budget = SchemeInstantiationBudget::new(store);
    schema.map(|schema| {
        let decoded = decode_schema_with(store, schema, &mut budget, 0, &mut |ty, budget|
            instantiate_bound_type(store, ty, substitution, budget, 0).map(SchemeType::Ground))?;
        let schema = decoded.try_map(&mut |ty| ty.closed_ground_type().ok_or_else(|| IrVerifyError::new("return schema remains unresolved")))?;
        Ok((!schema.is_vacuous()).then_some(schema))
    }).transpose().map(|schema| schema.flatten())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct VerifiedCallableSignature {
    pub(super) ty: crate::sema::types::TypedCallable,
    pub(super) parameters: Vec<Option<crate::sema::constants::SchemaExpectation<SchemeType>>>,
    pub(super) result: Option<crate::sema::constants::SchemaExpectation<SchemeType>>,
    /// The parameters whose type the scheme closes. Each call checks their
    /// arguments against the callable's own schema, so a type without schemas
    /// describes them.
    closed_parameters: Vec<bool>,
}

pub(super) fn invocation_callable_type(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
) -> Result<crate::sema::types::TypedCallable, IrVerifyError> {
    invocation_callable_signature(store, target, substitution)?.into_erased()
}

/// The type of an instance whose schemas each call checks for itself.
pub(super) fn invocation_ground_type(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
) -> Result<crate::sema::types::TypedCallable, IrVerifyError> {
    Ok(invocation_callable_signature(store, target, substitution)?.ty)
}

impl VerifiedCallableSignature {
    fn into_erased(self) -> Result<crate::sema::types::TypedCallable, IrVerifyError> {
        let unerased = self.parameters.iter().zip(&self.closed_parameters).filter(|(_, closed)| !**closed).filter_map(|(schema, _)| schema.as_ref());
        if self.result.iter().chain(unerased).any(|schema| !schema.is_vacuous()) {
            return Err(IrVerifyError::new("prepared callable has no complete runtime signature representation"));
        }
        Ok(self.ty)
    }
}

pub(super) fn invocation_callable_signature(
    store: &FullStore, target: usize, substitution: &CallSubstitution,
) -> Result<VerifiedCallableSignature, IrVerifyError> {
    let function = store.functions.get(target).ok_or_else(|| IrVerifyError::new("prepared callable target is out of bounds"))?;
    let metadata = store.function_metadata.get(target).ok_or_else(|| IrVerifyError::new("prepared callable metadata is absent"))?;
    let kind = metadata.callable_kind;
    let mut budget = SchemeInstantiationBudget::new(store);
    let (mut sig, parameters, result, closed_parameters) = match function.contract {
        super::schemes::FullCallableContract::Ground(signature) => {
            let signature = store.semantic.to_signature_with_budget(signature, 0, &mut budget.semantic_types)?;
            let parameters = vec![None; signature.params.len()];
            let closed = vec![true; signature.params.len()];
            (signature, parameters, None, closed)
        }
        super::schemes::FullCallableContract::Scheme(id) => {
            let scheme = store.scheme(id)?;
            let parameters = bounded(scheme.params, &store.scheme_params, "prepared callable parameter range is invalid")?;
            let physical = bounded(function.params, &store.params, "prepared callable physical parameter range is invalid")?;
            if parameters.len() != physical.len() {
                return Err(IrVerifyError::new("prepared callable parameter layout is inconsistent"));
            }
            let mut instantiate_schema = |schema| decode_schema_with(store, schema, &mut budget, 0, &mut |ty, budget|
                instantiate_bound_type(store, ty, substitution, budget, 0).map(SchemeType::Ground));
            let parameter_schemas = parameters.iter().map(|parameter| parameter.schema.map(&mut instantiate_schema).transpose()
                .map(|schema| schema.filter(|schema| !schema.is_vacuous())))
                .collect::<Result<Vec<_>, IrVerifyError>>()?;
            let result_schema = scheme.return_schema.map(&mut instantiate_schema).transpose()
                .map(|schema| schema.filter(|schema| !schema.is_vacuous()))?;
            budget.charge(parameters.len())?;
            let closed = parameters.iter().map(|parameter| instantiate_bound_type(store, parameter.ty, &CallSubstitution::default(), &mut budget, 0).is_ok()).collect();
            let params = parameters.iter().zip(physical).map(|(parameter, physical)| {
                Ok(crate::sema::types::CallableParamType {
                    name: Name::intern(store.string(physical.name)?),
                    ty: instantiate_bound_type(store, parameter.ty, substitution, &mut budget, 0)?,
                    defaulted: physical.flags & 2 != 0, rest: physical.flags & 1 != 0,
                })
            }).collect::<Result<Vec<_>, IrVerifyError>>()?;
            let return_ty = Box::new(instantiate_bound_type(store, scheme.return_type, substitution, &mut budget, 0)?);
            let effects = effects::instantiate_prepared_contract(store, scheme.effects, substitution, &mut budget)?
                .for_invocation(scheme.callable_kind).concrete().map_err(|_| IrVerifyError::new("prepared callable effects remain unresolved"))?;
            (crate::sema::types::CallableType { params, return_ty, effects: crate::sema::types::CallableEffects::from_clause(effects) }, parameter_schemas, result_schema, closed)
        }
    };
    if kind == crate::sema::types::CallableKind::Pure { sig.effects = crate::sema::types::CallableEffects::finite([]); }
    Ok(VerifiedCallableSignature { ty: crate::sema::types::TypedCallable { kind, sig }, parameters, result, closed_parameters })
}

pub(super) fn instantiate_invocation(
    store: &FullStore, owner: FullSchemeId, scheme: &FullScheme, instance: &super::schemes::FullInstantiation,
    caller: &CallSubstitution, budget: &mut SchemeInstantiationBudget,
) -> Result<CallSubstitution, IrVerifyError> {
    instantiate_invocation_pack(store, owner, super::schemes::FullBinderRanges { types: scheme.type_parameters, rows: scheme.row_parameters, effects: scheme.effect_parameters }, instance, caller, CallSubstitutionOrigin::Root, budget)
}

pub(super) fn instantiate_guard_invocation(
    store: &FullStore, owner: FullSchemeId, guard: &super::guard_schemes::FullGuardScope,
    instance: &super::schemes::FullInstantiation, caller: &CallSubstitution,
    parent: Arc<CallSubstitution>, budget: &mut SchemeInstantiationBudget,
) -> Result<CallSubstitution, IrVerifyError> {
    let id = crate::sema::guarded_requirements::GuardScopeId::from_index(guard.id as usize).map_err(|_| IrVerifyError::new("prepared guard scope is invalid"))?;
    let parent_id = match &parent.origin { CallSubstitutionOrigin::Root => IR_NONE, CallSubstitutionOrigin::Guard { scope, .. } => scope.raw() };
    if parent.owner != Some(owner) || parent_id != guard.parent { return Err(IrVerifyError::new("prepared guard has another callable or parent")); }
    let ranges = super::schemes::FullBinderRanges { types: guard.type_parameters, rows: guard.row_parameters, effects: guard.effect_parameters };
    let starts = guard.binding_starts.map(|start| start as usize);
    let pack = guards::BinderPack { types: starts[0]..starts[0] + ranges.types.len as usize, rows: starts[1]..starts[1] + ranges.rows.len as usize, effects: starts[2]..starts[2] + ranges.effects.len as usize };
    instantiate_invocation_pack(store, owner, ranges, instance, caller, CallSubstitutionOrigin::Guard { scope: id, pack, parent }, budget)
}

fn instantiate_invocation_pack(
    store: &FullStore, owner: FullSchemeId, ranges: super::schemes::FullBinderRanges,
    instance: &super::schemes::FullInstantiation, caller: &CallSubstitution,
    origin: CallSubstitutionOrigin, budget: &mut SchemeInstantiationBudget,
) -> Result<CallSubstitution, IrVerifyError> {
    let type_parameters = bounded(ranges.types, &store.scheme_type_parameters, "invocation type parameter range is invalid")?;
    let type_arguments = bounded(instance.type_arguments, &store.call_type_arguments, "invocation type argument range is invalid")?;
    let row_parameters = bounded(ranges.rows, &store.scheme_row_parameters, "invocation row parameter range is invalid")?;
    let row_arguments = bounded(instance.row_arguments, &store.call_row_arguments, "invocation row argument range is invalid")?;
    let effect_parameters = bounded(ranges.effects, &store.scheme_effect_parameters, "invocation effect parameter range is invalid")?;
    let effect_arguments = bounded(instance.effect_arguments, &store.call_effect_arguments, "invocation effect argument range is invalid")?;
    if type_parameters.len() != type_arguments.len() || row_parameters.len() != row_arguments.len()
        || effect_parameters.len() != effect_arguments.len()
    {
        return Err(IrVerifyError::new("invocation substitution is incomplete"));
    }
    budget.charge(type_parameters.len().saturating_add(row_parameters.len()).saturating_add(effect_parameters.len()))?;
    let type_arguments = type_arguments.iter().map(|argument| (argument.binder, argument)).collect::<BTreeMap<_, _>>();
    let row_arguments = row_arguments.iter().map(|argument| (argument.binder, argument)).collect::<BTreeMap<_, _>>();
    let effect_arguments = effect_arguments.iter().map(|argument| (argument.binder, argument)).collect::<BTreeMap<_, _>>();
    if type_parameters.len() != type_arguments.len() || row_parameters.len() != row_arguments.len()
        || effect_parameters.len() != effect_arguments.len()
    { return Err(IrVerifyError::new("invocation substitution binder is duplicated")); }
    let mut result = CallSubstitution { owner: Some(owner), origin, ..CallSubstitution::default() };
    for parameter in type_parameters {
        budget.charge(1)?;
        let argument = type_arguments.get(&parameter.id).ok_or_else(|| IrVerifyError::new("invocation type argument is absent"))?;
        let ty = instantiate_bound_type(store, argument.ty, caller, budget, 0)?;
        ensure_closed_type(&ty)?;
        ground_conversions(parameter, &ty)?;
        if parameter.map_key && !ty.is_map_key() {
            return Err(IrVerifyError::new("invocation violates its MapKey requirement"));
        }
        result.types.push(ty);
    }
    for parameter in row_parameters {
        budget.charge(1)?;
        let argument = row_arguments.get(&parameter.id).ok_or_else(|| IrVerifyError::new("invocation row argument is absent"))?;
        let mut fields = BTreeMap::new();
        if argument.tail != IR_NONE {
            let tail = caller.row_argument(argument.tail as usize).ok_or_else(|| IrVerifyError::new("invocation row tail is out of scope"))?;
            for (name, ty) in tail {
                budget.charge_clone(ty)?;
                fields.insert(*name, ty.clone());
            }
        }
        for field in bounded(argument.fields, &store.call_row_fields, "invocation row field range is invalid")? {
            budget.charge(1)?;
            let name = Name::intern(store.string(field.name)?);
            let ty = instantiate_bound_type(store, field.ty, caller, budget, 0)?;
            ensure_closed_type(&ty)?;
            if fields.insert(name, ty).is_some() { return Err(IrVerifyError::new("invocation row field is duplicated")); }
        }
        for lack in bounded(parameter.lacks, &store.scheme_row_lacks, "invocation row lacks range is invalid")? {
            budget.charge(1)?;
            if fields.contains_key(&Name::intern(store.string(*lack)?)) {
                return Err(IrVerifyError::new("invocation row violates a lacks constraint"));
            }
        }
        result.rows.push(fields);
    }
    for parameter in effect_parameters {
        budget.charge(1)?;
        let argument = effect_arguments.get(&parameter.id).ok_or_else(|| IrVerifyError::new("invocation effect argument is absent"))?;
        let expression = effects::instantiate_prepared_contract(store, argument.expression, caller, budget)?;
        expression.concrete().map_err(|_| IrVerifyError::new("invocation effect argument remains unresolved"))?;
        result.effects.push(expression);
    }
    Ok(result)
}

pub(super) fn instantiate_bound_type(
    store: &FullStore, id: SchemeTypeId, substitution: &CallSubstitution,
    budget: &mut SchemeInstantiationBudget, depth: usize,
) -> Result<Type, IrVerifyError> {
    let ty = instantiate_scheme_type_inner(store, id, substitution, budget, depth)?;
    ensure_closed_type(&ty)?;
    Ok(ty)
}

fn instantiate_scheme_type_inner(
    store: &FullStore,
    id: SchemeTypeId,
    substitution: &CallSubstitution,
    budget: &mut SchemeInstantiationBudget,
    depth: usize,
) -> Result<Type, IrVerifyError> {
    if depth > 128 {
        return Err(IrVerifyError::new("generic call result type nesting is too deep"));
    }
    budget.charge(1)?;
    let node = store.scheme_type(id)?;
    let ty = match node.tag {
        FullSchemeTypeTag::SchemeCallable => Type::SchemeCallable(store.semantic.scheme_callable_id(node.first)?),
        FullSchemeTypeTag::Callable => {
            let callable = store.scheme_callable_monotype(node.first)?;
            let kind = callable.kind;
            let parameters = bounded(callable.params, &store.scheme_callable_parameters, "scheme callable parameter range is invalid")?;
            if callable.return_schema.is_some() || parameters.iter().any(|parameter| parameter.schema.is_some()) {
                return Err(IrVerifyError::new("scheme callable schema contract has no ground representation"));
            }
            let params = parameters
                .iter().map(|parameter| {
                    budget.charge(1)?;
                    Ok(crate::sema::types::CallableParamType {
                        name: Name::intern(store.string(parameter.name)?),
                        ty: instantiate_scheme_type_inner(store, parameter.ty, substitution, budget, depth + 1)?,
                        defaulted: parameter.flags & 2 != 0,
                        rest: parameter.flags & 1 != 0,
                    })
                }).collect::<Result<Vec<_>, IrVerifyError>>()?;
            let return_ty = Box::new(instantiate_scheme_type_inner(store, callable.return_type, substitution, budget, depth + 1)?);
            let effects = effects::instantiate_prepared_contract(store, callable.effects, substitution, budget)?
                .concrete().map_err(|_| IrVerifyError::new("ground callable effects remain unresolved"))?;
            Type::Callable(Composite::new(crate::sema::types::TypedCallable {
                kind,
                sig: crate::sema::types::CallableType { params, return_ty, effects: crate::sema::types::CallableEffects::from_clause(effects) },
            }))
        }
        FullSchemeTypeTag::Ground => {
            let id = TypeId::from_raw(node.first)
                .ok_or_else(|| IrVerifyError::new("ground scheme type id is invalid"))?;
            store
                .semantic
                .to_type_with_budget(id, &mut budget.semantic_types)?
        }
        FullSchemeTypeTag::Parameter => {
            let binder = node.first as usize;
            let actual = substitution.type_argument(binder)
                .ok_or_else(|| IrVerifyError::new("scheme type parameter is out of scope"))?;
            budget.charge_clone(actual)?;
            actual.clone()
        }
        FullSchemeTypeTag::List => Type::List(Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?)),
        FullSchemeTypeTag::Stream => Type::Stream(Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?)),
        FullSchemeTypeTag::Set => Type::Set(Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?)),
        FullSchemeTypeTag::Optional => Type::Optional(Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?)),
        FullSchemeTypeTag::Map => Type::Map(
            Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?),
            Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.second)?, substitution, budget, depth + 1)?),
        ),
        FullSchemeTypeTag::Result => Type::Result(
            Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?),
            Box::new(instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.second)?, substitution, budget, depth + 1)?),
        ),
        FullSchemeTypeTag::Record => {
            let mut fields = BTreeMap::new();
            for field in bounded(node.children, &store.scheme_fields, "scheme record field range is invalid")? {
                let name = Name::intern(store.string(field.name)?);
                let ty = instantiate_scheme_type_inner(store, field.ty, substitution, budget, depth + 1)?;
                if fields.insert(name, ty).is_some() {
                    return Err(IrVerifyError::new("scheme record fields are duplicated"));
                }
            }
            if node.first != IR_NONE {
                let binder = node.first as usize;
                let row = substitution.row_argument(binder)
                    .ok_or_else(|| IrVerifyError::new("scheme row parameter is out of scope"))?;
                for (name, ty) in row {
                    budget.charge(1)?;
                    budget.charge_clone(ty)?;
                    if fields.insert(*name, ty.clone()).is_some() {
                        return Err(IrVerifyError::new("generic row evidence repeats a required field"));
                    }
                }
            }
            Type::Record(Composite::new(fields))
        }
        FullSchemeTypeTag::Union => {
            let members = bounded(node.children, &store.scheme_children, "scheme union child range is invalid")?
                .iter()
                .map(|child| instantiate_scheme_type_inner(store, *child, substitution, budget, depth + 1))
                .collect::<Result<Vec<_>, _>>()?;
            if crate::sema::types::union_member_error(&members).is_some() {
                return Err(IrVerifyError::new("instantiated generic union is invalid"));
            }
            Type::Union(members)
        }
        FullSchemeTypeTag::Validated => {
            let base = instantiate_scheme_type_inner(store, SchemeTypeId::from_raw(node.first)?, substitution, budget, depth + 1)?;
            let row = *store
                .scheme_validations
                .get(node.second as usize)
                .ok_or_else(|| IrVerifyError::new("scheme validation id is out of bounds"))?;
            let validation = verify_validation_row(store, row)?;
            Type::Validated(Box::new(
                ValidatedType::new(validation, base)
                    .map_err(|_| IrVerifyError::new("scheme validation does not fit its base type"))?,
            ))
        }
    };
    Ok(ty)
}

#[derive(Clone, Copy)]
enum InstructionOwner {
    Function(usize),
    Driver(usize),
}

struct InstructionDecoders<'store> {
    store: &'store FullStore,
    function_signatures: Rc<super::FunctionSignatureIndex>,
    owners: Vec<Option<InstructionOwner>>,
}

impl<'store> InstructionDecoders<'store> {
    fn new(store: &'store FullStore, function_signatures: &Rc<super::FunctionSignatureIndex>) -> Self {
        let mut owners = vec![None; store.tags.len()];
        let mut resolve = |range: std::ops::Range<usize>, owner: InstructionOwner| {
            for slot in &mut owners[range] {
                slot.get_or_insert(owner);
            }
        };
        let functions_resolved = (0..store.functions.len()).all(|index| match store.function_instruction_range(index) {
            Ok(range) => {
                resolve(range, InstructionOwner::Function(index));
                true
            }
            Err(_) => false,
        });
        if functions_resolved {
            for index in 0..store.driver_steps.len() {
                let Ok(range) = store.driver_instruction_range(index) else { break };
                resolve(range, InstructionOwner::Driver(index));
            }
        }
        Self { store, function_signatures: Rc::clone(function_signatures), owners }
    }

    fn decoder(&self, instruction: usize) -> Result<FullDecoder<'store>, IrVerifyError> {
        let mut decoder = match self.owners.get(instruction).copied().flatten() {
            Some(InstructionOwner::Function(index)) => decoder_for_function(self.store, index)?,
            Some(InstructionOwner::Driver(index)) => decoder_for_driver_step(self.store, index)?,
            None => return decoder_for_instruction(self.store, instruction, &self.function_signatures),
        };
        decoder.function_signature_index = Some(Rc::clone(&self.function_signatures));
        Ok(decoder)
    }
}

fn decoder_for_instruction<'store>(
    store: &'store FullStore,
    instruction: usize,
    function_signatures: &Rc<super::FunctionSignatureIndex>,
) -> Result<FullDecoder<'store>, IrVerifyError> {
    for (index, function) in store.functions.iter().enumerate() {
        let range = store.function_instruction_range(index)?;
        if range.contains(&instruction) {
            let mut decoder = decoder_for_function(store, index)?;
            decoder.function_signature_index = Some(Rc::clone(function_signatures));
            return Ok(decoder);
        }
        let _ = function;
    }
    for index in 0..store.driver_steps.len() {
        let range = store.driver_instruction_range(index)?;
        if range.contains(&instruction) {
            let mut decoder = decoder_for_driver_step(store, index)?;
            decoder.function_signature_index = Some(Rc::clone(function_signatures));
            return Ok(decoder);
        }
    }
    Err(IrVerifyError::new("generic call instruction has no executable owner"))
}

pub(super) fn decoder_for_driver_step(
    store: &FullStore,
    index: usize,
) -> Result<FullDecoder<'_>, IrVerifyError> {
    let step = store
        .driver_steps
        .get(index)
        .ok_or_else(|| IrVerifyError::new("generic driver step is out of bounds"))?;
    Ok(FullDecoder {
        unavailable_slot: None,
        store,
        owner: driver_owner(index).map_err(|_| IrVerifyError::new("driver owner is invalid"))?,
        instruction_range: store.driver_instruction_range(index)?,
        instruction_states: None,
        borrowed_instruction_parents: None,
            producer_prefix: None,
        instruction_proof: None,
        block_states: None,
        slot_count: step.slot_count,
        pattern_ceiling: Cell::new(usize::MAX),
        local_immutable_lets: RefCell::default(),
        binding_identity_stack: OnceCell::new(),
        binding_identity_types: OnceCell::new(),
        proven_callable_writers: RefCell::default(),
        decoded_views: super::DecodedViews::default(),
        function_signature_index: None,
        return_analysis: RefCell::default(),
        producer_demand: crate::runtime::eval::ProducerDemand::Absent,
        prepared_constant_work: Cell::new(0),
        verified: false,
    })
}

fn decoder_for_function(store: &FullStore, function_index: usize) -> Result<FullDecoder<'_>, IrVerifyError> {
    let function = store
        .functions
        .get(function_index)
        .ok_or_else(|| IrVerifyError::new("generic function is out of bounds"))?;
    Ok(FullDecoder {
        unavailable_slot: None,
        store,
        owner: IrFunctionId::new(function_index)
            .map_err(|_| IrVerifyError::new("generic function id is invalid"))?
            .raw(),
        instruction_range: store.function_instruction_range(function_index)?,
        instruction_states: None,
        borrowed_instruction_parents: None,
            producer_prefix: None,
        instruction_proof: None,
        block_states: None,
        slot_count: function.slot_count,
        pattern_ceiling: Cell::new(usize::MAX),
        local_immutable_lets: RefCell::default(),
        binding_identity_stack: OnceCell::new(),
        binding_identity_types: OnceCell::new(),
        proven_callable_writers: RefCell::default(),
        decoded_views: super::DecodedViews::default(),
        function_signature_index: None,
        return_analysis: RefCell::default(),
        producer_demand: crate::runtime::eval::ProducerDemand::Absent,
        prepared_constant_work: Cell::new(0),
        verified: false,
    })
}

fn closed_type_contains_any(ty: &Type, charge: &mut impl FnMut(usize) -> Result<(), IrVerifyError>) -> Result<bool, IrVerifyError> {
    let mut pending = vec![ty];
    let mut dynamic = false;
    while let Some(ty) = pending.pop() {
        charge(1)?;
        match ty {
            Type::BuiltinParameter(_) | Type::Inference(_) | Type::Unknown | Type::Invalid => return Err(IrVerifyError::new("scheme type contains an inference, recovery, or builtin parameter type")),
            Type::Any => dynamic = true,
            Type::List(inner) | Type::Stream(inner) | Type::Set(inner) | Type::Optional(inner) => { charge(1)?; pending.push(inner); },
            Type::Map(key, value) | Type::Result(key, value) => { charge(2)?; pending.push(key); pending.push(value); }
            Type::Record(fields) => { charge(fields.len())?; pending.extend(fields.values()); },
            Type::Union(members) => { charge(members.len())?; pending.extend(members); },
            Type::Validated(validated) => { charge(1)?; pending.push(validated.base()); },
            Type::Callable(callable) => {
                charge(callable.sig.params.len().saturating_add(1))?;
                pending.push(&callable.sig.return_ty);
                pending.extend(callable.sig.params.iter().map(|parameter| &parameter.ty));
            }
            Type::Module(module) => {
                charge(module.len())?;
                for export in module.values() {
                    match export {
                        crate::sema::types::ModuleExportType::Value { ty, .. } => { charge(1)?; pending.push(ty); },
                        crate::sema::types::ModuleExportType::Callable { sig, .. } => {
                            charge(sig.params.len().saturating_add(1))?;
                            pending.push(&sig.return_ty);
                            pending.extend(sig.params.iter().map(|parameter| &parameter.ty));
                        }
                        crate::sema::types::ModuleExportType::GenericCallable { .. } => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(dynamic)
}

pub(super) fn ensure_closed_type(ty: &Type) -> Result<(), IrVerifyError> {
    closed_type_contains_any(ty, &mut |_| Ok(())).map(|_| ())
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ProducerContextRole { Static, LiteralListData }

fn producer_context_role(tag: FullTag, ty: &Type) -> ProducerContextRole {
    if matches!(tag, FullTag::ExprList | FullTag::ExprListBuild) && matches!(ty, Type::List(_)) {
        ProducerContextRole::LiteralListData
    } else { ProducerContextRole::Static }
}

impl ProducerContextRole {
    fn verify_type(self, ty: &Type) -> Result<(), IrVerifyError> {
        match self {
            Self::Static => ensure_substitution_type(ty),
            Self::LiteralListData => ensure_closed_type(ty),
        }
    }
}

pub(super) fn ensure_producer_context_type(tag: FullTag, ty: &Type) -> Result<(), IrVerifyError> {
    producer_context_role(tag, ty).verify_type(ty)
}

pub(super) fn ensure_substitution_type(ty: &Type) -> Result<(), IrVerifyError> {
    if closed_type_contains_any(ty, &mut |_| Ok(()))? {
        return Err(IrVerifyError::new(
            format!("generic call substitution contains dynamic type {ty}"),
        ));
    }
    Ok(())
}

fn bounded<'a, T>(range: IrRange, values: &'a [T], message: &'static str) -> Result<&'a [T], IrVerifyError> {
    let bounds = range.bounds(values.len()).ok_or_else(|| IrVerifyError::new(message))?;
    Ok(&values[bounds])
}

fn mark_range<'a, T>(
    range: IrRange,
    values: &'a [T],
    coverage: &mut [bool],
    message: &'static str,
) -> Result<&'a [T], IrVerifyError> {
    let _ = range.bounds(values.len()).ok_or_else(|| IrVerifyError::new(message))?;
    let bounds = range.start as usize..range.start as usize + range.len as usize;
    if bounds.end > coverage.len() {
        return Err(IrVerifyError::new(message));
    }
    if coverage[bounds.clone()].iter().any(|covered| *covered) {
        return Err(IrVerifyError::new(message));
    }
    coverage[bounds.clone()].fill(true);
    Ok(&values[bounds])
}

fn require_empty_children(range: IrRange) -> Result<(), IrVerifyError> {
    if range.len == 0 {
        Ok(())
    } else {
        Err(IrVerifyError::new("scheme type node has unexpected child rows"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::super::semantic::SemanticPoolBuilder;
    use super::super::schemes::FullSchemeTypeNode;

    #[test]
    fn validated_substitution_checks_unused_binder_requirements_and_budget() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut store = FullStore::default();
            let mut semantic = SemanticPoolBuilder::default();
            let integer = semantic.intern_type(&mut store.semantic, &Type::Int).unwrap();
            let root = SchemeTypeId::from_raw(0).unwrap();
            store.scheme_types.push(FullSchemeTypeNode { first: integer.raw(), second: 0, children: IrRange::default(), tag: FullSchemeTypeTag::Ground, reserved: [0; 3] });
            let mut scope = symbolic_substitution_test_scope();
            let mut unused = scope.type_parameters[0];
            unused.id = 11;
            unused.binder = 1;
            Arc::make_mut(&mut scope.bindings).type_parameters.push(unused);
            Arc::make_mut(&mut scope.bindings).type_binders.insert(11, 1);
            let substitution = CallSubstitution { owner: None, types: vec![Type::Int, Type::Str], rows: vec![BTreeMap::new()], effects: Vec::new(), origin: Default::default() };
            let budget = || SchemeInstantiationBudget { remaining: 64, semantic_types: TypeMaterializationBudget::default() };
            let mut work = budget();
            let validated = ValidatedCallSubstitution::new(&store, &scope, &substitution, &mut work).unwrap();
            assert_eq!(validated.instantiate(&scope, root, &mut work, 0).unwrap(), Type::Int);
            assert!(validated.instantiate(&symbolic_substitution_test_scope(), root, &mut work, 0).is_err());
            let mut missing = substitution.clone();
            missing.types.pop();
            assert!(ValidatedCallSubstitution::new(&store, &scope, &missing, &mut budget()).is_err());
            missing = substitution.clone();
            missing.rows.clear();
            assert!(ValidatedCallSubstitution::new(&store, &scope, &missing, &mut budget()).is_err());
            missing = substitution.clone();
            missing.effects.push(EffectContract::finite(Default::default()));
            assert!(ValidatedCallSubstitution::new(&store, &scope, &missing, &mut budget()).is_err());
            let mut keyed = scope.clone();
            Arc::make_mut(&mut keyed.bindings).type_parameters[1].map_key = true;
            let mut invalid = substitution.clone();
            invalid.types[1] = Type::Float;
            assert!(ValidatedCallSubstitution::new(&store, &keyed, &invalid, &mut budget()).is_err());
            let mut converted = scope.clone();
            let mut conversions = ValueConversionSet::default();
            conversions.insert(ValueConversion::ProcessWord);
            Arc::make_mut(&mut converted.bindings).type_parameters[1].conversions = conversions.bits();
            invalid.types[1] = Type::Bytes;
            assert!(ValidatedCallSubstitution::new(&store, &converted, &invalid, &mut budget()).is_err());
            let mut iterable = scope.clone();
            Arc::make_mut(&mut iterable.bindings).type_parameters[1].iteration_item = root.raw();
            let mut items = substitution.clone();
            items.types[1] = Type::List(Box::new(Type::Int));
            assert!(ValidatedCallSubstitution::new(&store, &iterable, &items, &mut budget()).is_ok());
            invalid.types[1] = Type::Int;
            assert!(ValidatedCallSubstitution::new(&store, &iterable, &invalid, &mut budget()).is_err());
            let mut exhausted = SchemeInstantiationBudget { remaining: 1, semantic_types: TypeMaterializationBudget::default() };
            assert!(ValidatedCallSubstitution::new(&store, &scope, &substitution, &mut exhausted).is_err());
            let mut exhausted = SchemeInstantiationBudget { remaining: 2, semantic_types: TypeMaterializationBudget::default() };
            let validated = ValidatedCallSubstitution::new(&store, &scope, &substitution, &mut exhausted).unwrap();
            assert!(validated.instantiate(&scope, root, &mut exhausted, 0).is_err());
        });
    }

    #[test]
    fn symbolic_null_comparison_does_not_admit_other_unequal_domains() {
        let parameter = SchemeType::Parameter(SchemeTypeParameterId(0));
        let other = SchemeType::Parameter(SchemeTypeParameterId(1));
        let null = SchemeType::Ground(Type::Null);
        let integer = SchemeType::Ground(Type::Int);
        let text = SchemeType::Ground(Type::Str);
        let mut budget = SchemeInstantiationBudget { remaining: 4096, semantic_types: TypeMaterializationBudget::default() };
        assert!(body_equality_matches(&parameter, &null, &mut budget).unwrap());
        assert!(body_equality_matches(&null, &parameter, &mut budget).unwrap());
        for (left, right) in [(&parameter, &integer), (&integer, &parameter), (&parameter, &other), (&integer, &text), (&integer, &null)] {
            assert!(!body_equality_matches(left, right, &mut budget).unwrap(), "{left:?} {right:?}");
        }
    }

    #[test]
    fn checked_storage_source_validation_charges_hidden_record_fields() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let name = Name::intern("state");
            let state = Type::Tag(Name::intern("State"));
            let checked = Type::Record(Composite::new(BTreeMap::from([(name, state.clone())])));
            let mut fields = BTreeMap::from([(name, state)]);
            for index in 0..64 { fields.insert(Name::intern(format!("hidden{index}")), Type::Int); }
            let actual = Type::Record(Composite::new(fields));
            let mut sufficient = SchemeInstantiationBudget { remaining: 4096, semantic_types: TypeMaterializationBudget::default() };
            assert!(runtime_complete_storage_check_from_source(&actual, &checked, &mut sufficient).unwrap());
            let mut insufficient = SchemeInstantiationBudget { remaining: 8, semantic_types: TypeMaterializationBudget::default() };
            assert!(runtime_complete_storage_check_from_source(&actual, &checked, &mut insufficient).unwrap_err().message.contains("exceeds its work bound"));
        });
    }

    #[test]
    fn checked_storage_tag_completeness_requires_exact_closed_source_paths() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let state = Type::Tag(Name::intern("State"));
            let other = Type::Tag(Name::intern("Other"));
            let row = |state, driver| Type::List(Box::new(Type::Record(Composite::new(BTreeMap::from([
                (Name::intern("state"), state), (Name::intern("driver"), driver),
            ])))));
            let checked = row(state.clone(), Type::Optional(Box::new(Type::Str)));
            let actual = row(state.clone(), Type::Null);
            let mut budget = SchemeInstantiationBudget { remaining: 4096, semantic_types: TypeMaterializationBudget::default() };
            assert!(!runtime_complete_storage_check_type(&checked, &mut budget).unwrap());
            assert!(runtime_complete_storage_check_from_source(&actual, &checked, &mut budget).unwrap());
            assert!(!runtime_complete_storage_check_from_source(&row(other, Type::Null), &checked, &mut budget).unwrap());
            assert!(!runtime_complete_storage_check_from_source(&Type::Record(Composite::new(BTreeMap::new())), &checked, &mut budget).unwrap());
            assert!(!runtime_complete_storage_check_from_source(&row(Type::Any, Type::Null), &checked, &mut budget).unwrap());
            assert!(runtime_complete_storage_check_from_source(&row(Type::Unknown, Type::Null), &checked, &mut budget).is_err());
            let recovery = Name::intern("recovery");
            let dynamic = Name::intern("dynamic");
            let mixed = Type::Record(Composite::new(BTreeMap::from([(recovery, Type::Unknown), (dynamic, Type::Any)])));
            let expected_error = "scheme type contains an inference, recovery, or builtin parameter type";
            assert_eq!(ensure_closed_type(&mixed).unwrap_err().message, expected_error);
            assert_eq!(ensure_substitution_type(&mixed).unwrap_err().message, expected_error);
            assert!(!runtime_complete_storage_check_from_source(&state, &Type::Optional(Box::new(state.clone())), &mut budget).unwrap());
            let union = Type::Union(vec![state, Type::Str]);
            assert!(!runtime_complete_storage_check_from_source(&union, &union, &mut budget).unwrap());
            let mut exhausted = SchemeInstantiationBudget { remaining: 1, semantic_types: TypeMaterializationBudget::default() };
            assert!(runtime_complete_storage_check_from_source(&actual, &checked, &mut exhausted).unwrap_err().message.contains("exceeds its work bound"));
        });
    }

    #[test]
    fn checked_value_dynamic_items_are_complete_only_below_a_dynamic_source() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let list = Type::List(Box::new(Type::Any));
            let map = Type::Map(Box::new(Type::Str), Box::new(Type::Any));
            let nested = Type::List(Box::new(Type::Optional(Box::new(Type::Any))));
            let record = Type::Record(Composite::new(BTreeMap::from([(Name::intern("value"), Type::Any)])));
            let typed = Type::Union(vec![Type::List(Box::new(Type::Str)), Type::Int]);
            let mut budget = SchemeInstantiationBudget { remaining: 4096, semantic_types: TypeMaterializationBudget::default() };
            for checked in [&list, &map, &nested] {
                assert!(!runtime_complete_value_check_type(checked, &mut budget, 0).unwrap(), "{checked:?}");
                assert!(runtime_complete_check_type(checked, &mut budget, 0, false, Some(&Type::Any)).unwrap(), "{checked:?}");
                assert!(!runtime_complete_check_type(checked, &mut budget, 0, false, Some(&typed)).unwrap(), "{checked:?}");
            }
            assert!(!runtime_complete_check_type(&record, &mut budget, 0, false, Some(&Type::Any)).unwrap());
        });
    }

    fn symbolic_substitution_test_scope() -> SchemeScope {
        SchemeScope {
            applications: IrRange::default(),
        operations: IrRange::default(),
            methods: IrRange::default(),
            wrappers: IrRange::default(),
        guard_calls: IrRange::default(),
            bindings: std::sync::Arc::new(SchemeBinders {type_parameters: vec![FullSchemeTypeParameter { id: 10, binder: 0, map_key: false, conversions: 0, iteration_item: IR_NONE, iteration_error: IR_NONE, iteration_source_kind: crate::sema::schemes::IterationSourceKind::Direct, iteration_policy: crate::runtime::eval::indexed::full::schemes::FullIterationPolicy::IterableInfallible as u8 }],
            row_parameters: vec![FullSchemeRowParameter {
                id: 20,
                binder: 0,
                lacks: IrRange::default(),
            }],
            type_binders: BTreeMap::from([(10, 0)]),
            row_binders: BTreeMap::from([(20, 0)]),
            row_lacks: vec![BTreeSet::new()],
            effects: effects::EffectScope::default(),
            }), guards: Default::default(), active_guard: None,
        }
    }

    #[test]
    fn symbolic_substitution_charges_cloned_type_and_row_evidence() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let scope = symbolic_substitution_test_scope();
            let type_argument = SchemeType::List(Box::new(SchemeType::Ground(Type::Str)));
            let substitution = SymbolicCallSubstitution {
                effects: Vec::new(),
                types: vec![type_argument],
                rows: vec![SchemeRowSubstitution {
                    fields: BTreeMap::from([(
                        Name::intern("field"),
                        SchemeType::List(Box::new(SchemeType::Ground(Type::Str))),
                    )]),
                    tail: SchemeRowTail::Closed,
                }],
            };
            let ground_error = substitute_scheme_type(
                &SchemeType::Ground(Type::List(Box::new(Type::Str))),
                &scope,
                &substitution,
                &mut SchemeInstantiationBudget {
                    remaining: 1,
                    semantic_types: TypeMaterializationBudget::default(),
                },
                0,
            )
            .unwrap_err();
            assert!(ground_error.message.contains("exceeds its work bound"));

            let type_error = substitute_scheme_type(
                &SchemeType::Parameter(SchemeTypeParameterId(10)),
                &scope,
                &substitution,
                &mut SchemeInstantiationBudget {
                    remaining: 3,
                    semantic_types: TypeMaterializationBudget::default(),
                },
                0,
            )
            .unwrap_err();
            assert!(type_error.message.contains("exceeds its work bound"));

            let row_error = substitute_scheme_type(
                &SchemeType::Record {
                    fields: BTreeMap::new(),
                    tail: SchemeRowTail::Parameter(SchemeRowParameterId(20)),
                },
                &scope,
                &substitution,
                &mut SchemeInstantiationBudget {
                    remaining: 4,
                    semantic_types: TypeMaterializationBudget::default(),
                },
                0,
            )
            .unwrap_err();
            assert!(row_error.message.contains("exceeds its work bound"));
        });
    }

    #[test]
    fn substitutions_share_one_type_materialization_budget() {
        let mut store = FullStore::default();
        let mut semantic = SemanticPoolBuilder::default();
        let mut ty = Type::Int;
        for _ in 0..15 {
            ty = Type::Result(Box::new(ty.clone()), Box::new(ty));
        }
        let type_id = semantic.intern_type(&mut store.semantic, &ty).unwrap();
        assert!(store.semantic.to_type(type_id).is_ok());
        let scheme_type_id = SchemeTypeId::from_raw(0).unwrap();
        store.scheme_types.push(FullSchemeTypeNode {
            first: type_id.raw(),
            second: 0,
            children: IrRange::default(),
            tag: FullSchemeTypeTag::Ground,
            reserved: [0; 3],
        });

        let scope = SchemeScope {
            applications: IrRange::default(),
        operations: IrRange::default(),
            methods: IrRange::default(),
            wrappers: IrRange::default(),
        guard_calls: IrRange::default(),
            bindings: std::sync::Arc::new(SchemeBinders {type_parameters: vec![
                FullSchemeTypeParameter { id: 10, binder: 0, map_key: false, conversions: 0, iteration_item: IR_NONE, iteration_error: IR_NONE, iteration_source_kind: crate::sema::schemes::IterationSourceKind::Direct, iteration_policy: crate::runtime::eval::indexed::full::schemes::FullIterationPolicy::IterableInfallible as u8 },
                FullSchemeTypeParameter { id: 11, binder: 1, map_key: false, conversions: 0, iteration_item: IR_NONE, iteration_error: IR_NONE, iteration_source_kind: crate::sema::schemes::IterationSourceKind::Direct, iteration_policy: crate::runtime::eval::indexed::full::schemes::FullIterationPolicy::IterableInfallible as u8 },
            ],
            row_parameters: Vec::new(),
            type_binders: BTreeMap::from([(10, 0), (11, 1)]),
            row_binders: BTreeMap::new(),
            row_lacks: Vec::new(),
            effects: effects::EffectScope::default(),
        }), guards: Default::default(), active_guard: None,
};
        let type_rows = [
            FullTypeArgument {
                binder: 10,
                ty: scheme_type_id,
            },
            FullTypeArgument {
                binder: 11,
                ty: scheme_type_id,
            },
        ];
        let error = build_substitution(&store, &scope, &type_rows, &[], &[], &mut [])
            .expect_err("aggregate type materialization should exceed the shared budget");

        assert!(error.message.contains("semantic type materialization exceeds its work limit"));
    }
}

#[cfg(test)]
mod import_contract_tests;
