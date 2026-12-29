use crate::sema::types::Composite;
use super::{CheckedFunctionDeclaration, Checker, CheckOutput};
use crate::sema::constants::{SchemaComponent, SchemaExpectation};
use crate::sema::types::Type;
use crate::sema::wire_enums::PreparedWireEnums;
use crate::sema::schemes::{CallableMonotype, SchemeRowParameterId,
    SchemeRowTail, SchemeType, SchemeTypeParameterId, SchemeEffectParameterId, TypeScheme};
use crate::symbol::{Name, SymbolOwner};
use crate::syntax::arena::{ArenaProgram, ArenaTypeDefBody, TypeDefId};
use std::collections::{BTreeMap, BTreeSet};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

mod render;
pub(super) use render::{generic_scheme_parameters, render_revealed_type};

/// An immutable view of the checker's selected callable contract. Cloning the
/// view preserves its symbol spellings after its source arena is dropped.
///
/// The view shares the checker-selected signature, symbols and published
/// callable relationships; per-call instantiation does not replace it. A
/// failed or unresolved declaration has no view. Get one from
/// `CheckOutput::callable_declaration_contract`, `callable_contract_at` or
/// `callable_value_contract_at`.
#[derive(Clone, Debug)]
pub struct CheckedCallableContract {
    scheme: Arc<TypeScheme>,
    symbol_owner: SymbolOwner,
    schema_identities: Arc<BTreeMap<TypeDefId, SchemaIdentity>>,
    scheme_callables: Option<Arc<super::super::scheme_callable::SchemeCallableTable>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContractComparisonError {
    NonConcreteOriginal,
    UnsupportedContract,
    CannotEstablishConstraints,
    UnresolvedInstance,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemaIdentity {
    pub(crate) module: Option<Arc<str>>,
    pub(crate) name: crate::symbol::Name,
    pub(crate) semantics: SchemaSemantics,
}

impl SchemaIdentity {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.module.as_ref().map_or(0, |module| module.len())
            + self.semantics.retained_heap_bytes()
    }

    /// What a module contract compares: the checked type and the field
    /// defaults of a schema that has no identity of its own, or `None` for a
    /// schema known only by its declaration.
    fn content(&self) -> Option<(&Type, &str)> {
        match &self.semantics {
            SchemaSemantics::Structural(ty) => Some((ty, "")),
            SchemaSemantics::Content(content) => Some((&content.ty, &content.defaults)),
            SchemaSemantics::Retained => None,
        }
    }

    /// An alias without bounds adds no obligation to the schema it names.
    fn transparent(&self) -> bool {
        match &self.semantics {
            SchemaSemantics::Structural(_) => true,
            SchemaSemantics::Content(content) => content.alias,
            SchemaSemantics::Retained => false,
        }
    }

    fn same_content(&self, other: &Self) -> bool {
        match (self.content(), other.content()) {
            (Some(left), Some(right)) => left == right,
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SchemaSemantics {
    Structural(Arc<Type>),
    /// A schema with defaults or validation and no identity of its own: a
    /// module contract compares its content, whatever its name.
    Content(Arc<SchemaContent>),
    /// A nominal or generic schema, or one whose defaults are not all
    /// constants: a module contract compares its declaration.
    Retained,
}

impl SchemaSemantics {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        match self {
            Self::Structural(ty) => ty.retained_bytes(),
            Self::Content(content) => content.ty.retained_bytes() + content.defaults.len(),
            Self::Retained => 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemaContent {
    pub(crate) ty: Type,
    /// Each field default in a canonical text, in field-name order.
    pub(crate) defaults: Arc<str>,
    pub(crate) alias: bool,
}

#[derive(Clone, Copy)]
enum InstanceComparison {
    Exact,
    Generalized,
    ModuleCallback,
}

pub(crate) struct CallableInstanceEvidence {
    constraints: crate::sema::constraints::TypeConstraints,
    instance: crate::sema::constraints::InstantiatedScheme,
    scheme: Arc<TypeScheme>,
    origin: crate::source::Span,
}

struct StaticContractInstance {
    target: super::CheckedFunctionTarget,
    instantiation: crate::sema::schemes::CallInstantiation,
    params: Vec<Type>,
    /// The contract or the export names a schema that the value must keep.
    keeps_schemas: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SchemeBinderCorrespondence {
    types: BTreeMap<SchemeTypeParameterId, SchemeTypeParameterId>,
    rows: BTreeMap<SchemeRowParameterId, SchemeRowParameterId>,
    effects: BTreeMap<SchemeEffectParameterId, SchemeEffectParameterId>,
    guards: Vec<SchemeGuardCorrespondence>,
    calls: Vec<SchemeCallCorrespondence>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemeGuardCorrespondence {
    pub(crate) canonical: crate::sema::guarded_requirements::GuardScopeId,
    pub(crate) actual: crate::sema::guarded_requirements::GuardScopeId,
    pub(crate) bindings: Box<SchemeBinderCorrespondence>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SchemeCallCorrespondence {
    pub(crate) canonical: crate::sema::guarded_requirements::GuardCallTarget,
    pub(crate) actual: crate::sema::guarded_requirements::GuardCallTarget,
    pub(crate) bindings: Arc<SchemeBinderCorrespondence>,
}

impl SchemeBinderCorrespondence {
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.retained_with(&mut BTreeSet::new())
    }
    fn retained_with(&self, seen: &mut BTreeSet<usize>) -> usize {
        self.types.len() * std::mem::size_of::<(SchemeTypeParameterId, SchemeTypeParameterId)>()
            + self.rows.len() * std::mem::size_of::<(SchemeRowParameterId, SchemeRowParameterId)>()
            + self.effects.len() * std::mem::size_of::<(SchemeEffectParameterId, SchemeEffectParameterId)>()
            + self.guards.capacity() * std::mem::size_of::<SchemeGuardCorrespondence>()
            + self.guards.iter().map(|guard| std::mem::size_of::<Self>() + guard.bindings.retained_with(seen)).sum::<usize>()
            + self.calls.capacity() * std::mem::size_of::<SchemeCallCorrespondence>()
            + self.calls.iter().filter_map(|call| if seen.insert(Arc::as_ptr(&call.bindings) as usize) {
                Some(std::mem::size_of::<Self>() + 2 * std::mem::size_of::<usize>() + call.bindings.retained_with(seen))
            } else { None }).sum::<usize>()
    }
    pub(crate) fn types(&self) -> &BTreeMap<SchemeTypeParameterId, SchemeTypeParameterId> { &self.types }
    pub(crate) fn rows(&self) -> &BTreeMap<SchemeRowParameterId, SchemeRowParameterId> { &self.rows }
    pub(crate) fn effects(&self) -> &BTreeMap<SchemeEffectParameterId, SchemeEffectParameterId> { &self.effects }
    pub(crate) fn guards(&self) -> &[SchemeGuardCorrespondence] { &self.guards }
    pub(crate) fn calls(&self) -> &[SchemeCallCorrespondence] { &self.calls }
}

impl CallableInstanceEvidence {
    pub(crate) fn specialize_effects(&self, effects: &crate::sema::effects::CheckedEffects, owner: &Arc<TypeScheme>) -> Option<crate::sema::effects::CheckedEffects> {
        if !Arc::ptr_eq(owner, &self.scheme) { return None; }
        let instantiated = self.constraints.instantiate_effect_contract(effects, &self.instance).ok()?;
        let resolved = self.constraints.resolve_effect(instantiated.contract()).ok()?;
        Some(crate::sema::effects::CheckedEffects::from_clause(resolved.concrete().ok()?))
    }

    pub(crate) fn specialize(&self, ty: &SchemeType, owner: &Arc<TypeScheme>) -> Option<crate::sema::types::Type> {
        if !Arc::ptr_eq(owner, &self.scheme) { return None; }
        self.constraints.resolve_instance_operand(ty, &self.instance, self.origin).ok()
    }
}

impl Checker {
    pub(super) fn scheme_value_contract(&self, program: &ArenaProgram, signature: &super::FunctionSig) -> CheckedCallableContract {
        CheckedCallableContract {
            scheme: Arc::clone(signature.scheme()),
            symbol_owner: program.symbol_owner().clone(),
            schema_identities: self.callable_schema_identities(program, signature.scheme()),
            scheme_callables: None,
        }
    }

    pub(super) fn callable_schema_identities(&self, program: &ArenaProgram, scheme: &TypeScheme) -> Arc<BTreeMap<TypeDefId, SchemaIdentity>> {
        schema_identities(program, &self.record_constructors, &self.wire_enums, scheme_schema_definitions(scheme))
    }

    /// Records each statically imported module that `actual` places where
    /// `expected` names a module contract, for
    /// [`Self::check_static_module_contracts`].
    pub(super) fn defer_static_module_contracts(&mut self, expected: &Type, actual: &Type, span: crate::source::Span) {
        if !expected.summary().module_contract { return; }
        let mut pairs = Vec::new();
        static_module_contract_pairs(expected, actual, &mut pairs);
        self.pending_static_module_contracts.extend(pairs.into_iter().map(|(definition, met)| (definition, met, span)));
    }

    /// Hold both inputs to any contract taken by this join. If it instead
    /// keeps a static type, retain the origins for a later contract check.
    pub(super) fn keep_joined_static_module_contracts(&mut self, mut merged: Type, previous: &Type, actual: &Type, span: crate::source::Span) -> Type {
        if self.module_contracts_declared {
            self.defer_static_module_contracts(&merged, previous, span);
            self.defer_static_module_contracts(&merged, actual, span);
        }
        if merged.summary().static_module {
            for input in [previous, actual] {
                if let Some(joined) = joined_static_module_origins(&merged, input) {
                    merged = joined;
                }
            }
        }
        merged
    }

    /// The pairs of an expectation met under inference, read once the
    /// constraints so far resolve each side: a generalized function's
    /// parameter that the expected type fixed to a module contract meets its
    /// argument here.
    pub(super) fn defer_inferred_static_module_contracts(&mut self, expected: &Type, actual: &Type, span: crate::source::Span) {
        if !self.module_contracts_declared { return; }
        let (Ok(expected), Ok(actual)) = (self.type_constraints.resolve(expected), self.type_constraints.resolve(actual)) else { return };
        self.defer_static_module_contracts(&expected, &actual, span);
    }

    /// A statically imported module, or a value another module contract
    /// types, meets a module contract where `.require` of the same module
    /// would: each callable entry is held to the contract's schema
    /// declarations by the comparison `.require` makes.
    pub(super) fn check_static_module_contracts(&mut self, program: &ArenaProgram) {
        let mut pending = std::mem::take(&mut self.pending_static_module_contracts);
        pending.sort();
        pending.dedup();
        let innermost = pending.iter().filter(|(definition, met, span)| !pending.iter().any(|(other_definition, other_met, other)|
            other != span && other_definition == definition && other_met == met && other.source_id == span.source_id
                && span.start() <= other.start() && other.end() <= span.end())).copied().collect::<Vec<_>>();
        let refusals = innermost.into_iter().filter_map(|(definition, met, span)| {
            let (reasons, covered_pairs) = self.static_module_contract_reasons(program, definition, met)?;
            (!reasons.is_empty()).then_some((definition, met, span, reasons, covered_pairs))
        }).collect::<Vec<_>>();
        for (definition, met, span, reasons, _) in &refusals {
            // Only drop a nested report when the same span's refused outer
            // pair actually contains it and explains all its reasons.
            if refusals.iter().any(|(_, _, outer_span, outer_reasons, covered_pairs)| {
                outer_span == span && covered_pairs.iter().any(|(outer_definition, outer_met, prefix)| {
                    outer_definition == definition && outer_met == met
                        && reasons.iter().all(|(path, detail)| outer_reasons.iter().any(|(outer_path, outer_detail)|
                            outer_path.strip_prefix(prefix.as_slice()) == Some(path.as_slice()) && outer_detail == detail))
                })
            }) { continue; }
            let (definition, met, span) = (*definition, *met, *span);
            let contract = program.arena.type_def(definition).name;
            let found = match met {
                ContractMet::Static(key) => format!("module `{}`", self.static_module_name(key)),
                ContractMet::Contract(other) => program.arena.type_def(other).name.to_string(),
            };
            let mut diagnostic = crate::diagnostic::Diagnostic::error("type mismatch")
                .with_code(crate::diagnostic::DiagnosticCode::CheckTypeMismatch)
                .with_label(crate::diagnostic::Label::primary(span, format!("expected {contract}, found {found}")));
            for (path, reason) in reasons {
                let name = path.iter().filter_map(|part| match part {
                    SchemaComponent::Field(name) => Some(name.to_string()),
                    _ => None,
                }).collect::<Vec<_>>().join(".");
                diagnostic = diagnostic.with_note(format!("mismatched export `{name}`: {reason}"));
            }
            self.diagnostics.push(diagnostic);
        }
    }

    /// The name the program gives a statically imported module, or the
    /// module file's stem where the program imports it only through another
    /// module.
    pub(super) fn static_module_name(&self, key: crate::symbol::Name) -> String {
        if let Some(name) = self.static_module_names.get(&key) { return name.to_string(); }
        let key = key.as_str();
        let path = std::path::Path::new(key.as_str());
        path.file_stem().and_then(|stem| stem.to_str()).unwrap_or(key.as_str()).to_string()
    }

    /// The callable requirement at each path below the value export `name`
    /// that the schemas of its annotation name, or without an annotation
    /// the schemas its checked value carries.
    pub(super) fn value_export_contracts(&self, program: &ArenaProgram, namespace: crate::symbol::Name, name: crate::symbol::Name,
        annotation: Option<crate::syntax::arena::TypeExprId>, checked: Option<SchemaExpectation>, ty: &Type)
        -> Vec<(Vec<SchemaComponent>, CheckedCallableContract)>
    {
        let context = match annotation {
            Some(annotation) => self.record_constructors.annotation_expectation(&program.arena, annotation, Some(namespace)).ok(),
            None => checked,
        };
        let Some(context) = context else { return Vec::new() };
        let mut definitions = BTreeSet::new();
        let mut contexts = vec![&context];
        while let Some(context) = contexts.pop() {
            definitions.extend(context.instances.iter().map(|instance| instance.definition));
            contexts.extend(context.children.values());
        }
        let identities = schema_identities(program, &self.record_constructors, &self.wire_enums, definitions);
        module_requirement_contracts(ty, &context, &identities, program.symbol_owner()).into_iter().map(|(mut path, contract)| {
            path.insert(0, SchemaComponent::Field(name));
            (path, contract)
        }).collect()
    }

    /// A module contract's type and the callable requirement at each path
    /// below it that names a schema.
    fn module_contract_requirements(&self, program: &ArenaProgram, definition: TypeDefId)
        -> Option<(Type, SchemaExpectation, Arc<BTreeMap<TypeDefId, SchemaIdentity>>, BTreeMap<Vec<SchemaComponent>, CheckedCallableContract>)>
    {
        if definition.index() >= program.arena.type_defs.len()
            || !matches!(program.arena.type_def(definition).body, ArenaTypeDefBody::ModuleContract { .. }) { return None }
        let contract = self.record_constructors.resolve_definition_checked(&program.arena, definition).ok()?;
        let context = self.record_constructors.instance_expectation(&program.arena, definition, &[]).ok()?;
        let mut definitions = BTreeSet::new();
        let mut contexts = vec![&context];
        while let Some(context) = contexts.pop() {
            definitions.extend(context.instances.iter().map(|instance| instance.definition));
            contexts.extend(context.children.values());
        }
        let identities = schema_identities(program, &self.record_constructors, &self.wire_enums, definitions);
        let requirements = module_requirement_contracts(&contract, &context, &identities, program.symbol_owner());
        Some((contract, context, identities, requirements))
    }

    /// Materialize an exact pure export of a known static import. Leave
    /// widened signatures and retained schema boundaries on their normal
    /// module path; selecting a direct target must not bypass either.
    pub(super) fn exact_static_contract_call(
        &self, program: &ArenaProgram, definition: TypeDefId, key: Name, name: Name,
        expected: &crate::sema::types::TypedCallable,
    ) -> Option<(super::CheckedFunctionTarget, crate::sema::schemes::CallInstantiation)> {
        let instance = self.static_contract_instance(program, definition, key, name, expected, InstanceComparison::Exact)?;
        (!instance.keeps_schemas).then_some((instance.target, instance.instantiation))
    }

    /// The instance of a static import's pure export that a contract names.
    fn static_contract_instance(
        &self, program: &ArenaProgram, definition: TypeDefId, key: Name, name: Name,
        expected: &crate::sema::types::TypedCallable, comparison: InstanceComparison,
    ) -> Option<StaticContractInstance> {
        let module = self.user_modules.get(key.as_str().as_str())?;
        let Some((Type::Module(exports), _)) = module.module_type.get() else { return None; };
        if !exports.exact || !matches!(exports.get(&name), Some(crate::sema::types::ModuleExportType::GenericCallable {
            kind: crate::sema::types::CallableKind::Pure, optional: false,
        })) { return None; }
        let signature = module.pures.get(&name)?;
        if !signature.scheme().callable().is_quantified() { return None; }
        let (_, context, identities, mut requirements) = self.module_contract_requirements(program, definition)?;
        let path = [SchemaComponent::Field(name)];
        let requirement = requirements.remove(path.as_slice()).or_else(|| {
            let field = context.children.get(&path[0]).cloned().unwrap_or_default();
            CheckedCallableContract::module_requirement(expected, &field, identities, program.symbol_owner().clone())
        })?;
        let declaration = self.scheme_value_contract(program, signature);
        let instance = requirement.instance_evidence_with(&declaration, comparison).ok()??;
        // Instance comparison allows a narrower Result error, but a direct
        // call must keep the same checked result as the module contract.
        let result = instance.constraints.resolve(&instance.instance.return_type).ok()?;
        if &result != expected.sig.return_ty.as_ref() { return None; }
        Some(StaticContractInstance {
            target: signature.definition_target()?,
            instantiation: instance.constraints.resolve_call_instantiation(instance.scheme.callable(), &instance.instance).ok()?,
            params: instance.instance.params.iter().map(|ty| instance.constraints.resolve(ty)).collect::<Result<_, _>>().ok()?,
            keeps_schemas: requirement.keeps_schemas_of(Some(&declaration)),
        })
    }

    /// Prepare the import named at `span` where its declared receiver requires
    /// a module contract, directly or as the payload of an optional. The
    /// result is the import's type with the instances the contract names.
    pub(super) fn materialize_static_contract_value(
        &mut self, program: &ArenaProgram, span: crate::source::Span, expected: &Type, actual: &Type,
    ) -> Option<Type> {
        use crate::sema::types::ModuleOrigin;
        let Type::Module(module) = actual else { return None };
        let ModuleOrigin::Static(key) = module.origin else { return None };
        let expected = match expected.unvalidated() {
            Type::Optional(payload) => payload.unvalidated(),
            expected => expected,
        };
        let Type::Module(contract) = expected else { return None };
        self.materialize_static_contract_binding(program, span, contract, module, key)
    }

    /// Prepare the generalized fields of a static module that flows to a module
    /// contract. Preserve its other exports and specialize only fully checked
    /// pure instances, each with the parameter types it declares itself.
    fn materialize_static_contract_binding(
        &mut self, program: &ArenaProgram, span: crate::source::Span,
        expected: &crate::sema::types::ModuleType, actual: &crate::sema::types::ModuleType, key: Name,
    ) -> Option<Type> {
        use crate::sema::types::{CallableKind, Composite, ModuleExportType, ModuleOrigin, TypedCallable};
        use crate::sema::value_materialization::{InstantiationEvidence, Materialization, ValueMaterialization};
        let ModuleOrigin::Contract(definition) = expected.origin else { return None; };
        if actual.origin != ModuleOrigin::Static(key) || !actual.exact || !expected.unmet_by(actual).is_empty() {
            return None;
        }
        let mut candidates = Vec::new();
        for (&name, entry) in expected.iter() {
            let Some(ModuleExportType::GenericCallable { kind, optional: false }) = actual.get(&name) else { continue; };
            let ModuleExportType::Callable { kind: CallableKind::Pure, sig, optional: false } = entry else { return None; };
            if *kind != CallableKind::Pure || sig.params.iter().any(|param| param.defaulted || param.rest) {
                return None;
            }
            let callable = TypedCallable { kind: CallableKind::Pure, sig: sig.clone() };
            let StaticContractInstance { target, instantiation, params, .. } = self.static_contract_instance(program, definition, key, name, &callable, InstanceComparison::ModuleCallback)?;
            let signature = self.user_modules.get(key.as_str().as_str())?.pures.get(&name)?;
            if signature.scheme().params().iter().any(|param| param.defaulted || param.rest) { return None; }
            let declaration = self.scheme_value_contract(program, signature);
            let mut sig = sig.clone();
            for (parameter, ty) in sig.params.iter_mut().zip(params) { parameter.ty = ty; }
            candidates.push((name, target, instantiation, declaration, sig));
        }
        if candidates.is_empty() { return None; }
        let mut destination = actual.clone();
        let mut fields = BTreeMap::new();
        for (name, target, instance, declaration, sig) in candidates {
            let relationship = {
                let table = self.scheme_callables.lock().expect("checked scheme callable table is poisoned");
                crate::sema::scheme_callable::SchemeCallableRelationship::new(vec![(target, declaration)], &table).ok()?
            };
            let relationship = self.intern_scheme_callable_relationship(relationship).ok()?;
            let kind = CallableKind::Pure;
            let callable = TypedCallable { kind, sig: sig.clone() };
            fields.insert(name, ValueMaterialization {
                source: SchemeType::Ground(Type::SchemeCallable(relationship)),
                destination: SchemeType::Ground(Type::Callable(Composite::new(callable))),
                shape: Materialization::Callable { relationship, instance: Box::new(instance) },
            });
            destination.exports.insert(name, ModuleExportType::Callable { kind, sig, optional: false });
        }
        let destination = Type::Module(Composite::new(destination));
        let plan = ValueMaterialization {
            source: SchemeType::Ground(Type::Module(Composite::new(actual.clone()))),
            destination: SchemeType::Ground(destination.clone()),
            shape: Materialization::Module(fields),
        };
        let site = crate::sema::schemes::InstantiationSite::value(span);
        self.call_instantiations.insert(site, InstantiationEvidence::Value(Box::new(plan)));
        Some(destination)
    }

    fn static_module_contract_reasons(&self, program: &ArenaProgram, definition: TypeDefId, met: ContractMet) -> Option<(Vec<(Vec<SchemaComponent>, String)>, Vec<(TypeDefId, ContractMet, Vec<SchemaComponent>)>)> {
        let Some((contract, context, identities, mut requirements)) = self.module_contract_requirements(program, definition) else { return None };
        let (actual, declarations) = match met {
            ContractMet::Static(key) => {
                let Some(module) = self.user_modules.get(key.as_str().as_str()) else { return None };
                let Some((actual, _)) = module.module_type.get() else { return None };
                let mut declarations = module.value_contracts.clone();
                for (name, signature) in module.pures.iter().chain(&module.procs).chain(&module.streams) {
                    declarations.insert(vec![SchemaComponent::Field(*name)], vec![self.scheme_value_contract(program, signature)]);
                }
                if let (Type::Module(contract), Type::Module(module)) = (&contract, actual) {
                    for (name, entry) in contract.iter() {
                        let (crate::sema::types::ModuleExportType::Callable { kind, sig, .. }, Some(crate::sema::types::ModuleExportType::GenericCallable { .. }))
                            = (entry, module.get(name)) else { continue };
                        let path = vec![SchemaComponent::Field(*name)];
                        if requirements.contains_key(&path) { continue; }
                        let callable = crate::sema::types::TypedCallable { kind: *kind, sig: sig.clone() };
                        let context = context.children.get(&SchemaComponent::Field(*name)).cloned().unwrap_or_default();
                        if let Some(requirement) = CheckedCallableContract::module_requirement(&callable, &context, Arc::clone(&identities), program.symbol_owner().clone()) {
                            requirements.insert(path, requirement);
                        }
                    }
                }
                (actual.clone(), declarations)
            }
            ContractMet::Contract(other) => {
                let Some((actual, _, _, declarations)) = self.module_contract_requirements(program, other) else { return None };
                (actual, declarations.into_iter().map(|(path, contract)| (path, vec![contract])).collect())
            }
        };
        let mut reasons = Vec::new();
        for (path, requirement) in requirements {
            let Some(actual_path) = met_path(&contract, &actual, &path) else { continue };
            let written;
            let candidates = match (declarations.get(&actual_path), met) {
                (Some(declarations), _) => declarations.as_slice(),
                (None, ContractMet::Static(_)) => continue,
                (None, ContractMet::Contract(_)) => {
                    let Some(callable) = callable_at(&actual, &actual_path) else { continue };
                    written = CheckedCallableContract::module_requirement(&callable, &SchemaExpectation::default(),
                        Arc::clone(&identities), program.symbol_owner().clone());
                    written.as_slice()
                }
            };
            // A value may be selected from multiple checked declarations.
            // Every one must meet the requirement, just as every item of a
            // loaded list must meet it.
            for declaration in candidates.iter().map(Some).chain(candidates.is_empty().then_some(None)) {
                let generalized = declaration.is_some_and(CheckedCallableContract::is_generic);
                if (generalized || requirement.keeps_schemas_of(declaration))
                    && !declaration.is_some_and(|declaration| requirement.module_generalized_by(declaration).unwrap_or(false))
                {
                    if !matches!(path.first(), Some(SchemaComponent::Field(_))) { continue; }
                    let mut detail = "the export does not satisfy the contract's schema declarations".to_string();
                    if let Some(specific) = declaration.and_then(|declaration| self.module_contract_schema_difference(&requirement, declaration)) {
                        detail.push_str("; ");
                        detail.push_str(&specific);
                    }
                    reasons.push((path.clone(), detail));
                }
            }
        }
        reasons.dedup();
        let mut covered_pairs = Vec::new();
        if !reasons.is_empty() {
            nested_module_contract_paths(&contract, &actual, &mut Vec::new(), &mut covered_pairs);
        }
        Some((reasons, covered_pairs))
    }

    // These are notes on an already-refused binding, not a second admission
    // test. Only identify a schema when both sides give a concrete name.
    fn module_contract_schema_difference(&self, requirement: &CheckedCallableContract, declaration: &CheckedCallableContract) -> Option<String> {
        let mut equivalence = BoundEquivalence::new(&requirement.schema_identities, &declaration.schema_identities, None, None);
        equivalence.schema_content = true;
        let name = |schema: Option<&SchemaExpectation<SchemeType>>, identities: &BTreeMap<TypeDefId, SchemaIdentity>| {
            let identity = identities.get(&schema?.instances.first()?.definition)?;
            Some(match &identity.module {
                Some(module) => format!("{}.{}", self.static_module_name(crate::symbol::Name::intern(module)), identity.name),
                None => identity.name.to_string(),
            })
        };
        let mut difference = |expected, actual, expected_ty, actual_ty| {
            if equivalence.interface_schema(expected, actual, expected_ty, actual_ty) { return None; }
            let expected = name(expected, &requirement.schema_identities)?;
            let actual = name(actual, &declaration.schema_identities)?;
            (expected != actual).then_some((expected, actual))
        };
        for (expected, actual) in requirement.scheme.params().iter().zip(declaration.scheme.params()) {
            if expected.name == actual.name
                && let Some((expected_schema, actual_schema)) = difference(
                    expected.schema_expectation.as_ref(), actual.schema_expectation.as_ref(), &expected.ty, &actual.ty,
                ) {
                return Some(format!("parameter `{}` expects schema `{expected_schema}`, found `{actual_schema}`", expected.name));
            }
        }
        difference(requirement.scheme.return_schema(), declaration.scheme.return_schema(), requirement.scheme.return_type(), declaration.scheme.return_type())
            .map(|(expected, actual)| format!("return expects schema `{expected}`, found `{actual}`"))
    }

}

/// What a module contract meets: a statically imported module, by its
/// module key, or a value another module contract types.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum ContractMet {
    Static(crate::symbol::Name),
    Contract(TypeDefId),
}

/// Copy only the paths with new static origins; this does not change the
/// structural type the join chose or turn it into a declared contract.
fn joined_static_module_origins(selected: &Type, peer: &Type) -> Option<Type> {
    use crate::sema::types::{ModuleExportType, ModuleOrigin};
    match (selected, peer) {
        (Type::Module(selected), Type::Module(peer)) => {
            if Composite::ptr_eq(selected, peer) { return None; }
            let left = selected.origin.static_keys();
            let right = peer.origin.static_keys();
            let mut joined = None;
            if !left.is_empty() && right.iter().any(|key| !left.contains(key)) {
                let mut keys = left.iter().chain(right).copied().collect::<Vec<_>>();
                keys.sort_unstable();
                keys.dedup();
                joined = Some(selected.as_ref().clone().with_origin(ModuleOrigin::JoinedStatic(keys.into())));
            }
            for (name, entry) in selected.iter() {
                if let (ModuleExportType::Value { ty, optional }, Some(ModuleExportType::Value { ty: peer, .. })) = (entry, peer.get(name))
                    && let Some(ty) = joined_static_module_origins(ty, peer)
                {
                    joined.get_or_insert_with(|| selected.as_ref().clone()).exports.insert(*name, ModuleExportType::Value { ty, optional: *optional });
                }
            }
            joined.map(|module| Type::Module(Composite::new(module)))
        }
        (Type::Record(selected), Type::Record(peer)) => {
            if Composite::ptr_eq(selected, peer) { return None; }
            let mut fields = None;
            for (name, ty) in selected.iter() {
                if let Some(ty) = peer.get(name).and_then(|peer| joined_static_module_origins(ty, peer)) {
                    fields.get_or_insert_with(|| selected.as_ref().clone()).insert(*name, ty);
                }
            }
            fields.map(|fields| Type::Record(Composite::new(fields)))
        }
        (Type::List(selected), Type::List(peer)) =>
            joined_static_module_origins(selected, peer).map(|item| Type::List(Box::new(item))),
        (Type::Stream(selected), Type::Stream(peer)) =>
            joined_static_module_origins(selected, peer).map(|item| Type::Stream(Box::new(item))),
        (Type::Map(key, selected), Type::Map(_, peer)) =>
            joined_static_module_origins(selected, peer).map(|item| Type::Map(key.clone(), Box::new(item))),
        (Type::Optional(selected), peer) => {
            let peer = match peer { Type::Optional(peer) => peer.as_ref(), peer => peer };
            joined_static_module_origins(selected, peer).map(|item| Type::Optional(Box::new(item)))
        }
        (Type::Result(selected_ok, selected_err), Type::Result(peer_ok, peer_err)) => {
            let ok = joined_static_module_origins(selected_ok, peer_ok);
            let err = joined_static_module_origins(selected_err, peer_err);
            if ok.is_none() && err.is_none() { return None; }
            Some(Type::Result(ok.map_or_else(|| selected_ok.clone(), Box::new), err.map_or_else(|| selected_err.clone(), Box::new)))
        }
        _ => None,
    }
}

fn module_contract_targets(definition: TypeDefId, origin: &crate::sema::types::ModuleOrigin) -> impl Iterator<Item = ContractMet> + '_ {
    let contract = match origin {
        crate::sema::types::ModuleOrigin::Contract(other) if definition != *other => Some(ContractMet::Contract(*other)),
        _ => None,
    };
    origin.static_keys().iter().copied().map(ContractMet::Static).chain(contract)
}

/// Descendant pairs reached through module value exports, with the exact path
/// prefix an outer diagnostic must cover before it can replace the inner one.
fn nested_module_contract_paths(expected: &Type, actual: &Type, path: &mut Vec<SchemaComponent>, pairs: &mut Vec<(TypeDefId, ContractMet, Vec<SchemaComponent>)>) {
    use crate::sema::types::{ModuleExportType, ModuleOrigin};
    let (Type::Module(expected), Type::Module(actual)) = (expected, actual) else { return };
    if !path.is_empty() && let ModuleOrigin::Contract(definition) = &expected.origin {
        pairs.extend(module_contract_targets(*definition, &actual.origin).map(|met| (*definition, met, path.clone())));
    }
    for (name, entry) in expected.iter() {
        if let (ModuleExportType::Value { ty: expected, .. }, Some(ModuleExportType::Value { ty: actual, .. })) = (entry, actual.get(name)) {
            path.push(SchemaComponent::Field(*name));
            nested_module_contract_paths(expected, actual, path, pairs);
            path.pop();
        }
    }
}

/// The module contracts below `expected` paired with what `actual` puts in
/// their place: a statically imported module, or a value another contract
/// types. A contract meeting itself holds.
fn static_module_contract_pairs(expected: &Type, actual: &Type, pairs: &mut Vec<(TypeDefId, ContractMet)>) {
    use crate::sema::types::{ModuleExportType, ModuleOrigin};
    match (expected, actual) {
        (Type::Module(contract), Type::Module(module)) => {
            if let ModuleOrigin::Contract(definition) = &contract.origin {
                pairs.extend(module_contract_targets(*definition, &module.origin).map(|met| (*definition, met)));
            }
            for (name, entry) in contract.iter() {
                if let (ModuleExportType::Value { ty: expected, .. }, Some(ModuleExportType::Value { ty: actual, .. })) = (entry, module.get(name)) {
                    static_module_contract_pairs(expected, actual, pairs);
                }
            }
        }
        (Type::List(expected), Type::List(actual)) | (Type::Set(expected), Type::Set(actual))
        | (Type::Stream(expected), Type::Stream(actual)) | (Type::Optional(expected), Type::Optional(actual))
        | (Type::Map(_, expected), Type::Map(_, actual)) => static_module_contract_pairs(expected, actual, pairs),
        (Type::Result(expected_ok, expected_error), Type::Result(actual_ok, actual_error)) => {
            static_module_contract_pairs(expected_ok, actual_ok, pairs);
            static_module_contract_pairs(expected_error, actual_error, pairs);
        }
        (Type::Record(expected), Type::Record(actual)) => for (name, expected) in expected.iter() {
            if let Some(actual) = actual.get(name) { static_module_contract_pairs(expected, actual, pairs); }
        },
        (Type::Optional(expected), actual) => static_module_contract_pairs(expected, actual, pairs),
        (Type::Union(members), actual) => for member in members.iter().filter(|member| actual.matches_expected(member)) {
            static_module_contract_pairs(member, actual, pairs);
        },
        _ => {}
    }
}

/// The callable a module contract's type holds at `path`, as written.
fn callable_at(ty: &Type, path: &[SchemaComponent]) -> Option<crate::sema::types::TypedCallable> {
    use crate::sema::types::ModuleExportType;
    let mut current = ty.clone();
    for component in path {
        while let Type::Validated(validated) = &current { current = validated.base().clone(); }
        current = match (component, &current) {
            (SchemaComponent::Field(name), Type::Module(module)) => match module.get(name)? {
                ModuleExportType::Value { ty, .. } => ty.clone(),
                ModuleExportType::Callable { kind, sig, .. } =>
                    Type::Callable(Composite::new(crate::sema::types::TypedCallable { kind: *kind, sig: sig.clone() })),
                ModuleExportType::GenericCallable { .. } => return None,
            },
            (SchemaComponent::Field(name), Type::Record(fields)) => fields.get(name)?.clone(),
            (SchemaComponent::Item, Type::List(inner)) | (SchemaComponent::Optional, Type::Optional(inner))
            | (SchemaComponent::Value, Type::Map(_, inner)) | (SchemaComponent::Success, Type::Result(inner, _))
            | (SchemaComponent::Error, Type::Result(_, inner)) => (**inner).clone(),
            (SchemaComponent::UnionMember(index), Type::Union(members)) => members.get(*index as usize)?.clone(),
            _ => return None,
        };
    }
    match current {
        Type::Callable(callable) => Some((*callable).clone()),
        _ => None,
    }
}

/// The path in `actual` to the value a requirement path names in
/// `expected`: a union member is the actual member of the same ground type,
/// and a member or optional value the actual type holds directly drops its
/// component.
fn met_path(expected: &Type, actual: &Type, path: &[SchemaComponent]) -> Option<Vec<SchemaComponent>> {
    use crate::sema::types::ModuleExportType;
    let mut result = Vec::with_capacity(path.len());
    let (mut expected, mut actual) = (expected.clone(), actual.clone());
    for (index, component) in path.iter().enumerate() {
        let last = index + 1 == path.len();
        while let Type::Validated(validated) = &expected { expected = validated.base().clone(); }
        while let Type::Validated(validated) = &actual { actual = validated.base().clone(); }
        let (next_expected, next_actual) = match (component, &expected, &actual) {
            (SchemaComponent::Field(name), Type::Module(contract), Type::Module(module)) => {
                result.push(*component);
                if last { return Some(result); }
                let (Some(ModuleExportType::Value { ty: next_expected, .. }), Some(ModuleExportType::Value { ty: next_actual, .. }))
                    = (contract.get(name), module.get(name)) else { return None };
                (next_expected.clone(), next_actual.clone())
            }
            (SchemaComponent::Field(name), Type::Record(expected), Type::Record(actual)) => {
                result.push(*component);
                (expected.get(name)?.clone(), actual.get(name)?.clone())
            }
            (SchemaComponent::Item, Type::List(expected), Type::List(actual))
            | (SchemaComponent::Optional, Type::Optional(expected), Type::Optional(actual))
            | (SchemaComponent::Value, Type::Map(_, expected), Type::Map(_, actual))
            | (SchemaComponent::Success, Type::Result(expected, _), Type::Result(actual, _))
            | (SchemaComponent::Error, Type::Result(_, expected), Type::Result(_, actual)) => {
                result.push(*component);
                ((**expected).clone(), (**actual).clone())
            }
            (SchemaComponent::Optional, Type::Optional(expected), _) => ((**expected).clone(), actual.clone()),
            (SchemaComponent::UnionMember(member), Type::Union(members), Type::Union(actual_members)) => {
                let expected = members.get(*member as usize)?;
                let found = actual_members.iter().position(|candidate| candidate == expected)?;
                result.push(SchemaComponent::UnionMember(found as u32));
                (expected.clone(), actual_members[found].clone())
            }
            (SchemaComponent::UnionMember(member), Type::Union(members), _) => {
                let expected = members.get(*member as usize)?;
                if !actual.matches_expected(expected) { return None; }
                (expected.clone(), actual.clone())
            }
            _ => return None,
        };
        if last { result.shrink_to_fit(); return Some(result); }
        expected = next_expected;
        actual = next_actual;
    }
    Some(result)
}

pub(crate) fn scheme_schema_definitions(scheme: &TypeScheme) -> BTreeSet<TypeDefId> {
    let mut types = scheme.params().iter().map(|parameter| &parameter.ty)
        .chain(std::iter::once(scheme.return_type())).collect::<Vec<_>>();
    let mut schemas = scheme.params().iter().filter_map(|parameter| parameter.schema_expectation.as_ref())
        .chain(scheme.return_schema()).collect::<Vec<_>>();
    while let Some(ty) = types.pop() {
        match ty {
            SchemeType::Callable { monotype, .. } => {
                types.extend(monotype.params().iter().map(|parameter| &parameter.ty));
                types.push(monotype.return_type());
                schemas.extend(monotype.params().iter().filter_map(|parameter| parameter.schema_expectation.as_ref()));
                schemas.extend(monotype.return_schema());
            }
            SchemeType::List(inner) | SchemeType::Stream(inner) | SchemeType::Set(inner)
            | SchemeType::Optional(inner) | SchemeType::Validated(_, inner) => types.push(inner),
            SchemeType::Map(key, value) | SchemeType::Result(key, value) => { types.push(key); types.push(value); }
            SchemeType::Record { fields, .. } => types.extend(fields.values()),
            SchemeType::Union(members) => types.extend(members),
            SchemeType::Ground(_) | SchemeType::Parameter(_) | SchemeType::SchemeCallable(_) => {}
        }
    }
    let mut definitions = BTreeSet::new();
    while let Some(schema) = schemas.pop() {
        definitions.extend(schema.instances.iter().map(|instance| instance.definition));
        schemas.extend(schema.children.values());
    }
    definitions
}

pub(crate) fn schema_identities(program: &ArenaProgram, constructors: &crate::sema::constants::RecordConstructors,
    wire_enums: &PreparedWireEnums,
    definitions: impl IntoIterator<Item = TypeDefId>) -> Arc<BTreeMap<TypeDefId, SchemaIdentity>>
{
    Arc::new(definitions.into_iter().map(|definition| {
        let name = program.arena.type_def(definition).name;
        let namespace = constructors.namespace(definition);
        assert_eq!(constructors.definition(namespace, name), Some(definition), "checked schema identity matches its declaration");
        let module = match namespace {
            Some(namespace) => Some(Arc::from(program.modules.iter().find(|module| module.name == namespace)
                .expect("checked schema belongs to a declared module").key.as_str())),
            None => program.root_nominal_namespace.map(|namespace| Arc::from(namespace.as_str().as_str())),
        };
        let declaration = program.arena.type_def(definition);
        let content = |defaults: Option<&BTreeMap<crate::symbol::Name, crate::sema::constants::LiteralConstant>>, alias: bool| {
            match constructors.instantiate_checked(&program.arena, definition, &[]) {
                Ok(ty) if alias && structural_contract_type(&ty, wire_enums) => SchemaSemantics::Structural(Arc::new(ty)),
                Ok(ty) if defaults.is_none_or(BTreeMap::is_empty) && structural_contract_type(&ty, wire_enums) => SchemaSemantics::Structural(Arc::new(ty)),
                Ok(ty) => SchemaSemantics::Content(Arc::new(SchemaContent { ty, defaults: canonical_defaults(defaults).into(), alias })),
                Err(_) => SchemaSemantics::Retained,
            }
        };
        let semantics = match &declaration.body {
            _ if declaration.nominal || !declaration.type_parameters.is_empty() => SchemaSemantics::Retained,
            ArenaTypeDefBody::Alias(_) => content(None, declaration.bounds.is_none()),
            ArenaTypeDefBody::RecordSchema(fields)
                if declaration.bounds.is_none()
                    && constructors.defaults(definition).is_some_and(|defaults|
                        defaults.len() == program.arena.schema_fields(*fields).iter().filter(|field| field.default.is_some()).count()) =>
            {
                content(constructors.defaults(definition), false)
            }
            _ => SchemaSemantics::Retained,
        };
        (definition, SchemaIdentity { module, name, semantics })
    }).collect())
}

fn canonical_defaults(defaults: Option<&BTreeMap<crate::symbol::Name, crate::sema::constants::LiteralConstant>>) -> String {
    fn text(out: &mut String, tag: char, value: &str) {
        use std::fmt::Write;
        let _ = write!(out, "{tag}{}:{value}", value.len());
    }
    fn bytes(out: &mut String, tag: char, value: &[u8]) {
        use std::fmt::Write;
        let _ = write!(out, "{tag}{}:", value.len());
        for byte in value { let _ = write!(out, "{byte:02x}"); }
    }
    fn key(out: &mut String, key: &crate::map_key::MapKey) {
        use crate::map_key::MapKey;
        use std::fmt::Write;
        match key {
            MapKey::Str(value) => text(out, 's', value),
            MapKey::Int(value) => { let _ = write!(out, "i{value};"); }
            MapKey::Bool(value) => { let _ = write!(out, "b{};", u8::from(*value)); }
            MapKey::Bytes(value) => bytes(out, 'y', value),
            MapKey::Path(value) => bytes(out, 'p', value),
            MapKey::Duration(value) => { let _ = write!(out, "d{value};"); }
        }
    }
    fn constant(out: &mut String, value: &crate::sema::constants::LiteralConstant) {
        use crate::sema::constants::LiteralConstant as C;
        use std::fmt::Write;
        match value {
            C::Null => out.push('n'),
            C::Bool(value) => { let _ = write!(out, "b{};", u8::from(*value)); }
            C::Int(value) => { let _ = write!(out, "i{value};"); }
            C::Float(bits) => { let _ = write!(out, "f{bits};"); }
            C::Duration(value) => { let _ = write!(out, "d{value};"); }
            C::Str(value) => text(out, 's', value),
            C::Path(value) => text(out, 'p', value),
            C::Bytes(value) => bytes(out, 'y', value),
            C::Regex(regex) => text(out, 'r', &regex.pattern),
            C::Tag { family, variant, fields } => {
                text(out, 't', &family.as_str());
                text(out, 'v', &variant.as_str());
                let _ = write!(out, "{};", fields.len());
                for field in fields.iter() { constant(out, field); }
            }
            C::EmptyMap => out.push('e'),
            C::Map(entries) => {
                let _ = write!(out, "m{};", entries.len());
                for (entry, value) in entries.iter() { key(out, entry); constant(out, value); }
            }
            C::List(items) => {
                let _ = write!(out, "l{};", items.len());
                for item in items.iter() { constant(out, item); }
            }
            C::Record(record) => {
                let mut fields = record.iter().map(|(name, value)| (name.as_str().to_string(), value)).collect::<Vec<_>>();
                fields.sort_by(|left, right| left.0.cmp(&right.0));
                let _ = write!(out, "c{};", fields.len());
                for (name, value) in fields { text(out, 'k', &name); constant(out, value); }
            }
            C::Set(keys) => {
                let _ = write!(out, "S{};", keys.len());
                for entry in keys.iter() { key(out, entry); }
            }
        }
    }
    let mut out = String::new();
    let mut fields = defaults.into_iter().flatten().map(|(name, value)| (name.as_str().to_string(), value)).collect::<Vec<_>>();
    fields.sort_by(|left, right| left.0.cmp(&right.0));
    for (name, value) in fields { text(&mut out, 'k', &name); constant(&mut out, value); }
    out
}

fn structural_contract_type(ty: &Type, wire_enums: &PreparedWireEnums) -> bool {
    match ty {
        Type::Callable(_) => true,
        Type::List(item) | Type::Optional(item) => structural_contract_type(item, wire_enums),
        Type::Map(key, value) => structural_contract_type(key, wire_enums) && structural_contract_type(value, wire_enums),
        Type::Record(fields) => fields.values().all(|field| structural_contract_type(field, wire_enums)),
        _ => structural_storage_type(ty, wire_enums),
    }
}

pub(super) fn structural_storage_type(ty: &Type, wire_enums: &PreparedWireEnums) -> bool {
    match ty {
        Type::Unit | Type::Null | Type::Bool | Type::Int | Type::Float | Type::Str
        | Type::Bytes | Type::Duration | Type::Path => true,
        Type::List(item) | Type::Optional(item) => structural_storage_type(item, wire_enums),
        Type::Map(key, value) => structural_storage_type(key, wire_enums) && structural_storage_type(value, wire_enums),
        Type::Record(fields) => fields.values().all(|field| structural_storage_type(field, wire_enums)),
        Type::Tag(name) => wire_enums.mappings.get(name).is_some_and(|mapping| mapping.type_name == *name),
        _ => false,
    }
}

fn project_structural_schema<T: Clone>(schema: &SchemaExpectation<T>, ty: &Type,
    identities: &BTreeMap<TypeDefId, SchemaIdentity>) -> SchemaExpectation<T>
{
    let instances = schema.instances.iter().filter(|instance| {
        !instance.arguments.is_empty() || !identities.get(&instance.definition).is_some_and(|identity| {
            matches!(&identity.semantics, SchemaSemantics::Structural(expected) if expected.as_ref() == ty)
        })
    }).cloned().collect();
    let children = schema.children.iter().map(|(component, schema)| {
        let child = match (component, ty) {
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
            (SchemaComponent::UnionMember(index), Type::Union(members)) => members.get(*index as usize),
            _ => None,
        };
        (*component, child.map_or_else(|| schema.clone(), |ty| project_structural_schema(schema, ty, identities)))
    }).collect();
    SchemaExpectation { instances, children: Arc::new(children) }
}

pub(super) fn structural_schema_is_redundant<T: Clone>(schema: &SchemaExpectation<T>, ty: &Type,
    identities: &BTreeMap<TypeDefId, SchemaIdentity>) -> bool
{
    schema_has_obligations(schema)
        && !schema_has_obligations(&project_structural_schema(schema, ty, identities))
}

pub(super) fn same_schema(left: Option<&SchemaExpectation>, right: Option<&SchemaExpectation>,
    left_schemas: &BTreeMap<TypeDefId, SchemaIdentity>, right_schemas: &BTreeMap<TypeDefId, SchemaIdentity>) -> bool
{
    let left = left.map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone())));
    let right = right.map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone())));
    BoundEquivalence::new(left_schemas, right_schemas, None, None).schema(left.as_ref(), right.as_ref())
}

