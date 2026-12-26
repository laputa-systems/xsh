use super::{
    Evaluator, Arc, BTreeMap, CancellationPolicy, ChildWaitOutcome, ControlFlow, Duration, Instant,
    LoweredValue, NativeArgumentValues, ProcessInvocation, RunError, RuntimeError, RuntimeOp, Span,
    SpawnOptions, display_spawn_argv, lowered_command_arg, lowered_duration_arg,
    lowered_int_arg, lowered_int_list_arg, lowered_optional_int_arg, lowered_process_handle_list_arg, lowered_process_run_error,
    lowered_process_wait_any_record,
    lowered_result_err_value, lowered_result_ok, lowered_str_arg_owned, lowered_timeout_elapsed,
    lowered_bool_arg_or, lowered_path_arg, lowered_path_list_arg, path_value_from_pathbuf, poll_managed, resolve_executable, run_error_to_runtime, spawn_command_with_policy,
};
use crate::runtime::process::{
    CAPTURE_LIMIT, CancellationDecision, DUPLEX_CHUNK, DuplexOutput, LineStep, PipeStep, WAIT_POLL, await_child_exit,
    cancel_managed, drain_signal_wake, open_child_exit_fd, run_capture_with_limit, signal_wake_reader,
    spawn_duplex_child, with_cleanup_error,
};
use crate::runtime::confinement::TcpAccess;
use crate::runtime::credentials::Credentials;
use crate::runtime::value::{ConfinementPlan, ProcessHandleValue};
use crate::trace::{TraceKind, TracePayload};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use std::os::fd::{BorrowedFd, OwnedFd};

pub(super) fn parse_child_umask(mask: Option<i64>) -> Result<Option<u16>, RunError> {
    let Some(mask) = mask else { return Ok(None) };
    let mask = u16::try_from(mask).ok().filter(|mask| *mask <= 0o777).ok_or_else(|| {
        RunError::new("spawn", "umask must be in 0..=0o777")
    })?;
    Ok(Some(mask))
}

pub(super) fn with_cgroup(mut values: NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
    const OP: &str = "process.with_cgroup";
    let path = lowered_path_arg(values.remove(1), OP, span)?;
    let mut plan = lowered_command_arg(values.remove(0), OP, span)?;
    plan.cgroup = Some(path);
    Ok(LoweredValue::Command(Box::new(plan)))
}

pub(super) fn with_confinement(mut values: NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
    const OP: &str = "process.with_confinement";
    let tcp = if lowered_bool_arg_or(values.pop(), false, OP, span)? { TcpAccess::Allowed } else { TcpAccess::Denied };
    let write = lowered_path_list_arg(values.remove(2), OP, span)?;
    let read = lowered_path_list_arg(values.remove(1), OP, span)?;
    let mut plan = lowered_command_arg(values.remove(0), OP, span)?;
    plan.confinement = Some(ConfinementPlan { read, write, tcp });
    Ok(LoweredValue::Command(Box::new(plan)))
}

pub(super) fn with_credentials(mut values: NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
    const OP: &str = "process.with_credentials";
    let identity = |id: i64| u32::try_from(id).ok().filter(|id| *id != u32::MAX);
    let groups = lowered_int_list_arg(values.pop(), OP, span)?;
    let gid = lowered_int_arg(values.pop(), OP, span)?;
    let uid = lowered_int_arg(values.pop(), OP, span)?;
    let mut plan = lowered_command_arg(values.remove(0), OP, span)?;
    let (Some(uid), Some(gid), Some(groups)) =
        (identity(uid), identity(gid), groups.into_iter().map(identity).collect::<Option<Arc<[u32]>>>())
    else {
        return Ok(lowered_result_err_value(
            RuntimeError::new("process-credentials", "uid, gid and groups must be between 0 and 4294967294").with_span(span),
        ));
    };
    plan.credentials = Some(Credentials { uid, gid, groups });
    Ok(lowered_result_ok(LoweredValue::Command(Box::new(plan))))
}

