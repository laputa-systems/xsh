use crate::runtime::value::RuntimeError;
use crate::source::Span;
use std::io::{Error, Result as IoResult};

pub(crate) fn bytes(count: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let mut bytes = zeroed(count, "random-bytes", span)?;
    fastrand::fill(&mut bytes);
    Ok(bytes)
}

pub(crate) fn secure_bytes(count: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let mut bytes = zeroed(count, "random-secure-bytes", span)?;
    fill_from_kernel(&mut bytes).map_err(|error| RuntimeError::host("random-secure-bytes", &error).with_span(span))?;
    Ok(bytes)
}

fn zeroed(count: i64, kind: &str, span: Span) -> Result<Vec<u8>, RuntimeError> {
    if count < 0 {
        return Err(RuntimeError::new(kind, "count cannot be negative").with_span(span));
    }
    let out_of_memory = || RuntimeError::host(kind, &Error::from_raw_os_error(libc::ENOMEM)).with_span(span);
    let count = usize::try_from(count).map_err(|_| out_of_memory())?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(count).map_err(|_| out_of_memory())?;
    bytes.resize(count, 0);
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn fill_from_kernel(mut bytes: &mut [u8]) -> IoResult<()> {
    while !bytes.is_empty() {
        // SAFETY: the kernel writes at most `bytes.len()` bytes to the slice.
        let count = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), 0) };
        match usize::try_from(count) {
            Ok(count) => bytes = &mut bytes[count..],
            Err(_) => {
                let error = Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn fill_from_kernel(bytes: &mut [u8]) -> IoResult<()> {
    // getentropy refuses more than 256 bytes a call.
    for chunk in bytes.chunks_mut(256) {
        // SAFETY: the pointer and length describe `chunk`.
        if unsafe { libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) } != 0 {
            return Err(Error::last_os_error());
        }
    }
    Ok(())
}
