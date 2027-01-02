use crate::runtime::eval::CoverageOutcome;
use crate::runtime::eval::indexed::full::decode::ValueCheckView;
use super::{
    Arc, AssignOp, BTreeMap, BinaryOp, Binding, ControlFlow, Duration,
    DeferKind, Evaluator, FileRedirectionMode, Flow, FormatSpec, FunctionHeader, FunctionName,
    LoweredFunctionKey, CallableKind, LoweredCompItem, LoweredMapCursor,
    LoweredProjectedReduceState, LoweredReduceProjection,
    LoweredListItems, LoweredReturnKind, LoweredScalarCursor, LoweredStrPredicate,
    LoweredTagValue, LoweredType, LoweredValue, MethodArgs, Name, PathValue, ProcessEnd, ProcessInvocation,
    ProcessRedirection, ProcessStatus, RecordMap, RedirectionKind,
    RedirectionStream, ReduceByOp, RunError, RunKind, RuntimeError, RuntimeOp,
    Span, SpawnOptions, StmtFlow, StreamValue, TraceArg, TraceError, TraceKind,
    TracePayload, Traceback, TracebackFrame, TracebackFrameKind, Type, Value,
    append_lowered_map_literal, assign_lowered_bytes_view,
    assign_lowered_str_view, bind_indexed_comp_target, bind_lowered_comp_target, btree_map,
    bytes_contains,
    check_env_name, checked_int_binary, select_lowered_extremum, validate_lowered_extrema_item, compare_lowered_sort_keys, compound_assignment_value,
    error_constructor, execute_run_with_policy, exit_status, fs_module,
    lowered_assign_value, lowered_binary_value, lowered_bool_arg_or,
    lowered_bytes_parts, lowered_bytes_value,
    lowered_command_plan_value,
    lowered_contains_value,
    lowered_count_key, lowered_duration_arg,
    lowered_error_message, lowered_freeze_large_slot_list, store_list_item, store_map_entry, lowered_index_from_end_value,
    lowered_index_value, lowered_inline_stats_field_value, lowered_inline_stats_to_record_vec,
    lowered_map_literal_key, lowered_match_no_arm, lowered_nonnegative_count,
    lowered_path_arg, lowered_path_from_value, lowered_path_like_arg,
    lowered_path_method_value, lowered_pipeline_input,
    lowered_pipeline_item_count, lowered_pipeline_record_list, lowered_process_run_error,
    lowered_record_field_value, lowered_held_record_field_value,
    lowered_record_vec_or_stats, lowered_reduce_fields_owned,
    lowered_reduce_group_insert, lowered_reduce_key_value_owned, lowered_result_err_value,
    lowered_result_ok, lowered_slice_value, lowered_sort_key_orderable, lowered_splice_arg_items,
    lowered_stats_field_value, lowered_status_segment_record, lowered_stmt_flow_to_flow,
    lowered_str_arg_owned, lowered_str_byte_at_value,
    lowered_str_byte_len_value,
    lowered_str_count_lines_value, lowered_str_key, lowered_str_list_arg, lowered_str_parts,
    lowered_str_predicate_text, lowered_str_predicate_value, lowered_str_value,
    lowered_str_view_value, lowered_table_print_value, lowered_tag_key,
    lowered_trim_is_empty_value, lowered_trim_str_predicate_value,
    lowered_type_name, lowered_value_argv_len,
    lowered_value_from_runtime_any,
    path_bytes, push_lowered_display, push_lowered_fmt_value, push_lowered_native_fmt_value,
    run_pipeline_inherit_with_policy,
    identified_structured_error_constructor, runtime_error_from_value, splice_to_argv,
    ValueView, value_matches_static_type, value_to_argv_bytes,
};
use crate::map_key::MapKey;
use crate::runtime::eval::BuildExprId;
use crate::runtime::eval::BindingNamespaceLease;
use crate::runtime::eval::route_witness::{
    RouteWitnessMode, recursive_route,
};
use crate::runtime::eval::indexed::IrVerifyError;
use crate::runtime::eval::indexed::full::decode::{
    ErrorExprView, FmtPartView, ListPosition, ListView, RecordEntryView,
};
use crate::runtime::eval::indexed::full::{
    FrameStrategy, FullDriverTag, FullExecution, FullFunctionView,
    FullPayload, FullProgram, FullStageTag, FullTag,
};
use crate::runtime::eval::indexed::full::schema::{ExprView, ExprViewKind};
use crate::runtime::eval::lower::{lowered_error_value_has_facet, lowered_record_field};
use crate::runtime::eval::lowered_ops::lowered_record_update_batch;
use crate::runtime::eval::{
    LoweredTopLevelSlot, LoweredTypeCheck, ModuleCallPlan, Propagation,
    process_handle,
};
use smallvec::SmallVec;

pub(in crate::runtime::eval) mod cleanup_policy;
pub(in crate::runtime::eval) mod explicit_run;
mod producer;
mod serial_pipeline;
mod assignments;
mod calls;
mod context;
mod driver;
mod operands;
mod patterns;
mod pipeline;
mod process;
mod values;
mod work_list;

pub(super) use assignments::lowered_shares_backing;
use assignments::{
    append_checked_local_record_list, apply_indexed_assignment, checked_indexed_assignment,
    indexed_assignment_operand,
    indexed_assignment_takes_target, resolve_assign_index, apply_indexed_path_assignment,
};
pub(super) use calls::indexed_callable_identity;
pub(super) use work_list::is_queue_method;
use calls::{append_call_argument, indexed_typed_callee_kind};
pub(in crate::runtime::eval) use operands::indexed_error;
use operands::{
    indexed_value, decode_record_updates,
    decode_match_expr, match_expr_arm_at,
    record_update_at, MatchExprPosition, RecordUpdatePosition,
    decode_fmt,
};

use process::run_target_and_leading_argv;
use values::{
    capture_checked_error, lowered_condition_bool, lowered_fallback_value,
    lowered_err_with_cause, finish_record_field_buffer, lowered_comp_iterable,
    proc_call_result,
};

use xsh_registry::stream_parameters::DEFAULT_PAR_MAP_WORKERS;

/// Eager sequence materialization reports host capacity failures through XSH errors.
fn indexed_allocation_error(kind: &str, span: Span) -> RuntimeError {
    let mut error = RuntimeError::host(
        kind,
        &std::io::Error::from_raw_os_error(libc::ENOMEM),
    ).with_span(span);
    // Materialization failure belongs to the checked expression, so local
    // Result boundaries must capture it just like explicit propagation.
    error.propagated = true;
    error
}

fn indexed_range_values<T>(
    start: i64,
    end: i64,
    span: Span,
    mut integer: impl FnMut(i64) -> T,
    mut poll: impl FnMut() -> Result<(), RuntimeError>,
) -> Result<Vec<T>, RuntimeError> {
    let count = usize::try_from(start.abs_diff(end))
        .map_err(|_| indexed_allocation_error("range", span))?;
    let mut values = Vec::new();
    values.try_reserve_exact(count).map_err(|_| indexed_allocation_error("range", span))?;
    let mut next = start;
    while next != end {
        poll()?;
        if start < end {
            let stop = next.saturating_add(1024).min(end);
            values.extend((next..stop).map(&mut integer));
            next = stop;
        } else {
            let stop = next.saturating_sub(1024).max(end);
            values.extend((stop + 1..=next).rev().map(&mut integer));
            next = stop;
        }
    }
    Ok(values)
}

/// The `RunArg::mode` of an explicit `@` splice.
const RUN_ARG_SPLICE: u32 = 2;

#[derive(Clone, Copy)]
pub(super) struct RegisteredDefer(u32);

impl RegisteredDefer {
    fn new(value: u32, kind: DeferKind) -> Self {
        assert!(value < DeferKind::INDEX_LIMIT, "deferred expression index overflows its word");
        Self(value | ((kind as u32) << DeferKind::INDEX_BITS))
    }

    fn value(self) -> u32 {
        self.0 & (DeferKind::INDEX_LIMIT - 1)
    }

    fn kind(self) -> DeferKind {
        DeferKind::from_encoded(self.0 >> DeferKind::INDEX_BITS)
            .expect("registered defer kind is verified")
    }
}

enum AssertionFailure {
    Operands(LoweredValue, LoweredValue),
    Reached(String),
    False,
}

enum AssertionWork {
    Expr(u32),
    CoverageOperand(Span),
    Left {
        op: BinaryOp,
        right: u32,
    },
    Right {
        op: BinaryOp,
        left_failure: Option<String>,
    },
}

/// One `par-map` item as a worker left it.
struct ParMapItemOutcome {
    /// Its value or runtime error.
    result: Result<LoweredValue, RuntimeError>,
    /// The control flow its callback left pending.
    flow: Option<StmtFlow>,
    /// The traceback of a `?` failure.
    traceback: Option<Traceback>,
    /// Whether the item ended after its worker acted on the stage being
    /// stopped. Such an item did not end on its own, so it never decides
    /// the stage.
    interrupted: bool,
}

pub(super) trait RecordFieldSink {
    fn field_reserve(&mut self, additional: usize);
    fn field_put_unsorted(&mut self, field: Name, value: LoweredValue);
}

impl RecordFieldSink for Vec<(Name, LoweredValue)> {
    fn field_reserve(&mut self, additional: usize) { self.reserve_exact(additional); }
    fn field_put_unsorted(&mut self, field: Name, value: LoweredValue) {
        if let Some((_, slot)) = self.iter_mut().find(|(key, _)| *key == field) {
            *slot = value;
        } else {
            self.push((field, value));
        }
    }
}

impl RecordFieldSink for crate::runtime::eval::RecordFieldBuffer {
    fn field_reserve(&mut self, additional: usize) { self.reserve_exact(additional); }
    fn field_put_unsorted(&mut self, field: Name, value: LoweredValue) {
        if let Some((_, slot)) = self.iter_mut().find(|(key, _)| *key == field) {
            *slot = value;
        } else {
            self.push((field, value));
        }
    }
}

/// Whether a spread operand is a record value this representation can spread.
pub(in crate::runtime::eval) fn spread_record_supported(value: &LoweredValue) -> bool {
    matches!(
        value,
        LoweredValue::Record(_)
            | LoweredValue::Module(_)
            | LoweredValue::RecordVec(_)
            | LoweredValue::Stats { .. }
            | LoweredValue::StatsBlob(_)
    )
}

pub(in crate::runtime::eval) fn spread_record_error_unlocated(value: &LoweredValue) -> RuntimeError {
    RuntimeError::new(
        "type-error",
        format!("record spread expected Record, found {}", value.type_name()),
    )
}

pub(super) fn spread_record_error(value: &LoweredValue, span: Span) -> RuntimeError {
    spread_record_error_unlocated(value).with_span(span)
}

pub(in crate::runtime::eval) fn put_record_override(
    fields: &mut crate::runtime::eval::RecordFieldBuffer,
    name: Name,
    value: LoweredValue,
) {
    fields.field_put_unsorted(name, lowered_held_record_field_value(value));
}

/// The spread base a pending assignment overwrites in place: `slot = {...slot, ...}`.
///
/// Only a plain `Set` to an eligible local slot arms this, and the record literal
/// the assignment evaluates takes it before it can run anything else. The slot is
/// handed over only while this spread is its sole other holder.
#[derive(Clone, Copy)]
struct SpreadHandoverHint {
    program: usize,
    instruction: u32,
    slot: u32,
}

thread_local! {
    static SPREAD_HANDOVER_HINT: std::cell::Cell<Option<SpreadHandoverHint>> =
        const { std::cell::Cell::new(None) };
}

pub(super) struct SpreadHandoverGuard(Option<SpreadHandoverHint>);

impl Drop for SpreadHandoverGuard {
    fn drop(&mut self) {
        let previous = self.0;
        SPREAD_HANDOVER_HINT.with(|cell| cell.set(previous));
    }
}

pub(super) fn arm_spread_handover(
    execution: &FullExecution<'_>,
    instruction: u32,
    slot: usize,
) -> Option<SpreadHandoverGuard> {
    let slot = u32::try_from(slot).ok()?;
    let hint = SpreadHandoverHint {
        program: execution.program() as *const FullProgram as usize,
        instruction,
        slot,
    };
    let previous = SPREAD_HANDOVER_HINT.with(|cell| cell.replace(Some(hint)));
    Some(SpreadHandoverGuard(previous))
}

fn take_spread_handover(execution: &FullExecution<'_>, instruction: u32) -> Option<usize> {
    SPREAD_HANDOVER_HINT.with(|cell| {
        let hint = cell.get()?;
        if hint.instruction == instruction
            && hint.program == execution.program() as *const FullProgram as usize
        {
            cell.set(None);
            Some(hint.slot as usize)
        } else {
            None
        }
    })
}

fn record_fields_sorted(fields: &[(Name, LoweredValue)]) -> bool {
    fields.windows(2).all(|pair| pair[0].0 <= pair[1].0)
}

/// The record literal an assignment's value builds, through value checks that
/// only validate what the literal already produced.
pub(super) fn record_literal_instruction(
    execution: &FullExecution<'_>,
    mut instruction: u32,
) -> Option<u32> {
    loop {
        let (tag, payload) = execution.instruction_id(instruction).ok()?;
        match tag {
            FullTag::ExprRecord => return Some(instruction),
            FullTag::ExprCheckedValue => {
                let ExprView::CheckedValue { value, .. } =
                    ExprView::decode(execution, tag, payload).ok()?
                else {
                    return None;
                };
                instruction = value.raw();
            }
            _ => return None,
        }
    }
}

/// Builds `{...base, name: value, ...}` from a `RecordVec` base and its evaluated
/// overrides. A base with no other holder is updated in place, including a slot
/// the armed assignment hands over; a shared base is copied into one new block.
pub(super) fn finish_spread_record(
    mut base: crate::runtime::eval::RecordFields,
    overrides: crate::runtime::eval::RecordFieldBuffer,
    mut handover: Option<&mut LoweredValue>,
) -> LoweredValue {
    // Collapse duplicate override names, keeping the last value.
    let mut unique = crate::runtime::eval::RecordFieldBuffer::new();
    for (name, value) in overrides {
        if let Some((_, slot)) = unique.iter_mut().find(|(key, _)| *key == name) {
            *slot = value;
        } else {
            unique.push((name, value));
        }
    }
    if unique.is_empty() {
        return lowered_record_vec_or_stats(base);
    }
    let mut new_fields = 0;
    for (name, _) in unique.iter() {
        if !base.iter().any(|(field, _)| field == name) {
            new_fields += 1;
        }
    }
    if new_fields == 0 {
        let mut cleared = false;
        if let Some(slot) = handover.as_deref_mut()
            && matches!(&*slot, LoweredValue::RecordVec(fields) if Arc::ptr_eq(fields, &base))
            && Arc::strong_count(&base) == 2
            && Arc::weak_count(&base) == 0
        {
            // The assignment replaces this slot with the spread's result, so
            // dropping the slot's reference leaves `base` uniquely owned.
            *slot = LoweredValue::Unit;
            cleared = true;
        }
        if Arc::strong_count(&base) == 1
            && Arc::weak_count(&base) == 0
            && let Some(fields) = Arc::get_mut(&mut base)
        {
            for (name, value) in unique {
                let index = fields
                    .iter()
                    .position(|(field, _)| *field == name)
                    .expect("existing override names were classified as present");
                fields[index].1 = value;
            }
            if !record_fields_sorted(fields) {
                fields.sort_unstable_by_key(|(name, _)| *name);
            }
            let value = lowered_record_vec_or_stats(base);
            if cleared && let Some(slot) = handover.as_deref_mut() {
                *slot = value.clone();
            }
            return value;
        }
    }
    let len = base.len() + new_fields;
    let mut target = Arc::<[(Name, LoweredValue)]>::new_uninit_slice(len);
    {
        let slice = Arc::get_mut(&mut target).expect("new Arc has no aliases");
        let mut slot = slice.iter_mut();
        for (field, value) in base.iter() {
            let output = slot.next().expect("spread target length covers base fields");
            match unique.iter().position(|(name, _)| name == field) {
                Some(index) => {
                    let (_, replacement) = unique.remove(index);
                    output.write((*field, replacement));
                }
                None => { output.write((*field, LoweredValue::clone(value))); }
            }
        }
        for (name, value) in unique.drain(..) {
            slot.next().expect("spread target length covers new fields").write((name, value));
        }
        assert!(slot.next().is_none(), "spread target length matches its fields");
    }
    // SAFETY: structure(none): reads no prepared IR; every slot was initialized above, so the whole slice is initialized.
    let mut fields = unsafe { target.assume_init() };
    Arc::get_mut(&mut fields).expect("new Arc has no aliases").sort_unstable_by_key(|(name, _)| *name);
    lowered_record_vec_or_stats(fields)
}

