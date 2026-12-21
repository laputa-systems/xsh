use super::{DeferKind, FullCallableContract, FullDecoder, FullStore, FullTag, IrVerifyError, Type, schema};
use crate::modules::signature::NativeEffectRule;
use crate::sema::types::CallableKind;
use crate::syntax::node::Effect;
use crate::sema::effects::{EffectContract, EffectSet};
use crate::sema::schemes::SchemeEffectParameterId;
use super::verify_schemes::{ScopedEffectProof, VerifiedSchemeScopes};
use std::collections::BTreeMap;

struct OwnerEffects {
    kind: CallableKind,
    function: usize,
}

impl OwnerEffects {
    fn for_function(store: &FullStore, index: usize) -> Result<Self, IrVerifyError> {
        let metadata = store.function_metadata.get(index).ok_or_else(|| IrVerifyError::new("effect callable metadata is out of bounds"))?;
        let kind = metadata.callable_kind;
        if metadata.reserved != [0; 2] || metadata.flags & 1 != u8::from(kind == CallableKind::Proc) {
            return Err(IrVerifyError::new("callable kind disagrees with executable dispatch"));
        }
        if let FullCallableContract::Scheme(id) = store.functions.get(index)
            .ok_or_else(|| IrVerifyError::new("effect callable owner is out of bounds"))?.contract
            && store.scheme(id)?.callable_kind != kind
        { return Err(IrVerifyError::new("callable kind disagrees with its scheme")); }
        Ok(Self { kind, function: index })
    }

    fn require_contract(&self, proof: &ScopedEffectProof<'_>, budget: &mut super::verify_schemes::SchemeInstantiationBudget, instruction: usize, required: &EffectContract<SchemeEffectParameterId>, pure: bool, captured: bool) -> Result<(), IrVerifyError> {
        if self.kind == CallableKind::Pure && !pure {
            return Err(IrVerifyError::new("pure executable body contains an impure operation"));
        }
        proof.require_at(self.function, instruction, required, captured || self.kind == CallableKind::Pure, budget)
    }

    fn require(&self, proof: &ScopedEffectProof<'_>, budget: &mut super::verify_schemes::SchemeInstantiationBudget, instruction: usize, required: Option<&[Effect]>, pure: bool, captured: bool) -> Result<(), IrVerifyError> {
        if self.kind == CallableKind::Pure && !pure {
            return Err(IrVerifyError::new("pure executable body contains an impure operation"));
        }
        let Some(required) = required.or(if pure { Some(&[]) } else { None }) else {
            return self.require_contract(proof, budget, instruction, &EffectContract::Unknown, pure, captured)
                .map_err(|error| IrVerifyError::new(format!("finite executable body contains an unknown effect contract: {}", error.message)));
        };
        for effect in required {
            self.require_contract(proof, budget, instruction, &EffectContract::finite(EffectSet::singleton(effect.clone())), pure, captured)
                .map_err(|error| IrVerifyError::new(format!("executable operation requires effect {} outside its owner contract: {}", effect.as_str(), error.message)))?;
        }
        Ok(())
    }
}

pub(super) fn captures_child_error(decoder: &FullDecoder<'_>, parent: usize, child: usize) -> Result<bool, IrVerifyError> {
    Ok(match decoder.store.tags[parent] {
        FullTag::ExprCapture => true,
        FullTag::ExprRetry => decoder.store.tags[child].kind() != schema::InstructionKind::Expr,
        _ => false,
    })
}

fn captures_error(decoder: &FullDecoder<'_>, instruction: usize, cache: &mut BTreeMap<usize, bool>, parent_of: impl Fn(usize) -> Result<Option<usize>, IrVerifyError>) -> Result<bool, IrVerifyError> {
    if let Some(&captured) = cache.get(&instruction) { return Ok(captured); }
    let mut path = Vec::new();
    let mut child = instruction;
    let captured = loop {
        if let Some(&captured) = cache.get(&child) { break captured; }
        let Some(parent) = parent_of(child)? else { break false };
        path.push(child);
        if captures_child_error(decoder, parent, child)? { break true; }
        child = parent;
    };
    for child in path { cache.insert(child, captured); }
    cache.insert(instruction, captured);
    Ok(captured)
}

pub(super) fn function_effects(store: &FullStore, index: usize) -> Result<Option<Vec<Effect>>, IrVerifyError> {
    let owner = OwnerEffects::for_function(store, index)?;
    let effects = match store.functions[index].contract {
        FullCallableContract::Ground(signature) => store.semantic.signature_effects(signature)?,
        FullCallableContract::Scheme(id) => store.scheme(id)?.effects.concrete(store)?,
    };
    Ok(if owner.kind == CallableKind::Pure { Some(effects.unwrap_or_default()) } else { effects })
}

