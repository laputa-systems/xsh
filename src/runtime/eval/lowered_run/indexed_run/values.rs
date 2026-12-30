use crate::runtime::eval::CoverageOutcome;
use super::{
    Arc, AssertionFailure, BTreeMap, BinaryOp, ControlFlow, Evaluator,
    FullExecution, FullTag, LoweredValue, MethodArgs, Name, RuntimeError, Span, StmtFlow,
    TraceKind, TracePayload, Value, bytes_contains, checked_int_binary, indexed_error,
    indexed_value,
    lowered_contains_value,
    lowered_path_method_value, lowered_record_field, lowered_record_field_value, lowered_record_vec_or_stats,     lowered_result_err_value, lowered_status_segment_record,
    lowered_str_byte_at_value, lowered_str_byte_len_value, lowered_str_count_lines_value,
    lowered_str_predicate_text, lowered_str_value, lowered_trim_is_empty_value,
    lowered_trim_str_predicate_value, lowered_value_from_runtime_any,
};
use crate::runtime::eval::indexed::full::in_place::{ImmediateNode, NO_NODE};
use crate::runtime::eval::lowered_ops::published_map;
use crate::runtime::eval::indexed::full::schema::{BoolView, IntView};
use smallvec::SmallVec;

#[inline]
fn indexed_text_field<'a>(
    execution: &FullExecution<'_>, entries: &'a BTreeMap<Arc<str>, LoweredValue>, name: Name,
) -> Option<&'a LoweredValue> {
    match execution.field_spelling(name) {
        Some(text) => entries.get(text),
        None => entries.get(name.as_str().as_str()),
    }
}

pub(super) fn indexed_record_field<'a>(
    execution: &FullExecution<'_>, value: &'a LoweredValue, name: Name,
) -> Option<&'a LoweredValue> {
    match value {
        LoweredValue::Record(entries) | LoweredValue::Module(entries) => {
            indexed_text_field(execution, entries, name)
        }
        _ => lowered_record_field(value, name),
    }
}

pub(super) fn indexed_record_field_value(
    execution: &FullExecution<'_>, value: &LoweredValue, name: Name,
) -> Option<LoweredValue> {
    match value {
        LoweredValue::Record(entries) | LoweredValue::Module(entries) => {
            indexed_text_field(execution, entries, name).cloned()
        }
        LoweredValue::RecordVec(_) => lowered_record_field(value, name).cloned(),
        _ => lowered_record_field_value(value, name),
    }
}

// Diagnostics retain only bounded scalar text; reporting never traverses or
// materializes containers and never reevaluates an operand.
pub(super) fn assertion_operand_text(value: &LoweredValue, span: Span) -> String {
    match value {
        LoweredValue::Str(value) => bounded_assertion_text(value, 160),
        LoweredValue::StrView(value) => bounded_assertion_text(value.as_str(), 160),
        LoweredValue::Path(value) => {
            let bytes = &value.bytes[..value.bytes.len().min(640)];
            let mut text = bounded_assertion_text(&String::from_utf8_lossy(bytes), 160);
            if bytes.len() < value.bytes.len() && !text.ends_with('…') {
                text.push('…');
            }
            text
        }
        LoweredValue::Error(value) => match value.as_ref() {
            Value::Error(error) => bounded_assertion_text(&error.message, 160),
            _ => "<Error>".into(),
        },
        LoweredValue::Int(_)
        | LoweredValue::Float(_)
        | LoweredValue::Duration(_)
        | LoweredValue::Bool(_)
        | LoweredValue::Status(_) => {
            let mut text = String::new();
            if super::super::push_lowered_display(&mut text, value, span).is_err() {
                return format!("<{}>", value.type_name());
            }
            bounded_assertion_text(&text, 160)
        }
        _ => format!("<{}>", value.type_name()),
    }
}

pub(super) fn bounded_assertion_text(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let mut output: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        output.push('…');
    }
    output
}

pub(super) fn comparison_failure_text(
    op: BinaryOp,
    left: &LoweredValue,
    right: &LoweredValue,
    span: Span,
) -> String {
    let (left_text, right_text) = if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
        use crate::runtime::eval::lowered_ops::lowered_assertion_value_detail;
        (
            bounded_assertion_text(&lowered_assertion_value_detail(left), 160),
            bounded_assertion_text(&lowered_assertion_value_detail(right), 160),
        )
    } else {
        (
            assertion_operand_text(left, span),
            assertion_operand_text(right, span),
        )
    };
    let operator = match op {
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::In => "in",
        BinaryOp::NotIn => "not in",
        _ => unreachable!(),
    };
    let label = if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
        "comparison"
    } else if matches!(op, BinaryOp::In | BinaryOp::NotIn) {
        "membership comparison"
    } else {
        "ordering comparison"
    };
    format!("{label} failed: {left_text} {operator} {right_text}")
}

// The one formatter for bare Bool statements and `assert`: the expression,
// then the optional message, then the reached operands of the failure.
pub(super) fn assertion_failure_message(
    expression: Option<&str>,
    operands: Option<(&LoweredValue, &LoweredValue)>,
    reached: Option<&str>,
    context: Option<&str>,
) -> String {
    let mut message = "assertion failed".to_string();
    if let Some(expression) = expression {
        message.push_str(": ");
        message.extend(expression.chars().take(512));
    }
    if let Some(context) = context {
        message.push_str(": ");
        message.push_str(context);
    } else if operands.is_none() && reached.is_none() {
        message.push_str(": evaluated to false");
    }
    if let Some(reached) = reached {
        message.push('\n');
        message.push_str(reached);
    }
    if let Some((left, right)) = operands {
        use crate::runtime::eval::lowered_ops::lowered_assertion_value_detail;
        message.push_str(&format!(
            "\nleft: {}\nright: {}",
            lowered_assertion_value_detail(left),
            lowered_assertion_value_detail(right)
        ));
        if let (Some(left), Some(right)) = (lowered_str_value(left), lowered_str_value(right))
            && left != right
            && left.len() <= 4096
            && right.len() <= 4096
            && (left.contains('\n') || right.contains('\n'))
        {
            message.push_str("\ndiff:\n");
            message.push_str(&diffy::create_patch(left, right).to_string());
        }
    }
    message
}

pub(super) fn assertion_comparison_op(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge
            | BinaryOp::In
            | BinaryOp::NotIn
    )
}