impl Evaluator {
    pub(super) fn eval_process_capture(
        &mut self,
        mut values: NativeArgumentValues,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        const OP: &str = "process.capture";
        let refused = |message: &str| Ok(lowered_process_run_error(RunError::new("spawn", message).with_span(span)));
        let limit = match lowered_optional_int_arg(values.get(1), OP, span)?.map(usize::try_from) {
            None => CAPTURE_LIMIT,
            Some(Ok(limit)) => limit,
            Some(Err(_)) => return refused("max_output must not be negative"),
        };
        let address_space = match lowered_optional_int_arg(values.get(2), OP, span)? {
            None => None,
            Some(_) if !cfg!(target_os = "linux") => return refused("address_space requires Linux"),
            Some(bytes) => match u64::try_from(bytes) {
                Ok(bytes) if bytes > 0 => Some(bytes),
                _ => return refused("address_space must be positive"),
            },
        };
        let plan = lowered_command_arg(values.remove(0), OP, span)?;
        let mut invocation = self.invocation_from_command_plan(&plan, span)?;
        invocation.address_space = address_space;
        let profile_wait = self.profile.as_ref().map(|_| Instant::now());
        self.trace_process_run_start(span, &invocation);
        let captured = run_capture_with_limit(&invocation, limit, self);
        self.profile_opaque("external-command", span, profile_wait, false);
        let output = match captured {
            Ok(output) => output,
            Err(error) => return self.failed_process_invocation(error, span),
        };
        let status = output.end.status.clone().expect("completed process has status");
        self.last_status = Some(status.clone());
        self.trace_process_run_end(span, &output.end);
        Ok(lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from("status"), LoweredValue::Status(Box::new(status))),
            (Arc::from("stdout"), LoweredValue::Bytes(output.stdout.into())),
            (Arc::from("stderr"), LoweredValue::Bytes(output.stderr.into())),
        ])))))
    }

    pub(super) fn eval_lowered_process_which_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            // A Path names the program by its native bytes; text is
            // UTF-8.
            let name = match values.pop() {
                Some(LoweredValue::Path(path)) => path.bytes,
                value => lowered_str_arg_owned(value, "", "process.which", span)?.into_bytes(),
            };
            if name.is_empty() || name.contains(&0) {
                lowered_result_err_value(
                    RuntimeError::new(
                        "process-which",
                        "command name cannot be empty or contain NUL",
                    )
                    .with_span(span),
                )
            } else {
                let invocation = ProcessInvocation {
                    argv0: name.clone(),
                    target: name,
                    argv: Vec::new(),
                    cwd: self.cwd.clone(),
                    env: self.env.snapshot_clone(),
                    env_overlay: BTreeMap::new(),
                    redirections: Vec::new(),
                    timeout: None,
                    cpu_max: None,
                    child_umask: None,
                    address_space: None,
                    cgroup: None, credentials: None,
                    accepted_exit_codes: None,
                    namespaces: None,
                    confinement: None,
                    rooted_executable: None,
                };
                match resolve_executable(&invocation)
                    .map_err(|error| run_error_to_runtime(error, span))
                    .and_then(|path| {
                        path_value_from_pathbuf(path).map_err(|error| error.with_span(span))
                    }) {
                    Ok(path) => lowered_result_ok(LoweredValue::Path(path)),
                    Err(error) => lowered_result_err_value(error),
                }
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_process_spawn_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let mask = lowered_optional_int_arg(values.get(1), "process.spawn", span)?;
            let mask = match parse_child_umask(mask) {
                Ok(mask) => mask,
                Err(error) => return Ok(ControlFlow::Continue(lowered_result_err_value(run_error_to_runtime(error, span)))),
            };
            let plan = lowered_command_arg(values.remove(0), "process.spawn", span)?;
            let mut invocation = self.invocation_from_command_plan(&plan, span)?;
            invocation.child_umask = mask;
            let options = SpawnOptions {
                detach: plan.detach,
                new_session: plan.new_session,
                ignore_hup: plan.ignore_hup,
                same_group: plan.same_group,
            };
            self.flush_shared_stdio();
            match spawn_command_with_policy(&invocation, options, self) {
                Ok(started) => {
                    lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                        (Arc::from("pid"), LoweredValue::Int(started.pid as i64)),
                        (
                            Arc::from("command"),
                            LoweredValue::Str(
                                String::from_utf8_lossy(&started.target).into_owned().into(),
                            ),
                        ),
                        (
                            Arc::from("argv"),
                            LoweredValue::Str(
                                display_spawn_argv(&started.argv0, &started.argv).into(),
                            ),
                        ),
                        (
                            Arc::from("detach"),
                            LoweredValue::Bool(started.options.detach),
                        ),
                        (
                            Arc::from("new_session"),
                            LoweredValue::Bool(started.options.new_session),
                        ),
                        (
                            Arc::from("ignore_hup"),
                            LoweredValue::Bool(started.options.ignore_hup),
                        ),
                    ]))))
                }
                Err(error) => {
                    self.launch_abort(&error, span)?;
                    lowered_result_err_value(run_error_to_runtime(error, span))
                }
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_process_spawn_duplex_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let lifetime = lowered_duration_arg(values.pop(), "process.spawn_duplex", span)?;
        let plan = lowered_command_arg(values.remove(0), "process.spawn_duplex", span)?;
        if plan.detach || plan.same_group || plan.new_session || plan.ignore_hup {
            return Ok(ControlFlow::Continue(lowered_process_run_error(
                RunError::new("spawn-options", "duplex child requires its own managed process group").with_span(span),
            )));
        }
        let invocation = self.invocation_from_command_plan(&plan, span)?;
        self.trace_spawn_start(span, &invocation, false);
        self.flush_shared_stdio();
        let value = match spawn_duplex_child(&invocation, Duration::from_millis(lifetime.millis)) {
            Ok(child) => {
                let handle = self.process_handle_value(child, span);
                self.trace_leaf(TraceKind::SpawnReady, Some(span), None, TracePayload::SpawnReady {
                    handle_id: handle.id,
                    pid: Some(handle.pid as u32),
                });
                lowered_result_ok(LoweredValue::ProcessHandle(Box::new(handle)))
            }
            Err(error) => lowered_process_run_error(error.with_span(span)),
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_duplex_method(
        &mut self, handle: &ProcessHandleValue, method: &str, values: Vec<LoweredValue>, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let error = |kind, text| ControlFlow::Continue(lowered_process_run_error(
            RunError::new(kind, text).with_span(span),
        ));
        if !Arc::ptr_eq(&self.resource_owner, &handle.owner) {
            return Ok(error("unknown", "process handle is no longer live"));
        }
        let writing = method == "write_stdin";
        let closing = method == "close_stdin";
        let by_line = method == "read_stdout_line";
        if (closing && !values.is_empty()) || (!closing && !matches!(values.len(), 1 | 2)) {
            return Err(RuntimeError::new("arity-error", "invalid duplex pipe argument count").with_span(span));
        }
        let mut buffer = Vec::new();
        let mut max_line = 0;
        let mut bytes = &[][..];
        if writing {
            bytes = match &values[0] {
                LoweredValue::Bytes(bytes) => bytes.as_ref(),
                LoweredValue::BytesView(view) => view.as_slice(),
                _ => return Err(RuntimeError::new("type-error", "write_stdin expects Bytes").with_span(span)),
            };
        } else if by_line {
            max_line = match usize::try_from(lowered_int_arg(values.first().cloned(), method, span)?) {
                Ok(max) if max > 0 => max,
                _ => return Ok(error("io", "duplex max_bytes must be positive")),
            };
        } else if !closing {
            let max = lowered_int_arg(values.first().cloned(), method, span)?;
            let Some(max) = usize::try_from(max).ok().filter(|max| (1..=DUPLEX_CHUNK).contains(max)) else {
                return Ok(error("io", "duplex max_bytes must be between 1 and 65536"));
            };
            buffer.resize(max, 0);
        }
        let op_deadline = match values.get(1) {
            None => None,
            Some(timeout) => {
                let timeout = lowered_duration_arg(Some(timeout.clone()), method, span)?;
                let Some(deadline) = Instant::now().checked_add(Duration::from_millis(timeout.millis)) else {
                    return Ok(error("io", "duplex operation timeout is not representable"));
                };
                Some(deadline)
            }
        };

        loop {
            let Some(live) = self.process_handles.get(&handle.id) else {
                return Ok(error("unknown", "process handle is no longer live"));
            };
            if !live.child.is_duplex() {
                return Ok(error("io", "operation requires a duplex process handle"));
            }
            let group = live.child.process_group();
            let deadline = live.child.deadline.expect("duplex lifetime is required");
            if Instant::now() >= deadline {
                let timed_out = RunError::new("timeout", "duplex process lifetime expired");
                return Ok(self.stop_duplex_child(handle.id, timed_out, libc::SIGKILL, Duration::ZERO, span));
            }
            match self.check_process_group(group) {
                CancellationDecision::Continue => self.blocking_wait_abort(span)?,
                CancellationDecision::Forward(signal) => {
                    let canceled = RunError::new("canceled", "duplex process canceled");
                    return Ok(self.stop_duplex_child(handle.id, canceled, signal, Duration::from_millis(150), span));
                }
                CancellationDecision::Escalate(_) => {
                    let canceled = RunError::new("canceled", "duplex process canceled");
                    return Ok(self.stop_duplex_child(handle.id, canceled, libc::SIGKILL, Duration::ZERO, span));
                }
            }
            if Instant::now() >= deadline {
                let timed_out = RunError::new("timeout", "duplex process lifetime expired");
                return Ok(self.stop_duplex_child(handle.id, timed_out, libc::SIGKILL, Duration::ZERO, span));
            }
            let Some(live) = self.process_handles.get_mut(&handle.id) else {
                return Ok(error("unknown", "process handle is no longer live"));
            };
            if closing {
                live.child.close_duplex_stdin();
                return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Unit)));
            }
            let step = if by_line {
                match live.child.step_duplex_read_line(max_line) {
                    Ok(LineStep::Line(line)) => {
                        return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Bytes(line.into()))));
                    }
                    Ok(LineStep::More) => continue,
                    Ok(LineStep::Pending) => Ok(PipeStep::Pending),
                    Ok(LineStep::Eof) => Ok(PipeStep::Eof),
                    Err(error) => Err(error),
                }
            } else if writing {
                live.child.step_duplex_write(bytes)
            } else {
                let channel = if method == "read_stdout" { DuplexOutput::Stdout } else { DuplexOutput::Stderr };
                live.child.step_duplex_read(channel, &mut buffer)
            };
            match step {
                Ok(PipeStep::Progress(count)) => {
                    let value = if writing { LoweredValue::Int(count as i64) } else {
                        buffer.truncate(count);
                        LoweredValue::Bytes(buffer.into())
                    };
                    return Ok(ControlFlow::Continue(lowered_result_ok(value)));
                }
                Ok(PipeStep::Eof) => return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Null))),
                Ok(PipeStep::Pending) => {}
                Err(error) => return Ok(ControlFlow::Continue(lowered_process_run_error(error.with_span(span)))),
            }
            let now = Instant::now();
            if op_deadline.is_some_and(|limit| now >= limit && limit < deadline) {
                return Ok(error("timeout", "duplex pipe operation timed out"));
            }
            let until = op_deadline.map_or(deadline, |limit| limit.min(deadline));
            let tick = until.saturating_duration_since(now).min(WAIT_POLL);
            if !tick.is_zero() {
                std::thread::sleep(tick);
            }
        }
    }

    fn stop_duplex_child(
        &mut self, id: u64, mut error: RunError, signal: i32, grace: Duration, span: Span,
    ) -> ControlFlow<LoweredValue, LoweredValue> {
        if let Some(live) = self.take_process_handle(&id) {
            let group = live.child.process_group();
            match cancel_managed(live.child, signal, grace) {
                Ok(Some(status)) => {
                    self.last_status = Some(status.clone());
                    error = error.with_status(status);
                }
                Ok(None) => {}
                Err(cleanup) => error = with_cleanup_error(error, cleanup),
            }
            self.process_group_finished(group);
        }
        ControlFlow::Continue(lowered_process_run_error(error.with_span(span)))
    }

    pub(super) fn eval_lowered_process_wait_any_values(
        &mut self, op: RuntimeOp, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let deadline = if op == RuntimeOp::ProcessWaitTimeout {
            let timeout = lowered_duration_arg(values.pop(), "process.wait_timeout", span)?;
            Some(Instant::now() + Duration::from_millis(timeout.millis))
        } else {
            None
        };
        let handles = match lowered_process_handle_list_arg(
            values.pop().expect("checked value length"),
            "process.wait_any",
            span,
            &self.resource_owner,
        )? {
            Ok(handles) => handles,
            Err(error) => {
                return Ok(ControlFlow::Continue(lowered_process_run_error(error)));
            }
        };

        if handles.iter().any(|handle| self.process_handles.get(&handle.id).is_some_and(|live| live.child.is_duplex())) {
            return Ok(ControlFlow::Continue(lowered_process_run_error(
                RunError::new("wait", "duplex process handles require ordinary wait").with_span(span),
            )));
        }
        let exit_fds = self.exit_fds(handles.iter().map(|handle| handle.id));
        loop {
            for (index, handle) in handles.iter().enumerate() {
                let Some(live) = self.process_handles.get_mut(&handle.id) else {
                    return Ok(ControlFlow::Continue(lowered_process_run_error(
                        RunError::new("unknown", "process handle is no longer live")
                            .with_span(span),
                    )));
                };
                match poll_managed(&mut live.child) {
                    Ok(
                        ChildWaitOutcome::Exited(status)
                        | ChildWaitOutcome::Signaled(status),
                    ) => {
                        let validation_error = live.child.completion_error(&status);
                        let pid = live.child.pid;
                        let group = live.child.process_group();
                        let _ = live;
                        self.take_process_handle(&handle.id);
                        <Self as CancellationPolicy>::process_group_finished(self, group);
                        self.last_status = Some(status.clone());
                        if let Some(error) = validation_error {
                            return Ok(ControlFlow::Continue(lowered_process_run_error(
                                error.with_span(span),
                            )));
                        }
                        return Ok(ControlFlow::Continue(lowered_result_ok(
                            lowered_process_wait_any_record(index, pid, status),
                        )));
                    }
                    Ok(
                        ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning,
                    ) => {
                        if lowered_timeout_elapsed(live.child.deadline) {
                            live.child.process_group().kill();
                        }
                    }
                    Err(error) => {
                        return Ok(ControlFlow::Continue(lowered_process_run_error(
                            error.with_span(span),
                        )));
                    }
                }
            }

            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Null)));
            }
            self.await_exit_or_stop(exit_fds.as_deref(), deadline, span)?;
        }
    }

    pub(super) fn eval_lowered_process_wait_ready_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let handles = match lowered_process_handle_list_arg(
            values.pop().expect("checked value length"),
            "process.wait_ready",
            span,
            &self.resource_owner,
        )? {
            Ok(handles) => handles,
            Err(error) => {
                return Ok(ControlFlow::Continue(lowered_process_run_error(error)));
            }
        };

        if handles.iter().any(|handle| self.process_handles.get(&handle.id).is_some_and(|live| live.child.is_duplex())) {
            return Ok(ControlFlow::Continue(lowered_process_run_error(
                RunError::new("wait", "duplex process handles require ordinary wait").with_span(span),
            )));
        }
        let exit_fds = self.exit_fds(handles.iter().map(|handle| handle.id));
        loop {
            let mut completed = Vec::new();
            let mut completed_ids = rustc_hash::FxHashSet::default();

            for (index, handle) in handles.iter().enumerate() {
                let Some(live) = self.process_handles.get_mut(&handle.id) else {
                    return Ok(ControlFlow::Continue(lowered_process_run_error(
                        RunError::new("unknown", "process handle is no longer live")
                            .with_span(span),
                    )));
                };
                match poll_managed(&mut live.child) {
                    Ok(
                        ChildWaitOutcome::Exited(status)
                        | ChildWaitOutcome::Signaled(status),
                    ) => {
                        completed_ids.insert(handle.id);
                        completed.push((
                            index,
                            handle.id,
                            live.child.pid,
                            live.child.process_group(),
                            live.child.completion_error(&status),
                            status,
                        ));
                    }
                    Ok(
                        ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning,
                    ) => {
                        if lowered_timeout_elapsed(live.child.deadline) {
                            live.child.process_group().kill();
                        }
                    }
                    Err(error) => {
                        return Ok(ControlFlow::Continue(lowered_process_run_error(
                            error.with_span(span),
                        )));
                    }
                }
            }

            if !completed.is_empty() {
                let drain_until = Instant::now() + Duration::from_millis(1);

                while completed.len() < handles.len() && Instant::now() < drain_until {
                    let mut drained = false;

                    for (index, handle) in handles.iter().enumerate() {
                        if completed_ids.contains(&handle.id) {
                            continue;
                        }

                        let Some(live) = self.process_handles.get_mut(&handle.id) else {
                            return Ok(ControlFlow::Continue(lowered_process_run_error(
                                RunError::new(
                                    "unknown",
                                    "process handle is no longer live",
                                )
                                .with_span(span),
                            )));
                        };
                        match poll_managed(&mut live.child) {
                            Ok(
                                ChildWaitOutcome::Exited(status)
                                | ChildWaitOutcome::Signaled(status),
                            ) => {
                                completed_ids.insert(handle.id);
                                completed.push((
                                    index,
                                    handle.id,
                                    live.child.pid,
                                    live.child.process_group(),
                                    live.child.completion_error(&status),
                                    status,
                                ));
                                drained = true;
                            }
                            Ok(
                                ChildWaitOutcome::Stopped { .. }
                                | ChildWaitOutcome::StillRunning,
                            ) => {
                                if lowered_timeout_elapsed(live.child.deadline) {
                                    live.child.process_group().kill();
                                }
                            }
                            Err(error) => {
                                return Ok(ControlFlow::Continue(
                                    lowered_process_run_error(error.with_span(span)),
                                ));
                            }
                        }
                    }

                    if !drained {
                        std::thread::sleep(Duration::from_micros(250));
                    }
                }

                let mut values = Vec::with_capacity(completed.len());
                let mut first_error = None;
                for (index, id, pid, group, error, status) in completed {
                    self.take_process_handle(&id);
                    <Self as CancellationPolicy>::process_group_finished(self, group);
                    self.last_status = Some(status.clone());
                    if let Some(error) = error {
                        first_error.get_or_insert(error);
                    }
                    values.push(lowered_process_wait_any_record(index, pid, status));
                }

                if let Some(error) = first_error {
                    return Ok(ControlFlow::Continue(lowered_process_run_error(
                        error.with_span(span),
                    )));
                }
                return Ok(ControlFlow::Continue(lowered_result_ok(
                    LoweredValue::List(values),
                )));
            }

            self.await_exit_or_stop(exit_fds.as_deref(), None, span)?;
        }
    }
}