pub(super) fn require_callable(decoder: &FullDecoder<'_>, scopes: &VerifiedSchemeScopes, budget: &mut super::verify_schemes::SchemeInstantiationBudget, instruction: usize, effects: Option<&[Effect]>, pure: bool, parent_of: impl Fn(usize) -> Result<Option<usize>, IrVerifyError>) -> Result<(), IrVerifyError> {
    let Some(function) = super::IrFunctionId::from_raw(decoder.owner) else { return Ok(()) };
    if super::driver_owner_index(decoder.owner).is_some() { return Ok(()); }
    let owner = OwnerEffects::for_function(decoder.store, function.index())?;
    let captured = owner.kind != CallableKind::Pure && effects.is_some_and(|effects| effects.contains(&Effect::Error))
        && captures_error(decoder, instruction, &mut BTreeMap::new(), parent_of)?;
    owner.require(&ScopedEffectProof::new(decoder.store, scopes), budget, instruction, effects, pure, captured)
}

fn verify_managed_release_scope(decoder: &FullDecoder<'_>, parent: usize) -> Result<(usize, Vec<usize>), IrVerifyError> {
    let invalid = || IrVerifyError::new("managed release has no canonical resource scope");
    let schema::ExprView::ValueBlock { body, .. } = decoder.expression_view(parent)? else { return Err(invalid()) };
    let body = body.map(|row| row.map(|row| row.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
    if body.len() < 4 { return Err(invalid()); }
    let diverges = body.len() % 2 == 0;
    let schema::StmtView::Let { slot: closing_slot, value: open, annotation: None } = decoder.statement_view(body[0])? else { return Err(invalid()) };
    if !matches!(decoder.expression_view(open.raw() as usize)?, schema::ExprView::Bool(false)) { return Err(invalid()); }
    if decoder.is_parameter_or_capture_slot(closing_slot, &mut |_| Ok(()))? { return Err(IrVerifyError::new("managed release closing slot aliases external storage")); }
    if let Some(step) = super::driver_owner_index(decoder.owner) {
        let slots = decoder.store.driver_steps[step].slots.bounds(decoder.store.driver_slots.len()).ok_or_else(invalid)?;
        if decoder.store.driver_slots[slots].iter().any(|slot| slot.slot as usize == closing_slot && slot.binding_identity != super::IR_NONE) { return Err(IrVerifyError::new("managed release closing slot aliases external storage")); }
    }
    let mut locals = std::collections::BTreeSet::from([closing_slot]);
    let resource_count = if diverges { (body.len() - 2) / 2 } else { (body.len() - 3) / 2 };
    let resources_end = if diverges { body.len() - 1 } else { body.len() - 2 };
    let mut releases = Vec::with_capacity(resource_count);
    let release_call = |instruction: usize| -> Result<(_, usize), IrVerifyError> {
        let schema::ExprView::ModuleCall { call_plan: None, op, mut args, .. } = decoder.expression_view(instruction)? else { return Err(invalid()) };
        if !crate::modules::ManagedResource::ALL.into_iter().any(|resource| resource.release_op() == Some(op)) || args.len() != 1 { return Err(invalid()); }
        let argument = args.next().ok_or_else(invalid)??.ok_or_else(invalid)?;
        let schema::ExprView::Param(slot) = decoder.expression_view(argument.raw() as usize)? else { return Err(invalid()) };
        Ok((op, slot))
    };
    for resource in body[1..resources_end].as_chunks::<2>().0 {
        let schema::StmtView::Let { slot, .. } = decoder.statement_view(resource[0])? else { return Err(invalid()) };
        let schema::StmtView::Defer { value, kind: DeferKind::ManagedRelease } = decoder.statement_view(resource[1])? else { return Err(invalid()) };
        let schema::ExprView::IfExpr { mut branches, else_value, .. } = decoder.expression_view(value.raw() as usize)? else { return Err(invalid()) };
        if branches.len() != 1 { return Err(invalid()); }
        let (condition, skip) = branches.next().ok_or_else(invalid)??;
        if !matches!(decoder.expression_view(condition.raw() as usize)?, schema::ExprView::Param(actual) if actual == closing_slot) { return Err(invalid()); }
        let schema::ExprView::Ok(unit) = decoder.expression_view(skip.raw() as usize)? else { return Err(invalid()) };
        if !matches!(decoder.expression_view(unit.raw() as usize)?, schema::ExprView::Unit) { return Err(invalid()); }
        let release = release_call(else_value.raw() as usize)?;
        if release.1 != slot || !locals.insert(slot) { return Err(invalid()); }
        releases.push(release);
    }
    if diverges {
        let schema::StmtView::Expr { value: scope, .. } = decoder.statement_view(body[resources_end])? else { return Err(invalid()) };
        let schema::ExprView::ValueBlock { body: scope, .. } = decoder.expression_view(scope.raw() as usize)? else { return Err(invalid()) };
        if !super::indexed_block_can_return_with_decoder(decoder.store, scope.block_identity(), Some(decoder))? { return Err(invalid()); }
        return Ok((closing_slot, vec![body[0]]));
    }
    let schema::StmtView::Let { slot: finished_slot, value: finished, .. } = decoder.statement_view(body[body.len() - 2])? else { return Err(invalid()) };
    if !locals.insert(finished_slot) || !matches!(decoder.expression_view(finished.raw() as usize)?, schema::ExprView::ValueBlock { .. }) { return Err(invalid()); }
    let schema::StmtView::Value { value: outcome } = decoder.statement_view(body[body.len() - 1])? else { return Err(invalid()) };
    let schema::ExprView::Capture { body: closing, .. } = decoder.expression_view(outcome.raw() as usize)? else { return Err(invalid()) };
    let closing = closing.map(|row| row.map(|row| row.raw() as usize)).collect::<Result<Vec<_>, _>>()?;
    if closing.len() != resource_count + 2 { return Err(invalid()); }
    for (&statement, release) in closing.iter().zip(releases) {
        let schema::StmtView::Defer { value, kind: DeferKind::Always } = decoder.statement_view(statement)? else { return Err(invalid()) };
        if release_call(value.raw() as usize)? != release { return Err(invalid()); }
    }
    let handover = closing[resource_count];
    let schema::StmtView::Assign { slot, op: crate::syntax::node::AssignOp::Set, value, check: None, .. } = decoder.statement_view(handover)? else { return Err(invalid()) };
    if slot != closing_slot || !matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Bool(true)) { return Err(invalid()); }
    let schema::StmtView::Value { value } = decoder.statement_view(closing[resource_count + 1])? else { return Err(invalid()) };
    let schema::ExprView::Try { value, .. } = decoder.expression_view(value.raw() as usize)? else { return Err(invalid()) };
    if !matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Param(slot) if slot == finished_slot) { return Err(invalid()); }
    Ok((closing_slot, vec![body[0], handover]))
}