// Only checked language failures cross a local Result boundary. Runtime faults
// and abort signals retain their original escape behavior.
pub(super) fn capture_checked_error(mut error: RuntimeError) -> Result<LoweredValue, RuntimeError> {
    if error.abort.is_some() || !error.propagated {
        return Err(error);
    }
    error.propagated = false;
    error.enclosing_result = false;
    let value = if let Some(mut original) = error.propagated_run_error.take() {
        original.contexts = error.contexts.clone();
        original.cause = error.cause.clone();
        Value::RunError(original)
    } else {
        Value::Error(Box::new(error))
    };
    Ok(LoweredValue::ResultErr(Box::new(value)))
}

/// A condition's truth: a Bool, or whether a Status succeeded.
pub(super) fn lowered_condition_bool(value: LoweredValue, span: Span) -> Result<bool, RuntimeError> {
    match value {
        LoweredValue::Bool(value) => Ok(value),
        LoweredValue::Status(status) => Ok(status.success),
        _ => {
            Err(RuntimeError::new("type-error", "lowered expression expected Bool").with_span(span))
        }
    }
}

/// The operand of `??` when it supplies the value, or `None` when the fallback
/// must be evaluated.
pub(super) fn lowered_fallback_value(value: LoweredValue) -> Option<LoweredValue> {
    match value {
        LoweredValue::ResultOk(value) => Some(*value),
        LoweredValue::ResultErr(_) | LoweredValue::Null => None,
        value => Some(value),
    }
}

/// `Err(error, cause: ..)` once its operands are evaluated.
pub(super) fn lowered_err_with_cause(
    error: Value,
    cause: Option<LoweredValue>,
    span: Span,
) -> Result<LoweredValue, RuntimeError> {
    let error = match cause {
        Some(cause) => error
            .with_error_cause(cause.into_value())
            .map_err(|error| error.with_span(span))?,
        None => error,
    };
    Ok(LoweredValue::ResultErr(Box::new(error)))
}


pub(super) fn finish_record_field_buffer(mut fields: crate::runtime::eval::RecordFieldBuffer) -> LoweredValue {
    fields.sort_unstable_by_key(|(name, _)| *name);
    lowered_record_vec_or_stats(crate::runtime::eval::record_fields_from_iter(fields.into_iter()))
}

pub(super) fn lowered_comp_iterable(value: LoweredValue, span: Span) -> Result<LoweredValue, RuntimeError> {
    match value {
        LoweredValue::ResultOk(value) => lowered_comp_iterable(*value, span),
        LoweredValue::ResultErr(error) => Err(super::super::runtime_error_from_value(*error, span)),
        value => Ok(published_map(value.materialize_list())),
    }
}

// Defaults retain their private omission marker until the actual callee binds
// its slots. Callable aliases therefore keep lowered values across dispatch.
/// The value of `Proc.call`: the `Result` the proc returned, or `Ok` of
/// anything else it returned. The test reads the value because a dynamic
/// handle's proc is not known where the call is checked.
pub(super) fn proc_call_result(value: LoweredValue) -> LoweredValue {
    match value {
        LoweredValue::ResultOk(_) | LoweredValue::ResultErr(_) => value,
        value => LoweredValue::ResultOk(Box::new(value)),
    }
}

impl Evaluator {
    /// `?` on an evaluated operand: its success value, or the propagation its
    /// error becomes.
    pub(super) fn indexed_question_value(
        &mut self,
        value: LoweredValue,
        span: Span,
    ) -> Result<Result<LoweredValue, LoweredValue>, RuntimeError> {
        match value {
            LoweredValue::ResultOk(value) => Ok(Ok(*value)),
            error @ LoweredValue::ResultErr(_) => {
                Ok(Err(self.lowered_question_propagation_value(error, span)?))
            }
            _ => {
                Err(RuntimeError::new("type-error", "lowered `?` expected Result").with_span(span))
            }
        }
    }

    fn eval_indexed_registered_method_value(
        &mut self,
        plan: &crate::sema::schemes::RegisteredCallPlan,
        receiver: LoweredValue,
        values: MethodArgs,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        if super::work_list::is_queue_method(&receiver, &plan.name, values.len()) {
            return self.eval_lowered_queue_method(receiver, &plan.name, values, span);
        }
        match receiver {
            LoweredValue::Stream(stream) if plan.receiver == Some(crate::modules::MethodReceiver::Stream) && &*plan.name == "collect" && values.is_empty() => {
                self.eval_indexed_stream_collect(*stream, span)
            }
            LoweredValue::Regex(regex) => self.eval_regex_method(&regex, &plan.name, &values, span),
            receiver => super::super::super::lowered_ops::lowered_registered_method_value(plan, receiver, values, span),
        }
    }

    fn eval_indexed_stream_collect(
        &mut self,
        stream: crate::runtime::value::StreamValue,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let items = self.collect_stream_values(stream, span)?;
        super::super::lowered_runtime_value(Value::List(items), span)
    }

    pub(super) fn eval_indexed_registered_method_dispatch(
        &mut self,
        plan: &crate::sema::schemes::RegisteredCallPlan,
        receiver: LoweredValue,
        values: MethodArgs,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        if plan.receiver == Some(crate::modules::MethodReceiver::ProcessHandle) {
            return self.eval_indexed_method_dispatch(receiver, &plan.name, values, span);
        }
        if self.profile.is_some() && !self.trace_enabled {
            let kind = crate::runtime::eval::SiteKind::named_method(&plan.name);
            self.profile_enter(kind, None, Some(span));
            let result = self.eval_indexed_registered_method_value(plan, receiver, values, span);
            self.profile_exit();
            let mut result = ControlFlow::Continue(result?);
            self.register_returned_lowered_streams(&mut result, span)?;
            return Ok(result);
        }
        let value = if self.trace_enabled {
            use crate::modules::MethodReceiver;
            let domain = match plan.receiver.expect("verified registered method has a receiver") {
                MethodReceiver::NonEmpty => MethodReceiver::List,
                MethodReceiver::RelPath => MethodReceiver::Path,
                domain => domain,
            };
            let trace_name = format!("{}.{}", xsh_registry::signature::receiver_name(domain), plan.name);
            self.trace_enter(TraceKind::MethodCall, Some(span), Some(&trace_name), TracePayload::None);
            let result = self.eval_indexed_registered_method_value(plan, receiver, values, span);
            self.trace_exit(TraceKind::MethodResult, Some(span), Some(&trace_name), TracePayload::None);
            result?
        } else {
            self.eval_indexed_registered_method_value(plan, receiver, values, span)?
        };
        let mut result = ControlFlow::Continue(value);
        self.register_returned_lowered_streams(&mut result, span)?;
        Ok(result)
    }

