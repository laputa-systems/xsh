use std::collections::BTreeSet;
use xsh::diagnostic::{Diagnostic, DiagnosticCode, FixHint, Label};
use xsh::frontend::check::{CheckBundleView, CheckOptions, CheckOutput, Type};
use xsh::frontend::source::Span;
use xsh::frontend::symbols::Name;
use xsh::frontend::syntax::arena::{
    ArenaBindingTargetKind, ArenaCallArgKind, ArenaChild, ArenaExprKind, ArenaExprOrRun,
    ArenaProgram, ArenaStmtKind, ExprId,
};
use xsh::frontend::syntax::node::BinaryOp;

/// Eliminate a closed, straight-line fallible helper at its sole eager fallback
/// use. Restricting the body to immutable locals and scalar methods excludes
/// captures, callable defaults, resource escape, and lexical control transfers.
pub(super) fn lint_try_capture_helpers(
    view: &CheckBundleView<'_>,
    source: &str,
    check_original: Option<std::sync::Arc<CheckOutput>>,
) -> Vec<Diagnostic> {
    let program = view.program();
    let Some(checked_before) = check_original else {
        return Vec::new();
    };
    if !checked_before.diagnostics.is_empty() {
        return Vec::new();
    }
    let statements = view.statement_ids().collect::<Vec<_>>();
    let Some((source_id, effect_body_spans)) = super::probes::checked_source_effect_bodies(
        program,
        statements.iter().copied(),
        source,
    ) else {
        return Vec::new();
    };
    if !super::probes::checked_effect_facts_cover_source(
        &checked_before,
        source_id,
        &effect_body_spans,
    ) {
        return Vec::new();
    }
    let mut before_snapshot: Option<super::probes::LintProbeSnapshot> = None;
    let mut diagnostics = Vec::new();
    for pair in statements.windows(2) {
        let definition = program.arena.stmt(pair[0]);
        let ArenaStmtKind::ProcDef(id) = definition.kind else {
            continue;
        };
        let helper = program.arena.function_def(id);
        if helper.test_declaration
            || helper.name == "main"
            || !helper.params.is_empty()
            || helper.return_ty_defaulted
        {
            continue;
        }
        let use_statement = program.arena.stmt(pair[1]);
        let ArenaStmtKind::Let {
            initializer: ArenaExprOrRun::Expr(initializer),
            ..
        } = use_statement.kind
        else {
            continue;
        };
        let ArenaExprKind::Binary {
            op: BinaryOp::ResultFallback,
            left: call,
            right: fallback,
        } = program.arena.expr(initializer).kind
        else {
            continue;
        };
        let ArenaExprKind::Call { callee, args } = program.arena.expr(call).kind else {
            continue;
        };
        if !args.is_empty()
            || !matches!(program.arena.expr(callee).kind, ArenaExprKind::Ident(name) if name == helper.name)
        {
            continue;
        }
        if !matches!(
            program.arena.expr(fallback).kind,
            ArenaExprKind::Int(_)
                | ArenaExprKind::Str(_)
                | ArenaExprKind::Bool(_)
                | ArenaExprKind::Float(_)
                | ArenaExprKind::Duration(_)
        ) {
            continue;
        }
        let Some(definition_text) = source.get(definition.span.range()) else {
            continue;
        };
        let preceding_comment = source
            .get(..definition.span.start())
            .and_then(|text| text.trim_end().lines().last())
            .is_some_and(|line| line.trim_start().starts_with('#'));
        if definition_text.contains('#')
            || preceding_comment
            || name_occurrences(source, &helper.name.as_str()) != 2
        {
            continue;
        }
        if before_snapshot.is_none() {
            let snapshot = super::probes::LintProbeTransport::standalone(
                source_id,
                source,
                CheckOptions::for_execution(),
            );
            if !snapshot.parse_diagnostics.is_empty()
                || snapshot.sources.is_none()
                || !snapshot
                    .checked
                    .as_ref()
                    .is_some_and(|checked| checked.diagnostics.is_empty())
            {
                return Vec::new();
            }
            before_snapshot = Some(snapshot);
        }
        let before_snapshot = before_snapshot.as_ref().expect("initialized above");
        let before = before_snapshot.checked.as_ref().expect("checked above");
        let before_sources = before_snapshot.sources.as_ref().expect("checked above");
        let call_span = program.arena.expr(call).span;
        let Some(Type::Result(ok, error)) = before.expr_types.get(&call_span) else {
            continue;
        };
        if !matches!(
            ok.as_ref(),
            Type::Int | Type::Str | Type::Bool | Type::Float | Type::Duration
        ) || **error != Type::Error
        {
            continue;
        }
        let body = program.arena.block(helper.body);
        let body_span = program.arena.span(body.span);
        if !before.function_effect_facts.iter().any(|(id, fact)| {
            id.body == body_span
                && fact
                    .required
                    .concrete()
                    .ok()
                    .flatten()
                    .zip(fact.effective.concrete().ok().flatten())
                    .is_some_and(|(required, effective)| required == effective)
        }) {
            continue;
        }
        let Some(body_text) = source.get(body_span.range()) else {
            continue;
        };
        let mut locals = BTreeSet::new();
        let mut propagated = false;
        let mut remaining = 128;
        let mut pending = Vec::new();
        let body_statements = program.arena.stmt_ids(body.statements).collect::<Vec<_>>();
        if body_statements.is_empty()
            || !body_statements
                .iter()
                .enumerate()
                .all(|(index, statement)| {
                    let statement = program.arena.stmt(*statement);
                    match statement.kind {
                        ArenaStmtKind::Let {
                            target,
                            ty: None,
                            initializer: ArenaExprOrRun::Expr(value),
                        } if index + 1 < body_statements.len() => {
                            let ArenaBindingTargetKind::Name(name) =
                                program.arena.binding_target(target).kind
                            else {
                                return false;
                            };
                            if name == "_"
                                || !closed_scalar_expression(
                                    program,
                                    before,
                                    value,
                                    &locals,
                                    &mut propagated,
                                    &mut remaining,
                                    &mut pending,
                                )
                            {
                                return false;
                            }
                            locals.insert(name)
                        }
                        ArenaStmtKind::Expr(value) if index + 1 == body_statements.len() => {
                            closed_scalar_expression(
                                program,
                                before,
                                value,
                                &locals,
                                &mut propagated,
                                &mut remaining,
                                &mut pending,
                            )
                        }
                        _ => false,
                    }
                })
            || !propagated
        {
            continue;
        }
        let replacement = format!("try {body_text}");
        let mut rewritten = source.to_owned();
        rewritten.replace_range(call_span.range(), &replacement);
        rewritten.replace_range(definition.span.range(), "");
        let snapshot = super::probes::LintProbeTransport::standalone(
            definition.span.source_id,
            &rewritten,
            CheckOptions::for_execution(),
        );
        if !snapshot.parse_diagnostics.is_empty() {
            continue;
        }
        let Some(after) = snapshot.checked.as_ref() else {
            continue;
        };
        if !after.diagnostics.is_empty() {
            continue;
        }
        let edits = CaptureEdits {
            definition: definition.span,
            call: call_span,
            body: body_span,
            helper: helper.name.as_str().to_string(),
            replacement_len: replacement.len(),
        };
        let Some(after_sources) = snapshot.sources.as_ref() else {
            continue;
        };
        if !same_checked_facts(
            &before_snapshot.program,
            before_sources,
            source,
            &snapshot.program,
            after_sources,
            &rewritten,
            before,
            after,
            &edits,
        ) {
            continue;
        }
        diagnostics.push(Diagnostic::warning("use a local Result capture for this single-use closed helper")
            .with_code(DiagnosticCode::LintPreferTryCapture)
            .with_label(Label::secondary(definition.span, "the body stays at its eager fallback use; the helper trace and traceback frame are removed"))
            .with_fix_hint(FixHint::replacement(call_span, "capture the fallible body locally", replacement))
            .with_fix_hint(FixHint::replacement(definition.span, "remove the private helper with no remaining references", String::new())));
    }
    diagnostics
}