pub(super) fn same_bound_effects(
    left: &crate::sema::effects::CheckedEffects, left_owner: &TypeScheme,
    right: &crate::sema::effects::CheckedEffects, right_owner: &TypeScheme,
    left_schemas: &BTreeMap<TypeDefId, SchemaIdentity>, right_schemas: &BTreeMap<TypeDefId, SchemaIdentity>,
) -> bool {
    let mut equivalence = BoundEquivalence::new(left_schemas, right_schemas, None, None);
    equivalence.scheme(left_owner, right_owner) && equivalence.effects(left.contract(), right.contract())
}

pub(super) fn same_bound_operand(
    left: &SchemeType, left_owner: &TypeScheme, right: &SchemeType, right_owner: &TypeScheme,
    left_schemas: &BTreeMap<TypeDefId, SchemaIdentity>, right_schemas: &BTreeMap<TypeDefId, SchemaIdentity>,
) -> bool {
    let mut equivalence = BoundEquivalence::new(left_schemas, right_schemas, None, None);
    if !equivalence.scheme(left_owner, right_owner) { return false; }
    let bound_types = equivalence.types.len();
    let bound_rows = equivalence.rows.len();
    equivalence.ty(left, right) && equivalence.types.len() == bound_types && equivalence.rows.len() == bound_rows
}

