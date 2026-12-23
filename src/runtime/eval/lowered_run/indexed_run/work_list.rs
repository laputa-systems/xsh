use crate::runtime::eval::{LoweredSharedState, TracebackFrame};
use super::pipeline::{ParMapWorkerOwnership, WorkerOutput, par_map_item_failed};
use super::serial_pipeline::ParMapCallback;
use super::{
    Arc, Evaluator, FullExecution, LoweredValue, ParMapItemOutcome, RuntimeError, Span,
    StmtFlow, StreamValue, TraceKind, Traceback, lowered_value_from_runtime_any,
};
use crate::runtime::eval::indexed::full::PreparedInvocationBindings;
use crate::runtime::eval::profile::{ProfileState, WorkListProfilePath};
use crate::trace::TraceEvent;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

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
    profile: Option<Box<ProfileState>>,
    ownership: ParMapWorkerOwnership,
}

/// One item handed to a worker, with what its evaluator starts from.
struct WorkListJob {
    item_index: usize,
    shared: Arc<LoweredSharedState>,
    slots: Vec<LoweredValue>,
    item: LoweredValue,
    call_stack: Vec<TracebackFrame>,
    tracing: bool,
    coverage_tracing: bool,
    trace_limit: Option<usize>,
    profiling: bool,
}

/// What every worker of one list needs for any item.
struct WorkListTask {
    execution: FullExecution<'static>,
    applications: PreparedInvocationBindings,
    callback: ParMapCallback,
    span: Span,
    stopped: Arc<AtomicBool>,
    abandoned: Arc<AtomicBool>,
}

/// A thread that runs one item at a time until its job channel closes.
struct Worker {
    jobs: mpsc::Sender<WorkListJob>,
    thread: JoinHandle<()>,
}

type Finished = (usize, std::thread::Result<WorkListCompletion>);

