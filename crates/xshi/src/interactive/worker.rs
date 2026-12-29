use std::os::unix::ffi::OsStringExt;

const FUZZY: &str = "--xshi-fz-worker";
const PICK_PROCESSES: &str = "--xshi-pk-worker";

/// The private first argument that makes this executable run a picker builtin.
/// Pickers own the terminal and may sit in pipelines, so each runs as an
/// ordinary job of the shell.
pub(super) fn flag(command: &[u8]) -> Option<&'static str> {
    match command {
        b"fz" => Some(FUZZY),
        b"pk" => Some(PICK_PROCESSES),
        _ => None,
    }
}

/// Runs the picker this process was started for, or returns `None` when it was
/// started as a shell.
pub fn run() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next()?;
    let mut args = args.map(OsStringExt::into_vec);
    if flag == PICK_PROCESSES {
        return Some(super::pk::run(&args.collect::<Vec<_>>()));
    }
    if flag != FUZZY {
        return None;
    }
    let status = fz::cli::run_in_foreground(&mut args, None);
    if matches!(status - 128, libc::SIGHUP | libc::SIGTERM | libc::SIGQUIT) {
        // SAFETY: fz restored the terminal and its handlers, and this process
        // has no other work; the shell then observes death by the signal.
        unsafe {
            libc::signal(status - 128, libc::SIG_DFL);
            libc::raise(status - 128);
        }
    }
    Some(status)
}