pub(crate) fn module_requirement_schema_identities(
    program: &ArenaProgram, constructors: &crate::sema::constants::RecordConstructors,
    wire_enums: &PreparedWireEnums, ty: &Type, context: &SchemaExpectation,
) -> Option<Arc<BTreeMap<TypeDefId, SchemaIdentity>>> {
    if !matches!(ty, Type::Module(exports) if exports.values().any(|export| match export {
        crate::sema::types::ModuleExportType::Value { ty, .. } => ty.contains_typed_callable() || ty.reaches_module_callable_export(),
        crate::sema::types::ModuleExportType::Callable { .. } => true,
        crate::sema::types::ModuleExportType::GenericCallable { .. } => false,
    })) {
        return None;
    }
    let mut definitions = BTreeSet::new();
    let mut contexts = vec![context];
    while let Some(context) = contexts.pop() {
        definitions.extend(context.instances.iter().map(|instance| instance.definition));
        contexts.extend(context.children.values());
    }
    let identities = schema_identities(program, constructors, wire_enums, definitions);
    (!module_requirement_contracts(ty, context, &identities, program.symbol_owner()).is_empty()).then_some(identities)
}

pub(crate) fn module_requirement_contracts(
    ty: &Type,
    context: &SchemaExpectation,
    identities: &Arc<BTreeMap<TypeDefId, SchemaIdentity>>,
    symbols: &SymbolOwner,
) -> BTreeMap<Vec<SchemaComponent>, CheckedCallableContract> {
    fn visit(
        ty: &Type, context: Option<&SchemaExpectation>, path: &mut Vec<SchemaComponent>,
        identities: &Arc<BTreeMap<TypeDefId, SchemaIdentity>>, symbols: &SymbolOwner,
        result: &mut BTreeMap<Vec<SchemaComponent>, CheckedCallableContract>,
    ) {
        let child = |component| context.and_then(|context| context.children.get(&component));
        match ty {
            Type::Module(module) => for (name, entry) in module.iter() {
                let callable;
                let ty = match entry {
                    crate::sema::types::ModuleExportType::Value { ty, .. } => ty,
                    crate::sema::types::ModuleExportType::Callable { kind, sig, .. } => {
                        callable = Type::Callable(crate::sema::types::Composite::new(crate::sema::types::TypedCallable { kind: *kind, sig: sig.clone() }));
                        &callable
                    }
                    crate::sema::types::ModuleExportType::GenericCallable { .. } => continue,
                };
                let component = SchemaComponent::Field(*name);
                path.push(component);
                visit(ty, child(component), path, identities, symbols, result);
                path.pop();
            },
            Type::Record(fields) => for (name, ty) in fields.iter() {
                let component = SchemaComponent::Field(*name);
                path.push(component);
                visit(ty, child(component), path, identities, symbols, result);
                path.pop();
            },
            Type::List(item) | Type::Optional(item) => {
                let component = if matches!(ty, Type::List(_)) { SchemaComponent::Item } else { SchemaComponent::Optional };
                path.push(component);
                visit(item, child(component), path, identities, symbols, result);
                path.pop();
            }
            Type::Map(_, item) => {
                let component = SchemaComponent::Value;
                path.push(component);
                visit(item, child(component), path, identities, symbols, result);
                path.pop();
            }
            Type::Validated(validated) => visit(validated.base(), context, path, identities, symbols, result),
            Type::Union(members) => for (index, member) in members.iter().enumerate() {
                let component = SchemaComponent::UnionMember(index as u32);
                path.push(component);
                visit(member, child(component), path, identities, symbols, result);
                path.pop();
            },
            Type::Result(success, error) => {
                for (component, item) in [(SchemaComponent::Success, success), (SchemaComponent::Error, error)] {
                    path.push(component);
                    visit(item, child(component), path, identities, symbols, result);
                    path.pop();
                }
            }
            Type::Callable(callable) if matches!(callable.kind, crate::sema::types::CallableKind::Pure | crate::sema::types::CallableKind::Proc) => {
                if let Some(context) = context.filter(|context| context.children.iter().any(|(component, child)|
                    matches!(component, SchemaComponent::CallableParameter(_) | SchemaComponent::CallableReturn) && !child.is_vacuous()))
                    && let Some(contract) = CheckedCallableContract::module_requirement(callable, context, Arc::clone(identities), symbols.clone())
                {
                    result.insert(path.clone(), contract);
                }
            }
            _ => {}
        }
    }
    let mut result = BTreeMap::new();
    visit(ty, Some(context), &mut Vec::new(), identities, symbols, &mut result);
    result
}

impl CheckedCallableContract {
    pub(crate) fn same_requirement(&self, other: &Self) -> bool {
        self.scheme == other.scheme && self.schema_identities == other.schema_identities
            && match (&self.scheme_callables, &other.scheme_callables) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
    }

