use super::{
    Arc, BTreeMap, ControlFlow, DEFAULT_PAR_MAP_WORKERS, Evaluator, FullExecution,
    FullStageTag, FullTag,
    LoweredValue, Name, RuntimeError, SmallVec, Span, StreamValue, TraceError, TraceKind,
    TracePayload, ReduceByOp, btree_map, checked_int_binary, select_lowered_extremum, validate_lowered_extrema_item, compare_lowered_sort_keys,
    indexed_allocation_error, indexed_error, indexed_range_values, indexed_value,
    lowered_bytes_value, lowered_count_key, lowered_nonnegative_count, lowered_pipeline_input,
    lowered_pipeline_item_count, lowered_pipeline_record_list,
    lowered_reduce_fields_owned, lowered_reduce_group_insert, lowered_reduce_key_value_owned,
    lowered_result_err_value, lowered_result_ok, lowered_str_parts, lowered_str_value,
    lowered_str_view_value, lowered_table_print_value, lowered_value_argv_len,
    lowered_value_from_runtime_any,
};
use crate::runtime::eval::indexed::full::decode::{ListView, StatementListPosition};
use crate::runtime::eval::indexed::full::schema::ExprView;
use crate::runtime::eval::indexed::full::{LoweredPipelineStage, StageView};
use super::pipeline::{IndexedItemPredicate, IndexedScalarExpr, IndexedScalarResult};
use crate::map_key::MapKey;
use crate::runtime::eval::lowered_ops::lowered_scalar_key_ref;
use crate::runtime::eval::lowered_values_semantically_equal;
use std::hash::{BuildHasher, RandomState};

fn compare_lowered_sort_direction(
    left: &LoweredValue,
    right: &LoweredValue,
    descending: bool,
) -> std::cmp::Ordering {
    let ordering = compare_lowered_sort_keys(left, right);
    if descending { ordering.reverse() } else { ordering }
}

// Keep the same cadence and arithmetic for materialized and live inputs.
fn indexed_sum_rows(
    evaluator: &mut Evaluator,
    span: Span,
    mut next: impl FnMut(&mut Evaluator, Span) -> Result<Option<LoweredValue>, RuntimeError>,
    mut poll: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
) -> Result<i64, RuntimeError> {
    let mut sum = 0i64;
    let mut completed = 0usize;
    loop {
        if completed & 1023 == 0 {
            poll(evaluator, span)?;
        }
        let Some(item) = next(evaluator, span)? else { return Ok(sum) };
        let LoweredValue::Int(value) = item else {
            return Err(RuntimeError::new("type-error", "sum expected Int stream").with_span(span));
        };
        sum = checked_int_binary(crate::syntax::node::BinaryOp::Add, sum, value, span)?;
        completed = completed.wrapping_add(1);
    }
}

fn indexed_shared_sum_input(mut input: &LoweredValue) -> Option<&[LoweredValue]> {
    loop {
        match input {
            LoweredValue::SharedList(items) => return Some(items.as_slice()),
            LoweredValue::ResultOk(value) => input = value,
            _ => return None,
        }
    }
}

fn indexed_sum_value(
    evaluator: &mut Evaluator,
    input: LoweredValue,
    span: Span,
    poll: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
) -> Result<i64, RuntimeError> {
    // A shared list otherwise copies every row before the first sum poll.
    if let Some(rows) = indexed_shared_sum_input(&input) {
        let mut rows = rows.iter().cloned();
        return indexed_sum_rows(evaluator, span, |_, _| Ok(rows.next()), poll);
    }

    let mut items = IndexedPipelineItems::new(evaluator, input, span)?;
    let driven = indexed_sum_rows(evaluator, span, |evaluator, span| items.next(evaluator, span), poll);
    let close = items.cancel(evaluator, span);
    match driven {
        Ok(sum) => {
            close?;
            Ok(sum)
        }
        Err(error) => {
            let _ = close;
            Err(error)
        }
    }
}

// Poll materialized selectors on the same cadence as sum; leave input closing to the caller.
fn indexed_select_items(
    evaluator: &mut Evaluator,
    items: &mut IndexedPipelineItems,
    tag: FullStageTag,
    span: Span,
    mut poll: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
) -> Result<Option<LoweredValue>, RuntimeError> {
    let mut selected = None;
    let mut completed = 0usize;
    loop {
        if completed & 1023 == 0 {
            poll(evaluator, span)?;
        }
        let Some(item) = items.next(evaluator, span)? else { return Ok(selected) };
        if tag != FullStageTag::Last {
            validate_lowered_extrema_item(&item, span)?;
        }
        selected = Some(match selected {
            None => item,
            Some(previous) => match tag {
                FullStageTag::Last => item,
                FullStageTag::Min => select_lowered_extremum(previous, item, std::cmp::Ordering::Less, span)?,
                FullStageTag::Max => select_lowered_extremum(previous, item, std::cmp::Ordering::Greater, span)?,
                _ => unreachable!(),
            },
        });
        completed = completed.wrapping_add(1);
    }
}

#[inline(always)]
fn indexed_shuffle_index(state: &mut u64, index: usize) -> usize {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
    (*state as usize) % (index + 1)
}

fn indexed_shuffle_items<T>(
    items: &mut [T],
    seed: u64,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    let mut state = seed ^ (items.len() as u64).wrapping_mul(0x9e3779b97f4a7c15);
    let mut end = items.len();
    while end > 1 {
        poll()?;
        let first = end.saturating_sub(1024).max(1);
        for index in (first..end).rev() {
            items.swap(index, indexed_shuffle_index(&mut state, index));
        }
        end = first;
    }
    Ok(())
}

/// The items sorted between two polls while something can interrupt the sort.
const SORT_RUN: usize = 1 << 13;

/// The same where nothing but a signal the script does not handle can: large
/// enough that ordinary lists take the library sort, whose cost for repeated
/// keys and ordered input the merge does not match.
const UNINTERRUPTED_SORT_RUN: usize = 1 << 20;

fn sort_stage_items<T>(
    evaluator: &mut Evaluator,
    items: Vec<T>,
    compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
    span: Span,
) -> Result<Vec<T>, RuntimeError> {
    let run = if evaluator.expects_interruption() { SORT_RUN } else { UNINTERRUPTED_SORT_RUN };
    sort_with_poll(items, run, compare, || evaluator.stage_checkpoint(span))
}

/// Sorts stably with a poll between bounded amounts of work: runs of
/// `run_length` items are sorted in place and then merged pairwise.
fn sort_with_poll<T>(
    mut items: Vec<T>,
    run_length: usize,
    mut compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Vec<T>, RuntimeError> {
    if items.len() <= run_length {
        items.sort_by(compare);
        return Ok(items);
    }
    for run in items.chunks_mut(run_length) {
        poll()?;
        run.sort_by(&mut compare);
    }
    let ordered = (run_length..items.len())
        .step_by(run_length)
        .all(|start| compare(&items[start - 1], &items[start]) != std::cmp::Ordering::Greater);
    if ordered {
        return Ok(items);
    }
    let mut runs = Vec::with_capacity(items.len().div_ceil(run_length));
    let mut rest = items.into_iter();
    while rest.len() != 0 {
        poll()?;
        runs.push(rest.by_ref().take(run_length).collect::<Vec<T>>());
    }
    while runs.len() > 1 {
        let mut merged = Vec::with_capacity(runs.len().div_ceil(2));
        let mut pairs = runs.into_iter();
        while let Some(left) = pairs.next() {
            merged.push(match pairs.next() {
                Some(right) => merge_sorted_runs(left, right, &mut compare, &mut poll)?,
                None => left,
            });
        }
        runs = merged;
    }
    Ok(runs.pop().unwrap_or_default())
}

fn merge_sorted_runs<T>(
    mut left: Vec<T>,
    mut right: Vec<T>,
    mut compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Vec<T>, RuntimeError> {
    use std::cmp::Ordering;
    let (Some(first), Some(last)) = (left.first(), left.last()) else { return Ok(right) };
    let (Some(right_first), Some(right_last)) = (right.first(), right.last()) else { return Ok(left) };
    if compare(last, right_first) != Ordering::Greater {
        poll()?;
        left.append(&mut right);
        return Ok(left);
    }
    if compare(right_last, first) == Ordering::Less {
        poll()?;
        right.append(&mut left);
        return Ok(right);
    }
    let mut merged = Vec::with_capacity(left.len() + right.len());
    let mut left = left.into_iter();
    let mut right = right.into_iter();
    loop {
        poll()?;
        for _ in 0..1024 {
            let (Some(next_left), Some(next_right)) = (left.as_slice().first(), right.as_slice().first()) else {
                merged.extend(left);
                merged.extend(right);
                return Ok(merged);
            };
            let next = if compare(next_left, next_right) == Ordering::Greater { right.next() } else { left.next() };
            merged.extend(next);
        }
    }
}

/// Passes `items` on with a checkpoint before every 1024th.
fn checkpointed_items<T>(
    evaluator: &mut Evaluator,
    span: Span,
    items: impl Iterator<Item = T>,
) -> impl Iterator<Item = Result<T, RuntimeError>> {
    items.enumerate().map(move |(index, item)| {
        if index & 1023 == 0 {
            evaluator.stage_checkpoint(span)?;
        }
        Ok(item)
    })
}

// Poll inside a single repetition as well as between repetitions.
fn indexed_repeat_items(
    items: &[LoweredValue],
    count: usize,
    repeated: &mut Vec<LoweredValue>,
    mut check_deadline: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    if items.is_empty() {
        return Ok(());
    }
    let mut remaining = 0;
    for _ in 0..count {
        let mut input = items;
        while !input.is_empty() {
            if remaining == 0 {
                check_deadline()?;
                remaining = 1024;
            }
            let take = input.len().min(remaining);
            let (chunk, rest) = input.split_at(take);
            repeated.extend(chunk.iter().cloned());
            remaining -= take;
            input = rest;
        }
    }
    Ok(())
}

// Serial stages run on each live source item before the next pull. Bounded
// terminals close a producer when they have enough input.
pub(super) enum IndexedPipelineItems {
    Materialized(std::vec::IntoIter<LoweredValue>),
    Live {
        stream: Box<StreamValue>,
        prefix: std::vec::IntoIter<crate::runtime::value::StreamItem>,
    },
}

impl IndexedPipelineItems {
    pub(super) fn new(
        evaluator: &mut Evaluator,
        current: LoweredValue,
        span: Span,
    ) -> Result<Self, RuntimeError> {
        if let LoweredValue::Stream(stream) = &current {
            evaluator.validate_stream_owner(stream, span)?;
        }
        match current {
            LoweredValue::Stream(mut stream)
                if stream.source.is_some() || stream.script().is_some() =>
            {
                let prefix = std::mem::take(&mut stream.items).into_iter();
                Ok(Self::Live { stream, prefix })
            }
            value => Ok(Self::Materialized(
                evaluator
                    .lowered_pipeline_input_items(value, span)?
                    .into_iter(),
            )),
        }
    }

    pub(super) fn next(
        &mut self,
        evaluator: &mut Evaluator,
        span: Span,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        match self {
            Self::Materialized(items) => Ok(items.next()),
            Self::Live { stream, prefix } => {
                let value = match prefix.next() {
                    Some(item) => Some(item.value),
                    None => evaluator.stream_next(stream, span)?,
                };
                value
                    .map(|value| {
                        lowered_value_from_runtime_any(&value).ok_or_else(|| {
                            RuntimeError::new(
                                "type-error",
                                format!("stream produced unsupported {}", value.type_name()),
                            )
                            .with_span(span)
                        })
                    })
                    .transpose()
            }
        }
    }

    pub(super) fn cancel(
        &mut self,
        evaluator: &mut Evaluator,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let escape = evaluator.pending_value_block_flow.take();
        let result = if let Self::Live { stream, .. } = self {
            evaluator.stream_cancel(stream, span)
        } else {
            Ok(())
        };
        if result.is_ok() {
            evaluator.pending_value_block_flow = escape;
        }
        result
    }

    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        match self {
            Self::Materialized(items) => {
                crate::runtime::eval::visit_retained_lowered_values(items.as_slice(), visitor);
            }
            Self::Live { stream, prefix } => {
                visitor(crate::runtime::eval::RetainedValueRef::Stream(stream));
                for item in prefix.as_slice() {
                    visitor(crate::runtime::eval::RetainedValueRef::Runtime(&item.value));
                }
            }
        }
    }
}

fn indexed_batch_items(
    evaluator: &mut Evaluator,
    items: &mut IndexedPipelineItems,
    count: Option<usize>,
    max_bytes: Option<usize>,
    max_argv: Option<usize>,
    span: Span,
    mut poll: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let mut batches = Vec::new();
    let mut batch = Vec::new();
    let mut bytes = 0usize;
    let mut argv_bytes = 0usize;
    let mut completed = 0usize;
    loop {
        if completed & 1023 == 0 {
            poll(evaluator, span)?;
        }
        let Some(item) = items.next(evaluator, span)? else { break };
        let item_bytes = if max_bytes.is_some() || max_argv.is_some() {
            lowered_value_argv_len(&item)
        } else {
            0
        };
        if max_bytes.is_some_and(|limit| item_bytes > limit) {
            return Err(RuntimeError::new(
                "argv-limit",
                "batch item exceeds byte budget",
            )
            .with_span(span));
        }
        let argv_cost = item_bytes.saturating_add(usize::from(!batch.is_empty()));
        let full = count.is_some_and(|limit| batch.len() >= limit)
            || max_bytes.is_some_and(|limit| bytes.saturating_add(item_bytes) > limit)
            || max_argv.is_some_and(|limit| {
                argv_bytes.saturating_add(argv_cost) > limit
            });
        if !batch.is_empty() && full {
            batches.push(LoweredValue::List(std::mem::take(&mut batch)));
            bytes = 0;
            argv_bytes = 0;
        }
        bytes = bytes.saturating_add(item_bytes);
        argv_bytes = argv_bytes
            .saturating_add(item_bytes)
            .saturating_add(usize::from(!batch.is_empty()));
        batch.push(item);
        completed = completed.wrapping_add(1);
    }
    if !batch.is_empty() {
        batches.push(LoweredValue::List(batch));
    }
    Ok(batches)
}

// Keep line offsets relative to the original backing text in both scan modes.
fn indexed_text_lines(
    text: Arc<str>,
    start: usize,
    end: usize,
    mut find_newline: impl FnMut(&[u8], usize, usize) -> Result<Option<usize>, RuntimeError>,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let bytes = text.as_bytes();
    let mut cursor = start;
    let mut lines = Vec::new();
    while cursor < end {
        let newline = find_newline(bytes, cursor, end)?;
        let line_end = newline.unwrap_or(end);
        let view_end = if line_end > cursor && bytes[line_end - 1] == b'\r' {
            line_end - 1
        } else {
            line_end
        };
        lines.push(lowered_str_view_value(text.clone(), cursor, view_end));
        let Some(newline) = newline else { break };
        cursor = newline + 1;
    }
    Ok(lines)
}

fn indexed_text_newline_with_poll(
    bytes: &[u8],
    mut cursor: usize,
    end: usize,
    remaining: &mut usize,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Option<usize>, RuntimeError> {
    while cursor < end {
        if *remaining == 0 {
            poll()?;
            *remaining = 1024;
        }
        let scanned = (end - cursor).min(*remaining);
        if let Some(offset) = memchr::memchr(b'\n', &bytes[cursor..cursor + scanned]) {
            *remaining -= offset + 1;
            return Ok(Some(cursor + offset));
        }
        *remaining -= scanned;
        cursor += scanned;
    }
    Ok(None)
}


// Pair materialized rows without letting a long Zip monopolize its deadline.
// The caller still owns right collection and closing the left input.
fn indexed_zip_items(
    evaluator: &mut Evaluator,
    left: &mut IndexedPipelineItems,
    right: Vec<LoweredValue>,
    span: Span,
    mut check_deadline: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let mut pairs = Vec::with_capacity(right.len());
    for (index, right) in right.into_iter().enumerate() {
        if index & 1023 == 0
            && !matches!(&*left, IndexedPipelineItems::Materialized(input) if input.len() == 0)
        {
            check_deadline(evaluator, span)?;
        }
        let Some(value) = left.next(evaluator, span)? else { break };
        pairs.push(LoweredValue::Record(Arc::new(btree_map(vec![
            (Arc::from("left"), value),
            (Arc::from("right"), right),
        ]))));
    }
    Ok(pairs)
}

fn indexed_bytes_chunks_with_poll(
    bytes: &[u8],
    size: usize,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let mut chunks = Vec::new();
    for (index, chunk) in bytes.chunks(size).enumerate() {
        if index & 1023 == 0 {
            poll()?;
        }
        chunks.push(LoweredValue::Bytes(Arc::from(chunk)));
    }
    Ok(chunks)
}

fn indexed_batch_rows(
    evaluator: &mut Evaluator,
    input: LoweredValue,
    count: Option<usize>,
    max_bytes: Option<usize>,
    max_argv: Option<usize>,
    span: Span,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let mut items = IndexedPipelineItems::new(evaluator, input, span)?;
    let driven = indexed_batch_items(evaluator, &mut items, count, max_bytes, max_argv, span, Evaluator::stage_checkpoint);
    let close = items.cancel(evaluator, span);
    match driven {
        Ok(batches) => {
            close?;
            Ok(batches)
        }
        Err(error) => {
            let _ = close;
            Err(error)
        }
    }
}

#[derive(Clone)]
pub(super) struct IndexedLiveSerialStage {
    instruction: u32,
    tag: FullStageTag,
    state: IndexedSerialState,
    map_projection: Option<(Name, Span)>,
    where_predicate: Option<Arc<IndexedItemPredicate>>,
    scalar: Option<Arc<IndexedScalarExpr>>,
    callback: Option<(usize, u32)>,
}

const SCALAR_BURST: u32 = 256;

/// The stage position of a pending entry that is no item: the checkpoint
/// between the rows of a long `flat-map` expansion.
const POLL_MARK: usize = usize::MAX;

#[inline(never)]
fn push_expansion(pending: &mut SmallVec<[(usize, LoweredValue); 4]>, stage: usize, rows: Vec<LoweredValue>) {
    let mut rows = rows.into_iter().rev();
    while rows.len() > 1024 {
        let mark = std::iter::once((POLL_MARK, LoweredValue::Unit));
        pending.extend(rows.by_ref().take(1024).map(|row| (stage, row)).chain(mark));
    }
    pending.extend(rows.map(|row| (stage, row)));
}

#[derive(Clone, Copy)]
enum IndexedSerialState {
    Materialized,
    Stateless,
    Drop { count: usize, seen: usize },
    Enumerate { index: usize },
    Take { count: usize },
    First,
    Count,
    Collect,
}

impl IndexedLiveSerialStage {
    fn ends_group(&self) -> bool {
        matches!(
            self.state,
            IndexedSerialState::Materialized
                | IndexedSerialState::Take { .. }
                | IndexedSerialState::First
                | IndexedSerialState::Count
                | IndexedSerialState::Collect
        ) || matches!(
            self.tag,
            FullStageTag::Any
                | FullStageTag::All
                | FullStageTag::AnyBlock
                | FullStageTag::AllBlock
                | FullStageTag::Each
        )
    }
}

// Only stages that produce another sequence can hand rows directly to a `for`
// body. A materializing or scalar terminal keeps the ordinary expression path.
pub(super) fn indexed_for_pipeline_input(
    execution: &FullExecution<'_>,
    instruction: u32,
    call_span: Span,
    coverage: bool,
) -> Result<Option<(u32, Span, SmallVec<[IndexedLiveSerialStage; 4]>)>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
    if tag != FullTag::ExprPipeline {
        return Ok(None);
    }
    let ExprView::ListPipeline { input, stages, span } =
        ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))?
    else {
        unreachable!("pipeline tag has a matching borrowed view")
    };
    let input = input.raw();
    let stage_count = stages.len();
    let decoded = decode_serial_prefix(execution, stages, span, coverage)?;
    if decoded.len() != stage_count
        || decoded.is_empty()
        || decoded
            .iter()
            .any(|stage| matches!(stage.state, IndexedSerialState::Materialized))
        || decoded.last().is_some_and(|stage| {
            matches!(
                stage.tag,
                FullStageTag::Any
                    | FullStageTag::All
                    | FullStageTag::AnyBlock
                    | FullStageTag::AllBlock
                    | FullStageTag::Each
                    | FullStageTag::First
                    | FullStageTag::Count
                    | FullStageTag::Collect
            )
        })
    {
        return Ok(None);
    }
    Ok(Some((input, span, decoded)))
}