pub(super) fn verify_defer_purposes(decoder: &FullDecoder<'_>) -> Result<(), IrVerifyError> {
    let mut managed_scopes = std::collections::BTreeSet::new();
    let mut closing_writers = BTreeMap::<usize, Vec<usize>>::new();
    for instruction in decoder.instruction_range.clone() {
        if decoder.store.tags[instruction] != FullTag::StmtDefer { continue; }
        let schema::StmtView::Defer { value, kind } = decoder.statement_view(instruction)? else { unreachable!() };
        if value.raw() >= DeferKind::INDEX_LIMIT { return Err(IrVerifyError::new("deferred expression index overflows its word")); }
        if kind == DeferKind::ManagedRelease {
            let parent = decoder.instruction_parent_of(instruction)?.ok_or_else(|| IrVerifyError::new("managed release has no resource scope owner"))?;
            if managed_scopes.insert(parent) {
                let (slot, allowed) = verify_managed_release_scope(decoder, parent)?;
                if closing_writers.insert(slot, allowed).is_some() { return Err(IrVerifyError::new("managed release closing slot has competing scopes")); }
            }
        }
    }
    if !closing_writers.is_empty() {
        let slots = closing_writers.keys().copied().collect();
        let excluded = closing_writers.values().flatten().copied().collect();
        let writers = decoder.temporary_slot_writers_except(&slots, &excluded, &mut |_| Ok(()))?;
        if !writers.is_empty() { return Err(IrVerifyError::new("managed release closing slot has unrelated writers")); }
    }
    Ok(())
}

