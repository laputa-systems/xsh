use super::{
    BTreeMap, BinaryOp, Checker, Diagnostic, Effect, Label, Name, RunKind, Span, Type, UnaryOp,
    api_spec, collection_item_ty,
};
use crate::diagnostic::{DiagnosticCode, FixHint};
use crate::syntax::arena::{
    ArenaCompQualifier, ArenaExprKind, ArenaExprOrRun, ArenaFmtPart, ArenaProgram, ArenaRange,
    ArenaRecordFieldKind, ArenaSpawnForm, ArenaSpawnTarget, ArenaWaitForm, BlockId, ExprId,
    PatternId, RunFormId,
};
use crate::syntax::literal;

#[derive(Clone, Copy, Eq, PartialEq)]
enum ResultHandlerContext<'a> { Projected, Relational(&'a Type) }

pub(super) fn expr_ty_auto_propagates(ty: &Type) -> bool {
    ty.is_result_unit()
}
pub(super) use crate::modules::signature::is_path_like_type;

/// Arena-native span helper for expression-or-run values.
pub(super) fn expr_or_run_span_arena(arena: &ArenaProgram, value: ArenaExprOrRun) -> Span {
    match value {
        ArenaExprOrRun::Expr(id) => arena.arena.expr_span(id),
        ArenaExprOrRun::Run(run_id) => arena.arena.span(arena.arena.run_form(run_id).span),
    }
}

pub(super) fn list_literal_is_empty(arena: &ArenaProgram, expression: ExprId) -> Option<bool> {
    fn list_is_empty(arena: &ArenaProgram, expression: ExprId) -> Option<bool> {
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::List(items) => Some(items.is_empty()),
            _ => None,
        }
    }

    match arena.arena.expr_kind(expression) {
        ArenaExprKind::List(items) => Some(items.is_empty()),
        ArenaExprKind::ValueBlock(block) => {
            let statement = arena.arena.stmt_ids(arena.arena.block(block).statements).last()?;
            match arena.arena.stmt_kind(statement) {
                crate::syntax::arena::ArenaStmtKind::Expr(tail) => list_is_empty(arena, tail),
                _ => None,
            }
        }
        _ => None,
    }
}

#[allow(dead_code)]
fn capture_success_underconstrained(ty: &Type) -> bool {
    match ty {
        Type::Unknown => true,
        Type::Result(ok, _) | Type::List(ok) | Type::Optional(ok) => {
            capture_success_underconstrained(ok)
        }
        Type::Map(key, value) => {
            capture_success_underconstrained(key) || capture_success_underconstrained(value)
        }
        Type::Record(fields) => fields.values().any(capture_success_underconstrained),
        _ => false,
    }
}

impl Checker {
    fn scope_tail_statement_result(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block: BlockId,
        body_type: Type,
    ) -> Type {
        if self.inferred_returns.is_none() || !expr_ty_auto_propagates(&body_type) {
            return body_type;
        }
        let Some(tail) = arena.arena.stmt_ids(arena.arena.block(block).statements).last() else {
            return body_type;
        };
        let tail = arena.arena.core_stmt_id(tail);
        let statement = arena.arena.stmt(tail);
        let crate::syntax::arena::ArenaStmtKind::Expr(value) = statement.kind else {
            return body_type;
        };
        self.propagating_statements.insert(statement.span);
        self.check_unit_statement_value_tail(Some(source), &body_type, statement.span, arena.arena.expr_span(value), None, false)
    }

    pub(super) fn schema_expectation_for_expr(
        &self,
        arena: &ArenaProgram,
        expression: ExprId,
    ) -> Option<super::super::constants::SchemaExpectation> {
        use super::super::constants::{SchemaComponent, SchemaExpectation};
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::Ident(_) => self
                .lookup_value_binding_for_expr(arena, expression)
                .binding()?
                .schemas.expectation
                .clone(),
            ArenaExprKind::Field { base, name } | ArenaExprKind::NullSafeField { base, name } => {
                self.schema_expectation_for_expr(arena, base)?
                    .value_context()
                    .children
                    .get(&SchemaComponent::Field(name))
                    .cloned()
            }
            ArenaExprKind::Index { base, .. } => {
                let context = self.schema_expectation_for_expr(arena, base)?;
                let ty = self.expr_types.get_expr(arena, base)?;
                let component = match ty.unvalidated() {
                    Type::List(_) => SchemaComponent::Item,
                    Type::Map(_, _) => SchemaComponent::Value,
                    _ => return None,
                };
                context.value_context().children.get(&component).cloned()
            }
            ArenaExprKind::Try(inner) => self
                .schema_expectation_for_expr(arena, inner)?
                .children
                .get(&SchemaComponent::Success)
                .cloned(),
            ArenaExprKind::CodecSchema { schema, .. } => {
                let context = self.record_constructors.annotation_expectation(&arena.arena, schema, self.current_namespace).ok()?;
                let mut result = SchemaExpectation::default();
                result.insert_child(SchemaComponent::Success, context); Some(result)
            }
            ArenaExprKind::Require { schema, .. } => {
                let context = match schema {
                    Some(schema) => self
                        .record_constructors
                        .annotation_expectation(&arena.arena, schema, self.current_namespace)
                        .ok()?,
                    None => self
                        .requirement_targets
                        .get(&arena.arena.expr_span(expression))?
                        .context
                        .clone(),
                };
                let mut result = SchemaExpectation::default();
                result.insert_child(SchemaComponent::Success, context);
                Some(result)
            }
            ArenaExprKind::Call { callee, .. } => match arena.arena.expr_kind(callee) {
                ArenaExprKind::Ident(name) => {
                    let declaration = self
                        .procs
                        .get(&name)
                        .or_else(|| self.pures.get(&name))
                        .or_else(|| self.streams.get(&name))?;
                    self.local_function_return_schema(*declaration)
                }
                ArenaExprKind::Field { base, name } => {
                    let ArenaExprKind::Ident(namespace) = arena.arena.expr_kind(base) else {
                        return None;
                    };
                    let qualified = crate::symbol::QualifiedName::new(namespace, name);
                    self.qualified_procs
                        .get(&qualified)
                        .or_else(|| self.qualified_pures.get(&qualified))
                        .or_else(|| self.qualified_streams.get(&qualified))?
                        .scheme()
                        .return_schema()
                        .and_then(crate::sema::constants::SchemaExpectation::closed_ground)
                }
                ArenaExprKind::Null
                | ArenaExprKind::Bool(_)
                | ArenaExprKind::Int(_)
                | ArenaExprKind::Float(_)
                | ArenaExprKind::Duration(_)
                | ArenaExprKind::Str(_)
                | ArenaExprKind::PathStr(_)
                | ArenaExprKind::GlobStr(_)
                | ArenaExprKind::FmtString(_)
                | ArenaExprKind::PathFmtString(_)
                | ArenaExprKind::Bytes(_)
                | ArenaExprKind::Regex(_)
                | ArenaExprKind::Item
                | ArenaExprKind::List(_)
                | ArenaExprKind::ListComp { .. }
                | ArenaExprKind::MapComp { .. }
                | ArenaExprKind::Record(_)
                | ArenaExprKind::If { .. }
                | ArenaExprKind::Match { .. }
                | ArenaExprKind::PatternTest { .. }
                | ArenaExprKind::PatternCondition { .. }
                | ArenaExprKind::Unary { .. }
                | ArenaExprKind::Binary { .. }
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
                | ArenaExprKind::ResourceScope { .. } => None,
            },
            ArenaExprKind::Null
            | ArenaExprKind::Bool(_)
            | ArenaExprKind::Int(_)
            | ArenaExprKind::Float(_)
            | ArenaExprKind::Duration(_)
            | ArenaExprKind::Str(_)
            | ArenaExprKind::PathStr(_)
            | ArenaExprKind::GlobStr(_)
            | ArenaExprKind::FmtString(_)
            | ArenaExprKind::PathFmtString(_)
            | ArenaExprKind::Bytes(_)
            | ArenaExprKind::Regex(_)
            | ArenaExprKind::Item
            | ArenaExprKind::List(_)
            | ArenaExprKind::ListComp { .. }
            | ArenaExprKind::MapComp { .. }
            | ArenaExprKind::Record(_)
            | ArenaExprKind::If { .. }
            | ArenaExprKind::Match { .. }
            | ArenaExprKind::PatternTest { .. }
            | ArenaExprKind::PatternCondition { .. }
            | ArenaExprKind::Unary { .. }
            | ArenaExprKind::Binary { .. }
            | ArenaExprKind::ValuePipelineCall { .. }
            | ArenaExprKind::Slice { .. }
            | ArenaExprKind::EnvString(_)
            | ArenaExprKind::EnvPathList
            | ArenaExprKind::Pipeline { .. }
            | ArenaExprKind::StructuredPipeline { .. }
            | ArenaExprKind::Run(_)
            | ArenaExprKind::Spawn(_)
            | ArenaExprKind::Wait(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ValueBlock(_)
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::JsonSchema(_)
            | ArenaExprKind::ResourceScope { .. } => None,
        }
    }

    // The contract of an unannotated module export must hold for each
    // observed declared schema, not only the schemas common to every arm.
    // This is separate from checked origins used for inference.
    pub(super) fn export_schemas_at(&self, span: Span) -> &[crate::sema::constants::SchemaExpectation] {
        self.export_schema_alternatives.get(&span).map_or(&[], Vec::as_slice)
    }

    fn export_block_schemas(&self, arena: &ArenaProgram, block: BlockId) -> &[crate::sema::constants::SchemaExpectation] {
        let Some(tail) = arena.arena.stmt_ids(arena.arena.block(block).statements).last() else { return &[] };
        self.export_schemas_at(arena.arena.stmt_span(arena.arena.core_stmt_id(tail)))
    }

    fn remember_export_schemas(&mut self, span: Span, schemas: Vec<crate::sema::constants::SchemaExpectation>) {
        let mut unique = Vec::new();
        for schema in schemas {
            if !unique.contains(&schema) { unique.push(schema); }
        }
        self.export_schema_alternatives.remove(&span);
        if !unique.is_empty() { self.export_schema_alternatives.insert(span, unique); }
    }

