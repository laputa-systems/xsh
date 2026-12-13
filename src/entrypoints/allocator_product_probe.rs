use std::fmt::{self, Write};

struct Row {
    bytes: [u8; 256],
    len: usize,
}

impl Write for Row {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len + text.len();
        self.bytes.get_mut(self.len..end).ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn emit_row(args: fmt::Arguments<'_>) {
    let mut row = Row { bytes: [0; 256], len: 0 };
    if row.write_fmt(args).is_ok() {
        // SAFETY: the fixed stack buffer is readable for the supplied length.
        unsafe { libc::write(libc::STDERR_FILENO, row.bytes.as_ptr().cast(), row.len) };
    }
}

pub fn enabled_page() -> Option<libc::c_ulong> {
    // SAFETY: getenv receives a static nul-terminated name from the test environment.
    let enabled = unsafe { libc::getenv(c"XSH_PRIVATE_ALLOCATOR_PROBE".as_ptr()) };
    if enabled.is_null() {
        return None;
    }
    // SAFETY: the test command sets this value before startup and does not modify it.
    if unsafe { std::ffi::CStr::from_ptr(enabled) } != c"1" {
        return None;
    }
    // SAFETY: AT_PAGESZ is a scalar auxiliary-vector entry.
    Some(unsafe { libc::getauxval(libc::AT_PAGESZ) })
}

pub fn header(args: fmt::Arguments<'_>) {
    emit_row(args);
}

#[allow(dead_code)]
pub fn stage(stage: &str, ok: usize, failed: usize) {
    emit_row(format_args!("allocator-product stage={stage} ok={ok} failed={failed}\n"));
}
