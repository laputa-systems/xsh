use super::pipeline::{ParMapWorkerOwnership, WorkerOutput, par_map_item_failed};
use super::serial_pipeline::ParMapCallback;
use super::{
    Arc, Evaluator, FullExecution, LoweredValue, ParMapItemOutcome, RuntimeError, Span,
    StmtFlow, StreamValue, TraceKind, Traceback, lowered_value_from_runtime_any,
};
use crate::runtime::eval::indexed::full::PreparedInvocationBindings;
use crate::trace::TraceEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

impl Evaluator {
    pub(in crate::runtime::eval) fn eval_lowered_queue_method(
        &mut self,
        receiver: LoweredValue,
        name: &str,
        mut values: Vec<LoweredValue>,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        match (name, receiver) {
            ("to_queue", receiver) if values.is_empty() => {
                let items = match receiver.materialize_list() {
                    LoweredValue::List(items) => items,
                    LoweredValue::SharedList(items) => (*items).clone(),
                    other => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("to_queue expected List, found {}", other.type_name()),
                        )
                        .with_span(span));
                    }
                };
                let items = items.into_iter().map(LoweredValue::into_value).collect();
                let mut queue = StreamValue::from_queue(items);
                self.register_returned_stream(&mut queue, span)?;
                Ok(LoweredValue::Stream(Box::new(queue)))
            }
            ("push", LoweredValue::Stream(stream)) if values.len() == 1 => {
                let item = values.pop().expect("checked value length");
                self.push_lowered_queue(&stream, item, span)?;
                Ok(LoweredValue::Unit)
            }
            (name, receiver) => Err(RuntimeError::new(
                "unsupported-call",
                format!("unknown queue method `{name}` on {}", receiver.type_name()),
            )
            .with_span(span)),
        }
    }

    fn push_lowered_queue(
        &mut self,
        stream: &StreamValue,
        item: LoweredValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if let Err(error) = self.validate_stream_owner(stream, span) {
            if self.par_map_depth() > 0 {
                return Err(RuntimeError::new(
                    "par-map-captured-write",
                    "a par-map callback cannot push to a queue its caller owns",
                )
                .with_span(span));
            }
            return Err(error);
        }
        stream.queue_push(item.into_value(), span)
    }
}

pub(in crate::runtime::eval) fn is_queue_method(receiver: &LoweredValue, name: &str, arguments: usize) -> bool {
    match receiver {
        LoweredValue::List(_) | LoweredValue::SharedList(_) => name == "to_queue" && arguments == 0,
        LoweredValue::Stream(_) => name == "push" && arguments == 1,
        _ => false,
    }
}

pub(super) enum WorkListStep {
    Item(LoweredValue),
    Drained,
    Failed { item_index: usize, error: RuntimeError },
    Left(Box<CallbackFlow>),
}

pub(super) struct CallbackFlow {
    pub(super) flow: StmtFlow,
    pub(super) traceback: Option<Traceback>,
}

struct WorkListCompletion {
    item_index: usize,
    outcome: ParMapItemOutcome,
    output: WorkerOutput,
    trace: (Vec<TraceEvent>, u64),
    ownership: ParMapWorkerOwnership,
}

struct RunningItem {
    item_index: usize,
    worker: JoinHandle<WorkListCompletion>,
}

pub(super) struct WorkList {
    queue: StreamValue,
    callback: ParMapCallback,
    execution: FullExecution<'static>,
    applications: PreparedInvocationBindings,
    jobs: usize,
    span: Span,
    dispatched: usize,
    running: Vec<RunningItem>,
    finished: mpsc::Receiver<usize>,
    notify: mpsc::SyncSender<usize>,
    stopped: Arc<AtomicBool>,
    abandoned: Arc<AtomicBool>,
}

