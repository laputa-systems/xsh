//! Resumable script producers.
//!
//! A `stream` function's body is a continuation: everything it still has to do
//! lives on its frame's work stack, and a `yield` is the only place it stops.
//! `ScriptProducer` owns that state between pulls — the prepared code identity
//! and the program that owns it, the bound arguments and local slots, the
//! lexical scopes the body opened, and the defer bodies it registered — and each
//! pull resumes it against the evaluator that is consuming the stream.
//!
//! Nothing here evaluates a body with a second interpreter or on a worker
//! thread: a pull runs the *existing* frame engine over the stored frame, for
//! exactly the work between two yields, and puts the frame back.

use super::explicit_run::{
    CallFrame, ExplicitFrames, ProducerFrameState, ProducerStep, StatementCursor,
};
use super::{
    Arc, BindingNamespaceLease, Evaluator, FunctionHeader, LoweredFunctionKey, CallableKind, LoweredValue,
    RuntimeError, Span, StreamValue, TraceKind, TracePayload, TracebackFrame, TracebackFrameKind,
};
use crate::runtime::value::{ScriptStreamState, ScriptStreamStep};
use crate::runtime::eval::indexed::full::PreparedInvocationBindings;

/// Selects a producer's program for this pull and restores the consumer's
/// selection when the frame suspends or exits with an error.
struct IndexedProgramGuard<'a> {
    evaluator: &'a mut Evaluator,
    previous: Option<Arc<super::FullProgram>>,
}

impl<'a> IndexedProgramGuard<'a> {
    fn new(evaluator: &'a mut Evaluator, program: Arc<super::FullProgram>) -> Self {
        let previous = evaluator.indexed_program.replace(program);
        Self {
            evaluator,
            previous,
        }
    }
}

impl std::ops::Deref for IndexedProgramGuard<'_> {
    type Target = Evaluator;

    fn deref(&self) -> &Self::Target {
        self.evaluator
    }
}

impl std::ops::DerefMut for IndexedProgramGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.evaluator
    }
}

impl Drop for IndexedProgramGuard<'_> {
    fn drop(&mut self) {
        self.evaluator.indexed_program = self.previous.take();
    }
}

/// A producer suspended between pulls.
pub(super) struct ScriptProducer {
    /// The prepared program the body's code identity belongs to. Holding it
    /// keeps the identity valid for the producer's whole life.
    program: Arc<super::FullProgram>,
    binding_namespace_lease: Option<BindingNamespaceLease>,
    function: LoweredFunctionKey,
    kind: CallableKind,
    header: Arc<FunctionHeader>,
    call_span: Span,
    definition_span: Span,
    item_check: Option<super::LoweredTypeCheck>,
    /// The body's remaining work, its slots, its registered defers, and the
    /// lexical scopes it opened. `None` only while a step owns it.
    frame: Option<ProducerFrameState>,
    /// Whether the body has started. A producer whose body never started has no
    /// defers to run and no scopes to close.
    started: bool,
    finished: bool,
    /// A delegated child retains its one-shot cursor while this frame suspends.
    /// A proc that returns a stream uses the same cursor after its frame ends.
    delegated: Option<DelegatedSource>,
}

/// A single active source; List and Stream cursors cannot coexist.
enum DelegatedSource {
    List(DelegatedList),
    Stream {
        value: Box<StreamValue>,
        prefix: std::collections::VecDeque<super::Value>,
        span: Span,
    },
}

impl DelegatedSource {
    fn new(evaluator: &Evaluator, value: LoweredValue, span: Span) -> Result<Self, RuntimeError> {
        match value.materialize_list() {
            LoweredValue::List(items) => Ok(Self::List(DelegatedList::Owned(items.into_iter()))),
            LoweredValue::SharedList(items) => {
                Ok(Self::List(DelegatedList::Shared { items, next: 0 }))
            }
            LoweredValue::Stream(mut value) => {
                evaluator.validate_stream_owner(&value, span)?;
                let prefix = std::mem::take(&mut value.items)
                    .into_iter()
                    .map(|item| item.value)
                    .collect();
                Ok(Self::Stream {
                    value,
                    prefix,
                    span,
                })
            }
            _ => Err(
                RuntimeError::new("type-error", "yield delegation requires List or Stream")
                    .with_span(span),
            ),
        }
    }
}