pub(super) fn verify_owner(decoder: &FullDecoder<'_>, index: usize, scopes: &VerifiedSchemeScopes) -> Result<(), IrVerifyError> {
    let owner = OwnerEffects::for_function(decoder.store, index)?;
    verify_script_implementation(decoder.store, index, &owner)?;
    verify_uint_index_return_contract(decoder, index)?;
    let mutable_captures = if owner.kind == CallableKind::Pure {
        let captures = decoder.store.functions[index].captures.bounds(decoder.store.captures.len())
            .ok_or_else(|| IrVerifyError::new("pure callable capture range is invalid"))?;
        decoder.store.captures[captures].iter().filter_map(|capture|
            (capture.slot_and_flags & (1 << 31) != 0).then_some((capture.slot_and_flags & !(1 << 31)) as usize))
            .collect::<std::collections::BTreeSet<_>>()
    } else { std::collections::BTreeSet::new() };
    let mut captured = BTreeMap::new();
    let proof = ScopedEffectProof::new(decoder.store, scopes);
    let budget = std::cell::RefCell::new(super::verify_schemes::SchemeInstantiationBudget::new(decoder.store));
    let require = |instruction, effects: Option<&[Effect]>, pure, captured: &mut BTreeMap<usize, bool>| {
        let captures = owner.kind != CallableKind::Pure && effects.is_some_and(|effects| effects.contains(&Effect::Error))
            && captures_error(decoder, instruction, captured, |at| decoder.instruction_parent_of(at))?;
        owner.require(&proof, &mut budget.borrow_mut(), instruction, effects, pure, captures).map_err(|error| IrVerifyError::new(format!("{} at callable {index}, instruction {instruction} {:?}", error.message, decoder.store.tags[instruction])))
    };
    for instruction in decoder.instruction_range.clone() {
        let tag = decoder.store.tags[instruction];
        if !mutable_captures.is_empty() && matches!(tag,
            FullTag::StmtAssign | FullTag::StmtAssignInt | FullTag::StmtAssignBool
            | FullTag::StmtAssignField | FullTag::StmtAssignFieldInt | FullTag::StmtAssignPath)
        {
            let (writes, _, _) = decoder.statement_written_slots(instruction)?;
            if writes.iter().any(|slot| mutable_captures.contains(slot)) {
                return Err(IrVerifyError::new("pure executable body writes shared mutable state"));
            }
        }
        match tag {
            FullTag::ExprCodecSchema => {
                let schema::ExprView::CodecSchema { op, .. } = *decoder.expression_view_ref(instruction)? else { unreachable!() };
                let signature = FullDecoder::codec_schema_signature(op)?;
                require(instruction, Some(signature.effects), signature.pure, &mut captured)?;
            }
            FullTag::ExprModuleCall => {
                let schema::ExprView::ModuleCall { op, .. } = *decoder.expression_view_ref(instruction)? else { unreachable!() };
                if let Some(bridge) = crate::stdlib::bridge_contract(op) {
                    let effects = bridge.sig.effects.concrete()
                        .map_err(|_| IrVerifyError::new("bridge effect contract is unresolved"))?;
                    require(instruction, effects.as_deref(), bridge.kind == crate::sema::types::CallableKind::Pure, &mut captured)?;
                } else { match crate::modules::signature::native_static_operation_effect_rule(op) {
                    Some(NativeEffectRule::Uniform { effects, pure }) => require(instruction, Some(effects), pure, &mut captured)?,
                    Some(NativeEffectRule::OperandDependent) => {}
                    None => require(instruction, None, false, &mut captured)?,
                } }
            }
            FullTag::ExprMethod => {
                let schema::ExprView::Method { name, .. } = *decoder.expression_view_ref(instruction)? else { unreachable!() };
                match crate::modules::signature::native_method_effect_rule(name) {
                    Some(NativeEffectRule::Uniform { effects, pure }) => require(instruction, Some(effects), pure, &mut captured)?,
                    Some(NativeEffectRule::OperandDependent) => {}
                    None => require(instruction, None, false, &mut captured)?,
                }
            }
            FullTag::ExprCall | FullTag::ExprDirectPureCall | FullTag::ExprSelfCall | FullTag::ExprDynamicCall
                if tag != FullTag::ExprDynamicCall || decoder.store.scheme_callable_calls.binary_search_by_key(&(instruction as u32), |call| call.instruction).is_ok() => {
                let target = match &*decoder.expression_view_ref(instruction)? {
                    schema::ExprView::Call { function, .. } | schema::ExprView::DirectPureCall { function, .. } => function.id.index(),
                    schema::ExprView::SelfCall { .. } => index,
                    schema::ExprView::DynamicCall { .. } => {
                        let call = decoder.store.scheme_callable_calls.binary_search_by_key(&(instruction as u32), |call| call.instruction).map_err(|_| IrVerifyError::new("scheme callable effect proof has no value-call authority"))?;
                        decoder.store.scheme_callable_values.get(decoder.store.scheme_callable_calls[call].relationship as usize).ok_or_else(|| IrVerifyError::new("scheme callable effect relationship is out of bounds"))?.canonical.index()
                    }
                    _ => unreachable!(),
                };
                match decoder_script_implementation_rule(decoder, target)? {
                    Some(NativeEffectRule::Uniform { effects, pure }) => require(instruction, Some(effects), pure, &mut captured)?,
                    Some(NativeEffectRule::OperandDependent) => require(instruction, None, false, &mut captured)?,
                    None => {
                        let effects = if tag == FullTag::ExprDynamicCall {
                            proof.value_call_contract(decoder, instruction, target, &mut budget.borrow_mut())?
                        } else { proof.call_contract(decoder, instruction, target, &mut budget.borrow_mut())? };
                        let target = OwnerEffects::for_function(decoder.store, target)?;
                        match effects.concrete() {
                            Ok(effects) => require(instruction, effects.as_deref(), target.kind == CallableKind::Pure, &mut captured)?,
                            Err(_) => {
                                let captures = owner.kind != CallableKind::Pure
                                    && captures_error(decoder, instruction, &mut captured, |at| decoder.instruction_parent_of(at))?;
                                owner.require_contract(&proof, &mut budget.borrow_mut(), instruction, &effects, target.kind == CallableKind::Pure, captures)?;
                            }
                        }
                    }
                }
            }
            FullTag::ExprTypedCall => {
                let schema::ExprView::TypedCall { signature, kind, .. } = *decoder.expression_view_ref(instruction)? else { unreachable!() };
                let signature = decoder.store.semantic.typed_callable_signature(signature.id)?;
                let effects = decoder.store.semantic.signature_effects(signature)?;
                let pure = kind == CallableKind::Pure;
                require(instruction, effects.as_deref().or(if pure { Some(&[]) } else { None }), pure, &mut captured)?;
            }
            FullTag::ExprDynamicCall => {}
            FullTag::ExprExternalCall => {
                let schema::ExprView::ExternalCall { function, .. } = decoder.expression_view(instruction)? else { unreachable!() };
                if let Some((kind, sig)) = decoder.store.link_contract(function)? {
                    let effects = sig.effects.concrete().map_err(|_| IrVerifyError::new("link effect contract is unresolved"))?;
                    require(instruction, effects.as_deref(), kind == CallableKind::Pure, &mut captured)?;
                    continue;
                }
                let rule = crate::stdlib::find_by_namespace(&function.namespace.as_str())
                    .and_then(|module| crate::modules::signature::script_implementation_effect_rule(module.identity, &function.member.as_str()));
                match rule {
                    Some(NativeEffectRule::Uniform { effects, pure }) => require(instruction, Some(effects), pure, &mut captured)?,
                    Some(NativeEffectRule::OperandDependent) | None => require(instruction, None, false, &mut captured)?,
                }
            }
            FullTag::ExprFsFiles | FullTag::ExprFsWalk => {
                require(instruction, Some(&[Effect::Fs]), false, &mut captured)?;
                let (schema::ExprView::FsFiles { result_wrapped, .. } | schema::ExprView::FsWalk { result_wrapped, .. }) = decoder.expression_view(instruction)? else { unreachable!() };
                if !result_wrapped { require(instruction, Some(&[Effect::Error]), false, &mut captured)?; }
            }
            FullTag::ExprGlob | FullTag::ExprFsList | FullTag::ExprFsTempDir
            | FullTag::ExprFsMkdir | FullTag::ExprFsRemove | FullTag::ExprPathReadText | FullTag::ExprPathReadBytes
            | FullTag::ExprPathExists | FullTag::ExprPathExecutable | FullTag::ExprPathDu | FullTag::ExprPathMetadata
            | FullTag::ExprPathReadlink | FullTag::ExprPathResolve | FullTag::ExprPathWrite | FullTag::ExprPathMkdir
            | FullTag::ExprPathRemove => require(instruction, Some(&[Effect::Fs]), false, &mut captured)?,
            FullTag::ExprRunCapture => {
                require(instruction, Some(&[Effect::Process]), false, &mut captured)?;
                let schema::ExprView::RunCapture(run) = decoder.expression_view(instruction)? else { unreachable!() };
                if run.propagate || (matches!(run.kind, crate::syntax::node::RunKind::Plain | crate::syntax::node::RunKind::Status)
                    && completion_policy(run.operands).map(|(accept, fallible)| accept || fallible)?) {
                    require(instruction, Some(&[Effect::Error]), false, &mut captured)?;
                }
            }
            FullTag::ExprRunPipeline => {
                require(instruction, Some(&[Effect::Process]), false, &mut captured)?;
                let schema::ExprView::RunPipeline { segments, propagate, .. } = decoder.expression_view(instruction)? else { unreachable!() };
                let mut accepts = false;
                let mut fallible = false;
                let mut head = None;
                for segment in segments {
                    let segment = segment?;
                    head.get_or_insert(segment.kind);
                    let (accept, status_fallible) = completion_policy(segment.operands)?;
                    accepts |= accept;
                    fallible |= status_fallible;
                }
                if propagate || accepts || head.is_some_and(|head| (crate::runtime::run::RunErrorBoundary::Pipeline { head }).propagates(fallible)) {
                    require(instruction, Some(&[Effect::Error]), false, &mut captured)?;
                }
            }
            FullTag::StmtRun => {
                require(instruction, Some(&[Effect::Process]), false, &mut captured)?;
                let schema::StmtView::Run { propagate_result, .. } = decoder.statement_view(instruction)? else { unreachable!() };
                if propagate_result { require(instruction, Some(&[Effect::Error]), false, &mut captured)?; }
            }
            FullTag::ExprSpawnRun | FullTag::ExprSpawnCommand | FullTag::ExprWait => require(instruction, Some(&[Effect::Process]), false, &mut captured)?,
            FullTag::ExprContextScope => {
                let schema::ExprView::ContextScope { kind, .. } = decoder.expression_view(instruction)? else { unreachable!() };
                let effect = match kind {
                    crate::syntax::arena::ContextScopeKind::Cwd | crate::syntax::arena::ContextScopeKind::Env => Effect::Env,
                    crate::syntax::arena::ContextScopeKind::Within => Effect::Time,
                };
                require(instruction, Some(&[effect]), false, &mut captured)?;
            }
            FullTag::ExprRetry => {
                let schema::ExprView::Retry { delays, .. } = decoder.expression_view(instruction)? else { unreachable!() };
                if delays.len() != 0 { require(instruction, Some(&[Effect::Time]), false, &mut captured)?; }
            }
            FullTag::ExprAbort => require(instruction, Some(&[Effect::Process]), false, &mut captured)?,
            FullTag::ExprTry | FullTag::StmtAssert => require(instruction, Some(&[Effect::Error]), true, &mut captured)?,
            FullTag::StmtExpr => {
                let schema::StmtView::Expr { value, .. } = decoder.statement_view(instruction)? else { unreachable!() };
                if owner.kind != CallableKind::Pure
                    && !proof.permits_at(index, instruction, &Effect::Error, &mut budget.borrow_mut())?
                    && !matches!(decoder.expression_view(value.raw() as usize)?, schema::ExprView::Abort { .. })
                    && !super::verify_schemes::scoped_no_completion_fact(decoder.store, decoder, value.raw() as usize)?
                {
                    let value = value.raw() as usize;
                    let result = if let Some(ty) = decoder.expression_checked_type_id(value)? {
                        matches!(decoder.store.semantic.type_tag(ty)?, super::super::semantic::TypeTag::Result | super::super::semantic::TypeTag::Any)
                    } else {
                        match decoder.derive_checked_expression_type(value)? {
                            Some(ty) => ty.is_result() || ty == Type::Any,
                            None if decoder.is_empty_map_module_call(value)? => false,
                            None if !super::indexed_expr_can_complete(decoder, value, 0)? => false,
                            None => super::verify_schemes::scoped_discard_is_result(decoder.store, decoder, value)?
                                .ok_or_else(|| IrVerifyError::new("implicit discard has no executable value contract"))?,
                        }
                    };
                    if result { require(instruction, Some(&[Effect::Error]), true, &mut captured)?; }
                }
            }
            FullTag::StmtPrint => {
                require(instruction, Some(&[]), false, &mut captured)?;
                let schema::StmtView::Print { propagate_result, .. } = decoder.statement_view(instruction)? else { unreachable!() };
                if propagate_result { require(instruction, Some(&[Effect::Error]), false, &mut captured)?; }
            }
            FullTag::StmtDefer => {
                require(instruction, Some(&[]), false, &mut captured)?;

            }
            FullTag::StmtYield | FullTag::StmtYieldDelegate if owner.kind != CallableKind::Stream => {
                return Err(IrVerifyError::new("yield instruction requires a stream callable entry"));
            }
            FullTag::StmtReturn if owner.kind == CallableKind::Stream => {
                let schema::StmtView::Return { value } = decoder.statement_view(instruction)? else { unreachable!() };
                if decoder.derive_checked_expression_type(value.raw() as usize)? != Some(Type::Unit) {
                    return Err(IrVerifyError::new("stream callable entry returns an eager value"));
                }
            }
            _ => {}
        }
    }
    if owner.kind == CallableKind::Stream {
        let result = match decoder.store.functions[index].contract {
            FullCallableContract::Ground(signature) => super::lowered_return_kind(decoder.store.semantic.to_type(decoder.store.semantic.signature_return_type(signature)?)?)?,
            FullCallableContract::Scheme(id) => super::scheme_return_kind(decoder.store, decoder.store.scheme(id)?.return_type)?,
        };
        if result != super::LoweredReturnKind::Plain(super::LoweredType::Stream) {
            return Err(IrVerifyError::new("stream callable kind requires a lazy stream return boundary"));
        }
    }
    Ok(())
}

