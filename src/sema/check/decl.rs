use crate::sema::types::Composite;
use super::{
    BTreeMap, CheckBundleView, Checker, CheckedFunctionKind, CoreCommand, ErrorFamilyInfo,
    ErrorVariantInfo, FxHashMap, FxHashSet, Name, QualifiedName, RecordConstructors, Span,
    TagVariantInfo, Type, TypeAnnRef, TypeDefBody, UserModuleSig, api_spec,
};
use crate::diagnostic::{Diagnostic, DiagnosticCode, Label};
use crate::sema::types::CallableKind;
use crate::sema::check::{
    Binding, ContractParam, FunctionDeclarationId, FunctionParamSig, ModuleContractEntry,
    ModuleContractEntryKind, PendingCallable, PendingCallableShape, PendingFunctionParamSig,
    PendingFunctionSig, SchemaField, TagVariant, TypeAuthority, FunctionSig,
    standard_record_type,
};
use crate::sema::schemes::{
    CallableScheme, SchemeParameter, TypeScheme,
};
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaChild, ArenaExprKind, ArenaExprOrRun, ArenaExprTag, ArenaModuleContractEntryKind,
    ArenaProgram, ArenaRange, ArenaStmtKind, ArenaTypeDef, ArenaTypeDefBody, ArenaUserModule,
    BlockId, ErrorDefId, ExprId, FunctionDefId, StmtId, SugarView, TypeDefId, TypeExprId,
};
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    pub(super) static USER_MODULE_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

trait BodyTypes {
    fn by_span(&self, span: &Span) -> Option<&Type>;
    fn by_expression(&self, program: &ArenaProgram, id: ExprId) -> Option<&Type>;
}

impl BodyTypes for BTreeMap<Span, Type> {
    fn by_span(&self, span: &Span) -> Option<&Type> { self.get(span) }
    fn by_expression(&self, program: &ArenaProgram, id: ExprId) -> Option<&Type> { self.get(&program.arena.expr_span(id)) }
}

impl BodyTypes for super::fact_slots::ExpressionTypes {
    fn by_span(&self, span: &Span) -> Option<&Type> { self.get(span) }
    fn by_expression(&self, program: &ArenaProgram, id: ExprId) -> Option<&Type> { self.get_expr(program, id) }
}

fn collect_body_type_facts(
    program: &ArenaProgram,
    body: BlockId,
    checked: &impl BodyTypes,
    prepared: &crate::sema::constants::PreparedConstants,
    bindings: &super::ResolvedBindings,
    selected_callee: impl Fn(ExprId) -> bool,
    selected_nullary: impl Fn(ExprId) -> bool,
    command_sites: &BTreeMap<(Span, Name), super::BindingId>,
    defaults: &[ExprId],
) -> (
    BTreeMap<ExprId, Type>,
    BTreeMap<StmtId, Type>,
    FxHashSet<Span>,
    std::collections::BTreeSet<super::BindingId>,
    std::collections::BTreeSet<StmtId>,
    FxHashSet<ExprId>,
) {
    #[derive(Clone, Copy, Eq, Hash, PartialEq)]
    enum BodyFactUse { Executable, SelectedCallee }

    let arena = &program.arena;
    let mut pending = vec![(ArenaChild::Block(body), BodyFactUse::Executable)];
    pending.extend(defaults.iter().map(|&value| (ArenaChild::Expr(value), BodyFactUse::Executable)));
    let mut expressions = FxHashSet::default();
    let mut statements = FxHashSet::default();
    let mut blocks = FxHashSet::default();
    let mut patterns = FxHashSet::default();
    let mut binding_targets = FxHashSet::default();
    let mut assign_targets = FxHashSet::default();
    let mut expression_spans = Vec::new();
    let mut failure_only_completion_expressions = FxHashSet::default();
    let mut tails = vec![body];
    while let Some(block) = tails.pop() {
        let Some(tail) = arena.stmt_ids(arena.block(block).statements).last() else { continue };
        match arena.stmt_kind(arena.core_stmt_id(tail)) {
            ArenaStmtKind::Expr(expression) if is_direct_err_constructor(arena, expression) => {
                failure_only_completion_expressions.insert(expression);
            }
            ArenaStmtKind::Match { arms, .. } => {
                tails.extend(arena.match_arms(arms).iter().map(|arm| arm.block));
            }
            ArenaStmtKind::If { branches, else_block } => {
                tails.extend(arena.if_branches(branches).iter().map(|branch| branch.block));
                tails.extend(else_block);
            }
            _ => {}
        }
    }
    let mut types = Vec::new();
    let mut tail_types = BTreeMap::new();
    while let Some((child, usage)) = pending.pop() {
        crate::runtime::process::preparation_checkpoint();
        match child {
            ArenaChild::Expr(id) if expressions.insert((id, usage)) => {
                let expression = arena.expr(id);
                expression_spans.push(expression.span);
                if let Some(ty) = checked.by_expression(program, id) {
                    types.push((id, ty.clone()));
                }
                if prepared.values.contains_key(&id) || selected_nullary(id) { continue; }
                if let crate::syntax::arena::ArenaExprKind::Call { callee, args } = expression.kind
                    && selected_callee(id)
                {
                    pending.push((ArenaChild::Expr(callee), BodyFactUse::SelectedCallee));
                    for argument in arena.call_args(args) {
                        pending.push((ArenaChild::Expr(super::call_arg_expr_id_arena(&argument.kind)), usage));
                    }
                } else {
                    arena.for_each_expr_child(id, |child| pending.push((child, usage)));
                }
            }
            ArenaChild::Stmt(id) if statements.insert((id, usage)) => {
                let statement = arena.stmt(id);
                if let ArenaStmtKind::Return(Some(ArenaExprOrRun::Expr(expression))) = statement.kind
                    && is_direct_err_constructor(arena, expression)
                {
                    failure_only_completion_expressions.insert(expression);
                }
                if matches!(statement.kind, ArenaStmtKind::TailBareIdent(_) | ArenaStmtKind::If { .. } | ArenaStmtKind::Match { .. })
                    && let Some(ty) = checked.by_span(&statement.span)
                {
                    tail_types.insert(id, ty.clone());
                }
                if !matches!(
                    statement.kind,
                    ArenaStmtKind::ProcDef(_)
                        | ArenaStmtKind::PureDef(_)
                        | ArenaStmtKind::StreamDef(_)
                        | ArenaStmtKind::CliMain(_)
                        | ArenaStmtKind::SignalHook(_)
                ) {
                    arena.for_each_stmt_child(id, SugarView::Core, |child| pending.push((child, usage)));
                }
            }
            ArenaChild::Block(id) if blocks.insert((id, usage)) => {
                arena.for_each_block_child(id, |child| pending.push((child, usage)));
            }
            ArenaChild::Pattern(id) if patterns.insert((id, usage)) => {
                arena.for_each_pattern_child(id, |child| pending.push((child, usage)));
            }
            ArenaChild::BindingTarget(id) if binding_targets.insert((id, usage)) => {
                arena.for_each_binding_target_child(id, |child| pending.push((child, usage)));
            }
            ArenaChild::AssignTarget(id) if assign_targets.insert((id, usage)) => {
                arena.for_each_assign_target_child(id, |child| pending.push((child, usage)));
            }
            ArenaChild::Expr(_)
            | ArenaChild::Stmt(_)
            | ArenaChild::Block(_)
            | ArenaChild::Pattern(_)
            | ArenaChild::BindingTarget(_)
            | ArenaChild::AssignTarget(_)
            | ArenaChild::TypeExpr(_) => {}
        }
    }
    let mut reads = expressions.iter().filter(|(_, usage)| *usage == BodyFactUse::Executable).filter_map(|(expression, _)| bindings.expressions.get(expression)).chain(statements.iter().filter(|(_, usage)| *usage == BodyFactUse::Executable).filter_map(|(statement, _)| bindings.tails.get(statement))).copied().collect::<std::collections::BTreeSet<_>>();
    for &(expression, usage) in &expressions {
        if usage == BodyFactUse::Executable && let crate::syntax::arena::ArenaExprKind::Record(fields) = arena.expr_kind(expression) {
            for field in arena.record_fields(fields) {
                if let crate::syntax::arena::ArenaRecordFieldKind::Shorthand { name, span } = field.kind
                    && let Some(binding) = bindings.value_sites.get(&(arena.span(span), name))
                { reads.insert(*binding); }
            }
        }
    }
    for &(statement, usage) in &statements {
        if usage != BodyFactUse::Executable { continue; }
        let statement = arena.stmt(arena.core_stmt_id(statement));
        if let ArenaStmtKind::Assign { target, .. } = statement.kind
            && let Some(name) = super::assignment_target_root_name(program, target)
            && let Some(binding) = bindings.value_sites.get(&(statement.span, name))
        { reads.insert(*binding); }
    }
    for &(statement, usage) in &statements {
        if usage != BodyFactUse::Executable || !matches!(arena.stmt_kind(statement), ArenaStmtKind::Command(_)) { continue; }
        let span = arena.stmt_span(statement);
        let start = (Span::at(span.source_id, span.start()), Name::UNKNOWN);
        let end = (Span::at(span.source_id, span.end()), Name::UNKNOWN);
        reads.extend(command_sites.range(start..end).filter_map(|(&(site, _), &binding)| (site.end() <= span.end()).then_some(binding)));
        expression_spans.push(span);
    }
    let local_statements = statements.into_iter().filter_map(|(statement, usage)| (usage == BodyFactUse::Executable).then_some(statement)).collect();
    (types.into_iter().collect(), tail_types, expression_spans.into_iter().collect(), reads, local_statements, failure_only_completion_expressions)
}

fn is_direct_err_constructor(arena: &crate::syntax::arena::AstArena, expression: ExprId) -> bool {
    matches!(arena.expr_kind(expression),
        ArenaExprKind::Call { callee, .. }
            if matches!(arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == "Err"))
}

pub(super) struct PreparedFunctionGeneralization {
    pub(super) definition: FunctionDefId,
    pub(super) callable: Arc<CallableScheme>,
    pub(super) scope: crate::sema::constraints::CallableGeneralizationScope,
    pub(super) body_types: BTreeMap<ExprId, crate::sema::schemes::SchemeType>,
    noncompleting_expressions: std::collections::BTreeSet<ExprId>,
    guard_scopes: crate::sema::guarded_requirements::GuardBodyScopes,
    constructor_producers: BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor>,
    constructor_instances: BTreeMap<ExprId, crate::sema::constants::CheckedRecordConstructor<crate::sema::schemes::SchemeType>>,
    pub(super) tail_types: BTreeMap<StmtId, crate::sema::schemes::SchemeType>,
    pub(super) calls: BTreeMap<crate::sema::schemes::InstantiationSite<Span>, crate::sema::value_materialization::CheckedInstantiation>,
    registered_calls: BTreeMap<ExprId, Arc<crate::sema::schemes::RegisteredCallPlan>>,
    read_bindings: std::collections::BTreeSet<super::BindingId>,
    local_statements: std::collections::BTreeSet<StmtId>,
    pub(super) expression_spans: FxHashSet<Span>,
}

struct PreparedCheckedFunction {
    definition: FunctionDefId,
    declaration: FunctionDeclarationId,
    kind: crate::sema::types::CallableKind,
    exported: bool,
    signature: FunctionSig,
    body_facts: Option<crate::sema::schemes::SchemeBodyFacts>,
}

impl Checker {
    fn checked_nullary_tag_producer_span(&self, program: &ArenaProgram, expression: ExprId, ty: &Type) -> Option<Span> {
        let Type::Tag(produced) = ty else { return None };
        let node = program.arena.expr(expression);
        let family = match node.kind {
            ArenaExprKind::Ident(name) if matches!(self.lookup_value_binding_for_expr(program, expression), super::ValueBindingLookup::NoSite) => {
                let variant = self.tag_variants.get(&name)?;
                (variant.field_count == 0 && variant.field_types.is_empty()).then_some(variant.type_name)?
            }
            ArenaExprKind::Field { base, name } => match program.arena.expr_kind(base) {
                ArenaExprKind::Item => {
                    let super::InferredVariant::Tag { type_name, variant, field_types } = self.inferred_variants.get(&node.span)? else { return None; };
                    (name == *variant && field_types.is_empty()).then_some(*type_name)?
                }
                ArenaExprKind::Ident(_) => {
                    let super::ValueBindingLookup::Found(binding) = self.lookup_value_binding_for_expr(program, base) else { return None; };
                    if !binding.static_namespace { return None; }
                    let id = self.resolved_bindings.expressions.get(&base)?;
                    let super::BindingKind::Module(owner) = self.resolved_bindings.declarations.get(id)?.kind else { return None; };
                    let variant = self.user_modules.get(owner.as_str().as_str())?.tag_variants.get(&name)?;
                    (variant.field_count == 0 && variant.field_types.is_empty()).then_some(variant.type_name)?
                }
                _ => return None,
            },
            _ => return None,
        };
        (*produced == family).then_some(node.span)
    }

    fn untyped_empty_lists(program: &ArenaProgram, body_types: &BTreeMap<ExprId, Type>) -> Vec<Span> {
        body_types.iter()
            .filter(|&(&expression, ty)| ty.contains_recovery()
                && matches!(program.arena.expr_kind(expression), crate::syntax::arena::ArenaExprKind::List(items) if items.is_empty()))
            .map(|(&expression, _)| program.arena.expr_span(expression))
            .collect()
    }

    fn untyped_empty_maps(
        &self,
        program: &ArenaProgram,
        owner: super::EffectDeclarationId,
        component: &std::collections::BTreeSet<super::EffectDeclarationId>,
        body_types: &BTreeMap<ExprId, Type>,
        formals: &[Type],
    ) -> Vec<Span> {
        body_types.iter()
            .filter(|&(&expression, ty)| self.is_checked_empty_map_constructor(program, expression)
                && matches!(self.type_constraints.unresolved_local_holes_are_input_bound(owner, component, std::slice::from_ref(ty), formals), Ok(false)))
            .map(|(&expression, _)| program.arena.expr_span(expression))
            .collect()
    }

    fn report_unanchored_call_types(
        &mut self,
        program: &ArenaProgram,
        owner: super::EffectDeclarationId,
        component: &std::collections::BTreeSet<super::EffectDeclarationId>,
        calls: &BTreeMap<crate::sema::schemes::InstantiationSite<Span>, crate::sema::value_materialization::InstantiationEvidence<Type, (Arc<crate::sema::schemes::CallableScheme>, crate::sema::constraints::InstantiatedScheme)>>,
        body_types: &BTreeMap<ExprId, Type>,
        formals: &[Type],
        returned: Option<&Type>,
    ) -> bool {
        let anchors = formals.iter().chain(returned).cloned().collect::<Vec<_>>();
        let users = body_types.iter()
            .filter(|&(&expression, _)| matches!(program.arena.expr_kind(expression), crate::syntax::arena::ArenaExprKind::List(elements) if elements.is_empty()))
            .map(|(&expression, ty)| (expression, ty.clone())).collect::<Vec<_>>();
        let mut reported = std::collections::BTreeSet::new();
        if calls.is_empty() || users.is_empty() { return true; }
        let support = match self.type_constraints.anchored_input_support(owner, component, &anchors) {
            Ok(support) => support,
            Err(_) => return true,
        };
        for (site, evidence) in calls {
            let holes = evidence.instances().flat_map(|(_, instance)| instance.type_arguments.values().cloned()).collect::<Vec<_>>();
            let unanchored = match self.type_constraints.unanchored_type_users(&support, &holes, &users) {
                Ok(None) => continue,
                Ok(Some(unanchored)) => unanchored,
                Err(_) => continue,
            };
            let Some(span) = unanchored.into_iter()
                .map(|expression| program.arena.expr_span(expression))
                .filter(|span| span.start() >= site.source.start() && span.end() <= site.source.end())
                .min_by_key(|span| (span.start(), span.end() - span.start()))
            else { continue };
            if !reported.insert(span) { continue; }
            let label = "the item type of this empty list is not determined by anything in this function";
            self.diagnostics.push(
                crate::diagnostic::Diagnostic::error("argument type needs an annotation")
                    .with_code(DiagnosticCode::CheckLocalInference)
                    .with_label(crate::diagnostic::Label::primary(span, label))
                    .with_note("annotate the value, for example `let words: List[Str] = []`, or the parameter it is passed to"),
            );
        }
        reported.is_empty()
    }

    pub(super) fn generalize_pending_function(
        &mut self,
        program: &ArenaProgram,
        def_id: FunctionDefId,
    ) -> Option<()> {
        let def = program.arena.function_def(def_id);
        let declaration = FunctionDeclarationId::new(self.effect_declaration_id(program, def.body));
        if self.declaration_inference.pending(declaration)?.generalized().is_some() {
            return Some(());
        }
        let prepared = self.prepare_function_generalization(program, def_id, &std::collections::BTreeSet::from([declaration.effect_declaration()]))?;
        self.publish_function_generalization(program, prepared);
        Some(())
    }