/// List delegation retains shared storage and clones only the current item.
enum DelegatedList {
    Owned(std::vec::IntoIter<LoweredValue>),
    Shared {
        items: Arc<Vec<LoweredValue>>,
        next: usize,
    },
}

impl DelegatedList {
    fn next(&mut self) -> Option<LoweredValue> {
        match self {
            Self::Owned(items) => items.next(),
            Self::Shared { items, next } => {
                let value = items.get(*next)?.clone();
                *next += 1;
                Some(value)
            }
        }
    }
}

/// The stream value's view of a producer: it can resume it and stop it, and the
/// evaluator doing the consuming is the one the pull runs against.
impl ScriptProducer {
    /// Whether the body has ended or been stopped.
    fn is_finished(&self) -> bool {
        self.finished && self.delegated.is_none()
    }
}

impl crate::runtime::value::ScriptStream for ScriptProducer {
    fn finished(&self) -> bool {
        self.is_finished()
    }

    fn poll(
        &mut self,
        evaluator: &mut Evaluator,
        span: Span,
    ) -> Result<ScriptStreamStep, RuntimeError> {
        evaluator.pull_script_producer(self, span)
    }

    fn validate_item(&self, value: &super::Value, span: Span) -> Result<(), RuntimeError> {
        if let Some(check) = &self.item_check
            && !super::super::super::value_matches_static_type(super::super::super::ValueView::Runtime(value), &check.ty)
        {
            let span = match &self.delegated {
                Some(DelegatedSource::Stream { span, .. }) => *span,
                _ => span,
            };
            return Err(RuntimeError::new(
                "type-error",
                format!("yield violates UInt constraint in {}", check.name),
            )
            .with_span(span));
        }
        Ok(())
    }

    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
        if let Some(frame) = &self.frame {
            frame.visit_retained_values(visitor);
        }
        if let Some(source) = &self.delegated {
            match source {
                DelegatedSource::List(DelegatedList::Owned(items)) => {
                    crate::runtime::eval::visit_retained_lowered_values(
                        items.as_slice(), visitor,
                    );
                }
                DelegatedSource::List(DelegatedList::Shared { items, next }) => {
                    crate::runtime::eval::visit_retained_lowered_values(
                        &items[*next..], visitor,
                    );
                }
                DelegatedSource::Stream { value, prefix, .. } => {
                    visitor(crate::runtime::eval::RetainedValueRef::Stream(value));
                    for value in prefix {
                        visitor(crate::runtime::eval::RetainedValueRef::Runtime(value));
                    }
                }
            }
        }
    }

    fn delegated_finished(&mut self) {
        self.delegated = None;
    }

    fn replace_delegated_context(&mut self, context: crate::runtime::eval::ScopedProducerContext) {
        self.frame.as_mut().expect("delegating context belongs to a suspended frame")
            .replace_suspended_context(context);
    }

    fn take_delegated(
        &mut self,
    ) -> (
        Option<ScriptStreamState>,
        Vec<u64>,
        Option<crate::runtime::eval::ScopedProducerContext>,
    ) {
        let child = self.delegated.take().and_then(|source| match source {
            DelegatedSource::Stream { value, .. } => value.script().cloned(),
            DelegatedSource::List(_) => None,
        });
        let scopes = if self.started && !self.finished {
            self.frame
                .as_ref()
                .expect("suspended producer frame")
                .open_scopes()
        } else {
            Vec::new()
        };
        let context = self.frame.as_mut().and_then(ProducerFrameState::suspended_context);
        (child, scopes, context)
    }

    fn cancel(&mut self, evaluator: &mut Evaluator, span: Span) -> Result<(), RuntimeError> {
        evaluator.cancel_script_producer(self, span)
    }
}