fn append_indexed_record_entry<S: RecordFieldSink>(
    entry: RecordEntryView<'_>,
    fields: &mut S,
    value: LoweredValue,
    remaining_entries: usize,
    span: Span,
) -> Result<(), RuntimeError> {
    if let RecordEntryView::Field(name, _) = entry {
        fields.field_put_unsorted(name, lowered_held_record_field_value(value));
        return Ok(());
    }
    append_spread_value(fields, value, remaining_entries, Some(span))
}

fn append_spread_value<S: RecordFieldSink>(
    fields: &mut S,
    value: LoweredValue,
    remaining_entries: usize,
    span: Option<Span>,
) -> Result<(), RuntimeError> {
    let spread_len = match &value {
        LoweredValue::Record(record) | LoweredValue::Module(record) => record.len(),
        LoweredValue::RecordVec(record) => record.len(),
        LoweredValue::Stats { .. } | LoweredValue::StatsBlob(_) => 4,
        value => {
            let error = spread_record_error_unlocated(value);
            return Err(match span {
                Some(span) => error.with_span(span),
                None => error,
            });
        }
    };
    fields.field_reserve(spread_len + remaining_entries);
    match value {
        LoweredValue::Record(record) | LoweredValue::Module(record) => {
            for (key, value) in record.iter() {
                fields.field_put_unsorted(Name::intern(key.as_ref()), value.clone());
            }
        }
        LoweredValue::RecordVec(record) => {
            for (key, value) in record.iter() {
                fields.field_put_unsorted(*key, LoweredValue::clone(value));
            }
        }
        LoweredValue::Stats { blanks, code, comments } => {
            for (key, value) in lowered_inline_stats_to_record_vec(blanks, code, comments) {
                fields.field_put_unsorted(key, value);
            }
        }
        LoweredValue::StatsBlob(stats) => {
            for (key, value) in stats.to_record_vec() {
                fields.field_put_unsorted(key, value);
            }
        }
        _ => unreachable!("spread source was checked above"),
    }
    Ok(())
}

/// Finish an already evaluated leading spread using its complete runtime record.
pub(in crate::runtime::eval) fn finish_leading_spread(
    base: LoweredValue,
    overrides: crate::runtime::eval::RecordFieldBuffer,
    span: Option<Span>,
    handover: Option<&mut LoweredValue>,
) -> Result<LoweredValue, RuntimeError> {
    let base = match base {
        LoweredValue::RecordVec(fields) => return Ok(finish_spread_record(fields, overrides, handover)),
        base => base,
    };
    let mut record = crate::runtime::eval::RecordFieldBuffer::new();
    append_spread_value(&mut record, base, overrides.len(), span)?;
    for (name, value) in overrides {
        record.field_put_unsorted(name, value);
    }
    Ok(finish_record_field_buffer(record))
}

/// A formatted string or path being assembled from its parts.
struct IndexedFmt {
    text: String,
    native: Vec<u8>,
    path_span: Option<Span>,
}

impl IndexedFmt {
    fn push_text(&mut self, text: &str) {
        if self.path_span.is_some() {
            self.native.extend_from_slice(text.as_bytes())
        } else {
            self.text.push_str(text)
        }
    }

    fn push_value(
        &mut self,
        value: &LoweredValue,
        span: Span,
        spec: Option<&FormatSpec>,
    ) -> Result<(), RuntimeError> {
        if self.path_span.is_some() {
            push_lowered_native_fmt_value(&mut self.native, value, span, spec)
        } else {
            push_lowered_fmt_value(&mut self.text, value, span, spec)
        }
    }

    fn finish(self) -> Result<LoweredValue, RuntimeError> {
        match self.path_span {
            Some(span) => Ok(LoweredValue::Path(
                PathValue::new(self.native).map_err(|error| error.with_span(span))?,
            )),
            None => Ok(LoweredValue::Str(self.text.into())),
        }
    }
}

#[derive(Clone)]
enum ContextScopeRestore {
    Cwd {
        previous: std::path::PathBuf,
        span: Span,
    },
    Env(super::super::RuntimeEnv),
    /// The identity of the deadline the scope opened.
    Within {
        id: u64,
    },
}

fn indexed_eager_atom_value<'e>(
    execution: &'e FullExecution<'_>,
    tag: FullTag,
    mut payload: FullPayload<'e>,
    slots: &mut [LoweredValue],
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if tag == FullTag::ExprStr {
        let raw = payload.raw().map_err(|error| indexed_error(error, span))?;
        return execution.shared_string(raw).map(LoweredValue::Str).map_err(|error| indexed_error(error, span));
    }
    let view = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, span))?;
    let value = match view {
        ExprView::Null => LoweredValue::Null,
        ExprView::Unit => LoweredValue::Unit,
        ExprView::Int(value) => LoweredValue::Int(value),
        ExprView::UInt(value) => LoweredValue::Int(value),
        ExprView::Float(value) => LoweredValue::Float(value),
        ExprView::Duration(value) => LoweredValue::Duration(value),
        ExprView::Bool(value) => LoweredValue::Bool(value),
        ExprView::Str(value) => LoweredValue::Str(Arc::from(value)),
        ExprView::Bytes(value) => LoweredValue::Bytes(value.into()),
        ExprView::PreparedRegex(value) => LoweredValue::Regex(Box::new(value.clone())),
        ExprView::PreparedConstant(value) => value.0.clone(),
        ExprView::Path(value) => LoweredValue::Path(
            PathValue::new(value.to_vec())
                .map_err(|error| indexed_error(IrVerifyError::at(None, error.message.clone()), span))?,
        ),
        ExprView::Param(slot) => {
            lowered_freeze_large_slot_list(&mut slots[slot]);
            slots[slot].clone()
        }
        _ => unreachable!("only eager atom tags reach this value helper"),
    };
    Ok(value)
}

fn indexed_slot_index_value(
    execution: &FullExecution<'_>,
    base: u32,
    key: u32,
    slots: &mut [LoweredValue],
    span: Span,
) -> Result<Option<LoweredValue>, RuntimeError> {
    let (base_tag, base_payload) = indexed_value(execution.instruction_id(base), span)?;
    if base_tag != FullTag::ExprParam || execution.program().has_scheme_callable_values() {
        return Ok(None);
    }
    let (key_tag, key_payload) = indexed_value(execution.instruction_id(key), span)?;
    if !key_tag.is_eager_atom() {
        return Ok(None);
    }
    let ExprView::Param(slot) = ExprView::decode(execution, base_tag, base_payload)
        .map_err(|error| indexed_error(error, span))?
    else {
        unreachable!("parameter tag has a typed parameter view")
    };
    let key = indexed_eager_atom_value(execution, key_tag, key_payload, slots, span)?;
    lowered_freeze_large_slot_list(&mut slots[slot]);
    crate::runtime::eval::lowered_ops::lowered_index_ref(&slots[slot], &key, span).map(Some)
}

pub(super) fn indexed_frame_apply_tag(tag: FullTag) -> bool {
    matches!(
        tag,
        FullTag::ExprFunctionRef
            | FullTag::ExprPathFrom
            | FullTag::ExprEmptyMap
            | FullTag::ExprRange
            | FullTag::ExprTag
            | FullTag::ExprTargetVariant
            | FullTag::ExprSlice
            | FullTag::ExprStrByteLen
            | FullTag::ExprStrByteAt
            | FullTag::ExprStrPredicate
            | FullTag::ExprGlob
            | FullTag::ExprAbort
            | FullTag::ExprFail
            | FullTag::ExprError
            | FullTag::ExprProcessCommandArgv
            | FullTag::ExprFsFiles
            | FullTag::ExprFsWalk
            | FullTag::ExprFsList
            | FullTag::ExprFsTempDir
            | FullTag::ExprFsMkdir
            | FullTag::ExprFsRemove
            | FullTag::ExprPathReadText
            | FullTag::ExprPathReadBytes
            | FullTag::ExprPathExists
            | FullTag::ExprPathExecutable
            | FullTag::ExprPathDu
            | FullTag::ExprPathMetadata
            | FullTag::ExprPathReadlink
            | FullTag::ExprPathResolve
            | FullTag::ExprPathWrite
            | FullTag::ExprPathMkdir
            | FullTag::ExprPathRemove
    )
}

pub(in crate::runtime::eval) enum IndexedFrameApplyChild {
    Unsupported,
    Complete,
    Expression(u32),
}

pub(in crate::runtime::eval) fn indexed_frame_apply_child_id(
    tag: FullTag,
    view: &mut ExprView<'_>,
    position: usize,
    span: Span,
) -> Result<IndexedFrameApplyChild, RuntimeError> {
    if !indexed_frame_apply_tag(tag) {
        return Ok(IndexedFrameApplyChild::Unsupported);
    }
    indexed_frame_apply_child(tag, view, position, None, None, span)
        .map(|child| match child {
            Some(child) => IndexedFrameApplyChild::Expression(child.id),
            None => IndexedFrameApplyChild::Complete,
        })
}

pub(super) fn indexed_type_check(
    check: crate::runtime::eval::indexed::full::decode::TypeCheckView<'_>,
    span: Span,
) -> Result<LoweredTypeCheck, RuntimeError> {
    Ok(LoweredTypeCheck {
        ty: check
            .ty
            .materialize().map(Arc::new)
            .map_err(|error| indexed_error(error, span))?,
        name: Arc::from(check.name),
        schema: check.schema.cloned(),
    })
}

fn integer_record_matches(fields: &[Name], value: &LoweredValue) -> bool {
    let LoweredValue::RecordVec(record) = value else { return false; };
    fields.iter().all(|name| record.iter().find(|(field, _)| field == name).is_some_and(|(_, value)| matches!(value, LoweredValue::Int(_))))
}

pub(super) enum CheckedValueOutcome {
    Value(LoweredValue),
    Propagate(LoweredValue),
}

fn fatal_uint_key(evaluator: &Evaluator, value: LoweredValue, span: Span) -> Result<LoweredValue, RuntimeError> {
    let check = LoweredTypeCheck { ty: Arc::new(Type::UInt), name: Arc::from("UInt"), schema: None };
    match crate::runtime::eval::require::require_value(evaluator, value, &check, span) {
        LoweredValue::ResultOk(value) => Ok(*value),
        LoweredValue::ResultErr(error) => match *error {
            crate::runtime::value::Value::Error(error) => Err(*error),
            _ => unreachable!("UInt validation returns a schema error"),
        },
        _ => unreachable!("UInt validation returns a Result"),
    }
}

