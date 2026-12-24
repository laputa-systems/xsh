use crate::sema::types::Composite;
use super::{BTreeMap, BTreeSet, BindingId, CheckBundleView, Checker, Diagnostic, Label, Span, Type};
use crate::diagnostic::DiagnosticCode;
use crate::sema::constraints::TypeVariableId;
use crate::syntax::arena::{
    ArenaBindingTargetKind, ArenaExprKind, ArenaExprOrRun, ArenaProgram,
    ArenaStmtKind, BindingTargetId, ExprId, ArenaListElementRange, ArenaRecordFieldKind,
};

#[derive(Clone, Default)]
pub(super) struct LocalInference {
    collecting: bool,
    pub(super) host_obligations: super::method::HostObligations,
    seeds: BTreeSet<Span>,
    bindings: BTreeMap<Span, LocalBindingInference>,
    script_empty_lists: BTreeMap<BindingId, Span>,
    script_root_empty_lists: BTreeMap<BindingId, Span>,
    script_empty_list_aggregates: BTreeMap<BindingId, ExprId>,
    script_literal_indexes: BTreeMap<BindingId, ExprId>,
    script_empty_list_uses: BTreeMap<Span, Span>,
    nullable_seed_cells: BTreeSet<TypeVariableId>,
    aggregate_scopes: Vec<AggregateSeedScope>,
    fixed_storage_checks: Vec<FixedStorageCheck>,
    pipeline_key_checks: Vec<PipelineKeyCheck>,
    record_field_deferrals: Vec<RecordFieldDeferral>,
    pub(super) conversions: Vec<super::conversion::PendingConversion>,
    nonmaterial_expressions: BTreeSet<Span>,
    constructor_producers: BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor>,
    pub(super) checked_bindings: BTreeMap<Span, Type>,
    pub(super) deferred_optional_assignments: usize,
}

#[derive(Clone)]
struct LocalBindingInference {
    ty: Type,
    holes: Vec<Type>,
    owner: Option<super::EffectDeclarationId>,
    initializer: Span,
}

#[derive(Clone)]
struct FixedStorageCheck {
    owner: Option<super::EffectDeclarationId>,
    input: FixedStorageInput,
    contribution: Span,
}

#[derive(Clone)]
enum FixedStorageInput {
    NullableSeed { seed: TypeVariableId, actual: Type },
    NullPayload(TypeVariableId),
}

#[derive(Clone)]
struct PipelineKeyCheck {
    owner: Option<super::EffectDeclarationId>,
    scope: crate::sema::constraints::CallableApplicationScope,
    domain: crate::sema::sealed_operation::TypeDomain,
    subject: Type,
    contribution: Span,
}

#[derive(Clone)]
struct RecordFieldDeferral {
    expected: Type,
    actual: Type,
    contribution: Span,
}

pub(super) struct LocalBodyConstraints {
    collecting: bool,
    fixed_storage_start: usize,
    pipeline_key_start: usize,
    record_field_deferral_start: usize,
    conversion_start: usize,
}

enum LocalInferenceFailure {
    Unbound,
    Resolution(crate::sema::constraints::ConstraintResolutionError),
}

#[derive(Clone)]
enum FreshAggregateOrigin {
    List(ArenaListElementRange),
    Record(BTreeMap<super::Name, Option<ExprId>>),
}

#[derive(Clone)]
struct AggregateSeedScope {
    initializer: Span,
    origins: BTreeMap<Span, FreshAggregateOrigin>,
    open_spread_override: bool,
}

fn prepare_record_payloads(
    constraints: &mut crate::sema::constraints::TypeConstraints,
    program: &ArenaProgram,
    expression: ExprId,
    actual: &Type,
    origins: &BTreeMap<Span, FreshAggregateOrigin>,
    level: u32,
    seeds: &mut Vec<(TypeVariableId, Span)>,
    expressions: &mut Vec<(Span, Type)>,
) -> Type {
    let span = program.arena.expr_span(expression);
    if *actual == Type::Null && matches!(program.arena.expr_kind(expression), ArenaExprKind::Null) {
        let cell = constraints.fresh_at_level(span, level);
        let Type::Inference(id) = cell else { unreachable!("a fresh nullable payload owns an inference cell"); };
        seeds.push((id, span));
        return cell;
    }
    let (Some(FreshAggregateOrigin::Record(selected)), Type::Record(fields)) = (origins.get(&span), actual) else {
        return actual.clone();
    };
    let mut fields = fields.as_ref().clone();
    for (name, expression) in selected {
        if let Some(expression) = expression && let Some(actual) = fields.get(name) {
            let prepared = prepare_record_payloads(constraints, program, *expression, actual, origins, level, seeds, expressions);
            fields.insert(*name, prepared);
        }
    }
    let prepared = Type::Record(Composite::new(fields));
    expressions.push((span, prepared.clone()));
    prepared
}

impl LocalInference {
    pub(super) fn merge_prepared_owner(&mut self, other: &Self) {
        assert!(
            !other.collecting
                && other.bindings.is_empty()
                && other.script_empty_lists.is_empty()
                && other.script_root_empty_lists.is_empty()
                && other.script_empty_list_aggregates.is_empty()
                && other.script_literal_indexes.is_empty()
                && other.script_empty_list_uses.is_empty()
                && other.nullable_seed_cells.is_empty()
                && other.aggregate_scopes.is_empty()
                && other.fixed_storage_checks.is_empty()
                && other.pipeline_key_checks.is_empty()
                && other.record_field_deferrals.is_empty()
                && other.conversions.is_empty()
                && other.nonmaterial_expressions.is_empty()
                && other.constructor_producers.is_empty()
                && other.checked_bindings.is_empty(),
            "module owner preparation must contain only local-inference seeds"
        );
        self.seeds.extend(other.seeds.iter().copied());
    }

    pub(super) fn prepare(view: &CheckBundleView<'_>) -> Self {
        let program = view.program;
        let mut inference = Self::default();
        for id in view.stmt_ids() {
            let statement = program.arena.stmt(id);
            let (target, annotation, initializer, mutable) = match statement.kind {
                ArenaStmtKind::Let {
                    target,
                    ty,
                    initializer,
                } => (target, ty, initializer, false),
                ArenaStmtKind::Var {
                    target,
                    ty,
                    initializer,
                } => (target, ty, initializer, true),
                _ => continue,
            };
            if annotation.is_none()
                && local_seed_kind(program, target, initializer, mutable).is_some()
            {
                inference.seeds.insert(statement.span);
            }
        }
        inference
    }
}

impl Checker {
    fn in_nested_entry_script_block(&self) -> bool {
        self.boundary.block_depth > 0 && self.in_entry_script()
    }

    fn in_entry_script(&self) -> bool {
        self.boundary.current_return.is_none()
            && self.current_namespace.is_none()
            && self.module_depth == 0
            && self.options.interactive_commands.is_none()
    }

    pub(super) fn record_script_empty_list(
        &mut self,
        program: &ArenaProgram,
        target: BindingTargetId,
        initializer: ArenaExprOrRun,
        declaration: Span,
        mutable: bool,
    ) {
        let ArenaExprOrRun::Expr(expression) = initializer else { return; };
        if !self.in_entry_script()
            || !matches!(program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name != "_")
        {
            return;
        }
        let Some(binding) = self.resolved_bindings.target(target) else { return; };
        let Some(ty) = self.local_inference.checked_bindings.get(&declaration) else { return; };
        let untyped_list = |ty: &Type| matches!(ty, Type::List(item) if item.as_ref() == &Type::Unknown);
        // Root script slots deliberately retain their existing inert, len and
        // is_empty behavior. Track exact origins separately for TextJoin, which
        // needs a concrete element contract, even through a nested script alias.
        if untyped_list(ty) {
            let root_origin = match program.arena.expr_kind(expression) {
                ArenaExprKind::List(items) if items.is_empty() && !self.in_nested_entry_script_block() =>
                    Some(program.arena.expr_span(expression)),
                ArenaExprKind::Ident(_) => self.resolved_bindings.expressions.get(&expression)
                    .and_then(|binding| self.local_inference.script_root_empty_lists.get(binding).copied()),
                _ => None,
            };
            if let Some(origin) = root_origin {
                self.local_inference.script_root_empty_lists.insert(binding, origin);
            }
        }
        if !self.in_nested_entry_script_block() { return; }
        // Keep this diagnostic-only fact local to nested entry bindings. The
        // shared immutable source resolver intentionally excludes these scopes.
        if !mutable && *ty == Type::Int
            && matches!(program.arena.expr_kind(expression), ArenaExprKind::Int(_))
        {
            self.local_inference.script_literal_indexes.insert(binding, expression);
        }
        if untyped_list(ty)
            && let Some(origin) = self.empty_list_query_origin(program, expression, &mut 64)
        {
            self.local_inference.script_empty_lists.insert(binding, origin);
        } else if !mutable
            && match (program.arena.expr_kind(expression), ty) {
                (ArenaExprKind::List(_), Type::List(item)) => untyped_list(item),
                (ArenaExprKind::Record(_), Type::Record(fields)) => fields.values().any(untyped_list),
                _ => false,
            }
        {
            // The projection may need this exact producer, not another field
            // with a similarly shaped list or a container that can be replaced.
            self.local_inference.script_empty_list_aggregates.insert(binding, expression);
        }
    }

    fn empty_list_query_container(&self, program: &ArenaProgram, expression: ExprId) -> ExprId {
        if !matches!(program.arena.expr_kind(expression), ArenaExprKind::Ident(_)) {
            return expression;
        }
        self.resolved_bindings.expressions.get(&expression)
            .and_then(|binding| self.local_inference.script_empty_list_aggregates.get(binding).copied())
            .or_else(|| self.resolved_bindings.immutable_value_source(program, expression))
            .unwrap_or(expression)
    }

    pub(super) fn record_script_empty_list_iteration(
        &mut self, program: &ArenaProgram, target: BindingTargetId, iterable: ExprId, item: &Type,
    ) {
        if !self.in_entry_script()
            || !matches!(item, Type::List(element) if element.as_ref() == &Type::Unknown)
            || !matches!(program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name != "_")
        { return; }
        let ArenaExprKind::List(elements) = program.arena.expr_kind(iterable) else { return; };
        // Every iteration must deliver a physically empty list before the
        // loop variable can own this one untyped origin. Mixed, spliced,
        // empty, and large outer iterables prove nothing here.
        if elements.is_empty() || elements.len() > 64 || !program.arena.list_elements(elements).all(|element| {
            element.splice_span.is_none()
                && matches!(program.arena.expr_kind(element.value), ArenaExprKind::List(items) if items.is_empty())
        }) { return; }
        if let Some(binding) = self.resolved_bindings.target(target) {
            self.local_inference.script_empty_lists.insert(binding, program.arena.expr_span(iterable));
        }
    }