    pub(super) fn eval_indexed_registered_method_identity_dispatch(
        &mut self,
        method: xsh_registry::signature::RegisteredMethodId,
        receiver: LoweredValue,
        values: MethodArgs,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let (domain, name, signature) = crate::modules::api_spec().registered_method(method)
            .ok_or_else(|| RuntimeError::new("invalid-method", "verified method identity is not registered").with_span(span))?;
        if super::work_list::is_queue_method(&receiver, name, values.len()) {
            return self.eval_lowered_queue_method(receiver, name, values, span).map(ControlFlow::Continue);
        }
        if !signature.sig.pure
            && matches!(domain, crate::modules::MethodReceiver::Path | crate::modules::MethodReceiver::RelPath | crate::modules::MethodReceiver::FsRoot | crate::modules::MethodReceiver::FsFile | crate::modules::MethodReceiver::SharedMap | crate::modules::MethodReceiver::SqliteDb
                | crate::modules::MethodReceiver::TcpListener | crate::modules::MethodReceiver::TcpConnection | crate::modules::MethodReceiver::UdpSocket | crate::modules::MethodReceiver::HttpStream| crate::modules::MethodReceiver::Http2Connection)
        {
            if values.len() > signature.sig.params.len()
                || signature.sig.params[values.len()..].iter().any(|parameter| !parameter.defaulted)
            {
                return Err(RuntimeError::new("invalid-method", "verified filesystem method identity has an invalid operation layout").with_span(span));
            }
            let mut arguments = Vec::with_capacity(values.len() + 1);
            arguments.push(Some(receiver));
            arguments.extend(values.into_iter().map(Some));
            return self.eval_indexed_module_call_values(
                signature.sig.op,
                super::super::NativeArgumentValues::new(arguments),
                span,
                None,
            );
        }
        let evaluate = |evaluator: &mut Self, receiver, values: MethodArgs| match receiver {
            LoweredValue::Stream(stream)
                if domain == crate::modules::MethodReceiver::Stream
                    && name == "collect" && values.is_empty() =>
            {
                evaluator.eval_indexed_stream_collect(*stream, span)
            }
            LoweredValue::Regex(regex) => evaluator.eval_regex_method(&regex, name, &values, span),
            receiver => super::super::super::lowered_ops::lowered_registered_method_identity_value(method, receiver, values, span),
        };
        if self.profile.is_some() && !self.trace_enabled {
            self.profile_enter(crate::runtime::eval::SiteKind::RegisteredMethod(method), None, Some(span));
            let result = evaluate(self, receiver, values);
            self.profile_exit();
            let mut result = ControlFlow::Continue(result?);
            self.register_returned_lowered_streams(&mut result, span)?;
            return Ok(result);
        }
        let value = if self.trace_enabled {
            let trace_name = format!("{}.{}", xsh_registry::signature::receiver_name(domain), name);
            self.trace_enter(TraceKind::MethodCall, Some(span), Some(&trace_name), TracePayload::None);
            let result = evaluate(self, receiver, values);
            self.trace_exit(TraceKind::MethodResult, Some(span), Some(&trace_name), TracePayload::None);
            result?
        } else {
            evaluate(self, receiver, values)?
        };
        let mut result = ControlFlow::Continue(value);
        self.register_returned_lowered_streams(&mut result, span)?;
        Ok(result)
    }

    /// Observe the real captures call made by the fast pattern path without
    /// materializing the intermediate list just to dispatch it again.
    pub(super) fn observe_fast_regex_captures<T>(&mut self, span: Span, captures: impl FnOnce() -> T) -> T {
        if self.trace_enabled {
            self.trace_enter(TraceKind::MethodCall, Some(span), Some("Regex.captures"), TracePayload::None);
            let result = captures();
            self.trace_exit(TraceKind::MethodResult, Some(span), Some("Regex.captures"), TracePayload::None);
            result
        } else {
            self.profile_enter(crate::runtime::eval::SiteKind::named_method("captures"), None, Some(span));
            let result = captures();
            self.profile_exit();
            result
        }
    }

    /// Dispatches a method call, tracing it when a tool asked for events.
    pub(super) fn eval_indexed_method_dispatch(
        &mut self,
        receiver: LoweredValue,
        name: &str,
        values: MethodArgs,
        span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        if self.profile.is_some() && !self.trace_enabled {
            let kind = crate::runtime::eval::SiteKind::named_method(name);
            self.profile_enter(kind, None, Some(span));
            let result = self.eval_lowered_method_dispatch(receiver, name, values, &span);
            self.profile_exit();
            let mut result = result?;
            self.register_returned_lowered_streams(&mut result, span)?;
            return Ok(result);
        }
        if !self.trace_enabled {
            let mut result = self.eval_lowered_method_dispatch(receiver, name, values, &span)?;
            self.register_returned_lowered_streams(&mut result, span)?;
            return Ok(result);
        }
        let trace_name = format!("{}.{}", receiver.type_name(), name);
        self.trace_enter(
            TraceKind::MethodCall,
            Some(span),
            Some(&trace_name),
            TracePayload::None,
        );
        let result = self.eval_lowered_method_dispatch(receiver, name, values, &span);
        self.trace_exit(
            TraceKind::MethodResult,
            Some(span),
            Some(&trace_name),
            TracePayload::None,
        );
        let mut result = result?;
        self.register_returned_lowered_streams(&mut result, span)?;
        Ok(result)
    }

    pub(super) fn preserve_lexical_expression_flow<T>(
        &mut self,
        flow: StmtFlow,
    ) -> ControlFlow<LoweredValue, T> {
        let value = match &flow {
            StmtFlow::Value(value) | StmtFlow::Return(value) | StmtFlow::Propagate(value) => {
                value.clone()
            }
            StmtFlow::Break(value) => value.clone().unwrap_or(LoweredValue::Unit),
            StmtFlow::Continue | StmtFlow::None => LoweredValue::Unit,
        };
        self.pending_value_block_flow = Some(flow);
        ControlFlow::Break(value)
    }

