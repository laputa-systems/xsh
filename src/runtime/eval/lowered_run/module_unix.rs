use super::{
    Evaluator, Arc, BTreeMap, CommandPlan, Duration, Instant, LoweredValue, NativeArgumentValues,
    ProcessStatus, RecordMap, RuntimeError, RuntimeOp, Span, StreamValue, Value, display_spawn_argv,
    lowered_bool_arg_or, lowered_command_arg, lowered_duration_arg, lowered_int_arg,
    lowered_int_arg_or, lowered_int_list_arg, lowered_optional_int_arg, lowered_path_arg, lowered_record_arg,
    lowered_str_arg_owned, lowered_str_list_arg, lowered_value_from_runtime_any, module_error, PathValue,
    pid1_event_record, pid1_shutdown_record, process_module, spawned_child_record,
    unix_fake_tty_attrs, unix_module, unix_require_arg,
};
use crate::runtime::value::ResultValue;
use std::os::unix::fs::OpenOptionsExt;

/// Opens a file a supervised child appends its output to, creating it and its
/// parent directories.
fn open_child_log(path: &std::path::Path, span: Span) -> Result<std::fs::File, RuntimeError> {
    let host_error = |error: std::io::Error| RuntimeError::host("unix-spawn-log", &error).with_span(span);
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(host_error)?;
    }
    std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path).map_err(host_error)
}

fn optional_log_path(value: Option<LoweredValue>, span: Span) -> Result<Option<PathValue>, RuntimeError> {
    match value {
        None | Some(LoweredValue::Null) => Ok(None),
        Some(value) => lowered_path_arg(value, "unix.spawn_process_group_log", span).map(Some),
    }
}