    fn derive_export_schemas(&self, arena: &ArenaProgram, expression: ExprId) -> Vec<crate::sema::constants::SchemaExpectation> {
        use crate::sema::constants::{SchemaComponent, SchemaExpectation};
        let schemas = |value| self.export_schemas_at(arena.arena.expr_span(value));
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::List(items) => arena.arena.list_elements(items).flat_map(|item| {
                schemas(item.value).iter().map(move |schema| {
                    if item.splice_span.is_some() { return schema.clone(); }
                    let mut list = SchemaExpectation::default();
                    list.insert_child(SchemaComponent::Item, schema.clone());
                    list
                })
            }).collect(),
            ArenaExprKind::If { branches, else_value } => arena.arena.if_expr_branches(branches).iter()
                .map(|branch| branch.value).chain([else_value])
                .filter(|&value| self.stream_expr_may_complete(arena, value))
                .flat_map(|value| schemas(value).iter().cloned()).collect(),
            ArenaExprKind::Match { arms, .. } => arena.arena.match_expr_arms(arms).iter()
                .map(|arm| arm.value).filter(|&value| self.stream_expr_may_complete(arena, value))
                .flat_map(|value| schemas(value).iter().cloned()).collect(),
            ArenaExprKind::ValueBlock(block) => self.export_block_schemas(arena, block).to_vec(),
            _ => self.schema_expectation_for_expr(arena, expression).into_iter().collect(),
        }
    }

    pub(super) fn checked_schema_for_expr(
        &self, arena: &ArenaProgram, expression: ExprId,
    ) -> Option<super::super::constants::SchemaExpectation> {
        self.checked_schema_origins.get(&arena.arena.expr_span(expression)).cloned()
    }

    fn derive_checked_schema_origin(
        &mut self, arena: &ArenaProgram, expression: ExprId,
    ) -> Option<super::super::constants::SchemaExpectation> {
        use super::super::constants::{SchemaComponent, SchemaExpectation};
        let span = arena.arena.expr_span(expression);
        if let Some(constructor) = self.record_constructor_instances.get(&span)
            .or_else(|| self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)))
                .and_then(|pending| pending.constructor_instances.get(&span)))
        {
            return self.record_constructors.instance_expectation(&arena.arena, constructor.instance.definition, &constructor.instance.arguments).ok();
        }
        if matches!(arena.arena.expr_kind(expression), ArenaExprKind::Call { .. })
            && let Some((schema, instance)) = self.pending_call_instantiations.get(&crate::sema::schemes::InstantiationSite::call(span))
                .and_then(crate::sema::value_materialization::InstantiationEvidence::invocation)
                .and_then(|(callable, instance)| callable.return_schema().map(|schema| (schema.clone(), instance.clone())))
        {
            return self.type_constraints.instantiate_schema(&schema, &instance, span).ok();
        }
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::If { branches, else_value } => return Self::common_checked_schema(
                arena.arena.if_expr_branches(branches).iter().map(|branch| branch.value).chain([else_value])
                    .filter(|&value| self.stream_expr_may_complete(arena, value))
                    .map(|value| self.checked_schema_for_expr(arena, value))),
            ArenaExprKind::Match { arms, .. } => return Self::common_checked_schema(
                arena.arena.match_expr_arms(arms).iter().map(|arm| arm.value)
                    .filter(|&value| self.stream_expr_may_complete(arena, value))
                    .map(|value| self.checked_schema_for_expr(arena, value))),
            ArenaExprKind::ValueBlock(block) => return self.checked_block_schema(arena, block),
            ArenaExprKind::Call { args, .. }
                if self.result_constructors.get(&span) == Some(&super::CheckedResultConstructor::Ok) => {
                    let argument = arena.arena.call_args(args).first()?;
                    let value = match argument.kind {
                        crate::syntax::arena::ArenaCallArgKind::Positional(value)
                        | crate::syntax::arena::ArenaCallArgKind::Named { value, .. } => value,
                        _ => return None,
                    };
                    let mut schema = SchemaExpectation::default();
                    schema.insert_child(SchemaComponent::Success, self.checked_schema_for_expr(arena, value)?);
                    return Some(schema);
                }
            _ => {}
        }
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::Ident(_) => {
                let binding = self.lookup_value_binding_for_expr(arena, expression).binding()?;
                (!binding.mutable).then(|| binding.schemas.origin.clone()).flatten()
            }
            ArenaExprKind::Field { base, name } | ArenaExprKind::NullSafeField { base, name } => self.checked_schema_for_expr(arena, base)?
                .value_context().children.get(&SchemaComponent::Field(name)).cloned(),
            ArenaExprKind::Try(inner) => self.checked_schema_for_expr(arena, inner)?
                .children.get(&SchemaComponent::Success).cloned(),
            ArenaExprKind::Index { base, .. } => {
                let context = self.checked_schema_for_expr(arena, base)?;
                let component = match self.expr_types.get_expr(arena, base)?.unvalidated() {
                    Type::List(_) => SchemaComponent::Item,
                    Type::Map(_, _) => SchemaComponent::Value,
                    _ => return None,
                };
                context.value_context().children.get(&component).cloned()
            }
            ArenaExprKind::Require { .. } | ArenaExprKind::Call { .. } => self.schema_expectation_for_expr(arena, expression),
            _ => None,
        }
    }

    pub(super) fn common_checked_schema(
        candidates: impl IntoIterator<Item = Option<super::super::constants::SchemaExpectation>>,
    ) -> Option<super::super::constants::SchemaExpectation> {
        let mut candidates = candidates.into_iter();
        let first = candidates.next()??;
        candidates.all(|candidate| candidate.as_ref() == Some(&first)).then_some(first)
    }

    pub(super) fn checked_block_schema(
        &self, arena: &ArenaProgram, block: BlockId,
    ) -> Option<super::super::constants::SchemaExpectation> {
        let statement = arena.arena.stmt_ids(arena.arena.block(block).statements).last()?;
        let span = arena.arena.stmt_span(arena.arena.core_stmt_id(statement));
        self.checked_schema_origins.get(&span).cloned()
    }

    pub(super) fn record_checked_tail_schema(&mut self, arena: &ArenaProgram, statement: crate::syntax::arena::StmtId) {
        use crate::syntax::arena::ArenaStmtKind;
        let statement = arena.arena.stmt(arena.arena.core_stmt_id(statement));
        let schema = match statement.kind {
            ArenaStmtKind::Expr(value) => self.checked_schema_for_expr(arena, value),
            ArenaStmtKind::TailBareIdent(name) => self.lookup_value_binding_at(name, statement.span)
                .binding().filter(|binding| !binding.mutable).and_then(|binding| binding.schemas.origin.clone()),
            ArenaStmtKind::If { branches, else_block: Some(otherwise) } => Self::common_checked_schema(
                arena.arena.if_branches(branches).iter().map(|branch| branch.block).chain([otherwise])
                    .filter(|&block| self.stream_block_may_complete(arena, block))
                    .map(|block| self.checked_block_schema(arena, block))),
            ArenaStmtKind::Match { arms, .. } => Self::common_checked_schema(
                arena.arena.match_arms(arms).iter().map(|arm| arm.block)
                    .filter(|&block| self.stream_block_may_complete(arena, block))
                    .map(|block| self.checked_block_schema(arena, block))),
            _ => None,
        };
        if self.current_exported {
            let schemas = match statement.kind {
                ArenaStmtKind::Expr(value) => self.export_schemas_at(arena.arena.expr_span(value)).to_vec(),
                ArenaStmtKind::TailBareIdent(name) => self.lookup_value_binding_at(name, statement.span)
                    .binding().and_then(|binding| binding.schemas.expectation.clone()).into_iter().collect(),
                ArenaStmtKind::If { branches, else_block: Some(otherwise) } => arena.arena.if_branches(branches).iter()
                    .map(|branch| branch.block).chain([otherwise]).filter(|&block| self.stream_block_may_complete(arena, block))
                    .flat_map(|block| self.export_block_schemas(arena, block).iter().cloned()).collect(),
                ArenaStmtKind::Match { arms, .. } => arena.arena.match_arms(arms).iter()
                    .map(|arm| arm.block).filter(|&block| self.stream_block_may_complete(arena, block))
                    .flat_map(|block| self.export_block_schemas(arena, block).iter().cloned()).collect(),
                _ => Vec::new(),
            };
            self.remember_export_schemas(statement.span, schemas);
        }
        self.checked_schema_origins.remove(&statement.span);
        if let Some(schema) = schema { self.checked_schema_origins.insert(statement.span, schema); }
    }

    pub(super) fn lookup_expr_ident(&mut self, name: Name, span: Span) -> Type {
        let binding_id = self
            .resolved_command_sites
            .get(&(span, name))
            .copied()
            .or_else(|| self.resolved_bindings.at(span, name));
        self.lookup_expr_ident_by_binding_id(name, span, binding_id)
    }

    pub(super) fn lookup_expr_ident_for_expr(
        &mut self,
        arena: &ArenaProgram,
        expression: ExprId,
        span: Span,
    ) -> Type {
        let ArenaExprKind::Ident(name) = arena.arena.expr_kind(expression) else {
            unreachable!();
        };
        let binding_id = self.resolved_bindings.expressions.get(&expression).copied();
        self.lookup_expr_ident_by_binding_id(name, span, binding_id)
    }

    fn lookup_expr_ident_by_binding_id(
        &mut self,
        name: Name,
        span: Span,
        binding_id: Option<super::BindingId>,
    ) -> Type {
        if name == "_" {
            return self.report_missing_identifier(name, span);
        }
        let selected = match binding_id {
            Some(id) => self.scopes.iter().rev().find_map(|scope| {
                scope.get(&name).filter(|binding| binding.id == Some(id)).map(|binding| (binding, scope.guard))
            }),
            None => self.scopes.iter().rev().find_map(|scope| scope.get(&name).map(|binding| (binding, scope.guard)))
                .filter(|(binding, _)| binding.recovery),
        };
        if binding_id.is_some() && selected.is_none() {
            return self.report_missing_identifier(name, span);
        }
        let source_guard = selected.and_then(|(binding, guard)| guard.map(|guard| (guard, binding.ty.clone())));
        let guarded_binding = selected.and_then(|(binding, owner)| {
            let guard = self.scopes.last()?.guard?;
            (owner != Some(guard) && binding.ty.contains_inference()).then(|| (guard, binding.clone()))
        });
        let mut binding = selected.map(|(binding, _)| {
            let alias = binding.callable_alias.clone();
            let latent_stream_error = binding.latent_stream_error;
            let ty = self.type_constraints.resolve(&binding.ty).unwrap_or(Type::Invalid);
            (ty, alias, latent_stream_error)
        });
        if let Some((guard, ty)) = source_guard
            && let Err(error) = self.type_constraints.note_guard_view_read(guard, &ty) {
            self.error(span, &format!("guarded view read is invalid: {error:?}"), crate::diagnostic::DiagnosticCode::CheckLocalInference);
            return Type::Invalid;
        }
        if let Some((guard, mut captured)) = guarded_binding {
            match self.type_constraints.register_guard_read(guard, captured.ty.clone(), span, self.callable_solver_level()) {
                Ok(view) => {
                    if captured.unrefined_ty.is_none() { captured.unrefined_ty = Some(captured.ty.clone()); }
                    captured.ty = view.clone();
                    self.current_scope_mut().insert(name, captured);
                    binding.as_mut().expect("guarded read has a source binding").0 = view;
                }
                Err(error) => {
                    self.error(span, &format!("guarded read source is invalid: {error:?}"), crate::diagnostic::DiagnosticCode::CheckLocalInference);
                    return Type::Invalid;
                }
            }
        }
        self.lookup_expr_ident_from_binding(name, span, binding)
    }

    fn lookup_expr_ident_from_binding(
        &mut self,
        name: Name,
        span: Span,
        binding: Option<(Type, Option<super::CallableAlias>, bool)>,
    ) -> Type {
        if name == "_" {
            return self.report_missing_identifier(name, span);
        }
        if let Some((binding_ty, alias, latent_stream_error)) = binding {
            if let Some(alias) = alias {
                self.record_callable_alias(span, &alias);
            }
            if latent_stream_error {
                self.latent_stream_error_spans.insert(span);
            }
            return binding_ty;
        }
        if let Some(info) = self.tag_variants.get(&name).cloned()
            && info.field_count == 0
        {
            return Type::Tag(info.type_name);
        }
        if let Some(declaration) = self.procs.get(&name).copied() {
            let target = self.local_function_target(declaration);
            self.record_function_value_target(span, target);
            return Type::Function(crate::sema::types::CallableKind::Proc);
        }
        if let Some(declaration) = self.pures.get(&name).copied() {
            let target = self.local_function_target(declaration);
            self.record_function_value_target(span, target);
            return Type::Function(crate::sema::types::CallableKind::Pure);
        }
        if let Some(declaration) = self.streams.get(&name).copied() {
            let target = self.local_function_target(declaration);
            self.record_function_value_target(span, target);
            return Type::Function(crate::sema::types::CallableKind::Stream);
        }
        if api_spec().module(&name.as_str()).is_some() {
            self.diagnostics.push(
                Diagnostic::error(format!(
                    "standard module `{name}` is a namespace, not a value"
                ))
                .with_code(DiagnosticCode::CheckModuleMember)
                .with_label(Label::primary(span, "call one of its functions instead")),
            );
            return Type::Unknown;
        }
        if name == "ARGV" && !self.streams.contains_key(&name) {
            let shadowed_args = self
                .scopes
                .iter()
                .skip(1)
                .any(|scope| scope.contains_key(&Name::intern("args")));
            self.removed_compatibility_name(span, "ARGV", "args", !shadowed_args);
            return Type::List(Box::new(Type::Str));
        }
        self.report_unresolved_name(name, span);
        Type::Unknown
    }

    pub(super) fn report_missing_identifier(&mut self, name: Name, span: Span) -> Type {
        if name == "_" {
            self.error(
                span,
                "`_` is only a whole argument placeholder in an immediate value pipeline call",
                DiagnosticCode::CheckPipelineHole,
            );
            Type::Invalid
        } else {
            self.report_unresolved_name(name, span);
            Type::Unknown
        }
    }

    pub(super) fn report_unresolved_name(&mut self, name: Name, span: Span) {
        let text = name.as_str();
        let text: &str = text.as_ref();
        let mut diagnostic = Diagnostic::error(format!("unresolved name `{text}`"))
            .with_code(DiagnosticCode::CheckUnresolvedName)
            .with_label(Label::primary(span, "unresolved name"));
        let literal = match text {
            "None" | "Null" | "NULL" | "nil" | "undefined" => Some("null"),
            "True" | "TRUE" => Some("true"),
            "False" | "FALSE" => Some("false"),
            _ => None,
        };
        if let Some(literal) = literal {
            diagnostic = diagnostic.with_fix_hint(super::FixHint::replacement(
                span,
                format!("XSH spells it `{literal}`"),
                literal,
            ));
        } else if text.len() > 1
            && text
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            diagnostic = diagnostic.with_note(format!(
                "environment variables are not names in XSH; read this one with `env.Str.{text}?`"
            ));
        } else if let Some(nearby) = self.nearby_visible_name(text) {
            diagnostic = diagnostic.with_note(format!("did you mean `{nearby}`?"));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn nearby_visible_name(&self, unknown: &str) -> Option<String> {
        let scoped = self.scopes.iter().flat_map(|scope| scope.keys().copied());
        let callables = self.procs.keys().chain(self.pures.keys()).copied();
        super::method::nearest_name(
            unknown,
            scoped
                .chain(callables)
                .map(|name| name.as_str().to_string()),
        )
    }

    /// A typo of a known record field names the nearest field.
    pub(super) fn report_unknown_field<'n>(
        &mut self,
        span: Span,
        name: Name,
        fields: impl Iterator<Item = &'n Name>,
    ) {
        let unknown = name.as_str();
        let unknown: &str = unknown.as_ref();
        let mut diagnostic =
            Diagnostic::error(format!("unknown field `{unknown}` on known record type"))
                .with_code(DiagnosticCode::CheckUnknownField)
                .with_label(Label::primary(span, "unknown field on known record type"));
        if let Some(nearby) =
            super::method::nearest_name(unknown, fields.map(|field| field.as_str().to_string()))
        {
            diagnostic = diagnostic.with_note(format!("did you mean `{nearby}`?"));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn lookup_record_shorthand(&mut self, name: Name, span: Span) -> Type {
        let ty = self.lookup_expr_ident(name, span);
        if self.selected_function_calls.contains_key(&span) {
            self.expr_types.insert(span, ty.clone());
        }
        if name == "ARGV"
            && let Some(diagnostic) = self.diagnostics.last_mut()
            && diagnostic.code == Some(DiagnosticCode::CheckCompatibilityVocabulary)
        {
            for hint in &mut diagnostic.fix_hints {
                if hint.span == Some(span) && hint.replacement.as_deref() == Some("args") {
                    hint.replacement = Some("ARGV: args".to_string());
                }
            }
        }
        ty
    }

    /// `e"NAME"` reads like `env.Str.NAME`: `Result[Str]`, failing when the
    /// variable is unset or not UTF-8.
    pub(super) fn check_env_string(&mut self, span: Span) -> Type {
        self.require_effect(Effect::Env, span, "environment lookup");
        if self.boundary.in_pure {
            self.error(
                span,
                "environment lookup is not allowed in pure functions",
                DiagnosticCode::CheckPureEffect,
            );
        }
        Type::Result(Box::new(Type::Str), Box::new(Type::Error))
    }

    pub(super) fn check_process_effect(&mut self, span: Span, form: &str) {
        self.record_required_effect(Effect::Process, span);
        if self.boundary.in_pure {
            self.error(
                span,
                &format!("{form} forms are not allowed in pure functions"),
                DiagnosticCode::CheckPureRun,
            );
        } else {
            self.check_required_effect_clause(
                Effect::Process,
                span,
                &format!("{form} requires the `process` effect"),
                form,
            );
        }
        self.check_effect_not_excluded(&Effect::Process, span, form);
    }
}

/// Arena-native port of [`Checker::check_expr`] and its callees.
///
/// This is the live arena checker path used by `check_arena_with_options`.
impl Checker {
    pub(super) fn check_expr_or_run_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        expected: Option<&Type>,
    ) -> Type {
        self.check_expr_or_run_with_expectation_arena(
            arena,
            source,
            value,
            expected.map(super::types::TypeExpectation::Required),
        )
    }

    pub(super) fn check_expr_or_run_with_expectation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        expectation: Option<super::types::TypeExpectation<'_>>,
    ) -> Type {
        match value {
            ArenaExprOrRun::Expr(id) => {
                self.check_expr_with_expectation_arena(arena, source, id, expectation)
            }
            ArenaExprOrRun::Run(run_id) => {
                let ty = self.check_run_expr_arena(arena, source, run_id);
                let span = arena.arena.span(arena.arena.run_form(run_id).span);
                self.expr_types.insert(span, ty.clone());
                ty
            }
        }
    }

    pub(super) fn check_expr_with_schema_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        expected: Option<&Type>,
        schema: Option<crate::sema::constants::SchemaExpectation>,
    ) -> Type {
        self.check_expr_with_expectation_and_schema_arena(
            arena,
            source,
            value,
            expected.map(super::types::TypeExpectation::Required),
            schema,
        )
    }

    pub(super) fn check_expr_with_expectation_and_schema_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        expectation: Option<super::types::TypeExpectation<'_>>,
        schema: Option<crate::sema::constants::SchemaExpectation>,
    ) -> Type {
        let previous = std::mem::replace(&mut self.boundary.expected_schema, schema);
        let actual = self.check_expr_or_run_with_expectation_arena(arena, source, value, expectation);
        self.boundary.expected_schema = previous;
        actual
    }

    pub(super) fn check_expr_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: ExprId,
        expected: Option<&Type>,
    ) -> Type {
        self.check_expr_with_expectation_arena(
            arena,
            source,
            id,
            expected.map(super::types::TypeExpectation::Required),
        )
    }

    pub(super) fn check_expr_with_expectation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: ExprId,
        expectation: Option<super::types::TypeExpectation<'_>>,
    ) -> Type {
        self.record_guarded_node(arena.arena.expr_span(id));
        let expectation = expectation.filter(|expectation| !matches!(expectation, super::types::TypeExpectation::BranchCandidate(Type::Null)));
        let expected = expectation.map(super::types::TypeExpectation::context);
        let previous = self.boundary.expected_schema.clone();
        if expected.is_none() {
            self.boundary.expected_schema = None;
        }
        let resolved = expected
            .filter(|ty| !crate::sema::constraints::resolves_unchanged(ty))
            .and_then(|ty| self.type_constraints.resolve(ty).ok());
        let control = std::mem::take(&mut self.boundary.control_condition);
        let outer_control = std::mem::replace(&mut self.boundary.in_control_position, control);
        let expected = resolved.as_ref().or(expected);
        let expectation = expectation.map(|expectation| {
            expectation.with_context(expected.expect("an expectation has a context type"))
        });
        let owns_record_scope = self.begin_record_constructor_scope(arena, id);
        let actual = self.check_expr_arena_inner(arena, source, id, expectation);
        let actual = if owns_record_scope {
            let actual = self.prepare_local_record_input(arena, id, expected, actual);
            self.finish_record_constructor_scope(arena, id);
            actual
        } else { actual };
        let actual = self.name_typed_callable(arena, id, actual, expected);
        self.boundary.in_control_position = outer_control;
        let mut actual = self.propagate_condition_arena(arena, id, control, actual);
        self.boundary.expected_schema = previous;
        if actual == Type::Any {
            self.record_dynamic_require_receiver(arena, source, id, expected);
        }
        if let Some(super::types::TypeExpectation::Required(expected)) = expectation {
            if matches!(arena.arena.expr_kind(id), ArenaExprKind::Ident(_))
                && self.lookup_value_binding_for_expr(arena, id).binding().is_some_and(super::Binding::names_static_import)
            {
                actual = self.materialize_static_contract_value(arena, arena.arena.expr_span(id), expected, &actual).unwrap_or(actual);
            }
        }
        self.record_checked_expression_origins(arena, id, &actual);
        actual
    }

    pub(super) fn record_checked_expression_origins(&mut self, arena: &ArenaProgram, expression: ExprId, actual: &Type) {
        self.record_checked_stream_origin(arena, expression, actual);
        let span = arena.arena.expr_span(expression);
        if self.current_exported {
            let schemas = if actual.contains_typed_callable() { self.derive_export_schemas(arena, expression) } else { Vec::new() };
            self.remember_export_schemas(span, schemas);
        }
        self.checked_schema_origins.remove(&span);
        if let Some(schema) = self.derive_checked_schema_origin(arena, expression) { self.checked_schema_origins.insert(span, schema); }
    }

    /// Records how a `.require(T)?` fix on this `Any` expression is written:
    /// whether it must be grouped, and the target a bare `.require()` would
    /// infer in its place. The fix inserts text around the span and never
    /// copies it, because linked modules are checked with the entry's source
    /// text. A `$name` command shorthand takes no suffix.
    fn record_dynamic_require_receiver(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: ExprId,
        expected: Option<&Type>,
    ) {
        let expr = arena.arena.expr(id);
        if let ArenaExprKind::Ident(name) = expr.kind
            && expr.span.end() - expr.span.start() != name.as_str().len()
        {
            return;
        }
        // The `.require(` follow never consults the source text.
        let context = crate::syntax::grouping::Context {
            slot: crate::syntax::grouping::Slot::Postfix { dotted: false },
            ..crate::syntax::grouping::Context::open(crate::syntax::grouping::Follow::adjacent(
                crate::syntax::grouping::FollowToken::Require,
            ))
        };
        let grouped = crate::syntax::grouping::needs_parens(&arena.arena, source, id, context);
        let schema = expected.and(self.boundary.expected_schema.as_ref());
        let inferred = super::expected::infer_requirement_target(
            &arena.arena,
            expected,
            schema,
            &self.type_constraints,
        )
        .map(|target| target.ty);
        self.dynamic_require_receivers.insert(
            expr.span,
            super::DynamicRequireReceiver { grouped, inferred },
        );
    }

    /// A `Result[Bool]` in a control position of a condition cannot be the
    /// condition's value, so its failure propagates and the `Bool` remains.
    /// The decision is published for lowering; outside a control position the
    /// type is unchanged and a `Result` stays data.
    fn propagate_condition_arena(
        &mut self,
        arena: &ArenaProgram,
        id: ExprId,
        control: bool,
        actual: Type,
    ) -> Type {
        let expr = arena.arena.expr(id);
        let result_bool = |ty: &Type| matches!(ty, Type::Result(ok, _) if **ok == Type::Bool);
        if control && result_bool(&actual) {
            self.condition_operand_types.insert(expr.span, actual.clone());
            self.propagating_conditions.insert(expr.span);
            self.record_condition_error(&actual, expr.span);
            return Type::Bool;
        }
        self.propagating_conditions.remove(&expr.span);
        self.condition_operand_types.remove(&expr.span);
        if control
            && let ArenaExprKind::Try(operand) = expr.kind
            && self
                .expr_types
                .get(&arena.arena.expr_span(operand))
                .is_some_and(result_bool)
        {
            self.redundant_condition_propagations.insert(expr.span);
        } else {
            self.redundant_condition_propagations.remove(&expr.span);
        }
        actual
    }

    fn check_expr_arena_inner(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: ExprId,
        expectation: Option<super::types::TypeExpectation<'_>>,
    ) -> Type {
        let expected = expectation.map(super::types::TypeExpectation::context);
        if let Some(record) = self.argument_projection_sources.remove(&id) {
            let actual = if let Some((expected, schema)) =
                self.argument_projection_contexts.remove(&record)
            {
                self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(record),
                    Some(&expected),
                    Some(schema),
                )
            } else {
                self.check_expr_arena(arena, source, record, None)
            };
            if let Type::Record(fields) = actual {
                for (projection, ty) in &mut self.argument_projection_types {
                    if let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(*projection)
                        && base == record
                        && let Some(actual) = fields.get(&name)
                    {
                        *ty = actual.clone();
                    }
                }
            }
        }
        if let Some(ty) = self.argument_projection_types.get(&id) {
            return ty.clone();
        }
        self.condition_proofs.remove(&id);
        let expr = arena.arena.expr(id);
        if matches!(
            expr.kind,
            ArenaExprKind::If { .. } | ArenaExprKind::Match { .. } | ArenaExprKind::ValueBlock(_)
        ) {
            self.branch_constructs.insert(expr.span);
        }
        if let Some(ty) = self.prepared_constants.types.get(&id) {
            let ty = ty.clone();
            self.expr_types.insert_expr(arena, id, ty.clone());
            return ty;
        }
        let ty = match &expr.kind {
            ArenaExprKind::Null => Type::Null,
            ArenaExprKind::Bool(_) => Type::Bool,
            ArenaExprKind::Int(value) => {
                let literal = arena.arena.int_literal(*value);
                // A size literal counts bytes, so it is never negative.
                let ty = if literal.is_size() {
                    if literal.value().is_none() {
                        self.error(
                            expr.span,
                            "size literal exceeds 9223372036854775807 bytes",
                            DiagnosticCode::CheckSizeLiteral,
                        );
                    }
                    Type::UInt
                } else {
                    if literal.value().is_none() {
                        self.error(
                            expr.span,
                            "integer literal is outside the 64-bit signed range",
                            DiagnosticCode::CheckIntLiteral,
                        );
                    }
                    Type::Int
                };
                // Where a bounded integer is wanted the literal's value is
                // judged against the bounds, and the literal has that type.
                let bounded = literal.value().and_then(|value| {
                    self.validated_int_in_context(expected?, value, expr.span)
                });
                bounded.unwrap_or(ty)
            }
            ArenaExprKind::Float(_) => Type::Float,
            ArenaExprKind::Duration(value) => {
                // An unrepresentable literal used to check and then fail
                // preparation, which has no value to encode.
                if arena.arena.duration_literal(*value).millis().is_none() {
                    self.error(
                        expr.span,
                        "duration literal exceeds 18446744073709551615ms",
                        DiagnosticCode::CheckDurationLiteral,
                    );
                }
                Type::Duration
            }
            ArenaExprKind::Str(value) => {
                self.check_string_literal(arena, expr.span, *value, expected)
            }
            ArenaExprKind::Regex(_) => Type::Regex,
            ArenaExprKind::PathStr(value) => {
                match expected.and_then(|expected| self.validated_path_expectation(expected)) {
                    Some(validated) => {
                        let text = arena.arena.string_literal(*value).clone();
                        self.validated_static_path_literal(&validated, text.as_bytes(), expr.span)
                    }
                    None => Type::Path,
                }
            }
            ArenaExprKind::GlobStr(_) => {
                if self.boundary.in_pure {
                    self.error(
                        expr.span,
                        "glob expansion is not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                } else {
                    self.require_effect(Effect::Fs, expr.span, "glob expansion");
                }
                Type::List(Box::new(Type::Path))
            }
            ArenaExprKind::FmtString(parts) => {
                self.check_fmt_string_arena(arena, source, *parts, expr.span)
            }
            ArenaExprKind::PathFmtString(parts) => {
                self.check_fmt_string_arena(arena, source, *parts, expr.span);
                match expected.and_then(|expected| self.validated_path_expectation(expected)) {
                    Some(validated) => self.validated_interpolated_path_literal(
                        arena, source, &validated, *parts, expr.span,
                    ),
                    None => Type::Path,
                }
            }
            ArenaExprKind::Bytes(_) => Type::Bytes,
            ArenaExprKind::Ident(name) => {
                if *name == "_" {
                    self.pipeline_hole_types.get(&expr.span).cloned().unwrap_or_else(|| {
                        self.error(expr.span, "`_` is only a whole argument placeholder in an immediate value pipeline call", DiagnosticCode::CheckPipelineHole);
                        Type::Invalid
                    })
                } else {
                    let name_span = if *name == "ARGV"
                        && expr.span.end() - expr.span.start() == "ARGV".len() + 1
                    {
                        Span::new(expr.span.source_id, expr.span.start() + 1, expr.span.end())
                    } else {
                        expr.span
                    };
                    let ty = self.lookup_expr_ident_for_expr(arena, id, name_span);
                    self.check_item_read(ty)
                }
            }
            ArenaExprKind::ValuePipelineCall { input, call, hole } => {
                let input_ty = self.check_expr_arena(arena, source, *input, None);
                let hole_span = arena.arena.expr_span(*hole);
                let previous = self.pipeline_hole_types.insert(hole_span, input_ty);
                let ty = self.check_expr_arena(arena, source, *call, expected);
                match previous {
                    Some(previous) => {
                        self.pipeline_hole_types.insert(hole_span, previous);
                    }
                    None => {
                        self.pipeline_hole_types.remove(&hole_span);
                    }
                }
                ty
            }
            ArenaExprKind::Item => {
                let ty = self.check_item_arena(arena, id, expr.span);
                self.check_item_read(ty)
            }
            ArenaExprKind::List(items) => {
                self.check_list_arena(arena, source, id, *items, expected, expr.span)
            }
            ArenaExprKind::Record(fields) => {
                self.check_record_arena(arena, source, *fields, expected, expr.span)
            }
            ArenaExprKind::ErrorContext { message, block } => {
                let ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(*message),
                    Some(&Type::Str),
                    None,
                );
                self.expect_type(&Type::Str, &ty, arena.arena.expr_span(*message));
                self.push_scope();
                let ty = self.check_tail_block_with_expectation_arena(
                    arena,
                    source,
                    *block,
                    expectation,
                );
                self.pop_scope();
                ty
            }
            ArenaExprKind::ContextScope {
                kind,
                input,
                block,
                value_body,
            } => {
                use crate::syntax::arena::ContextScopeKind;
                let tail_value = std::mem::replace(&mut self.boundary.context_scope_tail_value, false);
                if self.boundary.in_pure {
                    self.error(
                        expr.span,
                        "context scopes are not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                }
                match kind {
                    ContextScopeKind::Cwd | ContextScopeKind::Env => self.require_effect(
                        crate::syntax::node::Effect::Env,
                        expr.span,
                        "context scopes",
                    ),
                    ContextScopeKind::Within => self.require_effect(
                        crate::syntax::node::Effect::Time,
                        expr.span,
                        "`within` scopes",
                    ),
                }
                let input_type = self.check_expr_arena(
                    arena,
                    source,
                    *input,
                    matches!(kind, ContextScopeKind::Within).then_some(&Type::Duration),
                );
                match kind {
                    ContextScopeKind::Within => {
                        if !input_type.accepts_context_scope_input(*kind) {
                            let span = arena.arena.expr_span(*input);
                            self.reject_context_scope_input(span, "`within` requires a Duration", &input_type, Self::operand_subject(source, span), *kind);
                        }
                    }
                    ContextScopeKind::Cwd => {
                        if !input_type.accepts_context_scope_input(*kind) {
                            let span = arena.arena.expr_span(*input);
                            self.reject_context_scope_input(span, "cwd scope requires Path or Str", &input_type, Self::operand_subject(source, span), *kind);
                        }
                    }
                    ContextScopeKind::Env => {
                        let values = match &input_type {
                            Type::Record(fields) => Some(fields.values().collect::<Vec<_>>()),
                            Type::Map(key, value) if **key == Type::Str => {
                                Some(vec![value.as_ref()])
                            }
                            Type::Unknown | Type::Invalid => None,
                            _ => {
                                let span = arena.arena.expr_span(*input);
                                self.reject_context_scope_input(span, "environment overlay requires a Record or string-keyed Map", &input_type, Self::operand_subject(source, span), *kind);
                                None
                            }
                        };
                        if values.is_some_and(|values| values.into_iter().any(|value| !self.require_value_conversion(value, crate::sema::schemes::ValueConversion::Env, arena.arena.expr_span(*input))))
                        {
                            self.error(
                                arena.arena.expr_span(*input),
                                "environment values must convert to one scalar argv item or be a List[Path]",
                                DiagnosticCode::CheckEnvValue,
                            );
                        }
                    }
                }
                let outer_env_depth = self.boundary.env_scope_parallel_depth;
                if matches!(kind, ContextScopeKind::Env) {
                    self.boundary.env_scope_parallel_depth = self.boundary.parallel_callback_depth;
                }
                self.boundary.context_scope_depths.push(self.scopes.len());
                self.push_scope();
                let within = usize::from(matches!(kind, ContextScopeKind::Within));
                self.boundary.within_block_depth += within;
                let body_type = if *value_body
                    || tail_value
                    || matches!(expected, Some(Type::Result(ok, _)) if **ok != Type::Unit)
                {
                    let expected = match expected {
                        Some(Type::Result(ok, _)) => Some(ok.as_ref()),
                        _ => None,
                    };
                    self.check_tail_block_arena(arena, source, *block, expected)
                } else {
                    self.check_block_arena(arena, source, *block);
                    Type::Unit
                };
                let body_type = if tail_value && !*value_body && expected.is_none() {
                    self.scope_tail_statement_result(arena, source, *block, body_type)
                } else {
                    body_type
                };
                self.boundary.within_block_depth -= within;
                self.pop_scope();
                self.boundary.context_scope_depths.pop();
                self.boundary.env_scope_parallel_depth = outer_env_depth;
                if !body_type.can_escape_context_scope() {
                    self.error(
                        expr.span,
                        "a live producer or host handle cannot escape a restored context",
                        DiagnosticCode::CheckContextScopeEscape,
                    );
                }
                self.boundary.context_scope_tail_value = tail_value;
                Type::Result(Box::new(body_type), Box::new(Type::Error))
            }
            ArenaExprKind::TempDirScope {
                path,
                block,
                value_body,
            } => {
                let tail_value = std::mem::replace(&mut self.boundary.context_scope_tail_value, false);
                if self.boundary.in_pure {
                    self.error(
                        expr.span,
                        "`tempdir` scopes are not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                }
                self.require_effect(crate::syntax::node::Effect::Fs, expr.span, "`tempdir`");
                self.require_effect(crate::syntax::node::Effect::Error, expr.span, "`tempdir`");
                if let Some(path) = path {
                    let ty = self.check_expr_arena(arena, source, *path, Some(&Type::Path));
                    self.expect_type(&Type::Path, &ty, arena.arena.expr_span(*path));
                }
                // The scope's own steps propagate past its `Result`: the
                // removal of the directory, and in a fresh one also the read
                // of its path.
                let steps = if path.is_some() { 1 } else { 2 };
                if let Some(errors) = self.boundary.error_boundary_errors.last_mut() {
                    errors.extend(std::iter::repeat_n((crate::sema::wrapper_operation::WrapperErrorContribution::Explicit(Type::Error), expr.span), steps));
                }
                self.push_scope();
                if let Some(param) = arena
                    .arena
                    .block_params(arena.arena.block(*block).params)
                    .first()
                    && param.name != "_"
                {
                    self.define(
                        param.name,
                        super::Binding::new(Type::Path, false),
                        arena.arena.span(param.span),
                    );
                }
                let body_type = if *value_body
                    || tail_value
                    || matches!(expected, Some(Type::Result(ok, _)) if **ok != Type::Unit)
                {
                    let expected = match expected {
                        Some(Type::Result(ok, _)) => Some(ok.as_ref()),
                        _ => None,
                    };
                    self.check_tail_block_contents_arena(arena, source, *block, expected)
                } else {
                    self.check_statement_block_contents_arena(arena, source, *block);
                    Type::Unit
                };
                let body_type = if tail_value && !*value_body && expected.is_none() {
                    self.scope_tail_statement_result(arena, source, *block, body_type)
                } else {
                    body_type
                };
                self.pop_scope();
                self.boundary.context_scope_tail_value = tail_value;
                Type::Result(Box::new(body_type), Box::new(Type::Error))
            }
            ArenaExprKind::ResourceScope {
                bindings,
                block,
                value_body,
            } => {
                let tail_value = std::mem::replace(&mut self.boundary.context_scope_tail_value, false);
                if self.boundary.in_pure {
                    self.error(
                        expr.span,
                        "a `with` resource scope is not allowed in pure functions",
                        DiagnosticCode::CheckPureEffect,
                    );
                }
                self.require_effect(crate::syntax::node::Effect::Fs, expr.span, "`with`");
                self.push_scope();
                // Each value is evaluated with the names before it in scope:
                // a later resource may be opened through an earlier one.
                let mut kinds = Vec::new();
                for binding in arena.arena.with_bindings(*bindings) {
                    let ty = self.check_expr_arena(arena, source, binding.initializer, None);
                    let value_span = arena.arena.expr_span(binding.initializer);
                    match crate::modules::managed_resource_for(&ty) {
                        Some(kind) => kinds.push(kind),
                        None => self.reject_unmanaged_resource(&ty, value_span),
                    }
                    let binding_span = arena.arena.span(binding.span);
                    if self.current_scope().contains_key(&binding.name) {
                        self.error(
                            binding_span,
                            "duplicate name in scope",
                            DiagnosticCode::CheckDuplicateName,
                        );
                    }
                    if binding.name.as_str() != "_" {
                        self.define(binding.name, super::Binding::new(ty, false), binding_span);
                    }
                }
                // Lowering releases by these kinds; a scope with a rejected
                // binding publishes none.
                if kinds.len() == bindings.len as usize {
                    self.resource_scopes.insert(expr.span, kinds);
                } else {
                    self.resource_scopes.remove(&expr.span);
                }
                let body_type = if *value_body
                    || tail_value
                    || matches!(expected, Some(Type::Result(ok, _)) if **ok != Type::Unit)
                {
                    let expected = match expected {
                        Some(Type::Result(ok, _)) => Some(ok.as_ref()),
                        _ => None,
                    };
                    self.check_tail_block_contents_arena(arena, source, *block, expected)
                } else {
                    self.check_statement_block_contents_arena(arena, source, *block);
                    Type::Unit
                };
                let body_type = if tail_value && !*value_body && expected.is_none() {
                    self.scope_tail_statement_result(arena, source, *block, body_type)
                } else {
                    body_type
                };
                self.pop_scope();
                self.boundary.context_scope_tail_value = tail_value;
                Type::Result(Box::new(body_type), Box::new(Type::Error))
            }
            ArenaExprKind::ValueBlock(block) => {
                if let Some(param) = arena
                    .arena
                    .block_params(arena.arena.block(*block).params)
                    .first()
                {
                    self.error(
                        arena.arena.span(param.span),
                        "parameter value blocks require a Result fallback",
                        DiagnosticCode::CheckFallbackBlockContext,
                    );
                }
                self.push_scope();
                let ty = self.check_tail_block_with_expectation_arena(
                    arena,
                    source,
                    *block,
                    expectation,
                );
                self.pop_scope();
                self.publish_value_block_exit_arena(arena, id);
                ty
            }
            ArenaExprKind::If {
                branches,
                else_value,
            } => self.check_if_expr_arena(arena, source, id, *branches, *else_value, expectation, super::stmt::TailCheckingPurpose::Value),
            ArenaExprKind::Unary { op, expr: inner } => {
                let operand = self.check_unary_arena(arena, source, *op, *inner);
                // `-5` where a bounded integer is wanted is a literal with
                // its sign, judged against the bounds as one.
                let negated = (*op == UnaryOp::Neg)
                    .then(|| match arena.arena.expr_kind(*inner) {
                        ArenaExprKind::Int(literal) => {
                            let literal = arena.arena.int_literal(literal);
                            (!literal.is_size())
                                .then(|| literal.value()?.checked_neg())
                                .flatten()
                        }
                        _ => None,
                    })
                    .flatten();
                let bounded = negated.and_then(|value| {
                    self.validated_int_in_context(expected?, value, expr.span)
                });
                bounded.unwrap_or(operand)
            }
            ArenaExprKind::Binary { op, left, right } => {
                let diagnostics = self.diagnostics.len();
                let ty = self.check_binary_arena(arena, source, *op, *left, *right, expected);
                let left_span = arena.arena.expr_span(*left);
                let right_span = arena.arena.expr_span(*right);
                self.publish_binary_operator(id, *op, diagnostics, Some(Span::new(left_span.source_id, left_span.start(), right_span.end())));
                ty
            }
            ArenaExprKind::Field { base, name }
                if matches!(arena.arena.expr_kind(*base), ArenaExprKind::Item)
                    && !self.item_shorthand_in_scope() =>
            {
                self.check_inferred_variant_value(*name, expected, expr.span)
            }
            ArenaExprKind::Field { base, name } => {
                let view = self.guarded_field_view_arena(arena, id);
                if let Some(view) = &view
                    && let Some(guard) = self.scopes.last().and_then(|scope| scope.guard)
                    && let Err(error) = self.type_constraints.note_guard_view_read(guard, view)
                {
                    self.error(expr.span, &format!("guarded field view is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                    return Type::Invalid;
                }
                let projection_source = self.guarded_field_source_arena(arena, id);
                let ty = self.check_field_arena(arena, source, *base, *name, expr.span, expected, projection_source);
                view.unwrap_or(ty)
            }
            ArenaExprKind::NullSafeField { base, name } => {
                self.check_null_safe_field_arena(arena, source, *base, *name, expr.span)
            }
            ArenaExprKind::Index {
                base,
                index,
                guarded,
            } => self.check_index_arena(arena, source, *base, *index, *guarded, expr.span),
            ArenaExprKind::Slice {
                base,
                start,
                end,
                guarded,
            } => self.check_slice_arena(arena, source, *base, *start, *end, *guarded, expr.span),
            ArenaExprKind::EnvString(_) => self.check_env_string(expr.span),
            ArenaExprKind::EnvPathList => {
                self.require_effect(Effect::Env, expr.span, "environment path lookup");
                Type::EnvPathList
            }
            ArenaExprKind::Pipeline { stages, .. } => {
                self.report_value_stage_not_call(arena, source, expr.span, *stages);
                Type::Unknown
            }
            ArenaExprKind::StructuredPipeline { input, stages } => {
                self.check_structured_pipeline_arena(arena, source, *input, *stages, expected)
            }
            ArenaExprKind::Try(inner) => {
                let inner_expected = expected
                    .cloned()
                    .map(|ty| Type::Result(Box::new(ty), Box::new(Type::Error)));
                let schema = self.boundary.expected_schema.clone().map(|schema| {
                    let mut wrapped = crate::sema::constants::SchemaExpectation::default();
                    wrapped.insert_child(crate::sema::constants::SchemaComponent::Success, schema);
                    wrapped
                });
                let ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(*inner),
                    inner_expected.as_ref(),
                    schema,
                );
                if self
                    .discardable_values
                    .contains(&arena.arena.expr_span(*inner))
                {
                    self.discardable_values.insert(expr.span);
                }
                if self.plain_postfix_operand(&ty) {
                    self.plain_propagations.insert(expr.span);
                    ty
                } else {
                let reported = self.diagnostics.len();
                let propagated = self.check_propagation(&ty, expr.span);
                self.explain_written_try(arena, source, reported, expr.span, *inner, &ty);
                if matches!(propagated, Type::Function(_))
                    && let Some(projection) = self
                        .projections
                        .get(&arena.arena.expr_span(*inner))
                        .cloned()
                    && let Some(export) = projection.callable.as_ref()
                    && matches!(
                        export,
                        crate::sema::types::ModuleExportType::GenericCallable { .. }
                    )
                    && self
                        .resolve_generic_module_callable_alias(
                            arena,
                            projection.receiver,
                            projection.field,
                            export,
                        )
                        .is_none()
                {
                    return self.reject_generic_callable_module_value(expr.span);
                }
                propagated
                }
            }
            ArenaExprKind::Convert { value, target } => {
                self.check_conversion_arena(arena, source, *value, *target, expr.span)
            }
            ArenaExprKind::CodecSchema { kind, format, input, schema } => {
                let actual = self.check_expr_arena(arena, source, *format, Some(&Type::Str));
                self.expect_type(&Type::Str, &actual, arena.arena.expr_span(*format));
                let input_type = crate::modules::signature::convert_type(&kind.input_type());
                let actual = self.check_expr_arena(arena, source, *input, Some(&input_type));
                self.expect_type(&input_type, &actual, arena.arena.expr_span(*input));
                let ty = self.type_from_arena(arena, *schema);
                let context = self.record_constructors.annotation_expectation(&arena.arena, *schema, self.current_namespace).unwrap_or_default();
                self.requirement_targets.insert(expr.span, super::expected::requirement_target(&arena.arena, ty.clone(), context));
                if self.reject_typed_callable_test(&ty, arena.arena.type_expr_span(*schema)) { return Type::Invalid; }
                let signature = &api_spec().module_overloads("codec", kind.name()).expect("codec schema registry entry")[0];
                if signature.binding != crate::modules::signature::ImplBinding::Schema(*kind) { return Type::Invalid; }
                for effect in signature.effects { self.require_effect(effect.clone(), expr.span, "typed codec input"); }
                if self.boundary.in_pure && !signature.pure { self.error(expr.span, "effectful codec input is not allowed in pure functions", DiagnosticCode::CheckPureEffect); }
                Type::Result(Box::new(ty), Box::new(Type::Error))
            }
            ArenaExprKind::JsonSchema(schema) => {
                let ty = self.type_from_arena(arena, *schema);
                if self.lookup(Name::intern("json")).is_some() {
                    self.error(expr.span, "`json` names a local binding here, so `json.schema` does not reach the standard module; rename the binding", DiagnosticCode::CheckRequireTarget);
                } else if !ty.contains_recovery()
                    && let Err(missing) = crate::sema::json_schema::json_schema(&ty, &self.wire_enums)
                {
                    self.error(arena.arena.type_expr_span(*schema), &missing.message(), DiagnosticCode::CheckJsonCompatible);
                }
                crate::sema::json_schema::document_type()
            }
            ArenaExprKind::Require { value, schema, .. } => {
                self.requirement_targets.remove(&expr.span);
                self.requirement_expected_targets.remove(&expr.span);
                let inferred = super::expected::infer_requirement_target(
                    &arena.arena,
                    expected,
                    self.boundary.expected_schema.as_ref(),
                    &self.type_constraints,
                );
                if let Some(inferred) = &inferred {
                    self.requirement_expected_targets
                        .insert(expr.span, inferred.clone());
                }
                let receiver = self.check_expr_arena(arena, source, *value, None);
                let target = if let Some(schema) = schema {
                    let ty = self.type_from_arena(arena, *schema);
                    let ty = if self
                        .reject_typed_callable_test(&ty, arena.arena.type_expr_span(*schema))
                    {
                        Type::Invalid
                    } else {
                        ty
                    };
                    let context = self
                        .record_constructors
                        .annotation_expectation(&arena.arena, *schema, self.current_namespace)
                        .unwrap_or_default();
                    Some(super::expected::requirement_target(
                        &arena.arena,
                        ty,
                        context,
                    ))
                } else {
                    inferred
                };
                if let Some(target) = target {
                    let ty = target.ty.clone();
                    if schema.is_some()
                        && matches!(receiver, Type::Result(..))
                        && matches!(&ty, Type::Map(..))
                    {
                        self.diagnostics.push(
                            Diagnostic::error("cannot validate a Result directly as a Map")
                                .with_code(DiagnosticCode::CheckTypeMismatch)
                                .with_label(Label::primary(
                                    arena.arena.expr_span(*value),
                                    "this receiver is a Result, not its successful value",
                                ))
                                .with_note("use `?` to propagate the error, or `?? fallback` to supply a value before validation"),
                        );
                    }
                    self.requirement_targets.insert(expr.span, target);
                    Type::Result(Box::new(ty), Box::new(Type::Error))
                } else {
                    self.error(expr.span, "cannot infer require target; supply a schema or an independently typed boundary", DiagnosticCode::CheckRequireTarget);
                    Type::Invalid
                }
            }
            ArenaExprKind::Call { callee, args } => {
                let may_mutate = matches!(
                    arena.arena.expr_kind(*callee),
                    ArenaExprKind::Ident(_)
                ) && matches!(
                    self.lookup_value_binding_for_expr(arena, *callee),
                    super::ValueBindingLookup::Found(binding) if binding.ty == Type::Function(crate::sema::types::CallableKind::Proc)
                );
                let diagnostics_before = self.diagnostics.len();
                let result =
                    self.check_call_arena(arena, source, id, *callee, *args, expr.span, expected);
                if self.diagnostics.len() == diagnostics_before
                    && self.stage_callable_is_static(arena, *callee)
                {
                    self.statically_resolved_call_spans.insert(expr.span);
                }
                let erased_proc_call = matches!(arena.arena.expr_kind(*callee), ArenaExprKind::Field { base, name } if name == "call"
                    && self.expr_types.get_expr(arena, base) == Some(&Type::Function(crate::sema::types::CallableKind::Proc)));
                if may_mutate || erased_proc_call {
                    self.invalidate_mutable_narrowings();
                }
                result
            }
            ArenaExprKind::PatternCondition { value, arms } => {
                let value_ty = self.check_expr_arena(arena, source, *value, None);
                let pattern = arena.arena.match_expr_arms(*arms)[0].pattern;
                let coverage_ty = match value_ty.unvalidated() {
                    Type::ErrorFamily(_) | Type::Tag(_) => &Type::Error,
                    _ => &value_ty,
                };
                let cannot_fail = super::stmt::patterns_are_exhaustive_arena(
                    arena,
                    coverage_ty,
                    std::iter::once(pattern),
                    &self.exhaustiveness_facts(),
                );
                self.optional_binding_spans.remove(&expr.span);
                let value_ty = if cannot_fail && matches!(value_ty.unvalidated(), Type::Inference(_)) {
                    self.type_constraints.resolve(&value_ty).unwrap_or(value_ty)
                } else { value_ty };
                let value_ty = if cannot_fail && matches!(value_ty.unvalidated(), Type::Inference(_)) {
                    self.optional_binding_spans.insert(expr.span);
                    value_ty
                } else { value_ty };
                let subject_ty = match value_ty {
                    Type::Optional(present) if cannot_fail => {
                        self.optional_binding_spans.insert(expr.span);
                        *present
                    }
                    value_ty => {
                        if cannot_fail && !self.optional_binding_spans.contains(&expr.span) {
                            let message = if self.is_narrowed_from_optional(arena, *value) {
                                let value_text = &source[arena.arena.expr_span(*value).range()];
                                let pattern_text = &source[arena.arena.span(arena.arena.pattern(pattern).span).range()];
                                format!(
                                    "pattern condition cannot fail: `{value_text}` is already known to be non-null here (an earlier null test narrowed it); bind it with `let {pattern_text} = {value_text}`"
                                )
                            } else {
                                "pattern condition cannot fail; bind the subject with `let` instead".to_string()
                            };
                            self.error(
                                expr.span,
                                &message,
                                DiagnosticCode::CheckIrrefutablePatternCondition,
                            );
                        }
                        value_ty
                    }
                };
                let subject_ty = self.constrain_error_test_subject(arena, &subject_ty, pattern, arena.arena.expr_span(*value));
                self.push_scope();
                self.check_pattern_arena(arena, source, pattern, &subject_ty, &self.stream_expr_origin(arena, *value));
                self.pop_scope();
                Type::Bool
            }
            ArenaExprKind::PatternTest { value, arms } => {
                let value_ty = self.check_expr_arena(arena, source, *value, None);
                let pattern = arena.arena.match_expr_arms(*arms)[0].pattern;
                let value_ty = self.constrain_error_test_subject(arena, &value_ty, pattern, arena.arena.expr_span(*value));
                self.check_nonbinding_pattern_arena(arena, source, pattern, &value_ty);
                Type::Bool
            }
            ArenaExprKind::Match { value, arms } => {
                self.check_match_expr_arena(arena, source, *value, *arms, expectation, expr.span, super::stmt::TailCheckingPurpose::Value)
            }
            ArenaExprKind::ListComp {
                expr: body,
                qualifiers,
            } => self.check_list_comp_arena(arena, source, *body, *qualifiers, expected, expr.span),
            ArenaExprKind::MapComp {
                key,
                value,
                qualifiers,
            } => self.check_map_comp_arena(
                arena,
                source,
                *key,
                *value,
                *qualifiers,
                expected,
                expr.span,
            ),
            ArenaExprKind::Loop { block } => {
                self.check_loop_arena(arena, source, *block, expected, expr.span)
            }
            ArenaExprKind::Collect { block } => {
                self.check_collect_arena(arena, source, *block, expected, expr.span)
            }
            ArenaExprKind::Capture(block) => {
                self.check_capture_arena(arena, source, *block, expected, expr.span)
            }
            // A backoff's three durations are checked as written delays are:
            // each is a `Duration`, and the form needs the `time` effect.
            ArenaExprKind::Retry {
                schedule,
                delays,
                pattern,
                block,
            } => self.check_retry_arena(
                arena, source, *schedule, *delays, *pattern, *block, expected, expr.span,
            ),
            ArenaExprKind::Run(run_id) => self.check_run_expr_arena(arena, source, *run_id),
            ArenaExprKind::Spawn(form) => self.check_spawn_form_arena(arena, source, form),
            ArenaExprKind::Wait(form) => self.check_wait_form_arena(arena, source, form),
        };
        self.expr_types.insert_expr(arena, id, ty.clone());
        if ty == Type::Bool {
            let proof = self.infer_condition_proof_arena(arena, id);
            self.condition_proofs.insert(id, std::sync::Arc::new(proof));
        }
        ty
    }

    fn check_fmt_string_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        range: ArenaRange,
        span: Span,
    ) -> Type {
        self.check_fmt_dollar_names(source, span);
        for part in arena.arena.fmt_parts(range) {
            if let ArenaFmtPart::Expr(expr_id, _) = part {
                let ty = self.check_expr_arena(arena, source, expr_id, None);
                if ty == Type::Any {
                    self.reject_dynamic_use(
                        "an interpolation",
                        None,
                        arena.arena.expr_span(expr_id),
                    );
                } else if !self.require_value_conversion(&ty, crate::sema::schemes::ValueConversion::Display, arena.arena.expr_span(expr_id)) {
                    let span = arena.arena.expr_span(expr_id);
                    self.report_conversion(
                        span,
                        &ty,
                        "cannot be displayed in fmt string",
                        DiagnosticCode::CheckDisplayConversion,
                    );
                }
            }
        }
        Type::Str
    }

    /// A value stage lowers only as a call (`ArenaProgramBuilder::build_value_pipeline_stage`).
    /// The parser builds a `Pipeline` node only when it cannot, and that node's
    /// first stage is the offending one. An operator expression whose leftmost
    /// operand is a call or a name, such as `xs |> len() == 1`, means the
    /// operator for the whole pipeline, which needs grouping like any pipeline
    /// an operator applies to; any other stage lacks its call.
    fn report_value_stage_not_call(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        pipeline: Span,
        stages: ArenaRange,
    ) {
        use crate::syntax::arena::ArenaPipeStageKind;
        let ast = &arena.arena;
        let Some(&ArenaPipeStageKind::Expr(stage)) =
            ast.pipe_stages(stages).first().map(|stage| &stage.kind)
        else {
            self.error(
                pipeline,
                "a pipeline without a leading value stage reached the checker",
                DiagnosticCode::CheckDesugar,
            );
            return;
        };
        let is_call = |expr: ExprId| {
            let call = match ast.expr_kind(expr) {
                ArenaExprKind::Try(inner) => inner,
                _ => expr,
            };
            matches!(ast.expr_kind(call), ArenaExprKind::Call { .. })
        };
        let names_callee = |expr: ExprId| {
            matches!(
                ast.expr_kind(expr),
                ArenaExprKind::Ident(_) | ArenaExprKind::Field { .. }
            )
        };
        let mut operand = stage;
        loop {
            operand = match ast.expr_kind(operand) {
                ArenaExprKind::Binary { left, .. } => left,
                ArenaExprKind::PatternTest { value, .. } => value,
                _ => break,
            };
        }
        let diagnostic = if operand != stage && (is_call(operand) || names_callee(operand)) {
            let span = Span::new(
                pipeline.source_id,
                pipeline.start(),
                ast.expr_span(operand).end(),
            );
            let diagnostic = Diagnostic::error("group a pipeline that an operator applies to")
                .with_code(DiagnosticCode::CheckAmbiguousGrouping)
                .with_label(Label::primary(span, "add parentheses around this operand"));
            match source.get(span.range()) {
                Some(text) => diagnostic.with_fix_hint(FixHint::replacement(
                    span,
                    "add parentheses",
                    format!("({text})"),
                ).exact()),
                None => diagnostic,
            }
        } else {
            let span = ast.expr_span(stage);
            let diagnostic = Diagnostic::error("a value pipeline stage must be a call")
                .with_code(DiagnosticCode::CheckPipelineStage)
                .with_label(Label::primary(
                    span,
                    "call a method or function here, or name a stream stage",
                ));
            match source.get(span.range()).filter(|_| names_callee(stage)) {
                Some(text) => diagnostic.with_fix_hint(FixHint::replacement(
                    span,
                    "call it",
                    format!("{text}()"),
                )),
                None => diagnostic,
            }
        };
        self.diagnostics.push(diagnostic);
    }

    /// `$` is plain text in an f-string, so a shell habit such as
    /// `f"$name"` would print `$` before the value's name instead of the
    /// value. When the name is a binding in scope, that is an error.
    fn check_fmt_dollar_names(&mut self, source: &str, span: Span) {
        let Some(literal::QuotedScan::Terminated(quoted)) = source
            .get(span.range())
            .and_then(|_| literal::scan_quoted_literal(source, span.start(), true))
        else {
            return;
        };
        if quoted.raw || quoted.end != span.end() {
            return;
        }
        for range in literal::fmt_text_dollar_names(source, quoted) {
            let name = &source[range.start + 1..range.end];
            if self.lookup(Name::intern(name)).is_none() {
                continue;
            }
            let dollar = Span::new(span.source_id, range.start, range.end);
            self.diagnostics.push(
                Diagnostic::error(format!(
                    "f-strings interpolate with `{{{name}}}`; `${name}` is literal text"
                ))
                .with_code(DiagnosticCode::CheckFmtDollarName)
                .with_label(Label::primary(
                    dollar,
                    format!("`{name}` is a binding in scope"),
                ))
                .with_fix_hint(FixHint::replacement(
                    dollar,
                    format!("interpolate with `{{{name}}}`"),
                    format!("{{{name}}}"),
                ))
                .with_note("write `\\$` for a literal dollar sign"),
            );
        }
    }

    fn check_list_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        expression: ExprId,
        range: crate::syntax::arena::ArenaListElementRange,
        expected: Option<&Type>,
        literal_span: Span,
    ) -> Type {
        self.record_local_aggregate_list(literal_span, range);
        let item_contexts = self
            .call_splice_item_contexts
            .as_ref()
            .filter(|context| context.expression == expression)
            .map(|context| context.items.clone());
        let defer_nullable_arguments = self.call_splice_item_contexts.as_ref()
            .is_some_and(|context| context.expression == expression && matches!(context.authority, super::args::CallSpliceAuthority::KnownCallable));
        if range.is_empty() && matches!(expected, Some(Type::Any)) {
            return Type::List(Box::new(Type::Any));
        }
        if range.is_empty() && let Some(context @ Type::Inference(variable)) = expected {
            let level = match self.type_constraints.type_level(*variable) {
                Ok(level) => level,
                Err(error) => {
                    self.error(literal_span, &format!("empty list context cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference);
                    return Type::Invalid;
                }
            };
            let item = self.type_constraints.fresh_at_level(literal_span, level);
            let list = Type::List(Box::new(item));
            self.expect_type(context, &list, literal_span);
            return list;
        }
        let validated = expected
            .map(|ty| ty.optional_inner().unwrap_or(ty))
            .and_then(Type::validated);
        let expected = match validated {
            Some(validated) => Some(validated.base()),
            None => expected,
        };
        let expected_item = match expected {
            Some(Type::List(item)) => Some(item.as_ref()),
            _ => None,
        };
        let mut inferred = expected_item.cloned().unwrap_or(Type::Unknown);
        for (index, item) in arena.arena.list_elements(range).enumerate() {
            if index != 0 && index & 255 == 0 {
                crate::runtime::process::preparation_checkpoint();
            }
            let context = item_contexts
                .as_ref()
                .and_then(|contexts| contexts.get(index));
            let item_expected = context
                .map(|(expected, _)| expected)
                .or(expected_item);
            let span = item
                .splice_span
                .map(|span| arena.arena.span(span))
                .unwrap_or(arena.arena.expr_span(item.value));
            let actual = if item.splice_span.is_some() {
                let list_expected = item_expected.cloned().map(|ty| Type::List(Box::new(ty)));
                let actual =
                    self.check_expr_arena(arena, source, item.value, list_expected.as_ref());
                let actual = if actual.contains_inference() {
                    match self.type_constraints.resolve(&actual) {
                        Ok(actual) => actual,
                        Err(error) => {
                            self.error(
                                span,
                                &format!("list splice source type could not be resolved: {error:?}"),
                                DiagnosticCode::CheckLocalInference,
                            );
                            Type::Unknown
                        }
                    }
                } else {
                    actual
                };
                match actual.into_unvalidated() {
                    Type::List(ty) => *ty,
                    Type::Unknown => Type::Unknown,
                    Type::Inference(variable) => {
                        let level = self.type_constraints.type_level(variable).expect("a spliced value belongs to its inference problem");
                        let item = self.type_constraints.fresh_at_level(span, level);
                        self.expect_type(&Type::List(Box::new(item.clone())), &Type::Inference(variable), span);
                        item
                    }
                    _ => {
                        self.error(span, "list literal splice requires List; handle Results explicitly and collect Streams explicitly", DiagnosticCode::CheckListSpliceType);
                        Type::Unknown
                    }
                }
            } else {
                let schema = context.map(|(_, schema)| schema.clone()).unwrap_or_else(|| {
                    self.boundary
                        .expected_schema
                        .as_ref()
                        .and_then(|schema| {
                            schema
                                .value_context()
                                .children
                                .get(&crate::sema::constants::SchemaComponent::Item)
                        })
                        .cloned()
                });
                self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(item.value),
                    item_expected,
                    schema,
                )
            };
            if let Some((context_expected, _)) = context
                && expected_item.is_some_and(|expected| expected != context_expected)
                && !(defer_nullable_arguments && matches!(self.type_constraints.resolve(context_expected), Ok(Type::Optional(_))) && matches!(self.type_constraints.resolve(&actual), Ok(Type::Inference(_))))
            {
                self.expect_type(context_expected, &actual, span);
            }
            if inferred == Type::Unknown {
                inferred = actual;
            } else if let Some(expected_item) = expected_item {
                if !(defer_nullable_arguments && matches!(self.type_constraints.resolve(expected_item), Ok(Type::Optional(_))) && matches!(self.type_constraints.resolve(&actual), Ok(Type::Inference(_)))) {
                    self.expect_type(expected_item, &actual, span);
                }
            } else if let Some(merged) = self.merge_scheme_callable_values(&inferred, &actual) {
                inferred = merged;
            } else if let Some(merged) = self.merge_list_item(&inferred, &actual, span) {
                inferred = merged;
            } else {
                self.expect_type(&inferred, &actual, span);
            }
        }
        let list = Type::List(Box::new(inferred));
        match validated {
            Some(validated) => {
                self.validated_list_literal(arena, validated, range, list, literal_span)
            }
            None => list,
        }
    }

    fn check_schema_child_expr_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        expression: ExprId,
        expected: Option<&Type>,
        component: crate::sema::constants::SchemaComponent,
    ) -> Type {
        let schema = self
            .boundary.expected_schema
            .as_ref()
            .and_then(|schema| schema.value_context().children.get(&component))
            .cloned();
        self.check_expr_with_schema_arena(
            arena,
            source,
            ArenaExprOrRun::Expr(expression),
            expected,
            schema,
        )
    }

    fn check_map_literal_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        range: ArenaRange,
        expected: Option<&Type>,
    ) -> Type {
        let (expected_key, expected_item) = match expected {
            Some(Type::Map(key, item)) => (Some(key.as_ref()), Some(item.as_ref())),
            _ => (None, None),
        };
        let mut inferred_key = expected_key.cloned().unwrap_or(Type::Unknown);
        let mut inferred = expected_item.cloned().unwrap_or(Type::Unknown);
        for field in arena.arena.record_fields(range) {
            let (key_ty, actual, span) = match field.kind {
                ArenaRecordFieldKind::Computed { key, value, span } => {
                    self.record_uint_key_site(arena.arena.expr_span(key));
                    let key_ty = self.check_schema_child_expr_arena(
                        arena,
                        source,
                        key,
                        expected_key,
                        crate::sema::constants::SchemaComponent::Key,
                    );
                    if let Some(receiver) = expected { self.record_map_key_validation(receiver, &key_ty, arena.arena.expr_span(key)); }
                    if !key_ty.is_recovery()
                        && self.type_constraints.require_map_key(&key_ty, arena.arena.expr_span(key)).is_err()
                    {
                        self.error(
                            arena.arena.expr_span(key),
                            "Map keys require Str, Int, UInt, Bool, Bytes, Path, or Duration",
                            DiagnosticCode::CheckMapKeyType,
                        );
                    }
                    (
                        key_ty,
                        self.check_schema_child_expr_arena(
                            arena,
                            source,
                            value,
                            expected_item,
                            crate::sema::constants::SchemaComponent::Value,
                        ),
                        arena.arena.span(span),
                    )
                }
                ArenaRecordFieldKind::Path { value, span, .. } => {
                    self.check_schema_child_expr_arena(
                        arena,
                        source,
                        value,
                        expected_item,
                        crate::sema::constants::SchemaComponent::Value,
                    );
                    self.error(
                        arena.arena.span(span),
                        "map literals do not permit static record update paths",
                        DiagnosticCode::CheckMapUpdatePath,
                    );
                    continue;
                }
                ArenaRecordFieldKind::Named { name, value, span } => (
                    self.map_label_key_type(name, expected_key, arena.arena.span(span)),
                    self.check_schema_child_expr_arena(
                        arena,
                        source,
                        value,
                        expected_item,
                        crate::sema::constants::SchemaComponent::Value,
                    ),
                    arena.arena.span(span),
                ),
                ArenaRecordFieldKind::Shorthand { name, span } => (
                    Type::Str,
                    self.lookup_record_shorthand(name, arena.arena.span(span)),
                    arena.arena.span(span),
                ),
                ArenaRecordFieldKind::Spread { expr, span } => {
                    let ty = self.check_expr_arena(arena, source, expr, expected);
                    match ty {
                        Type::Map(key, item) => (*key, *item, arena.arena.span(span)),
                        Type::Any => {
                            self.reject_dynamic_use("a map spread", None, arena.arena.expr_span(expr));
                            (Type::Unknown, Type::Unknown, arena.arena.span(span))
                        }
                        Type::Unknown => (Type::Unknown, Type::Unknown, arena.arena.span(span)),
                        _ => {
                            self.error(
                                arena.arena.span(span),
                                "map literal spreads require Map",
                                DiagnosticCode::CheckMapSpreadType,
                            );
                            (Type::Unknown, Type::Unknown, arena.arena.span(span))
                        }
                    }
                }
            };
            if inferred_key == Type::Unknown {
                inferred_key = key_ty;
            } else {
                self.expect_type(&inferred_key, &key_ty, span);
            }
            if let Some(expected_item) = expected_item {
                self.expect_type(expected_item, &actual, span);
            } else if inferred == Type::Unknown {
                inferred = actual;
            } else if let Some(merged) = self.merge_list_item(&inferred, &actual, span) {
                inferred = merged;
            } else {
                self.expect_type(&inferred, &actual, span);
            }
        }
        if inferred_key == Type::Unknown {
            inferred_key = Type::Str;
        }
        Type::Map(Box::new(inferred_key), Box::new(inferred))
    }

    fn check_record_update_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        range: ArenaRange,
        span: Span,
    ) -> Type {
        fn requires_validation(actual: &Type, expected: &Type) -> bool {
            if actual.any_flows_to_concrete(expected) {
                return true;
            }
            match (actual, expected) {
                (Type::Record(actual), Type::Record(expected)) if !expected.is_empty() => {
                    actual.is_empty()
                        || expected.iter().any(|(name, expected)| {
                            actual
                                .get(name)
                                .is_some_and(|actual| requires_validation(actual, expected))
                        })
                }
                (Type::List(actual), Type::List(expected))
                | (Type::Optional(actual), Type::Optional(expected)) => {
                    requires_validation(actual, expected)
                }
                (Type::Map(actual_key, actual_value), Type::Map(expected_key, expected_value)) => {
                    requires_validation(actual_key, expected_key)
                        || requires_validation(actual_value, expected_value)
                }
                (Type::Result(actual, error), Type::Result(expected, expected_error)) => {
                    requires_validation(actual, expected)
                        || requires_validation(error, expected_error)
                }
                (Type::Validated(actual), Type::Validated(expected)) => {
                    requires_validation(actual.base(), expected.base())
                }
                _ => false,
            }
        }
        let fields = arena.arena.record_fields(range);
        let base_ty = match fields.first().map(|field| &field.kind) {
            Some(ArenaRecordFieldKind::Spread { expr, .. }) => {
                self.check_expr_arena(arena, source, *expr, None)
            }
            _ => {
                self.error(
                    span,
                    "nested record updates require one leading record spread",
                    DiagnosticCode::CheckRecordUpdateBase,
                );
                Type::Unknown
            }
        };
        if base_ty == Type::Any {
            self.reject_dynamic_use("a record update base", None, span);
        } else if !matches!(&base_ty, Type::Record(fields) if !fields.is_empty()) {
            self.error(
                span,
                "nested record updates require a statically known record shape",
                DiagnosticCode::CheckRecordUpdateShape,
            );
        }
        let mut targets: Vec<Vec<Name>> = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            let (path, value, field_span) = match &field.kind {
                ArenaRecordFieldKind::Spread { expr, span } => {
                    if index != 0 {
                        self.error(
                            arena.arena.span(*span),
                            "nested record updates permit only the leading spread",
                            DiagnosticCode::CheckRecordUpdateBase,
                        );
                        self.check_expr_arena(arena, source, *expr, None);
                    }
                    continue;
                }
                ArenaRecordFieldKind::Computed { key, value, span } => {
                    self.check_expr_arena(arena, source, *key, Some(&Type::Str));
                    self.check_expr_arena(arena, source, *value, None);
                    self.error(
                        arena.arena.span(*span),
                        "nested record updates do not permit computed map keys",
                        DiagnosticCode::CheckMapUpdatePath,
                    );
                    continue;
                }
                ArenaRecordFieldKind::Path { path, value, span } => (
                    arena.arena.names(*path).collect::<Vec<_>>(),
                    Some(*value),
                    arena.arena.span(*span),
                ),
                ArenaRecordFieldKind::Named { name, value, span } => {
                    (vec![*name], Some(*value), arena.arena.span(*span))
                }
                ArenaRecordFieldKind::Shorthand { name, span } => {
                    (vec![*name], None, arena.arena.span(*span))
                }
            };
            if targets
                .iter()
                .any(|prior| prior.starts_with(&path) || path.starts_with(prior))
            {
                self.error(
                    field_span,
                    "record update targets must be disjoint",
                    DiagnosticCode::CheckRecordUpdateOverlap,
                );
            }
            targets.push(path.clone());
            let mut selected = Some(&base_ty);
            for name in &path {
                selected = match selected {
                    Some(Type::Record(fields)) if !fields.is_empty() => fields.get(name),
                    _ => None,
                };
                if selected.is_none() {
                    break;
                }
            }
            if selected.is_none() {
                self.error(
                    field_span,
                    "every update target must select an existing field through known records",
                    DiagnosticCode::CheckRecordUpdateField,
                );
            }
            let actual = match value {
                Some(value) => self.check_expr_arena(arena, source, value, selected),
                None => self.lookup_record_shorthand(path[0], field_span),
            };
            if let Some(selected) = selected {
                if requires_validation(&actual, selected) {
                    self.error(
                        field_span,
                        "record update replacements require a checked field type",
                        DiagnosticCode::CheckRecordUpdateValue,
                    );
                } else {
                    self.expect_type(selected, &actual, field_span);
                }
            }
        }
        base_ty
    }

    fn check_record_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        range: ArenaRange,
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        let fields = arena.arena.record_fields(range);
        if fields
            .iter()
            .any(|field| matches!(field.kind, ArenaRecordFieldKind::Path { .. }))
        {
            return self.check_record_update_arena(arena, source, range, span);
        }
        if matches!(expected, Some(Type::Map(_, _)))
            || fields
                .iter()
                .any(|field| matches!(field.kind, ArenaRecordFieldKind::Computed { .. }))
        {
            return self.check_map_literal_arena(arena, source, range, expected);
        }
        if matches!(
            expected,
            Some(Type::Status | Type::ProcessHandle | Type::NetJob | Type::FsRoot | Type::FsFile | Type::SharedMap | Type::FsLock | Type::SshSession | Type::SqliteDb
                | Type::TcpListener | Type::TcpConnection | Type::UdpSocket | Type::HttpStream| Type::Http2Connection)
        ) {
            for field in fields {
                match &field.kind {
                    ArenaRecordFieldKind::Computed { .. } => {
                        unreachable!("computed fields select Map checking")
                    }
                    ArenaRecordFieldKind::Spread { expr, .. }
                    | ArenaRecordFieldKind::Named { value: expr, .. }
                    | ArenaRecordFieldKind::Path { value: expr, .. } => {
                        self.check_expr_arena(arena, source, *expr, None);
                    }
                    ArenaRecordFieldKind::Shorthand { name, span } => {
                        let field_span = arena.arena.span(*span);
                        self.lookup_record_shorthand(*name, field_span);
                    }
                }
            }
            if matches!(expected, Some(Type::ProcessHandle)) {
                self.error(
                    span,
                    "`ProcessHandle` is a runtime-only type and cannot be constructed with a record literal; obtain it from `spawn`",
                    DiagnosticCode::CheckTypeMismatch,
                );
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::FsLock)) {
                self.error(span, "`FsLock` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from `fs.lock`", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::SqliteDb)) {
                self.error(span, "`SqliteDb` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from `sqlite.open` or `sqlite.memory`", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::SshSession)) {
                self.error(span, "`SshSession` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from `ssh.connect`", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::FsRoot)) {
                self.error(span, "`FsRoot` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from a filesystem root factory", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::FsFile)) {
                self.error(span, "`FsFile` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from `fs.open_file`", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::SharedMap)) {
                self.error(span, "`SharedMap` is an opaque runtime capability and cannot be constructed with a record literal; obtain it from `fs.map_shared`", DiagnosticCode::CheckTypeMismatch);
                return Type::Unknown;
            }
            if matches!(expected, Some(Type::NetJob)) {
                self.error(
                    span,
                    "`NetJob` is a runtime-only type and cannot be constructed with a record literal; obtain it from `net.start`",
                    DiagnosticCode::CheckTypeMismatch,
                );
                return Type::Unknown;
            }
            self.error(
                span,
                "`Status` is a runtime-only type and cannot be constructed with a record literal; obtain it from `process.run`, `run.status`, or similar",
                DiagnosticCode::CheckTypeMismatch,
            );
            return Type::Unknown;
        }

        let mut record = BTreeMap::new();
        let mut origins = self.local_aggregate_record_fields(span);
        let expected_fields = match expected {
            Some(Type::Record(fields)) if !fields.is_empty() => Some(fields),
            _ => None,
        };
        let mut has_spread = false;
        let relational_spread = matches!(fields.first().map(|field| &field.kind), Some(ArenaRecordFieldKind::Spread { .. }))
            && fields.iter().skip(1).all(|field| matches!(field.kind, ArenaRecordFieldKind::Named { .. } | ArenaRecordFieldKind::Shorthand { .. }));
        let mut open_spread = None;
        let mut overrides = Vec::new();
        let mut last_span = span;
        let mut writer_spans: BTreeMap<Name, Span> = BTreeMap::new();
        let mut exposed: BTreeMap<Name, (Span, Span)> = BTreeMap::new();
        for field in fields {
            match &field.kind {
                ArenaRecordFieldKind::Computed { .. } => {
                    unreachable!("computed fields select Map checking")
                }
                ArenaRecordFieldKind::Spread { expr, span } => {
                    has_spread = true;
                    last_span = arena.arena.span(*span);
                    let ty = self
                        .check_expr_arena(arena, source, *expr, None)
                        .into_unvalidated();
                    match ty {
                        Type::Record(spread_fields) => {
                            let spread_origins = self.local_aggregate_spread_fields(arena.arena.expr_span(*expr));
                            for (written, writer) in &writer_spans {
                                if !spread_fields.contains_key(written) {
                                    exposed.entry(*written).or_insert((*writer, last_span));
                                }
                            }
                            for (k, v) in spread_fields.iter() {
                                exposed.remove(k);
                                writer_spans.insert(*k, last_span);
                                record.insert(*k, v.clone());
                                if let Some(origins) = &mut origins {
                                    origins.insert(*k, spread_origins.as_ref().and_then(|fields| fields.get(k)).copied().flatten());
                                }
                            }
                        }
                        ty @ Type::Inference(_) if relational_spread => { open_spread = Some(ty); }
                        Type::Any => self.reject_dynamic_use("a record spread", None, arena.arena.expr_span(*expr)),
                        Type::Unknown => {}
                        Type::Inference(_) => {
                            self.error(
                                last_span,
                                "a spread of a value whose record type is not known cannot follow named fields, because those fields could override fields the compiler cannot see; write the named fields after the spread, as in `{...value, field: 1}`, or annotate the value's record type",
                                DiagnosticCode::CheckSpreadNotRecord,
                            );
                        }
                        _ => {
                            self.error(
                                last_span,
                                "spread must be a record",
                                DiagnosticCode::CheckSpreadNotRecord,
                            );
                        }
                    }
                }
                ArenaRecordFieldKind::Path { .. } => {
                    unreachable!("record updates use their own checker")
                }
                ArenaRecordFieldKind::Named { name, value, span } => {
                    let field_span = arena.arena.span(*span);
                    last_span = field_span;
                    if record.contains_key(name) && !has_spread {
                        self.error(
                            field_span,
                            "duplicate record field",
                            DiagnosticCode::CheckDuplicateRecordField,
                        );
                    }
                    if let Some(expected_fields) = expected_fields
                        && !expected_fields.contains_key(name)
                    {
                        self.error(
                            field_span,
                            "unknown schema field",
                            DiagnosticCode::CheckSchemaField,
                        );
                    }
                    let field_expected = expected_fields.and_then(|fields| fields.get(name));
                    let schema = self
                        .boundary.expected_schema
                        .as_ref()
                        .and_then(|schema| {
                            schema
                                .value_context()
                                .children
                                .get(&crate::sema::constants::SchemaComponent::Field(*name))
                        })
                        .cloned();
                    let ty = self.check_expr_with_schema_arena(
                        arena,
                        source,
                        ArenaExprOrRun::Expr(*value),
                        field_expected,
                        schema,
                    );
                    if let Some(field_expected) = field_expected {
                        let value_span = arena.arena.expr_span(*value);
                        self.expect_type(field_expected, &ty, value_span);
                    }
                    if open_spread.is_some() {
                        let override_ty = self.materialize_open_override(arena, *value, &ty);
                        overrides.push(crate::sema::sealed_operation::RecordOverrideField { name: *name, ty: override_ty });
                    }
                    exposed.remove(name);
                    writer_spans.insert(*name, field_span);
                    record.insert(*name, ty);
                    if let Some(origins) = &mut origins { origins.insert(*name, Some(*value)); }
                }
                ArenaRecordFieldKind::Shorthand { name, span } => {
                    let field_span = arena.arena.span(*span);
                    last_span = field_span;
                    if record.contains_key(name) && !has_spread {
                        self.error(
                            field_span,
                            "duplicate record field",
                            DiagnosticCode::CheckDuplicateRecordField,
                        );
                    }
                    if let Some(expected_fields) = expected_fields
                        && !expected_fields.contains_key(name)
                    {
                        self.error(
                            field_span,
                            "unknown schema field",
                            DiagnosticCode::CheckSchemaField,
                        );
                    }
                    let ty = self.lookup_record_shorthand(*name, field_span);
                    if let Some(field_expected) =
                        expected_fields.and_then(|fields| fields.get(name))
                    {
                        self.expect_type(field_expected, &ty, field_span);
                    }
                    if open_spread.is_some() { overrides.push(crate::sema::sealed_operation::RecordOverrideField { name: *name, ty: ty.clone() }); }
                    exposed.remove(name);
                    writer_spans.insert(*name, field_span);
                    record.insert(*name, ty);
                    if let Some(origins) = &mut origins { origins.insert(*name, None); }
                }
            }
        }
        if let Some(expected_fields) = expected_fields
            && !has_spread
        {
            for name in expected_fields.keys() {
                if !record.contains_key(name) {
                    self.error(
                        last_span,
                        "missing schema field",
                        DiagnosticCode::CheckSchemaField,
                    );
                }
            }
        }
        for (name, (writer, spread)) in exposed {
            let message = format!("field `{name}` is written before a spread whose type does not name it, so the spread may replace it with a field of another type");
            self.diagnostics.push(
                Diagnostic::error(message.clone())
                    .with_code(DiagnosticCode::CheckSpreadHidesField)
                    .with_label(Label::primary(writer, message))
                    .with_label(Label::secondary(spread, "this spread's type does not name the field"))
                    .with_note(format!("write `{name}` after the spread, or name `{name}` in the type of the spread's operand")),
            );
        }
        if let Some(origins) = origins { self.record_local_aggregate_fields(span, origins); }
        let ty = Type::Record(record.into());
        if ty.exceeds_type_size_limit() {
            self.error(span, "type exceeds the supported size", DiagnosticCode::CheckTypeSize);
            return Type::Invalid;
        }
        if let Some(receiver) = open_spread {
            return self.check_sealed_postfix_operation(span, DiagnosticCode::CheckSpreadNotRecord, |result| crate::sema::sealed_operation::SealedOperation::RecordOverride { receiver, overrides: overrides.into(), result, span });
        }
        ty
    }

    fn closed_type_shared_by(&self, present: &Type, absent: &Type) -> Option<Type> {
        match (self.type_constraints.resolve(present), self.type_constraints.resolve(absent)) {
            (Ok(present), Ok(absent)) if !present.contains_inference() && !absent.contains_inference() && present == absent => Some(present),
            _ => None,
        }
    }

    pub(super) fn check_if_expr_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        expression: ExprId,
        branches: ArenaRange,
        else_value: ExprId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: super::stmt::TailCheckingPurpose,
    ) -> Type {
        let expectation = expectation.filter(|expectation| expectation.context() != &Type::Unknown);
        let output_parent = self.constraint_scope();
        let output_condition = (purpose == super::stmt::TailCheckingPurpose::Value && arena.arena.if_expr_branches(branches).len() == 1).then(|| arena.arena.if_expr_branches(branches)[0].condition)
            .and_then(|condition| self.guard_output_condition_arena(arena, condition).map(|polarity| (condition, polarity)));
        let mut output_branch = None;
        let mut inferred = None;
        let mut inferred_from_empty_list = true;
        let initial_stream_state = self.stream_mutable_state();
        let mut stream_failure = initial_stream_state.clone();
        let mut stream_reaching = Vec::new();
        let mut previous_failure = Vec::new();
        for branch in arena.arena.if_expr_branches(branches) {
            self.restore_stream_mutable_state(&stream_failure);
            self.push_scope();
            self.apply_narrowings(&previous_failure);
            let narrowings = self.check_condition_arena(
                arena,
                source,
                branch.condition,
                DiagnosticCode::CheckIfCondition,
            );
            stream_failure = self.stream_mutable_state();
            self.push_scope();
            self.apply_narrowings(&narrowings.when_true);
            self.bind_pattern_condition_arena(arena, source, branch.condition);
            let infer_branches = self.inferred_returns.is_some() && expectation.is_none();
            let branch_expectation = if infer_branches {
                None
            } else {
                super::types::next_branch_expectation(expectation, inferred.as_ref())
            };
            let diagnostics_before = self.diagnostics.len();
            let actual = if purpose == super::stmt::TailCheckingPurpose::ProcCompletion {
                self.check_proc_completion_expression_arena(arena, source, branch.value, branch_expectation)
            } else { self.check_expr_with_expectation_arena(arena, source, branch.value, branch_expectation) };
            if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(branch.value) {
                self.note_misplaced_head_stage_block(arena, source, branch.condition, block);
            }
            if output_condition.is_some() { output_branch = Some((self.constraint_scope(), actual.clone())); }
            let contextual_error = self.diagnostics.len() != diagnostics_before;
            let value_span = arena.arena.expr_span(branch.value);
            let empty_list = list_literal_is_empty(arena, branch.value) == Some(true)
                && actual == Type::List(Box::new(Type::Unknown))
                && !contextual_error;
            let merged = if actual != Type::Unknown && !contextual_error && !infer_branches {
                inferred.as_ref().and_then(|previous| {
                    if inferred_from_empty_list
                        && list_literal_is_empty(arena, branch.value).is_some()
                        && matches!(actual, Type::List(_))
                    {
                        self.merge_list_item(previous, &actual, value_span)
                    } else {
                        self.merge_checked_branches(branch_expectation, previous, &actual, value_span)
                    }
                })
            } else {
                None
            };
            let candidate_seed = inferred.is_none()
                && !contextual_error
                && branch_expectation
                    .is_some_and(|expectation| expectation.accepts_optional_branch(&actual));
            if actual != Type::Unknown {
                inferred = Some(if infer_branches {
                    inferred.map_or(actual.clone(), |previous| {
                        self.unify_inferred_returns(
                            previous,
                            actual,
                            arena.arena.expr_span(branch.value),
                            purpose == super::stmt::TailCheckingPurpose::ProcCompletion,
                        )
                    })
                } else if let Some(merged) = merged {
                    merged
                } else if candidate_seed {
                    actual
                } else {
                    if let Some(branch_expectation) = branch_expectation {
                        self.expect_type(branch_expectation.context(), &actual, value_span);
                    }
                    inferred.unwrap_or(actual)
                });
            } else if let Some(branch_expectation) = branch_expectation {
                self.expect_type(branch_expectation.context(), &actual, value_span);
            }
            inferred_from_empty_list &= empty_list;
            self.pop_scope();
            if self.stream_expr_may_complete(arena, branch.value) { stream_reaching.push(self.stream_mutable_state()); }
            previous_failure.extend(narrowings.when_false);
            self.pop_scope();
        }
        self.restore_stream_mutable_state(&stream_failure);
        self.push_scope();
        self.apply_narrowings(&previous_failure);
        let infer_branches = self.inferred_returns.is_some() && expectation.is_none();
        let else_expectation = if infer_branches {
            None
        } else {
            super::types::next_branch_expectation(expectation, inferred.as_ref())
        };
        let diagnostics_before = self.diagnostics.len();
        let else_ty = if purpose == super::stmt::TailCheckingPurpose::ProcCompletion {
            self.check_proc_completion_expression_arena(arena, source, else_value, else_expectation)
        } else { self.check_expr_with_expectation_arena(arena, source, else_value, else_expectation) };
        let contextual_error = self.diagnostics.len() != diagnostics_before;
        let else_span = arena.arena.expr_span(else_value);
        if self.stream_expr_may_complete(arena, else_value) { stream_reaching.push(self.stream_mutable_state()); }
        let output_else = self.constraint_scope();
        self.pop_scope();
        self.restore_stream_mutable_state(&initial_stream_state);
        self.join_stream_mutable_states(&stream_reaching);
        if let (Some((condition, nonnull_when)), Some((branch_scope, branch_type))) = (output_condition, output_branch) {
            let (live_scope, present, absent) = if nonnull_when { (branch_scope, branch_type, else_ty.clone()) } else { (output_else, else_ty.clone(), branch_type) };
            if let crate::sema::constraints::CallableApplicationScope::Guard(guard) = live_scope
                && present != Type::Unknown && absent != Type::Unknown
                && (expectation.is_none() || self.type_constraints.resolve(&present).is_ok_and(|present| present.contains_inference()))
            {
                let shared_closed_type = self.closed_type_shared_by(&present, &absent);
                match self.type_constraints.register_guard_output(guard, output_parent, arena.arena.expr_span(condition), crate::sema::guarded_requirements::GuardOutputSite::Expression(arena.arena.expr_span(expression)), present, absent, nonnull_when, self.callable_solver_level()) {
                    Ok(Some(outward)) => {
                        if let Some(shared) = shared_closed_type { self.expect_type(&shared, &outward, arena.arena.expr_span(expression)); }
                        if let Some(expectation) = expectation { self.expect_type(expectation.context(), &outward, arena.arena.expr_span(expression)); }
                        return outward;
                    }
                    Ok(None) => {},
                    Err(error) => {
                        self.error(arena.arena.expr_span(expression), &format!("guarded output relationship is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return Type::Invalid;
                    }
                }
            }
        }
        let merged = if else_ty != Type::Unknown && !contextual_error && !infer_branches {
            inferred.as_ref().and_then(|previous| {
                if inferred_from_empty_list
                    && list_literal_is_empty(arena, else_value).is_some()
                    && matches!(else_ty, Type::List(_))
                {
                    self.merge_list_item(previous, &else_ty, arena.arena.expr_span(else_value))
                } else {
                    self.merge_checked_branches(else_expectation, previous, &else_ty, arena.arena.expr_span(else_value))
                }
            })
        } else {
            None
        };
        let candidate_seed = inferred.is_none()
            && !contextual_error
            && else_expectation
                .is_some_and(|expectation| expectation.accepts_optional_branch(&else_ty));
        if infer_branches {
            inferred.map_or(else_ty.clone(), |previous| {
                self.unify_inferred_returns(previous, else_ty, arena.arena.expr_span(else_value), purpose == super::stmt::TailCheckingPurpose::ProcCompletion)
            })
        } else if let Some(merged) = merged {
            merged
        } else if candidate_seed {
            else_ty
        } else {
            if let Some(else_expectation) = else_expectation {
                self.expect_type(else_expectation.context(), &else_ty, else_span);
            }
            match expectation {
                Some(super::types::TypeExpectation::Required(expected)) => expected.clone(),
                Some(super::types::TypeExpectation::BranchCandidate(_)) | None => {
                    inferred.unwrap_or(else_ty)
                }
            }
        }
    }

    pub(super) fn check_comp_qualifiers_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        qualifiers: ArenaRange,
        results: &[ExprId],
        map: bool,
    ) -> usize {
        let mut scopes = 0;
        let qualifiers = arena.arena.comp_qualifiers(qualifiers);
        for (position, qualifier) in qualifiers.iter().enumerate() {
            match *qualifier {
                ArenaCompQualifier::For { target, iter, span } => {
                    let iter_ty = self.check_expr_arena(arena, source, iter, None);
                    let iter_ty = self.resolve_iteration_source_type(iter_ty, arena.arena.expr_span(iter)).unwrap_or(Type::Unknown);
                    self.check_iteration_propagation_arena(arena, iter, &iter_ty);
                    let item_ty = self.checked_iteration_item(&iter_ty, arena.arena.expr_span(iter)).unwrap_or_else(|| {
                        if iter_ty == Type::Any {
                            self.reject_dynamic_use("a comprehension source", None, arena.arena.expr_span(iter));
                            Type::Unknown
                        } else if iter_ty == Type::Unknown
                            || self.reject_unnarrowed_union(
                                &iter_ty,
                                "iteration",
                                arena.arena.expr_span(iter),
                            )
                        {
                            Type::Unknown
                        } else {
                            self.error(arena.arena.expr_span(iter), "comprehension iterates over List, Stream, Set, Map, Str, or Bytes values", if map { DiagnosticCode::CheckMapcompIterator } else { DiagnosticCode::CheckListcompIterator });
                            Type::Unknown
                        }
                    });
                    if scopes == 0 {
                        let repeated = qualifiers[position + 1..].iter().map(|qualifier| match *qualifier {
                            ArenaCompQualifier::For { iter, .. } => iter,
                            ArenaCompQualifier::If { condition, .. } => condition,
                        }).chain(results.iter().copied()).map(crate::syntax::arena::ArenaChild::Expr).collect::<Vec<_>>();
                        self.end_narrowings_the_loop_can_overwrite(arena, &repeated);
                    }
                    self.push_scope();
                    scopes += 1;
                    self.enter_untyped_items(arena, iter, &iter_ty);
                    let origin = self.stream_iteration_origin(arena, iter, &iter_ty);
                    self.define_binding_target_arena(arena, target, &item_ty, false, span, &origin);
                }
                ArenaCompQualifier::If { condition, .. } => {
                    let ty = self.check_expr_arena(arena, source, condition, None);
                    let ty = self.resolve_local_tail_type(ty, Some(&Type::Bool), arena.arena.expr_span(condition));
                    if ty == Type::Any {
                        self.expect_type(&Type::Bool, &ty, arena.arena.expr_span(condition));
                    } else if !(crate::sema::types::ConditionRole::Control.accepts(&ty) || ty == Type::Unknown) {
                        self.error(
                            arena.arena.expr_span(condition),
                            "comprehension condition must be Bool or Status",
                            if map {
                                DiagnosticCode::CheckMapcompCondition
                            } else {
                                DiagnosticCode::CheckListcompCondition
                            },
                        );
                    }
                }
            }
        }
        scopes
    }

    fn check_list_comp_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        body: ExprId,
        qualifiers: ArenaRange,
        expected: Option<&Type>,
        _span: Span,
    ) -> Type {
        let enclosing_items = self.untyped_items;
        let scopes = self.check_comp_qualifiers_arena(arena, source, qualifiers, &[body], false);
        let expected_item = match expected.map(Type::unvalidated) {
            Some(Type::List(item)) => Some(item.as_ref()),
            _ => None,
        };
        if matches!(arena.arena.expr_kind(body), ArenaExprKind::Ident(_)) { self.untyped_items = enclosing_items; }
        let elem_ty = self.check_expr_arena(arena, source, body, expected_item);
        if let Some(expected_item) = expected_item {
            self.expect_type(expected_item, &elem_ty, arena.arena.expr_span(body));
        }
        for _ in 0..scopes {
            self.pop_scope();
        }
        self.untyped_items = enclosing_items;
        let list = Type::List(Box::new(expected_item.cloned().unwrap_or(elem_ty)));
        // One `for` clause and no filter yields one element per source
        // element, so the result is as non-empty as the source.
        let mapped = match arena.arena.comp_qualifiers(qualifiers) {
            [ArenaCompQualifier::For { iter, .. }] => self
                .expr_types
                .get(&arena.arena.expr_span(*iter))
                .and_then(Type::validated)
                .map(|source| source.validation())
                .filter(|validation| validation.survives_mapping()),
            _ => None,
        };
        match mapped
            .map(|validation| crate::sema::validated::ValidatedType::new(validation, list.clone()))
        {
            Some(Ok(validated)) => Type::Validated(Box::new(validated)),
            _ => list,
        }
    }

    fn check_map_comp_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        key: ExprId,
        value: ExprId,
        qualifiers: ArenaRange,
        expected: Option<&Type>,
        _span: Span,
    ) -> Type {
        let enclosing_items = self.untyped_items;
        let scopes = self.check_comp_qualifiers_arena(arena, source, qualifiers, &[key, value], true);
        let (expected_key, expected_value) = match expected {
            Some(Type::Map(key, value)) => (Some(key.as_ref()), Some(value.as_ref())),
            _ => (None, None),
        };
        self.record_uint_key_site(arena.arena.expr_span(key));
        let key_ty = self.check_expr_arena(arena, source, key, expected_key);
        if let Some(receiver) = expected { self.record_map_key_validation(receiver, &key_ty, arena.arena.expr_span(key)); }
        if !key_ty.is_recovery()
            && self.type_constraints.require_map_key(&key_ty, arena.arena.expr_span(key)).is_err()
        {
            self.error(
                arena.arena.expr_span(key),
                "Map comprehension keys require an ordered scalar key",
                DiagnosticCode::CheckMapKeyType,
            );
        }
        if let Some(expected_key) = expected_key {
            self.expect_type(expected_key, &key_ty, arena.arena.expr_span(key));
        }
        let value_ty = self.check_expr_arena(arena, source, value, expected_value);
        if let Some(expected_value) = expected_value {
            self.expect_type(expected_value, &value_ty, arena.arena.expr_span(value));
        }
        for _ in 0..scopes {
            self.pop_scope();
        }
        self.untyped_items = enclosing_items;
        Type::Map(
            Box::new(expected_key.cloned().unwrap_or(key_ty)),
            Box::new(expected_value.cloned().unwrap_or(value_ty)),
        )
    }

    fn check_loop_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block: BlockId,
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        self.end_narrowings_the_loop_can_overwrite(arena, &[crate::syntax::arena::ArenaChild::Block(block)]);
        self.enter_stream_loop(arena, block, super::stream_origins::StreamLoopKind::Loop);
        self.boundary.loop_depth += 1;
        self.boundary.value_loops.push(super::ValueLoopResult {
            depth: self.boundary.loop_depth,
            expected: expected.cloned(),
            values: Vec::new(),
        });
        self.check_block_arena(arena, source, block);
        let result = self.boundary.value_loops.pop().expect("value loop owns its result");
        self.boundary.loop_depth -= 1;
        self.leave_stream_loop(arena, block);
        if !self.block_has_exit_point_arena(arena, block) {
            self.error(
                span,
                "`loop` has no `break` — will run forever",
                DiagnosticCode::CheckLoopNoBreak,
            );
        }
        let mut values = result.values.into_iter();
        let Some((first, contribution)) = values.next() else { return Type::Unknown };
        if let Some(expected) = &result.expected { self.expect_type(expected, &first, contribution); }
        let result = result.expected.unwrap_or(first);
        for (actual, contribution) in values {
            self.expect_type(&result, &actual, contribution);
        }
        result
    }

    fn check_capture_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block: BlockId,
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        let (expected_ok, expected_error) = match expected {
            Some(Type::Result(ok, error)) => (Some(ok.as_ref()), Some(error.as_ref())),
            _ if self.settled_captures.contains(&span) => (None, Some(&Type::Error)),
            _ => (None, None),
        };
        self.push_scope();
        self.begin_error_boundary(expected_error);
        let body = self.check_tail_block_arena(arena, source, block, expected_ok);
        let error = self.end_error_boundary(expected_error, span);
        self.pop_scope();
        let body = if let Some(expected_ok) = expected_ok {
            if capture_success_underconstrained(&body) && body.matches_expected(expected_ok) {
                expected_ok.clone()
            } else {
                body
            }
        } else {
            body
        };
        if capture_success_underconstrained(&body) {
            self.error(
                span,
                "cannot infer try success type; annotate Result success type",
                DiagnosticCode::CheckTrySuccessType,
            );
        }
        Type::Result(Box::new(body), Box::new(error))
    }

    fn check_retry_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        schedule: crate::syntax::arena::RetrySchedule,
        delays: ArenaRange,
        pattern: Option<PatternId>,
        block: BlockId,
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        let delay_ids: Vec<ExprId> = arena.arena.expr_ids(delays).collect();
        for &delay in &delay_ids {
            let ty = self.check_expr_with_schema_arena(
                arena,
                source,
                ArenaExprOrRun::Expr(delay),
                Some(&Type::Duration),
                None,
            );
            let delay_span = arena.arena.expr_span(delay);
            self.expect_type(&Type::Duration, &ty, delay_span);
        }
        if !delay_ids.is_empty() {
            self.record_required_effect(Effect::Time, span);
            if self.boundary.in_pure {
                self.error(
                    span,
                    "retry delays are not allowed in pure functions",
                    DiagnosticCode::CheckPureEffect,
                );
            } else {
                self.check_required_effect_clause(
                    Effect::Time,
                    span,
                    "`retry` with delays requires the `time` effect",
                    "`retry` with delays",
                );
            }
            self.check_effect_not_excluded(&Effect::Time, span, "`retry` with delays");
        }

        if !delay_ids.is_empty() || schedule == crate::syntax::arena::RetrySchedule::Backoff {
            self.end_narrowings_the_loop_can_overwrite(arena, &[crate::syntax::arena::ArenaChild::Block(block)]);
        }
        self.push_scope();
        let (expected_ok, expected_error) = match expected {
            Some(Type::Result(ok, error)) => (Some(ok.as_ref()), Some(error.as_ref())),
            _ => (None, None),
        };
        self.begin_error_boundary(expected_error);
        self.boundary.retry_block_depth += 1;
        let body_ty = self.check_tail_block_arena(arena, source, block, expected_ok);
        self.boundary.retry_block_depth -= 1;
        let error_ty = self.end_error_boundary(expected_error, span);
        self.pop_scope();

        let body_ty = if let Some(expected_ok) = expected_ok {
            if matches!(&body_ty, Type::Unknown | Type::Invalid)
                && body_ty.matches_expected(expected_ok)
            {
                expected_ok.clone()
            } else {
                body_ty
            }
        } else {
            body_ty
        };

        let result_ty = match body_ty {
            Type::Result(ok, err) => Type::Result(ok, err),
            Type::Invalid | Type::Unknown => Type::Result(Box::new(body_ty), Box::new(error_ty)),
            ty => Type::Result(Box::new(ty), Box::new(error_ty)),
        };
        if let Some(pattern) = pattern {
            let Type::Result(_, error_ty) = &result_ty else {
                unreachable!()
            };
            self.check_nonbinding_pattern_arena(arena, source, pattern, error_ty);
            self.check_retry_selection_shape(arena, pattern);
        }
        result_ty
    }

    fn check_retry_selection_shape(&mut self, arena: &ArenaProgram, pattern: PatternId) {
        use crate::syntax::arena::ArenaPatternKind;
        let node = arena.arena.pattern(pattern);
        match node.kind {
            ArenaPatternKind::Group(child) => self.check_retry_selection_shape(arena, child),
            ArenaPatternKind::Alternation(children) => {
                for child in arena.arena.pattern_ids(children) {
                    self.check_retry_selection_shape(arena, child);
                }
            }
            ArenaPatternKind::Literal(_)
            | ArenaPatternKind::Record { .. }
            | ArenaPatternKind::List { .. }
            | ArenaPatternKind::Tuple(_)
            | ArenaPatternKind::Constructor { .. } => {
                self.error(
                    arena.arena.span(node.span),
                    "retry selection requires a nominal error, facet, type or wildcard pattern",
                    DiagnosticCode::CheckRetryPattern,
                );
            }
            _ => {}
        }
    }

    fn check_run_expr_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        run_id: RunFormId,
    ) -> Type {
        let run_span = arena.arena.span(arena.arena.run_form(run_id).span);
        self.record_required_effect(Effect::Process, run_span);
        if self.boundary.in_pure {
            self.error(
                run_span,
                "`run` forms are not allowed in pure functions",
                DiagnosticCode::CheckPureRun,
            );
        } else {
            self.check_required_effect_clause(
                Effect::Process,
                run_span,
                "`run` requires the `process` effect",
                "`run`",
            );
        }
        self.check_effect_not_excluded(&Effect::Process, run_span, "`run`");
        let ty = self.check_run_arena(arena, source, run_id);
        let captured = arena.arena.run_form(run_id).captured;
        if captured && !ty.is_result() && !matches!(ty, Type::Unknown | Type::Invalid) {
            self.error_with_note(
                run_span,
                &format!("`try` captures a run form that can fail, and this one yields `{ty}`"),
                DiagnosticCode::CheckTryResult,
                "remove `try` and test the status: `.ok` is false after a nonzero exit, a signal, or a failed start, whose `.kind` is `\"exec\"`",
            );
        }
        ty
    }

    fn check_spawn_form_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        form: &ArenaSpawnForm,
    ) -> Type {
        let form_span = arena.arena.span(form.span);
        self.check_process_effect(form_span, "`spawn`");
        match form.target {
            ArenaSpawnTarget::Run(run_id) => {
                let run = arena.arena.run_form(run_id);
                let run_span = arena.arena.span(run.span);
                let segments = arena.arena.run_segments(run.segments);
                for segment in segments {
                    self.check_run_segment_arena(arena, source, segment);
                }
                if segments.len() != 1 {
                    self.error(
                        run_span,
                        "`spawn run` requires exactly one run segment",
                        DiagnosticCode::CheckSpawnRunShape,
                    );
                }
                if let Some(segment) = segments.first()
                    && !matches!(segment.kind, RunKind::Plain | RunKind::Status)
                {
                    let segment_span = arena.arena.span(segment.span);
                    self.error(
                        segment_span,
                        "`spawn run` supports only `run` and `run.status` forms",
                        DiagnosticCode::CheckSpawnRunKind,
                    );
                }
            }
            ArenaSpawnTarget::Command(expr_id) => {
                let ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(expr_id),
                    Some(&Type::Command),
                    None,
                );
                let expr_span = arena.arena.expr_span(expr_id);
                self.expect_type(&Type::Command, &ty, expr_span);
            }
        }
        Type::Result(Box::new(Type::ProcessHandle), Box::new(Type::ProcessError))
    }

    fn check_wait_form_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        form: &ArenaWaitForm,
    ) -> Type {
        let form_span = arena.arena.span(form.span);
        self.check_process_effect(form_span, "`wait`");
        let expected_list = Type::List(Box::new(Type::ProcessHandle));
        let target_kind = arena.arena.expr_kind(form.target);
        let ty = if matches!(target_kind, ArenaExprKind::List(_)) {
            self.check_expr_arena(arena, source, form.target, Some(&expected_list))
        } else {
            self.check_expr_arena(arena, source, form.target, None)
        };
        let target_span = arena.arena.expr_span(form.target);
        match ty.into_unvalidated() {
            Type::ProcessHandle => {
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError))
            }
            Type::List(item) => {
                self.expect_type(&Type::ProcessHandle, &item, target_span);
                Type::Result(
                    Box::new(Type::List(Box::new(Type::Status))),
                    Box::new(Type::ProcessError),
                )
            }
            Type::Any => {
                self.reject_dynamic_use("a wait target", None, target_span);
                Type::Unknown
            }
            Type::Unknown | Type::Invalid => {
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError))
            }
            _ => {
                self.error(
                    target_span,
                    "`wait` expects ProcessHandle or List[ProcessHandle]",
                    DiagnosticCode::CheckWaitTarget,
                );
                Type::Result(Box::new(Type::Status), Box::new(Type::ProcessError))
            }
        }
    }

    pub(super) fn check_match_expr_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ExprId,
        arms: ArenaRange,
        expectation: Option<super::types::TypeExpectation<'_>>,
        span: Span,
        purpose: super::stmt::TailCheckingPurpose,
    ) -> Type {
        let expected = expectation.map(super::types::TypeExpectation::context);
        let value_ty = self.check_expr_arena(arena, source, value, None);
        let arm_list = arena.arena.match_expr_arms(arms);
        let last_arm_pattern = arm_list.last().map(|arm| arena.arena.span(arena.arena.pattern(arm.pattern).span));
        let value_ty = self.constrain_error_match_subject(
            arena, &value_ty, arm_list.iter().map(|arm| arm.pattern), arena.arena.expr_span(value),
        );
        if arm_list.is_empty() {
            self.error(
                span,
                "match expressions require at least one arm",
                DiagnosticCode::CheckEmptyMatch,
            );
            return expected.cloned().unwrap_or(Type::Unknown);
        }
        let mut inferred = None;
        let mut inferred_from_empty_list = true;
        let initial_stream_state = self.stream_mutable_state();
        let mut stream_failure = initial_stream_state.clone();
        let mut stream_reaching = Vec::new();
        for arm in arm_list {
            self.restore_stream_mutable_state(&stream_failure);
            self.push_scope();
            self.last_match_arm_pattern = last_arm_pattern;
            self.check_pattern_arena(arena, source, arm.pattern, &value_ty, &self.stream_expr_origin(arena, value));
            self.last_match_arm_pattern = None;
            self.warn_flattened_error_handler_arena(arena, arm.value, arm.pattern, &value_ty);
            if let Some(guard) = arm.guard {
                let guard_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(guard),
                    Some(&Type::Bool),
                    None,
                );
                let guard_span = arena.arena.expr_span(guard);
                self.expect_type(&Type::Bool, &guard_ty, guard_span);
                let guard_state = self.stream_mutable_state();
                for (identity, origin) in guard_state { stream_failure.entry(identity).or_default().join(&origin); }
            }
            let infer_branches = self.inferred_returns.is_some() && expectation.is_none();
            let arm_expectation = if infer_branches { None } else { super::types::next_branch_expectation(expectation, inferred.as_ref()) };
            let diagnostics_before = self.diagnostics.len();
            let actual = if purpose == super::stmt::TailCheckingPurpose::ProcCompletion {
                self.check_proc_completion_expression_arena(arena, source, arm.value, arm_expectation)
            } else { self.check_expr_with_expectation_arena(arena, source, arm.value, arm_expectation) };
            let contextual_error = self.diagnostics.len() != diagnostics_before;
            let empty_list = list_literal_is_empty(arena, arm.value) == Some(true)
                && actual == Type::List(Box::new(Type::Unknown))
                && !contextual_error;
            let merged = if !infer_branches && self.diagnostics.len() == diagnostics_before {
                inferred.as_ref().and_then(|previous| {
                    if inferred_from_empty_list
                        && list_literal_is_empty(arena, arm.value).is_some()
                        && matches!(actual, Type::List(_))
                    {
                        self.merge_list_item(previous, &actual, arena.arena.expr_span(arm.value))
                    } else {
                        self.merge_checked_branches(arm_expectation, previous, &actual, arena.arena.expr_span(arm.value))
                    }
                })
            } else { None };
            if !infer_branches && merged.is_none() && !arm_expectation.is_some_and(|expectation| expectation.accepts_optional_branch(&actual))
                && let Some(arm_expectation) = arm_expectation { self.expect_type(arm_expectation.context(), &actual, arena.arena.expr_span(arm.value)); }
            if actual != Type::Unknown {
                inferred = Some(if infer_branches {
                    inferred.map_or(actual.clone(), |previous| self.unify_inferred_returns(previous, actual, arena.arena.expr_span(arm.value), purpose == super::stmt::TailCheckingPurpose::ProcCompletion))
                } else { merged.or(inferred).unwrap_or(actual) });
            }
            inferred_from_empty_list &= empty_list;
            if self.stream_expr_may_complete(arena, arm.value) { stream_reaching.push(self.stream_mutable_state()); }
            self.pop_scope();
        }
        let unguarded = arm_list
            .iter()
            .filter(|arm| arm.guard.is_none())
            .map(|arm| (arm.pattern, arena.arena.span(arm.span)))
            .collect::<Vec<_>>();
        let value_ty = self.resolve_pattern_subject_type(&value_ty, arena.arena.expr_span(value));
        let exhaustive = super::stmt::patterns_are_exhaustive_arena(
            arena,
            &value_ty,
            unguarded.iter().map(|(pattern, _)| *pattern),
            &self.exhaustiveness_facts(),
        );
        if exhaustive {
            self.exhaustive_match_spans.insert(span);
        }
        if !exhaustive { stream_reaching.push(stream_failure); }
        self.restore_stream_mutable_state(&initial_stream_state);
        self.join_stream_mutable_states(&stream_reaching);
        if !exhaustive && !self.match_scrutinee_definitely_exits_arena(arena, value) {
            self.report_value_match_not_exhaustive(arena, &value_ty, &unguarded, span);
        }
        self.check_list_match_coverage_arena(
            arena,
            &value_ty,
            arm_list
                .iter()
                .map(|arm| (arm.pattern, arena.arena.span(arm.span), arm.guard.is_some())),
            span,
        );
        match expectation {
            Some(super::types::TypeExpectation::Required(expected)) => expected.clone(),
            _ => inferred.unwrap_or(Type::Unknown),
        }
    }

    fn check_unary_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        op: UnaryOp,
        inner: ExprId,
    ) -> Type {
        // The operand of `!` in a control position is in one too.
        self.boundary.control_condition = op == UnaryOp::Not && self.boundary.in_control_position;
        let ty = self.check_expr_arena(arena, source, inner, None);
        let span = arena.arena.expr_span(inner);
        match op {
            UnaryOp::Not => {
                if !(crate::sema::types::ConditionRole::Control.accepts(&ty) || ty == Type::Unknown) {
                    self.expect_type(&Type::Bool, &ty, span);
                }
                Type::Bool
            }
            UnaryOp::Neg => {
                if ty == Type::Any {
                    self.reject_dynamic_use("a negation operand", None, span);
                    return Type::Any;
                }
                if matches!(ty, Type::Float) {
                    Type::Float
                } else if let Ok(resolved @ Type::Inference(_)) = self.type_constraints.resolve(&ty) {
                    self.require_pipeline_key_domain(crate::sema::sealed_operation::TypeDomain::NegationOperand, &resolved, span);
                    resolved
                } else {
                    self.expect_type(&Type::Int, &ty, span);
                    Type::Int
                }
            }
        }
    }

    fn check_item_arena(&mut self, arena: &ArenaProgram, expression: ExprId, span: Span) -> Type {
        let message = match self.boundary.item_frames.last_mut() {
            Some(super::ItemFrame::Implicit { ty, used, .. }) => {
                *used = true;
                let ty = ty.clone();
                return match self.lookup_value_binding_for_expr(arena, expression) {
                    super::ValueBindingLookup::Found(binding) => binding.ty.clone(),
                    super::ValueBindingLookup::Missing => {
                        self.report_unresolved_name(super::item_binding(), span);
                        Type::Unknown
                    }
                    super::ValueBindingLookup::NoSite => ty,
                };
            }
            Some(super::ItemFrame::Named { param, .. }) => match param {
                super::NamedItem::Param(name) => {
                    format!("this block names its parameter; write `{name}` instead of `.`")
                }
                super::NamedItem::Discarded => {
                    "this block discards its parameter with `_`; name it instead of using `.`"
                        .to_string()
                }
                super::NamedItem::Accumulated => {
                    "`fold` and `reduce` blocks take `|acc, item|`; name the item instead of `.`"
                        .to_string()
                }
            },
            None => "`.` is valid only in a one-parameter callback block".to_string(),
        };
        self.error(span, &message, DiagnosticCode::CheckStreamItem);
        Type::Unknown
    }

    fn check_result_fallback_block_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        expression: ExprId,
        block: BlockId,
        result_ty: &Type,
        context: ResultHandlerContext<'_>,
        left_span: Span,
        expected: Option<&Type>,
    ) -> Type {
        let params = arena.arena.block_params(arena.arena.block(block).params);
        if params.len() > 1 {
            self.error(
                arena.arena.expr_span(expression),
                "error fallback block requires exactly one parameter",
                DiagnosticCode::CheckFallbackBlockParams,
            );
        }
        let (value_ty, error_ty) = match result_ty {
            Type::Result(value, error) => (value.as_ref().clone(), error.as_ref().clone()),
            _ => {
                self.error(
                    left_span,
                    "error fallback block requires a Result value",
                    DiagnosticCode::CheckFallbackBlockResult,
                );
                (Type::Unknown, Type::Unknown)
            }
        };
        let value_ty = if value_ty == Type::Unknown {
            expected.cloned().unwrap_or(value_ty)
        } else {
            value_ty
        };
        self.push_scope();
        if let [param] = params
            && param.name != "_"
        {
            if matches!(
                &error_ty,
                Type::Error | Type::ProcessError | Type::ErrorFamily(_) | Type::ErrorVariant { .. }
            ) && let Some(value) = Self::single_error_handler_value_arena(arena, block)
            {
                self.warn_flattened_error_translation_arena(arena, value, param.name);
            }
            self.define(
                param.name,
                super::Binding::new(error_ty.clone(), false),
                arena.arena.span(param.span),
            );
        }
        if params.is_empty() {
            self.define(
                super::item_binding(),
                super::Binding::new(error_ty.clone(), false),
                arena.arena.span(arena.arena.block(block).span),
            );
        }
        self.boundary.item_frames.push(match params.first() {
            None => super::ItemFrame::Implicit {
                ty: error_ty,
                used: false,
                stage: false,
            },
            Some(param) => super::ItemFrame::Named {
                param: if param.name == "_" {
                    super::NamedItem::Discarded
                } else {
                    super::NamedItem::Param(param.name)
                },
                stage: false,
            },
        });
        let expected = match context {
            ResultHandlerContext::Projected => (!matches!(value_ty, Type::Unit) && !value_ty.is_result_unit()).then_some(&value_ty),
            ResultHandlerContext::Relational(handler) => Some(handler),
        };
        let actual = self.check_tail_block_contents_arena(arena, source, block, expected);
        self.publish_value_block_exit_arena(arena, expression);
        if let Some(super::ItemFrame::Implicit { used: false, .. }) = self.boundary.item_frames.pop() {
            self.error(
                arena.arena.expr_span(expression),
                "error fallback block requires one parameter: name it with `{ |error| ... }` or use `.`",
                DiagnosticCode::CheckFallbackBlockParams,
            );
        }
        if context == ResultHandlerContext::Projected && !matches!(actual, Type::Unknown) {
            self.expect_type(&value_ty, &actual, arena.arena.expr_span(expression));
        }
        self.pop_scope();
        let result = if value_ty == Type::Unknown {
            actual.clone()
        } else {
            value_ty
        };
        self.record_expr_type(arena.arena.expr_span(expression), actual);
        result
    }

    fn check_ordering_operands(
        &mut self,
        left: &Type,
        right: &Type,
        left_span: Span,
        right_span: Span,
    ) {
        if *left == Type::Any || *right == Type::Any {
            for (ty, other, span) in [(left, right, left_span), (right, left, right_span)] {
                if *ty == Type::Any {
                    self.reject_dynamic_use("an ordering operand", other.can_be_ordering_operand().then_some(other), span);
                }
            }
            return;
        }
        if self.reject_unnarrowed_union(left, "an ordering comparison", left_span) {
            return;
        }

        self.expect_type(left, right, right_span);
        let Ok(left) = self.resolve_operator_operand(left.clone(), left_span) else {
            return;
        };
        let Ok(_right) = self.resolve_operator_operand(right.clone(), right_span) else {
            return;
        };
        if self.reject_unnarrowed_union(&left, "an ordering comparison", left_span) {
            return;
        }
        if matches!(left, Type::Inference(_)) {
            self.require_pipeline_key_domain(crate::sema::sealed_operation::TypeDomain::OrderingOperand, &left, left_span);
            return;
        }
        if !left.can_be_ordering_operand() && !left.is_recovery() {
            self.error(left_span, "comparison requires Int, Float, Str, or Duration", DiagnosticCode::CheckOperatorType);
        }
    }

    fn publish_binary_operator(&mut self, expression: ExprId, operator: BinaryOp, diagnostics: usize, span: Option<Span>) {
        if self.diagnostics[diagnostics..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
            self.binary_operators.remove(&expression);
        } else {
            let owner = self.constraint_scope();
            let operation = span.and_then(|span| self.type_constraints.sealed_operation_at(owner, span));
            self.binary_operators.insert(expression, super::CheckedBinaryOperator { operator, operation });
        }
    }

    fn check_binary_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        op: BinaryOp,
        left: ExprId,
        right: ExprId,
        expected: Option<&Type>,
    ) -> Type {
        let left_span = arena.arena.expr_span(left);
        let right_span = arena.arena.expr_span(right);
        match op {
            BinaryOp::ResultFallback => {
                let reported = self.diagnostics.len();
                let left_ty = self.check_expr_arena(arena, source, left, None);
                if let Some(result) = self.reject_ungrouped_compared_fallback(arena, source, left, right, reported) {
                    return result;
                }
                if matches!(left_ty, Type::Inference(_))
                    && !matches!(arena.arena.expr_kind(right), ArenaExprKind::ValueBlock(_))
                    && self.is_proven_nonnull_subject_arena(arena, left)
                {
                    self.proven_nonnull_fallback_receivers.insert(left_span);
                    let saved_scopes = self.scopes.clone();
                    let right_ty = self.check_expr_with_schema_arena(arena, source, ArenaExprOrRun::Expr(right), Some(&left_ty), None);
                    self.scopes = saved_scopes;
                    self.expect_type(&left_ty, &right_ty, right_span);
                    return self.type_constraints.resolve(&left_ty).unwrap_or(left_ty);
                }
                if left_ty.contains_inference() {
                    use crate::sema::wrapper_operation::WrapperRequirementKind;
                    let span = Span::new(left_span.source_id, left_span.start(), right_span.end());
                    let result = self.wrapper_result_type(span);
                    if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(right) {
                        let error = self.fresh_wrapper_type(left_span);
                        let shape = Type::Result(Box::new(result.clone()), Box::new(error.clone()));
                        self.expect_type(&shape, &left_ty, left_span);
                        let handler = self.fresh_wrapper_type(right_span);
                        self.check_wrapper_requirement(WrapperRequirementKind::Handler { source: left_ty.clone(), error: error.clone(), handler: handler.clone(), result: result.clone() }, span, DiagnosticCode::CheckFallbackBlockResult, result.clone());
                        self.check_result_fallback_block_arena(arena, source, right, block, &shape, ResultHandlerContext::Relational(&handler), left_span, expected);
                        let handler = if self.definitely_exiting_block_spans.contains(&arena.arena.span(arena.arena.block(block).span)) {
                            result.clone()
                        } else {
                            self.expr_types.get(&right_span).cloned().unwrap_or(Type::Invalid)
                        };
                        return self.check_wrapper_requirement(WrapperRequirementKind::Handler { source: left_ty, error, handler, result: result.clone() }, span, DiagnosticCode::CheckFallbackBlockResult, result);
                    }
                    let fallback = if matches!(arena.arena.expr_kind(right), ArenaExprKind::Null) { Type::Null } else { self.fresh_wrapper_type(right_span) };
                    self.check_wrapper_requirement(WrapperRequirementKind::Fallback { source: left_ty.clone(), fallback: fallback.clone(), result: result.clone() }, span, DiagnosticCode::CheckResultFallback, result.clone());
                    let fallback = self.check_expr_arena(arena, source, right, Some(&fallback));
                    return self.check_wrapper_requirement(WrapperRequirementKind::Fallback { source: left_ty, fallback, result: result.clone() }, span, DiagnosticCode::CheckResultFallback, result);
                }
                if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(right) {
                    if self.plain_postfix_operand(&left_ty) {
                        // The handler of a plain value never runs: it is checked
                        // as the handler of a `Result[T, Error]` would be.
                        self.proven_nonnull_fallback_receivers.insert(left_span);
                        let shape = Type::Result(Box::new(left_ty.clone()), Box::new(Type::Error));
                        let saved_scopes = self.scopes.clone();
                        self.check_result_fallback_block_arena(
                            arena, source, right, block, &shape, ResultHandlerContext::Projected, left_span, expected,
                        );
                        self.scopes = saved_scopes;
                        return left_ty;
                    }
                    return self.check_result_fallback_block_arena(
                        arena, source, right, block, &left_ty, ResultHandlerContext::Projected, left_span, expected,
                    );
                }
                let value_ty = if let Some(ok_ty) = left_ty.result_ok().cloned() {
                    ok_ty
                } else if let Some(inner) = left_ty.optional_inner().cloned() {
                    inner
                } else if self.is_proven_nonnull_subject_arena(arena, left) || self.plain_postfix_operand(&left_ty) {
                    self.proven_nonnull_fallback_receivers.insert(left_span);
                    left_ty.clone()
                } else {
                    self.reject_fallback_on_plain_value(source, &left_ty, left_span, right_span);
                    self.check_expr_arena(arena, source, right, None);
                    return Type::Unknown;
                };
                if let Some(result) = self.reject_ungrouped_fallback_comparison(arena, source, &value_ty, left_span, right) {
                    return result;
                }
                if matches!(arena.arena.expr_kind(right), ArenaExprKind::Null) {
                    if let Some(ty) = crate::sema::wrapper_operation::null_fallback_type(&left_ty, &Type::Null) {
                        self.check_expr_arena(arena, source, right, None);
                        return ty;
                    }
                    if !(left_ty.is_result() || value_ty.contains_recovery() || matches!(value_ty, Type::Optional(_) | Type::Null | Type::Any | Type::Inference(_))) {
                        self.reject_null_fallback(source, left_span, right_span);
                        return Type::Optional(Box::new(value_ty));
                    }
                }
                // The unreachable fallback is checked, but cannot mutate its success continuation.
                let saved_scopes = self
                    .proven_nonnull_fallback_receivers
                    .contains(&left_span)
                    .then(|| self.scopes.clone());
                let right_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(right),
                    Some(&value_ty),
                    None,
                );
                if let Some(scopes) = saved_scopes {
                    self.scopes = scopes;
                }
                self.expect_type(&value_ty, &right_ty, right_span);
                self.type_constraints
                    .resolve(&value_ty)
                    .unwrap_or(Type::Invalid)
            }
            BinaryOp::Or => {
                // Both operands of `and` and `or` in a control position are
                // in one too.
                let control = self.boundary.in_control_position;
                self.boundary.control_condition = control;
                let left_ty = self.check_expr_arena(arena, source, left, None);
                let facts = self.infer_condition_narrowings_arena(arena, left);
                self.push_scope();
                self.apply_narrowings(&facts.when_false);
                self.boundary.control_condition = control;
                let right_ty = if left_ty.is_result() {
                    self.check_expr_arena(arena, source, right, None)
                } else {
                    self.check_expr_with_schema_arena(
                        arena,
                        source,
                        ArenaExprOrRun::Expr(right),
                        Some(&Type::Bool),
                        None,
                    )
                };
                self.pop_scope();
                if left_ty.is_result() || right_ty.is_result() {
                    self.error(
                        left_span,
                        "`or` is only for Bool values; use `??` for Result fallback",
                        DiagnosticCode::CheckResultFallback,
                    );
                    return Type::Bool;
                }
                self.expect_type(&Type::Bool, &left_ty, left_span);
                self.expect_type(&Type::Bool, &right_ty, right_span);
                Type::Bool
            }
            BinaryOp::And => {
                let control = self.boundary.in_control_position;
                self.boundary.control_condition = control;
                let left_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(left),
                    Some(&Type::Bool),
                    None,
                );
                let facts = self.infer_condition_narrowings_arena(arena, left);
                self.push_scope();
                self.apply_narrowings(&facts.when_true);
                self.boundary.control_condition = control;
                let right_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(right),
                    Some(&Type::Bool),
                    None,
                );
                self.pop_scope();
                self.expect_type(&Type::Bool, &left_ty, left_span);
                self.expect_type(&Type::Bool, &right_ty, right_span);
                Type::Bool
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let (left_ty, right_ty) = if self.is_inferred_variant_expr(arena, left)
                    && !self.is_inferred_variant_expr(arena, right)
                {
                    let right_ty = self.check_expr_arena(arena, source, right, None);
                    let previous = self.boundary.target_variant_equality.replace(left_span);
                    let left_ty = self.check_expr_arena(arena, source, left, Some(&right_ty));
                    self.boundary.target_variant_equality = previous;
                    (left_ty, right_ty)
                } else if matches!(arena.arena.expr_kind(left), ArenaExprKind::Str(_))
                    && !matches!(arena.arena.expr_kind(right), ArenaExprKind::Str(_))
                {
                    let right_ty = self.check_expr_arena(arena, source, right, None);
                    let expected = self.path_literal_expectation(arena, left, &right_ty);
                    let left_ty = self.check_expr_arena(arena, source, left, expected.as_ref());
                    (left_ty, right_ty)
                } else {
                    let left_ty = self.check_expr_arena(arena, source, left, None);
                    let literal = self.path_literal_expectation(arena, right, &left_ty);
                    let expected = literal.as_ref().or_else(|| {
                        self.is_inferred_variant_expr(arena, right)
                            .then_some(&left_ty)
                    });
                    let previous = self.boundary.target_variant_equality.replace(right_span);
                    let right_ty = self.check_expr_arena(arena, source, right, expected);
                    self.boundary.target_variant_equality = previous;
                    (left_ty, right_ty)
                };
                for (operand, other) in [(right, &left_ty), (left, &right_ty)] {
                    self.note_compared_variant_qualifier(arena, operand, other);
                }
                let Ok(left_ty) = self.resolve_operator_operand(left_ty, left_span) else { return Type::Invalid };
                let Ok(right_ty) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
                if !self.contextualize_equality_constructor_holes(arena, left, &left_ty, &right_ty)
                    || !self.contextualize_equality_constructor_holes(arena, right, &right_ty, &left_ty)
                { return Type::Invalid; }
                let Ok(left_ty) = self.resolve_operator_operand(left_ty, left_span) else { return Type::Invalid };
                let Ok(right_ty) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
                if (left_ty.contains_inference() || right_ty.contains_inference()) && left_ty != Type::Null && right_ty != Type::Null {
                    let span = Span::new(left_span.source_id, left_span.start(), right_span.end());
                    let operation = crate::sema::sealed_operation::SealedOperation::Equality { left: left_ty, right: right_ty, span };
                    if let Err(error) = self.type_constraints.register_source_sealed_operation(self.constraint_scope(), operation).and_then(|_| self.type_constraints.solve_sealed_operations()) {
                        self.error(span, &error.to_string(), DiagnosticCode::CheckTypeMismatch);
                        return Type::Invalid;
                    }
                    return Type::Bool;
                }
                let (left_ty, right_ty) = (left_ty.equality_operand_type(), right_ty.equality_operand_type());
                if left_ty != Type::Any
                    && right_ty != Type::Any
                    && !left_ty.matches_expected(&right_ty)
                {
                    if left_ty == Type::Null && matches!(&right_ty, Type::Inference(_)) {
                        self.expect_type(&right_ty, &left_ty, left_span);
                    } else if !self.report_result_operand_misuse(arena, source, (&left_ty, left_span, left), (&right_ty, right_span, right)) {
                        self.expect_type(&left_ty, &right_ty, right_span);
                    }
                }
                Type::Bool
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                // An ordering reads its operands as their base types: a
                // bounded integer compares as an integer, against any.
                let left_ty = self
                    .check_expr_arena(arena, source, left, None)
                    .into_unvalidated();
                let right_ty = self
                    .check_expr_with_schema_arena(
                        arena,
                        source,
                        ArenaExprOrRun::Expr(right),
                        Some(&left_ty),
                        None,
                    )
                    .into_unvalidated();
                if !self.report_result_operand_misuse(arena, source, (&left_ty, left_span, left), (&right_ty, right_span, right)) {
                    self.check_ordering_operands(&left_ty, &right_ty, left_span, right_span);
                }
                Type::Bool
            }
            BinaryOp::In | BinaryOp::NotIn => {
                let (left_ty, right_ty) =
                    if matches!(arena.arena.expr_kind(left), ArenaExprKind::Str(_)) {
                        let right_ty = self.check_expr_arena(arena, source, right, None);
                        let Ok(right_ty) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
                        let right_ty = right_ty.into_unvalidated();
                        let expected = match &right_ty {
                            Type::Map(member, _) | Type::List(member) | Type::Set(member) => {
                                self.path_literal_expectation(arena, left, member)
                            }
                            Type::EnvPathList => Some(Type::Path),
                            _ => None,
                        };
                        let left_ty = self.check_expr_arena(arena, source, left, expected.as_ref());
                        (left_ty, right_ty)
                    } else {
                        let left_ty = self.check_expr_arena(arena, source, left, None);
                        let right_ty = self.check_expr_arena(arena, source, right, None);
                        let Ok(right_ty) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
                        (left_ty, right_ty.into_unvalidated())
                    };
                let Ok(left_ty) = self.resolve_operator_operand(left_ty, left_span) else { return Type::Invalid };
                if matches!(right_ty.unvalidated(), Type::Inference(_) | Type::Map(_, _)) { self.record_uint_key_site(left_span); }
                if matches!(right_ty.unvalidated(), Type::Inference(_)) {
                    let span = Span::new(left_span.source_id, left_span.start(), right_span.end());
                    let owner = self.constraint_scope();
                    let operation = crate::sema::sealed_operation::SealedOperation::Membership { needle: left_ty, container: right_ty, span };
                    let operation = match self.type_constraints.register_source_sealed_operation(owner, operation).and_then(|id| {
                        self.type_constraints.solve_sealed_operations()?;
                        Ok(id)
                    }) {
                        Ok(operation) => operation,
                        Err(error) => {
                            self.error(span, &error.to_string(), DiagnosticCode::CheckMembershipType);
                            return Type::Invalid;
                        }
                    };
                    if self.type_constraints.source_sealed_operation(owner, span).and_then(|operation| operation.key_operands())
                        .is_some_and(|(container, needle)| crate::sema::sealed_operation::may_require_uint_key_validation(container, needle))
                    {
                        self.register_key_validation(owner, operation, span);
                        if self.boundary.retry_attempt_depth > 0
                            && let Some(errors) = self.boundary.error_boundary_errors.last_mut()
                        {
                            errors.push((crate::sema::wrapper_operation::WrapperErrorContribution::KeyValidation(crate::sema::wrapper_operation::WrapperOperationRef::Source(operation)), span));
                        }
                    }
                    return Type::Bool;
                }
                use crate::sema::types::MembershipCheck as M;
                match right_ty.membership_needle_type(&left_ty) {
                    M::Expected(expected) | M::Compared(expected) => self.expect_type(expected, &left_ty, left_span),
                    M::DynamicOperand => self.reject_dynamic_use("a membership operand", None, left_span),
                    M::DynamicContainer => self.reject_dynamic_use("a membership container", None, right_span),
                    M::DynamicOperandAndContainer => {
                        self.reject_dynamic_use("a membership operand", None, left_span);
                        self.reject_dynamic_use("a membership container", None, right_span);
                    }
                    M::PathPartMismatch => self.error(left_span, "Path membership requires Str or Path", DiagnosticCode::CheckMembershipType),
                    M::EnvironmentPathMismatch => self.error(left_span, "env.PATH membership requires Path; write a path literal such as p\"/opt/bin\"", DiagnosticCode::CheckMembershipType),
                    M::Recovery => {},
                    M::UnsupportedContainer => self.error(right_span, "membership requires List, Set, Map, Record, Str, Bytes, Path, or env.PATH", DiagnosticCode::CheckMembershipType),
                }
                Type::Bool
            }
            BinaryOp::Union | BinaryOp::Intersect => {
                self.check_set_operator_arena(arena, source, op, left, right, expected)
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                // The result type is an operand type only for List
                // concatenation; Duration arithmetic mixes Int and Duration, so
                // an expectation for the result must not constrain an operand
                // such as `(if c { 1s } else { 2s }) / 1ms`.
                // An operand is read as its base type. Which validations the
                // operands carried decides only the type of a concatenation.
                let expected = expected.map(Type::unvalidated);
                let left_expected = expected.filter(|ty| {
                    matches!(ty, Type::List(_))
                        || (op == BinaryOp::Sub && matches!(ty, Type::Set(_)))
                });
                let left_ty = self.check_expr_arena(arena, source, left, left_expected);
                let Ok(left_source) = self.resolve_operator_operand(left_ty, left_span) else { return Type::Invalid };
                let left_validation = left_source.validated().map(|validated| validated.validation());
                let left_ty = left_source.clone().into_unvalidated();
                if op == BinaryOp::Div && left_ty == Type::Path {
                    return self.check_path_join(arena, source, right, right_span);
                }
                let right_expected = match &left_ty {
                    Type::List(item) if **item == Type::Unknown => expected,
                    Type::Duration => None,
                    ty if ty.contains_inference() => None,
                    Type::Int if op == BinaryOp::Mul => None,
                    _ => Some(&left_ty),
                };
                let right_ty = self.check_expr_arena(arena, source, right, right_expected);
                let Ok(right_source) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
                let right_validation = right_source.validated().map(|validated| validated.validation());
                let right_ty = right_source.clone().into_unvalidated();
                let operator = crate::sema::sealed_operation::arithmetic_operator(op).expect("arithmetic syntax has a sealed operator");
                if left_source.contains_inference() || right_source.contains_inference() {
                    let span = Span::new(left_span.source_id, left_span.start(), right_span.end());
                    let owner = self.constraint_scope();
                    let result = match self.type_constraints.source_sealed_operation(owner, span) {
                        Some(operation) => operation.result().expect("arithmetic operations have a value result").clone(),
                        None => {
                            let level = self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner))).map_or(0, |declaration| declaration.solver_level());
                            self.type_constraints.fresh_at_level(span, level)
                        }
                    };
                    let operation = crate::sema::sealed_operation::SealedBinaryOperation { operator, left: left_source, right: right_source, result: result.clone(), span };
                    if let Err(error) = self.type_constraints.register_source_sealed_operation(owner, operation).and_then(|_| self.type_constraints.solve_sealed_operations()) {
                        self.error(span, &error.to_string(), DiagnosticCode::CheckOperatorType);
                        return Type::Invalid;
                    }
                    return result;
                }
                if let Some((_, result)) = crate::sema::sealed_operation::arithmetic_selection(operator, &left_source, &right_source) { return result; }
                if left_ty == Type::Any || right_ty == Type::Any {
                    return self
                        .reject_dynamic_arithmetic(op, &left_ty, &right_ty, left_span, right_span);
                }
                if left_ty == Type::Duration || right_ty == Type::Duration {
                    return match (op, &left_ty, &right_ty) {
                        (BinaryOp::Add | BinaryOp::Sub, Type::Duration, Type::Duration)
                        | (BinaryOp::Mul, Type::Duration, Type::Int)
                        | (BinaryOp::Mul, Type::Int, Type::Duration)
                        | (BinaryOp::Div, Type::Duration, Type::Int) => Type::Duration,
                        (BinaryOp::Div, Type::Duration, Type::Duration) => Type::Int,
                        _ => {
                            self.error(
                                left_span,
                                "invalid Duration arithmetic dimensions",
                                DiagnosticCode::CheckOperatorType,
                            );
                            Type::Unknown
                        }
                    };
                }
                match left_ty {
                    Type::Float if !matches!(op, BinaryOp::Rem) => {
                        self.expect_type(&Type::Float, &right_ty, right_span);
                        Type::Float
                    }
                    Type::Str if matches!(op, BinaryOp::Add) => {
                        self.expect_type(&Type::Str, &right_ty, right_span);
                        Type::Str
                    }
                    // Set difference.
                    Type::Set(_) if matches!(op, BinaryOp::Sub) => {
                        self.expect_type(&left_ty, &right_ty, right_span);
                        left_ty
                    }
                    Type::List(ref item) if matches!(op, BinaryOp::Add) => {
                        self.expect_type(&left_ty, &right_ty, right_span);
                        Type::concatenation_type(
                            [left_validation, right_validation],
                            Type::List(Box::new(if **item == Type::Unknown {
                                collection_item_ty(&right_ty)
                            } else {
                                item.as_ref().clone()
                            })),
                        )
                    }
                    Type::Path
                    | Type::Bool
                    | Type::Bytes
                    | Type::Str
                    | Type::List(_)
                    | Type::Set(_)
                    | Type::Map(_, _)
                    | Type::Record(_)
                    | Type::Optional(_)
                    | Type::Result(_, _)
                    | Type::Status => {
                        let symbol = match op {
                            BinaryOp::Add => "+",
                            BinaryOp::Sub => "-",
                            BinaryOp::Mul => "*",
                            BinaryOp::Div => "/",
                            _ => "%",
                        };
                        let mut diagnostic =
                            Diagnostic::error(format!("`{symbol}` is not defined for {left_ty}"))
                                .with_code(DiagnosticCode::CheckOperatorType)
                                .with_label(Label::primary(
                                    left_span,
                                    format!("this operand is {left_ty}"),
                                ));
                        let note = match left_ty {
                            Type::Path => Some(
                                "only `/` joins paths, as in `root / name`; or build the path with an `fp\"...\"` literal",
                            ),
                            Type::Result(_, _) => {
                                Some("unwrap the Result with `?` or `??` before using its value")
                            }
                            Type::Optional(_) => Some(
                                "handle `null` with `??` or a null test before using the value",
                            ),
                            Type::Str if op == BinaryOp::Mul => Some(
                                "`text.repeat(count)` repeats text and returns a Result; unwrap it with `?` or `??`",
                            ),
                            _ => None,
                        };
                        if let Some(note) = note {
                            diagnostic = diagnostic.with_note(note);
                        }
                        if matches!(left_ty, Type::Result(_, _))
                            && let Some(nested) = self.nested_result_tail_read(arena, left)
                        {
                            diagnostic = nested.attach(diagnostic);
                        }
                        self.diagnostics.push(diagnostic);
                        Type::Unknown
                    }
                    _ => {
                        if !self.report_result_operand_misuse(arena, source, (&left_ty, left_span, left), (&right_ty, right_span, right)) {
                            self.expect_type(&Type::Int, &left_ty, left_span);
                            self.expect_type(&Type::Int, &right_ty, right_span);
                        }
                        Type::Int
                    }
                }
            }
        }
    }

    /// `path / name` joins a Path with a Str or Path name, as
    /// `fp"{path}/{name}"` does; lowering builds exactly that interpolation.
    fn check_path_join(&mut self, arena: &ArenaProgram, source: &str, right: ExprId, right_span: Span) -> Type {
        let right_ty = self.check_expr_arena(arena, source, right, None);
        let Ok(right_ty) = self.resolve_operator_operand(right_ty, right_span) else { return Type::Invalid };
        match right_ty.unvalidated() {
            Type::Str | Type::Path | Type::Unknown | Type::Invalid => {}
            Type::Any => self.reject_dynamic_use("a path join operand", Some(&Type::Str), right_span),
            other => {
                let message = format!("`/` joins a Path with a Str or Path, found {other}");
                self.error(right_span, &message, DiagnosticCode::CheckOperatorType);
            }
        }
        Type::Path
    }

    /// An `Any` arithmetic operand must be validated first. When the other
    /// operand is a concrete type that the operator combines with itself, that
    /// type is the target, and the operation takes it as its result so the
    /// rejection does not cascade.
    fn reject_dynamic_arithmetic(
        &mut self,
        op: BinaryOp,
        left_ty: &Type,
        right_ty: &Type,
        left_span: Span,
        right_span: Span,
    ) -> Type {
        let homogeneous = |ty: &Type| match ty {
            Type::Int | Type::UInt => true,
            Type::Float => op != BinaryOp::Rem,
            Type::Str => op == BinaryOp::Add,
            _ => false,
        };
        let mut result = Type::Any;
        for (ty, other, span) in [
            (left_ty, right_ty, left_span),
            (right_ty, left_ty, right_span),
        ] {
            if *ty != Type::Any {
                continue;
            }
            let target = homogeneous(other).then_some(other);
            if let Some(target) = target {
                result = target.clone();
            }
            self.reject_dynamic_use("an arithmetic operand", target, span);
        }
        result
    }

    fn resolve_operator_operand(&mut self, ty: Type, span: Span) -> Result<Type, ()> {
        if !ty.contains_inference() { return Ok(ty); }
        self.type_constraints.resolve(&ty).map_err(|error| {
            let (message, code) = match error {
                crate::sema::constraints::ConstraintResolutionError::ForeignVariable => ("compared type belongs to another inference problem", DiagnosticCode::CheckLocalInference),
                crate::sema::constraints::ConstraintResolutionError::TypeDepth => ("compared type exceeds the supported nesting depth", DiagnosticCode::CheckLocalInference),
                crate::sema::constraints::ConstraintResolutionError::TypeSize => ("compared type exceeds the supported size", DiagnosticCode::CheckTypeSize),
            };
            self.error(span, message, code);
        })
    }

    fn resolve_field_type(&mut self, ty: &Type, span: Span) -> Result<Type, ()> {
        match self.type_constraints.resolve(ty) {
            Ok(resolved) => Ok(resolved),
            Err(crate::sema::constraints::ConstraintResolutionError::TypeDepth) => {
                self.expect_type(ty, ty, span);
                Err(())
            }
            Err(crate::sema::constraints::ConstraintResolutionError::TypeSize) => {
                self.error(span, "field type exceeds the supported size", DiagnosticCode::CheckTypeSize);
                Err(())
            }
            Err(crate::sema::constraints::ConstraintResolutionError::ForeignVariable) => {
                panic!("field inference belongs to another checker")
            }
        }
    }

    /// The error family that `base` names, as `Family` or `module.Family`.
    pub(super) fn error_family_qualifier(&self, arena: &ArenaProgram, base: ExprId) -> Option<Name> {
        let family = match arena.arena.expr_kind(base) {
            ArenaExprKind::Ident(family)
                if self.lookup_value_binding_for_expr(arena, base).binding().is_none() =>
            {
                family
            }
            ArenaExprKind::Field { base: module, name } => match arena.arena.expr_kind(module) {
                ArenaExprKind::Ident(namespace)
                    if self
                        .lookup_value_binding_for_expr(arena, module)
                        .binding()
                        .is_none_or(|binding| matches!(binding.ty, Type::Module(_))) =>
                {
                    Name::dotted(namespace, name)
                }
                _ => return None,
            },
            _ => return None,
        };
        self.error_families.contains_key(&family).then_some(family)
    }

    fn reject_uncalled_error_variant(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        family: Name,
        variant: Name,
        span: Span,
    ) -> Type {
        let Some(info) = self
            .error_families
            .get(&family)
            .and_then(|family| family.variants.get(&variant))
            .cloned()
        else {
            return self.check_error_variant_constructor_arena(arena, source, family, variant, &[], span);
        };
        let written = format!("{family}.{variant}");
        let diagnostic = Diagnostic::error(format!("error variant `{written}` must be called"))
            .with_code(DiagnosticCode::CheckErrorConstructor)
            .with_label(Label::primary(span, "a variant is a constructor, not a value"));
        self.diagnostics.push(if info.implicit_message {
            diagnostic.with_fix_hint(super::FixHint::replacement(
                span,
                "call the variant",
                format!("{written}()"),
            ))
        } else {
            let fields = info.fields.keys().map(|field| format!("{field}: …")).collect::<Vec<_>>();
            diagnostic.with_note(format!("write `{written}({})`", fields.join(", ")))
        });
        Type::ErrorVariant { family: self.canonical_error_family(family), variant }
    }

    fn check_field_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: ExprId,
        name: Name,
        span: Span,
        expected: Option<&Type>,
        projection_source: Option<Type>,
    ) -> Type {
        if let Some(ty) = self.check_env_typed_field_arena(arena, source, base, span) {
            return ty;
        }
        let base_expr = arena.arena.expr(base);
        if matches!(base_expr.kind, ArenaExprKind::Ident(module) if module == "fs")
            && matches!(
                self.lookup_value_binding_for_expr(arena, base),
                super::ValueBindingLookup::NoSite
            )
            && name == "ls"
        {
            self.removed_compatibility_name(
                Span::new(span.source_id, span.end() - 2, span.end()),
                "ls",
                "children",
                false,
            );
        }
        if matches!(&base_expr.kind, ArenaExprKind::Ident(module) if module == "env")
            && name == "PATH"
        {
            return Type::EnvPathList;
        }
        if let ArenaExprKind::Ident(namespace) = base_expr.kind {
            let qualified = Name::dotted(namespace, name);
            if let Some(info) = self.tag_variants.get(&qualified).cloned()
                && info.field_count == 0
            {
                self.note_variant_qualifier(
                    span,
                    span,
                    name,
                    &super::InferredVariant::Tag {
                        type_name: info.type_name,
                        variant: name,
                        field_types: Vec::new(),
                    },
                    expected,
                );
                return Type::Tag(info.type_name);
            }
        }
        if let ArenaExprKind::Ident(module) = base_expr.kind
            && matches!(
                self.lookup_value_binding_for_expr(arena, base),
                super::ValueBindingLookup::NoSite
            )
            && api_spec().module(&module.as_str()).is_some()
        {
            let message = if api_spec()
                .module_overloads(&module.as_str(), &name.as_str())
                .is_some()
            {
                format!("standard module function `{module}.{name}` must be called")
            } else {
                format!("standard module `{module}` has no function `{name}`")
            };
            self.diagnostics.push(
                Diagnostic::error(message)
                    .with_code(DiagnosticCode::CheckModuleMember)
                    .with_label(Label::primary(
                        span,
                        "standard module members are functions, not values",
                    )),
            );
            return Type::Unknown;
        }
        if let Some(family) = self.error_family_qualifier(arena, base) {
            return self.reject_uncalled_error_variant(arena, source, family, name, span);
        }
        if let Some(qualifier) = self.enum_qualifier(arena, base)
            && let Some(ty) = self.reject_enum_qualifier(source, qualifier, name, span)
        {
            return ty;
        }
        let base_ty = self.check_expr_arena(arena, source, base, None);
        let base_ty = if matches!(base_ty, Type::Inference(_)) {
            let Ok(resolved) = self.resolve_field_type(&base_ty, span) else { return Type::Invalid };
            resolved
        } else {
            base_ty
        };
        if matches!(base_ty, Type::Union(_)) && self.reject_unnarrowed_union(&base_ty, &format!("reading `.{name}`"), span) {
            return Type::Unknown;
        }
        if matches!(base_ty, Type::Inference(_)) {
            if let Some(result) = projection_source {
                let operation = crate::sema::sealed_operation::SealedOperation::Field { receiver: base_ty, name, result: result.clone(), span };
                if let Err(error) = self.type_constraints.register_source_sealed_operation(self.constraint_scope(), operation)
                    .and_then(|_| self.type_constraints.solve_sealed_operations())
                {
                    self.error(span, &error.to_string(), DiagnosticCode::CheckFieldAccess);
                    return Type::Invalid;
                }
                return result;
            }
            return self.check_sealed_postfix_operation(span, DiagnosticCode::CheckFieldAccess, |result| {
                crate::sema::sealed_operation::SealedOperation::Field { receiver: base_ty, name, result, span }
            });
        }
        match base_ty.into_unvalidated() {
            Type::ErasedRecord | Type::DynamicModule => Type::Any,
            Type::Record(fields) => match fields.get(&name) {
                Some(ty) => self.resolve_field_type(ty, span).unwrap_or(Type::Invalid),
                None => {
                    self.report_unknown_field(span, name, fields.keys());
                    Type::Unknown
                }
            },
            Type::Module(exports) => match exports.get(&name) {
                Some(export) => {
                    if let Some(alias) = self.resolve_generic_module_callable_alias(
                        arena, base, name, export,
                    ) {
                        self.record_selected_function_value(span, &alias.signature);
                        Type::Function(alias.kind)
                    } else {
                        if let Some(alias) =
                            self.resolve_module_callable_alias(arena, base, name, export)
                        {
                            self.record_selected_function_value(span, &alias.signature);
                        }
                        self.module_export_value_type(export, span)
                    }
                }
                None => {
                    self.error(
                        span,
                        "unknown export on known module contract",
                        DiagnosticCode::CheckUnknownField,
                    );
                    Type::Unknown
                }
            },
            receiver if Self::fixed_field_type(&receiver, name).is_some() => {
                self.checked_fixed_field(&receiver, name, span)
            }
            Type::Any => {
                self.reject_dynamic_use("a field receiver", None, arena.arena.expr_span(base));
                Type::Unknown
            }
            Type::Unknown => Type::Unknown,
            Type::Invalid if self.has_errors() => Type::Unknown,
            Type::Optional(inner) => self.optional_field_error(&inner, &name.as_str(), span),
            // A field read on a `Result` propagates its failure as `?.` does.
            receiver @ Type::Result(_, _) => {
                let held = self.check_propagation(&receiver, span);
                if matches!(held, Type::Optional(_)) {
                    self.error(
                        span,
                        "Result propagation leaves an Optional receiver; guard the next hop explicitly",
                        DiagnosticCode::CheckNullSafeField,
                    );
                    return Type::Unknown;
                }
                // One layer is unwrapped; a `Result` held inside one is not.
                if held.is_result() {
                    let subject = Self::operand_subject(source, arena.arena.expr_span(base));
                    let nested = self.nested_result_tail_read(arena, base);
                    let initializer = self.result_initializer_read(arena, base);
                    self.report_field_access_on_result(&held, subject, nested.as_ref(), initializer.map(|initializer| (source, initializer)), span);
                    return Type::Unknown;
                }
                self.held_field_type(arena, base, &held, name, span)
            }
            _ => {
                self.error(
                    span,
                    "field access requires a record-like value",
                    DiagnosticCode::CheckFieldAccess,
                );
                Type::Unknown
            }
        }
    }

    pub(super) fn optional_field_error(&mut self, inner: &Type, name: &str, span: Span) -> Type {
        self.diagnostics.push(
            Diagnostic::error(format!("field `{name}` needs a present value, found {inner}?"))
                .with_code(DiagnosticCode::CheckFieldAccess)
                .with_label(Label::primary(
                    span,
                    format!("use `?.{name}` or test for null before reading a {inner} field"),
                )),
        );
        Type::Unknown
    }

    pub(super) fn module_export_value_type(
        &mut self,
        export: &crate::sema::types::ModuleExportType,
        span: Span,
    ) -> Type {
        match export.field_value_type() {
            Some(ty) => ty,
            None if matches!(export, crate::sema::types::ModuleExportType::GenericCallable { kind: crate::sema::types::CallableKind::Stream, .. }) => {
                self.error(span, "generic stream export has no supported callable value projection", DiagnosticCode::CheckModuleMember);
                Type::Unknown
            }
            None => self.reject_generic_callable_module_value(span),
        }
    }

    pub(super) fn reject_generic_callable_module_value(&mut self, span: Span) -> Type {
        self.error(
            span,
            "generic callable module exports must be called directly",
            DiagnosticCode::CheckModuleMember,
        );
        Type::Unknown
    }

    pub(super) fn unsupported_index_error(&mut self, receiver: &Type, span: Span) -> Type {
        let reported = self.diagnostics.len();
        self.error(
            span,
            "indexing requires List or Record",
            DiagnosticCode::CheckIndexType,
        );
        let note = match receiver.unvalidated() {
            Type::Str => Some(
                "`text[start..end]` slices by character; `text.byte_at(offset)` reads one byte as `Int?`",
            ),
            Type::Bytes => Some(
                "`data.byte_at(offset)` reads one byte as `Int?`; `data[start..end]` slices",
            ),
            _ => None,
        };
        if let (Some(note), Some(diagnostic)) = (note, self.diagnostics.get_mut(reported)) {
            diagnostic.notes.push(note.to_owned());
        }
        Type::Unknown
    }

    pub(super) fn optional_index_error(&mut self, inner: &Type, span: Span) -> Type {
        self.diagnostics.push(
            Diagnostic::error(format!("indexing needs a present value, found {inner}?"))
                .with_code(DiagnosticCode::CheckIndexType)
                .with_label(Label::primary(
                    span,
                    format!("use `?[...]` or test for null before indexing {inner}"),
                )),
        );
        Type::Unknown
    }

    /// Fields of runtime values whose field set is fixed. `None` when the
    /// receiver is not such a value; `Some(None)` for an unknown field.
    pub(crate) fn fixed_field_type(receiver: &Type, name: Name) -> Option<Option<Type>> {
        let name = name.as_str();
        let name = name.as_str();
        Some(match receiver {
            Type::Status => match name {
                "ok" | "success" => Some(Type::Bool),
                "kind" => Some(Type::Str),
                "segments" => Some(Type::List(Box::new(Type::ErasedRecord))),
                _ => None,
            },
            Type::TcpListener => xsh_registry::records::tcp_listener_fields().get(name)
                .map(crate::modules::signature::convert_type),
            Type::TcpConnection | Type::Http2Connection => xsh_registry::records::tcp_connection_fields().get(name)
                .map(crate::modules::signature::convert_type),
            Type::UdpSocket => xsh_registry::records::udp_socket_fields().get(name)
                .map(crate::modules::signature::convert_type),
            Type::HttpStream => xsh_registry::records::http_stream_fields().get(name)
                .map(crate::modules::signature::convert_type),
            Type::FsLock => xsh_registry::records::fs_lock_fields().get(name)
                .map(crate::modules::signature::convert_type),
            Type::ProcessHandle => match name {
                "pid" => Some(Type::Int),
                "group_id" => Some(Type::Optional(Box::new(Type::Int))),
                "command" => Some(Type::Str),
                "argv" => Some(Type::List(Box::new(Type::Str))),
                "detached" => Some(Type::Bool),
                _ => None,
            },
            Type::Path => match name {
                "parent" => Some(Type::Path),
                "name" | "ext" => Some(Type::Str),
                _ => None,
            },
            Type::Digest => match name {
                "algorithm" => Some(Type::Str),
                "bytes" => Some(Type::Bytes),
                _ => None,
            },
            Type::Regex => match name {
                "pattern" => Some(Type::Str),
                _ => None,
            },
            Type::Error
            | Type::ErrorFamily(_)
            | Type::ErrorVariant { .. }
            | Type::ErrorFacet(_)
            | Type::ProcessError => match name {
                "message" | "kind" => Some(Type::Str),
                "errno" => Some(Type::Optional(Box::new(Type::Int))),
                _ => None,
            },
            _ => return None,
        })
    }

    /// Checks a field of a fixed-field value. An unknown field used to type
    /// as Unknown and fail only at runtime.
    fn checked_fixed_field(&mut self, receiver: &Type, name: Name, span: Span) -> Type {
        let is_error = matches!(
            receiver,
            Type::Error | Type::ErrorFamily(_) | Type::ErrorVariant { .. } | Type::ErrorFacet(_)
        );
        if is_error && name == "kind" {
            self.error(
                span,
                "error `.kind` was removed; match exact variants or facets instead",
                DiagnosticCode::CheckErrorRemoved,
            );
            return Type::Str;
        }
        match Self::fixed_field_type(receiver, name).flatten() {
            Some(ty) => ty,
            None => {
                self.diagnostics.push(
                    Diagnostic::error(format!("unknown field `{name}` on {receiver}"))
                        .with_code(DiagnosticCode::CheckUnknownField)
                        .with_label(Label::primary(
                            span,
                            format!("{receiver} has no field `{name}`"),
                        )),
                );
                Type::Unknown
            }
        }
    }

    pub(super) fn callable_solver_level(&self) -> u32 {
        self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner))).map_or(0, |declaration| declaration.solver_level())
    }

    pub(super) fn fresh_wrapper_type(&mut self, span: Span) -> Type {
        self.type_constraints.fresh_at_level(span, self.callable_solver_level())
    }

    fn wrapper_result_type(&mut self, span: Span) -> Type {
        let owner = self.constraint_scope();
        self.type_constraints.wrapper_result_at(owner, span).cloned().unwrap_or_else(|| self.fresh_wrapper_type(span))
    }

    pub(super) fn check_wrapper_requirement(&mut self, kind: crate::sema::wrapper_operation::WrapperRequirementKind<Type, crate::sema::constraints::EffectVariableId>, span: Span, code: DiagnosticCode, result: Type) -> Type {
        let owner = self.constraint_scope();
        let requirement = crate::sema::wrapper_operation::WrapperRequirement { kind, span };
        if let Err(error) = self.type_constraints.register_source_wrapper(owner, requirement).and_then(|_| self.type_constraints.solve_wrapper_operations()) {
            self.error(span, &error.to_string(), code);
            return Type::Invalid;
        }
        self.type_constraints.resolve(&result).unwrap_or(Type::Invalid)
    }

    fn check_null_safe_field_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: ExprId,
        name: Name,
        span: Span,
    ) -> Type {
        let base_ty = self.check_expr_arena(arena, source, base, None);
        if matches!(base_ty, Type::Union(_)) && self.reject_unnarrowed_union(&base_ty, &format!("reading `.{name}`"), span) {
            return Type::Unknown;
        }
        if base_ty.contains_inference() {
            use crate::sema::wrapper_operation::{WrapperBoundary, WrapperRequirementKind};
            let result = self.wrapper_result_type(span);
            let boundary = if self.boundary.retry_attempt_depth > 0 {
                self.boundary.error_boundary_errors.last_mut().expect("wrapper capture owns error sources").push((crate::sema::wrapper_operation::WrapperErrorContribution::Source(base_ty.clone()), span));
                WrapperBoundary::Captured
            } else {
                match self.boundary.current_return.clone() {
                    Some(super::ReturnContext::Function(ty)) => {
                        let inferred_proc_owner = self.boundary.effect_owner.filter(|owner| {
                            self.declaration_inference.pending(super::FunctionDeclarationId::new(*owner))
                                .is_some_and(|pending| pending.kind() == crate::sema::types::CallableKind::Proc && pending.return_authority == super::TypeAuthority::Inferred)
                        });
                        if let Some(owner) = inferred_proc_owner {
                            let (group, returned) = match self.type_constraints.ensure_proc_completion_group(owner, owner.body, self.callable_solver_level()) {
                                Ok(group) => group,
                                Err(error) => {
                                    self.error(span, &format!("proc completion wrapper failed: {error}"), DiagnosticCode::CheckLocalInference);
                                    return Type::Unknown;
                                }
                            };
                            WrapperBoundary::ProcCompletion { returned, group: crate::sema::wrapper_operation::WrapperGroupRef::Source(group) }
                        } else {
                            let returned = if ty == Type::Unknown { self.fresh_wrapper_type(span) } else { ty };
                            if self.propagation_effect_is_permitted() { WrapperBoundary::ErrorReturn(returned) } else { WrapperBoundary::Return(returned) }
                        }
                    },
                    Some(super::ReturnContext::Producer) => WrapperBoundary::Producer,
                    None => WrapperBoundary::TopLevel,
                }
            };
            let level = self.callable_solver_level();
            let effects = crate::sema::effects::EffectContract::variable(self.type_constraints.fresh_effect_at_level(span, level));
            self.check_wrapper_effect_contract(&effects, span);
            return self.check_wrapper_requirement(WrapperRequirementKind::Field { source: base_ty, name, result: result.clone(), boundary, effects }, span, DiagnosticCode::CheckNullSafeField, result);
        }
        let (inner, wrap_optional) = match base_ty {
            Type::Optional(inner) => (*inner, true),
            Type::Result(_, _) => (self.check_propagation(&base_ty, span), false),
            Type::Any => {
                self.reject_dynamic_use("a field receiver", None, arena.arena.expr_span(base));
                return Type::Unknown;
            }
            Type::Unknown => return Type::Unknown,
            plain if self.plain_postfix_operand(&plain) => (plain, false),
            plain => {
                self.reject_null_safe_field_on_plain_value(source, &plain, arena.arena.expr_span(base), span);
                return Type::Unknown;
            }
        };
        // One `?.` is one hop. On a `Result` it is the propagation, so an
        // optional the `Result` held is still unguarded here, as it is for a
        // method call.
        if !wrap_optional && matches!(inner, Type::Optional(_)) {
            self.error(
                span,
                "Result propagation leaves an Optional receiver; guard the next hop explicitly",
                DiagnosticCode::CheckNullSafeField,
            );
            return Type::Unknown;
        }
        let field_ty = self.held_field_type(arena, base, &inner, name, span);
        if wrap_optional && !matches!(field_ty, Type::Optional(_)) {
            Type::Optional(Box::new(field_ty))
        } else {
            field_ty
        }
    }

    /// The field `name` of the value a `?.` or an unwrapped `Result` holds.
    fn held_field_type(&mut self, arena: &ArenaProgram, base: ExprId, inner: &Type, name: Name, span: Span) -> Type {
        // A field is read from the value, which is a value of the base.
        match inner.unvalidated() {
            Type::ErasedRecord => Type::Any,
            Type::Record(fields) => match fields.get(&name) {
                Some(ty) => self.resolve_field_type(ty, span).unwrap_or(Type::Invalid),
                None => {
                    self.report_unknown_field(span, name, fields.keys());
                    Type::Unknown
                }
            },
            receiver if Self::fixed_field_type(receiver, name).is_some() => {
                self.checked_fixed_field(receiver, name, span)
            }
            Type::Module(exports) => match exports.get(&name) {
                Some(export) => self.module_export_value_type(export, span),
                None => {
                    self.error(
                        span,
                        "unknown export on known module contract",
                        DiagnosticCode::CheckUnknownField,
                    );
                    Type::Unknown
                }
            },
            Type::Any => {
                self.reject_dynamic_use("a field receiver", None, arena.arena.expr_span(base));
                Type::Unknown
            }
            Type::DynamicModule => Type::Any,
            Type::Unknown => Type::Unknown,
            _ => {
                self.error(
                    span,
                    "field access requires a record-like value",
                    DiagnosticCode::CheckFieldAccess,
                );
                Type::Unknown
            }
        }
    }

    fn check_env_typed_field_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: ExprId,
        span: Span,
    ) -> Option<Type> {
        let _ = source;
        let base_expr = arena.arena.expr(base);
        let ArenaExprKind::Field {
            base: namespace,
            name,
        } = &base_expr.kind
        else {
            return None;
        };
        let namespace_kind = arena.arena.expr_kind(*namespace);
        if !matches!(&namespace_kind, ArenaExprKind::Ident(module) if module == "env") {
            return None;
        }
        if self.boundary.in_pure {
            self.error(
                span,
                "environment lookup is not allowed in pure functions",
                DiagnosticCode::CheckPureEffect,
            );
        }
        Some(match name.as_str().as_str() {
            "Str" => Type::Result(Box::new(Type::Str), Box::new(Type::Error)),
            "Path" => Type::Result(Box::new(Type::Path), Box::new(Type::Error)),
            "PathList" => Type::Result(
                Box::new(Type::List(Box::new(Type::Path))),
                Box::new(Type::Error),
            ),
            _ => {
                self.error(
                    base_expr.span,
                    "unknown env namespace",
                    DiagnosticCode::CheckUnknownEnvNamespace,
                );
                Type::Unknown
            }
        })
    }

    fn checked_postfix_receiver(&mut self, ty: Type, guarded: bool, span: Span) -> (Type, bool) {
        // Indexing and slicing are operations of the base type.
        if !guarded {
            return (ty.into_unvalidated(), false);
        }
        match ty {
            Type::Optional(inner) if inner.validated().is_some() => {
                (inner.into_unvalidated(), true)
            }
            Type::Optional(inner) => (*inner, true),
            Type::Any => {
                self.reject_dynamic_use("a guarded receiver", None, span);
                (Type::Unknown, false)
            }
            Type::Result(_, _) => {
                let held = self.check_propagation(&ty, span);
                // One `?[` is one hop: the propagation. An optional the
                // `Result` held is still unguarded.
                if matches!(held, Type::Optional(_)) {
                    self.error(
                        span,
                        "Result propagation leaves an Optional receiver; guard the next hop explicitly",
                        DiagnosticCode::CheckNullSafeIndex,
                    );
                    return (Type::Unknown, false);
                }
                (held, false)
            }
            _ => {
                self.error(
                    span,
                    "guarded indexing requires a checked Optional or Result receiver",
                    DiagnosticCode::CheckNullSafeIndex,
                );
                (Type::Unknown, false)
            }
        }
    }

    fn lift_postfix_type(ty: Type, lift: bool) -> Type {
        if lift && !matches!(ty, Type::Optional(_)) {
            Type::Optional(Box::new(ty))
        } else {
            ty
        }
    }

    fn key_validation_boundary(&mut self, span: Span) -> crate::sema::wrapper_operation::WrapperBoundary<Type> {
        use crate::sema::wrapper_operation::{WrapperBoundary, WrapperGroupRef};
        if self.boundary.retry_attempt_depth > 0 { return WrapperBoundary::Captured; }
        match self.boundary.current_return.clone() {
            Some(super::ReturnContext::Function(ty)) => {
                if let Some(owner) = self.inferred_return_proc_owner() {
                    match self.type_constraints.ensure_proc_completion_group(owner, owner.body, self.callable_solver_level()) {
                        Ok((group, returned)) => WrapperBoundary::ProcCompletion { returned, group: WrapperGroupRef::Source(group) },
                        Err(error) => {
                            self.error(span, &format!("proc completion wrapper failed: {error}"), DiagnosticCode::CheckLocalInference);
                            WrapperBoundary::TopLevel
                        }
                    }
                } else {
                    let returned = if ty == Type::Unknown { self.fresh_wrapper_type(span) } else { ty };
                    if self.declared_error_effect_carries_index_failure() { WrapperBoundary::ErrorReturn(returned) } else { WrapperBoundary::Return(returned) }
                }
            }
            Some(super::ReturnContext::Producer) => WrapperBoundary::Producer,
            None => WrapperBoundary::TopLevel,
        }
    }

    pub(super) fn inferred_return_proc_owner(&self) -> Option<super::EffectDeclarationId> {
        self.boundary.effect_owner.filter(|owner| {
            !self.boundary.in_test && self.declaration_inference.pending(super::FunctionDeclarationId::new(*owner))
                .is_some_and(|pending| pending.kind() == crate::sema::types::CallableKind::Proc && pending.return_authority == super::TypeAuthority::Inferred)
        })
    }

    fn key_validation_failure_is_fatal(&self) -> bool {
        if self.boundary.retry_attempt_depth > 0 || self.boundary.in_pure { return false; }
        matches!(self.boundary.current_return, Some(super::ReturnContext::Function(_)))
            && self.inferred_return_proc_owner().is_none()
            && !self.declared_error_effect_carries_index_failure()
    }

    pub(super) fn record_uint_key_site(&mut self, key_span: Span) {
        if self.boundary.retry_attempt_depth == 0 && self.boundary.in_pure {
            self.key_validation_boundaries.insert(key_span, super::GroundKeyValidationBoundary::PureReturn);
        } else if self.key_validation_failure_is_fatal() {
            self.key_validation_boundaries.insert(key_span, super::GroundKeyValidationBoundary::Fatal);
        } else if self.boundary.retry_attempt_depth == 0 && self.inferred_return_proc_owner().is_some() {
            self.key_validation_boundaries.insert(key_span, super::GroundKeyValidationBoundary::ProcCompletion);
        }
    }

    fn register_key_validation(
        &mut self,
        owner: crate::sema::constraints::CallableApplicationScope,
        operation: crate::sema::constraints::SealedOperationId,
        span: Span,
    ) {
        let boundary = self.key_validation_boundary(span);
        self.register_key_validation_at(owner, operation, boundary, span);
    }

    fn register_key_validation_at(
        &mut self,
        owner: crate::sema::constraints::CallableApplicationScope,
        operation: crate::sema::constraints::SealedOperationId,
        boundary: crate::sema::wrapper_operation::WrapperBoundary<Type>,
        span: Span,
    ) {
        use crate::sema::wrapper_operation::{WrapperOperationRef, WrapperRequirement, WrapperRequirementKind};
        let requirement = WrapperRequirement {
            kind: WrapperRequirementKind::KeyValidation {
                operation: WrapperOperationRef::Source(operation), boundary,
            },
            span,
        };
        if let Err(error) = self.type_constraints.register_source_wrapper(owner, requirement)
            .and_then(|_| self.type_constraints.solve_wrapper_operations())
        {
            self.error(span, &error.to_string(), DiagnosticCode::CheckIndexType);
        }
    }

    pub(super) fn record_map_key_validation(&mut self, receiver: &Type, key: &Type, span: Span) {
        if crate::sema::builtin_templates::registered_uint_map_key(Some(receiver.unvalidated())) { self.record_uint_key_site(span); }
        if !crate::sema::sealed_operation::may_require_uint_key_validation(receiver, key) { return; }
        let owner = self.constraint_scope();
        let operation = crate::sema::sealed_operation::SealedOperation::MapKey { receiver: receiver.clone(), key: key.clone(), span };
        let operation = self.type_constraints.register_source_sealed_operation(owner, operation)
            .and_then(|operation| self.type_constraints.solve_sealed_operations().map(|()| operation));
        match operation {
            Ok(operation) => {
                self.register_key_validation(owner, operation, span);
                if self.boundary.retry_attempt_depth > 0 && let Some(errors) = self.boundary.error_boundary_errors.last_mut() {
                    errors.push((crate::sema::wrapper_operation::WrapperErrorContribution::KeyValidation(crate::sema::wrapper_operation::WrapperOperationRef::Source(operation)), span));
                }
            }
            Err(error) => self.error(span, &error.to_string(), DiagnosticCode::CheckIndexType),
        }
    }

    pub(super) fn record_deferred_proc_map_key_validation(
        &mut self, receiver: &Type, key: &Type, span: Span,
        owner: crate::sema::constraints::CallableApplicationScope,
        declaration: super::EffectDeclarationId, level: u32,
    ) {
        if !crate::sema::sealed_operation::may_require_uint_key_validation(receiver, key) { return; }
        self.key_validation_boundaries.insert(span, super::GroundKeyValidationBoundary::ProcCompletion);
        let operation = crate::sema::sealed_operation::SealedOperation::MapKey { receiver: receiver.clone(), key: key.clone(), span };
        let operation = self.type_constraints.register_source_sealed_operation(owner, operation)
            .and_then(|operation| self.type_constraints.solve_sealed_operations().map(|()| operation));
        match operation {
            Ok(operation) => match self.type_constraints.ensure_proc_completion_group(declaration, declaration.body, level) {
                Ok((group, returned)) => self.register_key_validation_at(owner, operation, crate::sema::wrapper_operation::WrapperBoundary::ProcCompletion { returned, group: crate::sema::wrapper_operation::WrapperGroupRef::Source(group) }, span),
                Err(error) => self.error(span, &format!("proc completion wrapper failed: {error}"), DiagnosticCode::CheckLocalInference),
            },
            Err(error) => self.error(span, &error.to_string(), DiagnosticCode::CheckIndexType),
        }
    }

    fn check_sealed_postfix_operation(
        &mut self,
        span: Span,
        code: DiagnosticCode,
        build: impl FnOnce(Type) -> crate::sema::sealed_operation::SealedOperation<Type>,
    ) -> Type {
        let owner = self.constraint_scope();
        let result = match self.type_constraints.source_sealed_operation(owner, span) {
            Some(operation) => operation.result().expect("postfix operations have a value result").clone(),
            None => {
                let level = self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner))).map_or(0, |declaration| declaration.solver_level());
                self.type_constraints.fresh_at_level(span, level)
            }
        };
        if let Err(error) = self.type_constraints.register_source_sealed_operation(owner, build(result.clone())).and_then(|_| self.type_constraints.solve_sealed_operations()) {
            self.error(span, &error.to_string(), code);
            return Type::Invalid;
        }
        result
    }

    fn check_index_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: ExprId,
        index: ExprId,
        guarded: bool,
        span: Span,
    ) -> Type {
        let base_ty = self.check_expr_arena(arena, source, base, None);
        let index_span = arena.arena.expr_span(index);
        if self.reject_unnarrowed_union(&base_ty, "indexing", span) {
            return Type::Unknown;
        }
        let (base_ty, lift) = self.checked_postfix_receiver(base_ty, guarded, span);
        let Ok(base_ty) = self.resolve_operator_operand(base_ty, span) else { return Type::Invalid };
        if base_ty.contains_inference() {
            let key = self.check_expr_arena(arena, source, index, None);
            let syntax = negative_literal_distance(arena, index).and_then(std::num::NonZeroU32::new)
                .map_or(crate::sema::sealed_operation::IndexSyntax::Ordinary, crate::sema::sealed_operation::IndexSyntax::NegativeLiteral);
            let constant_key = crate::sema::projection::constant_string_key(&arena.arena, &self.prepared_constants, index);
            self.from_end_indexes.remove(&span);
            if matches!(base_ty.unvalidated(), Type::Inference(_) | Type::Map(_, _)) { self.record_uint_key_site(index_span); }
            let result = self.check_sealed_postfix_operation(span, DiagnosticCode::CheckIndexType, |result| crate::sema::sealed_operation::SealedOperation::Index { receiver: base_ty, key, result, syntax, constant_key, span });
            let owner = self.constraint_scope();
            let validation = self.type_constraints.source_sealed_operation(owner, span).and_then(|operation| match operation {
                crate::sema::sealed_operation::SealedOperation::Index { receiver, key, .. }
                    if crate::sema::sealed_operation::may_require_uint_key_validation(receiver, key) => self.type_constraints.source_sealed_operation_id(owner, span),
                _ => None,
            });
            if let Some(operation) = validation {
                self.register_key_validation(owner, operation, span);
                if self.boundary.retry_attempt_depth > 0
                    && let Some(errors) = self.boundary.error_boundary_errors.last_mut()
                {
                    errors.push((crate::sema::wrapper_operation::WrapperErrorContribution::KeyValidation(crate::sema::wrapper_operation::WrapperOperationRef::Source(operation)), span));
                }
            }
            return Self::lift_postfix_type(result, lift);
        }
        let result = match base_ty {
            Type::Map(key, item) => {
                let index_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(index),
                    Some(&key),
                    None,
                );
                self.expect_type(&key, &index_ty, index_span);
                if key.unvalidated() == &Type::UInt { self.record_uint_key_site(index_span); }
                if crate::sema::sealed_operation::requires_uint_key_validation(&Type::Map(key.clone(), item.clone()), &index_ty) {
                    let operation_owner = self.constraint_scope();
                    let operation = crate::sema::sealed_operation::SealedOperation::Index {
                        receiver: Type::Map(key.clone(), item.clone()),
                        key: index_ty.clone(),
                        result: (*item).clone(),
                        syntax: negative_literal_distance(arena, index).and_then(std::num::NonZeroU32::new)
                            .map_or(crate::sema::sealed_operation::IndexSyntax::Ordinary, crate::sema::sealed_operation::IndexSyntax::NegativeLiteral),
                        constant_key: crate::sema::projection::constant_string_key(&arena.arena, &self.prepared_constants, index),
                        span,
                    };
                    let operation = self.type_constraints.register_source_sealed_operation(operation_owner, operation)
                        .and_then(|operation| self.type_constraints.solve_sealed_operations().map(|()| operation));
                    match operation {
                        Ok(operation) => {
                            self.register_key_validation(operation_owner, operation, span);
                            if self.boundary.retry_attempt_depth > 0
                                && let Some(errors) = self.boundary.error_boundary_errors.last_mut()
                            {
                                errors.push((crate::sema::wrapper_operation::WrapperErrorContribution::KeyValidation(crate::sema::wrapper_operation::WrapperOperationRef::Source(operation)), span));
                            }
                        }
                        Err(error) => self.error(span, &error.to_string(), DiagnosticCode::CheckIndexType),
                    }
                }
                *item
            }
            Type::List(item) => {
                let index_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(index),
                    Some(&Type::Int),
                    None,
                );
                self.expect_type(&Type::Int, &index_ty, index_span);
                self.from_end_indexes.remove(&span);
                if let Some(distance) = negative_literal_distance(arena, index) {
                    self.from_end_indexes.insert(span, distance);
                    if let Some(len) = list_literal_len(arena, base)
                        && len < distance as usize
                    {
                        self.error(
                            index_span,
                            &format!(
                                "index -{distance} is out of range for a list of {len} item(s)"
                            ),
                            DiagnosticCode::CheckIndexOutOfRange,
                        );
                    }
                }
                *item
            }
            receiver @ (Type::ErasedRecord | Type::Record(_) | Type::Module(_)) => {
                let index_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(index),
                    Some(&Type::Str),
                    None,
                );
                self.expect_type(&Type::Str, &index_ty, index_span);
                let generic_export = crate::sema::projection::generic_callable_export_for_key(
                    &arena.arena,
                    &self.prepared_constants,
                    &receiver,
                    index,
                );
                if generic_export.is_some() {
                    self.error(
                        span,
                        "generic callable module exports must be called directly",
                        DiagnosticCode::CheckModuleMember,
                    );
                    Type::Unknown
                } else if let Some(projection) = crate::sema::projection::resolve_constant_key_projection(
                    &arena.arena,
                    &self.prepared_constants,
                    base,
                    &receiver,
                    index,
                    crate::sema::projection::ProjectionOperation::Index,
                ) {
                    if let Some(export) = projection.callable.as_ref()
                        && matches!(export, crate::sema::types::ModuleExportType::GenericCallable { .. })
                    {
                        if let Some(alias) = self.resolve_generic_module_callable_alias(
                            arena,
                            projection.receiver,
                            projection.field,
                            export,
                        ) {
                            self.record_selected_function_value(span, &alias.signature);
                            let ty = Type::Function(alias.kind);
                            self.projections.insert(span, projection);
                            ty
                        } else {
                            self.reject_generic_callable_module_value(span)
                        }
                    } else {
                        let ty = projection.value_type.clone();
                        self.projections.insert(span, projection);
                        ty
                    }
                } else {
                    Type::Any
                }
            }
            Type::Any => {
                self.check_expr_arena(arena, source, index, None);
                self.reject_dynamic_use("an index receiver", None, arena.arena.expr_span(base));
                Type::Unknown
            }
            Type::Unknown => {
                self.check_expr_arena(arena, source, index, None);
                Type::Unknown
            }
            Type::Optional(inner) => self.optional_index_error(&inner, span),
            other => self.unsupported_index_error(&other, span),
        };
        Self::lift_postfix_type(result, lift)
    }

    fn check_slice_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        base: ExprId,
        start: Option<ExprId>,
        end: Option<ExprId>,
        guarded: bool,
        span: Span,
    ) -> Type {
        let base_ty = self.check_expr_arena(arena, source, base, None);
        if self.reject_unnarrowed_union(&base_ty, "slicing", span) {
            return Type::Unknown;
        }
        let (base_ty, lift) = self.checked_postfix_receiver(base_ty, guarded, span);
        if let Some(start) = start {
            let ty = self.check_expr_with_schema_arena(
                arena,
                source,
                ArenaExprOrRun::Expr(start),
                Some(&Type::Int),
                None,
            );
            let start_span = arena.arena.expr_span(start);
            self.expect_type(&Type::Int, &ty, start_span);
        }
        if let Some(end) = end {
            let ty = self.check_expr_with_schema_arena(
                arena,
                source,
                ArenaExprOrRun::Expr(end),
                Some(&Type::Int),
                None,
            );
            let end_span = arena.arena.expr_span(end);
            self.expect_type(&Type::Int, &ty, end_span);
        }
        let Ok(base_ty) = self.resolve_operator_operand(base_ty, span) else { return Type::Invalid };
        if base_ty.contains_inference() {
            let bounds = match (start.is_some(), end.is_some()) {
                (false, false) => crate::sema::sealed_operation::SliceBounds::Unbounded,
                (true, false) => crate::sema::sealed_operation::SliceBounds::Start,
                (false, true) => crate::sema::sealed_operation::SliceBounds::End,
                (true, true) => crate::sema::sealed_operation::SliceBounds::Both,
            };
            let result = self.check_sealed_postfix_operation(span, DiagnosticCode::CheckSliceType, |result| crate::sema::sealed_operation::SealedOperation::Slice { receiver: base_ty, result, bounds, span });
            return Self::lift_postfix_type(result, lift);
        }
        let result = match base_ty {
            Type::List(_) => base_ty,
            Type::Str => Type::Str,
            Type::Bytes => Type::Bytes,
            Type::Any => {
                self.reject_dynamic_use("a slice receiver", None, arena.arena.expr_span(base));
                Type::Unknown
            }
            Type::Unknown => Type::Unknown,
            _ => {
                self.error(
                    span,
                    "slicing requires List, Str, or Bytes",
                    DiagnosticCode::CheckSliceType,
                );
                Type::Unknown
            }
        };
        Self::lift_postfix_type(result, lift)
    }
}