fn name_occurrences(source: &str, name: &str) -> usize {
    let part =
        |character: char| character.is_alphanumeric() || character == '_' || character == '-';
    source
        .match_indices(name)
        .filter(|(index, _)| {
            !source[..*index].chars().next_back().is_some_and(part)
                && !source[*index + name.len()..]
                    .chars()
                    .next()
                    .is_some_and(part)
        })
        .count()
}

fn closed_scalar_expression(
    program: &ArenaProgram,
    checked: &CheckOutput,
    value: ExprId,
    locals: &BTreeSet<Name>,
    propagated: &mut bool,
    remaining: &mut usize,
    pending: &mut Vec<ExprId>,
) -> bool {
    pending.clear();
    pending.push(value);
    let valid = 'walk: {
        while let Some(expr) = pending.pop() {
            if *remaining == 0 {
                break 'walk false;
            }
            *remaining -= 1;
            let kind = program.arena.expr(expr).kind;
            match kind {
                ArenaExprKind::Int(_)
                | ArenaExprKind::Str(_)
                | ArenaExprKind::Bool(_)
                | ArenaExprKind::Float(_)
                | ArenaExprKind::Duration(_)
                | ArenaExprKind::PathStr(_) => continue,
                ArenaExprKind::Ident(name) if locals.contains(&name) => continue,
                ArenaExprKind::Try(_) => {
                    let mut expression_children = 0;
                    let mut unsupported_child = false;
                    program.arena.for_each_expr_child(expr, |child| match child {
                        ArenaChild::Expr(child) => {
                            pending.push(child);
                            expression_children += 1;
                        }
                        ArenaChild::Stmt(_)
                        | ArenaChild::Pattern(_)
                        | ArenaChild::Block(_)
                        | ArenaChild::BindingTarget(_)
                        | ArenaChild::AssignTarget(_)
                        | ArenaChild::TypeExpr(_) => unsupported_child = true,
                    });
                    if unsupported_child || expression_children != 1 {
                        break 'walk false;
                    }
                    *propagated = true;
                }
                ArenaExprKind::Call { callee, args } => {
                    let ArenaExprKind::Field { base, name } = program.arena.expr(callee).kind else {
                        break 'walk false;
                    };
                    let permitted = match checked.expr_types.get(&program.arena.expr(base).span) {
                        Some(Type::Path) => name == "read_text",
                        Some(Type::Str) => {
                            matches!(name.as_str().as_ref(), "trim" | "parse_int")
                        }
                        _ => false,
                    };
                    if !permitted {
                        break 'walk false;
                    }
                    if !program.arena.call_args(args).iter().all(|argument| {
                        matches!(
                            argument.kind,
                            ArenaCallArgKind::Positional(_) | ArenaCallArgKind::Named { .. }
                        )
                    }) {
                        break 'walk false;
                    }

                    let child_start = pending.len();
                    let mut callee_seen = false;
                    let mut unsupported_child = false;
                    program.arena.for_each_expr_child(expr, |child| match child {
                        ArenaChild::Expr(child) if !callee_seen => {
                            callee_seen = true;
                            if child != callee {
                                unsupported_child = true;
                            }
                        }
                        ArenaChild::Expr(child) => pending.push(child),
                        ArenaChild::Stmt(_)
                        | ArenaChild::Pattern(_)
                        | ArenaChild::Block(_)
                        | ArenaChild::BindingTarget(_)
                        | ArenaChild::AssignTarget(_)
                        | ArenaChild::TypeExpr(_) => unsupported_child = true,
                    });
                    if unsupported_child || !callee_seen {
                        break 'walk false;
                    }
                    pending[child_start..].reverse();
                    pending.push(base);
                }
                ArenaExprKind::Null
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
                | ArenaExprKind::Field { .. }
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
                | ArenaExprKind::ResourceScope { .. }
                | ArenaExprKind::Ident(_) => break 'walk false,
            }
        }
        true
    };
    pending.clear();
    valid
}