pub(super) fn finish_checked_value(
    evaluator: &Evaluator,
    execution: &FullExecution<'_>,
    invocation: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
    instruction: u32,
    check: &ValueCheckView<'_>,
    value: LoweredValue,
    span: Span,
) -> Result<CheckedValueOutcome, RuntimeError> {
    match check {
        ValueCheckView::MembershipKey(ordinal) | ValueCheckView::MapKey(ordinal) => {
            let mode = match check {
                ValueCheckView::MembershipKey(_) => execution.membership_key_check(instruction, *ordinal, invocation),
                ValueCheckView::MapKey(_) => execution.map_key_check(instruction, *ordinal, invocation),
                _ => unreachable!(),
            }.map_err(|error| indexed_error(error, span))?;
            let check = LoweredTypeCheck { ty: Arc::new(Type::UInt), name: Arc::from("UInt"), schema: None };
            match mode {
                crate::runtime::eval::indexed::full::PreparedIndexKeyCheck::UInt => Ok(CheckedValueOutcome::Propagate(crate::runtime::eval::require::require_value(evaluator, value, &check, span))),
                crate::runtime::eval::indexed::full::PreparedIndexKeyCheck::FatalUInt => fatal_uint_key(evaluator, value, span).map(CheckedValueOutcome::Value),
                crate::runtime::eval::indexed::full::PreparedIndexKeyCheck::Ordinary => Ok(CheckedValueOutcome::Value(value)),
            }
        }
        ValueCheckView::FatalUIntKey => fatal_uint_key(evaluator, value, span).map(CheckedValueOutcome::Value),
        ValueCheckView::RecordConstructor(_) => Ok(CheckedValueOutcome::Value(value)),
        ValueCheckView::Ground(check) => {
            let value = materialize_indexed_scheme_value(execution, invocation, instruction, value, span)?;
            let fits = check
                .ty
                .value_fits(crate::runtime::eval::type_view::ValueView::Lowered(&value))
                .map_err(|error| indexed_error(error, span))?;
            if fits == Some(true) {
                let list = check.ty.unvalidated_is_list().map_err(|error| indexed_error(error, span))?;
                let value = if list { value.materialize_list() } else { value };
                return Ok(CheckedValueOutcome::Value(value));
            }
            let ty = check.ty.retained().map_err(|error| indexed_error(error, span))?;
            super::checked_storage_value(evaluator, &value, ty, check.name, span)?;
            Ok(CheckedValueOutcome::Value(value.materialize_validated_list(ty)))
        }
        ValueCheckView::Materialization(id) => {
            let program = execution.program();
            let static_owner = program.has_static_module_materialization(*id).then(|| {
                execution.program_owner().dispatch_arc(evaluator.indexed_program.as_ref())
            }).flatten();
            let (value, ty) = program.materialize_checked_value(*id, instruction, invocation, value, static_owner.as_ref())
                .map_err(|error| indexed_error(error, span))?;
            super::checked_storage_value(evaluator, &value, &ty, &ty.to_string(), span)?;
            Ok(CheckedValueOutcome::Value(value.materialize_validated_list(&ty)))
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum FrameApplyOperand {
    Raw,
    Path(&'static str),
    Bool(&'static str),
    StringList(&'static str),
    ErrorFailMessage,
    ExitStatus,
}

pub(super) enum FrameApplyValue {
    Value(LoweredValue),
    Path(PathValue),
    Bool(bool),
    String(String),
    StringList(Vec<String>),
    ExitStatus(u8),
}

pub(super) struct FrameApplyChild {
    pub(super) id: u32,
    pub(super) operand: Option<FrameApplyOperand>,
    pub(super) tag_position: Option<ListPosition<BuildExprId>>,
    pub(super) next_tag_position: Option<ListPosition<BuildExprId>>,
    pub(super) error_field_position: Option<ListPosition<(Arc<str>, BuildExprId)>>,
    pub(super) next_error_field_position: Option<ListPosition<(Arc<str>, BuildExprId)>>,
    pub(super) span: Span,
}

type FrameApplyField = Option<(u32, Option<FrameApplyOperand>)>;

fn indexed_frame_apply_child_from_fields<const N: usize>(
    fields: [FrameApplyField; N],
    position: usize,
    span: Span,
) -> Option<FrameApplyChild> {
    fields
        .into_iter()
        .flatten()
        .nth(position)
        .map(|(id, operand)| FrameApplyChild {
            id,
            operand,
            tag_position: None,
            next_tag_position: None,
            error_field_position: None,
            next_error_field_position: None,
            span,
        })
}

pub(super) fn indexed_frame_apply_child(
    tag: FullTag,
    view: &mut ExprView<'_>,
    position: usize,
    tag_position: Option<ListPosition<BuildExprId>>,
    error_field_position: Option<ListPosition<(Arc<str>, BuildExprId)>>,
    span: Span,
) -> Result<Option<FrameApplyChild>, RuntimeError> {
    let child = match view {
        ExprView::ProcessCommandArgv(command) => indexed_frame_apply_child_from_fields(
            [
                Some((command.target.raw(), None)),
                Some((command.argv.raw(), None)),
                command.cwd.map(|id| (id.raw(), None)),
                command.env.map(|id| (id.raw(), None)),
                command.stdin.map(|id| (id.raw(), None)),
                command.stdout.map(|id| (id.raw(), None)),
                command.stderr.map(|id| (id.raw(), None)),
                command.stdout_append.map(|id| (id.raw(), None)),
                command.stderr_append.map(|id| (id.raw(), None)),
                command.timeout.map(|id| (id.raw(), None)),
                command.detach.map(|id| (id.raw(), None)),
                command.new_session.map(|id| (id.raw(), None)),
                command.ignore_hup.map(|id| (id.raw(), None)),
                command.cpu_max.map(|id| (id.raw(), None)),
                command.accept.map(|id| (id.raw(), None)),
                command.same_group.map(|id| (id.raw(), None)),
                command.env_clear.map(|id| (id.raw(), None)),
            ],
            position,
            command.span,
        ),
        ExprView::FunctionRef { .. } | ExprView::EmptyMap | ExprView::TargetVariant { .. }
        | ExprView::Glob { .. } => None,
        ExprView::PathFrom { value, span } => {
            indexed_frame_apply_child_from_fields([(Some((value.raw(), None)))], position, *span)
        }
        ExprView::Range { start, end, span } => indexed_frame_apply_child_from_fields(
            [(Some((start.raw(), None))), (Some((end.raw(), None)))],
            position,
            *span,
        ),
        ExprView::Tag { fields, .. } => {
            if let Some(tag_position) = tag_position {
                fields
                    .resume(tag_position)
                    .map_err(|error| indexed_error(error, span))?;
            }
            let tag_position = ListView::position(fields);
            let Some(id) = fields
                .next()
                .transpose()
                .map_err(|error| indexed_error(error, span))?
            else {
                return Ok(None);
            };
            let next_tag_position = ListView::position(fields);
            return Ok(Some(FrameApplyChild {
                id: id.raw(),
                operand: None,
                tag_position: Some(tag_position),
                next_tag_position: Some(next_tag_position),
                error_field_position: None,
                next_error_field_position: None,
                span,
            }));
        }
        ExprView::Abort { status, span } => indexed_frame_apply_child_from_fields(
            [Some((status.raw(), Some(FrameApplyOperand::ExitStatus)))],
            position,
            *span,
        ),
        ExprView::Fail { message, span } => indexed_frame_apply_child_from_fields(
            [Some((message.raw(), Some(FrameApplyOperand::ErrorFailMessage)))],
            position,
            *span,
        ),
        ExprView::Error(ErrorExprView::Structured { fields, .. }) => {
            if let Some(error_field_position) = error_field_position {
                fields.resume(error_field_position).map_err(|error| {
                    RuntimeError::new(
                        "indexed-ir",
                        format!(
                            "structured error field: indexed IR verification failed: {}",
                            error.message
                        ),
                    )
                    .with_span(span)
                })?;
            }
            let error_field_position = ListView::position(fields);
            let Some((_, id)) = fields.next().transpose().map_err(|error| {
                RuntimeError::new(
                    "indexed-ir",
                    format!(
                        "structured error field: indexed IR verification failed: {}",
                        error.message
                    ),
                )
                .with_span(span)
            })? else {
                return Ok(None);
            };
            let next_error_field_position = ListView::position(fields);
            return Ok(Some(FrameApplyChild {
                id: id.raw(),
                operand: None,
                tag_position: None,
                next_tag_position: None,
                error_field_position: Some(error_field_position),
                next_error_field_position: Some(next_error_field_position),
                span,
            }));
        }
        ExprView::Slice { base, start, end, span } => indexed_frame_apply_child_from_fields(
            [Some((base.raw(), None)), start.map(|id| (id.raw(), None)), end.map(|id| (id.raw(), None))],
            position,
            *span,
        ),
        ExprView::StrByteLen { receiver, span } => {
            indexed_frame_apply_child_from_fields([Some((receiver.raw(), None))], position, *span)
        }
        ExprView::StrByteAt { receiver, index, span } => indexed_frame_apply_child_from_fields(
            [Some((receiver.raw(), None)), Some((index.raw(), None))],
            position,
            *span,
        ),
        ExprView::StrPredicate { receiver, needle, span, .. } => {
            indexed_frame_apply_child_from_fields(
                [Some((receiver.raw(), None)), Some((needle.raw(), None))],
                position,
                *span,
            )
        }
        ExprView::FsFiles { root, gitignore, stat, hidden, exts, span, .. }
        | ExprView::FsWalk { root, gitignore, stat, hidden, ignore_names: exts, span, .. } => {
            let operation = if tag == FullTag::ExprFsFiles { "fs.files" } else { "fs.walk" };
            let files = tag == FullTag::ExprFsFiles;
            indexed_frame_apply_child_from_fields(
                [
                    Some((root.raw(), Some(FrameApplyOperand::Path(operation)))),
                    gitignore.map(|id| (id.raw(), Some(FrameApplyOperand::Bool(operation)))),
                    stat.map(|id| (id.raw(), Some(FrameApplyOperand::Bool(operation)))),
                    exts.filter(|_| files).map(|id| (id.raw(), Some(FrameApplyOperand::StringList("fs.files exts")))),
                    hidden.map(|id| (id.raw(), Some(FrameApplyOperand::Bool(operation)))),
                    exts.filter(|_| !files).map(|id| (id.raw(), Some(FrameApplyOperand::StringList("fs.walk ignore_names")))),
                ],
                position,
                *span,
            )
        }
        ExprView::FsList { path, stat, ordered, span, .. } => {
            indexed_frame_apply_child_from_fields(
                [
                    Some((path.raw(), Some(FrameApplyOperand::Path("fs.children")))),
                    stat.map(|id| (id.raw(), Some(FrameApplyOperand::Bool("fs.children")))),
                    ordered.map(|id| (id.raw(), Some(FrameApplyOperand::Bool("fs.children")))),
                ],
                position,
                *span,
            )
        }
        ExprView::FsTempDir { .. } => None,
        ExprView::PathWrite { path, data, span, .. } => indexed_frame_apply_child_from_fields(
            [
                Some((path.raw(), Some(FrameApplyOperand::Path("write")))),
                Some((data.raw(), Some(FrameApplyOperand::Raw))),
            ],
            position,
            *span,
        ),
        ExprView::FsMkdir { path, parents, span }
        | ExprView::PathMkdir { path, parents, span } => {
            let operation = if tag == FullTag::ExprFsMkdir { "fs.mkdir" } else { "mkdir" };
            indexed_frame_apply_child_from_fields(
                [
                    Some((path.raw(), Some(FrameApplyOperand::Path(operation)))),
                    parents.map(|id| (id.raw(), Some(FrameApplyOperand::Bool(operation)))),
                ],
                position,
                *span,
            )
        }
        ExprView::FsRemove { path, missing_ok, span }
        | ExprView::PathRemove { path, missing_ok, span } => {
            let operation = if tag == FullTag::ExprFsRemove { "fs.remove" } else { "remove" };
            indexed_frame_apply_child_from_fields(
                [
                    Some((path.raw(), Some(FrameApplyOperand::Path(operation)))),
                    missing_ok.map(|id| (id.raw(), Some(FrameApplyOperand::Bool(operation)))),
                ],
                position,
                *span,
            )
        }
        ExprView::PathReadText { path, span }
        | ExprView::PathReadBytes { path, span }
        | ExprView::PathExists { path, span }
        | ExprView::PathExecutable { path, span }
        | ExprView::PathDu { path, span }
        | ExprView::PathMetadata { path, span }
        | ExprView::PathReadlink { path, span }
        | ExprView::PathResolve { path, span } => {
            indexed_frame_apply_child_from_fields([Some((path.raw(), None))], position, *span)
        }
        _ => unreachable!("frame apply tag has a matching typed view"),
    };
    Ok(child)
}

impl FrameApplyValue {
    fn path(self) -> PathValue {
        let Self::Path(path) = self else {
            unreachable!("frame-apply path operand was converted before apply")
        };
        path
    }

    fn bool(self) -> bool {
        let Self::Bool(value) = self else {
            unreachable!("frame-apply bool operand was converted before apply")
        };
        value
    }

    fn string_list(self) -> Vec<String> {
        let Self::StringList(values) = self else {
            unreachable!("frame-apply string-list operand was converted before apply")
        };
        values
    }

    fn into_module_argument(self) -> LoweredValue {
        match self {
            Self::Value(value) => value,
            Self::Path(value) => LoweredValue::Path(value),
            Self::Bool(value) => LoweredValue::Bool(value),
            _ => unreachable!("typed frame-apply operand stays with its host operation"),
        }
    }
}

fn convert_frame_apply_operand(
    value: LoweredValue,
    operand: FrameApplyOperand,
    span: Span,
) -> Result<FrameApplyValue, RuntimeError> {
    match operand {
        FrameApplyOperand::Raw => Ok(FrameApplyValue::Value(value)),
        FrameApplyOperand::Path(operation) => Ok(FrameApplyValue::Path(lowered_path_arg(value, operation, span)?)),
        FrameApplyOperand::Bool(operation) => Ok(FrameApplyValue::Bool(lowered_bool_arg_or(Some(value), false, operation, span)?)),
        FrameApplyOperand::StringList(operation) => Ok(FrameApplyValue::StringList(lowered_str_list_arg(Some(value), operation, span)?)),
        FrameApplyOperand::ErrorFailMessage => match lowered_str_value(&value) {
            Some(message) => Ok(FrameApplyValue::String(message.to_string())),
            None => Err(RuntimeError::new(
                "type-error",
                format!("error.fail expected Str, found {}", value.type_name()),
            )
            .with_span(span)),
        },
        FrameApplyOperand::ExitStatus => match value {
            LoweredValue::Int(status) => {
                Ok(FrameApplyValue::ExitStatus(exit_status(status, span)?))
            }
            value => Err(RuntimeError::new(
                "type-error",
                format!("exit status expected Int, found {}", value.type_name()),
            )
            .with_span(span)),
        },
    }
}

pub(super) fn indexed_frame_apply_operand(
    value: LoweredValue,
    operand: Option<FrameApplyOperand>,
    span: Span,
) -> Result<FrameApplyValue, RuntimeError> {
    match operand {
        Some(operand) => convert_frame_apply_operand(value, operand, span),
        None => Ok(FrameApplyValue::Value(value)),
    }
}

fn indexed_frame_apply_prepares_operands(tag: FullTag) -> bool {
    matches!(
        tag,
        FullTag::ExprFsFiles
            | FullTag::ExprFsWalk
            | FullTag::ExprFsList
            | FullTag::ExprFsMkdir
            | FullTag::ExprFsRemove
            | FullTag::ExprPathWrite
            | FullTag::ExprPathMkdir
            | FullTag::ExprPathRemove
    )
}

pub(super) fn indexed_function_ref_value(
    function: FunctionName,
    kind: CallableKind,
    program: &FullProgram,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let key = function.as_name().map(LoweredFunctionKey::Name)
        .or_else(|| function.as_qualified().map(LoweredFunctionKey::Qualified));
    let owner = match key {
        Some(key) => program.dynamic_callable_identity(key, kind).map_err(|error| indexed_error(error, span))?,
        None => None,
    };
    Ok(LoweredValue::Callable(match owner {
        Some(owner) => crate::runtime::value::CallableValue::named_with_owner(kind, function, Arc::clone(owner)),
        None => crate::runtime::value::CallableValue::named(kind, function),
    }))
}

pub(super) fn materialize_indexed_callable(
    evaluator: &Evaluator,
    execution: &FullExecution<'_>,
    invocation: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
    instruction: u32,
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let relationship = execution.program().scheme_callable_expression(instruction).map_err(|error| indexed_error(error, span))?;
    if !execution.program().has_invocation(instruction) && relationship.is_none() { return Ok(value); }
    let materialization = match relationship {
        Some(relationship) => IndexedCallableMaterialization::Relationship(relationship),
        None => IndexedCallableMaterialization::Invocation { instruction, bindings: invocation },
    };
    prepare_indexed_callable(evaluator, execution, materialization, value, span)
}

enum IndexedCallableMaterialization<'a> {
    Relationship(u32),
    Invocation { instruction: u32, bindings: &'a crate::runtime::eval::indexed::full::PreparedInvocationBindings },
}

pub(super) fn retain_indexed_scheme_callable(
    evaluator: &Evaluator, execution: &FullExecution<'_>, instruction: u32,
    value: LoweredValue, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    if !execution.program().has_scheme_callable_values() { return Ok(value); }
    let Some(relationship) = execution.program().scheme_callable_expression(instruction).map_err(|error| indexed_error(error, span))? else { return Ok(value); };
    prepare_indexed_callable(evaluator, execution, IndexedCallableMaterialization::Relationship(relationship), value, span)
}

fn prepare_indexed_callable(
    evaluator: &Evaluator, execution: &FullExecution<'_>, materialization: IndexedCallableMaterialization<'_>,
    value: LoweredValue, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let (function, kind) = indexed_callable_identity(&value, span)?;
    let callable = match &value {
        LoweredValue::Callable(callable) => callable,
        _ => unreachable!("callable identity requires a callable value"),
    };
    if callable.instance().is_some_and(|instance| instance.kind != kind || instance.function != function) {
        return Err(RuntimeError::new("indexed-ir", "prepared callable identity disagrees with its owner").with_span(span));
    }
    let program = execution.program_owner().dispatch_arc(evaluator.indexed_program.as_ref())
        .ok_or_else(|| RuntimeError::new("indexed-ir", "prepared callable lost its executable program owner").with_span(span))?;
    if callable.instance().is_some_and(|instance| !Arc::ptr_eq(&instance.program, &program)) {
        return Err(RuntimeError::new("indexed-ir", "callable materialization belongs to another program").with_span(span));
    }
    let view = program.function_view(function, kind).map_err(|error| indexed_error(error, span))?
        .ok_or_else(|| RuntimeError::new("indexed-ir", "prepared callable target is missing").with_span(span))?;
    let actual_kind = view.callable_kind().map_err(|error| indexed_error(error, span))?;
    if actual_kind != kind {
        return Err(RuntimeError::new("indexed-ir", "prepared callable kind disagrees with its actual target").with_span(span));
    }
    let target = view.index();
    let state = match materialization {
        IndexedCallableMaterialization::Relationship(relationship) => {
            program.validate_scheme_callable_target(relationship, target, actual_kind).map_err(|error| indexed_error(error, span))?;
            if let Some(instance) = callable.instance() {
                match instance.state {
                    crate::runtime::eval::PreparedCallableState::SchemeValue(actual) => {
                        program.validate_scheme_callable_target(actual, target, actual_kind).map_err(|error| indexed_error(error, span))?;
                        if actual == relationship { return Ok(value); }
                    }
                    crate::runtime::eval::PreparedCallableState::Instance(_) => return Err(RuntimeError::new("indexed-ir", "instantiated callable cannot regain a quantified relationship").with_span(span)),
                }
            }
            crate::runtime::eval::PreparedCallableState::SchemeValue(relationship)
        }
        IndexedCallableMaterialization::Invocation { instruction, bindings } => {
            crate::runtime::eval::PreparedCallableState::Instance(program.invocation_applications(instruction, target, bindings)
                .map_err(|error| indexed_error(error, span))?)
        }
    };
    let callable = callable.reprepare(Arc::new(crate::runtime::eval::PreparedCallable {
        program, function, kind: actual_kind, state, binding_lease: None, declaration: None,
    }));
    Ok(LoweredValue::Callable(callable))
}

pub(super) fn materialize_indexed_scheme_value(
    execution: &FullExecution<'_>, invocation: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
    instruction: u32, value: LoweredValue, span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let program = execution.program();
    let Some(relationship) = program.scheme_callable_site(instruction) else { return Ok(value); };
    let LoweredValue::Callable(callable) = value else { return Err(RuntimeError::new("indexed-ir", "scheme callable materialization source is not callable").with_span(span)); };
    let prepared = callable.instance().ok_or_else(|| RuntimeError::new("indexed-ir", "scheme callable materialization has no checked program").with_span(span))?;
    if !std::ptr::eq(prepared.program.as_ref(), program) { return Err(RuntimeError::new("indexed-ir", "scheme callable materialization belongs to another program").with_span(span)); }
    let crate::runtime::eval::PreparedCallableState::SchemeValue(source) = &prepared.state else { return Err(RuntimeError::new("indexed-ir", "scheme callable materialization source is already instantiated").with_span(span)); };
    let target = program.function_view(prepared.function, prepared.kind).map_err(|error| indexed_error(error, span))?
        .ok_or_else(|| RuntimeError::new("indexed-ir", "scheme callable materialization target is absent").with_span(span))?.index();
    program.validate_scheme_callable_target(*source, target, prepared.kind).map_err(|error| indexed_error(error, span))?;
    program.validate_scheme_callable_target(relationship, target, prepared.kind).map_err(|error| indexed_error(error, span))?;
    let applications = program.invocation_applications(instruction, target, invocation).map_err(|error| indexed_error(error, span))?;
    Ok(LoweredValue::Callable(callable.reprepare(Arc::new(crate::runtime::eval::PreparedCallable {
        program: Arc::clone(&prepared.program), function: prepared.function, kind: prepared.kind,
        state: crate::runtime::eval::PreparedCallableState::Instance(applications),
        binding_lease: None, declaration: None,
    }))))
}

pub(super) fn indexed_path_from_value(
    value: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    Ok(LoweredValue::Path(lowered_path_from_value(value, "Path", span)?))
}

pub(super) fn indexed_empty_map_value() -> LoweredValue {
    LoweredValue::Map(crate::runtime::eval::empty_map())
}

pub(super) fn indexed_range_bound(
    value: &LoweredValue,
    bound: &str,
    span: Span,
) -> Result<i64, RuntimeError> {
    match value {
        LoweredValue::Int(value) => Ok(*value),
        value => Err(RuntimeError::new(
            "type-error",
            format!("range {bound} expected Int, found {}", value.type_name()),
        )
        .with_span(span)),
    }
}

pub(super) fn indexed_range_value(
    start: LoweredValue,
    end: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let (start, end) = indexed_range_bounds(&start, &end, span)?;
    Ok(LoweredValue::Stream(Box::new(StreamValue::from_int_range_live(start, end))))
}

/// The checked bounds of `range(start, end)`.
pub(in crate::runtime::eval) fn indexed_range_bounds(start: &LoweredValue, end: &LoweredValue, span: Span) -> Result<(i64, i64), RuntimeError> {
    let start = indexed_range_bound(start, "start", span)?;
    let end = indexed_range_bound(end, "end", span)?;
    let fits_in_list = usize::try_from(start.abs_diff(end))
        .ok()
        .and_then(|count| count.checked_mul(std::mem::size_of::<Value>()))
        .is_some_and(|bytes| bytes <= isize::MAX as usize);
    if !fits_in_list {
        return Err(indexed_allocation_error("range", span));
    }
    Ok((start, end))
}

/// Returns a shared `Arc<str>` for a tag variant name. Variant names repeat on
/// every construction; a small bounded thread-local cache keeps them from
/// allocating each time. Entries compare by content, so replacing a stale
/// entry stays correct across programs.
pub(in crate::runtime::eval) fn shared_tag_name(text: &str) -> Arc<str> {
    const SLOTS: usize = 512;
    thread_local! {
        static NAMES: std::cell::RefCell<[Option<Arc<str>>; SLOTS]> = const { std::cell::RefCell::new([const { None }; SLOTS]) };
    }
    if text.len() > 128 {
        return Arc::from(text);
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let slot = (hash as usize) & (SLOTS - 1);
    NAMES.with_borrow_mut(|slots| {
        if let Some(existing) = &slots[slot] && existing.as_ref() == text {
            return Arc::clone(existing);
        }
        let value: Arc<str> = Arc::from(text);
        slots[slot] = Some(Arc::clone(&value));
        value
    })
}

pub(super) fn indexed_tag_value(
    type_name: Name,
    wire: Option<Arc<crate::sema::wire_enums::WireEnumMapping>>,
    name: Arc<str>,
    mut fields: crate::runtime::eval::LoweredTagFields,
) -> LoweredValue {
    if fields.is_empty() {
        return super::super::unit_tag_value(type_name, wire.as_ref(), name.as_ref());
    }
    for field in &mut fields {
        lowered_freeze_large_slot_list(field);
    }
    LoweredValue::Tag(Arc::new(LoweredTagValue {
        type_name,
        wire,
        name,
        fields,
    }))
}

/// A fieldless enum value named from the string pool, shared with every
/// other construction of the same variant.
pub(super) fn indexed_unit_tag_value(
    type_name: Name,
    wire: Option<&Arc<crate::sema::wire_enums::WireEnumMapping>>,
    name: &str,
) -> LoweredValue {
    super::super::unit_tag_value(type_name, wire, name)
}

pub(super) fn indexed_byte_at_index(
    value: &LoweredValue,
    span: Span,
) -> Result<i64, RuntimeError> {
    match value {
        LoweredValue::Int(value) => Ok(*value),
        _ => Err(RuntimeError::new("type-error", "byte_at expected Int").with_span(span)),
    }
}

pub(super) fn indexed_str_byte_at_value(
    receiver: LoweredValue,
    index: LoweredValue,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let index = indexed_byte_at_index(&index, span)?;
    let byte = lowered_str_byte_at_value(&receiver, index, -1, span)?;
    Ok(if byte < 0 {
        LoweredValue::Null
    } else {
        LoweredValue::Int(byte)
    })
}

fn indexed_frame_apply_module_call(
    evaluator: &mut Evaluator,
    op: RuntimeOp,
    values: Vec<Option<LoweredValue>>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    match evaluator.eval_indexed_module_call_values(
        op,
        super::NativeArgumentValues::new(values),
        span,
        None,
    )? {
        ControlFlow::Continue(value) => Ok(value),
        ControlFlow::Break(_) => unreachable!("filesystem module calls do not break control flow"),
    }
}

fn indexed_frame_apply_host_value(
    evaluator: &mut Evaluator,
    tag: FullTag,
    view: ExprView<'_>,
    values: Vec<FrameApplyValue>,
) -> Result<LoweredValue, RuntimeError> {
    let mut values = values.into_iter();
    match view {
        ExprView::FsFiles { gitignore, stat, hidden, exts, result_wrapped, span, .. }
        | ExprView::FsWalk { gitignore, stat, hidden, ignore_names: exts, result_wrapped, span, .. } => {
            let root = values.next().expect("filesystem walk root operand").path();
            use xsh_registry::signature::{WALK_GITIGNORE_DEFAULT, WALK_HIDDEN_DEFAULT, WALK_STAT_DEFAULT};
            let gitignore = gitignore.map_or(WALK_GITIGNORE_DEFAULT, |_| values.next().expect("gitignore operand").bool());
            let stat = stat.map_or(WALK_STAT_DEFAULT, |_| values.next().expect("stat operand").bool());
            let files = tag == FullTag::ExprFsFiles;
            let extensions = exts.filter(|_| files).map_or_else(Vec::new, |_| values.next().expect("extensions operand").string_list());
            let hidden = hidden.map_or(WALK_HIDDEN_DEFAULT, |_| values.next().expect("hidden operand").bool());
            let ignore_names = exts.filter(|_| !files).map(|_| values.next().expect("ignore names operand").string_list());
            assert!(values.next().is_none(), "filesystem walk operand count mismatch");
            let emit = if tag == FullTag::ExprFsFiles { fs_module::WalkEmit::Files } else { fs_module::WalkEmit::All };
            let mut stream = match fs_module::walk_filesystem(
                evaluator.host_path(&root), gitignore, stat, hidden, emit, extensions, ignore_names, span,
            ) {
                Ok(stream) => stream,
                Err(error) if result_wrapped => return Ok(lowered_result_err_value(error)),
                Err(error) => return Err(error),
            };
            evaluator.register_returned_stream(&mut stream, span)?;
            let value = LoweredValue::Stream(Box::new(stream));
            Ok(if result_wrapped { lowered_result_ok(value) } else { value })
        }
        ExprView::FsList { op, stat, ordered, span, .. } => {
            let path = Some(values.next().expect("filesystem list path operand").into_module_argument());
            let stat = stat.map(|_| values.next().expect("filesystem list stat operand").into_module_argument());
            let ordered = ordered.map(|_| values.next().expect("filesystem list ordered operand").into_module_argument());
            assert!(values.next().is_none(), "filesystem list operand count mismatch");
            indexed_frame_apply_module_call(evaluator, op, vec![path, stat, ordered], span)
        }
        ExprView::FsMkdir { parents, span, .. } | ExprView::PathMkdir { parents, span, .. } => {
            let path = Some(values.next().expect("mkdir path operand").into_module_argument());
            let parents = parents.map(|_| values.next().expect("mkdir parents operand").into_module_argument());
            assert!(values.next().is_none(), "mkdir operand count mismatch");
            indexed_frame_apply_module_call(evaluator, RuntimeOp::FsMkdir, vec![path, parents], span)
        }
        ExprView::FsRemove { missing_ok, span, .. } | ExprView::PathRemove { missing_ok, span, .. } => {
            let path = Some(values.next().expect("remove path operand").into_module_argument());
            let missing_ok = missing_ok.map(|_| values.next().expect("remove missing_ok operand").into_module_argument());
            assert!(values.next().is_none(), "remove operand count mismatch");
            indexed_frame_apply_module_call(evaluator, RuntimeOp::FsRemove, vec![path, missing_ok], span)
        }
        ExprView::PathWrite { atomic, span, .. } => {
            let path = Some(values.next().expect("path write path operand").into_module_argument());
            let data = Some(values.next().expect("path write data operand").into_module_argument());
            assert!(values.next().is_none(), "path write operand count mismatch");
            let op = if atomic { RuntimeOp::FsWriteAtomic } else { RuntimeOp::FsWrite };
            indexed_frame_apply_module_call(evaluator, op, vec![path, data], span)
        }
        _ => unreachable!("frame-apply tag has a matching typed view"),
    }
}

pub(super) fn indexed_frame_apply_value(
    evaluator: &mut Evaluator,
    execution: &FullExecution<'_>,
    invocation: &crate::runtime::eval::indexed::full::PreparedInvocationBindings,
    instruction: u32,
    values: Vec<FrameApplyValue>,
    call_span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
    let view = ExprView::decode(execution, tag, payload)
        .map_err(|error| indexed_error(error, call_span))?;
    if indexed_frame_apply_prepares_operands(tag) {
        return indexed_frame_apply_host_value(evaluator, tag, view, values);
    }
    let view = match view {
        ExprView::Abort { span, .. } => {
            let mut values = values.into_iter();
            let Some(FrameApplyValue::ExitStatus(status)) = values.next() else {
                unreachable!("exit status operand was converted before apply")
            };
            assert!(values.next().is_none(), "exit has one operand");
            // A script's own exit always unwinds; only a forced harness
            // cancellation skips cleanup.
            return Err(RuntimeError::abort(status, false).with_span(span));
        }
        ExprView::Fail { .. } => {
            let mut values = values.into_iter();
            let Some(FrameApplyValue::String(message)) = values.next() else {
                unreachable!("error.fail message was converted before apply")
            };
            assert!(values.next().is_none(), "error.fail has one operand");
            return Ok(LoweredValue::ResultErr(Box::new(error_constructor(
                "validation",
                message,
            ))));
        }
        ExprView::Error(ErrorExprView::Structured {
            family,
            family_identity,
            variant,
            mut fields,
            facets,
        }) => {
            assert_eq!(fields.len(), values.len(), "structured error field count mismatch");
            let mut record = RecordMap::new();
            for value in values {
                let FrameApplyValue::Value(value) = value else {
                    unreachable!("structured error field remains a raw operand")
                };
                let (name, _) = fields
                    .next()
                    .transpose()
                    .map_err(|error| {
                        RuntimeError::new(
                            "indexed-ir",
                            format!(
                                "structured error field: indexed IR verification failed: {}",
                                error.message
                            ),
                        )
                        .with_span(call_span)
                    })?
                    .expect("structured error field remains in its encoded list");
                record.insert(Arc::from(name), value.into_value());
            }
            let mut facet_names = Vec::with_capacity(facets.len());
            for facet in facets {
                facet_names.push(
                    facet
                        .map_err(|error| {
                            RuntimeError::new(
                                "indexed-ir",
                                format!(
                                    "structured error facet: indexed IR verification failed: {}",
                                    error.message
                                ),
                            )
                            .with_span(call_span)
                        })?
                        .as_str()
                        .to_string(),
                );
            }
            let message = match record.get("message") {
                Some(Value::Str(message)) => message.to_string(),
                _ => format!("{family}.{variant}"),
            };
            return Ok(LoweredValue::Error(Box::new(identified_structured_error_constructor(
                family.to_string(),
                family_identity.to_string(),
                variant.to_string(),
                record,
                facet_names,
                message,
            ))));
        }
        view => view,
    };
    let values = values
        .into_iter()
        .map(|value| match value {
            FrameApplyValue::Value(value) => value,
            _ => unreachable!("non-filesystem frame-apply operand was not raw"),
        })
        .collect::<Vec<_>>();
    let mut values = values.into_iter();
    match view {
        ExprView::ProcessCommandArgv(command) => {
            let target = values.next().expect("process command target operand");
            let argv = values.next().expect("process command argv operand");
            let cwd = command.cwd.map(|_| values.next().expect("process command cwd operand"));
            let env = command.env.map(|_| values.next().expect("process command env operand"));
            let stdin = command.stdin.map(|_| values.next().expect("process command stdin operand"));
            let stdout = command.stdout.map(|_| values.next().expect("process command stdout operand"));
            let stderr = command.stderr.map(|_| values.next().expect("process command stderr operand"));
            let stdout_append = command.stdout_append.map(|_| values.next().expect("process command stdout_append operand"));
            let stderr_append = command.stderr_append.map(|_| values.next().expect("process command stderr_append operand"));
            let timeout = command.timeout.map(|_| values.next().expect("process command timeout operand"));
            let detach = command.detach.map(|_| values.next().expect("process command detach operand"));
            let new_session = command.new_session.map(|_| values.next().expect("process command new_session operand"));
            let ignore_hup = command.ignore_hup.map(|_| values.next().expect("process command ignore_hup operand"));
            let cpu_max = command.cpu_max.map(|_| values.next().expect("process command cpu_max operand"));
            let accept = command.accept.map(|_| values.next().expect("process command accept operand"));
            let same_group = command.same_group.map(|_| values.next().expect("process command same_group operand"));
            let env_clear = command.env_clear.map(|_| values.next().expect("process command env_clear operand"));
            assert!(values.next().is_none(), "process command operand count mismatch");
            lowered_command_plan_value(
                target,
                argv,
                cwd,
                env,
                stdin,
                stdout,
                stderr,
                stdout_append,
                stderr_append,
                timeout,
                detach,
                new_session,
                ignore_hup,
                cpu_max,
                accept,
                same_group,
                env_clear,
                command.span,
            )
            .map(LoweredValue::Command)
        }
        ExprView::FunctionRef { function, kind } => {
            assert!(values.next().is_none(), "function reference has no operands");
            let function = match function {
                crate::runtime::eval::indexed::full::decode::FunctionNameView::Name(name) => {
                    FunctionName::name(name)
                }
                crate::runtime::eval::indexed::full::decode::FunctionNameView::Qualified(name) => {
                    FunctionName::qualified(name)
                }
            };
            let value = indexed_function_ref_value(function, kind, execution.program(), call_span)?;
            materialize_indexed_callable(evaluator, execution, invocation, instruction, value, call_span)
        }
        ExprView::PathFrom { span, .. } => {
            let value = values.next().expect("path constructor operand");
            assert!(values.next().is_none(), "path constructor has one operand");
            indexed_path_from_value(value, span)
        }
        ExprView::EmptyMap => {
            assert!(values.next().is_none(), "empty map has no operands");
            Ok(indexed_empty_map_value())
        }
        ExprView::Range { span, .. } => {
            let start = values.next().expect("range start operand");
            let end = values.next().expect("range end operand");
            assert!(values.next().is_none(), "range has two operands");
            let mut value = indexed_range_value(start, end, span)?;
            evaluator.register_returned_lowered_stream(&mut value, span)?;
            Ok(value)
        }
        ExprView::TargetVariant { .. } => {
            assert!(values.next().is_none(), "target variant has no operands");
            let (family, name, wire) = execution.target_variant(instruction, invocation).map_err(|error| indexed_error(error, call_span))?;
            Ok(indexed_unit_tag_value(family, wire.as_ref(), name.as_ref()))
        }
        ExprView::Tag {
            type_name, name, wire, fields,
        } => {
            assert_eq!(fields.len(), values.len(), "tag field count mismatch");
            if fields.len() == 0 {
                Ok(indexed_unit_tag_value(type_name, wire, name))
            } else {
                Ok(indexed_tag_value(type_name, wire.cloned(), shared_tag_name(name), values.collect()))
            }
        }
        ExprView::Slice {
            start, end, span, ..
        } => {
            let base = values.next().expect("slice base operand");
            let start = start.map(|_| values.next().expect("slice start operand"));
            let end = end.map(|_| values.next().expect("slice end operand"));
            assert!(values.next().is_none(), "slice operand count mismatch");
            lowered_slice_value(base, start, end, span)
        }
        ExprView::StrByteLen { span, .. } => {
            let receiver = values.next().expect("byte length receiver");
            assert!(values.next().is_none(), "byte length has one operand");
            Ok(LoweredValue::Int(lowered_str_byte_len_value(&receiver, span)?))
        }
        ExprView::StrByteAt { span, .. } => {
            let receiver = values.next().expect("byte_at receiver");
            let index = values.next().expect("byte_at index");
            assert!(values.next().is_none(), "byte_at has two operands");
            indexed_str_byte_at_value(receiver, index, span)
        }
        ExprView::StrPredicate {
            predicate, span, ..
        } => {
            let receiver = values.next().expect("string predicate receiver");
            let needle = values.next().expect("string predicate needle");
            assert!(values.next().is_none(), "string predicate has two operands");
            Ok(LoweredValue::Bool(lowered_str_predicate_value(
                &receiver, predicate, &needle, span,
            )?))
        }
        ExprView::Glob { pattern, span } => {
            assert!(values.next().is_none(), "glob has no operands");
            evaluator.invalidate_impact_paths();
            let matches = crate::runtime::eval::expand_glob_pattern(&evaluator.cwd, pattern, span)?;
            let values = matches
                .into_iter()
                .map(|bytes| {
                    PathValue::new(bytes)
                        .map(LoweredValue::Path)
                        .map_err(|error| error.with_span(span))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(LoweredValue::List(values))
        }
        ExprView::FsTempDir { span } => {
            assert!(values.next().is_none(), "temporary directory has no operands");
            indexed_frame_apply_module_call(evaluator, RuntimeOp::FsTempDir, Vec::new(), span)
        }
        ExprView::PathReadText { span, .. } => {
            let path = match values.next().expect("path read operand") {
                LoweredValue::Path(path) => path,
                _ => return Err(RuntimeError::new("type-error", "read_text expected Path").with_span(span)),
            };
            assert!(values.next().is_none(), "path read operand count mismatch");
            indexed_frame_apply_module_call(
                evaluator,
                RuntimeOp::FsReadText,
                vec![Some(LoweredValue::Path(path))],
                span,
            )
        }
        ExprView::PathReadBytes { span, .. } => {
            let path = match values.next().expect("path read operand") {
                LoweredValue::Path(path) => path,
                _ => {
                    return Err(RuntimeError::new("type-error", "read_bytes expected Path").with_span(span));
                }
            };
            assert!(values.next().is_none(), "path read operand count mismatch");
            indexed_frame_apply_module_call(
                evaluator,
                RuntimeOp::FsRead,
                vec![Some(LoweredValue::Path(path))],
                span,
            )
        }
        ExprView::PathExists { span, .. }
        | ExprView::PathExecutable { span, .. }
        | ExprView::PathDu { span, .. }
        | ExprView::PathMetadata { span, .. }
        | ExprView::PathReadlink { span, .. }
        | ExprView::PathResolve { span, .. } => {
            let path = values.next().expect("path query operand");
            assert!(values.next().is_none(), "path query operand count mismatch");
            let operation = match tag {
                FullTag::ExprPathExists => "exists",
                FullTag::ExprPathExecutable => "executable",
                FullTag::ExprPathDu => "du",
                FullTag::ExprPathMetadata => "metadata",
                FullTag::ExprPathReadlink => "readlink",
                FullTag::ExprPathResolve => "resolve",
                _ => unreachable!(),
            };
            let path = lowered_path_arg(path, operation, span)?;
            let op = match tag {
                FullTag::ExprPathExists => RuntimeOp::FsExists,
                FullTag::ExprPathExecutable => RuntimeOp::FsExecutable,
                FullTag::ExprPathMetadata => RuntimeOp::FsMetadata,
                FullTag::ExprPathDu => RuntimeOp::FsDu,
                FullTag::ExprPathReadlink => RuntimeOp::FsReadlink,
                FullTag::ExprPathResolve => RuntimeOp::PathResolve,
                _ => unreachable!(),
            };
            indexed_frame_apply_module_call(evaluator, op, vec![Some(LoweredValue::Path(path))], span)
        }
        ExprView::Abort { .. } | ExprView::Fail { .. } | ExprView::Error(_) => {
            unreachable!("error and abort values are applied before generic operands")
        }
        _ => unreachable!("frame apply tag has a matching typed view"),
    }
}

impl Evaluator {

    fn cover_expression_selection(&self, execution: &FullExecution<'_>, instruction: u32, selected: u32, span: Span) -> Result<(), RuntimeError> {
        let Some(coverage) = &self.coverage else { return Ok(()); };
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), span)?;
        match ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? {
            ExprView::IfExpr { branches, else_value, span: source_span } => {
                for (ordinal, branch) in branches.enumerate() {
                    let (_, value) = branch.map_err(|error| indexed_error(error, span))?;
                    crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfArm(ordinal)), u64::from(value.raw() == selected));
                }
                crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::IfElse), u64::from(else_value.raw() == selected));
            }
            ExprView::MatchExpr { arms, span: source_span, .. } => {
                for (ordinal, arm) in arms.enumerate() {
                    let (_, _, value) = arm.map_err(|error| indexed_error(error, span))?;
                    crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchArm(ordinal)), u64::from(value.raw() == selected));
                }
            }
            ExprView::StrMatchExpr { arms, fallback, span: source_span, .. } | ExprView::TagMatchExpr { arms, fallback, span: source_span, .. } => {
                for arm in arms {
                    let (key, value) = arm.map_err(|error| indexed_error(error, span))?;
                    crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchKey(std::borrow::Cow::Borrowed(key))), u64::from(value.raw() == selected));
                }
                if let Some(value) = fallback {
                    crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(CoverageOutcome::MatchFallback), u64::from(value.raw() == selected));
                }
            }
            _ => unreachable!("selection coverage requires a selection expression"),
        }
        Ok(())
    }

    pub(super) fn eval_indexed_expr(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        self.eval_indexed_callback_expr(execution, None, instruction, slots, call_span)
    }

    pub(super) fn eval_indexed_callback_expr(
        &mut self,
        execution: &FullExecution<'_>,
        applications: Option<&crate::runtime::eval::indexed::full::PreparedInvocationBindings>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let in_place = !self.force_frames && execution.is_in_place(instruction);
        let publish = !in_place || self.indexed_root_publication_pending();
        if publish {
            self.sync_indexed_root_slots(slots, call_span)?;
        }
        let result = if in_place {
            self.eval_indexed_expr_inner(execution, instruction, slots, call_span)
        } else {
            self.eval_indexed_expr_with_frames(execution, applications, instruction, slots, call_span)
        };
        let publication = if publish {
            self.sync_indexed_root_slots(slots, call_span)
        } else {
            Ok(())
        };
        let flow = result?;
        publication?;
        let mut flow = if execution.program().has_scheme_callable_values() {
            match flow {
                ControlFlow::Continue(value) => ControlFlow::Continue(retain_indexed_scheme_callable(self, execution, instruction, value, call_span)?),
                ControlFlow::Break(value) => ControlFlow::Break(value),
            }
        } else {
            flow
        };
        self.register_returned_lowered_streams(&mut flow, call_span)?;
        Ok(flow)
    }

    #[cfg(feature = "native-lex")]
    pub(in crate::runtime::eval) fn eval_native_module_call(
        &mut self,
        op: RuntimeOp,
        values: Vec<Option<LoweredValue>>,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        match self.eval_indexed_module_call_values(op, super::NativeArgumentValues::new(values), span, None)? {
            ControlFlow::Continue(value) => Ok(value),
            ControlFlow::Break(_) => Err(RuntimeError::new("native-module-call", "a module call broke control flow").with_span(span)),
        }
    }

    fn eval_indexed_module_call_values(
        &mut self,
        op: RuntimeOp,
        values: super::NativeArgumentValues,
        span: Span,
        call_plan: Option<&crate::runtime::eval::call_plan::ModuleCallPlan>,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let mut result = if op == RuntimeOp::ProcessKill && matches!(values.len(), 1 | 2) {
            let (value, queued_self_hook) = self.observe_indexed_module_call(op, span, |evaluator| {
                evaluator.eval_lowered_process_kill_values(values, span)
            })?;
            if queued_self_hook {
                // A signal sent to this script's armed hook was recorded
                // synchronously. Finish observing the send, then service it
                // before a later operand can fail in the same expression.
                self.service_pending_signal(span)?;
                self.shutdown_abort(span)?;
            }
            ControlFlow::Continue(value)
        } else {
            let cli_descriptor = call_plan.and_then(ModuleCallPlan::cli_descriptor);
            self.observe_indexed_module_call(op, span, |evaluator| {
                evaluator.eval_lowered_module_call_values(op, values, span, cli_descriptor)
            })?
        };
        self.register_returned_lowered_streams(&mut result, span)?;
        Ok(result)
    }

    fn observe_indexed_module_call<T>(
        &mut self,
        op: RuntimeOp,
        span: Span,
        invoke: impl FnOnce(&mut Self) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        if self.profile.is_some() && !self.trace_enabled && op != RuntimeOp::ModuleLoad {
            self.profile_enter(crate::runtime::eval::SiteKind::NativeOperation(op), None, Some(span));
            let result = invoke(self);
            self.profile_exit();
            return result;
        }
        if !self.trace_enabled {
            return invoke(self);
        }
        let trace_name = crate::modules::signature::api_spec()
            .op_trace_name(op)
            .map(str::to_string);
        let rooted = trace_name
            .as_deref()
            .is_some_and(|name| name.starts_with("FsRoot.") || name.starts_with("SqliteDb."));
        self.trace_enter(
            if rooted {
                TraceKind::MethodCall
            } else {
                TraceKind::ModuleCall
            },
            Some(span),
            trace_name.as_deref(),
            TracePayload::None,
        );
        let result = invoke(self);
        self.trace_exit(
            if rooted {
                TraceKind::MethodResult
            } else {
                TraceKind::ModuleResult
            },
            Some(span),
            trace_name.as_deref(),
            TracePayload::None,
        );
        result
    }

    fn eval_indexed_value_operation(
        &mut self,
        execution: &FullExecution<'_>,
        view: ExprView<'_>,
        slots: &mut [LoweredValue],
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        macro_rules! operand {
            ($id:expr, $span:expr) => {
                match self.eval_indexed_expr(execution, $id.raw(), slots, $span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                }
            };
        }
        let value = match view {
            ExprView::Slice { base, start, end, span } => {
                let base = operand!(base, span);
                let start = match start { Some(id) => Some(operand!(id, span)), None => None };
                let end = match end { Some(id) => Some(operand!(id, span)), None => None };
                lowered_slice_value(base, start, end, span)?
            }
            ExprView::StrByteLen { receiver, span } => {
                LoweredValue::Int(lowered_str_byte_len_value(&operand!(receiver, span), span)?)
            }
            ExprView::StrByteAt { receiver, index, span } => {
                indexed_str_byte_at_value(operand!(receiver, span), operand!(index, span), span)?
            }
            ExprView::StrPredicate { receiver, needle, predicate, span } => {
                let receiver = operand!(receiver, span);
                let needle = operand!(needle, span);
                LoweredValue::Bool(lowered_str_predicate_value(&receiver, predicate, &needle, span)?)
            }
            ExprView::Method { receiver, name, args, span } => {
                let receiver = operand!(receiver, span);
                let mut values = MethodArgs::with_capacity(args.len());
                for arg in args {
                    let arg = arg.map_err(|error| indexed_error(error, span))?;
                    values.push(operand!(arg, span));
                }
                return self.eval_indexed_method_dispatch(receiver, name, values, span);
            }
            _ => unreachable!("verified value operation has a matching borrowed view"),
        };
        Ok(ControlFlow::Continue(value))
    }

    /// Whether `needle` is an item of the list literal `list`, found without
    /// building the list. None unless every item is a constant, which reading
    /// or skipping cannot affect.
    fn constant_list_contains(
        execution: &FullExecution<'_>,
        list: u32,
        slots: &mut [LoweredValue],
        needle: &LoweredValue,
        span: Span,
    ) -> Result<Option<bool>, RuntimeError> {
        let (tag, payload) = indexed_value(execution.instruction_id(list), span)?;
        if tag != FullTag::ExprList {
            return Ok(None);
        }
        let ExprView::List(items) = ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, span))? else {
            unreachable!("list literal tag has a typed list view")
        };
        let mut atoms = smallvec::SmallVec::<[_; 16]>::new();
        for item in items {
            let (tag, payload) = indexed_value(
                execution.instruction_id(item.map_err(|error| indexed_error(error, span))?.raw()),
                span,
            )?;
            if !tag.is_eager_atom() || tag == FullTag::ExprParam {
                return Ok(None);
            }
            atoms.push((tag, payload));
        }
        for (tag, payload) in atoms {
            let item = indexed_eager_atom_value(execution, tag, payload, slots, span)?;
            if crate::runtime::eval::lowered_values_semantically_equal(&item, needle) {
                return Ok(Some(true));
            }
        }
        Ok(Some(false))
    }

    /// An in-place block, which is one statement giving its value.
    fn eval_indexed_single_value_block(
        &mut self,
        execution: &FullExecution<'_>,
        tag: FullTag,
        payload: FullPayload<'_>,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let ExprView::ValueBlock { body, span } = ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))? else {
            unreachable!("value block tag has a typed block view")
        };
        if self.coverage.is_some()
            && let Some(statement) = body.clone().next().transpose().map_err(|error| indexed_error(error, span))?
            && let Some(statement_span) = execution.statement_span(statement.raw())
        {
            self.coverage_hit(execution.sources(), statement_span, None);
        }
        let value = operands::single_value_block_tail(execution, body, span)?
            .ok_or_else(|| RuntimeError::new("indexed-ir", "in-place block does not give one value").with_span(span))?;
        self.eval_indexed_expr(execution, value, slots, span)
    }

    fn eval_indexed_expr_inner(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        if !execution.is_in_place(instruction) {
            return Err(RuntimeError::new(
                "indexed-ir",
                "unmarked instruction entered the in-place evaluator",
            )
            .with_span(call_span));
        }
        let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
        if let Some(sink) = &self.route_witness_sink
            && let Some(route) = recursive_route(tag, true)
        {
            sink.record(tag, route, RouteWitnessMode::Normal);
        }
        if is_typed_int_tag(tag) {
            return self
                .eval_indexed_typed_int(execution, instruction, slots, call_span)
                .map(|flow| flow.map_continue(LoweredValue::Int));
        }
        if is_typed_bool_tag(tag) {
            return self
                .eval_indexed_typed_bool(execution, instruction, slots, call_span)
                .map(|flow| flow.map_continue(LoweredValue::Bool));
        }
        if tag == FullTag::ExprValueBlock {
            return self.eval_indexed_single_value_block(execution, tag, payload, slots, call_span);
        }
        if matches!(tag, FullTag::ExprIf | FullTag::ExprMatch) {
            let view = ExprView::decode(execution, tag, payload)
                .map_err(|error| indexed_error(error, call_span))?;
            return match view {
                ExprView::IfExpr {
                    branches,
                    else_value,
                    span,
                } => {
                    for branch in branches {
                        let (condition, value) =
                            branch.map_err(|error| indexed_error(error, span))?;
                        match self.eval_indexed_bool(execution, condition.raw(), slots, span)? {
                            ControlFlow::Continue(true) => {
                                if self.coverage.is_some() { self.cover_expression_selection(execution, instruction, value.raw(), span)?; }
                                return self.eval_indexed_expr(
                                    execution,
                                    value.raw(),
                                    slots,
                                    span,
                                );
                            }
                            ControlFlow::Continue(false) => {}
                            ControlFlow::Break(value) => {
                                return Ok(ControlFlow::Break(value));
                            }
                        }
                    }
                    if self.coverage.is_some() { self.cover_expression_selection(execution, instruction, else_value.raw(), span)?; }
                    self.eval_indexed_expr(execution, else_value.raw(), slots, span)
                }
                ExprView::MatchExpr { value, arms, span } => {
                    let value = match self.eval_indexed_expr(execution, value.raw(), slots, span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    if matches!(value, LoweredValue::ResultErr(_)) {
                        self.pending_traceback = None;
                    }
                    for arm in arms {
                        let (pattern, guard, body) =
                            arm.map_err(|error| indexed_error(error, span))?;
                        if !Self::indexed_pattern_matches(
                            execution,
                            pattern.raw(),
                            &value,
                            slots,
                            span,
                        )? {
                            continue;
                        }
                        if let Some(guard) = guard {
                            match self.eval_indexed_expr(
                                execution,
                                guard.raw(),
                                slots,
                                span,
                            )? {
                                ControlFlow::Continue(LoweredValue::Bool(true)) => {}
                                ControlFlow::Continue(_) => continue,
                                ControlFlow::Break(value) => {
                                    return Ok(ControlFlow::Break(value));
                                }
                            }
                        }
                        if self.coverage.is_some() { self.cover_expression_selection(execution, instruction, body.raw(), span)?; }
                        return self.eval_indexed_expr(execution, body.raw(), slots, span);
                    }
                    Err(lowered_match_no_arm(span))
                }
                _ => unreachable!("selection tag has a matching typed view"),
            };
        }
        if tag.is_eager_atom() {
            return Ok(ControlFlow::Continue(indexed_eager_atom_value(
                execution,
                tag,
                payload,
                slots,
                call_span,
            )?));
        }
        let unsupported = || {
            RuntimeError::new(
                "indexed-ir",
                format!("direct indexed evaluator does not support {tag:?}"),
            )
            .with_span(call_span)
        };
        let Some(view_kind) = tag.expr_view_kind() else {
            return Err(unsupported());
        };
        let result = match view_kind {
            ExprViewKind::Binary => {
                let ExprView::Binary { op, left, right, span } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("binary tag has a binary view")
                };
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let left_span = execution.statement_span(left.raw());
                    let right_span = execution.statement_span(right.raw());
                    if let Some(coverage) = &self.coverage {
                        for source_span in [left_span, right_span].into_iter().flatten() {
                            for outcome in [crate::runtime::eval::CoverageOutcome::Bool(false), crate::runtime::eval::CoverageOutcome::Bool(true)] {
                                crate::runtime::eval::coverage_count(coverage, execution.sources(), source_span, Some(outcome), 0);
                            }
                        }
                    }
                    let left = match self.eval_indexed_expr(execution, left.raw(), slots, span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    let decided = lowered_condition_bool(left, span)?;
                    if self.coverage.is_some() && let Some(source_span) = left_span {
                        self.coverage_decision(execution.sources(), source_span, "bool", decided);
                    }
                    if (op == BinaryOp::And && !decided) || (op == BinaryOp::Or && decided) {
                        return Ok(ControlFlow::Continue(LoweredValue::Bool(decided)));
                    }
                    let right = match self.eval_indexed_expr(execution, right.raw(), slots, span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    let value = lowered_condition_bool(right, span)?;
                    if self.coverage.is_some() && let Some(source_span) = right_span {
                        self.coverage_decision(execution.sources(), source_span, "bool", value);
                    }
                    return Ok(ControlFlow::Continue(LoweredValue::Bool(value)));
                }
                let left = match self.eval_indexed_expr(execution, left.raw(), slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                if matches!(op, BinaryOp::In | BinaryOp::NotIn)
                    && let Some(found) = Self::constant_list_contains(execution, right.raw(), slots, &left, span)?
                {
                    return Ok(ControlFlow::Continue(LoweredValue::Bool(found == (op == BinaryOp::In))));
                }
                let right = match self.eval_indexed_expr(execution, right.raw(), slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(lowered_binary_value(op, left, right, span)?)
            }
            ExprViewKind::ResultFallback => {
                let ExprView::ResultFallback { left, right } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("result-fallback tag has a result-fallback view")
                };
                return match self.eval_indexed_expr(execution, left.raw(), slots, call_span)? {
                    ControlFlow::Continue(value) => match lowered_fallback_value(value) {
                        Some(value) => Ok(ControlFlow::Continue(value)),
                        None => {
                            // Taking the fallback handles the left side's
                            // `Err`: its traceback describes nothing the
                            // fallback produces, even an equal error.
                            self.pending_traceback = None;
                            self.eval_indexed_expr(execution, right.raw(), slots, call_span)
                        }
                    },
                    ControlFlow::Break(value) => Ok(ControlFlow::Break(value)),
                };
            }
            ExprViewKind::FmtString | ExprViewKind::PathFmtString => {
                let (parts, mut fmt) =
                    decode_fmt(execution, tag, payload, call_span)?;
                for part in parts {
                    match part.map_err(|error| indexed_error(error, call_span))? {
                        FmtPartView::Text(text) => fmt.push_text(text.as_ref()),
                        FmtPartView::Expr(expr, span, spec) => {
                            match self.eval_indexed_expr(execution, expr.raw(), slots, span)? {
                                ControlFlow::Continue(value) => {
                                    fmt.push_value(&value, span, spec.as_ref())?
                                }
                                ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                            }
                        }
                    }
                }
                ControlFlow::Continue(fmt.finish()?)
            }
            ExprViewKind::MapLiteral => {
                let mut map = BTreeMap::new();
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                let ExprView::MapLiteral(entries) = view else {
                    unreachable!("map literal tag has a typed map view")
                };
                for entry in entries {
                    let (key, value, span) =
                        entry.map_err(|error| indexed_error(error, call_span))?;
                    let key = if let Some(key) = key {
                        let key = match self.eval_indexed_expr(execution, key.raw(), slots, span)? {
                            ControlFlow::Continue(value) => value,
                            ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                        };
                        Some(lowered_map_literal_key(&key, span)?)
                    } else {
                        None
                    };
                    let value = match self.eval_indexed_expr(execution, value.raw(), slots, span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    append_lowered_map_literal(&mut map, key, value, span)?;
                }
                ControlFlow::Continue(LoweredValue::Map(Arc::new(map)))
            }
            ExprViewKind::RecordUpdate => {
                let (base, mut updates, span) =
                    decode_record_updates(execution, tag, payload, call_span)?;
                let base = match self.eval_indexed_expr(execution, base, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                let mut replacements = Vec::with_capacity(updates.len());
                for update in updates.by_ref() {
                    let (path, value, field_span) =
                        update.map_err(|error| indexed_error(error, span))?;
                    let path = path
                        .map(|name| name.map_err(|error| indexed_error(error, field_span)))
                        .collect::<Result<Vec<_>, _>>()?;
                    let value = match self.eval_indexed_expr(execution, value.raw(), slots, field_span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    replacements.push((path, value, field_span));
                }
                ControlFlow::Continue(lowered_record_update_batch(base, replacements, span)?)
            }
            ExprViewKind::Record => {
                let handover = take_spread_handover(execution, instruction);
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                let ExprView::Record(entries) = view else {
                    unreachable!("record literal tag has a typed record view")
                };
                let mut peek = entries.clone();
                let leading_spread = match peek.next() {
                    Some(Ok(RecordEntryView::Spread(_))) => peek.all(|entry| matches!(entry, Ok(RecordEntryView::Field(_, _)))),
                    _ => false,
                };
                if leading_spread {
                    let mut entries = entries;
                    let first = entries.next().transpose().map_err(|error| indexed_error(error, call_span))?.expect("spread entry");
                    let RecordEntryView::Spread(base_expr) = first else { unreachable!("checked leading spread") };
                    let base = match self.eval_indexed_expr(execution, base_expr.raw(), slots, call_span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    if !spread_record_supported(&base) { return Err(spread_record_error(&base, call_span)); }
                    let mut overrides = crate::runtime::eval::RecordFieldBuffer::new();
                    for entry in entries {
                        let RecordEntryView::Field(name, value) = entry.map_err(|error| indexed_error(error, call_span))? else {
                            unreachable!("checked spread overrides are fields")
                        };
                        let value = match self.eval_indexed_expr(execution, value.raw(), slots, call_span)? {
                            ControlFlow::Continue(value) => value,
                            ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                        };
                        put_record_override(&mut overrides, name, value);
                    }
                    return Ok(ControlFlow::Continue(finish_leading_spread(
                        base,
                        overrides,
                        Some(call_span),
                        handover.and_then(|slot| slots.get_mut(slot)),
                    )?));
                }
                let mut record = crate::runtime::eval::RecordFieldBuffer::new();
                if entries.len() > crate::runtime::eval::RECORD_FIELD_BUFFER_INLINE {
                    record.reserve_exact(entries.len());
                }
                let mut remaining = entries.len();
                for entry in entries {
                    remaining = remaining.saturating_sub(1);
                    let entry = entry.map_err(|error| indexed_error(error, call_span))?;
                    let instruction = match &entry {
                        RecordEntryView::Field(_, value) | RecordEntryView::Spread(value) => {
                            value.raw()
                        }
                    };
                    match self.eval_indexed_expr(
                        execution,
                        instruction,
                        slots,
                        call_span,
                    )? {
                        ControlFlow::Continue(value) => {
                            append_indexed_record_entry(entry, &mut record, value, remaining, call_span)?
                        }
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    }
                }
                ControlFlow::Continue(finish_record_field_buffer(record))
            }
            ExprViewKind::Tag => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                let ExprView::Tag { type_name, name, fields, wire } = view else {
                    unreachable!("tag expression has a typed tag view")
                };
                let mut values = crate::runtime::eval::LoweredTagFields::with_capacity(fields.len());
                for field in fields {
                    let field = field.map_err(|error| indexed_error(error, call_span))?;
                    match self.eval_indexed_expr(execution, field.raw(), slots, call_span)? {
                        ControlFlow::Continue(value) => values.push(value),
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    }
                }
                if values.is_empty() {
                    ControlFlow::Continue(indexed_unit_tag_value(type_name, wire, name))
                } else {
                    ControlFlow::Continue(indexed_tag_value(type_name, wire.cloned(), shared_tag_name(name), values))
                }
            }
            ExprViewKind::List => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                let ExprView::List(items) = view else {
                    unreachable!("list literal tag has a typed list view")
                };
                let count = items.len();
                let mut result = if count < super::super::lowered_run::LOWERED_SHARED_LIST_THRESHOLD {
                    super::super::lowered_run::LoweredListBuilder::for_items(count)
                } else {
                    super::super::lowered_run::LoweredListBuilder::with_capacity(count)
                };
                for item in items {
                    let expr = item.map_err(|error| indexed_error(error, call_span))?;
                    let span = call_span;
                    match self.eval_indexed_expr(execution, expr.raw(), slots, span)? {
                        ControlFlow::Continue(value) => {
                            result.append_held(value, false, span)?
                        }
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    }
                }
                ControlFlow::Continue(result.finish())
            }
            ExprViewKind::ListBuild => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                let ExprView::ListBuild(items) = view else {
                    unreachable!("list build tag has a typed list build view")
                };
                let mut result = super::super::lowered_run::LoweredListBuilder::new();
                for item in items {
                    let (splice, expr, span) =
                        item.map_err(|error| indexed_error(error, call_span))?;
                    match self.eval_indexed_expr(execution, expr.raw(), slots, span)? {
                        ControlFlow::Continue(value) => {
                            result.append_held(value, splice, span)?
                        }
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    }
                }
                ControlFlow::Continue(result.finish())
            }
            ExprViewKind::Field => {
                let ExprView::Field { base, name, span } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("field tag has a field view")
                };
                let base = base.raw();
                if let Some(base) = Self::indexed_field_chain_ref(execution, base, slots, span)?
                    && let Some(value) = values::indexed_record_field_value(execution, base, name)
                {
                    return Ok(ControlFlow::Continue(value));
                }
                let base = match self.eval_indexed_expr(execution, base, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(self.indexed_field_value(execution, base, name, span)?)
            }
            ExprViewKind::Index => {
                let ExprView::Index { base, index, span, .. } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("index tag has an index view")
                };
                let base = base.raw();
                let super::super::IndexOperand::Ordinary(index) = index else {
                    return Err(RuntimeError::new("indexed-ir", "a literal generic index requires invocation-bound scheduling").with_span(span));
                };
                let index = index.raw();
                if let Some(value) = indexed_slot_index_value(execution, base, index, slots, span)? {
                    return Ok(ControlFlow::Continue(value));
                }
                let base = match self.eval_indexed_expr(execution, base, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                let index = match self.eval_indexed_expr(execution, index, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(lowered_index_value(base, index, span)?)
            }
            ExprViewKind::Slice | ExprViewKind::StrByteLen
            | ExprViewKind::StrByteAt | ExprViewKind::StrPredicate | ExprViewKind::Method => {
                let view = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                return self.eval_indexed_value_operation(execution, view, slots);
            }
            ExprViewKind::IndexFromEnd => {
                let ExprView::IndexFromEnd {
                    base,
                    distance,
                    span,
                } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("index-from-end tag has an index-from-end view")
                };
                let base = base.raw();
                let base = match self.eval_indexed_expr(execution, base, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(lowered_index_from_end_value(base, distance.get(), span)?)
            }
            ExprViewKind::CheckedValue => {
                let ExprView::CheckedValue { value, check, span } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("checked-value tag has a checked-value view")
                };
                let integer_fields = if let ValueCheckView::Ground(ref ground) = check
                    && ground.schema.is_none()
                    && execution.program().scheme_callable_site(instruction).is_none()
                {
                    ground.ty.integer_record_fields().map_err(|error| indexed_error(error, call_span))?
                } else {
                    None
                };
                if let Some(fields) = integer_fields {
                    let value = match self.eval_indexed_expr(execution, value.raw(), slots, span)? {
                        ControlFlow::Continue(value) => value,
                        ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                    };
                    if integer_record_matches(fields, &value) {
                        return Ok(ControlFlow::Continue(value));
                    }
                    return match finish_checked_value(self, execution, crate::runtime::eval::indexed::full::PreparedInvocationBindings::none(), instruction, &check, value, span)? {
                        CheckedValueOutcome::Value(value) => Ok(ControlFlow::Continue(value)),
                        CheckedValueOutcome::Propagate(value) => match self.indexed_question_value(value, span)? {
                            Ok(value) => Ok(ControlFlow::Continue(value)),
                            Err(value) => Ok(self.preserve_lexical_expression_flow(StmtFlow::Propagate(value))),
                        },
                    };
                }
                let value = value.raw();
                match self.eval_indexed_expr(execution, value, slots, span)? {
                    ControlFlow::Continue(value) => {
                        match finish_checked_value(self, execution, crate::runtime::eval::indexed::full::PreparedInvocationBindings::none(), instruction, &check, value, span)? {
                            CheckedValueOutcome::Value(value) => ControlFlow::Continue(value),
                            CheckedValueOutcome::Propagate(value) => match self.indexed_question_value(value, span)? {
                                Ok(value) => ControlFlow::Continue(value),
                                Err(value) => return Ok(self.preserve_lexical_expression_flow(StmtFlow::Propagate(value))),
                            },
                        }
                    }
                    ControlFlow::Break(value) => ControlFlow::Break(value),
                }
            }
            ExprViewKind::CodecSchema => {
                let ExprView::CodecSchema { op, format, input, check, span } = ExprView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))? else { unreachable!() };
                let check = indexed_type_check(check, call_span)?;
                let format = match self.eval_indexed_expr(execution, format.raw(), slots, span)? { ControlFlow::Continue(value) => value, ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)) };
                let input = match self.eval_indexed_expr(execution, input.raw(), slots, span)? { ControlFlow::Continue(value) => value, ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)) };
                ControlFlow::Continue(self.eval_lowered_codec_schema(op, format, input, &check, span)?)
            }
            ExprViewKind::Require => {
                let ExprView::Require { value, check, span, .. } =
                    ExprView::decode(execution, tag, payload)
                        .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("require tag has a require view")
                };
                let check = indexed_type_check(check, call_span)?;
                let value = value.raw();
                let value = match self.eval_indexed_expr(execution, value, slots, span)? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(super::super::require::require_value(
                    self, value, &check, span,
                ))
            }
            ExprViewKind::Ok => {
                let ExprView::Ok(value) = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("ok tag has an ok view")
                };
                let value = match self.eval_indexed_expr(
                    execution,
                    value.raw(),
                    slots,
                    call_span,
                )? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(lowered_result_ok(value))
            }
            ExprViewKind::ProcCallResult => {
                let ExprView::ProcCallResult(value) = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("proc-call-result tag has a proc-call-result view")
                };
                let value = match self.eval_indexed_expr(
                    execution,
                    value.raw(),
                    slots,
                    call_span,
                )? {
                    ControlFlow::Continue(value) => value,
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                ControlFlow::Continue(proc_call_result(value))
            }
            ExprViewKind::Err => {
                let ExprView::Err { value, cause } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("err tag has an err view")
                };
                let value = match self.eval_indexed_expr(
                    execution,
                    value.raw(),
                    slots,
                    call_span,
                )? {
                    ControlFlow::Continue(value) => value.into_value(),
                    ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                };
                let cause = match cause.map(|cause| cause.raw()) {
                    Some(cause) => {
                        match self.eval_indexed_expr(execution, cause, slots, call_span)? {
                            ControlFlow::Continue(value) => Some(value),
                            ControlFlow::Break(value) => return Ok(ControlFlow::Break(value)),
                        }
                    }
                    None => None,
                };
                ControlFlow::Continue(lowered_err_with_cause(value, cause, call_span)?)
            }
            ExprViewKind::Try => {
                let ExprView::Try { value, span } = ExprView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?
                else {
                    unreachable!("try tag has a try view")
                };
                // The propagation's own place: a traceback that starts here
                // names it, not the call that is running.
                // The `?` reuses only a traceback that its operand records.
                self.pending_traceback = None;
                return match self.eval_indexed_expr(execution, value.raw(), slots, call_span)? {
                    ControlFlow::Break(value) => Ok(ControlFlow::Break(value)),
                    ControlFlow::Continue(value) => {
                        if self.coverage.is_some() { self.coverage_try(execution.sources(), span, &value); }
                        match self.indexed_question_value(value, span)? {
                            Ok(value) => Ok(ControlFlow::Continue(value)),
                            // Statement consumers must distinguish propagation from lexical return.
                            Err(value) => {
                                Ok(self.preserve_lexical_expression_flow(StmtFlow::Propagate(value)))
                            }
                        }
                    },
                };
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
            ExprViewKind::IfExpr |
            ExprViewKind::PatternIf |
            ExprViewKind::MatchExpr |
            ExprViewKind::StrMatchExpr |
            ExprViewKind::TagMatchExpr |
            ExprViewKind::Range |
            ExprViewKind::Glob |
            ExprViewKind::EmptyMap |
            ExprViewKind::TargetVariant |
            ExprViewKind::ListComp |
            ExprViewKind::MapComp |
            ExprViewKind::ListPipeline |
            ExprViewKind::RunCapture |
            ExprViewKind::RunPipeline |
            ExprViewKind::SpawnRun |
            ExprViewKind::SpawnCommand |
            ExprViewKind::Wait |
            ExprViewKind::Capture |
            ExprViewKind::ValueBlock |
            ExprViewKind::ErrorContext |
            ExprViewKind::ContextScope |
            ExprViewKind::Loop |
            ExprViewKind::Retry |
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
            ExprViewKind::ModuleCall |
            ExprViewKind::ProcessCommandArgv |
            ExprViewKind::Abort |
            ExprViewKind::Fail |
            ExprViewKind::Error |
            ExprViewKind::Call |
            ExprViewKind::DirectPureCall |
            ExprViewKind::ExternalCall |
            ExprViewKind::DynamicCall |
            ExprViewKind::SelfCall |
            ExprViewKind::TypedCall => return Err(unsupported()),
        };
        Ok(result)
    }

}

