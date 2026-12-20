use crate::runtime::value::RuntimeError;
use crate::source::Span;
use std::cell::RefCell;
use std::io::{Error, Result as IoResult};

thread_local! {
    static GENERATOR: RefCell<Option<fastrand::Rng>> = const { RefCell::new(None) };
}

pub(crate) fn bytes(count: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let mut bytes = zeroed(count, "random-bytes", span)?;
    fill_from_generator(&mut bytes).map_err(|error| RuntimeError::host("random-bytes", &error).with_span(span))?;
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

// fastrand's own seed is the clock and the thread ID, which processes that start together share.
fn fill_from_generator(bytes: &mut [u8]) -> IoResult<()> {
    GENERATOR.with_borrow_mut(|generator| {
        let generator = match generator {
            Some(generator) => generator,
            None => {
                let mut seed = [0; 8];
                fill_from_kernel(&mut seed)?;
                generator.insert(fastrand::Rng::with_seed(u64::from_ne_bytes(seed)))
            }
        };
        generator.fill(bytes);
        Ok(())
    })
}

#[cfg(target_os = "linux")]
fn fill_from_kernel(mut bytes: &mut [u8]) -> IoResult<()> {
    use rustix::rand::{GetRandomFlags, getrandom};
    while !bytes.is_empty() {
        let count = rustix::io::retry_on_intr(|| getrandom(&mut *bytes, GetRandomFlags::empty()))?;
        bytes = &mut bytes[count..];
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