impl Evaluator {
    /// Start a producer without running its body.
    ///
    /// The arguments are bound and the captures hydrated now — those are part of
    /// the call, not of the body — and the body's statements are left on the
    /// frame's work stack for the first pull to execute.
    pub(super) fn start_script_producer(
        &mut self,
        program: Arc<super::FullProgram>,
        function: LoweredFunctionKey,
        kind: CallableKind,
        view: super::FullFunctionView<'_>,
        slots: Vec<LoweredValue>,
        invocation: PreparedInvocationBindings,
        call_span: Span,
    ) -> Result<ScriptStreamState, RuntimeError> {
        let execution = view
            .execution()
            .map_err(|error| super::indexed_error(error, call_span))?;
        let (body, _) = view
            .body(&execution)
            .map_err(|error| super::indexed_error(error, call_span))?;
        let cursor = StatementCursor::function_body(&execution, body, call_span)?;
        let definition_span = view
            .definition_span()
            .map_err(|error| super::indexed_error(error, call_span))?;
        // The call scope is entered on the first pull, so a producer whose body
        // never starts never owns one.
        let header = view
            .header()
            .map_err(|error| super::indexed_error(error, call_span))?;
        let item = program.stream_origin_item_type(crate::runtime::eval::PreparedStreamOrigin::Function(view.index()), &invocation)
            .map_err(|error| super::indexed_error(error, call_span))?;
        let item_check = item.has_unsigned_constraint().then(|| super::LoweredTypeCheck {
            name: Arc::from(item.to_string()), ty: Arc::new(item), schema: None,
        });
        let frame = ProducerFrameState::begin_body(cursor, slots, invocation);
        let binding_namespace_lease =
            self.retain_binding_namespace(program.binding_namespace());
        let state = ScriptStreamState::new(ScriptProducer {
            program,
            binding_namespace_lease: Some(binding_namespace_lease),
            function,
            kind,
            header: Arc::clone(header),
            call_span,
            definition_span,
            item_check,
            frame: Some(frame),
            started: false,
            finished: false,
            delegated: None,
        });
        Ok(state)
    }