fn is_typed_int_tag(tag: FullTag) -> bool {
    matches!(
        tag,
        FullTag::IntInt
            | FullTag::IntSlot
            | FullTag::IntBinary
            | FullTag::IntStrByteLenSlot
            | FullTag::IntStrCountLinesSlot
            | FullTag::IntStrByteAtSlot
            | FullTag::IntFieldSlot
            | FullTag::IntListIndexSlot
    )
}

fn is_typed_bool_tag(tag: FullTag) -> bool {
    matches!(
        tag,
        FullTag::BoolBool
            | FullTag::BoolSlot
            | FullTag::BoolNot
            | FullTag::BoolAnd
            | FullTag::BoolOr
            | FullTag::BoolIntCompare
            | FullTag::BoolStrPredicateSlot
            | FullTag::BoolContainsSlot
            | FullTag::BoolStrContainsSlot
            | FullTag::BoolTrimEmptySlot
            | FullTag::BoolTrimStrPredicateSlot
            | FullTag::BoolLiteralCompareSlot
    )
}

enum ResolvedAssignStep {
    Field(Name),
    Map(MapKey),
    List(i64),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::eval::route_witness::{RouteWitnessRoute, frame_route};
    use crate::sema::check::Checker;
    use crate::source::SourceMap;
    use crate::syntax::parser::Parser;

