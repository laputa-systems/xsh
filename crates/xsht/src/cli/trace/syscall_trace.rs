
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod platform {
    use crate::xsht::cli::TraceFormat;
    use crate::xsht::cli::{CliOutput, TraceOptions};
    use crate::xsht::trace::{SyscallSummary, SyscallSummaryRenderer, SyscallTraceRecord};
    use rustix::io::Errno;
    use rustix::process::{Pid, WaitOptions, WaitStatus, wait, waitpid};
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsStr;
    use std::fs;
    use std::io::{self, Read};
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    pub(crate) fn run(options: TraceOptions) -> CliOutput {
        match Supervisor::new(options).run() {
            Ok(output) => output,
            Err(message) => CliOutput {
                status: 2,
                stdout: Vec::new(),
                stderr: format!("xsht trace: syscall tracing setup failed: {message}\n")
                    .into_bytes(),
                trace_text: String::new(),
                syscall_summary: None,
            },
        }
    }

    struct Supervisor {
        options: TraceOptions,
        tracees: BTreeMap<libc::pid_t, Tracee>,
        /// Children stopped before the event of the parent that created them.
        /// That event decides whether a child is traced or detached.
        held: BTreeSet<libc::pid_t>,
        records: Vec<SyscallTraceRecord>,
        root_pid: libc::pid_t,
        root_status: Option<u8>,
        /// Monotonic Instant at which the child process was spawned.
        wall_start: Instant,
        /// Unix epoch in microseconds at wall_start, for absolute syscall timestamps.
        wall_start_epoch_us: u64,
    }

    impl Supervisor {
        fn new(options: TraceOptions) -> Self {
            Self {
                options,
                tracees: BTreeMap::new(),
                held: BTreeSet::new(),
                records: Vec::new(),
                root_pid: 0,
                root_status: None,
                wall_start: Instant::now(),
                wall_start_epoch_us: 0,
            }
        }

        fn run(mut self) -> Result<CliOutput, String> {
            let trace_file = tempfile::Builder::new()
                .prefix("xsh-syscall-trace-")
                .tempfile()
                .map_err(|error| format!("failed to create trace file: {error}"))?;
            let child_args = child_args(&self.options, trace_file.path());
            let mut command = Command::new(xsht_exe()?);
            command
                .args(child_args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            unsafe {
                command.pre_exec(|| {
                    if libc::ptrace(
                        libc::PTRACE_TRACEME,
                        0,
                        std::ptr::null_mut::<libc::c_void>(),
                        std::ptr::null_mut::<libc::c_void>(),
                    ) == -1
                    {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }

            let mut child = command
                .spawn()
                .map_err(|error| format!("failed to start traced xsht: {error}"))?;
            self.root_pid = child.id() as libc::pid_t;
            // Record epoch at spawn time so syscall timestamps can be expressed as
            // Unix µs for correlation with XSH trace event start_time_us.
            self.wall_start = Instant::now();
            self.wall_start_epoch_us = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_micros().min(u64::MAX as u128) as u64);
            let wall_start = self.wall_start;
            let stdout = child.stdout.take().expect("piped child stdout");
            let stderr = child.stderr.take().expect("piped child stderr");
            let stdout_reader = thread::spawn(move || read_pipe(stdout));
            let stderr_reader = thread::spawn(move || read_pipe(stderr));

            let run_result = self.trace_child();
            if run_result.is_err() {
                self.kill_tracees();
            }

            let stdout = join_reader(stdout_reader, "stdout")?;
            let stderr = join_reader(stderr_reader, "stderr")?;
            drop(child);
            run_result?;

            let wall_time_ns = wall_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;

            let mut summary = SyscallSummary::from_records(&self.records);
            summary.wall_time_ns = Some(wall_time_ns);

            let trace_jsonl_raw = fs::read_to_string(trace_file.path())
                .map_err(|error| format!("failed to read child trace output: {error}"))?;

            // If the trace was written as JSONL, correlate syscall records with
            // XSH trace events to populate per-operation attribution.
            if self.options.format == TraceFormat::Jsonl {
                summary.attribute_operations(&self.records, &trace_jsonl_raw);
            }

            let mut rendered_trace = trace_jsonl_raw;
            append_syscall_summary(
                &mut rendered_trace,
                &self.options.format,
                &summary,
                self.options.top_syscalls,
            );

            let script_stderr = String::from_utf8_lossy(&stderr).into_owned();
            let trace_text = if let Some(path) = &self.options.file {
                fs::write(path, &rendered_trace)
                    .map_err(|error| format!("failed to write trace file '{path}': {error}"))?;
                String::new()
            } else {
                rendered_trace
            };

            Ok(CliOutput {
                status: self.root_status.unwrap_or(1),
                stdout,
                stderr: script_stderr.into_bytes(),
                trace_text,
                syscall_summary: Some(summary),
            })
        }

        fn trace_child(&mut self) -> Result<(), String> {
            let initial_status = wait_for_pid(self.root_pid)?;
            if !initial_status.stopped() {
                return Err("traced xsht exited before ptrace setup completed".to_string());
            }

            let program = process_name(self.root_pid);
            self.tracees.insert(
                self.root_pid,
                Tracee::new(program, true, ResumeMode::Syscall),
            );
            if let Err(error) = set_options(self.root_pid) {
                self.reconcile_ptrace_error(self.root_pid, error)?;
            } else if let Err(error) = resume_syscall(self.root_pid, 0) {
                self.reconcile_ptrace_error(self.root_pid, error)?;
            }

            while !self.tracees.is_empty() {
                let (pid, status) = match wait_any() {
                    Ok(event) => event,
                    Err(error) => return Err(self.pending_esrch_error().unwrap_or(error)),
                };
                if pid <= 0 {
                    continue;
                }
                self.handle_wait_status(pid, status)?;
            }
            // Their parent died before it reported them.
            for pid in std::mem::take(&mut self.held) {
                let _ = detach(pid, 0);
            }

            if let Some(error) = self.pending_esrch_error() {
                return Err(error);
            }
            Ok(())
        }

        fn handle_wait_status(
            &mut self,
            pid: libc::pid_t,
            status: WaitStatus,
        ) -> Result<(), String> {
            if self.record_terminal_status(pid, status) {
                return Ok(());
            }

            if let Some(error) = self
                .tracees
                .get(&pid)
                .and_then(|tracee| tracee.pending_esrch.as_ref())
            {
                return Err(format!(
                    "{error}; pid {pid} reported non-terminal status {status:?}"
                ));
            }

            if !status.stopped() {
                return Ok(());
            }

            if self.resume_mode(pid) == ResumeMode::Detach {
                if let Err(error) = detach(pid, 0) {
                    self.reconcile_ptrace_error(pid, error)?;
                } else {
                    self.tracees.remove(&pid);
                }
                return Ok(());
            }

            let signal = status.stopping_signal().unwrap_or(0);
            let event = ptrace_event(status.as_raw());
            if signal == libc::SIGSTOP && !self.tracees.contains_key(&pid) {
                self.held.insert(pid);
                return Ok(());
            }

            if signal == (libc::SIGTRAP | PTRACE_SYSCALL_STOP) {
                return self.handle_syscall_stop(pid);
            }

            if signal == libc::SIGTRAP && event != 0 {
                return self.handle_ptrace_event(pid, event);
            }

            if signal == libc::SIGSTOP {
                return self.start_tracee(pid);
            }

            let delivered = if signal == libc::SIGTRAP { 0 } else { signal };
            self.resume_tracee(pid, delivered)
        }

        /// Sets the options of a tracee at its first stop, and resumes it.
        fn start_tracee(&mut self, pid: libc::pid_t) -> Result<(), String> {
            if let Some(tracee) = self.tracees.get_mut(&pid)
                && !tracee.options_set
            {
                if let Err(error) = set_options(pid) {
                    return self.reconcile_ptrace_error(pid, error);
                }
                tracee.options_set = true;
            }
            self.resume_tracee(pid, 0)
        }

        /// Records the child a parent reported, and releases its held stop.
        fn add_child(&mut self, pid: libc::pid_t, program: String, mode: ResumeMode) -> Result<(), String> {
            self.tracees.entry(pid).or_insert_with(|| Tracee::new(program, false, mode));
            if !self.held.remove(&pid) {
                return Ok(());
            }
            if mode == ResumeMode::Syscall {
                return self.start_tracee(pid);
            }
            match detach(pid, 0) {
                Ok(()) => {
                    self.tracees.remove(&pid);
                    Ok(())
                }
                Err(error) => self.reconcile_ptrace_error(pid, error),
            }
        }

        fn record_terminal_status(&mut self, pid: libc::pid_t, status: WaitStatus) -> bool {
            if status.exited() || status.signaled() {
                self.held.remove(&pid);
            }
            if status.exited() {
                if pid == self.root_pid {
                    self.root_status = Some(status.exit_status().unwrap_or(0) as u8);
                }
                self.tracees.remove(&pid);
                true
            } else if status.signaled() {
                if pid == self.root_pid {
                    let signal = status.terminating_signal().unwrap_or(0);
                    self.root_status = Some((128 + signal).min(255) as u8);
                }
                self.tracees.remove(&pid);
                true
            } else {
                false
            }
        }

        fn pending_esrch_error(&self) -> Option<String> {
            self.tracees
                .values()
                .find_map(|tracee| tracee.pending_esrch.clone())
        }

        fn reconcile_ptrace_error(
            &mut self,
            pid: libc::pid_t,
            error: PtraceError,
        ) -> Result<(), String> {
            if !error.is_esrch() {
                return Err(error.into_message());
            }
            let Some(tracee) = self.tracees.get_mut(&pid) else {
                return Err(error.into_message());
            };
            if tracee.pending_esrch.is_none() {
                tracee.pending_esrch = Some(error.into_message());
            }
            Ok(())
        }

        fn handle_syscall_stop(&mut self, pid: libc::pid_t) -> Result<(), String> {
            let registers = match syscall_registers(pid) {
                Ok(registers) => registers,
                Err(error) => return self.reconcile_ptrace_error(pid, error),
            };
            let Some(tracee) = self.tracees.get_mut(&pid) else {
                return self.resume_syscall_tracee(pid, 0);
            };

            if let Some(active) = tracee.active.take() {
                let elapsed_ns = active.start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
                // Compute absolute Unix µs for the syscall entry.
                let offset_us = (active.start - self.wall_start)
                    .as_micros()
                    .min(u64::MAX as u128) as u64;
                let start_time_us = self.wall_start_epoch_us.saturating_add(offset_us);
                self.records.push(SyscallTraceRecord::new(
                    pid as u32,
                    tracee.program.clone(),
                    active.name,
                    syscall_return_is_error(registers.return_value),
                    elapsed_ns,
                    start_time_us,
                ));
            } else {
                tracee.active = Some(ActiveSyscall {
                    name: syscall_name(registers.number),
                    start: Instant::now(),
                });
            }

            self.resume_syscall_tracee(pid, 0)
        }

        fn handle_ptrace_event(&mut self, pid: libc::pid_t, event: i32) -> Result<(), String> {
            match event {
                libc::PTRACE_EVENT_FORK | libc::PTRACE_EVENT_VFORK => {
                    let child_pid = match event_pid(pid) {
                        Ok(child_pid) => child_pid,
                        Err(error) => return self.reconcile_ptrace_error(pid, error),
                    };
                    let program = self
                        .tracees
                        .get(&pid)
                        .map(|tracee| tracee.program.clone())
                        .unwrap_or_else(|| process_name(child_pid));
                    self.add_child(child_pid, program, ResumeMode::Detach)?;
                }
                libc::PTRACE_EVENT_CLONE => {
                    let child_pid = match event_pid(pid) {
                        Ok(child_pid) => child_pid,
                        Err(error) => return self.reconcile_ptrace_error(pid, error),
                    };
                    let program = self
                        .tracees
                        .get(&pid)
                        .map(|tracee| tracee.program.clone())
                        .unwrap_or_else(|| process_name(child_pid));
                    let mode = clone_resume_mode(pid, child_pid);
                    self.add_child(child_pid, program, mode)?;
                }
                libc::PTRACE_EVENT_EXEC => {
                    if let Some(tracee) = self.tracees.get_mut(&pid) {
                        tracee.program = process_name(pid);
                        tracee.active = None;
                        tracee.mode = ResumeMode::Syscall;
                    }
                }
                _ => {}
            }
            self.resume_tracee(pid, 0)
        }

        fn resume_mode(&self, pid: libc::pid_t) -> ResumeMode {
            self.tracees
                .get(&pid)
                .map(|tracee| tracee.mode)
                .unwrap_or(ResumeMode::Syscall)
        }

        fn resume_syscall_tracee(
            &mut self,
            pid: libc::pid_t,
            signal: libc::c_int,
        ) -> Result<(), String> {
            match resume_syscall(pid, signal) {
                Ok(()) => Ok(()),
                Err(error) => self.reconcile_ptrace_error(pid, error),
            }
        }

        fn resume_tracee(&mut self, pid: libc::pid_t, signal: libc::c_int) -> Result<(), String> {
            let result = match self.resume_mode(pid) {
                ResumeMode::Syscall => resume_syscall(pid, signal),
                ResumeMode::Detach => detach(pid, signal),
            };
            match result {
                Ok(()) => Ok(()),
                Err(error) => self.reconcile_ptrace_error(pid, error),
            }
        }

        fn kill_tracees(&self) {
            for pid in self.tracees.keys().copied() {
                let _ = unsafe {
                    libc::ptrace(
                        libc::PTRACE_KILL,
                        pid,
                        std::ptr::null_mut::<libc::c_void>(),
                        std::ptr::null_mut::<libc::c_void>(),
                    )
                };
            }
        }
    }

    struct Tracee {
        program: String,
        active: Option<ActiveSyscall>,
        options_set: bool,
        mode: ResumeMode,
        pending_esrch: Option<String>,
    }

    impl Tracee {
        fn new(program: String, options_set: bool, mode: ResumeMode) -> Self {
            Self {
                program,
                active: None,
                options_set,
                mode,
                pending_esrch: None,
            }
        }
    }

    #[derive(Clone, Copy, Eq, PartialEq)]
    enum ResumeMode {
        Syscall,
        Detach,
    }

    struct ActiveSyscall {
        name: String,
        start: Instant,
    }

    fn xsht_exe() -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(exe)
    }

    fn child_args(options: &TraceOptions, trace_path: &Path) -> Vec<String> {
        let mut args = vec!["trace".to_string()];
        // When JSONL format is requested, force raw per-event output so the
        // supervisor can parse individual event timestamps for syscall attribution.
        // Text format keeps the summary rendering for human-readable output.
        let use_raw = options.raw || options.format == TraceFormat::Jsonl;
        if use_raw {
            args.push("--raw".to_string());
        }
        match options.format {
            TraceFormat::Jsonl => {
                args.push("--trace-format".to_string());
                args.push("jsonl".to_string());
            }
            TraceFormat::Flamegraph => {
                args.push("--trace-format".to_string());
                args.push("flamegraph".to_string());
            }
            TraceFormat::Text => {}
        }
        args.push("--trace-file".to_string());
        args.push(trace_path.to_string_lossy().into_owned());
        args.push(options.script.clone());
        if !options.args.is_empty() {
            args.push("--".to_string());
            args.extend(options.args.clone());
        }
        args
    }

    fn append_syscall_summary(
        rendered_trace: &mut String,
        trace_format: &TraceFormat,
        summary: &SyscallSummary,
        top: usize,
    ) {
        if !rendered_trace.is_empty() && !rendered_trace.ends_with('\n') {
            rendered_trace.push('\n');
        }
        let rendered = match trace_format {
            TraceFormat::Text | TraceFormat::Flamegraph => {
                SyscallSummaryRenderer::new(top).render_text(summary)
            }
            TraceFormat::Jsonl => SyscallSummaryRenderer::new(top).render_jsonl(summary),
        };
        rendered_trace.push_str(&rendered);
    }

    fn read_pipe(mut pipe: impl Read) -> io::Result<Vec<u8>> {
        let mut output = Vec::new();
        pipe.read_to_end(&mut output)?;
        Ok(output)
    }

    fn join_reader(
        reader: thread::JoinHandle<io::Result<Vec<u8>>>,
        stream: &str,
    ) -> Result<Vec<u8>, String> {
        reader
            .join()
            .map_err(|_| format!("failed to join {stream} reader"))?
            .map_err(|error| format!("failed to read child {stream}: {error}"))
    }

    fn wait_for_pid(pid: libc::pid_t) -> Result<WaitStatus, String> {
        let target = Pid::from_raw(pid).ok_or_else(|| format!("invalid pid {pid}"))?;
        loop {
            match waitpid(Some(target), WaitOptions::empty()) {
                Ok(Some((_, status))) => return Ok(status),
                Ok(None) => continue,
                Err(error) if error == Errno::INTR => continue,
                Err(error) => {
                    return Err(format!("waitpid({pid}) failed: {}", io::Error::from(error)));
                }
            }
        }
    }

    fn wait_any() -> Result<(libc::pid_t, WaitStatus), String> {
        // rustix has no equivalent of these flags, so their bits pass through.
        // `__WNOTHREAD` keeps the wait to the tracees of this thread. The wait
        // is not `waitpid(None)`, which reports only children in the caller's
        // process group: a spawned child leaves it with `setpgid`.
        let options = WaitOptions::from_bits_retain((libc::__WALL | libc::__WNOTHREAD) as _);
        loop {
            match wait(options) {
                Ok(Some((pid, status))) => return Ok((pid.as_raw_pid(), status)),
                Ok(None) => continue,
                Err(error) if error == Errno::INTR => continue,
                Err(error) => {
                    return Err(format!("wait failed: {}", io::Error::from(error)));
                }
            }
        }
    }

    #[derive(Debug)]
    struct PtraceError {
        request: &'static str,
        pid: libc::pid_t,
        error: io::Error,
    }

    impl PtraceError {
        fn new(request: &'static str, pid: libc::pid_t, error: io::Error) -> Self {
            Self {
                request,
                pid,
                error,
            }
        }

        fn is_esrch(&self) -> bool {
            self.error.raw_os_error() == Some(libc::ESRCH)
        }

        fn into_message(self) -> String {
            format!("{} failed for pid {}: {}", self.request, self.pid, self.error)
        }
    }

    fn set_options(pid: libc::pid_t) -> Result<(), PtraceError> {
        let options = (libc::PTRACE_O_TRACESYSGOOD
            | libc::PTRACE_O_TRACEFORK
            | libc::PTRACE_O_TRACEVFORK
            | libc::PTRACE_O_TRACECLONE
            | libc::PTRACE_O_TRACEEXEC
            | PTRACE_O_EXITKILL) as usize;
        ptrace(
            libc::PTRACE_SETOPTIONS as libc::c_long,
            pid,
            std::ptr::null_mut(),
            options as *mut libc::c_void,
        )
        .map(|_| ())
        .map_err(|error| PtraceError::new("PTRACE_SETOPTIONS", pid, error))
    }

    fn resume_syscall(pid: libc::pid_t, signal: libc::c_int) -> Result<(), PtraceError> {
        ptrace(
            libc::PTRACE_SYSCALL as libc::c_long,
            pid,
            std::ptr::null_mut(),
            signal as usize as *mut libc::c_void,
        )
        .map(|_| ())
        .map_err(|error| PtraceError::new("PTRACE_SYSCALL", pid, error))
    }

    fn detach(pid: libc::pid_t, signal: libc::c_int) -> Result<(), PtraceError> {
        ptrace(
            libc::PTRACE_DETACH as libc::c_long,
            pid,
            std::ptr::null_mut(),
            signal as usize as *mut libc::c_void,
        )
        .map(|_| ())
        .map_err(|error| PtraceError::new("PTRACE_DETACH", pid, error))
    }

    fn clone_resume_mode(parent_pid: libc::pid_t, child_pid: libc::pid_t) -> ResumeMode {
        match (thread_group_id(parent_pid), thread_group_id(child_pid)) {
            (Some(parent_tgid), Some(child_tgid)) if parent_tgid != child_tgid => {
                ResumeMode::Detach
            }
            _ => ResumeMode::Syscall,
        }
    }

    fn thread_group_id(pid: libc::pid_t) -> Option<libc::pid_t> {
        let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        text.lines().find_map(|line| {
            line.strip_prefix("Tgid:")
                .and_then(|value| value.trim().parse().ok())
        })
    }

    struct SyscallRegisters {
        number: i64,
        return_value: i64,
    }

    #[cfg(target_arch = "x86_64")]
    fn syscall_registers(pid: libc::pid_t) -> Result<SyscallRegisters, PtraceError> {
        let mut registers = unsafe { std::mem::zeroed::<libc::user_regs_struct>() };
        ptrace(
            libc::PTRACE_GETREGS as libc::c_long,
            pid,
            std::ptr::null_mut(),
            (&mut registers as *mut libc::user_regs_struct).cast(),
        )
        .map(|_| SyscallRegisters {
            number: registers.orig_rax as i64,
            return_value: registers.rax as i64,
        })
        .map_err(|error| PtraceError::new("PTRACE_GETREGS", pid, error))
    }

    #[cfg(target_arch = "aarch64")]
    fn syscall_registers(pid: libc::pid_t) -> Result<SyscallRegisters, PtraceError> {
        let mut registers = unsafe { std::mem::zeroed::<libc::user_regs_struct>() };
        let mut iovec = libc::iovec {
            iov_base: (&mut registers as *mut libc::user_regs_struct).cast(),
            iov_len: std::mem::size_of::<libc::user_regs_struct>(),
        };
        ptrace(
            libc::PTRACE_GETREGSET as libc::c_long,
            pid,
            NT_PRSTATUS as usize as *mut libc::c_void,
            (&mut iovec as *mut libc::iovec).cast(),
        )
        .map(|_| SyscallRegisters {
            number: registers.regs[8] as i64,
            return_value: registers.regs[0] as i64,
        })
        .map_err(|error| PtraceError::new("PTRACE_GETREGSET", pid, error))
    }

    fn event_pid(pid: libc::pid_t) -> Result<libc::pid_t, PtraceError> {
        let mut message = 0 as libc::c_ulong;
        ptrace(
            libc::PTRACE_GETEVENTMSG as libc::c_long,
            pid,
            std::ptr::null_mut(),
            (&mut message as *mut libc::c_ulong).cast(),
        )
        .map(|_| message as libc::pid_t)
        .map_err(|error| PtraceError::new("PTRACE_GETEVENTMSG", pid, error))
    }

    fn ptrace(
        request: libc::c_long,
        pid: libc::pid_t,
        addr: *mut libc::c_void,
        data: *mut libc::c_void,
    ) -> io::Result<libc::c_long> {
        let result = unsafe { libc::ptrace(request as _, pid, addr, data) };
        if result == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(result)
        }
    }

    fn ptrace_event(status: libc::c_int) -> libc::c_int {
        status >> 16
    }

    fn syscall_return_is_error(value: i64) -> bool {
        (-4095..0).contains(&value)
    }

    fn process_name(pid: libc::pid_t) -> String {
        let comm = PathBuf::from(format!("/proc/{pid}/comm"));
        if let Ok(text) = fs::read_to_string(comm) {
            let text = text.trim();
            if !text.is_empty() {
                return text.to_string();
            }
        }

        let exe = PathBuf::from(format!("/proc/{pid}/exe"));
        if let Ok(path) = fs::read_link(exe)
            && let Some(name) = path.file_name().and_then(OsStr::to_str)
            && !name.is_empty()
        {
            return name.to_string();
        }

        format!("pid:{pid}")
    }

    fn syscall_name(number: i64) -> String {
        let Ok(id) = usize::try_from(number) else {
            return format!("syscall_{number}");
        };
        syscalls::Sysno::new(id)
            .map(|syscall| syscall.name().to_string())
            .unwrap_or_else(|| format!("syscall_{number}"))
    }

    const PTRACE_O_EXITKILL: libc::c_int = 1 << 20;
    const PTRACE_SYSCALL_STOP: libc::c_int = 0x80;

    #[cfg(target_arch = "aarch64")]
    const NT_PRSTATUS: libc::c_int = 1;

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::Write;
        use std::os::fd::FromRawFd;
        use std::time::Duration;

        const HELPER_ENV: &str = "XSHT_TRACE_EXIT_RACE_HELPER";
        const LEADER_HELPER_ENV: &str = "XSHT_TRACE_LEADER_EXIT_RACE_HELPER";
        const WAIT_TIMEOUT: Duration = Duration::from_secs(10);
        const CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);

        fn test_options() -> TraceOptions {
            TraceOptions {
                script: String::new(),
                args: Vec::new(),
                raw: false,
                format: TraceFormat::Text,
                file: None,
                syscalls: true,
                top_syscalls: 10,
                limit: 0,
            }
        }

        fn wait_options(extra: libc::c_int) -> WaitOptions {
            WaitOptions::from_bits_retain((libc::__WALL | extra) as _)
        }

        fn wait_tracked(
            tracked: &[libc::pid_t],
            deadline: Instant,
        ) -> Result<(libc::pid_t, WaitStatus), String> {
            loop {
                for &pid in tracked {
                    let target = Pid::from_raw(pid).ok_or_else(|| format!("invalid pid {pid}"))?;
                    match waitpid(Some(target), wait_options(libc::WNOHANG)) {
                        Ok(Some((_, status))) => return Ok((pid, status)),
                        Ok(None) => {}
                        Err(error) if error == Errno::INTR || error == Errno::CHILD => {}
                        Err(error) => {
                            return Err(format!(
                                "waitpid({pid}) failed: {}",
                                io::Error::from(error)
                            ));
                        }
                    }
                }
                if Instant::now() >= deadline {
                    return Err(format!("timed out waiting for tracees {tracked:?}"));
                }
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_for_pid_bounded(pid: libc::pid_t, deadline: Instant) -> Result<WaitStatus, String> {
            let target = Pid::from_raw(pid).ok_or_else(|| format!("invalid pid {pid}"))?;
            loop {
                match waitpid(Some(target), wait_options(libc::WNOHANG)) {
                    Ok(Some((_, status))) => return Ok(status),
                    Ok(None) => {}
                    Err(error) if error == Errno::INTR => {}
                    Err(error) => {
                        return Err(format!(
                            "waitpid({pid}) failed: {}",
                            io::Error::from(error)
                        ));
                    }
                }
                if Instant::now() >= deadline {
                    return Err(format!("timed out waiting for pid {pid}"));
                }
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_worker_terminal_bounded(
            worker: libc::pid_t,
            deadline: Instant,
        ) -> Result<(), String> {
            loop {
                // SAFETY: zero initializes Linux siginfo_t for waitid.
                let mut info = unsafe { std::mem::zeroed::<libc::siginfo_t>() };
                // SAFETY: info is writable and worker is a traced child TID.
                let result = unsafe {
                    libc::waitid(
                        libc::P_PID,
                        worker as _,
                        &mut info,
                        libc::WEXITED
                            | libc::WNOWAIT
                            | libc::__WALL
                            | libc::WNOHANG,
                    )
                };
                if result == 0 {
                    // SAFETY: waitid populated info on success.
                    if unsafe { info.si_pid() } == worker {
                        return Ok(());
                    }
                } else {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(libc::EINTR) {
                        return Err(format!("waitid({worker}) failed: {error}"));
                    }
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "timed out waiting for worker {worker} to terminate"
                    ));
                }
                thread::sleep(Duration::from_millis(1));
            }
        }

        struct HelperChild {
            tracked: Vec<libc::pid_t>,
        }

        impl HelperChild {
            fn new(child: std::process::Child) -> Self {
                let root = child.id() as libc::pid_t;
                Self {
                    tracked: vec![root],
                }
            }

            fn track(&mut self, pid: libc::pid_t) {
                if !self.tracked.contains(&pid) {
                    self.tracked.push(pid);
                }
            }
        }

        impl Drop for HelperChild {
            fn drop(&mut self) {
                let deadline = Instant::now() + CLEANUP_TIMEOUT;
                let mut live = Vec::new();
                for &pid in &self.tracked {
                    let Some(target) = Pid::from_raw(pid) else {
                        continue;
                    };
                    match waitpid(Some(target), wait_options(libc::WNOHANG)) {
                        Ok(Some((_, status))) if status.exited() || status.signaled() => {}
                        Err(Errno::CHILD) => {}
                        Ok(_) | Err(Errno::INTR) => live.push(pid),
                        Err(_) => {}
                    }
                }
                for &pid in &live {
                    // SAFETY: pid was just observed live and kill has no pointer arguments.
                    let _ = unsafe { libc::kill(pid, libc::SIGKILL) };
                }
                loop {
                    let mut pending = false;
                    for &pid in &live {
                        let Some(target) = Pid::from_raw(pid) else {
                            continue;
                        };
                        match waitpid(Some(target), wait_options(libc::WNOHANG)) {
                            Ok(Some((_, status))) if status.exited() || status.signaled() => {}
                            Err(Errno::CHILD) => {}
                            Ok(_) | Err(Errno::INTR) => pending = true,
                            Err(_) => {}
                        }
                    }
                    if !pending || Instant::now() >= deadline {
                        break;
                    }
                    thread::sleep(Duration::from_millis(1));
                }
            }
        }

        fn maybe_run_exit_race_helper() -> bool {
            let Ok(spec) = std::env::var(HELPER_ENV) else {
                return false;
            };
            let (go_fd, tid_fd) = spec
                .split_once(':')
                .and_then(|(a, b)| Some((a.parse::<libc::c_int>().ok()?, b.parse::<libc::c_int>().ok()?)))
                .expect("valid helper fd pair");
            std::thread::spawn(move || {
                // SAFETY: gettid has no pointer arguments.
                let tid = unsafe { libc::syscall(libc::SYS_gettid) } as libc::pid_t;
                let bytes = tid.to_ne_bytes();
                // SAFETY: tid_fd is an inherited pipe write end and bytes is initialized.
                let written = unsafe { libc::write(tid_fd, bytes.as_ptr().cast(), bytes.len()) };
                assert_eq!(written, bytes.len() as isize);
                // SAFETY: tid_fd is owned by this worker thread.
                unsafe { libc::close(tid_fd) };
                // SAFETY: getpid has no pointer arguments; tgkill stops only this worker thread.
                unsafe {
                    let pid = libc::getpid();
                    libc::syscall(libc::SYS_tgkill, pid, tid, libc::SIGSTOP);
                }
                loop {
                    // SAFETY: getpid has no pointer arguments.
                    unsafe { libc::syscall(libc::SYS_getpid) };
                }
            });
            let mut byte = 0u8;
            // SAFETY: go_fd is an inherited pipe read end and byte is a valid 1-byte buffer.
            let n = unsafe { libc::read(go_fd, (&mut byte as *mut u8).cast(), 1) };
            if n != 1 {
                // SAFETY: immediate process termination without running destructors.
                unsafe { libc::_exit(93) };
            }
            // SAFETY: exit_group terminates all threads in the process with status 37.
            unsafe { libc::syscall(libc::SYS_exit_group, 37) };
            // SAFETY: fallback immediate exit if exit_group returns.
            unsafe { libc::_exit(94) };
        }

        fn spawn_stopped_worker_fixture(
            test_name: &str,
        ) -> (Supervisor, libc::pid_t, std::fs::File, HelperChild) {
            let mut go_fds = [0; 2];
            let mut tid_fds = [0; 2];
            // SAFETY: both arrays have space for two pipe descriptors.
            assert_eq!(unsafe { libc::pipe(go_fds.as_mut_ptr()) }, 0);
            // SAFETY: both arrays have space for two pipe descriptors.
            assert_eq!(unsafe { libc::pipe(tid_fds.as_mut_ptr()) }, 0);
            // SAFETY: tid_fds[0] is a valid pipe read end; setting O_NONBLOCK is safe.
            let flags = unsafe { libc::fcntl(tid_fds[0], libc::F_GETFL) };
            assert!(flags >= 0);
            // SAFETY: tid_fds[0] is a valid pipe read end.
            assert_eq!(unsafe { libc::fcntl(tid_fds[0], libc::F_SETFL, flags | libc::O_NONBLOCK) }, 0);

            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", test_name, "--nocapture", "--test-threads=1"])
                .env(HELPER_ENV, format!("{}:{}", go_fds[0], tid_fds[1]))
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let parent_go_write = go_fds[1];
            let parent_tid_read = tid_fds[0];
            // SAFETY: pre_exec only closes unused parent pipe ends and enables PTRACE_TRACEME.
            unsafe {
                command.pre_exec(move || {
                    libc::close(parent_go_write);
                    libc::close(parent_tid_read);
                    if libc::ptrace(
                        libc::PTRACE_TRACEME,
                        0,
                        std::ptr::null_mut::<libc::c_void>(),
                        std::ptr::null_mut::<libc::c_void>(),
                    ) == -1
                    {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }

            let child = command.spawn().unwrap();
            let root = child.id() as libc::pid_t;
            let mut helper = HelperChild::new(child);
            // SAFETY: each descriptor is transferred once to close or wrap in File.
            drop(unsafe { std::fs::File::from_raw_fd(go_fds[0]) });
            // SAFETY: each descriptor is transferred once.
            drop(unsafe { std::fs::File::from_raw_fd(tid_fds[1]) });
            // SAFETY: each descriptor is transferred once.
            let go_write = unsafe { std::fs::File::from_raw_fd(go_fds[1]) };
            // SAFETY: each descriptor is transferred once.
            let tid_read = unsafe { std::fs::File::from_raw_fd(tid_fds[0]) };

            let mut supervisor = Supervisor::new(test_options());
            supervisor.root_pid = root;
            supervisor
                .tracees
                .insert(root, Tracee::new("root".to_string(), true, ResumeMode::Syscall));

            let deadline = Instant::now() + WAIT_TIMEOUT;
            assert!(wait_for_pid_bounded(root, deadline).unwrap().stopped());
            set_options(root).unwrap();
            ptrace(libc::PTRACE_CONT as _, root, std::ptr::null_mut(), std::ptr::null_mut()).unwrap();

            let mut tid_buf = [0u8; std::mem::size_of::<libc::pid_t>()];
            let mut tid_len = 0usize;
            let mut worker_tid = None;

            loop {
                let (pid, status) = wait_tracked(&helper.tracked, deadline).unwrap();
                if worker_tid.is_none() {
                    // SAFETY: tid_fds[0] is owned by tid_read and tid_buf slice is valid.
                    let n = unsafe {
                        libc::read(
                            tid_fds[0],
                            tid_buf[tid_len..].as_mut_ptr().cast(),
                            tid_buf.len() - tid_len,
                        )
                    };
                    if n > 0 {
                        tid_len += n as usize;
                        if tid_len == tid_buf.len() {
                            worker_tid = Some(libc::pid_t::from_ne_bytes(tid_buf));
                        }
                    }
                }
                if status.exited() || status.signaled() {
                    assert_ne!(pid, root, "root exited early: {status:?}");
                    supervisor.tracees.remove(&pid);
                    continue;
                }
                if !status.stopped() {
                    continue;
                }
                let signal = status.stopping_signal().unwrap_or(0);
                let event = ptrace_event(status.as_raw());
                if signal == libc::SIGTRAP && event == libc::PTRACE_EVENT_CLONE {
                    let cloned = event_pid(pid).unwrap();
                    helper.track(cloned);
                    supervisor
                        .tracees
                        .entry(cloned)
                        .or_insert_with(|| Tracee::new("worker".to_string(), false, ResumeMode::Syscall));
                    ptrace(libc::PTRACE_CONT as _, pid, std::ptr::null_mut(), std::ptr::null_mut()).unwrap();
                    continue;
                }

                if worker_tid == Some(pid) && signal == (libc::SIGTRAP | PTRACE_SYSCALL_STOP) {
                    drop(tid_read);
                    return (supervisor, pid, go_write, helper);
                }

                if signal == libc::SIGSTOP {
                    let tracee = supervisor
                        .tracees
                        .entry(pid)
                        .or_insert_with(|| Tracee::new("worker".to_string(), false, ResumeMode::Syscall));
                    if !tracee.options_set {
                        set_options(pid).unwrap();
                        tracee.options_set = true;
                    }
                    if worker_tid == Some(pid) {
                        resume_syscall(pid, 0).unwrap();
                    } else {
                        ptrace(libc::PTRACE_CONT as _, pid, std::ptr::null_mut(), std::ptr::null_mut()).unwrap();
                    }
                    continue;
                }

                let delivered = if signal == (libc::SIGTRAP | PTRACE_SYSCALL_STOP)
                    || signal == libc::SIGTRAP
                {
                    0
                } else {
                    signal
                };
                ptrace(
                    libc::PTRACE_CONT as _,
                    pid,
                    std::ptr::null_mut(),
                    delivered as usize as *mut libc::c_void,
                )
                .unwrap();
            }
        }

        fn drain_tracees(supervisor: &mut Supervisor) -> Result<(), String> {
            while !supervisor.tracees.is_empty() {
                let pids: Vec<_> = supervisor.tracees.keys().copied().collect();
                let (pid, status) = wait_tracked(&pids, Instant::now() + WAIT_TIMEOUT)?;
                supervisor.handle_wait_status(pid, status)?;
            }
            Ok(())
        }

        fn maybe_run_leader_exit_race_helper() -> bool {
            if std::env::var_os(LEADER_HELPER_ENV).is_none() {
                return false;
            }
            let _worker = std::thread::spawn(|| {
                loop {
                    // SAFETY: getpid has no pointer arguments.
                    unsafe { libc::syscall(libc::SYS_getpid) };
                }
            });
            // SAFETY: getpid has no pointer arguments; the thread-group leader has tid == pid.
            let leader = unsafe { libc::getpid() };
            // SAFETY: tgkill stops only the traced thread-group leader.
            unsafe {
                libc::syscall(libc::SYS_tgkill, leader, leader, libc::SIGSTOP);
            }
            loop {
                // SAFETY: pause has no pointer arguments.
                unsafe { libc::pause() };
            }
        }

        fn spawn_leader_killed_fixture(
            test_name: &str,
        ) -> (Supervisor, libc::pid_t, libc::pid_t, HelperChild) {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", test_name, "--nocapture", "--test-threads=1"])
                .env(LEADER_HELPER_ENV, "1")
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // SAFETY: pre_exec only enables PTRACE_TRACEME.
            unsafe {
                command.pre_exec(|| {
                    if libc::ptrace(
                        libc::PTRACE_TRACEME,
                        0,
                        std::ptr::null_mut::<libc::c_void>(),
                        std::ptr::null_mut::<libc::c_void>(),
                    ) == -1
                    {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let child = command.spawn().unwrap();
            let root = child.id() as libc::pid_t;
            let mut helper = HelperChild::new(child);
            let mut supervisor = Supervisor::new(test_options());
            supervisor.root_pid = root;
            supervisor
                .tracees
                .insert(root, Tracee::new("root".to_string(), true, ResumeMode::Syscall));

            let deadline = Instant::now() + WAIT_TIMEOUT;
            assert!(wait_for_pid_bounded(root, deadline).unwrap().stopped());
            set_options(root).unwrap();
            ptrace(
                libc::PTRACE_CONT as _,
                root,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
            .unwrap();

            let mut clones = Vec::new();
            let mut root_ready = false;
            while !root_ready {
                let (pid, status) = wait_tracked(&helper.tracked, deadline).unwrap();
                if status.exited() || status.signaled() {
                    panic!("leader fixture pid {pid} exited early: {status:?}");
                }
                if !status.stopped() {
                    continue;
                }
                let signal = status.stopping_signal().unwrap_or(0);
                let event = ptrace_event(status.as_raw());
                if signal == libc::SIGTRAP && event == libc::PTRACE_EVENT_CLONE {
                    let child_pid = event_pid(pid).unwrap();
                    helper.track(child_pid);
                    clones.push(child_pid);
                    supervisor.tracees.entry(child_pid).or_insert_with(|| {
                        Tracee::new("worker".to_string(), false, ResumeMode::Syscall)
                    });
                    ptrace(
                        libc::PTRACE_CONT as _,
                        pid,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                    .unwrap();
                    continue;
                }
                if pid == root && signal == libc::SIGSTOP {
                    root_ready = true;
                    continue;
                }
                let tracee = supervisor.tracees.get_mut(&pid).unwrap();
                if !tracee.options_set {
                    set_options(pid).unwrap();
                    tracee.options_set = true;
                }
                ptrace(
                    libc::PTRACE_CONT as _,
                    pid,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
                .unwrap();
            }
            let worker = *clones.last().expect("helper worker clone");
            assert!(clones.len() >= 2, "expected test thread and worker clones");
            // SAFETY: root is the live traced thread-group leader just observed stopped.
            assert_eq!(unsafe { libc::kill(root, libc::SIGKILL) }, 0);
            wait_worker_terminal_bounded(worker, Instant::now() + WAIT_TIMEOUT).unwrap();
            (supervisor, root, worker, helper)
        }

        #[test]
        fn traces_a_child_outside_the_tracer_process_group() {
            let (send, receive) = std::sync::mpsc::channel();
            thread::spawn(move || {
                let mut command = Command::new("/bin/sh");
                command.args(["-c", "exit 37"]).process_group(0);
                // SAFETY: pre_exec only enables PTRACE_TRACEME.
                unsafe {
                    command.pre_exec(|| {
                        if libc::ptrace(libc::PTRACE_TRACEME, 0,
                            std::ptr::null_mut::<libc::c_void>(),
                            std::ptr::null_mut::<libc::c_void>()) == -1 {
                            return Err(io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
                let mut supervisor = Supervisor::new(test_options());
                supervisor.root_pid = command.spawn().unwrap().id() as libc::pid_t;
                let result = supervisor.trace_child();
                let _ = send.send((result, supervisor.root_status));
            });
            let (result, status) = receive.recv_timeout(WAIT_TIMEOUT).expect("the tracer missed a stop");
            assert_eq!(result, Ok(()));
            assert_eq!(status, Some(37));
        }

        #[test]
        fn preserves_child_first_spawn_stop_until_parent_event() {
            const SPAWN_HELPER: &str = "XSHT_TRACE_CHILD_FIRST_SPAWN_HELPER";
            if std::env::var_os(SPAWN_HELPER).is_some() {
                let args = [c"sh".as_ptr().cast_mut(), c"-c".as_ptr().cast_mut(),
                    c"exit 37".as_ptr().cast_mut(), std::ptr::null_mut()];
                let env = [std::ptr::null_mut()];
                let mut pid = 0;
                // SAFETY: all C strings and null-terminated pointer arrays outlive
                // posix_spawn, which initializes pid on success.
                let result = unsafe {
                    libc::posix_spawn(&mut pid, c"/bin/sh".as_ptr(),
                        std::ptr::null(), std::ptr::null(), args.as_ptr(), env.as_ptr())
                };
                assert_eq!(result, 0);
                let status = wait_for_pid_bounded(pid, Instant::now() + WAIT_TIMEOUT).unwrap();
                assert_eq!(status.exit_status(), Some(37));
                return;
            }

            let test_name = "xsht::cli::trace::syscall_trace::platform::tests::preserves_child_first_spawn_stop_until_parent_event";
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args(["--exact", test_name, "--nocapture", "--test-threads=1"])
                .env(SPAWN_HELPER, "1").stdout(Stdio::null()).stderr(Stdio::null());
            // SAFETY: pre_exec only enables PTRACE_TRACEME.
            unsafe {
                command.pre_exec(|| {
                    if libc::ptrace(libc::PTRACE_TRACEME, 0,
                        std::ptr::null_mut::<libc::c_void>(),
                        std::ptr::null_mut::<libc::c_void>()) == -1 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let root_child = command.spawn().unwrap();
            let root = root_child.id() as libc::pid_t;
            let mut helper = HelperChild::new(root_child);
            let mut supervisor = Supervisor::new(test_options());
            supervisor.root_pid = root;
            supervisor.tracees.insert(root, Tracee::new("root".to_string(), true, ResumeMode::Syscall));
            let deadline = Instant::now() + WAIT_TIMEOUT;
            assert!(wait_for_pid_bounded(root, deadline).unwrap().stopped());
            set_options(root).unwrap();
            ptrace(libc::PTRACE_CONT as _, root, std::ptr::null_mut(), std::ptr::null_mut()).unwrap();

            // Consume only known TIDs until a process-spawn parent event gives
            // us the child PID. Deliberately dispatch its initial wait first.
            loop {
                let (pid, status) = wait_tracked(&helper.tracked, deadline).unwrap();
                assert!(status.stopped(), "fixture exited before spawn: {status:?}");
                let event = ptrace_event(status.as_raw());
                if matches!(event, libc::PTRACE_EVENT_FORK | libc::PTRACE_EVENT_VFORK | libc::PTRACE_EVENT_CLONE) {
                    let spawned = event_pid(pid).unwrap();
                    helper.track(spawned);
                    if event != libc::PTRACE_EVENT_CLONE || clone_resume_mode(pid, spawned) == ResumeMode::Detach {
                        let first = wait_for_pid_bounded(spawned, deadline).unwrap();
                        assert_eq!(first.stopping_signal(), Some(libc::SIGSTOP));
                        supervisor.handle_wait_status(spawned, first).unwrap();
                        // PTRACE_GETSIGINFO succeeds only while this consumed
                        // stop remains acknowledged by the tracer. The old
                        // unknown-PID fallback resumes it immediately.
                        // SAFETY: siginfo is writable and spawned is owned by this tracer.
                        let mut info = unsafe { std::mem::zeroed::<libc::siginfo_t>() };
                        let still_stopped = ptrace(libc::PTRACE_GETSIGINFO as _, spawned,
                            std::ptr::null_mut(), (&mut info as *mut libc::siginfo_t).cast());
                        assert!(still_stopped.is_ok(), "child resumed before parent event: {still_stopped:?}");
                        supervisor.handle_wait_status(pid, status).unwrap();
                        assert!(!supervisor.tracees.contains_key(&spawned), "spawned process was not detached");
                        drain_tracees(&mut supervisor).unwrap();
                        assert_eq!(supervisor.root_status, Some(0));
                        break;
                    }
                    supervisor.tracees.insert(spawned, Tracee::new("worker".to_string(), false, ResumeMode::Syscall));
                }
                if let Some(tracee) = supervisor.tracees.get_mut(&pid) && !tracee.options_set {
                    set_options(pid).unwrap();
                    tracee.options_set = true;
                }
                ptrace(libc::PTRACE_CONT as _, pid, std::ptr::null_mut(), std::ptr::null_mut()).unwrap();
            }
        }

        #[test]
        fn resume_worker_after_group_exit_preserves_leader_status() {
            if maybe_run_exit_race_helper() {
                return;
            }
            let (mut supervisor, worker, mut go_write, _helper) = spawn_stopped_worker_fixture(
                "xsht::cli::trace::syscall_trace::platform::tests::resume_worker_after_group_exit_preserves_leader_status",
            );

            go_write.write_all(b"x").unwrap();
            wait_worker_terminal_bounded(worker, Instant::now() + WAIT_TIMEOUT).unwrap();

            let resumed = supervisor.resume_tracee(worker, 0);
            assert!(resumed.is_ok(), "{resumed:?}");
            let expected = format!("PTRACE_SYSCALL failed for pid {worker}: No such process (os error 3)");
            let pending = supervisor
                .tracees
                .get(&worker)
                .and_then(|tracee| tracee.pending_esrch.as_deref());
            assert_eq!(pending, Some(expected.as_str()));
            drain_tracees(&mut supervisor).unwrap();
            assert_eq!(supervisor.root_status, Some(37));
        }

        #[test]
        fn handle_syscall_stop_after_group_exit_preserves_leader_status() {
            if maybe_run_exit_race_helper() {
                return;
            }
            let (mut supervisor, worker, mut go_write, _helper) = spawn_stopped_worker_fixture(
                "xsht::cli::trace::syscall_trace::platform::tests::handle_syscall_stop_after_group_exit_preserves_leader_status",
            );

            go_write.write_all(b"x").unwrap();
            wait_worker_terminal_bounded(worker, Instant::now() + WAIT_TIMEOUT).unwrap();

            let handled = supervisor.handle_syscall_stop(worker);
            assert!(handled.is_ok(), "{handled:?}");
            let pending = supervisor
                .tracees
                .get(&worker)
                .and_then(|tracee| tracee.pending_esrch.as_deref());
            assert!(
                pending.is_some_and(|error| error.contains(&format!(
                    "failed for pid {worker}: No such process (os error 3)"
                ))),
                "{pending:?}"
            );
            drain_tracees(&mut supervisor).unwrap();
            assert_eq!(supervisor.root_status, Some(37));
        }

        #[test]
        fn resume_leader_esrch_with_unreaped_worker_preserves_leader_status() {
            if maybe_run_leader_exit_race_helper() {
                return;
            }
            let test_name = "xsht::cli::trace::syscall_trace::platform::tests::resume_leader_esrch_with_unreaped_worker_preserves_leader_status";
            let (pid_sender, pid_receiver) = std::sync::mpsc::channel();
            let (result_sender, result_receiver) = std::sync::mpsc::channel();
            let tracer = thread::spawn(move || {
                let (mut supervisor, root, worker, _helper) = spawn_leader_killed_fixture(test_name);
                let _ = pid_sender.send((root, worker));
                let resumed = supervisor.resume_tracee(root, 0);
                let pending = supervisor
                    .tracees
                    .get(&root)
                    .and_then(|tracee| tracee.pending_esrch.clone());
                let drained = if resumed.is_ok() {
                    drain_tracees(&mut supervisor)
                } else {
                    Ok(())
                };
                let _ = result_sender.send((resumed, pending, drained, supervisor.root_status));
            });

            let (root, worker) = match pid_receiver.recv_timeout(WAIT_TIMEOUT) {
                Ok(pids) => pids,
                Err(error) => {
                    let _ = tracer.join();
                    panic!("leader fixture setup failed: {error}");
                }
            };

            match result_receiver.recv_timeout(WAIT_TIMEOUT) {
                Ok((resumed, pending, drained, root_status)) => {
                    tracer.join().expect("leader tracer thread");
                    assert!(resumed.is_ok(), "{resumed:?}");
                    let expected = format!("PTRACE_SYSCALL failed for pid {root}: No such process (os error 3)");
                    assert_eq!(pending.as_deref(), Some(expected.as_str()));
                    drained.unwrap();
                    assert_eq!(root_status, Some(128 + libc::SIGKILL as u8));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let deadline = Instant::now() + CLEANUP_TIMEOUT;
                    let _ = wait_for_pid_bounded(worker, deadline);
                    if result_receiver.recv_timeout(CLEANUP_TIMEOUT).is_ok() {
                        let _ = tracer.join();
                    }
                    panic!("timed out waiting for resume of pid {root}");
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = tracer.join();
                    panic!("leader tracer thread did not report a result");
                }
            }
        }

        #[test]
        fn pending_esrch_rejects_nonterminal_stop() {
            if maybe_run_exit_race_helper() {
                return;
            }
            let (mut supervisor, _worker, _go_write, _helper) = spawn_stopped_worker_fixture(
                "xsht::cli::trace::syscall_trace::platform::tests::pending_esrch_rejects_nonterminal_stop",
            );
            let root = supervisor.root_pid;
            let resumed = supervisor.resume_tracee(root, 0);
            assert!(resumed.is_ok(), "{resumed:?}");
            let pending = format!("PTRACE_SYSCALL failed for pid {root}: No such process (os error 3)");
            let marked = supervisor
                .tracees
                .get(&root)
                .and_then(|tracee| tracee.pending_esrch.as_deref());
            assert_eq!(marked, Some(pending.as_str()));

            // SAFETY: root is a live traced process; SIGSTOP only stops it.
            assert_eq!(unsafe { libc::kill(root, libc::SIGSTOP) }, 0);
            let (pid, status) =
                wait_tracked(&[root], Instant::now() + WAIT_TIMEOUT).unwrap();
            assert_eq!(pid, root);
            let error = supervisor.handle_wait_status(pid, status).unwrap_err();
            assert!(error.contains(&pending), "{error}");
        }

        #[test]
        fn resume_tracee_reports_unexplained_esrch() {
            // SAFETY: child exits immediately without touching Rust state.
            let pid = unsafe { libc::fork() };
            assert!(pid >= 0);
            if pid == 0 {
                // SAFETY: immediate exit in child.
                unsafe { libc::_exit(0) };
            }
            let status = wait_for_pid_bounded(pid, Instant::now() + WAIT_TIMEOUT).unwrap();
            assert!(status.exited());

            let mut supervisor = Supervisor::new(test_options());
            let error = supervisor.resume_tracee(pid, 0).unwrap_err();
            assert!(
                error.contains(&format!("PTRACE_SYSCALL failed for pid {pid}:")),
                "{error}"
            );
        }
    }
}

#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "x86_64", target_arch = "aarch64"))
))]
mod platform {
    use crate::xsht::cli::{CliOutput, TraceOptions};

    pub(crate) fn run(_options: TraceOptions) -> CliOutput {
        CliOutput {
            status: 2,
            stdout: Vec::new(),
            stderr: "xsht trace: syscall tracing setup failed: Linux syscall tracing currently supports x86_64 and aarch64 only\n"
                .as_bytes()
                .to_vec(),
            trace_text: String::new(),
            syscall_summary: None,
        }
    }
}

#[cfg(not(target_os = "linux"))]
use crate::xsht::cli::{CliOutput, TraceOptions};

#[cfg(not(target_os = "linux"))]
#[allow(clippy::single_call_fn)]
pub(crate) fn run(_options: TraceOptions) -> CliOutput {
    CliOutput {
        status: 2,
        stdout: Vec::new(),
        stderr: "xsht trace: `--syscalls` is only supported on Linux\n"
            .as_bytes()
            .to_vec(),
        trace_text: String::new(),
        syscall_summary: None,
    }
}

#[cfg(target_os = "linux")]
pub(crate) use platform::run;