    /// Resume the frame or hand a retained child to the pull driver.
    pub(super) fn pull_script_producer(
        &mut self,
        producer: &mut ScriptProducer,
        span: Span,
    ) -> Result<ScriptStreamStep, RuntimeError> {
        let consumer_scope = self.current_scope_id();
        loop {
            let producer_scope = producer.frame.as_ref().filter(|_| producer.started).map(ProducerFrameState::owned_scope_id);
            if let Some(scope) = producer_scope { self.owned_scope_parents.insert(scope, consumer_scope); }
            if let Some(step) = self.poll_delegated(producer)? {
                return Ok(step);
            }
            if producer.finished {
                return Ok(ScriptStreamStep::Finished);
            }
            let _machine = self.enter_frame_machine(span)?;
            let mut just_started = false;
            if !producer.started {
                producer.started = true;
                just_started = true;
                let scope_id = self.enter_owned_host_scope();
                producer
                    .frame
                    .as_mut()
                    .expect("a suspended producer owns its frame")
                    .start(scope_id);
                let enter_kind = match producer.kind {
                    CallableKind::Pure => TraceKind::PureEnter,
                    CallableKind::Proc => TraceKind::ProcEnter,
                    CallableKind::Stream => TraceKind::StreamEnter,
                };
                if self.trace_enabled {
                    let name = producer.function.display_name();
                    self.trace_enter_with_definition(
                        enter_kind,
                        Some(producer.call_span),
                        Some(producer.definition_span),
                        Some(&name),
                        TracePayload::None,
                    );
                }
            }
            // The consumer may be inside scopes of its own, so the body's scopes are
            // reattached for this pull and detached again if it suspends. A finished
            // or stopped body has already closed them.
            let scopes = producer
                .frame
                .as_ref()
                .expect("a suspended producer owns its frame")
                .open_scopes();
            if !just_started {
                self.reattach_owned_host_scopes(&scopes);
            }
            let program = Arc::clone(&producer.program);
            let consumer = self.stream_consumer_program.or_else(|| self.indexed_program.as_ref().map(|program| Arc::as_ptr(program) as usize));
            let crosses_program = consumer != Some(Arc::as_ptr(&program) as usize);
            producer
                .frame
                .as_mut()
                .expect("a suspended producer owns its frame")
                .hydrate_captures(self, &producer.header, span)?;
            // The body's nested calls resolve against the program the body belongs
            // to, which is not necessarily the one the consumer is running.
            let step = {
                let mut evaluator = IndexedProgramGuard::new(self, Arc::clone(&program));
                let mut call = CallFrame::from_state(
                    Arc::clone(&program),
                    producer.function,
                    producer.kind,
                    producer.call_span,
                    producer.definition_span,
                    producer
                        .frame
                        .take()
                        .expect("a suspended producer owns its frame"),
                )
                .map_err(|error| super::indexed_error(error, span))?
                .ok_or_else(|| {
                    RuntimeError::new(
                        "unresolved-lowered-call",
                        "a suspended producer's function",
                    )
                    .with_span(span)
                })?;
                call.resume_context(&mut evaluator, &producer.header);
                // The body is on the call path only while it runs: a suspended
                // producer must not appear in tracebacks of its consumer.
                evaluator.push_producer_traceback_frame(producer);
                let mut frames = ExplicitFrames::new(&mut evaluator, program.as_ref());
                frames.run_producer(call)
            };
            match step {
                ProducerStep::Yielded { mut value, mut state } => {
                    self.call_stack.pop();
                    // The suspension point decides which scopes the body has open,
                    // which may be more than it had at the start of this pull.
                    let open = state.open_scopes().len();
                    self.detach_owned_host_scopes(open);
                    state.suspend_context(self);
                    producer.frame = Some(state);
                    if crosses_program {
                        super::super::module_utils::own_cross_program_record_keys(&mut value);
                        self.retain_forwarded_callable_owners(&program, &mut value, span)?;
                    }
                    return Ok(ScriptStreamStep::Yielded(value.into_value()));
                }
                ProducerStep::Delegated { mut value, span, mut state } => {
                    self.call_stack.pop();
                    self.detach_owned_host_scopes(state.open_scopes().len());
                    state.suspend_context(self);
                    producer.frame = Some(state);
                    if crosses_program {
                        super::super::module_utils::own_cross_program_record_keys(&mut value);
                        self.retain_forwarded_callable_owners(&program, &mut value, span)?;
                    }
                    match DelegatedSource::new(self, value, span) {
                        Ok(source) => producer.delegated = Some(source),
                        Err(error) => {
                            let _ = self.cancel_script_producer(producer, span);
                            return Err(error);
                        }
                    }
                }
                ProducerStep::Finished(result) => {
                    // `finish_call` closed the scope on the way out.
                    let result = result.or_else(|mut error| {
                        if crosses_program { self.retain_runtime_error_callable_owners(&program, &mut error, span)?; }
                        Err(error)
                    });
                    producer.finished = true;
                    producer.binding_namespace_lease.take();
                    self.prune_binding_values();
                    match result {
                        // A body that returns a stream hands the rest of its output
                        // to that stream.
                        Ok(value @ LoweredValue::Stream(_)) => {
                            producer.delegated = Some(DelegatedSource::new(self, value, span)?);
                        }
                        Ok(_) => return Ok(ScriptStreamStep::Finished),
                        Err(error) => return Err(error),
                    }
                }
            }
        }
    }