/// Like [`indexed_for_pipeline_input`], for a loop whose target is the
/// `{index, value}` record an `enumerate` stage builds: the trailing
/// `enumerate` stage is dropped and the loop counts the index itself.
pub(super) fn indexed_for_enumerate_input(
    execution: &FullExecution<'_>,
    instruction: u32,
    call_span: Span,
    coverage: bool,
) -> Result<Option<(u32, Span, SmallVec<[IndexedLiveSerialStage; 4]>)>, RuntimeError> {
    let Some((input, span, mut stages)) =
        indexed_for_pipeline_input(execution, instruction, call_span, coverage)?
    else {
        return Ok(None);
    };
    let trailing_enumerate = matches!(
        stages.last(),
        Some(stage) if stage.tag == FullStageTag::Enumerate
            && matches!(stage.state, IndexedSerialState::Enumerate { .. })
            && stage.callback.is_none()
    );
    if !trailing_enumerate {
        return Ok(None);
    }
    stages.pop();
    Ok(Some((input, span, stages)))
}

pub(super) fn indexed_value_pipeline_input(
    execution: &FullExecution<'_>,
    instruction: u32,
    call_span: Span,
    coverage: bool,
) -> Result<(u32, Span, SmallVec<[IndexedLiveSerialStage; 4]>), RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
    if tag != FullTag::ExprPipeline {
        return Err(RuntimeError::new(
            "indexed-ir",
            format!("value pipeline decoder received {tag:?}"),
        )
        .with_span(call_span));
    }
    let ExprView::ListPipeline { input, stages, span } =
        ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))?
    else {
        unreachable!("pipeline tag has a matching borrowed view")
    };
    let input = input.raw();
    let decoded = decode_serial_complete(execution, stages, span, coverage)?;
    Ok((input, span, decoded))
}

#[derive(Clone, Copy)]
pub(super) struct ParMapCallback {
    pub(super) slot: usize,
    pub(super) body: Option<u32>,
    pub(super) value: u32,
    pub(super) settle: bool,
}

pub(super) struct IndexedWorkListInput {
    pub(super) input: u32,
    pub(super) span: Span,
    pub(super) callback: ParMapCallback,
    pub(super) jobs: Option<u32>,
    pub(super) stages: SmallVec<[IndexedLiveSerialStage; 4]>,
}

pub(super) fn indexed_work_list_input(
    execution: &FullExecution<'_>,
    instruction: u32,
    call_span: Span,
    coverage: bool,
) -> Result<Option<IndexedWorkListInput>, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
    if tag != FullTag::ExprPipeline {
        return Ok(None);
    }
    let ExprView::ListPipeline { input, stages, span } =
        ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))?
    else {
        unreachable!("pipeline tag has a matching borrowed view")
    };
    if stages.len() != 1 {
        return Ok(None);
    }
    let stages = decode_serial_complete(execution, stages, span, coverage)?;
    let stage = stages.first().expect("one decoded stage");
    let (callback, jobs) = match execution
        .stage_view(stage.instruction)
        .map_err(|error| indexed_error(error, span))?
    {
        StageView::ParMap { slot, jobs, value, settle } => (
            ParMapCallback { slot, body: None, value: value.raw(), settle },
            jobs.map(|jobs| jobs.raw()),
        ),
        StageView::ParMapBlock { slot, body, jobs, value } => (
            ParMapCallback { slot, body: Some(body.block_id()), value: value.raw(), settle: false },
            jobs.map(|jobs| jobs.raw()),
        ),
        _ => return Ok(None),
    };
    Ok(Some(IndexedWorkListInput { input: input.raw(), span, callback, jobs, stages }))
}

pub(super) fn par_map_jobs(jobs: Option<&LoweredValue>, span: Span) -> Result<usize, RuntimeError> {
    match jobs {
        None => Ok(std::thread::available_parallelism()
            .map_or(1, |count| count.get().min(DEFAULT_PAR_MAP_WORKERS))),
        Some(LoweredValue::Int(value)) if *value > 0 => Ok(*value as usize),
        Some(LoweredValue::Int(_)) => Err(RuntimeError::new(
            "stream-jobs",
            "stream worker count must be positive",
        )
        .with_span(span)),
        Some(value) => Err(RuntimeError::new(
            "type-error",
            format!("stream worker count expected Int, found {}", value.type_name()),
        )
        .with_span(span)),
    }
}

// The expression runner drains this cursor; a `for` frame keeps it between body
// executions. Both retain the source, stage counters, and flat-map expansion.
pub(super) struct IndexedSerialPipeline {
    items: Option<IndexedPipelineItems>,
    input: Option<LoweredValue>,
    stages: SmallVec<[IndexedLiveSerialStage; 4]>,
    preflight: SmallVec<[usize; 2]>,
    preflight_position: usize,
    awaiting_preflight: bool,
    pending: SmallVec<[(usize, LoweredValue); 4]>,
    source_index: usize,
    emitted: usize,
    limit: usize,
    outcome: Option<LoweredValue>,
    stopped: bool,
    finished: bool,
    traces_started: bool,
    span: Span,
    awaiting: Option<SerialAwait>,
    callback_result: Option<ControlFlow<LoweredValue, LoweredValue>>,
    scalar_burst: u32,
}

pub(super) struct IndexedStageEngine {
    current: Option<LoweredValue>,
    stages: SmallVec<[IndexedLiveSerialStage; 4]>,
    stage_position: usize,
    active_stage_count: usize,
    active: Option<Box<IndexedSerialPipeline>>,
    materialized: Option<Box<IndexedMaterializedStage>>,
    output: Vec<LoweredValue>,
    span: Span,
}

pub(super) enum IndexedStageStep {
    Expr(u32),
    Block(u32),
    Break(LoweredValue),
    Done(LoweredValue),
}

type IndexedMaterializedStep = IndexedStageStep;

#[derive(Default)]
struct ScalarKeyIndex {
    hasher: RandomState,
    positions: rustc_hash::FxHashMap<u64, SmallVec<[usize; 1]>>,
}

impl ScalarKeyIndex {
    fn find_or_record<'a>(
        &mut self,
        key: &LoweredValue,
        count: usize,
        key_at: impl Fn(usize) -> &'a LoweredValue,
    ) -> Option<usize> {
        let equal = |index: &usize| lowered_values_semantically_equal(key_at(*index), key);
        let Some(scalar) = lowered_scalar_key_ref(key) else {
            return (0..count).find(equal);
        };
        let positions = self.positions.entry(self.hasher.hash_one(scalar)).or_default();
        let existing = positions.iter().copied().find(equal);
        if existing.is_none() {
            positions.push(count);
        }
        existing
    }
}

enum IndexedKeyedStage {
    Sort {
        slot: usize,
        key: u32,
        descending: bool,
        values: Vec<(LoweredValue, LoweredValue)>,
    },
    Group {
        slot: usize,
        key: u32,
        groups: Vec<(LoweredValue, Vec<LoweredValue>)>,
        index: ScalarKeyIndex,
    },
    Count {
        slot: usize,
        key: u32,
        counts: std::collections::BTreeMap<String, i64>,
    },
    Unique {
        slot: usize,
        key: u32,
        seen: Vec<LoweredValue>,
        index: ScalarKeyIndex,
        values: Vec<LoweredValue>,
    },
}

struct IndexedFoldStage {
    accumulator_slot: usize,
    item_slot: usize,
    body: u32,
    value: u32,
    accumulator: Option<LoweredValue>,
    awaiting_body: bool,
    awaiting_value: bool,
    scalar: Option<IndexedScalarExpr>,
    scalar_burst: u32,
}

struct IndexedReduceByStage {
    item_slot: usize,
    body: u32,
    value: u32,
    op: Option<ReduceByOp>,
    configured: bool,
    prepared: bool,
    groups: BTreeMap<String, LoweredValue>,
    awaiting_body: bool,
    awaiting_value: bool,
}

struct IndexedParMapStage {
    callback: ParMapCallback,
    flatten: Option<bool>,
    reduce: Option<(usize, u32, u32, ReduceByOp)>,
    inputs: Option<Vec<LoweredValue>>,
    position: usize,
    results: Vec<LoweredValue>,
    awaiting_body: bool,
    awaiting_value: bool,
    active_item: Option<(usize, crate::runtime::eval::ParMapItemGuard)>,
}

impl IndexedKeyedStage {
    fn slot_and_key(&self) -> (usize, u32) {
        match self {
            Self::Sort { slot, key, .. }
            | Self::Group { slot, key, .. }
            | Self::Count { slot, key, .. }
            | Self::Unique { slot, key, .. } => (*slot, *key),
        }
    }

    fn add(&mut self, key: LoweredValue, item: LoweredValue, span: Span) -> Result<(), RuntimeError> {
        match self {
            Self::Sort { values, .. } => values.push((key, item)),
            Self::Group { groups, index, .. } => {
                if let Some(position) = index.find_or_record(&key, groups.len(), |i| &groups[i].0) {
                    groups[position].1.push(item);
                } else {
                    groups.push((key, vec![item]));
                }
            }
            Self::Count { counts, .. } => {
                let key = lowered_count_key(&key, span)?;
                *counts.entry(key).or_default() += 1;
            }
            Self::Unique { seen, values, index, .. } => {
                if index.find_or_record(&key, seen.len(), |i| &seen[i]).is_none() {
                    seen.push(key);
                    values.push(item);
                }
            }
        }
        Ok(())
    }

    fn into_value(self, evaluator: &mut Evaluator, span: Span) -> Result<LoweredValue, RuntimeError> {
        match self {
            Self::Sort {
                values,
                descending,
                ..
            } => {
                if let Some(key) = values
                    .iter()
                    .find(|(key, _)| !super::lowered_sort_key_orderable(key))
                    .map(|(key, _)| key)
                {
                    return Err(RuntimeError::new(
                        "stream-sort-key",
                        format!(
                            "sort-by keys must be Int, Str, Bool, Path, or Records of supported keys; found {}",
                            key.type_name()
                        ),
                    )
                    .with_span(span));
                }
                let values = sort_stage_items(
                    evaluator,
                    values,
                    |(left, _), (right, _)| compare_lowered_sort_direction(left, right, descending),
                    span,
                )?;
                Ok(LoweredValue::List(
                    values.into_iter().map(|(_, item)| item).collect(),
                ))
            }
            Self::Group { groups, .. } => Ok(LoweredValue::List(
                checkpointed_items(evaluator, span, groups.into_iter())
                    .map(|group| {
                        let (key, items) = group?;
                        Ok(LoweredValue::Record(Arc::new(btree_map(vec![
                            (Arc::from("items"), LoweredValue::List(items)),
                            (Arc::from("key"), key),
                        ]))))
                    })
                    .collect::<Result<_, RuntimeError>>()?,
            )),
            Self::Count { counts, .. } => Ok(LoweredValue::Map(Arc::new(
                counts
                    .into_iter()
                    .map(|(key, count)| (MapKey::from(key), LoweredValue::Int(count)))
                    .collect(),
            ))),
            Self::Unique { values, .. } => Ok(LoweredValue::List(values)),
        }
    }

    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        match self {
            Self::Sort { values, .. } => {
                for (key, item) in values {
                    crate::runtime::eval::visit_retained_lowered_value(key, visitor);
                    crate::runtime::eval::visit_retained_lowered_value(item, visitor);
                }
            }
            Self::Group { groups, .. } => {
                for (key, items) in groups {
                    crate::runtime::eval::visit_retained_lowered_value(key, visitor);
                    crate::runtime::eval::visit_retained_lowered_values(items, visitor);
                }
            }
            Self::Count { .. } => {}
            Self::Unique { seen, values, .. } => {
                crate::runtime::eval::visit_retained_lowered_values(seen, visitor);
                crate::runtime::eval::visit_retained_lowered_values(values, visitor);
            }
        }
    }
}