#[derive(Clone)]
struct CaptureEdits {
    definition: Span,
    call: Span,
    body: Span,
    helper: String,
    replacement_len: usize,
}

impl CaptureEdits {
    fn map(&self, span: Span) -> Option<Span> {
        if span.source_id != self.definition.source_id {
            return Some(span);
        }
        let removed = self.definition.range().len() as isize;
        let total = self.replacement_len as isize - self.call.range().len() as isize - removed;
        if self.body.start() <= span.start() && span.end() <= self.body.end() {
            let delta = self.call.start() as isize - removed + 4 - self.body.start() as isize;
            return Some(Span::new(
                span.source_id,
                span.start().checked_add_signed(delta)?,
                span.end().checked_add_signed(delta)?,
            ));
        }
        if self.definition.start() <= span.start() && span.end() <= self.definition.end() {
            return None;
        }
        if self.call.start() <= span.start() && span.end() <= self.call.end() {
            return (span == self.call).then(|| {
                Span::new(
                    span.source_id,
                    self.call.start() - self.definition.range().len(),
                    self.call.start() - self.definition.range().len() + self.replacement_len,
                )
            });
        }
        let map = |position: usize| {
            let delta = if position >= self.call.end() {
                total
            } else if position >= self.definition.end() {
                -removed
            } else {
                0
            };
            position.checked_add_signed(delta)
        };
        Some(Span::new(
            span.source_id,
            map(span.start())?,
            map(span.end())?,
        ))
    }
}

