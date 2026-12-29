use super::{
    Arc, BTreeMap, BinaryOp, ControlFlow, Evaluator, FullExecution,
    FullStageTag, FullTag, LoweredProjectedReduceState, LoweredReduceProjection, LoweredValue,
    MapKey, Name, ParMapItemOutcome, ReduceByOp, RuntimeError, Span, StmtFlow, TraceKind, Traceback,
    ExprView, indexed_error, indexed_value,
    lowered_error_message, lowered_inline_stats_field_value,
    lowered_reduce_fields_owned, lowered_reduce_group_insert, lowered_reduce_key_value_owned,
    lowered_stats_field_value, lowered_str_value, lowered_value_from_runtime_any,
};
use super::operands::single_value_block_tail;
use super::serial_pipeline::ParMapCallback;
use super::values::capture_checked_error;
use crate::runtime::eval::{BindingStore, CoverageCounts, coverage_count};
use crate::runtime::eval::indexed::full::PreparedInvocationBindings;
use crate::runtime::eval::indexed::full::schema::{BoolView, IntView};
use crate::runtime::eval::indexed::full::decode::{ListView, RecordEntryView};
use crate::runtime::eval::LoweredRecordEntry;
use crate::trace::TraceEvent;

pub(super) fn worker_refused(error: &std::io::Error, span: Span) -> RuntimeError {
    RuntimeError::new("par-map", format!("could not start a worker: {error}")).with_span(span)
}

pub(super) struct ParMapWorkerOwnership {
    indexed_dynamic_functions: Arc<rustc_hash::FxHashMap<crate::symbol::QualifiedName, crate::runtime::eval::DynamicFunction>>,
    module_export_signatures: Arc<rustc_hash::FxHashMap<crate::runtime::value::FunctionName, crate::runtime::eval::ModuleExportSignature>>,
    binding_values: Arc<BindingStore>,
    binding_graph_edges: Arc<rustc_hash::FxHashMap<crate::runtime::eval::RuntimeBindingIdentity, Vec<u64>>>,
}

impl ParMapWorkerOwnership {
    pub(super) fn capture(worker: &Evaluator) -> Self {
        Self {
            indexed_dynamic_functions: Arc::clone(&worker.indexed_dynamic_functions),
            module_export_signatures: Arc::clone(&worker.module_export_signatures),
            binding_values: Arc::clone(&worker.binding_values),
            binding_graph_edges: Arc::clone(&worker.binding_graph_edges),
        }
    }
}

/// The output a worker buffered, which its stage writes to the parent's
/// streams once the worker is done.
#[derive(Default)]
pub(super) struct WorkerOutput {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl WorkerOutput {
    pub(super) fn take(worker: &mut Evaluator) -> Self {
        Self { stdout: std::mem::take(&mut worker.stdout), stderr: std::mem::take(&mut worker.stderr) }
    }

    pub(super) fn extend(&mut self, other: &Self) {
        self.stdout.extend_from_slice(&other.stdout);
        self.stderr.extend_from_slice(&other.stderr);
    }

    pub(super) fn adopt(self, evaluator: &mut Evaluator) {
        evaluator.stdout.extend(self.stdout);
        evaluator.stderr.extend(self.stderr);
    }
}

/// Whether a `par-map` item failed: by a runtime error, by a failure that is
/// propagating out of its callback, or by returning an `Err` from the
/// enclosing function, which is what `fail` does. Any other `return`, a
/// `break`, and a `continue` that leave the callback are not failures.
pub(super) fn par_map_item_failed(
    result: &Result<LoweredValue, RuntimeError>,
    flow: Option<&StmtFlow>,
) -> bool {
    result.is_err()
        || matches!(
            flow,
            Some(StmtFlow::Propagate(_) | StmtFlow::Return(LoweredValue::ResultErr(_)))
        )
}

#[derive(Debug)]
pub(super) enum IndexedItemPredicate {
    StringCompare {
        field: Name,
        field_span: Span,
        op: BinaryOp,
        value: Arc<str>,
    },
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Coverage { source: Arc<crate::source::SourceMap>, span: Span, predicate: Box<Self> },
}

#[derive(Debug)]
pub(super) enum IndexedScalarExpr {
    Int(IndexedIntExpr),
    Compare { op: BinaryOp, left: IndexedIntExpr, right: IndexedIntExpr },
    RemPow2IsZero { expr: IndexedIntExpr, mask: i64, negate: bool },
    CoveredBlock(IndexedCoveredBlock<Self>),
}

#[derive(Debug)]
pub(super) enum IndexedIntExpr {
    First,
    Second,
    Const(i64),
    Binary { op: BinaryOp, left: Box<Self>, right: Box<Self>, span: Span },
    CoveredBlock(IndexedCoveredBlock<Self>),
}

#[derive(Debug)]
pub(super) struct IndexedCoveredBlock<T> {
    source: Arc<crate::source::SourceMap>,
    statement_span: Span,
    value: Box<T>,
}

impl<T> IndexedCoveredBlock<T> {
    fn observe(&self, coverage: Option<&CoverageCounts>) {
        if let Some(coverage) = coverage {
            coverage_count(coverage, &self.source, self.statement_span, None, 1);
            #[cfg(test)]
            COVERED_PIPELINE_VALUE_BLOCKS.with(|count| count.set(count.get() + 1));
        }
    }
}

#[cfg(test)]
thread_local! {
    static COVERED_PIPELINE_VALUE_BLOCKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum IndexedScalarResult {
    Int(i64),
    Bool(bool),
}

impl IndexedScalarResult {
    pub(super) fn into_value(self) -> LoweredValue {
        match self {
            Self::Int(value) => LoweredValue::Int(value),
            Self::Bool(value) => LoweredValue::Bool(value),
        }
    }
}

const SCALAR_EXPR_DEPTH_LIMIT: usize = 16;

impl IndexedIntExpr {
    fn binding(slots: &[usize], slot: usize) -> Option<Self> {
        match slots.iter().position(|bound| *bound == slot) {
            Some(0) => Some(Self::First),
            Some(1) => Some(Self::Second),
            _ => None,
        }
    }

    fn eval<const N: usize>(&self, bindings: &[i64; N], coverage: Option<&CoverageCounts>) -> Result<i64, RuntimeError> {
        match self {
            Self::First => Ok(bindings[0]),
            Self::Second => Ok(bindings[1]),
            Self::Const(value) => Ok(*value),
            Self::Binary { op, left, right, span } => {
                let left = left.eval(bindings, coverage)?;
                let right = right.eval(bindings, coverage)?;
                crate::arith::checked_int_binary(*op, left, right)
                    .expect("prepared scalar arithmetic operation")
                    .map_err(|error| scalar_arithmetic_error(error, *span))
            }
            Self::CoveredBlock(block) => {
                block.observe(coverage);
                block.value.eval(bindings, coverage)
            }
        }
    }
}

#[cold]
fn scalar_arithmetic_error(error: crate::arith::IntArithmeticError, span: Span) -> RuntimeError {
    let (kind, message) = error.diagnostic();
    RuntimeError::new(kind, message).with_span(span)
}

impl IndexedScalarExpr {
    pub(super) fn returns_bool(&self) -> bool {
        match self {
            Self::Int(_) => false,
            Self::Compare { .. } | Self::RemPow2IsZero { .. } => true,
            Self::CoveredBlock(block) => block.value.returns_bool(),
        }
    }

    #[inline]
    pub(super) fn eval<const N: usize>(&self, bindings: &[i64; N], coverage: Option<&CoverageCounts>) -> Result<IndexedScalarResult, RuntimeError> {
        match self {
            Self::Int(expr) => expr.eval(bindings, coverage).map(IndexedScalarResult::Int),
            Self::RemPow2IsZero { expr, mask, negate } => {
                let value = expr.eval(bindings, coverage)?;
                Ok(IndexedScalarResult::Bool(crate::runtime::eval::lowered_ops::eval_rem_pow2_zero(value, *mask, *negate)))
            }
            Self::Compare { op, left, right } => {
                let left = left.eval(bindings, coverage)?;
                let right = right.eval(bindings, coverage)?;
                Ok(IndexedScalarResult::Bool(match op {
                    BinaryOp::Eq => left == right,
                    BinaryOp::Ne => left != right,
                    BinaryOp::Lt => left < right,
                    BinaryOp::Le => left <= right,
                    BinaryOp::Gt => left > right,
                    BinaryOp::Ge => left >= right,
                    _ => unreachable!("prepared scalar comparison"),
                }))
            }
            Self::CoveredBlock(block) => {
                block.observe(coverage);
                block.value.eval(bindings, coverage)
            }
        }
    }
}

impl Evaluator {
    /// A scalar for an integer expression. A covered value block records
    /// its sole statement when entered, before evaluating its tail, just
    /// as the frame route does. Other block shapes stay on their old route.
    pub(super) fn indexed_scalar_expr(
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &[usize],
        span: Span,
        coverage: bool,
    ) -> Result<Option<IndexedScalarExpr>, RuntimeError> {
        Self::indexed_scalar_node(execution, instruction, slots, span, coverage, 0)
    }

    fn indexed_scalar_node(
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &[usize],
        span: Span,
        coverage: bool,
        depth: usize,
    ) -> Result<Option<IndexedScalarExpr>, RuntimeError> {
        if depth >= SCALAR_EXPR_DEPTH_LIMIT {
            return Ok(None);
        }
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match tag {
            FullTag::IntInt | FullTag::IntSlot | FullTag::IntBinary => {
                return match IntView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                {
                    IntView::Int(value) => Ok(Some(IndexedScalarExpr::Int(IndexedIntExpr::Const(value)))),
                    IntView::Slot(slot) => {
                        Ok(IndexedIntExpr::binding(slots, slot).map(IndexedScalarExpr::Int))
                    }
                    IntView::Binary { op, left, right, span } => {
                        Self::indexed_scalar_binary(execution, op, left.raw(), right.raw(), slots, span, coverage, depth)
                    }
                    _ => Ok(None),
                };
            }
            FullTag::BoolIntCompare => {
                return match BoolView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                {
                    BoolView::IntCompare { op, left, right } => {
                        Self::indexed_scalar_binary(execution, op, left.raw(), right.raw(), slots, span, coverage, depth)
                    }
                    _ => Ok(None),
                };
            }
            FullTag::ExprValueBlock => {
                let ExprView::ValueBlock { mut body, span: block_span } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, span))?
                else {
                    return Ok(None);
                };
                let Some(value) = single_value_block_tail(execution, body.clone(), block_span)? else {
                    return Ok(None);
                };
                let Some(inner) = Self::indexed_scalar_node(execution, value, slots, span, coverage, depth + 1)? else {
                    return Ok(None);
                };
                if coverage {
                    let statement = body.next().transpose()
                        .map_err(|error| indexed_error(error, block_span))?
                        .expect("admitted value block has one statement");
                    if let Some(statement_span) = execution.statement_span(statement.raw()) {
                        let source = execution.shared_sources();
                        // An integer block stays an integer operand of a
                        // containing arithmetic or comparison. Do not move
                        // its hit above a possibly failing earlier operand.
                        return Ok(Some(match inner {
                            IndexedScalarExpr::Int(value) => IndexedScalarExpr::Int(IndexedIntExpr::CoveredBlock(IndexedCoveredBlock {
                                source, statement_span, value: Box::new(value),
                            })),
                            value => IndexedScalarExpr::CoveredBlock(IndexedCoveredBlock {
                                source, statement_span, value: Box::new(value),
                            }),
                        }));
                    }
                }
                return Ok(Some(inner));
            }
            FullTag::ExprInt | FullTag::ExprParam | FullTag::ExprBinary => {}
            _ => return Ok(None),
        }
        match ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? {
            ExprView::Int(value) => Ok(Some(IndexedScalarExpr::Int(IndexedIntExpr::Const(value)))),
            ExprView::Param(slot) => {
                Ok(IndexedIntExpr::binding(slots, slot).map(IndexedScalarExpr::Int))
            }
            ExprView::Binary { op, left, right, span } => {
                Self::indexed_scalar_binary(execution, op, left.raw(), right.raw(), slots, span, coverage, depth)
            }
            _ => Ok(None),
        }
    }