struct IndexedMaterializedStage {
    tag: FullStageTag,
    input: Option<LoweredValue>,
    static_columns: Option<Option<Vec<String>>>,
    input_count: Option<usize>,
    arguments: SmallVec<[u32; 2]>,
    argument_position: usize,
    argument_values: SmallVec<[LoweredValue; 2]>,
    awaiting_argument: bool,
    callback_result: Option<ControlFlow<LoweredValue, LoweredValue>>,
    keyed: Option<IndexedKeyedStage>,
    key_projection: Option<(Name, Span)>,
    fold: Option<IndexedFoldStage>,
    reduce: Option<IndexedReduceByStage>,
    par_map: Option<IndexedParMapStage>,
    items: Option<IndexedPipelineItems>,
    awaiting_key: bool,
    keyed_preflight_done: bool,
    span: Span,
    finished: bool,
}

impl IndexedMaterializedStage {
    fn new_frame(
        evaluator: &mut Evaluator,
        execution: &FullExecution<'_>,
        input: LoweredValue,
        instruction: u32,
        span: Span,
    ) -> Result<Self, RuntimeError> {
        let view = execution
            .stage_view(instruction)
            .map_err(|error| indexed_error(error, span))?;
        let tag = view.tag();
        let mut arguments = SmallVec::new();
        let mut static_columns = None;
        let mut keyed = None;
        let mut key_projection = None;
        let mut fold = None;
        let mut reduce = None;
        let mut par_map = None;
        match view {
            StageView::TextLines | StageView::JsonLines => {}
            StageView::BytesChunks { size } => arguments.push(size.raw()),
            StageView::BatchCount { count } => arguments.push(count.raw()),
            StageView::BatchMaxArgv { max_argv } => {
                if let Some(expression) = max_argv {
                    arguments.push(expression.raw());
                }
            }
            StageView::BatchMaxBytes { max_bytes } => arguments.push(max_bytes.raw()),
            StageView::BatchLimits { configuration } => arguments.push(configuration.raw()),
            StageView::Zip { other } => arguments.push(other.raw()),
            StageView::Sort { descending } => {
                if let Some(expression) = descending {
                    arguments.push(expression.raw());
                }
            }
            StageView::Shuffle { seed } => {
                if let Some(expression) = seed {
                    arguments.push(expression.raw());
                }
            }
            StageView::Repeat { count } => arguments.push(count.raw()),
            StageView::Range { start, end } => {
                arguments.push(start.raw());
                arguments.push(end.raw());
            }
            StageView::TablePrint { columns } => {
                static_columns = Some(match columns {
                    Some(columns) => Some(
                        columns
                            .map(|column| {
                                column
                                    .map(str::to_owned)
                                    .map_err(|error| indexed_error(error, span))
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    ),
                    None => None,
                });
            }
            StageView::TablePrintConfigured { columns } => {
                arguments.push(columns.raw());
            }
            StageView::SortBy { slot, key, descending } => {
                if let Some(descending) = descending {
                    arguments.push(descending.raw());
                }
                key_projection = Evaluator::indexed_field_projection_with_span(
                    execution,
                    key.raw(),
                    slot,
                    span,
                )?;
                keyed = Some(IndexedKeyedStage::Sort {
                    slot,
                    key: key.raw(),
                    descending: false,
                    values: Vec::new(),
                });
            }
            StageView::GroupBy { slot, key } => {
                key_projection = Evaluator::indexed_field_projection_with_span(
                    execution,
                    key.raw(),
                    slot,
                    span,
                )?;
                keyed = Some(IndexedKeyedStage::Group {
                    slot,
                    key: key.raw(),
                    groups: Vec::new(),
                    index: ScalarKeyIndex::default(),
                });
            }
            StageView::CountBy { slot, key } => {
                keyed = Some(IndexedKeyedStage::Count {
                    slot,
                    key: key.raw(),
                    counts: std::collections::BTreeMap::new(),
                });
            }
            StageView::UniqueBy { slot, key } => {
                keyed = Some(IndexedKeyedStage::Unique {
                    slot,
                    key: key.raw(),
                    seen: Vec::new(),
                    index: ScalarKeyIndex::default(),
                    values: Vec::new(),
                });
            }
            StageView::Fold { acc_slot, item_slot, initial, body, value } => {
                arguments.push(initial.raw());
                let body_is_empty = StatementListPosition::open(execution, body.block_id())
                    .and_then(|mut statements| statements.next(execution))
                    .map_err(|error| indexed_error(error, span))?
                    .is_none();
                let scalar = if body_is_empty {
                    Evaluator::indexed_scalar_expr(
                        execution,
                        value.raw(),
                        &[acc_slot, item_slot],
                        span,
                        evaluator.coverage.is_some(),
                    )?
                } else {
                    None
                };
                fold = Some(IndexedFoldStage {
                    scalar,
                    scalar_burst: 0,
                    accumulator_slot: acc_slot,
                    item_slot,
                    body: body.block_id(),
                    value: value.raw(),
                    accumulator: None,
                    awaiting_body: false,
                    awaiting_value: false,
                });
            }
            StageView::ReduceBy { item_slot, body, value, op, jobs } => {
                if let Some(jobs) = jobs {
                    arguments.push(jobs.raw());
                }
                reduce = Some(IndexedReduceByStage {
                    item_slot,
                    body: body.block_id(),
                    value: value.raw(),
                    op: Some(op),
                    configured: false,
                    prepared: false,
                    groups: BTreeMap::new(),
                    awaiting_body: false,
                    awaiting_value: false,
                });
            }
            StageView::ReduceByConfigured { item_slot, body, value, configuration } => {
                arguments.push(configuration.raw());
                reduce = Some(IndexedReduceByStage {
                    item_slot,
                    body: body.block_id(),
                    value: value.raw(),
                    op: None,
                    configured: true,
                    prepared: false,
                    groups: BTreeMap::new(),
                    awaiting_body: false,
                    awaiting_value: false,
                });
            }
            StageView::ParMap { slot, jobs, value, settle } => {
                if let Some(jobs) = jobs {
                    arguments.push(jobs.raw());
                }
                par_map = Some(IndexedParMapStage {
                    callback: ParMapCallback { slot, body: None, value: value.raw(), settle },
                    flatten: None,
                    reduce: None,
                    inputs: None,
                    position: 0,
                    results: Vec::new(),
                    awaiting_body: false,
                    awaiting_value: false,
                    active_item: None,
                });
            }
            StageView::ParMapBlock { slot, body, jobs, value } => {
                if let Some(jobs) = jobs {
                    arguments.push(jobs.raw());
                }
                par_map = Some(IndexedParMapStage {
                    callback: ParMapCallback {
                        slot,
                        body: Some(body.block_id()),
                        value: value.raw(),
                        settle: false,
                    },
                    flatten: None,
                    reduce: None,
                    inputs: None,
                    position: 0,
                    results: Vec::new(),
                    awaiting_body: false,
                    awaiting_value: false,
                    active_item: None,
                });
            }
            StageView::ParMapFlatMapReduceBy {
                slot,
                body,
                jobs,
                value,
                flatten,
                reduce_item_slot,
                reduce_body,
                reduce_value,
                op,
            } => {
                if let Some(jobs) = jobs {
                    arguments.push(jobs.raw());
                }
                par_map = Some(IndexedParMapStage {
                    callback: ParMapCallback {
                        slot,
                        body: body.map(|body| body.block_id()),
                        value: value.raw(),
                        settle: false,
                    },
                    flatten: Some(flatten),
                    reduce: Some((reduce_item_slot, reduce_body.block_id(), reduce_value.raw(), op)),
                    inputs: None,
                    position: 0,
                    results: Vec::new(),
                    awaiting_body: false,
                    awaiting_value: false,
                    active_item: None,
                });
            }
            StageView::Sum | StageView::Last | StageView::Min | StageView::Max => {}
            _ => {
                return Err(RuntimeError::new(
                    "frame-scheduler",
                    format!("pipeline stage {:?} has no materializing frame handler", tag),
                )
                .with_span(span));
            }
        }
        let input_count = lowered_pipeline_item_count(&input);
        let name = Evaluator::indexed_stage_name(tag);
        evaluator.trace_enter(
            TraceKind::StreamStageEnter,
            Some(span),
            Some(name),
            TracePayload::StreamStage {
                stage: name.to_string(),
                item_count: input_count,
                error: None,
            },
        );
        Ok(Self {
            tag,
            input: Some(input),
            static_columns,
            input_count,
            arguments,
            argument_position: 0,
            argument_values: SmallVec::new(),
            awaiting_argument: false,
            callback_result: None,
            keyed,
            key_projection,
            fold,
            reduce,
            par_map,
            items: None,
            awaiting_key: false,
            keyed_preflight_done: false,
            span,
            finished: false,
        })
    }

    fn resume(&mut self, result: ControlFlow<LoweredValue, LoweredValue>) {
        assert!(
            self.awaiting_argument
                || self.awaiting_key
                || self.fold.as_ref().is_some_and(|fold| fold.awaiting_value)
                || self.reduce.as_ref().is_some_and(|reduce| reduce.awaiting_value)
                || self.par_map.as_ref().is_some_and(|par_map| par_map.awaiting_value),
            "stage callback has an expression continuation"
        );
        assert!(self.callback_result.replace(result).is_none());
    }

    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(input) = &self.input {
            crate::runtime::eval::visit_retained_lowered_value(input, visitor);
        }
        if let Some(items) = &self.items {
            items.visit_retained_values(visitor);
        }
        if let Some(keyed) = &self.keyed {
            keyed.visit_retained_values(visitor);
        }
        if let Some(fold) = &self.fold
            && let Some(accumulator) = &fold.accumulator
        {
            crate::runtime::eval::visit_retained_lowered_value(accumulator, visitor);
        }
        if let Some(reduce) = &self.reduce {
            crate::runtime::eval::visit_retained_lowered_values(
                reduce.groups.values(),
                visitor,
            );
        }
        if let Some(par_map) = &self.par_map {
            if let Some(inputs) = &par_map.inputs {
                crate::runtime::eval::visit_retained_lowered_values(inputs, visitor);
            }
            crate::runtime::eval::visit_retained_lowered_values(&par_map.results, visitor);
        }
        crate::runtime::eval::visit_retained_lowered_values(&self.argument_values, visitor);
    }

    fn pending_item_error(&self) -> Option<(&'static str, usize)> {
        self.par_map.as_ref().and_then(|par_map| {
            par_map
                .active_item.as_ref()
                .map(|(item_index, _)| ("par-map", *item_index))
        })
    }

    fn next_frame(
        &mut self,
        evaluator: &mut Evaluator,
        execution: &FullExecution<'_>,
        applications: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        if self.awaiting_argument {
            self.awaiting_argument = false;
            match self
                .callback_result
                .take()
                .expect("stage argument expression has resumed")
            {
                ControlFlow::Continue(value) => self.argument_values.push(value),
                ControlFlow::Break(value) => return Ok(IndexedMaterializedStep::Break(value)),
            }
            self.argument_position += 1;
        }
        if let Some(expression) = self.arguments.get(self.argument_position).copied() {
            // `sort` evaluates `desc` after collecting its input, so a live
            // producer finishes (and runs its cleanup) before the option's
            // effects; `sort-by` checks its direction before pulling.
            if self.tag == FullStageTag::Sort && self.argument_position == 0 {
                let input = self.input.take().expect("sort input remains through preflight");
                let items = evaluator.lowered_pipeline_input_items(input, self.span)?;
                self.input = Some(LoweredValue::List(items));
            }
            if self.tag == FullStageTag::BytesChunks
                && self.argument_position == 0
                && lowered_bytes_value(
                    self.input
                        .as_ref()
                        .expect("bytes stage input remains through preflight"),
                )
                .is_none()
            {
                let input = self.input.as_ref().expect("checked above");
                return Err(RuntimeError::new(
                    "type-error",
                    format!("bytes.chunks expected Bytes, found {}", input.type_name()),
                )
                .with_span(self.span));
            }
            self.awaiting_argument = true;
            return Ok(IndexedMaterializedStep::Expr(expression));
        }
        if self.keyed.is_some() {
            if !self.keyed_preflight_done {
                if let Some(IndexedKeyedStage::Sort { descending, .. }) = &mut self.keyed
                    && let Some(value) = self.argument_values.first()
                {
                    let LoweredValue::Bool(value) = value else {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("desc expected Bool, found {}", value.type_name()),
                        )
                        .with_span(self.span));
                    };
                    *descending = *value;
                }
                self.keyed_preflight_done = true;
            }
            return self.next_keyed(evaluator, slots);
        }
        if self.fold.is_some() {
            return self.next_fold(evaluator, slots);
        }
        if self.reduce.is_some() {
            return self.next_reduce(evaluator, slots);
        }
        if self.par_map.is_some() {
            return self.next_par_map(evaluator, execution, applications, slots);
        }
        if self.tag == FullStageTag::BytesChunks
            && self.argument_position == 0
            && lowered_bytes_value(
                self.input
                    .as_ref()
                    .expect("bytes stage input remains through preflight"),
            )
            .is_none()
        {
            let input = self.input.as_ref().expect("checked above");
            return Err(RuntimeError::new(
                "type-error",
                format!("bytes.chunks expected Bytes, found {}", input.type_name()),
            )
            .with_span(self.span));
        }
        let value = self.apply(evaluator, execution, slots)?;
        Ok(IndexedMaterializedStep::Done(value))
    }

    fn next_keyed(
        &mut self,
        evaluator: &mut Evaluator,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        self.next_keyed_with_poll(evaluator, slots, Evaluator::stage_checkpoint)
    }

    fn next_keyed_with_poll(
        &mut self,
        evaluator: &mut Evaluator,
        slots: &mut [LoweredValue],
        mut poll: impl FnMut(&mut Evaluator, Span) -> Result<(), RuntimeError>,
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        if self.awaiting_key {
            self.awaiting_key = false;
            let key = match self
                .callback_result
                .take()
                .expect("key expression has resumed")
            {
                ControlFlow::Continue(key) => key,
                ControlFlow::Break(value) => return Ok(IndexedMaterializedStep::Break(value)),
            };
            let (slot, _) = self
                .keyed
                .as_ref()
                .expect("keyed stage remains active")
                .slot_and_key();
            let item = std::mem::replace(&mut slots[slot], LoweredValue::Unit);
            self.keyed
                .as_mut()
                .expect("keyed stage remains active")
                .add(key, item, self.span)?;
        }
        if self.items.is_none() {
            let input = self.input.take().expect("keyed stage input is evaluated once");
            self.items = Some(IndexedPipelineItems::new(evaluator, input, self.span)?);
        }
        // A projected key avoids an expression continuation, so one frame can
        // otherwise process the entire input.
        let poll_projected = self.key_projection.is_some();
        let mut projected = 0usize;
        loop {
            if poll_projected && projected & 1023 == 0 {
                poll(evaluator, self.span)?;
            }
            let next = self
                .items
                .as_mut()
                .expect("keyed stage input initialized")
                .next(evaluator, self.span)?;
            let Some(item) = next else {
                let mut items = self.items.take().expect("keyed source remains active");
                items.cancel(evaluator, self.span)?;
                let keyed = self.keyed.take().expect("keyed accumulator remains active");
                return Ok(IndexedMaterializedStep::Done(
                    keyed.into_value(evaluator, self.span)?,
                ));
            };
            let (slot, key) = self
                .keyed
                .as_ref()
                .expect("keyed stage remains active")
                .slot_and_key();
            if let Some((field, field_span)) = self.key_projection.as_ref()
                && let Some(key_value) =
                    evaluator.indexed_borrowed_field_value(&item, *field, *field_span)?
            {
                self.keyed
                    .as_mut()
                    .expect("keyed stage remains active")
                    .add(key_value, item, self.span)?;
                projected += 1;
                continue;
            }
            slots[slot] = item;
            self.awaiting_key = true;
            return Ok(IndexedMaterializedStep::Expr(key));
        }
    }

    fn next_fold(
        &mut self,
        evaluator: &mut Evaluator,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        if let Some(fold) = &mut self.fold {
            if fold.awaiting_body {
                fold.awaiting_body = false;
                fold.awaiting_value = true;
                return Ok(IndexedMaterializedStep::Expr(fold.value));
            }
            if fold.awaiting_value {
                fold.awaiting_value = false;
                match self.callback_result.take().expect("fold value has resumed") {
                    ControlFlow::Continue(accumulator) => {
                        fold.accumulator = Some(accumulator);
                    }
                    ControlFlow::Break(value) => {
                        if let Some(mut items) = self.items.take() {
                            items.cancel(evaluator, self.span)?;
                        }
                        slots[fold.accumulator_slot] = LoweredValue::Unit;
                        slots[fold.item_slot] = LoweredValue::Unit;
                        return Ok(IndexedMaterializedStep::Break(value));
                    }
                }
            }
        }
        if self
            .fold
            .as_ref()
            .is_some_and(|fold| fold.accumulator.is_none())
        {
            let accumulator = std::mem::replace(
                self.argument_values
                    .first_mut()
                    .expect("fold initializer was evaluated"),
                LoweredValue::Unit,
            );
            self.fold
                .as_mut()
                .expect("fold state remains active")
                .accumulator = Some(accumulator);
        }
        if self.items.is_none() {
            let input = self.input.take().expect("fold input is evaluated once");
            self.items = Some(IndexedPipelineItems::new(evaluator, input, self.span)?);
        }
        let item = loop {
            let next = self
                .items
                .as_mut()
                .expect("fold source initialized")
                .next(evaluator, self.span)?;
            let Some(item) = next else {
                let mut items = self.items.take().expect("fold source remains active");
                items.cancel(evaluator, self.span)?;
                let fold = self.fold.as_mut().expect("fold state remains active");
                slots[fold.accumulator_slot] = LoweredValue::Unit;
                slots[fold.item_slot] = LoweredValue::Unit;
                return Ok(IndexedMaterializedStep::Done(
                    fold.accumulator.take().expect("fold initialized its accumulator"),
                ));
            };
            let fold = self.fold.as_mut().expect("fold state remains active");
            if let Some(scalar) = &fold.scalar {
                if fold.scalar_burst == 0 && evaluator.scalar_fast_path_ready() {
                    evaluator.stage_checkpoint(self.span)?;
                    fold.scalar_burst = SCALAR_BURST;
                }
                if fold.scalar_burst > 0
                    && let Some(LoweredValue::Int(accumulator)) = fold.accumulator.as_ref()
                    && let LoweredValue::Int(item) = &item
                {
                    fold.scalar_burst -= 1;
                    fold.accumulator = Some(scalar.eval(&[*accumulator, *item], evaluator.coverage.as_ref())?.into_value());
                    continue;
                }
            }
            break item;
        };
        let fold = self.fold.as_mut().expect("fold state remains active");
        slots[fold.accumulator_slot] = fold
            .accumulator
            .as_ref()
            .expect("fold initialized its accumulator")
            .clone();
        slots[fold.item_slot] = item;
        fold.awaiting_body = true;
        Ok(IndexedMaterializedStep::Block(fold.body))
    }

    fn next_reduce(
        &mut self,
        evaluator: &mut Evaluator,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        if let Some(reduce) = &mut self.reduce {
            if reduce.awaiting_body {
                reduce.awaiting_body = false;
                reduce.awaiting_value = true;
                return Ok(IndexedMaterializedStep::Expr(reduce.value));
            }
            if reduce.awaiting_value {
                reduce.awaiting_value = false;
                let output = match self
                    .callback_result
                    .take()
                    .expect("reduce-by value has resumed")
                {
                    ControlFlow::Continue(output) => output,
                    ControlFlow::Break(value) => {
                        if let Some(mut items) = self.items.take() {
                            items.cancel(evaluator, self.span)?;
                        }
                        slots[reduce.item_slot] = LoweredValue::Unit;
                        return Ok(IndexedMaterializedStep::Break(value));
                    }
                };
                let (key, value) = lowered_reduce_fields_owned(output, "key", "value", self.span)?;
                let key = lowered_reduce_key_value_owned(key, self.span)?;
                lowered_reduce_group_insert(
                    &mut reduce.groups,
                    key,
                    value,
                    reduce.op.expect("reduce-by operation was prepared"),
                    self.span,
                )?;
                slots[reduce.item_slot] = LoweredValue::Unit;
            }
            if !reduce.prepared {
                if reduce.configured {
                    let configuration = self
                        .argument_values
                        .first()
                        .expect("configured reduce-by argument was evaluated");
                    let fields = match configuration {
                        LoweredValue::Record(fields) => Arc::clone(fields),
                        LoweredValue::RecordVec(fields) => Arc::new(
                            fields
                                .iter()
                                .map(|(name, value)| {
                                    (Arc::<str>::from(name.as_str().as_str()), value.clone())
                                })
                                .collect(),
                        ),
                        _ => {
                            return Err(RuntimeError::new(
                                "indexed-ir",
                                "stage configuration must be a record",
                            )
                            .with_span(self.span));
                        }
                    };
                    let mut selected = None;
                    for (name, mode) in [
                        ("sum", ReduceByOp::Sum),
                        ("min", ReduceByOp::Min),
                        ("max", ReduceByOp::Max),
                    ] {
                        match fields.get(name) {
                            Some(LoweredValue::Bool(true)) => {
                                if selected.replace(mode).is_some() {
                                    return Err(RuntimeError::new(
                                        "stream-reduce-mode",
                                        "reduce-by requires exactly one enabled reduction mode",
                                    )
                                    .with_span(self.span));
                                }
                            }
                            None | Some(LoweredValue::Bool(false)) => {}
                            _ => {
                                return Err(RuntimeError::new(
                                    "type-error",
                                    "reduction modes must be Bool",
                                )
                                .with_span(self.span));
                            }
                        }
                    }
                    if let Some(jobs) = fields.get("jobs")
                        && !matches!(jobs, LoweredValue::Int(value) if *value > 0)
                    {
                        return Err(RuntimeError::new(
                            "stream-jobs",
                            "stream worker count must be a positive Int",
                        )
                        .with_span(self.span));
                    }
                    reduce.op = Some(selected.ok_or_else(|| {
                        RuntimeError::new(
                            "stream-reduce-mode",
                            "reduce-by requires exactly one enabled reduction mode",
                        )
                        .with_span(self.span)
                    })?);
                } else if let Some(jobs) = self.argument_values.first() {
                    match jobs {
                        LoweredValue::Int(value) if *value > 0 => {}
                        LoweredValue::Int(_) => {
                            return Err(RuntimeError::new(
                                "stream-jobs",
                                "stream worker count must be positive",
                            )
                            .with_span(self.span));
                        }
                        value => {
                            return Err(RuntimeError::new(
                                "type-error",
                                format!(
                                    "stream worker count expected Int, found {}",
                                    value.type_name()
                                ),
                            )
                            .with_span(self.span));
                        }
                    }
                }
                reduce.prepared = true;
            }
        }
        if self.items.is_none() {
            let input = self
                .input
                .take()
                .expect("reduce-by input is evaluated once");
            self.items = Some(IndexedPipelineItems::new(evaluator, input, self.span)?);
        }
        let next = self
            .items
            .as_mut()
            .expect("reduce-by source initialized")
            .next(evaluator, self.span)?;
        let Some(item) = next else {
            let mut items = self
                .items
                .take()
                .expect("reduce-by source remains active");
            items.cancel(evaluator, self.span)?;
            let reduce = self.reduce.as_mut().expect("reduce-by state remains active");
            slots[reduce.item_slot] = LoweredValue::Unit;
            let values = std::mem::take(&mut reduce.groups)
                .into_iter()
                .map(|(key, value)| (MapKey::from(key), value))
                .collect();
            return Ok(IndexedMaterializedStep::Done(LoweredValue::Map(Arc::new(values))));
        };
        let reduce = self.reduce.as_mut().expect("reduce-by state remains active");
        slots[reduce.item_slot] = item;
        reduce.awaiting_body = true;
        Ok(IndexedMaterializedStep::Block(reduce.body))
    }

    fn next_par_map(
        &mut self,
        evaluator: &mut Evaluator,
        execution: &FullExecution<'_>,
        applications: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedMaterializedStep, RuntimeError> {
        let par_map = self.par_map.as_mut().expect("par-map state remains active");
        if par_map.awaiting_body {
            par_map.awaiting_body = false;
            par_map.awaiting_value = true;
            return Ok(IndexedMaterializedStep::Expr(par_map.callback.value));
        }
        if par_map.awaiting_value {
            par_map.awaiting_value = false;
            let value = match self
                .callback_result
                .take()
                .expect("par-map value has resumed")
            {
                ControlFlow::Continue(value) => value,
                ControlFlow::Break(value) => {
                    slots[par_map.callback.slot] = LoweredValue::Unit;
                    par_map.active_item = None;
                    return Ok(IndexedMaterializedStep::Break(value));
                }
            };
            slots[par_map.callback.slot] = LoweredValue::Unit;
            let (item_index, _) = par_map.active_item.take().expect("par-map item is active");
            if evaluator.trace_enabled {
                evaluator.trace_lowered_parallel_job(
                    TraceKind::ParallelJobEnd,
                    "par-map",
                    item_index,
                    None,
                    self.span,
                );
            }
            par_map.results.push(value);
            par_map.position += 1;
        }
        if par_map.inputs.is_none() {
            let jobs = par_map_jobs(self.argument_values.first(), self.span)?;
            let input = self.input.take().expect("par-map input is evaluated once");
            par_map.inputs = Some(evaluator.lowered_pipeline_input_items(input, self.span)?);
            let item_count = par_map.inputs.as_ref().expect("par-map input collected").len();
            if par_map.flatten.is_some()
                || par_map.callback.settle
                || jobs > 1 && item_count > 1
            {
                let inputs = par_map.inputs.take().expect("par-map input was collected");
                let output = if let Some(flatten) = par_map.flatten {
                    let Some((reduce_slot, reduce_body, reduce_value, op)) = par_map.reduce else {
                        unreachable!("fused stage has reduce metadata")
                    };
                    if inputs.is_empty() {
                        LoweredValue::Map(Arc::new(BTreeMap::new()))
                    } else {
                        evaluator.eval_indexed_par_map_flat_map_reduce_by(
                            execution,
                            applications,
                            par_map.callback,
                            flatten,
                            reduce_slot,
                            reduce_body,
                            reduce_value,
                            op,
                            slots,
                            inputs,
                            jobs,
                            self.span,
                        )?
                    }
                } else {
                    let values = if inputs.is_empty() {
                        Vec::new()
                    } else {
                        evaluator.eval_indexed_par_map_parallel(
                            execution,
                            applications,
                            par_map.callback,
                            slots,
                            inputs,
                            jobs,
                            self.span,
                        )?
                    };
                    LoweredValue::List(values)
                };
                if let Some(flow) = evaluator.pending_value_block_flow.take() {
                    return Ok(match evaluator.preserve_lexical_expression_flow::<()>(flow) {
                        ControlFlow::Break(value) => IndexedMaterializedStep::Break(value),
                        ControlFlow::Continue(()) => unreachable!(),
                    });
                }
                return Ok(IndexedMaterializedStep::Done(output));
            }
        }
        let input_len = par_map
            .inputs
            .as_ref()
            .expect("par-map input was collected")
            .len();
        if par_map.position == input_len {
            return if par_map.flatten.is_some() {
                Err(RuntimeError::new(
                    "frame-scheduler",
                    "sequential fused par-map path requires a worker stage",
                )
                .with_span(self.span))
            } else {
                Ok(IndexedMaterializedStep::Done(LoweredValue::List(
                    std::mem::take(&mut par_map.results),
                )))
            };
        }
        let item_index = par_map.position;
        let item = par_map
            .inputs
            .as_mut()
            .expect("par-map input was collected")
            .get_mut(item_index)
            .map(|item| std::mem::replace(item, LoweredValue::Unit))
            .expect("par-map item index is in bounds");
        slots[par_map.callback.slot] = item;
        par_map.active_item = Some((item_index, evaluator.enter_par_map_item()));
        if evaluator.trace_enabled {
            evaluator.trace_lowered_parallel_job(
                TraceKind::ParallelJobStart,
                "par-map",
                item_index,
                None,
                self.span,
            );
        }
        if let Some(body) = par_map.callback.body {
            par_map.awaiting_body = true;
            Ok(IndexedMaterializedStep::Block(body))
        } else {
            par_map.awaiting_value = true;
            Ok(IndexedMaterializedStep::Expr(par_map.callback.value))
        }
    }

    fn apply(
        &mut self,
        evaluator: &mut Evaluator,
        _execution: &FullExecution<'_>,
        _slots: &mut [LoweredValue],
    ) -> Result<LoweredValue, RuntimeError> {
        let input = self.input.take().expect("stage input is evaluated once");
        let span = self.span;
        match self.tag {
            FullStageTag::TextLines => {
                let Some((text, start, end)) = lowered_str_parts(&input) else {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("text.lines expected Str, found {}", input.type_name()),
                    )
                    .with_span(span));
                };
                let mut remaining = 0;
                let lines = indexed_text_lines(text, start, end, |bytes, cursor, end| {
                    indexed_text_newline_with_poll(bytes, cursor, end, &mut remaining, || {
                        evaluator.stage_checkpoint(span)
                    })
                })?;
                Ok(LoweredValue::List(lines))
            }
            FullStageTag::JsonLines => {
                let Some(text) = lowered_str_value(&input) else {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!("json.lines expected Str, found {}", input.type_name()),
                    )
                    .with_span(span));
                };
                let values = crate::modules::json::parse_json_lines_with_poll(text, span, || {
                    evaluator.stage_checkpoint(span)
                })?;
                Ok(LoweredValue::List(values))
            }
            FullStageTag::BytesChunks => {
                let LoweredValue::Int(size) = &self.argument_values[0] else {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "bytes.chunks size expected Int, found {}",
                            self.argument_values[0].type_name()
                        ),
                    )
                    .with_span(span));
                };
                if *size <= 0 {
                    return Err(RuntimeError::new("bytes-chunks", "chunk size must be positive")
                        .with_span(span));
                }
                let bytes = lowered_bytes_value(&input)
                    .expect("bytes.chunks input type checked before its argument");
                indexed_bytes_chunks_with_poll(bytes, *size as usize, || evaluator.stage_checkpoint(span))
                    .map(LoweredValue::List)
            }
            FullStageTag::Zip => {
                let other = std::mem::replace(
                    &mut self.argument_values[0],
                    LoweredValue::Unit,
                );
                let right = evaluator.lowered_pipeline_input_items(other, span)?;
                let mut left = IndexedPipelineItems::new(evaluator, input, span)?;
                let driven = indexed_zip_items(evaluator, &mut left, right, span, Evaluator::stage_checkpoint);
                let close = left.cancel(evaluator, span);
                match driven {
                    Ok(pairs) => {
                        close?;
                        Ok(LoweredValue::List(pairs))
                    }
                    Err(error) => {
                        let _ = close;
                        Err(error)
                    }
                }
            }
            FullStageTag::BatchCount => {
                let count = match self.argument_values.first() {
                    Some(LoweredValue::Int(value)) if *value > 0 => *value as usize,
                    Some(LoweredValue::Int(_)) => {
                        return Err(RuntimeError::new(
                            "stream-stage-option",
                            "count must be positive",
                        )
                        .with_span(span));
                    }
                    Some(value) => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("count expected Int, found {}", value.type_name()),
                        )
                        .with_span(span));
                    }
                    None => unreachable!("batch count preflight is decoded"),
                };
                let rows = indexed_batch_rows(evaluator, input, Some(count), None, None, span)?;
                Ok(LoweredValue::List(rows))
            }
            FullStageTag::BatchMaxArgv | FullStageTag::BatchMaxBytes => {
                let limit = match (self.tag, self.argument_values.first()) {
                    (FullStageTag::BatchMaxArgv, None) => {
                        super::super::super::stream::platform_arg_max()
                            .saturating_sub(4096)
                            .clamp(1, 128 * 1024)
                    }
                    (_, Some(value)) => lowered_nonnegative_count(value.clone(), span)?,
                    _ => unreachable!("batch limit expression is decoded"),
                };
                let max_argv = (self.tag == FullStageTag::BatchMaxArgv).then_some(limit);
                let max_bytes = (self.tag == FullStageTag::BatchMaxBytes).then_some(limit);
                let rows = indexed_batch_rows(evaluator, input, None, max_bytes, max_argv, span)?;
                Ok(LoweredValue::List(rows))
            }
            FullStageTag::BatchLimits => {
                let configuration = match self.argument_values.first() {
                    Some(LoweredValue::Record(fields)) => fields.clone(),
                    Some(LoweredValue::RecordVec(fields)) => Arc::new(
                        fields
                            .iter()
                            .map(|(name, value)| {
                                (Arc::<str>::from(name.as_str().as_str()), value.clone())
                            })
                            .collect(),
                    ),
                    _ => {
                        return Err(RuntimeError::new(
                            "indexed-ir",
                            "stage configuration must be a record",
                        )
                        .with_span(span));
                    }
                };
                let positive_limit = |name: &str| -> Result<Option<usize>, RuntimeError> {
                    match configuration.get(name) {
                        None => Ok(None),
                        Some(LoweredValue::Int(value)) if *value > 0 => Ok(Some(*value as usize)),
                        _ => Err(RuntimeError::new(
                            "stream-batch",
                            format!("batch {name} must be a positive Int"),
                        )
                        .with_span(span)),
                    }
                };
                let count = positive_limit("count")?;
                let max_bytes = positive_limit("max_bytes")?;
                let max_argv = match configuration.get("max_argv") {
                    None | Some(LoweredValue::Bool(false)) => None,
                    Some(LoweredValue::Bool(true)) => Some(
                        super::super::super::stream::platform_arg_max()
                            .saturating_sub(4096)
                            .clamp(1, 128 * 1024),
                    ),
                    _ => {
                        return Err(RuntimeError::new("type-error", "batch max_argv must be Bool")
                            .with_span(span));
                    }
                };
                if count.is_none() && max_bytes.is_none() && max_argv.is_none() {
                    return Err(RuntimeError::new(
                        "stream-batch",
                        "batch requires an enabled limit",
                    )
                    .with_span(span));
                }
                let rows = indexed_batch_rows(evaluator, input, count, max_bytes, max_argv, span)?;
                Ok(LoweredValue::List(rows))
            }
            FullStageTag::TablePrint | FullStageTag::TablePrintConfigured => {
                let columns = if self.tag == FullStageTag::TablePrintConfigured {
                    let values = evaluator.lowered_pipeline_input_items(
                        std::mem::replace(&mut self.argument_values[0], LoweredValue::Unit),
                        span,
                    )?;
                    Some(
                        values
                            .into_iter()
                            .map(|value| match value {
                                LoweredValue::Str(text) => Ok(text.to_string()),
                                LoweredValue::StrView(text) => Ok(text.as_str().to_string()),
                                _ => Err(RuntimeError::new(
                                    "type-error",
                                    "table columns must be Str",
                                )
                                .with_span(span)),
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    )
                } else {
                    self.static_columns
                        .clone()
                        .expect("static table columns are decoded")
                };
                indexed_table_print(evaluator, input, columns, span)
            }
            FullStageTag::Sort => {
                let descending = self
                    .argument_values
                    .first()
                    .map(|value| match value {
                        LoweredValue::Bool(value) => Ok(*value),
                        value => Err(RuntimeError::new(
                            "type-error",
                            format!("desc expected Bool, found {}", value.type_name()),
                        )
                        .with_span(span)),
                    })
                    .transpose()?
                    .unwrap_or(false);
                let items = evaluator.lowered_pipeline_input_items(input, span)?;
                let items = sort_stage_items(
                    evaluator,
                    items,
                    |left, right| compare_lowered_sort_direction(left, right, descending),
                    span,
                )?;
                Ok(LoweredValue::List(items))
            }
            FullStageTag::Shuffle => {
                let seed = match self.argument_values.first() {
                    None => 0,
                    Some(LoweredValue::Int(value)) => *value as u64,
                    Some(value) => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("shuffle seed expected Int, found {}", value.type_name()),
                        )
                        .with_span(span));
                    }
                };
                let mut items = evaluator.lowered_pipeline_input_items(input, span)?;
                indexed_shuffle_items(&mut items, seed, || evaluator.stage_checkpoint(span))?;
                Ok(LoweredValue::List(items))
            }
            FullStageTag::Repeat => {
                let count = lowered_nonnegative_count(
                    std::mem::replace(&mut self.argument_values[0], LoweredValue::Unit),
                    span,
                )?;
                let items = if count == 0 {
                    let mut items = IndexedPipelineItems::new(evaluator, input, span)?;
                    items.cancel(evaluator, span)?;
                    Vec::new()
                } else {
                    evaluator.lowered_pipeline_input_items(input, span)?
                };
                let capacity = items
                    .len()
                    .checked_mul(count)
                    .ok_or_else(|| indexed_allocation_error("repeat", span))?;
                let mut repeated = Vec::new();
                repeated
                    .try_reserve_exact(capacity)
                    .map_err(|_| indexed_allocation_error("repeat", span))?;
                indexed_repeat_items(&items, count, &mut repeated, || evaluator.stage_checkpoint(span))?;
                Ok(LoweredValue::List(repeated))
            }
            FullStageTag::Range => {
                let [LoweredValue::Int(start), LoweredValue::Int(end)] =
                    self.argument_values.as_slice()
                else {
                    let index = self
                        .argument_values
                        .iter()
                        .position(|value| !matches!(value, LoweredValue::Int(_)))
                        .unwrap_or(0);
                    let label = if index == 0 { "start" } else { "end" };
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "range {label} expected Int, found {}",
                            self.argument_values[index].type_name()
                        ),
                    )
                    .with_span(span));
                };
                let values = indexed_range_values(*start, *end, span, LoweredValue::Int, || {
                    evaluator.stage_checkpoint(span)
                })?;
                Ok(LoweredValue::List(values))
            }
            FullStageTag::Sum => indexed_sum_value(evaluator, input, span, Evaluator::stage_checkpoint)
                .map(LoweredValue::Int),
            FullStageTag::Last | FullStageTag::Min | FullStageTag::Max => {
                let mut items = IndexedPipelineItems::new(evaluator, input, span)?;
                let selected = indexed_select_items(evaluator, &mut items, self.tag, span, Evaluator::stage_checkpoint);
                let close = items.cancel(evaluator, span);
                match selected {
                    Ok(Some(value)) => {
                        close?;
                        Ok(lowered_result_ok(value))
                    }
                    Ok(None) => {
                        close?;
                        Ok(lowered_result_err_value(
                            RuntimeError::new("empty-stream", "stream was empty").with_span(span),
                        ))
                    }
                    Err(error) => {
                        let _ = close;
                        Err(error)
                    }
                }
            }
            _ => unreachable!("only supported materialized stages reach apply"),
        }
    }

    fn finish(&mut self, evaluator: &mut Evaluator, error: Option<&RuntimeError>) -> Result<(), RuntimeError> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        if let Some((item_index, _)) = self
                .par_map
                .as_mut()
                .and_then(|par_map| par_map.active_item.take())
            && evaluator.trace_enabled
        {
            evaluator.trace_lowered_parallel_job(
                TraceKind::ParallelJobEnd,
                "par-map",
                item_index,
                None,
                self.span,
            );
        }
        let cancel_result = self
            .items
            .take()
            .map_or(Ok(()), |mut items| items.cancel(evaluator, self.span));
        let trace_error = error
            .or_else(|| cancel_result.as_ref().err())
            .map(TraceError::from_runtime_error);
        let name = Evaluator::indexed_stage_name(self.tag);
        evaluator.trace_exit(
            TraceKind::StreamStageExit,
            Some(self.span),
            Some(name),
            TracePayload::StreamStage {
                stage: name.to_string(),
                item_count: self.input_count,
                error: trace_error,
            },
        );
        cancel_result
    }
}