impl WorkList {
    pub(super) fn new(
        queue: StreamValue,
        callback: ParMapCallback,
        execution: FullExecution<'static>,
        applications: PreparedInvocationBindings,
        jobs: usize,
        span: Span,
    ) -> Self {
        let (notify, finished) = mpsc::sync_channel(jobs);
        Self {
            queue,
            callback,
            execution,
            applications,
            jobs,
            span,
            dispatched: 0,
            running: Vec::with_capacity(jobs),
            finished,
            notify,
            stopped: Arc::new(AtomicBool::new(false)),
            abandoned: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(super) fn queue(&self) -> &StreamValue {
        &self.queue
    }

    pub(super) fn queue_mut(&mut self) -> &mut StreamValue {
        &mut self.queue
    }

    pub(super) fn advance(
        &mut self,
        evaluator: &mut Evaluator,
        slots: &[LoweredValue],
    ) -> Result<WorkListStep, RuntimeError> {
        if let Err(error) = self.dispatch(evaluator, slots) {
            self.abandon(evaluator);
            return Err(error);
        }
        if self.running.is_empty() {
            self.queue.next_live(self.span)?;
            return Ok(WorkListStep::Drained);
        }
        loop {
            let completion = match self.receive(evaluator) {
                Ok(completion) => completion,
                Err(error) => {
                    self.abandon(evaluator);
                    return Err(error);
                }
            };
            let item_index = completion.item_index;
            let ParMapItemOutcome { result, flow, traceback, interrupted } =
                self.adopt(evaluator, completion);
            if interrupted && (result.is_err() || flow.is_some()) {
                if self.running.is_empty() {
                    return Err(RuntimeError::new(
                        "par-map",
                        "an item was stopped without a failure",
                    )
                    .with_span(self.span));
                }
                continue;
            }
            let failed = par_map_item_failed(&result, flow.as_ref());
            if failed {
                self.abandoned.store(true, Ordering::Relaxed);
            }
            return Ok(match (result, flow) {
                (Ok(value), None) => WorkListStep::Item(value),
                (Err(error), _) => {
                    self.join(evaluator);
                    WorkListStep::Failed { item_index, error }
                }
                (Ok(_), Some(flow)) => {
                    self.join(evaluator);
                    WorkListStep::Left(Box::new(CallbackFlow { flow, traceback }))
                }
            });
        }
    }

    pub(super) fn abandon(&mut self, evaluator: &mut Evaluator) {
        self.abandoned.store(true, Ordering::Relaxed);
        self.join(evaluator);
    }

    fn join(&mut self, evaluator: &mut Evaluator) {
        self.stopped.store(true, Ordering::Relaxed);
        let mut panic = None;
        for item in std::mem::take(&mut self.running) {
            match item.worker.join() {
                Ok(completion) => {
                    self.adopt(evaluator, completion);
                }
                Err(payload) => {
                    self.abandoned.store(true, Ordering::Relaxed);
                    panic.get_or_insert(payload);
                }
            }
        }
        if let Some(payload) = panic {
            std::panic::resume_unwind(payload);
        }
    }

    fn dispatch(&mut self, evaluator: &mut Evaluator, slots: &[LoweredValue]) -> Result<(), RuntimeError> {
        let mut shared = None;
        while self.running.len() < self.jobs && !self.stopped.load(Ordering::Relaxed) {
            let Some(item) = self.queue.queue_take(self.span)? else {
                break;
            };
            let item = lowered_value_from_runtime_any(&item).ok_or_else(|| {
                RuntimeError::new(
                    "type-error",
                    format!("queue held unsupported {}", item.type_name()),
                )
                .with_span(self.span)
            })?;
            let shared = shared.get_or_insert_with(|| evaluator.lowered_shared_state());
            let worker = self.spawn(evaluator, Arc::clone(shared), slots.to_vec(), item)?;
            self.running.push(RunningItem { item_index: self.dispatched, worker });
            self.dispatched += 1;
        }
        Ok(())
    }

    fn spawn(
        &self,
        evaluator: &Evaluator,
        shared: Arc<crate::runtime::eval::LoweredSharedState>,
        mut slots: Vec<LoweredValue>,
        item: LoweredValue,
    ) -> Result<JoinHandle<WorkListCompletion>, RuntimeError> {
        let item_index = self.dispatched;
        let symbols = self.execution.program().symbol_owner().clone();
        let execution = self.execution.thread_local();
        let applications = self.applications.clone();
        let callback = self.callback;
        let span = self.span;
        let call_stack = evaluator.call_stack.clone();
        let tracing = evaluator.trace_enabled;
        let trace_limit = evaluator.trace_limit;
        let stopped = Arc::clone(&self.stopped);
        let abandoned = Arc::clone(&self.abandoned);
        let notify = self.notify.clone();
        std::thread::Builder::new()
            .stack_size(super::super::super::debug_test_eval_stack_size(12 * 1024 * 1024))
            .spawn(move || {
                let _symbols = symbols.enter();
                let mut worker = Evaluator::new_lowered_worker(&shared);
                worker.obey_stage_abandonment(Arc::clone(&abandoned));
                worker.call_stack = call_stack;
                worker.trace_enabled = tracing;
                worker.trace_limit = trace_limit;
                if tracing {
                    worker.trace_lowered_parallel_job(TraceKind::ParallelJobStart, "par-map", item_index, None, span);
                }
                let result = worker.eval_indexed_par_map_item(
                    &execution,
                    &applications,
                    callback,
                    &mut slots,
                    item,
                    span,
                );
                if tracing {
                    worker.trace_lowered_parallel_job(TraceKind::ParallelJobEnd, "par-map", item_index, None, span);
                }
                let flow = worker.pending_value_block_flow.take();
                let traceback = worker.pending_traceback.take();
                let interrupted = worker.take_stage_stop_observed();
                if result.is_err() || flow.is_some() {
                    stopped.store(true, Ordering::Relaxed);
                }
                if par_map_item_failed(&result, flow.as_ref()) {
                    abandoned.store(true, Ordering::Relaxed);
                }
                if let Some(error) = worker.finish_owned_resources() {
                    worker.report_cleanup_error(&error, span);
                }
                let completion = WorkListCompletion {
                    item_index,
                    outcome: ParMapItemOutcome { result, flow, traceback, interrupted },
                    output: WorkerOutput::take(&mut worker),
                    trace: (std::mem::take(&mut worker.trace_events), worker.trace_dropped_events),
                    ownership: ParMapWorkerOwnership::capture(&worker),
                };
                // A full or closed channel only delays the owner, which also
                // polls for finished workers.
                let _ = notify.try_send(item_index);
                completion
            })
            .map_err(|error| {
                RuntimeError::new("par-map", format!("could not start a worker: {error}"))
                    .with_span(span)
            })
    }

    fn receive(&mut self, evaluator: &mut Evaluator) -> Result<WorkListCompletion, RuntimeError> {
        loop {
            let finished = match self.finished.recv_timeout(Duration::from_millis(1)) {
                Ok(item_index) => self.running.iter().position(|item| item.item_index == item_index),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.running.iter().position(|item| item.worker.is_finished())
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    unreachable!("the work list holds a sender")
                }
            };
            if let Some(position) = finished {
                let item = self.running.swap_remove(position);
                return Ok(item.worker.join().unwrap_or_else(|payload| std::panic::resume_unwind(payload)));
            }
            evaluator.service_pending_signal(self.span)?;
            if evaluator.shutting_down() {
                return Err(RuntimeError::abort(
                    evaluator.signal_state.shutdown_status.unwrap_or(3),
                    evaluator.signal_state.shutdown_force,
                )
                .with_span(self.span));
            }
        }
    }

    fn adopt(&mut self, evaluator: &mut Evaluator, completion: WorkListCompletion) -> ParMapItemOutcome {
        let WorkListCompletion { outcome, output, trace, ownership, .. } = completion;
        output.adopt(evaluator);
        evaluator.adopt_worker_trace(trace.0, trace.1);
        if evaluator.adopt_par_map_worker_ownership(&ownership) {
            evaluator.binding_keys_revision = evaluator.binding_keys_revision.wrapping_add(1);
        }
        evaluator.prune_binding_values();
        outcome
    }
}

impl Drop for WorkList {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.abandoned.store(true, Ordering::Relaxed);
        for item in self.running.drain(..) {
            if let Err(panic) = item.worker.join()
                && !std::thread::panicking()
            {
                std::panic::resume_unwind(panic);
            }
        }
    }
}