    // Bare Bool statements and `assert` share this failure route: one message
    // formatter and ordinary checked-error propagation, so retry, try, and
    // the top-level traceback see identical failures from both forms.
    pub(super) fn indexed_assertion_failed(
        &mut self,
        failure: AssertionFailure,
        context: Option<&str>,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let (operands, reached) = match &failure {
            AssertionFailure::Operands(left, right) => (Some((left, right)), None),
            AssertionFailure::Reached(reached) => (None, Some(reached.as_str())),
            AssertionFailure::False => (None, None),
        };
        let message =
            assertion_failure_message(self.sources.span_text(span), operands, reached, context);
        let error = crate::runtime::eval::modules::assertion_error(message, Some(span));
        self.lowered_question_propagation_value(lowered_result_err_value(error), span)
    }

    pub(super) fn indexed_field_value(
        &mut self,
        execution: &FullExecution<'_>,
        base: LoweredValue,
        name: Name,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let found = match &base {
            LoweredValue::RecordVec(_) => Some(lowered_record_field(&base, name)),
            LoweredValue::Record(entries) | LoweredValue::Module(entries) => Some(indexed_text_field(execution, entries, name)),
            _ => None,
        };
        if let Some(found) = found {
            return found.cloned()
                .ok_or_else(|| RuntimeError::new("missing-field", name.to_string()).with_span(span));
        }
        if let Some(value) = self.indexed_borrowed_field_value(&base, name, span)? {
            return Ok(value);
        }
        let spelling = name.as_str();
        let name = spelling.as_str();
        match base {
            LoweredValue::Error(value) => {
                let errno = match value.as_ref() {
                    Value::Error(error) => error.errno(),
                    Value::RunError(error) => error.errno.map(i64::from),
                    _ => None,
                };
                let (kind, message) = value
                    .error_kind()
                    .zip(value.error_message())
                    .map(|(kind, message)| (kind.to_owned(), message.to_owned()))
                    .ok_or_else(|| {
                        RuntimeError::new("type-error", "field access expected Error")
                            .with_span(span)
                    })?;
                match name {
                    "kind" => Ok(LoweredValue::Str(kind.into())),
                    "message" => Ok(LoweredValue::Str(message.into())),
                    "errno" => Ok(errno.map_or(LoweredValue::Null, LoweredValue::Int)),
                    _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
                }
            }
            LoweredValue::Regex(regex) => match name {
                "pattern" => Ok(LoweredValue::Str(regex.pattern.clone().into())),
                _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
            },
            LoweredValue::Status(status) => match name {
                "ok" | "success" => Ok(LoweredValue::Bool(status.success)),
                "kind" => Ok(LoweredValue::Str(
                    format!("{:?}", status.kind).to_lowercase().into(),
                )),
                "segments" => Ok(LoweredValue::List(
                    status
                        .segments
                        .iter()
                        .map(lowered_status_segment_record)
                        .collect(),
                )),
                _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
            },
            LoweredValue::NetSocket(socket) => {
                socket.endpoint.field(name).ok_or_else(|| RuntimeError::new("missing-field", name).with_span(span))
            }
            LoweredValue::FsLock(lock) => match name {
                "path" => Ok(LoweredValue::Path(lock.path.clone())),
                "shared" => Ok(LoweredValue::Bool(lock.shared)),
                _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
            },
            LoweredValue::ProcessHandle(handle) => match name {
                "pid" => Ok(LoweredValue::Int(handle.pid)),
                "group_id" => Ok(handle.group_id.map_or(LoweredValue::Null, LoweredValue::Int)),
                "command" => Ok(LoweredValue::Str(handle.command.clone())),
                "argv" => Ok(LoweredValue::List(
                    handle.argv.iter().cloned().map(LoweredValue::Str).collect(),
                )),
                "detached" => Ok(LoweredValue::Bool(handle.detached)),
                _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
            },
            LoweredValue::Path(path) => lowered_path_method_value(path, name, MethodArgs::new(), span),
            _ => Err(RuntimeError::new("missing-field", name).with_span(span)),
        }
    }

    pub(super) fn indexed_borrowed_field_value(
        &mut self,
        base: &LoweredValue,
        name: Name,
        span: Span,
    ) -> Result<Option<LoweredValue>, RuntimeError> {
        match base {
            LoweredValue::Record(_)
            | LoweredValue::Module(_)
            | LoweredValue::RecordVec(_)
            | LoweredValue::Stats { .. }
            | LoweredValue::StatsBlob(_) => lowered_record_field_value(base, name)
                .map(Some)
                .ok_or_else(|| RuntimeError::new("missing-field", name.to_string()).with_span(span)),
            LoweredValue::FsEntry(entry) => {
                let value = entry
                    .field_value(name.as_str().as_str())
                    .ok_or_else(|| RuntimeError::new("missing-field", name.to_string()).with_span(span))?
                    .map_err(|error| error.with_span(span))?;
                lowered_value_from_runtime_any(&value)
                    .map(Some)
                    .ok_or_else(|| {
                        RuntimeError::new(
                            "type-error",
                            format!("fs entry field produced unsupported {}", value.type_name()),
                        )
                        .with_span(span)
                    })
            }
            _ => Ok(None),
        }
    }