    pub(crate) fn module_requirement(
        callable: &crate::sema::types::TypedCallable,
        context: &SchemaExpectation,
        schema_identities: Arc<BTreeMap<TypeDefId, SchemaIdentity>>,
        symbol_owner: SymbolOwner,
    ) -> Option<Self> {
        let params = callable.sig.params.iter().map(|parameter| {
            let schema = context.children.get(&SchemaComponent::CallableParameter(parameter.name));
            crate::sema::schemes::SchemeParameter {
                name: parameter.name,
                ty: SchemeType::Ground(parameter.ty.clone()),
                schema_expectation: schema.map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone()))),
                defaulted: parameter.defaulted,
                rest: parameter.rest,
            }
        }).collect();
        let return_schema = context.children.get(&SchemaComponent::CallableReturn)
            .map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone())));
        let callable_scheme = crate::sema::schemes::CallableScheme::new(
            Vec::new(), Vec::new(), params, SchemeType::Ground((*callable.sig.return_ty).clone()),
            return_schema, true, crate::sema::schemes::CallableRequirements::default(),
        ).ok()?;
        let effects = crate::sema::effects::CheckedEffects::from_clause(callable.sig.effects.concrete().ok()?);
        let scheme = TypeScheme::with_callable(callable.kind, Arc::new(callable_scheme), effects, false).ok()?;
        Some(Self { scheme: Arc::new(scheme), symbol_owner, schema_identities, scheme_callables: None })
    }

    pub(crate) fn with_rebased_scheme(&self, scheme: Arc<TypeScheme>) -> Self {
        Self { scheme, symbol_owner: self.symbol_owner.clone(), schema_identities: Arc::clone(&self.schema_identities), scheme_callables: None }
    }

    pub(crate) fn with_scheme_callables(mut self, scheme_callables: Arc<super::super::scheme_callable::SchemeCallableTable>) -> Self {
        self.scheme_callables = Some(scheme_callables);
        self
    }

    pub(crate) fn retained_heap_bytes(&self, schemes: &mut BTreeSet<usize>, schemas: &mut BTreeSet<usize>) -> usize {
        let scheme = if schemes.insert(Arc::as_ptr(&self.scheme) as usize) { self.scheme.retained_bytes() } else { 0 };
        let identities = if schemas.insert(Arc::as_ptr(&self.schema_identities) as usize) {
            std::mem::size_of::<BTreeMap<TypeDefId, SchemaIdentity>>()
                + self.schema_identities.len() * std::mem::size_of::<(TypeDefId, SchemaIdentity)>()
                + self.schema_identities.values().filter_map(|identity| identity.module.as_ref()).map(|module| module.len()).sum::<usize>()
                + self.schema_identities.values().map(|identity| identity.semantics.retained_heap_bytes()).sum::<usize>()
        } else { 0 };
        scheme.saturating_add(identities)
    }

    pub(crate) fn scheme(&self) -> &Arc<TypeScheme> { &self.scheme }

    pub(crate) fn structural_interface_schema(&self, ty: &SchemeType, schema: Option<&SchemaExpectation<SchemeType>>, checked: &Type) -> bool {
        let Some(schema) = schema else { return false; };
        let Some(ground) = ty.closed_ground_type() else { return false; };
        ground == *checked && structural_schema_is_redundant(schema, &ground, &self.schema_identities)
    }

    pub(crate) fn binder_correspondence(
        &self,
        other: &Self,
        callables: &super::super::scheme_callable::SchemeCallableTable,
    ) -> Option<SchemeBinderCorrespondence> {
        let mut equivalence = BoundEquivalence::new(&self.schema_identities, &other.schema_identities,
            Some(callables), Some(callables));
        equivalence.correspondence = Some(SchemeBinderCorrespondence::default());
        if !equivalence.scheme(&self.scheme, &other.scheme)
            || !equivalence.effects(self.scheme.effects().contract(), other.scheme.effects().contract())
            || equivalence.types.len() != self.scheme.type_parameters().len()
            || equivalence.rows.len() != self.scheme.row_parameters().len()
            || equivalence.effects.len() != self.scheme.callable().requirements().effect_parameters.len()
        { return None; }
        let mut correspondence = equivalence.correspondence?;
        correspondence.types = equivalence.types;
        correspondence.rows = equivalence.rows;
        correspondence.effects = equivalence.effects;
        Some(correspondence)
    }

    /// The checked declaration's kind: `Pure`, `Proc` or `Stream`.
    /// `CallableKind` has no kind for CLI entry declarations.
    pub fn kind(&self) -> crate::sema::types::CallableKind {
        self.scheme.kind()
    }

    /// Whether the checked declaration quantifies type, row or effect
    /// parameters, or has binder guards.
    pub fn is_generic(&self) -> bool {
        self.scheme.callable().is_quantified()
    }

    /// Compares checked structure modulo bound type, row and effect parameter
    /// names, including complete nested callable target families. Free and
    /// nominal identities, labels, schemas, layout, and effects remain part of
    /// the contract; annotation and inference provenance do not. Missing
    /// relationship context cannot establish equivalence.
    pub fn equivalent_to(&self, other: &Self) -> bool {
        self.equivalent_to_with(other, self.scheme_callables.as_deref(), other.scheme_callables.as_deref())
    }

    /// Compares callable contracts while preserving declared schema contexts.
    pub fn equivalent_preserving_schema_context(&self, other: &Self) -> bool {
        let mut equivalence = BoundEquivalence::new(&self.schema_identities, &other.schema_identities,
            self.scheme_callables.as_deref(), other.scheme_callables.as_deref());
        equivalence.preserve_schema_context = true;
        equivalence.scheme(&self.scheme, &other.scheme)
            && equivalence.effects(self.scheme.effects().contract(), other.scheme.effects().contract())
    }

    pub(crate) fn equivalent_to_in_table(
        &self,
        other: &Self,
        callables: &super::super::scheme_callable::SchemeCallableTable,
    ) -> bool {
        self.equivalent_to_with(other, Some(callables), Some(callables))
    }

    fn equivalent_to_with(
        &self,
        other: &Self,
        left_callables: Option<&super::super::scheme_callable::SchemeCallableTable>,
        right_callables: Option<&super::super::scheme_callable::SchemeCallableTable>,
    ) -> bool {
        let mut equivalence = BoundEquivalence::new(&self.schema_identities, &other.schema_identities,
            left_callables, right_callables);
        equivalence.scheme(&self.scheme, &other.scheme)
            && equivalence.effects(self.scheme.effects().contract(), other.scheme.effects().contract())
    }

    /// Tests whether this concrete contract is an instance of the given scheme,
    /// preserving labels, layout, schemas, parameter and success types, and
    /// effects. A resolved Result error may narrow under callable return rules.
    /// Returns an error when the original is generic or the comparison cannot
    /// establish a resolved instance. An error does not establish a mismatch.
    pub fn is_instance_of(&self, generalized: &Self) -> Result<bool, ContractComparisonError> {
        if !self.is_generic() && !generalized.is_generic()
            && (scheme_has_callable_relationship(&self.scheme) || scheme_has_callable_relationship(&generalized.scheme))
        {
            return Ok(self.equivalent_to(generalized));
        }
        self.instance_evidence(generalized).map(|evidence| evidence.is_some())
    }

    pub(crate) fn instance_evidence(&self, generalized: &Self)
        -> Result<Option<CallableInstanceEvidence>, ContractComparisonError>
    {
        self.instance_evidence_with(generalized, InstanceComparison::Exact)
    }

    /// Tests whether `candidate` infers a scheme at least as general as this
    /// annotated contract: this contract remains one established instance of
    /// the candidate scheme, while an original structural schema boundary may
    /// be absent when the annotated ground type already implies it. Retained
    /// or nominal boundaries still require the candidate's matching
    /// expectation.
    pub fn generalized_by(&self, candidate: &Self) -> Result<bool, ContractComparisonError> {
        self.instance_evidence_with(candidate, InstanceComparison::Generalized).map(|evidence| evidence.is_some())
    }

    /// Check the owner's instantiated schema against the independently decoded
    /// signature before using declaration identities for a module callback.
    pub(crate) fn requires_retained_schema(&self) -> bool {
        self.scheme.params().iter().any(|parameter| self.retains_schema(parameter.schema_expectation.as_ref(), &parameter.ty))
            || self.retains_schema(self.scheme.return_schema(), self.scheme.return_type())
    }

    fn retains_schema(&self, schema: Option<&SchemaExpectation<SchemeType>>, ty: &SchemeType) -> bool {
        schema.is_some_and(|schema| !schema.is_vacuous()
            && ty.closed_ground_type().is_none_or(|ty| !structural_schema_is_redundant(schema, &ty, &self.schema_identities)))
    }

    /// Whether a module contract entry holds an export with this declaration
    /// to its schema declarations: where neither side names a retained
    /// schema, the ground types imply every schema.
    pub(crate) fn keeps_schemas_of(&self, declaration: Option<&Self>) -> bool {
        self.names_schema_instance_arguments() || self.requires_retained_schema()
            || declaration.is_some_and(Self::requires_retained_schema)
    }

    pub(crate) fn names_schema_instance_arguments(&self) -> bool {
        self.scheme.params().iter().any(|parameter| parameter.schema_expectation.as_ref().is_some_and(schema_names_instance_arguments))
            || self.scheme.return_schema().is_some_and(schema_names_instance_arguments)
    }

    pub(crate) fn schema_identities_match(&self, owned: &BTreeMap<TypeDefId, SchemaIdentity>) -> bool {
        self.schema_identities.iter().all(|(id, identity)| owned.get(id) == Some(identity))
    }

    /// A generalized export that names no schema where this contract names
    /// one on a type parameter keeps it when every place that parameter
    /// occurs carries the same schema: the export's body cannot build a value
    /// of a parameter's type, so each such value it returns is one the caller
    /// passed and checked against that schema.
    fn schemas_fall_on_parameters(&self, owner: &Self) -> bool {
        let mut occurrences = BTreeMap::new();
        let positions = self.scheme.params().iter().map(|parameter| parameter.schema_expectation.as_ref())
            .chain(std::iter::once(self.scheme.return_schema()))
            .zip(owner.scheme.params().iter().map(|parameter| &parameter.ty).chain(std::iter::once(owner.scheme.return_type())));
        let owned = owner.scheme.params().iter().map(|parameter| parameter.schema_expectation.as_ref()).chain(std::iter::once(owner.scheme.return_schema()));
        for ((schema, ty), owned) in positions.zip(owned) {
            if owned.is_some_and(schema_has_obligations) {
                if ty.closed_ground_type().is_none() { return false; }
                continue;
            }
            if !parameter_occurrences(schema, ty, &mut occurrences) { return false; }
        }
        let mut same = BoundEquivalence::new(&self.schema_identities, &self.schema_identities, None, None);
        same.schema_content = true;
        occurrences.values().all(|schemas| schemas.windows(2).all(|pair| same.schema(pair[0].as_ref(), pair[1].as_ref())))
    }

    pub(crate) fn module_generalized_by(&self, candidate: &Self) -> Result<bool, ContractComparisonError> {
        self.instance_evidence_with(candidate, InstanceComparison::ModuleCallback).map(|evidence| evidence.is_some())
    }

    pub(crate) fn verified_instance_schemas_match(
        &self, owner: &Self,
        parameters: &[Option<SchemaExpectation<SchemeType>>],
        result: &Option<SchemaExpectation<SchemeType>>,
    ) -> bool {
        let Ok(Some(mut evidence)) = self.instance_evidence_with(owner, InstanceComparison::ModuleCallback) else { return false; };
        if owner.scheme.params().len() != parameters.len() { return false; }
        let mut instantiate = |schema: Option<&SchemaExpectation<SchemeType>>| {
            schema.map(|schema| evidence.constraints.instantiate_schema(schema, &evidence.instance, evidence.origin)
                .map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone())))).transpose()
                .map(|schema| schema.filter(|schema| !schema.is_vacuous()))
        };
        if !matches!(instantiate(owner.scheme.return_schema()), Ok(ref schema) if schema == result) { return false; }
        owner.scheme.params().iter().zip(parameters).all(|(parameter, verified)|
            matches!(instantiate(parameter.schema_expectation.as_ref()), Ok(ref schema) if schema == verified))
    }

    fn instance_evidence_with(&self, generalized: &Self, comparison: InstanceComparison)
        -> Result<Option<CallableInstanceEvidence>, ContractComparisonError>
    {
        use crate::sema::constraints::TypeConstraints;
        use crate::source::{SourceId, Span};

        let allow_structural_schema_elision = !matches!(comparison, InstanceComparison::Exact);
        let module_callback = matches!(comparison, InstanceComparison::ModuleCallback);
        let normalize_pure = module_callback
            && self.kind() == crate::sema::types::CallableKind::Pure;
        if self.is_generic() { return Err(ContractComparisonError::NonConcreteOriginal); }
        if self.kind() != generalized.kind()
            || self.scheme.params().len() != generalized.scheme.params().len()
        {
            return Ok(None);
        }
        if !self.scheme.params().iter().zip(generalized.scheme.params()).all(|(old, new)|
            old.name == new.name && old.rest == new.rest
                && (old.defaulted == new.defaulted || (module_callback && !old.defaulted && new.defaulted)))
        { return Ok(None); }
        let ground = self.scheme.params().iter().map(|parameter| &parameter.ty)
            .chain(std::iter::once(self.scheme.return_type()))
            .map(SchemeType::closed_ground_type).collect::<Option<Vec<_>>>()
            .ok_or(ContractComparisonError::UnsupportedContract)?;
        let mut constraints = TypeConstraints::default();
        let origin = Span::at(SourceId::new(0), 0);
        let instance = constraints.instantiate_callable(generalized.scheme.callable(), 1, origin, crate::sema::constraints::CallableApplicationScope::Invocation)
            .map_err(|_| ContractComparisonError::UnsupportedContract)?;
        let original_return = ground.last().ok_or(ContractComparisonError::UnsupportedContract)?;
        // A module contract holds a monomorphic export to the callable export
        // rule: each parameter admits the contract's arguments and the return
        // is no wider than the contract's.
        let ground_rule = module_callback && !generalized.is_generic();
        if module_callback && !instance_takes_contract_parameters(&mut constraints, &generalized.scheme, &instance, ground.iter(), origin) {
            return if ground_rule { Ok(None) } else { Err(ContractComparisonError::CannotEstablishConstraints) };
        }
        if ground_rule {
            let owned_return = generalized.scheme.return_type().closed_ground_type().ok_or(ContractComparisonError::UnsupportedContract)?;
            if !crate::sema::types::contract_return_fits(&owned_return, original_return) { return Ok(None); }
        } else if !module_callback {
            for (expected, actual) in instance.params.iter().zip(&ground) {
                constraints.constrain_annotation(expected, actual, origin)
                    .map_err(|_| ContractComparisonError::CannotEstablishConstraints)?;
            }
        }
        let constrained_return = constraints.resolve(&instance.return_type).map_err(|_| ContractComparisonError::UnresolvedInstance)?;
        let (expected_return, actual_return) = match (&constrained_return, original_return) {
            (Type::Result(expected_success, _), Type::Result(actual_success, _)) =>
                (expected_success.as_ref(), actual_success.as_ref()),
            (expected, actual) => (expected, actual),
        };
        if !ground_rule {
            constraints.constrain_annotation(expected_return, actual_return, origin)
                .map_err(|_| ContractComparisonError::CannotEstablishConstraints)?;
        }
        constraints.solve_callable_applications().map_err(|_| ContractComparisonError::CannotEstablishConstraints)?;
        let expected_effects = constraints.instantiate_effect_contract(generalized.scheme.effects(), &instance)
            .map_err(|_| ContractComparisonError::UnresolvedInstance)?;
        let actual_effects = self.scheme.effects().contract().substitute(|_| Err(ContractComparisonError::NonConcreteOriginal))?;
        let expected_effects = expected_effects.contract().clone();
        let (actual_effects, expected_effects) = if normalize_pure {
            (actual_effects.for_invocation(self.kind()), expected_effects.for_invocation(self.kind()))
        } else { (actual_effects, expected_effects) };
        let predicate = if module_callback {
            crate::sema::effects::EffectPredicate::Covered(expected_effects.clone(), actual_effects.clone())
        } else {
            crate::sema::effects::EffectPredicate::Equal(actual_effects.clone(), expected_effects.clone())
        };
        match constraints.constrain_effect(predicate) {
            Ok(()) => {}
            Err(crate::sema::constraints::EffectConstraintError::Mismatch) => return Ok(None),
            Err(_) => return Err(ContractComparisonError::CannotEstablishConstraints),
        }
        constraints.finish_effect_constraints().map_err(|_| ContractComparisonError::UnresolvedInstance)?;
        let resolved_effects = constraints.resolve_effect(&expected_effects).map_err(|_| ContractComparisonError::UnresolvedInstance)?;
        if module_callback {
            if crate::sema::effects::EffectPredicate::Covered(resolved_effects, actual_effects).satisfaction() != Some(true) { return Ok(None); }
        } else if resolved_effects != actual_effects { return Ok(None); }
        for ((declared, expected), actual) in generalized.scheme.params().iter().zip(&instance.params).zip(&ground) {
            let resolved = constraints.resolve(expected).map_err(|_| ContractComparisonError::UnresolvedInstance)?;
            if &resolved != actual && !(module_callback && declared.ty.closed_ground_type().is_some()) { return Ok(None); }
        }
        let resolved_return = constraints.resolve(&instance.return_type).map_err(|_| ContractComparisonError::UnresolvedInstance)?;
        if resolved_return.contains_recovery() || resolved_return.contains_inference() {
            return Err(ContractComparisonError::UnresolvedInstance);
        }
        if !ground_rule && resolved_return != *original_return && !matches!((&resolved_return, original_return),
            (Type::Result(actual_success, _), Type::Result(expected_success, _))
                if actual_success == expected_success
                    && crate::sema::types::callable_return_fits(&resolved_return, original_return))
        { return Ok(None); }
        let mut schemas = BoundEquivalence::new(&self.schema_identities, &generalized.schema_identities,
            self.scheme_callables.as_deref(), generalized.scheme_callables.as_deref());
        schemas.schema_content = module_callback;
        let mut parameter_schemas = false;
        let mut schema_matches = |left: Option<&SchemaExpectation<SchemeType>>, right: Option<&SchemaExpectation<SchemeType>>, left_type: &SchemeType, right_type: &SchemeType|
            -> Result<bool, ContractComparisonError> {
            let right_schema = right.map(|schema| constraints.instantiate_schema(schema, &instance, origin)
                .map(|schema| schema.map(&mut |ty| SchemeType::Ground(ty.clone()))))
                .transpose().map_err(|_| ContractComparisonError::UnresolvedInstance)?;
            if schemas.interface_schema(left, right_schema.as_ref(), left_type, right_type) { return Ok(true); }
            if module_callback && right.is_none_or(|schema| !schema_has_obligations(schema)) && left.is_some() {
                if right_type.closed_ground_type().is_none() { parameter_schemas = true; }
                return Ok(true);
            }
            if !allow_structural_schema_elision || right_schema.is_some() { return Ok(false); }
            let (Some(schema), Some(ground)) = (left, left_type.closed_ground_type()) else { return Ok(false); };
            Ok(structural_schema_is_redundant(schema, &ground, &self.schema_identities))
        };
        let (return_schema, return_type) = if module_callback {
            matched_member(self.scheme.return_schema(), self.scheme.return_type(), generalized.scheme.return_type())
        } else { (self.scheme.return_schema(), std::borrow::Cow::Borrowed(self.scheme.return_type())) };
        if !schema_matches(return_schema, generalized.scheme.return_schema(), &return_type, generalized.scheme.return_type())?
        { return Ok(None); }
        for (old, new) in self.scheme.params().iter().zip(generalized.scheme.params()) {
            let (required, owned) = (old.schema_expectation.as_ref(), new.schema_expectation.as_ref());
            // The callable export rule already took these ground types, and
            // they imply every schema when neither side retains one.
            if module_callback && new.ty.closed_ground_type().is_some()
                && !self.retains_schema(required, &old.ty) && !generalized.retains_schema(owned, &new.ty)
                && ![required, owned].into_iter().flatten().any(schema_names_instance_arguments)
            { continue; }
            let (schema, ty) = if module_callback {
                matched_member(new.schema_expectation.as_ref(), &new.ty, &old.ty)
            } else { (new.schema_expectation.as_ref(), std::borrow::Cow::Borrowed(&new.ty)) };
            if !schema_matches(old.schema_expectation.as_ref(), schema, &old.ty, &ty)? { return Ok(None); }
        }
        if parameter_schemas && !self.schemas_fall_on_parameters(generalized) { return Ok(None); }
        Ok(Some(CallableInstanceEvidence { constraints, instance, scheme: Arc::clone(&generalized.scheme), origin }))
    }

    /// Joins finite effect requirements when the rest of the checked shape
    /// agrees, under the same checked callable binder scope; otherwise `None`.
    /// An unknown (unrestricted) contract remains unknown in the result.
    pub fn join_effects(&self, other: &Self) -> Option<Self> {
        if !self.same_shape(other) { return None; }
        let mut equivalence = BoundEquivalence::new(&self.schema_identities, &other.schema_identities,
            self.scheme_callables.as_deref(), other.scheme_callables.as_deref());
        if !equivalence.scheme(&self.scheme, &other.scheme) { return None; }
        let right = other.scheme.effects().contract().substitute(|id| {
            equivalence.effects.iter().find_map(|(left, right)| (right == id).then_some(*left))
                .map(crate::sema::effects::EffectContract::variable).ok_or(())
        }).ok()?;
        let effects = crate::sema::effects::CheckedEffects::from_contract(self.scheme.effects().contract().clone().union(right));
        Some(Self {
            scheme: Arc::new(TypeScheme::with_callable(self.scheme.kind(), Arc::clone(self.scheme.callable()), effects,
                self.scheme.inferred_effects() || other.scheme.inferred_effects()).ok()?),
            symbol_owner: self.symbol_owner.clone(),
            schema_identities: Arc::clone(&self.schema_identities),
            scheme_callables: self.scheme_callables.as_ref().map(Arc::clone),
        })
    }

    /// Returns an annotation only when the source callable-type grammar can
    /// express the checked contract. Callers still recheck it in its scope.
    /// The `Display` form is diagnostic text, never an annotation to insert.
    pub fn source_annotation(&self) -> Option<String> {
        use crate::sema::types::{CallableParamType, CallableType, Type, TypedCallable};
        if self.is_generic() || self.scheme.return_schema().is_some_and(schema_has_obligations) { return None; }
        let pure = match self.scheme.kind() {
            crate::sema::types::CallableKind::Pure => true,
            crate::sema::types::CallableKind::Proc => false,
            crate::sema::types::CallableKind::Stream => return None,
        };
        let params = self.scheme.params().iter().map(|parameter| {
            if parameter.defaulted || parameter.rest || parameter.schema_expectation.as_ref().is_some_and(schema_has_obligations) { return None; }
            Some(CallableParamType { name: parameter.name, ty: parameter.ty.closed_ground_type()?, defaulted: false, rest: false })
        }).collect::<Option<Vec<_>>>()?;
        let ty = Type::Callable(Composite::new(TypedCallable { kind: if pure { crate::sema::types::CallableKind::Pure } else { crate::sema::types::CallableKind::Proc }, sig: CallableType {
            params, return_ty: Box::new(self.scheme.return_type().closed_ground_type()?),
            effects: crate::sema::types::CallableEffects::from_contract(if pure { crate::sema::effects::EffectContract::Unknown }
                else { self.scheme.effects().contract().substitute(|_| Err(())).ok()? }),
        } }));
        let mut pending = vec![&ty];
        while let Some(ty) = pending.pop() {
            if matches!(ty, Type::Callable(callable) if callable.sig.params.iter().any(|parameter| parameter.defaulted || parameter.rest)) {
                return None;
            }
            ty.for_each_child(|child| pending.push(child));
        }
        self.symbol_owner.with_current(|| ty.annotation_source())
    }

    fn same_shape(&self, other: &Self) -> bool {
        BoundEquivalence::new(&self.schema_identities, &other.schema_identities,
            self.scheme_callables.as_deref(), other.scheme_callables.as_deref()).scheme(&self.scheme, &other.scheme)
    }
}

impl CheckedCallableContract {
    // This oracle also checks the diagnostic spelling selected by each owner.
    // Production contract equality deliberately ignores owner bookkeeping.
    pub(crate) fn matches_prepared_cache_oracle(&self, other: &Self) -> bool {
        self == other
            && (self.symbol_owner.same_owner(&other.symbol_owner) || self.to_string() == other.to_string())
    }

    pub(crate) fn from_parts(
        scheme: Arc<TypeScheme>, symbol_owner: SymbolOwner, schema_identities: Arc<BTreeMap<TypeDefId, SchemaIdentity>>,
    ) -> Self {
        Self { scheme, symbol_owner, schema_identities, scheme_callables: None }
    }
}

impl PartialEq for CheckedCallableContract {
    fn eq(&self, other: &Self) -> bool {
        self.scheme == other.scheme && self.schema_identities == other.schema_identities
            && match (&self.scheme_callables, &other.scheme_callables) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
    }
}

impl CheckedFunctionDeclaration {
    /// The declaration's contract alone, without the callable relationships
    /// its check published. Use the `CheckOutput` accessors when the
    /// signature has nested generic callable relationships.
    pub fn callable_contract(&self) -> Option<CheckedCallableContract> {
        Some(CheckedCallableContract {
            scheme: Arc::clone(self.scheme.as_ref()?),
            symbol_owner: self.symbol_owner.clone(),
            schema_identities: Arc::clone(&self.schema_identities),
            scheme_callables: None,
        })
    }
}

impl CheckOutput {
    /// Returns the selected declaration contract before per-call generic
    /// instantiation. An invocation span selects its callee's contract.
    pub fn callable_contract_at(&self, span: crate::source::Span) -> Option<CheckedCallableContract> {
        let target = self.selected_function_calls.get(&span)?;
        self.checked_declarations.functions.get(&target.definition)
            .filter(|declaration| declaration.name == target.name && declaration.namespace == target.namespace)?
            .callable_contract()
            .map(|contract| contract.with_scheme_callables(Arc::clone(&self.scheme_callables)))
    }

    /// Returns a checked declaration contract with the relationship context
    /// published by the same check.
    pub fn callable_declaration_contract(&self, definition: crate::syntax::arena::FunctionDefId) -> Option<CheckedCallableContract> {
        self.checked_declarations.functions.get(&definition)?
            .callable_contract()
            .map(|contract| contract.with_scheme_callables(Arc::clone(&self.scheme_callables)))
    }

    /// Returns the declaration contract of a checked function value reference.
    /// Invocation spans have no function value reference contract. Annotation
    /// consumers use this query for initializer and argument values.
    pub fn callable_value_contract_at(&self, span: crate::source::Span) -> Option<CheckedCallableContract> {
        self.selected_function_value_references.contains(&span)
            .then(|| self.callable_contract_at(span)).flatten()
    }
}

/// Holds an export's instance to the parameters of a module contract, for a
/// static import and for `.require`. A parameter that the export declares with
/// a closed type keeps it and takes the rule of a callable export; the
/// contract supplies any other.
pub(crate) fn instance_takes_contract_parameters<'t>(
    constraints: &mut crate::sema::constraints::TypeConstraints, scheme: &TypeScheme,
    instance: &crate::sema::constraints::InstantiatedScheme, contract: impl Iterator<Item = &'t Type>, origin: crate::source::Span,
) -> bool {
    scheme.params().iter().zip(&instance.params).zip(contract).all(|((declared, actual), expected)| match declared.ty.closed_ground_type() {
        Some(owned) => crate::sema::types::contract_parameter_fits(&owned, expected),
        None => constraints.constrain_annotation(actual, expected, origin).is_ok(),
    })
}

/// The schema and type of the member of `wide`'s union, or the value side of
/// its optional, that `narrow` is. An export that returns one member of the
/// contract's union keeps that member's schema, and an export parameter that
/// widens the contract's to a union holds the contract's schema on that member.
fn matched_member<'s>(schema: Option<&'s SchemaExpectation<SchemeType>>, wide: &'s SchemeType, narrow: &SchemeType)
    -> (Option<&'s SchemaExpectation<SchemeType>>, std::borrow::Cow<'s, SchemeType>)
{
    use std::borrow::Cow;
    let member = |component| schema.and_then(|schema| schema.children.get(&component));
    let unchanged = (schema, Cow::Borrowed(wide));
    let is_union = |ty: &SchemeType| matches!(ty, SchemeType::Union(_) | SchemeType::Ground(Type::Union(_)));
    let is_optional = |ty: &SchemeType| matches!(ty, SchemeType::Optional(_) | SchemeType::Ground(Type::Optional(_)));
    if is_union(wide) && is_union(narrow) || is_optional(wide) && is_optional(narrow) { return unchanged; }
    let members: Vec<Cow<'s, SchemeType>> = match wide {
        SchemeType::Optional(inner) => return (member(SchemaComponent::Optional), Cow::Borrowed(inner)),
        SchemeType::Ground(Type::Optional(inner)) =>
            return (member(SchemaComponent::Optional), Cow::Owned(SchemeType::Ground(inner.as_ref().clone()))),
        SchemeType::Union(members) => members.iter().map(Cow::Borrowed).collect(),
        SchemeType::Ground(Type::Union(members)) => members.iter().map(|member| Cow::Owned(SchemeType::Ground(member.clone()))).collect(),
        _ => return unchanged,
    };
    let Some(narrow) = narrow.closed_ground_type() else { return unchanged; };
    match members.into_iter().enumerate().find(|(_, candidate)| candidate.closed_ground_type().as_ref() == Some(&narrow)) {
        Some((index, candidate)) => (member(SchemaComponent::UnionMember(index as u32)), candidate),
        None => unchanged,
    }
}

/// Records, for each type parameter of an export, the contract's schema at
/// each place the parameter occurs. A schema where the export's type is
/// ground takes the ground rule alone. False when the contract names a
/// schema the export's type has no place for, or a parameter occurs where no
/// schema can be followed.
fn parameter_occurrences(schema: Option<&SchemaExpectation<SchemeType>>, ty: &SchemeType,
    occurrences: &mut BTreeMap<SchemeTypeParameterId, Vec<Option<SchemaExpectation<SchemeType>>>>) -> bool
{
    let schema = schema.filter(|schema| schema_has_obligations(schema));
    if let SchemeType::Parameter(parameter) = ty {
        occurrences.entry(*parameter).or_default().push(schema.cloned());
        return true;
    }
    if schema.is_some_and(|schema| !schema.instances.is_empty()) { return false; }
    let child = |component| schema.and_then(|schema| schema.children.get(&component));
    let followed = match ty {
        SchemeType::Ground(_) => return true,
        SchemeType::List(inner) => parameter_occurrences(child(SchemaComponent::Item), inner, occurrences),
        SchemeType::Optional(inner) => parameter_occurrences(child(SchemaComponent::Optional), inner, occurrences),
        SchemeType::Map(key, value) => parameter_occurrences(child(SchemaComponent::Key), key, occurrences)
            && parameter_occurrences(child(SchemaComponent::Value), value, occurrences),
        SchemeType::Result(success, error) => parameter_occurrences(child(SchemaComponent::Success), success, occurrences)
            && parameter_occurrences(child(SchemaComponent::Error), error, occurrences),
        SchemeType::Record { fields, .. } => fields.iter().all(|(name, field)| parameter_occurrences(child(SchemaComponent::Field(*name)), field, occurrences))
            && schema.is_none_or(|schema| schema.children.iter().all(|(component, child)|
                !schema_has_obligations(child) || matches!(component, SchemaComponent::Field(name) if fields.contains_key(name)))),
        SchemeType::Union(members) => members.iter().enumerate().all(|(index, member)|
            parameter_occurrences(child(SchemaComponent::UnionMember(index as u32)), member, occurrences)),
        _ => return false,
    };
    followed && schema.is_none_or(|schema| schema.children.iter().all(|(component, child)| !schema_has_obligations(child) || match (component, ty) {
        (SchemaComponent::Item, SchemeType::List(_)) | (SchemaComponent::Optional, SchemeType::Optional(_))
        | (SchemaComponent::Key | SchemaComponent::Value, SchemeType::Map(..))
        | (SchemaComponent::Success | SchemaComponent::Error, SchemeType::Result(..))
        | (SchemaComponent::Field(_), SchemeType::Record { .. }) => true,
        (SchemaComponent::UnionMember(index), SchemeType::Union(members)) => (*index as usize) < members.len(),
        _ => false,
    }))
}

fn schema_names_instance_arguments(schema: &SchemaExpectation<SchemeType>) -> bool {
    schema.instances.iter().any(|instance| !instance.arguments.is_empty()) || schema.children.values().any(schema_names_instance_arguments)
}

pub(super) fn schema_has_obligations<T>(schema: &SchemaExpectation<T>) -> bool {
    let mut pending = vec![schema];
    while let Some(schema) = pending.pop() {
        if !schema.instances.is_empty() { return true; }
        pending.extend(schema.children.values());
    }
    false
}

fn scheme_has_callable_relationship(scheme: &TypeScheme) -> bool {
    scheme.params().iter().map(|parameter| &parameter.ty).chain(std::iter::once(scheme.return_type()))
        .filter_map(SchemeType::closed_ground_type)
        .any(|ty| ty.contains_scheme_callable())
}

