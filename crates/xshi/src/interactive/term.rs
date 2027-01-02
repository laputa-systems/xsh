use std::io::{self, Write};
use std::os::fd::{BorrowedFd, RawFd};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const STDIN_FD: RawFd = 0;
pub const STDOUT_FD: RawFd = 1;

pub type Termios = rustix::termios::Termios;

static RESTORE_TERMIOS: OnceLock<Termios> = OnceLock::new();
/// Set first by `restore_terminal_on_signal`. Once set, the handler owns the
/// terminal cleanup and ends the process with `_exit`; no other thread may
/// reopen raw mode or write prompt output again.
static TERMINATING: AtomicBool = AtomicBool::new(false);

/// Test-only delay between terminal cleanup and `_exit`, widening the window in
/// which another thread could otherwise reopen raw mode and print a prompt.
const TERMINATION_EXIT_DELAY_VARIABLE: &str = "XSHI_TEST_TERMINATION_EXIT_DELAY_MS";
static TERMINATION_EXIT_DELAY_MS: AtomicU64 = AtomicU64::new(0);

fn install_restore_on_termination(orig: &Termios) -> io::Result<()> {
    if RESTORE_TERMIOS.set(orig.clone()).is_err() {
        return Ok(());
    }
    let delay = std::env::var(TERMINATION_EXIT_DELAY_VARIABLE)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    TERMINATION_EXIT_DELAY_MS.store(delay, Ordering::Relaxed);
    for signal in [
        libc::SIGTERM,
        libc::SIGHUP,
        libc::SIGABRT,
        libc::SIGBUS,
        libc::SIGFPE,
        libc::SIGILL,
        libc::SIGSEGV,
        libc::SIGTRAP,
    ] {
        install_restore_handler(signal)?;
    }
    Ok(())
}

fn install_restore_handler(signal: i32) -> io::Result<()> {
    // SAFETY: both sigaction structs are zero-initialized plain data owned by
    // this frame, and the handler only makes async-signal-safe calls.
    unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();
        if libc::sigaction(signal, std::ptr::null(), &mut current) != 0 {
            return Err(io::Error::last_os_error());
        }
        if current.sa_sigaction == libc::SIG_IGN {
            return Ok(());
        }
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = restore_terminal_on_signal as *const () as usize;
        action.sa_flags = libc::SA_RESETHAND;
        libc::sigemptyset(&mut action.sa_mask);
        if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

extern "C" fn restore_terminal_on_signal(signal: i32) {
    TERMINATING.store(true, Ordering::SeqCst);
    if signal == libc::SIGTERM || signal == libc::SIGHUP {
        super::signal::end_foreground_job();
    }
    // SAFETY: OnceLock::get is a single atomic load, the termios was set before
    // this handler was installed, and tcsetattr and write are
    // async-signal-safe.
    unsafe {
        if let Some(termios) = RESTORE_TERMIOS.get() {
            let stdin = BorrowedFd::borrow_raw(STDIN_FD);
            let _ = rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Now, termios);
        }
        let _ = libc::write(STDOUT_FD, b"\x1b[?2004l".as_ptr().cast(), 8);
    }
    let delay = TERMINATION_EXIT_DELAY_MS.load(Ordering::Relaxed);
    if delay > 0 {
        wait_before_exit(delay);
    }
    // SAFETY: _exit is async-signal-safe and ends the process.
    unsafe {
        libc::_exit(128 + signal);
    }
}

fn wait_before_exit(milliseconds: u64) {
    let mut start = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes the initialized timespec `start`.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut start) } != 0 {
        return;
    }
    loop {
        let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: clock_gettime writes the initialized timespec `now`.
        if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) } != 0 {
            return;
        }
        let elapsed_ms =
            (now.tv_sec - start.tv_sec) * 1000 + (now.tv_nsec - start.tv_nsec) / 1_000_000;
        let remaining = i64::try_from(milliseconds).unwrap_or(i64::MAX) - elapsed_ms;
        if remaining <= 0 {
            return;
        }
        let mut ignored = libc::pollfd { fd: -1, events: 0, revents: 0 };
        // SAFETY: poll only reads and writes `ignored`, one initialized
        // descriptor with a negative fd, and is async-signal-safe.
        let _ = unsafe { libc::poll(&mut ignored, 1, i32::try_from(remaining).unwrap_or(i32::MAX)) };
    }
}