impl Evaluator {
    /// Waits like `await_any_exit`. A signal, a cancellation or a `within` deadline that arrived ends the wait.
    fn await_exit_or_stop(
        &mut self, exit_fds: Option<&[OwnedFd]>, until: Option<Instant>, span: Span,
    ) -> Result<(), RuntimeError> {
        let wake = self.only_events_end_a_wait().then(signal_wake_reader).and_then(Result::ok);
        self.service_pending_signal(span)?;
        self.blocking_wait_abort(span)?;
        match (exit_fds, wake) {
            (Some(exit_fds), Some(wake)) => await_exit_or_signal(exit_fds, wake, until),
            _ => await_any_exit(exit_fds, until),
        }
        Ok(())
    }

    /// Whether an exit or a signal is all that a wait for children has to notice.
    /// The rest is looked for between short waits: the end of a `within` block or
    /// a parallel stage, a test's cancellation, and a child that this evaluator
    /// still feeds or stops at a deadline.
    fn only_events_end_a_wait(&self) -> bool {
        self.within_deadlines.is_empty()
            && self.stage_abandoned.is_none()
            && self.test_cancellation.is_none()
            && self.process_handles.values().all(|live| live.child.needs_no_service())
    }

    /// One exit descriptor per child, or `None` when some child has none to wait on.
    fn exit_fds(&self, ids: impl Iterator<Item = u64>) -> Option<Vec<OwnedFd>> {
        ids.map(|id| self.process_handles.get(&id).and_then(|live| open_child_exit_fd(live.child.pid))).collect()
    }
}