#[derive(Clone)]
struct BoundEquivalence<'a> {
    preserve_schema_context: bool,
    /// A module contract compares schemas by content rather than by name.
    schema_content: bool,
    types: BTreeMap<SchemeTypeParameterId, SchemeTypeParameterId>,
    rows: BTreeMap<SchemeRowParameterId, SchemeRowParameterId>,
    effects: BTreeMap<SchemeEffectParameterId, SchemeEffectParameterId>,
    left_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>,
    right_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>,
    left_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>,
    right_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>,
    active_callables: BTreeSet<(crate::sema::scheme_callable::SchemeCallableId, crate::sema::scheme_callable::SchemeCallableId)>,
    completed_callables: Option<Rc<RefCell<SchemeCallableComparisonMemo>>>,
    correspondence: Option<SchemeBinderCorrespondence>,
    guard_call_memo: Rc<RefCell<BTreeMap<(usize, usize), Option<Arc<SchemeBinderCorrespondence>>>>>,
    active_guard_calls: BTreeSet<(usize, usize)>,
}

#[derive(Default)]
struct SchemeCallableComparisonMemo {
    completed: BTreeMap<(
        crate::sema::scheme_callable::SchemeCallableId,
        crate::sema::scheme_callable::SchemeCallableId,
        usize,
    ), bool>,
    #[cfg(test)]
    expansions: usize,
}

impl<'a> BoundEquivalence<'a> {
    fn new(left_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>, right_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>,
        left_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>,
        right_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>) -> Self
    {
        Self::with_memo(left_schemas, right_schemas, left_callables, right_callables, None)
    }

    fn with_memo(left_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>, right_schemas: &'a BTreeMap<TypeDefId, SchemaIdentity>,
        left_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>,
        right_callables: Option<&'a super::super::scheme_callable::SchemeCallableTable>,
        completed_callables: Option<Rc<RefCell<SchemeCallableComparisonMemo>>>) -> Self
    {
        Self { preserve_schema_context: false, schema_content: false, types: BTreeMap::new(), rows: BTreeMap::new(), effects: BTreeMap::new(), left_schemas, right_schemas,
            left_callables, right_callables, active_callables: BTreeSet::new(), completed_callables,
            correspondence: None, guard_call_memo: Rc::default(), active_guard_calls: BTreeSet::new() }
    }
}

fn bind<Key: Copy + Ord>(mapping: &mut BTreeMap<Key, Key>, left: Key, right: Key) -> bool {
    if let Some(mapped) = mapping.get(&left) { return *mapped == right; }
    if mapping.values().any(|mapped| *mapped == right) { return false; }
    mapping.insert(left, right);
    true
}

