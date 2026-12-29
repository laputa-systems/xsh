#[cfg(target_os = "linux")]
use super::*;
#[cfg(target_os = "linux")]
use std::os::unix::fs::PermissionsExt;

#[cfg(target_os = "linux")]
#[test]
fn gnu_misc_no_fork_runs_initial_evaluation_when_threads_are_forbidden() {
    let directory = tempfile::tempdir().unwrap();
    let mut command = applet("env", directory.path());
    command.arg("/bin/true");
    // RLIMIT_NPROC counts threads for the real UID. Drop root in this child
    // only, because the kernel exempts privileged processes from that limit.
    unsafe { command.pre_exec(|| {
        if libc::geteuid() == 0
            && (libc::setgid(1000) == -1 || libc::setuid(1000) == -1) {
            return Err(std::io::Error::last_os_error());
        }
        let limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        if libc::setrlimit(libc::RLIMIT_NPROC, &limit) == -1 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }); }
    // The unprivileged child must traverse the fixture's cwd.
    std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Running::spawn(&mut command).finish();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
}
