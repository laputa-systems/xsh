//! Canonical process and cancellation types for `libxsh` consumers.
//!
//! These operations have host effects. Callers must account for signal-handler
//! installation, terminal ownership, blocking waits, and child ownership
//! transfer as documented by the underlying operation.
//!
//! `install_*_signal_handlers` installs process-wide handlers and returns a
//! guard that restores the prior state. The interactive process-group helpers
//! require a controlling terminal on supported Unix hosts. `run_*` and
//! `wait_managed` may block until child processes finish; managed-child and
//! process-group handles retain or transfer child ownership according to their
//! explicit release/reaper operations.

pub use crate::runtime::process::{
    AcceptedExitCodes, CAPTURE_LIMIT, Cancellation, CancellationDecision, CancellationPolicy,
    ChildWaitOutcome, FileRedirectionMode, ForegroundTerminal, InteractiveProcessGroupGuard,
    ManagedChild, ManagedStdio, PipelineJob, ProcessEnd, ProcessGroup, ProcessGroupConfig,
    ProcessInvocation, ProcessOutput, ProcessRedirection, ProcessSegmentStatus,
    ProcessSegmentStatusKind, ProcessStatus, ProcessStatusKind, RedirectionStream,
    SignalHandlerGuard, SpawnManagedOptions, SpawnOptions, SpawnedProcess, WaitMode,
    cancel_managed, cancellation_escalated_signal, cancellation_requested_signal,
    clear_cancellation_request,
    initialize_interactive_process_group, install_cancellation_signal_handlers,
    install_interactive_signal_handlers, open_redirection, path_bytes, poll_managed, release_to_reaper,
    resolve_executable, run_capture, run_capture_with_policy, run_capture_with_stderr,
    run_capture_with_stderr_policy, run_inherit, run_inherit_with_policy, run_pipeline_inherit,
    run_pipeline_inherit_with_policy, run_quiet_with_policy, spawn_command, spawn_managed,
    spawn_managed_with_policy, wait_managed,
};
#[cfg(target_os = "macos")]
pub use crate::runtime::process::session_members;

/// Write the current process's post-exec RSS observation to the supplied writer.
///
/// This is best effort: unavailable observations are explicitly null and a
/// failed write cannot change the program's exit status.
pub fn write_own_rss_observation(writer: &mut impl std::io::Write) {
    write_own_rss_observation_value(
        writer, std::process::id(), crate::runtime::process::own_post_exec_peak_rss_bytes(),
    );
}

// Best effort on the existing stderr stream: a missing observation or failed
// write cannot change the program's exit status.
fn write_own_rss_observation_value(writer: &mut impl std::io::Write, pid: u32, peak_rss_bytes: Option<u64>) {
    let peak = peak_rss_bytes.map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let _ = writeln!(writer,
        "xsh-own-rss-observation version=1 pid={pid} source=linux-proc-self-status-vmhwm point=after-program-return peak_rss_bytes={peak}");
}

#[cfg(test)]
mod own_rss_observation_tests {
    use super::write_own_rss_observation_value;

    #[test]
    fn own_rss_observation_is_labelled_and_unavailability_is_explicit() {
        let mut output = Vec::new();
        write_own_rss_observation_value(&mut output, 42, Some(32768));
        write_own_rss_observation_value(&mut output, 42, None);
        assert_eq!(
            String::from_utf8(output).unwrap(),
            concat!(
                "xsh-own-rss-observation version=1 pid=42 source=linux-proc-self-status-vmhwm point=after-program-return peak_rss_bytes=32768\n",
                "xsh-own-rss-observation version=1 pid=42 source=linux-proc-self-status-vmhwm point=after-program-return peak_rss_bytes=null\n",
            ),
        );
    }
}
