use crate::syntax::node::{AssignOp, BinaryOp};
use super::{SchemeType, BTreeMap, PropagationBoundary, SchemeInstantiationBudget, IrVerifyError, FullDecoder, Arc, schema, FullStore, SchemeScope, body_types_equal, IrFunctionId, FullCallableContract, bounded, decode_scheme_type, BTreeSet, VerifiedSchemeScopes, producers, wrappers, Type, Name, Validation, iteration_contract, body_propagated_error_matches_owner, RefCell, body_type_matches_ground, body_type_matches, body_assignment_matches, FullTag, applications, scheme_conversion, ValueConversion, SchemeRowTail, verify_body_expression, scheme_stored_type};

#[derive(Clone, Copy)]
pub(super) struct LexicalScope {
    frame: usize,
    loop_depth: usize,
    error_boundary: Option<usize>,
}

pub(super) struct InitialBinding {
    pub(super) ty: SchemeType,
    pub(super) mutable: bool,
    pub(super) access: BindingAccess,
    pub(super) capture_use: Option<crate::source::Span>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum BindingAccess { Value, StaticCallableNamespace }

struct LocalBinding {
    ty: SchemeType,
    mutable: bool,
    initializer: Option<(usize, LexicalScope)>,
    access: BindingAccess,
    capture_use: Option<crate::source::Span>,
}

struct LexicalFrame {
    parent: Option<usize>,
    bindings: BTreeMap<usize, LocalBinding>,
}

pub(super) struct LexicalScopes {
    frames: Vec<LexicalFrame>,
    error_boundaries: Vec<PropagationBoundary>,
    function_boundary: PropagationBoundary,
}

impl LexicalScope {
    pub(super) fn captures_error(&self) -> bool { self.error_boundary.is_some() }

    fn binding<'a>(&self, scopes: &'a LexicalScopes, slot: usize, budget: &mut SchemeInstantiationBudget) -> Result<Option<&'a LocalBinding>, IrVerifyError> {
        let mut frame = Some(self.frame);
        while let Some(index) = frame {
            budget.charge(1)?;
            let current = &scopes.frames[index];
            if let Some(binding) = current.bindings.get(&slot) { return Ok(Some(binding)); }
            frame = current.parent;
        }
        Ok(None)
    }

    pub(super) fn literal_string(&self, scopes: &LexicalScopes, decoder: &FullDecoder<'_>, mut instruction: usize, budget: &mut SchemeInstantiationBudget) -> Result<Option<Arc<str>>, IrVerifyError> {
        let mut scope = *self;
        loop {
            budget.charge(1)?;
            match decoder.expression_view(instruction)? {
                schema::ExprView::Param(slot) => {
                    let Some(binding) = scope.binding(scopes, slot, budget)? else { return Ok(None) };
                    if binding.mutable { return Ok(None); }
                    let Some((source, source_scope)) = binding.initializer else { return Ok(None) };
                    instruction = source;
                    scope = source_scope;
                }
                _ => return decoder.checked_literal_string(instruction),
            }
        }
    }

    pub(super) fn record_get_key(&self, scopes: &LexicalScopes, decoder: &FullDecoder<'_>, mut instruction: usize, budget: &mut SchemeInstantiationBudget) -> Result<Option<Arc<str>>, IrVerifyError> {
        let mut scope = *self;
        let mut field = None;
        loop {
            budget.charge(1)?;
            match decoder.expression_view(instruction)? {
                schema::ExprView::Param(slot) => {
                    let Some(binding) = scope.binding(scopes, slot, budget)? else { return Ok(None) };
                    if binding.mutable { return Ok(None); }
                    let Some((source, source_scope)) = binding.initializer else { return Ok(None) };
                    instruction = source;
                    scope = source_scope;
                }
                schema::ExprView::Field { base, name, .. } if field.is_none() => {
                    field = Some(name);
                    instruction = base.raw() as usize;
                }
                schema::ExprView::Record(mut entries) if field.is_some() => {
                    let entries = decoder.checked_record_entries(&mut entries)?;
                    budget.charge(entries.len())?;
                    let mut selected = None;
                    for entry in entries.into_iter().rev() {
                        match entry {
                            super::super::CheckedRecordEntry::Field(name, value) if Some(name) == field => { selected = Some(value); break; }
                            super::super::CheckedRecordEntry::Spread(_) => return Ok(None),
                            _ => {}
                        }
                    }
                    let Some(value) = selected else { return Ok(None) };
                    instruction = value;
                    field = None;
                }
                schema::ExprView::PreparedConstant(crate::runtime::eval::PreparedConstantValue(crate::runtime::eval::LoweredValue::Record(values), _)) if field.is_some() => {
                    let Some(crate::runtime::eval::LoweredValue::Str(value)) = values.get(field.unwrap().as_str().as_str()) else { return Ok(None) };
                    return Ok(Some(Arc::clone(value)));
                }
                _ if field.is_none() => return decoder.checked_literal_string(instruction),
                _ => return Ok(None),
            }
        }
    }

    pub(super) fn slot_type<'a>(&self, scopes: &'a LexicalScopes, slot: usize, budget: &mut SchemeInstantiationBudget) -> Result<Option<&'a SchemeType>, IrVerifyError> {
        let binding = self.binding(scopes, slot, budget)?;
        if binding.is_some_and(|binding| binding.access == BindingAccess::StaticCallableNamespace) { return Err(IrVerifyError::at(binding.and_then(|binding| binding.capture_use), "generic namespace capture escapes its callable projection")); }
        Ok(binding.map(|binding| &binding.ty))
    }

    pub(super) fn immutable_initializer(
        &self,
        scopes: &LexicalScopes,
        slot: usize,
        budget: &mut SchemeInstantiationBudget,
    ) -> Result<Option<usize>, IrVerifyError> {
        Ok(self.immutable_initializer_context(scopes, slot, budget)?.map(|(instruction, _)| instruction))
    }

    pub(super) fn immutable_slot_type<'a>(
        &self, scopes: &'a LexicalScopes, slot: usize, budget: &mut SchemeInstantiationBudget,
    ) -> Result<Option<&'a SchemeType>, IrVerifyError> {
        Ok(self.binding(scopes, slot, budget)?.filter(|binding| !binding.mutable).map(|binding| &binding.ty))
    }

    pub(super) fn immutable_initializer_context(
        &self, scopes: &LexicalScopes, slot: usize, budget: &mut SchemeInstantiationBudget,
    ) -> Result<Option<(usize, LexicalScope)>, IrVerifyError> {
        let Some(binding) = self.binding(scopes, slot, budget)? else { return Ok(None) };
        if binding.mutable { return Ok(None); }
        Ok(binding.initializer)
    }
}

enum Obligation {
    Expression(usize, LexicalScope),
    ApplicationReturn { instruction: usize, value: usize, site: super::super::schemes::FullSchemeApplicationReturn },
    Publish { statements: Arc<[usize]>, position: usize, scope: LexicalScope, value: Option<SchemeType>, bindings: Vec<(usize, SchemeType, bool, Option<usize>)> },
    GuardPublish { statements: Arc<[usize]>, position: usize, scope: LexicalScope, value: Option<SchemeType>, bindings: Vec<(usize, SchemeType, bool, Option<usize>)>, source: usize, actual: SchemeType, payload: SchemeType },
    Block { statements: Arc<[usize]>, position: usize, scope: LexicalScope, value: Option<SchemeType> },
}

fn application_return_origin(
    store: &FullStore, decoder: &FullDecoder<'_>, instruction: usize,
    expression_scopes: &BTreeMap<usize, LexicalScope>, scopes: &LexicalScopes,
    types: &BTreeMap<usize, SchemeType>, scheme_scope: &SchemeScope, expected_return: &SchemeType,
    memo: &mut BTreeMap<usize, Option<u32>>, budget: &mut SchemeInstantiationBudget,
) -> Result<Option<u32>, IrVerifyError> {
    enum Visit { Enter(usize), Finish(usize, Vec<usize>) }
    let mut pending = vec![Visit::Enter(instruction)];
    while let Some(visit) = pending.pop() {
        budget.charge(1)?;
        let instruction = match visit {
            Visit::Finish(instruction, children) => {
                let mut minimum = None;
                let mut all_applications = !children.is_empty();
                let actual = types.get(&instruction).ok_or_else(|| IrVerifyError::new("application origin has no checked producer type"))?;
                for child in children {
                    budget.charge(1)?;
                    let child_type = types.get(&child).ok_or_else(|| IrVerifyError::new("application origin child has no checked producer type"))?;
                    if !body_types_equal(actual, child_type) { return Err(IrVerifyError::new("application return branches disagree on their raw result type")); }
                    match memo[&child] {
                        Some(ordinal) => minimum = Some(minimum.map_or(ordinal, |previous: u32| previous.min(ordinal))),
                        None => all_applications = false,
                    }
                }
                memo.insert(instruction, if all_applications { minimum } else { None });
                continue;
            }
            Visit::Enter(instruction) => instruction,
        };
        if memo.contains_key(&instruction) { continue; }
        let mut children = Vec::new();
        match decoder.expression_view(instruction)? {
            schema::ExprView::Param(slot) => {
                let scope = expression_scopes.get(&instruction).ok_or_else(|| IrVerifyError::new("application return has no authenticated lexical scope"))?;
                let binding = scope.binding(scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("application return reads an unbound slot"))?;
                if binding.mutable { return Err(IrVerifyError::new("application return reads mutable storage")); }
                if let Some((source, _)) = binding.initializer { budget.charge(1)?; children.push(source); }
            }
            schema::ExprView::DynamicCall { .. } => {
                let site = store.scheme_application_calls.binary_search_by_key(&(instruction as u32), |site| site.instruction)
                    .map_err(|_| IrVerifyError::new("application return producer has no checked application"))?;
                let ordinal = store.scheme_application_calls[site].application;
                let function = &store.functions[IrFunctionId::from_raw(decoder.owner).ok_or_else(|| IrVerifyError::new("application return owner is invalid"))?.index()];
                let FullCallableContract::Scheme(id) = function.contract else { unreachable!() };
                let active = scheme_scope.at_instruction(instruction)?;
                if active.active_guard != scheme_scope.active_guard { return Err(IrVerifyError::new("application return producer belongs to another requirement scope")); }
                let application = bounded(active.owned_requirements(store.scheme(id)?)?.applications, &store.scheme_applications, "scheme application range is invalid")?
                    .get(ordinal as usize).and_then(|application| application.invocation()).ok_or_else(|| IrVerifyError::new("application return ordinal is out of scope"))?;
                let actual = types.get(&instruction).ok_or_else(|| IrVerifyError::new("application return has no actual result type"))?;
                let result = decode_scheme_type(store, scheme_scope, application.result, budget, 0)?;
                if !body_types_equal(actual, &result) { return Err(IrVerifyError::new("application return disagrees with its actual producer or envelope")); }
                let mut matched = false;
                for envelope in bounded(application.proc_returns, &store.scheme_proc_returns, "application return envelope range is invalid")? {
                    budget.charge(1)?;
                    let result = decode_scheme_type(store, scheme_scope, envelope.result, budget, 0)?;
                    matched |= body_types_equal(&result, expected_return);
                }
                if !matched { return Err(IrVerifyError::new("application return producer has no matching proc envelope")); }
                memo.insert(instruction, Some(ordinal));
                continue;
            }
            schema::ExprView::IfExpr { branches, else_value, .. } => {
                for branch in branches { budget.charge(1)?; children.push(branch?.1.raw() as usize); }
                budget.charge(1)?;
                children.push(else_value.raw() as usize);
            }
            schema::ExprView::PatternIf { branches, else_value, .. } => {
                for branch in branches { budget.charge(1)?; children.push(branch?.1.raw() as usize); }
                budget.charge(1)?;
                children.push(else_value.raw() as usize);
            }
            schema::ExprView::MatchExpr { arms, .. } => {
                for arm in arms { budget.charge(1)?; children.push(arm?.2.raw() as usize); }
            }
            schema::ExprView::ValueBlock { body, .. } => {
                let mut tail = None;
                for statement in body { budget.charge(1)?; tail = Some(statement?.raw() as usize); }
                if let Some(tail) = tail && let schema::StmtView::Value { value } = decoder.statement_view(tail)? {
                    budget.charge(1)?;
                    children.push(value.raw() as usize);
                }
            }
            _ => {}
        }
        if children.is_empty() { memo.insert(instruction, None); continue; }
        budget.charge(children.len())?;
        pending.push(Visit::Finish(instruction, children.clone()));
        for child in children { pending.push(Visit::Enter(child)); }
    }
    Ok(memo[&instruction])
}

fn pipeline_item_value(item: &Option<SchemeType>) -> Result<&SchemeType, IrVerifyError> {
    item.as_ref().ok_or_else(|| IrVerifyError::new("generic pipeline stage requires a produced item"))
}

fn expression_type(types: &BTreeMap<usize, SchemeType>, instruction: usize, budget: &mut SchemeInstantiationBudget) -> Result<SchemeType, IrVerifyError> {
    let ty = types.get(&instruction).ok_or_else(|| IrVerifyError::new("generic expression has no checked body fact"))?;
    budget.charge_scheme_clone(ty)?;
    Ok(ty.clone())
}

fn push_completion_contribution(
    contributions: &mut Vec<crate::sema::wrapper_operation::WrapperCompletionContribution<SchemeType>>,
    role: fn(SchemeType) -> crate::sema::wrapper_operation::WrapperCompletionContribution<SchemeType>,
    ty: &SchemeType,
    budget: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    budget.charge(1)?;
    budget.charge_scheme_clone(ty)?;
    contributions.push(role(ty.clone()));
    Ok(())
}

pub(super) fn completion_result_error(ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    BodyTypeRef::Scheme(ty).result_parts().map(|(_, error)| error.materialize(budget)).transpose()
}

pub(super) fn completion_result_success(ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    BodyTypeRef::Scheme(ty).result_parts().map(|(success, _)| success.materialize(budget)).transpose()
}

fn authored_result_constructor(
    decoder: &FullDecoder<'_>,
    types: &BTreeMap<usize, SchemeType>,
    scope: &LexicalScope,
    scopes: &LexicalScopes,
    expression_scopes: &BTreeMap<usize, LexicalScope>,
    visited: &BTreeSet<usize>,
    producer: usize,
    source: &SchemeType,
    form: crate::runtime::eval::SchemeCompletionSourceForm,
    budget: &mut SchemeInstantiationBudget,
) -> Result<usize, IrVerifyError> {
    let is_authored = |instruction| -> Result<bool, IrVerifyError> {
        Ok(matches!((form, decoder.expression_view(instruction)?),
            (crate::runtime::eval::SchemeCompletionSourceForm::AuthoredOk, schema::ExprView::Ok(_))
            | (crate::runtime::eval::SchemeCompletionSourceForm::AuthoredErr, schema::ExprView::Err { .. })))
    };
    let constructor = match decoder.expression_view(producer)? {
        _ if is_authored(producer)? => producer,
        schema::ExprView::Param(slot) => {
            let binding = scope.binding(scopes, slot, budget)?
                .ok_or_else(|| IrVerifyError::new("authored Result completion producer reads an unbound slot"))?;
            if binding.mutable { return Err(IrVerifyError::new("authored Result completion producer reads mutable storage")); }
            let (initializer, initializer_scope) = binding.initializer
                .ok_or_else(|| IrVerifyError::new("authored Result completion producer has no immutable initializer"))?;
            let proved_scope = expression_scopes.get(&initializer)
                .ok_or_else(|| IrVerifyError::new("authored Result completion initializer has no lexical proof"))?;
            if !visited.contains(&initializer)
                || proved_scope.frame != initializer_scope.frame
                || proved_scope.loop_depth != initializer_scope.loop_depth
                || proved_scope.error_boundary != initializer_scope.error_boundary
            {
                return Err(IrVerifyError::new("authored Result completion initializer is outside its checked lexical scope"));
            }
            let initialized = expression_type(types, initializer, budget)?;
            if !body_types_equal(source, &binding.ty) || !body_types_equal(source, &initialized) {
                return Err(IrVerifyError::new("authored Result completion initializer disagrees with its checked binding"));
            }
            if !is_authored(initializer)? {
                return Err(IrVerifyError::new("authored Result completion initializer has the wrong constructor"));
            }
            initializer
        }
        _ => return Err(IrVerifyError::new("authored Result completion source has the wrong constructor")),
    };
    let constructor_type = if constructor == producer { source.clone() } else { expression_type(types, constructor, budget)? };
    if !body_types_equal(source, &constructor_type) {
        return Err(IrVerifyError::new("authored Result completion constructor disagrees with its source type"));
    }
    if BodyTypeRef::Scheme(source).result_parts().is_none() {
        return Err(IrVerifyError::new("authored Result completion producer has no Result type"));
    }
    Ok(constructor)
}

fn completion_source_contribution(
    decoder: &FullDecoder<'_>,
    types: &BTreeMap<usize, SchemeType>,
    scope: &LexicalScope,
    scopes: &LexicalScopes,
    expression_scopes: &BTreeMap<usize, LexicalScope>,
    visited: &BTreeSet<usize>,
    returned_value: usize,
    value: super::super::schemes::FullSchemeBodyCompletionSource,
    budget: &mut SchemeInstantiationBudget,
) -> Result<Option<SchemeType>, IrVerifyError> {
    budget.charge(1)?;
    let producer = value.producer as usize;
    let source = expression_type(types, producer, budget)?;
    match value.form {
        crate::runtime::eval::SchemeCompletionSourceForm::LiftedValue => {
            if BodyTypeRef::Scheme(&source).result_parts().is_some() {
                return Err(IrVerifyError::new("lifted Proc completion source is already a Result"));
            }
            let schema::ExprView::Ok(inner) = decoder.expression_view(returned_value)? else {
                return Err(IrVerifyError::new("lifted Proc completion does not return an Ok value"));
            };
            if inner.raw() as usize != producer {
                return Err(IrVerifyError::new("lifted Proc completion does not wrap its recorded source"));
            }
            let actual = expression_type(types, returned_value, budget)?;
            let (ok, _) = BodyTypeRef::Scheme(&actual).result_parts()
                .ok_or_else(|| IrVerifyError::new("lifted Proc completion has no Result envelope"))?;
            let ok = ok.materialize(budget)?;
            if !body_types_equal(&source, &ok) {
                return Err(IrVerifyError::new("lifted Proc completion changes its source type"));
            }
            Ok(None)
        }
        crate::runtime::eval::SchemeCompletionSourceForm::ReturnedResult => {
            if returned_value != producer
                || matches!(decoder.expression_view(producer)?, schema::ExprView::Ok(_) | schema::ExprView::Err { .. })
                || BodyTypeRef::Scheme(&source).result_parts().is_none()
            {
                return Err(IrVerifyError::new("returned Proc completion source is not the recorded Result producer"));
            }
            Ok(Some(source))
        }
        crate::runtime::eval::SchemeCompletionSourceForm::AuthoredOk => {
            if returned_value != producer {
                return Err(IrVerifyError::new("authored Ok completion source has an invalid producer"));
            }
            authored_result_constructor(decoder, types, scope, scopes, expression_scopes, visited, producer, &source, value.form, budget)?;
            Ok(Some(source))
        }
        crate::runtime::eval::SchemeCompletionSourceForm::AuthoredErr => {
            if returned_value != producer { return Err(IrVerifyError::new("authored Err completion return does not identify its producer")); }
            authored_result_constructor(decoder, types, scope, scopes, expression_scopes, visited, producer, &source, value.form, budget)?;
            Ok(Some(source))
        }
    }
}

fn branch_scope(scope: &LexicalScope, scopes: &mut LexicalScopes, budget: &mut SchemeInstantiationBudget) -> Result<LexicalScope, IrVerifyError> {
    budget.charge(1)?;
    let frame = scopes.frames.len();
    scopes.frames.push(LexicalFrame { parent: Some(scope.frame), bindings: BTreeMap::new() });
    Ok(LexicalScope { frame, loop_depth: scope.loop_depth, error_boundary: scope.error_boundary })
}

fn optional_guard_continuation(
    scope: &LexicalScope, scopes: &mut LexicalScopes, decoder: &FullDecoder<'_>, instruction: usize,
    actual: &SchemeType, payload: &SchemeType, expression_scopes: &BTreeMap<usize, LexicalScope>,
    visited: &BTreeSet<usize>, producer_index: &super::producers::GroundProducerIndex, budget: &mut SchemeInstantiationBudget,
) -> Result<LexicalScope, IrVerifyError> {
    let mut instruction = instruction;
    let (slot, initializer) = loop {
        budget.charge(1)?;
        if !visited.contains(&instruction) { return Err(IrVerifyError::new("optional guard source has no executable proof")); }
        match decoder.expression_view(instruction)? {
            schema::ExprView::Param(slot) => {
                let source_scope = expression_scopes.get(&instruction).ok_or_else(|| IrVerifyError::new("optional guard source has no lexical scope"))?;
                let binding = source_scope.binding(scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("optional guard source has no lexical binding"))?;
                if binding.access != BindingAccess::Value || !body_types_equal(&binding.ty, actual) { return Ok(*scope); }
                if binding.mutable && !producer_index.mutable_guard_source_is_snapshot(decoder, instruction, slot, budget)? { return Ok(*scope); }
                if scope.binding(scopes, slot, budget)?.is_some_and(|visible| std::ptr::eq(visible, binding)) {
                    break (slot, binding.initializer);
                }
                let Some((initializer, initializer_scope)) = binding.initializer else { return Ok(*scope) };
                let proved_scope = expression_scopes.get(&initializer).ok_or_else(|| IrVerifyError::new("optional guard initializer has no lexical scope"))?;
                if proved_scope.frame != initializer_scope.frame || proved_scope.loop_depth != initializer_scope.loop_depth || proved_scope.error_boundary != initializer_scope.error_boundary {
                    return Err(IrVerifyError::new("optional guard initializer is outside its checked lexical scope"));
                }
                instruction = initializer;
            }
            schema::ExprView::ValueBlock { body, .. } => {
                let mut tail = None;
                for statement in body { budget.charge(1)?; tail = Some(statement?.raw() as usize); }
                let Some(tail) = tail else { return Ok(*scope) };
                let schema::StmtView::Value { value } = decoder.statement_view(tail)? else { return Ok(*scope) };
                instruction = value.raw() as usize;
            }
            _ => return Ok(*scope),
        }
    };
    budget.charge_scheme_clone(payload)?;
    let continuation = branch_scope(scope, scopes, budget)?;
    budget.charge(1)?;
    scopes.frames[continuation.frame].bindings.insert(slot, LocalBinding {
        ty: payload.clone(), mutable: false, initializer, access: BindingAccess::Value, capture_use: None,
    });
    Ok(continuation)
}

fn propagation_boundary<'a>(scope: &LexicalScope, scopes: &'a LexicalScopes) -> &'a PropagationBoundary {
    scope.error_boundary.map_or(&scopes.function_boundary, |index| &scopes.error_boundaries[index])
}

fn record_capture_transfers(
    store: &FullStore,
    decoder: &FullDecoder<'_>,
    scheme_scope: &SchemeScope,
    effect_scopes: &VerifiedSchemeScopes,
    wrapper_sites: &BTreeMap<usize, u32>,
    operation_sites: &BTreeMap<usize, u32>,
    instruction: usize,
    scope: &LexicalScope,
    scopes: &LexicalScopes,
    types: &BTreeMap<usize, SchemeType>,
    captures: &mut [producers::CaptureErrorRequest],
    budget: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    let PropagationBoundary::CaptureRelationship { instruction: capture, request, .. } = propagation_boundary(scope, scopes) else { return Ok(()) };
    let transfers = wrappers::actual_transfer(
        store,
        decoder,
        scheme_scope,
        effect_scopes,
        wrapper_sites.get(&instruction).copied(),
        operation_sites.get(&instruction).copied(),
        instruction,
        decoder.expression_view(instruction)?,
        types,
        budget,
    )?;
    if transfers.is_empty() { return Ok(()) }
    budget.charge(transfers.len())?;
    let request = captures.get_mut(*request).filter(|request| request.instruction == *capture && request.owner == decoder.owner)
        .ok_or_else(|| IrVerifyError::new("captured transfer has no actual capture owner"))?;
    request.transfers.extend(transfers.into_iter().map(|transfer| (instruction, transfer)));
    Ok(())
}

pub(super) fn record_width_join_matches(actual: BodyTypeRef<'_>, claimed: BodyTypeRef<'_>, budget: &mut SchemeInstantiationBudget, depth: usize) -> Result<bool, IrVerifyError> {
    if depth > 128 { return Err(IrVerifyError::new("generic record join nesting is too deep")); }
    budget.charge(1)?;
    if actual.validation().is_some() || claimed.validation().is_some() { return Ok(false); }
    if let Some(payload) = claimed.optional_payload() {
        return record_width_join_matches(actual.optional_payload().unwrap_or(actual), payload, budget, depth + 1);
    }
    let (Some((_, crate::sema::schemes::SchemeRowTail::Closed)), Some(_)) = (claimed.record_shape(), actual.record_shape()) else { return Ok(false) };
    let Some(names) = claimed.record_field_names() else { return Ok(false) };
    budget.charge(names.len())?;
    for name in names {
        let (Some(actual_field), Some(claimed_field)) = (actual.field(name), claimed.field(name)) else { return Ok(false) };
        let (actual_field, claimed_field) = (actual_field.materialize(budget)?, claimed_field.materialize(budget)?);
        if !body_type_matches(&actual_field, &claimed_field, budget)?
            && !record_width_join_matches(BodyTypeRef::Scheme(&actual_field), BodyTypeRef::Scheme(&claimed_field), budget, depth + 1)?
        { return Ok(false); }
    }
    Ok(true)
}

fn declare(scope: &LexicalScope, scopes: &mut LexicalScopes, slot: usize, ty: SchemeType, mutable: bool, initializer: Option<(usize, LexicalScope)>, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    if scope.binding(scopes, slot, budget)?.is_some() { return Err(IrVerifyError::new("generic declaration rewrites a visible slot")); }
    budget.charge(1)?;
    scopes.frames[scope.frame].bindings.insert(slot, LocalBinding { ty, mutable, initializer, access: BindingAccess::Value, capture_use: None });
    Ok(())
}

fn condition(types: &BTreeMap<usize, SchemeType>, instruction: usize, role: crate::sema::types::ConditionRole, budget: &mut SchemeInstantiationBudget) -> Result<(), IrVerifyError> {
    let ty = expression_type(types, instruction, budget)?.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic condition is not a ground truth value"))?;
    if !role.accepts(&ty) { return Err(IrVerifyError::new("generic condition disagrees with its control role")); }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum BodyTypeRef<'a> {
    Scheme(&'a SchemeType),
    Ground(&'a Type),
}

impl<'a> BodyTypeRef<'a> {
    pub(super) fn unvalidated(mut self) -> Self {
        loop {
            self = match self {
                Self::Scheme(SchemeType::Validated(_, base)) => Self::Scheme(base),
                Self::Scheme(SchemeType::Ground(ty)) => Self::Ground(ty),
                Self::Ground(Type::Validated(base)) => Self::Ground(base.base()),
                _ => return self,
            };
        }
    }

    pub(super) fn is_record(self) -> bool {
        matches!(self.unvalidated(), Self::Scheme(SchemeType::Record { .. }) | Self::Scheme(SchemeType::Ground(Type::Record(_))) | Self::Ground(Type::Record(_)))
    }

    pub(super) fn field(self, name: Name) -> Option<Self> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Record { fields, .. }) => fields.get(&name).map(Self::Scheme),
            Self::Scheme(SchemeType::Ground(ty)) => Self::Ground(ty).field(name),
            Self::Ground(Type::Record(fields)) => fields.get(&name).map(Self::Ground),
            _ => None,
        }
    }

    pub(super) fn list_item(self) -> Option<Self> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::List(item)) => Some(Self::Scheme(item)),
            Self::Ground(Type::List(item)) => Some(Self::Ground(item)),
            _ => None,
        }
    }

    pub(super) fn result_parts(self) -> Option<(Self, Self)> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Result(ok, error)) => Some((Self::Scheme(ok), Self::Scheme(error))),
            Self::Ground(Type::Result(ok, error)) => Some((Self::Ground(ok), Self::Ground(error))),
            _ => None,
        }
    }

    pub(super) fn map_parts(self) -> Option<(Self, Self)> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Map(key, value)) => Some((Self::Scheme(key), Self::Scheme(value))),
            Self::Ground(Type::Map(key, value)) => Some((Self::Ground(key), Self::Ground(value))),
            _ => None,
        }
    }

    pub(super) fn validation(self) -> Option<Validation> {
        match self {
            Self::Scheme(SchemeType::Validated(validation, _)) => Some(*validation),
            Self::Scheme(SchemeType::Ground(ty)) => Self::Ground(ty).validation(),
            Self::Ground(Type::Validated(ty)) => Some(ty.validation()),
            _ => None,
        }
    }

    pub(super) fn materialize(self, budget: &mut SchemeInstantiationBudget) -> Result<SchemeType, IrVerifyError> {
        match self {
            Self::Scheme(ty) => { budget.charge_scheme_clone(ty)?; Ok(ty.clone()) }
            Self::Ground(ty) => { budget.charge_clone(ty)?; Ok(SchemeType::Ground(ty.clone())) }
        }
    }
    pub(super) fn record_field_names(self) -> Option<Vec<Name>> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Record { fields, .. }) => Some(fields.keys().copied().collect()),
            Self::Ground(Type::Record(fields)) => Some(fields.keys().copied().collect()),
            _ => None,
        }
    }

    pub(super) fn optional_payload(self) -> Option<Self> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Optional(value)) => Some(Self::Scheme(value)),
            Self::Ground(Type::Optional(value)) => Some(Self::Ground(value)),
            _ => None,
        }
    }

    pub(super) fn record_shape(self) -> Option<(usize, crate::sema::schemes::SchemeRowTail)> {
        match self.unvalidated() {
            Self::Scheme(SchemeType::Record { fields, tail }) => Some((fields.len(), *tail)),
            Self::Ground(Type::Record(fields)) => Some((fields.len(), crate::sema::schemes::SchemeRowTail::Closed)),
            _ => None,
        }
    }

    pub(super) fn relationship(self) -> Option<crate::sema::types::SchemeCallableId> {
        match self {
            Self::Scheme(SchemeType::SchemeCallable(id)) | Self::Ground(Type::SchemeCallable(id)) => Some(*id),
            Self::Scheme(SchemeType::Ground(ty)) => Self::Ground(ty).relationship(),
            _ => None,
        }
    }

    pub(super) fn validated_base(self) -> Option<(Validation, Self)> {
        match self {
            Self::Scheme(SchemeType::Validated(validation, base)) => Some((*validation, Self::Scheme(base))),
            Self::Scheme(SchemeType::Ground(ty)) => Self::Ground(ty).validated_base(),
            Self::Ground(Type::Validated(ty)) => Some((ty.validation(), Self::Ground(ty.base()))),
            _ => None,
        }
    }

}

pub(super) fn record_path(ty: &SchemeType, path: &[Name], budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    let mut selected = BodyTypeRef::Scheme(ty);
    for &name in path {
        budget.charge(1)?;
        let Some(field) = selected.field(name) else { return Ok(None) };
        selected = field;
    }
    selected.materialize(budget).map(Some)
}

fn project(ty: &SchemeType, projection: super::super::CheckedValueProjection, budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    use super::super::CheckedValueProjection as P;
    if let P::Field(name) = projection { return record_path(ty, &[name], budget); }
    budget.charge(1)?;
    let selected = match (ty, projection) {
        (SchemeType::List(item) | SchemeType::Stream(item) | SchemeType::Set(item), P::Element | P::IterationItem) => Some(item.as_ref()),
        (SchemeType::Map(_, value), P::Element | P::IterationItem) => Some(value.as_ref()),
        (SchemeType::Result(ok, _), P::ResultPayload(true)) => Some(ok.as_ref()),
        (SchemeType::Result(_, error), P::ResultPayload(false)) => Some(error.as_ref()),
        _ => None,
    };
    if let Some(selected) = selected { budget.charge_scheme_clone(selected)?; return Ok(Some(selected.clone())); }
    let SchemeType::Ground(ty) = ty else { return Ok(None) };
    let selected = match (ty, projection) {
        (Type::Result(ok, _), P::ResultPayload(true)) => Some(ok.as_ref()),
        (Type::Result(_, error), P::ResultPayload(false)) => Some(error.as_ref()),
        _ => None,
    };
    if let Some(selected) = selected { budget.charge_clone(selected)?; return Ok(Some(SchemeType::Ground(selected.clone()))); }
    match projection {
        P::Element | P::IterationItem => {
            budget.charge_clone(ty)?;
            Ok(ty.iteration_item_type().map(SchemeType::Ground))
        }
        _ => Ok(None),
    }
}

fn iteration_item(store: &FullStore, scheme_scope: &SchemeScope, source: &SchemeType, instruction: usize, boundary: &PropagationBoundary, budget: &mut SchemeInstantiationBudget) -> Result<(SchemeType, Option<super::producers::StreamProducer>, Option<SchemeType>), IrVerifyError> {
    budget.charge(1)?;
    match source {
        SchemeType::Parameter(_) => {
            let iteration = iteration_contract(store, source, scheme_scope, budget)?;
            let propagated = match &iteration.policy {
                crate::sema::schemes::IterationPolicy::IterablePropagates(error) | crate::sema::schemes::IterationPolicy::PipelinePropagates(error) => {
                    body_propagated_error_matches_owner(store, Some(scheme_scope), error, boundary, budget)?;
                    budget.charge_scheme_clone(error)?;
                    Some(error.clone())
                }
                crate::sema::schemes::IterationPolicy::IterableInfallible | crate::sema::schemes::IterationPolicy::PipelineInfallible => None,
            };
            Ok((iteration.item, None, propagated))
        }
        SchemeType::Result(ok, error) => {
            body_propagated_error_matches_owner(store, Some(scheme_scope), error, boundary, budget)?;
            budget.charge_scheme_clone(error)?;
            let (item, stream) = direct_iteration_item(ok, super::producers::StreamProducer::ResultSuccess(instruction), budget)?;
            Ok((item, stream, Some((**error).clone())))
        }
        SchemeType::Ground(Type::Result(ok, error)) => {
            budget.charge_clone(error)?;
            let propagated = SchemeType::Ground((**error).clone());
            body_propagated_error_matches_owner(store, Some(scheme_scope), &propagated, boundary, budget)?;
            budget.charge_clone(error)?;
            budget.charge_clone(ok)?;
            let (item, stream) = direct_iteration_item(&SchemeType::Ground((**ok).clone()), super::producers::StreamProducer::ResultSuccess(instruction), budget)?;
            Ok((item, stream, Some(propagated)))
        }
        SchemeType::Validated(_, source) => iteration_item(store, scheme_scope, source, instruction, boundary, budget),
        _ => {
            let (item, stream) = direct_iteration_item(source, super::producers::StreamProducer::Value(instruction), budget)?;
            Ok((item, stream, None))
        }
    }
}

fn pipeline_iteration_item(store: &FullStore, scheme_scope: &SchemeScope, source: &SchemeType, instruction: usize, boundary: &PropagationBoundary, budget: &mut SchemeInstantiationBudget) -> Result<(SchemeType, Option<super::producers::StreamProducer>, Option<SchemeType>), IrVerifyError> {
    let direct = match BodyTypeRef::Scheme(source).unvalidated() {
        BodyTypeRef::Scheme(SchemeType::Result(ok, _)) => BodyTypeRef::Scheme(ok).unvalidated(),
        BodyTypeRef::Ground(Type::Result(ok, _)) => BodyTypeRef::Ground(ok).unvalidated(),
        direct => direct,
    };
    let pipeline = match direct {
        BodyTypeRef::Scheme(SchemeType::List(_) | SchemeType::Set(_) | SchemeType::Stream(_)) | BodyTypeRef::Ground(Type::List(_) | Type::Set(_) | Type::Stream(_)) => true,
        BodyTypeRef::Scheme(direct @ SchemeType::Parameter(_)) => iteration_contract(store, direct, scheme_scope, budget)?.policy.is_pipeline(),
        _ => false,
    };
    if !pipeline { return Err(IrVerifyError::new("generic pipeline source has no pipeline contract")); }
    iteration_item(store, scheme_scope, source, instruction, boundary, budget)
}

fn direct_iteration_item(source: &SchemeType, stream_source: super::producers::StreamProducer, budget: &mut SchemeInstantiationBudget) -> Result<(SchemeType, Option<super::producers::StreamProducer>), IrVerifyError> {
    budget.charge(1)?;
    match source {
        SchemeType::Stream(item) => { budget.charge_scheme_clone(item)?; Ok(((**item).clone(), Some(stream_source))) }
        SchemeType::List(item) | SchemeType::Set(item) => { budget.charge_scheme_clone(item)?; Ok(((**item).clone(), None)) }
        SchemeType::Map(key, value) => {
            budget.charge_scheme_clone(key)?;
            budget.charge_scheme_clone(value)?;
            budget.charge(2)?;
            Ok((SchemeType::Record { fields: BTreeMap::from([(Name::intern("key"), (**key).clone()), (Name::intern("value"), (**value).clone())]), tail: crate::sema::schemes::SchemeRowTail::Closed }, None))
        }
        SchemeType::Validated(_, source) => direct_iteration_item(source, stream_source, budget),
        SchemeType::Ground(source) => {
            if matches!(source.unvalidated(), Type::Result(_, _)) { return Err(IrVerifyError::new("generic iteration source has no iterable contract")); }
            budget.charge_clone(source)?;
            source.iteration_item_type().map(|item| (SchemeType::Ground(item), matches!(source.unvalidated(), Type::Stream(_)).then_some(stream_source))).ok_or_else(|| IrVerifyError::new("generic iteration source has no iterable contract"))
        }
        _ => Err(IrVerifyError::new("generic iteration source has no iterable contract")),
    }
}

fn target_bindings(target: super::super::decode::CompTargetView<'_>, source: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<BTreeMap<usize, SchemeType>, IrVerifyError> {
    let mut bindings = BTreeMap::new();
    let work = RefCell::new(budget);
    FullDecoder::visit_comp_target_evidence(target, BodyTypeRef::Scheme(source),
        |source| if source.is_record() { Ok(()) } else { Err(IrVerifyError::new("generic record target has no record source")) },
        |source, name| Ok(source.field(name)),
        |slot, source| { bindings.insert(slot, source.materialize(&mut work.borrow_mut())?); Ok(()) },
        |amount| work.borrow_mut().charge(amount))?;
    Ok(bindings)
}

fn comprehension_scope(
    store: &FullStore, types: &BTreeMap<usize, SchemeType>, scheme_scope: &SchemeScope,
    mut qualifiers: super::super::decode::ListView<'_, crate::runtime::eval::LoweredCompQualifier>,
    scope: &LexicalScope, scopes: &mut LexicalScopes, slot_count: usize,
    writers: &mut BTreeMap<usize, SchemeType>,
    pending: &mut Vec<Obligation>, stream_iterations: &mut Vec<(super::producers::StreamProducer, PropagationBoundary)>,
    completion_group: Option<u32>,
    completion_contributions: &mut Vec<crate::sema::wrapper_operation::WrapperCompletionContribution<SchemeType>>,
    budget: &mut SchemeInstantiationBudget,
) -> Result<(LexicalScope, Option<Validation>), IrVerifyError> {
    let count = qualifiers.len();
    if count == 0 { return Err(IrVerifyError::new("comprehension has no iteration source")); }
    let mut current = *scope;
    let mut mapped_validation = None;
    let mut position = 0;
    while qualifiers.len() != 0 {
        budget.charge(1)?;
        match qualifiers.next().ok_or_else(|| IrVerifyError::new("comprehension qualifier is absent"))?? {
            super::super::decode::CompQualifierView::For { target, iter, .. } => {
                let instruction = iter.raw() as usize;
                let source = expression_type(types, instruction, budget)?;
                if count == 1 { mapped_validation = BodyTypeRef::Scheme(&source).validation().filter(|validation| validation.survives_mapping()); }
                let (item, stream_source, propagated_error) = iteration_item(store, scheme_scope, &source, instruction, propagation_boundary(&current, scopes), budget)?;
                if completion_group.is_some() && current.error_boundary.is_none()
                    && let Some(error) = propagated_error
                {
                    push_completion_contribution(completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                }
                if let Some(source) = stream_source { budget.charge(1)?; stream_iterations.push((source, propagation_boundary(&current, scopes).clone())); }
                pending.push(Obligation::Expression(instruction, current));
                let bindings = target_bindings(target, &item, budget)?;
                current = branch_scope(&current, scopes, budget)?;
                for (slot, ty) in bindings {
                    budget.charge_scheme_clone(&ty)?;
                    if slot >= slot_count || writers.insert(slot, ty.clone()).is_some() { return Err(IrVerifyError::new("generic comprehension binding slot is duplicated or out of bounds")); }
                    declare(&current, scopes, slot, ty, false, None, budget)?;
                }
            }
            super::super::decode::CompQualifierView::If { condition: value, .. } => {
                if position == 0 { return Err(IrVerifyError::new("comprehension does not start with an iteration source")); }
                let instruction = value.raw() as usize;
                condition(types, instruction, crate::sema::types::ConditionRole::Control, budget)?;
                pending.push(Obligation::Expression(instruction, current));
            }
        }
        position += 1;
    }
    Ok((current, mapped_validation))
}

fn pipeline_callback_scope(
    scope: &LexicalScope, scopes: &mut LexicalScopes, slot: usize, item: &SchemeType,
    slot_count: usize, writers: &mut BTreeMap<usize, SchemeType>, budget: &mut SchemeInstantiationBudget,
) -> Result<LexicalScope, IrVerifyError> {
    budget.charge_scheme_clone(item)?;
    if slot >= slot_count || writers.insert(slot, item.clone()).is_some() { return Err(IrVerifyError::new("generic pipeline item slot is duplicated or out of bounds")); }
    let inner = branch_scope(scope, scopes, budget)?;
    budget.charge_scheme_clone(item)?;
    declare(&inner, scopes, slot, item.clone(), false, None, budget)?;
    Ok(inner)
}

fn pipeline_configuration_bool(
    decoder: &FullDecoder<'_>, mut instruction: usize, name: &str,
    expression_scopes: &BTreeMap<usize, LexicalScope>, scopes: &LexicalScopes,
    budget: &mut SchemeInstantiationBudget,
) -> Result<Option<bool>, IrVerifyError> {
    let mut field = Some(Name::intern(name));
    let mut seen = BTreeSet::new();
    loop {
        budget.charge(1)?;
        if !seen.insert(instruction) { return Err(IrVerifyError::new("pipeline configuration origin is cyclic")); }
        match decoder.expression_view(instruction)? {
            schema::ExprView::Param(slot) => {
                let scope = expression_scopes.get(&instruction).ok_or_else(|| IrVerifyError::new("pipeline configuration has no proved lexical scope"))?;
                let binding = scope.binding(scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("pipeline configuration reads an unbound slot"))?;
                if binding.mutable { return Ok(None); }
                let Some((value, _)) = binding.initializer else { return Ok(None); };
                instruction = value;
            }
            schema::ExprView::ValueBlock { body, .. } => {
                let mut tail = None;
                for statement in body { budget.charge(1)?; tail = Some(statement?.raw() as usize); }
                let Some(tail) = tail else { return Ok(None); };
                let schema::StmtView::Value { value } = decoder.statement_view(tail)? else { return Ok(None); };
                instruction = value.raw() as usize;
            }
            schema::ExprView::Record(entries) if field.is_some() => {
                let mut selected = None;
                let mut names = BTreeSet::new();
                for entry in entries {
                    budget.charge(1)?;
                    let super::super::decode::RecordEntryView::Field(name, value) = entry? else { return Ok(None); };
                    if !names.insert(name) { return Err(IrVerifyError::new("pipeline configuration repeats a field")); }
                    if Some(name) == field { selected = Some(value.raw() as usize); }
                }
                let Some(value) = selected else { return Ok(None); };
                instruction = value;
                field = None;
            }
            schema::ExprView::Bool(value) if field.is_none() => return Ok(Some(value)),
            _ => return Ok(None),
        }
    }
}

fn assignment_replacement(
    actual: &SchemeType, expected: &SchemeType, op: crate::syntax::node::AssignOp,
    check: Option<super::super::decode::TypeCheckView<'_>>, known_argument_assignment: bool,
    budget: &mut SchemeInstantiationBudget,
) -> Result<(), IrVerifyError> {
    use crate::syntax::node::{AssignOp, BinaryOp};
    let result = if op == AssignOp::Set {
        budget.charge_scheme_clone(actual)?;
        actual.clone()
    } else if op == AssignOp::Add && BodyTypeRef::Scheme(expected).list_item().is_some() {
        let left = BodyTypeRef::Scheme(expected).unvalidated().materialize(budget)?;
        let right = BodyTypeRef::Scheme(actual).unvalidated().materialize(budget)?;
        if !body_types_equal(&left, &right)
            || BodyTypeRef::Scheme(expected).validation().is_some_and(|validation| !validation.survives_concatenation())
        { return Err(IrVerifyError::new("generic compound assignment changes its list domain")); }
        budget.charge_scheme_clone(expected)?;
        expected.clone()
    } else {
        budget.charge_scheme_clone(expected)?;
        budget.charge_scheme_clone(actual)?;
        let left = expected.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic compound assignment has no closed operator domain"))?;
        let right = actual.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic compound assignment has no closed operand domain"))?;
        let binary = match op { AssignOp::Set => unreachable!(), AssignOp::Add => BinaryOp::Add, AssignOp::Sub => BinaryOp::Sub, AssignOp::Mul => BinaryOp::Mul, AssignOp::Div => BinaryOp::Div, AssignOp::Rem => BinaryOp::Rem };
        SchemeType::Ground(FullDecoder::checked_binary_result_type(binary, left.unvalidated(), right.unvalidated()).ok_or_else(|| IrVerifyError::new("generic compound assignment has incompatible operands"))?)
    };
    if let Some(check) = check {
        let checked = check.ty.materialize()?;
        if check.schema.is_some() || expected.closed_ground_type().as_ref() != Some(&checked)
            || !body_type_matches_ground(&result, &checked) || !checked.has_unsigned_constraint()
        { return Err(IrVerifyError::new("generic assignment has an invalid storage check")); }
    } else if !(known_argument_assignment || body_type_matches(&result, expected, budget)?)
        || expected.closed_ground_type().is_some_and(|expected| expected.has_unsigned_constraint() && result.closed_ground_type() != Some(expected))
    { return Err(IrVerifyError::new("generic assignment disagrees with its invariant slot contract")); }
    Ok(())
}

fn subject_after_pattern(decoder: &FullDecoder<'_>, pattern: u32, guarded: bool, subject: SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<SchemeType, IrVerifyError> {
    budget.charge(1)?;
    if !decoder.pattern_excludes_null(pattern, guarded)? { return Ok(subject); }
    Ok(match subject {
        SchemeType::Optional(inner) => *inner,
        SchemeType::Ground(Type::Optional(inner)) => SchemeType::Ground(*inner),
        other => other,
    })
}

fn pattern_scope(decoder: &FullDecoder<'_>, pattern: u32, subject: &SchemeType, scope: &LexicalScope, scopes: &mut LexicalScopes, slot_count: usize, writers: &mut BTreeMap<usize, SchemeType>, budget: &mut SchemeInstantiationBudget) -> Result<LexicalScope, IrVerifyError> {
    let mut bindings = BTreeMap::new();
    let ground = subject.closed_ground_type();
    let work = RefCell::new(budget);
    decoder.visit_pattern_evidence(pattern, ground.as_ref(), Some(subject.clone()),
        |ty, step| {
            let Some(ty) = ty else { return Ok(None) };
            project(ty, step, &mut work.borrow_mut())
        },
        |slot, actual, projected| {
            if slot >= slot_count { return Err(IrVerifyError::new("generic pattern slot is out of bounds")); }
            let ty = match actual { Some(actual) => SchemeType::Ground(actual.clone()), None => projected.clone().ok_or_else(|| IrVerifyError::new("generic pattern binding has no authenticated projection"))? };
            work.borrow_mut().charge_scheme_clone(&ty)?;
            if let Some(previous) = bindings.insert(slot, ty.clone()) && previous != ty { return Err(IrVerifyError::new("generic pattern alternatives disagree on a binding")); }
            Ok(())
        },
        |view, actual, projected| {
            let ty = actual.cloned().or_else(|| projected.as_ref().and_then(SchemeType::closed_ground_type));
            match view {
                schema::PatternView::Literal(value) => {
                    if ty.is_none() && matches!(projected, Some(SchemeType::Optional(_) | SchemeType::Parameter(_))) && value.is_null()? { return Ok(()); }
                    let ty = ty.ok_or_else(|| IrVerifyError::new("generic literal pattern has no ground subject"))?;
                    let ty = match ty { Type::Optional(payload) if !value.is_null()? => *payload, ty => ty };
                    value.with_scalar_view(|amount| work.borrow_mut().charge(amount), |value| {
                        if crate::runtime::eval::type_view::value_matches_static_type(value, &ty) { Ok(()) } else { Err(IrVerifyError::new("generic literal pattern disagrees with its subject")) }
                    })?;
                }
                schema::PatternView::List { .. } if !matches!(projected, Some(SchemeType::List(_))) && !matches!(ty, Some(Type::List(_))) => return Err(IrVerifyError::new("generic list pattern has no list subject")),
                schema::PatternView::RecordTest { .. } if !matches!(projected, Some(SchemeType::Record { .. })) && !matches!(ty, Some(Type::Record(_))) => return Err(IrVerifyError::new("generic record pattern has no record subject")),
                schema::PatternView::ResultTest { .. } | schema::PatternView::ResultOk { .. } | schema::PatternView::ResultErr { .. } if !matches!(projected, Some(SchemeType::Result(_, _))) && !matches!(ty, Some(Type::Result(_, _))) => return Err(IrVerifyError::new("generic result pattern has no result subject")),
                _ => {}
            }
            Ok(())
        },
        |amount| work.borrow_mut().charge(amount))?;
    let result = branch_scope(scope, scopes, &mut work.borrow_mut())?;
    for (slot, ty) in bindings {
        if writers.insert(slot, ty.clone()).is_some() { return Err(IrVerifyError::new("generic pattern slot has multiple declarations")); }
        declare(&result, scopes, slot, ty, false, None, &mut work.borrow_mut())?;
    }
    Ok(result)
}

fn pattern_condition_scope(
    store: &FullStore, scheme_scope: &SchemeScope, decoder: &FullDecoder<'_>, instruction: usize, captures: super::super::decode::ListView<'_, usize>,
    types: &BTreeMap<usize, SchemeType>, scope: &LexicalScope, scopes: &mut LexicalScopes,
    slot_count: usize, writers: &mut BTreeMap<usize, SchemeType>, pending: &mut Vec<Obligation>,
    visited: &mut BTreeSet<usize>, expression_scopes: &mut BTreeMap<usize, LexicalScope>,
    budget: &mut SchemeInstantiationBudget,
) -> Result<LexicalScope, IrVerifyError> {
    condition(types, instruction, crate::sema::types::ConditionRole::Control, budget)?;
    budget.charge(captures.len())?;
    let mut declared = BTreeSet::new();
    for slot in captures {
        if !declared.insert(slot?) { return Err(IrVerifyError::new("generic pattern condition repeats a capture")); }
    }
    let optional = decoder.checked_optional_binding_source(instruction, &mut |amount| budget.charge(amount))?;
    let binding_view = match optional {
        Some(source) => scheme_scope.pattern_binding_view(store, decoder, instruction, source, &expression_type(types, source, budget)?, budget)?,
        None => None,
    };
    let optional_predicate = declared.is_empty() && optional.is_some();
    if declared.is_empty() && binding_view.is_none() && !optional_predicate {
        pending.push(Obligation::Expression(instruction, *scope));
        return branch_scope(scope, scopes, budget);
    }
    let schema::ExprView::MatchExpr { value, arms, .. } = decoder.expression_view(instruction)? else { return Err(IrVerifyError::new("generic pattern condition has no match producer")) };
    if expression_type(types, instruction, budget)?.closed_ground_type() != Some(Type::Bool) { return Err(IrVerifyError::new("generic pattern condition has no boolean result")); }
    if !visited.insert(instruction) { return Err(IrVerifyError::new("generic pattern condition is shared or cyclic")); }
    expression_scopes.insert(instruction, *scope);
    let mut subject = expression_type(types, value.raw() as usize, budget)?;
    let mut selected = None;
    for (position, arm) in arms.enumerate() {
        budget.charge(1)?;
        let (pattern, guard, result) = arm?;
        if guard.is_some() { return Err(IrVerifyError::new("generic pattern condition has an unowned guard")); }
        let schema::ExprView::Bool(success) = decoder.expression_view(result.raw() as usize)? else { return Err(IrVerifyError::new("generic pattern condition has a nonliteral result")) };
        let pattern_subject = match (&binding_view, position) {
            (Some(_), 0) => &SchemeType::Ground(Type::Null),
            (None, 0) if optional_predicate => &SchemeType::Ground(Type::Null),
            (Some(view), 1) => view,
            _ => &subject,
        };
        let inner = pattern_scope(decoder, pattern.raw(), pattern_subject, scope, scopes, slot_count, writers, budget)?;
        let bindings = &scopes.frames[inner.frame].bindings;
        budget.charge(bindings.len())?;
        if success {
            if bindings.keys().copied().collect::<BTreeSet<_>>() != declared || selected.replace(inner).is_some() { return Err(IrVerifyError::new("generic pattern condition captures disagree with its success producer")); }
        } else if !bindings.is_empty() {
            return Err(IrVerifyError::new("generic pattern condition binds on failure"));
        }
        if expression_type(types, result.raw() as usize, budget)?.closed_ground_type() != Some(Type::Bool) { return Err(IrVerifyError::new("generic pattern condition arm has no boolean contract")); }
        pending.push(Obligation::Expression(result.raw() as usize, inner));
        if binding_view.is_none() { subject = subject_after_pattern(decoder, pattern.raw(), false, subject, budget)?; }
    }
    pending.push(Obligation::Expression(value.raw() as usize, *scope));
    selected.ok_or_else(|| IrVerifyError::new("generic pattern condition has no successful capture producer"))
}

pub(super) struct BodyProof {
    pub(super) expressions: BTreeSet<usize>,
    pub(super) writers: BTreeMap<usize, SchemeType>,
    pub(super) statements: BTreeSet<usize>,
    pub(super) streams: Vec<(super::producers::StreamProducer, PropagationBoundary)>,
    pub(super) captures: Vec<producers::CaptureErrorRequest>,
    pub(super) applications: BTreeSet<usize>,
    pub(super) checked_accumulators: Vec<usize>,
    pub(super) completion_contributions: Vec<crate::sema::wrapper_operation::WrapperCompletionContribution<SchemeType>>,
    pub(super) callable_projections: Vec<(usize, Type)>,
}


fn context_scope_has_known_escape(ty: &SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<bool, IrVerifyError> {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        budget.charge(1)?;
        match ty {
            SchemeType::Ground(ty) => {
                budget.charge_clone(ty)?;
                if !ty.can_escape_context_scope() { return Ok(true); }
            }
            SchemeType::Stream(_) => return Ok(true),
            SchemeType::List(inner) | SchemeType::Optional(inner) | SchemeType::Validated(_, inner) => pending.push(inner),
            SchemeType::Map(_, value) => pending.push(value),
            SchemeType::Result(ok, error) => { pending.push(ok); pending.push(error); }
            SchemeType::Record { fields, .. } => { budget.charge(fields.len())?; pending.extend(fields.values()); }
            SchemeType::Union(members) => { budget.charge(members.len())?; pending.extend(members); }
            SchemeType::SchemeCallable(_) | SchemeType::Parameter(_) | SchemeType::Callable { .. } | SchemeType::Set(_) => {},
        }
    }
    Ok(false)
}

fn scoped_block_value(store: &FullStore, statements: &[usize], payload: SchemeType, budget: &mut SchemeInstantiationBudget) -> Result<Option<SchemeType>, IrVerifyError> {
    if statements.last().is_some_and(|statement| store.tags[*statement] == FullTag::StmtValue) { return Ok(Some(payload)); }
    if !body_type_matches(&SchemeType::Ground(Type::Unit), &payload, budget)? {
        return Err(IrVerifyError::new("generic scoped block fallthrough disagrees with its value contract"));
    }
    Ok(None)
}

pub(super) fn verify_body(
    store: &FullStore, decoder: &FullDecoder<'_>, types: &BTreeMap<usize, SchemeType>,
    noncompleting: &BTreeSet<usize>,
    constructors: &super::constructors::ConstructorFacts,
    operation_sites: &BTreeMap<usize, u32>,
    method_sites: &BTreeMap<usize, u32>,
    wrapper_sites: &BTreeMap<usize, u32>,
    completion_sources: &mut BTreeMap<usize, super::super::schemes::FullSchemeBodyCompletionSource>,
    tails: &mut BTreeMap<usize, SchemeType>, declarations: &mut BTreeMap<usize, (SchemeType, bool)>, assignment_types: &mut BTreeMap<usize, SchemeType>,
    slots: BTreeMap<usize, InitialBinding>, scheme_scope: &SchemeScope, effect_scopes: &VerifiedSchemeScopes, expected_return: &SchemeType, completion_group: Option<u32>, statements: Vec<usize>,
    analysis: &super::super::IndexedReturnAnalysis, producer_index: &super::producers::GroundProducerIndex, registered: &mut BTreeSet<u32>, budget: &mut SchemeInstantiationBudget, constant_budget: &mut SchemeInstantiationBudget,
) -> Result<BodyProof, IrVerifyError> {
    let mut checked_accumulators = Vec::new();
    let slot_count = decoder.slot_count as usize;
    for binding in slots.values() { budget.charge_scheme_clone(&binding.ty)?; }
    let mut writers = slots.iter().map(|(&slot, binding)| (slot, binding.ty.clone())).collect::<BTreeMap<_, _>>();
    let function_boundary = PropagationBoundary::for_scheme_function(store, decoder.owner, expected_return, scheme_scope, completion_group, budget)?;
    let namespace_slots = slots.iter().filter_map(|(&slot, binding)| (binding.access == BindingAccess::StaticCallableNamespace).then_some(slot)).collect::<BTreeSet<_>>();
    let mut scopes = LexicalScopes { frames: vec![LexicalFrame { parent: None, bindings: slots.into_iter().map(|(slot, binding)| (slot, LocalBinding { ty: binding.ty, mutable: binding.mutable, initializer: None, access: binding.access, capture_use: binding.capture_use })).collect() }], error_boundaries: Vec::new(), function_boundary };
    let scope = LexicalScope { frame: 0, loop_depth: 0, error_boundary: None };
    let owner = IrFunctionId::from_raw(decoder.owner).ok_or_else(|| IrVerifyError::new("generic body has no function owner"))?;
    let function = store.functions.get(owner.index()).ok_or_else(|| IrVerifyError::new("generic default has no function owner"))?;
    let stream_item = if store.function_metadata.get(owner.index()).is_some_and(|metadata| metadata.callable_kind == crate::sema::types::CallableKind::Stream) {
        Some(match expected_return {
            SchemeType::Stream(item) => { budget.charge_scheme_clone(item)?; (**item).clone() }
            SchemeType::Ground(Type::Stream(item)) => { budget.charge_clone(item)?; SchemeType::Ground((**item).clone()) }
            _ => return Err(IrVerifyError::new("generic stream owner has no stream item contract")),
        })
    } else { None };
    let parameter_count = function.params.bounds(store.params.len()).ok_or_else(|| IrVerifyError::new("generic default parameter range is invalid"))?.len();
    let mut default_bindings = BTreeMap::new();
    for (&slot, binding) in &scopes.frames[0].bindings {
        if slot >= parameter_count {
            budget.charge_scheme_clone(&binding.ty)?;
            default_bindings.insert(slot, LocalBinding { ty: binding.ty.clone(), mutable: binding.mutable, initializer: None, access: binding.access, capture_use: binding.capture_use });
        }
    }
    let default_scope = LexicalScope { frame: scopes.frames.len(), loop_depth: 0, error_boundary: None };
    scopes.frames.push(LexicalFrame { parent: None, bindings: default_bindings });
    let mut pending = vec![Obligation::Block { statements: statements.into(), position: 0, scope, value: None }];
    let mut visited = BTreeSet::new();
    let mut visited_statements = BTreeSet::new();
    let mut stream_iterations = Vec::new();
    let mut batch_argv_checks = Vec::new();
    let mut captures = Vec::new();
    let mut callable_projections = Vec::new();
    let mut projected_namespaces = BTreeSet::new();
    let mut applications = BTreeSet::new();
    let mut application_returns = BTreeSet::new();
    let mut completion_contributions = Vec::new();
    let mut expression_scopes = BTreeMap::new();
    let mut return_origins = BTreeMap::new();
    while let Some(obligation) = pending.pop() {
        budget.charge(1)?;
        match obligation {
            Obligation::GuardPublish { statements, position, scope, value, bindings, source, actual, payload } => {
                let scope = optional_guard_continuation(&scope, &mut scopes, decoder, source, &actual, &payload, &expression_scopes, &visited, producer_index, budget)?;
                pending.push(Obligation::Publish { statements, position, scope, value, bindings });
            }
            Obligation::Publish { statements, position, scope, value, bindings } => {
                for (slot, ty, mutable, initializer) in bindings { declare(&scope, &mut scopes, slot, ty, mutable, initializer.map(|initializer| (initializer, scope)), budget)?; }
                pending.push(Obligation::Block { statements, position, scope, value });
            }
            Obligation::ApplicationReturn { instruction, value, site } => {
                if application_return_origin(store, decoder, value, &expression_scopes, &scopes, types, scheme_scope, expected_return, &mut return_origins, budget)? != Some(site.application) {
                    return Err(IrVerifyError::new("application return disagrees with its actual producer or envelope"));
                }
                if !application_returns.insert(instruction) { return Err(IrVerifyError::new("application return is duplicated")); }
            }
            Obligation::Expression(instruction, scope) => {
                let active_scheme_scope = scheme_scope.at_instruction(instruction)?;
                let scheme_scope = &active_scheme_scope;
                budget.charge(1)?;
                expression_scopes.insert(instruction, scope);
                let completion_only = noncompleting.contains(&instruction);
                let claimed = if completion_only {
                    budget.charge(decoder.instruction_range.len())?;
                    let can_complete = match decoder.expression_view(instruction)? {
                        schema::ExprView::ListPipeline { input, mut stages, .. } => {
                            let prefix = producer_index.prefix_context(decoder.owner, &decoder.instruction_range)?;
                            let mut query = super::super::IndexedCardinalityQuery::with_prefix(decoder, prefix);
                            let completes = super::super::indexed_pipeline_can_complete_with_query(decoder, input.raw(), &mut stages, &mut query)?;
                            budget.charge(query.memo.len())?;
                            completes
                        }
                        _ => super::super::indexed_expr_can_complete(decoder, instruction, 0)?,
                    };
                    if can_complete { return Err(IrVerifyError::new("generic completion fact can produce a value")); }
                    None
                } else { Some(expression_type(types, instruction, budget)?) };
                match decoder.expression_view(instruction)? {
                    schema::ExprView::ValueBlock { body, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: branch_scope(&scope, &mut scopes, budget)?, value: claimed });
                    }
                    schema::ExprView::ListPipeline { input, mut stages, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let source = expression_type(types, input.raw() as usize, budget)?;
                        let position = super::super::decode::ListView::position(&stages);
                        let first = stages.next_with_id().transpose()?;
                        stages.resume(position)?;
                        let adapter = first.is_some_and(|stage| matches!(stage.view, super::super::StageView::TextLines | super::super::StageView::BytesChunks { .. } | super::super::StageView::JsonLines));
                        let (item, stream, propagated_error) = if adapter {
                            budget.charge_scheme_clone(&source)?;
                            (source.clone(), None, None)
                        } else { pipeline_iteration_item(store, scheme_scope, &source, input.raw() as usize, propagation_boundary(&scope, &scopes), budget)? };
                        if completion_group.is_some() && scope.error_boundary.is_none()
                            && let Some(error) = propagated_error
                        {
                            push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                        }
                        let mut item = Some(item);
                        let mut terminal = None;
                        let mut stage_ids = Vec::new();
                        while let Some(stage) = stages.next_with_id() {
                            budget.charge(1)?;
                            if terminal.is_some() { return Err(IrVerifyError::new("generic pipeline continues after a terminal stage")); }
                            let stage = stage?;
                            stage_ids.push(stage.id.raw());
                            let each = matches!(&stage.view, super::super::StageView::Each { .. });
                            match stage.view {
                                super::super::StageView::TextLines | super::super::StageView::BytesChunks { .. } | super::super::StageView::JsonLines => {
                                    if stage_ids.len() != 1 { return Err(IrVerifyError::new("generic pipeline adapter is not the first stage")); }
                                    let input_type = if matches!(stage.view, super::super::StageView::BytesChunks { .. }) { Type::Bytes } else { Type::Str };
                                    if !body_type_matches(&source, &SchemeType::Ground(input_type), budget)? { return Err(IrVerifyError::new("generic pipeline adapter has the wrong source type")); }
                                    if let super::super::StageView::BytesChunks { size } = stage.view {
                                        if !body_type_matches(&expression_type(types, size.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic byte chunk size is not Int")); }
                                        pending.push(Obligation::Expression(size.raw() as usize, scope));
                                    }
                                    item = Some(SchemeType::Ground(match stage.view { super::super::StageView::TextLines => Type::Str, super::super::StageView::BytesChunks { .. } => Type::Bytes, _ => Type::Any }));
                                }
                                super::super::StageView::Map { slot, value }
                                | super::super::StageView::ParMap { slot, value, .. } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    if let super::super::StageView::ParMap { jobs: Some(jobs), .. } = stage.view {
                                        if !body_type_matches(&expression_type(types, jobs.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic parallel pipeline jobs is not Int")); }
                                        pending.push(Obligation::Expression(jobs.raw() as usize, scope));
                                    }
                                    item = if noncompleting.contains(&(value.raw() as usize)) {
                                        None
                                    } else { Some(expression_type(types, value.raw() as usize, budget)?) };
                                    if item.as_ref().is_some_and(|item| matches!(BodyTypeRef::Scheme(item).unvalidated(), BodyTypeRef::Ground(Type::Unit))) { return Err(IrVerifyError::new("generic map callback has no value result")); }
                                    if matches!(stage.view, super::super::StageView::ParMap { settle: true, .. })
                                        && item.as_ref().is_some_and(|item| !matches!(item, SchemeType::Result(..) | SchemeType::Ground(Type::Result(..))))
                                    {
                                        return Err(IrVerifyError::new("settled par-map item is not a Result"));
                                    }
                                    pending.push(Obligation::Expression(value.raw() as usize, inner));
                                }
                                super::super::StageView::GroupBy { slot, key }
                                | super::super::StageView::UniqueBy { slot, key }
                                | super::super::StageView::SortBy { slot, key, .. }
                                | super::super::StageView::CountBy { slot, key } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    let key_type = expression_type(types, key.raw() as usize, budget)?;
                                    match stage.view {
                                        super::super::StageView::SortBy { descending, .. } => {
                                            super::operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::SortKey, &key_type, budget)?;
                                            if let Some(descending) = descending {
                                                if !body_type_matches(&expression_type(types, descending.raw() as usize, budget)?, &SchemeType::Ground(Type::Bool), budget)? { return Err(IrVerifyError::new("generic sort direction is not Bool")); }
                                                pending.push(Obligation::Expression(descending.raw() as usize, scope));
                                            }
                                        }
                                        super::super::StageView::GroupBy { .. } => {
                                            budget.charge_scheme_clone(pipeline_item_value(&item)?)?;
                                            budget.charge(4)?;
                                            item = Some(SchemeType::Record { fields: BTreeMap::from([(Name::intern("key"), key_type), (Name::intern("items"), SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())))]), tail: crate::sema::schemes::SchemeRowTail::Closed });
                                        }
                                        super::super::StageView::CountBy { .. } => {
                                            super::operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::CountKey, &key_type, budget)?;
                                            budget.charge(3)?;
                                            terminal = Some(SchemeType::Map(Box::new(SchemeType::Ground(Type::Str)), Box::new(SchemeType::Ground(Type::Int))));
                                        }
                                        _ => {}
                                    }
                                    pending.push(Obligation::Expression(key.raw() as usize, inner));
                                }
                                super::super::StageView::Each { slot, body }
                                | super::super::StageView::Tee { slot, body } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                                    budget.charge(statements.len())?;
                                    pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                                    if each { terminal = Some(SchemeType::Ground(Type::Unit)); }
                                }
                                super::super::StageView::Fold { acc_slot, item_slot, initial, body, value } => {
                                    let accumulator = expression_type(types, initial.raw() as usize, budget)?;
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, acc_slot, &accumulator, slot_count, &mut writers, budget)?;
                                    let inner = pipeline_callback_scope(&inner, &mut scopes, item_slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    if !body_type_matches(&expression_type(types, value.raw() as usize, budget)?, &accumulator, budget)? { return Err(IrVerifyError::new("generic fold callback disagrees with its accumulator")); }
                                    pending.push(Obligation::Expression(initial.raw() as usize, scope));
                                    if body.len() != 0 { return Err(IrVerifyError::new("generic fold callback has detached statements")); }
                                    pending.push(Obligation::Expression(value.raw() as usize, inner));
                                    terminal = Some(accumulator);
                                }
                                super::super::StageView::ReduceBy { item_slot, ref body, value, .. }
                                | super::super::StageView::ReduceByConfigured { item_slot, ref body, value, .. } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, item_slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    let row = expression_type(types, value.raw() as usize, budget)?;
                                    let row = BodyTypeRef::Scheme(&row).unvalidated();
                                    if row.record_shape().is_none() || row.field(Name::intern("key")).is_none() { return Err(IrVerifyError::new("generic reduce-by callback has no key record")); }
                                    let value_type = row.field(Name::intern("value")).ok_or_else(|| IrVerifyError::new("generic reduce-by callback has no value field"))?.materialize(budget)?;
                                    let static_extremum = match stage.view {
                                        super::super::StageView::ReduceBy { op, .. } => matches!(op, crate::runtime::eval::ReduceByOp::Min | crate::runtime::eval::ReduceByOp::Max),
                                        super::super::StageView::ReduceByConfigured { configuration, .. } => {
                                            if let schema::ExprView::Record(entries) = decoder.expression_view(configuration.raw() as usize)? {
                                                let mut selected = false;
                                                for entry in entries {
                                                    budget.charge(1)?;
                                                    if let super::super::decode::RecordEntryView::Field(name, value) = entry?
                                                        && matches!(name.as_str().as_str(), "min" | "max")
                                                        && matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Bool(true))
                                                    { selected = true; }
                                                }
                                                selected
                                            } else { false }
                                        }
                                        _ => false,
                                    };
                                    if static_extremum {
                                        super::operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::MinMaxItem, &value_type, budget)?;
                                    }
                                    match stage.view {
                                        super::super::StageView::ReduceBy { jobs: Some(jobs), .. } => {
                                            if !body_type_matches(&expression_type(types, jobs.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic reduce-by jobs is not Int")); }
                                            pending.push(Obligation::Expression(jobs.raw() as usize, scope));
                                        }
                                        super::super::StageView::ReduceByConfigured { configuration, .. } => {
                                            let ty = expression_type(types, configuration.raw() as usize, budget)?;
                                            let configuration_type = BodyTypeRef::Scheme(&ty).unvalidated();
                                            let Some((size, SchemeRowTail::Closed)) = configuration_type.record_shape() else { return Err(IrVerifyError::new("generic reduce-by configuration has no closed record")); };
                                            let mut fields = 0;
                                            for (name, expected) in [("sum", Type::Bool), ("min", Type::Bool), ("max", Type::Bool), ("jobs", Type::Int)] {
                                                if let Some(field) = configuration_type.field(Name::intern(name)) {
                                                    fields += 1;
                                                    if !body_type_matches(&field.materialize(budget)?, &SchemeType::Ground(expected), budget)? { return Err(IrVerifyError::new("generic reduce-by configuration field has the wrong type")); }
                                                }
                                            }
                                            if fields != size { return Err(IrVerifyError::new("generic reduce-by configuration has an unknown field")); }
                                            pending.push(Obligation::Expression(configuration.raw() as usize, scope));
                                        }
                                        _ => {}
                                    }
                                    if body.len() != 0 { return Err(IrVerifyError::new("generic reduce-by callback has detached statements")); }
                                    pending.push(Obligation::Expression(value.raw() as usize, inner));
                                    terminal = Some(SchemeType::Map(Box::new(SchemeType::Ground(Type::Str)), Box::new(value_type)));
                                }
                                super::super::StageView::FlatMap { slot, value } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    let source = expression_type(types, value.raw() as usize, budget)?;
                                    if !matches!(BodyTypeRef::Scheme(&source).unvalidated(), BodyTypeRef::Scheme(SchemeType::List(_) | SchemeType::Stream(_)) | BodyTypeRef::Ground(Type::List(_) | Type::Stream(_))) {
                                        return Err(IrVerifyError::new("generic flat-map callback has no list or stream contract"));
                                    }
                                    let (mapped, stream) = direct_iteration_item(&source, super::producers::StreamProducer::Value(value.raw() as usize), budget)?;
                                    item = Some(mapped);
                                    if let Some(stream) = stream { stream_iterations.push((stream, propagation_boundary(&inner, &scopes).clone())); }
                                    pending.push(Obligation::Expression(value.raw() as usize, inner));
                                }
                                super::super::StageView::Where { slot, predicate }
                                | super::super::StageView::Any { slot, predicate }
                                | super::super::StageView::All { slot, predicate } => {
                                    let inner = pipeline_callback_scope(&scope, &mut scopes, slot, pipeline_item_value(&item)?, slot_count, &mut writers, budget)?;
                                    condition(types, predicate.raw() as usize, crate::sema::types::ConditionRole::Boolean, budget)?;
                                    if !matches!(stage.view, super::super::StageView::Where { .. }) { terminal = Some(SchemeType::Ground(Type::Bool)); }
                                    pending.push(Obligation::Expression(predicate.raw() as usize, inner));
                                }
                                super::super::StageView::Enumerate => {
                                    budget.charge(3)?;
                                    item = Some(SchemeType::Record { fields: BTreeMap::from([(Name::intern("index"), SchemeType::Ground(Type::Int)), (Name::intern("value"), pipeline_item_value(&item)?.clone())]), tail: crate::sema::schemes::SchemeRowTail::Closed });
                                }
                                super::super::StageView::Sort { descending } => {
                                    if let Some(item) = &item { super::operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::SortKey, item, budget)?; }
                                    if let Some(descending) = descending {
                                        if !body_type_matches(&expression_type(types, descending.raw() as usize, budget)?, &SchemeType::Ground(Type::Bool), budget)? { return Err(IrVerifyError::new("generic sort direction is not Bool")); }
                                        pending.push(Obligation::Expression(descending.raw() as usize, scope));
                                    }
                                }
                                super::super::StageView::BatchCount { count }
                                | super::super::StageView::BatchMaxBytes { max_bytes: count } => {
                                    if !body_type_matches(&expression_type(types, count.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic batch limit is not Int")); }
                                    if matches!(stage.view, super::super::StageView::BatchMaxBytes { .. }) && !scheme_conversion(pipeline_item_value(&item)?, ValueConversion::Argv, scheme_scope, budget)? { return Err(IrVerifyError::new("generic byte-bounded batch item has no argv conversion")); }
                                    pending.push(Obligation::Expression(count.raw() as usize, scope));
                                    budget.charge(1)?;
                                    item = Some(SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())));
                                }
                                super::super::StageView::BatchMaxArgv { max_argv } => {
                                    if !scheme_conversion(pipeline_item_value(&item)?, ValueConversion::Argv, scheme_scope, budget)? { return Err(IrVerifyError::new("generic argv-bounded batch item has no argv conversion")); }
                                    if let Some(limit) = max_argv {
                                        if !body_type_matches(&expression_type(types, limit.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic batch argv limit is not Int")); }
                                        pending.push(Obligation::Expression(limit.raw() as usize, scope));
                                    }
                                    budget.charge(1)?;
                                    item = Some(SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())));
                                }
                                super::super::StageView::BatchLimits { configuration } => {
                                    let ty = expression_type(types, configuration.raw() as usize, budget)?;
                                    let actual = BodyTypeRef::Scheme(&ty).unvalidated();
                                    let Some((size, SchemeRowTail::Closed)) = actual.record_shape() else { return Err(IrVerifyError::new("generic batch configuration has no closed record")); };
                                    let mut fields = 0;
                                    let mut bytes = false;
                                    let mut argv = false;
                                    for (name, expected) in [("count", Type::Int), ("max_bytes", Type::Int), ("max_argv", Type::Bool)] {
                                        if let Some(field) = actual.field(Name::intern(name)) {
                                            fields += 1;
                                            if !body_type_matches(&field.materialize(budget)?, &SchemeType::Ground(expected), budget)? { return Err(IrVerifyError::new("generic batch configuration field has the wrong type")); }
                                            bytes |= name == "max_bytes";
                                            argv |= name == "max_argv";
                                        }
                                    }
                                    if fields != size { return Err(IrVerifyError::new("generic batch configuration contains an unknown field")); }
                                    if bytes && !scheme_conversion(pipeline_item_value(&item)?, ValueConversion::Argv, scheme_scope, budget)? { return Err(IrVerifyError::new("generic byte-bounded batch item has no argv conversion")); }
                                    if argv && !bytes { budget.charge_scheme_clone(pipeline_item_value(&item)?)?; batch_argv_checks.push((configuration.raw() as usize, pipeline_item_value(&item)?.clone())); }
                                    pending.push(Obligation::Expression(configuration.raw() as usize, scope));
                                    budget.charge(1)?;
                                    item = Some(SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())));
                                }
                                super::super::StageView::Zip { other } => {
                                    let source = expression_type(types, other.raw() as usize, budget)?;
                                    let (right, stream, propagated_error) = pipeline_iteration_item(store, scheme_scope, &source, other.raw() as usize, propagation_boundary(&scope, &scopes), budget)?;
                                    if completion_group.is_some() && scope.error_boundary.is_none()
                                        && let Some(error) = propagated_error
                                    {
                                        push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                                    }
                                    if let Some(stream) = stream { budget.charge(1)?; stream_iterations.push((stream, propagation_boundary(&scope, &scopes).clone())); }
                                    budget.charge(3)?;
                                    item = Some(SchemeType::Record { fields: BTreeMap::from([(Name::intern("left"), pipeline_item_value(&item)?.clone()), (Name::intern("right"), right)]), tail: SchemeRowTail::Closed });
                                    pending.push(Obligation::Expression(other.raw() as usize, scope));
                                }
                                super::super::StageView::Range { start, end } => {
                                    let start_type = expression_type(types, start.raw() as usize, budget)?;
                                    for ty in [&start_type, &expression_type(types, end.raw() as usize, budget)?] {
                                        if !body_type_matches(ty, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic range bound is not Int")); }
                                    }
                                    if let schema::ExprView::ValueBlock { body, .. } = decoder.expression_view(start.raw() as usize)? {
                                        if !visited.insert(start.raw() as usize) { return Err(IrVerifyError::new("generic range configuration is shared or cyclic")); }
                                        expression_scopes.insert(start.raw() as usize, scope);
                                        let inner = branch_scope(&scope, &mut scopes, budget)?;
                                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                                        budget.charge(statements.len())?;
                                        pending.push(Obligation::Expression(end.raw() as usize, inner));
                                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: Some(start_type) });
                                    } else {
                                        pending.push(Obligation::Expression(start.raw() as usize, scope));
                                        pending.push(Obligation::Expression(end.raw() as usize, scope));
                                    }
                                    item = Some(SchemeType::Ground(Type::Int));
                                }
                                super::super::StageView::Shuffle { seed } => {
                                    if let Some(seed) = seed {
                                        if !body_type_matches(&expression_type(types, seed.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic shuffle seed is not Int")); }
                                        pending.push(Obligation::Expression(seed.raw() as usize, scope));
                                    }
                                }
                                super::super::StageView::Drop(value) | super::super::StageView::Take(value)
                                | super::super::StageView::Repeat { count: value } => {
                                    if !body_type_matches(&expression_type(types, value.raw() as usize, budget)?, &SchemeType::Ground(Type::Int), budget)? {
                                        return Err(IrVerifyError::new("generic pipeline count is not Int"));
                                    }
                                    pending.push(Obligation::Expression(value.raw() as usize, scope));
                                }
                                super::super::StageView::TablePrint { .. } | super::super::StageView::TablePrintConfigured { .. } => {
                                    if !BodyTypeRef::Scheme(pipeline_item_value(&item)?).is_record() { return Err(IrVerifyError::new("generic table print item is not a record")); }
                                    if let super::super::StageView::TablePrintConfigured { columns } = stage.view {
                                        if !body_type_matches(&expression_type(types, columns.raw() as usize, budget)?, &SchemeType::Ground(Type::List(Box::new(Type::Str))), budget)? { return Err(IrVerifyError::new("generic table columns are not List[Str]")); }
                                        pending.push(Obligation::Expression(columns.raw() as usize, scope));
                                    }
                                    terminal = Some(SchemeType::Ground(Type::Unit));
                                }
                                super::super::StageView::Collect => {
                                    budget.charge_scheme_clone(pipeline_item_value(&item)?)?;
                                    terminal = Some(SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())));
                                }
                                super::super::StageView::Count => terminal = Some(SchemeType::Ground(Type::Int)),
                                super::super::StageView::Sum => {
                                    if !body_type_matches(pipeline_item_value(&item)?, &SchemeType::Ground(Type::Int), budget)? { return Err(IrVerifyError::new("generic pipeline sum item is not Int")); }
                                    terminal = Some(SchemeType::Ground(Type::Int));
                                }
                                super::super::StageView::First | super::super::StageView::Last | super::super::StageView::Min | super::super::StageView::Max => {
                                    if matches!(stage.view, super::super::StageView::Min | super::super::StageView::Max) {
                                        super::operations::verify_key_domain(store, scheme_scope, crate::sema::sealed_operation::TypeDomain::MinMaxItem, pipeline_item_value(&item)?, budget)?;
                                    }
                                    budget.charge_scheme_clone(pipeline_item_value(&item)?)?;
                                    terminal = Some(SchemeType::Result(Box::new(pipeline_item_value(&item)?.clone()), Box::new(SchemeType::Ground(Type::Error))));
                                }
                                _ => return Err(IrVerifyError::new("generic pipeline contains an unsupported stage contract")),
                            }
                        }
                        if let Some(claimed) = claimed {
                            let expected = match terminal { Some(terminal) => terminal, None => SchemeType::List(Box::new(pipeline_item_value(&item)?.clone())) };
                            if !body_type_matches(&expected, &claimed, budget)? { return Err(IrVerifyError::new("generic pipeline result disagrees with its stage contract")); }
                        }
                        if let Some(stream) = stream {
                            let mut cardinality = super::super::IndexedCardinalityQuery::new(decoder);
                            let pulls = super::super::indexed_pipeline_downstream_pulls(decoder, &stage_ids, &mut cardinality)?;
                            budget.charge(cardinality.memo.len() + stage_ids.len())?;
                            if !pulls[0].never { stream_iterations.push((stream, propagation_boundary(&scope, &scopes).clone())); }
                        }
                        pending.push(Obligation::Expression(input.raw() as usize, scope));
                    }
                    view => {
                        let claimed = claimed.ok_or_else(|| IrVerifyError::new("generic completion fact has an unsupported physical expression"))?;
                        match view {
                    schema::ExprView::Field { base, name, .. }
                        if types.get(&(base.raw() as usize)).and_then(SchemeType::closed_ground_type).is_some_and(|ty| matches!(ty, Type::Module(_))) =>
                    {
                        let base = base.raw() as usize;
                        let schema::ExprView::Param(slot) = decoder.expression_view(base)? else { return Err(IrVerifyError::new("generic callable projection has no captured namespace read")); };
                        let binding = scope.binding(&scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("generic callable projection has no namespace binding"))?;
                        if binding.mutable || binding.access != BindingAccess::StaticCallableNamespace { return Err(IrVerifyError::new("generic callable projection has no static namespace authority")); }
                        if !body_types_equal(&expression_type(types, base, budget)?, &binding.ty) { return Err(IrVerifyError::new("generic callable projection changes its actual namespace type")); }
                        let Some(Type::Module(module)) = binding.ty.closed_ground_type() else { return Err(IrVerifyError::new("generic callable projection has no exact module contract")); };
                        if !module.exact { return Err(IrVerifyError::new("generic namespace projection has no exact module contract")); }
                        let actual = claimed.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic callable projection has no closed callable contract"))?;
                        match (module.get(&name), &actual) {
                            (Some(crate::sema::types::ModuleExportType::GenericCallable { kind, optional: false }), Type::SchemeCallable(id)) => {
                                let relationship = store.semantic.scheme_callable_index(*id)?;
                                let relationship = store.scheme_callable_values.get(relationship as usize).ok_or_else(|| IrVerifyError::new("generic namespace relationship is out of bounds"))?;
                                if store.function_metadata.get(relationship.canonical.index()).is_none_or(|target| target.callable_kind != *kind) {
                                    return Err(IrVerifyError::new("generic namespace projection changes its export kind"));
                                }
                            }
                            (Some(export), actual) if export.static_callable_value_type().as_ref() == Some(actual) => {}
                            _ => return Err(IrVerifyError::new("generic callable projection disagrees with its actual export signature")),
                        }
                        if !visited.insert(instruction) || !visited.insert(base) { return Err(IrVerifyError::new("generic callable projection is shared or cyclic")); }
                        expression_scopes.insert(base, scope);
                        projected_namespaces.insert(slot);
                        callable_projections.push((instruction, actual));
                    }
                    schema::ExprView::DynamicCall { .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let children = if store.scheme_callable_calls.binary_search_by_key(&(instruction as u32), |site| site.instruction).is_ok() {
                            super::scheme_values::verify_call_site(store, decoder, instruction, effect_scopes, scope.error_boundary.is_some(), types, budget)?
                        } else {
                            applications.insert(instruction);
                            applications::verify_site(store, decoder, instruction, scheme_scope, effect_scopes, scope.error_boundary.is_some(), types, budget)?
                        };
                        record_capture_transfers(store, decoder, scheme_scope, effect_scopes, wrapper_sites, operation_sites, instruction, &scope, &scopes, types, &mut captures, budget)?;
                        for child in children {
                            pending.push(Obligation::Expression(child, scope));
                        }
                    }
                    schema::ExprView::Capture { body, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let (ok, error) = BodyTypeRef::Scheme(&claimed).result_parts()
                            .ok_or_else(|| IrVerifyError::new("generic capture has no checked result contract"))?;
                        let ok = ok.materialize(budget)?;
                        let error = error.materialize(budget)?;
                        budget.charge(1)?;
                        captures.push(producers::CaptureErrorRequest { owner: decoder.owner, instruction, expected_error: error.clone(), wrapper: wrapper_sites.get(&instruction).copied(), transfers: Vec::new() });
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let value = if statements.last().is_some_and(|statement| store.tags[*statement] == FullTag::StmtValue) { Some(ok) }
                            else {
                                if !body_type_matches(&SchemeType::Ground(Type::Unit), &ok, budget)? {
                                    return Err(IrVerifyError::new("generic capture fallthrough disagrees with its success contract"));
                                }
                                None
                            };
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.error_boundary = Some(scopes.error_boundaries.len());
                        scopes.error_boundaries.push(wrappers::capture_boundary(store, scheme_scope, wrapper_sites.get(&instruction).copied(), instruction, captures.len().checked_sub(1), &error, budget)?);
                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value });
                    }
                    schema::ExprView::ErrorContext { message, body, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        if !body_type_matches(&expression_type(types, message.raw() as usize, budget)?, &SchemeType::Ground(Type::Str), budget)? {
                            return Err(IrVerifyError::new("generic error context message is not Str"));
                        }
                        pending.push(Obligation::Expression(message.raw() as usize, scope));
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let value = scoped_block_value(store, &statements, claimed, budget)?;
                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: branch_scope(&scope, &mut scopes, budget)?, value });
                    }
                    view @ (schema::ExprView::ContextScope { .. } | schema::ExprView::Retry { .. }) => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        if BodyTypeRef::Scheme(&claimed).validation().is_some() { return Err(IrVerifyError::new("generic scoped expression cannot establish a validation")); }
                        let (ok, error) = BodyTypeRef::Scheme(&claimed).result_parts().ok_or_else(|| IrVerifyError::new("generic scoped expression has no Result contract"))?;
                        let ok = ok.materialize(budget)?;
                        let error = error.materialize(budget)?;
                        let (body, retry) = match view {
                            schema::ExprView::ContextScope { kind, input, body, .. } => {
                                if store.function_metadata[owner.index()].callable_kind == crate::sema::types::CallableKind::Pure {
                                    return Err(IrVerifyError::new("generic context scope has a Pure owner"));
                                }
                                let input_type = expression_type(types, input.raw() as usize, budget)?;
                                budget.charge_scheme_clone(&input_type)?;
                                if kind == crate::syntax::arena::ContextScopeKind::Env {
                                    super::commands::environment_overlay(&input_type, scheme_scope, budget)?;
                                } else {
                                    let input_type = input_type.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic context scope input is unresolved"))?;
                                    if !input_type.accepts_context_scope_input(kind) { return Err(IrVerifyError::new("generic context scope input disagrees with its kind")); }
                                }
                                if !body_type_matches(&SchemeType::Ground(Type::Error), &error, budget)? { return Err(IrVerifyError::new("generic context scope has an incompatible error contract")); }
                                if context_scope_has_known_escape(&ok, budget)? {
                                    return Err(IrVerifyError::new("generic context scope result escapes its restored context"));
                                }
                                pending.push(Obligation::Expression(input.raw() as usize, scope));
                                (body, false)
                            }
                            schema::ExprView::Retry { delays, body, .. } => {
                                for delay in delays {
                                    budget.charge(1)?;
                                    let delay = delay?.raw() as usize;
                                    if !body_type_matches(&expression_type(types, delay, budget)?, &SchemeType::Ground(Type::Duration), budget)? {
                                        return Err(IrVerifyError::new("generic retry delay is not Duration"));
                                    }
                                    pending.push(Obligation::Expression(delay, scope));
                                }
                                captures.push(producers::CaptureErrorRequest { owner: decoder.owner, instruction, expected_error: error.clone(), wrapper: wrapper_sites.get(&instruction).copied(), transfers: Vec::new() });
                                (body, true)
                            }
                            _ => unreachable!(),
                        };
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let preserves_result = if retry {
                            match statements.last().map(|statement| decoder.statement_view(*statement)).transpose()? {
                                Some(schema::StmtView::Value { value }) => matches!(expression_type(types, value.raw() as usize, budget)?, SchemeType::Result(..) | SchemeType::Ground(Type::Result(..))),
                                _ => false,
                            }
                        } else { false };
                        let payload = if preserves_result {
                            budget.charge_scheme_clone(&claimed)?;
                            claimed.clone()
                        } else { ok };
                        let value = scoped_block_value(store, &statements, payload, budget)?;
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.error_boundary = Some(scopes.error_boundaries.len());
                        scopes.error_boundaries.push(wrappers::capture_boundary(store, scheme_scope, wrapper_sites.get(&instruction).copied(), instruction, if retry { captures.len().checked_sub(1) } else { None }, &error, budget)?);
                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value });
                    }
                    schema::ExprView::ListComp { value, qualifiers, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let item = BodyTypeRef::Scheme(&claimed).list_item().ok_or_else(|| IrVerifyError::new("generic comprehension has no list item contract"))?.materialize(budget)?;
                        let (inner, mapped_validation) = comprehension_scope(store, types, scheme_scope, qualifiers, &scope, &mut scopes, slot_count, &mut writers, &mut pending, &mut stream_iterations, completion_group, &mut completion_contributions, budget)?;
                        if let Some(validation) = BodyTypeRef::Scheme(&claimed).validation()
                            && Some(validation) != mapped_validation
                        { return Err(IrVerifyError::new("generic comprehension cannot establish its claimed validation")); }
                        if !body_assignment_matches(store, decoder.owner, scheme_scope, &expression_type(types, value.raw() as usize, budget)?, &item, budget)? { return Err(IrVerifyError::new("generic comprehension value disagrees with its item domain")); }
                        pending.push(Obligation::Expression(value.raw() as usize, inner));
                    }
                    schema::ExprView::MapComp { key, value, qualifiers, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        if BodyTypeRef::Scheme(&claimed).validation().is_some() { return Err(IrVerifyError::new("generic map comprehension cannot establish a validation")); }
                        let (expected_key, item) = BodyTypeRef::Scheme(&claimed).map_parts().ok_or_else(|| IrVerifyError::new("generic map comprehension has no map contract"))?;
                        let expected_key = expected_key.materialize(budget)?;
                        if !super::scheme_map_key(&expected_key, scheme_scope) {
                            return Err(IrVerifyError::new("generic map comprehension key domain has no MapKey requirement"));
                        }
                        let item = item.materialize(budget)?;
                        let (inner, _) = comprehension_scope(store, types, scheme_scope, qualifiers, &scope, &mut scopes, slot_count, &mut writers, &mut pending, &mut stream_iterations, completion_group, &mut completion_contributions, budget)?;
                        if !body_type_matches(&expression_type(types, key.raw() as usize, budget)?, &expected_key, budget)? { return Err(IrVerifyError::new("generic comprehension key disagrees with its map domain")); }
                        if !body_assignment_matches(store, decoder.owner, scheme_scope, &expression_type(types, value.raw() as usize, budget)?, &item, budget)? { return Err(IrVerifyError::new("generic comprehension value disagrees with its item domain")); }
                        pending.push(Obligation::Expression(value.raw() as usize, inner));
                        pending.push(Obligation::Expression(key.raw() as usize, inner));
                    }
                    schema::ExprView::Loop { body, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        if analysis.loop_unit_exits.contains(&instruction) && !body_type_matches(&SchemeType::Ground(Type::Unit), &claimed, budget)? { return Err(IrVerifyError::new("generic value loop has a bare exit incompatible with its result")); }
                        for value in analysis.loop_values.get(&instruction).into_iter().flatten() {
                            if !body_type_matches(&expression_type(types, *value, budget)?, &claimed, budget)? { return Err(IrVerifyError::new("generic value loop break disagrees with its result")); }
                        }
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.loop_depth += 1;
                        pending.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                    }
                    schema::ExprView::PatternIf { branches, else_value, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let output = scheme_scope.guard_output_at(instruction)?;
                        if output.is_some() && branches.len() != 1 { return Err(IrVerifyError::new("guarded output has multiple conditions")); }
                        for branch in branches {
                            budget.charge(1)?;
                            let (condition, value, captures) = branch?;
                            let inner = pattern_condition_scope(store, scheme_scope, decoder, condition.raw() as usize, captures, types, &scope, &mut scopes, slot_count, &mut writers, &mut pending, &mut visited, &mut expression_scopes, budget)?;
                            if let Some((id, output)) = output {
                                super::guards::verify_output_types(store, scheme_scope, id, output, super::guards::GuardOutputTypes {
                                    result: &claimed, condition: &expression_type(types, condition.raw() as usize, budget)?,
                                    branch: &expression_type(types, value.raw() as usize, budget)?, fallback: &expression_type(types, else_value.raw() as usize, budget)?,
                                }, budget)?;
                            } else if !super::branch_value_matches(store, decoder.owner, &scheme_scope.at_instruction(value.raw() as usize)?, &expression_type(types, value.raw() as usize, budget)?, &claimed, budget)? { return Err(IrVerifyError::new("generic pattern branch value disagrees with its result")); }
                            pending.push(Obligation::Expression(value.raw() as usize, inner));
                        }
                        if output.is_none() && !super::branch_value_matches(store, decoder.owner, scheme_scope, &expression_type(types, else_value.raw() as usize, budget)?, &claimed, budget)? { return Err(IrVerifyError::new("generic pattern fallback value disagrees with its result")); }
                        pending.push(Obligation::Expression(else_value.raw() as usize, scope));
                    }
                    schema::ExprView::MatchExpr { value, arms, .. } => {
                        if !visited.insert(instruction) { return Err(IrVerifyError::new("generic expression is shared or cyclic")); }
                        let mut subject = expression_type(types, value.raw() as usize, budget)?;
                        let arms = arms.map(|arm| arm.map(|(pattern, guard, value)| (pattern.raw(), guard.map(|guard| guard.raw()), value.raw()))).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(arms.len())?;
                        if let Some(ordinal) = wrapper_sites.get(&instruction) { wrappers::verify_handler_site(store, decoder, scheme_scope, *ordinal, &subject, &claimed, &arms, types, budget)?; }
                        for (arm, (pattern, guard, value)) in arms.into_iter().enumerate() {
                            let inner = pattern_scope(decoder, pattern, &subject, &scope, &mut scopes, slot_count, &mut writers, budget)?;
                            let actual = expression_type(types, value as usize, budget)?;
                            if !(arm == 1 && wrapper_sites.contains_key(&instruction)) && !super::branch_value_matches(store, decoder.owner, scheme_scope, &actual, &claimed, budget)? { return Err(IrVerifyError::new("generic match arm disagrees with its result")); }
                            pending.push(Obligation::Expression(value as usize, inner));
                            if let Some(guard) = guard {
                                condition(types, guard as usize, crate::sema::types::ConditionRole::Boolean, budget)?;
                                pending.push(Obligation::Expression(guard as usize, inner));
                            }
                            subject = subject_after_pattern(decoder, pattern, guard.is_some(), subject, budget)?;
                        }
                        pending.push(Obligation::Expression(value.raw() as usize, scope));
                    }
                    _ => {
                        let mut children = Vec::new();
                        verify_body_expression(store, decoder, producer_index, instruction, types, constructors, operation_sites, method_sites, wrapper_sites, scheme_scope, effect_scopes, &scope, &scopes, &mut children, &mut visited, registered, propagation_boundary(&scope, &scopes), expected_return, completion_group, &mut completion_contributions, &mut checked_accumulators, budget, constant_budget)?;
                        record_capture_transfers(store, decoder, scheme_scope, effect_scopes, wrapper_sites, operation_sites, instruction, &scope, &scopes, types, &mut captures, budget)?;
                        for instruction in children { pending.push(Obligation::Expression(instruction, scope)); }
                    }
                }
                    }
                }
            }
            Obligation::Block { statements, position, scope, value: value_contract } => {
                let Some(&instruction) = statements.get(position) else {
                    let diverges = match statements.last() {
                        Some(&last) => match decoder.statement_view(last)? {
                            schema::StmtView::Return { .. } | schema::StmtView::Break | schema::StmtView::BreakValue { .. } | schema::StmtView::Continue => true,
                            schema::StmtView::Expr { value, .. } => matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Abort { .. }),
                            _ => false,
                        },
                        None => false,
                    };
                    if value_contract.is_some() && !diverges { return Err(IrVerifyError::new("generic value block has no terminal value")); }
                    continue;
                };
                let active_scheme_scope = scheme_scope.at_instruction(instruction)?;
                let scheme_scope = &active_scheme_scope;
                if !visited_statements.insert(instruction) { return Err(IrVerifyError::new("generic statement is shared or cyclic")); }
                let mut expressions = Vec::new();
                let mut nested = Vec::new();
                match decoder.statement_view(instruction)? {
                    schema::StmtView::Let { slot, value, annotation } => {
                        if noncompleting.contains(&(value.raw() as usize)) {
                            let (declared, mutable) = declarations.remove(&instruction).ok_or_else(|| IrVerifyError::new("generic noncompleting declaration has no permission fact"))?;
                            let authored = annotation.ok_or_else(|| IrVerifyError::new("generic noncompleting declaration has no authored storage contract"))?.materialize()?;
                            if !body_types_equal(&declared, &SchemeType::Ground(authored)) { return Err(IrVerifyError::new("generic noncompleting declaration changes its authored storage contract")); }
                            if slot >= slot_count || writers.insert(slot, declared.clone()).is_some() { return Err(IrVerifyError::new("generic declaration slot is duplicated or out of bounds")); }
                            let initializer = value.raw() as usize;
                            pending.push(Obligation::Publish { statements, position: position + 1, scope, value: value_contract, bindings: vec![(slot, declared, mutable, Some(initializer))] });
                            pending.push(Obligation::Expression(initializer, scope));
                            continue;
                        }
                        let actual = expression_type(types, value.raw() as usize, budget)?;
                        let annotation = annotation.map(|annotation| annotation.materialize()).transpose()?;
                        let stored = match annotation {
                            Some(expected) if matches!(expected, Type::Optional(_)) && !expected.has_unsigned_constraint()
                                && applications::known_argument_assignment_matches_ground(store, decoder.owner, scheme_scope, &actual, &expected, budget)? => SchemeType::Ground(expected),
                            annotation => scheme_stored_type(actual, annotation)?,
                        };
                        let (declared, mutable) = declarations.remove(&instruction).ok_or_else(|| IrVerifyError::new("generic local declaration has no permission fact"))?;
                        if !body_types_equal(&stored, &declared) { return Err(IrVerifyError::new("generic declaration disagrees with its initializer")); }
                        if slot >= slot_count || writers.insert(slot, declared.clone()).is_some() { return Err(IrVerifyError::new("generic declaration slot is duplicated or out of bounds")); }
                        let initializer = value.raw() as usize;
                        let initializer_scope = scope;
                        pending.push(Obligation::Publish { statements, position: position + 1, scope, value: value_contract, bindings: vec![(slot, declared, mutable, Some(initializer))] });
                        pending.push(Obligation::Expression(initializer, initializer_scope));
                        continue;
                    }
                    view @ (schema::StmtView::Assign { .. } | schema::StmtView::AssignPath { .. }) => {
                        let (slot, op, value, check, path) = match view {
                            schema::StmtView::Assign { slot, op, value, check, .. } => (slot, op, value, check, None),
                            schema::StmtView::AssignPath { slot, op, value, check, path, .. } => (slot, op, value, check, Some(path)),
                            _ => unreachable!(),
                        };
                        let binding = scope.binding(&scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("generic assignment does not target a mutable declaration"))?;
                        if !binding.mutable { return Err(IrVerifyError::new("generic assignment does not target a mutable declaration")); }
                        budget.charge_scheme_clone(&binding.ty)?;
                        let mut expected = binding.ty.clone();
                        let has_path = path.is_some();
                        let mut compound_operation = None;
                        let mut store_value_operation = None;
                        let mut selector_count = 0usize;
                        if let Some(mut path) = path {
                            if path.len() == 0 { return Err(IrVerifyError::new("generic assignment path is empty")); }
                            while path.len() != 0 {
                                budget.charge(1)?;
                                let step = path.next().ok_or_else(|| IrVerifyError::new("generic assignment selector is absent"))??;
                                if let super::super::decode::AssignStepView::CompoundOperation(ordinal) = step {
                                    if path.len() != 0 || selector_count == 0 || op == AssignOp::Set || compound_operation.replace(ordinal).is_some() {
                                        return Err(IrVerifyError::new("generic assignment has an invalid compound operation"));
                                    }
                                    continue;
                                }
                                if let super::super::decode::AssignStepView::StoreValue(ordinal) = step {
                                    if path.len() != 0 || op != AssignOp::Set || store_value_operation.replace(ordinal).is_some() {
                                        return Err(IrVerifyError::new("generic assignment has an invalid storage operation"));
                                    }
                                    continue;
                                }
                                selector_count += 1;
                                expected = match step {
                                    super::super::decode::AssignStepView::CompoundOperation(_) | super::super::decode::AssignStepView::StoreValue(_) => unreachable!(),
                                    super::super::decode::AssignStepView::Field(name) => BodyTypeRef::Scheme(&expected).field(name).ok_or_else(|| IrVerifyError::new("generic assignment field disagrees with its storage contract"))?.materialize(budget)?,
                                    super::super::decode::AssignStepView::IndexStore(index, ordinal) => {
                                        while let SchemeType::Validated(_, inner) = expected { expected = *inner; }
                                        let instruction = index.raw() as usize;
                                        let checked = decoder.expression_view(instruction)?;
                                        let actual = match &checked {
                                            schema::ExprView::CheckedValue { value, check: super::ValueCheckView::MapKey(_), .. } => expression_type(types, value.raw() as usize, budget)?,
                                            _ => expression_type(types, instruction, budget)?,
                                        };
                                        if super::operations::may_require_uint_key_validation(&expected, &actual) {
                                            let schema::ExprView::CheckedValue { check: super::ValueCheckView::MapKey(key_ordinal), .. } = checked else {
                                                return Err(IrVerifyError::new("generic index store key has no physical validation"));
                                            };
                                            if operation_sites.get(&instruction) != Some(&key_ordinal) { return Err(IrVerifyError::new("generic index store key has no owned validation")); }
                                            let encoded = *bounded(scheme_scope.operations, &store.scheme_operations, "map key operation range is invalid")?.get(key_ordinal as usize).ok_or_else(|| IrVerifyError::new("map key operation is out of scope"))?;
                                            let key_operation = super::operations::decode(store, scheme_scope, encoded, &super::applications::ApplicationSubstitution::Identity, budget)?;
                                            let crate::sema::sealed_operation::SealedOperation::MapKey { receiver, key, .. } = key_operation else { return Err(IrVerifyError::new("generic index store key names another operation")); };
                                            if !body_types_equal(&receiver, &expected) || !body_types_equal(&key, &actual) { return Err(IrVerifyError::new("generic index store key validation disagrees with its contract")); }
                                        }
                                        let item = super::operations::verify_index_store_site(store, scheme_scope, ordinal, &expected, &actual, budget)?;
                                        expressions.push(instruction);
                                        item
                                    },
                                    super::super::decode::AssignStepView::Index(index) => {
                                        let instruction = index.raw() as usize;
                                        let actual = expression_type(types, instruction, budget)?;
                                        let expected_ref = BodyTypeRef::Scheme(&expected);
                                        let (key, item) = if let Some((key, item)) = expected_ref.map_parts() {
                                            (key.materialize(budget)?, item)
                                        } else {
                                            (SchemeType::Ground(Type::Int), expected_ref.list_item().ok_or_else(|| IrVerifyError::new("generic assignment index has no list or map storage contract"))?)
                                        };
                                        if !body_type_matches(&actual, &key, budget)? { return Err(IrVerifyError::new("generic assignment selector disagrees with its key contract")); }
                                        expressions.push(instruction);
                                        item.materialize(budget)?
                                    }
                                };
                            }
                        }
                        if has_path {
                            let stored = assignment_types.remove(&instruction).ok_or_else(|| IrVerifyError::new("generic assignment has no storage type"))?;
                            if !body_types_equal(&stored, &expected) { return Err(IrVerifyError::new("generic assignment storage type disagrees with its path")); }
                        }
                        let actual = expression_type(types, value.raw() as usize, budget)?;
                        if let Some(ordinal) = store_value_operation {
                            super::operations::verify_store_value_site(store, scheme_scope, ordinal, &expected, &actual, budget)?;
                            if check.is_some() { assignment_replacement(&actual, &expected, op, check, false, budget)?; }
                        } else if let Some(ordinal) = compound_operation {
                            let binary = match op { AssignOp::Set => unreachable!(), AssignOp::Add => BinaryOp::Add, AssignOp::Sub => BinaryOp::Sub, AssignOp::Mul => BinaryOp::Mul, AssignOp::Div => BinaryOp::Div, AssignOp::Rem => BinaryOp::Rem };
                            super::operations::verify_body_site(store, scheme_scope, ordinal, binary, &expected, &actual, &expected, budget)?;
                            if check.is_some() { assignment_replacement(&actual, &expected, op, check, false, budget)?; }
                        } else {
                            let known_argument_assignment = op == AssignOp::Set && check.is_none()
                                && super::applications::known_argument_assignment_matches(store, decoder.owner, scheme_scope, &actual, &expected, budget)?;
                            assignment_replacement(&actual, &expected, op, check, known_argument_assignment, budget)?;
                        }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::LetRecord { source, target, .. } => {
                        if matches!(target, super::super::decode::CompTargetView::Discard) {
                            if constructors.contains_key(&(source.raw() as usize)) { super::constructors::discard(decoder, source.raw() as usize, constructors, &mut visited, budget, |instruction, budget| {
                                let ty = expression_type(types, instruction, budget)?;
                                expressions.push(instruction);
                                Ok(ty)
                            })?; }
                            else { expressions.push(source.raw() as usize); }
                        } else {
                            let (declared, mutable) = declarations.remove(&instruction).ok_or_else(|| IrVerifyError::new("generic record declaration has no checked declaration fact"))?;
                            let actual = expression_type(types, source.raw() as usize, budget)?;
                            if !body_types_equal(&actual, &declared) { return Err(IrVerifyError::new("generic record declaration disagrees with its initializer")); }
                            let projected = target_bindings(target, &declared, budget)?;
                            let mut bindings = Vec::new();
                            for (slot, ty) in projected {
                                budget.charge_scheme_clone(&ty)?;
                                if slot >= slot_count || writers.insert(slot, ty.clone()).is_some() { return Err(IrVerifyError::new("generic record declaration slot is duplicated or out of bounds")); }
                                bindings.push((slot, ty, mutable, None));
                            }
                            pending.push(Obligation::Publish { statements, position: position + 1, scope, value: value_contract, bindings });
                            pending.push(Obligation::Expression(source.raw() as usize, scope));
                            continue;
                        }
                    }
                    schema::StmtView::DefaultParameter { slot, value, kind, check, .. } => {
                        if slot >= parameter_count { return Err(IrVerifyError::new("generic default does not target a parameter")); }
                        let expected = scope.slot_type(&scopes, slot, budget)?.ok_or_else(|| IrVerifyError::new("generic default has no parameter contract"))?;
                        budget.charge_scheme_clone(expected)?;
                        let expected = expected.closed_ground_type().ok_or_else(|| IrVerifyError::new("generic default requires a concrete parameter contract"))?;
                        if super::super::lowered_type_from_type(&expected)? != kind.materialize_lowered()? { return Err(IrVerifyError::new("generic default representation disagrees with its parameter")); }
                        let actual = expression_type(types, value.raw() as usize, budget)?;
                        if let Some(check) = check {
                            if check.ty.materialize()? != expected || !body_type_matches_ground(&actual, &expected) { return Err(IrVerifyError::new("generic default check disagrees with its parameter")); }
                        } else if !body_type_matches(&actual, &SchemeType::Ground(expected), budget)? { return Err(IrVerifyError::new("generic default value disagrees with its parameter")); }
                        nested.push(Obligation::Expression(value.raw() as usize, default_scope));
                    }
                    schema::StmtView::Print { args, .. } => {
                        for argument in args {
                            budget.charge(1)?;
                            let argument = argument?;
                            let actual = expression_type(types, argument.raw() as usize, budget)?;
                            if !super::scheme_conversion(&actual, crate::sema::schemes::ValueConversion::Display, scheme_scope, budget)? { return Err(IrVerifyError::new("generic print argument cannot be displayed")); }
                            expressions.push(argument.raw() as usize);
                        }
                    }
                    schema::StmtView::Assert { value, message, .. } => {
                        condition(types, value.raw() as usize, crate::sema::types::ConditionRole::Boolean, budget)?;
                        expressions.push(value.raw() as usize);
                        if let Some(message) = message {
                            if !body_type_matches(&expression_type(types, message.raw() as usize, budget)?, &SchemeType::Ground(Type::Str), budget)? {
                                return Err(IrVerifyError::new("generic assertion message is not Str"));
                            }
                            expressions.push(message.raw() as usize);
                        }
                        if completion_group.is_some() && scope.error_boundary.is_none() {
                            let error = SchemeType::Ground(Type::ErrorFamily(Type::assertion_error_family()));
                            push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                        }
                    }
                    schema::StmtView::Run { value, propagate_result } => {
                        let process = match decoder.expression_view(value.raw() as usize)? {
                            schema::ExprView::Try { value, .. } => decoder.expression_view(value.raw() as usize)?,
                            process => process,
                        };
                        let process_failure_is_recorded = match process {
                            schema::ExprView::RunCapture(run) => run.assert_success || run.propagate,
                            schema::ExprView::RunPipeline { propagate, .. } => propagate,
                            _ => return Err(IrVerifyError::new("generic run statement has no process producer")),
                        };
                        if propagate_result && !process_failure_is_recorded && completion_group.is_some() && scope.error_boundary.is_none() {
                            let actual = expression_type(types, value.raw() as usize, budget)?;
                            let error = completion_result_error(&actual, budget)?.unwrap_or(SchemeType::Ground(Type::ProcessError));
                            push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                        }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::Expr { value, .. } => {
                        if completion_group.is_some() && scope.error_boundary.is_none() && !noncompleting.contains(&(value.raw() as usize)) {
                            let actual = expression_type(types, value.raw() as usize, budget)?;
                            if let Some(error) = completion_result_error(&actual, budget)? {
                                push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                            }
                        }
                        if constructors.contains_key(&(value.raw() as usize)) { super::constructors::discard(decoder, value.raw() as usize, constructors, &mut visited, budget, |instruction, budget| {
                            let ty = expression_type(types, instruction, budget)?;
                            expressions.push(instruction);
                            Ok(ty)
                        })?; }
                        else { expressions.push(value.raw() as usize); }
                    },
                    schema::StmtView::Yield { value } => {
                        let item = stream_item.as_ref().ok_or_else(|| IrVerifyError::new("generic yield has no stream owner"))?;
                        if !body_type_matches(&expression_type(types, value.raw() as usize, budget)?, item, budget)? {
                            return Err(IrVerifyError::new("generic yield disagrees with its stream item contract"));
                        }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::YieldDelegate { value, .. } => {
                        let item = stream_item.as_ref().ok_or_else(|| IrVerifyError::new("generic delegation has no stream owner"))?;
                        let source = expression_type(types, value.raw() as usize, budget)?;
                        let (actual, stream) = match &source {
                            SchemeType::Stream(actual) => { budget.charge_scheme_clone(actual)?; ((**actual).clone(), true) }
                            SchemeType::List(actual) => { budget.charge_scheme_clone(actual)?; ((**actual).clone(), false) }
                            SchemeType::Ground(Type::Stream(actual)) => { budget.charge_clone(actual)?; (SchemeType::Ground((**actual).clone()), true) }
                            SchemeType::Ground(Type::List(actual)) => { budget.charge_clone(actual)?; (SchemeType::Ground((**actual).clone()), false) }
                            _ => return Err(IrVerifyError::new("generic delegation has no list or stream producer")),
                        };
                        if !body_type_matches(&actual, item, budget)? { return Err(IrVerifyError::new("generic delegation disagrees with its stream item contract")); }
                        if stream {
                            budget.charge(1)?;
                            stream_iterations.push((super::producers::StreamProducer::Value(value.raw() as usize), scopes.function_boundary.clone()));
                        }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::Guard { target, value, else_body, else_param_slot, optional, .. } => {
                        let actual = expression_type(types, value.raw() as usize, budget)?;
                        let (success, error) = if optional {
                            if else_param_slot.is_some() { return Err(IrVerifyError::new("generic optional guard has an error binding")); }
                            let success = match &actual {
                                SchemeType::Optional(item) => { budget.charge_scheme_clone(item)?; (**item).clone() }
                                SchemeType::Ground(Type::Optional(item)) => { budget.charge_clone(item)?; SchemeType::Ground((**item).clone()) }
                                _ => return Err(IrVerifyError::new("generic optional guard has no optional source")),
                            };
                            (success, None)
                        } else {
                            let (success, error) = BodyTypeRef::Scheme(&actual).result_parts().ok_or_else(|| IrVerifyError::new("generic Result guard has no Result source"))?;
                            (success.materialize(budget)?, Some(error.materialize(budget)?))
                        };
                        let handler = branch_scope(&scope, &mut scopes, budget)?;
                        if let Some(slot) = else_param_slot {
                            let error = error.ok_or_else(|| IrVerifyError::new("generic guard handler has no error source"))?;
                            budget.charge_scheme_clone(&error)?;
                            if slot >= slot_count || writers.insert(slot, error.clone()).is_some() { return Err(IrVerifyError::new("generic guard failure binding is duplicated or out of bounds")); }
                            declare(&handler, &mut scopes, slot, error, false, None, budget)?;
                        }
                        let handler_block = else_body.block_identity();
                        let handler_statements = else_body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(handler_statements.len())?;
                        if !super::super::indexed_block_can_return_with_decoder(store, handler_block, Some(decoder))? { return Err(IrVerifyError::new("generic guard failure branch can complete")); }
                        let mut bindings = Vec::new();
                        for (slot, ty) in target_bindings(target, &success, budget)? {
                            budget.charge_scheme_clone(&ty)?;
                            if slot >= slot_count || writers.insert(slot, ty.clone()).is_some() { return Err(IrVerifyError::new("generic guard success binding is duplicated or out of bounds")); }
                            bindings.push((slot, ty, false, None));
                        }
                        if optional {
                            pending.push(Obligation::GuardPublish { statements, position: position + 1, scope, value: value_contract, bindings, source: value.raw() as usize, actual, payload: success });
                        } else {
                            pending.push(Obligation::Publish { statements, position: position + 1, scope, value: value_contract, bindings });
                        }
                        pending.push(Obligation::Block { statements: handler_statements.into(), position: 0, scope: handler, value: None });
                        pending.push(Obligation::Expression(value.raw() as usize, scope));
                        continue;
                    }
                    schema::StmtView::Defer { value, .. } => {
                        if !store.function_metadata.get(owner.index()).is_some_and(|metadata| matches!(metadata.callable_kind, crate::sema::types::CallableKind::Proc | crate::sema::types::CallableKind::Stream)) {
                            return Err(IrVerifyError::new("generic defer has no cleanup-capable owner"));
                        }
                        if completion_group.is_some() && scope.error_boundary.is_none() && !noncompleting.contains(&(value.raw() as usize)) {
                            let actual = expression_type(types, value.raw() as usize, budget)?;
                            if let Some(error) = completion_result_error(&actual, budget)? {
                                push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                            }
                        }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::Return { value: returned } if noncompleting.contains(&(returned.raw() as usize)) => {
                        expressions.push(returned.raw() as usize);
                    }
                    schema::StmtView::Return { value: returned } => {
                        let actual = expression_type(types, returned.raw() as usize, budget)?;
                        if stream_item.is_some() {
                            if actual != SchemeType::Ground(Type::Unit) { return Err(IrVerifyError::new("generic stream returns an eager value")); }
                            expressions.push(returned.raw() as usize);
                            pending.push(Obligation::Block { statements, position: position + 1, scope, value: value_contract });
                            for instruction in expressions { pending.push(Obligation::Expression(instruction, scope)); }
                            continue;
                        }
                        let returned_site = store.scheme_application_returns.binary_search_by_key(&(instruction as u32), |site| site.instruction).ok()
                            .map(|index| store.scheme_application_returns[index]);
                        let mut original_result_source = None;
                        if completion_group.is_some() {
                            if returned_site.is_some() {
                                if completion_sources.remove(&instruction).is_some() {
                                    return Err(IrVerifyError::new("application return conflicts with Proc completion source evidence"));
                                }
                            } else {
                                let source = completion_sources.remove(&instruction)
                                    .ok_or_else(|| IrVerifyError::new("generic Proc return has no authenticated completion source"))?;
                                let original_result = !matches!(source.form, crate::runtime::eval::SchemeCompletionSourceForm::LiftedValue);
                                if let Some(source_type) = completion_source_contribution(decoder, types, &scope, &scopes, &expression_scopes, &visited, returned.raw() as usize, source, budget)? {
                                    push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::ReturnedResult, &source_type, budget)?;
                                    if original_result { original_result_source = Some(source_type); }
                                }
                            }
                        }
                        if let Some(site) = returned_site {
                            budget.charge(1)?;
                            if site.function.raw() != decoder.owner {
                                return Err(IrVerifyError::new("application return has a wrong or duplicate owner"));
                            }
                            let FullCallableContract::Scheme(id) = function.contract else { unreachable!() };
                            let application = bounded(scheme_scope.at_instruction(instruction)?.owned_requirements(store.scheme(id)?)?.applications, &store.scheme_applications, "scheme application range is invalid")?
                                .get(site.application as usize).and_then(|application| application.invocation()).ok_or_else(|| IrVerifyError::new("scheme return application ordinal is out of scope"))?;
                            let envelope = bounded(application.proc_returns, &store.scheme_proc_returns, "scheme return envelope range is invalid")?
                                .get(site.envelope as usize).ok_or_else(|| IrVerifyError::new("scheme return envelope ordinal is out of scope"))?;
                            let source = decode_scheme_type(store, scheme_scope, application.result, budget, 0)?;
                            let output = decode_scheme_type(store, scheme_scope, envelope.result, budget, 0)?;
                            if !body_types_equal(&source, &actual) {
                                return Err(IrVerifyError::new("application return disagrees with its actual producer or envelope"));
                            }
                            if completion_group.is_some() {
                                push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::ApplicationSource, &source, budget)?;
                            }
                            if !body_types_equal(&output, expected_return) {
                                return Err(IrVerifyError::new("application return producer has no matching proc envelope"));
                            }
                            if tails.remove(&instruction).is_some_and(|tail| !body_types_equal(&tail, &actual)) { return Err(IrVerifyError::new("application return tail disagrees with its actual producer")); }
                            nested.push(Obligation::ApplicationReturn { instruction, value: returned.raw() as usize, site });
                        } else {
                            let joined_result_source = if let (Some(group), Some(source)) = (completion_group, original_result_source.as_ref()) {
                                if !body_types_equal(source, &actual) {
                                    return Err(IrVerifyError::new("authenticated Proc completion source disagrees with its returned operand"));
                                }
                                super::wrappers::completion_accepts_returned_result(store, scheme_scope, group, source, expected_return, budget)?
                            } else { false };
                            let related_return = !actual.matches_body_return(expected_return)
                                && (super::methods::written_path_return_matches(store, decoder.owner, scheme_scope, &actual, expected_return, budget)?
                                    || super::applications::known_argument_assignment_matches(store, decoder.owner, scheme_scope, &actual, expected_return, budget)?);
                            let normalized_error_return = !joined_result_source && !related_return
                                && store.function_metadata.get(owner.index()).is_some_and(|metadata| metadata.defaulted_proc_return())
                                && !actual.matches_body_return(expected_return)
                                && actual.matches_defaulted_proc_return(expected_return);
                            if !actual.matches_body_return(expected_return) && !joined_result_source && !related_return && !normalized_error_return {
                                return Err(IrVerifyError::new("generic body return does not match its scheme return"));
                            }
                            if let Some(tail) = tails.remove(&instruction) {
                                let tail_matches = if joined_result_source || related_return || normalized_error_return {
                                    body_types_equal(&tail, &actual)
                                } else {
                                    tail.matches_body_return(expected_return)
                                };
                                if !tail_matches { return Err(IrVerifyError::new("generic tail disagrees with its scheme return")); }
                            }
                        }
                        expressions.push(returned.raw() as usize);
                    }
                    schema::StmtView::Value { value: returned } => {
                        let expected = value_contract.as_ref().ok_or_else(|| IrVerifyError::new("generic statement block contains an unowned value"))?;
                        if position + 1 != statements.len() || !body_assignment_matches(store, decoder.owner, scheme_scope, &expression_type(types, returned.raw() as usize, budget)?, expected, budget)? { return Err(IrVerifyError::new("generic block value disagrees with its contract")); }
                        pending.push(Obligation::Expression(returned.raw() as usize, scope));
                        continue;
                    }
                    schema::StmtView::BreakValue { value } => {
                        if scope.loop_depth == 0 { return Err(IrVerifyError::new("generic break has no lexical loop")); }
                        expressions.push(value.raw() as usize);
                    }
                    schema::StmtView::Break | schema::StmtView::Continue => {
                        if scope.loop_depth == 0 { return Err(IrVerifyError::new("generic loop transfer has no lexical loop")); }
                    }
                    schema::StmtView::If { mut branches, else_body } => {
                        for branch in &mut branches {
                            let (condition_value, body) = branch?;
                            condition(types, condition_value.raw() as usize, crate::sema::types::ConditionRole::Control, budget)?;
                            expressions.push(condition_value.raw() as usize);
                            let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                            budget.charge(statements.len())?;
                            nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: branch_scope(&scope, &mut scopes, budget)?, value: None });
                        }
                        if let Some(body) = else_body {
                            let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                            budget.charge(statements.len())?;
                            nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: branch_scope(&scope, &mut scopes, budget)?, value: None });
                        }
                    }
                    schema::StmtView::PatternIf { branches, else_body, .. } => {
                        for branch in branches {
                            budget.charge(1)?;
                            let (condition, body, captures) = branch?;
                            let inner = pattern_condition_scope(store, scheme_scope, decoder, condition.raw() as usize, captures, types, &scope, &mut scopes, slot_count, &mut writers, &mut pending, &mut visited, &mut expression_scopes, budget)?;
                            let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                            budget.charge(statements.len())?;
                            nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                        }
                        if let Some(body) = else_body {
                            let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                            budget.charge(statements.len())?;
                            nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: branch_scope(&scope, &mut scopes, budget)?, value: None });
                        }
                    }
                    schema::StmtView::ForRecord { target, iter, body, .. } => {
                        let source = expression_type(types, iter.raw() as usize, budget)?;
                        let (item, stream_source, propagated_error) = iteration_item(store, scheme_scope, &source, iter.raw() as usize, propagation_boundary(&scope, &scopes), budget)?;
                        if completion_group.is_some() && scope.error_boundary.is_none()
                            && let Some(error) = propagated_error
                        {
                            push_completion_contribution(&mut completion_contributions, crate::sema::wrapper_operation::WrapperCompletionContribution::PropagatedError, &error, budget)?;
                        }
                        if let Some(source) = stream_source { budget.charge(1)?; stream_iterations.push((source, propagation_boundary(&scope, &scopes).clone())); }
                        let bindings = target_bindings(target, &item, budget)?;
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.loop_depth += 1;
                        for (slot, ty) in bindings {
                            budget.charge_scheme_clone(&ty)?;
                            if slot >= slot_count || writers.insert(slot, ty.clone()).is_some() { return Err(IrVerifyError::new("generic loop binding slot is duplicated or out of bounds")); }
                            declare(&inner, &mut scopes, slot, ty, false, None, budget)?;
                        }
                        expressions.push(iter.raw() as usize);
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                    }
                    schema::StmtView::While { condition: condition_value, body } => {
                        condition(types, condition_value.raw() as usize, crate::sema::types::ConditionRole::Control, budget)?;
                        expressions.push(condition_value.raw() as usize);
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.loop_depth += 1;
                        nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                    }
                    schema::StmtView::PatternWhile { condition, body, captures, .. } => {
                        let mut inner = pattern_condition_scope(store, scheme_scope, decoder, condition.raw() as usize, captures, types, &scope, &mut scopes, slot_count, &mut writers, &mut pending, &mut visited, &mut expression_scopes, budget)?;
                        inner.loop_depth += 1;
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                    }
                    schema::StmtView::Loop { body } => {
                        let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                        budget.charge(statements.len())?;
                        let mut inner = branch_scope(&scope, &mut scopes, budget)?;
                        inner.loop_depth += 1;
                        nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                    }
                    schema::StmtView::Match { value: subject, mut arms, .. } => {
                        let mut subject_type = expression_type(types, subject.raw() as usize, budget)?;
                        expressions.push(subject.raw() as usize);
                        for arm in &mut arms {
                            let (pattern, guard, body) = arm?;
                            let inner = pattern_scope(decoder, pattern.raw(), &subject_type, &scope, &mut scopes, slot_count, &mut writers, budget)?;
                            let statements = body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
                            budget.charge(statements.len())?;
                            nested.push(Obligation::Block { statements: statements.into(), position: 0, scope: inner, value: None });
                            if let Some(guard) = guard {
                                condition(types, guard.raw() as usize, crate::sema::types::ConditionRole::Boolean, budget)?;
                                nested.push(Obligation::Expression(guard.raw() as usize, inner));
                            }
                            subject_type = subject_after_pattern(decoder, pattern.raw(), guard.is_some(), subject_type, budget)?;
                        }
                    }
                    _ => return Err(IrVerifyError::new("generic body has an unsupported statement contract")),
                }
                pending.push(Obligation::Block { statements, position: position + 1, scope, value: value_contract });
                pending.extend(nested);
                for instruction in expressions { pending.push(Obligation::Expression(instruction, scope)); }
            }
        }
    }
    for (configuration, item) in batch_argv_checks {
        if pipeline_configuration_bool(decoder, configuration, "max_argv", &expression_scopes, &scopes, budget)? != Some(false)
            && !scheme_conversion(&item, ValueConversion::Argv, scheme_scope, budget)?
        { return Err(IrVerifyError::new("generic enabled argv batch item has no argv conversion")); }
    }
    let owner_range = store.function_instruction_range(IrFunctionId::from_raw(decoder.owner).ok_or_else(|| IrVerifyError::new("application return owner is invalid"))?.index())?;
    let first_return = store.scheme_application_returns.partition_point(|site| (site.instruction as usize) < owner_range.start);
    let end_return = store.scheme_application_returns.partition_point(|site| (site.instruction as usize) < owner_range.end);
    budget.charge(end_return - first_return)?;
    if store.scheme_application_returns[first_return..end_return].iter().any(|site| !application_returns.contains(&(site.instruction as usize))) {
        return Err(IrVerifyError::new("scheme application return has no actual body instruction"));
    }
    if !completion_sources.is_empty() {
        return Err(IrVerifyError::new("generic Proc completion source is not consumed by its owner return"));
    }
    if namespace_slots != projected_namespaces { return Err(IrVerifyError::new("generic namespace capture has no actual callable projection")); }
    Ok(BodyProof { expressions: visited, writers, statements: visited_statements, streams: stream_iterations, captures, applications, checked_accumulators, completion_contributions, callable_projections })
}

#[cfg(test)]
mod tests {
    use super::super::{FullSchemeBodyFactKind, FullSchemeId, FullSchemeTypeTag, GroundProducerIndex, IR_NONE, IrBlockId, SchemeTypeId, decoder_for_function, effects, verify_function_schemes};
    use crate::runtime::eval::indexed::full::decode::ValueCheckView;
    use super::*;
    use super::super::super::{FullBuilder, FullProgram, FullVerifier};
    use crate::sema::check::Checker;
    use crate::source::SourceMap;
    use crate::syntax::parser::Parser;

    fn build_with(definition: &str, before_build: impl FnOnce(&crate::sema::check::CompactDeclOutput)) -> FullProgram {
        let source = format!("{definition}\n");
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("generic-body-proof.xsh", source.clone());
        let parsed = Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        before_build(&checked);
        FullBuilder::build_compact(&parsed.arena, &checked, &source, Arc::new(sources), source_id).unwrap_or_else(|error| panic!("{source}\n{error:?}"))
    }

    fn build(definition: &str) -> FullProgram { build_with(definition, |_| {}) }

    fn prepare(definition: &str) -> FullProgram {
        let program = build(definition);
        FullVerifier::verify(&program).unwrap();
        program
    }

    #[test]
    fn optional_pattern_guards_authenticate_captures_and_single_evaluation() {
        let mut program = prepare(r#"
pure identity(value) { value }
pure direct(label, other) -> Str {
    let _ = other
    if let note = label { f"{note}" } else { "absent" }
}
pure indirect(label) -> Str {
    if let note = identity(label) { f"{note}" } else { "absent" }
}
pure keep(value) { if let note = value { note } else { null } }
pure exists(value) -> Bool { if let _ = value { true } else { false } }
var reads = 0
proc observed(value) [] { reads += 1; value }
proc counted(value) [error] -> Result[Str] {
    if let note = observed(value)? { f"{note}" } else { "absent" }
}
assert direct(null, false) == "absent"
assert direct("text", false) == "text"
assert indirect(null) == "absent"
assert indirect("computed") == "computed"
assert keep(null) == null
assert keep(7) == 7
assert keep("kept") == "kept"
assert !exists(null)
assert exists(7)
assert counted(null)? == "absent"
assert counted("once")? == "once"
assert reads == 2
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let shared = Arc::new(program.clone());
        for force_frames in [false, true] {
            let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*shared.sources).clone());
            evaluator.indexed_program = Some(Arc::clone(&shared));
            evaluator.force_frames = force_frames;
            for step in 0..shared.driver_step_count().unwrap() {
                let flow = evaluator.eval_indexed_driver_step(step, crate::source::Span::at(shared.store.source_id, 0)).unwrap().unwrap();
                assert!(matches!(flow, None | Some(crate::runtime::eval::Flow::Continue(_))), "frames={force_frames}: {flow:?}");
            }
        }
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "direct").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let guard = program.store.scheme_guards.iter().position(|guard| range.contains(&(guard.comparison_instruction as usize))).unwrap();
        let comparison = program.store.scheme_guards[guard].comparison_instruction as usize;
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let foreign = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        wrong_source.store.scheme_guards[guard].source_instruction = foreign as u32;
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let schema::ExprView::MatchExpr { mut arms, .. } = decoder.expression_view(comparison).unwrap() else { panic!("optional condition"); };
        let (_, _, absent) = arms.next().unwrap().unwrap();
        let (capture, _, present) = arms.next().unwrap().unwrap();
        let schema::PatternView::Bind { slot, .. } = decoder.checked_pattern_view(capture.raw()).unwrap() else { panic!("captured binding"); };
        let read = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let mut wrong_capture = program.clone();
        wrong_capture.store.in_place.take();
        wrong_capture.store.data[read] = program.store.data[foreign];
        assert!(FullVerifier::verify(&wrong_capture).is_err());
        let mut wrong_null_arm = program.clone();
        wrong_null_arm.store.in_place.take();
        wrong_null_arm.store.data[absent.raw() as usize] = program.store.data[present.raw() as usize];
        assert!(FullVerifier::verify(&wrong_null_arm).is_err());
        let mut wrong_output = program.clone();
        wrong_output.store.in_place.take();
        let output = wrong_output.store.scheme_guards.iter_mut().find_map(|guard| guard.output.as_mut()).unwrap();
        output.nonnull_when = !output.nonnull_when;
        assert!(FullVerifier::verify(&wrong_output).is_err());
    }

    #[test]
    fn inferred_capture_authenticates_a_comprehension_writer() {
        let mut program = prepare("let letters = [f\"{item}\" for item in range(2)]\nlet numbers = [item for item in range(2)]\npure choose(value) -> Str { letters[value.bit_and(1)] }\nassert choose(1) == \"1\"\n");
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
        let captures = program.store.functions[owner].captures.bounds(program.store.captures.len()).unwrap();
        let capture = captures.into_iter().find(|&index| program.store.string(program.store.captures[index].name).unwrap() == "letters").unwrap();
        let identity = program.store.binding_identities.iter().position(|binding| program.store.string(binding.name).unwrap() == "numbers").unwrap();
        program.store.captures[capture].binding_identity = identity as u32;
        program.store.captures[capture].name = program.store.binding_identities[identity].name;
        program.store.captures[capture].owner = program.store.binding_identities[identity].owner;
        let failure = FullVerifier::verify(&program).expect_err("a captured string table cannot use an integer comprehension writer");
        assert_eq!(failure.message, "storage declaration disagrees with its read contract");
    }

    #[test]
    fn cold_contextual_empty_map_discard_preserves_finite_effects() {
        let mut program = prepare("proc discard() [] -> Unit { let _ = map.empty(); map.empty() }\ndiscard()\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let operation = program.store.runtime_ops.iter().position(|op| *op == super::super::super::RuntimeOp::MapEmpty).unwrap();
        let mut wrong_factory = program.clone();
        wrong_factory.store.runtime_ops[operation] = super::super::super::RuntimeOp::JsonEncode;
        let error = FullVerifier::verify(&wrong_factory).unwrap_err();
        assert!(error.message.contains("effect") || error.message.contains("argument") || error.message.contains("contract"), "{error:?}");
    }

    #[test]
    fn cold_contextual_empty_maps_preserve_independent_native_contexts() {
        let mut program = prepare(r#"
proc discard() [] -> Unit { let _ = map.empty(); map.empty() }
proc main() [error] {
    discard()
    let names: Map[Int, Str] = map.empty()
    let values = map.empty().set(key: 1, value: [7])
    let labels = map.empty().set(value: "two", key: "second")
    let dynamic: Map[Str, Any] = map.empty()
    print names.len()
    print values.get(key: 1)?[0]
    print labels.get("second")?
    print dynamic.len()
    let _ = map.empty()
}
proc dynamic(value: Any) [] {
    let table: Map[Str, Any] = map.empty()
    let _ = table.set("entry", value)
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
    }

    #[test]
    fn cold_fresh_map_argument_domains_authenticate_aliases_and_operands() {
        use super::super::super::{ExecutableOwner, FullCheckedExprPurpose, FullCheckedExprType, IrFunctionId, TypeId};
        let mut program = prepare(r#"
proc fresh(invalid_key: List[Int], foreign: Int) [] {
    let _ = invalid_key
    let _ = foreign
    let values = map.empty().set(value: [7], key: "entry")
    let _ = values
}
proc constrained(wrong: Bool) [] -> Map[Str, List[Int]] {
    let _ = wrong
    map.empty().set(value: [7], key: "entry")
}
proc incompatible() [] -> Map[Str, Int] { map.empty().set("entry", 1) }
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "fresh").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Method { name: "set", .. }))).unwrap();
        let schema::ExprView::Method { receiver, args, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let arguments = program.store.blocks[args.block_identity_for_test().index()].instructions.bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[arguments.start], 2);
        let mut swapped = program.clone();
        swapped.store.extra.swap(arguments.start + 1, arguments.start + 2);
        assert!(FullVerifier::verify(&swapped).unwrap_err().message.contains("contract"));
        let args = args.collect::<Result<Vec<_>, _>>().unwrap();
        let schema::ExprView::Param(_) = decoder.expression_view(args[0].raw() as usize).unwrap() else { unreachable!() };
        let mut wrong_key = program.clone();
        let key_payload = program.store.data[args[0].raw() as usize].range().start as usize;
        wrong_key.store.extra[key_payload] = 0;
        assert!(FullVerifier::verify(&wrong_key).unwrap_err().message.contains("contract"));
        let schema::ExprView::Param(_) = decoder.expression_view(receiver.raw() as usize).unwrap() else { unreachable!() };
        let mut foreign_alias = program.clone();
        let receiver_payload = program.store.data[receiver.raw() as usize].range().start as usize;
        foreign_alias.store.extra[receiver_payload] = 1;
        assert!(FullVerifier::verify(&foreign_alias).unwrap_err().message.contains("contract"));
        let operation = program.store.runtime_ops.iter().position(|op| *op == super::super::super::RuntimeOp::MapEmpty).unwrap();
        for replacement in [super::super::super::RuntimeOp::SetEmpty, super::super::super::RuntimeOp::FsTempDir] {
            let mut wrong_factory = program.clone();
            wrong_factory.store.runtime_ops[operation] = replacement;
            let error = FullVerifier::verify(&wrong_factory).unwrap_err();
            assert!(error.message.contains("contract") || error.message.contains("effect"), "{error:?}");
        }
        let conflicting = (0..program.store.semantic.type_count()).map(|index| TypeId::new(index).unwrap())
            .find(|id| program.store.semantic.to_type(*id).unwrap() == Type::Map(Box::new(Type::Str), Box::new(Type::Int))).unwrap();
        let mut conflicting_result = program.clone();
        let fact = FullCheckedExprType { instruction: instruction as u32, type_id: conflicting, purpose: FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(IrFunctionId::new(owner).unwrap())) };
        match conflicting_result.store.checked_expr_types.binary_search_by_key(&(instruction as u32), |fact| fact.instruction) {
            Ok(index) => conflicting_result.store.checked_expr_types[index] = fact,
            Err(index) => conflicting_result.store.checked_expr_types.insert(index, fact),
        }
        let error = FullVerifier::verify(&conflicting_result).unwrap_err();
        assert_eq!(error.message, "published producer context is unused or has a wrong owner");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "constrained").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Method { name: "set", .. }))).unwrap();
        let schema::ExprView::Method { mut args, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        args.next().unwrap().unwrap();
        let value = args.next().unwrap().unwrap();
        let schema::ExprView::Param(_) = decoder.expression_view(value.raw() as usize).unwrap() else { unreachable!() };
        let mut wrong_value = program.clone();
        wrong_value.store.extra[program.store.data[value.raw() as usize].range().start as usize] = 0;
        assert!(FullVerifier::verify(&wrong_value).unwrap_err().message.contains("contract"));
    }

    #[test]
    fn cold_contextual_nested_record_updates_preserve_replacement_contracts() {
        let mut program = prepare(r#"
type Build = {jobs: Int, tags: List[Str]}
type Config = {build: Build, name: Str = "default"}
proc witness(wrong: Int) [error] {
    let _ = wrong
    let config = Config(build: {jobs: 2, tags: ["old"]}, name: "kept")
    let updated: Config = {...config, build.jobs: 8, build.tags: [], name: "renamed"}
    assert updated.build.tags.len() == 0
}
witness(0)
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "witness").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let update = range.clone().find(|&instruction| program.store.tags[instruction] == super::super::super::FullTag::ExprRecordUpdate).unwrap();
        let schema::ExprView::RecordUpdate { base, .. } = decoder.expression_view(update).unwrap() else { unreachable!() };
        let schema::ExprView::Param(slot) = decoder.expression_view(base.raw() as usize).unwrap() else { unreachable!() };
        assert_ne!(slot, 0);
        let mut wrong_base = program.clone();
        let payload = program.store.data[base.raw() as usize].range().start as usize;
        wrong_base.store.extra[payload] = 0;
        let error = FullVerifier::verify(&wrong_base).unwrap_err();
        assert!(error.message.contains("record update base") || error.message.contains("slot"), "{error:?}");
        let number = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Int(8)))).unwrap();
        let text = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Str("renamed")))).unwrap();
        let mut wrong_replacement = program.clone();
        wrong_replacement.store.tags[number] = program.store.tags[text];
        wrong_replacement.store.data[number] = program.store.data[text];
        let error = FullVerifier::verify(&wrong_replacement).unwrap_err();
        assert!(error.message.contains("contract") || error.message.contains("type"), "{error:?}");
    }

    #[test]
    fn driver_empty_map_method_retains_declared_receiver_domain() {
        for source in [
            r#"var table: Map[List[Int]] = map.empty().set("entry", [1])"#,
            r#"let table: Map[List[Int]] = map.empty().set("entry", [1])"#,
            r#"var table: Map[List[Int]] = map.empty().set("entry", [1]); let values = table.get("entry")?; print values[0]"#,
            r#"var table: Map[List[Int]] = map.empty().set("entry", [1]); table["entry"] += [2]; let values = table.get("entry")?; print values[0]"#,
        ] {
            let mut program = prepare(source);
            program.store.in_place.take();
            FullVerifier::verify(&program).unwrap_or_else(|error| panic!("{source}\n{error:?}"));
        }
    }

    #[test]
    fn driver_empty_map_context_authenticates_its_owner_guard_and_operands_when_cold() {
        use super::super::super::{FullCodec, FullCursor, LoweredType, LoweredTypeCheck};
        let mut program = prepare(r#"
let wrong_key: Any = 2
let wrong_value: Any = true
let other: Map[List[Bool]] = map.empty().set("entry", [true])
var table: Map[List[Int]] = map.empty().set("entry", [1])
"#);
        program.store.in_place.take();
        let fields = |step| {
            let decoder = super::super::decoder_for_driver_step(&program.store, step).unwrap();
            let range = program.store.driver_steps[step].data.range().bounds(program.store.extra.len()).unwrap();
            let mut payload = FullCursor::new(&program.store.extra[range.clone()]);
            let target: Name = FullCodec::decode(&decoder, &mut payload).unwrap();
            let _: Option<LoweredType> = FullCodec::decode(&decoder, &mut payload).unwrap();
            let validation_start = range.start + payload.index;
            let _: Option<LoweredTypeCheck> = FullCodec::decode(&decoder, &mut payload).unwrap();
            let annotation_start = range.start + payload.index;
            let _: Option<Type> = FullCodec::decode(&decoder, &mut payload).unwrap();
            let annotation_end = range.start + payload.index;
            let _: bool = FullCodec::decode(&decoder, &mut payload).unwrap();
            (target, range.start, validation_start..annotation_start, annotation_start..annotation_end, range.start + payload.index)
        };
        let step = (0..program.store.driver_steps.len()).find(|&step| fields(step).0 == "table").unwrap();
        let other = (0..program.store.driver_steps.len()).find(|&step| fields(step).0 == "other").unwrap();
        let (_, target, validation, annotation, initializer) = fields(step);
        let (_, other_target, other_validation, other_annotation, other_initializer) = fields(other);
        let decoder = super::super::decoder_for_driver_step(&program.store, step).unwrap();
        let method = program.store.extra[initializer] as usize;
        let schema::ExprView::Method { receiver, args, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let arguments = args.collect::<Result<Vec<_>, _>>().unwrap();
        let schema::ExprView::List(mut items) = decoder.expression_view(arguments[1].raw() as usize).unwrap() else { unreachable!() };
        let item = items.next().unwrap().unwrap().raw() as usize;
        let integer = program.store.tags.iter().position(|tag| *tag == FullTag::ExprInt).unwrap();
        let boolean = program.store.tags.iter().position(|tag| *tag == FullTag::ExprBool).unwrap();
        let operation = program.store.extra[program.store.data[receiver.raw() as usize].range().start as usize] as usize;
        let reject = |mut changed: FullProgram, expected: &str| {
            changed.store.in_place.take();
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains(expected), "{error:?}");
        };
        let mut wrong_target = program.clone();
        wrong_target.store.extra[target] = program.store.extra[other_target];
        reject(wrong_target, "writer");
        let mut wrong_validation = program.clone();
        wrong_validation.store.extra[validation].copy_from_slice(&program.store.extra[other_validation]);
        reject(wrong_validation, "validation");
        let mut wrong_annotation = program.clone();
        wrong_annotation.store.extra[annotation].copy_from_slice(&program.store.extra[other_annotation]);
        reject(wrong_annotation, "validation");
        let mut wrong_initializer = program.clone();
        wrong_initializer.store.extra[initializer] = program.store.extra[other_initializer];
        reject(wrong_initializer, "belongs to another function");
        let binding = program.store.driver_writers[program.store.driver_steps[step].writers.start as usize].binding_identity as usize;
        let mut wrong_owner = program.clone();
        wrong_owner.store.binding_identities[binding].owner = program.store.binding_identities[binding].name;
        reject(wrong_owner, "owner");
        let mut wrong_factory = program.clone();
        wrong_factory.store.runtime_ops[operation] = super::super::super::RuntimeOp::SetEmpty;
        reject(wrong_factory, "contract");
        for (subject, replacement) in [(arguments[0].raw() as usize, integer), (item, boolean)] {
            let mut changed = program.clone();
            changed.store.tags[subject] = program.store.tags[replacement];
            changed.store.data[subject] = program.store.data[replacement];
            reject(changed, "contract");
        }
    }

    #[test]
    fn driver_map_runtime_validation_preserves_dynamic_admission() {
        for source in [
            r#"let raw: Any = {["entry"]: [1]}; let admitted: Map[List[Int]] = raw.require(Map[List[Int]])?"#,
            "let raw: Any = true; let admitted: Map[List[Int]] = raw.require(Map[List[Int]])?",
        ] {
            let mut program = prepare(source);
            program.store.in_place.take();
            FullVerifier::verify(&program).unwrap_or_else(|error| panic!("{source}\n{error:?}"));
        }
    }

    #[test]
    fn fresh_empty_map_methods_authenticate_constructor_and_arguments_when_cold() {
        let mut program = prepare(r#"
pure make() -> Map[List[Int]] {
    let wrong_key: Any = 2
    let wrong_value: Any = true
    map.empty().set("entry", [1])
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let decoder = decoder_for_function(&program.store, 0).unwrap();
        let range = decoder.instruction_range.clone();
        let method = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "set", .. }))).unwrap();
        let schema::ExprView::Method { receiver, args, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let arguments = args.collect::<Result<Vec<_>, _>>().unwrap();
        let operation = program.store.extra[program.store.data[receiver.raw() as usize].range().start as usize] as usize;
        let mut wrong_factory = program.clone();
        wrong_factory.store.runtime_ops[operation] = super::super::super::RuntimeOp::SetEmpty;
        let error = FullVerifier::verify(&wrong_factory).unwrap_err();
        assert!(error.message.contains("contract"), "{error:?}");
        let integer = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Int(2)))).unwrap();
        let boolean = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Bool(true)))).unwrap();
        let schema::ExprView::List(mut items) = decoder.expression_view(arguments[1].raw() as usize).unwrap() else { unreachable!() };
        let item = items.next().unwrap().unwrap().raw() as usize;
        for (subject, replacement) in [(arguments[0].raw() as usize, integer), (item, boolean)] {
            let mut changed = program.clone();
            changed.store.tags[subject] = program.store.tags[replacement];
            changed.store.data[subject] = program.store.data[replacement];
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains("contract"), "{error:?}");
        }
    }

    #[test]
    fn resource_scope_return_retains_the_ground_owner_effect_contract() {
        prepare("proc choose(root: FsRoot) [fs] -> Int { let ignored = with held = root { return 1 } }\n");
    }

    #[test]
    fn generic_resource_scope_authenticates_its_release_argument() {
        let mut program = prepare("proc choose(root: FsRoot, marker) [fs, error] -> Result[Int] { let _ = marker; with held = root { 1 }? }\n");
        program.store.in_place.take();
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let resource = decoder.instruction_range.clone().find_map(|instruction| {
            let schema::ExprView::ModuleCall { op: super::super::super::RuntimeOp::FsCloseRootIfOpen, mut args, .. } = decoder.expression_view(instruction).ok()? else { return None; };
            Some(args.next().unwrap().unwrap().unwrap().raw() as usize)
        }).unwrap();
        let schema::ExprView::Param(original_slot) = decoder.expression_view(resource).unwrap() else { panic!("release reads its bound resource") };
        assert_ne!(original_slot, 1);
        let mut changed = program.clone();
        let words = changed.store.data[resource].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = 1;
        let error = FullVerifier::verify(&changed).expect_err("the release must name its acquired resource");
        assert!(error.message.contains("managed release has no canonical resource scope"), "{error:?}");
    }

    #[test]
    fn generic_resource_scope_authenticates_captured_error_source() {
        let mut program = prepare("proc choose(root: FsRoot, value, wrong: Result[Int, Str]) [fs, error] { let _ = wrong; with held = root { value }? }\n");
        program.store.in_place.take();
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let source = decoder.instruction_range.clone().find_map(|instruction| {
            let schema::ExprView::Try { value, .. } = decoder.expression_view(instruction).ok()? else { return None; };
            let source = value.raw() as usize;
            let schema::ExprView::Param(slot) = decoder.expression_view(source).ok()? else { return None; };
            (slot >= 3).then_some(source)
        }).unwrap();
        let mut changed = program.clone();
        let words = changed.store.data[source].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&changed).is_err(), "captured errors must come from the actual propagation source");
    }

    #[test]
    fn resource_scope_return_authenticates_cold_release_arguments() {
        let mut program = prepare("proc choose(root: FsRoot, decoy: Bool) [fs] -> Int { let ignored = with held = root { return 1 } }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let decoder = decoder_for_function(&program.store, 0).unwrap();
        let resource = decoder.instruction_range.clone().find_map(|instruction| {
            let schema::ExprView::ModuleCall { op: super::super::super::RuntimeOp::FsCloseRootIfOpen, mut args, .. } = decoder.expression_view(instruction).ok()? else { return None; };
            Some(args.next().unwrap().unwrap().unwrap().raw() as usize)
        }).unwrap();
        let schema::ExprView::Param(original_slot) = decoder.expression_view(resource).unwrap() else { panic!("release reads its bound resource") };
        assert_ne!(original_slot, 1);
        assert!(!program.store.checked_expr_types.iter().any(|fact| fact.instruction as usize == resource));
        let mut changed = program.clone();
        let words = changed.store.data[resource].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(&changed.store.extra[words.clone()], &[original_slot as u32]);
        changed.store.extra[words.start] = 1;
        let error = FullVerifier::verify(&changed).unwrap_err();
        assert!(error.message.contains("managed release has no canonical resource scope"), "{error:?}");
    }

    #[test]
    fn managed_release_authenticates_cold_purpose_and_handover() {
        let mut program = prepare("var saved = false\nproc choose(root: FsRoot, decoy: Bool) [fs] -> Int { let observed = saved; defer { let kept = 1 }; let ignored = with held = root { if decoy { return 1 } }; 2 }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let decoder = decoder_for_function(&program.store, 0).unwrap();
        let managed = decoder.instruction_range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Defer { kind: crate::runtime::eval::DeferKind::ManagedRelease, .. }))).unwrap();
        let ordinary = decoder.instruction_range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Defer { kind: crate::runtime::eval::DeferKind::Always, .. }))).unwrap();
        let condition = match decoder.statement_view(managed).unwrap() {
            schema::StmtView::Defer { value, .. } => match decoder.expression_view(value.raw() as usize).unwrap() {
                schema::ExprView::IfExpr { mut branches, .. } => branches.next().unwrap().unwrap().0.raw() as usize,
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        let handover = decoder.instruction_range.clone().find_map(|instruction| match decoder.statement_view(instruction).ok()? {
            schema::StmtView::Assign { value, .. } => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let opening = decoder.instruction_range.clone().find_map(|instruction| {
            let schema::ExprView::ValueBlock { body, .. } = decoder.expression_view(instruction).ok()? else { return None; };
            let rows = body.map(|row| row.unwrap().raw() as usize).collect::<Vec<_>>();
            rows.contains(&managed).then_some(rows[0])
        }).unwrap();
        let assignment = decoder.instruction_range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Assign { value, .. }) if value.raw() as usize == handover)).unwrap();
        let captures = program.store.functions[0].captures.bounds(program.store.captures.len()).unwrap();
        let capture_slot = (program.store.captures[captures.start].slot_and_flags & !(1 << 31)) as usize;
        for slot in [1, capture_slot] {
            let mut changed = program.clone();
            for instruction in [opening, condition, assignment] {
                let words = changed.store.data[instruction].range().bounds(changed.store.extra.len()).unwrap();
                changed.store.extra[words.start] = slot as u32;
            }
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains("managed release closing slot aliases external storage"), "{slot}: {error:?}");
        }
        for (instruction, offset, word, expected) in [
            (managed, 1, 3, "defer kind is invalid"),
            (ordinary, 1, 2, "managed release has no"),
            (condition, 0, 1, "managed release has no canonical resource scope"),
            (handover, 0, 0, "managed release has no canonical resource scope"),
        ] {
            let mut changed = program.clone();
            assert!(changed.store.in_place.get().is_none());
            let words = changed.store.data[instruction].range().bounds(changed.store.extra.len()).unwrap();
            changed.store.extra[words.start + offset] = word;
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains(expected), "{instruction}: {error:?}");
        }
    }

    #[test]
    fn diverging_resource_scope_authenticates_its_non_completion() {
        let mut program = prepare("proc choose(root: FsRoot, decoy: Bool) [fs] -> Int { let ignored = with held = root { return 1 } }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let decoder = decoder_for_function(&program.store, 0).unwrap();
        let returned = decoder.instruction_range.clone().find(|&instruction| program.store.tags[instruction] == super::super::super::FullTag::StmtReturn).unwrap();
        let mut completing = program.clone();
        completing.store.tags[returned] = super::super::super::FullTag::StmtValue;
        let error = FullVerifier::verify(&completing).unwrap_err();
        assert!(error.message.contains("managed release has no canonical resource scope"), "{error:?}");
    }

    #[test]
    fn forged_return_values_are_bound_to_the_result_contract() {
        let scoped = "proc choose(root: FsRoot, decoy: Bool) [fs] -> FsRoot { let _ = decoy; let ignored = with held = root { return held } }\n";
        let plain = "proc choose(root: FsRoot, decoy: Bool) [fs] -> FsRoot { let _ = decoy; return root }\n\
            proc consume(root: FsRoot) [fs, error] { let kept = choose(root, true); kept.close()? }\n";
        for (label, source) in [("a return inside a resource scope", scoped), ("a plain return", plain)] {
            let mut program = prepare(source);
            program.store.in_place.take();
            FullVerifier::verify(&program).unwrap();
            program.store.in_place.take();
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let range = decoder.instruction_range.clone();
            let returned = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::StmtReturn).unwrap();
            let schema::StmtView::Return { value: actual } = decoder.statement_view(returned).unwrap() else { unreachable!() };
            let actual = actual.raw() as usize;
            let decoy = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
            let mut forged = program.clone();
            forged.store.tags[actual] = program.store.tags[decoy];
            forged.store.data[actual] = program.store.data[decoy];
            forged.store.in_place.take();
            let error = FullVerifier::verify(&forged).expect_err(label);
            assert_eq!(error.message, "ground producer value disagrees with its checked contract", "{label}");
        }
    }

    #[test]
    fn instantiations_of_one_returned_callback_keep_their_own_signatures() {
        let mut program = prepare("pure count_ints(first: Int, ...items: List[Int]) -> Int { first + items.len() }\n\
pure join_texts(separator: Str, ...items: List[Str]) -> Str { items.join(separator) }\n\
pure keep_rest(f, first, ...items) { let _ = f(first, @items); f }\n\
let counter = keep_rest(count_ints, 1, 2, 3)\n\
let joiner = keep_rest(join_texts, \"-\", \"x\", \"y\")\n\
assert counter(10, 20, 30) == 12\n\
assert joiner(\"+\", \"p\", \"q\") == \"p+q\"\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let references = program.store.tags.iter().enumerate().filter(|(_, tag)| **tag == FullTag::ExprFunctionRef).map(|(instruction, _)| instruction).collect::<Vec<_>>();
        assert_eq!(references.len(), 2);
        let mut swapped = program.clone();
        swapped.store.data[references[0]] = program.store.data[references[1]];
        swapped.store.data[references[1]] = program.store.data[references[0]];
        swapped.store.in_place.take();
        let error = FullVerifier::verify(&swapped).expect_err("each instantiation keeps its own callback");
        assert!(error.message.contains("checked function reference identity disagrees with its producer"), "{error:?}");
        assert_eq!(program.store.call_instantiations.len(), 2);
        let mut exchanged = program.clone();
        let (first, second) = (program.store.call_instantiations[0].arguments, program.store.call_instantiations[1].arguments);
        exchanged.store.call_instantiations[0].arguments = second;
        exchanged.store.call_instantiations[1].arguments = first;
        exchanged.store.in_place.take();
        let error = FullVerifier::verify(&exchanged).expect_err("each instantiation keeps its own types");
        assert_eq!(error.message, "generic call argument does not match its checked parameter slot", "{error:?}");
    }

    #[test]
    fn managed_release_authenticates_driver_statement_purposes() {
        let mut program = prepare("tempdir site { let result = with root = fs.open_root(site)? { defer { let kept = 1 }; 3 }?; assert result == 3 }?\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let ordinary = program.store.tags.iter().enumerate().find_map(|(instruction, tag)| {
            if *tag != super::super::super::FullTag::StmtDefer { return None; }
            let words = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
            (program.store.extra[words.start + 1] == crate::runtime::eval::DeferKind::Always as u32).then_some(words.start + 1)
        }).unwrap();
        let mut changed = program.clone();
        changed.store.extra[ordinary] = crate::runtime::eval::DeferKind::ManagedRelease as u32;
        let error = FullVerifier::verify(&changed).unwrap_err();
        assert!(error.message.contains("managed release has no canonical resource scope"), "{error:?}");
    }

    #[test]
    fn resource_scope_return_keeps_explicit_propagation_effect_requirements() {
        let source = "proc rejected(root: FsRoot) [fs] -> Int { defer root.close()?; 1 }\n";
        let mut sources = SourceMap::default();
        let source_id = sources.add_file("resource-explicit-propagation.xsh", source.to_owned());
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckEffectViolation) && diagnostic.message.contains("error")), "{:?}", checked.diagnostics);
    }

    #[test]
    fn guard_effect_exports_authenticate_live_and_absent_prepared_contributions() {
        let mut program = prepare(r#"
proc observe(value: Int) [env, error] -> Result[Int, Error] {
  let _ = env.get_or("XSH_GUARD_EFFECT_COLD", "absent")?
  Ok(value)
}
proc choose(action) -> Result[Unit, Error] {
  if action != null { let _ = action(1)? }
  Ok()
}
proc driver() [env, error] -> Result[Unit, Error] {
  let action: proc(value: Int) [env, error] -> Result[Int, Error] = observe
  let _ = choose(action)?
  let _ = choose(null)?
  Ok()
}
driver()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("guard effects retain their conditional scheme") };
        let root = program.store.scheme(id).unwrap();
        assert_eq!(root.effect_parameters.len, 1);
        let sites = program.store.checked_call_targets.iter().filter(|site| site.function.index() == owner).collect::<Vec<_>>();
        assert_eq!(sites.len(), 2);
        let mut arguments = Vec::new();
        for site in sites {
            let instance = program.store.call_instantiations.iter().find(|instance| instance.instruction == site.instruction).unwrap();
            let arguments_range = instance.arguments.effect_arguments.bounds(program.store.call_effect_arguments.len()).unwrap();
            assert_eq!(arguments_range.len(), 1);
            arguments.push(arguments_range.start);
        }
        let contracts = arguments.iter().map(|&index| program.store.call_effect_arguments[index].expression).collect::<Vec<_>>();
        assert_ne!(contracts[0], contracts[1]);
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        changed.store.call_effect_arguments[arguments[0]].expression = contracts[1];
        changed.store.call_effect_arguments[arguments[1]].expression = contracts[0];
        let error = FullVerifier::verify(&changed).unwrap_err();
        assert!(matches!(error.message.as_str(), "absent guard exports executable effects" | "live guard effect export disagrees with its actual local contribution"), "{error:?}");
        let guards = root.guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(guards.len(), 1);
        let exports = program.store.scheme_guards[guards.start].effects.unwrap();
        let mut omitted_environment = program.clone();
        assert!(omitted_environment.store.in_place.get().is_none());
        let mut terms = std::collections::BTreeSet::new();
        for contract in [exports.local, exports.outward, root.effects] {
            let range = contract.terms.bounds(program.store.scheme_effect_terms.len()).unwrap();
            assert_eq!(range.len(), 1);
            assert!(terms.insert(range.start));
            assert_eq!(program.store.scheme_effect_terms[range.start].mask, crate::sema::effects::EffectSet::all().bits());
            omitted_environment.store.scheme_effect_terms[range.start].mask = crate::sema::effects::EffectSet::singleton(crate::syntax::node::Effect::Error).bits();
        }
        let error = FullVerifier::verify(&omitted_environment).unwrap_err();
        assert!(error.message.starts_with("executable operation is absent from its guarded effect contribution"), "{error:?}");
    }

    #[test]
    fn propagation_relationships_authenticate_actual_sources_and_whole_return_consumers() {
        let mut program = prepare(r#"
proc observe(value: Int) [error] -> Result[Int, Error] { Ok(value) }
proc apply(action, value: Int) [error] -> Result[Unit, Error] { let _ = action(value)?; Ok() }
proc driver() [error] -> Result[Unit, Error] {
  let observer: proc(value: Int) [error] -> Result[Int, Error] = observe
  apply(observer, 5)
}
driver()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "apply").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("the callback body retains its quantified application contract") };
        let wrappers = program.store.scheme(id).unwrap().wrappers.bounds(program.store.scheme_wrappers.len()).unwrap();
        let index = wrappers.clone().find(|&index| matches!(program.store.scheme_wrappers[index], super::super::super::schemes::FullWrapper::Propagation { .. })).unwrap();
        let super::super::super::schemes::FullWrapper::Propagation { source, returned } = program.store.scheme_wrappers[index] else { unreachable!() };
        assert_ne!(source, returned);
        let integer = (0..program.store.semantic.type_count()).map(|index| super::super::super::TypeId::new(index).unwrap())
            .find(|id| program.store.semantic.to_type(*id).unwrap() == Type::Int).unwrap();
        for root in [source, returned] {
            let node = program.store.scheme_types[root.index()];
            assert_eq!(node.tag, super::super::super::schema::FullSchemeTypeTag::Result);
            let leaf = node.first as usize;
            assert!(matches!(program.store.scheme_types[leaf].tag, super::super::super::schema::FullSchemeTypeTag::Parameter | super::super::super::schema::FullSchemeTypeTag::Ground));
            let mut changed = program.clone();
            assert!(changed.store.in_place.get().is_none());
            changed.store.scheme_types[leaf].tag = super::super::super::schema::FullSchemeTypeTag::Ground;
            changed.store.scheme_types[leaf].first = integer.raw();
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "propagation relationship disagrees with its physical source or authored return");
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn resource_scope_return_preserves_primary_flow_after_frontend_disposal() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/resource-scope-return.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("resource-scope-return.xsh", crate::loader::entry_source_from_text("resource-scope-return.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("verify_resource_scope_return", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "{:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(result.output.stdout.is_empty(), "{:?}", result.output.stdout);
            let stderr = std::str::from_utf8(&result.output.stderr).unwrap();
            assert!(stderr.contains("cleanup error [fs-lock]") && stderr.contains("lock handle is not active"), "{stderr}");
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "{force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn resource_failure_tails_require_physical_completion_and_owned_error_resource_proofs() {
        let source = include_str!("../../../../../../tests/fixtures/runtime/resource-scope-failure-tail.xsh");
        let source = source.replace("lock: FsLock", "lock: FsLock, decoy: Bool");
        let mut program = prepare(&format!("{source}\nproc foreign_failure(lock: FsLock) [fs, error] -> Result[Unit] {{ with held = lock {{ fail \"foreign\" }} }}\n"));
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let decoder = decoder_for_function(&program.store, 0).unwrap();
        let mut range = decoder.instruction_range.clone();
        let returned = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Return { value }) if program.store.tags[value.raw() as usize] == super::super::super::FullTag::ExprValueBlock => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert_eq!(program.store.tags[returned.1], super::super::super::FullTag::ExprValueBlock);
        assert!(!super::super::super::indexed_expr_can_complete(&decoder, returned.1, 0).unwrap());
        let failure = range.clone().find(|&instruction| matches!(
            decoder.statement_view(instruction),
            Ok(schema::StmtView::Return { value }) if program.store.tags[value.raw() as usize] == super::super::super::FullTag::ExprErr
        )).unwrap();
        let message = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ModuleCall { op: super::super::super::RuntimeOp::ErrorFailure, mut args, .. }) => Some(args.next().unwrap().unwrap().unwrap().raw() as usize),
            _ => None,
        }).unwrap();
        let resource = range.find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ModuleCall { op, mut args, .. }) if op != super::super::super::RuntimeOp::ErrorFailure => Some(args.next().unwrap().unwrap().unwrap().raw() as usize),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(resource), Ok(schema::ExprView::Param(_))));

        let mut completing = program.clone();
        completing.store.in_place.take();
        assert!(completing.store.in_place.get().is_none());
        completing.store.tags[failure] = super::super::super::FullTag::StmtValue;
        let changed = decoder_for_function(&completing.store, 0).unwrap();
        assert!(matches!(changed.statement_view(failure), Ok(schema::StmtView::Value { .. })));
        assert!(super::super::super::indexed_expr_can_complete(&changed, returned.1, 0).unwrap());
        let error = FullVerifier::verify(&completing).unwrap_err();
        assert!(error.message.contains("managed release has no canonical resource scope"), "{error:?}");

        let mut wrong_message = program.clone();
        wrong_message.store.in_place.take();
        assert!(wrong_message.store.in_place.get().is_none());
        assert!(matches!(decoder.expression_view(message), Ok(schema::ExprView::Str(_))));
        wrong_message.store.tags[message] = super::super::super::FullTag::ExprParam;
        wrong_message.store.data[message] = program.store.data[resource];
        let error = FullVerifier::verify(&wrong_message).unwrap_err();
        assert_eq!(error.message, "ground native operation arguments have no matching contract");

        let mut wrong_resource = program.clone();
        wrong_resource.store.in_place.take();
        assert!(wrong_resource.store.in_place.get().is_none());
        let payload = wrong_resource.store.data[resource].range().bounds(wrong_resource.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        assert_ne!(wrong_resource.store.extra[payload.start], 1);
        wrong_resource.store.extra[payload.start] = 1;
        let error = FullVerifier::verify(&wrong_resource).unwrap_err();
        assert_eq!(error.message, "managed release has no canonical resource scope");

        let foreign = decoder_for_function(&program.store, 1).unwrap();
        let foreign_value = foreign.instruction_range.clone().find_map(|instruction| match foreign.statement_view(instruction) {
            Ok(schema::StmtView::Return { value }) if program.store.tags[value.raw() as usize] == super::super::super::FullTag::ExprValueBlock => Some(value.raw()),
            _ => None,
        }).unwrap();
        let mut foreign_owner = program.clone();
        foreign_owner.store.in_place.take();
        assert!(foreign_owner.store.in_place.get().is_none());
        let payload = foreign_owner.store.data[returned.0].range().bounds(foreign_owner.store.extra.len()).unwrap();
        assert_eq!(foreign_owner.store.extra[payload.start] as usize, returned.1);
        foreign_owner.store.extra[payload.start] = foreign_value;
        let error = FullVerifier::verify(&foreign_owner).unwrap_err();
        assert_eq!(error.message, "full IR instruction belongs to another function");
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn imported_effect_union_executes_after_frontend_disposal_on_both_routes() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let source = std::fs::read_to_string(fixtures.join("runtime/exported-effect-union.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("exported-effect-union.xsh", crate::loader::entry_source_from_text("exported-effect-union.xsh", source), vec![fixtures.join("modules/full-inference-effect-union")]);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("verify_effect_union", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "{:?}", result.output.diagnostics);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert_eq!(result.output.stdout, b"integer callback\ntext callback\nunion preserved\n");
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "{force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn retry_no_completion_accepts_the_original_imperative_source() {
        prepare("proc spin() { loop { let attempt = retry [] { assert false }; break } }\n");
    }

    #[test]
    fn retry_no_completion_requires_cold_termination_and_delay_contracts() {
        use super::super::super::{ExecutableOwner, FullCallableContract, FullCheckedExprPurpose, IrFunctionId};
        let mut program = prepare("proc spin() { let spare: Any = true; loop { let attempt = retry [0ms] { assert false }; break } }\nproc empty() [] {}\npure broad_error() -> Error { error.failure(\"spare\") }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let fact = program.store.checked_expr_types.iter().position(|fact| matches!(fact.purpose, FullCheckedExprPurpose::CapturedErrorContract(_))).unwrap();
        let retry = program.store.checked_expr_types[fact].instruction;
        assert!(super::super::checked_expression_type_id(&program.store, retry).is_none());
        let mut missing = program.clone();
        missing.store.checked_expr_types.remove(fact);
        assert_eq!(FullVerifier::verify(&missing).unwrap_err().message, "capture or retry has no checked Result contract");
        let mut wrong_role = program.clone();
        wrong_role.store.checked_expr_types[fact].purpose = FullCheckedExprPurpose::CheckedContract { function_ref: None };
        let error = FullVerifier::verify(&wrong_role).unwrap_err();
        assert_eq!(error.message, "checked expression type row is neither callable, a structured error, nor a With error source");
        let broad = program.store.functions.iter().find(|function| program.store.string(function.name).unwrap() == "broad_error").unwrap();
        let FullCallableContract::Ground(signature) = broad.contract else { panic!("broad error is ground") };
        let mut wrong_error = program.clone();
        wrong_error.store.checked_expr_types[fact].type_id = program.store.semantic.signature_return_type(signature).unwrap();
        assert_eq!(FullVerifier::verify(&wrong_error).unwrap_err().message, "captured error contract disagrees with its actual retry errors");
        let condition = program.store.tags.iter().enumerate().find_map(|(instruction, tag)| (matches!(tag, super::super::super::FullTag::BoolBool | super::super::super::FullTag::ExprBool) && program.store.payload(program.store.data[instruction].range()).unwrap() == [0]).then_some(instruction)).unwrap();
        let mut completing = program.clone();
        let words = completing.store.data[condition].range().bounds(completing.store.extra.len()).unwrap();
        assert_eq!(&completing.store.extra[words.clone()], &[0]);
        completing.store.extra[words.start] = 1;
        let error = FullVerifier::verify(&completing).unwrap_err();
        assert_eq!(error.message, "capture or retry has no checked Result contract");
        let delay = program.store.tags.iter().position(|tag| *tag == super::super::super::FullTag::ExprDuration).unwrap();
        let boolean = program.store.tags.iter().position(|tag| *tag == super::super::super::FullTag::ExprBool).unwrap();
        assert!(!program.store.checked_expr_types.iter().any(|fact| [delay, boolean].contains(&(fact.instruction as usize))));
        let mut wrong_delay = program.clone();
        wrong_delay.store.tags.swap(delay, boolean);
        wrong_delay.store.data.swap(delay, boolean);
        let error = FullVerifier::verify(&wrong_delay).unwrap_err();
        assert!(error.message.contains("producer") && error.message.contains("contract"), "{error:?}");
        let function = (0..program.store.functions.len()).find(|index| program.store.function_instruction_range(*index).unwrap().contains(&delay)).unwrap();
        let empty = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "empty").unwrap();
        let mut foreign = program.clone();
        foreign.store.checked_expr_types[fact].purpose = FullCheckedExprPurpose::CapturedErrorContract(ExecutableOwner::Function(IrFunctionId::new(empty).unwrap()));
        assert_eq!(FullVerifier::verify(&foreign).unwrap_err().message, "captured error contract belongs to another owner");
        let mut wrong_source = program.clone();
        wrong_source.store.checked_expr_types[fact].instruction = boolean as u32;
        wrong_source.store.checked_expr_types.sort_by_key(|fact| fact.instruction);
        assert_eq!(FullVerifier::verify(&wrong_source).unwrap_err().message, "captured error contract has no physical retry");
        let mut duplicate = program.clone();
        duplicate.store.checked_expr_types.push(program.store.checked_expr_types[fact]);
        duplicate.store.checked_expr_types.sort_by_key(|fact| fact.instruction);
        assert_eq!(FullVerifier::verify(&duplicate).unwrap_err().message, "checked expression type rows are not strictly ordered expression facts");
        let mut wrong_owner = program.clone();
        wrong_owner.store.functions[function].contract = program.store.functions[empty].contract;
        let error = FullVerifier::verify(&wrong_owner).unwrap_err();
        assert!(error.message.contains("effect") && error.message.contains("owner"), "{error:?}");
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn retry_no_completion_preserves_error_cleanup_and_frames_after_disposal() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/retry-no-completion.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("retry-no-completion.xsh", crate::loader::entry_source_from_text("retry-no-completion.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("retry_no_completion", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "{:?}", result.output.diagnostics);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "{force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn conditional_line_receivers_preserve_cold_iteration_contracts() {
        let mut program = prepare(r#"
pure lengths(text: Str) -> Int {
    let lines = if text == "" { [] } else { text.lines() }
    var total = 0
    for line in lines { total += line.byte_len() }
    total
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let program = Arc::new(program);
        let key = program.symbol_owner().with_current(|| crate::runtime::eval::LoweredFunctionKey::Name(Name::intern("lengths")));
        for force_frames in [false, true] {
            let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
            evaluator.force_frames = force_frames;
            evaluator.indexed_program = Some(Arc::clone(&program));
            for (input, expected) in [("", 0), ("a\nbc", 3)] {
                let actual = evaluator.call_indexed_direct(key, crate::runtime::eval::CallableKind::Pure, &[crate::runtime::value::Value::Str(Arc::from(input))], crate::source::Span::at(program.store.source_id, 0)).unwrap().unwrap();
                assert_eq!(actual, crate::runtime::value::Value::Int(expected), "frames={force_frames}");
            }
        }
    }

    #[test]
    fn resolved_result_context_receivers_preserve_inference_and_cold_contracts() {
        let mut program = prepare(r#"
pure relay(value, stage) -> Result[Unit] { value.context(stage) }
pure inferred() -> Result[Unit] { relay(Err(error.failure("failed")), "stage") }
pure dynamic(value: Any) -> Result[Unit] { value.require(Result[Unit])?.context("stage") }
pure closure(values: List[Result[Unit]]) { values |> map { |value| value.context("stage") } }
pure mixed(text: Str) -> Result[Int] {
    let value: Result[Str] = if text == "" { Err(error.failure("empty")) } else { Ok(text) }
    value?.byte_len()
}
pure nested(wrong: Unit) -> Result[Unit] {
    let _ = wrong
    let spare = "trim"
    let original: Result[Result[Unit]] = Err(error.failure("failed"))
    original?.context("stage")
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "nested").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let method = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Method { name: "context", .. }))).unwrap();
        let spelling = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Str("trim")))).unwrap();
        let mut wrong_method = program.clone();
        let method_payload = program.store.data[method].range().start as usize;
        wrong_method.store.extra[method_payload + 1] = program.store.extra[program.store.data[spelling].range().start as usize];
        let error = FullVerifier::verify(&wrong_method).unwrap_err();
        assert!(error.message.contains("contract"), "{error:?}");
        let schema::ExprView::Method { receiver, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let schema::ExprView::Try { value, .. } = decoder.expression_view(receiver.raw() as usize).unwrap() else { unreachable!() };
        let mut wrong_receiver = program.clone();
        let schema::ExprView::Param(slot) = decoder.expression_view(value.raw() as usize).unwrap() else { unreachable!() };
        assert_ne!(slot, 0);
        let operand_payload = program.store.data[value.raw() as usize].range().start as usize;
        wrong_receiver.store.extra[operand_payload] = 0;
        let error = FullVerifier::verify(&wrong_receiver).unwrap_err();
        assert!(error.message.contains("contract") || error.message.contains("propagation"), "{error:?}");
    }

    #[test]
    fn fresh_result_context_accepts_written_return_consumers() {
        prepare("error Failure = Rejected(message: Str)\npure expected_failure() -> Result[Int, Error] { Err(Failure.Rejected(message: \"closed callback failed\"), cause: error.failure(\"closed cause\")).context(\"closed-observer\", \"closed callback\") }\n");
    }

    #[test]
    fn fresh_result_context_written_returns_reject_wrong_method_when_cold() {
        let mut program = prepare("error Failure = Rejected(message: Str)\npure expected_failure() -> Result[Int, Error] { let spare = \"trim\"; Err(Failure.Rejected(\"failure\")).context(\"stage\") }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let method = program.store.tags.iter().position(|tag| *tag == super::super::super::FullTag::ExprMethod).unwrap();
        let function = (0..program.store.functions.len()).find(|index| program.store.function_instruction_range(*index).unwrap().contains(&method)).unwrap();
        let decoder = decoder_for_function(&program.store, function).unwrap();
        let spelling = decoder.instruction_range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Str("trim")))).unwrap();
        let spelling = program.store.extra[program.store.data[spelling].range().start as usize];
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        let words = changed.store.data[method].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start + 1] = spelling;
        let error = FullVerifier::verify(&changed).unwrap_err();
        assert!(error.message.starts_with("ground method has no receiver contract") || error.message.starts_with("ground method has no registered parameter contract"), "{error:?}");
    }

    #[test]
    fn exit_effects_infer_and_reach_compact_owner_contracts() {
        prepare(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/snippets/spec/49-exit.xsh")));
        for source in [
            "proc leave(code: Int) { exit code }\nproc relay() [process] { leave(77) }\n",
            "proc leave(code: Int) [process] { exit code }\n",
            "exit 77\n",
        ] { prepare(source); }
    }

    #[test]
    fn exit_effects_reject_empty_pure_and_excluded_contracts() {
        use crate::diagnostic::{DiagnosticCode, Severity};
        for (source, code) in [
            ("proc leave() [] { exit 77 }\n", DiagnosticCode::CheckEffectViolation),
            ("pure leave() { exit 77 }\n", DiagnosticCode::CheckPureRun),
            ("proc leave() [process] { without process { exit 77 } }\n", DiagnosticCode::CheckEffectViolation),
            ("proc leave() { exit 77 }\nproc relay() [] { leave() }\n", DiagnosticCode::CheckEffectViolation),
        ] {
            let mut sources = SourceMap::default();
            let source_id = sources.add_file("exit-effects.xsh", source.to_owned());
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error && diagnostic.code == Some(code)), "{source}\n{:?}", checked.diagnostics);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn record_list_conditionals_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/record-list-conditionals.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("record-list-conditionals.xsh", crate::loader::entry_source_from_text("record-list-conditionals.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("record_list_conditionals", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn record_list_conditionals_authenticate_unknown_arms() {
        let mut program = prepare(r#"type Row = {value: Str}
pure values(rows: List[Row]) -> List[Str] { [row.value for row in rows] }
proc choose(stored: Record, erased: Any, numbers: List[Int]) -> Result[List[Str]] {
    let rows = if "rows" in stored { stored.get("rows")?.require(List[Row])? } else {
        let spare_record: Any = stored
        let spare_erased: Any = erased
        let spare_numbers: Any = numbers
        []
    }
    Ok(values(rows))
}
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
        let empty = program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::ExprList).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        for slot in [0, 1, 2] {
            let spare = program.store.function_instruction_range(owner).unwrap().filter(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).last().unwrap();
            let mut changed = program.clone();
            changed.store.tags.swap(empty, spare);
            changed.store.data.swap(empty, spare);
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains("producer") && error.message.contains("contract"), "header slot {slot}: {error:?}");
        }
    }

    #[test]
    fn fresh_result_context_consumers_reject_wrong_physical_inputs() {
        fn swap_rows(program: &FullProgram, left: usize, right: usize) -> FullProgram {
            let mut changed = program.clone();
            changed.store.tags.swap(left, right);
            changed.store.data.swap(left, right);
            for fact in &mut changed.store.checked_expr_types {
                if fact.instruction as usize == left { fact.instruction = right as u32; }
                else if fact.instruction as usize == right { fact.instruction = left as u32; }
            }
            changed.store.checked_expr_types.sort_by_key(|fact| fact.instruction);
            changed
        }
        fn rejects(program: &FullProgram, input: &str) {
            let error = FullVerifier::verify(program).unwrap_err();
            assert!(error.message.starts_with("ground producer value disagrees with its checked contract")
                || error.message.starts_with("checked value input disagrees with its contract")
                || error.message.starts_with("checked value input has no producer contract")
                || error.message.starts_with("ground method has no receiver contract")
                || error.message.starts_with("ground method has no registered parameter contract"), "{input}: {error:?}");
        }
        let mut program = prepare(r#"
error Failure = Bad(message: Str)
error Cause = Bad(message: Str)
error Other = Bad(message: Str)
pure choose(erased: Any) -> Result[Unit, Error] {
    let spare: Result[Str, Error] = Ok("wrong")
    let compatible: Result[Unit, Error] = Ok()
    let alias: Result[Str, Error] = spare
    let spare_bool: Any = true
    let spare_name: Any = "trim"
    let alternate: Result[Unit, Other] = Err(Other.Bad("other"))
    let original: Result[Unit, Error] = Err(Failure.Bad("outer"), cause: Cause.Bad("cause")).context("stage", "detail")
    original
}
let observed = choose("data")
assert observed != Ok()
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (guard, method, checked) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), .. }) if program.store.tags[value.raw() as usize] == super::super::super::FullTag::ExprMethod => Some((instruction, value.raw() as usize, check.ty.id)),
            _ => None,
        }).unwrap();
        let schema::ExprView::Method { receiver, args, name: "context", .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let receiver = receiver.raw() as usize;
        let arguments = args.collect::<Result<Vec<_>, _>>().unwrap().into_iter().map(|argument| argument.raw() as usize).collect::<Vec<_>>();
        assert_eq!(arguments.len(), 2);
        let mut constructor = receiver;
        let mut subjects = Vec::new();
        while let schema::ExprView::MatchExpr { value, mut arms, .. } = decoder.expression_view(constructor).unwrap() {
            let (pattern, guard, body) = arms.next().unwrap().unwrap();
            assert!(guard.is_none() && arms.next().is_none());
            assert!(matches!(decoder.checked_pattern_view(pattern.raw()).unwrap(), schema::PatternView::Bind { .. }));
            subjects.push(value.raw() as usize);
            constructor = body.raw() as usize;
        }
        assert!(matches!(decoder.expression_view(constructor).unwrap(), schema::ExprView::Err { cause: Some(_), .. }));
        assert_eq!(subjects.len(), 2);
        let primary = subjects[0];
        let cause = subjects[1];
        let compatible = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Ok(value)) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Unit)))).unwrap();
        FullVerifier::verify(&swap_rows(&program, receiver, compatible)).unwrap();
        let spare = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Ok(value)) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Str("wrong"))))).unwrap();
        rejects(&swap_rows(&program, receiver, spare), "success payload");
        let boolean = range.clone().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::ExprBool).unwrap();
        for (name, input) in [("error", primary), ("cause", cause), ("kind", arguments[0]), ("message", arguments[1])] { rejects(&swap_rows(&program, input, boolean), name); }
        let alias = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot != 0)).unwrap();
        let mut erased = swap_rows(&program, receiver, alias);
        let words = erased.store.data[receiver].range().bounds(erased.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        erased.store.extra[words.start] = 0;
        assert!(!erased.store.checked_expr_types.iter().any(|fact| fact.instruction as usize == receiver));
        rejects(&erased, "untyped receiver");
        let alternate = program.store.checked_expr_types.iter().find(|fact| range.contains(&(fact.instruction as usize)) && fact.instruction as usize != receiver && program.store.tags[fact.instruction as usize] == super::super::super::FullTag::ExprErr).unwrap().type_id;
        let mut wrong_family = program.clone();
        let words = wrong_family.store.data[guard].range().bounds(wrong_family.store.extra.len()).unwrap();
        assert_eq!(wrong_family.store.extra[words.start + 2], checked.raw());
        wrong_family.store.extra[words.start + 2] = alternate.raw();
        for fact in &mut wrong_family.store.checked_expr_types {
            if fact.instruction as usize == guard {
                assert!(fact.is_contract());
                fact.type_id = alternate;
            }
        }
        rejects(&wrong_family, "error family");
        let spelling = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Str("trim")))).unwrap();
        let spelling = program.store.extra[program.store.data[spelling].range().start as usize];
        assert_eq!(program.store.string(spelling).unwrap(), "trim");
        let mut wrong_method = program.clone();
        let words = wrong_method.store.data[method].range().bounds(wrong_method.store.extra.len()).unwrap();
        assert_eq!(program.store.string(wrong_method.store.extra[words.start + 1]).unwrap(), "context");
        wrong_method.store.extra[words.start + 1] = spelling;
        rejects(&wrong_method, "method selection");
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn fresh_result_context_preserves_cause_and_frames_after_disposal() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/fresh-result-context.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("fresh-result-context.xsh", crate::loader::entry_source_from_text("fresh-result-context.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("fresh_result_context", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn generic_pattern_conditions_authenticate_captures_and_branch_scopes() {
        let program = prepare(r#"
pure keep(payload, source: Result[Int]) {
    let _ = "wrong"
    let previous = if let Ok(earlier) = source { earlier } else { 0 }
    let selected = if let Ok(later) = source { later + previous } else { 0 }
    {payload, selected}
}
pure other(payload) { payload }
"#);
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let branches = range.clone().filter_map(|instruction| {
            let Ok(schema::ExprView::PatternIf { mut branches, .. }) = decoder.expression_view(instruction) else { return None };
            let (condition, _, captures) = branches.next().unwrap().unwrap();
            let block = captures.block_identity_for_test();
            let captures = captures.collect::<Result<Vec<_>, _>>().unwrap();
            assert_eq!(captures.len(), 1);
            Some((condition.raw() as usize, block, captures[0]))
        }).collect::<Vec<_>>();
        assert_eq!(branches.len(), 2);
        let (condition, capture_block, captured) = branches[1];
        let capture_words = program.store.blocks[capture_block.index()].instructions.bounds(program.store.extra.len()).unwrap();
        let mut wrong_capture = program.clone();
        wrong_capture.store.in_place.take();
        wrong_capture.store.extra[capture_words.start + 1] = 0;
        assert!(FullVerifier::verify(&wrong_capture).unwrap_err().message.contains("capture"));
        let schema::ExprView::MatchExpr { mut arms, .. } = decoder.expression_view(condition).unwrap() else { unreachable!() };
        let (pattern, _, yes) = arms.next().unwrap().unwrap();
        let (_, _, no) = arms.next().unwrap().unwrap();
        let mut false_success = program.clone();
        false_success.store.in_place.take();
        false_success.store.data[yes.raw() as usize] = program.store.data[no.raw() as usize];
        assert_eq!(FullVerifier::verify(&false_success).unwrap_err().message, "generic pattern condition binds on failure");
        let read = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(slot)) if slot == captured)).unwrap();
        let words = program.store.data[read].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        let mut sibling_capture = program.clone();
        sibling_capture.store.in_place.take();
        sibling_capture.store.extra[words.start] = u32::try_from(branches[0].2).unwrap();
        assert_eq!(FullVerifier::verify(&sibling_capture).unwrap_err().message, "generic body reads an uninitialized slot");
        let mut wrong_projection = program.clone();
        wrong_projection.store.in_place.take();
        assert_eq!(wrong_projection.store.patterns[pattern.raw() as usize], super::super::super::FullPatternTag::ResultOk);
        wrong_projection.store.patterns[pattern.raw() as usize] = super::super::super::FullPatternTag::ResultErr;
        assert!(FullVerifier::verify(&wrong_projection).is_err());
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && fact.instruction as usize == read && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let text = program.store.scheme_body_facts.iter().find(|fact| fact.function.index() == owner && program.store.tags[fact.instruction as usize] == FullTag::ExprStr && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut wrong_type = program.clone();
        wrong_type.store.in_place.take();
        wrong_type.store.scheme_body_facts[fact].value = text.value;
        assert!(FullVerifier::verify(&wrong_type).is_err());
        let other = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "other").unwrap();
        let mut wrong_owner = program.clone();
        wrong_owner.store.in_place.take();
        wrong_owner.store.scheme_body_facts[fact].function = IrFunctionId::new(other).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).unwrap_err().message.contains("ownership"));
    }

    #[test]
    fn generic_pattern_conditions_authenticate_symbolic_result_subjects() {
        let program = prepare("pure keep(payload, value) { if let Ok(found) = value { return {payload, found} }; {payload, found: 0} }\n");
        let _symbols = program.symbol_owner().enter();
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let condition = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| {
            let Ok(schema::StmtView::PatternIf { mut branches, .. }) = decoder.statement_view(instruction) else { return None };
            Some(branches.next().unwrap().unwrap().0.raw() as usize)
        }).unwrap();
        let schema::ExprView::MatchExpr { value, .. } = decoder.expression_view(condition).unwrap() else { unreachable!() };
        let scopes = super::super::prepare_tables(&program.store).unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        assert!(matches!(super::super::scoped_expression_type(&program.store, &decoder, condition as u32, &scopes.scopes, &mut budget).unwrap(), Some(SchemeType::Ground(Type::Bool))));
        let subject = super::super::scoped_expression_type(&program.store, &decoder, value.raw(), &scopes.scopes, &mut budget).unwrap().unwrap();
        assert!(matches!(subject, SchemeType::Result(..)));
        assert!(subject.closed_ground_type().is_none());
        let read = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let words = program.store.data[read].range().bounds(program.store.extra.len()).unwrap();
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        wrong_source.store.extra[words.start] = 0;
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && fact.instruction as usize == condition && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let integer = program.store.scheme_body_facts.iter().find(|fact| fact.function.index() == owner && program.store.tags[fact.instruction as usize] == FullTag::ExprInt && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut wrong_condition = program.clone();
        wrong_condition.store.in_place.take();
        wrong_condition.store.scheme_body_facts[fact].value = integer.value;
        assert!(FullVerifier::verify(&wrong_condition).is_err());
    }

    #[test]
    fn generic_schema_headers_reject_another_callable_owner() {
        let program = prepare("type Row[T] = {value: Int}\npure first(payload, item: Row[Int]) -> Row[Int] { let _ = payload; item }\npure second(payload, item: Row[Str]) -> Row[Str] { let _ = payload; item }\nlet integer: Row[Int] = {value: 1}\nlet text: Row[Str] = {value: 2}\nlet a = first(1, integer)\nlet b = second(2, text)\n");
        let first = program.store.functions.iter().find(|function| program.store.string(function.name).is_ok_and(|name| name == "first")).unwrap();
        let second = program.store.functions.iter().find(|function| program.store.string(function.name).is_ok_and(|name| name == "second")).unwrap();
        let (FullCallableContract::Scheme(first), FullCallableContract::Scheme(second)) = (first.contract, second.contract) else { panic!("generic owners") };
        let first_params = program.store.scheme(first).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let second_params = program.store.scheme(second).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let first_index = first_params.start + 1;
        let second_index = second_params.start + 1;
        let mut forged = program.clone();
        let first_schema = forged.store.scheme_params[first_index].schema;
        forged.store.scheme_params[first_index].schema = forged.store.scheme_params[second_index].schema;
        forged.store.scheme_params[second_index].schema = first_schema;
        assert!(FullVerifier::verify(&forged).is_err());
        let mut forged = program.clone();
        let first_result = forged.store.schemes[first.index()].return_schema;
        forged.store.schemes[first.index()].return_schema = forged.store.schemes[second.index()].return_schema;
        forged.store.schemes[second.index()].return_schema = first_result;
        assert!(FullVerifier::verify(&forged).is_err());
    }

    #[test]
    fn ground_callback_parameter_schema_rejects_another_function_owner() {
        let program = prepare("type Row[T] = {value: Int}\ntype IntCallback = pure(value: Row[Int]) -> Int\ntype StrCallback = pure(value: Row[Str]) -> Int\npure first(callback: IntCallback) -> Int { let row: Row[Int] = {value: 1}; callback(row) }\npure second(callback: StrCallback) -> Int { let row: Row[Str] = {value: 2}; callback(row) }\n");
        let first = program.store.functions.iter().position(|function| program.store.string(function.name).is_ok_and(|name| name == "first")).unwrap();
        let second = program.store.functions.iter().position(|function| program.store.string(function.name).is_ok_and(|name| name == "second")).unwrap();
        let mut forged = program.clone();
        forged.store.in_place.take();
        let first_root = forged.store.function_parameter_schemas[first][0];
        forged.store.function_parameter_schemas[first][0] = forged.store.function_parameter_schemas[second][0];
        forged.store.function_parameter_schemas[second][0] = first_root;
        assert!(FullVerifier::verify(&forged).is_err());
    }

    #[test]
    fn module_requirement_schema_rejects_wrong_owned_arguments_and_identities() {
        use crate::sema::constants::SchemaComponent;
        use crate::runtime::eval::require::PreparedSchema;
        let program = prepare("type Row[T] = {value: Int}\ntype Plugin = module { export let handler: pure(value: List[Row[Int]]) -> Int }\nlet raw: Any = null\nlet checked = raw.require(Plugin)\n");
        let _symbols = program.symbol_owner().enter();
        let index = program.store.prepared_schemas.iter().position(|schema| matches!(schema.as_ref(), PreparedSchema::Module(_))).unwrap();
        assert!(FullVerifier::verify(&program).is_ok());
        let mut wrong_argument = program.clone();
        wrong_argument.store.in_place.take();
        let PreparedSchema::Module(module) = Arc::make_mut(&mut wrong_argument.store.prepared_schemas[index]) else { unreachable!() };
        let module = Arc::make_mut(module);
        let field = Arc::make_mut(&mut module.context.children).get_mut(&SchemaComponent::Field(Name::intern("handler"))).unwrap();
        let argument = Arc::make_mut(&mut field.children).get_mut(&SchemaComponent::CallableParameter(Name::intern("value"))).unwrap();
        let item = Arc::make_mut(&mut argument.children).get_mut(&SchemaComponent::Item).unwrap();
        item.instances[0].arguments[0] = Type::Str;
        assert!(FullVerifier::verify(&wrong_argument).is_err());
        let mut wrong_owner = program.clone();
        wrong_owner.store.in_place.take();
        let PreparedSchema::Module(module) = Arc::make_mut(&mut wrong_owner.store.prepared_schemas[index]) else { unreachable!() };
        let identities = Arc::make_mut(&mut Arc::make_mut(module).identities);
        identities.values_mut().next().unwrap().module = Some(Arc::from("other-module"));
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn invocation_signature_retains_verified_parameter_and_return_schemas() {
        use crate::sema::constants::SchemaComponent;
        let program = prepare("type Row[T] = {value: Int}\npure select(payload, items: List[Row[Int]]) -> Row[Str] { let _ = payload; let _ = items; Row(value: 4) }\nlet items: List[Row[Int]] = [{value: 7}]\nlet result = select(\"x\", items)\n");
        let _symbols = program.symbol_owner().enter();
        let target = program.store.functions.iter().position(|function| program.store.string(function.name).is_ok_and(|name| name == "select")).unwrap();
        let instance = program.store.call_instantiations.iter().find(|instance| instance.arguments.type_arguments.len != 0).unwrap();
        let scopes = super::super::prepare_tables(&program.store).unwrap();
        let (substitution, signature) = super::super::verify_external_invocation_signature(&scopes, &program.store, target, &instance.arguments).unwrap();
        let parameter = signature.parameters[1].as_ref().unwrap();
        let item = parameter.children.get(&SchemaComponent::Item).unwrap();
        assert_eq!(item.instances[0].arguments, [SchemeType::Ground(Type::Int)]);
        let result = signature.result.as_ref().unwrap();
        assert_eq!(result.instances[0].arguments, [SchemeType::Ground(Type::Str)]);
        assert!(super::super::invocation_callable_type(&program.store, target, &substitution).is_err());
    }

    #[test]
    fn external_invocation_rejects_forged_owner_operation() {
        let program = prepare("pure twice(value) { value + value }\nlet result = twice(7)\n");
        let target = program.store.functions.iter().position(|function| program.store.string(function.name).is_ok_and(|name| name == "twice"))
            .expect("checked owner function");
        let instance = program.store.call_instantiations.iter().find(|instance| instance.arguments.operation_bindings.len != 0)
            .expect("checked owner invocation").arguments;
        let scopes = super::super::prepare_tables(&program.store).expect("verified owner scopes");
        super::super::verify_external_invocation(&scopes, &program.store, target, &instance)
            .expect("checked owner operation verifies");
        let mut forged = program.store.clone();
        let operation = instance.operation_bindings.start as usize;
        forged.call_operation_bindings[operation] = super::super::super::schemes::FullOperationBinding::Forwarded(0);
        assert!(super::super::verify_external_invocation(&scopes, &forged, target, &instance).is_err());
    }

    #[test]
    fn external_guard_calls_require_the_owners_ground_binding() {
        use super::super::super::guard_schemes::FullGuardBinding;
        let program = prepare(r#"
pure render(name, suffix) { if suffix != null { f"{name}:{suffix}" } else { f"{name}" } }
pure live(name, suffix) { render(name, suffix) }
proc observe(suffix: Str?) -> Result[Unit] {
    assert live("pkg", suffix) != ""
    Ok()
}
observe(null)?
"#);
        let owner = |name: &str| program.store.functions.iter()
            .position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let range = program.store.function_instruction_range(owner("observe")).unwrap();
        let instance = program.store.call_instantiations.iter().find(|instance|
            range.contains(&(instance.instruction as usize)) && instance.arguments.guard_call_bindings.len == 1
        ).expect("concrete call to live").arguments;
        let scopes = super::super::prepare_tables(&program.store).unwrap();
        let target = owner("live");
        super::super::verify_external_invocation(&scopes, &program.store, target, &instance)
            .expect("checked optional guard packet");
        let slot = instance.guard_call_bindings.start as usize;
        assert!(matches!(program.store.call_guard_bindings[slot], FullGuardBinding::Optional(_)));
        for invalid in [FullGuardBinding::Null, FullGuardBinding::Call(0), FullGuardBinding::Recursive] {
            let mut store = program.store.clone();
            store.call_guard_bindings[slot] = invalid;
            assert!(super::super::verify_external_invocation(&scopes, &store, target, &instance).is_err());
        }
    }

    #[test]
    fn materialized_named_callable_values_require_owned_instances_and_targets() {
        let program = prepare("pure identity(payload) { payload }\npure other(payload) { [payload] }\nproc keep(action, value) { let _ = action(value); value }\nproc relay(value) { let wrapped = Ok(value); keep(identity, wrapped) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "relay").unwrap();
        let other = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "other").unwrap();
        let mut range = program.store.function_instruction_range(owner).unwrap();
        let instruction = range.find(|&instruction| program.store.tags[instruction] == super::super::super::FullTag::ExprFunctionRef).unwrap();
        let instance = program.store.call_instantiations.iter().position(|instance| instance.instruction as usize == instruction).unwrap();
        let target = program.store.checked_call_targets.iter().position(|target| target.instruction as usize == instruction).unwrap();
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == instruction && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut missing_instance = program.clone();
        missing_instance.store.call_instantiations.remove(instance);
        assert!(FullVerifier::verify(&missing_instance).is_err());
        let mut missing_target = program.clone();
        missing_target.store.checked_call_targets.remove(target);
        assert!(FullVerifier::verify(&missing_target).is_err());
        let mut foreign_owner = program.clone();
        foreign_owner.store.scheme_body_facts[fact].function = IrFunctionId::new(other).unwrap();
        assert!(FullVerifier::verify(&foreign_owner).is_err());
        let mut missing_fact = program.clone();
        remove_scheme_body_fact(&mut missing_fact, fact);
        assert!(FullVerifier::verify(&missing_fact).is_err());
        let mut wrong_target = program.clone();
        wrong_target.store.extra[program.store.data[instruction].range().start as usize] = IrFunctionId::new(other).unwrap().raw();
        assert!(FullVerifier::verify(&wrong_target).is_err());
        let mut coordinated_target = wrong_target;
        coordinated_target.store.checked_call_targets[target].function = IrFunctionId::new(other).unwrap();
        assert!(FullVerifier::verify(&coordinated_target).is_err());
        let argument = program.store.call_instantiations[instance].arguments.type_arguments.start as usize;
        let ty = program.store.call_type_arguments[argument].ty;
        let mut foreign_substitution = program.clone();
        foreign_substitution.store.scheme_types[ty.index()].first = u32::MAX;
        assert!(FullVerifier::verify(&foreign_substitution).is_err());
    }

    #[test]
    fn generic_scheme_value_calls_authenticate_owned_sources_and_bindings() {
        let program = prepare("pure items(maybe) { maybe?.items ?? [] }\npure other(maybe) { maybe?.other ?? [] }\npure relay(maybe) { let lookup = items; lookup(maybe) }\npure foreign(maybe) { let lookup = other; lookup(maybe) }\npure direct(maybe, wrong) { items(maybe) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "relay").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let foreign_range = program.store.function_instruction_range(foreign).unwrap();
        let site = program.store.scheme_callable_calls.iter().position(|site| range.contains(&(site.instruction as usize))).unwrap();
        let foreign_site = program.store.scheme_callable_calls.iter().find(|site| foreign_range.contains(&(site.instruction as usize))).unwrap();
        let call = program.store.scheme_callable_calls[site].instruction as usize;
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::DynamicCall { callee, mut args, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        let super::super::super::decode::CallArgView::Single(argument) = args.next().unwrap().unwrap() else { unreachable!() };
        let callee = callee.raw() as usize;
        let argument = argument.raw() as usize;
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == callee && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut wrong_owner = program.clone();
        wrong_owner.store.scheme_body_facts[fact].function = IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
        let mut missing_source = program.clone();
        remove_scheme_body_fact(&mut missing_source, fact);
        assert!(FullVerifier::verify(&missing_source).is_err());
        let mut wrong_relationship = program.clone();
        wrong_relationship.store.scheme_callable_calls[site].relationship = foreign_site.relationship;
        assert!(FullVerifier::verify(&wrong_relationship).is_err());
        let mut missing_invocation = program.clone();
        missing_invocation.store.call_instantiations.retain(|instance| instance.instruction as usize != call);
        assert!(FullVerifier::verify(&missing_invocation).is_err());
        assert_eq!(program.store.tags[callee], super::super::super::FullTag::ExprParam);
        assert_eq!(program.store.tags[argument], super::super::super::FullTag::ExprParam);
        let lookup = program.store.extra[program.store.data[callee].range().start as usize];
        let input = program.store.extra[program.store.data[argument].range().start as usize];
        assert_ne!(lookup, input);
        let mut wrong_callee = program.clone();
        wrong_callee.store.extra[program.store.data[callee].range().start as usize] = input;
        assert!(FullVerifier::verify(&wrong_callee).is_err());
        let mut wrong_argument = program.clone();
        wrong_argument.store.extra[program.store.data[argument].range().start as usize] = lookup;
        assert!(FullVerifier::verify(&wrong_argument).is_err());
        let direct = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "direct").unwrap();
        let direct_range = program.store.function_instruction_range(direct).unwrap();
        let direct_call = program.store.checked_call_targets.iter().find(|call| direct_range.contains(&(call.instruction as usize))).unwrap().instruction as usize;
        let mut wrong_target = program.clone();
        wrong_target.store.extra[program.store.data[direct_call].range().start as usize] = program.store.scheme_callable_values[foreign_site.relationship as usize].canonical.raw();
        wrong_target.store.checked_call_targets.iter_mut().find(|target| target.instruction as usize == direct_call).unwrap().function = program.store.scheme_callable_values[foreign_site.relationship as usize].canonical;
        assert!(FullVerifier::verify(&wrong_target).is_err());
        let direct_decoder = super::super::decoder_for_function(&program.store, direct).unwrap();
        let (schema::ExprView::Call { mut args, .. } | schema::ExprView::DirectPureCall { mut args, .. }) = direct_decoder.expression_view(direct_call).unwrap() else { unreachable!() };
        let super::super::super::decode::CallArgView::Single(argument) = args.next().unwrap().unwrap() else { unreachable!() };
        let argument = argument.raw() as usize;
        let mut wrong_binding = program.clone();
        wrong_binding.store.extra[program.store.data[argument].range().start as usize] = 1;
        assert!(FullVerifier::verify(&wrong_binding).is_err());
    }

    #[test]
    fn generic_pipeline_alias_calls_authenticate_values_and_invocations() {
        let program = prepare("pure identity(value) { value }\npure other(value) { [value] }\npure aliased(value) { let action = identity; let again = action; [value] |> map(again) }\npure foreign(value) { let action = other; [value] |> map(action) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "aliased").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let foreign_range = program.store.function_instruction_range(foreign).unwrap();
        let site = program.store.scheme_callable_calls.iter().position(|site| range.contains(&(site.instruction as usize))).unwrap();
        let foreign_site = program.store.scheme_callable_calls.iter().find(|site| foreign_range.contains(&(site.instruction as usize))).unwrap();
        let instruction = program.store.scheme_callable_calls[site].instruction as usize;
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::DynamicCall { callee, mut args, .. } = decoder.expression_view(instruction).unwrap() else { panic!("alias retains its actual callable value") };
        let super::super::super::decode::CallArgView::Single(argument) = args.next().unwrap().unwrap() else { unreachable!() };
        let callee = callee.raw() as usize;
        let argument = argument.raw() as usize;
        assert!(matches!(decoder.expression_view(callee), Ok(schema::ExprView::Param(_))));
        assert!(matches!(decoder.expression_view(argument), Ok(schema::ExprView::Param(_))));
        let mut missing_invocation = program.clone();
        missing_invocation.store.call_instantiations.retain(|instance| instance.instruction as usize != instruction);
        assert!(FullVerifier::verify(&missing_invocation).is_err());
        let mut wrong_relationship = program.clone();
        wrong_relationship.store.scheme_callable_calls[site].relationship = foreign_site.relationship;
        assert!(FullVerifier::verify(&wrong_relationship).is_err());
        let mut wrong_value = program.clone();
        wrong_value.store.extra[program.store.data[callee].range().start as usize] = program.store.extra[program.store.data[argument].range().start as usize];
        assert!(FullVerifier::verify(&wrong_value).is_err());
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == callee && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut foreign_owner = program.clone();
        foreign_owner.store.scheme_body_facts[fact].function = IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&foreign_owner).is_err());
    }

    #[test]
    fn generic_pipeline_aliases_preserve_effect_and_erasure_rejections() {
        for source in [
            "proc effect(value) [env] { let _ = env.get(\"HOME\"); value }\npure mapped(value) { let action = effect; [value] |> map(action) }\n",
            "pure identity(value) { value }\npure mapped(value) { let action: Pure = identity; [value] |> map(action) }\n",
            "pure mapped(action: Any, value) { [value] |> map(action) }\n",
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}\n{:?}", checked.diagnostics);
        }
    }

    #[test]
    fn ground_pipeline_aliases_reject_generic_targets_and_foreign_metadata() {
        let program = prepare("let prefix = \"captured:\"\npure decorated(value: Str, suffix: Str = \"!\") -> Str { prefix + value + suffix }\npure identity(value) { value }\npure observed(payload) { let action = decorated; {payload, rows: [\"kept\"] |> map(action)} }\npure generic_owner(value) { let action = identity; [value] |> map(action) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "observed").unwrap();
        let generic_owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "generic_owner").unwrap();
        let target = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "decorated").unwrap();
        let generic_target = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "identity").unwrap();
        let reference = |owner| program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::ExprFunctionRef).unwrap();
        let instruction = reference(owner);
        let generic = reference(generic_owner);
        let target_fact = program.store.checked_call_targets.iter().position(|fact| fact.instruction as usize == instruction).unwrap();
        let mut missing_target = program.clone();
        missing_target.store.checked_call_targets.remove(target_fact);
        assert!(FullVerifier::verify(&missing_target).is_err());
        let mut wrong_target = program.clone();
        let destination = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
        let source = program.store.data[generic].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(destination.len(), source.len());
        wrong_target.store.extra[destination].copy_from_slice(&program.store.extra[source]);
        wrong_target.store.checked_call_targets[target_fact].function = IrFunctionId::new(generic_target).unwrap();
        assert!(FullVerifier::verify(&wrong_target).is_err());
        let mut wrong_kind = program.clone();
        wrong_kind.store.function_metadata[target].callable_kind = crate::sema::types::CallableKind::Proc;
        assert!(FullVerifier::verify(&wrong_kind).is_err());
        let mut wrong_capture = program.clone();
        let capture = program.store.functions[target].captures.bounds(program.store.captures.len()).unwrap().next().unwrap();
        wrong_capture.store.captures[capture].binding_identity = u32::MAX;
        assert!(FullVerifier::verify(&wrong_capture).is_err());
    }



    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_imported_aliases_retain_captures_and_defaults_after_disposal() {
        let work = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
        std::fs::create_dir_all(&work).unwrap();
        let modules = tempfile::tempdir_in(work).unwrap();
        std::fs::write(modules.path().join("helpers.xsh"), "##! Callable stage fixture.\nlet prefix = \"module:\"\n## Render an item with its captured prefix and default suffix.\nexport pure render(value: Str, suffix: Str = \"!\") -> Str { prefix + value + suffix }\n## Preserve the callable value.\nexport let format = render\n").unwrap();
        std::fs::write(modules.path().join("foreign.xsh"), "##! Foreign callable namespace.\n## Preserve an integer.\nexport pure keep(value: Int) -> Int { value }\n## Retain the foreign callable.\nexport let format = keep\n").unwrap();
        let source = "use helpers\nuse foreign\npure local(payload) { let action = helpers.format; let again = action; {payload, rows: [\"local\"] |> map(again)} }\npure exported(payload) { {payload, rows: [\"exported\"] |> map(helpers.format)} }\ntest imported_aliases { assert local(7) == {payload: 7, rows: [\"module:local!\"]}; assert local(\"kept\").payload == \"kept\"; assert exported(7).rows == [\"module:exported!\"] }\n";
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("imported-pipeline-alias.xsh", crate::loader::entry_source_from_text("imported-pipeline-alias.xsh", source.to_string()), vec![modules.path().to_path_buf()]);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let program = FullBuilder::build_compact(&parsed.arena, &checked, source, Arc::new(sources.clone()), source_id).unwrap();
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "local").unwrap();
        let target = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "render").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let field = range.clone().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::ExprField).unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::Field { base, name, .. } = decoder.expression_view(field).unwrap() else { panic!("actual exported alias projection") };
        assert_eq!(name, "format");
        let field_words = program.store.data[field].range().bounds(program.store.extra.len()).unwrap();
        let mut wrong_export = program.clone();
        let wrong_name = program.symbol_owner().intern("prefix").symbol().raw();
        wrong_export.store.extra[field_words.start + 1] = wrong_name;
        assert!(FullVerifier::verify(&wrong_export).is_err());
        let base_words = program.store.data[base.raw() as usize].range().bounds(program.store.extra.len()).unwrap();
        let mut wrong_binding = program.clone();
        wrong_binding.store.extra[base_words.start] = 0;
        assert!(FullVerifier::verify(&wrong_binding).is_err());
        let capture = program.store.functions[owner].captures.bounds(program.store.captures.len()).unwrap().next().unwrap();
        let foreign_binding = program.store.binding_identities.iter().position(|binding| program.store.string(binding.name).unwrap() == "foreign").unwrap() as u32;
        let mut foreign_namespace = program.clone();
        foreign_namespace.store.captures[capture].binding_identity = foreign_binding;
        assert!(FullVerifier::verify(&foreign_namespace).is_err());
        let mut missing_capture = program.clone();
        missing_capture.store.captures[capture].binding_identity = u32::MAX;
        assert!(FullVerifier::verify(&missing_capture).is_err());
        let mut wrong_kind = program.clone();
        wrong_kind.store.function_metadata[target].callable_kind = crate::sema::types::CallableKind::Proc;
        assert!(FullVerifier::verify(&wrong_kind).is_err());
        let target_capture = program.store.functions[target].captures.bounds(program.store.captures.len()).unwrap().next().unwrap();
        let mut mutable_capture = program.clone();
        mutable_capture.store.captures[target_capture].slot_and_flags |= 1 << 31;
        assert!(FullVerifier::verify(&mutable_capture).is_err());
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("imported_aliases", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn imported_pipeline_declarations_preserve_ground_and_generic_environments() {
        super::super::super::tests::run_with_large_stack(|| {
            let work = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
            std::fs::create_dir_all(&work).unwrap();
            let modules = tempfile::tempdir_in(work).unwrap();
            std::fs::write(modules.path().join("operations.xsh"), r#"##! Imported declaration fixture.
let prefix = "module:"
## Render through the original environment and default.
export pure render(value: Str, suffix: Str = "!") -> Str { prefix + value + suffix }
## Preserve each caller's item domain.
export pure identity(value) { value }
## Require the actual two-argument signature.
export pure pair(value, other) { [value, other] }
"#).unwrap();
            std::fs::write(modules.path().join("foreign.xsh"), r#"##! Foreign declaration fixture.
let prefix = "foreign:"
## Render through a different environment.
export pure render(value: Str, suffix: Str = "!") -> Str { prefix + value + suffix }
## Require a different generic arity.
export pure identity(value, other) { let _ = other; value }
## Preserve the two-argument signature.
export pure pair(value, other) { [value, other] }
"#).unwrap();
            let source = r#"use operations
use foreign
pure declared(payload) { {payload, rows: ["kept"] |> map(operations.render)} }
pure imported(value) { [value] |> map(operations.identity) }
pure projected(value) { let action = operations.identity; let again = action; [value] |> map(again) }
pure dormant(value) { var counter = 0; counter = 1; let action = operations.identity; [value] |> map(action) }
test imported_declarations {
  assert declared(7) == {payload: 7, rows: ["module:kept!"]}
  assert declared("retained").payload == "retained"
  assert imported(7) == [7]
  assert imported("kept") == ["kept"]
  assert projected(7) == [7]
  assert projected("kept") == ["kept"]
  let data: Result[Int, Str] = Err("data")
  assert imported(data) == [data]
  assert projected(data) == [data]
}
"#;
            let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("imported-pipeline-declarations.xsh", crate::loader::entry_source_from_text("imported-pipeline-declarations.xsh", source.to_string()), vec![modules.path().to_path_buf()]);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let source_id = parsed.arena.source_text_source_id().unwrap();
            let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
            let program = FullBuilder::build_compact(&parsed.arena, &checked, source, Arc::new(sources.clone()), source_id).unwrap();
            FullVerifier::verify(&program).unwrap();
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "dormant").unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
            let field = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Field { name, .. }) if name == "identity")).unwrap();
            let schema::ExprView::Field { base, .. } = decoder.expression_view(field).unwrap() else { unreachable!() };
            let field_words = program.store.data[field].range().bounds(program.store.extra.len()).unwrap();
            let mut wrong_export = program.clone();
            wrong_export.store.extra[field_words.start + 1] = super::super::super::owned_field_symbol(&program, "pair");
            assert!(matches!(super::super::decoder_for_function(&wrong_export.store, owner).unwrap().expression_view(field).unwrap(),
                schema::ExprView::Field { name, .. } if name == "pair"));
            assert_eq!(FullVerifier::verify(&wrong_export).unwrap_err().message, "scheme callable relationship disagrees with its exact physical producers");
            let base_words = program.store.data[base.raw() as usize].range().bounds(program.store.extra.len()).unwrap();
            let mut wrong_receiver = program.clone();
            wrong_receiver.store.extra[base_words.start] = 0;
            assert!(FullVerifier::verify(&wrong_receiver).is_err());
            let fact = program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && fact.instruction as usize == field && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
            let mut missing_fact = program.clone();
            remove_scheme_body_fact(&mut missing_fact, fact);
            assert!(FullVerifier::verify(&missing_fact).is_err());
            let call = program.store.scheme_callable_calls.iter().find(|call| range.contains(&(call.instruction as usize))).unwrap().instruction;
            let mut missing_relationship = program.clone();
            missing_relationship.store.scheme_callable_calls.retain(|site| site.instruction != call);
            assert!(FullVerifier::verify(&missing_relationship).is_err());
            let mut missing_instance = program.clone();
            missing_instance.store.call_instantiations.retain(|instance| instance.instruction != call);
            assert!(FullVerifier::verify(&missing_instance).is_err());
            let alias_slot = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Let { slot, value, .. }) if value.raw() as usize == field => Some(slot),
                _ => None,
            }).unwrap();
            let assignment = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { .. }) | Ok(schema::StmtView::AssignInt { .. }))).unwrap();
            let mut forged_writer = program.clone();
            forged_writer.store.extra[program.store.data[assignment].range().start as usize] = alias_slot as u32;
            assert!(FullVerifier::verify(&forged_writer).is_err());
            let captures = program.store.functions[owner].captures.bounds(program.store.captures.len()).unwrap();
            let capture = captures.into_iter().find(|index| program.store.string(program.store.captures[*index].name).unwrap() == "operations").unwrap();
            let foreign = program.store.binding_identities.iter().position(|binding| program.store.string(binding.name).unwrap() == "foreign").unwrap();
            let mut foreign_namespace = program.clone();
            foreign_namespace.store.captures[capture].binding_identity = foreign as u32;
            foreign_namespace.store.captures[capture].name = program.store.binding_identities[foreign].name;
            assert!(FullVerifier::verify(&foreign_namespace).is_err());
            let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
            for force_frames in [false, true] {
                let result = prepared.eval_test("imported_declarations", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
                assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
                assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
                assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
                assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
            }
        });
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn imported_callable_namespace_borrow_preserves_shared_root_state() {
        super::super::super::tests::run_with_large_stack(|| {
            let work = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
            std::fs::create_dir_all(&work).unwrap();
            let modules = tempfile::tempdir_in(work).unwrap();
            let marker = modules.path().join("initialized");
            let state = modules.path().join("state");
            let module = r#"##! Root namespace state fixture.
let prefix = "module:"
## Render through an immutable environment.
export pure render(value: Str, suffix: Str = "!") -> Str { prefix + value + suffix }
## Preserve the caller's item type.
export pure identity(value) { value }
## Retain the callable value.
export let format = render
let state = {
  let marker = p"INIT_MARKER"
  marker.write(marker.read_text()? + "I")?
  let state_file = p"STATE_PATH"
  state_file.write("init;")?
  state_file
}
## Observe the original shared state.
export proc probe(label: Str) [fs, io, error] -> Result[Str, Error] {
  print f"probe:{label}"
  let previous = state.read_text()?
  state.write(previous + label + ";")?
  previous
}
"#.replace("INIT_MARKER", marker.to_str().unwrap()).replace("STATE_PATH", state.to_str().unwrap());
            let source = r#"use borrowed
pure typed(payload: Int) { let action = borrowed.format; {payload, rows: ["kept"] |> map(action)} }
pure generic(payload) { let action = borrowed.format; {payload, rows: ["kept"] |> map(action)} }
pure declared(payload) { {payload, rows: ["kept"] |> map(borrowed.render)} }
pure forwarded(value) { [value] |> map(borrowed.identity) }
pure projected(value) { let action = borrowed.identity; [value] |> map(action) }
test namespace_borrow {
  assert borrowed.probe("before")? == "init;"
  assert typed(7) == {payload: 7, rows: ["module:kept!"]}
  assert borrowed.probe("typed")? == "init;before;"
  assert generic(7) == typed(7)
  assert declared(7) == typed(7)
  assert forwarded(7) == [7]
  assert projected(7) == [7]
  assert borrowed.probe("integer")? == "init;before;typed;"
  assert generic("kept") == {payload: "kept", rows: ["module:kept!"]}
  assert declared("kept").payload == "kept"
  assert forwarded("kept") == ["kept"]
  assert projected("kept") == ["kept"]
  assert borrowed.probe("string")? == "init;before;typed;integer;"
}
"#;
            for force_frames in [false, true] {
                std::fs::write(&marker, "").unwrap();
                std::fs::write(modules.path().join("borrowed.xsh"), &module).unwrap();
                let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("borrowed-pipeline-namespace.xsh", crate::loader::entry_source_from_text("borrowed-pipeline-namespace.xsh", source.to_string()), vec![modules.path().to_path_buf()]);
                assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
                let source_id = parsed.arena.source_text_source_id().unwrap();
                let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
                assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
                let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
                let result = prepared.eval_test("namespace_borrow", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
                assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
                assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
                assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
                assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
                assert_eq!(result.output.stdout, b"probe:before\nprobe:typed\nprobe:integer\nprobe:string\n", "force_frames={force_frames}");
                assert_eq!(std::fs::read_to_string(&marker).unwrap(), "I", "force_frames={force_frames}");
                assert_eq!(std::fs::read_to_string(&state).unwrap(), "init;before;typed;integer;string;", "force_frames={force_frames}");
            }
        });
    }

    #[test]
    fn imported_callable_projections_reject_resource_and_value_capture() {
        let work = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
        std::fs::create_dir_all(&work).unwrap();
        let modules = tempfile::tempdir_in(work).unwrap();
        let module = "##! Scoped callable fixture.\nlet prefix = \"module:\"\n## Render one value.\nexport pure render(value: Str) -> Str { prefix + value }\n## Retain the callable value.\nexport let format = render\n";
        for (module, source) in [
            (module.to_owned(), "pure observed(payload) { {payload, leaked: helpers} }"),
            (format!("{module}export let number = 7\n"), "pure observed(payload) { {payload, leaked: helpers.number} }"),
            (format!("{module}export let resource: FsRoot? = null\n"), "pure observed(payload) { let action = helpers.format; {payload, rows: [\"kept\"] |> map(action)} }"),
            (module.replace("let prefix", "var prefix"), "pure observed(payload) { let action = helpers.format; {payload, rows: [\"kept\"] |> map(action)} }"),
            (module.replace("pure render", "proc render").replace("(value: Str) -> Str { prefix + value }", "(value: Str) [env] -> Str { let _ = env.get(\"HOME\"); prefix + value }"), "pure observed(payload) { let action = helpers.format; {payload, rows: [\"kept\"] |> map(action)} }"),
            (module.to_owned(), "let copied = helpers\npure observed(payload) { let action = copied.format; {payload, rows: [\"kept\"] |> map(action)} }"),
            (module.to_owned(), "pure observed(action: Any, payload) { [payload] |> map(action) }"),
            (module.to_owned(), "pure identity(value) { value }\nvar action = identity\nlet number: Int = action(7)\nlet word: Str = action(\"kept\")"),
        ] {
            std::fs::write(modules.path().join("helpers.xsh"), &module).unwrap();
            let source = format!("use helpers\n{source}\n");
            let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("rejected-imported-pipeline-alias.xsh", crate::loader::entry_source_from_text("rejected-imported-pipeline-alias.xsh", source.clone()), vec![modules.path().to_path_buf()]);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let source_id = parsed.arena.source_text_source_id().unwrap();
            let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            if checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) { continue; }
            assert!(FullBuilder::build_compact(&parsed.arena, &checked, &source, Arc::new(sources), source_id).is_err(), "{module}\n{source}");
        }
        let source = "use helpers\npure observed(payload) { let action = helpers.format; {payload, rows: [\"kept\"] |> map(action)} }\n".to_owned();
        {
            let module = module.replace("let prefix", "let root = fs.tempdir()?\nlet prefix");
            std::fs::write(modules.path().join("helpers.xsh"), &module).unwrap();
            let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("accepted-imported-pipeline-alias.xsh", crate::loader::entry_source_from_text("accepted-imported-pipeline-alias.xsh", source.clone()), vec![modules.path().to_path_buf()]);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let source_id = parsed.arena.source_text_source_id().unwrap();
            let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(FullBuilder::build_compact(&parsed.arena, &checked, &source, Arc::new(sources), source_id).is_ok(), "a projection whose callable reads no resource binding is accepted:\n{module}\n{source}");
        }
    }

    #[test]
    fn generic_display_operations_authenticate_owner_conversion_requirements() {
        for definition in [
            "pure show(value) { f\"item:{value}\" }",
            "proc show(value) [io] { print (value); value }",
        ] {
            let program = prepare(definition);
            for mode in [0, 2, 128] {
                let mut changed = program.clone();
                let parameter = changed.store.scheme_type_parameters.iter_mut().find(|parameter| parameter.conversions != 0).unwrap();
                assert_eq!(parameter.conversions, 1);
                parameter.conversions = mode;
                assert!(FullVerifier::verify(&changed).is_err(), "{definition}: {mode}");
            }
        }
    }

    #[test]
    fn generic_spawned_argv_operations_authenticate_exact_physical_conversion_modes() {
        for (argument, expected) in [("(value)", 2), ("$value", 4), ("@value", 8)] {
            let program = prepare(&format!("proc send(value) [io, process, error] {{ let handle = spawn run echo {argument} ?; handle }}"));
            FullVerifier::verify(&program).unwrap();
            for mode in [0, 1, 128] {
                let mut changed = program.clone();
                let parameter = changed.store.scheme_type_parameters.iter_mut().find(|parameter| parameter.conversions != 0).unwrap();
                assert_eq!(parameter.conversions, expected);
                parameter.conversions = mode;
                assert!(FullVerifier::verify(&changed).is_err(), "{argument}: {mode}");
            }
        }
    }

    #[test]
    fn generic_argv_operations_authenticate_exact_physical_conversion_modes() {
        for (argument, expected) in [("(value)", 2), ("$value", 4), ("@value", 8)] {
            let program = prepare(&format!("proc send(value) [io, process, error] {{ run echo {argument}; value }}"));
            for mode in [0, 1, 128] {
                let mut changed = program.clone();
                let parameter = changed.store.scheme_type_parameters.iter_mut().find(|parameter| parameter.conversions != 0).unwrap();
                assert_eq!(parameter.conversions, expected);
                parameter.conversions = mode;
                assert!(FullVerifier::verify(&changed).is_err(), "{argument}: {mode}");
            }
        }
    }

    #[test]
    fn generic_literal_argv_words_authenticate_process_word_requirements() {
        let program = prepare("proc echo_word(word) [process, error] -> Result[Int] {\n  let status = process.run(process.command_argv(\"echo\", [\"echo\", word], p\".\", {}))?\n  status.shell_code()\n}\n");
        FullVerifier::verify(&program).unwrap();
        for mode in [0, 1, 2, 4, 8, 32] {
            let mut changed = program.clone();
            let parameter = changed.store.scheme_type_parameters.iter_mut().find(|parameter| parameter.conversions != 0).unwrap();
            assert_eq!(parameter.conversions, 16);
            parameter.conversions = mode;
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert_eq!(error.message, "generic list item disagrees with its checked contract", "{mode}");
        }
    }

    #[test]
    fn generic_command_input_authenticates_bytes_or_path_requirement() {
        let program = prepare("pure plan(input) { process.command_argv(\"cat\", [\"cat\"], stdin: input) }");
        FullVerifier::verify(&program).unwrap();
        for mode in [0, 1, 16, 32] {
            let mut changed = program.clone();
            changed.store.in_place.take();
            let parameter = changed.store.scheme_type_parameters.iter_mut().find(|parameter| parameter.conversions != 0).unwrap();
            assert_eq!(parameter.conversions, 64);
            parameter.conversions = mode;
            assert!(FullVerifier::verify(&changed).is_err(), "{mode}");
        }
    }

    #[test]
    fn pipeline_bound_generic_argument_producers_cannot_escape_the_stage() {
        let mut program = prepare(r#"type File = {raw: Bytes}
pure width(raw) -> Int { raw.len() }
pure ordered(files: List[File], other: File) -> List[File] {
  let sorted = files |> sort-by { |file| width(file.raw) }
  let _ = width(other.raw)
  sorted
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "ordered").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let pipeline = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ListPipeline { .. }))).unwrap();
        let schema::ExprView::ListPipeline { mut stages, .. } = decoder.expression_view(pipeline).unwrap() else { unreachable!() };
        let stage = stages.next().unwrap().unwrap();
        let slot = FullDecoder::pipeline_stage_slots(&stage)[0].0;
        assert_ne!(slot, 1);
        let inside = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(bound)) if bound == slot)).unwrap();
        let outside = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        assert_eq!(decoder.checked_expression_type(inside).unwrap().unwrap(), decoder.checked_expression_type(outside).unwrap().unwrap());
        let payload = program.store.data[outside].range().bounds(program.store.extra.len()).unwrap();
        let mut escaped = program;
        escaped.store.extra[payload.start] = slot as u32;
        escaped.store.in_place.take();
        assert!(FullVerifier::verify(&escaped).is_err());
    }

    #[test]
    fn generic_optional_local_authenticates_its_assignment_relationship() {
        let mut program = prepare("pure selected(value, wrong: Int) -> Str { let _ = wrong; if let item = value { let stored: Str? = item; stored ?? \"none\" } else { \"absent\" } }");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let mut ranges = vec![scheme.applications];
        for index in scheme.guards.bounds(program.store.scheme_guards.len()).unwrap() {
            ranges.push(program.store.scheme_guards[index].applications);
        }
        let (parameters, arguments) = ranges.into_iter().find_map(|range| {
            range.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| {
                match program.store.scheme_applications[index] {
                    super::super::super::schemes::FullSchemeApplication::KnownArguments { parameters, arguments } => Some((parameters, arguments)),
                    _ => None,
                }
            })
        }).unwrap();
        let _ = arguments;
        let params = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[params.start + 1].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::Ground);
        let formal = program.store.scheme_callable_parameters[parameters.start as usize].ty;
        let payload = SchemeTypeId::from_raw(program.store.scheme_types[formal.index()].first).unwrap();
        let mut forged = program;
        let payload = &mut forged.store.scheme_types[payload.index()];
        assert_eq!(payload.tag, FullSchemeTypeTag::Ground);
        payload.first = wrong.first;
        forged.store.in_place.take();
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic local storage disagrees with its checked type");
    }

    #[test]
    fn generic_match_return_authenticates_its_assignment_relationship() {
        let mut program = prepare("pure mode(rest, other) -> Str? { let _ = other; match rest[0] { \"a\" => rest[0]; else => null } }");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let arguments = scheme.applications.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| match program.store.scheme_applications[index] {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { arguments, .. } => Some(arguments),
            _ => None,
        }).unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let other = program.store.scheme_params[parameters.start + 1].ty;
        let argument = program.store.scheme_application_arguments[arguments.start as usize].ty;
        let other = program.store.scheme_types[other.index()];
        let mut forged = program;
        let argument = &mut forged.store.scheme_types[argument.index()];
        assert_eq!(argument.tag, FullSchemeTypeTag::Parameter);
        assert_eq!(other.tag, FullSchemeTypeTag::Parameter);
        argument.first = other.first;
        forged.store.in_place.take();
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic match arm disagrees with its result");
    }

    #[test]
    fn generic_optional_return_authenticates_its_assignment_relationship() {
        let program = prepare("pure lookup(values, wrong: Int) -> Str? { let _ = wrong; if let Ok(text) = values.get(\"name\") { text } else { null } }");
        FullVerifier::verify(&program).unwrap();
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let known = scheme.applications.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| match program.store.scheme_applications[index] {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { parameters, arguments } => Some((parameters, arguments)),
            _ => None,
        }).unwrap();
        let reject = |changed: FullProgram, label: &str| {
            let mut changed = changed;
            changed.store.in_place.take();
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic pattern branch value disagrees with its result", "{label}");
        };
        let formal = program.store.scheme_callable_parameters[known.0.start as usize].ty;
        let argument = program.store.scheme_application_arguments[known.1.start as usize].ty;
        assert_eq!(program.store.scheme_types[argument.index()].tag, FullSchemeTypeTag::Parameter);
        assert_eq!(program.store.scheme_types[formal.index()].tag, FullSchemeTypeTag::Optional);
        let params = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let ground = program.store.scheme_types[program.store.scheme_params[params.start + 1].ty.index()];
        assert_eq!(ground.tag, FullSchemeTypeTag::Ground);
        let mut wrong_formal = program.clone();
        let payload = SchemeTypeId::from_raw(program.store.scheme_types[formal.index()].first).unwrap();
        assert_eq!(wrong_formal.store.scheme_types[payload.index()].tag, FullSchemeTypeTag::Ground);
        wrong_formal.store.scheme_types[payload.index()].first = ground.first;
        reject(wrong_formal, "optional formal");
        let mut wrong_argument = program.clone();
        wrong_argument.store.scheme_types[argument.index()].tag = FullSchemeTypeTag::Ground;
        wrong_argument.store.scheme_types[argument.index()].first = ground.first;
        reject(wrong_argument, "returned operand");
    }

    #[test]
    fn guarded_pattern_branch_authenticates_the_assignment_of_its_guard() {
        let program = prepare("pure pick(target, wrong: Str, flag: Bool) -> Path? { let _ = wrong; if let found = target { found } else if flag { null } else { null } }");
        FullVerifier::verify(&program).unwrap();
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let ground = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        assert_eq!(ground.tag, FullSchemeTypeTag::Ground);
        let known = (0..program.store.scheme_applications.len()).filter_map(|index| match program.store.scheme_applications[index] {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { parameters, arguments } => Some((parameters, arguments)),
            _ => None,
        }).filter(|(parameters, _)| program.store.scheme_types[program.store.scheme_callable_parameters[parameters.start as usize].ty.index()].tag == FullSchemeTypeTag::Optional).collect::<Vec<_>>();
        assert!(!known.is_empty(), "the guard owns an optional assignment requirement");
        let reject = |changed: FullProgram, label: &str| {
            let mut changed = changed;
            changed.store.in_place.take();
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic pattern branch value disagrees with its result", "{label}");
        };
        let mut wrong_formal = program.clone();
        for (parameters, _) in &known {
            let formal = program.store.scheme_callable_parameters[parameters.start as usize].ty;
            let payload = SchemeTypeId::from_raw(program.store.scheme_types[formal.index()].first).unwrap();
            assert_eq!(wrong_formal.store.scheme_types[payload.index()].tag, FullSchemeTypeTag::Ground);
            wrong_formal.store.scheme_types[payload.index()].first = ground.first;
        }
        reject(wrong_formal, "optional formal");
        let mut wrong_argument = program.clone();
        for (_, arguments) in &known {
            let argument = program.store.scheme_application_arguments[arguments.start as usize].ty;
            wrong_argument.store.scheme_types[argument.index()].tag = FullSchemeTypeTag::Ground;
            wrong_argument.store.scheme_types[argument.index()].first = ground.first;
        }
        reject(wrong_argument, "returned operand");
    }

    fn refusal(forged: &mut FullProgram) -> String {
        forged.store.in_place.take();
        FullVerifier::verify(forged).unwrap_err().message.to_string()
    }

    fn param_type_node(program: &FullProgram, scheme: FullSchemeId, position: usize) -> SchemeTypeId {
        let params = program.store.scheme(scheme).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        program.store.scheme_params[params.start + position].ty
    }

    #[test]
    fn nested_guard_outputs_bind_only_their_checked_branch_types() {
        let program = prepare("pure left(name, other) { if let found = name { if let o = other { f\"left {found} {o}\" } else { f\"left {found}\" } } else { \"none\" } }\nassert left(\"a\", 5) == \"left a 5\"");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "left").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("left has a scheme") };
        let guards = program.store.scheme(id).unwrap().guards.bounds(program.store.scheme_guards.len()).unwrap();
        let (outer, inner) = (guards.start, guards.start + 1);
        assert_eq!(program.store.scheme_guards[inner].parent, program.store.scheme_guards[outer].id);
        let output = program.store.scheme_guards[inner].output.unwrap();
        let outward = program.store.scheme_types[output.outward.index()];
        let view = program.store.scheme_types[program.store.scheme_guards[inner].view.index()];
        assert_eq!((outward.tag, view.tag), (FullSchemeTypeTag::Parameter, FullSchemeTypeTag::Parameter));
        let argument = |binder| program.store.call_type_arguments.iter().position(|argument| argument.binder == binder).unwrap();
        let mut result = program.clone();
        let (joined, selected) = (argument(outward.first), argument(view.first));
        result.store.call_type_arguments[joined].ty = program.store.call_type_arguments[selected].ty;
        result.store.call_type_arguments[selected].ty = program.store.call_type_arguments[joined].ty;
        assert_eq!(refusal(&mut result), "guard output disagrees with its actual selected branch types");
        let mut circular = program.clone();
        let changed = circular.store.scheme_guards[inner].output.as_mut().unwrap();
        (changed.present, changed.outward) = (output.outward, output.present);
        assert_eq!(refusal(&mut circular), "guarded output has no matching parent body type");
    }

    #[test]
    fn a_nested_guard_output_is_no_evidence_for_a_binder_of_its_branches() {
        let program = prepare("pure left(name, other) { if let found = name { if let o = other { f\"left {found} {o}\" } else { f\"left {found}\" } } else { \"none\" } }\nassert left(\"a\", 5) == \"left a 5\"");
        let output = program.store.scheme_guards.iter().filter(|guard| guard.parent != super::super::super::IR_NONE).find_map(|guard| guard.output).unwrap();
        let binder = program.store.scheme_types[output.outward.index()].first as usize;
        let determined = |output| {
            let mut evidence = super::super::SchemeBinderEvidence::default();
            super::super::guards::extend_nested_output_evidence(&program.store, output, &mut evidence, &mut SchemeInstantiationBudget::new(&program.store)).unwrap();
            evidence.types.contains(&binder)
        };
        assert!(determined(output));
        for circular in [super::super::super::guard_schemes::FullGuardOutput { present: output.outward, ..output }, super::super::super::guard_schemes::FullGuardOutput { absent: output.outward, ..output }] {
            assert!(!determined(circular));
        }
    }

    #[test]
    fn an_exiting_error_handler_keeps_its_result_relationship() {
        let program = prepare("pure choose(outcome, other) { let selected = outcome ?? { |_| return other }; let _ = selected; other }");
        let (owner, _) = generic_owner(&program);
        let mut relationship = program.clone();
        let handler = &mut relationship.store.wrapper_handlers[0];
        (handler.handler, handler.error) = (handler.error, handler.handler);
        assert_eq!(refusal(&mut relationship), "wrapper handler error or fallback disagrees with its relationship");
        let returned = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::StmtReturn).unwrap();
        let mut completes = program.clone();
        completes.store.tags[returned] = FullTag::StmtValue;
        assert_eq!(refusal(&mut completes), "generic block value disagrees with its contract");
    }

    #[test]
    fn an_optional_comprehension_item_needs_its_assignment_relationship() {
        for source in [
            "pure targets(users, wrong: Int) { let targets: List[Str?] = [name for name in users]; targets }",
            "pure targets(users, wrong: Int) { let targets: Map[Int, Str?] = {[1]: name for name in users}; targets }",
        ] {
            let program = prepare(source);
            let (_, scheme_id) = generic_owner(&program);
            let wrong = program.store.scheme_types[param_type_node(&program, scheme_id, 1).index()];
            assert_eq!(wrong.tag, FullSchemeTypeTag::Ground);
            let arguments = program.store.scheme_applications.iter().filter_map(|application| match application {
                super::super::super::schemes::FullSchemeApplication::KnownArguments { arguments, .. } => Some(arguments.start as usize),
                _ => None,
            }).collect::<Vec<_>>();
            assert!(!arguments.is_empty());
            let mut forged = program.clone();
            for argument in arguments {
                let node = program.store.scheme_application_arguments[argument].ty;
                forged.store.scheme_types[node.index()] = wrong;
            }
            assert_eq!(refusal(&mut forged), "generic comprehension value disagrees with its item domain");
        }
    }

    #[test]
    fn pattern_loop_captures_stay_in_the_body_of_a_matching_condition() {
        let program = prepare("proc latest(outcome, first) [] { var value = first; while let Ok(found) = outcome { value = found; break }; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let captured = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::PatternWhile { mut captures, .. }) => Some(captures.next().unwrap().unwrap()),
            _ => None,
        }).unwrap();
        let tail = program.store.function_instruction_range(owner).unwrap().filter(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(slot)) if slot != captured)).last().unwrap();
        let mut escaped = program.clone();
        let words = escaped.store.data[tail].range().bounds(escaped.store.extra.len()).unwrap();
        escaped.store.extra[words.start] = captured as u32;
        assert_eq!(refusal(&mut escaped), "generic body reads an uninitialized slot");

        let program = prepare("pure held(item, other) { while let some = item { return some }; other }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let arms = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::MatchExpr { arms, .. }) => Some(arms.map(|arm| arm.unwrap().2.raw() as usize).collect::<Vec<_>>()),
            _ => None,
        }).unwrap();
        assert_eq!(arms.len(), 3);
        let mut accepts_null = program.clone();
        accepts_null.store.data.swap(arms[0], arms[1]);
        accepts_null.store.tags.swap(arms[0], arms[1]);
        assert_eq!(refusal(&mut accepts_null), "pattern condition holds on an arm that does not capture its slots");
    }

    #[test]
    fn an_empty_record_branch_authenticates_the_joined_type() {
        let program = prepare("pure same(flag: Bool, value, marker) { let _ = marker; if flag { value } else { {} } }");
        let (_, scheme_id) = generic_owner(&program);
        let marker = param_type_node(&program, scheme_id, 2);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let params = scheme.params.bounds(program.store.scheme_params.len()).unwrap().start;
        let mut input = program.clone();
        input.store.scheme_params[params + 1].ty = marker;
        input.store.scheme_params[params + 2].ty = program.store.scheme_params[params + 1].ty;
        assert_eq!(refusal(&mut input), "generic body expression disagrees with its checked type");
    }

    /// The program with two types in each other's place in every contract and fact.
    fn exchange_types(program: &FullProgram, left: SchemeTypeId, right: SchemeTypeId) -> FullProgram {
        let (left, right) = (program.store.scheme_types[left.index()], program.store.scheme_types[right.index()]);
        let mut forged = program.clone();
        for row in &mut forged.store.scheme_types {
            if (row.tag, row.first) == (left.tag, left.first) { *row = right; }
            else if (row.tag, row.first) == (right.tag, right.first) { *row = left; }
        }
        forged
    }

    /// The program with the two operands selected by `read` in each other's place.
    fn exchange_operands(
        program: &FullProgram,
        owner: usize,
        read: impl Fn(&super::super::super::FullDecoder<'_>) -> Option<[u32; 2]>,
    ) -> FullProgram {
        let [left, right] = read(&decoder_for_function(&program.store, owner).unwrap()).unwrap();
        let words = |value| (0..program.store.extra.len()).filter(move |&word| program.store.extra[word] == value);
        words(left).flat_map(|left| words(right).map(move |right| (left, right))).find_map(|(first, second)| {
            let mut forged = program.clone();
            forged.store.extra.swap(first, second);
            let exchanged = read(&decoder_for_function(&forged.store, owner).unwrap()) == Some([right, left]);
            exchanged.then_some(forged)
        }).expect("each operand is stored in one word")
    }

    #[test]
    fn an_environment_assignment_needs_a_value_with_an_env_conversion() {
        let program = prepare("proc store(value, n: Int) [env] { let _ = value; e\"XSH_GAP\" = n }");
        let (_, scheme) = generic_owner(&program);
        let mut forged = exchange_types(&program, param_type_node(&program, scheme, 0), param_type_node(&program, scheme, 1));
        assert_eq!(refusal(&mut forged), "generic environment assignment value has no Env conversion");
    }

    #[test]
    fn a_declared_variant_payload_authenticates_its_field_type() {
        let program = prepare("enum Choice { Text(Str) }\npure make(value, text: Str) { let _ = value; Text(text) }");
        let (_, scheme) = generic_owner(&program);
        let mut payload = exchange_types(&program, param_type_node(&program, scheme, 0), param_type_node(&program, scheme, 1));
        assert_eq!(refusal(&mut payload), "generic tag payload disagrees with its declared field type");

        let program = prepare("enum Choice { Note(Str?) }\npure make(value, wrong: Int) { let _ = wrong; Note(value) }");
        let (_, scheme) = generic_owner(&program);
        let wrong = program.store.scheme_types[param_type_node(&program, scheme, 1).index()];
        let argument = program.store.scheme_applications.iter().find_map(|application| match application {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { arguments, .. } => Some(arguments.start as usize),
            _ => None,
        }).unwrap();
        let mut optional = program.clone();
        optional.store.scheme_types[program.store.scheme_application_arguments[argument].ty.index()] = wrong;
        assert_eq!(refusal(&mut optional), "generic tag payload disagrees with its declared field type");

        let program = prepare("enum Choice { Count(UInt, Int) }\npure make(value, n: Int) { let _ = value; Count(n, n) }");
        let (owner, _) = generic_owner(&program);
        let mut unchecked = exchange_operands(&program, owner, |decoder| {
            program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Tag { mut fields, .. }) => Some([fields.next()?.ok()?.raw(), fields.next()?.ok()?.raw()]),
                _ => None,
            })
        });
        assert_eq!(refusal(&mut unchecked), "generic tag payload disagrees with its declared field type");
    }

    #[test]
    fn a_returned_unit_result_parameter_keeps_its_declared_type() {
        let program = prepare("proc inspect(tag, closed) -> Result[Unit] { closed }");
        let (_, scheme) = generic_owner(&program);
        let params = program.store.scheme(scheme).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let mut forged = program.clone();
        forged.store.scheme_params[params.start].ty = param_type_node(&program, scheme, 1);
        forged.store.scheme_params[params.start + 1].ty = param_type_node(&program, scheme, 0);
        assert_eq!(refusal(&mut forged), "generic body expression disagrees with its checked type");
    }

    #[test]
    fn a_compacted_cancel_argument_belongs_to_the_slot_of_its_plan() {
        let program = prepare("proc stop(child, tag) { let _ = tag; child.cancel(kill_after: 0ms) }");
        let (&call, plan) = program.store.registered_calls.iter().next().unwrap();
        assert_eq!(*plan.argument_slots, [1]);
        for (slots, message) in [
            (&[0][..], "generic host method disagrees with its selected registry signature"),
            (&[0, 1], "generic host method arguments disagree with its plan"),
            (&[], "generic host method arguments disagree with its plan"),
            (&[2], "generic host method arguments disagree with its plan"),
        ] {
            let mut forged = program.clone();
            Arc::make_mut(forged.store.registered_calls.get_mut(&call).unwrap()).argument_slots = Arc::from(slots);
            assert_eq!(refusal(&mut forged), message, "{slots:?}");
        }
        let method = crate::modules::api_spec().method_overloads(crate::modules::MethodReceiver::ProcessHandle, "read_stdout").unwrap();
        let mut other = program.clone();
        Arc::make_mut(other.store.registered_calls.get_mut(&call).unwrap()).signature = &method[0].sig;
        assert_eq!(refusal(&mut other), "generic host method disagrees with its selected registry signature");
    }

    #[test]
    fn a_local_callable_argument_authenticates_its_parameter() {
        let program = prepare("pure pad(v: Int, text: Str) -> Str { f\"{v}{text}\" }\npure go(tag, v: Int, text: Str) { let show: pure(v: Int, text: Str) -> Str = pad; let _ = tag; show(v, text) }");
        let (owner, _) = generic_owner(&program);
        let mut forged = exchange_operands(&program, owner, |decoder| {
            program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::TypedCall { args, .. }) => {
                    let mut values = args.map(|argument| match argument {
                        Ok(super::super::super::decode::CallArgView::Single(value)) => Some(value.raw()),
                        _ => None,
                    });
                    Some([values.next()??, values.next()??])
                }
                _ => None,
            })
        });
        assert_eq!(refusal(&mut forged), "generic typed argument disagrees with its actual parameter");
    }

    #[test]
    fn generic_pattern_fallback_authenticates_its_assignment_relationship() {
        prepare("type Row = {current: Str?, label: Str?}\npure update(row: Row, marker) -> Row { let _ = marker; if let current = row.current { {...row, label: current} } else { {...row, label: null} } }");
        let mut program = prepare("pure choose(value, wrong, flag: Bool) -> Str? { let _ = wrong; if let true = flag { null } else { value } }");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let value = program.store.scheme_types[program.store.scheme_params[parameters.start].ty.index()];
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        let argument = scheme.applications.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| {
            let super::super::super::schemes::FullSchemeApplication::KnownArguments { arguments, .. } = program.store.scheme_applications[index] else { return None; };
            arguments.bounds(program.store.scheme_application_arguments.len()).unwrap().find_map(|index| {
                let argument = program.store.scheme_application_arguments[index].ty;
                (program.store.scheme_types[argument.index()] == value).then_some(argument)
            })
        }).unwrap();
        assert_eq!(value.tag, FullSchemeTypeTag::Parameter);
        assert_eq!(wrong.tag, FullSchemeTypeTag::Parameter);
        let argument = &mut program.store.scheme_types[argument.index()];
        argument.first = wrong.first;
        program.store.in_place.take();
        assert_eq!(FullVerifier::verify(&program).unwrap_err().message, "generic pattern fallback value disagrees with its result");
    }

    fn forge_join_to_wide_branch(source: &str, name: &str, join: FullTag) -> (FullProgram, usize, usize) {
        let program = prepare(source);
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (joined, wide) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| {
            if program.store.tags[instruction] != join { return None; }
            match decoder.expression_view(instruction).ok()? {
                schema::ExprView::IfExpr { else_value, .. } | schema::ExprView::PatternIf { else_value, .. } => Some((instruction, else_value.raw() as usize)),
                schema::ExprView::MatchExpr { arms, .. } => Some((instruction, arms.last()?.ok()?.2.raw() as usize)),
                _ => None,
            }
        }).unwrap();
        let fact_of = |program: &FullProgram, instruction: usize| program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && fact.instruction as usize == instruction && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let (joined_fact, wide_fact) = (fact_of(&program, joined), fact_of(&program, wide));
        let joined_type = program.store.scheme_body_facts[joined_fact].ty().unwrap();
        let wide_type = program.store.scheme_body_facts[wide_fact].ty().unwrap();
        assert_ne!(joined_type, wide_type, "the join is the narrower record");
        (program, joined_fact, wide_fact)
    }

    #[test]
    fn record_branch_joins_are_width_supertypes() {
        for (source, name, join, message) in [
            ("pure join_if(flag: Bool, term) -> Int { let _ = if flag { {} } else { {TERM: term} }; 1 }", "join_if", FullTag::ExprIf, "generic branch value disagrees with its checked contract"),
            ("pure join_pattern(source, term) -> Int { let _ = if let present = source { {} } else { {TERM: term} }; 1 }", "join_pattern", FullTag::ExprPatternIf, "generic pattern branch value disagrees with its result"),
            ("pure join_match(flag: Bool, term) -> Int { let _ = match flag { true => {}; false => {TERM: term} }; 1 }", "join_match", FullTag::ExprMatch, "generic match arm disagrees with its result"),
        ] {
            let (program, joined_fact, wide_fact) = forge_join_to_wide_branch(source, name, join);
            let mut forged = program.clone();
            let wide = program.store.scheme_types[program.store.scheme_body_facts[wide_fact].ty().unwrap().index()];
            let wide_fields = wide.children.bounds(program.store.scheme_fields.len()).unwrap();
            assert_eq!(wide_fields.len(), 1);
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let joined_instruction = program.store.scheme_body_facts[joined_fact].instruction as usize;
            let declaration = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::StmtLet
                && matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Let { value, .. }) if value.raw() as usize == joined_instruction)).unwrap();
            let declared = program.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == declaration && fact.kind() == FullSchemeBodyFactKind::LocalImmutable).unwrap();
            let widened = BTreeSet::from([program.store.scheme_body_facts[joined_fact].ty().unwrap(), declared.ty().unwrap()]);
            assert_eq!(widened.len(), 2);
            for ty in widened {
                let field = program.store.scheme_fields[wide_fields.start];
                let field_type = forged.store.scheme_types[field.ty.index()];
                forged.store.scheme_types.push(field_type);
                let copied = SchemeTypeId::from_raw((forged.store.scheme_types.len() - 1) as u32).unwrap();
                let start = forged.store.scheme_fields.len();
                forged.store.scheme_fields.push(super::super::super::schemes::FullSchemeField { name: field.name, ty: copied });
                forged.store.scheme_types[ty.index()].children = super::super::super::table_range(start, start + 1).unwrap();
            }
            forged.store.in_place.take();
            assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, message, "{source}");
        }
    }

    fn claimed_join_types(program: &FullProgram, owner: usize, joined_fact: usize) -> [SchemeTypeId; 2] {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let joined_instruction = program.store.scheme_body_facts[joined_fact].instruction as usize;
        let declaration = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::StmtLet
            && matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Let { value, .. }) if value.raw() as usize == joined_instruction)).unwrap();
        let declared = program.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == declaration && fact.kind() == FullSchemeBodyFactKind::LocalImmutable).unwrap();
        [program.store.scheme_body_facts[joined_fact].ty().unwrap(), declared.ty().unwrap()]
    }

    #[test]
    fn record_branch_joins_compare_the_types_of_the_claimed_fields() {
        for (source, name, join, message) in [
            ("pure join_if(flag: Bool, term) -> Int { let _ = if flag { {count: 0, label: \"x\", inner: {}} } else { {count: 0, label: \"x\", inner: {TERM: term}} }; 1 }", "join_if", FullTag::ExprIf, "generic branch value disagrees with its checked contract"),
            ("pure join_pattern(source, term) -> Int { let _ = if let present = source { {count: 0, label: \"x\", inner: {}} } else { {count: 0, label: \"x\", inner: {TERM: term}} }; 1 }", "join_pattern", FullTag::ExprPatternIf, "generic pattern branch value disagrees with its result"),
            ("pure join_match(flag: Bool, term) -> Int { let _ = match flag { true => {count: 0, label: \"x\", inner: {}}; false => {count: 0, label: \"x\", inner: {TERM: term}} }; 1 }", "join_match", FullTag::ExprMatch, "generic match arm disagrees with its result"),
        ] {
            let (program, joined_fact, _) = forge_join_to_wide_branch(source, name, join);
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let mut forged = program.clone();
            for claimed in claimed_join_types(&program, owner, joined_fact) {
                let fields = program.store.scheme_types[claimed.index()].children.bounds(program.store.scheme_fields.len()).unwrap();
                let field = |label: &str| fields.clone().map(|index| program.store.scheme_fields[index]).find(|field| program.store.string(field.name).unwrap() == label).unwrap();
                let (count, label) = (field("count"), field("label"));
                assert_ne!(program.store.scheme_types[count.ty.index()], program.store.scheme_types[label.ty.index()]);
                forged.store.scheme_types[count.ty.index()] = program.store.scheme_types[label.ty.index()];
            }
            forged.store.in_place.take();
            assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, message, "{source}");
        }
    }

    #[test]
    fn record_branch_joins_reject_a_claimed_record_with_an_open_row() {
        for (source, name, join, message) in [
            ("pure join_if(flag: Bool, term, source) -> Int { let _ = {...source, kept: true}; let _ = if flag { {} } else { {TERM: term} }; 1 }", "join_if", FullTag::ExprIf, "generic branch value disagrees with its checked contract"),
            ("pure join_pattern(source, term, open) -> Int { let _ = {...open, kept: true}; let _ = if let present = source { {} } else { {TERM: term} }; 1 }", "join_pattern", FullTag::ExprPatternIf, "generic pattern branch value disagrees with its result"),
            ("pure join_match(flag: Bool, term, source) -> Int { let _ = {...source, kept: true}; let _ = match flag { true => {}; false => {TERM: term} }; 1 }", "join_match", FullTag::ExprMatch, "generic match arm disagrees with its result"),
        ] {
            let (program, joined_fact, _) = forge_join_to_wide_branch(source, name, join);
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("the join is generic") };
            assert!(!program.store.scheme(scheme).unwrap().row_parameters.bounds(program.store.scheme_row_parameters.len()).unwrap().is_empty(), "the open argument owns a row");
            let mut forged = program.clone();
            for claimed in claimed_join_types(&program, owner, joined_fact) {
                assert_eq!(program.store.scheme_types[claimed.index()].tag, FullSchemeTypeTag::Record);
                assert_eq!(program.store.scheme_types[claimed.index()].first, IR_NONE);
                forged.store.scheme_types[claimed.index()].first = 0;
            }
            forged.store.in_place.take();
            assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, message, "{source}");
        }
    }

    #[test]
    fn propagated_pipeline_placeholder_binds_its_generic_argument_through_the_try() {
        let program = prepare("proc split_records(data: Bytes, separator) [error] -> Result[Int] { let _ = separator; Ok(1) }\npure source(name: Str) -> Bytes { b\"x\" }\nproc main() [error] { let left = source(\"a\") |> split_records(_, 10)?; let _ = left }\n");
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "main").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let try_body = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
            let Ok(schema::ExprView::MatchExpr { mut arms, .. }) = decoder.expression_view(instruction) else { return false };
            arms.next().and_then(Result::ok).is_some_and(|(_, _, body)| program.store.tags[body.raw() as usize] == FullTag::ExprTry)
        });
        assert!(try_body.is_some(), "the placeholder temporary scopes a propagated call");
    }

    #[test]
    fn a_pipeline_placeholder_is_not_bound_by_a_try_that_does_not_contain_its_use() {
        let program = prepare("proc split_records(data: Bytes, separator) [error] -> Result[Int] { let _ = separator; Ok(1) }\npure source(name: Str) -> Bytes { b\"x\" }\nproc chain(extra) [error] { let _ = extra; let left = source(\"a\") |> split_records(_, 10)?; let right = source(\"b\") |> split_records(_, 11)?; let _ = left; let _ = right }\n");
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "chain").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let tries = program.store.function_instruction_range(owner).unwrap().filter(|&instruction| program.store.tags[instruction] == FullTag::ExprTry).collect::<Vec<_>>();
        assert_eq!(tries.len(), 2, "each propagated pipeline stage is a try");
        let operand = |instruction: usize| match decoder.expression_view(instruction).unwrap() {
            schema::ExprView::Try { value, .. } => value.raw(),
            _ => unreachable!("the instruction is a try"),
        };
        let words = tries.iter().map(|&instruction| program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap()).collect::<Vec<_>>();
        assert_eq!(program.store.extra[words[0].start], operand(tries[0]));
        assert_eq!(program.store.extra[words[1].start], operand(tries[1]));
        let mut forged = program.clone();
        forged.store.extra.swap(words[0].start, words[1].start);
        forged.store.in_place.take();
        let error = FullVerifier::verify(&forged).expect_err("each try now holds the other stage's call");
        assert_eq!(error.message, "generic body reads an uninitialized slot");
    }

    #[test]
    fn generic_conversion_proofs_follow_natural_body_work_bounds() {
        for width in [64, 128, 256, 512] {
            let names = (0..width).map(|index| format!("value{index}")).collect::<Vec<_>>();
            let parameters = names.join(", ");
            let parts = names.iter().map(|name| format!("{{{name}}}")).collect::<String>();
            prepare(&format!("pure render({parameters}) {{ f\"{parts}\" }}"));
        }
    }

    #[test]
    fn generic_conversion_returns_authenticate_the_owner_return_contract() {
        let program = prepare("proc choose(value, wrong: Result[Str]) [io] { print f\"{value}\"; let _ = wrong; 7 }");
        let (_, scheme) = generic_owner(&program);
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_params[parameters.start + 1].ty;
        let mut changed = program.clone();
        changed.store.schemes[scheme.index()].return_type = wrong;
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn generic_run_returns_authenticate_output_kind_and_permissions() {
        let program = prepare("proc send(marker) { let _ = marker; return run.text /bin/echo fixed ? }");
        let (owner, scheme) = generic_owner(&program);
        let capture = program.store.function_instruction_range(owner).unwrap()
            .find(|&instruction| program.store.tags[instruction] == super::super::super::FullTag::ExprRunCapture).unwrap();
        let words = program.store.data[capture].range().bounds(program.store.extra.len()).unwrap();
        let mut changed = program.clone();
        let kind = changed.store.run_kinds.len() as u32;
        changed.store.run_kinds.push(crate::syntax::node::RunKind::CaptureBytes);
        changed.store.extra[words.start] = kind;
        assert!(FullVerifier::verify(&changed).is_err());
        let effects = program.store.schemes[scheme.index()].effects.direct.bounds(program.store.scheme_effects.len()).unwrap();
        assert_eq!(effects.len(), 2);
        for forbidden in [crate::syntax::node::Effect::Process, crate::syntax::node::Effect::Error] {
            assert!(effects.clone().any(|index| program.store.scheme_effects[index] == forbidden));
            let remaining = effects.clone().find(|&index| program.store.scheme_effects[index] != forbidden).unwrap();
            let mut changed = program.clone();
            changed.store.schemes[scheme.index()].effects.direct = super::super::super::IrRange { start: remaining as u32, len: 1 };
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains("effect"), "{forbidden:?}: {}", error.message);
        }
    }

    #[test]
    fn inferred_proc_completion_counts_plain_run_failure_once() {
        prepare("proc keep(value) [process, error] { run sh -c \"exit 1\"; value }");
    }

    #[test]
    fn inferred_proc_completion_counts_guarded_field_run_failure_once() {
        let program = build_with("proc keep(value) [process, error] { run sh -c \"exit 1\"; value?.name }", |checked| {
            let groups = checked.scheme_bodies.values().fold(0, |count, body| count + body.scheme().callable().requirements().wrappers.iter()
                .filter(|requirement| matches!(&requirement.kind, crate::sema::wrapper_operation::WrapperRequirementKind::ProcCompletion { .. }))
                .count());
            assert_eq!(groups, 1);
        });
        let (_, scheme) = generic_owner(&program);
        let wrappers = bounded(program.store.scheme(scheme).unwrap().wrappers, &program.store.scheme_wrappers, "wrappers").unwrap();
        assert_eq!(wrappers.iter().filter(|wrapper| matches!(wrapper, super::super::super::schemes::FullWrapper::ProcCompletion { .. })).count(), 1);
        FullVerifier::verify(&program).unwrap();
    }

    #[test]
    fn generic_index_capture_requires_its_conditional_operation_relation() {
        let program = prepare("pure safe(values, key, payload: Result[Int, Str]) -> Result[Int, Str] { let ignored = try { values[key] }; payload }");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "safe").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { unreachable!() };
        let scheme = program.store.scheme(scheme_id).unwrap();
        let wrappers = bounded(scheme.wrappers, &program.store.scheme_wrappers, "wrapper range is invalid").unwrap();
        let (result, detail) = wrappers.iter().find_map(|wrapper| match wrapper {
            super::super::super::schemes::FullWrapper::Capture { result, detail } => Some((*result, *detail)),
            _ => None,
        }).unwrap();
        let capture = program.store.wrapper_captures[detail as usize];
        let contributions = capture.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        assert_eq!(contributions.len(), 1);
        assert!(matches!(program.store.wrapper_contributions[contributions.start], super::super::super::schemes::FullWrapperContribution::KeyValidation(_)));

        let mut missing_relation = program.clone();
        missing_relation.store.wrapper_contributions[capture.contributions.start as usize] =
            super::super::super::schemes::FullWrapperContribution::Explicit(result);
        let error = FullVerifier::verify(&missing_relation).unwrap_err();
        assert_eq!(error.message, "capture contributions disagree with its actual body");
        assert!(!error.message.contains("unowned"), "the forged relation retained its owned contribution row");

        let concrete = prepare("pure safe(marker, values: Map[UInt, Int], key: Int, payload: Result[Int, Str]) -> Result[Int, Str] { let _ = marker; let ignored = try { values[key] }; payload }");
        let owner = concrete.store.functions.iter().position(|function| concrete.store.string(function.name).unwrap() == "safe").unwrap();
        let FullCallableContract::Scheme(scheme_id) = concrete.store.functions[owner].contract else { unreachable!() };
        let scheme = concrete.store.scheme(scheme_id).unwrap();
        let wrappers = bounded(scheme.wrappers, &concrete.store.scheme_wrappers, "wrapper range is invalid").unwrap();
        let (operation, detail) = wrappers.iter().find_map(|wrapper| match wrapper {
            super::super::super::schemes::FullWrapper::KeyValidation { operation, detail } => Some((*operation, *detail)),
            _ => None,
        }).expect("the concrete UInt-key operation retains its lexical capture boundary");
        assert_eq!(
            concrete.store.wrapper_key_validations[detail as usize].boundary,
            super::super::super::schemes::FullWrapperBoundary::Captured,
        );
        assert!(matches!(bounded(scheme.operations, &concrete.store.scheme_operations, "operation range is invalid").unwrap().get(operation as usize), Some(super::super::super::schemes::FullSealedOperation::Index { .. })));
        FullVerifier::verify(&concrete).unwrap();
    }

    fn remove_scheme_body_fact(program: &mut FullProgram, instruction: usize) {
        for scheme in &mut program.store.schemes {
            let start = scheme.body_facts.start as usize;
            let end = start + scheme.body_facts.len as usize;
            if start <= instruction && instruction < end {
                scheme.body_facts.len -= 1;
            } else if start > instruction {
                scheme.body_facts.start -= 1;
            }
        }
        program.store.scheme_body_facts.remove(instruction);
    }

    fn append_scheme_body_fact(program: &mut FullProgram, scheme_id: FullSchemeId, fact: super::super::super::schemes::FullSchemeBodyFact) {
        let range = program.store.schemes[scheme_id.index()].body_facts;
        let start = range.start as usize;
        let facts = &program.store.scheme_body_facts[start..start + range.len as usize];
        let key = (fact.instruction, fact.kind() as u8);
        let insertion = start + facts.partition_point(|existing| (existing.instruction, existing.kind() as u8) <= key);
        program.store.scheme_body_facts.insert(insertion, fact);
        for (index, scheme) in program.store.schemes.iter_mut().enumerate() {
            if index == scheme_id.index() {
                scheme.body_facts.len += 1;
            } else if scheme.body_facts.start as usize >= insertion {
                scheme.body_facts.start += 1;
            }
        }
    }

    #[test]
    fn record_constructors_preserve_union_list_field_producers() {
        prepare("type Word = Union[Str, Path]\n\ntype Task = {tool: Str, args: List[Word]}\n\n\nproc build(root: Path) [process, error] {\n  let task = Task(tool: \"make\", args: [\"-C\", root, \"all\"])\n\n  for word in task.args {\n    if word is Path {\n      print f\"in {word}\"\n      continue\n    }\n\n    print f\"word {word}\"\n  }\n}\n\n\nbuild(p\".\")\n");
    }

    #[test]
    fn union_record_literal_fields_require_actual_children_sources_and_owners() {
        let program = prepare("type Word = Union[Str, Path]\ntype Task = {tool: Str, args: List[Word], tag: Int}\nproc foreign(root: Path) [] { let _ = root }\nproc build(root: Path, raw: List[Any], bad: Int, words: List[Word]) [process, error] {\n  let _ = raw\n  let _ = bad\n  let task = Task(tool: \"make\", args: [\"-C\", root, @words], ...{tag: 1})\n  for word in task.args {\n    if word is Path { print f\"in {word}\"; continue }\n    print f\"word {word}\"\n  }\n}\nbuild(p\".\", [\"spare\"], 7, [\"all\"])\n");
        let _symbols = program.symbol_owner().enter();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "build").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (list, root, splice) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListBuild(entries)) => {
                let entries = entries.collect::<Result<Vec<_>, _>>().unwrap();
                let root = entries.iter().find_map(|(splice, value, _)| (!splice && matches!(decoder.expression_view(value.raw() as usize).unwrap(), schema::ExprView::Param(0))).then_some(value.raw() as usize)).unwrap();
                let splice = entries.iter().find_map(|(splice, value, _)| splice.then_some(value.raw() as usize)).unwrap();
                Some((instruction, root, splice))
            }
            _ => None,
        }).unwrap();
        let field = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Record(mut fields)) => decoder.checked_record_entries(&mut fields).unwrap().into_iter().find_map(|entry| match entry {
                super::super::super::CheckedRecordEntry::Field(name, value) if name == "args" => Some(value),
                _ => None,
            }),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(field).unwrap(), schema::ExprView::Param(_)));
        assert!(matches!(decoder.expression_view(splice).unwrap(), schema::ExprView::Param(3)));
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); assert!(changed.store.in_place.get().is_none()); changed };
        FullVerifier::verify(&cold()).unwrap();
        for (label, instruction, slot) in [("literal member", root, 1), ("nonlist splice", splice, 2), ("written Any list", field, 1)] {
            let mut changed = cold();
            let words = changed.store.data[instruction].range().bounds(changed.store.extra.len()).unwrap();
            assert_eq!(words.len(), 1);
            changed.store.extra[words.start] = slot;
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(!error.message.contains("unowned rows"), "{label}: {error:?}");
            assert!(error.message.starts_with("ground producer value disagrees with its checked contract")
                || error.message == "checked record field disagrees with its contract"
                || error.message.contains("list splice"), "{label}: {error:?}");
        }
        let foreign_decoder = decoder_for_function(&program.store, foreign).unwrap();
        let foreign_value = program.store.function_instruction_range(foreign).unwrap().find(|instruction| matches!(foreign_decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        let mut wrong_owner = cold();
        let schema::ExprView::ListBuild(entries) = decoder.expression_view(list).unwrap() else { unreachable!() };
        let block = entries.block_identity_for_test();
        let words = wrong_owner.store.blocks[block.index()].instructions.bounds(wrong_owner.store.extra.len()).unwrap();
        let references = words.filter(|word| wrong_owner.store.extra[*word] == root as u32).collect::<Vec<_>>();
        assert_eq!(references.len(), 1);
        wrong_owner.store.extra[references[0]] = foreign_value as u32;
        assert_eq!(FullVerifier::verify(&wrong_owner).unwrap_err().message, "full IR instruction belongs to another function");
    }

    #[test]
    fn path_method_results_authenticate_receivers_members_and_consumers() {
        let program = prepare(r#"
pure parent_transform(location, other: Int) { let _ = other; let _ = "unknown"; location.parent() }
pure normalize_transform(location) { location.normalize() }
pure path_text(location: Path) -> Str { location.display() }
pure contextual(location) { let first = parent_transform(location, 7); path_text(first) }
let relative: RelPath = p"a/b"
let parent_relative: RelPath = parent_transform(relative, 7)
let parent_absolute: Path = parent_transform(p"/a/b", 7)
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "parent_transform").unwrap();
        let other = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "normalize_transform").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { unreachable!() };
        let scheme = program.store.scheme(scheme_id).unwrap();
        let method_index = scheme.methods.start as usize;
        assert_eq!(scheme.methods.len, 1);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let method = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Method { .. }))).unwrap();
        let integer = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let reject = |mut changed: FullProgram, label: &str| {
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(!error.message.contains("unowned rows"), "{label}: {error:?}");
        };
        let receivers = range.clone().filter(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(0)))).collect::<Vec<_>>();
        assert_eq!(receivers.len(), 1);
        let receiver = receivers[0];
        assert!(matches!(decoder.expression_view(integer).unwrap(), schema::ExprView::Param(1)));
        let mut wrong_receiver = program.clone();
        let receiver_words = wrong_receiver.store.data[receiver].range().bounds(wrong_receiver.store.extra.len()).unwrap();
        assert_eq!(receiver_words.len(), 1);
        wrong_receiver.store.extra[receiver_words.start] = 1;
        reject(wrong_receiver, "actual method receiver");
        let words = program.store.data[method].range().bounds(program.store.extra.len()).unwrap();
        let normal_name = program.store.strings.iter().enumerate().find(|(index, _)| program.store.string(*index as u32 + 1).unwrap() == "normalize").unwrap().0 as u32 + 1;
        let mut wrong_name = program.clone();
        wrong_name.store.extra[words.start + 1] = normal_name;
        reject(wrong_name, "actual method name");
        let mut wrong_family = program.clone();
        wrong_family.store.scheme_methods[method_index].kind = crate::sema::schemes::MethodRequirementKind::Family(xsh_registry::signature::MethodFamilyId::PathNormalize);
        reject(wrong_family, "retained method family");
        let mut wrong_result = program.clone();
        let result_type = program.store.scheme_methods[method_index].result;
        let receiver_type = program.store.scheme_methods[method_index].receiver;
        assert_eq!(program.store.scheme_types[result_type.index()].tag, FullSchemeTypeTag::Parameter);
        wrong_result.store.scheme_types[result_type.index()].first = program.store.scheme_types[receiver_type.index()].first;
        reject(wrong_result, "independent result binder");
        let method_fact = program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Method(_))).unwrap();
        let mut wrong_owner = program.clone();
        wrong_owner.store.scheme_body_facts[method_fact].function = IrFunctionId::new(other).unwrap();
        reject(wrong_owner, "method source owner");
        let contextual = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "contextual").unwrap();
        let FullCallableContract::Scheme(contextual_scheme) = program.store.functions[contextual].contract else { unreachable!() };
        let contextual_scheme = program.store.scheme(contextual_scheme).unwrap();
        let known = contextual_scheme.applications.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| match program.store.scheme_applications[index] {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { parameters, arguments } => Some((parameters, arguments)),
            _ => None,
        }).unwrap();
        let context_input = program.store.scheme_params[contextual_scheme.params.start as usize].ty;
        let mut wrong_edge = program.clone();
        let argument = known.1.start as usize;
        let argument_type = program.store.scheme_application_arguments[argument].ty;
        assert_eq!(program.store.scheme_types[argument_type.index()].tag, FullSchemeTypeTag::Parameter);
        assert_ne!(program.store.scheme_types[argument_type.index()].first, program.store.scheme_types[context_input.index()].first);
        wrong_edge.store.scheme_types[argument_type.index()].first = program.store.scheme_types[context_input.index()].first;
        reject(wrong_edge, "required actual result edge");
        let mut wrong_formal = program.clone();
        let integer_type = program.store.scheme_params[scheme.params.start as usize + 1].ty;
        let formal_type = program.store.scheme_callable_parameters[known.0.start as usize].ty;
        assert_eq!(program.store.scheme_types[formal_type.index()].tag, FullSchemeTypeTag::Ground);
        wrong_formal.store.scheme_types[formal_type.index()].first = program.store.scheme_types[integer_type.index()].first;
        reject(wrong_formal, "required consumer formal");
    }

    #[test]
    fn selected_overload_results_authenticate_the_instantiated_member_signature() {
        let program = prepare("pure first_key(table) { table.keys().len() }\nlet counts: Map[Str, Int] = {x: 1}\nlet found = first_key(counts)\n");
        FullVerifier::verify(&program).unwrap();
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        assert_eq!(scheme.methods.len, 2);
        let keys = bounded(scheme.methods, &program.store.scheme_methods, "methods").unwrap().iter().copied().find(|method| {
            matches!(method.kind, crate::sema::schemes::MethodRequirementKind::Named(id) if crate::modules::api_spec().named_method_name(id) == Some("keys"))
        }).unwrap();
        assert_eq!(program.store.scheme_types[keys.result.index()].tag, FullSchemeTypeTag::Parameter);
        let call = program.store.call_instantiations.iter().find(|call| {
            call.arguments.method_bindings.len == 2
                && program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)
        }).unwrap();
        let arguments = call.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
        let result_binder = program.store.scheme_types[keys.result.index()].first;
        let result = arguments.clone().find(|&index| program.store.call_type_arguments[index].binder == result_binder).unwrap();
        let result_type = program.store.call_type_arguments[result].ty;
        assert_eq!(program.store.scheme_types[result_type.index()].tag, FullSchemeTypeTag::Ground);
        let other = program.store.call_type_arguments.iter().map(|argument| argument.ty).find(|ty| {
            program.store.scheme_types[ty.index()].tag == FullSchemeTypeTag::Ground && program.store.scheme_types[ty.index()].first != program.store.scheme_types[result_type.index()].first
        }).unwrap();
        let mut wrong_result = program.clone();
        wrong_result.store.in_place.take();
        assert!(wrong_result.store.in_place.get().is_none());
        wrong_result.store.scheme_types[result_type.index()].first = program.store.scheme_types[other.index()].first;
        let error = FullVerifier::verify(&wrong_result).unwrap_err();
        assert!(error.message.contains("canonical result"), "{error:?}");
    }

    #[test]
    fn optional_method_match_subjects_authenticate_their_scheme_fact() {
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let program = prepare("proc digits(raw) [error] -> Result[Int] {\n  let total = raw.len()\n  var out = []\n  var at = 0\n  while at < total {\n    let next = raw.byte_at(at) ?? 0\n    if next == 48 or (next >= 49 and next <= 55) { out += [next - 48] }\n    at += 1\n  }\n  Ok(bytes.from_ints(out)?.len())\n}\nlet counted = digits(b\"0a7\")\n");
        let (owner, scheme_id) = generic_owner(&program);
        FullVerifier::verify(&program).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let subject = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::MatchExpr { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let facts = program.store.scheme(scheme_id).unwrap().body_facts.bounds(program.store.scheme_body_facts.len()).unwrap();
        let subject_fact = facts.clone().find(|&index| {
            let fact = program.store.scheme_body_facts[index];
            fact.instruction as usize == subject && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))
        }).unwrap();
        let FullSchemeBodyFactValue::Expression(original) = program.store.scheme_body_facts[subject_fact].value else { unreachable!() };
        let wrong = facts.clone().find_map(|index| match program.store.scheme_body_facts[index].value {
            FullSchemeBodyFactValue::Expression(ty) if program.store.scheme_types[ty.index()].tag == FullSchemeTypeTag::Ground && ty != original => Some(ty),
            _ => None,
        }).unwrap();
        let mut retyped = program.clone();
        retyped.store.in_place.take();
        retyped.store.scheme_body_facts[subject_fact].value = FullSchemeBodyFactValue::Expression(wrong);
        assert!(FullVerifier::verify(&retyped).is_err());
    }

    #[test]
    fn early_exit_narrowed_reads_require_the_exit_to_dominate_them() {
        let program = prepare("type Row = {n: Int?}\npure after(row) {\n  let at = row.n\n  return -1 when at == null\n  let kept = at\n  kept + 1\n}\nlet present: Row = {n: 4}\nlet found = after(present)\n");
        let (owner, _) = generic_owner(&program);
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let mut moved = cold();
        let body = IrBlockId::from_raw(moved.store.functions[owner].body).unwrap();
        let words = moved.store.blocks[body.index()].instructions.bounds(moved.store.extra.len()).unwrap();
        let decoder = decoder_for_function(&moved.store, owner).unwrap();
        let statements = ((words.start + 1)..words.end).collect::<Vec<_>>();
        let word_statement = |word: usize| moved.store.extra[word] as usize;
        let exit = statements.iter().copied().find(|word| !matches!(decoder.statement_view(word_statement(*word)), Ok(schema::StmtView::Let { .. }))).unwrap();
        let read = statements.iter().copied().find(|&word| word > exit && matches!(decoder.statement_view(word_statement(word)),
            Ok(schema::StmtView::Let { value, .. }) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Param(_))))).unwrap();
        moved.store.extra.swap(exit, read);
        let error = FullVerifier::verify(&moved).expect_err("a narrowed read before its exit");
        assert_eq!(error.message, "guard-local body fact has no dominating non-null source proof");
    }

    #[test]
    fn pipeline_placeholder_reads_require_the_input_binding_to_precede_them() {
        let program = prepare("pure add(left, right) { left + right }\npure one(value, factor) { value |> add(_, factor) }\nlet found = one(1, 2)\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "one").unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let body = IrBlockId::from_raw(program.store.functions[owner].body).unwrap();
        let words = program.store.blocks[body.index()].instructions.bounds(program.store.extra.len()).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let statements = ((words.start + 1)..words.end).collect::<Vec<_>>();
        let reads = |word: usize| match decoder.statement_view(program.store.extra[word] as usize) {
            Ok(schema::StmtView::Let { slot, value, .. }) => Some((slot, match decoder.expression_view(value.raw() as usize) { Ok(schema::ExprView::Param(read)) => Some(read), _ => None })),
            _ => None,
        };
        let dependent = statements.windows(2).filter(|pair| matches!((reads(pair[0]), reads(pair[1])), (Some((slot, _)), Some((_, Some(read)))) if slot == read)).collect::<Vec<_>>();
        assert!(!dependent.is_empty());
        for pair in dependent {
            let mut moved = cold();
            moved.store.extra.swap(pair[0], pair[1]);
            assert_eq!(FullVerifier::verify(&moved).unwrap_err().message, "generic body reads an uninitialized slot");
        }
    }

    #[test]
    fn spawn_and_wait_in_a_generic_body_authenticate_their_operands() {
        let program = prepare("proc launch(marker) [process, io, error] {\n  let plan = process.command_argv(\"echo\", [\"echo\", \"x\"], p\".\", {})\n  let child = spawn plan?\n  let _ = wait child?\n  print $marker\n}\nproc main() [process, io, error] { launch(\"one\")? }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "launch").unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let find = |tag| range.clone().find(|instruction| program.store.tags[*instruction] == tag).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        for tag in [FullTag::ExprSpawnCommand, FullTag::ExprWait] {
            let site = find(tag);
            let operand = match decoder.expression_view(site).unwrap() {
                schema::ExprView::SpawnCommand { command, .. } => command.raw() as usize,
                schema::ExprView::Wait { target, .. } => target.raw() as usize,
                _ => unreachable!(),
            };
            let mut operand = operand;
            while let Ok(schema::ExprView::ValueBlock { body, .. }) = decoder.expression_view(operand) {
                operand = body.filter_map(|statement| match decoder.statement_view(statement.unwrap().raw() as usize) { Ok(schema::StmtView::Value { value }) => Some(value.raw() as usize), _ => None }).last().unwrap();
            }
            assert_eq!(program.store.tags[operand], FullTag::ExprParam);
            let mut forged = cold();
            let words = forged.store.data[operand].range().bounds(forged.store.extra.len()).unwrap();
            forged.store.extra[words.start] = 0;
            let error = FullVerifier::verify(&forged).expect_err("an operand that is not the actual handle or command");
            assert!(!error.message.contains("unowned rows"), "{error:?}");
        }
    }

    #[test]
    fn type_namespaced_path_parse_in_a_generic_body_authenticates_its_operand() {
        let program = prepare("pure to_path(value, marker) { let _ = marker; Path.parse_bytes(value) }\nlet found = to_path(b\"/etc\", 1)\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "to_path").unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::ModuleCall { op: super::super::super::RuntimeOp::PathParseBytes, .. }))).unwrap();
        let schema::ExprView::ModuleCall { mut args, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        let operand = args.next().unwrap().unwrap().unwrap().raw() as usize;
        assert_eq!(program.store.tags[operand], FullTag::ExprParam);
        let mut forged = cold();
        let words = forged.store.data[operand].range().bounds(forged.store.extra.len()).unwrap();
        assert_ne!(forged.store.extra[words.start], 1);
        forged.store.extra[words.start] = 1;
        let error = FullVerifier::verify(&forged).expect_err("the marker cannot stand for the Bytes operand");
        assert!(!error.message.contains("unowned rows"), "{error:?}");
    }

    #[test]
    fn deferred_conversion_authenticates_its_operation_and_operand() {
        let program = prepare("pure length(value: Bytes) -> Bool { value.is_empty() }\npure decode(value, marker, wrong: Str) -> Result[Str] { let text = value[0..1] as Str; let _ = length(value); let _ = marker; let _ = wrong; text }\nlet result = decode(b\"hello\", 1, \"wrong\")");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "decode").unwrap();
        let length = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "length").unwrap();
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); changed };
        FullVerifier::verify(&cold()).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let method = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "utf8", .. }))).unwrap();
        let schema::ExprView::Method { receiver, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let receiver = receiver.raw() as usize;
        assert_eq!(program.store.tags[receiver], FullTag::ExprParam);
        let mut wrong_operand = cold();
        let words = wrong_operand.store.data[receiver].range().bounds(wrong_operand.store.extra.len()).unwrap();
        assert_ne!(wrong_operand.store.extra[words.start], 2);
        wrong_operand.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&wrong_operand).is_err());
        let length_decoder = decoder_for_function(&program.store, length).unwrap();
        let length_method = program.store.function_instruction_range(length).unwrap().find(|instruction| matches!(length_decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "is_empty", .. }))).unwrap();
        let mut wrong_operation = cold();
        let method_words = wrong_operation.store.data[method].range().bounds(wrong_operation.store.extra.len()).unwrap();
        let length_words = program.store.data[length_method].range().bounds(program.store.extra.len()).unwrap();
        wrong_operation.store.extra[method_words.start + 1] = program.store.extra[length_words.start + 1];
        assert!(FullVerifier::verify(&wrong_operation).is_err());
    }

    #[test]
    fn generic_module_optional_argument_authenticates_its_assignment() {
        let program = prepare("proc change(opts, fallback: Int, file: Path, wrong: Str) -> Result[Unit] { let _ = wrong; let uid = opts.owner ?? fallback; fs.set_owner(file, uid: uid)? }");
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); changed };
        FullVerifier::verify(&cold()).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "change").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::ModuleCall { op: crate::modules::RuntimeOp::FsSetOwner, .. }))).unwrap();
        let schema::ExprView::ModuleCall { mut args, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        let _path = args.next().unwrap().unwrap().unwrap();
        let uid = args.next().unwrap().unwrap().unwrap().raw() as usize;
        assert!(matches!(decoder.expression_view(uid), Ok(schema::ExprView::Param(_))));
        let mut wrong_argument = cold();
        let words = wrong_argument.store.data[uid].range().bounds(wrong_argument.store.extra.len()).unwrap();
        wrong_argument.store.extra[words.start] = 3;
        assert!(FullVerifier::verify(&wrong_argument).is_err());
        let (_, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let parameters = scheme.applications.bounds(program.store.scheme_applications.len()).unwrap().find_map(|index| match program.store.scheme_applications[index] {
            super::super::super::schemes::FullSchemeApplication::KnownArguments { parameters, .. } => Some(parameters),
            _ => None,
        }).unwrap();
        let formal = program.store.scheme_callable_parameters[parameters.start as usize].ty;
        let payload = SchemeTypeId::from_raw(program.store.scheme_types[formal.index()].first).unwrap();
        let wrong = program.store.scheme_params[scheme.params.start as usize + 3].ty;
        let wrong = program.store.scheme_types[wrong.index()];
        let mut wrong_evidence = cold();
        wrong_evidence.store.scheme_types[payload.index()] = wrong;
        assert!(FullVerifier::verify(&wrong_evidence).is_err());
        let mut wrong_operation = cold();
        Arc::make_mut(wrong_operation.store.registered_calls.get_mut(&(call as u32)).unwrap()).signature = &crate::modules::api_spec().module_overloads("fs", "set_times").unwrap()[0];
        assert!(FullVerifier::verify(&wrong_operation).is_err());
    }

    #[test]
    fn generic_chained_host_call_authenticates_its_receiver() {
        let program = prepare("pure lines(text, marker) -> List[Str] { let _ = marker; text.lines().extend([\"sentinel\"]) }\nlet _ = lines(\"x\", 1)");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "lines").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "lines", .. }))).unwrap();
        let schema::ExprView::Method { receiver, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        let receiver = receiver.raw() as usize;
        let mut cold = program.clone();
        cold.store.in_place.take();
        FullVerifier::verify(&cold).unwrap();
        let words = cold.store.data[receiver].range().bounds(cold.store.extra.len()).unwrap();
        cold.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&cold).is_err());
    }

    #[test]
    fn generic_chained_slice_authenticates_its_item_producer() {
        let program = prepare("pure convert(content: Bytes) -> Bytes { content }\npure render(data, marker) -> List[Bytes] { let _ = marker; [convert(item[0..1]) for item in data.lines()] }\nlet _ = render(b\"abc\", 1)");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "render").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let slice = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Slice { .. }))).unwrap();
        let schema::ExprView::Slice { base, .. } = decoder.expression_view(slice).unwrap() else { unreachable!() };
        let base = base.raw() as usize;
        let mut cold = program.clone();
        cold.store.in_place.take();
        FullVerifier::verify(&cold).unwrap();
        let words = cold.store.data[base].range().bounds(cold.store.extra.len()).unwrap();
        cold.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&cold).is_err());
    }

    #[test]
    fn generic_indexed_iteration_authenticates_its_receiver() {
        let program = prepare("pure bytes_count(value: Bytes) -> Int { value.len() }\npure paths(values, marker) -> Result[List[Path]] { let _ = marker; let _ = bytes_count(values[0]); [item as Path for item in values] }\nlet _ = paths([b\"one\"], 1)");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "paths").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let index = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Index { .. }))).unwrap();
        let schema::ExprView::Index { base, .. } = decoder.expression_view(index).unwrap() else { unreachable!() };
        let base = base.raw() as usize;
        let mut cold = program.clone();
        cold.store.in_place.take();
        FullVerifier::verify(&cold).unwrap();
        let words = cold.store.data[base].range().bounds(cold.store.extra.len()).unwrap();
        cold.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&cold).is_err());
    }

    #[test]
    fn generic_pattern_value_requires_its_noncompleting_branch() {
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let program = prepare("proc validate(names) [process, error] { for name in names { let signal = if let Ok(signal) = process.signal(name) { signal } else { exit 125 }; let _: Int = signal.number } }\nvalidate([\"TERM\"])");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "validate").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let conditional = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::PatternIf { .. }))).unwrap();
        let schema::ExprView::PatternIf { mut branches, else_value, .. } = decoder.expression_view(conditional).unwrap() else { unreachable!() };
        let (condition, present, _) = branches.next().unwrap().unwrap();
        let abort = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Abort { .. }))).unwrap();
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); changed };
        FullVerifier::verify(&cold()).unwrap();
        let mut completing = cold();
        completing.store.tags[abort] = FullTag::ExprUnit;
        assert!(FullVerifier::verify(&completing).is_err());
        let condition_fact = program.store.scheme_body_facts.iter().find(|fact| fact.instruction == condition.raw() && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))).unwrap().value;
        let mut wrong_result = cold();
        let fact = wrong_result.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction == else_value.raw() && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))).unwrap();
        fact.value = condition_fact;
        assert!(FullVerifier::verify(&wrong_result).is_err());
        let mut value = present.raw() as usize;
        while let Ok(schema::ExprView::ValueBlock { body, .. }) = decoder.expression_view(value) {
            let tail = body.map(|statement| statement.unwrap().raw() as usize).last().unwrap();
            let schema::StmtView::Value { value: next } = decoder.statement_view(tail).unwrap() else { unreachable!() };
            value = next.raw() as usize;
        }
        assert!(matches!(decoder.expression_view(value), Ok(schema::ExprView::Param(_))));
        let mut wrong_owner = cold();
        let words = wrong_owner.store.data[value].range().bounds(wrong_owner.store.extra.len()).unwrap();
        wrong_owner.store.extra[words.start] = 0;
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn generic_record_get_authenticates_projection_and_registry() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let program = prepare("type Info = {arch: Str, count: Int}\npure choose(row: Info, marker, wrong: Str) -> Result[Str] { let _ = marker; let _ = wrong; let _ = row.get(\"count\"); row.get(\"arch\")? }\nlet result = choose({arch: \"arm\", count: 4}, 1, \"wrong\")");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "choose").unwrap();
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); changed };
        FullVerifier::verify(&cold()).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut sites = BTreeMap::new();
        for instruction in program.store.function_instruction_range(owner).unwrap() {
            let Ok(schema::ExprView::Method { receiver, name: "get", mut args, .. }) = decoder.expression_view(instruction) else { continue };
            let argument = args.next().unwrap().unwrap().raw() as usize;
            let schema::ExprView::Param(slot) = decoder.expression_view(argument).unwrap() else { panic!("record key must retain its immutable producer") };
            let (_, Some(source)) = decoder.local_immutable_let_initializer(slot).unwrap() else { panic!("record key must have an initializer") };
            let key = decoder.checked_literal_string(source).unwrap().unwrap();
            sites.insert(key.to_string(), (instruction, receiver.raw() as usize, argument, slot));
        }
        let &(arch, receiver, key, _) = sites.get("arch").unwrap();
        let &(count, _, _, count_slot) = sites.get("count").unwrap();
        let mut wrong_key = cold();
        let words = wrong_key.store.data[key].range().bounds(wrong_key.store.extra.len()).unwrap();
        wrong_key.store.extra[words.start] = count_slot as u32;
        assert!(FullVerifier::verify(&wrong_key).is_err());
        let mut wrong_receiver = cold();
        let words = wrong_receiver.store.data[receiver].range().bounds(wrong_receiver.store.extra.len()).unwrap();
        wrong_receiver.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&wrong_receiver).is_err());
        let mut wrong_result = cold();
        let count_fact = program.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == count && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))).unwrap().value;
        let arch_fact = wrong_result.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == arch && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))).unwrap();
        arch_fact.value = count_fact;
        assert!(FullVerifier::verify(&wrong_result).is_err());
        let mut wrong_operation = cold();
        let plan = wrong_operation.store.registered_calls.get_mut(&(arch as u32)).unwrap();
        Arc::make_mut(plan).signature = &crate::modules::api_spec().method_overloads(crate::modules::MethodReceiver::Record, "keys").unwrap()[0].sig;
        assert!(FullVerifier::verify(&wrong_operation).is_err());
    }

    #[test]
    fn stream_collect_in_a_generic_body_authenticates_its_stream_receiver() {
        let program = prepare("proc counted(root, marker) [fs, error] {\n  let listing = fs.children(root)?\n  let entries = listing.collect()\n  let _ = marker\n  entries.len()\n}\nproc main() [fs, io, error] {\n  let total = counted(p\".\", 1)?\n  let _ = total\n}\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "counted").unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let method = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "collect", .. }))).unwrap();
        let schema::ExprView::Method { receiver, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let receiver = receiver.raw() as usize;
        assert_eq!(program.store.tags[receiver], FullTag::ExprParam);
        let mut forged = cold();
        let words = forged.store.data[receiver].range().bounds(forged.store.extra.len()).unwrap();
        assert_ne!(forged.store.extra[words.start], 1);
        forged.store.extra[words.start] = 1;
        let error = FullVerifier::verify(&forged).expect_err("the marker cannot stand for the stream receiver");
        assert!(!error.message.contains("unowned rows"), "{error:?}");
    }

    #[test]
    fn diverging_handler_branch_requires_its_return_statement() {
        let program = prepare("proc strict_names(root, marker) [fs, error] {\n  let names = fs.xattr_list(root) ?? { |failure|\n    if failure.errno == 2 { [] } else { return Err(failure) }\n  }\n  let _ = marker\n  names.len()\n}\nproc main() [fs, io, error] { let counted = strict_names(p\"/dev/null/x\", 1)\n  let _ = counted }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "strict_names").unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        let returns = program.store.function_instruction_range(owner).unwrap().filter(|instruction| program.store.tags[*instruction] == FullTag::StmtReturn).collect::<Vec<_>>();
        assert!(!returns.is_empty());
        for site in returns {
            let mut forged = cold();
            forged.store.tags[site] = FullTag::StmtValue;
            let error = FullVerifier::verify(&forged).expect_err("a return retagged as the block value");
            assert!(!error.message.contains("unowned rows"), "{error:?}");
        }
    }

    #[test]
    fn regex_literal_call_arguments_authenticate_their_literal_type() {
        let mut program = prepare("pure keep(value, marker) { marker }\nlet flag = true\nlet kept = keep(rx\"x\", flag)\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let regex = program.store.tags.iter().position(|tag| *tag == FullTag::ExprPreparedRegex).unwrap();
        let boolean = program.store.tags.iter().position(|tag| *tag == FullTag::ExprBool).unwrap();
        let mut wrong_literal = program.clone();
        wrong_literal.store.tags[regex] = FullTag::ExprBool;
        wrong_literal.store.data[regex] = wrong_literal.store.data[boolean];
        wrong_literal.store.in_place.take();
        assert!(wrong_literal.store.in_place.get().is_none());
        assert_eq!(
            FullVerifier::verify(&wrong_literal).expect_err("a Bool cannot stand for the Regex argument").message,
            "generic call argument does not match its checked parameter slot",
        );
    }

    #[test]
    fn named_method_requirements_authenticate_their_registry_members() {
        use crate::sema::schemes::MethodRequirementKind;
        use xsh_registry::signature::NamedMethodId;
        let program = prepare("pure byte_or_none(source, at) { source.byte_at(at) ?? -1 }\nlet text = byte_or_none(\"abc\", 1)\nlet data = byte_or_none(b\"abc\", 1)\n");
        let api = crate::modules::api_spec();
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        assert_eq!(scheme.methods.len, 1);
        let method_index = scheme.methods.start as usize;
        let byte_at = api.named_method_id("byte_at").unwrap();
        assert_eq!(program.store.scheme_methods[method_index].kind, MethodRequirementKind::Named(byte_at));
        let reject = |mut changed: FullProgram, label: &str| -> String {
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(!error.message.contains("unowned rows"), "{label}: {error:?}");
            error.message.clone()
        };
        let mut out_of_table = program.clone();
        out_of_table.store.scheme_methods[method_index].kind = MethodRequirementKind::Named(NamedMethodId::from_raw(u16::MAX));
        assert_eq!(reject(out_of_table, "member outside the registry table"), "scheme method names no registered method");
        let replace = api.named_method_id("replace").unwrap();
        assert_ne!(replace, byte_at);
        let mut other_name = program.clone();
        other_name.store.scheme_methods[method_index].kind = MethodRequirementKind::Named(replace);
        reject(other_name, "another overloaded method name");
        let mut other_family = program.clone();
        other_family.store.scheme_methods[method_index].kind = MethodRequirementKind::Family(xsh_registry::signature::MethodFamilyId::Length);
        reject(other_family, "a family in place of the overloaded name");
        let calls = program.store.call_instantiations.iter().filter(|call| {
            call.arguments.method_bindings.len == 1
                && program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)
        }).collect::<Vec<_>>();
        assert_eq!(calls.len(), 2);
        let selected = calls.iter().map(|call| match program.store.call_method_bindings[call.arguments.method_bindings.start as usize] {
            super::super::super::schemes::FullMethodBinding::Selected(member) => member,
            other => panic!("a ground call selects its member: {other:?}"),
        }).collect::<Vec<_>>();
        assert_ne!(selected[0], selected[1]);
        let member_of = |receiver| api.method_requirement_members(MethodRequirementKind::Named(byte_at)).find(|(_, domain, _, _)| *domain == receiver).unwrap().0;
        assert!(selected.contains(&member_of(crate::modules::MethodReceiver::Str)) && selected.contains(&member_of(crate::modules::MethodReceiver::Bytes)));
        let mut swapped = program.clone();
        let binding = calls[0].arguments.method_bindings.start as usize;
        swapped.store.call_method_bindings[binding] = super::super::super::schemes::FullMethodBinding::Selected(selected[1]);
        assert!(reject(swapped, "the other receiver's member").contains("canonical input signature"));
        let foreign = xsh_registry::signature::api_spec().named_method_member_ids(replace)[0];
        let mut foreign_member = program.clone();
        foreign_member.store.call_method_bindings[binding] = super::super::super::schemes::FullMethodBinding::Selected(foreign);
        assert!(reject(foreign_member, "a member of another method name").contains("canonical input signature"));
    }

    #[test]
    fn function_requirements_authenticate_their_registry_members() {
        use crate::sema::schemes::MethodRequirementKind;
        use xsh_registry::signature::OverloadedFunctionId;
        let program = prepare("proc located(command) [process] { match process.which(command) { Ok(_) => true\n Err(_) => false } }\nlet text = located(\"sh\")\nlet found = located(p\"/bin/sh\")\n");
        FullVerifier::verify(&program).unwrap();
        let api = crate::modules::api_spec();
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        assert_eq!(scheme.methods.len, 1);
        let method_index = scheme.methods.start as usize;
        let which = api.overloaded_function_id("process", "which").unwrap();
        assert_eq!(program.store.scheme_methods[method_index].kind, MethodRequirementKind::Function(which));
        let reject = |mut changed: FullProgram, label: &str| -> String {
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(!error.message.contains("unowned rows"), "{label}: {error:?}");
            error.message.clone()
        };
        let mut out_of_table = program.clone();
        out_of_table.store.scheme_methods[method_index].kind = MethodRequirementKind::Function(OverloadedFunctionId::from_raw(u16::MAX));
        assert_eq!(reject(out_of_table, "function outside the registry table"), "scheme method names no overloaded registry function");
        let exec_env = api.overloaded_function_id("unix", "exec_env").unwrap();
        assert_ne!(exec_env, which);
        let mut other_function = program.clone();
        other_function.store.scheme_methods[method_index].kind = MethodRequirementKind::Function(exec_env);
        reject(other_function, "another overloaded function");
        let mut method_kind = program.clone();
        method_kind.store.scheme_methods[method_index].kind = MethodRequirementKind::Named(api.named_method_id("byte_at").unwrap());
        reject(method_kind, "a method name in place of the overloaded function");
        let mut family_kind = program.clone();
        family_kind.store.scheme_methods[method_index].kind = MethodRequirementKind::Family(xsh_registry::signature::MethodFamilyId::Length);
        reject(family_kind, "a family in place of the overloaded function");
        let calls = program.store.call_instantiations.iter().filter(|call| {
            call.arguments.method_bindings.len == 1
                && program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)
        }).collect::<Vec<_>>();
        assert_eq!(calls.len(), 2);
        let selected = calls.iter().map(|call| match program.store.call_method_bindings[call.arguments.method_bindings.start as usize] {
            super::super::super::schemes::FullMethodBinding::SelectedFunction(member) => member,
            other => panic!("a ground call selects its function member: {other:?}"),
        }).collect::<Vec<_>>();
        assert_ne!(selected[0], selected[1]);
        let members = api.function_requirement_members(which).map(|(member, _)| member).collect::<Vec<_>>();
        assert!(members.iter().all(|member| selected.contains(member)));
        let binding = calls[0].arguments.method_bindings.start as usize;
        let mut swapped = program.clone();
        swapped.store.call_method_bindings[binding] = super::super::super::schemes::FullMethodBinding::SelectedFunction(selected[1]);
        assert!(reject(swapped, "the other member").contains("canonical input signature"));
        let foreign = xsh_registry::signature::api_spec().overloaded_function_member_ids(exec_env)[0];
        let mut foreign_member = program.clone();
        foreign_member.store.call_method_bindings[binding] = super::super::super::schemes::FullMethodBinding::SelectedFunction(foreign);
        assert!(reject(foreign_member, "a member of another function").contains("canonical input signature"));
        let mut method_member = program.clone();
        let byte_at = xsh_registry::signature::api_spec().named_method_member_ids(api.named_method_id("byte_at").unwrap())[0];
        method_member.store.call_method_bindings[binding] = super::super::super::schemes::FullMethodBinding::Selected(byte_at);
        assert!(reject(method_member, "a method member for a function requirement").contains("another operation kind"));
    }

    #[test]
    fn authored_path_method_returns_authenticate_their_header_and_actual_tail() {
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let program = prepare("pure written(location, other) -> Path { let _ = other.parent(); location.parent() }\npure foreign(location: Path) -> Path { location }\nlet relative: RelPath = p\"a/b\"\nlet _ = written(p\"/a/b\", relative)\n");
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        assert!(scheme.explicit_return);
        assert_eq!(scheme.methods.len, 2);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let value = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Return { value }) => Some(value.raw()),
            _ => None,
        }).unwrap();
        let (fact, tail) = scheme.body_facts.bounds(program.store.scheme_body_facts.len()).unwrap().find_map(|index| match program.store.scheme_body_facts[index] {
            super::super::super::schemes::FullSchemeBodyFact { instruction, value: FullSchemeBodyFactValue::Expression(ty), .. } if instruction == value => Some((index, ty)),
            _ => None,
        }).unwrap();
        assert_eq!(program.store.scheme_types[tail.index()].tag, FullSchemeTypeTag::Parameter);
        let other_result = bounded(scheme.methods, &program.store.scheme_methods, "methods").unwrap().iter().map(|method| method.result).find(|result| program.store.scheme_types[result.index()].first != program.store.scheme_types[tail.index()].first).unwrap();
        let reject = |mut changed: FullProgram, label: &str| {
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(!error.message.contains("unowned rows"), "{label}: {error:?}");
        };
        let mut unwritten = program.clone();
        unwritten.store.schemes[scheme_id.index()].explicit_return = false;
        reject(unwritten, "actual authored return flag");
        let mut wrong_tail = program.clone();
        wrong_tail.store.scheme_types[tail.index()].first = program.store.scheme_types[other_result.index()].first;
        reject(wrong_tail, "actual returned result binder");
        let mut wrong_owner = program.clone();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        assert_ne!(owner, foreign);
        wrong_owner.store.scheme_body_facts[fact].function = IrFunctionId::new(foreign).unwrap();
        reject(wrong_owner, "actual return source owner");
    }

    #[test]
    fn unused_path_method_results_still_require_canonical_call_evidence() {
        let program = prepare("pure unused_parent(location) { let _ = location.parent(); true }\nlet relative: RelPath = p\"a/b\"\nassert unused_parent(relative)\nassert unused_parent(p\"/a/b\")\n");
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let method = program.store.scheme_methods[scheme.methods.start as usize];
        let result = program.store.scheme_types[method.result.index()];
        assert_eq!(result.tag, FullSchemeTypeTag::Parameter);
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme_id.index()].as_ref().unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        let path_type = program.store.call_type_arguments.iter().find_map(|argument| {
            (program.store.scheme_types[argument.ty.index()].tag == FullSchemeTypeTag::Ground
                && decode_scheme_type(&program.store, scope, argument.ty, &mut budget, 0).unwrap().closed_ground_type() == Some(Type::Path)).then_some(argument.ty)
        }).unwrap();
        let call = program.store.call_instantiations.iter().find(|call| {
            program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)
                && bounded(call.arguments.type_arguments, &program.store.call_type_arguments, "arguments").unwrap().iter().any(|argument| argument.binder == result.first
                    && decode_scheme_type(&program.store, scope, argument.ty, &mut SchemeInstantiationBudget::new(&program.store), 0).unwrap().closed_ground_type() == Some(Type::rel_path()))
        }).unwrap();
        let arguments = call.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
        let output = arguments.clone().find(|&index| program.store.call_type_arguments[index].binder == result.first).unwrap();
        let mut wrong_result = program.clone();
        wrong_result.store.in_place.take();
        assert!(wrong_result.store.in_place.get().is_none());
        let result_type = program.store.call_type_arguments[output].ty;
        let receiver_binder = program.store.scheme_types[method.receiver.index()].first;
        let receiver_type = arguments.clone().find_map(|index| (program.store.call_type_arguments[index].binder == receiver_binder).then_some(program.store.call_type_arguments[index].ty)).unwrap();
        assert_ne!(result_type, receiver_type);
        assert_eq!(program.store.scheme_types[result_type.index()].tag, FullSchemeTypeTag::Ground);
        wrong_result.store.scheme_types[result_type.index()].first = program.store.scheme_types[path_type.index()].first;
        let error = FullVerifier::verify(&wrong_result).unwrap_err();
        assert!(error.message.contains("canonical result"), "{error:?}");
        let member = crate::modules::api_spec().method_requirement_members(crate::sema::schemes::MethodRequirementKind::Family(xsh_registry::signature::MethodFamilyId::PathParent)).find(|(_, domain, _, _)| *domain == crate::modules::MethodReceiver::Path).unwrap().0;
        let mut wrong_member = program.clone();
        wrong_member.store.in_place.take();
        assert!(wrong_member.store.in_place.get().is_none());
        assert_eq!(call.arguments.method_bindings.len, 1);
        wrong_member.store.call_method_bindings[call.arguments.method_bindings.start as usize] = super::super::super::schemes::FullMethodBinding::Selected(member);
        assert!(FullVerifier::verify(&wrong_member).unwrap_err().message.contains("canonical input signature"));
    }

    #[test]
    fn generic_fixed_fields_require_the_actual_closed_receiver_and_member() {
        let program = prepare("pure projected(marker, status: Status, number: Int) { let _ = marker; let _ = number; let _ = status.kind; status.ok }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (field, base) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Field { base, name, .. }) if name == "ok" => Some((instruction, base.raw() as usize)),
            _ => None,
        }).unwrap();
        let number = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(2)))).unwrap();
        assert_ne!(base, number);
        for name in ["kind", "projected"] {
            let name = program.symbol_owner().intern(name).symbol().raw();
            let mut changed = program.clone();
            changed.store.in_place.take();
            let words = changed.store.data[field].range().bounds(changed.store.extra.len()).unwrap();
            changed.store.extra[words.start + 1] = name;
            assert!(FullVerifier::verify(&changed).is_err());
        }
        let mut changed = program.clone();
        changed.store.in_place.take();
        let words = changed.store.data[field].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = number as u32;
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn generic_proc_bare_returns_authenticate_the_actual_unit_completion() {
        let program = prepare("proc early(marker, done: Bool) { return when done; let _ = marker }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut range = program.store.function_instruction_range(owner).unwrap();
        let done = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let returned = range.find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Return { .. }))).unwrap();
        let schema::StmtView::Return { value } = decoder.statement_view(returned).unwrap() else { unreachable!() };
        let schema::ExprView::Ok(unit) = decoder.expression_view(value.raw() as usize).unwrap() else { panic!("bare procedure return wraps its Unit success") };
        assert!(matches!(decoder.expression_view(unit.raw() as usize).unwrap(), schema::ExprView::Unit));
        let mut changed = program.clone();
        changed.store.in_place.take();
        let words = changed.store.data[value.raw() as usize].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        changed.store.extra[words.start] = done as u32;
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn pending_completion_error_equations_execute_after_frontend_disposal() {
        let mut program = prepare(r#"
pure reject(value: Str) -> Result[Str, Str] { Err(value) }
proc page(items, key: Int) { reject(items[key])? }
proc forward(items, key: Int) { page(items, key)? }
proc apply(items, key: Int, action) { action(items[key])? }
proc check_completions() -> Result[Bool] {
  let values: Map[UInt, Str] = {[0]: "declined"}
  let raw: Result[Str, Str] = apply(["raw"], 0, reject)
  let normalized: Result[Str, Error] = page(values, 0)
  let forwarded: Result[Str, Error] = forward(values, 0)
  let dynamic: Result[Str, Error] = apply(values, 0, reject)
  let invalid: Result[Str, Error] = page(values, -1)
  let normalized_message = match normalized { Err(error) => error.message; Ok(_) => "wrong" }
  let forwarded_message = match forwarded { Err(error) => error.message; Ok(_) => "wrong" }
  let dynamic_message = match dynamic { Err(error) => error.message; Ok(_) => "wrong" }
  Ok(raw is Err("raw") and invalid is Err(_) and normalized_message == "declined"
    and forwarded_message == "declined" and dynamic_message == "declined")
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let program = Arc::new(program);
        for force_frames in [false, true] {
            let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
            evaluator.force_frames = force_frames;
            evaluator.indexed_program = Some(Arc::clone(&program));
            let key = program.symbol_owner().with_current(|| crate::runtime::eval::LoweredFunctionKey::Name(Name::intern("check_completions")));
            let actual = evaluator.call_indexed_direct(key, crate::runtime::eval::CallableKind::Proc, &[], crate::source::Span::at(program.store.source_id, 0)).unwrap().unwrap();
            assert_eq!(actual, crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(Box::new(crate::runtime::value::Value::Bool(true)))), "frames={force_frames}");
        }
    }

    #[test]
    fn pending_completion_error_binder_and_contributions_are_owned() {
        use super::super::super::schemes::{FullSealedOperation, FullWrapper, FullWrapperContribution};
        let program = prepare("pure identity(value: Str) -> Result[Str, Str] { Err(value) }\nproc page(items) { identity(items[0])? }\nlet result: Result[Str, Str] = page([\"x\"])");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "page").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { panic!("page has a generic contract") };
        let scheme = program.store.scheme(scheme_id).unwrap();
        let mut wrappers = scheme.wrappers.bounds(program.store.scheme_wrappers.len()).unwrap();
        let (returned, detail) = wrappers.clone().find_map(|index| match program.store.scheme_wrappers[index] {
            FullWrapper::ProcCompletion { returned, detail, .. } => Some((returned, detail)),
            _ => None,
        }).unwrap();
        let result = program.store.scheme_types[returned.index()];
        assert_eq!(result.tag, FullSchemeTypeTag::Result);
        let error = super::super::super::schemes::SchemeTypeId::from_raw(result.second).unwrap();
        assert_eq!(program.store.scheme_types[error.index()].tag, FullSchemeTypeTag::Parameter);
        let operations = scheme.operations.bounds(program.store.scheme_operations.len()).unwrap();
        let receiver = operations.filter_map(|index| match program.store.scheme_operations[index] {
            FullSealedOperation::Index { receiver, .. } => Some(receiver),
            _ => None,
        }).next().unwrap();
        let receiver_node = program.store.scheme_types[receiver.index()];
        assert_eq!(receiver_node.tag, FullSchemeTypeTag::Parameter);
        let call = program.store.call_instantiations.iter().find(|instance| program.store.checked_call_targets.iter().any(|site| site.instruction == instance.instruction && site.function.index() == owner)).unwrap();
        let mut arguments = call.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
        let error_argument = arguments.clone().find(|&index| program.store.call_type_arguments[index].binder == program.store.scheme_types[error.index()].first).unwrap();
        let receiver_argument = arguments.find(|&index| program.store.call_type_arguments[index].binder == receiver_node.first).unwrap();
        let mut wrong_error = program.clone();
        wrong_error.store.in_place.take();
        wrong_error.store.call_type_arguments[error_argument].ty = program.store.call_type_arguments[receiver_argument].ty;
        assert!(FullVerifier::verify(&wrong_error).is_err());
        let mut aliased = program.clone();
        aliased.store.in_place.take();
        aliased.store.scheme_types[error.index()].first = receiver_node.first;
        assert!(FullVerifier::verify(&aliased).is_err());
        let mut concrete = program.clone();
        concrete.store.in_place.take();
        concrete.store.scheme_types[error.index()] = program.store.scheme_types[result.first as usize];
        assert!(FullVerifier::verify(&concrete).is_err());
        let completion = program.store.wrapper_completions[detail as usize];
        let mut contributions = completion.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        let propagated = contributions.clone().find(|&index| matches!(program.store.wrapper_contributions[index], FullWrapperContribution::PropagatedError(_))).unwrap();
        let (key_index, key) = contributions.find_map(|index| match program.store.wrapper_contributions[index] { FullWrapperContribution::KeyValidation(ordinal) => Some((index, ordinal)), _ => None }).unwrap();
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.wrapper_contributions[propagated] = FullWrapperContribution::KeyValidation(key);
        assert!(FullVerifier::verify(&forged).is_err());
        let mut circular = program.clone();
        circular.store.in_place.take();
        circular.store.wrapper_contributions[propagated] = FullWrapperContribution::PropagatedError(error);
        assert!(FullVerifier::verify(&circular).is_err());
        let mut missing_key = program.clone();
        missing_key.store.in_place.take();
        missing_key.store.wrapper_contributions[key_index] = FullWrapperContribution::ApplicationSource(error);
        assert!(FullVerifier::verify(&missing_key).is_err());
        let mut wrong_key = program.clone();
        wrong_key.store.in_place.take();
        let binding = wrong_key.store.call_operation_bindings.iter_mut().find(|binding| matches!(binding, crate::sema::schemes::SealedOperationBinding::Selected(crate::sema::sealed_operation::SealedOperationSignature::IndexList))).unwrap();
        *binding = crate::sema::schemes::SealedOperationBinding::Selected(crate::sema::sealed_operation::SealedOperationSignature::IndexMap);
        assert!(FullVerifier::verify(&wrong_key).is_err());
        let detail = wrappers.find_map(|index| match program.store.scheme_wrappers[index] { FullWrapper::KeyValidation { detail, .. } => Some(detail), _ => None }).unwrap();
        let mut wrong_group = program.clone();
        wrong_group.store.in_place.take();
        let boundary = &mut wrong_group.store.wrapper_key_validations[detail as usize].boundary;
        let super::super::super::schemes::FullWrapperBoundary::ProcCompletion { group, .. } = boundary else { panic!("owned key validation boundary") };
        *group += 1;
        assert!(FullVerifier::verify(&wrong_group).is_err());
    }

    #[test]
    fn pending_completion_error_rejects_incompatible_application_output() {
        use super::super::super::schemes::{FullSchemeApplication, FullWrapper};
        let program = prepare("pure identity(value: Str) -> Result[Str, Str] { Err(value) }\npure maker() -> Int { 7 }\nproc page(items, make) { let _ = make(); identity(items[0])? }\nlet result: Result[Str, Str] = page([\"x\"], maker)");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "page").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { panic!("page has a generic contract") };
        let scheme = program.store.scheme(scheme_id).unwrap();
        let mut wrappers = scheme.wrappers.bounds(program.store.scheme_wrappers.len()).unwrap();
        let returned = wrappers.find_map(|index| match program.store.scheme_wrappers[index] { FullWrapper::ProcCompletion { returned, .. } => Some(returned), _ => None }).unwrap();
        let error = program.store.scheme_types[returned.index()].second as usize;
        assert_eq!(program.store.scheme_types[error].tag, FullSchemeTypeTag::Parameter);
        let mut applications = scheme.applications.bounds(program.store.scheme_applications.len()).unwrap();
        let result = applications.find_map(|index| match program.store.scheme_applications[index] { FullSchemeApplication::Invocation(application) => Some(application.result), _ => None }).unwrap();
        let result = program.store.scheme_types[result.index()];
        assert_eq!(result.tag, FullSchemeTypeTag::Parameter);
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.scheme_types[error].first = result.first;
        assert!(FullVerifier::verify(&forged).is_err());
    }

    #[test]
    fn proc_completion_source_facts_authenticate_original_return_values() {
        let program = prepare("proc projected(value, marker: Str) [error] { let _ = marker; value?.name }");
        assert_eq!(std::mem::size_of::<super::super::super::schemes::FullSchemeBodyFact>(), 16);
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let facts = scheme.body_facts.bounds(program.store.scheme_body_facts.len()).unwrap();
        let (source_index, source_fact, producer) = facts.clone().find_map(|index| {
            let fact = program.store.scheme_body_facts[index];
            fact.value.completion_source().map(|source| (index, fact, source.producer as usize))
        }).unwrap();
        assert_eq!(source_fact.function.index(), owner);
        assert!(matches!(source_fact.value, super::super::super::schemes::FullSchemeBodyFactValue::CompletionLiftedValue(_)));
        FullVerifier::verify(&program).unwrap();

        let other_producer = facts.clone().find_map(|index| {
            let fact = program.store.scheme_body_facts[index];
            matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Expression(_))
                .then_some(fact.instruction as usize)
                .filter(|instruction| *instruction != producer)
        }).unwrap();
        let mut retargeted = program.clone();
        retargeted.store.scheme_body_facts[source_index].value = super::super::super::schemes::FullSchemeBodyFactValue::CompletionLiftedValue(other_producer as u32);
        assert!(FullVerifier::verify(&retargeted).unwrap_err().message.contains("wrap its recorded source"));

        let wrong_type = facts.clone().find_map(|index| {
            let fact = program.store.scheme_body_facts[index];
            match fact.value {
                super::super::super::schemes::FullSchemeBodyFactValue::Expression(ty) if fact.instruction as usize != producer => Some(ty),
                _ => None,
            }
        }).unwrap();
        let producer_fact = facts.clone().find(|&index| {
            let fact = program.store.scheme_body_facts[index];
            fact.instruction as usize == producer && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Expression(_))
        }).unwrap();
        let super::super::super::schemes::FullSchemeBodyFactValue::Expression(original_type) = program.store.scheme_body_facts[producer_fact].value else { unreachable!() };
        assert_ne!(wrong_type, original_type);
        let mut retagged = program.clone();
        retagged.store.scheme_body_facts[producer_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(wrong_type);
        assert!(FullVerifier::verify(&retagged).is_err());

        let mut wrong_form = program.clone();
        wrong_form.store.scheme_body_facts[source_index].value = super::super::super::schemes::FullSchemeBodyFactValue::CompletionReturnedResult(producer as u32);
        assert!(FullVerifier::verify(&wrong_form).is_err());

        let mut wrong_owner = program.clone();
        wrong_owner.store.scheme_body_facts[source_index].function = super::super::super::IrFunctionId::from_raw(u32::MAX - 1).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).unwrap_err().message.contains("body fact has invalid ownership"));

        let mut missing = program.clone();
        remove_scheme_body_fact(&mut missing, source_index);
        assert!(FullVerifier::verify(&missing).unwrap_err().message.contains("no authenticated completion source"));

        let mut duplicate = program.clone();
        append_scheme_body_fact(&mut duplicate, scheme_id, source_fact);
        assert!(FullVerifier::verify(&duplicate).unwrap_err().message.contains("generic body fact is duplicated"));
    }

    #[test]
    fn proc_completion_sources_cannot_claim_an_application_return() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("type TextRow = {name: Str}\nproc projected(value) [error] { value?.name }\nproc relay(value) { projected(value) }\nproc relay_explicit(first, second, value, flag: Bool) [error] { let _ = value?.name; if flag { return first(value) }; second(value) }\nproc authored(row, selected: Bool) [error] { let _ = row?.name; if selected { return Ok(\"done\") }; return Err(\"failed\") }\nproc construct(value) { Ok({name: value}) }\nproc selected_forward(marker, value) [error] { let _ = marker?.name; projected(construct(value)) }\nproc mixed(value) [error] { let _ = value?.name; projected(value) }\nproc mixed_sources(left, right) [error] { let _ = left?.name; projected(right) }\nproc mixed_reverse(left, right) [error] { let _ = right?.name; projected(left) }\nproc mixed_explicit_result(left, right) [error] { let _ = left?.name; return right }");
        assert_eq!(std::mem::size_of::<super::super::super::schemes::FullWrapperContribution>(), 8);
        let owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "relay_explicit").map(|(owner, _)| owner).unwrap();
        let sites = program.store.scheme_application_returns.iter().filter(|site| site.function.index() == owner).copied().collect::<Vec<_>>();
        assert_eq!(sites.len(), 2);
        let site = sites[0];
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let schema::StmtView::Return { value } = decoder.statement_view(site.instruction as usize).unwrap() else { panic!("application site owns a return") };
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { unreachable!() };
        let fact = super::super::super::schemes::FullSchemeBodyFact {
            instruction: site.instruction,
            function: super::super::super::IrFunctionId::new(owner).unwrap(),
            value: super::super::super::schemes::FullSchemeBodyFactValue::CompletionReturnedResult(value.raw()),
        };
        let mut conflict = program.clone();
        append_scheme_body_fact(&mut conflict, scheme_id, fact);
        assert!(FullVerifier::verify(&conflict).unwrap_err().message.contains("Proc completion source"));

        let mixed_owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "mixed").map(|(owner, _)| owner).unwrap();
        let FullCallableContract::Scheme(mixed_scheme_id) = program.store.functions[mixed_owner].contract else { unreachable!() };
        let mixed_scheme = program.store.scheme(mixed_scheme_id).unwrap();
        let mixed_wrappers = bounded(mixed_scheme.wrappers, &program.store.scheme_wrappers, "mixed wrapper range is invalid").unwrap();
        let completion_ordinals = mixed_wrappers.iter().enumerate().filter_map(|(ordinal, wrapper)| matches!(wrapper, super::super::super::schemes::FullWrapper::ProcCompletion { .. }).then_some(ordinal as u32)).collect::<Vec<_>>();
        assert_eq!(completion_ordinals.len(), 2);
        let local_group = program.store.scheme_body_facts.iter().filter(|fact| fact.function.index() == mixed_owner).find_map(|fact| {
            let super::super::super::schemes::FullSchemeBodyFactValue::Wrapper(ordinal) = fact.value else { return None; };
            match mixed_wrappers.get(ordinal as usize)? {
                super::super::super::schemes::FullWrapper::Field { detail, .. } => match program.store.wrapper_fields.get(*detail as usize)?.boundary {
                    super::super::super::schemes::FullWrapperBoundary::ProcCompletion { group, .. } => Some(group),
                    _ => None,
                },
                _ => None,
            }
        }).unwrap();
        let projected_owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "projected").map(|(owner, _)| owner).unwrap();
        let FullCallableContract::Scheme(projected_scheme_id) = program.store.functions[projected_owner].contract else { unreachable!() };
        let projected_wrappers = bounded(program.store.scheme(projected_scheme_id).unwrap().wrappers, &program.store.scheme_wrappers, "projected wrapper range is invalid").unwrap();
        let projected_group = projected_wrappers.iter().position(|wrapper| matches!(wrapper, super::super::super::schemes::FullWrapper::ProcCompletion { .. })).unwrap();
        let mixed_range = program.store.function_instruction_range(mixed_owner).unwrap();
        let instantiation = program.store.call_instantiations.iter().find(|instantiation| mixed_range.contains(&(instantiation.instruction as usize))).unwrap();
        let forwarded = bounded(instantiation.arguments.wrapper_bindings, &program.store.call_wrapper_bindings, "mixed call wrapper binding range is invalid").unwrap();
        let super::super::super::schemes::FullWrapperBinding::Forwarded(imported_group) = forwarded[projected_group] else { panic!("projected completion group is forwarded") };
        assert_ne!(local_group, imported_group);
        assert!(completion_ordinals.contains(&local_group));
        assert!(completion_ordinals.contains(&imported_group));

        let selected_owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "selected_forward").map(|(owner, _)| owner).unwrap();
        let projected_owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "projected").map(|(owner, _)| owner).unwrap();
        let FullCallableContract::Scheme(selected_scheme_id) = program.store.functions[selected_owner].contract else { unreachable!() };
        let FullCallableContract::Scheme(projected_scheme_id) = program.store.functions[projected_owner].contract else { unreachable!() };
        let projected_wrappers = bounded(program.store.scheme(projected_scheme_id).unwrap().wrappers, &program.store.scheme_wrappers, "projected wrapper range is invalid").unwrap();
        let projected_group = projected_wrappers.iter().position(|wrapper| matches!(wrapper, super::super::super::schemes::FullWrapper::ProcCompletion { .. })).unwrap();
        let projected_field = projected_wrappers.iter().position(|wrapper| match wrapper {
            super::super::super::schemes::FullWrapper::Field { detail, .. } => matches!(program.store.wrapper_fields.get(*detail as usize).map(|field| field.boundary), Some(super::super::super::schemes::FullWrapperBoundary::ProcCompletion { group, .. }) if group as usize == projected_group),
            _ => false,
        }).unwrap();
        let selected_range = program.store.function_instruction_range(selected_owner).unwrap();
        let selected_call = program.store.call_instantiations.iter().find(|call| {
            selected_range.contains(&(call.instruction as usize))
                && call.arguments.wrapper_bindings.len != 0
                && program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == projected_owner)
        }).unwrap();
        let selected_bindings = bounded(selected_call.arguments.wrapper_bindings, &program.store.call_wrapper_bindings, "selected_forward call wrapper range is invalid").unwrap();
        let super::super::super::schemes::FullWrapperBinding::Forwarded(selected_group) = selected_bindings[projected_group] else { panic!("selected retained completion group is forwarded") };
        let super::super::super::schemes::FullWrapperBinding::Forwarded(selected_field_ordinal) = selected_bindings[projected_field] else { panic!("selected field relationship is forwarded") };
        let selected_wrappers = bounded(program.store.scheme(selected_scheme_id).unwrap().wrappers, &program.store.scheme_wrappers, "selected_forward wrapper range is invalid").unwrap();
        let Some(super::super::super::schemes::FullWrapper::Field { detail, .. }) = selected_wrappers.get(selected_field_ordinal as usize) else { panic!("forwarded field ordinal resolves to the selected field wrapper") };
        let super::super::super::schemes::FullWrapperBoundary::ProcCompletion { group: selected_field_group, .. } = program.store.wrapper_fields[*detail as usize].boundary else { panic!("selected field belongs to a proc completion group") };
        assert_eq!(selected_field_group, selected_group);
        assert_ne!(selected_group as usize, projected_group);

        let mut missing_selected_group = program.clone();
        let group_binding = selected_call.arguments.wrapper_bindings.start as usize + projected_group;
        missing_selected_group.store.call_wrapper_bindings[group_binding] = super::super::super::schemes::FullWrapperBinding::Selected(crate::sema::wrapper_operation::WrapperSelection::ProcCompletion);
        assert_eq!(FullVerifier::verify(&missing_selected_group).unwrap_err().message, "forwarded wrapper refers to an unforwarded proc completion group");

        let mut wrong_group = program.clone();
        let binding = instantiation.arguments.wrapper_bindings.start as usize + projected_group;
        wrong_group.store.call_wrapper_bindings[binding] = super::super::super::schemes::FullWrapperBinding::Forwarded(local_group);
        assert!(FullVerifier::verify(&wrong_group).unwrap_err().message.contains("forwarded wrapper"));

        let authored_owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "authored").map(|(owner, _)| owner).unwrap();
        let FullCallableContract::Scheme(_) = program.store.functions[authored_owner].contract else { unreachable!() };
        let authored_decoder = super::super::decoder_for_function(&program.store, authored_owner).unwrap();
        let authored_producer = program.store.scheme_body_facts.iter().find_map(|fact| {
            if fact.function.index() != authored_owner { return None; }
            match fact.value {
                super::super::super::schemes::FullSchemeBodyFactValue::CompletionAuthoredErr(producer) => Some(producer as usize),
                _ => None,
            }
        }).unwrap();
        let schema::ExprView::Param(authored_slot) = authored_decoder.expression_view(authored_producer).unwrap() else { panic!("authored Err source is retained through its ANF binding") };
        let authored_range = program.store.function_instruction_range(authored_owner).unwrap();
        let (authored_declaration, authored_initializer) = authored_range.clone().find_map(|instruction| match authored_decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if slot == authored_slot && matches!(authored_decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Err { .. })) => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        let authored_local_fact = program.store.scheme_body_facts.iter().position(|fact| {
            fact.function.index() == authored_owner && fact.instruction as usize == authored_declaration && fact.kind() == FullSchemeBodyFactKind::LocalImmutable
        }).unwrap();
        let authored_initializer_fact = program.store.scheme_body_facts.iter().position(|fact| {
            fact.function.index() == authored_owner && fact.instruction as usize == authored_initializer && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Expression(_))
        }).unwrap();

        let mut foreign_slot = program.clone();
        let payload = foreign_slot.store.data[authored_producer].range().bounds(foreign_slot.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        foreign_slot.store.extra[payload.start] = u32::MAX;
        assert!(FullVerifier::verify(&foreign_slot).is_err());

        let mut mutable_binding = program.clone();
        let super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(immutable_type) = mutable_binding.store.scheme_body_facts[authored_local_fact].value else { unreachable!() };
        mutable_binding.store.scheme_body_facts[authored_local_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::LocalMutable(immutable_type);
        assert!(FullVerifier::verify(&mutable_binding).unwrap_err().message.contains("mutable storage"));

        let mut non_err_initializer = program.clone();
        non_err_initializer.store.tags[authored_initializer] = super::super::super::FullTag::ExprOk;
        assert!(FullVerifier::verify(&non_err_initializer).is_err());

        let producer_type = program.store.scheme_body_facts.iter().find_map(|fact| {
            (fact.function.index() == authored_owner && fact.instruction as usize == authored_producer).then_some(match fact.value {
                super::super::super::schemes::FullSchemeBodyFactValue::Expression(ty) => Some(ty),
                _ => None,
            }).flatten()
        }).unwrap();
        let other_type = program.store.scheme_body_facts.iter().find_map(|fact| {
            if fact.function.index() != authored_owner || fact.instruction as usize == authored_initializer { return None; }
            let super::super::super::schemes::FullSchemeBodyFactValue::Expression(ty) = fact.value else { return None; };
            matches!(authored_decoder.expression_view(fact.instruction as usize), Ok(schema::ExprView::Param(slot)) if slot == 1).then_some(ty)
        }).unwrap();
        assert_ne!(other_type, producer_type);
        let mut wrong_initializer_type = program.clone();
        wrong_initializer_type.store.scheme_body_facts[authored_initializer_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(other_type);
        assert!(FullVerifier::verify(&wrong_initializer_type).is_err());

        let relay_wrappers = bounded(program.store.scheme(scheme_id).unwrap().wrappers, &program.store.scheme_wrappers, "relay_explicit wrapper range is invalid").unwrap();
        let relay_group = program.store.scheme_body_facts.iter().filter(|fact| fact.function.index() == owner).find_map(|fact| {
            let super::super::super::schemes::FullSchemeBodyFactValue::Wrapper(ordinal) = fact.value else { return None; };
            match relay_wrappers.get(ordinal as usize)? {
                super::super::super::schemes::FullWrapper::Field { detail, .. } => match program.store.wrapper_fields.get(*detail as usize)?.boundary {
                    super::super::super::schemes::FullWrapperBoundary::ProcCompletion { group, .. } => Some(group),
                    _ => None,
                },
                _ => None,
            }
        }).unwrap();
        let super::super::super::schemes::FullWrapper::ProcCompletion { detail: relay_detail, .. } = relay_wrappers[relay_group as usize] else { panic!("relay field owns its proc completion group") };
        let relay_completion = program.store.wrapper_completions[relay_detail as usize];
        let relay_contributions = relay_completion.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        let application = bounded(program.store.scheme(scheme_id).unwrap().applications, &program.store.scheme_applications, "relay_explicit application range is invalid").unwrap().get(site.application as usize).unwrap().invocation().unwrap();
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let relay_scope = scopes[scheme_id.index()].as_ref().unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        let application_result = decode_scheme_type(&program.store, relay_scope, application.result, &mut budget, 0).unwrap();
        let application_contribution = relay_contributions.clone().find_map(|index| match program.store.wrapper_contributions[index] {
            super::super::super::schemes::FullWrapperContribution::ApplicationSource(ty) => {
                let contribution = decode_scheme_type(&program.store, relay_scope, ty, &mut budget, 0).unwrap();
                body_types_equal(&contribution, &application_result).then_some((index, ty))
            }
            _ => None,
        }).unwrap();
        let relay_field_source_type = relay_contributions.clone().find_map(|index| match program.store.wrapper_contributions[index] {
            super::super::super::schemes::FullWrapperContribution::FieldSource(ty) => Some(ty),
            _ => None,
        }).unwrap();
        let relay_field_type = decode_scheme_type(&program.store, relay_scope, relay_field_source_type, &mut budget, 0).unwrap();
        assert!(body_types_equal(&decode_scheme_type(&program.store, relay_scope, application_contribution.1, &mut budget, 0).unwrap(), &application_result));
        assert!(!body_types_equal(&application_result, &relay_field_type));

        let mut changed_contribution = program.clone();
        changed_contribution.store.wrapper_contributions[application_contribution.0] = super::super::super::schemes::FullWrapperContribution::FieldSource(application_contribution.1);
        assert!(FullVerifier::verify(&changed_contribution).is_err(), "application source role mutation was accepted");

        let mut missing_application_contribution = program.clone();
        missing_application_contribution.store.wrapper_contributions[application_contribution.0] = super::super::super::schemes::FullWrapperContribution::PropagatedError(application_contribution.1);
        assert!(FullVerifier::verify(&missing_application_contribution).is_err());

        let mut extra_contribution = program.clone();
        let insert_at = relay_completion.contributions.start as usize + relay_completion.contributions.len as usize;
        let duplicate = extra_contribution.store.wrapper_contributions[application_contribution.0];
        extra_contribution.store.wrapper_contributions.insert(insert_at, duplicate);
        for (index, completion) in extra_contribution.store.wrapper_completions.iter_mut().enumerate() {
            let start = completion.contributions.start as usize;
            if index == relay_detail as usize {
                completion.contributions.len += 1;
            } else if start >= insert_at {
                completion.contributions.start += 1;
            }
        }
        assert!(FullVerifier::verify(&extra_contribution).unwrap_err().message.contains("completion contributions differ"));

        let relay_source_type_fact = program.store.scheme_body_facts.iter().position(|fact| {
            fact.function.index() == owner && fact.instruction as usize == value.raw() as usize && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Expression(_))
        }).unwrap();
        let relay_field_source_fact = program.store.scheme_body_facts.iter().position(|fact| {
            if fact.function.index() != owner || !matches!(decoder.expression_view(fact.instruction as usize), Ok(schema::ExprView::Param(_))) { return false; }
            let super::super::super::schemes::FullSchemeBodyFactValue::Expression(ty) = fact.value else { return false; };
            body_types_equal(&decode_scheme_type(&program.store, relay_scope, ty, &mut budget, 0).unwrap(), &relay_field_type)
        }).unwrap();
        let super::super::super::schemes::FullSchemeBodyFactValue::Expression(application_source_type) = program.store.scheme_body_facts[relay_source_type_fact].value else { unreachable!() };
        let super::super::super::schemes::FullSchemeBodyFactValue::Expression(field_source_operand_type) = program.store.scheme_body_facts[relay_field_source_fact].value else { unreachable!() };
        assert!(body_types_equal(&decode_scheme_type(&program.store, relay_scope, application_source_type, &mut budget, 0).unwrap(), &application_result));
        assert!(body_types_equal(&decode_scheme_type(&program.store, relay_scope, field_source_operand_type, &mut budget, 0).unwrap(), &relay_field_type));
        assert_ne!(application_source_type, field_source_operand_type);
        let mut wrong_application_result = program.clone();
        wrong_application_result.store.scheme_body_facts[relay_source_type_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(field_source_operand_type);
        wrong_application_result.store.scheme_body_facts[relay_field_source_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(application_source_type);
        let wrong_application_error = FullVerifier::verify(&wrong_application_result).unwrap_err();
        assert!(!wrong_application_error.message.contains("unowned"), "coordinated application source type mutation orphaned a scheme row: {}", wrong_application_error.message);
        assert!(wrong_application_error.message.contains("declaration disagrees with its initializer"), "coordinated application source type mutation failed for an unrelated reason: {}", wrong_application_error.message);

        let mixed_decoder = super::super::decoder_for_function(&program.store, mixed_owner).unwrap();
        let local_field_fact = program.store.scheme_body_facts.iter().position(|fact| {
            fact.function.index() == mixed_owner
                && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Wrapper(_))
                && matches!(mixed_decoder.expression_view(fact.instruction as usize), Ok(schema::ExprView::Field { .. }))
        }).unwrap();
        let mut missing_local_site = program.clone();
        remove_scheme_body_fact(&mut missing_local_site, local_field_fact);
        assert_eq!(FullVerifier::verify(&missing_local_site).unwrap_err().message, "generic field projection has no required field contract");
    }

    fn generic_owner(program: &FullProgram) -> (usize, FullSchemeId) {
        program.store.functions.iter().enumerate().find_map(|(owner, function)| match function.contract {
            FullCallableContract::Scheme(scheme) => Some((owner, scheme)),
            _ => None,
        }).unwrap()
    }

    fn declaration(program: &FullProgram) -> usize {
        program.store.scheme_body_facts.iter().position(|fact| fact.kind() == FullSchemeBodyFactKind::LocalMutable).unwrap()
    }

    #[test]
    fn line_loop_generic_arguments_require_the_actual_text_source() {
        let program = prepare(include_str!("../../../../../../tests/fixtures/runtime/generic-line-loop-arguments.xsh"));
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "collected_lines").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let text = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::ForStrLines { text, .. }) => Some(text.raw() as usize),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(text).unwrap(), schema::ExprView::Param(0)));
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        let words = wrong_source.store.data[text].range().bounds(wrong_source.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        wrong_source.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&wrong_source).is_err());
    }

    #[test]
    fn optional_guard_refinement_requires_the_actual_immutable_source() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(marker, source: Int?, other: Int?) -> Int? { let _ = marker; let _ = other; guard let number = source else { return null }; source }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (guard, source) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Guard { value, .. }) => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(source).unwrap() else { unreachable!() };
        let source = body.find_map(|statement| match decoder.statement_view(statement.unwrap().raw() as usize).unwrap() {
            schema::StmtView::Let { value, .. } => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(source).unwrap(), schema::ExprView::Param(1)));
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        let words = wrong_source.store.data[source].range().bounds(wrong_source.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        wrong_source.store.extra[words.start] = 2;
        assert_eq!(FullVerifier::verify(&wrong_source).unwrap_err().message, "generic body expression disagrees with its checked type");
        let discarded = range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Value { .. }))).unwrap();
        let mut missing_guard = program.clone();
        missing_guard.store.in_place.take();
        missing_guard.store.tags[guard] = program.store.tags[discarded];
        missing_guard.store.data[guard] = program.store.data[discarded];
        assert!(FullVerifier::verify(&missing_guard).is_err());
    }

    fn verify_mutable_optional_guard(annotation: &str) {
        let source = format!("pure keep(marker{annotation}, value: Int?, minimum: Int) -> Int? {{ let _ = marker; var parsed = value; guard let number = parsed else {{ return null }}; return null when number < minimum; parsed }}\ntest verify_mutable_guard {{ assert keep(7, 4, 0) == 4; assert keep(7, 4, 9) == null; assert keep(7, null, 0) == null }}\n");
        verify_optional_guard_test_source(&source, "verify_mutable_guard");
    }

    fn verify_optional_guard_test_source(source: &str, selector: &str) {
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("mutable-optional-guard.xsh", crate::loader::entry_source_from_text("mutable-optional-guard.xsh", source.to_owned()), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test(selector, crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty());
            assert!(result.output.traceback.is_none());
            assert!(matches!(result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(*value, crate::runtime::value::Value::Unit)));
        }
    }

    #[test]
    fn typed_mutable_optional_guard_retains_its_original_slot() {
        verify_mutable_optional_guard(": Int");
    }

    #[test]
    fn generic_mutable_optional_guard_retains_its_original_slot() {
        verify_mutable_optional_guard("");
    }

    fn verify_closed_wrapper_fallbacks(annotation: &str) {
        let source = format!(r#"type FallbackRow = {{value: Int}}
pure fallback_row() -> FallbackRow {{ {{value: 7}} }}
pure optional_row(marker{annotation}, present: Bool) -> FallbackRow {{
  let _ = marker
  var counted = null
  if present {{ counted = {{value: 9}} }}
  counted ?? fallback_row()
}}
pure result_row(marker{annotation}, value: Result[FallbackRow, Str]) -> FallbackRow {{ let _ = marker; value ?? fallback_row() }}
pure successful_row() -> Result[FallbackRow, Str] {{ Ok({{value: 9}}) }}
pure failed_row() -> Result[FallbackRow, Str] {{ Err("failure") }}
pure optional_result(marker{annotation}, value: Result[Int, Str]?) -> Result[Int, Str] {{ let _ = marker; value ?? Ok(7) }}
pure nested_result(marker{annotation}, value: Result[Result[Int, Str], Str]) -> Result[Int, Str] {{ let _ = marker; value ?? Ok(7) }}
pure failed_number() -> Result[Int, Str] {{ Err("inner") }}
pure successful_number() -> Result[Int, Str] {{ Ok(9) }}
pure backup_number() -> Result[Int, Str] {{ Ok(7) }}
pure nested_number() -> Result[Result[Int, Str], Str] {{ Ok(failed_number()) }}
pure lazy_optional(marker{annotation}, value: Int?) -> Int {{ let _ = marker; value ?? 1 / 0 }}
pure lazy_result(marker{annotation}, value: Result[Int, Str]) -> Int {{ let _ = marker; value ?? 1 / 0 }}
test verify_closed_fallbacks {{
  assert optional_row(7, true).value == 9
  assert optional_row(7, false).value == 7
  assert result_row(7, successful_row()).value == 9
  assert result_row(7, failed_row()).value == 7
  assert optional_result(7, failed_number()) == failed_number()
  assert optional_result(7, null) == backup_number()
  assert nested_result(7, nested_number()) == failed_number()
  assert lazy_optional(7, 9) == 9
  assert lazy_result(7, successful_number()) == 9
}}
"#);
        verify_optional_guard_test_source(&source, "verify_closed_fallbacks");
    }

    #[test]
    fn typed_closed_wrapper_fallbacks_preserve_actual_payloads() {
        verify_closed_wrapper_fallbacks(": Int");
    }

    #[test]
    fn generic_closed_wrapper_fallbacks_preserve_actual_payloads() {
        verify_closed_wrapper_fallbacks("");
    }

    fn verify_proc_match_completion(annotation: &str, result_annotation: &str) {
        let source = format!(r#"error MatchFailure = Bad
pure source_result(flag: Bool) -> Result[Int] {{ if flag {{ Ok(9) }} else {{ Err(MatchFailure.Bad()) }} }}
pure expected_bool(value: Bool) -> Result[Bool] {{ Ok(value) }}
proc tail_match(marker{annotation}, flag: Bool) [] {result_annotation} {{
  let _ = marker
  match source_result(flag) {{
    Ok(_) => Ok(true)
    Err(failure) => if !flag {{ Ok(false) }} else {{ Err(failure) }}
  }}
}}
test verify_match_completion {{
  assert tail_match(7, true) == expected_bool(true)
  assert tail_match(7, false) == expected_bool(false)
}}
"#);
        verify_optional_guard_test_source(&source, "verify_match_completion");
    }

    #[test]
    fn typed_proc_tail_match_preserves_value_completion() {
        verify_proc_match_completion(": Int", "-> Result[Bool]");
    }

    #[test]
    fn inferred_proc_tail_match_preserves_value_completion() {
        verify_proc_match_completion(": Int", "");
    }

    #[test]
    fn generic_proc_tail_match_preserves_value_completion() {
        verify_proc_match_completion("", "");
    }

    #[test]
    fn inferred_proc_control_completions_preserve_early_returns_and_unit() {
        verify_optional_guard_test_source(r#"error CompletionFailure = Bad
pure failed_number() -> Result[Int] { Err(CompletionFailure.Bad()) }
proc branches(mode: Int) {
  if mode == 0 { return Ok(0) }
  for item in [1] { if mode == 1 { return Ok(item) } }
  match failed_number() {
    Ok(value) => Ok(value)
    Err(failure) => if mode == 2 { Ok(2) } else { Err(failure) }
  }
}
proc statement_only(flag: Bool) { if flag { let _ = 7 } else { let _ = 8 } }
proc partial_statement(flag: Bool) { if flag { let _ = 7 } }
test verify_completion_control {
  assert branches(0) == Ok(0)
  assert branches(1) == Ok(1)
  assert branches(2) == Ok(2)
  assert branches(3) == failed_number()
  assert statement_only(true) == Ok()
  assert statement_only(false) == Ok()
  assert partial_statement(true) == Ok()
  assert partial_statement(false) == Ok()
}
"#, "verify_completion_control");
    }

    #[test]
    fn authored_nonunit_proc_still_requires_a_return_value() {
        for source in [
            "proc missing(flag: Bool) [] -> Result[Int] { if flag { return Ok(7) } }",
            "proc missing(flag: Bool) [] -> Result[Int] { if flag { let _ = 7 } else { let _ = 8 } }",
        ] {
            let parsed = Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, source);
            assert!(!checked.diagnostics.is_empty(), "{source}");
        }
    }

    #[test]
    fn inferred_proc_branch_completions_run_cleanup_once() {
        verify_optional_guard_test_source(r#"var cleaned = 0
proc complete(flag: Bool) {
  defer { cleaned += 1 }
  if flag { Ok(7) } else { Ok(9) }
}
test verify_completion_cleanup {
  assert complete(true) == Ok(7)
  assert cleaned == 1
  assert complete(false) == Ok(9)
  assert cleaned == 2
}
"#, "verify_completion_cleanup");
    }

    #[test]
    fn inferred_proc_completions_require_physical_arm_returns() {
        let program = prepare("proc complete(flag: Bool) { if flag { Ok(7) } else { Ok(9) } }");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "complete").unwrap();
        let returns = program.store.function_instruction_range(owner).unwrap().filter(|&instruction| program.store.tags[instruction] == FullTag::StmtReturn).collect::<Vec<_>>();
        assert_eq!(returns.len(), 2);
        for returned in returns {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert_eq!(changed.store.data[returned].range().bounds(changed.store.extra.len()).unwrap().len(), 1);
            changed.store.tags[returned] = FullTag::StmtValue;
            assert!(FullVerifier::verify(&changed).is_err());
        }
    }

    #[test]
    fn closed_result_fallbacks_require_actual_source_payload_and_owner() {
        let program = prepare("pure keep(marker, value: Result[Int, Str], backup: Int, wrong: Str) -> Int { let _ = marker; value ?? backup }\npure other(marker) { marker }");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "keep").unwrap();
        let other = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "other").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        for slot in [1, 2] {
            let instruction = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
            let words = program.store.data[instruction].range().bounds(program.store.extra.len()).unwrap();
            let mut changed = program.clone();
            changed.store.in_place.take();
            changed.store.extra[words.start] = 3;
            assert!(FullVerifier::verify(&changed).is_err(), "slot={slot}");
        }
        let instruction = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ResultFallback { .. }))).unwrap();
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == instruction && fact.function.index() == owner && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut changed = program.clone();
        changed.store.scheme_body_facts[fact].function = IrFunctionId::new(other).unwrap();
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn closed_optional_fallbacks_require_the_actual_present_binding() {
        let program = prepare("pure keep(marker, value: Int?, wrong: Str) -> Int { let _ = marker; value ?? 7 }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::MatchExpr { .. }))).unwrap();
        let schema::ExprView::MatchExpr { mut arms, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let _ = arms.next().unwrap().unwrap();
        let (_, _, present) = arms.next().unwrap().unwrap();
        assert!(matches!(decoder.expression_view(present.raw() as usize).unwrap(), schema::ExprView::Param(_)));
        let words = program.store.data[present.raw() as usize].range().bounds(program.store.extra.len()).unwrap();
        let mut changed = program.clone();
        changed.store.in_place.take();
        changed.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn erased_record_update_rejects_a_nonrecord_spread_producer() {
        let mut program = prepare("pure accept(value: Record) -> Bool { true }\npure apply(wanted, wrong: Int) -> Int { let _ = wrong; let input = wanted.ispeed; if accept({...wanted, ispeed: input}) { input } else { -1 } }\nassert apply({ispeed: 7, label: \"kept\"}, 3) == 7\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "apply").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let spread = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Record(mut fields)) => decoder.checked_record_entries(&mut fields).unwrap().into_iter().find_map(|entry| match entry {
                super::super::super::CheckedRecordEntry::Spread(value) => Some(value),
                _ => None,
            }),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(spread), Ok(schema::ExprView::Param(slot)) if slot != 1), "{:?}", program.store.tags[spread]);
        let words = program.store.data[spread].range().bounds(program.store.extra.len()).unwrap();
        program.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&program).is_err());
    }

    #[test]
    fn guarded_native_argument_rejects_a_foreign_optional_producer() {
        let mut program = prepare("proc move(marker, source: Path, value: Path?, other: Path?) -> Result[Unit] { let _ = marker; let _ = other; var saved = value; if saved != null { source.rename(to: saved, overwrite: true)? } }\nmove(1, p\"/source\", p\"/dest\", null)\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ModuleCall { op: super::super::super::RuntimeOp::FsRename, .. }))).unwrap();
        let schema::ExprView::ModuleCall { mut args, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let argument = args.nth(1).unwrap().unwrap().unwrap().raw() as usize;
        assert!(matches!(decoder.expression_view(argument), Ok(schema::ExprView::Param(_))));
        let words = program.store.data[argument].range().bounds(program.store.extra.len()).unwrap();
        program.store.extra[words.start] = 3;
        assert!(FullVerifier::verify(&program).is_err());
    }

    #[test]
    fn mutable_optional_guard_native_fixture_retains_its_original_slots() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-guard-original-slot.xsh")).unwrap();
        verify_optional_guard_test_source(&source, "verify_guard_original_slot");
    }

    #[test]
    fn mutable_optional_guard_rejects_later_direct_and_callback_writes() {
        for written in ["source = null;", "[1] |> each { source = null }; "] {
            let program = prepare(&format!("proc keep(marker, value: Int?) [] -> Int? {{ let _ = marker; var source = value; guard let number = source else {{ return null }}; {written} number }}"));
            let (owner, _) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let source = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Assign { slot, .. }) => Some(slot),
                _ => None,
            }).unwrap();
            let tail = range.filter_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Return { value }) => Some(value.raw() as usize),
                _ => None,
            }).last().unwrap();
            assert!(matches!(decoder.expression_view(tail).unwrap(), schema::ExprView::Param(slot) if slot != source));
            let mut stale = program.clone();
            stale.store.in_place.take();
            let words = stale.store.data[tail].range().bounds(stale.store.extra.len()).unwrap();
            stale.store.extra[words.start] = source as u32;
            assert!(FullVerifier::verify(&stale).is_err(), "{written}");
        }
    }

    #[test]
    fn mutable_optional_guard_cannot_refine_a_foreign_lexical_source() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(marker, value: Int?, other: Int?, flag: Bool) -> Int? { let _ = marker; var source = value; if flag { var foreign = other; guard let selected = foreign else { return null }; let _ = selected }; guard let selected = source else { return null }; source }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut guards = Vec::new();
        for instruction in program.store.function_instruction_range(owner).unwrap() {
            let Ok(schema::StmtView::Guard { value, .. }) = decoder.statement_view(instruction) else { continue };
            let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(value.raw() as usize).unwrap() else { panic!("guard source is evaluated in its lexical block") };
            let read = body.find_map(|statement| match decoder.statement_view(statement.unwrap().raw() as usize).unwrap() {
                schema::StmtView::Let { value, .. } => Some(value.raw() as usize),
                _ => None,
            }).unwrap();
            let schema::ExprView::Param(slot) = decoder.expression_view(read).unwrap() else { panic!("guard retains its actual source read") };
            guards.push((read, slot));
        }
        assert_eq!(guards.len(), 2);
        let mut escaped = program.clone();
        escaped.store.in_place.take();
        let words = escaped.store.data[guards[1].0].range().bounds(escaped.store.extra.len()).unwrap();
        escaped.store.extra[words.start] = guards[0].1 as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
    }

    #[test]
    fn optional_guard_captures_do_not_refine_a_written_source() {
        let program = prepare("pure keep(marker, value: Int?) -> Int? { let _ = marker; var source = value; guard let number = source else { return null }; source = null; number }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let source = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Assign { slot, .. }) => Some(slot),
            _ => None,
        }).unwrap();
        let tail = range.filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Return { value }) => Some(value.raw() as usize),
            _ => None,
        }).last().unwrap();
        assert!(matches!(decoder.expression_view(tail).unwrap(), schema::ExprView::Param(slot) if slot != source));
        let mut written_source = program.clone();
        written_source.store.in_place.take();
        let words = written_source.store.data[tail].range().bounds(written_source.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        written_source.store.extra[words.start] = source as u32;
        assert_eq!(FullVerifier::verify(&written_source).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_guards_authenticate_handler_isolation_and_divergence() {
        let program = prepare("proc keep(value, selected: Result[Int]) [] { guard let item = selected else { |failure| let _ = failure; return value }; let _ = item; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (item, failure, handler) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Guard { target, else_body, else_param_slot: Some(failure), .. }) => {
                let mut budget = SchemeInstantiationBudget::new(&program.store);
                let bindings = target_bindings(target, &SchemeType::Ground(Type::Int), &mut budget).unwrap();
                assert_eq!(bindings.len(), 1);
                Some((*bindings.keys().next().unwrap(), failure, else_body.map(|statement| statement.unwrap().raw() as usize).collect::<Vec<_>>()))
            }
            _ => None,
        }).unwrap();
        for (source, target) in [(item, failure), (failure, item)] {
            let reads = program.store.function_instruction_range(owner).unwrap().filter(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(slot)) if slot == source)).collect::<Vec<_>>();
            assert_eq!(reads.len(), 1);
            let mut forged = program.clone();
            let payload = forged.store.data[reads[0]].range().bounds(forged.store.extra.len()).unwrap();
            assert_eq!(payload.len(), 1);
            forged.store.extra[payload.start] = target as u32;
            assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic body reads an uninitialized slot");
        }
        let returned = handler.into_iter().find(|&instruction| program.store.tags[instruction] == FullTag::StmtReturn).unwrap();
        let mut forged = program.clone();
        assert_eq!(forged.store.data[returned].range().bounds(forged.store.extra.len()).unwrap().len(), 1);
        forged.store.tags[returned] = FullTag::StmtValue;
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic guard failure branch can complete");
    }

    #[test]
    fn ordinary_generic_body_declarations_require_complete_unique_permissions() {
        let program = prepare("proc keep(value) [] { var result = value; result = value; result }");
        let (_, scheme) = generic_owner(&program);
        let declaration = declaration(&program);
        let mut missing = program.clone();
        missing.store.scheme_body_facts.remove(declaration);
        missing.store.schemes[scheme.index()].body_facts.len -= 1;
        assert_eq!(FullVerifier::verify(&missing).unwrap_err().message, "scheme type tables contain unowned rows");
        let mut duplicated = program.clone();
        let mut conflicting = program.store.scheme_body_facts[declaration];
        conflicting.value = super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(conflicting.ty().unwrap());
        append_scheme_body_fact(&mut duplicated, scheme, conflicting);
        assert_eq!(FullVerifier::verify(&duplicated).unwrap_err().message, "generic local declaration fact is duplicated");
        let mut escaped = program.clone();
        let other_owner = IrFunctionId::new(program.store.functions.len()).unwrap();
        escaped.store.scheme_body_facts[declaration].function = other_owner;
        assert_eq!(FullVerifier::verify(&escaped).unwrap_err().message, "generic body fact has invalid ownership");
    }

    #[test]
    fn ordinary_generic_body_assignment_requires_mutable_declaration() {
        let program = prepare("proc keep(value) [] { var result = value; result = value; result }");
        let mut immutable = program.clone();
        let index = declaration(&program);
        immutable.store.scheme_body_facts[index].value = super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(immutable.store.scheme_body_facts[index].ty().unwrap());
        assert_eq!(FullVerifier::verify(&immutable).unwrap_err().message, "generic assignment does not target a mutable declaration");
    }

    #[test]
    fn ordinary_generic_body_all_writers_preserve_one_scheme_binder() {
        let program = prepare("proc keep(value, other) [] { let _ = other; var result = value; result = value; result }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let assigned = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Assign { value, .. } | schema::StmtView::AssignPath { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, assigned, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "storage assignment disagrees with its sealed operation");
    }

    #[test]
    fn ordinary_generic_body_assignments_cannot_escape_nested_scope() {
        let program = prepare("proc keep(value) [] { var result = value; { var hidden = value; hidden = value }; result = value; result }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let mutables = program.store.scheme_body_facts.iter().filter(|fact| fact.kind() == FullSchemeBodyFactKind::LocalMutable).map(|fact| {
            let schema::StmtView::Let { slot, .. } = decoder.statement_view(fact.instruction as usize).unwrap() else { unreachable!() };
            slot
        }).collect::<Vec<_>>();
        assert_eq!(mutables.len(), 2);
        let assignment = range.filter(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { slot, .. } | schema::StmtView::AssignPath { slot, .. }) if slot == mutables[0])).last().unwrap();
        let mut escaped = program.clone();
        let payload = escaped.store.data[assignment].range().bounds(escaped.store.extra.len()).unwrap();
        escaped.store.extra[payload.start] = mutables[1] as u32;
        assert_eq!(FullVerifier::verify(&escaped).unwrap_err().message, "generic assignment does not target a mutable declaration");
    }

    #[test]
    fn ordinary_generic_body_declarations_cannot_invent_unsigned_validation() {
        let program = prepare("pure keep(value, unsigned: UInt) { let _ = 7; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (declaration, slot, literal) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, annotation: None }) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Int(7))) => Some((instruction, slot, value.raw() as usize)),
            _ => None,
        }).unwrap();
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let unsigned = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        let mut changed = program.clone();
        let payload = changed.store.data[literal].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 2);
        changed.store.extra[payload].fill(u32::MAX);
        for fact in &changed.store.scheme_body_facts {
            if [declaration, read].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, unsigned.tag);
                node.first = unsigned.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic declaration disagrees with its initializer");
    }

    #[test]
    fn ordinary_generic_body_loops_preserve_owned_reachable_exits_without_producer_demand() {
        for definition in [
            "pure keep(value) { let result = loop { break value }; result }",
            "pure keep(value) { let result = loop { let inner = loop { break 1 }; let _ = inner; break value }; result }",
            "pure keep(value) { let result = loop { break value; break }; result }",
        ] {
            let program = prepare(definition);
            assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Absent);
        }
    }
    #[test]
    fn generic_known_tag_predicates_authenticate_physical_families() {
        let mut program = prepare("enum Block {\nPara(Str),\nStop,\n}\nenum Other {\nOtherPara(Str),\nOtherStop,\n}\npure selected(value: Block, marker) -> Bool { let _ = marker; value is Para(_) }\npure other(value: Other, marker) -> Bool { let _ = marker; value is OtherPara(_) }\n");
        program.store.in_place.take();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (block_name, other_name) = program.symbol_owner().with_current(|| (Name::intern("Block"), Name::intern("Other")));
        let mut selected = None;
        let mut foreign = None;
        for pattern in 0..program.store.patterns.len() {
            if let schema::PatternView::TagTest { type_name, .. } | schema::PatternView::Tag { type_name, .. } = decoder.checked_pattern_view(pattern as u32).unwrap() {
                if type_name == block_name { selected = Some(pattern); }
                if type_name == other_name { foreign = Some(pattern); }
            }
        }
        let selected = selected.expect("the generic Block predicate retains its physical tag pattern");
        let foreign = foreign.expect("the generic Other predicate retains its physical tag pattern");
        assert_eq!(program.store.patterns[selected], program.store.patterns[foreign]);
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        changed.store.pattern_data[selected] = program.store.pattern_data[foreign];
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "tag pattern disagrees with its checked subject type");
    }

    #[test]
    fn ordinary_generic_body_patterns_authenticate_the_actual_subject() {
        let program = prepare("pure choose(flag: Bool, value) { let _ = match 1 { 1 => value; else => value }; match flag { true => value; false => value } }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut boolean = None;
        let mut integer = None;
        for pattern in 0..program.store.patterns.len() {
            if let schema::PatternView::Literal(value) = decoder.checked_pattern_view(pattern as u32).unwrap() {
                match value.materialize().unwrap() {
                    crate::runtime::eval::LoweredValue::Bool(true) => boolean = Some(pattern),
                    crate::runtime::eval::LoweredValue::Int(1) => integer = Some(pattern),
                    _ => {}
                }
            }
        }
        let mut changed = program.clone();
        changed.store.pattern_data[boolean.unwrap()] = program.store.pattern_data[integer.unwrap()];
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic literal pattern disagrees with its subject");
    }

    #[test]
    fn generic_literal_patterns_match_the_payload_of_an_optional_subject() {
        let program = prepare("pure choose(value, name: Str?) -> Int { let _ = match 1 { 1 => 0; else => 0 }; let _ = value; match name { \"a\" => 1; else => 0 } }");
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut text = None;
        let mut integer = None;
        for pattern in 0..program.store.patterns.len() {
            if let schema::PatternView::Literal(value) = decoder.checked_pattern_view(pattern as u32).unwrap() {
                match value.materialize().unwrap() {
                    crate::runtime::eval::LoweredValue::Int(1) => integer = Some(pattern),
                    crate::runtime::eval::LoweredValue::Str(_) => text = Some(pattern),
                    _ => {}
                }
            }
        }
        let mut changed = program.clone();
        changed.store.pattern_data[text.unwrap()] = program.store.pattern_data[integer.unwrap()];
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic literal pattern disagrees with its subject");
    }

    #[test]
    fn generic_union_parameter_members_authenticate_the_native_call_contract() {
        let program = prepare("proc connect_inferred(fd: Int, target, options) [net, process, error] { return linux.connect(fd, target) when options.timeout < 0\n linux.connect(fd, target) }\nproc main() [net, process, error] { let _ = connect_inferred(-1, {family: \"inet\", address: \"127.0.0.1\", port: 9}, {timeout: 1}) }\n");
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "connect_inferred").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { panic!("connect_inferred is generic") };
        let scheme = program.store.scheme(scheme_id).unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let integer = program.store.scheme_types[program.store.scheme_params[parameters.start].ty.index()];
        let union = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        assert_eq!(union.tag, FullSchemeTypeTag::Union);
        let members = union.children.bounds(program.store.scheme_children.len()).unwrap();
        let mut forged = program.clone();
        for member in &program.store.scheme_children[members] {
            let node = &mut forged.store.scheme_types[member.index()];
            assert_eq!(node.tag, FullSchemeTypeTag::Ground);
            node.first = integer.first;
        }
        forged.store.in_place.take();
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_path_conversion_authenticates_its_operand_requirement() {
        let program = prepare("proc path_of(item, flag: Bool) [error] -> Result[Path] { let _ = flag; Ok(item as Path) }\nproc main() [error] { let _ = path_of(\"a\", true)?; let _ = path_of(b\"b\", false)? }\n");
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let operand = 1 << (ValueConversion::PathOperand as u8);
        let parameter = program.store.scheme_type_parameters.iter().position(|parameter| parameter.conversions == operand).expect("the operand carries only the Path source requirement");
        for conversions in [0, 1 << (ValueConversion::Display as u8), 1 << (ValueConversion::ProcessInput as u8)] {
            let mut changed = program.clone();
            changed.store.scheme_type_parameters[parameter].conversions = conversions;
            changed.store.in_place.take();
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic Path conversion operand is not required to be Str or Bytes", "requirement bits {conversions}");
        }
    }

    fn literal_patterns(program: &FullProgram, owner: usize) -> BTreeMap<&'static str, usize> {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut found = BTreeMap::new();
        for pattern in 0..program.store.patterns.len() {
            if let schema::PatternView::Literal(value) = decoder.checked_pattern_view(pattern as u32).unwrap() {
                let name = match value.materialize().unwrap() {
                    crate::runtime::eval::LoweredValue::Null => "null",
                    crate::runtime::eval::LoweredValue::Bool(true) => "bool",
                    crate::runtime::eval::LoweredValue::Int(1) => "int",
                    _ => continue,
                };
                found.insert(name, pattern);
            }
        }
        found
    }

    #[test]
    fn generic_null_patterns_on_an_unresolved_subject_reject_each_other_literal() {
        for source in [
            "pure choose(value) -> Int { let _ = match 1 { 1 => 0; else => 0 }; let _ = match true { true => 0; else => 0 }; match value { null => 0; else => 1 } }",
            "pure choose(value) -> Int { let _ = match 1 { 1 => 0; else => 0 }; let _ = match true { true => 0; else => 0 }; if let x = value { 1 } else { 0 } }",
        ] {
            let program = prepare(source);
            FullVerifier::verify(&program).unwrap();
            let (owner, _) = generic_owner(&program);
            let patterns = literal_patterns(&program, owner);
            for other in ["int", "bool"] {
                let mut changed = program.clone();
                changed.store.pattern_data[patterns["null"]] = program.store.pattern_data[patterns[other]];
                assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic literal pattern has no ground subject", "{source} with {other}");
            }
        }
    }

    #[test]
    fn ordinary_generic_body_match_arms_preserve_the_authentic_result_binder() {
        let program = prepare("pure choose(flag: Bool, value, other) { match flag { true => value; false => value } }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == FullTag::ExprMatch).unwrap();
        let schema::ExprView::MatchExpr { mut arms, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let (_, _, arm) = arms.next().unwrap().unwrap();
        let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(arm.raw() as usize).unwrap() else { panic!("a match arm retains its lexical value block") };
        let statement = body.next().unwrap().unwrap();
        assert!(body.next().is_none());
        let schema::StmtView::Value { value } = decoder.statement_view(statement.raw() as usize).unwrap() else { panic!("the selected arm returns its parameter") };
        assert!(matches!(decoder.expression_view(value.raw() as usize).unwrap(), schema::ExprView::Param(1)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let alternate = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        let mut changed = program.clone();
        let payload = changed.store.data[value.raw() as usize].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [arm.raw(), value.raw()].contains(&fact.instruction) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, alternate.tag);
                node.first = alternate.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic match arm disagrees with its result");
    }

    #[test]
    fn ordinary_generic_body_bare_loop_exits_cannot_claim_an_unrelated_binder() {
        let program = prepare("pure keep(value) { let ignored = loop { break }; value }");
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Absent);
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let instruction = range.clone().find(|instruction| program.store.tags[*instruction] == FullTag::ExprLoop).unwrap();
        let (declaration, slot) = range.clone().find_map(|statement| match decoder.statement_view(statement) {
            Ok(schema::StmtView::Let { slot, value, annotation: None }) if value.raw() as usize == instruction => Some((statement, slot)),
            _ => None,
        }).unwrap();
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let claimed = program.store.scheme_types[program.store.scheme_params[parameters.start].ty.index()];
        let mut changed = program.clone();
        for fact in &changed.store.scheme_body_facts {
            if [instruction, declaration, read].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.children.len, 0);
                *node = claimed;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic value loop has a bare exit incompatible with its result");
    }

    #[test]
    fn ordinary_generic_body_proof_work_is_bounded_for_wide_sibling_scopes() {
        for width in [256, 512] {
            let mut source = String::from("pure keep(value) {\n");
            for index in 0..width { source.push_str(&format!("let outer{index} = value\n")); }
            for _ in 0..width { source.push_str("{ let copy = value; let _ = copy }\n"); }
            source.push_str("value\n}\n");
            prepare(&source);
        }
    }

    #[test]
    fn ordinary_generic_body_nested_reads_cannot_see_future_parent_declarations() {
        let program = prepare("pure keep(value) { { let copy = value; let _ = copy }; let later = value; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let function = program.store.functions[owner];
        let block = &program.store.blocks[IrBlockId::from_raw(function.body).unwrap().index()];
        let statements = program.store.payload(block.instructions).unwrap();
        let later = statements.iter().skip(1).rev().find_map(|statement| match decoder.statement_view(*statement as usize) {
            Ok(schema::StmtView::Let { slot, .. }) => Some(slot),
            _ => None,
        }).unwrap();
        let schema::StmtView::Expr { value, .. } = decoder.statement_view(statements[1] as usize).unwrap() else { panic!("the first statement owns the nested scope") };
        let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(value.raw() as usize).unwrap() else { unreachable!() };
        let declaration = body.next().unwrap().unwrap();
        let schema::StmtView::Let { value, .. } = decoder.statement_view(declaration.raw() as usize).unwrap() else { unreachable!() };
        assert!(matches!(decoder.expression_view(value.raw() as usize).unwrap(), schema::ExprView::Param(0)));
        let mut changed = program.clone();
        let payload = changed.store.data[value.raw() as usize].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = later as u32;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body reads an uninitialized slot");
    }

    #[test]
    fn ordinary_generic_body_compound_producers_cannot_invent_unsigned_validation() {
        let program = prepare("pure keep(value, unsigned: UInt, signed: Int) { let _ = loop { break unsigned }; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == FullTag::ExprLoop).unwrap();
        let schema::ExprView::Loop { body, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let statements = body.map(|statement| statement.unwrap().raw() as usize).collect::<Vec<_>>();
        let value = statements.iter().find_map(|statement| match decoder.statement_view(*statement) {
            Ok(schema::StmtView::BreakValue { value }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let schema::ExprView::Param(slot) = decoder.expression_view(value).unwrap() else { unreachable!() };
        let (declaration, initializer) = statements.iter().find_map(|statement| match decoder.statement_view(*statement) {
            Ok(schema::StmtView::Let { slot: actual, value, annotation: None }) if actual == slot => Some((*statement, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let signed = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, value].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, signed.tag);
                node.first = signed.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic value loop break disagrees with its result");
    }

    #[test]
    fn ordinary_generic_aggregate_binary_cannot_invent_unsigned_items() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(value, unsigned: List[UInt], signed: List[Int]) { let _ = unsigned + unsigned; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let right = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Binary { right, .. }) => Some(right.raw() as usize),
            _ => None,
        }).unwrap();
        let schema::ExprView::Param(slot) = decoder.expression_view(right).unwrap() else { unreachable!() };
        let (declaration, initializer) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let signed = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        let signed_item = program.store.scheme_types[SchemeTypeId::from_raw(signed.first).unwrap().index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, right].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, signed.tag);
                let item = SchemeTypeId::from_raw(node.first).unwrap();
                let item = &mut changed.store.scheme_types[item.index()];
                assert_eq!(item.tag, signed_item.tag);
                item.first = signed_item.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic binary operands disagree with the operation");
    }

    #[test]
    fn ordinary_generic_aggregate_validated_projections_preserve_base_contracts() {
        for operation in ["items[0]", "items[0..1]"] {
            prepare(&format!("pure keep(value, items: NonEmpty[Int]) {{ let _ = {operation}; value }}"));
        }
    }

    #[test]
    fn ordinary_generic_aggregate_bounds_authenticate_the_actual_operand() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        for operation in ["[value][index]", "[value][index..]"] {
            let program = prepare(&format!("pure keep(value, index: Int, wrong: Str) {{ {operation} }}"));
            let (owner, scheme) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let operand = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Index { index, .. }) => index.ordinary().map(|index| index.raw() as usize),
                Ok(schema::ExprView::Slice { start: Some(start), .. }) => Some(start.raw() as usize),
                _ => None,
            }).unwrap();
            let schema::ExprView::Param(slot) = decoder.expression_view(operand).unwrap() else { unreachable!() };
            let (declaration, initializer) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
                _ => None,
            }).unwrap();
            assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
            let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
            let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
            let mut changed = program.clone();
            let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
            assert_eq!(payload.len(), 1);
            changed.store.extra[payload.start] = 2;
            for fact in &changed.store.scheme_body_facts {
                if [declaration, initializer, operand].contains(&(fact.instruction as usize)) {
                    let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                    assert_eq!(node.tag, wrong.tag);
                    node.first = wrong.first;
                }
            }
            let message = FullVerifier::verify(&changed).unwrap_err().message.clone();
            assert!(
                matches!(
                    (operation, message.as_str()),
                    ("[value][index]", "generic index operands have no collection contract" | "generic index site disagrees with its sealed operation")
                        | ("[value][index..]", "generic slice bound is not an integer" | "generic slice bound has no Int producer")
                ),
                "{operation}: {message}"
            );
        }
    }

    #[test]
    fn ordinary_generic_aggregate_record_keys_follow_the_actual_initializer() {
        let program = prepare("pure keep(value) { let _ = \"other\"; {item: value, other: 1}[\"item\"] }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let key = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Str("item")))).unwrap();
        let other = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Str("other")))).unwrap();
        let mut changed = program.clone();
        changed.store.data[key] = program.store.data[other];
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic index site disagrees with its sealed operation");
    }



    #[test]
    fn ordinary_generic_guarded_optional_projection_preserves_the_receiver() {
        prepare("pure keep(value, items: List[Int]?) { let _ = items?[0]; value }");
    }


    fn guarded_receiver_source(program: &FullProgram, owner: usize, source: usize) -> (usize, usize, usize) {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::Param(slot) = decoder.expression_view(source).unwrap() else { panic!("guard receiver ANF read") };
        let (declaration, initializer) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        (declaration, initializer, source)
    }

    #[test]
    fn ordinary_generic_guarded_results_authenticate_the_owner_error_family() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("error First = Missing\nerror Second = Missing\npure keep(value, items: Result[List[Int], First], wrong: Result[List[Int], Second]) -> Result[Int, First] { let _ = value; let _ = wrong; Ok(items?[0]) }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let source = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Try { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let (declaration, initializer, read) = guarded_receiver_source(&program, owner, source);
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::Result);
        let error = program.store.scheme_types[SchemeTypeId::from_raw(wrong.second).unwrap().index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, read].contains(&(fact.instruction as usize)) {
                let result = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(result.tag, FullSchemeTypeTag::Result);
                let actual_error = &mut changed.store.scheme_types[SchemeTypeId::from_raw(result.second).unwrap().index()];
                assert_eq!(actual_error.tag, error.tag);
                actual_error.first = error.first;
                actual_error.second = error.second;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic propagated error disagrees with its owner boundary");
    }

    #[test]
    fn ordinary_generic_guarded_receivers_follow_the_actual_nullable_producer() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(value, items: List[Int]?, wrong: List[Str]?) { let _ = wrong; let _ = items?[0]; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let source = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::MatchExpr { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let (declaration, initializer, read) = guarded_receiver_source(&program, owner, source);
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::Optional);
        let list = program.store.scheme_types[SchemeTypeId::from_raw(wrong.first).unwrap().index()];
        assert_eq!(list.tag, FullSchemeTypeTag::List);
        let item = program.store.scheme_types[SchemeTypeId::from_raw(list.first).unwrap().index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, read].contains(&(fact.instruction as usize)) {
                let optional = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(optional.tag, FullSchemeTypeTag::Optional);
                let list = changed.store.scheme_types[SchemeTypeId::from_raw(optional.first).unwrap().index()];
                assert_eq!(list.tag, FullSchemeTypeTag::List);
                let actual = &mut changed.store.scheme_types[SchemeTypeId::from_raw(list.first).unwrap().index()];
                assert_eq!(actual.tag, item.tag);
                actual.first = item.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn ordinary_generic_guarded_present_bindings_require_prior_null_exclusion() {
        let program = prepare("pure keep(value, items: List[Int]?) { let _ = items?[0]; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let matched = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::MatchExpr { .. }))).unwrap();
        let payload = program.store.payload(program.store.data[matched].range()).unwrap();
        let block = IrBlockId::from_raw(payload[1]).unwrap();
        let range = program.store.blocks[block.index()].instructions.bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[range.start], 2);
        assert_eq!(range.len(), 7);
        let mut changed = program.clone();
        for index in 0..3 { changed.store.extra.swap(range.start + 1 + index, range.start + 4 + index); }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }


    #[test]
    fn ordinary_generic_guarded_explicit_matches_preserve_optional_binding_types() {
        prepare("pure keep(value, items: List[Int]?) { let _ = match items { null => items; present => present }; value }");
    }


    #[test]
    fn ordinary_generic_guarded_uint_map_methods_retain_key_validation() {
        prepare("pure keep(marker, items: Map[UInt, Int]?, key: UInt) { let _ = items?.get(key); marker }");
    }


    #[test]
    fn ordinary_generic_guarded_key_requirements_preserve_the_owner_error_family() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("error First = Missing\npure keep(marker, items: Map[UInt, Int]?, key: UInt, wrong: Int) -> Result[Int, First] { let _ = marker; let _ = wrong; let _ = items?.get(key); Ok(7) }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let source = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Require { value, check, .. }) if check.ty.materialize().unwrap() == Type::UInt => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let schema::ExprView::Param(slot) = decoder.expression_view(source).unwrap() else { panic!("unsigned argument ANF read") };
        let (declaration, initializer) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(2)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 3].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::Ground);
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 3;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, source].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, wrong.tag);
                node.first = wrong.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic propagated error disagrees with its owner boundary");
    }


    #[test]
    fn nullable_branch_inference_authenticates_the_actual_nonnull_payload() {
        let program = prepare("pure keep(marker, flag: Bool, number: Int, wrong: Str) { let _ = marker; let _ = wrong; if flag { number } else { null } }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let branch = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::IfExpr { mut branches, .. }) => Some(branches.next().unwrap().unwrap().1.raw() as usize),
            _ => None,
        }).unwrap();
        let schema::ExprView::ValueBlock { body, .. } = decoder.expression_view(branch).unwrap() else { panic!("nonnull branch value block") };
        let statements = body.map(|statement| statement.unwrap().raw() as usize).collect::<Vec<_>>();
        let read = statements.iter().find_map(|instruction| match decoder.statement_view(*instruction).unwrap() {
            schema::StmtView::Value { value } => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(read).unwrap(), schema::ExprView::Param(2)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 3].ty.index()];
        let mut changed = program.clone();
        let payload = changed.store.data[read].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[payload.start] = 3;
        for fact in &changed.store.scheme_body_facts {
            if [branch, read].contains(&(fact.instruction as usize)) {
                let ty = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(ty.tag, wrong.tag);
                ty.first = wrong.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic branch value disagrees with its checked contract");
    }


    #[test]
    fn nullable_branch_inference_preserves_required_optional_tail_contracts() {
        for expression in [
            "if flag { 7 } else { null }",
            "if flag { null } else { 7 }",
            "match flag { true => 7; false => null }",
            "match flag { true => null; false => 7 }",
        ] {
            prepare(&format!("pure keep(marker, flag: Bool) -> Int? {{ let _ = marker; {expression} }}"));
        }
    }

    fn retarget_construction_operand(program: &FullProgram, owner: usize, scheme: FullSchemeId, operand: usize, wrapped: bool) -> FullProgram {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let mut instructions = vec![operand];
        let read = if let schema::ExprView::ValueBlock { body, .. } = decoder.expression_view(operand).unwrap() {
            let statements = body.map(|statement| statement.unwrap().raw() as usize).collect::<Vec<_>>();
            let schema::StmtView::Value { value } = decoder.statement_view(*statements.last().unwrap()).unwrap() else { panic!("the operand retains its value tail") };
            instructions.push(value.raw() as usize);
            value.raw() as usize
        } else { operand };
        let schema::ExprView::Param(slot) = decoder.expression_view(read).unwrap() else { panic!("the constructor reads its bound operand") };
        let (declaration, initializer) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        instructions.extend([declaration, initializer]);
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        let wrong_child = wrapped.then(|| program.store.scheme_types[SchemeTypeId::from_raw(wrong.first).unwrap().index()]);
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if instructions.contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, wrong.tag);
                if let Some(wrong_child) = wrong_child {
                    let child = SchemeTypeId::from_raw(node.first).unwrap();
                    let child = &mut changed.store.scheme_types[child.index()];
                    assert_eq!(child.tag, wrong_child.tag);
                    child.first = wrong_child.first;
                } else { node.first = wrong.first; }
            }
        }
        changed
    }

    #[test]
    fn formatted_native_consumers_require_owned_body_and_display_proofs() {
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let program = prepare(r#"pure foreign(value: Bytes) -> Bytes { value }
proc selected(value, wrong: Bytes) [fs, error] -> Result[Str] {
    let spare: Any = wrong
    let text = f"{value}"
    let file_path = fp"{value}"
    file_path.read_text()
}
"#);
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (formatted, operand) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::PathFmtString { mut parts, .. }) => match parts.next().unwrap().unwrap() {
                super::super::super::decode::FmtPartView::Expr(value, _, _) => Some((instruction, value.raw() as usize)),
                _ => None,
            },
            _ => None,
        }).unwrap();
        let expression_fact = |instruction| program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == instruction && matches!(fact.value, FullSchemeBodyFactValue::Expression(_))).unwrap();
        let output = expression_fact(formatted);
        let child = expression_fact(operand);
        let text = range.clone().find(|instruction| program.store.tags[*instruction] == FullTag::ExprFmtString).unwrap();
        let text_fact = expression_fact(text);
        let bytes_read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let bytes_fact = expression_fact(bytes_read);
        let mut parameters = program.store.schemes[scheme.index()].type_parameters.bounds(program.store.scheme_type_parameters.len()).unwrap();
        let conversion = parameters.find(|parameter| program.store.scheme_type_parameters[*parameter].conversions != 0).unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let foreign_decoder = decoder_for_function(&program.store, foreign).unwrap();
        let foreign_source = program.store.function_instruction_range(foreign).unwrap().find(|instruction| matches!(foreign_decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        for (label, first, second) in [("output", output, text_fact), ("child type", child, bytes_fact)] {
            let mut changed = cold();
            let first_value = changed.store.scheme_body_facts[first].value;
            changed.store.scheme_body_facts[first].value = changed.store.scheme_body_facts[second].value;
            changed.store.scheme_body_facts[second].value = first_value;
            super::super::prepare_tables(&changed.store).unwrap();
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert!(error.message.contains("disagrees with") || error.message.contains("cannot be displayed"), "{label}: {}", error.message);
        }
        let mut missing_child_role = cold();
        missing_child_role.store.scheme_body_facts[child].value = FullSchemeBodyFactValue::Tail(program.store.scheme_body_facts[child].ty().unwrap());
        assert_eq!(FullVerifier::verify(&missing_child_role).unwrap_err().message, "generic body fact has an invalid instruction kind");
        let mut unbounded = cold();
        assert_eq!(unbounded.store.scheme_type_parameters[conversion].conversions, 1);
        unbounded.store.scheme_type_parameters[conversion].conversions = 0;
        assert_eq!(FullVerifier::verify(&unbounded).unwrap_err().message, "generic interpolation producer cannot be displayed");
        let mut wrong_owner = cold();
        wrong_owner.store.scheme_body_facts[child].function = IrFunctionId::new(foreign).unwrap();
        let error = FullVerifier::verify(&wrong_owner).unwrap_err();
        assert_eq!(error.message, "generic body fact has invalid ownership");
        let mut foreign_read = cold();
        let words = foreign_read.store.data[formatted].range().bounds(foreign_read.store.extra.len()).unwrap();
        let parts = IrBlockId::from_raw(foreign_read.store.extra[words.start]).unwrap();
        let words = foreign_read.store.blocks[parts.index()].instructions.bounds(foreign_read.store.extra.len()).unwrap();
        let references = words.filter(|word| foreign_read.store.extra[*word] == operand as u32).collect::<Vec<_>>();
        assert_eq!(references.len(), 1);
        foreign_read.store.extra[references[0]] = foreign_source as u32;
        assert_eq!(FullVerifier::verify(&foreign_read).unwrap_err().message, "full IR instruction belongs to another function");
    }

    #[test]
    fn generic_construction_interpolation_requires_the_actual_display_domain() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        for prefix in ["f", "fp"] {
            let program = prepare(&format!("pure keep(value, text: Str, wrong: Regex) {{ let _ = {prefix}\"{{text}}\"; value }}"));
            let (owner, scheme) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let operand = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::FmtString(mut parts)) | Ok(schema::ExprView::PathFmtString { mut parts, .. }) => match parts.next().unwrap().unwrap() {
                    super::super::super::decode::FmtPartView::Expr(value, _, _) => Some(value.raw() as usize),
                    _ => None,
                },
                _ => None,
            }).unwrap();
            let changed = retarget_construction_operand(&program, owner, scheme, operand, false);
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic interpolation producer cannot be displayed");
        }
    }

    #[test]
    fn generic_construction_splices_preserve_the_actual_payload_domain() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        prepare("pure keep(value, items: NonEmpty[Int]) { let _ = [@items]; value }");
        let program = prepare("pure keep(value, items: List[Int], wrong: List[Str]) { let _ = [@items, 1]; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let operand = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListBuild(mut entries)) => { let (splice, value, _) = entries.next().unwrap().unwrap(); assert!(splice); Some(value.raw() as usize) }
            _ => None,
        }).unwrap();
        let changed = retarget_construction_operand(&program, owner, scheme, operand, true);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic list splice disagrees with its item contract");

        let program = prepare("pure keep(value, unsigned: UInt) { let _ = set.from([-1, 2]); value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let method = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { name: "to_set", .. }))).unwrap();
        let (declaration, slot) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if value.raw() as usize == method => Some((instruction, slot)),
            _ => None,
        }).unwrap();
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let unsigned = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        let mut changed = program.clone();
        for fact in &changed.store.scheme_body_facts {
            if [method, declaration, read].contains(&(fact.instruction as usize)) {
                let node = changed.store.scheme_types[fact.ty().unwrap().index()];
                let child = SchemeTypeId::from_raw(node.first).unwrap();
                let child = &mut changed.store.scheme_types[child.index()];
                assert_eq!(child.tag, unsigned.tag);
                child.first = unsigned.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic host method disagrees with its selected registry signature");
    }

    #[test]
    fn generic_construction_maps_require_the_actual_key_domain() {
        let program = prepare("pure keep(value, key: Int, wrong: Str) { let _ = {[key]: value}; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let operand = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::MapLiteral(mut entries)) => Some(entries.next().unwrap().unwrap().0.unwrap().raw() as usize),
            _ => None,
        }).unwrap();
        let changed = retarget_construction_operand(&program, owner, scheme, operand, false);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic map entry disagrees with its checked domain");
    }

    #[test]
    fn generic_construction_record_spreads_prove_actual_fields() {
        let program = prepare("pure keep(value) { let _ = {other: 1}; {...{item: value}} }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (block, record) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Record(mut entries)) => match entries.next().unwrap().unwrap() {
                super::super::super::decode::RecordEntryView::Field(name, _) if name.as_str().as_str() == "item" => Some((entries.block_identity_for_test(), instruction)),
                _ => None,
            },
            _ => None,
        }).unwrap();
        let payload = program.store.blocks[block.index()].instructions.bounds(program.store.extra.len()).unwrap();
        let mut changed = program.clone();
        assert_eq!(changed.store.extra[payload.start], 1);
        assert_eq!(changed.store.extra[payload.start + 1], 0);
        changed.store.extra[payload.start + 2] = program.symbol_owner().with_current(|| Name::intern("other").symbol().raw());
        let (declaration, slot) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if value.raw() as usize == record => Some((instruction, slot)),
            _ => None,
        }).unwrap();
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let other = program.store.scheme_fields.iter().find(|field| program.store.string(field.name).unwrap() == "other").unwrap().name;
        for fact in &changed.store.scheme_body_facts {
            if [record, declaration, read].contains(&(fact.instruction as usize)) {
                let node = changed.store.scheme_types[fact.ty().unwrap().index()];
                let fields = node.children.bounds(changed.store.scheme_fields.len()).unwrap();
                assert_eq!(fields.len(), 1);
                assert_eq!(changed.store.string(changed.store.scheme_fields[fields.start].name).unwrap(), "item");
                changed.store.scheme_fields[fields.start].name = other;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    fn record_operand_binding(program: &FullProgram, owner: usize, read: usize) -> (usize, usize) {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::Param(slot) = decoder.expression_view(read).unwrap() else { panic!("the operation reads an ANF binding") };
        program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot: actual, value, .. }) if actual == slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap()
    }

    fn retarget_record_operand(program: &FullProgram, owner: usize, scheme: FullSchemeId, read: usize, from: usize, to: usize) -> FullProgram {
        let (declaration, initializer) = record_operand_binding(program, owner, read);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(slot) if slot == from));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let actual = program.store.scheme_types[program.store.scheme_params[parameters.start + to].ty.index()];
        assert_eq!(actual.children.len, 0);
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = to as u32;
        for fact in &changed.store.scheme_body_facts {
            if [read, declaration, initializer].contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, actual.tag);
                assert_eq!(node.children.len, 0);
                node.first = actual.first;
            }
        }
        changed
    }

    #[test]
    fn generic_record_forms_shorthand_authenticates_binding_and_scope() {
        let program = prepare("pure copy(value, other) { {value} }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let read = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Record(mut entries)) => match entries.next().unwrap().unwrap() { super::super::super::decode::RecordEntryView::Field(_, value) => Some(value.raw() as usize), _ => None },
            _ => None,
        }).unwrap();
        let changed = retarget_record_operand(&program, owner, scheme, read, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");

        let program = prepare("pure copy(value) { let item = value; { let item = 1; let _ = {item} }; {item} }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let inner = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Int(1))) => Some(slot),
            _ => None,
        }).unwrap();
        let read = range.filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Record(mut entries)) => match entries.next().unwrap().unwrap() { super::super::super::decode::RecordEntryView::Field(_, value) => Some(value.raw() as usize), _ => None },
            _ => None,
        }).last().unwrap();
        let (_, initializer) = record_operand_binding(&program, owner, read);
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = inner as u32;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body reads an uninitialized slot");

        let program = prepare("pure keep(value, items: Set[Int], wrong: Set[Str]) { let stored: Set[Int] = items; let other: Set[Str] = wrong; let _ = stored; let _ = other; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let input = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::CheckedValue { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let changed = retarget_construction_operand(&program, owner, scheme, input, true);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic checked value is not a complete storage contract");
        let range = program.store.function_instruction_range(owner).unwrap();
        let (check_instruction, other_check, expected) = {
            let mut checks = range.clone().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::CheckedValue { check: ValueCheckView::Ground(check), .. }) => Some((instruction, check.ty.id)),
                _ => None,
            });
            let (first, _) = checks.next().unwrap();
            let (second, expected) = checks.next().unwrap();
            assert!(checks.next().is_none());
            (first, second, expected)
        };
        let mut output = BTreeSet::from([check_instruction]);
        let mut slots = BTreeSet::new();
        loop {
            let previous = output.len();
            for instruction in range.clone() {
                match decoder.statement_view(instruction) {
                    Ok(schema::StmtView::Let { slot, value, .. }) if output.contains(&(value.raw() as usize)) => { output.insert(instruction); slots.insert(slot); }
                    _ => {}
                }
                if matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(slot)) if slots.contains(&slot)) { output.insert(instruction); }
            }
            if previous == output.len() { break; }
        }
        let mut target = program.clone();
        let payload = target.store.data[check_instruction].range().bounds(target.store.extra.len()).unwrap();
        let other_payload = target.store.data[other_check].range().bounds(target.store.extra.len()).unwrap();
        target.store.extra[payload.start + 2] = expected.raw();
        target.store.extra[payload.start + 3] = program.store.extra[other_payload.start + 3];
        for instruction in range.clone().filter(|instruction| output.contains(instruction)) {
            if let Ok(schema::StmtView::Let { slot, annotation: Some(_), .. }) = decoder.statement_view(instruction) {
                let payload = target.store.data[instruction].range().bounds(target.store.extra.len()).unwrap();
                assert_eq!(target.store.extra[payload.start + 2], 1);
                target.store.extra[payload.start + 3] = expected.raw();
                let facts = target.store.functions[owner].slot_type_facts.bounds(target.store.slot_type_facts.len()).unwrap();
                if target.store.slot_type_facts[facts.start + slot] != IR_NONE { target.store.slot_type_facts[facts.start + slot] = expected.raw(); }
            }
        }
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let expected_item = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()].first;
        let expected_item = program.store.scheme_types[SchemeTypeId::from_raw(expected_item).unwrap().index()];
        for fact in &target.store.scheme_body_facts {
            if output.contains(&(fact.instruction as usize)) {
                let node = target.store.scheme_types[fact.ty().unwrap().index()];
                match node.tag {
                    FullSchemeTypeTag::Ground => target.store.scheme_types[fact.ty().unwrap().index()].first = expected.raw(),
                    FullSchemeTypeTag::Set => {
                        let child = SchemeTypeId::from_raw(node.first).unwrap();
                        let item = &mut target.store.scheme_types[child.index()];
                        assert_eq!(item.tag, expected_item.tag);
                        item.first = expected_item.first;
                    }
                    _ => panic!("unexpected checked Set output type"),
                }
            }
        }
        assert_eq!(FullVerifier::verify(&target).unwrap_err().message, "generic checked value is not a complete storage contract");

    }

    #[test]
    fn generic_record_forms_updates_authenticate_paths_and_replacements() {
        let program = prepare("type Inner = {left: Int, right: Int}\ntype Row = {nested: Inner}\npure keep(value, row: Row, replacement: Int, wrong: Str) { let _ = {...row, nested.left: replacement, nested.right: replacement}; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (first, second, read) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::RecordUpdate { mut updates, .. }) => {
                let (first, value, _) = updates.next().unwrap().unwrap();
                let (second, _, _) = updates.next().unwrap().unwrap();
                Some((first.block_identity_for_test(), second.block_identity_for_test(), value.raw() as usize))
            }
            _ => None,
        }).unwrap();
        let first = program.store.blocks[first.index()].instructions.bounds(program.store.extra.len()).unwrap();
        let second = program.store.blocks[second.index()].instructions.bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[first.start], 2);
        assert_eq!(program.store.extra[second.start], 2);
        let mut overlap = program.clone();
        overlap.store.extra[second.start + 2] = overlap.store.extra[first.start + 2];
        assert_eq!(FullVerifier::verify(&overlap).unwrap_err().message, "record update paths must be nonempty and disjoint");
        let mut missing = program.clone();
        missing.store.extra[first.start + 2] = program.symbol_owner().with_current(|| Name::intern("wrong").symbol().raw());
        assert_eq!(FullVerifier::verify(&missing).unwrap_err().message, "generic record update target has no checked field");
        let changed = retarget_record_operand(&program, owner, scheme, read, 2, 3);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic record update replacement disagrees with its field");
    }

    fn record_field_type(store: &FullStore, ty: SchemeTypeId, name: &str) -> SchemeTypeId {
        let node = store.scheme_types[ty.index()];
        let range = node.children.bounds(store.scheme_fields.len()).unwrap();
        store.scheme_fields[range].iter().find(|field| store.string(field.name).unwrap() == name).unwrap().ty
    }

    #[test]
    fn generic_record_forms_updates_preserve_unsigned_guarantees_and_work_bounds() {
        let program = prepare("type SignedInner = {count: Int}\ntype UnsignedInner = {count: UInt}\ntype Signed = {nested: SignedInner}\ntype Unsigned = {nested: UnsignedInner}\npure keep(value, row: Signed, unsigned: Unsigned, replacement: Int) { let _ = {...row, nested.count: replacement}; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let read = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::RecordUpdate { base, .. }) => Some(base.raw() as usize),
            _ => None,
        }).unwrap();
        let (declaration, initializer) = record_operand_binding(&program, owner, read);
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let actual = program.store.scheme_params[parameters.start + 2].ty;
        let unsigned = record_field_type(&program.store, record_field_type(&program.store, actual, "nested"), "count");
        let unsigned = program.store.scheme_types[unsigned.index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [read, declaration, initializer].contains(&(fact.instruction as usize)) {
                let leaf = record_field_type(&changed.store, record_field_type(&changed.store, fact.ty().unwrap(), "nested"), "count");
                let node = &mut changed.store.scheme_types[leaf.index()];
                assert_eq!(node.tag, unsigned.tag);
                node.first = unsigned.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic record update replacement disagrees with its field");
        for width in [256, 512] {
            let fields = (0..width).map(|index| format!("f{index}: Int")).collect::<Vec<_>>().join(",");
            let updates = (0..width).map(|index| format!("nested.f{index}: 0")).collect::<Vec<_>>().join(",");
            prepare(&format!("type Inner = {{{fields}}}\ntype Row = {{nested: Inner}}\npure keep(value, row: Row) {{ let _ = {{...row, {updates}}}; value }}"));
        }
    }

    #[test]
    fn generic_operators_logical_contracts_reject_conflicting_operands_and_results() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(value, flag: Bool, wrong: Int) { let _ = flag and flag; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (binary, right) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::And, right, .. }) => Some((instruction, right.raw() as usize)),
            _ => None,
        }).unwrap();
        let changed = retarget_construction_operand(&program, owner, scheme, right, false);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic logical operand has no Boolean contract");
        let mut operation = program.clone();
        let payload = operation.store.data[binary].range().bounds(operation.store.extra.len()).unwrap();
        let selected = operation.store.extra[payload.start] as usize;
        operation.store.binary_ops[selected] = crate::syntax::node::BinaryOp::Add;
        assert_eq!(FullVerifier::verify(&operation).unwrap_err().message, "generic binary operands disagree with the operation");
        let mut output = BTreeSet::from([binary]);
        let mut slots = BTreeSet::new();
        loop {
            let previous = output.len();
            for instruction in range.clone() {
                if let Ok(schema::StmtView::Let { slot, value, .. }) = decoder.statement_view(instruction)
                    && output.contains(&(value.raw() as usize))
                { output.insert(instruction); slots.insert(slot); }
                if matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(slot)) if slots.contains(&slot)) { output.insert(instruction); }
            }
            if output.len() == previous { break; }
        }
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let flag = program.store.scheme_params[parameters.start + 1].ty;
        let integer = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()].first;
        let mut result = program.clone();
        for fact in &result.store.scheme_body_facts {
            if output.contains(&(fact.instruction as usize)) {
                assert_ne!(fact.ty().unwrap(), flag);
                let node = &mut result.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, FullSchemeTypeTag::Ground);
                node.first = integer;
            }
        }
        let facts = result.store.functions[owner].slot_type_facts.bounds(result.store.slot_type_facts.len()).unwrap();
        for slot in slots {
            if result.store.slot_type_facts[facts.start + slot] != IR_NONE { result.store.slot_type_facts[facts.start + slot] = integer; }
        }
        assert_eq!(result.store.scheme_types[flag.index()], program.store.scheme_types[flag.index()]);
        assert_eq!(FullVerifier::verify(&result).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_membership_key_checks_authenticate_physical_sites_and_owners() {
        let program = prepare("pure has(item, container, other, other_container) { let first = item in container; let second = other not in other_container; [first, second] }\npure unrelated(value) { value }\nlet unsigned: Map[UInt, Int] = {[1]: 7}\nlet selected = has(1, unsigned, \"word\", [\"word\"])");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "has").unwrap();
        let other_owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "unrelated").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let sites = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Binary { left, right, .. }) => {
                let schema::ExprView::CheckedValue { value, check: ValueCheckView::MembershipKey(ordinal), .. } = decoder.expression_view(left.raw() as usize).unwrap() else { panic!("membership owns its physical key check") };
                Some((instruction, left.raw() as usize, value.raw() as usize, right.raw() as usize, ordinal))
            }
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(sites.len(), 2);
        let (binary, check, value, _, ordinal) = sites[0];
        assert_ne!(ordinal, sites[1].4);
        let binary_payload = program.store.data[binary].range().bounds(program.store.extra.len()).unwrap();
        let check_payload = program.store.data[check].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[binary_payload.start + 1], check as u32);
        assert_eq!(program.store.extra[check_payload.start], value as u32);
        assert_eq!(program.store.extra[check_payload.start + 1], 3);
        assert_eq!(program.store.extra[check_payload.start + 2], ordinal);
        let cold = || { let mut changed = program.clone(); changed.store.in_place.take(); changed };
        let mut missing = cold();
        let int = (0..program.store.semantic.type_count()).map(|index| super::super::super::TypeId::new(index).unwrap())
            .find(|id| program.store.semantic.to_type(*id).unwrap() == Type::Int).unwrap();
        let mut payload = vec![value as u32, 0, int.raw(), program.store.functions[owner].name, 0];
        payload.extend_from_slice(&program.store.extra[check_payload.start + 3..check_payload.end]);
        let start = missing.store.extra.len() as u32;
        missing.store.extra.extend_from_slice(&payload);
        missing.store.data[check] = crate::runtime::eval::indexed::IrData::new(start, payload.len() as u32);
        assert!(matches!(decoder_for_function(&missing.store, owner).unwrap().expression_view(check).unwrap(), schema::ExprView::CheckedValue { check: ValueCheckView::Ground(_), .. }));
        let error = FullVerifier::verify(&missing).expect_err("a membership cannot omit its operation check");
        assert!(error.message.contains("selected key check"), "{error:?}");
        let mut wrong_guard = cold();
        let binding = wrong_guard.store.call_operation_bindings.iter_mut().find(|binding| matches!(binding, crate::sema::schemes::SealedOperationBinding::Selected(crate::sema::sealed_operation::SealedOperationSignature::Membership(crate::sema::sealed_operation::MembershipDomain::UnsignedMap)))).expect("the actual UInt map call selects its unsigned domain");
        *binding = crate::sema::schemes::SealedOperationBinding::Selected(crate::sema::sealed_operation::SealedOperationSignature::Membership(crate::sema::sealed_operation::MembershipDomain::Map));
        assert!(FullVerifier::verify(&wrong_guard).is_err());
        let mut wrong_ordinal = cold();
        wrong_ordinal.store.extra[check_payload.start + 2] = sites[1].4;
        assert!(FullVerifier::verify(&wrong_ordinal).unwrap_err().message.contains("differs from its operation"));
        let mut wrong_op = cold();
        wrong_op.store.extra[binary_payload.start] = crate::syntax::node::BinaryOp::Eq as u32;
        assert!(FullVerifier::verify(&wrong_op).is_err());
        let mut wrong_owner = cold();
        let fact = wrong_owner.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == binary && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Operation(_))).unwrap();
        fact.function = super::super::super::IrFunctionId::new(other_owner).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).unwrap_err().message.contains("ownership"));
        let mut wrong_needle = cold();
        let schema::ExprView::Param(original) = decoder.expression_view(value).unwrap() else { panic!("the key retains its actual ANF binding") };
        assert_ne!(original, 2);
        let payload = wrong_needle.store.data[value].range().bounds(wrong_needle.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        wrong_needle.store.extra[payload.start] = 2;
        assert!(FullVerifier::verify(&wrong_needle).is_err());
        let mut moved = cold();
        let second = moved.store.data[sites[1].0].range().bounds(moved.store.extra.len()).unwrap();
        moved.store.extra[binary_payload.start + 1] = sites[1].1 as u32;
        moved.store.extra[second.start + 1] = check as u32;
        assert!(FullVerifier::verify(&moved).is_err());
        let mut duplicate = cold();
        let second = duplicate.store.data[sites[1].0].range().bounds(duplicate.store.extra.len()).unwrap();
        duplicate.store.extra[second.start + 1] = check as u32;
        let fact = duplicate.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == sites[1].0 && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Operation(_))).unwrap();
        fact.value = super::super::super::schemes::FullSchemeBodyFactValue::Operation(ordinal);
        assert!(FullVerifier::verify(&duplicate).is_err());
    }

    #[test]
    fn projected_unsigned_map_keys_require_their_producer_and_guard() {
        let program = prepare("pure read(values: Map[UInt, Str], row) -> Result[Str] { values.get(row.key) }\nlet values: Map[UInt, Str] = {[0]: \"zero\"}\nlet _ = read(values, {key: 0})");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "read").unwrap();
        let super::super::super::FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("read retains its field scheme") };
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (check, source) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::CheckedValue { value, check: ValueCheckView::MapKey(_), .. }) => Some((instruction, value.raw() as usize)),
            _ => None,
        }).unwrap();
        let declaration = range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Let { value, .. }) if value.raw() as usize == check)).unwrap();
        let mut bypass = program.clone();
        bypass.store.in_place.take();
        let words = bypass.store.data[declaration].range().bounds(bypass.store.extra.len()).unwrap();
        assert_eq!(bypass.store.extra[words.start + 1], check as u32);
        bypass.store.extra[words.start + 1] = source as u32;
        assert!(FullVerifier::verify(&bypass).is_err());
        let scheme = program.store.scheme(scheme).unwrap();
        let operations = scheme.operations.bounds(program.store.scheme_operations.len()).unwrap();
        let result = operations.filter_map(|index| match program.store.scheme_operations[index] {
            super::super::super::schemes::FullSealedOperation::Field { result, .. } => Some(result), _ => None,
        }).next().unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let map = program.store.scheme_types[program.store.scheme_params[parameters.start].ty.index()];
        assert_eq!(map.tag, FullSchemeTypeTag::Map);
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.scheme_types[result.index()] = program.store.scheme_types[map.first as usize];
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert!(!error.message.contains("unowned rows"), "{error:?}");
    }

    #[test]
    fn generic_map_key_checks_authenticate_their_operation_and_producer() {
        let program = prepare("pure keyed(values: Map[UInt, Str], key: Int, marker) { let _ = values.get(key); marker }\nlet values: Map[UInt, Str] = {[1]: \"one\"}\nlet selected = keyed(values, 1, \"marker\")");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "keyed").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (check, value, ordinal) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::CheckedValue { value, check: ValueCheckView::MapKey(ordinal), .. }) => Some((instruction, value.raw() as usize, ordinal)),
            _ => None,
        }).unwrap();
        let payload = program.store.data[check].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[payload.start + 2], ordinal);
        let mut wrong_ordinal = program.clone();
        wrong_ordinal.store.in_place.take();
        wrong_ordinal.store.extra[payload.start + 2] = u32::MAX;
        assert!(FullVerifier::verify(&wrong_ordinal).is_err());
        let mut wrong_wrapper = program.clone();
        wrong_wrapper.store.in_place.take();
        let fact = wrong_wrapper.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == check && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Wrapper(_))).unwrap();
        fact.value = super::super::super::schemes::FullSchemeBodyFactValue::Wrapper(u32::MAX);
        assert!(FullVerifier::verify(&wrong_wrapper).is_err());
        let mut wrong_producer = program.clone();
        wrong_producer.store.in_place.take();
        let source = wrong_producer.store.data[value].range().bounds(wrong_producer.store.extra.len()).unwrap();
        assert_eq!(source.len(), 1);
        wrong_producer.store.extra[source.start] = 2;
        assert!(FullVerifier::verify(&wrong_producer).is_err());
    }

    #[test]
    fn retained_method_key_authenticates_its_physical_check() {
        let mut program = prepare("pure keyed(values, key: Int, wrong: Str) { let _ = wrong; let _ = values.get(key); \"one\" }\nlet values: Map[UInt, Str] = {[1]: \"one\"}\nlet selected = keyed(values, 1, \"wrong\")");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "keyed").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let method = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Method { name: "get", .. }))).unwrap();
        let schema::ExprView::Method { mut args, .. } = decoder.expression_view(method).unwrap() else { unreachable!() };
        let block = args.block_identity_for_test();
        let check = args.next().unwrap().unwrap().raw() as usize;
        let schema::ExprView::CheckedValue { value, check: ValueCheckView::MapKey(ordinal), .. } = decoder.expression_view(check).unwrap() else { panic!("retained method key must consume its check") };
        let source = value.raw() as usize;
        let arguments = program.store.blocks[block.index()].instructions.bounds(program.store.extra.len()).unwrap();
        let mut bypass = program.clone();
        bypass.store.extra[arguments.start + 1] = source as u32;
        assert!(FullVerifier::verify(&bypass).is_err());
        let mut wrong_operation = program.clone();
        let check_payload = program.store.data[check].range().bounds(program.store.extra.len()).unwrap();
        wrong_operation.store.extra[check_payload.start + 2] = u32::MAX;
        assert!(FullVerifier::verify(&wrong_operation).is_err());
        let mut wrong_owner = program.clone();
        let fact = wrong_owner.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == check && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Operation(_))).unwrap();
        fact.function = super::super::super::IrFunctionId::new(owner + 1).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
        let mut wrong_producer = program.clone();
        let source_payload = program.store.data[source].range().bounds(program.store.extra.len()).unwrap();
        wrong_producer.store.extra[source_payload.start] = 2;
        assert!(FullVerifier::verify(&wrong_producer).is_err());
        assert_ne!(ordinal, u32::MAX);
    }

    #[test]
    fn generic_operators_membership_and_sets_preserve_actual_domains() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure keep(value, other) { let _ = value in [value]; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let left = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::In, left, .. }) => Some(left.raw() as usize),
            _ => None,
        }).unwrap();
        let changed = retarget_record_operand(&program, owner, scheme, left, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic membership operands have incompatible domains");
        for operator in ["|", "&", "-"] {
            let program = prepare(&format!("pure keep(value, items: Set[UInt], wrong: Set[Int]) {{ let _ = items {operator} items; value }}"));
            let (owner, scheme) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let right = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Binary { right, .. }) => Some(right.raw() as usize),
                _ => None,
            }).unwrap();
            let changed = retarget_construction_operand(&program, owner, scheme, right, true);
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic set operands have incompatible domains");
        }
    }

    fn retarget_comprehension_operand(program: &FullProgram, owner: usize, scheme: FullSchemeId, root: usize, from: usize, to: usize) -> FullProgram {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let actual = program.store.scheme_types[program.store.scheme_params[parameters.start + to].ty.index()];
        let mut actual = actual;
        while actual.tag == FullSchemeTypeTag::List {
            actual = program.store.scheme_types[SchemeTypeId::from_raw(actual.first).unwrap().index()];
        }
        let mut pending = vec![root];
        let mut instructions = BTreeSet::new();
        let mut leaves = Vec::new();
        while let Some(instruction) = pending.pop() {
            if !instructions.insert(instruction) { continue; }
            match decoder.expression_view(instruction).unwrap() {
                schema::ExprView::ValueBlock { mut body, .. } => {
                    for statement in &mut body {
                        let statement = statement.unwrap().raw() as usize;
                        instructions.insert(statement);
                        match decoder.statement_view(statement).unwrap() {
                            schema::StmtView::Let { value, .. } | schema::StmtView::Value { value } => pending.push(value.raw() as usize),
                            _ => panic!("the fixture operand contains only its ANF bindings and terminal value"),
                        }
                    }
                }
                schema::ExprView::List(mut items) => { for item in &mut items { pending.push(item.unwrap().raw() as usize); } }
                schema::ExprView::Param(slot) => { if slot == from { leaves.push(instruction); } }
                _ => panic!("the fixture operand derives its domain from one header parameter"),
            }
        }
        assert_eq!(leaves.len(), 1);
        let mut changed = program.clone();
        let words = changed.store.data[leaves[0]].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = to as u32;
        let mut changed_types = BTreeSet::new();
        for fact in &program.store.scheme_body_facts {
            if !instructions.contains(&(fact.instruction as usize)) { continue; }
            let mut pending = vec![fact.ty().unwrap()];
            while let Some(ty) = pending.pop() {
                if !changed_types.insert(ty) { continue; }
                let node = &mut changed.store.scheme_types[ty.index()];
                match node.tag {
                    FullSchemeTypeTag::List => pending.push(SchemeTypeId::from_raw(node.first).unwrap()),
                    FullSchemeTypeTag::Parameter | FullSchemeTypeTag::Ground => {
                        assert_eq!(node.tag, actual.tag);
                        node.first = actual.first;
                    }
                    _ => panic!("the coordinated fixture has only scalar and list domains"),
                }
            }
        }
        for parameter in &program.store.scheme_params[parameters] {
            assert_eq!(program.store.scheme_types[parameter.ty.index()], changed.store.scheme_types[parameter.ty.index()]);
        }
        changed
    }

    #[test]
    fn generic_assignment_writers_require_mutable_lexical_owners() {
        let program = prepare("pure keep(value) { var row = {item: value}; let frozen = row; row.item = value; row.item }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut range = program.store.function_instruction_range(owner).unwrap();
        let (assignment, root) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::AssignPath { slot, .. }) => Some((instruction, slot)), _ => None }).unwrap();
        let frozen = range.find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Param(source)) if source == root) => Some(slot),
            _ => None,
        }).unwrap();
        let mut changed = program.clone();
        let words = changed.store.data[assignment].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = frozen as u32;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment does not target a mutable declaration");
        let program = prepare("pure keep(value) { {var inner = value; inner = value}; var outer = value; outer = value; outer }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let facts = program.store.schemes[scheme.index()].body_facts.bounds(program.store.scheme_body_facts.len()).unwrap();
        let locals = program.store.scheme_body_facts[facts].iter().filter(|fact| fact.kind() == FullSchemeBodyFactKind::LocalMutable).map(|fact| match decoder.statement_view(fact.instruction as usize).unwrap() { schema::StmtView::Let { slot, .. } => slot, _ => panic!("the mutable locals have simple declarations") }).collect::<Vec<_>>();
        assert_eq!(locals.len(), 2);
        let assignment = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { slot, .. } | schema::StmtView::AssignPath { slot, .. }) if slot == locals[1])).unwrap();
        let mut changed = program.clone();
        let words = changed.store.data[assignment].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = locals[0] as u32;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment does not target a mutable declaration");
    }

    #[test]
    fn generic_root_writes_authenticate_storage_and_replacement() {
        let program = prepare("pure replace(value, spare) { var copy = value; copy = spare; copy }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (instruction, path, value) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::AssignPath { path, value, .. }) => Some((instruction, path.block_identity_for_test(), value.raw() as usize)), _ => None,
        }).unwrap();
        let words = program.store.blocks[path.index()].instructions.bounds(program.store.extra.len()).unwrap();
        assert_eq!(&program.store.extra[words.start..words.start + 2], &[1, 4]);
        let mut missing = program.clone();
        missing.store.extra[words.start + 2] = u32::MAX;
        assert!(FullVerifier::verify(&missing).is_err());
        let mut immutable = program.clone();
        let statement = immutable.store.data[instruction].range().bounds(immutable.store.extra.len()).unwrap();
        immutable.store.extra[statement.start] = 0;
        assert_eq!(FullVerifier::verify(&immutable).unwrap_err().message, "generic assignment does not target a mutable declaration");
        let changed = retarget_comprehension_operand(&program, owner, scheme, value, 1, 0);
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn a_wider_record_binder_needs_a_store_and_cannot_narrow_below_it() {
        let program = prepare(r#"
type Entry = {name: Str, link: Str?}
type Present = {name: Str, link: Str}
proc rewrite(parent) -> Bool {
  var previous = parent
  let fresh: Entry = {name: "x", link: null}
  previous = fresh
  previous.name == "x"
}
pure keep(value) { value }
let narrowed: Present = {name: "a", link: "b"}
let kept = keep(narrowed)
let rewritten = rewrite(narrowed)
"#);
        let function = |name: &str| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let (rewrite, keep) = (function("rewrite"), function("keep"));
        let FullCallableContract::Scheme(scheme) = program.store.functions[rewrite].contract else { panic!("rewrite has a generic contract") };
        let scheme = program.store.scheme(scheme).unwrap();
        let stored = scheme.operations.bounds(program.store.scheme_operations.len()).unwrap().find_map(|index| match program.store.scheme_operations[index] {
            super::super::super::schemes::FullSealedOperation::StoreValue { storage, .. } => Some(program.store.scheme_types[storage.index()].first),
            _ => None,
        }).unwrap();
        let claimed = |function: usize, binder: Option<u32>| {
            let call = program.store.call_instantiations.iter().find(|instance| program.store.checked_call_targets.iter().any(|site| site.instruction == instance.instruction && site.function.index() == function)).unwrap();
            let mut arguments = call.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
            arguments.find(|&index| binder.is_none_or(|binder| program.store.call_type_arguments[index].binder == binder)).unwrap()
        };
        let (rewrite_argument, keep_argument) = (claimed(rewrite, Some(stored)), claimed(keep, None));
        let (wider, narrowed) = (program.store.call_type_arguments[rewrite_argument].ty, program.store.call_type_arguments[keep_argument].ty);
        assert_ne!(program.store.scheme_types[wider.index()].first, program.store.scheme_types[narrowed.index()].first);
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.scheme_types[wider.index()].first = program.store.scheme_types[narrowed.index()].first;
        assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "sealed storage replacement disagrees with its destination");
        let mut unjustified = program.clone();
        unjustified.store.in_place.take();
        unjustified.store.scheme_types[narrowed.index()].first = program.store.scheme_types[wider.index()].first;
        assert_eq!(FullVerifier::verify(&unjustified).unwrap_err().message, "generic type binder disagrees with the checked argument");
    }

    #[test]
    fn a_null_seeded_local_proves_its_optional_payload_only_under_a_null_test() {
        let mut program = prepare(r#"
pure same(left, right) -> Bool { left == right }
pure label(name) -> Str {
  var wanted = null
  wanted = name
  if wanted != null { f"<{wanted}>" } else { "none" }
}
"#);
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "label").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let comparison = range.clone().find(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Ne, .. }))
        }).expect("the null test survives lowering");
        let comparison_words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Eq).unwrap();
        let mut flipped = program.clone();
        flipped.store.extra[comparison_words.start] = equal as u32;
        let error = FullVerifier::verify(&flipped).expect_err("the absent branch cannot read the payload");
        assert_eq!(error.message, "generic body expression disagrees with its checked type", "{error:?}");
        let null = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Null))).expect("the seed is a null literal");
        let optional = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == null && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let name_read = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(0)))).expect("the assignment reads the parameter");
        let name_fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == name_read && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut plain = program.clone();
        let (null_value, name_value) = (program.store.scheme_body_facts[optional].value, program.store.scheme_body_facts[name_fact].value);
        plain.store.scheme_body_facts[optional].value = name_value;
        plain.store.scheme_body_facts[name_fact].value = null_value;
        let error = FullVerifier::verify(&plain).expect_err("a null literal is not a present payload");
        assert_eq!(error.message, "generic declaration disagrees with its initializer", "{error:?}");
    }

    #[test]
    fn generic_inferred_index_writes_authenticate_their_operation() {
        let program = prepare("pure replace(items, key, value) { var local = items; local[key] = value; local }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let path = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::AssignPath { path, .. }) => Some(path.block_identity_for_test()), _ => None,
        }).unwrap();
        let mut changed = program.clone();
        let words = changed.store.blocks[path.index()].instructions.bounds(changed.store.extra.len()).unwrap();
        assert_eq!(&changed.store.extra[words.start..words.start + 2], &[2, 2]);
        changed.store.extra[words.start + 3] = u32::MAX;
        assert!(FullVerifier::verify(&changed).is_err());
        let mut changed = program.clone();
        assert_eq!(changed.store.extra[words.start + 4], 4);
        changed.store.extra[words.start + 5] = u32::MAX;
        assert!(FullVerifier::verify(&changed).is_err());
        let mut wrong_kind = program.clone();
        wrong_kind.store.extra[words.start + 5] = wrong_kind.store.extra[words.start + 3];
        assert_eq!(FullVerifier::verify(&wrong_kind).unwrap_err().message, "storage assignment has another operation kind");
        let params = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_params[params.start].ty;
        let wrong_receiver = program.store.scheme_params[params.start + 1].ty;
        let assignment_fact = program.store.scheme_body_facts.iter().position(|fact| matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Assignment(_))).unwrap();
        let mut wrong_storage = program.clone();
        wrong_storage.store.scheme_body_facts[assignment_fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Assignment(wrong);
        assert!(FullVerifier::verify(&wrong_storage).is_err());
        let mut operations = program.store.schemes[scheme.index()].operations.bounds(program.store.scheme_operations.len()).unwrap();
        let index = operations.clone().find(|index| matches!(program.store.scheme_operations[*index], super::super::super::schemes::FullSealedOperation::IndexStore { .. })).unwrap();
        let store = operations.find(|index| matches!(program.store.scheme_operations[*index], super::super::super::schemes::FullSealedOperation::StoreValue { .. })).unwrap();
        let mut wrong_value = program.clone();
        let super::super::super::schemes::FullSealedOperation::StoreValue { replacement, .. } = &mut wrong_value.store.scheme_operations[store] else { unreachable!() };
        *replacement = wrong_receiver;
        assert!(FullVerifier::verify(&wrong_value).is_err());
        for field in 0..3 {
            let mut changed = program.clone();
            let super::super::super::schemes::FullSealedOperation::IndexStore { receiver, key, result } = &mut changed.store.scheme_operations[index] else { unreachable!() };
            match field { 0 => *receiver = wrong_receiver, 1 => *key = wrong, _ => *result = wrong }
            assert!(FullVerifier::verify(&changed).is_err());
        }
    }

    #[test]
    fn generic_assignment_selectors_authenticate_actual_key_domains() {
        let program = prepare("pure keep(value, index: Int, wrong: Bool) { var items = [value]; items[index] = value; items }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let selector = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::AssignPath { mut path, .. }) => match path.next().unwrap().unwrap() { super::super::super::decode::AssignStepView::Index(index) => Some(index.raw() as usize), _ => None },
            _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, selector, 1, 2);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment selector disagrees with its key contract");
    }

    #[test]
    fn generic_assignment_values_authenticate_the_actual_selected_payload() {
        let program = prepare("pure replace(value, other, spare) { var items = [value]; items[0] = other; items }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let value = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::AssignPath { value, .. }) => Some(value.raw() as usize), _ => None }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, value, 1, 2);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "storage assignment disagrees with its sealed operation");
    }

    #[test]
    fn generic_assignment_unsigned_compounds_require_the_actual_check() {
        let program = prepare("pure update(value, initial: UInt, signed: Int) { var row = {value, count: initial}; row.count += signed; row }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let assignment = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::AssignPath { check: Some(_), .. }))).unwrap();
        let schema::StmtView::AssignPath { check: Some(check), .. } = decoder.statement_view(assignment).unwrap() else { unreachable!() };
        assert_eq!(check.ty.materialize().unwrap(), Type::UInt);
        assert!(check.schema.is_none());
        let mut changed = program.clone();
        let words = changed.store.data[assignment].range().bounds(changed.store.extra.len()).unwrap();
        let mut payload = changed.store.extra[words].to_vec();
        assert_eq!(payload.len(), 9);
        assert_eq!((payload[4], payload[7]), (1, 0));
        payload[4] = 0;
        payload.drain(5..8);
        let start = changed.store.extra.len() as u32;
        changed.store.extra.extend_from_slice(&payload);
        changed.store.data[assignment] = crate::runtime::eval::indexed::IrData::new(start, payload.len() as u32);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment disagrees with its invariant slot contract");
    }

    #[test]
    fn generic_assignment_list_compounds_preserve_the_unsigned_payload_domain() {
        let program = prepare("pure append(value, unsigned: List[UInt], signed: List[Int]) { var items = unsigned; items += unsigned; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let value = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Assign { value, .. } | schema::StmtView::AssignPath { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, value, 1, 2);
        let changed_decoder = decoder_for_function(&changed.store, owner).unwrap();
        let source = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(changed_decoder.expression_view(*instruction), Ok(schema::ExprView::Param(2)))).unwrap();
        assert!(matches!(decoder.expression_view(source).unwrap(), schema::ExprView::Param(1)));
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme.index()].as_ref().unwrap();
        let mut budget = SchemeInstantiationBudget::new(&changed.store);
        for instruction in [value, source] {
            let fact = changed.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == instruction).unwrap();
            let actual = decode_scheme_type(&changed.store, scope, fact.ty().unwrap(), &mut budget, 0).unwrap();
            assert_eq!(actual.closed_ground_type(), Some(Type::List(Box::new(Type::Int))));
        }
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        for parameter in &program.store.scheme_params[parameters] {
            let original = decode_scheme_type(&program.store, scope, parameter.ty, &mut budget, 0).unwrap();
            let retained = decode_scheme_type(&changed.store, scope, parameter.ty, &mut budget, 0).unwrap();
            assert_eq!(original, retained);
        }
        for fact in program.store.scheme_body_facts.iter().filter(|fact| fact.kind() == FullSchemeBodyFactKind::LocalMutable) {
            assert_eq!(decode_scheme_type(&changed.store, scope, fact.ty().unwrap(), &mut budget, 0).unwrap().closed_ground_type(), Some(Type::List(Box::new(Type::UInt))));
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic compound assignment changes its list domain");
    }

    #[test]
    fn generic_assignment_fields_authenticate_the_actual_storage_domain() {
        let program = prepare("pure replace(value, other, spare) { var row = {item: value, wrong: spare}; row.item = other; let _ = row.wrong; row.item }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut range = program.store.function_instruction_range(owner).unwrap();
        let path = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::AssignPath { path, .. }) => Some(path.block_identity_for_test()), _ => None,
        }).unwrap();
        let wrong = range.find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Field { name, .. }) if name == "wrong")).unwrap();
        assert!(matches!(decoder.expression_view(wrong).unwrap(), schema::ExprView::Field { name, .. } if name == "wrong"));
        let wrong_name = program.symbol_owner().with_current(|| Name::intern("wrong").symbol().raw());
        let mut changed = program.clone();
        let words = changed.store.blocks[path.index()].instructions.bounds(changed.store.extra.len()).unwrap();
        assert_eq!(&changed.store.extra[words.start..words.start + 2], &[2, 0]);
        changed.store.extra[words.start + 2] = wrong_name;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment storage type disagrees with its path");
    }

    #[test]
    fn generic_assignment_unsigned_selectors_require_the_actual_converted_domain() {
        let mut program = prepare("pure put(value, key: UInt, signed: Int) { var items = {[key]: value}; items[key] = value; items }");
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let selector = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::AssignPath { mut path, .. }) => match path.next().unwrap().unwrap() { super::super::super::decode::AssignStepView::Index(index) => Some(index.raw() as usize), _ => None },
            _ => None,
        }).unwrap();
        let schema::ExprView::Try { value, .. } = decoder.expression_view(selector).unwrap() else { panic!("unsigned keys retain their ordinary propagation") };
        let requirement = value.raw() as usize;
        let schema::ExprView::Require { value, check, .. } = decoder.expression_view(requirement).unwrap() else { panic!("unsigned keys retain their ordinary validation") };
        assert_eq!(check.ty.materialize().unwrap(), Type::UInt);
        let mut changed = retarget_comprehension_operand(&program, owner, scheme, value.raw() as usize, 1, 2);
        let params = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let signed = program.store.scheme_types[program.store.scheme_params[params.start + 2].ty.index()];
        assert_eq!(signed.tag, FullSchemeTypeTag::Ground);
        let words = changed.store.data[requirement].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start + 1] = signed.first;
        for fact in &changed.store.scheme_body_facts {
            if fact.instruction as usize == selector {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, FullSchemeTypeTag::Ground);
                node.first = signed.first;
            } else if fact.instruction as usize == requirement {
                let result = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(result.tag, FullSchemeTypeTag::Result);
                let node = &mut changed.store.scheme_types[result.first as usize];
                assert_eq!(node.tag, FullSchemeTypeTag::Ground);
                node.first = signed.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic assignment selector disagrees with its key contract");
    }

    #[test]
    fn generic_comprehension_actual_iterables_authenticate_item_binders() {
        let program = prepare("pure copy(value, other) { [item for item in [value]] }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let source = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListComp { mut qualifiers, .. }) => match qualifiers.next().unwrap().unwrap() { super::super::super::decode::CompQualifierView::For { iter, .. } => Some(iter.raw() as usize), _ => None },
            _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, source, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn wrapper_handlers_authenticate_the_actual_success_projection() {
        let program = prepare("pure handled(value, backup) { value ?? { |error| backup } }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let instruction = program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == FullTag::ExprMatch).unwrap();
        let schema::ExprView::MatchExpr { mut arms, .. } = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let (_, _, success) = arms.next().unwrap().unwrap();
        let (_, _, handler) = arms.next().unwrap().unwrap();
        let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(handler.raw() as usize).unwrap() else { unreachable!() };
        let statement = body.next().unwrap().unwrap();
        let schema::StmtView::Value { value } = decoder.statement_view(statement.raw() as usize).unwrap() else { unreachable!() };
        let schema::ExprView::Param(backup) = decoder.expression_view(value.raw() as usize).unwrap() else { unreachable!() };
        let mut changed = program.clone();
        let payload = changed.store.data[success.raw() as usize].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = backup as u32;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "wrapper handler changes its success payload");
    }

    #[test]
    fn wrapper_capture_preserves_nested_argument_and_call_error_order() {
        let program = prepare("type TextRow = {name: Str}\nerror InnerFailure = Bad\nproc outer(value: Int) [error] -> Int { value }\nproc grounded(value: TextRow?, inner: Result[Int, InnerFailure]) [] -> Result[Str?] { try { let _ = outer(inner?); value?.name } }\nproc captured(value, inner: Result[Int, InnerFailure]) [] -> Result[Str?] { try { let _ = outer(inner?); value?.name } }");
        let capture = program.store.wrapper_captures.iter().find(|capture| capture.contributions.len == 3).unwrap();
        let contributions = capture.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        let mut changed = program.clone();
        changed.store.wrapper_contributions.swap(contributions.start, contributions.start + 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "capture contributions disagree with its actual body");
    }

    #[test]
    fn wrapper_capture_takes_the_errors_of_a_comprehension_in_the_order_it_runs() {
        let program = prepare("error First = A\nerror Second = B\nproc first() -> Result[Int, First] { Ok(1) }\nproc second() -> Result[Int, Second] { Ok(1) }\nproc captured(value) { try { let _ = value?; [first()? for n in [second()?]].len() } }");
        let capture = program.store.wrapper_captures.iter().find(|capture| capture.contributions.len == 3).unwrap();
        let contributions = capture.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        let mut changed = program.clone();
        changed.store.wrapper_contributions.swap(contributions.end - 2, contributions.end - 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "capture contributions disagree with its actual body");
    }

    #[test]
    fn wrapper_capture_authenticates_explicit_and_conditional_contribution_order() {
        let program = prepare("type TextRow = {name: Str}\npure captured(value) { try { let _ = Ok(0)?; value?.name } }\npure from_optional(value: TextRow?) -> Result[Str?] { captured(value) }\npure from_result(value: Result[TextRow, Str]) -> Result[Str] { captured(value) }");
        let capture = program.store.wrapper_captures.iter().find(|capture| capture.contributions.len == 2).unwrap();
        let contributions = capture.contributions.bounds(program.store.wrapper_contributions.len()).unwrap();
        let mut changed = program.clone();
        changed.store.wrapper_contributions.swap(contributions.start, contributions.start + 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "capture contributions disagree with its actual body");
    }

    #[test]
    fn wrapper_capture_authenticates_actual_conditional_error_sources() {
        for calls in ["\npure result(value: Result[TextRow, Str]) -> Result[Str, Str] { captured(value, null) }\npure optional(value: TextRow?) -> Result[Str?] { captured(value, null) }", ""] {
        let program = prepare(&format!("type TextRow = {{name: Str}}\npure captured(value, spare: TextRow?) {{ try {{ value?.name }} }}{calls}"));
        let owner = program.store.functions.iter().position(|function| match function.contract {
            FullCallableContract::Scheme(id) => bounded(program.store.scheme(id).unwrap().wrappers, &program.store.scheme_wrappers, "wrappers").unwrap().iter().any(|wrapper| matches!(wrapper, super::super::super::schemes::FullWrapper::Capture { .. })),
            _ => false,
        }).unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { unreachable!() };
        let scheme = program.store.scheme(id).unwrap();
        let spare = bounded(scheme.params, &program.store.scheme_params, "parameters").unwrap()[1].ty;
        let mut changed = program.clone();
        for wrapper in bounded(scheme.wrappers, &program.store.scheme_wrappers, "wrappers").unwrap() {
            if let super::super::super::schemes::FullWrapper::Capture { detail, .. } = wrapper {
                let capture = &mut changed.store.wrapper_captures[*detail as usize];
                capture.expected = true;
                let contributions = capture.contributions.bounds(changed.store.wrapper_contributions.len()).unwrap();
                let super::super::super::schemes::FullWrapperContribution::Source(source) = changed.store.wrapper_contributions[contributions.start] else { unreachable!() };
                assert_eq!(changed.store.scheme_types[source.index()].tag, FullSchemeTypeTag::Parameter);
                assert_eq!(changed.store.scheme_types[spare.index()].tag, FullSchemeTypeTag::Optional);
                changed.store.scheme_types[source.index()] = changed.store.scheme_types[spare.index()];
            }
        }
        assert!(FullVerifier::verify(&changed).is_err(), "capture error sources must come from its actual body, including uncalled definitions");
        }
    }

    #[test]
    fn wrapper_fields_authenticate_independent_optional_payloads() {
        let program = prepare("type TextRow = {name: Str}\ntype IntRow = {name: Int}\npure name(value) { value?.name }\npure text(value: TextRow?) -> Str? { name(value) }\npure number(value: IntRow?) -> Int? { name(value) }");
        let ordinal = program.store.scheme_wrappers.iter().position(|wrapper| matches!(wrapper, super::super::super::schemes::FullWrapper::Field { .. })).unwrap();
        let mut changed = program.clone();
        let super::super::super::schemes::FullWrapper::Field { source, result, .. } = &mut changed.store.scheme_wrappers[ordinal] else { unreachable!() };
        std::mem::swap(source, result);
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn wrapper_fallback_sites_authenticate_optional_and_result_modes_through_relays() {
        let program = prepare("pure fallback(value, backup) { value ?? backup }\npure relay(value, backup) { fallback(value, backup) }\npure keep(value: Result[Int, Str]?) -> Result[Int, Str] { relay(value, Ok(0)) }\npure recover(value: Result[Int, Str]) -> Int { relay(value, 0) }");
        let selected = program.store.call_wrapper_bindings.iter().position(|binding| matches!(binding, crate::sema::wrapper_operation::WrapperBinding::Selected(crate::sema::wrapper_operation::WrapperSelection::Optional))).unwrap();
        let mut changed = program.clone();
        changed.store.call_wrapper_bindings[selected] = crate::sema::wrapper_operation::WrapperBinding::Selected(crate::sema::wrapper_operation::WrapperSelection::Result);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "selected wrapper mode disagrees with its source envelope");
    }

    #[test]
    fn sealed_equality_authenticates_body_and_call_selection() {
        use crate::sema::schemes::SealedOperationBinding;
        use crate::sema::sealed_operation::SealedOperationSignature;
        let program = prepare("pure same(value) { value == \"hi\" }\npure relay(value) { same(value) }\nlet value: Str? = null\nlet result = relay(value)");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "same").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let binary = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq, .. }))).unwrap();
        let mut changed = program.clone();
        changed.store.in_place.take();
        let words = changed.store.data[binary].range().bounds(changed.store.extra.len()).unwrap();
        let selected = changed.store.extra[words.start] as usize;
        changed.store.binary_ops[selected] = crate::syntax::node::BinaryOp::Add;
        assert!(FullVerifier::verify(&changed).is_err());
        let mut changed = program.clone();
        changed.store.in_place.take();
        let binding = changed.store.call_operation_bindings.iter_mut().find(|binding| matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::Equality))).unwrap();
        *binding = SealedOperationBinding::Selected(SealedOperationSignature::StoreValue);
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn sealed_binary_operation_sites_authenticate_opcode_inputs_and_result() {
        let program = prepare("pure combine(a, b, wrong) { a + b }\npure numbers() -> Int { combine(1, 2, false) }");
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let operations = scheme.operations.bounds(program.store.scheme_operations.len()).unwrap();
        assert_eq!(operations.len(), 1);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let binary = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Add, .. }))).unwrap();
        let mut opcode = program.clone();
        let words = opcode.store.data[binary].range().bounds(opcode.store.extra.len()).unwrap();
        let selected = opcode.store.extra[words.start] as usize;
        opcode.store.binary_ops[selected] = crate::syntax::node::BinaryOp::Sub;
        assert_eq!(FullVerifier::verify(&opcode).unwrap_err().message, "generic binary site disagrees with its sealed operation");
        let mut input = program.clone();
        input.store.extra.swap(words.start + 1, words.start + 2);
        assert_eq!(FullVerifier::verify(&input).unwrap_err().message, "generic binary site disagrees with its sealed operation");
        let params = bounded(scheme.params, &program.store.scheme_params, "parameters").unwrap();
        let mut result = program.clone();
        let super::super::super::schemes::FullSealedOperation::Binary { result: required, .. } = result.store.scheme_operations[operations.start] else { unreachable!() };
        assert_eq!(result.store.scheme_types[required.index()].tag, FullSchemeTypeTag::Parameter);
        result.store.scheme_types[required.index()] = result.store.scheme_types[params[2].ty.index()];
        assert_eq!(FullVerifier::verify(&result).unwrap_err().message, "generic binary site disagrees with its sealed operation");
    }

    #[test]
    fn sealed_binary_operation_bindings_authenticate_selected_and_forwarded_signatures() {
        use crate::sema::schemes::SealedOperationBinding;
        let program = prepare("pure combine(a, b) { a + b }\npure subtract(a, b) { a - b }\npure relay(a, b) { let sum = combine(a, b); let difference = subtract(a, b); sum }\npure numbers() -> Int { relay(4, 2) }");
        let mut selected = program.clone();
        let selection = selected.store.call_operation_bindings.iter_mut().find(|binding| matches!(binding, SealedOperationBinding::Selected(_))).unwrap();
        *selection = SealedOperationBinding::Selected(crate::sema::sealed_operation::SealedOperationSignature::Binary(crate::sema::sealed_operation::ArithmeticSignature::Float));
        assert_eq!(FullVerifier::verify(&selected).unwrap_err().message, "selected operation differs from its canonical signature");
        let mut forwarded = program.clone();
        let forwarding = forwarded.store.call_operation_bindings.iter_mut().find_map(|binding| match binding { SealedOperationBinding::Forwarded(ordinal) => Some(ordinal), _ => None }).unwrap();
        assert!(*forwarding < 2);
        *forwarding = 1 - *forwarding;
        assert_eq!(FullVerifier::verify(&forwarded).unwrap_err().message, "forwarded operation differs from its actual caller requirement");
    }

    #[test]
    fn sealed_binary_operation_owners_reject_forged_nonempty_effects() {
        let program = prepare("pure combine(a, b) { a + b }\npure numbers() -> Int { combine(1, 2) }");
        let (_, scheme_id) = generic_owner(&program);
        let mut changed = program.clone();
        let start = changed.store.scheme_effects.len();
        changed.store.scheme_effects.push(crate::syntax::node::Effect::Io);
        let direct = super::super::super::table_range(start, changed.store.scheme_effects.len()).unwrap();
        changed.store.schemes[scheme_id.index()].effects.direct = direct;
        changed.store.schemes[scheme_id.index()].effects.known = true;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic function contract is invalid");
        let mut latent = prepare("pure combine(a, b) { a + b }");
        let (_, scheme_id) = generic_owner(&latent);
        let start = latent.store.scheme_effect_parameters.len();
        latent.store.scheme_effect_parameters.push(super::super::super::schemes::FullEffectParameter { id: 0, binder: 0 });
        latent.store.schemes[scheme_id.index()].effect_parameters = super::super::super::table_range(start, latent.store.scheme_effect_parameters.len()).unwrap();
        let start = latent.store.scheme_effect_terms.len();
        latent.store.scheme_effect_terms.push(super::super::super::schemes::FullEffectTerm { binder: 0, mask: crate::sema::effects::EffectSet::new([crate::syntax::node::Effect::Io]).bits(), reserved: [0; 3] });
        latent.store.schemes[scheme_id.index()].effects.terms = super::super::super::table_range(start, latent.store.scheme_effect_terms.len()).unwrap();
        latent.store.schemes[scheme_id.index()].effects.known = true;
        assert_eq!(FullVerifier::verify(&latent).unwrap_err().message, "generic function contract is invalid");
    }

    #[test]
    fn sealed_field_operations_preserve_domains_after_frontend_disposal() {
        let mut program = prepare(r#"
error Failure = Raised
pure message(value) { value.message }
pure relay(value) { message(value) }
pure consume(value: Error) -> Str { value.message }
pure fields_first(value) -> Str { let code = value.errno ?? 0; consume(value) }
pure check_domains() -> Bool {
  relay(Failure.Raised("error")) == "error" and relay({message: "record", extra: 7}) == "record"
    and fields_first(Failure.Raised("anchored")) == "anchored"
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let program = Arc::new(program);
        for force_frames in [false, true] {
            let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
            evaluator.force_frames = force_frames;
            evaluator.indexed_program = Some(Arc::clone(&program));
            let key = program.symbol_owner().with_current(|| crate::runtime::eval::LoweredFunctionKey::Name(Name::intern("check_domains")));
            let actual = evaluator.call_indexed_direct(key, crate::runtime::eval::CallableKind::Pure, &[], crate::source::Span::at(program.store.source_id, 0)).unwrap().unwrap();
            assert_eq!(actual, crate::runtime::value::Value::Bool(true), "frames={force_frames}");
        }
    }

    #[test]
    fn forwarded_nullable_field_rejects_forged_operation_results() {
        let program = prepare(r#"
pure project(row, wrong: Bool) -> Str { let _ = wrong; if let text = row.text { text } else { "missing" } }
pure build(marker, value: Str?) -> Str { let _ = marker; project({bytes: b"a", text: value}, false) }
let _ = build(7, "ok")
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "project").unwrap();
        let super::super::super::FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("project retains its field scheme") };
        let operation = program.store.scheme(scheme).unwrap().operations.start as usize;
        assert!(matches!(program.store.scheme_operations[operation], super::super::super::schemes::FullSealedOperation::Field { .. }));
        let parameters = program.store.scheme(scheme).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_params[parameters.start + 1].ty;
        let mut forged = program.clone();
        forged.store.in_place.take();
        let super::super::super::schemes::FullSealedOperation::Field { result, .. } = forged.store.scheme_operations[operation] else { unreachable!() };
        forged.store.scheme_types[result.index()] = program.store.scheme_types[wrong.index()];
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert!(!error.message.contains("unowned rows"), "{error:?}");
    }

    #[test]
    fn sealed_field_operation_sites_authenticate_receiver_name_and_result() {
        let program = prepare("pure project(value, other) { let _ = other; value.message }\n");
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let operation = scheme.operations.start as usize;
        let super::super::super::schemes::FullSealedOperation::Field { receiver, name, result } = program.store.scheme_operations[operation] else { panic!("field operation") };
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let other = program.store.scheme_params[parameters.start + 1].ty;
        let reject = |mut changed: FullProgram| {
            changed.store.in_place.take();
            assert!(FullVerifier::verify(&changed).is_err());
        };
        let mut wrong_receiver = program.clone();
        wrong_receiver.store.scheme_operations[operation] = super::super::super::schemes::FullSealedOperation::Field { receiver: other, name, result };
        reject(wrong_receiver);
        let mut wrong_name = program.clone();
        let other_name = wrong_name.store.functions[owner].name;
        wrong_name.store.scheme_operations[operation] = super::super::super::schemes::FullSealedOperation::Field { receiver, name: other_name, result };
        reject(wrong_name);
        let mut wrong_result = program.clone();
        wrong_result.store.scheme_operations[operation] = super::super::super::schemes::FullSealedOperation::Field { receiver, name, result: other };
        reject(wrong_result);
        let mut missing_site = program.clone();
        let site = missing_site.store.scheme_body_facts.iter_mut().find(|fact| fact.function.index() == owner && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Operation(_))).unwrap();
        site.value = super::super::super::schemes::FullSchemeBodyFactValue::Operation(u32::MAX);
        reject(missing_site);
    }

    #[test]
    fn sealed_binary_operation_schemes_preserve_domains_after_frontend_disposal() {
        let program = Arc::new(prepare("pure combine(a, b) { a + b }\npure divide(a, b) { a / b }\npure subtract(a, b) { a - b }\npure relay(a, b) { combine(a, b) }\npure check_domains() -> Bool {\nlet number: Int = relay(1, 2)\nlet text: Str = relay(\"one\", \" two\")\nlet joined: List[Int] = combine([1], [2])\nlet remaining: Set[Int] = subtract(set.from([1, 2, 3, 4]), set.from([3, 4]))\nlet ratio: Int = divide(4s, 2s)\nlet scaled: Duration = divide(4s, 2)\nnumber == 3 and text == \"one two\" and joined == [1, 2] and remaining == set.from([1, 2]) and ratio == 2 and scaled == 2s\n}"));
        for force_frames in [false, true] {
            let mut evaluator = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), (*program.sources).clone());
            evaluator.force_frames = force_frames;
            evaluator.indexed_program = Some(Arc::clone(&program));
            let key = program.symbol_owner().with_current(|| crate::runtime::eval::LoweredFunctionKey::Name(Name::intern("check_domains")));
            let actual = evaluator.call_indexed_direct(key, crate::runtime::eval::CallableKind::Pure, &[], crate::source::Span::at(program.store.source_id, 0)).unwrap().unwrap();
            assert_eq!(actual, crate::runtime::value::Value::Bool(true), "frames={force_frames}");
        }
    }

    #[test]
    fn sealed_binary_operations_preserve_directional_list_item_refinements() {
        prepare("pure join(a: Path, b: RelPath) { [a] + [b] }\npure check_paths(absolute: Path, relative: RelPath) -> List[Path] { join(absolute, relative) }");
        let program = prepare("pure join(a, b) { [a] + [b] }\npure check_paths(absolute: Path, relative: RelPath) -> List[Path] { join(absolute, relative) }");
        let (owner, scheme) = generic_owner(&program);
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme.index()].as_ref().unwrap();
        let calls = program.store.call_instantiations.iter().filter(|call| program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)).collect::<Vec<_>>();
        assert_eq!(calls.len(), 1);
        let arguments = bounded(calls[0].arguments.type_arguments, &program.store.call_type_arguments, "type arguments").unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        let actual = arguments.iter().map(|argument| decode_scheme_type(&program.store, scope, argument.ty, &mut budget, 0).unwrap().closed_ground_type().unwrap()).collect::<Vec<_>>();
        assert!(actual.contains(&Type::Path));
        assert!(actual.contains(&Type::rel_path()));
    }

    #[test]
    fn sealed_binary_operations_retain_set_item_key_requirements() {
        prepare("pure remove(values: Set[Int]) { values - set.from([1, 2]) }\npure remaining() -> Set[Int] { remove(set.from([1, 2, 3])) }");
        prepare("pure remove(values) { values - set.from([1, 2]) }\npure remaining() -> Set[Int] { remove(set.from([1, 2, 3])) }");
    }

    #[test]
    fn required_any_result_preserves_explicit_list_annotation_when_cold() {
        let mut program = prepare(r#"
proc main(...argv: List[Str]) [error] -> Result[Unit] {
    let _ = true
    let stored: Record = {deps: []}
    let deps: List[Str] = stored.get("deps")?.require(List[Str])?
    print "deps" deps.len() deps.join(" ")
    return Ok()
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "main").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let record = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprRecord).unwrap();
        let boolean = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprBool).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let gate = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::CheckedValue { value, .. }) if value.raw() as usize == record)).unwrap();
        let discard = range.clone().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::LetRecord { source, target: super::super::super::decode::CompTargetView::Discard, .. }) if source.raw() as usize == boolean)).unwrap();
        let gate_input = program.store.data[gate].range().start as usize;
        let discarded = program.store.data[discard].range().start as usize;
        assert_eq!(program.store.extra[gate_input], record as u32);
        assert_eq!(program.store.extra[discarded], boolean as u32);
        let mut forged = program.clone();
        forged.store.extra.swap(gate_input, discarded);
        assert!(matches!(decoder_for_function(&forged.store, owner).unwrap().expression_view(gate).unwrap(), schema::ExprView::CheckedValue { value, .. } if value.raw() as usize == boolean));
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert!(error.message.contains("contract"), "{error:?}");
    }

    #[test]
    fn generic_fsroot_calls_authenticate_native_target_receiver_effects_and_owner() {
        use crate::modules::RuntimeOp;
        let mut program = prepare("proc listed(marker, root: FsRoot, wrong: Str) [fs, error] { let _ = marker; let _ = wrong; root.children(p\".\")? }\npure foreign(value: Str) -> Str { value }\n");
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (call, receiver) = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ModuleCall { op: RuntimeOp::FsRootChildren, mut args, .. }) => Some((instruction, args.next().unwrap().unwrap().unwrap().raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(receiver).unwrap(), schema::ExprView::Param(_)));
        let mut wrong_receiver = program.clone();
        let words = wrong_receiver.store.data[receiver].range().bounds(wrong_receiver.store.extra.len()).unwrap();
        wrong_receiver.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&wrong_receiver).is_err());
        let schema::ExprView::ModuleCall { args, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        let path_argument = args.collect::<Result<Vec<_>, _>>().unwrap()[1].unwrap().raw() as usize;
        let wrong = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(2)))).unwrap();
        let mut wrong_argument = program.clone();
        wrong_argument.store.tags[path_argument] = program.store.tags[wrong];
        wrong_argument.store.data[path_argument] = program.store.data[wrong];
        assert!(FullVerifier::verify(&wrong_argument).is_err());
        let wrong_type = program.store.scheme_body_facts.iter().find(|fact| fact.function.index() == owner && fact.instruction as usize == wrong).unwrap().ty().unwrap();
        let mut wrong_result = program.clone();
        wrong_result.store.scheme_body_facts.iter_mut().find(|fact| fact.function.index() == owner && fact.instruction as usize == call).unwrap().value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(wrong_type);
        assert!(FullVerifier::verify(&wrong_result).is_err());
        let mut wrong_target = program.clone();
        let words = wrong_target.store.data[call].range().bounds(wrong_target.store.extra.len()).unwrap();
        let operation = wrong_target.store.extra[words.start] as usize;
        wrong_target.store.runtime_ops[operation] = RuntimeOp::FsRootReadText;
        assert!(FullVerifier::verify(&wrong_target).is_err());
        let direct = program.store.schemes[scheme.index()].effects.direct.bounds(program.store.scheme_effects.len()).unwrap();
        let error = direct.clone().find(|index| program.store.scheme_effects[*index] == crate::syntax::node::Effect::Error).unwrap();
        let mut missing_effect = program.clone();
        missing_effect.store.schemes[scheme.index()].effects.direct = super::super::super::IrRange { start: error as u32, len: 1 };
        assert!(FullVerifier::verify(&missing_effect).is_err());
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let mut wrong_owner = program.clone();
        let fact = wrong_owner.store.scheme_body_facts.iter_mut().find(|fact| fact.function.index() == owner && fact.instruction as usize == receiver).unwrap();
        fact.function = IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn generic_fsroot_relative_literals_authenticate_physical_bytes_when_cold() {
        let mut program = prepare(r#"proc listed(marker, root: FsRoot) [fs,error] { let _ = marker; root.children(p"data")? }"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let (owner, _) = generic_owner(&program);
        let path = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::ExprPath).unwrap();
        let raw = program.store.payload(program.store.data[path].range()).unwrap()[0];
        let bytes = crate::runtime::eval::indexed::IrBytesId::from_raw(raw).unwrap();
        let range = program.store.bytes[bytes.index()].bounds(program.store.byte_data.len()).unwrap();
        assert_eq!(&program.store.byte_data[range.clone()], b"data");
        for replacement in [b"/ata", b"../x"] {
            let mut forged = program.clone();
            forged.store.byte_data[range.clone()].copy_from_slice(replacement);
            assert_eq!(FullVerifier::verify(&forged).unwrap_err().message, "generic body expression disagrees with its checked type");
        }
    }

    #[test]
    fn generic_collect_accumulators_authenticate_items_writers_and_owners() {
        let program = prepare("pure gather(value, other) { collect { yield value } }\npure foreign(value) { value }\n");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let read = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        let mut wrong_item = program.clone();
        let words = wrong_item.store.data[read].range().bounds(wrong_item.store.extra.len()).unwrap();
        wrong_item.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&wrong_item).is_err());
        let declaration = declaration(&program);
        let ty = program.store.scheme_body_facts[declaration].ty().unwrap();
        let mut immutable = program.clone();
        immutable.store.scheme_body_facts[declaration].value = super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(ty);
        assert!(FullVerifier::verify(&immutable).is_err());
        let mut missing = program.clone();
        remove_scheme_body_fact(&mut missing, declaration);
        assert!(FullVerifier::verify(&missing).is_err());
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let mut wrong_owner = program.clone();
        wrong_owner.store.scheme_body_facts[declaration].function = IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn generic_collect_unsigned_guards_require_fresh_writers_and_exact_owners() {
        use crate::syntax::node::AssignOp;
        let program = prepare("pure gather(marker, number: Int) -> List[UInt] { let _ = marker; let rows: List[UInt] = collect { yield number }; rows }\npure foreign(value: List[Int]) -> List[Int] { value }\n");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let guard = range.clone().find(|instruction| match decoder.expression_view(*instruction) {
            Ok(schema::ExprView::CheckedValue { value, check: ValueCheckView::Ground(check), .. }) => check.ty.materialize().unwrap().has_unsigned_constraint() && program.store.tags[value.raw() as usize] == super::super::super::FullTag::ExprValueBlock,
            _ => false,
        }).unwrap();
        let parameters = program.store.scheme(scheme).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let integer = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        assert_eq!(integer.tag, FullSchemeTypeTag::Ground);
        let mut wrong_guard = program.clone();
        let words = wrong_guard.store.data[guard].range().bounds(wrong_guard.store.extra.len()).unwrap();
        wrong_guard.store.extra[words.start + 2] = integer.first;
        assert!(FullVerifier::verify(&wrong_guard).is_err());
        let writer = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { op: AssignOp::Add, .. }))).unwrap();
        let mut wrong_writer = program.clone();
        let words = wrong_writer.store.data[writer].range().bounds(wrong_writer.store.extra.len()).unwrap();
        let operation = wrong_writer.store.extra[words.start + 1] as usize;
        wrong_writer.store.assign_ops[operation] = AssignOp::Set;
        let changed_decoder = decoder_for_function(&wrong_writer.store, owner).unwrap();
        assert!(matches!(changed_decoder.statement_view(writer).unwrap(), schema::StmtView::Assign { op: AssignOp::Set, .. }));
        assert!(FullVerifier::verify(&wrong_writer).is_err());
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let foreign_value = program.store.function_instruction_range(foreign).unwrap().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::ExprParam).unwrap();
        let mut wrong_owner = program.clone();
        let words = wrong_owner.store.data[guard].range().bounds(wrong_owner.store.extra.len()).unwrap();
        wrong_owner.store.extra[words.start] = foreign_value as u32;
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn generic_collect_predicates_validate_present_actual_substitutions() {
        use crate::sema::sealed_operation::{SealedOperationSignature, TypeDomain};
        use crate::sema::schemes::SealedOperationBinding;
        use super::super::super::schemes::FullSealedOperation;
        let program = prepare("stream values() [] -> Stream[Int] { yield 1 }\npure gather(value, other: Stream[Int]) { collect { yield value } }\nlet rows = gather([1, 2], values())\n");
        let function = program.store.functions.iter().find(|function| program.store.string(function.name).unwrap() == "gather").unwrap();
        let FullCallableContract::Scheme(scheme) = function.contract else { panic!("gather keeps its checked scheme") };
        let (predicate, subject) = program.store.scheme_operations.iter().enumerate().find_map(|(index, operation)| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::CollectItem, subject } => Some((index, *subject)),
            _ => None,
        }).unwrap();
        let mut wrong_domain = program.clone();
        wrong_domain.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::SortKey, subject };
        for binding in &mut wrong_domain.store.call_operation_bindings {
            if matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::CollectItem))) {
                *binding = SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::SortKey));
            }
        }
        assert!(FullVerifier::verify(&wrong_domain).is_err());
        let parameters = program.store.scheme(scheme).unwrap().params.bounds(program.store.scheme_params.len()).unwrap();
        let other = program.store.scheme_params[parameters.start + 1].ty;
        let mut wrong_subject = program.clone();
        wrong_subject.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::CollectItem, subject: other };
        assert!(FullVerifier::verify(&wrong_subject).is_err());
    }

    #[test]
    fn cache_callback_registry_erasure_needs_the_exact_operand_and_owner() {
        use super::super::{operations::cache_callback_registry_argument, scoped_expression_type};
        use crate::modules::RuntimeOp;
        let program = prepare(r#"
proc cached(callback, other) -> Int {
    let _ = other
    utils.cache(callback, [1]).require(Int)?
}
pure plain(value) { value }
pure scaled(value) { -value }
pure bump(value: Int) -> Int { value + 1 }
assert cached(bump, "other") == 2
assert plain(7) == 7
assert scaled(7) == -7
"#);
        let store = &program.store;
        let scopes = verify_function_schemes(store, &mut effects::EffectCoverage::new(store)).unwrap();
        let mut budget = SchemeInstantiationBudget::new(store);
        let find = |name| {
            let owner = store.functions.iter().position(|function| store.string(function.name).unwrap() == name).unwrap();
            let FullCallableContract::Scheme(id) = store.functions[owner].contract else {
                panic!("{name} keeps its checked scheme");
            };
            (owner, id)
        };
        let (owner, id) = find("cached");
        let decoder = decoder_for_function(store, owner).unwrap();
        let instruction = store.function_instruction_range(owner).unwrap().find(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ModuleCall { op: RuntimeOp::UtilsCache, .. }))
        }).unwrap();
        let schema::ExprView::ModuleCall { mut args, .. } = decoder.expression_view(instruction).unwrap() else {
            unreachable!();
        };
        let producer = args.next().unwrap().unwrap().unwrap().raw();
        let actual = scoped_expression_type(store, &decoder, producer, &scopes, &mut budget).unwrap().unwrap();
        let scope = scopes[id.index()].as_ref().unwrap().at_instruction(instruction).unwrap();
        assert!(matches!(actual, SchemeType::Parameter(_)));
        assert_eq!(cache_callback_registry_argument(store, &scope, RuntimeOp::UtilsCache, 0, &actual, &mut budget).unwrap(), Some(SchemeType::Ground(Type::Any)));
        assert_eq!(cache_callback_registry_argument(store, &scope, RuntimeOp::UtilsCache, 1, &actual, &mut budget).unwrap(), None);
        assert_eq!(cache_callback_registry_argument(store, &scope, RuntimeOp::JsonEncode, 0, &actual, &mut budget).unwrap(), None);
        assert_eq!(cache_callback_registry_argument(store, &scope, RuntimeOp::UtilsCache, 0, &SchemeType::Ground(Type::Int), &mut budget).unwrap(), None);

        let parameters = bounded(store.scheme(id).unwrap().params, &store.scheme_params, "cache wrapper parameters").unwrap();
        let unrelated = decode_scheme_type(store, &scope, parameters[1].ty, &mut budget, 0).unwrap();
        assert!(matches!(unrelated, SchemeType::Parameter(_)));
        assert_ne!(unrelated, actual);
        let refuse = |scope: &SchemeScope, operand: &SchemeType, budget: &mut SchemeInstantiationBudget| {
            let error = cache_callback_registry_argument(store, scope, RuntimeOp::UtilsCache, 0, operand, budget).unwrap_err();
            assert_eq!(error.message, "generic utils.cache callback lacks its scoped invocation predicate");
        };
        refuse(&scope, &unrelated, &mut budget);

        // Both scopes are decoded from real, unmodified source. The same
        // program's callback predicate must not become visible to either.
        for name in ["plain", "scaled"] {
            let (peer_owner, peer_id) = find(name);
            let peer_scope = scopes[peer_id.index()].as_ref().unwrap();
            let parameters = bounded(store.scheme(peer_id).unwrap().params, &store.scheme_params, "peer parameters").unwrap();
            let peer = decode_scheme_type(store, peer_scope, parameters[0].ty, &mut budget, 0).unwrap();
            assert!(matches!(peer, SchemeType::Parameter(_)));
            assert_eq!(peer_scope.operations.len, if name == "plain" { 0 } else { 1 });
            refuse(peer_scope, &peer, &mut budget);
            let peer_decoder = decoder_for_function(store, peer_owner).unwrap();
            let error = scoped_expression_type(store, &peer_decoder, producer, &scopes, &mut budget).unwrap_err();
            assert_eq!(error.message, "scoped expression belongs to another executable owner");
        }
    }

    #[test]
    fn generic_ordering_predicates_require_their_scoped_domain() {
        use crate::sema::sealed_operation::{SealedOperationSignature, TypeDomain};
        use crate::sema::schemes::SealedOperationBinding;
        use super::super::super::schemes::FullSealedOperation;
        let program = prepare("pure less(a, b) { a < b }\nlet ordered = less(1, 2)\n");
        FullVerifier::verify(&program).unwrap();
        let (predicate, subject) = program.store.scheme_operations.iter().enumerate().find_map(|(index, operation)| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::OrderingOperand, subject } => Some((index, *subject)),
            _ => None,
        }).unwrap();
        let mut wrong_domain = program.clone();
        wrong_domain.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::CollectItem, subject };
        for binding in &mut wrong_domain.store.call_operation_bindings {
            if matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::OrderingOperand))) {
                *binding = SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::CollectItem));
            }
        }
        let error = FullVerifier::verify(&wrong_domain).unwrap_err();
        assert!(error.message.contains("lacks its scoped canonical domain predicate"), "{}", error.message);
    }

    #[test]
    fn generic_negation_requires_its_scoped_domain_predicate() {
        use crate::sema::sealed_operation::{SealedOperationSignature, TypeDomain};
        use crate::sema::schemes::SealedOperationBinding;
        use super::super::super::schemes::FullSealedOperation;
        let program = prepare("pure negate(value) { -value }\nlet negated = negate(4)\n");
        FullVerifier::verify(&program).unwrap();
        let (predicate, subject) = program.store.scheme_operations.iter().enumerate().find_map(|(index, operation)| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::NegationOperand, subject } => Some((index, *subject)),
            _ => None,
        }).unwrap();
        let mut wrong_domain = program.clone();
        wrong_domain.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::CollectItem, subject };
        for binding in &mut wrong_domain.store.call_operation_bindings {
            if matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::NegationOperand))) {
                *binding = SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::CollectItem));
            }
        }
        let error = FullVerifier::verify(&wrong_domain).unwrap_err();
        assert!(error.message.contains("lacks its scoped canonical domain predicate"), "{}", error.message);
    }

    #[test]
    fn generic_pipeline_input_policy_authenticates_domain_and_error_payload() {
        let program = prepare("pure collect_values(values) { values |> collect }");
        let (_, scheme) = generic_owner(&program);
        let scheme = program.store.scheme(scheme).unwrap();
        let parameters = scheme.type_parameters.bounds(program.store.scheme_type_parameters.len()).unwrap();
        let parameter = program.store.scheme_type_parameters[parameters.clone()].iter().position(|parameter| parameter.iteration_item != IR_NONE).unwrap() + parameters.start;
        use crate::runtime::eval::indexed::full::schemes::FullIterationPolicy;
        for policy in [FullIterationPolicy::IterableInfallible as u8, FullIterationPolicy::IterablePropagates as u8, FullIterationPolicy::PipelineInfallible as u8, 4, u8::MAX] {
            let mut changed = program.clone();
            changed.store.scheme_type_parameters[parameter].iteration_policy = policy;
            assert!(FullVerifier::verify(&changed).is_err(), "policy {policy}");
        }
        let mut changed = program.clone();
        changed.store.scheme_type_parameters[parameter].iteration_error = changed.store.scheme_type_parameters[parameter].iteration_item;
        assert!(FullVerifier::verify(&changed).is_err());
        let mut changed = program.clone();
        changed.store.scheme_type_parameters[parameter].iteration_item = IR_NONE;
        changed.store.scheme_type_parameters[parameter].iteration_policy = FullIterationPolicy::IterableInfallible as u8;
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn generic_iteration_input_relationship_preserves_item_refinements() {
        prepare("pure paths(values: List[RelPath]) -> List[Path] { [value for value in values] }\npure check_paths(relative: RelPath) { let copied = paths([relative]); copied[0] == relative }");
        let program = prepare("pure paths(values) -> List[Path] { [value for value in values] }\npure check_paths(relative: RelPath) { let copied = paths([relative]); copied[0] == relative }");
        let (owner, scheme_id) = generic_owner(&program);
        let scheme = program.store.scheme(scheme_id).unwrap();
        let parameters = bounded(scheme.type_parameters, &program.store.scheme_type_parameters, "type parameters").unwrap();
        let source = parameters.iter().find(|parameter| parameter.iteration_item != IR_NONE).unwrap();
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme_id.index()].as_ref().unwrap();
        let calls = program.store.call_instantiations.iter().filter(|call| program.store.checked_call_targets.iter().any(|target| target.instruction == call.instruction && target.function.index() == owner)).collect::<Vec<_>>();
        assert_eq!(calls.len(), 1);
        let arguments = bounded(calls[0].arguments.type_arguments, &program.store.call_type_arguments, "type arguments").unwrap();
        let source = arguments.iter().find(|argument| argument.binder == source.id).unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        assert_eq!(decode_scheme_type(&program.store, scope, source.ty, &mut budget, 0).unwrap().closed_ground_type(), Some(Type::List(Box::new(Type::rel_path()))));
    }

    #[test]
    fn generic_iteration_input_relationship_authenticates_the_item_binder() {
        let program = prepare("pure copy(values, other) { [item for item in values] }");
        let (_, scheme) = generic_owner(&program);
        let mut changed = program.clone();
        let scheme = changed.store.scheme(scheme).unwrap();
        let parameters = scheme.type_parameters.bounds(changed.store.scheme_type_parameters.len()).unwrap();
        let other = bounded(scheme.params, &changed.store.scheme_params, "parameters").unwrap()[1].ty;
        let parameter = changed.store.scheme_type_parameters[parameters.clone()].iter().position(|parameter| parameter.iteration_item != IR_NONE).unwrap() + parameters.start;
        changed.store.scheme_type_parameters[parameter].iteration_item = other.raw();
        assert!(FullVerifier::verify(&changed).is_err());
    }

    #[test]
    fn generic_iteration_input_relationship_authenticates_the_result_domain() {
        let program = prepare("error Narrow = Failed\nproc copy(values, boundary: Result[Int, Narrow]) [error] { [item for item in values] }\nlet values: Result[List[Int]] = Ok([1])\nlet selected = copy(values, Ok(0))?");
        let (_, scheme) = generic_owner(&program);
        let scheme = program.store.scheme(scheme).unwrap();
        let parameters = scheme.type_parameters.bounds(program.store.scheme_type_parameters.len()).unwrap();
        let parameter = program.store.scheme_type_parameters[parameters.clone()].iter().position(|parameter| parameter.iteration_item != IR_NONE).unwrap() + parameters.start;
        for mode in [0, 1] {
            let mut changed = program.clone();
            if mode == 0 { changed.store.scheme_type_parameters[parameter].iteration_source_kind = crate::sema::schemes::IterationSourceKind::Direct; }
            else {
                let params = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
                let boundary = program.store.scheme_types[program.store.scheme_params[params.start + 1].ty.index()];
                assert_eq!(boundary.tag, FullSchemeTypeTag::Result);
                let narrow = program.store.scheme_types[boundary.second as usize];
                assert_eq!(narrow.tag, FullSchemeTypeTag::Ground);
                let error = changed.store.scheme_type_parameters[parameter].iteration_error as usize;
                assert_eq!(changed.store.scheme_types[error].tag, FullSchemeTypeTag::Ground);
                changed.store.scheme_types[error].first = narrow.first;
            }
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic substitution violates its iteration relationship");
        }
    }

    #[test]
    fn guard_arguments_authenticate_actual_payloads_handlers_writers_and_owners() {
        let program = prepare(r#"pure same(value) { value }
proc foreign(raw: Result[Str, Str]) -> Str { guard let text = raw else { return "foreign" }; text }
proc selected(raw: Result[Str, Str], other: Result[Int, Str], bad: Int) -> Str {
    var spare = 3
    let spare_other: Any = other
    let spare_bad: Any = bad
    guard let text = raw else { |failure| return same(failure) }
    spare = 7
    same(text)
}
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (guard, source, target, failure, handler_return) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Guard { value, target: super::super::super::decode::CompTargetView::Slot(target), else_param_slot: Some(failure), mut else_body, .. }) => {
                let handler_return = else_body.find_map(|statement| {
                    let statement = statement.unwrap().raw() as usize;
                    matches!(decoder.statement_view(statement), Ok(schema::StmtView::Return { .. })).then_some(statement)
                }).unwrap();
                Some((instruction, value.raw() as usize, target, failure, handler_return))
            }
            _ => None,
        }).unwrap();
        let parameter = |slot| range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        let assignment = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::AssignInt { .. }))).unwrap();
        let foreign_decoder = decoder_for_function(&program.store, foreign).unwrap();
        let foreign_source = program.store.function_instruction_range(foreign).unwrap().find(|instruction| matches!(foreign_decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        let cold = || {
            let mut changed = program.clone();
            changed.store.in_place.take();
            assert!(changed.store.in_place.get().is_none());
            changed
        };
        FullVerifier::verify(&cold()).unwrap();
        for (label, from, to) in [("payload", source, parameter(1)), ("source", source, parameter(2)), ("handler binding", parameter(target), parameter(failure))] {
            let mut changed = cold();
            changed.store.tags.swap(from, to);
            changed.store.data.swap(from, to);
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert_eq!(error.message, match label { "payload" => "generic call argument does not match its checked parameter slot", "source" => "ground guard has no slot transfer contract", "handler binding" => "ground producer use has no visible lexical declaration", _ => unreachable!() }, "{label}");
        }
        let mut written = cold();
        let words = written.store.data[assignment].range().bounds(written.store.extra.len()).unwrap();
        written.store.extra[words.start] = target as u32;
        let error = FullVerifier::verify(&written).unwrap_err();
        assert_eq!(error.message, "integer writer disagrees with its ground slot contract");
        let mut continuing = cold();
        assert_eq!(continuing.store.tags[handler_return], FullTag::StmtReturn);
        continuing.store.tags[handler_return] = FullTag::StmtValue;
        let error = FullVerifier::verify(&continuing).unwrap_err();
        assert_eq!(error.message, "ground guard failure branch can complete");
        let mut premature = cold();
        let body = IrBlockId::from_raw(premature.store.functions[owner].body).unwrap();
        let words = premature.store.blocks[body.index()].instructions.bounds(premature.store.extra.len()).unwrap();
        let mut statements = (words.start + 1)..words.end;
        let guard_word = statements.clone().find(|word| premature.store.extra[*word] == guard as u32).unwrap();
        let return_word = statements.rfind(|word| premature.store.tags[premature.store.extra[*word] as usize] == FullTag::StmtReturn).unwrap();
        premature.store.extra.swap(guard_word, return_word);
        let error = FullVerifier::verify(&premature).unwrap_err();
        assert_eq!(error.message, "ground producer use has no visible lexical declaration");
        let mut foreign_read = cold();
        let words = foreign_read.store.data[guard].range().bounds(foreign_read.store.extra.len()).unwrap();
        let references = words.filter(|word| foreign_read.store.extra[*word] == source as u32).collect::<Vec<_>>();
        assert_eq!(references.len(), 1);
        foreign_read.store.extra[references[0]] = foreign_source as u32;
        assert_eq!(FullVerifier::verify(&foreign_read).unwrap_err().message, "full IR instruction belongs to another function");
    }

    #[test]
    fn fresh_comprehension_arguments_authenticate_actual_sources_items_and_filters() {
        let program = prepare(r#"pure same(value) { value }
pure foreign(rows: List[Int]) -> List[Int] { rows }
pure selected(rows: List[Int], other: List[Str], selected: Bool, wrong: Int, wrong_item: Bool) -> List[Int] {
    let spare_other: Any = other
    let spare_selected: Any = selected
    let spare_wrong: Any = wrong
    same([{ let spare_item: Any = wrong_item; item } for item in rows if selected])
}
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let (comprehension, value, source, filter, target) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListComp { value, mut qualifiers, .. }) => {
                let super::super::super::decode::CompQualifierView::For { iter, target: super::super::super::decode::CompTargetView::Slot(target), .. } = qualifiers.next().unwrap().unwrap() else { panic!("the first qualifier binds the actual source") };
                let super::super::super::decode::CompQualifierView::If { condition, .. } = qualifiers.next().unwrap().unwrap() else { panic!("the second qualifier filters the actual items") };
                Some((instruction, value.raw() as usize, iter.raw() as usize, condition.raw() as usize, target))
            }
            _ => None,
        }).unwrap();
        let parameter = |slot| range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
        assert!(matches!(decoder.expression_view(source).unwrap(), schema::ExprView::Param(0)));
        assert!(matches!(decoder.expression_view(filter).unwrap(), schema::ExprView::Param(2)));
        let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(value).unwrap() else { panic!("the item has a lexical value block") };
        let mut projection = None;
        let mut wrong_item = None;
        for statement in &mut body {
            match decoder.statement_view(statement.unwrap().raw() as usize).unwrap() {
                schema::StmtView::Let { value, .. } if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Param(4))) => wrong_item = Some(value.raw() as usize),
                schema::StmtView::Value { value } if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::Param(slot)) if slot == target) => projection = Some(value.raw() as usize),
                _ => {},
            }
        }
        let foreign_decoder = decoder_for_function(&program.store, foreign).unwrap();
        let foreign_source = program.store.function_instruction_range(foreign).unwrap().find(|instruction| matches!(foreign_decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        for uncached in [false, true] {
            let mut original = program.clone();
            if uncached { original.store.in_place.take(); }
            FullVerifier::verify(&original).unwrap();
            for (label, from, to) in [
                ("source item", source, parameter(1)),
                ("filter", filter, parameter(3)),
                ("projection", projection.unwrap(), wrong_item.unwrap()),
            ] {
                let mut changed = original.clone();
                if uncached { changed.store.in_place.take(); assert!(changed.store.in_place.get().is_none()); }
                changed.store.tags.swap(from, to);
                changed.store.data.swap(from, to);
                let error = FullVerifier::verify(&changed).unwrap_err();
                assert_eq!(error.message, if label == "filter" { "condition producer disagrees with its control role" } else { "generic call argument does not match its checked parameter slot" }, "{label} uncached={uncached}");
            }
            let mut foreign_read = original.clone();
            if uncached { foreign_read.store.in_place.take(); assert!(foreign_read.store.in_place.get().is_none()); }
            let words = foreign_read.store.data[comprehension].range().bounds(foreign_read.store.extra.len()).unwrap();
            let qualifiers = IrBlockId::from_raw(foreign_read.store.extra[words.start + 1]).unwrap();
            let words = foreign_read.store.blocks[qualifiers.index()].instructions.bounds(foreign_read.store.extra.len()).unwrap();
            let references = words.filter(|word| foreign_read.store.extra[*word] == source as u32).collect::<Vec<_>>();
            assert_eq!(references.len(), 1);
            foreign_read.store.extra[references[0]] = foreign_source as u32;
            let error = FullVerifier::verify(&foreign_read).unwrap_err();
            assert_eq!(error.message, "full IR instruction belongs to another function", "uncached={uncached}");
        }
    }

    #[test]
    fn generic_comprehension_filters_authenticate_actual_control_domains() {
        let program = prepare("pure copy(value, selected: Bool, wrong: Int) { [item for item in [value] if selected] }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let condition = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListComp { mut qualifiers, .. }) => qualifiers.find_map(|qualifier| match qualifier.unwrap() { super::super::super::decode::CompQualifierView::If { condition, .. } => Some(condition.raw() as usize), _ => None }),
            _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, condition, 1, 2);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic condition disagrees with its control role");
    }

    #[test]
    fn generic_comprehension_keys_and_values_authenticate_actual_domains() {
        for key in [true, false] {
            let source = if key { "pure copy(value, key: Str, wrong: Int) { let _ = {key: value for item in [1]}; value }" } else { "pure copy(value, other) { let _ = [value for item in [1]]; value }" };
            let program = prepare(source);
            let (owner, scheme) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let projection = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::MapComp { key, .. }) => Some(key.raw() as usize),
                Ok(schema::ExprView::ListComp { value, .. }) => Some(value.raw() as usize),
                _ => None,
            }).unwrap();
            let changed = retarget_comprehension_operand(&program, owner, scheme, projection, if key { 1 } else { 0 }, if key { 2 } else { 1 });
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, if key { "generic comprehension key disagrees with its map domain" } else { "generic comprehension value disagrees with its item domain" });
        }
    }

    #[test]
    fn generic_comprehension_bindings_remain_immutable_and_lexically_owned() {
        let program = prepare("proc copy(value) [] { var result = value; let rows = [{ result = item; item } for item in [value]]; result }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let slot = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListComp { mut qualifiers, .. }) => match qualifiers.next().unwrap().unwrap() { super::super::super::decode::CompQualifierView::For { target: super::super::super::decode::CompTargetView::Slot(slot), .. } => Some(slot), _ => None },
            _ => None,
        }).unwrap();
        let assignment = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { .. } | schema::StmtView::AssignPath { .. }))).unwrap();
        let mut mutable = program.clone();
        let words = mutable.store.data[assignment].range().bounds(mutable.store.extra.len()).unwrap();
        mutable.store.extra[words.start] = slot as u32;
        assert_eq!(FullVerifier::verify(&mutable).unwrap_err().message, "generic assignment does not target a mutable declaration");
        let tail = range.filter_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::Return { value }) => Some(value.raw() as usize), _ => None }).last().unwrap();
        let schema::ExprView::Ok(tail) = decoder.expression_view(tail).unwrap() else { panic!("the proc wraps its actual tail") };
        let tail = tail.raw() as usize;
        assert!(matches!(decoder.expression_view(tail).unwrap(), schema::ExprView::Param(_)));
        let mut escaped = program.clone();
        let words = escaped.store.data[tail].range().bounds(escaped.store.extra.len()).unwrap();
        escaped.store.extra[words.start] = slot as u32;
        assert_eq!(FullVerifier::verify(&escaped).unwrap_err().message, "generic body reads an uninitialized slot");
    }

    #[test]
    fn generic_comprehension_early_qualifiers_cannot_read_later_bindings() {
        for filter in [false, true] {
            let source = if filter { "pure copy(value, selected: Bool) { [early for early in [value] if selected for late in [selected]] }" } else { "pure copy(value) { [late for early in [value] for late in [early]] }" };
            let program = prepare(source);
            let (owner, _) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let mut range = program.store.function_instruction_range(owner).unwrap();
            let slot = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::ListComp { qualifiers, .. }) => qualifiers.filter_map(|qualifier| match qualifier.unwrap() { super::super::super::decode::CompQualifierView::For { target: super::super::super::decode::CompTargetView::Slot(slot), .. } => Some(slot), _ => None }).last(),
                _ => None,
            }).unwrap();
            let from = if filter { 1 } else { 0 };
            let read = range.find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == from)).unwrap();
            let mut changed = program.clone();
            let words = changed.store.data[read].range().bounds(changed.store.extra.len()).unwrap();
            changed.store.extra[words.start] = slot as u32;
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body reads an uninitialized slot");
        }
    }

    #[test]
    fn generic_comprehension_validation_requires_the_actual_single_source_mapping() {
        for qualifier in ["if true", "for other in empty"] {
            let mut program = prepare(&format!("pure copy(value, items: NonEmpty[Int], empty: List[Int]) {{ let _ = [item for item in items {qualifier}]; value }}"));
            program.store.checked_expr_types.retain(|fact| fact.is_contract());
            FullVerifier::verify(&program).unwrap();
            let (owner, scheme) = generic_owner(&program);
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let mut range = program.store.function_instruction_range(owner).unwrap();
            let comprehension = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::ListComp { .. }))).unwrap();
            let (declaration, slot) = range.clone().find_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::Let { slot, value, .. }) if value.raw() as usize == comprehension => Some((instruction, slot)), _ => None }).unwrap();
            let read = range.find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
            let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
            let source = program.store.scheme_params[parameters.start + 1].ty;
            let source_type = program.store.scheme_types[source.index()];
            assert_eq!(source_type.tag, FullSchemeTypeTag::Validated);
            let mut changed = program.clone();
            for fact in &mut changed.store.scheme_body_facts {
                if [comprehension, declaration, read].contains(&(fact.instruction as usize)) {
                    assert_eq!(changed.store.scheme_types[fact.ty().unwrap().index()].tag, FullSchemeTypeTag::List);
                    let mut validated = source_type;
                    validated.first = fact.ty().unwrap().raw();
                    let ty = SchemeTypeId::new(changed.store.scheme_types.len()).unwrap();
                    fact.value = match fact.value {
                        super::super::super::schemes::FullSchemeBodyFactValue::Expression(_) => super::super::super::schemes::FullSchemeBodyFactValue::Expression(ty),
                        super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(_) => super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(ty),
                        super::super::super::schemes::FullSchemeBodyFactValue::LocalMutable(_) => super::super::super::schemes::FullSchemeBodyFactValue::LocalMutable(ty),
                        _ => panic!("the selected fact has an expression or local type"),
                    };
                    changed.store.scheme_types.push(validated);
                }
            }
            assert_eq!(program.store.scheme_types[source.index()], changed.store.scheme_types[source.index()]);
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic comprehension cannot establish its claimed validation");
        }
    }

    #[test]
    fn generic_iteration_record_targets_authenticate_actual_field_domains() {
        let program = prepare("pure keep(value, other) { let {item: copy, ..} = {item: value, other}; let _ = copy; value }");
        let (owner, _) = generic_owner(&program);
        let declaration = program.store.function_instruction_range(owner).unwrap().find(|instruction| program.store.tags[*instruction] == super::super::super::FullTag::StmtLetRecord && program.store.scheme_body_facts.iter().any(|fact| fact.instruction as usize == *instruction && fact.kind() == FullSchemeBodyFactKind::LocalImmutable)).unwrap();
        let mut changed = program.clone();
        let words = changed.store.data[declaration].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(changed.store.extra[words.start + 1], 1);
        assert_eq!(changed.store.extra[words.start + 2], 1);
        changed.store.extra[words.start + 3] = program.symbol_owner().with_current(|| Name::intern("other").symbol().raw());
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_iteration_record_declarations_require_unique_complete_evidence() {
        let program = prepare("pure keep(value) { let {item: copy} = {item: value}; copy }");
        let (_, scheme) = generic_owner(&program);
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.kind() == FullSchemeBodyFactKind::LocalImmutable && program.store.tags[fact.instruction as usize] == super::super::super::FullTag::StmtLetRecord).unwrap();
        let mut missing = program.clone();
        missing.store.scheme_body_facts[fact].value = super::super::super::schemes::FullSchemeBodyFactValue::Expression(missing.store.scheme_body_facts[fact].ty().unwrap());
        assert_eq!(FullVerifier::verify(&missing).unwrap_err().message, "generic body fact has an invalid instruction kind");
        let mut changed = program.clone();
        let mut conflicting = program.store.scheme_body_facts[fact];
        conflicting.value = super::super::super::schemes::FullSchemeBodyFactValue::LocalMutable(conflicting.ty().unwrap());
        append_scheme_body_fact(&mut changed, scheme, conflicting);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic local declaration fact is duplicated");
    }

    #[test]
    fn generic_iteration_record_mutability_and_all_writers_are_authenticated() {
        let program = prepare("pure keep(value, other) { var {item: copy} = {item: value}; copy = value; value }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let writer = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Assign { value, .. } | schema::StmtView::AssignPath { value, .. }) => Some(value.raw() as usize), _ => None,
        }).unwrap();
        let changed = retarget_comprehension_operand(&program, owner, scheme, writer, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "storage assignment disagrees with its sealed operation");
        let mut immutable = program.clone();
        let declaration = immutable.store.scheme_body_facts.iter_mut().find(|fact| fact.kind() == FullSchemeBodyFactKind::LocalMutable).unwrap();
        declaration.value = super::super::super::schemes::FullSchemeBodyFactValue::LocalImmutable(declaration.ty().unwrap());
        assert_eq!(FullVerifier::verify(&immutable).unwrap_err().message, "generic assignment does not target a mutable declaration");
    }

    #[test]
    fn generic_iteration_loop_bindings_are_immutable_and_lexically_owned() {
        let program = prepare("pure keep(value) { var result = value; for item in [value] { result = item }; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let slot = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::ForRecord { target: super::super::super::decode::CompTargetView::Slot(slot), .. }) => Some(slot), _ => None,
        }).unwrap();
        let writer = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { .. } | schema::StmtView::AssignPath { .. }))).unwrap();
        let mut assigned = program.clone();
        let words = assigned.store.data[writer].range().bounds(assigned.store.extra.len()).unwrap();
        assigned.store.extra[words.start] = slot as u32;
        assert_eq!(FullVerifier::verify(&assigned).unwrap_err().message, "generic assignment does not target a mutable declaration");
        let tail = range.filter_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::Return { value }) => Some(value.raw() as usize), _ => None }).last().unwrap();
        assert!(matches!(decoder.expression_view(tail).unwrap(), schema::ExprView::Param(0)));
        let mut escaped = program.clone();
        let words = escaped.store.data[tail].range().bounds(escaped.store.extra.len()).unwrap();
        escaped.store.extra[words.start] = slot as u32;
        assert_eq!(FullVerifier::verify(&escaped).unwrap_err().message, "generic body reads an uninitialized slot");
    }

    #[test]
    fn generic_iteration_actual_item_domains_authenticate_the_loop_binder() {
        let program = prepare("pure keep(value, other) { let rows = [value]; let spare = [other]; var result = value; for item in rows { result = item }; result }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let iter = range.clone().find_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::ForRecord { iter, .. }) => Some(iter.raw() as usize), _ => None }).unwrap();
        let (declaration, initializer) = record_operand_binding(&program, owner, iter);
        let schema::ExprView::Param(rows_slot) = decoder.expression_view(initializer).unwrap() else { panic!("the loop source reads its declared list") };
        let (spare_slot, spare_type) = range.clone().filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if slot != rows_slot => {
                let fact = program.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == value.raw() as usize)?;
                let ty = program.store.scheme_types[fact.ty().unwrap().index()];
                (ty.tag == FullSchemeTypeTag::List).then_some((slot, ty))
            }
            _ => None,
        }).find(|(_, ty)| {
            let child = program.store.scheme_types[SchemeTypeId::from_raw(ty.first).unwrap().index()];
            child.tag == FullSchemeTypeTag::Parameter && child.first == 1
        }).unwrap();
        let actual_item = program.store.scheme_types[SchemeTypeId::from_raw(spare_type.first).unwrap().index()];
        let mut changed = program.clone();
        let words = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = spare_slot as u32;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, iter].contains(&(fact.instruction as usize)) {
                let list = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(list.tag, FullSchemeTypeTag::List);
                let item = &mut changed.store.scheme_types[SchemeTypeId::from_raw(list.first).unwrap().index()];
                assert_eq!(item.tag, FullSchemeTypeTag::Parameter);
                item.first = actual_item.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_iteration_stream_error_sources_must_fit_the_owner_boundary() {
        let mut program = prepare("error First = Missing\nstream safe() [] -> Stream[Int] { yield 1 }\nstream failing() [error] -> Stream[Int] { yield [1][9] }\nproc keep(marker, result: Result[Int, First]) [error] -> Result[Int, First] { for item in safe() { let _ = item }; result }");
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        let (owner, scheme_id) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Call { .. } | schema::ExprView::DirectPureCall { .. }))).unwrap();
        let failing = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "failing").unwrap();
        let mut changed = program.clone();
        let words = changed.store.data[call].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = IrFunctionId::new(failing).unwrap().raw();
        let selected = changed.store.checked_call_targets.iter_mut().find(|target| target.instruction as usize == call).unwrap();
        selected.function = IrFunctionId::new(failing).unwrap();
        let changed_decoder = decoder_for_function(&changed.store, owner).unwrap();
        let (schema::ExprView::Call { function, .. } | schema::ExprView::DirectPureCall { function, .. }) = changed_decoder.expression_view(call).unwrap() else { panic!("the source retains its selected call") };
        assert_eq!(function.id.index(), failing);
        assert_eq!(changed.store.checked_call_targets.iter().find(|target| target.instruction as usize == call).unwrap().function.index(), failing);
        let effects = super::super::super::verify_effects::function_effects(&changed.store, failing).unwrap().unwrap();
        assert!(effects.contains(&crate::syntax::node::Effect::Error));
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme_id.index()].as_ref().unwrap();
        let scheme = program.store.schemes[scheme_id.index()];
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        let owner_return = decode_scheme_type(&program.store, scope, scheme.return_type, &mut budget, 0).unwrap();
        let actual_error = match &owner_return {
            SchemeType::Result(_, error) => error.closed_ground_type().unwrap(),
            SchemeType::Ground(Type::Result(_, error)) => (**error).clone(),
            _ => panic!("the actual owner has a result boundary: {owner_return:?}"),
        };
        let params = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let declared_result = decode_scheme_type(&program.store, scope, program.store.scheme_params[params.start + 1].ty, &mut budget, 0).unwrap().closed_ground_type().unwrap();
        let Type::Result(_, first) = declared_result else { panic!("the source formal retains its declared First boundary") };
        assert_eq!(actual_error, *first, "actual owner: {owner_return:?}, changed target effects: {effects:?}");
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic propagated error disagrees with its owner boundary");
    }

    #[test]
    fn generic_iteration_result_source_errors_must_fit_the_owner_boundary() {
        let program = prepare("error First = Missing\nerror Second = Missing\npure keep(marker, rows: Result[List[Int], First], other: Result[List[Int], Second]) -> Result[Int, First] { for item in rows { let _ = item }; Ok(7) }");
        let (owner, scheme) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let iter = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::ForRecord { iter, .. }) => Some(iter.raw() as usize), _ => None,
        }).unwrap();
        let (declaration, initializer, read) = guarded_receiver_source(&program, owner, iter);
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::Result);
        let error = program.store.scheme_types[SchemeTypeId::from_raw(wrong.second).unwrap().index()];
        let mut changed = program.clone();
        let payload = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(payload.len(), 1);
        changed.store.extra[payload.start] = 2;
        for fact in &changed.store.scheme_body_facts {
            if [declaration, initializer, read].contains(&(fact.instruction as usize)) {
                let result = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(result.tag, FullSchemeTypeTag::Result);
                let actual_error = &mut changed.store.scheme_types[SchemeTypeId::from_raw(result.second).unwrap().index()];
                assert_eq!(actual_error.tag, error.tag);
                actual_error.first = error.first;
                actual_error.second = error.second;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic propagated error disagrees with its owner boundary");
    }

    #[test]
    fn generic_iteration_map_arguments_preserve_actual_key_and_value_domains() {
        for (parameters, literal, from, to) in [
            ("key: Str, wrong: Int", "{[key]: 1}", 0, 1),
            ("number: Int, wrong: Str", "{[\"key\"]: number}", 0, 1),
        ] {
            let program = prepare(&format!("pure identity(value) {{ value }}\npure selected({parameters}) -> Map[Str, Int] {{ identity({literal}) }}"));
            let owner = program.store.functions.iter().enumerate().find(|(_, function)| program.store.string(function.name).unwrap() == "selected").map(|(owner, _)| owner).unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let operand = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == from)).unwrap();
            let mut changed = program.clone();
            let words = changed.store.data[operand].range().bounds(changed.store.extra.len()).unwrap();
            changed.store.extra[words.start] = to as u32;
            changed.store.checked_expr_types.retain(|fact| fact.instruction as usize != operand);
            assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic call argument does not match its checked parameter slot");
        }
        prepare("pure identity(value) { value }\npure selected(rows: Map[Str, Int]) -> Map[Str, Int] { identity({[\"first\"]: 1, ...rows, [\"last\"]: 2}) }");
    }

    fn argument_default_operand(program: &FullProgram, owner: usize) -> (usize, usize, BTreeSet<usize>) {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let root = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::DefaultParameter { value, .. }) => Some(value.raw() as usize), _ => None,
        }).unwrap();
        let mut pending = vec![root];
        let mut owned = BTreeSet::new();
        let mut literal = None;
        while let Some(instruction) = pending.pop() {
            assert!(owned.insert(instruction));
            match decoder.expression_view(instruction).unwrap() {
                schema::ExprView::ValueBlock { mut body, .. } => for statement in &mut body {
                    let statement = statement.unwrap().raw() as usize;
                    assert!(owned.insert(statement));
                    let (schema::StmtView::Let { value, .. } | schema::StmtView::Value { value }) = decoder.statement_view(statement).unwrap() else { panic!("the default retains only its ANF declarations and value") };
                    pending.push(value.raw() as usize);
                },
                schema::ExprView::Bool(_) => assert!(literal.replace(instruction).is_none()),
                schema::ExprView::Param(_) => {},
                _ => panic!("the default fixture has one authentic Bool producer"),
            }
        }
        (root, literal.unwrap(), owned)
    }

    #[test]
    fn generic_arguments_defaults_authenticate_actual_values_and_scope() {
        let program = prepare("pure choose(value, flag: Bool = false) { let _ = \"wrong\"; value }");
        let (owner, scheme) = generic_owner(&program);
        let (root, literal, owned) = argument_default_operand(&program, owner);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let wrong = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Str(_)))).unwrap();
        let wrong_type = program.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == wrong).unwrap().ty().unwrap();
        let wrong_node = program.store.scheme_types[wrong_type.index()];
        assert_eq!(wrong_node.tag, FullSchemeTypeTag::Ground);
        let mut changed = program.clone();
        changed.store.tags[literal] = program.store.tags[wrong];
        changed.store.data[literal] = program.store.data[wrong];
        for fact in &program.store.scheme_body_facts {
            if owned.contains(&(fact.instruction as usize)) {
                let node = &mut changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, FullSchemeTypeTag::Ground);
                node.first = wrong_node.first;
            }
        }
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let scope = scopes[scheme.index()].as_ref().unwrap();
        let mut budget = SchemeInstantiationBudget::new(&changed.store);
        let root_type = changed.store.scheme_body_facts.iter().find(|fact| fact.instruction as usize == root).unwrap().ty().unwrap();
        assert_eq!(decode_scheme_type(&changed.store, scope, root_type, &mut budget, 0).unwrap().closed_ground_type(), Some(Type::Str));
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic default value disagrees with its parameter");
        let mut escaped = program.clone();
        escaped.store.tags[literal] = super::super::super::FullTag::ExprParam;
        let start = escaped.store.extra.len() as u32;
        escaped.store.extra.push(1);
        escaped.store.data[literal] = crate::runtime::eval::indexed::IrData::new(start, 1);
        assert_eq!(FullVerifier::verify(&escaped).unwrap_err().message, "generic body reads an uninitialized slot");
    }

    #[test]
    fn generic_arguments_default_entries_require_unique_matching_parameters() {
        let program = prepare("pure choose(value, first: Bool = false, second: Bool = true) { let _ = first; let _ = second; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let entries = program.store.function_instruction_range(owner).unwrap().filter(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::DefaultParameter { .. }))).collect::<Vec<_>>();
        assert_eq!(entries.len(), 2);
        let mut changed = program.clone();
        let words = changed.store.data[entries[1]].range().bounds(changed.store.extra.len()).unwrap();
        assert_eq!(changed.store.extra[words.start], 2);
        changed.store.extra[words.start] = 1;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "parameter default entry does not match its parameter");
        let mut missing = program.clone();
        let parameter = program.store.functions[owner].params.start as usize + 1;
        missing.store.params[parameter].flags &= !4;
        assert_eq!(FullVerifier::verify(&missing).unwrap_err().message, "generic default parameter requires an expression entry");
    }

    #[test]
    fn generic_arguments_actual_payloads_must_fit_the_selected_scheme() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure head(value, ...items: List[Int]) { let _ = items; value }\npure call(value, other) { let _ = other; head(value, 1, 2) }");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "call").unwrap();
        let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("the caller retains its independent payload binders") };
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let argument = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Call { mut args, .. } | schema::ExprView::DirectPureCall { mut args, .. }) => match args.next().unwrap().unwrap() { super::super::super::decode::CallArgView::Single(value) => Some(value.raw() as usize), _ => None },
            _ => None,
        }).unwrap();
        let changed = retarget_record_operand(&program, owner, scheme, argument, 0, 1);
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic call argument does not match its checked scheme fact");
    }

    #[test]
    fn generic_arguments_actual_splices_must_fit_the_rest_domain() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare("pure head(value, ...items: List[Int]) { let _ = items; value }\npure call(value, items: List[Int], wrong: List[Str]) { let _ = wrong; head(value, @items) }");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "call").unwrap();
        let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("the caller retains its actual rest domains") };
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let argument = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Call { args, .. } | schema::ExprView::DirectPureCall { args, .. }) => args.filter_map(|arg| match arg.unwrap() { super::super::super::decode::CallArgView::Splice(value) => Some(value.raw() as usize), _ => None }).next(),
            _ => None,
        }).unwrap();
        let (declaration, initializer) = record_operand_binding(&program, owner, argument);
        assert!(matches!(decoder.expression_view(initializer).unwrap(), schema::ExprView::Param(1)));
        let parameters = program.store.schemes[scheme.index()].params.bounds(program.store.scheme_params.len()).unwrap();
        let wrong = program.store.scheme_types[program.store.scheme_params[parameters.start + 2].ty.index()];
        assert_eq!(wrong.tag, FullSchemeTypeTag::List);
        let wrong_item = program.store.scheme_types[SchemeTypeId::from_raw(wrong.first).unwrap().index()];
        assert_eq!(wrong_item.tag, FullSchemeTypeTag::Ground);
        let mut changed = program.clone();
        let words = changed.store.data[initializer].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = 2;
        for fact in &program.store.scheme_body_facts {
            if [argument, declaration, initializer].contains(&(fact.instruction as usize)) {
                let node = changed.store.scheme_types[fact.ty().unwrap().index()];
                assert_eq!(node.tag, FullSchemeTypeTag::List);
                let item = &mut changed.store.scheme_types[SchemeTypeId::from_raw(node.first).unwrap().index()];
                assert_eq!(item.tag, FullSchemeTypeTag::Ground);
                item.first = wrong_item.first;
            }
        }
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "generic call argument does not match its checked scheme fact");
    }

    #[test]
    fn generic_arguments_default_calls_keep_the_owner_effect_ceiling() {
        let program = prepare("proc ordinary() [error] -> Int { 7 }\nproc environmental() [env] -> Int { let _ = env.get(\"XSH_GENERIC_DEFAULT\"); 7 }\nproc choose(value, count: Int = ordinary()) [error] { let _ = count; value }");
        let (owner, _) = generic_owner(&program);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Call { .. }))).unwrap();
        let environmental = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "environmental").unwrap();
        let schema::ExprView::Call { function, .. } = decoder.expression_view(call).unwrap() else { unreachable!() };
        assert_eq!(program.store.string(program.store.functions[function.id.index()].name).unwrap(), "ordinary");
        let mut changed = program.clone();
        let words = changed.store.data[call].range().bounds(changed.store.extra.len()).unwrap();
        changed.store.extra[words.start] = IrFunctionId::new(environmental).unwrap().raw();
        changed.store.checked_call_targets.iter_mut().find(|target| target.instruction as usize == call).unwrap().function = IrFunctionId::new(environmental).unwrap();
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, format!("executable operation requires effect env outside its owner contract: executable operation requires effects outside its owner contract at callable {owner}, instruction {call} ExprCall"));
    }


    fn guarded_record_fixture() -> FullProgram {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-record-field-guards.xsh")).unwrap();
        prepare(&source)
    }

    #[test]
    fn copied_record_guards_authenticate_scope_and_field_sources() {
        let mut program = prepare(r#"
type Options = {mode: Str, table: Bool, archive: Str?, input_archive: Str?}
proc usage_failure(message: Str, code: Int) [process] -> Unit { exit code }
proc validate(opts) [process] -> Options {
  var checked = opts
  if opts.mode == "" {
    if opts.table { checked = {...checked, mode: "in"} } else { usage_failure("mode", 2) }
  }
  if checked.mode == "in" {
    if checked.archive != null and checked.input_archive != null { usage_failure("both", 2) }
    if checked.input_archive != null { checked = {...checked, archive: checked.input_archive} }
  }
  checked
}
let value = validate({mode: "in", table: false, archive: null, input_archive: "input"})
assert value.archive == "input"
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "validate").unwrap();
        let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("validate retains its generic contract") };
        let range = program.store.scheme(scheme).unwrap().guards.bounds(program.store.scheme_guards.len()).unwrap();
        let nested = range.clone().find(|&index| program.store.scheme_guards[index].parent != super::super::super::IR_NONE).unwrap();
        let mut wrong_parent = program.clone();
        wrong_parent.store.scheme_guards[nested].parent = super::super::super::IR_NONE;
        assert!(FullVerifier::verify(&wrong_parent).is_err());
        let other = range.clone().find(|&index| index != nested).unwrap();
        let mut wrong_source = program.clone();
        wrong_source.store.scheme_guards[nested].source_instruction = program.store.scheme_guards[other].source_instruction;
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let field = range.clone().rev().find_map(|index| {
            let mut instruction = program.store.scheme_guards[index].source_instruction as usize;
            for _ in program.store.function_instruction_range(owner).unwrap() {
                match decoder.expression_view(instruction).ok()? {
                    schema::ExprView::Field { name, .. } if name == "input_archive" => return Some(instruction),
                    schema::ExprView::Param(slot) => {
                        instruction = program.store.function_instruction_range(owner).unwrap().find_map(|candidate| match decoder.statement_view(candidate) {
                            Ok(schema::StmtView::Let { slot: declared, value, .. }) if declared == slot => Some(value.raw() as usize),
                            _ => None,
                        })?;
                    }
                    schema::ExprView::ValueBlock { mut body, .. } => instruction = decoder.checked_block_tail_expression(&mut body).ok()?,
                    _ => return None,
                }
            }
            None
        }).unwrap();
        let archive = program.symbol_owner().intern("archive").symbol().raw();
        let mut wrong_field = program.clone();
        let words = wrong_field.store.data[field].range().bounds(wrong_field.store.extra.len()).unwrap();
        wrong_field.store.extra[words.start + 1] = archive;
        assert!(FullVerifier::verify(&wrong_field).is_err());
    }

    #[test]
    fn inferred_record_field_guard_rejects_a_different_field() {
        let program = prepare(r#"
pure label(row) -> Str {
  if row.node != null { let _ = row.other; f"{row.node}" } else { "none" }
}
let node: Str? = "node"
let other: Str? = null
print (label({node: node, other: other}))
"#);
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "label").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let fields = program.store.function_instruction_range(owner).unwrap().filter(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Field { name, .. }) if name == "node")).collect::<Vec<_>>();
        assert_eq!(fields.len(), 2);
        let other = program.symbol_owner().intern("other").symbol().raw();
        let mut forged = program.clone();
        forged.store.in_place.take();
        let words = forged.store.data[fields[1]].range().bounds(forged.store.extra.len()).unwrap();
        forged.store.extra[words.start + 1] = other;
        assert!(FullVerifier::verify(&forged).is_err());
    }

    #[test]
    fn inferred_record_field_continuation_rejects_opposite_guard() {
        let mut program = prepare(r#"
proc label(row) {
  if row.node == null { return }
  print f"{row.node}"
}
let node: Str? = "value"
label({node: node})
assert 1 != 2
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "label").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let comparison = program.store.function_instruction_range(owner).unwrap().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq, .. }))).unwrap();
        let words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let unequal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Ne).unwrap();
        program.store.extra[words.start] = unequal as u32;
        assert!(FullVerifier::verify(&program).is_err());
    }

    fn guarded_record_fact(program: &FullProgram, name: &str, narrowed: bool) -> usize {
        let _symbols = program.symbol_owner().enter();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("the record reader retains its generic marker") };
        let scope = scopes[scheme.index()].as_ref().unwrap();
        let mut budget = SchemeInstantiationBudget::new(&program.store);
        program.store.scheme_body_facts.iter().position(|fact| {
            if fact.function.index() != owner || fact.kind() != FullSchemeBodyFactKind::Expression
                || !matches!(decoder.expression_view(fact.instruction as usize), Ok(schema::ExprView::Param(_))) { return false; }
            let Some(Type::Record(fields)) = decode_scheme_type(&program.store, scope, fact.ty().unwrap(), &mut budget, 0).unwrap().closed_ground_type() else { return false };
            matches!(fields.get(&program.symbol_owner().intern("diagnostic")), Some(Type::Str)) == narrowed
                && fields.contains_key(&program.symbol_owner().intern("diagnostic"))
        }).unwrap()
    }

    #[test]
    fn generic_record_field_guards_authenticate_physical_field_and_condition() {
        let program = guarded_record_fixture();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "record_guard").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let field = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Field { name, .. }) if name == "diagnostic")).unwrap();
        let other = program.symbol_owner().intern("other").symbol().raw();
        let mut wrong_field = program.clone();
        wrong_field.store.in_place.take();
        let words = wrong_field.store.data[field].range().bounds(wrong_field.store.extra.len()).unwrap();
        wrong_field.store.extra[words.start + 1] = other;
        assert!(matches!(decoder_for_function(&wrong_field.store, owner).unwrap().expression_view(field).unwrap(), schema::ExprView::Field { name, .. } if name == "other"));
        assert!(FullVerifier::verify(&wrong_field).is_err());
        let read = program.store.scheme_body_facts[guarded_record_fact(&program, "record_guard", true)].instruction as usize;
        let mut wrong_root = program.clone();
        wrong_root.store.in_place.take();
        let words = wrong_root.store.data[read].range().bounds(wrong_root.store.extra.len()).unwrap();
        assert_eq!(wrong_root.store.extra[words.start], 1);
        wrong_root.store.extra[words.start] = 2;
        assert!(FullVerifier::verify(&wrong_root).is_err());
        let condition = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprMatch).unwrap();
        let schema::ExprView::MatchExpr { value, mut arms, .. } = decoder.expression_view(condition).unwrap() else { unreachable!() };
        let (_, _, absent) = arms.next().unwrap().unwrap();
        let mut null_succeeds = program.clone();
        null_succeeds.store.in_place.take();
        let words = null_succeeds.store.data[absent.raw() as usize].range().bounds(null_succeeds.store.extra.len()).unwrap();
        null_succeeds.store.extra[words.start] = 1;
        assert!(FullVerifier::verify(&null_succeeds).is_err());
        let foreign_owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "typed_record_guard").unwrap();
        let foreign_decoder = decoder_for_function(&program.store, foreign_owner).unwrap();
        let foreign = program.store.function_instruction_range(foreign_owner).unwrap().find(|&instruction| matches!(foreign_decoder.expression_view(instruction), Ok(schema::ExprView::Field { name, .. }) if name == "diagnostic")).unwrap();
        let mut escaped = program.clone();
        escaped.store.in_place.take();
        let words = escaped.store.data[condition].range().bounds(escaped.store.extra.len()).unwrap();
        assert_eq!(escaped.store.extra[words.start], value.raw());
        escaped.store.extra[words.start] = foreign as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
    }

    #[test]
    fn generic_record_field_guards_reject_nonoptional_type_changes() {
        let program = guarded_record_fixture();
        let fact = guarded_record_fact(&program, "record_guard", true);
        let record = program.store.scheme_body_facts[fact].ty().unwrap();
        let counts = record_field_type(&program.store, record, "counts");
        let unsigned = record_field_type(&program.store, counts, "bytes");
        let node = program.store.scheme_types[unsigned.index()];
        assert_eq!(node.tag, FullSchemeTypeTag::Ground);
        assert_eq!(program.store.semantic.to_type(super::super::TypeId::from_raw(node.first).unwrap()).unwrap(), Type::UInt);
        let typed = program.store.functions.iter().find(|function| program.store.string(function.name).unwrap() == "typed_record_guard").unwrap();
        let FullCallableContract::Ground(signature) = typed.contract else { unreachable!() };
        let (_, signed, _) = program.store.semantic.signature_param(signature, 0).unwrap();
        assert_eq!(program.store.semantic.to_type(signed).unwrap(), Type::Int);
        let mut changed = program.clone();
        changed.store.in_place.take();
        changed.store.scheme_types[unsigned.index()].first = signed.raw();
        assert!(FullVerifier::verify(&changed).is_err());
    }

    fn guarded_record_carriers(program: &FullProgram, owner: usize, base: usize) -> ([usize; 3], usize, usize) {
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::Param(generated_slot) = decoder.expression_view(base).unwrap() else { panic!("field base is its evaluated record temporary") };
        let writers = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if slot == generated_slot => Some((instruction, value.raw() as usize)),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(writers.len(), 1);
        let (declaration, raw) = writers[0];
        let schema::ExprView::Param(source_slot) = decoder.expression_view(raw).unwrap() else { panic!("the record temporary reads the actual mutable source") };
        assert_ne!(source_slot, generated_slot);
        let facts = [raw, declaration, base].map(|instruction| program.store.scheme_body_facts.iter().position(|fact| {
            fact.function.index() == owner && fact.instruction as usize == instruction
                && fact.kind() == if instruction == declaration { FullSchemeBodyFactKind::LocalImmutable } else { FullSchemeBodyFactKind::Expression }
        }).unwrap());
        (facts, source_slot, generated_slot)
    }

    #[test]
    fn guarded_outputs_authenticate_branch_types_polarity_and_prepared_results() {
        let mut program = prepare(r#"
pure selected(value) { if value != null { value + 1 } else { null } }
proc driver() [error] -> Result[Unit, Error] {
    let present: Int? = 1
    assert selected(2) == 3
    assert selected(present) == 2
    assert selected(null) == null
    Ok()
}
driver()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("the conditional output retains its source contract") };
        let root = program.store.scheme(id).unwrap();
        let guards = root.guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(guards.len(), 1);
        let output = program.store.scheme_guards[guards.start].output.unwrap();
        let outward = program.store.scheme_types[output.outward.index()];
        assert_eq!(outward.tag, FullSchemeTypeTag::Parameter);
        let cold = || { let changed = program.clone(); assert!(changed.store.in_place.get().is_none()); changed };
        let rejects = |label, changed: FullProgram, expected: &str| {
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert_eq!(error.message, expected, "{label}: {error:?}");
        };
        let mut polarity = cold();
        polarity.store.scheme_guards[guards.start].output.as_mut().unwrap().nonnull_when = !output.nonnull_when;
        rejects("a necessary guard is not an opposite result selector", polarity, "guarded output condition does not exactly classify its source");
        let mut branches = cold();
        let changed = branches.store.scheme_guards[guards.start].output.as_mut().unwrap();
        std::mem::swap(&mut changed.present, &mut changed.absent);
        rejects("live and absent outputs must retain their actual branch producers", branches, "guarded output branches disagree with their actual producers");
        let mut escaped = cold();
        let guard = &mut escaped.store.scheme_guards[guards.start];
        std::mem::swap(&mut guard.view, &mut guard.output.as_mut().unwrap().outward);
        rejects("a computed parent output cannot become a guard-local payload", escaped, "guard-local binder is outside its active scope");
        let sites = program.store.checked_call_targets.iter().filter(|site| site.function.index() == owner).collect::<Vec<_>>();
        assert_eq!(sites.len(), 3);
        let results = sites.into_iter().map(|site| {
            let instance = program.store.call_instantiations.iter().find(|instance| instance.instruction == site.instruction).unwrap();
            let mut arguments = instance.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
            arguments.find(|&index| program.store.call_type_arguments[index].binder == outward.first).unwrap()
        }).collect::<Vec<_>>();
        let types = results.iter().map(|&index| program.store.call_type_arguments[index].ty).collect::<Vec<_>>();
        assert!(types.iter().enumerate().all(|(index, ty)| types.iter().skip(index + 1).all(|other| ty != other)));
        for index in [0, 1] {
            let mut result = cold();
            result.store.call_type_arguments[results[index]].ty = types[2];
            result.store.call_type_arguments[results[2]].ty = types[index];
            rejects("prepared outputs must follow actual plain, Optional, and Null sources", result, "guard output disagrees with its actual selected branch types");
        }
    }

    #[test]
    fn forwarded_guarded_outputs_keep_result_evidence_in_the_actual_callable_namespace() {
        let mut program = prepare(r#"
pure selected(value) { if value != null { value + 1 } else { null } }
pure relay(value) { selected(value) }
pure repeated(value) { relay(value) }
proc driver() [error] -> Result[Unit, Error] {
    let present: Int? = 1
    assert repeated(2) == 3
    assert repeated(present) == 2
    assert repeated(null) == null
    Ok()
}
driver()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = |name| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let repeated = owner("repeated");
        let relay = owner("relay");
        let scheme = |owner: usize| match program.store.functions[owner].contract { FullCallableContract::Scheme(id) => id, _ => panic!("forwarded outputs retain their source contract") };
        let repeated_id = scheme(repeated);
        let relay_id = scheme(relay);
        assert_ne!(repeated_id, relay_id);
        let repeated_root = program.store.scheme(repeated_id).unwrap();
        let relay_root = program.store.scheme(relay_id).unwrap();
        let result_binder = program.store.scheme_types[repeated_root.return_type.index()];
        assert_eq!(result_binder.tag, FullSchemeTypeTag::Parameter);
        assert_eq!(program.store.scheme_types[relay_root.return_type.index()].first, result_binder.first);
        assert_eq!(repeated_root.type_parameters.len, relay_root.type_parameters.len);
        let calls = program.store.checked_call_targets.iter().filter(|site| site.function.index() == repeated).collect::<Vec<_>>();
        assert_eq!(calls.len(), 3);
        let results = calls.iter().map(|site| {
            let instance = program.store.call_instantiations.iter().find(|instance| instance.instruction == site.instruction).unwrap();
            let mut arguments = instance.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
            arguments.find(|&index| program.store.call_type_arguments[index].binder == result_binder.first).unwrap()
        }).collect::<Vec<_>>();
        let types = results.iter().map(|&index| program.store.call_type_arguments[index].ty).collect::<Vec<_>>();
        assert!(types.iter().enumerate().all(|(index, ty)| types.iter().skip(index + 1).all(|other| ty != other)));
        for index in [0, 1] {
            let mut changed = program.clone();
            assert!(changed.store.in_place.get().is_none());
            changed.store.call_type_arguments[results[index]].ty = types[2];
            changed.store.call_type_arguments[results[2]].ty = types[index];
            let error = FullVerifier::verify(&changed).unwrap_err();
            assert_eq!(error.message, "guard output disagrees with its actual selected branch types");
        }
        let site = program.store.checked_call_targets.iter().find(|site| site.function.index() == owner("selected")).unwrap();
        let instance = program.store.call_instantiations.iter().find(|instance| instance.instruction == site.instruction).unwrap();
        let arguments = instance.arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap().collect::<Vec<_>>();
        assert_eq!(arguments.len(), 2);
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        let first = changed.store.call_type_arguments[arguments[0]].ty;
        changed.store.call_type_arguments[arguments[0]].ty = changed.store.call_type_arguments[arguments[1]].ty;
        changed.store.call_type_arguments[arguments[1]].ty = first;
        let error = FullVerifier::verify(&changed).unwrap_err();
        assert_eq!(error.message, "generic call argument does not match its checked scheme fact");
        let scopes = verify_function_schemes(&program.store, &mut effects::EffectCoverage::new(&program.store)).unwrap();
        let repeated_scope = scopes[repeated_id.index()].as_ref().unwrap();
        let relay_scope = scopes[relay_id.index()].as_ref().unwrap();
        let packet = program.invocation_applications(calls[0].instruction, repeated, &super::super::super::PreparedInvocationBindings::default()).unwrap();
        let range = repeated_root.guard_calls.bounds(program.store.scheme_guard_calls.len()).unwrap();
        assert_eq!(range.len(), 1);
        let call = program.store.scheme_guard_calls[range.start];
        let mut budget = super::super::SchemeInstantiationBudget::new(&program.store);
        let (_, evidence) = super::super::guard_calls::resolve_with_output_evidence(&program.store, call, 0, Arc::clone(&packet.substitution), &mut budget).unwrap();
        let error = evidence.unwrap().extend(relay_id, relay_scope, &mut super::super::SchemeBinderEvidence::default()).unwrap_err();
        assert_eq!(error.message, "guard output evidence belongs to another callable or lexical scope");
        let (_, evidence) = super::super::guard_calls::resolve_with_output_evidence(&program.store, call, 0, Arc::clone(&packet.substitution), &mut budget).unwrap();
        let mut checked = super::super::SchemeBinderEvidence::default();
        evidence.unwrap().extend(repeated_id, repeated_scope, &mut checked).unwrap();
        assert!(checked.types.contains(&(result_binder.first as usize)));
    }

    #[test]
    fn a_fallback_on_a_null_tested_field_authenticates_its_guard_polarity() {
        let mut program = prepare(r#"
pure bound(item) -> Bool { item.mark != null and (item.mark ?? -1) == 1 }
"#);
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "bound").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let comparison = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Ne, .. }))
        }).expect("the null test survives lowering");
        let comparison_words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Eq).unwrap();
        let mut flipped = program.clone();
        assert!(flipped.store.in_place.get().is_none());
        flipped.store.extra[comparison_words.start] = equal as u32;
        let error = FullVerifier::verify(&flipped).expect_err("the absent branch cannot own the payload");
        assert_eq!(error.message, "guard-local body fact has no dominating non-null source proof", "{error:?}");
    }

    #[test]
    fn a_whole_record_read_under_a_field_guard_authenticates_the_guarded_field() {
        let mut program = prepare(r#"
pure same(left, right) -> Bool { left == right }
pure label(opts) -> Str {
  let entry = {flag: "--mount", file: opts.mnt}
  if entry.file != null { let kept = entry; f"{kept.flag}={kept.file}" } else { "none" }
}
"#);
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "label").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let comparison = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Ne, .. }))
        }).expect("the null test survives lowering");
        let comparison_words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Eq).unwrap();
        let mut flipped = program.clone();
        assert!(flipped.store.in_place.get().is_none());
        flipped.store.extra[comparison_words.start] = equal as u32;
        let error = FullVerifier::verify(&flipped).expect_err("the absent branch cannot narrow the record field");
        assert_eq!(error.message, "guard-local body fact has no dominating non-null source proof", "{error:?}");
    }

    #[test]
    fn a_whole_record_read_after_a_write_cannot_claim_the_narrowed_record() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = prepare(r#"
pure label(opts) -> Str {
  var entry = {flag: "--mount", file: opts.mnt}
  if entry.file != null {
    let kept = entry
    entry = {flag: "--other", file: opts.mnt}
    f"{kept.flag}"
  } else { "none" }
}
"#);
        let mut accepted = program.clone();
        accepted.store.in_place.take();
        FullVerifier::verify(&accepted).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "label").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let lets = range.clone().filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) => Some((instruction, slot, value.raw() as usize)),
            _ => None,
        }).collect::<Vec<_>>();
        let param_slot = |value: usize| match decoder.expression_view(value) { Ok(schema::ExprView::Param(slot)) => Some(slot), _ => None };
        let record_slot = lets.iter().find(|(_, _, value)| program.store.tags[*value] == FullTag::ExprRecord).unwrap().1;
        let entry = lets.iter().find(|(_, _, value)| param_slot(*value) == Some(record_slot)).unwrap().1;
        let kept = lets.iter().filter(|(_, _, value)| param_slot(*value) == Some(entry)).nth(1).expect("the guarded whole-record read").0;
        let assign = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::StmtAssign).unwrap();
        let block = program.store.blocks.iter().position(|block| {
            let words = block.instructions.bounds(program.store.extra.len()).unwrap();
            program.store.extra[words.start + 1..words.end].contains(&(assign as u32)) && program.store.extra[words.start + 1..words.end].contains(&(kept as u32))
        }).expect("the guarded block holds the read and the write");
        let words = program.store.blocks[block].instructions.bounds(program.store.extra.len()).unwrap();
        let statements = program.store.extra[words.start + 1..words.end].to_vec();
        let (read_at, write_at) = (statements.iter().position(|&id| id as usize == kept).unwrap(), statements.iter().position(|&id| id as usize == assign).unwrap());
        assert!(read_at < write_at);
        let mut reordered = statements.clone();
        let moved = reordered.drain(read_at..read_at + 2).collect::<Vec<_>>();
        let write_at = write_at - moved.len();
        reordered.splice(write_at + 1..write_at + 1, moved);
        let mut forged = program.clone();
        forged.store.extra[words.start + 1..words.end].copy_from_slice(&reordered);
        forged.store.in_place.take();
        let error = FullVerifier::verify(&forged).expect_err("a record rewritten before the read is not narrowed");
        assert_eq!(error.message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn a_loop_local_cannot_redeclare_the_slot_a_null_guard_dominates() {
        let program = prepare(r#"
pure differs(left, right) -> Bool { left != right }
pure total(record) -> Int? {
  let id = record.id
  if id == null { return null }
  var sum = 0
  for index in range(3) { sum += id + index }
  sum
}
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "total").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let lets = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) => Some((instruction, slot, value.raw() as usize)),
            _ => None,
        }).collect::<Vec<_>>();
        let guarded = lets.iter().find(|(_, _, value)| program.store.tags[*value] == FullTag::ExprField).unwrap().1;
        let (inner, inner_slot, _) = *lets.last().unwrap();
        assert!(inner_slot > guarded);
        let words = program.store.data[inner].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(program.store.extra[words.start] as usize, inner_slot);
        let mut forged = program.clone();
        forged.store.in_place.take();
        forged.store.extra[words.start] = guarded as u32;
        let error = FullVerifier::verify(&forged).expect_err("the loop body cannot declare the guarded slot again");
        assert_eq!(error.message, "scoped producer declaration overwrites an active lexical slot");
    }

    #[test]
    fn a_snapshot_read_inside_a_loop_authenticates_its_dominating_null_guard() {
        let program = prepare(r#"
pure differs(left, right) -> Bool { left != right }
pure total(record) -> Int? {
  let id = record.id
  if id == null { return null }
  var sum = 0
  for index in range(3) { sum += id + index }
  sum
}
"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "total").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let comparison = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
            matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq, .. }))
        }).expect("the null test survives lowering");
        let comparison_words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let not_equal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Ne).unwrap();
        let mut flipped = program.clone();
        flipped.store.in_place.take();
        assert!(flipped.store.in_place.get().is_none());
        flipped.store.extra[comparison_words.start] = not_equal as u32;
        let error = FullVerifier::verify(&flipped).expect_err("the guard that exits on non-null cannot narrow the loop read");
        assert_eq!(error.message, "guard-local body fact has no dominating non-null source proof", "{error:?}");
    }

    #[test]
    fn guarded_requirements_authenticate_sources_polarity_scope_and_absence() {
        let mut program = prepare(r#"
pure selected(value, other) -> Str {
    let _ = other
    let _ = value != null
    if value == null { "absent" } else { f"{value}" }
}
proc observe() -> Result[Unit] {
    let present: Str? = "present"
    assert selected("plain", 7) == "plain"
    assert selected(present, 7) == "present"
    assert selected(null, 7) == "absent"
    Ok()
}
observe()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let FullCallableContract::Scheme(scheme_id) = program.store.functions[owner].contract else { panic!("selected retains its inferred source contract") };
        let scheme = *program.store.scheme(scheme_id).unwrap();
        let guards = scheme.guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(guards.len(), 1);
        let guard = program.store.scheme_guards[guards.start];
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut comparison = guard.comparison_instruction as usize;
        for _ in program.store.function_instruction_range(owner).unwrap() {
            match decoder.expression_view(comparison).unwrap() {
                schema::ExprView::ValueBlock { mut body, .. } => comparison = decoder.checked_block_tail_expression(&mut body).unwrap(),
                schema::ExprView::Param(slot) => {
                    let initializers = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.statement_view(instruction) {
                        Ok(schema::StmtView::Let { slot: declared, value, .. }) if declared == slot => Some(value.raw() as usize),
                        _ => None,
                    }).collect::<Vec<_>>();
                    assert_eq!(initializers.len(), 1);
                    comparison = initializers[0];
                },
                schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq, .. } => break,
                _ => panic!("the actual condition retains its null equality"),
            }
        }
        assert!(matches!(decoder.expression_view(comparison).unwrap(), schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Eq, .. }));
        let comparison_words = program.store.data[comparison].range().bounds(program.store.extra.len()).unwrap();
        let before = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let before_type = program.store.scheme_body_facts.iter().find(|fact| fact.function.index() == owner && fact.instruction as usize == before && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::Expression(_))).unwrap().ty().unwrap();
        let source_node = program.store.scheme_types[guard.source.index()];
        let other_node = program.store.scheme_types[before_type.index()];
        assert_eq!(source_node.tag, FullSchemeTypeTag::Parameter);
        assert_eq!(other_node.tag, FullSchemeTypeTag::Parameter);
        assert_ne!(source_node.first, other_node.first);
        let cold = || { let changed = program.clone(); assert!(changed.store.in_place.get().is_none()); changed };
        let rejects = |label, changed: FullProgram, expected: &str| {
            assert!(changed.store.in_place.get().is_none());
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert_eq!(error.message, expected, "{label}: {error:?}");
        };
        let mut polarity = cold();
        let unequal = program.store.binary_ops.iter().position(|operation| *operation == crate::syntax::node::BinaryOp::Ne).unwrap();
        polarity.store.extra[comparison_words.start] = unequal as u32;
        rejects("the opposite guard branch cannot own the payload", polarity, "guard-local body fact has no dominating non-null source proof");
        let mut source = cold();
        source.store.scheme_guards[guards.start].source_instruction = before as u32;
        source.store.scheme_types[guard.source.index()] = other_node;
        rejects("another binding cannot supply this guard", source, "guard comparison does not test its actual source for null");
        let mut before_guard = cold();
        let mut all_facts = Vec::new();
        for index in 0..before_guard.store.schemes.len() {
            let row = before_guard.store.schemes[index];
            let mut facts = program.store.scheme_body_facts[row.body_facts.bounds(program.store.scheme_body_facts.len()).unwrap()].to_vec();
            if index == scheme_id.index() {
                assert!(!facts.iter().any(|fact| fact.instruction as usize == before && matches!(fact.value, super::super::super::schemes::FullSchemeBodyFactValue::GuardScope(_))));
                facts.push(super::super::super::schemes::FullSchemeBodyFact { instruction: before as u32, function: IrFunctionId::new(owner).unwrap(), value: super::super::super::schemes::FullSchemeBodyFactValue::GuardScope(guard.id) });
                facts.sort_by_key(|fact| (fact.instruction, fact.kind() as u8));
            }
            let start = all_facts.len();
            all_facts.extend(facts);
            before_guard.store.schemes[index].body_facts = super::super::super::IrRange { start: start as u32, len: (all_facts.len() - start) as u32 };
        }
        before_guard.store.scheme_body_facts = all_facts;
        rejects("a read before the condition cannot claim guarded scope", before_guard, "guard-local body fact has no dominating non-null source proof");
        let mut absent = cold();
        let live = absent.store.call_guard_bindings.iter().position(|binding| matches!(binding, super::super::super::guard_schemes::FullGuardBinding::NonNull(_))).unwrap();
        let null = absent.store.call_guard_bindings.iter().position(|binding| matches!(binding, super::super::super::guard_schemes::FullGuardBinding::Null)).unwrap();
        absent.store.call_guard_bindings.swap(live, null);
        rejects("Null absence cannot be a live payload packet", absent, "guard call binding disagrees with its actual source classification");
        let mut escaped = cold();
        assert_eq!(escaped.store.scheme_types[guard.view.index()].tag, FullSchemeTypeTag::Parameter);
        assert_eq!(escaped.store.scheme_types[scheme.return_type.index()].tag, FullSchemeTypeTag::Ground);
        escaped.store.scheme_types.swap(guard.view.index(), scheme.return_type.index());
        rejects("a local payload cannot escape as the root return", escaped, "guard-local binder is outside its active scope");
    }

    #[test]
    fn guarded_runtime_packets_reject_other_callables_and_absent_scopes() {
        let mut program = prepare(r#"
pure first(value) -> Path { if value == null { p"/absent" } else { value.parent() } }
pure second(value) -> Path { if value == null { p"/absent" } else { value.parent() } }
proc observe() -> Result[Unit] {
    assert first(p"/first/child") == p"/first"
    assert second(p"/second/child") == p"/second"
    assert first(null) == p"/absent"
    Ok()
}
observe()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = |name| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let first = owner("first");
        let second = owner("second");
        let method = |owner| {
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Method { .. }))).unwrap() as u32
        };
        let calls = |target| program.store.checked_call_targets.iter().filter(|site| site.function.index() == target).map(|site| site.instruction).collect::<Vec<_>>();
        let mut first_packets = calls(first).into_iter().map(|call| program.invocation_applications(call, first, &super::super::super::PreparedInvocationBindings::default()).unwrap()).collect::<Vec<_>>();
        assert_eq!(first_packets.len(), 2);
        let second_packets = calls(second).into_iter().map(|call| program.invocation_applications(call, second, &super::super::super::PreparedInvocationBindings::default()).unwrap()).collect::<Vec<_>>();
        assert_eq!(second_packets.len(), 1);
        let scope = crate::sema::guarded_requirements::GuardScopeId::from_index(0).unwrap();
        let live = first_packets.iter().position(|packet| packet.layouts.guards[&scope].is_some()).unwrap();
        let live = first_packets.swap_remove(live);
        let absent = first_packets.pop().unwrap();
        program.invocation_at(IrFunctionId::new(first).unwrap().raw(), method(first), &live).unwrap();
        program.invocation_at(IrFunctionId::new(second).unwrap().raw(), method(second), &second_packets[0]).unwrap();
        let mut swapped = live.clone();
        let foreign_local = second_packets[0].layouts.guards[&scope].clone();
        assert!(foreign_local.is_some());
        Arc::make_mut(&mut swapped.layouts).guards.insert(scope, foreign_local);
        assert_eq!(program.invocation_at(IrFunctionId::new(first).unwrap().raw(), method(first), &swapped).unwrap_err().message, "prepared local invocation belongs to another callable or guard");
        assert_eq!(program.invocation_at(IrFunctionId::new(first).unwrap().raw(), method(first), &second_packets[0]).unwrap_err().message, "prepared invocation belongs to another callable or root");
        assert_eq!(program.invocation_at(IrFunctionId::new(first).unwrap().raw(), method(first), &absent).unwrap_err().message, "prepared guard scope is absent");
        let local = live.layouts.guards[&scope].as_ref().unwrap();
        assert_eq!(program.invocation_at(IrFunctionId::new(first).unwrap().raw(), method(first), local).unwrap_err().message, "prepared invocation belongs to another callable or root");
    }

    #[test]
    fn forwarded_guard_requirements_authenticate_call_origins_and_actual_absence() {
        let mut program = prepare(r#"
pure render(value) -> Str { if value == null { "" } else { f"{value}" } }
pure relay(left, right) -> Str {
    let first = render(left)
    let second = render(right)
    let _ = render("known")
    first + second
}
pure peer(left, right) -> Str {
    let first = render(left)
    let second = render(right)
    first + second
}
proc observe() -> Result[Unit] {
    assert relay("kept", null) == "kept"
    assert relay(null, "tail") == "tail"
    assert peer("left", "right") == "leftright"
    Ok()
}
observe()?
"#);
        use super::super::super::guard_schemes::{FullGuardBinding, FullGuardCallTarget};
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let scheme = |name| {
            let function = program.store.functions.iter().find(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let FullCallableContract::Scheme(id) = function.contract else { panic!("generic relay retains its source contract") };
            id
        };
        let relay_id = scheme("relay");
        let peer_id = scheme("peer");
        let relay = *program.store.scheme(relay_id).unwrap();
        let peer = *program.store.scheme(peer_id).unwrap();
        let calls = relay.guard_calls.bounds(program.store.scheme_guard_calls.len()).unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(peer.guard_calls.len, 2);
        let origins = [program.store.scheme_guard_calls[calls.start], program.store.scheme_guard_calls[calls.start + 1]];
        assert_ne!(origins[0].instruction, origins[1].instruction);
        let source_binding = |instruction| {
            let instance = program.store.call_instantiations.iter().find(|instance| instance.instruction == instruction).unwrap();
            let bindings = instance.arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap();
            assert_eq!(bindings.len(), 1);
            bindings.start
        };
        let links = [source_binding(origins[0].instruction), source_binding(origins[1].instruction)];
        assert_eq!(program.store.call_guard_bindings[links[0]], FullGuardBinding::Call(0));
        assert_eq!(program.store.call_guard_bindings[links[1]], FullGuardBinding::Call(1));
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "relay").unwrap();
        let constant = program.store.call_instantiations.iter().find(|instance| {
            program.store.function_instruction_range(owner).unwrap().contains(&(instance.instruction as usize))
                && instance.instruction != origins[0].instruction && instance.instruction != origins[1].instruction
                && instance.arguments.guard_bindings.len == 1
        }).unwrap().instruction;
        assert!(matches!(program.store.call_guard_bindings[source_binding(constant)], FullGuardBinding::NonNull(_)));
        let cold = || { let changed = program.clone(); assert!(changed.store.in_place.get().is_none()); changed };
        let rejects = |label, changed: FullProgram, expected: &str| {
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert_eq!(error.message, expected, "{label}: {error:?}");
        };
        let mut wrong_source = cold();
        wrong_source.store.scheme_guard_calls[calls.start].instruction = constant;
        rejects("another actual call cannot replace the residual source", wrong_source, "guard call origin disagrees with its actual target binding");
        let mut wrong_role = cold();
        wrong_role.store.scheme_guard_calls[calls.start].role = crate::sema::schemes::InstantiationRole::Value;
        rejects("an invocation cannot claim a value materialization origin", wrong_role, "guard call source has another physical role");
        let mut wrong_target = cold();
        wrong_target.store.scheme_guard_calls[calls.start].target = FullGuardCallTarget::Call(0);
        rejects("a physical callee guard cannot become a residual callee call", wrong_target, "guard call target call is out of bounds");
        let mut swapped_source = cold();
        swapped_source.store.scheme_guard_calls[calls.start].instruction = origins[1].instruction;
        swapped_source.store.scheme_guard_calls[calls.start + 1].instruction = origins[0].instruction;
        swapped_source.store.call_guard_bindings.swap(links[0], links[1]);
        rejects("coherent origin links cannot move a live packet onto actual Null", swapped_source, "guard call binding disagrees with its actual source classification");
        let mut foreign = cold();
        foreign.store.schemes[relay_id.index()].guard_calls = peer.guard_calls;
        foreign.store.schemes[peer_id.index()].guard_calls = relay.guard_calls;
        rejects("same call ordinals remain owned by their actual callable", foreign, "guard call source belongs to another callable or requirement scope");
    }

    #[test]
    fn known_guard_sources_under_a_symbolic_root_must_remain_forwarded() {
        let mut program = prepare(r#"
pure render(name, suffix) -> Str { if suffix != null { f"{name}:{suffix}" } else { f"{name}" } }
pure live(name, suffix: Str?) -> Str { render(name, suffix) }
pure absent(name) -> Str { render(name, null) }
proc observe() -> Result[Unit] {
    assert live("a", "gz") == "a:gz"
    assert live("a", null) == "a"
    assert absent("a") == "a"
    Ok()
}
observe()?
"#);
        use super::super::super::guard_schemes::FullGuardBinding;
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        for name in ["live", "absent"] {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let call = program.store.call_instantiations.iter().find(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_bindings.len == 1).unwrap();
            let binding = call.arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap().start;
            assert!(matches!(program.store.call_guard_bindings[binding], FullGuardBinding::Call(_)), "{name}");
            let mut concrete = program.clone();
            assert!(concrete.store.in_place.get().is_none());
            concrete.store.call_guard_bindings[binding] = FullGuardBinding::Null;
            let error = FullVerifier::verify(&concrete).expect_err(name);
            assert_eq!(error.message, "guard call origin disagrees with its actual target binding", "{name}: {error:?}");
        }
    }

    #[test]
    fn recursive_guard_bindings_are_authenticated_against_the_calls_own_callable() {
        use super::super::super::guard_schemes::FullGuardBinding;
        let mut program = prepare(r#"
pure render(name, depth: Int) -> Str {
    if depth > 0 { return render(name, depth - 1) }
    if let found = name { found } else { "none" }
}
pure relay(name) -> Str { render(name, 1) }
proc observe() -> Result[Unit] {
    assert relay("a") == "a"
    assert relay(null) == "none"
    Ok()
}
observe()?
"#);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let function = |name: &str| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let call_in = |program: &FullProgram, owner: usize| {
            let range = program.store.function_instruction_range(owner).unwrap();
            program.store.call_instantiations.iter().position(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_bindings.len == 1).unwrap()
        };
        let binding_of = |program: &FullProgram, call: usize| program.store.call_instantiations[call].arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap().start;
        let recursive = call_in(&program, function("render"));
        let recursive_binding = binding_of(&program, recursive);
        assert_eq!(program.store.call_guard_bindings[recursive_binding], FullGuardBinding::Recursive);

        let mut concrete = program.clone();
        concrete.store.call_guard_bindings[recursive_binding] = FullGuardBinding::Null;
        assert!(FullVerifier::verify(&concrete).is_err(), "a recursive slot cannot be replaced by a concrete classification");

        let mut foreign = program.clone();
        let relay = call_in(&foreign, function("relay"));
        let relay_binding = binding_of(&foreign, relay);
        assert!(!matches!(foreign.store.call_guard_bindings[relay_binding], FullGuardBinding::Recursive));
        foreign.store.call_guard_bindings[relay_binding] = FullGuardBinding::Recursive;
        let error = FullVerifier::verify(&foreign).unwrap_err();
        assert_eq!(error.message, "guard call origin disagrees with its actual target binding", "{error:?}");

        let mut non_component = program.clone();
        let relay_scheme = match non_component.store.functions[function("relay")].contract { super::super::super::FullCallableContract::Scheme(id) => id, _ => panic!("relay is generic") };
        let relay_calls = non_component.store.schemes[relay_scheme.index()].guard_calls.bounds(non_component.store.scheme_guard_calls.len()).unwrap();
        assert_eq!((relay_calls.len(), relay_calls.end), (1, non_component.store.scheme_guard_calls.len()));
        non_component.store.scheme_guard_calls.pop();
        non_component.store.schemes[relay_scheme.index()].guard_calls = crate::runtime::eval::indexed::IrRange::default();
        non_component.store.call_guard_bindings[relay_binding] = FullGuardBinding::Recursive;
        let error = FullVerifier::verify(&non_component).unwrap_err();
        assert_eq!(error.message, "component guard slot disagrees with its caller slot", "a call outside the component reaches the table-shape check: {error:?}");

        let mut shifted = program.clone();
        let arguments = shifted.store.call_instantiations[recursive].arguments;
        let types = arguments.type_arguments.bounds(shifted.store.call_type_arguments.len()).unwrap();
        let super::super::super::FullCallableContract::Scheme(render) = shifted.store.functions[function("render")].contract else { panic!("render is generic") };
        let ground = shifted.store.scheme_params[shifted.store.schemes[render.index()].params.bounds(shifted.store.scheme_params.len()).unwrap()][1].ty;
        let argument = shifted.store.call_type_arguments[types.start].ty;
        assert_ne!(argument, ground);
        shifted.store.scheme_types[argument.index()] = shifted.store.scheme_types[ground.index()];
        let error = FullVerifier::verify(&shifted).unwrap_err();
        assert!(error.message == "recursive guard binding has a non-identity call substitution", "{error:?}");
    }

    #[test]
    fn guard_local_binders_of_a_nested_guarded_call_take_evidence_from_its_output() {
        use super::super::super::guard_schemes::FullGuardBinding;
        let mut program = prepare(r#"
type Options = {output: Path?, output_nocache: Bool, ibs: Int}
pure quoted_path(file_path: Path) -> Str { file_path.display() }
pure discard_caches(opts) -> Bool {
    var failed = false
    if opts.output_nocache {
        let label = if let output = opts.output { quoted_path(output) } else { "standard output" }
        if label == "" { failed = true }
    }
    failed
}
pure plain_copy(opts, limit: Int) -> Bool {
    if opts.output != null and limit > 1 { return discard_caches(opts) }
    discard_caches(opts)
}
proc observe() -> Result[Unit] {
    let named: Options = {output: p"/dev/null", output_nocache: true, ibs: 512}
    assert plain_copy(named, 2) == false
    Ok()
}
observe()?
"#);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let observe = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "observe").unwrap();
        let range = program.store.function_instruction_range(observe).unwrap();
        let call = program.store.call_instantiations.iter().find(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_bindings.len == 1).unwrap();
        let binding = call.arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap().start;
        let (FullGuardBinding::NonNull(local) | FullGuardBinding::Optional(local)) = program.store.call_guard_bindings[binding] else { panic!("the named output is a live guard source") };
        let arguments = local.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
        assert_eq!(arguments.len(), 2, "the guard owns its view and its nested call's binders");
        let int = program.store.call_type_arguments[arguments.start].ty;
        for index in arguments {
            let node = program.store.call_type_arguments[index].ty;
            if node == int { continue; }
            let mut forged = program.clone();
            forged.store.scheme_types[node.index()] = forged.store.scheme_types[int.index()];
            assert!(FullVerifier::verify(&forged).is_err(), "local type argument {index} cannot be chosen freely");
        }
    }

    #[test]
    fn recursive_guard_call_bindings_require_the_calls_own_identity() {
        use super::super::super::guard_schemes::FullGuardBinding;
        let mut program = prepare(r#"
pure show(value) -> Str {
    if let found = value { f"got {found}" } else { "none" }
}
pure walk(value, depth: Int) -> Str {
    if depth > 0 { return walk(value, depth - 1) }
    show(value)
}
proc observe() -> Result[Unit] {
    assert walk("a", 2) == "got a"
    assert walk(null, 1) == "none"
    Ok()
}
observe()?
"#);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let walk = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "walk").unwrap();
        let range = program.store.function_instruction_range(walk).unwrap();
        let recursive = program.store.call_instantiations.iter().position(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_call_bindings.len == 1
            && program.store.call_guard_bindings[instance.arguments.guard_call_bindings.start as usize] == FullGuardBinding::Recursive).unwrap();
        let binding = program.store.call_instantiations[recursive].arguments.guard_call_bindings.start as usize;

        let mut concrete = program.clone();
        concrete.store.call_guard_bindings[binding] = FullGuardBinding::Null;
        assert!(FullVerifier::verify(&concrete).is_err(), "a recursive guard call slot cannot be replaced by a concrete classification");

        let mut shifted = program.clone();
        let types = shifted.store.call_instantiations[recursive].arguments.type_arguments.bounds(shifted.store.call_type_arguments.len()).unwrap();
        let super::super::super::FullCallableContract::Scheme(scheme) = shifted.store.functions[walk].contract else { panic!("walk is generic") };
        let ground = shifted.store.scheme_params[shifted.store.schemes[scheme.index()].params.bounds(shifted.store.scheme_params.len()).unwrap()][1].ty;
        let argument = shifted.store.call_type_arguments[types.start].ty;
        shifted.store.scheme_types[argument.index()] = shifted.store.scheme_types[ground.index()];
        let error = FullVerifier::verify(&shifted).unwrap_err();
        assert_eq!(error.message, "recursive guard binding has a non-identity call substitution", "{error:?}");
    }

    #[test]
    fn component_guard_slots_are_authenticated_against_the_peer_callable() {
        use super::super::super::guard_schemes::FullGuardBinding;
        use super::super::super::schemes::FullSchemeBodyFactValue;
        let mut program = prepare(r#"
pure left(name, count, depth: Int) -> Str {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) -> Str {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {found}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", 3, 1) == "count 3"
    assert right(null, "b", 1) == "name b"
    Ok()
}
observe()?
"#);
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let function = |name: &str| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let scheme_of = |program: &FullProgram, owner: usize| { let super::super::super::FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("generic member") }; id };
        let rows = |program: &FullProgram, owner: usize| program.store.schemes[scheme_of(program, owner).index()].guards.bounds(program.store.scheme_guards.len()).unwrap();
        let peer_call = |program: &FullProgram, owner: usize| {
            let range = program.store.function_instruction_range(owner).unwrap();
            program.store.call_instantiations.iter().position(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_bindings.len == 2).unwrap()
        };
        let (left, right) = (function("left"), function("right"));
        let (left_rows, right_rows) = (rows(&program, left), rows(&program, right));
        assert_eq!((left_rows.len(), right_rows.len()), (2, 2));
        let left_call = peer_call(&program, left);
        let bindings = program.store.call_instantiations[left_call].arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap();
        assert!(program.store.call_guard_bindings[bindings].iter().all(|binding| *binding == FullGuardBinding::Recursive));
        let (own, transported) = (left_rows.start, left_rows.start + 1);
        assert!(program.store.scheme_guards[own].has_body() && !program.store.scheme_guards[transported].has_body());
        assert!(!program.store.scheme_guards[right_rows.start].has_body() && program.store.scheme_guards[right_rows.start + 1].has_body());
        let rejects = |label: &str, changed: FullProgram, expected: &[&str]| {
            let error = FullVerifier::verify(&changed).expect_err(label);
            assert!(expected.contains(&error.message.as_str()), "{label}: {error:?}");
        };

        let mut swapped = program.clone();
        let (from, to) = (swapped.store.scheme_guards[own].source, swapped.store.scheme_guards[transported].source);
        assert_ne!(swapped.store.scheme_types[from.index()], swapped.store.scheme_types[to.index()]);
        swapped.store.scheme_types[to.index()] = swapped.store.scheme_types[from.index()];
        rejects("a transported slot cannot describe another slot's guard", swapped, &["component guard slot disagrees with its caller slot"]);

        let mut foreign = program.clone();
        let owner_row = foreign.store.scheme_guards[right_rows.start + 1];
        foreign.store.scheme_guards[transported].source_instruction = owner_row.source_instruction;
        foreign.store.scheme_guards[transported].comparison_instruction = owner_row.comparison_instruction;
        rejects("a transported slot cannot claim its owner's body", foreign, &["guard source or comparison leaves its callable"]);

        let mut claimed = program.clone();
        let facts = claimed.store.schemes[scheme_of(&claimed, left).index()].body_facts.bounds(claimed.store.scheme_body_facts.len()).unwrap();
        let fact = facts.clone().find(|&index| matches!(claimed.store.scheme_body_facts[index].value, FullSchemeBodyFactValue::GuardScope(0))).unwrap();
        claimed.store.scheme_body_facts[fact].value = FullSchemeBodyFactValue::GuardScope(1);
        rejects("a body fact cannot enter a transported slot", claimed, &["guard body membership has invalid or duplicated ownership"]);

        let mut substituted = program.clone();
        let types = substituted.store.call_instantiations[left_call].arguments.type_arguments.bounds(substituted.store.call_type_arguments.len()).unwrap();
        assert_eq!(types.len(), 2);
        let (first, second) = (substituted.store.call_type_arguments[types.start].ty, substituted.store.call_type_arguments[types.start + 1].ty);
        substituted.store.call_type_arguments[types.start].ty = second;
        substituted.store.call_type_arguments[types.start + 1].ty = first;
        rejects("a peer call cannot exchange the substitution of its guarded binders", substituted, &["component guard slot disagrees with its caller slot"]);

        let mut record = program.clone();
        let binders = record.store.scheme_guards[transported].type_parameters.bounds(record.store.scheme_type_parameters.len()).unwrap();
        assert_eq!(binders.len(), 1);
        assert_ne!(record.store.scheme_type_parameters[binders.start].conversions, 0);
        record.store.scheme_type_parameters[binders.start].conversions = 0;
        rejects("a transported slot record must equal its peer record", record, &["component guard slot disagrees with its caller slot"]);
    }

    struct ComponentFixture { program: FullProgram, own: usize, transported: usize }

    fn component_fixture(source: &str) -> ComponentFixture {
        let mut program = prepare(source);
        program.store.in_place.take();
        let left = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "left").unwrap();
        let super::super::super::FullCallableContract::Scheme(id) = program.store.functions[left].contract else { panic!("left is generic") };
        let rows = program.store.schemes[id.index()].guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(rows.len(), 2);
        let (own, transported) = (rows.start, rows.start + 1);
        assert!(program.store.scheme_guards[own].has_body() && !program.store.scheme_guards[transported].has_body());
        ComponentFixture { program, own, transported }
    }

    fn wrap_in_list(program: &mut FullProgram, node: super::super::super::schemes::SchemeTypeId) {
        use super::super::super::schemes::{FullSchemeTypeNode, SchemeTypeId};
        let inner = SchemeTypeId::from_raw(program.store.scheme_types.len() as u32).unwrap();
        let original = program.store.scheme_types[node.index()];
        program.store.scheme_types.push(original);
        program.store.scheme_types[node.index()] = FullSchemeTypeNode { first: inner.raw(), second: 0, children: crate::runtime::eval::indexed::IrRange::default(), tag: FullSchemeTypeTag::List, reserved: [0; 3] };
    }

    fn rejects_component_tamper(fixture: &ComponentFixture, label: &str, expected: &str, mutate: impl FnOnce(&mut FullProgram, usize, usize)) {
        let mut forged = fixture.program.clone();
        mutate(&mut forged, fixture.own, fixture.transported);
        let error = FullVerifier::verify(&forged).expect_err(label);
        assert_eq!(error.message, expected, "{label}: {error:?}");
    }

    const COMPONENT_SLOT: &str = "component guard slot disagrees with its caller slot";

    #[test]
    fn a_component_peer_call_cannot_forward_a_guard_call() {
        use super::super::super::guard_schemes::FullGuardBinding;
        let mut program = prepare(r#"
pure show(value) -> Str { if let found = value { f"got {found}" } else { "none" } }
pure relay(value) -> Str { show(value) }
pure left(name, count, depth: Int) -> Str {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) -> Str {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {found}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", 3, 1) == "count 3"
    assert relay("a") == "got a"
    Ok()
}
observe()?
"#);
        program.store.in_place.take();
        let scheme = |program: &FullProgram, name: &str| {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let super::super::super::FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("{name} is generic") };
            (owner, id)
        };
        let ((left_owner, left_id), (_, right_id), (_, relay_id)) = (scheme(&program, "left"), scheme(&program, "right"), scheme(&program, "relay"));
        let range = program.store.function_instruction_range(left_owner).unwrap();
        let call = *program.store.call_instantiations.iter().find(|instance| range.contains(&(instance.instruction as usize)) && instance.arguments.guard_bindings.len == 2).unwrap();
        assert!(program.store.call_guard_bindings[call.arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap()].iter().all(|binding| *binding == FullGuardBinding::Recursive));
        let relay_calls = program.store.schemes[relay_id.index()].guard_calls;
        assert_eq!(relay_calls.len, 1);

        let scopes = super::super::prepare_tables(&program.store).unwrap();
        let mut callee_scope = scopes.get(right_id).unwrap().clone();
        callee_scope.guard_calls = relay_calls;
        let substitution = super::super::SymbolicCallSubstitution { types: Vec::new(), rows: Vec::new(), effects: Vec::new() };
        let verify = |store: &super::super::FullStore, arguments| {
            super::super::guard_calls::verify_forwarded_bindings(store, store.scheme(right_id).unwrap(), &callee_scope, scopes.get(left_id).unwrap(), call.instruction, arguments,
                super::super::guard_calls::Recursion::Peer { caller: store.scheme(left_id).unwrap(), substitution: &substitution }, &mut SchemeInstantiationBudget::new(store))
        };
        let mut forwarded = program.store.clone();
        let start = forwarded.call_guard_bindings.len();
        forwarded.call_guard_bindings.push(FullGuardBinding::Recursive);
        let mut arguments = call.arguments;
        arguments.guard_call_bindings = crate::runtime::eval::indexed::IrRange::new(start as u32, 1);
        assert_eq!(verify(&forwarded, arguments).unwrap_err().message, "component peer call forwards a guard call");
        forwarded.call_guard_bindings[start] = FullGuardBinding::Null;
        assert_eq!(verify(&forwarded, arguments).unwrap_err().message, "recursive guard binding is mixed with another binding");
    }

    #[test]
    fn component_peer_slots_must_match_in_source_view_and_output() {
        let fixture = component_fixture(r#"
pure left(name, count, depth: Int) {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {found}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", 3, 1) == "count 3"
    assert right(null, "b", 1) == "name b"
    Ok()
}
observe()?
"#);
        rejects_component_tamper(&fixture, "source", COMPONENT_SLOT, |forged, _, t| { let source = forged.store.scheme_guards[t].source; wrap_in_list(forged, source); });
        rejects_component_tamper(&fixture, "view", COMPONENT_SLOT, |forged, _, t| { let view = forged.store.scheme_guards[t].view; wrap_in_list(forged, view); });
        rejects_component_tamper(&fixture, "output outward", COMPONENT_SLOT, |forged, _, t| { let node = forged.store.scheme_guards[t].output.unwrap().outward; wrap_in_list(forged, node); });
        rejects_component_tamper(&fixture, "output present", COMPONENT_SLOT, |forged, _, t| { let node = forged.store.scheme_guards[t].output.unwrap().present; wrap_in_list(forged, node); });
        rejects_component_tamper(&fixture, "output absent", COMPONENT_SLOT, |forged, _, t| { let node = forged.store.scheme_guards[t].output.unwrap().absent; wrap_in_list(forged, node); });
        rejects_component_tamper(&fixture, "output polarity", COMPONENT_SLOT, |forged, _, t| { let output = forged.store.scheme_guards[t].output.as_mut().unwrap(); output.nonnull_when = !output.nonnull_when; });
    }

    #[test]
    fn component_peer_slots_must_agree_on_reads_effects_outputs_and_scope_shape() {
        use super::super::super::guard_schemes::{FullGuardEffects, FullGuardOutput, FullGuardRead};
        let fixture = component_fixture(r#"
pure left(name, count, depth: Int) -> Str {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) -> Str {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {found}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", 3, 1) == "count 3"
    Ok()
}
observe()?
"#);
        rejects_component_tamper(&fixture, "an output the peer lacks", COMPONENT_SLOT, |forged, _, t| {
            let guard = forged.store.scheme_guards[t];
            assert!(guard.output.is_none());
            forged.store.scheme_guards[t].output = Some(FullGuardOutput { outward: guard.source, present: guard.view, absent: guard.source, instruction: IR_NONE, nonnull_when: true });
        });
        rejects_component_tamper(&fixture, "effect exports the peer lacks", COMPONENT_SLOT, |forged, _, t| {
            assert!(forged.store.scheme_guards[t].effects.is_none());
            let contract = forged.store.schemes[0].effects;
            forged.store.scheme_guards[t].effects = Some(FullGuardEffects { outward: contract, local: contract });
        });
        rejects_component_tamper(&fixture, "reads the peer lacks", COMPONENT_SLOT, |forged, _, t| {
            let guard = forged.store.scheme_guards[t];
            assert_eq!(guard.reads.len, 0);
            let start = forged.store.scheme_guard_reads.len();
            forged.store.scheme_guard_reads.push(FullGuardRead { source: guard.source, view: guard.view, instruction: IR_NONE });
            forged.store.scheme_guards[t].reads = crate::runtime::eval::indexed::IrRange::new(start as u32, 1);
        });
        rejects_component_tamper(&fixture, "a transported slot claims a comparison site", "transported guard scope has a body site", |forged, o, t| {
            forged.store.scheme_guards[t].comparison_instruction = forged.store.scheme_guards[o].comparison_instruction;
        });
        rejects_component_tamper(&fixture, "a transported slot adopts an owned parent", "guard scope and its parent disagree about their body", |forged, _, t| forged.store.scheme_guards[t].parent = 0);
        rejects_component_tamper(&fixture, "a slot renumbers itself", "guard scope ancestry is forward or cyclic", |forged, _, t| forged.store.scheme_guards[t].id += 1);
        rejects_component_tamper(&fixture, "a slot moves its binding ordinal", "guard binding ordinal disagrees with its lexical parent", |forged, _, t| forged.store.scheme_guards[t].binding_ordinal += 1);
    }

    #[test]
    fn component_peer_slots_must_forward_operations_and_applications() {
        let operations = component_fixture(r#"
pure left(name, count, depth: Int) {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {found + 1}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", 4, 1) == "count 5"
    Ok()
}
observe()?
"#);
        let forwarded = "forwarded operation differs from its actual caller requirement";
        rejects_component_tamper(&operations, "operation operator", forwarded, |forged, _, t| {
            let range = forged.store.scheme_guards[t].operations.bounds(forged.store.scheme_operations.len()).unwrap();
            let super::super::super::schemes::FullSealedOperation::Binary { operator, .. } = &mut forged.store.scheme_operations[range.start] else { panic!("the guard adds an Int") };
            *operator = xsh_registry::signature::ArithmeticOperator::Subtract;
        });
        rejects_component_tamper(&operations, "operation result", forwarded, |forged, _, t| {
            let range = forged.store.scheme_guards[t].operations.bounds(forged.store.scheme_operations.len()).unwrap();
            let super::super::super::schemes::FullSealedOperation::Binary { result, .. } = forged.store.scheme_operations[range.start] else { panic!("the guard adds an Int") };
            wrap_in_list(forged, result);
        });

        let applications = component_fixture(r#"
pure inc(x: Int) -> Int { x + 1 }
proc left(name, count, depth: Int) [error] {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { print found(1) }
}
proc right(count, name, depth: Int) [error] {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { print found(1) }
}
left(inc, inc, 1)
"#);
        rejects_component_tamper(&applications, "application result", "forwarded application differs from its actual caller requirement", |forged, _, t| {
            let range = forged.store.scheme_guards[t].applications.bounds(forged.store.scheme_applications.len()).unwrap();
            let invocation = forged.store.scheme_applications[range.start].invocation().unwrap();
            wrap_in_list(forged, invocation.result);
        });
        rejects_component_tamper(&applications, "local effect predicate", COMPONENT_SLOT, |forged, _, t| {
            use super::super::super::schemes::FullEffectPredicate;
            let range = forged.store.scheme_guards[t].effect_predicates.bounds(forged.store.scheme_effect_predicates.len()).unwrap();
            let FullEffectPredicate::Covered(narrow, wide) = forged.store.scheme_effect_predicates[range.start] else { panic!("the call covers its callee effects") };
            forged.store.scheme_effect_predicates[range.start] = FullEffectPredicate::Included(narrow, wide);
        });
    }

    #[test]
    fn component_peer_slots_must_retain_binder_relationships() {
        let iteration = component_fixture(r#"
pure left(name, count, depth: Int) {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {({x: 1 for x in found}).len()}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", ["b", "c"], 1) == "count 2"
    Ok()
}
observe()?
"#);
        rejects_component_tamper(&iteration, "iteration policy", "generic call does not retain its iteration relationship", |forged, _, t| {
            let binders = forged.store.scheme_guards[t].type_parameters.bounds(forged.store.scheme_type_parameters.len()).unwrap();
            let item = binders.clone().find(|index| forged.store.scheme_type_parameters[*index].iteration_item != IR_NONE).unwrap();
            forged.store.scheme_type_parameters[item].iteration_policy = 3;
        });
        rejects_component_tamper(&iteration, "map key", COMPONENT_SLOT, |forged, _, t| {
            let binders = forged.store.scheme_guards[t].type_parameters.bounds(forged.store.scheme_type_parameters.len()).unwrap();
            let key = binders.clone().find(|index| forged.store.scheme_type_parameters[*index].map_key).unwrap();
            forged.store.scheme_type_parameters[key].map_key = false;
        });

        let rows = component_fixture(r#"
pure left(name, count, depth: Int) {
    if depth > 0 { return right(count, name, depth - 1) }
    if let found = name { f"name {found}" } else { "no name" }
}
pure right(count, name, depth: Int) {
    if depth > 0 { return left(name, count, depth - 1) }
    if let found = count { f"count {({...found, extra: 1}).extra}" } else { "no count" }
}
proc observe() -> Result[Unit] {
    assert left("a", {label: "b"}, 1) == "count 1"
    Ok()
}
observe()?
"#);
        rejects_component_tamper(&rows, "a row lack the peer does not retain", COMPONENT_SLOT, |forged, _, t| {
            let binders = forged.store.scheme_guards[t].row_parameters.bounds(forged.store.scheme_row_parameters.len()).unwrap();
            let free = binders.clone().find(|index| forged.store.scheme_row_parameters[*index].lacks.len == 0).unwrap();
            let start = forged.store.scheme_row_lacks.len();
            forged.store.scheme_row_lacks.push(forged.store.functions[0].name);
            forged.store.scheme_row_parameters[free].lacks = crate::runtime::eval::indexed::IrRange::new(start as u32, 1);
        });
    }

    #[test]
    fn forwarded_runtime_guard_packets_retain_caller_and_callsite_provenance() {
        let program = prepare(r#"
pure render(value) -> Str { if value == null { "" } else { f"{value}" } }
pure first(value) -> Str { render(value) }
pure second(value) -> Str { render(value) }
proc observe() -> Result[Unit] {
    assert first("same") == "same"
    assert second("same") == "same"
    Ok()
}
observe()?
"#);
        let owner = |name| program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
        let first = owner("first");
        let second = owner("second");
        let packet = |target| {
            let sites = program.store.checked_call_targets.iter().filter(|site| site.function.index() == target).collect::<Vec<_>>();
            assert_eq!(sites.len(), 1);
            program.invocation_applications(sites[0].instruction, target, &super::super::super::PreparedInvocationBindings::default()).unwrap()
        };
        let first_packet = packet(first);
        let second_packet = packet(second);
        assert_eq!(first_packet.layouts.guard_calls.len(), 1);
        assert_eq!(second_packet.layouts.guard_calls.len(), 1);
        let first_call = first_packet.layouts.guard_calls[0].origin.source;
        let second_call = second_packet.layouts.guard_calls[0].origin.source;
        assert_ne!(first_call, second_call);
        assert_eq!(first_packet.layouts.guard_calls[0].owner, second_packet.layouts.guard_calls[0].owner);
        assert_eq!(first_packet.layouts.guard_calls[0].scope, second_packet.layouts.guard_calls[0].scope);
        program.forwarded_guard_call(&first_packet, 0, first_call).unwrap();
        program.forwarded_guard_call(&second_packet, 0, second_call).unwrap();
        let mut changed = first_packet.clone();
        Arc::make_mut(&mut changed.layouts).guard_calls[0] = second_packet.layouts.guard_calls[0].clone();
        assert_eq!(program.forwarded_guard_call(&changed, 0, first_call).unwrap_err().message, "prepared forwarded guard call belongs to another caller, scope, or source");
        assert_eq!(program.forwarded_guard_call(&first_packet, 0, second_call).unwrap_err().message, "prepared forwarded guard call belongs to another caller, scope, or source");
    }

    #[test]
    fn local_forwarded_guard_packets_reject_sibling_requirement_scopes() {
        let mut program = prepare(r#"
pure render(value) -> Str { if value == null { "" } else { f"{value}" } }
pure siblings(left, right) -> Str {
    let first = if left == null { "" } else { render(left) }
    let second = if right == null { "" } else { render(right) }
    first + second
}
proc observe() -> Result[Unit] {
    assert siblings("left", "right") == "leftright"
    Ok()
}
observe()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "siblings").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("siblings retains its inferred contract") };
        let guards = program.store.scheme(id).unwrap().guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(guards.len(), 2);
        let left = program.store.scheme_guards[guards.start];
        let right = program.store.scheme_guards[guards.start + 1];
        assert_eq!((left.parent, right.parent), (super::super::super::IR_NONE, super::super::super::IR_NONE));
        assert_eq!((left.guard_calls.len, right.guard_calls.len), (1, 1));
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        changed.store.scheme_guards[guards.start].guard_calls = right.guard_calls;
        changed.store.scheme_guards[guards.start + 1].guard_calls = left.guard_calls;
        assert_eq!(FullVerifier::verify(&changed).unwrap_err().message, "guard call source belongs to another callable or requirement scope");
        let sites = program.store.checked_call_targets.iter().filter(|site| site.function.index() == owner).collect::<Vec<_>>();
        assert_eq!(sites.len(), 1);
        let packet = program.invocation_applications(sites[0].instruction, owner, &super::super::super::PreparedInvocationBindings::default()).unwrap();
        let left_scope = crate::sema::guarded_requirements::GuardScopeId::from_index(left.id as usize).unwrap();
        let right_scope = crate::sema::guarded_requirements::GuardScopeId::from_index(right.id as usize).unwrap();
        let left_packet = packet.layouts.guards[&left_scope].as_ref().unwrap();
        let right_packet = packet.layouts.guards[&right_scope].as_ref().unwrap();
        assert_eq!(left_packet.layouts.guard_calls.len(), 1);
        assert_eq!(right_packet.layouts.guard_calls.len(), 1);
        let source = left_packet.layouts.guard_calls[0].origin.source;
        program.forwarded_guard_call(left_packet, 0, source).unwrap();
        let mut swapped = left_packet.clone();
        let mut foreign = right_packet.layouts.guard_calls[0].clone();
        foreign.origin.source = source;
        Arc::make_mut(&mut swapped.layouts).guard_calls[0] = foreign;
        assert_eq!(program.forwarded_guard_call(&swapped, 0, source).unwrap_err().message, "prepared forwarded guard call belongs to another caller, scope, or source");
    }

    #[test]
    fn nested_guard_identity_reads_reject_same_type_bindings_and_intervening_writers() {
        let mut program = prepare(r#"
pure selected(value, replacement, marker) -> Str {
    let _ = [value, replacement]
    var working = value
    var unrelated = value
    let stale = working
    working = replacement
    if working == null { "" } else {
        if marker == null { "" } else {
            unrelated = value
            let _ = unrelated
            let _ = stale
            f"{working}"
        }
    }
}
proc observe() -> Result[Unit] {
    let missing: Str? = null
    let present: Str? = "present"
    assert selected(missing, present, true) == "present"
    Ok()
}
observe()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let FullCallableContract::Scheme(id) = program.store.functions[owner].contract else { panic!("selected retains its guarded source contract") };
        let scheme = program.store.scheme(id).unwrap();
        let parameters = scheme.params.bounds(program.store.scheme_params.len()).unwrap();
        let first = program.store.scheme_types[program.store.scheme_params[parameters.start].ty.index()];
        let second = program.store.scheme_types[program.store.scheme_params[parameters.start + 1].ty.index()];
        assert_eq!(first.tag, FullSchemeTypeTag::Parameter);
        assert_eq!(second, first);
        let guards = scheme.guards.bounds(program.store.scheme_guards.len()).unwrap();
        assert_eq!(guards.len(), 2);
        let outer = program.store.scheme_guards[guards.start];
        let inner = program.store.scheme_guards[guards.start + 1];
        assert_eq!(inner.parent, outer.id);
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let raw_read = |marker| {
            let schema::ExprView::Param(slot) = decoder.expression_view(marker as usize).unwrap() else { panic!("the authored read retains an ANF carrier") };
            let values = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Let { slot: declared, value, .. }) if declared == slot => Some(value.raw() as usize),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(values.len(), 1);
            assert!(matches!(decoder.expression_view(values[0]).unwrap(), schema::ExprView::Param(_)));
            values[0]
        };
        let outer_view = program.store.scheme_types[outer.view.index()];
        let mut reads = inner.reads.bounds(program.store.scheme_guard_reads.len()).unwrap();
        let working = reads.clone().find(|index| program.store.scheme_types[program.store.scheme_guard_reads[*index].source.index()] == outer_view).unwrap();
        let stale = reads.rfind(|index| program.store.scheme_types[program.store.scheme_guard_reads[*index].source.index()] == first).unwrap();
        let working = raw_read(program.store.scheme_guard_reads[working].instruction);
        let stale = raw_read(program.store.scheme_guard_reads[stale].instruction);
        let schema::ExprView::Param(working_slot) = decoder.expression_view(working).unwrap() else { unreachable!() };
        let schema::ExprView::Param(stale_slot) = decoder.expression_view(stale).unwrap() else { unreachable!() };
        assert_ne!(working_slot, stale_slot);
        let mut other_binding = program.clone();
        assert!(other_binding.store.in_place.get().is_none());
        other_binding.store.data[working] = program.store.data[stale];
        assert_eq!(FullVerifier::verify(&other_binding).unwrap_err().message, "generic body expression disagrees with its checked type");
        let assignments = program.store.function_instruction_range(owner).unwrap().filter(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { .. } | schema::StmtView::AssignPath { .. }))).collect::<Vec<_>>();
        assert_eq!(assignments.len(), 2);
        let mut writer = program.clone();
        assert!(writer.store.in_place.get().is_none());
        let ranges = assignments.iter().map(|instruction| program.store.data[*instruction].range().bounds(program.store.extra.len()).unwrap()).collect::<Vec<_>>();
        let (schema::StmtView::Assign { slot: left, .. } | schema::StmtView::AssignPath { slot: left, .. }) = decoder.statement_view(assignments[0]).unwrap() else { unreachable!() };
        let (schema::StmtView::Assign { slot: right, .. } | schema::StmtView::AssignPath { slot: right, .. }) = decoder.statement_view(assignments[1]).unwrap() else { unreachable!() };
        assert_ne!(left, right);
        assert_eq!(left, working_slot);
        assert_eq!(program.store.extra[ranges[0].start] as usize, left);
        assert_eq!(program.store.extra[ranges[1].start] as usize, right);
        writer.store.extra[ranges[1].start] = left as u32;
        assert_eq!(FullVerifier::verify(&writer).unwrap_err().message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn actual_field_receiver_evidence_rejects_opaque_field_type_forgery() {
        let mut program = prepare(r#"
type OpaqueRow = {name: Str, opaque: Any}
pure name(row) -> Str { row.name }
pure guarded_name(row) -> Str { if row == null { "absent" } else { row.name } }
proc observe() -> Result[Unit] {
    let opaque: Any = true
    let left: OpaqueRow = {name: "left", opaque}
    let right = {name: "right", opaque: 7}
    assert name(left) == "left"
    assert name(right) == "right"
    assert guarded_name(left) == "left"
    assert guarded_name(right) == "right"
    Ok()
}
observe()?
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        for (name, guarded, expected) in [("name", false, "generic call argument does not match its checked parameter slot"), ("guarded_name", true, "guard local payload disagrees with its actual source")] {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let records = program.store.checked_call_targets.iter().filter(|site| site.function.index() == owner).map(|site| {
                let mut arguments = program.store.call_instantiations.iter().find(|instance| instance.instruction == site.instruction).unwrap().arguments;
                if guarded {
                    let bindings = arguments.guard_bindings.bounds(program.store.call_guard_bindings.len()).unwrap();
                    let super::super::super::guard_schemes::FullGuardBinding::NonNull(local) = program.store.call_guard_bindings[bindings.start] else { panic!("actual records are live non-null sources") };
                    arguments = local;
                }
                let arguments = arguments.type_arguments.bounds(program.store.call_type_arguments.len()).unwrap();
                arguments.into_iter().find(|index| {
                    let node = program.store.scheme_types[program.store.call_type_arguments[*index].ty.index()];
                    node.tag == FullSchemeTypeTag::Ground && program.symbol_owner().with_current(|| matches!(program.store.semantic.to_type(super::super::TypeId::from_raw(node.first).unwrap()).unwrap(), Type::Record(fields) if fields.contains_key(&Name::intern("opaque"))))
                }).unwrap()
            }).collect::<Vec<_>>();
            assert_eq!(records.len(), 2);
            let first = program.store.call_type_arguments[records[0]].ty;
            let second = program.store.call_type_arguments[records[1]].ty;
            assert_ne!(first, second);
            let mut changed = program.clone();
            assert!(changed.store.in_place.get().is_none());
            changed.store.call_type_arguments[records[0]].ty = second;
            changed.store.call_type_arguments[records[1]].ty = first;
            let error = FullVerifier::verify(&changed).expect_err("actual opaque row fields cannot be forged as typed data");
            assert_eq!(error.message, expected, "{name}: {error:?}");
        }
    }

    #[test]
    fn guarded_opaque_records_preserve_typed_fields_and_reject_opaque_refinement() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/guarded-opaque-records.xsh")).unwrap();
        let mut program = prepare(&source);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "guarded_name").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let base = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Field { base, name, .. }) if name == "name" => Some(base.raw() as usize),
            _ => None,
        }).unwrap();
        let (carriers, _, _) = guarded_record_carriers(&program, owner, base);
        let leaves = carriers.map(|fact| record_field_type(&program.store, program.store.scheme_body_facts[fact].ty().unwrap(), "opaque"));
        assert_eq!(leaves.into_iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
        for leaf in leaves {
            let node = program.store.scheme_types[leaf.index()];
            assert_eq!(node.tag, FullSchemeTypeTag::Ground);
            assert_eq!(program.store.semantic.to_type(super::super::TypeId::from_raw(node.first).unwrap()).unwrap(), Type::Any);
        }
        let signed = (0..program.store.semantic.type_count()).map(|index| super::super::super::TypeId::new(index).unwrap()).find(|id| program.store.semantic.to_type(*id).unwrap() == Type::Int).unwrap();
        let mut changed = program.clone();
        assert!(changed.store.in_place.get().is_none());
        for leaf in leaves { changed.store.scheme_types[leaf.index()].first = signed.raw(); }
        let failure = FullVerifier::verify(&changed).expect_err("opaque data cannot become an integer through a null guard");
        assert_eq!(failure.message, "generic body expression disagrees with its checked type");
    }

    #[test]
    fn generic_record_field_guards_reject_refinement_after_a_source_write() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let program = guarded_record_fixture();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "written_record_guard").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let bases = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Field { base, name, .. }) if name == "flush" => Some(base.raw() as usize),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(bases.len(), 2);
        let (before, source, earlier_slot) = guarded_record_carriers(&program, owner, bases[0]);
        let (after, actual_source, later_slot) = guarded_record_carriers(&program, owner, bases[1]);
        assert_eq!(source, actual_source);
        assert_ne!(earlier_slot, later_slot);
        let mut written = program.clone();
        written.store.in_place.take();
        written.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&written).unwrap();
        for (before, after) in before.into_iter().zip(after) {
            let value = written.store.scheme_body_facts[before].value;
            written.store.scheme_body_facts[before].value = written.store.scheme_body_facts[after].value;
            written.store.scheme_body_facts[after].value = value;
        }
        assert!(FullVerifier::verify(&written).is_err());
    }


    #[test]
    fn a_record_read_left_in_its_field_cannot_claim_the_type_of_another_moment() {
        let mut program = guarded_record_fixture();
        program.store.in_place.take();
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        for name in ["written_record_guard", "stale_record_guard", "stale_block_record_guard"] {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let reads = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Field { base, name, .. }) if name == "flush" => match decoder.expression_view(base.raw() as usize) {
                    Ok(schema::ExprView::Param(slot)) => Some((base.raw(), slot)),
                    _ => panic!("the field reads its record in place"),
                },
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(reads.len(), 2);
            assert_eq!(reads[0].1, reads[1].1, "both fields read the written variable itself");
            let facts = [reads[0].0, reads[1].0].map(|read| program.store.scheme_body_facts.iter().position(|fact| {
                fact.function.index() == owner && fact.instruction == read && fact.kind() == FullSchemeBodyFactKind::Expression
            }).unwrap());
            let values = facts.map(|fact| program.store.scheme_body_facts[fact].value);
            assert_ne!(values[0], values[1]);
            for (forged_fact, claimed) in [(facts[0], values[1]), (facts[1], values[0])] {
                let mut forged = program.clone();
                forged.store.scheme_body_facts[forged_fact].value = claimed;
                assert!(FullVerifier::verify(&forged).is_err(), "{name}");
            }
            let mut swapped = program.clone();
            swapped.store.scheme_body_facts[facts[0]].value = values[1];
            swapped.store.scheme_body_facts[facts[1]].value = values[0];
            assert!(FullVerifier::verify(&swapped).is_err(), "{name}");
        }
    }

    #[test]
    fn an_operand_left_in_place_cannot_read_a_binding_of_another_type() {
        let mut program = prepare(r#"
pure mixed(marker, count: Int, label: Str, items: List[Int]) {
  let _ = marker
  let sum = count + items[count] + 1
  let named = label + f"{count}"
  let held = count in items and label != "x"
  [sum, items.len() + count]
}
proc driver() [error] -> Result[Unit, Error] {
    assert mixed(null, 1, "a", [2, 3]) == [5, 3]
    assert mixed("m", 0, "x", [2, 3]) == [3, 2]
    Ok()
}
"#);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "mixed").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let declared = range.clone().filter_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { value, .. }) => Some(value.raw() as usize),
            _ => None,
        }).collect::<Vec<_>>();
        let reads = range.filter(|instruction| !declared.contains(instruction)).filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Param(slot)) if (1..4).contains(&slot) => Some((instruction, slot)),
            _ => None,
        }).collect::<Vec<_>>();
        assert!(reads.len() >= 9, "operands read their parameters in place: {reads:?}");
        for (read, slot) in reads {
            let word = program.store.data[read].lhs as usize;
            assert_eq!(program.store.extra[word] as usize, slot);
            for other in (1..4).filter(|other| *other != slot) {
                let mut forged = program.clone();
                forged.store.extra[word] = other as u32;
                assert!(FullVerifier::verify(&forged).is_err(), "read {read} of parameter {slot} accepted parameter {other}");
            }
        }
    }

    #[test]
    fn generic_record_field_guards_reject_stale_precondition_aliases() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let mut program = guarded_record_fixture();
        program.store.in_place.take();
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        for name in ["stale_record_guard", "stale_block_record_guard"] {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let bases = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Field { base, name, .. }) if name == "flush" => Some(base.raw() as usize),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(bases.len(), 2);
            let (before, source, earlier_slot) = guarded_record_carriers(&program, owner, bases[0]);
            let (after, actual_source, later_slot) = guarded_record_carriers(&program, owner, bases[1]);
            assert_eq!(source, actual_source);
            assert_ne!(earlier_slot, later_slot);
            let mut stale = program.clone();
            stale.store.in_place.take();
            for (before, after) in before.into_iter().zip(after) {
                let value = stale.store.scheme_body_facts[before].value;
                stale.store.scheme_body_facts[before].value = stale.store.scheme_body_facts[after].value;
                stale.store.scheme_body_facts[after].value = value;
            }
            let failure = FullVerifier::verify(&stale).expect_err("a saved field cannot refine the current record after a write");
            assert_eq!(failure.message, "generic body expression disagrees with its checked type", "{name}");
        }
    }


    fn record_continuation_fixture() -> FullProgram {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let source = format!("{}\n{}", std::fs::read_to_string(root.join("tests/fixtures/runtime/generic-record-field-guards.xsh")).unwrap(), std::fs::read_to_string(root.join("tests/fixtures/runtime/generic-record-guard-continuations.xsh")).unwrap());
        prepare(&source)
    }

    #[test]
    fn generic_record_guard_continuations_authenticate_source_and_role() {
        let program = record_continuation_fixture();
        let _symbols = program.symbol_owner().enter();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "guarded_record_continuation").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let field = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Field { name, .. }) if name == "diagnostic")).unwrap();
        let schema::ExprView::Field { base, .. } = decoder.expression_view(field).unwrap() else { unreachable!() };
        let other = program.symbol_owner().intern("other").symbol().raw();
        let mut wrong_field = program.clone();
        wrong_field.store.in_place.take();
        let words = wrong_field.store.data[field].range().bounds(wrong_field.store.extra.len()).unwrap();
        wrong_field.store.extra[words.start + 1] = other;
        assert!(matches!(decoder_for_function(&wrong_field.store, owner).unwrap().expression_view(field).unwrap(), schema::ExprView::Field { name, .. } if name == "other"));
        assert!(FullVerifier::verify(&wrong_field).is_err());
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        let words = wrong_source.store.data[base.raw() as usize].range().bounds(wrong_source.store.extra.len()).unwrap();
        wrong_source.store.extra[words.start] = 2;
        assert!(matches!(decoder_for_function(&wrong_source.store, owner).unwrap().expression_view(base.raw() as usize).unwrap(), schema::ExprView::Param(2)));
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let guard = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::StmtGuard).unwrap();
        let mut wrong_role = program.clone();
        wrong_role.store.in_place.take();
        let words = wrong_role.store.data[guard].range().bounds(wrong_role.store.extra.len()).unwrap();
        assert_eq!(wrong_role.store.extra[words.end - 1], 1);
        wrong_role.store.extra[words.end - 1] = 0;
        assert!(matches!(decoder_for_function(&wrong_role.store, owner).unwrap().statement_view(guard).unwrap(), schema::StmtView::Guard { optional: false, .. }));
        assert!(FullVerifier::verify(&wrong_role).is_err());
    }

    #[test]
    fn generic_record_guard_continuations_authenticate_handler_scope_and_divergence() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let mut program = record_continuation_fixture();
        program.store.in_place.take();
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "handler_record_continuation").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let bases = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Field { base, name, .. }) if name == "flush" => Some(base.raw() as usize),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(bases.len(), 2);
        let (handler, source, handler_slot) = guarded_record_carriers(&program, owner, bases[0]);
        let (success, actual_source, success_slot) = guarded_record_carriers(&program, owner, bases[1]);
        assert_eq!(source, actual_source);
        assert_ne!(handler_slot, success_slot);
        let handler_diagnostic = record_field_type(&program.store, program.store.scheme_body_facts[handler[0]].ty().unwrap(), "diagnostic");
        let success_diagnostic = record_field_type(&program.store, program.store.scheme_body_facts[success[0]].ty().unwrap(), "diagnostic");
        assert_eq!(program.store.scheme_types[handler_diagnostic.index()].tag, FullSchemeTypeTag::Optional);
        assert_eq!(program.store.scheme_types[success_diagnostic.index()].tag, FullSchemeTypeTag::Ground);
        let mut escaped = program.clone();
        escaped.store.in_place.take();
        for (handler, success) in handler.into_iter().zip(success) {
            let value = escaped.store.scheme_body_facts[handler].value;
            escaped.store.scheme_body_facts[handler].value = escaped.store.scheme_body_facts[success].value;
            escaped.store.scheme_body_facts[success].value = value;
        }
        let failure = FullVerifier::verify(&escaped).expect_err("a guard failure handler cannot borrow the success refinement");
        assert_eq!(failure.message, "generic body expression disagrees with its checked type");
        let returned = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Guard { mut else_body, .. }) => else_body.find_map(|statement| {
                let instruction = statement.unwrap().raw() as usize;
                (program.store.tags[instruction] == FullTag::StmtReturn).then_some(instruction)
            }),
            _ => None,
        }).unwrap();
        let mut completing = program.clone();
        completing.store.in_place.take();
        completing.store.tags[returned] = FullTag::StmtValue;
        let failure = FullVerifier::verify(&completing).expect_err("the guard failure branch must terminate");
        assert_eq!(failure.message, "generic guard failure branch can complete");
    }

    #[test]
    fn generic_record_guard_continuations_reject_written_and_stale_sources() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        let mut program = record_continuation_fixture();
        program.store.in_place.take();
        program.store.checked_expr_types.retain(|fact| fact.is_contract());
        FullVerifier::verify(&program).unwrap();
        let _symbols = program.symbol_owner().enter();
        for name in ["written_record_continuation", "stale_record_continuation"] {
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let decoder = decoder_for_function(&program.store, owner).unwrap();
            let bases = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::Field { base, name, .. }) if name == "flush" => Some(base.raw() as usize),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(bases.len(), 2);
            let (before, source, earlier_slot) = guarded_record_carriers(&program, owner, bases[0]);
            let (after, actual_source, later_slot) = guarded_record_carriers(&program, owner, bases[1]);
            assert_eq!(source, actual_source);
            assert_ne!(earlier_slot, later_slot);
            let mut stale = program.clone();
            stale.store.in_place.take();
            for (before, after) in before.into_iter().zip(after) {
                let value = stale.store.scheme_body_facts[before].value;
                stale.store.scheme_body_facts[before].value = stale.store.scheme_body_facts[after].value;
                stale.store.scheme_body_facts[after].value = value;
            }
            let failure = FullVerifier::verify(&stale).expect_err("a write invalidates the original record field refinement");
            assert_eq!(failure.message, "generic body expression disagrees with its checked type", "{name}");
        }
    }


    fn direct_env_fixture() -> FullProgram {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-env-values.xsh")).unwrap();
        prepare(&source)
    }

    #[test]
    fn generic_env_overlay_requires_its_own_conversion_evidence() {
        let program = direct_env_fixture();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "direct_env_pair").unwrap();
        let FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { unreachable!() };
        let parameters = program.store.schemes[scheme.index()].type_parameters.bounds(program.store.scheme_type_parameters.len()).unwrap();
        assert_eq!(parameters.len(), 2);
        let env = 1 << (ValueConversion::Env as u8);
        for index in parameters {
            assert_eq!(program.store.scheme_type_parameters[index].conversions, env);
            for replacement in [0, 1 << (ValueConversion::ArgvOrList as u8)] {
                let mut missing = program.clone();
                missing.store.in_place.take();
                missing.store.scheme_type_parameters[index].conversions = replacement;
                assert!(missing.store.in_place.get().is_none());
                let failure = FullVerifier::verify(&missing).expect_err("the body must retain the Env conversion for each actual field");
                assert_eq!(failure.message, "generic environment overlay value has no Env conversion requirement");
            }
        }
    }

    #[test]
    fn generic_env_overlay_authenticates_fields_and_actual_parameter_owners() {
        let program = direct_env_fixture();
        let _symbols = program.symbol_owner().enter();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "direct_env_pair").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let record = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::ExprRecord).unwrap();
        let schema::ExprView::Record(mut entries) = decoder.expression_view(record).unwrap() else { unreachable!() };
        assert_eq!(entries.len(), 2);
        let block = entries.block_identity_for_test();
        let super::super::super::decode::RecordEntryView::Field(left_name, left) = entries.next().unwrap().unwrap() else { unreachable!() };
        let super::super::super::decode::RecordEntryView::Field(right_name, _) = entries.next().unwrap().unwrap() else { unreachable!() };
        assert_ne!(left_name, right_name);
        let schema::ExprView::Param(temporary) = decoder.expression_view(left.raw() as usize).unwrap() else { unreachable!() };
        let raw = program.store.function_instruction_range(owner).unwrap().find_map(|instruction| match decoder.statement_view(instruction) {
            Ok(schema::StmtView::Let { slot, value, .. }) if slot == temporary => Some(value.raw() as usize),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(raw).unwrap(), schema::ExprView::Param(0)));
        let mut wrong_source = program.clone();
        wrong_source.store.in_place.take();
        let words = wrong_source.store.data[raw].range().bounds(wrong_source.store.extra.len()).unwrap();
        assert_eq!(words.len(), 1);
        wrong_source.store.extra[words.start] = 1;
        assert!(wrong_source.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_source).expect_err("another Env-capable binder cannot supply the field value");
        assert_eq!(failure.message, "generic body expression disagrees with its checked type");
        let mut wrong_key = program.clone();
        wrong_key.store.in_place.take();
        let words = wrong_key.store.blocks[block.index()].instructions.bounds(wrong_key.store.extra.len()).unwrap();
        assert_eq!(words.len(), 7);
        assert_eq!(&wrong_key.store.extra[words.start..words.start + 3], &[2, 0, left_name.symbol().raw()]);
        assert_eq!(&wrong_key.store.extra[words.start + 4..words.start + 6], &[0, right_name.symbol().raw()]);
        wrong_key.store.extra[words.start + 2] = right_name.symbol().raw();
        assert!(wrong_key.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_key).expect_err("the actual record fields must agree with the overlay contract");
        assert_eq!(failure.message, "generic record producer repeats a field");
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "direct_env_value").unwrap();
        let fact = program.store.scheme_body_facts.iter().position(|fact| fact.function.index() == owner && fact.instruction as usize == raw && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut foreign_owner = program.clone();
        foreign_owner.store.in_place.take();
        assert!(foreign_owner.store.in_place.get().is_none());
        foreign_owner.store.scheme_body_facts[fact].function = super::super::super::IrFunctionId::new(foreign).unwrap();
        assert!(foreign_owner.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&foreign_owner).expect_err("a foreign function cannot own the overlay producer fact");
        assert!(failure.message.contains("owner"), "{failure:?}");
    }


    #[test]
    fn comprehension_list_builds_authenticate_members_splices_and_lexical_sources() {
        let source = r#"type Entry = {name: Str, outputs: List[Path], argv: List[Union[Str, Path]]}
pure retain(value) { value }
pure spare() -> Bool { false }
pure nested(rows: List[Entry]) -> Bool {
  let items = [{...row, argv: [p"/head", "--", @row.outputs]} for row in rows]
  retain(items).is_empty()
}
"#;
        let mut program = prepare(source);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "nested").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let build = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprListBuild).unwrap();
        let schema::ExprView::ListBuild(mut entries) = decoder.expression_view(build).unwrap() else { unreachable!() };
        let block = entries.block_identity_for_test();
        assert_eq!(entries.len(), 3);
        let (head_splice, head, _) = entries.next().unwrap().unwrap();
        let (middle_splice, _, _) = entries.next().unwrap().unwrap();
        let (tail_splice, tail, _) = entries.next().unwrap().unwrap();
        assert!(!head_splice && !middle_splice && tail_splice);
        let head = head.raw() as usize;
        assert_eq!(program.store.tags[head], FullTag::ExprPath);
        let schema::ExprView::Field { base, name, .. } = decoder.expression_view(tail.raw() as usize).unwrap() else { panic!("splice reads the actual comprehension field") };
        assert_eq!(name, "outputs");
        let base = base.raw() as usize;
        let schema::ExprView::Param(slot) = decoder.expression_view(base).unwrap() else { panic!("the field belongs to the comprehension target") };
        assert_ne!(slot, 0);
        let boolean = program.store.tags.iter().position(|tag| *tag == FullTag::ExprBool).unwrap();
        assert!(!range.contains(&boolean));
        let mut wrong_member = program.clone();
        wrong_member.store.tags[head] = FullTag::ExprBool;
        wrong_member.store.data[head] = wrong_member.store.data[boolean];
        assert!(wrong_member.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_member).expect_err("Bool cannot replace a Str-or-Path member");
        assert_eq!(failure.message, "generic call argument has no closed checked type");
        let mut wrong_splice = program.clone();
        let words = wrong_splice.store.blocks[block.index()].instructions.bounds(wrong_splice.store.extra.len()).unwrap();
        assert_eq!(wrong_splice.store.extra[words.start], 3);
        assert_eq!(wrong_splice.store.extra[words.start + 1], 0);
        wrong_splice.store.extra[words.start + 1] = 1;
        assert!(wrong_splice.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_splice).expect_err("a scalar Path cannot supply a list splice");
        assert_eq!(failure.message, "generic call argument has no closed checked type");
        let mut wrong_binding = program.clone();
        let words = wrong_binding.store.data[base].range().bounds(wrong_binding.store.extra.len()).unwrap();
        assert_eq!(wrong_binding.store.extra[words.start] as usize, slot);
        wrong_binding.store.extra[words.start] = 0;
        assert!(wrong_binding.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_binding).expect_err("the header list cannot replace its comprehension item");
        assert_eq!(failure.message, "generic call argument has no closed checked type");
        let mut foreign_child = program.clone();
        let words = foreign_child.store.blocks[block.index()].instructions.bounds(foreign_child.store.extra.len()).unwrap();
        assert_eq!(foreign_child.store.extra[words.start + 2] as usize, head);
        foreign_child.store.extra[words.start + 2] = boolean as u32;
        assert!(foreign_child.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&foreign_child).expect_err("a list cannot borrow an instruction from another function");
        assert_eq!(failure.message, "full IR instruction belongs to another function");
    }


    #[test]
    fn comprehension_list_builds_reject_possibly_empty_nonempty_evidence() {
        let mut program = prepare(r#"pure nonempty(marker, values: NonEmpty[Path]) { let _ = values; marker }
pure probe(values: List[Path]) -> Int { let spare = values; nonempty(7, [p"/head", @values]) }
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "probe").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let build = range.clone().find(|&instruction| program.store.tags[instruction] == FullTag::ExprListBuild).unwrap();
        let schema::ExprView::ListBuild(mut entries) = decoder.expression_view(build).unwrap() else { unreachable!() };
        let block = entries.block_identity_for_test();
        assert_eq!(entries.len(), 2);
        let (splice, head, _) = entries.next().unwrap().unwrap();
        assert!(!splice);
        let head = head.raw() as usize;
        assert_eq!(program.store.tags[head], FullTag::ExprPath);
        let source = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        let mut changed = program.clone();
        changed.store.tags[head] = FullTag::ExprParam;
        changed.store.data[head] = changed.store.data[source];
        let words = changed.store.blocks[block.index()].instructions.bounds(changed.store.extra.len()).unwrap();
        assert_eq!(&changed.store.extra[words.start..words.start + 3], &[2, 0, head as u32]);
        changed.store.extra[words.start + 1] = 1;
        let changed_decoder = decoder_for_function(&changed.store, owner).unwrap();
        let schema::ExprView::ListBuild(mut entries) = changed_decoder.expression_view(build).unwrap() else { unreachable!() };
        assert!(entries.all(|entry| entry.unwrap().0));
        assert!(changed.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&changed).expect_err("two possibly empty splices cannot establish NonEmpty");
        assert_eq!(failure.message, "ground list build has no non-empty producer");
    }


    #[test]
    fn typed_set_operators_authenticate_operand_domains_results_and_owners() {
        let mut program = prepare(r#"const KINDS = set.from(["file", "dir"])
pure allowed(kind: Str, extra: Set[Str], numbers: Set[Int], erased: Any) -> Bool { kind in KINDS | extra }
pure merged(left: Set[Str], right: Set[Str]) -> Set[Str] { left | right }
pure wrong_result(left: Set[Str], right: Set[Str]) -> Set[Int] { let _ = left; let _ = right; set.empty() }
pure other(value: Set[Str]) -> Set[Str] { value }
assert allowed("file", set.from(["link"]), set.from([1, 2]), "erased")
assert "file" in merged(KINDS, set.from(["link"]))
"#);
        assert_eq!(GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "allowed").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let (binary, right) = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Union, right, .. }) => Some((instruction, right.raw() as usize)),
            _ => None,
        }).unwrap();
        assert!(matches!(decoder.expression_view(right).unwrap(), schema::ExprView::Param(1)));
        for slot in [2, 3] {
            let mut changed = program.clone();
            let words = changed.store.data[right].range().bounds(changed.store.extra.len()).unwrap();
            assert_eq!(words.len(), 1);
            changed.store.extra[words.start] = slot;
            assert!(changed.store.in_place.get().is_none());
            let failure = FullVerifier::verify(&changed).expect_err("a different or erased Set domain cannot supply the operand");
            assert!(failure.message.contains("membership container has no producer contract"), "{}", failure.message);
        }
        let mut wrong_operator = program.clone();
        let operation = wrong_operator.store.binary_ops.iter_mut().find(|op| **op == crate::syntax::node::BinaryOp::Union).unwrap();
        *operation = crate::syntax::node::BinaryOp::Add;
        assert!(matches!(decoder_for_function(&wrong_operator.store, owner).unwrap().expression_view(binary).unwrap(), schema::ExprView::Binary { op: crate::syntax::node::BinaryOp::Add, .. }));
        assert!(wrong_operator.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_operator).expect_err("arithmetic addition cannot stand in for set union");
        assert!(failure.message.contains("ground producer form has no executable type proof: ExprBinary"), "{}", failure.message);
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "other").unwrap();
        let foreign_decoder = decoder_for_function(&program.store, foreign).unwrap();
        let foreign_source = program.store.function_instruction_range(foreign).unwrap().find(|&instruction| matches!(foreign_decoder.expression_view(instruction), Ok(schema::ExprView::Param(0)))).unwrap();
        let mut wrong_owner = program.clone();
        let words = wrong_owner.store.data[binary].range().bounds(wrong_owner.store.extra.len()).unwrap();
        assert_eq!(words.len(), 4);
        assert_eq!(wrong_owner.store.extra[words.start + 2] as usize, right);
        wrong_owner.store.extra[words.start + 2] = foreign_source as u32;
        assert!(wrong_owner.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_owner).expect_err("a set operator cannot borrow an operand from another function");
        assert_eq!(failure.message, "full IR instruction belongs to another function");
        let merged = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "merged").unwrap();
        let wrong = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "wrong_result").unwrap();
        let mut wrong_result = program.clone();
        wrong_result.store.functions[merged].contract = wrong_result.store.functions[wrong].contract;
        wrong_result.store.functions[merged].checked_return_type = wrong_result.store.functions[wrong].checked_return_type;
        assert!(wrong_result.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_result).expect_err("a Set[Str] operation cannot establish a Set[Int] return contract");
        assert_eq!(failure.message, "membership operands have no checked domain");
    }

    #[test]
    fn joined_assertions_require_the_same_authenticated_boolean_binding() {
        let program = build(r#"
proc narrow(value: Str?, unrelated: Bool, choose: Bool) [error] -> Str {
    let available = value != null
    if choose { assert available } else { assert available }
    value
}
test joined { assert narrow("ready", true, false) == "ready" }
"#);
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "narrow").unwrap();
        let decoder = decoder_for_function(&program.store, owner).unwrap();
        let mut conditions = Vec::new();
        for instruction in program.store.function_instruction_range(owner).unwrap() {
            if program.store.tags[instruction] != FullTag::StmtAssert { continue; }
            let schema::StmtView::Assert { value, .. } = decoder.statement_view(instruction).unwrap() else { unreachable!() };
            assert!(matches!(decoder.expression_view(value.raw() as usize).unwrap(), schema::ExprView::Param(_)));
            conditions.push(program.store.data[value.raw() as usize].range().start as usize);
        }
        assert_eq!(conditions.len(), 2);
        let mut forged = program.clone();
        forged.store.extra[conditions[1]] = 1;
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert_eq!(error.message, "ground producer value disagrees with its checked contract");
        forged.store.extra[conditions[0]] = 1;
        let error = FullVerifier::verify(&forged).unwrap_err();
        assert_eq!(error.message, "ground producer value disagrees with its checked contract");
    }

    #[test]
    fn contextual_relative_path_arguments_require_their_literal_bytes() {
        let program = build(r#"proc check(root: FsRoot) [fs,error] { root.write(p"data", "x") }"#);
        FullVerifier::verify(&program).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "check").unwrap();
        let path = program.store.function_instruction_range(owner).unwrap().find(|&instruction| program.store.tags[instruction] == FullTag::ExprPath).unwrap();
        let raw = program.store.payload(program.store.data[path].range()).unwrap()[0];
        let bytes = crate::runtime::eval::indexed::IrBytesId::from_raw(raw).unwrap();
        let range = program.store.bytes[bytes.index()].bounds(program.store.byte_data.len()).unwrap();
        assert_eq!(&program.store.byte_data[range.clone()], b"data");
        let mut escaped = program.clone();
        escaped.store.byte_data[range.start] = b'/';
        let error = FullVerifier::verify(&escaped).unwrap_err();
        assert_eq!(error.message, "ground native operation arguments have no matching contract");
    }

}

#[cfg(test)]
mod structured_pipeline_tests {
    use super::super::FullSchemeBodyFactKind;
    use super::*;
    use super::super::super::{FullBuilder, FullVerifier};

    fn prepare(source: &str) -> super::super::super::FullProgram {
        let mut sources = crate::source::SourceMap::default();
        let source_id = sources.add_file("generic-structured-pipeline.xsh", source.to_owned());
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        let program = FullBuilder::build_compact(&parsed.arena, &checked, source, Arc::new(sources), source_id).unwrap();
        FullVerifier::verify(&program).unwrap();
        program
    }

    #[test]
    fn generic_noncompletion_requires_actual_callbacks_cardinality_and_owners() {
        let _bound = crate::runtime::eval::lower::BoundSchemeOperands::new();
        use super::super::super::schemes::FullSchemeBodyFactValue as Fact;
        for (input, callback_write) in [("[1]", ""), ("[@[1], @other]", ""), ("[1]", "written = other;")] {
            let declaration = if callback_write.is_empty() { "pure" } else { "proc" };
            let source = format!(r#"
{declaration} target(marker, other: List[Int], flag: Bool) -> Int {{
  var written = [1]
  let empty: List[Int] = []
  let ignored = {input} |> map {{ |item| {callback_write} return 1 }} |> sort |> take(0)
  written = [1]
  let _ = empty
  let _ = marker
  let _ = flag
  0
}}
pure foreign(marker) -> Int {{ let ignored = [1] |> map {{ |item| return 2 }}; let _ = marker; 0 }}
"#);
            let mut program = prepare(&source);
            assert_eq!(super::super::GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
            program.store.in_place.take();
            assert!(program.store.in_place.get().is_none());
            FullVerifier::verify(&program).unwrap();
            program.store.in_place.take();
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "target").unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
            let pipeline = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ListPipeline { .. }))).unwrap();
            let schema::ExprView::ListPipeline { input: source_input, mut stages, .. } = decoder.expression_view(pipeline).unwrap() else { unreachable!() };
            let stage_block = stages.block_identity_for_test();
            let super::super::super::StageView::Map { value: callback, .. } = stages.next().unwrap().unwrap() else { panic!("the actual first stage is the map") };
            assert_eq!(stages.count(), 2);
            let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(callback.raw() as usize).unwrap() else { panic!("the callback preserves its physical return block") };
            let returned = body.by_ref().map(|statement| statement.unwrap().raw() as usize).find(|&instruction| program.store.tags[instruction] == FullTag::StmtReturn).unwrap();
            let schema::ExprView::ValueBlock { mut body, .. } = decoder.expression_view(source_input.raw() as usize).unwrap() else { panic!("actual input is an ANF value block") };
            let statements = body.by_ref().map(|statement| statement.unwrap().raw() as usize).collect::<Vec<_>>();
            let schema::StmtView::Value { value: source_read } = decoder.statement_view(*statements.last().unwrap()).unwrap() else { unreachable!() };
            let source_read = source_read.raw() as usize;
            let schema::ExprView::Param(source_slot) = decoder.expression_view(source_read).unwrap() else { unreachable!() };
            let source_declaration = statements.iter().copied().find(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Let { slot, .. }) if slot == source_slot)).unwrap();
            let flag = range.clone().find(|&instruction| matches!(decoder.expression_view(instruction), Ok(schema::ExprView::Param(2)))).unwrap();
            let actual_member = statements.iter().copied().find_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Let { value, .. }) if program.store.tags[value.raw() as usize] == FullTag::ExprInt => Some(value.raw() as usize),
                _ => None,
            }).unwrap();
            let written = range.clone().find_map(|instruction| match decoder.statement_view(instruction) { Ok(schema::StmtView::Assign { slot, .. }) => Some(slot), _ => None }).unwrap();
            let empty = range.clone().find_map(|instruction| match decoder.statement_view(instruction) {
                Ok(schema::StmtView::Let { slot, value, .. }) if matches!(decoder.expression_view(value.raw() as usize), Ok(schema::ExprView::List(values)) if values.len() == 0) => Some(slot),
                _ => None,
            }).expect("the actual empty initializer is present in the same owner");
            let declaration_fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == source_declaration && matches!(fact.value, Fact::LocalImmutable(_))).unwrap();
            let mut mutable_snapshot = program.clone();
            let Fact::LocalImmutable(ty) = mutable_snapshot.store.scheme_body_facts[declaration_fact].value else { unreachable!() };
            mutable_snapshot.store.scheme_body_facts[declaration_fact].value = Fact::LocalMutable(ty);
            assert!(mutable_snapshot.store.in_place.get().is_none());
            FullVerifier::verify(&mutable_snapshot).expect("an actual single writer remains a stable snapshot without later writes");
            if callback_write.is_empty() {
            let mut completing_callback = program.clone();
            completing_callback.store.tags[returned] = FullTag::StmtValue;
            assert!(completing_callback.store.in_place.get().is_none());
            let failure = FullVerifier::verify(&completing_callback).expect_err("a completing callback cannot claim NoCompletion");
            assert_eq!(failure.message, "generic completion fact can produce a value");
            }
            for slot in [1, written, empty] {
                let mut changed_input = program.clone();
                changed_input.store.extra[program.store.data[source_read].range().start as usize] = slot as u32;
                assert!(changed_input.store.in_place.get().is_none());
                let failure = FullVerifier::verify(&changed_input).expect_err("header, written, or empty actual sources cannot manufacture required demand");
                assert_eq!(failure.message, "generic completion fact can produce a value");
            }
            let mut wrong_member = program.clone();
            wrong_member.store.tags[actual_member] = FullTag::ExprParam;
            wrong_member.store.data[actual_member] = program.store.data[flag];
            assert!(wrong_member.store.in_place.get().is_none());
            let failure = FullVerifier::verify(&wrong_member).expect_err("completion-only permission does not replace actual member type proof");
            assert_eq!(failure.message, "generic body expression disagrees with its checked type");
            let mut skipped_callback = program.clone();
            let words = program.store.blocks[stage_block.index()].instructions.bounds(program.store.extra.len()).unwrap();
            assert_eq!(program.store.extra[words.start], 3);
            skipped_callback.store.extra[words.start + 1..words.start + 4].rotate_right(1);
            assert!(skipped_callback.store.in_place.get().is_none());
            let failure = FullVerifier::verify(&skipped_callback).expect_err("take zero before the map prevents required callback demand");
            assert_eq!(failure.message, "generic completion fact can produce a value");
            let foreign_owner = program.store.scheme_body_facts.iter().find(|fact| matches!(fact.value, Fact::NoCompletion) && !range.contains(&(fact.instruction as usize))).unwrap().function;
            let mut foreign = program;
            let fact = foreign.store.scheme_body_facts.iter_mut().find(|fact| fact.instruction as usize == pipeline && matches!(fact.value, Fact::NoCompletion)).unwrap();
            fact.function = foreign_owner;
            assert!(foreign.store.in_place.get().is_none());
            let failure = FullVerifier::verify(&foreign).expect_err("completion fact must belong to the actual owner");
            assert_eq!(failure.message, "generic body fact has invalid ownership");
        }
    }

    #[test]
    fn noncompleting_resource_scope_requires_all_return_paths() {
        use super::super::super::schemes::FullSchemeBodyFactValue as Fact;
        let source = "proc scoped(parent: Path, value, choose: Bool) [fs, error] -> Result[Path] { let _ = value; with root = fs.tempdir_in(parent)? { let temporary = root.host_path()?; if choose { return Ok(temporary) } else { return Ok(temporary) } }? }\n";
        let mut program = prepare(source);
        program.store.in_place.take();
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "scoped").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        assert!(program.store.scheme_body_facts.iter().any(|fact| range.contains(&(fact.instruction as usize)) && matches!(fact.value, Fact::NoCompletion)));
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let returned = range.filter(|&instruction| matches!(decoder.statement_view(instruction), Ok(schema::StmtView::Return { value })
            if !program.store.scheme_body_facts.iter().any(|fact| fact.instruction == value.raw() && matches!(fact.value, Fact::NoCompletion)))).collect::<Vec<_>>();
        assert_eq!(returned.len(), 2);
        for instruction in returned {
            let mut completing = program.clone();
            completing.store.tags[instruction] = FullTag::StmtValue;
            let failure = FullVerifier::verify(&completing).expect_err("a resource body that falls through cannot claim NoCompletion");
            assert_eq!(failure.message, "generic completion fact can produce a value");
        }
    }

    #[test]
    fn noncompleting_bindings_keep_their_actual_authored_contracts() {
        use super::super::super::schemes::FullSchemeBodyFactValue as Fact;
        let source = "pure authored(value, flag: Bool) { let x: Any = [value] |> map { |item| return item }; let spare: Bool = flag; let _ = x; let _ = spare; value }\n";
        let mut program = prepare(source);
        assert_eq!(super::super::GroundProducerIndex::new(&program.store).unwrap().demand(), crate::runtime::eval::ProducerDemand::Needed);
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        FullVerifier::verify(&program).unwrap();
        program.store.in_place.take();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "authored").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let mut authored = None;
        let mut spare = None;
        for instruction in range.clone() {
            if let Ok(schema::StmtView::Let { value, annotation: Some(annotation), .. }) = decoder.statement_view(instruction) {
                match annotation.materialize().unwrap() {
                    Type::Any if program.store.scheme_body_facts.iter().any(|fact| fact.instruction == value.raw() && matches!(fact.value, Fact::NoCompletion)) => authored = Some(instruction),
                    Type::Bool => spare = Some(instruction),
                    _ => {}
                }
            }
        }
        let authored = authored.unwrap();
        let spare = spare.unwrap();
        let authored_fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == authored && matches!(fact.value, Fact::LocalImmutable(_))).unwrap();
        let spare_fact = program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == spare && matches!(fact.value, Fact::LocalImmutable(_))).unwrap();
        let mut wrong_contract = program.clone();
        let previous = wrong_contract.store.scheme_body_facts[authored_fact].value;
        wrong_contract.store.scheme_body_facts[authored_fact].value = wrong_contract.store.scheme_body_facts[spare_fact].value;
        wrong_contract.store.scheme_body_facts[spare_fact].value = previous;
        assert!(wrong_contract.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_contract).expect_err("no completion does not authorize changing a physical authored contract");
        assert_eq!(failure.message, "generic noncompleting declaration changes its authored storage contract");
        let first = program.store.data[authored].range().bounds(program.store.extra.len()).unwrap();
        let second = program.store.data[spare].range().bounds(program.store.extra.len()).unwrap();
        assert_eq!(first.len(), second.len());
        assert!(first.len() > 2);
        let mut wrong_annotation = program.clone();
        for offset in 2..first.len() { wrong_annotation.store.extra.swap(first.start + offset, second.start + offset); }
        let changed = super::super::decoder_for_function(&wrong_annotation.store, owner).unwrap();
        let schema::StmtView::Let { annotation: Some(annotation), .. } = changed.statement_view(authored).unwrap() else { panic!("the mutated authored annotation remains physical") };
        assert_eq!(annotation.materialize().unwrap(), Type::Bool);
        assert!(wrong_annotation.store.in_place.get().is_none());
        let failure = FullVerifier::verify(&wrong_annotation).expect_err("the exact physical annotation must agree with declared storage");
        assert_eq!(failure.message, "annotated local has no checked slot type");
    }

    #[test]
    fn noncompleting_map_sort_requires_its_cold_callback_and_owner() {
        let source = "pure target() -> Int { let ignored = [1] |> map { |item| return item } |> sort |> take(0) }\npure foreign() -> Int { let ignored = [2] |> map { |item| return item } |> sort |> take(0) }\n";
        let mut sources = crate::source::SourceMap::default();
        let source_id = sources.add_file("noncompleting-map-sort.xsh", source.to_owned());
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
        let mut program = FullBuilder::build_compact(&parsed.arena, &checked, source, Arc::new(sources), source_id).unwrap();
        program.store.in_place.take();
        assert!(program.store.in_place.get().is_none());
        super::super::prepare_tables(&program.store).unwrap();
        let mut ground_functions = program.store.functions.iter().filter(|function| program.store.string(function.name).is_ok_and(|name| name == "target" || name == "foreign"));
        assert_eq!(ground_functions.clone().count(), 2);
        assert!(ground_functions.all(|function| matches!(function.contract, super::super::super::FullCallableContract::Ground(_))));
        FullVerifier::verify(&program).unwrap();

        let map_stage = |program: &super::super::super::FullProgram, name: &str| {
            let owner = program.store.functions.iter().position(|function| {
                program.store.string(function.name).is_ok_and(|function_name| function_name == name)
            }).unwrap();
            let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
            let pipeline = program.store.function_instruction_range(owner).unwrap().find(|&instruction| {
                matches!(decoder.expression_view(instruction), Ok(schema::ExprView::ListPipeline { .. }))
            }).unwrap();
            let schema::ExprView::ListPipeline { mut stages, .. } = decoder.expression_view(pipeline).unwrap() else { unreachable!() };
            while let Some(stage) = stages.next_with_id() {
                let stage = stage.unwrap();
                let decoded = super::super::super::StageView::decode(
                    super::super::super::DecodeContext::from_decoder(&decoder),
                    stage.id.raw(),
                ).unwrap();
                match decoded {
                    super::super::super::StageView::Map { value, .. }
                    | super::super::super::StageView::MapBlock { value, .. } => {
                        return (stage.id.raw() as usize, value.raw() as usize);
                    }
                    _ => {}
                }
            }
            panic!("{name} has a map stage");
        };

        let (target_stage, _) = map_stage(&program, "target");
        let (_, foreign_value) = map_stage(&program, "foreign");
        let stage_range = program.store.stage_data[target_stage]
            .range()
            .bounds(program.store.extra.len())
            .unwrap();

        let mut value_instead_of_return = program.clone();
        value_instead_of_return.store.in_place.take();
        assert!(value_instead_of_return.store.in_place.get().is_none());
        let target_owner = value_instead_of_return.store.functions.iter().position(|function| {
            value_instead_of_return.store.string(function.name).is_ok_and(|name| name == "target")
        }).unwrap();
        let returned = value_instead_of_return.store.function_instruction_range(target_owner).unwrap()
            .find(|&instruction| value_instead_of_return.store.tags[instruction] == FullTag::StmtReturn)
            .unwrap();
        value_instead_of_return.store.tags[returned] = FullTag::StmtValue;
        super::super::prepare_tables(&value_instead_of_return.store).unwrap();
        let value_denial = FullVerifier::verify(&value_instead_of_return).expect_err("a Value statement cannot claim the noncompleting map callback");
        assert_eq!(value_denial.message, "function 0 body does not terminate with a return");

        let mut foreign_callback = program;
        foreign_callback.store.in_place.take();
        assert!(foreign_callback.store.in_place.get().is_none());
        foreign_callback.store.extra[stage_range.start + 1] = foreign_value as u32;
        super::super::prepare_tables(&foreign_callback.store).unwrap();
        let foreign_denial = FullVerifier::verify(&foreign_callback).expect_err("a map stage cannot borrow a callback value from another function");
        assert_eq!(foreign_denial.message, "full IR instruction belongs to another function");
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_reduce_by_executes_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-reduce-by.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-reduce-by.xsh", crate::loader::entry_source_from_text("generic-pipeline-reduce-by.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_reduce_by", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
            for (entry, message) in [("invalid_reduce_key", "reduce-by key must be Str, Int, or Bool"), ("invalid_reduce_mode", "reduce-by requires exactly one enabled reduction mode")] {
                let result = prepared.eval_test(entry, crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
                assert_ne!(result.output.status, 0, "{entry}, force_frames={force_frames}: {:?}", result.result);
                assert!(result.output.diagnostics.iter().any(|diagnostic| diagnostic.message.contains(message)), "{entry}, force_frames={force_frames}: {:?}", result.output.diagnostics);
            }
        }
    }

    #[test]
    fn generic_pipeline_reduce_by_authenticates_callback_and_configuration_scopes() {
        let program = prepare(r#"pure scoped(value, marker) { let first = [marker] |> reduce-by(min: true) { |item| { key: "bucket", value: item } }; [value] |> reduce-by(max: true) { |item| { key: "bucket", value: item } } }"#);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "scoped").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let slots = range.clone().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                super::super::super::StageView::ReduceByConfigured { item_slot, .. } => Some(item_slot),
                _ => None,
            },
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(slots.len(), 2);
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == slots[1])).unwrap();
        let mut escaped = program.clone();
        escaped.store.extra[program.store.data[read].range().start as usize] = slots[0] as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
        let configured = prepare("pure configured(value, flag: Bool) { [value] |> reduce-by(min: flag) { |item| { key: \"bucket\", value: item } } }\n");
        let owner = configured.store.functions.iter().position(|function| configured.store.string(function.name).unwrap() == "configured").unwrap();
        let decoder = super::super::decoder_for_function(&configured.store, owner).unwrap();
        let range = configured.store.function_instruction_range(owner).unwrap();
        let item_slot = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                super::super::super::StageView::ReduceByConfigured { item_slot, .. } => Some(item_slot),
                _ => None,
            },
            _ => None,
        }).unwrap();
        let flag = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let mut escaped = configured.clone();
        escaped.store.extra[configured.store.data[flag].range().start as usize] = item_slot as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
        for source in [
            r#"pure invalid(value) { [value] |> reduce-by(min: true) { |item| { key: "bucket" } } }"#,
            r#"pure invalid(value) { [value] |> reduce-by(min: true, max: true) { |item| { key: "bucket", value: item } } }"#,
            r#"pure invalid(value) { [value] |> reduce-by(min: true, jobs: 0) { |item| { key: "bucket", value: item } } }"#,
        ] {
            let mut sources = crate::source::SourceMap::default();
            let source_id = sources.add_file("invalid-reduce-by.xsh", source.to_owned());
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
            assert!(!checked.diagnostics.is_empty(), "{source}");
        }
    }

    #[test]
    fn generic_pipeline_reduce_by_retains_actual_value_correlation() {
        prepare("pure reduced(value) { [value] |> reduce-by(min: true) { |item| { key: \"bucket\", value: item } } }\n");
        prepare("pure reduced(row) { [row] |> reduce-by(min: true) { |item| item } }\n");
    }

    #[test]
    fn typed_pipeline_reduce_by_converts_actual_integer_keys() {
        prepare("pure keyed(values: List[Int]) { values |> reduce-by(sum: true) { |item| { key: item, value: 1 } } }\n");
        prepare(r#"type Row = {key: Str, value: Int}
pure nominal(values: List[Int]) { values |> reduce-by(sum: true) { |item| Row(key: "bucket", value: item) } }"#);
    }

    #[test]
    fn generic_pipeline_adapters_reject_forged_sources_configuration_and_owners() {
        let program = prepare("pure chunks(marker, input: Bytes, size: Int, other: Bool) { let _ = marker; input |> bytes.chunks(size) }\npure foreign(marker, input: Bytes, size: Int, other: Bool) { let _ = marker; input |> bytes.chunks(size) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "chunks").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let input = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { input, .. }) => Some(input.raw() as usize),
            _ => None,
        }).unwrap();
        let source_read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(1)))).unwrap();
        let mut wrong_source = program.clone();
        wrong_source.store.extra[program.store.data[source_read].range().start as usize] = 3;
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let size = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(2)))).unwrap();
        let mut wrong_size = program.clone();
        wrong_size.store.extra[program.store.data[size].range().start as usize] = 3;
        assert!(FullVerifier::verify(&wrong_size).is_err());
        let mut wrong_owner = program.clone();
        let fact = wrong_owner.store.scheme_body_facts.iter_mut().find(|fact| fact.function.index() == owner && fact.instruction as usize == input).unwrap();
        fact.function = super::super::super::IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    #[test]
    fn generic_pipeline_table_rejects_forged_row_configuration_and_owner_facts() {
        let program = prepare("proc display(marker, row, columns: List[Str], wrong: Bool) [] -> Unit { let _ = marker; [row] |> table.print(columns: columns) }\nproc foreign(marker, row, columns: List[Str], wrong: Bool) [] -> Unit { let _ = marker; [row] |> table.print(columns: columns) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "display").unwrap();
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "foreign").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        for slot in [1, 2] {
            let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(actual)) if actual == slot)).unwrap();
            let mut wrong = program.clone();
            wrong.store.extra[program.store.data[read].range().start as usize] = 3;
            assert!(FullVerifier::verify(&wrong).is_err(), "forged slot {slot}");
        }
        let input = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { input, .. }) => Some(input.raw() as usize),
            _ => None,
        }).unwrap();
        let mut wrong_owner = program.clone();
        let fact = wrong_owner.store.scheme_body_facts.iter_mut().find(|fact| fact.function.index() == owner && fact.instruction as usize == input).unwrap();
        fact.function = super::super::super::IrFunctionId::new(foreign).unwrap();
        assert!(FullVerifier::verify(&wrong_owner).is_err());
    }

    fn opaque_literal_list_source(typed: bool) -> String {
        let source = r#"type ColdRecord = {value: Int}
pure identity(value) { value }
pure observed(value: List[Any], spare: Bool, unknown: Any) -> List[List[Any]] { let _ = spare; let _ = unknown; identity([value]) }
pure text() -> Str { "wrong" }
pure erased(value: Any) -> Any { value }
pure flags(flag: Bool) -> List[Bool] { [flag] }
pure row() -> ColdRecord { {value: 1} }
let opaque: Any = 7
let nested: List[Any] = [opaque]
let kept = observed(nested, false, opaque)
"#;
        if typed { source.replace("pure identity(value)", "pure identity(value: List[List[Any]]) -> List[List[Any]]") } else { source.to_owned() }
    }

    #[test]
    fn typed_literal_list_arguments_preserve_nested_opaque_data() {
        prepare(&opaque_literal_list_source(true));
    }

    #[test]
    fn generic_literal_list_arguments_preserve_nested_opaque_data() {
        prepare(&opaque_literal_list_source(false));
    }

    #[test]
    fn literal_list_data_contexts_require_actual_members_roles_and_owners() {
        use super::super::super::{ExecutableOwner, FullCallableContract, FullCheckedExprPurpose, FullCheckedExprType, IrFunctionId};
        let program = prepare(&opaque_literal_list_source(false));
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "observed").unwrap();
        let owner_id = IrFunctionId::new(owner).unwrap();
        let context = program.store.checked_expr_types.iter().position(|fact| matches!(fact.purpose, FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(function)) if function == owner_id)).unwrap();
        let instruction = program.store.checked_expr_types[context].instruction as usize;
        assert_eq!(program.store.tags[instruction], FullTag::ExprList);
        let return_type = |name| {
            let function = program.store.functions.iter().find(|function| program.store.string(function.name).unwrap() == name).unwrap();
            let FullCallableContract::Ground(signature) = function.contract else { panic!("the cold types are ordinary authored contracts") };
            program.store.semantic.signature_return_type(signature).unwrap()
        };
        for name in ["text", "erased", "flags"] {
            let mut wrong_type = program.clone();
            wrong_type.store.in_place.take();
            wrong_type.store.checked_expr_types[context].type_id = return_type(name);
            assert!(FullVerifier::verify(&wrong_type).is_err(), "forged context {name}");
        }
        let foreign = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "flags").unwrap();
        let mut wrong_owner = program.clone();
        wrong_owner.store.in_place.take();
        wrong_owner.store.checked_expr_types[context].purpose = FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(IrFunctionId::new(foreign).unwrap()));
        assert!(FullVerifier::verify(&wrong_owner).is_err());
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let schema::ExprView::List(mut values) = decoder.expression_view(instruction).unwrap() else { unreachable!() };
        let child = values.next().unwrap().unwrap().raw() as usize;
        assert!(matches!(decoder.expression_view(child).unwrap(), schema::ExprView::Param(0)));
        let mut wrong_child = program.clone();
        wrong_child.store.in_place.take();
        wrong_child.store.extra[program.store.data[child].range().start as usize] = 1;
        assert!(FullVerifier::verify(&wrong_child).is_err());
        let opaque = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(2)))).unwrap();
        for ty in [program.store.checked_expr_types[context].type_id, return_type("row")] {
            let mut invented_shape = program.clone();
            invented_shape.store.in_place.take();
            let fact = FullCheckedExprType { instruction: opaque as u32, type_id: ty, purpose: FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(owner_id)) };
            match invented_shape.store.checked_expr_types.binary_search_by_key(&(opaque as u32), |fact| fact.instruction) {
                Ok(index) => invented_shape.store.checked_expr_types[index] = fact,
                Err(index) => invented_shape.store.checked_expr_types.insert(index, fact),
            }
            assert!(FullVerifier::verify(&invented_shape).is_err());
        }
        let decoder = super::super::decoder_for_function(&program.store, foreign).unwrap();
        let unused = program.store.function_instruction_range(foreign).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::List(_)))).unwrap();
        let mut unused_context = program.clone();
        unused_context.store.in_place.take();
        let fact = FullCheckedExprType { instruction: unused as u32, type_id: return_type("flags"), purpose: FullCheckedExprPurpose::ProducerContext(ExecutableOwner::Function(IrFunctionId::new(foreign).unwrap())) };
        match unused_context.store.checked_expr_types.binary_search_by_key(&(unused as u32), |fact| fact.instruction) {
            Ok(index) => unused_context.store.checked_expr_types[index] = fact,
            Err(index) => unused_context.store.checked_expr_types.insert(index, fact),
        }
        assert!(FullVerifier::verify(&unused_context).unwrap_err().message.contains("unused"));
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_aggregates_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-aggregates.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-aggregates.xsh", crate::loader::entry_source_from_text("generic-pipeline-aggregates.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_aggregates", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn generic_pipeline_aggregate_predicates_authenticate_domains_subjects_and_inputs() {
        use crate::sema::sealed_operation::{SealedOperationSignature, TypeDomain};
        use crate::sema::schemes::SealedOperationBinding;
        use super::super::super::schemes::FullSealedOperation;
        let program = prepare("pure selected(value, other) { let _ = other; [value] |> min() }\nlet kept = selected(7, true)\n");
        let (predicate, subject) = program.store.scheme_operations.iter().enumerate().find_map(|(index, operation)| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::MinMaxItem, subject } => Some((index, *subject)),
            _ => None,
        }).unwrap();
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "selected").unwrap();
        let super::super::super::FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("selected is generic") };
        let other = program.store.scheme_params[program.store.schemes[scheme.index()].params.start as usize + 1].ty;
        assert_ne!(subject, other);
        let cold = || { let mut program = program.clone(); program.store.in_place.take(); program };
        let mut wrong_domain = cold();
        wrong_domain.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::CountKey, subject };
        for binding in &mut wrong_domain.store.call_operation_bindings {
            if matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::MinMaxItem))) {
                *binding = SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::CountKey));
            }
        }
        FullVerifier::verify(&wrong_domain).expect_err("a min stage must retain its own canonical item domain");
        let mut wrong_subject = cold();
        wrong_subject.store.scheme_operations[predicate] = FullSealedOperation::TypePredicate { domain: TypeDomain::MinMaxItem, subject: other };
        FullVerifier::verify(&wrong_subject).expect_err("another valid binder cannot prove the actual min item");
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let input = program.store.function_instruction_range(owner).unwrap().find(|instruction|
            matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(0))))
            .expect("the staged list input reads its actual header item");
        let mut wrong_input = cold();
        wrong_input.store.extra[program.store.data[input].range().start as usize] = 1;
        FullVerifier::verify(&wrong_input).expect_err("stage result facts cannot replace the actual source item");
    }

    #[test]
    fn generic_pipeline_aggregate_domains_reject_outer_any_and_preserve_contract_text() {
        use crate::diagnostic::{DiagnosticCode, Severity};
        for stage in ["min", "max"] {
            let source = format!("pure selected(value) {{ [value] |> {stage}() }}\nlet unchecked: Any = 7\nlet kept = selected(unchecked)\n");
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = crate::sema::check::Checker::check_arena(&parsed.arena, &source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckDynamicBoundary)), "{source}\n{:?}", checked.diagnostics);
        }
        let source = "pure selected(values) { values |> min() }\n";
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
        let checked = crate::sema::check::Checker::check_arena(&parsed.arena, source);
        assert!(!checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), "{:?}", checked.diagnostics);
        let contract = checked.checked_declarations.functions.values().find(|function| function.name.as_str() == "selected").unwrap().callable_contract().unwrap();
        let shown = contract.to_string();
        assert!(shown.contains("MinMaxItem(") && shown.contains("Result["), "{shown}");
    }

    #[test]
    fn typed_pipeline_aggregates_order_supported_items() {
        prepare(r#"
pure total(values: List[Int]) -> Int { values |> sum() }
pure least_float(values: List[Float]) -> Result[Float] { values |> min() }
assert total([1, 2, 3]) == 6
assert least_float([9.0, 1.0]) == Ok(1.0)
"#);
    }

    #[test]
    fn inferred_pipeline_aggregates_preserve_item_and_result_relationships() {
        prepare(r#"
pure total(marker, values: List[Int]) -> Int { let _ = marker; values |> sum() }
pure least(value) { [value] |> min() }
pure greatest(value) { [value] |> max() }
let opaque: Result[Int, Str] = Err("data")
assert total(opaque, [1, 2, 3]) == 6
assert least(2) == Ok(2)
assert greatest("a") == Ok("a")
"#);
    }

    #[test]
    fn generic_pipeline_callbacks_keep_stage_items_lexically_owned() {
        let program = prepare("pure mapped(value) { [value] |> map { |item| item } |> map { |item| item } }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "mapped").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let slots = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => Some(stages.by_ref().map(|stage| match stage.unwrap() { super::super::super::StageView::Map { slot, .. } => slot, _ => panic!("map callback") }).collect::<Vec<_>>()),
            _ => None,
        }).unwrap();
        assert_eq!(slots.len(), 2);
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == slots[1])).unwrap();
        let mut escaped = program.clone();
        escaped.store.extra[program.store.data[read].range().start as usize] = slots[0] as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
        let program = prepare("pure mapped(value) { [value] |> map { |item| var local = item; local = item; local } }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "mapped").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let item_slot = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() { super::super::super::StageView::Map { slot, .. } => Some(slot), _ => panic!("map callback") },
            _ => None,
        }).unwrap();
        let assignment = range.clone().find(|instruction| matches!(decoder.statement_view(*instruction), Ok(schema::StmtView::Assign { .. } | schema::StmtView::AssignPath { .. }))).unwrap();
        let mut mutated_item = program.clone();
        mutated_item.store.extra[program.store.data[assignment].range().start as usize] = item_slot as u32;
        assert!(FullVerifier::verify(&mutated_item).is_err());
    }

    #[test]
    fn generic_pipeline_nullable_callbacks_retain_their_actual_item_proof() {
        let source = "pure optional_callback(value: Int?) -> Bool { value != null }\npure routed(value, other) { let action = optional_callback; let _ = other; [value] |> map(action) }\n";
        let program = prepare(source);
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "routed").unwrap();
        let super::super::super::FullCallableContract::Scheme(scheme) = program.store.functions[owner].contract else { panic!("nullable owner is quantified"); };
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let item_slot = range.clone().find_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                super::super::super::StageView::Map { slot, .. } => Some(slot),
                _ => None,
            },
            _ => None,
        }).unwrap();
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == item_slot)).unwrap();
        let mut wrong_binding = program.clone();
        wrong_binding.store.extra[program.store.data[read].range().start as usize] = 1;
        assert!(FullVerifier::verify(&wrong_binding).is_err());
        let list = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::List(_)))).unwrap();
        let schema::ExprView::List(mut values) = decoder.expression_view(list).unwrap() else { unreachable!() };
        let value = values.next().unwrap().unwrap().raw() as usize;
        let mut wrong_source = program.clone();
        wrong_source.store.extra[program.store.data[value].range().start as usize] = 1;
        assert!(FullVerifier::verify(&wrong_source).is_err());
        let mut missing_relation = program.clone();
        missing_relation.store.schemes[scheme.index()].applications.len = 0;
        assert!(FullVerifier::verify(&missing_relation).is_err());
        let source = format!("{source}let rejected = routed(\"wrong\", 1)\n");
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_arena(&parsed.arena, &source);
        assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{:?}", checked.diagnostics);
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_callbacks_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-callbacks.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-callbacks.xsh", crate::loader::entry_source_from_text("generic-pipeline-callbacks.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_callbacks", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_folds_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-folds.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-folds.xsh", crate::loader::entry_source_from_text("generic-pipeline-folds.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_folds", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn generic_pipeline_folds_authenticate_accumulators_and_lexical_owners() {
        for source in [
            "pure folded(value) { [value] |> fold(0) { |acc, item| acc } }\n",
            "pure folded(value) { let first = [value] |> fold(value) { |acc, item| item }; [first] |> fold(first) { |acc, item| item } }\n",
        ] {
            let program = prepare(source);
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "folded").unwrap();
            let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let slots = range.clone().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                    super::super::super::StageView::Fold { acc_slot, item_slot, .. } => Some((acc_slot, item_slot)),
                    _ => None,
                },
                _ => None,
            }).collect::<Vec<_>>();
            let (original, replacement) = match slots.as_slice() {
                [(acc, item)] => (*acc, *item),
                [(_, first), (_, second)] => (*second, *first),
                _ => panic!("one or two fold stages"),
            };
            let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == original)).unwrap();
            let mut escaped = program.clone();
            escaped.store.extra[program.store.data[read].range().start as usize] = replacement as u32;
            assert!(FullVerifier::verify(&escaped).is_err());
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_parallel_callbacks_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-parallel.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-parallel.xsh", crate::loader::entry_source_from_text("generic-pipeline-parallel.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_parallel", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_keys_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-keys.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-keys.xsh", crate::loader::entry_source_from_text("generic-pipeline-keys.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_keys", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn generic_parallel_and_key_stages_keep_their_callback_item_owners() {
        for stage in ["par-map(jobs: 1)", "group-by", "unique-by"] {
            let program = prepare(&format!("pure observed(value) {{ let first = [value] |> {stage} {{ |item| item }}; [value] |> {stage} {{ |item| item }} }}\n"));
            let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "observed").unwrap();
            let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
            let range = program.store.function_instruction_range(owner).unwrap();
            let slots = range.clone().filter_map(|instruction| match decoder.expression_view(instruction) {
                Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                    super::super::super::StageView::ParMap { slot, .. }
                    | super::super::super::StageView::GroupBy { slot, .. }
                    | super::super::super::StageView::UniqueBy { slot, .. } => Some(slot),
                    _ => None,
                },
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(slots.len(), 2);
            let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == slots[1])).unwrap();
            let mut escaped = program.clone();
            escaped.store.extra[program.store.data[read].range().start as usize] = slots[0] as u32;
            assert!(FullVerifier::verify(&escaped).is_err(), "{stage}");
        }
    }

    #[test]
    fn generic_pipeline_key_predicates_authenticate_actual_subjects_and_bindings() {
        use crate::sema::sealed_operation::{SealedOperationSignature, TypeDomain};
        use crate::sema::schemes::SealedOperationBinding;
        use super::super::super::schemes::FullSealedOperation;
        let program = prepare("pure ordered(value, marker) { let _ = [marker] |> count { |item| item }; [value] |> sort }\nlet rows = ordered(7, true)\n");
        let (sort, subject) = program.store.scheme_operations.iter().enumerate().find_map(|(index, operation)| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::SortKey, subject } => Some((index, *subject)),
            _ => None,
        }).unwrap();
        let other = program.store.scheme_operations.iter().find_map(|operation| match operation {
            FullSealedOperation::TypePredicate { domain: TypeDomain::CountKey, subject: other } if *other != subject => Some(*other),
            _ => None,
        }).unwrap();
        let mut wrong_domain = program.clone();
        wrong_domain.store.scheme_operations[sort] = FullSealedOperation::TypePredicate { domain: TypeDomain::CountKey, subject };
        assert!(FullVerifier::verify(&wrong_domain).is_err());
        let mut wrong_subject = program.clone();
        wrong_subject.store.scheme_operations[sort] = FullSealedOperation::TypePredicate { domain: TypeDomain::SortKey, subject: other };
        assert!(FullVerifier::verify(&wrong_subject).is_err());
        let mut wrong_binding = program.clone();
        let binding = wrong_binding.store.call_operation_bindings.iter_mut().find(|binding| matches!(binding, SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::SortKey)))).unwrap();
        *binding = SealedOperationBinding::Selected(SealedOperationSignature::TypePredicate(TypeDomain::CountKey));
        assert!(FullVerifier::verify(&wrong_binding).is_err());
    }

    #[test]
    fn generic_pipeline_observers_keep_unit_consumption_and_item_scopes() {
        let program = prepare("pure observed(value) { let first = [value] |> tee { |item| let _ = item }; [value] |> tee { |item| let _ = item } }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "observed").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let slots = range.clone().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                super::super::super::StageView::Tee { slot, .. } => Some(slot),
                _ => None,
            },
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(slots.len(), 2);
        let read = range.clone().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Param(slot)) if slot == slots[1])).unwrap();
        let mut escaped = program.clone();
        escaped.store.extra[program.store.data[read].range().start as usize] = slots[0] as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
        for stage in ["each", "tee"] {
            for callback in ["proc callback(value: Int) -> Int { value }", "proc callback(value: Int) -> Result[Int, Str] { Ok(value) }"] {
                let source = format!("{callback}\nproc rejected(value) {{ [value] |> {stage}(callback) }}\n");
                let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let checked = crate::sema::check::Checker::check_arena(&parsed.arena, &source);
                assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}\n{:?}", checked.diagnostics);
            }
        }
        for (stage, result) in [("each", "Unit"), ("tee", "List[Int]")] {
            // A proc whose effect clause leaves out `error` cannot fail; a pure
            // function fails as a proc declared `-> T` does, and verifies.
            for (declaration, forbidden) in [("proc rejected(value: Int) []".to_owned(), true), (format!("pure rejected(value: Int) -> {result}"), false)] {
                let source = format!("pure fallible(value: Int) -> Result[Unit, Str] {{ Err(\"failure\") }}\n{declaration} {{ [value] |> {stage}(fallible) }}\n");
                let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let checked = crate::sema::check::Checker::check_arena(&parsed.arena, &source);
                let rejected = checked.diagnostics.iter().any(|diagnostic| matches!(diagnostic.code, Some(crate::diagnostic::DiagnosticCode::CheckEffectViolation | crate::diagnostic::DiagnosticCode::CheckTryContext)));
                assert_eq!(rejected, forbidden, "{source}\n{:?}", checked.diagnostics);
                if !forbidden { let _ = prepare(&source); }
            }
        }
        let program = prepare("proc observe(value) -> Result[Unit, Str] { Ok() }\nproc typed(value: Str, other: Int) { let _ = other; [value] |> tee(observe) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "typed").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let call = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Call { .. }))).unwrap();
        let instance = program.store.call_instantiations.binary_search_by_key(&(call as u32), |instance| instance.instruction).unwrap();
        let mut missing_instance = program.clone();
        missing_instance.store.call_instantiations.remove(instance);
        assert!(FullVerifier::verify(&missing_instance).is_err());
        let list = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::List(_)))).unwrap();
        let schema::ExprView::List(mut values) = decoder.expression_view(list).unwrap() else { unreachable!() };
        let read = values.next().unwrap().unwrap().raw() as usize;
        assert!(matches!(decoder.expression_view(read), Ok(schema::ExprView::Param(0))));
        let mut wrong_typed_source = program.clone();
        wrong_typed_source.store.extra[program.store.data[read].range().start as usize] = 1;
        assert!(FullVerifier::verify(&wrong_typed_source).is_err());
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_observers_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-observers.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-observers.xsh", crate::loader::entry_source_from_text("generic-pipeline-observers.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_observers", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_pipeline_shapes_execute_after_disposal_on_both_routes() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime/generic-pipeline-shapes.xsh")).unwrap();
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-pipeline-shapes.xsh", crate::loader::entry_source_from_text("generic-pipeline-shapes.xsh", source), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_shapes", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

    #[test]
    fn generic_pipeline_shapes_authenticate_configuration_scopes_and_argv_modes() {
        let program = prepare("pure batched(value) { [value] |> batch(count: 1, max_argv: false) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "batched").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let flag = program.store.function_instruction_range(owner).unwrap().find(|instruction| matches!(decoder.expression_view(*instruction), Ok(schema::ExprView::Bool(false)))).unwrap();
        let mut enabled = program.clone();
        enabled.store.extra[program.store.data[flag].range().start as usize] = 1;
        assert!(FullVerifier::verify(&enabled).is_err());
        let program = prepare("pure ranged(value) { let first = [value] |> range(0, 2); [value] |> range(3, 5) }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "ranged").unwrap();
        let decoder = super::super::decoder_for_function(&program.store, owner).unwrap();
        let ends = program.store.function_instruction_range(owner).unwrap().filter_map(|instruction| match decoder.expression_view(instruction) {
            Ok(schema::ExprView::ListPipeline { mut stages, .. }) => match stages.next().unwrap().unwrap() {
                super::super::super::StageView::Range { end, .. } => Some(end.raw() as usize),
                _ => None,
            },
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(ends.len(), 2);
        let schema::ExprView::Param(first) = decoder.expression_view(ends[0]).unwrap() else { panic!("range end retains its configured slot"); };
        let mut escaped = program.clone();
        escaped.store.extra[program.store.data[ends[1]].range().start as usize] = first as u32;
        assert!(FullVerifier::verify(&escaped).is_err());
    }

    #[test]
    fn generic_pipeline_shapes_reject_wrong_domains_and_retain_argv_bounds() {
        use crate::sema::check::Checker;
        use crate::syntax::parser::Parser;
        for body in [
            "[value] |> batch(count: \"wrong\")",
            "[value] |> batch(max_argv: 1)",
            "[value] |> zip(\"wrong\")",
            "[value] |> repeat(\"wrong\")",
            "[value] |> range(\"wrong\", 1)",
            "[value] |> shuffle(seed: true)",
        ] {
            let source = format!("pure rejected(value) {{ {body} }}\n");
            let parsed = Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}\n{:?}", checked.diagnostics);
        }
        for (ty, valid) in [("Str", true), ("Int", true), ("UInt", true), ("Bool", true), ("Path", true), ("Duration", true), ("Words", true), ("Bytes", false), ("Any", false), ("Result[Int, Str]", false), ("List[Int]", false), ("FsLock", false), ("BadWords", false)] {
            let source = format!("type Words = Union[Str, Int]\ntype BadWords = Union[Str, Bytes]\npure bounded(value) {{ [value] |> batch(max_bytes: 32) }}\npure observed(value: {ty}) {{ bounded(value) }}\n");
            let parsed = Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            assert_eq!(!checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), valid, "{source}\n{:?}", checked.diagnostics);
        }
    }

    #[test]
    fn generic_structured_pipeline_authenticates_its_item_and_configuration() {
        let program = prepare("pure keep(value) { [value, value] |> drop(1) |> enumerate }\npure closed(value) { let rows = [1, 2] |> enumerate; {value, rows} }\n");
        let owner = program.store.functions.iter().position(|function| program.store.string(function.name).unwrap() == "keep").unwrap();
        let range = program.store.function_instruction_range(owner).unwrap();
        let input = range.clone().find(|instruction| program.store.tags[*instruction] == FullTag::ExprList).unwrap();
        let count = range.clone().find(|instruction| program.store.tags[*instruction] == FullTag::ExprInt).unwrap();
        let fact = |instruction| program.store.scheme_body_facts.iter().position(|fact| fact.instruction as usize == instruction && fact.kind() == FullSchemeBodyFactKind::Expression).unwrap();
        let mut wrong_input = program.clone();
        wrong_input.store.scheme_body_facts[fact(input)].value = program.store.scheme_body_facts[fact(count)].value;
        assert!(FullVerifier::verify(&wrong_input).is_err());
        let mut wrong_count = program.clone();
        wrong_count.store.scheme_body_facts[fact(count)].value = program.store.scheme_body_facts[fact(input)].value;
        assert!(FullVerifier::verify(&wrong_count).is_err());
        let pipeline = range.clone().find(|instruction| program.store.tags[*instruction] == FullTag::ExprPipeline).unwrap();
        let mut wrong_output = program.clone();
        wrong_output.store.scheme_body_facts[fact(pipeline)].value = program.store.scheme_body_facts[fact(count)].value;
        assert!(FullVerifier::verify(&wrong_output).is_err());
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn generic_structured_pipeline_executes_after_disposal_on_both_routes() {
        let source = "var configured_count = 0\nvar cleaned_count = 0\nstream values(value) { defer { cleaned_count += 1 }; yield value; yield value }\nproc consume(value) { values(value) |> take(1) }\nproc next_count() -> Int { configured_count += 1; 1 }\nproc bad_count() -> Result[Int, Str] { Err(\"bad count\") }\npure keep(value) { [value, value] |> drop(1) |> enumerate }\npure first_value(value) { [value] |> first }\npure last_value(value) { [value, value] |> last }\npure collect_values(value) { [value] |> collect }\npure count_values(value) { [value, value] |> count }\nproc attach(value) { let rows = [1, 2, 3] |> drop(1) |> take(1); {value, rows} }\nproc configured(value) { [value, value] |> drop(next_count()) }\nproc failing(value) { [value] |> drop(bad_count()?) }\ntest generic_pipeline { let integer = keep(7); assert integer[0].index == 0; assert integer[0].value == 7; let text = keep(\"kept\"); assert text[0].value == \"kept\"; let row = attach(7)?; assert row.value == 7; assert row.rows == [2]; assert first_value(7)? == 7; assert last_value(\"kept\")? == \"kept\"; assert collect_values(7) == [7]; assert count_values(\"kept\") == 2; assert configured(7)? == [7]; assert configured_count == 1; assert configured(\"kept\")? == [\"kept\"]; assert configured_count == 2; assert consume(7)? == [7]; assert cleaned_count == 1; assert consume(\"kept\")? == [\"kept\"]; assert cleaned_count == 2; match failing(7) { Err(error) => assert error == \"bad count\"; Ok(_) => assert false } }\n";
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only("generic-structured-pipeline.xsh", crate::loader::entry_source_from_text("generic-structured-pipeline.xsh", source.to_owned()), Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = crate::sema::check::Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources).prepare_test_program(Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("generic_pipeline", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Unit))
                || matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }
}