    /// Stop a producer early: run the defers its body registered and close the
    /// scopes it opened, exactly once, without running the rest of the body.
    pub(super) fn cancel_script_producer(
        &mut self,
        producer: &mut ScriptProducer,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if producer.finished {
            return Ok(());
        }
        let _machine = if producer.started {
            Some(self.enter_frame_machine(span)?)
        } else {
            None
        };
        producer.finished = true;
        let result = if !producer.started {
            producer.frame.take();
            Ok(())
        } else {
            (|| {
                let scopes = producer
                    .frame
                    .as_ref()
                    .expect("a started producer owns its frame")
                    .open_scopes();
                self.reattach_owned_host_scopes(&scopes);
                producer
                    .frame
                    .as_mut()
                    .expect("a started producer owns its frame")
                    .hydrate_captures(self, &producer.header, span)?;
                let program = Arc::clone(&producer.program);
                let mut evaluator = IndexedProgramGuard::new(self, Arc::clone(&program));
                let mut call = CallFrame::from_state(
                    Arc::clone(&program),
                    producer.function,
                    producer.kind,
                    producer.call_span,
                    producer.definition_span,
                    producer
                        .frame
                        .take()
                        .expect("a started producer owns its frame"),
                )
                .map_err(|error| super::indexed_error(error, span))?
                .ok_or_else(|| {
                    RuntimeError::new(
                        "unresolved-lowered-call",
                        "a suspended producer's function",
                    )
                    .with_span(span)
                })?;
                call.resume_context(&mut evaluator, &producer.header);
                evaluator.push_producer_traceback_frame(producer);
                let mut frames = ExplicitFrames::new(&mut evaluator, program.as_ref());
                frames.run_cancelled_producer(call, span)
            })()
        };
        let result = result.or_else(|mut error| {
            self.retain_runtime_error_callable_owners(&producer.program, &mut error, span)?;
            Err(error)
        });
        producer.binding_namespace_lease.take();
        self.prune_binding_values();
        result
    }

    fn push_producer_traceback_frame(&mut self, producer: &ScriptProducer) {
        let kind = match producer.kind {
            CallableKind::Pure => TracebackFrameKind::Pure,
            CallableKind::Proc => TracebackFrameKind::Proc,
            CallableKind::Stream => TracebackFrameKind::Stream,
        };
        self.call_stack.push(TracebackFrame {
            kind,
            name: producer.function.traceback_name(),
            definition_span: Some(producer.definition_span),
            call_span: Some(producer.call_span),
        });
    }

    /// Poll the retained source without recursively entering another producer.
    fn poll_delegated(
        &mut self,
        producer: &mut ScriptProducer,
    ) -> Result<Option<ScriptStreamStep>, RuntimeError> {
        let Some(source) = producer.delegated.as_mut() else {
            return Ok(None);
        };
        let (next, span) = match source {
            DelegatedSource::List(items) => (
                Ok(items.next().map(LoweredValue::into_value)),
                producer.call_span,
            ),
            DelegatedSource::Stream {
                value,
                prefix,
                span,
            } => {
                if let Some(item) = prefix.pop_front() {
                    return Ok(Some(ScriptStreamStep::Yielded(item)));
                }
                if let Some(child) = value.script() {
                    let scopes = if producer.finished {
                        Vec::new()
                    } else {
                        producer
                            .frame
                            .as_ref()
                            .expect("suspended producer frame")
                            .open_scopes()
                    };
                    return Ok(Some(ScriptStreamStep::Delegate {
                        child: child.clone(),
                        span: *span,
                        scopes,
                        context: producer
                            .frame
                            .as_mut()
                            .and_then(ProducerFrameState::suspended_context),
                    }));
                }
                (value.next_live(*span), *span)
            }
        };
        match next {
            Ok(Some(value)) => Ok(Some(ScriptStreamStep::Yielded(value))),
            Ok(None) => {
                producer.delegated = None;
                Ok(None)
            }
            Err(error) => {
                producer.delegated = None;
                let _ = self.cancel_script_producer(producer, span);
                Err(error)
            }
        }
    }
}