    pub(super) fn retain_function_environment_monotypes(
        &mut self,
        program: &ArenaProgram,
        definitions: &[FunctionDefId],
    ) -> Result<(), crate::sema::constraints::ConstraintResolutionError> {
        let mut captures = std::collections::BTreeSet::new();
        for &definition in definitions {
            let def = program.arena.function_def(definition);
            let defaults = program.arena.params(def.params).iter().filter_map(|parameter| parameter.default).collect::<Vec<_>>();
            let (_, _, _, reads, _, _) = collect_body_type_facts(program, def.body, &self.expr_types, &self.prepared_constants, &self.resolved_bindings,
                |expression| { let span = program.arena.expr_span(expression); self.selected_function_calls.contains_key(&span) || self.record_constructor_instances.contains_key(&span) || self.error_constructors.contains_key(&span)
                    || self.declaration_inference.pending(FunctionDeclarationId::new(self.effect_declaration_id(program, def.body))).is_some_and(|pending| pending.constructor_instances.contains_key(&span)) },
                |expression| self.expr_types.get_expr(program, expression).and_then(|ty| self.checked_nullary_tag_producer_span(program, expression, ty)).is_some(),
                &self.resolved_command_sites, &defaults);
            captures.extend(reads);
        }
        let types = captures.into_iter().filter_map(|id| {
            let declaration = self.resolved_bindings.declarations.get(&id)?;
            self.scopes.iter().rev().find_map(|scope| scope.get(&declaration.name).filter(|binding| binding.id == Some(id)))
                .map(|binding| binding.ty.clone())
        }).collect::<Vec<_>>();
        self.type_constraints.retain_environment_monotypes(&types)
    }