    fn indexed_scalar_binary(
        execution: &FullExecution<'_>,
        op: BinaryOp,
        left: u32,
        right: u32,
        slots: &[usize],
        span: Span,
        coverage: bool,
        depth: usize,
    ) -> Result<Option<IndexedScalarExpr>, RuntimeError> {
        if !matches!(
            op,
            BinaryOp::Add
                | BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Rem
                | BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
        ) {
            return Ok(None);
        }
        let Some(IndexedScalarExpr::Int(left)) = Self::indexed_scalar_node(execution, left, slots, span, coverage, depth + 1)? else {
            return Ok(None);
        };
        let Some(IndexedScalarExpr::Int(right)) = Self::indexed_scalar_node(execution, right, slots, span, coverage, depth + 1)? else {
            return Ok(None);
        };
        Ok(Some(match op {
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                if let Some(negate) = crate::runtime::eval::lowered_ops::rem_pow2_zero_negate(op) {
                    match (left, right) {
                        (
                            IndexedIntExpr::Binary { op: BinaryOp::Rem, left: inner, right: div, .. },
                            IndexedIntExpr::Const(0),
                        ) if let IndexedIntExpr::Const(divisor) = *div
                            && let Some(mask) = crate::runtime::eval::lowered_ops::pow2_rem_zero_mask(divisor) =>
                        {
                            return Ok(Some(IndexedScalarExpr::RemPow2IsZero { expr: *inner, mask, negate }));
                        }
                        (
                            IndexedIntExpr::Const(0),
                            IndexedIntExpr::Binary { op: BinaryOp::Rem, left: inner, right: div, .. },
                        ) if let IndexedIntExpr::Const(divisor) = *div
                            && let Some(mask) = crate::runtime::eval::lowered_ops::pow2_rem_zero_mask(divisor) =>
                        {
                            return Ok(Some(IndexedScalarExpr::RemPow2IsZero { expr: *inner, mask, negate }));
                        }
                        (left, right) => IndexedScalarExpr::Compare { op, left, right },
                    }
                } else {
                    IndexedScalarExpr::Compare { op, left, right }
                }
            }
            _ => IndexedScalarExpr::Int(IndexedIntExpr::Binary { op, left: Box::new(left), right: Box::new(right), span }),
        }))
    }

    /// Returned Result values stay in-band. A `?` failure leaves its
    /// `Propagate` flow pending, as in `map`, so the caller stops the stage and
    /// the enclosing function returns the `Err` instead of raising a runtime
    /// error.
    ///
    /// A settled callback that fails yields its `Err` instead. This evaluator
    /// may then hold what the failure interrupted, so it must run no further
    /// item.
    pub(super) fn eval_indexed_par_map_item(
        &mut self,
        execution: &FullExecution<'_>,
        applications: &PreparedInvocationBindings,
        callback: ParMapCallback,
        slots: &mut [LoweredValue],
        item: LoweredValue,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let result = self.run_indexed_par_map_item(execution, applications, callback, slots, item, span);
        if callback.settle { self.settle_par_map_item(result, span) } else { result }
    }

    fn settle_par_map_item(
        &mut self,
        result: Result<LoweredValue, RuntimeError>,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        match self.pending_value_block_flow.take() {
            Some(
                StmtFlow::Return(value @ LoweredValue::ResultErr(_))
                | StmtFlow::Propagate(value @ LoweredValue::ResultErr(_)),
            ) => {
                self.pending_traceback = None;
                return Ok(value);
            }
            flow => self.pending_value_block_flow = flow,
        }
        let mut error = match result {
            Err(error) => error,
            value => return value,
        };
        if error.within.is_some() || error.root_refresh_fault || self.stage_stop_observed {
            return Err(error);
        }
        self.service_pending_signal(span)?;
        self.shutdown_abort(span)?;
        error.propagated = true;
        let value = capture_checked_error(error)?;
        self.pending_traceback = None;
        Ok(value)
    }

    fn run_indexed_par_map_item(
        &mut self,
        execution: &FullExecution<'_>,
        applications: &PreparedInvocationBindings,
        ParMapCallback { slot, body, value, .. }: ParMapCallback,
        slots: &mut [LoweredValue],
        item: LoweredValue,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let _guard = self.enter_par_map_item();
        slots[slot] = item;
        let item_result = if let Some(body) = body {
            match self.eval_indexed_statement_block(execution, Some(applications), body, slots, span) {
                Ok(StmtFlow::None) => {
                    self.eval_indexed_callback_expr(execution, Some(applications), value, slots, span)
                }
                Ok(flow) => Ok(self.preserve_lexical_expression_flow(flow)),
                Err(error) => Err(error),
            }
        } else {
            self.eval_indexed_callback_expr(execution, Some(applications), value, slots, span)
        };
        match item_result? {
            ControlFlow::Continue(value) | ControlFlow::Break(value) => Ok(value),
        }
    }

    /// Runs `items` on `jobs` workers and returns the mapped values in input
    /// order. Once an item fails or leaves a control flow, workers start no
    /// further items. An item that fails also stops the items still running:
    /// their workers stop the children they run and fail at their next
    /// checkpoint. Of the items that ended on their own, the earliest that
    /// failed or left a flow decides the stage, and its flow and traceback
    /// are handed to this evaluator.
    pub(super) fn eval_indexed_par_map_parallel(
        &mut self,
        execution: &FullExecution<'_>,
        applications: &PreparedInvocationBindings,
        callback: ParMapCallback,
        slots: &[LoweredValue],
        items: Vec<LoweredValue>,
        jobs: usize,
        span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        let execution = execution.retained(self.indexed_program.as_ref()).ok_or_else(|| {
            RuntimeError::new("indexed-ir", "a par-map stage lost its executable program owner").with_span(span)
        })?;
        let stage_start = self.profile.as_ref().map(|_| std::time::Instant::now());
        self.profile_enter(crate::runtime::eval::SiteKind::ParMap, None, Some(span));
        let worker_count = jobs.min(items.len()).max(1);
        let item_count = items.len();
        let input_bytes = if self.profile.is_some() {
            let mut seen = rustc_hash::FxHashSet::default();
            items.iter().map(|item| { seen.clear(); crate::runtime::eval::retained_bytes(item, &mut seen) }).sum()
        } else { 0 };
        let setup_start = self.profile.as_ref().map(|_| std::time::Instant::now());
        let items: Arc<Vec<_>> = Arc::new(items.into_iter().map(|item| std::sync::Mutex::new(Some(item))).collect());
        let next_item = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let shared = self.lowered_worker_state();
        let symbols = execution.program().symbol_owner().clone();
        let base_slots: Arc<[LoweredValue]> = Arc::from(slots);
        let call_stack = self.call_stack.clone();
        let profiling = self.profile.is_some();
        let wait_start = profiling.then(std::time::Instant::now);
        let mut worker_profiles = Vec::new();
        let mut worker_timings = if profiling { vec![crate::runtime::eval::profile::WorkerTiming::default(); worker_count] } else { Vec::new() };
        let tracing = self.trace_enabled;
        let trace_limit = self.trace_limit;
        let mut worker_traces: Vec<(Vec<TraceEvent>, u64)> = (0..worker_count).map(|_| (Vec::new(), 0)).collect();
        // Set once any item fails or leaves a control flow, so no worker
        // starts another item.
        let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Set when the stage stops before its workers are done: when an item
        // fails, and when this evaluator gives the stage up at a deadline, on
        // cancellation, or while shutting down. A worker then stops the child
        // it is running and fails its item.
        let abandoned = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let scope_start = profiling.then(std::time::Instant::now);
        let (sender, receiver) = std::sync::mpsc::sync_channel(worker_count);
        let mut workers = Vec::with_capacity(worker_count);
        // The workers take items from one queue, so a stage goes on with those
        // that started and fails only without any.
        let mut refused = None;
        for chunk_index in 0..worker_count {
            let items = Arc::clone(&items);
            let next_item = Arc::clone(&next_item);
            let shared = Arc::clone(&shared);
            let stopped = Arc::clone(&stopped);
            let sender = sender.clone();
            let symbols = symbols.clone();
            let base_slots = Arc::clone(&base_slots);
            let call_stack = call_stack.clone();
            let abandoned = Arc::clone(&abandoned);
            let execution = execution.thread_local();
            let applications = applications.clone();
            let work = move || {
                let worker_start = std::time::Instant::now();
                let mut timing = crate::runtime::eval::profile::WorkerTiming::default();
                if let Some(start) = stage_start { timing.start_delay_ns = worker_start.duration_since(start).as_nanos().try_into().unwrap_or(u64::MAX); }
                let allocation_stage = crate::mem_track::begin_worker_stage();
                let _symbols = symbols.enter();
                let new_worker = || {
                    let _setup = allocation_stage
                        .scope(crate::mem_track::WorkerAllocationScope::Setup);
                    let mut worker = Evaluator::new_lowered_worker(&shared);
                    worker.obey_stage_abandonment(Arc::clone(&abandoned));
                    // A traceback built in the callback names the
                    // functions that are running the stage.
                    worker.call_stack = call_stack.clone();
                    worker.trace_enabled = tracing;
                    worker.trace_limit = trace_limit;
                    (worker, base_slots.to_vec())
                };
                let (mut worker, mut worker_slots) = new_worker();
                if profiling { worker.profile = Some(Box::default()); }
                let mut output = WorkerOutput::default();
                let mut ownerships = Vec::with_capacity(1);
                let mut results = {
                    let _results = allocation_stage
                        .scope(crate::mem_track::WorkerAllocationScope::ParMapResults);
                    Vec::with_capacity(item_count / worker_count)
                };
                let mut first_item = None;
                let mut last_item = None;
                {
                    let _items = allocation_stage
                        .scope(crate::mem_track::WorkerAllocationScope::ParMapItem);
                    loop {
                        if stopped.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        let item_index = next_item.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(item_index) else { break; };
                        let item = item.lock().expect("par-map item lock poisoned").take().expect("par-map item already claimed");
                        if profiling { let now = std::time::Instant::now(); if first_item.is_none() { timing.setup_ns = now.duration_since(worker_start).as_nanos().try_into().unwrap_or(u64::MAX); first_item = Some(now); } timing.items += 1; }
                        if tracing {
                            worker.trace_lowered_parallel_job(
                                TraceKind::ParallelJobStart,
                                "par-map",
                                item_index,
                                None,
                                span,
                            );
                        }
                        let result = worker.eval_indexed_par_map_item(
                            &execution,
                            &applications,
                            callback,
                            &mut worker_slots,
                            item,
                            span,
                        );
                        if profiling { last_item = Some(std::time::Instant::now()); }
                        if tracing {
                            worker.trace_lowered_parallel_job(
                                TraceKind::ParallelJobEnd,
                                "par-map",
                                item_index,
                                None,
                                span,
                            );
                        }
                        let flow = worker.pending_value_block_flow.take();
                        let traceback = worker.pending_traceback.take();
                        let interrupted = worker.take_stage_stop_observed();
                        if result.is_err() || flow.is_some() {
                            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        if par_map_item_failed(&result, flow.as_ref()) {
                            abandoned.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        if callback.settle && matches!(result, Ok(LoweredValue::ResultErr(_))) {
                            if let Some(error) = worker.finish_owned_resources() {
                                worker.report_cleanup_error(&error, span);
                            }
                            output.extend(&WorkerOutput::take(&mut worker));
                            ownerships.push(ParMapWorkerOwnership::capture(&worker));
                            let (next, next_slots) = new_worker();
                            let mut ended = std::mem::replace(&mut worker, next);
                            worker_slots = next_slots;
                            worker.profile = ended.profile.take();
                            worker.trace_events = std::mem::take(&mut ended.trace_events);
                            worker.trace_dropped_events = ended.trace_dropped_events;
                        }
                        results.push((
                            item_index,
                            ParMapItemOutcome {
                                result,
                                flow,
                                traceback,
                                interrupted,
                            },
                        ));
                    }
                }
                if let Some(error) = worker.finish_owned_resources() {
                    worker.report_cleanup_error(&error, span);
                }
                if let (Some(first), Some(last)) = (first_item, last_item) { timing.busy_ns = last.duration_since(first).as_nanos().try_into().unwrap_or(u64::MAX); }
                timing.wall_ns = crate::runtime::eval::profile::nanos(worker_start);
                if profiling { timing.worker_alloc_peak_bytes = crate::mem_track::snapshot().peak_bytes as u64; }
                output.extend(&WorkerOutput::take(&mut worker));
                ownerships.push(ParMapWorkerOwnership::capture(&worker));
                (
                    results,
                    output,
                    (std::mem::take(&mut worker.trace_events), worker.trace_dropped_events),
                    worker.profile.take(),
                    timing,
                    ownerships,
                )
            };
            // The stage waits for every worker, so the receiver is there.
            // Were it gone, there would be no one to report to.
            let deliver = move |report| {
                let _ = sender.send((chunk_index, report));
            };
            let worker = crate::runtime::worker_pool::start(
                super::super::super::debug_test_eval_stack_size(12 * 1024 * 1024),
                work,
                deliver,
            );
            match worker {
                Ok(worker) => workers.push(worker),
                Err(error) => {
                    refused = Some(error);
                    break;
                }
            }
        }
        let spawn_end = profiling.then(std::time::Instant::now);
        drop(sender);
        let mut completed: Vec<Option<(Vec<(usize, ParMapItemOutcome)>, WorkerOutput, Vec<ParMapWorkerOwnership>)>> =
            (0..workers.len()).map(|_| None).collect();
        let mut remaining = workers.len();
        let mut panicked = false;
        // The stage never returns before its workers do: they report on this
        // channel and own children that must be gone when the stage is. When
        // this evaluator has to give the stage up, it raises `abandoned`,
        // keeps waiting, and fails with the reason once every worker is back.
        let mut gave_up = refused
            .filter(|_| workers.is_empty())
            .map(|error| worker_refused(&error, span));
        let since = std::time::Instant::now();
        while remaining > 0 {
            match receiver.recv_timeout(self.worker_wait(since)) {
                Ok((chunk_index, Some((results, worker_output, events, profile, timing, ownerships)))) => {
                    worker_profiles.push((profile, timing.wall_ns));
                    if profiling { worker_timings[chunk_index] = timing; }
                    completed[chunk_index] = Some((results, worker_output, ownerships));
                    worker_traces[chunk_index] = events;
                    remaining -= 1;
                }
                Ok((_, None)) => {
                    panicked = true;
                    remaining -= 1;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    gave_up = Some(
                        RuntimeError::new("par-map", "worker exited without returning its results")
                            .with_span(span),
                    );
                    break;
                }
            }
            if gave_up.is_some() {
                continue;
            }
            let reason = self
                .service_pending_signal(span)
                .and_then(|()| self.shutdown_abort(span))
                .err();
            if let Some(reason) = reason {
                stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                abandoned.store(true, std::sync::atomic::Ordering::Relaxed);
                gave_up = Some(reason);
            }
        }
        for worker in workers {
            crate::runtime::worker_pool::release(worker);
        }
        assert!(!panicked, "lowered par-map worker thread panicked");
        let outcome = match gave_up {
            Some(reason) => Err(reason),
            None => self.finish_par_map_stage(completed, item_count, span),
        };
        let parent_wait_ns = spawn_end.map(crate::runtime::eval::profile::nanos).unwrap_or(0);
        self.profile_opaque("parallel-wait", span, wait_start, false);
        let parent_setup_ns = setup_start.zip(scope_start).map(|(start, end)| end.duration_since(start).as_nanos().try_into().unwrap_or(u64::MAX)).unwrap_or(0);
        let parent_spawn_ns = scope_start.zip(spawn_end).map(|(start, end)| end.duration_since(start).as_nanos().try_into().unwrap_or(u64::MAX)).unwrap_or(0);
        if let Some(profile) = &mut self.profile {
            if outcome.is_err() || abandoned.load(std::sync::atomic::Ordering::Relaxed) || worker_profiles.len() != worker_count { profile.dropped = profile.dropped.saturating_add(1); }
            let critical_ns = worker_timings.iter().map(|worker| worker.start_delay_ns.saturating_add(worker.wall_ns)).max().unwrap_or(0);
            let buffered_results = worker_timings.iter().map(|worker| worker.items).sum();
            let mut seen = rustc_hash::FxHashSet::default();
            let mut buffered_bytes = 0;
            let mut buffered_item_max_bytes = 0;
            if let Ok((results, _)) = &outcome {
                for value in results { seen.clear(); let size = crate::runtime::eval::retained_bytes(value, &mut seen); buffered_bytes += size; buffered_item_max_bytes = buffered_item_max_bytes.max(size); }
            }
            profile.stage(crate::runtime::eval::profile::StageTiming { span, path: None, executions: 1, items: item_count as u64, workers: worker_count as u64, worker: worker_timings, critical_ns, parent_setup_ns, parent_spawn_ns, parent_wait_ns, buffered_results, buffered_bytes, buffered_item_max_bytes, input_bytes });
            for (worker, wall_ns) in worker_profiles {
                if let Some(worker) = worker { profile.merge_worker(*worker, span, wall_ns); } else { profile.dropped = profile.dropped.saturating_add(1); }
            }
        }
        self.profile_exit();
        for (events, dropped) in worker_traces {
            self.adopt_worker_trace(events, dropped);
        }
        let (chunks, output) = outcome?;
        output.adopt(self);
        Ok(chunks)
    }

    /// Adopts what the workers of a finished stage own and returns their
    /// values in input order, or the failure or flow of the earliest item
    /// that ended on its own.
    fn finish_par_map_stage(
        &mut self,
        completed: Vec<Option<(Vec<(usize, ParMapItemOutcome)>, WorkerOutput, Vec<ParMapWorkerOwnership>)>>,
        item_count: usize,
        span: Span,
    ) -> Result<(Vec<LoweredValue>, WorkerOutput), RuntimeError> {
        let mut bindings_added = false;
        for completed in &completed {
            let Some((_, _, ownerships)) = completed else { continue };
            for ownership in ownerships {
                bindings_added |= self.adopt_par_map_worker_ownership(ownership);
            }
        }
        if bindings_added {
            self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        }
        self.prune_binding_values();
        let mut ordered: Vec<Option<ParMapItemOutcome>> =
            (0..item_count).map(|_| None).collect();
        let mut output = WorkerOutput::default();
        for completed in completed {
            let (mut results, worker_output, _) = completed.expect("par-map worker missing");
            for (item_index, result) in results.drain(..) {
                ordered[item_index] = Some(result);
            }
            output.extend(&worker_output);
        }
        // Items skipped after a failure have no outcome, and an item the
        // stage interrupted did not end on its own. Of the others, the
        // earliest that failed or left a flow decides the stage.
        let mut results = Vec::with_capacity(item_count);
        for (item_index, outcome) in ordered.into_iter().enumerate() {
            let Some(ParMapItemOutcome {
                result,
                flow,
                traceback,
                interrupted,
            }) = outcome
            else {
                continue;
            };
            if interrupted && (result.is_err() || flow.is_some()) {
                continue;
            }
            let value = result.map_err(|error| {
                self.stream_item_runtime_error_before_unwind("par-map", item_index, error)
            })?;
            if let Some(flow) = flow {
                self.pending_value_block_flow = Some(flow);
                self.pending_traceback = traceback;
                return Ok((results, output));
            }
            results.push(value);
        }
        // Every stop has a cause: an item that ended on its own, found
        // above, or this evaluator giving the stage up, returned earlier.
        if results.len() != item_count {
            return Err(
                RuntimeError::new("par-map", "an item was skipped without a failure")
                    .with_span(span),
            );
        }
        Ok((results, output))
    }

    // Fused workers use the same projection as the ordinary reduce-by handler:
    // simple record sums update accumulators without rebuilding each output
    // record.
    pub(super) fn eval_indexed_reduce_rows(
        &mut self,
        execution: &FullExecution<'_>,
        rows: Vec<LoweredValue>,
        reduce_item_slot: usize,
        reduce_body: u32,
        reduce_value: u32,
        op: ReduceByOp,
        projection: &mut Option<LoweredProjectedReduceState>,
        slots: &mut [LoweredValue],
        groups: &mut BTreeMap<String, LoweredValue>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        for row in rows {
            if let Some(projection) = projection.as_mut() {
                self.eval_lowered_projected_reduce_by_item(projection, row, groups, span)?;
                continue;
            }
            slots[reduce_item_slot] = row;
            match self.eval_indexed_statement_block(execution, None, reduce_body, slots, span)? {
                StmtFlow::None => {}
                flow => {
                    self.pending_value_block_flow = Some(flow);
                    return Ok(());
                }
            }
            let output = match self.eval_indexed_expr(execution, reduce_value, slots, span)? {
                ControlFlow::Continue(value) => value,
                ControlFlow::Break(value) => {
                    if self.pending_value_block_flow.is_some() {
                        return Ok(());
                    }
                    return Err(
                        RuntimeError::new("par-map-reduce", lowered_error_message(&value))
                            .with_span(span),
                    );
                }
            };
            let (key, value) = lowered_reduce_fields_owned(output, "key", "value", span)?;
            let key = lowered_reduce_key_value_owned(key, span)?;
            lowered_reduce_group_insert(groups, key, value, op, span)?;
        }
        slots[reduce_item_slot] = LoweredValue::Unit;
        Ok(())
    }

    pub(super) fn lowered_flat_map_rows(
        &mut self,
        value: LoweredValue,
        span: Span,
    ) -> Result<Vec<LoweredValue>, RuntimeError> {
        match value.materialize_list() {
            LoweredValue::List(values) => Ok(values),
            LoweredValue::SharedList(values) => self.clone_shared_items(&values, span),
            LoweredValue::DenseList(values) => Ok(values.to_values()),
            LoweredValue::Stream(stream) => self
                .collect_stream_values(*stream, span)?
                .into_iter()
                .map(|value| {
                    lowered_value_from_runtime_any(&value).ok_or_else(|| {
                        RuntimeError::new(
                            "type-error",
                            format!("flat-map produced unsupported {}", value.type_name()),
                        )
                        .with_span(span)
                    })
                })
                .collect(),
            other => Err(RuntimeError::new(
                "type-error",
                format!(
                    "flat-map expected List or Stream, found {}",
                    other.type_name()
                ),
            )
            .with_span(span)),
        }
    }

    pub(super) fn adopt_par_map_worker_ownership(&mut self, ownership: &ParMapWorkerOwnership) -> bool {
        let mut bindings_added = false;
        if !Arc::ptr_eq(&ownership.indexed_dynamic_functions, &self.indexed_dynamic_functions) {
            for (name, function) in ownership.indexed_dynamic_functions.iter() {
                if !self.indexed_dynamic_functions.contains_key(name) {
                    self.dynamic_functions_mut().insert(*name, function.clone());
                }
            }
        }
        if !Arc::ptr_eq(&ownership.module_export_signatures, &self.module_export_signatures)
            && !ownership.module_export_signatures.is_empty()
        {
            let signatures = Arc::make_mut(&mut self.module_export_signatures);
            for (name, signature) in ownership.module_export_signatures.iter() {
                signatures.entry(*name).or_insert_with(|| signature.clone());
            }
        }
        let program_namespace = self
            .indexed_program
            .as_ref()
            .map(|program| program.binding_namespace());
        let foreign = |identity: &crate::runtime::eval::RuntimeBindingIdentity| {
            identity.namespace != 0 && Some(identity.namespace) != program_namespace
        };
        if !Arc::ptr_eq(&ownership.binding_values, &self.binding_values) {
            for (identity, binding) in ownership.binding_values.iter() {
                if foreign(identity) && !self.binding_values.contains_key(identity) {
                    Arc::make_mut(&mut self.binding_values).insert(identity.clone(), binding.clone());
                    bindings_added = true;
                }
            }
        }
        if !Arc::ptr_eq(&ownership.binding_graph_edges, &self.binding_graph_edges) {
            for (identity, edges) in ownership.binding_graph_edges.iter() {
                if foreign(identity) && !self.binding_graph_edges.contains_key(identity) {
                    Arc::make_mut(&mut self.binding_graph_edges).insert(identity.clone(), edges.clone());
                }
            }
        }
        bindings_added
    }

    pub(super) fn eval_indexed_par_map_flat_map_reduce_by(
        &mut self,
        execution: &FullExecution<'_>,
        applications: &PreparedInvocationBindings,
        callback: ParMapCallback,
        flatten: bool,
        reduce_item_slot: usize,
        reduce_body: u32,
        reduce_value: u32,
        op: ReduceByOp,
        slots: &[LoweredValue],
        items: Vec<LoweredValue>,
        jobs: usize,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        if let Some(profile) = &mut self.profile { profile.dropped = profile.dropped.saturating_add(1); }
        let worker_count = jobs.min(items.len()).max(1);
        let chunk_size = items.len().div_ceil(worker_count);
        let shared = self.lowered_worker_state();
        let symbols = execution.program().symbol_owner().clone();
        let base_slots = slots.to_vec();
        let call_stack = self.call_stack.clone();
        // Set once a chunk fails or leaves a control flow, so no worker starts
        // another item. Chunks are contiguous, so the earliest chunk that
        // failed on its own holds the earliest such item that ran.
        let stopped = std::sync::atomic::AtomicBool::new(false);
        // Set when the stage stops before its workers are done: when a chunk
        // fails, and when this evaluator gives the stage up. A worker then
        // stops the child it is running and fails.
        let abandoned = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let completed = std::thread::scope(|scope| {
            let mut workers = Vec::with_capacity(worker_count);
            let mut refused = None;
            for (chunk_index, chunk) in items.chunks(chunk_size).enumerate() {
                let chunk = chunk.to_vec();
                let shared = &shared;
                let stopped = &stopped;
                let symbols = symbols.clone();
                let base_slots = base_slots.clone();
                let call_stack = call_stack.clone();
                let abandoned = &abandoned;
                let execution = execution.thread_local();
                let worker = std::thread::Builder::new()
                    .stack_size(super::super::super::debug_test_eval_stack_size(12 * 1024 * 1024))
                    .spawn_scoped(scope, move || {
                        let allocation_stage = crate::mem_track::begin_worker_stage();
                        let _symbols = symbols.enter();
                        let (mut worker, mut worker_slots, mut groups) = {
                            let _setup = allocation_stage
                                .scope(crate::mem_track::WorkerAllocationScope::Setup);
                            let mut worker = Evaluator::new_lowered_worker(shared);
                            worker.obey_stage_abandonment(Arc::clone(abandoned));
                            worker.call_stack = call_stack;
                            (worker, base_slots, BTreeMap::new())
                        };
                        let result = (|| {
                            let mut projection = Self::indexed_reduce_projection(
                                &execution,
                                reduce_item_slot,
                                reduce_body,
                                reduce_value,
                                op,
                                span,
                            )?
                            .map(LoweredProjectedReduceState::new);
                            for item in chunk {
                                if stopped.load(std::sync::atomic::Ordering::Relaxed) {
                                    break;
                                }
                                let mapped = {
                                    let _item = allocation_stage
                                        .scope(crate::mem_track::WorkerAllocationScope::ParMapItem);
                                    worker.eval_indexed_par_map_item(
                                        &execution,
                                        applications,
                                        callback,
                                        &mut worker_slots,
                                        item,
                                        span,
                                    )?
                                };
                                if worker.pending_value_block_flow.is_some() {
                                    break;
                                }
                                {
                                    let _reduce = allocation_stage.scope(
                                        crate::mem_track::WorkerAllocationScope::FusedReduceItem,
                                    );
                                    let rows = if flatten {
                                        worker.lowered_flat_map_rows(mapped, span)?
                                    } else {
                                        vec![mapped]
                                    };
                                    worker.eval_indexed_reduce_rows(
                                        &execution,
                                        rows,
                                        reduce_item_slot,
                                        reduce_body,
                                        reduce_value,
                                        op,
                                        &mut projection,
                                        &mut worker_slots,
                                        &mut groups,
                                        span,
                                    )?;
                                }
                                if worker.pending_value_block_flow.is_some() {
                                    break;
                                }
                            }
                            Ok::<_, RuntimeError>(groups)
                        })();
                        let flow = worker.pending_value_block_flow.take();
                        let interrupted = worker.take_stage_stop_observed();
                        if result.is_err() || flow.is_some() {
                            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        let failed = match &result {
                            Ok(_) => par_map_item_failed(&Ok(LoweredValue::Unit), flow.as_ref()),
                            Err(_) => true,
                        };
                        if failed {
                            abandoned.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        let traceback = worker.pending_traceback.take();
                        if let Some(error) = worker.finish_owned_resources() {
                            worker.report_cleanup_error(&error, span);
                        }
                        let ownership = ParMapWorkerOwnership::capture(&worker);
                        (
                            chunk_index,
                            result,
                            WorkerOutput::take(&mut worker),
                            flow,
                            traceback,
                            interrupted,
                            ownership,
                        )
                    });
                match worker {
                    Ok(worker) => workers.push(worker),
                    Err(error) => {
                        stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        abandoned.store(true, std::sync::atomic::Ordering::Relaxed);
                        refused = Some(error);
                        break;
                    }
                }
            }
            let mut completed: Vec<
                Option<(
                    Result<BTreeMap<String, LoweredValue>, RuntimeError>,
                    WorkerOutput,
                    Option<StmtFlow>,
                    Option<Traceback>,
                    bool,
                    ParMapWorkerOwnership,
                )>,
            > = (0..workers.len()).map(|_| None).collect();
            // As in `par-map`, the stage waits for every worker even when it
            // has to give the stage up, and fails with the reason afterwards.
            let mut gave_up = refused.map(|error| worker_refused(&error, span));
            while !workers.is_empty() {
                let mut index = 0;
                let mut progress = false;
                while index < workers.len() {
                    if workers[index].is_finished() {
                        let worker = workers.swap_remove(index);
                        let (chunk_index, result, worker_output, flow, traceback, interrupted, ownership) =
                            worker.join().expect("fused par-map worker thread panicked");
                        completed[chunk_index] =
                            Some((result, worker_output, flow, traceback, interrupted, ownership));
                        progress = true;
                    } else {
                        index += 1;
                    }
                }
                if gave_up.is_none() {
                    let reason = self
                        .service_pending_signal(span)
                        .and_then(|()| self.shutdown_abort(span))
                        .err();
                    if let Some(reason) = reason {
                        stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        abandoned.store(true, std::sync::atomic::Ordering::Relaxed);
                        gave_up = Some(reason);
                    }
                }
                if !progress {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            match gave_up {
                Some(reason) => Err(reason),
                None => Ok(completed),
            }
        })?;
        for (_, output, _, _, _, _) in completed.iter().flatten() {
            self.stdout.extend_from_slice(&output.stdout);
            self.stderr.extend_from_slice(&output.stderr);
        }
        let mut bindings_added = false;
        for entry in completed.iter().flatten() {
            bindings_added |= self.adopt_par_map_worker_ownership(&entry.5);
        }
        if bindings_added {
            self.binding_keys_revision = self.binding_keys_revision.wrapping_add(1);
        }
        self.prune_binding_values();
        let mut groups = BTreeMap::new();
        let mut decided = false;
        let mut interrupted_chunks = false;
        for completed in completed {
            let (result, _, flow, traceback, interrupted, _) =
                completed.expect("fused par-map worker missing");
            // A chunk the stage interrupted did not end on its own: the
            // chunk that stopped the stage decides it.
            if interrupted && (result.is_err() || flow.is_some()) {
                interrupted_chunks = true;
                continue;
            }
            if result.is_err() || flow.is_some() {
                decided = true;
            }
            let result = result?;
            if let Some(flow) = flow {
                self.pending_value_block_flow = Some(flow);
                self.pending_traceback = traceback;
                break;
            }
            for (key, value) in result {
                lowered_reduce_group_insert(&mut groups, key, value, op, span)?;
            }
        }
        // Every stop has a cause: a chunk that ended on its own, found above,
        // or this evaluator giving the stage up, returned earlier.
        if interrupted_chunks && !decided {
            return Err(
                RuntimeError::new("par-map", "a chunk was stopped without a failure")
                    .with_span(span),
            );
        }
        Ok(LoweredValue::Map(Arc::new(
            groups
                .into_iter()
                .map(|(key, value)| (MapKey::from(key), value))
                .collect(),
        )))
    }

    pub(super) fn indexed_stage_name(tag: FullStageTag) -> &'static str {
        match tag {
            FullStageTag::TextLines => "text.lines",
            FullStageTag::JsonLines => "json.lines",
            FullStageTag::Where | FullStageTag::WhereBlock => "where",
            FullStageTag::Map | FullStageTag::MapBlock => "map",
            FullStageTag::FlatMap | FullStageTag::FlatMapBlock => "flat-map",
            FullStageTag::BytesChunks => "bytes.chunks",
            FullStageTag::BatchCount
            | FullStageTag::BatchMaxArgv
            | FullStageTag::BatchMaxBytes
            | FullStageTag::BatchLimits => "batch",
            FullStageTag::Shuffle => "shuffle",
            FullStageTag::Fold => "fold",
            FullStageTag::ReduceBy | FullStageTag::ReduceByConfigured => "reduce-by",
            FullStageTag::ParMap | FullStageTag::ParMapBlock => "par-map",
            FullStageTag::ParMapFlatMapReduceBy => "par-map",
            FullStageTag::Tee => "tee",
            FullStageTag::Each => "each",
            FullStageTag::TablePrint | FullStageTag::TablePrintConfigured => "table.print",
            FullStageTag::Enumerate => "enumerate",
            FullStageTag::Zip => "zip",
            FullStageTag::Sort => "sort",
            FullStageTag::SortBy => "sort-by",
            FullStageTag::GroupBy => "group-by",
            FullStageTag::CountBy | FullStageTag::Count => "count",
            FullStageTag::Any | FullStageTag::AnyBlock => "any",
            FullStageTag::All | FullStageTag::AllBlock => "all",
            FullStageTag::UniqueBy => "unique-by",
            FullStageTag::Sum => "sum",
            FullStageTag::Collect => "collect",
            FullStageTag::First => "first",
            FullStageTag::Last => "last",
            FullStageTag::Min => "min",
            FullStageTag::Max => "max",
            FullStageTag::Take => "take",
            FullStageTag::Drop => "drop",
            FullStageTag::Repeat => "repeat",
            FullStageTag::Range => "range",
        }
    }

    pub(super) fn indexed_field_projection(
        execution: &FullExecution<'_>,
        instruction: u32,
        item_slot: usize,
        span: Span,
    ) -> Result<Option<Name>, RuntimeError> {
        Ok(Self::indexed_field_projection_with_span(execution, instruction, item_slot, span)?
            .map(|(name, _)| name))
    }

    pub(super) fn indexed_field_projection_with_span(
        execution: &FullExecution<'_>,
        instruction: u32,
        item_slot: usize,
        span: Span,
    ) -> Result<Option<(Name, Span)>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag != FullTag::ExprField {
            return Ok(None);
        }
        let ExprView::Field {
            base,
            name,
            span: field_span,
        } =
            ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("field tag has a matching borrowed view")
        };
        let (base_tag, base_payload) = indexed_value(execution.instruction_id(base.raw()), span)?;
        if base_tag != FullTag::ExprParam {
            return Ok(None);
        }
        let ExprView::Param(slot) = ExprView::decode(execution, base_tag, base_payload)
            .map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("parameter tag has a matching borrowed view")
        };
        Ok((slot == item_slot).then_some((name, field_span)))
    }

    fn indexed_binary_parts(
        execution: &FullExecution<'_>,
        instruction: u32,
        span: Span,
    ) -> Result<Option<(BinaryOp, u32, u32)>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag != FullTag::ExprBinary {
            return Ok(None);
        }
        let ExprView::Binary {
            op, left, right, ..
        } = ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("binary tag has a matching borrowed view")
        };
        Ok(Some((op, left.raw(), right.raw())))
    }

    fn indexed_string_literal<'execution>(
        execution: &'execution FullExecution<'_>,
        instruction: u32,
        span: Span,
    ) -> Result<Option<&'execution str>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag != FullTag::ExprStr {
            return Ok(None);
        }
        let ExprView::Str(value) =
            ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("string tag has a matching borrowed view")
        };
        Ok(Some(value))
    }

    fn indexed_string_comparison<'execution>(
        execution: &'execution FullExecution<'_>,
        instruction: u32,
        item_slot: usize,
        span: Span,
    ) -> Result<Option<(Name, Span, BinaryOp, &'execution str)>, RuntimeError> {
        let Some((op @ (BinaryOp::Eq | BinaryOp::Ne), left, right)) =
            Self::indexed_binary_parts(execution, instruction, span)?
        else {
            return Ok(None);
        };
        if let Some((field, field_span)) =
            Self::indexed_field_projection_with_span(execution, left, item_slot, span)?
            && let Some(value) = Self::indexed_string_literal(execution, right, span)?
        {
            return Ok(Some((field, field_span, op, value)));
        }
        if let Some((field, field_span)) =
            Self::indexed_field_projection_with_span(execution, right, item_slot, span)?
            && let Some(value) = Self::indexed_string_literal(execution, left, span)?
        {
            return Ok(Some((field, field_span, op, value)));
        }
        Ok(None)
    }

    pub(super) fn indexed_item_predicate(
        execution: &FullExecution<'_>,
        instruction: u32,
        item_slot: usize,
        span: Span,
        coverage: bool,
    ) -> Result<Option<IndexedItemPredicate>, RuntimeError> {
        let Some((op, left, right)) = Self::indexed_binary_parts(execution, instruction, span)?
        else {
            return Ok(None);
        };
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let left_span = if coverage { execution.statement_span(left) } else { None };
                let right_span = if coverage { execution.statement_span(right) } else { None };
                let Some(left) = Self::indexed_item_predicate(execution, left, item_slot, span, coverage)?
                else {
                    return Ok(None);
                };
                let Some(right) = Self::indexed_item_predicate(execution, right, item_slot, span, coverage)?
                else {
                    return Ok(None);
                };
                let left = if let Some(span) = left_span { IndexedItemPredicate::Coverage { source: execution.shared_sources(), span, predicate: Box::new(left) } } else { left };
                let right = if let Some(span) = right_span { IndexedItemPredicate::Coverage { source: execution.shared_sources(), span, predicate: Box::new(right) } } else { right };
                Ok(Some(if op == BinaryOp::And {
                    IndexedItemPredicate::And(Box::new(left), Box::new(right))
                } else {
                    IndexedItemPredicate::Or(Box::new(left), Box::new(right))
                }))
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let Some((field, field_span, op, value)) =
                    Self::indexed_string_comparison(execution, instruction, item_slot, span)?
                else {
                    return Ok(None);
                };
                Ok(Some(IndexedItemPredicate::StringCompare {
                    field,
                    field_span,
                    op,
                    value: Arc::from(value),
                }))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn eval_indexed_item_predicate(
        &mut self,
        predicate: &IndexedItemPredicate,
        item: &LoweredValue,
    ) -> Result<bool, RuntimeError> {
        match predicate {
            IndexedItemPredicate::StringCompare {
                field,
                field_span,
                op,
                value,
            } => {
                let field_value = self
                    .indexed_borrowed_field_value(item, *field, *field_span)?
                    .ok_or_else(|| {
                        RuntimeError::new("missing-field", field.to_string()).with_span(*field_span)
                    })?;
                let equal = lowered_str_value(&field_value).is_some_and(|text| text == value.as_ref());
                Ok(if *op == BinaryOp::Eq { equal } else { !equal })
            }
            IndexedItemPredicate::And(left, right) => Ok(self
                .eval_indexed_item_predicate(left, item)?
                && self.eval_indexed_item_predicate(right, item)?),
            IndexedItemPredicate::Or(left, right) => Ok(self
                .eval_indexed_item_predicate(left, item)?
                || self.eval_indexed_item_predicate(right, item)?),
            IndexedItemPredicate::Coverage { source, span, predicate } => {
                let result = self.eval_indexed_item_predicate(predicate, item)?;
                self.coverage_decision(source, *span, "bool", result);
                Ok(result)
            }
        }
    }

    pub(super) fn indexed_field_chain_ref<'slots>(
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &'slots [LoweredValue],
        span: Span,
    ) -> Result<Option<&'slots LoweredValue>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match tag {
            FullTag::ExprParam => {
                let ExprView::Param(slot) = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("parameter tag has a matching borrowed view")
                };
                slots.get(slot).map(Some).ok_or_else(|| {
                    RuntimeError::new("indexed-ir", "field base slot is out of bounds")
                        .with_span(span)
                })
            }
            FullTag::ExprField => {
                let ExprView::Field {
                    base,
                    name,
                    span: field_span,
                } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, span))?
                else {
                    unreachable!("field tag has a matching borrowed view")
                };
                let Some(base) =
                    Self::indexed_field_chain_ref(execution, base.raw(), slots, field_span)?
                else {
                    return Ok(None);
                };
                match base {
                    LoweredValue::Record(_) | LoweredValue::Module(_) | LoweredValue::RecordVec(_) => {
                        super::values::indexed_record_field(execution, base, name).map(Some).ok_or_else(|| {
                            RuntimeError::new("missing-field", name.to_string()).with_span(field_span)
                        })
                    }
                    LoweredValue::Stats {
                        blanks,
                        code,
                        comments,
                    } => lowered_inline_stats_field_value(*blanks, *code, *comments, name.as_str().as_str())
                        .map(|_| None)
                        .ok_or_else(|| {
                            RuntimeError::new("missing-field", name.to_string()).with_span(field_span)
                        }),
                    LoweredValue::StatsBlob(stats) => lowered_stats_field_value(stats, name.as_str().as_str())
                        .map(|_| None)
                        .ok_or_else(|| {
                            RuntimeError::new("missing-field", name.to_string()).with_span(field_span)
                        }),
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    pub(super) fn indexed_record_fields<'execution>(
        execution: &'execution FullExecution<'_>,
        instruction: u32,
        span: Span,
    ) -> Result<Option<ListView<'execution, LoweredRecordEntry>>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        if tag != FullTag::ExprRecord {
            return Ok(None);
        }
        let ExprView::Record(entries) =
            ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))?
        else {
            unreachable!("record tag has a matching borrowed view")
        };
        Ok(Some(entries))
    }

    pub(super) fn indexed_reduce_projection(
        execution: &FullExecution<'_>,
        item_slot: usize,
        body: u32,
        value: u32,
        op: ReduceByOp,
        span: Span,
    ) -> Result<Option<LoweredReduceProjection>, RuntimeError> {
        if op != ReduceByOp::Sum {
            return Ok(None);
        }
        let statements = execution
            .statement_block_view(body)
            .map_err(|error| indexed_error(error, span))?;
        if statements.len() != 0 {
            return Ok(None);
        }
        let Some(entries) = Self::indexed_record_fields(execution, value, span)? else {
            return Ok(None);
        };
        let mut key_field = None;
        let mut value_fields = None;
        for entry in entries {
            let (name, expr) = match entry.map_err(|error| indexed_error(error, span))? {
                RecordEntryView::Field(name, value) => (name, value.raw()),
                RecordEntryView::Spread(_) => return Ok(None),
            };
            match name.as_str().as_str() {
                "key" => {
                    key_field = Self::indexed_field_projection(execution, expr, item_slot, span)?;
                }
                "value" => {
                    let Some(fields) = Self::indexed_record_fields(execution, expr, span)? else {
                        return Ok(None);
                    };
                    let mut projected = Vec::with_capacity(fields.len());
                    for field in fields {
                        let (name, expr) = match field.map_err(|error| indexed_error(error, span))? {
                            RecordEntryView::Field(name, value) => (name, value.raw()),
                            RecordEntryView::Spread(_) => return Ok(None),
                        };
                        let Some(source) =
                            Self::indexed_field_projection(execution, expr, item_slot, span)?
                        else {
                            return Ok(None);
                        };
                        projected.push((name, source));
                    }
                    value_fields = Some(projected);
                }
                _ => return Ok(None),
            }
        }
        Ok(key_field
            .zip(value_fields)
            .map(|(key_field, value_fields)| LoweredReduceProjection {
                key_field,
                value_fields,
            }))
    }
}


