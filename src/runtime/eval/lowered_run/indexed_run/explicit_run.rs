use crate::runtime::eval::CoverageOutcome;
#[cfg(test)]
use super::DeferKind;
use super::cleanup_policy::{CleanupFailures, Disposition, cleanup_disposition, failure_is_recorded, forced, next_due_defer};
use crate::modules::RuntimeOp;
use crate::runtime::eval::indexed::full::{PreparedInvocationBindings, PreparedIndexKeyCheck};
use crate::runtime::eval::indexed::full::in_place::{CallStore, ImmediateOperand, ImmediateRange, ImmediateRow, NO_ELSE, NO_NODE, OperandMode};
use crate::runtime::eval::indexed::full::static_calls::{StaticArgument, StaticCall, StaticCallTarget};
use crate::runtime::eval::indexed::full::scalar_calls::{FastCallableSite, FastRegexSource, MAX_SCALAR_LOGICAL_FRAMES, ScalarCall, ScalarCallSite};
#[cfg(feature = "native-lex")]
use crate::runtime::eval::native_lex;
use crate::runtime::eval::profile::CallRoute;
use super::serial_pipeline::{
    IndexedLiveSerialStage, IndexedSerialPipeline, IndexedSerialStep, IndexedStageEngine,
    IndexedStageStep, IndexedWorkListInput, ParMapCallback,
    indexed_for_enumerate_input, indexed_for_pipeline_input, indexed_value_pipeline_input, indexed_work_list_input,
    par_map_jobs,
};
use super::operands::single_value_block_tail;
use super::work_list::{CallbackFlow, WorkList, WorkListStep};
use super::super::LoweredRetryDelays;
use super::driver::{RootPrefix, RootUpdate, SlotAssignment, insert_root_entries};
use super::{
    Arc, AssignOp, BTreeMap, BinaryOp, BindingNamespaceLease, ControlFlow,
    Evaluator,
    FormatSpec, FrameStrategy, FullExecution, FullFunctionView, FullPayload, FullProgram, FullTag,
    FunctionHeader,
    IndexedFmt, LoweredFunctionKey, CallableKind,
    LoweredReturnKind,
    LoweredStrPredicate, LoweredType,
    LoweredTypeCheck, LoweredValue, MethodArgs, Name, RegisteredDefer, ResolvedAssignStep, RuntimeError, Span,
    RedirectionKind, RunKind, StmtFlow, StreamValue, TraceArg, TraceKind, TracePayload,
    TracebackFrame, TracebackFrameKind,
    append_call_argument, append_lowered_map_literal,
    append_checked_local_record_list, apply_indexed_assignment, apply_indexed_path_assignment,
    assign_lowered_bytes_view,
    assign_lowered_str_view,
    bind_indexed_comp_target, bind_lowered_comp_target, capture_checked_error,
    checked_indexed_assignment,
    decode_match_expr,
    decode_record_updates, match_expr_arm_at, record_update_at,
    MatchExprPosition, RecordUpdatePosition,
    decode_fmt, finish_record_field_buffer, indexed_assignment_operand, indexed_assignment_takes_target,
    indexed_callable_identity,
    indexed_error, indexed_value, lowered_binary_value, lowered_bytes_parts,
    lowered_comp_iterable, lowered_condition_bool, lowered_err_with_cause, lowered_fallback_value,
    lowered_map_literal_key, lowered_match_no_arm,
    lowered_result_err_value, lowered_result_ok, lowered_str_key, lowered_str_parts,
    lowered_str_predicate_text,
    lowered_tag_key, lowered_trim_is_empty_value, lowered_trim_str_predicate_value,
    lowered_value_from_runtime_any, push_lowered_display,
    resolve_assign_index,
};
use crate::runtime::eval::indexed::full::ProgramOwner;
use super::{LoweredCompItem, LoweredListItems, LoweredMapCursor, LoweredScalarCursor};
use crate::map_key::MapKey;
use crate::runtime::eval::indexed::IrBlockId;
use crate::runtime::eval::indexed::full::schema::{
    BoolView, ExprView, ExprViewKind, InstructionKind, IntView, PatternView,
};
use crate::runtime::eval::indexed::full::schema::StmtView;
use crate::runtime::eval::indexed::full::statement_matches::{IndexedStatementMatch, StatementMatchArm};
use crate::runtime::eval::indexed::full::decode::{
    AssignStepView, CallArgView, CompQualifierView, CompTargetView, FmtPartView, ListPosition,
    ListView, StatementListPosition,
    RecordEntryView, RunArgKindView, RunArgView, RunEnvView,
    RunOptionView, RunOperandsView, RunRedirectionView, RunTailOperandView,
    ScanBytesView, ScanConditionView,
};
use crate::runtime::eval::{
    BuildBoolId, BuildExprId, BuildPatternId, BuildStmtId, LoweredCallArg,
    LoweredCompQualifier, LoweredCompTarget, LoweredFmtPart,
    LoweredRecordEntry, LoweredRunEnv, LoweredRunOption,
    LoweredRunPipelineSegment, LoweredRunTailOperand, ScanCheck,
    coverage_count, visit_retained_lowered_value, visit_retained_lowered_values,
};
use crate::runtime::eval::lowered_ops::{lowered_record_update_batch, published_map};
use crate::runtime::eval::lowered_run::validate_parameter_default;
use crate::runtime::eval::route_witness::{
    RouteWitnessMode, frame_route,
};
use crate::runtime::value::{DurationValue, Value};
use crate::trace::Traceback;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
enum CallEntry {
    Frame(CallableKind),
    ScalarPlan,
}

/// Forced-frame evaluation reports a tag whose only remaining route is recursive.
fn frame_strategy_error(tag: FullTag, span: Span) -> RuntimeError {
    RuntimeError::new(
        "frame-scheduler",
        format!(
            "frame-scheduler: instruction tag `{}` has no explicit frame handler",
            tag.name()
        ),
    )
    .with_span(span)
}

/// The next statement in a preflighted block, single statement, or empty body,
/// or the next row of an admitted block the driver resumes.
pub(super) enum StatementCursor {
    Block(StatementListPosition),
    Single(Option<u32>),
    Empty,
    Rows(u32),
}

impl StatementCursor {
    pub(super) fn block(
        execution: &FullExecution<'_>,
        raw: u32,
        span: Span,
    ) -> Result<Self, RuntimeError> {
        if let Some(row) = execution.immediate_block_rows(raw) {
            return Ok(Self::Rows(row));
        }
        StatementListPosition::open(execution, raw).map(Self::Block).map_err(|error| indexed_error(error, span))
    }

    pub(super) fn function_body(
        execution: &FullExecution<'_>,
        id: IrBlockId,
        span: Span,
    ) -> Result<Self, RuntimeError> {
        if let Some(row) = execution.immediate_rows_of(id) {
            return Ok(Self::Rows(row));
        }
        StatementListPosition::open_id(execution, id).map(Self::Block).map_err(|error| indexed_error(error, span))
    }

    fn single(statement: u32) -> Self {
        Self::Single(Some(statement))
    }

    fn empty() -> Self {
        Self::Empty
    }

    fn next(
        &mut self,
        execution: &FullExecution<'_>,
        span: Span,
    ) -> Result<Option<u32>, RuntimeError> {
        match self {
            Self::Block(position) => position.next(execution).map_err(|error| indexed_error(error, span)),
            Self::Single(statement) => Ok(statement.take()),
            Self::Empty => Ok(None),
            Self::Rows(_) => unreachable!("the driver resumes a block of rows"),
        }
    }
}

/// Reopens one borrowed statement-list row at its saved position.
fn statement_print_argument(
    execution: &FullExecution<'_>,
    statement: u32,
    position: ListPosition<BuildExprId>,
    span: Span,
) -> Result<(u32, ListPosition<BuildExprId>), RuntimeError> {
    let (tag, payload) = execution
        .instruction_id(statement)
        .map_err(|error| indexed_error(error, span))?;
    let StmtView::Print { mut args, .. } = StmtView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("statement ID and borrowed print row agree")
    };
    args.resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let argument = args
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?
        .ok_or_else(|| {
            RuntimeError::new("indexed-ir", "print argument cursor ended early").with_span(span)
        })?;
    Ok((argument.raw(), args.position()))
}

type CallArgumentPosition = ListPosition<LoweredCallArg>;
type MethodArgumentPosition = ListPosition<BuildExprId>;
type ModuleArgumentPosition = ListPosition<Option<BuildExprId>>;
type StatementIfExprPosition = ListPosition<(BuildExprId, Vec<BuildStmtId>)>;
type StatementIfBoolPosition = ListPosition<(BuildBoolId, Vec<BuildStmtId>)>;
type StatementPatternIfPosition =
    ListPosition<(BuildExprId, Vec<BuildStmtId>, Vec<usize>)>;
type StatementMatchPosition =
    ListPosition<(BuildPatternId, Option<BuildExprId>, Vec<BuildStmtId>)>;

enum StatementMatchCursor {
    Linear(StatementMatchPosition),
    Indexed {
        plan: Arc<IndexedStatementMatch>,
        offset: usize,
    },
}

enum MatchExprCursor {
    Linear(MatchExprPosition),
    Indexed {
        plan: Arc<IndexedStatementMatch>,
        offset: usize,
    },
}

#[derive(Clone, Copy)]
enum CallArgumentMode {
    Single,
    Splice,
}

enum CallArgumentOperand {
    Default(usize),
    Expression {
        instruction: u32,
        mode: CallArgumentMode,
    },
}

impl CallArgumentMode {
    fn runtime_kind(self) -> u32 {
        match self {
            Self::Single => 0,
            Self::Splice => 1,
        }
    }
}

#[derive(Clone, Copy)]
enum StatementIfPosition {
    Expr(StatementIfExprPosition),
    Bool(StatementIfBoolPosition),
}


fn statement_if_branch(
    execution: &FullExecution<'_>,
    statement: u32,
    position: StatementIfPosition,
    span: Span,
) -> Result<(Option<(u32, u32)>, StatementIfPosition), RuntimeError> {
    let (tag, payload) = execution
        .instruction_id(statement)
        .map_err(|error| indexed_error(error, span))?;
    let view = StmtView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?;
    match (view, position) {
        (StmtView::If { mut branches, .. }, StatementIfPosition::Expr(position)) => {
            branches
                .resume(position)
                .map_err(|error| indexed_error(error, span))?;
            let branch = branches
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
                .map(|(condition, body)| (condition.raw(), body.block_id()));
            Ok((branch, StatementIfPosition::Expr(branches.position())))
        }
        (StmtView::IfBool { mut branches, .. }, StatementIfPosition::Bool(position)) => {
            branches
                .resume(position)
                .map_err(|error| indexed_error(error, span))?;
            let branch = branches
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
                .map(|(condition, body)| (condition.raw(), body.block_id()));
            Ok((branch, StatementIfPosition::Bool(branches.position())))
        }
        _ => unreachable!("if continuation keeps the row's branch-list type"),
    }
}

fn statement_pattern_if_branch(
    execution: &FullExecution<'_>,
    statement: u32,
    position: StatementPatternIfPosition,
    span: Span,
) -> Result<
    (
        Option<(u32, u32, Vec<usize>)>,
        StatementPatternIfPosition,
    ),
    RuntimeError,
> {
    let (tag, payload) = execution
        .instruction_id(statement)
        .map_err(|error| indexed_error(error, span))?;
    let StmtView::PatternIf { mut branches, .. } = StmtView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("statement ID and borrowed pattern-if row agree")
    };
    branches
        .resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let branch = branches
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?
        .map(|(condition, body, captures)| {
            captures
                .collect::<Result<Vec<_>, _>>()
                .map(|captures| (condition.raw(), body.block_id(), captures))
        })
        .transpose()
        .map_err(|error| indexed_error(error, span))?;
    Ok((branch, branches.position()))
}

fn statement_match_arm(
    execution: &FullExecution<'_>,
    statement: u32,
    position: StatementMatchPosition,
    span: Span,
) -> Result<(Option<StatementMatchArm>, StatementMatchPosition), RuntimeError> {
    let (tag, payload) = execution
        .instruction_id(statement)
        .map_err(|error| indexed_error(error, span))?;
    let StmtView::Match { mut arms, .. } = StmtView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("statement ID and borrowed match row agree")
    };
    arms.resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let arm = arms
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?
        .map(|(pattern, guard, body)| StatementMatchArm {
            pattern: pattern.raw(),
            guard: guard.map(|guard| guard.raw()),
            body: body.block_id(),
        });
    Ok((arm, arms.position()))
}

fn indexed_str_tag_match_arm(
    view: super::ExprView<'_>,
    key: Option<&str>,
    span: Span,
) -> Result<u32, RuntimeError> {
    let (arms, fallback, match_span) = match view {
        super::ExprView::StrMatchExpr { arms, fallback, span, .. }
        | super::ExprView::TagMatchExpr { arms, fallback, span, .. } => {
            (arms, fallback, span)
        }
        _ => unreachable!("string/tag match tag has a matching borrowed view"),
    };
    if let Some(key) = key {
        for arm in arms {
            let (candidate, value) = arm.map_err(|error| indexed_error(error, span))?;
            if candidate == key {
                return Ok(value.raw());
            }
        }
    }
    fallback
        .map(|value| value.raw())
        .ok_or_else(|| lowered_match_no_arm(match_span))
}

fn indexed_str_tag_statement_match_arm(
    view: StmtView<'_>,
    key: Option<&str>,
    span: Span,
) -> Result<u32, RuntimeError> {
    let (arms, fallback, match_span) = match view {
        StmtView::StrMatch { arms, fallback, span, .. }
        | StmtView::TagMatch { arms, fallback, span, .. } => (arms, fallback, span),
        _ => unreachable!("string/tag statement match tag has a matching borrowed view"),
    };
    if let Some(key) = key {
        for arm in arms {
            let (candidate, body) = arm.map_err(|error| indexed_error(error, span))?;
            if candidate == key {
                return Ok(body.block_id());
            }
        }
    }
    fallback
        .map(|body| body.block_id())
        .ok_or_else(|| lowered_match_no_arm(match_span))
}

fn expr_pattern_if_view<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<super::ExprView<'e>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    super::ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))
}

fn expr_if_branches<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, (BuildExprId, BuildExprId)>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    match super::ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    {
        super::ExprView::IfExpr { branches, .. } => Ok(branches),
        _ => unreachable!("if-expression instruction has an if-expression view"),
    }
}



enum FrameValue {
    Value(LoweredValue),
    Break(LoweredValue),
}

// Pending projections and the work stack share producer ownership so error and
// return unwinding can cancel every active producer from innermost to outermost.
// The mutex keeps frame state movable between evaluator threads; only the
// active evaluator pulls the streams.
type CompStreams = Arc<std::sync::Mutex<Vec<Option<(StreamValue, Span)>>>>;

enum CompIterator {
    Scalars {
        cursor: LoweredScalarCursor,
        active: CompIteratorState,
    },
    Map {
        cursor: LoweredMapCursor,
        active: CompIteratorState,
    },
    Items {
        items: LoweredListItems,
        active: CompIteratorState,
    },
    Stream {
        stream: usize,
        active: CompIteratorState,
    },
}

struct CompIteratorState {
    instruction: u32,
    target_position: ListPosition<LoweredCompQualifier>,
    span: Span,
    next_qualifier: ListPosition<LoweredCompQualifier>,
}

struct ListCompState {
    map: bool,
    key: Option<u32>,
    value: u32,
    instruction: u32,
    position: ListPosition<LoweredCompQualifier>,
    iterators: Vec<CompIterator>,
    streams: CompStreams,
    values: super::super::LoweredListBuilder,
    map_values: BTreeMap<MapKey, LoweredValue>,
    pulls: u32,
    span: Span,
}

impl ListCompState {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        for iterator in &self.iterators {
            match iterator {
                CompIterator::Scalars { .. } | CompIterator::Stream { .. } => {}
                CompIterator::Map { cursor, .. } => cursor.visit_retained_values(visitor),
                CompIterator::Items { items, .. } => items.visit_retained_values(visitor),
            }
        }
        for stream in self
            .streams
            .lock()
            .expect("comprehension stream state poisoned")
            .iter()
            .flatten()
        {
            visitor(crate::runtime::eval::RetainedValueRef::Stream(&stream.0));
        }
        self.values.visit_retained(visitor);
        visit_retained_lowered_values(self.map_values.values(), visitor);
    }
}

fn visit_retained_runtime(
    value: &crate::runtime::value::Value,
    visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
) {
    visitor(crate::runtime::eval::RetainedValueRef::Runtime(value));
}

fn visit_retained_runtime_error(
    error: &RuntimeError,
    visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
) {
    for (_, value) in error.payload.iter() {
        visit_retained_runtime(value, visitor);
    }
    if let Some(cause) = &error.cause {
        visit_retained_runtime(cause.as_value(), visitor);
    }
    if let Some(cause) = error
        .propagated_run_error
        .as_ref()
        .and_then(|error| error.cause.as_ref())
    {
        visit_retained_runtime(cause.as_value(), visitor);
    }
}

struct RetryFrameState {
    instruction: u32,
    normalize_error_payload: bool,
    delay_position: ListPosition<BuildExprId>,
    pattern: Option<u32>,
    body: u32,
    span: Span,
    schedule_kind: crate::syntax::arena::RetrySchedule,
    delay_values: Vec<DurationValue>,
    delays: Option<LoweredRetryDelays>,
    attempt_index: usize,
    max_attempts: usize,
    last_error: Option<Value>,
    last_traceback: Option<Traceback>,
}

impl RetryFrameState {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(error) = &self.last_error {
            visit_retained_runtime(error, visitor);
        }
    }
}

struct FmtState {
    instruction: u32,
    position: ListPosition<LoweredFmtPart>,
    fmt: IndexedFmt,
    span: Span,
}

type IndexedMapLiteralEntry = (Option<BuildExprId>, BuildExprId, Span);

enum IndexedListLiteralPosition {
    List(ListPosition<BuildExprId>),
    Build(ListPosition<(bool, BuildExprId, Span)>),
}

struct ListItemsState {
    instruction: u32,
    position: IndexedListLiteralPosition,
    splice: bool,
    item_span: Span,
    values: super::super::LoweredListBuilder,
    span: Span,
}

struct MapLiteralState {
    instruction: u32,
    position: ListPosition<IndexedMapLiteralEntry>,
    fields: BTreeMap<MapKey, LoweredValue>,
    key: Option<MapKey>,
    reading_key: bool,
    span: Span,
}

struct RecordItemsState {
    instruction: u32,
    position: ListPosition<LoweredRecordEntry>,
    fields: crate::runtime::eval::RecordFieldBuffer,
    span: Span,
}

enum IndexedListLiteralView<'a> {
    List(ListView<'a, BuildExprId>),
    Build(ListView<'a, (bool, BuildExprId, Span)>),
}

impl IndexedListLiteralView<'_> {
    fn len(&self) -> usize {
        match self {
            Self::List(items) => items.len(),
            Self::Build(items) => items.len(),
        }
    }

    fn preflight(&mut self, span: Span) -> Result<(), RuntimeError> {
        match self {
            Self::List(items) => items.preflight(),
            Self::Build(items) => items.preflight(),
        }
        .map_err(|error| indexed_error(error, span))
    }

    fn position(&self) -> IndexedListLiteralPosition {
        match self {
            Self::List(items) => IndexedListLiteralPosition::List(items.position()),
            Self::Build(items) => IndexedListLiteralPosition::Build(items.position()),
        }
    }

    fn resume(
        &mut self,
        position: IndexedListLiteralPosition,
        span: Span,
    ) -> Result<(), RuntimeError> {
        match (self, position) {
            (Self::List(items), IndexedListLiteralPosition::List(position)) => {
                items.resume(position)
            }
            (Self::Build(items), IndexedListLiteralPosition::Build(position)) => {
                items.resume(position)
            }
            _ => return Err(RuntimeError::new("indexed-ir", "list cursor is invalid").with_span(span)),
        }
        .map_err(|error| indexed_error(error, span))
    }

    fn next_operand(&mut self, span: Span) -> Result<Option<(u32, bool, Span)>, RuntimeError> {
        let operand = match self {
            Self::List(items) => items
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
                .map(|instruction| (instruction.raw(), false, span)),
            Self::Build(items) => items
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
                .map(|(splice, instruction, span)| (instruction.raw(), splice, span)),
        };
        Ok(operand)
    }
}

fn indexed_list_literal_view<'e>(
    execution: &'e FullExecution<'_>,
    tag: FullTag,
    payload: FullPayload<'e>,
    span: Span,
) -> Result<IndexedListLiteralView<'e>, RuntimeError> {
    let view = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?;
    match view {
        ExprView::List(items) => Ok(IndexedListLiteralView::List(items)),
        ExprView::ListBuild(items) => Ok(IndexedListLiteralView::Build(items)),
        _ => Err(RuntimeError::new("indexed-ir", "list literal view is invalid").with_span(span)),
    }
}

fn indexed_list_literal_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<IndexedListLiteralView<'e>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    indexed_list_literal_view(execution, tag, payload, span)
}

fn indexed_map_literal_view<'e>(
    execution: &'e FullExecution<'_>,
    tag: FullTag,
    payload: FullPayload<'e>,
    span: Span,
) -> Result<ListView<'e, IndexedMapLiteralEntry>, RuntimeError> {
    match ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    {
        ExprView::MapLiteral(entries) => Ok(entries),
        _ => Err(RuntimeError::new("indexed-ir", "map literal view is invalid").with_span(span)),
    }
}

fn indexed_map_literal_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, IndexedMapLiteralEntry>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    indexed_map_literal_view(execution, tag, payload, span)
}

fn indexed_record_literal_view<'e>(
    execution: &'e FullExecution<'_>,
    tag: FullTag,
    payload: FullPayload<'e>,
    span: Span,
) -> Result<ListView<'e, LoweredRecordEntry>, RuntimeError> {
    match ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    {
        ExprView::Record(entries) => Ok(entries),
        _ => Err(RuntimeError::new("indexed-ir", "record literal view is invalid").with_span(span)),
    }
}

fn indexed_record_literal_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, LoweredRecordEntry>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    indexed_record_literal_view(execution, tag, payload, span)
}

fn indexed_fmt_parts_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, LoweredFmtPart>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    match ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    {
        ExprView::FmtString(parts) | ExprView::PathFmtString { parts, .. } => Ok(parts),
        _ => Err(RuntimeError::new("indexed-ir", "format string view is invalid").with_span(span)),
    }
}

fn indexed_comp_qualifiers_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, LoweredCompQualifier>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    match ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    {
        ExprView::ListComp { qualifiers, .. } | ExprView::MapComp { qualifiers, .. } => {
            Ok(qualifiers)
        }
        _ => Err(RuntimeError::new("indexed-ir", "comprehension qualifier view is invalid")
            .with_span(span)),
    }
}

fn indexed_comp_target_view_at<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    position: ListPosition<LoweredCompQualifier>,
    span: Span,
) -> Result<CompTargetView<'e>, RuntimeError> {
    let mut qualifiers = indexed_comp_qualifiers_view_at(execution, instruction, span)?;
    qualifiers
        .resume(position)
        .map_err(|error| indexed_error(error, span))?;
    match qualifiers
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?
    {
        Some(CompQualifierView::For { target, .. }) => Ok(target),
        _ => Err(RuntimeError::new(
            "indexed-ir",
            "comprehension target cursor is invalid",
        )
        .with_span(span)),
    }
}

struct FrameAssertionState {
    condition: u32,
    message: Option<u32>,
    span: Span,
    work: Vec<super::AssertionWork>,
    passed: bool,
    reached: Option<String>,
    failure: Option<super::AssertionFailure>,
}

impl FrameAssertionState {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        match &self.failure {
            Some(super::AssertionFailure::Operands(left, right)) => {
                visit_retained_lowered_value(left, visitor);
                visit_retained_lowered_value(right, visitor);
            }
            None
            | Some(super::AssertionFailure::Reached(_))
            | Some(super::AssertionFailure::False) => {}
        }
    }
}

struct AssignPathState {
    slot: usize,
    pending: smallvec::SmallVec<[PendingAssignSelector; 2]>,
    selectors: smallvec::SmallVec<[ResolvedAssignStep; 1]>,
    op: AssignOp,
    value: u32,
    singleton: bool,
    check: Option<LoweredTypeCheck>,
    span: Span,
    transfers_resource: bool,
}

enum PendingAssignSelector {
    Field(Name),
    Index(u32),
}

struct FramePrintState {
    statement: u32,
    position: ListPosition<BuildExprId>,
    stderr: bool,
    flush: bool,
    propagate_result: bool,
    span: Span,
    line: String,
    argv: Vec<TraceArg>,
}

#[derive(Clone, Copy)]
enum ExprPatternIfStep {
    Condition,
    ExpressionValue,
}

type ExprPatternIfBranch = (BuildExprId, BuildExprId, Vec<usize>);
type ExprPatternIfPosition = ListPosition<ExprPatternIfBranch>;

type IfExprPosition = ListPosition<(BuildExprId, BuildExprId)>;

#[derive(Clone, Copy)]
enum ProcessExecutionMode {
    Capture,
    Spawn,
    Pipeline { propagate: bool },
}

#[derive(Clone, Copy)]
enum ProcessExecutionOperand {
    Target { mode: u32, span: Span },
    Argument { mode: u32, span: Span },
    Environment { name: Name, mode: u32, span: Span },
    Redirection {
        kind: RedirectionKind,
        mode: u32,
        target_span: Span,
        span: Span,
    },
    Timeout(Span),
    CpuMax(Span),
    Accept(Span),
}

struct ProcessInvocationBuilder {
    target: Option<Vec<u8>>,
    argv: Vec<Vec<u8>>,
    env_overlay: BTreeMap<Vec<u8>, Vec<u8>>,
    redirections: Vec<crate::runtime::process::ProcessRedirection>,
    timeout: Option<std::time::Duration>,
    cpu_max: Option<i64>,
    accepted_exit_codes: Option<crate::runtime::process::AcceptedExitCodes>,
}

impl ProcessInvocationBuilder {
    fn new() -> Self {
        Self {
            target: None,
            argv: Vec::new(),
            env_overlay: BTreeMap::new(),
            redirections: Vec::new(),
            timeout: None,
            cpu_max: None,
            accepted_exit_codes: None,
        }
    }

    fn finish(self, evaluator: &mut Evaluator) -> crate::runtime::process::ProcessInvocation {
        let mut env = evaluator.env.snapshot_clone();
        env.extend(self.env_overlay.clone());
        let target = self.target.expect("run target is converted before invocation");
        crate::runtime::process::ProcessInvocation {
            argv0: target.clone(),
            target,
            argv: self.argv,
            cwd: evaluator.cwd.clone(),
            env,
            env_overlay: self.env_overlay,
            redirections: self.redirections,
            timeout: self.timeout,
            cpu_max: self.cpu_max,
            child_umask: None,
            address_space: None,
            cgroup: None, credentials: None,
            accepted_exit_codes: self.accepted_exit_codes,
            namespaces: None,
            confinement: None,
            rooted_executable: None,
        }
    }
}

struct ProcessExecutionState {
    instruction: u32,
    tag: FullTag,
    span: Span,
    mode: ProcessExecutionMode,
    pending: Option<ProcessExecutionOperand>,
    segment_cursor: Option<ListPosition<LoweredRunPipelineSegment>>,
    segment_position: Option<ListPosition<LoweredRunPipelineSegment>>,
    operands_position: Option<ProcessRunOperandsCursor>,
    invocation: ProcessInvocationBuilder,
    invocations: Vec<crate::runtime::process::ProcessInvocation>,
    pipeline_head: Option<RunKind>,
}

struct ProcessRunOperands<'a> {
    kind: RunKind,
    operands: RunOperandsView<'a>,
    span: Span,
}

struct ProcessRunOperandsCursor {
    options: ListPosition<LoweredRunOption>,
    env: ListPosition<LoweredRunEnv>,
    tail: ListPosition<LoweredRunTailOperand>,
    target_pending: bool,
}

enum ProcessRunOperandView<'a> {
    Option(RunOptionView<'a>),
    Environment(RunEnvView<'a>),
    Target { mode: u32, child: u32, span: Span },
    Tail(RunTailOperandView<'a>),
}

impl ProcessRunOperandsCursor {
    fn new(operands: &RunOperandsView<'_>) -> Self {
        Self {
            options: operands.options.position(),
            env: operands.env.position(),
            tail: operands.tail.position(),
            target_pending: true,
        }
    }

    fn next<'a>(
        &mut self,
        operands: &mut RunOperandsView<'a>,
        span: Span,
    ) -> Result<Option<ProcessRunOperandView<'a>>, RuntimeError> {
        operands.options.resume(self.options)
            .map_err(|error| indexed_error(error, span))?;
        if let Some(option) = operands.options.next().transpose()
            .map_err(|error| indexed_error(error, span))?
        {
            self.options = operands.options.position();
            return Ok(Some(ProcessRunOperandView::Option(option)));
        }
        operands.env.resume(self.env)
            .map_err(|error| indexed_error(error, span))?;
        if let Some(assignment) = operands.env.next().transpose()
            .map_err(|error| indexed_error(error, span))?
        {
            self.env = operands.env.position();
            return Ok(Some(ProcessRunOperandView::Environment(assignment)));
        }
        if self.target_pending {
            self.target_pending = false;
            let (mode, child, target_span) = run_arg_parts(&operands.target);
            return Ok(Some(ProcessRunOperandView::Target {
                mode,
                child,
                span: target_span,
            }));
        }
        operands.tail.resume(self.tail)
            .map_err(|error| indexed_error(error, span))?;
        if let Some(operand) = operands.tail.next().transpose()
            .map_err(|error| indexed_error(error, span))?
        {
            self.tail = operands.tail.position();
            return Ok(Some(ProcessRunOperandView::Tail(operand)));
        }
        Ok(None)
    }
}

fn run_arg_parts(value: &RunArgView<'_>) -> (u32, u32, Span) {
    let span = value.span;
    let (mode, instruction) = match &value.kind {
        RunArgKindView::Single(value) => (0, value.raw()),
        RunArgKindView::SingleOrSplice(value) => (1, value.raw()),
        RunArgKindView::Splice(value) => (2, value.raw()),
    };
    (mode, instruction, span)
}

fn process_run_operand_expression(
    operand: ProcessRunOperandView<'_>,
    span: Span,
) -> (u32, ProcessExecutionOperand, Span) {
    match operand {
        ProcessRunOperandView::Option(option) => match option {
            RunOptionView::Timeout(value) => (
                value.raw(),
                ProcessExecutionOperand::Timeout(span),
                span,
            ),
            RunOptionView::CpuMax(value) => (
                value.raw(),
                ProcessExecutionOperand::CpuMax(span),
                span,
            ),
            RunOptionView::Accept(value) => (
                value.raw(),
                ProcessExecutionOperand::Accept(span),
                span,
            ),
        },
        ProcessRunOperandView::Environment(assignment) => {
            let RunEnvView { name, value, .. } = assignment;
            let (mode, child, value_span) = run_arg_parts(&value);
            (
                child,
                ProcessExecutionOperand::Environment {
                    name,
                    mode,
                    span: value_span,
                },
                span,
            )
        }
        ProcessRunOperandView::Target {
            mode,
            child,
            span: target_span,
        } => {
            (
                child,
                ProcessExecutionOperand::Target { mode, span: target_span },
                span,
            )
        }
        ProcessRunOperandView::Tail(RunTailOperandView::Argument(value)) => {
            let (mode, child, arg_span) = run_arg_parts(&value);
            (
                child,
                ProcessExecutionOperand::Argument {
                    mode,
                    span: arg_span,
                },
                span,
            )
        }
        ProcessRunOperandView::Tail(RunTailOperandView::Redirection(redirection)) => {
            let RunRedirectionView {
                kind,
                target,
                span: redirection_span,
                ..
            } = redirection;
            let (mode, child, target_span) = run_arg_parts(&target);
            (
                child,
                ProcessExecutionOperand::Redirection {
                    kind,
                    mode,
                    target_span,
                    span: redirection_span,
                },
                redirection_span,
            )
        }
    }
}

enum ConvertedProcessOperand {
    Target { value: Vec<u8>, leading: Vec<Vec<u8>> },
    Argument(Vec<Vec<u8>>),
    Environment { name: Name, value: Vec<u8> },
    Redirection(crate::runtime::process::ProcessRedirection),
    Timeout(DurationValue),
    CpuMax(i64),
    Accept(crate::runtime::process::AcceptedExitCodes),
}

fn convert_process_operand(
    evaluator: &Evaluator,
    operand: ProcessExecutionOperand,
    value: LoweredValue,
) -> Result<ConvertedProcessOperand, RuntimeError> {
    Ok(match operand {
        ProcessExecutionOperand::Target { mode, span } => {
            let items = Evaluator::run_arg_items_for(mode, span, value.into_value())?;
            let (value, leading) = super::run_target_and_leading_argv(mode, span, items)?;
            ConvertedProcessOperand::Target { value, leading }
        }
        ProcessExecutionOperand::Argument { mode, span } => {
            ConvertedProcessOperand::Argument(Evaluator::run_arg_items_for(
                mode,
                span,
                value.into_value(),
            )?)
        }
        ProcessExecutionOperand::Environment { name, mode, span } => {
            ConvertedProcessOperand::Environment {
                name,
                value: Evaluator::run_env_value_for(mode, span, value.into_value())?,
            }
        }
        ProcessExecutionOperand::Redirection {
            kind,
            mode,
            target_span,
            span,
        } => ConvertedProcessOperand::Redirection(evaluator.run_redirection_value(
            kind,
            mode,
            target_span,
            span,
            value,
        )?),
        ProcessExecutionOperand::Timeout(span) => match value {
            LoweredValue::Duration(value) => ConvertedProcessOperand::Timeout(value),
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("run timeout expected Duration, found {}", other.type_name()),
                )
                .with_span(span));
            }
        },
        ProcessExecutionOperand::CpuMax(span) => {
            ConvertedProcessOperand::CpuMax(super::process::run_cpu_max_value(value, span)?)
        }
        ProcessExecutionOperand::Accept(span) => ConvertedProcessOperand::Accept(
            super::super::lowered_accepted_exit_codes(value, span)?,
        ),
    })
}

fn process_run_operands<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    tag: FullTag,
    segment: Option<ListPosition<LoweredRunPipelineSegment>>,
    span: Span,
) -> Result<ProcessRunOperands<'e>, RuntimeError> {
    let (decoded_tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    let view = super::ExprView::decode(execution, decoded_tag, payload)
        .map_err(|error| indexed_error(error, span))?;
    match (tag, view) {
        (FullTag::ExprRunCapture, super::ExprView::RunCapture(value)) => {
            Ok(ProcessRunOperands {
                kind: value.kind,
                operands: value.operands,
                span: value.span,
            })
        }
        (FullTag::ExprSpawnRun, super::ExprView::SpawnRun(value)) => {
            Ok(ProcessRunOperands {
                kind: RunKind::Plain,
                operands: value.operands,
                span: value.span,
            })
        }
        (FullTag::ExprRunPipeline, super::ExprView::RunPipeline { segments, .. }) => {
            let Some(segment) = segment else {
                return Err(RuntimeError::new(
                    "indexed-ir",
                    "run pipeline segment cursor is missing",
                )
                .with_span(span));
            };
            let mut segments = segments;
            segments
                .resume(segment)
                .map_err(|error| indexed_error(error, span))?;
            let segment = segments
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
                .ok_or_else(|| {
                    RuntimeError::new("indexed-ir", "run pipeline segment cursor ended early")
                        .with_span(span)
                })?;
            Ok(ProcessRunOperands {
                kind: segment.kind,
                operands: segment.operands,
                span,
            })
        }
        _ => unreachable!("process execution tag has its typed run view"),
    }
}

struct MethodArgState {
        instruction: u32,
        position: MethodArgumentPosition,
        receiver: LoweredValue,
        span: Span,
        tail: Box<MethodArgTail>,
    }

struct MethodArgTail {
        name: Arc<str>,
        consume: Option<usize>,
        values: MethodArgs,
        next: FrameContinuation,
    }

struct RecordUpdateItemsState {
        instruction: u32,
        position: RecordUpdatePosition,
        path: Vec<Name>,
        field_span: Span,
        base: LoweredValue,
        values: Vec<(Vec<Name>, LoweredValue, Span)>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct DynamicArgumentsState {
        callee: LoweredValue,
        instruction: u32,
        position: CallArgumentPosition,
        mode: CallArgumentMode,
        values: Vec<LoweredValue>,
        group_ends: Option<Vec<usize>>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct ApplyOperandsState {
        instruction: u32,
        tag: FullTag,
        position: usize,
        tag_position: Option<ListPosition<BuildExprId>>,
        error_field_position: Option<ListPosition<(Arc<str>, BuildExprId)>>,
        values: Vec<super::FrameApplyValue>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct CodecSchemaInputState { op: RuntimeOp, format: LoweredValue, check: LoweredTypeCheck, span: Span, next: Box<FrameContinuation> }

struct ListCompIterState {
        state: Box<ListCompState>,
        active: CompIteratorState,
        next: Box<FrameContinuation>,
    }

struct CallArgumentsState {
        kind: CallableKind,
        instruction: u32,
        ordinal: usize,
        values: Vec<LoweredValue>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct MatchExprGuardState {
        instruction: u32,
        arms: MatchExprCursor,
        value: LoweredValue,
        body: u32,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct ModuleArgumentsState {
        op: super::RuntimeOp,
        call_plan: Option<Arc<crate::runtime::eval::call_plan::ModuleCallPlan>>,
        instruction: u32,
        position: ModuleArgumentPosition,
        values: Vec<Option<LoweredValue>>,
        span: Span,
        next: FrameContinuation,
    }

/// What a module call's arguments still need before the call runs.
enum ModuleArgumentStep {
    /// This argument needs frames of its own.
    Evaluate(u32),
    /// A `?` in an argument has already left the function.
    Escaped,
    Ready,
}

struct MethodReceiverState {
        instruction: u32,
        position: MethodArgumentPosition,
        name: Arc<str>,
        span: Span,
        // The slot this call's result overwrites, when the call is the value of
        // a plain assignment to the same slot the receiver is read from. The
        // call may then take the value out of that slot instead of copying it.
        consume: Option<usize>,
        next: Box<FrameContinuation>,
    }

struct MatchGuardState {
        instruction: u32,
        position: StatementMatchCursor,
        body: u32,
        value: LoweredValue,
        span: Span,
    }

struct DynamicCalleeState {
        instruction: u32,
        position: CallArgumentPosition,
        capacity: usize,
        typed_kind: Option<CallableKind>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct UtilsCacheResultState {
        key: super::super::module_utils::UtilsCacheKey,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct AssertionMessageState {
        failure: super::AssertionFailure,
        span: Span,
    }

struct AttachErrCauseState {
        error: crate::runtime::value::Value,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct CodecSchemaFormatState { op: RuntimeOp, input: u32, check: LoweredTypeCheck, span: Span, next: Box<FrameContinuation> }

struct CheckedValueState {
        instruction: u32,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct AssignState {
        root_prefix: Option<RootPrefix>,
        slot: usize,
        op: AssignOp,
        singleton: bool,
        check: Option<LoweredTypeCheck>,
        span: Span,
        transfers_resource: bool,
    }

struct ParameterDefaultState {
        slot: usize,
        kind: LoweredType,
        check: Option<LoweredTypeCheck>,
        span: Span,
    }

struct StatementIfState {
        instruction: u32,
        position: StatementIfPosition,
        body: u32,
        else_body: Option<u32>,
        span: Span,
    }

struct RequireState {
        check: RequireCheck,
        span: Span,
        next: Box<FrameContinuation>,
    }

enum RequireCheck {
    Prepared(Arc<crate::runtime::eval::require::PreparedSchema>),
    Runtime(LoweredTypeCheck),
}

struct IndexValueState {
        base: LoweredValue,
        check: PreparedIndexKeyCheck,
        span: Span,
        key_span: Span,
        next: Box<FrameContinuation>,
    }

struct IfExprState {
        instruction: u32,
        position: IfExprPosition,
        current_body: u32,
        else_value: u32,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct PatternIfState {
        instruction: u32,
        position: StatementPatternIfPosition,
        body: u32,
        else_body: Option<u32>,
        span: Span,
    }

struct CoverageBoolLeftState {
        op: BinaryOp,
        left_span: Option<Span>,
        right: u32,
        right_span: Option<Span>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct AssertionComparisonRightState {
        state: Box<FrameAssertionState>,
        instruction: u32,
        op: BinaryOp,
        left: LoweredValue,
        span: Span,
    }

struct ExprPatternIfState {
        instruction: u32,
        position: ExprPatternIfPosition,
        span: Span,
        next: Box<FrameContinuation>,
        step: ExprPatternIfStep,
    }

struct MatchExprValueState {
        instruction: u32,
        arms: MatchExprCursor,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct RecordUpdateBaseState {
        instruction: u32,
        position: RecordUpdatePosition,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct BinaryRightState {
        op: BinaryOp,
        left: LoweredValue,
        consume: Option<usize>,
        span: Span,
        next: Box<FrameContinuation>,
    }

struct FieldState {
        instruction: u32,
        mode: Option<crate::sema::wrapper_operation::WrapperMode>,
        name: Name,
        span: Span,
        next: Box<FrameContinuation>,
    }

enum FrameContinuation {
    SchemeCallable {
        instruction: u32,
        span: Span,
        next: Box<FrameContinuation>,
    },
    StreamContract {
        contract: Arc<crate::runtime::eval::PreparedStreamContract>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    GuardInput {
        target: Box<LoweredCompTarget>,
        else_param_slot: Option<usize>,
        else_body: u32,
        span: Span,
        /// The subject is an optional, so `null` fails and no `Result` is unwrapped.
        optional: bool,
    },
    Store(usize),
    StoreTarget {
        target: Box<LoweredCompTarget>,
        span: Span,
    },
    ParameterDefault(Box<ParameterDefaultState>),
    Assign(AssignState),
    AssignSelector(Box<AssignPathState>),
    AssignPath(Box<AssignPathState>),
    Return { transfers_resource: bool, application: Option<crate::runtime::eval::indexed::full::PreparedProcReturn> },
    BlockValue { transfers_resource: bool },
    ErrorContextEntry {
        body: u32,
        span: Span,
        next: Box<FrameContinuation>,
    },
    ContextScopeEntry {
        kind: crate::syntax::arena::ContextScopeKind,
        body: u32,
        span: Span,
        next: Box<FrameContinuation>,
    },
    CleanupAction,
    PrintArgument(Box<FramePrintState>),
    Discard(Span),
    Field(Box<FieldState>),
    IndexBase {
        instruction: u32,
        check: PreparedIndexKeyCheck,
        span: Span,
        key_span: Span,
        next: Box<FrameContinuation>,
    },
    IndexValue(Box<IndexValueState>),
    IndexLiteral {
        mode: crate::runtime::eval::indexed::full::PreparedIndexLiteral,
        span: Span,
        key_span: Span,
        next: Box<FrameContinuation>,
    },
    ModuleArguments(Box<ModuleArgumentsState>),
    UtilsCacheResult(Box<UtilsCacheResultState>),
    BinaryLeft {
        op: BinaryOp,
        right: u32,
        consume: Option<usize>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    BinaryRight(BinaryRightState),
    BoolBinaryRight {
        next: Box<FrameContinuation>,
        span: Span,
    },
    CoverageBoolLeft(Box<CoverageBoolLeftState>),
    CoverageBoolRight {
        operand_span: Option<Span>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    ApplyOperands(Box<ApplyOperandsState>),
    ProcessRun {
        state: Box<ProcessExecutionState>,
        next: Box<FrameContinuation>,
    },
    SpawnCommand {
        span: Span,
        next: Box<FrameContinuation>,
    },
    Wait {
        span: Span,
        next: Box<FrameContinuation>,
    },
    StatementRun {
        propagate_result: bool,
        call_span: Span,
    },
    TypedBoolNot {
        span: Span,
        next: Box<FrameContinuation>,
    },
    TypedIntByteAtIndex {
        slot: usize,
        default: Option<u32>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    TypedIntByteAtFallback {
        span: Span,
        next: Box<FrameContinuation>,
    },
    AssertionValue(Box<FrameAssertionState>),
    AssertionComparisonLeft {
        state: Box<FrameAssertionState>,
        instruction: u32,
        op: BinaryOp,
        right: u32,
        span: Span,
    },
    AssertionComparisonRight(Box<AssertionComparisonRightState>),
    AssertionMessage(Box<AssertionMessageState>),
    IfExpr(Box<IfExprState>),
    StatementIf(Box<StatementIfState>),
    StatementStrTagMatch {
        instruction: u32,
        span: Span,
    },
    PatternIf(Box<PatternIfState>),
    /// Reborrow branch descriptors from the original instruction as evaluation advances.
    ExprPatternIf(Box<ExprPatternIfState>),
    StrTagMatch {
        instruction: u32,
        span: Span,
        next: Box<FrameContinuation>,
    },
    PatternWhile {
        body: u32,
        span: Span,
    },
    ForItems {
        target: Box<LoweredCompTarget>,
        body: u32,
        span: Span,
    },
    ForPipelineInput {
        binding: Box<PipelineLoopBinding>,
        body: u32,
        span: Span,
        stages: Box<smallvec::SmallVec<[IndexedLiveSerialStage; 4]>>,
    },
    StageValueInput {
        span: Span,
        stages: Box<smallvec::SmallVec<[IndexedLiveSerialStage; 4]>>,
        next: Box<FrameContinuation>,
    },
    ForWorkListInput(Box<WorkListSetup>),
    ForWorkListJobs {
        setup: Box<WorkListSetup>,
        queue: Box<StreamValue>,
    },
    StageResult,
    ForStrLines {
        slot: usize,
        body: u32,
        span: Span,
    },
    While {
        condition: u32,
        body: u32,
        span: Span,
    },
    MatchValue {
        instruction: u32,
        position: StatementMatchCursor,
        span: Span,
    },
    MatchGuard(Box<MatchGuardState>),
    MatchExprValue(Box<MatchExprValueState>),
    MatchExprGuard(Box<MatchExprGuardState>),
    BreakLoop { transfers_resource: bool },
    RetryDelay(Box<RetryFrameState>, Box<FrameContinuation>),
    Yield {
        transfers_resource: bool,
    },
    YieldDelegate {
        span: Span,
        transfers_resource: bool,
    },
    DynamicCallee(Box<DynamicCalleeState>),
    DynamicArguments(Box<DynamicArgumentsState>),
    CallArguments(Box<CallArgumentsState>),
    WrapOk(Box<FrameContinuation>),
    ProcCallResult(Box<FrameContinuation>),
    WrapErr {
        cause: Option<u32>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    AttachErrCause(Box<AttachErrCauseState>),
    Try {
        span: Span,
        next: Box<FrameContinuation>,
    },
    CheckedValue(Box<CheckedValueState>),
    CodecSchemaFormat(Box<CodecSchemaFormatState>),
    CodecSchemaInput(Box<CodecSchemaInputState>),
    Require(RequireState),
    MethodReceiver(MethodReceiverState),
    MethodArg(MethodArgState),
    FmtValue {
        state: Box<FmtState>,
        span: Span,
        spec: Option<FormatSpec>,
        next: Box<FrameContinuation>,
    },
    ResultFallback {
        right: u32,
        mode: crate::sema::wrapper_operation::WrapperMode,
        span: Span,
        next: Box<FrameContinuation>,
    },
    ListItems {
        state: Box<ListItemsState>,
        next: Box<FrameContinuation>,
    },
    MapLiteralItems {
        state: Box<MapLiteralState>,
        next: Box<FrameContinuation>,
    },
    RecordUpdateBase(Box<RecordUpdateBaseState>),
    RecordUpdateItems(Box<RecordUpdateItemsState>),
    RecordItems {
        state: Box<RecordItemsState>,
        next: Box<FrameContinuation>,
    },
    ListCompIter(Box<ListCompIterState>),
    ListCompCondition {
        state: Box<ListCompState>,
        span: Span,
        next: Box<FrameContinuation>,
    },
    ListCompKey {
        state: Box<ListCompState>,
        next: Box<FrameContinuation>,
    },
    ListCompValue {
        state: Box<ListCompState>,
        key: Option<MapKey>,
        next: Box<FrameContinuation>,
    },
}

impl FrameContinuation {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        use FrameContinuation as C;
        match self {
            C::GuardInput { .. }
            | C::Store(_)
            | C::StoreTarget { .. }
            | C::ParameterDefault(_)
            | C::Assign(_)
            | C::AssignSelector(_)
            | C::AssignPath(_)
            | C::Return { .. }
            | C::BlockValue { .. }
            | C::Discard(_)
            | C::StatementIf(_)
            | C::StatementStrTagMatch { .. }
            | C::PatternIf(_)
            | C::PatternWhile { .. }
            | C::ForItems { .. }
            | C::ForPipelineInput { .. }
            | C::StageValueInput { .. }
            | C::ForWorkListInput(_)
            | C::StageResult
            | C::ForStrLines { .. }
            | C::While { .. }
            | C::MatchValue { .. }
            | C::BreakLoop { .. }
            | C::Yield { .. }
            | C::YieldDelegate { .. }
    | C::CleanupAction
            | C::PrintArgument(_)
            | C::StatementRun { .. } => {}
            C::ExprPatternIf(state) => state.next.visit_retained_values(visitor),
            C::ForWorkListJobs { queue, .. } => {
                visitor(crate::runtime::eval::RetainedValueRef::Stream(queue));
            }
            C::RetryDelay(state, next) => {
                state.visit_retained_values(visitor);
                next.visit_retained_values(visitor);
            }
            C::TypedBoolNot { next, .. }
            | C::TypedIntByteAtIndex { next, .. }
            | C::TypedIntByteAtFallback { next, .. } => next.visit_retained_values(visitor),
            C::AssertionValue(state) | C::AssertionComparisonLeft { state, .. } => {
                state.visit_retained_values(visitor);
            }
            C::AssertionComparisonRight(boxed) => { let AssertionComparisonRightState { state, left, .. } = &**boxed; {
                state.visit_retained_values(visitor);
                visit_retained_lowered_value(left, visitor);
            } }
            C::AssertionMessage(boxed) => { let AssertionMessageState { failure, .. } = &**boxed; match failure {
                super::AssertionFailure::Operands(left, right) => {
                    visit_retained_lowered_value(left, visitor);
                    visit_retained_lowered_value(right, visitor);
                }
                super::AssertionFailure::Reached(_) | super::AssertionFailure::False => {}
            } },
            C::Field(state) => state.next.visit_retained_values(visitor),
            C::CoverageBoolLeft(state) => state.next.visit_retained_values(visitor),
            C::IfExpr(state) => state.next.visit_retained_values(visitor),
            C::MatchExprValue(state) => state.next.visit_retained_values(visitor),
            C::DynamicCallee(state) => state.next.visit_retained_values(visitor),
            C::CheckedValue(state) => state.next.visit_retained_values(visitor),
            C::CodecSchemaFormat(state) => state.next.visit_retained_values(visitor),
            C::CodecSchemaInput(state) => state.next.visit_retained_values(visitor),
            C::Require(state) => state.next.visit_retained_values(visitor),
            C::MethodReceiver(state) => state.next.visit_retained_values(visitor),
            C::RecordUpdateBase(state) => state.next.visit_retained_values(visitor),
            C::UtilsCacheResult(state) => state.next.visit_retained_values(visitor),
            C::ErrorContextEntry { next, .. }
            | C::ContextScopeEntry { next, .. }
            | C::IndexBase { next, .. }
            | C::IndexLiteral { next, .. }
            | C::BinaryLeft { next, .. }
            | C::BoolBinaryRight { next, .. }
            | C::CoverageBoolRight { next, .. }
            | C::StrTagMatch { next, .. }
            | C::WrapOk(next)
            | C::ProcCallResult(next)
            | C::WrapErr { next, .. }
            | C::Try { next, .. }
            | C::StreamContract { next, .. }
            | C::SchemeCallable { next, .. }
            | C::FmtValue { next, .. }
            | C::ResultFallback { next, .. } => next.visit_retained_values(visitor),
            C::ApplyOperands(boxed) => { let ApplyOperandsState { values, next, .. } = &**boxed; {
                for value in values {
                    if let super::FrameApplyValue::Value(value) = value {
                        visit_retained_lowered_value(value, visitor);
                    }
                }
                next.visit_retained_values(visitor);
            } }
            C::ProcessRun { next, .. }
            | C::SpawnCommand { next, .. }
            | C::Wait { next, .. } => next.visit_retained_values(visitor),
            C::BinaryRight(state) => { let BinaryRightState { left, next, .. } = state; {
                visit_retained_lowered_value(left, visitor);
                next.visit_retained_values(visitor);
            } }
            C::IndexValue(boxed) => { let IndexValueState { base, next, .. } = &**boxed; {
                visit_retained_lowered_value(base, visitor);
                next.visit_retained_values(visitor);
            } }
            C::ModuleArguments(boxed) => { let ModuleArgumentsState { values, next, .. } = &**boxed; {
                visit_retained_lowered_values(values.iter().flatten(), visitor);
                next.visit_retained_values(visitor);
            } }
            C::MatchGuard(boxed) => { let MatchGuardState { value, .. } = &**boxed; visit_retained_lowered_value(value, visitor) },
            C::MatchExprGuard(boxed) => { let MatchExprGuardState { value, next, .. } = &**boxed; {
                visit_retained_lowered_value(value, visitor);
                next.visit_retained_values(visitor);
            } }
            C::DynamicArguments(boxed) => { let DynamicArgumentsState { callee, values, next, .. } = &**boxed; {
                visit_retained_lowered_value(callee, visitor);
                visit_retained_lowered_values(values, visitor);
                next.visit_retained_values(visitor);
            } }
            C::CallArguments(boxed) => { let CallArgumentsState { values, next, .. } = &**boxed; {
                visit_retained_lowered_values(values, visitor);
                next.visit_retained_values(visitor);
            } }
            C::AttachErrCause(boxed) => { let AttachErrCauseState { error, next, .. } = &**boxed; {
                visit_retained_runtime(error, visitor);
                next.visit_retained_values(visitor);
            } }
            C::MethodArg(state) => { let MethodArgState { receiver, tail, .. } = state; {
                visit_retained_lowered_value(receiver, visitor);
                visit_retained_lowered_values(&tail.values, visitor);
                tail.next.visit_retained_values(visitor);
            } }
            C::ListItems { state, next } => {
                state.values.visit_retained(visitor);
                next.visit_retained_values(visitor);
            }
            C::MapLiteralItems { state, next } => {
                visit_retained_lowered_values(state.fields.values(), visitor);
                next.visit_retained_values(visitor);
            }
            C::RecordUpdateItems(boxed) => { let RecordUpdateItemsState { base, values, next, .. } = &**boxed; {
                visit_retained_lowered_value(base, visitor);
                visit_retained_lowered_values(values.iter().map(|(_, value, _)| value), visitor);
                next.visit_retained_values(visitor);
            } }
            C::RecordItems { state, next } => {
                visit_retained_lowered_values(
                    state.fields.iter().map(|(_, value)| value),
                    visitor,
                );
                next.visit_retained_values(visitor);
            }
            C::ListCompIter(boxed) => {
                boxed.state.visit_retained_values(visitor);
                boxed.next.visit_retained_values(visitor);
            }
            C::ListCompCondition { state, next, .. }
            | C::ListCompKey { state, next }
            | C::ListCompValue { state, next, .. } => {
                state.visit_retained_values(visitor);
                next.visit_retained_values(visitor);
            }
        }
    }
}

// Expression boundaries own completion and failure routing within one lexical
// call frame, so producers can suspend without creating recursive evaluators.
enum ExpressionBoundaryPolicy {
    Value,
    Context(crate::runtime::value::ErrorContext),
    Capture { normalize_error_payload: bool },
    Retry(Box<RetryFrameState>),
    Scope(super::ContextScopeRestore),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CleanupFailureResources {
    Release,
    Retain,
    RejectContextEscape,
}

enum ScanLinesSource {
    Text(Arc<str>),
    Bytes(crate::modules::bytes::SharedBytes),
}

impl ScanLinesSource {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}

struct CleanupActionGuard {
    /// Whether a signal hook had failed before the action started.
    hook_failed: bool,
    shield: crate::runtime::eval::CleanupShield,
    previous_cleanup_contexts: Vec<crate::runtime::value::ErrorContext>,
}

enum CleanupGroupResume {
    Call(StmtFlow),
    ErrorCall,
    Block {
        scope_id: u64,
        disposition: CleanupFailureResources,
        during_discard: bool,
        include_work_contexts: bool,
    },
}

struct CleanupGroup {
    defers: Vec<RegisteredDefer>,
    next_defer: usize,
    leaves_with_error: bool,
    failures: CleanupFailures,
    primary_error: Option<RuntimeError>,
    primary_traceback: Option<Traceback>,
    released: Option<RuntimeError>,
    cleanup_contexts: Vec<crate::runtime::value::ErrorContext>,
    call_span: Span,
    resume: CleanupGroupResume,
}

enum DiscardResume {
    Continue,
    ExpressionValue {
        boundary: usize,
        value: LoweredValue,
    },
    CapturedPropagation {
        boundary: usize,
        flow: StmtFlow,
        contexts: Vec<crate::runtime::value::ErrorContext>,
    },
    CleanupFlow {
        boundary: usize,
        flow: StmtFlow,
        contexts: Vec<crate::runtime::value::ErrorContext>,
    },
    CompleteCall {
        flow: StmtFlow,
        contexts: Vec<crate::runtime::value::ErrorContext>,
    },
    UnwindError { boundary: Option<usize> },
}

/// Owns an in-flight exit while lexical work is discarded and block cleanup suspends.
struct DiscardState {
    keep: usize,
    next_to_discard: usize,
    primary_failed: bool,
    primary_is_error: bool,
    context_scopes: usize,
    primary_error: Option<RuntimeError>,
    primary_traceback: Option<Traceback>,
    failures: CleanupFailures,
    previous_cleanup_contexts: Vec<crate::runtime::value::ErrorContext>,
    resume: DiscardResume,
}

fn visit_retained_flow(
    flow: &StmtFlow,
    visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
) {
    match flow {
        StmtFlow::Value(value) | StmtFlow::Return(value) | StmtFlow::Propagate(value) => {
            visit_retained_lowered_value(value, visitor);
        }
        StmtFlow::Break(Some(value)) => visit_retained_lowered_value(value, visitor),
        StmtFlow::None | StmtFlow::Break(None) | StmtFlow::Continue => {}
    }
}

impl CleanupGroup {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some((error, _)) = self.failures.peek() {
            visit_retained_runtime_error(error, visitor);
        }
        if let Some(error) = &self.primary_error {
            visit_retained_runtime_error(error, visitor);
        }
        if let Some(error) = &self.released {
            visit_retained_runtime_error(error, visitor);
        }
        if let CleanupGroupResume::Call(flow) = &self.resume {
            visit_retained_flow(flow, visitor);
        }
    }
}

impl DiscardState {
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(error) = &self.primary_error {
            visit_retained_runtime_error(error, visitor);
        }
        if let Some((error, _)) = self.failures.peek() {
            visit_retained_runtime_error(error, visitor);
        }
        match &self.resume {
            DiscardResume::ExpressionValue { value, .. } => {
                visit_retained_lowered_value(value, visitor);
            }
            DiscardResume::CapturedPropagation { flow, .. }
            | DiscardResume::CleanupFlow { flow, .. }
            | DiscardResume::CompleteCall { flow, .. } => visit_retained_flow(flow, visitor),
            DiscardResume::Continue | DiscardResume::UnwindError { .. } => {}
        }
    }
}

struct WorkValueState {
        value: FrameValue,
        next: FrameContinuation,
    }

struct WorkExprState {
        instruction: u32,
        span: Span,
        next: FrameContinuation,
    }

struct WorkStageValueState {
        pipeline: Box<IndexedStageEngine>,
        span: Span,
        next: FrameContinuation,
    }

/// What a pipeline loop binds for each item: the loop target, or the two
/// slots of an `{index, value}` record whose trailing `enumerate` stage the
/// loop counts itself.
enum PipelineLoopBinding {
    Target(Box<LoweredCompTarget>),
    Counted {
        index_slot: Option<usize>,
        value_target: Box<LoweredCompTarget>,
        next_index: usize,
    },
}

/// The index and value targets when `target` destructures exactly the
/// `{index, value}` record an `enumerate` stage builds.
fn enumerate_loop_binding(
    target: &LoweredCompTarget,
) -> Option<(Option<usize>, Box<LoweredCompTarget>)> {
    let LoweredCompTarget::Record { fields } = target else { return None };
    if fields.len() != 2 {
        return None;
    }
    let mut index = None;
    let mut value = None;
    for (name, field, _) in fields {
        match name.as_str().as_str() {
            "index" => match field.as_ref() {
                LoweredCompTarget::Discard => index = Some(None),
                LoweredCompTarget::Slot(slot) => index = Some(Some(*slot)),
                LoweredCompTarget::Record { .. } => return None,
            },
            "value" => value = Some(field.clone()),
            _ => return None,
        }
    }
    Some((index?, value?))
}

fn bind_pipeline_loop_target(
    binding: &mut PipelineLoopBinding,
    item: LoweredValue,
    slots: &mut [LoweredValue],
    span: Span,
) -> Result<(), RuntimeError> {
    match binding {
        PipelineLoopBinding::Target(target) => bind_lowered_comp_target(target, item, slots, span),
        PipelineLoopBinding::Counted { index_slot, value_target, next_index } => {
            if let Some(slot) = index_slot {
                slots[*slot] = LoweredValue::Int(*next_index as i64);
            }
            *next_index += 1;
            bind_lowered_comp_target(value_target, item, slots, span)
        }
    }
}

struct WorkForStreamState {
        target: Box<LoweredCompTarget>,
        stream: StreamValue,
        body: u32,
        span: Span,
        fast_pattern_eligible: bool,
        immediate: bool,
    }

struct WorkListSetup {
    target: Box<LoweredCompTarget>,
    body: u32,
    span: Span,
    iter: u32,
    pipeline_span: Span,
    callback: ParMapCallback,
    jobs: Option<u32>,
    stages: smallvec::SmallVec<[IndexedLiveSerialStage; 4]>,
}

struct WorkForWorkListState {
    target: Box<LoweredCompTarget>,
    body: u32,
    span: Span,
    list: WorkList,
}

struct WorkExpressionBoundaryState {
    policy: ExpressionBoundaryPolicy,
    next: FrameContinuation,
}

enum FrameWork {
    ClearSlots(Vec<usize>),
    GuardFailureEnd(Span),
    CleanupGroup(Box<CleanupGroup>),
    CleanupBoundary(CleanupActionGuard),
    Discard(Box<DiscardState>),
    // A lexical expression retains its destination across producer suspension.
    // Its statement scope owns defers; this boundary consumes only the body value.
    ExpressionBoundary(Box<WorkExpressionBoundaryState>),
    CompCleanup(CompStreams),
    Statements {
        cursor: StatementCursor,
        complete_call: bool,
        scope_id: Option<u64>,
    },
    Expr(WorkExprState),
    Assertion(Box<FrameAssertionState>),
    Value(WorkValueState),
    ForScalars {
        target: Box<LoweredCompTarget>,
        cursor: LoweredScalarCursor,
        body: u32,
        span: Span,
    },
    /// A `for` over a range the verifier proved countable in place: the next
    /// item and how many remain, as the range stream would yield them.
    ForRange {
        slot: usize,
        next: i64,
        remaining: u64,
        descending: bool,
        body: u32,
        span: Span,
    },
    ForMap {
        target: Box<LoweredCompTarget>,
        cursor: LoweredMapCursor,
        body: u32,
        span: Span,
    },
    ForItems {
        target: Box<LoweredCompTarget>,
        items: LoweredListItems,
        index: usize,
        body: u32,
        span: Span,
    },
    /// A loop over a script producer: each step pulls one item and re-arms
    /// itself, so the loop never holds the whole stream.
    ForStream(WorkForStreamState),
    ForWorkList(Box<WorkForWorkListState>),
    ForPipeline {
        binding: Box<PipelineLoopBinding>,
        pipeline: Box<IndexedSerialPipeline>,
        body: u32,
        span: Span,
    },
    StageValue(Box<WorkStageValueState>),
    ForStrLines {
        slot: usize,
        text: LoweredValue,
        cursor: usize,
        line_count: u32,
        body: u32,
        span: Span,
    },
    While {
        condition: u32,
        body: u32,
        span: Span,
    },
    Loop {
        body: u32,
        span: Span,
        completion: Option<Box<FrameContinuation>>,
    },
    PatternWhile {
        condition: u32,
        body: u32,
        captures: Vec<usize>,
        span: Span,
    },
    Finish(StmtFlow),
    FinishError,
}

impl FrameWork {
    fn is_context_scope(&self) -> bool {
        matches!(
            self,
            Self::ExpressionBoundary(state) if matches!(state.policy, ExpressionBoundaryPolicy::Scope(_))
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum FrameOwner {
    Function(LoweredFunctionKey, CallableKind),
    Block {
        owns_scope: bool,
        outer_scope: u64,
    },
}

/// A function frame owns its slots. A block frame borrows the recursive
/// evaluator's, so their contents and address never move, and state keyed by
/// that address (root publication, context-scope locals) stays valid.
pub(super) enum FrameSlots<'p> {
    Owned(Vec<LoweredValue>),
    Lent(&'p mut [LoweredValue]),
}

impl std::ops::Deref for FrameSlots<'_> {
    type Target = [LoweredValue];

    fn deref(&self) -> &[LoweredValue] {
        match self {
            Self::Owned(slots) => slots,
            Self::Lent(slots) => slots,
        }
    }
}

impl std::ops::DerefMut for FrameSlots<'_> {
    fn deref_mut(&mut self) -> &mut [LoweredValue] {
        match self {
            Self::Owned(slots) => slots,
            Self::Lent(slots) => slots,
        }
    }
}

/// How many function calls may be open at once.
///
/// Call frames live on the heap, so recursion that never ends would
/// otherwise run until memory does. An open call of a small function holds
/// about 2.4 KiB, so the limit bounds a runaway recursion at roughly a
/// quarter of a gibibyte, and reaching it takes about a second in an
/// unoptimized build. It is five times the deepest recursion over data the
/// small-stack tests make (20,000 calls); raising it costs memory in
/// proportion and nothing else, because a call's cost does not depend on
/// how many are open.
pub(in crate::runtime::eval) const MAX_CALL_DEPTH: usize = 100_000;

/// The longest text the fast pattern routes match in one piece. A longer one
/// takes the search that polls for a deadline or a signal.
const UNPOLLED_MATCH_BYTES: usize = 64 * 1024;

// Each nested machine adds native stack frames; ordinary script calls stay
// on the machine's heap stack and retain their separate call-depth limit.
const MAX_FRAME_MACHINE_DEPTH: usize = 32;

// Owning the counter leaves the evaluator available to the machine and
// restores its depth even when execution fails or unwinds a panic.
pub(super) struct FrameMachineGuard(Arc<AtomicUsize>);

impl Drop for FrameMachineGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// How many of the open calls a `stack-overflow` error names before the call
/// that was refused.
const STACK_OVERFLOW_PATH_CALLS: usize = 5;

enum CallArguments {
    Values(Vec<LoweredValue>),
    Slots(Vec<LoweredValue>),
}

pub(super) struct CallFrame<'p> {
    pub(super) owner: FrameOwner,
    /// Whether this frame is a stream producer, whose body ends by falling off
    /// the end of its statements rather than by returning.
    pub(super) producer: bool,
    /// Whether the body was discarded for cancellation. A cancelled frame
    /// replays only cleanup: retained expression boundaries restore their
    /// context scopes and deliver no value to the continuations, which are
    /// body computation rather than cleanup.
    cancelled: bool,
    pub(super) scope_id: u64,
    pub(super) execution: FullExecution<'p>,
    applications: PreparedInvocationBindings,
    last_instantiation: Option<InstantiatedCall>,
    namespace_guards: Option<Box<FrameNamespaceGuards>>,
    pub(super) slots: FrameSlots<'p>,
    pub(super) slot_scopes: Vec<u64>,
    pub(super) call_span: Span,
    pub(super) definition_span: Span,
    work: Vec<FrameWork>,
    pub(super) defers: Vec<RegisteredDefer>,
    pub(super) block_scopes: Vec<u64>,
    block_defer_offsets: Vec<usize>,
    return_to: Option<Box<FrameContinuation>>,
}

struct FrameNamespaceGuards {
    binding_namespace: Option<BindingNamespaceLease>,
    /// Keeps a cross-program frame's interned names current through cleanup.
    _symbol_owner: Option<crate::symbol::SymbolOwnerGuard>,
}

impl FrameNamespaceGuards {
    fn new(binding: Option<BindingNamespaceLease>, symbols: Option<crate::symbol::SymbolOwnerGuard>) -> Option<Box<Self>> {
        if binding.is_none() && symbols.is_none() { return None; }
        Some(Box::new(Self { binding_namespace: binding, _symbol_owner: symbols }))
    }
}

struct InstantiatedCall {
    instruction: u32,
    target: usize,
    bindings: PreparedInvocationBindings,
}

impl CallFrame<'_> {
    fn holds_binding_namespace(&self, namespace: u64) -> bool {
        self.namespace_guards.as_ref().is_some_and(|guards| {
            guards
                .binding_namespace
                .as_ref()
                .is_some_and(|lease| lease.namespace() == namespace)
        })
    }

    fn instantiate_call(&mut self, instruction: u32, target: usize, span: Span) -> Result<PreparedInvocationBindings, RuntimeError> {
        if let Some(last) = &self.last_instantiation
            && last.instruction == instruction && last.target == target
        {
            return Ok(last.bindings.clone());
        }
        let bindings = self.execution.program().invocation_applications(instruction, target, &self.applications)
            .map_err(|error| indexed_error(error, span))?;
        self.last_instantiation = Some(InstantiatedCall { instruction, target, bindings: bindings.clone() });
        Ok(bindings)
    }
}

enum ProducerSuspension {
    Yielded(LoweredValue),
    Delegated { value: LoweredValue, span: Span },
}

pub(super) struct ExplicitFrames<'a, 'p> {
    evaluator: &'a mut Evaluator,
    program: &'p FullProgram,
    cli_entry: Option<Box<crate::modules::cli::PreparedSignatureCli>>,
    /// Inline room for one frame: a block run for the recursive evaluator
    /// usually never calls, so it does not allocate a call stack.
    calls: smallvec::SmallVec<[CallFrame<'p>; 1]>,
    result: Option<Result<LoweredValue, RuntimeError>>,
    pending_error: Option<RuntimeError>,
    /// The yielded item or delegation source, with the remaining work saved
    /// on the frame's stack until its consumer requests another item.
    suspended: Option<ProducerSuspension>,
    /// A finished block frame's statement flow.
    block_flow: Option<StmtFlow>,
    /// An upper bound on the `ctx` boundaries open in `calls`, and zero when
    /// there are none. Cleanup collects the open contexts each time a frame
    /// discards work, which every `return` does; without this bound it would
    /// read the work of every open call to find them, so a call would cost
    /// time in proportion to the calls already open. Counted where a
    /// boundary enters a frame, lowered where one is seen to leave, and
    /// corrected by any collection that finds fewer.
    open_context_boundaries: usize,
    pipeline_frame_bound: usize,
    /// While a block the driver runs hands a statement to frames: the
    /// statement, then the row each open block resumes at, innermost first.
    hand_off: smallvec::SmallVec<[u32; 4]>,
    /// The `Call` row the driver stopped at: its statement is started, and
    /// frames evaluate only its call operand.
    pending_call: Option<PendingCall>,
    /// Whether the innermost frame is a leaf call, and the flow its body left
    /// with once it has.
    leaf: Option<Option<StmtFlow>>,
}

/// A function frame that has left the machine.
struct ClosedCall {
    value: Result<LoweredValue, RuntimeError>,
    return_to: Option<Box<FrameContinuation>>,
    call_span: Span,
}

struct ResolvedCall<'p> {
    applications: PreparedInvocationBindings,
    program: ProgramOwner<'p>,
    function: LoweredFunctionKey,
    kind: CallableKind,
    index: usize,
}

struct StreamConsumerGuard<'a> {
    evaluator: &'a mut Evaluator,
    previous: Option<usize>,
}

impl<'a> StreamConsumerGuard<'a> {
    fn new(evaluator: &'a mut Evaluator, program: usize) -> Self {
        let previous = evaluator.stream_consumer_program.replace(program);
        Self { evaluator, previous }
    }
}

impl std::ops::Deref for StreamConsumerGuard<'_> {
    type Target = Evaluator;
    fn deref(&self) -> &Self::Target { self.evaluator }
}
impl std::ops::DerefMut for StreamConsumerGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target { self.evaluator }
}
impl Drop for StreamConsumerGuard<'_> {
    fn drop(&mut self) { self.evaluator.stream_consumer_program = self.previous; }
}

/// How many `ctx` boundaries a frame's work holds.
fn context_boundaries(work: &[FrameWork]) -> usize {
    work.iter()
        .filter(|work| {
            matches!(
                work,
                FrameWork::ExpressionBoundary(state) if matches!(state.policy, ExpressionBoundaryPolicy::Context(_))
            )
        })
        .count()
}

// The value-binding frame paths differ only in executable ownership and in
// when their verified target is resolved. Keep their shared machine setup in
// one executor while preserving the ordinary call's post-binding lookup.
enum ValueFrameEntry<'p> {
    Root {
        program: &'p Arc<FullProgram>,
        invocation: PreparedInvocationBindings,
    },
    #[cfg(feature = "native-lex")]
    Boundary {
        program: &'p FullProgram,
        index: usize,
    },
}

impl Evaluator {
    pub(super) fn enter_frame_machine(&self, span: Span) -> Result<FrameMachineGuard, RuntimeError> {
        if self.frame_machine_depth.fetch_add(1, Ordering::Relaxed) >= MAX_FRAME_MACHINE_DEPTH {
            self.frame_machine_depth.fetch_sub(1, Ordering::Relaxed);
            return Err(RuntimeError::new(
                "stack-overflow",
                format!("more than {MAX_FRAME_MACHINE_DEPTH} frame machines are open"),
            )
            .with_span(span));
        }
        Ok(FrameMachineGuard(Arc::clone(&self.frame_machine_depth)))
    }

    pub(super) fn indexed_frames_supported(
        &self,
        view: FullFunctionView<'_>,
        span: Span,
    ) -> Result<bool, RuntimeError> {
        Ok(view.callable_kind().map_err(|error| indexed_error(error, span))? != crate::sema::types::CallableKind::Stream)
    }

    pub(in crate::runtime::eval) fn eval_indexed_with_invocation(
        &mut self, program: &Arc<FullProgram>, function: LoweredFunctionKey, kind: CallableKind,
        values: Vec<LoweredValue>, invocation: PreparedInvocationBindings, call_span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        if kind == CallableKind::Stream {
            let view = program.function_view(function, kind).map_err(|error| indexed_error(error, call_span))?
                .ok_or_else(|| RuntimeError::new("indexed-ir", "stream callable target is absent").with_span(call_span))?;
            return self.eval_indexed_call_at(program, function, kind, view.index(), &values, invocation, call_span);
        }
        let _machine = self.enter_frame_machine(call_span)?;
        let _symbols = program.symbol_owner().enter();
        self.run_indexed_value_frames(
            ValueFrameEntry::Root { program, invocation }, function, kind, values, call_span,
        )
    }

    fn run_indexed_value_frames<'p>(
        &mut self,
        entry: ValueFrameEntry<'p>,
        function: LoweredFunctionKey,
        kind: CallableKind,
        values: Vec<LoweredValue>,
        call_span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let (program, owner, boundary_index, invocation) = match entry {
            ValueFrameEntry::Root { program, invocation } =>
                (program.as_ref(), ProgramOwner::Root(program), None, Some(invocation)),
            #[cfg(feature = "native-lex")]
            ValueFrameEntry::Boundary { program, index } =>
                (program, ProgramOwner::Borrowed(program), Some(index), None),
        };
        let mut frames = ExplicitFrames::new(self, program);
        frames.push_call(function, kind, values, call_span, None)?;
        let index = match boundary_index {
            Some(index) => index,
            None => program.function_view(function, kind).map_err(|error| indexed_error(error, call_span))?
                .ok_or_else(|| RuntimeError::new("indexed-ir", "call target is absent").with_span(call_span))?
                .index(),
        };
        let frame = frames.calls.last_mut().expect("a prepared call creates its frame");
        frame.execution = FullExecution::for_function(owner, index)
            .map_err(|error| indexed_error(error, call_span))?;
        if let Some(invocation) = invocation {
            frame.applications = invocation;
        }
        frames.run()
    }

    /// Runs the function at an index for compiled code that crossed a verified boundary.
    /// The call is an ordinary interpreter call: its frame, defers, checkpoints and depth limit
    /// are the interpreter's, with one boundary frame added to the logical call stack.
    #[cfg(feature = "native-lex")]
    pub(in crate::runtime::eval) fn eval_indexed_boundary(
        &mut self,
        program: &FullProgram,
        index: usize,
        values: Vec<LoweredValue>,
        call_span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let _machine = self.enter_frame_machine(call_span)?;
        let _symbols = program.symbol_owner().enter();
        let (function, kind) = program.function_identity(index).map_err(|error| indexed_error(error, call_span))?;
        if kind == CallableKind::Stream {
            return Err(RuntimeError::new("native-boundary", "a stream producer has no interpreted boundary").with_span(call_span));
        }
        let view = program.function_view_at(index)
            .ok_or_else(|| RuntimeError::new("native-boundary", format!("call target {index} is absent")).with_span(call_span))?;
        if view.callable_kind().map_err(|error| indexed_error(error, call_span))? != kind {
            return Err(RuntimeError::new("native-boundary", "call target kind disagrees with its executable owner").with_span(call_span));
        }
        self.run_indexed_value_frames(
            ValueFrameEntry::Boundary { program, index: view.index() }, function, kind, values, call_span,
        )
    }

    pub(super) fn eval_indexed_with_frame_slots(
        &mut self,
        program: &Arc<FullProgram>,
        function: LoweredFunctionKey,
        kind: CallableKind,
        slots: Vec<LoweredValue>,
        cli_entry: Option<Box<crate::modules::cli::PreparedSignatureCli>>,
        invocation: PreparedInvocationBindings,
        call_span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let _machine = self.enter_frame_machine(call_span)?;
        let mut frames = ExplicitFrames::new(self, program);
        frames.push_call_with_slots(function, kind, slots, call_span, None)?;
        let view = program.function_view(function, kind).map_err(|error| indexed_error(error, call_span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "call target is absent").with_span(call_span))?;
        let frame = frames.calls.last_mut().expect("a prepared call creates its frame");
        frame.execution = FullExecution::for_function(ProgramOwner::Root(program), view.index())
                .map_err(|error| indexed_error(error, call_span))?;
        frame.applications = invocation;
        frames.cli_entry = cli_entry;
        frames.run()
    }

    /// Runs a statement block for the recursive evaluator, in a scope of its own.
    pub(super) fn eval_indexed_statement_block(
        &mut self,
        execution: &FullExecution<'_>,
        applications: Option<&PreparedInvocationBindings>,
        block: u32,
        slots: &mut [LoweredValue],
        span: Span,
    ) -> Result<StmtFlow, RuntimeError> {
        let cursor = StatementCursor::block(execution, block, span)?;
        let work = FrameWork::Statements {
            cursor,
            complete_call: true,
            scope_id: None,
        };
        self.eval_indexed_work_with_frames(execution, applications, work, true, slots, span)
    }

    /// Runs one top-level statement in the script's scope.
    pub(super) fn eval_indexed_top_level_statement(
        &mut self,
        execution: &FullExecution<'_>,
        statement: u32,
        slots: &mut [LoweredValue],
        span: Span,
    ) -> Result<StmtFlow, RuntimeError> {
        let work = FrameWork::Statements {
            cursor: StatementCursor::single(statement),
            complete_call: true,
            scope_id: None,
        };
        self.eval_indexed_work_with_frames(execution, None, work, false, slots, span)
    }

    /// Evaluates one expression for the recursive evaluator, in its scope.
    pub(super) fn eval_indexed_expr_with_frames(
        &mut self,
        execution: &FullExecution<'_>,
        applications: Option<&PreparedInvocationBindings>,
        instruction: u32,
        slots: &mut [LoweredValue],
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let work = FrameWork::Expr(WorkExprState {
            instruction,
            span,
            next: FrameContinuation::BlockValue {
                transfers_resource: false,
            },
        });
        Ok(
            match self.eval_indexed_work_with_frames(execution, applications, work, false, slots, span)? {
                StmtFlow::Value(value) => ControlFlow::Continue(value),
                flow => self.preserve_lexical_expression_flow(flow),
            },
        )
    }

    /// Statements have one implementation, on the frames, whoever runs them.
    fn eval_indexed_work_with_frames(
        &mut self,
        execution: &FullExecution<'_>,
        applications: Option<&PreparedInvocationBindings>,
        first: FrameWork,
        owns_scope: bool,
        slots: &mut [LoweredValue],
        span: Span,
    ) -> Result<StmtFlow, RuntimeError> {
        let _machine = self.enter_frame_machine(span)?;
        let Some(program) = self.indexed_program.clone() else {
            return Err(
                RuntimeError::new("indexed-ir", "statement block has no indexed program")
                    .with_span(span),
            );
        };
        let outer_scope = self.current_scope_id();
        let scope_id = if owns_scope {
            self.enter_owned_host_scope()
        } else {
            outer_scope
        };
        let slot_scopes = self.frame_scratch.take_slot_scopes(0, outer_scope);
        let mut work = self.frame_scratch.take_work();
        work.push(first);
        let open_context_boundaries = context_boundaries(&work);
        let pipeline_frame_bound = usize::from(work.iter().any(|work| matches!(work, FrameWork::ForPipeline { .. } | FrameWork::StageValue(_))));
        let mut frames = ExplicitFrames::new(self, &program);
        frames.open_context_boundaries = open_context_boundaries;
        frames.pipeline_frame_bound = pipeline_frame_bound;
        frames.calls.push(CallFrame {
            owner: FrameOwner::Block {
                owns_scope,
                outer_scope,
            },
            producer: false,
            cancelled: false,
            scope_id,
            execution: execution.thread_local(),
            applications: applications.cloned().unwrap_or_default(),
            last_instantiation: None,
            namespace_guards: None,
            slots: FrameSlots::Lent(slots),
            slot_scopes,
            call_span: span,
            definition_span: span,
            work,
            defers: Vec::new(),
            block_scopes: Vec::new(),
            block_defer_offsets: Vec::new(),
            return_to: None,
        });
        let result = frames.run();
        let flow = frames.block_flow.take();
        result.map(|_| flow.expect("a finished block frame reports its flow"))
    }
}

fn context_assignment_escape(span: Span) -> RuntimeError {
    RuntimeError::new(
        "context-scope-escape",
        "a live producer or host handle cannot escape through an outer assignment",
    )
    .with_span(span)
}

/// The slot a receiver instruction reads, when it reads exactly one.
fn indexed_slot_read(
    execution: &FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<Option<usize>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    if tag != FullTag::ExprParam {
        return Ok(None);
    }
    let ExprView::Param(slot) =
        ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("parameter tag has a typed parameter view")
    };
    Ok(Some(slot))
}

fn indexed_call_arguments<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, LoweredCallArg>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    let view = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?;
    let args = match view {
        ExprView::Call { args, .. }
        | ExprView::DirectPureCall { args, .. }
        | ExprView::ExternalCall { args, .. }
        | ExprView::DynamicCall { args, .. }
        | ExprView::SelfCall { args, .. }
        | ExprView::TypedCall { args, .. } => args,
        _ => unreachable!("call instruction has a typed call argument list"),
    };
    Ok(args)
}

struct ExprWrappers {
    stream_contract: Option<Arc<crate::runtime::eval::PreparedStreamContract>>,
    scheme_callable: bool,
}

impl ExprWrappers {
    fn is_empty(&self) -> bool {
        self.stream_contract.is_none() && !self.scheme_callable
    }

    fn wrap(self, instruction: u32, span: Span, next: FrameContinuation) -> FrameContinuation {
        let next = match self.stream_contract {
            Some(contract) => FrameContinuation::StreamContract { contract, span, next: Box::new(next) },
            None => next,
        };
        if self.scheme_callable {
            FrameContinuation::SchemeCallable { instruction, span, next: Box::new(next) }
        } else {
            next
        }
    }
}

enum InlineOperand {
    Pending,
    Value(LoweredValue),
    Escaped,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum SlotStore {
    Stored,
    Escaped,
    Pending,
}

enum BlockRun {
    Completed,
    Continued,
    Left,
    /// A nested block stopped before a statement for frames; `hand_off`
    /// holds the statement and the rows to resume.
    HandOff,
}

/// A `Call` row whose in-place evaluation was pending: the driver pushes its
/// operand with the continuation that stores the value, and the driver
/// resumes at the next row once it has.
#[derive(Clone, Copy)]
struct PendingCall {
    store: CallStore,
    slot: usize,
    op: AssignOp,
    value: u32,
    span: Span,
}

impl PendingCall {
    fn assignment(self, singleton: bool) -> FrameContinuation {
        FrameContinuation::Assign(AssignState {
            root_prefix: None,
            slot: self.slot,
            op: self.op,
            singleton,
            check: None,
            span: self.span,
            transfers_resource: false,
        })
    }
}

/// Where a run of rows entered: a nested block of a row, the body the
/// driver started, or a block record frames resumed.
#[derive(Clone, Copy)]
enum HandOffEntry {
    Nested,
    Block,
    Record,
}

fn call_argument_at(
    execution: &FullExecution<'_>,
    instruction: u32,
    position: CallArgumentPosition,
    span: Span,
) -> Result<Option<(CallArgumentOperand, CallArgumentPosition)>, RuntimeError> {
    let mut args = indexed_call_arguments(execution, instruction, span)?;
    args.resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let argument = args
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?;
    let position = args.position();
    Ok(argument.map(|argument| (call_argument_operand(argument), position)))
}

fn call_argument_operand(argument: CallArgView<'_>) -> CallArgumentOperand {
    match argument {
        CallArgView::Default(slot) => CallArgumentOperand::Default(slot),
        CallArgView::Single(instruction) => CallArgumentOperand::Expression {
            instruction: instruction.raw(),
            mode: CallArgumentMode::Single,
        },
        CallArgView::Splice(instruction) => CallArgumentOperand::Expression {
            instruction: instruction.raw(),
            mode: CallArgumentMode::Splice,
        },
    }
}

fn indexed_method_arguments<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, BuildExprId>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    let ExprView::Method { args, .. } = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("method instruction has a typed argument list")
    };
    Ok(args)
}

fn method_argument_at(
    execution: &FullExecution<'_>,
    instruction: u32,
    position: MethodArgumentPosition,
    span: Span,
) -> Result<Option<(u32, MethodArgumentPosition)>, RuntimeError> {
    let mut args = indexed_method_arguments(execution, instruction, span)?;
    args.resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let argument = args
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?;
    let position = args.position();
    Ok(argument.map(|argument| (argument.raw(), position)))
}

fn indexed_module_arguments<'e>(
    execution: &'e FullExecution<'_>,
    instruction: u32,
    span: Span,
) -> Result<ListView<'e, Option<BuildExprId>>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
    let ExprView::ModuleCall { args, .. } = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("module call has a typed argument list")
    };
    Ok(args)
}

fn module_argument_at(
    execution: &FullExecution<'_>,
    instruction: u32,
    position: ModuleArgumentPosition,
    span: Span,
) -> Result<Option<(Option<u32>, ModuleArgumentPosition)>, RuntimeError> {
    let mut args = indexed_module_arguments(execution, instruction, span)?;
    args.resume(position)
        .map_err(|error| indexed_error(error, span))?;
    let argument = args
        .next()
        .transpose()
        .map_err(|error| indexed_error(error, span))?;
    let position = args.position();
    Ok(argument.map(|argument| (argument.map(|id| id.raw()), position)))
}

/// Take a receiver out of the slot it was read from, when that slot still holds
/// the same container and nothing else has replaced it.
///
/// The receiver was evaluated before the arguments, and an argument may have
/// assigned to that slot in the meantime; the slot's current value is what the
/// statement stores, so the take only happens while the slot still holds the
/// very value the receiver came from.
fn take_consumed_receiver(
    evaluator: &Evaluator,
    retain_prefix: impl FnOnce(RootPrefix),
    slots: &mut [LoweredValue],
    consume: Option<usize>,
    receiver: LoweredValue,
    arguments: &[LoweredValue],
) -> LoweredValue {
    let Some(slot) = consume else {
        return receiver;
    };
    if !slots
        .get(slot)
        .is_some_and(|current| super::lowered_shares_backing(current, &receiver))
    {
        return receiver;
    }
    if evaluator.indexed_root_binds(slots, slot) {
        let same_domain = |first: Option<&crate::map_key::MapKey>, key: &LoweredValue| {
            crate::runtime::eval::lowered_ops::lowered_scalar_key_ref(key)
                .is_some_and(|key| first.is_none_or(|first| first.as_ref().same_domain(key)))
        };
        return match (receiver, arguments) {
            (LoweredValue::SharedList(items), _) => {
                retain_prefix(RootPrefix::List(items));
                LoweredValue::List(Vec::new())
            }
            (LoweredValue::DenseList(_), _) => {
                std::mem::replace(&mut slots[slot], LoweredValue::Unit)
            }
            (LoweredValue::Map(entries), [key, _]) if same_domain(entries.keys().next(), key) => {
                retain_prefix(RootPrefix::Map(entries));
                LoweredValue::Map(Arc::default())
            }
            (LoweredValue::Set(elements), [element]) if same_domain(elements.first(), element) => {
                retain_prefix(RootPrefix::Set(elements));
                LoweredValue::Set(Arc::default())
            }
            (receiver, _) => receiver,
        };
    }
    std::mem::replace(&mut slots[slot], LoweredValue::Unit)
}

fn assignment_root_prefix(next: &mut FrameContinuation) -> impl FnOnce(RootPrefix) + '_ {
    move |prefix| {
        let FrameContinuation::Assign(state) = next else { unreachable!("a consumed operand has an assignment destination") };
        state.root_prefix = Some(prefix);
    }
}

/// Take the left operand of `x = x + rhs` out of `x` once the right operand is
/// known to be a list, so the sum appends in place instead of copying `x`.
///
/// Only a list sum with a list is infallible, so the slot is never left empty
/// by a failing operation.
fn take_consumed_list_operand(
    evaluator: &Evaluator,
    retain_prefix: impl FnOnce(RootPrefix),
    slots: &mut [LoweredValue],
    consume: Option<usize>,
    left: LoweredValue,
    right: &LoweredValue,
) -> LoweredValue {
    if matches!(left, LoweredValue::SharedList(_) | LoweredValue::DenseList(_))
        && matches!(
            right,
            LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_)
        )
    {
        take_consumed_receiver(evaluator, retain_prefix, slots, consume, left, &[])
    } else {
        left
    }
}

/// What one pull of a producer did.
pub(super) enum ProducerStep {
    /// The body reached a `yield`; the value is the pulled item and the frame
    /// state is the continuation.
    Yielded {
        value: LoweredValue,
        state: ProducerFrameState,
    },
    /// The parent pauses while this source supplies elements to its consumer.
    Delegated {
        value: LoweredValue,
        span: Span,
        state: ProducerFrameState,
    },
    /// The body ended, propagated an error, or returned a stream.
    Finished(Result<LoweredValue, RuntimeError>),
}

/// Reusable vectors for frame work and scoped frame state.
#[derive(Default)]
pub(in crate::runtime::eval) struct FrameScratch {
    work: Vec<Vec<FrameWork>>,
    slot_scopes: Vec<Vec<u64>>,
    continuations: Vec<Box<FrameContinuation>>,
    empty_applications: PreparedInvocationBindings,
    /// A frame's block scopes and their defer offsets, taken when the frame
    /// opens its first block.
    block_stacks: Vec<(Vec<u64>, Vec<usize>)>,
}

impl FrameScratch {
    const POOL_CAP: usize = 32;

    fn take_continuation(&mut self, next: FrameContinuation) -> Box<FrameContinuation> {
        if let Some(mut storage) = self.continuations.pop() {
            *storage = next;
            storage
        } else {
            Box::new(next)
        }
    }

    fn recycle_continuation(&mut self, mut storage: Box<FrameContinuation>, span: Span) -> FrameContinuation {
        let next = std::mem::replace(&mut *storage, FrameContinuation::Discard(span));
        if self.continuations.len() < Self::POOL_CAP {
            self.continuations.push(storage);
        }
        next
    }

    fn take_work(&mut self) -> Vec<FrameWork> {
        self.work.pop().unwrap_or_default()
    }

    fn take_slot_scopes(&mut self, len: usize, fill: u64) -> Vec<u64> {
        let mut scopes = self.slot_scopes.pop().unwrap_or_default();
        scopes.clear();
        scopes.resize(len, fill);
        scopes
    }

    fn take_block_stacks(&mut self) -> (Vec<u64>, Vec<usize>) {
        self.block_stacks.pop().unwrap_or_default()
    }

    /// Returns a finished frame's vectors to the pools, cleared for reuse.
    pub(super) fn recycle(&mut self, call: &mut CallFrame<'_>) {
        call.work.clear();
        if self.work.len() < Self::POOL_CAP {
            self.work.push(std::mem::take(&mut call.work));
        }
        call.slot_scopes.clear();
        if self.slot_scopes.len() < Self::POOL_CAP {
            self.slot_scopes.push(std::mem::take(&mut call.slot_scopes));
        }
    }

    /// Returns a leaf frame's one pooled vector.
    fn recycle_slot_scopes(&mut self, call: &mut CallFrame<'_>) {
        if self.slot_scopes.len() < Self::POOL_CAP {
            self.slot_scopes.push(std::mem::take(&mut call.slot_scopes));
        }
    }

    /// Returns a frame's block stacks once its block scopes have exited.
    fn recycle_block_stacks(&mut self, call: &mut CallFrame<'_>) {
        if call.block_scopes.capacity() == 0 || self.block_stacks.len() >= Self::POOL_CAP {
            return;
        }
        call.block_scopes.clear();
        call.block_defer_offsets.clear();
        self.block_stacks.push((
            std::mem::take(&mut call.block_scopes),
            std::mem::take(&mut call.block_defer_offsets),
        ));
    }
}

/// A suspended producer frame, without the borrow that ties it to a program.
///
/// The fields stay private to the frame engine: the producer module starts a
/// body's scope, discards a body's remaining work, and moves the state between
/// pulls, but never reaches into the machine's own bookkeeping.
pub(super) struct ProducerFrameState {
    applications: PreparedInvocationBindings,
    work: Vec<FrameWork>,
    slots: Vec<LoweredValue>,
    slot_scopes: Vec<u64>,
    defers: Vec<RegisteredDefer>,
    block_scopes: Vec<u64>,
    block_defer_offsets: Vec<usize>,
    scope_id: u64,
}

impl ProducerFrameState {
    /// The state of a producer whose body has not run yet.
    pub(super) fn begin_body(cursor: StatementCursor, slots: Vec<LoweredValue>, applications: PreparedInvocationBindings) -> Self {
        Self {
            applications,
            work: vec![FrameWork::Statements {
                cursor,
                complete_call: true,
                scope_id: None,
            }],
            slots,
            slot_scopes: Vec::new(),
            defers: Vec::new(),
            block_scopes: Vec::new(),
            block_defer_offsets: Vec::new(),
            scope_id: 0,
        }
    }

    pub(super) fn hydrate_captures(
        &mut self,
        evaluator: &Evaluator,
        header: &FunctionHeader,
        span: Span,
    ) -> Result<(), RuntimeError> {
        for (slot, value) in evaluator.lowered_capture_values(header, span)? {
            self.slots[slot] = value;
        }
        Ok(())
    }

    /// The scopes the body has open: its call scope, then its live blocks.
    ///
    /// A suspended producer's scopes are detached from the evaluator's stack
    /// while the consumer runs and reattached for each pull, which keeps the
    /// stack in the order the frame engine expects: a block may only be closed
    /// while it is innermost.
    pub(super) fn open_scopes(&self) -> Vec<u64> {
        let mut scopes = Vec::with_capacity(1 + self.block_scopes.len());
        scopes.push(self.scope_id);
        scopes.extend(self.block_scopes.iter().copied());
        scopes
    }

    pub(super) fn suspend_context(&mut self, evaluator: &mut Evaluator) {
        ScopeRestores::outermost(&mut self.work).swap(evaluator);
    }

    pub(super) fn suspended_context(&mut self) -> Option<crate::runtime::eval::ScopedProducerContext> {
        let restores = ScopeRestores::outermost(&mut self.work);
        restores.has_scope.then(|| crate::runtime::eval::ScopedProducerContext {
            cwd: restores.cwd.as_deref().cloned(),
            env: restores.env.as_deref().cloned(),
        })
    }

    pub(super) fn replace_suspended_context(&mut self, context: crate::runtime::eval::ScopedProducerContext) {
        let restores = ScopeRestores::outermost(&mut self.work);
        if let Some((slot, cwd)) = restores.cwd.zip(context.cwd) {
            *slot = cwd;
        }
        if let Some((slot, env)) = restores.env.zip(context.env) {
            *slot = env;
        }
    }

    pub(super) fn owned_scope_id(&self) -> u64 { self.scope_id }

    /// Visit every value retained between pulls so escaping producers keep
    /// ownership of resources in both slots and unfinished work.
    pub(super) fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        for slot in &self.slots {
            visit_retained_lowered_value(slot, visitor);
        }
        for work in &self.work {
            match work {
                FrameWork::ClearSlots(_)
                | FrameWork::GuardFailureEnd(_)
                | FrameWork::CleanupBoundary(_) => {}
                FrameWork::CleanupGroup(group) => group.visit_retained_values(visitor),
                FrameWork::Discard(state) => state.visit_retained_values(visitor),
                FrameWork::ExpressionBoundary(state) => {
                    let WorkExpressionBoundaryState { policy, next } = &**state;
                    if let ExpressionBoundaryPolicy::Retry(state) = policy {
                        state.visit_retained_values(visitor);
                    }
                    next.visit_retained_values(visitor);
                }
                FrameWork::Expr(state) => { let WorkExprState { next, .. } = state; {
                    next.visit_retained_values(visitor);
                } }
                FrameWork::CompCleanup(streams) => {
                    for stream in streams
                        .lock()
                        .expect("comprehension stream state poisoned")
                        .iter()
                        .flatten()
                    {
                        visitor(crate::runtime::eval::RetainedValueRef::Stream(&stream.0));
                    }
                }
                FrameWork::Statements { .. }
                | FrameWork::ForScalars { .. }
                | FrameWork::ForRange { .. }
                | FrameWork::While { .. }
                | FrameWork::PatternWhile { .. }
                | FrameWork::FinishError => {}
                FrameWork::Loop { completion, .. } => {
                    if let Some(next) = completion {
                        next.visit_retained_values(visitor);
                    }
                }
                FrameWork::Assertion(state) => state.visit_retained_values(visitor),
                FrameWork::Value(state) => { let WorkValueState { value, next } = state; {
                    match value {
                        FrameValue::Value(value) | FrameValue::Break(value) => {
                            visit_retained_lowered_value(value, visitor);
                        }
                    }
                    next.visit_retained_values(visitor);
                } }
                FrameWork::ForMap { cursor, .. } => cursor.visit_retained_values(visitor),
                FrameWork::ForItems { items, .. } => items.visit_retained_values(visitor),
                FrameWork::ForStream(state) => { let WorkForStreamState { stream, .. } = state; {
                    visitor(crate::runtime::eval::RetainedValueRef::Stream(stream));
                } }
                FrameWork::ForWorkList(state) => {
                    visitor(crate::runtime::eval::RetainedValueRef::Stream(state.list.queue()));
                }
                FrameWork::ForPipeline { pipeline, .. } => {
                    pipeline.visit_retained_values(visitor);
                }
                FrameWork::StageValue(boxed) => { let WorkStageValueState {
                    pipeline,
                    next,
                    ..
                } = &**boxed; {
                    pipeline.visit_retained_values(visitor);
                    next.visit_retained_values(visitor);
                } }
                FrameWork::ForStrLines { text, .. } => {
                    visit_retained_lowered_value(text, visitor);
                }
                FrameWork::Finish(flow) => visit_retained_flow(flow, visitor),
            }
        }
    }

    /// Enters the body's call scope, so its slots belong to a live scope.
    pub(super) fn start(&mut self, scope_id: u64) {
        self.scope_id = scope_id;
        self.slot_scopes = vec![scope_id; self.slots.len()];
    }
}

impl<'p> CallFrame<'p> {
    fn function_view(&self, span: Span) -> Result<FullFunctionView<'_>, RuntimeError> {
        self.execution.owner_function().map_err(|error| indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "function frame has no function owner").with_span(span))
    }

    fn function_header(&self, span: Span) -> Result<&Arc<FunctionHeader>, RuntimeError> {
        self.function_view(span)?.header().map_err(|error| indexed_error(error, span))
    }

    /// Prepares the frame of a producer to run again. Its captures were just
    /// read from the binding store.
    pub(super) fn resume_context(&mut self, evaluator: &mut Evaluator, header: &FunctionHeader) {
        ScopeRestores::outermost(&mut self.work).swap(evaluator);
        evaluator.bind_captured_variables(&header.captures, &mut self.slots);
    }

    fn owns_scope(&self) -> bool {
        !matches!(
            self.owner,
            FrameOwner::Block {
                owns_scope: false,
                ..
            }
        )
    }

    /// The scope that owns a slot's value. A block frame records only the
    /// slots it declares; the rest belong to the scope that lent them.
    fn slot_scope(&self, slot: usize) -> u64 {
        match (self.slot_scopes.get(slot), self.owner) {
            (Some(scope), _) => *scope,
            (None, FrameOwner::Block { outer_scope, .. }) => outer_scope,
            (None, FrameOwner::Function(..)) => self.scope_id,
        }
    }

    /// Drops the body's remaining work, keeping its registered defers.
    pub(super) fn discard_body(&mut self) {
        self.cancelled = true;
        self.work.retain(|work| {
            matches!(
                work,
                FrameWork::Statements {
                    scope_id: Some(_),
                    ..
                } | FrameWork::ExpressionBoundary(_)
            )
        });
        for work in &mut self.work {
            if let FrameWork::Statements { cursor, .. } = work {
                *cursor = StatementCursor::empty();
            }
        }
        self.work.insert(
            0,
            FrameWork::Statements {
                cursor: StatementCursor::empty(),
                complete_call: true,
                scope_id: None,
            },
        );
    }

    pub(super) fn into_state(self) -> ProducerFrameState {
        ProducerFrameState {
            applications: self.applications,
            work: self.work,
            slots: match self.slots {
                FrameSlots::Owned(slots) => slots,
                FrameSlots::Lent(_) => unreachable!("a producer frame owns its slots"),
            },
            slot_scopes: self.slot_scopes,
            defers: self.defers,
            block_scopes: self.block_scopes,
            block_defer_offsets: self.block_defer_offsets,
            scope_id: self.scope_id,
        }
    }
}

/// The frame state a producer resumes from.
impl<'p> CallFrame<'p> {
    /// Rebuilds a frame from the state a previous pull suspended.
    pub(super) fn from_state(
        program: Arc<super::FullProgram>,
        function: LoweredFunctionKey,
        kind: CallableKind,
        call_span: Span,
        definition_span: Span,
        state: ProducerFrameState,
    ) -> Result<Option<Self>, super::IrVerifyError> {
        let Some(view) = program.function_view(function, kind)? else {
            return Ok(None);
        };
        let symbol_owner = Some(program.symbol_owner().enter());
        let execution = FullExecution::for_function(
            ProgramOwner::Shared(Arc::clone(&program)),
            view.index(),
        )?;
        Ok(Some(CallFrame {
            owner: FrameOwner::Function(function, kind),
            producer: true,
            cancelled: false,
            scope_id: state.scope_id,
            applications: state.applications,
            execution,
            last_instantiation: None,
            namespace_guards: FrameNamespaceGuards::new(None, symbol_owner),
            slots: FrameSlots::Owned(state.slots),
            slot_scopes: state.slot_scopes,
            call_span,
            definition_span,
            work: state.work,
            defers: state.defers,
            block_scopes: state.block_scopes,
            block_defer_offsets: state.block_defer_offsets,
            return_to: None,
        }))
    }
}

#[derive(Default)]
struct ScopeRestores<'a> {
    has_scope: bool,
    cwd: Option<&'a mut std::path::PathBuf>,
    env: Option<&'a mut crate::runtime::eval::RuntimeEnv>,
}

impl<'a> ScopeRestores<'a> {
    fn outermost(work: &'a mut [FrameWork]) -> Self {
        let mut restores = Self::default();
        for work in work {
            let FrameWork::ExpressionBoundary(state) = work else { continue; };
            let ExpressionBoundaryPolicy::Scope(restore) = &mut state.policy else { continue; };
            restores.has_scope = true;
            match restore {
                super::ContextScopeRestore::Cwd { previous, .. } if restores.cwd.is_none() => {
                    restores.cwd = Some(previous);
                }
                super::ContextScopeRestore::Env(previous) if restores.env.is_none() => {
                    restores.env = Some(previous);
                }
                _ => {}
            }
        }
        restores
    }

    fn swap(self, evaluator: &mut Evaluator) {
        if let Some(cwd) = self.cwd {
            std::mem::swap(cwd, &mut evaluator.cwd);
        }
        if let Some(env) = self.env {
            std::mem::swap(env, &mut evaluator.env);
        }
    }
}

impl<'a, 'p> ExplicitFrames<'a, 'p> {
    /// A machine over one program, with no frames of its own yet.
    pub(super) fn new(evaluator: &'a mut Evaluator, program: &'p FullProgram) -> Self {
        Self {
            evaluator,
            program,
            cli_entry: None,
            calls: smallvec::SmallVec::new(),
            result: None,
            pending_error: None,
            suspended: None,
            block_flow: None,
            open_context_boundaries: 0,
            pipeline_frame_bound: 0,
            hand_off: smallvec::SmallVec::new(),
            pending_call: None,
            leaf: None,
        }
    }

    fn run(&mut self) -> Result<LoweredValue, RuntimeError> {
        while self.result.is_none() {
            if self.suspended.take().is_some() {
                // Only a producer frame may suspend, and producers run through
                // `run_producer`; reaching this in an ordinary call means a
                // `yield` executed outside a producer.
                let span = self
                    .calls
                    .last()
                    .map(|call| call.call_span)
                    .unwrap_or_else(crate::runtime::eval::zero_span);
                return Err(
                    RuntimeError::new("control-flow", "yield outside stream producer")
                        .with_span(span),
                );
            }
            let index = self
                .calls
                .len()
                .checked_sub(1)
                .expect("active indexed frame");
            if let Err(error) = self.step(index) {
                self.begin_error_unwind(error);
            }
        }
        self.result.take().expect("indexed frame result")
    }

    /// Runs a producer frame until it yields or finishes.
    pub(super) fn run_producer(&mut self, call: CallFrame<'p>) -> ProducerStep {
        // A resumed producer brings the boundaries it was suspended inside.
        self.open_context_boundaries += context_boundaries(&call.work);
        if call.work.iter().any(|work| matches!(work, FrameWork::ForPipeline { .. } | FrameWork::StageValue(_))) {
            self.pipeline_frame_bound = self.pipeline_frame_bound.max(self.calls.len() + 1);
        }
        self.calls.push(call);
        while self.result.is_none() && self.suspended.is_none() {
            let index = self
                .calls
                .len()
                .checked_sub(1)
                .expect("active indexed frame");
            if let Err(error) = self.step(index) {
                self.begin_error_unwind(error);
            }
        }
        if let Some(suspension) = self.suspended.take() {
            let mut call = self.calls.pop().expect("suspended producer frame");
            self.evaluator.lend_root_slots(&mut call.slots);
            self.evaluator.unbind_root_slots(&call.slots);
            let state = call.into_state();
            return match suspension {
                ProducerSuspension::Yielded(value) => ProducerStep::Yielded { value, state },
                ProducerSuspension::Delegated { value, span } => {
                    ProducerStep::Delegated { value, span, state }
                }
            };
        }
        ProducerStep::Finished(self.result.take().expect("indexed frame result"))
    }

    fn step_print(&mut self, index: usize, mut state: Box<FramePrintState>) -> Result<(), RuntimeError> {
        if !state.position.is_exhausted() {
            let (instruction, position) = statement_print_argument(
                &self.calls[index].execution,
                state.statement,
                state.position,
                state.span,
            )?;
            state.position = position;
            self.push_expr(
                index,
                instruction,
                state.span,
                FrameContinuation::PrintArgument(state),
            );
            return Ok(());
        }

        let trace_name = if state.stderr { "eprint" } else { "print" };
        let kind = if state.stderr { crate::runtime::eval::SiteKind::Eprint } else { crate::runtime::eval::SiteKind::Print };
        self.evaluator.profile_enter(kind, None, Some(state.span));
        self.evaluator.trace_enter(
            TraceKind::CoreCall,
            Some(state.span),
            Some(trace_name),
            TracePayload::Core { argv: state.argv },
        );
        if state.stderr && state.flush {
            self.evaluator.flush_stderr_line(&state.line);
        } else if state.stderr {
            self.evaluator.write_stderr_line(&state.line);
        } else if state.flush {
            self.evaluator.flush_stdout_line(&state.line);
        } else {
            self.evaluator.write_stdout_line(&state.line);
        }
        self.evaluator.profile_exit();
        self.evaluator.trace_exit(
            TraceKind::CoreResult,
            Some(state.span),
            Some(trace_name),
            TracePayload::None,
        );
        if state.propagate_result {
            match self.evaluator.last_status.as_ref().and_then(|status| status.code) {
                Some(0) | None => Ok(()),
                Some(code) => {
                    self.complete_call(index, StmtFlow::Propagate(LoweredValue::Int(i64::from(code))))
                }
            }
        } else {
            Ok(())
        }
    }

    fn start_process_run(
        &mut self,
        index: usize,
        instruction: u32,
        tag: FullTag,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let (mode, segment_cursor, span) = match tag {
            FullTag::ExprRunCapture => {
                let execution = &self.calls[index].execution;
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
                let super::ExprView::RunCapture(value) =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("run capture tag has a capture view")
                };
                (ProcessExecutionMode::Capture, None, value.span)
            }
            FullTag::ExprSpawnRun => {
                let execution = &self.calls[index].execution;
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
                let super::ExprView::SpawnRun(value) =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("spawn-run tag has a spawn view")
                };
                (ProcessExecutionMode::Spawn, None, value.span)
            }
            FullTag::ExprRunPipeline => {
                let execution = &self.calls[index].execution;
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
                let super::ExprView::RunPipeline {
                    segments,
                    propagate,
                    span: pipeline_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("pipeline tag has a pipeline view")
                };
                (
                    ProcessExecutionMode::Pipeline { propagate },
                    Some(segments.position()),
                    pipeline_span,
                )
            }
            _ => unreachable!("process runner starts only run expressions"),
        };
        self.step_process_run(
            index,
            Box::new(ProcessExecutionState {
                instruction,
                tag,
                span,
                mode,
                pending: None,
                segment_cursor,
                segment_position: None,
                operands_position: None,
                invocation: ProcessInvocationBuilder::new(),
                invocations: Vec::new(),
                pipeline_head: None,
            }),
            next,
        )
    }

    fn begin_next_process_segment(
        &self,
        index: usize,
        state: &mut ProcessExecutionState,
    ) -> Result<bool, RuntimeError> {
        let position = state
            .segment_cursor
            .expect("pipeline runner retains its next segment cursor");
        let execution = &self.calls[index].execution;
        let (tag, payload) = indexed_value(
            execution.instruction_id(state.instruction),
            state.span,
        )?;
        let super::ExprView::RunPipeline { mut segments, .. } =
            super::ExprView::decode(execution, tag, payload)
                .map_err(|error| indexed_error(error, state.span))?
        else {
            unreachable!("pipeline tag has a pipeline view")
        };
        segments
            .resume(position)
            .map_err(|error| indexed_error(error, state.span))?;
        let Some(segment) = segments
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, state.span))?
        else {
            state.segment_cursor = Some(segments.position());
            return Ok(false);
        };
        state.segment_position = Some(position);
        state.segment_cursor = Some(segments.position());
        state.operands_position = Some(ProcessRunOperandsCursor::new(&segment.operands));
        Ok(true)
    }

    fn step_process_run(
        &mut self,
        index: usize,
        mut state: Box<ProcessExecutionState>,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        loop {
            if matches!(state.mode, ProcessExecutionMode::Pipeline { .. })
                && state.segment_position.is_none()
            {
                if self.begin_next_process_segment(index, &mut state)? {
                    continue;
                }
                let ProcessExecutionMode::Pipeline { propagate } = state.mode else {
                    unreachable!()
                };
                let head = state
                    .pipeline_head
                    .unwrap_or(RunKind::Plain);
                let flow = self.evaluator.apply_indexed_run_pipeline(
                    head,
                    &state.invocations,
                    propagate,
                    state.span,
                )?;
                return self.push_process_flow(index, flow, state.span, next);
            }

            let mut operands = process_run_operands(
                &self.calls[index].execution,
                state.instruction,
                state.tag,
                state.segment_position,
                state.span,
            )?;
            let cursor = state
                .operands_position
                .get_or_insert_with(|| ProcessRunOperandsCursor::new(&operands.operands));
            if let Some(operand) = cursor.next(&mut operands.operands, operands.span)? {
                let (child, descriptor, child_span) =
                    process_run_operand_expression(operand, operands.span);
                state.pending = Some(descriptor);
                self.push_expr(
                    index,
                    child,
                    child_span,
                    FrameContinuation::ProcessRun {
                        state,
                        next: Box::new(next),
                    },
                );
                return Ok(());
            }
            let invocation = std::mem::replace(
                &mut state.invocation,
                ProcessInvocationBuilder::new(),
            )
            .finish(self.evaluator);
            if matches!(state.mode, ProcessExecutionMode::Pipeline { .. }) {
                state.pipeline_head.get_or_insert(operands.kind);
                state.invocations.push(invocation);
                state.segment_position = None;
                state.operands_position = None;
                continue;
            }
            let flow = match state.mode {
                ProcessExecutionMode::Capture => {
                    let (tag, payload) = indexed_value(
                        self.calls[index]
                            .execution
                            .instruction_id(state.instruction),
                        state.span,
                    )?;
                    let super::ExprView::RunCapture(capture) = super::ExprView::decode(
                        &self.calls[index].execution,
                        tag,
                        payload,
                    )
                    .map_err(|error| indexed_error(error, state.span))?
                    else {
                        unreachable!("run capture tag has a capture view")
                    };
                    self.evaluator.apply_indexed_run_capture(
                        capture.kind,
                        invocation,
                        capture.propagate,
                        capture.assert_success,
                        capture.span,
                    )?
                }
                ProcessExecutionMode::Spawn => self.evaluator.eval_lowered_spawn_invocation(
                    invocation,
                    super::SpawnOptions::default(),
                    state.span,
                )?,
                ProcessExecutionMode::Pipeline { .. } => unreachable!(),
            };
            return self.push_process_flow(index, flow, state.span, next);
        }
    }

    fn continue_process_run(
        &mut self,
        index: usize,
        mut state: Box<ProcessExecutionState>,
        value: LoweredValue,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let operand = state
            .pending
            .take()
            .expect("run expression child has a conversion descriptor");
        match convert_process_operand(self.evaluator, operand, value)? {
            ConvertedProcessOperand::Target { value, leading } => {
                state.invocation.target = Some(value);
                state.invocation.argv.extend(leading);
            }
            ConvertedProcessOperand::Argument(items) => {
                state.invocation.argv.extend(items);
            }
            ConvertedProcessOperand::Environment { name, value } => {
                state
                    .invocation
                    .env_overlay
                    .insert(name.as_str().as_bytes().to_vec(), value);
            }
            ConvertedProcessOperand::Redirection(redirection) => {
                state.invocation.redirections.push(redirection);
            }
            ConvertedProcessOperand::Timeout(value) => {
                state.invocation.timeout = Some(std::time::Duration::from_millis(value.millis));
            }
            ConvertedProcessOperand::CpuMax(value) => {
                state.invocation.cpu_max = Some(value);
            }
            ConvertedProcessOperand::Accept(value) => {
                state.invocation.accepted_exit_codes = Some(value);
            }
        }
        self.step_process_run(index, state, next)
    }

    fn push_process_flow(
        &mut self,
        index: usize,
        mut flow: ControlFlow<LoweredValue, LoweredValue>,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        self.evaluator
            .register_returned_lowered_streams(&mut flow, span)?;
        self.push_value(
            index,
            match flow {
                ControlFlow::Continue(value) => FrameValue::Value(value),
                ControlFlow::Break(value) => FrameValue::Break(value),
            },
            next,
        );
        Ok(())
    }

    fn begin_error_unwind(&mut self, error: RuntimeError) {
        self.begin_error_unwind_traced(error, &[]);
    }

    /// A materialized map callback can finish one long host operation after a
    /// hook is armed and a signal has arrived. Give that signal its ordinary
    /// stage checkpoint before the callback's error acquires item attribution.
    /// Restrict this to the borrowed script expression frame: other frames
    /// can have a different owner for propagation, cancellation or cleanup.
    #[cold]
    fn checkpoint_materialized_map_failure(
        &mut self,
        error: &RuntimeError,
        stage_error_was_wrapped: bool,
        scalar_trace: &[ScalarCallSite],
    ) -> Option<RuntimeError> {
        if stage_error_was_wrapped || !scalar_trace.is_empty()
            || error.root_refresh_fault || error.abort.is_some() || error.within.is_some()
            || error.propagated || error.propagated_run_error.is_some() || error.enclosing_result
            || error.stream_item_attribution.is_some() || self.pending_error.is_some()
            || self.open_context_boundaries != 0 || self.pipeline_frame_bound == 0
        {
            return None;
        }
        let [call] = self.calls.as_slice() else { return None };
        if !matches!(call.owner, FrameOwner::Block { owns_scope: false, .. })
            || !matches!(&call.slots, FrameSlots::Lent(_))
            || call.producer || call.cancelled || call.return_to.is_some()
            || !call.defers.is_empty() || !call.block_scopes.is_empty()
        {
            return None;
        }
        let [FrameWork::StageValue(state)] = call.work.as_slice() else { return None };
        if !state.pipeline.pending_materialized_map_error() {
            return None;
        }
        let span = state.span;
        let ev = &*self.evaluator;
        // A lone stable Int binding can be refreshed by the ordinary checkpoint:
        // it identifies this borrowed frame, and its live value and revision agree
        // with the slot. The hook runs against a separate registration snapshot.
        // Other publication tables retain their existing unwind behavior.
        if let Some(root) = &ev.indexed_root_slots {
            if root.address != call.slots.as_ptr() as usize
                || root.caller.is_some() || !root.faults.is_empty()
                || root.scope_revision != ev.scope_write_revision
                || root.bindings.len() > call.slots.len()
            {
                return None;
            }
            let mut bindings = root.bindings.iter().enumerate()
                .filter_map(|(index, binding)| binding.as_ref().map(|binding| (index, binding)));
            let (index, binding) = bindings.next()?;
            if bindings.next().is_some() || binding.kind != LoweredType::Int
                || binding.unsettled || ev.binding_graph_edges.contains_key(binding.identity.as_ref())
            {
                return None;
            }
            let live = ev.binding_values.get(binding.identity.as_ref())?;
            if !live.mutable || live.revision != binding.write_revision
                || !matches!((&call.slots[index], &live.value),
                    (LoweredValue::Int(slot), LoweredValue::Int(value)) if slot == value)
            {
                return None;
            }
        }
        // The standard checkpoint still owns hook execution and publication.
        if ev.root_refresh_pending
            || ev.pending_traceback.is_some() || ev.cleanup_depth != 0
            || !ev.cleanup_error_contexts.is_empty() || ev.stage_abandoned.is_some()
            || ev.stage_abandon_delivered || ev.par_map_depth.is_some()
            || !ev.within_deadlines.is_empty()
            || ev.test_cancel_request() != crate::runtime::eval::TestCancelRequest::None
            || ev.frame_machine_depth.load(Ordering::Relaxed) != 1
            || ev.daemon_signal_capture.is_some() || !ev.process_handles.is_empty()
            || ev.live_process_streams != 0 || !ev.net_jobs.is_empty() || ev.network_wait_depth != 0
            || !ev.active_process_groups.is_empty() || !ev.host_capabilities.is_empty()
            || !ev.owned_streams.is_empty() || !ev.pending_stream_captures.is_empty()
            || ev.pending_stream_capture_error.is_some()
            || ev.pending_value_block_flow.is_some()
        {
            return None;
        }
        let signal = &ev.signal_state;
        if signal.hook_started || signal.hook_running || signal.outcome_decided
            || signal.shutdown_complete || signal.shutdown_status.is_some() || signal.shutdown_force
            || ev.signal_handler_guards.is_empty()
        {
            return None;
        }
        let snapshot = crate::runtime::process::signal_snapshot();
        if snapshot.escalation.is_some() { return None; }
        let primary = crate::runtime::signal::hook_signal_from_number(snapshot.primary?);
        if !ev.signal_hooks.get(&primary.name).is_some_and(|hook| !hook.ignore_pending_primary) {
            return None;
        }

        // This is the same checkpoint and binding refresh used when a stage
        // resumes. Reentrant hook errors retain their own traceback; they must
        // not acquire the interrupted map item's attribution.
        let prior_traceback = self.evaluator.pending_traceback.take();
        match self.with_caller_bindings(0, span, |ev| ev.stage_checkpoint(span)) {
            Ok(()) => {
                self.evaluator.pending_traceback = prior_traceback;
                None
            }
            Err(replacement) => {
                self.evaluator.take_pending_stream_item_error_unwind();
                Some(replacement)
            }
        }
    }

    fn begin_error_unwind_traced(&mut self, mut error: RuntimeError, scalar_trace: &[ScalarCallSite]) {
        if error.abort.as_ref().is_some_and(|signal| signal.force) {
            self.evaluator.trace_scalar_error_exits(scalar_trace);
            self.discard_calls();
            self.result = Some(Err(error));
            return;
        }
        let mut stage_error_was_wrapped =
            self.evaluator.take_pending_stream_item_error_unwind();
        // A failure that starts to unwind is a `within` checkpoint: what
        // fails after the deadline, such as the child the deadline stopped,
        // leaves as the scope's timeout.
        if !error.root_refresh_fault && error.abort.is_none() && error.within.is_none() && self.pending_error.is_none() {
            let span = self
                .calls
                .last()
                .map(|call| call.call_span)
                .unwrap_or_else(crate::runtime::eval::zero_span);
            if let Err(timeout) = self.evaluator.check_within_deadline(span) {
                error = timeout;
                stage_error_was_wrapped = false;
            }
        }
        if let Some(replacement) = self.checkpoint_materialized_map_failure(&error, stage_error_was_wrapped, scalar_trace) {
            error = replacement;
            // This error came from the signal checkpoint, not the map item.
            stage_error_was_wrapped = true;
            if error.abort.as_ref().is_some_and(|signal| signal.force) {
                self.evaluator.trace_scalar_error_exits(scalar_trace);
                self.discard_calls();
                self.result = Some(Err(error));
                return;
            }
        }
        if !error.root_refresh_fault && !stage_error_was_wrapped && error.abort.is_none() && self.pending_error.is_none() {
            // A block callback leaves statement and function frames above the
            // pipeline continuation while an item error unwinds.
            let stage_item = self.calls[..self.calls.len().min(self.pipeline_frame_bound)].iter().rev().find_map(|call| {
                call.work.iter().rev().find_map(|work| match work {
                    FrameWork::ForPipeline { pipeline, .. } => pipeline
                        .pending_map_error_item()
                        .map(|item_index| ("map", item_index)),
                    FrameWork::StageValue(boxed) => boxed.pipeline.pending_item_error(),
                    _ => None,
                })
            });
            if let Some((stage, item_index)) = stage_item {
                error = self
                    .evaluator
                    .stream_item_runtime_error(stage, item_index, error);
            }
        }
        if error.root_refresh_fault
            && let Some(prior) = self.pending_error.take_if(|prior| prior.abort.is_none() && !prior.root_refresh_fault)
        {
            error.cause = Some(crate::runtime::value::ErrorCause::new(Value::Error(Box::new(prior))));
        }
        if self.pending_error.is_some() {
            self.evaluator.report_cleanup_error(
                &error,
                self.calls
                    .last()
                    .map(|call| call.call_span)
                    .unwrap_or_else(crate::runtime::eval::zero_span),
            );
        } else {
            self.pending_error = Some(error);
        }
        self.evaluator.trace_scalar_error_exits(scalar_trace);
        let Some(index) = self.calls.len().checked_sub(1) else {
            self.result = Some(Err(self
                .pending_error
                .take()
                .expect("pending indexed frame error")));
            return;
        };
        if let Err(error) = self.unwind_error_frame(index) {
            self.begin_error_unwind(error);
        }
    }

    fn capture_boundary(&self, index: usize) -> Option<usize> {
        self.calls[index].work.iter().rposition(|work| {
            matches!(
                work,
                FrameWork::ExpressionBoundary(state) if matches!(state.policy, ExpressionBoundaryPolicy::Capture { .. } | ExpressionBoundaryPolicy::Retry(_))
            )
        })
    }

    fn cleanup_action_boundary(&self, index: usize) -> Option<usize> {
        self.calls[index]
            .work
            .iter()
            .rposition(|work| matches!(work, FrameWork::CleanupBoundary(_)))
    }

    fn cleanup_action_scope(&self, index: usize, boundary: usize) -> u64 {
        match boundary.checked_sub(1).and_then(|group| self.calls[index].work.get(group)) {
            Some(FrameWork::CleanupGroup(group)) => match &group.resume {
                CleanupGroupResume::Block { scope_id, .. } => *scope_id,
                CleanupGroupResume::Call(_) | CleanupGroupResume::ErrorCall => {
                    self.calls[index].scope_id
                }
            },
            _ => unreachable!("cleanup action boundary has its group directly below it"),
        }
    }

    fn cleanup_flow_boundary(&self, index: usize, flow: &StmtFlow) -> Option<usize> {
        let cleanup = self.cleanup_action_boundary(index)?;
        match flow {
            StmtFlow::Propagate(_) => {
                if self
                    .capture_boundary(index)
                    .is_some_and(|capture| capture > cleanup)
                {
                    return None;
                }
            }
            StmtFlow::Break(_) | StmtFlow::Continue
                if self
                    .innermost_loop(index)
                    .is_some_and(|loop_boundary| loop_boundary > cleanup) =>
            {
                return None;
            }
            _ => {}
        }
        Some(cleanup)
    }

    fn checked_flow_leaves_with_error(
        &self,
        index: usize,
        flow: &StmtFlow,
    ) -> Result<bool, RuntimeError> {
        let call = &self.calls[index];
        let return_kind = call
            .execution
            .function_return_kind()
            .map_err(|error| indexed_error(error, call.call_span))?;
        Ok(flow_leaves_with_error(flow, return_kind))
    }

    fn schedule_cleanup_flow(
        &mut self,
        index: usize,
        boundary: usize,
        flow: StmtFlow,
    ) -> Result<(), RuntimeError> {
        if let StmtFlow::Propagate(value) = &flow {
            if self.crosses_context_scope(index, boundary + 1)
                && Evaluator::context_scope_value_escapes(value)
            {
                self.evaluator.pending_traceback = None;
                return Err(RuntimeError::new(
                    "context-scope-escape",
                    "a live producer or host handle cannot escape a restored context",
                )
                .with_span(self.calls[index].call_span));
            }
            let survivor = self.cleanup_action_scope(index, boundary);
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(value, survivor);
        }
        let contexts = self.calls[index].work[boundary + 1..]
            .iter()
            .rev()
            .filter_map(|work| match work {
                FrameWork::ExpressionBoundary(state) => match &state.policy { ExpressionBoundaryPolicy::Context(context) => Some(context.clone()), _ => None },
                _ => None,
            })
            .collect();
        let leaves_with_error = self.checked_flow_leaves_with_error(index, &flow)?;
        self.schedule_discard(
            index,
            boundary + 1,
            leaves_with_error,
            DiscardResume::CleanupFlow {
                boundary,
                flow,
                contexts,
            },
        );
        Ok(())
    }

    /// The boundary of the `within` scope `id` in this frame.
    fn within_boundary(&self, index: usize, id: u64) -> Option<usize> {
        self.calls[index].work.iter().rposition(|work| {
            matches!(
                work,
                FrameWork::ExpressionBoundary(state) if matches!(&state.policy, ExpressionBoundaryPolicy::Scope(super::ContextScopeRestore::Within { id: scope }) if *scope == id)
            )
        })
    }

    fn boundary_survivor_scope(&self, index: usize, boundary: usize) -> u64 {
        self.calls[index].work[..boundary]
            .iter()
            .rev()
            .find_map(|work| match work {
                FrameWork::Statements {
                    scope_id: Some(scope),
                    ..
                } => Some(*scope),
                _ => None,
            })
            .unwrap_or(self.calls[index].scope_id)
    }

    fn crosses_context_scope(&self, index: usize, keep: usize) -> bool {
        self.calls[index].work[keep..]
            .iter()
            .any(FrameWork::is_context_scope)
    }

    // Callee cleanup completes before searching its caller for a local capture.
    // The selected boundary remains live while its inner lexical scopes unwind.
    fn unwind_error_frame(&mut self, index: usize) -> Result<(), RuntimeError> {
        if self.evaluator.root_refresh_pending
            && let Some(root) = self.damaged_root(index)
            && let Some(mut fault) = root.fault(self.calls[index].call_span)
            && let Some(prior) = self.pending_error.take_if(|error| error.abort.is_none() && (error.propagated || error.within.is_some()))
        {
            fault.cause = Some(crate::runtime::value::ErrorCause::new(Value::Error(Box::new(prior))));
            self.pending_error = Some(fault);
        }
        // A `within` timeout stops at its own scope and nowhere before it.
        let timeout = self.pending_error.as_ref().and_then(|error| error.within);
        let mut boundary = match timeout {
            Some(id) => self.within_boundary(index, id),
            None => self
                .pending_error
                .as_ref()
                .filter(|error| error.abort.is_none() && error.propagated)
                .and_then(|_| self.capture_boundary(index)),
        };
        if !self
            .pending_error
            .as_ref()
            .is_some_and(|error| error.abort.as_ref().is_some_and(|signal| signal.force))
            && let Some(cleanup) = self.cleanup_action_boundary(index)
            && boundary.is_none_or(|boundary| cleanup > boundary)
        {
            boundary = Some(cleanup);
        }
        let mut keep = boundary.map_or(0, |boundary| boundary + 1);
        if self.crosses_context_scope(index, keep)
            && self
                .pending_error
                .as_ref()
                .is_some_and(Evaluator::context_scope_runtime_error_escapes)
        {
            self.evaluator.pending_traceback = None;
            self.pending_error = Some(
                RuntimeError::new(
                    "context-scope-escape",
                    "a live producer or host handle cannot escape a restored context",
                )
                .with_span(self.calls[index].call_span),
            );
            boundary = None;
            keep = 0;
        }
        let survivor = boundary.map_or(self.calls[index].scope_id, |boundary| {
            if matches!(
                self.calls[index].work.get(boundary),
                Some(FrameWork::CleanupBoundary(_))
            ) {
                self.cleanup_action_scope(index, boundary)
            } else {
                self.boundary_survivor_scope(index, boundary)
            }
        });
        if let Some(error) = self.pending_error.as_ref()
            && error.abort.is_none()
            && error.propagated
        {
            self.evaluator
                .transfer_owned_host_resources_in_runtime_error(error, survivor);
        }
        self.schedule_discard(
            index,
            keep,
            true,
            DiscardResume::UnwindError { boundary },
        );
        Ok(())
    }

    fn discard_calls(&mut self) {
        while let Some(mut call) = self.calls.pop() {
            if matches!(call.owner, FrameOwner::Function(..)) { self.evaluator.unbind_root_slots(&call.slots); }
            // Forced discard skips user defers but still closes inner owned
            // scopes before restoring each evaluator context in lexical order.
            for work in call.work.drain(..).rev() {
                match work {
                    FrameWork::Statements {
                        scope_id: Some(scope_id),
                        ..
                    } => {
                        if call.block_scopes.last() == Some(&scope_id) {
                            call.block_scopes.pop();
                            let _ = self.evaluator.exit_owned_host_scope(scope_id);
                        }
                    }
                    FrameWork::ExpressionBoundary(state) if matches!(state.policy, ExpressionBoundaryPolicy::Scope(_)) => {
                        if let ExpressionBoundaryPolicy::Scope(restore) = state.policy {
                            self.evaluator.restore_indexed_context_scope(restore);
                        }
                    }
                    FrameWork::CleanupBoundary(guard) => {
                        self.restore_cleanup_action_guard(guard);
                    }
                    FrameWork::Discard(state) => {
                        self.evaluator.cleanup_error_contexts = state.previous_cleanup_contexts;
                    }
                    _ => {}
                }
            }
            let _ = cleanup_call_scopes(self.evaluator, &mut call);
            let FrameOwner::Function(function, kind) = call.owner else {
                continue;
            };
            self.release_slots(call.slots);
            self.evaluator.call_stack.pop();
            let exit_kind = match kind {
                CallableKind::Pure => TraceKind::PureExit,
                CallableKind::Proc => TraceKind::ProcExit,
                CallableKind::Stream => TraceKind::StreamExit,
            };
            if matches!(kind, CallableKind::Proc | CallableKind::Pure) { self.evaluator.profile_exit(); }
            let name = function.display_name();
            self.evaluator.trace_exit_with_definition(
                exit_kind,
                Some(call.call_span),
                Some(call.definition_span),
                Some(&name),
                TracePayload::None,
            );
            if let Some(parent) = self.calls.len().checked_sub(1)
                && let Err(error) = self.refresh_caller_bindings(parent, call.call_span)
            {
                self.evaluator.report_cleanup_error(&error, call.call_span);
            }
            if let Some(FrameContinuation::UtilsCacheResult(state)) =
                call.return_to.as_deref()
            {
                self.evaluator.trace_lowered_utils_cache_result(state.span);
            }
        }
        self.evaluator.prune_binding_values();
    }

    fn resolve_active_call(
        &self,
        index: usize,
        function: LoweredFunctionKey,
        kind: CallableKind,
        allow_dynamic: bool,
        span: Span,
    ) -> Result<ResolvedCall<'p>, RuntimeError> {
        let caller = self.calls[index].execution.program_owner();
        if let Some(function_index) = caller
            .program()
            .function_view(function, kind)
            .map_err(|error| indexed_error(error, span))?
            .map(|view| view.index())
        {
            return Ok(ResolvedCall {
                applications: self.evaluator.frame_scratch.empty_applications.clone(),
                program: caller,
                function,
                kind,
                index: function_index,
            });
        }
        if allow_dynamic
            && let LoweredFunctionKey::Qualified(qualified) = function
            && let Some(dynamic) = self.evaluator.indexed_dynamic_functions.get(&qualified)
        {
            if dynamic.kind != kind {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("callable {} has a different function kind", function.display_name()),
                )
                .with_span(span));
            }
            let view = dynamic
                .program
                .function_view(dynamic.function, dynamic.kind)
                .map_err(|error| indexed_error(error, span))?
                .ok_or_else(|| {
                    RuntimeError::new("unresolved-lowered-call", function.display_name())
                        .with_span(span)
                })?;
            return Ok(ResolvedCall {
                applications: self.evaluator.frame_scratch.empty_applications.clone(),
                program: ProgramOwner::Shared(Arc::clone(&dynamic.program)),
                function: dynamic.function,
                kind: dynamic.kind,
                index: view.index(),
            });
        }
        Err(RuntimeError::new("unresolved-lowered-call", function.display_name()).with_span(span))
    }

    fn resolve_callable_value(
        &self, index: usize, callee: &LoweredValue, span: Span,
    ) -> Result<ResolvedCall<'p>, RuntimeError> {
        let (function, kind) = indexed_callable_identity(callee, span)?;
        let callable = match callee {
            LoweredValue::Callable(callable) => callable,
            _ => unreachable!("callable identity requires a callable value"),
        };
        let Some(instance) = callable.instance() else {
            return self.resolve_active_call(index, function, kind, true, span);
        };
        if instance.kind != kind || instance.function != function {
            return Err(RuntimeError::new("indexed-ir", "prepared callable identity disagrees with its owner").with_span(span));
        }
        let target = instance.program.function_view(instance.function, instance.kind)
            .map_err(|error| indexed_error(error, span))?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "prepared callable owner is missing").with_span(span))?.index();
        let applications = match &instance.state {
            crate::runtime::eval::PreparedCallableState::Instance(bindings) => bindings.clone(),
            crate::runtime::eval::PreparedCallableState::SchemeValue(relationship) => {
                instance.program.validate_scheme_callable_target(*relationship, target, kind).map_err(|error| indexed_error(error, span))?;
                self.evaluator.frame_scratch.empty_applications.clone()
            }
        };
        Ok(ResolvedCall {
            applications, program: ProgramOwner::Shared(Arc::clone(&instance.program)),
            function: instance.function, kind: instance.kind, index: target,
        })
    }

    fn resolve_active_external(
        &self,
        index: usize,
        qualified: crate::symbol::QualifiedName,
        span: Span,
    ) -> Result<ResolvedCall<'p>, RuntimeError> {
        let caller = self.calls[index].execution.program_owner();
        if let Some((program, linked)) = caller.linked_function(qualified).map_err(|error| indexed_error(error, span))? {
            return Ok(ResolvedCall {
                applications: self.evaluator.frame_scratch.empty_applications.clone(),
                program,
                function: linked.function,
                kind: linked.kind,
                index: linked.index,
            });
        }
        let function = LoweredFunctionKey::Qualified(qualified);
        for kind in [CallableKind::Pure, CallableKind::Proc] {
            if let Some(function_index) = caller
                .program()
                .function_view(function, kind)
                .map_err(|error| indexed_error(error, span))?
                .map(|view| view.index())
            {
                return Ok(ResolvedCall {
                applications: self.evaluator.frame_scratch.empty_applications.clone(),
                    program: caller,
                    function,
                    kind,
                    index: function_index,
                });
            }
        }
        let dynamic = self
            .evaluator
            .indexed_dynamic_functions
            .get(&qualified)
            .ok_or_else(|| {
                RuntimeError::new("unresolved-lowered-call", qualified.to_string())
                    .with_span(span)
            })?;
        let view = dynamic
            .program
            .function_view(dynamic.function, dynamic.kind)
            .map_err(|error| indexed_error(error, span))?
            .ok_or_else(|| {
                RuntimeError::new("unresolved-lowered-call", qualified.to_string())
                    .with_span(span)
            })?;
        Ok(ResolvedCall {
            applications: self.evaluator.frame_scratch.empty_applications.clone(),
            program: ProgramOwner::Shared(Arc::clone(&dynamic.program)),
            function: dynamic.function,
            kind: dynamic.kind,
            index: view.index(),
        })
    }

    fn argument_default_for_active(
        &self,
        index: usize,
        function: LoweredFunctionKey,
        kind: CallableKind,
        slot: usize,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let caller = self.calls[index].execution.program_owner();
        let linked = match function {
            LoweredFunctionKey::Qualified(qualified) => caller.program().linked_function(qualified).map_err(|error| indexed_error(error, span))?,
            LoweredFunctionKey::Name(_) => None,
        };
        let view = if let Some(linked) = linked {
            if linked.kind != kind {
                return Err(RuntimeError::new("type-error", format!("callable {} has a different function kind", function.display_name())).with_span(span));
            }
            linked.program.function_view_at(linked.index)
                .ok_or_else(|| RuntimeError::new("unresolved-call", "argument default callable is not prepared").with_span(span))?
        } else if let Some(view) = caller
            .program()
            .function_view(function, kind)
            .map_err(|error| indexed_error(error, span))?
        {
            view
        } else if let LoweredFunctionKey::Qualified(qualified) = function {
            let dynamic = self
                .evaluator
                .indexed_dynamic_functions
                .get(&qualified)
                .ok_or_else(|| RuntimeError::new("unresolved-call", "argument default callable is not prepared").with_span(span))?;
            if dynamic.kind != kind {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("callable {} has a different function kind", function.display_name()),
                )
                .with_span(span));
            }
            dynamic
                .program
                .function_view(dynamic.function, dynamic.kind)
                .map_err(|error| indexed_error(error, span))?
                .ok_or_else(|| RuntimeError::new("unresolved-call", "argument default callable is not prepared").with_span(span))?
        } else {
            return Err(RuntimeError::new("unresolved-call", "argument default callable is not prepared").with_span(span));
        };
        view.header()
            .map_err(|error| indexed_error(error, span))?
            .param_defaults
            .get(slot)
            .and_then(Clone::clone)
            .ok_or_else(|| RuntimeError::new("indexed-ir", "checked omitted argument has no prepared default").with_span(span))
    }

    /// Lets code about to run change the collections this frame shares with the
    /// binding store. Only this program's functions can name its variables.
    fn lend_caller_bindings(&mut self, index: usize) {
        let call = &mut self.calls[index];
        if call.execution.program().has_captured_variables() {
            self.evaluator.lend_root_slots(&mut call.slots);
        }
    }

    fn refresh_caller_bindings(&mut self, index: usize, span: Span) -> Result<(), RuntimeError> {
        self.evaluator.sync_indexed_root_slots(&mut self.calls[index].slots, span)
    }

    fn push_resolved_target(
        &mut self,
        index: usize,
        resolved: ResolvedCall<'p>,
        mut arguments: CallArguments,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        if let CallArguments::Values(values) = &mut arguments {
            self.retain_cross_program_arguments(index, &resolved, values, span)?;
        }
        if resolved.kind == CallableKind::Stream {
            let CallArguments::Values(values) = arguments else {
                unreachable!("a stream call takes unbound arguments")
            };
            let program = resolved
                .program
                .dispatch_arc(self.evaluator.indexed_program.as_ref())
                .ok_or_else(|| {
                    RuntimeError::new(
                        "indexed-ir",
                        "stream call lost its executable program owner",
                    )
                    .with_span(span)
                })?;
            let value = self.evaluator.eval_indexed_call_at(
                &program,
                resolved.function,
                resolved.kind,
                resolved.index,
                &values,
                resolved.applications,
                span,
            )?;
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        #[cfg(feature = "native-lex")]
        if self.native_entry(index, &resolved).is_some() {
            return self.run_native(index, resolved, arguments, span, next);
        }
        if let Some(row) = self.leaf_row(index, &resolved) {
            match self.run_leaf(resolved, arguments, row, span) {
                Ok(value) => {
                    self.refresh_caller_bindings(index, span)?;
                    self.deliver_call_value(index, value, next)?;
                }
                Err(error) => {
                    if self.calls.len() > index + 1 {
                        self.calls[index + 1].return_to = Some(self.evaluator.frame_scratch.take_continuation(next));
                    } else {
                        self.refresh_caller_bindings(index, span)?;
                        if let FrameContinuation::UtilsCacheResult(state) = next {
                            self.evaluator.trace_lowered_utils_cache_result(state.span);
                        }
                    }
                    self.begin_error_unwind(error);
                }
            }
            return Ok(());
        }
        if resolved.kind == CallableKind::Proc {
            self.lend_caller_bindings(index);
        }
        self.push_call_in_owner(index, resolved, arguments, span, Some(next))
    }

    /// The compiled code of `resolved` when nothing has to see the calls it makes, and all of them fit.
    #[cfg(feature = "native-lex")]
    fn native_entry<'r>(&self, index: usize, resolved: &'r ResolvedCall<'p>) -> Option<&'r native_lex::Entry> {
        let program = resolved.program.program();
        let entry = program.native.get()?.get(resolved.index)?;
        let evaluator = &*self.evaluator;
        (std::ptr::eq(self.calls[index].execution.program(), program)
            && entry.fits(evaluator.call_stack.len(), MAX_CALL_DEPTH)
            && evaluator.coverage.is_none() && evaluator.profile.is_none() && !evaluator.trace_enabled
            && evaluator.scalar_fast_path_ready()
            && !evaluator.indexed_root_publication_pending())
            .then_some(entry)
    }

    /// Runs a call in compiled code, which leaves everything as the interpreter would.
    #[cfg(feature = "native-lex")]
    fn run_native(
        &mut self,
        index: usize,
        resolved: ResolvedCall<'p>,
        arguments: CallArguments,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let execution = FullExecution::for_function(resolved.program.clone(), resolved.index).map_err(|error| indexed_error(error, span))?;
        let program = execution.program();
        let view = program.function_view_at(resolved.index)
            .ok_or_else(|| RuntimeError::new("unresolved-lowered-call", resolved.function.display_name()).with_span(span))?;
        let header = view.header().map_err(|error| indexed_error(error, span))?;
        let slots = match arguments {
            CallArguments::Slots(slots) => slots,
            CallArguments::Values(values) => self.evaluator.bind_lowered_values_owned(header, values, span, Some(program))?,
        };
        let definition_span = view.definition_span().map_err(|error| indexed_error(error, span))?;
        let name = view.traceback_name().map_err(|error| indexed_error(error, span))?;
        self.observe_call_enter(resolved.function, name, CallEntry::Frame(resolved.kind), execution.sources(), definition_span, span);
        let entry = program.native.get().and_then(|table| table.get(resolved.index)).expect("the call has compiled code");
        let ran = entry.run(self.evaluator, program, &slots, span);
        self.observe_call_return(resolved.function, resolved.kind, span);
        match ran {
            native_lex::Ran::Handled => {
                if resolved.kind == CallableKind::Proc { self.lend_caller_bindings(index); }
                self.push_call_in_owner(index, resolved, CallArguments::Slots(slots), span, Some(next))
            }
            native_lex::Ran::Returned(value) => {
                self.release_slots(FrameSlots::Owned(slots));
                self.refresh_caller_bindings(index, span)?;
                self.deliver_call_value(index, value, next)
            }
            native_lex::Ran::Failed(error) => {
                self.release_slots(FrameSlots::Owned(slots));
                self.refresh_caller_bindings(index, span)?;
                self.begin_error_unwind(error);
                Ok(())
            }
        }
    }

    /// The first row of `resolved` when its whole body can run without the
    /// scheduler: every row it can reach is evaluated in place, and nothing
    /// needs to see it as a frame of its own work.
    fn leaf_row(&self, index: usize, resolved: &ResolvedCall<'p>) -> Option<u32> {
        let program = resolved.program.program();
        #[cfg(feature = "native-lex")]
        if program.native.get().is_some_and(|table| table.get(resolved.index).is_some()) {
            return None;
        }
        let row = program.leaf_row(resolved.index)?;
        if self.leaf.is_some()
            || !std::ptr::eq(self.calls[index].execution.program(), program)
            || self.evaluator.coverage.is_some()
            || program.has_scheme_callable_values()
            || !self.scalar_fast_path_ready()
        {
            return None;
        }
        Some(row)
    }

    /// Runs a call whose body is a leaf on the native stack, one level deep.
    /// When the body fails, its frame stays on the machine so that the error
    /// unwinds through it; every other outcome has closed the frame.
    fn run_leaf(
        &mut self,
        resolved: ResolvedCall<'p>,
        arguments: CallArguments,
        row: u32,
        call_span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let ResolvedCall { applications, program, function, kind, index: target } = resolved;
        self.check_call_depth(function, call_span)?;
        let execution = FullExecution::for_function(program, target).map_err(|error| indexed_error(error, call_span))?;
        let view = execution.program().function_view_at(target)
            .ok_or_else(|| RuntimeError::new("unresolved-lowered-call", function.display_name()).with_span(call_span))?;
        let header = view.header().map_err(|error| indexed_error(error, call_span))?;
        let mut slots = match arguments {
            CallArguments::Slots(slots) => slots,
            CallArguments::Values(values) => self.evaluator.bind_lowered_values_owned(header, values, call_span, Some(execution.program()))?,
        };
        if !header.captures.is_empty() {
            self.evaluator.hydrate_lowered_captures(header, &mut slots, call_span)?;
        }
        let definition_span = view.definition_span().map_err(|error| indexed_error(error, call_span))?;
        let name = view.traceback_name().map_err(|error| indexed_error(error, call_span))?;
        self.observe_call_enter(function, name, CallEntry::Frame(kind), execution.sources(), definition_span, call_span);
        let scope_id = self.evaluator.enter_owned_host_scope();
        let slot_scopes = self.evaluator.frame_scratch.take_slot_scopes(slots.len(), scope_id);
        let index = self.calls.len();
        self.calls.push(CallFrame {
            owner: FrameOwner::Function(function, kind),
            producer: false,
            cancelled: false,
            scope_id,
            execution,
            applications,
            last_instantiation: None,
            // The caller runs the same program, so its namespace is held.
            namespace_guards: None,
            slots: FrameSlots::Owned(slots),
            slot_scopes,
            call_span,
            definition_span,
            work: Vec::new(),
            defers: Vec::new(),
            block_scopes: Vec::new(),
            block_defer_offsets: Vec::new(),
            return_to: None,
        });
        self.leaf = Some(None);
        let run = self.run_immediate_rows::<false>(index, row, HandOffEntry::Record, false);
        let flow = self.leaf.take().flatten().unwrap_or(StmtFlow::None);
        run?;
        match flow {
            StmtFlow::Return(value) => self.close_leaf(value),
            flow => self.close_escaping_leaf(flow),
        }
    }

    #[cold]
    #[inline(never)]
    fn close_escaping_leaf(&mut self, flow: StmtFlow) -> Result<LoweredValue, RuntimeError> {
        self.close_call(flow, &[])?.value
    }

    /// `close_call` for a leaf that returned.
    fn close_leaf(&mut self, value: LoweredValue) -> Result<LoweredValue, RuntimeError> {
        let mut call = self.calls.pop().expect("a leaf keeps its frame");
        let FrameOwner::Function(function, kind) = call.owner else { unreachable!("a leaf is a function call") };
        self.evaluator.frame_scratch.recycle_slot_scopes(&mut call);
        let span = call.call_span;
        let view = call.function_view(span)?;
        let normalize_error_payload = matches!(value, LoweredValue::ResultErr(_))
            && call.execution.program()
                .normalizes_result_error_payload(view.index(), &call.applications)
                .map_err(|error| indexed_error(error, span))?;
        let header = view.header().map_err(|error| indexed_error(error, span))?;
        let value = super::super::checked_lowered_return_value(
            header,
            value,
            span,
            &mut self.evaluator.pending_traceback,
            normalize_error_payload,
        );
        let cleanup = self.evaluator.exit_owned_host_scope(call.scope_id);
        self.release_slots(call.slots);
        self.observe_call_return(function, kind, span);
        match (value, cleanup) {
            (Err(error), Err(secondary)) => {
                self.report_cleanup_error_with_contexts(&secondary, span, &[]);
                Err(error)
            }
            (Err(error), Ok(())) => Err(error),
            (Ok(value), cleanup) => cleanup.map(|()| value),
        }
    }

    /// Evaluates the value of a pending `Call` row, a static call or `?` on
    /// one, when the callee is a leaf and every argument is ready in place.
    #[inline(always)]
    fn try_leaf_operand(&mut self, index: usize, instruction: u32, span: Span) -> Result<InlineOperand, RuntimeError> {
        if !self.calls[index].execution.inline_expr(instruction).calls_leaf() {
            return Ok(InlineOperand::Pending);
        }
        self.eval_leaf_operand::<false>(index, instruction, span)
    }

    /// `NESTED` for a call inside a tree that has begun to run: what could
    /// send it to frames was ruled out before the tree's first operand.
    #[inline(never)]
    fn eval_leaf_operand<const NESTED: bool>(&mut self, index: usize, instruction: u32, span: Span) -> Result<InlineOperand, RuntimeError> {
        let execution = self.calls[index].execution.thread_local();
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        let (call, call_span, propagation) = if tag == FullTag::ExprTry {
            let ExprView::Try { value, span: propagation } =
                ExprView::decode(&execution, tag, payload).map_err(|error| indexed_error(error, span))?
            else { unreachable!("try tag has a try view") };
            (value.raw(), span, Some(propagation))
        } else {
            (instruction, span, None)
        };
        let site = execution.static_call(call).map_err(|error| indexed_error(error, call_span))?;
        let StaticCallTarget::Program(target) = site.target else { unreachable!("a leaf site has its target in this program") };
        let resolved = ResolvedCall {
            applications: self.evaluator.frame_scratch.empty_applications.clone(),
            program: execution.program_owner(),
            function: site.function,
            kind: site.kind,
            index: target,
        };
        let row = if NESTED { resolved.program.program().leaf_row(target) } else { self.leaf_row(index, &resolved) };
        let Some(row) = row else { return Ok(InlineOperand::Pending) };
        if NESTED {
            debug_assert!(self.leaf.is_none());
        } else if !self.expr_wrappers(index, call, call_span)?.is_empty()
            || propagation.is_some() && !self.expr_wrappers(index, instruction, span)?.is_empty()
        {
            return Ok(InlineOperand::Pending);
        }
        // Trace and profile see each method an argument calls, so frames must
        // not evaluate again what ran here: decide before the first argument.
        for argument in &site.arguments {
            if !NESTED && let StaticArgument::Expression { instruction, .. } = argument
                && !self.expr_wrappers(index, *instruction, site.span)?.is_empty()
            {
                return Ok(InlineOperand::Pending);
            }
        }
        let mut values = self.evaluator.take_lowered_slots(0);
        values.reserve(site.slot_count.max(site.arguments.len()));
        for argument in &site.arguments {
            match argument {
                StaticArgument::Default(value) => values.push(value.clone()),
                StaticArgument::Expression { instruction, splice } => match self.eval_inline_operand(index, *instruction, site.span)? {
                    InlineOperand::Value(value) => append_call_argument(&mut values, u32::from(*splice), value, site.span)?,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("a leaf site has every argument in place"),
                },
                StaticArgument::DynamicDefault(_) => unreachable!("a target in this program has its defaults"),
            }
        }
        let result = self.run_leaf(resolved, CallArguments::Values(values), row, site.span);
        if self.calls.len() == index + 1 {
            self.refresh_caller_bindings(index, site.span)?;
        } else {
            // The caller's row does not resume, so nothing may answer this
            // continuation with a value: only a stream pull or a deferred
            // action makes a failing call return one, and a leaf has neither.
            self.calls[index + 1].return_to =
                Some(self.evaluator.frame_scratch.take_continuation(FrameContinuation::Discard(site.span)));
        }
        let value = result?;
        let Some(propagation) = propagation else { return Ok(InlineOperand::Value(value)) };
        match self.evaluator.indexed_question_value(value, propagation)? {
            Ok(value) => Ok(InlineOperand::Value(value)),
            Err(value) => {
                let ControlFlow::Break(value) = self
                    .evaluator
                    .preserve_lexical_expression_flow::<()>(StmtFlow::Propagate(value))
                else {
                    unreachable!("propagation crosses an expression boundary")
                };
                self.complete_expression_escape(index, value)?;
                Ok(InlineOperand::Escaped)
            }
        }
    }

    fn retain_cross_program_arguments(
        &self, index: usize, target: &ResolvedCall<'_>, values: &mut [LoweredValue], span: Span,
    ) -> Result<(), RuntimeError> {
        let caller = self.calls[index].execution.program_owner();
        if std::ptr::eq(caller.program(), target.program.program()) { return Ok(()); }
        if !values.iter().any(super::super::module_utils::has_unowned_callable) {
            for value in values { super::super::module_utils::own_cross_program_record_keys(value); }
            return Ok(());
        }
        let owner = caller.dispatch_arc(self.evaluator.indexed_program.as_ref())
            .ok_or_else(|| RuntimeError::new("indexed-ir", "callback lost its executable program owner").with_span(span))?;
        self.evaluator.retain_cross_program_values(&owner, target.program.program(), values, span)
    }

    fn push_method_arguments(
        &mut self,
        index: usize,
        instruction: u32,
        mut position: MethodArgumentPosition,
        name: Arc<str>,
        receiver: LoweredValue,
        consume: Option<usize>,
        mut values: MethodArgs,
        span: Span,
        mut next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        while let Some((argument, next_position)) = method_argument_at(
            &self.calls[index].execution,
            instruction,
            position,
            span,
        )? {
            if self.evaluator.pending_value_block_flow.is_none() {
                match self.eval_inline_operand(index, argument, span)? {
                    InlineOperand::Value(value) => {
                        values.push(value);
                        position = next_position;
                        continue;
                    }
                    InlineOperand::Escaped => return Ok(()),
                    InlineOperand::Pending => {}
                }
            }
            self.push_expr(
                index,
                argument,
                span,
                FrameContinuation::MethodArg(MethodArgState {
                    instruction,
                    position: next_position,
                    receiver,
                    span,
                    tail: Box::new(MethodArgTail { name, consume, values, next }),
                }),
            );
            return Ok(());
        }
        let receiver =
            take_consumed_receiver(self.evaluator, assignment_root_prefix(&mut next), &mut self.calls[index].slots, consume, receiver, &values);
        if let Some(plan) = self.calls[index].execution.registered_call_plan(instruction) {
            let result = self.evaluator.eval_indexed_registered_method_dispatch(&plan, receiver, values, span)?;
            let value = match result {
                ControlFlow::Continue(value) => FrameValue::Value(value),
                ControlFlow::Break(value) => FrameValue::Break(value),
            };
            self.push_value(index, value, next);
        } else if let Some(method) = self.calls[index].execution
            .registered_scheme_method(instruction, &self.calls[index].applications)
            .map_err(|error| indexed_error(error, span))?
        {
            let result = self.evaluator.eval_indexed_registered_method_identity_dispatch(method, receiver, values, span)?;
            let value = match result {
                ControlFlow::Continue(value) => FrameValue::Value(value),
                ControlFlow::Break(value) => FrameValue::Break(value),
            };
            self.push_value(index, value, next);
        } else {
            self.push_method_result(index, receiver, name.as_ref(), values, span, next)?;
        }
        Ok(())
    }

    #[inline]
    fn can_eval_inline_expr(&self, index: usize, instruction: u32, depth: u8) -> bool {
        if self.evaluator.force_frames
            || self.evaluator.route_witness_sink.is_some()
            || self.evaluator.pending_value_block_flow.is_some()
        {
            return false;
        }
        let proof = self.calls[index].execution.inline_expr(instruction);
        proof.fits(depth, &self.evaluator.script_arguments)
            && (!proof.needs_scalar_context() || self.scalar_fast_path_ready())
    }

    fn eval_inline_expr(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
        depth: u8,
    ) -> Result<InlineOperand, RuntimeError> {
        if self.can_eval_inline_expr(index, instruction, depth) {
            self.eval_inline_child(index, instruction, span)
        } else {
            self.eval_inline_operand(index, instruction, span)
        }
    }

    fn eval_inline_child(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<InlineOperand, RuntimeError> {
        let call = &mut self.calls[index];
        let (tag, payload) = indexed_value(call.execution.instruction_id(instruction), span)?;
        if tag.is_eager_atom() && tag != FullTag::ExprParam {
            let value = super::indexed_eager_atom_value(&call.execution, tag, payload, &mut call.slots, span)?;
            return Ok(InlineOperand::Value(value));
        }
        if tag == FullTag::ExprParam {
            return self.eval_inline_operand(index, instruction, span);
        }
        if call.execution.is_in_place(instruction) && !self.inline_tree_evaluates_in_place(index, tag) {
            return self.eval_inline_in_place(index, instruction, span);
        }
        if (tag == FullTag::ExprTry || tag.is_static_call()) && self.calls[index].execution.inline_expr(instruction).calls_leaf() {
            return self.eval_leaf_operand::<true>(index, instruction, span);
        }
        self.eval_inline_tree(index, instruction, span)
    }

    fn inline_tree_evaluates_in_place(&self, index: usize, tag: FullTag) -> bool {
        matches!(tag, FullTag::ExprBinary | FullTag::ExprMethod | FullTag::ExprStrByteLen)
            && self.evaluator.route_witness_sink.is_none()
            && self.evaluator.pending_value_block_flow.is_none()
            && !self.calls[index].execution.program().has_scheme_callable_values()
    }

    fn eval_inline_in_place(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<InlineOperand, RuntimeError> {
        let call = &mut self.calls[index];
        match self.evaluator.eval_indexed_expr(&call.execution, instruction, &mut call.slots, span)? {
            ControlFlow::Continue(value) => Ok(InlineOperand::Value(value)),
            ControlFlow::Break(value) => {
                self.complete_expression_escape(index, value)?;
                Ok(InlineOperand::Escaped)
            }
        }
    }

    fn eval_inline_tree(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<InlineOperand, RuntimeError> {
        let execution = self.calls[index].execution.thread_local();
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match tag {
            FullTag::ExprRecord | FullTag::ExprIf | FullTag::ExprValueBlock => {
                let view = ExprView::decode(&execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                match view {
                    ExprView::Record(mut entries) => {
                        let handover = super::take_spread_handover(&execution, instruction);
                        let mut peek = entries.clone();
                        let leading_spread = match peek.next() {
                            Some(Ok(RecordEntryView::Spread(_))) => peek.all(|entry| matches!(entry, Ok(RecordEntryView::Field(_, _)))),
                            _ => false,
                        };
                        if leading_spread {
                            let first = entries.next().transpose().map_err(|error| indexed_error(error, span))?.expect("spread entry");
                            let RecordEntryView::Spread(base_expr) = first else { unreachable!("checked leading spread") };
                            let base = match self.eval_inline_child(index, base_expr.raw(), span)? {
                                InlineOperand::Value(value) => value,
                                InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                                InlineOperand::Pending => unreachable!("checked inline record spread base"),
                            };
                            if !super::spread_record_supported(&base) {
                                return Err(super::spread_record_error(&base, span));
                            }
                            let mut overrides = crate::runtime::eval::RecordFieldBuffer::new();
                            for entry in entries {
                                let RecordEntryView::Field(name, value) = entry.map_err(|error| indexed_error(error, span))? else {
                                    unreachable!("checked spread overrides are fields")
                                };
                                match self.eval_inline_child(index, value.raw(), span)? {
                                    InlineOperand::Value(value) => super::put_record_override(&mut overrides, name, value),
                                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                                    InlineOperand::Pending => unreachable!("checked inline record field"),
                                }
                            }
                            return Ok(InlineOperand::Value(super::finish_leading_spread(
                                base,
                                overrides,
                                Some(span),
                                handover.and_then(|slot| self.calls[index].slots.get_mut(slot)),
                            )?));
                        }
                        let mut fields = crate::runtime::eval::RecordFieldBuffer::new();
                        if entries.len() > crate::runtime::eval::RECORD_FIELD_BUFFER_INLINE {
                            fields.reserve_exact(entries.len());
                        }
                        let mut remaining = entries.len();
                        for entry in entries {
                            remaining = remaining.saturating_sub(1);
                            let entry = entry.map_err(|error| indexed_error(error, span))?;
                            let instruction = match &entry {
                                RecordEntryView::Field(_, value) | RecordEntryView::Spread(value) => value.raw(),
                            };
                            match self.eval_inline_child(index, instruction, span)? {
                                InlineOperand::Value(value) => super::append_indexed_record_entry(
                                    entry, &mut fields, value, remaining, span,
                                )?,
                                InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                                InlineOperand::Pending => unreachable!("checked inline record entry"),
                            }
                        }
                        Ok(InlineOperand::Value(finish_record_field_buffer(fields)))
                    }
                    ExprView::IfExpr { branches, else_value, span: if_span } => {
                        for branch in branches {
                            let (condition, value) = branch.map_err(|error| indexed_error(error, if_span))?;
                            let condition = match self.eval_inline_child(index, condition.raw(), if_span)? {
                                InlineOperand::Value(value) => value,
                                InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                                InlineOperand::Pending => unreachable!("checked inline condition"),
                            };
                            if lowered_condition_bool(condition, if_span)? {
                                if self.evaluator.coverage.is_some() {
                                    self.evaluator.cover_expression_selection(&execution, instruction, value.raw(), if_span)?;
                                }
                                return self.eval_inline_child(index, value.raw(), if_span);
                            }
                        }
                        if self.evaluator.coverage.is_some() {
                            self.evaluator.cover_expression_selection(&execution, instruction, else_value.raw(), if_span)?;
                        }
                        self.eval_inline_child(index, else_value.raw(), if_span)
                    }
                    ExprView::ValueBlock { body, span: block_span } => {
                        if self.evaluator.coverage.is_some()
                            && let Some(Ok(statement)) = body.clone().next()
                            && let Some(statement_span) = execution.statement_span(statement.raw())
                        {
                            self.evaluator.coverage_hit(execution.sources(), statement_span, None);
                        }
                        let value = single_value_block_tail(&execution, body, block_span)?
                            .expect("checked inline value block");
                        self.eval_inline_child(index, value, block_span)
                    }
                    _ => unreachable!("checked composite expression tag"),
                }
            }
            FullTag::ExprEmptyMap => Ok(InlineOperand::Value(super::indexed_empty_map_value())),
            FullTag::ExprTag => {
                let ExprView::Tag { type_name, name, wire, fields } = ExprView::decode(&execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("tag expression has a tag view")
                };
                let mut values = crate::runtime::eval::LoweredTagFields::with_capacity(fields.len());
                for field in fields {
                    let field = field.map_err(|error| indexed_error(error, span))?;
                    match self.eval_inline_child(index, field.raw(), span)? {
                        InlineOperand::Value(value) => values.push(value),
                        InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                        InlineOperand::Pending => unreachable!("checked inline tag field"),
                    }
                }
                Ok(InlineOperand::Value(if values.is_empty() {
                    super::indexed_unit_tag_value(type_name, wire, name)
                } else {
                    super::indexed_tag_value(type_name, wire.cloned(), super::shared_tag_name(name), values)
                }))
            }
            FullTag::ExprMethod => {
                let ExprView::Method { receiver, name, args, span: value_span } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("method tag has a typed method view")
                };
                let receiver_val = match self.eval_inline_child(index, receiver.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline receiver"),
                };
                let mut values = MethodArgs::with_capacity(args.len());
                for arg in args {
                    let arg = arg.map_err(|error| indexed_error(error, value_span))?;
                    match self.eval_inline_child(index, arg.raw(), value_span)? {
                        InlineOperand::Value(v) => values.push(v),
                        InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                        InlineOperand::Pending => unreachable!("checked inline method argument"),
                    }
                }
                let result = if let Some(plan) = execution.registered_call_plan(instruction) {
                    self.evaluator.eval_indexed_registered_method_dispatch(&plan, receiver_val, values, value_span)?
                } else if let Some(method) = execution
                    .registered_scheme_method(instruction, &self.calls[index].applications)
                    .map_err(|error| indexed_error(error, value_span))?
                {
                    self.evaluator.eval_indexed_registered_method_identity_dispatch(method, receiver_val, values, value_span)?
                } else {
                    self.evaluator.eval_indexed_method_dispatch(receiver_val, name, values, value_span)?
                };
                match result {
                    ControlFlow::Continue(value) => Ok(InlineOperand::Value(value)),
                    ControlFlow::Break(value) => {
                        self.complete_expression_escape(index, value)?;
                        Ok(InlineOperand::Escaped)
                    }
                }
            }
            FullTag::ExprModuleCall => Ok(self.eval_inline_conversion(index, instruction, span)?
                .map_or(InlineOperand::Escaped, |converted| InlineOperand::Value(converted.into_value()))),
            FullTag::ExprDirectPureCall => {
                let plan = execution.scalar_call(instruction).expect("verified inline scalar plan");
                // The callee's body is a statement, so a deadline that passed
                // while an earlier operand ran ends the expression here.
                if !self.evaluator.within_deadlines.is_empty() {
                    self.check_statement_interruptions(plan.call_span)?;
                }
                let value = Self::try_eval_scalar_call_direct(self.evaluator, &self.calls[index].slots, &execution, plan)
                    .expect("verified inline scalar arguments");
                Ok(InlineOperand::Value(value))
            }
            FullTag::ExprTry => {
                let ExprView::Try { value, span: propagation } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("try tag has a try view")
                };
                self.eval_inline_try(index, value.raw(), span, propagation)
            }
            FullTag::ExprField => {
                let ExprView::Field { base, name, span: value_span } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("field tag has a field view")
                };
                match self.eval_inline_child(index, base.raw(), value_span)? {
                    InlineOperand::Value(base) => self.evaluator.indexed_field_value(&execution, base, name, value_span).map(InlineOperand::Value),
                    InlineOperand::Escaped => Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline field base"),
                }
            }
            FullTag::ExprCheckedValue => {
                let ExprView::CheckedValue { value, check, span: value_span } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("checked-value tag has a checked-value view")
                };
                let value = match self.eval_inline_child(index, value.raw(), value_span)? {
                    InlineOperand::Value(value) => value,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline value"),
                };
                match super::finish_checked_value(self.evaluator, &execution, &self.calls[index].applications, instruction, &check, value, value_span)? {
                    super::CheckedValueOutcome::Value(value) => Ok(InlineOperand::Value(value)),
                    super::CheckedValueOutcome::Propagate(_) => unreachable!("a ground check returns its value or raises"),
                }
            }
            FullTag::ExprOk | FullTag::ExprErr => {
                let view = ExprView::decode(&execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                let (ExprView::Ok(value) | ExprView::Err { value, .. }) = &view else {
                    unreachable!("a Result constructor tag has its view")
                };
                let value = match self.eval_inline_child(index, value.raw(), span)? {
                    InlineOperand::Value(value) => value,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline Result payload"),
                };
                Ok(InlineOperand::Value(match view {
                    ExprView::Ok(_) => super::super::lowered_result_ok(value),
                    _ => super::lowered_err_with_cause(value.into_value(), None, span)?,
                }))
            }
            FullTag::ExprStrByteLen => {
                let ExprView::StrByteLen { receiver, span: value_span } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("str-byte-len tag has a str-byte-len view")
                };
                let receiver_val = match self.eval_inline_child(index, receiver.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline string receiver"),
                };
                let len = crate::runtime::eval::lowered_ops::lowered_str_byte_len_value(&receiver_val, value_span)?;
                Ok(InlineOperand::Value(LoweredValue::Int(len)))
            }
            FullTag::ExprBinary => {
                let ExprView::Binary { op, left, right, span: value_span } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("binary tag has a typed binary view")
                };
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let left_span = execution.statement_span(left.raw());
                    let right_span = execution.statement_span(right.raw());
                    if let Some(coverage) = &self.evaluator.coverage {
                        for source_span in [left_span, right_span].into_iter().flatten() {
                            for outcome in [CoverageOutcome::Bool(false), CoverageOutcome::Bool(true)] {
                                coverage_count(coverage, execution.sources(), source_span, Some(outcome), 0);
                            }
                        }
                    }
                    let left_val = match self.eval_inline_child(index, left.raw(), value_span)? {
                        InlineOperand::Value(v) => v,
                        InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                        InlineOperand::Pending => unreachable!("checked inline binary left"),
                    };
                    let decided = lowered_condition_bool(left_val, value_span)?;
                    if self.evaluator.coverage.is_some() && let Some(source_span) = left_span {
                        self.evaluator.coverage_decision(execution.sources(), source_span, "bool", decided);
                    }
                    if (op == BinaryOp::And && !decided) || (op == BinaryOp::Or && decided) {
                        return Ok(InlineOperand::Value(LoweredValue::Bool(decided)));
                    }
                    let right_val = match self.eval_inline_child(index, right.raw(), value_span)? {
                        InlineOperand::Value(v) => v,
                        InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                        InlineOperand::Pending => unreachable!("checked inline binary right"),
                    };
                    let value = lowered_condition_bool(right_val, value_span)?;
                    if self.evaluator.coverage.is_some() && let Some(source_span) = right_span {
                        self.evaluator.coverage_decision(execution.sources(), source_span, "bool", value);
                    }
                    return Ok(InlineOperand::Value(LoweredValue::Bool(value)));
                }
                let left_val = match self.eval_inline_child(index, left.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline binary left"),
                };
                let right_val = match self.eval_inline_child(index, right.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline binary right"),
                };
                let value = lowered_binary_value(op, left_val, right_val, value_span)?;
                Ok(InlineOperand::Value(value))
            }
            FullTag::ExprIndex => {
                let ExprView::Index { base, index: operand, span: value_span, .. } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("index tag has an index view")
                };
                let crate::runtime::eval::IndexOperand::Ordinary(key) = operand else {
                    unreachable!("checked ordinary index operand")
                };
                if !self.evaluator.indexed_root_publication_pending()
                    && let Some(value) = super::indexed_slot_index_value(
                        &execution,
                        base.raw(),
                        key.raw(),
                        &mut self.calls[index].slots,
                        value_span,
                    )?
                {
                    return Ok(InlineOperand::Value(value));
                }
                let base_val = match self.eval_inline_child(index, base.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline index base"),
                };
                let key_val = match self.eval_inline_child(index, key.raw(), value_span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline index key"),
                };
                Ok(InlineOperand::Value(super::lowered_index_value(base_val, key_val, value_span)?))
            }
            FullTag::ExprMatch => {
                let (subject, missing_body, present_body) = execution
                    .optional_fallback_parts(tag, payload)
                    .ok_or_else(|| RuntimeError::new("lowered-ir", "inline match is not an optional fallback").with_span(span))?;
                let value = match self.eval_inline_child(index, subject, span)? {
                    InlineOperand::Value(value) => value,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline optional fallback subject"),
                };
                if matches!(value, LoweredValue::Null) {
                    if self.evaluator.coverage.is_some() {
                        self.evaluator.cover_expression_selection(&execution, instruction, missing_body, span)?;
                    }
                    self.eval_inline_child(index, missing_body, span)
                } else {
                    if self.evaluator.coverage.is_some() {
                        self.evaluator.cover_expression_selection(&execution, instruction, present_body, span)?;
                    }
                    Ok(InlineOperand::Value(value))
                }
            }
            FullTag::ExprResultFallback => {
                let ExprView::ResultFallback { left, right } =
                    ExprView::decode(&execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("result-fallback tag has a result-fallback view")
                };
                let mode = execution
                    .wrapper_mode(instruction, &self.calls[index].applications)
                    .map_err(|error| indexed_error(error, span))?
                    .unwrap_or(crate::sema::wrapper_operation::WrapperMode::Result);
                if mode == crate::sema::wrapper_operation::WrapperMode::Result
                    && let Some(selected) = self.try_inline_map_get(index, left.raw(), span)?
                {
                    return match selected {
                        InlineOperand::Value(value) => Ok(InlineOperand::Value(value)),
                        InlineOperand::Escaped => Ok(InlineOperand::Escaped),
                        InlineOperand::Pending => self.eval_inline_child(index, right.raw(), span),
                    };
                }
                let left_val = match self.eval_inline_child(index, left.raw(), span)? {
                    InlineOperand::Value(v) => v,
                    InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                    InlineOperand::Pending => unreachable!("checked inline fallback left"),
                };
                let selected = match mode {
                    crate::sema::wrapper_operation::WrapperMode::Optional => {
                        if matches!(left_val, LoweredValue::Null) { None } else { Some(left_val) }
                    }
                    crate::sema::wrapper_operation::WrapperMode::Result => lowered_fallback_value(left_val),
                };
                match selected {
                    Some(value) => Ok(InlineOperand::Value(value)),
                    None => {
                        if mode == crate::sema::wrapper_operation::WrapperMode::Result {
                            self.evaluator.pending_traceback = None;
                        }
                        match self.eval_inline_child(index, right.raw(), span)? {
                            InlineOperand::Value(v) => Ok(InlineOperand::Value(v)),
                            InlineOperand::Escaped => Ok(InlineOperand::Escaped),
                            InlineOperand::Pending => unreachable!("checked inline fallback right"),
                        }
                    }
                }
            }
            _ => unreachable!("verified inline expression"),
        }
    }

    fn expr_in_place(&self, index: usize, instruction: u32) -> bool {
        !self.evaluator.force_frames && self.calls[index].execution.is_in_place(instruction)
    }

    fn try_inline_map_get(
        &mut self, index: usize, instruction: u32, span: Span,
    ) -> Result<Option<InlineOperand>, RuntimeError> {
        if self.evaluator.profile.is_some() || self.evaluator.trace_enabled
            || !self.can_eval_inline_expr(index, instruction, 4)
        {
            return Ok(None);
        }
        let execution = self.calls[index].execution.thread_local();
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag != FullTag::ExprMethod
            || !execution.registered_call_plan(instruction).is_some_and(|plan| plan.signature.op == RuntimeOp::MapGet)
            || !self.expr_wrappers(index, instruction, span)?.is_empty()
        {
            return Ok(None);
        }
        let ExprView::Method { receiver, mut args, span, .. } =
            ExprView::decode(&execution, tag, payload).map_err(|error| indexed_error(error, span))?
        else { unreachable!("map get has a method view") };
        if args.len() != 1 { return Ok(None); }
        let key = args.next().unwrap().map_err(|error| indexed_error(error, span))?.raw();
        let receiver = match self.eval_inline_child(index, receiver.raw(), span)? {
            InlineOperand::Value(value) => value,
            InlineOperand::Escaped => return Ok(Some(InlineOperand::Escaped)),
            InlineOperand::Pending => unreachable!("checked inline map receiver"),
        };
        let key = match self.eval_inline_child(index, key, span)? {
            InlineOperand::Value(value) => value,
            InlineOperand::Escaped => return Ok(Some(InlineOperand::Escaped)),
            InlineOperand::Pending => unreachable!("checked inline map key"),
        };
        let LoweredValue::Map(map) = receiver else { unreachable!("verified map method receiver") };
        let (_, found) = crate::runtime::eval::lowered_ops::lowered_map_get(&map, &key, span)?;
        Ok(Some(match found {
            Some(value) => {
                let mut value = value.clone();
                self.evaluator.register_returned_lowered_stream(&mut value, span)?;
                InlineOperand::Value(value)
            }
            None => {
                self.evaluator.pending_traceback = None;
                InlineOperand::Pending
            }
        }))
    }

    fn expr_wrappers(
        &self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<ExprWrappers, RuntimeError> {
        let call = &self.calls[index];
        let stream_contract = call
            .execution
            .stream_factory_contract(
                instruction,
                &call.applications,
                self.evaluator.indexed_program.as_ref(),
            )
            .map_err(|error| indexed_error(error, span))?;
        let program = call.execution.program();
        let scheme_callable = program.has_scheme_callable_values()
            && program
                .scheme_callable_expression(instruction)
                .map_err(|error| indexed_error(error, span))?
                .is_some();
        Ok(ExprWrappers { stream_contract, scheme_callable })
    }

    /// The collection a parameter read may move out of its slot because
    /// nothing reads the slot again, so whoever changes it next finds no
    /// second holder.
    #[inline]
    fn take_handed_over(&mut self, index: usize, instruction: u32, span: Span) -> Option<LoweredValue> {
        let call = &self.calls[index];
        if !call.execution.hands_over(instruction) {
            return None;
        }
        let slot = indexed_slot_read(&call.execution, instruction, span).ok()??;
        if !matches!(call.slots.get(slot)?, LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::Map(_)
                | LoweredValue::Set(_) | LoweredValue::Record(_) | LoweredValue::RecordVec(_))
            || call.execution.program().has_scheme_callable_values()
            || self.slot_take_blocked(index, slot, span)
        {
            return None;
        }
        if self.evaluator.indexed_root_binds(&self.calls[index].slots, slot) {
            return self.evaluator.take_root_value(&mut self.calls[index].slots, slot);
        }
        Some(std::mem::replace(&mut self.calls[index].slots[slot], LoweredValue::Unit))
    }

    /// Evaluates an operand that needs no frame work in place, under the
    /// routing and continuation wrappers `eval_expr` applies to it.
    fn eval_inline_operand(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<InlineOperand, RuntimeError> {
        if self.evaluator.route_witness_sink.is_some() {
            return Ok(InlineOperand::Pending);
        }
        let in_place = self.expr_in_place(index, instruction);
        let (tag, _) = indexed_value(self.calls[index].execution.instruction_id(instruction), span)?;
        if !in_place && (!tag.is_eager_atom() || tag == FullTag::ExprParam) {
            return Ok(InlineOperand::Pending);
        }
        if !self.expr_wrappers(index, instruction, span)?.is_empty() {
            return Ok(InlineOperand::Pending);
        }
        let call = &mut self.calls[index];
        if in_place && tag == FullTag::ExprParam {
            let publication_pending = self.evaluator.indexed_root_publication_pending();
            if publication_pending {
                self.evaluator.sync_indexed_root_slots(&mut call.slots, span)?;
            }
            if let Some(slot) = indexed_slot_read(&call.execution, instruction, span)? {
                if !publication_pending && let Some(taken) = self.take_handed_over(index, instruction, span) {
                    return Ok(InlineOperand::Value(taken));
                }
                if !publication_pending && let Some((_, taken)) = self.take_handed_over_bytes(index, instruction, span) {
                    return Ok(InlineOperand::Value(taken));
                }
                let call = &mut self.calls[index];
                match call.slots.get_mut(slot) {
                    Some(LoweredValue::Int(value)) => {
                        return Ok(InlineOperand::Value(LoweredValue::Int(*value)));
                    }
                    Some(held)
                        if !publication_pending
                            && !matches!(held, LoweredValue::Stream(_) | LoweredValue::ResultOk(_))
                            && !call.execution.program().has_scheme_callable_values() =>
                    {
                        super::lowered_freeze_large_slot_list(held);
                        return Ok(InlineOperand::Value(held.clone()));
                    }
                    _ => {}
                }
            }
        }
        let call = &mut self.calls[index];
        if in_place {
            return match self.evaluator.eval_indexed_expr(
                &call.execution,
                instruction,
                &mut call.slots,
                span,
            )? {
                ControlFlow::Continue(value) => Ok(InlineOperand::Value(value)),
                ControlFlow::Break(value) => {
                    self.complete_expression_escape(index, value)?;
                    Ok(InlineOperand::Escaped)
                }
            };
        }
        let (_, payload) = indexed_value(call.execution.instruction_id(instruction), span)?;
        super::indexed_eager_atom_value(&call.execution, tag, payload, &mut call.slots, span)
            .map(InlineOperand::Value)
    }

    fn start_static_call(
        &mut self,
        index: usize,
        execution: &FullExecution<'p>,
        instruction: u32,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let call = execution.static_call(instruction).map_err(|error| indexed_error(error, span))?;
        let kind = match call.target {
            StaticCallTarget::DynamicExternal(name) => self.external_kind(index, name, span)?,
            _ => call.kind,
        };
        let mut values = self.evaluator.take_lowered_slots(0);
        values.reserve(call.slot_count.max(call.arguments.len()));
        self.push_static_arguments(index, execution, call, instruction, 0, kind, values, next)
    }

    fn push_static_arguments(
        &mut self,
        index: usize,
        execution: &FullExecution<'p>,
        call: &StaticCall,
        instruction: u32,
        first: usize,
        kind: CallableKind,
        mut values: Vec<LoweredValue>,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let span = call.span;
        for (ordinal, argument) in call.arguments.iter().enumerate().skip(first) {
            let (argument, splice) = match argument {
                StaticArgument::Default(value) => {
                    values.push(value.clone());
                    continue;
                }
                StaticArgument::DynamicDefault(slot) => {
                    values.push(self.argument_default_for_active(index, call.function, kind, *slot, span)?);
                    continue;
                }
                StaticArgument::Expression { instruction, splice } => (*instruction, *splice),
            };
            let operand = self.eval_inline_operand(index, argument, span)?;
            let evaluated = match operand {
                InlineOperand::Escaped => return Ok(()),
                InlineOperand::Value(value) if self.evaluator.pending_value_block_flow.is_none() => {
                    append_call_argument(&mut values, u32::from(splice), value, span)?;
                    continue;
                }
                InlineOperand::Value(value) => Some(value),
                InlineOperand::Pending => None,
            };
            let rest = FrameContinuation::CallArguments(Box::new(CallArgumentsState {
                kind,
                instruction,
                ordinal,
                values,
                span,
                next: Box::new(next),
            }));
            match evaluated {
                Some(value) => self.push_value(index, FrameValue::Value(value), rest),
                None => self.push_expr(index, argument, span, rest),
            }
            return Ok(());
        }
        if let Some(parameters) = &call.script_main {
            for (value, parameter) in values.iter_mut().zip(parameters) {
                if let Some(text) = super::lowered_str_value(value)
                    && let Some(path) = crate::runtime::eval::script_main_path_argument(parameter, text)
                { *value = LoweredValue::Path(path); }
            }
        }
        let mut resolved = match call.target {
            StaticCallTarget::Program(target) => ResolvedCall {
                applications: self.evaluator.frame_scratch.empty_applications.clone(),
                program: execution.program_owner(),
                function: call.function,
                kind,
                index: target,
            },
            StaticCallTarget::Dynamic => self.resolve_active_call(index, call.function, kind, true, span)?,
            StaticCallTarget::Linked(name) | StaticCallTarget::DynamicExternal(name) => self.resolve_active_external(index, name, span)?,
        };
        if call.generic {
            resolved.applications = self.calls[index].instantiate_call(instruction, resolved.index, span)?;
        }
        self.push_resolved_target(index, resolved, CallArguments::Values(values), span, next)
    }

    fn push_dynamic_arguments(
        &mut self,
        index: usize,
        callee: LoweredValue,
        instruction: u32,
        mut position: CallArgumentPosition,
        mut values: Vec<LoweredValue>,
        mut group_ends: Option<Vec<usize>>,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let layout = self.calls[index]
            .execution
            .program()
            .application_layout(instruction, &self.calls[index].applications)
            .map_err(|error| indexed_error(error, span))?;
        if let Some(layout) = layout {
            group_ends.get_or_insert_with(|| Vec::with_capacity(layout.argument_slots.len()));
        }
        while let Some((argument, next_position)) = call_argument_at(
            &self.calls[index].execution,
            instruction,
            position,
            span,
        )? {
            match argument {
                CallArgumentOperand::Default(slot) => {
                    let resolved = self.resolve_callable_value(index, &callee, span)?;
                    values.push(self.argument_default_for_target(&resolved, slot, span)?);
                    if let Some(group_ends) = &mut group_ends {
                        group_ends.push(values.len());
                    }
                    position = next_position;
                }
                CallArgumentOperand::Expression {
                    instruction: argument,
                    mode,
                } => {
                    if self.evaluator.pending_value_block_flow.is_none() {
                        match self.eval_inline_operand(index, argument, span)? {
                            InlineOperand::Value(value) => {
                                append_call_argument(&mut values, mode.runtime_kind(), value, span)?;
                                if let Some(group_ends) = &mut group_ends {
                                    group_ends.push(values.len());
                                }
                                position = next_position;
                                continue;
                            }
                            InlineOperand::Escaped => return Ok(()),
                            InlineOperand::Pending => {}
                        }
                    }
                    self.push_expr(
                        index,
                        argument,
                        span,
                        FrameContinuation::DynamicArguments(Box::new(DynamicArgumentsState {
                            callee,
                            instruction,
                            position: next_position,
                            mode,
                            values,
                            group_ends,
                            span,
                            next: Box::new(next),
                        })),
                    );
                    return Ok(());
                }
            }
        }
        if self.scalar_fast_path_ready()
            && !self.calls[index].execution.program().has_invocation(instruction)
            && !self.calls[index].execution.program().has_application_call(instruction)
            && let LoweredValue::Callable(callable) = &callee
            && let Some(value) = self.try_eval_callable_scalar_direct(index, callable, &values, span)?
        {
            self.evaluator.recycle_lowered_slots(values);
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        let mut resolved = self.resolve_callable_value(index, &callee, span)?;
        let caller = self.calls[index].execution.program();
        if caller.has_invocation(instruction) {
            if !std::ptr::eq(caller, resolved.program.program()) {
                return Err(RuntimeError::new("indexed-ir", "callable invocation evidence belongs to another program").with_span(span));
            }
            resolved.applications = self.calls[index].instantiate_call(instruction, resolved.index, span)?;
        } else if resolved.program.program().function_requires_invocation(resolved.index).map_err(|error| indexed_error(error, span))?
            && matches!(&callee, LoweredValue::Callable(callable) if callable.instance().is_none_or(|instance| matches!(instance.state, crate::runtime::eval::PreparedCallableState::SchemeValue(_))))
        {
            return Err(RuntimeError::new("indexed-ir", "generic callable has no checked invocation instance").with_span(span));
        }
        let layout = self.calls[index].execution.program().application_layout(instruction, &self.calls[index].applications)
            .map_err(|error| indexed_error(error, span))?;
        let mut values = if let Some(layout) = layout {
            self.arrange_application_arguments(&resolved, values, group_ends.unwrap_or_default(), &layout, span)?
        } else { values };
        self.retain_cross_program_arguments(index, &resolved, &mut values, span)?;
        let arguments = self.bind_dynamic_arguments(&resolved, values, span)?;
        self.push_resolved_target(index, resolved, arguments, span, next)
    }

    fn bind_dynamic_arguments(
        &mut self, resolved: &ResolvedCall<'_>, values: Vec<LoweredValue>, span: Span,
    ) -> Result<CallArguments, RuntimeError> {
        let program = resolved.program.program();
        if resolved.kind == CallableKind::Stream {
            self.evaluator.validate_prepared_arguments(program, resolved.index, &resolved.applications, values.clone(), span)?;
            return Ok(CallArguments::Values(values));
        }
        self.evaluator.bind_and_validate_prepared_arguments(program, resolved.index, &resolved.applications, values, span)
            .map(CallArguments::Slots)
    }

    fn argument_default_for_target(&self, target: &ResolvedCall<'_>, slot: usize, span: Span) -> Result<LoweredValue, RuntimeError> {
        target.program.program().function_view_at(target.index)
            .ok_or_else(|| RuntimeError::new("indexed-ir", "application target has no actual header").with_span(span))?
            .header().map_err(|error| indexed_error(error, span))?.param_defaults.get(slot).and_then(Clone::clone)
            .ok_or_else(|| RuntimeError::new("indexed-ir", "checked omitted argument has no prepared default").with_span(span))
    }

    fn arrange_application_arguments(
        &mut self, resolved: &ResolvedCall<'_>,
        values: Vec<LoweredValue>, group_ends: Vec<usize>,
        layout: &crate::sema::arguments::StaticArgumentBinding, span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        let header = resolved.program.program().function_view_at(resolved.index)
            .ok_or_else(|| RuntimeError::new("indexed-ir", "application target has no actual header").with_span(span))?
            .header().map_err(|error| indexed_error(error, span))?;
        let rest = header.param_rest.iter().position(|rest| *rest);
        let fixed = rest.unwrap_or(header.params.len());
        if group_ends.len() != layout.argument_slots.len()
            || rest.is_some_and(|slot| slot + 1 != header.params.len())
        { return Err(RuntimeError::new("indexed-ir", "application arguments disagree with their prepared layout").with_span(span)); }
        let count = values.len();
        let mut values = values.into_iter();
        let mut slots = (0..fixed).map(|_| None).collect::<Vec<_>>();
        let mut tail = Vec::new();
        let mut previous = 0;
        for (end, slot) in group_ends.into_iter().zip(layout.argument_slots.iter().copied()) {
            if end < previous || end > count { return Err(RuntimeError::new("indexed-ir", "application argument group is invalid").with_span(span)); }
            let length = end - previous;
            previous = end;
            if Some(slot) == rest { tail.extend(values.by_ref().take(length)); }
            else {
                if slot >= fixed || length != 1 || slots[slot].is_some() {
                    return Err(RuntimeError::new("indexed-ir", "application fixed argument has an invalid group").with_span(span));
                }
                slots[slot] = Some(values.next().ok_or_else(|| RuntimeError::new("indexed-ir", "application argument value is missing").with_span(span))?);
            }
        }
        if previous != count { return Err(RuntimeError::new("indexed-ir", "application argument values are unowned").with_span(span)); }
        let omitted = layout.omitted_slots.iter().copied().collect::<std::collections::BTreeSet<_>>();
        let mut ordered = Vec::with_capacity(fixed + tail.len());
        for (slot, value) in slots.into_iter().enumerate() {
            ordered.push(match value {
                Some(value) if !omitted.contains(&slot) => value,
                None if omitted.contains(&slot) => self.argument_default_for_target(resolved, slot, span)?,
                _ => return Err(RuntimeError::new("indexed-ir", "application omission disagrees with its actual slot").with_span(span)),
            });
        }
        ordered.extend(tail);
        Ok(ordered)
    }

    fn push_call(
        &mut self,
        function: LoweredFunctionKey,
        kind: CallableKind,
        values: Vec<LoweredValue>,
        call_span: Span,
        return_to: Option<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let view = self
            .program
            .function_view(function, kind)
            .map_err(|error| indexed_error(error, call_span))?
            .ok_or_else(|| {
                RuntimeError::new("unresolved-lowered-call", function.display_name())
                    .with_span(call_span)
            })?;
        let header = view
            .header()
            .map_err(|error| indexed_error(error, call_span))?;
        let slots = self
            .evaluator
            .bind_lowered_values_owned(header, values, call_span, Some(self.program))?;
        let execution = view
            .execution()
            .map_err(|error| indexed_error(error, call_span))?;
        self.push_call_with_header(function, kind, view, execution, None, header, slots, PreparedInvocationBindings::default(), call_span, return_to)
    }

    fn push_call_in_owner(
        &mut self,
        caller_index: usize,
        resolved: ResolvedCall<'p>,
        arguments: CallArguments,
        call_span: Span,
        return_to: Option<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let is_cross_program = !std::ptr::eq(
            self.calls[caller_index].execution.program(),
            resolved.program.program(),
        );
        let symbol_owner = is_cross_program
            .then(|| resolved.program.program().symbol_owner().enter());
        let view = resolved
            .program
            .program()
            .function_view_at(resolved.index)
            .ok_or_else(|| RuntimeError::new("unresolved-lowered-call", resolved.function.display_name()).with_span(call_span))?;
        let header = view.header().map_err(|error| indexed_error(error, call_span))?;
        let target_program = resolved.program.program();
        let slots = match arguments {
            CallArguments::Slots(slots) => slots,
            CallArguments::Values(values) => self.evaluator.bind_lowered_values_owned(header, values, call_span, Some(target_program))?,
        };
        let execution = FullExecution::for_function(resolved.program.clone(), resolved.index)
            .map_err(|error| indexed_error(error, call_span))?;
        self.push_call_with_header(
            resolved.function,
            resolved.kind,
            view,
            execution,
            symbol_owner,
            header,
            slots,
            resolved.applications,
            call_span,
            return_to,
        )
    }

    fn push_call_with_slots(
        &mut self,
        function: LoweredFunctionKey,
        kind: CallableKind,
        slots: Vec<LoweredValue>,
        call_span: Span,
        return_to: Option<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let view = self
            .program
            .function_view(function, kind)
            .map_err(|error| indexed_error(error, call_span))?
            .ok_or_else(|| {
                RuntimeError::new("unresolved-lowered-call", function.display_name())
                    .with_span(call_span)
            })?;
        let header = view
            .header()
            .map_err(|error| indexed_error(error, call_span))?;
        let execution = view
            .execution()
            .map_err(|error| indexed_error(error, call_span))?;
        self.push_call_with_header(function, kind, view, execution, None, header, slots, PreparedInvocationBindings::default(), call_span, return_to)
    }

    fn push_call_with_header(
        &mut self,
        function: LoweredFunctionKey,
        kind: CallableKind,
        view: FullFunctionView<'_>,
        execution: FullExecution<'p>,
        symbol_owner: Option<crate::symbol::SymbolOwnerGuard>,
        header: &FunctionHeader,
        mut slots: Vec<LoweredValue>,
        applications: PreparedInvocationBindings,
        call_span: Span,
        return_to: Option<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        self.check_call_depth(function, call_span)?;
        if !header.captures.is_empty() {
            self.evaluator
                .hydrate_lowered_captures(header, &mut slots, call_span)?;
        }
        let (body, _) = view
            .body(&execution)
            .map_err(|error| indexed_error(error, call_span))?;
        let cursor = StatementCursor::function_body(&execution, body, call_span)?;
        let definition_span = view
            .definition_span()
            .map_err(|error| indexed_error(error, call_span))?;
        let name = view.traceback_name().map_err(|error| indexed_error(error, call_span))?;
        self.observe_call_enter(function, name, CallEntry::Frame(kind), execution.sources(), definition_span, call_span);
        let scope_id = self.evaluator.enter_owned_host_scope();
        let slot_scopes = self
            .evaluator
            .frame_scratch
            .take_slot_scopes(slots.len(), scope_id);
        let namespace = execution.program().binding_namespace();
        let binding_namespace_lease = if self
            .calls
            .last()
            .is_some_and(|caller| caller.holds_binding_namespace(namespace))
        {
            None
        } else {
            self.evaluator.retain_call_binding_namespace(namespace)
        };
        self.evaluator.bind_captured_variables(&header.captures, &mut slots);
        self.calls.push(CallFrame {
            owner: FrameOwner::Function(function, kind),
            producer: false,
            cancelled: false,
            scope_id,
            execution,
            applications,
            last_instantiation: None,
            namespace_guards: FrameNamespaceGuards::new(binding_namespace_lease, symbol_owner),
            slots: FrameSlots::Owned(slots),
            slot_scopes,
            call_span,
            definition_span,
            work: {
                let mut work = self.evaluator.frame_scratch.take_work();
                work.push(FrameWork::Statements {
                    cursor,
                    complete_call: true,
                    scope_id: None,
                });
                work
            },
            defers: Vec::new(),
            block_scopes: Vec::new(),
            block_defer_offsets: Vec::new(),
            return_to: return_to.map(|next| self.evaluator.frame_scratch.take_continuation(next)),
        });
        Ok(())
    }

    fn check_call_depth(&self, function: LoweredFunctionKey, call_span: Span) -> Result<(), RuntimeError> {
        if self.evaluator.call_stack.len() >= MAX_CALL_DEPTH {
            // The innermost calls name the cycle; the whole path would be
            // ten thousand lines of it.
            let open = &self.evaluator.call_stack;
            let mut path = open[open.len() - STACK_OVERFLOW_PATH_CALLS..]
                .iter()
                .map(|frame| frame.name.text())
                .collect::<Vec<_>>();
            path.push(function.display_name());
            return Err(RuntimeError::new(
                "stack-overflow",
                format!(
                    "more than {MAX_CALL_DEPTH} calls are open; the innermost are {}",
                    path.join(" -> ")
                ),
            )
            .with_span(call_span));
        }
        Ok(())
    }

    fn observe_call_enter(
        &mut self,
        function: LoweredFunctionKey,
        name: crate::trace::TracebackName,
        entry: CallEntry,
        sources: &crate::source::SourceMap,
        definition_span: Span,
        call_span: Span,
    ) {
        let kind = match entry {
            CallEntry::Frame(kind) => kind,
            CallEntry::ScalarPlan => CallableKind::Pure,
        };
        let (frame_kind, enter_kind) = match kind {
            CallableKind::Pure => (TracebackFrameKind::Pure, TraceKind::PureEnter),
            CallableKind::Proc => (TracebackFrameKind::Proc, TraceKind::ProcEnter),
            CallableKind::Stream => (TracebackFrameKind::Stream, TraceKind::StreamEnter),
        };
        // Tracing is off unless a tool turned it on, and rendering a function's
        // display name allocates; only do it when an event will use it.
        if matches!(kind, CallableKind::Proc | CallableKind::Pure) {
            let kind = match kind { CallableKind::Proc => crate::runtime::eval::SiteKind::Proc, _ => crate::runtime::eval::SiteKind::Pure };
            if let Some(profile) = &mut self.evaluator.profile {
                let route = match entry {
                    CallEntry::Frame(_) => CallRoute::Frame,
                    CallEntry::ScalarPlan => CallRoute::ScalarPlan,
                };
                profile.enter_call(kind, function, definition_span, call_span, sources, route);
            }
        }
        if self.evaluator.trace_enabled {
            let name = function.display_name();
            self.evaluator.trace_enter_with_definition(
                enter_kind,
                Some(call_span),
                Some(definition_span),
                Some(&name),
                TracePayload::None,
            );
        }
        // A call starts only once any earlier `Err` was handled.
        self.evaluator.pending_traceback = None;
        self.evaluator.call_stack.push(TracebackFrame {
            kind: frame_kind,
            name,
            definition_span: Some(definition_span),
            call_span: Some(call_span),
        });
    }

    fn damaged_root(&self, index: usize) -> Option<&crate::runtime::eval::IndexedRootSlots> {
        self.evaluator.indexed_root_slots.as_deref().filter(|root| !root.faults.is_empty()
            && root.address == self.calls[index].slots.as_ptr() as usize)
    }

    fn check_defer_bindings(&self, index: usize, expression: u32) -> Result<(), RuntimeError> {
        let Some(root) = self.damaged_root(index) else { return Ok(()) };
        let call = &self.calls[index];
        for &(slot, fault) in &root.faults {
            if !call.execution.can_run_defer_without_slot(expression, slot) {
                let binding = root.bindings[slot].as_ref().expect("only tracked bindings have refresh faults");
                return Err(fault.error(binding, call.call_span));
            }
        }
        Ok(())
    }

    fn check_damaged_frame(&self, index: usize) -> Result<(), RuntimeError> {
        let Some(root) = self.damaged_root(index) else { return Ok(()) };
        let call = &self.calls[index];
        if matches!(call.work.last(), Some(FrameWork::Discard(_) | FrameWork::CleanupGroup(_) | FrameWork::FinishError)) {
            return Ok(());
        }
        if let Some(boundary) = self.cleanup_action_boundary(index)
            && let Some(FrameWork::CleanupGroup(group)) = boundary.checked_sub(1).and_then(|i| call.work.get(i))
        {
            return self.check_defer_bindings(index, group.defers[group.next_defer].value());
        }
        Err(root.fault(call.call_span).expect("damaged root carries a refresh fault"))
    }

    #[inline]
    fn refresh_root_slots(&mut self, index: usize) -> Result<(), RuntimeError> {
        if self.evaluator.root_refresh_pending {
            let call = &mut self.calls[index];
            self.evaluator.sync_indexed_root_slots(&mut call.slots, call.call_span)?;
            self.check_damaged_frame(index)?;
        }
        Ok(())
    }

    fn step(&mut self, index: usize) -> Result<(), RuntimeError> {
        if self.evaluator.root_refresh_pending {
            let call = &mut self.calls[index];
            self.evaluator.sync_indexed_root_slots(&mut call.slots, call.call_span)?;
            self.check_damaged_frame(index)?;
        }
        if let Some(FrameWork::Statements { .. }) = self.calls[index].work.last() {
            return self.step_statements(index);
        }
        if matches!(self.calls[index].work.last(), Some(FrameWork::Discard(_))) {
            return self.step_discard(index);
        }
        if matches!(
            self.calls[index].work.last(),
            Some(FrameWork::CleanupGroup(_))
        ) {
            return self.step_cleanup_group(index);
        }
        if matches!(self.calls[index].work.last(), Some(FrameWork::ForStream(_))) {
            return self.step_for_stream(index);
        }
        if matches!(self.calls[index].work.last(), Some(FrameWork::ForWorkList(_))) {
            return self.step_for_work_list(index);
        }
        let work = self.calls[index].work.pop().expect("indexed frame work");
        match work {
            FrameWork::ClearSlots(slots) => {
                for slot in slots {
                    self.calls[index].slots[slot] = LoweredValue::Unit;
                }
                Ok(())
            }
            FrameWork::CleanupGroup(_) | FrameWork::CleanupBoundary(_) | FrameWork::Discard(_) => {
                unreachable!("cleanup and discard work is stepped in place")
            }
            FrameWork::ForStream(_) => unreachable!("stream loop work is stepped in place"),
            FrameWork::ForWorkList(_) => unreachable!("work-list loop work is stepped in place"),
            FrameWork::GuardFailureEnd(span) => {
                Err(RuntimeError::new("guard", "guard else block must diverge").with_span(span))
            }
            FrameWork::ExpressionBoundary(state) => {
                let WorkExpressionBoundaryState { policy, next } = *state;
                if matches!(policy, ExpressionBoundaryPolicy::Context(_)) {
                    self.open_context_boundaries = self.open_context_boundaries.saturating_sub(1);
                }
                if self.calls[index].cancelled {
                    // A cancelled body replays only cleanup. Restore the scope
                    // this boundary opened and skip its continuation: feeding a
                    // placeholder value into body computation (selecting match
                    // arms, for one) can fail on a value the body never produced.
                    if let ExpressionBoundaryPolicy::Scope(restore) = policy {
                        self.evaluator.restore_indexed_context_scope(restore);
                    }
                    return Ok(());
                }
                let value = match policy {
                    ExpressionBoundaryPolicy::Capture { .. } => {
                        LoweredValue::ResultOk(Box::new(LoweredValue::Unit))
                    }
                    ExpressionBoundaryPolicy::Scope(restore) => {
                        self.evaluator.restore_indexed_context_scope(restore);
                        lowered_result_ok(LoweredValue::Unit)
                    }
                    ExpressionBoundaryPolicy::Retry(state) => {
                        return self.finish_retry_attempt(
                            index,
                            state,
                            LoweredValue::Unit,
                            next,
                        );
                    }
                    _ => LoweredValue::Unit,
                };
                self.push_value(index, FrameValue::Value(value), next);
                Ok(())
            }
            FrameWork::CompCleanup(streams) => self.cleanup_comp_streams(index, streams),
            FrameWork::Statements { .. } => unreachable!("statement lists step in place"),
            FrameWork::Expr(state) => { let WorkExprState {
                instruction,
                span,
                next,
            } = state; self.eval_expr(index, instruction, span, next) },
            FrameWork::Assertion(state) => self.step_assertion(index, state),
            FrameWork::Value(state) => { let WorkValueState { value, next } = state; self.continue_value(index, value, next) },
            FrameWork::ForMap {
                target,
                mut cursor,
                body,
                span,
            } => {
                self.evaluator.service_pending_signal(span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
                let item = cursor.next();
                if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", item.is_some()); }
                if let Some(item) = item {
                    bind_lowered_comp_target(&target, item, &mut self.calls[index].slots, span)?;
                    self.calls[index].work.push(FrameWork::ForMap {
                        target,
                        cursor,
                        body,
                        span,
                    });
                    self.push_statement_block(index, body, span)?;
                }
                Ok(())
            }
            FrameWork::ForScalars {
                target,
                mut cursor,
                body,
                span,
            } => {
                self.evaluator.service_pending_signal(span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
                let item = cursor.next();
                if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", item.is_some()); }
                if let Some(item) = item {
                    bind_lowered_comp_target(&target, item, &mut self.calls[index].slots, span)?;
                    self.calls[index].work.push(FrameWork::ForScalars {
                        target,
                        cursor,
                        body,
                        span,
                    });
                    self.push_statement_block(index, body, span)?;
                }
                Ok(())
            }
            FrameWork::ForItems {
                target,
                items,
                index: item_index,
                body,
                span,
            } => self.step_for_items(index, target, items, item_index, body, span),
            FrameWork::ForRange { slot, next, remaining, descending, body, span } => {
                self.calls[index].work.push(FrameWork::ForRange { slot, next, remaining, descending, body, span });
                self.step_for_range(index, slot, body, span)
            }
            FrameWork::ForPipeline {
                binding,
                pipeline,
                body,
                span,
            } => self.step_for_pipeline(index, binding, pipeline, body, span),
            FrameWork::StageValue(state) => self.step_stage_value(index, state),
            FrameWork::ForStrLines {
                slot,
                text,
                cursor,
                line_count,
                body,
                span,
            } => self.step_for_str_lines(index, slot, text, cursor, line_count, body, span),
            FrameWork::While {
                condition,
                body,
                span,
            } => self.step_while(index, condition, body, span),
            FrameWork::Loop {
                body,
                span,
                completion,
            } => {
                let completion = if let Some(completion) = completion {
                    self.evaluator.service_pending_signal(span)?;
                    if self.evaluator.shutting_down() {
                        self.push_value(
                            index,
                            FrameValue::Value(LoweredValue::Unit),
                            *completion,
                        );
                        return Ok(());
                    }
                    Some(completion)
                } else {
                    None
                };
                self.calls[index].work.push(FrameWork::Loop {
                    body,
                    span,
                    completion,
                });
                self.push_statement_block(index, body, span)
            }
            FrameWork::PatternWhile {
                condition,
                body,
                captures,
                span,
            } => {
                self.evaluator.service_pending_signal(span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
                self.calls[index].work.push(FrameWork::PatternWhile {
                    condition,
                    body,
                    captures: captures.clone(),
                    span,
                });
                self.open_pattern_scope(index, captures);
                self.push_expr(
                    index,
                    condition,
                    span,
                    FrameContinuation::PatternWhile { body, span },
                );
                Ok(())
            }
            FrameWork::Finish(flow) => self.finish_deferred_call(index, flow),
            FrameWork::FinishError => self.finish_error_deferred_call(index),
        }
    }

    /// Runs the next statement of the list on top of the work stack. The list
    /// stays in place and comes off the stack once it is exhausted.
    fn step_statements(&mut self, index: usize) -> Result<(), RuntimeError> {
        if index == 0 && let Some(parser) = self.cli_entry.as_ref() {
            let slots = &self.calls[index].slots[..parser.parameter_count()];
            if !slots.iter().any(|value| matches!(value, LoweredValue::OmittedArgument)) {
                let values = slots.iter().cloned().map(LoweredValue::into_value).collect::<Vec<_>>();
                parser.validate_resolved_arguments(&values, &self.evaluator.command_name)?;
                self.cli_entry = None;
            }
        }
        let statement = {
            let call = &mut self.calls[index];
            let Some(FrameWork::Statements { cursor, .. }) = call.work.last_mut() else {
                unreachable!("step_statements runs a statement list");
            };
            if let StatementCursor::Rows(row) = *cursor {
                return self.step_statement_rows(index, row);
            }
            if self.pending_error.is_none() {
                self.evaluator.rearm_swallowed_interruptions();
            }
            self.evaluator.service_pending_signal(call.call_span)?;
            self.evaluator.shutdown_abort(call.call_span)?;
            cursor.next(&call.execution, call.call_span)?
        };
        let Some(statement) = statement else {
            return self.finish_block_record(index);
        };
        self.eval_statement(index, statement)
    }

    /// Takes an exhausted statement list off the work stack, closing its
    /// scope or completing its call.
    #[inline(always)]
    fn finish_block_record(&mut self, index: usize) -> Result<(), RuntimeError> {
        let Some(FrameWork::Statements {
            complete_call,
            scope_id,
            ..
        }) = self.calls[index].work.pop()
        else {
            unreachable!("step_statements runs a statement list");
        };
        if complete_call {
            self.complete_call(index, StmtFlow::None)
        } else {
            if let Some(scope_id) = scope_id {
                self.exit_block_scope(
                    index,
                    scope_id,
                    false,
                    true,
                    CleanupFailureResources::Retain,
                )?;
            }
            Ok(())
        }
    }

    fn check_statement_interruptions(&mut self, span: Span) -> Result<(), RuntimeError> {
        if self.pending_error.is_none() {
            self.evaluator.rearm_swallowed_interruptions();
        }
        self.evaluator.service_pending_signal(span)?;
        self.evaluator.shutdown_abort(span)
    }

    fn step_scan_lines(
        &mut self,
        index: usize,
        text_slot: usize,
        line_slot: usize,
        mut checks: ListView<'_, ScanCheck>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let call = &mut self.calls[index];
        let check_start = checks.position();
        for check in checks.by_ref() {
            check.map_err(|error| indexed_error(error, span))?;
        }
        checks
            .resume(check_start)
            .map_err(|error| indexed_error(error, span))?;

        let (source, start, end) = if let Some((text, start, end)) =
            lowered_str_parts(&call.slots[text_slot])
        {
            (ScanLinesSource::Text(text), start, end)
        } else if let Some((bytes, start, end)) = lowered_bytes_parts(&call.slots[text_slot]) {
            (ScanLinesSource::Bytes(bytes), start, end)
        } else {
            return Err(RuntimeError::new("type-error", "ScanLines expected Str or Bytes")
                .with_span(span));
        };
        let bytes = source.bytes();
        let mut cursor = start;
        let mut line_count = 0u32;
        while cursor < end {
            let newline = memchr::memchr(b'\n', &bytes[cursor..end]).map(|offset| cursor + offset);
            let line_end = newline.unwrap_or(end);
            let view_end = if line_end > cursor && bytes[line_end - 1] == b'\r' {
                line_end - 1
            } else {
                line_end
            };
            line_count = line_count.wrapping_add(1);
            if line_count & 63 == 0 {
                self.evaluator.service_pending_signal(span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
            }
            match &source {
                ScanLinesSource::Text(text) => {
                    assign_lowered_str_view(&mut call.slots[line_slot], text, cursor, view_end);
                }
                ScanLinesSource::Bytes(bytes) => {
                    assign_lowered_bytes_view(&mut call.slots[line_slot], bytes, cursor, view_end);
                }
            }
            checks
                .resume(check_start)
                .map_err(|error| indexed_error(error, span))?;
            for check in checks.by_ref() {
                let check = check.map_err(|error| indexed_error(error, span))?;
                let matches = match check.condition {
                    ScanConditionView::TrimEmpty => {
                        lowered_trim_is_empty_value(&call.slots[line_slot], span)?
                    }
                    ScanConditionView::TrimStartsWith(needle) => lowered_trim_str_predicate_value(
                        &call.slots[line_slot],
                        LoweredStrPredicate::StartsWith,
                        needle,
                        span,
                    )?,
                    ScanConditionView::StartsWith(needle) => lowered_str_predicate_text(
                        &call.slots[line_slot],
                        LoweredStrPredicate::StartsWith,
                        needle,
                        span,
                    )?,
                };
                if matches {
                    Self::check_par_map_assignment(self.evaluator, &call.execution, check.counter_slot, span)?;
                    if let LoweredValue::Int(ref mut value) = call.slots[check.counter_slot] {
                        *value += 1;
                        self.evaluator.publish_indexed_root_assignment(&mut call.slots, check.counter_slot, span)?;
                    }
                    break;
                }
            }
            let Some(newline) = newline else {
                break;
            };
            cursor = newline + 1;
        }
        call.slots[line_slot] = LoweredValue::Unit;
        Ok(())
    }

    fn step_scan_bytes(
        &mut self,
        index: usize,
        config: ScanBytesView<'_>,
    ) -> Result<(), RuntimeError> {
        let call = &mut self.calls[index];
        let Some((line, start, end)) = lowered_bytes_parts(&call.slots[config.line_slot]) else {
            return Err(RuntimeError::new("type-error", "ScanBytes expected Bytes")
                .with_span(config.span));
        };
        let bytes = &line[start..end];
        let mut block_depth = match call.slots[config.block_depth_slot] {
            LoweredValue::Int(value) => value,
            _ => {
                return Err(RuntimeError::new(
                    "type-error",
                    "ScanBytes block depth expected Int",
                )
                .with_span(config.span));
            }
        };
        let mut index = 0usize;
        let mut code_seen = false;
        let mut comment_seen = false;
        let mut in_string = false;
        let mut string_delim = -1i64;
        let mut escaped = false;
        while index < bytes.len() {
            if index & 4095 == 0 {
                self.evaluator.service_pending_signal(config.span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
            }
            let byte = i64::from(bytes[index]);
            let next_byte = bytes.get(index + 1).copied().map(i64::from).unwrap_or(-1);
            if block_depth > 0 {
                comment_seen = true;
                if byte == 42 && next_byte == 47 {
                    Self::check_par_map_assignment(self.evaluator, &call.execution, config.block_depth_slot, config.span)?;
                    block_depth -= 1;
                    index += 2;
                } else {
                    index += 1;
                }
            } else if in_string {
                code_seen = true;
                if escaped {
                    escaped = false;
                } else if byte == 92 {
                    escaped = true;
                } else if byte == string_delim {
                    in_string = false;
                }
                index += 1;
            } else if byte == 34 || byte == 39 || byte == 96 {
                code_seen = true;
                in_string = true;
                string_delim = byte;
                index += 1;
            } else if byte == 47 && next_byte == 47 {
                comment_seen = true;
                index = bytes.len();
            } else if byte == 47 && next_byte == 42 {
                comment_seen = true;
                Self::check_par_map_assignment(self.evaluator, &call.execution, config.block_depth_slot, config.span)?;
                block_depth = 1;
                index += 2;
            } else {
                if byte != 32 && byte != 9 {
                    code_seen = true;
                }
                index += 1;
            }
        }
        call.slots[config.block_depth_slot] = LoweredValue::Int(block_depth);
        call.slots[config.code_seen_slot] = LoweredValue::Bool(code_seen);
        call.slots[config.comment_seen_slot] = LoweredValue::Bool(comment_seen);
        call.slots[config.in_string_slot] = LoweredValue::Bool(in_string);
        call.slots[config.string_delim_slot] = LoweredValue::Int(string_delim);
        call.slots[config.escaped_slot] = LoweredValue::Bool(escaped);
        for slot in [config.block_depth_slot, config.code_seen_slot, config.comment_seen_slot,
            config.in_string_slot, config.string_delim_slot, config.escaped_slot] {
            self.evaluator.publish_indexed_root_assignment(&mut call.slots, slot, config.span)?;
        }
        Ok(())
    }

    /// Evaluates an operand of an admitted statement. The verifier proved it
    /// in place and free of the wrappers that would hand it to frames.
    #[inline(always)]
    fn eval_immediate_operand(&mut self, index: usize, operand: ImmediateOperand, span: Span) -> Result<Option<LoweredValue>, RuntimeError> {
        let call = &mut self.calls[index];
        if operand.node != NO_NODE && !self.evaluator.indexed_root_publication_pending() {
            return super::values::eval_immediate_node(&call.execution, operand.node, &mut call.slots, span).map(Some);
        }
        if operand.mode != OperandMode::InPlace {
            if operand.mode == OperandMode::Lazy {
                return self.eval_immediate_lazy(index, operand.instruction);
            }
            let (tag, payload) = indexed_value(call.execution.instruction_id(operand.instruction), span)?;
            let value = super::indexed_eager_atom_value(&call.execution, tag, payload, &mut call.slots, span)?;
            if tag == FullTag::ExprParam {
                return super::materialize_indexed_callable(self.evaluator, &call.execution, &call.applications, operand.instruction, value, span).map(Some);
            }
            return Ok(Some(value));
        }
        match self.evaluator.eval_indexed_expr(&call.execution, operand.instruction, &mut call.slots, span)? {
            ControlFlow::Continue(value) => Ok(Some(value)),
            ControlFlow::Break(value) => {
                self.complete_expression_escape(index, value)?;
                Ok(None)
            }
        }
    }

    /// Evaluates a lazy `and` or `or` as the frame route does: each operand at
    /// the operator's span, converted to `Bool`, the right one only when the
    /// left does not decide, with the frame route's coverage outcomes.
    #[inline(never)]
    fn eval_immediate_lazy(&mut self, index: usize, lazy: u32) -> Result<Option<LoweredValue>, RuntimeError> {
        let lazy = self.calls[index].execution.immediate_lazy(lazy);
        let spans = if let Some(coverage) = &self.evaluator.coverage {
            let execution = &self.calls[index].execution;
            let spans = (execution.statement_span(lazy.sites.0), execution.statement_span(lazy.sites.1));
            for source_span in [spans.0, spans.1].into_iter().flatten() {
                for outcome in [CoverageOutcome::Bool(false), CoverageOutcome::Bool(true)] {
                    coverage_count(coverage, execution.sources(), source_span, Some(outcome), 0);
                }
            }
            Some(spans)
        } else {
            None
        };
        let Some(left) = self.eval_immediate_operand(index, lazy.left, lazy.span)? else {
            return Ok(None);
        };
        let left = lowered_condition_bool(left, lazy.span)?;
        if let Some((Some(source_span), _)) = spans {
            self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "bool", left);
        }
        if left != lazy.and {
            return Ok(Some(LoweredValue::Bool(left)));
        }
        let Some(right) = self.eval_immediate_operand(index, lazy.right, lazy.span)? else {
            return Ok(None);
        };
        let right = lowered_condition_bool(right, lazy.span)?;
        if let Some((_, Some(source_span))) = spans {
            self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "bool", right);
        }
        Ok(Some(LoweredValue::Bool(right)))
    }

    /// The frame route's in-place slot assignment; `Pending` hands the
    /// statement to frames before anything is evaluated.
    #[inline(always)]
    fn assign_slot_in_place(
        &mut self,
        index: usize,
        execution: &FullExecution<'p>,
        slot: usize,
        op: AssignOp,
        value_raw: u32,
        value_span: Span,
    ) -> Result<SlotStore, RuntimeError> {
        let (vtag, _) = indexed_value(execution.instruction_id(value_raw), value_span)?;
        if vtag == FullTag::ExprDirectPureCall
            && !execution.program().has_scheme_callable_values()
            && let Some(plan) = execution.scalar_call(value_raw)
            && let Some(evaluated) = Self::try_eval_scalar_call_direct(self.evaluator, &self.calls[index].slots, execution, plan)
        {
            self.apply_fast_slot_assignment(index, slot, op, evaluated, false, value_span)?;
            return Ok(SlotStore::Stored);
        }
        if matches!(vtag, FullTag::ExprTypedCall | FullTag::ExprDynamicCall)
            && !execution.program().has_scheme_callable_values()
            && let Some(site) = execution.fast_callable_site(value_raw)
            && let Some(evaluated) = Self::try_eval_fast_callable_site(self.evaluator, &self.calls[index].slots, execution, site)
        {
            self.apply_fast_slot_assignment(index, slot, op, evaluated, false, value_span)?;
            return Ok(SlotStore::Stored);
        }
        if op == AssignOp::Set
            && let Some((right, sum_span)) = self.list_sum_overwrites_left(index, execution, value_raw, slot, value_span)?
        {
            let left = self.calls[index].slots[slot].clone();
            match self.try_eval_fast_expr(index, right, sum_span, 6)? {
                InlineOperand::Value(addend) => {
                    self.assign_list_sum(index, slot, left, addend, sum_span, value_span)?;
                    return Ok(SlotStore::Stored);
                }
                InlineOperand::Escaped => return Ok(SlotStore::Escaped),
                InlineOperand::Pending => {}
            }
        }
        // A method may consume the slot this overwrites, which only the frame
        // route's assignment lets it do.
        let method = match vtag {
            FullTag::ExprTry => {
                let (tag, payload) = indexed_value(execution.instruction_id(value_raw), value_span)?;
                matches!(ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, value_span))?,
                    ExprView::Try { value, .. } if execution.instruction_id(value.raw()).is_ok_and(|(tag, _)| tag == FullTag::ExprMethod))
            }
            tag => tag == FullTag::ExprMethod,
        };
        if !(op == AssignOp::Set && method) {
            let (value_raw, singleton) = if matches!(vtag, FullTag::ExprDirectPureCall | FullTag::ExprTypedCall | FullTag::ExprDynamicCall) {
                (value_raw, false)
            } else {
                indexed_assignment_operand(execution, value_raw, op, value_span)?
            };
            let handover = (op == AssignOp::Set && !singleton)
                .then(|| self.spread_handover_guard(index, execution, value_raw, value_span, slot))
                .flatten();
            let evaluated = self.try_eval_fast_expr(index, value_raw, value_span, 6)?;
            drop(handover);
            match evaluated {
                InlineOperand::Value(evaluated) => {
                    self.apply_fast_slot_assignment(index, slot, op, evaluated, singleton, value_span)?;
                    return Ok(SlotStore::Stored);
                }
                InlineOperand::Escaped => return Ok(SlotStore::Escaped),
                InlineOperand::Pending => {}
            }
        }
        Ok(SlotStore::Pending)
    }

    /// Stores `left + addend` into `slot`, which held the list `left` and was
    /// frozen for the sum, extending its storage when no one else holds it.
    fn assign_list_sum(
        &mut self, index: usize, slot: usize, left: LoweredValue, addend: LoweredValue, sum_span: Span, value_span: Span,
    ) -> Result<(), RuntimeError> {
        let mut prefix = None;
        let left = take_consumed_list_operand(self.evaluator, |items| prefix = Some(items), &mut self.calls[index].slots, Some(slot), left, &addend);
        let sum = lowered_binary_value(BinaryOp::Add, left, addend, sum_span)?;
        let list_prefix = match &prefix {
            Some(RootPrefix::List(items)) => Some(items),
            _ => None,
        };
        self.check_context_assignment_with_list_prefix(index, slot, &sum, list_prefix, value_span)?;
        let assignment = match prefix {
            Some(RootPrefix::List(prefix)) => self.finish_list_append(index, slot, prefix, sum),
            Some(_) => unreachable!("a list sum retains a list prefix"),
            None => SlotAssignment::Pending(sum),
        };
        self.store_assignment(index, slot, assignment, value_span)
    }

    /// Runs an admitted loop body. `polled` says that nothing has run since the
    /// last statement checkpoint, so a first row that does work takes none; the
    /// row that ends the body always takes one, which bounds every loop.
    fn run_immediate_block(&mut self, index: usize, body: u32, span: Span, polled: bool) -> Result<bool, RuntimeError> {
        if !self.scalar_fast_path_ready() || index == 0 && self.cli_entry.is_some() {
            self.push_statement_block(index, body, span)?;
            return Ok(false);
        }
        let rows = self.calls[index].execution.immediate_block_rows(body).expect("the driver runs only admitted blocks");
        let run = if self.evaluator.coverage.is_some() {
            self.run_immediate_rows::<true>(index, rows, HandOffEntry::Block, polled)?
        } else {
            self.run_immediate_rows::<false>(index, rows, HandOffEntry::Block, polled)?
        };
        Ok(match run {
            BlockRun::Completed | BlockRun::Continued => true,
            BlockRun::Left => false,
            BlockRun::HandOff => unreachable!("the outermost block hands its statement off itself"),
        })
    }

    /// Opens a block record for each block the driver left at a `Frames`
    /// row, outermost first, each resuming at its next row, and starts the
    /// statement on frames above them. The first `kept` blocks already have
    /// their records. A block opens its scope here, after the rows it ran,
    /// which bind only plain data and register no cleanup.
    #[cold]
    #[inline(never)]
    fn hand_off_statement(&mut self, index: usize, kept: usize) -> Result<(), RuntimeError> {
        let rows = std::mem::take(&mut self.hand_off);
        let (&statement, resume) = rows.split_first().expect("a hand-off names its statement");
        for &row in resume.iter().rev().skip(kept) {
            self.push_block_record(index, StatementCursor::Rows(row));
        }
        self.hand_off = rows;
        self.hand_off.clear();
        match self.pending_call.take() {
            Some(call) if call.store == CallStore::Return => {
                let span = self.calls[index].call_span;
                let next = FrameContinuation::Return {
                    transfers_resource: self.calls[index].execution.transfers_resource(statement),
                    application: self.calls[index].execution.program().application_return(statement, &self.calls[index].applications)
                        .map_err(|error| indexed_error(error, span))?,
                };
                self.push_expr(index, call.value, span, next);
                Ok(())
            }
            Some(call) => self.push_call_operand(index, call),
            None => self.eval_statement(index, statement),
        }
    }

    /// Starts a pending `Call` row's operand on frames with the continuation
    /// the frame route's statement pushes after the same in-place attempt.
    fn push_call_operand(&mut self, index: usize, call: PendingCall) -> Result<(), RuntimeError> {
        match call.store {
            CallStore::Let => {
                let span = self.calls[index].call_span;
                self.start_operand(index, call.value, span, FrameContinuation::Store(call.slot))
            }
            CallStore::Assign => {
                let execution = self.calls[index].execution.thread_local();
                let (value, singleton) = indexed_assignment_operand(&execution, call.value, call.op, call.span)?;
                self.start_operand(index, value, call.span, call.assignment(singleton))
            }
            CallStore::AssignInt => self.start_operand(index, call.value, call.span, call.assignment(false)),
            CallStore::Return => unreachable!("a hand-off starts its return itself"),
        }
    }

    fn start_operand(&mut self, index: usize, instruction: u32, span: Span, next: FrameContinuation) -> Result<(), RuntimeError> {
        if self.evaluator.root_refresh_pending {
            self.push_expr(index, instruction, span, next);
            return Ok(());
        }
        self.eval_expr(index, instruction, span, next)
    }

    #[inline(always)]
    fn push_assign_operand(
        &mut self,
        index: usize,
        execution: &FullExecution<'_>,
        slot: usize,
        op: AssignOp,
        value: u32,
        check: Option<LoweredTypeCheck>,
        value_span: Span,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        let (value, singleton) = indexed_assignment_operand(execution, value, op, value_span)?;
        self.push_expr(
            index,
            value,
            value_span,
            FrameContinuation::Assign(AssignState {
                root_prefix: None,
                slot,
                op,
                singleton,
                check,
                span: value_span,
                transfers_resource,
            }),
        );
        Ok(())
    }

    #[inline(always)]
    fn push_assign_int_operand(&mut self, index: usize, slot: usize, op: AssignOp, value: u32, value_span: Span, transfers_resource: bool) {
        self.push_expr(
            index,
            value,
            value_span,
            FrameContinuation::Assign(AssignState {
                root_prefix: None,
                slot,
                op,
                singleton: false,
                check: None,
                span: value_span,
                transfers_resource,
            }),
        );
    }

    /// Resumes an admitted block at `row` from its record on top of the work
    /// stack; the record comes off once the block ends.
    #[inline(never)]
    fn step_statement_rows(&mut self, index: usize, row: u32) -> Result<(), RuntimeError> {
        if !self.scalar_fast_path_ready() {
            self.check_statement_interruptions(self.calls[index].call_span)?;
            if self.calls[index].execution.immediate_row(row) == ImmediateRow::End {
                return self.finish_block_record(index);
            }
            self.set_resume_row(index, row + 1);
            return self.eval_statement(index, self.calls[index].execution.immediate_statement(row));
        }
        let run = if self.evaluator.coverage.is_some() {
            self.run_immediate_rows::<true>(index, row, HandOffEntry::Record, false)?
        } else {
            self.run_immediate_rows::<false>(index, row, HandOffEntry::Record, false)?
        };
        match run {
            BlockRun::Completed => self.finish_block_record(index),
            BlockRun::Continued => self.continue_loop(index),
            BlockRun::Left => Ok(()),
            BlockRun::HandOff => unreachable!("the outermost block hands its statement off itself"),
        }
    }

    /// Ends a hand-off at the block where the run entered: a nested block
    /// returns it to its parent, and the outermost block gives each open
    /// block its record and starts the statement on frames.
    fn finish_hand_off(&mut self, index: usize, entry: HandOffEntry) -> Result<BlockRun, RuntimeError> {
        match entry {
            HandOffEntry::Nested => return Ok(BlockRun::HandOff),
            HandOffEntry::Block => self.hand_off_statement(index, 0)?,
            HandOffEntry::Record => {
                let outer = *self.hand_off.last().expect("a hand-off resumes its own block");
                self.set_resume_row(index, outer);
                self.hand_off_statement(index, 1)?;
            }
        }
        Ok(BlockRun::Left)
    }

    fn set_resume_row(&mut self, index: usize, row: u32) {
        let Some(FrameWork::Statements { cursor, .. }) = self.calls[index].work.last_mut() else {
            unreachable!("a resumed block keeps its record on top")
        };
        *cursor = StatementCursor::Rows(row);
    }

    /// The driver's `Frames` row: the run stops before the statement, which
    /// the caller starts on frames once each open block has its record.
    #[cold]
    #[inline(never)]
    fn stop_at_frames_row(&mut self, index: usize, row: u32, entry: HandOffEntry) -> Result<BlockRun, RuntimeError> {
        self.hand_off.clear();
        self.hand_off.push(self.calls[index].execution.immediate_statement(row));
        self.hand_off.push(row + 1);
        self.finish_hand_off(index, entry)
    }

    /// Runs a block's rows; `COVERED` emits the coverage events the frame
    /// route emits for the same statements.
    fn run_immediate_rows<const COVERED: bool>(&mut self, index: usize, mut row: u32, entry: HandOffEntry, mut polled: bool) -> Result<BlockRun, RuntimeError> {
        let call_span = self.calls[index].call_span;
        loop {
            self.refresh_root_slots(index)?;
            let statement = self.calls[index].execution.immediate_row(row);
            if !std::mem::take(&mut polled) || matches!(statement, ImmediateRow::End | ImmediateRow::Continue) {
                self.check_statement_interruptions(call_span)?;
            }
            if COVERED && matches!(statement, ImmediateRow::Frames) {
                return self.stop_at_frames_row(index, row, entry);
            }
            let covered = COVERED.then(|| self.calls[index].execution.immediate_statement(row));
            row += 1;
            if matches!(statement, ImmediateRow::End) {
                return Ok(BlockRun::Completed);
            }
            if let Some(instruction) = covered && let Some(span) = self.calls[index].execution.statement_span(instruction) {
                self.evaluator.coverage_hit(self.calls[index].execution.sources(), span, None);
            }
            if self.evaluator.pending_traceback.is_some() {
                self.evaluator.pending_traceback = None;
            }
            match statement {
                ImmediateRow::Let { slot, value } => {
                    // Only an atom names an instruction that may be a slot read.
                    let atom = value.mode == OperandMode::Atom;
                    let evaluated = match atom.then(|| self.take_handed_over(index, value.instruction, call_span)).flatten() {
                        Some(taken) => taken,
                        None => match self.eval_immediate_operand(index, value, call_span)? {
                            Some(evaluated) => evaluated,
                            None => return Ok(BlockRun::Left),
                        },
                    };
                    self.calls[index].slots[slot as usize] = evaluated;
                    self.declare_slot(index, slot as usize);
                }
                ImmediateRow::Assign { slot, op, value, singleton, span } => {
                    let span = span.unwrap_or(call_span);
                    let slot = slot as usize;
                    let handover = (op == AssignOp::Set && !singleton)
                        .then(|| self.spread_handover_guard(index, &self.calls[index].execution, value.instruction, span, slot))
                        .flatten();
                    let evaluated = self.eval_immediate_operand(index, value, span)?;
                    drop(handover);
                    let Some(evaluated) = evaluated else {
                        return Ok(BlockRun::Left);
                    };
                    self.apply_fast_slot_assignment(index, slot, op, evaluated, singleton, span)?;
                }
                ImmediateRow::AssignSum { slot, value, right, sum_span, span } => {
                    let slot = slot as usize;
                    if matches!(self.calls[index].slots[slot], LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_))
                        && !self.slot_take_blocked(index, slot, span)
                    {
                        super::lowered_freeze_large_slot_list(&mut self.calls[index].slots[slot]);
                        let left = self.calls[index].slots[slot].clone();
                        let Some(addend) = self.eval_immediate_operand(index, right, sum_span)? else {
                            return Ok(BlockRun::Left);
                        };
                        self.assign_list_sum(index, slot, left, addend, sum_span, span)?;
                    } else {
                        let Some(evaluated) = self.eval_immediate_operand(index, value, span)? else {
                            return Ok(BlockRun::Left);
                        };
                        self.apply_fast_slot_assignment(index, slot, AssignOp::Set, evaluated, false, span)?;
                    }
                }
                ImmediateRow::If { branches, count, else_body } => {
                    let mut selected = else_body;
                    let mut arm = None;
                    for branch in branches..branches + count {
                        let branch_row = self.calls[index].execution.immediate_branch(branch);
                        let Some(condition) = self.eval_immediate_operand(index, branch_row.condition, call_span)? else {
                            return Ok(BlockRun::Left);
                        };
                        if lowered_condition_bool(condition, call_span)? {
                            selected = branch_row.body;
                            arm = Some((branch - branches) as usize);
                            break;
                        }
                    }
                    if let Some(instruction) = covered {
                        self.cover_immediate_if(index, instruction, arm, call_span)?;
                    }
                    if selected != NO_ELSE {
                        match self.run_immediate_rows::<COVERED>(index, selected, HandOffEntry::Nested, false)? {
                            BlockRun::Completed => {}
                            BlockRun::HandOff => return self.resume_after_hand_off(index, row, entry),
                            run => return Ok(run),
                        }
                    }
                }
                ImmediateRow::Select { tag, value, arms, count, fallback, span } => {
                    let Some(value) = self.eval_immediate_operand(index, value, span)? else {
                        return Ok(BlockRun::Left);
                    };
                    let key = if tag { lowered_tag_key(&value) } else { lowered_str_key(&value) };
                    let selected = key.and_then(|key| self.calls[index].execution.immediate_arm(arms, count, key)).unwrap_or(fallback);
                    if selected == NO_ELSE {
                        return Err(lowered_match_no_arm(span));
                    }
                    if let Some(instruction) = covered {
                        self.cover_immediate_select(index, instruction, key, span)?;
                    }
                    match self.run_immediate_rows::<COVERED>(index, selected, HandOffEntry::Nested, false)? {
                        BlockRun::Completed => {}
                        BlockRun::HandOff => return self.resume_after_hand_off(index, row, entry),
                        run => return Ok(run),
                    }
                }
                ImmediateRow::Return { value } => {
                    self.run_return_row(index, row - 1, value, call_span)?;
                    return Ok(BlockRun::Left);
                }
                ImmediateRow::Break => {
                    self.break_loop(index, None, false)?;
                    return Ok(BlockRun::Left);
                }
                ImmediateRow::Continue => return Ok(BlockRun::Continued),
                ImmediateRow::Frames => return self.stop_at_frames_row(index, row - 1, entry),
                ImmediateRow::Call { store, slot, op, value, span } => {
                    let call = PendingCall { store, slot: slot as usize, op, value, span: span.unwrap_or(call_span) };
                    if store == CallStore::Return {
                        return match self.run_returned_tree(index, row - 1, call)? {
                            SlotStore::Pending => self.stop_at_frames_row(index, row - 1, entry),
                            SlotStore::Stored | SlotStore::Escaped => Ok(BlockRun::Left),
                        };
                    }
                    match self.run_call_row(index, call)? {
                        SlotStore::Stored => {}
                        SlotStore::Escaped => return Ok(BlockRun::Left),
                        SlotStore::Pending => return self.stop_at_frames_row(index, row - 1, entry),
                    }
                }
                ImmediateRow::End => unreachable!("a block's end row returns above"),
            }
        }
    }

    /// The driver's `Return` row: leaves the block and the function the way
    /// the frame route's return continuation does.
    #[cold]
    #[inline(never)]
    fn run_return_row(&mut self, index: usize, row: u32, value: ImmediateOperand, call_span: Span) -> Result<(), RuntimeError> {
        let instruction = self.calls[index].execution.immediate_statement(row);
        let application = self.calls[index].execution.program().application_return(instruction, &self.calls[index].applications)
            .map_err(|error| indexed_error(error, call_span))?;
        let Some(value) = self.eval_immediate_operand(index, value, call_span)? else {
            return Ok(());
        };
        let transfers = self.calls[index].execution.transfers_resource(instruction);
        self.complete_return(index, value, transfers, application)
    }

    /// The driver's `return` of a tree of operands. A leaf body has ruled out
    /// every reason to leave the tree to frames.
    #[inline(never)]
    fn run_returned_tree(&mut self, index: usize, row: u32, call: PendingCall) -> Result<SlotStore, RuntimeError> {
        let evaluated = if self.leaf.is_some() {
            self.eval_inline_child(index, call.value, call.span)?
        } else {
            self.try_eval_fast_value(index, call.value, call.span)?
        };
        let value = match evaluated {
            InlineOperand::Value(value) => value,
            InlineOperand::Escaped => return Ok(SlotStore::Escaped),
            InlineOperand::Pending => {
                self.pending_call = Some(call);
                return Ok(SlotStore::Pending);
            }
        };
        let instruction = self.calls[index].execution.immediate_statement(row);
        let application = self.calls[index].execution.program().application_return(instruction, &self.calls[index].applications)
            .map_err(|error| indexed_error(error, call.span))?;
        let transfers = self.calls[index].execution.transfers_resource(instruction);
        self.complete_return(index, value, transfers, application)?;
        Ok(SlotStore::Stored)
    }

    /// A nested block handed a statement off: the enclosing block resumes
    /// at `row`.
    #[cold]
    #[inline(never)]
    fn resume_after_hand_off(&mut self, index: usize, row: u32, entry: HandOffEntry) -> Result<BlockRun, RuntimeError> {
        self.hand_off.push(row);
        self.finish_hand_off(index, entry)
    }

    /// Runs a `Call` row with the frame route's in-place evaluation of the
    /// same statement; when that is pending, keeps the row as the pending
    /// call whose operand frames evaluate.
    #[inline(never)]
    fn run_call_row(&mut self, index: usize, call: PendingCall) -> Result<SlotStore, RuntimeError> {
        let PendingCall { store, slot, op, value, span } = call;
        let stored = match store {
            CallStore::Assign if self.calls[index].execution.inline_expr(value).runs_on_frames() => SlotStore::Pending,
            CallStore::Assign => {
                let execution = self.calls[index].execution.thread_local();
                self.assign_slot_in_place(index, &execution, slot, op, value, span)?
            }
            CallStore::AssignInt => match self.try_eval_fast_expr(index, value, span, 6)? {
                InlineOperand::Value(evaluated) => {
                    self.apply_fast_slot_assignment(index, slot, op, evaluated, false, span)?;
                    SlotStore::Stored
                }
                InlineOperand::Escaped => SlotStore::Escaped,
                InlineOperand::Pending => SlotStore::Pending,
            },
            CallStore::Return => unreachable!("a return leaves the block"),
            CallStore::Let => match if self.leaf.is_some() {
                self.eval_inline_child(index, value, span)?
            } else {
                self.try_eval_fast_value(index, value, span)?
            } {
                InlineOperand::Value(evaluated) => {
                    self.calls[index].slots[slot] = evaluated;
                    self.declare_slot(index, slot);
                    SlotStore::Stored
                }
                InlineOperand::Escaped => SlotStore::Escaped,
                InlineOperand::Pending => SlotStore::Pending,
            },
        };
        if stored != SlotStore::Pending {
            return Ok(stored);
        }
        match self.try_leaf_operand(index, value, span)? {
            InlineOperand::Value(evaluated) => {
                self.refresh_root_slots(index)?;
                match store {
                    CallStore::Let => {
                        self.calls[index].slots[slot] = evaluated;
                        self.declare_slot(index, slot);
                    }
                    CallStore::Assign | CallStore::AssignInt | CallStore::Return => self.apply_fast_slot_assignment(index, slot, op, evaluated, false, span)?,
                }
                Ok(SlotStore::Stored)
            }
            InlineOperand::Escaped => Ok(SlotStore::Escaped),
            InlineOperand::Pending => {
                self.pending_call = Some(call);
                Ok(SlotStore::Pending)
            }
        }
    }

    fn eval_statement(&mut self, index: usize, instruction: u32) -> Result<(), RuntimeError> {
        if self.evaluator.coverage.is_some()
            && let Some(span) = self.calls[index].execution.statement_span(instruction)
        {
            self.evaluator.coverage_hit(self.calls[index].execution.sources(), span, None);
        }
        self.evaluator.pending_traceback = None;
        let execution = self.calls[index].execution.thread_local();
        let transfers_resource = execution.transfers_resource(instruction);
        let span = self.calls[index].call_span;
        let (tag, payload) = indexed_value(
            execution.instruction_id(instruction),
            span,
        )?;
        if tag.kind() != InstructionKind::Stmt {
            return Err(frame_strategy_error(tag, span));
        }
        match StmtView::decode(&execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        {
            StmtView::Print {
                args,
                stderr,
                flush,
                propagate_result,
                span,
            } => {
                let position = args.position();
                let argv = if self.evaluator.trace_enabled {
                    Vec::with_capacity(args.len())
                } else {
                    Vec::new()
                };
                self.step_print(
                    index,
                    Box::new(FramePrintState {
                        statement: instruction,
                        position,
                        stderr,
                        flush,
                        propagate_result,
                        span,
                        line: String::new(),
                        argv,
                    }),
                )
            }
            StmtView::Run {
                value,
                propagate_result,
            } => {
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::StatementRun {
                        propagate_result,
                        call_span: span,
                    },
                );
                Ok(())
            }
            StmtView::Assert {
                value,
                message,
                span: assertion_span,
            } => {
                let condition = value.raw();
                let message = message.map(|value| value.raw());
                self.calls[index].work.push(FrameWork::Assertion(Box::new(FrameAssertionState {
                    condition,
                    message,
                    span: assertion_span,
                    work: vec![super::AssertionWork::Expr(condition)],
                    passed: true,
                    reached: None,
                    failure: None,
                })));
                Ok(())
            }
            StmtView::DefaultParameter {
                slot,
                value,
                kind,
                check,
                span: value_span,
            } => {
                let kind = kind
                    .materialize_lowered()
                    .map_err(|error| indexed_error(error, value_span))?;
                let check = check
                    .map(|check| super::indexed_type_check(check, value_span))
                    .transpose()?;
                if matches!(self.calls[index].slots[slot], LoweredValue::OmittedArgument) {
                    self.push_expr(
                        index,
                        value.raw(),
                        value_span,
                        FrameContinuation::ParameterDefault(Box::new(ParameterDefaultState {
                            slot,
                            kind,
                            check,
                            span: value_span,
                        })),
                    );
                }
                Ok(())
            }
            StmtView::Let { slot, value, .. } => {
                if self.scalar_fast_path_ready() {
                    match self.try_eval_fast_value(index, value.raw(), span)? {
                        InlineOperand::Value(evaluated) => {
                            self.calls[index].slots[slot] = evaluated;
                            self.declare_slot(index, slot);
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_expr(index, value.raw(), span, FrameContinuation::Store(slot));
                Ok(())
            }
            StmtView::LetRecord {
                source,
                target,
                span: value_span,
            } => {
                let target = target
                    .materialize()
                    .map_err(|error| indexed_error(error, value_span))?;
                self.declare_target(index, &target);
                self.push_expr(
                    index,
                    source.raw(),
                    span,
                    FrameContinuation::StoreTarget {
                        target: Box::new(target),
                        span: value_span,
                    },
                );
                Ok(())
            }
            StmtView::Guard {
                target,
                value,
                else_param_slot,
                else_body,
                span,
                optional,
            } => {
                let target = target
                    .materialize()
                    .map_err(|error| indexed_error(error, span))?;
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::GuardInput {
                        target: Box::new(target),
                        else_param_slot,
                        else_body: else_body.block_id(),
                        span,
                        optional,
                    },
                );
                Ok(())
            }

            StmtView::LetInt { slot, value } => {
                if self.scalar_fast_path_ready() {
                    match self.try_eval_fast_value(index, value.raw(), span)? {
                        InlineOperand::Value(evaluated) => {
                            self.calls[index].slots[slot] = evaluated;
                            self.declare_slot(index, slot);
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_expr(index, value.raw(), span, FrameContinuation::Store(slot));
                Ok(())
            }
            StmtView::LetBool { slot, value } => {
                if self.scalar_fast_path_ready() {
                    match self.try_eval_fast_expr(index, value.raw(), span, 6)? {
                        InlineOperand::Value(evaluated) => {
                            self.calls[index].slots[slot] = evaluated;
                            self.declare_slot(index, slot);
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_expr(index, value.raw(), span, FrameContinuation::Store(slot));
                Ok(())
            }
            StmtView::Assign {
                slot,
                op,
                value,
                check,
                span: value_span,
            } => {
                if !transfers_resource
                    && check.is_none()
                    && self.scalar_fast_path_ready()
                    && self.assign_slot_in_place(index, &execution, slot, op, value.raw(), value_span)? != SlotStore::Pending
                {
                    return Ok(());
                }
                let check = check
                    .map(|check| {
                        Ok(LoweredTypeCheck {
                            ty: Arc::new(check.ty.materialize()?),
                            name: Arc::from(check.name),
                            schema: check.schema.map(Arc::clone),
                        })
                    })
                    .transpose()
                    .map_err(|error| indexed_error(error, span))?;
                self.push_assign_operand(index, &execution, slot, op, value.raw(), check, value_span, transfers_resource)
            }
            StmtView::AssignField {
                slot,
                field,
                op,
                value,
                span: value_span,
            } => {
                if op == AssignOp::Set
                    && self.scalar_fast_path_ready()
                    && !self.evaluator.indexed_root_publication_pending()
                {
                    match self.try_eval_fast_expr(index, value.raw(), value_span, 6)? {
                        InlineOperand::Value(value) => {
                            self.assign_slot_field_in_place(index, slot, field, value, value_span, transfers_resource)?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                let (value, singleton) = indexed_assignment_operand(
                    &execution,
                    value.raw(),
                    op,
                    value_span,
                )?;
                self.advance_assign_path(
                    index,
                    Box::new(AssignPathState {
                        slot,
                        pending: smallvec::SmallVec::new(),
                        selectors: smallvec::smallvec![ResolvedAssignStep::Field(field)],
                        op,
                        value,
                        singleton,
                        check: None,
                        span: value_span,
                        transfers_resource,
                    }),
                )?;
                Ok(())
            }
            StmtView::AssignFieldInt {
                slot,
                field,
                op,
                value,
                span: value_span,
            } => {
                if op == AssignOp::Set
                    && self.scalar_fast_path_ready()
                    && !self.evaluator.indexed_root_publication_pending()
                {
                    match self.try_eval_fast_expr(index, value.raw(), value_span, 6)? {
                        InlineOperand::Value(value) => {
                            self.assign_slot_field_in_place(index, slot, field, value, value_span, transfers_resource)?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                let (value, singleton) = indexed_assignment_operand(
                    &execution,
                    value.raw(),
                    op,
                    value_span,
                )?;
                self.advance_assign_path(
                    index,
                    Box::new(AssignPathState {
                        slot,
                        pending: smallvec::SmallVec::new(),
                        selectors: smallvec::smallvec![ResolvedAssignStep::Field(field)],
                        op,
                        value,
                        singleton,
                        check: None,
                        span: value_span,
                        transfers_resource,
                    }),
                )?;
                Ok(())
            }
            StmtView::AssignInt {
                slot,
                op,
                value,
                span: value_span,
            } => {
                if !transfers_resource && self.scalar_fast_path_ready() {
                    match self.try_eval_fast_expr(index, value.raw(), value_span, 6)? {
                        InlineOperand::Value(evaluated) => {
                            self.apply_fast_slot_assignment(index, slot, op, evaluated, false, value_span)?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_assign_int_operand(index, slot, op, value.raw(), value_span, transfers_resource);
                Ok(())
            }
            StmtView::AssignBool { slot, value } => {
                if !transfers_resource && self.scalar_fast_path_ready() {
                    match self.try_eval_fast_expr(index, value.raw(), span, 6)? {
                        InlineOperand::Value(evaluated) => {
                            self.apply_fast_slot_assignment(index, slot, AssignOp::Set, evaluated, false, span)?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::Assign(AssignState {
                        root_prefix: None,
                        slot,
                        op: AssignOp::Set,
                        singleton: false,
                        check: None,
                        span,
                        transfers_resource,
                    }),
                );
                Ok(())
            }
            StmtView::AssignPath {
                slot,
                path,
                op,
                value,
                check,
                span: value_span,
            } => {
                let value = value.raw();
                let mut pending = smallvec::SmallVec::new();
                for step in path {
                    match step.map_err(|error| indexed_error(error, value_span))? {
                        AssignStepView::Field(name) => pending.push(PendingAssignSelector::Field(name)),
                        AssignStepView::Index(expr) | AssignStepView::IndexStore(expr, _) => {
                            pending.push(PendingAssignSelector::Index(expr.raw()));
                        }
                        AssignStepView::CompoundOperation(_) | AssignStepView::StoreValue(_) => {}
                    }
                }
                pending.reverse();
                let check = check
                    .map(|check| {
                        Ok(LoweredTypeCheck {
                            ty: Arc::new(check.ty.materialize()?),
                            name: Arc::from(check.name),
                            schema: check.schema.map(Arc::clone),
                        })
                    })
                    .transpose()
                    .map_err(|error| indexed_error(error, value_span))?;
                let check = execution.assignment_storage_check(instruction, &self.calls[index].applications)
                    .map_err(|error| indexed_error(error, value_span))?.or(check);
                let (value, singleton) =
                    indexed_assignment_operand(
                        &execution,
                        value,
                        op,
                        value_span,
                    )?;
                if !transfers_resource
                    && self.scalar_fast_path_ready()
                    && !pending.is_empty()
                    && pending.iter().all(|step| matches!(step, PendingAssignSelector::Field(_)))
                {
                    match self.try_eval_fast_expr(index, value, value_span, 6)? {
                        InlineOperand::Value(rhs) => {
                            let mut selectors = smallvec::SmallVec::<[ResolvedAssignStep; 4]>::with_capacity(pending.len());
                            for step in pending.iter().rev() {
                                if let PendingAssignSelector::Field(name) = step {
                                    selectors.push(ResolvedAssignStep::Field(*name));
                                }
                            }
                            self.assign_slot_path_in_place(
                                index, slot, &selectors, op, rhs, singleton, check.as_ref(),
                                value_span, false,
                            )?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                if !transfers_resource
                    && let [PendingAssignSelector::Index(key)] = pending.as_slice()
                    && self.scalar_fast_path_ready()
                    && self.can_eval_inline_expr(index, *key, 6)
                    && self.can_eval_inline_expr(index, value, 6)
                {
                    let key = match self.eval_inline_child(index, *key, value_span)? {
                        InlineOperand::Value(key) => key,
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => unreachable!("checked inline assignment key"),
                    };
                    if !matches!(key, LoweredValue::Int(_)) {
                        crate::runtime::eval::lowered_ops::lowered_map_key_ref(&key, value_span)?;
                    }
                    let rhs = match self.eval_inline_child(index, value, value_span)? {
                        InlineOperand::Value(rhs) => rhs,
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => unreachable!("checked inline assignment value"),
                    };
                    return self.finish_inline_index_assignment(
                        index,
                        slot,
                        key,
                        op,
                        rhs,
                        singleton,
                        check.as_ref(),
                        value_span,
                    );
                }
                self.advance_assign_path(
                    index,
                    Box::new(AssignPathState {
                        slot,
                        pending,
                        selectors: smallvec::SmallVec::new(),
                        op,
                        value,
                        singleton,
                        check,
                        span: value_span,
                        transfers_resource,
                    }),
                )?;
                Ok(())
            }
            StmtView::Expr { value, span: value_span } => {
                self.push_expr(
                    index,
                    value.raw(),
                    value_span,
                    FrameContinuation::Discard(value_span),
                );
                Ok(())
            }
            StmtView::If {
                mut branches,
                else_body,
            } => {
                branches
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                self.step_statement_if(
                    &execution,
                    index,
                    instruction,
                    StatementIfPosition::Expr(branches.position()),
                    else_body.map(|body| body.block_id()),
                    span,
                )
            }
            StmtView::IfBool {
                mut branches,
                else_body,
            } => {
                branches
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                self.step_statement_if(
                    &execution,
                    index,
                    instruction,
                    StatementIfPosition::Bool(branches.position()),
                    else_body.map(|body| body.block_id()),
                    span,
                )
            }
            StmtView::PatternIf {
                mut branches,
                else_body,
                span: pattern_span,
            } => {
                let span = pattern_span;
                branches
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                let else_block = else_body.map(|body| body.block_id());
                if else_block.is_none()
                    && branches.len() == 1
                    && !self.evaluator.force_frames
                    && self.evaluator.route_witness_sink.is_none()
                    && self.evaluator.pending_value_block_flow.is_none()
                {
                    if let Some(plan) = execution.fast_pattern_if(instruction)
                        && self.try_fast_pattern_if(index, instruction, plan, span)?
                    {
                        return Ok(());
                    }
                    let position = branches.position();
                    if self.evaluator.coverage.is_some() {
                        return self.start_pattern_branch(index, instruction, position, else_block, span);
                    }
                    if let Some((condition, body, captures)) =
                        branches.next().transpose().map_err(|error| indexed_error(error, span))?
                        && let Some(handled) = self.try_inline_single_pattern_if(
                            index,
                            condition.raw(),
                            body.block_id(),
                            captures,
                            span,
                        )?
                        && handled
                    {
                        return Ok(());
                    }
                    return self.start_pattern_branch(index, instruction, position, else_block, span);
                }
                self.start_pattern_branch(
                    index,
                    instruction,
                    branches.position(),
                    else_block,
                    span,
                )
            }
            StmtView::PatternWhile {
                condition,
                body,
                captures,
                span: pattern_span,
            } => {
                let span = pattern_span;
                let captures = captures
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| indexed_error(error, span))?;
                self.calls[index].work.push(FrameWork::PatternWhile {
                    condition: condition.raw(),
                    body: body.block_id(),
                    captures,
                    span,
                });
                Ok(())
            }
            scan @ (StmtView::ScanLines { .. } | StmtView::ScanBytes { .. }) => {
                if self.evaluator.coverage.is_some() && let Some(span) = execution.statement_span(instruction) {
                    self.evaluator.coverage_hit(execution.sources(), span, Some(CoverageOutcome::FusedSpan));
                }
                let result = match scan {
                    StmtView::ScanLines { text_slot, line_slot, checks, span } => {
                        self.step_scan_lines(index, text_slot, line_slot, checks, span)
                    }
                    StmtView::ScanBytes { config } => self.step_scan_bytes(index, config),
                    _ => unreachable!(),
                };
                let publication = self.evaluator.sync_indexed_root_slots(&mut self.calls[index].slots, span);
                result.and(publication)
            }
            StmtView::For {
                slot,
                iter,
                body,
                span: value_span,
            } => {
                if let Some(range) = execution.immediate_range(body.block_id(), iter.raw()) && self.scalar_fast_path_ready() {
                    return self.start_range_loop(index, slot, range, body.block_id(), value_span);
                }
                self.step_for_statement(
                    &execution,
                    index,
                    LoweredCompTarget::Slot(slot),
                    iter.raw(),
                    body.block_id(),
                    value_span,
                )
            }
            StmtView::ForRecord {
                target,
                iter,
                body,
                span: value_span,
            } => {
                let target = target
                    .materialize()
                    .map_err(|error| indexed_error(error, value_span))?;
                self.step_for_statement(
                    &execution,
                    index,
                    target,
                    iter.raw(),
                    body.block_id(),
                    value_span,
                )
            }
            StmtView::ForStrLines {
                slot,
                text,
                body,
                span: value_span,
            } => {
                self.push_expr(
                    index,
                    text.raw(),
                    value_span,
                    FrameContinuation::ForStrLines {
                        slot,
                        body: body.block_id(),
                        span: value_span,
                    },
                );
                Ok(())
            }
            StmtView::While { condition, body } => {
                self.calls[index].work.push(FrameWork::While {
                    condition: condition.raw(),
                    body: body.block_id(),
                    span,
                });
                Ok(())
            }
            StmtView::WhileBool { condition, body } => {
                self.calls[index].work.push(FrameWork::While {
                    condition: condition.raw(),
                    body: body.block_id(),
                    span,
                });
                Ok(())
            }
            StmtView::Match {
                value,
                mut arms,
                span: value_span,
            } => {
                let plan = self.calls[index].execution.indexed_match(instruction, arms.len());
                let position = match plan {
                    Some(plan) => StatementMatchCursor::Indexed { plan, offset: 0 },
                    None => {
                        arms.preflight().map_err(|error| indexed_error(error, value_span))?;
                        StatementMatchCursor::Linear(arms.position())
                    }
                };
                self.push_expr(
                    index,
                    value.raw(),
                    value_span,
                    FrameContinuation::MatchValue {
                        instruction,
                        position,
                        span: value_span,
                    },
                );
                Ok(())
            }
            StmtView::StrMatch {
                value,
                span: match_span,
                ..
            } => {
                self.push_expr(
                    index,
                    value.raw(),
                    match_span,
                    FrameContinuation::StatementStrTagMatch {
                        instruction,
                        span: match_span,
                    },
                );
                Ok(())
            }
            StmtView::TagMatch {
                value,
                span: match_span,
                ..
            } => {
                self.push_expr(
                    index,
                    value.raw(),
                    match_span,
                    FrameContinuation::StatementStrTagMatch {
                        instruction,
                        span: match_span,
                    },
                );
                Ok(())
            }
            StmtView::Loop { body } => {
                self.calls[index].work.push(FrameWork::Loop {
                    body: body.block_id(),
                    span,
                    completion: None,
                });
                Ok(())
            }
            StmtView::Break => self.break_loop(index, None, false),
            StmtView::BreakValue { value } => {
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::BreakLoop { transfers_resource },
                );
                Ok(())
            }
            StmtView::Continue => self.continue_loop(index),
            StmtView::Yield { value } => {
                self.step_yield_statement(index, value.raw(), span, false, transfers_resource)
            }
            StmtView::YieldDelegate {
                value,
                span: yield_span,
            } => {
                self.step_yield_statement(
                    index,
                    value.raw(),
                    yield_span,
                    true,
                    transfers_resource,
                )
            }
            StmtView::Defer { value, kind } => {
                self.calls[index]
                    .defers
                    .push(RegisteredDefer::new(value.raw(), kind));
                Ok(())
            }
            StmtView::Value { value } => {
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::BlockValue { transfers_resource },
                );
                Ok(())
            }
            StmtView::Return { value } => {
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::Return {
                        transfers_resource,
                        application: execution.program().application_return(instruction, &self.calls[index].applications)
                            .map_err(|error| indexed_error(error, span))?,
                    },
                );
                Ok(())
            }
        }
    }

    fn step_statement_if(
        &mut self,
        execution: &FullExecution<'_>,
        index: usize,
        instruction: u32,
        mut position: StatementIfPosition,
        else_body: Option<u32>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let fast = self.scalar_fast_path_ready();
        loop {
            let (branch, next_position) =
                statement_if_branch(execution, instruction, position, span)?;
            let Some((condition, body)) = branch else {
                if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, else_body, span)?; }
                if let Some(body) = else_body {
                    self.push_statement_block(index, body, span)?;
                }
                return Ok(());
            };
            if fast {
                match self.try_eval_fast_expr(index, condition, span, 6)? {
                    InlineOperand::Value(cond_val) => {
                        if lowered_condition_bool(cond_val, span)? {
                            if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, Some(body), span)?; }
                            self.push_statement_block(index, body, span)?;
                            return Ok(());
                        }
                        position = next_position;
                        continue;
                    }
                    InlineOperand::Escaped => return Ok(()),
                    InlineOperand::Pending => {}
                }
            }
            self.push_expr(
                index,
                condition,
                span,
                FrameContinuation::StatementIf(Box::new(StatementIfState {
                    instruction,
                    position: next_position,
                    body,
                    else_body,
                    span,
                })),
            );
            return Ok(());
        }
    }

    fn cover_statement_if(&mut self, index: usize, instruction: u32, selected: Option<u32>, span: Span) -> Result<(), RuntimeError> {
        let Some(coverage) = self.evaluator.coverage.as_ref() else { return Ok(()); };
        let execution = &self.calls[index].execution;
        let Some(source_span) = execution.statement_span(instruction) else { return Ok(()); };
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match StmtView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? {
            StmtView::If { branches, else_body } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (_, body) = branch.map_err(|error| indexed_error(error, span))?;
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfArm(ordinal)), u64::from(selected == Some(body.block_id())));
                }
                coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfElse), u64::from(selected == else_body.map(|body| body.block_id())));
            }
            StmtView::IfBool { branches, else_body } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (_, body) = branch.map_err(|error| indexed_error(error, span))?;
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfArm(ordinal)), u64::from(selected == Some(body.block_id())));
                }
                coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfElse), u64::from(selected == else_body.map(|body| body.block_id())));
            }
            StmtView::PatternIf { branches, else_body, .. } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (_, body, _) = branch.map_err(|error| indexed_error(error, span))?;
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfArm(ordinal)), u64::from(selected == Some(body.block_id())));
                }
                coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfElse), u64::from(selected == else_body.map(|body| body.block_id())));
            }
            _ => unreachable!("if branch coverage requires an if statement"),
        }
        Ok(())
    }

    /// Covers an immediate `if` row that selected arm `arm`, or its else.
    fn cover_immediate_if(&mut self, index: usize, instruction: u32, arm: Option<usize>, span: Span) -> Result<(), RuntimeError> {
        let execution = &self.calls[index].execution;
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        let missing = || RuntimeError::new("indexed-ir", "an immediate if row selected an arm its statement lacks").with_span(span);
        let selected = match StmtView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? {
            StmtView::If { mut branches, else_body } => match arm {
                Some(arm) => Some(branches.nth(arm).ok_or_else(missing)?.map_err(|error| indexed_error(error, span))?.1.block_id()),
                None => else_body.map(|body| body.block_id()),
            },
            StmtView::IfBool { mut branches, else_body } => match arm {
                Some(arm) => Some(branches.nth(arm).ok_or_else(missing)?.map_err(|error| indexed_error(error, span))?.1.block_id()),
                None => else_body.map(|body| body.block_id()),
            },
            _ => return Err(missing()),
        };
        self.cover_statement_if(index, instruction, selected, span)
    }

    /// Covers an immediate string or tag `match` row on the arm `key` selects.
    fn cover_immediate_select(&self, index: usize, instruction: u32, key: Option<&str>, span: Span) -> Result<(), RuntimeError> {
        let execution = &self.calls[index].execution;
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        let view = StmtView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?;
        if !matches!(view, StmtView::StrMatch { .. } | StmtView::TagMatch { .. }) {
            return Err(RuntimeError::new("indexed-ir", "an immediate match row runs a string or tag match").with_span(span));
        }
        let selected = indexed_str_tag_statement_match_arm(view, key, span)?;
        self.cover_statement_match(index, instruction, selected, span)
    }

    fn coverage_bool_left(&self, index: usize, op: BinaryOp, left: u32, right: u32, span: Span, next: FrameContinuation) -> FrameContinuation {
        let execution = &self.calls[index].execution;
        let left_span = execution.statement_span(left);
        let right_span = execution.statement_span(right);
        if let Some(coverage) = &self.evaluator.coverage {
            for source_span in [left_span, right_span].into_iter().flatten() {
                for outcome in [CoverageOutcome::Bool(false), CoverageOutcome::Bool(true)] {
                    coverage_count(coverage, execution.sources(), source_span, Some(outcome), 0);
                }
            }
        }
        FrameContinuation::CoverageBoolLeft(Box::new(CoverageBoolLeftState { op, left_span, right, right_span, span, next: Box::new(next) }))
    }

    fn cover_statement_match(&self, index: usize, instruction: u32, selected: u32, span: Span) -> Result<(), RuntimeError> {
        let Some(coverage) = &self.evaluator.coverage else { return Ok(()); };
        let execution = &self.calls[index].execution;
        let source_span = execution.statement_span(instruction).unwrap_or(span);
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match StmtView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? {
            StmtView::Match { arms, .. } => {
                for (ordinal, arm) in arms.enumerate() {
                    let (_, _, body) = arm.map_err(|error| indexed_error(error, span))?;
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchArm(ordinal)), u64::from(body.block_id() == selected));
                }
            }
            StmtView::StrMatch { arms, fallback, .. } | StmtView::TagMatch { arms, fallback, .. } => {
                for arm in arms {
                    let (key, body) = arm.map_err(|error| indexed_error(error, span))?;
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchKey(std::borrow::Cow::Borrowed(key))), u64::from(body.block_id() == selected));
                }
                if let Some(body) = fallback {
                    coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchFallback), u64::from(body.block_id() == selected));
                }
            }
            _ => unreachable!("match branch coverage requires a match statement"),
        }
        Ok(())
    }

    fn step_yield_statement(
        &mut self,
        index: usize,
        value: u32,
        span: Span,
        delegate: bool,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        if !self.calls[index].producer {
            return Err(
                RuntimeError::new("control-flow", "yield outside stream producer").with_span(span),
            );
        }
        let continuation = if delegate {
            FrameContinuation::YieldDelegate {
                span,
                transfers_resource,
            }
        } else {
            FrameContinuation::Yield { transfers_resource }
        };
        self.push_expr(index, value, span, continuation);
        Ok(())
    }

    fn step_for_statement(
        &mut self,
        execution: &FullExecution<'_>,
        index: usize,
        target: LoweredCompTarget,
        iter: u32,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.declare_target(index, &target);
        if let Some(IndexedWorkListInput { input, span: pipeline_span, callback, jobs, stages }) =
            indexed_work_list_input(execution, iter, span, self.evaluator.coverage.is_some())?
        {
            self.push_expr(
                index,
                input,
                pipeline_span,
                FrameContinuation::ForWorkListInput(Box::new(WorkListSetup {
                    target: Box::new(target),
                    body,
                    span,
                    iter,
                    pipeline_span,
                    callback,
                    jobs,
                    stages,
                })),
            );
            return Ok(());
        }
        if let Some((index_slot, value_target)) = enumerate_loop_binding(&target)
            && let Some((input, pipeline_span, stages)) =
                indexed_for_enumerate_input(execution, iter, span, self.evaluator.coverage.is_some())?
        {
            self.push_expr(
                index,
                input,
                pipeline_span,
                FrameContinuation::ForPipelineInput {
                    binding: Box::new(PipelineLoopBinding::Counted {
                        index_slot,
                        value_target,
                        next_index: 0,
                    }),
                    body,
                    span: pipeline_span,
                    stages: Box::new(stages),
                },
            );
            return Ok(());
        }
        if let Some((input, pipeline_span, stages)) =
            indexed_for_pipeline_input(execution, iter, span, self.evaluator.coverage.is_some())?
        {
            self.push_expr(
                index,
                input,
                pipeline_span,
                FrameContinuation::ForPipelineInput {
                    binding: Box::new(PipelineLoopBinding::Target(Box::new(target))),
                    body,
                    span: pipeline_span,
                    stages: Box::new(stages),
                },
            );
            return Ok(());
        }
        self.push_expr(
            index,
            iter,
            span,
            FrameContinuation::ForItems {
                target: Box::new(target),
                body,
                span,
            },
        );
        Ok(())
    }

    fn push_apply_operands(
        &mut self,
        index: usize,
        instruction: u32,
        tag: FullTag,
        first: Option<super::FrameApplyChild>,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        if let Some(first) = first {
            self.push_expr(
                index,
                first.id,
                first.span,
                FrameContinuation::ApplyOperands(Box::new(ApplyOperandsState {
                    instruction,
                    tag,
                    position: 0,
                    tag_position: first.tag_position,
                    error_field_position: first.error_field_position,
                    values: Vec::new(),
                    span: first.span,
                    next: Box::new(next),
                })),
            );
        } else {
            let execution = self.calls[index].execution.thread_local();
            let value = super::indexed_frame_apply_value(
                self.evaluator,
                &execution,
                &self.calls[index].applications,
                instruction,
                Vec::new(),
                span,
            )?;
            self.push_value(index, FrameValue::Value(value), next);
        }
        Ok(())
    }

    fn eval_expr(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let next = self.expr_wrappers(index, instruction, span)?.wrap(instruction, span, next);
        let _handover = match &next {
            FrameContinuation::Assign(state)
                if state.op == AssignOp::Set && !state.singleton && state.check.is_none()
                    && state.root_prefix.is_none() =>
            {
                self.spread_handover_guard(index, &self.calls[index].execution, instruction, span, state.slot)
            }
            _ => None,
        };
        let execution = self.calls[index].execution.thread_local();
        let in_place = self.expr_in_place(index, instruction);
        let (tag, payload) = indexed_value(
            execution.instruction_id(instruction),
            span,
        )?;
        if tag == FullTag::ExprParam
            && let Some((_, value)) = self.take_handed_over_bytes(index, instruction, span)
        {
            let value = super::materialize_indexed_callable(self.evaluator, &execution, &self.calls[index].applications, instruction, value, span)?;
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        let appends_to_receiver = in_place && tag == FullTag::ExprBinary && matches!(&next,
            FrameContinuation::Assign(state) if state.op == AssignOp::Set && state.check.is_none()
                && self.list_sum_overwrites_left(index, &execution, instruction, state.slot, span)?.is_some());
        let in_place = in_place && !appends_to_receiver;
        if in_place && self.inline_tree_evaluates_in_place(index, tag) {
            match self.eval_inline_tree(index, instruction, span)? {
                InlineOperand::Value(value) => self.push_value(index, FrameValue::Value(value), next),
                InlineOperand::Escaped => {}
                InlineOperand::Pending => unreachable!("in-place operands complete inline"),
            }
            return Ok(());
        }
        if in_place {
            let flow = {
                let call = &mut self.calls[index];
                self.evaluator.eval_indexed_expr(
                    &call.execution,
                    instruction,
                    &mut call.slots,
                    span,
                )?
            };
            match flow {
                ControlFlow::Continue(value) => {
                    self.push_value(index, FrameValue::Value(value), next);
                }
                ControlFlow::Break(value) => self.complete_expression_escape(index, value)?,
            }
            return Ok(());
        }
        if let Some(sink) = &self.evaluator.route_witness_sink
            && let Some(route) = frame_route(tag, self.evaluator.force_frames)
        {
            sink.record(
                tag,
                route,
                if self.evaluator.force_frames {
                    RouteWitnessMode::Forced
                } else {
                    RouteWitnessMode::Normal
                },
            );
        }
        let next = if tag == FullTag::ExprDirectPureCall
            && !self.evaluator.force_frames
            && self.evaluator.route_witness_sink.is_none()
            && self.evaluator.pending_value_block_flow.is_none()
            && let Some(plan) = execution.scalar_call(instruction)
        {
            let Some(next) = self.try_scalar_call(index, &execution, plan, next)? else { return Ok(()); };
            next
        } else {
            next
        };
        if tag.is_static_call() {
            return self.start_static_call(index, &execution, instruction, span, next);
        }
        let strategy = tag.frame_strategy();
        if tag.is_eager_atom() {
            let call = &mut self.calls[index];
            let value = super::indexed_eager_atom_value(
                &call.execution,
                tag,
                payload,
                &mut call.slots,
                span,
            )?;
            let value = if tag == FullTag::ExprParam {
                super::materialize_indexed_callable(self.evaluator, &execution, &self.calls[index].applications, instruction, value, span)?
            } else { value };
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        if strategy == FrameStrategy::FrameApply
            && (super::is_typed_int_tag(tag) || super::is_typed_bool_tag(tag))
        {
            return self.eval_typed_scalar_expr(
                index,
                instruction,
                tag,
                &execution,
                payload,
                span,
                next,
            );
        }
        if tag == FullTag::ExprTag
            && self.evaluator.route_witness_sink.is_none()
            && !self.evaluator.force_frames
            && execution.inline_expr(instruction).fits(6, &self.evaluator.script_arguments)
            && self.scalar_fast_path_ready()
        {
            match self.eval_inline_tree(index, instruction, span)? {
                InlineOperand::Value(value) => {
                    self.push_value(index, FrameValue::Value(value), next);
                    return Ok(());
                }
                InlineOperand::Escaped => return Ok(()),
                InlineOperand::Pending => unreachable!("checked inline tag"),
            }
        }
        if super::indexed_frame_apply_tag(tag) {
            let mut view = super::ExprView::decode(&execution, tag, payload)
                .map_err(|error| indexed_error(error, span))?;
            let first = super::indexed_frame_apply_child(tag, &mut view, 0, None, None, span)?;
            let apply_span = first.as_ref().map_or(span, |child| child.span);
            self.push_apply_operands(index, instruction, tag, first, apply_span, next)?;
            return Ok(());
        }
        let view_kind = tag
            .expr_view_kind()
            .ok_or_else(|| frame_strategy_error(tag, span))?;
        self.eval_expr_view(index, instruction, tag, view_kind, &execution, payload, span, next)
    }

    #[inline]
    fn scalar_fast_path_ready(&self) -> bool {
        self.evaluator.scalar_fast_path_ready()
            && !self.evaluator.indexed_root_publication_pending()
            && self.scalar_call_depth_ready()
    }

    #[inline]
    fn scalar_call_depth_ready(&self) -> bool {
        self.evaluator.call_stack.len() <= MAX_CALL_DEPTH - MAX_SCALAR_LOGICAL_FRAMES
    }

    fn slot_take_blocked(&self, index: usize, slot: usize, span: Span) -> bool {
        if self.evaluator.indexed_root_binds(&self.calls[index].slots, slot) {
            self.root_write_through_blocked()
        } else {
            self.slot_store_may_fail(index, slot, span)
        }
    }

    fn slot_store_may_fail(&self, index: usize, slot: usize, span: Span) -> bool {
        Self::check_par_map_assignment(self.evaluator, &self.calls[index].execution, slot, span).is_err()
            || self.slot_outlives_context_scope(index, slot)
    }

    /// Arms the in-place spread base for an assignment of a record literal.
    /// The hint is only set for a plain `Set` to a local slot that no root
    /// binding, par-map capture or context scope observes outside the slot.
    #[inline]
    fn spread_handover_guard(
        &self,
        index: usize,
        execution: &FullExecution<'_>,
        instruction: u32,
        span: Span,
        slot: usize,
    ) -> Option<super::SpreadHandoverGuard> {
        let record = super::record_literal_instruction(execution, instruction)?;
        if self.evaluator.indexed_root_publication_pending()
            || self.evaluator.indexed_root_binds(&self.calls[index].slots, slot)
            || self.slot_store_may_fail(index, slot, span)
        {
            return None;
        }
        super::arm_spread_handover(execution, record, slot)
    }

    fn root_write_through_blocked(&self) -> bool {
        self.evaluator.indexed_root_publication_pending() || self.evaluator.par_map_depth() > 0
    }

    fn root_slot_take_unsafe(&self, index: usize) -> bool {
        self.root_write_through_blocked() || self.calls[index].work.iter().any(FrameWork::is_context_scope)
    }

    /// The right operand and span of `value` when it is `slot + rhs` over a list
    /// held in `slot`.
    fn list_sum_overwrites_left(
        &mut self,
        index: usize,
        execution: &FullExecution<'_>,
        value: u32,
        slot: usize,
        span: Span,
    ) -> Result<Option<(u32, Span)>, RuntimeError> {
        if !matches!(
            self.calls[index].slots.get(slot),
            Some(LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_))
        ) {
            return Ok(None);
        }
        let (tag, payload) = indexed_value(execution.instruction_id(value), span)?;
        if tag != FullTag::ExprBinary {
            return Ok(None);
        }
        let ExprView::Binary { op, left, right, span: sum_span } = ExprView::decode(execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        else {
            return Ok(None);
        };
        if op != BinaryOp::Add
            || indexed_slot_read(execution, left.raw(), span)? != Some(slot)
            || self.slot_take_blocked(index, slot, span)
        {
            return Ok(None);
        }
        super::lowered_freeze_large_slot_list(&mut self.calls[index].slots[slot]);
        Ok(Some((right.raw(), sum_span)))
    }

    fn finish_list_append(
        &mut self, index: usize, slot: usize, prefix: Arc<Vec<LoweredValue>>, value: LoweredValue,
    ) -> SlotAssignment {
        let suffix = value.into_list_items().expect("a successful list append returns a list");
        let allow_take = !self.root_write_through_blocked();
        self.evaluator.append_root_list(&mut self.calls[index].slots, slot, prefix, suffix, allow_take)
    }

    fn finish_root_insert(
        &mut self, index: usize, slot: usize, prefix: RootPrefix, entries: LoweredValue,
    ) -> Result<SlotAssignment, RuntimeError> {
        let mut prefix = match prefix {
            RootPrefix::List(_) => unreachable!("a list append finishes through the list store"),
            RootPrefix::Map(entries) => LoweredValue::Map(entries),
            RootPrefix::Set(elements) => LoweredValue::Set(elements),
        };
        if !self.root_slot_take_unsafe(index) && super::lowered_shares_backing(&prefix, &self.calls[index].slots[slot]) {
            drop(prefix);
            return match self.evaluator.update_root_container(&mut self.calls[index].slots, slot, entries, insert_root_entries)? {
                RootUpdate::Committed => Ok(SlotAssignment::Published),
                RootUpdate::Declined(entries) => {
                    let mut prefix = self.calls[index].slots[slot].clone();
                    insert_root_entries(&mut prefix, entries)?;
                    Ok(SlotAssignment::Pending(prefix))
                }
            };
        }
        insert_root_entries(&mut prefix, entries)?;
        Ok(SlotAssignment::Pending(prefix))
    }

    /// Apply an already context-checked path assignment to the canonical
    /// binding. Both callers evaluate the RHS and check scope escape first.
    /// Unlike a consuming receiver expression this does not take a retained
    /// prefix across argument evaluation. The transaction checks the current
    /// binding and validates the entire path before editing it, so it can also
    /// run inside a context scope. The incoming value comes back on refusal.
    fn update_root_path(
        &mut self,
        index: usize,
        slot: usize,
        path: &[ResolvedAssignStep],
        op: AssignOp,
        value: LoweredValue,
        singleton: bool,
        check: Option<&LoweredTypeCheck>,
        span: Span,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        if self.root_write_through_blocked() {
            return Ok(Some(value));
        }
        let update = |root: &mut LoweredValue, value| apply_indexed_path_assignment(root, path, op, value, singleton, check, span);
        Ok(match self.evaluator.update_root_container(&mut self.calls[index].slots, slot, value, update)? {
            RootUpdate::Committed => None,
            RootUpdate::Declined(value) => Some(value),
        })
    }

    fn apply_slot_assignment(
        &mut self, index: usize, slot: usize, op: AssignOp, value: LoweredValue, singleton: bool, span: Span,
    ) -> Result<SlotAssignment, RuntimeError> {
        let slots = &self.calls[index].slots;
        if indexed_assignment_takes_target(&slots[slot], op, &value, singleton)
            && self.evaluator.indexed_root_binds(slots, slot)
            && let LoweredValue::SharedList(prefix) = &slots[slot]
        {
            let prefix = Arc::clone(prefix);
            let value = if singleton { LoweredValue::List(vec![value]) } else { value };
            return Ok(self.finish_list_append(index, slot, prefix, value));
        }
        apply_indexed_assignment(&mut self.calls[index].slots[slot], op, value, singleton, span).map(SlotAssignment::Pending)
    }

    #[inline(always)]
    fn apply_fast_slot_assignment(
        &mut self,
        index: usize,
        slot: usize,
        op: AssignOp,
        value: LoweredValue,
        singleton: bool,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.check_context_assignment(index, slot, &value, span)?;
        match (op, &mut self.calls[index].slots[slot], value) {
            (AssignOp::Set, target, value) => {
                *target = value;
            }
            (AssignOp::Add, LoweredValue::Int(lhs), LoweredValue::Int(rhs)) if !singleton => {
                *lhs = crate::runtime::eval::lowered_ops::checked_int_binary(BinaryOp::Add, *lhs, rhs, span)?;
            }
            (AssignOp::Sub, LoweredValue::Int(lhs), LoweredValue::Int(rhs)) => {
                *lhs = crate::runtime::eval::lowered_ops::checked_int_binary(BinaryOp::Sub, *lhs, rhs, span)?;
            }
            (op, _, value) => {
                let updated = self.apply_slot_assignment(index, slot, op, value, singleton, span)?;
                return self.store_assignment(index, slot, updated, span);
            }
        }
        self.publish_slot_assignment(index, slot, span)
    }

    fn store_assignment(&mut self, index: usize, slot: usize, assignment: SlotAssignment, span: Span) -> Result<(), RuntimeError> {
        if let SlotAssignment::Pending(value) = assignment {
            self.calls[index].slots[slot] = value;
            self.publish_slot_assignment(index, slot, span)?;
        }
        Ok(())
    }

    fn publish_slot_assignment(&mut self, index: usize, slot: usize, span: Span) -> Result<(), RuntimeError> {
        let call = &mut self.calls[index];
        self.evaluator.publish_indexed_root_assignment(&mut call.slots, slot, span)
    }

    fn try_eval_scalar_call_direct(
        evaluator: &mut Evaluator,
        slots: &[LoweredValue],
        caller: &FullExecution<'_>,
        plan: &ScalarCall,
    ) -> Option<LoweredValue> {
        let span = plan.call_span;
        if !plan.header.captures.is_empty()
            && evaluator.validate_unused_scalar_captures(&plan.header, span).is_err()
        {
            return None;
        }
        let evaluated = if evaluator.observes_scalar_calls() {
            let call = ScalarCallSite { function: plan.function, definition_span: plan.definition_span, call_span: span };
            evaluator.observe_scalar_plan(caller.sources(), call, (plan.statement_spans(), plan.needs_frame_for_observation), |calls| plan.evaluate_direct_observed(caller.program(), slots, calls))
        } else {
            plan.evaluate_direct(caller.program(), slots)
        };
        evaluated.ok().flatten()
    }

    fn try_eval_callable_scalar_direct(
        &mut self,
        index: usize,
        callable: &crate::runtime::value::CallableValue,
        args: &[LoweredValue],
        call_span: Span,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        let program = self.calls[index].execution.program();
        let Some(target_index) = crate::runtime::eval::indexed::full::scalar_calls::resolve_same_program_pure_callable(program, callable) else {
            return Ok(None);
        };
        let Some(plan) = program.scalar_function_plan(target_index) else {
            return Ok(None);
        };
        if !plan.header.captures.is_empty()
            && self.evaluator.validate_unused_scalar_captures(&plan.header, plan.definition_span).is_err()
        {
            return Ok(None);
        }
        let header = &plan.header;
        if args.len() != header.param_kinds.len()
            || !args.iter().zip(&header.param_kinds).enumerate()
                .all(|(position, (value, &kind))| crate::runtime::eval::lowered_run::lowered_value_matches_param(header, position, kind, value, Some(program)))
        {
            return Ok(None);
        }
        let evaluated = if self.evaluator.observes_scalar_calls() {
            let function = crate::runtime::eval::indexed::full::scalar_calls::callable_function(callable)
                .expect("callable identity is interned");
            let call = ScalarCallSite { function, definition_span: plan.definition_span, call_span };
            self.evaluator.observe_scalar_plan(self.calls[index].execution.sources(), call, (plan.statement_spans.as_slice(), plan.needs_frame_for_observation), |calls| plan.evaluate_from_values_observed(program, args, calls))
        } else {
            plan.evaluate_from_values(program, args)
        };
        match evaluated {
            Ok(Some(value)) => Ok(Some(value)),
            Ok(None) | Err(_) => Ok(None),
        }
    }

    #[inline(always)]
    fn try_eval_fast_callable_site(
        evaluator: &mut Evaluator,
        slots: &[LoweredValue],
        execution: &FullExecution<'_>,
        site: &FastCallableSite,
    ) -> Option<LoweredValue> {
        let mut int_args = [0i64; 8];
        let (plan, argc) = site.resolve_target_and_args(execution.program(), slots, &mut int_args)?;
        if !plan.header.captures.is_empty()
            && evaluator.validate_unused_scalar_captures(&plan.header, plan.definition_span).is_err()
        {
            return None;
        }
        let args = &int_args[..argc];
        let evaluated = if evaluator.observes_scalar_calls() {
            let call = site.observed_call(slots, plan).expect("callable identity is interned");
            evaluator.observe_scalar_plan(execution.sources(), call, (plan.statement_spans.as_slice(), plan.needs_frame_for_observation), |calls| plan.evaluate_int_args_observed(args, calls))
        } else {
            plan.evaluate_int_args(args)
        };
        evaluated.ok().flatten()
    }

    fn try_eval_fast_value(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<InlineOperand, RuntimeError> {
        let (tag, _) = indexed_value(self.calls[index].execution.instruction_id(instruction), span)?;
        if tag == FullTag::ExprTry {
            return self.try_eval_inline_try(index, instruction, span, 6);
        }
        self.try_eval_fast_expr(index, instruction, span, 6)
    }

    fn try_eval_inline_try(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
        depth: u8,
    ) -> Result<InlineOperand, RuntimeError> {
        if depth == 0
            || self.calls[index].execution.inline_expr(instruction).runs_on_frames()
            || !self.expr_wrappers(index, instruction, span)?.is_empty()
        {
            return Ok(InlineOperand::Pending);
        }
        let execution = self.calls[index].execution.thread_local();
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        let ExprView::Try { value, span: propagation } = ExprView::decode(&execution, tag, payload)
            .map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("try tag has a try view")
        };
        if !self.can_eval_inline_expr(index, value.raw(), depth - 1) {
            return Ok(InlineOperand::Pending);
        }
        self.eval_inline_try(index, value.raw(), span, propagation)
    }

    fn handed_bytes_slot(&self, index: usize, instruction: u32, span: Span) -> Option<usize> {
        let execution = &self.calls[index].execution;
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span).ok()?;
        let ExprView::ModuleCall { mut args, .. } =
            ExprView::decode(execution, tag, payload).ok()?
        else {
            return None;
        };
        let receiver = args.next()?.ok()??;
        if !execution.hands_over(receiver.raw()) {
            return None;
        }
        indexed_slot_read(execution, receiver.raw(), span).ok()?
    }

    fn take_handed_over_bytes(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Option<(usize, LoweredValue)> {
        let execution = &self.calls[index].execution;
        let slot = indexed_slot_read(execution, instruction, span).ok()??;
        if !matches!(
            self.calls[index].slots.get(slot)?,
            LoweredValue::Bytes(_) | LoweredValue::BytesView(_)
        ) || !execution.hands_over(instruction)
            || execution.program().has_scheme_callable_values()
            || self.evaluator.indexed_root_publication_pending()
        {
            return None;
        }
        if self.evaluator.indexed_root_binds(&self.calls[index].slots, slot)
            || self.slot_take_blocked(index, slot, span)
        {
            return None;
        }
        Some((slot, std::mem::replace(&mut self.calls[index].slots[slot], LoweredValue::Unit)))
    }

    /// Runs an inline module call, all of which only convert values. Gives
    /// nothing when an operand left the expression.
    fn eval_inline_conversion(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
    ) -> Result<Option<super::super::Converted>, RuntimeError> {
        let execution = self.calls[index].execution.thread_local();
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        let ExprView::ModuleCall { op, args, span: value_span, .. } =
            ExprView::decode(&execution, tag, payload)
                .map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("module call tag has a typed call view")
        };
        let count = args.len();
        let mut values = [const { None }; super::super::MAX_CONVERSION_ARGUMENTS];
        let mut handed_over = None;
        for (position, (slot, arg)) in values.iter_mut().zip(args).enumerate() {
            let Some(arg) = arg.map_err(|error| indexed_error(error, value_span))? else { continue };
            if position == 0
                && super::super::is_bytes_with_op(op)
                && let Some((taken, value)) = self.take_handed_over_bytes(index, arg.raw(), value_span)
            {
                handed_over = Some(taken);
                *slot = Some(value);
                continue;
            }
            match self.eval_inline_child(index, arg.raw(), value_span)? {
                InlineOperand::Value(value) => *slot = Some(value),
                InlineOperand::Escaped => return Ok(None),
                InlineOperand::Pending => unreachable!("checked inline module argument"),
            }
        }
        let converted = self.evaluator.observe_indexed_module_call(op, value_span, |_| {
            super::super::convert_values(op, &mut values[..count], value_span).map(Some)
        });
        if let Some(slot) = handed_over {
            let failed = matches!(
                &converted,
                Err(_)
                    | Ok(Some(super::super::Converted::Value(LoweredValue::Null)))
                    | Ok(Some(super::super::Converted::Result(Err(_))))
            );
            if failed && let Some(original) = values.first_mut().and_then(Option::take) {
                self.calls[index].slots[slot] = original;
            }
        }
        converted
    }

    /// `?` on an operand that is known to run inline.
    fn eval_inline_try(&mut self, index: usize, operand: u32, span: Span, propagation: Span) -> Result<InlineOperand, RuntimeError> {
        self.evaluator.pending_traceback = None;
        let execution = &self.calls[index].execution;
        let (tag, _) = indexed_value(execution.instruction_id(operand), span)?;
        let operand = if tag == FullTag::ExprModuleCall && !execution.is_in_place(operand) {
            match self.eval_inline_conversion(index, operand, span)? {
                Some(super::super::Converted::Result(Ok(value))) if self.evaluator.coverage.is_none() => {
                    return Ok(InlineOperand::Value(value));
                }
                Some(converted) => converted.into_value(),
                None => return Ok(InlineOperand::Escaped),
            }
        } else {
            match self.eval_inline_child(index, operand, span)? {
                InlineOperand::Value(value) => value,
                InlineOperand::Escaped => return Ok(InlineOperand::Escaped),
                InlineOperand::Pending => unreachable!("checked inline try operand"),
            }
        };
        if self.evaluator.coverage.is_some() {
            self.evaluator.coverage_try(self.calls[index].execution.sources(), propagation, &operand);
        }
        match self.evaluator.indexed_question_value(operand, propagation)? {
            Ok(value) => Ok(InlineOperand::Value(value)),
            Err(value) => {
                let ControlFlow::Break(value) = self
                    .evaluator
                    .preserve_lexical_expression_flow::<()>(StmtFlow::Propagate(value))
                else {
                    unreachable!("propagation crosses an expression boundary")
                };
                self.complete_expression_escape(index, value)?;
                Ok(InlineOperand::Escaped)
            }
        }
    }

    fn try_eval_fast_expr(
        &mut self,
        index: usize,
        instruction: u32,
        span: Span,
        depth: u8,
    ) -> Result<InlineOperand, RuntimeError> {
        let call = &self.calls[index];
        let execution = &call.execution;
        let (tag, _) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag == FullTag::ExprDirectPureCall
            && !execution.program().has_scheme_callable_values()
            && let Some(plan) = execution.scalar_call(instruction)
        {
            return Ok(match Self::try_eval_scalar_call_direct(self.evaluator, &call.slots, execution, plan) {
                Some(value) => InlineOperand::Value(value),
                None => InlineOperand::Pending,
            });
        }
        if self.leaf.is_none()
            && self.evaluator.coverage.is_none()
            && !execution.program().has_scheme_callable_values()
            && self.scalar_fast_path_ready()
            && tag.is_static_call()
            && execution.inline_expr(instruction).calls_leaf()
        {
            return self.eval_leaf_operand::<true>(index, instruction, span);
        }
        if execution.inline_expr(instruction).runs_on_frames() {
            return Ok(InlineOperand::Pending);
        }
        if matches!(tag, FullTag::ExprTypedCall | FullTag::ExprDynamicCall)
            && !execution.program().has_scheme_callable_values()
            && let Some(site) = execution.fast_callable_site(instruction)
            && let Some(value) = Self::try_eval_fast_callable_site(self.evaluator, &call.slots, execution, site)
        {
            return Ok(InlineOperand::Value(value));
        }
        if tag.is_eager_atom() {
            if !self.expr_wrappers(index, instruction, span)?.is_empty() {
                return Ok(InlineOperand::Pending);
            }
            let call = &mut self.calls[index];
            let (_, payload) = indexed_value(call.execution.instruction_id(instruction), span)?;
            let value = super::indexed_eager_atom_value(
                &call.execution,
                tag,
                payload,
                &mut call.slots,
                span,
            )?;
            let value = if tag == FullTag::ExprParam {
                super::materialize_indexed_callable(self.evaluator, &call.execution, &call.applications, instruction, value, span)?
            } else {
                value
            };
            return Ok(InlineOperand::Value(value));
        }
        if self.expr_in_place(index, instruction) {
            if !self.expr_wrappers(index, instruction, span)?.is_empty() {
                return Ok(InlineOperand::Pending);
            }
            return self.eval_inline_in_place(index, instruction, span);
        }
        let proof = execution.inline_expr(instruction);
        // A tree around a call runs only when nothing can turn the call away
        // once its other operands have been evaluated.
        if !proof.fits(depth, &self.evaluator.script_arguments)
            && !(proof.fits_around_leaf(depth, &self.evaluator.script_arguments)
                && self.leaf.is_none() && self.evaluator.coverage.is_none() && !self.evaluator.force_frames
                && self.evaluator.route_witness_sink.is_none() && self.evaluator.pending_value_block_flow.is_none()
                && self.scalar_fast_path_ready())
        {
            return Ok(InlineOperand::Pending);
        }
        self.eval_inline_child(index, instruction, span)
    }

    fn try_scalar_call(
        &mut self,
        index: usize,
        caller: &FullExecution<'p>,
        plan: &ScalarCall,
        next: FrameContinuation,
    ) -> Result<Option<FrameContinuation>, RuntimeError> {
        // Scoped scalar calls also elide nested frames. Near the limit, let
        // the frame route admit each call in order and report the actual one
        // that overflows rather than accepting a whole compact plan.
        if !self.scalar_call_depth_ready() {
            return Ok(Some(next));
        }
        let span = plan.call_span;
        if self.scalar_fast_path_ready()
            && self.evaluator.due_within_deadline().is_none()
            && let Some(value) = Self::try_eval_scalar_call_direct(self.evaluator, &self.calls[index].slots, caller, plan)
        {
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(None);
        }
        if self.evaluator.coverage.is_some() {
            return Ok(Some(next));
        }
        if plan.reads_slots() && self.evaluator.indexed_root_publication_pending() {
            self.evaluator.sync_indexed_root_slots(&mut self.calls[index].slots, span)?;
        }
        let Some(input) = plan.prepare_input(caller.program(), &self.calls[index].slots)? else {
            return Ok(Some(next));
        };
        self.check_call_depth(plan.function, span)?;
        self.evaluator.validate_unused_scalar_captures(&plan.header, span)?;
        let name = caller.program().function_view_at(plan.index).expect("scalar call target is a verified function")
            .traceback_name().map_err(|error| indexed_error(error, span))?;
        self.observe_call_enter(plan.function, name, CallEntry::ScalarPlan, caller.sources(), plan.definition_span, span);
        let scope_id = self.evaluator.enter_owned_host_scope();
        let namespace = self.evaluator.retain_call_binding_namespace(caller.program().binding_namespace());
        let mut trace_unwind = Vec::new();
        let result = self.check_statement_interruptions(span).and_then(|()| {
            self.evaluator.pending_traceback = None;
            if self.evaluator.observes_scalar_calls() {
                let (result, unwind) = self.evaluator.observe_scalar_body(caller.sources(), |calls| {
                    plan.evaluate_input_observed(caller.program(), input, calls)
                });
                trace_unwind = unwind;
                result
            } else {
                plan.evaluate_input(caller.program(), input)
            }
        });
        let value = match result {
            Ok(value) => value,
            Err(error) => {
                // Hand the active logical call to the normal unwinder without
                // repeating argument evaluation or the callee checkpoint.
                let execution = FullExecution::for_function(caller.program_owner(), plan.index)
                    .expect("scalar call target is a verified function");
                self.calls.push(CallFrame {
                    owner: FrameOwner::Function(plan.function, CallableKind::Pure),
                    producer: false,
                    cancelled: false,
                    scope_id,
                    execution,
                    applications: plan.applications.as_deref().cloned()
                        .unwrap_or_else(|| self.evaluator.frame_scratch.empty_applications.clone()),
                    last_instantiation: None,
                    namespace_guards: FrameNamespaceGuards::new(namespace, None),
                    slots: FrameSlots::Owned(Vec::new()),
                    slot_scopes: Vec::new(),
                    call_span: span,
                    definition_span: plan.definition_span,
                    work: Vec::new(),
                    defers: Vec::new(),
                    block_scopes: Vec::new(),
                    block_defer_offsets: Vec::new(),
                    return_to: Some(self.evaluator.frame_scratch.take_continuation(next)),
                });
                self.begin_error_unwind_traced(error, &trace_unwind);
                return Ok(None);
            }
        };
        let cleanup = self.evaluator.exit_owned_host_scope(scope_id);
        self.observe_call_return(plan.function, CallableKind::Pure, span);
        drop(namespace);
        self.evaluator.prune_binding_values();
        // The scalar body cannot write its caller's slots. The root was
        // published on entry, and a hook or scope write requires a refresh.
        if !matches!(self.calls[index].owner, FrameOwner::Block { .. })
            || self.evaluator.indexed_root_publication_pending()
        {
            self.refresh_caller_bindings(index, span)?;
        }
        if let Err(error) = cleanup {
            if let FrameContinuation::UtilsCacheResult(state) = next {
                self.evaluator.trace_lowered_utils_cache_result(state.span);
            }
            self.begin_error_unwind(error);
        } else {
            self.push_value(index, FrameValue::Value(value), next);
        }
        Ok(None)
    }

    fn eval_expr_view<'e>(
        &mut self,
        index: usize,
        instruction: u32,
        tag: FullTag,
        view_kind: ExprViewKind,
        execution: &'e FullExecution<'_>,
        payload: FullPayload<'e>,
        span: Span,
        mut next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        match view_kind {
            ExprViewKind::RunCapture | ExprViewKind::SpawnRun | ExprViewKind::RunPipeline => {
                self.start_process_run(index, instruction, tag, span, next)?;
            }
            ExprViewKind::SpawnCommand => {
                let super::ExprView::SpawnCommand { command, span } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("spawn-command tag has a command view")
                };
                self.push_expr(
                    index,
                    command.raw(),
                    span,
                    FrameContinuation::SpawnCommand {
                        span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::Wait => {
                let super::ExprView::Wait { target, span } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("wait tag has a wait view")
                };
                self.push_expr(
                    index,
                    target.raw(),
                    span,
                    FrameContinuation::Wait {
                        span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::ListPipeline => {
                let (input, pipeline_span, stages) = indexed_value_pipeline_input(
                    execution,
                    instruction,
                    span,
                    self.evaluator.coverage.is_some(),
                )?;
                self.push_expr(
                    index,
                    input,
                    pipeline_span,
                    FrameContinuation::StageValueInput {
                        span: pipeline_span,
                        stages: Box::new(stages),
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::ValueBlock => {
                let super::ExprView::ValueBlock { body, span } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("value-block tag has a value-block view")
                };
                self.calls[index].work.push(FrameWork::ExpressionBoundary(Box::new(WorkExpressionBoundaryState {
                    policy: ExpressionBoundaryPolicy::Value,
                    next,
                })));
                self.push_statement_block(index, body.block_id(), span)?;
            }
            ExprViewKind::Loop => {
                let super::ExprView::Loop {
                    body,
                    span: loop_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("loop tag has a loop view")
                };
                self.calls[index].work.push(FrameWork::Loop {
                    body: body.block_id(),
                    span: loop_span,
                    completion: Some(Box::new(next)),
                });
            }
            ExprViewKind::Retry => {
                let super::ExprView::Retry {
                    delays,
                    pattern,
                    body,
                    span: retry_span,
                    schedule,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("retry tag has a typed retry view")
                };
                let normalize_error_payload = self.calls[index]
                    .execution
                    .expression_has_generic_error_result(instruction, &self.calls[index].applications)
                    .map_err(|error| indexed_error(error, retry_span))?;
                let delay_position = delays.position();
                let delay_count = delays.len();
                self.eval_retry_delay(
                    index,
                    Box::new(RetryFrameState {
                        instruction,
                        normalize_error_payload,
                        delay_position,
                        pattern: pattern.map(|pattern| pattern.raw()),
                        body: body.block_id(),
                        span: retry_span,
                        schedule_kind: schedule,
                        delay_values: Vec::with_capacity(delay_count),
                        delays: None,
                        attempt_index: 0,
                        max_attempts: 0,
                        last_error: None,
                        last_traceback: None,
                    }),
                    Box::new(next),
                )?;
            }
            ExprViewKind::Capture => {
                let super::ExprView::Capture { body, span } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("capture tag has a typed capture view")
                };
                let normalize_error_payload = self.calls[index]
                    .execution
                    .expression_has_generic_error_result(instruction, &self.calls[index].applications)
                    .map_err(|error| indexed_error(error, span))?;
                self.calls[index].work.push(FrameWork::ExpressionBoundary(Box::new(WorkExpressionBoundaryState {
                    policy: ExpressionBoundaryPolicy::Capture { normalize_error_payload },
                    next,
                })));
                self.push_statement_block(index, body.block_id(), span)?;
            }
            ExprViewKind::ContextScope => {
                let super::ExprView::ContextScope {
                    kind,
                    input,
                    body,
                    span: context_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("context-scope tag has a typed view")
                };
                self.push_expr(
                    index,
                    input.raw(),
                    context_span,
                    FrameContinuation::ContextScopeEntry {
                        kind,
                        body: body.block_id(),
                        span: context_span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::ErrorContext => {
                let super::ExprView::ErrorContext {
                    message,
                    body,
                    span: context_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("error-context tag has an error-context view")
                };
                self.push_expr(
                    index,
                    message.raw(),
                    context_span,
                    FrameContinuation::ErrorContextEntry {
                        body: body.block_id(),
                        span: context_span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::Binary => {
                let super::ExprView::Binary {
                    op,
                    left,
                    right,
                    span: value_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("binary tag has a binary view")
                };
                let consume = match &next {
                    FrameContinuation::Assign(state) if op == BinaryOp::Add
                        && state.op == AssignOp::Set
                        && state.check.is_none()
                        && indexed_slot_read(execution, left.raw(), value_span)?
                            == Some(state.slot)
                        && !self.slot_take_blocked(index, state.slot, value_span) =>
                    {
                        Some(state.slot)
                    }
                    _ => None,
                };
                if !matches!(op, BinaryOp::And | BinaryOp::Or)
                    && self.evaluator.pending_value_block_flow.is_none()
                    && self.can_eval_inline_expr(index, left.raw(), 6)
                    && self.can_eval_inline_expr(index, right.raw(), 6)
                {
                    let left_val = match self.eval_inline_child(index, left.raw(), value_span)? {
                        InlineOperand::Value(v) => v,
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => unreachable!("checked inline binary left"),
                    };
                    let right_val = match self.eval_inline_child(index, right.raw(), value_span)? {
                        InlineOperand::Value(v) => v,
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => unreachable!("checked inline binary right"),
                    };
                    let left_val = take_consumed_list_operand(self.evaluator, assignment_root_prefix(&mut next), &mut self.calls[index].slots, consume, left_val, &right_val);
                    let value = lowered_binary_value(op, left_val, right_val, value_span)?;
                    self.push_value(index, FrameValue::Value(value), next);
                    return Ok(());
                }
                let continuation = if self.evaluator.coverage.is_some() && matches!(op, BinaryOp::And | BinaryOp::Or) {
                    self.coverage_bool_left(index, op, left.raw(), right.raw(), value_span, next)
                } else {
                    FrameContinuation::BinaryLeft { op, right: right.raw(), consume, span: value_span, next: self.evaluator.frame_scratch.take_continuation(next) }
                };
                self.push_expr(
                    index,
                    left.raw(),
                    value_span,
                    continuation,
                );
            }
            ExprViewKind::IfExpr => {
                let super::ExprView::IfExpr {
                    branches,
                    else_value,
                    span: value_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("if-expression tag has an if-expression view")
                };
                if !self.evaluator.force_frames
                    && execution.inline_expr(instruction).fits(6, &self.evaluator.script_arguments)
                    && self.scalar_fast_path_ready()
                {
                    match self.eval_inline_child(index, instruction, value_span)? {
                        InlineOperand::Value(value) => {
                            self.push_value(index, FrameValue::Value(value), next);
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.start_if_expr(
                    index,
                    instruction,
                    branches.position(),
                    else_value.raw(),
                    value_span,
                    span,
                    Box::new(next),
                )?;
            }
            ExprViewKind::MatchExpr => {
                let ExprView::MatchExpr { value, mut arms, span: value_span } =
                    ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("match-expression tag has a matching borrowed expression view")
                };
                let value = value.raw();
                let arms_position = match execution.indexed_match(instruction, arms.len()) {
                    Some(plan) => MatchExprCursor::Indexed { plan, offset: 0 },
                    None => {
                        arms.preflight().map_err(|error| indexed_error(error, value_span))?;
                        MatchExprCursor::Linear(arms.position())
                    }
                };
                if self.evaluator.pending_value_block_flow.is_none() {
                    match self.eval_inline_expr(index, value, value_span, 4)? {
                        InlineOperand::Value(matched_value) => {
                            if matches!(matched_value, LoweredValue::ResultErr(_)) {
                                self.evaluator.pending_traceback = None;
                            }
                            self.select_expr_match_arm(index, instruction, arms_position, matched_value, value_span, next)?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                let next = self.evaluator.frame_scratch.take_continuation(next);
                self.push_expr(
                    index,
                    value,
                    value_span,
                    FrameContinuation::MatchExprValue(Box::new(MatchExprValueState {
                        instruction,
                        arms: arms_position,
                        span: value_span,
                        next,
                    })),
                );
            }
            ExprViewKind::PatternIf => {
                let view = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                let (position, value_span) = match view {
                    super::ExprView::PatternIf {
                        branches,
                        span,
                        ..
                    } => {
                        (branches.position(), span)
                    }
                    _ => unreachable!("pattern-if tag has a matching borrowed expression view"),
                };
                self.start_expr_pattern_branch(
                    index,
                    instruction,
                    position,
                    value_span,
                    Box::new(next),
                )?;
            }
            ExprViewKind::StrMatchExpr | ExprViewKind::TagMatchExpr => {
                let view = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                let value = match view {
                    super::ExprView::StrMatchExpr { value, .. }
                    | super::ExprView::TagMatchExpr { value, .. } => value.raw(),
                    _ => unreachable!("string/tag match tag has a matching borrowed view"),
                };
                self.push_expr(
                    index,
                    value,
                    span,
                    FrameContinuation::StrTagMatch {
                        instruction,
                        span,
                        next: Box::new(next),
                    },
                );
            }
            // Compound expressions and formatted strings must stay in the active heap-backed frame machine.
            // Falling back to the recursive evaluator here would nest another explicit runner for each Result
            // call in the expression and consume native stack even when the outer loop itself is iterative.
            ExprViewKind::List | ExprViewKind::ListBuild => {
                let mut items = indexed_list_literal_view(
                    execution,
                    tag,
                    payload,
                    span,
                )?;
                items.preflight(span)?;
                if let Some((operand, splice, item_span)) = items.next_operand(span)? {
                    let position = items.position();
                    let capacity = items.len();
                    let values = if tag == FullTag::ExprList && capacity < super::super::LOWERED_SHARED_LIST_THRESHOLD {
                        super::super::LoweredListBuilder::for_items(capacity)
                    } else {
                        super::super::LoweredListBuilder::with_capacity(capacity)
                    };
                    self.push_expr(
                        index,
                        operand,
                        item_span,
                        FrameContinuation::ListItems {
                            state: Box::new(ListItemsState {
                                instruction,
                                position,
                                splice,
                                item_span,
                                values,
                                span,
                            }),
                            next: Box::new(next),
                        },
                    );
                } else {
                    self.push_value(
                        index,
                        FrameValue::Value(LoweredValue::List(Vec::new())),
                        next,
                    );
                }
            }
            ExprViewKind::MapLiteral => {
                let mut entries = indexed_map_literal_view(
                    execution,
                    tag,
                    payload,
                    span,
                )?;
                entries
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                let position = entries.position();
                self.step_map_literal(
                    index,
                    Box::new(MapLiteralState {
                        instruction,
                        position,
                        fields: BTreeMap::new(),
                        key: None,
                        reading_key: false,
                        span,
                    }),
                    Box::new(next),
                )?;
            }
            ExprViewKind::RecordUpdate => {
                let (base, updates, update_span) = decode_record_updates(
                    execution,
                    tag,
                    payload,
                    span,
                )?;
                self.push_expr(
                    index,
                    base,
                    update_span,
                    FrameContinuation::RecordUpdateBase(Box::new(RecordUpdateBaseState {
                        instruction,
                        position: updates.position(),
                        span: update_span,
                        next: Box::new(next),
                    })),
                );
            }
            ExprViewKind::Record => {
                if !self.evaluator.force_frames
                    && execution.inline_expr(instruction).fits(6, &self.evaluator.script_arguments)
                    && self.scalar_fast_path_ready()
                {
                    match self.eval_inline_child(index, instruction, span)? {
                        InlineOperand::Value(value) => {
                            self.push_value(index, FrameValue::Value(value), next);
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                let mut entries = indexed_record_literal_view(
                    execution,
                    tag,
                    payload,
                    span,
                )?;
                entries
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                let capacity = entries.len();
                let position = entries.position();
                let mut peek = entries.clone();
                let starts_with_spread = matches!(
                    peek.next().transpose().map_err(|error| indexed_error(error, span))?,
                    Some(RecordEntryView::Spread(_))
                );
                let mut fields = crate::runtime::eval::RecordFieldBuffer::new();
                if !starts_with_spread && capacity > crate::runtime::eval::RECORD_FIELD_BUFFER_INLINE {
                    fields.reserve_exact(capacity);
                }
                self.step_record_items(
                    index,
                    Box::new(RecordItemsState {
                        instruction,
                        position,
                        fields,
                        span,
                    }),
                    Box::new(next),
                )?;
            }
            ExprViewKind::ListComp | ExprViewKind::MapComp => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                let (map, key, value, mut qualifiers, value_span) = match view {
                    ExprView::ListComp {
                        value,
                        qualifiers,
                        span,
                    } => (false, None, value.raw(), qualifiers, span),
                    ExprView::MapComp {
                        key,
                        value,
                        qualifiers,
                        span,
                    } => (true, Some(key.raw()), value.raw(), qualifiers, span),
                    _ => unreachable!("comprehension tag has a comprehension view"),
                };
                qualifiers
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                let position = qualifiers.position();
                let first = qualifiers
                    .next()
                    .transpose()
                    .map_err(|error| indexed_error(error, span))?;
                if !matches!(first, Some(CompQualifierView::For { .. })) {
                    return Err(RuntimeError::new(
                        "indexed-ir",
                        "comprehension qualifiers must start with for",
                    )
                    .with_span(span));
                }
                qualifiers
                    .resume(position)
                    .map_err(|error| indexed_error(error, span))?;
                let streams = Arc::new(std::sync::Mutex::new(Vec::new()));
                self.calls[index]
                    .work
                    .push(FrameWork::CompCleanup(streams.clone()));
                let state = ListCompState {
                    map,
                    key,
                    value,
                    instruction,
                    position,
                    iterators: Vec::new(),
                    streams,
                    values: super::super::LoweredListBuilder::new(),
                    map_values: BTreeMap::new(),
                    pulls: 0,
                    span: value_span,
                };
                self.step_comp_qualifier(index, Box::new(state), Box::new(next))?;
            }
            ExprViewKind::FmtString | ExprViewKind::PathFmtString => {
                let (mut parts, fmt) = decode_fmt(
                    execution,
                    tag,
                    payload,
                    span,
                )?;
                parts
                    .preflight()
                    .map_err(|error| indexed_error(error, span))?;
                let position = parts.position();
                self.step_fmt(
                    index,
                    Box::new(FmtState {
                        instruction,
                        position,
                        fmt,
                        span,
                    }),
                    Box::new(next),
                )?;
            }
            ExprViewKind::ResultFallback => {
                let super::ExprView::ResultFallback { left, right } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("result-fallback tag has a result-fallback view")
                };
                let mode = self.calls[index].execution.wrapper_mode(instruction, &self.calls[index].applications).map_err(|error| indexed_error(error, span))?.unwrap_or(crate::sema::wrapper_operation::WrapperMode::Result);
                if mode == crate::sema::wrapper_operation::WrapperMode::Result
                    && let Some(selected) = self.try_inline_map_get(index, left.raw(), span)?
                {
                    match selected {
                        InlineOperand::Value(value) => self.push_value(index, FrameValue::Value(value), next),
                        InlineOperand::Escaped => {}
                        InlineOperand::Pending => self.push_expr(index, right.raw(), span, next),
                    }
                    return Ok(());
                }
                self.push_expr(
                    index,
                    left.raw(),
                    span,
                    FrameContinuation::ResultFallback {
                        right: right.raw(),
                        mode,
                        span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::Ok => {
                let super::ExprView::Ok(value) =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("ok tag has an ok view")
                };
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::WrapOk(Box::new(next)),
                );
            }
            ExprViewKind::ProcCallResult => {
                let super::ExprView::ProcCallResult(value) =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("proc-call-result tag has a proc-call-result view")
                };
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::ProcCallResult(Box::new(next)),
                );
            }
            ExprViewKind::Err => {
                let super::ExprView::Err { value, cause } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("err tag has an err view")
                };
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::WrapErr {
                        cause: cause.map(|cause| cause.raw()),
                        span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::Try => {
                let super::ExprView::Try {
                    value,
                    span: propagation,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("try tag has a try view")
                };
                // The propagation's own place: a traceback that starts here
                // names it, not the call that is running.
                // The `?` reuses only a traceback that its operand records.
                self.evaluator.pending_traceback = None;
                self.push_expr(
                    index,
                    value.raw(),
                    span,
                    FrameContinuation::Try {
                        span: propagation,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::CheckedValue => {
                let super::ExprView::CheckedValue {
                    value,
                    span: value_span,
                    ..
                } =
                    super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("checked-value tag has a checked-value view")
                };
                self.push_expr(
                    index,
                    value.raw(),
                    value_span,
                    FrameContinuation::CheckedValue(Box::new(CheckedValueState {
                        instruction,
                        span: value_span,
                        next: Box::new(next),
                    })),
                );
            }
            ExprViewKind::CodecSchema => {
                let super::ExprView::CodecSchema { op, format, input, check, span } = super::ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? else { unreachable!() };
                let check = super::indexed_type_check(check, span)?;
                self.push_expr(index, format.raw(), span, FrameContinuation::CodecSchemaFormat(Box::new(CodecSchemaFormatState { op, input: input.raw(), check, span, next: Box::new(next) })));
            }
            ExprViewKind::Require => {
                let super::ExprView::Require {
                    value,
                    check,
                    span: value_span,
                    ..
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("require tag has a require view")
                };
                let check = match check.schema {
                    Some(schema) if !matches!(schema.as_ref(), crate::runtime::eval::require::PreparedSchema::Validate(crate::sema::types::Type::Module(_))) =>
                        RequireCheck::Prepared(Arc::clone(schema)),
                    _ => RequireCheck::Runtime(super::indexed_type_check(check, span)?),
                };
                let next = self.evaluator.frame_scratch.take_continuation(next);
                self.push_expr(
                    index,
                    value.raw(),
                    value_span,
                    FrameContinuation::Require(RequireState {
                        check,
                        span: value_span,
                        next,
                    }),
                );
            }
            ExprViewKind::Method => {
                let ExprView::Method {
                    receiver,
                    name,
                    mut args,
                    span: value_span,
                } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("method tag has a typed method view")
                };
                args.preflight()
                    .map_err(|error| indexed_error(error, value_span))?;
                let position = args.position();
                let receiver = receiver.raw();
                // `x = x.set(..)` and its shape: the call's result overwrites
                // the very slot the receiver reads, so the receiver can be
                // taken out of the slot rather than copied. Anything else — a
                // nested call, a different destination — keeps the plain copy.
                let consume = match &next {
                    FrameContinuation::Assign(state) if state.op == AssignOp::Set
                        && state.check.is_none()
                        && indexed_slot_read(
                            execution,
                            receiver,
                            value_span,
                        )? == Some(state.slot)
                        && (if self.evaluator.indexed_root_binds(&self.calls[index].slots, state.slot) {
                            match (name, self.calls[index].slots.get(state.slot)) {
                                ("push" | "extend", Some(LoweredValue::List(_) | LoweredValue::SharedList(_) | LoweredValue::DenseList(_))) => {
                                    !self.root_write_through_blocked()
                                }
                                ("set", Some(LoweredValue::Map(_))) | ("add", Some(LoweredValue::Set(_))) => {
                                    !self.root_slot_take_unsafe(index)
                                }
                                _ => false,
                            }
                        } else {
                            !self.slot_store_may_fail(index, state.slot, value_span)
                        }) =>
                    {
                        Some(state.slot)
                    }
                    _ => None,
                };
                if self.evaluator.pending_value_block_flow.is_none()
                    && self.can_eval_inline_expr(index, receiver, 4)
                {
                    let mut all_args_inline = true;
                    for arg in args.clone() {
                        let arg = arg.map_err(|error| indexed_error(error, value_span))?;
                        if !self.can_eval_inline_expr(index, arg.raw(), 4) {
                            all_args_inline = false;
                            break;
                        }
                    }
                    if all_args_inline {
                        let receiver_val = match self.eval_inline_child(index, receiver, value_span)? {
                            InlineOperand::Value(v) => v,
                            InlineOperand::Escaped => return Ok(()),
                            InlineOperand::Pending => unreachable!("checked inline receiver"),
                        };
                        let mut values = MethodArgs::with_capacity(args.len());
                        for arg in args {
                            let arg = arg.map_err(|error| indexed_error(error, value_span))?;
                            match self.eval_inline_child(index, arg.raw(), value_span)? {
                                InlineOperand::Value(v) => values.push(v),
                                InlineOperand::Escaped => return Ok(()),
                                InlineOperand::Pending => unreachable!("checked inline method arg"),
                            }
                        }
                        let receiver_val =
                            take_consumed_receiver(self.evaluator, assignment_root_prefix(&mut next), &mut self.calls[index].slots, consume, receiver_val, &values);
                        if let Some(plan) = execution.registered_call_plan(instruction) {
                            let result = self.evaluator.eval_indexed_registered_method_dispatch(&plan, receiver_val, values, value_span)?;
                            let value = match result {
                                ControlFlow::Continue(value) => FrameValue::Value(value),
                                ControlFlow::Break(value) => FrameValue::Break(value),
                            };
                            self.push_value(index, value, next);
                        } else if let Some(method) = execution
                            .registered_scheme_method(instruction, &self.calls[index].applications)
                            .map_err(|error| indexed_error(error, value_span))?
                        {
                            let result = self.evaluator.eval_indexed_registered_method_identity_dispatch(method, receiver_val, values, value_span)?;
                            let value = match result {
                                ControlFlow::Continue(value) => FrameValue::Value(value),
                                ControlFlow::Break(value) => FrameValue::Break(value),
                            };
                            self.push_value(index, value, next);
                        } else {
                            self.push_method_result(index, receiver_val, name, values, value_span, next)?;
                        }
                        return Ok(());
                    }
                }
                let name: Arc<str> = Arc::from(name);
                self.push_expr(
                    index,
                    receiver,
                    value_span,
                    FrameContinuation::MethodReceiver(MethodReceiverState {
                        instruction,
                        position,
                        name,
                        span: value_span,
                        consume,
                        next: Box::new(next),
                    }),
                );
            }
            ExprViewKind::DynamicCall | ExprViewKind::TypedCall => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?;
                let (callee, typed_kind, mut args, value_span) = match view {
                    ExprView::DynamicCall {
                        callee,
                        args,
                        span,
                    } => (callee.raw(), None, args, span),
                    ExprView::TypedCall {
                        callee,
                        kind,
                        args,
                        span,
                        ..
                    } => (callee.raw(), Some(kind), args, span),
                    _ => unreachable!("dynamic call tag has a typed call view"),
                };
                let capacity = args.len();
                args.preflight()
                    .map_err(|error| indexed_error(error, value_span))?;
                let position = args.position();
                if self.evaluator.pending_value_block_flow.is_none() {
                    match self.eval_inline_operand(index, callee, value_span)? {
                        InlineOperand::Value(callee_val) => {
                            if let Some(kind) = typed_kind {
                                super::indexed_typed_callee_kind(&callee_val, kind, value_span)?;
                            }
                            let values = self.evaluator.take_lowered_slots(0);
                            self.push_dynamic_arguments(
                                index,
                                callee_val,
                                instruction,
                                position,
                                values,
                                None,
                                value_span,
                                next,
                            )?;
                            return Ok(());
                        }
                        InlineOperand::Escaped => return Ok(()),
                        InlineOperand::Pending => {}
                    }
                }
                self.push_expr(
                    index,
                    callee,
                    value_span,
                    FrameContinuation::DynamicCallee(Box::new(DynamicCalleeState {
                        instruction,
                        position,
                        capacity,
                        typed_kind,
                        span: value_span,
                        next: Box::new(next),
                    })),
                );
            }
            ExprViewKind::Field => {
                let super::ExprView::Field {
                    base,
                    name,
                    span: value_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("field tag has a field view")
                };
                let base = base.raw();
                let mode = self.calls[index].execution.wrapper_mode(instruction, &self.calls[index].applications).map_err(|error| indexed_error(error, span))?;
                if mode.is_none() && !self.evaluator.force_frames
                    && let Some(base) = Evaluator::indexed_field_chain_ref(
                        execution,
                        base,
                        &self.calls[index].slots,
                        value_span,
                    )?
                    && let Some(value) = super::values::indexed_record_field_value(execution, base, name)
                {
                    let value = if matches!(value, LoweredValue::Callable(_)) && execution.program().has_invocation(instruction) {
                        super::materialize_indexed_callable(self.evaluator, execution, &self.calls[index].applications, instruction, value, span)?
                    } else { value };
                    self.push_value(index, FrameValue::Value(value), next);
                    return Ok(());
                }
                self.push_expr(
                    index,
                    base,
                    value_span,
                    FrameContinuation::Field(Box::new(FieldState {
                        instruction,
                        mode,
                        name,
                        span: value_span,
                        next: Box::new(next),
                    })),
                );
            }
            ExprViewKind::Index => {
                let super::ExprView::Index {
                    base,
                    index: operand,
                    span: value_span,
                    key_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("index tag has an index view")
                };
                let continuation = match operand {
                    crate::runtime::eval::IndexOperand::Ordinary(key) => {
                        let check = self.calls[index].execution.index_key_check(instruction, &self.calls[index].applications).map_err(|error| indexed_error(error, value_span))?;
                        FrameContinuation::IndexBase { instruction: key.raw(), check, span: value_span, key_span, next: Box::new(next) }
                    }
                    crate::runtime::eval::IndexOperand::NegativeLiteral(distance) => {
                        let mode = self.calls[index].execution.index_literal_mode(instruction, distance, &self.calls[index].applications).map_err(|error| indexed_error(error, value_span))?;
                        FrameContinuation::IndexLiteral { mode, span: value_span, key_span, next: Box::new(next) }
                    }
                };
                self.push_expr(index, base.raw(), value_span, continuation);
            }
            ExprViewKind::IndexFromEnd => {
                let super::ExprView::IndexFromEnd {
                    base,
                    distance,
                    span: value_span,
                } = super::ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("index-from-end tag has an index-from-end view")
                };
                self.push_expr(
                    index,
                    base.raw(),
                    value_span,
                    FrameContinuation::IndexLiteral {
                        mode: crate::runtime::eval::indexed::full::PreparedIndexLiteral::FromEnd(distance.get()),
                        span: value_span,
                        key_span: value_span,
                        next: Box::new(next),
                    },
                );
            }
            ExprViewKind::ModuleCall => {
                let ExprView::ModuleCall {
                    op,
                    call_plan,
                    mut args,
                    span: value_span,
                } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("module call tag has a typed call view")
                };
                let capacity = args.len();
                args.preflight()
                    .map_err(|error| indexed_error(error, value_span))?;
                let mut state = ModuleArgumentsState {
                    op,
                    call_plan: call_plan.cloned(),
                    instruction,
                    position: args.position(),
                    values: Vec::with_capacity(capacity),
                    span: value_span,
                    next,
                };
                match self.next_module_argument(index, &mut state)? {
                    ModuleArgumentStep::Evaluate(argument) => {
                        self.push_expr(index, argument, value_span, FrameContinuation::ModuleArguments(Box::new(state)));
                    }
                    ModuleArgumentStep::Escaped => {}
                    ModuleArgumentStep::Ready => self.finish_module_arguments(index, state)?,
                }
            }
            ExprViewKind::Call | ExprViewKind::SelfCall | ExprViewKind::DirectPureCall | ExprViewKind::ExternalCall => {
                unreachable!("static calls start from their prepared site")
            }
            ExprViewKind::Null |
            ExprViewKind::Unit |
            ExprViewKind::Int |
            ExprViewKind::UInt |
            ExprViewKind::Float |
            ExprViewKind::Duration |
            ExprViewKind::Bool |
            ExprViewKind::Str |
            ExprViewKind::Bytes |
            ExprViewKind::PreparedRegex |
            ExprViewKind::PreparedConstant |
            ExprViewKind::Path |
            ExprViewKind::FunctionRef |
            ExprViewKind::PathFrom |
            ExprViewKind::Param |
            ExprViewKind::Glob |
            ExprViewKind::EmptyMap |
            ExprViewKind::Range |
            ExprViewKind::Tag |
            ExprViewKind::TargetVariant |
            ExprViewKind::Slice |
            ExprViewKind::StrByteLen |
            ExprViewKind::StrByteAt |
            ExprViewKind::StrPredicate |
            ExprViewKind::FsFiles |
            ExprViewKind::FsWalk |
            ExprViewKind::FsList |
            ExprViewKind::FsTempDir |
            ExprViewKind::FsMkdir |
            ExprViewKind::FsRemove |
            ExprViewKind::PathReadText |
            ExprViewKind::PathReadBytes |
            ExprViewKind::PathExists |
            ExprViewKind::PathExecutable |
            ExprViewKind::PathDu |
            ExprViewKind::PathMetadata |
            ExprViewKind::PathReadlink |
            ExprViewKind::PathResolve |
            ExprViewKind::PathWrite |
            ExprViewKind::PathMkdir |
            ExprViewKind::PathRemove |
            ExprViewKind::ProcessCommandArgv |
            ExprViewKind::Abort |
            ExprViewKind::Fail |
            ExprViewKind::Error => {
                return Err(frame_strategy_error(tag, span));
            }
        }
        Ok(())
    }


    fn step_assertion(
        &mut self,
        index: usize,
        mut state: Box<FrameAssertionState>,
    ) -> Result<(), RuntimeError> {
        let execution = self.calls[index].execution.thread_local();
        while let Some(item) = state.work.pop() {
            match item {
                super::AssertionWork::CoverageOperand(span) => {
                    self.evaluator.coverage_decision(execution.sources(), span, "bool", state.passed);
                }
                super::AssertionWork::Left { op, right } => {
                    if (op == BinaryOp::And && !state.passed)
                        || (op == BinaryOp::Or && state.passed)
                    {
                        if !state.passed {
                            let failure = state
                                .reached
                                .get_or_insert_with(|| "boolean assertion failed".into());
                            *failure = super::values::bounded_assertion_text(
                                &format!("{failure} (right operand skipped)"),
                                1024,
                            );
                        }
                    } else {
                        state.work.push(super::AssertionWork::Right {
                            op,
                            left_failure: state.reached.take(),
                        });
                        if self.evaluator.coverage.is_some() && let Some(span) = execution.statement_span(right) {
                            state.work.push(super::AssertionWork::CoverageOperand(span));
                        }
                        state.work.push(super::AssertionWork::Expr(right));
                    }
                }
                super::AssertionWork::Right { op, left_failure } => {
                    if op == BinaryOp::Or
                        && !state.passed
                        && let Some(left_failure) = left_failure
                    {
                        let right = state
                            .reached
                            .take()
                            .unwrap_or_else(|| "boolean assertion failed".into());
                        state.reached = Some(super::values::bounded_assertion_text(
                            &format!("{left_failure}; {right}"),
                            1024,
                        ));
                    }
                }
                super::AssertionWork::Expr(instruction) => {
                    let (tag, payload) = indexed_value(
                        execution.instruction_id(instruction),
                        state.span,
                    )?;
                    if tag == FullTag::ExprBinary {
                        let super::ExprView::Binary {
                            op,
                            left,
                            right,
                            span: operand_span,
                        } = super::ExprView::decode(
                            &execution,
                            tag,
                            payload,
                        )
                        .map_err(|error| indexed_error(error, state.span))?
                        else {
                            unreachable!("binary tag has a binary view")
                        };
                        if matches!(op, BinaryOp::And | BinaryOp::Or) {
                            state.work.push(super::AssertionWork::Left {
                                op,
                                right: right.raw(),
                            });
                            if self.evaluator.coverage.is_some() && let Some(span) = execution.statement_span(left.raw()) {
                                state.work.push(super::AssertionWork::CoverageOperand(span));
                            }
                            state
                                .work
                                .push(super::AssertionWork::Expr(left.raw()));
                            continue;
                        }
                        if super::values::assertion_comparison_op(op) {
                            self.push_expr(
                                index,
                                left.raw(),
                                operand_span,
                                FrameContinuation::AssertionComparisonLeft {
                                    state,
                                    instruction,
                                    op,
                                    right: right.raw(),
                                    span: operand_span,
                                },
                            );
                            return Ok(());
                        }
                    }
                    self.push_expr(
                        index,
                        instruction,
                        state.span,
                        FrameContinuation::AssertionValue(state),
                    );
                    return Ok(());
                }
            }
        }
        if state.passed {
            return Ok(());
        }
        let failure = state.failure.take().unwrap_or_else(|| {
            state
                .reached
                .take()
                .map(super::AssertionFailure::Reached)
                .unwrap_or(super::AssertionFailure::False)
        });
        if let Some(message) = state.message {
            self.push_expr(
                index,
                message,
                state.span,
                FrameContinuation::AssertionMessage(Box::new(AssertionMessageState {
                    failure,
                    span: state.span,
                })),
            );
            Ok(())
        } else {
            self.finish_assertion_failure(index, failure, None, state.span)
        }
    }

    fn finish_assertion_failure(
        &mut self,
        index: usize,
        failure: super::AssertionFailure,
        context: Option<String>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let value = self.evaluator.indexed_assertion_failed(
            failure,
            context.as_deref(),
            span,
        )?;
        self.complete_call(index, StmtFlow::Propagate(value))
    }

    fn eval_typed_scalar_expr<'e>(
        &mut self,
        index: usize,
        instruction: u32,
        tag: FullTag,
        execution: &'e FullExecution<'_>,
        payload: FullPayload<'e>,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        enum FrameOperation {
            // The operator's span blames a failing operation.
            Binary(BinaryOp, u32, u32, Span), IntByteAt(usize, u32, Option<u32>, Span),
            BoolNot(u32),
        }

        let operation = match tag.kind() {
            InstructionKind::Int => match IntView::decode(execution, tag, payload)
                .map_err(|error| indexed_error(error, span))?
            {
                IntView::Int(_)
                | IntView::Slot(_)
                | IntView::StrByteLenSlot { .. }
                | IntView::StrCountLinesSlot { .. }
                | IntView::FieldSlot { .. }
                | IntView::ListIndexSlot { .. } => None,
                IntView::Binary { op, left, right, span: op_span } => {
                    Some(FrameOperation::Binary(op, left.raw(), right.raw(), op_span))
                }
                IntView::StrByteAtSlot {
                    slot,
                    index,
                    default,
                    span: value_span,
                } => Some(FrameOperation::IntByteAt(
                    slot,
                    index.raw(),
                    default.map(|id| id.raw()),
                    value_span,
                )),
            },
            InstructionKind::Bool => match BoolView::decode(execution, tag, payload)
                .map_err(|error| indexed_error(error, span))?
            {
                BoolView::Bool(_)
                | BoolView::Slot(_)
                | BoolView::StrPredicateSlot { .. }
                | BoolView::ContainsSlot { .. }
                | BoolView::StrContainsSlot { .. }
                | BoolView::TrimEmptySlot { .. }
                | BoolView::TrimStrPredicateSlot { .. }
                | BoolView::LiteralCompareSlot { .. } => None,
                BoolView::Not(value) => Some(FrameOperation::BoolNot(value.raw())),
                BoolView::And(left, right) | BoolView::Or(left, right) => {
                    let op = if tag == FullTag::BoolAnd {
                        BinaryOp::And
                    } else {
                        BinaryOp::Or
                    };
                    Some(FrameOperation::Binary(op, left.raw(), right.raw(), span))
                }
                BoolView::IntCompare { op, left, right } => {
                    Some(FrameOperation::Binary(op, left.raw(), right.raw(), span))
                }
            },
            InstructionKind::Expr | InstructionKind::Stmt => {
                return Err(frame_strategy_error(tag, span));
            }
        };

        match operation {
            Some(FrameOperation::Binary(op, left, right, op_span)) => {
                let continuation = if self.evaluator.coverage.is_some() && matches!(op, BinaryOp::And | BinaryOp::Or) {
                    self.coverage_bool_left(index, op, left, right, op_span, next)
                } else {
                    FrameContinuation::BinaryLeft { op, right, consume: None, span: op_span, next: self.evaluator.frame_scratch.take_continuation(next) }
                };
                self.push_expr(
                    index,
                    left,
                    span,
                    continuation,
                );
            }
            Some(FrameOperation::IntByteAt(slot, index_expr, default, value_span)) => {
                self.push_expr(
                    index,
                    index_expr,
                    span,
                    FrameContinuation::TypedIntByteAtIndex {
                        slot,
                        default,
                        span: value_span,
                        next: Box::new(next),
                    },
                );
            }
            Some(FrameOperation::BoolNot(value)) => {
                self.push_expr(
                    index,
                    value,
                    span,
                    FrameContinuation::TypedBoolNot {
                        span,
                        next: Box::new(next),
                    },
                );
            }
            None => {
                let value = {
                    let call = &mut self.calls[index];
                    if !call.execution.is_in_place(instruction) {
                        return Err(frame_strategy_error(tag, span));
                    }
                    if super::is_typed_int_tag(tag) {
                        match self.evaluator.eval_indexed_typed_int(
                            &call.execution,
                            instruction,
                            &mut call.slots,
                            span,
                        )? {
                            ControlFlow::Continue(value) => FrameValue::Value(LoweredValue::Int(value)),
                            ControlFlow::Break(value) => FrameValue::Break(value),
                        }
                    } else {
                        match self.evaluator.eval_indexed_typed_bool(
                            &call.execution,
                            instruction,
                            &mut call.slots,
                            span,
                        )? {
                            ControlFlow::Continue(value) => FrameValue::Value(LoweredValue::Bool(value)),
                            ControlFlow::Break(value) => FrameValue::Break(value),
                        }
                    }
                };
                match value {
                    FrameValue::Value(value) => self.push_value(index, FrameValue::Value(value), next),
                    FrameValue::Break(value) => self.complete_expression_escape(index, value)?,
                }
            }
        }
        Ok(())
    }

    fn continue_value(
        &mut self,
        index: usize,
        value: FrameValue,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        if matches!(&next, FrameContinuation::CleanupAction) {
            return self.continue_cleanup_action(index, value);
        }
        if let Some(flow) = self.evaluator.pending_value_block_flow.take() {
            if let Some(boundary) = self.cleanup_flow_boundary(index, &flow) {
                return self.schedule_cleanup_flow(index, boundary, flow);
            }
            return match flow {
                StmtFlow::Break(value) => self.break_loop(index, value, false),
                StmtFlow::Continue => self.continue_loop(index),
                flow => self.complete_call(index, flow),
            };
        }
        match next {
            FrameContinuation::Field(state) => { let FieldState { instruction, mode, name, span, next } = *state; match value {
                FrameValue::Value(base) => {
                    let base = match mode {
                        Some(crate::sema::wrapper_operation::WrapperMode::Optional) if matches!(base, LoweredValue::Null) => {
                            self.push_value(index, FrameValue::Value(LoweredValue::Null), *next);
                            return Ok(());
                        }
                        Some(crate::sema::wrapper_operation::WrapperMode::Result) => match self.evaluator.indexed_question_value(base, span)? {
                            Ok(base) => base,
                            Err(value) => {
                                let ControlFlow::Break(value) = self.evaluator.preserve_lexical_expression_flow::<()>(StmtFlow::Propagate(value)) else { unreachable!("propagation crosses an expression boundary") };
                                self.push_value(index, FrameValue::Break(value), *next);
                                return Ok(());
                            }
                        },
                        _ => base,
                    };
                    let execution = &self.calls[index].execution;
                    let value = self.evaluator.indexed_field_value(execution, base, name, span)?;
                    let value = if matches!(value, LoweredValue::Callable(_)) && self.calls[index].execution.program().has_invocation(instruction) {
                        let execution = &self.calls[index].execution;
                        super::materialize_indexed_callable(self.evaluator, execution, &self.calls[index].applications, instruction, value, span)?
                    } else { value };
                    self.push_value(index, FrameValue::Value(value), *next);
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            } },
            FrameContinuation::IndexBase {
                instruction,
                check,
                span,
                key_span,
                next,
            } => match value {
                FrameValue::Value(base) => self.push_expr(
                    index,
                    instruction,
                    span,
                    FrameContinuation::IndexValue(Box::new(IndexValueState { base, check, span, key_span, next })),
                ),
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::IndexLiteral {
                mode,
                span,
                key_span,
                next,
            } => match value {
                FrameValue::Value(base) => {
                    match mode {
                        crate::runtime::eval::indexed::full::PreparedIndexLiteral::FromEnd(distance) => {
                            let value = super::lowered_index_from_end_value(base, distance, span)?;
                            self.push_value(index, FrameValue::Value(value), *next);
                        }
                        crate::runtime::eval::indexed::full::PreparedIndexLiteral::MapKey { key, check } => {
                            self.push_value(index, FrameValue::Value(LoweredValue::Int(key)), FrameContinuation::IndexValue(Box::new(IndexValueState { base, check, span, key_span, next })));
                        }
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::IndexValue(state) => { let IndexValueState { base, check, span, key_span, next } = *state; match value {
                FrameValue::Value(value) => {
                    if check == PreparedIndexKeyCheck::FatalUInt {
                        let value = super::fatal_uint_key(self.evaluator, value, key_span)?;
                        let value = super::lowered_index_value(base, value, span)?;
                        self.push_value(index, FrameValue::Value(value), *next);
                    } else if check == PreparedIndexKeyCheck::UInt && !crate::runtime::eval::type_view::value_matches_runtime_type(crate::runtime::eval::ValueView::Lowered(&value), &crate::sema::types::Type::UInt) {
                        let value = crate::runtime::eval::require::require_value(self.evaluator, value, &LoweredTypeCheck { ty: Arc::new(crate::sema::types::Type::UInt), name: Arc::from("UInt"), schema: None }, key_span);
                        let next = FrameContinuation::IndexValue(Box::new(IndexValueState { base, check: PreparedIndexKeyCheck::Ordinary, span, key_span, next }));
                        self.push_value(index, FrameValue::Value(value), FrameContinuation::Try { span: key_span, next: Box::new(next) });
                    } else {
                        let value = super::lowered_index_value(base, value, span)?;
                        self.push_value(index, FrameValue::Value(value), *next);
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            } },
            FrameContinuation::ModuleArguments(mut state) => match value {
                FrameValue::Value(value) => {
                    state.values.push(Some(value));
                    match self.next_module_argument(index, &mut state)? {
                        ModuleArgumentStep::Evaluate(argument) => {
                            self.push_expr(index, argument, state.span, FrameContinuation::ModuleArguments(state));
                        }
                        ModuleArgumentStep::Escaped => {}
                        ModuleArgumentStep::Ready => self.finish_module_arguments(index, *state)?,
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), state.next),
            },
            FrameContinuation::UtilsCacheResult(state) => { let UtilsCacheResultState { key, span, next } = *state; {
                let value = match value {
                    FrameValue::Value(value) => {
                        let result = self
                            .evaluator
                            .finish_lowered_utils_cache_frame(key, value, span);
                        self.evaluator.trace_lowered_utils_cache_result(span);
                        FrameValue::Value(result?)
                    }
                    FrameValue::Break(value) => {
                        self.evaluator.trace_lowered_utils_cache_result(span);
                        FrameValue::Break(value)
                    }
                };
                self.push_value(index, value, *next);
            } }
            FrameContinuation::GuardInput {
                target,
                else_param_slot,
                else_body,
                span,
                optional,
            } => match value {
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                // An optional guard reads its subject as it is: `null` is the
                // failure, with no error to bind, and anything else (a
                // `Result` included) is the value the target names.
                FrameValue::Value(LoweredValue::Null) if optional => {
                    self.calls[index]
                        .work
                        .push(FrameWork::GuardFailureEnd(span));
                    self.push_statement_block(index, else_body, span)?;
                }
                FrameValue::Value(value) if optional => {
                    self.declare_target(index, &target);
                    bind_lowered_comp_target(&target, value, &mut self.calls[index].slots, span)?;
                }
                FrameValue::Value(LoweredValue::ResultOk(value)) => {
                    self.declare_target(index, &target);
                    bind_lowered_comp_target(&target, *value, &mut self.calls[index].slots, span)?;
                }
                FrameValue::Value(LoweredValue::ResultErr(error)) => {
                    if let Some(slot) = else_param_slot {
                        self.calls[index].slots[slot] =
                            lowered_value_from_runtime_any(error.as_ref()).ok_or_else(|| {
                                RuntimeError::new(
                                    "type-error",
                                    format!(
                                        "guard error payload cannot be lowered from {}",
                                        error.type_name()
                                    ),
                                )
                                .with_span(span)
                            })?;
                    }
                    self.calls[index]
                        .work
                        .push(FrameWork::GuardFailureEnd(span));
                    self.calls[index]
                        .work
                        .push(FrameWork::ClearSlots(else_param_slot.into_iter().collect()));
                    self.push_statement_block(index, else_body, span)?;
                }
                FrameValue::Value(other) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("guard expected Result, found {}", other.type_name()),
                    )
                    .with_span(span));
                }
            },
            FrameContinuation::ParameterDefault(state) => { let ParameterDefaultState {
                slot,
                kind,
                check,
                span,
            } = *state; match value {
                FrameValue::Value(value) => {
                    validate_parameter_default(&value, kind, check.as_ref(), span)?;
                    self.calls[index].slots[slot] = value;
                    self.declare_slot(index, slot);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::Store(slot) => match value {
                FrameValue::Value(value) => {
                    self.calls[index].slots[slot] = value;
                    self.declare_slot(index, slot);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::StoreTarget { target, span } => match value {
                FrameValue::Value(value) => {
                    bind_lowered_comp_target(&target, value, &mut self.calls[index].slots, span)?
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::Assign(state) => { let AssignState {
                root_prefix,
                slot,
                op,
                singleton,
                check,
                span,
                transfers_resource,
            } = state; match value {
                FrameValue::Value(value) => {
                    let list_prefix = match &root_prefix {
                        Some(RootPrefix::List(items)) => Some(items),
                        _ => None,
                    };
                    self.check_context_assignment_with_list_prefix(index, slot, &value, list_prefix, span)?;
                    let owner_scope = self.calls[index].slot_scope(slot);
                    let transfers = transfers_resource && self.evaluator.may_own_below(owner_scope);
                    let incoming = (transfers && (op != AssignOp::Set || root_prefix.is_some()))
                        .then(|| value.clone());
                    let assignment = if let Some(check) = check.as_ref() {
                        debug_assert!(root_prefix.is_none());
                        SlotAssignment::Pending(checked_indexed_assignment(
                            &self.calls[index].slots[slot],
                            op,
                            value,
                            singleton,
                            check,
                            span,
                        )?)
                    } else if let Some(RootPrefix::List(prefix)) = root_prefix {
                        self.finish_list_append(index, slot, prefix, value)
                    } else if let Some(prefix) = root_prefix {
                        self.finish_root_insert(index, slot, prefix, value)?
                    } else {
                        self.apply_slot_assignment(index, slot, op, value, singleton, span)?
                    };
                    if transfers {
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value_unchecked(
                                incoming.as_ref().unwrap_or(match &assignment {
                                    SlotAssignment::Pending(value) => value,
                                    SlotAssignment::Published => &self.calls[index].slots[slot],
                                }),
                                owner_scope,
                            );
                    }
                    self.store_assignment(index, slot, assignment, span)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::AssignSelector(mut state) => match value {
                FrameValue::Value(value) => {
                    state
                        .selectors
                        .push(resolve_assign_index(value, state.span)?);
                    self.advance_assign_path(index, state)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::AssignPath(state) => match value {
                FrameValue::Value(value) => {
                    self.assign_slot_path_in_place(
                        index, state.slot, &state.selectors, state.op, value, state.singleton,
                        state.check.as_ref(), state.span, state.transfers_resource,
                    )?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::Return { transfers_resource, application } => {
                return match value {
                    FrameValue::Value(value) => self.complete_return(index, value, transfers_resource, application),
                    FrameValue::Break(value) => self.complete_call(index, StmtFlow::Propagate(value)),
                };
            }
            FrameContinuation::BlockValue { transfers_resource } => {
                return match value {
                    FrameValue::Value(value) => {
                        self.complete_expression_value(index, value, transfers_resource)
                    }
                    FrameValue::Break(value) => {
                        self.complete_call(index, StmtFlow::Propagate(value))
                    }
                };
            }
            FrameContinuation::PrintArgument(mut state) => match value {
                FrameValue::Value(value) => {
                    let start = state.line.len();
                    push_lowered_display(&mut state.line, &value, state.span)?;
                    if self.evaluator.trace_enabled {
                        state.argv.push(TraceArg::text(&state.line[start..]));
                    }
                    if !state.position.is_exhausted() {
                        state.line.push(' ');
                    }
                    self.step_print(index, state)?;
                }
                FrameValue::Break(value) => {
                    self.complete_call(index, StmtFlow::Return(value))?
                }
            },
            FrameContinuation::ContextScopeEntry {
                kind,
                body,
                span,
                next,
            } => match value {
                FrameValue::Value(value) => {
                    match self.evaluator.enter_indexed_context_scope(kind, value, span) {
                        Ok(restore) => {
                            self.calls[index].work.push(FrameWork::ExpressionBoundary(Box::new(WorkExpressionBoundaryState {
                                policy: ExpressionBoundaryPolicy::Scope(restore),
                                next: *next,
                            })));
                            self.push_statement_block(index, body, span)?;
                        }
                        Err(error) => self.push_value(
                            index,
                            FrameValue::Value(lowered_result_err_value(error)),
                            *next,
                        ),
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ErrorContextEntry { body, span, next } => match value {
                FrameValue::Value(value) => {
                    let description =
                        super::lowered_str_arg_owned(Some(value), "", "ctx description", span)?;
                    let context = crate::runtime::value::ErrorContext {
                        kind: "ctx".to_string(),
                        message: Some(description),
                        span: Some(span),
                    };
                    self.open_context_boundaries += 1;
                    self.calls[index].work.push(FrameWork::ExpressionBoundary(Box::new(WorkExpressionBoundaryState {
                        policy: ExpressionBoundaryPolicy::Context(context),
                        next: *next,
                    })));
                    self.push_statement_block(index, body, span)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::Discard(span) => match value {
                FrameValue::Value(value @ LoweredValue::ResultErr(_)) => {
                    let value = self
                        .evaluator
                        .lowered_question_propagation_value(value, span)?;
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                FrameValue::Value(_) => {}
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::BinaryLeft {
                op,
                right,
                consume,
                span,
                next,
            } => match value {
                FrameValue::Value(left) if op == BinaryOp::And || op == BinaryOp::Or => {
                    let left = lowered_condition_bool(left, span)?;
                    if (op == BinaryOp::And && !left) || (op == BinaryOp::Or && left) {
                        let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                        self.push_value(index, FrameValue::Value(LoweredValue::Bool(left)), next);
                    } else {
                        self.push_expr(
                            index,
                            right,
                            span,
                            FrameContinuation::BoolBinaryRight { next, span },
                        );
                    }
                }
                FrameValue::Value(left) => {
                    if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
                        let execution = self.calls[index].execution.thread_local();
                        let slots = &mut self.calls[index].slots;
                        if let Some(found) = super::Evaluator::constant_list_contains(
                            &execution, right, slots, &left, span,
                        )? {
                            let value = LoweredValue::Bool(found == (op == BinaryOp::In));
                            let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                            self.push_value(index, FrameValue::Value(value), next);
                            return Ok(());
                        }
                    }
                    self.push_expr(
                        index,
                        right,
                        span,
                        FrameContinuation::BinaryRight(BinaryRightState {
                            op,
                            left,
                            consume,
                            span,
                            next,
                        }),
                    );
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::BinaryRight(state) => { let BinaryRightState {
                op,
                left,
                consume,
                span,
                mut next,
            } = state; match value {
                FrameValue::Value(right) => {
                    let left = take_consumed_list_operand(self.evaluator, assignment_root_prefix(&mut next), &mut self.calls[index].slots, consume, left, &right);
                    let value = lowered_binary_value(op, left, right, span)?;
                    let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                    self.push_value(index, FrameValue::Value(value), next);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::BoolBinaryRight { next, span } => match value {
                FrameValue::Value(value) => {
                    let value = lowered_condition_bool(value, span)?;
                    let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                    self.push_value(index, FrameValue::Value(LoweredValue::Bool(value)), next);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::CoverageBoolLeft(state) => { let CoverageBoolLeftState { op, left_span, right, right_span, span, next } = *state; match value {
                FrameValue::Value(value) => {
                    let value = lowered_condition_bool(value, span)?;
                    if let Some(source_span) = left_span { self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "bool", value); }
                    if (op == BinaryOp::And && !value) || (op == BinaryOp::Or && value) {
                        self.push_value(index, FrameValue::Value(LoweredValue::Bool(value)), *next);
                    } else {
                        self.push_expr(index, right, span, FrameContinuation::CoverageBoolRight { operand_span: right_span, span, next });
                    }
                }
                FrameValue::Break(value) => return self.complete_call(index, StmtFlow::Propagate(value)),
            } },
            FrameContinuation::CoverageBoolRight { operand_span, span, next } => match value {
                FrameValue::Value(value) => {
                    let value = lowered_condition_bool(value, span)?;
                    if let Some(source_span) = operand_span { self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "bool", value); }
                    self.push_value(index, FrameValue::Value(LoweredValue::Bool(value)), *next);
                }
                FrameValue::Break(value) => return self.complete_call(index, StmtFlow::Propagate(value)),
            },
            FrameContinuation::ApplyOperands(state) => { let ApplyOperandsState {
                instruction,
                tag,
                position,
                tag_position,
                error_field_position,
                mut values,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    match (tag, position) {
                        (FullTag::ExprRange, 0) => {
                            super::indexed_range_bound(&value, "start", span)?;
                        }
                        (FullTag::ExprRange, 1) => {
                            super::indexed_range_bound(&value, "end", span)?;
                        }
                        (FullTag::ExprStrByteAt, 1) => {
                            super::indexed_byte_at_index(&value, span)?;
                        }
                        _ => {}
                    }
                    let (operand, child) = {
                        let execution = &self.calls[index].execution;
                        let (decoded_tag, payload) =
                            indexed_value(execution.instruction_id(instruction), span)?;
                        let mut view = super::ExprView::decode(execution, decoded_tag, payload)
                            .map_err(|error| indexed_error(error, span))?;
                        let current = super::indexed_frame_apply_child(
                            tag,
                            &mut view,
                            position,
                            tag_position,
                            error_field_position,
                            span,
                        )?
                        .expect("scheduled frame apply child remains in its expression");
                        let operand = current.operand;
                        let child = super::indexed_frame_apply_child(
                            tag,
                            &mut view,
                            position + 1,
                            current.next_tag_position,
                            current.next_error_field_position,
                            span,
                        )?;
                        (operand, child)
                    };
                    values.push(super::indexed_frame_apply_operand(value, operand, span)?);
                    if let Some(child) = child {
                        self.push_expr(
                            index,
                            child.id,
                            child.span,
                            FrameContinuation::ApplyOperands(Box::new(ApplyOperandsState {
                                instruction,
                                tag,
                                position: position + 1,
                                tag_position: child.tag_position,
                                error_field_position: child.error_field_position,
                                values,
                                span: child.span,
                                next,
                            })),
                        );
                    } else {
                        let evaluator = &mut self.evaluator;
                        let execution = &self.calls[index].execution;
                        let value = super::indexed_frame_apply_value(
                            evaluator,
                            execution,
                            &self.calls[index].applications,
                            instruction,
                            values,
                            span,
                        )?;
                        self.push_value(index, FrameValue::Value(value), *next);
                    }
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            } },
            FrameContinuation::ProcessRun { state, next } => match value {
                FrameValue::Value(value) => {
                    self.continue_process_run(index, state, value, *next)?;
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            },
            FrameContinuation::SpawnCommand { span, next } => match value {
                FrameValue::Value(LoweredValue::Command(plan)) => {
                    let options = super::SpawnOptions {
                        detach: plan.detach,
                        new_session: plan.new_session,
                        ignore_hup: plan.ignore_hup,
                        same_group: plan.same_group,
                    };
                    let invocation = self
                        .evaluator
                        .invocation_from_command_plan(&plan, span)?;
                    let flow = self
                        .evaluator
                        .eval_lowered_spawn_invocation(invocation, options, span)?;
                    self.push_process_flow(index, flow, span, *next)?;
                }
                FrameValue::Value(value) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("spawn expected Command, found {}", value.type_name()),
                    )
                    .with_span(span));
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            },
            FrameContinuation::Wait { span, next } => match value {
                FrameValue::Value(target) => {
                    let target = target.into_value();
                    let value = match target {
                        Value::ProcessHandle(handle) => {
                            self.evaluator.wait_one_process_handle(*handle, span)?
                        }
                        Value::List(items) => {
                            self.evaluator.wait_process_handle_list(items, span)?
                        }
                        value => super::process_handle::process_handle_error(
                            super::RunError::new(
                                "unknown",
                                format!(
                                    "wait expected ProcessHandle or List[ProcessHandle], found {}",
                                    value.type_name()
                                ),
                            )
                            .with_span(span),
                        ),
                    };
                    let value = lowered_value_from_runtime_any(&value).ok_or_else(|| {
                        RuntimeError::new(
                            "type-error",
                            format!("wait produced unsupported {}", value.type_name()),
                        )
                        .with_span(span)
                    })?;
                    self.push_value(index, FrameValue::Value(value), *next);
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            },
            FrameContinuation::StatementRun {
                propagate_result,
                call_span,
            } => match value {
                FrameValue::Value(value) if !propagate_result => {
                    let _ = value;
                }
                FrameValue::Value(value) => match value {
                    value @ LoweredValue::ResultOk(_) => {
                        let _ = value;
                    }
                    value @ LoweredValue::ResultErr(_) => {
                        let span = match &value {
                            LoweredValue::ResultErr(error) => match error.as_ref() {
                                Value::RunError(error) => error.span,
                                Value::Error(error) => error.span,
                                _ => None,
                            },
                            _ => None,
                        }
                        .unwrap_or(call_span);
                        let value = self
                            .evaluator
                            .lowered_question_propagation_value(value, span)?;
                        self.complete_call(index, StmtFlow::Propagate(value))?;
                    }
                    other => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("`?` expected Result, found {}", other.type_name()),
                        )
                        .with_span(call_span));
                    }
                },
                FrameValue::Break(value) => {
                    self.complete_call(index, StmtFlow::Propagate(value))?;
                }
            },
            FrameContinuation::TypedBoolNot { span, next } => match value {
                FrameValue::Value(value) => self.push_value(
                    index,
                    FrameValue::Value(LoweredValue::Bool(!lowered_condition_bool(value, span)?)),
                    *next,
                ),
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::TypedIntByteAtIndex {
                slot,
                default,
                span,
                next,
            } => match value {
                FrameValue::Value(LoweredValue::Int(index_value)) => {
                    let value = super::lowered_str_byte_at_value(
                        &self.calls[index].slots[slot],
                        index_value,
                        -1,
                        span,
                    )?;
                    if value == -1 {
                        if let Some(default) = default {
                            self.push_expr(
                                index,
                                default,
                                span,
                                FrameContinuation::TypedIntByteAtFallback { span, next },
                            );
                        } else {
                            self.push_value(
                                index,
                                FrameValue::Value(LoweredValue::Int(-1)),
                                *next,
                            );
                        }
                    } else {
                        self.push_value(
                            index,
                            FrameValue::Value(LoweredValue::Int(value)),
                            *next,
                        );
                    }
                }
                FrameValue::Value(_) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        "lowered expression expected Int",
                    )
                    .with_span(span));
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            },
            FrameContinuation::TypedIntByteAtFallback { span, next } => match value {
                FrameValue::Value(LoweredValue::Int(value)) => self.push_value(
                    index,
                    FrameValue::Value(LoweredValue::Int(value)),
                    *next,
                ),
                FrameValue::Value(_) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        "lowered expression expected Int",
                    )
                    .with_span(span));
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::AssertionValue(mut state) => match value {
                FrameValue::Value(LoweredValue::Bool(passed)) => {
                    state.passed = passed;
                    state.reached = None;
                    state.failure = None;
                    self.calls[index].work.push(FrameWork::Assertion(state));
                }
                FrameValue::Value(_) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        "assert condition requires Bool",
                    )
                    .with_span(state.span));
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::AssertionComparisonLeft {
                state,
                instruction,
                op,
                right,
                span,
            } => match value {
                FrameValue::Value(left) => self.push_expr(
                    index,
                    right,
                    span,
                    FrameContinuation::AssertionComparisonRight(Box::new(AssertionComparisonRightState {
                        state,
                        instruction,
                        op,
                        left,
                        span,
                    })),
                ),
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::AssertionComparisonRight(state) => { let AssertionComparisonRightState {
                mut state,
                instruction,
                op,
                left,
                span,
            } = *state; match value {
                FrameValue::Value(right) => {
                    let passed = crate::runtime::eval::lowered_ops::lowered_assertion_comparison(
                        op, &left, &right, span,
                    )?;
                    state.passed = passed;
                    state.reached = None;
                    state.failure = if !passed && instruction == state.condition {
                        Some(super::AssertionFailure::Operands(left, right))
                    } else if passed {
                        None
                    } else {
                        state.reached = Some(super::values::comparison_failure_text(
                            op, &left, &right, span,
                        ));
                        None
                    };
                    self.calls[index].work.push(FrameWork::Assertion(state));
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::AssertionMessage(state) => { let AssertionMessageState { failure, span } = *state; match value {
                FrameValue::Value(LoweredValue::Str(text)) => self.finish_assertion_failure(
                    index,
                    failure,
                    Some(super::values::bounded_assertion_text(&text, 1024)),
                    span,
                )?,
                FrameValue::Value(LoweredValue::StrView(text)) => self.finish_assertion_failure(
                    index,
                    failure,
                    Some(super::values::bounded_assertion_text(text.as_str(), 1024)),
                    span,
                )?,
                FrameValue::Value(_) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        "assert message requires Str",
                    )
                    .with_span(span));
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::IfExpr(state) => { let IfExprState {
                instruction,
                position,
                current_body,
                else_value,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    if lowered_condition_bool(value, span)? {
                        if self.evaluator.coverage.is_some() {
                            self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, current_body, span)?;
                        }
                        self.push_expr(index, current_body, span, *next);
                    } else {
                        self.if_expr_condition_step(
                            index,
                            instruction,
                            position,
                            else_value,
                            span,
                            next,
                        )?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::StatementIf(state) => { let StatementIfState {
                instruction,
                position,
                body,
                else_body,
                span,
            } = *state; match value {
                FrameValue::Value(value) => {
                    if lowered_condition_bool(value, span)? {
                        if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, Some(body), span)?; }
                        self.push_statement_block(index, body, span)?;
                    } else {
                        let (branch, position) = statement_if_branch(
                            &self.calls[index].execution,
                            instruction,
                            position,
                            span,
                        )?;
                        if let Some((condition, body)) = branch {
                            self.push_expr(
                                index,
                                condition,
                                span,
                                FrameContinuation::StatementIf(Box::new(StatementIfState {
                                    instruction,
                                    position,
                                    body,
                                    else_body,
                                    span,
                                })),
                            );
                        } else {
                            if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, else_body, span)?; }
                            if let Some(body) = else_body {
                                self.push_statement_block(index, body, span)?;
                            }
                        }
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::PatternIf(state) => { let PatternIfState {
                instruction,
                position,
                body,
                else_body,
                span,
            } = *state; match value {
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                FrameValue::Value(value) => {
                    if lowered_condition_bool(value, span)? {
                        if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, Some(body), span)?; }
                        self.push_statement_block(index, body, span)?;
                    } else {
                        self.close_pattern_scope(index)?;
                        self.start_pattern_branch(
                            index,
                            instruction,
                            position,
                            else_body,
                            span,
                        )?;
                    }
                }
            } },
            FrameContinuation::ExprPatternIf(state) => { let ExprPatternIfState {
                instruction,
                position,
                span,
                next,
                step,
            } = *state; match value {
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                FrameValue::Value(value) => match step {
                    ExprPatternIfStep::Condition => {
                        if lowered_condition_bool(value, span)? {
                            let (body, _) = self.expr_pattern_if_branch_step(
                                index,
                                instruction,
                                position,
                                span,
                            )?;
                            self.push_expr(
                                index,
                                body,
                                span,
                                FrameContinuation::ExprPatternIf(Box::new(ExprPatternIfState {
                                    instruction,
                                    position,
                                    span,
                                    next,
                                    step: ExprPatternIfStep::ExpressionValue,
                                })),
                            );
                        } else {
                            self.close_pattern_scope(index)?;
                            let (_, position) = self.expr_pattern_if_branch_step(
                                index,
                                instruction,
                                position,
                                span,
                            )?;
                            self.start_expr_pattern_branch(
                                index,
                                instruction,
                                position,
                                span,
                                next,
                            )?;
                        }
                    }
                    ExprPatternIfStep::ExpressionValue => {
                        let parent_scope = self.evaluator.parent_owned_host_scope();
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value(&value, parent_scope);
                        self.close_pattern_scope(index)?;
                        self.push_value(index, FrameValue::Value(value), *next);
                    }
                },
            } },
            FrameContinuation::PatternWhile { body, span } => match value {
                FrameValue::Value(value) => {
                    let passed = lowered_condition_bool(value, span)?;
                    if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", passed); }
                    if passed {
                        self.push_statement_block(index, body, span)?;
                    } else {
                        self.close_pattern_scope(index)?;
                        let rearmed = self.calls[index].work.pop();
                        debug_assert!(matches!(rearmed, Some(FrameWork::PatternWhile { .. })));
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ForItems { target, body, span } => match value {
                FrameValue::Value(value @ LoweredValue::ResultErr(_)) => {
                    let Err(value) = self.evaluator.indexed_question_value(value, span)? else {
                        unreachable!("a Result error retains its propagation");
                    };
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                FrameValue::Value(value) => {
                    let value = match value {
                        LoweredValue::ResultOk(value) => published_map(*value),
                        value => published_map(value),
                    };
                    let value = match value {
                        LoweredValue::Stream(stream)
                            if stream.source.is_some() || stream.script().is_some() =>
                        {
                            let immediate = self.calls[index].execution.is_immediate_block(body);
                            self.calls[index].work.push(FrameWork::ForStream(WorkForStreamState {
                                target,
                                stream: *stream,
                                body,
                                span,
                                fast_pattern_eligible: true,
                                immediate,
                            }));
                            return Ok(());
                        }
                        value => value,
                    };
                    let value = match LoweredScalarCursor::try_new(value) {
                        Ok(cursor) => {
                            self.calls[index].work.push(FrameWork::ForScalars {
                                target,
                                cursor,
                                body,
                                span,
                            });
                            return Ok(());
                        }
                        Err(value) => value,
                    };
                    if let LoweredValue::Map(entries) = value {
                        self.calls[index].work.push(FrameWork::ForMap {
                            target,
                            cursor: LoweredMapCursor::new(entries),
                            body,
                            span,
                        });
                        return Ok(());
                    }
                    let items = self.evaluator.lowered_list_iteration_items(
                        value,
                        span,
                        "lowered for expected List",
                    )?;
                    self.calls[index].work.push(FrameWork::ForItems {
                        target,
                        items,
                        index: 0,
                        body,
                        span,
                    });
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ForPipelineInput {
                binding,
                body,
                span,
                stages,
            } => match value {
                FrameValue::Value(input) => {
                    let pipeline = IndexedSerialPipeline::new_frame(
                        input,
                        *stages,
                        span,
                    )?;
                    match pipeline {
                        ControlFlow::Continue(pipeline) => {
                            self.pipeline_frame_bound = self.pipeline_frame_bound.max(index + 1);
                            self.calls[index].work.push(FrameWork::ForPipeline {
                                binding,
                                pipeline: Box::new(pipeline),
                                body,
                                span,
                            });
                        }
                        ControlFlow::Break(value) => {
                            return self.complete_expression_escape(index, value);
                        }
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::StageValueInput { span, stages, next } => match value {
                FrameValue::Value(input) => {
                    let pipeline = IndexedStageEngine::new_frame(
                        input, *stages, span,
                    )?;
                    self.pipeline_frame_bound = self.pipeline_frame_bound.max(index + 1);
                    self.calls[index].work.push(FrameWork::StageValue(Box::new(WorkStageValueState {
                        pipeline: Box::new(pipeline),
                        span,
                        next: *next,
                    })));
                }
                FrameValue::Break(value) => {
                    self.push_value(index, FrameValue::Break(value), *next);
                }
            },
            FrameContinuation::ForWorkListInput(setup) => match value {
                FrameValue::Value(LoweredValue::Stream(queue)) if queue.is_queue() => {
                    match setup.jobs {
                        Some(jobs) => {
                            let span = setup.pipeline_span;
                            self.push_expr(
                                index,
                                jobs,
                                span,
                                FrameContinuation::ForWorkListJobs { setup, queue },
                            );
                        }
                        None => self.start_work_list(index, *setup, *queue, None)?,
                    }
                }
                FrameValue::Value(input) => {
                    let WorkListSetup { target, body, span, iter, pipeline_span, stages, .. } = *setup;
                    let next = self.expr_wrappers(index, iter, span)?.wrap(
                        iter,
                        span,
                        FrameContinuation::ForItems { target, body, span },
                    );
                    let pipeline = IndexedStageEngine::new_frame(input, stages, pipeline_span)?;
                    self.pipeline_frame_bound = self.pipeline_frame_bound.max(index + 1);
                    self.calls[index].work.push(FrameWork::StageValue(Box::new(WorkStageValueState {
                        pipeline: Box::new(pipeline),
                        span: pipeline_span,
                        next,
                    })));
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ForWorkListJobs { setup, queue } => match value {
                FrameValue::Value(jobs) => {
                    self.start_work_list(index, *setup, *queue, Some(jobs))?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::StageResult => {
                let result = match value {
                    FrameValue::Value(value) => ControlFlow::Continue(value),
                    FrameValue::Break(value) => ControlFlow::Break(value),
                };
                self.resume_stage_result(index, result);
            }
            FrameContinuation::ForStrLines { slot, body, span } => match value {
                FrameValue::Value(value) => {
                    let start = if let Some((_, start, _)) = lowered_str_parts(&value) {
                        start
                    } else if let Some((_, start, _)) = lowered_bytes_parts(&value) {
                        start
                    } else {
                        return Err(RuntimeError::new(
                            "type-error",
                            "lowered for lines expected Str or Bytes",
                        )
                        .with_span(span));
                    };
                    self.calls[index].work.push(FrameWork::ForStrLines {
                        slot,
                        text: value,
                        cursor: start,
                        line_count: 0,
                        body,
                        span,
                    });
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::While {
                condition,
                body,
                span,
            } => match value {
                FrameValue::Value(value) => {
                    let passed = lowered_condition_bool(value, span)?;
                    if self.evaluator.coverage.is_some()
                        && let Some(source_span) = self.calls[index].execution.statement_span(condition)
                    {
                        self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "loop", passed);
                    }
                    if passed {
                        self.calls[index].work.push(FrameWork::While {
                            condition,
                            body,
                            span,
                        });
                        self.push_statement_block(index, body, span)?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::MatchValue {
                instruction,
                position,
                span,
            } => match value {
                FrameValue::Value(value) => {
                    self.select_match_arm(index, instruction, position, value, span)?
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::StatementStrTagMatch { instruction, span } => match value {
                FrameValue::Value(value) => {
                    let (actual_tag, payload) = indexed_value(
                        self.calls[index].execution.instruction_id(instruction),
                        span,
                    )?;
                    let view = StmtView::decode(&self.calls[index].execution, actual_tag, payload)
                        .map_err(|error| indexed_error(error, span))?;
                    let key = if actual_tag == FullTag::StmtStrMatch {
                        lowered_str_key(&value)
                    } else {
                        lowered_tag_key(&value)
                    };
                    let body = indexed_str_tag_statement_match_arm(view, key, span)?;
                    if self.evaluator.coverage.is_some() { self.cover_statement_match(index, instruction, body, span)?; }
                    self.push_statement_block(index, body, span)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::MatchGuard(state) => { let MatchGuardState {
                instruction,
                position,
                body,
                value: match_value,
                span,
            } = *state; match value {
                FrameValue::Value(value) => {
                    if lowered_condition_bool(value, span)? {
                        if self.evaluator.coverage.is_some() { self.cover_statement_match(index, instruction, body, span)?; }
                        self.push_statement_block(index, body, span)?;
                    } else {
                        self.select_match_arm(
                            index,
                            instruction,
                            position,
                            match_value,
                            span,
                        )?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::MatchExprValue(state) => { let MatchExprValueState {
                instruction,
                arms,
                next,
                span,
            } = *state; match value {
                FrameValue::Value(value) => {
                    // A `match` on an `Err` handles it: whatever an arm
                    // produces, even an equal error, is not the failure the
                    // subject's traceback describes.
                    if matches!(value, LoweredValue::ResultErr(_)) {
                        self.evaluator.pending_traceback = None;
                    }
                    let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                    self.select_expr_match_arm(index, instruction, arms, value, span, next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::StrTagMatch {
                instruction,
                span,
                next,
            } => match value {
                FrameValue::Value(value) => {
                    let (actual_tag, payload) = indexed_value(
                        self.calls[index].execution.instruction_id(instruction),
                        span,
                    )?;
                    let view = super::ExprView::decode(&self.calls[index].execution, actual_tag, payload)
                        .map_err(|error| indexed_error(error, span))?;
                    let key = if actual_tag == FullTag::ExprStrMatch {
                        lowered_str_key(&value)
                    } else {
                        lowered_tag_key(&value)
                    };
                    let arm = indexed_str_tag_match_arm(view, key, span)?;
                    if self.evaluator.coverage.is_some() {
                        self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, arm, span)?;
                    }
                    self.push_expr(index, arm, span, *next);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::MatchExprGuard(state) => { let MatchExprGuardState {
                instruction,
                arms,
                value: match_value,
                body,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    if matches!(value, LoweredValue::Bool(true)) {
                        if self.evaluator.coverage.is_some() {
                            self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, body, span)?;
                        }
                        self.push_expr(index, body, span, *next);
                    } else {
                        self.select_expr_match_arm(
                            index,
                            instruction,
                            arms,
                            match_value,
                            span,
                            *next,
                        )?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::BreakLoop { transfers_resource } => match value {
                FrameValue::Value(value) => {
                    return self.break_loop(index, Some(value), transfers_resource);
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::RetryDelay(mut state, next) => match value {
                FrameValue::Value(LoweredValue::Duration(delay)) => {
                    state.delay_values.push(delay);
                    self.eval_retry_delay(index, state, next)?;
                }
                FrameValue::Value(value) => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "retry delay expected Duration, found {}",
                            value.type_name()
                        ),
                    )
                    .with_span(state.span));
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::DynamicCallee(state) => { let DynamicCalleeState {
                instruction,
                position,
                capacity,
                typed_kind,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(callee) => {
                    if let Some(kind) = typed_kind {
                        super::indexed_typed_callee_kind(&callee, kind, span)?;
                    }
                    let mut values = self.evaluator.take_lowered_slots(0);
                    values.reserve(capacity);
                    self.push_dynamic_arguments(
                        index,
                        callee,
                        instruction,
                        position,
                        values,
                        None,
                        span,
                        *next,
                    )?
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::DynamicArguments(state) => { let DynamicArgumentsState {
                callee,
                instruction,
                position,
                mode,
                mut values,
                mut group_ends,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    append_call_argument(&mut values, mode.runtime_kind(), value, span)?;
                    if let Some(group_ends) = &mut group_ends {
                        group_ends.push(values.len());
                    }
                    self.push_dynamic_arguments(
                        index,
                        callee,
                        instruction,
                        position,
                        values,
                        group_ends,
                        span,
                        *next,
                    )?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::CallArguments(state) => { let CallArgumentsState {
                kind,
                instruction,
                ordinal,
                mut values,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    let execution = self.calls[index].execution.thread_local();
                    let call = execution.static_call(instruction).map_err(|error| indexed_error(error, span))?;
                    let splice = matches!(call.arguments[ordinal], StaticArgument::Expression { splice: true, .. });
                    append_call_argument(&mut values, u32::from(splice), value, span)?;
                    self.push_static_arguments(index, &execution, call, instruction, ordinal + 1, kind, values, *next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::WrapOk(next) => match value {
                FrameValue::Value(value) => self.push_value(
                    index,
                    FrameValue::Value(lowered_result_ok(value)),
                    *next,
                ),
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ProcCallResult(next) => match value {
                FrameValue::Value(value) => self.push_value(
                    index,
                    FrameValue::Value(super::proc_call_result(value)),
                    *next,
                ),
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::WrapErr { cause, span, next } => match value {
                FrameValue::Value(value) => {
                    let error = value.into_value();
                    if let Some(cause) = cause {
                        self.push_expr(
                            index,
                            cause,
                            span,
                            FrameContinuation::AttachErrCause(Box::new(AttachErrCauseState { error, span, next })),
                        );
                    } else {
                        self.push_value(
                            index,
                            FrameValue::Value(lowered_err_with_cause(error, None, span)?),
                            *next,
                        );
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::AttachErrCause(state) => { let AttachErrCauseState { error, span, next } = *state; match value {
                FrameValue::Value(cause) => self.push_value(
                    index,
                    FrameValue::Value(lowered_err_with_cause(error, Some(cause), span)?),
                    *next,
                ),
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::Try { span, next } => match value {
                FrameValue::Value(value) => {
                    if self.evaluator.coverage.is_some() { self.evaluator.coverage_try(self.calls[index].execution.sources(), span, &value); }
                    match self.evaluator.indexed_question_value(value, span)? {
                        Ok(value) => self.push_value(index, FrameValue::Value(value), *next),
                        Err(value) => {
                            let ControlFlow::Break(value) = self
                                .evaluator
                                .preserve_lexical_expression_flow::<()>(StmtFlow::Propagate(value))
                            else {
                                unreachable!("propagation crosses an expression boundary")
                            };
                            self.push_value(index, FrameValue::Break(value), *next);
                        }
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::SchemeCallable { instruction, span, next } => match value {
                FrameValue::Value(value) => {
                    let execution = self.calls[index].execution.thread_local();
                    let value = super::retain_indexed_scheme_callable(self.evaluator, &execution, instruction, value, span)?;
                    self.push_value(index, FrameValue::Value(value), *next);
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::StreamContract { contract, span, next } => match value {
                FrameValue::Value(mut value) => {
                    contract.attach(&mut value, span)?;
                    self.push_value(index, FrameValue::Value(value), *next);
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::CheckedValue(state) => { let CheckedValueState { instruction, span, next } = *state; match value {
                FrameValue::Value(value) => {
                    let execution = &self.calls[index].execution;
                    let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
                    let super::ExprView::CheckedValue { check, .. } = super::ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                    else {
                        unreachable!("checked-value tag has a checked-value view")
                    };
                    match super::finish_checked_value(self.evaluator, execution, &self.calls[index].applications, instruction, &check, value, span)? {
                        super::CheckedValueOutcome::Value(value) => self.push_value(index, FrameValue::Value(value), *next),
                        super::CheckedValueOutcome::Propagate(value) => self.push_value(index, FrameValue::Value(value), FrameContinuation::Try { span, next }),
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            } },
            FrameContinuation::CodecSchemaFormat(state) => { let CodecSchemaFormatState { op, input, check, span, next } = *state; match value {
                FrameValue::Value(format) => self.push_expr(index, input, span, FrameContinuation::CodecSchemaInput(Box::new(CodecSchemaInputState { op, format, check, span, next }))),
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            } },
            FrameContinuation::CodecSchemaInput(state) => { let CodecSchemaInputState { op, format, check, span, next } = *state; match value {
                FrameValue::Value(input) => {
                    let value = self.evaluator.eval_lowered_codec_schema(op, format, input, &check, span)?;
                    self.push_value(index, FrameValue::Value(value), *next);
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            } },
            FrameContinuation::Require(state) => { let RequireState { check, span, next } = state;
                let next = self.evaluator.frame_scratch.recycle_continuation(next, span);
                match value {
                FrameValue::Value(value) => {
                    use crate::runtime::eval::require::{check_prepared_requirement, require_value, wrap_requirement};
                    match check {
                        RequireCheck::Prepared(schema) => {
                            match check_prepared_requirement(self.evaluator, value, &schema, span) {
                                Ok(value) => self.push_requirement_success(index, value, next)?,
                                Err(error) => self.push_value(index, FrameValue::Value(wrap_requirement(Err(error))), next),
                            }
                        }
                        RequireCheck::Runtime(check) => self.push_value(index, FrameValue::Value(require_value(self.evaluator, value, &check, span)), next),
                    }
                }
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), next),
            } },
            FrameContinuation::MethodReceiver(state) => { let MethodReceiverState {
                instruction,
                position,
                name,
                span,
                consume,
                next,
                ..
            } = state; match value {
                FrameValue::Value(receiver) => {
                    self.push_method_arguments(
                        index,
                        instruction,
                        position,
                        name,
                        receiver,
                        consume,
                        MethodArgs::new(),
                        span,
                        *next,
                    )?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::MethodArg(state) => { let MethodArgState {
                instruction,
                position,
                receiver,
                span,
                tail,
            } = state; let MethodArgTail { name, consume, mut values, next } = *tail; match value {
                FrameValue::Value(value) => {
                    values.push(value);
                    self.push_method_arguments(
                        index,
                        instruction,
                        position,
                        name,
                        receiver,
                        consume,
                        values,
                        span,
                        next,
                    )?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::FmtValue {
                mut state,
                span,
                spec,
                next,
            } => match value {
                FrameValue::Value(value) => {
                    state.fmt.push_value(&value, span, spec.as_ref())?;
                    self.step_fmt(index, state, next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ResultFallback { right, mode, span, next } => match value {
                FrameValue::Value(value) => {
                    let selected = match mode {
                        crate::sema::wrapper_operation::WrapperMode::Optional => if matches!(value, LoweredValue::Null) { None } else { Some(value) },
                        crate::sema::wrapper_operation::WrapperMode::Result => lowered_fallback_value(value),
                    };
                    match selected {
                        Some(value) => self.push_value(index, FrameValue::Value(value), *next),
                        None => {
                            if mode == crate::sema::wrapper_operation::WrapperMode::Result { self.evaluator.pending_traceback = None; }
                            self.push_expr(index, right, span, *next)
                        }
                    }
                },
                FrameValue::Break(value) => self.push_value(index, FrameValue::Break(value), *next),
            },
            FrameContinuation::ListItems { mut state, next } => match value {
                FrameValue::Value(value) => {
                    state.values.append_held(value, state.splice, state.item_span)?;
                    self.step_list_literal(index, state, next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::MapLiteralItems { mut state, next } => match value {
                FrameValue::Value(value) => {
                    let mut entries = indexed_map_literal_view_at(
                        &self.calls[index].execution,
                        state.instruction,
                        state.span,
                    )?;
                    entries
                        .resume(state.position)
                        .map_err(|error| indexed_error(error, state.span))?;
                    let (_, value_instruction, entry_span) = entries
                        .next()
                        .transpose()
                        .map_err(|error| indexed_error(error, state.span))?
                        .ok_or_else(|| {
                            RuntimeError::new("indexed-ir", "map literal cursor ended early")
                                .with_span(state.span)
                        })?;
                    if state.reading_key {
                        state.key = Some(lowered_map_literal_key(&value, entry_span)?);
                        state.reading_key = false;
                        self.push_expr(
                            index,
                            value_instruction.raw(),
                            entry_span,
                            FrameContinuation::MapLiteralItems {
                                state,
                                next,
                            },
                        );
                    } else {
                        let position = entries.position();
                        append_lowered_map_literal(
                            &mut state.fields,
                            state.key.take(),
                            value,
                            entry_span,
                        )?;
                        state.position = position;
                        self.step_map_literal(
                            index,
                            state,
                            next,
                        )?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::RecordUpdateBase(state) => { let RecordUpdateBaseState {
                instruction,
                position,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(base) => {
                    if let Some((path, operand, field_span, position)) = record_update_at(
                        &self.calls[index].execution,
                        instruction,
                        position,
                        span,
                    )? {
                        self.push_expr(
                            index,
                            operand,
                            field_span,
                            FrameContinuation::RecordUpdateItems(Box::new(RecordUpdateItemsState {
                                instruction,
                                position,
                                path,
                                field_span,
                                base,
                                values: Vec::new(),
                                span,
                                next,
                            })),
                        );
                    } else {
                        self.push_value(index, FrameValue::Value(base), *next);
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::RecordUpdateItems(state) => { let RecordUpdateItemsState {
                instruction,
                position,
                path,
                field_span,
                base,
                mut values,
                span,
                next,
            } = *state; match value {
                FrameValue::Value(value) => {
                    values.push((path, value, field_span));
                    if let Some((path, operand, field_span, position)) = record_update_at(
                        &self.calls[index].execution,
                        instruction,
                        position,
                        span,
                    )? {
                        self.push_expr(
                            index,
                            operand,
                            field_span,
                            FrameContinuation::RecordUpdateItems(Box::new(RecordUpdateItemsState {
                                instruction,
                                position,
                                path,
                                field_span,
                                base,
                                values,
                                span,
                                next,
                            })),
                        );
                    } else {
                        self.push_value(
                            index,
                            FrameValue::Value(lowered_record_update_batch(base, values, span)?),
                            *next,
                        );
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::RecordItems { mut state, next } => match value {
                FrameValue::Value(value) => {
                    let mut entries = indexed_record_literal_view_at(
                        &self.calls[index].execution,
                        state.instruction,
                        state.span,
                    )?;
                    entries
                        .resume(state.position)
                        .map_err(|error| indexed_error(error, state.span))?;
                    let entry = entries
                        .next()
                        .transpose()
                        .map_err(|error| indexed_error(error, state.span))?
                        .ok_or_else(|| {
                            RuntimeError::new("indexed-ir", "record literal cursor ended early")
                                .with_span(state.span)
                        })?;
                    let position = entries.position();
                    super::append_indexed_record_entry(
                        entry,
                        &mut state.fields,
                        value,
                        entries.len(),
                        state.span,
                    )?;
                    state.position = position;
                    self.step_record_items(
                        index,
                        state,
                        next,
                    )?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ListCompIter(state) => { let ListCompIterState {
                mut state,
                active,
                next,
            } = *state; match value {
                FrameValue::Value(value @ LoweredValue::ResultErr(_)) => {
                    let Err(value) = self.evaluator.indexed_question_value(value, active.span)? else {
                        unreachable!("a Result error retains its propagation");
                    };
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
                FrameValue::Value(value) => {
                    let iterable = lowered_comp_iterable(value, active.span)?;
                    let iterable = match LoweredScalarCursor::try_new(iterable) {
                        Ok(cursor) => {
                            state
                                .iterators
                                .push(CompIterator::Scalars { cursor, active });
                            return self.step_list_comp(index, state, next);
                        }
                        Err(iterable) => iterable,
                    };
                    if let LoweredValue::Stream(stream) = iterable {
                        if stream.source.is_some() || stream.script().is_some() {
                            let stream_index = {
                                let mut streams = state
                                    .streams
                                    .lock()
                                    .expect("comprehension stream state poisoned");
                                let slot = streams
                                    .iter()
                                    .position(Option::is_none)
                                    .unwrap_or(streams.len());
                                if slot == streams.len() {
                                    streams.push(None);
                                }
                                streams[slot] = Some((*stream, active.span));
                                slot
                            };
                            state.iterators.push(CompIterator::Stream {
                                stream: stream_index,
                                active,
                            });
                        } else {
                            let items = self.evaluator.lowered_list_items(
                                LoweredValue::Stream(stream),
                                active.span,
                                "comprehension expected List or Stream",
                            )?;
                            state.iterators.push(CompIterator::Items {
                                items: LoweredListItems::Owned(items.into_iter()),
                                active,
                            });
                        }
                    } else if let LoweredValue::Map(entries) = iterable {
                        state.iterators.push(CompIterator::Map {
                            cursor: LoweredMapCursor::new(entries),
                            active,
                        });
                    } else {
                        let items = self.evaluator.lowered_list_iteration_items(
                            iterable,
                            active.span,
                            "comprehension expected List or Stream",
                        )?;
                        state.iterators.push(CompIterator::Items {
                            items,
                            active,
                        });
                    }
                    self.step_list_comp(index, state, next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            } },
            FrameContinuation::ListCompCondition { state, span, next } => match value {
                FrameValue::Value(value) => {
                    if lowered_condition_bool(value, span)? {
                        self.step_comp_qualifier(index, state, next)?;
                    } else {
                        self.step_list_comp(index, state, next)?;
                    }
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ListCompKey { state, next } => match value {
                FrameValue::Value(value) => {
                    let key = lowered_map_literal_key(&value, state.span)?;
                    self.push_expr(
                        index,
                        state.value,
                        state.span,
                        FrameContinuation::ListCompValue {
                            state,
                            key: Some(key),
                            next,
                        },
                    );
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::YieldDelegate {
                span,
                transfers_resource,
            } => match value {
                FrameValue::Value(value) => {
                    if transfers_resource {
                        let producer_scope = self.calls[index].scope_id;
                        let consumer_scope = self
                            .evaluator
                            .owned_scope_parents
                            .get(&producer_scope)
                            .copied()
                            .expect("checked producer scope has a consumer parent");
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value(
                                &value,
                                consumer_scope,
                            );
                    }
                    self.suspended = Some(ProducerSuspension::Delegated { value, span });
                    return Ok(());
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::Yield { transfers_resource } => match value {
                FrameValue::Value(value) => {
                    self.check_context_scope_value_escape(index, &value)?;
                    if transfers_resource {
                        let producer_scope = self.calls[index].scope_id;
                        let consumer_scope = self
                            .evaluator
                            .owned_scope_parents
                            .get(&producer_scope)
                            .copied()
                            .expect("checked producer scope has a consumer parent");
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value(
                                &value,
                                consumer_scope,
                            );
                    }
                    // The frame keeps everything after this statement on its
                    // work stack; the puller receives the value.
                    self.suspended = Some(ProducerSuspension::Yielded(value));
                    return Ok(());
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::ListCompValue {
                mut state,
                key,
                next,
            } => match value {
                FrameValue::Value(value) => {
                    let value = super::super::lowered_held_value(value);
                    if state.map {
                        state
                            .map_values
                            .insert(key.expect("map comprehension key was evaluated"), value);
                    } else {
                        state.values.push_held(value);
                    }
                    self.step_list_comp(index, state, next)?;
                }
                FrameValue::Break(value) => {
                    return self.complete_call(index, StmtFlow::Propagate(value));
                }
            },
            FrameContinuation::CleanupAction => {
                unreachable!("cleanup actions are consumed before ordinary continuations")
            }
        }
        Ok(())
    }

    /// Completes `return value` the way its frame continuation does,
    /// applying the return's wrapping and moving resources it carries out.
    #[inline(always)]
    fn complete_return(
        &mut self,
        index: usize,
        value: LoweredValue,
        transfers_resource: bool,
        application: Option<crate::runtime::eval::indexed::full::PreparedProcReturn>,
    ) -> Result<(), RuntimeError> {
        let value = match application {
            Some(crate::runtime::eval::indexed::full::PreparedProcReturn::Wrap) => LoweredValue::ResultOk(Box::new(value)),
            Some(crate::runtime::eval::indexed::full::PreparedProcReturn::Preserve) | None => value,
        };
        // `fail` lowers to a synthetic `return Err(...)`, which
        // has no source return-transfer fact. Keep resource
        // payloads alive across that checked-error boundary.
        let error_payload = matches!(&value, LoweredValue::ResultErr(_));
        if transfers_resource || error_payload {
            self.check_context_scope_value_escape(index, &value)?;
            let call_scope = self.calls[index].scope_id;
            // A frame that owns its scope closes it on exit, so
            // the payload moves to the caller's scope. A block
            // frame that borrows its scope leaves it open, and
            // that scope can be a worker's root with no
            // parent; the payload only has to outlive the
            // nested block scopes this return unwinds.
            let target_scope = if self.calls[index].owns_scope() {
                self.evaluator
                    .owned_scope_parents
                    .get(&call_scope)
                    .copied()
                    .expect("checked function scope has an ownership parent")
            } else {
                call_scope
            };
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(
                    &value,
                    target_scope,
                );
        }
        self.complete_call(index, StmtFlow::Return(value))
    }

    fn complete_expression_escape(
        &mut self,
        index: usize,
        value: LoweredValue,
    ) -> Result<(), RuntimeError> {
        match self
            .evaluator
            .pending_value_block_flow
            .take()
            .unwrap_or(StmtFlow::Propagate(value))
        {
            StmtFlow::Value(value) => self.complete_expression_value(index, value, false),
            StmtFlow::Break(value) => self.break_loop(index, value, false),
            StmtFlow::Continue => self.continue_loop(index),
            flow => self.complete_call(index, flow),
        }
    }

    fn check_par_map_assignment(evaluator: &Evaluator, execution: &FullExecution<'_>, slot: usize, span: Span) -> Result<(), RuntimeError> {
        if evaluator.par_map_depth() > 0
            && let Some(name) = execution.mutable_outer_slot_name(slot).map_err(|error| indexed_error(error, span))?
        {
            return Err(RuntimeError::new("par-map-captured-write",
                format!("a par-map callback cannot assign to captured binding `{name}`")).with_span(span));
        }
        Ok(())
    }

    fn check_context_assignment(
        &self,
        index: usize,
        slot: usize,
        value: &LoweredValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.check_context_assignment_with_list_prefix(index, slot, value, None, span)
    }

    /// A root append is staged as an unchanged prefix plus the incoming list.
    /// Check both pieces, as for the materialized list, before committing either.
    fn check_context_assignment_with_list_prefix(
        &self,
        index: usize,
        slot: usize,
        value: &LoweredValue,
        prefix: Option<&Arc<Vec<LoweredValue>>>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        Self::check_par_map_assignment(self.evaluator, &self.calls[index].execution, slot, span)?;
        if prefix.is_none() && matches!(
            value,
            LoweredValue::Int(_) | LoweredValue::Bool(_) | LoweredValue::Float(_) | LoweredValue::Str(_) | LoweredValue::StrView(_)
        ) {
            return Ok(());
        }
        if !self.slot_outlives_context_scope(index, slot) {
            return Ok(());
        }
        if Evaluator::context_scope_value_escapes(value)
            || prefix.is_some_and(|items| !crate::runtime::eval::shared_list_is_context_plain(items)
                && items.iter().any(Evaluator::context_scope_value_escapes))
        {
            return Err(context_assignment_escape(span));
        }
        Ok(())
    }

    fn slot_outlives_context_scope(&self, index: usize, slot: usize) -> bool {
        let call = &self.calls[index];
        let Some(boundary) = call.work.iter().rposition(FrameWork::is_context_scope) else {
            return false;
        };
        let owner = call.slot_scope(slot);
        !call.work[boundary + 1..].iter().any(|work| {
            matches!(work,
            FrameWork::Statements { scope_id: Some(scope), .. } if *scope == owner)
        })
    }

    /// Records a slot declared in the current scope.
    fn declare_slot(&mut self, index: usize, slot: usize) {
        let scope = self.evaluator.current_scope_id();
        let call = &mut self.calls[index];
        if slot >= call.slot_scopes.len() {
            let fill = call.slot_scope(slot);
            call.slot_scopes.resize(slot + 1, fill);
        }
        call.slot_scopes[slot] = scope;
    }

    fn declare_target(&mut self, index: usize, target: &LoweredCompTarget) {
        match target {
            LoweredCompTarget::Slot(slot) => self.declare_slot(index, *slot),
            LoweredCompTarget::Record { fields } => {
                for (_, target, _) in fields {
                    self.declare_target(index, target);
                }
            }
            LoweredCompTarget::Discard => {}
        }
    }

    fn complete_expression_value(
        &mut self,
        index: usize,
        value: LoweredValue,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        let Some(boundary) = self.calls[index]
            .work
            .iter()
            .rposition(|work| {
                matches!(
                    work,
                    FrameWork::ExpressionBoundary(_)
                )
            })
        else {
            if transfers_resource {
                self.evaluator
                    .transfer_owned_host_resources_in_lowered_value(
                        &value,
                        self.evaluator.parent_owned_host_scope(),
                    );
            }
            return self.complete_call(index, StmtFlow::Value(value));
        };
        if matches!(
            &self.calls[index].work[boundary],
            FrameWork::ExpressionBoundary(state) if matches!(state.policy, ExpressionBoundaryPolicy::Scope(_))
        ) && Evaluator::context_scope_value_escapes(&value)
        {
            return Err(RuntimeError::new(
                "context-scope-escape",
                "a live producer or host handle cannot escape a restored context",
            )
            .with_span(self.calls[index].call_span));
        }
        if transfers_resource {
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(
                    &value,
                    self.evaluator.parent_owned_host_scope(),
                );
        }
        self.schedule_discard(
            index,
            boundary + 1,
            false,
            DiscardResume::ExpressionValue {
                boundary,
                value,
            },
        );
        Ok(())
    }

    fn check_context_scope_value_escape(
        &mut self,
        index: usize,
        value: &LoweredValue,
    ) -> Result<(), RuntimeError> {
        if self.calls[index]
            .work
            .iter()
            .any(FrameWork::is_context_scope)
            && Evaluator::context_scope_value_escapes(value)
        {
            self.evaluator.pending_traceback = None;
            return Err(RuntimeError::new(
                "context-scope-escape",
                "a live producer or host handle cannot escape a restored context",
            )
            .with_span(self.calls[index].call_span));
        }
        Ok(())
    }

    fn complete_call(&mut self, index: usize, flow: StmtFlow) -> Result<(), RuntimeError> {
        // A failure that starts to propagate is a `within` checkpoint, as one
        // that starts to unwind is.
        if matches!(flow, StmtFlow::Propagate(_)) {
            if self.pending_error.is_none() {
                self.evaluator.rearm_swallowed_interruptions();
            }
            self.evaluator
                .check_within_deadline(self.calls[index].call_span)?;
        }
        // A leaf body has no work, boundary or defer to unwind; its caller
        // closes the frame.
        if let Some(leaf) = &mut self.leaf {
            debug_assert!(self.calls[index].work.is_empty() && self.calls[index].defers.is_empty());
            *leaf = Some(flow);
            return Ok(());
        }
        if let Some(boundary) = self.cleanup_flow_boundary(index, &flow) {
            return self.schedule_cleanup_flow(index, boundary, flow);
        }
        // A body that ran to its end, or returned with nothing left on its work
        // stack, has no boundaries, contexts, or block scopes to unwind.
        if self.calls[index].work.is_empty() && !matches!(flow, StmtFlow::Propagate(_)) {
            if self.calls[index].defers.is_empty() {
                return self.finish_call(index, flow);
            }
            self.check_statement_interruptions(self.calls[index].call_span)?;
            self.calls[index].work.push(FrameWork::Finish(flow));
            return Ok(());
        }
        // A successful pure or proc return may leave only the function's root
        // statement list beneath it. Retire those unused statements
        // synchronously; the normal finish path still transfers resources and
        // writes back captures.
        let can_finish_after_discarding_root_statements = matches!(
            &flow,
            StmtFlow::Value(_) | StmtFlow::Return(_)
        ) && matches!(
            self.calls[index].owner,
            FrameOwner::Function(_, CallableKind::Pure | CallableKind::Proc)
        ) && self.calls[index].defers.is_empty()
            && self.calls[index].block_scopes.is_empty()
            && !self.calls[index].work.is_empty()
            && self.calls[index].work.iter().all(|work| {
                matches!(
                    work,
                    FrameWork::Statements {
                        complete_call: true,
                        scope_id: None,
                        ..
                    }
                )
            });
        if can_finish_after_discarding_root_statements {
            while let Some(work) = self.calls[index].work.pop() {
                let FrameWork::Statements { .. } = work else {
                    unreachable!("synchronous pure return only retains root statements");
                };
            }
            return self.finish_call(index, flow);
        }
        if let StmtFlow::Propagate(value) = &flow
            && let Some(boundary) = self.capture_boundary(index)
        {
            if self.crosses_context_scope(index, boundary + 1)
                && Evaluator::context_scope_value_escapes(value)
            {
                self.evaluator.pending_traceback = None;
                return Err(RuntimeError::new(
                    "context-scope-escape",
                    "a live producer or host handle cannot escape a restored context",
                )
                .with_span(self.calls[index].call_span));
            }
            let survivor = self.boundary_survivor_scope(index, boundary);
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(value, survivor);
            let contexts = self.calls[index].work[boundary + 1..]
                .iter()
                .rev()
                .filter_map(|work| match work {
                    FrameWork::ExpressionBoundary(state) => match &state.policy { ExpressionBoundaryPolicy::Context(context) => Some(context.clone()), _ => None },
                    _ => None,
                })
                .collect::<Vec<_>>();
            self.schedule_discard(
                index,
                boundary + 1,
                true,
                DiscardResume::CapturedPropagation {
                    boundary,
                    flow,
                    contexts,
                },
            );
            return Ok(());
        }
        let contexts: Vec<_> = self.calls[index]
            .work
            .iter()
            .rev()
            .filter_map(|work| match work {
                FrameWork::ExpressionBoundary(state) => match &state.policy { ExpressionBoundaryPolicy::Context(context) => Some(context.clone()), _ => None },
                _ => None,
            })
            .collect();
        if let StmtFlow::Value(value)
        | StmtFlow::Return(value)
        | StmtFlow::Propagate(value)
        | StmtFlow::Break(Some(value)) = &flow
        {
            self.check_context_scope_value_escape(index, value)?;
        }
        if let StmtFlow::Propagate(value) = &flow {
            let function_scope = self.calls[index].scope_id;
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(value, function_scope);
        }
        // Lexical exits and checked failures retain resources from every
        // discarded block before cleanup runs in the registering scopes.
        let leaves_with_error = self.checked_flow_leaves_with_error(index, &flow)?;
        self.schedule_discard(
            index,
            0,
            leaves_with_error,
            DiscardResume::CompleteCall { flow, contexts },
        );
        Ok(())
    }

    fn with_caller_bindings(
        &mut self,
        index: usize,
        span: Span,
        action: impl FnOnce(&mut Evaluator) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let cancellation = action(self.evaluator);
        let action_traceback = if cancellation.is_err() {
            self.evaluator.pending_traceback.take()
        } else {
            None
        };
        let refresh = self.refresh_caller_bindings(index, span);
        let refresh_traceback = if refresh.is_err() {
            self.evaluator.pending_traceback.take()
        } else {
            None
        };
        let mut failure = CleanupFailures::default();
        for (result, traceback) in [
            (cancellation, action_traceback),
            (refresh, refresh_traceback),
        ] {
            if let Err(error) = result
                && let Some(secondary) = failure.record(error, traceback)
            {
                self.evaluator.report_cleanup_error(&secondary, span);
            }
        }
        if let Some((error, traceback)) = failure.take() {
            self.evaluator.pending_traceback = traceback;
            Err(error)
        } else {
            Ok(())
        }
    }

    fn cancel_stream_with_bindings(
        &mut self,
        index: usize,
        stream: &mut StreamValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.with_caller_bindings(index, span, |evaluator| evaluator.stream_cancel(stream, span))
    }

    fn cleanup_comp_streams(
        &mut self,
        index: usize,
        streams: CompStreams,
    ) -> Result<(), RuntimeError> {
        let mut failures = CleanupFailures::default();
        for stream in streams.lock().expect("comprehension stream state poisoned").iter_mut().rev() {
            if let Some((mut stream, span)) = stream.take() {
                let Err(error) = self.cancel_stream_with_bindings(index, &mut stream, span) else { continue; };
                let traceback = self.evaluator.pending_traceback.take();
                if let Some(secondary) = failures.record(error, traceback) {
                    self.evaluator.report_cleanup_error(&secondary, span);
                }
            }
        }
        if let Some((error, traceback)) = failures.take() {
            self.evaluator.pending_traceback = traceback;
            Err(error)
        } else {
            Ok(())
        }
    }

    fn step_comp_qualifier(
        &mut self,
        index: usize,
        mut state: Box<ListCompState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let mut qualifiers = indexed_comp_qualifiers_view_at(
            &self.calls[index].execution,
            state.instruction,
            state.span,
        )?;
        qualifiers
            .resume(state.position)
            .map_err(|error| indexed_error(error, state.span))?;
        let qualifier_position = qualifiers.position();
        let qualifier = qualifiers
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, state.span))?;
        state.position = qualifiers.position();
        match qualifier {
            Some(CompQualifierView::For { target: _, iter, span }) => {
                let active = CompIteratorState {
                    instruction: state.instruction,
                    target_position: qualifier_position,
                    span,
                    next_qualifier: state.position,
                };
                self.push_expr(
                    index,
                    iter.raw(),
                    span,
                    FrameContinuation::ListCompIter(Box::new(ListCompIterState {
                        state,
                        active,
                        next,
                    })),
                );
            }
            Some(CompQualifierView::If { condition, span }) => self.push_expr(
                index,
                condition.raw(),
                span,
                FrameContinuation::ListCompCondition { state, span, next },
            ),
            None => return self.push_list_comp_projection(index, state, next),
        }
        Ok(())
    }

    fn step_list_comp(
        &mut self,
        index: usize,
        mut state: Box<ListCompState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        while !state.iterators.is_empty() {
            state.pulls = state.pulls.wrapping_add(1);
            if state.pulls & 63 == 0 {
                self.evaluator.stage_checkpoint(state.span)?;
            }
            let item = match state.iterators.last_mut().expect("active comprehension iterator") {
                CompIterator::Items { items, .. } => items.next().map(LoweredCompItem::Value),
                CompIterator::Map { cursor, .. } => cursor.next().map(LoweredCompItem::MapEntry),
                CompIterator::Scalars { cursor, active } => {
                    self.evaluator.service_pending_signal(active.span)?;
                    self.evaluator.shutdown_abort(active.span)?;
                    cursor.next().map(LoweredCompItem::Value)
                }
                CompIterator::Stream { stream, active } => {
                    self.evaluator.service_pending_signal(active.span)?;
                    self.evaluator.shutdown_abort(active.span)?;
                    let consumer_span = active.span;
                    self.lend_caller_bindings(index);
                    let item = {
                        let mut streams = state
                            .streams
                            .lock()
                            .expect("comprehension stream state poisoned");
                        let (producer, span) = streams[*stream]
                            .as_mut()
                            .expect("active comprehension stream");
                        let program = std::ptr::from_ref(self.calls[index].execution.program()) as usize;
                        let item = StreamConsumerGuard::new(self.evaluator, program).stream_next(producer, *span);
                        let ended = matches!(&item, Ok(None));
                        let item = item.and_then(|item| {
                            item.map(|item| {
                                lowered_value_from_runtime_any(&item).ok_or_else(|| {
                                    RuntimeError::new(
                                        "type-error",
                                        "stream produced unsupported comprehension item",
                                    )
                                    .with_span(*span)
                                })
                            })
                            .transpose()
                        });
                        if ended {
                            streams[*stream] = None;
                        }
                        item
                    };
                    self.refresh_caller_bindings(index, consumer_span)?;
                    item?.map(LoweredCompItem::Value)
                }
            };
            if let Some(item) = item {
                let active = match state
                    .iterators
                    .last()
                    .expect("active comprehension iterator")
                {
                    CompIterator::Scalars { active, .. }
                    | CompIterator::Map { active, .. }
                    | CompIterator::Items { active, .. }
                    | CompIterator::Stream { active, .. } => active,
                };
                let call = &mut self.calls[index];
                let target = indexed_comp_target_view_at(
                    &call.execution,
                    active.instruction,
                    active.target_position,
                    active.span,
                )?;
                bind_indexed_comp_target(
                    target,
                    item,
                    &mut call.slots,
                    active.span,
                    indexed_error,
                )?;
                state.position = active.next_qualifier;
                return self.step_comp_qualifier(index, state, next);
            }
            state.iterators.pop();
        }
        // The comprehension's cleanup sits directly below its own work, so it
        // retires here instead of lingering under the consumer's
        // continuation, where it would break work-stack shapes that pattern
        // conditions and other consumers pop back to.
        let Some(FrameWork::CompCleanup(streams)) = self.calls[index].work.pop() else {
            unreachable!("finished comprehension owns its stream cleanup");
        };
        debug_assert!(Arc::ptr_eq(&streams, &state.streams));
        self.cleanup_comp_streams(index, streams)?;
        let value = if state.map {
            LoweredValue::Map(Arc::new(state.map_values))
        } else {
            state.values.finish()
        };
        self.push_value(index, FrameValue::Value(value), *next);
        Ok(())
    }

    fn push_list_comp_projection(
        &mut self,
        index: usize,
        state: Box<ListCompState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        if state.map {
            self.push_expr(
                index,
                state.key.expect("map comprehension key"),
                state.span,
                FrameContinuation::ListCompKey {
                    state,
                    next,
                },
            );
        } else {
            self.push_expr(
                index,
                state.value,
                state.span,
                FrameContinuation::ListCompValue {
                    state,
                    key: None,
                    next,
                },
            );
        }
        Ok(())
    }

    // Argument holes preserve omitted native defaults; present operands run once
    // in source order without retaining recursive evaluator frames across calls.
    fn next_module_argument(
        &mut self,
        index: usize,
        state: &mut ModuleArgumentsState,
    ) -> Result<ModuleArgumentStep, RuntimeError> {
        while let Some((argument, next_position)) = module_argument_at(
            &self.calls[index].execution,
            state.instruction,
            state.position,
            state.span,
        )? {
            state.position = next_position;
            let Some(argument) = argument else {
                state.values.push(None);
                continue;
            };
            match self.eval_inline_expr(index, argument, state.span, 4)? {
                InlineOperand::Value(value) => state.values.push(Some(value)),
                InlineOperand::Escaped => return Ok(ModuleArgumentStep::Escaped),
                InlineOperand::Pending => return Ok(ModuleArgumentStep::Evaluate(argument)),
            }
        }
        Ok(ModuleArgumentStep::Ready)
    }

    fn finish_module_arguments(
        &mut self,
        index: usize,
        state: ModuleArgumentsState,
    ) -> Result<(), RuntimeError> {
        let ModuleArgumentsState { op, call_plan, instruction, mut values, span, next, .. } = state;
        if super::super::is_bytes_with_op(op) {
            let handed_slot = self.handed_bytes_slot(index, instruction, span);
            let result = self.evaluator.observe_indexed_module_call(op, span, |_| {
                super::super::convert_values(op, &mut values, span).map(super::super::Converted::into_value)
            });
            if let Some(slot) = handed_slot
                && matches!(&result, Err(_) | Ok(LoweredValue::Null))
                && matches!(self.calls[index].slots.get(slot), Some(LoweredValue::Unit))
                && let Some(original) = values.first_mut().and_then(Option::take)
            {
                self.calls[index].slots[slot] = original;
            }
            let value = result?;
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        let values = super::super::NativeArgumentValues::new(values);
        if op == super::RuntimeOp::UtilsCache {
            return self.step_utils_cache(index, values, span, next);
        }
        let flow = self.evaluator.eval_indexed_module_call_values(op, values, span, call_plan.as_deref())?;
        self.push_value(
            index,
            match flow {
                ControlFlow::Continue(value) => FrameValue::Value(value),
                ControlFlow::Break(value) => FrameValue::Break(value),
            },
            next,
        );
        Ok(())
    }

    fn step_utils_cache(
        &mut self,
        index: usize,
        values: super::super::NativeArgumentValues,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        self.evaluator.trace_lowered_utils_cache_call(span);
        match self.step_utils_cache_after_trace(index, values, span, next) {
            Ok(Some((value, next))) => {
                self.evaluator.trace_lowered_utils_cache_result(span);
                self.push_value(index, FrameValue::Value(value), next);
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(error) => {
                self.evaluator.trace_lowered_utils_cache_result(span);
                Err(error)
            }
        }
    }

    fn step_utils_cache_after_trace(
        &mut self,
        index: usize,
        values: super::super::NativeArgumentValues,
        span: Span,
        next: FrameContinuation,
    ) -> Result<Option<(LoweredValue, FrameContinuation)>, RuntimeError> {
        let (callee, mut call_values, encoded) = super::super::module_utils::utils_cache_arguments(values, span)?;
        let resolved = self.resolve_callable_value(index, &callee, span)?;
        if matches!(&callee, LoweredValue::Callable(callable) if callable.instance().is_none_or(|instance| matches!(instance.state, crate::runtime::eval::PreparedCallableState::SchemeValue(_))))
            && resolved.program.program().function_requires_invocation(resolved.index).map_err(|error| indexed_error(error, span))?
        { return Err(RuntimeError::new("indexed-ir", "generic callable has no checked invocation instance").with_span(span)); }
        self.retain_cross_program_arguments(index, &resolved, &mut call_values, span)?;
        let arguments = self.bind_dynamic_arguments(&resolved, call_values, span)?;
        let program = resolved.program.dispatch_arc(self.evaluator.indexed_program.as_ref())
            .ok_or_else(|| RuntimeError::new("indexed-ir", "cache target lost its executable program owner").with_span(span))?;
        let key = super::super::module_utils::UtilsCacheKey::new(program, resolved.index, resolved.applications.clone(), encoded);
        if let Some(value) = self.evaluator.utils_cache.get(&key) {
            let result = Evaluator::lowered_utils_cache_value(value, span).map(|value| Some((value, next)));
            if let CallArguments::Slots(slots) = arguments { self.evaluator.recycle_lowered_slots(slots); }
            return result;
        }
        self.push_resolved_target(
            index,
            resolved,
            arguments,
            span,
            FrameContinuation::UtilsCacheResult(Box::new(UtilsCacheResultState {
                key,
                span,
                next: Box::new(next),
            })),
        )?;
        Ok(None)
    }

    fn push_method_result(
        &mut self,
        index: usize,
        receiver: LoweredValue,
        name: &str,
        values: MethodArgs,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let consumes_stream = name == "collect"
            && values.is_empty()
            && matches!(&receiver, LoweredValue::Stream(_));
        let result = if consumes_stream {
            self.lend_caller_bindings(index);
            let program = std::ptr::from_ref(self.calls[index].execution.program()) as usize;
            StreamConsumerGuard::new(self.evaluator, program).eval_indexed_method_dispatch(receiver, name, values, span)
        } else {
            self.evaluator.eval_indexed_method_dispatch(receiver, name, values, span)
        };
        if consumes_stream {
            self.refresh_caller_bindings(index, span)?;
        }
        let result = match result? {
            ControlFlow::Continue(value) => FrameValue::Value(value),
            ControlFlow::Break(value) => FrameValue::Break(value),
        };
        self.push_value(index, result, next);
        Ok(())
    }

    fn step_list_literal(
        &mut self,
        index: usize,
        mut state: Box<ListItemsState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let mut items = indexed_list_literal_view_at(
            &self.calls[index].execution,
            state.instruction,
            state.span,
        )?;
        items.resume(state.position, state.span)?;
        if let Some((operand, splice, item_span)) = items.next_operand(state.span)? {
            state.position = items.position();
            state.splice = splice;
            state.item_span = item_span;
            self.push_expr(
                index,
                operand,
                item_span,
                FrameContinuation::ListItems {
                    state,
                    next,
                },
            );
        } else {
            let ListItemsState { values, .. } = *state;
            self.push_value(index, FrameValue::Value(values.finish()), *next);
        }
        Ok(())
    }

    fn step_map_literal(
        &mut self,
        index: usize,
        mut state: Box<MapLiteralState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let mut entries = indexed_map_literal_view_at(
            &self.calls[index].execution,
            state.instruction,
            state.span,
        )?;
        entries
            .resume(state.position)
            .map_err(|error| indexed_error(error, state.span))?;
        let entry_position = entries.position();
        if let Some((key, value, entry_span)) = entries
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, state.span))?
        {
            let reading_key = key.is_some();
            let operand = key.unwrap_or(value);
            state.position = entry_position;
            state.key = None;
            state.reading_key = reading_key;
            self.push_expr(
                index,
                operand.raw(),
                entry_span,
                FrameContinuation::MapLiteralItems {
                    state,
                    next,
                },
            );
        } else {
            let MapLiteralState { fields, .. } = *state;
            self.push_value(
                index,
                FrameValue::Value(LoweredValue::Map(Arc::new(fields))),
                *next,
            );
        }
        Ok(())
    }

    fn step_record_items(
        &mut self,
        index: usize,
        mut state: Box<RecordItemsState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let mut entries = indexed_record_literal_view_at(
            &self.calls[index].execution,
            state.instruction,
            state.span,
        )?;
        entries
            .resume(state.position)
            .map_err(|error| indexed_error(error, state.span))?;
        let entry_position = entries.position();
        if let Some(entry) = entries
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, state.span))?
        {
            let operand = match &entry {
                RecordEntryView::Field(_, value) | RecordEntryView::Spread(value) => *value,
            };
            state.position = entry_position;
            self.push_expr(
                index,
                operand.raw(),
                state.span,
                FrameContinuation::RecordItems {
                    state,
                    next,
                },
            );
        } else {
            let RecordItemsState { fields, .. } = *state;
            self.push_value(
                index,
                FrameValue::Value(finish_record_field_buffer(fields)),
                *next,
            );
        }
        Ok(())
    }

    fn step_fmt(
        &mut self,
        index: usize,
        mut state: Box<FmtState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let mut parts = indexed_fmt_parts_view_at(
            &self.calls[index].execution,
            state.instruction,
            state.span,
        )?;
        parts
            .resume(state.position)
            .map_err(|error| indexed_error(error, state.span))?;
        while let Some(part) = parts.next() {
            let part = part.map_err(|error| indexed_error(error, state.span))?;
            state.position = parts.position();
            match part {
                FmtPartView::Text(text) => state.fmt.push_text(text.as_ref()),
                FmtPartView::Expr(instruction, span, spec) => {
                    self.push_expr(
                        index,
                        instruction.raw(),
                        span,
                        FrameContinuation::FmtValue {
                            state,
                            span,
                            spec,
                            next,
                        },
                    );
                    return Ok(());
                }
            }
        }
        self.push_value(index, FrameValue::Value(state.fmt.finish()?), *next);
        Ok(())
    }

    fn finish_deferred_call(&mut self, index: usize, flow: StmtFlow) -> Result<(), RuntimeError> {
        let defers = std::mem::take(&mut self.calls[index].defers);
        let leaves_with_error = self.checked_flow_leaves_with_error(index, &flow)?;
        if index == 0
            && let FrameOwner::Function(key, _) = self.calls[index].owner
            && self.evaluator.signal_state.run_outcome_call == Some(key)
        {
            if leaves_with_error {
                self.evaluator.decide_failure_cleanup();
            } else {
                self.evaluator.signal_state.outcome_decided = true;
            }
        }
        let released = match &flow {
            StmtFlow::Propagate(value) => {
                self.release_call_host_resources(index, Some(value))
            }
            _ => self.release_call_host_resources(index, None),
        };
        let cleanup_contexts = self.collect_cleanup_contexts();
        let group = CleanupGroup {
            next_defer: defers.len(),
            defers,
            leaves_with_error,
            failures: CleanupFailures::default(),
            primary_error: None,
            primary_traceback: self.evaluator.pending_traceback.take(),
            released: released.err(),
            cleanup_contexts,
            call_span: self.calls[index].call_span,
            resume: CleanupGroupResume::Call(flow),
        };
        self.calls[index]
            .work
            .push(FrameWork::CleanupGroup(Box::new(group)));
        Ok(())
    }

    fn finish_error_deferred_call(&mut self, index: usize) -> Result<(), RuntimeError> {
        let defers = std::mem::take(&mut self.calls[index].defers);
        let leaves_with_error = !self.unwinding_successful_exit();
        if index == 0
            && leaves_with_error
            && self.pending_error.as_ref().is_some_and(|error| error.abort.is_none())
            && let FrameOwner::Function(key, _) = self.calls[index].owner
            && self.evaluator.signal_state.run_outcome_call == Some(key)
        {
            self.evaluator.decide_failure_cleanup();
        }
        if let Some(error) = self.pending_error.as_ref()
            && error.abort.is_none()
            && error.propagated
            && self.calls[index].owns_scope()
            && self.calls[index].block_scopes.is_empty()
        {
            let parent = self.evaluator.parent_owned_host_scope();
            self.evaluator
                .transfer_owned_host_resources_in_runtime_error(
                    error,
                    parent,
                );
        }
        let released = self.release_call_host_resources(index, None);
        let cleanup_contexts = self.collect_cleanup_contexts();
        let primary_error = self
            .pending_error
            .take()
            .expect("error cleanup starts with a pending error");
        let primary_traceback = self.evaluator.pending_traceback.take();
        if defers.is_empty() {
            if let Err(error) = released {
                self.report_cleanup_error_with_contexts(
                    &error,
                    self.calls[index].call_span,
                    &cleanup_contexts,
                );
            }
            self.pending_error = Some(primary_error);
            self.evaluator.pending_traceback = primary_traceback;
            return self.finish_error_call(index, &cleanup_contexts);
        }
        let group = CleanupGroup {
            next_defer: defers.len(),
            defers,
            leaves_with_error,
            failures: CleanupFailures::default(),
            primary_error: Some(primary_error),
            primary_traceback,
            released: released.err(),
            cleanup_contexts,
            call_span: self.calls[index].call_span,
            resume: CleanupGroupResume::ErrorCall,
        };
        self.calls[index]
            .work
            .push(FrameWork::CleanupGroup(Box::new(group)));
        Ok(())
    }

    /// Releases what the call's own scope still owns before deferred actions
    /// run. A propagating error keeps its resource payload in the caller's
    /// scope; successful values have already crossed their checked sink.
    fn release_call_host_resources(
        &mut self,
        index: usize,
        leaving: Option<&LoweredValue>,
    ) -> Result<(), RuntimeError> {
        let call = &self.calls[index];
        if !call.owns_scope() || !call.block_scopes.is_empty() {
            return Ok(());
        }
        let scope_id = call.scope_id;
        if let Some(value) = leaving {
            let parent = self.evaluator.parent_owned_host_scope();
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(value, parent);
        }
        self.evaluator.release_owned_host_resources(scope_id)
    }

    fn collect_cleanup_contexts(&mut self) -> Vec<crate::runtime::value::ErrorContext> {
        let expected = self.open_context_boundaries;
        if expected == 0 {
            return self.evaluator.cleanup_error_contexts.clone();
        }
        let mut active = Vec::with_capacity(expected);
        'calls: for call in &self.calls {
            for work in &call.work {
                if let FrameWork::ExpressionBoundary(state) = work
                    && let ExpressionBoundaryPolicy::Context(context) = &state.policy
                {
                    active.push(context.clone());
                    if active.len() == expected {
                        break 'calls;
                    }
                }
            }
        }
        self.open_context_boundaries = active.len();
        let installed = &self.evaluator.cleanup_error_contexts;
        if active.starts_with(installed) {
            active
        } else {
            let mut contexts = installed.clone();
            contexts.extend(active);
            contexts
        }
    }

    fn report_cleanup_error_with_contexts(
        &mut self,
        error: &RuntimeError,
        fallback: Span,
        contexts: &[crate::runtime::value::ErrorContext],
    ) {
        let previous = std::mem::replace(
            &mut self.evaluator.cleanup_error_contexts,
            contexts.to_vec(),
        );
        self.evaluator.report_cleanup_error(error, fallback);
        self.evaluator.cleanup_error_contexts = previous;
    }

    fn restore_cleanup_action_guard(
        &mut self,
        guard: CleanupActionGuard,
    ) -> Vec<crate::runtime::value::ErrorContext> {
        self.evaluator.leave_cleanup_action(guard.shield);
        std::mem::replace(
            &mut self.evaluator.cleanup_error_contexts,
            guard.previous_cleanup_contexts,
        )
    }

    fn continue_cleanup_action(
        &mut self,
        index: usize,
        value: FrameValue,
    ) -> Result<(), RuntimeError> {
        let span = match self.calls[index].work.iter().rev().nth(1) {
            Some(FrameWork::CleanupGroup(group)) => group.call_span,
            _ => unreachable!("a cleanup action has a cleanup group below it"),
        };
        let value = match value {
            FrameValue::Value(value) => ControlFlow::Continue(value),
            FrameValue::Break(value) => ControlFlow::Break(value),
        };
        let pending = self.evaluator.pending_value_block_flow.take();
        self.evaluator
            .normalize_indexed_deferred_result(value, pending, span)?;

        let Some(FrameWork::CleanupBoundary(guard)) = self.calls[index].work.pop() else {
            unreachable!("successful cleanup action owns its boundary");
        };
        // A signal hook that failed during the action makes the script a failed
        // one from there, even if the action kept the error as a value (12.2).
        let hook_failed = !guard.hook_failed && self.evaluator.signal_state.hook_failed();
        let cleanup_contexts = self.restore_cleanup_action_guard(guard);
        let Some(FrameWork::CleanupGroup(group)) = self.calls[index].work.pop() else {
            unreachable!("successful cleanup action owns its group");
        };
        let mut group = group;
        group.leaves_with_error |= hook_failed;
        group.cleanup_contexts = cleanup_contexts;
        self.evaluator.pending_traceback = None;
        self.calls[index].work.push(FrameWork::CleanupGroup(group));
        Ok(())
    }

    fn record_cleanup_action_failure(
        &mut self,
        mut group: Box<CleanupGroup>,
        error: RuntimeError,
        traceback: Option<Traceback>,
    ) {
        if failure_is_recorded(group.defers[group.next_defer].kind(), forced(&error)) {
            group.leaves_with_error = true;
            if let Some(secondary) = group.failures.record(error, traceback) {
                self.report_cleanup_error_with_contexts(&secondary, group.call_span, &group.cleanup_contexts);
            }
        } else {
            self.report_cleanup_error_with_contexts(&error, group.call_span, &group.cleanup_contexts);
        }
        self.evaluator.pending_traceback = None;
        self.calls
            .last_mut()
            .expect("cleanup action owner remains active")
            .work
            .push(FrameWork::CleanupGroup(group));
    }

    fn step_cleanup_group(&mut self, index: usize) -> Result<(), RuntimeError> {
        let Some(FrameWork::CleanupGroup(mut group)) = self.calls[index].work.pop() else {
            unreachable!("cleanup group is stepped in place");
        };
        if let Some(next) = next_due_defer(|i| group.defers[i].kind(), group.next_defer, group.leaves_with_error) {
            group.next_defer = next;
            let deferred = group.defers[next];
            if self.evaluator.root_refresh_pending
                && let Err(error) = self.check_defer_bindings(index, deferred.value())
            {
                self.record_cleanup_action_failure(group, error, None);
                return Ok(());
            }
            let guard = CleanupActionGuard {
                shield: self.evaluator.enter_cleanup_action(),
                hook_failed: self.evaluator.signal_state.hook_failed(),
                previous_cleanup_contexts: std::mem::replace(
                    &mut self.evaluator.cleanup_error_contexts,
                    std::mem::take(&mut group.cleanup_contexts),
                ),
            };
            self.calls[index].cancelled = false;
            self.calls[index]
                .work
                .push(FrameWork::CleanupGroup(group));
            self.calls[index]
                .work
                .push(FrameWork::CleanupBoundary(guard));
            self.push_expr(
                index,
                deferred.value(),
                self.calls[index].call_span,
                FrameContinuation::CleanupAction,
            );
            return Ok(());
        }
        group.next_defer = 0;
        self.finish_cleanup_group(index, *group)
    }

    fn finish_cleanup_group(
        &mut self,
        index: usize,
        mut group: CleanupGroup,
    ) -> Result<(), RuntimeError> {
        if let Some(released) = group.released.take()
            && let Some(secondary) = group.failures.record(released, None)
        {
            self.report_cleanup_error_with_contexts(&secondary, group.call_span, &group.cleanup_contexts);
        }

        match group.resume {
            CleanupGroupResume::Call(flow) => {
                let (cleanup_error, first_traceback) = group.failures.take().map_or((None, None), |(e, t)| (Some(e), t));
                self.evaluator.pending_traceback =
                    group.primary_traceback.take().or(first_traceback);
                if let Some(error) = cleanup_error {
                    let force = forced(&error);
                    let primary_fails = !force && self.checked_flow_leaves_with_error(index, &flow)?;
                    match cleanup_disposition(force, primary_fails) {
                        Disposition::Raise => return Err(error),
                        Disposition::ReportSecondary => self.report_cleanup_error_with_contexts(
                            &error,
                            group.call_span,
                            &group.cleanup_contexts,
                        ),
                        Disposition::Surface => {
                            let mut error = error;
                            if error.propagated {
                                error.enclosing_result = error.abort.is_none();
                            }
                            return Err(error);
                        }
                    }
                }
                self.finish_call_with_cleanup_contexts(
                    index,
                    flow,
                    &group.cleanup_contexts,
                )
            }
            CleanupGroupResume::ErrorCall => {
                let (cleanup_error, first_traceback) = group.failures.take().map_or((None, None), |(e, t)| (Some(e), t));
                if let Some(error) = cleanup_error {
                    if cleanup_disposition(forced(&error), true) == Disposition::Raise { return Err(error); }
                    // A cleanup failure takes precedence over a script-chosen exit (12.3).
                    let primary = group.primary_error.as_mut().expect("error cleanup retains its primary");
                    if error.abort.is_none()
                        && primary.abort.is_some_and(|signal| !signal.force)
                        && self.evaluator.signal_state.shutdown_status.is_none()
                    {
                        *primary = error;
                        group.primary_traceback = None;
                    } else {
                        self.report_cleanup_error_with_contexts(
                            &error,
                            group.call_span,
                            &group.cleanup_contexts,
                        );
                    }
                }
                self.pending_error = Some(
                    group
                        .primary_error
                        .take()
                        .expect("error cleanup retains its primary"),
                );
                self.evaluator.pending_traceback =
                    group.primary_traceback.take().or(first_traceback);
                self.finish_error_call(index, &group.cleanup_contexts)
            }
            CleanupGroupResume::Block {
                scope_id,
                mut disposition,
                during_discard,
                include_work_contexts,
            } => {
                let (mut cleanup, first_traceback) = group.failures.take().map_or((None, None), |(e, t)| (Some(e), t));
                if include_work_contexts
                    && disposition == CleanupFailureResources::Retain
                    && cleanup.is_some()
                {
                    let keep = self
                        .capture_boundary(index)
                        .map_or(0, |boundary| boundary + 1);
                    if self.crosses_context_scope(index, keep) {
                        disposition = CleanupFailureResources::RejectContextEscape;
                    }
                }
                if let Some(error) = &cleanup
                    && error.abort.is_none()
                    && error.propagated
                {
                    if disposition == CleanupFailureResources::RejectContextEscape
                        && Evaluator::context_scope_runtime_error_escapes(error)
                    {
                        self.evaluator.pending_traceback = None;
                        cleanup = Some(
                            RuntimeError::new(
                                "context-scope-escape",
                                "a live producer or host handle cannot escape a restored context",
                            )
                            .with_span(self.calls[index].call_span),
                        );
                    } else if disposition == CleanupFailureResources::Retain {
                        let parent = self.evaluator.parent_owned_host_scope();
                        self.evaluator
                            .transfer_owned_host_resources_in_runtime_error(error, parent);
                    } else {
                        self.evaluator
                            .transfer_owned_host_resources_in_runtime_error(error, scope_id);
                    }
                }
                let popped = self.calls[index].block_scopes.pop();
                debug_assert_eq!(popped, Some(scope_id));
                let host_cleanup = self.evaluator.exit_owned_host_scope(scope_id);
                if let Err(secondary) = host_cleanup {
                    if secondary.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(secondary);
                    }
                    if cleanup.is_some() {
                        self.report_cleanup_error_with_contexts(
                            &secondary,
                            self.calls[index].call_span,
                            &group.cleanup_contexts,
                        );
                    } else {
                        cleanup = Some(secondary);
                    }
                }
                self.evaluator.pending_traceback =
                    group.primary_traceback.take().or(first_traceback);
                if during_discard {
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discarded block cleanup resumes its discard cursor");
                    };
                    if let Some(error) = cleanup {
                        let traceback = self.evaluator.pending_traceback.take();
                        self.record_discard_error(&mut state, error, traceback);
                    }
                    self.calls[index].work.push(FrameWork::Discard(state));
                    Ok(())
                } else if let Some(error) = cleanup {
                    let mut error = error;
                    if error.propagated {
                        error.enclosing_result = error.abort.is_none();
                    }
                    Err(error)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn finish_error_call(
        &mut self,
        index: usize,
        cleanup_contexts: &[crate::runtime::value::ErrorContext],
    ) -> Result<(), RuntimeError> {
        debug_assert_eq!(index, self.calls.len() - 1);
        let active = &self.calls[index];
        let header = match active.owner {
            FrameOwner::Function(..) => Some(Arc::clone(active.function_header(active.call_span)?)),
            _ => None,
        };
        let mut returns_bound_result = false;
        if let FrameOwner::Function(_, CallableKind::Proc) = active.owner
            && header.as_ref().is_some_and(|header| header.return_kind == LoweredReturnKind::Erased)
        {
            let program = active.execution.program();
            let owner = active.function_view(active.call_span)?;
            returns_bound_result = program.invocation_returns_result(owner.index(), &active.applications)
                .map_err(|error| indexed_error(error, active.call_span))?;
        }
        let returns_result = returns_bound_result || header.as_ref().is_some_and(|header|
            matches!(header.return_kind, LoweredReturnKind::Result(_) | LoweredReturnKind::QuantifiedResult));
        let captures_error = if returns_result
            && let Some(error) = self.pending_error.as_ref()
            && (error.enclosing_result || returns_bound_result && error.abort.is_none() && error.propagated)
        {
            if error.abort.is_none() && error.propagated {
                // Keep an incompatible failure on the unwind path. This also
                // applies to generic callback frames that acquire a Result
                // return contract only after instantiation.
                let owner = active.function_view(active.call_span)?;
                let returned = active.execution.program().invocation_return_type(owner.index(), &active.applications)
                    .map_err(|error| indexed_error(error, active.call_span))?;
                match returned.unvalidated() {
                    crate::sema::types::Type::Result(_, expected) => {
                        if matches!(expected.as_ref(), crate::sema::types::Type::Error | crate::sema::types::Type::Any) {
                            true
                        } else if let Ok(LoweredValue::ResultErr(payload)) = capture_checked_error(error.clone()) {
                            crate::runtime::eval::value_matches_static_type(crate::runtime::eval::ValueView::Runtime(&payload), expected)
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            } else {
                true
            }
        } else {
            false
        };
        let mut call = self.calls.pop().expect("active indexed frame");
        let is_function = matches!(call.owner, FrameOwner::Function(..));
        if is_function { self.evaluator.unbind_root_slots(&call.slots); }
        if let Some(error) = self.pending_error.as_ref()
            && error.abort.is_none()
            && error.propagated
            && call.owns_scope()
        {
            let parent = self.evaluator.parent_owned_host_scope();
            self.evaluator
                .transfer_owned_host_resources_in_runtime_error(error, parent);
        }
        if let Err(error) = cleanup_call_scopes(self.evaluator, &mut call) {
            self.report_cleanup_error_with_contexts(
                &error,
                call.call_span,
                cleanup_contexts,
            );
        }
        let failure_frames = (captures_error
            && self.pending_error.as_ref().is_some_and(|error| error.enclosing_result))
        .then(|| self.evaluator.call_stack.clone());
        if let FrameOwner::Function(function, kind) = call.owner {
            self.release_slots(call.slots);
            self.evaluator.call_stack.pop();
            let exit_kind = match kind {
                CallableKind::Pure => TraceKind::PureExit,
                CallableKind::Proc => TraceKind::ProcExit,
                CallableKind::Stream => TraceKind::StreamExit,
            };
            if matches!(kind, CallableKind::Proc | CallableKind::Pure) { self.evaluator.profile_exit(); }
            if self.evaluator.trace_enabled {
                let name = function.display_name();
                self.evaluator.trace_exit_with_definition(
                    exit_kind,
                    Some(call.call_span),
                    Some(call.definition_span),
                    Some(&name),
                    TracePayload::None,
                );
            }
        }
        if captures_error && let Some(error) = self.pending_error.take() {
            let span = error.span.unwrap_or(call.call_span);
            let value = capture_checked_error(error)?;
            if let (Some(frames), LoweredValue::ResultErr(failure)) = (failure_frames, &value) {
                self.evaluator.record_returned_failure(failure, span, frames);
            }
            match call.return_to {
                Some(next) => {
                    let next = self.evaluator.frame_scratch.recycle_continuation(next, call.call_span);
                    let parent = self.calls.len() - 1;
                    self.refresh_caller_bindings(parent, call.call_span)?;
                    self.push_value(parent, FrameValue::Value(value), next);
                }
                None => self.result = Some(Ok(value)),
            }
            return Ok(());
        }
        if let Some(FrameContinuation::UtilsCacheResult(state)) =
            call.return_to.as_deref()
        {
            self.evaluator.trace_lowered_utils_cache_result(state.span);
        }
        if is_function && let Some(error) = self.pending_error.as_mut() {
            error.enclosing_result = false;
        }
        if let Some(parent) = self.calls.len().checked_sub(1) {
            self.refresh_caller_bindings(parent, call.call_span)?;
            self.unwind_error_frame(parent)?;
        } else {
            self.result = Some(Err(self
                .pending_error
                .take()
                .expect("pending indexed frame error")));
        }
        Ok(())
    }

    fn finish_call(&mut self, index: usize, flow: StmtFlow) -> Result<(), RuntimeError> {
        self.finish_call_with_cleanup_contexts(index, flow, &[])
    }

    fn finish_call_with_cleanup_contexts(
        &mut self,
        index: usize,
        flow: StmtFlow,
        cleanup_contexts: &[crate::runtime::value::ErrorContext],
    ) -> Result<(), RuntimeError> {
        debug_assert_eq!(index, self.calls.len() - 1);
        if !matches!(self.calls[index].owner, FrameOwner::Function(..)) {
            return self.finish_block(index, flow);
        }
        let ClosedCall { value, return_to, call_span } = self.close_call(flow, cleanup_contexts)?;
        let return_to = return_to.map(|next| self.evaluator.frame_scratch.recycle_continuation(next, call_span));
        match (return_to, value) {
            (Some(next), Ok(value)) => {
                let parent = self.calls.len() - 1;
                self.refresh_caller_bindings(parent, call_span)?;
                self.deliver_call_value(parent, value, next)?;
            }
            (Some(next), Err(error)) => {
                let parent = self.calls.len() - 1;
                self.refresh_caller_bindings(parent, call_span)?;
                if let FrameContinuation::UtilsCacheResult(state) = next {
                    self.evaluator.trace_lowered_utils_cache_result(state.span);
                }
                self.begin_error_unwind(error);
            }
            (None, Err(error)) => self.begin_error_unwind(error),
            (None, Ok(value)) => self.result = Some(Ok(value)),
        }
        Ok(())
    }

    /// Takes the innermost function frame off the machine: checks the value
    /// its flow returns, writes captures back and releases what it owns.
    #[inline(always)]
    fn close_call(
        &mut self,
        flow: StmtFlow,
        cleanup_contexts: &[crate::runtime::value::ErrorContext],
    ) -> Result<ClosedCall, RuntimeError> {
        let mut call = self.calls.pop().expect("active indexed frame");
        let FrameOwner::Function(function, kind) = call.owner else { unreachable!("a function call closes its own frame") };
        // The frame's own vectors are done with; the returned value has already
        // been taken out of `slots`.
        self.evaluator.frame_scratch.recycle(&mut call);
        let program = call.execution.program();
        let view = call.function_view(call.call_span)?;
        let normalize_error_payload = program
            .normalizes_result_error_payload(view.index(), &call.applications)
            .map_err(|error| indexed_error(error, call.call_span))?;
        let header = view
            .header()
            .map_err(|error| indexed_error(error, call.call_span))?;
        // Producer failures leave the stream boundary as runtime errors. Keep
        // the original propagation location when converting the Result value.
        let return_span = if call.producer {
            self.evaluator
                .pending_traceback
                .as_ref()
                .and_then(|traceback| traceback.failing_span)
                .unwrap_or(call.call_span)
        } else {
            call.call_span
        };
        let propagated_plain_return = header.return_kind == LoweredReturnKind::Erased
            && matches!(&flow, StmtFlow::Propagate(_))
            && program.invocation_return_envelope(view.index(), &call.applications)
                .map_err(|error| indexed_error(error, call.call_span))? == crate::runtime::eval::indexed::full::PreparedReturnEnvelope::Plain;
        let value = match flow {
            StmtFlow::Return(LoweredValue::Unit) if call.producer => Ok(LoweredValue::Unit),
            StmtFlow::Propagate(LoweredValue::ResultErr(error))
                if header.return_kind == LoweredReturnKind::Plain(LoweredType::Any) || propagated_plain_return =>
            {
                Err(crate::runtime::eval::lowered_ops::lowered_propagated_runtime_error(
                    *error,
                    return_span,
                ))
            }
            StmtFlow::Value(value) | StmtFlow::Return(value) | StmtFlow::Propagate(value) => {
                super::super::checked_lowered_return_value(
                    header,
                    value,
                    return_span,
                    &mut self.evaluator.pending_traceback,
                    normalize_error_payload,
                )
            }
            // A producer ends by running out of statements; that is the end of
            // the stream, not a function that failed to return.
            StmtFlow::None if call.producer => Ok(LoweredValue::Unit),
            StmtFlow::None => Err(
                RuntimeError::new("return", "lowered function did not return")
                    .with_span(call.call_span),
            ),
            StmtFlow::Break(_) => {
                Err(RuntimeError::new("control-flow", "break outside loop")
                    .with_span(call.call_span))
            }
            StmtFlow::Continue => Err(RuntimeError::new("control-flow", "continue outside loop")
                .with_span(call.call_span)),
        };
        let value = value.and_then(|mut value| {
            self.evaluator.validate_scheme_callable_return(program, view.index(), &call.applications, &value, call.call_span)?;
            let target = self.calls.last().map(|parent| parent.execution.program())
                .or(self.evaluator.indexed_program.as_deref());
            if target.is_none_or(|target| !std::ptr::eq(target, program)) {
                super::super::module_utils::own_cross_program_record_keys(&mut value);
                if super::super::module_utils::has_unowned_callable(&value) {
                    let owner = call.execution.program_owner().dispatch_arc(self.evaluator.indexed_program.as_ref())
                        .ok_or_else(|| RuntimeError::new("indexed-ir", "returned callback lost its executable program owner").with_span(call.call_span))?;
                    self.evaluator.retain_forwarded_callable_owners(&owner, &mut value, call.call_span)?;
                }
            }
            Ok(value)
        }).or_else(|mut error| {
            if super::super::module_utils::error_has_unowned_callable(&error) {
                let target = self.calls.last().map(|parent| parent.execution.program())
                    .or(self.evaluator.indexed_program.as_deref());
                if target.is_none_or(|target| !std::ptr::eq(target, program)) {
                    let owner = call.execution.program_owner().dispatch_arc(self.evaluator.indexed_program.as_ref())
                        .ok_or_else(|| RuntimeError::new("indexed-ir", "returned error callback lost its executable program owner").with_span(call.call_span))?;
                    self.evaluator.retain_runtime_error_callable_owners(&owner, &mut error, call.call_span)?;
                }
            }
            Err(error)
        });
        self.evaluator.unbind_root_slots(&call.slots);
        if let Err(error) = &value
            && error.abort.is_none()
            && error.propagated
        {
            let parent = self.evaluator.parent_owned_host_scope();
            self.evaluator
                .transfer_owned_host_resources_in_runtime_error(error, parent);
        }
        let cleanup = cleanup_call_scopes(self.evaluator, &mut call);
        self.evaluator.frame_scratch.recycle_block_stacks(&mut call);
        self.release_slots(call.slots);
        self.observe_call_return(function, kind, call.call_span);
        let value = match value {
            Err(error) => {
                if let Err(secondary) = cleanup {
                    self.report_cleanup_error_with_contexts(
                        &secondary,
                        call.call_span,
                        cleanup_contexts,
                    );
                }
                Err(error)
            }
            Ok(value) => cleanup.map(|()| value),
        };
        if let Some(guards) = &mut call.namespace_guards {
            drop(guards.binding_namespace.take());
        }
        self.evaluator.prune_binding_values();
        Ok(ClosedCall { value, return_to: call.return_to, call_span: call.call_span })
    }

    /// Gives a returned value to the caller. A continuation that only stores
    /// it runs here; one that can start more work goes on the work stack, so
    /// a chain of returns takes no native stack.
    fn deliver_call_value(&mut self, index: usize, mut value: LoweredValue, mut next: FrameContinuation) -> Result<(), RuntimeError> {
        if self.evaluator.root_refresh_pending
            || self.evaluator.pending_value_block_flow.is_some()
            || self.evaluator.coverage.is_some()
        {
            self.push_value(index, FrameValue::Value(value), next);
            return Ok(());
        }
        loop {
            match next {
                FrameContinuation::Try { next: rest, .. } if matches!(value, LoweredValue::ResultOk(_)) => {
                    let LoweredValue::ResultOk(inner) = value else { unreachable!("the guard matched an ok result") };
                    value = *inner;
                    next = *rest;
                }
                FrameContinuation::Store(slot) => {
                    self.calls[index].slots[slot] = value;
                    self.declare_slot(index, slot);
                    return Ok(());
                }
                FrameContinuation::Assign(state) if state.root_prefix.is_none() && state.check.is_none() && !state.transfers_resource => {
                    return self.apply_fast_slot_assignment(index, state.slot, state.op, value, state.singleton, state.span);
                }
                next => {
                    self.push_value(index, FrameValue::Value(value), next);
                    return Ok(());
                }
            }
        }
    }

    fn observe_call_return(&mut self, function: LoweredFunctionKey, kind: CallableKind, span: Span) {
        let exit_kind = match kind {
            CallableKind::Pure => TraceKind::PureExit,
            CallableKind::Proc => TraceKind::ProcExit,
            CallableKind::Stream => TraceKind::StreamExit,
        };
        self.evaluator.call_stack.pop();
        if matches!(kind, CallableKind::Proc | CallableKind::Pure) { self.evaluator.profile_exit(); }
        if self.evaluator.trace_enabled {
            let name = function.display_name();
            self.evaluator.trace_exit(exit_kind, Some(span), Some(&name), TracePayload::None);
        }
    }

    fn release_slots(&mut self, slots: FrameSlots<'p>) {
        if let FrameSlots::Owned(slots) = slots {
            self.evaluator.recycle_lowered_slots(slots);
        }
    }

    fn finish_block(&mut self, index: usize, flow: StmtFlow) -> Result<(), RuntimeError> {
        let leaves_with_error = self.checked_flow_leaves_with_error(index, &flow)?;
        let call = &mut self.calls[index];
        self.evaluator.frame_scratch.recycle(call);
        if call.owns_scope() && let StmtFlow::Propagate(value) = &flow {
            let parent = self.evaluator.parent_owned_host_scope();
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(value, parent);
        }
        let cleanup = cleanup_call_scopes(self.evaluator, call);
        self.evaluator.frame_scratch.recycle_block_stacks(call);
        let call_span = call.call_span;
        self.calls.truncate(index);
        self.result = Some(match cleanup {
            Err(error) if error.abort.as_ref().is_some_and(|signal| signal.force) => Err(error),
            Err(error) if leaves_with_error => {
                self.evaluator.report_cleanup_error(&error, call_span);
                Ok(LoweredValue::Unit)
            }
            Err(error) => Err(error),
            Ok(()) => Ok(LoweredValue::Unit),
        });
        self.block_flow = Some(flow);
        Ok(())
    }

    fn select_match_arm(
        &mut self,
        index: usize,
        instruction: u32,
        mut position: StatementMatchCursor,
        value: LoweredValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        loop {
            let arm = match &mut position {
                StatementMatchCursor::Linear(position) => {
                    let (arm, next_position) = statement_match_arm(
                        &self.calls[index].execution,
                        instruction,
                        *position,
                        span,
                    )?;
                    *position = next_position;
                    arm
                }
                StatementMatchCursor::Indexed { plan, offset } => {
                    let arm = plan.arm_at(&value, *offset);
                    *offset += 1;
                    arm
                }
            };
            let Some(StatementMatchArm { pattern, guard, body }) = arm else {
                break;
            };
            let matches = {
                let call = &mut self.calls[index];
                Evaluator::indexed_pattern_matches(
                    &call.execution,
                    pattern,
                    &value,
                    &mut call.slots,
                    span,
                )?
            };
            if !matches {
                continue;
            }
            if let Some(guard) = guard {
                self.push_expr(
                    index,
                    guard,
                    span,
                    FrameContinuation::MatchGuard(Box::new(MatchGuardState {
                        instruction,
                        position,
                        body,
                        value,
                        span,
                    })),
                );
            } else {
                if self.evaluator.coverage.is_some() { self.cover_statement_match(index, instruction, body, span)?; }
                self.push_statement_block(index, body, span)?;
            }
            return Ok(());
        }
        Err(lowered_match_no_arm(span))
    }

    fn step_for_items(
        &mut self,
        index: usize,
        target: Box<LoweredCompTarget>,
        items: LoweredListItems,
        item_index: usize,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if self.calls[index].execution.is_immediate_block(body) && self.scalar_fast_path_ready() {
            self.calls[index].work.push(FrameWork::ForItems { target, items, index: item_index, body, span });
            return self.drive_for_items(index, body, span);
        }
        self.evaluator.service_pending_signal(span)?;
        if self.evaluator.shutting_down() {
            return Ok(());
        }
        if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", item_index != items.len()); }
        if item_index == items.len() { return Ok(()); }
        bind_lowered_comp_target(
            &target,
            items.get_owned(item_index).expect("checked list item index"),
            &mut self.calls[index].slots,
            span,
        )?;
        self.calls[index].work.push(FrameWork::ForItems {
            target,
            items,
            index: item_index + 1,
            body,
            span,
        });
        self.push_statement_block(index, body, span)
    }

    /// Evaluates the bounds of a counted range loop, as the range expression
    /// would, and runs it with its `ForRange` work on top.
    fn start_range_loop(&mut self, index: usize, slot: usize, range: ImmediateRange, body: u32, span: Span) -> Result<(), RuntimeError> {
        self.declare_slot(index, slot);
        let Some(start) = self.eval_immediate_operand(index, range.start, range.span)? else {
            return Ok(());
        };
        super::indexed_range_bound(&start, "start", range.span)?;
        let Some(end) = self.eval_immediate_operand(index, range.end, range.span)? else {
            return Ok(());
        };
        let (start, end) = super::indexed_range_bounds(&start, &end, range.span)?;
        self.calls[index].work.push(FrameWork::ForRange { slot, next: start, remaining: start.abs_diff(end), descending: start > end, body, span });
        self.step_for_range(index, slot, body, span)
    }

    /// Advances the counted range on top of the work stack and runs its
    /// admitted body on the driver, or on frames while the driver is not
    /// ready.
    fn step_for_range(&mut self, index: usize, slot: usize, body: u32, span: Span) -> Result<(), RuntimeError> {
        let mut polled = false;
        loop {
            if !polled {
                if let Err(error) = self.evaluator.service_pending_signal(span) {
                    self.calls[index].work.pop();
                    return Err(error);
                }
                if self.evaluator.shutting_down() {
                    self.calls[index].work.pop();
                    return Ok(());
                }
            }
            let call = &mut self.calls[index];
            let Some(FrameWork::ForRange { next, remaining, descending, .. }) = call.work.last_mut() else {
                unreachable!("range loop work is on top")
            };
            let item = (*remaining != 0).then(|| {
                let item = *next;
                *remaining -= 1;
                *next = if *descending { item.wrapping_sub(1) } else { item.wrapping_add(1) };
                item
            });
            if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(call.execution.sources(), span, "loop", item.is_some()); }
            let Some(item) = item else {
                call.work.pop();
                return Ok(());
            };
            call.slots[slot] = LoweredValue::Int(item);
            if !self.run_immediate_block(index, body, span, polled)? {
                return Ok(());
            }
            polled = true;
            self.refresh_root_slots(index)?;
        }
    }

    /// Runs a list loop whose admitted body the driver executes; its
    /// `ForItems` work stays on top, below the body, like the frame route's.
    fn drive_for_items(&mut self, index: usize, body: u32, span: Span) -> Result<(), RuntimeError> {
        let mut polled = false;
        loop {
            if !polled {
                if let Err(error) = self.evaluator.service_pending_signal(span) {
                    self.calls[index].work.pop();
                    return Err(error);
                }
                if self.evaluator.shutting_down() {
                    self.calls[index].work.pop();
                    return Ok(());
                }
            }
            let call = &mut self.calls[index];
            let Some(FrameWork::ForItems { target, items, index: item_index, .. }) = call.work.last_mut() else {
                unreachable!("list loop work is on top")
            };
            let item = items.get_owned(*item_index);
            *item_index += 1;
            if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(call.execution.sources(), span, "loop", item.is_some()); }
            let Some(item) = item else {
                call.work.pop();
                return Ok(());
            };
            if let Err(error) = bind_lowered_comp_target(target, item, &mut call.slots, span) {
                call.work.pop();
                return Err(error);
            }
            if !self.run_immediate_block(index, body, span, polled)? {
                return Ok(());
            }
            polled = true;
            self.refresh_root_slots(index)?;
        }
    }

    fn step_for_str_lines(
        &mut self,
        index: usize,
        slot: usize,
        text: LoweredValue,
        cursor: usize,
        line_count: u32,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if let Some((bytes, _, end)) = lowered_bytes_parts(&text) {
            if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", cursor < end); }
            if cursor >= end {
                return Ok(());
            }
            let newline = memchr::memchr(b'\n', &bytes[cursor..end]).map(|offset| cursor + offset);
            let line_end = newline.unwrap_or(end);
            let view_end = if line_end > cursor && bytes[line_end - 1] == b'\r' {
                line_end - 1
            } else {
                line_end
            };
            let line_count = line_count.wrapping_add(1);
            if line_count & 63 == 0 {
                self.evaluator.service_pending_signal(span)?;
                if self.evaluator.shutting_down() {
                    return Ok(());
                }
            }
            assign_lowered_bytes_view(&mut self.calls[index].slots[slot], &bytes, cursor, view_end);
            self.calls[index].work.push(FrameWork::ForStrLines {
                slot,
                text,
                cursor: newline.map_or(end, |offset| offset + 1),
                line_count,
                body,
                span,
            });
            return self.push_statement_block(index, body, span);
        }
        let Some((text_value, _, end)) = lowered_str_parts(&text) else {
            return Err(
                RuntimeError::new("type-error", "lowered for lines expected Str or Bytes")
                    .with_span(span),
            );
        };
        if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", cursor < end); }
        if cursor >= end {
            return Ok(());
        }
        let bytes = text_value.as_bytes();
        let newline = memchr::memchr(b'\n', &bytes[cursor..end]).map(|offset| cursor + offset);
        let line_end = newline.unwrap_or(end);
        let view_end = if line_end > cursor && bytes[line_end - 1] == b'\r' {
            line_end - 1
        } else {
            line_end
        };
        let line_count = line_count.wrapping_add(1);
        if line_count & 63 == 0 {
            self.evaluator.service_pending_signal(span)?;
            if self.evaluator.shutting_down() {
                return Ok(());
            }
        }
        assign_lowered_str_view(
            &mut self.calls[index].slots[slot],
            &text_value,
            cursor,
            view_end,
        );
        self.calls[index].work.push(FrameWork::ForStrLines {
            slot,
            text,
            cursor: newline.map_or(end, |offset| offset + 1),
            line_count,
            body,
            span,
        });
        self.push_statement_block(index, body, span)
    }

    fn step_while(
        &mut self,
        index: usize,
        condition: u32,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        loop {
            self.evaluator.service_pending_signal(span)?;
            if self.evaluator.shutting_down() {
                return Ok(());
            }
            if self.calls[index].execution.is_immediate_block(body) && self.scalar_fast_path_ready() {
                match self.try_eval_fast_expr(index, condition, span, 6)? {
                    InlineOperand::Value(value) => {
                        let passed = lowered_condition_bool(value, span)?;
                        if self.evaluator.coverage.is_some()
                            && let Some(source_span) = self.calls[index].execution.statement_span(condition)
                        {
                            self.evaluator.coverage_decision(self.calls[index].execution.sources(), source_span, "loop", passed);
                        }
                        if !passed {
                            return Ok(());
                        }
                        self.calls[index].work.push(FrameWork::While { condition, body, span });
                        if !self.run_immediate_block(index, body, span, false)? {
                            return Ok(());
                        }
                        self.calls[index].work.pop();
                        self.refresh_root_slots(index)?;
                        continue;
                    }
                    InlineOperand::Escaped => return Ok(()),
                    InlineOperand::Pending => {}
                }
            }
            self.push_expr(
                index,
                condition,
                span,
                FrameContinuation::While {
                    condition,
                    body,
                    span,
                },
            );
            return Ok(());
        }
    }

    fn eval_retry_delay(
        &mut self,
        index: usize,
        mut state: Box<RetryFrameState>,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let (tag, payload) = self.calls[index]
            .execution
            .instruction_id(state.instruction)
            .map_err(|error| indexed_error(error, state.span))?;
        let super::ExprView::Retry { mut delays, .. } = super::ExprView::decode(
            &self.calls[index].execution,
            tag,
            payload,
        )
        .map_err(|error| indexed_error(error, state.span))?
        else {
            unreachable!("retry instruction has a typed retry view")
        };
        delays
            .resume(state.delay_position)
            .map_err(|error| indexed_error(error, state.span))?;
        let delay = delays
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, state.span))?;
        if let Some(delay) = delay {
            state.delay_position = delays.position();
            self.push_expr(
                index,
                delay.raw(),
                state.span,
                FrameContinuation::RetryDelay(state, next),
            );
            return Ok(());
        }

        let delay_values = std::mem::take(&mut state.delay_values);
        state.delays = Some(match state.schedule_kind {
            crate::syntax::arena::RetrySchedule::Delays => {
                LoweredRetryDelays::Listed(delay_values)
            }
            crate::syntax::arena::RetrySchedule::Backoff => {
                match delay_values.as_slice() {
                    [first, cap, limit] => {
                        LoweredRetryDelays::backoff(first.millis, cap.millis, limit.millis)
                    }
                    _ => {
                        return Err(RuntimeError::new(
                            "type-error",
                            "retry backoff expected a first interval, a cap, and a limit",
                        )
                        .with_span(state.span));
                    }
                }
            }
        });
        state.max_attempts = state
            .delays
            .as_ref()
            .expect("retry schedule was just built")
            .max_attempts();
        self.start_retry_attempt(index, state, *next)
    }

    fn start_retry_attempt(
        &mut self,
        index: usize,
        state: Box<RetryFrameState>,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let body = state.body;
        let span = state.span;
        self.calls[index].work.push(FrameWork::ExpressionBoundary(Box::new(WorkExpressionBoundaryState {
            policy: ExpressionBoundaryPolicy::Retry(state),
            next,
        })));
        self.push_statement_block(index, body, span)
    }

    fn finish_retry_attempt(
        &mut self,
        index: usize,
        state: Box<RetryFrameState>,
        value: LoweredValue,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let mut traceback = self.evaluator.pending_traceback.take();
        let error_span = traceback
            .as_ref()
            .and_then(|traceback| traceback.failing_span)
            .unwrap_or(state.span);
        let value = if state.normalize_error_payload {
            super::super::normalize_inferred_result_error(value, error_span, &mut traceback)
        } else {
            value
        };
        let value = match value {
            LoweredValue::ResultOk(value) => *value,
            LoweredValue::ResultErr(error) => {
                return self.fail_retry_attempt(index, state, *error, traceback, next);
            }
            value => value,
        };
        self.evaluator.trace_lowered_retry_attempt(
            state.span,
            state.attempt_index + 1,
            state.max_attempts,
            None,
            None,
            None,
            Some(crate::trace::RetryStopReason::Success),
        );
        self.evaluator.pending_traceback = None;
        self.push_value(
            index,
            FrameValue::Value(lowered_result_ok(value)),
            next,
        );
        Ok(())
    }

    fn fail_retry_attempt(
        &mut self,
        index: usize,
        mut state: Box<RetryFrameState>,
        error: Value,
        traceback: Option<Traceback>,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        let error_value = LoweredValue::Error(Box::new(error));
        let selected = match state.pattern {
            Some(pattern) => {
                let call = &mut self.calls[index];
                Some(Evaluator::indexed_pattern_match_pass(
                    &call.execution,
                    pattern,
                    &error_value,
                    &mut call.slots,
                    state.span,
                    false,
                )?)
            }
            None => None,
        };
        let error = match error_value {
            LoweredValue::Error(error) => *error,
            _ => unreachable!("retry pattern matching wraps the attempt error"),
        };
        let next_delay = if selected == Some(false) {
            None
        } else {
            state
                .delays
                .as_mut()
                .expect("retry schedule was built before attempts")
                .next_delay(state.attempt_index)
        };
        let stop_reason = if selected == Some(false) {
            Some(crate::trace::RetryStopReason::Nonmatching)
        } else if next_delay.is_none() {
            Some(crate::trace::RetryStopReason::Exhausted)
        } else {
            None
        };
        self.evaluator.trace_lowered_retry_attempt(
            state.span,
            state.attempt_index + 1,
            state.max_attempts,
            next_delay,
            Some(super::super::lowered_trace_error_from_value(&error)),
            selected,
            stop_reason,
        );
        state.last_error = Some(error);
        state.last_traceback = traceback;
        self.evaluator.pending_traceback = None;
        let Some(millis) = next_delay else {
            self.finish_retry_error(index, state, next);
            return Ok(());
        };
        state.attempt_index += 1;
        self.evaluator
            .sleep_lowered_retry_delay(&DurationValue { millis }, state.span)?;
        if self.evaluator.shutting_down() {
            self.finish_retry_error(index, state, next);
            return Ok(());
        }
        self.start_retry_attempt(index, state, next)
    }

    fn finish_retry_error(
        &mut self,
        index: usize,
        mut state: Box<RetryFrameState>,
        next: FrameContinuation,
    ) {
        let error = state
            .last_error
            .take()
            .expect("retry exhaustion retains the final error");
        self.evaluator.pending_traceback = state.last_traceback.take();
        self.push_value(
            index,
            FrameValue::Value(LoweredValue::ResultErr(Box::new(error))),
            next,
        );
    }

    /// The innermost loop in the frame. A block frame without one hands the
    /// loop control back to the recursive evaluator that entered it.
    fn innermost_loop(&self, index: usize) -> Option<usize> {
        self.calls[index].work.iter().rposition(|work| {
            matches!(
                work,
                FrameWork::ForScalars { .. }
                    | FrameWork::ForRange { .. }
                    | FrameWork::ForMap { .. }
                    | FrameWork::ForItems { .. }
                    | FrameWork::ForStream(_)
                    | FrameWork::ForWorkList(_)
                    | FrameWork::ForPipeline { .. }
                    | FrameWork::ForStrLines { .. }
                    | FrameWork::While { .. }
                    | FrameWork::Loop { .. }
                    | FrameWork::PatternWhile { .. }
            )
        })
    }

    fn break_loop(
        &mut self,
        index: usize,
        value: Option<LoweredValue>,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        match self.innermost_loop(index) {
            Some(loop_index) => {
                if let Some(value) = value.as_ref() {
                    if self.crosses_context_scope(index, loop_index)
                        && Evaluator::context_scope_value_escapes(value)
                    {
                        self.evaluator.pending_traceback = None;
                        return Err(RuntimeError::new(
                            "context-scope-escape",
                            "a live producer or host handle cannot escape a restored context",
                        )
                        .with_span(self.calls[index].call_span));
                    }
                    if transfers_resource {
                        let body_scope = self.calls[index].work[loop_index + 1..]
                            .iter()
                            .find_map(|work| match work {
                                FrameWork::Statements {
                                    scope_id: Some(scope),
                                    ..
                                } => Some(*scope),
                                _ => None,
                            })
                            .expect("a break inside a loop has an active body scope");
                        let target_scope = self
                            .evaluator
                            .owned_scope_parents
                            .get(&body_scope)
                            .copied()
                            .expect("loop body scope has an ownership parent");
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value(
                                value,
                                target_scope,
                            );
                    }
                }
                let completion = match &mut self.calls[index].work[loop_index] {
                    FrameWork::Loop { completion, .. } => completion.take(),
                    _ => None,
                };
                if let Some(next) = completion {
                    self.calls[index].work[loop_index] = FrameWork::Value(WorkValueState {
                        value: FrameValue::Value(value.unwrap_or(LoweredValue::Unit)),
                        next: *next,
                    });
                    self.discard_work_from(index, loop_index + 1)
                } else {
                    self.discard_work_from(index, loop_index)
                }
            }
            None if matches!(self.calls[index].owner, FrameOwner::Block { .. }) => {
                if let Some(value) = value.as_ref() {
                    self.check_context_scope_value_escape(index, value)?;
                    if transfers_resource {
                        let target_scope = match self.calls[index].owner {
                            FrameOwner::Block { outer_scope, .. } => outer_scope,
                            FrameOwner::Function(..) => unreachable!(),
                        };
                        self.evaluator
                            .transfer_owned_host_resources_in_lowered_value(
                                value,
                                target_scope,
                            );
                    }
                }
                self.complete_call(index, StmtFlow::Break(value))
            }
            None => Err(RuntimeError::new("control-flow", "break outside loop")
                .with_span(self.calls[index].call_span)),
        }
    }

    fn pop_for_stream(&mut self, index: usize) -> WorkForStreamState {
        match self.calls[index].work.pop() {
            Some(FrameWork::ForStream(state)) => state,
            _ => unreachable!("stream loop work is on top"),
        }
    }

    fn step_for_stream(&mut self, index: usize) -> Result<(), RuntimeError> {
        loop {
            let span = match self.calls[index].work.last() {
                Some(FrameWork::ForStream(state)) => state.span,
                _ => unreachable!("stream loop work is on top"),
            };
            if let Err(error) = self.evaluator.service_pending_signal(span) {
                self.pop_for_stream(index);
                return Err(error);
            }
            if self.evaluator.shutting_down() {
                let mut state = self.pop_for_stream(index);
                self.cancel_stream_with_bindings(index, &mut state.stream, span)?;
                return Ok(());
            }
            let observed = match self.calls[index].work.last() {
                Some(FrameWork::ForStream(state)) => {
                    self.evaluator.stream_pull_observes_bindings(&state.stream)
                }
                _ => unreachable!("stream loop work is on top"),
            };
            if observed {
                self.lend_caller_bindings(index);
            }
            let fast_pattern_eligible = match self.calls[index].work.last() {
                Some(FrameWork::ForStream(state)) => state.fast_pattern_eligible,
                _ => false,
            };
            if fast_pattern_eligible
                && !observed
                && !self.evaluator.force_frames
                && self.evaluator.route_witness_sink.is_none()
                && self.evaluator.pending_value_block_flow.is_none()
            {
                if let Some(done) = self.try_step_for_stream_fast_pattern(index, span)? {
                    return Ok(done);
                }
                if let Some(FrameWork::ForStream(state)) = self.calls[index].work.last_mut() {
                    state.fast_pattern_eligible = false;
                }
            }
            let program = std::ptr::from_ref(self.calls[index].execution.program()) as usize;
            let next = match self.calls[index].work.last_mut() {
                Some(FrameWork::ForStream(state)) => StreamConsumerGuard::new(self.evaluator, program).stream_next(&mut state.stream, span),
                _ => unreachable!("stream loop work is on top"),
            };
            if observed && let Err(error) = self.refresh_caller_bindings(index, span) {
                self.pop_for_stream(index);
                return Err(error);
            }
            let next = match next {
                Ok(next) => next,
                Err(error) => {
                    self.pop_for_stream(index);
                    return Err(error);
                }
            };
            if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", next.is_some()); }
            let Some(value) = next else {
                self.pop_for_stream(index);
                return Ok(());
            };
            let item = match value {
                Value::Str(text) => LoweredValue::Str(text),
                other => {
                    let Some(item) = lowered_value_from_runtime_any(&other) else {
                        self.pop_for_stream(index);
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("stream produced unsupported {}", other.type_name()),
                        )
                        .with_span(span));
                    };
                    item
                }
            };
            let call = &mut self.calls[index];
            let (bound, body, immediate) = match call.work.last() {
                Some(FrameWork::ForStream(state)) => (
                    bind_lowered_comp_target(&state.target, item, &mut call.slots, span),
                    state.body,
                    state.immediate,
                ),
                _ => unreachable!("stream loop work is on top"),
            };
            if let Err(error) = bound {
                let mut state = self.pop_for_stream(index);
                self.cancel_stream_with_bindings(index, &mut state.stream, span)?;
                return Err(error);
            }
            // The loop work stays below the body, so a `continue` reaches the
            // next item and a `break` discards this item and stops the producer.
            if !immediate {
                return self.push_statement_block(index, body, span);
            }
            if !self.run_immediate_block(index, body, span, false)? {
                return Ok(());
            }
            self.refresh_root_slots(index)?;
        }
    }

    fn start_work_list(
        &mut self,
        index: usize,
        setup: WorkListSetup,
        queue: StreamValue,
        jobs: Option<LoweredValue>,
    ) -> Result<(), RuntimeError> {
        let WorkListSetup { target, body, span, pipeline_span, callback, .. } = setup;
        let jobs = par_map_jobs(jobs.as_ref(), pipeline_span)?;
        let execution = self.calls[index]
            .execution
            .retained(self.evaluator.indexed_program.as_ref())
            .ok_or_else(|| {
                RuntimeError::new("indexed-ir", "a work-list par-map lost its executable program owner")
                    .with_span(pipeline_span)
            })?;
        let profile_path = self.evaluator.profile.as_mut().map(|profile| profile.begin_work_list(pipeline_span));
        let applications = self.calls[index].applications.clone();
        self.calls[index].work.push(FrameWork::ForWorkList(Box::new(WorkForWorkListState {
            target,
            body,
            span,
            list: WorkList::new(
                queue,
                callback,
                execution,
                applications,
                jobs,
                pipeline_span,
                profile_path,
            ),
        })));
        Ok(())
    }

    fn step_for_work_list(&mut self, index: usize) -> Result<(), RuntimeError> {
        let mut state = match self.calls[index].work.pop() {
            Some(FrameWork::ForWorkList(state)) => state,
            _ => unreachable!("work-list loop work is on top"),
        };
        let span = state.span;
        if let Err(error) = self.evaluator.service_pending_signal(span) {
            return self.leave_work_list(index, state, Err(error));
        }
        if self.evaluator.shutting_down() {
            return self.leave_work_list(index, state, Ok(()));
        }
        let advanced = {
            let call = &self.calls[index];
            state.list.advance(self.evaluator, &call.slots)
        };
        if let Err(error) = self.refresh_caller_bindings(index, span) {
            return self.leave_work_list(index, state, Err(error));
        }
        let item = match advanced {
            Ok(WorkListStep::Item(item)) => item,
            Ok(WorkListStep::Drained) => {
                if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", false); }
                return Ok(());
            }
            Ok(WorkListStep::Failed { item_index, error }) => {
                let error = self
                    .evaluator
                    .stream_item_runtime_error_before_unwind("par-map", item_index, error);
                return self.leave_work_list(index, state, Err(error));
            }
            Ok(WorkListStep::Left(left)) => {
                let CallbackFlow { flow, traceback } = *left;
                let (target, body) = (state.target.clone(), state.body);
                self.leave_work_list(index, state, Ok(()))?;
                self.evaluator.pending_traceback = traceback;
                let ControlFlow::Break(value) =
                    self.evaluator.preserve_lexical_expression_flow::<()>(flow)
                else {
                    unreachable!("a callback flow leaves the loop")
                };
                self.push_value(index, FrameValue::Break(value), FrameContinuation::ForItems { target, body, span });
                return Ok(());
            }
            Err(error) => return self.leave_work_list(index, state, Err(error)),
        };
        if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", true); }
        let call = &mut self.calls[index];
        if let Err(error) = bind_lowered_comp_target(&state.target, item, &mut call.slots, span) {
            return self.leave_work_list(index, state, Err(error));
        }
        let body = state.body;
        self.calls[index].work.push(FrameWork::ForWorkList(state));
        self.push_statement_block(index, body, span)
    }

    fn leave_work_list(
        &mut self,
        index: usize,
        mut state: Box<WorkForWorkListState>,
        primary: Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let span = state.span;
        state.list.abandon(self.evaluator);
        let cancelled = self.cancel_stream_with_bindings(index, state.list.queue_mut(), span);
        match (primary, cancelled) {
            (Err(error), Err(cleanup)) => {
                if cleanup.abort.as_ref().is_some_and(|signal| signal.force) {
                    return Err(cleanup);
                }
                let contexts = self.evaluator.cleanup_error_contexts.clone();
                self.report_cleanup_error_with_contexts(&cleanup, span, &contexts);
                Err(error)
            }
            (Err(error), Ok(())) => Err(error),
            (Ok(()), cancelled) => cancelled,
        }
    }

    fn observe_immediate_map_error(
        &mut self,
        stage_item: Option<(&'static str, usize)>,
        error: RuntimeError,
    ) -> RuntimeError {
        // A scalar map can fail before suspending on its callback. Observe
        // that failure while the stage traces are still open, just as the
        // frame unwinder does for a suspended callback. Mark the unwind only
        // after cleanup; the attribution deduplicates the event.
        if self.evaluator.trace_enabled
            && !self.evaluator.pending_stream_item_error_unwind
            && let Some(("map", item_index)) = stage_item
        {
            self.evaluator.stream_item_runtime_error("map", item_index, error)
        } else {
            error
        }
    }

    fn step_for_pipeline(
        &mut self,
        index: usize,
        binding: Box<PipelineLoopBinding>,
        pipeline: Box<IndexedSerialPipeline>,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.calls[index].work.push(FrameWork::ForPipeline {
            binding,
            pipeline,
            body,
            span,
        });
        self.drive_for_pipeline(index, body, span, false)
    }

    /// Pulls the next item of a pipeline loop on top of the work stack,
    /// binds it, and runs a body the driver executes itself, or hands the
    /// body to frames and returns.
    fn drive_for_pipeline(
        &mut self,
        index: usize,
        body: u32,
        span: Span,
        mut polled: bool,
    ) -> Result<(), RuntimeError> {
        loop {
            if !polled {
                if let Err(error) = self.evaluator.service_pending_signal(span) {
                    let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    if let Err(cleanup) = self.with_caller_bindings(index, span, |evaluator| {
                        current.finish(evaluator, Some(&error))
                    }) {
                        if cleanup.abort.as_ref().is_some_and(|signal| signal.force) {
                            return Err(cleanup);
                        }
                        let contexts = self.evaluator.cleanup_error_contexts.clone();
                        self.report_cleanup_error_with_contexts(&cleanup, span, &contexts);
                    }
                    return Err(error);
                }
                if self.evaluator.shutting_down() {
                    let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    return self.with_caller_bindings(index, span, |evaluator| {
                        current.finish(evaluator, None)
                    });
                }
            }
            let pulled = {
                let call = &mut self.calls[index];
                let Some(FrameWork::ForPipeline { pipeline: current, .. }) = call.work.last_mut() else {
                    unreachable!("pipeline loop work is on top")
                };
                let program = std::ptr::from_ref(call.execution.program()) as usize;
                current.next_frame(&mut StreamConsumerGuard::new(self.evaluator, program), &call.execution, &mut call.slots)
            };
            self.refresh_caller_bindings(index, span)?;
            match pulled {
                Ok(IndexedSerialStep::Item(Some(item))) => {
                    if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", true); }
                    let call = &mut self.calls[index];
                    let Some(FrameWork::ForPipeline { binding, .. }) = call.work.last_mut() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    if let Err(error) = bind_pipeline_loop_target(binding, item, &mut call.slots, span) {
                        let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                            unreachable!("pipeline loop work is on top")
                        };
                        let _ = self.with_caller_bindings(index, span, |evaluator| {
                            current.finish(evaluator, None)
                        });
                        return Err(error);
                    }
                    if !(self.calls[index].execution.is_immediate_block(body) && self.scalar_fast_path_ready()) {
                        return self.push_statement_block(index, body, span);
                    }
                    if !self.run_immediate_block(index, body, span, polled)? {
                        return Ok(());
                    }
                    polled = true;
                    self.refresh_root_slots(index)?;
                }
                Ok(IndexedSerialStep::Item(None)) => {
                    if self.evaluator.coverage.is_some() { self.evaluator.coverage_decision(self.calls[index].execution.sources(), span, "loop", false); }
                    let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    return self.with_caller_bindings(index, span, |evaluator| {
                        current.finish(evaluator, None)
                    });
                }
                Ok(IndexedSerialStep::Expr(expression)) => {
                    self.push_expr(index, expression, span, FrameContinuation::StageResult);
                    return Ok(());
                }
                Ok(IndexedSerialStep::Block(block)) => {
                    return self.push_statement_block(index, block, span);
                }
                Ok(IndexedSerialStep::Break(value)) => {
                    let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    self.with_caller_bindings(index, span, |evaluator| {
                        current.finish(evaluator, None)
                    })?;
                    return self.complete_call(index, StmtFlow::Return(value));
                }
                Err(error) => {
                    let Some(FrameWork::ForPipeline { pipeline: mut current, .. }) = self.calls[index].work.pop() else {
                        unreachable!("pipeline loop work is on top")
                    };
                    let stage_item = current
                        .pending_map_error_item()
                        .map(|item_index| ("map", item_index));
                    let error = self.observe_immediate_map_error(stage_item, error);
                    if let Err(cleanup) = self.with_caller_bindings(index, span, |evaluator| {
                        current.finish(evaluator, Some(&error))
                    }) {
                        if cleanup.abort.as_ref().is_some_and(|signal| signal.force) {
                            return Err(cleanup);
                        }
                        let contexts = self.evaluator.cleanup_error_contexts.clone();
                        self.report_cleanup_error_with_contexts(&cleanup, span, &contexts);
                    }
                    return Err(match stage_item {
                        Some((stage, item_index)) => self
                            .evaluator
                            .stream_item_runtime_error_before_unwind(stage, item_index, error),
                        None => error,
                    });
                }
            }
        }
    }


    fn step_stage_value(
        &mut self,
        index: usize,
        mut state: Box<WorkStageValueState>,
    ) -> Result<(), RuntimeError> {
        let span = state.span;
        let polled = self
            .evaluator
            .service_pending_signal(span)
            .and_then(|()| self.evaluator.shutdown_abort(span));
        if let Err(error) = polled {
            if let Err(cleanup) = self.with_caller_bindings(index, span, |evaluator| {
                state.pipeline.finish(evaluator, Some(&error))
            }) {
                if cleanup.abort.as_ref().is_some_and(|signal| signal.force) {
                    return Err(cleanup);
                }
                let contexts = self.evaluator.cleanup_error_contexts.clone();
                self.report_cleanup_error_with_contexts(&cleanup, span, &contexts);
            }
            return Err(error);
        }
        let pulled = {
            let call = &mut self.calls[index];
            let program = std::ptr::from_ref(call.execution.program()) as usize;
            state.pipeline.next_frame(&mut StreamConsumerGuard::new(self.evaluator, program), &call.execution, &call.applications, &mut call.slots)
        };
        self.refresh_caller_bindings(index, span)?;
        match pulled {
            Ok(IndexedStageStep::Done(value)) => {
                self.with_caller_bindings(index, span, |evaluator| {
                    state.pipeline.finish(evaluator, None)
                })?;
                self.push_value(index, FrameValue::Value(value), state.next);
                Ok(())
            }
            Ok(IndexedStageStep::Expr(expression)) => {
                self.calls[index].work.push(FrameWork::StageValue(state));
                self.push_expr(index, expression, span, FrameContinuation::StageResult);
                Ok(())
            }
            Ok(IndexedStageStep::Block(block)) => {
                self.calls[index].work.push(FrameWork::StageValue(state));
                self.push_statement_block(index, block, span)
            }
            Ok(IndexedStageStep::Break(value)) => {
                self.with_caller_bindings(index, span, |evaluator| {
                    state.pipeline.finish(evaluator, None)
                })?;
                self.push_value(index, FrameValue::Break(value), state.next);
                Ok(())
            }
            Err(error) => {
                let stage_item = state.pipeline.pending_item_error();
                let error = self.observe_immediate_map_error(stage_item, error);
                if let Err(cleanup) = self.with_caller_bindings(index, span, |evaluator| {
                    state.pipeline.finish(evaluator, Some(&error))
                }) {
                    if cleanup.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(cleanup);
                    }
                    let contexts = self.evaluator.cleanup_error_contexts.clone();
                    self.report_cleanup_error_with_contexts(&cleanup, span, &contexts);
                }
                Err(match stage_item {
                    Some((stage, item_index)) => self
                        .evaluator
                        .stream_item_runtime_error_before_unwind(stage, item_index, error),
                    None => error,
                })
            }
        }
    }

    fn resume_stage_result(
        &mut self,
        index: usize,
        result: ControlFlow<LoweredValue, LoweredValue>,
    ) {
        match self.calls[index].work.last_mut() {
            Some(FrameWork::ForPipeline { pipeline, .. }) => pipeline.resume(result),
            Some(FrameWork::StageValue(state)) => state.pipeline.resume(result),
            _ => unreachable!("stage expression continuation follows its frame work"),
        }
    }

    fn select_expr_match_arm(
        &mut self,
        index: usize,
        instruction: u32,
        mut arms: MatchExprCursor,
        value: LoweredValue,
        span: Span,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        loop {
            let arm = match &mut arms {
                MatchExprCursor::Linear(position) => {
                    let arm = match_expr_arm_at(&self.calls[index].execution, instruction, *position, span)?;
                    arm.map(|(arm, next)| {
                        *position = next;
                        arm
                    })
                }
                MatchExprCursor::Indexed { plan, offset } => {
                    let arm = plan.arm_at(&value, *offset);
                    *offset += 1;
                    arm.map(|arm| (arm.pattern, arm.guard, arm.body))
                }
            };
            let Some((pattern, guard, body)) = arm else {
                return Err(lowered_match_no_arm(span));
            };
            let matches = {
                let call = &mut self.calls[index];
                Evaluator::indexed_pattern_matches(
                    &call.execution,
                    pattern,
                    &value,
                    &mut call.slots,
                    span,
                )?
            };
            if !matches {
                continue;
            }
            if let Some(guard) = guard {
                self.push_expr(
                    index,
                    guard,
                    span,
                    FrameContinuation::MatchExprGuard(Box::new(MatchExprGuardState {
                        instruction,
                        arms,
                        value,
                        body,
                        span,
                        next: Box::new(next),
                    })),
                );
            } else {
                if self.evaluator.coverage.is_some() {
                    self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, body, span)?;
                }
                self.push_expr(index, body, span, next);
            }
            return Ok(());
        }
    }

    fn push_requirement_success(
        &mut self,
        index: usize,
        value: LoweredValue,
        next: FrameContinuation,
    ) -> Result<(), RuntimeError> {
        if self.evaluator.coverage.is_none() && !self.evaluator.force_frames
            && self.evaluator.route_witness_sink.is_none()
        {
            match next {
                FrameContinuation::Try { next, .. } => {
                    self.push_value(index, FrameValue::Value(value), *next);
                    return Ok(());
                }
                FrameContinuation::MatchExprValue(ref state) => {
                    let execution = &self.calls[index].execution;
                    if let MatchExprCursor::Linear(arms) = state.arms
                        && let Some(((pattern, None, body), _)) =
                            match_expr_arm_at(execution, state.instruction, arms, state.span)?
                    {
                        let (tag, payload) = execution.pattern(pattern).map_err(|error| indexed_error(error, state.span))?;
                        if let PatternView::ResultOk { slot, unit_only } =
                            PatternView::decode(execution, tag, payload).map_err(|error| indexed_error(error, state.span))?
                            && (!unit_only || matches!(value, LoweredValue::Unit))
                        {
                            if let Some(slot) = slot {
                                self.calls[index].slots[slot] = value;
                            }
                            let FrameContinuation::MatchExprValue(state) = next else { unreachable!() };
                            let next = self.evaluator.frame_scratch.recycle_continuation(state.next, state.span);
                            self.push_expr(index, body, state.span, next);
                            return Ok(());
                        }
                    }
                }
                _ => {}
            }
        }
        self.push_value(index, FrameValue::Value(LoweredValue::ResultOk(Box::new(value))), next);
        Ok(())
    }

    fn continue_loop(&mut self, index: usize) -> Result<(), RuntimeError> {
        match self.innermost_loop(index) {
            Some(loop_index) => self.discard_work_from(index, loop_index + 1),
            None if matches!(self.calls[index].owner, FrameOwner::Block { .. }) => {
                self.complete_call(index, StmtFlow::Continue)
            }
            None => Err(RuntimeError::new("control-flow", "continue outside loop")
                .with_span(self.calls[index].call_span)),
        }
    }

    fn external_kind(
        &self,
        index: usize,
        qualified: crate::symbol::QualifiedName,
        span: Span,
    ) -> Result<CallableKind, RuntimeError> {
        let function = LoweredFunctionKey::Qualified(qualified);
        let program = self.calls[index].execution.program();
        if let Some(linked) = program.linked_function(qualified).map_err(|error| indexed_error(error, span))? {
            return Ok(linked.kind);
        }
        for kind in [CallableKind::Pure, CallableKind::Proc, CallableKind::Stream] {
            if program
                .function_view(function, kind)
                .map_err(|error| indexed_error(error, span))?
                .is_some()
            {
                return Ok(kind);
            }
        }
        self.evaluator
            .indexed_dynamic_functions
            .get(&qualified)
            .map(|dynamic| dynamic.kind)
            .ok_or_else(|| {
                RuntimeError::new("unresolved-lowered-call", qualified.to_string())
                    .with_span(span)
            })
    }

    fn finish_inline_index_assignment(
        &mut self,
        index: usize,
        slot: usize,
        key: LoweredValue,
        op: AssignOp,
        value: LoweredValue,
        singleton: bool,
        check: Option<&LoweredTypeCheck>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.check_context_assignment(index, slot, &value, span)?;
        if op == AssignOp::Set
            && !singleton
            && check.is_none()
            && !self.evaluator.indexed_root_binds(&self.calls[index].slots, slot)
            && let LoweredValue::Map(map) = &mut self.calls[index].slots[slot]
        {
            let key = crate::runtime::eval::lowered_ops::lowered_map_key_ref(&key, span)?;
            crate::runtime::eval::lowered_ops::require_lowered_map_key_domain(map, key, span)?;
            super::super::store_map_entry(map, key, value);
            return self.publish_slot_assignment(index, slot, span);
        }
        let step = resolve_assign_index(key, span)?;
        let Some(value) = self.update_root_path(index, slot, std::slice::from_ref(&step), op, value, singleton, check, span)? else {
            return Ok(());
        };
        apply_indexed_path_assignment(
            &mut self.calls[index].slots[slot],
            &[step],
            op,
            value,
            singleton,
            check,
            span,
        )?;
        self.publish_slot_assignment(index, slot, span)
    }

    /// `slot.field = value` for a value already evaluated in place: the frame
    /// route's `AssignPath` arm for one field, without boxing the path state.
    #[inline(always)]
    fn assign_slot_field_in_place(
        &mut self,
        index: usize,
        slot: usize,
        field: Name,
        value: LoweredValue,
        span: Span,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        self.assign_slot_path_in_place(
            index, slot, &[ResolvedAssignStep::Field(field)], AssignOp::Set, value,
            false, None, span, transfers_resource,
        )
    }

    /// The frame route's `AssignPath` completion without a boxed path state,
    /// for a path whose selectors are already resolved.
    fn assign_slot_path_in_place(
        &mut self,
        index: usize,
        slot: usize,
        selectors: &[ResolvedAssignStep],
        op: AssignOp,
        value: LoweredValue,
        singleton: bool,
        check: Option<&LoweredTypeCheck>,
        span: Span,
        transfers_resource: bool,
    ) -> Result<(), RuntimeError> {
        self.check_context_assignment(index, slot, &value, span)?;
        let (source_scope, owner_scope) = (self.evaluator.current_scope_id(), self.calls[index].slot_scope(slot));
        let incoming = (transfers_resource && owner_scope != source_scope).then(|| value.clone());
        if let Some(value) = self.update_root_path(
            index, slot, selectors, op, value, singleton, check, span,
        )? {
            let frame = &mut self.calls[index];
            let pending = if let Some(check) = check
                && matches!(frame.owner, FrameOwner::Function(_, CallableKind::Proc | CallableKind::Pure))
                && matches!(&frame.slots, FrameSlots::Owned(_))
                && !self.evaluator.indexed_root_binds(&frame.slots, slot)
            {
                append_checked_local_record_list(
                    &mut frame.slots[slot], selectors, op,
                    value, singleton, check, span,
                )?
            } else {
                Some(value)
            };
            if let Some(value) = pending {
                apply_indexed_path_assignment(
                    &mut frame.slots[slot], selectors, op, value, singleton,
                    check, span,
                )?;
            }
            self.publish_slot_assignment(index, slot, span)?;
        }
        if let Some(incoming) = incoming {
            self.evaluator
                .transfer_owned_host_resources_in_lowered_value(
                    &incoming,
                    owner_scope,
                );
        }
        Ok(())
    }

    fn advance_assign_path(
        &mut self,
        index: usize,
        mut state: Box<AssignPathState>,
    ) -> Result<(), RuntimeError> {
        while let Some(step) = state.pending.pop() {
            match step {
                PendingAssignSelector::Field(name) => state.selectors.push(ResolvedAssignStep::Field(name)),
                PendingAssignSelector::Index(expr) => {
                    self.push_expr(index, expr, state.span, FrameContinuation::AssignSelector(state));
                    return Ok(());
                }
            }
        }
        self.push_expr(index, state.value, state.span, FrameContinuation::AssignPath(state));
        Ok(())
    }

    fn push_expr(&mut self, index: usize, instruction: u32, span: Span, next: FrameContinuation) {
        self.calls[index].work.push(FrameWork::Expr(WorkExprState {
            instruction,
            span,
            next,
        }));
    }

    fn push_value(&mut self, index: usize, value: FrameValue, next: FrameContinuation) {
        self.calls[index]
            .work
            .push(FrameWork::Value(WorkValueState { value, next }));
    }

    /// Opens the owned scope of one pattern condition and its body: the
    /// captures clear and the scope closes when the work above them finishes
    /// or unwinds.
    fn open_pattern_scope(&mut self, index: usize, captures: Vec<usize>) {
        self.push_block_record(index, StatementCursor::empty());
        self.calls[index].work.push(FrameWork::ClearSlots(captures));
    }

    /// Closes the scope `open_pattern_scope` left on top of the work stack
    /// after a condition that did not match.
    fn close_pattern_scope(&mut self, index: usize) -> Result<(), RuntimeError> {
        let Some(FrameWork::ClearSlots(captures)) = self.calls[index].work.pop() else {
            unreachable!("pattern condition owns its capture cleanup");
        };
        for slot in captures {
            self.calls[index].slots[slot] = LoweredValue::Unit;
        }
        let Some(FrameWork::Statements {
            scope_id: Some(scope_id),
            ..
        }) = self.calls[index].work.pop()
        else {
            unreachable!("pattern condition owns its scope");
        };
        self.exit_block_scope(
            index,
            scope_id,
            false,
            true,
            CleanupFailureResources::Retain,
        )
    }

    fn start_expr_pattern_branch(
        &mut self,
        index: usize,
        instruction: u32,
        position: ExprPatternIfPosition,
        span: Span,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let (condition, captures, else_value) = {
            let view = expr_pattern_if_view(&self.calls[index].execution, instruction, span)?;
            let super::ExprView::PatternIf {
                mut branches,
                else_value,
                ..
            } = view
            else {
                unreachable!("pattern-if instruction has a matching borrowed expression view");
            };
            branches
                .resume(position)
                .map_err(|error| indexed_error(error, span))?;
            let branch = branches
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?;
            let else_value = else_value.raw();
            match branch {
                Some((condition, _, captures)) => {
                    let captures = captures
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|error| indexed_error(error, span))?;
                    (Some(condition.raw()), captures, else_value)
                }
                None => (None, Vec::new(), else_value),
            }
        };
        let Some(condition) = condition else {
            self.push_expr(index, else_value, span, *next);
            return Ok(());
        };
        self.open_pattern_scope(index, captures);
        self.push_expr(
            index,
            condition,
            span,
            FrameContinuation::ExprPatternIf(Box::new(ExprPatternIfState {
                instruction,
                position,
                span,
                next,
                step: ExprPatternIfStep::Condition,
            })),
        );
        Ok(())
    }

    fn start_if_expr(
        &mut self,
        index: usize,
        instruction: u32,
        position: IfExprPosition,
        else_value: u32,
        span: Span,
        decode_span: Span,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let (branch, position) = {
            let mut branches =
                expr_if_branches(&self.calls[index].execution, instruction, decode_span)?;
            branches
                .resume(position)
                .map_err(|error| indexed_error(error, decode_span))?;
            let first = branches
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, decode_span))?;
            let position = branches.position();
            // Validate future rows before any condition can run effects, without
            // retaining their expression IDs.
            for branch in branches {
                branch.map_err(|error| indexed_error(error, decode_span))?;
            }
            (
                first.map(|(condition, body)| (condition.raw(), body.raw())),
                position,
            )
        };
        if let Some((condition, current_body)) = branch {
            self.push_expr(
                index,
                condition,
                span,
                FrameContinuation::IfExpr(Box::new(IfExprState {
                    instruction,
                    position,
                    current_body,
                    else_value,
                    span,
                    next,
                })),
            );
        } else {
            if self.evaluator.coverage.is_some() {
                self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, else_value, span)?;
            }
            self.push_expr(index, else_value, span, *next);
        }
        Ok(())
    }

    fn if_expr_condition_step(
        &mut self,
        index: usize,
        instruction: u32,
        position: IfExprPosition,
        else_value: u32,
        span: Span,
        next: Box<FrameContinuation>,
    ) -> Result<(), RuntimeError> {
        let branch = {
            let mut branches = expr_if_branches(&self.calls[index].execution, instruction, span)?;
            branches
                .resume(position)
                .map_err(|error| indexed_error(error, span))?;
            let branch = branches
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?;
            let position = branches.position();
            branch.map(|(condition, body)| (condition.raw(), body.raw(), position))
        };
        if let Some((condition, current_body, position)) = branch {
            self.push_expr(
                index,
                condition,
                span,
                FrameContinuation::IfExpr(Box::new(IfExprState {
                    instruction,
                    position,
                    current_body,
                    else_value,
                    span,
                    next,
                })),
            );
        } else {
            if self.evaluator.coverage.is_some() {
                self.evaluator.cover_expression_selection(&self.calls[index].execution, instruction, else_value, span)?;
            }
            self.push_expr(index, else_value, span, *next);
        }
        Ok(())
    }

    fn expr_pattern_if_branch_step(
        &self,
        index: usize,
        instruction: u32,
        position: ExprPatternIfPosition,
        span: Span,
    ) -> Result<(u32, ExprPatternIfPosition), RuntimeError> {
        let view = expr_pattern_if_view(&self.calls[index].execution, instruction, span)?;
        let super::ExprView::PatternIf { mut branches, .. } = view else {
            unreachable!("pattern-if instruction has a matching borrowed expression view");
        };
        branches
            .resume(position)
            .map_err(|error| indexed_error(error, span))?;
        let (_, value, _) = branches
            .next()
            .transpose()
            .map_err(|error| indexed_error(error, span))?
            .ok_or_else(|| {
                RuntimeError::new(
                    "indexed-ir",
                    "indexed IR verification failed: pattern-if cursor is exhausted",
                )
                .with_span(span)
            })?;
        Ok((value.raw(), branches.position()))
    }

    fn try_fast_pattern_if(
        &mut self,
        index: usize,
        instruction: u32,
        plan: &crate::runtime::eval::indexed::full::scalar_calls::FastPatternIf,
        span: Span,
    ) -> Result<bool, RuntimeError> {
        if plan.pattern_slots.len() > 16 {
            return Ok(false);
        }
        if self.evaluator.indexed_root_publication_pending() {
            self.evaluator.sync_indexed_root_slots(&mut self.calls[index].slots, span)?;
        }
        let regex = match &plan.regex {
            FastRegexSource::Prepared(regex) => Arc::clone(regex),
            FastRegexSource::Slot(slot) => match self.calls[index].slots.get(*slot) {
                Some(LoweredValue::Regex(value)) if !value.regex.is_backtracking() => Arc::clone(&value.regex),
                _ => return Ok(false),
            },
        };
        enum FastRegexText {
            Str(Arc<str>),
            View(crate::runtime::eval::LoweredStrView),
        }
        impl FastRegexText {
            fn as_str(&self) -> &str {
                match self {
                    Self::Str(text) => text,
                    Self::View(view) => view.as_str(),
                }
            }
        }
        let text = match self.calls[index].slots.get(plan.text_slot) {
            Some(LoweredValue::Str(text)) if text.len() <= UNPOLLED_MATCH_BYTES => FastRegexText::Str(Arc::clone(text)),
            Some(LoweredValue::StrView(view)) if view.as_str().len() <= UNPOLLED_MATCH_BYTES => FastRegexText::View(view.clone()),
            _ => return Ok(false),
        };
        let mut locs = regex.capture_locations();
        let mut captures = || regex.captures_read(&mut locs, text.as_str()).is_some() && locs.len() == plan.pattern_slots.len();
        let matched = if self.evaluator.trace_enabled || self.evaluator.profile.is_some() {
            self.evaluator.observe_fast_regex_captures(plan.method_span, captures)
        } else {
            captures()
        };
        if self.evaluator.coverage.is_some() {
            // The ordinary route also records the match synthesized for the
            // pattern condition, including its wildcard miss arm.
            let execution = &self.calls[index].execution;
            let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
            let StmtView::PatternIf { mut branches, .. } =
                StmtView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
            else {
                unreachable!("fast pattern plan belongs to a pattern-if statement");
            };
            let Some((condition, _, _)) = branches.next().transpose().map_err(|error| indexed_error(error, span))? else {
                unreachable!("fast pattern plan has one condition");
            };
            let (tag, payload) = indexed_value(execution.instruction_id(condition.raw()), span)?;
            let ExprView::MatchExpr { mut arms, .. } =
                ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
            else {
                unreachable!("fast pattern condition is a match expression");
            };
            let Some((_, _, selected)) = arms.nth(usize::from(!matched)).transpose().map_err(|error| indexed_error(error, span))? else {
                unreachable!("fast pattern condition has a match and a miss arm");
            };
            self.evaluator.cover_expression_selection(execution, condition.raw(), selected.raw(), span)?;
            self.cover_statement_if(index, instruction, matched.then_some(plan.body_block), span)?;
            #[cfg(test)]
            COVERED_FAST_PATTERN_IF.with(|counts| {
                let (hits, misses) = counts.get();
                counts.set((hits + usize::from(matched), misses + usize::from(!matched)));
            });
        }
        if matched {
            let slots = &mut self.calls[index].slots;
            for (group, target) in plan.pattern_slots.iter().enumerate() {
                if let Some(slot) = *target {
                    let matched = locs.get(group).map_or("", |(start, end)| &text.as_str()[start..end]);
                    slots[slot] = LoweredValue::Str(Arc::from(matched));
                }
            }
            self.open_pattern_scope(index, plan.captures.to_vec());
            self.push_statement_block(index, plan.body_block, span)?;
        }
        Ok(true)
    }

    fn try_step_for_stream_fast_pattern(
        &mut self,
        index: usize,
        span: Span,
    ) -> Result<Option<()>, RuntimeError> {
        let (line_slot, body_block) = match self.calls[index].work.last() {
            Some(FrameWork::ForStream(state)) => {
                if let Err(error) = self.evaluator.validate_stream_owner(&state.stream, span) {
                    self.pop_for_stream(index);
                    return Err(error);
                }
                let LoweredCompTarget::Slot(slot) = *state.target else {
                    return Ok(None);
                };
                (slot, state.body)
            }
            _ => return Ok(None),
        };
        if self.evaluator.indexed_root_binds(&self.calls[index].slots, line_slot) {
            return Ok(None);
        }
        let execution = self.calls[index].execution.thread_local();
        let Some(plan) = execution.single_block_fast_pattern_if(body_block) else {
            return Ok(None);
        };
        if plan.text_slot != line_slot || plan.pattern_slots.len() > 16 {
            return Ok(None);
        }
        let regex = match &plan.regex {
            FastRegexSource::Prepared(regex) => Arc::clone(regex),
            FastRegexSource::Slot(slot) => {
                if self.evaluator.indexed_root_publication_pending() {
                    self.evaluator.sync_indexed_root_slots(&mut self.calls[index].slots, span)?;
                }
                match self.calls[index].slots.get(*slot) {
                    Some(LoweredValue::Regex(value)) if !value.regex.is_backtracking() => Arc::clone(&value.regex),
                    _ => return Ok(None),
                }
            }
        };
        // Decode the observation sites only for a covered scan. The plan
        // already admits exactly one pattern-if with a two-arm match.
        let covered_spans = if self.evaluator.coverage.is_some() {
            let mut statements = execution.statement_block_view(body_block)
                .map_err(|error| indexed_error(error, span))?;
            let statement = statements.next().transpose().map_err(|error| indexed_error(error, span))?
                .expect("fast pattern loop has one statement").raw();
            let (tag, payload) = indexed_value(execution.instruction_id(statement), span)?;
            let StmtView::PatternIf { mut branches, .. } =
                StmtView::decode(&execution, tag, payload).map_err(|error| indexed_error(error, span))?
            else {
                unreachable!("fast pattern loop has a pattern-if statement");
            };
            let (condition, _, _) = branches.next().transpose().map_err(|error| indexed_error(error, span))?
                .expect("fast pattern loop has one condition");
            let (tag, payload) = indexed_value(execution.instruction_id(condition.raw()), span)?;
            let ExprView::MatchExpr { span: match_span, .. } =
                ExprView::decode(&execution, tag, payload).map_err(|error| indexed_error(error, span))?
            else {
                unreachable!("fast pattern condition is a match expression");
            };
            Some((execution.statement_span(statement), match_span))
        } else {
            None
        };
        let mut locs = regex.capture_locations();
        let expected_groups = plan.pattern_slots.len();
        let mut ranges: [Option<(usize, usize)>; 16] = [None; 16];
        loop {
            let mut long_line = false;
            let mut captures = |line: &str| {
                if covered_spans.is_none() && line.len() > UNPOLLED_MATCH_BYTES {
                    long_line = true;
                    return true;
                }
                if regex.captures_read(&mut locs, line).is_some()
                    && locs.len() == expected_groups
                {
                    for (i, slot) in plan.pattern_slots.iter().enumerate() {
                        if slot.is_some() {
                            ranges[i] = locs.get(i);
                        }
                    }
                    true
                } else {
                    false
                }
            };
            let evaluator = &mut *self.evaluator;
            let Some(FrameWork::ForStream(state)) = self.calls[index].work.last() else {
                unreachable!("stream loop work is on top");
            };
            let mut hits = 0u64;
            let mut misses = 0u64;
            let step = if covered_spans.is_some() {
                state.stream.scan_lines_matching(span, 1024, &mut |line| {
                    let matched = if evaluator.trace_enabled || evaluator.profile.is_some() {
                        evaluator.observe_fast_regex_captures(plan.method_span, || captures(line))
                    } else {
                        captures(line)
                    };
                    if matched { hits += 1; } else { misses += 1; }
                    matched
                })
            } else if evaluator.trace_enabled || evaluator.profile.is_some() {
                state.stream.scan_lines_matching(span, 1024, &mut |line| {
                    evaluator.observe_fast_regex_captures(plan.method_span, || captures(line))
                })
            } else {
                state.stream.scan_lines_matching(span, 1024, &mut captures)
            };
            if let Some((statement_span, match_span)) = covered_spans {
                #[cfg(test)]
                COVERED_STREAM_PATTERN_SCAN.with(|counts| {
                    let mut counts_value = counts.get();
                    counts_value[0] += hits;
                    counts_value[1] += misses;
                    match &step {
                        Some(Ok(crate::runtime::value::LineScanStep::More)) => counts_value[2] += 1,
                        Some(Ok(crate::runtime::value::LineScanStep::Eof)) => counts_value[3] += 1,
                        Some(Err(_)) => counts_value[4] += 1,
                        None => counts_value[5] += 1,
                        Some(Ok(crate::runtime::value::LineScanStep::Matched(_))) => {}
                    }
                    counts.set(counts_value);
                });
                // The matcher sees only valid consumed lines, including
                // misses before a later failed pull. Empty or failed pulls
                // before the first line have no if/match observations.
                let coverage = evaluator.coverage.as_ref().expect("covered scan retains coverage");
                let sources = execution.sources();
                let total = hits + misses;
                debug_assert!(step.is_some() || total == 0, "declined scans do not consume lines");
                if step.is_some() && total != 0 {
                    coverage_count(coverage, sources, span, Some(CoverageOutcome::Loop(true)), total);
                    coverage_count(coverage, sources, span, Some(CoverageOutcome::Loop(false)), 0);
                    if let Some(statement_span) = statement_span {
                        coverage_count(coverage, sources, statement_span, None, total);
                        coverage_count(coverage, sources, statement_span, Some(CoverageOutcome::IfArm(0)), hits);
                        coverage_count(coverage, sources, statement_span, Some(CoverageOutcome::IfElse), misses);
                    }
                    coverage_count(coverage, sources, match_span, Some(CoverageOutcome::MatchArm(0)), hits);
                    coverage_count(coverage, sources, match_span, Some(CoverageOutcome::MatchArm(1)), misses);
                }
                if matches!(&step, Some(Ok(crate::runtime::value::LineScanStep::Eof))) {
                    coverage_count(coverage, sources, span, Some(CoverageOutcome::Loop(true)), 0);
                    coverage_count(coverage, sources, span, Some(CoverageOutcome::Loop(false)), 1);
                }
            }
            let Some(result) = step else {
                return Ok(None);
            };
            match result {
                Ok(crate::runtime::value::LineScanStep::Eof) => {
                    self.pop_for_stream(index);
                    return Ok(Some(()));
                }
                Ok(crate::runtime::value::LineScanStep::More) => {
                    if let Err(error) = self.evaluator.service_pending_signal(span) {
                        self.pop_for_stream(index);
                        return Err(error);
                    }
                    if self.evaluator.shutting_down() {
                        let mut state = self.pop_for_stream(index);
                        self.cancel_stream_with_bindings(index, &mut state.stream, span)?;
                        return Ok(Some(()));
                    }
                }
                Ok(crate::runtime::value::LineScanStep::Matched(line)) => {
                    if long_line {
                        let found = self.evaluator.interruptible_search(span, |interrupt| regex.try_captures_read(&mut locs, &line, interrupt));
                        match found {
                            Ok(found) if found.is_none() || locs.len() != expected_groups => continue,
                            Ok(_) => for (group, range) in ranges.iter_mut().enumerate().take(expected_groups) { *range = locs.get(group); },
                            Err(error) => {
                                self.pop_for_stream(index);
                                return Err(error);
                            }
                        }
                    }
                    let slots = &mut self.calls[index].slots;
                    slots[line_slot] = LoweredValue::Str(Arc::clone(&line));
                    for (group, target) in plan.pattern_slots.iter().enumerate() {
                        if let Some(slot) = *target {
                            let matched = ranges[group]
                                .map_or("", |(start, end)| &line[start..end]);
                            slots[slot] = LoweredValue::Str(Arc::from(matched));
                        }
                    }
                    self.open_pattern_scope(index, plan.captures.to_vec());
                    self.push_statement_block(index, plan.body_block, span)?;
                    return Ok(Some(()));
                }
                Err(error) => {
                    self.pop_for_stream(index);
                    return Err(error);
                }
            }
        }
    }

    fn try_inline_single_pattern_if(
        &mut self,
        index: usize,
        condition: u32,
        body: u32,
        captures: ListView<'_, usize>,
        span: Span,
    ) -> Result<Option<bool>, RuntimeError> {
        let execution = self.calls[index].execution.thread_local();
        let (cond_tag, cond_payload) = indexed_value(execution.instruction_id(condition), span)?;
        if cond_tag != FullTag::ExprMatch
            || !self.expr_wrappers(index, condition, span)?.is_empty()
        {
            return Ok(None);
        }
        let (subject, mut arms, match_span) =
            decode_match_expr(&execution, cond_tag, cond_payload, span)?;
        if arms.len() != 2 {
            return Ok(None);
        }
        let Some((pat0, guard0, body0)) =
            arms.next().transpose().map_err(|error| indexed_error(error, match_span))?
        else {
            return Ok(None);
        };
        let Some((pat1, guard1, body1)) =
            arms.next().transpose().map_err(|error| indexed_error(error, match_span))?
        else {
            return Ok(None);
        };
        if guard0.is_some() || guard1.is_some() {
            return Ok(None);
        }
        let (b0_tag, b0_payload) = indexed_value(execution.instruction_id(body0.raw()), match_span)?;
        let (b1_tag, b1_payload) = indexed_value(execution.instruction_id(body1.raw()), match_span)?;
        if b0_tag != FullTag::ExprBool || b1_tag != FullTag::ExprBool {
            return Ok(None);
        }
        let ExprView::Bool(true) = ExprView::decode(&execution, b0_tag, b0_payload)
            .map_err(|error| indexed_error(error, match_span))?
        else {
            return Ok(None);
        };
        let ExprView::Bool(false) = ExprView::decode(&execution, b1_tag, b1_payload)
            .map_err(|error| indexed_error(error, match_span))?
        else {
            return Ok(None);
        };
        let (p1_tag, _) = execution.pattern(pat1.raw()).map_err(|error| indexed_error(error, match_span))?;
        if p1_tag != crate::runtime::eval::indexed::full::FullPatternTag::Wildcard {
            return Ok(None);
        }
        if !self.can_eval_inline_expr(index, subject, 4) {
            return Ok(None);
        }
        let subject_is_pure_method = {
            let (stag, spayload) = indexed_value(execution.instruction_id(subject), match_span)?;
            if stag == FullTag::ExprMethod {
                if let Ok(ExprView::Method { receiver, .. }) = ExprView::decode(&execution, stag, spayload) {
                    if let Ok((rtag, _)) = execution.instruction_id(receiver.raw())
                        && matches!(
                            rtag,
                            FullTag::ExprPreparedRegex
                                | FullTag::ExprStr
                                | FullTag::ExprBytes
                                | FullTag::ExprInt
                                | FullTag::ExprUInt
                                | FullTag::ExprFloat
                                | FullTag::ExprDuration
                                | FullTag::ExprBool
                                | FullTag::ExprPreparedConstant
                        )
                    {
                        true
                    } else if let Ok(Some(slot)) = indexed_slot_read(&execution, receiver.raw(), match_span) {
                        matches!(
                            self.calls[index].slots.get(slot),
                            Some(
                                LoweredValue::Regex(_)
                                    | LoweredValue::Str(_)
                                    | LoweredValue::StrView(_)
                                    | LoweredValue::Bytes(_)
                                    | LoweredValue::Int(_)
                                    | LoweredValue::Float(_)
                                    | LoweredValue::Duration(_)
                                    | LoweredValue::Bool(_)
                                    | LoweredValue::List(_)
                                    | LoweredValue::SharedList(_)
                                    | LoweredValue::Map(_)
                                    | LoweredValue::Record(_)
                                    | LoweredValue::RecordVec(_)
                                    | LoweredValue::Set(_)
                            )
                        )
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                execution.is_in_place(subject)
            }
        };
        if !subject_is_pure_method {
            return Ok(None);
        }
        let matched_value = match self.eval_inline_child(index, subject, match_span)? {
            InlineOperand::Value(v) => v,
            InlineOperand::Escaped => return Ok(Some(true)),
            InlineOperand::Pending => return Ok(None),
        };
        if matches!(matched_value, LoweredValue::ResultErr(_)) {
            self.evaluator.pending_traceback = None;
        }
        let matched = {
            let call = &mut self.calls[index];
            Evaluator::indexed_pattern_matches(
                &call.execution,
                pat0.raw(),
                &matched_value,
                &mut call.slots,
                match_span,
            )?
        };
        if matched {
            let captures = captures
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| indexed_error(error, span))?;
            self.open_pattern_scope(index, captures);
            self.push_statement_block(index, body, span)?;
        }
        Ok(Some(true))
    }

    fn start_pattern_branch(
        &mut self,
        index: usize,
        instruction: u32,
        position: StatementPatternIfPosition,
        else_body: Option<u32>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let (branch, position) = statement_pattern_if_branch(
            &self.calls[index].execution,
            instruction,
            position,
            span,
        )?;
        let Some((condition, body, captures)) = branch else {
            if self.evaluator.coverage.is_some() { self.cover_statement_if(index, instruction, else_body, span)?; }
            return match else_body {
                Some(body) => self.push_statement_block(index, body, span),
                None => Ok(()),
            };
        };
        self.open_pattern_scope(index, captures);
        self.push_expr(
            index,
            condition,
            span,
            FrameContinuation::PatternIf(Box::new(PatternIfState {
                instruction,
                position,
                body,
                else_body,
                span,
            })),
        );
        Ok(())
    }

    #[inline(never)]
    fn push_statement_block(
        &mut self,
        index: usize,
        body: u32,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let cursor = StatementCursor::block(&self.calls[index].execution, body, span)?;
        self.push_block_record(index, cursor);
        Ok(())
    }

    /// Opens a block scope with its defer boundary and pushes the block's
    /// statement record.
    #[inline(always)]
    fn push_block_record(&mut self, index: usize, cursor: StatementCursor) {
        let scope_id = self.evaluator.enter_owned_host_scope();
        let defer_offset = self.calls[index].defers.len();
        if self.calls[index].block_scopes.capacity() == 0 {
            let call = &mut self.calls[index];
            (call.block_scopes, call.block_defer_offsets) =
                self.evaluator.frame_scratch.take_block_stacks();
        }
        self.calls[index].block_scopes.push(scope_id);
        self.calls[index].block_defer_offsets.push(defer_offset);
        self.calls[index].work.push(FrameWork::Statements {
            cursor,
            complete_call: false,
            scope_id: Some(scope_id),
        });
    }

    /// Closes a block scope and runs the deferred actions it registered.
    /// `leaves_with_error` is whether control is leaving the block with an
    /// error, which is when its `errdefer` actions run.
    fn exit_block_scope(
        &mut self,
        index: usize,
        scope_id: u64,
        leaves_with_error: bool,
        include_work_contexts: bool,
        disposition: CleanupFailureResources,
    ) -> Result<(), RuntimeError> {
        let defer_offset = self.calls[index]
            .block_defer_offsets
            .pop()
            .expect("live block owns a defer boundary");
        let during_discard = matches!(
            self.calls[index].work.last(),
            Some(FrameWork::Discard(_))
        );
        if self.calls[index].defers.len() == defer_offset {
            let popped = self.calls[index].block_scopes.pop();
            debug_assert_eq!(popped, Some(scope_id));
            let result = self.evaluator.exit_owned_host_scope(scope_id);
            if during_discard {
                let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                    unreachable!("discarded block scope resumes its discard cursor");
                };
                if let Err(error) = result {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        self.calls[index].work.push(FrameWork::Discard(state));
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    self.record_discard_error(&mut state, error, traceback);
                }
                self.calls[index].work.push(FrameWork::Discard(state));
                return Ok(());
            }
            return result;
        }
        let defers = self.calls[index].defers.split_off(defer_offset);
        // Values leaving the block moved their handles outward before this
        // exit, so what the block still owns is dropped, and is released
        // before the block's deferred actions run.
        let released = if self.evaluator.current_scope_id() == scope_id {
            self.evaluator.release_owned_host_resources(scope_id)
        } else {
            Ok(())
        };
        let cleanup_contexts = self.collect_cleanup_contexts();
        let group = CleanupGroup {
            next_defer: defers.len(),
            defers,
            leaves_with_error,
            failures: CleanupFailures::default(),
            primary_error: None,
            primary_traceback: self.evaluator.pending_traceback.take(),
            released: released.err(),
            cleanup_contexts,
            call_span: self.calls[index].call_span,
            resume: CleanupGroupResume::Block {
                scope_id,
                disposition,
                during_discard,
                include_work_contexts,
            },
        };
        self.calls[index]
            .work
            .push(FrameWork::CleanupGroup(Box::new(group)));
        Ok(())
    }

    /// Whether what is unwinding the frames is `exit 0`. The script is ending
    /// in success, so the scopes it unwinds do not leave with an error and
    /// their `errdefer` actions stay skipped; a nonzero `exit`, a failure, and
    /// a cancellation are errors to them, and so is `exit 0` once a signal hook
    /// has failed.
    fn unwinding_successful_exit(&self) -> bool {
        self.pending_error
            .as_ref()
            .and_then(|error| error.abort.as_ref())
            .is_some_and(|signal| signal.status == 0)
            && !self.evaluator.signal_state.hook_failed()
    }

    fn discard_work_from(&mut self, index: usize, keep: usize) -> Result<(), RuntimeError> {
        self.schedule_discard(index, keep, false, DiscardResume::Continue);
        Ok(())
    }

    fn schedule_discard(
        &mut self,
        index: usize,
        keep: usize,
        primary_failed: bool,
        resume: DiscardResume,
    ) {
        if self.calls[index].work.len() <= keep && matches!(resume, DiscardResume::Continue) {
            return;
        }
        let primary_is_error = primary_failed && !self.unwinding_successful_exit();
        let primary_error = if matches!(resume, DiscardResume::UnwindError { .. }) {
            self.pending_error.take()
        } else {
            None
        };
        let primary_traceback = self.evaluator.pending_traceback.take();
        let contexts = self.collect_cleanup_contexts();
        let previous_cleanup_contexts = std::mem::replace(
            &mut self.evaluator.cleanup_error_contexts,
            contexts,
        );
        let context_scopes = self.calls[index].work[keep..]
            .iter()
            .filter(|work| work.is_context_scope())
            .count();
        let next_to_discard = self.calls[index].work.len();
        self.calls[index].work.push(FrameWork::Discard(Box::new(DiscardState {
            keep,
            next_to_discard,
            primary_failed,
            primary_is_error,
            context_scopes,
            primary_error,
            primary_traceback,
            failures: CleanupFailures::default(),
            previous_cleanup_contexts,
            resume,
        })));
    }

    fn record_discard_error(
        &mut self,
        state: &mut DiscardState,
        error: RuntimeError,
        traceback: Option<Traceback>,
    ) {
        if let Some(secondary) = state.failures.record(error, traceback) {
            self.evaluator.report_cleanup_error(&secondary, self.calls.last().map_or_else(
                crate::runtime::eval::zero_span,
                |call| call.call_span,
            ));
        }
        self.evaluator.pending_traceback = None;
    }

    fn step_discard(&mut self, index: usize) -> Result<(), RuntimeError> {
        let Some(FrameWork::Discard(state)) = self.calls[index].work.pop() else {
            unreachable!("discard cursor is stepped in place");
        };
        let mut state = *state;
        state.next_to_discard = self.calls[index].work.len();
        if state.next_to_discard <= state.keep {
            return self.finish_discard(index, state);
        }
        if !state.primary_failed
            && state.context_scopes > 0
            && state
                .failures
                .peek().map(|(error, _)| error)
                .is_some_and(Evaluator::context_scope_runtime_error_escapes)
        {
            self.evaluator.pending_traceback = None;
            state.failures.take();
            state.failures.record(
                RuntimeError::new(
                    "context-scope-escape",
                    "a live producer or host handle cannot escape a restored context",
                )
                .with_span(self.calls[index].call_span), None,
            );
        }
        let work = self.calls[index]
            .work
            .pop()
            .expect("discard cursor has work above its boundary");
        state.next_to_discard = self.calls[index].work.len();
        match work {
            FrameWork::ClearSlots(slots) => {
                for slot in slots {
                    self.calls[index].slots[slot] = LoweredValue::Unit;
                }
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
            }
            FrameWork::ExpressionBoundary(boxed) if matches!(boxed.policy, ExpressionBoundaryPolicy::Context(_)) => {
                let ExpressionBoundaryPolicy::Context(context) = boxed.policy else { unreachable!() };
                self.open_context_boundaries = self.open_context_boundaries.saturating_sub(1);
                self.evaluator.cleanup_error_contexts.pop();
                if let Some(error) = state.primary_error.take() {
                    state.primary_error = Some(contextualize_runtime_error(error, context.clone()));
                }
                if let Some((error, traceback)) = state.failures.take() {
                    state.failures.record(contextualize_runtime_error(error, context.clone()), traceback);
                }
                if let Some(error) = state.primary_error.as_ref()
                    && let Some(traceback) = &mut state.primary_traceback
                {
                    traceback.error = crate::trace::TraceError::from_runtime_error(error);
                }
                if let Some((error, Some(traceback))) = state.failures.peek_mut()
                {
                    traceback.error = crate::trace::TraceError::from_runtime_error(error);
                }
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
            }
            FrameWork::ExpressionBoundary(boxed) if matches!(boxed.policy, ExpressionBoundaryPolicy::Scope(_)) => {
                let ExpressionBoundaryPolicy::Scope(restore) = boxed.policy else { unreachable!() };
                state.context_scopes = state.context_scopes.saturating_sub(1);
                self.evaluator.restore_indexed_context_scope(restore);
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
            }
            FrameWork::CompCleanup(streams) => {
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                if let Err(error) = self.cleanup_comp_streams(index, streams) {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discard cursor follows comprehension cleanup");
                    };
                    self.record_discard_error(&mut state, error, traceback);
                    self.calls[index].work.push(FrameWork::Discard(state));
                }
            }
            FrameWork::Statements {
                scope_id,
                ..
            } => {
                let Some(scope_id) = scope_id else {
                    self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                    return Ok(());
                };
                if !state.primary_failed
                    && let Some((error, _)) = state.failures.peek()
                    && error.abort.is_none()
                    && error.propagated
                {
                    let parent = self.evaluator.parent_owned_host_scope();
                    self.evaluator
                        .transfer_owned_host_resources_in_runtime_error(error, parent);
                }
                let disposition = if state.primary_failed || state.failures.peek().is_some() {
                    CleanupFailureResources::Release
                } else if state.context_scopes > 0 {
                    CleanupFailureResources::RejectContextEscape
                } else {
                    CleanupFailureResources::Retain
                };
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                self.exit_block_scope(
                    index,
                    scope_id,
                    self.calls[index]
                        .work
                        .iter()
                        .rev()
                        .find_map(|work| match work {
                            FrameWork::Discard(state) => Some(
                                state.primary_is_error || state.failures.peek().is_some(),
                            ),
                            _ => None,
                        })
                        .unwrap_or(false),
                    false,
                    disposition,
                )?;
            }
            FrameWork::ForStream(work) => { let WorkForStreamState {
                mut stream, span, ..
            } = work; {
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                if let Err(error) = self.cancel_stream_with_bindings(index, &mut stream, span) {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discard cursor follows stream cancellation");
                    };
                    self.record_discard_error(&mut state, error, traceback);
                    self.calls[index].work.push(FrameWork::Discard(state));
                }
            } }
            FrameWork::ForWorkList(mut work) => {
                let span = work.span;
                work.list.abandon(self.evaluator);
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                if let Err(error) = self.cancel_stream_with_bindings(index, work.list.queue_mut(), span) {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discard cursor follows work-list cancellation");
                    };
                    self.record_discard_error(&mut state, error, traceback);
                    self.calls[index].work.push(FrameWork::Discard(state));
                }
            }
            FrameWork::ForPipeline {
                mut pipeline, span, ..
            } => {
                let pending = state
                    .primary_error
                    .as_ref()
                    .or(self.pending_error.as_ref())
                    .cloned();
                let result = self.with_caller_bindings(index, span, |evaluator| {
                    pipeline.finish(evaluator, pending.as_ref())
                });
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                if let Err(error) = result {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discard cursor follows pipeline cleanup");
                    };
                    self.record_discard_error(&mut state, error, traceback);
                    self.calls[index].work.push(FrameWork::Discard(state));
                }
            }
            FrameWork::StageValue(boxed) => { let WorkStageValueState {
                mut pipeline, span, ..
            } = *boxed; {
                let pending = state
                    .primary_error
                    .as_ref()
                    .or(self.pending_error.as_ref())
                    .cloned();
                let result = self.with_caller_bindings(index, span, |evaluator| {
                    pipeline.finish(evaluator, pending.as_ref())
                });
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                if let Err(error) = result {
                    if error.abort.as_ref().is_some_and(|signal| signal.force) {
                        return Err(error);
                    }
                    let traceback = self.evaluator.pending_traceback.take();
                    let Some(FrameWork::Discard(mut state)) = self.calls[index].work.pop() else {
                        unreachable!("discard cursor follows stage cleanup");
                    };
                    self.record_discard_error(&mut state, error, traceback);
                    self.calls[index].work.push(FrameWork::Discard(state));
                }
            } }
            FrameWork::CleanupBoundary(guard) => {
                let cleanup_contexts = self.restore_cleanup_action_guard(guard);
                if let Some(FrameWork::CleanupGroup(group)) = self.calls[index].work.last_mut() {
                    group.cleanup_contexts = cleanup_contexts;
                }
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
            }
            FrameWork::CleanupGroup(_) => {
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
                return Err(RuntimeError::new(
                    "internal-cleanup",
                    "discard reached an active cleanup group",
                )
                .with_span(self.calls[index].call_span));
            }
            other => {
                drop(other);
                self.calls[index].work.push(FrameWork::Discard(Box::new(state)));
            }
        }
        Ok(())
    }

    fn finish_discard(&mut self, index: usize, mut state: DiscardState) -> Result<(), RuntimeError> {
        let report_contexts = self.evaluator.cleanup_error_contexts.clone();
        let report_span = self.calls[index].call_span;
        let (cleanup_error, mut first_traceback) = state.failures.take().map_or((None, None), |(e, t)| (Some(e), t));
        if let Some(error) = cleanup_error {
            let force = forced(&error);
            let complete_call_leaves_with_error = match &state.resume {
                DiscardResume::CompleteCall { flow, .. } if !force => self.checked_flow_leaves_with_error(index, flow)?,
                _ => false,
            };
            let primary_fails = !force && match &state.resume {
                DiscardResume::CapturedPropagation { .. } => state.primary_failed,
                DiscardResume::CleanupFlow { .. } | DiscardResume::UnwindError { .. } => true,
                DiscardResume::CompleteCall { .. } => state.primary_failed || complete_call_leaves_with_error,
                _ => false,
            };
            match cleanup_disposition(force, primary_fails) {
                Disposition::Raise => {
                    self.evaluator.cleanup_error_contexts = state.previous_cleanup_contexts;
                    self.evaluator.pending_traceback = first_traceback.take();
                    return Err(error);
                }
                Disposition::ReportSecondary => self.report_cleanup_error_with_contexts(&error, report_span, &report_contexts),
                Disposition::Surface => {
                    self.evaluator.cleanup_error_contexts = state.previous_cleanup_contexts;
                    self.evaluator.pending_traceback = first_traceback.take();
                    let mut error = error;
                    if error.propagated { error.enclosing_result = error.abort.is_none(); }
                    return Err(error);
                }
            }
        }
        let first_traceback = first_traceback.take();
        self.evaluator.cleanup_error_contexts = state.previous_cleanup_contexts;
        match state.resume {
            DiscardResume::Continue => {
                self.evaluator.pending_traceback = first_traceback;
                Ok(())
            }
            DiscardResume::ExpressionValue { boundary, value } => {
                debug_assert_eq!(self.calls[index].work.len(), boundary + 1);
                let Some(FrameWork::ExpressionBoundary(boxed)) =
                    self.calls[index].work.pop()
                else {
                    unreachable!("expression discard retains its boundary");
                };
                let WorkExpressionBoundaryState { policy, next } = *boxed;
                let value = match policy {
                    ExpressionBoundaryPolicy::Capture { .. } => {
                        LoweredValue::ResultOk(Box::new(value))
                    }
                    ExpressionBoundaryPolicy::Scope(restore) => {
                        self.evaluator.restore_indexed_context_scope(restore);
                        lowered_result_ok(value)
                    }
                    ExpressionBoundaryPolicy::Retry(retry) => {
                        return self.finish_retry_attempt(index, retry, value, next);
                    }
                    _ => value,
                };
                self.evaluator.pending_traceback = None;
                self.push_value(index, FrameValue::Value(value), next);
                Ok(())
            }
            DiscardResume::CapturedPropagation {
                boundary,
                flow,
                contexts,
            } => {
                debug_assert_eq!(self.calls[index].work.len(), boundary + 1);
                let Some(FrameWork::ExpressionBoundary(boxed)) =
                    self.calls[index].work.pop()
                else {
                    unreachable!("captured propagation retains its boundary");
                };
                let WorkExpressionBoundaryState { policy, next } = *boxed;
                let StmtFlow::Propagate(value) = flow else {
                    unreachable!("captured propagation retains an error flow");
                };
                let normalize_error_payload = match &policy {
                    ExpressionBoundaryPolicy::Capture { normalize_error_payload } => *normalize_error_payload,
                    ExpressionBoundaryPolicy::Retry(retry) => retry.normalize_error_payload,
                    _ => false,
                };
                let error_span = state
                    .primary_traceback
                    .as_ref()
                    .and_then(|traceback| traceback.failing_span)
                    .unwrap_or(self.calls[index].call_span);
                let value = if normalize_error_payload {
                    super::super::normalize_inferred_result_error(
                        value,
                        error_span,
                        &mut state.primary_traceback,
                    )
                } else {
                    value
                };
                let value = contexts
                    .into_iter()
                    .fold(value, contextualize_propagation);
                if let ExpressionBoundaryPolicy::Retry(retry) = policy {
                    let error = match value {
                        LoweredValue::ResultErr(error) => *error,
                        other => other.into_value(),
                    };
                    let mut traceback = state.primary_traceback.take();
                    if let Some(traceback) = traceback.as_mut() {
                        traceback.error = crate::trace::TraceError::from_value(&error);
                    }
                    return self.fail_retry_attempt(
                        index,
                        retry,
                        error,
                        traceback,
                        next,
                    );
                }
                self.evaluator.pending_traceback = None;
                self.push_value(index, FrameValue::Value(value), next);
                Ok(())
            }
            DiscardResume::CleanupFlow {
                boundary,
                flow,
                contexts,
            } => {
                debug_assert_eq!(self.calls[index].work.len(), boundary + 1);
                let Some(FrameWork::CleanupBoundary(guard)) = self.calls[index].work.pop() else {
                    unreachable!("deferred flow retains its action boundary");
                };
                let Some(FrameWork::CleanupGroup(group)) = self.calls[index].work.pop() else {
                    unreachable!("deferred flow boundary retains its cleanup group");
                };
                let cleanup_contexts = self.restore_cleanup_action_guard(guard);
                let mut group = group;
                group.cleanup_contexts = cleanup_contexts;
                self.evaluator.pending_traceback = state.primary_traceback.take();
                let flow = match flow {
                    StmtFlow::Propagate(value) => {
                        let value = contexts
                            .into_iter()
                            .fold(value, contextualize_propagation);
                        update_context_traceback(self.evaluator, &value);
                        StmtFlow::Propagate(value)
                    }
                    flow => flow,
                };
                self.evaluator.pending_value_block_flow.take();
                let span = group.call_span;
                match self.evaluator.normalize_indexed_deferred_result(
                    ControlFlow::Continue(LoweredValue::Unit),
                    Some(flow),
                    span,
                ) {
                    Ok(()) => {
                        self.evaluator.pending_traceback = None;
                        self.calls[index].work.push(FrameWork::CleanupGroup(group));
                    }
                    Err(error) => {
                        let traceback = self.evaluator.pending_traceback.take();
                        self.record_cleanup_action_failure(group, error, traceback);
                    }
                }
                Ok(())
            }
            DiscardResume::CompleteCall { mut flow, contexts } => {
                if let StmtFlow::Propagate(value) = flow {
                    flow = StmtFlow::Propagate(
                        contexts.into_iter().fold(value, contextualize_propagation),
                    );
                }
                self.evaluator.pending_traceback = state
                    .primary_traceback
                    .take()
                    .or(first_traceback);
                if let StmtFlow::Propagate(value) = &flow {
                    update_context_traceback(self.evaluator, value);
                }
                if self.calls[index].defers.is_empty() {
                    self.finish_call_with_cleanup_contexts(index, flow, &[])
                } else {
                    if !matches!(flow, StmtFlow::Propagate(_)) {
                        self.check_statement_interruptions(self.calls[index].call_span)?;
                    }
                    self.calls[index].work.push(FrameWork::Finish(flow));
                    Ok(())
                }
            }
            DiscardResume::UnwindError { boundary } => {
                let error = state
                    .primary_error
                    .take()
                    .expect("error discard retains its pending error");
                self.pending_error = Some(error);
                self.evaluator.pending_traceback = state
                    .primary_traceback
                    .take()
                    .or(first_traceback);
                if let Some(boundary) = boundary {
                    if matches!(
                        self.calls[index].work.get(boundary),
                        Some(FrameWork::CleanupBoundary(_))
                    ) {
                        let Some(FrameWork::CleanupBoundary(guard)) =
                            self.calls[index].work.pop()
                        else {
                            unreachable!("cleanup failure retains its action boundary");
                        };
                        let cleanup_contexts = self.restore_cleanup_action_guard(guard);
                        let error = self.pending_error.take().expect("callback error");
                        let traceback = self.evaluator.pending_traceback.take();
                        self.evaluator.pending_value_block_flow.take();
                        let Some(FrameWork::CleanupGroup(group)) =
                            self.calls[index].work.pop()
                        else {
                            unreachable!("cleanup action boundary retains its group");
                        };
                        let mut group = group;
                        group.cleanup_contexts = cleanup_contexts;
                        self.record_cleanup_action_failure(group, error, traceback);
                        return Ok(());
                    }
                    let Some(FrameWork::ExpressionBoundary(boxed)) =
                        self.calls[index].work.pop()
                    else {
                        unreachable!("error discard retains its expression boundary");
                    };
                    let WorkExpressionBoundaryState { policy, next } = *boxed;
                    let error = self.pending_error.take().expect("checked indexed frame failure");
                    let value = match policy {
                        ExpressionBoundaryPolicy::Scope(
                            super::ContextScopeRestore::Within { id },
                        ) => lowered_result_err_value(self.evaluator.finish_within_timeout(id)),
                        ExpressionBoundaryPolicy::Retry(retry) => {
                            return self.finish_retry_attempt(
                                index,
                                retry,
                                capture_checked_error(error)?,
                                next,
                            );
                        }
                        _ => capture_checked_error(error)?,
                    };
                    self.evaluator.pending_traceback = None;
                    self.push_value(index, FrameValue::Value(value), next);
                    Ok(())
                } else {
                    self.calls[index].work.push(FrameWork::FinishError);
                    Ok(())
                }
            }
        }
    }

}

fn flow_leaves_with_error(
    flow: &StmtFlow,
    return_kind: Option<LoweredReturnKind>,
) -> bool {
    matches!(flow, StmtFlow::Propagate(_))
        || (return_kind != Some(LoweredReturnKind::Plain(LoweredType::Any))
            && matches!(flow, StmtFlow::Return(LoweredValue::ResultErr(_))))
}

fn cleanup_call_scopes(
    evaluator: &mut Evaluator,
    call: &mut CallFrame<'_>,
) -> Result<(), RuntimeError> {
    let mut failures = CleanupFailures::default();
    while let Some(scope_id) = call.block_scopes.pop() {
        if let Err(error) = evaluator.exit_owned_host_scope(scope_id)
            && let Some(secondary) = failures.record(error, None)
        {
            evaluator.report_cleanup_error(&secondary, call.call_span);
        }
    }
    if call.owns_scope()
        && let Err(error) = evaluator.exit_owned_host_scope(call.scope_id)
        && let Some(secondary) = failures.record(error, None)
    {
        evaluator.report_cleanup_error(&secondary, call.call_span);
    }
    failures.take().map_or(Ok(()), |(error, _)| Err(error))
}

fn contextualize_propagation(
    value: LoweredValue,
    context: crate::runtime::value::ErrorContext,
) -> LoweredValue {
    match value {
        LoweredValue::ResultErr(error) => LoweredValue::ResultErr(Box::new(
            crate::runtime::eval::add_error_context(*error, context),
        )),
        other => LoweredValue::Error(Box::new(crate::runtime::eval::add_error_context(
            other.into_value(),
            context,
        ))),
    }
}

fn contextualize_runtime_error(
    error: RuntimeError,
    context: crate::runtime::value::ErrorContext,
) -> RuntimeError {
    if error.abort.is_some() {
        return error;
    }
    let crate::runtime::value::Value::Error(error) = crate::runtime::eval::add_error_context(
        crate::runtime::value::Value::Error(Box::new(error)),
        context,
    ) else {
        unreachable!()
    };
    *error
}

fn update_context_traceback(evaluator: &mut Evaluator, value: &LoweredValue) {
    if let Some(traceback) = &mut evaluator.pending_traceback {
        let error = match value {
            LoweredValue::ResultErr(error) | LoweredValue::Error(error) => error.as_ref(),
            _ => return,
        };
        traceback.error = crate::trace::TraceError::from_value(error);
    }
}

#[cfg(test)]
thread_local! {
    static COVERED_FAST_PATTERN_IF: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    // Hits, misses, batch boundaries, EOF, pull errors, unsupported fallbacks.
    static COVERED_STREAM_PATTERN_SCAN: std::cell::Cell<[u64; 6]> = const { std::cell::Cell::new([0; 6]) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::route_witness::{RouteWitnessRoute, RouteWitnessSink};
    use crate::runtime::value::{ScriptStream, ScriptStreamState, ScriptStreamStep, Value};
    use crate::source::SourceMap;
    use crate::syntax::parser::Parser;

    #[test]
    fn frame_continuation_size() {
        assert!(std::mem::size_of::<FrameContinuation>() <= 112);
    }

    #[test]
    fn frame_work_size() {
        assert!(std::mem::size_of::<FrameWork>() <= 152);
    }

    #[test]
    fn call_frame_size() {
        assert!(std::mem::size_of::<CallFrame<'_>>() <= 320);
    }

    #[test]
    fn nested_calls_keep_argument_positions_and_defaults() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure zero() -> Int { 5 }\npure pair(a: Int, b: Int = 7) -> Int { a * 10 + b }\npure main() -> Int { pair(pair(zero()), pair(1, 2)) }\n";
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("call-arguments.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let function = parsed.arena.symbol_owner().with_current(|| Name::intern("main"));
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
            assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
            evaluator.force_frames = true;
            let value = evaluator.call_indexed_direct(
                LoweredFunctionKey::Name(function), CallableKind::Pure, &[], Span::new(source_id, 0, 0),
            ).expect("prepared call").expect("nested calls succeed");
            assert!(matches!(value, Value::Int(582)));
        });
    }

    #[test]
    fn first_argument_preserves_following_call_arguments() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure id(x: Int) -> Int { x }\npure digits(a: Int, b: Int, c: Int) -> Int { a * 100 + b * 10 + c }\npure main() -> Int { digits(id(1), id(2), id(3)) }\n";
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("first-call-argument.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let function = parsed.arena.symbol_owner().with_current(|| Name::intern("main"));
            for forced in [false, true] {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone());
                assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
                evaluator.force_frames = forced;
                let value = evaluator.call_indexed_direct(
                    LoweredFunctionKey::Name(function), CallableKind::Pure, &[], Span::new(source_id, 0, 0),
                ).expect("prepared call").expect("arguments evaluate");
                assert!(matches!(value, Value::Int(123)));
            }
        });
    }

    #[test]
    fn coverage_runs_fast_regex_pattern_if_on_hit_and_miss() {
        crate::runtime::eval::run_eval(|| {
            let source = r###"
pure extract(text: Str) -> Str {
  var selected = "miss"
  if let [_, captured] = rx"^(a+)$".captures(text) {
    selected = captured
  }
  selected
}
pure main() -> Str { extract("aa") + ":" + extract("b") }
"###;
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("covered-regex-pattern-if.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let function = parsed.arena.symbol_owner().with_current(|| Name::intern("main"));
            for (forced, expected) in [(false, (1, 1)), (true, (0, 0))] {
                COVERED_FAST_PATTERN_IF.with(|counts| counts.set((0, 0)));
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone()).with_coverage();
                assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
                evaluator.force_frames = forced;
                let value = evaluator.call_indexed_direct(
                    LoweredFunctionKey::Name(function), CallableKind::Pure, &[], Span::new(source_id, 0, 0),
                ).expect("prepared call").expect("pattern condition evaluates");
                assert!(matches!(value, Value::Str(text) if text.as_ref() == "aa:miss"));
                assert_eq!(COVERED_FAST_PATTERN_IF.with(std::cell::Cell::get), expected);
            }
        });
    }

    #[test]
    fn coverage_runs_stream_pattern_scans_without_phantom_pulls() {
        crate::runtime::eval::run_eval(|| {
            let source = r###"
proc scan(path: Path) [fs, error] -> Result[Str] {
  var selected = ""
  for line in path.lines()? {
    if let [_, captured] = rx"^(a+)$".captures(line) {
      selected += captured
    }
  }
  Ok(selected)
}
proc early(path: Path) [fs, error] -> Result[Str] {
  var selected = ""
  for line in path.lines()? {
    if let [_, captured] = rx"^(a+)$".captures(line) {
      selected += captured
      break
    }
  }
  Ok(selected)
}
proc queued() -> Str {
  var selected = ""
  for line in ["b", "aa", "b"].to_queue() {
    if let [_, captured] = rx"^(a+)$".captures(line) {
      selected += captured
    }
  }
  selected
}
"###;
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("covered-stream-pattern.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("input");
            let path_value = Value::Path(crate::runtime::value::PathValue::from_text(path.to_str().unwrap()).unwrap());
            let mut mixed = b"b\n".repeat(1100);
            mixed.extend_from_slice(b"aa\r\nno\naaa\n");
            mixed.extend(std::iter::repeat_n(b'x', 70 * 1024));
            mixed.extend_from_slice(b"\n");
            mixed.extend(b"miss\n".repeat(1200));
            mixed.extend_from_slice(b"tail");
            let mut invalid = b"b\n".repeat(1100);
            invalid.extend_from_slice(b"\xff\n");
            for (name, data, text, expected_scans, loops) in [
                ("scan", mixed.clone(), Some("aaaaa"), [2, 2303, 2, 1, 0, 0], Some((2305, 1))),
                ("scan", Vec::new(), Some(""), [0, 0, 0, 1, 0, 0], Some((0, 1))),
                ("scan", invalid, None, [0, 1100, 1, 0, 1, 0], Some((1100, 0))),
                ("scan", b"\xff\n".to_vec(), None, [0, 0, 0, 0, 1, 0], None),
                ("early", mixed, Some("aa"), [1, 1100, 1, 0, 0, 0], Some((1101, 0))),
                ("queued", Vec::new(), Some("aa"), [0, 0, 0, 0, 0, 1], Some((3, 1))),
            ] {
                std::fs::write(&path, data).unwrap();
                let function = parsed.arena.symbol_owner().with_current(|| Name::intern(name));
                let arg = [path_value.clone()];
                let args = if name == "queued" { &[][..] } else { &arg[..] };
                let mut previous = None;
                for forced in [false, true] {
                    COVERED_STREAM_PATTERN_SCAN.with(|counts| counts.set([0; 6]));
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone()).with_coverage();
                    assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
                    evaluator.force_frames = forced;
                    let value = evaluator.call_indexed_direct(
                        LoweredFunctionKey::Name(function), CallableKind::Proc, args, Span::new(source_id, 0, 0),
                    ).expect("prepared scan");
                    if let Some(text) = text {
                        let expected = Value::Str(Arc::from(text));
                        assert_eq!(value, Ok(if name == "queued" { expected } else { Value::ok(expected) }));
                    } else {
                        assert!(matches!(
                            &value,
                            Ok(Value::Result(crate::runtime::value::ResultValue::Err(_))) | Err(_)
                        ), "{value:?}");
                    }
                    assert_eq!(COVERED_STREAM_PATTERN_SCAN.with(std::cell::Cell::get),
                        if forced { [0; 6] } else { expected_scans }, "{name} forced={forced}");
                    let events = evaluator.take_trace_events().into_iter().filter_map(|event| {
                        if let crate::trace::TracePayload::Coverage { count, outcome } = event.payload {
                            Some((event.source_span.expect("coverage site span"), count, outcome))
                        } else {
                            None
                        }
                    }).collect::<Vec<_>>();
                    let loop_count = |taken| {
                        let outcome = format!("loop:{taken}");
                        events.iter().find(|(_, _, arm)| arm.as_deref() == Some(outcome.as_str())).map(|(_, count, _)| *count)
                    };
                    assert_eq!((loop_count(true), loop_count(false)), loops.map_or((None, None), |(items, end)| (Some(items), Some(end))));
                    let function_start = source.find(&format!("proc {name}(")).unwrap();
                    let if_start = function_start + source[function_start..].find("if let").unwrap();
                    let statement_hits = events.iter().find(|(span, _, arm)| span.start() == if_start && arm.is_none()).map(|(_, count, _)| *count);
                    assert_eq!(statement_hits, loops.and_then(|(items, _)| (items != 0).then_some(items)));
                    if let Some((earlier_value, earlier_events)) = previous.take() {
                        assert_eq!(value, earlier_value);
                        assert_eq!(events, earlier_events, "{name}");
                    } else {
                        previous = Some((value, events));
                    }
                }
            }
        });
    }

    #[test]
    fn scalar_calls_respect_the_same_logical_depth_as_frames() {
        crate::runtime::eval::run_eval(|| {
            for (call, caller) in [("outer(0)", "outer"), ("forward(leaf, 0)", "forward")] {
                let (program, source_id) = full_program(&format!(
                    "pure leaf(value: Int) -> Int {{ value + 1 }}\n\
                     pure outer(value: Int) -> Int {{ leaf(value) + 1 }}\n\
                     pure forward(f: pure(value: Int) -> Int, value: Int) -> Int {{ f(value) }}\n\
                     let _ = {call}\n",
                ));
                let _symbols = program.symbol_owner().enter();
                let run = |force_frames, open| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.shared_sources()).clone());
                    evaluator.force_frames = force_frames;
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    // Only the logical stack needs seeding; this keeps the
                    // boundary check independent of a large recursive run.
                    evaluator.call_stack.resize(open, TracebackFrame {
                        kind: TracebackFrameKind::Pure,
                        name: LoweredFunctionKey::Name(Name::intern("older")).traceback_name(),
                        definition_span: None,
                        call_span: None,
                    });
                    (0..program.driver_step_count().unwrap()).try_for_each(|step| {
                        evaluator.eval_indexed_driver_step(step, Span::new(source_id, 0, 0))
                            .expect("indexed driver step")
                            .map(|_| ())
                    }).map_err(|error| (error.kind.clone(), error.message.clone(), error.span))
                };
                assert_eq!(run(false, MAX_CALL_DEPTH - 2), Ok(()), "{call}");
                assert_eq!(run(true, MAX_CALL_DEPTH - 2), Ok(()), "{call}");
                let overflow = run(true, MAX_CALL_DEPTH - 1).unwrap_err();
                assert_eq!(overflow.0, "stack-overflow", "{call}");
                assert!(overflow.1.ends_with(&format!("{caller} -> leaf")), "{call}: {overflow:?}");
                assert_eq!(run(false, MAX_CALL_DEPTH - 1), Err(overflow), "{call}");
            }
        });
    }

    #[test]
    fn repeated_static_calls_and_proc_returns_agree_across_routes() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure id(x: Int) -> Int { x }\nproc gate(x: Int) -> Int {\n  return x * 2 when x > 1\n  var local = x\n  local += 1\n  return local\n  local + 100\n}\nproc main() -> Int {\n  var total = 0\n  for i in range(6) {\n    total += id(i) + gate(i) + gate(id(i))\n  }\n  return total + id(1) + id(2) + id(3) + id(4)\n}\n";
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("repeated-calls.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let function = parsed.arena.symbol_owner().with_current(|| Name::intern("main"));
            for forced in [false, true] {
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone());
                assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
                evaluator.force_frames = forced;
                let value = evaluator.call_indexed_direct(
                    LoweredFunctionKey::Name(function), CallableKind::Proc, &[], Span::new(source_id, 0, 0),
                ).expect("prepared call").expect("repeated calls succeed");
                assert!(matches!(value, Value::Int(87)), "forced={forced}");
            }
        });
    }

    #[test]
    fn leaf_calls_agree_with_frames() {
        const PRELUDE: &str = "type Box = {n: Int, names: List[Str]}\n\
            type Hook = {run: proc(m: Map[Int]) -> Result[Int]}\n\
            enum Side { Left, Right }\n\
            pure sized(m: Map[Int]) -> Int { m.len() }\n\
            pure divide(m: Map[Int], by: Int) -> Int {\n  let whole = 100\n  whole / by + m.len()\n}\n\
            pure pick(m: Map[Int], key: Str) -> Str {\n  var out = \"none\"\n  if m.len() > 1 { out = \"many\" } else if key == \"a\" { return \"one a\" }\n  out += key\n  out\n}\n\
            pure side(value: Side, m: Map[Int]) -> Int {\n  match value {\n    Left => return m.len()\n    Right => return 0 - m.len()\n  }\n}\n\
            pure boxed(m: Map[Int], n: Int = 4) -> Box { Box(n: n, names: m.keys()) }\n\
            proc read(m: Map[Int], text: Str) -> Result[Int] {\n  let n = text.parse_int()?\n  Ok(n + m.len())\n}\n\
            proc hook(m: Map[Int]) -> Result[Int] { Ok(m.len()) }\n\
            proc word(m: Map[Int], text: Str) -> Result[Str] { Ok(f\"{text.parse_int()? + m.len()}\") }\n\
            pure unsigned(m: Map[Int], n: Int) -> UInt { n as UInt }\n\
            pure guarded(n: Int) -> Result[Int] {\n  if n < 0 { return Err(error.failure(f\"below {n}\")) }\n  Ok(n * 2)\n}\n\
            pure judged(n: Int) -> Result[Int] { if n < 0 { Err(error.failure(\"below\")) } else { Ok(n) } }\n\
            pure word_at(data: Bytes, at: Int) -> Result[Int] {\n  let low = bytes.unpack_le(data, 1, offset: at)?\n  Ok(low + bytes.unpack_le(data, 1, offset: at + 1)? * 256)\n}\n\
            pure raw_at(data: Bytes, at: Int) -> Result[Int] { bytes.unpack_le(data, 1, at) }\n\
            pure optional_at(data: Bytes, at: Int) -> Result[Int] { Ok(bytes.read_le(data, 8, at) ?? 0) }\n\
            pure counted(n: Int) -> Result[Int] {\n  if n == 0 { return Ok(0) }\n  Ok(counted(n - 1)? + 1)\n}\n\
            pure even(n: Int) -> Result[Int] {\n  return Ok(1) when n == 0\n  odd(n - 1)\n}\n\
            pure odd(n: Int) -> Result[Int] {\n  return Ok(0) when n == 0\n  even(n - 1)\n}\n\
            proc through(m: Map[Int], text: Str) -> Result[Int] {\n  let n = read(m, text)?\n  var sum = 0\n  for i in range(3) {\n    if i > 0 { sum += sized(m) } else { let first = read(m, text)?\n      sum += first }\n  }\n  Ok(sum + n)\n}\n";
        crate::runtime::eval::run_eval(|| {
            for body in [
                r#"let n = sized(m); f"{n}""#,
                r#"f"{sized(m) + sized(m) * 10}""#,
                r#"var n = 1; n = sized(m); n += sized(m); f"{n}""#,
                r#"f"{divide(m, 5)}""#,
                r#"let n = divide(m, 0); f"{n}""#,
                r#"f"{1 + divide(m, 0)}""#,
                r#"f"{pick(m, "a")} {pick(m, "b")} {pick({}, "a")}""#,
                r#"let one = pick({a: 1}, "a"); let other = pick({a: 1}, "b"); one + other"#,
                r#"pick(m, "a")"#,
                r#"f"{side(.Left, m)} {side(.Right, m)}""#,
                r#"(boxed(m).names + boxed(m, 9).names).join(",")"#,
                r#"let b = boxed(m); f"{b.n}""#,
                r#"match read(m, "12") { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"match read(m, "twelve") { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"let n = read(m, "12")?; f"{n}""#,
                r#"let n = read(m, "twelve")?; f"{n}""#,
                r#"var n = 1; n += read(m, "12")?; n = read(m, "13")?; f"{n}""#,
                r#"var n = 1; n += read(m, "12")?; n += read(m, "twelve")?; f"{n}""#,
                r#"var text = ""; text += word(m, "12")?; text = word(m, "13")?; text += word(m, "x")?; text"#,
                r#"var held: List[Int] = []; for text in ["1", "2", "x"] { held += [read(m, text)?] }; f"{held[held.len() - 1]}""#,
                r#"f"{read(m, "twelve") ?? 7}""#,
                r#"match through(m, "5") { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"match through(m, "five") { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"let n = through(m, "five")?; f"{n}""#,
                r#"f"{guarded(3)? + judged(4)?}""#,
                r#"f"{guarded(0 - 3)?}""#,
                r#"let n = judged(0 - 3)?; f"{n}""#,
                r#"match guarded(0 - 3) { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"f"{word_at(b"abc", 1)?} {raw_at(b"abc", 2)?}""#,
                r#"let n = word_at(b"abc", 2)?; f"{n}""#,
                r#"let n = raw_at(b"abc", 9)?; f"{n}""#,
                r#"match word_at(b"abc", 2) { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"let n = optional_at(b"abcdefgh", 0)?; f"{n}""#,
                r#"let n = optional_at(b"abc", 9)?; f"{n}""#,
                r#"f"{optional_at(b"abcdefgh", 0)?} {optional_at(b"abc", 9)?}""#,
                r#"match optional_at(b"abcdefgh", 0) { Ok(n) => f"{n}", Err(e) => e.message }"#,
                r#"f"{counted(5)?} {even(7)?} {odd(7)?}""#,
                r#"let h = Hook(run: hook); let held = hook; f"{h.run(m)? + held(m)?}""#,
                r#"let n = unsigned(m, 3); f"{n}""#,
                r#"let n = unsigned(m, 0 - 3); f"{n}""#,
                r#"defer { let late = divide(m, 0) }; let n = sized(m); f"{n}""#,
                r#"var log: List[Int] = []; for i in range(4) { let n = divide(m, i + 1); log += [n]; if n < 40 { break } }; f"{log[log.len() - 1]} {log.len()}""#,
                r#"let xs = [1, 2] |> map { |i| divide(m, i) } |> collect; f"{xs[xs.len() - 1]} {xs.len()}""#,
                r#"let xs = [1, 0] |> map { |i| divide(m, i) } |> collect; f"{xs[xs.len() - 1]} {xs.len()}""#,
            ] {
                let source = format!("{PRELUDE}proc main() -> Result[Str] {{\n  let m: Map[Int] = {{x: 1, y: 2}}\n  let result = work(m)?\n  Ok(result)\n}}\nproc work(m: Map[Int]) -> Result[Str] {{\n  {body}\n}}\n");
                let (program, source_id) = full_program(&source);
                let main = program.symbol_owner().with_current(|| Name::intern("main"));
                let run = |forced, boundary| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.shared_sources()).clone());
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    evaluator.force_frames = forced;
                    let call_span = Span::new(source_id, 0, 0);
                    let result = if boundary {
                        #[cfg(feature = "native-lex")]
                        {
                            let index = program.symbol_owner().with_current(|| {
                                program.function_view(LoweredFunctionKey::Name(main), CallableKind::Proc)
                                    .unwrap().unwrap().index()
                            });
                            evaluator.eval_indexed_boundary(&program, index, Vec::new(), call_span)
                        }
                        #[cfg(not(feature = "native-lex"))]
                        {
                            unreachable!("the borrowed boundary requires native-lex");
                        }
                    } else {
                        evaluator.eval_indexed_with_invocation(
                            &program, LoweredFunctionKey::Name(main), CallableKind::Proc, Vec::new(),
                            PreparedInvocationBindings::default(), call_span,
                        )
                    };
                    assert!(evaluator.call_stack.is_empty(), "forced={forced}, boundary={boundary}: {body}");
                    assert_eq!(evaluator.scope_ids.len(), 1, "forced={forced}, boundary={boundary}: {body}");
                    assert_eq!(evaluator.frame_machine_depth.load(Ordering::Relaxed), 0, "forced={forced}, boundary={boundary}: {body}");
                    format!("{result:?}\n{:?}", evaluator.pending_traceback)
                };
                let ordinary = run(false, false);
                assert_eq!(ordinary, run(true, false), "{body}");
                #[cfg(feature = "native-lex")]
                {
                    assert_eq!(ordinary, run(false, true), "borrowed boundary: {body}");
                    assert_eq!(ordinary, run(true, true), "forced borrowed boundary: {body}");
                }
            }
            #[cfg(feature = "native-lex")]
            {
                // Both entries must report a missing argument before any
                // execution-owner assignment, and release the machine guard.
                let (program, source_id) = full_program("proc target(n: Int) -> Int { n }\n");
                let key = program.symbol_owner().with_current(|| {
                    LoweredFunctionKey::Name(Name::intern("target"))
                });
                let kind = CallableKind::Proc;
                let index = program.symbol_owner().with_current(|| {
                    program.function_view(key, kind).unwrap().unwrap().index()
                });
                let span = Span::new(source_id, 0, 0);
                let run = |boundary| {
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.shared_sources()).clone());
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let result = if boundary {
                        evaluator.eval_indexed_boundary(&program, index, Vec::new(), span)
                    } else {
                        evaluator.eval_indexed_with_invocation(
                            &program, key, kind, Vec::new(),
                            PreparedInvocationBindings::default(), span,
                        )
                    };
                    assert!(result.is_err(), "missing required argument must fail");
                    assert!(evaluator.call_stack.is_empty());
                    assert_eq!(evaluator.scope_ids.len(), 1);
                    assert_eq!(evaluator.frame_machine_depth.load(Ordering::Relaxed), 0);
                    format!("{result:?}\n{:?}", evaluator.pending_traceback)
                };
                assert_eq!(run(false), run(true));
            }
        });
    }

    #[test]
    fn leaf_calls_are_the_ones_whose_rows_run_in_place() {
        let (program, _) = full_program("pure flat(m: Map[Int]) -> Int {\n  let n = m.len()\n  if n > 1 { return n }\n  0\n}\n\
            pure calls(m: Map[Int]) -> Int { flat(m) }\n\
            pure loops(m: Map[Int]) -> Int {\n  var n = 0\n  for i in range(m.len()) { n += i }\n  n\n}\n\
            pure guards(n: Int) -> Result[Int] {\n  if n < 0 { return Err(error.failure(\"below\")) }\n  Ok(n)\n}\n\
            pure reads(data: Bytes, at: Int) -> Result[Int] {\n  let low = bytes.unpack_le(data, 1, offset: at)?\n  Ok(low + 1)\n}\n\
            pure optional_reads(data: Bytes, at: Int) -> Result[Int] { Ok(bytes.read_le(data, 8, at) ?? 0) }\n\
            pure tail(data: Bytes) -> Result[Int] { bytes.unpack_le(data, 1) }\n\
            pure asks(n: Int) -> Result[Int] { Ok(guards(n)? + 1) }\n\
            pure repeats(n: Int) -> Result[Int] {\n  if n == 0 { return Ok(0) }\n  Ok(repeats(n - 1)? + 1)\n}\n\
            proc defers(m: Map[Int]) -> Int {\n  defer { print \"x\" }\n  m.len()\n}\n");
        program.symbol_owner().with_current(|| {
            for (name, kind, leaf) in [
                ("flat", CallableKind::Pure, true),
                ("calls", CallableKind::Pure, false),
                ("loops", CallableKind::Pure, false),
                ("defers", CallableKind::Proc, false),
                ("guards", CallableKind::Pure, true),
                ("reads", CallableKind::Pure, true),
                ("optional_reads", CallableKind::Pure, true),
                ("tail", CallableKind::Pure, true),
                ("asks", CallableKind::Pure, false),
                ("repeats", CallableKind::Pure, false),
            ] {
                let index = program.function_view(LoweredFunctionKey::Name(Name::intern(name)), kind).unwrap().unwrap().index();
                assert_eq!(program.leaf_row(index).is_some(), leaf, "{name}");
            }
        });
    }

    #[test]
    fn record_arguments_are_rechecked_after_writes_and_rejected_when_mismatched() {
        crate::runtime::eval::run_eval(|| {
            let source = "type Row = {a: Int, b: Str, c: Int, d: Int, e: Int, f: Int, g: Int, h: Int}\n\
                pure leaf(row: Row) -> Int { row.a }\n\
                pure caller(row: Row) -> Int { leaf(row) }\n";
            let (program, source_id) = full_program(source);
            program.symbol_owner().with_current(|| {
                let view = program.function_view(LoweredFunctionKey::Name(Name::intern("leaf")), CallableKind::Pure)
                    .unwrap().unwrap();
                let header = view.header().unwrap();
                assert!(header.param_type_ids[0].is_some(), "the record parameter has a semantic type");
                let names: Vec<Name> = ["a", "b", "c", "d", "e", "f", "g", "h"].into_iter().map(Name::intern).collect();
                let span = Span::at(source_id, 0);
                let row = |b: LoweredValue| {
                    let mut fields = vec![
                        (names[0], LoweredValue::Int(1)),
                        (names[1], b),
                        (names[2], LoweredValue::Int(3)),
                        (names[3], LoweredValue::Int(4)),
                        (names[4], LoweredValue::Int(5)),
                        (names[5], LoweredValue::Int(6)),
                        (names[6], LoweredValue::Int(7)),
                        (names[7], LoweredValue::Int(8)),
                    ];
                    fields.sort_by_key(|(name, _)| *name);
                    crate::runtime::eval::record_fields_from_vec(fields)
                };
                let fits = |value: &LoweredValue| {
                    crate::runtime::eval::lowered_run::lowered_value_matches_param(
                        header, 0, header.param_kinds[0], value, Some(program.as_ref()),
                    )
                };
                let fields = row(LoweredValue::Str(Arc::from("two")));
                let accepted = LoweredValue::RecordVec(Arc::clone(&fields));
                let recorded = accepted.clone();
                assert!(fits(&accepted));
                // A write through the runtime's record field path copies a shared record
                // and moves it off the accepted address, so the next call checks it again.
                let mut written = accepted.clone();
                let field = crate::runtime::eval::lowered_ops::lowered_record_field_mut(&mut written, names[1], span)
                    .expect("the field is present");
                *field = LoweredValue::Int(9);
                let LoweredValue::RecordVec(written_fields) = &written else { unreachable!() };
                assert!(!Arc::ptr_eq(&fields, written_fields));
                assert!(!fits(&written), "a record written after acceptance is checked again");
                assert!(fits(&recorded), "the accepted record is still intact");

                // A record whose only remaining strong owner writes after acceptance still
                // copies off its weak cache entries and is re-validated at its new address.
                let mut sole = LoweredValue::RecordVec(row(LoweredValue::Str(Arc::from("two"))));
                let alias = sole.clone();
                assert!(fits(&sole));
                drop(alias);
                let field = crate::runtime::eval::lowered_ops::lowered_record_field_mut(&mut sole, names[1], span)
                    .expect("the field is present");
                *field = LoweredValue::Int(7);
                assert!(!fits(&sole), "a sole record written after acceptance is checked again");

                // run_leaf and run_native bind arguments with bind_lowered_values_owned,
                // so a mismatched record is rejected before the callee runs.
                let mut evaluator = Evaluator::new_with_sources(Vec::new(), (*program.shared_sources()).clone());
                evaluator.indexed_program = Some(Arc::clone(&program));
                let good = LoweredValue::RecordVec(row(LoweredValue::Str(Arc::from("two"))));
                let slots = evaluator
                    .bind_lowered_values_owned(header, vec![good.clone()], span, Some(program.as_ref()))
                    .expect("a matching record binds at a leaf call");
                assert!(matches!(slots[0], LoweredValue::RecordVec(_)));
                let bad = LoweredValue::RecordVec(row(LoweredValue::Int(9)));
                let error = evaluator
                    .bind_lowered_values_owned(header, vec![bad.clone()], span, Some(program.as_ref()))
                    .expect_err("a mismatched record is rejected at a leaf call");
                assert_eq!(error.kind, "type-error");
                assert!(error.message.contains("lowered call expected Row, found Record"), "{}", error.message);
                let error = evaluator
                    .bind_lowered_values_owned(header, vec![written.clone()], span, Some(program.as_ref()))
                    .expect_err("a record written after acceptance is rejected at a leaf call");
                assert_eq!(error.kind, "type-error");
                assert!(error.message.contains("lowered call expected Row, found Record"), "{}", error.message);

                #[cfg(feature = "native-lex")]
                {
                    let mut boundary = Evaluator::new_with_sources(Vec::new(), (*program.shared_sources()).clone());
                    boundary.indexed_program = Some(Arc::clone(&program));
                    let value = boundary
                        .eval_indexed_boundary(&program, view.index(), vec![bad], span)
                        .expect_err("a mismatched record is rejected at a compiled boundary");
                    assert_eq!(value.kind, "type-error");
                    assert!(value.message.contains("lowered call expected Row, found Record"), "{}", value.message);
                    let value = boundary
                        .eval_indexed_boundary(&program, view.index(), vec![good], span)
                        .expect("a matching record crosses the boundary");
                    assert!(matches!(value, LoweredValue::Int(1)));
                }
            });
        });
    }

    #[test]
    fn a_leaf_site_has_every_argument_in_place() {
        for (value, leaf) in [
            ("two(s.trim(), 1, m)", true),
            ("two(s.trim(), looped(m), m)", false),
            ("two(s.trim(), flat(m), m)", false),
        ] {
            let (program, _) = full_program(&format!("pure flat(m: Map[Int]) -> Int {{ m.len() }}\n\
                pure looped(m: Map[Int]) -> Int {{\n  var n = 0\n  for i in range(m.len()) {{ n += i }}\n  n\n}}\n\
                pure two(s: Str, n: Int, m: Map[Int]) -> Int {{ s.byte_len() + n + m.len() }}\n\
                pure work(s: Str, m: Map[Int]) -> Int {{\n  let n = {value}\n  n\n}}\n"));
            program.symbol_owner().with_current(|| {
                let view = program.function_view(LoweredFunctionKey::Name(Name::intern("work")), CallableKind::Pure).unwrap().unwrap();
                let execution = view.execution().unwrap();
                let sites = (0..program.instruction_count()).filter(|&instruction| {
                    execution.instruction_id(instruction as u32).is_ok_and(|(tag, _)| tag.is_static_call())
                        && execution.inline_expr(instruction as u32).calls_leaf()
                }).count();
                // The nested `flat(m)` is a leaf site of its own.
                assert_eq!(sites, usize::from(leaf) + usize::from(value.contains("flat")), "{value}");
            });
        }
    }

    #[test]
    fn failed_root_refresh_runs_defer_and_returns_error_once() {
        use crate::runtime::eval::{Binding, RootBinding, RuntimeBindingIdentity};
        crate::runtime::eval::run_eval(|| {
            let (program, source_id) = full_program("proc consume(n: Int, m: Int) { defer { print \"cleanup\" }; defer { print $m }; defer { print $n }; print $n }\n");
            program.symbol_owner().with_current(|| {
                for missing in [false, true] {
                    let mut evaluator = Evaluator::new(Vec::new());
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    let span = Span::at(source_id, 0);
                    let identity = RuntimeBindingIdentity {
                        namespace: program.binding_namespace(), name: "n".into(), source: "probe".into(),
                        start: 0, len: 1, owner: None,
                    };
                    let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                    frames.push_call(LoweredFunctionKey::Name(Name::intern("consume")), CallableKind::Proc,
                        vec![LoweredValue::Int(2), LoweredValue::Int(7)], span, None).unwrap();
                    for _ in 0..32 {
                        if frames.calls[0].defers.len() == 3 { break; }
                        frames.step(0).unwrap();
                    }
                    assert_eq!(frames.calls[0].defers.len(), 3, "cleanup registered before suspension");
                    let eval = &mut frames.evaluator;
                    let store = Arc::make_mut(&mut eval.binding_values);
                    store.insert(identity.clone(), Binding { value: LoweredValue::Int(2), revision: 0, mutable: true });
                    let index = store.get_index_of(&identity).unwrap();
                    eval.bind_root_slots(&frames.calls[0].slots, vec![Some(RootBinding { identity: Arc::new(identity.clone()), kind: LoweredType::Int,
                            index, keys_revision: eval.binding_keys_revision, write_revision: 0, unsettled: false })]);
                    let store = Arc::make_mut(&mut eval.binding_values);
                    if missing {
                        store.swap_remove(&identity);
                        eval.binding_keys_revision += 1;
                    } else {
                        let binding = store.get_mut(&identity).unwrap();
                        binding.value = LoweredValue::Bool(false);
                        binding.revision += 1;
                    }
                    eval.scope_write_revision += 1;
                    eval.update_root_refresh_pending();
                    let mut errors = 0;
                    for _ in 0..64 {
                        if frames.result.is_some() { break; }
                        if let Err(error) = frames.step(frames.calls.len() - 1) {
                            errors += 1;
                            assert_eq!(errors, 1, "refresh preempted its own unwind");
                            if missing {
                                let mut earlier = RuntimeError::new("earlier-checked", "already unwinding");
                                earlier.propagated = true;
                                frames.pending_error = Some(earlier);
                            }
                            frames.begin_error_unwind(error);
                            frames.evaluator.scope_write_revision += 1;
                            frames.evaluator.update_root_refresh_pending();
                        }
                    }
                    let error = frames.result.take().expect("cleanup must finish").unwrap_err();
                    assert_eq!(error.kind, if missing { "unknown-name" } else { "type-error" });
                    assert_eq!(frames.evaluator.stdout, b"7\ncleanup\n");
                    if missing {
                        assert_eq!(error.cause.as_ref().and_then(|cause| cause.as_value().error_kind()), Some("earlier-checked"));
                    }
                }
            });
        });
    }

    #[test]
    fn root_refresh_reports_each_changed_failure_and_rearms_on_assignment() {
        use crate::runtime::eval::{Binding, RootBinding, RuntimeBindingIdentity};
        crate::runtime::eval::run_eval(|| {
            let (program, source_id) = full_program("proc consume(n: Int, m: Int) { print $n $m }\n");
            program.symbol_owner().with_current(|| {
                let mut evaluator = Evaluator::new(Vec::new());
                let span = Span::at(source_id, 0);
                let mut slots = [LoweredValue::Int(1), LoweredValue::Int(2)];
                let mut bindings = Vec::new();
                let mut identities = Vec::new();
                for name in ["n", "m"] {
                    let identity = RuntimeBindingIdentity {
                        namespace: program.binding_namespace(), name: name.into(), source: "probe".into(),
                        start: 0, len: 1, owner: None,
                    };
                    let (index, _) = Arc::make_mut(&mut evaluator.binding_values).insert_full(identity.clone(),
                        Binding { value: LoweredValue::Bool(false), revision: 1, mutable: true });
                    bindings.push(Some(RootBinding { identity: Arc::new(identity.clone()),
                        kind: LoweredType::Int, index, keys_revision: evaluator.binding_keys_revision, write_revision: 0, unsettled: false }));
                    identities.push(identity);
                }
                evaluator.bind_root_slots(&slots, bindings);
                let refresh = |eval: &mut Evaluator, slots: &mut [LoweredValue]| {
                    eval.scope_write_revision += 1;
                    eval.update_root_refresh_pending();
                    eval.sync_indexed_root_slots(slots, span)
                };
                let first = refresh(&mut evaluator, &mut slots).unwrap_err();
                assert!(first.message.contains("`n`"));
                let second_reported = String::from_utf8_lossy(&evaluator.stderr).contains("`m`");
                let stderr_len = evaluator.stderr.len();
                let unchanged_is_quiet = refresh(&mut evaluator, &mut slots).is_ok() && evaluator.stderr.len() == stderr_len;
                let entry = Arc::make_mut(&mut evaluator.binding_values).get_mut(&identities[1]).unwrap();
                entry.revision += 1;
                entry.value = LoweredValue::Str("wrong again".into());
                let new_type_reported = refresh(&mut evaluator, &mut slots).err()
                    .is_some_and(|error| error.kind == "type-error" && error.message.contains("`m`"));
                slots[1] = LoweredValue::Int(3);
                evaluator.publish_indexed_root_assignment(&mut slots, 1, span).unwrap();
                let write_cleared = !evaluator.indexed_root_slots.as_ref().unwrap().faults.iter().any(|&(slot, _)| slot == 1);
                Arc::make_mut(&mut evaluator.binding_values).swap_remove(&identities[0]);
                evaluator.binding_keys_revision += 1;
                let missing_reported = refresh(&mut evaluator, &mut slots).err().is_some_and(|error| error.kind == "unknown-name");
                assert_eq!([second_reported, unchanged_is_quiet, new_type_reported, write_cleared, missing_reported], [true; 5],
                    "second slot, repeat suppression, new revision, root write, missing binding");
            });
        });
    }

    #[test]
    fn scalar_call_argument_refreshes_mutated_root_binding() {
        let source = "var value = 3\nproc advance() -> Int { value += 2; return value }\npure id(n: Int) -> Int { n }\nvar total = 0\nfor i in range(3) {\n  total += id(value)\n  value = advance()\n}\nprint f\"{total} {value}\"\n";
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("scalar-call-root.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        let plan = evaluator.prepare_compact_indexed_only(&parsed.arena, source_id)
            .expect("program prepares");
        let output = evaluator.eval_installed_compact_indexed_only(plan)
            .unwrap_or_else(|_| panic!("program runs"));
        assert_eq!(output.status, 0);
        assert_eq!(output.stdout, b"15 9\n");
        assert!(output.stderr.is_empty());
    }

    #[test]
    fn scalar_calls_rearm_interruption_before_the_body() {
        crate::runtime::eval::run_eval(|| {
            for (child, generic) in [
                ("pure child(value: Int) -> Int { value * 2 }\n", false),
                ("pure child(value) { value }\n", true),
            ] {
                let source = format!("{child}pure parent(value: Int) -> Int {{ child(value) }}\n");
                let (program, source_id) = full_program(&source);
                program.symbol_owner().with_current(|| {
                    let parent_span = Span::at(source_id, 0);
                    for forced in [false, true] {
                        let mut evaluator = Evaluator::new(Vec::new());
                        evaluator.indexed_program = Some(Arc::clone(&program));
                        evaluator.force_frames = forced;
                        let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                        frames.push_call(
                            LoweredFunctionKey::Name(Name::intern("parent")),
                            CallableKind::Pure,
                            vec![LoweredValue::Int(i64::MAX)],
                            parent_span,
                            None,
                        ).unwrap();
                        let execution = frames.calls[0].execution.thread_local();
                        let call = function_instruction(&program, &execution, FullTag::ExprDirectPureCall);
                        let plan = execution.scalar_call(call).expect("the direct call has a signed scalar plan");
                        assert_eq!(plan.applications.is_some(), generic);
                        let deadline = frames.evaluator.open_within_deadline(std::time::Duration::ZERO, parent_span);
                        assert_eq!(frames.evaluator.check_within_deadline(parent_span).unwrap_err().within, Some(deadline));
                        frames.eval_expr(0, call, parent_span, FrameContinuation::Discard(parent_span)).unwrap();
                        let error = frames.run().unwrap_err();
                        assert_eq!(error.within, Some(deadline), "force_frames={forced}");
                        assert_eq!(error.span, Some(plan.call_span), "force_frames={forced}");
                        assert!(frames.calls.is_empty());
                        assert!(frames.evaluator.call_stack.is_empty());
                    }
                });
            }
        });
    }

    fn full_program(source: &str) -> (Arc<FullProgram>, crate::source::SourceId) {
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("explicit-frame-test.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = crate::sema::check::Checker::check_arena_with_sources_and_options(
            &parsed.arena,
            &sources,
            source_id,
            crate::sema::check::CheckOptions {
                reveal_types: true,
                embedded_bodies: true,
                ..crate::sema::check::CheckOptions::default()
            },
        );
        let declarations =
            crate::sema::check::Checker::compact_declarations(&parsed.arena, checked);
        assert!(
            declarations.diagnostics.is_empty(),
            "{:?}",
            declarations.diagnostics
        );
        let program = crate::runtime::eval::FullBuilder::build_compact(
            &parsed.arena,
            &declarations,
            source,
            Arc::new(sources),
            source_id,
        )
        .unwrap();
        (Arc::new(program), source_id)
    }

    fn function_instruction(
        program: &FullProgram,
        execution: &FullExecution<'_>,
        tag: FullTag,
    ) -> u32 {
        let matches = (0..program.instruction_count())
            .filter_map(|instruction| {
                let actual = execution.instruction_id(instruction as u32).ok()?.0;
                (actual == tag).then_some(instruction as u32)
            })
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1, "expected one {tag:?} instruction");
        matches[0]
    }

    struct FailingScopeStream(&'static str);

    impl ScriptStream for FailingScopeStream {
        fn finished(&self) -> bool { false }

        fn poll(&mut self, _evaluator: &mut Evaluator, _span: Span) -> Result<ScriptStreamStep, RuntimeError> {
            Ok(ScriptStreamStep::Finished)
        }

        fn validate_item(&self, _value: &Value, _span: Span) -> Result<(), RuntimeError> { Ok(()) }

        fn visit_retained_values(&self, _visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>)) {}

        fn delegated_finished(&mut self) {}

        fn take_delegated(&mut self) -> (Option<ScriptStreamState>, Vec<u64>, Option<crate::runtime::eval::ScopedProducerContext>) {
            (None, Vec::new(), None)
        }

        fn cancel(&mut self, _evaluator: &mut Evaluator, _span: Span) -> Result<(), RuntimeError> {
            Err(RuntimeError::new(self.0, self.0))
        }
    }

    #[cfg(feature = "native-tests")]
    #[test]
    fn named_tempdir_cleans_when_cancelled_immediately_after_creation() {
        crate::runtime::eval::run_eval(|| {
            let (program, source_id) = full_program(
                "proc stage(target: Path) [fs, error] {\n  tempdir work at target { assert false }?\n}\n",
            );
            program.symbol_owner().with_current(|| {
                let span = Span::new(source_id, 0, 0);
                let scratch = tempfile::tempdir().unwrap();
                let target = scratch.path().join("owned");
                for force_frames in [false, true] {
                    let cancellation = crate::runtime::eval::TestCancellation::default();
                    let mut evaluator = Evaluator::new(Vec::new());
                    evaluator.indexed_program = Some(Arc::clone(&program));
                    evaluator.test_cancellation = Some(cancellation.clone());
                    evaluator.force_frames = force_frames;
                    let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                    let value = crate::runtime::value::PathValue::from_text(target.to_str().unwrap()).unwrap();
                    frames.push_call(LoweredFunctionKey::Name(Name::intern("stage")), CallableKind::Proc,
                        vec![LoweredValue::Path(value)], span, None).unwrap();
                    for _ in 0..128 {
                        if target.is_dir() { break; }
                        frames.step(0).unwrap();
                    }
                    assert!(target.is_dir(), "creation was not reached; force_frames={force_frames}");
                    cancellation.cancel();
                    let error = frames.run().unwrap_err();
                    assert_eq!(error.kind, "canceled", "force_frames={force_frames}");
                    assert!(!target.exists(), "named temporary directory leaked; force_frames={force_frames}");
                }
            });
        });
    }

    #[test]
    fn call_scope_cleanup_reports_later_host_scope_failure() {
        crate::runtime::eval::run_eval(|| {
            let (program, source_id) = full_program("proc parent() {}\n");
            program.symbol_owner().with_current(|| {
                let span = Span::new(source_id, 0, 0);
                let mut evaluator = Evaluator::new(Vec::new());
                evaluator.indexed_program = Some(Arc::clone(&program));
                let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                frames.push_call(LoweredFunctionKey::Name(Name::intern("parent")), CallableKind::Proc, Vec::new(), span, None).unwrap();
                let mut outer = StreamValue::from_script(ScriptStreamState::new(FailingScopeStream("outer")));
                frames.evaluator.register_returned_stream(&mut outer, span).unwrap();
                let block_scope = frames.evaluator.enter_owned_host_scope();
                frames.calls[0].block_scopes.push(block_scope);
                let mut inner = StreamValue::from_script(ScriptStreamState::new(FailingScopeStream("inner")));
                frames.evaluator.register_returned_stream(&mut inner, span).unwrap();

                let error = cleanup_call_scopes(frames.evaluator, &mut frames.calls[0]).unwrap_err();
                assert_eq!(error.kind, "inner");
                let stderr = String::from_utf8_lossy(&frames.evaluator.stderr);
                assert!(stderr.contains("cleanup error [outer]"), "{stderr:?}");
            });
        });
    }

    #[test]
    fn forced_cleanup_failure_overrides_earlier_failure() {
        crate::runtime::eval::run_eval(|| {
            let (program, source_id) = full_program("proc parent() { defer { let _ = 1 } }\n");
            program.symbol_owner().with_current(|| {
                let parent = Name::intern("parent");
                let span = Span::new(source_id, 0, 0);
                let mut evaluator = Evaluator::new(Vec::new());
                evaluator.indexed_program = Some(Arc::clone(&program));
                let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                frames.push_call(LoweredFunctionKey::Name(parent), CallableKind::Proc, Vec::new(), span, None).unwrap();
                let execution = program.function_view(LoweredFunctionKey::Name(parent), CallableKind::Proc).unwrap().unwrap().execution().unwrap();
                let instruction = function_instruction(&program, &execution, FullTag::StmtDefer);
                let (tag, payload) = execution.instruction_id(instruction).unwrap();
                let StmtView::Defer { value, .. } = StmtView::decode(&execution, tag, payload).unwrap() else { unreachable!() };
                let group = Box::new(CleanupGroup {
                    defers: vec![RegisteredDefer::new(value.raw(), DeferKind::Always)],
                    next_defer: 0,
                    leaves_with_error: false,
                    failures: CleanupFailures::default(),
                    primary_error: None,
                    primary_traceback: None,
                    released: None,
                    cleanup_contexts: Vec::new(),
                    call_span: span,
                    resume: CleanupGroupResume::Call(StmtFlow::None),
                });
                frames.record_cleanup_action_failure(group, RuntimeError::new("first", "first"), None);
                let Some(FrameWork::CleanupGroup(group)) = frames.calls[0].work.pop() else { unreachable!() };
                frames.evaluator.deliver_test_cancel(crate::runtime::eval::TestCancelRequest::Force, span).unwrap();
                frames.record_cleanup_action_failure(group, RuntimeError::abort(143, true).with_span(span), None);
                let Some(FrameWork::CleanupGroup(group)) = frames.calls[0].work.pop() else { unreachable!() };
                let result = frames.finish_cleanup_group(0, *group);
                assert!(matches!(result, Err(error) if error.abort.is_some_and(|signal| signal.force)), "forced cleanup must surface");
            });
        });
    }

    #[test]
    fn forced_discard_keeps_child_captures_and_skips_parent_defers() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"var checks = 0
proc child() { checks = 1 }
proc parent() {
  defer { checks = 99 }
  child()
}
"#;
            let (program, source_id) = full_program(source);
            program.symbol_owner().with_current(|| {
                let checks = Name::intern("checks");
                let child = Name::intern("child");
                let parent = Name::intern("parent");
                let span = Span::new(source_id, 0, 0);
                let mut evaluator = Evaluator::new(Vec::new());
                evaluator.indexed_program = Some(Arc::clone(&program));
                for index in 0..program.driver_step_count().unwrap() {
                    evaluator
                        .eval_indexed_driver_step(index, span)
                        .expect("verified driver step has a direct executor")
                        .expect("declared capture initializes");
                }
                let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                frames
                    .push_call(
                        LoweredFunctionKey::Name(parent),
                        CallableKind::Proc,
                        Vec::new(),
                        span,
                        None,
                    )
                    .expect("parent frame starts");

                let parent_execution = program
                    .function_view(
                        LoweredFunctionKey::Name(parent),
                        CallableKind::Proc,
                    )
                    .unwrap()
                    .expect("parent function exists")
                    .execution()
                    .unwrap();
                let defer_instruction =
                    function_instruction(&program, &parent_execution, FullTag::StmtDefer);
                let (tag, payload) = parent_execution
                    .instruction_id(defer_instruction)
                    .unwrap();
                let StmtView::Defer { value, .. } =
                    StmtView::decode(&parent_execution, tag, payload).unwrap()
                else {
                    unreachable!()
                };
                frames.calls[0]
                    .defers
                    .push(RegisteredDefer::new(value.raw(), DeferKind::Always));

                frames
                    .push_call(
                        LoweredFunctionKey::Name(child),
                        CallableKind::Proc,
                        Vec::new(),
                        span,
                        None,
                    )
                    .expect("child frame starts");
                let child_header = frames.calls[1].function_header(span).unwrap();
                let child_capture = child_header
                    .captures
                    .iter()
                    .find(|capture| capture.name == checks)
                    .expect("child captures checks")
                    .slot;
                frames.calls[1].slots[child_capture] = LoweredValue::Int(1);
                frames.evaluator.publish_indexed_root_assignment(&mut frames.calls[1].slots, child_capture, span)
                    .expect("child assignment reaches its binding");

                frames
                    .evaluator
                    .deliver_test_cancel(
                        crate::runtime::eval::TestCancelRequest::Force,
                        span,
                    )
                    .expect("forced cancellation is delivered");
                assert!(frames.evaluator.shutting_down());
                frames.begin_error_unwind(RuntimeError::abort(143, true).with_span(span));

                let result = frames.result.take().expect("force abort completes the machine");
                assert!(matches!(
                    result,
                    Err(error) if error.abort.is_some_and(|signal| signal.force)
                ));
                assert!(frames.calls.is_empty());
                assert_eq!(frames.evaluator.lookup(checks).unwrap().value.clone().into_value(), Value::Int(1));
            });
        });
    }

    #[test]
    fn stage_value_poll_during_shutdown_unwinds_with_the_shutdown_abort() {
        crate::runtime::eval::run_eval(|| {
            let source = "proc counted() -> Int { range(3) |> map { |i| i * 2 + 1 } |> count() }\n";
            let (program, source_id) = full_program(source);
            program.symbol_owner().with_current(|| {
                let counted = Name::intern("counted");
                let span = Span::new(source_id, 0, 0);
                let mut evaluator = Evaluator::new(Vec::new());
                evaluator.indexed_program = Some(Arc::clone(&program));
                evaluator.force_frames = true;
                let mut frames = ExplicitFrames::new(&mut evaluator, &program);
                frames
                    .push_call(LoweredFunctionKey::Name(counted), CallableKind::Proc, Vec::new(), span, None)
                    .expect("counted frame starts");
                let mut callbacks = 0;
                loop {
                    let index = frames.calls.len() - 1;
                    if matches!(frames.calls[index].work.last(), Some(FrameWork::StageValue(_))) {
                        if callbacks == 1 {
                            break;
                        }
                        callbacks += 1;
                    }
                    frames.step(index).expect("the pipeline steps before shutdown");
                }
                frames.evaluator.signal_state.shutdown_status = Some(138);
                frames.evaluator.signal_state.shutdown_complete = true;

                let index = frames.calls.len() - 1;
                let error = frames.step(index).expect_err("a stage poll during shutdown fails");
                assert_eq!(error.abort.map(|signal| (signal.status, signal.force)), Some((138, false)));
                frames.begin_error_unwind(error);
                while frames.result.is_none() {
                    let index = frames.calls.len() - 1;
                    if let Err(error) = frames.step(index) {
                        frames.begin_error_unwind(error);
                    }
                }
                let result = frames.result.take().expect("the abort completes the machine");
                assert!(matches!(result, Err(error) if error.abort.is_some_and(|signal| signal.status == 138)));
                assert!(frames.calls.is_empty());
            });
        });
    }

    #[test]
    fn empty_map_witnesses_capture_the_selected_dispatch_route() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure empty() -> Map[Str, Int] { let value: Map[Str, Int] = {}; return value }\n";
            let (program, source_id) = full_program(source);
            let function = program
                .symbol_owner()
                .with_current(|| Name::intern("empty"));
            let view = program
                .function_view(
                    LoweredFunctionKey::Name(function),
                    CallableKind::Pure,
                )
                .unwrap()
                .expect("empty map function is present");
            let execution = view.execution().unwrap();
            let instruction = function_instruction(&program, &execution, FullTag::ExprEmptyMap);
            let span = Span::new(source_id, 0, 0);

            for (forced, expected_route, expected_mode) in [
                (
                    false,
                    RouteWitnessRoute::ExplicitFrameApply,
                    RouteWitnessMode::Normal,
                ),
                (
                    true,
                    RouteWitnessRoute::GenericOperandApply,
                    RouteWitnessMode::Forced,
                ),
            ] {
                let sink = RouteWitnessSink::default();
                let mut evaluator = Evaluator::new(Vec::new());
                evaluator.indexed_program = Some(Arc::clone(&program));
                evaluator.force_frames = forced;
                evaluator.install_route_witness_sink(sink.clone());
                let mut slots = vec![LoweredValue::Unit; view.slot_count()];

                let result = evaluator
                    .eval_indexed_expr(&execution, instruction, &mut slots, span)
                    .expect("empty map evaluation succeeds");
                assert!(matches!(
                    result,
                    ControlFlow::Continue(LoweredValue::Map(ref value)) if value.is_empty()
                ));
                assert!(evaluator.stdout.is_empty());
                assert!(evaluator.stderr.is_empty());

                let records = sink.take_records();
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].tag.name, "ExprEmptyMap");
                assert_eq!(records[0].tag.ordinal, FullTag::ExprEmptyMap as u32);
                assert_eq!(records[0].route, expected_route);
                assert_eq!(records[0].mode, expected_mode);
                assert_eq!(records[0].route.name(), expected_route.name());
                assert_eq!(records[0].mode.name(), expected_mode.name());
            }
        });
    }

    #[test]
    fn forced_frames_run_an_expression_loop() {
        crate::runtime::eval::run_eval(|| {
            let source = "proc recursive_only() -> Int { return loop { break 0 } }\n";
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("frame-scheduler.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let function = parsed
                .arena
                .symbol_owner()
                .with_current(|| Name::intern("recursive_only"));
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
            assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
            evaluator.force_frames = true;
            let value = evaluator
                .call_indexed_direct(
                    LoweredFunctionKey::Name(function),
                    CallableKind::Proc,
                    &[],
                    Span::new(source_id, 0, 0),
                )
                .expect("prepared recursive procedure")
                .expect("forced frames run expression loops");
            assert!(matches!(value, Value::Int(0)));
        });
    }

    #[test]
    fn complete_pipeline_decode_preserves_the_stage_count() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure pipeline() -> List[Int] { return [1] |> map { |item| item } |> sort |> map { |item| item } |> collect() }\n";
            let (program, source_id) = full_program(source);
            let function = program.symbol_owner().with_current(|| {
                program
                    .function_view(
                        LoweredFunctionKey::Name(Name::intern("pipeline")),
                        CallableKind::Pure,
                    )
                    .unwrap()
                    .expect("pipeline function is present")
            });
            let execution = function.execution().unwrap();
            let instruction = function_instruction(&program, &execution, FullTag::ExprPipeline);
            let span = Span::new(source_id, 0, 0);
            let (_, _, stages) = indexed_value_pipeline_input(&execution, instruction, span, false)
                .unwrap();

            assert_eq!(stages.len(), 4);
        });
    }

    struct RetainedFrameStream(ProducerFrameState);

    impl ScriptStream for RetainedFrameStream {
        fn finished(&self) -> bool { false }

        fn poll(
            &mut self,
            _evaluator: &mut Evaluator,
            _span: Span,
        ) -> Result<ScriptStreamStep, RuntimeError> {
            Ok(ScriptStreamStep::Finished)
        }

        fn validate_item(&self, _value: &Value, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn visit_retained_values(
            &self,
            visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
        ) {
            self.0.visit_retained_values(visitor);
        }

        fn delegated_finished(&mut self) {}

        fn take_delegated(
            &mut self,
        ) -> (
            Option<ScriptStreamState>,
            Vec<u64>,
            Option<crate::runtime::eval::ScopedProducerContext>,
        ) {
            (None, Vec::new(), None)
        }

        fn cancel(&mut self, _evaluator: &mut Evaluator, _span: Span) -> Result<(), RuntimeError> {
            Ok(())
        }
    }

    #[test]
    fn continuation_retained_root_transfers_with_its_producer() {
        crate::runtime::eval::run_eval(|| {
            let mut evaluator = Evaluator::new(Vec::new());
            let root_scope = evaluator.current_scope_id();
            let child_scope = evaluator.enter_owned_host_scope();
            let temp = tempfile::tempdir().unwrap();
            let root_id = evaluator.push_host_capability(crate::runtime::eval::HostCapability::Root(
                Box::new(super::super::super::FsRootHandle::TempDir(
                        crate::modules::fs::TempRoot::adopt(temp.keep()).unwrap(),
                    )),
            ));
            let apply_temp = tempfile::tempdir().unwrap();
            let apply_root_id =
                evaluator.push_host_capability(crate::runtime::eval::HostCapability::Root(Box::new(
                    super::super::super::FsRootHandle::TempDir(
                        crate::modules::fs::TempRoot::adopt(apply_temp.keep()).unwrap(),
                    ),
                )));
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("retained-frame.xsh", "");
            let span = Span::new(source_id, 0, 0);
            let retained_root = LoweredValue::FsRoot(crate::runtime::value::FsRootValue {
                id: root_id,
                owner: Arc::clone(&evaluator.resource_owner),
            });
            let apply_retained_root =
                LoweredValue::FsRoot(crate::runtime::value::FsRootValue {
                    id: apply_root_id,
                    owner: Arc::clone(&evaluator.resource_owner),
                });
            let frame = ProducerFrameState {
                applications: PreparedInvocationBindings::default(),
                work: vec![
                    FrameWork::Expr(WorkExprState {
                        instruction: 0,
                        span,
                        next: FrameContinuation::BinaryRight(BinaryRightState {
                            op: BinaryOp::Add,
                            left: retained_root.clone(),
                            consume: None,
                            span,
                            next: Box::new(FrameContinuation::Discard(span)),
                        }),
                    }),
                    FrameWork::Expr(WorkExprState {
                        instruction: 0,
                        span,
                        next: FrameContinuation::ApplyOperands(Box::new(ApplyOperandsState {
                            instruction: 0,
                            tag: FullTag::ExprRange,
                            position: 1,
                            tag_position: None,
                            error_field_position: None,
                            values: vec![super::super::FrameApplyValue::Value(apply_retained_root)],
                            span,
                            next: Box::new(FrameContinuation::Discard(span)),
                        })),
                    }),
                ],
                slots: Vec::new(),
                slot_scopes: Vec::new(),
                defers: Vec::new(),
                block_scopes: Vec::new(),
                block_defer_offsets: Vec::new(),
                scope_id: child_scope,
            };
            let state = ScriptStreamState::new(RetainedFrameStream(frame));
            let mut stream = StreamValue::from_script(state);
            evaluator.register_returned_stream(&mut stream, span).unwrap();

            evaluator.transfer_owned_host_resources_in_stream(&stream, root_scope);

            assert_eq!(
                evaluator.host_capabilities[&0].owner_scope,
                root_scope
            );
            assert_eq!(
                evaluator.host_capabilities[&1].owner_scope,
                root_scope
            );
            evaluator.exit_owned_host_scope(child_scope).unwrap();
        });
    }

    #[test]
    fn continuation_transfers_materialized_fold_root_with_its_producer() {
        crate::runtime::eval::run_eval(|| {
            let source = "pure folded() -> Int { [1] |> fold(0) { |acc, item| acc + item } }\n";
            let (program, source_id) = full_program(source);
            let function = program
                .symbol_owner()
                .with_current(|| Name::intern("folded"));
            let function_view = program
                .function_view(LoweredFunctionKey::Name(function), CallableKind::Pure)
                .unwrap()
                .expect("folded function is present");
            let execution = function_view.execution().unwrap();
            let pipeline_instruction =
                function_instruction(&program, &execution, FullTag::ExprPipeline);
            let span = Span::new(source_id, 0, 0);
            let (_, span, stages) = super::super::serial_pipeline::indexed_value_pipeline_input(
                &execution,
                pipeline_instruction,
                span,
                false,
            )
            .unwrap();
            assert_eq!(stages.len(), 1);

            let mut evaluator = Evaluator::new(Vec::new());
            let root_scope = evaluator.current_scope_id();
            let child_scope = evaluator.enter_owned_host_scope();
            let stage_temp = tempfile::tempdir().unwrap();
            let stage_root_id = evaluator.push_host_capability(
                crate::runtime::eval::HostCapability::Root(Box::new(
                    super::super::super::FsRootHandle::TempDir(
                        crate::modules::fs::TempRoot::adopt(stage_temp.keep()).unwrap(),
                    ),
                )),
            );
            let continuation_temp = tempfile::tempdir().unwrap();
            let continuation_root_id = evaluator.push_host_capability(
                crate::runtime::eval::HostCapability::Root(Box::new(
                    super::super::super::FsRootHandle::TempDir(
                        crate::modules::fs::TempRoot::adopt(continuation_temp.keep()).unwrap(),
                    ),
                )),
            );
            let stage_value = LoweredValue::FsRoot(crate::runtime::value::FsRootValue {
                id: stage_root_id,
                owner: Arc::clone(&evaluator.resource_owner),
            });
            let continuation_value = LoweredValue::FsRoot(crate::runtime::value::FsRootValue {
                id: continuation_root_id,
                owner: Arc::clone(&evaluator.resource_owner),
            });

            let mut pipeline = IndexedStageEngine::new_frame(
                LoweredValue::List(vec![LoweredValue::Int(1)]),
                stages,
                span,
            )
            .unwrap();
            let mut slots = vec![LoweredValue::Unit; function_view.slot_count()];
            assert!(matches!(
                pipeline.next_frame(&mut evaluator, &execution, &PreparedInvocationBindings::default(), &mut slots),
                Ok(IndexedStageStep::Expr(_))
            ));
            pipeline.resume(ControlFlow::Continue(stage_value));
            assert!(matches!(
                pipeline.next_frame(&mut evaluator, &execution, &PreparedInvocationBindings::default(), &mut slots),
                Ok(IndexedStageStep::Block(_))
            ));
            // The callback receives a copy in its local slots; isolate the
            // accumulator's suspended retention path from that ordinary copy.
            slots.fill(LoweredValue::Unit);

            let frame = ProducerFrameState {
                applications: PreparedInvocationBindings::default(),
                work: vec![FrameWork::StageValue(Box::new(WorkStageValueState {
                    pipeline: Box::new(pipeline),
                    span,
                    next: FrameContinuation::BinaryRight(BinaryRightState {
                        op: BinaryOp::Add,
                        left: continuation_value,
                        consume: None,
                        span,
                        next: Box::new(FrameContinuation::Discard(span)),
                    }),
                }))],
                slots,
                slot_scopes: Vec::new(),
                defers: Vec::new(),
                block_scopes: Vec::new(),
                block_defer_offsets: Vec::new(),
                scope_id: child_scope,
            };
            let state = ScriptStreamState::new(RetainedFrameStream(frame));
            let mut stream = StreamValue::from_script(state);
            evaluator.register_returned_stream(&mut stream, span).unwrap();

            evaluator.transfer_owned_host_resources_in_stream(&stream, root_scope);

            for root_id in [stage_root_id, continuation_root_id] {
                assert_eq!(
                    evaluator.host_capabilities[&(root_id as usize - 1)].owner_scope,
                    root_scope
                );
            }
            evaluator.exit_owned_host_scope(child_scope).unwrap();
            assert!(evaluator.host_capabilities.contains_key(&(stage_root_id as usize - 1)));
            assert!(evaluator.host_capabilities.contains_key(&(continuation_root_id as usize - 1)));
        });
    }

    #[test]
    fn range_start_type_error_precedes_later_operand_effects() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"
proc later(divisor: Int) [] -> Int {
  print "later"
  1 / divisor
}
proc range_case(start: Int, divisor: Int) [] -> Any {
  range(start, later(divisor))
}
"#;
            let (program, source_id) = full_program(source);
            let function = program
                .symbol_owner()
                .with_current(|| Name::intern("range_case"));
            let function_view = program
                .function_view(LoweredFunctionKey::Name(function), CallableKind::Proc)
                .unwrap()
                .expect("range_case function is present");
            let execution = function_view.execution().unwrap();
            let range_instruction = function_instruction(&program, &execution, FullTag::ExprRange);
            let span = Span::new(source_id, 0, 0);
            let mut evaluator = Evaluator::new(Vec::new());
            evaluator.indexed_program = Some(Arc::clone(&program));
            let mut slots = vec![LoweredValue::Unit; function_view.slot_count()];
            slots[0] = LoweredValue::Str(Arc::from("bad start"));
            slots[1] = LoweredValue::Int(0);

            let error = evaluator
                .eval_indexed_expr_with_frames(
                    &execution,
                    None,
                    range_instruction,
                    &mut slots,
                    span,
                )
                .expect_err("invalid start bound fails before the later call");

            assert_eq!(error.kind, "type-error");
            assert!(error.message.contains("range start expected Int, found Str"));
            assert!(evaluator.stdout.is_empty(), "later operand ran: {:?}", evaluator.stdout);
        });
    }

    // Native scripts terminate on a runtime fault. Reusing that same evaluator
    // after the fault is a host lifecycle that only the library caller can test.
    #[test]
    fn nested_machine_depth_is_restored_after_an_execution_error() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"proc descend(n: Int) -> Int {
  let values = [n] |> map { |item|
    let next = item + 1
    descend(next)
  }
  values[0]
}
pure increment(n: Int) -> Int { n + 1 }
"#;
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("nested-machine-depth.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
            assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
            let (descend, increment) = parsed.arena.symbol_owner().with_current(|| {
                (Name::intern("descend"), Name::intern("increment"))
            });
            let span = Span::new(source_id, 0, 0);
            let error = evaluator
                .call_indexed_direct(
                    LoweredFunctionKey::Name(descend),
                    CallableKind::Proc,
                    &[Value::Int(0)],
                    span,
                )
                .expect("prepared recursive function")
                .expect_err("nested machines have a bounded depth");
            assert_eq!(error.kind, "stack-overflow");
            assert_eq!(evaluator.frame_machine_depth.load(Ordering::Relaxed), 0);
            let result = evaluator
                .call_indexed_direct(
                    LoweredFunctionKey::Name(increment),
                    CallableKind::Pure,
                    &[Value::Int(41)],
                    span,
                )
                .expect("prepared ordinary function")
                .expect("the failed call leaves the evaluator reusable");
            assert_eq!(result, Value::Int(42));
            assert_eq!(evaluator.frame_machine_depth.load(Ordering::Relaxed), 0);
        });
    }
}