fn verify_uint_index_return_contract(decoder: &FullDecoder<'_>, index: usize) -> Result<(), IrVerifyError> {
    if matches!(decoder.store.functions.get(index).ok_or_else(|| IrVerifyError::new("UInt index return owner is out of bounds"))?.contract, FullCallableContract::Scheme(_)) {
        return Ok(());
    }
    let returned = decoder.semantic_type(decoder.function_return_type(index)?)?;
    let Some(error) = crate::sema::sealed_operation::result_error_contract(&returned) else { return Ok(()); };
    if Type::Error.matches_expected(error) { return Ok(()); }
    let mut captures = BTreeMap::new();
    let mut pending = BTreeMap::new();
    for instruction in decoder.instruction_range.clone() {
        if decoder.store.tags[instruction] != FullTag::ExprIndex || captures_error(decoder, instruction, &mut captures, |at| decoder.instruction_parent_of(at))? { continue; }
        let schema::ExprView::Index { base, .. } = decoder.expression_view(instruction)? else { unreachable!() };
        let base = base.raw() as usize;
        if let Some(receiver) = decoder.derive_checked_expression_type(base)? {
            verify_uint_index_key(decoder, instruction, &receiver)?;
        } else if let schema::ExprView::Param(slot) = decoder.expression_view(base)? {
            pending.entry(slot).or_insert_with(Vec::new).push(instruction);
        } else {
            return Err(IrVerifyError::new("ground UInt index receiver has no checked type"));
        }
    }
    if pending.is_empty() { return Ok(()); }
    let writers = decoder.temporary_slot_writers(&pending.keys().copied().collect())?;
    for (slot, uses) in pending {
        let Some(writes) = writers.get(&slot) else {
            return Err(IrVerifyError::new("ground UInt index receiver has no checked type"));
        };
        if decoder.is_parameter_or_capture_slot(slot, &mut |_| Ok(()))?
            || !writes.initializers.is_empty()
            || writes.pattern_matches.is_empty()
            || writes.other != writes.pattern_matches.len() + writes.condition_declarations
            || writes.declaring_conditions.iter().any(|condition| !writes.pattern_matches.contains(condition))
        {
            return Err(IrVerifyError::new("ground UInt index receiver has no checked type"));
        }
        let mut receiver = None;
        for &writer in &writes.pattern_matches {
            let ty = decoder.checked_match_capture_type(writer, slot, &BTreeMap::new())?;
            if receiver.as_ref().is_some_and(|prior| prior != &ty) {
                return Err(IrVerifyError::new("ground UInt index receiver has conflicting pattern writers"));
            }
            receiver = Some(ty);
        }
        let receiver = receiver.expect("pattern matches are nonempty");
        for instruction in uses {
            verify_uint_index_key(decoder, instruction, &receiver)?;
        }
    }
    Ok(())
}