    // Only explain an origin the checker can follow exactly. The shared walk
    // budget charges inspected branches, fields and list items; unsupported or
    // exhausted shapes remain untouched.
    fn empty_list_query_origin(
        &self, program: &ArenaProgram, expression: ExprId, remaining: &mut usize,
    ) -> Option<Span> {
        *remaining = remaining.checked_sub(1)?;
        let arena = &program.arena;
        match arena.expr_kind(expression) {
            ArenaExprKind::List(items) if items.is_empty() => Some(arena.expr_span(expression)),
            ArenaExprKind::Ident(_) if self.in_nested_entry_script_block() => {
                let binding = self.resolved_bindings.expressions.get(&expression)?;
                self.local_inference.script_empty_lists.get(binding).copied()
            }
            ArenaExprKind::If { branches, else_value } => arena.if_expr_branches(branches)
                .iter().map(|branch| branch.value).chain([else_value])
                .all(|value| self.empty_list_query_origin(program, value, remaining).is_some())
                .then(|| arena.expr_span(expression)),
            ArenaExprKind::Match { arms, .. } => {
                let arms = arena.match_expr_arms(arms);
                (!arms.is_empty() && arms.iter().all(|arm|
                    self.empty_list_query_origin(program, arm.value, remaining).is_some()))
                    .then(|| arena.expr_span(expression))
            }
            ArenaExprKind::ValueBlock(block) => {
                let statements = arena.block(block).statements;
                if statements.len() != 1 { return None; }
                let statement = arena.stmt_ids(statements).next()?;
                let ArenaStmtKind::Expr(value) = arena.stmt_kind(statement) else { return None; };
                self.empty_list_query_origin(program, value, remaining)
            }
            ArenaExprKind::Field { base, name } => {
                let producer = self.empty_list_query_container(program, base);
                let ArenaExprKind::Record(fields) = arena.expr_kind(producer) else { return None; };
                let mut selected = None;
                for field in arena.record_fields(fields) {
                    *remaining = remaining.checked_sub(1)?;
                    let ArenaRecordFieldKind::Named { name: field_name, value, .. } = field.kind else { return None; };
                    if field_name == name && selected.replace(value).is_some() { return None; }
                }
                self.empty_list_query_origin(program, selected?, remaining)
            }
            ArenaExprKind::Index { base, index, guarded: false } => {
                let producer = self.empty_list_query_container(program, base);
                let ArenaExprKind::List(items) = arena.expr_kind(producer) else { return None; };
                // Only a syntactic negative literal indexes from the end.
                // A negative value obtained through an identifier does not.
                if let Some(&distance) = self.from_end_indexes.get(&arena.expr_span(expression)) {
                    let position = items.len().checked_sub(usize::try_from(distance).ok()?)?;
                    let mut selected = None;
                    // The entire literal must have a known length: even a
                    // splice after the selected element changes its distance.
                    for (index, item) in arena.list_elements(items).enumerate() {
                        *remaining = remaining.checked_sub(1)?;
                        if item.splice_span.is_some() { return None; }
                        if index == position {
                            selected = Some(item.value);
                        }
                    }
                    return self.empty_list_query_origin(program, selected?, remaining);
                }
                let index = if matches!(arena.expr_kind(index), ArenaExprKind::Ident(_)) {
                    *remaining = remaining.checked_sub(1)?;
                    let binding = self.resolved_bindings.expressions.get(&index)?;
                    if let Some(declaration) = self.resolved_bindings.constant(*binding) {
                        let ArenaStmtKind::Const { initializer: ArenaExprOrRun::Expr(value), .. } =
                            arena.stmt_kind(declaration) else { return None; };
                        value
                    } else if self.in_nested_entry_script_block() {
                        // A checked nested immutable declaration establishes only
                        // this physical literal for the diagnostic, not a shared
                        // source or materialization fact.
                        *self.local_inference.script_literal_indexes.get(binding)?
                    } else {
                        return None;
                    }
                } else {
                    index
                };
                let ArenaExprKind::Int(index) = arena.expr_kind(index) else { return None; };
                let index = usize::try_from(arena.int_literal(index).value()?).ok()?;
                if index >= items.len() { return None; }
                for (position, item) in arena.list_elements(items).enumerate() {
                    *remaining = remaining.checked_sub(1)?;
                    if item.splice_span.is_some() { return None; }
                    if position == index {
                        return self.empty_list_query_origin(program, item.value, remaining);
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// Report the unsupported material use without turning inert lists into
    /// holes or changing the selected operation's type and effects.
    pub(super) fn note_script_empty_list_method(
        &mut self,
        program: &ArenaProgram,
        receiver: ExprId,
        call: Span,
        root_join: bool,
    ) {
        if self.options.interactive_commands.is_some() { return; }
        let origin = self.empty_list_query_origin(program, receiver, &mut 64)
            .or_else(|| {
                if !root_join || !self.in_entry_script()
                    || !matches!(program.arena.expr_kind(receiver), ArenaExprKind::Ident(_))
                { return None; }
                let binding = self.resolved_bindings.expressions.get(&receiver)?;
                self.local_inference.script_root_empty_lists.get(binding).copied()
            });
        if let Some(origin) = origin {
            self.local_inference.script_empty_list_uses.entry(origin).or_insert(call);
        }
    }

    /// Material updates to an untyped nested script receiver still need an
    /// annotation on that receiver, even when the argument fixes the result.
    /// Do not apply the nested policy to working root or callable locals.
    pub(super) fn note_nested_empty_list_update(
        &mut self,
        program: &ArenaProgram,
        receiver: ExprId,
        call: Span,
    ) {
        if self.in_nested_entry_script_block() {
            self.note_script_empty_list_method(program, receiver, call, false);
        }
    }

    pub(super) fn report_script_empty_list_uses(&mut self) {
        if self.local_inference.script_empty_list_uses.is_empty()
            || self.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error)
        {
            return;
        }
        for (&initializer, &call) in &self.local_inference.script_empty_list_uses {
            self.diagnostics.push(
                Diagnostic::error("local type needs an annotation")
                    .with_code(DiagnosticCode::CheckLocalInference)
                    .with_label(Label::primary(initializer, "no unique concrete type is established for this initializer"))
                    .with_label(Label::secondary(call, "this list method requires a concrete receiver type"))
                    .with_note("give the empty list the intended element type where it is created, for example `let values: List[Int] = []`"),
            );
        }
    }

    pub(super) fn seeded_local_inference_type(&self, initializer: Span) -> Option<Type> {
        self.local_inference.bindings.values()
            .find(|inference| inference.initializer == initializer)
            .and_then(|inference| self.type_constraints.resolve(&inference.ty).ok())
    }

    pub(super) fn record_expr_type(&mut self, span: Span, ty: Type) {
        self.expr_types.insert(span, ty);
    }

    pub(super) fn record_callable_extent(&mut self, program: &ArenaProgram, def: &crate::syntax::arena::ArenaFunctionDef) {
        let body = program.arena.span(program.arena.block(def.body).span);
        let parameters = program.arena.params(def.params).iter().map(|parameter| program.arena.span(parameter.span)).collect();
        self.callable_extents.insert(body, parameters);
    }

    pub(super) fn covered_by_specific_error(&self, span: Span) -> bool {
        self.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == crate::diagnostic::Severity::Error
                && diagnostic.message != "material type needs an annotation"
                && diagnostic.labels.iter().any(|label| {
                    label.style == crate::diagnostic::LabelStyle::Primary
                        && label.span.source_id == span.source_id
                        && label.span.start() <= span.start()
                        && span.end() <= label.span.end()
                })
        })
    }

    fn drop_follow_on_material_types(&mut self, first_new: usize) {
        let rejected = self.callable_extents.iter().filter(|(body, _)| {
            self.diagnostics[..first_new].iter().any(|diagnostic| {
                diagnostic.severity == crate::diagnostic::Severity::Error
                    && diagnostic.labels.iter().any(|label| {
                        label.style == crate::diagnostic::LabelStyle::Primary
                            && label.span.source_id == body.source_id
                            && body.start() <= label.span.start()
                            && label.span.end() <= body.end()
                    })
            })
        }).map(|(body, parameters)| (*body, parameters.clone())).collect::<Vec<_>>();
        let follow_on = self.diagnostics.iter().enumerate().map(|(index, diagnostic)| {
            index >= first_new
                && diagnostic.message == "material type needs an annotation"
                && diagnostic.labels.iter().filter(|label| label.style == crate::diagnostic::LabelStyle::Primary).any(|label| {
                    self.covered_by_specific_error(label.span)
                        || rejected.iter().any(|(body, parameters)| {
                            label.span.source_id == body.source_id
                                && (body.start() <= label.span.start() && label.span.end() <= body.end() || parameters.contains(&label.span))
                        })
                })
        }).collect::<Vec<_>>();
        let mut index = 0;
        self.diagnostics.retain(|_| {
            let keep = !follow_on[index];
            index += 1;
            keep
        });
    }

    pub(super) fn complete_fresh_map_stores(
        &mut self,
        owner: crate::sema::constraints::CallableApplicationScope,
        component: &BTreeSet<super::EffectDeclarationId>,
        inputs: &[Type],
        span: Span,
    ) -> bool {
        let mut fresh_values = self.local_inference.bindings.values().filter_map(|inference| {
            match &inference.ty { Type::Map(_, value) => Some((**value).clone()), _ => None }
        }).collect::<Vec<_>>();
        fresh_values.extend(self.api_calls.iter().filter_map(|(site, call)| {
            if call.sig.op != xsh_registry::RuntimeOp::MapEmpty || call.receiver.is_some() || !call.params.is_empty() || !call.argument_slots.is_empty() { return None; }
            match self.expr_types.get(site) { Some(Type::Map(_, value)) => Some((**value).clone()), _ => None }
        }));
        match self.type_constraints.complete_fresh_map_stores(owner, component, inputs, &fresh_values) {
            Ok(()) => true,
            Err(error) => {
                self.error(span, &format!("fresh map storage cannot be inferred: {error}"), DiagnosticCode::CheckLocalInference);
                false
            }
        }
    }

    pub(super) fn resolve_checked_types(&mut self) {
        let first_new = self.diagnostics.len();
        self.complete_fresh_map_stores(crate::sema::constraints::CallableApplicationScope::Invocation, &BTreeSet::new(), &[], Span::at(crate::source::SourceId::new(0), 0));
        if let Err(error) = self.type_constraints.complete_constructor_holes(crate::sema::constraints::CallableApplicationScope::Invocation, &BTreeSet::new(), &[]) {
            self.error(Span::at(crate::source::SourceId::new(0), 0), &format!("constructor error inference cannot close: {error:?}"), DiagnosticCode::CheckLocalInference);
        }
        let mut reported = self
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference))
            .flat_map(|diagnostic| diagnostic.labels.iter().map(|label| label.span))
            .collect::<BTreeSet<_>>();
        let constraints = &self.type_constraints;
        let diagnostics = &mut self.diagnostics;
        self.expr_types.retain(|span, ty| {
            !self.local_inference.nonmaterial_expressions.contains(span)
                || !matches!(constraints.resolve(ty), Ok(resolved) if resolved.contains_inference())
        });
        self.expr_types.for_each_sorted_inference_mut(|span, ty| {
            finalize_type(constraints, ty, *span, &mut reported, diagnostics);
        });
        for ((_, span), fact) in &mut self.stream_stage_types {
            finalize_type(
                constraints,
                &mut fact.input,
                *span,
                &mut reported,
                diagnostics,
            );
            finalize_type(
                constraints,
                &mut fact.output,
                *span,
                &mut reported,
                diagnostics,
            );
        }
        for (span, ty) in &mut self.function_return_types {
            finalize_type(constraints, ty, *span, &mut reported, diagnostics);
        }
        let mut annotation_facts = Vec::with_capacity(self.annotation_facts.len());
        for mut fact in std::mem::take(&mut self.annotation_facts) {
            let span = match fact.kind {
                super::AnnotationFactKind::Binding { span, .. }
                | super::AnnotationFactKind::DefaultedParam { span, .. } => span,
                super::AnnotationFactKind::InferredPureReturn { body }
                | super::AnnotationFactKind::ExportedProcReturn { body } => body,
            };
            if let super::AnnotationFactKind::Binding { exported, .. } = &fact.kind
                && fact.ty.contains_inference()
            {
                match constraints.resolve(&fact.ty) {
                    Ok(resolved) if !resolved.contains_inference() => fact.ty = resolved,
                    _ => continue,
                }
                if matches!(fact.ty, Type::Unit)
                    || fact.ty.annotation_source().is_none()
                    || (!*exported && !super::stmt::annotation_type_is_nontrivial(&fact.ty))
                {
                    continue;
                }
            } else {
                finalize_type(constraints, &mut fact.ty, span, &mut reported, diagnostics);
            }
            annotation_facts.push(fact);
        }
        self.annotation_facts = annotation_facts;
        for (span, ty) in &mut self.local_inference.checked_bindings {
            finalize_type(constraints, ty, *span, &mut reported, diagnostics);
        }
        for (span, ty) in &mut self.parameter_types {
            finalize_type(constraints, ty, *span, &mut reported, diagnostics);
        }
        for (span, fact) in &mut self.record_constructor_instances {
            finalize_type(constraints, &mut fact.ty, *span, &mut reported, diagnostics);
            for argument in &mut fact.instance.arguments {
                finalize_type(constraints, argument, *span, &mut reported, diagnostics);
            }
        }
        for (span, projection) in &mut self.projections {
            finalize_projection(constraints, projection, *span, &mut reported, diagnostics);
        }
        for (span, alias) in &mut self.static_callable_aliases {
            finalize_callable(
                constraints,
                &mut alias.signature,
                *span,
                &mut reported,
                diagnostics,
            );
        }
        let mut typed_callable_calls = BTreeMap::new();
        for (span, callable) in std::mem::take(&mut self.typed_callable_calls) {
            let mut ty = Type::Callable(callable);
            finalize_type(constraints, &mut ty, span, &mut reported, diagnostics);
            if let Type::Callable(callable) = ty {
                typed_callable_calls.insert(span, callable);
            }
        }
        self.typed_callable_calls = typed_callable_calls;
        let fallback = Span::at(crate::source::SourceId::new(0), 0);
        for signature in self.declaration_inference.pending_iter_mut() {
            if let Some(shape) = signature.provisional_mut() {
                for parameter in &mut shape.params {
                    finalize_type(
                        constraints,
                        &mut parameter.signature.ty,
                        fallback,
                        &mut reported,
                        diagnostics,
                    );
                }
                finalize_type(
                    constraints,
                    &mut shape.return_ty,
                    fallback,
                    &mut reported,
                    diagnostics,
                );
            }
        }
        for scope in &mut self.scopes {
            for binding in scope.values_mut() {
                if constraints.resolve_in_place(&mut binding.ty).is_err()
                    || binding.ty.contains_inference()
                {
                    binding.ty = Type::Invalid;
                }
                if let Some(ty) = &mut binding.unrefined_ty
                    && (constraints.resolve_in_place(ty).is_err() || ty.contains_inference())
                {
                    *ty = Type::Invalid;
                }
            }
        }
        self.resolve_pending_call_instantiations();
        self.drop_follow_on_material_types(first_new);
        self.validate_unresolved_error_result_receivers();
    }

    pub(super) fn record_inert_local_discard(
        &mut self,
        program: &ArenaProgram,
        target: BindingTargetId,
        initializer: ArenaExprOrRun,
    ) {
        if matches!(program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name == "_")
        {
            self.record_inert_expression_discard(program, initializer);
        }
    }

    pub(super) fn record_inert_expression_discard(
        &mut self,
        program: &ArenaProgram,
        expression: ArenaExprOrRun,
    ) {
        if let ArenaExprOrRun::Expr(expression) = expression
            && matches!(program.arena.expr_kind(expression), crate::syntax::arena::ArenaExprKind::List(elements) if elements.is_empty())
        {
            self.local_inference.nonmaterial_expressions.insert(program.arena.expr_span(expression));
            self.local_inference.constructor_producers.insert(expression, crate::sema::schemes::NonmaterialConstructor::EmptyList);
            return;
        }
        if matches!(expression, ArenaExprOrRun::Expr(expression) if self.is_checked_empty_map_constructor(program, expression)) {
            self.local_inference
                .nonmaterial_expressions
                .insert(super::expr::expr_or_run_span_arena(program, expression));
            if let ArenaExprOrRun::Expr(expression) = expression
            {
                self.local_inference.constructor_producers.insert(expression, crate::sema::schemes::NonmaterialConstructor::EmptyMap);
            }
        }
    }

    pub(super) fn is_inert_expression_discard(&self, span: Span) -> bool {
        self.local_inference.nonmaterial_expressions.contains(&span)
    }

    pub(super) fn begin_local_body_constraints(&mut self) -> LocalBodyConstraints {
        let enclosing = LocalBodyConstraints {
            collecting: self.local_inference.collecting,
            fixed_storage_start: self.local_inference.fixed_storage_checks.len(),
            pipeline_key_start: self.local_inference.pipeline_key_checks.len(),
            record_field_deferral_start: self.local_inference.record_field_deferrals.len(),
            conversion_start: self.local_inference.conversions.len(),
        };
        self.local_inference.collecting = true;
        enclosing
    }