fn indexed_collect_materialized_table_rows(
    items: &mut std::vec::IntoIter<LoweredValue>,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Vec<LoweredValue>, RuntimeError> {
    let mut records = Vec::new();
    while !items.as_slice().is_empty() {
        poll()?;
        records.extend(items.by_ref().take(1024));
    }
    Ok(records)
}

pub(super) fn indexed_table_print(
    evaluator: &mut Evaluator,
    input: LoweredValue,
    columns: Option<Vec<String>>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let mut items = IndexedPipelineItems::new(evaluator, input, span)?;
    let collected = match &mut items {
        IndexedPipelineItems::Materialized(input) => {
            indexed_collect_materialized_table_rows(input, || evaluator.stage_checkpoint(span))
        }
        _ => (|| -> Result<Vec<LoweredValue>, RuntimeError> {
            let mut records = Vec::new();
            while let Some(item) = items.next(evaluator, span)? {
                records.push(item);
                if records.len() & 1023 == 0 {
                    evaluator.stage_checkpoint(span)?;
                }
            }
            Ok(records)
        })(),
    };
    let close = items.cancel(evaluator, span);
    let collected = match collected {
        Ok(records) => {
            close?;
            records
        }
        Err(error) => {
            let _ = close;
            return Err(error);
        }
    };
    evaluator.stage_checkpoint(span)?;
    let records = lowered_pipeline_record_list(&LoweredValue::List(collected), span)?;
    let columns = columns.unwrap_or_else(|| {
        let mut seen = std::collections::BTreeSet::new();
        let mut columns = Vec::new();
        for record in &records {
            for key in record.keys() {
                if seen.insert(key.clone()) {
                    columns.push(key.to_string());
                }
            }
        }
        columns
    });
    let table_columns = columns
        .iter()
        .map(|name| {
            let align = records
                .first()
                .and_then(|record| record.get(name.as_str()))
                .map(|value| match value {
                    LoweredValue::Int(_) | LoweredValue::Float(_) | LoweredValue::Duration(_) => {
                        crate::terminal::table::TableAlign::Right
                    }
                    _ => crate::terminal::table::TableAlign::Left,
                })
                .unwrap_or(crate::terminal::table::TableAlign::Left);
            crate::terminal::table::TextTableColumn::new(name.clone(), 0, 80, align)
        })
        .collect::<Vec<_>>();
    let rows = checkpointed_items(evaluator, span, records.iter())
        .map(|record| {
            let record = record?;
            Ok(columns
                .iter()
                .map(|column| {
                    let value = record
                        .get(column.as_str())
                        .cloned()
                        .unwrap_or(LoweredValue::Null);
                    crate::terminal::table::sanitize_table_text(&lowered_table_print_value(&value))
                })
                .collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>, RuntimeError>>()?;
    let mut output = String::new();
    let width = crate::terminal::table::terminal_table_width_for_stdout(20, 120);
    evaluator.stage_checkpoint(span)?;
    crate::terminal::table::render_text_table(&table_columns, &rows, width, &mut output);
    evaluator.stage_checkpoint(span)?;
    evaluator.stdout.extend_from_slice(output.as_bytes());
    Ok(LoweredValue::Unit)
}

pub(super) enum IndexedSerialStep {
    Item(Option<LoweredValue>),
    Expr(u32),
    Block(u32),
    Break(LoweredValue),
}

#[derive(Clone, Copy)]
enum SerialExprKind {
    Where,
    Map { flat: bool },
    Any { all: bool },
}

enum SerialAfterBlock {
    Tee,
    Each,
    Where { value: u32 },
    Map { value: u32, flat: bool },
    Any { value: u32, all: bool },
}

enum SerialAwaitPhase {
    Block(SerialAfterBlock),
    Expr(SerialExprKind),
}

struct SerialAwait {
    stage_index: usize,
    slot: usize,
    item: LoweredValue,
    phase: SerialAwaitPhase,
}

impl IndexedSerialPipeline {
    pub(super) fn new_frame(
        input: LoweredValue,
        stages: SmallVec<[IndexedLiveSerialStage; 4]>,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, Self>, RuntimeError> {
        let input = lowered_pipeline_input(input, span)?;
        let mut preflight = SmallVec::new();
        for (index, stage) in stages.iter().enumerate() {
            match stage.state {
                IndexedSerialState::Drop { .. } | IndexedSerialState::Take { .. } => {
                    preflight.push(index);
                }
                IndexedSerialState::Materialized => {
                    unreachable!("materialized stages do not run in the serial cursor")
                }
                _ => {}
            }
        }
        Ok(ControlFlow::Continue(Self {
            items: None,
            input: Some(input),
            stages,
            preflight,
            preflight_position: 0,
            awaiting_preflight: false,
            pending: SmallVec::new(),
            source_index: 0,
            emitted: 0,
            limit: usize::MAX,
            outcome: None,
            stopped: false,
            finished: false,
            traces_started: false,
            span,
            awaiting: None,
            callback_result: None,
            scalar_burst: 0,
        }))
    }

    pub(super) fn resume(
        &mut self,
        result: ControlFlow<LoweredValue, LoweredValue>,
    ) {
        assert!(
            self.awaiting_preflight
                || self.awaiting.as_ref().is_some_and(|awaiting| matches!(
                    &awaiting.phase,
                    SerialAwaitPhase::Expr(_)
                )),
            "pipeline callback result has an expression continuation"
        );
        assert!(self.callback_result.replace(result).is_none());
    }

    pub(super) fn pending_map_error_item(&self) -> Option<usize> {
        self.awaiting.as_ref().and_then(|awaiting| match &awaiting.phase {
            SerialAwaitPhase::Block(SerialAfterBlock::Map { .. })
            | SerialAwaitPhase::Expr(SerialExprKind::Map { .. }) => {
                Some(self.source_index.saturating_sub(1))
            }
            _ => None,
        })
    }

    pub(super) fn next_frame(
        &mut self,
        evaluator: &mut Evaluator,
        execution: &FullExecution<'_>,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedSerialStep, RuntimeError> {
        if self.awaiting_preflight {
            self.awaiting_preflight = false;
            let result = self
                .callback_result
                .take()
                .expect("pipeline preflight expression has resumed");
            let value = match result {
                ControlFlow::Continue(value) => value,
                ControlFlow::Break(value) => return Ok(IndexedSerialStep::Break(value)),
            };
            let stage_index = self.preflight[self.preflight_position];
            let count = lowered_nonnegative_count(value, self.span)?;
            match &mut self.stages[stage_index].state {
                IndexedSerialState::Drop { count: target, .. }
                | IndexedSerialState::Take { count: target } => *target = count,
                _ => unreachable!("pipeline preflight owns a count stage"),
            }
            self.preflight_position += 1;
        }
        if let Some(stage_index) = self.preflight.get(self.preflight_position).copied() {
            let view = execution
                .stage_view(self.stages[stage_index].instruction)
                .map_err(|error| indexed_error(error, self.span))?;
            let expression = match view {
                StageView::Drop(expression) | StageView::Take(expression) => expression.raw(),
                _ => unreachable!("pipeline preflight owns a count stage"),
            };
            self.awaiting_preflight = true;
            return Ok(IndexedSerialStep::Expr(expression));
        }
        if let Some(input) = self.input.take() {
            let items = IndexedPipelineItems::new(evaluator, input, self.span)?;
            for stage in &self.stages {
                let name = Evaluator::indexed_stage_name(stage.tag);
                evaluator.trace_enter(
                    TraceKind::StreamStageEnter,
                    Some(self.span),
                    Some(name),
                    TracePayload::StreamStage {
                        stage: name.to_string(),
                        item_count: None,
                        error: None,
                    },
                );
            }
            self.items = Some(items);
            self.traces_started = true;
            self.limit = match self.stages.last() {
                Some(IndexedLiveSerialStage { state: IndexedSerialState::Take { count }, .. }) => *count,
                _ => usize::MAX,
            };
        }
        if let Some(awaiting) = self.awaiting.take() {
            match awaiting.phase {
                SerialAwaitPhase::Block(after) => match after {
                    SerialAfterBlock::Tee => {
                        slots[awaiting.slot] = LoweredValue::Unit;
                        self.pending
                            .push((awaiting.stage_index + 1, awaiting.item));
                    }
                    SerialAfterBlock::Each => {
                        slots[awaiting.slot] = LoweredValue::Unit;
                    }
                    SerialAfterBlock::Where { value } => {
                        self.awaiting = Some(SerialAwait {
                            phase: SerialAwaitPhase::Expr(SerialExprKind::Where),
                            ..awaiting
                        });
                        return Ok(IndexedSerialStep::Expr(value));
                    }
                    SerialAfterBlock::Map { value, flat } => {
                        self.awaiting = Some(SerialAwait {
                            phase: SerialAwaitPhase::Expr(SerialExprKind::Map { flat }),
                            ..awaiting
                        });
                        return Ok(IndexedSerialStep::Expr(value));
                    }
                    SerialAfterBlock::Any { value, all } => {
                        self.awaiting = Some(SerialAwait {
                            phase: SerialAwaitPhase::Expr(SerialExprKind::Any { all }),
                            ..awaiting
                        });
                        return Ok(IndexedSerialStep::Expr(value));
                    }
                },
                SerialAwaitPhase::Expr(kind) => {
                    let result = self
                        .callback_result
                        .take()
                        .expect("pipeline expression has resumed");
                    let value = match result {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => {
                            return Ok(IndexedSerialStep::Break(value));
                        }
                    };
                    match kind {
                        SerialExprKind::Where => {
                            let keep = super::lowered_condition_bool(value, self.span)?;
                            let item = std::mem::replace(
                                &mut slots[awaiting.slot],
                                LoweredValue::Unit,
                            );
                            if keep {
                                self.pending.push((awaiting.stage_index + 1, item));
                            }
                        }
                        SerialExprKind::Map { flat } => {
                            slots[awaiting.slot] = LoweredValue::Unit;
                            if flat {
                                let rows = match evaluator.lowered_flat_map_rows(value, self.span) {
                                    Ok(rows) => rows,
                                    Err(error) => {
                                        self.awaiting = Some(SerialAwait {
                                            stage_index: awaiting.stage_index,
                                            slot: awaiting.slot,
                                            item: awaiting.item,
                                            phase: SerialAwaitPhase::Expr(
                                                SerialExprKind::Map { flat },
                                            ),
                                        });
                                        return Err(error);
                                    }
                                };
                                push_expansion(&mut self.pending, awaiting.stage_index + 1, rows);
                            } else {
                                self.pending.push((awaiting.stage_index + 1, value));
                            }
                        }
                        SerialExprKind::Any { all } => {
                            slots[awaiting.slot] = LoweredValue::Unit;
                            let keep = super::lowered_condition_bool(value, self.span)?;
                            if keep != all {
                                self.outcome = Some(LoweredValue::Bool(!all));
                                self.stopped = true;
                            }
                        }
                    }
                }
            }
        }

        let span = self.span;
        let mut advanced = None;
        while !self.stopped && self.emitted < self.limit {
            let (stage_index, value) = if let Some(entry) = advanced.take().or_else(|| self.pending.pop()) {
                entry
            } else {
                if self.source_index & 1023 == 1023 {
                    evaluator.stage_checkpoint(span)?;
                }
                let Some(item) = self
                    .items
                    .as_mut()
                    .expect("pipeline source initialized before pulling")
                    .next(evaluator, span)?
                else {
                    return Ok(IndexedSerialStep::Item(None));
                };
                self.source_index += 1;
                (0, item)
            };
            if stage_index >= self.stages.len() {
                if stage_index == POLL_MARK {
                    evaluator.stage_checkpoint(span)?;
                    continue;
                }
                self.emitted += 1;
                return Ok(IndexedSerialStep::Item(Some(value)));
            }
            let stage = &mut self.stages[stage_index];
            if let Some(scalar) = stage.scalar.as_ref() {
                if self.scalar_burst == 0 && evaluator.scalar_fast_path_ready() {
                    self.scalar_burst = SCALAR_BURST;
                }
                if self.scalar_burst > 0 && let LoweredValue::Int(item) = &value {
                    let result = match scalar.eval(&[*item], evaluator.coverage.as_ref()) {
                        Ok(result) => result,
                        Err(error) => {
                            if stage.tag == FullStageTag::Map {
                                let (slot, _) = stage.callback.expect("scalar map has a callback");
                                self.awaiting = Some(SerialAwait {
                                    stage_index,
                                    slot,
                                    item: value,
                                    phase: SerialAwaitPhase::Expr(SerialExprKind::Map { flat: false }),
                                });
                            }
                            return Err(error);
                        }
                    };
                    self.scalar_burst -= 1;
                    match (stage.tag, result) {
                        (FullStageTag::Map, result) => advanced = Some((stage_index + 1, result.into_value())),
                        (FullStageTag::Where, IndexedScalarResult::Bool(keep)) => {
                            if keep {
                                advanced = Some((stage_index + 1, value));
                            }
                        }
                        _ => unreachable!("prepared scalar stage"),
                    }
                    continue;
                }
            }
            match &mut stage.state {
                IndexedSerialState::Drop { count, seen } => {
                    if *seen < *count {
                        *seen += 1;
                    } else {
                        advanced = Some((stage_index + 1, value));
                    }
                    continue;
                }
                IndexedSerialState::Enumerate { index } => {
                    let row = LoweredValue::Record(Arc::new(btree_map(vec![
                        (Arc::from("index"), LoweredValue::Int(*index as i64)),
                        (Arc::from("value"), value),
                    ])));
                    *index += 1;
                    advanced = Some((stage_index + 1, row));
                    continue;
                }
                IndexedSerialState::Take { .. } => {
                    self.emitted += 1;
                    self.stopped = self.emitted >= self.limit;
                    return Ok(IndexedSerialStep::Item(Some(value)));
                }
                IndexedSerialState::First => {
                    self.outcome = Some(lowered_result_ok(value));
                    self.stopped = true;
                    continue;
                }
                IndexedSerialState::Count => {
                    self.emitted += 1;
                    continue;
                }
                IndexedSerialState::Collect => {
                    self.emitted += 1;
                    return Ok(IndexedSerialStep::Item(Some(value)));
                }
                IndexedSerialState::Stateless | IndexedSerialState::Materialized => {}
            }
            if let Some((slot, expression)) = stage.callback {
                slots[slot] = value.clone();
                self.awaiting = Some(SerialAwait {
                    stage_index,
                    slot,
                    item: value,
                    phase: SerialAwaitPhase::Expr(if stage.tag == FullStageTag::Where {
                        SerialExprKind::Where
                    } else {
                        SerialExprKind::Map { flat: false }
                    }),
                });
                return Ok(IndexedSerialStep::Expr(expression));
            }
            let view = execution
                .stage_view(stage.instruction)
                .map_err(|error| indexed_error(error, self.span))?;
            let flat = matches!(&view, StageView::FlatMap { .. });
            let flat_block = matches!(&view, StageView::FlatMapBlock { .. });
            let all = matches!(&view, StageView::All { .. });
            let all_block = matches!(&view, StageView::AllBlock { .. });
            let mut item = Some(value);
            match view {
                StageView::Tee { slot, body } => {
                    let value = item.take().expect("tee stage receives an item");
                    slots[slot] = value.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: value,
                        phase: SerialAwaitPhase::Block(SerialAfterBlock::Tee),
                    });
                    return Ok(IndexedSerialStep::Block(body.block_id()));
                }
                StageView::Each { slot, body } => {
                    let value = item.take().expect("each stage receives an item");
                    slots[slot] = value.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: value,
                        phase: SerialAwaitPhase::Block(SerialAfterBlock::Each),
                    });
                    return Ok(IndexedSerialStep::Block(body.block_id()));
                }
                StageView::Where { slot, predicate } => {
                    let input = item.take().expect("where stage receives an item");
                    let keep = stage
                        .where_predicate
                        .as_ref()
                        .map(|fast_path| {
                            evaluator.eval_indexed_item_predicate(fast_path, &input)
                        })
                        .transpose()?;
                    match keep {
                        Some(true) => item = Some(input),
                        Some(false) => {}
                        None => {
                            slots[slot] = input.clone();
                            self.awaiting = Some(SerialAwait {
                                stage_index,
                                slot,
                                item: input,
                                phase: SerialAwaitPhase::Expr(SerialExprKind::Where),
                            });
                            return Ok(IndexedSerialStep::Expr(predicate.raw()));
                        }
                    }
                }
                StageView::WhereBlock { slot, body, value } => {
                    let input = item.take().expect("where block receives an item");
                    slots[slot] = input.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: input,
                        phase: SerialAwaitPhase::Block(SerialAfterBlock::Where {
                            value: value.raw(),
                        }),
                    });
                    return Ok(IndexedSerialStep::Block(body.block_id()));
                }
                StageView::Map { slot, value } | StageView::FlatMap { slot, value } => {
                    let input = item.take().expect("map stage receives an item");
                    let projected = if !flat {
                        if let Some((field, field_span)) = stage.map_projection.as_ref() {
                            match evaluator.indexed_borrowed_field_value(&input, *field, *field_span) {
                                Ok(projected) => projected,
                                Err(error) => {
                                    self.awaiting = Some(SerialAwait {
                                        stage_index,
                                        slot,
                                        item: input,
                                        phase: SerialAwaitPhase::Expr(
                                            SerialExprKind::Map { flat },
                                        ),
                                    });
                                    return Err(error);
                                }
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(projected) = projected {
                        item = Some(projected);
                    } else {
                        slots[slot] = input.clone();
                        self.awaiting = Some(SerialAwait {
                            stage_index,
                            slot,
                            item: input,
                            phase: SerialAwaitPhase::Expr(SerialExprKind::Map {
                                flat,
                            }),
                        });
                        return Ok(IndexedSerialStep::Expr(value.raw()));
                    }
                }
                StageView::MapBlock { slot, body, value }
                | StageView::FlatMapBlock { slot, body, value } => {
                    let input = item.take().expect("map block receives an item");
                    slots[slot] = input.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: input,
                        phase: SerialAwaitPhase::Block(SerialAfterBlock::Map {
                            value: value.raw(),
                            flat: flat_block,
                        }),
                    });
                    return Ok(IndexedSerialStep::Block(body.block_id()));
                }
                StageView::Any { slot, predicate } | StageView::All { slot, predicate } => {
                    let value = item.take().expect("any stage receives an item");
                    slots[slot] = value.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: value,
                        phase: SerialAwaitPhase::Expr(SerialExprKind::Any { all }),
                    });
                    return Ok(IndexedSerialStep::Expr(predicate.raw()));
                }
                StageView::AnyBlock { slot, body, value }
                | StageView::AllBlock { slot, body, value } => {
                    let input = item.take().expect("any block receives an item");
                    slots[slot] = input.clone();
                    self.awaiting = Some(SerialAwait {
                        stage_index,
                        slot,
                        item: input,
                        phase: SerialAwaitPhase::Block(SerialAfterBlock::Any {
                            value: value.raw(),
                            all: all_block,
                        }),
                    });
                    return Ok(IndexedSerialStep::Block(body.block_id()));
                }
                _ => unreachable!("materialized stage reached the serial cursor"),
            }
            if let Some(item) = item {
                self.pending.push((stage_index + 1, item));
            }
        }
        Ok(IndexedSerialStep::Item(None))
    }

    pub(super) fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(items) = &self.items {
            items.visit_retained_values(visitor);
        }
        if let Some(input) = &self.input {
            crate::runtime::eval::visit_retained_lowered_value(input, visitor);
        }
        crate::runtime::eval::visit_retained_lowered_values(
            self.pending.iter().map(|(_, value)| value),
            visitor,
        );
        if let Some(value) = &self.outcome {
            crate::runtime::eval::visit_retained_lowered_value(value, visitor);
        }
        if let Some(awaiting) = &self.awaiting {
            crate::runtime::eval::visit_retained_lowered_value(&awaiting.item, visitor);
        }
        if let Some(result) = &self.callback_result {
            match result {
                ControlFlow::Continue(value) | ControlFlow::Break(value) => {
                    crate::runtime::eval::visit_retained_lowered_value(value, visitor);
                }
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        evaluator: &mut Evaluator,
        error: Option<&RuntimeError>,
    ) -> Result<(), RuntimeError> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        let cancel_result = self
            .items
            .as_mut()
            .map_or(Ok(()), |items| items.cancel(evaluator, self.span));
        let trace_error = error
            .or_else(|| cancel_result.as_ref().err())
            .map(TraceError::from_runtime_error);
        if self.traces_started {
            for stage in self.stages.iter().rev() {
                let name = Evaluator::indexed_stage_name(stage.tag);
                evaluator.trace_exit(
                    TraceKind::StreamStageExit,
                    Some(self.span),
                    Some(name),
                    TracePayload::StreamStage {
                        stage: name.to_string(),
                        item_count: None,
                        error: trace_error.clone(),
                    },
                );
            }
        }
        cancel_result
    }

    pub(super) fn into_result(self, output: Vec<LoweredValue>) -> LoweredValue {
        match self.stages.last().map(|stage| stage.tag) {
            Some(FullStageTag::Each) => LoweredValue::Unit,
            Some(FullStageTag::Any | FullStageTag::All | FullStageTag::AnyBlock | FullStageTag::AllBlock) => {
                self.outcome.unwrap_or(LoweredValue::Bool(matches!(
                    self.stages.last().map(|stage| stage.tag),
                    Some(FullStageTag::All | FullStageTag::AllBlock)
                )))
            }
            Some(FullStageTag::First) => self.outcome.unwrap_or_else(|| {
                lowered_result_err_value(
                    RuntimeError::new("empty-stream", "stream was empty").with_span(self.span),
                )
            }),
            Some(FullStageTag::Count) => LoweredValue::Int(self.emitted as i64),
            _ => LoweredValue::List(output),
        }
    }
}