    #[test]
    fn integer_record_fast_check_matches_storage_validation() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            let first = Name::intern("first");
            let second = Name::intern("second");
            let fields = [first, second];
            let ty = Type::Record(BTreeMap::from([(first, Type::Int), (second, Type::Int)]).into());
            let values = [
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(second, LoweredValue::Int(2)), (first, LoweredValue::Int(1))])),
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(first, LoweredValue::Int(1))])),
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(first, LoweredValue::Bool(true)), (second, LoweredValue::Int(2))])),
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(first, LoweredValue::Bool(true)), (first, LoweredValue::Int(1)), (second, LoweredValue::Int(2))])),
                LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![(first, LoweredValue::Int(1)), (second, LoweredValue::Int(2)), (Name::intern("third"), LoweredValue::Int(3))])),
                LoweredValue::Int(1),
            ];
            for value in values {
                assert_eq!(integer_record_matches(&fields, &value), value_matches_static_type(ValueView::Lowered(&value), &ty));
            }
        });
    }

    #[test]
    fn frame_apply_dispatch_tags_have_matching_schema_routes() {
        use crate::runtime::eval::indexed::full::schema::{INSTRUCTION_TAGS, InstructionKind};

        for tag in INSTRUCTION_TAGS.iter().copied().filter(|tag| {
            tag.kind() == InstructionKind::Expr && !tag.is_eager_atom()
        }) {
            if indexed_frame_apply_tag(tag) {
                assert_eq!(
                    tag.frame_strategy(),
                    FrameStrategy::FrameApply,
                    "{}",
                    tag.name(),
                );
                assert_eq!(
                    frame_route(tag, false),
                    Some(RouteWitnessRoute::ExplicitFrameApply),
                    "{}",
                    tag.name(),
                );
                assert_eq!(
                    frame_route(tag, true),
                    Some(RouteWitnessRoute::GenericOperandApply),
                    "{}",
                    tag.name(),
                );
            }
        }
    }

    #[test]
    fn parametric_records_keep_concrete_schemas_across_calls() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"type Box[T] = {value: T, items: List[T] = []}