    pub(super) fn eval_indexed_typed_int(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, i64>, RuntimeError> {
        match eval_indexed_typed_scalar(execution, instruction, slots, call_span, true, self.coverage.as_ref())? {
            TypedScalarValue::Int(value) => Ok(ControlFlow::Continue(value)),
            TypedScalarValue::Bool(_) => Err(RuntimeError::new(
                "indexed-ir",
                "typed integer evaluator produced Bool",
            )
            .with_span(call_span)),
        }
    }

    pub(super) fn eval_indexed_typed_bool(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, bool>, RuntimeError> {
        match eval_indexed_typed_scalar(execution, instruction, slots, call_span, false, self.coverage.as_ref())? {
            TypedScalarValue::Bool(value) => Ok(ControlFlow::Continue(value)),
            TypedScalarValue::Int(_) => Err(RuntimeError::new(
                "indexed-ir",
                "typed boolean evaluator produced Int",
            )
            .with_span(call_span)),
        }
    }

    pub(super) fn eval_indexed_bool(
        &mut self,
        execution: &FullExecution<'_>,
        instruction: u32,
        slots: &mut [LoweredValue],
        call_span: Span,
    ) -> Result<ControlFlow<LoweredValue, bool>, RuntimeError> {
        let (tag, _) = indexed_value(execution.instruction_id(instruction), call_span)?;
        if matches!(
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
        ) {
            return self.eval_indexed_typed_bool(execution, instruction, slots, call_span);
        }
        match self.eval_indexed_expr(execution, instruction, slots, call_span)? {
            ControlFlow::Break(value) => Ok(ControlFlow::Break(value)),
            ControlFlow::Continue(value) => {
                lowered_condition_bool(value, call_span).map(ControlFlow::Continue)
            }
        }
    }
}

enum TypedScalarValue {
    Int(i64),
    Bool(bool),
}

enum TypedScalarWork {
    Int(u32),
    /// An integer operand whose slot read reports at `span`.
    IntRight { instruction: u32, span: Span },
    Bool(u32),
    ApplyIntBinary { op: BinaryOp, span: Span },
    ApplyBoolNot,
    CoverageBoolOperand(Span),
    ApplyBoolBranch { op: FullTag, right: u32 },
    ApplyIntByteAt {
        slot: usize,
        default: Option<u32>,
        span: Span,
    },
    ApplyIntListIndex {
        slot: usize,
        span: Span,
    },
}

fn eval_indexed_typed_scalar(
    execution: &FullExecution<'_>,
    instruction: u32,
    slots: &mut [LoweredValue],
    call_span: Span,
    integer: bool,
    coverage: Option<&crate::runtime::eval::CoverageCounts>,
) -> Result<TypedScalarValue, RuntimeError> {
    if integer {
        return eval_typed_int_tree(execution, instruction, slots, call_span, coverage, TYPED_INT_TREE_DEPTH)
            .map(TypedScalarValue::Int);
    }
    eval_typed_scalar_work(execution, TypedScalarWork::Bool(instruction), slots, call_span, coverage)
}

const TYPED_INT_TREE_DEPTH: u8 = 48;

fn eval_typed_int_tree(
    execution: &FullExecution<'_>,
    instruction: u32,
    slots: &mut [LoweredValue],
    call_span: Span,
    coverage: Option<&crate::runtime::eval::CoverageCounts>,
    depth: u8,
) -> Result<i64, RuntimeError> {
    if depth == 0 {
        return match eval_typed_scalar_work(execution, TypedScalarWork::Int(instruction), slots, call_span, coverage)? {
            TypedScalarValue::Int(value) => Ok(value),
            TypedScalarValue::Bool(_) => Err(typed_scalar_stack_error("integer result", call_span)),
        };
    }
    let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
    match IntView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))? {
        IntView::Int(value) => Ok(value),
        IntView::Slot(slot) => typed_int_slot(slots, slot, call_span),
        IntView::Binary { op, left, right, span } => {
            let left = eval_typed_int_tree(execution, left.raw(), slots, call_span, coverage, depth - 1)?;
            let right = match eval_typed_int_tree(execution, right.raw(), slots, call_span, coverage, depth - 1) {
                Ok(right) => right,
                Err(error) => return Err(right_operand_failure(execution, right.raw(), error, span)),
            };
            checked_int_binary(op, left, right, span)
        }
        IntView::StrByteLenSlot { slot, span } => lowered_str_byte_len_value(&slots[slot], span),
        IntView::StrCountLinesSlot { slot, span } => lowered_str_count_lines_value(&slots[slot], span),
        IntView::FieldSlot { slot, field, span } => typed_int_field(execution, &slots[slot], field, span),
        IntView::StrByteAtSlot { slot, index, default, span } => {
            let index = eval_typed_int_tree(execution, index.raw(), slots, call_span, coverage, depth - 1)?;
            match (lowered_str_byte_at_value(&slots[slot], index, -1, span)?, default) {
                (-1, Some(default)) => eval_typed_int_tree(execution, default.raw(), slots, call_span, coverage, depth - 1),
                (value, _) => Ok(value),
            }
        }
        IntView::ListIndexSlot { slot, index, span } => {
            let index = eval_typed_int_tree(execution, index.raw(), slots, call_span, coverage, depth - 1)?;
            typed_int_list_index(slots, slot, index, span)
        }
    }
}

/// Evaluates a decoded operand as the in-place evaluator evaluates the
/// instructions it was decoded from, with the same errors at the same spans:
/// a typed tree's slot reads at `call_span` (a right integer slot read at its
/// operator), a binary expression's operands at its own span.
pub(super) fn eval_immediate_node(execution: &FullExecution<'_>, node: u32, slots: &mut [LoweredValue], call_span: Span) -> Result<LoweredValue, RuntimeError> {
    let nodes = execution.immediate_nodes();
    Ok(match &nodes[node as usize] {
        ImmediateNode::Int(_) | ImmediateNode::IntSlot { .. } | ImmediateNode::IntBinary { .. } | ImmediateNode::IntField { .. }
        | ImmediateNode::IntListIndex { .. } | ImmediateNode::IntByteAt { .. } | ImmediateNode::IntByteLen { .. } | ImmediateNode::IntCountLines { .. } => {
            LoweredValue::Int(eval_immediate_int(execution, nodes, node, slots, call_span)?)
        }
        ImmediateNode::Bool(_) | ImmediateNode::BoolSlot(_) | ImmediateNode::BoolNot(_) | ImmediateNode::IntCompare { .. }
        | ImmediateNode::StrPredicate { .. } | ImmediateNode::StrContains { .. } | ImmediateNode::TrimEmpty { .. } | ImmediateNode::TrimStrPredicate { .. } => {
            LoweredValue::Bool(eval_immediate_bool(execution, nodes, node, slots, call_span)?)
        }
        ImmediateNode::Str(text) => LoweredValue::Str(text.clone()),
        &ImmediateNode::Param(slot) => {
            let slot = &mut slots[slot as usize];
            super::lowered_freeze_large_slot_list(slot);
            slot.clone()
        }
        &ImmediateNode::Binary { op, left, right, span } => {
            let left = eval_immediate_node(execution, left, slots, span)?;
            let right = eval_immediate_node(execution, right, slots, span)?;
            super::lowered_binary_value(op, left, right, span)?
        }
        ImmediateNode::Tag { type_name, name, wire, fields } => {
            if fields.is_empty() {
                return Ok(super::indexed_unit_tag_value(*type_name, wire.as_ref(), name));
            }
            let mut values = crate::runtime::eval::LoweredTagFields::with_capacity(fields.len());
            for field in fields.iter() {
                values.push(eval_immediate_node(execution, *field, slots, call_span)?);
            }
            super::indexed_tag_value(*type_name, wire.clone(), name.clone(), values)
        }
    })
}