/// Runs a producer frame to its next yield, and a cancelled frame to its end.
impl<'a, 'p> ExplicitFrames<'a, 'p> {
    /// Cancels a started producer: nothing left to run but its defers.
    pub(super) fn run_cancelled_producer(
        &mut self,
        mut call: CallFrame<'p>,
        span: Span,
    ) -> Result<(), RuntimeError> {
        call.discard_body();
        match self.run_producer(call) {
            ProducerStep::Finished(Ok(_)) => Ok(()),
            ProducerStep::Finished(Err(error)) => Err(error),
            // The frame's remaining work was discarded, so its body cannot
            // reach another `yield`.
            ProducerStep::Yielded { .. } | ProducerStep::Delegated { .. } => Err(
                RuntimeError::new("control-flow", "a cancelled producer yielded").with_span(span),
            ),
        }
    }
}

/// Process output uses the evaluator's stream cursor so completion checks can
/// fail after yielded rows and cancellation retains the child owner.
pub(super) struct ProcessProducer {
    process: crate::runtime::process::ProcessStream,
    text: bool,
    pending: Vec<u8>,
    completion_error: Option<super::RunError>,
    finished: bool,
    trace: Option<crate::runtime::eval::TraceFrame>,
    profile_start: Option<std::time::Instant>,
    span: Span,
}

impl ProcessProducer {
    // Output and completion failures belong to the cursor's checked ProcessError
    // boundary. Retain the original typed value for capture and cause metadata.
    fn checked_process_error(error: super::RunError, span: Span) -> RuntimeError {
        let mut transport =
            super::runtime_error_from_value(super::Value::RunError(Box::new(error)), span);
        transport.propagated = true;
        transport
    }

    fn decoded_line(
        &mut self,
        bytes: Vec<u8>,
        evaluator: &mut Evaluator,
        span: Span,
    ) -> Result<ScriptStreamStep, RuntimeError> {
        match String::from_utf8(bytes) {
            Ok(line) => Ok(ScriptStreamStep::Yielded(super::Value::Str(line.into()))),
            Err(_) => {
                let error =
                    super::RunError::new("invalid-utf8", "streamed stdout was not valid UTF-8")
                        .with_span(self.span);
                let error = self.cancel_with_error(error);
                let error = self.finish(evaluator, Some(error.clone())).unwrap_or(error);
                Err(Self::checked_process_error(error, span))
            }
        }
    }

    fn cancel_with_error(&mut self, error: super::RunError) -> super::RunError {
        match self.process.cancel(Some(&error)) {
            Ok(()) => error,
            Err(cleanup) => crate::runtime::process::with_cleanup_error(error, cleanup),
        }
    }

    fn finish(
        &mut self,
        evaluator: &mut Evaluator,
        error: Option<super::RunError>,
    ) -> Option<super::RunError> {
        if !self.finished {
            evaluator.live_process_streams -= 1;
        }
        self.finished = true;
        evaluator.untrack_process_group(self.process.process_group());
        let end = self.process.end(error);
        evaluator.profile_opaque("external-stream", self.span, self.profile_start.take(), true);
        if let Some(status) = &end.status {
            evaluator.last_status = Some(status.clone());
        }
        if let Some(trace) = self.trace.take() {
            evaluator.event_stack.push(trace);
            evaluator.trace_process_run_end(self.span, &end);
        }
        end.error
    }
}