pub(super) struct WorkList {
    queue: StreamValue,
    callback: ParMapCallback,
    execution: FullExecution<'static>,
    applications: PreparedInvocationBindings,
    jobs: usize,
    span: Span,
    dispatched: usize,
    profile_path: Option<WorkListProfilePath>,
    workers: Vec<Worker>,
    idle: Vec<usize>,
    finished: mpsc::Receiver<Finished>,
    notify: mpsc::Sender<Finished>,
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
        profile_path: Option<WorkListProfilePath>,
    ) -> Self {
        let (notify, finished) = mpsc::channel();
        Self {
            queue,
            callback,
            execution,
            applications,
            jobs,
            span,
            dispatched: 0,
            profile_path,
            workers: Vec::new(),
            idle: Vec::new(),
            finished,
            notify,
            stopped: Arc::new(AtomicBool::new(false)),
            abandoned: Arc::new(AtomicBool::new(false)),
        }
    }

    fn running(&self) -> usize {
        self.workers.len() - self.idle.len()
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
        if self.running() == 0 {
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
                if self.running() == 0 {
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
        while self.running() > 0 {
            let (worker, completion) = self.finished.recv().expect("the work list holds a sender");
            self.idle.push(worker);
            match completion {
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
        while self.running() < self.jobs && !self.stopped.load(Ordering::Relaxed) {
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
            let worker = match self.idle.pop() {
                Some(worker) => worker,
                None => self.spawn()?,
            };
            let job = WorkListJob {
                item_index: self.dispatched,
                shared: Arc::clone(shared),
                slots: slots.to_vec(),
                item,
                call_stack: evaluator.call_stack.clone(),
                tracing: evaluator.trace_enabled,
                coverage_tracing: evaluator.coverage_trace.is_some(),
                trace_limit: evaluator.trace_limit,
                profiling: self.profile_path.is_some(),
            };
            self.workers[worker].jobs.send(job).expect("a worker runs until its list is dropped");
            self.dispatched += 1;
        }
        Ok(())
    }

    /// Start a worker, which counts as running until it is sent an item.
    fn spawn(&mut self) -> Result<usize, RuntimeError> {
        let worker = self.workers.len();
        let symbols = self.execution.program().symbol_owner().clone();
        let task = WorkListTask {
            execution: self.execution.thread_local(),
            applications: self.applications.clone(),
            callback: self.callback,
            span: self.span,
            stopped: Arc::clone(&self.stopped),
            abandoned: Arc::clone(&self.abandoned),
        };
        let notify = self.notify.clone();
        let (jobs, next) = mpsc::channel::<WorkListJob>();
        let thread = std::thread::Builder::new()
            .stack_size(super::super::super::debug_test_eval_stack_size(12 * 1024 * 1024))
            .spawn(move || {
                let _symbols = symbols.enter();
                for job in next {
                    let completion = std::panic::catch_unwind(AssertUnwindSafe(|| task.perform(job)));
                    if notify.send((worker, completion)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| {
                RuntimeError::new("par-map", format!("could not start a worker: {error}"))
                    .with_span(self.span)
            })?;
        self.workers.push(Worker { jobs, thread });
        Ok(worker)
    }

    fn receive(&mut self, evaluator: &mut Evaluator) -> Result<WorkListCompletion, RuntimeError> {
        let since = std::time::Instant::now();
        loop {
            match self.finished.recv_timeout(evaluator.worker_wait(since)) {
                Ok((worker, completion)) => {
                    self.idle.push(worker);
                    return Ok(completion.unwrap_or_else(|payload| std::panic::resume_unwind(payload)));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    unreachable!("the work list holds a sender")
                }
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
        let WorkListCompletion { outcome, output, trace, profile, ownership, .. } = completion;
        output.adopt(evaluator);
        evaluator.adopt_worker_trace(trace.0, trace.1);
        if let (Some(parent), Some(path), Some(worker)) = (&mut evaluator.profile, self.profile_path, profile) {
            parent.merge_work_list_item(*worker, path);
        }
        if evaluator.adopt_par_map_worker_ownership(&ownership) {
            evaluator.binding_keys_revision = evaluator.binding_keys_revision.wrapping_add(1);
        }
        evaluator.prune_binding_values();
        outcome
    }
}

impl WorkListTask {
    fn perform(&self, job: WorkListJob) -> WorkListCompletion {
        let WorkListJob { item_index, shared, mut slots, item, call_stack, tracing, coverage_tracing, trace_limit, profiling } = job;
        let _allocation_stage = profiling.then(crate::mem_track::begin_worker_stage);
        let mut worker = Evaluator::new_lowered_worker(&shared);
        worker.obey_stage_abandonment(Arc::clone(&self.abandoned));
        worker.call_stack = call_stack;
        worker.trace_enabled = tracing;
        worker.coverage_trace = coverage_tracing.then(Box::default);
        worker.trace_limit = trace_limit;
        if profiling { worker.profile = Some(Box::default()); }
        if tracing {
            worker.trace_lowered_parallel_job(TraceKind::ParallelJobStart, "par-map", item_index, None, self.span);
        }
        let result = worker.eval_indexed_par_map_item(
            &self.execution,
            &self.applications,
            self.callback,
            &mut slots,
            item,
            self.span,
        );
        if tracing {
            worker.trace_lowered_parallel_job(TraceKind::ParallelJobEnd, "par-map", item_index, None, self.span);
        }
        let flow = worker.pending_value_block_flow.take();
        let traceback = worker.pending_traceback.take();
        let interrupted = worker.take_stage_stop_observed();
        if result.is_err() || flow.is_some() {
            self.stopped.store(true, Ordering::Relaxed);
        }
        if par_map_item_failed(&result, flow.as_ref()) {
            self.abandoned.store(true, Ordering::Relaxed);
        }
        if let Some(error) = worker.finish_owned_resources() {
            worker.report_cleanup_error(&error, self.span);
        }
        WorkListCompletion {
            item_index,
            outcome: ParMapItemOutcome { result, flow, traceback, interrupted },
            output: WorkerOutput::take(&mut worker),
            trace: (worker.take_observation_events(), worker.trace_dropped_events),
            profile: worker.profile.take(),
            ownership: ParMapWorkerOwnership::capture(&worker),
        }
    }
}

impl Drop for WorkList {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.abandoned.store(true, Ordering::Relaxed);
        for Worker { jobs, thread } in self.workers.drain(..) {
            drop(jobs);
            let _ = thread.join();
        }
        for (_, completion) in self.finished.try_iter() {
            if let Err(panic) = completion
                && !std::thread::panicking()
            {
                std::panic::resume_unwind(panic);
            }
        }
    }
}