fn verify_uint_index_key(decoder: &FullDecoder<'_>, instruction: usize, receiver: &Type) -> Result<(), IrVerifyError> {
    if !crate::sema::sealed_operation::is_uint_keyed_map(receiver) { return Ok(()); }
    let schema::ExprView::Index { index, .. } = decoder.expression_view(instruction)? else { unreachable!() };
    let key = match index {
        crate::runtime::eval::IndexOperand::Ordinary(index) => {
            decoder.derive_checked_expression_type(index.raw() as usize)?
                .ok_or_else(|| IrVerifyError::new("ground UInt index key has no checked type"))?
        }
        crate::runtime::eval::IndexOperand::NegativeLiteral(_) => Type::Int,
    };
    if crate::sema::sealed_operation::requires_uint_key_validation(receiver, &key) {
        return Err(IrVerifyError::new("ground UInt map index can produce Error outside its Result return contract"));
    }
    Ok(())
}

fn verify_script_implementation(store: &FullStore, index: usize, owner: &OwnerEffects) -> Result<(), IrVerifyError> {
    let Some(rule) = script_implementation_rule(store, index)? else { return Ok(()); };
    let NativeEffectRule::Uniform { effects, pure } = rule else {
        return Err(IrVerifyError::new("script implementation has ambiguous public effects"));
    };
    if (owner.kind == CallableKind::Pure) != pure || owner.kind == CallableKind::Stream {
        return Err(IrVerifyError::new("script implementation kind differs from its registry contract"));
    }
    let actual_effects = function_effects(store, index)?;
    let actual = actual_effects.as_deref().ok_or_else(|| IrVerifyError::new("script implementation has unknown effects"))?;
    let return_kind = match store.functions[index].contract {
        FullCallableContract::Ground(signature) => super::lowered_return_kind(store.semantic.to_type(store.semantic.signature_return_type(signature)?)?)?,
        FullCallableContract::Scheme(id) => super::scheme_return_kind(store, store.scheme(id)?.return_type)?,
    };
    let captures_error = owner.kind == CallableKind::Proc && matches!(return_kind, super::LoweredReturnKind::Result(_));
    if actual.iter().any(|effect| !(*effect == Effect::Error && captures_error)
        && !crate::sema::check::Checker::effects_covers(effects, effect)) {
        return Err(IrVerifyError::new("script implementation effects exceed its registry contract"));
    }
    Ok(())
}