impl IndexedStageEngine {
    pub(super) fn new_frame(
        input: LoweredValue,
        stages: SmallVec<[IndexedLiveSerialStage; 4]>,
        span: Span,
    ) -> Result<Self, RuntimeError> {
        Ok(Self {
            current: Some(lowered_pipeline_input(input, span)?),
            stages,
            stage_position: 0,
            active_stage_count: 0,
            active: None,
            materialized: None,
            output: Vec::new(),
            span,
        })
    }

    pub(super) fn resume(&mut self, result: ControlFlow<LoweredValue, LoweredValue>) {
        if let Some(materialized) = &mut self.materialized {
            materialized.resume(result);
        } else {
            self.active
                .as_mut()
                .expect("stage callback has an active serial group")
                .resume(result);
        }
    }

    pub(super) fn pending_map_error_item(&self) -> Option<usize> {
        self.active
            .as_ref()
            .and_then(|active| active.pending_map_error_item())
    }

    /// An ordinary suspended map over already materialized input owns no
    /// producer to cancel. Other stage owners keep their own failure routing.
    pub(super) fn pending_materialized_map_error(&self) -> bool {
        self.materialized.is_none()
            && self.active.as_ref().is_some_and(|active| {
                matches!(&active.items, Some(IndexedPipelineItems::Materialized(_)))
                    && active.pending_map_error_item().is_some()
                    && !active.awaiting_preflight && active.callback_result.is_none()
                    && !active.stopped && !active.finished
            })
    }