type Count = Box[Int]
type Values[T] = List[T]
pure retain(value: Box[Int]) -> Box[Int] { value }
pure sum(values: Values[Int]) -> Int { values[0] + values[1] }
let value = retain(Count(value: 7))
print ${value.value + value.items.len()}
print ${sum([3, 4])}
let raw: Record = {value: 9, items: [1]}
let checked = raw.require(Count)?
print ${checked.value + checked.items[0]}
"#;
            let output = run_program(source);
            assert_eq!(output.0, 0);
            assert_eq!(output.1, b"7\n7\n10\n");
            assert!(output.2.is_empty());
        });
    }

    #[test]
    fn inferred_record_constructors_keep_concrete_facts_after_frontend_drop() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"type Inner[T] = {value: T?}
type Outer[T] = {inner: Inner[T], anchor: T, items: List[T] = []}
type Marker[T] = {name: Str}
const prepared = Outer(inner: Inner(value: null), anchor: 7)
var value = Outer(inner: Inner(value: null), anchor: 9)
let retained = value
value.anchor = 12
let marker: Marker[Int] = Marker(name: "context")
print ${prepared.anchor + prepared.items.len()}
print ${retained.anchor + value.anchor}
print $marker.name
"#;
            let output = run_program(source);
            assert_eq!(output.0, 0);
            assert_eq!(output.1, b"7\n21\ncontext\n");
            assert!(output.2.is_empty());
        });
    }

    #[test]
    fn assignment_path_copies_only_shared_ancestors() {
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let list =
            || LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]));
        let mut root = LoweredValue::Map(Arc::new(BTreeMap::from([
            (MapKey::from("selected"), list()),
            (MapKey::from("untouched"), list()),
        ])));
        let backing = |root: &LoweredValue| {
            let LoweredValue::Map(map) = root else {
                unreachable!()
            };
            let LoweredValue::SharedList(selected) = &map[&MapKey::from("selected")] else {
                unreachable!()
            };
            let LoweredValue::SharedList(untouched) = &map[&MapKey::from("untouched")] else {
                unreachable!()
            };
            (
                Arc::as_ptr(map),
                Arc::as_ptr(selected),
                Arc::as_ptr(untouched),
            )
        };
        let path = [
            ResolvedAssignStep::Map("selected".into()),
            ResolvedAssignStep::List(1),
        ];
        let original = backing(&root);
        apply_indexed_path_assignment(
            &mut root,
            &path,
            AssignOp::Set,
            LoweredValue::Int(9),
            false,
            None,
            span,
        )
        .unwrap();
        assert_eq!(backing(&root), original);
        let alias = root.clone();
        apply_indexed_path_assignment(
            &mut root,
            &path,
            AssignOp::Set,
            LoweredValue::Int(10),
            false,
            None,
            span,
        )
        .unwrap();
        let changed = backing(&root);
        assert_ne!(changed.0, original.0);
        assert_ne!(changed.1, original.1);
        assert_eq!(changed.2, original.2);
        assert_eq!(backing(&alias), original);
        let invalid = [
            ResolvedAssignStep::Map("selected".into()),
            ResolvedAssignStep::List(99),
        ];
        assert!(
            apply_indexed_path_assignment(
                &mut root,
                &invalid,
                AssignOp::Set,
                LoweredValue::Int(0),
                false,
                None,
                span
            )
            .is_err()
        );
        assert_eq!(backing(&root), changed);
    }

    #[test]
    fn assignment_path_reuses_unique_storage_and_preserves_aliases() {
        let span = Span::new(crate::source::SourceId::new(0), 0, 0);
        let path = [ResolvedAssignStep::List(1)];
        let mut owned = LoweredValue::List(vec![LoweredValue::Int(1), LoweredValue::Int(2)]);
        let LoweredValue::List(list) = &owned else {
            unreachable!()
        };
        let backing = list.as_ptr();
        apply_indexed_path_assignment(
            &mut owned,
            &path,
            AssignOp::Set,
            LoweredValue::Int(9),
            false,
            None,
            span,
        )
        .unwrap();
        let LoweredValue::List(list) = &owned else {
            unreachable!()
        };
        assert_eq!(list.as_ptr(), backing);
        let mut shared =
            LoweredValue::SharedList(Arc::new(vec![LoweredValue::Int(1), LoweredValue::Int(2)]));
        let LoweredValue::SharedList(list) = &shared else {
            unreachable!()
        };
        let backing = Arc::as_ptr(list);
        apply_indexed_path_assignment(
            &mut shared,
            &path,
            AssignOp::Set,
            LoweredValue::Int(9),
            false,
            None,
            span,
        )
        .unwrap();
        let LoweredValue::SharedList(list) = &shared else {
            unreachable!()
        };
        assert_eq!(Arc::as_ptr(list), backing);
        let alias = shared.clone();
        apply_indexed_path_assignment(
            &mut shared,
            &path,
            AssignOp::Add,
            LoweredValue::Int(1),
            false,
            None,
            span,
        )
        .unwrap();
        assert_eq!(
            alias,
            LoweredValue::List(vec![LoweredValue::Int(1), LoweredValue::Int(9)])
        );
        assert_eq!(
            shared,
            LoweredValue::List(vec![LoweredValue::Int(1), LoweredValue::Int(10)])
        );
        let LoweredValue::SharedList(list) = &shared else {
            unreachable!()
        };
        let backing = Arc::as_ptr(list);
        assert!(
            apply_indexed_path_assignment(
                &mut shared,
                &path,
                AssignOp::Div,
                LoweredValue::Int(0),
                false,
                None,
                span
            )
            .is_err()
        );
        let LoweredValue::SharedList(list) = &shared else {
            unreachable!()
        };
        assert_eq!(Arc::as_ptr(list), backing);
        assert_eq!(list[1], LoweredValue::Int(10));
    }

    #[test]
    fn direct_indexed_function_executes_without_decoding_its_body() {
        crate::runtime::eval::run_eval(
            direct_indexed_function_executes_without_decoding_its_body_inner,
        );
    }

    fn direct_indexed_function_executes_without_decoding_its_body_inner() {
        let source = r#"
pure double(value: Int) -> Int {
  return value * 2
}

pure countdown(n: Int) -> Int {
  if n <= 0 {
    return 0
  }
  return 1 + countdown(n - 1)
}

pure direct_limit(n: Int) -> Int {
  let base: Int = 2
  if n > base {
    return double(n)
  }
  return base
}

pure pipeline(values: List[Int]) -> List[Int] {
  return values
    |> where . > 1
    |> map . * 2
    |> sort
}
"#;
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("direct-indexed.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        assert!(
            evaluator
                .prepare_compact_indexed_only(&parsed.arena, source_id)
                .is_some()
        );
        let (direct_limit, countdown, pipeline) = parsed.arena.symbol_owner().with_current(|| {
            (
                Name::intern("direct_limit"),
                Name::intern("countdown"),
                Name::intern("pipeline"),
            )
        });

        let result = evaluator
            .call_indexed_direct(
                LoweredFunctionKey::Name(direct_limit),
                CallableKind::Pure,
                &[Value::Int(4)],
                Span::new(source_id, 0, 0),
            )
            .expect("function uses only direct indexed opcodes")
            .unwrap();

        assert_eq!(result, Value::Int(8));
        let recursive = evaluator
            .call_indexed_direct(
                LoweredFunctionKey::Name(countdown),
                CallableKind::Pure,
                &[Value::Int(4)],
                Span::new(source_id, 0, 0),
            )
            .expect("self-recursive function uses only direct indexed opcodes")
            .unwrap();
        assert_eq!(recursive, Value::Int(4));
        let piped = evaluator
            .call_indexed_direct(
                LoweredFunctionKey::Name(pipeline),
                CallableKind::Pure,
                &[Value::List(vec![
                    Value::Int(3),
                    Value::Int(1),
                    Value::Int(2),
                ])],
                Span::new(source_id, 0, 0),
            )
            .expect("collection pipeline uses only direct indexed opcodes")
            .unwrap();
        assert_eq!(piped, Value::List(vec![Value::Int(4), Value::Int(6)]));
    }
    /// One program covering calls, captures, Results, recursion, and streams,
    /// with top-level statements that read script bindings a proc writes back.
    #[test]
    fn calls_and_top_level_statements_share_script_bindings() {
        crate::runtime::eval::run_eval(calls_and_top_level_statements_share_script_bindings_inner);
    }

    fn calls_and_top_level_statements_share_script_bindings_inner() {
        let source = r#"
    let factor: Int = 3
    var total: Int = 0

    pure nested(a: Int, b: Int) -> Int {
      return (a + b) * (a - b) + factor
    }

    pure with_defaults(a: Int, b: Int = 7, ...rest: List[Int]) -> Int {
      var sum = a + b
      for value in rest {
        sum = sum + value
      }
      return sum
    }

    pure is_even(n: Int) -> Bool {
      if n == 0 {
        return true
      }
      return is_odd(n - 1)
    }

    pure is_odd(n: Int) -> Bool {
      if n == 0 {
        return false
      }
      return is_even(n - 1)
    }

    pure scaled(text: Str) -> Result[Int] {
      let value = text.parse_int()?
      return Ok(value * factor)
    }

    proc add_to_total(value: Int) -> Int {
      total = total + value
      return total
    }

    stream rows(limit: Int) -> Stream[Int] {
      var index = 0
      while index < limit {
        yield index * factor
        index = index + 1
      }
    }

    for row in rows(3) {
      print f"row {row}"
    }
    print f"{nested(-5, 2)} {with_defaults(1)} {with_defaults(1, 7, 4, 5)}"
    print f"{is_even(7)} {is_odd(7)} {is_even(8)}"
    print f"{scaled("41")?}"
    print f"{add_to_total(5)} {add_to_total(6)} {total}"
    match scaled("nope") {
      Ok(value) => print f"ok {value}"
      Err(error) => print f"rejected {error.message}"
    }
    let values: List[Int] = [1, 2, 3, 4]
    print f"{values |> where . > 1 |> map . * factor |> sum}"
    if total > 0 {
      let seen = add_to_total(1) + total
      print f"{seen} {total}"
    }
    "#;
        let output = run_program(source);
        assert_eq!(output.0, 0);
        assert_eq!(
            output.1.as_slice(),
            concat!(
                "row 0\nrow 3\nrow 6\n",
                "24 8 17\n",
                "false true true\n",
                "123\n",
                "5 11 11\n",
                "rejected invalid integer `nope`\n",
                "27\n",
                "24 12\n",
            )
            .as_bytes()
        );
        assert!(output.2.is_empty());
    }

    #[test]
    fn spread_updates_unique_records_in_place_and_copies_shared_ones() {
        use crate::mem_track::{begin_stage, enable_tracking, end_stage};

        crate::symbol::SymbolOwner::new().with_current(|| {
            let a = Name::intern("a");
            let b = Name::intern("b");
            let c = Name::intern("c");
            let base = || LoweredValue::RecordVec(crate::runtime::eval::record_fields_from_vec(vec![
                (a, LoweredValue::Int(1)),
                (c, LoweredValue::Int(3)),
            ]));
            let override_field = || {
                let mut fields = crate::runtime::eval::RecordFieldBuffer::new();
                fields.push((a, LoweredValue::Int(9)));
                fields
            };
            enable_tracking();
            // Name ordering loads dynamic spellings into a thread-local cache
            // on first use; warm it before measuring the spread itself.
            assert!(a < c);

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let pointer = fields.as_ptr();
            begin_stage();
            let value = finish_spread_record(fields, override_field(), None);
            let traffic = end_stage();
            assert!(traffic.tracking_active, "the test allocator tracks requests");
            assert_eq!(traffic.alloc_count, 0, "a unique record spread allocates nothing: {traffic:?}");
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert!(std::ptr::eq(result.as_ptr(), pointer), "a unique record is updated in place");
            assert_eq!(result[0], (a, LoweredValue::Int(9)));
            assert_eq!(result[1], (c, LoweredValue::Int(3)));

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let snapshot = Arc::clone(&fields);
            begin_stage();
            let value = finish_spread_record(fields, override_field(), None);
            let traffic = end_stage();
            assert_eq!(traffic.alloc_count, 1, "a shared record spread copies into one block");
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert_ne!(result.as_ptr(), snapshot.as_ptr());
            assert_eq!(snapshot[0], (a, LoweredValue::Int(1)));
            assert_eq!(result[0], (a, LoweredValue::Int(9)));
            assert_eq!(snapshot[1], (c, LoweredValue::Int(3)));
            assert_eq!(result[1], (c, LoweredValue::Int(3)));

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let pointer = fields.as_ptr();
            let mut slot = LoweredValue::RecordVec(Arc::clone(&fields));
            begin_stage();
            let value = finish_spread_record(fields, override_field(), Some(&mut slot));
            let traffic = end_stage();
            assert_eq!(traffic.alloc_count, 0, "a handed-over record spread allocates nothing");
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert!(std::ptr::eq(result.as_ptr(), pointer), "the handed-over record is updated in place");
            assert_eq!(result[0], (a, LoweredValue::Int(9)));
            let LoweredValue::RecordVec(held) = &slot else { panic!("the slot holds the spread record") };
            assert!(Arc::ptr_eq(held, &result), "the slot holds the updated record");

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let snapshot = Arc::clone(&fields);
            let mut slot = LoweredValue::RecordVec(Arc::clone(&fields));
            begin_stage();
            let value = finish_spread_record(fields, override_field(), Some(&mut slot));
            let traffic = end_stage();
            assert_eq!(traffic.alloc_count, 1, "a still-shared handed-over base is copied once");
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert_eq!(snapshot[0], (a, LoweredValue::Int(1)));
            assert_eq!(result[0], (a, LoweredValue::Int(9)));
            assert!(matches!(&slot, LoweredValue::RecordVec(fields) if Arc::ptr_eq(fields, &snapshot)), "an unhanded slot keeps its record");

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let mut added = crate::runtime::eval::RecordFieldBuffer::new();
            added.push((b, LoweredValue::Int(2)));
            let value = finish_spread_record(fields, added, None);
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert_eq!(result.iter().map(|(name, _)| *name).collect::<Vec<_>>(), vec![a, b, c]);
            assert_eq!(result[1], (b, LoweredValue::Int(2)));

            let LoweredValue::RecordVec(fields) = base() else { unreachable!() };
            let pointer = fields.as_ptr();
            begin_stage();
            let value = finish_spread_record(fields, crate::runtime::eval::RecordFieldBuffer::new(), None);
            let traffic = end_stage();
            assert_eq!(traffic.alloc_count, 0, "a spread with no overrides allocates nothing");
            let LoweredValue::RecordVec(result) = value else { panic!("spread stays a record") };
            assert!(std::ptr::eq(result.as_ptr(), pointer));
        });
    }

    #[test]
    fn record_spread_slot_reuse_keeps_aliases() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"