/// Returns when one of the children exits, a signal arrives or `until` passes.
/// The caller obtains `wake` before it looks for a pending signal, so a signal
/// that arrives after that look ends the wait too.
fn await_exit_or_signal(exit_fds: &[OwnedFd], wake: BorrowedFd<'_>, until: Option<Instant>) {
    let mut descriptors: Vec<PollFd<'_>> = exit_fds.iter().map(|fd| PollFd::new(fd, PollFlags::IN)).collect();
    descriptors.push(PollFd::from_borrowed_fd(wake, PollFlags::IN));
    let timeout = until.and_then(|until| Timespec::try_from(until.saturating_duration_since(Instant::now())).ok());
    match poll(&mut descriptors, timeout.as_ref()) {
        Ok(_) if descriptors.last().is_some_and(|wake| !wake.revents().is_empty()) => drain_signal_wake(),
        Ok(_) | Err(Errno::INTR) => {}
        Err(_) => std::thread::sleep(WAIT_POLL),
    }
}

/// Returns as soon as one of the children exits, so a caller does not learn of it a poll late,
/// or at `until`. Without a descriptor for every child it polls each millisecond instead.
fn await_any_exit(exit_fds: Option<&[OwnedFd]>, until: Option<Instant>) {
    match exit_fds {
        Some(exit_fds) => {
            let limit = until.map_or(WAIT_POLL, |until| until.saturating_duration_since(Instant::now()).min(WAIT_POLL));
            await_child_exit(exit_fds.iter(), limit);
        }
        None => std::thread::sleep(Duration::from_millis(1)),
    }
}