fn negative_literal_distance(arena: &ArenaProgram, index: ExprId) -> Option<u32> {
    let ArenaExprKind::Unary {
        op: UnaryOp::Neg,
        expr,
    } = arena.arena.expr_kind(index)
    else {
        return None;
    };
    let ArenaExprKind::Int(literal) = arena.arena.expr_kind(expr) else {
        return None;
    };
    let distance = u32::try_from(arena.arena.int_literal(literal).value()?).ok()?;
    (distance != 0).then_some(distance)
}

fn list_literal_len(arena: &ArenaProgram, base: ExprId) -> Option<usize> {
    let ArenaExprKind::List(items) = arena.arena.expr_kind(base) else {
        return None;
    };
    let mut len = 0;
    for element in arena.arena.list_elements(items) {
        if element.splice_span.is_some() {
            return None;
        }
        len += 1;
    }
    Some(len)
}

#[cfg(test)]
mod optional_fallback_inference_tests {
    use crate::diagnostic::Severity;
    use crate::sema::check::Checker;

    #[test]
    fn null_observation_preserves_generic_identity_and_opaque_result_data() {
        let source = "pure observe(value) { let _ = value != null; value }\nlet number: Int = observe(7)\nlet text: Str = observe(\"kept\")\nlet opaque: Result[Int, Str] = Err(\"kept\")\nlet retained: Result[Int, Str] = observe(opaque)\n";
        let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, source);
        let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
        assert!(errors.is_empty(), "{errors:?}");
        for domain in ["Int", "Str", "Result[Int, Str]"] {
            let source = format!("pure observe(value: {domain}) -> {domain} {{ let _ = value != null; value }}");
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{domain}: {:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), "{domain}: {:?}", checked.diagnostics);
        }
    }

    #[test]
    fn optional_fallback_preserves_nullable_parameters_without_caller_training() {
        let mut failures = Vec::new();
        for (label, source, accepted) in [
            ("typed nonrecursive", "pure fallback(offset: Int?) -> Int { -(offset ?? 0) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present)\nlet zero: Int = fallback(missing)\n", true),
            ("inferred nonrecursive", "pure fallback(offset) { -(offset ?? 0) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present)\nlet zero: Int = fallback(missing)\n", true),
            ("typed recursive", "pure fallback(offset: Int?, depth: Int) -> Int { if depth == 0 { -(offset ?? 0) } else { fallback(offset, depth - 1) } }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present, 2)\nlet zero: Int = fallback(missing, 2)\n", true),
            ("inferred recursive", "pure fallback(offset, depth: Int) { if depth == 0 { -(offset ?? 0) } else { fallback(offset, depth - 1) } }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present, 2)\nlet zero: Int = fallback(missing, 2)\n", true),
            ("inferred nonrecursive null observation", "pure fallback(offset) { let seen = false or offset != null; let _ = seen; -(offset ?? 0) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present)\nlet zero: Int = fallback(missing)\n", true),
            ("inferred recursive null observation", "pure fallback(offset, depth: Int) { let seen = false or offset != null; let _ = seen; if depth == 0 { -(offset ?? 0) } else { fallback(offset, depth - 1) } }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present, 2)\nlet zero: Int = fallback(missing, 2)\n", true),
            ("typed proc", "pure consume(value: Int) -> Int { value }\nproc fallback(offset: Int?) [] -> Result[Int] { let seen = false or offset != null; let _ = seen; consume(-(offset ?? 0)) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present)?\nlet zero: Int = fallback(missing)?\n", true),
            ("inferred proc", "pure consume(value: Int) -> Int { value }\nproc fallback(offset) [] { let seen = false or offset != null; let _ = seen; consume(-(offset ?? 0)) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present)?\nlet zero: Int = fallback(missing)?\n", true),
            ("typed recursive proc", "pure consume(value: Int) -> Int { value }\nproc fallback(offset: Int?, depth: Int) [] -> Result[Int] { let seen = false or offset != null; let _ = seen; if depth == 0 { consume(-(offset ?? 0)) } else { fallback(offset, depth - 1) } }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present, 2)?\nlet zero: Int = fallback(missing, 2)?\n", true),
            ("inferred recursive proc", "pure consume(value: Int) -> Int { value }\nproc fallback(offset, depth: Int) [] { let seen = false or offset != null; let _ = seen; if depth == 0 { consume(-(offset ?? 0)) } else { fallback(offset, depth - 1) } }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = fallback(present, 2)?\nlet zero: Int = fallback(missing, 2)?\n", true),
            ("typed proc recursive relay", "pure consume(value: Int) -> Int { value }\nproc fallback(offset: Int?) [] -> Result[Int] { let seen = false or offset != null; let _ = seen; consume(-(offset ?? 0)) }\nproc absolute(offset: Int?, depth: Int) [] -> Result[Int] { if depth == 0 { fallback(offset) } else { parse(offset, depth - 1) } }\nproc parse(offset: Int?, depth: Int) [] -> Result[Int] { absolute(offset, depth) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = parse(present, 2)?\nlet zero: Int = parse(missing, 2)?\n", true),
            ("inferred proc recursive relay", "pure consume(value: Int) -> Int { value }\nproc fallback(offset) [] { let seen = false or offset != null; let _ = seen; consume(-(offset ?? 0)) }\nproc absolute(offset, depth: Int) [] { if depth == 0 { fallback(offset) } else { parse(offset, depth - 1) } }\nproc parse(offset, depth: Int) [] { absolute(offset, depth) }\nlet present: Int? = 7\nlet missing: Int? = null\nlet number: Int = parse(present, 2)?\nlet zero: Int = parse(missing, 2)?\n", true),
            ("typed null observation with plain success argument", "pure fallback(offset: Int?) -> Int { let seen = offset != null; let _ = seen; -(offset ?? 0) }\nlet number: Int = fallback(7)\nlet zero: Int = fallback(null)\n", true),
            ("inferred null observation with plain success argument", "pure fallback(offset) { let seen = offset != null; let _ = seen; -(offset ?? 0) }\nlet number: Int = fallback(7)\nlet zero: Int = fallback(null)\n", true),
            ("inferred plain success argument without null observation", "pure fallback(offset) { -(offset ?? 0) }\nlet number: Int = fallback(7)\nlet zero: Int = fallback(null)\n", true),
            ("fallback argument retains independent numeric requirements", "pure fallback(offset) { let _ = offset ?? 0; offset + 1 }\nlet number = fallback(7)\n", false),
            ("plain integer fallback is the integer", "pure fallback(offset: Int) -> Int { -(offset ?? 0) }\n", true),
            ("string fallback cannot establish numeric source", "pure fallback(offset) { -(offset ?? \"wrong\") }\nlet present: Str? = \"wrong\"\nlet number = fallback(present)\n", false),
        ] {
            let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if errors.is_empty() != accepted { failures.push(format!("{label}: {errors:?}")); }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn deferred_method_result_fallback_passes_cold_verifier_and_both_routes() {
        let source = "proc apply(value) [] -> Str { value ?? \"\" }\nproc caller(word: Str) [] -> Str { apply(word.byte_slice(0)) }\ntest deferred { assert caller(\"word\") == \"word\"; assert apply(null) == \"\" }\n";
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            "deferred-fallback.xsh",
            crate::loader::entry_source_from_text("deferred-fallback.xsh", source.to_owned()),
            Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        crate::runtime::eval::Evaluator::probe_embedded_module_lowering(&parsed.arena, &checked, source, std::sync::Arc::new(sources.clone()), source_id).unwrap();
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(std::sync::Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("deferred", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn optional_fallback_call_arguments_keep_values_and_wrappers_on_both_routes() {
        let source = "pure is_present(value) { value != null }\npure is_absent(value) { value == null }\npure fallback(value) { value ?? 0 }\npure constant_with_tag(tag) { let _ = tag; fallback(31) }\npure observed(value) { let _ = value != null; value ?? 0 }\npure observe(value) { let _ = value != null; value }\npure retained(value) { let _ = value ?? 0; value }\npure nested(value) { value ?? Ok(0) }\nproc proc_fallback(value) [] { value ?? 0 }\nproc text_fallback(value) [] { value ?? \"kept\" }\ntest arguments {\n  let recovered = fallback\n  assert recovered(37) == 37\n  assert fallback(7) == 7\n  assert fallback(value: 23) == 23\n  assert constant_with_tag(\"kept\") == 31\n  assert fallback(null) == 0\n  assert observed(9) == 9\n  assert observed(null) == 0\n  let present: Int? = 11\n  assert fallback(present) == 11\n  let failure: Result[Int, Str] = Err(\"kept\")\n  let missing: Int? = null\n  assert is_present(7)\n  assert is_present(\"kept\")\n  assert is_present(failure)\n  assert !is_present(missing)\n  assert !is_absent(7)\n  assert is_absent(missing)\n  let success: Result[Int, Str] = Ok(13)\n  assert fallback(failure) == 0\n  assert fallback(success) == 13\n  let optional_result: Result[Int, Str]? = failure\n  assert nested(optional_result) == failure\n  assert observe(7) == 7\n  assert observe(\"kept\") == \"kept\"\n  assert observe(failure) == failure\n  let kept: Int? = retained(17)\n  let absent: Int? = retained(null)\n  assert kept == 17\n  assert absent == null\n  assert proc_fallback(19)? == 19\n  assert proc_fallback(null)? == 0\n  assert text_fallback(null)? == \"kept\"\n}\n";
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            "optional-fallback-arguments.xsh",
            crate::loader::entry_source_from_text("optional-fallback-arguments.xsh", source.to_owned()),
            Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(std::sync::Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("arguments", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty() && result.output.traceback.is_none(), "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
        }
    }
}

#[cfg(test)]
mod null_comparison_inference_tests {
    use crate::diagnostic::Severity;
    use crate::sema::check::Checker;

    #[test]
    fn null_comparisons_preserve_generic_identity_on_either_side() {
        let mut failures = Vec::new();
        for comparison in ["value == null", "null == value", "value != null", "null != value"] {
            let generic = format!("pure observe(value) {{ let _ = {comparison}; value }}\nlet number: Int = observe(7)\nlet text: Str = observe(\"kept\")\nlet opaque: Result[Int, Str] = Err(\"retained\")\nlet retained: Result[Int, Str] = observe(opaque)\n");
            let optional = format!("pure observe(value: Int?) -> Int? {{ let _ = {comparison}; value }}\nlet present: Int? = observe(7)\nlet missing: Int? = observe(null)\n");
            let dynamic = format!("let value: Any = 7\nlet observed: Bool = {comparison}\n");
            let dynamic_result = format!("pure observe(value) {{ let _ = {comparison}; value }}\nlet dynamic: Any = 7\nlet number: Int = observe(dynamic)\n");
            let mut cases = vec![("generic", generic, true), ("optional", optional, true), ("Any comparison", dynamic, true), ("Any result authority", dynamic_result, false)];
            for domain in ["Int", "Str", "Result[Int, Str]"] {
                cases.push((domain, format!("pure observe(value: {domain}) -> {domain} {{ let _ = {comparison}; value }}\n"), false));
            }
            for (label, source, accepted) in cases {
                let parsed = crate::syntax::parser::Parser::parse_source_arena_only(crate::source::SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{comparison} / {label}: {:?}", parsed.diagnostics);
                let checked = Checker::check_arena(&parsed.arena, &source);
                let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
                if errors.is_empty() != accepted {
                    failures.push(format!("{comparison} / {label}: {errors:?}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn null_comparison_observers_keep_values_and_results_on_both_routes() {
        let mut source = String::new();
        for (name, comparison) in [("eq_right", "value == null"), ("eq_left", "null == value"), ("ne_right", "value != null"), ("ne_left", "null != value")] {
            source.push_str(&format!("pure {name}(value) {{ {comparison} }}\npure observe_{name}(value) {{ let _ = {comparison}; value }}\n"));
        }
        source.push_str("test observers {\nlet opaque: Result[Int, Str] = Err(\"retained\")\nlet present: Int? = 7\nlet missing: Int? = null\n");
        for name in ["eq_right", "eq_left", "ne_right", "ne_left"] {
            let equal = name.starts_with("eq_");
            source.push_str(&format!("assert {name}(7) == {}\nassert {name}(\"kept\") == {}\nassert {name}(opaque) == {}\nassert {name}(present) == {}\nassert {name}(missing) == {equal}\nassert observe_{name}(7) == 7\nassert observe_{name}(\"kept\") == \"kept\"\nassert observe_{name}(opaque) == opaque\nlet kept_{name}: Int? = observe_{name}(present)\nlet absent_{name}: Int? = observe_{name}(missing)\nassert kept_{name} == 7\nassert absent_{name} == null\n", !equal, !equal, !equal, !equal));
        }
        source.push_str("}\n");
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            "null-comparison-observers.xsh",
            crate::loader::entry_source_from_text("null-comparison-observers.xsh", source),
            Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(std::sync::Arc::new(parsed.arena), source_id, checked).unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("observers", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty() && result.output.traceback.is_none(), "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
        }
    }
}

#[cfg(test)]
mod arena_tests {
    use super::Checker;
    use crate::sema::check::{CheckOptions, ResolvedBindings};
    use crate::source::SourceId;
    use crate::syntax::arena::{ArenaExprOrRun, ArenaProgram, ArenaStmtKind};
    use crate::syntax::parser::Parser;

    fn parse(source: &str) -> ArenaProgram {
        Parser::parse_source_arena_only(SourceId::new(0), source).arena
    }

    /// Find the initializer expression of the first top-level `let`/`var`.
    fn first_binding_initializer(program: &ArenaProgram) -> crate::syntax::arena::ExprId {
        for id in program.arena.stmt_ids(program.statements) {
            let stmt = program.arena.stmt(id);
            let initializer = match stmt.kind {
                ArenaStmtKind::Let { initializer, .. }
                | ArenaStmtKind::Const { initializer, .. }
                | ArenaStmtKind::Var { initializer, .. } => initializer,
                _ => continue,
            };
            if let ArenaExprOrRun::Expr(expr_id) = initializer {
                return expr_id;
            }
        }
        panic!("no top-level `let`/`var` with a plain expression initializer");
    }

    /// Smoke-check `check_expr_arena` on the first binding's initializer.
    fn assert_arena_matches_raised(source: &str) {
        let program = parse(source);
        let id = first_binding_initializer(&program);

        program.symbol_owner().with_current(|| {
            let mut native = Checker::new(CheckOptions::default());
            native.resolved_bindings = std::sync::Arc::new(super::super::ResolvedBindings::collect(&program));
            let _ = native.check_expr_arena(&program, source, id, None);
        });
    }

    /// Smoke-check statement sequences through `check_stmt_arena`.
    /// Running the whole sequence (not just one statement) lets earlier
    /// statements build the scope/bindings later ones need.
    fn assert_stmts_arena_match_raised(source: &str) {
        let program = parse(source);
        let stmt_ids: Vec<_> = program.arena.stmt_ids(program.statements).collect();
        assert!(
            !stmt_ids.is_empty(),
            "no top-level statements in: {source:?}"
        );

        program.symbol_owner().with_current(|| {
            let mut native = Checker::new(CheckOptions::default());
            native.resolved_bindings = std::sync::Arc::new(super::super::ResolvedBindings::collect(&program));
            for &id in &stmt_ids {
                native.check_stmt_arena(&program, source, id);
            }
        });
    }

    #[test]
    fn missing_implicit_item_identity_reports_unresolved_item() {
        let source = "let values = [1] |> map .\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = parsed.arena;
        let item = program
            .arena
            .source_rows()
            .expr_ids(SourceId::new(0))
            .find(|&expression| {
                matches!(
                    program.arena.expr_kind(expression),
                    crate::syntax::arena::ArenaExprKind::Item
                )
            })
            .unwrap();

        program.symbol_owner().with_current(|| {
            let mut checker = Checker::new(CheckOptions::default());
            checker.resolved_bindings = std::sync::Arc::new(ResolvedBindings::collect(&program));
            checker.boundary.item_frames.push(super::super::ItemFrame::Implicit {
                ty: crate::sema::types::Type::Int,
                used: false,
                stage: true,
            });

            let ty = checker.check_item_arena(&program, item, program.arena.expr_span(item));

            assert_eq!(ty, crate::sema::types::Type::Unknown);
            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckUnresolvedName)
            }));
        });
    }

    #[test]
    fn stmt_let_var_assign() {
        assert_stmts_arena_match_raised("let x = 1\nlet y = x + 1");
        assert_stmts_arena_match_raised("var x = 1\nx = 2");
        assert_stmts_arena_match_raised("var x = 1\nx += 2");
        assert_stmts_arena_match_raised("var x = 1.0\nx *= 2.0");
        assert_stmts_arena_match_raised("let {name, version, ..} = {name: \"a\", version: \"b\"}");
        assert_stmts_arena_match_raised("x = 1");
        assert_stmts_arena_match_raised("let x: Int = \"not an int\"");
    }

    #[test]
    fn stmt_return_yield_defer_break_continue_expr() {
        assert_stmts_arena_match_raised("return 1");
        assert_stmts_arena_match_raised("yield 1");
        assert_stmts_arena_match_raised("defer close()");
        assert_stmts_arena_match_raised("break");
        assert_stmts_arena_match_raised("continue");
        assert_stmts_arena_match_raised("1 + 1");
        assert_stmts_arena_match_raised("let x = []\nprint x");
    }

    #[test]
    fn stmt_loop_and_retry_bodies_use_native_block_checking() {
        assert_stmts_arena_match_raised("let x = loop {\n  let y = 1\n  break y\n}");
        assert_stmts_arena_match_raised("let x = loop {\n  1\n}");
        assert_stmts_arena_match_raised("let x = retry [] {\n  let y = 1\n  y\n}");
        assert_stmts_arena_match_raised("let x = retry [1s] {\n  Ok(1)\n}");
    }

    #[test]
    fn stmt_control_flow() {
        assert_stmts_arena_match_raised(
            "let x = 1\nif x > 0 {\n  let y = 1\n} else {\n  let y = 2\n}",
        );
        assert_stmts_arena_match_raised("if 1 > 0 {\n  let y = 1\n}");
        assert_stmts_arena_match_raised(
            "let x: Optional[Int] = null\nif x != null {\n  let y = x\n}",
        );
        assert_stmts_arena_match_raised("var x = 0\nwhile x < 3 {\n  x += 1\n}");
        assert_stmts_arena_match_raised("for i in [1, 2, 3] {\n  let y = i\n}");
        assert_stmts_arena_match_raised("guard let x = Ok(1) else {\n  let z = 1\n}\nlet y = x");
        assert_stmts_arena_match_raised(
            "guard let x = Ok(1) else { |e|\n  let z = e\n}\nlet y = x",
        );
        assert_stmts_arena_match_raised("var x = 1\nx = 2 when x == 1");
        assert_stmts_arena_match_raised("var x = 1\nx = 2 unless x == 1");
    }

    #[test]
    fn stmt_bare_loop_statement() {
        // `ArenaStmtKind::Loop` (a bare `loop { }` statement) is a distinct
        // node from `ArenaExprKind::Loop` (`let x = loop { }`), already
        // covered by stmt_loop_and_retry_bodies_use_native_block_checking.
        assert_stmts_arena_match_raised("loop {\n  break\n}");
        assert_stmts_arena_match_raised("loop {\n  1\n}");
    }

    #[test]
    fn stmt_commands_and_tail_bare_ident() {
        assert_stmts_arena_match_raised("print \"hello\"");
        assert_stmts_arena_match_raised("print ${1 + 2}");
        assert_stmts_arena_match_raised("print bad_ident");
        assert_stmts_arena_match_raised("cd (p\"/tmp\") {\n  print \"in tmp\"\n}");
        assert_stmts_arena_match_raised("env ({\n  FOO: \"bar\",\n}) {\n  print \"in env\"\n}");
        assert_stmts_arena_match_raised("run false");
        assert_stmts_arena_match_raised("git status");
        assert_stmts_arena_match_raised("some_unresolved_bareword");
        assert_stmts_arena_match_raised("let x = 1\nprint x");
    }

    #[test]
    fn stmt_declarations() {
        assert_stmts_arena_match_raised("type PackageName = Str");
        assert_stmts_arena_match_raised("type Metric = {ratio: Float, samples: List[Float]}");
        assert_stmts_arena_match_raised("type Metric = {}");
        assert_stmts_arena_match_raised("enum Kind { A, B, C }");
        assert_stmts_arena_match_raised(
            "error FsError = NotFound(file: Path) : NotFound | PermissionDenied(file: Path, op: Str) : PermissionDenied",
        );
        assert_stmts_arena_match_raised("use env");
        assert_stmts_arena_match_raised("use env as e");
        assert_stmts_arena_match_raised("use totally_unknown_module_xyz");
        assert_stmts_arena_match_raised("export let x = 1");
        assert_stmts_arena_match_raised("export let {a, b} = {a: 1, b: 2}");
    }

    #[test]
    fn stmt_function_and_signal_hook_declarations() {
        assert_stmts_arena_match_raised("proc greet(name: Str) -> Result[Unit] {\n  print name\n}");
        assert_stmts_arena_match_raised("pure add(a: Int, b: Int = 1) -> Int {\n  a + b\n}");
        assert_stmts_arena_match_raised(
            "stream nums() -> Stream[Int] {\n  for n in [1, 2, 3] {\n    yield n\n  }\n  return\n}",
        );
        assert_stmts_arena_match_raised("pure bad_return() -> Int {\n  \"not an int\"\n}");
        assert_stmts_arena_match_raised(
            "pure missing_return(x: Int) -> Int {\n  if x > 0 {\n    return 1\n  }\n}",
        );
        assert_stmts_arena_match_raised("on SIGINT [] {\n  print \"bye\"\n}");
        assert_stmts_arena_match_raised("on NOT_A_REAL_SIGNAL [] {\n  print \"bye\"\n}");
    }

    #[test]
    fn literals_and_arithmetic() {
        assert_arena_matches_raised("let x = 1 + 2 * 3");
        assert_arena_matches_raised("let x = 1.5 + 2.5");
        assert_arena_matches_raised("let x = \"a\" + \"b\"");
        assert_arena_matches_raised("let x = 1 + \"b\"");
        assert_arena_matches_raised("let x = -1");
        assert_arena_matches_raised("let x = !true");
    }

    #[test]
    fn fmt_string_and_display() {
        assert_arena_matches_raised("let x = \"value: ${1 + 2}\"");
        assert_arena_matches_raised("let x = \"bad: ${[1, 2]}\"");
    }

    #[test]
    fn list_and_record() {
        assert_arena_matches_raised("let x = [1, 2, 3]");
        assert_arena_matches_raised("let x = [1, \"a\"]");
        assert_arena_matches_raised("let x = {a: 1, b: \"two\"}");
        assert_arena_matches_raised("let x = {a: 1, a: 2}");
    }

    #[test]
    fn field_index_slice_env() {
        assert_arena_matches_raised("let x = {a: 1}.a");
        assert_arena_matches_raised("let x = [1, 2, 3][0]");
        assert_arena_matches_raised("let x = [1, 2, 3][0:1]");
        assert_arena_matches_raised("let x = env.PATH");
        assert_arena_matches_raised("let x = env.Str.HOME");
    }

    #[test]
    fn inferred_receiver_field_projection_retains_its_selected_field() {
        use crate::sema::types::Type;
        use std::collections::BTreeMap;

        let source = "pure select(value) { value.name }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = parsed.arena;
        let (field, base, name) = program
            .arena
            .source_rows()
            .expr_ids(SourceId::new(0))
            .find_map(|id| match program.arena.expr_kind(id) {
                crate::syntax::arena::ArenaExprKind::Field { base, name } => {
                    Some((id, base, name))
                }
                _ => None,
            })
            .expect("field projection in function body");
        let span = program.arena.expr_span(base);

        program.symbol_owner().with_current(|| {
            let resolved_bindings = std::sync::Arc::new(ResolvedBindings::collect(&program));
            let binding_id = resolved_bindings
                .expressions
                .get(&base)
                .copied()
                .expect("function parameter binding");
            let binding_name = crate::symbol::Name::intern("value");
            let mut checker = Checker::new(CheckOptions::default());
            checker.resolved_bindings = std::sync::Arc::clone(&resolved_bindings);
            let receiver = checker.type_constraints.fresh_at_level(span, 1);
            let mut binding = super::super::Binding::new(receiver.clone(), false);
            binding.id = Some(binding_id);
            checker.scopes[0].insert(binding_name, binding);

            let projected = checker.check_expr_arena(&program, source, field, None);
            assert!(matches!(projected, Type::Inference(_)), "{projected}");
            assert!(checker.diagnostics.is_empty(), "{:?}", checker.diagnostics);

            let actual = Type::Record(crate::sema::types::Composite::new(BTreeMap::from([
                (name, Type::Int),
                (crate::symbol::Name::intern("extra"), Type::Str),
            ])));
            checker
                .type_constraints
                .constrain(&receiver, &actual, span)
                .unwrap();
            checker.type_constraints.solve_sealed_operations().unwrap();
            assert_eq!(
                checker.type_constraints.resolve(&projected).unwrap(),
                Type::Int
            );

            let missing = Type::Record(crate::sema::types::Composite::new(BTreeMap::from([(
                crate::symbol::Name::intern("extra"),
                Type::Str,
            )])));
            checker.expect_type(&receiver, &missing, span);
            assert_eq!(
                checker.diagnostics.last().and_then(|diagnostic| diagnostic.code),
                Some(crate::diagnostic::DiagnosticCode::CheckTypeMismatch)
            );
            assert!(checker.diagnostics.last().is_some_and(|diagnostic| {
                diagnostic.labels.iter().any(|label| {
                    label.style == crate::diagnostic::LabelStyle::Primary
                        && label.message.as_deref().is_some_and(|message| {
                            message.contains("expected") && message.contains("found")
                        })
                })
            }));

            let mut dynamic_checker = Checker::new(CheckOptions::default());
            dynamic_checker.resolved_bindings = std::sync::Arc::clone(&resolved_bindings);
            let dynamic_receiver = dynamic_checker.type_constraints.fresh_at_level(span, 1);
            dynamic_checker
                .type_constraints
                .constrain_annotation(&dynamic_receiver, &Type::Any, span)
                .unwrap();
            let mut dynamic_binding =
                super::super::Binding::new(dynamic_receiver, false);
            dynamic_binding.id = Some(binding_id);
            dynamic_checker
                .scopes[0]
                .insert(binding_name, dynamic_binding);
            assert_eq!(
                dynamic_checker.check_expr_arena(&program, source, field, None),
                Type::Unknown
            );
            assert!(dynamic_checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckDynamicBoundary)
            }));
        });
    }

    #[test]
    fn pure_name_of_projects_different_record_shapes() {
        let source = r#"
pure name_of(value) { value.name }
let package_name: Str = name_of({name: "package", version: "1.0"})
let enabled: Bool = name_of({name: true, version: 2})
"#;
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = parsed.arena;

        program.symbol_owner().with_current(|| {
            let checked = Checker::check_arena(&program, source);
            assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        });
    }

    #[test]
    fn if_expr_and_try_and_require() {
        assert_arena_matches_raised("let x = if true { 1 } else { 2 }");
        assert_arena_matches_raised("let x = (env.Str.HOME)?");
        assert_arena_matches_raised("let x = require({a: 1}, {a: Int})");
    }

    #[test]
    fn unresolved_name_reports_identically() {
        assert_arena_matches_raised("let x = totally_unresolved_name");
    }

    #[test]
    fn structured_pipeline_is_native() {
        assert_arena_matches_raised("let x = [1, 2, 3] |> map { . + 1 }");
        assert_arena_matches_raised("let x = \"a\\nb\" |> text.lines() |> count()");
    }

    #[test]
    fn run_spawn_wait_are_native() {
        assert_stmts_arena_match_raised("let x = run true");
        assert_stmts_arena_match_raised("let x = spawn run true");
        assert_stmts_arena_match_raised("let x = spawn run true | run false");
        assert_stmts_arena_match_raised("let x = spawn 1");
        assert_stmts_arena_match_raised("let x = wait 1");
        assert_stmts_arena_match_raised("let h = spawn run true\nlet s = wait h");
        assert_stmts_arena_match_raised("let hs = [spawn run true]\nlet ss = wait hs");
        assert_stmts_arena_match_raised("run false ?");
        assert_stmts_arena_match_raised("pure f() -> Int {\n  run true\n  1\n}");
    }

    #[test]
    fn comprehensions() {
        assert_arena_matches_raised("let x = [i for i in [1, 2, 3]]");
        assert_arena_matches_raised("let x = [i for i in [1, 2, 3] if i > 1]");
        assert_arena_matches_raised("let x = [i + 1 for i in totally_unresolved_iter]");
        assert_arena_matches_raised("let x = {\"k\": n for n in [1, 2, 3]}");
        assert_arena_matches_raised("let x = {[n]: n for n in [1, 2, 3]}");
        assert_arena_matches_raised("let x = [{a} for a in [{a: 1}]]");
    }

    #[test]
    fn match_expr_and_patterns() {
        assert_arena_matches_raised("let x = match 1 { 1 => 2, else => 3 }");
        assert_arena_matches_raised("let x = match 1 { n => n + 1 }");
        assert_arena_matches_raised("let x = match Ok(1) { Ok(n) => n, Err(e) => 0 }");
        assert_arena_matches_raised("let x = match 1 { n if n > 0 => 1, else => 2 }");
        assert_arena_matches_raised("let x = match {a: 1} { {a: n} => n, else => 0 }");
        assert_arena_matches_raised("let x = match 1 { 1 | 2 => 10, else => 20 }");
        assert_arena_matches_raised("let x = match unresolved_val { SomeVariant(y) => y, else => 0 }");
    }

    #[test]
    fn call_constructors_and_unresolved_names() {
        assert_arena_matches_raised("let x = Ok(1)");
        assert_arena_matches_raised("let x = Err(\"boom\")");
        assert_arena_matches_raised("let x = Error(kind: \"x\")");
        assert_arena_matches_raised("let x = ProcessError()");
        assert_arena_matches_raised("let x = env(\"HOME\")");
        assert_arena_matches_raised("let x = Path(\"a/b\")");
        assert_arena_matches_raised("let x = range(1, 10)");
        assert_arena_matches_raised("let x = totally_unresolved_call(1, 2)");
    }

    #[test]
    fn call_error_variant_constructor() {
        assert_arena_matches_raised("let x = ProcessError.NotFound(message: \"boom\")");
        assert_arena_matches_raised(
            "let x = ProcessError.NotFound(message: \"boom\", status: null)",
        );
        assert_arena_matches_raised("let x = ProcessError.Unknown(message: \"boom\")");
    }

    #[test]
    fn call_module_apis_and_static_introspection() {
        assert_arena_matches_raised("let x = json.encode({a: 1, b: \"two\"})");
        assert_arena_matches_raised("let x = json.encode({a: 1}, pretty: true)");
        assert_arena_matches_raised("let x = record.require({a: 1}, {a: \"Str\"})");
        assert_arena_matches_raised(
            "let x = cli.parse(args, {root: {kind: \"Path\", default: Path(\"dest\")}, verbose: {kind: \"Bool\", default: false}})",
        );
    }

    #[test]
    fn call_method_dispatch_and_path_constructor_method() {
        // These exercise check_call_arena's method.rs-backed paths
        // (check_registered_method_arena/check_method_dispatch_arena) —
        // Path(...)-constructor methods, plain-value methods across several
        // receiver types (str/list/map get-with-fallback/int/proc-call), and
        // the `?.`-callee method-dispatch path.
        assert_arena_matches_raised("let x = Path.parse_bytes(b\"abc\")");
        assert_arena_matches_raised("let x = \"hello\".upper()");
        assert_arena_matches_raised("let x = [1, 2, 3].len()");
        assert_arena_matches_raised("let x = [1, 2, 3].get(0)");
        assert_arena_matches_raised("let x = [1, 2, 3].get(0, 99)");
        assert_arena_matches_raised("let x = {a: 1}.get(\"a\")");
        assert_arena_matches_raised("let x = maybe_undefined?.foo()");
    }
}