    pub(super) fn finish_local_body_constraints(
        &mut self,
        program: &ArenaProgram,
        body: Span,
        enclosing: LocalBodyConstraints,
    ) {
        if let Err(error) = self.solve_host_obligations(program) {
            self.reject_host_inference_resolution(error, body);
        }
        self.finish_pending_conversions(program, enclosing.conversion_start, body);
        self.close_unresolved_host_obligations(program, self.stream_origin_owner, body);
        self.close_module_overloads(program, self.stream_origin_owner, body);
        let checks = self.local_inference.fixed_storage_checks
            .drain(enclosing.fixed_storage_start..).collect::<Vec<_>>();
        for check in checks {
            assert_eq!(check.owner, self.stream_origin_owner);
            let checked = match check.input {
                FixedStorageInput::NullableSeed { seed, actual } => self.type_constraints.check_nullable_seed(seed, &actual, check.contribution),
                FixedStorageInput::NullPayload(seed) => {
                    let field = Type::Inference(seed);
                    match self.type_constraints.resolve(&field) {
                        Ok(Type::Inference(_)) => self.type_constraints.constrain_context(&field, &Type::Null, check.contribution),
                        Ok(expected) if Type::Null.matches_expected(&expected) => Ok(()),
                        expected => Err(crate::sema::constraints::ConstraintConflict {
                            expected: expected.as_ref().ok().cloned().unwrap_or(field),
                            actual: Type::Null,
                            initializer: None,
                            established: None,
                            contribution: check.contribution,
                            resolution_error: expected.err(),
                        }),
                    }
                }
            };
            if let Err(conflict) = checked { self.report_inferred_type_conflict(conflict); }
        }
        let checks = self.local_inference.pipeline_key_checks.drain(enclosing.pipeline_key_start..).collect::<Vec<_>>();
        for check in checks {
            assert_eq!(check.owner, self.stream_origin_owner);
            self.validate_pipeline_key_domain(check.scope, check.domain, &check.subject, check.contribution);
        }
        let deferrals = self.local_inference.record_field_deferrals.drain(enclosing.record_field_deferral_start..).collect::<Vec<_>>();
        for deferral in deferrals {
            if !matches!(self.type_constraints.resolve(&deferral.actual), Ok(Type::Inference(_))) { continue; }
            if let Err(conflict) = self.type_constraints.constrain_context(&deferral.expected, &deferral.actual, deferral.contribution) {
                self.report_inferred_type_conflict(conflict);
            }
        }
        let owner = self.stream_origin_owner.map_or(crate::sema::constraints::CallableApplicationScope::Invocation, crate::sema::constraints::CallableApplicationScope::Declaration);
        match self.type_constraints.source_list_from_end_indexes(owner) {
            Ok(indexes) => self.from_end_indexes.extend(indexes),
            Err(error) => self.error(body, &format!("literal index modes cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference),
        }
        self.local_inference.collecting = enclosing.collecting;
    }

    pub(super) fn defer_record_field_to_body_end(&mut self, expected: &Type, actual: &Type, contribution: Span) {
        self.local_inference.record_field_deferrals.push(RecordFieldDeferral { expected: expected.clone(), actual: actual.clone(), contribution });
    }

    pub(super) fn defer_pipeline_key_domain(&mut self, domain: crate::sema::sealed_operation::TypeDomain, subject: &Type, contribution: Span) -> bool {
        if !self.local_inference.collecting || !subject.contains_inference() { return false; }
        self.local_inference.pipeline_key_checks.push(PipelineKeyCheck { owner: self.stream_origin_owner, scope: self.constraint_scope(), domain, subject: subject.clone(), contribution });
        true
    }

    pub(super) fn record_nullable_storage_check(
        &mut self,
        seed: TypeVariableId,
        actual: &Type,
        contribution: Span,
    ) {
        self.local_inference.fixed_storage_checks.push(FixedStorageCheck {
            owner: self.stream_origin_owner,
            input: FixedStorageInput::NullableSeed { seed, actual: actual.clone() },
            contribution,
        });
    }

    pub(super) fn collecting_local_constraints(&self) -> bool {
        self.local_inference.collecting
    }

    pub(super) fn local_list_record_input_context(
        &self,
        expected: &Type,
        actual: &Type,
    ) -> Result<bool, crate::sema::constraints::ConstraintResolutionError> {
        if !expected.contains_inference() || !actual.contains_any() && !actual.contains_inference() { return Ok(false); }
        let Some(owner) = self.local_inference_owner() else { return Ok(false); };
        let expected = self.type_constraints.resolve(expected)?;
        let actual = self.type_constraints.resolve(actual)?;
        let (expected, actual) = match (&expected, &actual) {
            (Type::List(expected), Type::List(actual)) => (expected.as_ref(), actual.as_ref()),
            (Type::Inference(_), _) => (&expected, &actual),
            _ => return Ok(false),
        };
        if !matches!(expected, Type::Inference(_)) || !matches!(actual, Type::Record(_))
            || !actual.contains_any() || actual.contains_inference() || actual.contains_recovery()
            || actual.contains_builtin_parameter()
        { return Ok(false); }
        for inference in self.local_inference.bindings.values().filter(|inference| inference.owner == Some(owner)) {
            let Type::List(item) = &inference.ty else { continue; };
            if self.type_constraints.resolve(item)? == *expected { return Ok(true); }
        }
        Ok(false)
    }

    pub(super) fn prepare_local_record_input(
        &mut self,
        program: &ArenaProgram,
        expression: ExprId,
        expected: Option<&Type>,
        actual: Type,
    ) -> Type {
        let Some(expected) = expected else { return actual; };
        if !matches!(self.local_list_record_input_context(expected, &actual), Ok(true)) {
            return actual;
        }
        let Ok(Type::Inference(item)) = self.type_constraints.resolve(expected) else { return actual; };
        let Ok(level) = self.type_constraints.type_level(item) else { return actual; };
        let origins = &self.local_inference.aggregate_scopes.last().expect("a record producer owns its active scope").origins;
        let span = program.arena.expr_span(expression);
        let prepared = self.type_constraints.commit_constraint_transaction(|constraints| {
            let mut seeds = Vec::new();
            let mut expressions = Vec::new();
            let prepared = prepare_record_payloads(constraints, program, expression, &actual, origins, level, &mut seeds, &mut expressions);
            if !seeds.is_empty() {
                let Type::Record(fields) = &prepared else { unreachable!("a record producer prepares a record"); };
                constraints.bind_record(item, &crate::sema::constraints::RowShape {
                    fields: fields.as_ref().clone(),
                    tail: crate::sema::constraints::RowTail::Closed,
                }, span)?;
            }
            Ok::<_, crate::sema::constraints::ConstraintConflict>((prepared, seeds, expressions))
        });
        match prepared {
            Ok((prepared, seeds, expressions)) => {
                for (seed, contribution) in seeds {
                    self.local_inference.fixed_storage_checks.push(FixedStorageCheck {
                        owner: self.stream_origin_owner,
                        input: FixedStorageInput::NullPayload(seed),
                        contribution,
                    });
                }
                for (span, ty) in expressions { self.record_expr_type(span, ty); }
                prepared
            }
            Err(conflict) => {
                self.report_inferred_type_conflict(conflict);
                Type::Invalid
            }
        }
    }

    pub(super) fn prepared_nullable_seed(&self, ty: &Type) -> Option<TypeVariableId> {
        let Type::Optional(inner) = ty else {
            return None;
        };
        let Type::Inference(id) = inner.as_ref() else {
            return None;
        };
        self.local_inference
            .nullable_seed_cells
            .contains(id)
            .then_some(*id)
    }

    pub(super) fn constraint_probe(&mut self) -> Self {
        let checked_declarations = std::mem::take(&mut self.checked_declarations);
        let resolved_type_expressions = std::mem::take(&mut self.resolved_type_expressions);
        let block_exit_bindings = std::mem::take(&mut self.block_exit_bindings);
        let expr_types = std::mem::take(&mut self.expr_types);
        let binary_operators = std::mem::take(&mut self.binary_operators);
        let stream_expr_origins = std::mem::take(&mut self.stream_expr_origins);
        let stream_stmt_origins = std::mem::take(&mut self.stream_stmt_origins);
        let proc_return_sites = std::mem::take(&mut self.proc_return_sites);
        let stream_stmt_results = std::mem::take(&mut self.stream_stmt_results);
        let projections = std::mem::take(&mut self.projections);
        let record_constructor_instances = std::mem::take(&mut self.record_constructor_instances);
        let checked_schema_origins = std::mem::take(&mut self.checked_schema_origins);
        let export_schema_alternatives = std::mem::take(&mut self.export_schema_alternatives);
        let requirement_targets = std::mem::take(&mut self.requirement_targets);
        let requirement_expected_targets = std::mem::take(&mut self.requirement_expected_targets);
        let condition_proofs = std::mem::take(&mut self.condition_proofs);
        let proven_nonnull_fallback_receivers =
            std::mem::take(&mut self.proven_nonnull_fallback_receivers);
        let static_callable_aliases = std::mem::take(&mut self.static_callable_aliases);
        let typed_callable_calls = std::mem::take(&mut self.typed_callable_calls);
        let selected_function_calls = std::mem::take(&mut self.selected_function_calls);
        let selected_function_value_references = std::mem::take(&mut self.selected_function_value_references);
        let pending_call_instantiations = std::mem::take(&mut self.pending_call_instantiations);
        let scheme_callable_calls = std::mem::take(&mut self.scheme_callable_calls);
        let call_instantiations = std::mem::take(&mut self.call_instantiations);
        let prepared_function_call_contracts =
            std::mem::take(&mut self.prepared_function_call_contracts);
        let diagnostics = std::mem::take(&mut self.diagnostics);
        let annotation_facts = std::mem::take(&mut self.annotation_facts);
        let reveal_types = std::mem::take(&mut self.reveal_types);
        let stream_stage_types = std::mem::take(&mut self.stream_stage_types);
        let statement_positions = std::mem::take(&mut self.statement_positions);
        let pattern_test_types = std::mem::take(&mut self.pattern_test_types);
        let assertion_effect_spans = std::mem::take(&mut self.assertion_effect_spans);
        let statement_expression_spans = std::mem::take(&mut self.statement_expression_spans);
        let propagating_statements = std::mem::take(&mut self.propagating_statements);
        let membership_migration_spans = std::mem::take(&mut self.membership_migration_spans);
        let standard_call_spans = std::mem::take(&mut self.standard_call_spans);
        let statically_resolved_call_spans =
            std::mem::take(&mut self.statically_resolved_call_spans);
        let api_calls = std::mem::take(&mut self.api_calls);
        let argument_bindings = std::mem::take(&mut self.argument_bindings);
        let definitely_exiting_block_spans =
            std::mem::take(&mut self.definitely_exiting_block_spans);
        let checked_bindings = std::mem::take(&mut self.local_inference.checked_bindings);
        let aggregate_scopes = std::mem::take(&mut self.local_inference.aggregate_scopes);
        let constructor_producers = std::mem::take(&mut self.local_inference.constructor_producers);
        let probe = self.clone();
        self.checked_declarations = checked_declarations;
        self.resolved_type_expressions = resolved_type_expressions;
        self.block_exit_bindings = block_exit_bindings;
        self.expr_types = expr_types;
        self.binary_operators = binary_operators;
        self.stream_expr_origins = stream_expr_origins;
        self.stream_stmt_origins = stream_stmt_origins;
        self.proc_return_sites = proc_return_sites;
        self.stream_stmt_results = stream_stmt_results;
        self.projections = projections;
        self.record_constructor_instances = record_constructor_instances;
        self.checked_schema_origins = checked_schema_origins;
        self.export_schema_alternatives = export_schema_alternatives;
        self.requirement_targets = requirement_targets;
        self.requirement_expected_targets = requirement_expected_targets;
        self.condition_proofs = condition_proofs;
        self.proven_nonnull_fallback_receivers = proven_nonnull_fallback_receivers;
        self.static_callable_aliases = static_callable_aliases;
        self.typed_callable_calls = typed_callable_calls;
        self.selected_function_calls = selected_function_calls;
        self.selected_function_value_references = selected_function_value_references;
        self.pending_call_instantiations = pending_call_instantiations;
        self.scheme_callable_calls = scheme_callable_calls;
        self.call_instantiations = call_instantiations;
        self.prepared_function_call_contracts = prepared_function_call_contracts;
        self.diagnostics = diagnostics;
        self.annotation_facts = annotation_facts;
        self.reveal_types = reveal_types;
        self.stream_stage_types = stream_stage_types;
        self.statement_positions = statement_positions;
        self.pattern_test_types = pattern_test_types;
        self.assertion_effect_spans = assertion_effect_spans;
        self.statement_expression_spans = statement_expression_spans;
        self.propagating_statements = propagating_statements;
        self.membership_migration_spans = membership_migration_spans;
        self.standard_call_spans = standard_call_spans;
        self.statically_resolved_call_spans = statically_resolved_call_spans;
        self.api_calls = api_calls;
        self.argument_bindings = argument_bindings;
        self.definitely_exiting_block_spans = definitely_exiting_block_spans;
        self.local_inference.checked_bindings = checked_bindings;
        self.local_inference.aggregate_scopes = aggregate_scopes;
        self.local_inference.constructor_producers = constructor_producers;
        probe
    }

    pub(super) fn local_binding_expectation(
        &mut self,
        program: &ArenaProgram,
        target: BindingTargetId,
        initializer: ArenaExprOrRun,
        mutable: bool,
        span: Span,
    ) -> Option<Type> {
        let aggregate = self.boundary.current_return.is_some()
            && (matches!(initializer, ArenaExprOrRun::Expr(expression) if matches!(program.arena.expr_kind(expression), ArenaExprKind::Record(_)))
                || matches!(local_seed_kind(program, target, initializer, mutable), Some(LocalSeed::Aggregate)));
        if aggregate {
            self.local_inference.aggregate_scopes.push(AggregateSeedScope {
                initializer: super::expr::expr_or_run_span_arena(program, initializer),
                origins: BTreeMap::new(),
                open_spread_override: true,
            });
        }
        if let Some(inference) = self.local_inference.bindings.get(&span) {
            return self.type_constraints.resolve(&inference.ty).ok();
        }
        if aggregate { return None; }
        if self.boundary.current_return.is_none()
            || !self.local_inference.seeds.contains(&span)
        {
            return None;
        }
        let seed = local_seed_kind(program, target, initializer, mutable)?;
        let eligible = match seed {
            LocalSeed::Map => empty_map_call_receiver(program, initializer).is_some_and(|base| matches!(self.lookup_value_binding_for_expr(program, base), super::ValueBindingLookup::NoSite)),
            LocalSeed::Set => self.has_unshadowed_empty_set(program, initializer),
            _ => false,
        };
        if !eligible { return None; }
        let origin = super::expr::expr_or_run_span_arena(program, initializer);
        let variable = self.fresh_local_inference_type(origin);
        self.type_constraints.require_map_key(&variable, origin).expect("a fresh factory key belongs to its local inference owner");
        let mut holes = vec![variable.clone()];
        let ty = match seed {
            LocalSeed::Map => {
                let value = self.fresh_local_inference_type(origin);
                holes.push(value.clone());
                Type::Map(Box::new(variable), Box::new(value))
            }
            LocalSeed::Set => Type::Set(Box::new(variable)),
            _ => unreachable!("only actual empty factories seed their result before checking"),
        };
        self.local_inference.bindings.insert(span, LocalBindingInference { ty: ty.clone(), holes, owner: self.local_inference_owner(), initializer: origin });
        self.type_constraints.resolve(&ty).ok()
    }

    pub(super) fn begin_record_constructor_scope(&mut self, program: &ArenaProgram, expression: ExprId) -> bool {
        let span = program.arena.expr_span(expression);
        if self.boundary.current_return.is_none()
            || !matches!(program.arena.expr_kind(expression), ArenaExprKind::Record(_))
            || self.local_inference.aggregate_scopes.last().is_some_and(|scope| scope.initializer.source_id == span.source_id && scope.initializer.start() <= span.start() && span.end() <= scope.initializer.end())
        { return false; }
        self.local_inference.aggregate_scopes.push(AggregateSeedScope { initializer: span, origins: BTreeMap::new(), open_spread_override: false });
        true
    }

    pub(super) fn finish_record_constructor_scope(&mut self, program: &ArenaProgram, expression: ExprId) {
        let scope = self.local_inference.aggregate_scopes.pop().expect("the checked record owns its constructor scope");
        assert_eq!(scope.initializer, program.arena.expr_span(expression));
        self.record_overwritten_constructor_producers(program, expression, &scope.origins, false);
    }

    pub(super) fn local_aggregate_record_fields(
        &self,
        span: Span,
    ) -> Option<BTreeMap<super::Name, Option<ExprId>>> {
        self.local_inference.aggregate_scopes.last().filter(|scope| {
            scope.initializer.source_id == span.source_id
                && scope.initializer.start() <= span.start()
                && span.end() <= scope.initializer.end()
        }).map(|_| BTreeMap::new())
    }

    pub(super) fn local_aggregate_spread_fields(
        &self,
        span: Span,
    ) -> Option<BTreeMap<super::Name, Option<ExprId>>> {
        match self.local_inference.aggregate_scopes.last()?.origins.get(&span)? {
            FreshAggregateOrigin::Record(fields) => Some(fields.clone()),
            FreshAggregateOrigin::List(_) => None,
        }
    }

    pub(super) fn record_local_aggregate_fields(
        &mut self,
        span: Span,
        fields: BTreeMap<super::Name, Option<ExprId>>,
    ) {
        if let Some(scope) = self.local_inference.aggregate_scopes.last_mut() {
            scope.origins.insert(span, FreshAggregateOrigin::Record(fields));
        }
    }

    pub(super) fn record_local_aggregate_list(&mut self, span: Span, range: ArenaListElementRange) {
        if self.local_aggregate_record_fields(span).is_some()
            && let Some(scope) = self.local_inference.aggregate_scopes.last_mut()
        {
            scope.origins.insert(span, FreshAggregateOrigin::List(range));
        }
    }

    pub(super) fn is_checked_empty_map_constructor(&self, program: &ArenaProgram, expression: ExprId) -> bool {
        matches!(program.arena.expr_kind(expression), ArenaExprKind::Call { callee, args } if args.is_empty()
            && matches!(program.arena.expr_kind(callee), ArenaExprKind::Field { base, .. } if matches!(program.arena.expr_kind(base), ArenaExprKind::Ident(_))))
            && self.api_calls.get(&program.arena.expr_span(expression)).is_some_and(|call| {
                call.receiver.is_none() && call.params.is_empty() && call.argument_slots.is_empty()
                    && call.sig.pure && call.sig.effects.is_empty()
                    && super::api_spec().module_overloads("map", "empty").is_some_and(|signatures| signatures.iter().any(|signature| std::ptr::eq(signature, call.sig)))
            })
    }

    pub(super) fn nonmaterial_constructor_producers(&self) -> &BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor> {
        &self.local_inference.constructor_producers
    }

    fn record_overwritten_constructor_producers(
        &mut self,
        program: &ArenaProgram,
        expression: ExprId,
        origins: &BTreeMap<Span, FreshAggregateOrigin>,
        discarded: bool,
    ) {
        if !origins.contains_key(&program.arena.expr_span(expression)) {
            return;
        }
        let mut candidates = BTreeMap::new();
        collect_empty_constructors(program, expression, &mut candidates);
        candidates.retain(|expression, kind| {
            self.expr_types.get_expr(program, *expression).is_some_and(|ty| ty.contains_recovery() || ty.contains_inference())
                && (*kind != crate::sema::schemes::NonmaterialConstructor::EmptyMap || self.is_checked_empty_map_constructor(program, *expression))
        });
        let mut surviving = BTreeSet::new();
        if !discarded { collect_surviving_empty_constructors(program, expression, origins, &candidates, &mut surviving); }
        for (&expression, &kind) in &candidates {
            if !surviving.contains(&expression) { self.local_inference.constructor_producers.insert(expression, kind); }
        }
        retain_nonmaterial_record_producers(program, expression, origins, &mut self.local_inference.constructor_producers);
    }

    pub(super) fn begin_argument_aggregate(&mut self, program: &ArenaProgram, expression: ExprId, expected: &Type) -> bool {
        if self.boundary.current_return.is_none()
            || self.local_inference_owner().is_none()
            || !matches!(program.arena.expr_kind(expression), ArenaExprKind::Record(_))
            || !contains_fresh_empty_list(program, expression)
            || !matches!(self.type_constraints.resolve(expected), Ok(Type::Inference(_)))
        { return false; }
        self.local_inference.aggregate_scopes.push(AggregateSeedScope {
            initializer: program.arena.expr_span(expression),
            origins: BTreeMap::new(),
            open_spread_override: true,
        });
        true
    }

    pub(super) fn finish_argument_aggregate(&mut self, program: &ArenaProgram, expression: ExprId, actual: Type) -> Type {
        let origin = program.arena.expr_span(expression);
        let scope = self.local_inference.aggregate_scopes.pop().expect("an argument aggregate owns its origin scope");
        assert_eq!(scope.initializer, origin);
        self.record_overwritten_constructor_producers(program, expression, &scope.origins, false);
        let mut holes = Vec::new();
        let ty = self.materialize_fresh_aggregate(program, expression, &actual, std::slice::from_ref(&actual), &scope.origins, &mut holes);
        if holes.is_empty() { return actual; }
        let inference = LocalBindingInference { ty: ty.clone(), holes, owner: self.local_inference_owner(), initializer: origin };
        self.local_inference.bindings.insert(origin, inference);
        self.record_expr_type(origin, ty.clone());
        ty
    }

    fn local_inference_owner(&self) -> Option<super::EffectDeclarationId> {
        self.stream_origin_owner.filter(|owner| {
            self.declaration_inference.pending(super::FunctionDeclarationId::new(*owner)).is_some()
        })
    }

    pub(super) fn validate_local_inference(
        &mut self,
        owner: super::EffectDeclarationId,
        component: &BTreeSet<super::EffectDeclarationId>,
        formals: &[Type],
    ) -> bool {
        let mut failures = self.local_inference.bindings.iter().filter_map(|(&binding, inference)| {
            if inference.owner != Some(owner) { return None; }
            match self.type_constraints.unresolved_local_holes_are_input_bound(owner, component, &inference.holes, formals) {
                Ok(true) => None,
                Ok(false) => Some((binding, inference.initializer, LocalInferenceFailure::Unbound)),
                Err(error) => Some((binding, inference.initializer, LocalInferenceFailure::Resolution(error))),
            }
        }).collect::<Vec<_>>();
        let domains = self.local_inference.bindings.iter().filter(|(_, inference)| inference.owner == Some(owner))
            .map(|(&binding, inference)| (binding, inference.initializer, self.type_constraints.resolve(&inference.ty)))
            .collect::<Vec<_>>();
        let mut valid = true;
        for (binding, initializer, result) in domains {
            let ty = match result {
                Ok(ty) => ty,
                Err(error) => {
                    failures.push((binding, initializer, LocalInferenceFailure::Resolution(error)));
                    continue;
                }
            };
            match ty {
                Type::Map(key, _) if !key.is_map_key() && !key.is_recovery() && !key.contains_inference() => {
                    self.error(initializer, &format!("unsupported Map key type {key}"), DiagnosticCode::CheckMapKey);
                    valid = false;
                }
                Type::Set(element) if !element.is_map_key() && !element.is_recovery() && !element.contains_inference() => {
                    self.require_set_element_type(&element, initializer);
                    valid = false;
                }
                _ => {}
            }
        }
        valid &= failures.is_empty();
        for (binding, initializer, failure) in failures {
            if !self.diagnostics.iter().any(|diagnostic| matches!(diagnostic.code, Some(DiagnosticCode::CheckLocalInference | DiagnosticCode::CheckTypeSize))
                && diagnostic.labels.iter().any(|label| label.span == initializer))
            {
                let (message, label, code) = match failure {
                    LocalInferenceFailure::Unbound =>
                        ("local type needs an annotation", "no unique concrete type or input relationship is established for this initializer", DiagnosticCode::CheckLocalInference),
                    LocalInferenceFailure::Resolution(crate::sema::constraints::ConstraintResolutionError::ForeignVariable) =>
                        ("local type cannot be established", "inference variables must belong to one bounded checking problem", DiagnosticCode::CheckLocalInference),
                    LocalInferenceFailure::Resolution(crate::sema::constraints::ConstraintResolutionError::TypeDepth) =>
                        ("local type cannot be established", "type inference exceeds the supported nesting depth", DiagnosticCode::CheckLocalInference),
                    LocalInferenceFailure::Resolution(crate::sema::constraints::ConstraintResolutionError::TypeSize) =>
                        ("local type cannot be established", "type inference exceeds the supported size", DiagnosticCode::CheckTypeSize),
                };
                self.diagnostics.push(Diagnostic::error(message).with_code(code)
                    .with_label(Label::primary(initializer, label)));
            }
            self.local_inference.checked_bindings.insert(binding, Type::Invalid);
        }
        valid
    }

    fn fresh_local_inference_type(&mut self, origin: Span) -> Type {
        let level = self.stream_origin_owner
            .and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)))
            .map_or(0, super::PendingFunctionSig::solver_level);
        self.type_constraints.fresh_at_level(origin, level)
    }

    pub(super) fn materialize_open_override(&mut self, program: &ArenaProgram, value: ExprId, ty: &Type) -> Type {
        let span = program.arena.expr_span(value);
        let Some(scope) = self.local_inference.aggregate_scopes.last().filter(|scope| scope.open_spread_override) else { return ty.clone() };
        if !(scope.initializer.source_id == span.source_id && scope.initializer.start() <= span.start() && span.end() <= scope.initializer.end()) { return ty.clone(); }
        let origins = scope.origins.clone();
        self.materialize_fresh_aggregate(program, value, ty, std::slice::from_ref(ty), &origins, &mut Vec::new())
    }

    fn materialize_fresh_aggregate(
        &mut self,
        program: &ArenaProgram,
        expression: ExprId,
        ordinary: &Type,
        source_types: &[Type],
        origins: &BTreeMap<Span, FreshAggregateOrigin>,
        holes: &mut Vec<Type>,
    ) -> Type {
        if source_types.iter().any(|ty| matches!(ty, Type::Any)) {
            return ordinary.clone();
        }
        let span = program.arena.expr_span(expression);
        let materialized = match (origins.get(&span), ordinary) {
            (Some(FreshAggregateOrigin::List(range)), Type::List(item)) if range.is_empty() => {
                if **item == Type::Unknown
                    && !source_types.iter().any(|ty| matches!(ty, Type::List(item) if **item == Type::Any))
                {
                    let variable = self.fresh_local_inference_type(span);
                    holes.push(variable.clone());
                    Type::List(Box::new(variable))
                } else {
                    ordinary.clone()
                }
            }
            (Some(FreshAggregateOrigin::Record(selected)), Type::Record(fields)) => {
                let mut fields = fields.as_ref().clone();
                for (name, selected) in selected {
                    if let Some(expression) = selected
                        && let Some(ty) = fields.get(name).cloned()
                    {
                        let source_types = source_types.iter().filter_map(|source_type| match source_type {
                            Type::Record(fields) => fields.get(name).cloned(),
                            _ => None,
                        }).collect::<Vec<_>>();
                        fields.insert(*name, self.materialize_fresh_aggregate(program, *expression, &ty, &source_types, origins, holes));
                    }
                }
                Type::Record(Composite::new(fields))
            }
            (Some(FreshAggregateOrigin::List(range)), Type::List(item)) => {
                let elements = program.arena.list_elements(*range).collect::<Vec<_>>();
                let mut item_source_types = source_types.iter().filter_map(|source_type| match source_type {
                    Type::List(item) => Some(item.as_ref().clone()),
                    _ => None,
                }).collect::<Vec<_>>();
                for element in &elements {
                    if let Some(ty) = self.expr_types.get(&program.arena.expr_span(element.value)) {
                        if element.splice_span.is_some() {
                            if let Type::List(item) = ty { item_source_types.push(item.as_ref().clone()); }
                        } else {
                            item_source_types.push(ty.clone());
                        }
                    }
                }
                let mut contributions = Vec::new();
                for element in &elements {
                    let child_span = program.arena.expr_span(element.value);
                    let Some(ty) = self.expr_types.get(&child_span).cloned() else { continue };
                    let ty = if element.splice_span.is_none() {
                        self.materialize_fresh_aggregate(program, element.value, &ty, &item_source_types, origins, holes)
                    } else if let Type::List(item) = ty {
                        *item
                    } else {
                        continue;
                    };
                    contributions.push((child_span, ty));
                }
                if let Some((_, inferred)) = contributions.iter().find(|(_, ty)| ty.contains_inference()) {
                    let inferred = inferred.clone();
                    for (span, actual) in &contributions { self.expect_type(&inferred, actual, *span); }
                    Type::List(Box::new(inferred))
                } else {
                    Type::List(item.clone())
                }
            }
            _ => ordinary.clone(),
        };
        if materialized != *ordinary {
            self.record_expr_type(span, materialized.clone());
        }
        materialized
    }

    fn has_unshadowed_empty_set(
        &self,
        program: &ArenaProgram,
        initializer: ArenaExprOrRun,
    ) -> bool {
        empty_set_call_receiver(program, initializer).is_some_and(|base| {
            matches!(
                self.lookup_value_binding_for_expr(program, base),
                super::ValueBindingLookup::NoSite
            )
        })
    }

    pub(super) fn resolve_local_tail_type(
        &mut self,
        ty: Type,
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        self.resolve_local_tail_type_with_expectation(
            ty,
            expected.map(super::types::TypeExpectation::Required),
            span,
        )
    }

    pub(super) fn resolve_local_tail_type_with_expectation(
        &mut self,
        ty: Type,
        expectation: Option<super::types::TypeExpectation<'_>>,
        span: Span,
    ) -> Type {
        let expected = expectation.map(super::types::TypeExpectation::context);
        let resolved = self.type_constraints.resolve(&ty).unwrap_or(Type::Invalid);
        if resolved.contains_inference()
            && let Some(expected) = expected
        {
            let context = if resolved.is_result() {
                expected
            } else {
                expected.result_ok().unwrap_or(expected)
            };
            if !expectation
                .is_some_and(|expectation| expectation.accepts_optional_branch(&resolved))
                && !self.defer_optional_assignment(context, &resolved, span)
            {
                self.expect_type(context, &resolved, span);
            }
        }
        self.type_constraints
            .resolve(&resolved)
            .unwrap_or(Type::Invalid)
    }

    pub(super) fn defer_optional_assignment(&mut self, expected: &Type, actual: &Type, span: Span) -> bool {
        use crate::sema::arguments::{ArgumentParameterLayout, StaticArgumentKind};
        use crate::sema::callable_application::{CallableApplicationArgument, KnownArgumentParameter, KnownCallArguments};
        let (Ok(expected), Ok(actual)) = (self.type_constraints.resolve(expected), self.type_constraints.resolve(actual)) else { return false };
        if !matches!(actual, Type::Inference(_)) || self.type_constraints.is_present_only_variable(&actual) { return false; }
        if !matches!(expected, Type::Optional(_)) { return false; }
        let owner = self.constraint_scope();
        let relationship = KnownCallArguments {
            parameters: vec![KnownArgumentParameter { layout: ArgumentParameterLayout { name: crate::symbol::Name::intern("value"), defaulted: false, rest: false }, ty: expected }].into(),
            arguments: vec![CallableApplicationArgument { kind: StaticArgumentKind::Positional, ty: actual, span }].into(),
            span,
        };
        match self.type_constraints.register_assignment_requirement(owner, relationship) {
            Ok(_) => {
                self.local_inference.deferred_optional_assignments += 1;
                true
            }
            Err(error) => {
                self.error(span, &format!("known argument relationship failed: {error}"), DiagnosticCode::CheckCallableMismatch);
                true
            }
        }
    }

    pub(super) fn record_checked_local_binding(
        &mut self,
        program: &ArenaProgram,
        target: BindingTargetId,
        span: Span,
        ty: &Type,
    ) {
        if matches!(program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name != "_")
        {
            self.local_inference
                .checked_bindings
                .insert(span, ty.clone());
        }
    }

    pub(super) fn infer_local_binding(
        &mut self,
        program: &ArenaProgram,
        target: BindingTargetId,
        initializer: ArenaExprOrRun,
        mutable: bool,
        span: Span,
        ordinary: Type,
    ) -> Type {
        if self.boundary.current_return.is_none() {
            return ordinary;
        }
        let aggregate_scope = if self.local_inference.aggregate_scopes.last().is_some_and(|scope| scope.initializer == super::expr::expr_or_run_span_arena(program, initializer)) {
            let scope = self.local_inference.aggregate_scopes.pop().expect("the matching initializer owns its origin scope");
            if let ArenaExprOrRun::Expr(expression) = initializer {
                let discarded = matches!(program.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name == "_");
                self.record_overwritten_constructor_producers(program, expression, &scope.origins, discarded);
            }
            Some(scope)
        } else { None };
        let Some(seed) = local_seed_kind(program, target, initializer, mutable) else {
            return ordinary;
        };
        if matches!(seed, LocalSeed::Map) {
            let has_unshadowed_empty_map = empty_map_call_receiver(program, initializer)
                .is_some_and(|base| {
                    matches!(
                        self.lookup_value_binding_for_expr(program, base),
                        super::ValueBindingLookup::NoSite
                    )
                });
            if !has_unshadowed_empty_map || !matches!(ordinary, Type::Map(_, _)) {
                return ordinary;
            }
        }
        if matches!(seed, LocalSeed::Set)
            && (!self.has_unshadowed_empty_set(program, initializer)
                || !matches!(ordinary, Type::Set(_)))
        {
            return ordinary;
        }
        let inference = if let Some(inference) = self.local_inference.bindings.get(&span) {
            inference.clone()
        } else if matches!(seed, LocalSeed::Aggregate) {
            let origin = super::expr::expr_or_run_span_arena(program, initializer);
            let scope = aggregate_scope.expect("aggregate seed retains its checked origins");
            let ArenaExprOrRun::Expr(expression) = initializer else { unreachable!() };
            let mut holes = Vec::new();
            let ty = self.materialize_fresh_aggregate(program, expression, &ordinary, std::slice::from_ref(&ordinary), &scope.origins, &mut holes);
            if holes.is_empty() { return ordinary; }
            let inference = LocalBindingInference { ty, holes, owner: self.local_inference_owner(), initializer: origin };
            self.local_inference.bindings.insert(span, inference.clone());
            inference
        } else {
            let origin = super::expr::expr_or_run_span_arena(program, initializer);
            let variable = self.fresh_local_inference_type(origin);
            let mut holes = vec![variable.clone()];
            let ty = match seed {
                LocalSeed::List => Type::List(Box::new(variable)),
                LocalSeed::Nullable => Type::Optional(Box::new(variable)),
                LocalSeed::Map => {
                    let value = self.fresh_local_inference_type(origin);
                    holes.push(value.clone());
                    Type::Map(Box::new(variable), Box::new(value))
                }
                LocalSeed::Set => Type::Set(Box::new(variable)),
                LocalSeed::Aggregate => unreachable!(),
            };
            let inference = LocalBindingInference { ty, holes, owner: self.local_inference_owner(), initializer: origin };
            self.local_inference.bindings.insert(span, inference.clone());
            inference
        };
        let raw = inference.ty;
        if !matches!(seed, LocalSeed::Nullable) {
            self.record_expr_type(inference.initializer, raw.clone());
        }
        self.local_inference.checked_bindings.insert(span, raw.clone());
        if matches!(&seed, LocalSeed::Nullable)
            && self.local_inference.seeds.contains(&span)
            && let Type::Optional(inner) = &raw
            && let Type::Inference(id) = inner.as_ref()
        {
            self.local_inference.nullable_seed_cells.insert(*id);
        }
        if !self.local_inference.collecting {
            let resolved = self.type_constraints.resolve(&raw).unwrap_or(Type::Invalid);
            if inference.owner.is_none()
                && inference.holes.iter().any(|hole| self.type_constraints.resolve(hole).map_or(true, |ty| ty.contains_inference()))
            {
                self.diagnostics.push(
                    Diagnostic::error("local type needs an annotation")
                        .with_code(DiagnosticCode::CheckLocalInference)
                        .with_label(Label::primary(
                            super::expr::expr_or_run_span_arena(program, initializer),
                            "no unique concrete type is established for this initializer",
                        )),
                );
                self.local_inference
                    .checked_bindings
                    .insert(span, Type::Invalid);
                return Type::Invalid;
            }
            if matches!(seed, LocalSeed::Map) {
                self.record_expr_type(
                    super::expr::expr_or_run_span_arena(program, initializer),
                    resolved.clone(),
                );
            }
            if matches!(seed, LocalSeed::Set)
                && let Type::Set(element) = &resolved
            {
                self.require_set_element_type(
                    element,
                    super::expr::expr_or_run_span_arena(program, initializer),
                );
                self.record_expr_type(
                    super::expr::expr_or_run_span_arena(program, initializer),
                    resolved.clone(),
                );
            }
            self.local_inference.checked_bindings.insert(span, resolved);
        }
        raw
    }
}