    pub(super) fn prepare_function_generalization(
        &mut self,
        program: &ArenaProgram,
        def_id: FunctionDefId,
        component: &std::collections::BTreeSet<super::EffectDeclarationId>,
    ) -> Option<PreparedFunctionGeneralization> {
        let def = program.arena.function_def(def_id);
        let declaration = FunctionDeclarationId::new(
            self.effect_declaration_id(program, def.body),
        );
        let pending = self.declaration_inference.pending(declaration)?.clone();
        let shape = pending.provisional()?;
        let params = program.arena.params(def.params);
        let mut types = Vec::with_capacity(shape.params().len() + 1);
        let mut unanchored_default = false;
        for (param, pending_param) in params.iter().zip(shape.params()) {
            let span = program.arena.span(param.span);
            let ty = self.parameter_types
                .get(&span)
                .cloned()
                .unwrap_or_else(|| pending_param.signature.ty.clone());
            if param.annotation.is_none()
                && param.default.is_some()
                && self.type_constraints.resolve(&ty).is_ok_and(|ty| !super::infer_param::parameter_type_is_concrete(&ty))
            {
                if !self.covered_by_specific_error(span) {
                    self.error(span, super::infer_param::UNANCHORED_DEFAULT, DiagnosticCode::CheckInferParam);
                }
                unanchored_default = true;
            }
            types.push(ty);
        }
        let body_span = program.arena.span(program.arena.block(def.body).span);
        let rejected_annotation = |annotation| {
            let span = program.arena.type_expr_span(annotation);
            self.diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == crate::diagnostic::Severity::Error
                    && diagnostic.labels.iter().any(|label| {
                        label.style == crate::diagnostic::LabelStyle::Primary
                            && label.span.source_id == span.source_id
                            && label.span.start() >= span.start() && label.span.end() <= span.end()
                    })
            })
        };
        let rejected_interface = params.iter().zip(&types).any(|(parameter, ty)| {
            ty.contains_recovery() && parameter.annotation.is_some_and(rejected_annotation)
        }) || !def.return_ty_defaulted && shape.return_ty().contains_recovery() && rejected_annotation(def.return_ty)
            || matches!(self.function_return_types.get(&body_span), Some(Type::Invalid));
        if rejected_interface || unanchored_default {
            self.declaration_inference.pending_mut(declaration)
                .expect("a provisional function retains its declaration")
                .reject_generalization();
            return None;
        }
        if self.has_diagnosed_rejected_effect_invocation(declaration.effect_declaration()) { return None; }
        if let Err(error) = self.type_constraints.solve_callable_applications() {
            self.error(body_span, &format!("callable application requirement failed: {error}"), DiagnosticCode::CheckCallableMismatch);
            return None;
        }
        let defaults = program.arena.params(def.params).iter().filter_map(|parameter| parameter.default).collect::<Vec<_>>();
        let (mut body_types, mut tail_types, expression_spans, read_bindings, local_statements, failure_only_completion_expressions) =
            collect_body_type_facts(program, def.body, &self.expr_types, &self.prepared_constants, &self.resolved_bindings,
                |expression| { let span = program.arena.expr_span(expression); self.selected_function_calls.contains_key(&span) || self.record_constructor_instances.contains_key(&span) || self.error_constructors.contains_key(&span) || pending.constructor_instances.contains_key(&span) },
                |expression| self.expr_types.get_expr(program, expression).and_then(|ty| self.checked_nullary_tag_producer_span(program, expression, ty)).is_some(),
                &self.resolved_command_sites, &defaults);
        let diverging_handlers = body_types.keys().copied().filter(|&expression| program.arena.expr_tag(expression) == ArenaExprTag::BinaryResultFallback).filter_map(|expression| {
            let crate::syntax::arena::ArenaExprKind::Binary { op: crate::syntax::node::BinaryOp::ResultFallback, right, .. } = program.arena.expr_kind(expression) else { return None };
            let is_diverging_block = matches!(program.arena.expr_kind(right), crate::syntax::arena::ArenaExprKind::ValueBlock(_))
                && body_types.get(&right) == Some(&Type::Unknown);
            is_diverging_block.then(|| Some((right, body_types.get(&expression)?.clone()))).flatten()
        }).collect::<Vec<_>>();
        for (handler, joined) in diverging_handlers { body_types.insert(handler, joined); }
        let diverging_branches = body_types.keys().copied().filter(|&expression| matches!(program.arena.expr_tag(expression), ArenaExprTag::If | ArenaExprTag::Match)).filter_map(|expression| {
            let values = match program.arena.expr_kind(expression) {
                crate::syntax::arena::ArenaExprKind::If { branches, else_value } => program.arena.if_expr_branches(branches).iter().map(|branch| branch.value).chain(std::iter::once(else_value)).collect::<Vec<_>>(),
                crate::syntax::arena::ArenaExprKind::Match { arms, .. } => program.arena.match_expr_arms(arms).iter().map(|arm| arm.value).collect::<Vec<_>>(),
                _ => return None,
            };
            let joined = body_types.get(&expression)?.clone();
            if joined.contains_recovery() { return None; }
            Some(values.into_iter().filter_map(|value| {
                let crate::syntax::arena::ArenaExprKind::ValueBlock(block) = program.arena.expr_kind(value) else { return None };
                let tail = program.arena.stmt_ids(program.arena.block(block).statements).last().map(|statement| program.arena.core_stmt_id(statement))?;
                if body_types.get(&value) != Some(&Type::Unknown)
                    || !matches!(program.arena.stmt_kind(tail), crate::syntax::arena::ArenaStmtKind::Return(Some(crate::syntax::arena::ArenaExprOrRun::Expr(_))) | crate::syntax::arena::ArenaStmtKind::Exit(_))
                    || self.stream_expr_may_complete(program, value) { return None; }
                Some((value, joined.clone()))
            }).collect::<Vec<_>>())
        }).flatten().collect::<Vec<_>>();
        for (branch, joined) in diverging_branches { body_types.insert(branch, joined); }
        let unreachable_scope_values = body_types.iter().filter(|&(&expression, _)| matches!(program.arena.expr_tag(expression),
            ArenaExprTag::CdScope | ArenaExprTag::EnvScope | ArenaExprTag::CdStatementScope | ArenaExprTag::EnvStatementScope
                | ArenaExprTag::WithinScope | ArenaExprTag::WithinStatementScope)).filter_map(|(&expression, ty)| {
            let crate::syntax::arena::ArenaExprKind::ContextScope { block, .. } = program.arena.expr_kind(expression) else { return None };
            let Type::Result(ok, error) = ty else { return None };
            (**ok == Type::Unknown && !self.stream_block_may_complete(program, block)).then(|| (expression, block, Type::Result(Box::new(Type::Unit), error.clone())))
        }).collect::<Vec<_>>();
        for (scope, block, ty) in unreachable_scope_values {
            if let Some(tail) = program.arena.stmt_ids(program.arena.block(block).statements).last().map(|statement| program.arena.core_stmt_id(statement))
                && tail_types.get(&tail) == Some(&Type::Unknown)
            { tail_types.insert(tail, Type::Unit); }
            body_types.insert(scope, ty);
        }
        let empty_lists = body_types.iter().filter(|(expression, ty)| {
            matches!(ty, Type::List(item) if **item == Type::Unknown) && super::expr::list_literal_is_empty(program, **expression) == Some(true)
        }).map(|(&expression, _)| expression).collect::<Vec<_>>();
        if !empty_lists.is_empty() {
            let branch_joins = program.arena.source_rows().expr_ids(body_span.source_id).filter_map(|expression| {
                let span = program.arena.expr_span(expression);
                if span.start() < body_span.start() || span.end() > body_span.end() { return None; }
                let crate::syntax::arena::ArenaExprKind::If { branches, else_value } = program.arena.expr_kind(expression) else { return None };
                let joined = self.expr_types.get(&span)?;
                if !matches!(joined, Type::List(_)) || joined.contains_recovery() { return None; }
                let values = program.arena.if_expr_branches(branches).iter().map(|branch| branch.value).chain(std::iter::once(else_value));
                Some(values.map(|value| (program.arena.expr_span(value), joined.clone())).collect::<Vec<_>>())
            }).flatten().collect::<Vec<_>>();
            let empty_list_branches = empty_lists.into_iter().filter_map(|expression| {
                let span = program.arena.expr_span(expression);
                branch_joins.iter().find(|(branch, _)| branch.source_id == span.source_id && branch.start() <= span.start() && span.end() <= branch.end())
                    .map(|(_, joined)| (expression, joined.clone()))
            }).collect::<Vec<_>>();
            for (branch, joined) in empty_list_branches { body_types.insert(branch, joined); }
        }
        let mut noncompleting_expressions = body_types.keys().copied().filter(|&expression| {
            matches!(program.arena.expr_tag(expression),
                ArenaExprTag::StructuredPipeline | ArenaExprTag::ResourceScope | ArenaExprTag::ResourceStatementScope)
                && !self.stream_expr_may_complete(program, expression)
        }).collect::<std::collections::BTreeSet<_>>();
        loop {
            let propagated = body_types.keys().copied().filter(|expression| {
                program.arena.expr_tag(*expression) == ArenaExprTag::Try
                    && !noncompleting_expressions.contains(expression)
                    && matches!(program.arena.expr_kind(*expression), crate::syntax::arena::ArenaExprKind::Try(inner)
                        if noncompleting_expressions.contains(&inner))
            }).collect::<Vec<_>>();
            if propagated.is_empty() { break; }
            noncompleting_expressions.extend(propagated);
        }
        for expression in &noncompleting_expressions { body_types.remove(expression); }
        for (expression, ty) in body_types.iter_mut() {
            if let Some(operand) = self.condition_operand_types.get(&program.arena.expr_span(*expression)) { *ty = operand.clone(); }
        }
        for &statement in &local_statements {
            let (ArenaStmtKind::Let { initializer: crate::syntax::arena::ArenaExprOrRun::Expr(value), .. } | ArenaStmtKind::Var { initializer: crate::syntax::arena::ArenaExprOrRun::Expr(value), .. }) = program.arena.stmt_kind(statement) else { continue };
            let Some(seeded) = self.local_inference.checked_bindings.get(&program.arena.stmt_span(statement)) else { continue };
            if self.prepared_nullable_seed(seeded).is_some() && body_types.contains_key(&value) && let Ok(resolved) = self.type_constraints.resolve(seeded) && resolved.contains_inference() {
                body_types.insert(value, resolved);
            }
        }
        if let Some(Type::Result(inferred_success, inferred_error)) = self.function_return_types.get(&body_span)
            && **inferred_success != Type::Unknown
            && !inferred_success.contains_recovery()
        {
            for expression in failure_only_completion_expressions {
                if self.result_constructors.get(&program.arena.expr_span(expression)) != Some(&super::CheckedResultConstructor::Err) { continue; }
                if let Some(Type::Result(success, error)) = body_types.get_mut(&expression)
                    && **success == Type::Unknown
                    && !error.contains_recovery()
                {
                    *success = inferred_success.clone();
                    if **inferred_error == Type::Error && error.matches_expected(inferred_error) {
                        *error = inferred_error.clone();
                    }
                }
            }
        }
        let constructor_owner = crate::sema::constraints::CallableApplicationScope::Declaration(declaration.effect_declaration());
        if self.type_constraints.has_constructor_holes(constructor_owner) {
            let mut inputs = types.clone();
            for &owner in component {
                if owner == declaration.effect_declaration() { continue; }
                if let Some(shape) = self.declaration_inference.pending(FunctionDeclarationId::new(owner)).and_then(super::PendingFunctionSig::provisional) {
                    inputs.extend(shape.params().iter().map(|parameter| parameter.signature.ty.clone()));
                }
            }
            inputs.extend(read_bindings.iter().filter_map(|&id| {
                let declaration = self.resolved_bindings.declarations.get(&id)?;
                self.scopes.iter().rev().find_map(|scope| scope.get(&declaration.name).filter(|binding| binding.id == Some(id)))
                    .map(|binding| binding.ty.clone())
            }));
            if let Err(error) = self.type_constraints.complete_constructor_holes(constructor_owner, component, &inputs) {
                self.error(body_span, &format!("constructor error inference cannot close: {error:?}"), DiagnosticCode::CheckLocalInference);
                return None;
            }
        }
        let mut storage_inputs = types.clone();
        for &owner in component {
            if owner == declaration.effect_declaration() { continue; }
            if let Some(shape) = self.declaration_inference.pending(FunctionDeclarationId::new(owner)).and_then(super::PendingFunctionSig::provisional) {
                storage_inputs.extend(shape.params().iter().map(|parameter| parameter.signature.ty.clone()));
            }
        }
        storage_inputs.extend(read_bindings.iter().filter_map(|&id| {
            let declaration = self.resolved_bindings.declarations.get(&id)?;
            self.scopes.iter().rev().find_map(|scope| scope.get(&declaration.name).filter(|binding| binding.id == Some(id))).map(|binding| binding.ty.clone())
        }));
        if !self.complete_fresh_map_stores(constructor_owner, component, &storage_inputs, body_span) { return None; }
        if !self.validate_local_inference(declaration.effect_declaration(), component, &types) {
            return None;
        }
        types.push(
            self.function_return_types
                .get(&body_span)
                .cloned()
                .unwrap_or_else(|| shape.return_ty().clone()),
        );
        let mut constructor_producers = BTreeMap::new();
        for (&expression, &kind) in self.nonmaterial_constructor_producers() {
            if !expression_spans.contains(&program.arena.expr_span(expression)) { continue; }
            if !super::scheme_body::matches_constructor_producer(program, expression, kind) {
                self.error(program.arena.expr_span(expression), "nonmaterial constructor evidence does not match its source expression", DiagnosticCode::CheckLocalInference);
                return None;
            }
            if kind == crate::sema::schemes::NonmaterialConstructor::Record && !matches!(body_types.get(&expression), Some(Type::Record(_))) {
                self.error(program.arena.expr_span(expression), "nonmaterial record producer has no checked closed record shape", DiagnosticCode::CheckLocalInference);
                return None;
            }
            if kind == crate::sema::schemes::NonmaterialConstructor::EmptyMap {
                let authenticated = self.is_checked_empty_map_constructor(program, expression);
                if !authenticated {
                    self.error(program.arena.expr_span(expression), "nonmaterial map constructor has no checked empty operation", DiagnosticCode::CheckLocalInference);
                    return None;
                }
            }
            if body_types.get(&expression).is_some_and(|ty| ty.contains_recovery() || ty.contains_inference()) {
                body_types.remove(&expression);
                constructor_producers.insert(expression, kind);
                if kind == crate::sema::schemes::NonmaterialConstructor::EmptyMap {
                    let crate::syntax::arena::ArenaExprKind::Call { callee, .. } = program.arena.expr_kind(expression) else { unreachable!() };
                    let crate::syntax::arena::ArenaExprKind::Field { base, .. } = program.arena.expr_kind(callee) else { unreachable!() };
                    body_types.remove(&callee);
                    body_types.remove(&base);
                }
            }
        }
        let calls = self.pending_call_instantiations.iter().filter(|(site, _)| expression_spans.contains(&site.source)).map(|(&site, evidence)| (site, evidence.clone())).collect::<BTreeMap<_, _>>();
        if !self.report_unanchored_call_types(program, declaration.effect_declaration(), component, &calls, &body_types, &storage_inputs, types.last()) { return None; }
        let generalized = self.type_constraints.generalize_callable_body_with_calls_in_component(
            &types, &body_types, &tail_types, &calls, 0, declaration.effect_declaration(), component,
            &|site: crate::sema::schemes::InstantiationSite<Span>| self.constraint_scope_at(declaration.effect_declaration(), site.source),
        );
        let (generalized, mut generalized_body_types, generalized_tail_types, generalized_calls) = match generalized
        {
            Ok(generalized) => generalized,
            Err(crate::sema::constraints::SchemeOperationError::Build(
                crate::sema::schemes::SchemeBuildError::BodyTypeNotBound,
            )) => {
                self.error(
                    body_span,
                    "function body retains a type variable outside its callable signature",
                    DiagnosticCode::CheckLocalInference,
                );
                return None;
            }
            Err(crate::sema::constraints::SchemeOperationError::Build(
                crate::sema::schemes::SchemeBuildError::RecoveryType,
            )) if body_types.iter().any(|(&expression, ty)| {
                if !ty.contains_recovery() {
                    return false;
                }
                let span = program.arena.expr_span(expression);
                self.diagnostics.iter().any(|diagnostic| {
                    diagnostic.severity == crate::diagnostic::Severity::Error
                        && diagnostic.labels.iter().any(|label| {
                            label.style == crate::diagnostic::LabelStyle::Primary && label.span == span
                        })
                })
            }) => return None,
            Err(error) => {
                if matches!(error, crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::RecoveryType)) {
                    let mut actual = types.last().expect("a callable body retains its actual return contract").clone();
                    match self.type_constraints.unresolved_local_holes_are_input_bound(declaration.effect_declaration(), component, std::slice::from_ref(&actual), &types[..types.len() - 1]) {
                        Ok(false) => {
                            let before = self.diagnostics.len();
                            super::local_inference::finalize_type(&self.type_constraints, &mut actual, body_span, &mut std::collections::BTreeSet::new(), &mut self.diagnostics);
                            if self.diagnostics.len() != before { return None; }
                        }
                        Ok(true) => {},
                        Err(resolution) => {
                            self.error(body_span, &format!("inferred return contract cannot be resolved: {resolution:?}"), DiagnosticCode::CheckLocalInference);
                            return None;
                        }
                    }
                }
                let before = self.diagnostics.len();
                match error {
                    crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::RecoveryType) => {
                        for span in Self::untyped_empty_lists(program, &body_types) { self.report_untyped_empty_list(span); }
                    }
                    crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedType) => {
                        for span in self.untyped_empty_maps(program, declaration.effect_declaration(), component, &body_types, &types[..types.len() - 1]) {
                            self.report_untyped_empty_map(span);
                        }
                    }
                    _ => {}
                }
                if self.diagnostics.len() == before {
                    self.error(body_span, &format!("callable generalization failed: {error:?}"), DiagnosticCode::CheckLocalInference);
                }
                return None;
            }
        };
        let constructor_instances = body_types.iter().filter_map(|(&expression, ty)| {
            let span = program.arena.expr_span(expression);
            pending.constructor_instances.get(&span).map(|constructor| (expression, ty, constructor))
        }).map(|(expression, ty, constructor)| {
            let canonical = self.record_constructors.instantiate_checked(&program.arena, constructor.instance.definition, &constructor.instance.arguments)
                .map_err(|_| crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedSchema))?;
            if &canonical != ty || canonical != constructor.ty {
                return Err(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedSchema));
            }
            let constructor = self.type_constraints.generalize_scoped_constructor(constructor, &generalized)?;
            if generalized_body_types.get(&expression) != Some(&constructor.ty) {
                return Err(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedSchema));
            }
            Ok((expression, constructor))
        }).collect::<Result<BTreeMap<_, _>, _>>();
        let constructor_instances = match constructor_instances {
            Ok(instances) if instances.len() == pending.constructor_instances.len() => instances,
            result => {
                self.error(body_span, &format!("constructor instances are outside their callable body: {result:?}"), DiagnosticCode::CheckConstructorInference);
                return None;
            }
        };
        let quantified = !generalized.type_parameters.is_empty() || !generalized.row_parameters.is_empty() || !generalized.requirements.effect_parameters.is_empty() || !generalized.requirements.guards.is_empty();
        let named_stage_callbacks = body_types.keys().filter_map(|&expression| match program.arena.expr_kind(expression) {
            crate::syntax::arena::ArenaExprKind::StructuredPipeline { stages, .. } => Some(stages),
            _ => None,
        }).flat_map(|stages| program.arena.stream_stages(stages)).filter_map(|stage| {
            let entry = self.argument_bindings.get(&program.arena.span(stage.span))?.callable_entry?;
            match program.arena.call_args(stage.args).get(entry)?.kind {
                crate::syntax::arena::ArenaCallArgKind::Positional(callee) | crate::syntax::arena::ArenaCallArgKind::Named { value: callee, .. } => Some(callee),
                _ => None,
            }
        }).collect::<std::collections::BTreeSet<_>>();
        let registered_calls = body_types.keys().filter(|_| quantified).filter_map(|&expression| {
            let span = program.arena.expr_span(expression);
            let call = self.api_calls.get(&span)?;
            let callee = match program.arena.expr_kind(expression) {
                crate::syntax::arena::ArenaExprKind::Call { callee, .. } => callee,
                _ if named_stage_callbacks.contains(&expression) => expression,
                _ => return None,
            };
            let name = match program.arena.expr_kind(callee) {
                crate::syntax::arena::ArenaExprKind::Field { name, .. }
                | crate::syntax::arena::ArenaExprKind::NullSafeField { name, .. }
                | crate::syntax::arena::ArenaExprKind::Ident(name) => Arc::from(name.as_str().as_ref()),
                _ => return None,
            };
            let receiver = if call.receiver.is_some() {
                let (crate::syntax::arena::ArenaExprKind::Field { base, .. } | crate::syntax::arena::ArenaExprKind::NullSafeField { base, .. }) = program.arena.expr_kind(callee) else { return None };
                generalized_body_types.get(&base).and_then(crate::sema::schemes::SchemeType::closed_ground_type).map(|receiver| {
                    if matches!(program.arena.expr_kind(callee), crate::syntax::arena::ArenaExprKind::NullSafeField { .. }) {
                        match receiver { Type::Optional(inner) | Type::Result(inner, _) => *inner, receiver => receiver }
                    } else { receiver }
                })
            } else { None };
            let argument_checks = call.params.iter().enumerate().map(|(slot, parameter)| crate::sema::builtin_templates::registered_argument_check(receiver.as_ref(), slot, parameter)).collect::<Vec<_>>();
            let plan = crate::sema::schemes::RegisteredCallPlan {
                receiver: call.receiver,
                name,
                signature: call.sig,
                argument_slots: call.argument_slots.clone().into(),
                argument_checks: argument_checks.into(),
            };
            crate::sema::builtin_templates::registered_call_is_executable(&plan).then(|| (expression, Arc::new(plan)))
        }).collect::<BTreeMap<_, _>>();
        if quantified {
            for (&expression, plan) in &registered_calls {
                if plan.receiver.is_some() || plan.signature.op != crate::modules::RuntimeOp::ProcessCommandArgv { continue; }
                let crate::syntax::arena::ArenaExprKind::Call { args, .. } = program.arena.expr_kind(expression) else { continue };
                let args = program.arena.call_args(args);
                if args.len() != plan.argument_slots.len() { continue; }
                let Some(index) = plan.argument_slots.iter().position(|slot| *slot == 1) else { continue };
                if !matches!(args[index].kind, crate::syntax::arena::ArenaCallArgKind::Positional(_) | crate::syntax::arena::ArenaCallArgKind::Named { .. }) { continue; }
                let argv = super::call_arg_expr_id_arena(&args[index].kind);
                if matches!(program.arena.expr_kind(argv), crate::syntax::arena::ArenaExprKind::List(_)) && !generalized_body_types.contains_key(&argv) {
                    generalized_body_types.insert(argv, crate::sema::schemes::SchemeType::List(Box::new(crate::sema::schemes::SchemeType::Ground(Type::process_command_argv_item_type().clone()))));
                }
            }
        }
        let schema_contracts = (|| {
            let parameters = shape.params().iter().map(|parameter| parameter.signature.schema_expectation.as_ref()
                .map(|schema| self.type_constraints.generalize_scoped_schema(schema, &generalized)).transpose())
                .collect::<Result<Vec<_>, _>>()?;
            let result = shape.return_schema.as_ref().map(|schema| self.type_constraints.generalize_scoped_schema(schema, &generalized)).transpose()?;
            Ok::<_, crate::sema::constraints::SchemeOperationError>((parameters, result))
        })();
        let (parameter_schemas, return_schema) = match schema_contracts {
            Ok(schemas) => schemas,
            Err(error) => {
                self.error(body_span, &format!("constructor schema is outside its callable scope: {error:?}"), DiagnosticCode::CheckConstructorInference);
                return None;
            }
        };
        let mut generalized_types = generalized.types;
        let return_type = generalized_types.pop()?;
        if pending.return_authority != TypeAuthority::Inferred
            && return_type.contains_parameter()
        {
            return None;
        }
        let params = shape
            .params()
            .iter()
            .zip(generalized_types)
            .zip(parameter_schemas)
            .map(|((parameter, ty), schema_expectation)| {
                (parameter.authority == TypeAuthority::Inferred || !ty.contains_parameter())
                    .then_some(SchemeParameter {
                        name: parameter.signature.name,
                        ty,
                        schema_expectation,
                        defaulted: parameter.signature.defaulted,
                        rest: parameter.signature.rest,
                    })
            })
            .collect::<Option<Vec<_>>>()?;
        let callable = Arc::new(
            CallableScheme::new(
                generalized.type_parameters,
                generalized.row_parameters,
                params,
                return_type,
                return_schema,
                shape.explicit_return,
                generalized.requirements,
            )
            .ok()?,
        );
        if let Some(field) = callable.undetermined_record_override_field() {
            self.diagnostics.push(
                crate::diagnostic::Diagnostic::error(format!("`{}` overrides field `{field}` with a type that nothing determines", def.name))
                    .with_code(DiagnosticCode::CheckLocalInference)
                    .with_label(crate::diagnostic::Label::primary(body_span, "the override leaves the field type free"))
                    .with_note("declare the result type of the procedure so the override is checked against it"),
            );
            return None;
        }
        let guard_scopes = (|| {
            let expressions = generalized_body_types.keys().chain(&noncompleting_expressions).filter_map(|&expression| self.guarded_nodes.get(&program.arena.expr_span(expression)).map(|&guard| (expression, guard))).map(|(expression, guard)| self.type_constraints.generalized_guard_scope(guard, &generalized.generalization_scope).map(|scope| scope.map(|scope| (expression, scope)))).collect::<Result<Vec<_>, crate::sema::constraints::SchemeOperationError>>()?.into_iter().flatten().collect();
            let statements = local_statements.iter().filter_map(|&statement| self.guarded_nodes.get(&program.arena.stmt_span(statement)).map(|&guard| (statement, guard))).map(|(statement, guard)| self.type_constraints.generalized_guard_scope(guard, &generalized.generalization_scope).map(|scope| scope.map(|scope| (statement, scope)))).collect::<Result<Vec<_>, crate::sema::constraints::SchemeOperationError>>()?.into_iter().flatten().collect();
            let by_span = generalized_body_types.keys().chain(&noncompleting_expressions).map(|&expression| (program.arena.expr_span(expression), expression)).collect::<BTreeMap<_, _>>();
            let statements_by_span = generalized_tail_types.keys().map(|&statement| (program.arena.stmt_span(statement), statement)).collect::<BTreeMap<_, _>>();
            let mut statement_sites = BTreeMap::<crate::syntax::arena::StmtId, Vec<crate::sema::guarded_requirements::GuardBodySite>>::new();
            let mut sites = BTreeMap::<ExprId, Vec<crate::sema::guarded_requirements::GuardBodySite>>::new();
            let contains = |owner: Span, span: Span| owner.source_id == span.source_id && owner.start() <= span.start() && span.end() <= owner.end();
            let mut pending = Vec::new();
            for guard in callable.requirements().guards.iter().rev() {
                if by_span.contains_key(&guard.subject) {
                    pending.push(guard);
                } else if !component.iter().any(|&peer| peer != declaration.effect_declaration() && contains(peer.body, guard.subject) && contains(peer.body, guard.comparison)) {
                    return Err(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedGuardScope));
                }
            }
            while let Some(guard) = pending.pop() {
                let mut record = |span, site| {
                    let expression = by_span.get(&span).copied().ok_or(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedGuardScope))?;
                    sites.entry(expression).or_default().push(site);
                    Ok::<_, crate::sema::constraints::SchemeOperationError>(())
                };
                record(guard.subject, crate::sema::guarded_requirements::GuardBodySite::Source(guard.scope))?;
                record(guard.comparison, crate::sema::guarded_requirements::GuardBodySite::Comparison(guard.scope))?;
                for (ordinal, read) in guard.reads.iter().enumerate() {
                    let ordinal = u32::try_from(ordinal).map_err(|_| crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedGuardScope))?;
                    record(read.subject, crate::sema::guarded_requirements::GuardBodySite::Read { scope: guard.scope, ordinal })?;
                }
                if let Some(output) = &guard.output {
                    let site = crate::sema::guarded_requirements::GuardBodySite::Output(guard.scope);
                    match output.site {
                        crate::sema::guarded_requirements::GuardOutputSite::Expression(span) => record(span, site)?,
                        crate::sema::guarded_requirements::GuardOutputSite::Statement(span) => {
                            let statement = statements_by_span.get(&span).copied().ok_or(crate::sema::constraints::SchemeOperationError::Build(crate::sema::schemes::SchemeBuildError::UnresolvedGuardScope))?;
                            statement_sites.entry(statement).or_default().push(site);
                        }
                    }
                }
                pending.extend(guard.requirements.guards.iter().rev());
            }
            Ok::<_, crate::sema::constraints::SchemeOperationError>(crate::sema::guarded_requirements::GuardBodyScopes { expressions, statements, sites, statement_sites })
        })();
        let guard_scopes = match guard_scopes {
            Ok(scopes) => scopes,
            Err(error) => { self.error(body_span, &format!("body guard scope is not owned by its callable: {error:?}"), DiagnosticCode::CheckLocalInference); return None; }
        };
        Some(PreparedFunctionGeneralization {
            definition: def_id,
            callable,
            scope: generalized.generalization_scope,
            body_types: generalized_body_types,
            noncompleting_expressions,
            guard_scopes,
            constructor_producers,
            constructor_instances,
            tail_types: generalized_tail_types,
            calls: generalized_calls,
            registered_calls,
            read_bindings,
            local_statements,
            expression_spans,
        })
    }

    pub(super) fn publish_function_generalization(
        &mut self,
        program: &ArenaProgram,
        prepared: PreparedFunctionGeneralization,
    ) {
        let PreparedFunctionGeneralization {
            definition, callable, scope, body_types: generalized_body_types,
            noncompleting_expressions, guard_scopes, constructor_producers, constructor_instances,
            tail_types: generalized_tail_types, calls: generalized_calls,
            registered_calls, read_bindings, local_statements, expression_spans: _,
        } = prepared;
        let def = program.arena.function_def(definition);
        let body_span = program.arena.span(program.arena.block(def.body).span);
        let declaration = FunctionDeclarationId::new(self.effect_declaration_id(program, def.body));
        for (parameter, scheme_parameter) in
            program.arena.params(def.params).iter().zip(callable.params())
        {
            if scheme_parameter.ty.contains_parameter() {
                self.parameter_types
                    .remove(&program.arena.span(parameter.span));
            }
        }
        if callable.return_type().contains_parameter() {
            self.function_return_types.remove(&body_span);
            self.annotation_facts.retain(|fact| {
                !matches!(
                    &fact.kind,
                    super::AnnotationFactKind::InferredPureReturn { body }
                        if *body == body_span
                )
            });
        }
        let quantified = callable.is_quantified();
        let generalized_body_spans = generalized_body_types
            .iter()
            .filter_map(|(&expression, ty)| {
                ty.contains_parameter()
                    .then_some(program.arena.expr_span(expression))
            })
            .chain(noncompleting_expressions.iter().filter(|_| quantified).map(|&expression| program.arena.expr_span(expression)))
            .chain(generalized_tail_types.iter().filter_map(|(&statement, ty)| {
                ty.contains_parameter()
                    .then_some(program.arena.stmt_span(statement))
            }))
            .collect::<std::collections::BTreeSet<_>>();
        let generalized_bindings = local_statements.into_iter()
            .filter_map(|statement| match program.arena.stmt_kind(statement) {
                ArenaStmtKind::Let { initializer: crate::syntax::arena::ArenaExprOrRun::Expr(value), .. }
                | ArenaStmtKind::Var { initializer: crate::syntax::arena::ArenaExprOrRun::Expr(value), .. }
                    if (quantified && noncompleting_expressions.contains(&value) || generalized_body_types.get(&value).is_some_and(|ty| ty.contains_parameter()))
                        && self.local_inference.checked_bindings.get(&program.arena.stmt_span(statement)).is_some_and(Type::contains_inference) => Some(program.arena.stmt_span(statement)),
                _ => None,
            }).collect::<std::collections::BTreeSet<_>>();
        // The current body already identified the exact binding keys to remove.
        for span in &generalized_bindings {
            self.local_inference.checked_bindings.remove(span);
        }
        if !generalized_bindings.is_empty() {
            self.annotation_facts.retain(|fact| !matches!(fact.kind, super::AnnotationFactKind::Binding { span, .. } if generalized_bindings.contains(&span)));
        }
        for &expression in registered_calls.keys() { self.api_calls.remove(&program.arena.expr_span(expression)); }
        for (&expression, &kind) in &constructor_producers {
            let span = program.arena.expr_span(expression);
            self.expr_types.remove(&span);
            self.projections.remove(&span);
            if kind == crate::sema::schemes::NonmaterialConstructor::EmptyMap {
                let crate::syntax::arena::ArenaExprKind::Call { callee, .. } = program.arena.expr_kind(expression) else { unreachable!() };
                let crate::syntax::arena::ArenaExprKind::Field { base, .. } = program.arena.expr_kind(callee) else { unreachable!() };
                self.expr_types.remove(&program.arena.expr_span(callee));
                self.expr_types.remove(&program.arena.expr_span(base));
            }
        }
        let generalized_pipeline_stages = generalized_body_types.keys().chain(noncompleting_expressions.iter()).filter_map(|&expression| {
            match program.arena.expr_kind(expression) {
                crate::syntax::arena::ArenaExprKind::StructuredPipeline { stages, .. } => Some(stages),
                _ => None,
            }
        }).flat_map(|stages| program.arena.stream_stages(stages).iter().map(|stage| program.arena.span(stage.span)))
            .collect::<std::collections::BTreeSet<_>>();
        self.declaration_inference
            .pending_mut(declaration)
            .expect("a prepared function retains its provisional declaration")
            .generalize(callable, scope, generalized_body_types, noncompleting_expressions, constructor_producers, constructor_instances, generalized_tail_types, registered_calls, read_bindings, guard_scopes);
        for (span, instantiation) in generalized_calls {
            let previous = self.call_instantiations.insert(span, instantiation);
            assert!(previous.is_none(), "a call instantiation is published once");
        }
        // Visit only this body's stage facts, in the same order as retain.
        for span in generalized_pipeline_stages {
            let key = (self.current_namespace, span);
            if self.stream_stage_types.get(&key).is_some_and(|stage| {
                self.type_constraints.resolve(&stage.input).is_ok_and(|ty| ty.contains_inference())
                    || self.type_constraints.resolve(&stage.output).is_ok_and(|ty| ty.contains_inference())
            }) {
                self.stream_stage_types.remove(&key);
            }
        }
        for span in generalized_body_spans {
            self.expr_types.remove(&span);
            self.projections.remove(&span);
        }
    }

    pub(super) fn local_function_target(
        &self,
        declaration: FunctionDeclarationId,
    ) -> Option<super::CheckedFunctionTarget> {
        self.declaration_inference
            .checked(declaration)
            .and_then(super::FunctionSig::definition_target)
            .or_else(|| {
                self.declaration_inference
                    .pending(declaration)
                    .and_then(PendingFunctionSig::definition_target)
            })
    }

    pub(super) fn local_function_return_schema(
        &self,
        declaration: FunctionDeclarationId,
    ) -> Option<super::super::constants::SchemaExpectation> {
        if let Some(signature) = self.declaration_inference.checked(declaration) {
            return signature.scheme().return_schema().and_then(crate::sema::constants::SchemaExpectation::closed_ground);
        }
        let pending = self.declaration_inference.pending(declaration)?;
        if let Some(shape) = pending.provisional() {
            return shape.return_schema.clone();
        }
        pending.generalized()?.return_schema().and_then(crate::sema::constants::SchemaExpectation::closed_ground)
    }

    pub(super) fn local_function_signature(
        &self,
        declaration: FunctionDeclarationId,
    ) -> Option<super::FunctionSig> {
        if let Some(signature) = self.declaration_inference.checked(declaration) {
            return Some(signature.clone());
        }
        let pending = self.declaration_inference.pending(declaration)?;
        let effects = self.signature_declaration_effects(pending.effect_declaration()).into_checked()?;
        let inferred_effects = pending
            .effect_declaration()
            .is_some_and(|id| self.effect_graph.is_inferred(id));
        if let Some(callable) = pending.generalized() {
            let scheme = TypeScheme::with_callable(
                pending.kind(),
                Arc::clone(callable),
                effects,
                inferred_effects,
            )
            .ok()?;
            return Some(super::FunctionSig {
                effect_declaration: pending.effect_declaration(),
                is_alias: pending.is_alias,
                definition: pending.definition(),
                definition_target: pending.definition_target(),
                scheme: Arc::new(scheme),
            });
        }
        let shape = pending.provisional()?;
        let params = shape
            .params()
            .iter()
            .map(|param| {
                Some(FunctionParamSig {
                    ty: self.type_constraints.resolve(&param.signature.ty).ok()?,
                    ..param.signature.clone()
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let return_ty = self.type_constraints.resolve(shape.return_ty()).ok()?;
        let return_schema = shape.return_schema.clone();
        let explicit_return = shape.explicit_return;
        super::FunctionSig::ground(
            pending.kind(),
            pending.effect_declaration(),
            pending.is_alias,
            pending.definition(),
            pending.definition_target(),
            params,
            return_ty,
            return_schema,
            effects.concrete().ok()?,
            inferred_effects,
            explicit_return,
        )
    }

    pub(super) fn update_pending_return_type(
        &mut self,
        program: &ArenaProgram,
        def: &crate::syntax::arena::ArenaFunctionDef,
        ty: Type,
    ) {
        let declaration = FunctionDeclarationId::new(
            self.effect_declaration_id(program, def.body),
        );
        if let Err(error) = self.type_constraints.constrain_wrapper_returns(declaration.effect_declaration(), &ty, declaration.effect_declaration().body) {
            self.error(declaration.effect_declaration().body, &error.to_string(), DiagnosticCode::CheckTryContext);
        }
        if let Some(signature) = self.declaration_inference.pending_mut(declaration)
            && let Some(shape) = signature.provisional_mut()
        {
            shape.return_ty = ty;
        }
    }

    pub(super) fn update_pending_return_schema(
        &mut self,
        program: &ArenaProgram,
        def: &crate::syntax::arena::ArenaFunctionDef,
        schema: Option<crate::sema::constants::SchemaExpectation>,
    ) {
        let declaration = FunctionDeclarationId::new(self.effect_declaration_id(program, def.body));
        if def.return_ty_defaulted
            && let Some(signature) = self.declaration_inference.pending_mut(declaration)
            && let Some(shape) = signature.provisional_mut()
        {
            shape.return_schema = schema.filter(|schema| !schema.is_vacuous());
        }
    }

    fn prepare_checked_function_sig_arena(
        &mut self,
        program: &ArenaProgram,
        def_id: FunctionDefId,
        effect_fact: Option<&super::FunctionEffectFact>,
    ) -> Option<PreparedCheckedFunction> {
        let def = program.arena.function_def(def_id);
        let effect_declaration = self.effect_declaration_id(program, def.body);
        let declaration = FunctionDeclarationId::new(effect_declaration);
        if self.recursive_component_has_errors(program, &[def_id]) {
            self.reject_recursive_component(program, &[def_id]);
            return None;
        }
        self.generalize_pending_function(program, def_id)?;
        let pending = self.declaration_inference.pending(declaration)?.clone();
        let callable = Arc::clone(pending.generalized()?);
        // The indexed generic producer boundary only transports Error or Str.
        // Check resolved source contributions before publishing its body facts.
        if pending.kind == crate::sema::types::CallableKind::Stream && callable.is_quantified() {
            let incompatible = self.producer_propagations
                .get(&effect_declaration)
                .into_iter()
                .flat_map(|sites| sites.iter())
                .filter_map(|(&span, errors)| {
                    errors.iter().find_map(|error| {
                        let error = self.type_constraints.resolve(error).ok()?;
                        let domain = error.unvalidated();
                        (!domain.contains_inference() && !domain.contains_recovery()
                            && !super::types::producer_error_domain_fits(domain, &Type::Error)
                            && !super::types::producer_error_domain_fits(domain, &Type::Str))
                            .then_some((span, error))
                    })
                })
                .collect::<Vec<_>>();
            if !incompatible.is_empty() {
                for (span, error) in incompatible {
                    self.error(span, &format!("a generic stream producer cannot propagate {error}; use Error or Str, or handle it inside a capture"), DiagnosticCode::CheckTryError);
                }
                return None;
            }
        }
        let effects = match (pending.kind, effect_fact) {
            (_, Some(fact)) => fact.effective.clone(),
            (crate::sema::types::CallableKind::Pure, None) => super::CheckedEffects::unknown(),
            (_, None) => {
                self.error(program.arena.span(program.arena.block(def.body).span), "function has no checked effect contract", DiagnosticCode::CheckLocalInference);
                return None;
            }
        };
        let inferred_effects = effect_fact.is_some_and(|fact| fact.inferred);
        if matches!(pending.kind, crate::sema::types::CallableKind::Proc | crate::sema::types::CallableKind::Stream)
            && (callable.is_quantified())
            && !effects.is_known()
        {
            self.error(program.arena.span(program.arena.block(def.body).span),
                "generic effectful callable requires a known checked effect contract", DiagnosticCode::CheckLocalInference);
            return None;
        }
        let scheme = match TypeScheme::with_callable(pending.kind, Arc::clone(&callable), effects, inferred_effects) {
            Ok(scheme) => Arc::new(scheme),
            Err(error) => {
                self.error(effect_declaration.body, &format!("checked callable contract cannot be published: {error:?}"), DiagnosticCode::CheckLocalInference);
                return None;
            }
        };
        let mut operation_sites = BTreeMap::new();
        let mut method_sites = BTreeMap::new();
        for &expression in pending.generalized_body_types()?.keys() {
            let operation = self.binary_operators.get(&expression).and_then(|operator| operator.operation).or_else(|| {
                matches!(program.arena.expr_kind(expression), crate::syntax::arena::ArenaExprKind::Field { .. } | crate::syntax::arena::ArenaExprKind::Index { .. } | crate::syntax::arena::ArenaExprKind::Slice { .. } | crate::syntax::arena::ArenaExprKind::Record(_)).then(|| self.type_constraints.sealed_operation_at(self.constraint_scope_at(effect_declaration, program.arena.expr_span(expression)), program.arena.expr_span(expression))).flatten()
            });
            if let Some(operation) = operation {
                match self.type_constraints.generalized_operation_ordinal(operation, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { operation_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(program.arena.expr_span(expression), &format!("sealed operation has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
            let span = program.arena.expr_span(expression);
            if let Some(method) = self.type_constraints.source_method_family(
                self.constraint_scope_at(effect_declaration, span), span,
            ) {
                match self.type_constraints.generalized_method_ordinal(method, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { method_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(span, &format!("method family has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
        }
        let mut index_store_sites = BTreeMap::new();
        for &expression in pending.generalized_body_types()?.keys() {
            let span = program.arena.expr_span(expression);
            let scope = self.constraint_scope_at(effect_declaration, span);
            if let Some(operation) = self.type_constraints.index_store_operation_at(scope, span) {
                match self.type_constraints.generalized_operation_ordinal(operation, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { index_store_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(span, &format!("index store has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
        }
        let mut store_value_sites = BTreeMap::new();
        for &expression in pending.generalized_body_types()?.keys() {
            let span = program.arena.expr_span(expression);
            let scope = self.constraint_scope_at(effect_declaration, span);
            if let Some(operation) = self.type_constraints.store_value_operation_at(scope, span) {
                match self.type_constraints.generalized_operation_ordinal(operation, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { store_value_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(span, &format!("storage assignment has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
        }
        let mut compound_sites = BTreeMap::new();
        for (&expression, &site) in &self.compound_assignment_operations {
            if !pending.generalized_body_types()?.contains_key(&expression) { continue; }
            if let Some(operation) = self.type_constraints.sealed_operation_at(self.constraint_scope_at(effect_declaration, site), site) {
                match self.type_constraints.generalized_operation_ordinal(operation, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { compound_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(site, &format!("sealed operation has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
        }
        let mut wrapper_sites = BTreeMap::new();
        for &expression in pending.generalized_body_types()?.keys() {
            let checked = program.arena.expr(expression);
            let span = match checked.kind {
                crate::syntax::arena::ArenaExprKind::Binary { op: crate::syntax::node::BinaryOp::ResultFallback, left, right } => Span::new(checked.span.source_id, program.arena.expr_span(left).start(), program.arena.expr_span(right).end()),
                _ => checked.span,
            };
            if let Some(wrapper) = self.type_constraints.wrapper_at(self.constraint_scope_at(effect_declaration, span), span) {
                match self.type_constraints.generalized_wrapper_ordinal(wrapper, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(ordinal)) => { wrapper_sites.insert(expression, ordinal); }
                    Ok(None) => {}
                    Err(error) => {
                        self.error(span, &format!("wrapper operation has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                }
            }
        }
        let mut map_key_sites = BTreeMap::new();
        for &expression in pending.generalized_body_types()?.keys() {
            let span = program.arena.expr_span(expression);
            let scope = self.constraint_scope_at(effect_declaration, span);
            if let (Some(operation), Some(wrapper)) = (self.type_constraints.map_key_operation_at(scope, span), self.type_constraints.map_key_wrapper_at(scope, span)) {
                let operation = self.type_constraints.generalized_operation_ordinal(operation, effect_declaration, &callable, pending.generalized_scope()?);
                let wrapper = self.type_constraints.generalized_wrapper_ordinal(wrapper, effect_declaration, &callable, pending.generalized_scope()?);
                match (operation, wrapper) {
                    (Ok(Some(operation)), Ok(Some(wrapper))) => { map_key_sites.insert(span, (expression, operation, wrapper)); }
                    (Ok(None), Ok(None)) | (Ok(Some(_)), Ok(None)) => {}
                    _ => { self.error(span, "map key validation has no checked scope", DiagnosticCode::CheckLocalInference); return None; }
                }
            }
        }
        let mut proc_return_sites = BTreeMap::new();
        for (&span, sites) in self.proc_return_sites.get(&effect_declaration).into_iter().flatten() {
            let mut representative = None;
            for site in sites {
                let application = match self.type_constraints.generalized_application_ordinal(site.application, effect_declaration, &callable, pending.generalized_scope()?) {
                    Ok(Some(application)) => application,
                    Ok(None) => continue,
                    Err(error) => {
                        self.error(span, &format!("proc return application has no checked scope: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return None;
                    }
                };
                let candidate = super::super::schemes::SchemeProcReturnSite { application, envelope: site.envelope };
                if representative.is_none_or(|previous: super::super::schemes::SchemeProcReturnSite| previous.application > application) { representative = Some(candidate); }
            }
            if let Some(representative) = representative { proc_return_sites.insert(span, representative); }
        }
        let scheme_body_facts = if !callable.is_quantified()
        {
            None
        } else {
            let constructor_instances = pending.generalized_constructor_instances()?.clone();
            let constructor_producers = pending.generalized_constructor_producers()?.clone();
            let noncompleting_expressions = pending.generalized_noncompleting_expressions()?.clone();
            match super::super::schemes::SchemeBodyFacts::new_scoped(
                Arc::clone(&scheme),
                pending.generalized_body_types()?.clone(),
                pending.generalized_tail_types()?.clone(),
                pending.generalized_guard_scopes()?.clone(),
                noncompleting_expressions,
            ).and_then(|facts| facts.with_constructor_producers(constructor_producers)).and_then(|facts| facts.with_constructor_instances(constructor_instances)).and_then(|facts| facts.with_proc_return_sites(proc_return_sites)).and_then(|facts| facts.with_operation_sites(operation_sites)).and_then(|facts| facts.with_compound_sites(compound_sites)).and_then(|facts| facts.with_index_store_sites(index_store_sites)).and_then(|facts| facts.with_store_value_sites(store_value_sites)).and_then(|facts| facts.with_method_sites(method_sites)).and_then(|facts| facts.with_wrapper_sites(wrapper_sites)).and_then(|facts| facts.with_map_key_sites(map_key_sites)) {
                Ok(facts) => Some(facts.with_registered_calls(pending.generalized_registered_calls()?.clone()).with_read_bindings(pending.generalized_read_bindings()?.clone())),
                Err(_) => {
                    let message = "generic function body has a type outside its checked scheme";
                    self.error(
                        program.arena.span(program.arena.block(def.body).span),
                        message,
                        DiagnosticCode::CheckLocalInference,
                    );
                    return None;
                }
            }
        };
        let signature = super::FunctionSig {
            effect_declaration: pending.effect_declaration,
            is_alias: pending.is_alias,
            definition: pending.definition,
            definition_target: pending.definition_target,
            scheme,
        };
        Some(PreparedCheckedFunction {
            definition: def_id, declaration, kind: pending.kind, exported: pending.exported,
            signature, body_facts: scheme_body_facts,
        })
    }

    fn publish_checked_function(&mut self, program: &ArenaProgram, prepared: PreparedCheckedFunction) {
        self.declaration_inference.mark_checked(prepared.declaration, prepared.signature.clone())
            .expect("a prepared function signature is published once");
        self.publish_function_declaration(program, prepared.definition, match prepared.kind {
            crate::sema::types::CallableKind::Pure => CheckedFunctionKind::Pure,
            crate::sema::types::CallableKind::Proc => CheckedFunctionKind::Proc,
            crate::sema::types::CallableKind::Stream => CheckedFunctionKind::Stream,
        }, prepared.exported, Some(&prepared.signature), prepared.body_facts);
    }

    pub(super) fn finalize_function_declarations(
        &mut self,
        program: &ArenaProgram,
        facts: &std::collections::BTreeMap<super::EffectDeclarationId, super::FunctionEffectFact>,
    ) {
        let declarations = self
            .declaration_inference
            .pending_entries()
            .filter_map(|(_, pending)| {
                let target = pending.definition_target()?;
                Some((target.definition, pending.effect_declaration()))
            })
            .collect::<Vec<_>>();
        for &(definition, _) in &declarations {
            self.generalize_pending_function(program, definition);
        }
        if let Err((owner, _)) = self.normalize_stream_origin_applications() {
            self.report_stream_origin_boundary(owner.body);
            let definitions = declarations.iter().filter_map(|&(definition, declaration)| {
                (declaration == Some(owner)).then_some(definition)
            }).collect::<Vec<_>>();
            self.reject_recursive_component(program, &definitions);
        }
        let components = std::mem::take(&mut self.recursive_function_components);
        let recursive_definitions = components.iter().flatten().copied().collect::<std::collections::BTreeSet<_>>();
        for definitions in components {
            if self.recursive_component_has_errors(program, &definitions) {
                self.reject_recursive_component(program, &definitions);
                continue;
            }
            let mut prepared = Vec::new();
            for &definition in &definitions {
                let def = program.arena.function_def(definition);
                let owner = self.effect_declaration_id(program, def.body);
                let Some(member) = self.prepare_checked_function_sig_arena(program, definition, facts.get(&owner)) else {
                    break;
                };
                prepared.push(member);
            }
            if prepared.len() != definitions.len() {
                self.reject_recursive_component(program, &definitions);
                continue;
            }
            for member in prepared { self.publish_checked_function(program, member); }
        }
        for (def_id, effect_declaration) in declarations {
            if recursive_definitions.contains(&def_id) { continue; }
            let effect_fact = effect_declaration.and_then(|id| facts.get(&id));
            if let Some(prepared) = self.prepare_checked_function_sig_arena(program, def_id, effect_fact) {
                self.publish_checked_function(program, prepared);
            }
        }
    }

    pub(super) fn finalize_user_module_functions(
        &self,
        program: &ArenaProgram,
        module: &ArenaUserModule,
        signature: &mut UserModuleSig,
    ) {
        for functions in [&mut signature.pures, &mut signature.procs, &mut signature.streams] {
            functions.retain(|_, function| {
                let Some(target) = function.definition_target() else { return true; };
                let def = program.arena.function_def(target.definition);
                let declaration = FunctionDeclarationId::new(super::EffectDeclarationId {
                    namespace: target.namespace, body: program.arena.span(program.arena.block(def.body).span),
                });
                self.declaration_inference.pending(declaration).is_none()
            });
        }
        for statement in program.arena.stmt_ids(module.statements) {
            let ArenaStmtKind::Export(inner) = program.arena.stmt_kind(statement) else {
                continue;
            };
            let (def_id, kind) = match program.arena.stmt_kind(inner) {
                ArenaStmtKind::ProcDef(def_id) => (def_id, CheckedFunctionKind::Proc),
                ArenaStmtKind::PureDef(def_id) => (def_id, CheckedFunctionKind::Pure),
                ArenaStmtKind::StreamDef(def_id) => (def_id, CheckedFunctionKind::Stream),
                _ => continue,
            };
            let def = program.arena.function_def(def_id);
            let declaration = FunctionDeclarationId::new(self.effect_declaration_id(program, def.body));
            let Some(function) = self.declaration_inference.checked(declaration).cloned() else {
                if self.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                    signature.values.insert(def.name, Type::Invalid);
                }
                continue;
            };
            match kind {
                CheckedFunctionKind::Proc => { signature.procs.insert(def.name, function); }
                CheckedFunctionKind::Pure => { signature.pures.insert(def.name, function); }
                CheckedFunctionKind::Stream => { signature.streams.insert(def.name, function); }
                CheckedFunctionKind::CliMain => unreachable!(),
            }
        }
    }

    pub(super) fn finalize_user_module_values(
        &mut self,
        program: &ArenaProgram,
        module: &ArenaUserModule,
        signature: &mut UserModuleSig,
    ) {
        let mut reported = self
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference))
            .flat_map(|diagnostic| diagnostic.labels.iter().map(|label| label.span))
            .collect::<std::collections::BTreeSet<_>>();
        for statement in program.arena.stmt_ids(module.statements) {
            let ArenaStmtKind::Export(inner) = program.arena.stmt_kind(statement) else {
                continue;
            };
            let inner = program.arena.stmt(inner);
            let (ArenaStmtKind::Let { target, .. } | ArenaStmtKind::Const { target, .. }) = inner.kind else {
                continue;
            };
            let Some(name) = binding_target_simple_name_arena(program, target) else {
                continue;
            };
            if let Some(ty) = signature.values.get_mut(&name) {
                super::local_inference::finalize_type(
                    &self.type_constraints,
                    ty,
                    inner.span,
                    &mut reported,
                    &mut self.diagnostics,
                );
            }
        }
    }

    /// Resolve exported type headers before the entry selects its argument domain.
    pub(super) fn module_type_headers(
        view: &CheckBundleView<'_>,
        options: super::CheckOptions,
        type_program: Arc<ArenaProgram>,
    ) -> Arc<FxHashMap<String, UserModuleSig>> {
        let program = view.program();
        let record_constructors = RecordConstructors::collect_declarations_bundle(view);
        let mut headers = Arc::new(FxHashMap::default());
        for module in view.modules() {
            let mut checker = Self::new(options);
            checker.current_namespace = Some(module.name);
            checker.user_modules = Arc::clone(&headers);
            checker.record_constructors = record_constructors.detached();
            let statements = program.module_statements(module).collect::<Vec<_>>();
            checker.collect_type_imports_arena(program, statements.iter().copied());
            let mut exported = Vec::new();
            for &statement in &statements {
                let stmt = program.arena.stmt(statement);
                let (kind, span, is_exported) = match stmt.kind {
                    ArenaStmtKind::Export(inner) => {
                        let inner = program.arena.stmt(inner);
                        (inner.kind, inner.span, true)
                    }
                    kind => (kind, stmt.span, false),
                };
                let ArenaStmtKind::TypeDef(id) = kind else {
                    continue;
                };
                let def = program.arena.type_def(id);
                checker.type_defs.insert(
                    def.name,
                    type_def_body_arena(type_program.clone(), id, Some(module.name)),
                );
                if is_exported {
                    exported.push((id, def.name, span));
                }
            }
            let mut header = UserModuleSig::new(module.name);
            for (id, name, span) in exported {
                let def = program.arena.type_def(id);
                header.types.insert(
                    name,
                    type_def_body_arena(type_program.clone(), id, Some(module.name)),
                );
                if def.type_parameters.is_empty() {
                    header.resolved_types.insert(name, checker.type_from_name(name, span));
                }
            }
            drop(checker);
            Arc::make_mut(&mut headers).insert(module.key.clone(), header);
        }
        headers
    }

    pub(super) fn collect_type_imports_arena(
        &mut self,
        program: &ArenaProgram,
        statements: impl IntoIterator<Item = StmtId>,
    ) {
        for stmt_id in statements {
            let stmt = program.arena.stmt(stmt_id);
            let ArenaStmtKind::Use(use_id) = stmt.kind else {
                continue;
            };
            let use_stmt = program.arena.use_stmt(use_id);
            if let Some(key) = use_stmt.resolved.as_deref() {
                let namespace = use_stmt
                    .alias
                    .or_else(|| program.arena.names(use_stmt.path).last());
                self.import_user_module_types(key, namespace, stmt.span, true);
            }
        }
    }

    fn check_test_declaration_names_arena(
        &mut self,
        program: &ArenaProgram,
        statements: &[StmtId],
        module: bool,
    ) {
        let mut tests = FxHashSet::default();
        for &statement in statements {
            let (kind, span) = exported_stmt_kind_arena(program, statement);
            if let ArenaStmtKind::ProcDef(id) = kind {
                let def = program.arena.function_def(id);
                if def.test_declaration && !tests.insert(def.name) && module {
                    self.error(
                        span,
                        "duplicate module test name",
                        DiagnosticCode::CheckDuplicateName,
                    );
                }
            }
        }
        for &statement in statements {
            let (kind, span) = exported_stmt_kind_arena(program, statement);
            let mut names = Vec::new();
            match kind {
                ArenaStmtKind::Let { target, .. } | ArenaStmtKind::Var { target, .. } => {
                    append_binding_target_names_arena(program, target, &mut names);
                }
                ArenaStmtKind::Use(id) => {
                    let declaration = program.arena.use_stmt(id);
                    names.extend(
                        declaration
                            .alias
                            .or_else(|| program.arena.names(declaration.path).last()),
                    );
                }
                ArenaStmtKind::ProcDef(id)
                | ArenaStmtKind::PureDef(id)
                | ArenaStmtKind::StreamDef(id) => {
                    if module {
                        let definition = program.arena.function_def(id);
                        if !definition.test_declaration {
                            names.push(definition.name);
                        }
                    }
                }
                ArenaStmtKind::TypeDef(id) => {
                    if module {
                        names.push(program.arena.type_def(id).name);
                    }
                }
                ArenaStmtKind::ErrorDef(id) => {
                    if module {
                        names.push(program.arena.error_def(id).name);
                    }
                }
                ArenaStmtKind::Const { .. }
                | ArenaStmtKind::Export(_)
                | ArenaStmtKind::Assign { .. }
                | ArenaStmtKind::CliMain(_)
                | ArenaStmtKind::SignalHook(_)
                | ArenaStmtKind::Return(_)
                | ArenaStmtKind::Yield(_)
                | ArenaStmtKind::YieldDelegate(_)
                | ArenaStmtKind::Defer(_, _)
                | ArenaStmtKind::If { .. }
                | ArenaStmtKind::While { .. }
                | ArenaStmtKind::For { .. }
                | ArenaStmtKind::Loop { .. }
                | ArenaStmtKind::Guard { .. }
                | ArenaStmtKind::Sugar { .. }
                | ArenaStmtKind::Assert { .. }
                | ArenaStmtKind::Break { .. }
                | ArenaStmtKind::Continue
                | ArenaStmtKind::Exit(_)
                | ArenaStmtKind::Match { .. }
                | ArenaStmtKind::Command(_)
                | ArenaStmtKind::TailBareIdent(_)
                | ArenaStmtKind::Expr(_) => {}
            }
            if names.iter().any(|name| tests.contains(name)) {
                self.error(
                    span,
                    "name conflicts with a test declaration",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
        }
    }

    fn report_builtin_type_name(&mut self, span: Span, name: Name, message: &str) {
        self.error_with_note(
            span,
            message,
            DiagnosticCode::CheckDuplicateName,
            format!("XSH already defines a type `{name}` in every file; choose another name for this one"),
        );
    }

    pub(super) fn collect_definitions_arena(
        &mut self,
        program: &ArenaProgram,
        type_program: Arc<ArenaProgram>,
        source: &str,
        statements: impl IntoIterator<Item = StmtId>,
    ) {
        let stmt_ids: Vec<StmtId> = statements.into_iter().collect();
        self.check_test_declaration_names_arena(program, &stmt_ids, false);
        let mut names = FxHashSet::default();
        let mut pending_variants = Vec::new();
        for stmt_id in &stmt_ids {
            let (kind, span) = exported_stmt_kind_arena(program, *stmt_id);
            match kind {
                ArenaStmtKind::TypeDef(def_id) => {
                    let def = program.arena.type_def(def_id);
                    if is_builtin_type_name(&def.name.as_str()) {
                        self.report_builtin_type_name(
                            span,
                            def.name,
                            &format!("type name `{}` conflicts with a built-in type", def.name),
                        );
                    }
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if self.type_defs.contains_key(&def.name) {
                        self.error(
                            span,
                            "type name conflicts with an imported type",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate top-level name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    self.check_enum_constructor_names(program, def, &mut names);
                    let body =
                        type_def_body_arena(type_program.clone(), def_id, self.current_namespace);
                    if let TypeDefBody::TagUnion(variants) = &body {
                        pending_variants.extend_from_slice(variants);
                    }
                    self.type_defs.insert(def.name, body);
                }
                ArenaStmtKind::ErrorDef(def_id) => {
                    let def = program.arena.error_def(def_id);
                    if is_builtin_or_standard_record_type_name(def.name.as_str()) {
                        self.report_builtin_type_name(
                            span,
                            def.name,
                            "error family name conflicts with a built-in type",
                        );
                    }
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate top-level name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    self.register_error_family_arena(program, source, def_id);
                }
                ArenaStmtKind::ProcDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if CoreCommand::from_name(&def.name.as_str()).is_some() {
                        self.error(
                            span,
                            "proc name conflicts with a core command",
                            DiagnosticCode::CheckCoreCommandShadow,
                        );
                    }
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate top-level name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                ArenaStmtKind::PureDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate top-level name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                ArenaStmtKind::StreamDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate top-level name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                _ => {}
            }
        }
        for variant in pending_variants {
            let field_types = variant
                .fields
                .iter()
                .map(|field| self.type_from_ann(field))
                .collect();
            self.tag_variants.insert(
                variant.name,
                TagVariantInfo {
                    type_name: variant.type_name,
                    field_count: variant.fields.len(),
                    field_types,
                },
            );
        }
        self.collect_function_signatures(program, source, &stmt_ids);
    }

    fn collect_function_signatures(
        &mut self,
        program: &ArenaProgram,
        source: &str,
        stmt_ids: &[StmtId],
    ) {
        for &stmt_id in stmt_ids {
            let (kind, _) = exported_stmt_kind_arena(program, stmt_id);
            match kind {
                ArenaStmtKind::ProcDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    let sig = self.function_sig_arena(
                        program,
                        source,
                        def_id,
                        CheckedFunctionKind::Proc,
                        statement_is_exported_arena(program, stmt_id),
                    );
                    if !def.test_declaration {
                        self.procs.insert(def.name, sig);
                    }
                }
                ArenaStmtKind::PureDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    let sig = self.function_sig_arena(
                        program,
                        source,
                        def_id,
                        CheckedFunctionKind::Pure,
                        statement_is_exported_arena(program, stmt_id),
                    );
                    self.pures.insert(def.name, sig);
                }
                ArenaStmtKind::StreamDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    let sig = self.function_sig_arena(
                        program,
                        source,
                        def_id,
                        CheckedFunctionKind::Stream,
                        statement_is_exported_arena(program, stmt_id),
                    );
                    self.streams.insert(def.name, sig);
                }
                _ => {}
            }
        }
    }

    fn check_enum_constructor_names(
        &mut self,
        program: &ArenaProgram,
        def: &ArenaTypeDef,
        names: &mut FxHashSet<Name>,
    ) {
        let ArenaTypeDefBody::TagUnion(variants) = def.body else {
            return;
        };
        for variant in program.arena.tag_variants(variants) {
            let span = program.arena.span(variant.span);
            self.check_standard_module_shadow(&variant.name.as_str(), span);
            if !names.insert(variant.name)
                || (self.current_namespace.is_none()
                    && self.tag_variants.contains_key(&variant.name))
            {
                self.error(
                    span,
                    "duplicate enum constructor name",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            if is_builtin_or_standard_record_type_name(variant.name.as_str()) {
                self.report_builtin_type_name(
                    span,
                    variant.name,
                    "enum constructor conflicts with a built-in type",
                );
            }
        }
    }

    pub(super) fn check_user_module_arena(
        &mut self,
        view: &CheckBundleView<'_>,
        record: &super::module_record::ModuleRecord,
        type_program: Arc<ArenaProgram>,
        source: &str,
        module: &ArenaUserModule,
    ) -> UserModuleSig {
        #[cfg(test)]
        USER_MODULE_CHECKS.with(|checks| checks.set(checks.get() + 1));
        let program = view.program;
        self.current_namespace = Some(module.name);
        self.module_depth += 1;

        let stmt_ids = record.statements();
        self.check_test_declaration_names_arena(program, stmt_ids, true);
        if !module.internal {
            self.check_public_docs(program, module.statements, stmt_ids);
            self.check_public_result_types(program, stmt_ids);
        }
        for &statement in stmt_ids {
            if matches!(
                program.arena.stmt_kind(statement),
                ArenaStmtKind::CliMain(_)
            ) {
                self.error(program.arena.stmt_span(statement), IMPORTED_CLI_MAIN, DiagnosticCode::CheckCliEntry);
            }
        }
        self.collect_type_imports_arena(program, stmt_ids.iter().copied());
        let mut names = FxHashSet::default();
        for &stmt_id in stmt_ids {
            let (kind, span) = exported_stmt_kind_arena(program, stmt_id);
            match kind {
                ArenaStmtKind::TypeDef(def_id) => {
                    let def = program.arena.type_def(def_id);
                    if is_builtin_type_name(&def.name.as_str()) {
                        self.report_builtin_type_name(
                            span,
                            def.name,
                            &format!("type name `{}` conflicts with a built-in type", def.name),
                        );
                    }
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if self.type_defs.contains_key(&def.name) || !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate module type name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    self.check_enum_constructor_names(program, def, &mut names);
                    self.type_defs.insert(
                        def.name,
                        type_def_body_arena(type_program.clone(), def_id, self.current_namespace),
                    );
                }
                ArenaStmtKind::ErrorDef(def_id) => {
                    let def = program.arena.error_def(def_id);
                    if is_builtin_or_standard_record_type_name(def.name.as_str()) {
                        self.report_builtin_type_name(
                            span,
                            def.name,
                            "error family name conflicts with a built-in type",
                        );
                    }
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate module type name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    self.register_error_family_arena(program, source, def_id);
                }
                ArenaStmtKind::ProcDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate module name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                ArenaStmtKind::PureDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate module name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                ArenaStmtKind::StreamDef(def_id) => {
                    let def = program.arena.function_def(def_id);
                    self.check_standard_module_shadow(&def.name.as_str(), span);
                    if !names.insert(def.name) {
                        self.error(
                            span,
                            "duplicate module name",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                }
                _ => {}
            }
        }
        self.collect_function_signatures(program, source, stmt_ids);

        // Inferred bodies need constructor signatures before any statement
        // bodies are checked, just as root declarations do.
        for &stmt_id in stmt_ids {
            if let ArenaStmtKind::TypeDef(def_id) = exported_stmt_kind_arena(program, stmt_id).0 {
                let def = program.arena.type_def(def_id);
                if matches!(def.body, ArenaTypeDefBody::TagUnion(_)) {
                    self.check_type_def_arena(
                        program,
                        source,
                        def_id,
                        program.arena.stmt_span(stmt_id),
                    );
                }
            }
        }
        self.infer_default_parameter_types(program, source, stmt_ids);
        self.infer_local_pure_returns(view, source, stmt_ids);
        self.infer_default_parameter_types(program, source, stmt_ids);
        let mut exports = UserModuleSig::new(module.name);
        for &stmt_id in stmt_ids {
            crate::runtime::process::preparation_checkpoint();
            let stmt = program.arena.stmt(stmt_id);
            if let ArenaStmtKind::SignalHook(hook_id) = stmt.kind {
                let hook = program.arena.signal_hook(hook_id).clone();
                self.check_signal_hook_arena(program, source, &hook, stmt.span);
                continue;
            }
            match &stmt.kind {
                ArenaStmtKind::Export(inner_id) => {
                    let previous_exported = self.current_exported;
                    self.current_exported = true;
                    let inner = program.arena.stmt(*inner_id);
                    match inner.kind {
                        ArenaStmtKind::Let {
                            target,
                            ty,
                            initializer,
                        }
                        | ArenaStmtKind::Const {
                            target,
                            ty,
                            initializer,
                        } => {
                            if matches!(
                                program.arena.binding_target(target).kind,
                                ArenaBindingTargetKind::Record { .. }
                            ) {
                                self.error(
                                    inner.span,
                                    "destructured exports are not supported",
                                    DiagnosticCode::CheckExportDestructure,
                                );
                            }
                            self.check_binding_arena(
                                program,
                                source,
                                target,
                                ty,
                                initializer,
                                false,
                                inner.span,
                            );
                            if let Some(name) = binding_target_simple_name_arena(program, target)
                                && let Some(binding) = self.lookup(name)
                            {
                                if let Some(alias) = &binding.callable_alias {
                                    match alias.kind {
                                        CallableKind::Pure => { exports.pures.insert(name, alias.signature.clone()); }
                                        CallableKind::Proc => { exports.procs.insert(name, alias.signature.clone()); }
                                        CallableKind::Stream => { exports.streams.insert(name, alias.signature.clone()); }
                                    }
                                } else {
                                    let annotation = ty;
                                    let ty = binding.ty.clone();
                                    let checked = binding.schemas.expectation.clone();
                                    if ty.contains_typed_callable() {
                                        let alternatives = if annotation.is_none()
                                            && let ArenaExprOrRun::Expr(expression) = initializer
                                        {
                                            self.export_schemas_at(program.arena.expr_span(expression))
                                        } else { &[] };
                                        let schemas = if alternatives.is_empty() { vec![checked] }
                                            else { alternatives.iter().cloned().map(Some).collect() };
                                        for schema in schemas {
                                            for (path, contract) in self.value_export_contracts(program, module.name, name, annotation, schema, &ty) {
                                                let contracts = exports.value_contracts.entry(path).or_default();
                                                if !contracts.iter().any(|existing| existing.same_requirement(&contract)) {
                                                    contracts.push(contract);
                                                }
                                            }
                                        }
                                        // Materialized inferred fields still carry their actual
                                        // declaration's schema identity, not a structural guess.
                                        if annotation.is_none()
                                            && let ArenaExprOrRun::Expr(expression) = initializer
                                            && let Type::Record(fields) = &ty
                                        {
                                            for (field, value, alias) in self.inferred_export_record_callables(program, expression) {
                                                if let Some(field_type @ Type::Callable(_)) = fields.get(&field)
                                                    && self.expr_types.get_expr(program, value) == Some(field_type)
                                                {
                                                    use crate::sema::constants::SchemaComponent::Field;
                                                    exports.value_contracts.insert(
                                                        vec![Field(name), Field(field)],
                                                        vec![self.scheme_value_contract(program, &alias.signature)],
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    exports.values.insert(name, ty);
                                }
                            }
                        }
                        ArenaStmtKind::ProcDef(def_id) => {
                            let def = program.arena.function_def(def_id).clone();
                            self.check_function_arena(program, source, &def, false);
                        }
                        ArenaStmtKind::PureDef(def_id) => {
                            let def = program.arena.function_def(def_id).clone();
                            self.check_function_arena(program, source, &def, true);
                        }
                        ArenaStmtKind::StreamDef(def_id) => {
                            let def = program.arena.function_def(def_id).clone();
                            self.check_stream_function_arena(program, source, &def);
                        }
                        ArenaStmtKind::TypeDef(def_id) => {
                            let def = program.arena.type_def(def_id);
                            self.check_type_def_arena(program, source, def_id, inner.span);
                            exports.types.insert(
                                def.name,
                                type_def_body_arena(
                                    type_program.clone(),
                                    def_id,
                                    self.current_namespace,
                                ),
                            );
                            if def.type_parameters.is_empty() {
                                exports
                                    .resolved_types
                                    .insert(def.name, self.type_from_name(def.name, inner.span));
                            }
                            if let ArenaTypeDefBody::TagUnion(variants) = def.body {
                                for variant in program.arena.tag_variants(variants) {
                                    if let Some(info) =
                                        self.tag_variants.get(&variant.name).cloned()
                                    {
                                        exports.tag_variants.insert(variant.name, info);
                                    }
                                }
                            }
                        }
                        ArenaStmtKind::ErrorDef(def_id) => {
                            self.check_error_def_arena(program, source, def_id);
                            let def = program.arena.error_def(def_id);
                            if let Some(family) = self.error_families.get(&def.name).cloned() {
                                exports.error_families.insert(def.name, family);
                            }
                        }
                        ArenaStmtKind::SignalHook(hook_id) => {
                            let hook = program.arena.signal_hook(hook_id).clone();
                            self.check_signal_hook_arena(program, source, &hook, inner.span);
                        }
                        ArenaStmtKind::Use(_)
                        | ArenaStmtKind::Export(_)
                        | ArenaStmtKind::Var { .. }
                        | ArenaStmtKind::Assign { .. }
                        | ArenaStmtKind::CliMain(_)
                        | ArenaStmtKind::Return(_)
                        | ArenaStmtKind::Yield(_)
                        | ArenaStmtKind::YieldDelegate(_)
                        | ArenaStmtKind::Defer(_, _)
                        | ArenaStmtKind::If { .. }
                        | ArenaStmtKind::While { .. }
                        | ArenaStmtKind::For { .. }
                        | ArenaStmtKind::Loop { .. }
                        | ArenaStmtKind::Guard { .. }
                        | ArenaStmtKind::Sugar { .. }
                        | ArenaStmtKind::Assert { .. }
                        | ArenaStmtKind::Break { .. }
                        | ArenaStmtKind::Continue
                        | ArenaStmtKind::Exit(_)
                        | ArenaStmtKind::Match { .. }
                        | ArenaStmtKind::Command(_)
                        | ArenaStmtKind::TailBareIdent(_)
                        | ArenaStmtKind::Expr(_) => {}
                    }
                    self.current_exported = previous_exported;
                }
                ArenaStmtKind::Use(use_id) => {
                    let use_stmt = program.arena.use_stmt(*use_id);
                    self.check_use_arena(
                        program,
                        use_stmt.path,
                        use_stmt.alias,
                        use_stmt.resolved.as_deref(),
                        use_stmt.searched_candidates.as_deref(),
                        stmt.span,
                    );
                }
                ArenaStmtKind::Let {
                    target,
                    ty,
                    initializer,
                }
                | ArenaStmtKind::Const {
                    target,
                    ty,
                    initializer,
                } => self.check_binding_arena(
                    program,
                    source,
                    *target,
                    *ty,
                    *initializer,
                    false,
                    stmt.span,
                ),
                ArenaStmtKind::TypeDef(def_id) => {
                    self.check_type_def_arena(program, source, *def_id, stmt.span);
                }
                ArenaStmtKind::ErrorDef(def_id) => {
                    self.check_error_def_arena(program, source, *def_id);
                }
                ArenaStmtKind::ProcDef(def_id) => {
                    let def = program.arena.function_def(*def_id).clone();
                    self.check_function_arena(program, source, &def, false);
                }
                ArenaStmtKind::PureDef(def_id) => {
                    let def = program.arena.function_def(*def_id).clone();
                    self.check_function_arena(program, source, &def, true);
                }
                ArenaStmtKind::StreamDef(def_id) => {
                    let def = program.arena.function_def(*def_id).clone();
                    self.check_stream_function_arena(program, source, &def);
                }
                ArenaStmtKind::SignalHook(_) => {
                    unreachable!("signal hooks are handled before module declaration dispatch")
                }
                ArenaStmtKind::Var { .. }
                | ArenaStmtKind::Assign { .. }
                | ArenaStmtKind::CliMain(_)
                | ArenaStmtKind::Return(_)
                | ArenaStmtKind::Yield(_)
                | ArenaStmtKind::YieldDelegate(_)
                | ArenaStmtKind::Defer(_, _)
                | ArenaStmtKind::If { .. }
                | ArenaStmtKind::While { .. }
                | ArenaStmtKind::For { .. }
                | ArenaStmtKind::Loop { .. }
                | ArenaStmtKind::Guard { .. }
                | ArenaStmtKind::Sugar { .. }
                | ArenaStmtKind::Assert { .. }
                | ArenaStmtKind::Break { .. }
                | ArenaStmtKind::Continue
                | ArenaStmtKind::Exit(_)
                | ArenaStmtKind::Match { .. }
                | ArenaStmtKind::Command(_)
                | ArenaStmtKind::TailBareIdent(_)
                | ArenaStmtKind::Expr(_) => self.error(
                    stmt.span,
                    "imported modules cannot run top-level mutation or commands",
                    DiagnosticCode::CheckModuleTopLevel,
                ),
            }
        }

        exports
    }

    pub(super) fn function_sig_arena(
        &mut self,
        program: &ArenaProgram,
        _source: &str,
        def_id: FunctionDefId,
        kind: CheckedFunctionKind,
        exported: bool,
    ) -> FunctionDeclarationId {
        let def = program.arena.function_def(def_id);
        let effect_declaration = self.effect_declaration_id(program, def.body);
        let declaration = FunctionDeclarationId::new(effect_declaration);
        if matches!(kind, CheckedFunctionKind::Pure | CheckedFunctionKind::Proc | CheckedFunctionKind::Stream) {
            for parameter in program.arena.params(def.params) {
                let span = program.arena.span(parameter.span);
                if parameter.annotation.is_none()
                    && parameter.default.is_none()
                    && !self.parameter_types.contains_key(&span)
                {
                    let ty = self.type_constraints.fresh_at_level(span, 1);
                    let ty = if parameter.rest { Type::List(Box::new(ty)) } else { ty };
                    self.parameter_types.insert(span, ty);
                }
            }
        }
        if def.return_ty_defaulted && kind == CheckedFunctionKind::Stream {
            let body = program.arena.span(program.arena.block(def.body).span);
            if !self.function_return_types.contains_key(&body) {
                let item = self.type_constraints.fresh_at_level(body, 1);
                self.function_return_types.insert(body, Type::Stream(Box::new(item)));
            }
        }
        let signature = PendingFunctionSig {
            kind: match kind {
                CheckedFunctionKind::Pure => crate::sema::types::CallableKind::Pure,
                CheckedFunctionKind::Proc => crate::sema::types::CallableKind::Proc,
                CheckedFunctionKind::Stream => crate::sema::types::CallableKind::Stream,
                CheckedFunctionKind::CliMain => unreachable!(),
            },
            exported,
            effect_declaration: Some(effect_declaration),
            is_alias: false,
            definition: Some(program.arena.span(program.arena.block(def.body).span)),
            definition_target: Some(super::CheckedFunctionTarget {
                definition: def_id,
                namespace: self.current_namespace,
                name: def.name,
            }),
            solver_level: 1,
            constructor_instances: BTreeMap::new(),
            return_authority: if def.return_ty_defaulted {
                TypeAuthority::Inferred
            } else {
                TypeAuthority::Explicit
            },
            body_checked: false,
            callable: PendingCallable::Provisional(PendingCallableShape {
                params: program
                    .arena
                    .params(def.params)
                    .iter()
                    .map(|param| PendingFunctionParamSig {
                        signature: FunctionParamSig {
                            name: param.name,
                            ty: self
                                .checked_parameter_type(program, param)
                                .unwrap_or_else(|| {
                                    param.annotation.map_or(Type::Unknown, |annotation| {
                                        self.type_from_arena(program, annotation)
                                    })
                                }),
                            schema_expectation: declared_parameter_schema(&self.record_constructors, &program.arena, param, self.current_namespace),
                            defaulted: param.default.is_some(),
                            rest: param.rest,
                        },
                        authority: if param.annotation.is_some() {
                            TypeAuthority::Explicit
                        } else if param.default.is_some()
                            && self.checked_parameter_type(program, param).is_some()
                        {
                            TypeAuthority::Default
                        } else {
                            TypeAuthority::Inferred
                        },
                    })
                    .collect(),
                return_ty: if def.return_ty_defaulted && kind == CheckedFunctionKind::Stream {
                    self.function_return_types[&effect_declaration.body].clone()
                } else if def.return_ty_defaulted && kind == CheckedFunctionKind::Pure {
                    Type::Unknown
                } else if def.return_ty_defaulted
                    && kind == CheckedFunctionKind::Proc
                    && super::infer_return::proc_may_return_value(program, def)
                {
                    Type::Result(Box::new(Type::Unknown), Box::new(Type::Error))
                } else {
                    self.type_from_arena(program, def.return_ty)
                },
                return_schema: declared_return_schema(&self.record_constructors, &program.arena, def, self.current_namespace),
                explicit_return: !def.return_ty_defaulted,
            }),
        };
        self.declaration_inference
            .insert_pending(declaration, signature);
        self.publish_function_declaration(program, def_id, kind, exported, None, None);
        declaration
    }

}


pub(crate) fn declared_parameter_schema(
    constructors: &RecordConstructors,
    arena: &crate::syntax::arena::AstArena,
    parameter: &crate::syntax::arena::ArenaParam,
    namespace: Option<Name>,
) -> Option<crate::sema::constants::SchemaExpectation> {
    parameter.annotation.and_then(|annotation| constructors.annotation_expectation(arena, annotation, namespace).ok())
}

pub(crate) fn declared_return_schema(
    constructors: &RecordConstructors,
    arena: &crate::syntax::arena::AstArena,
    definition: &crate::syntax::arena::ArenaFunctionDef,
    namespace: Option<Name>,
) -> Option<crate::sema::constants::SchemaExpectation> {
    (!definition.return_ty_defaulted).then(|| constructors.annotation_expectation(arena, definition.return_ty, namespace).ok()).flatten()
}

pub(super) fn callable_type_from_function_signature(
    sig: &FunctionSig,
) -> Option<super::CallableType> {
    let scheme = sig.scheme();
    if scheme.callable().is_quantified() {
        return None;
    }
    let params = scheme
        .params()
        .iter()
        .map(|parameter| {
            Some(super::CallableParamType {
                name: parameter.name,
                ty: parameter.ty.closed_ground_type()?,
                defaulted: parameter.defaulted,
                rest: parameter.rest,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(super::CallableType {
        params,
        return_ty: Box::new(scheme.return_type().closed_ground_type()?),
        effects: crate::sema::types::CallableEffects::from_contract(scheme.effects().contract().substitute(|_| Err(())).ok()?),
    })
}

fn qualify_imported_error_types(mut module: UserModuleSig, namespace: Name) -> UserModuleSig {
    let families = module
        .error_families
        .keys()
        .copied()
        .collect::<FxHashSet<_>>();
    if families.is_empty() {
        return module;
    }
    for ty in module.values.values_mut() {
        qualify_error_type(ty, namespace, &families);
    }
    for sig in module
        .procs
        .values_mut()
        .chain(module.pures.values_mut())
        .chain(module.streams.values_mut())
    {
        sig.scheme = Arc::new(sig.scheme.map_ground_types(|ty| {
            qualify_error_type(ty, namespace, &families);
        }));
    }
    module
}

fn qualify_error_type(ty: &mut Type, namespace: Name, families: &FxHashSet<Name>) {
    match ty {
        Type::ErrorFamily(family) | Type::ErrorVariant { family, .. }
            if families.contains(family) =>
        {
            *family = Name::dotted(namespace, *family);
        }
        Type::List(inner) | Type::Stream(inner) | Type::Optional(inner) | Type::Set(inner) => {
            qualify_error_type(inner, namespace, families)
        }
        Type::Map(left, right) | Type::Result(left, right) => {
            qualify_error_type(left, namespace, families);
            qualify_error_type(right, namespace, families);
        }
        Type::Record(fields) => {
            for field in Composite::make_mut(fields).values_mut() {
                qualify_error_type(field, namespace, families);
            }
        }
        Type::Validated(validated) => {
            validated.rewrite_base(|base| qualify_error_type(base, namespace, families))
        }
        _ => {}
    }
}

fn module_type_from_user_signature(module: &UserModuleSig, key: &str) -> Type {
    let mut exports = std::collections::BTreeMap::new();
    for (name, ty) in &module.values {
        exports.insert(
            *name,
            super::ModuleExportType::Value {
                ty: ty.clone(),
                optional: false,
            },
        );
    }
    for (kind, signatures) in [
        (crate::sema::types::CallableKind::Proc, &module.procs),
        (crate::sema::types::CallableKind::Pure, &module.pures),
        (crate::sema::types::CallableKind::Stream, &module.streams),
    ] {
        for (name, signature) in signatures {
            let export = if let Some(sig) = callable_type_from_function_signature(signature) {
                super::ModuleExportType::Callable { kind, sig, optional: false }
            } else if signature.scheme().callable().is_quantified()
            {
                super::ModuleExportType::GenericCallable { kind, optional: false }
            } else { continue };
            exports.insert(*name, export);
        }
    }
    Type::Module(Composite::new(crate::sema::types::ModuleType::exact(
        exports,
    ).with_origin(crate::sema::types::ModuleOrigin::Static(Name::intern(key)))))
}

impl Checker {
    pub(super) fn canonical_error_family(&self, family: Name) -> Name {
        self.error_family_identities.get(&family).copied().unwrap_or(family)
    }

    pub(super) fn import_user_module(
        &mut self,
        key: &str,
        alias: Option<Name>,
        path_last: Option<Name>,
        span: Span,
    ) {
        let Some(source_module) = self.user_modules.get(key) else {
            self.error(
                span,
                "unknown user module",
                DiagnosticCode::CheckUnknownModule,
            );
            return;
        };
        let mut module = source_module.clone();
        let Some(namespace) = alias.or(path_last) else {
            self.error(
                span,
                "empty module path",
                DiagnosticCode::CheckUnknownModule,
            );
            return;
        };
        let identities = Arc::clone(&source_module.identity_schemes);
        let identities = identities.get_or_init(|| {
            source_module.procs.values().chain(source_module.pures.values()).chain(source_module.streams.values())
                .filter_map(|signature| {
                    let mut identity = true;
                    let _ = signature.scheme.map_ground_types(|ty| {
                        if identity {
                            identity = crate::sema::scheme_callable::map_type_ids(ty, &mut |_| {
                                Err(crate::sema::scheme_callable::SchemeCallableError::ForeignOwner)
                            }).is_ok_and(|mapped| mapped == *ty);
                        }
                    });
                    identity.then(|| (Arc::as_ptr(&signature.scheme) as usize, Arc::clone(&signature.scheme)))
                }).collect()
        });
        let mut relationships = crate::sema::scheme_callable::SchemeCallableRebaser::new(Arc::clone(&self.scheme_callables));
        if let Err(error) = super::scheme_values::rebase::module_signature(&mut module, &mut relationships, identities) {
            self.error(span, &format!("module callable relationship is not owned: {error:?}"), crate::diagnostic::DiagnosticCode::CheckLocalInference);
            return;
        }
        let declaring_namespace = module.namespace;
        let module = qualify_imported_error_types(module, declaring_namespace);
        let source_module = &self.user_modules[key];
        let (cached_type, contains_callable) = source_module.module_type.get_or_init(|| {
            let qualified = qualify_imported_error_types(source_module.clone(), source_module.namespace);
            let ty = module_type_from_user_signature(&qualified, key);
            let contains_callable = ty.contains_scheme_callable();
            (ty, contains_callable)
        });
        let module_type = if *contains_callable {
            module_type_from_user_signature(&module, key)
        } else {
            cached_type.clone()
        };
        self.import_user_module_types(key, Some(namespace), span, false);
        self.static_module_names.entry(Name::intern(key)).or_insert(namespace);
        let mut binding = Binding::new(module_type, false);
        binding.static_namespace = true;
        self.define(namespace, binding, span);
        for (name, sig) in &module.procs {
            Arc::make_mut(&mut self.qualified_procs)
                .insert(QualifiedName::new(namespace, *name), sig.clone());
        }
        for (name, sig) in &module.pures {
            Arc::make_mut(&mut self.qualified_pures)
                .insert(QualifiedName::new(namespace, *name), sig.clone());
        }
        for (name, sig) in &module.streams {
            Arc::make_mut(&mut self.qualified_streams)
                .insert(QualifiedName::new(namespace, *name), sig.clone());
        }
    }

    pub(super) fn import_user_module_types(
        &mut self,
        key: &str,
        alias: Option<Name>,
        span: Span,
        diagnose: bool,
    ) {
        let Some(module) = self.user_modules.get(key) else {
            if diagnose {
                self.error(
                    span,
                    "unknown user module",
                    DiagnosticCode::CheckUnknownModule,
                );
            }
            return;
        };
        let declaring_namespace = module.namespace;
        let resolved_types = module.resolved_types.clone();
        let types = if alias.is_none() { module.types.clone() } else { BTreeMap::new() };
        let tag_variants = if alias.is_some() { module.tag_variants.clone() } else { BTreeMap::new() };
        let error_families = module.error_families.clone();
        if let Some(alias) = alias {
            if diagnose {
                self.check_standard_module_shadow(&alias.as_str(), span);
                if self.type_namespaces.contains_key(&alias) {
                    self.error(
                        span,
                        "duplicate imported type namespace",
                        DiagnosticCode::CheckDuplicateName,
                    );
                }
            }
            self.type_namespaces.insert(alias, resolved_types);
            for (name, info) in tag_variants {
                self.tag_variants
                    .insert(Name::dotted(alias, name), info);
            }
            for (name, family) in error_families {
                let qualified = Name::dotted(alias, name);
                for variant in family.variants.values() {
                    for facet in &variant.facets {
                        self.error_facets
                            .insert(Name::dotted(alias, *facet));
                    }
                }
                let identity = Name::dotted(declaring_namespace, name);
                self.error_family_identities.insert(qualified, identity);
                self.error_families.insert(identity, family.clone());
                self.error_families.insert(qualified, family);
            }
            return;
        }
        for (name, body) in types {
            let body = match body {
                TypeDefBody::TagUnion(_) => body,
                _ => resolved_types
                    .get(&name)
                    .cloned()
                    .map(TypeDefBody::Resolved)
                    .unwrap_or(body),
            };
            if diagnose {
                if is_builtin_type_name(&name.as_str())
                    || self.type_defs.contains_key(&name)
                {
                    self.error(
                        span,
                        "duplicate imported type",
                        DiagnosticCode::CheckDuplicateName,
                    );
                }
                if let TypeDefBody::TagUnion(variants) = &body {
                    for variant in variants {
                        let field_types = variant
                            .fields
                            .iter()
                            .map(|field| self.type_from_ann(field))
                            .collect();
                        self.tag_variants.insert(
                            variant.name,
                            TagVariantInfo {
                                type_name: variant.type_name,
                                field_count: variant.fields.len(),
                                field_types,
                            },
                        );
                    }
                }
                self.type_defs.insert(name, body);
            } else {
                if let TypeDefBody::TagUnion(variants) = &body {
                    for variant in variants {
                        if !self.tag_variants.contains_key(&variant.name) {
                            let field_types = variant
                                .fields
                                .iter()
                                .map(|field| self.type_from_ann(field))
                                .collect();
                            self.tag_variants.insert(
                                variant.name,
                                TagVariantInfo {
                                    type_name: variant.type_name,
                                    field_count: variant.fields.len(),
                                    field_types,
                                },
                            );
                        }
                    }
                }
                self.type_defs.entry(name).or_insert(body);
            }
        }
        for (name, family) in error_families {
            if diagnose && self.error_families.contains_key(&name) {
                self.error(
                    span,
                    "duplicate imported error family",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            for variant in family.variants.values() {
                for facet in &variant.facets {
                    self.error_facets.insert(*facet);
                }
            }
            self.error_families.entry(name).or_insert(family);
        }
    }
}

/// Collects destructured names through the arena's binding-target child relation.
pub(super) fn append_binding_target_names_arena(
    program: &ArenaProgram,
    target: crate::syntax::arena::BindingTargetId,
    names: &mut Vec<Name>,
) {
    let mut targets = vec![target];
    while let Some(target) = targets.pop() {
        match program.arena.binding_target(target).kind {
            ArenaBindingTargetKind::Name(name) => names.push(name),
            ArenaBindingTargetKind::Record { .. } => {
                program
                    .arena
                    .for_each_binding_target_child(target, |child| match child {
                        ArenaChild::BindingTarget(target) => targets.push(target),
                        ArenaChild::Stmt(_)
                        | ArenaChild::Expr(_)
                        | ArenaChild::Pattern(_)
                        | ArenaChild::Block(_)
                        | ArenaChild::AssignTarget(_)
                        | ArenaChild::TypeExpr(_) => {
                            unreachable!("binding targets only have binding-target children")
                        }
                    });
            }
        }
    }
}

fn statement_is_exported_arena(program: &ArenaProgram, stmt_id: StmtId) -> bool {
    matches!(program.arena.stmt_kind(stmt_id), ArenaStmtKind::Export(_))
}

fn exported_stmt_kind_arena(program: &ArenaProgram, stmt_id: StmtId) -> (ArenaStmtKind, Span) {
    let stmt = program.arena.stmt(stmt_id);
    match stmt.kind {
        ArenaStmtKind::Export(inner) => {
            let inner = program.arena.stmt(inner);
            (inner.kind, inner.span)
        }
        kind => (kind, stmt.span),
    }
}

fn binding_target_simple_name_arena(
    program: &ArenaProgram,
    target: crate::syntax::arena::BindingTargetId,
) -> Option<Name> {
    match &program.arena.binding_target(target).kind {
        ArenaBindingTargetKind::Name(name) => Some(*name),
        ArenaBindingTargetKind::Record { .. } => None,
    }
}

fn type_def_body_arena(
    program: Arc<ArenaProgram>,
    id: crate::syntax::arena::TypeDefId,
    namespace: Option<Name>,
) -> TypeDefBody {
    let def = program.arena.type_def(id);
    if !def.type_parameters.is_empty() {
        return TypeDefBody::Parameterized(def.type_parameters.len());
    }
    if matches!(
        def.body,
        ArenaTypeDefBody::Alias(_) | ArenaTypeDefBody::RecordSchema(_)
    ) {
        return TypeDefBody::Declared(program, id);
    }
    match def.body {
        ArenaTypeDefBody::Alias(ty) => TypeDefBody::Alias(TypeAnnRef::new(program, ty)),
        ArenaTypeDefBody::RecordSchema(fields) => TypeDefBody::RecordSchema(
            program
                .arena
                .schema_fields(fields)
                .iter()
                .map(|field| SchemaField {
                    name: field.name,
                    ty: TypeAnnRef::new(program.clone(), field.ty),
                })
                .collect(),
        ),
        ArenaTypeDefBody::ModuleContract { entries, exact } => TypeDefBody::ModuleContract {
            definition: id,
            exact,
            entries: program
                .arena
                .module_contract_entries(entries)
                .iter()
                .map(|entry| ModuleContractEntry {
                    name: entry.name,
                    optional: entry.optional,
                    kind: match &entry.kind {
                        ArenaModuleContractEntryKind::Value(ty) => {
                            ModuleContractEntryKind::Value(TypeAnnRef::new(program.clone(), *ty))
                        }
                        ArenaModuleContractEntryKind::Proc {
                            params,
                            effects,
                            return_ty,
                        } => ModuleContractEntryKind::Proc {
                            params: params_arena(program.clone(), *params),
                            effects: effects
                                .map(|effects| program.arena.effects(effects).collect()),
                            return_ty: TypeAnnRef::new(program.clone(), *return_ty),
                        },
                        ArenaModuleContractEntryKind::Pure { params, return_ty } => {
                            ModuleContractEntryKind::Pure {
                                params: params_arena(program.clone(), *params),
                                return_ty: TypeAnnRef::new(program.clone(), *return_ty),
                            }
                        }
                    },
                })
                .collect(),
        },
        ArenaTypeDefBody::TagUnion(variants) => TypeDefBody::TagUnion(
            program
                .arena
                .tag_variants(variants)
                .iter()
                .map(|variant| TagVariant {
                    type_name: crate::sema::wire_enums::nominal_enum_name(
                        namespace.or(program.root_nominal_namespace),
                        program.arena.type_def(id).name,
                    ),
                    name: variant.name,
                    fields: program
                        .arena
                        .extra_range(variant.fields)
                        .iter()
                        .map(|raw| {
                            TypeAnnRef::new(program.clone(), TypeExprId::from_index(*raw as usize))
                        })
                        .collect(),
                })
                .collect(),
        ),
    }
}

fn params_arena(program: Arc<ArenaProgram>, range: ArenaRange) -> Vec<ContractParam> {
    program
        .arena
        .params(range)
        .iter()
        .map(|param| ContractParam {
            source: param.clone(),
            name: param.name,
            program: program.clone(),
            ty: param.annotation.map(|ty| TypeAnnRef::new(program.clone(), ty)),
            defaulted: param.default.is_some(),
            rest: param.rest,
        })
        .collect()
}

/// An import that names no standard module, library or file, with the
/// candidates the loader searched.
pub(crate) fn unknown_import(path: &[Name], searched_candidates: Option<&[std::path::PathBuf]>, span: Span) -> Diagnostic {
    let mut diagnostic = Diagnostic::error("only standard modules can be imported")
        .with_code(DiagnosticCode::CheckUnknownModule)
        .with_label(Label::primary(span, "unknown module"));
    if let Some(paths) = searched_candidates {
        diagnostic.labels.push(Label::secondary(
            span,
            format!(
                "module search tried {}",
                paths.iter()
                    .map(|path| format!("`{}`", path.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    if let [root, name] = path
        && *root == "stdlib"
        && api_spec().module(&name.as_str()).is_some()
    {
        diagnostic.labels.push(Label::secondary(
            span,
            format!("`{name}` is a standard module: write `{name}.…` without `use`"),
        ));
    }
    diagnostic
}

/// Why a module that is not the entry may not declare `cli main`.
pub(crate) const IMPORTED_CLI_MAIN: &str = "`cli main` is only permitted in the entry module";

impl Checker {
    pub(super) fn check_use_arena(
        &mut self,
        arena: &ArenaProgram,
        path: ArenaRange,
        alias: Option<Name>,
        resolved: Option<&str>,
        searched_candidates: Option<&[std::path::PathBuf]>,
        span: Span,
    ) {
        if let Some(key) = resolved {
            let path_last = arena.arena.names(path).last();
            if alias.is_none()
                && let Some(last) = path_last
                && last.as_str().contains('-')
            {
                let suggested = last.as_str().replace('-', "_");
                let message = format!(
                    "module path segment `{last}` contains a hyphen; \
                             use `as {suggested}` to give it a valid binding name"
                );
                self.error(span, &message, DiagnosticCode::CheckHyphenatedModuleAlias);
                return;
            }
            self.import_user_module(key, alias, path_last, span);
            return;
        }
        let path_names: Vec<Name> = arena.arena.names(path).collect();
        if path_names.len() != 1 || api_spec().module(&path_names[0].as_str()).is_none() {
            self.diagnostics.push(unknown_import(&path_names, searched_candidates, span));
            return;
        }
        if let Some(alias) = alias {
            let message = format!(
                "standard module `{}` cannot be aliased as `{alias}`",
                path_names[0]
            );
            self.error(span, &message, DiagnosticCode::CheckStandardModuleAlias);
        }
    }

    pub(super) fn check_type_def_arena(
        &mut self, arena: &ArenaProgram, source: &str, id: TypeDefId, span: Span,
    ) {
        let def = arena.arena.type_def(id);
        let checked = self.check_type_declaration_contents(arena, source, id, def, span);
        self.publish_type_declaration(arena, id, checked);
    }

    fn check_type_declaration_contents(
        &mut self, arena: &ArenaProgram, source: &str, id: TypeDefId,
        def: &ArenaTypeDef, span: Span,
    ) -> bool {
        if self.refuse_builtin_error_family_name(def.name, span) { return false; }
        // A nominal identity names one record type. Resolution rejects the
        // same declaration where the type is used; a declaration nothing
        // uses is reported here.
        if def.nominal
            && (!matches!(def.body, ArenaTypeDefBody::RecordSchema(_))
                || !def.type_parameters.is_empty())
        {
            self.error(
                span,
                &format!(
                    "`nominal type {}` must be a record schema without type parameters",
                    def.name
                ),
                DiagnosticCode::CheckSchema,
            );
            return false;
        }
        // A range bounds one integer type, so its declaration has no
        // parameter to apply.
        if def.bounds.is_some() && !def.type_parameters.is_empty() {
            self.error(
                span,
                &format!(
                    "`type {}` has a range, so it takes no type parameters",
                    def.name
                ),
                DiagnosticCode::CheckSchema,
            );
            return false;
        }
        if !def.type_parameters.is_empty() {
            let mut names = FxHashSet::default();
            for parameter in arena.arena.names(def.type_parameters) {
                if !names.insert(parameter) {
                    self.error(
                        span,
                        "duplicate type parameter",
                        DiagnosticCode::CheckTypeParameters,
                    );
                }
                if Type::builtin_from_name(&parameter.as_str()).is_some()
                    || standard_record_type(&parameter.as_str()).is_some()
                    || matches!(
                        parameter.as_str().as_str(),
                        "List"
                            | "Map"
                            | "Stream"
                            | "Result"
                            | "Module"
                            | "Optional"
                            | "Unknown"
                            | "Union"
                            | "NonEmpty"
                            | "Set"
                    )
                {
                    self.error(
                        span,
                        "type parameter name is reserved",
                        DiagnosticCode::CheckTypeParameters,
                    );
                }
            }
            let namespace = self.current_namespace;
            let checked = match self
                .record_constructors
                .template_field_types(&arena.arena, def, namespace)
            {
                Ok(fields) => {
                    if let ArenaTypeDefBody::RecordSchema(schema_fields) = def.body {
                        for field in arena.arena.schema_fields(schema_fields) {
                            if let Some(ty) = fields.get(&field.name) {
                                self.resolved_type_expressions.templates.insert((id, field.ty), ty.clone());
                            }
                        }
                    }
                    if let ArenaTypeDefBody::RecordSchema(schema_fields) = def.body {
                        let mut field_names = FxHashSet::default();
                        for field in arena.arena.schema_fields(schema_fields) {
                            if !field_names.insert(field.name) {
                                self.error(
                                    arena.arena.span(field.span),
                                    "duplicate schema field",
                                    DiagnosticCode::CheckDuplicateRecordField,
                                );
                            }
                            if let Some(default) = field.default {
                                let allowed = self
                                    .record_constructors
                                    .definition(namespace, def.name)
                                    .and_then(|id| self.record_constructors.defaults(id))
                                    .is_some_and(|defaults| defaults.contains_key(&field.name));
                                if !allowed {
                                    self.error(arena.arena.expr_span(default), "record default must be a literal or a previously declared immutable literal constant", DiagnosticCode::CheckRecordDefault);
                                }
                                if let Some(expected) = fields.get(&field.name) {
                                    let actual = self.check_expr_arena(
                                        arena,
                                        source,
                                        default,
                                        Some(expected),
                                    );
                                    self.expect_type(
                                        expected,
                                        &actual,
                                        arena.arena.expr_span(default),
                                    );
                                }
                            }
                        }
                        if field_names.is_empty() {
                            self.error(
                                span,
                                "record schema needs at least one field",
                                DiagnosticCode::CheckSchema,
                            );
                        }
                    }
                    true
                }
                Err(error) => { self.error(span, &error.message, error.code); false }
            };
            return checked;
        }
        match &def.body {
            ArenaTypeDefBody::Alias(ty) => {
                let base = self.type_from_arena(arena, *ty);
                // Resolution rejects the same bounds where the type is used;
                // a declaration nothing uses is reported here.
                if let Err(error) =
                    crate::sema::constants::bounded_alias_type(&arena.arena, def, base)
                {
                    self.error(span, &error.message, error.code);
                }
            }
            ArenaTypeDefBody::RecordSchema(fields) => {
                let field_list = arena.arena.schema_fields(*fields);
                let mut names = FxHashSet::default();
                for field in field_list {
                    if !names.insert(field.name) {
                        let field_span = arena.arena.span(field.span);
                        self.error(
                            field_span,
                            "duplicate schema field",
                            DiagnosticCode::CheckDuplicateRecordField,
                        );
                    }
                    let expected = self.type_from_arena(arena, field.ty);
                    if let Some(default) = field.default {
                        let definition = self
                            .record_constructors
                            .definition(self.current_namespace, def.name);
                        let allowed = definition
                            .and_then(|id| self.record_constructors.defaults(id))
                            .is_some_and(|defaults| defaults.contains_key(&field.name));
                        if !allowed {
                            self.error(arena.arena.expr_span(default),
                                "record default must be a literal or a previously declared immutable literal constant",
                                DiagnosticCode::CheckRecordDefault);
                        }
                        let actual = self.check_expr_arena(arena, source, default, Some(&expected));
                        self.expect_type(&expected, &actual, arena.arena.expr_span(default));
                    }
                }
                if field_list.is_empty() {
                    self.error(
                        span,
                        "record schema needs at least one field",
                        DiagnosticCode::CheckSchema,
                    );
                }
            }
            ArenaTypeDefBody::ModuleContract { entries, .. } => {
                let entry_list = arena.arena.module_contract_entries(*entries);
                let mut names = FxHashSet::default();
                for entry in entry_list {
                    if !names.insert(entry.name) {
                        let entry_span = arena.arena.span(entry.span);
                        self.error(
                            entry_span,
                            "duplicate module contract export",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    match &entry.kind {
                        ArenaModuleContractEntryKind::Value(ty) => {
                            self.type_from_arena(arena, *ty);
                        }
                        ArenaModuleContractEntryKind::Proc {
                            params, return_ty, ..
                        }
                        | ArenaModuleContractEntryKind::Pure { params, return_ty } => {
                            for param in arena.arena.params(*params) {
                                self.infer_checked_parameter(arena, source, param);
                            }
                            self.type_from_arena(arena, *return_ty);
                        }
                    }
                }
                if entry_list.is_empty() {
                    self.error(
                        span,
                        "module contract needs at least one export",
                        DiagnosticCode::CheckModuleContract,
                    );
                }
            }
            ArenaTypeDefBody::TagUnion(variants) => {
                for variant in arena.arena.tag_variants(*variants) {
                    let field_types: Vec<Type> = arena
                        .arena
                        .extra_range(variant.fields)
                        .iter()
                        .map(|raw| {
                            let ty_id = TypeExprId::from_index(*raw as usize);
                            self.type_from_arena(arena, ty_id)
                        })
                        .collect();
                    self.tag_variants.insert(
                        variant.name,
                        TagVariantInfo {
                            type_name: crate::sema::wire_enums::nominal_enum_name(
                                self.current_namespace.or(arena.root_nominal_namespace),
                                def.name,
                            ),
                            field_count: field_types.len(),
                            field_types,
                        },
                    );
                }
            }
        }
        true
    }

    /// A builtin error family takes precedence wherever its name resolves,
    /// so a declaration under that name could never be named.
    fn refuse_builtin_error_family_name(&mut self, name: Name, span: Span) -> bool {
        if !crate::sema::constants::is_builtin_error_family(name) { return false; }
        self.error(
            span,
            &format!("`{name}` is a builtin error family, so a declaration of that name could never be named; choose another name"),
            DiagnosticCode::CheckDuplicateName,
        );
        true
    }

    pub(super) fn check_error_def_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: ErrorDefId,
    ) {
        let def = arena.arena.error_def(id);
        if let Some(variant) = arena.arena.error_variants(def.variants).first()
            && self.refuse_builtin_error_family_name(def.name, arena.arena.span(variant.span))
        { return; }
        let mut variants = FxHashSet::default();
        for variant in arena.arena.error_variants(def.variants) {
            if !variants.insert(variant.name) {
                let variant_span = arena.arena.span(variant.span);
                self.error(
                    variant_span,
                    "duplicate error variant",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            let mut fields = FxHashSet::default();
            for field in arena.arena.error_fields(variant.fields) {
                if !fields.insert(field.name) {
                    let field_span = arena.arena.span(field.span);
                    self.error(
                        field_span,
                        "duplicate error payload field",
                        DiagnosticCode::CheckDuplicateRecordField,
                    );
                }
                self.type_from_arena(arena, field.ty);
            }
        }
        self.register_error_family_arena(arena, source, id);
    }

    pub(super) fn register_error_family_arena(
        &mut self,
        arena: &ArenaProgram,
        _source: &str,
        id: ErrorDefId,
    ) {
        let def = arena.arena.error_def(id);
        let mut variants = BTreeMap::new();
        for variant in arena.arena.error_variants(def.variants) {
            let fields = arena
                .arena
                .error_fields(variant.fields)
                .iter()
                .map(|field| (field.name, self.type_from_arena(arena, field.ty)))
                .collect::<Vec<_>>();
            let facets: Vec<Name> = arena.arena.names(variant.facets).collect();
            for facet in &facets {
                self.error_facets.insert(*facet);
            }
            variants.insert(variant.name, ErrorVariantInfo::declared(fields, facets));
        }
        let family = ErrorFamilyInfo { variants: std::sync::Arc::new(variants) };
        if let Some(namespace) = self.current_namespace.or(arena.root_nominal_namespace) {
            let identity = Name::intern(format!("{namespace}.{}", def.name));
            self.error_family_identities.insert(def.name, identity);
            self.error_families.insert(identity, family.clone());
        }
        self.error_families.insert(def.name, family);
        self.publish_error_declaration(arena, id);
    }
}

pub(super) fn is_builtin_or_standard_record_type_name(name: impl AsRef<str>) -> bool {
    let name = name.as_ref();
    is_builtin_type_name(name) || standard_record_type(name).is_some()
}

fn is_builtin_type_name(name: &str) -> bool {
    Type::from_name(name) != Type::Unknown
}

#[cfg(test)]
mod imported_pure_tests {
    use super::*;
    use crate::sema::check::module_driver::CheckSession;
    use crate::source::SourceMap;
    use crate::syntax::arena::ArenaProgramBuilder;
    use crate::syntax::parser::Parser;

    fn checked_imported_call(globals: &str, prefix: &str, argument: &str) -> (Arc<ArenaProgram>, super::super::CheckOutput, BlockId, super::super::BindingId) {
        let entry_text = format!("use api\n{globals}\npure invoke(row) {{ {prefix}api.required({argument}) }}\n");
        let module_text = "##! Required operation.\n## Returns the supplied integer.\nexport pure required(value: Int) -> Int { value }\n## An ordinary module value.\nexport let marker = 7\n## A checked record constructor.\nexport type Row = {value: Int}\n";
        let mut sources = SourceMap::new();
        let entry_source = sources.add_file("entry.xsh", &entry_text);
        let module_source = sources.add_file("api.xsh", module_text);
        let mut builder = ArenaProgramBuilder::with_token_capacity(128);
        let entry = Parser::parse_source_into_arena_builder(entry_source, &entry_text, &mut builder);
        let module = Parser::parse_source_into_arena_builder(module_source, module_text, &mut builder);
        assert!(entry.diagnostics.is_empty(), "{:?}", entry.diagnostics);
        assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
        let namespace = builder.symbol_owner().intern("api");
        builder.push_arena_module("api".to_string(), namespace, module.source_id(), module.statements);
        for statement in builder.statement_ids(entry.statements) {
            if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                builder.set_use_resolved(use_id, Arc::from("api"));
            }
        }
        let program = Arc::new(builder.finish_with_statements(entry.statements));
        let _symbols = program.symbol_owner().enter();
        let session = CheckSession::new(Arc::clone(&program), Arc::new(sources));
        let output = session.check(entry.statements, entry_source, super::super::CheckOptions::default());
        let body = program.arena.stmt_ids(entry.statements).find_map(|statement| match program.arena.stmt_kind(statement) {
            ArenaStmtKind::PureDef(definition) => Some(program.arena.function_def(definition).body),
            _ => None,
        }).unwrap();
        let bindings = super::super::ResolvedBindings::collect(&program);
        let binding = *bindings.declarations.iter().find(|(_, declaration)| declaration.name == namespace && declaration.namespace.is_none()).unwrap().0;
        (program, output, body, binding)
    }

    #[test]
    fn selected_imported_callee_facts_keep_types_without_a_runtime_namespace_read() {
        let (program, output, body, namespace) = checked_imported_call("", "", "row.value");
        let _symbols = program.symbol_owner().enter();
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let facts = output.checked_declarations.functions.values().find(|declaration| declaration.name == "invoke").unwrap().scheme_body_facts.as_ref().unwrap();
        assert!(!facts.read_bindings().contains(&namespace));
        let bindings = super::super::ResolvedBindings::collect(&program);
        let (types, _, spans, _, _, _) = collect_body_type_facts(&program, body, &output.expr_types, &output.prepared_constants, &bindings,
            |expression| output.selected_function_calls.contains_key(&program.arena.expr_span(expression)), |_| false, &BTreeMap::new(), &[]);
        let callee = *bindings.expressions.iter().find(|(_, binding)| **binding == namespace).unwrap().0;
        assert!(spans.contains(&program.arena.expr_span(callee)));
        assert!(types.keys().any(|expression| output.selected_function_calls.contains_key(&program.arena.expr_span(*expression))));
        let (unselected_types, _, _, unselected_reads, _, _) = collect_body_type_facts(&program, body, &output.expr_types, &output.prepared_constants, &bindings, |_| false, |_| false, &BTreeMap::new(), &[]);
        assert_eq!(types, unselected_types);
        assert!(unselected_reads.contains(&namespace));
        let parameter = *bindings.declarations.iter().find(|(_, declaration)| declaration.name == "row").unwrap().0;
        assert!(facts.read_bindings().contains(&parameter));
    }

    #[test]
    fn checked_record_constructor_callees_do_not_capture_static_namespaces() {
        for argument in ["api.Row(value: 7).value", "api.Row(value: row.value).value"] {
            let (program, output, body, namespace) = checked_imported_call("", "", argument);
            let _symbols = program.symbol_owner().enter();
            assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
            let facts = output.checked_declarations.functions.values().find(|declaration| declaration.name == "invoke").unwrap().scheme_body_facts.as_ref().unwrap();
            assert!(!facts.read_bindings().contains(&namespace));
            let bindings = super::super::ResolvedBindings::collect(&program);
            let (_, _, _, missing_constructor_reads, _, _) = collect_body_type_facts(&program, body, &output.expr_types, &output.prepared_constants, &bindings,
                |expression| output.selected_function_calls.contains_key(&program.arena.expr_span(expression)), |_| false, &BTreeMap::new(), &[]);
            assert!(missing_constructor_reads.contains(&namespace));
        }
    }

    #[test]
    fn checked_record_constructor_roles_keep_real_namespace_and_alias_reads() {
        for (prefix, argument, accepted) in [
            ("let saved = api; ", "api.Row(value: 7).value", true),
            ("", "api.Row(value: api.marker).value", true),
            ("let saved = api; ", "saved.Row(value: 7).value", false),
        ] {
            let (program, output, body, namespace) = checked_imported_call("", prefix, argument);
            let _symbols = program.symbol_owner().enter();
            assert_eq!(output.diagnostics.is_empty(), accepted, "{prefix} {argument}: {:?}", output.diagnostics);
            let bindings = super::super::ResolvedBindings::collect(&program);
            let (_, _, _, reads, _, _) = collect_body_type_facts(&program, body, &output.expr_types, &output.prepared_constants, &bindings,
                |expression| { let span = program.arena.expr_span(expression); output.selected_function_calls.contains_key(&span) || output.record_constructor_instances.contains_key(&span) },
                |_| false, &BTreeMap::new(), &[]);
            assert!(reads.contains(&namespace), "{prefix} {argument}");
        }
    }

    #[test]
    fn selected_imported_calls_retain_real_namespace_and_mutable_reads() {
        for (globals, prefix, argument) in [
            ("", "let saved = api; ", "row.value"),
            ("", "", "api.marker"),
            ("var captured = 1", "let saved = captured; ", "row.value"),
        ] {
            let (program, output, body, namespace) = checked_imported_call(globals, prefix, argument);
            let _symbols = program.symbol_owner().enter();
            assert!(output.diagnostics.is_empty(), "{globals} {prefix} {argument}: {:?}", output.diagnostics);
            let bindings = super::super::ResolvedBindings::collect(&program);
            let (_, _, _, reads, _, _) = collect_body_type_facts(&program, body, &output.expr_types, &output.prepared_constants, &bindings,
                |expression| output.selected_function_calls.contains_key(&program.arena.expr_span(expression)), |_| false, &BTreeMap::new(), &[]);
            if globals.is_empty() {
                assert!(reads.contains(&namespace));
            } else {
                let captured = *bindings.declarations.iter().find(|(_, declaration)| declaration.name == "captured").unwrap().0;
                assert!(reads.contains(&captured));
            }
        }
    }
}