impl BoundEquivalence<'_> {
    fn scheme(&mut self, left: &TypeScheme, right: &TypeScheme) -> bool {
        left.kind() == right.kind() && self.callable(left.callable(), right.callable())
    }

    fn callable(&mut self, left: &crate::sema::schemes::CallableScheme, right: &crate::sema::schemes::CallableScheme) -> bool {
        let left_effects = &left.requirements().effect_parameters;
        let right_effects = &right.requirements().effect_parameters;
        if left_effects.len() != right_effects.len()
            || !left_effects.iter().zip(right_effects).all(|(left, right)| bind(&mut self.effects, *left, *right))
        { return false; }
        if left.type_parameters().len() != right.type_parameters().len()
            || left.row_parameters().len() != right.row_parameters().len()
            || !self.parameters(left.params(), right.params())
            || !self.ty(left.return_type(), right.return_type())
            || !self.interface_schema(left.return_schema(), right.return_schema(), left.return_type(), right.return_type())
            || !self.requirements(left.requirements(), right.requirements())
        { return false; }
        left.row_parameters().iter().all(|left| {
            self.rows.get(&left.id).and_then(|id| right.row_parameters().iter().find(|parameter| parameter.id == *id))
                .is_some_and(|right| left.lacks == right.lacks)
        })
    }

    fn requirements(&mut self, left: &crate::sema::schemes::CallableRequirements, right: &crate::sema::schemes::CallableRequirements) -> bool {
        left.guard_calls.len() == right.guard_calls.len()
            && left.guard_calls.iter().zip(&right.guard_calls).all(|(left, right)| self.guard_call(left, right))
            && left.map_key_parameters.len() == right.map_key_parameters.len()
            && left.map_key_parameters.iter().all(|parameter| self.types.get(parameter).is_some_and(|mapped| right.map_key_parameters.contains(mapped)))
            && left.applications.len() == right.applications.len()
            && left.effect_predicates.len() == right.effect_predicates.len()
            && left.wrappers.len() == right.wrappers.len()
            && left.wrappers.iter().zip(&right.wrappers).all(|(left, right)| {
                left.shape() == right.shape() && left.types().into_iter().zip(right.types()).all(|(left, right)| self.ty(left, right))
                    && match (&left.kind, &right.kind) {
                        (crate::sema::wrapper_operation::WrapperRequirementKind::Field { effects: left, .. }, crate::sema::wrapper_operation::WrapperRequirementKind::Field { effects: right, .. }) => self.effects(left, right),
                        _ => true,
                    }
            })
            && left.operations.len() == right.operations.len()
            && left.operations.iter().zip(&right.operations).all(|(left, right)| left.same_kind(right) && left.types().zip(right.types()).all(|(left, right)| self.ty(left, right)))
            && left.methods.len() == right.methods.len()
            && left.methods.iter().zip(&right.methods).all(|(left, right)| {
                left.kind == right.kind
                    && left.argument_slots == right.argument_slots
                    && left.arguments.len() == right.arguments.len()
                    && self.ty(&left.receiver, &right.receiver)
                    && left.arguments.iter().zip(&right.arguments).all(|(left, right)| self.ty(left, right))
                    && self.ty(&left.result, &right.result)
            })
            && left.applications.iter().zip(&right.applications).all(|(left, right)| {
                use crate::sema::callable_application::CallableApplication;
                if let (CallableApplication::KnownArguments(left), CallableApplication::KnownArguments(right)) = (left, right) {
                    return left.parameters.len() == right.parameters.len()
                        && left.arguments.len() == right.arguments.len()
                        && left.parameters.iter().zip(right.parameters.iter()).all(|(left, right)| left.layout == right.layout && self.ty(&left.ty, &right.ty))
                        && left.arguments.iter().zip(right.arguments.iter()).all(|(left, right)| left.kind == right.kind && self.ty(&left.ty, &right.ty));
                }
                let (CallableApplication::Invocation(left), CallableApplication::Invocation(right)) = (left, right) else { return false; };
                left.kind == right.kind && left.arguments.len() == right.arguments.len()
                    && left.proc_returns.len() == right.proc_returns.len()
                    && self.ty(&left.callee, &right.callee) && self.ty(&left.result, &right.result)
                    && self.effects(&left.effects, &right.effects)
                    && left.arguments.iter().zip(right.arguments.iter()).all(|(left, right)| left.kind == right.kind && self.ty(&left.ty, &right.ty))
                    && left.proc_returns.iter().zip(right.proc_returns.iter()).all(|(left, right)| {
                        left.propagated_errors.len() == right.propagated_errors.len() && self.ty(&left.result, &right.result)
                            && left.propagated_errors.iter().zip(right.propagated_errors.iter()).all(|(left, right)| self.ty(left, right))
                    })
            })
            && left.iteration_parameters.len() == right.iteration_parameters.len()
            && left.iteration_parameters.iter().all(|(source, iteration)| {
                let Some(mapped) = self.types.get(source) else { return false };
                let Some(other) = right.iteration_parameters.get(mapped) else { return false };
                iteration.source_kind == other.source_kind && self.ty(&iteration.item, &other.item) && match (&iteration.policy, &other.policy) {
                    (crate::sema::schemes::IterationPolicy::IterableInfallible, crate::sema::schemes::IterationPolicy::IterableInfallible)
                    | (crate::sema::schemes::IterationPolicy::PipelineInfallible, crate::sema::schemes::IterationPolicy::PipelineInfallible) => true,
                    (crate::sema::schemes::IterationPolicy::IterablePropagates(left), crate::sema::schemes::IterationPolicy::IterablePropagates(right))
                    | (crate::sema::schemes::IterationPolicy::PipelinePropagates(left), crate::sema::schemes::IterationPolicy::PipelinePropagates(right)) => self.ty(left, right),
                    _ => false,
                }
            })
            && left.effect_predicates.iter().zip(&right.effect_predicates).all(|(left, right)| {
                left.try_map_contracts(|contract| contract.substitute(|id| self.effects.get(id).copied()
                    .map(crate::sema::effects::EffectContract::variable).ok_or(()))).is_ok_and(|left| &left == right)
            })
            && left.guards.len() == right.guards.len()
            && left.guards.iter().zip(&right.guards).all(|(left, right)| self.guard(left, right))
            && left.conversion_parameters.len() == right.conversion_parameters.len()
            && left.conversion_parameters.iter().all(|(parameter, conversions)| self.types.get(parameter).is_some_and(|mapped| right.conversion_parameters.get(mapped) == Some(conversions)))
    }

    fn guard(&mut self, left: &crate::sema::guarded_requirements::GuardRequirements, right: &crate::sema::guarded_requirements::GuardRequirements) -> bool {
        let mut parent = self.clone();
        if !parent.ty(&left.source, &right.source)
            || !match (&left.output, &right.output) {
                (None, None) => true,
                (Some(left), Some(right)) => parent.ty(&left.outward, &right.outward) && parent.ty(&left.absent, &right.absent),
                _ => false,
            }
            || left.reads.len() != right.reads.len()
            || !left.reads.iter().zip(&right.reads).all(|(left, right)| parent.ty(&left.source, &right.source))
        { return false; }
        let mut local = parent.clone();
        local.correspondence = self.correspondence.as_ref().map(|_| SchemeBinderCorrespondence::default());
        let equivalent = left.type_parameters.len() == right.type_parameters.len()
            && left.row_parameters.len() == right.row_parameters.len()
            && left.requirements.effect_parameters.len() == right.requirements.effect_parameters.len()
            && left.type_parameters.iter().zip(&right.type_parameters).all(|(left, right)| bind(&mut local.types, *left, *right))
            && left.row_parameters.iter().zip(&right.row_parameters).all(|(left, right)| left.lacks == right.lacks && bind(&mut local.rows, left.id, right.id))
            && left.requirements.effect_parameters.iter().zip(&right.requirements.effect_parameters).all(|(left, right)| bind(&mut local.effects, *left, *right))
            && match (&left.effects, &right.effects) {
                (None, None) => true,
                (Some(left), Some(right)) => parent.effects(&left.outward, &right.outward) && local.effects(&left.local, &right.local),
                _ => false,
            }
            && match (&left.output, &right.output) {
                (None, None) => true,
                (Some(left), Some(right)) => local.ty(&left.present, &right.present),
                _ => false,
            }
            && local.ty(&left.view, &right.view)
            && left.reads.iter().zip(&right.reads).all(|(left, right)| local.ty(&left.view, &right.view))
            && local.requirements(&left.requirements, &right.requirements);
        if !equivalent { return false; }
        if let Some(mut bindings) = local.correspondence.take() {
            bindings.types = left.type_parameters.iter().map(|id| (*id, local.types[id])).collect();
            bindings.rows = left.row_parameters.iter().map(|row| (row.id, local.rows[&row.id])).collect();
            bindings.effects = left.requirements.effect_parameters.iter().map(|id| (*id, local.effects[id])).collect();
            self.correspondence.as_mut().unwrap().guards.push(SchemeGuardCorrespondence {
                canonical: left.scope, actual: right.scope, bindings: Box::new(bindings),
            });
        }
        local.types.retain(|id, _| !left.type_parameters.contains(id));
        local.rows.retain(|id, _| !left.row_parameters.iter().any(|row| row.id == *id));
        local.effects.retain(|id, _| !left.requirements.effect_parameters.contains(id));
        self.types = local.types;
        self.rows = local.rows;
        self.effects = local.effects;
        true
    }

    fn guard_call(&mut self, left: &crate::sema::guarded_requirements::GuardCallRequirement, right: &crate::sema::guarded_requirements::GuardCallRequirement) -> bool {
        if left.source.role != right.source.role || left.validate_target().is_err() || right.validate_target().is_err() { return false; }
        let key = (Arc::as_ptr(&left.callee) as usize, Arc::as_ptr(&right.callee) as usize);
        if self.active_guard_calls.contains(&key) || self.active_guard_calls.len() >= crate::sema::constraints::MAX_TYPE_DEPTH { return false; }
        let cached = self.guard_call_memo.borrow().get(&key).cloned();
        let bindings = match cached {
            Some(bindings) => bindings,
            None => {
                let mut callee = Self::new(self.left_schemas, self.right_schemas, self.left_callables, self.right_callables);
                callee.correspondence = Some(SchemeBinderCorrespondence::default());
                callee.guard_call_memo = Rc::clone(&self.guard_call_memo);
                callee.active_guard_calls = self.active_guard_calls.clone();
                callee.active_guard_calls.insert(key);
                let bindings = if callee.callable(&left.callee, &right.callee)
                    && callee.types.len() == left.callee.type_parameters().len()
                    && callee.rows.len() == left.callee.row_parameters().len()
                    && callee.effects.len() == left.callee.requirements().effect_parameters.len()
                {
                    let mut bindings = callee.correspondence.unwrap();
                    bindings.types = callee.types;
                    bindings.rows = callee.rows;
                    bindings.effects = callee.effects;
                    Some(Arc::new(bindings))
                } else { None };
                self.guard_call_memo.borrow_mut().insert(key, bindings.clone());
                bindings
            }
        };
        let Some(bindings) = bindings else { return false; };
        let target_matches = match (left.target, right.target) {
            (crate::sema::guarded_requirements::GuardCallTarget::Scope(left), crate::sema::guarded_requirements::GuardCallTarget::Scope(right)) => {
                fn finds(bindings: &SchemeBinderCorrespondence, left: crate::sema::guarded_requirements::GuardScopeId, right: crate::sema::guarded_requirements::GuardScopeId) -> bool {
                    bindings.guards.iter().any(|guard| guard.canonical == left && guard.actual == right || finds(&guard.bindings, left, right))
                }
                finds(&bindings, left, right)
            }
            (crate::sema::guarded_requirements::GuardCallTarget::Call(left), crate::sema::guarded_requirements::GuardCallTarget::Call(right)) => left.index() == right.index() && left.index() < bindings.calls.len(),
            _ => false,
        };
        if !target_matches || left.type_arguments.len() != right.type_arguments.len()
            || left.row_arguments.len() != right.row_arguments.len() || left.effect_arguments.len() != right.effect_arguments.len()
        { return false; }
        for (id, actual) in &left.type_arguments {
            let Some(expected) = bindings.types.get(id).and_then(|id| right.type_arguments.get(id)) else { return false; };
            if !self.ty(actual, expected) { return false; }
        }
        for (id, actual) in &left.row_arguments {
            let Some(expected) = bindings.rows.get(id).and_then(|id| right.row_arguments.get(id)) else { return false; };
            let actual = SchemeType::Record { fields: actual.fields().clone(), tail: actual.tail() };
            let expected = SchemeType::Record { fields: expected.fields().clone(), tail: expected.tail() };
            if !self.ty(&actual, &expected) { return false; }
        }
        for (id, actual) in &left.effect_arguments {
            let Some(expected) = bindings.effects.get(id).and_then(|id| right.effect_arguments.get(id)) else { return false; };
            if !self.effects(actual, expected) { return false; }
        }
        if let Some(correspondence) = &mut self.correspondence {
            correspondence.calls.push(SchemeCallCorrespondence { canonical: left.target, actual: right.target, bindings });
        }
        true
    }

    fn schema(&mut self, left: Option<&SchemaExpectation<SchemeType>>, right: Option<&SchemaExpectation<SchemeType>>) -> bool {
        let left = left.filter(|schema| schema_has_obligations(schema));
        let right = right.filter(|schema| schema_has_obligations(schema));
        match (left, right) {
            (None, None) => true,
            (Some(left), Some(right)) => self.schema_instances(&left.instances, &right.instances)
                && left.children.values().filter(|child| schema_has_obligations(child)).count()
                    == right.children.values().filter(|child| schema_has_obligations(child)).count()
                && left.children.iter().filter(|(_, child)| schema_has_obligations(child)).all(|(component, left)| right.children.get(component)
                    .is_some_and(|right| self.schema(Some(left), Some(right)))),
            _ => false,
        }
    }

    fn schema_instances(&mut self, left: &[crate::sema::constants::SchemaInstance<SchemeType>], right: &[crate::sema::constants::SchemaInstance<SchemeType>]) -> bool {
        let (left, right) = if self.schema_content {
            (self.owned_instances(left, self.left_schemas), self.owned_instances(right, self.right_schemas))
        } else { (left, right) };
        left.len() == right.len()
            && left.iter().zip(right).all(|(left, right)| {
                self.left_schemas.get(&left.definition).is_some_and(|identity| self.right_schemas.get(&right.definition).is_some_and(|other|
                    if self.schema_content { identity.same_content(other) } else { identity == other }))
                    && left.arguments.len() == right.arguments.len()
                    && left.arguments.iter().zip(&right.arguments).all(|(left, right)| self.ty(left, right))
            })
    }

    /// The instances a schema obliges by content: an alias that only names
    /// the next instance adds nothing of its own.
    fn owned_instances<'s>(&self, instances: &'s [crate::sema::constants::SchemaInstance<SchemeType>],
        identities: &BTreeMap<TypeDefId, SchemaIdentity>) -> &'s [crate::sema::constants::SchemaInstance<SchemeType>]
    {
        let start = instances.iter().position(|instance| !identities.get(&instance.definition).is_some_and(SchemaIdentity::transparent))
            .unwrap_or(instances.len().saturating_sub(1));
        &instances[start..]
    }

    fn interface_schema(&mut self, left: Option<&SchemaExpectation<SchemeType>>, right: Option<&SchemaExpectation<SchemeType>>, left_type: &SchemeType, right_type: &SchemeType) -> bool {
        if self.preserve_schema_context { return self.schema(left, right); }
        match (left_type.closed_ground_type(), right_type.closed_ground_type()) {
            (Some(left_type), Some(right_type)) if left_type == right_type => {
                let left = left.map(|schema| project_structural_schema(schema, &left_type, self.left_schemas));
                let right = right.map(|schema| project_structural_schema(schema, &right_type, self.right_schemas));
                self.schema(left.as_ref(), right.as_ref())
            }
            _ => self.schema(left, right),
        }
    }

    fn parameters(&mut self, left: &[crate::sema::schemes::SchemeParameter], right: &[crate::sema::schemes::SchemeParameter]) -> bool {
        left.len() == right.len() && left.iter().zip(right).all(|(left, right)| {
            left.name == right.name && left.defaulted == right.defaulted && left.rest == right.rest
                && self.interface_schema(left.schema_expectation.as_ref(), right.schema_expectation.as_ref(), &left.ty, &right.ty) && self.ty(&left.ty, &right.ty)
        })
    }

    fn monotype(&mut self, left: &CallableMonotype, right: &CallableMonotype) -> bool {
        self.parameters(left.params(), right.params()) && self.ty(left.return_type(), right.return_type())
            && self.interface_schema(left.return_schema(), right.return_schema(), left.return_type(), right.return_type())
    }

    fn effects(&self, left: &crate::sema::effects::EffectContract<SchemeEffectParameterId>, right: &crate::sema::effects::EffectContract<SchemeEffectParameterId>) -> bool {
        left.substitute(|id| self.effects.get(id).copied()
            .map(crate::sema::effects::EffectContract::variable).ok_or(())).is_ok_and(|left| &left == right)
    }

    fn contract(&mut self, left: &CheckedCallableContract, right: &CheckedCallableContract) -> bool {
        let mut equivalence = BoundEquivalence::with_memo(&left.schema_identities, &right.schema_identities,
            self.left_callables, self.right_callables, self.completed_callables.as_ref().map(Rc::clone));
        equivalence.preserve_schema_context = self.preserve_schema_context;
        equivalence.schema_content = self.schema_content;
        equivalence.active_callables = self.active_callables.clone();
        equivalence.scheme(&left.scheme, &right.scheme)
            && equivalence.effects(left.scheme.effects().contract(), right.scheme.effects().contract())
    }

    fn scheme_callable(&mut self, left: crate::sema::scheme_callable::SchemeCallableId,
        right: crate::sema::scheme_callable::SchemeCallableId) -> bool
    {
        use crate::sema::constraints::MAX_TYPE_DEPTH;
        let pair = (left, right);
        if self.active_callables.contains(&pair) || self.active_callables.len() >= MAX_TYPE_DEPTH { return false; }
        let key = (left, right, self.active_callables.len());
        if let Some(memo) = &self.completed_callables
            && let Some(&completed) = memo.borrow().completed.get(&key) { return completed; }
        let (Some(left_table), Some(right_table)) = (self.left_callables, self.right_callables) else { return false; };
        let (Ok(left), Ok(right)) = (left_table.relationship(left), right_table.relationship(right)) else { return false; };
        if left.targets().len() != right.targets().len() { return false; }
        let mut left_targets = left.targets().iter().collect::<Vec<_>>();
        let mut right_targets = right.targets().iter().collect::<Vec<_>>();
        left_targets.sort_by_key(|target| { let identity = target.target(); (identity.namespace, identity.name) });
        right_targets.sort_by_key(|target| { let identity = target.target(); (identity.namespace, identity.name) });
        if left_targets.windows(2).any(|pair| {
            let first = pair[0].target(); let second = pair[1].target();
            (first.namespace, first.name) == (second.namespace, second.name)
        }) || right_targets.windows(2).any(|pair| {
            let first = pair[0].target(); let second = pair[1].target();
            (first.namespace, first.name) == (second.namespace, second.name)
        }) {
            return false;
        }
        let memo = Rc::clone(self.completed_callables.get_or_insert_with(|| {
            Rc::new(RefCell::new(SchemeCallableComparisonMemo::default()))
        }));
        let mut nested = BoundEquivalence::with_memo(&left.canonical().schema_identities, &right.canonical().schema_identities,
            self.left_callables, self.right_callables, Some(Rc::clone(&memo)));
        nested.preserve_schema_context = self.preserve_schema_context;
        nested.schema_content = self.schema_content;
        nested.active_callables = self.active_callables.clone();
        nested.active_callables.insert(pair);
        #[cfg(test)]
        { memo.borrow_mut().expansions += 1; }
        let equivalent = nested.contract(left.canonical(), right.canonical())
            && left_targets.iter().zip(&right_targets).all(|(left, right)| {
                let left_target = left.target(); let right_target = right.target();
                left_target.namespace == right_target.namespace && left_target.name == right_target.name
                    && nested.contract(left.contract(), right.contract())
            });
        memo.borrow_mut().completed.insert(key, equivalent);
        equivalent
    }

    fn ground_type(&mut self, left: &crate::sema::types::Type, right: &crate::sema::types::Type) -> bool {
        use crate::sema::types::{ModuleExportType, Type};
        if !left.contains_scheme_callable() && !right.contains_scheme_callable() { return left == right; }
        match (left, right) {
            (Type::SchemeCallable(left), Type::SchemeCallable(right)) => self.scheme_callable(*left, *right),
            (Type::List(left), Type::List(right)) | (Type::Stream(left), Type::Stream(right))
            | (Type::Set(left), Type::Set(right)) | (Type::Optional(left), Type::Optional(right)) => self.ground_type(left, right),
            (Type::Map(left_key, left_value), Type::Map(right_key, right_value))
            | (Type::Result(left_key, left_value), Type::Result(right_key, right_value)) => {
                self.ground_type(left_key, right_key) && self.ground_type(left_value, right_value)
            }
            (Type::Record(left), Type::Record(right)) => left.len() == right.len() && left.iter()
                .all(|(name, left)| right.get(name).is_some_and(|right| self.ground_type(left, right))),
            (Type::Union(left), Type::Union(right)) => left.len() == right.len()
                && left.iter().zip(right).all(|(left, right)| self.ground_type(left, right)),
            (Type::Callable(left), Type::Callable(right)) => left.kind == right.kind
                && left.sig.effects == right.sig.effects
                && left.sig.params.len() == right.sig.params.len()
                && left.sig.params.iter().zip(&right.sig.params).all(|(left, right)| {
                    left.name == right.name && left.defaulted == right.defaulted && left.rest == right.rest
                        && self.ground_type(&left.ty, &right.ty)
                }) && self.ground_type(&left.sig.return_ty, &right.sig.return_ty),
            (Type::Module(left), Type::Module(right)) => left.exact == right.exact && left.exports.len() == right.exports.len()
                && left.exports.iter().all(|(name, left)| right.exports.get(name).is_some_and(|right| match (left, right) {
                    (ModuleExportType::Value { ty: left, optional: left_optional }, ModuleExportType::Value { ty: right, optional: right_optional }) => left_optional == right_optional && self.ground_type(left, right),
                    (ModuleExportType::Callable { kind: left_kind, sig: left, optional: left_optional }, ModuleExportType::Callable { kind: right_kind, sig: right, optional: right_optional }) => {
                        left_kind == right_kind && left_optional == right_optional && left.effects == right.effects
                            && left.params.len() == right.params.len() && left.params.iter().zip(&right.params).all(|(left, right)| {
                                left.name == right.name && left.defaulted == right.defaulted && left.rest == right.rest
                                    && self.ground_type(&left.ty, &right.ty)
                            }) && self.ground_type(&left.return_ty, &right.return_ty)
                    }
                    (ModuleExportType::GenericCallable { kind: left, optional: left_optional }, ModuleExportType::GenericCallable { kind: right, optional: right_optional }) => left == right && left_optional == right_optional,
                    _ => false,
                })),
            (Type::Validated(left), Type::Validated(right)) => left.validation() == right.validation() && self.ground_type(left.base(), right.base()),
            _ => false,
        }
    }

    fn ty(&mut self, left: &SchemeType, right: &SchemeType) -> bool {
        if let (Some(left), Some(right)) = (left.closed_ground_type(), right.closed_ground_type()) {
            return self.ground_type(&left, &right);
        }
        match (left, right) {
            (SchemeType::Ground(left), SchemeType::Ground(right)) => self.ground_type(left, right),
            (SchemeType::SchemeCallable(left), SchemeType::SchemeCallable(right)) => self.scheme_callable(*left, *right),
            (SchemeType::Parameter(left), SchemeType::Parameter(right)) => bind(&mut self.types, *left, *right),
            (SchemeType::Callable { kind: left_kind, monotype: left, effects: left_effects },
             SchemeType::Callable { kind: right_kind, monotype: right, effects: right_effects }) => {
                left_kind == right_kind && self.effects(left_effects, right_effects) && self.monotype(left, right)
            }
            (SchemeType::List(left), SchemeType::List(right))
            | (SchemeType::Stream(left), SchemeType::Stream(right))
            | (SchemeType::Set(left), SchemeType::Set(right))
            | (SchemeType::Optional(left), SchemeType::Optional(right)) => self.ty(left, right),
            (SchemeType::Map(left_key, left_value), SchemeType::Map(right_key, right_value))
            | (SchemeType::Result(left_key, left_value), SchemeType::Result(right_key, right_value)) => {
                self.ty(left_key, right_key) && self.ty(left_value, right_value)
            }
            (SchemeType::Record { fields: left, tail: left_tail }, SchemeType::Record { fields: right, tail: right_tail }) => {
                left.len() == right.len() && left.iter().all(|(name, left)| right.get(name).is_some_and(|right| self.ty(left, right)))
                    && match (left_tail, right_tail) {
                        (SchemeRowTail::Closed, SchemeRowTail::Closed) => true,
                        (SchemeRowTail::Parameter(left), SchemeRowTail::Parameter(right)) => bind(&mut self.rows, *left, *right),
                        _ => false,
                    }
            }
            (SchemeType::Union(left), SchemeType::Union(right)) => left.len() == right.len()
                && left.iter().zip(right).all(|(left, right)| self.ty(left, right)),
            (SchemeType::Validated(left_validation, left), SchemeType::Validated(right_validation, right)) => {
                left_validation == right_validation && self.ty(left, right)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::check::{CheckOptions, Checker};
    use crate::sema::schemes::{SchemeParameter, SchemeRowParameter};
    use crate::sema::types::Type;
    use crate::source::SourceId;
    use crate::symbol::Name;
    use crate::syntax::parser::Parser;
    use std::collections::BTreeSet;

    fn identity(owner: &SymbolOwner, binder: u32, result: Option<Type>) -> CheckedCallableContract {
        owner.with_current(|| {
            let binder = SchemeTypeParameterId(binder);
            CheckedCallableContract {
                scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Pure, vec![binder], Vec::new(),
                    vec![SchemeParameter { name: Name::intern("value"), ty: SchemeType::Parameter(binder),
                        schema_expectation: None, defaulted: false, rest: false }],
                    result.map_or(SchemeType::Parameter(binder), SchemeType::Ground), None, false, None, false).unwrap()),
                symbol_owner: owner.clone(),
                schema_identities: Default::default(),
                scheme_callables: None,
            }
        })
    }

    fn root_schema_contract(source: &str) -> CheckedCallableContract {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        parsed.arena.symbol_owner().with_current(|| checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str() == "describe").unwrap().callable_contract().unwrap())
    }

    #[test]
    fn prepared_cache_oracle_compares_resolved_contract_names() {
        let preserved = "pure describe(cache_oracle_sample: Int) -> Int { cache_oracle_sample }";
        let renamed = "pure describe(cache_oracle_other: Int) -> Int { cache_oracle_other }";
        let first = root_schema_contract(preserved);
        let independent = root_schema_contract(preserved);
        let other = root_schema_contract(renamed);

        assert!(!first.symbol_owner.same_owner(&independent.symbol_owner));
        assert!(first.to_string().contains("cache_oracle_sample"));
        assert!(other.to_string().contains("cache_oracle_other"));
        assert_eq!(first, independent);
        assert!(first.matches_prepared_cache_oracle(&first.clone()));
        assert!(first.matches_prepared_cache_oracle(&independent));
        assert!(!first.matches_prepared_cache_oracle(&other));
    }

    #[test]
    fn generic_record_formatting_contract_is_reflexive() {
        let source = r#"pure describe(count) -> Str {
  if count.high == 0 { f"{count.low}" } else {
    let tail = f"{count.low}"
    f"{count.high}" + "000000000".byte_slice(tail.byte_len()) + tail
  }
}
"#;
        let first = root_schema_contract(source);
        let second = root_schema_contract(source);
        assert!(first.equivalent_to(&second), "{first}\n{second}");
    }

    #[test]
    fn structural_interface_aliases_preserve_known_ground_contracts() {
        let declared = root_schema_contract("type Pieces = {texts: List[Str], kinds: List[Int]}\npure describe() -> Pieces { {texts: [\"a\"], kinds: [0]} }\n");
        let inferred = root_schema_contract("type Pieces = {texts: List[Str], kinds: List[Int]}\npure describe() { {texts: [\"a\"], kinds: [0]} }\n");
        let before = declared.to_string();
        assert!(declared.equivalent_to(&inferred));
        assert!(declared.is_instance_of(&inferred).unwrap());
        assert!(inferred.equivalent_to(&declared));
        assert_eq!(declared.to_string(), before);
        assert!(before.contains("schema Pieces[]"));
        let named = root_schema_contract("type Entry = {value: Int}\npure describe(value: Entry) -> Int { value.value }\n");
        let structural = root_schema_contract("type Other = {value: Int}\npure describe(value: Other) -> Int { value.value }\n");
        assert!(named.equivalent_to(&structural));
    }

    #[test]
    fn structural_interface_projection_retains_semantic_obligations() {
        for (declarations, annotated, inferred) in [
            ("type Count = {value: UInt}\n", "pure describe(value: Int) -> Count { {value} }\n", "pure describe(value: Int) { {value} }\n"),
            ("", "pure describe() -> Result[Int] { 1 }\n", "pure describe() { 1 }\n"),
            ("nominal type Entry = {value: Int}\n", "pure describe() -> Entry { Entry(value: 1) }\n", "pure describe() { {value: 1} }\n"),
            ("type Entry = {value: Int = 1}\n", "pure describe() -> Entry { {value: 1} }\n", "pure describe() { {value: 1} }\n"),
            ("type Entry[T] = {value: Int}\n", "pure describe() -> Entry[Int] { {value: 1} }\n", "pure describe() { {value: 1} }\n"),
            ("type Inner = {value: Int = 1}\ntype Entry = {inner: Inner}\n", "pure describe() -> Entry { {inner: {value: 1}} }\n", "pure describe() { {inner: {value: 1}} }\n"),
        ] {
            let annotated = root_schema_contract(&format!("{declarations}{annotated}"));
            let inferred = root_schema_contract(&format!("{declarations}{inferred}"));
            assert!(!annotated.equivalent_to(&inferred));
            assert!(!annotated.is_instance_of(&inferred).unwrap_or(false));
        }
        let annotated = root_schema_contract("type Entry = {value: Int}\npure describe(value: Entry) -> Int { 1 }\n");
        let erased = root_schema_contract("pure describe(value) -> Int { 1 }\n");
        assert!(!annotated.is_instance_of(&erased).unwrap_or(false));
    }

    #[test]
    fn wire_enum_interfaces_project_only_exact_ground_families() {
        let declarations = "enum State: Str { Ready = \"ready\" }\nenum Other: Str { OtherReady = \"ready\" }\ntype Info = {state: State, count: Int}\n";
        let original = root_schema_contract(&format!("{declarations}pure describe() -> Info {{ {{state: Ready, count: 1}} }}\n"));
        let inferred = root_schema_contract(&format!("{declarations}pure describe() {{ {{state: Ready, count: 1}} }}\n"));
        let other = root_schema_contract(&format!("{declarations}pure describe() {{ {{state: OtherReady, count: 1}} }}\n"));
        assert!(original.equivalent_to(&inferred));
        assert!(original.is_instance_of(&inferred).unwrap());
        assert!(!original.equivalent_to(&other));
        assert!(!original.is_instance_of(&other).unwrap_or(false));
    }

    #[test]
    fn result_return_instance_preserves_existing_callable_error_compatibility() {
        let declarations = "error Failure = Bad\nerror Other = Wrong\n";
        let original = root_schema_contract(&format!("{declarations}pure describe(ok: Bool) -> Result[Str] {{ guard ok else {{ return Err(Failure.Bad(\"bad\")) }}; \"yes\" }}\n"));
        let inferred = root_schema_contract(&format!("{declarations}pure describe(ok: Bool) {{ guard ok else {{ return Err(Failure.Bad(\"bad\")) }}; \"yes\" }}\n"));
        assert!(original.is_instance_of(&inferred).unwrap());
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let binder = SchemeTypeParameterId(7);
            let original = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Ground(Type::Str))],
                SchemeType::Result(Box::new(SchemeType::Ground(Type::Str)), Box::new(SchemeType::Ground(Type::Error))),
                Vec::new(), Vec::new(), Some(Vec::new()));
            let inferred = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Parameter(binder))],
                SchemeType::Result(Box::new(SchemeType::Parameter(binder)), Box::new(SchemeType::Ground(Type::ErrorVariant {
                    family: Name::intern("Failure"), variant: Name::intern("Bad"),
                }))), vec![binder], Vec::new(), Some(Vec::new()));
            assert!(inferred.is_generic());
            assert!(original.is_instance_of(&inferred).unwrap());
            let narrow = Type::Result(Box::new(Type::Str), Box::new(Type::ErrorVariant {
                family: Name::intern("Failure"), variant: Name::intern("Bad"),
            }));
            let original_identity = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Ground(narrow))],
                SchemeType::Result(Box::new(SchemeType::Ground(Type::Str)), Box::new(SchemeType::Ground(Type::Error))),
                Vec::new(), Vec::new(), Some(Vec::new()));
            let generic_identity = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Parameter(binder))], SchemeType::Parameter(binder),
                vec![binder], Vec::new(), Some(Vec::new()));
            assert!(original_identity.is_instance_of(&generic_identity).unwrap());
            let error = SchemeTypeParameterId(8);
            let unresolved = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Parameter(binder))],
                SchemeType::Result(Box::new(SchemeType::Parameter(binder)), Box::new(SchemeType::Parameter(error))),
                vec![binder, error], Vec::new(), Some(Vec::new()));
            assert_eq!(original.is_instance_of(&unresolved), Err(ContractComparisonError::UnresolvedInstance));
        });
    }

    #[test]
    fn result_error_compatibility_retains_bare_errors_families_and_wrapping() {
        let declarations = "error Failure = Bad\nerror Other = Wrong\n";
        for (original, candidate) in [
            ("pure describe() -> Error { Failure.Bad(\"bad\") }\n", "pure describe() { Failure.Bad(\"bad\") }\n"),
            ("pure describe(ok: Bool) -> Result[Str, Failure] { guard ok else { return Err(Failure.Bad(\"bad\")) }; \"yes\" }\n", "pure describe(ok: Bool) { guard ok else { return Err(Other.Wrong(\"bad\")) }; \"yes\" }\n"),
            ("pure describe(ok: Bool) -> Result[Any] { guard ok else { return Err(Failure.Bad(\"bad\")) }; \"yes\" }\n", "pure describe(ok: Bool) { guard ok else { return Err(Failure.Bad(\"bad\")) }; \"yes\" }\n"),
            ("pure describe() -> Result[Str] { \"yes\" }\n", "pure describe() { \"yes\" }\n"),
        ] {
            let original = root_schema_contract(&format!("{declarations}{original}"));
            let candidate = root_schema_contract(&format!("{declarations}{candidate}"));
            assert!(!original.is_instance_of(&candidate).unwrap_or(false));
        }
    }

    #[test]
    fn wire_enum_projection_retains_other_schema_obligations() {
        for (declarations, original, candidate) in [
            ("enum State { Ready }\ntype Info = {state: State}\n", "pure describe() -> Info { {state: Ready} }\n", "pure describe() { {state: Ready} }\n"),
            ("enum State: Str { Ready = \"ready\" }\ntype Info = {state: State, count: UInt}\n", "pure describe(count: Int) -> Info { {state: Ready, count} }\n", "pure describe(count: Int) { {state: Ready, count} }\n"),
            ("enum State: Str { Ready = \"ready\" }\ntype Info = {state: State, count: Int = 1}\n", "pure describe() -> Info { {state: Ready, count: 1} }\n", "pure describe() { {state: Ready, count: 1} }\n"),
            ("enum State: Str { Ready = \"ready\" }\ntype Info[T] = {state: State}\n", "pure describe() -> Info[Int] { {state: Ready} }\n", "pure describe() { {state: Ready} }\n"),
            ("enum State: Str { Ready = \"ready\" }\nnominal type Info = {state: State}\n", "pure describe() -> Info { Info(state: Ready) }\n", "pure describe() { {state: Ready} }\n"),
        ] {
            let original = root_schema_contract(&format!("{declarations}{original}"));
            let candidate = root_schema_contract(&format!("{declarations}{candidate}"));
            assert!(!original.equivalent_to(&candidate));
            assert!(!original.is_instance_of(&candidate).unwrap_or(false));
        }
    }

    #[test]
    fn structural_return_interfaces_preserve_ground_shape_across_constructors() {
        let declarations = "type Disk = { mount: Str, used: Int }\ntype Other = { mount: Str, used: Int }\n";
        let original = root_schema_contract(&format!("{declarations}proc describe(mount: Str) -> Result[Disk] {{ Disk(mount: mount, used: mount.byte_len()) }}\n"));
        let inferred = root_schema_contract(&format!("{declarations}proc describe(mount: Str) {{ Disk(mount: mount, used: mount.byte_len()) }}\n"));
        assert!(original.equivalent_to(&inferred));
        for body in ["Other(mount: mount, used: mount.byte_len())", "{ mount: mount, used: mount.byte_len() }"] {
            let changed = root_schema_contract(&format!("{declarations}proc describe(mount: Str) {{ {body} }}\n"));
            assert!(original.equivalent_to(&changed), "{body}");
        }
    }

    #[test]
    fn structural_return_interfaces_preserve_ground_shape_across_all_returns() {
        let declarations = "type Disk = { mount: Str, used: Int }\ntype Other = { mount: Str, used: Int }\n";
        for body in [
            "let result = Disk(mount: mount, used: 7); result",
            "if mount == \"early\" { return Disk(mount: mount, used: 7) }; Disk(mount: mount, used: 9)",
            "if mount == \"early\" { let result = Disk(mount: mount, used: 7); result } else { Disk(mount: mount, used: 9) }",
            "match mount { \"early\" => Disk(mount: mount, used: 7); else => Disk(mount: mount, used: 9) }",
        ] {
            let original = root_schema_contract(&format!("{declarations}proc describe(mount: Str) -> Result[Disk] {{ {body} }}\n"));
            let inferred = root_schema_contract(&format!("{declarations}proc describe(mount: Str) {{ {body} }}\n"));
            assert!(original.equivalent_to(&inferred), "{body}");
        }
        let original = root_schema_contract(&format!("{declarations}proc describe(mount: Str) -> Result[Disk] {{ Disk(mount: mount, used: 7) }}\n"));
        for body in [
            "if mount == \"early\" { return Other(mount: mount, used: 7) }; Disk(mount: mount, used: 9)",
            "if mount == \"early\" { Disk(mount: mount, used: 7) } else { Other(mount: mount, used: 9) }",
            "if mount == \"early\" { Disk(mount: mount, used: 7) } else { { mount: mount, used: 9 } }",
            "var result = Disk(mount: mount, used: 7); result = Other(mount: mount, used: 9); let alias = result; alias",
        ] {
            let inferred = root_schema_contract(&format!("{declarations}proc describe(mount: Str) {{ {body} }}\n"));
            assert!(original.equivalent_to(&inferred), "{body}");
        }
    }

    #[test]
    fn checked_callable_value_contract_distinguishes_calls_from_references() {
        let source = "pure integer(value: Int) -> Int { value }\nlet action = integer\nlet number = integer(1)\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let reference = source.find("= integer\n").unwrap() + 2;
        let reference = crate::source::Span::new(SourceId::new(0), reference, reference + "integer".len());
        let invocation = source.find("integer(1)").unwrap();
        let invocation = crate::source::Span::new(SourceId::new(0), invocation, invocation + "integer(1)".len());
        assert!(checked.callable_value_contract_at(reference).is_some());
        assert!(checked.callable_value_contract_at(invocation).is_none());
        assert!(checked.callable_contract_at(invocation).is_some());
    }

    #[test]
    fn checked_callable_value_contract_does_not_replace_factory_result_with_callee() {
        let source = "type Callback = pure(value: Int) -> Int\npure integer(value: Int) -> Int { value }\npure factory() -> Callback { integer }\nlet action = factory()\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let invocation = source.rfind("factory()").unwrap();
        let invocation = crate::source::Span::new(SourceId::new(0), invocation, invocation + "factory()".len());
        assert!(matches!(checked.expr_types.get(&invocation), Some(Type::Callable(_))));
        assert!(checked.callable_value_contract_at(invocation).is_none());
        assert!(checked.callable_contract_at(invocation).is_some());
    }

    #[test]
    fn checked_callable_value_contract_preserves_generic_references_without_tagging_results() {
        let source = "pure identity(value) { value }\nlet action = identity\nlet number = identity(1)\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let reference = source.find("= identity\n").unwrap() + 2;
        let reference = crate::source::Span::new(SourceId::new(0), reference, reference + "identity".len());
        let invocation = source.find("identity(1)").unwrap();
        let invocation = crate::source::Span::new(SourceId::new(0), invocation, invocation + "identity(1)".len());
        assert!(checked.callable_value_contract_at(reference).unwrap().is_generic());
        assert!(checked.callable_value_contract_at(invocation).is_none());
        assert!(checked.callable_contract_at(invocation).unwrap().is_generic());
    }

    #[test]
    fn checked_callable_contract_accessors_preserve_returned_relationship_context() {
        let source = "pure identity(value) { value }\npure factory() { let forwarded = identity; forwarded }\nlet saved = factory\nlet result = factory()\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let reference = source.find("= factory\n").unwrap() + 2;
        let reference = crate::source::Span::new(SourceId::new(0), reference, reference + "factory".len());
        let invocation = source.find("= factory()").unwrap() + 2;
        let invocation = crate::source::Span::new(SourceId::new(0), invocation, invocation + "factory()".len());
        let value_contract = checked.callable_value_contract_at(reference).unwrap();
        let call_contract = checked.callable_contract_at(invocation).unwrap();
        assert!(value_contract.equivalent_to(&call_contract));
        assert!(value_contract.to_string().contains("identity: forall T0. pure(value: T0) -> T0 effects=unknown"));
        assert!(checked.callable_value_contract_at(invocation).is_none());
    }

    #[test]
    fn generic_factory_retains_a_nested_callable_relationship() {
        let source = "pure identity(value) { value }\npure factory(marker) { let _ = marker; let forwarded = identity; forwarded }\nlet saved = factory\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let start = source.rfind("factory").unwrap();
        let reference = crate::source::Span::new(SourceId::new(0), start, start + "factory".len());
        let contract = checked.callable_value_contract_at(reference).expect("the factory value keeps its selected callable contract");
        assert!(contract.is_generic());
        assert!(contract.to_string().contains("identity: forall T0. pure(value: T0) -> T0 effects=unknown"));
    }

    #[test]
    fn nested_factory_equivalence_reuses_completed_relationship_pairs() {
        const FACTORIES: usize = 14;
        let mut source = String::from("pure identity(value) { value }\n");
        for index in 0..FACTORIES {
            let target = if index == 0 { "identity".to_owned() } else { format!("factory{}", index - 1) };
            source.push_str(&format!(
                "pure factory{index}(marker) {{ let _ = marker; let forwarded = {target}; forwarded }}\n"
            ));
        }
        source.push_str(
            "pure first(marker) { let _ = marker; let forwarded = factory13; forwarded }\npure second(marker) { let _ = marker; let forwarded = factory13; forwarded }\nlet operations = [first, second]\n"
        );

        fn checked_factory(source: &str) -> (CheckedCallableContract, Type) {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source,
                CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let (&definition, _) = checked.checked_declarations.functions.iter()
                .find(|(_, declaration)| declaration.name.as_str() == "factory13").unwrap();
            let contract = checked.callable_declaration_contract(definition).unwrap();
            let list = parsed.arena.arena.source_rows().expr_ids(SourceId::new(0)).find(|&expression| {
                matches!(parsed.arena.arena.expr_kind(expression), crate::syntax::arena::ArenaExprKind::List(_))
            }).unwrap();
            (contract, checked.expr_types[&parsed.arena.arena.expr_span(list)].clone())
        }

        let (left, left_family) = checked_factory(&source);
        let (right, right_family) = checked_factory(&source);
        let mut equivalence = BoundEquivalence::new(&left.schema_identities, &right.schema_identities,
            left.scheme_callables.as_deref(), right.scheme_callables.as_deref());
        assert!(equivalence.scheme(&left.scheme, &right.scheme));
        assert!(equivalence.effects(left.scheme.effects().contract(), right.scheme.effects().contract()));
        let expansions = equivalence.completed_callables.as_ref().unwrap().borrow().expansions;
        assert!(expansions > 0, "the checked factory chain has relationship pairs to compare");
        assert!(expansions <= FACTORIES,
            "expanded {} completed relationship pairs for {FACTORIES} nested factories",
            expansions);

        let mut family_equivalence = BoundEquivalence::new(&left.schema_identities, &right.schema_identities,
            left.scheme_callables.as_deref(), right.scheme_callables.as_deref());
        assert!(family_equivalence.ground_type(&left_family, &right_family));
        let family_expansions = family_equivalence.completed_callables.as_ref().unwrap().borrow().expansions;
        assert!(family_expansions > 0, "the two-target family has nested relationship pairs to compare");
        assert!(family_expansions <= FACTORIES + 2,
            "expanded {} completed relationship pairs for a two-target family over {FACTORIES} nested factories",
            family_expansions);
    }

    #[test]
    fn nested_callable_rendering_labels_shared_relationships_once() {
        const FACTORIES: usize = 8;
        let mut source = String::from("pure identity(value) { value }\n");
        for index in 0..FACTORIES {
            let target = if index == 0 { "identity".to_owned() } else { format!("factory{}", index - 1) };
            source.push_str(&format!(
                "pure factory{index}(marker) {{ let _ = marker; let forwarded = {target}; forwarded }}\n"
            ));
        }
        source.push_str(
            "pure first(marker) { let _ = marker; let forwarded = factory7; forwarded }\npure second(marker) { let _ = marker; let forwarded = factory7; forwarded }\npure expose() { [first, second] }\n"
        );

        fn render(source: &str) -> String {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source,
                CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let (&definition, _) = checked.checked_declarations.functions.iter()
                .find(|(_, declaration)| declaration.name.as_str() == "expose").unwrap();
            checked.callable_declaration_contract(definition).unwrap().to_string()
        }

        let rendered = render(&source);
        assert_eq!(rendered, render(&source));
        for name in std::iter::once("identity".to_owned())
            .chain((0..FACTORIES).map(|index| format!("factory{index}")))
            .chain(["first".to_owned(), "second".to_owned()])
        {
            assert_eq!(rendered.matches(&format!("{name}: ")).count(), 1, "{name}: {rendered}");
        }
        let definitions = (0..32)
            .map(|label| rendered.matches(&format!("callable#{label}{{")).count())
            .sum::<usize>();
        assert!(definitions >= FACTORIES, "{rendered}");
        assert!(definitions < rendered.matches("callable#").count(), "the shared family renders a reference: {rendered}");
        for label in 0..definitions {
            assert_eq!(rendered.matches(&format!("callable#{label}{{")).count(), 1, "{rendered}");
        }
    }

    #[test]
    fn inferred_declaration_contract_can_return_a_generic_callable_relationship() {
        let source = "pure identity(value) { value }\npure get_identity() { let action = identity; action }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let (&declaration_id, declaration) = checked.checked_declarations.functions.iter()
            .find(|(_, declaration)| declaration.name.as_str() == "get_identity").unwrap();
        let contract = declaration.callable_contract().unwrap();
        let contextual = checked.callable_declaration_contract(declaration_id).unwrap();
        let SchemeType::SchemeCallable(relationship) = contract.scheme().return_type() else {
            panic!("the inferred declaration retains its generic callable relationship: {:?}", contract.scheme().return_type());
        };
        let relationship = checked.scheme_callables.get(*relationship).unwrap();
        assert_eq!(relationship.targets().len(), 1);
        assert_eq!(relationship.targets()[0].contract().to_string(), "forall T0. pure(value: T0) -> T0 effects=unknown");
        assert!(!contract.equivalent_to(&contextual));
        assert!(contextual.equivalent_to(&contextual));
        assert!(contextual.to_string().contains("identity: forall T0. pure(value: T0) -> T0 effects=unknown"));
    }

    fn returned_scheme_callable(owner: &SymbolOwner, namespace: &str, target_contract: CheckedCallableContract) -> CheckedCallableContract {
        let (table, relationship) = owner.with_current(|| {
            let target = super::super::CheckedFunctionTarget {
                definition: crate::syntax::arena::FunctionDefId::from_index(0),
                namespace: Some(Name::intern(namespace)),
                name: Name::intern("identity"),
            };
            let mut table = crate::sema::scheme_callable::SchemeCallableTable::default();
            let id = table.insert(vec![(target, target_contract)]).unwrap();
            (table, id)
        });
        owner.with_current(|| CheckedCallableContract {
            scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Pure, Vec::new(), Vec::new(), Vec::new(),
                SchemeType::SchemeCallable(relationship), None, false, None, false).unwrap()),
            symbol_owner: owner.clone(),
            schema_identities: Default::default(),
            scheme_callables: Some(Arc::new(table)),
        })
    }

    #[test]
    fn checked_callable_contract_compares_scoped_callable_relationships() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let left = returned_scheme_callable(&owner, "model", identity(&owner, 7, None));
            let renamed = returned_scheme_callable(&owner, "model", identity(&owner, 91, None));
            assert!(matches!((left.scheme.return_type(), renamed.scheme.return_type()),
                (SchemeType::SchemeCallable(left), SchemeType::SchemeCallable(right)) if left != right));
            assert!(left.equivalent_to(&renamed));
            assert_eq!(left.to_string(), renamed.to_string());

            let integer = CheckedCallableContract {
                scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Pure, Vec::new(), Vec::new(),
                    vec![SchemeParameter { name: Name::intern("value"), ty: SchemeType::Ground(Type::Int),
                        schema_expectation: None, defaulted: false, rest: false }],
                    SchemeType::Ground(Type::Int), None, false, None, false).unwrap()),
                symbol_owner: owner.clone(), schema_identities: Default::default(), scheme_callables: None,
            };
            let changed_domain = returned_scheme_callable(&owner, "model", integer);
            assert!(!left.equivalent_to(&changed_domain));
            assert_eq!(left.is_instance_of(&changed_domain), Ok(false));

            let binder = SchemeTypeParameterId(91);
            let effectful = CheckedCallableContract {
                scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Proc, vec![binder], Vec::new(),
                    vec![SchemeParameter { name: Name::intern("value"), ty: SchemeType::Parameter(binder),
                        schema_expectation: None, defaulted: false, rest: false }],
                    SchemeType::Parameter(binder), None, false, Some(vec![crate::syntax::node::Effect::Fs]), false).unwrap()),
                symbol_owner: owner.clone(), schema_identities: Default::default(), scheme_callables: None,
            };
            let changed_effect = returned_scheme_callable(&owner, "model", effectful);
            assert!(!left.equivalent_to(&changed_effect));
            assert_eq!(left.is_instance_of(&changed_effect), Ok(false));
            assert!(!left.equivalent_to(&returned_scheme_callable(&owner, "other", identity(&owner, 91, None))));
        });
    }

    #[test]
    fn checked_callable_contract_distinguishes_independently_parsed_schema_names() {
        let first = root_schema_contract("type First[T] = {label: Str}\npure describe(value: First[Int]) -> Str { value.label }\n");
        let second = root_schema_contract("type Second[T] = {label: Str}\npure describe(value: Second[Int]) -> Str { value.label }\n");
        assert!(!first.equivalent_to(&second));
        assert_ne!(first.to_string(), second.to_string());
        assert!(first.source_annotation().is_none());
        assert!(second.source_annotation().is_none());
    }

    #[test]
    fn checked_callable_contract_preserves_schema_identity_when_arena_indices_shift() {
        let first = root_schema_contract("type Entry[T] = {label: Str}\npure describe(value: Entry[Int]) -> Str { value.label }\n");
        let shifted = root_schema_contract("type Unrelated = Int\ntype Entry[T] = {label: Str}\npure describe(value: Entry[Int]) -> Str { value.label }\n");
        assert!(first.equivalent_to(&shifted));
        assert_eq!(first.to_string(), shifted.to_string());
        assert!(first.join_effects(&shifted).unwrap().equivalent_to(&first));
    }

    #[test]
    fn checked_callable_contract_projects_empty_schema_contexts_without_mutating_them() {
        let checked = root_schema_contract("pure describe(value: List[Int]) -> Int { value.len() }\n");
        let context = checked.scheme.params()[0].schema_expectation.clone();
        assert!(context.is_some());
        let absent = CheckedCallableContract {
            scheme: Arc::new(TypeScheme::new(checked.scheme.kind(), Vec::new(), Vec::new(),
                checked.scheme.params().iter().cloned().map(|mut parameter| {
                    parameter.schema_expectation = None;
                    parameter
                }).collect(), checked.scheme.return_type().clone(), None, checked.scheme.explicit_return(),
                checked.scheme.effects().concrete().unwrap(), checked.scheme.inferred_effects()).unwrap()),
            symbol_owner: checked.symbol_owner.clone(),
            schema_identities: Arc::clone(&checked.schema_identities),
            scheme_callables: None,
        };
        assert_eq!(checked.source_annotation().as_deref(), Some("pure(value: List[Int]) -> Int"));
        assert!(checked.equivalent_to(&absent));
        assert_eq!(checked.scheme.params()[0].schema_expectation, context);
    }

    fn imported_schema_contract(key: &str, namespace: &str) -> CheckedCallableContract {
        imported_schema_contract_with_prefix(key, namespace, "")
    }

    fn imported_schema_contract_with_prefix(key: &str, namespace: &str, prefix: &str) -> CheckedCallableContract {
        use crate::syntax::arena::ArenaProgramBuilder;
        let source = format!("{prefix}use shared as api\n");
        let module_source = "##! Schema module.\n## A phantom schema.\nexport type Entry[T] = {label: Str}\n## Reads its label.\nexport pure describe(value: Entry[Int]) -> Str { value.label }\n";
        let mut builder = ArenaProgramBuilder::with_token_capacity(128);
        let root = Parser::parse_source_into_arena_builder(SourceId::new(0), &source, &mut builder);
        let module = Parser::parse_source_into_arena_builder(SourceId::new(1), module_source, &mut builder);
        assert!(root.diagnostics.is_empty(), "{:?}", root.diagnostics);
        assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
        let name = builder.symbol_owner().intern(namespace);
        builder.push_arena_module(key.to_owned(), name, module.source_id(), module.statements);
        let (use_id, _, _) = builder.statement_ids(root.statements).iter()
            .find_map(|statement| builder.use_stmt_for_statement(*statement)).unwrap();
        builder.set_use_resolved(use_id, Arc::from(key));
        let program = builder.finish_with_statements(root.statements);
        let checked = Checker::check_arena_with_options(&program, &source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        program.symbol_owner().with_current(|| checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str() == "describe").unwrap().callable_contract().unwrap())
    }

    fn dynamic_root_schema_contract(key: &str) -> CheckedCallableContract {
        let source = "type Entry[T] = {label: Str}\npure describe(value: Entry[Int]) -> Str { value.label }\n";
        let mut parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.arena.root_nominal_namespace = Some(parsed.arena.symbol_owner().intern(key));
        let checked = Checker::check_arena_with_options(&parsed.arena, source,
            CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        parsed.arena.symbol_owner().with_current(|| checked.checked_declarations.functions.values()
            .find(|declaration| declaration.name.as_str() == "describe").unwrap().callable_contract().unwrap())
    }

    #[test]
    fn checked_callable_contract_anchors_dynamic_root_schema_identity() {
        let imported = imported_schema_contract("/library/first.xsh", "shared");
        let dynamic = dynamic_root_schema_contract("/library/first.xsh");
        let other = dynamic_root_schema_contract("/library/second.xsh");
        assert_eq!(imported.is_instance_of(&dynamic), Ok(true));
        assert_eq!(imported.is_instance_of(&other), Ok(false));
    }

    #[test]
    fn checked_callable_contract_anchors_imported_schemas_to_canonical_module_keys() {
        let first = imported_schema_contract("/library/first.xsh", "shared");
        let second = imported_schema_contract("/library/second.xsh", "shared");
        let renamed = imported_schema_contract("/library/first.xsh", "renamed");
        assert!(!first.equivalent_to(&second));
        assert_ne!(first.to_string(), second.to_string());
        assert!(first.equivalent_to(&renamed));
        assert_eq!(first.to_string(), renamed.to_string());
    }

    #[test]
    fn checked_callable_contract_preserves_exact_mapped_conversion_requirements() {
        use crate::sema::schemes::{CallableScheme, ValueConversion, ValueConversionSet};
        let owner = SymbolOwner::new();
        let constrained = |binder, conversion| {
            let mut contract = identity(&owner, binder, None);
            let original = contract.scheme.callable();
            let mut requirements = original.requirements().clone();
            if let Some(conversion) = conversion {
                let mut conversions = ValueConversionSet::default();
                conversions.insert(conversion);
                requirements.conversion_parameters.insert(SchemeTypeParameterId(binder), conversions);
            }
            let callable = CallableScheme::new(original.type_parameters().to_vec(), original.row_parameters().to_vec(), original.params().to_vec(), original.return_type().clone(), original.return_schema().cloned(), original.explicit_return(), requirements).unwrap();
            contract.scheme = Arc::new(TypeScheme::with_callable(contract.scheme.kind(), Arc::new(callable), contract.scheme.effects().clone(), false).unwrap());
            contract
        };
        let display = constrained(7, Some(ValueConversion::Display));
        let renamed = constrained(91, Some(ValueConversion::Display));
        assert!(display.equivalent_to(&renamed));
        assert!(display.to_string().contains("convert(T0, [Display])"));
        assert_eq!(display.to_string(), renamed.to_string());
        let callables = crate::sema::scheme_callable::SchemeCallableTable::default();
        let correspondence = display.binder_correspondence(&renamed, &callables).unwrap();
        assert_eq!(correspondence.types().get(&SchemeTypeParameterId(7)), Some(&SchemeTypeParameterId(91)));
        for changed in [constrained(91, Some(ValueConversion::Argv)), constrained(91, None)] {
            assert!(!display.equivalent_to(&changed));
            assert_ne!(display.to_string(), changed.to_string());
            assert!(display.binder_correspondence(&changed, &callables).is_none());
        }
        let rendered = ValueConversion::ALL.into_iter().map(|conversion| constrained(7, Some(conversion)).to_string())
            .chain(std::iter::once(constrained(7, None).to_string())).collect::<BTreeSet<_>>();
        assert_eq!(rendered.len(), ValueConversion::ALL.len() + 1);
    }

    #[test]
    fn checked_callable_contract_displays_published_method_family_bounds() {
        use xsh_registry::signature::MethodFamilyId;
        for (expression, constant, family) in [("values.len()", "0", MethodFamilyId::Length), ("values.is_empty()", "false", MethodFamilyId::Emptiness)] {
            let source = format!("pure describe(values) {{ {expression} }}\n");
            let constrained = root_schema_contract(&source);
            assert_eq!(constrained.scheme().callable().requirements().methods.len(), 1);
            assert_eq!(constrained.scheme().callable().requirements().methods[0].kind, crate::sema::schemes::MethodRequirementKind::Family(family));
            let renamed = root_schema_contract(&format!("pure unrelated(value) {{ [value] }}\n{source}"));
            let unbounded = root_schema_contract(&format!("pure describe(values) {{ let _ = values; {constant} }}\n"));
            assert!(constrained.equivalent_to(&renamed));
            assert_eq!(constrained.to_string(), renamed.to_string());
            assert!(!constrained.equivalent_to(&unbounded));
            assert_ne!(constrained.to_string(), unbounded.to_string());
            assert!(constrained.to_string().contains(&format!("method-family({family:?}, receiver=T0, args=[])")));
        }
        let write = root_schema_contract(r#"proc describe(value) { p"unused".write(value) }"#);
        assert_eq!(write.scheme().callable().requirements().methods.len(), 1);
        let method = &write.scheme().callable().requirements().methods[0];
        assert_eq!(method.kind, crate::sema::schemes::MethodRequirementKind::Family(MethodFamilyId::PathWrite));
        assert_eq!(method.argument_slots, vec![0]);
        assert!(write.to_string().contains("method-family(PathWrite, receiver=Path, args=[0: T0])"));
    }

    #[test]
    fn checked_callable_contract_preserves_binder_relations_and_nominal_identities() {
        let owner = SymbolOwner::new();
        let left = identity(&owner, 7, None);
        let right = identity(&owner, 91, None);
        assert!(left.equivalent_to(&right));
        assert_eq!(left.to_string(), right.to_string());
        assert_eq!(left.kind(), crate::sema::types::CallableKind::Pure);
        assert!(left.is_generic());
        assert!(left.source_annotation().is_none());
        assert!(!left.equivalent_to(&identity(&owner, 91, Some(Type::Int))));
        owner.with_current(|| {
            let first = identity(&owner, 7, Some(Type::Tag(Name::intern("ContractFirstNominal"))));
            let second = identity(&owner, 7, Some(Type::Tag(Name::intern("ContractSecondNominal"))));
            assert!(!first.equivalent_to(&second));
            assert_ne!(first.to_string(), second.to_string());
        });
    }

    #[test]
    fn checked_callable_contract_retains_iteration_relationships_from_callback_results() {
        let first = root_schema_contract("pure describe(factory) { [value for value in factory()] }\n");
        let renamed = root_schema_contract("pure unrelated(value) { value }\npure describe(factory) { [item for item in factory()] }\n");
        assert!(first.to_string().contains("iterable("), "{first}");
        assert_eq!(first.to_string(), renamed.to_string());
        assert!(first.equivalent_to(&renamed));
    }

    #[test]
    fn checked_callable_contract_retains_pipeline_policy_across_binder_renaming() {
        let pipeline = root_schema_contract("pure describe(values) { values |> collect }\n");
        let shifted = root_schema_contract("pure unrelated(value) { value }\npure describe(values) { values |> collect }\n");
        let iterable = root_schema_contract("pure describe(values) { [value for value in values] }\n");
        assert!(pipeline.equivalent_to(&shifted));
        assert_eq!(pipeline.to_string(), shifted.to_string());
        assert!(!pipeline.equivalent_to(&iterable));
        assert_ne!(pipeline.to_string(), iterable.to_string());
        assert!(pipeline.to_string().contains("domain=pipeline"));
        assert!(pipeline.source_annotation().is_none());
    }

    #[test]
    fn checked_callable_contract_displays_map_key_bounds_without_source_syntax() {
        let bounded = root_schema_contract("pure describe(value) -> Unit { var seen = set.empty(); seen = seen.add(value); let _ = seen }\n");
        let shifted = root_schema_contract("pure unrelated(value) { value }\npure describe(value) -> Unit { var entries = set.empty(); entries = entries.add(value); let _ = entries }\n");
        let unbounded = root_schema_contract("pure describe(value) -> Unit { let _ = value }\n");
        assert!(bounded.to_string().starts_with("forall T0: MapKey. pure(value: T0) -> Unit"), "{bounded}");
        assert_eq!(bounded.to_string(), shifted.to_string());
        assert!(bounded.equivalent_to(&shifted));
        assert!(!bounded.equivalent_to(&unbounded));
        assert!(unbounded.to_string().starts_with("forall T0. pure(value: T0) -> Unit"), "{unbounded}");
        assert!(bounded.source_annotation().is_none());
        assert!(shifted.source_annotation().is_none());
        assert!(unbounded.source_annotation().is_none());
    }

    #[test]
    fn checked_callable_contract_preserves_guarded_requirement_domains() {
        let display = root_schema_contract("pure describe(value) -> Str { if value == null { \"\" } else { f\"{value}\" } }\n");
        let record = root_schema_contract("pure describe(value) -> Str { if value == null { \"\" } else { value.name } }\n");
        let equivalent = root_schema_contract("pure describe(value) -> Str {\n if value == null { \"\" } else {\n f\"{value}\"\n }\n}\n");
        assert!(!display.equivalent_to(&record));
        assert!(!record.equivalent_to(&display));
        assert!(display.equivalent_to(&equivalent));
    }

    #[test]
    fn guarded_callable_targets_correspond_across_independent_templates() {
        let first = root_schema_contract("pure describe(value) -> Str { if value == null { \"\" } else { f\"{value}\" } }\n");
        let second = root_schema_contract("\npure describe(value) -> Str {\n if value != null { f\"{value}\" } else { \"other\" }\n}\n");
        let incompatible = root_schema_contract("pure describe(value) -> Str { if value == null { \"\" } else { value.name } }\n");
        let callables = super::super::super::scheme_callable::SchemeCallableTable::default();
        assert!(first.equivalent_to(&second));
        let correspondence = first.binder_correspondence(&second, &callables)
            .expect("independent guarded templates retain their scoped binder correspondence");
        assert_eq!(correspondence.types().len(), first.scheme().type_parameters().len());
        assert!(first.binder_correspondence(&incompatible, &callables).is_none());
    }

    #[test]
    fn guarded_callable_correspondence_retains_discarded_output_binders() {
        let first = root_schema_contract("pure describe(value) -> Unit { let result = if value != null { value.parent() } else { null }; let _ = result }\n");
        let second = root_schema_contract("\npure describe(value) -> Unit {\n let result = if value == null { null } else { value.parent() }; let _ = result\n}\n");
        let callables = super::super::super::scheme_callable::SchemeCallableTable::default();
        assert!(first.equivalent_to(&second));
        let mapping = first.binder_correspondence(&second, &callables)
            .expect("discarding a guarded result preserves its parent output binder correspondence");
        assert_eq!(mapping.types().len(), first.scheme().type_parameters().len());
    }

    #[test]
    fn guarded_callable_relays_correspond_in_their_callee_namespaces() {
        let first = root_schema_contract("pure render(value) -> Str { if value == null { \"\" } else { f\"{value}\" } }\npure describe(value) -> Str { render(value) }\n");
        let second = root_schema_contract("\npure render(value) -> Str {\n if value == null { \"other\" } else { f\"{value}\" }\n}\npure describe(value) -> Str { render(value) }\n");
        let callables = super::super::super::scheme_callable::SchemeCallableTable::default();
        assert!(first.equivalent_to(&second));
        assert!(first.binder_correspondence(&second, &callables).is_some());
    }

    #[test]
    fn checked_callable_contract_compares_row_binders_and_lacks() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let build = |id, extra| {
                let field = Name::intern("value");
                let mut lacks = BTreeSet::from([field]);
                if extra { lacks.insert(Name::intern("other")); }
                let row = SchemeRowParameterId(id);
                CheckedCallableContract {
                    scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Pure, Vec::new(),
                        vec![SchemeRowParameter { id: row, lacks }],
                        vec![SchemeParameter { name: Name::intern("record"),
                            ty: SchemeType::Record { fields: BTreeMap::from([(field, SchemeType::Ground(Type::Int))]), tail: SchemeRowTail::Parameter(row) },
                            schema_expectation: None, defaulted: false, rest: false }],
                        SchemeType::Ground(Type::Int), None, false, None, false).unwrap()),
                    symbol_owner: owner.clone(),
                    schema_identities: Default::default(),
                    scheme_callables: None,
                }
            };
            let first = build(3, false);
            let renamed = build(42, false);
            assert!(first.equivalent_to(&renamed));
            assert_eq!(first.to_string(), renamed.to_string());
            assert!(!first.equivalent_to(&build(3, true)));
        });
    }

    #[test]
    fn checked_callable_contract_renders_application_envelopes_and_effect_predicates() {
        use crate::sema::arguments::{ArgumentParameterLayout, StaticArgumentKind};
        use crate::sema::callable_application::{CallableApplication, CallableApplicationArgument, CallableInvocation, CallableKindRequirement, KnownArgumentParameter, KnownCallArguments, ProcReturnEnvelope};
        use crate::sema::effects::{CheckedEffects, EffectContract, EffectPredicate, EffectSet};
        use crate::sema::schemes::{CallableRequirements, CallableScheme, SchemeEffectParameterId};
        use crate::sema::types::CallableKind;
        use crate::syntax::node::Effect;
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let predicates = |id| {
                let subject = EffectContract::variable(SchemeEffectParameterId(id));
                let permission = EffectContract::finite(EffectSet::singleton(Effect::Io));
                vec![EffectPredicate::Equal(subject.clone(), permission.clone()), EffectPredicate::Included(subject.clone(), permission.clone()),
                    EffectPredicate::Covered(subject.clone(), permission), EffectPredicate::Excluded(subject, EffectSet::singleton(Effect::Io))]
            };
            let build = |id, predicate| {
                let types = (id..id + 5).map(SchemeTypeParameterId).collect::<Vec<_>>();
                let [callee, argument, result, first, second]: [SchemeType; 5] = types.iter().copied().map(SchemeType::Parameter).collect::<Vec<_>>().try_into().unwrap();
                let effect = SchemeEffectParameterId(id);
                let span = crate::source::Span::at(SourceId::new(0), 0);
                let arguments: Arc<[_]> = vec![CallableApplicationArgument { kind: StaticArgumentKind::Named(Name::intern("value")), ty: argument.clone(), span },
                    CallableApplicationArgument { kind: StaticArgumentKind::Named(Name::intern("label")), ty: SchemeType::Ground(Type::Str), span },
                    CallableApplicationArgument { kind: StaticArgumentKind::Splice, ty: SchemeType::List(Box::new(argument.clone())), span }].into();
                let requirements = CallableRequirements { effect_parameters: vec![effect], effect_predicates: vec![predicate], applications: vec![
                    CallableApplication::Invocation(CallableInvocation { callee: callee.clone(), arguments: vec![CallableApplicationArgument { kind: StaticArgumentKind::Positional, ty: argument.clone(), span }].into(),
                        result, effects: EffectContract::variable(effect), kind: CallableKindRequirement::Effectful, span,
                        proc_returns: vec![ProcReturnEnvelope { result: first, propagated_errors: vec![SchemeType::Ground(Type::Str)].into(), span },
                            ProcReturnEnvelope { result: second, propagated_errors: vec![SchemeType::Ground(Type::Int)].into(), span }].into() }),
                    CallableApplication::KnownArguments(KnownCallArguments { parameters: vec![
                        KnownArgumentParameter { layout: ArgumentParameterLayout { name: Name::intern("value"), defaulted: false, rest: false }, ty: argument.clone() },
                        KnownArgumentParameter { layout: ArgumentParameterLayout { name: Name::intern("label"), defaulted: true, rest: false }, ty: SchemeType::Ground(Type::Str) },
                        KnownArgumentParameter { layout: ArgumentParameterLayout { name: Name::intern("remaining"), defaulted: false, rest: true }, ty: SchemeType::List(Box::new(argument.clone())) }].into(), arguments, span })], ..CallableRequirements::default() };
                let callable = CallableScheme::new(types, Vec::new(), vec![
                    SchemeParameter { name: Name::intern("action"), ty: callee, schema_expectation: None, defaulted: false, rest: false },
                    SchemeParameter { name: Name::intern("value"), ty: argument, schema_expectation: None, defaulted: false, rest: false }],
                    SchemeType::Ground(Type::Unit), None, false, requirements).unwrap();
                CheckedCallableContract { scheme: Arc::new(TypeScheme::with_callable(CallableKind::Proc, Arc::new(callable), CheckedEffects::from_contract(EffectContract::variable(effect)), false).unwrap()),
                    symbol_owner: owner.clone(), schema_identities: Default::default(), scheme_callables: None }
            };
            let mut outputs = BTreeSet::new();
            for ((clause, predicate), renamed) in ["effects-equal(", "effects-included(", "effects-covered(", "effects-excluded("].into_iter().zip(predicates(7)).zip(predicates(91)) {
                let first = build(7, predicate);
                let second = build(91, renamed);
                let rendered = first.to_string();
                assert!(first.equivalent_to(&second));
                assert_eq!(rendered, second.to_string());
                assert!(rendered.contains(clause), "{rendered}");
                assert!(rendered.contains("invoke(T0, [T1]) -> T2"), "{rendered}");
                assert!(rendered.contains("proc-return(T3, propagated=[Str])"), "{rendered}");
                assert!(rendered.contains("proc-return(T4, propagated=[Int])"), "{rendered}");
                assert!(rendered.contains("known-arguments(params=[value: T1, label: Str = default, ...remaining: List[T1]], args=[value: T1, label: Str, @List[T1]])"), "{rendered}");
                outputs.insert(rendered);
            }
            assert_eq!(outputs.len(), 4);
        });
    }

    fn instance_contract(owner: &SymbolOwner, params: Vec<SchemeParameter>, result: SchemeType,
        types: Vec<SchemeTypeParameterId>, rows: Vec<SchemeRowParameter>,
        effects: Option<Vec<crate::syntax::node::Effect>>) -> CheckedCallableContract
    {
        CheckedCallableContract {
            scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Proc, types, rows,
                params, result, None, false, effects, false).unwrap()),
            symbol_owner: owner.clone(), schema_identities: Default::default(), scheme_callables: None,
        }
    }

    fn instance_parameter(ty: SchemeType) -> SchemeParameter {
        SchemeParameter { name: Name::intern("value"), ty, schema_expectation: None, defaulted: false, rest: false }
    }

    #[test]
    fn checked_callable_contract_instance_solves_shared_parameter_and_return_together() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let generic = identity(&owner, 7, None);
            let concrete = |result| {
                let mut contract = instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(Type::Int))],
                    SchemeType::Ground(result), Vec::new(), Vec::new(), None);
                contract.scheme = Arc::new(TypeScheme::with_callable(crate::sema::types::CallableKind::Pure,
                    Arc::clone(contract.scheme.callable()), crate::sema::effects::CheckedEffects::unknown(), false).unwrap());
                contract
            };
            let integer = concrete(Type::Int);
            assert_eq!(integer.is_instance_of(&generic), Ok(true));
            assert_eq!(concrete(Type::Str).is_instance_of(&generic), Err(ContractComparisonError::CannotEstablishConstraints));
            assert_eq!(generic.is_instance_of(&integer), Err(ContractComparisonError::NonConcreteOriginal));
            assert_eq!(generic.is_instance_of(&generic), Err(ContractComparisonError::NonConcreteOriginal));
        });
    }

    #[test]
    fn checked_callable_contract_instance_reuses_header_solution_without_body_constraints() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let binder = SchemeTypeParameterId(7);
            let generic = instance_contract(&owner, vec![instance_parameter(SchemeType::Parameter(binder))],
                SchemeType::Parameter(binder), vec![binder], Vec::new(), Some(Vec::new()));
            let concrete = instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(Type::Int))],
                SchemeType::Ground(Type::Int), Vec::new(), Vec::new(), Some(Vec::new()));
            let instance = concrete.instance_evidence(&generic).unwrap().unwrap();
            let metrics = instance.constraints.metrics();
            assert_eq!(metrics.scheme_instantiations, 1);
            let operand = SchemeType::List(Box::new(SchemeType::Parameter(binder)));
            assert_eq!(instance.specialize(&operand, &generic.scheme), Some(Type::List(Box::new(Type::Int))));
            assert_eq!(instance.specialize(&SchemeType::Parameter(SchemeTypeParameterId(99)), &generic.scheme), None);
            assert_eq!(instance.constraints.metrics(), metrics);
        });
    }

    #[test]
    fn checked_callable_contract_instance_rejects_concrete_widening() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let make = |parameter| instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(parameter))],
                SchemeType::Ground(Type::Int), Vec::new(), Vec::new(), None);
            assert_eq!(make(Type::Int).is_instance_of(&make(Type::Any)), Ok(false));
            assert_eq!(make(Type::Record(Composite::new(BTreeMap::from([(Name::intern("extra"), Type::Int)]))))
                .is_instance_of(&make(Type::Record(Composite::new(BTreeMap::new())))), Ok(false));
        });
    }

    #[test]
    fn checked_callable_contract_instance_anchors_checked_dynamic_and_empty_types() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let binder = SchemeTypeParameterId(0);
            let generic = instance_contract(&owner, vec![instance_parameter(SchemeType::Parameter(binder))],
                SchemeType::Parameter(binder), vec![binder], Vec::new(), Some(Vec::new()));
            for ty in [Type::Null, Type::Any, Type::Record(Composite::new(BTreeMap::new())),
                Type::List(Box::new(Type::Any))]
            {
                let concrete = instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(ty.clone()))],
                    SchemeType::Ground(ty.clone()), Vec::new(), Vec::new(), Some(Vec::new()));
                assert_eq!(concrete.is_instance_of(&generic), Ok(true), "{ty:?}");
                let mismatched = instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(ty.clone()))],
                    SchemeType::Ground(Type::Int), Vec::new(), Vec::new(), Some(Vec::new()));
                let expected = if ty == Type::Any { Ok(false) } else { Err(ContractComparisonError::CannotEstablishConstraints) };
                assert_eq!(mismatched.is_instance_of(&generic), expected, "{ty:?}");
            }
        });
    }

    #[test]
    fn checked_callable_contract_instance_preserves_layout_kind_and_effects() {
        use crate::syntax::node::Effect;
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let parameter = instance_parameter(SchemeType::Ground(Type::Int));
            let make = |parameter, effects| instance_contract(&owner, vec![parameter], SchemeType::Ground(Type::Int),
                Vec::new(), Vec::new(), effects);
            let original = make(parameter.clone(), Some(vec![Effect::Fs]));
            assert_eq!(original.is_instance_of(&original), Ok(true));
            for mutated in [SchemeParameter { name: Name::intern("other"), ..parameter.clone() },
                SchemeParameter { defaulted: true, ..parameter.clone() },
                SchemeParameter { rest: true, ..parameter.clone() }]
            {
                assert_eq!(original.is_instance_of(&make(mutated, Some(vec![Effect::Fs]))), Ok(false));
            }
            assert_eq!(original.is_instance_of(&make(parameter.clone(), Some(vec![Effect::Process]))), Ok(false));
            assert_eq!(make(parameter.clone(), None).is_instance_of(&make(parameter.clone(), Some(Vec::new()))), Ok(false));
            let mut pure = original.clone();
            pure.scheme = Arc::new(TypeScheme::with_callable(crate::sema::types::CallableKind::Pure,
                Arc::clone(original.scheme.callable()), original.scheme.effects().clone(), false).unwrap());
            assert_eq!(original.is_instance_of(&pure), Ok(false));
        });
    }

    #[test]
    fn checked_callable_contract_instance_uses_canonical_schema_module_identity() {
        let first = imported_schema_contract("/library/first.xsh", "shared");
        let shifted = imported_schema_contract_with_prefix("/library/first.xsh", "renamed", "type Unrelated = Int\n");
        assert_ne!(first.schema_identities.keys().next(), shifted.schema_identities.keys().next());
        assert_eq!(first.is_instance_of(&shifted), Ok(true));
        assert_eq!(shifted.is_instance_of(&first), Ok(true));
        assert_eq!(first.is_instance_of(&imported_schema_contract("/library/second.xsh", "shared")), Ok(false));
        assert_eq!(root_schema_contract("type Entry[T] = {label: Str}\npure describe(value: Entry[Int]) -> Str { value.label }\n")
            .is_instance_of(&root_schema_contract("type Entry[T] = {label: Str}\npure describe(value: Entry[Str]) -> Str { value.label }\n")), Ok(false));
    }

    #[test]
    fn checked_callable_contract_instance_preserves_row_lacks() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let value = Name::intern("value");
            let extra = Name::intern("extra");
            let row = SchemeRowParameterId(4);
            let generalized = |lacks| instance_contract(&owner,
                vec![instance_parameter(SchemeType::Record { fields: BTreeMap::from([(value, SchemeType::Ground(Type::Int))]),
                    tail: SchemeRowTail::Parameter(row) })], SchemeType::Ground(Type::Int), Vec::new(),
                vec![SchemeRowParameter { id: row, lacks }], Some(Vec::new()));
            let concrete = instance_contract(&owner, vec![instance_parameter(SchemeType::Ground(Type::Record(Composite::new(
                BTreeMap::from([(value, Type::Int), (extra, Type::Str)])))))], SchemeType::Ground(Type::Int),
                Vec::new(), Vec::new(), Some(Vec::new()));
            assert_eq!(concrete.is_instance_of(&generalized(BTreeSet::from([value]))), Ok(true));
            assert_eq!(concrete.is_instance_of(&generalized(BTreeSet::from([value, extra]))), Err(ContractComparisonError::CannotEstablishConstraints));
        });
    }

    #[test]
    fn checked_callable_contract_instance_reports_unsupported_generic_union_constraints() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let binder = SchemeTypeParameterId(0);
            let generalized = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Union(vec![SchemeType::Parameter(binder), SchemeType::Ground(Type::Int)]))],
                SchemeType::Parameter(binder), vec![binder], Vec::new(), Some(Vec::new()));
            let concrete = instance_contract(&owner,
                vec![instance_parameter(SchemeType::Union(vec![SchemeType::Ground(Type::Str), SchemeType::Ground(Type::Int)]))],
                SchemeType::Ground(Type::Str), Vec::new(), Vec::new(), Some(Vec::new()));
            assert_eq!(concrete.is_instance_of(&generalized), Err(ContractComparisonError::CannotEstablishConstraints));
        });
    }

    #[test]
    fn checked_callable_contract_instance_preserves_nested_schema_limit_and_stream_kind() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let callback = |kind, schema| SchemeType::Callable {
                kind, effects: crate::sema::effects::EffectContract::finite(crate::sema::effects::EffectSet::default()),
                monotype: Arc::new(CallableMonotype::new(
                    vec![instance_parameter(SchemeType::Ground(Type::Int))], SchemeType::Ground(Type::Int), schema)),
            };
            let make = |ty| instance_contract(&owner, vec![instance_parameter(ty)], SchemeType::Ground(Type::Int),
                Vec::new(), Vec::new(), Some(Vec::new()));
            let pure = make(callback(crate::sema::types::CallableKind::Pure, None));
            let schema = SchemaExpectation {
                instances: vec![crate::sema::constants::SchemaInstance {
                    definition: TypeDefId::from_index(0), arguments: Vec::new(),
                }],
                ..SchemaExpectation::default()
            };
            let schema = make(callback(crate::sema::types::CallableKind::Pure, Some(schema)));
            let stream = make(callback(crate::sema::types::CallableKind::Stream, None));
            assert_eq!(pure.is_instance_of(&pure), Ok(true));
            assert_eq!(schema.is_instance_of(&schema), Err(ContractComparisonError::UnsupportedContract));
            assert_eq!(pure.is_instance_of(&schema), Err(ContractComparisonError::UnsupportedContract));
            assert_eq!(stream.is_instance_of(&stream), Ok(true));
            assert_eq!(pure.is_instance_of(&stream), Err(ContractComparisonError::CannotEstablishConstraints));
            assert_eq!(stream.is_instance_of(&pure), Err(ContractComparisonError::CannotEstablishConstraints));
        });
    }

    #[test]
    fn checked_callable_contract_survives_frontend_disposal_and_selected_calls() {
        let (generic, ground, call_contract) = {
            let source = "pure contract_identity(value) { value }\npure contract_integer(value: Int) -> Int { value }\nlet result: Int = contract_identity(42)\n";
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source,
                CheckOptions { embedded_bodies: true, ..CheckOptions::default() });
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            parsed.arena.symbol_owner().with_current(|| {
                let declaration = |name| checked.checked_declarations.functions.values()
                    .find(|declaration| declaration.name.as_str() == name).unwrap().callable_contract().unwrap();
                let generic = declaration("contract_identity");
                let ground = declaration("contract_integer");
                let call = checked.selected_function_calls.iter().find(|(_, target)| target.name.as_str() == "contract_identity").unwrap().0;
                let selected = checked.callable_contract_at(*call).unwrap();
                assert!(generic.equivalent_to(&selected));
                (generic, ground, selected)
            })
        };
        let unrelated_owner = SymbolOwner::new();
        unrelated_owner.with_current(|| {
            assert!(generic.is_generic());
            assert!(!ground.is_generic());
            assert!(generic.equivalent_to(&call_contract));
            assert!(generic.to_string().contains("value"));
            assert!(ground.to_string().contains("Int"));
        });
    }
}