enum LocalSeed {
    List,
    Nullable,
    Map,
    Set,
    Aggregate,
}

pub(super) fn finalize_type(
    constraints: &crate::sema::constraints::TypeConstraints,
    ty: &mut Type,
    span: Span,
    reported: &mut BTreeSet<Span>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match constraints.resolve_in_place(ty) {
        Ok(()) if !ty.contains_inference() => {}
        Ok(()) => {
            let origins = constraints.unresolved(ty).unwrap_or_default();
            let new_origins = origins
                .into_iter()
                .filter(|origin| reported.insert(*origin))
                .collect::<Vec<_>>();
            if !new_origins.is_empty() {
                let mut diagnostic = Diagnostic::error("material type needs an annotation")
                    .with_code(DiagnosticCode::CheckLocalInference)
                    .with_label(Label::primary(
                        span,
                        "no unique concrete type is established for this value",
                    ));
                for origin in new_origins {
                    diagnostic = diagnostic
                        .with_label(Label::secondary(origin, "type inference started here"));
                }
                diagnostics.push(diagnostic);
            }
            *ty = Type::Invalid;
        }
        Err(_) => {
            if reported.insert(span) {
                diagnostics.push(
                    Diagnostic::error("type inference cannot publish this contract")
                        .with_code(DiagnosticCode::CheckLocalInference)
                        .with_label(Label::primary(
                            span,
                            "inference variables must belong to one bounded checking problem",
                        )),
                );
            }
            *ty = Type::Invalid;
        }
    }
}

fn local_seed_kind(
    program: &ArenaProgram,
    target: BindingTargetId,
    initializer: ArenaExprOrRun,
    mutable: bool,
) -> Option<LocalSeed> {
    let ArenaBindingTargetKind::Name(name) = program.arena.binding_target(target).kind else {
        return None;
    };
    if name == "_" {
        return None;
    }
    let ArenaExprOrRun::Expr(expression) = initializer else {
        return None;
    };
    match program.arena.expr_kind(expression) {
        ArenaExprKind::List(elements) if elements.is_empty() => Some(LocalSeed::List),
        ArenaExprKind::Null if mutable => Some(LocalSeed::Nullable),
        ArenaExprKind::Record(_) | ArenaExprKind::List(_)
            if contains_fresh_empty_list(program, expression) => Some(LocalSeed::Aggregate),
        _ if empty_map_call(program, initializer) => Some(LocalSeed::Map),
        _ if mutable && empty_set_call_receiver(program, initializer).is_some() => {
            Some(LocalSeed::Set)
        }
        _ => None,
    }
}

fn collect_empty_constructors(program: &ArenaProgram, expression: ExprId, output: &mut BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor>) {
    match program.arena.expr_kind(expression) {
        ArenaExprKind::List(elements) if elements.is_empty() => { output.insert(expression, crate::sema::schemes::NonmaterialConstructor::EmptyList); }
        ArenaExprKind::List(elements) => for element in program.arena.list_elements(elements) {
            if element.splice_span.is_none() { collect_empty_constructors(program, element.value, output); }
        },
        ArenaExprKind::Record(fields) => for field in program.arena.record_fields(fields) {
            match field.kind {
                ArenaRecordFieldKind::Named { value, .. } | ArenaRecordFieldKind::Spread { expr: value, .. } => collect_empty_constructors(program, value, output),
                _ => {}
            }
        },
        ArenaExprKind::Call { args, .. } if args.is_empty() => { output.insert(expression, crate::sema::schemes::NonmaterialConstructor::EmptyMap); }
        _ => {}
    }
}

