//! What the Linux fixture keepers share: the line protocol with the test that
//! owns them, cancellation, and the identities they work under.

use std::io::{self, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, FromRawFd, OwnedFd};
use std::time::Instant;

use rustix::event::{PollFd, PollFlags};
use rustix::time::Timespec;

/// Why a keeper stops before its test released it.
pub(crate) enum Stop {
    Signal(i32),
    Failed(String),
}

impl From<String> for Stop {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

/// Requests on standard input, together with TERM, INT and HUP. The signals
/// stay blocked and arrive only where the keeper waits, so none can interrupt
/// a half-finished creation, identity change or removal.
pub(crate) struct Control {
    signals: OwnedFd,
    pending: Vec<u8>,
}

impl Control {
    pub(crate) fn start() -> Result<Self, String> {
        let set = change_mask(libc::SIG_BLOCK)?;
        // SAFETY: the set is initialized and -1 asks for a new descriptor.
        let fd = checked(unsafe { libc::signalfd(-1, &set, libc::SFD_CLOEXEC) }, "signalfd")?;
        // SAFETY: signalfd just returned this descriptor and nothing else owns it.
        let signals = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Self {
            signals,
            pending: Vec::new(),
        })
    }

    /// Waits until `input` is readable; false means the deadline passed.
    /// Without an input it only waits for a signal.
    pub(crate) fn wait(
        &self,
        input: Option<BorrowedFd<'_>>,
        deadline: Option<Instant>,
    ) -> Result<bool, Stop> {
        let mut fds = vec![PollFd::new(&self.signals, PollFlags::IN)];
        fds.extend(input.map(|fd| PollFd::from_borrowed_fd(fd, PollFlags::IN)));
        let timeout = deadline
            .map(|deadline| Timespec::try_from(deadline.saturating_duration_since(Instant::now())))
            .transpose()
            .map_err(|error| error.to_string())?;
        rustix::event::poll(&mut fds, timeout.as_ref()).map_err(|error| format!("poll: {error}"))?;
        if !fds[0].revents().is_empty() {
            let mut record = [0_u8; size_of::<libc::signalfd_siginfo>()];
            rustix::io::read(&self.signals, &mut record)
                .map_err(|error| format!("read signalfd: {error}"))?;
            let number = u32::from_ne_bytes([record[0], record[1], record[2], record[3]]);
            return Err(Stop::Signal(number as i32));
        }
        Ok(fds.get(1).is_some_and(|fd| !fd.revents().is_empty()))
    }

    /// The next request without its newline, or None at end of input.
    pub(crate) fn request(&mut self) -> Result<Option<String>, Stop> {
        loop {
            let line = if let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
                let mut line: Vec<u8> = self.pending.drain(..=end).collect();
                line.pop();
                line
            } else {
                let stdin = io::stdin();
                self.wait(Some(stdin.as_fd()), None)?;
                let mut chunk = [0_u8; 256];
                let count = rustix::io::read(&stdin, &mut chunk)
                    .map_err(|error| format!("read request: {error}"))?;
                if count > 0 {
                    self.pending.extend_from_slice(&chunk[..count]);
                    continue;
                }
                if self.pending.is_empty() {
                    return Ok(None);
                }
                std::mem::take(&mut self.pending)
            };
            return String::from_utf8(line)
                .map(Some)
                .map_err(|error| Stop::Failed(error.to_string()));
        }
    }
}

/// Ends a keeper after its cleanup ran: a signal becomes status 128 + N, and
/// neither failure hides the other.
pub(crate) fn conclude(outcome: Result<(), Stop>, cleanup: Result<(), String>) -> Result<(), String> {
    match outcome {
        Ok(()) => cleanup,
        Err(Stop::Signal(number)) => {
            if let Err(error) = cleanup {
                eprintln!("xsh-test-helper: {error}");
            }
            std::process::exit(128 + number);
        }
        Err(Stop::Failed(message)) => match cleanup {
            Ok(()) => Err(message),
            Err(error) => Err(format!("{message}; {error}")),
        },
    }
}

/// Undoes for a child the mask it inherits from a keeper.
pub(crate) fn unblock_signals() -> Result<(), String> {
    change_mask(libc::SIG_UNBLOCK).map(drop)
}

fn change_mask(how: i32) -> Result<libc::sigset_t, String> {
    let mut set = MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: sigemptyset initializes the set before anything reads it, and the
    // old mask is not requested.
    unsafe {
        libc::sigemptyset(set.as_mut_ptr());
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(set.as_mut_ptr(), signal);
        }
        let code = libc::pthread_sigmask(how, set.as_ptr(), std::ptr::null_mut());
        if code != 0 {
            return Err(format!("pthread_sigmask: {}", io::Error::from_raw_os_error(code)));
        }
        Ok(set.assume_init())
    }
}

/// Turns a -1 return into the message for errno.
pub(crate) fn checked(result: i32, operation: &str) -> Result<i32, String> {
    if result < 0 {
        return Err(format!("{operation}: {}", io::Error::last_os_error()));
    }
    Ok(result)
}

/// Runs `body` with another effective user and group, then returns to root.
pub(crate) fn as_identity<T>(
    uid: u32,
    gid: u32,
    body: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let result = set_effective_gid(gid)
        .and_then(|()| set_effective_uid(uid))
        .and_then(|()| body());
    set_effective_uid(0)?;
    set_effective_gid(0)?;
    result
}

fn set_effective_uid(uid: u32) -> Result<(), String> {
    // SAFETY: seteuid takes no pointers.
    checked(unsafe { libc::seteuid(uid) }, "seteuid").map(drop)
}

fn set_effective_gid(gid: u32) -> Result<(), String> {
    // SAFETY: setegid takes no pointers.
    checked(unsafe { libc::setegid(gid) }, "setegid").map(drop)
}

/// Writes one reply line.
pub(crate) fn reply(line: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{line}")
        .and_then(|()| stdout.flush())
        .map_err(|error| format!("write reply: {error}"))
}

pub(crate) fn json_string(text: &str) -> String {
    use std::fmt::Write;
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            control if control < ' ' => {
                let _ = write!(quoted, "\\u{:04x}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}