fn eval_immediate_int(execution: &FullExecution<'_>, nodes: &[ImmediateNode], node: u32, slots: &[LoweredValue], call_span: Span) -> Result<i64, RuntimeError> {
    match nodes[node as usize] {
        ImmediateNode::Int(value) => Ok(value),
        ImmediateNode::IntSlot { slot, span } => typed_int_slot(slots, slot as usize, span.unwrap_or(call_span)),
        ImmediateNode::IntBinary { op, left, right, span } => {
            let left = eval_immediate_int(execution, nodes, left, slots, call_span)?;
            let right = eval_immediate_int(execution, nodes, right, slots, call_span)?;
            checked_int_binary(op, left, right, span)
        }
        ImmediateNode::IntField { slot, field, span } => typed_int_field(execution, &slots[slot as usize], field, span),
        ImmediateNode::IntListIndex { slot, index, span } => {
            let index = eval_immediate_int(execution, nodes, index, slots, call_span)?;
            typed_int_list_index(slots, slot as usize, index, span)
        }
        ImmediateNode::IntByteAt { slot, index, default, span } => {
            let index = eval_immediate_int(execution, nodes, index, slots, call_span)?;
            match lowered_str_byte_at_value(&slots[slot as usize], index, -1, span)? {
                -1 if default != NO_NODE => eval_immediate_int(execution, nodes, default, slots, call_span),
                value => Ok(value),
            }
        }
        ImmediateNode::IntByteLen { slot, span } => lowered_str_byte_len_value(&slots[slot as usize], span),
        ImmediateNode::IntCountLines { slot, span } => lowered_str_count_lines_value(&slots[slot as usize], span),
        _ => unreachable!("the verifier decodes integer operands to integer nodes"),
    }
}

fn rem_pow2_zero_compare(nodes: &[ImmediateNode], left: u32, right: u32) -> Option<(u32, i64)> {
    let rem_pow2 = |id: u32| -> Option<(u32, i64)> {
        let &ImmediateNode::IntBinary { op: BinaryOp::Rem, left: inner, right: div, .. } = &nodes[id as usize] else {
            return None;
        };
        let &ImmediateNode::Int(divisor) = &nodes[div as usize] else {
            return None;
        };
        Some((inner, crate::runtime::eval::lowered_ops::pow2_rem_zero_mask(divisor)?))
    };
    if matches!(nodes[right as usize], ImmediateNode::Int(0))
        && let Some(matched) = rem_pow2(left)
    {
        return Some(matched);
    }
    if matches!(nodes[left as usize], ImmediateNode::Int(0))
        && let Some(matched) = rem_pow2(right)
    {
        return Some(matched);
    }
    None
}

fn eval_immediate_bool(execution: &FullExecution<'_>, nodes: &[ImmediateNode], node: u32, slots: &[LoweredValue], call_span: Span) -> Result<bool, RuntimeError> {
    match &nodes[node as usize] {
        &ImmediateNode::Bool(value) => Ok(value),
        &ImmediateNode::BoolSlot(slot) => match &slots[slot as usize] {
            LoweredValue::Bool(value) => Ok(*value),
            LoweredValue::Status(status) => Ok(status.success),
            _ => Err(RuntimeError::new("type-error", "lowered expression expected Bool").with_span(call_span)),
        },
        &ImmediateNode::BoolNot(value) => Ok(!eval_immediate_bool(execution, nodes, value, slots, call_span)?),
        &ImmediateNode::IntCompare { op, left, right } => {
            if let Some(negate) = crate::runtime::eval::lowered_ops::rem_pow2_zero_negate(op)
                && let Some((expr, mask)) = rem_pow2_zero_compare(nodes, left, right)
            {
                let value = eval_immediate_int(execution, nodes, expr, slots, call_span)?;
                return Ok(crate::runtime::eval::lowered_ops::eval_rem_pow2_zero(value, mask, negate));
            }
            let left = eval_immediate_int(execution, nodes, left, slots, call_span)?;
            let right = eval_immediate_int(execution, nodes, right, slots, call_span)?;
            Ok(match op {
                BinaryOp::Eq => left == right,
                BinaryOp::Ne => left != right,
                BinaryOp::Lt => left < right,
                BinaryOp::Le => left <= right,
                BinaryOp::Gt => left > right,
                BinaryOp::Ge => left >= right,
                _ => unreachable!("verified typed comparison"),
            })
        }
        ImmediateNode::StrPredicate { slot, predicate, needle, span } => lowered_str_predicate_text(&slots[*slot as usize], *predicate, needle, *span),
        ImmediateNode::StrContains { slot, needle, span } => {
            let value = &slots[*slot as usize];
            match lowered_str_value(value) {
                Some(text) => Ok(bytes_contains(text.as_bytes(), needle.as_bytes())),
                None => lowered_contains_value(value, &LoweredValue::Str(needle.clone()), *span),
            }
        }
        ImmediateNode::TrimEmpty { slot, span } => lowered_trim_is_empty_value(&slots[*slot as usize], *span),
        ImmediateNode::TrimStrPredicate { slot, predicate, needle, span } => {
            lowered_trim_str_predicate_value(&slots[*slot as usize], *predicate, needle, *span)
        }
        _ => unreachable!("the verifier decodes boolean operands to boolean nodes"),
    }
}

/// A right operand's slot read reports at its operator, as on the frame route.
#[cold]
fn right_operand_failure(execution: &FullExecution<'_>, right: u32, error: RuntimeError, span: Span) -> RuntimeError {
    match execution.instruction_id(right).ok().map(|(tag, _)| tag) {
        Some(FullTag::IntSlot) => error.with_span(span),
        _ => error,
    }
}

fn typed_int_slot(slots: &[LoweredValue], slot: usize, call_span: Span) -> Result<i64, RuntimeError> {
    let LoweredValue::Int(value) = slots[slot] else {
        return Err(RuntimeError::new("type-error", "lowered expression expected Int").with_span(call_span));
    };
    Ok(value)
}

fn typed_int_field(execution: &FullExecution<'_>, value: &LoweredValue, field: Name, span: Span) -> Result<i64, RuntimeError> {
    let found = match value {
        LoweredValue::RecordVec(_) => lowered_record_field(value, field),
        LoweredValue::Record(entries) | LoweredValue::Module(entries) => indexed_text_field(execution, entries, field),
        _ => return typed_int_found(lowered_record_field_value(value, field).as_ref(), field, span),
    };
    typed_int_found(found, field, span)
}