fn same_checked_facts(
    before_program: &ArenaProgram,
    before_sources: &xsh::frontend::source::SourceMap,
    before_source: &str,
    after_program: &ArenaProgram,
    after_sources: &xsh::frontend::source::SourceMap,
    after_source: &str,
    before: &CheckOutput,
    after: &CheckOutput,
    edits: &CaptureEdits,
) -> bool {
    let shape = |program: &ArenaProgram, ty: &Type| {
        program
            .symbol_owner()
            .with_current(|| super::checked_return_type_shape(ty))
    };
    let source_id = edits.definition.source_id;
    let Some((before_source_id, before_effect_bodies)) = super::probes::checked_source_effect_bodies(
        before_program,
        before_program.arena.stmt_ids(before_program.statements),
        before_source,
    ) else {
        return false;
    };
    let Some((after_source_id, after_effect_bodies)) = super::probes::checked_source_effect_bodies(
        after_program,
        after_program.arena.stmt_ids(after_program.statements),
        after_source,
    ) else {
        return false;
    };
    if before_source_id != source_id || after_source_id != source_id {
        return false;
    }
    let Some(mut before_effects) = super::probes::checked_source_body_contracts(
        before,
        before_program,
        before_sources,
        before_source_id,
        &before_effect_bodies,
    ) else {
        return false;
    };
    let Some(after_effects) = super::probes::checked_source_body_contracts(
        after,
        after_program,
        after_sources,
        after_source_id,
        &after_effect_bodies,
    ) else {
        return false;
    };
    before_effects.retain(|(_, name), _| name != &edits.helper);
    before.expr_types.iter().filter(|(span, _)| span.source_id == source_id).all(|(span, ty)| edits.map(*span).is_none_or(|mapped|
        after.expr_types.get(&mapped).is_some_and(|other| shape(before_program, ty) == shape(after_program, other))))
        && before.local_binding_types.iter().filter(|(span, _)| span.source_id == source_id && !(edits.body.start() <= span.start() && span.end() <= edits.body.end())).all(|(span, ty)| edits.map(*span).is_none_or(|mapped|
            after.local_binding_types.get(&mapped).is_some_and(|other| shape(before_program, ty) == shape(after_program, other))))
        && before.statement_positions.iter().filter(|(span, _)| span.source_id == source_id).all(|(span, position)| edits.map(*span).is_none_or(|mapped| after.statement_positions.get(&mapped) == Some(position)))
        && before_effects.len() == after_effects.len()
        && before_effects.iter().all(|(key, original)| {
            after_effects
                .get(key)
                .is_some_and(|candidate| original.preserved_by(candidate))
        })
}

#[cfg(test)]
#[path = "lint_try_capture_tests.rs"]
mod tests;
