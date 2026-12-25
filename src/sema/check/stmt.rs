#![allow(clippy::single_call_fn)]

use crate::sema::types::Composite;
use super::TagVariantInfo;
use super::expr::{expr_or_run_span_arena, list_literal_is_empty};
use super::{
    AnnotationFact, AnnotationFactKind, BinaryOp, Checker, Diagnostic, FixHint, FxHashSet, Label,
    Name, Span, Type, UnaryOp, command_stmt_asserts_success_arena, command_ty_auto_propagates,
    expr_ty_auto_propagates, normalize_hook_signal, signal_rejection_message,
};
use super::{Binding, TypeDefBody, tail_type_matches_expected};
use crate::diagnostic::DiagnosticCode;
use crate::syntax::arena::{
    ArenaAssignTargetKind, ArenaBindingTargetKind, ArenaChild, ArenaExprKind, ArenaExprOrRun,
    ArenaFunctionDef, ArenaPipeStageKind, ArenaProgram, ArenaRange, ArenaSignalHook, ArenaStmtKind, ArenaSugar,
    AssignTargetId, BindingTargetId, BlockId, DeferTrigger, ExprId, StmtId,
    TypeExprId,
};
use crate::syntax::node::{AssignOp, StreamStageKind};
use rustc_hash::FxHashMap;
#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) use super::proof::{ConditionNarrowings, Narrowing};

/// A field a record pattern names and the record does not have. `shorthand` is
/// a field written without a binding of its own, `{name}`.
struct UnknownDestructuredField {
    name: Name,
    span: Span,
    shorthand: bool,
}

const STREAM_PULL: &str = "pulling a stream that can fail";

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum TailCheckingPurpose { Value, ProcCompletion }

fn tail_block_list_literal_is_empty(arena: &ArenaProgram, block: BlockId) -> Option<bool> {
    let tail = arena.arena.stmt_ids(arena.arena.block(block).statements).last()?;
    match arena.arena.stmt_kind(arena.arena.core_stmt_id(tail)) {
        ArenaStmtKind::Expr(expression) => list_literal_is_empty(arena, expression),
        _ => None,
    }
}

pub(super) fn annotation_type_is_nontrivial(ty: &Type) -> bool {
    matches!(
        ty,
        Type::List(_)
            | Type::Map(_, _)
            | Type::Result(_, _)
            | Type::Optional(_)
            | Type::Command
            | Type::Function(_)
            | Type::Tag(_)
    )
}

/// Proves that a callable body cannot reach its end without returning. A
/// value-position tail is lowered as an implicit return; checked expression
/// types distinguish Result propagation from optional access.
pub(crate) fn block_callable_body_cannot_fall_through_arena(
    arena: &ArenaProgram,
    block_id: BlockId,
    tail_is_value: bool,
    expression_types: &FxHashMap<ExprId, Type>,
    conversions: &FxHashMap<ExprId, super::Conversion>,
    argument_bindings: &BTreeMap<Span, super::CheckedArguments>,
    checked_control_flow: &super::CheckedControlFlowFacts,
    bindings: &super::ResolvedBindings,
) -> bool {
    let cardinality_cache = StreamCardinalityCache::default();
    let facts = FlowFacts {
        expression_types_by_id: Some(expression_types),
        conversions_by_id: Some(conversions),
        builtin_calls: Some(&checked_control_flow.builtin_calls),
        cardinality_preserving_collection_calls: Some(
            &checked_control_flow.cardinality_preserving_collection_calls,
        ),
        argument_bindings: Some(argument_bindings),
        propagating_error_spans: Some(&checked_control_flow.propagating_error_spans),
        latent_stream_error_spans: Some(&checked_control_flow.latent_stream_error_spans),
        fallible_pipeline_stage_spans: Some(&checked_control_flow.fallible_pipeline_stage_spans),
        propagating_stage_callback_spans: Some(
            &checked_control_flow.propagating_stage_callback_spans,
        ),
        exhaustive_match_spans: Some(&checked_control_flow.exhaustive_match_spans),
        cardinality_cache: Some(&cardinality_cache),
        bindings: Some(bindings),
        ..FlowFacts::AST_ONLY
    };
    tail_is_value
        || (checked_control_flow.is_complete()
            && !block_control_flow(arena, block_id, &facts).completes)
}

#[derive(Clone, Copy, Debug, Default)]
struct ControlFlow {
    breaks_target: bool,
    continues_target: bool,
    exits: bool,
    propagates: bool,
    completes: bool,
}

#[derive(Clone, Copy, Default)]
struct FlowFacts<'a> {
    bindings: Option<&'a super::ResolvedBindings>,
    expression_types: Option<&'a BTreeMap<Span, Type>>,
    checker_expression_types: Option<&'a super::fact_slots::ExpressionTypes>,
    expression_types_by_id: Option<&'a FxHashMap<ExprId, Type>>,
    conversions: Option<&'a BTreeMap<Span, super::Conversion>>,
    conversions_by_id: Option<&'a FxHashMap<ExprId, super::Conversion>>,
    builtin_calls: Option<&'a BTreeMap<Span, super::CheckedBuiltinCall>>,
    cardinality_preserving_collection_calls: Option<&'a BTreeSet<Span>>,
    argument_bindings: Option<&'a BTreeMap<Span, super::CheckedArguments>>,
    propagating_error_spans: Option<&'a BTreeSet<Span>>,
    checker_propagating_error_spans: Option<&'a super::fact_slots::ExpressionSpans>,
    latent_stream_error_spans: Option<&'a BTreeSet<Span>>,
    fallible_pipeline_stage_spans: Option<&'a BTreeSet<Span>>,
    propagating_stage_callback_spans: Option<&'a BTreeSet<Span>>,
    exhaustive_match_spans: Option<&'a BTreeSet<Span>>,
    cardinality_cache: Option<&'a StreamCardinalityCache>,
    exhaustiveness: Option<ExhaustivenessFacts<'a>>,
    propagating_statements: Option<&'a BTreeSet<Span>>,
    propagating_conditions: Option<&'a BTreeSet<Span>>,
    memo: Option<FlowMemoView<'a>>,
}

impl FlowFacts<'_> {
    fn without_memo(&self) -> FlowFacts<'_> {
        FlowFacts { memo: None, ..*self }
    }
}

#[derive(Clone, Copy)]
struct FlowMemoView<'a> {
    entries: &'a FxHashMap<StmtId, (ControlFlow, u64)>,
    after: u64,
}

impl FlowMemoView<'_> {
    fn get(&self, id: StmtId) -> Option<ControlFlow> {
        self.entries
            .get(&id)
            .filter(|(_, sequence)| *sequence > self.after)
            .map(|(flow, _)| *flow)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct FlowMemo {
    entries: FxHashMap<StmtId, (ControlFlow, u64)>,
    retained: Vec<StmtId>,
    open: Vec<(usize, u64)>,
    sequence: u64,
}

impl FlowMemo {
    pub(super) fn begin(&mut self) {
        self.open.push((self.retained.len(), self.sequence));
    }

    fn finish(&mut self, id: StmtId, flow: ControlFlow) {
        let Some((retained, _)) = self.open.pop() else { return };
        for descendant in self.retained.drain(retained.min(self.retained.len())..) {
            self.entries.remove(&descendant);
        }
        if !self.open.is_empty() {
            self.sequence += 1;
            self.entries.insert(id, (flow, self.sequence));
            self.retained.push(id);
        }
    }

    fn view(&self) -> Option<FlowMemoView<'_>> {
        self.open.last().map(|&(_, after)| FlowMemoView { entries: &self.entries, after })
    }
}

impl FlowFacts<'static> {
    const AST_ONLY: Self = Self {
        bindings: None,
        expression_types: None,
        checker_expression_types: None,
        expression_types_by_id: None,
        conversions: None,
        conversions_by_id: None,
        builtin_calls: None,
        cardinality_preserving_collection_calls: None,
        argument_bindings: None,
        propagating_error_spans: None,
        checker_propagating_error_spans: None,
        latent_stream_error_spans: None,
        fallible_pipeline_stage_spans: None,
        propagating_stage_callback_spans: None,
        exhaustive_match_spans: None,
        cardinality_cache: None,
        exhaustiveness: None,
        propagating_statements: None,
        propagating_conditions: None,
        memo: None,
    };
}

#[derive(Default)]
struct StreamCardinalityCache {
    values: RefCell<FxHashMap<ExprId, StreamCardinality>>,
    #[cfg(test)]
    flow_visits: Cell<usize>,
}

impl ControlFlow {
    const NONE: Self = Self {
        breaks_target: false,
        continues_target: false,
        exits: false,
        propagates: false,
        completes: false,
    };
    const NORMAL: Self = Self {
        breaks_target: false,
        continues_target: false,
        exits: false,
        propagates: false,
        completes: true,
    };

    fn then(self, next: Self) -> Self {
        Self {
            breaks_target: self.breaks_target || (self.completes && next.breaks_target),
            continues_target: self.continues_target
                || (self.completes && next.continues_target),
            exits: self.exits || (self.completes && next.exits),
            propagates: self.propagates || (self.completes && next.propagates),
            completes: self.completes && next.completes,
        }
    }

    fn either(self, other: Self) -> Self {
        Self {
            breaks_target: self.breaks_target || other.breaks_target,
            continues_target: self.continues_target || other.continues_target,
            exits: self.exits || other.exits,
            propagates: self.propagates || other.propagates,
            completes: self.completes || other.completes,
        }
    }
}

fn handle_propagation(mut flow: ControlFlow) -> ControlFlow {
    // An enclosing handler consumes errors and can continue along its own path.
    flow.completes |= flow.propagates;
    flow.propagates = false;
    flow
}

fn checked_error_site(facts: &FlowFacts<'_>, span: Span, expression: Option<ExprId>) -> bool {
    facts.propagating_error_spans.is_some_and(|spans| spans.contains(&span))
        || facts.checker_propagating_error_spans.is_some_and(|spans| {
            expression.map_or_else(|| spans.contains(&span), |id| spans.contains_expr(id, &span))
        })
}

/// Summarizes reachable loop breaks, explicit exits, error propagation, and
/// normal completion.
/// Sequence flow prunes unreachable expressions and nested loops consume
/// their own transfers. Deferred actions run in reverse order on block exit.
fn block_control_flow(arena: &ArenaProgram, block_id: BlockId, facts: &FlowFacts<'_>) -> ControlFlow {
    if facts.cardinality_cache.is_none() {
        let cache = StreamCardinalityCache::default();
        let facts = FlowFacts {
            cardinality_cache: Some(&cache),
            ..*facts
        };
        return block_control_flow_inner(arena, block_id, &facts);
    }
    block_control_flow_inner(arena, block_id, facts)
}

fn block_control_flow_inner(
    arena: &ArenaProgram,
    block_id: BlockId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut flow = ControlFlow::NORMAL;
    let mut deferred = Vec::new();
    for id in arena.arena.stmt_ids(arena.arena.block(block_id).statements) {
        if !flow.completes {
            break;
        }
        if let ArenaStmtKind::Defer(value, trigger) = arena.arena.stmt_kind(id) {
            deferred.push((value, trigger));
            continue;
        }
        flow = flow.then(stmt_control_flow(arena, id, facts));
    }
    for (value, trigger) in deferred.into_iter().rev() {
        let exits_scope = flow.completes
            || flow.breaks_target
            || flow.continues_target
            || flow.exits
            || flow.propagates;
        let runs = match trigger {
            DeferTrigger::Exit => exits_scope,
            DeferTrigger::Error => flow.propagates,
        };
        if runs && deferred_action_may_propagate(arena, value, facts) {
            flow.propagates = true;
        }
    }
    flow
}

fn deferred_action_may_propagate(
    arena: &ArenaProgram,
    value: ArenaExprOrRun,
    facts: &FlowFacts<'_>,
) -> bool {
    match value {
        ArenaExprOrRun::Expr(expr) => {
            if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(expr) {
                return block_control_flow(arena, block, facts).propagates;
            }
            expr_control_flow(arena, expr, facts).propagates
                || expression_type(arena, expr, facts).is_some_and(Type::is_result_unit)
        }
        ArenaExprOrRun::Run(run) => arena.arena.run_form(run).propagate,
    }
}

fn stmt_control_flow(arena: &ArenaProgram, id: StmtId, facts: &FlowFacts<'_>) -> ControlFlow {
    match facts.memo.and_then(|memo| memo.get(id)) {
        Some(flow) => flow,
        None => stmt_control_flow_walk(arena, id, facts),
    }
}

fn stmt_control_flow_walk(arena: &ArenaProgram, id: StmtId, facts: &FlowFacts<'_>) -> ControlFlow {
    let mut flow = stmt_control_flow_inner(arena, id, facts);
    if flow.completes {
        let stmt = arena.arena.stmt(id);
        let propagates = match stmt.kind {
            ArenaStmtKind::Expr(expr) => {
                facts
                    .propagating_statements
                    .is_some_and(|spans| spans.contains(&stmt.span))
                    && facts.expression_types
                        .and_then(|types| types.get(&arena.arena.expr_span(expr)))
                        .or_else(|| facts.checker_expression_types.and_then(|types| types.get_expr(arena, expr)))
                        .is_some_and(Type::is_result_unit)
            }
            ArenaStmtKind::Command(_) => facts
                .propagating_statements
                .is_some_and(|spans| spans.contains(&stmt.span)),
            _ => false,
        };
        if propagates
            || checked_error_site(facts, stmt.span, None)
            || stmt_run_propagates(arena, id)
            || stmt_command_propagates(arena, id)
        {
            flow.propagates = true;
        }
    }
    flow
}

fn stmt_run_propagates(arena: &ArenaProgram, id: StmtId) -> bool {
    let run = match arena.arena.stmt_kind(id) {
        ArenaStmtKind::Let { initializer: ArenaExprOrRun::Run(run), .. }
        | ArenaStmtKind::Const { initializer: ArenaExprOrRun::Run(run), .. }
        | ArenaStmtKind::Var { initializer: ArenaExprOrRun::Run(run), .. }
        | ArenaStmtKind::Assign { value: ArenaExprOrRun::Run(run), .. }
        | ArenaStmtKind::Yield(ArenaExprOrRun::Run(run))
        | ArenaStmtKind::Guard { initializer: ArenaExprOrRun::Run(run), .. } => Some(run),
        _ => None,
    };
    run.is_some_and(|run| arena.arena.run_form(run).propagate)
}

fn stmt_command_propagates(arena: &ArenaProgram, id: StmtId) -> bool {
    let ArenaStmtKind::Command(command_id) = arena.arena.stmt_kind(id) else {
        return false;
    };
    let command_stmt = arena.arena.command_stmt(command_id);
    command_stmt.propagate
        || matches!(command_stmt.command, crate::syntax::arena::ArenaCommand::Run(run)
            if arena.arena.run_form(run).propagate)
        || command_stmt_asserts_success_arena(arena, &command_stmt.command)
}

fn stmt_control_flow_inner(
    arena: &ArenaProgram,
    id: StmtId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    match arena.arena.stmt_kind(id) {
        ArenaStmtKind::Sugar { expansion, .. } => stmt_control_flow(arena, expansion, facts),
        ArenaStmtKind::Return(_) | ArenaStmtKind::Exit(_) => {
            stmt_children_flow(arena, id, facts).then(ControlFlow {
                breaks_target: false,
                continues_target: false,
                exits: true,
                propagates: false,
                completes: false,
            })
        }
        ArenaStmtKind::Break { .. } => {
            let value = stmt_children_flow(arena, id, facts);
            ControlFlow {
                breaks_target: value.breaks_target || value.completes,
                continues_target: false,
                exits: value.exits,
                propagates: value.propagates,
                completes: false,
            }
        }
        ArenaStmtKind::Continue => ControlFlow {
            breaks_target: false,
            continues_target: true,
            exits: false,
            propagates: false,
            completes: false,
        },
        ArenaStmtKind::Defer(..) => ControlFlow::NORMAL,
        ArenaStmtKind::If { branches, else_block } => {
            let fallback = else_block.map_or(ControlFlow::NORMAL, |block| {
                block_control_flow(arena, block, facts)
            });
            let mut remaining = ControlFlow::NORMAL;
            let mut outcomes = ControlFlow::NONE;
            for branch in arena.arena.if_branches(branches) {
                if !remaining.completes {
                    break;
                }
                let condition = expr_control_flow(arena, branch.condition, facts);
                let evaluated = remaining.then(condition);
                let literal = bool_literal(arena, branch.condition);
                match literal {
                    Some(false) => remaining = evaluated,
                    Some(true) => {
                        outcomes = outcomes
                            .either(evaluated.then(block_control_flow(arena, branch.block, facts)));
                        remaining = ControlFlow::NONE;
                        break;
                    }
                    None => {
                        outcomes = outcomes
                            .either(evaluated.then(block_control_flow(arena, branch.block, facts)));
                        remaining = evaluated;
                    }
                }
            }
            outcomes.either(remaining.then(fallback))
        }
        ArenaStmtKind::Match { value, arms } => {
            let subject = expr_control_flow(arena, value, facts);
            let mut arms_flow = ControlFlow::NONE;
            let mut caught = false;
            let arm_list = arena.arena.match_arms(arms);
            for arm in arm_list {
                let arm_flow = match_arm_control_flow(
                    arena,
                    value,
                    arm.pattern,
                    arm.guard,
                    block_control_flow(arena, arm.block, facts),
                    facts,
                    &mut caught,
                );
                arms_flow = arms_flow.either(arm_flow);
            }
            let checked_exhaustive = facts.exhaustive_match_spans.is_some_and(|spans| {
                spans.contains(&arena.arena.stmt_span(id))
            });
            if !caught
                && !checked_exhaustive
                && !match_is_exhaustive_with_facts(
                    arena,
                    value,
                    arm_list.iter().map(|arm| (arm.pattern, arm.guard)),
                    facts,
                )
            {
                arms_flow = arms_flow.either(ControlFlow::NORMAL);
            }
            subject.then(arms_flow)
        }
        ArenaStmtKind::Guard { else_block, .. } => {
            let inputs = stmt_expression_children_flow(arena, id, facts);
            inputs.then(ControlFlow::NORMAL.either(block_control_flow(arena, else_block, facts)))
        }
        ArenaStmtKind::Assert { condition, message } => {
            let condition_flow = expr_control_flow(arena, condition, facts);
            let condition_literal = bool_literal(arena, condition);
            let success = if condition_literal == Some(false) {
                ControlFlow::NONE
            } else {
                ControlFlow::NORMAL
            };
            let failure = if condition_literal == Some(true) {
                ControlFlow::NONE
            } else {
                message
                    .map_or(ControlFlow::NORMAL, |message| expr_control_flow(arena, message, facts))
                    .then(ControlFlow {
                        breaks_target: false,
                        continues_target: false,
                        exits: false,
                        propagates: true,
                        completes: false,
                    })
            };
            condition_flow.then(success.either(failure))
        }
        ArenaStmtKind::Loop { block } => {
            let body = block_control_flow(arena, block, facts);
            ControlFlow {
                breaks_target: false,
                continues_target: false,
                exits: body.exits,
                propagates: body.propagates,
                completes: body.breaks_target,
            }
        }
        ArenaStmtKind::While { condition, block } => {
            let condition_flow = expr_control_flow(arena, condition, facts);
            let body = block_control_flow(arena, block, facts);
            let can_skip = bool_literal(arena, condition) != Some(true);
            ControlFlow {
                breaks_target: condition_flow.breaks_target,
                continues_target: condition_flow.continues_target,
                exits: condition_flow.exits
                    || (condition_flow.completes
                        && bool_literal(arena, condition) != Some(false)
                        && body.exits),
                propagates: condition_flow.propagates
                    || (condition_flow.completes
                        && bool_literal(arena, condition) != Some(false)
                        && body.propagates),
                completes: condition_flow.completes && (can_skip || body.breaks_target),
            }
        }
        ArenaStmtKind::For { iter, block, .. } => {
            let cardinality = expression_cardinality(arena, iter, facts);
            let iter = iteration_source_control_flow(arena, iter, facts);
            let body = block_control_flow(arena, block, facts);
            ControlFlow {
                breaks_target: iter.breaks_target,
                continues_target: iter.continues_target,
                exits: iter.exits
                    || (iter.completes
                        && cardinality != StreamCardinality::Empty
                        && body.exits),
                propagates: iter.propagates
                    || (iter.completes
                        && cardinality != StreamCardinality::Empty
                        && body.propagates),
                completes: iter.completes
                    && (cardinality != StreamCardinality::NonEmpty
                        || body.completes
                        || body.breaks_target
                        || body.continues_target),
            }
        }
        ArenaStmtKind::ProcDef(_)
        | ArenaStmtKind::CliMain(_)
        | ArenaStmtKind::PureDef(_)
        | ArenaStmtKind::StreamDef(_)
        | ArenaStmtKind::SignalHook(_) => ControlFlow::NORMAL,
        ArenaStmtKind::TypeDef(_)
        | ArenaStmtKind::ErrorDef(_)
        | ArenaStmtKind::Use(_)
        | ArenaStmtKind::TailBareIdent(_) => ControlFlow::NORMAL,
        ArenaStmtKind::Const { .. } | ArenaStmtKind::Let { .. } | ArenaStmtKind::Var { .. } => {
            stmt_binding_flow(arena, id, facts)
        }
        ArenaStmtKind::YieldDelegate(value) => {
            let mut flow = stmt_children_flow(arena, id, facts);
            if flow.completes && latent_stream_error_source(arena, value, facts) {
                flow.propagates = true;
            }
            flow
        }
        ArenaStmtKind::Assign { .. }
        | ArenaStmtKind::Export(_)
        | ArenaStmtKind::Yield(_)
        | ArenaStmtKind::Command(_)
        | ArenaStmtKind::Expr(_) => stmt_children_flow(arena, id, facts),
    }
}

fn stmt_children_flow(arena: &ArenaProgram, id: StmtId, facts: &FlowFacts<'_>) -> ControlFlow {
    let mut flow = ControlFlow::NORMAL;
    arena
        .arena
        .for_each_stmt_child(id, crate::syntax::arena::SugarView::Core, |child| {
            if flow.completes {
                flow = flow.then(child_control_flow(arena, child, facts));
            }
        });
    flow
}

/// Binding a stream pipeline materializes it, so pulled callback bodies affect
/// the initializer's control flow.
fn stmt_binding_flow(arena: &ArenaProgram, id: StmtId, facts: &FlowFacts<'_>) -> ControlFlow {
    let initializer = match arena.arena.stmt_kind(id) {
        ArenaStmtKind::Const { initializer, .. }
        | ArenaStmtKind::Let { initializer, .. }
        | ArenaStmtKind::Var { initializer, .. } => initializer,
        _ => unreachable!(),
    };
    match initializer {
        ArenaExprOrRun::Expr(expr) => expr_control_flow_materialized_pipeline(arena, expr, facts),
        ArenaExprOrRun::Run(_) => stmt_children_flow(arena, id, facts),
    }
}

fn stmt_expression_children_flow(arena: &ArenaProgram, id: StmtId, facts: &FlowFacts<'_>) -> ControlFlow {
    let mut flow = ControlFlow::NORMAL;
    arena
        .arena
        .for_each_stmt_child(id, crate::syntax::arena::SugarView::Core, |child| {
            if flow.completes && let ArenaChild::Expr(expr) = child {
                flow = flow.then(expr_control_flow(arena, expr, facts));
            }
        });
    flow
}

fn child_control_flow(arena: &ArenaProgram, child: ArenaChild, facts: &FlowFacts<'_>) -> ControlFlow {
    match child {
        ArenaChild::Stmt(stmt) => stmt_control_flow(arena, stmt, facts),
        ArenaChild::Expr(expr) => expr_control_flow(arena, expr, facts),
        ArenaChild::Block(block) => block_control_flow(arena, block, facts),
        ArenaChild::AssignTarget(target) => assign_target_control_flow(arena, target, facts),
        ArenaChild::BindingTarget(_) | ArenaChild::Pattern(_) | ArenaChild::TypeExpr(_)
            => ControlFlow::NORMAL,
    }
}

fn assign_target_control_flow(
    arena: &ArenaProgram,
    id: crate::syntax::arena::AssignTargetId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    match arena.arena.assign_target(id).kind {
        ArenaAssignTargetKind::Name(_) | ArenaAssignTargetKind::Env(_) => ControlFlow::NORMAL,
        ArenaAssignTargetKind::Field { base, .. } => assign_target_control_flow(arena, base, facts),
        ArenaAssignTargetKind::Index { base, index } => {
            assign_target_control_flow(arena, base, facts).then(expr_control_flow(arena, index, facts))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum KnownLiteral {
    Bool(bool),
    Int(i64),
}

fn expression_type<'a>(
    arena: &ArenaProgram,
    expr: ExprId,
    facts: &'a FlowFacts<'_>,
) -> Option<&'a Type> {
    facts
        .expression_types_by_id
        .and_then(|types| types.get(&expr))
        .or_else(|| facts.checker_expression_types.and_then(|types| types.get_expr(arena, expr)))
        .or_else(|| {
            facts
                .expression_types
                .and_then(|types| types.get(&arena.arena.expr_span(expr)))
        })
}

fn known_literal(arena: &ArenaProgram, expr: ExprId) -> Option<KnownLiteral> {
    match arena.arena.expr_kind(expr) {
        ArenaExprKind::Bool(value) => Some(KnownLiteral::Bool(value)),
        ArenaExprKind::Int(value) => arena
            .arena
            .int_literal(value)
            .value()
            .map(KnownLiteral::Int),
        ArenaExprKind::Unary {
            op: UnaryOp::Neg,
            expr,
        } => match known_literal(arena, expr)? {
            KnownLiteral::Int(value) => value.checked_neg().map(KnownLiteral::Int),
            KnownLiteral::Bool(_) => None,
        },
        _ => None,
    }
}



fn has_checked_conversion(arena: &ArenaProgram, expr: ExprId, facts: &FlowFacts<'_>) -> bool {
    facts
        .conversions_by_id
        .is_some_and(|conversions| conversions.contains_key(&expr))
        || facts.conversions.is_some_and(|conversions| {
            conversions.contains_key(&arena.arena.expr_span(expr))
        })
}

fn result_iteration_source(arena: &ArenaProgram, expr: ExprId, facts: &FlowFacts<'_>) -> bool {
    expression_type(arena, expr, facts).is_some_and(Type::is_result_iteration_source)
}

fn latent_stream_error_source(
    arena: &ArenaProgram,
    expr: ExprId,
    facts: &FlowFacts<'_>,
) -> bool {
    expression_type(arena, expr, facts)
        .is_some_and(|ty| matches!(ty.unvalidated(), Type::Stream(_)))
        && facts.latent_stream_error_spans.is_some_and(|spans| {
            spans.contains(&arena.arena.expr_span(expr))
        })
}

fn iteration_source_control_flow(
    arena: &ArenaProgram,
    expr: ExprId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut flow = expr_control_flow_materialized_pipeline(arena, expr, facts);
    if flow.completes
        && (result_iteration_source(arena, expr, facts)
            || latent_stream_error_source(arena, expr, facts))
    {
        flow.propagates = true;
    }
    flow
}

fn bool_literal(arena: &ArenaProgram, expr: ExprId) -> Option<bool> {
    match arena.arena.expr_kind(expr) {
        ArenaExprKind::Bool(value) => Some(value),
        ArenaExprKind::Unary {
            op: UnaryOp::Not,
            expr,
        } => Some(!bool_literal(arena, expr)?),
        ArenaExprKind::Binary {
            op: BinaryOp::And,
            left,
            right,
        } => match bool_literal(arena, left) {
            Some(false) => Some(false),
            Some(true) => bool_literal(arena, right),
            None => None,
        },
        ArenaExprKind::Binary {
            op: BinaryOp::Or,
            left,
            right,
        } => match bool_literal(arena, left) {
            Some(true) => Some(true),
            Some(false) => bool_literal(arena, right),
            None => None,
        },
        _ => None,
    }
}

fn literal_pattern_match(
    arena: &ArenaProgram,
    pattern: crate::syntax::arena::PatternId,
    subject: KnownLiteral,
) -> Option<bool> {
    match arena.arena.pattern(pattern).kind {
        crate::syntax::arena::ArenaPatternKind::Group(inner)
        | crate::syntax::arena::ArenaPatternKind::Alias { pattern: inner, .. } => {
            literal_pattern_match(arena, inner, subject)
        }
        crate::syntax::arena::ArenaPatternKind::Wildcard => Some(true),
        crate::syntax::arena::ArenaPatternKind::Literal(expr) => {
            known_literal(arena, expr).map(|literal| literal == subject)
        }
        crate::syntax::arena::ArenaPatternKind::Alternation(patterns) => {
            let mut unknown = false;
            for pattern in arena.arena.pattern_ids(patterns) {
                match literal_pattern_match(arena, pattern, subject) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => unknown = true,
                }
            }
            if unknown { None } else { Some(false) }
        }
        _ => None,
    }
}

fn pattern_matches_every_subject(
    arena: &ArenaProgram,
    pattern: crate::syntax::arena::PatternId,
    subject: ExprId,
    facts: &FlowFacts<'_>,
) -> bool {
    match arena.arena.pattern(pattern).kind {
        crate::syntax::arena::ArenaPatternKind::Wildcard => true,
        crate::syntax::arena::ArenaPatternKind::Group(inner)
        | crate::syntax::arena::ArenaPatternKind::Alias { pattern: inner, .. } => {
            pattern_matches_every_subject(arena, inner, subject, facts)
        }
        crate::syntax::arena::ArenaPatternKind::Binding(name) => facts
            .bindings
            .map(|bindings| {
                let span = arena.arena.span(arena.arena.pattern(pattern).span);
                bindings.declaration_sites.contains_key(&(span, name))
            })
            .unwrap_or_else(|| {
                !matches!(
                    expression_type(arena, subject, facts),
                    Some(Type::Tag(_) | Type::Any | Type::Unknown | Type::Union(_)) | None
                )
            }),
        crate::syntax::arena::ArenaPatternKind::Alternation(patterns) => arena
            .arena
            .pattern_ids(patterns)
            .any(|pattern| pattern_matches_every_subject(arena, pattern, subject, facts)),
        _ => false,
    }
}

fn match_is_exhaustive_with_facts(
    arena: &ArenaProgram,
    subject: ExprId,
    arms: impl Iterator<Item = (crate::syntax::arena::PatternId, Option<ExprId>)>,
    facts: &FlowFacts<'_>,
) -> bool {
    let patterns: Vec<_> = arms
        .filter_map(|(pattern, guard)| guard.is_none().then_some(pattern))
        .collect();
    let bool_exhaustive = expression_type(arena, subject, facts) == Some(&Type::Bool)
        && [false, true].into_iter().all(|value| {
            patterns.iter().any(|pattern| {
                literal_pattern_match(arena, *pattern, KnownLiteral::Bool(value)) == Some(true)
            })
        });
    let checked_exhaustive = facts.exhaustiveness.is_some_and(|exhaustiveness| {
        expression_type(arena, subject, facts).is_some_and(|ty| {
            patterns_are_exhaustive_arena(arena, ty, patterns.iter().copied(), &exhaustiveness)
        })
    });
    bool_exhaustive || checked_exhaustive
}

fn match_arm_control_flow(
    arena: &ArenaProgram,
    subject: ExprId,
    pattern: crate::syntax::arena::PatternId,
    guard: Option<ExprId>,
    body: ControlFlow,
    facts: &FlowFacts<'_>,
    caught: &mut bool,
) -> ControlFlow {
    if *caught {
        return ControlFlow::NONE;
    }
    let pattern_match = known_literal(arena, subject)
        .and_then(|subject| literal_pattern_match(arena, pattern, subject));
    if pattern_match == Some(false) || guard.is_some_and(|id| bool_literal(arena, id) == Some(false)) {
        return ControlFlow::NONE;
    }
    let guard_flow = guard.map_or(ControlFlow::NORMAL, |guard| expr_control_flow(arena, guard, facts));
    let flow = guard_flow.then(body);
    let definitely_matches = pattern_match == Some(true)
        || pattern_matches_every_subject(arena, pattern, subject, facts);
    if definitely_matches && guard.is_none_or(|id| bool_literal(arena, id) == Some(true)) {
        *caught = true;
    }
    flow
}

fn map_literal_cardinality(
    arena: &ArenaProgram,
    fields: ArenaRange,
) -> StreamCardinality {
    let fields = arena.arena.record_fields(fields);
    if fields.is_empty() {
        StreamCardinality::Empty
    } else if fields
        .iter()
        .any(|field| !matches!(field.kind, crate::syntax::arena::ArenaRecordFieldKind::Spread { .. }))
    {
        StreamCardinality::NonEmpty
    } else {
        StreamCardinality::Maybe
    }
}

fn list_literal_cardinality(
    arena: &ArenaProgram,
    elements: crate::syntax::arena::ArenaListElementRange,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    let mut maybe_nonempty = false;
    for element in arena.arena.list_elements(elements) {
        if element.splice_span.is_none() {
            return StreamCardinality::NonEmpty;
        }
        match expression_cardinality(arena, element.value, facts) {
            StreamCardinality::NonEmpty => return StreamCardinality::NonEmpty,
            StreamCardinality::Maybe => maybe_nonempty = true,
            StreamCardinality::Empty => {}
        }
    }
    if maybe_nonempty {
        StreamCardinality::Maybe
    } else {
        StreamCardinality::Empty
    }
}

fn comprehension_cardinality(
    arena: &ArenaProgram,
    qualifiers: ArenaRange,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    use crate::syntax::arena::ArenaCompQualifier;
    let mut cardinality = StreamCardinality::NonEmpty;
    let mut has_source = false;
    for qualifier in arena.arena.comp_qualifiers(qualifiers) {
        match *qualifier {
            ArenaCompQualifier::For { iter, .. } => {
                let source = expression_cardinality(arena, iter, facts);
                cardinality = if has_source {
                    match (cardinality, source) {
                        (StreamCardinality::Empty, _) | (_, StreamCardinality::Empty) => {
                            StreamCardinality::Empty
                        }
                        (StreamCardinality::NonEmpty, StreamCardinality::NonEmpty) => {
                            StreamCardinality::NonEmpty
                        }
                        _ => StreamCardinality::Maybe,
                    }
                } else {
                    source
                };
                has_source = true;
            }
            ArenaCompQualifier::If { condition, .. } => {
                cardinality = match bool_literal(arena, condition) {
                    Some(false) => StreamCardinality::Empty,
                    Some(true) => cardinality,
                    None if cardinality == StreamCardinality::Empty => StreamCardinality::Empty,
                    None => StreamCardinality::Maybe,
                };
            }
        }
    }
    if has_source {
        cardinality
    } else {
        StreamCardinality::Maybe
    }
}

/// Comprehension sources and qualifiers contribute their evaluated flow, but
/// projections stay optional whenever a source or filter can produce no items.
fn comprehension_control_flow(
    arena: &ArenaProgram,
    qualifiers: crate::syntax::arena::ArenaRange,
    projections: &[ExprId],
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let qualifiers = arena.arena.comp_qualifiers(qualifiers);
    let Some(first_for) = qualifiers.iter().position(|qualifier| {
        matches!(qualifier, crate::syntax::arena::ArenaCompQualifier::For { .. })
    }) else {
        return ControlFlow::NORMAL;
    };
    let mut flow = ControlFlow::NORMAL;
    let mut prefix_may_skip = false;
    for qualifier in &qualifiers[..=first_for] {
        if !flow.completes {
            break;
        }
        let expr = qualifier.expr();
        let qualifier_flow = match qualifier {
            crate::syntax::arena::ArenaCompQualifier::For { iter, .. } => {
                iteration_source_control_flow(arena, *iter, facts)
            }
            crate::syntax::arena::ArenaCompQualifier::If { .. } => {
                expr_control_flow(arena, expr, facts)
            }
        };
        flow = flow.then(if prefix_may_skip {
            ControlFlow::NORMAL.either(qualifier_flow)
        } else {
            qualifier_flow
        });
        match qualifier {
            crate::syntax::arena::ArenaCompQualifier::For { iter, .. }
                if expression_cardinality(arena, *iter, facts) == StreamCardinality::Empty =>
            {
                return flow;
            }
            crate::syntax::arena::ArenaCompQualifier::If { .. }
                if bool_literal(arena, expr) == Some(false) => return flow,
            crate::syntax::arena::ArenaCompQualifier::If { .. }
                if bool_literal(arena, expr) != Some(true) => prefix_may_skip = true,
            _ => {}
        }
    }
    if !flow.completes {
        return flow;
    }
    let crate::syntax::arena::ArenaCompQualifier::For { iter, .. } = qualifiers[first_for] else {
        unreachable!();
    };
    let mut iteration_may_be_skipped = prefix_may_skip
        || expression_cardinality(arena, iter, facts) != StreamCardinality::NonEmpty;
    let mut iteration = ControlFlow::NORMAL;
    for qualifier in &qualifiers[first_for + 1..] {
        let expr = qualifier.expr();
        if iteration.completes {
            let qualifier_flow = match qualifier {
                crate::syntax::arena::ArenaCompQualifier::For { iter, .. } => {
                    iteration_source_control_flow(arena, *iter, facts)
                }
                crate::syntax::arena::ArenaCompQualifier::If { .. } => {
                    expr_control_flow(arena, expr, facts)
                }
            };
            iteration = iteration.then(if iteration_may_be_skipped {
                ControlFlow::NORMAL.either(qualifier_flow)
            } else {
                qualifier_flow
            });
        }
        if matches!(qualifier, crate::syntax::arena::ArenaCompQualifier::If { .. })
            && bool_literal(arena, expr) == Some(false)
        {
            iteration_may_be_skipped = true;
            break;
        }
        if let crate::syntax::arena::ArenaCompQualifier::For { iter, .. } = qualifier {
            let cardinality = expression_cardinality(arena, *iter, facts);
            if cardinality == StreamCardinality::Empty {
                iteration_may_be_skipped = true;
                break;
            }
            if cardinality != StreamCardinality::NonEmpty {
                iteration_may_be_skipped = true;
            }
        }
        if matches!(qualifier, crate::syntax::arena::ArenaCompQualifier::If { .. })
            && bool_literal(arena, expr) != Some(true)
        {
            iteration_may_be_skipped = true;
        }
    }
    if iteration.completes {
        let mut projection_flow = ControlFlow::NORMAL;
        for projection in projections {
            if !projection_flow.completes {
                break;
            }
            projection_flow = projection_flow.then(expr_control_flow(arena, *projection, facts));
        }
        iteration = iteration.then(if iteration_may_be_skipped {
            ControlFlow::NORMAL.either(projection_flow)
        } else {
            projection_flow
        });
    }
    flow = flow.then(iteration);
    flow
}

/// Includes callback transfers when this expression drains a pipeline.
fn expr_control_flow_materialized_pipeline(
    arena: &ArenaProgram,
    id: ExprId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    match arena.arena.expr_kind(id) {
        ArenaExprKind::Pipeline { input, stages } => {
            materialized_pipeline_control_flow(arena, input, stages, false, facts)
        }
        ArenaExprKind::StructuredPipeline { input, stages } => {
            materialized_pipeline_control_flow(arena, input, stages, true, facts)
        }
        ArenaExprKind::Call { callee, args }
            if let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee)
                && name.as_str() == "collect" =>
        {
            let mut flow = expr_control_flow_materialized_pipeline(arena, base, facts);
            if flow.completes && latent_stream_error_source(arena, base, facts) {
                flow.propagates = true;
            }
            for arg in arena.arena.call_args(args) {
                let expr = call_arg_expr(&arg.kind);
                if flow.completes {
                    flow = flow.then(expr_control_flow(arena, expr, facts));
                }
            }
            flow
        }
        _ => expr_control_flow(arena, id, facts),
    }
}

#[derive(Clone, Copy)]
enum PipelineFlowStage {
    Expression(ExprId),
    Stream {
        kind: StreamStageKind,
        args: ArenaRange,
        block: Option<BlockId>,
        span: Span,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamCardinality {
    Empty,
    NonEmpty,
    Maybe,
}

/// Includes callback transfers only when pipeline materialization can pull an
/// item; zero-producing stages and materializers bound each lazy segment.
fn materialized_pipeline_control_flow(
    arena: &ArenaProgram,
    input: ExprId,
    stages: ArenaRange,
    structured: bool,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut flow = expr_control_flow(arena, input, facts);
    let pipeline_stages = pipeline_flow_stages(arena, stages, structured);
    let downstream_pulls = pipeline_downstream_pulls(arena, &pipeline_stages, facts);
    if flow.completes
        && (result_iteration_source(arena, input, facts)
            || !downstream_pulls[0].never && latent_stream_error_source(arena, input, facts))
    {
        flow.propagates = true;
    }
    let mut cardinality = expression_cardinality(arena, input, facts);
    for (index, stage) in pipeline_stages.iter().copied().enumerate() {
        if !flow.completes {
            break;
        }
        match stage {
            PipelineFlowStage::Expression(expr) => {
                flow = flow.then(expr_control_flow(arena, expr, facts));
                cardinality = StreamCardinality::Maybe;
            }
            PipelineFlowStage::Stream {
                kind,
                args,
                block,
                span,
            } => {
                flow = flow.then(stream_stage_args_control_flow(arena, kind, args, span, facts));
                if !flow.completes {
                    break;
                }
                if facts.fallible_pipeline_stage_spans.is_some_and(|spans| spans.contains(&span))
                    && pipeline_stage_may_fail(arena, kind, args, cardinality)
                {
                    flow.propagates = true;
                }
                if kind == StreamStageKind::Zip {
                    flow = flow.then(zip_right_consumed_flow(arena, args, facts));
                    if !flow.completes {
                        break;
                    }
                }
                let callback_may_propagate = facts
                    .propagating_stage_callback_spans
                    .is_some_and(|spans| spans.contains(&span));
                if block.is_some() || callback_may_propagate {
                    let demand = callback_demand(
                        downstream_pulls[index + 1],
                        cardinality,
                        kind,
                    );
                    match demand {
                        CallbackDemand::Never => flow = flow.then(ControlFlow::NORMAL),
                        CallbackDemand::Maybe => {
                            flow = flow.then(callback_control_flow(
                                arena,
                                block,
                                true,
                                callback_may_propagate,
                                facts,
                            ));
                        }
                        CallbackDemand::Required => {
                            flow = flow.then(callback_control_flow(
                                arena,
                                block,
                                false,
                                callback_may_propagate,
                                facts,
                            ));
                        }
                    }
                }
                cardinality = stage_output_cardinality(arena, cardinality, kind, args, block, facts);
            }
        }
    }
    flow
}

fn pipeline_flow_stages(
    arena: &ArenaProgram,
    stages: ArenaRange,
    structured: bool,
) -> Vec<PipelineFlowStage> {
    if structured {
        arena
            .arena
            .stream_stages(stages)
            .iter()
            .map(|stage| PipelineFlowStage::Stream {
                kind: stage.kind,
                args: stage.args,
                block: stage.block,
                span: arena.arena.span(stage.span),
            })
            .collect()
    } else {
        arena
            .arena
            .pipe_stages(stages)
            .iter()
            .map(|stage| match &stage.kind {
                crate::syntax::arena::ArenaPipeStageKind::Expr(expr) => {
                    PipelineFlowStage::Expression(*expr)
                }
                crate::syntax::arena::ArenaPipeStageKind::Stream(stage) => {
                    PipelineFlowStage::Stream {
                        kind: stage.kind,
                        args: stage.args,
                        block: stage.block,
                        span: arena.arena.span(stage.span),
                    }
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CallbackDemand {
    Never,
    Maybe,
    Required,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StageInputPull {
    Never,
    Maybe,
    Required,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PullSummary {
    never: bool,
    may_skip: bool,
}

impl PullSummary {
    const NEVER: Self = Self {
        never: true,
        may_skip: false,
    };
    const REQUIRED: Self = Self {
        never: false,
        may_skip: false,
    };
}

/// Summarizes each suffix once so callback demand stays linear in stage count.
fn pipeline_downstream_pulls(
    arena: &ArenaProgram,
    stages: &[PipelineFlowStage],
    facts: &FlowFacts<'_>,
) -> Vec<PullSummary> {
    let mut summaries = vec![PullSummary::REQUIRED; stages.len() + 1];
    for index in (0..stages.len()).rev() {
        let PipelineFlowStage::Stream { kind, args, .. } = stages[index] else {
            summaries[index] = summaries[index + 1];
            continue;
        };
        let materializes = stage_materializes_input(kind);
        // A materialized stage drains the preceding serial group even when
        // its own result is empty. At the pipeline head it may still avoid
        // pulling the direct source altogether.
        let pull = if index > 0 && materializes {
            StageInputPull::Required
        } else {
            stage_input_pull(arena, kind, args, facts)
        };
        let downstream = summaries[index + 1];
        summaries[index] = match (pull, materializes) {
            (StageInputPull::Never, _) => PullSummary::NEVER,
            (StageInputPull::Maybe, true) => PullSummary {
                never: false,
                may_skip: true,
            },
            (StageInputPull::Maybe, false) if downstream.never => PullSummary::NEVER,
            (StageInputPull::Maybe, false) => PullSummary {
                never: false,
                may_skip: true,
            },
            (StageInputPull::Required, true) => PullSummary::REQUIRED,
            (StageInputPull::Required, false) => downstream,
        };
    }
    summaries
}

fn callback_demand(
    downstream: PullSummary,
    cardinality: StreamCardinality,
    kind: StreamStageKind,
) -> CallbackDemand {
    if cardinality == StreamCardinality::Empty {
        return CallbackDemand::Never;
    }
    let mut may_skip = cardinality == StreamCardinality::Maybe || kind == StreamStageKind::Reduce;
    if stage_materializes_input(kind) {
        return if may_skip {
            CallbackDemand::Maybe
        } else {
            CallbackDemand::Required
        };
    }
    if downstream.never {
        return CallbackDemand::Never;
    }
    may_skip |= downstream.may_skip;
    if may_skip {
        CallbackDemand::Maybe
    } else {
        CallbackDemand::Required
    }
}

fn pipeline_stage_may_fail(
    arena: &ArenaProgram,
    kind: StreamStageKind,
    args: ArenaRange,
    input: StreamCardinality,
) -> bool {
    match kind {
        StreamStageKind::Range => range_cardinality(arena, args) != StreamCardinality::Empty,
        StreamStageKind::Repeat => {
            input != StreamCardinality::Empty
                && first_known_int_arg(arena, args).is_none_or(|count| count > 0)
        }
        _ => false,
    }
}

fn stage_input_pull(
    arena: &ArenaProgram,
    kind: StreamStageKind,
    args: ArenaRange,
    facts: &FlowFacts<'_>,
) -> StageInputPull {
    match kind {
        StreamStageKind::Take | StreamStageKind::Repeat => match first_known_int_arg(arena, args) {
            Some(0) => StageInputPull::Never,
            Some(count) if count > 0 => StageInputPull::Required,
            _ => StageInputPull::Maybe,
        },
        // Zip drains its right source first; an empty right source means a
        // direct left source is never pulled. A preceding serial group is
        // handled separately in `pipeline_downstream_pulls`.
        StreamStageKind::Zip => match zip_other_cardinality(arena, args, facts) {
            StreamCardinality::Empty => StageInputPull::Never,
            StreamCardinality::NonEmpty => StageInputPull::Required,
            StreamCardinality::Maybe => StageInputPull::Maybe,
        },
        // A range stage generates its own sequence and does not pull from its
        // preceding input.
        StreamStageKind::Range => StageInputPull::Never,
        _ => StageInputPull::Required,
    }
}

fn stage_materializes_input(kind: StreamStageKind) -> bool {
    matches!(
        kind,
        StreamStageKind::Batch
            | StreamStageKind::Count
            | StreamStageKind::Collect
            | StreamStageKind::First
            | StreamStageKind::Last
            | StreamStageKind::Max
            | StreamStageKind::Min
            | StreamStageKind::Sum
            | StreamStageKind::Sort
            | StreamStageKind::SortBy
            | StreamStageKind::Shuffle
            | StreamStageKind::Zip
            | StreamStageKind::Range
            | StreamStageKind::Repeat
            | StreamStageKind::UniqueBy
            | StreamStageKind::ParMap
            | StreamStageKind::TablePrint
            | StreamStageKind::GroupBy
            | StreamStageKind::Fold
            | StreamStageKind::Reduce
            | StreamStageKind::ReduceBy
            | StreamStageKind::Any
            | StreamStageKind::All
    )
}

fn stage_output_cardinality(
    arena: &ArenaProgram,
    input: StreamCardinality,
    kind: StreamStageKind,
    args: ArenaRange,
    block: Option<BlockId>,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    match kind {
        StreamStageKind::Take => match first_known_int_arg(arena, args) {
            Some(0) => StreamCardinality::Empty,
            Some(count) if count > 0 => input,
            _ if input == StreamCardinality::Empty => StreamCardinality::Empty,
            _ => StreamCardinality::Maybe,
        },
        StreamStageKind::Repeat => match first_known_int_arg(arena, args) {
            Some(0) => StreamCardinality::Empty,
            Some(count) if count > 0 => input,
            _ if input == StreamCardinality::Empty => StreamCardinality::Empty,
            _ => StreamCardinality::Maybe,
        },
        StreamStageKind::Range => range_cardinality(arena, args),
        StreamStageKind::Where | StreamStageKind::FlatMap => match input {
            StreamCardinality::Empty => StreamCardinality::Empty,
            StreamCardinality::NonEmpty | StreamCardinality::Maybe => StreamCardinality::Maybe,
        },
        StreamStageKind::Zip => {
            let other = zip_other_cardinality(arena, args, facts);
            match (input, other) {
                (StreamCardinality::Empty, _) | (_, StreamCardinality::Empty) => {
                    StreamCardinality::Empty
                }
                (StreamCardinality::NonEmpty, StreamCardinality::NonEmpty) => {
                    StreamCardinality::NonEmpty
                }
                _ => StreamCardinality::Maybe,
            }
        }
        StreamStageKind::Drop => match (input, first_known_int_arg(arena, args)) {
            (StreamCardinality::Empty, _) => StreamCardinality::Empty,
            (cardinality, Some(0)) => cardinality,
            (_, _) => StreamCardinality::Maybe,
        },
        StreamStageKind::Map
        | StreamStageKind::ParMap
        | StreamStageKind::Batch
        | StreamStageKind::Sort
        | StreamStageKind::SortBy
        | StreamStageKind::UniqueBy
        | StreamStageKind::Enumerate
        | StreamStageKind::Tee
        | StreamStageKind::GroupBy
        | StreamStageKind::Shuffle
        | StreamStageKind::TextStreamLines
        | StreamStageKind::BytesChunks
        | StreamStageKind::Collect
        | StreamStageKind::ReduceBy => input,
        // Count with a block materializes a map, while count without a block
        // produces a scalar. The scalar case is not an iteration proof.
        StreamStageKind::Count if block.is_some() => input,
        StreamStageKind::Each
        | StreamStageKind::Count
        | StreamStageKind::First
        | StreamStageKind::Last
        | StreamStageKind::Sum
        | StreamStageKind::Min
        | StreamStageKind::Max
        | StreamStageKind::Fold
        | StreamStageKind::Reduce
        | StreamStageKind::Any
        | StreamStageKind::All
        | StreamStageKind::TablePrint
        | StreamStageKind::JsonStream => StreamCardinality::Maybe,
        StreamStageKind::JsonLines => match input {
            StreamCardinality::Empty => StreamCardinality::Empty,
            StreamCardinality::NonEmpty | StreamCardinality::Maybe => StreamCardinality::Maybe,
        },
    }
}

/// Zip drains its right pipeline completely before it starts pulling the left.
fn zip_right_consumed_flow(
    arena: &ArenaProgram,
    args: ArenaRange,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let Some(arg) = arena.arena.call_args(args).first() else {
        return ControlFlow::NORMAL;
    };
    let right = call_arg_expr(&arg.kind);
    iteration_source_control_flow(arena, right, facts)
}

fn zip_other_cardinality(
    arena: &ArenaProgram,
    args: ArenaRange,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    arena
        .arena
        .call_args(args)
        .first()
        .map(|arg| call_arg_expr(&arg.kind))
        .map_or(StreamCardinality::Maybe, |expr| expression_cardinality(arena, expr, facts))
}

fn expression_cardinality(
    arena: &ArenaProgram,
    expr: ExprId,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    let Some(cache) = facts.cardinality_cache else {
        let cache = StreamCardinalityCache::default();
        return expression_cardinality(arena, expr, &FlowFacts { cardinality_cache: Some(&cache), ..*facts });
    };
    let mut expression = expr;
    let mut aliases = Vec::new();
    let cardinality = loop {
        if let Some(cardinality) = cache.values.borrow().get(&expression).copied() { break cardinality; }
        cache.values.borrow_mut().insert(expression, StreamCardinality::Maybe);
        aliases.push(expression);
        if let Some(value) = facts.bindings.and_then(|bindings| bindings.immutable_value_source(arena, expression)) {
            expression = value;
            continue;
        }
        break expression_cardinality_uncached(arena, expression, facts);
    };
    for expression in aliases { cache.values.borrow_mut().insert(expression, cardinality); }
    cardinality
}

fn expression_cardinality_uncached(
    arena: &ArenaProgram,
    expr: ExprId,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    match arena.arena.expr_kind(expr) {
        ArenaExprKind::List(elements) => list_literal_cardinality(arena, elements, facts),
        ArenaExprKind::ListComp { qualifiers, .. }
        | ArenaExprKind::MapComp { qualifiers, .. } => {
            comprehension_cardinality(arena, qualifiers, facts)
        }
        ArenaExprKind::Call { callee, args }
            if matches!(arena.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name.as_str() == "range") =>
        {
            if facts
                .builtin_calls
                    .is_some_and(|calls| calls.get(&arena.arena.expr_span(expr)) == Some(&super::CheckedBuiltinCall::Range))
            {
                range_cardinality(arena, args)
            } else {
                StreamCardinality::Maybe
            }
        }
        ArenaExprKind::Pipeline { input, stages } => {
            pipeline_output_cardinality(arena, input, stages, false, facts)
        }
        ArenaExprKind::StructuredPipeline { input, stages } => {
            pipeline_output_cardinality(arena, input, stages, true, facts)
        }
        ArenaExprKind::Call { callee, .. }
            if let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee)
                && (name.as_str() == "collect"
                    || name.as_str() == "to_list"
                    || name.as_str() == "to_set")
                && facts
                    .cardinality_preserving_collection_calls
                    .is_some_and(|calls| calls.contains(&arena.arena.expr_span(expr))) =>
        {
            expression_cardinality(arena, base, facts)
        }
        ArenaExprKind::Call { callee, args }
            if let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee)
                && name.as_str() == "from"
                && matches!(arena.arena.expr_kind(base), ArenaExprKind::Ident(module) if module.as_str() == "set")
                && let [crate::syntax::arena::ArenaCallArg { kind: crate::syntax::arena::ArenaCallArgKind::Positional(items), .. }] = arena.arena.call_args(args)
                && facts
                    .cardinality_preserving_collection_calls
                    .is_some_and(|calls| calls.contains(&arena.arena.expr_span(expr))) =>
        {
            expression_cardinality(arena, *items, facts)
        }
        ArenaExprKind::Record(fields)
            if expression_type(arena, expr, facts)
                .is_some_and(|ty| matches!(ty.unvalidated(), Type::Map(_, _))) =>
        {
            map_literal_cardinality(arena, fields)
        }
        ArenaExprKind::Str(value) => {
            if arena.arena.string_literal(value).is_empty() {
                StreamCardinality::Empty
            } else {
                StreamCardinality::NonEmpty
            }
        }
        ArenaExprKind::Bytes(value) => {
            if arena.arena.bytes_literal(value).is_empty() {
                StreamCardinality::Empty
            } else {
                StreamCardinality::NonEmpty
            }
        }
        ArenaExprKind::Null
        | ArenaExprKind::Bool(_)
        | ArenaExprKind::Int(_)
        | ArenaExprKind::Float(_)
        | ArenaExprKind::Duration(_)
        | ArenaExprKind::PathStr(_)
        | ArenaExprKind::GlobStr(_)
        | ArenaExprKind::FmtString(_)
        | ArenaExprKind::PathFmtString(_)
        | ArenaExprKind::Regex(_)
        | ArenaExprKind::Ident(_)
        | ArenaExprKind::Item
        | ArenaExprKind::Record(_)
        | ArenaExprKind::If { .. }
        | ArenaExprKind::Match { .. }
        | ArenaExprKind::PatternTest { .. }
        | ArenaExprKind::PatternCondition { .. }
        | ArenaExprKind::Unary { .. }
        | ArenaExprKind::Binary { .. }
        | ArenaExprKind::Call { .. }
        | ArenaExprKind::ValuePipelineCall { .. }
        | ArenaExprKind::Field { .. }
        | ArenaExprKind::NullSafeField { .. }
        | ArenaExprKind::Index { .. }
        | ArenaExprKind::Slice { .. }
        | ArenaExprKind::EnvString(_)
        | ArenaExprKind::EnvPathList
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
        | ArenaExprKind::ResourceScope { .. } => StreamCardinality::Maybe,
    }
}

fn pipeline_output_cardinality(
    arena: &ArenaProgram,
    input: ExprId,
    stages: ArenaRange,
    structured: bool,
    facts: &FlowFacts<'_>,
) -> StreamCardinality {
    let mut cardinality = expression_cardinality(arena, input, facts);
    for stage in pipeline_flow_stages(arena, stages, structured) {
        cardinality = match stage {
            PipelineFlowStage::Expression(_) => StreamCardinality::Maybe,
            PipelineFlowStage::Stream {
                kind, args, block, ..
            } => {
                stage_output_cardinality(arena, cardinality, kind, args, block, facts)
            }
        };
    }
    cardinality
}

fn range_cardinality(arena: &ArenaProgram, args: ArenaRange) -> StreamCardinality {
    let args = arena.arena.call_args(args);
    match args {
        [end] => match known_literal(arena, call_arg_expr(&end.kind)) {
            Some(KnownLiteral::Int(0)) => StreamCardinality::Empty,
            Some(KnownLiteral::Int(_)) => StreamCardinality::NonEmpty,
            _ => StreamCardinality::Maybe,
        },
        [start, end] => match (
            known_literal(arena, call_arg_expr(&start.kind)),
            known_literal(arena, call_arg_expr(&end.kind)),
        ) {
            (Some(KnownLiteral::Int(start)), Some(KnownLiteral::Int(end))) if start == end => {
                StreamCardinality::Empty
            }
            (Some(KnownLiteral::Int(_)), Some(KnownLiteral::Int(_))) => StreamCardinality::NonEmpty,
            _ => StreamCardinality::Maybe,
        },
        _ => StreamCardinality::Maybe,
    }
}

fn first_known_int_arg(arena: &ArenaProgram, args: ArenaRange) -> Option<i64> {
    arena
        .arena
        .call_args(args)
        .first()
        .map(|arg| call_arg_expr(&arg.kind))
        .and_then(|expr| match known_literal(arena, expr) {
            Some(KnownLiteral::Int(value)) => Some(value),
            _ => None,
        })
}

fn call_arg_expr(kind: &crate::syntax::arena::ArenaCallArgKind) -> ExprId {
    match kind {
        crate::syntax::arena::ArenaCallArgKind::Positional(expr)
        | crate::syntax::arena::ArenaCallArgKind::Named { value: expr, .. }
        | crate::syntax::arena::ArenaCallArgKind::Splice { value: expr, .. }
        | crate::syntax::arena::ArenaCallArgKind::NamedSpread { value: expr, .. } => *expr,
    }
}

fn callback_control_flow(
    arena: &ArenaProgram,
    block: Option<BlockId>,
    may_be_skipped: bool,
    may_propagate: bool,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut callback = block.map_or(ControlFlow::NORMAL, |block| {
        block_control_flow(arena, block, facts)
    });
    callback.propagates |= may_propagate;
    // Stage callbacks reset the loop target but retain enclosing function
    // returns and error propagation.
    callback.breaks_target = false;
    callback.continues_target = false;
    if may_be_skipped {
        ControlFlow::NORMAL.either(callback)
    } else {
        callback
    }
}

fn stream_stage_args_control_flow(
    arena: &ArenaProgram,
    kind: StreamStageKind,
    args: crate::syntax::arena::ArenaRange,
    stage_span: Span,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    // Stage blocks are callbacks: their control transfers stay in the
    // callback's callable scope, while stage arguments execute eagerly.
    let mut flow = ControlFlow::NORMAL;
    let callable_entry = facts
        .argument_bindings
        .and_then(|bindings| bindings.get(&stage_span))
        .and_then(|binding| binding.callable_entry);
    for (index, arg) in arena.arena.call_args(args).iter().enumerate() {
        if Some(index) == callable_entry {
            continue;
        }
        // Zip consumes its right pipeline in a dedicated drain pass after
        // eagerly evaluating the stage arguments. Analyzing it here as well
        // recursively duplicates all nested Zip flow work.
        if kind == StreamStageKind::Zip && index == 0 {
            continue;
        }
        let expr = match arg.kind {
            crate::syntax::arena::ArenaCallArgKind::Positional(expr)
            | crate::syntax::arena::ArenaCallArgKind::Named { value: expr, .. }
            | crate::syntax::arena::ArenaCallArgKind::Splice { value: expr, .. }
            | crate::syntax::arena::ArenaCallArgKind::NamedSpread { value: expr, .. } => expr,
        };
        if flow.completes {
            flow = flow.then(expr_control_flow(arena, expr, facts));
        }
    }
    flow
}

fn expr_if_control_flow(
    arena: &ArenaProgram,
    branches: crate::syntax::arena::ArenaRange,
    fallback: ExprId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut remaining = ControlFlow::NORMAL;
    let mut outcomes = ControlFlow::NONE;
    for branch in arena.arena.if_expr_branches(branches) {
        if !remaining.completes {
            break;
        }
        let condition = expr_control_flow(arena, branch.condition, facts);
        let evaluated = remaining.then(condition);
        match bool_literal(arena, branch.condition) {
            Some(false) => remaining = evaluated,
            Some(true) => {
                outcomes = outcomes
                    .either(evaluated.then(expr_control_flow(arena, branch.value, facts)));
                remaining = ControlFlow::NONE;
                break;
            }
            None => {
                outcomes = outcomes
                    .either(evaluated.then(expr_control_flow(arena, branch.value, facts)));
                remaining = evaluated;
            }
        }
    }
    outcomes.either(remaining.then(expr_control_flow(arena, fallback, facts)))
}

fn expr_control_flow(arena: &ArenaProgram, id: ExprId, facts: &FlowFacts<'_>) -> ControlFlow {
    #[cfg(test)]
    if let Some(cache) = facts.cardinality_cache {
        cache.flow_visits.set(cache.flow_visits.get() + 1);
    }
    let mut flow = expr_control_flow_inner(arena, id, facts);
    let expr = arena.arena.expr(id);
    let condition_propagates = facts
        .propagating_conditions
        .is_some_and(|spans| spans.contains(&expr.span));
    let run_propagates = matches!(expr.kind, ArenaExprKind::Run(run) if arena.arena.run_form(run).propagate);
    let builtin_range_can_fail = match expr.kind {
        ArenaExprKind::Call { callee, args }
            if matches!(arena.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name.as_str() == "range")
                && facts.builtin_calls.is_some_and(|calls| calls.get(&expr.span) == Some(&super::CheckedBuiltinCall::Range)) =>
        {
            range_cardinality(arena, args) != StreamCardinality::Empty
        }
        _ => false,
    };
    if flow.completes
        && (condition_propagates
            || run_propagates
            || builtin_range_can_fail
            || checked_error_site(facts, expr.span, Some(id)))
    {
        flow.propagates = true;
    }
    flow
}

fn expr_control_flow_inner(
    arena: &ArenaProgram,
    id: ExprId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    match arena.arena.expr_kind(id) {
        ArenaExprKind::Call { callee, .. }
            if matches!(arena.arena.expr_kind(callee),
                ArenaExprKind::Field { name, .. } if name.as_str() == "collect") =>
        {
            expr_control_flow_materialized_pipeline(arena, id, facts)
        }
        ArenaExprKind::Call { callee, args }
            if let ArenaExprKind::NullSafeField { base, .. } = arena.arena.expr_kind(callee) =>
        {
            let receiver_type = expression_type(arena, base, facts);
            let mut receiver = expr_control_flow(arena, base, facts);
            if receiver.completes
                && receiver_type.is_some_and(|ty| matches!(ty.unvalidated(), Type::Result(_, _)))
                && checked_error_site(facts, arena.arena.expr_span(id), Some(id))
            {
                receiver.propagates = true;
            }
            let mut arguments = ControlFlow::NORMAL;
            for arg in arena.arena.call_args(args) {
                if !arguments.completes {
                    break;
                }
                arguments = arguments.then(expr_control_flow(
                    arena,
                    call_arg_expr(&arg.kind),
                    facts,
                ));
            }
            let may_skip_arguments = receiver_type
                .is_none_or(|ty| matches!(ty, Type::Optional(_) | Type::Unknown));
            receiver.then(if may_skip_arguments {
                ControlFlow::NORMAL.either(arguments)
            } else {
                arguments
            })
        }
        ArenaExprKind::If {
            branches,
            else_value,
        } => expr_if_control_flow(arena, branches, else_value, facts),
        ArenaExprKind::Match { value, arms } => {
            let subject = expr_control_flow(arena, value, facts);
            let mut outcomes = ControlFlow::NONE;
            let mut caught = false;
            for arm in arena.arena.match_expr_arms(arms) {
                outcomes = outcomes.either(match_arm_control_flow(
                    arena,
                    value,
                    arm.pattern,
                    arm.guard,
                    expr_control_flow(arena, arm.value, facts),
                    facts,
                    &mut caught,
                ));
            }
            let arm_list = arena.arena.match_expr_arms(arms);
            let checked_exhaustive = facts.exhaustive_match_spans.is_some_and(|spans| {
                spans.contains(&arena.arena.expr_span(id))
            });
            if !caught
                && !checked_exhaustive
                && !match_is_exhaustive_with_facts(
                    arena,
                    value,
                    arm_list.iter().map(|arm| (arm.pattern, arm.guard)),
                    facts,
                )
            {
                outcomes = outcomes.either(ControlFlow::NORMAL);
            }
            subject.then(outcomes)
        }
        ArenaExprKind::PatternTest { value, arms }
        | ArenaExprKind::PatternCondition { value, arms } => {
            let subject = expr_control_flow(arena, value, facts);
            let mut arm_flow = ControlFlow::NONE;
            let mut caught = false;
            for arm in arena.arena.match_expr_arms(arms) {
                arm_flow = arm_flow.either(match_arm_control_flow(
                    arena,
                    value,
                    arm.pattern,
                    arm.guard,
                    expr_control_flow(arena, arm.value, facts),
                    facts,
                    &mut caught,
                ));
            }
            let mut flow = subject.then(arm_flow);
            if subject.completes {
                flow.completes = true;
            }
            flow
        }
        ArenaExprKind::Loop { block } => {
            let body = block_control_flow(arena, block, facts);
            ControlFlow {
                breaks_target: false,
                continues_target: false,
                exits: body.exits,
                propagates: body.propagates,
                completes: body.breaks_target,
            }
        }
        ArenaExprKind::ListComp { expr, qualifiers } => {
            comprehension_control_flow(arena, qualifiers, &[expr], facts)
        }
        ArenaExprKind::MapComp { key, value, qualifiers } => {
            comprehension_control_flow(arena, qualifiers, &[key, value], facts)
        }
        ArenaExprKind::Try(inner) => {
            let mut flow = expr_control_flow(arena, inner, facts);
            if flow.completes {
                // The `Err` path leaves the current propagation boundary; the
                // `Ok` path still produces a value.
                flow.propagates = true;
            }
            flow
        }
        ArenaExprKind::Convert { value, .. } => {
            let mut flow = expr_control_flow(arena, value, facts);
            if flow.completes && has_checked_conversion(arena, id, facts) {
                flow.propagates = true;
            }
            flow
        }
        ArenaExprKind::Capture(block) => {
            handle_propagation(block_control_flow(arena, block, &facts.without_memo()))
        }
        ArenaExprKind::Retry { .. } => {
            let mut flow = ControlFlow::NORMAL;
            arena.arena.for_each_expr_child(id, |child| {
                if flow.completes {
                    let child_flow = match child {
                        ArenaChild::Block(block) => {
                            handle_propagation(block_control_flow(arena, block, &facts.without_memo()))
                        }
                        _ => child_control_flow(arena, child, facts),
                    };
                    flow = flow.then(child_flow);
                }
            });
            flow
        }
        ArenaExprKind::ContextScope { input, block, .. } => {
            let setup = expr_control_flow(arena, input, facts);
            setup.then(block_control_flow(arena, block, facts).either(ControlFlow::NORMAL))
        }
        ArenaExprKind::TempDirScope { path, block, .. } => {
            let setup = path.map_or(ControlFlow::NORMAL, |path| expr_control_flow(arena, path, facts));
            setup.then(block_control_flow(arena, block, facts).either(ControlFlow::NORMAL))
        }
        ArenaExprKind::ResourceScope { bindings, block, .. } => {
            let mut setup = ControlFlow::NORMAL;
            for binding in arena.arena.with_bindings(bindings) {
                if !setup.completes {
                    break;
                }
                setup = setup.then(expr_control_flow(arena, binding.initializer, facts));
            }
            setup.then(block_control_flow(arena, block, facts))
        }
        ArenaExprKind::Binary {
            op: op @ (BinaryOp::And | BinaryOp::Or | BinaryOp::ResultFallback),
            left,
            right,
        } => {
            let lhs = expr_control_flow(arena, left, facts);
            let rhs = expr_control_flow(arena, right, facts);
            let (may_skip, may_run) = match (op, bool_literal(arena, left)) {
                (BinaryOp::And, Some(false)) | (BinaryOp::Or, Some(true)) => (true, false),
                (BinaryOp::And, Some(true)) | (BinaryOp::Or, Some(false)) => (false, true),
                _ => (true, true),
            };
            ControlFlow {
                breaks_target: lhs.breaks_target
                    || (lhs.completes && rhs.breaks_target && may_run),
                continues_target: lhs.continues_target
                    || (lhs.completes && rhs.continues_target && may_run),
                exits: lhs.exits || (lhs.completes && rhs.exits && may_run),
                propagates: lhs.propagates
                    || (lhs.completes && rhs.propagates && may_run),
                completes: lhs.completes && (may_skip || rhs.completes),
            }
        }
        ArenaExprKind::Index { base, index, guarded } => {
            let propagating = guarded
                && matches!(expression_type(arena, base, facts), Some(Type::Result(_, _)));
            let base = expr_control_flow(arena, base, facts);
            let index = expr_control_flow(arena, index, facts);
            let propagates_on_receiver_error = propagating && base.completes;
            let mut flow = base.then(if guarded && !propagating {
                ControlFlow::NORMAL.either(index)
            } else {
                index
            });
            if propagates_on_receiver_error {
                flow.propagates = true;
            }
            flow
        }
        ArenaExprKind::Slice {
            base,
            start,
            end,
            guarded,
        } => {
            let propagating = guarded
                && matches!(expression_type(arena, base, facts), Some(Type::Result(_, _)));
            let base = expr_control_flow(arena, base, facts);
            let propagates_on_receiver_error = propagating && base.completes;
            let mut bounds = ControlFlow::NORMAL;
            for bound in start.into_iter().chain(end) {
                if bounds.completes {
                    bounds = bounds.then(expr_control_flow(arena, bound, facts));
                }
            }
            let mut flow = base.then(if guarded && !propagating {
                ControlFlow::NORMAL.either(bounds)
            } else {
                bounds
            });
            if propagates_on_receiver_error {
                flow.propagates = true;
            }
            flow
        }
        ArenaExprKind::Pipeline { .. } | ArenaExprKind::StructuredPipeline { .. } => {
            expr_control_flow_materialized_pipeline(arena, id, facts)
        }
        ArenaExprKind::Null
        | ArenaExprKind::Bool(_)
        | ArenaExprKind::Int(_)
        | ArenaExprKind::Float(_)
        | ArenaExprKind::Duration(_)
        | ArenaExprKind::Str(_)
        | ArenaExprKind::PathStr(_)
        | ArenaExprKind::GlobStr(_)
        | ArenaExprKind::Bytes(_)
        | ArenaExprKind::Regex(_)
        | ArenaExprKind::Ident(_)
        | ArenaExprKind::Item
        | ArenaExprKind::EnvString(_)
        | ArenaExprKind::EnvPathList => ControlFlow::NORMAL,
        ArenaExprKind::FmtString(_)
        | ArenaExprKind::PathFmtString(_)
        | ArenaExprKind::List(_)
        | ArenaExprKind::Record(_)
        | ArenaExprKind::Unary { .. }
        | ArenaExprKind::Binary {
            op:
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::In
                | BinaryOp::NotIn
                | BinaryOp::Add
                | BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Rem
                | BinaryOp::Union
                | BinaryOp::Intersect,
            ..
        }
        | ArenaExprKind::Call { .. }
        | ArenaExprKind::ValuePipelineCall { .. }
        | ArenaExprKind::Field { .. }
        | ArenaExprKind::NullSafeField { .. }
        | ArenaExprKind::Run(_)
        | ArenaExprKind::Spawn(_)
        | ArenaExprKind::Wait(_)
        | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
        | ArenaExprKind::Collect { .. }
        | ArenaExprKind::ValueBlock(_)
        | ArenaExprKind::ErrorContext { .. } => eager_expr_children_control_flow(arena, id, facts),
    }
}

fn eager_expr_children_control_flow(
    arena: &ArenaProgram,
    id: ExprId,
    facts: &FlowFacts<'_>,
) -> ControlFlow {
    let mut flow = ControlFlow::NORMAL;
    arena.arena.for_each_expr_child(id, |child| {
        if flow.completes {
            flow = flow.then(child_control_flow(arena, child, facts));
        }
    });
    flow
}

/// Whether a tail `if` can supply its block's value: some branch ends in a
/// statement that has one. An `if` whose branches all end in a control
/// transfer, a binding, or nothing completes as a statement wherever it
/// stands, so `if done { return x }` may end a block that has no value.
pub(super) fn if_stmt_may_produce_value(arena: &ArenaProgram, id: StmtId) -> bool {
    let ArenaStmtKind::If {
        branches,
        else_block,
    } = arena.arena.stmt_kind(id)
    else {
        return false;
    };
    let ends_in_value = |block: BlockId| {
        arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .last()
            .is_some_and(|tail| {
                let tail = arena.arena.core_stmt_id(tail);
                match arena.arena.stmt_kind(tail) {
                    ArenaStmtKind::Expr(_)
                    | ArenaStmtKind::Command(_)
                    | ArenaStmtKind::TailBareIdent(_)
                    | ArenaStmtKind::Match { .. } => true,
                    ArenaStmtKind::If { .. } => if_stmt_may_produce_value(arena, tail),
                    _ => false,
                }
            })
    };
    arena
        .arena
        .if_branches(branches)
        .iter()
        .any(|branch| ends_in_value(branch.block))
        || else_block.is_some_and(ends_in_value)
}

fn tail_if_is_valueless(arena: &ArenaProgram, tail: StmtId, purpose: TailCheckingPurpose) -> bool {
    match arena.arena.stmt_kind(tail) {
        ArenaStmtKind::If { else_block, .. } => !if_stmt_may_produce_value(arena, tail)
            || (purpose == TailCheckingPurpose::ProcCompletion && else_block.is_none()),
        _ => false,
    }
}

fn tail_stmt_requires_value_checking(arena: &ArenaProgram, tail: StmtId, purpose: TailCheckingPurpose) -> bool {
    !tail_if_is_valueless(arena, tail, purpose) && matches!(arena.arena.stmt_kind(tail),
        ArenaStmtKind::Expr(_) | ArenaStmtKind::Command(_) | ArenaStmtKind::TailBareIdent(_)
        | ArenaStmtKind::Match { .. } | ArenaStmtKind::If { .. } | ArenaStmtKind::Return(_)
        | ArenaStmtKind::Exit(_) | ArenaStmtKind::Break { .. } | ArenaStmtKind::Continue)
}

pub(crate) fn proc_tail_requires_value_checking(arena: &ArenaProgram, tail: StmtId) -> bool {
    tail_stmt_requires_value_checking(arena, tail, TailCheckingPurpose::ProcCompletion)
}

/// Returns true if the block can break the current loop, explicitly exit, or
/// propagate an error. Flow is read from the AST, without recovered types.
#[allow(dead_code)]
fn block_has_exit_point_ast(arena: &ArenaProgram, block_id: BlockId) -> bool {
    let flow = block_control_flow(arena, block_id, &FlowFacts::AST_ONLY);
    flow.breaks_target || flow.exits || flow.propagates
}

impl Checker {
    pub(super) fn stream_pipeline_callback_is_required_arena(
        &self,
        arena: &ArenaProgram,
        input: ExprId,
        stages: ArenaRange,
        stage_index: usize,
    ) -> bool {
        let facts = self.checked_flow_facts();
        let pipeline_stages = pipeline_flow_stages(arena, stages, true);
        let downstream_pulls = pipeline_downstream_pulls(arena, &pipeline_stages, &facts);
        let mut cardinality = expression_cardinality(arena, input, &facts);
        for (index, stage) in pipeline_stages.iter().copied().enumerate() {
            match stage {
                PipelineFlowStage::Expression(_) => {
                    cardinality = StreamCardinality::Maybe;
                }
                PipelineFlowStage::Stream {
                    kind,
                    args,
                    block,
                    ..
                } => {
                    let required = block.is_some()
                        && callback_demand(downstream_pulls[index + 1], cardinality, kind)
                            == CallbackDemand::Required;
                    if index == stage_index {
                        return required;
                    }
                    cardinality = stage_output_cardinality(
                        arena,
                        cardinality,
                        kind,
                        args,
                        block,
                        &facts,
                    );
                }
            }
        }
        false
    }

    pub(super) fn stream_pipeline_never_pulls(&self, arena: &ArenaProgram, stages: ArenaRange) -> bool {
        pipeline_downstream_pulls(arena, &pipeline_flow_stages(arena, stages, true), &self.checked_flow_facts())[0].never
    }

    pub(super) fn stream_loop_body_may_enter(&self, arena: &ArenaProgram, kind: super::stream_origins::StreamLoopKind) -> bool {
        match kind {
            super::stream_origins::StreamLoopKind::For(iter) => expression_cardinality(arena, iter, &self.checked_flow_facts()) != StreamCardinality::Empty,
            super::stream_origins::StreamLoopKind::While(condition) => bool_literal(arena, condition) != Some(false),
            super::stream_origins::StreamLoopKind::Loop => true,
        }
    }

    pub(super) fn stream_condition_may_be_false(&self, arena: &ArenaProgram, condition: ExprId) -> bool {
        bool_literal(arena, condition) != Some(true)
    }

    fn advance_stream_flow(&mut self, arena: &ArenaProgram, statement: StmtId) {
        let flow = stmt_control_flow_walk(arena, statement, &self.memoized_flow_facts());
        self.stream_origin_inputs.flow_memo.finish(statement, flow);
        if !flow.completes { self.boundary.stream_flow = super::stream_origins::StreamFlow::Dead; }
    }

    pub(super) fn stream_block_may_complete(&self, arena: &ArenaProgram, block: BlockId) -> bool {
        block_control_flow(arena, block, &self.memoized_flow_facts()).completes
    }

    pub(super) fn stream_expr_may_complete(&self, arena: &ArenaProgram, expression: ExprId) -> bool {
        expr_control_flow(arena, expression, &self.memoized_flow_facts()).completes
    }

    fn memoized_flow_facts(&self) -> FlowFacts<'_> {
        FlowFacts { memo: self.stream_origin_inputs.flow_memo.view(), ..self.checked_flow_facts() }
    }

    fn checked_flow_facts(&self) -> FlowFacts<'_> {
        FlowFacts {
            bindings: Some(&self.resolved_bindings),
            checker_expression_types: Some(&self.expr_types),
            expression_types: None,
            expression_types_by_id: None,
            conversions: Some(&self.conversions),
            conversions_by_id: None,
            builtin_calls: Some(&self.builtin_calls),
            cardinality_preserving_collection_calls: Some(
                &self.cardinality_preserving_collection_calls,
            ),
            argument_bindings: Some(&self.argument_bindings),
            propagating_error_spans: None,
            checker_propagating_error_spans: Some(&self.propagating_error_spans),
            latent_stream_error_spans: Some(&self.latent_stream_error_spans),
            fallible_pipeline_stage_spans: Some(&self.fallible_pipeline_stage_spans),
            propagating_stage_callback_spans: Some(&self.propagating_stage_callback_spans),
            exhaustive_match_spans: Some(&self.exhaustive_match_spans),
            cardinality_cache: None,
            exhaustiveness: Some(self.exhaustiveness_facts()),
            propagating_statements: Some(&self.propagating_statements),
            propagating_conditions: Some(&self.propagating_conditions),
            memo: None,
        }
    }

    fn block_never_falls_through_checked_arena(
        &self,
        arena: &ArenaProgram,
        block_id: BlockId,
    ) -> bool {
        !block_control_flow(arena, block_id, &self.memoized_flow_facts()).completes
    }

    pub(super) fn publish_value_block_exit_arena(&mut self, arena: &ArenaProgram, expression: ExprId) {
        let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(expression) else {
            return;
        };
        if self.block_never_falls_through_checked_arena(arena, block) {
            self.definitely_exiting_block_spans
                .insert(arena.arena.span(arena.arena.block(block).span));
        }
    }

    pub(super) fn block_has_exit_point_arena(&self, arena: &ArenaProgram, block_id: BlockId) -> bool {
        let flow = block_control_flow(arena, block_id, &self.checked_flow_facts());
        flow.breaks_target || flow.exits || flow.propagates
    }
}

/// The checker facts that decide which values a set of patterns covers.
#[derive(Clone, Copy)]
pub(super) struct ExhaustivenessFacts<'a> {
    pub(super) type_defs: &'a FxHashMap<Name, TypeDefBody>,
    pub(super) tag_variants: &'a FxHashMap<Name, TagVariantInfo>,
    pub(super) pattern_types: &'a FxHashMap<crate::syntax::arena::PatternId, Type>,
    pub(super) inferred_variant_patterns:
        &'a std::collections::BTreeMap<Span, super::InferredVariantPattern>,
    pub(super) error_families: &'a FxHashMap<Name, super::ErrorFamilyInfo>,
}

impl ExhaustivenessFacts<'_> {
    /// The variant names of the enum `type_name`, or `None` when no
    /// declaration of it is visible here. An enum declared in this module is
    /// read from its definition; one imported under a namespace is read from
    /// its constructors, which an import brings in all together.
    pub(super) fn enum_variants(&self, type_name: Name) -> Option<Vec<Name>> {
        let declared = self.type_defs.get(&type_name).or_else(|| {
            self.type_defs.values().find(|body| {
                matches!(body, TypeDefBody::TagUnion(variants)
                    if variants.first().is_some_and(|variant| variant.type_name == type_name))
            })
        });
        if let Some(TypeDefBody::TagUnion(variants)) = declared {
            return Some(variants.iter().map(|variant| variant.name).collect());
        }
        let mut names: Vec<Name> = self
            .tag_variants
            .iter()
            .filter(|(_, info)| info.type_name == type_name)
            .map(|(spelling, _)| unqualified_name(*spelling))
            .collect();
        names.sort_by_key(|name| name.as_str().to_string());
        names.dedup();
        (!names.is_empty()).then_some(names)
    }
}

/// The last segment of a constructor or facet spelling: `Binary` for both
/// `Binary` and `kinds.Binary`.
fn unqualified_name(name: Name) -> Name {
    match name.as_str().rsplit_once('.') {
        Some((_, member)) => Name::intern(member),
        None => name,
    }
}

/// What the unguarded patterns of a match cover of an enum or error family
/// subject.
#[derive(Default)]
pub(super) struct VariantCoverage {
    /// A wildcard, a binding, or a test for the whole family.
    pub(super) catch_all: bool,
    /// Enum variants and `Ok`/`Err`, by unqualified name, matched whatever
    /// their payload is.
    pub(super) constructors: FxHashSet<Name>,
    /// The same names, where the payload pattern leaves some payload unmatched.
    pub(super) partial_constructors: FxHashSet<Name>,
    /// Error variants matched whatever their payload is.
    pub(super) error_variants: FxHashSet<Name>,
    /// Facets tested for, by unqualified name.
    pub(super) facets: FxHashSet<Name>,
    booleans: [bool; 2],
}

impl VariantCoverage {
    /// Whether some pattern matches every value of `variant` of an error
    /// family.
    pub(super) fn covers_error_variant(
        &self,
        name: Name,
        variant: &super::ErrorVariantInfo,
    ) -> bool {
        self.error_variants.contains(&name)
            || variant
                .facets
                .iter()
                .any(|facet| self.facets.contains(&unqualified_name(*facet)))
    }
}

/// Whether `pattern` matches every value of its position's type.
fn pattern_is_irrefutable(
    arena: &ArenaProgram,
    pattern: crate::syntax::arena::PatternId,
    variants: &FxHashMap<Name, TagVariantInfo>,
) -> bool {
    use crate::syntax::arena::ArenaPatternKind;
    match arena.arena.pattern(pattern).kind {
        ArenaPatternKind::Group(child) | ArenaPatternKind::Alias { pattern: child, .. } => {
            pattern_is_irrefutable(arena, child, variants)
        }
        ArenaPatternKind::Alternation(items) => arena
            .arena
            .pattern_ids(items)
            .any(|child| pattern_is_irrefutable(arena, child, variants)),
        ArenaPatternKind::Wildcard => true,
        ArenaPatternKind::Binding(name) => !variants.contains_key(&name),
        ArenaPatternKind::Tuple(items) => arena
            .arena
            .pattern_ids(items)
            .all(|item| pattern_is_irrefutable(arena, item, variants)),
        // A record shape can reject dynamic payloads even when all fields bind.
        ArenaPatternKind::Record { .. } => false,
        _ => false,
    }
}

/// Adds what `pattern` covers to `coverage`. A target-typed `.Name` pattern
/// counts as the qualified pattern the checker resolved it to.
pub(super) fn collect_variant_coverage(
    arena: &ArenaProgram,
    pattern: crate::syntax::arena::PatternId,
    facts: &ExhaustivenessFacts<'_>,
    coverage: &mut VariantCoverage,
) {
    use crate::syntax::arena::ArenaPatternKind;
    let node = arena.arena.pattern(pattern);
    let kind = if node.kind.is_inferred_variant() {
        match facts
            .inferred_variant_patterns
            .get(&arena.arena.span(node.span))
        {
            Some(resolved) => resolved.qualify(&node.kind),
            // An unresolved `.Name` already has its own diagnostic.
            None => return,
        }
    } else {
        node.kind.clone()
    };
    match kind {
        ArenaPatternKind::Group(child) | ArenaPatternKind::Alias { pattern: child, .. } => {
            collect_variant_coverage(arena, child, facts, coverage);
        }
        ArenaPatternKind::Alternation(items) => {
            for item in arena.arena.pattern_ids(items) {
                collect_variant_coverage(arena, item, facts, coverage);
            }
        }
        ArenaPatternKind::Wildcard => coverage.catch_all = true,
        ArenaPatternKind::Binding(name) if !facts.tag_variants.contains_key(&name) => {
            coverage.catch_all = true;
        }
        ArenaPatternKind::Binding(name) => {
            coverage.constructors.insert(unqualified_name(name));
        }
        ArenaPatternKind::Constructor { name, arg }
            if arg.is_none_or(|arg| pattern_is_irrefutable(arena, arg, facts.tag_variants)) =>
        {
            coverage.constructors.insert(unqualified_name(name));
        }
        ArenaPatternKind::Constructor { name, .. } => {
            coverage.partial_constructors.insert(unqualified_name(name));
        }
        ArenaPatternKind::ErrorVariant {
            family,
            variant,
            fields,
        } => {
            // `namespace.Variant` of an imported enum parses as this shape.
            if fields.len == 0
                && facts
                    .tag_variants
                    .contains_key(&Name::dotted(family, variant))
            {
                coverage.constructors.insert(variant);
            } else if arena
                .arena
                .pattern_fields(fields)
                .iter()
                .all(|field| pattern_is_irrefutable(arena, field.pattern, facts.tag_variants))
            {
                // `Enum.Variant` is rejected where it stands, so it covers
                // what its bare spelling would.
                if facts.tag_variants.get(&variant).is_some_and(|info| info.type_name == family) {
                    coverage.constructors.insert(variant);
                } else {
                    coverage.error_variants.insert(variant);
                }
            }
        }
        ArenaPatternKind::Facet(name) => {
            coverage.facets.insert(unqualified_name(name));
        }
        ArenaPatternKind::TestName { .. } | ArenaPatternKind::Type { .. } => {
            match facts.pattern_types.get(&pattern) {
                Some(Type::ErrorVariant { variant, .. }) => {
                    coverage.error_variants.insert(*variant);
                }
                Some(Type::ErrorFacet(facet)) => {
                    coverage.facets.insert(unqualified_name(*facet));
                }
                Some(Type::ErrorFamily(_) | Type::Error) => coverage.catch_all = true,
                _ => {}
            }
        }
        ArenaPatternKind::Literal(expr) => {
            if let ArenaExprKind::Bool(value) = arena.arena.expr_kind(expr) {
                coverage.booleans[usize::from(value)] = true;
            }
        }
        ArenaPatternKind::Record { .. }
        | ArenaPatternKind::List { .. }
        | ArenaPatternKind::Tuple(_)
        | ArenaPatternKind::Text(_)
        | ArenaPatternKind::TextHole { .. } => {}
    }
}

/// Returns true if a match on `value_ty` with the given arms is exhaustive —
/// i.e. every possible value is matched. This is true when the match has a
/// catch-all (wildcard or non-tag-variant binding) or, for an enum or an
/// error family, when every variant is explicitly covered.
fn match_is_exhaustive_arena(
    arena: &ArenaProgram,
    value_ty: &Type,
    arms: &[crate::syntax::arena::ArenaMatchArm],
    facts: &ExhaustivenessFacts<'_>,
) -> bool {
    patterns_are_exhaustive_arena(
        arena,
        value_ty,
        arms.iter()
            .filter(|arm| arm.guard.is_none())
            .map(|arm| arm.pattern),
        facts,
    )
}

/// The types the type tests of a pattern check for, over every alternative.
/// `pattern_types` holds the checked type of each type-test pattern.
pub(super) fn collect_tested_types_arena(
    arena: &ArenaProgram,
    pattern: crate::syntax::arena::PatternId,
    pattern_types: &FxHashMap<crate::syntax::arena::PatternId, Type>,
    tested: &mut Vec<Type>,
) {
    use crate::syntax::arena::ArenaPatternKind;
    match arena.arena.pattern(pattern).kind {
        ArenaPatternKind::Group(child) | ArenaPatternKind::Alias { pattern: child, .. } => {
            collect_tested_types_arena(arena, child, pattern_types, tested)
        }
        ArenaPatternKind::Alternation(items) => {
            for item in arena.arena.pattern_ids(items) {
                collect_tested_types_arena(arena, item, pattern_types, tested);
            }
        }
        ArenaPatternKind::TestName { .. } | ArenaPatternKind::Type { .. } => {
            tested.extend(pattern_types.get(&pattern).cloned());
        }
        _ => {}
    }
}

pub(super) fn patterns_are_exhaustive_arena(
    arena: &ArenaProgram,
    value_ty: &Type,
    patterns: impl Iterator<Item = crate::syntax::arena::PatternId>,
    facts: &ExhaustivenessFacts<'_>,
) -> bool {
    use crate::syntax::arena::ArenaPatternKind;
    // Patterns match the value, which is a value of the base type.
    let value_ty = value_ty.unvalidated();
    let tag_variants = facts.tag_variants;
    let mut pending: Vec<_> = patterns.collect();
    let mut patterns = Vec::new();
    while let Some(pattern) = pending.pop() {
        match arena.arena.pattern(pattern).kind {
            ArenaPatternKind::Group(child) | ArenaPatternKind::Alias { pattern: child, .. } => {
                pending.push(child)
            }
            ArenaPatternKind::Alternation(items) => pending.extend(arena.arena.pattern_ids(items)),
            _ => patterns.push(pattern),
        }
    }
    let mut coverage = VariantCoverage::default();
    let mut empty_list = false;
    let mut nonempty_list = false;
    let mut tested = Vec::new();
    for pattern in patterns {
        if matches!(value_ty, Type::Union(_)) {
            collect_tested_types_arena(arena, pattern, facts.pattern_types, &mut tested);
        }
        // A type test covers only the values of the tested type, so it is a
        // catch-all for an error family subject and for nothing else.
        let type_test = matches!(
            arena.arena.pattern(pattern).kind,
            ArenaPatternKind::TestName { .. } | ArenaPatternKind::Type { .. }
        );
        if !type_test || matches!(value_ty, Type::ErrorFamily(_)) {
            collect_variant_coverage(arena, pattern, facts, &mut coverage);
        }
        if coverage.catch_all {
            return true;
        }
        if matches!(value_ty, Type::List(_))
            && let ArenaPatternKind::List { elements, rest } = arena.arena.pattern(pattern).kind
        {
            let count = arena.arena.pattern_ids(elements).count();
            if count == 0 {
                if rest.is_some() { return true; }
                empty_list = true;
            } else if count == 1 && rest.is_some() && arena.arena.pattern_ids(elements).all(|child| matches!(arena.arena.pattern(child).kind, ArenaPatternKind::Wildcard) || matches!(arena.arena.pattern(child).kind, ArenaPatternKind::Binding(name) if !tag_variants.contains_key(&name))) {
                nonempty_list = true;
            }
        }
    }
    match value_ty {
        Type::List(_) => empty_list && nonempty_list,
        Type::Bool => coverage.booleans.iter().all(|value| *value),
        // A union is covered when each member has a type test that accepts it.
        Type::Union(members) => members
            .iter()
            .all(|member| tested.iter().any(|tested| member.matches_expected(tested))),
        Type::Result(_, _) => {
            coverage.constructors.contains(&Name::intern("Ok"))
                && coverage.constructors.contains(&Name::intern("Err"))
        }
        Type::Tag(name) => facts.enum_variants(*name).is_some_and(|variants| {
            variants
                .iter()
                .all(|variant| coverage.constructors.contains(variant))
        }),
        // A family whose declaration is visible is closed: its variants are
        // all the values there are.
        Type::ErrorFamily(family) => facts.error_families.get(family).is_some_and(|info| {
            info.variants
                .iter()
                .all(|(name, variant)| coverage.covers_error_variant(*name, variant))
        }),
        _ => false,
    }
}

/// Arena-native mirror of `check_stmt` and the block/binding/assignment
/// machinery it depends on.
impl Checker {
    pub(super) fn define_binding_target_arena(
        &mut self,
        arena: &ArenaProgram,
        target: BindingTargetId,
        ty: &Type,
        mutable: bool,
        span: Span,
        origin: &super::stream_origins::StreamOrigins,
    ) {
        match &arena.arena.binding_target(target).kind {
            ArenaBindingTargetKind::Name(name) => {
                if name.as_str() == "_" {
                    return;
                }
                if self.current_scope().contains_key(name) || self.tag_variants.contains_key(name) {
                    self.error(
                        span,
                        "duplicate name in scope",
                        DiagnosticCode::CheckDuplicateName,
                    );
                }
                let mut binding = if self.boundary.in_pure && mutable {
                    Binding::pure_local_var(ty.clone())
                } else {
                    Binding::new(ty.clone(), mutable)
                };
                binding.stream_origins = origin.clone();
                self.define(*name, binding, span);
            }
            ArenaBindingTargetKind::Record { fields, .. } => {
                let resolved = match self.type_constraints.resolve(ty) {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        self.error(span, &format!("destructured value type cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference);
                        Type::Unknown
                    }
                };
                let inferred_record = matches!(ty.unvalidated(), Type::Inference(_))
                    && matches!(resolved.unvalidated(), Type::Inference(_) | Type::Record(_));
                let record_fields = match resolved.unvalidated() {
                    Type::Record(fields) => Some(fields),
                    Type::Unknown | Type::Inference(_) => None,
                    _ => {
                        self.error(
                            span,
                            "record destructuring requires a record value",
                            DiagnosticCode::CheckDestructureType,
                        );
                        None
                    }
                };
                let mut names = FxHashSet::default();
                let mut unknown = Vec::new();
                for field in arena.arena.destructure_fields(*fields) {
                    let field_span = arena.arena.span(field.span);
                    let repeated = !names.insert(field.name);
                    if repeated {
                        self.error(
                            field_span,
                            "duplicate destructured field",
                            DiagnosticCode::CheckDestructureField,
                        );
                    }
                    let field_ty = if inferred_record {
                        match self.type_constraints.project_record_field(ty.unvalidated(), field.name, 1, field_span) {
                            Ok(field_ty) => field_ty,
                            Err(conflict) => {
                                self.expect_type(&conflict.expected, &conflict.actual, conflict.contribution);
                                Type::Unknown
                            }
                        }
                    } else {
                        record_fields.and_then(|fields| fields.get(&field.name)).cloned().unwrap_or(Type::Unknown)
                    };
                    if !inferred_record
                        && !repeated
                        && let Some(record_fields) = record_fields
                        && !record_fields.is_empty()
                        && !record_fields.contains_key(&field.name)
                    {
                        let shorthand = matches!(
                            &arena.arena.binding_target(field.target).kind,
                            ArenaBindingTargetKind::Name(name) if *name == field.name
                        );
                        unknown.push(UnknownDestructuredField { name: field.name, span: field_span, shorthand });
                    }
                    let field_origin = self.project_stream_origin(origin, &[super::stream_origins::StreamProjection::Field(field.name)], field_span);
                    self.define_binding_target_arena(
                        arena,
                        field.target,
                        &field_ty,
                        mutable,
                        field_span,
                        &field_origin,
                    );
                }
                if let Some(record_fields) = record_fields {
                    self.report_unknown_destructured_fields(&unknown, &names, record_fields);
                }
            }
        }
    }

    /// Names the fields a destructured record has. A `Map` yields
    /// `{key, value}` records, so a pattern that names its own bindings
    /// instead, as in `for {name, count} in counts`, gets one diagnostic with
    /// the pattern to write. Which name stands for which field is a guess from
    /// their order, so the help carries no replacement to apply.
    fn report_unknown_destructured_fields(
        &mut self,
        unknown: &[UnknownDestructuredField],
        selected: &FxHashSet<Name>,
        fields: &BTreeMap<Name, Type>,
    ) {
        let entry = [Name::intern("key"), Name::intern("value")];
        let unbound: Vec<Name> = entry.into_iter().filter(|name| !selected.contains(name)).collect();
        let renames = fields.len() == entry.len()
            && entry.iter().all(|name| fields.contains_key(name))
            && unbound.len() == unknown.len()
            && unknown.iter().all(|field| field.shorthand);
        let mut known: Vec<String> = fields.keys().map(|name| format!("`{name}`")).collect();
        known.sort();
        let note = format!("the fields are {}", known.join(", "));
        let report = |name: Name, span: Span| {
            Diagnostic::error(format!("unknown destructured field `{name}`"))
                .with_code(DiagnosticCode::CheckDestructureField)
                .with_label(Label::primary(span, "the record has no field of this name"))
                .with_note(note.clone())
        };
        if renames && let Some(first) = unknown.first() {
            let pairs: Vec<String> =
                unbound.iter().zip(unknown).map(|(field, binding)| format!("{field}: {}", binding.name)).collect();
            self.diagnostics.push(report(first.name, first.span).with_fix_hint(FixHint::new(format!(
                "name the field before the binding: `{}`",
                pairs.join(", ")
            ))));
            return;
        }
        for UnknownDestructuredField { name, span, .. } in unknown {
            let mut diagnostic = report(*name, *span);
            let candidates = fields.keys().map(|field| field.as_str().to_string());
            if let Some(nearby) = super::method::nearest_name(name.as_str().as_ref(), candidates) {
                diagnostic = diagnostic.with_note(format!("did you mean `{nearby}`?"));
            }
            self.diagnostics.push(diagnostic);
        }
    }

    fn resolve_compound_operand(&mut self, ty: &Type, span: Span) -> Result<Type, ()> {
        self.type_constraints.resolve(ty).map_err(|error| {
            self.error(span, &format!("compound assignment type cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference);
        })
    }

    fn check_unresolved_compound_assignment(
        &mut self,
        rhs_expression: ExprId,
        op: AssignOp,
        left: &Type,
        right: &Type,
        span: Span,
        value_span: Span,
    ) -> Type {
        let Ok(left) = self.resolve_compound_operand(left, span) else { return Type::Invalid };
        let Ok(right) = self.resolve_compound_operand(right, value_span) else { return Type::Invalid };
        let binary = match op {
            AssignOp::Add => BinaryOp::Add,
            AssignOp::Sub => BinaryOp::Sub,
            AssignOp::Mul => BinaryOp::Mul,
            AssignOp::Div => BinaryOp::Div,
            AssignOp::Rem => BinaryOp::Rem,
            AssignOp::Set => unreachable!("an unresolved compound assignment is not a plain assignment"),
        };
        let operator = crate::sema::sealed_operation::arithmetic_operator(binary).expect("arithmetic syntax has a sealed operator");
        let site = Span::new(span.source_id, span.start(), value_span.end());
        let owner = self.constraint_scope();
        let result = match self.type_constraints.source_sealed_operation(owner, site) {
            Some(operation) => operation.result().expect("arithmetic operations have a value result").clone(),
            None => {
                let level = self.stream_origin_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner))).map_or(0, |declaration| declaration.solver_level());
                self.type_constraints.fresh_at_level(site, level)
            }
        };
        let operation = crate::sema::sealed_operation::SealedBinaryOperation { operator, left, right, result: result.clone(), span: site };
        if let Err(error) = self.type_constraints.register_source_sealed_operation(owner, operation).and_then(|_| self.type_constraints.solve_sealed_operations()) {
            self.error(site, &error.to_string(), DiagnosticCode::CheckOperatorType);
            return Type::Invalid;
        }
        self.compound_assignment_operations.insert(rhs_expression, site);
        result
    }

    pub(super) fn check_compound_assignment_op(
        &mut self,
        op: AssignOp,
        left: &Type,
        right: &Type,
        op_span: Span,
        rhs_span: Span,
    ) -> Type {
        let Ok(mut left) = self.resolve_compound_operand(left, op_span) else { return Type::Invalid };
        let Ok(mut right) = self.resolve_compound_operand(right, rhs_span) else { return Type::Invalid };
        if matches!(right, Type::Inference(_)) {
            let target = match (&left, op) {
                (Type::Int | Type::UInt, _) => Some(left.clone()),
                (Type::Float, op) if op != AssignOp::Rem => Some(Type::Float),
                (Type::Duration, AssignOp::Add | AssignOp::Sub) => Some(Type::Duration),
                (Type::Duration, AssignOp::Mul | AssignOp::Div) => Some(Type::Int),
                _ => None,
            };
            if let Some(target) = target {
                let diagnostic_start = self.diagnostics.len();
                self.expect_type(&target, &right, rhs_span);
                if self.diagnostics[diagnostic_start..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                    return Type::Invalid;
                }
                let Ok(resolved) = self.resolve_compound_operand(&right, rhs_span) else { return Type::Invalid };
                right = resolved;
            }
        }
        let right = right.unvalidated();
        if op == AssignOp::Add && matches!(left, Type::Inference(_)) && matches!(right, Type::List(_)) {
            let diagnostic_start = self.diagnostics.len();
            self.expect_type(&left, right, rhs_span);
            if self.diagnostics[diagnostic_start..].iter().any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error) {
                return Type::Invalid;
            }
            let Ok(resolved) = self.resolve_compound_operand(&left, op_span) else { return Type::Invalid };
            left = resolved;
        }
        let left = &left;
        if left == &Type::Duration {
            let valid = matches!(
                (op, right),
                (AssignOp::Add | AssignOp::Sub, Type::Duration)
                    | (AssignOp::Mul | AssignOp::Div, Type::Int)
            );
            if !valid {
                self.error(
                    rhs_span,
                    "invalid Duration compound assignment dimensions",
                    DiagnosticCode::CheckOperatorType,
                );
            }
            return Type::Duration;
        }
        if op == AssignOp::Add
            && matches!(left.unvalidated(), Type::List(_) | Type::Str)
            && left
                .validated()
                .is_none_or(|validated| validated.validation().survives_concatenation())
        {
            self.expect_type(left.unvalidated(), right, rhs_span);
            return left.clone();
        }
        if matches!(left, Type::Float) && op != AssignOp::Rem {
            if !matches!(right, Type::Float | Type::Unknown) {
                self.error(
                    rhs_span,
                    "compound assignment requires Float operands",
                    DiagnosticCode::CheckOperatorType,
                );
            }
            return Type::Float;
        }
        if !matches!(left, Type::Int | Type::UInt | Type::Unknown) {
            let symbol = match op {
                AssignOp::Add => "+=",
                AssignOp::Sub => "-=",
                AssignOp::Mul => "*=",
                AssignOp::Div => "/=",
                _ => "%=",
            };
            let mut diagnostic = Diagnostic::error(format!("`{symbol}` is not defined for {left}"))
                .with_code(DiagnosticCode::CheckOperatorType)
                .with_label(Label::primary(
                    op_span,
                    "compound assignment requires Int or Float operands",
                ));
            if *left.unvalidated() == Type::Path {
                diagnostic = diagnostic.with_note(
                    "compound assignment never joins paths; write `target = target / name`",
                );
            }
            if left.int_range().is_some() {
                diagnostic = diagnostic.with_note(
                    "arithmetic on a bounded integer returns its base type, which is not known to stay in the range; assign the validated result, as in `n = (n + 1).require(T)?`",
                );
            }
            self.diagnostics.push(diagnostic);
            return left.clone();
        }
        if !matches!(right, Type::Int | Type::UInt | Type::Unknown) {
            self.error(
                rhs_span,
                "compound assignment requires Int operands",
                DiagnosticCode::CheckOperatorType,
            );
        }
        Type::Int
    }

    pub(super) fn apply_narrowings(&mut self, narrowings: &[Narrowing]) {
        for narrowing in narrowings {
            let Some(binding) = self.lookup(narrowing.name).cloned() else {
                continue;
            };
            if !binding.proof.accepts(narrowing) {
                continue;
            }
            let mut field_view = false;
            let ty = match &narrowing.refinement {
                super::proof::Refinement::Type(ty) => ty.clone(),
                super::proof::Refinement::NonNull { source, subject, comparison } => {
                    let owner = self.constraint_scope();
                    let source = Type::Inference(*source);
                    let existing = self.type_constraints.existing_non_null_guard(owner, &source, *subject, *comparison);
                    let (guard, view) = match existing {
                        Some((guard, view)) => (Ok(guard), view),
                        None => {
                            let view = self.fresh_wrapper_type(*subject);
                            (self.type_constraints.register_non_null_guard(owner, source, view.clone(), *subject, *comparison), view)
                        }
                    };
                    match guard {
                        Ok(guard) => {
                            field_view = true;
                            self.scopes.last_mut().expect("narrowing has a lexical scope").guard = Some(guard);
                        }
                        Err(error) => {
                            self.error(*subject, &format!("guarded view source is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                            continue;
                        }
                    }
                    view
                }
            };
            let mut narrowed = binding;
            if narrowed.unrefined_ty.is_none() {
                narrowed.unrefined_ty = Some(narrowed.ty.clone());
            }
            if !super::proof::replace_projection(
                &mut narrowed.ty,
                &narrowing.path,
                ty.clone(),
            ) {
                if !field_view || narrowing.path.is_empty() { continue; }
                narrowed.guarded_field_views = narrowed.guarded_field_views.iter()
                    .filter(|(existing, _)| existing.path != narrowing.path)
                    .cloned()
                    .chain(std::iter::once((narrowing.clone(), ty.clone())))
                    .collect();
            }
            self.current_scope_mut().insert(narrowing.name, narrowed);
        }
    }

    pub(super) fn check_loop_control(&mut self, span: Span, is_break: bool) {
        if self.boundary.loop_depth > 0 {
            return;
        }
        if self.boundary.in_defer_block {
            self.error(
                span,
                "loop control cannot leave a deferred cleanup block",
                DiagnosticCode::CheckDeferControlFlow,
            );
            return;
        }
        let message = if !self.boundary.item_frames.iter().any(super::ItemFrame::is_stage) {
            if is_break {
                "`break` is valid only inside while or for loops"
            } else {
                "`continue` is valid only inside while or for loops"
            }
        } else if is_break {
            "`break` cannot target a structured stream stage"
        } else {
            "`continue` cannot target a structured stream stage"
        };
        self.error(span, message, DiagnosticCode::CheckLoopControl);
    }

    /// Assertion is explicit, so a Bool in statement position is rejected
    /// rather than asserted or silently discarded. Statement use is decided
    /// from the checked type and its consumer, never from a runtime value.
    pub(super) fn reject_bool_statement(
        &mut self,
        source: &str,
        ty: &Type,
        statement: Span,
    ) -> bool {
        self.reject_bool_statement_with_source_fix(Some(source), ty, statement)
    }

    /// A direct proc invocation can deliberately return a flag that its caller
    /// ignores. Inserting an assertion would choose behavior for the caller.
    /// Keep the exact comparison and pure-predicate repairs.
    fn bool_statement_expression_source<'a>(
        &self,
        arena: &ArenaProgram,
        source: &'a str,
        ty: &Type,
        mut expression: ExprId,
    ) -> Option<&'a str> {
        use crate::sema::types::CallableKind;

        if *ty != Type::Bool {
            return Some(source);
        }
        let callee = loop {
            match arena.arena.expr_kind(expression) {
                ArenaExprKind::Try(inner) => expression = inner,
                ArenaExprKind::ValuePipelineCall { call, .. } => expression = call,
                ArenaExprKind::Call { callee, .. } => break callee,
                _ => return Some(source),
            }
        };
        let span = arena.arena.expr_span(expression);
        let effectful = self.api_calls.get(&span).is_some_and(|call| !call.sig.pure)
            || self.typed_callable_calls.get(&span).is_some_and(|callable| callable.kind != CallableKind::Pure)
            || self.static_callable_aliases.get(&arena.arena.expr_span(callee)).is_some_and(|alias| alias.kind != CallableKind::Pure)
            || self.scheme_callable_calls.get(&crate::sema::schemes::InstantiationSite::call(span))
                .and_then(|id| self.scheme_callable_relationship(*id).ok())
                .is_some_and(|relationship| relationship.canonical().scheme().kind() != CallableKind::Pure)
            || matches!(
                arena.arena.expr_kind(callee),
                ArenaExprKind::Ident(name) if self.procs.contains_key(&name)
                    && matches!(self.lookup_value_binding_for_expr(arena, callee), super::ValueBindingLookup::NoSite)
            )
            || self.resolve_callable_alias_target(arena, callee).is_some_and(|alias| alias.kind != CallableKind::Pure)
            || match self.expr_types.get_expr(arena, callee) {
                Some(Type::Function(kind)) => *kind != CallableKind::Pure,
                Some(Type::Callable(callable)) => callable.kind != CallableKind::Pure,
                _ => false,
            };
        (!effectful).then_some(source)
    }

    pub(super) fn reject_bool_statement_without_source_fix(
        &mut self,
        ty: &Type,
        statement: Span,
    ) -> bool {
        self.reject_bool_statement_with_source_fix(None, ty, statement)
    }

    fn reject_bool_statement_with_source_fix(
        &mut self,
        source: Option<&str>,
        ty: &Type,
        statement: Span,
    ) -> bool {
        if *ty != Type::Bool {
            return false;
        }
        let mut diagnostic = Diagnostic::error("Bool expression statement is not an assertion")
            .with_code(DiagnosticCode::CheckBoolStatement)
            .with_label(Label::primary(
                statement,
                "use `assert <expr>` to assert it, or `let _ = <expr>` to discard it",
            ));
        if let Some(fix) = source.and_then(|source| bool_statement_assert_fix(source, statement)) {
            diagnostic = diagnostic.with_fix_hint(fix);
        }
        self.diagnostics.push(diagnostic);
        true
    }

    fn statement_result_with_unit_payload(&mut self, actual: &Type, value: Span) -> Type {
        if matches!(actual, Type::Inference(_))
            && let Ok(resolved) = self.type_constraints.resolve(actual)
        {
            if !matches!(resolved, Type::Inference(_)) {
                return self.statement_result_with_unit_payload(&resolved, value);
            }
            if self.boundary.in_pure {
                self.expect_type(&Type::Unit, actual, value);
                return Type::Unit;
            }
            return match self.type_constraints.constrain_result_pattern_subject(&resolved, value) {
                Ok(Type::Result(payload, error)) => {
                    self.expect_type(&Type::Unit, &payload, value);
                    Type::Result(Box::new(Type::Unit), error)
                }
                Ok(other) => other,
                Err(error) => {
                    self.error(value, &format!("statement result constraint failed: {error:?}"), DiagnosticCode::CheckLocalInference);
                    Type::Invalid
                }
            };
        }
        let Type::Result(payload, _) = actual else { return actual.clone() };
        if !payload.contains_inference() {
            return actual.clone();
        }
        let Ok(resolved) = self.type_constraints.resolve(actual) else { return actual.clone() };
        let Type::Result(payload, _) = &resolved else { return resolved };
        if matches!(**payload, Type::Inference(_)) {
            self.expect_type(&Type::Unit, payload, value);
            return self.type_constraints.resolve(&resolved).unwrap_or(resolved);
        }
        resolved
    }

    pub(super) fn check_unit_statement_value_tail(
        &mut self,
        source: Option<&str>,
        actual: &Type,
        statement: Span,
        value: Span,
        copy_update: Option<CopyUpdateMistake>,
        discard_fix: bool,
    ) -> Type {
        let actual = &self.statement_result_with_unit_payload(actual, value);
        if actual.is_result() {
            self.reject_discarded_value(actual, statement, value, discard_fix, copy_update);
            if expr_ty_auto_propagates(actual) {
                self.record_statement_error(actual, statement);
                self.statement_positions
                    .insert(statement, super::StatementPosition::Statement);
                return Type::Unit;
            }
        }
        self.statement_expression_spans.insert(value);
        let rejected_bool = if let Some(source) = source {
            self.reject_bool_statement(source, actual, statement)
        } else {
            self.reject_bool_statement_without_source_fix(actual, statement)
        };
        if !rejected_bool {
            self.record_statement_error(actual, statement);
            if !actual.is_result()
                && !self.is_inert_expression_discard(value)
                && !self.is_discardable_value(actual, value)
            {
                self.expect_type(&Type::Unit, actual, value);
            }
        }
        self.statement_positions
            .insert(statement, super::StatementPosition::Statement);
        Type::Unit
    }

    /// A statement keeps no value: `Unit` is discarded, `Result[Unit]`
    /// propagates its failure, and Bool has its own diagnostic. Any other
    /// value would be lost silently, so it must be bound, returned, used as a
    /// tail, or discarded with `let _ = ...`. The one consumer at statement
    /// level is the script exit status, which takes the final top-level
    /// statement's `Int`.
    ///
    /// `let _ = ` keeps the evaluation exactly, so it is offered as a safe fix
    /// when the statement is valid as an initializer (`discard_fix`). It is
    /// withheld from a `Result`, whose failure should be handled rather than
    /// dropped, and from a discarded copy update such as `items.push(x)`,
    /// whose only effect is the value it returns, and from a statement under
    /// a postfix `when` or `unless`, which a binding cannot take. The edit needs no source
    /// text, so it stays exact for statements of imported modules, which are
    /// checked against the entry script's text.
    ///
    /// A call whose signature is marked discardable is the exception: its
    /// value may be dropped once its failure has been propagated.
    pub(super) fn reject_discarded_value(
        &mut self,
        ty: &Type,
        statement: Span,
        value: Span,
        discard_fix: bool,
        copy_update: Option<CopyUpdateMistake>,
    ) {
        let ty = &self.statement_result_with_unit_payload(ty, value);
        if *ty == Type::Bool
            || ty.is_result_unit()
            || ty.matches_expected(&Type::Unit)
            || self.is_inert_expression_discard(value)
            || self.is_discardable_value(ty, value)
        {
            return;
        }
        if matches!(ty.unvalidated(), Type::Int | Type::UInt)
            && self.exit_status_statement == Some(statement)
        {
            return;
        }
        let diagnostic = if let Some(mistake) = copy_update {
            Diagnostic::error(mistake.message.clone())
                .with_label(Label::primary(value, mistake.message))
                .with_note(mistake.repair)
        } else if ty.is_result() {
            Diagnostic::error("ignored Result value")
                .with_label(Label::primary(value, format!("this {ty} is dropped; handle it with `?` or `??`, or discard it with `let _ = ...`")))
        } else {
            let guarded = self.guarded_statements.contains(&statement);
            let diagnostic =
                Diagnostic::error(format!("ignored `{ty}` value")).with_label(Label::primary(
                    value,
                    if guarded {
                        "bind it, return it, or discard it in an `if`: `if COND { let _ = ... }`"
                    } else {
                        "bind it, return it, or discard it with `let _ = ...`"
                    },
                ));
            if discard_fix && !guarded {
                diagnostic.with_fix_hint(FixHint::replacement(
                    Span::at(statement.source_id, statement.start()),
                    "discard with `let _ =`",
                    "let _ = ",
                ))
            } else {
                diagnostic
            }
        };
        self.diagnostics
            .push(diagnostic.with_code(DiagnosticCode::CheckIgnoredResult));
    }

    /// Drops the recorded `let _ = VALUE` bindings in the tail positions of
    /// `block`: its last statement, and the last statement of every branch
    /// when that statement is an `if` or a `match`. Those are the statements
    /// whose value the block's own value would become.
    fn forget_discardable_tail_bindings(&mut self, arena: &ArenaProgram, block: BlockId) {
        let Some(tail) = arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .last()
            .map(|tail| arena.arena.core_stmt_id(tail))
        else {
            return;
        };
        let stmt = arena.arena.stmt(tail);
        match stmt.kind {
            ArenaStmtKind::If {
                branches,
                else_block,
            } => {
                let blocks: Vec<BlockId> = arena
                    .arena
                    .if_branches(branches)
                    .iter()
                    .map(|branch| branch.block)
                    .chain(else_block)
                    .collect();
                for block in blocks {
                    self.forget_discardable_tail_bindings(arena, block);
                }
            }
            ArenaStmtKind::Match { arms, .. } => {
                let blocks: Vec<BlockId> = arena
                    .arena
                    .match_arms(arms)
                    .iter()
                    .map(|arm| arm.block)
                    .collect();
                for block in blocks {
                    self.forget_discardable_tail_bindings(arena, block);
                }
            }
            _ => {
                self.discardable_bindings.remove(&stmt.span);
            }
        }
    }

    /// Records an untyped `let _ = VALUE` whose value a statement may drop
    /// by itself. Tail checks remove the entry where the bare value would
    /// become its block's value.
    fn record_discardable_binding(
        &mut self,
        arena: &ArenaProgram,
        target: BindingTargetId,
        annotation: Option<TypeExprId>,
        initializer: ArenaExprOrRun,
        statement: Span,
    ) {
        let ArenaExprOrRun::Expr(value) = initializer else {
            return;
        };
        let value = arena.arena.expr_span(value);
        let discarded = matches!(
            arena.arena.binding_target(target).kind,
            ArenaBindingTargetKind::Name(name) if name == "_"
        );
        let droppable = self
            .expr_types
            .get(&value)
            .is_some_and(|ty| self.is_discardable_value(ty, value));
        if discarded && annotation.is_none() && droppable {
            self.discardable_bindings.insert(statement);
        }
    }

    /// Whether a statement may drop this value because the signature of the
    /// call that produced it says so. A `Result` is never dropped this way:
    /// the mark covers the success value, not the failure.
    pub(super) fn is_discardable_value(&self, ty: &Type, value: Span) -> bool {
        !ty.is_result() && self.discardable_values.contains(&value)
    }

    /// XSH has no truthiness, so a condition names the type it found. A
    /// fallible Bool or Status (`path.exists()`) is the usual cause, and
    /// the hint offers `?`, which propagates the failure instead of guessing.
    /// It changes failure behavior, so `lint --fix` never applies it.
    pub(super) fn report_non_bool_condition(
        &mut self,
        ty: &Type,
        span: Span,
        message: &str,
        code: DiagnosticCode,
    ) {
        let mut diagnostic = Diagnostic::error(message)
            .with_code(code)
            .with_label(Label::primary(span, format!("found {ty}")));
        if let Some((Type::Bool | Type::Status, _)) = super::types::result_types(ty) {
            diagnostic = diagnostic.with_fix_hint(
                FixHint::replacement(
                    Span::at(span.source_id, span.end()),
                    "propagate the failure with `?`, or choose a fallback with `??`",
                    "?",
                )
                .dangerous(),
            );
        } else if ty.is_result() {
            diagnostic =
                diagnostic.with_note("unwrap the Result with `?` or `??`, then compare its value");
        } else if matches!(ty, Type::Union(_)) {
            diagnostic = diagnostic.with_note(
                "narrow the union with `value is Member` before using it as a condition",
            );
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn check_stmt_arena(&mut self, arena: &ArenaProgram, source: &str, id: StmtId) {
        crate::runtime::process::preparation_checkpoint();
        self.record_guarded_node(arena.arena.stmt_span(id));
        self.stream_origin_inputs.flow_memo.begin();
        self.check_stmt_arena_inner(arena, source, id);
        self.advance_stream_flow(arena, id);
    }

    fn check_stmt_arena_inner(&mut self, arena: &ArenaProgram, source: &str, id: StmtId) {
        let stmt = arena.arena.stmt(id);
        self.statement_positions
            .entry(stmt.span)
            .or_insert(super::StatementPosition::Statement);
        if matches!(
            stmt.kind,
            ArenaStmtKind::Use(_)
                | ArenaStmtKind::Export(_)
                | ArenaStmtKind::TypeDef(_)
                | ArenaStmtKind::ErrorDef(_)
                | ArenaStmtKind::ProcDef(_)
                | ArenaStmtKind::PureDef(_)
                | ArenaStmtKind::StreamDef(_)
        ) && (self.boundary.block_depth > 0 || self.boundary.current_return.is_some())
        {
            self.error(
                stmt.span,
                "declarations are allowed only at the top level of a script or module",
                DiagnosticCode::CheckNestedDeclaration,
            );
            if let ArenaStmtKind::StreamDef(def_id) = stmt.kind {
                let def = arena.arena.function_def(def_id);
                let body_span = arena.arena.span(arena.arena.block(def.body).span);
                if def.return_ty_defaulted && !self.function_return_types.contains_key(&body_span) {
                    return;
                }
            }
        }
        match stmt.kind {
            ArenaStmtKind::Sugar {
                form,
                operands,
                expansion,
            } => {
                if let ArenaSugar::Guarded { stmt: guarded, .. } = arena.arena.sugar(form, operands)
                {
                    self.guarded_statements
                        .insert(arena.arena.stmt_span(guarded));
                }
                self.check_stmt_arena(arena, source, expansion);
            }
            ArenaStmtKind::Use(use_id) => {
                let use_stmt = arena.arena.use_stmt(use_id);
                self.check_use_arena(
                    arena,
                    use_stmt.path,
                    use_stmt.alias,
                    use_stmt.resolved.as_deref(),
                    use_stmt.searched_candidates.as_deref(),
                    stmt.span,
                );
            }
            ArenaStmtKind::Export(inner_id) => {
                let inner = arena.arena.stmt(inner_id);
                if let ArenaStmtKind::Let { target, .. } | ArenaStmtKind::Const { target, .. } =
                    inner.kind
                    && matches!(
                        arena.arena.binding_target(target).kind,
                        ArenaBindingTargetKind::Record { .. }
                    )
                {
                    self.error(
                        inner.span,
                        "destructured exports are not supported",
                        DiagnosticCode::CheckExportDestructure,
                    );
                }
                let previous_exported = self.current_exported;
                self.current_exported = true;
                self.check_stmt_arena(arena, source, inner_id);
                self.current_exported = previous_exported;
            }
            ArenaStmtKind::TypeDef(def_id) => {
                self.check_type_def_arena(arena, source, def_id, stmt.span);
            }
            ArenaStmtKind::ErrorDef(def_id) => {
                self.check_error_def_arena(arena, source, def_id);
            }
            ArenaStmtKind::ProcDef(def_id) | ArenaStmtKind::CliMain(def_id) => {
                if matches!(stmt.kind, ArenaStmtKind::CliMain(_)) {
                    self.publish_function_declaration(
                        arena,
                        def_id,
                        super::CheckedFunctionKind::CliMain,
                        self.current_exported,
                        None,
                        None,
                    );
                }
                let def = arena.arena.function_def(def_id).clone();
                self.check_function_arena(arena, source, &def, false);
            }
            ArenaStmtKind::PureDef(def_id) => {
                let def = arena.arena.function_def(def_id).clone();
                self.check_function_arena(arena, source, &def, true);
            }
            ArenaStmtKind::StreamDef(def_id) => {
                let def = arena.arena.function_def(def_id).clone();
                self.check_stream_function_arena(arena, source, &def);
            }
            ArenaStmtKind::SignalHook(hook_id) => {
                let hook = arena.arena.signal_hook(hook_id).clone();
                self.check_signal_hook_arena(arena, source, &hook, stmt.span);
            }
            ArenaStmtKind::Let {
                target,
                ty,
                initializer,
            } => {
                self.check_binding_arena(arena, source, target, ty, initializer, false, stmt.span);
                self.record_discardable_binding(arena, target, ty, initializer, stmt.span);
            }
            ArenaStmtKind::Const {
                target,
                ty,
                initializer,
            } => {
                let reported = self.diagnostics.len();
                self.check_binding_arena(arena, source, target, ty, initializer, false, stmt.span);
                // Constant preparation runs before this check and reports a
                // value that does not fit the declared type without saying
                // why. This check has now said why, so that report would
                // restate it; it stays the report when this check has none.
                let explained = self.diagnostics[reported..]
                    .iter()
                    .any(|diagnostic| diagnostic.severity == crate::diagnostic::Severity::Error);
                if explained {
                    self.diagnostics.retain(|diagnostic| {
                        !(diagnostic.code == Some(DiagnosticCode::CheckConst)
                            && diagnostic.message
                                == crate::sema::constants::CONSTANT_TYPE_FIT_FAILURE
                            && diagnostic.labels.first().is_some_and(|label| {
                                label.span.source_id == stmt.span.source_id
                                    && stmt.span.start() <= label.span.start()
                                    && label.span.end() <= stmt.span.end()
                            }))
                    });
                }
            }
            ArenaStmtKind::Var {
                target,
                ty,
                initializer,
            } => {
                self.check_binding_arena(arena, source, target, ty, initializer, true, stmt.span);
            }
            ArenaStmtKind::Assign { target, op, value } => {
                self.check_assignment_arena(arena, source, target, op, value, stmt.span);
            }
            ArenaStmtKind::Return(value) => {
                self.check_return_arena(arena, source, value, stmt.span);
            }
            ArenaStmtKind::YieldDelegate(value) => {
                self.check_yield_delegation_arena(arena, source, value, stmt.span);
            }
            ArenaStmtKind::Exit(status) => {
                self.check_process_effect(stmt.span, "`exit`");
                let actual = self.check_expr_arena(arena, source, status, Some(&Type::Int));
                self.expect_type(&Type::Int, &actual, arena.arena.expr_span(status));
            }
            ArenaStmtKind::Yield(value) => {
                self.check_yield_arena(arena, source, value, stmt.span);
            }
            ArenaStmtKind::Defer(value, trigger) => {
                self.check_defer_arena(arena, source, value, trigger, stmt.span);
            }
            ArenaStmtKind::Break { value } => {
                if self.boundary.in_signal_hook {
                    self.error(
                        stmt.span,
                        "`break` is not allowed in signal hooks",
                        DiagnosticCode::CheckSignalHook,
                    );
                }
                self.check_loop_control(stmt.span, true);
                let expected = self.boundary.value_loops.last()
                    .filter(|result| result.depth == self.boundary.loop_depth)
                    .and_then(|result| result.expected.clone());
                let actual = value.map_or(Type::Unit, |expr_id| self.check_expr_arena(arena, source, expr_id, expected.as_ref()));
                if value.is_none_or(|value| self.stream_expr_may_complete(arena, value)) {
                    if self.boundary.stream_flow == super::stream_origins::StreamFlow::Live
                        && let Some(result) = self.boundary.value_loops.last_mut()
                        && result.depth == self.boundary.loop_depth
                    {
                        result.values.push((actual, stmt.span));
                    }
                    self.record_stream_loop_control(super::stream_origins::StreamLoopTransfer::Break);
                }
            }
            ArenaStmtKind::Continue => {
                if self.boundary.in_signal_hook {
                    self.error(
                        stmt.span,
                        "`continue` is not allowed in signal hooks",
                        DiagnosticCode::CheckSignalHook,
                    );
                }
                self.check_loop_control(stmt.span, false);
                self.record_stream_loop_control(super::stream_origins::StreamLoopTransfer::Backedge);
            }
            ArenaStmtKind::Assert { condition, message } => {
                if self.boundary.retry_attempt_depth == 0 {
                    self.assertion_effect_spans.insert(stmt.span);
                }
                self.check_propagation_by(
                    &Type::Result(
                        Box::new(Type::Unit),
                        Box::new(Type::ErrorFamily(Type::assertion_error_family())),
                    ),
                    stmt.span,
                    "`assert`",
                );
                let condition_ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(condition),
                    Some(&Type::Bool),
                    None,
                );
                if condition_ty == Type::Any {
                    self.expect_type(&Type::Bool, &condition_ty, arena.arena.expr_span(condition));
                } else if condition_ty != Type::Bool
                    && !matches!(condition_ty, Type::Unknown | Type::Invalid)
                {
                    self.report_non_bool_condition(
                        &condition_ty,
                        arena.arena.expr_span(condition),
                        "assert condition requires Bool",
                        DiagnosticCode::CheckAssertCondition,
                    );
                }
                if let Some(message) = message {
                    let message_ty = self.check_expr_with_schema_arena(
                        arena,
                        source,
                        ArenaExprOrRun::Expr(message),
                        Some(&Type::Str),
                        None,
                    );
                    if message_ty != Type::Str
                        && !matches!(message_ty, Type::Unknown | Type::Invalid)
                    {
                        self.error(
                            arena.arena.expr_span(message),
                            "assert message requires Str",
                            DiagnosticCode::CheckAssertMessage,
                        );
                    }
                }
                let facts = self.infer_condition_narrowings_arena(arena, condition);
                self.apply_narrowings(&facts.when_true);
            }
            ArenaStmtKind::Expr(expr_id)
                if matches!(
                    arena.arena.expr_kind(expr_id),
                    ArenaExprKind::ErrorContext { .. }
                ) =>
            {
                let ArenaExprKind::ErrorContext { message, block } = arena.arena.expr_kind(expr_id)
                else {
                    unreachable!()
                };
                let ty = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(message),
                    Some(&Type::Str),
                    None,
                );
                self.expect_type(&Type::Str, &ty, arena.arena.expr_span(message));
                self.check_block_arena(arena, source, block);
                self.expr_types
                    .insert(arena.arena.expr_span(expr_id), Type::Unit);
            }
            ArenaStmtKind::Expr(expr_id) => {
                self.statement_root = Some(arena.arena.expr_span(expr_id));
                self.statement_expression_spans
                    .insert(arena.arena.expr_span(expr_id));
                self.propagating_statements.insert(stmt.span);
                let ty = if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(expr_id) {
                    self.check_block_arena(arena, source, block);
                    self.expr_types
                        .insert(arena.arena.expr_span(expr_id), Type::Unit);
                    Type::Unit
                } else {
                    self.check_expr_with_schema_arena(
                        arena,
                        source,
                        ArenaExprOrRun::Expr(expr_id),
                        None,
                        None,
                    )
                };
                self.record_inert_expression_discard(arena, ArenaExprOrRun::Expr(expr_id));
                let ty = self.statement_result_with_unit_payload(&ty, arena.arena.expr_span(expr_id));
                let bool_fix_source = self.bool_statement_expression_source(arena, source, &ty, expr_id);
                if !self.reject_bool_statement_with_source_fix(bool_fix_source, &ty, stmt.span) {
                    self.record_statement_error(&ty, stmt.span);
                }
                if !matches!(arena.arena.expr_kind(expr_id), ArenaExprKind::StructuredPipeline { .. }) || self.stream_expr_may_complete(arena, expr_id) {
                    self.reject_discarded_value(
                    &ty,
                    stmt.span,
                    arena.arena.expr_span(expr_id),
                    true,
                    copy_update_mistake(arena, expr_id, &ty),
                );
                }
            }
            ArenaStmtKind::If {
                branches,
                else_block,
            } => self.check_if_arena(arena, source, branches, else_block),
            ArenaStmtKind::While { condition, block } => {
                self.check_while_arena(arena, source, condition, block);
            }
            ArenaStmtKind::For {
                target,
                iter,
                block,
            } => {
                self.check_for_arena(arena, source, target, iter, block, stmt.span);
            }
            ArenaStmtKind::Loop { block } => {
                self.end_narrowings_the_loop_can_overwrite(arena, &[ArenaChild::Block(block)]);
                self.enter_stream_loop(arena, block, super::stream_origins::StreamLoopKind::Loop);
                self.boundary.loop_depth += 1;
                self.check_block_arena(arena, source, block);
                self.boundary.loop_depth -= 1;
                self.leave_stream_loop(arena, block);
                if !self.block_has_exit_point_arena(arena, block) {
                    self.error(
                        stmt.span,
                        "`loop` has no `break` — will run forever",
                        DiagnosticCode::CheckLoopNoBreak,
                    );
                }
            }
            ArenaStmtKind::Guard {
                target,
                ty,
                initializer,
                else_block,
            } => {
                self.check_guard_arena(
                    arena,
                    source,
                    target,
                    ty,
                    initializer,
                    else_block,
                    stmt.span,
                );
            }
            ArenaStmtKind::Match { value, arms } => {
                self.check_match_arena(arena, source, value, arms, stmt.span);
            }
            ArenaStmtKind::Command(command_id) => {
                self.check_command_stmt_arena(arena, source, command_id);
            }
            ArenaStmtKind::TailBareIdent(name) => {
                let ty = self.check_tail_bare_ident_arena(arena, source, name, id, stmt.span);
                // `let _ = name` would bind a proc instead of calling it, so
                // a bare word gets no mechanical discard.
                self.reject_discarded_value(&ty, stmt.span, stmt.span, false, None);
                self.reject_bool_statement(source, &ty, stmt.span);
            }
        }
    }

    pub(super) fn bind_pattern_condition_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        condition: ExprId,
    ) {
        if let ArenaExprKind::PatternCondition { value, arms } = arena.arena.expr_kind(condition) {
            let subject = self.proof_subject_arena(arena, value);
            let anonymous = subject.is_none();
            let checked = self
                .expr_types
                .get(&arena.arena.expr_span(value))
                .cloned()
                .unwrap_or(Type::Unknown);
            let checked_inference = matches!(self.type_constraints.resolve(&checked).unwrap_or_else(|_| checked.clone()), Type::Inference(_));
            let ty = match subject {
                Some((_, _, ty, _)) if checked_inference => ty,
                _ => checked,
            };
            let ty = if matches!(ty.unvalidated(), Type::Inference(_)) {
                self.type_constraints.resolve(&ty).unwrap_or(ty)
            } else { ty };
            let ty = if anonymous && matches!(ty, Type::Inference(_))
                && self.optional_binding_spans.contains(&arena.arena.expr_span(condition))
            {
                let owner = self.constraint_scope();
                let subject = arena.arena.expr_span(value);
                let comparison = arena.arena.expr_span(condition);
                let view = self.fresh_wrapper_type(subject);
                let (guard, view) = match self.type_constraints.existing_non_null_guard(owner, &ty, subject, comparison) {
                    Some((guard, view)) => (Ok(guard), view),
                    None => (self.type_constraints.register_non_null_guard(owner, ty, view.clone(), subject, comparison), view),
                };
                match guard {
                    Ok(guard) => self.scopes.last_mut().expect("pattern binding has a lexical scope").guard = Some(guard),
                    Err(error) => {
                        self.error(subject, &format!("guarded binding source is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return;
                    }
                }
                view
            } else { ty };
            let ty = match ty {
                Type::Optional(present)
                    if self
                        .optional_binding_spans
                        .contains(&arena.arena.expr_span(condition)) =>
                {
                    *present
                }
                ty => ty,
            };
            // A plain subject of `Ok`/`Err` patterns is matched as `Ok(value)`.
            let ty = if !ty.is_result() && self.plain_result_subjects.contains(&arena.arena.expr_span(value)) {
                Type::Result(Box::new(ty), Box::new(Type::Error))
            } else { ty };
            let reported = self.diagnostics.len();
            self.check_pattern_arena(
                arena,
                source,
                arena.arena.match_expr_arms(arms)[0].pattern,
                &ty,
                &self.stream_expr_origin(arena, value),
            );
            let again = self.diagnostics.split_off(reported);
            for diagnostic in again {
                if !self.diagnostics.contains(&diagnostic) {
                    self.diagnostics.push(diagnostic);
                }
            }
        }
    }

    pub(super) fn check_condition_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        condition: ExprId,
        code: DiagnosticCode,
    ) -> ConditionNarrowings {
        self.boundary.control_condition = true;
        let condition_ty = self.check_expr_with_schema_arena(
            arena,
            source,
            ArenaExprOrRun::Expr(condition),
            Some(&Type::Bool),
            None,
        );
        self.boundary.control_condition = false;
        let condition_span = arena.arena.expr_span(condition);
        let condition_ty = self.resolve_local_tail_type(condition_ty, Some(&Type::Bool), condition_span);
        if condition_ty == Type::Any {
            self.expect_type(&Type::Bool, &condition_ty, condition_span);
            return ConditionNarrowings::default();
        }
        if crate::sema::types::ConditionRole::Control.accepts(&condition_ty) || condition_ty == Type::Unknown {
            return self.infer_condition_narrowings_arena(arena, condition);
        }
        self.report_non_bool_condition(
            &condition_ty,
            condition_span,
            "condition must be Bool or Status",
            code,
        );
        ConditionNarrowings::default()
    }

    pub(super) fn infer_condition_narrowings_arena(
        &self,
        arena: &ArenaProgram,
        condition: ExprId,
    ) -> ConditionNarrowings {
        let mut facts = self
            .condition_proofs
            .get(&condition)
            .map(|facts| facts.as_ref().clone())
            .unwrap_or_else(|| self.infer_condition_proof_arena(arena, condition));
        let valid = |fact: &Narrowing| {
            self.lookup(fact.name)
                .is_some_and(|binding| binding.proof.accepts(fact))
        };
        facts.when_true.retain(valid);
        facts.when_false.retain(valid);
        facts
    }

    pub(super) fn proof_subject_arena(
        &self,
        arena: &ArenaProgram,
        mut expr: ExprId,
    ) -> Option<(Name, Vec<Name>, Type, &Binding)> {
        let subject_span = arena.arena.expr_span(expr);
        let mut path = Vec::new();
        loop {
            let subject = match arena.arena.expr_kind(expr) {
                ArenaExprKind::Ident(name) => Some(name),
                ArenaExprKind::Item
                    if matches!(
                        self.boundary.item_frames.last(),
                        Some(super::ItemFrame::Implicit { .. })
                    ) =>
                {
                    Some(super::item_binding())
                }
                _ => None,
            };
            if let Some(name) = subject {
                path.reverse();
                let binding = self
                    .lookup_value_binding_for_expr(arena, expr)
                    .binding()?;
                let ty = match super::proof::projected_type(&binding.ty, &path) {
                    Some(ty) => ty.clone(),
                    None => binding.guarded_field_views.iter()
                        .find(|(narrowing, _)| *narrowing.path == *path && binding.proof.accepts(narrowing))
                        .map(|(_, view)| view.clone())
                        .or_else(|| self.type_constraints.source_sealed_operation(self.constraint_scope(), subject_span).and_then(|operation| operation.result().cloned()))
                        .or_else(|| self.type_constraints.recorded_field_type(&binding.ty, &path).ok().flatten())?,
                };
                return Some((name, path, ty, binding));
            }
            match arena.arena.expr_kind(expr) {
                ArenaExprKind::Field { base, name } if path.len() < 128 => {
                    path.push(name);
                    expr = base;
                }
                _ => return None,
            }
        }
    }

    pub(super) fn guarded_field_view_arena(&self, arena: &ArenaProgram, field: ExprId) -> Option<Type> {
        let (_, path, _, binding) = self.proof_subject_arena(arena, field)?;
        binding.guarded_field_views.iter()
            .find(|(narrowing, _)| *narrowing.path == *path && binding.proof.accepts(narrowing))
            .map(|(_, view)| view.clone())
    }

    pub(super) fn guarded_field_source_arena(&self, arena: &ArenaProgram, field: ExprId) -> Option<Type> {
        let (_, path, _, binding) = self.proof_subject_arena(arena, field)?;
        binding.guarded_field_views.iter()
            .find(|(narrowing, _)| *narrowing.path == *path && binding.proof.accepts(narrowing))
            .and_then(|(narrowing, _)| match &narrowing.refinement {
                super::proof::Refinement::NonNull { source, .. } => Some(Type::Inference(*source)),
                super::proof::Refinement::Type(_) => None,
            })
    }

    pub(super) fn is_proven_nonnull_subject_arena(&self, arena: &ArenaProgram, expr: ExprId) -> bool {
        self.proof_subject_arena(arena, expr).is_some_and(|(_, path, _, binding)| {
            let unrefined = binding.unrefined_ty.as_ref().and_then(|ty| super::proof::projected_type(ty, &path));
            match unrefined {
                None => binding.guarded_field_views.iter().any(|(narrowing, _)| {
                    *narrowing.path == *path
                        && binding.proof.accepts(narrowing)
                        && matches!(narrowing.refinement, super::proof::Refinement::NonNull { .. })
                }),
                Some(Type::Optional(_)) => true,
                Some(unrefined @ Type::Inference(_)) => super::proof::projected_type(&binding.ty, &path).is_some_and(|refined| matches!(refined, Type::Inference(_)) && refined != unrefined),
                _ => false,
            }
        })
    }

    pub(super) fn is_narrowed_from_optional(&self, arena: &ArenaProgram, expr: ExprId) -> bool {
        let Some((_, path, _, binding)) = self.proof_subject_arena(arena, expr) else {
            return false;
        };
        binding
            .unrefined_ty
            .as_ref()
            .and_then(|original| super::proof::projected_type(original, &path))
            .is_some_and(|original| matches!(original, Type::Optional(_)))
    }

    pub(super) fn infer_condition_proof_arena(
        &self,
        arena: &ArenaProgram,
        condition: ExprId,
    ) -> ConditionNarrowings {
        match arena.arena.expr_kind(condition) {
            ArenaExprKind::Ident(_) => self
                .lookup_value_binding_for_expr(arena, condition)
                .binding()
                .and_then(|binding| binding.boolean_proof.as_ref())
                .map(|proof| proof.as_ref().clone())
                .unwrap_or_default(),
            ArenaExprKind::Unary {
                op: UnaryOp::Not,
                expr,
            } => {
                let inner = self.infer_condition_narrowings_arena(arena, expr);
                ConditionNarrowings {
                    when_true: inner.when_false,
                    when_false: inner.when_true,
                }
            }
            ArenaExprKind::Binary {
                op: BinaryOp::And,
                left,
                right,
            } => self
                .infer_condition_narrowings_arena(arena, left)
                .and(self.infer_condition_narrowings_arena(arena, right)),
            ArenaExprKind::Binary {
                op: BinaryOp::Or,
                left,
                right,
            } => self
                .infer_condition_narrowings_arena(arena, left)
                .or(self.infer_condition_narrowings_arena(arena, right)),
            ArenaExprKind::Binary {
                op: BinaryOp::Eq | BinaryOp::Ne,
                left,
                right,
            } => self.infer_null_comparison_narrowings_arena(arena, condition, left, right),
            ArenaExprKind::Binary {
                op: BinaryOp::In | BinaryOp::NotIn,
                left,
                right,
            } => {
                let narrowing = self.infer_record_membership_narrowing_arena(arena, left, right);
                if matches!(
                    arena.arena.expr_kind(condition),
                    ArenaExprKind::Binary {
                        op: BinaryOp::NotIn,
                        ..
                    }
                ) {
                    ConditionNarrowings {
                        when_true: narrowing.when_false,
                        when_false: narrowing.when_true,
                    }
                } else {
                    narrowing
                }
            }
            ArenaExprKind::PatternTest { value, arms }
            | ArenaExprKind::PatternCondition { value, arms } => {
                let Some((name, path, subject_ty, binding)) =
                    self.proof_subject_arena(arena, value)
                else {
                    return ConditionNarrowings::default();
                };
                let pattern = arena.arena.match_expr_arms(arms)[0].pattern;
                if self
                        .optional_binding_spans
                        .contains(&arena.arena.expr_span(condition))
                {
                    let fact = match &subject_ty {
                        Type::Optional(present) => Some(binding.proof.fact(name, path.clone(), (**present).clone())),
                        Type::Inference(variable) => Some(binding.proof.non_null_fact(name, path.clone(), *variable, arena.arena.expr_span(value), arena.arena.expr_span(condition))),
                        _ => None,
                    };
                    if let Some(fact) = fact { return ConditionNarrowings { when_true: vec![fact], when_false: Vec::new() }; }
                }
                // A type test splits a union's members: the ones it accepts
                // remain when it passes, the others when it fails.
                if let Type::Union(members) = &subject_ty {
                    let Some(tested) = self.pattern_test_member_types(arena, pattern) else {
                        return ConditionNarrowings::default();
                    };
                    let (accepted, rest): (Vec<_>, Vec<_>) =
                        members.iter().cloned().partition(|member| {
                            tested.iter().any(|tested| member.matches_expected(tested))
                        });
                    let fact = |mut side: Vec<Type>| {
                        let ty = match side.len() {
                            0 => return Vec::new(),
                            1 => side.pop().expect("one member"),
                            _ => Type::Union(side),
                        };
                        vec![binding.proof.fact(name, path.clone(), ty)]
                    };
                    return ConditionNarrowings {
                        when_true: fact(accepted),
                        when_false: fact(rest),
                    };
                }
                let ty = self.pattern_test_narrowed_type(arena, pattern);
                // A facet filters a nominal error without changing its family or
                // variant. Keep that precision when no intersection type is available.
                let ty = ty.map(|ty| {
                    if matches!(ty, Type::ErrorFacet(_))
                        && matches!(
                            subject_ty,
                            Type::ErrorFamily(_) | Type::ErrorVariant { .. } | Type::ProcessError
                        )
                    {
                        subject_ty.clone()
                    } else {
                        ty
                    }
                });
                ConditionNarrowings {
                    when_true: ty
                        .into_iter()
                        .map(|ty| binding.proof.fact(name, path.clone(), ty))
                        .collect(),
                    when_false: Vec::new(),
                }
            }
            _ => ConditionNarrowings::default(),
        }
    }

    fn infer_null_comparison_narrowings_arena(
        &self,
        arena: &ArenaProgram,
        condition: ExprId,
        left: ExprId,
        right: ExprId,
    ) -> ConditionNarrowings {
        let Some(narrowing) =
            self.null_comparison_fact_arena(arena, condition, left, right)
        else {
            return ConditionNarrowings::default();
        };
        if matches!(
            arena.arena.expr_kind(condition),
            ArenaExprKind::Binary {
                op: BinaryOp::Ne,
                ..
            }
        ) {
            ConditionNarrowings {
                when_true: vec![narrowing],
                when_false: Vec::new(),
            }
        } else {
            ConditionNarrowings {
                when_true: Vec::new(),
                when_false: vec![narrowing],
            }
        }
    }

    fn null_comparison_fact_arena(
        &self,
        arena: &ArenaProgram,
        condition: ExprId,
        left: ExprId,
        right: ExprId,
    ) -> Option<Narrowing> {
        let subject = match (arena.arena.expr_kind(left), arena.arena.expr_kind(right)) {
            (_, ArenaExprKind::Null) => left,
            (ArenaExprKind::Null, _) => right,
            _ => return None,
        };
        let (name, path, ty, binding) = self.proof_subject_arena(arena, subject)?;
        match ty {
            Type::Optional(inner) => Some(binding.proof.fact(name, path, *inner)),
            Type::Inference(variable) => Some(binding.proof.non_null_fact(name, path, variable, arena.arena.expr_span(subject), arena.arena.expr_span(condition))),
            _ => None,
        }
    }

    pub(super) fn guard_output_condition_arena(&self, arena: &ArenaProgram, condition: ExprId) -> Option<bool> {
        if let ArenaExprKind::PatternCondition { arms, .. } = arena.arena.expr_kind(condition) {
            let arms = arena.arena.match_expr_arms(arms);
            return (arms.len() == 2 && matches!(arena.arena.pattern(arms[0].pattern).kind,
                crate::syntax::arena::ArenaPatternKind::Binding(_) | crate::syntax::arena::ArenaPatternKind::Wildcard)).then_some(true);
        }
        let ArenaExprKind::Binary { op: op @ (BinaryOp::Eq | BinaryOp::Ne), left, right } = arena.arena.expr_kind(condition) else { return None; };
        let left_null = matches!(arena.arena.expr_kind(left), ArenaExprKind::Null);
        let right_null = matches!(arena.arena.expr_kind(right), ArenaExprKind::Null);
        (left_null != right_null).then_some(op == BinaryOp::Ne)
    }

    fn infer_record_membership_narrowing_arena(
        &self,
        arena: &ArenaProgram,
        field_expr: ExprId,
        record_expr: ExprId,
    ) -> ConditionNarrowings {
        let Some((record_name, path, subject_ty, binding)) =
            self.proof_subject_arena(arena, record_expr)
        else {
            return ConditionNarrowings::default();
        };
        let ArenaExprKind::Str(field_name_id) = arena.arena.expr_kind(field_expr) else {
            return ConditionNarrowings::default();
        };
        let Type::Record(mut fields) = subject_ty else {
            return ConditionNarrowings::default();
        };
        let field_name = arena.arena.string_literal(field_name_id);
        Composite::make_mut(&mut fields)
            .entry(Name::intern(field_name))
            .or_insert(Type::Any);
        ConditionNarrowings {
            when_true: vec![binding.proof.fact(record_name, path, Type::Record(fields))],
            when_false: Vec::new(),
        }
    }

    fn check_if_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        branches: ArenaRange,
        else_block: Option<BlockId>,
    ) {
        let initial_scopes = self.scopes.clone();
        let branch_list = arena.arena.if_branches(branches);
        let mut reaching = Vec::new();
        let mut reaching_guards = Vec::new();
        let mut previous_failure = Vec::new();
        for branch in branch_list {
            self.push_scope();
            self.apply_narrowings(&previous_failure);
            let facts = self.check_condition_arena(
                arena,
                source,
                branch.condition,
                DiagnosticCode::CheckIfCondition,
            );
            let failure_scopes = self.scopes.clone();
            self.apply_narrowings(&facts.when_true);
            self.bind_pattern_condition_arena(arena, source, branch.condition);
            self.check_block_with_exit_bindings_arena(arena, source, branch.block);
            self.note_misplaced_head_stage_block(arena, source, branch.condition, branch.block);
            if !self
                .definitely_exiting_block_spans
                .contains(&arena.arena.span(arena.arena.block(branch.block).span))
                && let Some(bindings) = self.block_exit_bindings.remove(&branch.block)
            {
                reaching.push(bindings);
                reaching_guards.push(self.scopes.last().and_then(|scope| scope.guard));
            }
            previous_failure.extend(facts.when_false);
            self.scopes = failure_scopes;
            self.pop_scope();
        }
        self.push_scope();
        self.apply_narrowings(&previous_failure);
        let fallthrough_guard = self.scopes.last().and_then(|scope| scope.guard);
        if let Some(block) = else_block {
            self.check_block_with_exit_bindings_arena(arena, source, block);
            self.check_required_block_exit(arena, block);
            if !self
                .definitely_exiting_block_spans
                .contains(&arena.arena.span(arena.arena.block(block).span))
                && let Some(bindings) = self.block_exit_bindings.remove(&block)
            {
                reaching.push(bindings);
                reaching_guards.push(fallthrough_guard);
            }
        } else {
            reaching.push(self.scopes.clone());
            reaching_guards.push(fallthrough_guard);
        }
        self.pop_scope();
        self.scopes = initial_scopes.clone();
        let continuation_guard = match reaching_guards.as_slice() { [only] => *only, _ => None };
        if reaching.is_empty() {
            return;
        }
        let unchanged = reaching.iter().all(|scopes| {
            scopes.len() >= initial_scopes.len()
                && scopes.iter().zip(&initial_scopes).all(|(scope, initial)| Arc::ptr_eq(&scope.bindings, &initial.bindings))
                && scopes[initial_scopes.len()..].iter().all(|scope| {
                    scope.keys().all(|name| initial_scopes.iter().all(|initial| !initial.contains_key(name)))
                })
        }) && initial_scopes.iter().all(|scope| scope.values().all(|binding| {
            binding.guarded_field_views.is_empty()
                && binding.stream_origins == super::stream_origins::StreamOrigins::default()
        }));
        if unchanged {
            if let Some(guard) = continuation_guard
                && self.scopes.last().and_then(|scope| scope.guard) != Some(guard)
            {
                self.scopes.last_mut().expect("an if statement has an enclosing scope").guard = Some(guard);
            }
            return;
        }
        let mut original = initial_scopes
            .iter()
            .flat_map(|scope| scope.iter())
            .map(|(name, binding)| (*name, binding))
            .collect::<FxHashMap<_, _>>();
        for (name, initial) in &original {
            for bindings in &reaching {
                if let Some(binding) = bindings
                    .iter().rev().find_map(|scope| scope.get(name))
                    .filter(|binding| binding.proof.same_binding(&initial.proof))
                {
                    for path in binding.proof.mutation_paths_since(&initial.proof) {
                        for scope in &mut self.scopes {
                            if !scope.values().any(|binding| binding.proof.same_binding(&initial.proof) && binding.mutable) {
                                continue;
                            }
                            for binding in scope.values_mut().filter(|binding| {
                                binding.proof.same_binding(&initial.proof) && binding.mutable
                            }) {
                                binding.proof.mutate(&path);
                                if let Some(original) = &binding.unrefined_ty {
                                    super::proof::restore_projection(
                                        &mut binding.ty,
                                        original,
                                        &path,
                                    );
                                }
                                if path.is_empty() {
                                    binding.unrefined_ty = None;
                                }
                            }
                        }
                    }
                }
            }
        }
        original.retain(|name, initial| {
            initial.latent_stream_error
                || !initial.guarded_field_views.is_empty()
                || initial.stream_origins != super::stream_origins::StreamOrigins::default()
                || !self.lookup(*name).is_some_and(|current| std::ptr::eq(current, *initial))
                || !reaching.iter().all(|scopes| {
                    scopes.iter().rev().find_map(|scope| scope.get(name))
                        .is_some_and(|reached| std::ptr::eq(reached, *initial))
                })
        });
        if let [bindings] = reaching.as_slice() {
            for (name, initial) in &original {
                if let Some(reached) = bindings.iter().rev().find_map(|scope| scope.get(name)).filter(|binding| binding.proof.same_binding(&initial.proof))
                    && !reached.guarded_field_views.is_empty()
                    && let Some(mut binding) = self.lookup(*name).cloned()
                    && binding.proof.same_binding(&initial.proof)
                {
                    binding.guarded_field_views = reached.guarded_field_views.clone();
                    self.current_scope_mut().insert(*name, binding);
                }
            }
        }
        for (name, initial) in &original {
            let mut origins = super::stream_origins::StreamOrigins::default();
            for bindings in &reaching {
                let origin = bindings.iter().rev().find_map(|scope| scope.get(name)).filter(|binding| binding.proof.same_binding(&initial.proof)).unwrap_or(initial);
                origins.join(&origin.stream_origins);
            }
            origins.compact_transfers(self.stream_origin_inputs.transfers());
            if let Some(scope) = self.binding_scope(*name, initial)
                && self.scopes[scope].get(name).is_some_and(|binding| binding.stream_origins != origins)
                && let Some(binding) = self.scopes[scope].get_mut(name)
            { binding.stream_origins = origins; }
            let may_error = reaching.iter().any(|bindings| {
                bindings
                    .iter().rev().find_map(|scope| scope.get(name))
                    .filter(|binding| binding.proof.same_binding(&initial.proof))
                    .map_or(initial.latent_stream_error, |binding| {
                        binding.latent_stream_error
                    })
            });
            if may_error
                && let Some(scope) = self.scopes.iter().rposition(|scope| scope.contains_key(name))
                && self.scopes[scope].get(name).is_some_and(|binding| binding.proof.same_binding(&initial.proof) && !binding.latent_stream_error)
                && let Some(binding) = self.scopes[scope].get_mut(name)
            {
                binding.latent_stream_error = true;
            }
        }
        let mut facts = Vec::new();
        for (name, initial) in original {
            let Some(current) = self.lookup(name) else {
                continue;
            };
            if !initial.proof.same_binding(&current.proof) {
                continue;
            }
            let types = reaching
                .iter()
                .map(|bindings| {
                    bindings
                        .iter().rev().find_map(|scope| scope.get(&name))
                        .filter(|binding| binding.proof.same_binding(&initial.proof))
                        .map(|binding| binding.ty.clone())
                        .unwrap_or_else(|| {
                            initial.unrefined_ty.as_ref().unwrap_or(&initial.ty).clone()
                        })
                })
                .collect::<Vec<_>>();
            let ty = super::proof::intersection_type(
                initial.unrefined_ty.as_ref().unwrap_or(&initial.ty),
                &types,
            );
            if ty != current.ty {
                facts.push(current.proof.fact(name, Vec::new(), ty));
            }
        }
        self.apply_narrowings(&facts);
        if let Some(guard) = continuation_guard
            && self.scopes.last().and_then(|scope| scope.guard) != Some(guard)
        {
            self.scopes.last_mut().expect("an if statement has an enclosing scope").guard = Some(guard);
        }
    }

    /// Reports a block that an expansion requires to leave the enclosing
    /// continuation (the failure block of `guard ... else`) when some path
    /// through it falls through. Call it once the block has been checked.
    fn check_required_block_exit(&mut self, arena: &ArenaProgram, block: BlockId) {
        if arena.arena.block_must_exit(block) && !self.block_definitely_exits_arena(arena, block) {
            self.error(
                arena.arena.span(arena.arena.block(block).span),
                "guard failure branch must leave the enclosing continuation on every reachable path",
                DiagnosticCode::CheckGuardFallthrough,
            );
        }
    }

    fn check_while_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        condition: ExprId,
        block: BlockId,
    ) {
        self.end_narrowings_the_loop_can_overwrite(arena, &[ArenaChild::Expr(condition), ArenaChild::Block(block)]);
        self.enter_stream_loop(arena, block, super::stream_origins::StreamLoopKind::While(condition));
        let narrowings = self.check_condition_arena(
            arena,
            source,
            condition,
            DiagnosticCode::CheckWhileCondition,
        );
        self.record_stream_while_condition(arena, condition);
        self.push_scope();
        self.apply_narrowings(&narrowings.when_true);
        self.bind_pattern_condition_arena(arena, source, condition);
        self.boundary.loop_depth += 1;
        self.check_block_arena(arena, source, block);
        self.note_misplaced_head_stage_block(arena, source, condition, block);
        self.boundary.loop_depth -= 1;
        self.leave_stream_loop(arena, block);
        self.pop_scope();
    }

    pub(super) fn resolve_iteration_source_type(&mut self, ty: Type, span: Span) -> Result<Type, ()> {
        if !ty.contains_inference() { return Ok(ty); }
        self.type_constraints.resolve(&ty).map_err(|error| {
            let (message, code) = match error {
                crate::sema::constraints::ConstraintResolutionError::ForeignVariable => ("iteration source type belongs to another inference problem", DiagnosticCode::CheckLocalInference),
                crate::sema::constraints::ConstraintResolutionError::TypeDepth => ("iteration source type exceeds the supported nesting depth", DiagnosticCode::CheckLocalInference),
                crate::sema::constraints::ConstraintResolutionError::TypeSize => ("iteration source type exceeds the supported size", DiagnosticCode::CheckTypeSize),
            };
            self.error(span, message, code);
        })
    }

    pub(super) fn checked_iteration_item(&mut self, ty: &Type, span: Span) -> Option<Type> {
        let Type::Inference(variable) = ty else { return ty.iteration_item_type() };
        use crate::sema::schemes::{IterationRequirement, IterationSourceKind};
        let level = self.type_constraints.type_level(*variable).expect("a resolved iteration source belongs to its inference problem");
        let item = self.type_constraints.fresh_at_level(span, level);
        let policy = self.inferred_iteration_policy(span);
        match self.require_inferred_pull(ty, IterationRequirement { item: item.clone(), policy, source_kind: IterationSourceKind::DirectOrResult }, span) {
            Ok(()) => Some(self.type_constraints.resolve(&item).expect("a checked iteration item has a resolvable relationship")),
            Err(_) => None,
        }
    }

    /// The errors a source of unknown type may fail with here: the declared
    /// `Err` of the enclosing `try` or `retry`, none where the effect clause
    /// leaves `error` out, the declared `Err` of a function that returns a
    /// `Result`, and any where a failure fails the call instead.
    fn admitted_iteration_failure(&self) -> Option<Type> {
        if let Some(admitted) = self.boundary.error_boundary_admits.last() { return Some(admitted.clone()); }
        if self.boundary.current_effects.as_ref().is_some_and(|effects| !Self::effects_covers(effects, &super::Effect::Error)) { return None; }
        Some(match &self.boundary.current_return {
            Some(super::ReturnContext::Function(Type::Result(_, error))) => (**error).clone(),
            Some(super::ReturnContext::Function(Type::Unknown)) if !self.boundary.in_pure => Type::Error,
            Some(super::ReturnContext::Function(_)) => Type::Any,
            Some(super::ReturnContext::Producer) | None => Type::Error,
        })
    }

    pub(super) fn inferred_iteration_policy(&mut self, span: Span) -> crate::sema::schemes::IterationPolicy<Type> {
        use crate::sema::schemes::IterationPolicy;
        let Some(error) = self.admitted_iteration_failure() else { return IterationPolicy::IterableInfallible };
        self.check_propagation(&Self::iteration_failure(&error), span);
        IterationPolicy::IterablePropagates(error)
    }

    pub(super) fn inferred_pipeline_policy(&mut self, span: Span) -> crate::sema::schemes::IterationPolicy<Type> {
        use crate::sema::schemes::IterationPolicy;
        let Some(error) = self.admitted_iteration_failure() else { return IterationPolicy::PipelineInfallible };
        self.check_pipeline_source_propagation(&Self::iteration_failure(&error), span, "a pipeline over an inferred source");
        IterationPolicy::PipelinePropagates(error)
    }

    pub(super) fn require_inferred_pull(&mut self, source: &Type, required: crate::sema::schemes::IterationRequirement<Type>, span: Span) -> Result<(), crate::sema::constraints::ConstraintConflict> {
        self.type_constraints.require_iteration(source, &required, span)?;
        if required.policy.error() == Some(&Type::Any) && self.boundary.current_return == Some(super::ReturnContext::Function(Type::Unknown)) {
            self.inferred_pulls.push((source.clone(), required, span));
        }
        Ok(())
    }

    /// Holds the pulls of a pure function to the error of its inferred return.
    pub(super) fn finish_inferred_pulls(&mut self, returned: &Type, pulls: Vec<(Type, crate::sema::schemes::IterationRequirement<Type>, Span)>) {
        let Type::Result(_, error) = returned else { return };
        for (source, mut required, span) in pulls {
            required.policy = if required.policy.is_pipeline() {
                crate::sema::schemes::IterationPolicy::PipelinePropagates((**error).clone())
            } else {
                crate::sema::schemes::IterationPolicy::IterablePropagates((**error).clone())
            };
            if let Err(conflict) = self.type_constraints.require_iteration(&source, &required, span) {
                self.report_inferred_type_conflict(conflict);
            }
        }
    }

    fn iteration_failure(admitted: &Type) -> Type {
        let error = if *admitted == Type::Any { Type::Error } else { admitted.clone() };
        Type::Result(Box::new(Type::Unit), Box::new(error))
    }

    pub(super) fn check_iteration_propagation_arena(
        &mut self,
        arena: &ArenaProgram,
        iter: ExprId,
        iter_ty: &Type,
    ) {
        if iter_ty.is_result_iteration_source() {
            self.check_propagation(iter_ty, arena.arena.expr_span(iter));
        }
        if let Some(span) = self.fallible_stream_pull(arena, iter, iter_ty) {
            self.check_propagation(&Type::Result(Box::new(Type::Unit), Box::new(Type::Error)), span);
        }
    }

    pub(super) fn check_stream_pull_arena(&mut self, arena: &ArenaProgram, source: ExprId, source_ty: &Type) {
        if let Some(span) = self.fallible_stream_pull(arena, source, source_ty) {
            self.check_stream_pull_failure(span);
        }
    }

    /// Charges the failures of a pipeline source of known type. A source of
    /// unknown type carries them in its iteration requirement instead. The
    /// `Err` of a `Result` leaves whether or not a stage pulls.
    pub(super) fn check_pipeline_input_pull(&mut self, arena: &ArenaProgram, source: Option<ExprId>, ty: &Type, span: Span, pulls: bool) {
        let Ok(ty) = self.type_constraints.resolve(ty) else { return };
        if ty.is_result_iteration_source() {
            self.check_pipeline_source_propagation(&ty, span, "a pipeline over a `Result` source");
        }
        if !pulls { return; }
        let failing = match source {
            Some(source) => self.fallible_stream_pull(arena, source, &ty),
            None => matches!(ty.result_ok().unwrap_or(&ty).unvalidated(), Type::Stream(_)).then_some(span),
        };
        if let Some(span) = failing {
            self.check_pipeline_source_propagation(&Self::iteration_failure(&Type::Error), span, STREAM_PULL);
        }
    }

    fn fallible_stream_pull(&mut self, arena: &ArenaProgram, source: ExprId, source_ty: &Type) -> Option<Span> {
        if !source_ty.is_result() && !matches!(source_ty.unvalidated(), Type::Stream(_)) { return None; }
        let stream = matches!(source_ty.result_ok().unwrap_or(source_ty).unvalidated(), Type::Stream(_));
        let span = arena.arena.expr_span(source);
        let origin = if source_ty.is_result() || self.expr_types.get_expr(arena, source).is_some_and(Type::is_result) {
            self.stream_expr_origin(arena, source).project(&[super::stream_origins::StreamProjection::Success])
        } else { Ok(self.stream_expr_origin(arena, source)) };
        let latent = match origin {
            Ok(origin) => {
                let latent = origin.may_fail();
                if !latent && stream { self.stream_origin_inputs.transfers().decide_root(&origin); }
                latent
            }
            Err(error) => { self.report_stream_origin_failure(span, error); true }
        };
        (stream && (latent || self.expression_may_have_latent_stream_error(arena, source))).then_some(span)
    }

    pub(super) fn check_stream_pull_failure(&mut self, span: Span) {
        self.check_pipeline_source_propagation(&Self::iteration_failure(&Type::Error), span, STREAM_PULL);
    }

    fn check_for_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: BindingTargetId,
        iter: ExprId,
        block: BlockId,
        span: Span,
    ) {
        let iter_ty = self.check_expr_arena(arena, source, iter, None);
        let iter_ty = self.resolve_iteration_source_type(iter_ty, arena.arena.expr_span(iter)).unwrap_or(Type::Unknown);
        self.check_iteration_propagation_arena(arena, iter, &iter_ty);
        let item_ty = self.checked_iteration_item(&iter_ty, arena.arena.expr_span(iter))
            .unwrap_or_else(|| match iter_ty {
                Type::Any => {
                    self.reject_dynamic_use("an iteration source", None, arena.arena.expr_span(iter));
                    Type::Unknown
                }
                Type::Unknown => Type::Unknown,
                ref union @ Type::Union(_) => {
                    self.reject_unnarrowed_union(union, "iteration", arena.arena.expr_span(iter));
                    Type::Unknown
                }
                _ => {
                    self.error(
                        arena.arena.expr_span(iter),
                        "`for` iterates over List, Stream, Map, Str, or Bytes values",
                        DiagnosticCode::CheckForIterator,
                    );
                    Type::Unknown
                }
            });
        self.end_narrowings_the_loop_can_overwrite(arena, &[ArenaChild::Block(block)]);
        self.push_scope();
        let item_origin = self.stream_iteration_origin(arena, iter, &iter_ty);
        self.define_binding_target_arena(arena, target, &item_ty, false, span, &item_origin);
        self.enter_stream_loop(arena, block, super::stream_origins::StreamLoopKind::For(iter));
        self.boundary.loop_depth += 1;
        self.check_block_arena(arena, source, block);
        self.note_misplaced_head_stage_block(arena, source, iter, block);
        self.boundary.loop_depth -= 1;
        self.leave_stream_loop(arena, block);
        self.pop_scope();
    }

    fn check_match_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ExprId,
        arms: ArenaRange,
        span: Span,
    ) {
        let value_ty = self.check_expr_arena(arena, source, value, None);
        let arm_list = arena.arena.match_arms(arms);
        let last_arm_pattern = arm_list.last().map(|arm| arena.arena.span(arena.arena.pattern(arm.pattern).span));
        let value_ty = self.constrain_error_match_subject(
            arena, &value_ty, arm_list.iter().map(|arm| arm.pattern), arena.arena.expr_span(value),
        );
        let initial_stream_state = self.stream_mutable_state();
        let mut stream_failure = initial_stream_state.clone();
        let mut stream_reaching = Vec::new();
        for arm in arm_list {
            self.restore_stream_mutable_state(&stream_failure);
            self.push_scope();
            self.last_match_arm_pattern = last_arm_pattern;
            self.check_pattern_arena(arena, source, arm.pattern, &value_ty, &self.stream_expr_origin(arena, value));
            self.last_match_arm_pattern = None;
            if let Some(value) = Self::single_error_handler_value_arena(arena, arm.block) {
                self.warn_flattened_error_handler_arena(arena, value, arm.pattern, &value_ty);
            }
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
            self.check_block_arena(arena, source, arm.block);
            if self.stream_block_may_complete(arena, arm.block) { stream_reaching.push(self.stream_mutable_state()); }
            self.pop_scope();
        }
        let unguarded = arm_list
            .iter()
            .filter(|arm| arm.guard.is_none())
            .map(|arm| arm.pattern)
            .collect::<Vec<_>>();
        let value_ty = self.resolve_pattern_subject_type(&value_ty, arena.arena.expr_span(value));
        if super::stmt::patterns_are_exhaustive_arena(
            arena,
            &value_ty,
            unguarded.iter().copied(),
            &self.exhaustiveness_facts(),
        ) {
            self.exhaustive_match_spans.insert(span);
        } else { stream_reaching.push(stream_failure); }
        self.restore_stream_mutable_state(&initial_stream_state);
        self.join_stream_mutable_states(&stream_reaching);
        let value_span = arena.arena.expr_span(value);
        self.check_list_match_coverage_arena(
            arena,
            &value_ty,
            arm_list
                .iter()
                .map(|arm| (arm.pattern, arena.arena.span(arm.span), arm.guard.is_some())),
            value_span,
        );
        self.check_tag_exhaustiveness_arena(
            arena,
            &value_ty,
            arm_list
                .iter()
                .filter(|arm| arm.guard.is_none())
                .map(|arm| (arm.pattern, arena.arena.span(arm.span)))
                .collect(),
            value_span,
        );
    }

    pub(super) fn check_guard_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: BindingTargetId,
        ty: Option<TypeExprId>,
        initializer: ArenaExprOrRun,
        else_block: BlockId,
        span: Span,
    ) {
        let expected = ty.map(|id| {
            Type::Result(
                Box::new(self.type_from_arena(arena, id)),
                Box::new(Type::Error),
            )
        });
        let schema = ty
            .and_then(|id| {
                self.record_constructors
                    .annotation_expectation(&arena.arena, id, self.current_namespace)
                    .ok()
            })
            .map(|schema| crate::sema::constants::SchemaExpectation {
                instances: Vec::new(),
                children: std::sync::Arc::new(std::collections::BTreeMap::from([(
                    crate::sema::constants::SchemaComponent::Success,
                    schema,
                )])),
            });
        let init_ty = self.check_expr_with_schema_arena(
            arena,
            source,
            initializer,
            expected.as_ref(),
            schema,
        );
        // The outermost type selects the form, so `Result[T?]` stays a Result
        // binding and `Result[T]?` binds the Result itself. The fact is
        // rewritten on every check of this statement, because inference may
        // check a body more than once with a sharper subject type.
        self.optional_binding_spans.remove(&span);
        let pending_result = match self.pending_host_result_is_result(&init_ty) {
            Ok(result) => result,
            Err(error) => {
                self.error(span, &format!("guard initializer type resolution failed: {error:?}"), DiagnosticCode::CheckLocalInference);
                return;
            }
        };
        let init_ty = match self.type_constraints.resolve(&init_ty) {
            Ok(Type::Inference(variable)) if pending_result => {
                let subject = super::expr::expr_or_run_span_arena(arena, initializer);
                let required = Type::Result(
                    Box::new(self.type_constraints.fresh_at_level(subject, self.callable_solver_level())),
                    Box::new(self.type_constraints.fresh_at_level(subject, self.callable_solver_level())),
                );
                self.expect_type(&required, &Type::Inference(variable), subject);
                required
            }
            Ok(Type::Inference(variable)) => {
                let subject = super::expr::expr_or_run_span_arena(arena, initializer);
                let present = self.type_constraints.fresh_at_level(subject, self.callable_solver_level());
                self.establish_optional_subject(&present, &Type::Inference(variable), subject);
                Type::Optional(Box::new(present))
            }
            _ => init_ty,
        };
        if let Type::Optional(present) = init_ty {
            self.optional_binding_spans.insert(span);
            self.check_optional_guard_arena(
                arena,
                source,
                target,
                ty,
                initializer,
                else_block,
                *present,
                span,
            );
            return;
        }
        let (ok_ty, error_ty) = match init_ty {
            Type::Result(ok, error) => (*ok, *error),
            Type::Unknown => (Type::Unknown, Type::Unknown),
            other => {
                self.error(
                    span,
                    "`guard let` binding must produce a Result or an optional value",
                    DiagnosticCode::CheckGuardBinding,
                );
                (other, Type::Error)
            }
        };
        if record_target_requires_schema_check(arena, target, &ok_ty) {
            self.error(
                span,
                "record destructuring of Any requires an explicit schema check",
                DiagnosticCode::CheckDestructureType,
            );
        }
        let bind_ty = if let Some(ty_id) = ty {
            let ann = self.type_from_arena(arena, ty_id);
            self.expect_type(&ann, &ok_ty, span);
            ann
        } else {
            ok_ty
        };
        self.check_error_handler_block_arena(arena, source, else_block, &error_ty);
        // A failed Result binds nothing, so the statements after the guard
        // cannot run: the block leaves, exactly as an optional guard's does.
        let else_span = arena.arena.span(arena.arena.block(else_block).span);
        if !self.definitely_exiting_block_spans.contains(&else_span) {
            self.error(
                else_span,
                "guard failure branch must leave the enclosing continuation on every reachable path",
                DiagnosticCode::CheckGuardFallthrough,
            );
        }
        let origin = self.stream_binding_initializer(arena, initializer, &bind_ty);
        self.define_binding_target_arena(arena, target, &bind_ty, false, span, &origin);
    }

    /// `guard let target = subject else { ... }` over an optional subject:
    /// `null` runs the block, any other value is bound as `present`.
    ///
    /// A null value carries no error, so the block is an ordinary guard
    /// failure block: it takes no parameter and must leave the continuation.
    /// A subject that is a stable binding or field path is narrowed for the
    /// following statements exactly as `guard subject != null` narrows it, so
    /// code that kept using the subject after a null test still checks.
    #[allow(clippy::too_many_arguments)]
    fn check_optional_guard_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: BindingTargetId,
        ty: Option<TypeExprId>,
        initializer: ArenaExprOrRun,
        else_block: BlockId,
        present: Type,
        span: Span,
    ) {
        if record_target_requires_schema_check(arena, target, &present) {
            self.error(
                span,
                "record destructuring of Any requires an explicit schema check",
                DiagnosticCode::CheckDestructureType,
            );
        }
        let bind_ty = if let Some(ty_id) = ty {
            let ann = self.type_from_arena(arena, ty_id);
            self.expect_type(&ann, &present, span);
            ann
        } else {
            present.clone()
        };
        let else_span = arena.arena.span(arena.arena.block(else_block).span);
        let success_scopes = self.scopes.clone();
        if let Some(param) = arena
            .arena
            .block_params(arena.arena.block(else_block).params)
            .first()
        {
            self.error(
                arena.arena.span(param.span),
                "an optional `guard let` has no error to bind: a null subject carries none, so its `else` block takes no parameter",
                DiagnosticCode::CheckBlockParams,
            );
            // Check the body with the name defined so its uses do not add
            // unknown-name errors to the one above.
            self.check_error_handler_block_arena(arena, source, else_block, &Type::Unknown);
        } else {
            self.push_scope();
            self.check_block_arena(arena, source, else_block);
            self.pop_scope();
            if !self.definitely_exiting_block_spans.contains(&else_span) {
                self.error(
                    else_span,
                    "guard failure branch must leave the enclosing continuation on every reachable path",
                    DiagnosticCode::CheckGuardFallthrough,
                );
            }
        }
        self.scopes = success_scopes;
        if let ArenaExprOrRun::Expr(subject) = initializer
            && let Some((name, path, Type::Optional(_), binding)) =
                self.proof_subject_arena(arena, subject)
        {
            let fact = binding.proof.fact(name, path, present);
            self.apply_narrowings(&[fact]);
        }
        let origin = self.stream_binding_initializer(arena, initializer, &bind_ty);
        self.define_binding_target_arena(arena, target, &bind_ty, false, span, &origin);
    }

    fn check_error_handler_block_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block: BlockId,
        error_ty: &Type,
    ) {
        let params = arena.arena.block_params(arena.arena.block(block).params);
        self.push_scope();
        if params.len() > 1 {
            self.error(
                arena.arena.span(params[1].span),
                "an error handler accepts at most one parameter",
                DiagnosticCode::CheckHandlerBlockParams,
            );
        }
        for param in params {
            if param.name.as_str() == "_" {
                continue;
            }
            let span = arena.arena.span(param.span);
            if self.current_scope().contains_key(&param.name) {
                self.error(
                    span,
                    "duplicate name in scope",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            self.define(param.name, Binding::new(error_ty.clone(), false), span);
        }
        self.check_statement_block_contents_arena(arena, source, block);
        self.pop_scope();
    }

    pub(super) fn check_value_block_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: &Type,
    ) {
        let block = arena.arena.block(block_id);
        if let Some(param) = arena.arena.block_params(block.params).first() {
            let param_span = arena.arena.span(param.span);
            self.error(
                param_span,
                "this block does not receive parameters",
                DiagnosticCode::CheckBlockParams,
            );
        }
        self.check_value_block_contents_arena(arena, source, block_id, expected);
    }

    fn check_value_block_contents_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: &Type,
    ) {
        let enclosing_bound = self.enter_block_effect_bound(arena, block_id);
        self.check_value_block_statements_arena(arena, source, block_id, expected);
        self.leave_block_effect_bound(enclosing_bound);
    }

    fn check_value_block_statements_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: &Type,
    ) {
        let enclosing_flow = self.boundary.stream_flow;
        self.check_value_block_statements_arena_inner(arena, source, block_id, expected);
        self.boundary.stream_flow = enclosing_flow;
    }

    fn check_value_block_statements_arena_inner(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: &Type,
    ) {
        let block = arena.arena.block(block_id);
        self.push_scope();
        self.boundary.block_depth += 1;
        let stmt_ids: Vec<StmtId> = arena
            .arena
            .stmt_ids(block.statements)
            .map(|id| arena.arena.core_stmt_id(id))
            .collect();
        let block_span = arena.arena.span(block.span);
        if let Some((&tail, non_tail)) = stmt_ids.split_last() {
            let tail_producing = match arena.arena.stmt_kind(tail) {
                ArenaStmtKind::Expr(_)
                | ArenaStmtKind::Command(_)
                | ArenaStmtKind::TailBareIdent(_)
                | ArenaStmtKind::Match { .. }
                | ArenaStmtKind::Return(_)
                | ArenaStmtKind::Exit(_)
                | ArenaStmtKind::Break { .. }
                | ArenaStmtKind::Continue => true,
                ArenaStmtKind::If { .. } => if_stmt_may_produce_value(arena, tail),
                ArenaStmtKind::Use(_) | ArenaStmtKind::Export(_) | ArenaStmtKind::TypeDef(_)
                | ArenaStmtKind::ErrorDef(_) | ArenaStmtKind::Const { .. }
                | ArenaStmtKind::Let { .. } | ArenaStmtKind::Var { .. }
                | ArenaStmtKind::Assign { .. } | ArenaStmtKind::ProcDef(_)
                | ArenaStmtKind::CliMain(_) | ArenaStmtKind::PureDef(_)
                | ArenaStmtKind::StreamDef(_) | ArenaStmtKind::SignalHook(_)
                | ArenaStmtKind::Yield(_) | ArenaStmtKind::YieldDelegate(_)
                | ArenaStmtKind::Defer(..) | ArenaStmtKind::While { .. }
                | ArenaStmtKind::For { .. }
                | ArenaStmtKind::Loop { .. } | ArenaStmtKind::Guard { .. }
                | ArenaStmtKind::Sugar { .. } | ArenaStmtKind::Assert { .. } => false,
            };
            let checked_stmts: &[StmtId] = if tail_producing { non_tail } else { &stmt_ids };
            for &stmt_id in checked_stmts {
                self.check_non_tail_stmt_arena(arena, source, stmt_id);
            }
            if tail_producing {
                let actual = self.check_tail_stmt_arena(arena, source, tail, Some(expected));
                let tail_span = arena.arena.stmt_span(tail);
                if !tail_type_matches_expected(expected, &actual) {
                    if !self.defer_optional_assignment(expected, &actual, tail_span) {
                        self.expect_type(expected, &actual, tail_span);
                    }
                } else {
                    self.defer_static_module_contracts(expected, &actual, tail_span);
                }
            } else if expected != &Type::Unit
                && !expected.is_result_unit()
                && !self.block_never_falls_through_checked_arena(arena, block_id)
            {
                self.error(
                    block_span,
                    "function can fall through without returning its declared type",
                    DiagnosticCode::CheckMissingReturn,
                );
            }
        } else if expected != &Type::Unit && !expected.is_result_unit() {
            self.error(
                block_span,
                "function can fall through without returning its declared type",
                DiagnosticCode::CheckMissingReturn,
            );
        }
        self.boundary.block_depth -= 1;
        self.pop_scope();
    }

    pub(super) fn push_deferred_capture_scope(&mut self) {
        if !self.scopes.iter().any(|scope| scope.values().any(|binding| binding.mutable)) {
            self.push_scope();
            return;
        }
        let visible = self
            .scopes
            .iter()
            .flat_map(|scope| scope.iter())
            .map(|(name, binding)| (*name, binding))
            .collect::<FxHashMap<_, _>>();
        let mutable = visible.into_iter()
            .filter_map(|(name, binding)| binding.mutable.then(|| (name, binding.clone())))
            .collect::<Vec<_>>();
        self.push_scope();
        for (name, mut binding) in mutable {
            binding.proof.mutate(&[]);
            if let Some(original) = binding.unrefined_ty.take() {
                binding.ty = original;
            }
            binding.pure_local_mutation = false;
            binding.stream_origins = super::stream_origins::StreamOrigins::unproven(&binding.ty);
            self.current_scope_mut().insert(name, binding);
        }
    }

    fn record_callable_body_check_entry(&mut self) {
        self.function_body_check_entries = self
            .function_body_check_entries
            .checked_add(1)
            .expect("function body check entry count overflowed");
        self.type_constraints.record_function_body_check_entry();
    }

    pub(super) fn check_function_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        def: &ArenaFunctionDef,
        pure: bool,
    ) {
        let body_span = arena.arena.span(arena.arena.block(def.body).span);
        self.record_callable_extent(arena, def);
        let declaration = super::FunctionDeclarationId::new(
            self.effect_declaration_id(arena, def.body),
        );
        if self
            .declaration_inference
            .pending(declaration)
            .is_some_and(super::PendingFunctionSig::body_checked)
        {
            return;
        }
        if def.test_declaration {
            if self.current_exported {
                self.error(
                    body_span,
                    "test declarations cannot be exported",
                    DiagnosticCode::CheckTestExport,
                );
            }
            if self.boundary.block_depth != 0 || self.boundary.current_return.is_some() {
                self.error(
                    body_span,
                    "test declarations must be top-level",
                    DiagnosticCode::CheckTestNested,
                );
            }
        }
        if pure
            && def.return_ty_defaulted
            && self.inferred_returns.is_none()
            && self.function_return_types.contains_key(&body_span)
        {
            return;
        }
        self.record_callable_body_check_entry();
        let saved_capture_scopes = self.scopes.clone();
        let local_constraints = self.begin_local_body_constraints();
        let enclosing_boundary = self.enter_callable_boundary();
        self.boundary.parallel_callback_depth = enclosing_boundary.parallel_callback_depth;
        self.boundary.env_scope_parallel_depth = enclosing_boundary.env_scope_parallel_depth;
        let stream_owner = self.effect_declaration_id(arena, def.body);
        let enclosing_stream_owner = self.stream_origin_owner.replace(stream_owner);
        self.boundary.effect_owner = (!pure).then(|| self.effect_declaration_id(arena, def.body));
        let inferring = def.return_ty_defaulted
            && self.inferred_returns.is_some()
            && (pure || enclosing_boundary.current_return.is_none());
        let checking_application_return = !pure && def.return_ty_defaulted && !inferring
            && self.type_constraints.has_deferred_proc_returns(stream_owner);
        let outer_inference = if inferring {
            None
        } else {
            self.inferred_returns.take()
        };
        let enclosing_propagations = checking_application_return.then(|| std::mem::take(&mut self.inferred_propagations));
        if checking_application_return { self.inferred_returns = Some(Vec::new()); }
        let inferred_proc_return = (!pure && def.return_ty_defaulted && !inferring)
            .then(|| self.function_return_types.get(&body_span).cloned())
            .flatten();
        let inferred_proc_completion = (!pure && inferring)
            .then(|| self.function_return_types.get(&body_span).cloned().unwrap_or_else(|| self.type_from_arena(arena, def.return_ty)));
        let return_ty = if inferring {
            Type::Unknown
        } else {
            inferred_proc_return
                .clone()
                .unwrap_or_else(|| self.type_from_arena(arena, def.return_ty))
        };
        if !inferring {
            self.function_return_types
                .insert(body_span, return_ty.clone());
        }
        self.boundary.return_schema = (!inferring && inferred_proc_return.is_none())
            .then(|| {
                self.record_constructors
                    .annotation_expectation(&arena.arena, def.return_ty, self.current_namespace)
                    .ok()
            })
            .flatten();
        self.boundary.expected_schema = self.boundary.return_schema.clone();
        self.boundary.current_return = Some(super::ReturnContext::Function(if checking_application_return { Type::Unknown } else { return_ty.clone() }));
        self.boundary.proc_completion = (checking_application_return || inferred_proc_completion.is_some()).then(|| super::ProcCompletionBoundary {
            owner: stream_owner,
            return_ty: inferred_proc_completion.unwrap_or_else(|| return_ty.clone()),
        });
        self.boundary.in_pure = pure;
        self.boundary.in_test = def.test_declaration;
        self.boundary.current_effects = if pure {
            None
        } else {
            self.effective_function_effects(arena, def)
        };
        self.push_deferred_capture_scope();
        let mut saw_default = false;
        let mut param_types = Vec::new();
        let mut names = FxHashSet::default();
        let params = arena.arena.params(def.params);
        for (index, param) in params.iter().enumerate() {
            let param_span = arena.arena.span(param.span);
            if !names.insert(param.name) {
                self.error(
                    param_span,
                    "duplicate name in scope",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            if param.rest && index + 1 != params.len() {
                self.error(
                    param_span,
                    "rest parameters must be last",
                    DiagnosticCode::CheckRestPosition,
                );
            }
            let param_ty = self.infer_checked_parameter(arena, source, param);
            if param.rest && !matches!(param_ty, Type::List(_)) {
                self.error(
                    param
                        .annotation
                        .map_or(param_span, |annotation| arena.arena.type_expr_span(annotation)),
                    "rest parameters require a List type",
                    DiagnosticCode::CheckRestType,
                );
            }
            if param.default.is_some() {
                saw_default = true;
            } else if saw_default && !param.rest {
                self.error(
                    param_span,
                    "required parameters cannot follow defaulted parameters",
                    DiagnosticCode::CheckDefaultParam,
                );
            }
            // The annotation's schema expectation anchors constructor type
            // arguments in the default, as it does for an annotated `let`.
            let schema = param.annotation.and_then(|annotation| {
                self.record_constructors
                    .annotation_expectation(&arena.arena, annotation, self.current_namespace)
                    .ok()
            });
            if let Some(default) = param.default {
                let actual = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(default),
                    Some(&param_ty),
                    schema.clone(),
                );
                self.record_stream_parameter_default(arena, def, index, default);
                let default_span = arena.arena.expr_span(default);
                self.expect_type(&param_ty, &actual, default_span);
                if param.annotation.is_none() && param_ty.annotation_source().is_some() {
                    self.annotation_facts.push(AnnotationFact {
                        kind: AnnotationFactKind::DefaultedParam {
                            span: param_span,
                            default: default_span,
                        },
                        ty: param_ty.clone(),
                    });
                }
            }
            param_types.push((param.name, param_span, param_ty, schema));
        }
        self.publish_parameter_types(arena, def);
        for (index, (name, span, ty, schema)) in param_types.into_iter().enumerate() {
            let mut binding = Binding::new(ty, false);
            binding.stream_origins = super::stream_origins::StreamOrigins::formal(stream_owner, index, matches!(binding.ty, Type::Any));
            binding.schemas = super::BindingSchemaFacts { expectation: schema.clone(), origin: schema };
            self.define(name, binding, span);
        }
        let body_tail = arena
            .arena
            .stmt_ids(arena.arena.block(def.body).statements)
            .last()
            .map(|tail| arena.arena.core_stmt_id(tail));
        if inferring || checking_application_return {
            let enclosing_tail = std::mem::replace(&mut self.boundary.result_unit_function_tail, body_tail);
            self.push_scope();
            let tail = if pure {
                self.check_tail_block_arena(arena, source, def.body, None)
            } else {
                self.check_tail_block_for_purpose_arena(arena, source, def.body, None, TailCheckingPurpose::ProcCompletion)
            };
            self.pop_scope();
            self.boundary.result_unit_function_tail = enclosing_tail;
            if def.return_ty_defaulted && !def.test_declaration {
                self.forget_discardable_tail_bindings(arena, def.body);
            }
            if tail != Type::Unknown {
                let origin = self.stream_block_origin(arena, def.body);
                let schema = self.checked_block_schema(arena, def.body);
                let failure_only_result = body_tail.is_some_and(|tail| {
                    let statement = arena.arena.stmt(tail);
                    matches!(statement.kind, ArenaStmtKind::Expr(expression)
                        if self.result_constructors.get(&arena.arena.expr_span(expression)) == Some(&super::CheckedResultConstructor::Err))
                });
                self.inferred_returns
                    .as_mut()
                    .unwrap()
                    .push(super::infer_return::InferredReturn { ty: tail, span: body_span, origin, schema, failure_only_result });
            }
            if checking_application_return {
                let candidates = self.inferred_returns.take().unwrap();
                let propagations = std::mem::take(&mut self.inferred_propagations);
                let actual = self.normalize_inferred_proc_returns(stream_owner, candidates, &propagations);
                self.inferred_propagations = enclosing_propagations.unwrap();
                self.expect_type(&return_ty, &actual, body_span);
            }
        } else {
            let enclosing_tail = std::mem::replace(
                &mut self.boundary.result_unit_function_tail,
                body_tail.filter(|_| return_ty.is_result_unit()),
            );
            if def.test_declaration {
                if !cfg!(feature = "native-tests") {
                    self.error(body_span, "test declarations require native-test support; use an xsht build with the native-tests feature", DiagnosticCode::CheckTestFeatureDisabled);
                }
                self.check_value_block_contents_arena(arena, source, def.body, &return_ty);
            } else {
                self.check_value_block_arena(arena, source, def.body, &return_ty);
            }
            self.boundary.result_unit_function_tail = enclosing_tail;
            if def.return_ty_defaulted && !def.test_declaration {
                self.forget_discardable_tail_bindings(arena, def.body);
            }
        }
        if !pure
            && self.declaration_inference.pending(declaration).is_some_and(|signature| signature.exported)
            && def.return_ty_defaulted
            && return_ty == Type::Result(Box::new(Type::Unit), Box::new(Type::Error))
        {
            let body_span = arena.arena.span(arena.arena.block(def.body).span);
            self.annotation_facts.push(AnnotationFact {
                kind: AnnotationFactKind::ExportedProcReturn { body: body_span },
                ty: return_ty.clone(),
            });
        }
        if inferring {
            let failure_only_candidates = self.inferred_returns.as_ref().and_then(|candidates| {
                (!candidates.is_empty()
                    && candidates.iter().all(|candidate| !super::infer_return::proc_candidate_produces_value(candidate)))
                    .then(|| candidates.iter().filter(|candidate| candidate.failure_only_result)
                        .map(|candidate| (candidate.ty.clone(), candidate.span)).collect::<Vec<_>>())
            });
            if let Some(candidates) = failure_only_candidates.filter(|candidates| !candidates.is_empty()) {
                let expected = self.failure_only_proc_unit_envelope(arena, def);
                for (actual, span) in candidates {
                    self.expect_type(&expected, &actual, span);
                }
            }
        }
        self.pop_scope();
        if !inferring {
            self.inferred_returns = outer_inference;
        }
        if (!inferring || pure)
            && let Some(signature) = self.declaration_inference.pending_mut(declaration)
        {
            signature.mark_body_checked();
        }
        self.finish_local_body_constraints(arena, body_span, local_constraints);
        if !inferring || pure {
            self.finish_stream_return_summary(arena, def, &return_ty);
        }
        self.stream_origin_owner = enclosing_stream_owner;
        self.scopes = saved_capture_scopes;
        self.boundary = enclosing_boundary;
    }

    pub(super) fn check_stream_function_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        def: &ArenaFunctionDef,
    ) {
        let body_span = arena.arena.span(arena.arena.block(def.body).span);
        self.record_callable_extent(arena, def);
        let declaration = super::FunctionDeclarationId::new(self.effect_declaration_id(arena, def.body));
        if self.declaration_inference.pending(declaration).is_some_and(super::PendingFunctionSig::body_checked) { return; }
        self.record_callable_body_check_entry();
        let saved_capture_scopes = self.scopes.clone();
        let local_constraints = self.begin_local_body_constraints();
        let enclosing_boundary = self.enter_callable_boundary();
        let stream_owner = self.effect_declaration_id(arena, def.body);
        let enclosing_stream_owner = self.stream_origin_owner.replace(stream_owner);
        self.boundary.effect_owner = Some(stream_owner);
        let return_ty = if def.return_ty_defaulted {
            self.function_return_types[&body_span].clone()
        } else { self.type_from_arena(arena, def.return_ty) };
        let item_ty = match return_ty.clone() {
            Type::Stream(item) => *item,
            Type::Unknown | Type::Invalid => Type::Unknown,
            _ => {
                self.error(
                    arena.arena.type_expr_span(def.return_ty),
                    "stream producer must return Stream[T]",
                    DiagnosticCode::CheckStreamReturn,
                );
                Type::Unknown
            }
        };
        self.boundary.current_return = Some(super::ReturnContext::Producer);
        self.boundary.current_yield = Some(item_ty);
        self.boundary.in_pure = false;
        self.boundary.current_effects = def
            .effects
            .map(|effects| arena.arena.effects(effects).collect());
        self.push_deferred_capture_scope();
        let mut saw_default = false;
        let mut param_types = Vec::new();
        let mut names = FxHashSet::default();
        let params = arena.arena.params(def.params);
        for (index, param) in params.iter().enumerate() {
            let param_span = arena.arena.span(param.span);
            if !names.insert(param.name) {
                self.error(
                    param_span,
                    "duplicate name in scope",
                    DiagnosticCode::CheckDuplicateName,
                );
            }
            if param.rest && index + 1 != params.len() {
                self.error(
                    param_span,
                    "rest parameters must be last",
                    DiagnosticCode::CheckRestPosition,
                );
            }
            let param_ty = self.infer_checked_parameter(arena, source, param);
            if param.rest && !matches!(param_ty, Type::List(_)) {
                self.error(
                    param
                        .annotation
                        .map_or(param_span, |annotation| arena.arena.type_expr_span(annotation)),
                    "rest parameters require a List type",
                    DiagnosticCode::CheckRestType,
                );
            }
            if param.default.is_some() {
                saw_default = true;
            } else if saw_default && !param.rest {
                self.error(
                    param_span,
                    "required parameters cannot follow defaulted parameters",
                    DiagnosticCode::CheckDefaultParam,
                );
            }
            // The annotation's schema expectation anchors constructor type
            // arguments in the default, as it does for an annotated `let`.
            let schema = param.annotation.and_then(|annotation| {
                self.record_constructors
                    .annotation_expectation(&arena.arena, annotation, self.current_namespace)
                    .ok()
            });
            if let Some(default) = param.default {
                let actual = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(default),
                    Some(&param_ty),
                    schema.clone(),
                );
                let default_span = arena.arena.expr_span(default);
                self.expect_type(&param_ty, &actual, default_span);
                self.record_stream_parameter_default(arena, def, index, default);
            }
            param_types.push((param.name, param_span, param_ty, schema));
        }
        self.publish_parameter_types(arena, def);
        for (index, (name, span, ty, schema)) in param_types.into_iter().enumerate() {
            let mut binding = Binding::new(ty, false);
            binding.schemas = super::BindingSchemaFacts { expectation: schema.clone(), origin: schema };
            binding.stream_origins = super::stream_origins::StreamOrigins::formal(stream_owner, index, matches!(binding.ty, Type::Any));
            self.define(name, binding, span);
        }
        self.check_value_block_arena(arena, source, def.body, &Type::Unit);
        self.record_stream_producer_effects(stream_owner);
        self.finish_local_body_constraints(arena, body_span, local_constraints);
        self.finish_stream_producer_summary(arena, def, &return_ty);
        if let Some(signature) = self.declaration_inference.pending_mut(declaration) { signature.mark_body_checked(); }
        self.stream_origin_owner = enclosing_stream_owner;
        self.pop_scope();
        self.scopes = saved_capture_scopes;
        self.boundary = enclosing_boundary;
    }

    pub(super) fn check_signal_hook_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        hook: &ArenaSignalHook,
        span: Span,
    ) {
        let local_constraints = self.begin_local_body_constraints();
        if self.options.interactive_commands.is_some() {
            self.error(
                span,
                "signal hooks are not supported in interactive input",
                DiagnosticCode::CheckSignalHook,
            );
        }
        if self.current_exported {
            self.error(
                span,
                "signal hooks are not exported",
                DiagnosticCode::CheckSignalHook,
            );
        }
        if self.module_depth > 0 {
            self.error(
                span,
                "signal hooks are entry-script-only in v1",
                DiagnosticCode::CheckSignalHookModule,
            );
        } else if self.boundary.block_depth > 0 || self.boundary.current_return.is_some() {
            self.error(
                span,
                "signal hooks are allowed only at the entry script top level",
                DiagnosticCode::CheckSignalHook,
            );
        }

        match normalize_hook_signal(&hook.signal.as_str(), span) {
            Ok(info) => {
                if self.module_depth == 0
                    && let Some(previous) = self
                        .root_signal_hooks
                        .insert(Name::intern(&info.name), span)
                {
                    self.diagnostics.push(
                        crate::diagnostic::Diagnostic::error("duplicate signal hook")
                            .with_code(DiagnosticCode::CheckDuplicateSignalHook)
                            .with_label(crate::diagnostic::Label::primary(
                                span,
                                format!("duplicate hook for `{}`", info.name),
                            ))
                            .with_label(crate::diagnostic::Label::secondary(
                                previous,
                                "first hook declared here",
                            )),
                    );
                }
            }
            Err(rejection) => self.error(
                span,
                &signal_rejection_message(&hook.signal.as_str(), rejection),
                DiagnosticCode::CheckSignalHook,
            ),
        }

        if hook.options.pre_cancel.as_deref().is_some_and(|duration| {
            crate::runtime::value::DurationValue::from_literal(duration).is_none()
        }) {
            self.error(
                span,
                "`--pre-cancel` expects a duration literal",
                DiagnosticCode::CheckSignalHook,
            );
        }
        let body = arena.arena.block(hook.body);
        if let Some(param) = arena.arena.block_params(body.params).first() {
            let param_span = arena.arena.span(param.span);
            self.error(
                param_span,
                "signal hook blocks do not accept parameters",
                DiagnosticCode::CheckSignalHook,
            );
        }

        self.record_callable_body_check_entry();
        let saved_capture_scopes = self.scopes.clone();
        self.push_deferred_capture_scope();
        let enclosing_boundary = self.enter_callable_boundary();
        self.boundary.current_return = Some(super::ReturnContext::Function(Type::Result(
            Box::new(Type::Unit), Box::new(Type::Error),
        )));
        self.boundary.in_pure = false;
        self.boundary.current_effects = Some(arena.arena.effects(hook.effects).collect());
        self.boundary.in_signal_hook = true;
        let ty = self.check_tail_block_arena(arena, source, hook.body, None);
        self.finish_local_body_constraints(arena, arena.arena.span(body.span), local_constraints);
        self.pop_scope();
        self.scopes = saved_capture_scopes;
        self.boundary = enclosing_boundary;

        match ty {
            Type::Unit | Type::Status | Type::Unknown | Type::Invalid => {}
            Type::Result(ok, _) if *ok == Type::Unit => {}
            _ => {
                let body_span = arena.arena.span(body.span);
                self.error(
                    body_span,
                    "signal hook body must produce Unit, Status, or Result[Unit]",
                    DiagnosticCode::CheckSignalHook,
                );
            }
        }
    }

    pub(super) fn check_binding_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: BindingTargetId,
        ty: Option<TypeExprId>,
        initializer: ArenaExprOrRun,
        mutable: bool,
        span: Span,
    ) {
        let expected = ty.map(|ty_id| self.type_from_arena(arena, ty_id));
        let schema = ty.and_then(|ty| {
            self.record_constructors
                .annotation_expectation(&arena.arena, ty, self.current_namespace)
                .ok()
        });
        let local_expected = if ty.is_none() {
            self.local_binding_expectation(arena, target, initializer, mutable, span)
        } else {
            None
        };
        let generic_module_alias = if !mutable && ty.is_none()
            && matches!(arena.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(_))
            && let ArenaExprOrRun::Expr(expression) = initializer
        {
            self.check_generic_module_alias_initializer(arena, source, expression)
        } else {
            None
        };
        let actual = if let Some(alias) = &generic_module_alias {
            if self.stream_origin_owner.is_some() && !self.current_exported
                && alias.signature.scheme().callable().is_quantified()
                && let ArenaExprOrRun::Expr(expression) = initializer
            {
                self.retain_named_scheme_callable(arena, alias, expression).expect("a quantified module callable retains its relationship")
            } else { Type::Function(alias.kind) }
        } else {
            self.check_expr_with_schema_arena(
                arena,
                source,
                initializer,
                expected.as_ref().or(local_expected.as_ref()),
                schema.clone(),
            )
        };
        let actual = if mutable
            && ty.is_none()
            && matches!(arena.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(_))
            && let ArenaExprOrRun::Expr(expression) = initializer
        {
            self.materialize_mutable_storage(arena, expression, actual)
        } else {
            actual
        };
        let actual = if self.current_exported && !mutable && ty.is_none()
            && let ArenaExprOrRun::Expr(expression) = initializer
            && let Type::Record(fields) = &actual
        {
            let mut materialized = fields.as_ref().clone();
            let mut changed = false;
            for (field, value, alias) in self.inferred_export_record_callables(arena, expression) {
                if materialized.get(&field) != Some(&Type::Function(alias.kind)) { continue; }
                materialized.insert(field, self.materialize_callable_value(arena, value, Type::Function(alias.kind)));
                changed = true;
            }
            if changed {
                let ty = Type::Record(Composite::new(materialized));
                self.record_expr_type(arena.arena.expr_span(expression), ty.clone());
                ty
            } else { actual }
        } else { actual };
        let callable_alias = if generic_module_alias.is_some() {
            generic_module_alias
        } else if !mutable && ty.is_none() {
            match initializer {
                ArenaExprOrRun::Expr(expression) => {
                    self.resolve_callable_alias_target(arena, expression)
                }
                _ => None,
            }
        } else {
            None
        };
        let actual = if !mutable && ty.is_none()
            && matches!(actual, Type::Function(_))
            && callable_alias.as_ref().is_some_and(|alias| !alias.signature.scheme().callable().is_quantified())
            && let ArenaExprOrRun::Expr(expression) = initializer
        {
            self.materialize_callable_value(arena, expression, actual)
        } else { actual };
        if ty.is_none() {
            self.record_inert_local_discard(arena, target, initializer);
        }
        if let ArenaExprOrRun::Expr(expression) = initializer {
            self.record_nested_result_tail(arena, source, target, expression, &actual, ty.is_some() || mutable);
        }
        if let Some(expected) = &expected
            && !contextual_empty_map_initializer_arena(arena, initializer, expected, &actual)
        {
            let init_span = expr_or_run_span_arena(arena, initializer);
            self.expect_type(expected, &actual, init_span);
        }
        if record_target_requires_schema_check(arena, target, &actual) {
            self.error(
                span,
                "record destructuring of Any requires an explicit schema check",
                DiagnosticCode::CheckDestructureType,
            );
        }
        // A discard keeps no declared receiver, so nothing reads an instance.
        if let ArenaExprOrRun::Expr(expression) = initializer
            && matches!(arena.arena.binding_target(target).kind, ArenaBindingTargetKind::Name(name) if name == "_")
            && matches!(actual, Type::Module(_))
        {
            self.call_instantiations.remove(&crate::sema::schemes::InstantiationSite::value(arena.arena.expr_span(expression)));
        }
        let names_static_import = !mutable && self.initializer_names_static_import(arena, initializer);
        let static_import_copy = names_static_import && ty.is_none();
        // An immutable annotated alias may still name this exact import.
        // The contract remains the type of the binding; the import key is
        // used only when selecting an exact callable instance for a call.
        let static_contract_source = if names_static_import && ty.is_some()
            && let Some(Type::Module(contract)) = expected.as_ref()
            && matches!(contract.origin, crate::sema::types::ModuleOrigin::Contract(_))
            && let Type::Module(module) = &actual
            && let crate::sema::types::ModuleOrigin::Static(key) = module.origin
        { Some(key) } else { None };
        let final_ty = if ty.is_none() {
            self.infer_local_binding(arena, target, initializer, mutable, span, actual)
        } else {
            expected.unwrap_or(actual)
        };
        let stream_origins = match initializer {
            ArenaExprOrRun::Expr(expression) => self.stream_expr_origin(arena, expression),
            ArenaExprOrRun::Run(_) => super::stream_origins::StreamOrigins::unproven(&final_ty),
        };
        let latent_stream_error = matches!(final_ty.unvalidated(), Type::Stream(_))
            && matches!(initializer, ArenaExprOrRun::Expr(expr)
                if self.expression_may_have_latent_stream_error(arena, expr));
        if latent_stream_error
            && let ArenaExprOrRun::Expr(expression) = initializer
        {
            self.latent_stream_error_spans
                .insert(arena.arena.expr_span(expression));
        }
        if ty.is_none()
            && callable_alias.is_none()
            && should_record_binding_annotation_arena(
                arena,
                target,
                &final_ty,
                self.current_exported,
            )
        {
            let init_span = expr_or_run_span_arena(arena, initializer);
            self.annotation_facts.push(AnnotationFact {
                kind: AnnotationFactKind::Binding {
                    span,
                    initializer: init_span,
                    exported: self.current_exported,
                },
                ty: final_ty.clone(),
            });
        }
        let boolean_proof = if !mutable && final_ty == Type::Bool {
            if let ArenaExprOrRun::Expr(expr) = initializer {
                if matches!(arena.arena.expr_kind(expr), ArenaExprKind::Ident(_)) {
                    self.lookup_value_binding_for_expr(arena, expr)
                        .binding()
                        .and_then(|binding| binding.boolean_proof.clone())
                } else {
                    Some(std::sync::Arc::new(
                        self.infer_condition_narrowings_arena(arena, expr),
                    ))
                }
            } else {
                None
            }
        } else {
            None
        };
        let origin = match initializer {
            ArenaExprOrRun::Expr(expression) => self.checked_schema_for_expr(arena, expression),
            ArenaExprOrRun::Run(_) => None,
        };
        let schema = schema.or_else(|| match initializer {
            ArenaExprOrRun::Expr(expression) => self.schema_expectation_for_expr(arena, expression),
            ArenaExprOrRun::Run(_) => None,
        });
        self.define_binding_target_arena(arena, target, &final_ty, mutable, span, &stream_origins);
        self.record_checked_local_binding(arena, target, span, &final_ty);
        if let Some(alias) = callable_alias
            && let ArenaBindingTargetKind::Name(name) = arena.arena.binding_target(target).kind
        {
            if self.current_exported
                && (alias.signature.definition().is_none()
                    || !alias.signature.scheme().explicit_return()
                    || (!(alias.kind == crate::sema::types::CallableKind::Pure)
                        && (alias.signature.scheme().inferred_effects()
                            || !alias.signature.scheme().effects().is_known())))
            {
                self.error(span, "an exported callable alias requires an explicit return and effect contract on its target", DiagnosticCode::CheckCallableAliasExport);
            }
            self.attach_callable_alias(name, alias, expr_or_run_span_arena(arena, initializer));
        }
        if let crate::syntax::arena::ArenaBindingTargetKind::Name(name) =
            arena.arena.binding_target(target).kind
            && let Some(binding) = self.current_scope_mut().get_mut(&name)
        {
            binding.boolean_proof = boolean_proof;
            binding.static_import_copy = static_import_copy;
            binding.static_contract_source = static_contract_source;
            binding.latent_stream_error = latent_stream_error;
            binding.stream_origins = stream_origins;
        }
        self.set_binding_schema_arena(arena, target, super::BindingSchemaFacts { expectation: schema, origin });
    }

    /// Whether an immutable binding with this initializer names a static import.
    pub(super) fn initializer_names_static_import(&self, arena: &ArenaProgram, initializer: ArenaExprOrRun) -> bool {
        matches!(initializer, ArenaExprOrRun::Expr(expression)
            if matches!(arena.arena.expr_kind(expression), ArenaExprKind::Ident(_))
                && self.lookup_value_binding_for_expr(arena, expression).binding()
                    .is_some_and(|binding| matches!(binding.ty, Type::Module(_)) && binding.names_static_import()))
    }

    fn expression_may_have_latent_stream_error(
        &self,
        arena: &ArenaProgram,
        expression: ExprId,
    ) -> bool {
        if self
            .latent_stream_error_spans
            .contains(&arena.arena.expr_span(expression))
        {
            return true;
        }
        match arena.arena.expr_kind(expression) {
            ArenaExprKind::If {
                branches,
                else_value,
            } => {
                arena
                    .arena
                    .if_expr_branches(branches)
                    .iter()
                    .any(|branch| {
                        self.expression_may_have_latent_stream_error(arena, branch.value)
                    }) || self.expression_may_have_latent_stream_error(arena, else_value)
            }
            ArenaExprKind::Match { arms, .. } => arena
                .arena
                .match_expr_arms(arms)
                .iter()
                .any(|arm| self.expression_may_have_latent_stream_error(arena, arm.value)),
            ArenaExprKind::Binary { left, right, .. } => {
                self.expression_may_have_latent_stream_error(arena, left)
                    || self.expression_may_have_latent_stream_error(arena, right)
            }
            ArenaExprKind::ValueBlock(block) | ArenaExprKind::Capture(block) => {
                self.block_tail_may_have_latent_stream_error(arena, block)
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
            | ArenaExprKind::Ident(_)
            | ArenaExprKind::Item
            | ArenaExprKind::List(_)
            | ArenaExprKind::ListComp { .. }
            | ArenaExprKind::MapComp { .. }
            | ArenaExprKind::Record(_)
            | ArenaExprKind::PatternTest { .. }
            | ArenaExprKind::PatternCondition { .. }
            | ArenaExprKind::Unary { .. }
            | ArenaExprKind::Call { .. }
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
            | ArenaExprKind::Try(_)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::ResourceScope { .. } => false,
        }
    }

    pub(super) fn block_tail_may_have_latent_stream_error(
        &self,
        arena: &ArenaProgram,
        block: BlockId,
    ) -> bool {
        let Some(tail) = arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .last()
            .map(|tail| arena.arena.core_stmt_id(tail))
        else {
            return false;
        };
        match arena.arena.stmt_kind(tail) {
            ArenaStmtKind::Expr(expression) => {
                self.expression_may_have_latent_stream_error(arena, expression)
            }
            ArenaStmtKind::If {
                branches,
                else_block,
            } => {
                arena
                    .arena
                    .if_branches(branches)
                    .iter()
                    .any(|branch| self.block_tail_may_have_latent_stream_error(arena, branch.block))
                    || else_block
                        .is_some_and(|block| self.block_tail_may_have_latent_stream_error(arena, block))
            }
            ArenaStmtKind::Match { arms, .. } => arena
                .arena
                .match_arms(arms)
                .iter()
                .any(|arm| self.block_tail_may_have_latent_stream_error(arena, arm.block)),
            _ => false,
        }
    }

    fn set_binding_schema_arena(
        &mut self,
        arena: &ArenaProgram,
        target: BindingTargetId,
        schemas: super::BindingSchemaFacts,
    ) {
        match &arena.arena.binding_target(target).kind {
            ArenaBindingTargetKind::Name(name) => {
                if let Some(binding) = self.current_scope_mut().get_mut(name) {
                    binding.schemas = schemas;
                }
            }
            ArenaBindingTargetKind::Record { fields, .. } => {
                for field in arena.arena.destructure_fields(*fields) {
                    let project = |schema: &Option<super::super::constants::SchemaExpectation>| schema
                        .as_ref().and_then(|schema| schema.value_context().children
                            .get(&super::super::constants::SchemaComponent::Field(field.name))).cloned();
                    let child = super::BindingSchemaFacts {
                        expectation: project(&schemas.expectation), origin: project(&schemas.origin),
                    };
                    self.set_binding_schema_arena(arena, field.target, child);
                }
            }
        }
    }

    /// `x = 1` without `let` or `var` is the shell and Python spelling of a
    /// declaration. A plain name gets a `let` fix (never auto-applied: the
    /// name may instead be a typo of an existing one) and is then declared from
    /// its value, so its later uses do not repeat the same mistake as
    /// unresolved names.
    fn report_undeclared_assignment(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: AssignTargetId,
        op: AssignOp,
        value: ArenaExprOrRun,
        span: Span,
    ) {
        let Some(name) = super::assignment_target_root_name(arena, target) else {
            return;
        };
        let mut diagnostic = Diagnostic::error(format!(
            "assignment to undefined name `{name}`; declare it with `let` or `var`"
        ))
        .with_code(DiagnosticCode::CheckUndefinedName)
        .with_label(Label::primary(span, "assignment to undefined name"));
        if op == AssignOp::Set
            && matches!(
                arena.arena.assign_target(target).kind,
                ArenaAssignTargetKind::Name(_)
            )
        {
            diagnostic = diagnostic.with_fix_hint(
                FixHint::replacement(
                    Span::at(span.source_id, span.start()),
                    "declare it with `let`",
                    "let ",
                )
                .dangerous(),
            );
            self.diagnostics.push(diagnostic);
            let ty = self.check_expr_or_run_arena(arena, source, value, None);
            self.define(name, Binding { recovery: true, ..Binding::new(ty, true) }, span);
            return;
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn binding_scope(&self, name: Name, selected: &Binding) -> Option<usize> {
        self.scopes.iter().rposition(|scope| {
            scope.get(&name).is_some_and(|candidate| {
                candidate.id == selected.id
                    && candidate.proof.same_binding(&selected.proof)
            })
        })
    }

    fn check_assignment_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: AssignTargetId,
        op: AssignOp,
        value: ArenaExprOrRun,
        span: Span,
    ) {
        let Some(name) = super::assignment_target_root_name(arena, target) else {
            self.check_env_variable_assignment_arena(arena, source, op, value, span);
            return;
        };
        let Some(binding) = self.lookup_value_binding(name, span).cloned() else {
            self.report_undeclared_assignment(arena, source, target, op, value, span);
            return;
        };
        if self.boundary.in_pure && !binding.pure_local_mutation {
            self.error(
                span,
                "pure functions can assign only to local `var` bindings declared inside the same pure function",
                DiagnosticCode::CheckPureAssignment,
            );
        }
        if self.boundary.parallel_callback_depth > binding.parallel_callback_depth {
            self.error(
                span,
                &format!(
                    "a `par-map` callback cannot assign to `{name}`, which is declared outside it: each worker runs on its own copy, so the write would be lost"
                ),
                DiagnosticCode::CheckParMapCapturedWrite,
            );
        }
        if !binding.mutable {
            self.error(
                span,
                &format!("cannot assign to `{name}`: it is not a `var`; declare with `var` to allow reassignment"),
                DiagnosticCode::CheckAssignLet,
            );
        }
        let target_ty = self.assignment_target_type_arena(
            arena,
            source,
            target,
            binding.unrefined_ty.as_ref().unwrap_or(&binding.ty),
            span,
        );
        if op == AssignOp::Set {
            let deferred_storage = matches!(self.type_constraints.resolve(&target_ty), Ok(Type::Inference(_)));
            let actual = self.check_expr_or_run_arena(arena, source, value, if deferred_storage { None } else { Some(&target_ty) });
            let value_span = expr_or_run_span_arena(arena, value);
            if !actual.can_escape_context_scope()
                && self.boundary.context_scope_depths.last().is_some_and(|depth| {
                    self.binding_scope(name, &binding)
                        .is_some_and(|owner| owner < *depth)
                })
            {
                self.error(
                    value_span,
                    "a live producer or host handle cannot escape through an outer assignment",
                    DiagnosticCode::CheckContextScopeEscape,
                );
            }
            if deferred_storage {
                let owner = self.constraint_scope();
                let operation = crate::sema::sealed_operation::SealedOperation::StoreValue {
                    storage: target_ty.clone(), replacement: actual.clone(), span: value_span,
                };
                if let Err(error) = self.type_constraints.register_source_sealed_operation(owner, operation)
                    .and_then(|_| self.type_constraints.solve_sealed_operations()) {
                    self.error(value_span, &error.to_string(), DiagnosticCode::CheckTypeMismatch);
                }
            } else {
                self.expect_type(&target_ty, &actual, value_span);
            }
            if binding.mutable && matches!(target_ty.unvalidated(), Type::Stream(_)) {
                let may_error = matches!(value, ArenaExprOrRun::Expr(expression)
                    if self.expression_may_have_latent_stream_error(arena, expression));
                if may_error {
                    for scope in self.scopes.iter_mut().rev() {
                        if let Some(current) = scope.get_mut(&name).filter(|current| {
                            current.id == binding.id
                                && current.proof.same_binding(&binding.proof)
                        }) {
                            current.latent_stream_error = true;
                            break;
                        }
                    }
                }
            }
            self.assign_stream_origin(arena, target, &binding, value, span);
            self.invalidate_binding_projection_arena(arena, target, &binding);
            return;
        }
        let rhs = self.check_expr_or_run_arena(arena, source, value, Some(target_ty.unvalidated()));
        let value_span = expr_or_run_span_arena(arena, value);
        let unresolved_local = matches!(self.type_constraints.resolve(&target_ty), Ok(Type::Inference(_)))
            && !(op == AssignOp::Add && matches!(self.type_constraints.resolve(&rhs), Ok(Type::List(_))));
        let result = match value {
            ArenaExprOrRun::Expr(rhs_expression) if unresolved_local => self.check_unresolved_compound_assignment(rhs_expression, op, &target_ty, &rhs, span, value_span),
            _ => self.check_compound_assignment_op(op, &target_ty, &rhs, span, value_span),
        };
        self.expect_type(&target_ty, &result, span);
        self.invalidate_binding_projection_arena(arena, target, &binding);
    }

    fn check_env_variable_assignment_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        op: AssignOp,
        value: ArenaExprOrRun,
        span: Span,
    ) {
        self.require_effect(
            crate::syntax::node::Effect::Env,
            span,
            "environment assignment",
        );
        if self.boundary.parallel_callback_depth > self.boundary.env_scope_parallel_depth {
            self.error(span, "a par-map callback cannot write its caller's environment",
                DiagnosticCode::CheckParMapCapturedWrite);
        }
        if self.boundary.in_pure {
            self.error(
                span,
                "environment assignment is not allowed in pure functions",
                DiagnosticCode::CheckPureEffect,
            );
        }
        if op != AssignOp::Set {
            self.error(
                span,
                "an environment variable is set only with `=`",
                DiagnosticCode::CheckAssignTarget,
            );
        }
        let actual = self.check_expr_or_run_arena(arena, source, value, None);
        let value_span = expr_or_run_span_arena(arena, value);
        if self.reject_dynamic_word(&actual, value_span) {
        } else if !super::command::can_be_env_value(&actual)
            && !matches!(actual, Type::Unknown | Type::Invalid)
        {
            self.error(
                value_span,
                &format!("environment value of type `{actual}` cannot convert to one value"),
                DiagnosticCode::CheckEnvValue,
            );
        }
    }

    fn invalidate_binding_projection_arena(
        &mut self,
        arena: &ArenaProgram,
        target: AssignTargetId,
        selected: &Binding,
    ) {
        if let Some((name, path)) = super::loop_back_edge::assign_target_path(arena, target) {
            self.forget_binding_projection(name, selected, &path);
        }
    }

    pub(super) fn invalidate_mutable_narrowings(&mut self) {
        for scope in &mut self.scopes {
            for binding in scope.values_mut() {
                if !binding.mutable {
                    continue;
                }
                binding.proof.mutate(&[]);
                if let Some(original) = binding.unrefined_ty.take() {
                    binding.ty = original;
                }
                if binding.id.and_then(|identity| self.resolved_bindings.declarations.get(&identity)).is_some_and(|declaration| declaration.global) {
                    binding.stream_origins = super::stream_origins::StreamOrigins::unproven(&binding.ty);
                }
            }
        }
    }

    fn assignment_target_type_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        target: AssignTargetId,
        root_ty: &Type,
        span: Span,
    ) -> Type {
        match &arena.arena.assign_target(target).kind {
            ArenaAssignTargetKind::Name(_) | ArenaAssignTargetKind::Env(_) => root_ty.clone(),
            ArenaAssignTargetKind::Field { base, name } => {
                let base_ty =
                    self.assignment_target_type_arena(arena, source, *base, root_ty, span);
                let base_ty = match self.type_constraints.resolve(&base_ty) {
                    Ok(ty) => ty,
                    Err(error) => {
                        self.error(span, &format!("assignment type cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return Type::Invalid;
                    }
                };
                match base_ty {
                    Type::Record(fields) => fields.get(name).cloned().unwrap_or_else(|| {
                        self.error(
                            span,
                            &format!("unknown record field `{name}`"),
                            DiagnosticCode::CheckUnknownField,
                        );
                        Type::Unknown
                    }),
                    Type::Unknown => Type::Unknown,
                    Type::Inference(_) => {
                        match self.type_constraints.project_record_field(&base_ty, *name, self.callable_solver_level(), span) {
                            Ok(ty) => ty,
                            Err(conflict) => {
                                self.expect_type(&conflict.expected, &conflict.actual, conflict.contribution);
                                Type::Invalid
                            }
                        }
                    }
                    _ => {
                        self.error(
                            span,
                            "field assignment requires a record value",
                            DiagnosticCode::CheckAssignTarget,
                        );
                        Type::Unknown
                    }
                }
            }
            ArenaAssignTargetKind::Index { base, index } => {
                let base_ty = self.assignment_target_type_arena(arena, source, *base, root_ty, span);
                let base_ty = match self.type_constraints.resolve(&base_ty) {
                    Ok(ty) => ty.into_unvalidated(),
                    Err(error) => {
                        self.error(span, &format!("assignment type cannot be resolved: {error:?}"), DiagnosticCode::CheckLocalInference);
                        return Type::Invalid;
                    }
                };
                let literal_key = match &base_ty {
                    Type::Map(key_ty, _) => self.path_literal_expectation(arena, *index, key_ty),
                    _ => None,
                };
                let index_ty = self.check_expr_arena(arena, source, *index, literal_key.as_ref());
                match base_ty {
                    Type::Map(key_ty, item_ty) => {
                        let index_span = arena.arena.expr_span(*index);
                        self.expect_type(&key_ty, &index_ty, index_span);
                        if key_ty.unvalidated() == &Type::UInt {
                            self.record_map_key_validation(&Type::Map(key_ty.clone(), item_ty.clone()), &index_ty, index_span);
                        }
                        item_ty.as_ref().clone()
                    }
                    Type::List(item_ty) => {
                        self.expect_type(&Type::Int, &index_ty, arena.arena.expr_span(*index));
                        item_ty.as_ref().clone()
                    }
                    Type::Unknown => Type::Unknown,
                    Type::Inference(_) => {
                        let site = arena.arena.expr_span(*index);
                        let owner = self.constraint_scope();
                        let result = self.type_constraints.index_store_operation(owner, site)
                            .and_then(|operation| operation.result()).cloned()
                            .unwrap_or_else(|| self.type_constraints.fresh_at_level(site, self.callable_solver_level()));
                        let operation = crate::sema::sealed_operation::SealedOperation::IndexStore {
                            receiver: base_ty.clone(), key: index_ty.clone(), result: result.clone(), span: site,
                        };
                        if let Err(error) = self.type_constraints.register_source_sealed_operation(owner, operation)
                            .and_then(|_| self.type_constraints.solve_sealed_operations()) {
                            self.error(site, &error.to_string(), DiagnosticCode::CheckAssignTarget);
                            return Type::Invalid;
                        }
                        self.record_map_key_validation(&base_ty, &index_ty, site);
                        result
                    }
                    _ => {
                        self.error(
                            span,
                            "indexed assignment requires List or Map values",
                            DiagnosticCode::CheckAssignTarget,
                        );
                        Type::Unknown
                    }
                }
            }
        }
    }

    fn check_return_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: Option<ArenaExprOrRun>,
        span: Span,
    ) {
        // Scripts select an exit status with a final top-level `Int` or
        // `abort`; top-level code has no callable to return from.
        if self.boundary.current_return.is_none() {
            self.error(
                span,
                "`return` is valid only inside a callable body",
                DiagnosticCode::CheckReturnOutsideCallable,
            );
        }
        if self.boundary.in_defer_block {
            self.error(
                span,
                "`return` cannot leave a deferred cleanup block",
                DiagnosticCode::CheckDeferControlFlow,
            );
        }
        if self.boundary.in_signal_hook {
            self.error(
                span,
                "`return` is not allowed in signal hooks",
                DiagnosticCode::CheckSignalHook,
            );
        }
        if self.boundary.current_yield.is_some() && value.is_some() {
            let value_span = value.map_or(span, |v| expr_or_run_span_arena(arena, v));
            self.error(
                value_span,
                "stream producer return cannot include a value",
                DiagnosticCode::CheckStreamReturn,
            );
        }
        if self.boundary.current_return.is_none() {
            // There is no return type to hold the value to, so the value is
            // checked on its own and the misplaced `return` is the one report.
            if let Some(value) = value {
                self.check_expr_with_schema_arena(arena, source, value, None, None);
            }
            return;
        }
        let expected = self.boundary.current_return.as_ref()
            .map_or(Type::Unit, |context| context.ty().clone());
        if !self.boundary.in_pure && self.boundary.current_yield.is_none()
            && self.boundary.effect_owner.and_then(|owner| self.declaration_inference.pending(super::FunctionDeclarationId::new(owner)))
                .is_some_and(|pending| pending.kind() == crate::sema::types::CallableKind::Proc)
            && let Some(ArenaExprOrRun::Expr(expression)) = value
            && matches!(arena.arena.expr_kind(expression), ArenaExprKind::If { .. } | ArenaExprKind::Match { .. })
        {
            if self.inferred_returns.is_some() { self.statement_positions.insert(span, super::StatementPosition::Statement); }
            let context = if self.inferred_returns.is_some() { None } else {
                tail_expr_context_arena(arena, expression, Some(&expected))
            };
            let schema = self.return_value_schema(&expected, context.as_ref());
            let previous_schema = std::mem::replace(&mut self.boundary.expected_schema, schema);
            self.check_proc_completion_expression_arena(arena, source, expression, context.as_ref().map(super::types::TypeExpectation::Required));
            self.boundary.expected_schema = previous_schema;
            return;
        }
        let inferred_expected = if expected == Type::Unknown
            && self.inferred_returns.is_some()
            && let Some(ArenaExprOrRun::Expr(expression)) = value
        {
            self.inferred_err_completion_hole(arena, expression)
        } else { None };
        let expected = inferred_expected.as_ref().unwrap_or(&expected);
        if value.is_none() && expected.is_result_unit() {
            return;
        }
        let actual = self.check_return_value_arena(arena, source, value, expected, span);
        self.record_stream_return(arena, value, &actual, expected, span);
        if !self.boundary.context_scope_depths.is_empty() && !actual.can_escape_context_scope() {
            self.error(
                span,
                "a live producer or host handle cannot escape through a lexical return",
                DiagnosticCode::CheckContextScopeEscape,
            );
        }
        if self.inference_reachable && self.inferred_returns.is_some() {
            let origin = match value {
                Some(ArenaExprOrRun::Expr(expression)) => self.stream_expr_origin(arena, expression),
                _ => super::stream_origins::StreamOrigins::default(),
            };
            let schema = match value {
                Some(ArenaExprOrRun::Expr(expression)) => self.checked_schema_for_expr(arena, expression),
                _ => None,
            };
            let failure_only_result = match value {
                Some(ArenaExprOrRun::Expr(expression)) => self.result_constructors.get(&arena.arena.expr_span(expression)) == Some(&super::CheckedResultConstructor::Err),
                _ => false,
            };
            if let Some(returns) = &mut self.inferred_returns {
                returns.push(super::infer_return::InferredReturn { ty: actual.clone(), span, origin, schema, failure_only_result });
            }
        }
        let value_span = value.map_or(span, |v| expr_or_run_span_arena(arena, v));
        if !tail_type_matches_expected(expected, &actual) {
            if !self.defer_optional_assignment(expected, &actual, value_span) {
                self.expect_type(expected, &actual, value_span);
            }
        } else {
            self.defer_static_module_contracts(expected, &actual, value_span);
        }
    }

    fn check_return_value_arena(
        &mut self, arena: &ArenaProgram, source: &str, value: Option<ArenaExprOrRun>, expected: &Type, span: Span,
    ) -> Type {
        let inference_only_unknown = self.inferred_returns.is_some() && expected == &Type::Unknown;
        let context = match value {
            Some(ArenaExprOrRun::Expr(_)) if inference_only_unknown => None,
            Some(ArenaExprOrRun::Expr(expr)) => {
                tail_expr_context_arena(arena, expr, Some(expected))
            }
            _ => None,
        };
        let actual = value
            .map(|value| {
                let schema = self.return_value_schema(expected, context.as_ref());
                self.check_expr_with_schema_arena(arena, source, value, context.as_ref(), schema)
            })
            .unwrap_or(Type::Unit);
        let actual = match (inference_only_unknown, value) {
            (true, Some(ArenaExprOrRun::Expr(expression))) if matches!(actual, Type::Function(_)) => {
                self.materialize_callable_value(arena, expression, actual)
            }
            _ => actual,
        };
        self.resolve_local_tail_type(actual, (!inference_only_unknown).then_some(expected), span)
    }

    fn return_value_schema(&self, expected: &Type, context: Option<&Type>) -> Option<crate::sema::constants::SchemaExpectation> {
        self.boundary.return_schema.as_ref().map(|schema| {
            if matches!(expected, Type::Result(_, _)) && !matches!(context, Some(Type::Result(_, _))) {
                schema.children.get(&crate::sema::constants::SchemaComponent::Success).cloned().unwrap_or_default()
            } else { schema.clone() }
        })
    }

    pub(super) fn check_proc_completion_expression_arena(
        &mut self, arena: &ArenaProgram, source: &str, expression: ExprId,
        expectation: Option<super::types::TypeExpectation<'_>>,
    ) -> Type {
        let node = arena.arena.expr(expression);
        let collecting = self.inferred_returns.is_some();
        let actual = match node.kind {
            ArenaExprKind::If { branches, else_value } => {
                self.check_if_expr_arena(arena, source, expression, branches, else_value, expectation, TailCheckingPurpose::ProcCompletion)
            }
            ArenaExprKind::Match { value, arms } => {
                self.check_match_expr_arena(arena, source, value, arms, expectation, node.span, TailCheckingPurpose::ProcCompletion)
            }
            ArenaExprKind::ValueBlock(block) => {
                self.push_scope();
                let actual = self.check_tail_block_for_purpose_arena(arena, source, block, expectation, TailCheckingPurpose::ProcCompletion);
                self.publish_value_block_exit_arena(arena, expression);
                self.pop_scope();
                actual
            }
            _ => {
                let inferred_expectation = if collecting && expectation.is_none() {
                    self.inferred_err_completion_hole(arena, expression)
                } else { None };
                let expectation = expectation.or_else(|| inferred_expectation.as_ref().map(super::types::TypeExpectation::Required));
                let actual = self.check_expr_with_expectation_arena(arena, source, expression, expectation);
                let actual = if collecting { actual } else {
                    self.resolve_local_tail_type_with_expectation(actual, expectation, node.span)
                };
                let origin = self.stream_expr_origin(arena, expression);
                let schema = self.checked_schema_for_expr(arena, expression);
                let failure_only_result = self.result_constructors.get(&node.span) == Some(&super::CheckedResultConstructor::Err);
                self.record_proc_completion(super::infer_return::InferredReturn { ty: actual.clone(), span: node.span, origin, schema, failure_only_result });
                return if collecting { Type::Unknown } else { actual };
            }
        };
        if collecting {
            self.expr_types.remove(&node.span);
            self.statement_positions.insert(node.span, super::StatementPosition::Statement);
            Type::Unknown
        } else {
            self.record_expr_type(node.span, actual.clone());
            self.record_checked_expression_origins(arena, expression, &actual);
            actual
        }
    }

    fn record_proc_completion(&mut self, candidate: super::infer_return::InferredReturn) {
        if !self.boundary.context_scope_depths.is_empty() && !candidate.ty.can_escape_context_scope() {
            self.error(candidate.span, "a live producer or host handle cannot escape through a lexical return", DiagnosticCode::CheckContextScopeEscape);
        }
        let expected = self.boundary.current_return.as_ref().expect("Proc completion owns its return context").ty().clone();
        self.record_stream_return_origin(candidate.origin.clone(), &candidate.ty, &expected, candidate.span);
        if let Some(candidates) = &mut self.inferred_returns {
            if self.inference_reachable { candidates.push(candidate); }
        } else if !tail_type_matches_expected(&expected, &candidate.ty) {
            self.expect_type(&expected, &candidate.ty, candidate.span);
        }
    }

    fn inferred_err_completion_hole(&mut self, arena: &ArenaProgram, expression: ExprId) -> Option<Type> {
        let node = arena.arena.expr(expression);
        let ArenaExprKind::Call { callee, .. } = node.kind else { return None; };
        if !matches!(arena.arena.expr_kind(callee), ArenaExprKind::Ident(name) if name == "Err") { return None; }
        self.inferred_returns.as_ref()?;
        let owner = self.boundary.proc_completion.as_ref()?.owner;
        if self.boundary.effect_owner != Some(owner) { return None; }
        let level = self.declaration_inference.pending(super::FunctionDeclarationId::new(owner))?.solver_level();
        Some(self.type_constraints.fresh_at_level(node.span, level))
    }

    fn check_yield_delegation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ExprId,
        span: Span,
    ) {
        if self.boundary.in_defer_block {
            self.error(
                span,
                "`yield` is not allowed in a deferred cleanup block",
                DiagnosticCode::CheckDeferControlFlow,
            );
        }
        if self.in_collect() {
            return self.check_collect_yield_delegation_arena(arena, source, value, span);
        }
        self.reject_yield_in_retry(span);
        let expected = self.boundary.current_yield.clone();
        if expected.is_none() {
            self.error(
                span,
                "`yield` is valid only in stream producers",
                DiagnosticCode::CheckYield,
            );
        }
        let collection = match arena.arena.expr_kind(value) {
            ArenaExprKind::List(_) | ArenaExprKind::ListComp { .. } => {
                expected.as_ref().map(|ty| Type::List(Box::new(ty.clone())))
            }
            _ => None,
        };
        let actual = self.check_expr_arena(arena, source, value, collection.as_ref());
        let value_span = arena.arena.expr_span(value);
        if matches!(actual.unvalidated(), Type::Stream(_)) {
            self.check_iteration_propagation_arena(arena, value, &actual);
        }
        self.record_stream_delegated_origin(arena, value);
        match actual.into_unvalidated() {
            Type::List(item) | Type::Stream(item) => {
                if !self.boundary.context_scope_depths.is_empty() && !item.can_escape_context_scope() {
                    self.error(
                        value_span,
                        "a delegated live producer or host handle cannot escape a context",
                        DiagnosticCode::CheckContextScopeEscape,
                    );
                }
                if let Some(expected) = expected {
                    self.expect_type(&expected, &item, value_span);
                }
            }
            Type::Unknown => {}
            _ => self.error(
                value_span,
                "yield delegation requires a List or Stream; handle Results explicitly",
                DiagnosticCode::CheckYieldDelegation,
            ),
        }
    }

    /// A retry attempt runs outside its producer's frame, so a `yield` there
    /// used to check and then fail at runtime.
    fn reject_yield_in_retry(&mut self, span: Span) {
        if self.boundary.retry_block_depth > 0 {
            self.error(
                span,
                "`yield` is not allowed inside a retry attempt",
                DiagnosticCode::CheckYield,
            );
        }
        // A producer suspended inside the block would keep its deadline open
        // while its consumer runs.
        if self.boundary.within_block_depth > 0 {
            self.error(
                span,
                "`yield` is not allowed inside a `within` block",
                DiagnosticCode::CheckYield,
            );
        }
    }

    fn check_yield_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        span: Span,
    ) {
        if self.boundary.in_defer_block {
            self.error(
                span,
                "`yield` is not allowed in a deferred cleanup block",
                DiagnosticCode::CheckDeferControlFlow,
            );
        }
        if self.in_collect() {
            return self.check_collect_yield_arena(arena, source, value, span);
        }
        self.reject_yield_in_retry(span);
        let expected = match self.boundary.current_yield.clone() {
            Some(ty) => ty,
            None => {
                self.error(
                    span,
                    "`yield` is valid only in stream producers",
                    DiagnosticCode::CheckYield,
                );
                self.check_expr_or_run_arena(arena, source, value, None);
                return;
            }
        };
        let actual = self.check_expr_or_run_arena(arena, source, value, Some(&expected));
        let value_span = expr_or_run_span_arena(arena, value);
        if matches!(actual, Type::Stream(_)) {
            self.error(
                value_span,
                "`yield` does not accept a stream; use `yield @stream`",
                DiagnosticCode::CheckYieldStream,
            );
            return;
        }
        if !self.boundary.context_scope_depths.is_empty() && !actual.can_escape_context_scope() {
            self.error(
                value_span,
                "a live producer or host handle cannot escape through yield",
                DiagnosticCode::CheckContextScopeEscape,
            );
        }
        self.expect_type(&expected, &actual, value_span);
        let origin = match value {
            ArenaExprOrRun::Expr(expression) => self.stream_expr_origin(arena, expression),
            ArenaExprOrRun::Run(_) => super::stream_origins::StreamOrigins::unproven(&actual),
        };
        self.record_stream_yield_origin(origin, value_span);
    }

    fn check_defer_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ArenaExprOrRun,
        trigger: DeferTrigger,
        span: Span,
    ) {
        if self.boundary.in_pure {
            self.error(
                span,
                "`defer` is not allowed in pure functions",
                DiagnosticCode::CheckPureDefer,
            );
        }
        if let ArenaExprOrRun::Expr(expr) = value
            && let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(expr)
        {
            let mut saved_capture_scopes = self.scopes.clone();
            let mut cleanup = self.boundary.clone();
            cleanup.in_defer_block = true;
            cleanup.loop_depth = 0;
            cleanup.value_loops.clear();
            cleanup.stream_loops.clear();
            cleanup.stream_flow = super::stream_origins::StreamFlow::Live;
            let enclosing_boundary = std::mem::replace(&mut self.boundary, cleanup);
            self.push_scope();
            let mut captures = FxHashMap::default();
            for scope in &self.scopes {
                for (&name, binding) in scope {
                    let mut binding = binding.clone();
                    if binding.mutable {
                        binding.proof.mutate(&[]);
                        if let Some(original) = binding.unrefined_ty.take() {
                            binding.ty = original;
                        }
                        binding.stream_origins = super::stream_origins::StreamOrigins::unproven(&binding.ty);
                    }
                    captures.insert(name, binding);
                }
            }
            self.current_scope_mut().extend(captures);
            // Snapshot after widening mutable captures: that reset is not a write.
            let captured = self.scopes.last().expect("cleanup captures").clone();
            let body = arena.arena.block(block);
            if let Some(param) = arena.arena.block_params(body.params).first() {
                self.error(
                    arena.arena.span(param.span),
                    "deferred cleanup blocks have no parameters",
                    DiagnosticCode::CheckBlockParams,
                );
            }
            self.push_scope();
            self.boundary.block_depth += 1;
            for statement in arena.arena.stmt_ids(body.statements) {
                let statement = arena.arena.core_stmt_id(statement);
                self.check_non_tail_stmt_arena(arena, source, statement);
                if let ArenaStmtKind::TailBareIdent(name) = arena.arena.stmt_kind(statement) {
                    let ty = match self.lookup_value_binding_for_tail(name, statement) {
                        super::ValueBindingLookup::Found(binding) => binding.ty.clone(),
                        super::ValueBindingLookup::Missing | super::ValueBindingLookup::NoSite => {
                            Type::Unknown
                        }
                    };
                    if !expr_ty_auto_propagates(&ty)
                        && !ty.matches_expected(&Type::Unit)
                        && ty != Type::Bool
                    {
                        self.error(arena.arena.stmt_span(statement), "cleanup statement must produce Unit; use `let _ = ...` to discard a value", DiagnosticCode::CheckDeferType);
                    }
                }
            }
            self.boundary.block_depth -= 1;
            self.pop_scope();
            // Reuse the checked mutation stamps, including nested cleanups, rather
            // than scanning assignment names. Only defer runs on a normal exit.
            if trigger == DeferTrigger::Exit {
                let owner = saved_capture_scopes.last_mut().expect("defer has an enclosing scope");
                for (&name, before) in &captured {
                    if before.mutable && let Some(after) = self.current_scope().get(&name)
                        && after.proof.same_binding(&before.proof)
                    {
                        let paths = after.proof.mutation_paths_since(&before.proof);
                        if !paths.is_empty() {
                            owner.deferred_writes.push(super::DeferredWrite {
                                name,
                                proof: before.proof.clone(),
                                paths,
                            });
                        }
                    }
                }
            }
            self.pop_scope();
            self.scopes = saved_capture_scopes;
            self.leave_cleanup_boundary(enclosing_boundary);
            self.expr_types
                .insert(arena.arena.expr_span(expr), Type::Unit);
            return;
        }
        let ty = self.check_expr_or_run_arena(arena, source, value, None);
        self.record_statement_error(&ty, span);
        match ty {
            Type::Unit | Type::Status | Type::Unknown => {}
            Type::Result(ok, _) if *ok == Type::Unit => {}
            _ => {
                let value_span = expr_or_run_span_arena(arena, value);
                self.error(
                    value_span,
                    "deferred cleanup must produce Unit, Status, or Result[Unit]",
                    DiagnosticCode::CheckDeferType,
                );
            }
        }
    }

    /// Explain the existing block-parameter error when an empty stream-stage
    /// call in a control head left the immediately following block to its body.
    pub(super) fn note_misplaced_head_stage_block(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        head: ExprId,
        block: BlockId,
    ) {
        let syntax = &arena.arena;
        let block = syntax.block(block);
        let Some(param) = syntax.block_params(block.params).first() else { return };
        let head = match syntax.expr_kind(head) {
            ArenaExprKind::PatternCondition { value, .. } => value,
            _ => head,
        };
        let stage = match syntax.expr_kind(head) {
            ArenaExprKind::StructuredPipeline { stages, .. } => syntax.stream_stages(stages).last(),
            ArenaExprKind::Pipeline { stages, .. } => syntax.pipe_stages(stages).last().and_then(|stage| {
                match &stage.kind {
                    ArenaPipeStageKind::Stream(stage) => Some(stage),
                    ArenaPipeStageKind::Expr(_) => None,
                }
            }),
            _ => None,
        };
        let Some(stage) = stage else { return };
        if stage.block.is_some() || !stage.args.is_empty() || !crate::syntax::grammar::stream_stage(stage.kind).block {
            return;
        }
        let span = syntax.span(stage.span);
        let body = syntax.span(block.span);
        if !source.get(span.end()..body.start()).is_some_and(|gap| gap.trim().is_empty())
            || !source.get(span.range()).and_then(|text| text.strip_suffix(')'))
                .and_then(|text| text.rsplit_once('('))
                .is_some_and(|(_, args)| args.trim().is_empty())
        {
            return;
        }
        let param_span = syntax.span(param.span);
        const NOTE: &str = "drop the empty stage parentheses `()` if this block belongs to the stream stage";
        if let Some(diagnostic) = self.diagnostics.iter_mut().rev().find(|diagnostic| {
            diagnostic.code == Some(DiagnosticCode::CheckBlockParams)
                && diagnostic.labels.first().is_some_and(|label| label.span == param_span)
        }) && !diagnostic.notes.iter().any(|note| note == NOTE) {
            diagnostic.notes.push(NOTE.to_owned());
        }
    }

    pub(super) fn check_block_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
    ) {
        self.check_block_arena_inner(arena, source, block_id, false);
    }

    fn check_block_with_exit_bindings_arena(&mut self, arena: &ArenaProgram, source: &str, block_id: BlockId) {
        self.check_block_arena_inner(arena, source, block_id, true);
    }

    fn check_block_arena_inner(&mut self, arena: &ArenaProgram, source: &str, block_id: BlockId, capture_exit: bool) {
        let block = arena.arena.block(block_id);
        if let Some(param) = arena.arena.block_params(block.params).first() {
            let param_span = arena.arena.span(param.span);
            self.error(
                param_span,
                "this block does not receive parameters",
                DiagnosticCode::CheckBlockParams,
            );
        }
        self.push_scope();
        self.check_statement_block_contents_arena_inner(arena, source, block_id, capture_exit);
        self.pop_scope();
    }

    pub(super) fn check_statement_block_contents_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
    ) {
        self.check_statement_block_contents_arena_inner(arena, source, block_id, false);
    }

    fn check_statement_block_contents_arena_inner(&mut self, arena: &ArenaProgram, source: &str, block_id: BlockId, capture_exit: bool) {
        let enclosing_bound = self.enter_block_effect_bound(arena, block_id);
        self.check_statement_block_statements_arena(arena, source, block_id, capture_exit);
        self.leave_block_effect_bound(enclosing_bound);
    }

    fn check_statement_block_statements_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        capture_exit: bool,
    ) {
        let enclosing_flow = self.boundary.stream_flow;
        self.check_statement_block_statements_arena_inner(arena, source, block_id, capture_exit);
        self.boundary.stream_flow = enclosing_flow;
    }

    fn check_statement_block_statements_arena_inner(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        capture_exit: bool,
    ) {
        let block = arena.arena.block(block_id);
        self.boundary.block_depth += 1;
        let previous_reachable = self.inference_reachable;
        for stmt_id in arena.arena.stmt_ids(block.statements) {
            self.check_stmt_arena(arena, source, stmt_id);
            if self.inferred_returns.is_some() && self.return_inference_stmt_returns(arena, stmt_id)
            {
                self.inference_reachable = false;
            }
        }
        self.inference_reachable = previous_reachable;
        if self.block_definitely_exits_arena(arena, block_id) {
            self.definitely_exiting_block_spans
                .insert(arena.arena.span(block.span));
        } else if capture_exit {
            // The branch join reads this snapshot before the usual scope pop.
            self.apply_deferred_writes();
            self.block_exit_bindings.insert(block_id, self.scopes.clone());
        }
        self.boundary.block_depth -= 1;
    }

    // Only checked exits count. A call that can fail still has a success continuation.
    fn block_definitely_exits_arena(&self, arena: &ArenaProgram, block: BlockId) -> bool {
        arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .any(|id| self.stmt_definitely_exits_arena(arena, id))
    }

    fn stmt_definitely_exits_arena(&self, arena: &ArenaProgram, statement: StmtId) -> bool {
        match arena.arena.stmt_kind(statement) {
            ArenaStmtKind::Sugar { expansion, .. } => {
                self.stmt_definitely_exits_arena(arena, expansion)
            }
            ArenaStmtKind::Return(_) => self.boundary.current_return.is_some(),
            ArenaStmtKind::Exit(_) => true,
            ArenaStmtKind::Break { .. } | ArenaStmtKind::Continue => self.boundary.loop_depth > 0,
            ArenaStmtKind::Expr(expr) => self.expr_definitely_exits_arena(arena, expr),
            ArenaStmtKind::Let {
                initializer: ArenaExprOrRun::Expr(expr),
                ..
            }
            | ArenaStmtKind::Var {
                initializer: ArenaExprOrRun::Expr(expr),
                ..
            }
            | ArenaStmtKind::Assign {
                value: ArenaExprOrRun::Expr(expr),
                ..
            } => self.expr_definitely_exits_arena(arena, expr),
            ArenaStmtKind::If {
                branches,
                else_block,
            } => {
                for branch in arena.arena.if_branches(branches) {
                    if self.expr_definitely_exits_arena(arena, branch.condition) {
                        return true;
                    }
                    match arena.arena.expr_kind(branch.condition) {
                        ArenaExprKind::Bool(false) => continue,
                        ArenaExprKind::Bool(true) => {
                            return self.block_definitely_exits_arena(arena, branch.block);
                        }
                        _ if !self.block_definitely_exits_arena(arena, branch.block) => {
                            return false;
                        }
                        _ => {}
                    }
                }
                else_block.is_some_and(|block| self.block_definitely_exits_arena(arena, block))
            }
            ArenaStmtKind::Match { value, arms } => {
                let arms = arena.arena.match_arms(arms);
                let ty = self
                    .expr_types
                    .get(&arena.arena.expr_span(value))
                    .cloned()
                    .unwrap_or(Type::Unknown);
                match_is_exhaustive_arena(arena, &ty, arms, &self.exhaustiveness_facts())
                    && arms
                        .iter()
                        .all(|arm| self.block_definitely_exits_arena(arena, arm.block))
            }
            ArenaStmtKind::Loop { block } => !block_has_exit_point_ast(arena, block),
            ArenaStmtKind::While { condition, block }
                if matches!(arena.arena.expr_kind(condition), ArenaExprKind::Bool(true)) =>
            {
                !block_has_exit_point_ast(arena, block)
            }
            ArenaStmtKind::Use(_) | ArenaStmtKind::Export(_) | ArenaStmtKind::TypeDef(_)
            | ArenaStmtKind::ErrorDef(_) | ArenaStmtKind::Const { .. }
            | ArenaStmtKind::ProcDef(_) | ArenaStmtKind::CliMain(_)
            | ArenaStmtKind::PureDef(_) | ArenaStmtKind::StreamDef(_)
            | ArenaStmtKind::SignalHook(_) | ArenaStmtKind::Yield(_)
            | ArenaStmtKind::YieldDelegate(_) | ArenaStmtKind::Defer(..)
            | ArenaStmtKind::For { .. } | ArenaStmtKind::Guard { .. }
            | ArenaStmtKind::Let { initializer: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Var { initializer: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Assign { value: ArenaExprOrRun::Run(_), .. }
            | ArenaStmtKind::Assert { .. } | ArenaStmtKind::Command(_)
            | ArenaStmtKind::TailBareIdent(_) => false,
            ArenaStmtKind::While { .. } => false,
        }
    }

    fn expr_definitely_exits_arena(&self, arena: &ArenaProgram, expr: ExprId) -> bool {
        match arena.arena.expr_kind(expr) {
            ArenaExprKind::ValueBlock(block) => self.block_definitely_exits_arena(arena, block),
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
            | ArenaExprKind::Ident(_)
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
            | ArenaExprKind::Try(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ErrorContext { .. }
            | ArenaExprKind::ContextScope { .. }
            | ArenaExprKind::TempDirScope { .. }
            | ArenaExprKind::ResourceScope { .. } => false,
        }
    }

    fn expect_unmerged_tail_branch(
        &mut self,
        expectation: Option<super::types::TypeExpectation<'_>>,
        previous: Option<&Type>,
        branch: &Type,
        span: Span,
    ) {
        if !matches!(expectation, Some(super::types::TypeExpectation::Required(_)))
            && let Some(previous) = previous
        {
            self.expect_type(previous, branch, span);
        }
    }

    pub(super) fn check_tail_block_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: Option<&Type>,
    ) -> Type {
        self.check_tail_block_with_expectation_arena(
            arena,
            source,
            block_id,
            expected.map(super::types::TypeExpectation::Required),
        )
    }

    pub(super) fn check_tail_block_with_expectation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expectation: Option<super::types::TypeExpectation<'_>>,
    ) -> Type {
        self.check_tail_block_for_purpose_arena(arena, source, block_id, expectation, TailCheckingPurpose::Value)
    }

    fn check_tail_block_for_purpose_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let block = arena.arena.block(block_id);
        if let Some(param) = arena.arena.block_params(block.params).first() {
            let param_span = arena.arena.span(param.span);
            self.error(
                param_span,
                "this block does not receive parameters",
                DiagnosticCode::CheckBlockParams,
            );
        }
        self.check_tail_block_contents_with_expectation_arena(arena, source, block_id, expectation, purpose)
    }

    pub(super) fn check_tail_block_contents_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expected: Option<&Type>,
    ) -> Type {
        self.check_tail_block_contents_with_expectation_arena(
            arena,
            source,
            block_id,
            expected.map(super::types::TypeExpectation::Required),
            TailCheckingPurpose::Value,
        )
    }

    fn check_tail_block_contents_with_expectation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let enclosing_bound = self.enter_block_effect_bound(arena, block_id);
        let ty = self.check_tail_block_statements_arena(arena, source, block_id, expectation, purpose);
        self.leave_block_effect_bound(enclosing_bound);
        ty
    }

    fn check_tail_block_statements_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let enclosing_flow = self.boundary.stream_flow;
        let actual = self.check_tail_block_statements_arena_inner(arena, source, block_id, expectation, purpose);
        self.boundary.stream_flow = enclosing_flow;
        actual
    }

    fn check_tail_block_statements_arena_inner(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        block_id: BlockId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let expected = expectation.map(super::types::TypeExpectation::context);
        let block = arena.arena.block(block_id);
        self.boundary.block_depth += 1;
        let stmt_ids: Vec<StmtId> = arena
            .arena
            .stmt_ids(block.statements)
            .map(|id| arena.arena.core_stmt_id(id))
            .collect();
        let previous_reachable = self.inference_reachable;
        let result = if let Some((&tail, non_tail)) = stmt_ids.split_last() {
            let valueless_if = tail_if_is_valueless(arena, tail, purpose);
            let tail_producing = tail_stmt_requires_value_checking(arena, tail, purpose);
            for &stmt_id in non_tail {
                let previous_tail = std::mem::replace(&mut self.boundary.context_scope_tail_value, false);
                self.check_non_tail_stmt_arena(arena, source, stmt_id);
                self.boundary.context_scope_tail_value = previous_tail;
                if self.inferred_returns.is_some()
                    && self.return_inference_stmt_returns(arena, stmt_id)
                {
                    self.inference_reachable = false;
                }
            }
            if tail_producing {
                let diagnostics_before = self.diagnostics.len();
                let ty = self.check_tail_stmt_with_expectation_arena(
                    arena,
                    source,
                    tail,
                    expectation,
                    purpose,
                );
                let candidate_accepts = self.diagnostics.len() == diagnostics_before
                    && expectation
                        .is_some_and(|expectation| expectation.accepts_optional_branch(&ty));
                if let Some(expected) = expected {
                    let tail_span = arena.arena.stmt_span(tail);
                    if !tail_type_matches_expected(expected, &ty) && !candidate_accepts && !self.defer_optional_assignment(expected, &ty, tail_span) {
                        self.expect_type(expected, &ty, tail_span);
                    }
                }
                ty
            } else if valueless_if {
                self.check_valueless_tail_if_arena(arena, source, tail)
            } else {
                self.check_stmt_arena(arena, source, tail);
                // The block's value is this tail's `Unit`; a bare call here
                // would be the value instead.
                if !expected.is_some_and(|ty| *ty == Type::Unit || ty.is_result_unit()) {
                    self.discardable_bindings
                        .remove(&arena.arena.stmt_span(tail));
                }
                Type::Unit
            }
        } else {
            Type::Unit
        };
        let reachable = self.inference_reachable;
        self.inference_reachable = previous_reachable;
        self.boundary.block_depth -= 1;
        let always_returns = if self.inferred_returns.is_some() {
            self.return_inference_block_returns(arena, block_id)
        } else {
            self.block_never_falls_through_checked_arena(arena, block_id)
        };
        if !reachable || always_returns {
            Type::Unknown
        } else if purpose == TailCheckingPurpose::ProcCompletion && result != Type::Unknown {
            let span = arena.arena.span(block.span);
            let origin = self.stream_block_origin(arena, block_id);
            let schema = self.checked_block_schema(arena, block_id);
            let collecting = self.inferred_returns.is_some();
            let failure_only_result = stmt_ids.last().is_some_and(|tail| {
                let statement = arena.arena.stmt(*tail);
                matches!(statement.kind, ArenaStmtKind::Expr(expression)
                    if self.result_constructors.get(&arena.arena.expr_span(expression)) == Some(&super::CheckedResultConstructor::Err))
            });
            self.record_proc_completion(super::infer_return::InferredReturn { ty: result.clone(), span, origin, schema, failure_only_result });
            if collecting { Type::Unknown } else { result }
        } else {
            result
        }
    }

    /// A value branch whose block ends without a value (a trailing `let`, or
    /// nothing) completes with Unit. The block checker reports a mismatch only
    /// for a tail value, so such a branch used to satisfy any expected type
    /// and the function then failed preparation.
    fn check_unit_branch_completion(
        &mut self,
        arena: &ArenaProgram,
        block: BlockId,
        expected: Option<Type>,
        actual: &Type,
    ) {
        if *actual == Type::Unit
            && let Some(expected) = expected
            && !tail_type_matches_expected(&expected, actual)
        {
            self.expect_type(
                &expected,
                actual,
                arena.arena.span(arena.arena.block(block).span),
            );
        }
    }

    fn return_inference_block_returns(&self, arena: &ArenaProgram, block: BlockId) -> bool {
        arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .any(|id| self.return_inference_stmt_returns(arena, id))
    }

    fn return_inference_stmt_returns(&self, arena: &ArenaProgram, id: StmtId) -> bool {
        match arena.arena.stmt_kind(id) {
            ArenaStmtKind::Sugar { expansion, .. } => {
                self.return_inference_stmt_returns(arena, expansion)
            }
            ArenaStmtKind::Return(_) => true,
            ArenaStmtKind::Expr(expr) => match arena.arena.expr_kind(expr) {
                ArenaExprKind::ErrorContext { block, .. } => {
                    self.return_inference_block_returns(arena, block)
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
                | ArenaExprKind::Ident(_)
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
                | ArenaExprKind::Try(_)
                | ArenaExprKind::Capture(_)
                | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
                | ArenaExprKind::Convert { .. }
                | ArenaExprKind::Collect { .. }
                | ArenaExprKind::Loop { .. }
                | ArenaExprKind::Retry { .. }
                | ArenaExprKind::ValueBlock(_)
                | ArenaExprKind::ContextScope { .. }
                | ArenaExprKind::TempDirScope { .. }
                | ArenaExprKind::ResourceScope { .. } => false,
            },
            ArenaStmtKind::If {
                branches,
                else_block: Some(other),
            } => {
                arena
                    .arena
                    .if_branches(branches)
                    .iter()
                    .all(|branch| self.return_inference_block_returns(arena, branch.block))
                    && self.return_inference_block_returns(arena, other)
            }
            ArenaStmtKind::Match { value, arms } => {
                let Some(ty) = self.expr_types.get_expr(arena, value) else {
                    return false;
                };
                let arms = arena.arena.match_arms(arms);
                patterns_are_exhaustive_arena(
                    arena,
                    ty,
                    arms.iter()
                        .filter(|arm| arm.guard.is_none())
                        .map(|arm| arm.pattern),
                    &self.exhaustiveness_facts(),
                ) && arms
                    .iter()
                    .all(|arm| self.return_inference_block_returns(arena, arm.block))
            }
            ArenaStmtKind::Loop { block } => !block_control_flow(arena, block, &FlowFacts::AST_ONLY).breaks_target,
            ArenaStmtKind::While { condition, block } if matches!(arena.arena.expr_kind(condition), ArenaExprKind::Bool(true)) => {
                !block_control_flow(arena, block, &FlowFacts::AST_ONLY).breaks_target
            }
            ArenaStmtKind::Use(_)
            | ArenaStmtKind::Export(_)
            | ArenaStmtKind::TypeDef(_)
            | ArenaStmtKind::ErrorDef(_)
            | ArenaStmtKind::Const { .. }
            | ArenaStmtKind::Let { .. }
            | ArenaStmtKind::Var { .. }
            | ArenaStmtKind::Assign { .. }
            | ArenaStmtKind::ProcDef(_)
            | ArenaStmtKind::CliMain(_)
            | ArenaStmtKind::PureDef(_)
            | ArenaStmtKind::StreamDef(_)
            | ArenaStmtKind::SignalHook(_)
            | ArenaStmtKind::Yield(_)
            | ArenaStmtKind::YieldDelegate(_)
            | ArenaStmtKind::Defer(..)
            | ArenaStmtKind::If {
                else_block: None, ..
            }
            | ArenaStmtKind::While { .. }
            | ArenaStmtKind::For { .. }
            | ArenaStmtKind::Guard { .. }
            | ArenaStmtKind::Assert { .. }
            | ArenaStmtKind::Break { .. }
            | ArenaStmtKind::Continue
            | ArenaStmtKind::Exit(_)
            | ArenaStmtKind::Command(_)
            | ArenaStmtKind::TailBareIdent(_) => false,
        }
    }

    fn check_non_tail_stmt_arena(&mut self, arena: &ArenaProgram, source: &str, id: StmtId) {
        let id = arena.arena.core_stmt_id(id);
        let stmt = arena.arena.stmt(id);
        self.statement_positions
            .insert(stmt.span, super::StatementPosition::Statement);
        if let ArenaStmtKind::Expr(expr_id) = stmt.kind {
            self.statement_root = Some(arena.arena.expr_span(expr_id));
            self.statement_expression_spans
                .insert(arena.arena.expr_span(expr_id));
            self.propagating_statements.insert(stmt.span);
            let ty = if let ArenaExprKind::ValueBlock(block) = arena.arena.expr_kind(expr_id) {
                self.check_block_arena(arena, source, block);
                self.expr_types
                    .insert(arena.arena.expr_span(expr_id), Type::Unit);
                Type::Unit
            } else {
                self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(expr_id),
                    None,
                    None,
                )
            };
            self.record_inert_expression_discard(arena, ArenaExprOrRun::Expr(expr_id));
            let ty = self.statement_result_with_unit_payload(&ty, arena.arena.expr_span(expr_id));
            let bool_fix_source = self.bool_statement_expression_source(arena, source, &ty, expr_id);
            if self.reject_bool_statement_with_source_fix(bool_fix_source, &ty, stmt.span) {
                return;
            }
            self.record_statement_error(&ty, stmt.span);
            if !matches!(arena.arena.expr_kind(expr_id), ArenaExprKind::StructuredPipeline { .. }) || self.stream_expr_may_complete(arena, expr_id) {
                self.reject_discarded_value(
                &ty,
                stmt.span,
                arena.arena.expr_span(expr_id),
                true,
                copy_update_mistake(arena, expr_id, &ty),
            );
            }
            return;
        }
        self.check_stmt_arena(arena, source, id);
    }

    pub(super) fn check_tail_stmt_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: StmtId,
        expected: Option<&Type>,
    ) -> Type {
        self.check_tail_stmt_with_expectation_arena(
            arena,
            source,
            id,
            expected.map(super::types::TypeExpectation::Required),
            TailCheckingPurpose::Value,
        )
    }

    fn check_tail_stmt_with_expectation_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: StmtId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        self.record_guarded_node(arena.arena.stmt_span(id));
        self.stream_origin_inputs.flow_memo.begin();
        let actual = self.check_tail_stmt_with_expectation_arena_inner(arena, source, id, expectation, purpose);
        if matches!(arena.arena.stmt_kind(id), ArenaStmtKind::If { .. } | ArenaStmtKind::Match { .. }) {
            if purpose == TailCheckingPurpose::ProcCompletion && self.inferred_returns.is_some() {
                self.expr_types.remove(&arena.arena.stmt_span(id));
                self.statement_positions.insert(arena.arena.stmt_span(id), super::StatementPosition::Statement);
            } else { self.expr_types.insert(arena.arena.stmt_span(id), actual.clone()); }
        }
        self.record_checked_stream_tail(arena, id, &actual);
        self.record_checked_tail_schema(arena, id);
        self.advance_stream_flow(arena, id);
        actual
    }

    fn check_tail_stmt_with_expectation_arena_inner(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: StmtId,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let expected = expectation.map(super::types::TypeExpectation::context);
        let id = arena.arena.core_stmt_id(id);
        let stmt = arena.arena.stmt(id);
        if purpose == TailCheckingPurpose::ProcCompletion && matches!(stmt.kind, ArenaStmtKind::Command(_)) {
            self.check_stmt_arena(arena, source, id);
            return Type::Unit;
        }
        self.statement_positions
            .insert(stmt.span, super::StatementPosition::Value);
        if matches!(
            stmt.kind,
            ArenaStmtKind::If { .. } | ArenaStmtKind::Match { .. }
        ) {
            self.branch_constructs.insert(stmt.span);
        }
        // A `Unit` body leaves a `Result[Unit]` tail nothing to become, and
        // the direct tail of a `Result[Unit]` function propagates as that
        // function's result. Against any other result type, or none, the tail
        // is the body's value, as is a tail that builds or captures a
        // `Result`. The question is asked of the operand under a `?`, which
        // is what remains when the `?` is redundant.
        let propagating = match stmt.kind {
            ArenaStmtKind::Expr(expr) => {
                let operand = match arena.arena.expr_kind(expr) {
                    ArenaExprKind::Try(operand) => operand,
                    _ => expr,
                };
                expected == Some(&Type::Unit)
                    || (expected.is_some_and(Type::is_result_unit)
                        && self.boundary.result_unit_function_tail == Some(id)
                        && !tail_expr_uses_result_context_arena(arena, operand))
            }
            _ => false,
        };
        if propagating {
            self.propagating_statements.insert(stmt.span);
        } else {
            self.propagating_statements.remove(&stmt.span);
        }
        if let ArenaStmtKind::Expr(expr_id) = stmt.kind {
            self.statement_root = Some(arena.arena.expr_span(expr_id));
        }
        if expected.is_some_and(|ty| ty == &Type::Unit || ty.is_result_unit())
            && !(expected.is_some_and(Type::is_result_unit)
                && tail_stmt_uses_result_context_arena(arena, id))
        {
            if let ArenaStmtKind::Expr(expr_id) = stmt.kind {
                let previous_tail = std::mem::replace(&mut self.boundary.context_scope_tail_value, false);
                // A statement's Unit result is produced by consuming its value;
                // it must not constrain a Bool-producing call before Bool statement
                // classification. Blocks and inferred schemas still need their
                // declared success context while checking their contents.
                let context = statement_tail_needs_value_context_arena(arena, expr_id)
                    .then(|| tail_expr_context_arena(arena, expr_id, expected))
                    .flatten();
                let schema = self.boundary.expected_schema.as_ref().map(|schema| {
                    if expected.is_some_and(Type::is_result)
                        && !context.as_ref().is_some_and(Type::is_result)
                    {
                        schema
                            .children
                            .get(&crate::sema::constants::SchemaComponent::Success)
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        schema.clone()
                    }
                });
                let actual = self.check_expr_with_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(expr_id),
                    context.as_ref(),
                    schema,
                );
                self.boundary.context_scope_tail_value = previous_tail;
                if purpose == TailCheckingPurpose::ProcCompletion {
                    let origin = self.stream_expr_origin(arena, expr_id);
                    let schema = self.checked_schema_for_expr(arena, expr_id);
                    let expr_span = arena.arena.expr_span(expr_id);
                    let failure_only_result = self.result_constructors.get(&expr_span) == Some(&super::CheckedResultConstructor::Err);
                    self.record_proc_completion(super::infer_return::InferredReturn { ty: actual.clone(), span: expr_span, origin, schema, failure_only_result });
                }
                self.record_inert_expression_discard(arena, ArenaExprOrRun::Expr(expr_id));
                if actual.is_result() && expected.is_some_and(Type::is_result_unit) {
                    // The type stays the function's result, so its error
                    // is still checked against the declared one and no
                    // `error` effect is asked of a proc that only hands
                    // its callee's result back.
                    if expr_ty_auto_propagates(&actual)
                        && self.propagating_statements.contains(&stmt.span)
                    {
                        self.statement_positions
                            .insert(stmt.span, super::StatementPosition::Statement);
                    }
                    return actual;
                }
                let bool_fix_source = self.bool_statement_expression_source(arena, source, &actual, expr_id);
                return self.check_unit_statement_value_tail(
                    bool_fix_source,
                    &actual,
                    stmt.span,
                    arena.arena.expr_span(expr_id),
                    copy_update_mistake(arena, expr_id, &actual),
                    true,
                );
            }
            self.statement_positions
                .insert(stmt.span, super::StatementPosition::Statement);
            self.check_stmt_arena(arena, source, id);
            if let ArenaStmtKind::TailBareIdent(name) = stmt.kind
                && let super::ValueBindingLookup::Found(binding) = self.lookup_value_binding_for_tail(name, id)
            {
                let returned = binding.ty.clone();
                self.record_expr_type(stmt.span, returned.clone());
                if let Some(expected) = expected.filter(|ty| ty.is_result_unit())
                    && let Ok(actual @ Type::Result(..)) = self.type_constraints.resolve(&returned)
                    && actual.contains_inference()
                {
                    self.expect_type(expected, &actual, stmt.span);
                }
            }
            return Type::Unit;
        }
        match stmt.kind {
            ArenaStmtKind::Assert { .. } => {
                self.statement_positions
                    .insert(stmt.span, super::StatementPosition::Statement);
                self.check_stmt_arena(arena, source, id);
                Type::Unit
            }
            ArenaStmtKind::Expr(expr_id) => {
                let inferred_completion_hole = if purpose == TailCheckingPurpose::ProcCompletion
                    && self.inferred_returns.is_some()
                    && expectation.is_none()
                {
                    self.inferred_err_completion_hole(arena, expr_id)
                } else { None };
                if expected.is_some_and(|ty| *ty == Type::Unit || ty.is_result_unit()) {
                    self.statement_expression_spans
                        .insert(arena.arena.expr_span(expr_id));
                }
                // A bare block in tail position has this tail's rule for its
                // own last statement: where a `Result[T]` is expected, that
                // statement may be a `T` or a `Result[T]`. So the block takes
                // the whole expectation, as the branches of a tail `if` do,
                // instead of the success type alone.
                let ctx = match arena.arena.expr_kind(expr_id) {
                    ArenaExprKind::ValueBlock(_) => expected.cloned(),
                    _ => tail_expr_context_arena(arena, expr_id, expected),
                };
                let expr_expectation = inferred_completion_hole.as_ref().map(super::types::TypeExpectation::Required).or_else(|| expectation.and_then(|expectation| {
                    ctx.as_ref().map(|context| match expectation {
                        super::types::TypeExpectation::Required(_) => {
                            super::types::TypeExpectation::Required(context)
                        }
                        super::types::TypeExpectation::BranchCandidate(candidate)
                            if candidate == context =>
                        {
                            super::types::TypeExpectation::BranchCandidate(context)
                        }
                        super::types::TypeExpectation::BranchCandidate(_) => {
                            super::types::TypeExpectation::Required(context)
                        }
                    })
                }));
                let previous = std::mem::replace(&mut self.boundary.context_scope_tail_value, true);
                let schema = self.boundary.expected_schema.as_ref().map(|schema| {
                    if matches!(expected, Some(Type::Result(_, _)))
                        && !matches!(ctx, Some(Type::Result(_, _)))
                    {
                        schema
                            .children
                            .get(&crate::sema::constants::SchemaComponent::Success)
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        schema.clone()
                    }
                });
                let ty = self.check_expr_with_expectation_and_schema_arena(
                    arena,
                    source,
                    ArenaExprOrRun::Expr(expr_id),
                    expr_expectation,
                    schema,
                );
                self.boundary.context_scope_tail_value = previous;
                let ty = self.resolve_local_tail_type_with_expectation(
                    ty,
                    expectation,
                    stmt.span,
                );
                // An inferred return takes this tail's `Result[Unit]` as the
                // function's result, which makes it the propagating tail of a
                // `Result[Unit]` body. A constructed `Ok()` or `Err(..)` is
                // the value itself.
                if expected.is_none()
                    && expr_ty_auto_propagates(&ty)
                    && self.boundary.result_unit_function_tail == Some(id)
                    && !tail_stmt_uses_result_context_arena(arena, id)
                {
                    self.statement_positions
                        .insert(stmt.span, super::StatementPosition::Statement);
                    self.propagating_statements.insert(stmt.span);
                    self.statement_expression_spans
                        .insert(arena.arena.expr_span(expr_id));
                } else if expected.is_none()
                    && purpose == TailCheckingPurpose::ProcCompletion
                    && ty == Type::Unit
                {
                    self.statement_expression_spans
                        .insert(arena.arena.expr_span(expr_id));
                    if self.boundary.result_unit_function_tail == Some(id)
                        && !tail_stmt_uses_result_context_arena(arena, id)
                    {
                        self.statement_positions
                            .insert(stmt.span, super::StatementPosition::Statement);
                        self.propagating_statements.insert(stmt.span);
                    }
                } else if expected.is_none()
                    && purpose == TailCheckingPurpose::ProcCompletion
                    && expr_ty_auto_propagates(&ty)
                    && !tail_stmt_uses_result_context_arena(arena, id)
                {
                    self.record_statement_error(&ty, stmt.span);
                }
                ty
            }
            ArenaStmtKind::TailBareIdent(name) => {
                let ty = match self.tail_typed_callable(name, id, stmt.span, expected) {
                    Some(ty) => ty,
                    None => self.check_tail_bare_ident_arena(arena, source, name, id, stmt.span),
                };
                let ty = self.resolve_local_tail_type_with_expectation(
                    ty,
                    expectation,
                    stmt.span,
                );
                let ty = if expected.is_some_and(|ty| *ty == Type::Unit || ty.is_result_unit())
                    && self.reject_bool_statement(source, &ty, stmt.span)
                {
                    Type::Unit
                } else {
                    ty
                };
                self.record_expr_type(stmt.span, ty.clone());
                match expectation {
                    Some(super::types::TypeExpectation::Required(expected))
                        if self.lookup_value_binding_for_tail(name, id).binding().is_some_and(super::Binding::names_static_import) =>
                        self.materialize_static_contract_value(arena, stmt.span, expected.result_ok().unwrap_or(expected), &ty).unwrap_or(ty),
                    _ => ty,
                }
            }
            ArenaStmtKind::Command(command_id) => {
                let command_stmt = arena.arena.command_stmt(command_id);
                if self.boundary.in_pure {
                    self.error_with_note(
                        stmt.span,
                        "commands are not allowed in pure functions",
                        DiagnosticCode::CheckPureCommand,
                        super::command::PURE_COMMAND_NOTE,
                    );
                }
                let ty = self.check_command_arena(arena, source, &command_stmt.command, stmt.span);
                let propagates = command_stmt.propagate
                    || command_ty_auto_propagates(&ty)
                    || command_stmt_asserts_success_arena(arena, &command_stmt.command);
                if propagates {
                    self.propagating_statements.insert(stmt.span);
                } else {
                    self.propagating_statements.remove(&stmt.span);
                }
                if let crate::syntax::arena::ArenaCommand::Run(run) = command_stmt.command
                    && super::command::run_capture_result_type_arena(arena, run).is_some()
                {
                    return ty;
                }
                if command_stmt_asserts_success_arena(arena, &command_stmt.command) {
                    self.record_statement_error(
                        &Type::Result(Box::new(Type::Unit), Box::new(Type::ProcessError)),
                        stmt.span,
                    );
                    return Type::Unit;
                }
                if command_stmt.propagate || command_ty_auto_propagates(&ty) {
                    self.check_propagation(&ty, stmt.span)
                } else {
                    ty
                }
            }
            ArenaStmtKind::If {
                branches,
                else_block,
            } => {
                if !if_stmt_may_produce_value(arena, id) {
                    return self.check_valueless_tail_if_arena(arena, source, id);
                }
                let deferred_before = self.local_inference.deferred_optional_assignments;
                let output_parent = self.constraint_scope();
                let output_condition = (purpose == super::stmt::TailCheckingPurpose::Value && arena.arena.if_branches(branches).len() == 1).then(|| arena.arena.if_branches(branches)[0].condition)
                    .and_then(|condition| self.guard_output_condition_arena(arena, condition).map(|polarity| (condition, polarity)));
                let mut output_branch = None;
                let infer_branches = self.inferred_returns.is_some() && expectation.is_none();
                let mut inferred = None;
                let mut inferred_from_empty_list = true;
                let mut previous_failure = Vec::new();
                for branch in arena.arena.if_branches(branches) {
                    self.push_scope();
                    self.apply_narrowings(&previous_failure);
                    let narrowings = self.check_condition_arena(
                        arena,
                        source,
                        branch.condition,
                        DiagnosticCode::CheckIfCondition,
                    );
                    self.push_scope();
                    self.apply_narrowings(&narrowings.when_true);
                    self.bind_pattern_condition_arena(arena, source, branch.condition);
                    let branch_expectation = if infer_branches {
                        None
                    } else {
                        super::types::next_branch_expectation(expectation, inferred.as_ref())
                    };
                    let diagnostics_before = self.diagnostics.len();
                    let actual = self.check_tail_block_for_purpose_arena(
                        arena,
                        source,
                        branch.block,
                        branch_expectation,
                        purpose,
                    );
                    if output_condition.is_some() { output_branch = Some((self.constraint_scope(), actual.clone())); }
                    let empty_list = tail_block_list_literal_is_empty(arena, branch.block)
                        == Some(true)
                        && actual == Type::List(Box::new(Type::Unknown))
                        && self.diagnostics.len() == diagnostics_before;
                    self.pop_scope();
                    if !infer_branches {
                        self.check_unit_branch_completion(
                            arena,
                            branch.block,
                            branch_expectation
                                .map(super::types::TypeExpectation::context)
                                .cloned(),
                            &actual,
                        );
                    }
                    if actual != Type::Unknown {
                        let merged = if self.diagnostics.len() == diagnostics_before
                            && !infer_branches
                        {
                            inferred.as_ref().and_then(|previous| {
                                if inferred_from_empty_list
                                    && tail_block_list_literal_is_empty(arena, branch.block).is_some()
                                    && matches!(actual, Type::List(_))
                                {
                                    self.merge_list_item(previous, &actual, stmt.span)
                                } else {
                                    self.merge_checked_branches(
                                        branch_expectation,
                                        previous,
                                        &actual,
                                        stmt.span,
                                    )
                                }
                            })
                        } else {
                            None
                        };
                        inferred = Some(if infer_branches {
                            inferred.map_or(actual.clone(), |previous| {
                                self.unify_inferred_returns(previous, actual, stmt.span, purpose == TailCheckingPurpose::ProcCompletion)
                            })
                        } else if let Some(merged) = merged {
                            merged
                        } else {
                            if self.diagnostics.len() == diagnostics_before {
                                self.expect_unmerged_tail_branch(expectation, inferred.as_ref(), &actual, stmt.span);
                            }
                            inferred.unwrap_or(actual)
                        });
                    }
                    inferred_from_empty_list &= empty_list;
                    previous_failure.extend(narrowings.when_false);
                    self.pop_scope();
                }
                if let Some(block) = else_block {
                    self.push_scope();
                    self.apply_narrowings(&previous_failure);
                    let else_expectation = if infer_branches {
                        None
                    } else {
                        super::types::next_branch_expectation(expectation, inferred.as_ref())
                    };
                    let diagnostics_before = self.diagnostics.len();
                    let actual = self.check_tail_block_for_purpose_arena(
                        arena,
                        source,
                        block,
                        else_expectation,
                        purpose,
                    );
                    self.check_required_block_exit(arena, block);
                    let output_else = self.constraint_scope();
                    self.pop_scope();
                    if let (Some((condition, nonnull_when)), Some((branch_scope, branch_type))) = (output_condition, output_branch.as_ref()) {
                        let (live_scope, present, absent) = if nonnull_when { (*branch_scope, branch_type.clone(), actual.clone()) } else { (output_else, actual.clone(), branch_type.clone()) };
                        if let crate::sema::constraints::CallableApplicationScope::Guard(guard) = live_scope
                            && present != Type::Unknown && absent != Type::Unknown
                && (expectation.is_none() || self.type_constraints.resolve(&present).is_ok_and(|present| present.contains_inference()))
                        {
                            match self.type_constraints.register_guard_output(guard, output_parent, arena.arena.expr_span(condition), crate::sema::guarded_requirements::GuardOutputSite::Statement(stmt.span), present, absent, nonnull_when, self.callable_solver_level()) {
                                Ok(Some(outward)) => {
                                    if let Some(expectation) = expectation { self.expect_type(expectation.context(), &outward, stmt.span); }
                                    return outward;
                                }
                                Ok(None) => {},
                                Err(error) => {
                                    self.error(stmt.span, &format!("guarded output relationship is invalid: {error:?}"), DiagnosticCode::CheckLocalInference);
                                    return Type::Invalid;
                                }
                            }
                        }
                    }
                    if !infer_branches {
                        self.check_unit_branch_completion(
                            arena,
                            block,
                            else_expectation
                                .map(super::types::TypeExpectation::context)
                                .cloned(),
                            &actual,
                        );
                    }
                    if actual != Type::Unknown {
                        let merged = if self.diagnostics.len() == diagnostics_before
                            && !infer_branches
                        {
                            inferred.as_ref().and_then(|previous| {
                                if inferred_from_empty_list
                                    && tail_block_list_literal_is_empty(arena, block).is_some()
                                    && matches!(actual, Type::List(_))
                                {
                                    self.merge_list_item(previous, &actual, stmt.span)
                                } else {
                                    self.merge_checked_branches(
                                        else_expectation,
                                        previous,
                                        &actual,
                                        stmt.span,
                                    )
                                }
                            })
                        } else {
                            None
                        };
                        inferred = Some(if infer_branches {
                            inferred.map_or(actual.clone(), |previous| {
                                self.unify_inferred_returns(previous, actual, stmt.span, purpose == TailCheckingPurpose::ProcCompletion)
                            })
                        } else if let Some(merged) = merged {
                            merged
                        } else {
                            if self.diagnostics.len() == diagnostics_before {
                                self.expect_unmerged_tail_branch(expectation, inferred.as_ref(), &actual, stmt.span);
                            }
                            inferred.unwrap_or(actual)
                        });
                    }
                } else {
                    self.error(
                        stmt.span,
                        "value-producing if requires an else branch",
                        DiagnosticCode::CheckIfValueElse,
                    );
                }
                self.finish_branch_type(expectation, inferred, deferred_before)
            }
            ArenaStmtKind::Match { value, arms } => {
                self.check_tail_match_arena(arena, source, value, arms, expectation, purpose)
            }
            ArenaStmtKind::Return(_)
            | ArenaStmtKind::Break { .. }
            | ArenaStmtKind::Continue
            | ArenaStmtKind::Exit(_) => {
                self.check_stmt_arena(arena, source, id);
                Type::Unknown
            }
            ArenaStmtKind::Use(_) | ArenaStmtKind::Export(_) | ArenaStmtKind::TypeDef(_)
            | ArenaStmtKind::ErrorDef(_) | ArenaStmtKind::Const { .. }
            | ArenaStmtKind::Let { .. } | ArenaStmtKind::Var { .. }
            | ArenaStmtKind::Assign { .. } | ArenaStmtKind::ProcDef(_)
            | ArenaStmtKind::CliMain(_) | ArenaStmtKind::PureDef(_)
            | ArenaStmtKind::StreamDef(_) | ArenaStmtKind::SignalHook(_)
            | ArenaStmtKind::Yield(_) | ArenaStmtKind::YieldDelegate(_)
            | ArenaStmtKind::Defer(..) | ArenaStmtKind::While { .. }
            | ArenaStmtKind::For { .. }
            | ArenaStmtKind::Loop { .. } | ArenaStmtKind::Guard { .. }
            | ArenaStmtKind::Sugar { .. } => {
                self.check_stmt_arena(arena, source, id);
                // Reached only where the tail is read as a value.
                self.discardable_bindings.remove(&stmt.span);
                Type::Unit
            }
        }
    }

    /// Checks a tail `if` none of whose branches ends in a value. It runs as
    /// a statement; the block it ends has no value when every path through
    /// the `if` leaves, and completes with Unit otherwise.
    fn check_valueless_tail_if_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        id: StmtId,
    ) -> Type {
        self.statement_positions.insert(
            arena.arena.stmt_span(id),
            super::StatementPosition::Statement,
        );
        self.check_stmt_arena(arena, source, id);
        if self.stmt_definitely_exits_arena(arena, id) {
            Type::Unknown
        } else {
            Type::Unit
        }
    }

    fn check_tail_match_arena(
        &mut self,
        arena: &ArenaProgram,
        source: &str,
        value: ExprId,
        arms: ArenaRange,
        expectation: Option<super::types::TypeExpectation<'_>>,
        purpose: TailCheckingPurpose,
    ) -> Type {
        let value_ty = self.check_expr_arena(arena, source, value, None);
        let arm_list = arena.arena.match_arms(arms);
        let last_arm_pattern = arm_list.last().map(|arm| arena.arena.span(arena.arena.pattern(arm.pattern).span));
        let value_ty = self.constrain_error_match_subject(
            arena, &value_ty, arm_list.iter().map(|arm| arm.pattern), arena.arena.expr_span(value),
        );
        let infer_branches = self.inferred_returns.is_some() && expectation.is_none();
        let deferred_before = self.local_inference.deferred_optional_assignments;
        let mut inferred: Option<Type> = None;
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
            if let Some(value) = Self::single_error_handler_value_arena(arena, arm.block) {
                self.warn_flattened_error_handler_arena(arena, value, arm.pattern, &value_ty);
            }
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
            let arm_expectation = if infer_branches { None } else { super::types::next_branch_expectation(expectation, inferred.as_ref()) };
            let diagnostics_before = self.diagnostics.len();
            let arm_ty = self.check_tail_block_for_purpose_arena(arena, source, arm.block, arm_expectation, purpose);
            let empty_list = tail_block_list_literal_is_empty(arena, arm.block) == Some(true)
                && arm_ty == Type::List(Box::new(Type::Unknown))
                && self.diagnostics.len() == diagnostics_before;
            if !infer_branches {
                self.check_unit_branch_completion(arena, arm.block, arm_expectation.map(super::types::TypeExpectation::context).cloned(), &arm_ty);
            }
            if arm_ty != Type::Unknown {
                let merged = if !infer_branches && self.diagnostics.len() == diagnostics_before {
                    inferred.as_ref().and_then(|previous| {
                        if inferred_from_empty_list
                            && tail_block_list_literal_is_empty(arena, arm.block).is_some()
                            && matches!(arm_ty, Type::List(_))
                        {
                            self.merge_list_item(previous, &arm_ty, arena.arena.span(arena.arena.block(arm.block).span))
                        } else {
                            self.merge_checked_branches(arm_expectation, previous, &arm_ty, arena.arena.span(arena.arena.block(arm.block).span))
                        }
                    })
                } else { None };
                if !infer_branches && merged.is_none() && self.diagnostics.len() == diagnostics_before {
                    self.expect_unmerged_tail_branch(expectation, inferred.as_ref(), &arm_ty, arena.arena.span(arm.span));
                }
                inferred = Some(if infer_branches {
                    inferred.map_or(arm_ty.clone(), |previous| self.unify_inferred_returns(previous, arm_ty, arena.arena.span(arm.span), purpose == TailCheckingPurpose::ProcCompletion))
                } else { merged.or(inferred).unwrap_or(arm_ty) });
            }
            inferred_from_empty_list &= empty_list;
            if self.stream_block_may_complete(arena, arm.block) { stream_reaching.push(self.stream_mutable_state()); }
            self.pop_scope();
        }
        let value_ty = self.resolve_pattern_subject_type(&value_ty, arena.arena.expr_span(value));
        let match_is_exhaustive = match_is_exhaustive_arena(arena, &value_ty, arm_list, &self.exhaustiveness_facts());
        let all_arms_return = match_is_exhaustive
            && arm_list
                .iter()
                .all(|arm| self.block_never_falls_through_checked_arena(arena, arm.block));
        let value_span = arena.arena.expr_span(value);
        self.check_list_match_coverage_arena(
            arena,
            &value_ty,
            arm_list
                .iter()
                .map(|arm| (arm.pattern, arena.arena.span(arm.span), arm.guard.is_some())),
            value_span,
        );
        if !match_is_exhaustive { stream_reaching.push(stream_failure); }
        self.restore_stream_mutable_state(&initial_stream_state);
        self.join_stream_mutable_states(&stream_reaching);
        if !match_is_exhaustive_arena(arena, &value_ty, arm_list, &self.exhaustiveness_facts())
            && !self.match_scrutinee_definitely_exits_arena(arena, value)
        {
            let unguarded = arm_list
                .iter()
                .filter(|arm| arm.guard.is_none())
                .map(|arm| (arm.pattern, arena.arena.span(arm.span)))
                .collect::<Vec<_>>();
            let completes_without_value = purpose == TailCheckingPurpose::ProcCompletion
                && expectation.is_none()
                && inferred.as_ref().is_none_or(|ty| matches!(ty, Type::Unit | Type::Unknown));
            if completes_without_value {
                self.check_tag_exhaustiveness_arena(arena, &value_ty, unguarded, value_span);
            } else {
                self.report_value_match_not_exhaustive(arena, &value_ty, &unguarded, value_span);
            }
        }
        if all_arms_return {
            Type::Unknown
        } else {
            self.finish_branch_type(expectation, inferred, deferred_before)
        }
    }

    /// Whether a match scrutinee can only exit, never produce a value.
    ///
    /// Flow analysis types an always-exiting block as `Unknown`; without this,
    /// a value match on such a scrutinee would be reported as non-exhaustive
    /// even though no value ever reaches it.
    pub(super) fn match_scrutinee_definitely_exits_arena(
        &self,
        arena: &ArenaProgram,
        value: ExprId,
    ) -> bool {
        if self.expr_definitely_exits_arena(arena, value) {
            return true;
        }
        match &arena.arena.expr_kind(value) {
            ArenaExprKind::ErrorContext { block, .. }
            | ArenaExprKind::ContextScope { block, .. }
            | ArenaExprKind::TempDirScope { block, .. }
            | ArenaExprKind::ResourceScope { block, .. } => {
                self.block_definitely_exits_arena(arena, *block)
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
            | ArenaExprKind::Ident(_)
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
            | ArenaExprKind::Try(_)
            | ArenaExprKind::Capture(_)
            | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
            | ArenaExprKind::Convert { .. }
            | ArenaExprKind::Collect { .. }
            | ArenaExprKind::Loop { .. }
            | ArenaExprKind::Retry { .. }
            | ArenaExprKind::ValueBlock(_) => false,
        }
    }
}

#[allow(dead_code)]
fn contextual_empty_map_initializer_arena(
    arena: &ArenaProgram,
    initializer: ArenaExprOrRun,
    expected: &Type,
    actual: &Type,
) -> bool {
    if !matches!(
        (expected, actual),
        (Type::Map(_, _), Type::Map(_, item)) if matches!(item.as_ref(), Type::Any)
    ) {
        return false;
    }
    let ArenaExprOrRun::Expr(expr_id) = initializer else {
        return false;
    };
    let ArenaExprKind::Call { callee, args } = arena.arena.expr_kind(expr_id) else {
        return false;
    };
    if !args.is_empty() {
        return false;
    }
    let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee) else {
        return false;
    };
    matches!(arena.arena.expr_kind(base), ArenaExprKind::Ident(module) if module == "map")
        && name == "empty"
}

#[allow(dead_code)]
fn should_record_binding_annotation_arena(
    arena: &ArenaProgram,
    target: BindingTargetId,
    ty: &Type,
    exported: bool,
) -> bool {
    let simple_name = match &arena.arena.binding_target(target).kind {
        ArenaBindingTargetKind::Name(name) => Some(*name),
        ArenaBindingTargetKind::Record { .. } => None,
    };
    let Some(name) = simple_name else {
        return false;
    };
    if name == "_"
        || matches!(ty, Type::Unit)
        || (!ty.contains_inference() && ty.annotation_source().is_none())
    {
        return false;
    }
    exported || ty.contains_inference() || annotation_type_is_nontrivial(ty)
}

// Explicit Result tails consume the complete annotation through branch and
// block boundaries. Their Unit success payload still leaves the Result as data.
pub(super) fn tail_expr_uses_result_context_arena(arena: &ArenaProgram, expr: ExprId) -> bool {
    match arena.arena.expr_kind(expr) {
        ArenaExprKind::Capture(_)
        | ArenaExprKind::ContextScope { .. }
        | ArenaExprKind::TempDirScope { .. }
        | ArenaExprKind::ResourceScope { .. } => true,
        ArenaExprKind::Call { callee, .. } => matches!(arena.arena.expr_kind(callee),
            ArenaExprKind::Ident(name) if name == "Ok" || name == "Err"),
        ArenaExprKind::ValueBlock(block) | ArenaExprKind::ErrorContext { block, .. } => arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .last()
            .is_some_and(|tail| tail_stmt_uses_result_context_arena(arena, tail)),
        ArenaExprKind::Match { arms, .. } => arena
            .arena
            .match_expr_arms(arms)
            .iter()
            .any(|arm| tail_expr_uses_result_context_arena(arena, arm.value)),
        ArenaExprKind::If {
            branches,
            else_value,
        } => {
            tail_expr_uses_result_context_arena(arena, else_value)
                || arena
                    .arena
                    .if_expr_branches(branches)
                    .iter()
                    .any(|branch| tail_expr_uses_result_context_arena(arena, branch.value))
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
        | ArenaExprKind::Ident(_)
        | ArenaExprKind::Item
        | ArenaExprKind::List(_)
        | ArenaExprKind::ListComp { .. }
        | ArenaExprKind::MapComp { .. }
        | ArenaExprKind::Record(_)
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
        | ArenaExprKind::Try(_)
        | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { .. }
        | ArenaExprKind::Convert { .. }
        | ArenaExprKind::Collect { .. }
        | ArenaExprKind::Loop { .. }
        | ArenaExprKind::Retry { .. } => false,
    }
}

fn tail_stmt_uses_result_context_arena(arena: &ArenaProgram, stmt: StmtId) -> bool {
    let block_uses_result = |block| {
        arena
            .arena
            .stmt_ids(arena.arena.block(block).statements)
            .last()
            .is_some_and(|tail| tail_stmt_uses_result_context_arena(arena, tail))
    };
    match arena.arena.stmt_kind(stmt) {
        ArenaStmtKind::Sugar { expansion, .. } => {
            tail_stmt_uses_result_context_arena(arena, expansion)
        }
        ArenaStmtKind::Expr(expr) => tail_expr_uses_result_context_arena(arena, expr),
        ArenaStmtKind::Match { arms, .. } => arena
            .arena
            .match_arms(arms)
            .iter()
            .any(|arm| block_uses_result(arm.block)),
        ArenaStmtKind::If {
            branches,
            else_block,
        } => {
            else_block.is_some_and(block_uses_result)
                || arena
                    .arena
                    .if_branches(branches)
                    .iter()
                    .any(|branch| block_uses_result(branch.block))
        }
        _ => false,
    }
}

fn tail_expr_context_arena(
    arena: &ArenaProgram,
    expr_id: ExprId,
    expected: Option<&Type>,
) -> Option<Type> {
    let expected = expected?;
    let explicit_result = tail_expr_uses_result_context_arena(arena, expr_id);
    Some(if explicit_result {
        expected.clone()
    } else {
        expected.result_ok().unwrap_or(expected).clone()
    })
}

/// `assert ` is inserted before the statement. An unbraced match arm ends at a
/// comma, which `assert` would read as its message separator, so such an arm
/// becomes a braced block.
fn bool_statement_assert_fix(source: &str, statement: Span) -> Option<FixHint> {
    let text = source.get(statement.range())?.trim_end();
    let Some(content) = text.strip_suffix(',') else {
        // Statement-start grouping is not needed after `assert`.
        if let Some(inner) = whole_paren_group(text) {
            return Some(FixHint::replacement(
                Span::new(
                    statement.source_id,
                    statement.start(),
                    statement.start() + text.len(),
                ),
                "insert `assert`",
                format!("assert {inner}"),
            ));
        }
        return Some(FixHint::replacement(
            Span::at(statement.source_id, statement.start()),
            "insert `assert`",
            "assert ",
        ));
    };
    let content = content.trim_end();
    if content.contains('#') {
        return None;
    }
    Some(FixHint::replacement(
        Span::new(
            statement.source_id,
            statement.start(),
            statement.start() + content.len(),
        ),
        "insert `assert` in a braced match arm",
        format!("{{ assert {content} }}"),
    ))
}

/// The contents of `text` when one pair of parentheses encloses all of it.
fn whole_paren_group(text: &str) -> Option<&str> {
    let tokens = crate::syntax::lexer::lex_spellings(text);
    if tokens.first()?.0 != crate::syntax::token::TokenTag::LParen
        || tokens.last()?.0 != crate::syntax::token::TokenTag::RParen
    {
        return None;
    }
    let mut depth = 0usize;
    for (index, (tag, _)) in tokens.iter().enumerate() {
        match tag {
            crate::syntax::token::TokenTag::LParen => depth += 1,
            crate::syntax::token::TokenTag::RParen => {
                depth -= 1;
                if depth == 0 && index + 1 != tokens.len() {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(text[1..text.len() - 1].trim())
}

fn statement_tail_needs_value_context_arena(arena: &ArenaProgram, expr: ExprId) -> bool {
    match arena.arena.expr_kind(expr) {
        ArenaExprKind::ValueBlock(_)
        | ArenaExprKind::ErrorContext { .. }
        | ArenaExprKind::Require { schema: None, .. } => true,
        ArenaExprKind::Try(inner) => statement_tail_needs_value_context_arena(arena, inner),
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
        | ArenaExprKind::Ident(_)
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
        | ArenaExprKind::CodecSchema { .. } | ArenaExprKind::JsonSchema(_) | ArenaExprKind::Require { schema: Some(_), .. }
        | ArenaExprKind::Convert { .. }
        | ArenaExprKind::Collect { .. }
        | ArenaExprKind::Loop { .. }
        | ArenaExprKind::Retry { .. }
        | ArenaExprKind::ContextScope { .. }
        | ArenaExprKind::TempDirScope { .. }
        | ArenaExprKind::ResourceScope { .. } => false,
    }
}

fn record_target_requires_schema_check(
    arena: &ArenaProgram,
    target: BindingTargetId,
    ty: &Type,
) -> bool {
    match arena.arena.binding_target(target).kind {
        ArenaBindingTargetKind::Name(_) => false,
        ArenaBindingTargetKind::Record { fields, .. } => match ty {
            Type::Any => true,
            Type::Record(schema) => arena.arena.destructure_fields(fields).iter().any(|field| {
                schema
                    .get(&field.name)
                    .is_some_and(|ty| record_target_requires_schema_check(arena, field.target, ty))
            }),
            _ => false,
        },
    }
}

pub(super) struct CopyUpdateMistake {
    message: String,
    repair: String,
}

/// Collections are values, so `.push`, `.set`, and `.remove` return an updated
/// copy and leave the receiver unchanged. A discarded call of one of them is
/// almost always a mutation written in another language's style.
fn copy_update_mistake(
    arena: &ArenaProgram,
    expr_id: ExprId,
    ty: &Type,
) -> Option<CopyUpdateMistake> {
    let ArenaExprKind::Call { callee, .. } = arena.arena.expr_kind(expr_id) else {
        return None;
    };
    let ArenaExprKind::Field { base, name } = arena.arena.expr_kind(callee) else {
        return None;
    };
    let name = name.as_str();
    let name: &str = name.as_ref();
    let ArenaExprKind::Ident(receiver) = arena.arena.expr_kind(base) else {
        return None;
    };
    let collection = match ty {
        Type::List(_) => "list",
        Type::Map(_, _) => "map",
        _ => return None,
    };
    let repair = match (collection, name) {
        ("list", "push") => format!("append in place with `{receiver} += [value]` on a `var`"),
        ("list", "extend") => format!("append in place with `{receiver} += other` on a `var`"),
        ("map", "push" | "set" | "remove") => {
            format!("assign the result back with `{receiver} = {receiver}.{name}(...)` on a `var`")
        }
        _ => return None,
    };
    Some(CopyUpdateMistake {
        message: format!(
            "`.{name}` returns a new {collection} and leaves `{receiver}` unchanged; this statement discards it"
        ),
        repair,
    })
}

#[cfg(test)]
mod pipeline_flow_complexity_tests {
    use super::{FlowFacts, StreamCardinalityCache, block_control_flow};
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaStmtKind;
    use crate::syntax::parser::Parser;

    // The native checker fixture observes diagnostics, but it cannot bound the
    // expression visits required to analyze nested Zip sources.
    #[test]
    fn nested_zip_flow_visits_grow_linearly() {
        let depth = 16;
        let mut nested = "[1]".to_owned();
        for _ in 0..depth {
            nested = format!("[1] |> zip({nested})");
        }
        let source = format!("pure choose() -> Int {{ let ignored = {nested} }}\n");
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let body = parsed
            .arena
            .arena
            .stmt_ids(parsed.arena.statements)
            .find_map(|stmt| match parsed.arena.arena.stmt_kind(stmt) {
                ArenaStmtKind::PureDef(definition) => {
                    Some(parsed.arena.arena.function_def(definition).body)
                }
                _ => None,
            })
            .expect("pure function body");
        let cache = StreamCardinalityCache::default();
        let flow = block_control_flow(
            &parsed.arena,
            body,
            &FlowFacts {
                cardinality_cache: Some(&cache),
                ..FlowFacts::AST_ONLY
            },
        );
        assert!(flow.completes, "{flow:?}");
        let flow_visits = cache.flow_visits.get();
        assert!(
            flow_visits <= depth * 24 + 32,
            "{flow_visits} expression-flow visits at nested Zip depth {depth}"
        );
    }
}

#[cfg(test)]
mod assignment_binding_identity_tests {
    use super::{Checker, Type};
    use crate::diagnostic::DiagnosticCode;
    use crate::sema::check::{CheckOptions, ResolvedBindings};
    use crate::source::SourceId;
    use crate::symbol::Name;
    use crate::syntax::arena::{ArenaExprOrRun, ArenaStmtKind};
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    fn checker(program: &crate::syntax::arena::ArenaProgram) -> Checker {
        let mut checker = Checker::new(CheckOptions::default());
        checker.resolved_bindings = Arc::new(ResolvedBindings::collect(program));
        checker
    }

    #[test]
    fn assignment_uses_site_identity_for_projection_mutation() {
        let source = "var target = {field: 1}\nlet decoy = 1\ntarget.field = 2\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        assert_eq!(statements.len(), 3);

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);

            let target_name = Name::intern("target");
            let decoy_name = Name::intern("decoy");
            let target = checker.current_scope().get(&target_name).unwrap().clone();
            let decoy = checker.current_scope().get(&decoy_name).unwrap().clone();
            assert_ne!(target.id, decoy.id);
            assert!(!target.proof.same_binding(&decoy.proof));
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy.clone());

            checker.check_stmt_arena(program, source, statements[2]);

            assert!(!checker
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckAssignLet)));
            assert_ne!(checker.scopes[0][&target_name].proof, target.proof);
            assert_eq!(checker.current_scope()[&target_name].proof, decoy.proof);
        });
    }

    #[test]
    fn assignment_context_and_latent_updates_follow_site_identity() {
        let source = "var target = spawn run true\nlet decoy = 1\ntarget = spawn run true\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        assert_eq!(statements.len(), 3);

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            for &statement in &statements[..2] {
                checker.check_stmt_arena(program, source, statement);
            }

            let target_name = Name::intern("target");
            checker.scopes[0].get_mut(&target_name).unwrap().ty =
                Type::Stream(Box::new(Type::Int));
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            assert_ne!(checker.scopes[0][&target_name].id, decoy.id);
            let assignment = program.arena.stmt(statements[2]);
            let ArenaStmtKind::Assign {
                value: ArenaExprOrRun::Expr(expression),
                ..
            } = assignment.kind
            else {
                panic!("expected expression assignment");
            };
            checker
                .latent_stream_error_spans
                .insert(program.arena.expr_span(expression));
            checker.boundary.context_scope_depths.push(1);
            checker.push_scope();
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy.clone());
            let selected = checker
                .lookup_value_binding(target_name, assignment.span)
                .unwrap()
                .clone();
            assert!(matches!(selected.ty.unvalidated(), Type::Stream(_)));
            assert!(checker.expression_may_have_latent_stream_error(program, expression));
            assert_eq!(checker.binding_scope(target_name, &selected), Some(0));

            checker.check_stmt_arena(program, source, statements[2]);

            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(DiagnosticCode::CheckContextScopeEscape)
            }), "{:?}", checker.diagnostics);
            assert!(checker.scopes[0][&target_name].latent_stream_error);
            assert!(!checker.current_scope()[&target_name].latent_stream_error);
        });
    }

    #[test]
    fn assignment_keeps_nearest_matching_binding_as_scope_owner() {
        let source = "var target = spawn run true\nlet decoy = 1\ntarget = spawn run true\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        assert_eq!(statements.len(), 3);

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            for &statement in &statements[..2] {
                checker.check_stmt_arena(program, source, statement);
            }

            let target_name = Name::intern("target");
            checker.scopes[0].get_mut(&target_name).unwrap().ty =
                Type::Stream(Box::new(Type::Int));
            let active = checker.current_scope()[&target_name].clone();
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            assert_ne!(active.id, decoy.id);
            let assignment = program.arena.stmt(statements[2]);
            let ArenaStmtKind::Assign {
                value: ArenaExprOrRun::Expr(expression),
                ..
            } = assignment.kind
            else {
                panic!("expected expression assignment");
            };
            checker
                .latent_stream_error_spans
                .insert(program.arena.expr_span(expression));
            checker.boundary.context_scope_depths.push(1);
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, active);
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy);
            let selected = checker
                .lookup_value_binding(target_name, assignment.span)
                .unwrap()
                .clone();
            assert!(matches!(selected.ty.unvalidated(), Type::Stream(_)));
            assert!(checker.expression_may_have_latent_stream_error(program, expression));
            assert_eq!(checker.binding_scope(target_name, &selected), Some(1));

            checker.check_stmt_arena(program, source, statements[2]);

            assert!(!checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(DiagnosticCode::CheckContextScopeEscape)
            }));
            assert!(!checker.scopes[0][&target_name].latent_stream_error);
            assert!(checker.scopes[1][&target_name].latent_stream_error);
            assert!(!checker.scopes[2][&target_name].latent_stream_error);
        });
    }
}

#[cfg(test)]
mod reader_binding_identity_tests {
    use super::{Checker, Type};
    use crate::sema::check::{CheckOptions, ResolvedBindings};
    use crate::source::SourceId;
    use crate::symbol::Name;
    use crate::syntax::arena::{ArenaExprKind, ArenaExprOrRun, ArenaStmtKind};
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    fn checker(program: &crate::syntax::arena::ArenaProgram) -> Checker {
        let mut checker = Checker::new(CheckOptions::default());
        checker.resolved_bindings = Arc::new(ResolvedBindings::collect(program));
        checker
    }

    fn function_declaration_id() -> super::super::FunctionDeclarationId {
        super::super::FunctionDeclarationId::new(super::super::EffectDeclarationId {
            namespace: None,
            body: crate::source::Span::new(SourceId::new(0), 0, 0),
        })
    }

    fn initializer_expr(
        program: &crate::syntax::arena::ArenaProgram,
        statement: crate::syntax::arena::StmtId,
    ) -> crate::syntax::arena::ExprId {
        let ArenaStmtKind::Let {
            initializer: ArenaExprOrRun::Expr(expression),
            ..
        } = program.arena.stmt_kind(statement)
        else {
            panic!("expected let initializer expression");
        };
        expression
    }

    #[test]
    fn proof_subject_reads_the_expression_binding_identity() {
        let source = "let subject = {field: 1}\nlet decoy = {field: \"wrong\"}\nlet result = subject.field\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let subject_name = Name::intern("subject");
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            checker.push_scope();
            checker.current_scope_mut().insert(subject_name, decoy);

            let field = initializer_expr(program, statements[2]);
            let (name, path, ty, _) = checker.proof_subject_arena(program, field).unwrap();

            assert_eq!(name, subject_name);
            assert_eq!(path, vec![Name::intern("field")]);
            assert_eq!(ty, Type::Int);
        });
    }

    #[test]
    fn symbolic_guard_reads_do_not_narrow_another_binding_with_the_same_type() {
        let source = "var left = 0\nvar right = 0\nlet present = left != null\nlet narrowed = left\nlet unchanged = right\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            for statement in &statements[..2] { checker.check_stmt_arena(program, source, *statement); }
            let origin = program.arena.stmt_span(statements[0]);
            let shared = checker.type_constraints.fresh(origin);
            for name in [Name::intern("left"), Name::intern("right")] { checker.current_scope_mut().get_mut(&name).unwrap().ty = shared.clone(); }
            let facts = checker.infer_condition_narrowings_arena(program, initializer_expr(program, statements[2]));
            checker.push_scope();
            checker.apply_narrowings(&facts.when_true);
            let left = checker.check_expr_arena(program, source, initializer_expr(program, statements[3]), None);
            let right = checker.check_expr_arena(program, source, initializer_expr(program, statements[4]), None);
            checker.type_constraints.constrain_context(&shared, &Type::Optional(Box::new(Type::Str)), origin).unwrap();
            checker.type_constraints.solve_wrapper_operations().unwrap();
            assert_eq!(checker.type_constraints.resolve(&left).unwrap(), Type::Str);
            assert_eq!(checker.type_constraints.resolve(&right).unwrap(), Type::Optional(Box::new(Type::Str)));
            assert!(checker.require_value_conversion(&left, crate::sema::schemes::ValueConversion::Display, origin));
            assert!(!checker.require_value_conversion(&right, crate::sema::schemes::ValueConversion::Display, origin));
        });
    }

    #[test]
    fn symbolic_null_guards_retain_source_identity_without_choosing_a_payload() {
        let source = "var subject = 0\nlet present = subject != null\nlet absent = subject == null\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            let name = Name::intern("subject");
            let condition = initializer_expr(program, statements[1]);
            let unresolved = checker.type_constraints.fresh(program.arena.expr_span(condition));
            checker.current_scope_mut().get_mut(&name).unwrap().ty = unresolved.clone();
            let facts = checker.infer_condition_narrowings_arena(program, condition);
            assert_eq!(facts.when_true.len(), 1);
            assert!(facts.when_false.is_empty());
            let Type::Inference(variable) = unresolved else { unreachable!() };
            assert_eq!(facts.when_true[0].refinement, crate::sema::check::proof::Refinement::NonNull { source: variable, subject: program.arena.expr_span(condition), comparison: program.arena.expr_span(condition) });
            let absent = checker.infer_condition_narrowings_arena(program, initializer_expr(program, statements[2]));
            assert!(absent.when_true.is_empty());
            assert_eq!(absent.when_false, facts.when_true);
            assert!(checker.current_scope()[&name].proof.accepts(&facts.when_true[0]));
            checker.apply_narrowings(&facts.when_true);
            assert_ne!(checker.current_scope()[&name].ty, unresolved);
            assert_eq!(checker.type_constraints.resolve(&unresolved).unwrap(), unresolved);
            checker.current_scope_mut().get_mut(&name).unwrap().proof.mutate(&[]);
            assert!(!checker.current_scope()[&name].proof.accepts(&facts.when_true[0]));
            for erased in [Type::Any, Type::Unknown, Type::Invalid, Type::Null] {
                checker.current_scope_mut().get_mut(&name).unwrap().ty = erased;
                let facts = checker.infer_condition_narrowings_arena(program, condition);
                assert!(facts.when_true.is_empty() && facts.when_false.is_empty());
            }
        });
    }

    #[test]
    fn callable_selection_reads_the_expression_binding_identity() {
        let source = "let target = 1\nlet decoy = 2\nlet result = target()\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let target_name = Name::intern("target");
            checker.current_scope_mut().get_mut(&target_name).unwrap().ty = Type::Callable(
                crate::sema::types::Composite::new(crate::sema::types::TypedCallable {
                    kind: crate::sema::types::CallableKind::Pure,
                    sig: crate::sema::types::CallableType {
                        params: Vec::new(),
                        return_ty: Box::new(Type::Int),
                        effects: crate::sema::types::CallableEffects::finite([]),
                    },
                }),
            );
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy);

            let call = initializer_expr(program, statements[2]);
            let ArenaExprKind::Call { callee, .. } = program.arena.expr_kind(call) else {
                panic!("expected call initializer");
            };

            assert!(checker
                .typed_callable_local_callee(program, source, callee)
                .is_some());
        });
    }

    #[test]
    fn missing_expression_identity_does_not_fall_through_to_function() {
        let source = "let target = 1\nlet decoy = 2\nlet result = target\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let target_name = Name::intern("target");
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            checker.current_scope_mut().remove(&target_name);
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy);
            checker.procs.insert(target_name, function_declaration_id());

            let expression = initializer_expr(program, statements[2]);
            assert!(matches!(
                checker.lookup_value_binding_for_expr(program, expression),
                super::super::ValueBindingLookup::Missing
            ));
            let ty = checker.check_expr_arena(program, source, expression, None);

            assert_eq!(ty, Type::Unknown);
            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckUnresolvedName)
            }));
            assert!(!checker
                .selected_function_calls
                .contains_key(&program.arena.expr_span(expression)));
        });
    }

    #[test]
    fn missing_call_identity_does_not_fall_through_to_function() {
        let source = "let target = 1\nlet decoy = 2\nlet result = target()\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let target_name = Name::intern("target");
            checker.current_scope_mut().remove(&target_name);
            checker.procs.insert(target_name, function_declaration_id());

            let call = initializer_expr(program, statements[2]);
            let ty = checker.check_expr_arena(program, source, call, None);

            assert_eq!(ty, Type::Unknown);
            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckUnresolvedName)
            }));
            assert!(!checker
                .selected_function_calls
                .contains_key(&program.arena.expr_span(call)));
        });
    }

    #[test]
    fn missing_tail_identity_does_not_fall_through_to_function_command() {
        let source = "let target = 1\nlet decoy = 2\nproc sample() [] -> Int { target }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        let body = program.arena.function_defs[0].body;
        let tail = program
            .arena
            .stmt_ids(program.arena.block(body).statements)
            .next()
            .unwrap();
        assert!(matches!(
            program.arena.stmt_kind(tail),
            ArenaStmtKind::TailBareIdent(name) if name == Name::intern("target")
        ));

        program.symbol_owner().with_current(|| {
            let mut checker = checker(program);
            checker.check_stmt_arena(program, source, statements[0]);
            checker.check_stmt_arena(program, source, statements[1]);
            let target_name = Name::intern("target");
            let decoy = checker.current_scope()[&Name::intern("decoy")].clone();
            checker.current_scope_mut().remove(&target_name);
            checker.push_scope();
            checker.current_scope_mut().insert(target_name, decoy);
            checker.procs.insert(target_name, function_declaration_id());

            let expected = Type::Callable(crate::sema::types::Composite::new(crate::sema::types::TypedCallable {
                kind: crate::sema::types::CallableKind::Proc,
                sig: crate::sema::types::CallableType {
                    params: Vec::new(),
                    return_ty: Box::new(Type::Int),
                    effects: crate::sema::types::CallableEffects::finite([]),
                },
            }));
            let ty = checker.check_tail_stmt_arena(program, source, tail, Some(&expected));

            assert_eq!(ty, Type::Unknown);
            assert!(checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckUnresolvedName)
            }));
            assert!(!checker.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckProcCommandSyntax)
            }));
        });
    }
}

#[cfg(test)]
mod structural_input_tests {
    use super::Checker;
    use crate::diagnostic::{DiagnosticCode, Severity};
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    #[test]
    fn command_completions_keep_unit_and_run_returns_check_once() {
        use crate::sema::types::Type;
        for (form, success, error) in [
            ("run.text /bin/echo fixed ?", Type::Unit, Type::Error),
            ("if true { run.text /bin/echo fixed ? } else { run.text /bin/echo other ? }", Type::Unit, Type::ProcessError),
            ("match true { true => { run.text /bin/echo fixed ? }; false => { run.text /bin/echo other ? } }", Type::Unit, Type::ProcessError),
            ("return run.text /bin/echo fixed ?", Type::Str, Type::ProcessError),
            ("return (run.text /bin/echo fixed ?)", Type::Str, Type::ProcessError),
            ("return run.stream --text /bin/echo fixed ?", Type::Stream(Box::new(Type::Str)), Type::ProcessError),
            ("return (run.stream --text /bin/echo fixed ?)", Type::Stream(Box::new(Type::Str)), Type::ProcessError),
        ] {
            let source = format!("proc send(marker) {{ let _ = marker; {form} }}\nlet integer = send(7)\nlet text = send(\"row\")\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
            let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena(&parsed.arena, &source));
            assert!(checked.diagnostics.is_empty(), "{source}: {:?}", checked.diagnostics);
            assert_eq!(checked.function_body_check_entries, 1, "{form}");
            assert_eq!(work.function_body_check_entries, 1, "{form}");
            let declaration = checked.checked_declarations.functions.values().next().unwrap();
            let scheme = declaration.scheme.as_ref().unwrap();
            assert!(scheme.callable().is_quantified());
            assert!(scheme.callable().requirements().conversion_parameters.is_empty());
            if matches!(success, Type::Stream(_)) {
                let crate::syntax::arena::ArenaStmtKind::ProcDef(definition) = parsed.arena.arena.stmt_kind(parsed.arena.statement_ids().next().unwrap()) else { unreachable!() };
                let block = parsed.arena.arena.function_def(definition).body;
                let returned = parsed.arena.arena.stmt_ids(parsed.arena.arena.block(block).statements).last().unwrap();
                assert_eq!(checked.resource_transfer(crate::sema::check::ResourceTransferSite::Return(returned)), Some(true), "{form}");
                assert_eq!(checked.resource_transfer(crate::sema::check::ResourceTransferSite::BlockValue(block)), Some(false), "{form}");
            }
            assert_eq!(checked.function_return_types.get(&declaration.body), Some(&Type::Result(Box::new(success), Box::new(error))), "{form}");
        }
    }

    #[test]
    fn destructured_formals_retain_independent_nested_rows_without_body_replay() {
        let source = "pure unpack(row) { let {first: value, nested: {item: other, ..}, ..} = row; {value, other} }\nlet number = unpack({first: 7, nested: {item: false, ignored: 1}, extra: true})\nlet word = unpack({first: \"word\", nested: {item: 9}, extra: \"kept\"})\nlet integer: Int = number.value\nlet boolean: Bool = number.other\nlet text: Str = word.value\nlet nested: Int = word.other\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena(&parsed.arena, source));
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(checked.function_body_check_entries, 1);
        assert_eq!(work.function_body_check_entries, 1);
        let declaration = checked.checked_declarations.functions.values().next().unwrap();
        let scheme = declaration.scheme.as_ref().unwrap();
        let crate::sema::schemes::SchemeType::Record { fields, tail } = &scheme.params()[0].ty else { panic!("the formal retains its destructured record relationship") };
        assert!(matches!(tail, crate::sema::schemes::SchemeRowTail::Parameter(_)));
        assert_eq!(fields.len(), 2);
        assert_eq!(scheme.type_parameters().len(), 2);
    }

    #[test]
    fn destructuring_retains_closed_field_and_dynamic_rejections() {
        for (source, expected) in [
            ("pure unpack(row) { let {value} = row; value }\nlet wrong = unpack({other: 7})\n", DiagnosticCode::CheckUnknownField),
            ("pure unpack(row) { let {nested: {value}} = row; value }\nlet wrong = unpack({nested: {other: 7}})\n", DiagnosticCode::CheckTypeMismatch),
            ("let {missing} = {known: 7}\n", DiagnosticCode::CheckDestructureField),
            ("let {value: first, value: second} = {value: 7}\n", DiagnosticCode::CheckDestructureField),
            ("let {value} = 7\n", DiagnosticCode::CheckDestructureType),
            ("pure unpack(row: Any) -> Unit { let {value} = row; let _ = value }\n", DiagnosticCode::CheckDestructureType),
            ("pure unpack(row) { let {value} = row; value }\nlet wrong: Str = unpack({value: 7})\n", DiagnosticCode::CheckTypeMismatch),
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, source);
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error && diagnostic.code == Some(expected)), "{source}\n{:?}", checked.diagnostics);
        }
    }

    #[test]
    fn omitted_rest_shapes_share_the_original_item_cell_in_every_callable_kind() {
        for (definition, integer, text) in [
            ("pure pack(...items) { let first = items[0]; items.push(first) }", "List[Int]", "List[Str]"),
            ("proc pack(...items) [] { items }", "Result[List[Int]]", "Result[List[Str]]"),
            ("stream pack(...items) [] { for item in items { yield item } }", "Stream[Int]", "Stream[Str]"),
        ] {
            let source = format!("{definition}\nlet integers: {integer} = pack(1, 2)\nlet words: {text} = pack(\"one\", \"two\")\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena(&parsed.arena, &source));
            assert!(checked.diagnostics.is_empty(), "{source}\n{:?}", checked.diagnostics);
            assert_eq!(checked.function_body_check_entries, 1, "{source}");
            assert_eq!(work.function_body_check_entries, 1, "{source}");
            let declaration = checked.checked_declarations.functions.values().next().unwrap();
            let scheme = declaration.scheme.as_ref().unwrap();
            assert_eq!(scheme.type_parameters().len(), 1, "{source}");
            assert!(scheme.params()[0].rest);
            assert!(matches!(&scheme.params()[0].ty, crate::sema::schemes::SchemeType::List(item) if matches!(item.as_ref(), crate::sema::schemes::SchemeType::Parameter(_))));
        }
    }

    #[test]
    fn destructured_formals_preserve_actual_stream_failure_origins() {
        for fallible in [false, true] {
            let target = if fallible { "failing" } else { "safe" };
            let source = format!("error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] {{ let _ = other; yield 7 }}\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] {{ yield other? }}\npure unpack(row) {{ let {{items}} = row; items }}\nproc captured(other: Result[Int, OtherFailure]) [error] -> Result[Int, CaptureFailure] {{ try {{ for item in unpack({{items: {target}(other), extra: true}}) {{ let _ = item }}; 7 }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if fallible {
                assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch));
                assert!(errors[0].labels.iter().any(|label| label.message.as_deref() == Some("expected CaptureFailure, found Error")), "{source}\n{errors:?}");
            } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
        }
    }
}

#[cfg(test)]
mod capture_stream_pull_tests {
    use super::Checker;
    use crate::diagnostic::{DiagnosticCode, Severity};
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    #[test]
    fn safe_stream_reassignment_preserves_inferred_producer_effects() {
        for effects in ["[]", ""] {
            let source = format!("stream ready() {effects} -> Stream[Int] {{ yield 1 }}\nproc spin() [] {{ var rows = ready(); rows = ready(); loop {{ for item in rows {{}} }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, &source, super::super::CheckOptions::for_execution());
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.iter().map(|diagnostic| diagnostic.code).collect::<Vec<_>>(), vec![Some(DiagnosticCode::CheckLoopNoBreak)], "{source}\n{errors:?}");
        }
    }

    #[test]
    fn stream_reassignment_preserves_safe_and_fallible_writer_boundaries() {
        let declarations = "stream ready() -> Stream[Int] { yield 1 }\nstream fallible() -> Stream[Int] { let _ = \"late\".parse_int()?; yield 1 }\nstream permitted() [error] -> Stream[Int] { yield 1 }\ntype Action = proc() -> Int\nstream unresolved(action: Action) -> Stream[Int] { yield action() }\n";
        for (body, rejected) in [
            ("proc read() [] { var rows = ready(); rows = ready(); for item in rows { let _ = item } }", false),
            ("proc read(flag: Bool) [] { var rows = ready(); if flag { rows = ready() } else { rows = ready() }; for item in rows { let _ = item } }", false),
            ("proc read() [error] { var rows = ready(); rows = fallible(); for item in rows { let _ = item } }", false),
            ("proc read() [] { var rows = ready(); rows = fallible(); for item in rows { let _ = item } }", true),
            ("proc read() [] { var rows = ready(); rows = permitted(); for item in rows { let _ = item } }", true),
            ("proc read(flag: Bool) [] { var rows = ready(); if flag { rows = fallible() }; for item in rows { let _ = item } }", true),
            ("proc read(incoming: Stream[Int]) [] { var rows = ready(); rows = incoming; for item in rows { let _ = item } }", true),
            ("proc read(action: Action) [] { var rows = ready(); rows = unresolved(action); for item in rows { let _ = item } }", true),
        ] {
            let source = format!("{declarations}{body}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, &source, super::super::CheckOptions::for_execution());
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if rejected {
                assert!(!errors.is_empty(), "{body}");
                assert!(errors.iter().all(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckEffectViolation)), "{body}\n{errors:?}");
            } else { assert!(errors.is_empty(), "{body}\n{errors:?}"); }
        }
        for body in [
            "let rows = ready(); loop { for item in rows {} }",
            "loop { for item in ready() {} }",
            "var rows = ready(); loop { rows = ready(); for item in rows {} }",
        ] {
            let source = format!("stream ready() -> Stream[Int] {{ yield 1 }}\nproc spin() [] {{ {body} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, &source, super::super::CheckOptions::for_execution());
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.iter().map(|diagnostic| diagnostic.code).collect::<Vec<_>>(), vec![Some(DiagnosticCode::CheckLoopNoBreak)], "{body}\n{errors:?}");
        }
    }

    #[test]
    fn solved_iteration_sources_retain_item_types_and_resolution_failures() {
        use crate::sema::types::Type;
        let span = crate::source::Span::new(SourceId::new(0), 0, 1);
        for (source, item) in [
            (Type::List(Box::new(Type::Int)), Type::Int),
            (Type::Stream(Box::new(Type::Str)), Type::Str),
            (Type::Result(Box::new(Type::List(Box::new(Type::Int))), Box::new(Type::Error)), Type::Int),
        ] {
            let mut checker = Checker::new(super::super::CheckOptions::for_execution());
            let variable = checker.type_constraints.fresh(span);
            checker.type_constraints.constrain(&variable, &source, span).unwrap();
            let resolved = checker.resolve_iteration_source_type(variable, span).unwrap();
            assert_eq!(resolved, source);
            assert_eq!(resolved.iteration_item_type(), Some(item));
            assert!(checker.diagnostics.is_empty());
        }
        for deep in [false, true] {
            let mut checker = Checker::new(super::super::CheckOptions::for_execution());
            let mut foreign = crate::sema::constraints::TypeConstraints::default();
            let mut ty = if deep { checker.type_constraints.fresh(span) } else { foreign.fresh(span) };
            if deep { for _ in 0..300 { ty = Type::List(Box::new(ty)); } }
            assert!(checker.resolve_iteration_source_type(ty, span).is_err());
            assert_eq!(checker.diagnostics.len(), 1);
            assert_eq!(checker.diagnostics[0].code, Some(DiagnosticCode::CheckLocalInference));
            assert_eq!(checker.diagnostics[0].labels[0].span, span);
            assert!(checker.diagnostics[0].message.contains(if deep { "nesting depth" } else { "another inference problem" }));
        }
    }

    #[test]
    fn generic_iteration_sources_reject_noniterable_and_dynamic_values() {
        for (parameter, consumer, expected) in [
            ("value: Int", "for item in relay(value) { let _ = item }", DiagnosticCode::CheckForIterator),
            ("value: Any", "let copied = [item for item in value]; let _ = copied", DiagnosticCode::CheckDynamicBoundary),
            ("value: Union[List[Int], List[Str]]", "for item in relay(value) { let _ = item }", DiagnosticCode::CheckUnionNarrow),
        ] {
            let source = format!("pure relay(items) {{ items }}\nproc rejected({parameter}) [] -> Unit {{ {consumer} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code, Some(expected), "{source}\n{errors:?}");
        }
        let source = "pure relay(items) { items }\nproc rejected(value: Any) [] -> Unit { let copied = [item for item in relay(value)]; let _ = copied }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, source);
        let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, Some(DiagnosticCode::CheckDynamicBoundary), "{errors:?}");
    }

    #[test]
    fn generic_iteration_sources_preserve_producer_errors_without_body_replay() {
        for (forwarding, consumer) in [
            ("select(...{flag: true, items: items})", "for item in relay(TARGET(other)) { let checked: Int = item; let _ = checked }; 7"),
            ("let arguments = {flag: true, items: items}; select(...arguments)", "let copied = [item for item in relay(TARGET(other))]; copied.len()"),
            ("select(...{flag: true, items: items})", "let copied = {item: item for item in relay(TARGET(other))}; copied.len()"),
        ] {
            for fallible in [false, true] {
                let consumer = consumer.replace("TARGET", if fallible { "failing" } else { "safe" });
                let source = format!("error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] {{ let _ = other; yield 7 }}\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] {{ yield other? }}\npure select(items, flag: Bool) {{ let _ = flag; items }}\npure relay(items) {{ {forwarding} }}\nproc captured(other: Result[Int, OtherFailure]) [error] -> Result[Int, CaptureFailure] {{ try {{ {consumer} }} }}\n");
                let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let (work, checked) = crate::sema::inference_work::collect(|| Checker::check_arena(&parsed.arena, &source));
                let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
                if fallible {
                    assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                    assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{source}\n{errors:?}");
                    assert!(errors[0].labels.iter().any(|label| label.message.as_deref() == Some("expected CaptureFailure, found Error")), "{source}\n{errors:?}");
                } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
                assert_eq!(checked.function_body_check_entries, 5, "{source}");
                assert_eq!(work.function_body_check_entries, 5, "{source}");
            }
        }
    }

    #[test]
    fn generic_proc_record_returns_preserve_field_relationships() {
        let mut failures = Vec::new();
        for (definition, consumer) in [
            ("pure boxed(value) { {rows: value} }", "let number: Int = boxed(7).rows; let text: Str = boxed(\"value\").rows"),
            ("proc boxed(value) [] { {rows: value} }", "let number: Int = (boxed(7)?).rows; let text: Str = (boxed(\"value\")?).rows"),
            ("type Box = {rows: Int}; proc boxed(value: Int) [] -> Result[Box] { {rows: value} }", "let number: Int = (boxed(7)?).rows"),
            ("proc boxed(value) [] { {rows: value} }", "proc read(items: Stream[Int]) [error] -> Result[Stream[Int]] { (boxed(items)?).rows }"),
            ("proc boxed(value: Stream[Int]) [] { {rows: value} }", "proc read(items: Stream[Int]) [error] -> Result[Stream[Int]] { (boxed(items)?).rows }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read() [error] -> Unit { for item in (boxed(\"value\")?).rows { let checked: Str = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read() [error] -> Unit { for item in (boxed([7])?).rows { let checked: Int = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read(items: Stream[Int]) [error] -> Unit { for item in (boxed(items)?).rows { let checked: Int = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read() [error] -> Unit { for item in boxed(\"value\")?.rows { let checked: Str = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read() [error] -> Unit { for item in boxed([7])?.rows { let checked: Int = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read(items: Stream[Int]) [error] -> Unit { for item in boxed(items)?.rows { let checked: Int = item; let _ = checked } }"),
            ("proc boxed(value) [] { {rows: value} }", "proc read() [error] -> Unit { for item in (boxed({child: [7]})?).rows.child { let checked: Int = item; let _ = checked } }"),
        ] {
            let source = format!("{definition}\n{consumer}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if !errors.is_empty() { failures.push(format!("{source}\n{errors:?}")); }
        }
        for (argument, expected) in [("7", "Str"), ("\"value\"", "Int")] {
            let source = format!("proc boxed(value) [] {{ {{rows: value}} }}\nlet wrong: {expected} = (boxed({argument})?).rows\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if !errors.iter().any(|diagnostic| diagnostic.code == Some(DiagnosticCode::CheckTypeMismatch)) { failures.push(format!("missing shared field/argument mismatch: {source}\n{errors:?}")); }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        for iterator in ["(boxed(7)?).rows", "boxed(7)?.rows"] {
            let source = format!("proc boxed(value) [] {{ {{rows: value}} }}\nproc read() [error] -> Unit {{ for item in {iterator} {{ let _ = item }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
            assert_eq!(errors[0].code, Some(DiagnosticCode::CheckForIterator), "{source}\n{errors:?}");
            let span = errors[0].labels[0].span;
            assert_eq!(&source[span.start()..span.end()], iterator);
        }
        for (family, rejected) in [("Error", false), ("CaptureFailure", true)] {
            let source = format!("error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] {{ let _ = other; yield 7 }}\nproc box(items) [] {{ {{rows: items}} }}\nproc captured(other: Result[Int, OtherFailure]) [error] -> Result[Int, {family}] {{ try {{ for item in (box(safe(other))?).rows {{ let _ = item }}; 7 }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if rejected {
                assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{source}\n{errors:?}");
                assert_eq!(errors[0].labels[0].message.as_deref(), Some("expected CaptureFailure, found Error"));
            } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
        }
    }

    #[test]
    fn capture_retains_unknown_impure_call_failure_capability() {
        let mut failures = Vec::new();
        for (effects, family, rejected) in [("", "Error", false), ("", "CaptureFailure", true), (" []", "CaptureFailure", false), (" [error]", "CaptureFailure", true)] {
            let source = format!("error CaptureFailure = Failed(message: Str)\ntype Action = proc(value: Int){effects} -> Int\nproc captured(action: Action, value: Result[Int, CaptureFailure]) -> Result[Int, {family}] {{ try {{ let _ = action(1); value? }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if rejected {
                if errors.is_empty() { failures.push(format!("accepted {source}")); }
                else {
                    assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                    assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{source}\n{errors:?}");
                    assert_eq!(errors[0].labels[0].message.as_deref(), Some("expected CaptureFailure, found Error"));
                    let span = errors[0].labels[0].span;
                    assert_eq!(&source[span.start()..span.end()], "action(1)");
                }
            } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn capture_infers_unknown_impure_call_failure_capability() {
        use crate::sema::types::Type;
        use crate::syntax::arena::ArenaStmtKind;
        for (kind, effects, returned, broad) in [("proc", "", "Int", true), ("proc", " []", "Int", false), ("proc", " [error]", "Int", true), ("pure", "", "Int", false), ("proc", "", "Result[Int]", false), ("proc", "", "Stream[Int]", false)] {
            let source = format!("error CaptureFailure = Failed(message: Str)\ntype Action = {kind}(value: Int){effects} -> {returned}\nproc captured(action: Action, value: Result[Int, CaptureFailure]) {{ try {{ let saved = action(1); let _ = saved; value? }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            assert!(!checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), "{source}\n{:?}", checked.diagnostics);
            let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| {
                let ArenaStmtKind::ProcDef(definition) = parsed.arena.arena.stmt_kind(statement) else { return None };
                let definition = parsed.arena.arena.function_def(definition);
                (definition.name.as_str() == "captured").then_some(definition)
            }).unwrap();
            let span = parsed.arena.arena.span(parsed.arena.arena.block(definition.body).span);
            let Type::Result(ok, error) = &checked.function_return_types[&span] else { panic!("missing inferred Result") };
            assert_eq!(ok.as_ref(), &Type::Int);
            assert_eq!(error.as_ref() == &Type::Error, broad, "{source}\n{error:?}");
            if !broad {
                let parameters = parsed.arena.arena.params(definition.params);
                let value_span = parsed.arena.arena.span(parameters[1].span);
                let Type::Result(_, expected_error) = &checked.parameter_types[&value_span] else { panic!("missing nominal Result input") };
                assert_eq!(error, expected_error, "{source}");
            }
        }
    }

    #[test]
    fn capture_records_errors_when_a_fallible_stream_is_pulled() {
        let declarations = "error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { yield other? }\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] { let _ = other; yield 7 }\n";
        for (result, body, accepted) in [
            ("Result[Int]", "for item in failing(other) { let _ = item }; 7", true),
            ("Result[Int, CaptureFailure]", "let saved = failing(other); let _ = saved; 7", true),
            ("Result[Int, CaptureFailure]", "for item in safe(other) { let _ = item }; 7", true),
            ("Result[Int, CaptureFailure]", "for item in failing(other) { let _ = item }; 7", false),
            ("Result[Int]", "let rows = [item for item in failing(other)]; let _ = rows; 7", true),
            ("Result[Int, CaptureFailure]", "let rows = [item for item in safe(other)]; let _ = rows; 7", true),
            ("Result[Int, CaptureFailure]", "let rows = [item for item in failing(other)]; let _ = rows; 7", false),
        ] {
            let source = format!("{declarations}proc captured(other: Result[Int, OtherFailure]) [error] -> {result} {{ try {{ {body} }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            assert_eq!(
                !checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error),
                accepted,
                "{source}\n{:?}",
                checked.diagnostics,
            );
            if !accepted {
                let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
                assert_eq!(errors.len(), 1, "{errors:?}");
                assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch));
                assert_eq!(errors[0].message, "type mismatch");
                assert_eq!(errors[0].labels.len(), 1);
                let label = &errors[0].labels[0];
                assert_eq!(&source[label.span.start()..label.span.end()], "failing(other)");
                assert_eq!(label.message.as_deref(), Some("expected CaptureFailure, found Error"));
            }
        }
    }
    #[test]
    fn capture_preserves_selected_stream_return_dependencies() {
        let declarations = r#"
error CaptureFailure = Failed(message: Str)
error OtherFailure = Changed(message: Str)
stream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] { let _ = other; yield 7 }
stream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { yield other? }
stream permitted(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { let _ = other; yield 7 }
pure relay(items: Stream[Int]) -> Stream[Int] { items }
proc wrapper(items: Stream[Int]) [] -> Result[Stream[Int], CaptureFailure] { Ok(items) }
pure choose(kept: Stream[Int], ignored: Stream[Int]) -> Stream[Int] { let _ = ignored; kept }
type Relay = pure(items: Stream[Int]) -> Stream[Int]
type Holder = {rows: Result[Stream[Int], CaptureFailure]}
type StreamBox = {rows: Stream[Int]}
stream nested(items: Stream[Int]) [] -> Stream[StreamBox] { yield {rows: items} }
stream delegated(items: Stream[Int]) [error] -> Stream[Int] { yield @items }
let initial: Result[Int, OtherFailure] = Ok(7)
var shared: Result[Stream[Int], CaptureFailure] = wrapper(safe(initial))
pure read_shared() -> Result[Stream[Int], CaptureFailure] { shared }
let immutable: Result[Stream[Int], CaptureFailure] = wrapper(safe(initial))
pure read_immutable() -> Result[Stream[Int], CaptureFailure] { immutable }
shared = wrapper(failing(initial))
"#;
        let mut missed = Vec::new();
        for (name, body, rejected_pull) in [
            ("safe-relay", "for item in relay(safe(other)) { let _ = item }; 7", None),
            ("declared-fallible-relay", "for item in relay(permitted(other)) { let _ = item }; 7", Some("relay(permitted(other))")),
            ("fallible-relay", "for item in relay(failing(other)) { let _ = item }; 7", Some("relay(failing(other))")),
            ("safe-wrapper", "for item in wrapper(safe(other)) { let _ = item }; 7", None),
            ("fallible-wrapper", "for item in wrapper(failing(other)) { let _ = item }; 7", Some("wrapper(failing(other))")),
            ("safe-projected-wrapper", "for item in wrapper(safe(other))? { let _ = item }; 7", None),
            ("fallible-projected-wrapper", "for item in wrapper(failing(other))? { let _ = item }; 7", Some("wrapper(failing(other))?")),
            ("unused-fallible-input", "for item in choose(safe(other), failing(other)) { let _ = item }; 7", None),
            ("returned-fallible-input", "for item in choose(failing(other), safe(other)) { let _ = item }; 7", Some("choose(failing(other), safe(other))")),
            ("saved-relay", "let saved = relay(failing(other)); let _ = saved; 7", None),
            ("saved-wrapper", "let saved = wrapper(failing(other)); let _ = saved; 7", None),
            ("nearest-capture", "let ignored: Result[Int] = try { for item in relay(failing(other)) { let _ = item }; 7 }; let _ = ignored; 7", None),
            ("safe-alias", "let selected = relay; for item in selected(safe(other)) { let _ = item }; 7", None),
            ("fallible-alias", "let selected = relay; for item in selected(failing(other)) { let _ = item }; 7", Some("selected(failing(other))")),
            ("safe-reassignment", "var rows: Result[Stream[Int], CaptureFailure] = wrapper(safe(other)); rows = wrapper(safe(other)); for item in rows { let _ = item }; 7", None),
            ("fallible-reassignment", "var rows: Result[Stream[Int], CaptureFailure] = wrapper(safe(other)); rows = wrapper(failing(other)); for item in rows { let _ = item }; 7", Some("rows")),
            ("saved-reassignment", "var rows: Result[Stream[Int], CaptureFailure] = wrapper(safe(other)); rows = wrapper(failing(other)); let _ = rows; 7", None),
            ("safe-branch-reassignment", "var rows: Result[Stream[Int], CaptureFailure] = wrapper(safe(other)); if flag { rows = wrapper(safe(other)) }; for item in rows { let _ = item }; 7", None),
            ("fallible-branch-reassignment", "var rows: Result[Stream[Int], CaptureFailure] = wrapper(safe(other)); if flag { rows = wrapper(failing(other)) }; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-field-reassignment", "var own = holder; own.rows = wrapper(safe(other)); for item in own.rows { let _ = item }; 7", None),
            ("fallible-field-reassignment", "var own = holder; own.rows = wrapper(failing(other)); for item in own.rows { let _ = item }; 7", Some("own.rows")),
            ("safe-index-reassignment", "var rows = [wrapper(safe(other))]; rows[0] = wrapper(safe(other)); for item in rows[0] { let _ = item }; 7", None),
            ("fallible-index-reassignment", "var rows = [wrapper(safe(other))]; rows[0] = wrapper(failing(other)); for item in rows[0] { let _ = item }; 7", Some("rows[0]")),
            ("safe-destructured-stream", "let {rows} = {rows: safe(other)}; for item in rows { let _ = item }; 7", None),
            ("fallible-destructured-stream", "let {rows} = {rows: failing(other)}; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-nested-stream-iteration", "for rows in [safe(other)] { for item in rows { let _ = item } }; 7", None),
            ("fallible-nested-stream-iteration", "for rows in [failing(other)] { for item in rows { let _ = item } }; 7", Some("rows")),
            ("safe-list-pattern-stream", "match [safe(other)] { [rows] => { for item in rows { let _ = item } }; else => {} }; 7", None),
            ("fallible-list-pattern-stream", "match [failing(other)] { [rows] => { for item in rows { let _ = item } }; else => {} }; 7", Some("rows")),
            ("safe-result-pattern-stream", "match wrapper(safe(other)) { Ok(rows) => { for item in rows { let _ = item } }; Err(_) => {} }; 7", None),
            ("fallible-result-pattern-stream", "match wrapper(failing(other)) { Ok(rows) => { for item in rows { let _ = item } }; Err(_) => {} }; 7", Some("rows")),
            ("safe-if-let-stream", "if let Ok(rows) = wrapper(safe(other)) { for item in rows { let _ = item } }; 7", None),
            ("fallible-if-let-stream", "if let Ok(rows) = wrapper(failing(other)) { for item in rows { let _ = item } }; 7", Some("rows")),
            ("saved-destructured-stream", "let {rows} = {rows: failing(other)}; let _ = rows; 7", None),
            ("safe-nested-record-producer", "for box in nested(safe(other)) { for item in box.rows { let _ = item } }; 7", None),
            ("fallible-nested-record-producer", "for box in nested(failing(other)) { for item in box.rows { let _ = item } }; 7", Some("box.rows")),
            ("safe-delegated-producer", "for item in delegated(safe(other)) { let _ = item }; 7", Some("delegated(safe(other))")),
            ("fallible-delegated-producer", "for item in delegated(failing(other)) { let _ = item }; 7", Some("delegated(failing(other))")),
            ("safe-guard-stream", "guard let rows = wrapper(safe(other)) else { return Ok(7) }; for item in rows { let _ = item }; 7", None),
            ("fallible-guard-stream", "guard let rows = wrapper(failing(other)) else { return Ok(7) }; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-immutable-capture", "for item in read_immutable() { let _ = item }; 7", None),
            ("mutated-external-capture", "for item in read_shared() { let _ = item }; 7", Some("read_shared()")),
            ("safe-loop-carried-stream", "var rows = wrapper(safe(other)); for n in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(safe(other)) }; 7", None),
            ("fallible-loop-carried-stream", "var rows = wrapper(safe(other)); for n in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(failing(other)) }; 7", Some("rows")),
            ("safe-match-stream", "var rows = wrapper(safe(other)); match flag { true => { rows = wrapper(safe(other)) }; false => { rows = wrapper(safe(other)) } }; for item in rows { let _ = item }; 7", None),
            ("fallible-match-stream", "var rows = wrapper(safe(other)); match flag { true => { rows = wrapper(failing(other)) }; false => { rows = wrapper(safe(other)) } }; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-match-expression-stream", "var rows = wrapper(safe(other)); let branch = match flag { true => { rows = wrapper(safe(other)); 1 }; false => { rows = wrapper(safe(other)); 0 } }; let _ = branch; for item in rows { let _ = item }; 7", None),
            ("fallible-match-expression-stream", "var rows = wrapper(safe(other)); let branch = match flag { true => { rows = wrapper(failing(other)); 1 }; false => { rows = wrapper(safe(other)); 0 } }; let _ = branch; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-while-carried-stream", "var rows = wrapper(safe(other)); var rounds = 2; while rounds > 0 { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(safe(other)); rounds -= 1 }; 7", None),
            ("fallible-while-carried-stream", "var rows = wrapper(safe(other)); var rounds = 2; while rounds > 0 { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(failing(other)); rounds -= 1 }; 7", Some("rows")),
            ("safe-nested-loop-stream", "var rows = wrapper(safe(other)); for outer in [1, 2] { for inner in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(safe(other)) } }; 7", None),
            ("fallible-nested-loop-stream", "var rows = wrapper(safe(other)); for outer in [1, 2] { for inner in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(failing(other)) } }; 7", Some("rows")),
            ("safe-continue-stream", "var rows = wrapper(safe(other)); for n in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(safe(other)); continue; rows = wrapper(safe(other)) }; 7", None),
            ("fallible-continue-stream", "var rows = wrapper(safe(other)); for n in [1, 2] { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(failing(other)); continue; rows = wrapper(safe(other)) }; 7", Some("rows")),
            ("safe-break-stream", "var rows = wrapper(safe(other)); for n in [1] { rows = wrapper(safe(other)); break; rows = wrapper(safe(other)) }; for item in rows { let _ = item }; 7", None),
            ("fallible-break-stream", "var rows = wrapper(safe(other)); for n in [1] { rows = wrapper(failing(other)); break; rows = wrapper(safe(other)) }; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-if-expression-stream", "var rows = wrapper(safe(other)); let branch = if flag { rows = wrapper(safe(other)); 1 } else { rows = wrapper(safe(other)); 0 }; let _ = branch; for item in rows { let _ = item }; 7", None),
            ("fallible-if-expression-stream", "var rows = wrapper(safe(other)); let branch = if flag { rows = wrapper(failing(other)); 1 } else { rows = wrapper(safe(other)); 0 }; let _ = branch; for item in rows { let _ = item }; 7", Some("rows")),
            ("safe-loop-statement-stream", "var rows = wrapper(safe(other)); var rounds = 2; loop { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(safe(other)); rounds -= 1; if rounds == 0 { break } }; 7", None),
            ("fallible-loop-statement-stream", "var rows = wrapper(safe(other)); var rounds = 2; loop { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; rows = wrapper(failing(other)); rounds -= 1; if rounds == 0 { break } }; 7", Some("rows")),
            ("empty-loop-preserves-safe-stream", "var rows = wrapper(safe(other)); for _ in [] { rows = wrapper(failing(other)) }; for item in rows { let _ = item }; 7", None),
            ("false-while-preserves-safe-stream", "var rows = wrapper(safe(other)); while false { rows = wrapper(failing(other)) }; for item in rows { let _ = item }; 7", None),
            ("unreachable-continue-preserves-safe-stream", "var rows = wrapper(safe(other)); loop { let seen: Result[Int, CaptureFailure] = try { for item in rows { let _ = item }; 7 }; let _ = seen; break; rows = wrapper(failing(other)); continue }; 7", None),
            ("known-callable-join", "let selected: Relay = if flag { relay } else { relay }; for item in selected(safe(other)) { let _ = item }; 7", None),
            ("unknown-callable-join", "let selected: Relay = if flag { relay } else { external }; for item in selected(safe(other)) { let _ = item }; 7", Some("selected(safe(other))")),
            ("safe-typed-alias", "let selected: Relay = relay; for item in selected(safe(other)) { let _ = item }; 7", None),
            ("fallible-typed-alias", "let selected: Relay = relay; for item in selected(failing(other)) { let _ = item }; 7", Some("selected(failing(other))")),
        ] {
            let source = format!("{declarations}proc captured(other: Result[Int, OtherFailure], flag: Bool, external: Relay, holder: Holder) [error] -> Result[Int, CaptureFailure] {{ try {{ {body} }} }}\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if let Some(pull) = rejected_pull {
                if errors.is_empty() { missed.push(name); continue; }
                assert_eq!(errors.len(), 1, "{name}: {errors:?}");
                assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{name}: {errors:?}");
                assert_eq!(errors[0].message, "type mismatch");
                assert_eq!(errors[0].labels.len(), 1);
                let label = &errors[0].labels[0];
                assert_eq!(&source[label.span.start()..label.span.end()], pull, "{name}");
                assert_eq!(label.message.as_deref(), Some("expected CaptureFailure, found Error"));
            } else {
                assert!(errors.is_empty(), "{name}: {errors:?}");
            }
        }
        assert!(missed.is_empty(), "missing latent Stream dependency diagnostics: {missed:?}");
    }

    #[test]
    fn capture_stream_dependencies_preserve_inferred_return_types_and_order() {
        use crate::sema::types::Type;
        use crate::syntax::arena::ArenaStmtKind;
        let errors = "error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\n";
        let targets = "stream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] { let _ = other; yield 7 }\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { yield other? }\npure relay(items: Stream[Int]) -> Stream[Int] { items }\n";
        for forward in [false, true] {
            for fallible in [false, true] {
                let target = if fallible { "failing" } else { "safe" };
                let captured = format!("proc captured(other: Result[Int, OtherFailure], seed: Result[Int, CaptureFailure]) [error] {{ try {{ let _ = seed?; for item in relay({target}(other)) {{ let _ = item }}; 7 }} }}\n");
                let source = if forward { format!("{errors}{captured}{targets}") } else { format!("{errors}{targets}{captured}") };
                let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
                let checked = Checker::check_arena(&parsed.arena, &source);
                assert!(!checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), "{source}\n{:?}", checked.diagnostics);
                let definition = parsed.arena.arena.stmt_ids(parsed.arena.statements).find_map(|statement| {
                    let ArenaStmtKind::ProcDef(definition) = parsed.arena.arena.stmt_kind(statement) else { return None };
                    let definition = parsed.arena.arena.function_def(definition);
                    (definition.name.as_str() == "captured").then_some(definition)
                }).unwrap();
                let span = parsed.arena.arena.span(parsed.arena.arena.block(definition.body).span);
                let Type::Result(ok, error) = &checked.function_return_types[&span] else { panic!("missing inferred Result") };
                assert_eq!(ok.as_ref(), &Type::Int);
                assert_eq!(error.as_ref() == &Type::Error, fallible, "{source}\n{error:?}");
                if !fallible {
                    let Type::ErrorFamily(name) = error.as_ref() else { panic!("{error:?}") };
                    parsed.arena.symbol_owner().with_current(|| assert_eq!(name.as_str(), "CaptureFailure"));
                }
            }
        }
    }

    #[test]
    fn capture_stream_dependencies_follow_recursive_and_container_returns() {
        let declarations = "error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] { let _ = other; yield 7 }\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { yield other? }\n";
        for (definition, safe, failing) in [
            ("pure chain(n: Int, items: Stream[Int]) -> Stream[Int] { if n == 0 { items } else { chain(n - 1, items) } }", "chain(1, safe(other))", "chain(1, failing(other))"),
            ("pure rotate(n: Int, kept: Stream[Int], other: Stream[Int]) -> Stream[Int] { if n == 0 { kept } else { rotate(n - 1, other, kept) } }", "rotate(1, safe(other), safe(other))", "rotate(1, safe(other), failing(other))"),
            ("type Box = {rows: Stream[Int]}; pure box(items: Stream[Int]) -> Box { {rows: items} }", "box(safe(other)).rows", "box(failing(other)).rows"),
            ("pure packed(items: Stream[Int]) -> List[Stream[Int]] { [items] }", "packed(safe(other))[0]", "packed(failing(other))[0]"),
        ] {
            for (pull, rejected) in [(safe, false), (failing, true)] {
                let source = format!("{declarations}{definition}\nproc captured(other: Result[Int, OtherFailure]) [error] -> Result[Int, CaptureFailure] {{ try {{ for item in {pull} {{ let _ = item }}; 7 }} }}\n");
                let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
                assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
                let checked = Checker::check_arena(&parsed.arena, &source);
                let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
                if rejected {
                    assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                    assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{source}\n{errors:?}");
                    assert_eq!(errors[0].labels[0].message.as_deref(), Some("expected CaptureFailure, found Error"));
                    let span = errors[0].labels[0].span;
                    assert_eq!(&source[span.start()..span.end()], pull);
                } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
            }
        }
    }

    #[test]
    fn capture_stream_dependencies_invalidate_shared_origins_after_proc_calls() {
        let declarations = "error CaptureFailure = Failed(message: Str)\nerror OtherFailure = Changed(message: Str)\nstream safe(other: Result[Int, OtherFailure]) [] -> Stream[Int] { let _ = other; yield 7 }\nstream failing(other: Result[Int, OtherFailure]) [error] -> Stream[Int] { yield other? }\nproc wrapper(items: Stream[Int]) [] -> Result[Stream[Int], CaptureFailure] { Ok(items) }\nlet other: Result[Int, OtherFailure] = Ok(7)\nvar rows = wrapper(safe(other))\nproc change() [error] -> Unit { rows = wrapper(failing(other)) }\nproc change_number() [error] -> Int { rows = wrapper(failing(other)); 7 }\nproc change_condition() [error] -> Bool { rows = wrapper(failing(other)); false }\n";
        for (call, family, rejected) in [
            ("", "CaptureFailure", false),
            ("change();", "Error", false),
            ("change();", "CaptureFailure", true),
            ("let ignored: Int = loop { break change_number() }; let _ = ignored;", "CaptureFailure", true),
            ("while change_condition() { exit 0 };", "CaptureFailure", true),
            ("while change_condition() { exit 0 };", "Error", false),
        ] {
            let source = format!("{declarations}{call} let observed: Result[Int, {family}] = try {{ for item in rows {{ let _ = item }}; 7 }}; let _ = observed\n");
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena(&parsed.arena, &source);
            let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
            if rejected {
                assert_eq!(errors.len(), 1, "{source}\n{errors:?}");
                assert_eq!(errors[0].code, Some(DiagnosticCode::CheckTypeMismatch), "{errors:?}");
                assert_eq!(errors[0].labels[0].message.as_deref(), Some("expected CaptureFailure, found Error"));
                let span = errors[0].labels[0].span;
                assert_eq!(&source[span.start()..span.end()], "rows");
            } else { assert!(errors.is_empty(), "{source}\n{errors:?}"); }
        }
    }


}

#[cfg(test)]
mod compound_assignment_inference_tests {
    use crate::diagnostic::Severity;
    use crate::sema::check::{CheckOptions, Checker};
    use crate::source::SourceId;
    use crate::syntax::parser::Parser;

    fn accepts(source: &str) {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::for_execution());
        let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error).collect::<Vec<_>>();
        assert!(errors.is_empty(), "{source}\n{errors:?}");
    }

    #[test]
    fn typed_list_append_accepts_its_declared_item_domain() {
        accepts("pure append(items: List[Int], value: Int) -> List[Int] { var output = items; output += [value]; output }\nlet numbers: List[Int] = append([1], 2)\n");
    }

    #[test]
    fn inferred_list_append_retains_independent_item_domains() {
        accepts("pure append(items, value) { var output = items; output += [value]; output }\nlet numbers: List[Int] = append([1], 2)\nlet words: List[Str] = append([\"a\"], \"b\")\n");
    }

    #[test]
    fn projected_list_append_retains_the_required_row_field() {
        accepts("pure append(base, value) { var issues = base.issues; issues += [value]; issues }\nlet numbers: List[Int] = append({issues: [1]}, 2)\nlet words: List[Str] = append({issues: [\"a\"]}, \"b\")\n");
    }

    #[test]
    fn list_append_rejects_incompatible_items_rows_and_writers() {
        for source in [
            "pure append(items, value) { var output = items; output += [value]; output }\nlet bad = append([1], \"wrong\")\n",
            "pure append(base, value) { var output = base.issues; output += [value]; output }\nlet bad = append({other: [1]}, 2)\n",
            "pure append(items, value) { var output = items; output += [value]; output = [1]; output }\nlet bad = append([\"a\"], \"b\")\n",
            "pure append(items: List[UInt], values: List[Int]) -> List[UInt] { var output = items; output += values; output }\n",
        ] {
            let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
            assert!(parsed.diagnostics.is_empty(), "{source}\n{:?}", parsed.diagnostics);
            let checked = Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::for_execution());
            assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), "{source}\n{:?}", checked.diagnostics);
        }
    }

    #[test]
    fn list_append_preserves_validation_and_an_unresolved_compound_operand_keeps_the_binary_operator_rules() {
        accepts("pure append_unsigned(items: List[UInt], value: Int) -> List[UInt] { var output = items; output += [value]; output }\npure append(items: NonEmpty[Int], value: Int) -> NonEmpty[Int] { var output = items; output += [value]; output }\npure scale(value: Duration) -> Duration { var output = value; output *= 2; output }\n");
        accepts("pure scale(value) { var output = value; output *= 2; output }\nlet doubled: Int = scale(3)\nlet stretched: Duration = scale(2s)\n");
        let source = "pure scale(value) { var output = value; output *= \"x\"; output }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::for_execution());
        assert!(checked.diagnostics.iter().any(|diagnostic| diagnostic.code == Some(crate::diagnostic::DiagnosticCode::CheckOperatorType)), "{:?}", checked.diagnostics);
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn inferred_list_append_native_controls_run_on_both_routes() {
        let source = include_str!("../../../tests/xsh/inferred-compound-list-append.xsh");
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(
            "inferred-compound-list-append.xsh",
            crate::loader::entry_source_from_text("inferred-compound-list-append.xsh", source.to_owned()),
            Vec::new(),
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let prepared = crate::runtime::eval::Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(std::sync::Arc::new(parsed.arena), source_id, checked)
            .unwrap();
        for force_frames in [false, true] {
            let result = prepared.eval_test("inferred_compound_append_preserves_item_and_row_relationships", crate::runtime::value::Value::Unit, false, force_frames, Vec::new(), crate::runtime::eval::TestCancellation::default());
            assert_eq!(result.output.status, 0, "force_frames={force_frames}: {:?} {:?}", result.output.diagnostics, result.output.traceback);
            assert!(result.output.diagnostics.is_empty(), "{:?}", result.output.diagnostics);
            assert!(result.output.traceback.is_none(), "{:?}", result.output.traceback);
            assert!(matches!(&result.result, Some(crate::runtime::value::Value::Unit))
                || matches!(&result.result, Some(crate::runtime::value::Value::Result(crate::runtime::value::ResultValue::Ok(value))) if matches!(value.as_ref(), crate::runtime::value::Value::Unit)), "force_frames={force_frames}: {:?}", result.result);
        }
    }

}

#[cfg(test)]
mod flow_memo_tests {
    use super::{
        ArenaChild, Checker, ControlFlow, FlowFacts, FlowMemo, StmtId, StreamCardinalityCache,
        stmt_control_flow_walk,
    };
    use crate::sema::check::stream_origins::StreamFlow;
    use crate::sema::check::{CheckOptions, ResolvedBindings};
    use crate::source::SourceId;
    use crate::syntax::arena::{ArenaProgram, SugarView};
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    const SOURCE: &str = "var n = 0
if n > 1 {
    return
}
for i in [1, 2] {
    if i == 1 {
        continue
    }
    let v = loop {
        if i > 1 {
            break i
        }
    }
    n += v
}
while true {
    if n > 5 {
        break
    }
    n += 1
}
return
for j in [3] {
    let w = loop {
        break j
    }
}
";

    fn child_statements(arena: &ArenaProgram, id: StmtId) -> Vec<StmtId> {
        let mut children = Vec::new();
        arena.arena.for_each_stmt_child(id, SugarView::Core, |child| match child {
            ArenaChild::Stmt(stmt) => children.push(stmt),
            ArenaChild::Block(block) => {
                children.extend(arena.arena.stmt_ids(arena.arena.block(block).statements));
            }
            _ => {}
        });
        children
    }

    fn visit(
        arena: &ArenaProgram,
        id: StmtId,
        memo: &mut FlowMemo,
        memoized: &StreamCardinalityCache,
        fresh: &StreamCardinalityCache,
        checked: &mut usize,
    ) -> ControlFlow {
        memo.begin();
        for child in child_statements(arena, id) {
            visit(arena, child, memo, memoized, fresh, checked);
        }
        let flow = stmt_control_flow_walk(
            arena,
            id,
            &FlowFacts { memo: memo.view(), cardinality_cache: Some(memoized), ..FlowFacts::AST_ONLY },
        );
        let walked = stmt_control_flow_walk(
            arena,
            id,
            &FlowFacts { cardinality_cache: Some(fresh), ..FlowFacts::AST_ONLY },
        );
        assert_eq!(format!("{flow:?}"), format!("{walked:?}"), "{:?}", arena.arena.stmt_span(id));
        *checked += 1;
        memo.finish(id, flow);
        flow
    }

    #[test]
    fn nested_statements_reuse_finished_child_flows() {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), SOURCE);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let arena = &parsed.arena;
        let (memoized, fresh) = (StreamCardinalityCache::default(), StreamCardinalityCache::default());
        let mut memo = FlowMemo::default();
        let mut checked = 0;
        let flows = arena
            .arena
            .stmt_ids(arena.statements)
            .map(|stmt| visit(arena, stmt, &mut memo, &memoized, &fresh, &mut checked))
            .collect::<Vec<_>>();
        assert!(checked > flows.len());
        assert!(memo.entries.is_empty() && memo.retained.is_empty() && memo.open.is_empty());
        let completing = flows.iter().map(|flow| flow.completes).collect::<Vec<_>>();
        assert_eq!(completing, [true, true, true, true, false, true]);
        assert!(
            memoized.flow_visits.get() < fresh.flow_visits.get(),
            "{} memoized expression visits against {} walked",
            memoized.flow_visits.get(),
            fresh.flow_visits.get()
        );
    }

    #[test]
    fn checker_stream_flow_matches_a_fresh_walk() {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), SOURCE);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = &parsed.arena;
        let statements = program.arena.stmt_ids(program.statements).collect::<Vec<_>>();
        program.symbol_owner().with_current(|| {
            let mut checker = Checker::new(CheckOptions::default());
            checker.resolved_bindings = Arc::new(ResolvedBindings::collect(program));
            let mut ended = false;
            for statement in statements {
                checker.check_stmt_arena(program, SOURCE, statement);
                let flow = stmt_control_flow_walk(program, statement, &checker.checked_flow_facts());
                ended |= !flow.completes;
                assert_eq!(checker.boundary.stream_flow == StreamFlow::Dead, ended);
            }
            assert!(ended);
            let memo = &checker.stream_origin_inputs.flow_memo;
            assert!(memo.entries.is_empty() && memo.retained.is_empty() && memo.open.is_empty());
        });
    }
}