fn typed_int_found(found: Option<&LoweredValue>, field: Name, span: Span) -> Result<i64, RuntimeError> {
    match found {
        Some(LoweredValue::Int(value)) => Ok(*value),
        Some(_) => Err(RuntimeError::new("type-error", "lowered expression expected Int").with_span(span)),
        None => Err(RuntimeError::new("missing-field", field.to_string()).with_span(span)),
    }
}

fn typed_int_list_index(slots: &[LoweredValue], slot: usize, index: i64, span: Span) -> Result<i64, RuntimeError> {
    if let LoweredValue::DenseList(items) = &slots[slot] {
        return match items.get(index as usize) {
            Some(LoweredValue::Int(value)) => Ok(value),
            Some(_) => Err(RuntimeError::new("type-error", "lowered expression expected Int").with_span(span)),
            None => Err(RuntimeError::new("index-out-of-range", "list index").with_span(span)),
        };
    }
    let items = match &slots[slot] {
        LoweredValue::List(items) => items.as_slice(),
        LoweredValue::SharedList(items) => items.as_slice(),
        other => {
            return Err(RuntimeError::new(
                "type-error",
                format!("cannot index {} with Int", other.type_name()),
            )
            .with_span(span));
        }
    };
    match items.get(index as usize) {
        Some(LoweredValue::Int(value)) => Ok(*value),
        Some(_) => Err(RuntimeError::new("type-error", "lowered expression expected Int").with_span(span)),
        None => Err(RuntimeError::new("index-out-of-range", "list index").with_span(span)),
    }
}