macro_rules! define_unix_call_authority {
    (
        fn eval_unix_call_value(
            &mut $this:ident,
            $op:ident: RuntimeOp,
            $values:ident: NativeArgumentValues,
            $span:ident: Span,
        ) -> Result<Value, RuntimeError>;
        unix_rows {
            first_callable {
                $(
                    $(#[$first_attribute:meta])*
                    callable; $first_pattern:pat $(if $first_guard:expr)? => $first_body:expr $(,)?
                )*
            }
            internal {
                $(
                    $(#[$internal_attribute:meta])*
                    internal; $internal_pattern:pat $(if $internal_guard:expr)? => $internal_body:expr $(,)?
                )*
            }
            callable {
                $(
                    $(#[$callable_attribute:meta])*
                    callable; $callable_pattern:pat $(if $callable_guard:expr)? => $callable_body:expr $(,)?
                )*
            }
            fallback {
                $(
                    $(#[$fallback_attribute:meta])*
                    fallback; $fallback_pattern:pat $(if $fallback_guard:expr)? => $fallback_body:expr $(,)?
                )*
            }
        }
    ) => {
        fn eval_unix_call_value(
            &mut $this,
            $op: RuntimeOp,
            $values: NativeArgumentValues,
            $span: Span,
        ) -> Result<Value, RuntimeError> {
            match $op {
                $(
                    $(#[$first_attribute])*
                    $first_pattern $(if $first_guard)? => $first_body,
                )*
                $(
                    $(#[$internal_attribute])*
                    $internal_pattern $(if $internal_guard)? => $internal_body,
                )*
                $(
                    $(#[$callable_attribute])*
                    $callable_pattern $(if $callable_guard)? => $callable_body,
                )*
                $(
                    $(#[$fallback_attribute])*
                    $fallback_pattern $(if $fallback_guard)? => $fallback_body,
                )*
            }
        }
    };
}

macro_rules! with_unix_call_rows {
    ($consumer:ident ! { $($args:tt)* } using $this:ident, $op:ident, $values:ident, $span:ident) => {
        $consumer! {
            $($args)*
            unix_rows {
                first_callable {
            callable; RuntimeOp::UnixKillAll => {
                if $this.unix_fake_replay_active() {
                    return Ok(module_error("unix-fake-replay", "this unix entry is not covered by the replay and would reach the host", $span));
                }
                let name =
                    lowered_str_arg_owned($values.first().cloned(), "", "unix.kill_all", $span)?;
                let signal =
                    lowered_str_arg_owned($values.get(1).cloned(), "TERM", "unix.kill_all", $span)?;
                unix_module::kill_all(&name, &signal, $span)
            }
                }
                internal {
            internal; RuntimeOp::UnixDaemonStart
            | RuntimeOp::UnixConnectStream
            | RuntimeOp::UnixListenStream
            | RuntimeOp::UnixAcceptStream
            | RuntimeOp::UnixPollFds
            | RuntimeOp::UnixSignalSetup
            | RuntimeOp::UnixTakeSignals
            | RuntimeOp::UnixUptimeSeconds
                if $this.unix_fake_replay_active() =>
            {
                Ok(module_error("unix-fake-replay", "this unix entry is not covered by the replay and would reach the host", $span))
            }
            internal; RuntimeOp::UnixTty if $this.unix_fake_active() => {
                let tty = $this.unix_fake_value("tty", "/dev/tty");
                $this.unix_fake_log("tty", &[("tty", tty.clone())], $span)?;
                Ok(Value::ok(Value::Str(tty.into())))
            }
            internal; RuntimeOp::UnixId if $this.unix_fake_active() => {
                $this.unix_fake_log("id", &[], $span)?;
                Ok(Value::ok(Value::Record(RecordMap::from([
                    (Arc::from("uid"), Value::Int(0)),
                    (Arc::from("euid"), Value::Int(0)),
                    (Arc::from("gid"), Value::Int(0)),
                    (Arc::from("egid"), Value::Int(0)),
                    (
                        Arc::from("groups"),
                        Value::List(vec![Value::Record(RecordMap::from([
                            (Arc::from("gid"), Value::Int(0)),
                            (Arc::from("name"), Value::Str("root".into())),
                        ]))]),
                    ),
                    (Arc::from("supplementary"), Value::List(vec![Value::Int(0)])),
                ]))))
            }
            internal; RuntimeOp::UnixTtyAttrs if $this.unix_fake_active() => {
                let fd = lowered_int_arg_or($values.first().cloned(), 0, "unix.tty_attrs", $span)?;
                $this.unix_fake_log("tty_attrs", &[("fd", fd.to_string())], $span)?;
                Ok(Value::ok(unix_fake_tty_attrs()))
            }
            internal; RuntimeOp::UnixSetTtyAttrs if $this.unix_fake_active() => {
                let _attrs =
                    lowered_record_arg($values.first().cloned(), "unix.set_tty_attrs", $span)?;
                let fd = lowered_int_arg_or($values.get(1).cloned(), 0, "unix.set_tty_attrs", $span)?;
                $this.unix_fake_log("set_tty_attrs", &[("fd", fd.to_string())], $span)?;
                Ok(Value::ok(Value::Unit))
            }
            internal; RuntimeOp::UnixSetHostname if $this.unix_fake_active() => {
                let hostname =
                    lowered_str_arg_owned($values.first().cloned(), "", "unix.set_hostname", $span)?;
                $this.unix_fake_log("set_hostname", &[("hostname", hostname.clone())], $span)?;
                Ok(Value::ok(Value::Unit))
            }
            internal; RuntimeOp::UnixReapChildEvents
            | RuntimeOp::UnixPid1Setup
            | RuntimeOp::UnixWaitPid1Event
            | RuntimeOp::UnixShutdownProcessGroups
            | RuntimeOp::UnixSpawnProcessGroup
            | RuntimeOp::UnixSpawnProcessGroupLog
            | RuntimeOp::UnixSpawnLoggedProcessGroup
            | RuntimeOp::UnixSpawnWithTty
            | RuntimeOp::UnixNotifyReady
            | RuntimeOp::UnixNotifyClose
            | RuntimeOp::UnixKillProcessGroup
            | RuntimeOp::UnixExec
                if $this.unix_fake_active() =>
            {
                $this.eval_unix_fake_call($op, $values, $span)
            }
                }
                callable {
            callable; RuntimeOp::UnixDaemonStart => {
                if !$this.signal_handler_guards.is_empty() {
                    return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-signal", "signal capture conflicts with entry-script signal hooks").with_span($span)))));
                }
                let plan = lowered_command_arg(unix_require_arg($values.first().cloned(), "unix.daemon_start", $span)?, "unix.daemon_start", $span)?;
                let signals = lowered_str_list_arg($values.get(1).cloned(), "unix.daemon_start", $span)?;
                if plan.detach || plan.new_session || plan.ignore_hup || plan.same_group {
                    return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-daemon", "daemon command requires default lifecycle options").with_span($span)))));
                }
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                $this.flush_shared_stdio();
                match unix_module::daemon::daemon_start(&invocation, &signals, $span) {
                    Ok(status) => Ok(Value::ok(status.map(Value::Status).unwrap_or(Value::Null))),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixConnectStream => {
                let path = lowered_path_arg(unix_require_arg($values.first().cloned(), "unix.connect_stream", $span)?, "unix.connect_stream", $span)?;
                let timeout = Duration::from_millis(lowered_duration_arg($values.get(1).cloned(), "unix.connect_stream", $span)?.millis);
                $this.connect_unix_stream(&path, timeout, $span)
            }
            callable; RuntimeOp::UnixListenStream => {
                use std::os::fd::IntoRawFd;
                let path = lowered_path_arg(unix_require_arg($values.first().cloned(), "unix.listen_stream", $span)?, "unix.listen_stream", $span)?;
                Ok(match unix_module::stream::listen(&$this.host_path(&path)) {
                    Ok(listener) => Value::ok(Value::Int(i64::from(listener.into_raw_fd()))),
                    Err(error) => Value::err(Value::Error(Box::new(RuntimeError::host("unix-listen-stream", &error).with_span($span)))),
                })
            }
            callable; RuntimeOp::UnixAcceptStream => {
                let listener = lowered_int_arg($values.first().cloned(), "unix.accept_stream", $span)?;
                let timeout = Duration::from_millis(lowered_duration_arg($values.get(1).cloned(), "unix.accept_stream", $span)?.millis);
                $this.accept_unix_stream(listener, timeout, $span)
            }
            callable; RuntimeOp::UnixPollFds => {
                let entries = $values.first().cloned()
                    .ok_or_else(|| RuntimeError::new("arity", "unix.poll_fds expected entries").with_span($span))?
                    .into_value();
                let timeout = match $values.get(1).cloned() {
                    None | Some(LoweredValue::Null) => None,
                    Some(value) => Some(Duration::from_millis(
                        lowered_duration_arg(Some(value), "unix.poll_fds", $span)?.millis)),
                };
                let prepared = unix_module::poll::interests(&entries, $span).and_then(|interests| {
                    unix_module::poll::deadline(timeout, $span).map(|deadline| (interests, deadline))
                });
                match prepared {
                    Ok((interests, deadline)) => $this.poll_fds_until(&interests, deadline, unix_module::poll::CapturedSignal::EndsWait, $span),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixSignalSetup => {
                if !$this.signal_handler_guards.is_empty() {
                    return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-signal", "signal capture conflicts with entry-script signal hooks").with_span($span)))));
                }
                let signals = lowered_str_list_arg($values.first().cloned(), "unix.signal_setup", $span)?;
                match unix_module::daemon::signal_setup(&signals, $span) {
                    Ok(capture) => { $this.daemon_signal_capture = Some(capture); Ok(Value::ok(Value::Unit)) }
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixTakeSignals => {
                let Some(capture) = $this.daemon_signal_capture.as_ref() else {
                    return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-signal", "signal capture is not installed").with_span($span)))));
                };
                Ok(Value::ok(Value::List(capture.take().into_iter().map(|name| Value::Str(name.into())).collect())))
            }
            callable; RuntimeOp::UnixReapChildEvents => unix_module::reap_child_events($span),
            callable; RuntimeOp::UnixPid1Setup => {
                let signals =
                    lowered_str_list_arg($values.first().cloned(), "unix.pid1_setup", $span)?;
                let subreaper =
                    lowered_bool_arg_or($values.get(1).cloned(), true, "unix.pid1_setup", $span)?;
                let allow_non_pid1 =
                    lowered_bool_arg_or($values.get(2).cloned(), false, "unix.pid1_setup", $span)?;
                unix_module::pid1_setup_native(&signals, subreaper, allow_non_pid1, $span)?;
                Ok(Value::ok(Value::Unit))
            }
            callable; RuntimeOp::UnixWaitPid1Event => {
                let deadline = match $values.first().cloned() {
                    Some(value) => {
                        let timeout =
                            lowered_duration_arg(Some(value), "unix.wait_pid1_event", $span)?;
                        Some(Instant::now() + Duration::from_millis(timeout.millis))
                    }
                    None => None,
                };
                let wake_fd = lowered_optional_int_arg($values.get(1), "unix.wait_pid1_event", $span)?;
                let ready_fds = match $values.get(2).cloned() {
                    Some(value) => lowered_int_list_arg(Some(value), "unix.wait_pid1_event", $span)?,
                    None => Vec::new(),
                };
                match unix_module::wait_pid1_event_native(deadline, wake_fd, &ready_fds, $span) {
                    Ok(event) => Ok(Value::ok(pid1_event_record(event))),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixShutdownProcessGroups => {
                let groups = lowered_int_list_arg(
                    $values.first().cloned(),
                    "unix.shutdown_process_groups",
                    $span,
                )?;
                let term_timeout = lowered_duration_arg(
                    $values.get(1).cloned(),
                    "unix.shutdown_process_groups",
                    $span,
                )?;
                let kill_timeout = match $values.get(2).cloned() {
                    Some(value) => {
                        lowered_duration_arg(Some(value), "unix.shutdown_process_groups", $span)?
                            .millis
                    }
                    None => 0,
                };
                let shutdown = unix_module::shutdown_process_groups_native(
                    &groups,
                    Duration::from_millis(term_timeout.millis),
                    Duration::from_millis(kill_timeout),
                    $span,
                )?;
                Ok(Value::ok(pid1_shutdown_record(shutdown)))
            }
            callable; RuntimeOp::UnixSpawnProcessGroup => {
                let plan = lowered_command_arg(
                    unix_require_arg($values.first().cloned(), "unix.spawn_process_group", $span)?,
                    "unix.spawn_process_group",
                    $span,
                )?;
                let notify = lowered_bool_arg_or(
                    $values.get(1).cloned(),
                    false,
                    "unix.spawn_process_group",
                    $span,
                )?;
                let new_session = lowered_bool_arg_or(
                    $values.get(2).cloned(),
                    false,
                    "unix.spawn_process_group",
                    $span,
                )?;
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                unix_module::spawn_process_group(&invocation, notify, new_session, $span)
            }
            callable; RuntimeOp::UnixNotifyReady => {
                let fd = lowered_int_arg($values.first().cloned(), "unix.notify_ready", $span)?;
                match unix_module::notify_ready_native(fd, $span) {
                    Ok(ready) => Ok(Value::ok(Value::Bool(ready))),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixNotifyClose => {
                let fd = lowered_int_arg($values.first().cloned(), "unix.notify_close", $span)?;
                match unix_module::notify_close_native(fd, $span) {
                    Ok(()) => Ok(Value::ok(Value::Unit)),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixSpawnProcessGroupLog => {
                let plan = lowered_command_arg(
                    unix_require_arg(
                        $values.first().cloned(),
                        "unix.spawn_process_group_log",
                        $span,
                    )?,
                    "unix.spawn_process_group_log",
                    $span,
                )?;
                let log = lowered_path_arg(
                    unix_require_arg($values.get(1).cloned(), "unix.spawn_process_group_log", $span)?,
                    "unix.spawn_process_group_log",
                    $span,
                )?;
                let stderr_log = optional_log_path($values.get(3).cloned(), $span)?;
                let opened = open_child_log(&$this.host_path(&log), $span).and_then(|stdout| {
                    let stderr = match &stderr_log {
                        Some(path) => open_child_log(&$this.host_path(path), $span)?,
                        None => stdout.try_clone().map_err(|error| {
                            RuntimeError::host("unix-spawn-log", &error).with_span($span)
                        })?,
                    };
                    Ok((stdout, stderr))
                });
                let (stdout, stderr) = match opened {
                    Ok(files) => files,
                    Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
                };
                let notify = lowered_bool_arg_or(
                    $values.get(2).cloned(),
                    false,
                    "unix.spawn_process_group_log",
                    $span,
                )?;
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                match unix_module::spawn_process_group_with_stdio_native(
                    &invocation,
                    stdout,
                    stderr,
                    notify,
                    $span,
                ) {
                    Ok(child) => Ok(spawned_child_record(child)),
                    Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
                }
            }
            callable; RuntimeOp::UnixSpawnLoggedProcessGroup => {
                let plan = lowered_command_arg(
                    unix_require_arg(
                        $values.first().cloned(),
                        "unix.spawn_logged_process_group",
                        $span,
                    )?,
                    "unix.spawn_logged_process_group",
                    $span,
                )?;
                let logger_plan = lowered_command_arg(
                    unix_require_arg(
                        $values.get(1).cloned(),
                        "unix.spawn_logged_process_group",
                        $span,
                    )?,
                    "unix.spawn_logged_process_group",
                    $span,
                )?;
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                let logger_invocation = $this.invocation_from_command_plan(&logger_plan, $span)?;
                unix_module::spawn_logged_process_group(&invocation, &logger_invocation, $span)
            }
            callable; RuntimeOp::UnixSpawnWithTty => {
                let plan = lowered_command_arg(
                    unix_require_arg($values.first().cloned(), "unix.spawn_with_tty", $span)?,
                    "unix.spawn_with_tty",
                    $span,
                )?;
                let tty =
                    lowered_str_arg_owned($values.get(1).cloned(), "", "unix.spawn_with_tty", $span)?;
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                unix_module::spawn_with_tty(&invocation, &tty, $span)
            }
            callable; RuntimeOp::UnixKillProcessGroup => {
                let pid =
                    lowered_int_arg($values.first().cloned(), "unix.kill_process_group", $span)?;
                let signal = lowered_str_arg_owned(
                    $values.get(1).cloned(),
                    "",
                    "unix.kill_process_group",
                    $span,
                )?;
                let signal = match process_module::signal_info(&signal, $span) {
                    Ok(signal) => signal,
                    Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
                };
                unix_module::kill_process_group(pid, signal.number, $span)
            }
            callable; RuntimeOp::UnixExecEnv => {
                let plan = lowered_command_arg(unix_require_arg($values.first().cloned(), "unix.exec_env", $span)?, "unix.exec_env", $span)?;
                let mut invocation = $this.invocation_from_command_plan(&plan, $span)?;
                let Some(LoweredValue::Map(environment)) = $values.get(1) else {
                    return Err(RuntimeError::new("type-error", "unix.exec_env expected Map[Str, Str] or Map[Str, Bytes]").with_span($span));
                };
                let mut replacement = BTreeMap::new();
                for (key, value) in environment.iter() {
                    let Some(key) = key.as_str() else { return Err(RuntimeError::new("type-error", "unix.exec_env expected Str keys").with_span($span)); };
                    let value: Vec<u8> = match value {
                        LoweredValue::Str(value) => value.as_bytes().to_vec(),
                        LoweredValue::StrView(value) => value.as_str().as_bytes().to_vec(),
                        LoweredValue::Bytes(value) => value.to_vec(),
                        LoweredValue::BytesView(value) => value.as_slice().to_vec(),
                        _ => return Err(RuntimeError::new("type-error", "unix.exec_env expected Str or Bytes values").with_span($span)),
                    };
                    if key.is_empty() || key.as_bytes().contains(&0) || key.contains('=') || value.contains(&0) {
                        return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-exec-env", "invalid environment key or value").with_span($span)))));
                    }
                    replacement.insert(key.as_bytes().to_vec(), value);
                }
                let argv0 = match $values.get(2).cloned() {
                    None | Some(LoweredValue::Null) => None,
                    Some(value) => Some(lowered_str_arg_owned(Some(value), "", "unix.exec_env", $span)?),
                };
                if argv0.as_ref().is_some_and(|value| value.as_bytes().contains(&0)) {
                    return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-exec-env", "argv0 contains NUL").with_span($span)))));
                }
                let mut block_signals = Vec::new();
                if let Some(names) = $values.get(3).cloned() {
                    for name in lowered_str_list_arg(Some(names), "unix.exec_env", $span)? {
                        match process_module::signal_info(&name, $span) {
                            Ok(signal) if signal.number > 0 => block_signals.push(signal.number),
                            Ok(_) => return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("unix-exec-env", format!("cannot block signal {name}")).with_span($span))))),
                            Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
                        }
                    }
                }
                invocation.env = replacement;
                invocation.env_overlay.clear();
                if $this.unix_fake_active() {
                    $this.unix_fake_log("exec_env", &[("command", String::from_utf8_lossy(&plan.target).into_owned()), ("argv", display_spawn_argv(&plan.argv0, &plan.argv)), ("argv0", argv0.unwrap_or_default())], $span)?;
                    return Ok(Value::ok(Value::Unit));
                }
                $this.flush_shared_stdio();
                let cwd = (plan.cwd.is_some() || super::super::PROCESS_CWD.get() != Some(&$this.cwd))
                    .then_some(invocation.cwd.as_path());
                let replaced = unix_module::exec_env(&invocation, cwd, argv0.as_deref(), &block_signals, &mut *$this, $span)?;
                $this.exec_abort(replaced, $span)
            }
            callable; RuntimeOp::UnixExec => {
                let plan = lowered_command_arg(
                    unix_require_arg($values.first().cloned(), "unix.exec", $span)?,
                    "unix.exec",
                    $span,
                )?;
                let invocation = $this.invocation_from_command_plan(&plan, $span)?;
                // Buffered output would otherwise die with the replaced image.
                $this.flush_shared_stdio();
                let cwd = (plan.cwd.is_some() || super::super::PROCESS_CWD.get() != Some(&$this.cwd))
                    .then_some(invocation.cwd.as_path());
                let replaced = unix_module::exec(&invocation, cwd, &mut *$this, $span)?;
                $this.exec_abort(replaced, $span)
            }
            callable; RuntimeOp::UnixSetHostname => {
                let hostname =
                    lowered_str_arg_owned($values.first().cloned(), "", "unix.set_hostname", $span)?;
                unix_module::set_hostname(&hostname, $span)
            }
            callable; RuntimeOp::UnixUptimeSeconds => unix_module::uptime_seconds($span),
            callable; RuntimeOp::UnixTty => unix_module::tty($span),
            callable; RuntimeOp::UnixId => unix_module::id($span),
            callable; RuntimeOp::UnixTtyAttrs => {
                let fd = lowered_int_arg_or($values.first().cloned(), 0, "unix.tty_attrs", $span)?;
                unix_module::tty_attrs(fd, $span)
            }
            callable; RuntimeOp::UnixSetTtyAttrs => {
                let attrs =
                    lowered_record_arg($values.first().cloned(), "unix.set_tty_attrs", $span)?;
                let fd = lowered_int_arg_or($values.get(1).cloned(), 0, "unix.set_tty_attrs", $span)?;
                let when = lowered_str_arg_owned(
                    $values.get(2).cloned(),
                    "now",
                    "unix.set_tty_attrs",
                    $span,
                )?;
                unix_module::set_tty_attrs(&attrs, fd, &when, $span)
            }
                }
                fallback {
            fallback; _ => unreachable!("unix operation expected"),                }
            }
        }
    };
}
pub(crate) use with_unix_call_rows;

/// The log fields that show a faked launch the cgroup, the identity and the domain its plan names.
fn fake_placement(plan: &CommandPlan) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    if let Some(cgroup) = &plan.cgroup {
        fields.push(("cgroup", cgroup.display().to_string()));
    }
    if let Some(credentials) = &plan.credentials {
        let groups = credentials.groups.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        fields.extend([("uid", credentials.uid.to_string()), ("gid", credentials.gid.to_string()), ("groups", groups)]);
    }
    if let Some(confinement) = &plan.confinement {
        let paths = |paths: &[PathValue]| paths.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(",");
        let tcp = confinement.tcp == crate::runtime::confinement::TcpAccess::Allowed;
        fields.extend([
            ("confined_read", paths(&confinement.read)),
            ("confined_write", paths(&confinement.write)),
            ("confined_tcp", tcp.to_string()),
        ]);
    }
    fields
}

impl Evaluator {
    pub(super) fn eval_lowered_unix_call(
        &mut self,
        op: RuntimeOp,
        values: NativeArgumentValues,
        span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let out = self.eval_unix_call_value(op, values, span)?;
        lowered_value_from_runtime_any(&out).ok_or_else(|| {
            RuntimeError::new(
                "type-error",
                format!("cannot lower unix result {}", out.type_name()),
            )
            .with_span(span)
        })
    }

    with_unix_call_rows! {
        define_unix_call_authority! {
            fn eval_unix_call_value(
                &mut self,
                op: RuntimeOp,
                values: NativeArgumentValues,
                span: Span,
            ) -> Result<Value, RuntimeError>;
        }
        using self, op, values, span
    }

    /// An exec that returns has failed; a canceled one raises its cause.
    fn exec_abort(&mut self, returned: Value, span: Span) -> Result<Value, RuntimeError> {
        if let Value::Result(ResultValue::Err(error)) = &returned
            && error.error_kind() == Some("canceled")
        {
            self.service_pending_signal(span)?;
            self.blocking_wait_abort(span)?;
        }
        Ok(returned)
    }

    fn connect_unix_stream(
        &mut self,
        path: &crate::runtime::value::PathValue,
        timeout: Duration,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        use rustix::net;
        use std::os::fd::{AsRawFd, IntoRawFd};
        let kind = "unix-connect-stream";
        let fail = |error: rustix::io::Errno| Value::err(Value::Error(Box::new(
            RuntimeError::host(kind, &std::io::Error::from(error)).with_span(span))));
        let deadline = match Instant::now().checked_add(timeout) {
            Some(deadline) => deadline,
            None => return Ok(Value::err(Value::Error(Box::new(RuntimeError::new(kind, "timeout is too large").with_span(span))))),
        };
        let peer = match unix_module::stream::peer(&self.host_path(path)) {
            Ok(peer) => peer,
            Err(error) => return Ok(Value::err(Value::Error(Box::new(RuntimeError::host(kind, &error).with_span(span))))),
        };
        loop {
            self.service_pending_signal(span)?;
            if self.shutting_down() || (crate::runtime::process::cancellation_escalated_signal().is_some() && self.signal_state.shutdown_complete) {
                return Err(match self.signal_state.shutdown_status {
                    Some(status) => RuntimeError::shutdown_abort(status, self.signal_state.shutdown_force),
                    None => RuntimeError::new("canceled", "unix.connect_stream was canceled by shutdown"),
                }.with_span(span));
            }
            let socket = match unix_module::stream::socket() { Ok(socket) => socket, Err(error) => return Ok(fail(error)) };
            match net::connect(&socket, &peer.address) {
                Ok(()) => return Ok(Value::ok(Value::Int(i64::from(socket.into_raw_fd())))),
                Err(rustix::io::Errno::INPROGRESS) | Err(rustix::io::Errno::INTR) => {
                    let interest = [unix_module::poll::writable(socket.as_raw_fd())];
                    loop {
                        self.service_pending_signal(span)?;
                        if self.shutting_down() || (crate::runtime::process::cancellation_escalated_signal().is_some() && self.signal_state.shutdown_complete) {
                            return Err(match self.signal_state.shutdown_status {
                                Some(status) => RuntimeError::shutdown_abort(status, self.signal_state.shutdown_force),
                                None => RuntimeError::new("canceled", "unix.connect_stream was canceled by shutdown"),
                            }.with_span(span));
                        }
                        match unix_module::poll::step(&interest, Some(deadline), unix_module::poll::CapturedSignal::Stays, span) {
                            Ok(unix_module::poll::PollStep::Ready(_)) => match net::sockopt::socket_error(&socket) {
                                Ok(Ok(())) => return Ok(Value::ok(Value::Int(i64::from(socket.into_raw_fd())))),
                                Ok(Err(error)) | Err(error) => return Ok(fail(error)),
                            },
                            Ok(unix_module::poll::PollStep::TimedOut) => return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("timeout", "unix.connect_stream timed out").with_host_facet(&std::io::Error::from(std::io::ErrorKind::TimedOut)).with_span(span))))),
                            Ok(unix_module::poll::PollStep::Interrupted) => {},
                            Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
                        }
                    }
                }
                Err(rustix::io::Errno::AGAIN) => {
                    drop(socket);
                    let retry = Instant::now().checked_add(Duration::from_millis(10)).unwrap_or(deadline).min(deadline);
                    match self.poll_fds_until(&[], Some(retry), unix_module::poll::CapturedSignal::Stays, span) {
                        Ok(result @ Value::Result(crate::runtime::value::ResultValue::Err(_))) => return Ok(result),
                        Err(error) => return Err(error),
                        _ => {},
                    }
                    if Instant::now() >= deadline {
                        return Ok(Value::err(Value::Error(Box::new(RuntimeError::new("timeout", "unix.connect_stream timed out").with_host_facet(&std::io::Error::from(std::io::ErrorKind::TimedOut)).with_span(span)))));
                    }
                }
                Err(error) => return Ok(fail(error)),
            }
        }
    }

    fn accept_unix_stream(
        &mut self,
        listener: i64,
        timeout: Duration,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        use std::os::fd::{AsRawFd, IntoRawFd};
        let failed = |error: RuntimeError| Ok(Value::err(Value::Error(Box::new(error))));
        let prepared = unix_module::stream::listener(listener, span)
            .and_then(|listener| Ok((listener, unix_module::poll::deadline(Some(timeout), span)?)));
        let (listener, deadline) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => return failed(error),
        };
        let interest = [unix_module::poll::PollInterest::new(listener.as_raw_fd(), &[unix_module::poll::Request::Readable])];
        loop {
            match self.poll_fds_until(&interest, deadline, unix_module::poll::CapturedSignal::Stays, span)? {
                Value::Result(ResultValue::Ok(ready)) if matches!(&*ready, Value::List(ready) if ready.is_empty()) => {
                    return failed(RuntimeError::new("timeout", "unix.accept_stream timed out")
                        .with_host_facet(&std::io::Error::from(std::io::ErrorKind::TimedOut)).with_span(span));
                }
                Value::Result(ResultValue::Ok(_)) => {}
                refused => return Ok(refused),
            }
            match unix_module::stream::accept(listener, span) {
                Ok(Some(connection)) => return Ok(Value::ok(Value::Int(i64::from(connection.into_raw_fd())))),
                Ok(None) => {}
                Err(error) => return failed(error),
            }
        }
    }

    pub(super) fn poll_fd_until(
        &mut self,
        fd: i64,
        events: &[String],
        timeout_ms: i64,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let (interest, deadline) = match unix_module::poll_fd_interest(fd, events, timeout_ms, span) {
            Ok(prepared) => prepared,
            Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
        };
        Ok(match self.poll_fds_until(&[interest], deadline, unix_module::poll::CapturedSignal::EndsWait, span)? {
            Value::Result(crate::runtime::value::ResultValue::Ok(ready)) => Value::ok(match *ready {
                Value::List(entries) => entries.first().and_then(|entry| match entry {
                    Value::Record(record) => record.get("events").cloned(),
                    _ => None,
                }).unwrap_or(Value::List(Vec::new())),
                other => other,
            }),
            failed => failed,
        })
    }

    fn poll_fds_until(
        &mut self,
        interests: &[unix_module::poll::PollInterest],
        deadline: Option<Instant>,
        captured: unix_module::poll::CapturedSignal,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        use unix_module::poll::{PollStep, report, step};
        loop {
            self.service_pending_signal(span)?;
            let escalated = crate::runtime::process::cancellation_escalated_signal().is_some()
                && self.signal_state.shutdown_complete;
            if escalated || self.shutting_down() {
                return Err(match self.signal_state.shutdown_status {
                    Some(status) => RuntimeError::shutdown_abort(status, self.signal_state.shutdown_force),
                    None => RuntimeError::new("canceled", "unix.poll_fds was canceled by shutdown"),
                }.with_span(span));
            }
            match step(interests, deadline, captured, span) {
                Ok(PollStep::Ready(ready)) => return Ok(Value::ok(report(interests, &ready))),
                Ok(PollStep::TimedOut) => return Ok(Value::ok(Value::List(Vec::new()))),
                Ok(PollStep::Interrupted) => {}
                Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
            }
        }
    }

    fn eval_unix_fake_call(
        &mut self,
        op: RuntimeOp,
        values: NativeArgumentValues,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        match op {
            RuntimeOp::UnixReapChildEvents => {
                let events = self.unix_fake_child_events();
                self.unix_fake_log("reap_child_events", &[], span)?;
                Ok(Value::ok(Value::stream(StreamValue::from_values_live(
                    "unix.reap_child_events",
                    events,
                ))))
            }
            RuntimeOp::UnixPid1Setup => {
                let signals =
                    lowered_str_list_arg(values.first().cloned(), "unix.pid1_setup", span)?;
                let subreaper =
                    lowered_bool_arg_or(values.get(1).cloned(), true, "unix.pid1_setup", span)?;
                let allow_non_pid1 =
                    lowered_bool_arg_or(values.get(2).cloned(), false, "unix.pid1_setup", span)?;
                self.unix_fake_log(
                    "pid1_setup",
                    &[
                        ("signals", signals.join(",")),
                        ("subreaper", subreaper.to_string()),
                        ("allow_non_pid1", allow_non_pid1.to_string()),
                    ],
                    span,
                )?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::UnixWaitPid1Event => {
                let kind = self.unix_fake_value("event_kind", "signal");
                let signal = self.unix_fake_value("signal", "TERM");
                let pid = self.unix_fake_wait_pid();
                let children = self.unix_fake_wait_children(pid);
                self.unix_fake_log(
                    "wait_pid1_event",
                    &[
                        ("kind", kind.clone()),
                        ("signal", signal.clone()),
                        ("pid", pid.to_string()),
                    ],
                    span,
                )?;
                let kind = if kind == "children" || kind == "child" {
                    "children"
                } else if kind == "poll" {
                    "poll"
                } else if kind == "ready" {
                    "ready"
                } else if kind == "timeout" {
                    "timeout"
                } else {
                    "signal"
                };
                let ready = match values.get(2).cloned() {
                    Some(fds) if matches!(kind, "poll" | "ready") && self.unix_fake_notified() => {
                        lowered_int_list_arg(Some(fds), "unix.wait_pid1_event", span)?
                    }
                    _ => Vec::new(),
                };
                Ok(Value::ok(Value::Record(RecordMap::from([
                    (Arc::from("kind"), Value::Str(kind.into())),
                    (Arc::from("signal"), Value::Str(signal.into())),
                    (Arc::from("children"), Value::List(children)),
                    (Arc::from("ready"), Value::List(ready.into_iter().map(Value::Int).collect())),
                ]))))
            }
            RuntimeOp::UnixShutdownProcessGroups => {
                let groups = lowered_int_list_arg(
                    values.first().cloned(),
                    "unix.shutdown_process_groups",
                    span,
                )?;
                let term_timeout = lowered_duration_arg(
                    values.get(1).cloned(),
                    "unix.shutdown_process_groups",
                    span,
                )?;
                let kill_timeout = match values.get(2).cloned() {
                    Some(value) => {
                        lowered_duration_arg(Some(value), "unix.shutdown_process_groups", span)?
                            .millis
                    }
                    None => 0,
                };
                self.unix_fake_log(
                    "pid1_shutdown",
                    &[
                        (
                            "groups",
                            groups
                                .iter()
                                .map(i64::to_string)
                                .collect::<Vec<_>>()
                                .join(","),
                        ),
                        ("term_timeout_ms", term_timeout.millis.to_string()),
                        ("kill_timeout_ms", kill_timeout.to_string()),
                    ],
                    span,
                )?;
                Ok(Value::ok(Value::Record(RecordMap::from([
                    (Arc::from("term_sent"), Value::Int(groups.len() as i64)),
                    (Arc::from("kill_sent"), Value::Int(0)),
                    (Arc::from("reaped"), Value::List(Vec::new())),
                    (Arc::from("remaining"), Value::List(Vec::new())),
                ]))))
            }
            RuntimeOp::UnixSpawnProcessGroup => {
                let plan = lowered_command_arg(
                    unix_require_arg(values.first().cloned(), "unix.spawn_process_group", span)?,
                    "unix.spawn_process_group",
                    span,
                )?;
                let notify = lowered_bool_arg_or(
                    values.get(1).cloned(),
                    false,
                    "unix.spawn_process_group",
                    span,
                )?;
                let new_session = lowered_bool_arg_or(
                    values.get(2).cloned(),
                    false,
                    "unix.spawn_process_group",
                    span,
                )?;
                self.unix_fake_spawn(plan, None, notify, new_session, span)
            }
            RuntimeOp::UnixSpawnProcessGroupLog => {
                let plan = lowered_command_arg(
                    unix_require_arg(
                        values.first().cloned(),
                        "unix.spawn_process_group_log",
                        span,
                    )?,
                    "unix.spawn_process_group_log",
                    span,
                )?;
                let log = lowered_path_arg(
                    unix_require_arg(values.get(1).cloned(), "unix.spawn_process_group_log", span)?,
                    "unix.spawn_process_group_log",
                    span,
                )?;
                let notify = lowered_bool_arg_or(
                    values.get(2).cloned(),
                    false,
                    "unix.spawn_process_group_log",
                    span,
                )?;
                let stderr = optional_log_path(values.get(3).cloned(), span)?.map(|path| path.display());
                self.unix_fake_spawn_log(plan, log.display(), stderr, notify, span)
            }
            RuntimeOp::UnixSpawnLoggedProcessGroup => {
                let plan = lowered_command_arg(
                    unix_require_arg(
                        values.first().cloned(),
                        "unix.spawn_logged_process_group",
                        span,
                    )?,
                    "unix.spawn_logged_process_group",
                    span,
                )?;
                let logger_plan = lowered_command_arg(
                    unix_require_arg(
                        values.get(1).cloned(),
                        "unix.spawn_logged_process_group",
                        span,
                    )?,
                    "unix.spawn_logged_process_group",
                    span,
                )?;
                self.unix_fake_logged_spawn(plan, logger_plan, span)
            }
            RuntimeOp::UnixSpawnWithTty => {
                let plan = lowered_command_arg(
                    unix_require_arg(values.first().cloned(), "unix.spawn_with_tty", span)?,
                    "unix.spawn_with_tty",
                    span,
                )?;
                let tty =
                    lowered_str_arg_owned(values.get(1).cloned(), "", "unix.spawn_with_tty", span)?;
                self.unix_fake_spawn(plan, Some(tty), false, true, span)
            }
            RuntimeOp::UnixNotifyReady => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.notify_ready", span)?;
                let ready = fd >= 0 && self.unix_fake_notified();
                self.unix_fake_log("notify_ready", &[("ready", ready.to_string())], span)?;
                Ok(Value::ok(Value::Bool(ready)))
            }
            RuntimeOp::UnixNotifyClose => {
                let fd = lowered_int_arg(values.first().cloned(), "unix.notify_close", span)?;
                self.unix_fake_log("notify_close", &[("fd", fd.to_string())], span)?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::UnixKillProcessGroup => {
                let pid =
                    lowered_int_arg(values.first().cloned(), "unix.kill_process_group", span)?;
                if pid <= 0 {
                    return Ok(module_error(
                        "pid-range",
                        "pid must be a positive process id",
                        span,
                    ));
                }
                let signal = lowered_str_arg_owned(
                    values.get(1).cloned(),
                    "",
                    "unix.kill_process_group",
                    span,
                )?;
                if let Err(error) = process_module::signal_info(&signal, span) {
                    return Ok(Value::err(Value::Error(Box::new(error))));
                }
                self.unix_fake_log(
                    "kill_process_group",
                    &[("pid", pid.to_string()), ("signal", signal)],
                    span,
                )?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::UnixExec => {
                let plan = lowered_command_arg(
                    unix_require_arg(values.first().cloned(), "unix.exec", span)?,
                    "unix.exec",
                    span,
                )?;
                self.unix_fake_log(
                    "exec",
                    &[
                        (
                            "command",
                            String::from_utf8_lossy(&plan.target).into_owned(),
                        ),
                        ("argv", display_spawn_argv(&plan.argv0, &plan.argv)),
                    ],
                    span,
                )?;
                Ok(Value::ok(Value::Unit))
            }
            _ => unreachable!("unix fake operation expected"),
        }
    }

    fn unix_fake_status_kind(&self) -> String {
        self.unix_fake_value("status_kind", "exit")
    }

    fn unix_fake_status_code(&self) -> i32 {
        self.unix_fake_value("status_code", "0")
            .parse::<i32>()
            .unwrap_or(0)
    }

    fn unix_fake_status(&self) -> ProcessStatus {
        let kind = self.unix_fake_status_kind();
        let code = self.unix_fake_status_code();
        if kind == "signal" {
            ProcessStatus::signaled(if code > 0 { code } else { libc::SIGTERM })
        } else {
            ProcessStatus::exited(code)
        }
    }

    fn unix_fake_child_events(&self) -> Vec<Value> {
        let pid = self
            .unix_fake_value("child_pid", "0")
            .parse::<i64>()
            .unwrap_or(0);
        if pid <= 0 {
            return Vec::new();
        }
        self.unix_fake_wait_children(pid)
    }

    /// Whether the faked services have notified.
    fn unix_fake_notified(&self) -> bool {
        matches!(self.unix_fake_value("ready", "1").as_str(), "1" | "true" | "yes")
    }

    fn unix_fake_wait_pid(&self) -> i64 {
        let child_pid = self
            .unix_fake_value("child_pid", "0")
            .parse::<i64>()
            .unwrap_or(0);
        if child_pid > 0 {
            return child_pid;
        }
        self.unix_fake_value("pid", "0").parse::<i64>().unwrap_or(0)
    }

    fn unix_fake_wait_children(&self, pid: i64) -> Vec<Value> {
        if pid <= 0 {
            return Vec::new();
        }
        vec![Value::Record(RecordMap::from([
            (Arc::from("pid"), Value::Int(pid)),
            (Arc::from("status"), Value::Status(self.unix_fake_status())),
        ]))]
    }

    fn unix_fake_spawn(
        &mut self,
        plan: CommandPlan,
        tty: Option<String>,
        notify: bool,
        new_session: bool,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let pid = self.unix_next_pid;
        self.unix_next_pid += 1;
        let command = String::from_utf8_lossy(&plan.target).into_owned();
        let argv = std::iter::once(plan.argv0.as_slice())
            .chain(plan.argv.iter().map(Vec::as_slice))
            .map(|item| Value::Str(String::from_utf8_lossy(item).into_owned().into()))
            .collect::<Vec<_>>();
        // No real pipe under the fake; report the fake pid as the notify fd so a
        // supervisor treats the unit as notify-capable and polls it.
        let notify_fd = if notify { pid } else { -1 };
        let op = if tty.is_some() {
            "spawn_with_tty"
        } else {
            "spawn_process_group"
        };
        let mut fields = vec![
            ("pid", pid.to_string()),
            ("command", command.clone()),
            ("argv", display_spawn_argv(&plan.argv0, &plan.argv)),
            ("detach", "true".to_string()),
            ("new_session", new_session.to_string()),
            ("ignore_hup", "true".to_string()),
            ("notify_fd", notify_fd.to_string()),
        ];
        if let Some(tty) = tty {
            fields.push(("tty", tty));
        }
        fields.extend(fake_placement(&plan));
        self.unix_fake_log(op, &fields, span)?;
        Ok(Value::ok(Value::Record(RecordMap::from([
            (Arc::from("pid"), Value::Int(pid)),
            (Arc::from("command"), Value::Str(command.into())),
            (Arc::from("argv"), Value::List(argv)),
            (Arc::from("detach"), Value::Bool(true)),
            (Arc::from("new_session"), Value::Bool(new_session)),
            (Arc::from("ignore_hup"), Value::Bool(true)),
            (Arc::from("notify_fd"), Value::Int(notify_fd)),
        ]))))
    }

    fn unix_fake_spawn_log(
        &mut self,
        plan: CommandPlan,
        log_path: String,
        stderr_path: Option<String>,
        notify: bool,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let pid = self.unix_next_pid;
        self.unix_next_pid += 1;
        let command = String::from_utf8_lossy(&plan.target).into_owned();
        let argv = std::iter::once(plan.argv0.as_slice())
            .chain(plan.argv.iter().map(Vec::as_slice))
            .map(|item| Value::Str(String::from_utf8_lossy(item).into_owned().into()))
            .collect::<Vec<_>>();
        let notify_fd = if notify { pid } else { -1 };
        let mut fields = vec![
            ("pid", pid.to_string()),
            ("command", command.clone()),
            ("argv", display_spawn_argv(&plan.argv0, &plan.argv)),
            ("log", "append".to_string()),
            ("log_path", log_path),
            ("detach", "true".to_string()),
            ("new_session", "false".to_string()),
            ("ignore_hup", "true".to_string()),
            ("notify_fd", notify_fd.to_string()),
        ];
        if let Some(path) = stderr_path {
            fields.push(("stderr_path", path));
        }
        fields.extend(fake_placement(&plan));
        self.unix_fake_log("spawn_process_group", &fields, span)?;
        Ok(Value::ok(Value::Record(RecordMap::from([
            (Arc::from("pid"), Value::Int(pid)),
            (Arc::from("command"), Value::Str(command.into())),
            (Arc::from("argv"), Value::List(argv)),
            (Arc::from("detach"), Value::Bool(true)),
            (Arc::from("new_session"), Value::Bool(false)),
            (Arc::from("ignore_hup"), Value::Bool(true)),
            (Arc::from("notify_fd"), Value::Int(notify_fd)),
        ]))))
    }

    fn unix_fake_logged_spawn(
        &mut self,
        plan: CommandPlan,
        logger_plan: CommandPlan,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let pid = self.unix_next_pid;
        self.unix_next_pid += 1;
        let log_pid = self.unix_next_pid;
        self.unix_next_pid += 1;
        let command = String::from_utf8_lossy(&plan.target).into_owned();
        let logger = String::from_utf8_lossy(&logger_plan.target).into_owned();
        let argv = std::iter::once(plan.argv0.as_slice())
            .chain(plan.argv.iter().map(Vec::as_slice))
            .map(|item| Value::Str(String::from_utf8_lossy(item).into_owned().into()))
            .collect::<Vec<_>>();
        let mut fields = vec![
            ("pid", pid.to_string()),
            ("log_pid", log_pid.to_string()),
            ("command", command.clone()),
            ("argv", display_spawn_argv(&plan.argv0, &plan.argv)),
            ("logger", logger),
            ("logger_argv", display_spawn_argv(&logger_plan.argv0, &logger_plan.argv)),
            ("detach", "true".to_string()),
            ("new_session", "false".to_string()),
            ("ignore_hup", "true".to_string()),
        ];
        fields.extend(fake_placement(&plan));
        self.unix_fake_log("spawn_logged_process_group", &fields, span)?;
        Ok(Value::ok(Value::Record(RecordMap::from([
            (Arc::from("pid"), Value::Int(pid)),
            (Arc::from("log_pid"), Value::Int(log_pid)),
            (Arc::from("command"), Value::Str(command.into())),
            (Arc::from("argv"), Value::List(argv)),
            (Arc::from("detach"), Value::Bool(true)),
            (Arc::from("new_session"), Value::Bool(false)),
            (Arc::from("ignore_hup"), Value::Bool(true)),
        ]))))
    }
}