fn collect_surviving_empty_constructors(
    program: &ArenaProgram,
    expression: ExprId,
    origins: &BTreeMap<Span, FreshAggregateOrigin>,
    candidates: &BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor>,
    output: &mut BTreeSet<ExprId>,
) {
    if candidates.contains_key(&expression) { output.insert(expression); return; }
    match origins.get(&program.arena.expr_span(expression)) {
        Some(FreshAggregateOrigin::List(elements)) if elements.is_empty() => { output.insert(expression); }
        Some(FreshAggregateOrigin::List(elements)) => for element in program.arena.list_elements(*elements) {
            if element.splice_span.is_none() { collect_surviving_empty_constructors(program, element.value, origins, candidates, output); }
        },
        Some(FreshAggregateOrigin::Record(fields)) => for expression in fields.values().flatten() {
            collect_surviving_empty_constructors(program, *expression, origins, candidates, output);
        },
        None => {}
    }
}

fn retain_nonmaterial_record_producers(
    program: &ArenaProgram,
    expression: ExprId,
    origins: &BTreeMap<Span, FreshAggregateOrigin>,
    constructors: &mut BTreeMap<ExprId, crate::sema::schemes::NonmaterialConstructor>,
) {
    let crate::syntax::arena::ArenaExprKind::Record(fields) = program.arena.expr_kind(expression) else { return };
    for field in program.arena.record_fields(fields) {
        if let ArenaRecordFieldKind::Named { value, .. } | ArenaRecordFieldKind::Spread { expr: value, .. } = field.kind {
            retain_nonmaterial_record_producers(program, value, origins, constructors);
        }
    }
    if let Some(FreshAggregateOrigin::Record(fields)) = origins.get(&program.arena.expr_span(expression))
        && fields.values().flatten().any(|expression| constructors.contains_key(expression))
    {
        constructors.insert(expression, crate::sema::schemes::NonmaterialConstructor::Record);
    }
}

fn contains_fresh_empty_list(program: &ArenaProgram, expression: ExprId) -> bool {
    match program.arena.expr_kind(expression) {
        ArenaExprKind::List(elements) => elements.is_empty() || program.arena.list_elements(elements)
            .any(|element| element.splice_span.is_none() && contains_fresh_empty_list(program, element.value)),
        ArenaExprKind::Record(fields) => program.arena.record_fields(fields).iter().any(|field| match field.kind {
            ArenaRecordFieldKind::Named { value, .. } | ArenaRecordFieldKind::Spread { expr: value, .. } => contains_fresh_empty_list(program, value),
            _ => false,
        }),
        _ => false,
    }
}

pub(super) fn empty_map_call(program: &ArenaProgram, initializer: ArenaExprOrRun) -> bool {
    empty_map_call_receiver(program, initializer).is_some()
}

fn empty_map_call_receiver(
    program: &ArenaProgram,
    initializer: ArenaExprOrRun,
) -> Option<crate::syntax::arena::ExprId> {
    empty_module_empty_call_receiver(program, initializer, "map")
}

fn empty_set_call_receiver(
    program: &ArenaProgram,
    initializer: ArenaExprOrRun,
) -> Option<crate::syntax::arena::ExprId> {
    empty_module_empty_call_receiver(program, initializer, "set")
}

fn empty_module_empty_call_receiver(
    program: &ArenaProgram,
    initializer: ArenaExprOrRun,
    module: &str,
) -> Option<crate::syntax::arena::ExprId> {
    let ArenaExprOrRun::Expr(expression) = initializer else {
        return None;
    };
    let ArenaExprKind::Call { callee, args } = program.arena.expr_kind(expression) else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let ArenaExprKind::Field { base, name } = program.arena.expr_kind(callee) else {
        return None;
    };
    (name == "empty"
        && matches!(program.arena.expr_kind(base), ArenaExprKind::Ident(name) if name == module))
        .then_some(base)
}

pub(super) fn finalize_callable(
    constraints: &crate::sema::constraints::TypeConstraints,
    callable: &mut crate::sema::types::CallableType,
    span: Span,
    reported: &mut BTreeSet<Span>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for parameter in &mut callable.params {
        finalize_type(constraints, &mut parameter.ty, span, reported, diagnostics);
    }
    finalize_type(
        constraints,
        &mut callable.return_ty,
        span,
        reported,
        diagnostics,
    );
}