fn eval_typed_scalar_work(
    execution: &FullExecution<'_>,
    root: TypedScalarWork,
    slots: &mut [LoweredValue],
    call_span: Span,
    coverage: Option<&crate::runtime::eval::CoverageCounts>,
) -> Result<TypedScalarValue, RuntimeError> {
    let mut work = SmallVec::<[TypedScalarWork; 4]>::new();
    work.push(root);
    let mut values = SmallVec::<[TypedScalarValue; 4]>::new();
    while let Some(task) = work.pop() {
        match task {
            TypedScalarWork::Int(instruction) => {
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
                let view = IntView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                match view {
                    IntView::Int(value) => values.push(TypedScalarValue::Int(value)),
                    IntView::Slot(slot) => values.push(TypedScalarValue::Int(typed_int_slot(slots, slot, call_span)?)),
                    IntView::Binary { op, left, right, span } => {
                        work.push(TypedScalarWork::ApplyIntBinary { op, span });
                        work.push(TypedScalarWork::IntRight { instruction: right.raw(), span });
                        work.push(TypedScalarWork::Int(left.raw()));
                    }
                    IntView::StrByteLenSlot { slot, span } => {
                        values.push(TypedScalarValue::Int(lowered_str_byte_len_value(
                            &slots[slot], span,
                        )?));
                    }
                    IntView::StrCountLinesSlot { slot, span } => {
                        values.push(TypedScalarValue::Int(lowered_str_count_lines_value(
                            &slots[slot], span,
                        )?));
                    }
                    IntView::FieldSlot { slot, field, span } => {
                        values.push(TypedScalarValue::Int(typed_int_field(execution, &slots[slot], field, span)?));
                    }
                    IntView::StrByteAtSlot {
                        slot,
                        index,
                        default,
                        span,
                    } => {
                        work.push(TypedScalarWork::ApplyIntByteAt {
                            slot,
                            default: default.map(|id| id.raw()),
                            span,
                        });
                        work.push(TypedScalarWork::Int(index.raw()));
                    }
                    IntView::ListIndexSlot { slot, index, span } => {
                        work.push(TypedScalarWork::ApplyIntListIndex { slot, span });
                        work.push(TypedScalarWork::Int(index.raw()));
                    }
                }
            }
            TypedScalarWork::IntRight { instruction, span } => {
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
                if tag == FullTag::IntSlot {
                    let IntView::Slot(slot) = IntView::decode(execution, tag, payload).map_err(|error| indexed_error(error, call_span))? else {
                        unreachable!("an IntSlot row decodes to a slot read")
                    };
                    values.push(TypedScalarValue::Int(typed_int_slot(slots, slot, span)?));
                } else {
                    work.push(TypedScalarWork::Int(instruction));
                }
            }
            TypedScalarWork::Bool(instruction) => {
                let (tag, payload) = indexed_value(execution.instruction_id(instruction), call_span)?;
                let view = BoolView::decode(execution, tag, payload)
                    .map_err(|error| indexed_error(error, call_span))?;
                match view {
                    BoolView::Bool(value) => values.push(TypedScalarValue::Bool(value)),
                    BoolView::Slot(slot) => {
                        let value = match &slots[slot] {
                            LoweredValue::Bool(value) => *value,
                            LoweredValue::Status(status) => status.success,
                            _ => {
                                return Err(RuntimeError::new(
                                    "type-error",
                                    "lowered expression expected Bool",
                                )
                                .with_span(call_span));
                            }
                        };
                        values.push(TypedScalarValue::Bool(value));
                    }
                    BoolView::Not(value) => {
                        work.push(TypedScalarWork::ApplyBoolNot);
                        work.push(TypedScalarWork::Bool(value.raw()));
                    }
                    BoolView::And(left, right) => {
                        if let Some(coverage) = coverage {
                            for operand in [left.raw(), right.raw()] {
                                if let Some(span) = execution.statement_span(operand) {
                                    for outcome in [CoverageOutcome::Bool(false), CoverageOutcome::Bool(true)] {
                                        crate::runtime::eval::coverage_count(coverage, execution.sources(), span, Some(outcome), 0);
                                    }
                                }
                            }
                        }
                        work.push(TypedScalarWork::ApplyBoolBranch {
                            op: FullTag::BoolAnd,
                            right: right.raw(),
                        });
                        if coverage.is_some() && let Some(span) = execution.statement_span(left.raw()) {
                            work.push(TypedScalarWork::CoverageBoolOperand(span));
                        }
                        work.push(TypedScalarWork::Bool(left.raw()));
                    }
                    BoolView::Or(left, right) => {
                        if let Some(coverage) = coverage {
                            for operand in [left.raw(), right.raw()] {
                                if let Some(span) = execution.statement_span(operand) {
                                    for outcome in [CoverageOutcome::Bool(false), CoverageOutcome::Bool(true)] {
                                        crate::runtime::eval::coverage_count(coverage, execution.sources(), span, Some(outcome), 0);
                                    }
                                }
                            }
                        }
                        work.push(TypedScalarWork::ApplyBoolBranch {
                            op: FullTag::BoolOr,
                            right: right.raw(),
                        });
                        if coverage.is_some() && let Some(span) = execution.statement_span(left.raw()) {
                            work.push(TypedScalarWork::CoverageBoolOperand(span));
                        }
                        work.push(TypedScalarWork::Bool(left.raw()));
                    }
                    BoolView::IntCompare { op, left, right } => {
                        let left = eval_typed_int_tree(execution, left.raw(), slots, call_span, coverage, TYPED_INT_TREE_DEPTH)?;
                        let right = eval_typed_int_tree(execution, right.raw(), slots, call_span, coverage, TYPED_INT_TREE_DEPTH)?;
                        let result = match op {
                            BinaryOp::Eq => left == right,
                            BinaryOp::Ne => left != right,
                            BinaryOp::Lt => left < right,
                            BinaryOp::Le => left <= right,
                            BinaryOp::Gt => left > right,
                            BinaryOp::Ge => left >= right,
                            _ => unreachable!("verified typed comparison"),
                        };
                        values.push(TypedScalarValue::Bool(result));
                    }
                    BoolView::StrPredicateSlot {
                        slot,
                        predicate,
                        needle,
                        span,
                    } => values.push(TypedScalarValue::Bool(lowered_str_predicate_text(
                        &slots[slot], predicate, needle, span,
                    )?)),
                    BoolView::ContainsSlot { slot, needle, span } => {
                        let needle = needle
                            .materialize()
                            .map_err(|error| indexed_error(error, span))?;
                        values.push(TypedScalarValue::Bool(lowered_contains_value(
                            &slots[slot], &needle, span,
                        )?));
                    }
                    BoolView::StrContainsSlot { slot, needle, span } => {
                        let result = if let Some(text) = lowered_str_value(&slots[slot]) {
                            bytes_contains(text.as_bytes(), needle.as_bytes())
                        } else {
                            lowered_contains_value(
                                &slots[slot],
                                &LoweredValue::Str(Arc::from(needle)),
                                span,
                            )?
                        };
                        values.push(TypedScalarValue::Bool(result));
                    }
                    BoolView::TrimEmptySlot { slot, span } => {
                        values.push(TypedScalarValue::Bool(lowered_trim_is_empty_value(
                            &slots[slot], span,
                        )?));
                    }
                    BoolView::TrimStrPredicateSlot {
                        slot,
                        predicate,
                        needle,
                        span,
                    } => values.push(TypedScalarValue::Bool(lowered_trim_str_predicate_value(
                        &slots[slot], predicate, needle, span,
                    )?)),
                    BoolView::LiteralCompareSlot { op, slot, value } => {
                        let equal = match value
                            .equals_slot(&slots[slot])
                            .map_err(|error| indexed_error(error, call_span))?
                        {
                            Some(equal) => equal,
                            None => {
                                let value = value
                                    .materialize()
                                    .map_err(|error| indexed_error(error, call_span))?;
                                crate::runtime::eval::lowered_values_semantically_equal(
                                    &slots[slot], &value,
                                )
                            }
                        };
                        let result = match op {
                            BinaryOp::Eq => equal,
                            BinaryOp::Ne => !equal,
                            _ => unreachable!("verified literal comparison"),
                        };
                        values.push(TypedScalarValue::Bool(result));
                    }
                }
            }
            TypedScalarWork::ApplyIntBinary { op, span } => {
                let Some(TypedScalarValue::Int(right)) = values.pop() else {
                    return Err(typed_scalar_stack_error("integer right operand", call_span));
                };
                let Some(TypedScalarValue::Int(left)) = values.pop() else {
                    return Err(typed_scalar_stack_error("integer left operand", call_span));
                };
                values.push(TypedScalarValue::Int(checked_int_binary(op, left, right, span)?));
            }
            TypedScalarWork::ApplyBoolNot => {
                let Some(TypedScalarValue::Bool(value)) = values.pop() else {
                    return Err(typed_scalar_stack_error("boolean operand", call_span));
                };
                values.push(TypedScalarValue::Bool(!value));
            }
            TypedScalarWork::CoverageBoolOperand(span) => {
                let Some(TypedScalarValue::Bool(value)) = values.last() else {
                    return Err(typed_scalar_stack_error("boolean coverage operand", call_span));
                };
                if let Some(coverage) = coverage {
                    crate::runtime::eval::coverage_count(coverage, execution.sources(), span, Some(CoverageOutcome::Bool(*value)), 1);
                }
            }
            TypedScalarWork::ApplyBoolBranch { op, right } => {
                let Some(TypedScalarValue::Bool(left)) = values.pop() else {
                    return Err(typed_scalar_stack_error("boolean left operand", call_span));
                };
                if (op == FullTag::BoolAnd && !left) || (op == FullTag::BoolOr && left) {
                    values.push(TypedScalarValue::Bool(left));
                } else {
                    if coverage.is_some() && let Some(span) = execution.statement_span(right) {
                        work.push(TypedScalarWork::CoverageBoolOperand(span));
                    }
                    work.push(TypedScalarWork::Bool(right));
                }
            }
            TypedScalarWork::ApplyIntByteAt {
                slot,
                default,
                span,
            } => {
                let Some(TypedScalarValue::Int(index)) = values.pop() else {
                    return Err(typed_scalar_stack_error("byte index", call_span));
                };
                let value = lowered_str_byte_at_value(&slots[slot], index, -1, span)?;
                if value == -1 {
                    if let Some(default) = default {
                        work.push(TypedScalarWork::Int(default));
                    } else {
                        values.push(TypedScalarValue::Int(-1));
                    }
                } else {
                    values.push(TypedScalarValue::Int(value));
                }
            }
            TypedScalarWork::ApplyIntListIndex { slot, span } => {
                let Some(TypedScalarValue::Int(index)) = values.pop() else {
                    return Err(typed_scalar_stack_error("list index", call_span));
                };
                values.push(TypedScalarValue::Int(typed_int_list_index(slots, slot, index, span)?));
            }
        }
    }
    if values.len() != 1 {
        return Err(typed_scalar_stack_error("one final result", call_span));
    }
    values
        .pop()
        .ok_or_else(|| typed_scalar_stack_error("final result", call_span))
}

fn typed_scalar_stack_error(expected: &str, span: Span) -> RuntimeError {
    RuntimeError::new(
        "indexed-ir",
        format!("typed scalar evaluator expected {expected}"),
    )
    .with_span(span)
}