    pub(super) fn pending_item_error(&self) -> Option<(&'static str, usize)> {
        self.pending_map_error_item()
            .map(|item_index| ("map", item_index))
            .or_else(|| {
                self.materialized
                    .as_ref()
                    .and_then(|materialized| materialized.pending_item_error())
            })
    }

    pub(super) fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(value) = &self.current {
            crate::runtime::eval::visit_retained_lowered_value(value, visitor);
        }
        if let Some(active) = &self.active {
            active.visit_retained_values(visitor);
        }
        if let Some(materialized) = &self.materialized {
            materialized.visit_retained_values(visitor);
        }
        crate::runtime::eval::visit_retained_lowered_values(&self.output, visitor);
    }

    pub(super) fn next_frame(
        &mut self,
        evaluator: &mut Evaluator,
        execution: &FullExecution<'_>,
        applications: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
        slots: &mut [LoweredValue],
    ) -> Result<IndexedStageStep, RuntimeError> {
        loop {
            if let Some(materialized) = &mut self.materialized {
                match materialized.next_frame(evaluator, execution, applications, slots)? {
                    IndexedMaterializedStep::Expr(expression) => {
                        return Ok(IndexedStageStep::Expr(expression));
                    }
                    IndexedMaterializedStep::Block(block) => {
                        return Ok(IndexedStageStep::Block(block));
                    }
                    IndexedMaterializedStep::Break(value) => {
                        let mut materialized = self
                            .materialized
                            .take()
                            .expect("materialized stage remains active");
                        materialized.finish(evaluator, None)?;
                        return Ok(IndexedStageStep::Break(value));
                    }
                    IndexedMaterializedStep::Done(value) => {
                        let mut materialized = self
                            .materialized
                            .take()
                            .expect("materialized stage remains active");
                        materialized.finish(evaluator, None)?;
                        self.stage_position += 1;
                        self.current = Some(value);
                        continue;
                    }
                }
            }
            if self.active.is_none() {
                if self.stage_position == self.stages.len() {
                    let value = self.current.take().unwrap_or(LoweredValue::Unit);
                    return Ok(IndexedStageStep::Done(value));
                }
                let start = self.stage_position;
                if matches!(self.stages[start].state, IndexedSerialState::Materialized) {
                    let input = self.current.take().expect("materialized stage input");
                    self.materialized = Some(Box::new(IndexedMaterializedStage::new_frame(
                        evaluator,
                        execution,
                        input,
                        self.stages[start].instruction,
                        self.span,
                    )?));
                    continue;
                }
                let group_limit = self.stages[start..]
                    .iter()
                    .position(|stage| matches!(stage.state, IndexedSerialState::Materialized))
                    .map_or(self.stages.len(), |offset| start + offset);
                let end = self.stages[start..group_limit]
                    .iter()
                    .position(|stage| stage.ends_group())
                    .map_or(group_limit, |offset| start + offset + 1);
                let active_stages = self.stages[start..end].iter().cloned().collect();
                self.active_stage_count = end - start;
                let input = self.current.take().expect("serial stage group input");
                let active = IndexedSerialPipeline::new_frame(input, active_stages, self.span)?;
                let active = match active {
                    ControlFlow::Continue(active) => active,
                    ControlFlow::Break(value) => return Ok(IndexedStageStep::Break(value)),
                };
                self.active = Some(Box::new(active));
            }

            let pulled = self
                .active
                .as_mut()
                .expect("serial group active")
                .next_frame(evaluator, execution, slots)?;
            match pulled {
                IndexedSerialStep::Item(Some(value)) => self.output.push(value),
                IndexedSerialStep::Item(None) => {
                    let mut active = self.active.take().expect("serial group active");
                    active.finish(evaluator, None)?;
                    let value = active.into_result(std::mem::take(&mut self.output));
                    self.stage_position += self.active_stage_count;
                    self.active_stage_count = 0;
                    if self.stage_position == self.stages.len() {
                        return Ok(IndexedStageStep::Done(value));
                    }
                    self.current = Some(value);
                }
                IndexedSerialStep::Expr(expression) => {
                    return Ok(IndexedStageStep::Expr(expression));
                }
                IndexedSerialStep::Block(block) => {
                    return Ok(IndexedStageStep::Block(block));
                }
                IndexedSerialStep::Break(value) => {
                    let mut active = self.active.take().expect("serial group active");
                    active.finish(evaluator, None)?;
                    return Ok(IndexedStageStep::Break(value));
                }
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        evaluator: &mut Evaluator,
        error: Option<&RuntimeError>,
    ) -> Result<(), RuntimeError> {
        match self.active.as_mut() {
            Some(active) => active.finish(evaluator, error),
            None => match self.materialized.as_mut() {
                Some(materialized) => materialized.finish(evaluator, error),
                None => Ok(()),
            },
        }
    }
}

// Decode stage shape before running the input. A `for` loop can keep this
// state across body executions without evaluating the input expression again.
pub(super) fn decode_serial_prefix(
    execution: &FullExecution<'_>,
    stages: ListView<'_, LoweredPipelineStage>,
    span: Span,
    coverage: bool,
) -> Result<SmallVec<[IndexedLiveSerialStage; 4]>, RuntimeError> {
    decode_serial_stages(execution, stages, span, true, coverage)
}

pub(super) fn decode_serial_complete(
    execution: &FullExecution<'_>,
    stages: ListView<'_, LoweredPipelineStage>,
    span: Span,
    coverage: bool,
) -> Result<SmallVec<[IndexedLiveSerialStage; 4]>, RuntimeError> {
    decode_serial_stages(execution, stages, span, false, coverage)
}

fn decode_serial_stages(
    execution: &FullExecution<'_>,
    mut stages: ListView<'_, LoweredPipelineStage>,
    span: Span,
    stop_after_terminal: bool,
    coverage: bool,
) -> Result<SmallVec<[IndexedLiveSerialStage; 4]>, RuntimeError> {
    let mut prefix: SmallVec<[IndexedLiveSerialStage; 4]> = SmallVec::new();
    let stage_count = stages.len();
    for _ in 0..stage_count {
        let stage = stages
            .next_with_id()
            .expect("stage cursor length matches its remaining entries")
            .map_err(|error| indexed_error(error, span))?;
        let instruction = stage.id.raw();
        let view = stage.view;
        let tag = view.tag();
        let mut map_projection = None;
        let mut where_predicate = None;
        let mut scalar = None;
        let mut callback = None;
        let state = match view {
            StageView::Tee { .. }
            | StageView::Each { .. }
            | StageView::WhereBlock { .. }
            | StageView::FlatMap { .. }
            | StageView::MapBlock { .. }
            | StageView::FlatMapBlock { .. }
            | StageView::Any { .. }
            | StageView::All { .. }
            | StageView::AnyBlock { .. }
            | StageView::AllBlock { .. } => IndexedSerialState::Stateless,
            StageView::Where { slot, predicate } => {
                where_predicate = Evaluator::indexed_item_predicate(
                    execution,
                    predicate.raw(),
                    slot,
                    span,
                    coverage,
                )?
                .map(Arc::new);
                if where_predicate.is_none() {
                    scalar = Evaluator::indexed_scalar_expr(execution, predicate.raw(), &[slot], span, coverage)?
                        .filter(IndexedScalarExpr::returns_bool)
                        .map(Arc::new);
                }
                if where_predicate.is_none() {
                    callback = Some((slot, predicate.raw()));
                }
                IndexedSerialState::Stateless
            }
            StageView::Map { slot, value } => {
                map_projection = Evaluator::indexed_field_projection_with_span(
                    execution,
                    value.raw(),
                    slot,
                    span,
                )?;
                if map_projection.is_none() {
                    scalar = Evaluator::indexed_scalar_expr(execution, value.raw(), &[slot], span, coverage)?
                        .map(Arc::new);
                    callback = Some((slot, value.raw()));
                }
                IndexedSerialState::Stateless
            }
            StageView::Drop(_) => IndexedSerialState::Drop { count: 0, seen: 0 },
            StageView::Enumerate => IndexedSerialState::Enumerate { index: 0 },
            StageView::Take(_) => IndexedSerialState::Take { count: 0 },
            StageView::First => IndexedSerialState::First,
            StageView::Count => IndexedSerialState::Count,
            StageView::Collect => IndexedSerialState::Collect,
            _ if stop_after_terminal => break,
            _ => IndexedSerialState::Materialized,
        };
        let decoded = IndexedLiveSerialStage {
            instruction,
            tag,
            state,
            map_projection,
            where_predicate,
            scalar,
            callback,
        };
        prefix.push(decoded);
        if stop_after_terminal
            && matches!(tag,
                FullStageTag::Take
                    | FullStageTag::Any
                    | FullStageTag::All
                    | FullStageTag::AnyBlock
                    | FullStageTag::AllBlock
                    | FullStageTag::Each
                    | FullStageTag::First
                    | FullStageTag::Count
                    | FullStageTag::Collect)
        {
            break;
        }
    }
    Ok(prefix)
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    fn materialized_projected_group(
        input: LoweredValue,
        name: Name,
        span: Span,
        field_span: Span,
    ) -> IndexedMaterializedStage {
        IndexedMaterializedStage {
            tag: FullStageTag::GroupBy,
            input: Some(input),
            static_columns: None,
            input_count: None,
            arguments: SmallVec::new(),
            argument_position: 0,
            argument_values: SmallVec::new(),
            awaiting_argument: false,
            callback_result: None,
            keyed: Some(IndexedKeyedStage::Group {
                slot: 0,
                key: 0,
                groups: Vec::new(),
                index: ScalarKeyIndex::default(),
            }),
            key_projection: Some((name, field_span)),
            fold: None,
            reduce: None,
            par_map: None,
            items: None,
            awaiting_key: false,
            keyed_preflight_done: true,
            span,
            finished: false,
        }
    }

    #[test]
    fn materialized_projected_group_checks_deadline_before_the_next_field() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let field_span = Span::at(crate::source::SourceId::new(0), 4);
        let symbols = crate::symbol::SymbolOwner::new();
        symbols.clone().with_current(|| {
            let name = Name::intern("key");
            let input = || {
                let mut rows = vec![LoweredValue::Record(Arc::new(BTreeMap::from([
                    (Arc::from("key"), LoweredValue::Int(17)),
                ]))); 1024];
                rows.push(LoweredValue::Record(Arc::new(BTreeMap::new())));
                LoweredValue::List(rows)
            };

            let mut evaluator = Evaluator::new(Vec::new());
            let mut slots = [LoweredValue::Int(88)];
            for stop_at in [1, 2] {
                let mut stage = materialized_projected_group(input(), name, span, field_span);
                let outer = evaluator.open_within_deadline(std::time::Duration::from_secs(60), span);
                let mut polls = 0;
                let mut deadline = None;
                let error = stage.next_keyed_with_poll(&mut evaluator, &mut slots, |evaluator, span| {
                    polls += 1;
                    if polls == stop_at {
                        deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                    }
                    evaluator.check_within_deadline(span)
                }).err().expect("deadline must stop before the next projected field");
                assert_eq!(polls, stop_at);
                assert_eq!(error.within, deadline);
                assert_eq!(error.span, Some(span));
                let completed = (stop_at - 1) * 1024;
                let Some(IndexedPipelineItems::Materialized(items)) = &stage.items else {
                    panic!("projected group has a materialized source");
                };
                assert_eq!(items.len(), 1025 - completed);
                let Some(IndexedKeyedStage::Group { groups, .. }) = &stage.keyed else {
                    panic!("projected group has a group accumulator");
                };
                assert_eq!(groups.iter().map(|(_, rows)| rows.len()).sum::<usize>(), completed);
                assert!(matches!(slots[0], LoweredValue::Int(88)));
                stage.finish(&mut evaluator, Some(&error)).unwrap();
                assert!(stage.items.is_none());
                evaluator.close_within_deadline(deadline.expect("poll opened deadline"));
                evaluator.close_within_deadline(outer);
            }

            let mut ordinary = materialized_projected_group(input(), name, span, field_span);
            let error = ordinary.next_keyed(&mut evaluator, &mut slots)
                .err().expect("the last row has no key");
            assert_eq!(error.kind, "missing-field");
            assert_eq!(error.span, Some(field_span));

            let mut failed_input = materialized_projected_group(
                lowered_result_err_value(RuntimeError::new("group-input", "earlier input failure")),
                name,
                span,
                field_span,
            );
            let deadline = evaluator.open_within_deadline(std::time::Duration::ZERO, span);
            let error = failed_input.next_keyed_with_poll(&mut evaluator, &mut slots, |_, _| {
                panic!("input failure precedes any group poll");
            }).err().expect("upstream input error");
            assert_eq!(error.kind, "group-input");
            evaluator.close_within_deadline(deadline);
        });
    }

    #[test]
    fn materialized_table_collection_polls_before_first_and_between_chunks() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for stop_at in [1_usize, 2, 3] {
            let mut input = (0..2049).map(LoweredValue::Int).collect::<Vec<_>>().into_iter();
            let mut polls = 0;
            let mut deadline = None;
            let error = indexed_collect_materialized_table_rows(&mut input, || {
                polls += 1;
                if polls == stop_at {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            }).expect_err("deadline must stop table collection");
            assert_eq!(polls, stop_at);
            assert_eq!(input.len(), 2049 - (stop_at - 1) * 1024);
            assert_eq!(error.within, deadline);
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline.expect("poll opened the deadline"));
        }
        for count in [0_usize, 1, 1024, 1025, 2049] {
            let mut input = (0..count as i64).map(LoweredValue::Int).collect::<Vec<_>>().into_iter();
            let mut polls = 0;
            let records = indexed_collect_materialized_table_rows(&mut input, || {
                polls += 1;
                Ok(())
            }).unwrap();
            assert_eq!(polls, count.div_ceil(1024));
            assert_eq!(records.len(), count);
            assert!(records.iter().enumerate().all(|(index, value)| {
                matches!(value, LoweredValue::Int(number) if *number == index as i64)
            }));
        }
    }

    #[test]
    fn materialized_table_deadline_leaves_stdout_unchanged() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let input = || LoweredValue::List(vec![LoweredValue::Record(Arc::new(btree_map(vec![
            (Arc::from("value"), LoweredValue::Int(17)),
        ])))]);
        for columns in [None, Some(vec!["value".to_string()])] {
            let mut evaluator = Evaluator::new(Vec::new());
            evaluator.stdout.extend_from_slice(b"before\n");
            let deadline = evaluator.open_within_deadline(std::time::Duration::ZERO, span);
            let result = indexed_table_print(&mut evaluator, input(), columns.clone(), span);
            let error = result.expect_err("expired table deadline must fail before output");
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            assert_eq!(evaluator.stdout.as_slice(), b"before\n");
            evaluator.close_within_deadline(deadline);

            let deadline = evaluator.open_within_deadline(std::time::Duration::from_secs(60), span);
            indexed_table_print(&mut evaluator, input(), columns.clone(), span).unwrap();
            evaluator.close_within_deadline(deadline);
            let mut ordinary = Evaluator::new(Vec::new());
            ordinary.stdout.extend_from_slice(b"before\n");
            indexed_table_print(&mut ordinary, input(), columns, span).unwrap();
            assert_eq!(evaluator.stdout, ordinary.stdout);
        }
    }

    #[test]
    fn materialized_bytes_chunks_polls_before_first_and_between_chunks() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let input: Vec<u8> = (0..2051).map(|i| i as u8).collect();
        for stop_at in [1, 2] {
            let mut polls = 0;
            let mut deadline = None;
            let result = indexed_bytes_chunks_with_poll(&input, 2, || {
                polls += 1;
                if polls == stop_at {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            });
            let error = result.expect_err("deadline must stop chunk collection");
            let deadline = deadline.expect("poll established a deadline");
            assert_eq!(polls, stop_at);
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline);
        }
        let mut polls = 0;
        let actual = indexed_bytes_chunks_with_poll(&input, 2, || { polls += 1; Ok(()) }).unwrap();
        assert_eq!(polls, 2);
        assert_eq!(actual.len(), input.len().div_ceil(2));
        for (actual, expected) in actual.iter().zip(input.chunks(2)) {
            assert_eq!(lowered_bytes_value(actual), Some(expected));
        }
        assert!(indexed_bytes_chunks_with_poll(&[], 2, || panic!("no empty-input poll")).unwrap().is_empty());
    }

    #[test]
    fn materialized_json_lines_polls_before_first_row_and_across_blank_rows() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let input = format!("{}not JSON\n", " \r\n".repeat(1024));
        for stop_at in [1, 2] {
            let mut polls = 0;
            let mut deadline = None;
            let result = crate::modules::json::parse_json_lines_with_poll::<LoweredValue>(&input, span, || {
                polls += 1;
                if polls == stop_at {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            });
            let error = result.expect_err("deadline must precede the malformed row");
            let deadline = deadline.expect("poll established a deadline");
            assert_eq!(polls, stop_at);
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline);
        }
        let mut polls = 0;
        let result = crate::modules::json::parse_json_lines_with_poll::<LoweredValue>(
            "not JSON\n",
            span,
            || { polls += 1; Ok(()) },
        );
        assert_eq!(polls, 1);
        assert!(result.expect_err("an active poll must not swallow a malformed row").within.is_none());
    }

    #[test]
    fn materialized_shuffle_checks_deadline_between_swaps() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let original: Vec<_> = (0..2050).collect();
        let mut items = original.clone();
        let mut polls = 0;
        let mut deadline = None;
        let error = indexed_shuffle_items(&mut items, 7, || {
            polls += 1;
            if polls == 2 {
                deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
            }
            evaluator.check_within_deadline(span)
        })
        .unwrap_err();
        assert_eq!(polls, 2);
        assert_eq!(error.within, deadline);
        assert_eq!(error.span, Some(span));
        assert_ne!(items, original, "the deadline interrupts an in-progress shuffle");
        evaluator.close_within_deadline(deadline.expect("deadline opened at the second poll"));

        let mut complete = original.clone();
        let mut polls = 0;
        indexed_shuffle_items(&mut complete, 7, || {
            polls += 1;
            evaluator.check_within_deadline(span)
        })
        .unwrap();
        assert_eq!(polls, 3);
        assert_ne!(items, complete, "the interrupted shuffle did not finish");
        complete.sort_unstable();
        assert_eq!(complete, original);
    }

    #[test]
    fn materialized_shuffle_preserves_seeded_order() {
        let mut items = [1, 2, 3, 4];
        indexed_shuffle_items(&mut items, 7, || Ok(())).unwrap();
        assert_eq!(items, [2, 4, 3, 1]);

        for size in [0usize, 1, 4, 1023, 1024, 1025, 1026, 2050] {
            for seed in [0, 7, u64::MAX] {
                let mut untimed: Vec<_> = (0..size).collect();
                let mut timed = untimed.clone();
                let mut state = seed ^ (size as u64).wrapping_mul(0x9e3779b97f4a7c15);
                for index in (1..size).rev() {
                    untimed.swap(index, indexed_shuffle_index(&mut state, index));
                }
                let mut polls = 0;
                indexed_shuffle_items(&mut timed, seed, || {
                    polls += 1;
                    Ok(())
                })
                .unwrap();
                assert_eq!(timed, untimed, "size {size}, seed {seed}");
                assert_eq!(polls, size.saturating_sub(1).div_ceil(1024));
            }
        }
    }

    #[test]
    fn polled_sort_matches_a_stable_sort_and_bounds_the_work_between_polls() {
        let mut state = 7u64;
        let size = SORT_RUN * 5 + 3;
        let shuffled: Vec<(usize, usize)> = (0..size).map(|index| (indexed_shuffle_index(&mut state, 499), index)).collect();
        let ascending: Vec<_> = (0..size).map(|index| (index / 3, index)).collect();
        let descending: Vec<_> = (0..size).map(|index| ((size - index) / 3, index)).collect();
        for input in [shuffled, ascending, descending, Vec::new(), vec![(2, 0), (1, 1), (2, 2)]] {
            let mut expected = input.clone();
            expected.sort_by_key(|(key, _)| *key);
            let compared = std::cell::Cell::new(0usize);
            let mut most = 0;
            let sorted = sort_with_poll(input, SORT_RUN, |left, right| {
                compared.set(compared.get() + 1);
                left.0.cmp(&right.0)
            }, || {
                most = most.max(compared.replace(0));
                Ok(())
            }).unwrap();
            assert_eq!(sorted, expected);
            assert!(most <= SORT_RUN * 16, "{most} comparisons between polls");
        }

        let input = (0..size).map(|_| indexed_shuffle_index(&mut state, size)).collect();
        let mut polls = 0;
        let error = sort_with_poll(input, SORT_RUN, usize::cmp, || {
            polls += 1;
            if polls == 14 { Err(RuntimeError::new("stop", "stop")) } else { Ok(()) }
        }).unwrap_err();
        assert_eq!((error.kind.as_str(), polls), ("stop", 14), "a poll after the runs are sorted stops the merge");
    }

    #[test]
    fn materialized_repeat_checks_deadline_inside_one_copy() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let items: Vec<_> = (0..2049).map(LoweredValue::Int).collect();
        let mut repeated = Vec::new();
        let mut batches = 0;
        let mut deadline = None;
        let error = indexed_repeat_items(&items, 1, &mut repeated, || {
            batches += 1;
            if batches == 2 {
                deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
            }
            evaluator.check_within_deadline(span)
        })
        .unwrap_err();
        assert_eq!(error.within, deadline);
        assert_eq!(error.span, Some(span));
        assert_eq!(repeated.len(), 1024);
        evaluator.close_within_deadline(deadline.unwrap());

        repeated.clear();
        indexed_repeat_items(&items, 1, &mut repeated, || {
            evaluator.check_within_deadline(span)
        })
        .unwrap();
        assert!(repeated.iter().zip(&items).all(|(actual, expected)| {
            matches!((actual, expected), (LoweredValue::Int(a), LoweredValue::Int(b)) if a == b)
        }));
        assert_eq!(repeated.len(), items.len());

        repeated.clear();
        indexed_repeat_items(&items[..2], 2, &mut repeated, || Ok(())).unwrap();
        assert!(matches!(
            repeated.as_slice(),
            [
                LoweredValue::Int(0),
                LoweredValue::Int(1),
                LoweredValue::Int(0),
                LoweredValue::Int(1),
            ]
        ));
    }

    #[test]
    fn materialized_repeat_bounds_poll_count_across_small_copies() {
        let item = [LoweredValue::Int(5)];
        let mut repeated = Vec::new();
        let mut polls = 0;
        indexed_repeat_items(&item, 2049, &mut repeated, || {
            polls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(polls, 3);
        assert_eq!(repeated.len(), 2049);

        repeated.clear();
        indexed_repeat_items(&item, 0, &mut repeated, || panic!("zero count polled")).unwrap();
        indexed_repeat_items(&[], 2049, &mut repeated, || panic!("empty input polled")).unwrap();
        assert!(repeated.is_empty());
    }

    #[test]
    fn materialized_selectors_honor_deadlines_without_consuming_input() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let poll = |evaluator: &mut Evaluator, span| evaluator.check_within_deadline(span);
        for (tag, expected) in [
            (FullStageTag::Last, 4),
            (FullStageTag::Min, 2),
            (FullStageTag::Max, 7),
        ] {
            let mut items = IndexedPipelineItems::Materialized(vec![
                LoweredValue::Int(2),
                LoweredValue::Int(7),
                LoweredValue::Int(4),
            ].into_iter());
            let deadline = evaluator.open_within_deadline(std::time::Duration::ZERO, span);
            let Err(error) = indexed_select_items(&mut evaluator, &mut items, tag, span, poll) else {
                panic!("selector completed after its deadline");
            };
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline);
            assert!(matches!(
                &items,
                IndexedPipelineItems::Materialized(input) if input.len() == 3
            ));
            assert!(matches!(
                indexed_select_items(&mut evaluator, &mut items, tag, span, poll).unwrap(),
                Some(LoweredValue::Int(value)) if value == expected
            ));
            assert!(indexed_select_items(&mut evaluator, &mut items, tag, span, poll).unwrap().is_none());
        }
    }

    #[test]
    fn materialized_selectors_poll_inside_long_inputs() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for tag in [FullStageTag::Last, FullStageTag::Min, FullStageTag::Max] {
            let mut items = IndexedPipelineItems::Materialized(
                (0..2049).map(LoweredValue::Int).collect::<Vec<_>>().into_iter(),
            );
            let mut polls = 0;
            let mut deadline = None;
            let result = indexed_select_items(&mut evaluator, &mut items, tag, span, |evaluator, span| {
                polls += 1;
                if polls == 2 {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            });
            let Err(error) = result else {
                panic!("selector did not poll after its first batch");
            };
            assert_eq!(polls, 2);
            let deadline = deadline.expect("second poll established a deadline");
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            assert!(matches!(
                &items,
                IndexedPipelineItems::Materialized(input) if input.len() == 1025
            ));
            evaluator.close_within_deadline(deadline);
        }
    }

    #[test]
    fn materialized_text_lines_polls_cumulative_scanned_bytes() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for text in ["a".repeat(2050), "\n".repeat(2050)] {
            let text: Arc<str> = Arc::from(text);
            for stop_at in [1, 2, 3] {
                let mut remaining = 0;
                let mut polls = 0;
                let mut deadline = None;
                let result = indexed_text_lines(text.clone(), 0, text.len(), |bytes, cursor, end| {
                    indexed_text_newline_with_poll(bytes, cursor, end, &mut remaining, || {
                        polls += 1;
                        if polls == stop_at {
                            deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                        }
                        evaluator.check_within_deadline(span)
                    })
                });
                let Err(error) = result else { panic!("text.lines completed after its deadline") };
                assert_eq!(polls, stop_at);
                assert_eq!(error.within, deadline);
                assert_eq!(error.span, Some(span));
                evaluator.close_within_deadline(deadline.unwrap());
            }
        }
    }

    #[test]
    fn materialized_text_lines_keeps_utf8_views_and_line_breaks() {
        let text: Arc<str> = Arc::from(format!("§{}é\r\nα\n\nω\rTAIL", "a".repeat(1023)));
        let end = text.len() - 4;
        let mut remaining = 0;
        let mut polls = 0;
        let rows = indexed_text_lines(text.clone(), 2, end, |bytes, cursor, end| {
            indexed_text_newline_with_poll(bytes, cursor, end, &mut remaining, || {
                polls += 1;
                Ok(())
            })
        }).unwrap();
        let first = format!("{}é", "a".repeat(1023));
        assert_eq!(rows.iter().map(lowered_str_value).collect::<Vec<_>>(),
            [Some(first.as_str()), Some("α"), Some(""), Some("ω")]);
        assert_eq!(polls, 2);
    }


    #[test]
    fn materialized_range_polls_before_first_item_and_during_fill() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for (start, end) in [(0, 2049), (2049, 0)] {
            for (stop_at, count) in [(1, 0), (2, 1024)] {
                let mut polls = 0;
                let mut filled = 0;
                let mut deadline = None;
                let result = indexed_range_values(start, end, span, |value| {
                    filled += 1;
                    value
                }, || {
                    polls += 1;
                    if polls == stop_at {
                        deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                    }
                    evaluator.check_within_deadline(span)
                });
                let Err(error) = result else { panic!("range completed after a deadline") };
                assert_eq!(polls, stop_at);
                assert_eq!(filled, count);
                assert_eq!(error.within, deadline);
                assert_eq!(error.span, Some(span));
                evaluator.close_within_deadline(deadline.unwrap());
            }
        }
    }

    #[test]
    fn materialized_range_preserves_order_and_reservation_error() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        for (start, end) in [(0, 0), (0, 4), (4, 0), (0, 2049), (2049, 0), (i64::MIN, i64::MIN + 3), (i64::MAX, i64::MAX - 3)] {
            let mut polls = 0;
            let plain: Vec<i64> = if start <= end { (start..end).collect() } else { (end + 1..=start).rev().collect() };
            let timed = indexed_range_values(start, end, span, |value| value, || {
                polls += 1;
                Ok(())
            }).unwrap();
            assert_eq!(timed, plain);
            assert_eq!(polls, plain.len().div_ceil(1024));
        }

        let result = indexed_range_values(i64::MIN, i64::MAX, span, |value| value, || {
            panic!("capacity overflow must precede the first deadline poll")
        });
        let Err(error) = result else { panic!("an oversized range was allocated") };
        assert_eq!(error.span, Some(span));
        assert!(error.propagated);
        assert!(error.within.is_none());
    }

    #[test]
    fn materialized_zip_polls_before_first_pair_and_between_pairs() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for stop_at in [1, 2] {
            let mut left = IndexedPipelineItems::Materialized(
                (0..2049).map(LoweredValue::Int).collect::<Vec<_>>().into_iter(),
            );
            let right = (0..2049).map(LoweredValue::Int).collect();
            let mut polls = 0;
            let mut deadline = None;
            let result = indexed_zip_items(&mut evaluator, &mut left, right, span, |evaluator, span| {
                polls += 1;
                if polls == stop_at {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            });
            let Err(error) = result else { panic!("zip completed after a deadline") };
            let deadline = deadline.expect("poll established a deadline");
            assert_eq!(polls, stop_at);
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline);
            let remaining = if stop_at == 1 { 2049 } else { 1025 };
            assert!(matches!(&left, IndexedPipelineItems::Materialized(input) if input.len() == remaining));
        }
    }

    #[test]
    fn materialized_zip_exhaustion_does_not_poll() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for (left_count, right_count) in [(0, 1), (1, 0)] {
            let mut left = IndexedPipelineItems::Materialized(
                (0..left_count).map(LoweredValue::Int).collect::<Vec<_>>().into_iter(),
            );
            let right = (0..right_count).map(LoweredValue::Int).collect();
            let deadline = evaluator.open_within_deadline(std::time::Duration::ZERO, span);
            let rows = indexed_zip_items(&mut evaluator, &mut left, right, span, |evaluator, span| {
                evaluator.check_within_deadline(span)
            }).unwrap();
            assert!(rows.is_empty());
            evaluator.close_within_deadline(deadline);
        }
    }

    #[test]
    fn materialized_zip_preserves_shortest_order_with_polling() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for (left_count, right_count) in [(0, 2), (2, 0), (2, 3), (3, 2), (1025, 1026), (1026, 1025)] {
            for poll in [false, true] {
                let mut left = IndexedPipelineItems::Materialized(
                    (0..left_count).map(LoweredValue::Int).collect::<Vec<_>>().into_iter(),
                );
                let right = (100..100 + right_count).map(LoweredValue::Int).collect();
                let rows = indexed_zip_items(&mut evaluator, &mut left, right, span, |evaluator, span| {
                    if poll { evaluator.check_within_deadline(span) } else { Ok(()) }
                }).unwrap();
                assert_eq!(rows.len(), left_count.min(right_count) as usize);
                let remaining = (left_count - right_count).max(0) as usize;
                assert!(matches!(&left, IndexedPipelineItems::Materialized(input) if input.len() == remaining));
                for (index, row) in rows.iter().enumerate() {
                    let LoweredValue::Record(fields) = row else { panic!("zip pair must be a record") };
                    assert!(matches!(fields.get("left"), Some(LoweredValue::Int(value)) if *value == index as i64));
                    assert!(matches!(fields.get("right"), Some(LoweredValue::Int(value)) if *value == 100 + index as i64));
                }
            }
        }
    }

    #[test]
    fn materialized_batch_polls_before_first_item_and_between_batches() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        for stop_at in [1, 2] {
            let mut items = IndexedPipelineItems::Materialized(
                (0..2049).map(LoweredValue::Int).collect::<Vec<_>>().into_iter(),
            );
            let mut polls = 0;
            let mut deadline = None;
            let mut poll = |evaluator: &mut Evaluator, span: Span| {
                polls += 1;
                if polls == stop_at {
                    deadline = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
                }
                evaluator.check_within_deadline(span)
            };
            let result = indexed_batch_items(&mut evaluator, &mut items, Some(7), None, None, span, &mut poll);
            let Err(error) = result else { panic!("batch completed after a deadline") };
            let deadline = deadline.expect("poll established a deadline");
            assert_eq!(polls, stop_at);
            assert_eq!(error.within, Some(deadline));
            assert_eq!(error.span, Some(span));
            evaluator.close_within_deadline(deadline);
            let remaining = if stop_at == 1 { 2049 } else { 1025 };
            assert!(matches!(&items, IndexedPipelineItems::Materialized(input) if input.len() == remaining));
        }
    }

    #[test]
    fn materialized_sum_honors_the_enclosing_deadline_without_draining_input() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let mut items = IndexedPipelineItems::Materialized(vec![
            LoweredValue::Int(17),
            LoweredValue::Int(25),
        ].into_iter());
        let deadline = evaluator.open_within_deadline(std::time::Duration::ZERO, span);
        let error = indexed_sum_rows(&mut evaluator, span, |evaluator, span| items.next(evaluator, span), Evaluator::check_within_deadline).unwrap_err();
        assert_eq!(error.within, Some(deadline));
        assert_eq!(error.span, Some(span));
        evaluator.close_within_deadline(deadline);
        assert_eq!(indexed_sum_rows(&mut evaluator, span, |evaluator, span| items.next(evaluator, span), Evaluator::check_within_deadline).unwrap(), 42);
    }

    #[test]
    fn materialized_shared_sum_polls_before_cloning_or_reaching_next_chunk() {
        let span = Span::at(crate::source::SourceId::new(0), 0);
        let mut evaluator = Evaluator::new(Vec::new());
        let mut values = vec![LoweredValue::Int(0); 1024];
        values[1023] = LoweredValue::Int(i64::MAX);
        values.extend([LoweredValue::Int(1), LoweredValue::Int(-1)]);
        let retained = Arc::new(values);
        let shared = || LoweredValue::ResultOk(Box::new(LoweredValue::SharedList(Arc::clone(&retained))));
        let outer = evaluator.open_within_deadline(std::time::Duration::from_secs(60), span);
        let mut polls = 0;
        let mut expired = None;
        let error = indexed_sum_value(&mut evaluator, shared(), span, |evaluator, span| {
            polls += 1;
            assert_eq!(Arc::strong_count(&retained), 2, "the reduction still borrows the original list");
            if polls == 2 {
                expired = Some(evaluator.open_within_deadline(std::time::Duration::ZERO, span));
            }
            evaluator.check_within_deadline(span)
        }).unwrap_err();
        assert_eq!(polls, 2);
        assert_eq!(error.within, expired);
        assert_eq!(error.span, Some(span));
        evaluator.close_within_deadline(expired.expect("second poll expired"));
        evaluator.close_within_deadline(outer);

        let overflow = indexed_sum_value(&mut evaluator, shared(), span, Evaluator::check_within_deadline).unwrap_err();
        assert_eq!(overflow.kind, "integer-overflow");
    }
}