fn terminating() -> bool {
    TERMINATING.load(Ordering::SeqCst)
}

/// Parks the calling thread once termination is in progress. The handler
/// restores the terminal, writes `\x1b[?2004l` and ends the process with
/// `_exit`; parking here keeps the thread from reopening raw mode or printing
/// a prompt after that cleanup.
pub(super) fn park_if_terminating() {
    if !terminating() {
        return;
    }
    loop {
        std::thread::park();
    }
}

pub struct RawMode {
    orig: Termios,
    interrupt: Option<libc::sigaction>,
}

impl RawMode {
    pub fn enable() -> io::Result<Self> {
        park_if_terminating();
        let stdin = unsafe { BorrowedFd::borrow_raw(STDIN_FD) };
        let current = rustix::termios::tcgetattr(stdin)?;
        install_restore_on_termination(&current)?;
        let orig = RESTORE_TERMIOS
            .get()
            .expect("installed before raw mode")
            .clone();
        let interrupt = super::signal::install_interrupt_handler();

        park_if_terminating();
        rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Drain, &orig)?;
        let mut raw = orig.clone();
        raw.make_raw();
        raw.special_codes[rustix::termios::SpecialCodeIndex::VMIN] = 0;
        raw.special_codes[rustix::termios::SpecialCodeIndex::VTIME] = 0;

        park_if_terminating();
        // SAFETY: tcsetattr with TCSADRAIN drains output, then applies settings.
        // Preserves pending input so typeahead typed during child execution
        // is available to read_line.
        rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Drain, &raw)?;

        if terminating() {
            // The handler restored the terminal while raw mode was being
            // applied; put the original attributes back before parking.
            let _ = rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Now, &orig);
            park_if_terminating();
        }
        // Enable bracketed paste mode so the terminal wraps pastes in
        // \x1b[200~ ... \x1b[201~, letting us distinguish paste from typing.
        let _ = io::stdout().write_all(b"\x1b[?2004h");
        let _ = io::stdout().flush();
        park_if_terminating();

        Ok(Self { orig, interrupt })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        super::signal::restore_interrupt_handler(self.interrupt.take());
        // Disable bracketed paste mode before restoring cooked terminal.
        let _ = io::stdout().write_all(b"\x1b[?2004l");
        let _ = io::stdout().flush();
        // SAFETY: Restores saved termios. TCSANOW avoids blocking if output
        // hasn't drained (e.g. PTY). orig was captured in enable().
        let stdin = unsafe { BorrowedFd::borrow_raw(STDIN_FD) };
        let _ =
            rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Now, &self.orig);
    }
}

pub fn term_size() -> (u16, u16) {
    let stdout = unsafe { BorrowedFd::borrow_raw(STDOUT_FD) };
    match rustix::termios::tcgetwinsize(stdout) {
        Ok(ws) if ws.ws_col > 0 => (ws.ws_row, ws.ws_col),
        _ => (24, 80),
    }
}

pub fn write_osc133_a() {
    write_osc133("A", None);
}

pub fn write_osc133_b() {
    write_osc133("B", None);
}

pub fn write_osc133_c() {
    write_osc133("C", None);
}

pub fn write_osc133_d(status: i32) {
    write_osc133("D", Some(status));
}

/// The switch mirrors ish's: PTY test suites suppress the markers because they
/// are outside the minimal xterm profile their screen models accept.
fn osc133_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("ISH_TEST_SUPPRESS_OSC133").as_deref()
            != Some(std::ffi::OsStr::new("1"))
    })
}