#[cfg(test)]
mod effect_join_tests {
    use super::*;
    use crate::sema::schemes::SchemeParameter;
    use crate::sema::types::Type;
    use crate::symbol::Name;
    use crate::syntax::node::Effect;

    #[test]
    fn checked_callable_contract_joins_effects_without_widening_shape() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let build = |effects, return_type| CheckedCallableContract {
                scheme: Arc::new(TypeScheme::new(crate::sema::types::CallableKind::Proc, Vec::new(), Vec::new(),
                    vec![SchemeParameter { name: Name::intern("value"), ty: SchemeType::Ground(Type::Str),
                        schema_expectation: None, defaulted: false, rest: false }],
                    SchemeType::Ground(return_type), None, false, effects, false).unwrap()),
                symbol_owner: owner.clone(),
                schema_identities: Default::default(),
                scheme_callables: None,
            };
            let fs = build(Some(vec![Effect::Fs, Effect::Error]), Type::Str);
            let process = build(Some(vec![Effect::Process, Effect::Error]), Type::Str);
            assert!(!fs.equivalent_to(&process));
            let joined = fs.join_effects(&process).unwrap();
            assert!(joined.equivalent_to(&build(Some(vec![Effect::Fs, Effect::Process, Effect::Error]), Type::Str)));
            assert!(joined.equivalent_to(&process.join_effects(&fs).unwrap()));
            assert_eq!(joined.source_annotation().as_deref(), Some("proc(value: Str) [fs, process, error] -> Str"));
            assert!(fs.join_effects(&build(Some(vec![Effect::Process]), Type::Int)).is_none());
            assert!(fs.join_effects(&build(None, Type::Str)).unwrap().equivalent_to(&build(None, Type::Str)));
        });
    }
}