#[cfg(test)]
mod scalar_coverage_tests {
    use super::*;
    use crate::runtime::eval::LoweredFunctionKey;
    use crate::runtime::value::Value;
    use crate::sema::types::CallableKind;
    use crate::source::SourceMap;
    use crate::syntax::parser::Parser;

    #[test]
    fn covered_pipeline_value_blocks_observe_only_entered_statements() {
        crate::runtime::eval::run_eval(|| {
            let source = r###"
proc mapped() -> List[Int] {
  range(4) |> map { |i| 1 + {
    i * 2
  } } |> collect()
}
proc selected() -> List[Int] {
  range(5) |> where { |i| {
    i + 1
  } > 2 } |> collect()
}
proc folded() -> Int {
  range(4) |> fold(0) { |acc, i| acc + {
    i * 2
  } }
}
proc map_fault() -> List[Int] {
  [1, 0, 2] |> map { |i| {
    8 / i
  } + {
    i * 2
  } } |> collect()
}
proc where_fault() -> List[Int] {
  [1, 0, 2] |> where { |i| {
    8 / i
  } > {
    i * 2
  } } |> collect()
}
proc fold_fault() -> Int {
  [1, 0, 2] |> fold(0) { |acc, i| acc + {
    8 / i
  } + {
    i * 2
  } }
}
proc empty_map() -> List[Int] {
  range(0) |> map { |i| {
    i + 1
  } } |> collect()
}
proc stopped() -> List[Int] {
  range(10) |> map { |i| {
    i + 1
  } } |> take(2) |> collect()
}
proc scoped() -> List[Int] {
  [1, 2] |> map { |i| {
    let doubled = i * 2
    doubled + 1
  } } |> collect()
}
proc deferred() [io] -> List[Int] {
  [1, 2] |> map { |i| {
    defer { print "cleanup" }
    i + 1
  } } |> collect()
}
"###;
            let mut sources = SourceMap::new();
            let source_id = sources.add_file("covered-pipeline-block.xsh", source);
            let parsed = Parser::parse_source_arena_only(source_id, source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let ints = |values: &[i64]| Value::List(values.iter().copied().map(Value::Int).collect());
            for (name, expected, blocks, output) in [
                ("mapped", Some(ints(&[1, 3, 5, 7])), 4, b"".as_slice()),
                ("selected", Some(ints(&[2, 3, 4])), 5, b"".as_slice()),
                ("folded", Some(Value::Int(12)), 8, b"".as_slice()),
                ("map_fault", None, 3, b"".as_slice()),
                ("where_fault", None, 3, b"".as_slice()),
                ("fold_fault", None, 5, b"".as_slice()),
                ("empty_map", Some(ints(&[])), 0, b"".as_slice()),
                ("stopped", Some(ints(&[1, 2])), 2, b"".as_slice()),
                ("scoped", Some(ints(&[3, 5])), 0, b"".as_slice()),
                ("deferred", Some(ints(&[2, 3])), 0, b"cleanup\ncleanup\n".as_slice()),
            ] {
                let function = parsed.arena.symbol_owner().with_current(|| Name::intern(name));
                let mut previous = None;
                for forced in [false, true] {
                    COVERED_PIPELINE_VALUE_BLOCKS.with(|count| count.set(0));
                    let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources.clone()).with_coverage();
                    assert!(evaluator.prepare_compact_indexed_only(&parsed.arena, source_id).is_some());
                    evaluator.force_frames = forced;
                    let value = evaluator.call_indexed_direct(
                        LoweredFunctionKey::Name(function), CallableKind::Proc, &[], Span::new(source_id, 0, 0),
                    ).expect("prepared pipeline");
                    if let Some(expected) = &expected {
                        assert_eq!(value.as_ref().ok(), Some(expected), "{name} forced={forced}");
                    } else {
                        assert_eq!(value.as_ref().unwrap_err().kind, "division-by-zero", "{name} forced={forced}");
                    }
                    assert_eq!(evaluator.stdout, output, "{name} forced={forced}");
                    let observed_blocks = COVERED_PIPELINE_VALUE_BLOCKS.with(std::cell::Cell::get);
                    let events = evaluator.take_trace_events().into_iter().filter_map(|event| {
                        if let crate::trace::TracePayload::Coverage { count, outcome } = event.payload {
                            Some((event.source_span.expect("coverage site span"), count, outcome))
                        } else {
                            None
                        }
                    }).collect::<Vec<_>>();
                    let start = source.find(&format!("proc {name}(")).unwrap();
                    let hit_count = |offset| events.iter().find(|(span, _, arm)| span.start() == offset && arm.is_none()).map(|(_, count, _)| *count);
                    if expected.is_none() {
                        let left = start + source[start..].find("8 / i").unwrap();
                        let right = start + source[start..].find("i * 2").unwrap();
                        assert_eq!(hit_count(left), Some(2), "{name} forced={forced}");
                        assert_eq!(hit_count(right), Some(1), "{name} forced={forced}");
                    }
                    // Fold lowers the whole callback into a value block,
                    // in addition to the nested source value block(s).
                    if name == "folded" || name == "fold_fault" {
                        let callback = start + source[start..].find("acc + {").unwrap();
                        assert_eq!(hit_count(callback), Some(if name == "folded" { 4 } else { 2 }), "{name} forced={forced}: {events:?}");
                        if name == "folded" {
                            let inner = start + source[start..].find("i * 2").unwrap();
                            assert_eq!(hit_count(inner), Some(4), "{name} forced={forced}: {events:?}");
                        }
                    }
                    assert_eq!(observed_blocks, if forced { 0 } else { blocks }, "{name} forced={forced}: {events:?}");
                    if let Some((earlier_value, earlier_events)) = previous.take() {
                        assert_eq!(value, earlier_value, "{name}");
                        assert_eq!(events, earlier_events, "{name}");
                    } else {
                        previous = Some((value, events));
                    }
                }
            }
        });
    }
}