fn decoder_script_implementation_rule(decoder: &FullDecoder<'_>, index: usize) -> Result<Option<NativeEffectRule>, IrVerifyError> {
    let Some(cell) = decoder.decoded_views.tables.and_then(|tables| tables.script_effect_rules.get(index)) else {
        return script_implementation_rule(decoder.store, index);
    };
    if let Some(rule) = cell.get() { return Ok(*rule); }
    let rule = script_implementation_rule(decoder.store, index)?;
    Ok(*cell.get_or_init(|| rule))
}

fn script_implementation_rule(store: &FullStore, index: usize) -> Result<Option<NativeEffectRule>, IrVerifyError> {
    let metadata = store.function_metadata[index];
    if metadata.owner == super::IR_NONE { return Ok(None); }
    let Some(module) = crate::stdlib::find_by_namespace(store.string(metadata.owner)?) else { return Ok(None); };
    Ok(crate::modules::signature::script_implementation_effect_rule(module.identity, store.string(store.functions[index].name)?))
}

pub(super) fn needs_operand_proof(store: &FullStore, instruction: usize) -> Result<bool, IrVerifyError> {
    let tag = store.tags[instruction];
    if tag == FullTag::ExprTry {
        return store.try_operand(instruction).map(|operand| operand.is_some_and(|value| matches!(store.tags[value], FullTag::ExprErr | FullTag::ExprMatch)));
    }
    if matches!(tag, FullTag::ExprAbort | FullTag::ExprDynamicCall | FullTag::ExprTypedCall | FullTag::ExprProcessCommandArgv
        | FullTag::ExprSpawnRun | FullTag::ExprSpawnCommand | FullTag::ExprWait | FullTag::ExprCapture) { return Ok(true); }
    if !matches!(tag, FullTag::ExprModuleCall | FullTag::ExprMethod) { return Ok(false); }
    let data = store.data.get(instruction).ok_or_else(|| IrVerifyError::new("native operation has no instruction payload"))?;
    let payload = store.payload(data.range())?;
    let rule = match tag {
        FullTag::ExprModuleCall => {
            let raw = *payload.first().ok_or_else(|| IrVerifyError::new("native operation selector is absent"))?;
            let op = *store.runtime_ops.get(raw as usize).ok_or_else(|| IrVerifyError::new("native operation selector is invalid"))?;
            if crate::modules::signature::native_static_operation_requires_producer_proof(op) { return Ok(true); }
            crate::modules::signature::native_static_operation_effect_rule(op)
        }
        FullTag::ExprMethod => {
            let raw = *payload.get(1).ok_or_else(|| IrVerifyError::new("method operation selector is absent"))?;
            let name = store.string(raw)?;
            if crate::modules::signature::native_method_requires_receiver_proof(name) { return Ok(true); }
            crate::modules::signature::native_method_effect_rule(name)
        }
        _ => unreachable!(),
    };
    Ok(rule == Some(NativeEffectRule::OperandDependent))
}

/// Whether the segment has `--accept`, and whether it has `--timeout` or a
/// redirection, which make a status form fail instead of yielding its
/// `RunError`.
fn completion_policy(operands: super::decode::RunOperandsView<'_>) -> Result<(bool, bool), IrVerifyError> {
    let (mut accepts, mut fallible) = (false, false);
    for option in operands.options {
        match option? {
            super::decode::RunOptionView::Accept(_) => accepts = true,
            super::decode::RunOptionView::Timeout(_) => fallible = true,
            super::decode::RunOptionView::CpuMax(_) => {}
        }
    }
    for operand in operands.tail {
        fallible |= matches!(operand?, super::decode::RunTailOperandView::Redirection(_));
    }
    Ok((accepts, fallible))
}

#[cfg(test)]
mod tests;