type Ctx = {a: Int, b: Int}
type Cur = {ctx: Ctx, n: Int}
proc rebuild(seed: Int) -> Str {
  var cur = Cur(ctx: Ctx(a: seed, b: 2), n: 0)
  let aliases = [cur]
  for i in range(4) {
    cur = {...cur, ctx: {...cur.ctx, a: cur.ctx.a + 1}, n: i + 1}
  }
  let copy = {...cur, n: 99}
  let held = cur
  cur = {...cur, n: 100}
  f"{aliases[0].n} {aliases[0].ctx.a} {copy.n} {held.n} {cur.n} {cur.ctx.a}"
}
print rebuild(1)
"#;
            let (status, stdout, stderr) = run_program(source);
            assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
            assert_eq!(stdout.as_slice(), b"0 1 99 4 100 5\n");
            assert!(stderr.is_empty());
        });
    }

    #[test]
    fn record_spread_views_maps_and_tags_keep_value_semantics() {
        crate::runtime::eval::run_eval(|| {
            let source = r#"
type Span = {start: Int, end: Int}
type Ctx = {depth: Int, tags: List[Str], span: Span}
enum Node { Name(Str), Pair(Str, Int), Leaf }
var base = Ctx(depth: 1, tags: ["a"], span: Span(start: 0, end: 1))
let snapshot = base
let spread = {...base, depth: 2, span: Span(start: 3, end: 4)}
let merged = {depth: 9, ...base, tags: ["m"]}
base.tags += ["b"]
print ${snapshot.depth} ${snapshot.span.start} ${snapshot.tags.len()}
print ${base.tags.len()} ${spread.depth} ${spread.span.start} ${spread.tags.len()} ${spread.tags[0]}
print ${merged.depth} ${merged.span.start} ${merged.tags.len()} ${merged.tags[0]}
var held = Ctx(depth: 0, tags: [], span: Span(start: 0, end: 0))
let tags_snapshot = held.tags
held.tags += ["z"]
print ${tags_snapshot.len()} ${held.tags.len()}
let name = Name("hello")
let pair = Pair("xy", 7)
let leaf = Leaf
match name {
  Name(text) => print ${text} ${text.byte_len()}
  Pair(text, number) => print ${text} ${number}
  Leaf => print "leaf"
}
match pair {
  Name(text) => print ${text}
  Pair(text, number) => print ${text} ${number}
  Leaf => print "leaf"
}
match leaf {
  Name(text) => print ${text}
  Pair(text, number) => print ${text} ${number}
  Leaf => print "leaf"
}
let letters = "abcdef"
let view = letters.byte_slice(2, 3)
let padded = "  " + letters + "  "
let trimmed = padded.trim()
let sliced = "  a b  ".byte_slice(2, 3)
print ${view} ${view.byte_len()} ${view == "cde"} ${trimmed} ${trimmed == "abcdef"}
print ${sliced == "a b"} ${sliced.byte_len()}
let m: Map[Int] = {a: 1, b: 2}
let rebuilt = {key: value + 10 for {key, value} in m}
var mutable = m
mutable["c"] = 3
print ${rebuilt.get("a") ?? -1} ${rebuilt.get("b") ?? -1} ${rebuilt.len()} ${m.len()} ${mutable.len()}
"#;
            let (status, stdout, stderr) = run_program(source);
            assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
            assert_eq!(
                stdout.as_slice(),
                concat!(
                    "1 0 1\n",
                    "2 2 3 1 a\n",
                    "1 0 1 m\n",
                    "0 1\n",
                    "hello 5\n",
                    "xy 7\n",
                    "leaf\n",
                    "cde 3 true abcdef true\n",
                    "true 3\n",
                    "11 12 2 2 3\n",
                )
                .as_bytes()
            );
            assert!(stderr.is_empty());
        });
    }

    fn run_program(source: &str) -> (u8, Vec<u8>, Vec<u8>) {
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("call-routes.xsh", source);
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        let mut evaluator = Evaluator::new_with_sources(Vec::new(), sources);
        let plan = evaluator
            .prepare_compact_indexed_only(&parsed.arena, source_id)
            .expect("the call-route program prepares");
        let output = match evaluator.eval_installed_compact_indexed_only(plan) {
            Ok(output) => output,
            // The error arm hands the evaluator back, which has no `Debug`.
            Err(_) => panic!("the call-route program installs and runs"),
        };
        (output.status, output.stdout, output.stderr)
    }
}