pub(super) fn finalize_projection(
    constraints: &crate::sema::constraints::TypeConstraints,
    projection: &mut crate::sema::projection::CheckedProjection,
    span: Span,
    reported: &mut BTreeSet<Span>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    finalize_type(
        constraints,
        &mut projection.value_type,
        span,
        reported,
        diagnostics,
    );
    match &mut projection.callable {
        Some(crate::sema::types::ModuleExportType::Value { ty, .. }) => {
            finalize_type(constraints, ty, span, reported, diagnostics)
        }
        Some(
            crate::sema::types::ModuleExportType::Callable { sig, .. },
        ) => finalize_callable(constraints, sig, span, reported, diagnostics),
        Some(crate::sema::types::ModuleExportType::GenericCallable { .. }) => {}
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{SourceId, SourceMap};
    use crate::syntax::arena::{ArenaFunctionDef, BlockId};
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    fn with_checked_local_source(source: &str, check: impl FnOnce(&super::super::CheckOutput)) {
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("main.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let arena = Arc::new(parsed.arena);
        let sources = Arc::new(sources);
        let _symbols = arena.symbol_owner().enter();
        let session = super::super::CheckSession::new(Arc::clone(&arena), sources);
        let view = session.view_for_root(arena.statements, source_id);
        let output = session.check_view(&view, super::super::CheckOptions::default());
        check(&output);
    }

    #[test]
    fn unresolved_propagated_method_receivers_report_before_publication() {
        for source in [
            r#"pure fail() -> Result[Unit] { Err(error.failure("failed"))?.context("stage") }"#,
            r#"pure fail() -> Result[Unit] { let original: Result[Unit] = Err(error.failure("failed"))?.context("stage"); original }"#,
            r#"pure fail() -> Result[Unit] { let receiver = Err(error.failure("failed"))?; receiver.context("stage") }"#,
            r#"pure fail() -> Result[Unit] { let original = Err(error.failure("failed")); original?.context("stage") }"#,
        ] {
            with_checked_local_source(source, |checked| {
                assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)
                    && diagnostic.message == "method `context` receiver needs an annotation"), "{source}\n{:?}", checked.diagnostics);
            });
        }
    }

    #[test]
    fn unresolved_method_receiver_publication_preserves_existing_errors() {
        with_checked_local_source(r#"pure fail() -> Result[Unit] { missing.context("stage") }"#, |checked| {
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckUnresolvedName)), "{:?}", checked.diagnostics);
            assert!(!checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)), "{:?}", checked.diagnostics);
        });
    }

    #[test]
    fn inferred_record_payloads_reject_nonnullable_contexts() {
        let source = "type Row = {name: Any, revision: Str, rank: Int}\npure sorted(value: Any) -> List[Row] { var rows = []; for rank in [2, 1] { rows += [{name: value, revision: null, rank}] }; rows |> sort-by .rank }\n";
        with_checked_local_source(source, |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch)), "{:?}", output.diagnostics));
    }

    #[test]
    fn inferred_record_payloads_preserve_exact_null_fields() {
        let source = "type Row = {name: Any, revision: Null, rank: Int}\npure sorted(value: Any) -> List[Row] { var rows = []; rows += [{name: value, revision: null, rank: 1}]; rows |> sort-by .rank }\n";
        with_checked_local_source(source, |output| assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics));
    }

    #[test]
    fn inferred_record_payloads_preserve_sourced_null_domains() {
        for (declarations, parameters, append) in [
            ("", "value: Any", "let row = {name: value, revision: null, rank: 1}; rows += [row]"),
            ("", "value: Any, revision: Null", "rows += [{name: value, revision, rank: 1}]"),
            ("type Missing = pure() -> Null\n", "value: Any, missing: Missing", "rows += [{name: value, revision: missing(), rank: 1}]"),
            ("type Provider = module { export pure missing() -> Null }\n", "value: Any, provider: Provider", "rows += [{name: value, revision: provider.missing(), rank: 1}]"),
        ] {
            let source = format!("{declarations}type Row = {{name: Any, revision: Str?, rank: Int}}\npure sorted({parameters}) -> List[Row] {{ var rows = []; {append}; rows |> sort-by .rank }}\n");
            with_checked_local_source(&source, |output| {
                assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch)), "{source}\n{:?}", output.diagnostics);
                assert!(!output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckUnresolvedName)), "{source}\n{:?}", output.diagnostics);
            });
        }
    }

    #[test]
    fn original_local_body_closes_nullable_writes_before_publication() {
        let source = "pure sample() -> Int? { var number = null; number = 7; number = 9; number }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let (work, checked) = crate::sema::inference_work::collect(|| {
            Checker::check_arena_with_options(&parsed.arena, source, super::super::CheckOptions::for_execution())
        });
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(work.function_body_check_entries, 1);
        assert!(checked.local_binding_types.values().any(|ty| *ty == Type::Optional(Box::new(Type::Int))));
        for source in [
            "pure sample() -> Int? { var number = null; number = 7; number = true; number }\n",
            "pure sample() -> Unit { var number = null; let _ = number }\n",
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source, super::super::CheckOptions::for_execution());
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}: {:?}", checked.diagnostics);
        }
    }

    #[test]
    fn nested_local_body_close_retains_parent_writes_and_rejects_foreign_types() {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), "");
        parsed.arena.symbol_owner().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::for_execution());
            let origin = Span::new(SourceId::new(0), 0, 1);
            let parent_write = Span::new(SourceId::new(0), 2, 3);
            let child_write = Span::new(SourceId::new(0), 4, 5);
            let Type::Inference(seed) = checker.type_constraints.fresh(origin) else { unreachable!() };
            checker.type_constraints.constrain_nullable_seed(seed, &Type::Int, origin).unwrap();
            let parent = checker.begin_local_body_constraints();
            checker.record_nullable_storage_check(seed, &Type::Int, parent_write);
            let child = checker.begin_local_body_constraints();
            let mut foreign = crate::sema::constraints::TypeConstraints::default();
            checker.record_nullable_storage_check(seed, &foreign.fresh(child_write), child_write);
            checker.finish_local_body_constraints(&parsed.arena, child_write, child);
            assert_eq!(checker.diagnostics.len(), 1);
            assert!(checker.diagnostics[0].labels.iter().any(|label| label.span == child_write));
            assert_eq!(checker.local_inference.fixed_storage_checks.len(), 1);
            assert_eq!(checker.local_inference.fixed_storage_checks[0].contribution, parent_write);
            checker.finish_local_body_constraints(&parsed.arena, origin, parent);
            assert_eq!(checker.diagnostics.len(), 1);
            assert!(checker.local_inference.fixed_storage_checks.is_empty());
            assert!(!checker.collecting_local_constraints());
        });
    }

    #[test]
    fn collected_empty_list_locals_publish_solved_material_facts() {
        for source in [
            "pure sample() -> Unit { var items = []; items = items.push(7); let _ = items }\n",
            "pure sample() -> Unit { var numbers = []; var words = []; numbers = numbers.push(7); words = words.push(\"kept\"); let _ = numbers; let _ = words }\n",
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| match parsed.arena.arena.stmt_kind(statement) {
                ArenaStmtKind::PureDef(definition) => Some(definition), _ => None,
            }).expect("the parsed source owns a Pure body");
            let definition = parsed.arena.arena.function_def(definition);
            let (work, checker) = crate::sema::inference_work::collect(|| {
                let mut checker = Checker::new(super::super::CheckOptions::default());
                checker.resolved_bindings = Arc::new(super::super::ResolvedBindings::collect(&parsed.arena));
                let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
                checker.record_constructors = super::super::RecordConstructors::collect_declarations_bundle(&view);
                checker.collect_definitions_arena(&parsed.arena, Arc::new(parsed.arena.clone()), source, parsed.arena.arena.stmt_ids(parsed.arena.statements));
                checker.local_inference = LocalInference::prepare(&view);
                checker.local_inference.collecting = true;
                checker.check_function_arena(&parsed.arena, source, definition, true);
                checker.solve_host_obligations(&parsed.arena).unwrap();
                let owner = checker.effect_declaration_id(&parsed.arena, definition.body);
                assert!(checker.validate_local_inference(owner, &BTreeSet::from([owner]), &[]));
                checker.resolve_checked_types();
                checker
            });
            assert!(checker.diagnostics.is_empty(), "{source}: {:?}", checker.diagnostics);
            assert_eq!(work.function_body_check_entries, 1);
            for statement in parsed.arena.arena.stmt_ids(parsed.arena.arena.block(definition.body).statements) {
                let statement = parsed.arena.arena.stmt(statement);
                let ArenaStmtKind::Var { target, initializer: ArenaExprOrRun::Expr(initializer), .. } = statement.kind else { continue };
                let ArenaBindingTargetKind::Name(name) = parsed.arena.arena.binding_target(target).kind else { panic!("the local seed has its actual named target") };
                assert!(matches!(parsed.arena.arena.expr_kind(initializer), ArenaExprKind::List(elements) if elements.is_empty()));
                assert!(checker.resolved_bindings.declaration_sites.contains_key(&(statement.span, name)));
                let expected = Type::List(Box::new(if name == "words" { Type::Str } else { Type::Int }));
                let origin = parsed.arena.arena.expr_span(initializer);
                assert_eq!(checker.expr_types.get(&origin), Some(&expected), "{source}: original empty-list constructor");
                assert_eq!(checker.local_inference.checked_bindings.get(&statement.span), Some(&expected), "{source}: original seeded declaration");
                let inference = &checker.local_inference.bindings[&statement.span];
                assert_eq!(inference.owner, Some(checker.effect_declaration_id(&parsed.arena, definition.body)));
                assert_eq!(checker.type_constraints.resolve(&inference.ty), Ok(expected));
            }
        }
    }

    #[test]
    fn constructor_arguments_retain_open_row_facts_until_body_generalization() {
        let source = "type Row = {value: Int}\npure sample(row) -> Row { Row(value: row.value) }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| match parsed.arena.arena.stmt_kind(statement) {
            ArenaStmtKind::PureDef(definition) => Some(definition), _ => None,
        }).unwrap();
        let definition = parsed.arena.arena.function_def(definition);
        let mut checker = Checker::new(super::super::CheckOptions::default());
        checker.resolved_bindings = Arc::new(super::super::ResolvedBindings::collect(&parsed.arena));
        let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
        checker.record_constructors = super::super::RecordConstructors::collect_declarations_bundle(&view);
        checker.collect_definitions_arena(&parsed.arena, Arc::new(parsed.arena.clone()), source, parsed.arena.arena.stmt_ids(parsed.arena.statements));
        checker.local_inference = LocalInference::prepare(&view);
        checker.check_function_arena(&parsed.arena, source, definition, true);
        assert!(checker.diagnostics.is_empty(), "{:?}", checker.diagnostics);
        let (projection, base, name) = (0..parsed.arena.arena.expr_tags.len()).find_map(|index| {
            let expression = ExprId::from_index(index);
            match parsed.arena.arena.expr_kind(expression) {
                ArenaExprKind::Field { base, name } if &source[parsed.arena.arena.expr_span(expression).range()] == "row.value" => Some((expression, base, name)),
                _ => None,
            }
        }).unwrap();
        let projected = &checker.expr_types[&parsed.arena.arena.expr_span(projection)];
        let row = checker.expr_types[&parsed.arena.arena.expr_span(base)].clone();
        assert!(row.contains_inference(), "{row:?}");
        let owner = checker.effect_declaration_id(&parsed.arena, definition.body);
        let operation = checker.type_constraints.source_sealed_operation(crate::sema::constraints::CallableApplicationScope::Declaration(owner), parsed.arena.arena.expr_span(projection)).unwrap();
        let crate::sema::sealed_operation::SealedOperation::Field { receiver, name: field_name, result, .. } = operation else { panic!("projection retains its field requirement") };
        assert_eq!(*field_name, name);
        assert_eq!(checker.type_constraints.resolve(receiver), checker.type_constraints.resolve(&row));
        assert_eq!(checker.type_constraints.resolve(result), checker.type_constraints.resolve(projected));
        assert_eq!(checker.record_constructor_instances.len(), 1);
        assert!(checker.record_constructor_instances.values().all(|constructor| constructor.ty == Type::Record(BTreeMap::from([(name, Type::Int)]).into())));
    }

    #[test]
    fn constructor_publication_preserves_open_local_list_relations() {
        for (declarations, construction, expected_constructors, rejected) in [
            ("type Marker[T] = {name: Str}\n", "let marker: Marker[Int] = Marker(name: \"kept\"); let _ = marker", 1, false),
            ("type Inner[T] = {value: T}\ntype Outer[T] = {inner: Inner[T]}\n", "let marker: Outer[Int] = Outer(inner: Inner(value: 7)); let _ = marker", 2, false),
            ("type Marker[T] = {name: Str}\ntype Wrong = {name: Int}\n", "let wrong: Wrong = Marker(name: \"bad\"); let marker: Marker[Int] = Marker(name: \"kept\"); let _ = marker; let _ = wrong", 1, true),
            ("type Marker[T] = {name: Str}\n", "let marker = Marker(name: \"unanchored\"); let _ = marker", 0, true),
        ] {
            let source = format!("{declarations}pure sample() -> Unit {{ var items = []; let _ = items; {construction}; items = items.push(7); let _ = items }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let _symbols = parsed.arena.symbol_owner().enter();
            let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| match parsed.arena.arena.stmt_kind(statement) {
                ArenaStmtKind::PureDef(definition) => Some(definition), _ => None,
            }).unwrap();
            let definition = parsed.arena.arena.function_def(definition);
            let statements = parsed.arena.arena.stmt_ids(parsed.arena.arena.block(definition.body).statements).collect::<Vec<_>>();
            let ArenaStmtKind::Let { initializer: ArenaExprOrRun::Expr(read), .. } = parsed.arena.arena.stmt_kind(statements[1]) else { panic!("the original early list read") };
            let (work, checker) = crate::sema::inference_work::collect(|| {
                let mut checker = Checker::new(super::super::CheckOptions::default());
                checker.resolved_bindings = Arc::new(super::super::ResolvedBindings::collect(&parsed.arena));
                let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
                checker.record_constructors = super::super::RecordConstructors::collect_declarations_bundle(&view);
                checker.collect_definitions_arena(&parsed.arena, Arc::new(parsed.arena.clone()), &source, parsed.arena.arena.stmt_ids(parsed.arena.statements));
                checker.local_inference = LocalInference::prepare(&view);
                checker.local_inference.collecting = true;
                checker.check_function_arena(&parsed.arena, &source, definition, true);
                checker.solve_host_obligations(&parsed.arena).unwrap();
                let owner = checker.effect_declaration_id(&parsed.arena, definition.body);
                assert!(checker.validate_local_inference(owner, &BTreeSet::from([owner]), &[]));
                checker.resolve_checked_types();
                checker
            });
            assert_eq!(checker.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), rejected, "{source}: {:?}", checker.diagnostics);
            assert_eq!(work.function_body_check_entries, 1);
            assert_eq!(checker.constructor_group_depth, 0);
            assert!(checker.pending_record_constructors.is_empty());
            assert_eq!(checker.record_constructor_instances.len(), expected_constructors, "{source}");
            assert!(checker.record_constructor_instances.values().all(|constructor| constructor.instance.arguments == [Type::Int]), "{source}");
            assert_eq!(checker.expr_types.get(&parsed.arena.arena.expr_span(read)), Some(&Type::List(Box::new(Type::Int))));
        }
    }

    #[test]
    fn empty_list_local_completion_preserves_total_body_work() {
        let source = "pure sample() -> Unit { var items = []; items = items.push(7); let _ = items }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena_with_options(&parsed.arena, source, super::super::CheckOptions::for_execution()));
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(work.function_body_check_entries, 1);
        assert_eq!(checked.function_body_check_entries, 1);
        assert!(checked.local_binding_types.values().any(|ty| *ty == Type::List(Box::new(Type::Int))));
    }

    #[test]
    fn empty_list_splice_resolves_from_a_concrete_writer() {
        let source = "pure splice_copy(value: Int) { var merged = []; merged = [@merged[..], value]; merged }\nlet result = splice_copy(7)\n";
        with_checked_local_source(source, |checked| {
            assert!(checked.diagnostics.is_empty(), "{source}: {:?}", checked.diagnostics);
            assert!(checked.local_binding_types.values().any(|ty| *ty == Type::List(Box::new(Type::Int))), "{source}: {:?}", checked.local_binding_types);
            assert!(checked.function_return_types.values().any(|ty| *ty == Type::List(Box::new(Type::Int))), "{source}: {:?}", checked.function_return_types);
        });
        for source in [
            "pure result_splice() { [@Err(1)] }\n",
            "pure stream_splice() { [@range(1, 2)] }\n",
        ] {
            with_checked_local_source(source, |checked| {
                assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckListSpliceType)), "{source}: {:?}", checked.diagnostics);
            });
        }
    }

    #[test]
    fn empty_list_local_completion_keeps_stored_and_material_domains_strict() {
        for source in [
            "pure sample() -> Unit { var items = []; items = items.push(7); items = items.push(\"wrong\"); let _ = items }\n",
            "pure sample() -> Unit { let stored: List[Str] = [\"kept\"]; var items = stored; items = [7]; let _ = items }\n",
            "pure sample() -> Unit { let items = []; let _ = items }\n",
        ] {
            with_checked_local_source(source, |checked| {
                assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{source}: {:?}", checked.diagnostics);
            });
        }
    }

    fn with_collected_empty_factory(source: &str, inspect: impl FnOnce(&ArenaProgram, &ArenaFunctionDef, &mut Checker)) {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let _symbols = parsed.arena.symbol_owner().enter();
        let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| match parsed.arena.arena.stmt_kind(statement) {
            ArenaStmtKind::PureDef(definition) => Some(definition), _ => None,
        }).expect("the actual source owns a Pure body");
        let definition = parsed.arena.arena.function_def(definition);
        let (work, mut checker) = crate::sema::inference_work::collect(|| {
            let mut checker = Checker::new(super::super::CheckOptions::default());
            checker.resolved_bindings = Arc::new(super::super::ResolvedBindings::collect(&parsed.arena));
            let view = CheckBundleView::new(&parsed.arena, None, Some(SourceId::new(0)));
            checker.record_constructors = super::super::RecordConstructors::collect_declarations_bundle(&view);
            checker.collect_definitions_arena(&parsed.arena, Arc::new(parsed.arena.clone()), source, parsed.arena.arena.stmt_ids(parsed.arena.statements));
            checker.local_inference = LocalInference::prepare(&view);
            checker.local_inference.collecting = true;
            checker.check_function_arena(&parsed.arena, source, definition, true);
            checker.solve_host_obligations(&parsed.arena).unwrap();
            let owner = checker.effect_declaration_id(&parsed.arena, definition.body);
            let formals = parsed.arena.arena.params(definition.params).iter().map(|parameter| checker.checked_parameter_type(&parsed.arena, parameter).unwrap()).collect::<Vec<_>>();
            let component = BTreeSet::from([owner]);
            let span = parsed.arena.arena.span(parsed.arena.arena.block(definition.body).span);
            assert!(checker.complete_fresh_map_stores(crate::sema::constraints::CallableApplicationScope::Declaration(owner), &component, &formals, span));
            assert!(checker.validate_local_inference(owner, &component, &formals), "{source}: {:?}", checker.diagnostics);
            checker
        });
        assert_eq!(work.function_body_check_entries, 1);
        assert!(checker.diagnostics.is_empty(), "{source}: {:?}", checker.diagnostics);
        inspect(&parsed.arena, definition, &mut checker);
    }

    #[test]
    fn empty_factory_material_map_facts_follow_the_original_local_seed() {
        let source = "pure sample() -> Unit { var entries = map.empty(); entries[p\"first\"] = 7; let _ = entries }\n";
        with_collected_empty_factory(source, |program, definition, checker| {
            let statement = program.arena.stmt_ids(program.arena.block(definition.body).statements).next().unwrap();
            let statement = program.arena.stmt(statement);
            let ArenaStmtKind::Var { target, initializer: ArenaExprOrRun::Expr(initializer), .. } = statement.kind else { panic!("the actual Map factory declaration") };
            let ArenaBindingTargetKind::Name(name) = program.arena.binding_target(target).kind else { panic!("the actual Map local binding") };
            assert!(checker.resolved_bindings.declaration_sites.contains_key(&(statement.span, name)));
            let expected = Type::Map(Box::new(Type::Path), Box::new(Type::Int));
            let inference = &checker.local_inference.bindings[&statement.span];
            assert_eq!(inference.owner, Some(checker.effect_declaration_id(program, definition.body)));
            assert_eq!(checker.type_constraints.resolve(&inference.ty), Ok(expected.clone()));
            let call = checker.api_calls.get(&program.arena.expr_span(initializer)).unwrap();
            assert_eq!(call.receiver, None);
            assert!(call.params.is_empty() && call.argument_slots.is_empty());
            assert!(super::super::api_spec().module_overloads("map", "empty").unwrap().iter().any(|signature| std::ptr::eq(signature, call.sig)));
            checker.resolve_checked_types();
            assert_eq!(checker.expr_types.get(&program.arena.expr_span(initializer)), Some(&expected));
            assert_eq!(checker.local_inference.checked_bindings.get(&statement.span), Some(&expected));
            assert!(checker.diagnostics.is_empty(), "{:?}", checker.diagnostics);
        });
    }

    #[test]
    fn empty_factory_material_set_facts_follow_the_original_local_seed() {
        let source = "pure sample() -> Unit { var seen = set.empty(); seen = seen.add(\"kept\"); let _ = seen }\n";
        with_collected_empty_factory(source, |program, definition, checker| {
            let statement = program.arena.stmt_ids(program.arena.block(definition.body).statements).next().unwrap();
            let statement = program.arena.stmt(statement);
            let ArenaStmtKind::Var { target, initializer: ArenaExprOrRun::Expr(initializer), .. } = statement.kind else { panic!("the actual Set factory declaration") };
            let ArenaBindingTargetKind::Name(name) = program.arena.binding_target(target).kind else { panic!("the actual Set local binding") };
            assert!(checker.resolved_bindings.declaration_sites.contains_key(&(statement.span, name)));
            let expected = Type::Set(Box::new(Type::Str));
            let inference = &checker.local_inference.bindings[&statement.span];
            assert_eq!(inference.owner, Some(checker.effect_declaration_id(program, definition.body)));
            assert_eq!(checker.type_constraints.resolve(&inference.ty), Ok(expected.clone()));
            assert!(checker.has_unshadowed_empty_set(program, ArenaExprOrRun::Expr(initializer)));
            let call = checker.api_calls.get(&program.arena.expr_span(initializer)).unwrap();
            assert_eq!(call.sig.op, xsh_registry::RuntimeOp::SetEmpty);
            assert_eq!(call.receiver, None);
            assert!(call.params.is_empty() && call.argument_slots.is_empty());
            assert!(super::super::api_spec().module_overloads("set", "empty").unwrap().iter().any(|signature| std::ptr::eq(signature, call.sig)));
            assert_eq!(checker.type_constraints.resolve(&checker.expr_types[&program.arena.expr_span(initializer)]), Ok(expected.clone()));
            checker.resolve_checked_types();
            assert_eq!(checker.expr_types.get(&program.arena.expr_span(initializer)), Some(&expected));
            assert_eq!(checker.local_inference.checked_bindings.get(&statement.span), Some(&expected));
            assert!(checker.diagnostics.is_empty(), "{:?}", checker.diagnostics);
        });
    }

    #[test]
    fn empty_factory_material_input_generic_facts_follow_actual_formals() {
        for (factory, write) in [("map", "entries[\"item\"] = value"), ("set", "entries = entries.add(value)")] {
            let source = format!("pure sample(value) -> Unit {{ var entries = {factory}.empty(); {write}; let _ = entries }}\n");
            with_collected_empty_factory(&source, |program, definition, checker| {
                let statement = program.arena.stmt_ids(program.arena.block(definition.body).statements).next().unwrap();
                let statement = program.arena.stmt(statement);
                let ArenaStmtKind::Var { initializer: ArenaExprOrRun::Expr(initializer), .. } = statement.kind else { panic!("the actual empty factory") };
                let formal = checker.checked_parameter_type(program, &program.arena.params(definition.params)[0]).unwrap();
                let expected = if factory == "map" { Type::Map(Box::new(Type::Str), Box::new(formal.clone())) } else { Type::Set(Box::new(formal.clone())) };
                let expected = checker.type_constraints.resolve(&expected).unwrap();
                let inference = &checker.local_inference.bindings[&statement.span];
                assert_eq!(checker.type_constraints.resolve(&inference.ty), Ok(expected.clone()));
                let original = &checker.expr_types[&program.arena.expr_span(initializer)];
                assert_eq!(checker.type_constraints.resolve(original), Ok(expected));
                assert!(checker.type_constraints.unresolved(&formal).unwrap().len() == 1);
            });
        }
    }

    #[test]
    fn empty_factory_material_full_source_retains_input_schemes() {
        for (factory, write) in [("map", "entries[\"item\"] = value"), ("set", "entries = entries.add(value)")] {
            let source = format!("pure sample(value) -> Unit {{ var entries = {factory}.empty(); {write}; let _ = entries }}\nsample(7)\nsample(\"kept\")\n");
            with_checked_local_source(&source, |checked| {
                assert!(checked.diagnostics.is_empty(), "{source}: {:?}", checked.diagnostics);
                let declaration = checked.checked_declarations.functions.values().find(|declaration| declaration.name == "sample").unwrap();
                let scheme = declaration.scheme.as_ref().unwrap();
                assert_eq!(scheme.type_parameters().len(), 1);
                assert!(matches!(scheme.params()[0].ty, crate::sema::schemes::SchemeType::Parameter(_)));
                if factory == "map" {
                    assert!(scheme.callable().requirements().map_key_parameters.is_empty());
                } else {
                    assert_eq!(scheme.callable().requirements().map_key_parameters, scheme.type_parameters());
                }
                let expected = if factory == "map" {
                    crate::sema::schemes::SchemeType::Map(Box::new(crate::sema::schemes::SchemeType::Ground(Type::Str)), Box::new(scheme.params()[0].ty.clone()))
                } else { crate::sema::schemes::SchemeType::Set(Box::new(scheme.params()[0].ty.clone())) };
                let facts = declaration.scheme_body_facts.as_ref().unwrap();
                assert!(facts.expression_types().values().any(|ty| ty == &expected));
            });
        }
    }

    #[test]
    fn empty_factory_material_domains_keep_storage_and_record_meanings() {
        let mut accepted = Vec::new();
        for source in [
            "pure sample() -> Unit { var entries: Map[Float, Int] = map.empty(); entries[1.5] = 7; let _ = entries }\n",
            "pure sample() -> Unit { var entries = map.empty(); entries[1.5] = 7; let _ = entries }\n",
            "pure sample() -> Unit { var seen = set.empty(); seen = seen.add(1.5); let _ = seen }\n",
            "pure sample() -> Unit { var entries = map.empty(); entries[\"x\"] = 7; entries[\"x\"] = \"wrong\"; let _ = entries }\n",
            "pure sample() -> Unit { let stored: Set[Str] = set.empty(); var seen = stored; seen = seen.add(7); let _ = seen }\n",
            "pure sample() -> Unit { let stored: Map[Str] = map.empty(); var entries = stored; entries[\"x\"] = 7; let _ = entries }\n",
            "pure sample() -> Unit { var entries = map.empty(); let _ = entries }\n",
            "pure sample() -> Unit { var seen = set.empty(); let _ = seen }\n",
            "pure sample() -> Unit { let set = 1; var seen = set.empty(); let _ = seen }\n",
            "pure sample(value) -> Unit { var seen = set.empty(); seen = seen.add(value); let _ = seen }\nsample({field: 7})\n",
        ] {
            with_checked_local_source(source, |checked| {
                if !checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                    accepted.push(source);
                }
            });
        }
        assert!(accepted.is_empty(), "invalid domains accepted: {accepted:?}");
        let source = "pure sample() -> Unit { let record = {}; let selected: Map[Int] = {}; let _ = record; let _ = selected }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source, super::super::CheckOptions::for_execution());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let empty_types = checked.expr_types.iter().filter(|(span, _)| &source[span.range()] == "{}").map(|(_, ty)| ty).collect::<Vec<_>>();
        assert!(empty_types.iter().any(|ty| matches!(ty, Type::Record(fields) if fields.is_empty())));
        assert!(empty_types.iter().any(|ty| **ty == Type::Map(Box::new(Type::Str), Box::new(Type::Int))));
    }

    #[test]
    fn empty_factory_map_key_requirements_survive_exports_and_callback_transport() {
        use crate::syntax::arena::ArenaProgramBuilder;
        use crate::source::SourceMap;
        for reverse in [false, true] {
            let roots = [
                "use shared\npure number(value: Int) -> Unit { let _ = shared.relay(value) }\npure invoke(action, value) { action(value) }\nlet _: Unit = invoke(number, 7)\n",
                "use shared\npure text(value: Str) -> Unit { let _ = shared.relay(value) }\npure invoke(action, value) { action(value) }\nlet _: Unit = invoke(text, \"kept\")\n",
                "use shared\nlet _ = shared.relay({field: 7})\n",
                "use shared\nlet _ = shared.relay(1.5)\n",
                "use shared\npure rejected(value: Any) -> Unit { let _ = shared.relay(value) }\n",
            ];
            let module_text = "##! Key-domain helpers.\n## Retains a value in a local set.\nexport pure gather(value) -> Unit { var seen = set.empty(); seen = seen.add(value); let _ = seen }\n## Forwards the required key domain.\nexport pure relay(value) -> Unit { let _ = gather(value) }\n";
            let mut builder = ArenaProgramBuilder::with_token_capacity(256);
            let mut sources = SourceMap::new();
            let mut entries = Vec::new();
            for (index, source) in roots.iter().enumerate() {
                let source_id = sources.add_file(format!("entry{index}.xsh"), *source);
                let parsed = Parser::parse_source_into_arena_builder(source_id, source, &mut builder);
                assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
                entries.push((parsed.statements, source_id));
            }
            let module_id = sources.add_file("shared.xsh", module_text);
            let module = Parser::parse_source_into_arena_builder(module_id, module_text, &mut builder);
            assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
            let module_name = builder.symbol_owner().intern("shared");
            builder.push_arena_module("shared".to_string(), module_name, module.source_id(), module.statements);
            for &(statements, _) in &entries {
                for statement in builder.statement_ids(statements) {
                    if let Some((use_id, _, _)) = builder.use_stmt_for_statement(statement) {
                        builder.set_use_resolved(use_id, Arc::from("shared"));
                    }
                }
            }
            let program = Arc::new(builder.finish_with_statements(entries[0].0));
            let _symbols = program.symbol_owner().enter();
            let session = super::super::module_driver::CheckSession::new(program, Arc::new(sources));
            let order = if reverse { [1, 0, 2, 3, 4, 0] } else { [0, 1, 2, 3, 4, 1] };
            for index in order {
                let (statements, source) = entries[index];
                let checked = session.check(statements, source, super::super::CheckOptions::default());
                if index < 2 {
                    assert!(checked.diagnostics.is_empty(), "{}: {:?}", roots[index], checked.diagnostics);
                    let schemes = checked.checked_declarations.functions.values()
                        .filter(|declaration| declaration.namespace == Some(module_name))
                        .map(|declaration| declaration.scheme.as_ref().unwrap()).collect::<Vec<_>>();
                    assert_eq!(schemes.len(), 2);
                    for scheme in schemes {
                        assert_eq!(scheme.callable().requirements().map_key_parameters.len(), 1);
                        assert_eq!(scheme.callable().requirements().map_key_parameters, scheme.type_parameters());
                    }
                } else {
                    assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "{}: {:?}", roots[index], checked.diagnostics);
                }
            }
        }
    }

    #[test]
    fn empty_factory_material_work_counts_the_full_source_body() {
        for (factory, write) in [("map", "entries[\"item\"] = 7"), ("set", "entries = entries.add(\"kept\")")] {
            let source = format!("pure sample() -> Unit {{ var entries = {factory}.empty(); {write}; let _ = entries }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena_with_options(&parsed.arena, &source, super::super::CheckOptions::for_execution()));
            assert!(checked.diagnostics.is_empty(), "{source}: {:?}", checked.diagnostics);
            assert_eq!(work.function_body_check_entries, 1);
            assert_eq!(checked.function_body_check_entries, 1);
        }
    }

    #[test]
    fn authored_callable_nonmaterial_constructors_prepare_before_raw_resolution() {
        for header in ["pure keep(payload: Int) -> Int", "proc keep(payload: Int) [] -> Int"] {
            let source = format!("{header} {{ let _ = {{items: map.empty(), payload}}; payload }}\n");
            with_checked_local_source(&source, |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let declaration = output.checked_declarations.functions.values().find(|declaration| declaration.name == "keep").unwrap();
                let scheme = declaration.scheme.as_ref().unwrap();
                assert_eq!(scheme.params()[0].ty, crate::sema::schemes::SchemeType::Ground(Type::Int));
                assert_eq!(scheme.return_type(), &crate::sema::schemes::SchemeType::Ground(Type::Int));
                assert!(output.expr_types.values().all(|ty| !ty.contains_inference() && !ty.contains_recovery()));
            });
        }
    }

    #[test]
    fn authored_callable_captures_keep_the_source_order_boundary() {
        for header in ["pure keep() -> Int", "proc keep() [] -> Int"] {
            for early in [true, false] {
                let result = if header.starts_with("proc") { "return result" } else { "result" };
                let function = format!("{header} {{ let _ = {{items: map.empty()}}; let result: Int = prefix; {result} }}\n");
                let source = if early { format!("let prefix = 7\n{function}") } else { format!("{function}let prefix = 7\n") };
                with_checked_local_source(&source, |output| {
                    if early {
                        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                        assert!(output.checked_declarations.functions.values().find(|declaration| declaration.name == "keep").unwrap().scheme.is_some());
                    } else {
                        assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckUnresolvedName)), "{:?}", output.diagnostics);
                    }
                });
            }
        }
    }

    #[test]
    fn authored_callable_recursive_effect_failure_keeps_publication_atomic() {
        for forbidden in [false, true] {
            let bound = if forbidden { "[]" } else { "[env]" };
            let source = format!("proc left(count: Int) {bound} -> Int {{ let _ = {{items: map.empty()}}; if count == 0 {{ 0 }} else {{ right(count - 1) }} }}\nproc right(count: Int) [env] -> Int {{ let _ = env.get(\"XSH_AUTHORED_COMPONENT\"); if count == 0 {{ 0 }} else {{ left(count - 1) }} }}\n");
            with_checked_local_source(&source, |output| {
                let peers = output.checked_declarations.functions.values().filter(|declaration| declaration.name == "left" || declaration.name == "right").collect::<Vec<_>>();
                assert_eq!(peers.len(), 2);
                if forbidden {
                    assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckEffectViolation)), "{:?}", output.diagnostics);
                    assert!(peers.iter().all(|declaration| declaration.scheme.is_none() && declaration.scheme_body_facts.is_none()));
                    assert!(output.call_instantiations.is_empty());
                } else {
                    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                    assert!(peers.iter().all(|declaration| declaration.scheme.is_some()));
                }
            });
        }
    }

    #[test]
    fn nested_aggregate_heterogeneous_literals_preserve_dynamic_item_domain() {
        with_checked_local_source(
            "pure sample() -> Int { var state = {items: [\"first\", p\"/first\"]}; state = {items: [p\"/second\", \"second\"]}; 7 }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let ty = output.local_binding_types.values().next().expect("state binding");
                let Type::Record(fields) = ty else { panic!("{ty:?}") };
                assert_eq!(fields.values().next(), Some(&Type::List(Box::new(Type::Any))));
            },
        );
    }

    #[test]
    fn nested_aggregate_authored_any_keeps_heterogeneous_writers() {
        with_checked_local_source(
            "type Dynamic = {items: List[Any]}\npure sample(flag: Bool) -> Int { var state: Dynamic = {items: []}; if flag { state = {items: [7]} } else { state = {items: [\"word\"]} }; 7 }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let ty = output.local_binding_types.values().next().expect("state binding");
                let Type::Record(fields) = ty else { panic!("{ty:?}") };
                assert_eq!(fields.values().next(), Some(&Type::List(Box::new(Type::Any))));
            },
        );
    }

    #[test]
    fn nested_aggregate_fresh_reset_does_not_inherit_spread_item_domain() {
        with_checked_local_source(
            "type Prefix = {items: List[Str], count: Int}\npure sample(prefix: Prefix) -> Int { var state = {...prefix, items: []}; state = {...state, items: [7]}; state.count }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let ty = output.local_binding_types.values().next().expect("state binding");
                let Type::Record(fields) = ty else { panic!("{ty:?}") };
                assert_eq!(fields.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Int))));
            },
        );
    }

    #[test]
    fn nested_aggregate_open_spread_override_closes_from_a_later_use() {
        with_checked_local_source(
            "type Parsed = {code: List[Int], at: Int}\npure alt(state: Parsed) -> Parsed { state }\npure branch(state) -> Parsed { var st = {...state, code: []}; let inner = alt(st); st = {...st, at: 1}; st }\n",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let code = super::super::Name::intern("code");
                let closed = output.local_binding_types.values().filter_map(|ty| match ty {
                    Type::Record(fields) if fields.contains_key(&super::super::Name::intern("at")) => fields.get(&code),
                    _ => None,
                }).collect::<Vec<_>>();
                assert!(!closed.is_empty() && closed.iter().all(|ty| **ty == Type::List(Box::new(Type::Int))), "{:?}", output.local_binding_types);
            },
        );
    }

    #[test]
    fn nested_aggregate_incompatible_shared_writers_are_rejected() {
        with_checked_local_source(
            "pure sample(flag: Bool) -> Int { var state = {items: []}; if flag { state = {items: [7]} } else { state = {items: [\"word\"]} }; 7 }",
            |output| assert!(!output.diagnostics.is_empty(), "incompatible writers accepted"),
        );
    }

    #[test]
    fn nested_aggregate_surviving_field_after_unrelated_spread_is_inferred() {
        with_checked_local_source(
            "pure sample() -> Int { var state = {...{count: 7}, items: []}; state = {...state, items: [7]}; state.count }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let Type::Record(fields) = output.local_binding_types.values().next().expect("state binding") else { panic!("record binding") };
                assert_eq!(fields.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Int))));
            },
        );
    }

    #[test]
    fn nested_aggregate_overwritten_empty_field_stays_nonmaterial() {
        with_checked_local_source(
            "type Prefix = {items: List[Str], count: Int}\npure sample(prefix: Prefix) -> Int { var state = {items: [], ...prefix}; state = {...state, items: [\"word\"]}; state.count }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let Type::Record(fields) = output.local_binding_types.values().next().expect("state binding") else { panic!("record binding") };
                assert_eq!(fields.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Str))));
            },
        );
    }

    #[test]
    fn nested_aggregate_record_and_list_layers_share_writer_constraints() {
        for writers in ["state = {rows: [{items: [7]}]}; state = {rows: [{items: [8]}]}", "state = {rows: [{items: [8]}]}; state = {rows: [{items: [7]}]}"] {
            with_checked_local_source(
                &format!("type Row = {{items: List[Int]}}\npure sample() -> List[Row] {{ var state = {{rows: [{{items: []}}]}}; {writers}; state.rows }}"),
                |output| {
                    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                    let Type::Record(fields) = output.local_binding_types.values().next().expect("state binding") else { panic!("record binding") };
                    let Type::List(row) = fields.get(&super::super::Name::intern("rows")).expect("rows") else { panic!("rows list") };
                    let Type::Record(row) = row.as_ref() else { panic!("row record") };
                    assert_eq!(row.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Int))));
                },
            );
        }
    }

    #[test]
    fn nested_aggregate_uninformed_empty_remains_ambiguous() {
        with_checked_local_source(
            "pure sample() -> Int { var state = {items: []}; 7 }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)), "{:?}", output.diagnostics),
        );
    }

    #[test]
    fn nested_aggregate_sourced_any_does_not_hide_independent_fresh_hole() {
        with_checked_local_source(
            "pure sample(raw: Any) -> Int { var state = {items: [], payload: raw}; state.items = [7]; 7 }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let Type::Record(fields) = output.local_binding_types.values().next().expect("state binding") else { panic!("record binding") };
                assert_eq!(fields.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Int))));
                assert_eq!(fields.get(&super::super::Name::intern("payload")), Some(&Type::Any));
            },
        );
    }

    #[test]
    fn nested_aggregate_sourced_any_collection_is_not_a_fresh_hole() {
        with_checked_local_source(
            "pure sample(raw: List[Any]) -> Int { var state = {items: raw}; state.items = [7]; 7 }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let Type::Record(fields) = output.local_binding_types.values().next().expect("state binding") else { panic!("record binding") };
                assert_eq!(fields.get(&super::super::Name::intern("items")), Some(&Type::List(Box::new(Type::Any))));
            },
        );
    }

    #[test]
    fn nested_aggregate_independent_int_and_string_resets_ignore_client_order() {
        let definitions = "type Words = {items: List[Str]}\ntype Numbers = {items: List[Int]}\npure numbers(prefix: Words) -> List[Int] { var state = {...prefix, items: []}; state = {...state, items: [7]}; state.items }\npure words(prefix: Numbers) -> List[Str] { var state = {...prefix, items: []}; state = {...state, items: [\"word\"]}; state.items }\n";
        for clients in ["let first = numbers({items: [\"prefix\"]})\nlet second = words({items: [7]})\n", "let first = words({items: [7]})\nlet second = numbers({items: [\"prefix\"]})\n"] {
            with_checked_local_source(&format!("{definitions}{clients}"), |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let items = output.local_binding_types.values().filter_map(|ty| match ty {
                    Type::Record(fields) => fields.get(&super::super::Name::intern("items")),
                    _ => None,
                }).collect::<Vec<_>>();
                assert!(items.contains(&&Type::List(Box::new(Type::Int))));
                assert!(items.contains(&&Type::List(Box::new(Type::Str))));
            });
        }
    }

    #[test]
    fn nested_aggregate_any_callable_is_not_inferred_from_invocation() {
        let source = "pure sample(raw: Any) -> Int { var state = {items: [], action: raw}; state.items = [7]; state.action(7) }";
        with_checked_local_source(source, |output| {
            let call = source.find("state.action(7)").expect("dynamic call");
            assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.labels.iter().any(|label| label.span.start() >= call)), "{:?}", output.diagnostics);
        });
    }

    #[test]
    fn nested_aggregate_parameter_default_uses_same_constraint_problem() {
        with_checked_local_source(
            "pure sample(value: Int = { var state = {items: []}; state.items = [7]; 1 }) -> Int { value }\nlet result: Int = sample()",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                assert!(output.local_binding_types.values().any(|ty| matches!(ty, Type::Record(fields) if fields.get(&super::super::Name::intern("items")) == Some(&Type::List(Box::new(Type::Int))))));
            },
        );
    }

    #[test]
    fn nested_aggregate_default_nested_initializer_scopes_are_disposed() {
        with_checked_local_source(
            "pure sample(value: Int = { var outer = {items: [], count: { var inner = {items: []}; inner.items = [7]; 1 }}; outer.items = [\"word\"]; 1 }) -> Int { value }\nlet result: Int = sample()",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let items = output.local_binding_types.values().filter_map(|ty| match ty {
                    Type::Record(fields) => fields.get(&super::super::Name::intern("items")),
                    _ => None,
                }).collect::<Vec<_>>();
                assert!(items.contains(&&Type::List(Box::new(Type::Int))));
                assert!(items.contains(&&Type::List(Box::new(Type::Str))));
            },
        );
    }

    #[test]
    fn nested_aggregate_default_error_preserves_diagnostic_without_scope_escape() {
        with_checked_local_source(
            "pure sample(value: Int = { var state = {items: []}; state.missing = [7]; 1 }) -> Int { value }\nlet result: Int = sample()",
            |output| assert!(!output.diagnostics.is_empty(), "missing record field accepted"),
        );
    }

    #[test]
    fn nested_aggregate_constraint_probe_does_not_copy_active_origin_history() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::default());
            let initializer = Span::new(SourceId::new(0), 0, 1000);
            let mut origins = BTreeMap::new();
            for index in 1..256 {
                origins.insert(Span::new(initializer.source_id, index, index + 1), FreshAggregateOrigin::Record(BTreeMap::new()));
            }
            checker.local_inference.aggregate_scopes.push(AggregateSeedScope { initializer, origins, open_spread_override: false });
            let probe = checker.constraint_probe();
            assert!(probe.local_inference.aggregate_scopes.is_empty());
            assert_eq!(checker.local_inference.aggregate_scopes[0].origins.len(), 255);
        });
    }

    #[test]
    fn nested_aggregate_signature_default_probe_preserves_local_inference() {
        with_checked_local_source(
            "pure sample(value = { var state = {items: []}; state.items = [7]; 1 }) -> Int { value }\nlet result: Int = sample()",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                assert!(output.local_binding_types.values().any(|ty| matches!(ty, Type::Record(fields) if fields.get(&super::super::Name::intern("items")) == Some(&Type::List(Box::new(Type::Int))))));
            },
        );
    }

    #[test]
    fn nested_aggregate_signal_hook_uses_ordinary_local_constraints() {
        with_checked_local_source(
            "on SIGINT [] { var state = {items: []}; state.items = [7] }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                assert!(output.local_binding_types.values().any(|ty| matches!(ty, Type::Record(fields) if fields.get(&super::super::Name::intern("items")) == Some(&Type::List(Box::new(Type::Int))))));
            },
        );
    }

    #[test]
    fn nested_aggregate_signal_hook_preserves_effect_bound() {
        with_checked_local_source(
            "on SIGINT [] { var state = {items: []}; state.items = [7]; let _ = time.now() }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckEffectViolation)), "{:?}", output.diagnostics),
        );
    }

    #[test]
    fn nested_aggregate_signal_hook_preserves_captured_storage_contract() {
        with_checked_local_source(
            "var captured = [7]\non SIGINT [] { var state = {items: []}; state.items = [7]; captured = [\"wrong\"] }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch)), "{:?}", output.diagnostics),
        );
    }

    fn assert_generic_payload_relationship(output: &super::super::CheckOutput, list_result: bool) {
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let declaration = output.checked_declarations.functions.values().next().expect("generic declaration");
        let scheme = declaration.scheme.as_ref().expect("published generic scheme");
        assert_eq!(scheme.type_parameters().len(), 1);
        let parameter = &scheme.params()[0].ty;
        assert!(matches!(parameter, crate::sema::schemes::SchemeType::Parameter(_)));
        if list_result {
            assert_eq!(scheme.return_type(), &crate::sema::schemes::SchemeType::List(Box::new(parameter.clone())));
        } else {
            assert_eq!(scheme.return_type(), parameter);
        }
    }

    #[test]
    fn nested_aggregate_generic_payload_with_ground_list_keeps_relationship() {
        with_checked_local_source(
            "pure sample(payload) { var state = {items: [7], payload}; state.items = [8]; state.payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| assert_generic_payload_relationship(output, false),
        );
    }

    #[test]
    fn nested_aggregate_overwritten_hole_keeps_unrelated_generic_payload() {
        with_checked_local_source(
            "pure sample(payload) { let state = {items: [], ...{items: [7]}, payload}; state.payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| {
                assert_generic_payload_relationship(output, false);
                assert_nonmaterial_empty_role(output, crate::sema::schemes::NonmaterialConstructor::EmptyList);
            },
        );
    }

    fn assert_nonmaterial_empty_role(output: &super::super::CheckOutput, expected: crate::sema::schemes::NonmaterialConstructor) {
        let declaration = output.checked_declarations.functions.values().next().expect("generic declaration");
        let facts = declaration.scheme_body_facts.as_ref().expect("published body facts");
        assert_eq!(facts.constructor_producers().len(), 1);
        let (&expression, &role) = facts.constructor_producers().iter().next().expect("nonmaterial constructor");
        assert_eq!(role, expected);
        assert!(!facts.expression_types().contains_key(&expression));
    }

    #[test]
    fn nested_aggregate_discarded_map_keeps_unrelated_generic_payload() {
        with_checked_local_source(
            "pure sample(payload) { let _ = map.empty(); payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| {
                assert_generic_payload_relationship(output, false);
                assert_nonmaterial_empty_role(output, crate::sema::schemes::NonmaterialConstructor::EmptyMap);
            },
        );
    }

    #[test]
    fn nested_aggregate_overwritten_wrapper_keeps_unrelated_generic_payload() {
        with_checked_local_source(
            "pure sample(payload) { let state = {...{items: []}, ...{items: [7]}, payload}; state.payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| {
                assert_generic_payload_relationship(output, false);
                let declaration = output.checked_declarations.functions.values().next().unwrap();
                let facts = declaration.scheme_body_facts.as_ref().unwrap();
                assert_eq!(facts.constructor_producers().len(), 2);
                assert!(facts.constructor_producers().values().any(|kind| *kind == crate::sema::schemes::NonmaterialConstructor::EmptyList));
                assert!(facts.constructor_producers().values().any(|kind| *kind == crate::sema::schemes::NonmaterialConstructor::Record));
                assert!(facts.constructor_producers().keys().all(|expression| !facts.expression_types().contains_key(expression)));
            },
        );
    }

    #[test]
    fn nested_aggregate_overwritten_empty_map_keeps_unrelated_generic_payload() {
        with_checked_local_source(
            "pure sample(payload) { let state = {items: map.empty(), ...{items: {[\"key\"]: 7}}, payload}; state.payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| {
                assert_generic_payload_relationship(output, false);
                assert_nonmaterial_empty_role(output, crate::sema::schemes::NonmaterialConstructor::EmptyMap);
            },
        );
    }

    #[test]
    fn nested_aggregate_surviving_empty_map_stays_ambiguous() {
        with_checked_local_source(
            "pure sample(payload) { let state = {items: map.empty(), payload}; state.payload }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)), "{:?}", output.diagnostics),
        );
    }

    #[test]
    fn nested_aggregate_solved_hole_keeps_unrelated_generic_payload() {
        with_checked_local_source(
            "pure sample(payload) { var state = {items: [], payload}; state.items = [7]; state.payload }\nlet number: Int = sample(7)\nlet word: Str = sample(\"word\")",
            |output| assert_generic_payload_relationship(output, false),
        );
    }

    #[test]
    fn nested_aggregate_linked_generic_hole_keeps_formal_relationship() {
        with_checked_local_source(
            "pure singleton(value) { var state = {items: []}; state.items = [value]; state.items }\nlet number: List[Int] = singleton(7)\nlet word: List[Str] = singleton(\"word\")",
            |output| assert_generic_payload_relationship(output, true),
        );
    }

    #[test]
    fn nested_aggregate_whole_empty_accumulator_matches_generic_relation() {
        with_checked_local_source(
            "pure singleton(value) { var items = []; items = [value]; items }\nlet number: List[Int] = singleton(7)\nlet word: List[Str] = singleton(\"word\")",
            |output| assert_generic_payload_relationship(output, true),
        );
    }

    #[test]
    fn nested_aggregate_higher_order_output_keeps_application_relationship() {
        with_checked_local_source(
            "pure number() -> Int { 7 }\npure word() -> Str { \"word\" }\npure collect(action) { var state = {items: []}; state.items = [action()]; state.items }\nlet numbers: List[Int] = collect(number)\nlet words: List[Str] = collect(word)",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let declaration = output.checked_declarations.functions.values().find(|declaration| declaration.name == "collect").expect("higher-order declaration");
                let scheme = declaration.scheme.as_ref().expect("higher-order scheme");
                let application = scheme.callable().requirements().applications.first().expect("formal callable application");
                let application = application.invocation().unwrap();
                assert_eq!(&application.callee, &scheme.params()[0].ty);
                assert!(application.arguments.is_empty());
                assert_eq!(scheme.return_type(), &crate::sema::schemes::SchemeType::List(Box::new(application.result.clone())));
            },
        );
    }

    #[test]
    fn nested_aggregate_output_only_hole_does_not_create_generic_result() {
        with_checked_local_source(
            "pure empty() { let state = {items: []}; state.items }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)), "{:?}", output.diagnostics),
        );
    }

    #[test]
    fn nested_aggregate_captured_mutable_storage_is_not_generalized() {
        with_checked_local_source(
            "var captured = [1]\npure read_captured() { var state = {items: [], payload: captured}; state.items = [7]; state.payload }",
            |output| {
                assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
                let declaration = output.checked_declarations.functions.values().next().expect("capturing declaration");
                let scheme = declaration.scheme.as_ref().expect("capturing scheme");
                assert!(scheme.type_parameters().is_empty());
                assert!(scheme.row_parameters().is_empty());
                assert_eq!(scheme.return_type().closed_ground_type(), Some(Type::List(Box::new(Type::Int))));
            },
        );
    }

    #[test]
    fn nested_aggregate_unanchored_local_application_does_not_justify_hole() {
        with_checked_local_source(
            "pure fabricated() { var state = {items: []}; let action = state.items[0]; action() }",
            |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckLocalInference)), "{:?}", output.diagnostics),
        );
    }

    #[test]
    fn closed_null_arguments_anchor_exact_generic_instances() {
        let mut failures = Vec::new();
        for (argument, actual_type) in [
            ("null", Some(Type::Null)),
            ("[null]", Some(Type::List(Box::new(Type::Null)))),
            ("[[null]]", Some(Type::List(Box::new(Type::List(Box::new(Type::Null)))))),
            ("{item: null}", None),
        ] {
            let call = format!("keep({argument})");
            let source = format!("pure keep(value) {{ value }}\nlet result = {call}\n");
            with_checked_local_source(&source, |output| {
                let actual_type = actual_type.unwrap_or_else(|| Type::Record(Composite::new(BTreeMap::from([(super::super::Name::intern("item"), Type::Null)]))));
                let call_start = source.find(&call).unwrap();
                let argument_start = call_start + "keep(".len();
                let argument_span = Span::new(SourceId::new(0), argument_start, argument_start + argument.len());
                assert_eq!(output.expr_types.get(&argument_span), Some(&actual_type), "actual source argument: {source}");
                let diagnostics = output.diagnostics.iter().filter(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error).collect::<Vec<_>>();
                if !diagnostics.is_empty() {
                    failures.push(format!("{argument}: actual {actual_type:?}; {diagnostics:?}"));
                    return;
                }
                let call_span = Span::new(SourceId::new(0), call_start, call_start + call.len());
                assert_eq!(output.expr_types.get(&call_span), Some(&actual_type), "exact closed call result: {source}");
            });
        }
        with_checked_local_source("pure keep(value) { value }\nlet values: List[Int?] = [null, 7]\nlet result = keep(values)\n", |output| {
            assert!(output.diagnostics.is_empty(), "known mixed nullable Int input: {:?}", output.diagnostics);
        });
        with_checked_local_source("pure keep(value) { value }\nlet result: List[Str?] = keep([null])\n", |output| {
            if output.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                failures.push(format!("explicit List[Str?] context: {:?}", output.diagnostics));
            }
        });
        for source in [
            "pure integer(value) { value + 1 }\nlet result = integer(null)\n",
            "pure integer(value) { value + 1 }\nlet result = integer([null])\n",
            "pure integer(value) { value + 1 }\nlet result = integer({item: null})\n",
        ] {
            with_checked_local_source(source, |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "body input requirement: {source}"));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn generic_result_context_checks_actual_null_literal_arguments() {
        for source in [
            "pure keep(value) { value }\nlet result: List[Str?] = keep([null])\n",
            "pure keep(value) { value }\nlet shared = keep\nlet result: List[Str?] = shared([null])\n",
            "pure keep(value) { value }\nlet result: List[Int?] = keep([7])\n",
            "pure keep(value) { value }\nlet result: Any = keep(null)\n",
            "proc saved(value) -> Result[Unit] { let _ = value; Ok() }\nproc forward(value) -> Unit { saved(value) }\nforward(7)\n",
        ] {
            with_checked_local_source(source, |output| assert!(output.diagnostics.is_empty(), "{source}: {:?}", output.diagnostics));
        }
        let source = "pure keep(value) { value }\nvar missing = null\nlet result = keep(missing)\n";
        with_checked_local_source(source, |output| {
            assert!(output.diagnostics.is_empty(), "closed mutable Null input: {:?}", output.diagnostics);
            let start = source.find("keep(missing)").unwrap() + "keep(".len();
            assert_eq!(output.expr_types.get(&Span::new(SourceId::new(0), start, start + "missing".len())), Some(&Type::Null));
        });
        for source in [
            "pure keep(value) { value }\nlet values: List[Null] = [null]\nlet result: List[Str?] = keep(values)\n",
            "pure keep(value) { value }\nlet values: List[Int] = [7]\nlet result: List[Int?] = keep(values)\n",
            "pure keep(value) { value }\nlet result = keep([])\n",
            "pure fallback(value) { value ?? null }\nlet result = fallback(null)\n",
            "pure consume(value) { value[0] }\nlet result: Any = consume(null)\n",
        ] {
            with_checked_local_source(source, |output| assert!(output.diagnostics.iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error), "missing input evidence: {source}"));
        }
    }

    #[test]
    fn generic_null_list_context_through_pure_result_wrapper() {
        let source = "pure wrap(v) { Ok(v) }\nlet xs: Result[List[Str?]] = wrap([null])\n";
        with_checked_local_source(source, |output| assert!(output.diagnostics.is_empty(), "{source}: {:?}", output.diagnostics));
    }

    #[test]
    fn generic_null_list_context_through_proc_result_wrapper() {
        let source = "proc wrap(v) { v }\nlet xs: Result[List[Str?]] = wrap([null])\n";
        with_checked_local_source(source, |output| assert!(output.diagnostics.is_empty(), "{source}: {:?}", output.diagnostics));
    }

    #[test]
    fn generic_call_result_annotation_fact_is_finalized() {
        let source = concat!(
            "pure identity(value) { value }\n",
            "let generic_result = identity([42])\n",
            "pure collect() -> List[Int] {\n",
            "  var values = []\n",
            "  values = values.push(7)\n",
            "  values\n",
            "}\n",
            "pure wrap(value) {\n",
            "  let values = [value]\n",
            "  values\n",
            "}\n",
        );
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("main.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let arena = Arc::new(parsed.arena);
        let sources = Arc::new(sources);
        let _symbols = arena.symbol_owner().enter();
        let session = super::super::CheckSession::new(
            Arc::clone(&arena),
            Arc::clone(&sources),
        );
        let view = session.view_for_root(arena.statements, source_id);
        let output = session.check_view(&view, super::super::CheckOptions::default());
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);

        let call_start = source.find("identity([42])").expect("generic call source");
        let call_span = Span::new(source_id, call_start, call_start + "identity([42])".len());
        let empty_list_start = source.find("[]").expect("empty list initializer");
        let empty_list_span = Span::new(source_id, empty_list_start, empty_list_start + 2);
        for initializer in [call_span, empty_list_span] {
            let fact = output
                .annotation_facts
                .iter()
                .find(|fact| match &fact.kind {
                    super::super::AnnotationFactKind::Binding {
                        initializer: fact_initializer,
                        ..
                    } => *fact_initializer == initializer,
                    _ => false,
                })
                .expect("resolved collection binding annotation fact");
            assert_eq!(fact.ty, Type::List(Box::new(Type::Int)));
        }
    }

    #[test]
    fn local_constraint_probe_does_not_copy_completed_body_binding_history() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::default());
            let span = Span::new(SourceId::new(0), 0, 1);
            let name = super::super::Name::intern("prior");
            for block in 0..256 {
                checker.block_exit_bindings.insert(
                    BlockId::from_index(block),
                    vec![super::super::CheckerScope {
                        bindings: std::sync::Arc::new(rustc_hash::FxHashMap::from_iter([(
                            name,
                            super::super::Binding::new(Type::Int, false),
                        )])),
                        ..Default::default()
                    }],
                );
            }
            checker.expr_types.insert(span, Type::Int);
            let probe = checker.constraint_probe();
            let copied_bindings = probe
                .block_exit_bindings
                .values()
                .map(|scopes| scopes.iter().map(|scope| scope.len()).sum::<usize>())
                .sum::<usize>();
            assert_eq!(
                copied_bindings, 0,
                "completed body bindings copied into the constraint probe"
            );
            assert_eq!(checker.block_exit_bindings.len(), 256);
            assert_eq!(checker.expr_types[&span], Type::Int);
        });
    }

    #[test]
    fn local_constraint_probe_does_not_copy_checked_expression_history() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let mut checker = Checker::new(super::super::CheckOptions::default());
            let contract = Span::new(SourceId::new(0), 0, 1);
            let name = super::super::Name::intern("captured");
            let function = crate::syntax::arena::FunctionDefId::from_index(0);
            checker.checked_declarations.functions.insert(
                function,
                super::super::CheckedFunctionDeclaration {
                    name,
                    namespace: None,
                    internal: false,
                    exported: false,
                    kind: super::super::CheckedFunctionKind::Proc,
                    signature: None,
                    scheme: None,
                    symbol_owner: crate::symbol::SymbolOwner::current().unwrap(),
                    schema_identities: Default::default(),
                    scheme_body_facts: None,
                    body: contract,
                    parameter_spans: Vec::new(),
                },
            );
            let type_id = crate::syntax::arena::TypeExprId::from_index(0);
            let type_definition = crate::syntax::arena::TypeDefId::from_index(0);
            checker
                .resolved_type_expressions
                .annotations
                .insert((None, type_id), Type::Int);
            checker
                .resolved_type_expressions
                .templates
                .insert((type_definition, type_id), Type::Str);
            checker
                .resolved_type_expressions
                .instantiations
                .insert(
                    contract,
                    super::super::InstantiatedTypeExpressions {
                        instance: crate::sema::constants::SchemaInstance {
                            definition: type_definition,
                            arguments: vec![Type::Bool],
                        },
                        expressions: rustc_hash::FxHashMap::from_iter([(type_id, Type::Bool)]),
                    },
                );
            checker.define(name, super::super::Binding::new(Type::Int, false), contract);
            checker.parameter_types.insert(contract, Type::Str);
            checker.function_return_types.insert(contract, Type::Bool);
            let variable = checker.type_constraints.fresh(contract);
            checker
                .type_constraints
                .constrain(&variable, &Type::Int, contract)
                .unwrap();
            for index in 0..256 {
                checker
                    .expr_types
                    .insert(Span::new(SourceId::new(1), index, index + 1), Type::Int);
            }
            let probe = checker.constraint_probe();
            assert_eq!(
                probe.expr_types.len(),
                0,
                "checked expression facts copied into the constraint probe"
            );
            assert!(probe.checked_declarations.functions.is_empty());
            assert!(probe.resolved_type_expressions.annotations.is_empty());
            assert!(probe.resolved_type_expressions.templates.is_empty());
            assert!(probe.resolved_type_expressions.instantiations.is_empty());
            assert_eq!(checker.expr_types.len(), 256);
            assert_eq!(checker.checked_declarations.functions.len(), 1);
            assert_eq!(
                checker.resolved_type_expressions.annotations[&(None, type_id)],
                Type::Int
            );
            assert_eq!(
                checker.resolved_type_expressions.templates[&(type_definition, type_id)],
                Type::Str
            );
            assert_eq!(
                checker.resolved_type_expressions.instantiations[&contract].expressions[&type_id],
                Type::Bool
            );
            assert_eq!(probe.lookup(name).unwrap().ty, Type::Int);
            assert_eq!(probe.parameter_types[&contract], Type::Str);
            assert_eq!(probe.function_return_types[&contract], Type::Bool);
            assert_eq!(
                probe.type_constraints.resolve(&variable).unwrap(),
                Type::Int
            );
        });
    }
}