impl crate::runtime::value::ScriptStream for ProcessProducer {
    fn validate_item(&self, _value: &super::Value, _span: Span) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn visit_retained_values(
        &self,
        _visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) {
    }
    fn finished(&self) -> bool {
        self.finished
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
    fn cancel(&mut self, evaluator: &mut Evaluator, span: Span) -> Result<(), RuntimeError> {
        let error = self.process.cancel(None).err().unwrap_or_else(|| {
            super::RunError::new("canceled", "process stream canceled")
        });
        let failed = error.kind != "canceled";
        let error = error.with_span(self.span);
        let final_error = self.finish(evaluator, Some(error.clone())).unwrap_or(error);
        if failed {
            Err(Self::checked_process_error(final_error, span))
        } else {
            Ok(())
        }
    }
    fn poll(
        &mut self,
        evaluator: &mut Evaluator,
        span: Span,
    ) -> Result<ScriptStreamStep, RuntimeError> {
        if self.finished {
            return Ok(ScriptStreamStep::Finished);
        }
        if let Some(error) = self.completion_error.take() {
            let error = self.cancel_with_error(error);
            let error = self.finish(evaluator, Some(error.clone())).unwrap_or(error);
            return Err(Self::checked_process_error(error, span));
        }
        loop {
            if self.text
                && let Some(index) = self.pending.iter().position(|byte| *byte == b'\n')
            {
                let mut line = self.pending.drain(..=index).collect::<Vec<_>>();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return self.decoded_line(line, evaluator, span);
            }
            let mut waited_ns = 0;
            let measure = evaluator.profile.is_some();
            let next = self.process.next(evaluator, measure.then_some(&mut waited_ns));
            if let Some(profile) = &mut evaluator.profile {
                profile.opaque("stream-pull", Some(self.span), waited_ns, false);
            }
            match next {
                Ok(Some(bytes)) => {
                    if self.text {
                        self.pending.extend(bytes);
                    } else {
                        return Ok(ScriptStreamStep::Yielded(super::Value::Bytes(bytes)));
                    }
                }
                Ok(None) => {
                    let final_row = if self.text && !self.pending.is_empty() {
                        let bytes = std::mem::take(&mut self.pending);
                        Some(self.decoded_line(bytes, evaluator, span)?)
                    } else {
                        None
                    };
                    let _ = self.finish(evaluator, None);
                    return Ok(final_row.unwrap_or(ScriptStreamStep::Finished));
                }
                Err(error) => {
                    let error = error.with_span(self.span);
                    if self.text && !self.pending.is_empty() && error.status.is_some() {
                        let bytes = std::mem::take(&mut self.pending);
                        let row = self.decoded_line(bytes, evaluator, span)?;
                        self.completion_error = Some(error);
                        return Ok(row);
                    }
                    let error = self.cancel_with_error(error);
                    let error = self.finish(evaluator, Some(error.clone())).unwrap_or(error);
                    return Err(Self::checked_process_error(error, span));
                }
            }
        }
    }
}

impl Evaluator {
    pub(super) fn start_policy_process_stream(
        &mut self,
        invocation: &super::ProcessInvocation,
        text: bool,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let profile_start = self.profile.as_ref().map(|_| std::time::Instant::now());
        self.trace_process_run_start(span, invocation);
        let trace = if self.trace_enabled {
            self.event_stack.pop()
        } else {
            None
        };
        let process = match crate::runtime::process::ProcessStream::start(invocation, self) {
            Ok(process) => process,
            Err(error) => {
                self.profile_opaque("external-stream", span, profile_start, true);
                if let Some(trace) = trace {
                    self.event_stack.push(trace);
                }
                self.trace_process_run_end(
                    span,
                    &super::ProcessEnd {
                        pid: None,
                        status: error.status.as_deref().cloned(),
                        error: Some(error.clone()),
                    },
                );
                self.launch_abort(&error, span)?;
                return Ok(super::lowered_process_run_error(error.with_span(span)));
            }
        };
        self.track_process_group_with_identity(
            process.process_group(),
            process.timed_child_identity(),
        );
        self.live_process_streams += 1;
        let state = ScriptStreamState::new(ProcessProducer {
            process,
            text,
            pending: Vec::new(),
            completion_error: None,
            finished: false,
            trace,
            profile_start,
            span,
        });
        Ok(LoweredValue::ResultOk(Box::new(LoweredValue::Stream(
            Box::new(StreamValue::from_script(state)),
        ))))
    }
}