fn write_osc133(kind: &str, status: Option<i32>) {
    use std::io::IsTerminal as _;
    park_if_terminating();
    if !osc133_enabled() {
        return;
    }
    let mut stdout = io::stdout().lock();
    if !stdout.is_terminal() {
        return;
    }
    let result = match status {
        Some(code) => write!(stdout, "\x1b]133;{kind};{code}\x07"),
        None => write!(stdout, "\x1b]133;{kind}\x07"),
    };
    let _ = result;
    let _ = stdout.flush();
}

pub fn write_osc7501_idle() {
    write_osc7501("idle");
}

pub fn write_osc7501_working() {
    write_osc7501("working");
}

fn write_osc7501(state: &str) {
    use std::io::IsTerminal as _;
    park_if_terminating();
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| {
        std::env::var_os("ISH_TEST_SUPPRESS_OSC7501").as_deref()
            != Some(std::ffi::OsStr::new("1"))
    }) {
        return;
    }
    let mut stdout = io::stdout().lock();
    if !stdout.is_terminal() {
        return;
    }
    let _ = write!(stdout, "\x1b]7501;state={state}:app=xshi\x07");
    let _ = stdout.flush();
}

/// Save original termios without entering raw mode (for child process restoration).
pub fn save_termios() -> io::Result<Termios> {
    let stdin = unsafe { BorrowedFd::borrow_raw(STDIN_FD) };
    Ok(rustix::termios::tcgetattr(stdin)?)
}

pub struct TermWriter {
    buf: Vec<u8>,
}

impl Default for TermWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl TermWriter {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(2048),
        }
    }

    pub fn clear_buffer(&mut self) {
        self.buf.clear();
    }

    pub fn buffer_len(&self) -> usize {
        self.buf.len()
    }

    pub fn flush_to_stdout(&mut self) -> io::Result<()> {
        park_if_terminating();
        if !self.buf.is_empty() {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&self.buf)?;
            stdout.flush()?;
            self.buf.clear();
        }
        Ok(())
    }

    pub fn write_str(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
    }

    pub fn clear_screen(&mut self) {
        // ESC[H moves cursor home, ESC[2J clears visible screen (not scrollback)
        self.write_str("\x1b[H\x1b[2J");
    }

    /// Asks the terminal where its cursor is.
    pub fn ask_cursor(&mut self) {
        self.write_str("\x1b[6n");
    }

    pub fn clear_to_end_of_screen(&mut self) {
        self.write_str("\x1b[J");
    }

    pub fn clear_to_end_of_line(&mut self) {
        self.write_str("\x1b[K");
    }

    pub fn hide_cursor(&mut self) {
        self.write_str("\x1b[?25l");
    }

    pub fn show_cursor(&mut self) {
        self.write_str("\x1b[?25h");
    }

    pub fn carriage_return(&mut self) {
        self.write_str("\r");
    }

    pub fn move_cursor_right(&mut self, n: u16) {
        if n > 0 {
            self.push_csi(n, b'C');
        }
    }

    pub fn move_cursor_up(&mut self, n: u16) {
        if n > 0 {
            self.push_csi(n, b'A');
        }
    }

    pub fn move_cursor_down(&mut self, n: u16) {
        if n > 0 {
            self.push_csi(n, b'B');
        }
    }

    pub fn save_cursor(&mut self) {
        self.write_str("\x1b7");
    }

    pub fn restore_cursor(&mut self) {
        self.write_str("\x1b8");
    }

    /// Write CSI sequence `\x1b[{n}{suffix}` directly into the buffer.
    /// Inline u16→ASCII avoids format!() heap allocation on every cursor move.
    fn push_csi(&mut self, n: u16, suffix: u8) {
        self.buf.extend_from_slice(b"\x1b[");
        let mut tmp = [0u8; 5];
        let mut i = tmp.len();
        let mut val = n;
        loop {
            i -= 1;
            tmp[i] = b'0' + (val % 10) as u8;
            val /= 10;
            if val == 0 {
                break;
            }
        }
        self.buf.extend_from_slice(&tmp[i..]);
        self.buf.push(suffix);
    }

    #[cfg(test)]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }
}

impl Write for TermWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_to_stdout()
    }
}
