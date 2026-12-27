use super::common::{cstring_path, error_value, io_error, ok_unit, path_value};
use super::{LO_NAME_SIZE, LOOP_CLR_FD, LOOP_CTL_GET_FREE, LOOP_GET_STATUS64, LOOP_SET_FD};
use super::{LOOP_SET_STATUS64, LoopInfo64, SWAP_FLAG_PREFER, SWAP_FLAG_PRIO_SHIFT};
use super::{SWAP_HEADER_OFFSET, SWAP_HEADER_SIZE, SWAP_MAGIC, SWAP_UUID_OFFSET, UeventStream};
use crate::modules::linux::{BLKGETSIZE64, LoopSetup};
use crate::runtime::value::{LiveStream, PathValue, RuntimeError, StreamValue, Value};
use crate::source::Span;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub(crate) fn write_device(
    device: &Path,
    source: &Path,
    span: Span,
) -> Result<Value, RuntimeError> {
    let mut input = match File::open(source) {
        Ok(file) => file,
        Err(error) => return Ok(io_error("linux-write-device", error, span)),
    };
    let mut output = match OpenOptions::new().write(true).open(device) {
        Ok(file) => file,
        Err(error) => return Ok(io_error("linux-write-device", error, span)),
    };
    match io::copy(&mut input, &mut output) {
        Ok(_) => Ok(ok_unit()),
        Err(error) => Ok(io_error("linux-write-device", error, span)),
    }
}

pub(crate) fn read_device(
    device: &Path,
    dest: &Path,
    bytes: i64,
    span: Span,
) -> Result<Value, RuntimeError> {
    if bytes < 0 {
        return Ok(error_value(
            "linux-read-device",
            "bytes must be non-negative",
            span,
        ));
    }
    let mut input = match File::open(device) {
        Ok(file) => file,
        Err(error) => return Ok(io_error("linux-read-device", error, span)),
    };
    let mut output = match OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(dest)
    {
        Ok(file) => file,
        Err(error) => return Ok(io_error("linux-read-device", error, span)),
    };
    let mut limited = Read::by_ref(&mut input).take(bytes as u64);
    match io::copy(&mut limited, &mut output) {
        Ok(_) => Ok(ok_unit()),
        Err(error) => Ok(io_error("linux-read-device", error, span)),
    }
}

pub(crate) fn uevent_stream(span: Span) -> Result<Value, RuntimeError> {
    match UeventStream::open(span) {
        Ok(stream) => Ok(Value::ok(Value::stream(StreamValue::from_live(
            "linux.uevent_stream",
            stream,
        )))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

const LO_FLAGS_READ_ONLY: u32 = 1;
const LO_FLAGS_AUTOCLEAR: u32 = 4;
const LO_FLAGS_PARTSCAN: u32 = 8;
// Another program can take the free device first, and then the next free one is as good.
const LOOP_TRIES: usize = 16;
const STATUS_TRIES: usize = 10;
const STATUS_WAIT: Duration = Duration::from_millis(250);

pub(crate) fn loop_attach(
    file: &Path,
    device: Option<&Path>,
    setup: LoopSetup,
    span: Span,
) -> Result<Value, RuntimeError> {
    match attach_loop(file, device, setup) {
        Ok((device, _)) => Ok(Value::ok(Value::Path(path_value(&device, span)?))),
        Err(error) => Ok(io_error("linux-loop", error, span)),
    }
}

/// Some kernels answer EAGAIN to a new offset or limit while another program, such as udev, has read the device.
fn again_while_busy(wait: Duration, mut set: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..STATUS_TRIES {
        match set() {
            Err(error) if error.raw_os_error() == Some(libc::EAGAIN) => std::thread::sleep(wait),
            done => return done,
        }
    }
    set()
}

/// Show FILE as a loop device, a free one where none is named. The device comes with a file open on it, which keeps
/// one with `auto_clear` until it is in use.
pub(super) fn attach_loop(file: &Path, device: Option<&Path>, setup: LoopSetup) -> io::Result<(PathBuf, File)> {
    // The kernel forces a loop read-only when its backing descriptor lacks
    // write access. Attachment requests a writable device and fails if the
    // backing file cannot provide that access.
    let backing = OpenOptions::new().read(true).write(!setup.read_only).open(file)?;
    let mut info = LoopInfo64 {
        lo_offset: setup.offset,
        lo_sizelimit: setup.limit,
        lo_flags: [
            (setup.read_only, LO_FLAGS_READ_ONLY),
            (setup.auto_clear, LO_FLAGS_AUTOCLEAR),
            (setup.partitions, LO_FLAGS_PARTSCAN),
        ]
        .iter()
        .filter(|(wanted, _)| *wanted)
        .fold(0, |flags, (_, flag)| flags | flag),
        ..LoopInfo64::default()
    };
    copy_file_name(&mut info.lo_file_name, file.as_os_str().as_bytes());
    let mut tries = LOOP_TRIES;
    loop {
        let path = match device {
            Some(device) => device.to_path_buf(),
            None => free_loop_device()?,
        };
        let held = OpenOptions::new().read(true).write(!setup.read_only).open(&path)?;
        if unsafe { libc::ioctl(held.as_raw_fd(), LOOP_SET_FD as _, backing.as_raw_fd()) } != 0 {
            let error = io::Error::last_os_error();
            tries -= 1;
            if device.is_none() && tries > 0 && error.raw_os_error() == Some(libc::EBUSY) {
                continue;
            }
            return Err(error);
        }
        let set = again_while_busy(STATUS_WAIT, || {
            match unsafe { libc::ioctl(held.as_raw_fd(), LOOP_SET_STATUS64 as _, &info) } {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        });
        if let Err(error) = set {
            unsafe {
                libc::ioctl(held.as_raw_fd(), LOOP_CLR_FD as _);
            }
            return Err(error);
        }
        return Ok((path, held));
    }
}

pub(crate) fn loop_detach(device: &Path, span: Span) -> Result<Value, RuntimeError> {
    let file = match OpenOptions::new().read(true).write(true).open(device) {
        Ok(file) => file,
        Err(error) => return Ok(io_error("linux-loop", error, span)),
    };
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), LOOP_CLR_FD as _) };
    if rc == 0 {
        Ok(ok_unit())
    } else {
        Ok(io_error("linux-loop", io::Error::last_os_error(), span))
    }
}

pub(crate) fn loop_list(span: Span) -> Result<Value, RuntimeError> {
    let entries = match fs::read_dir("/dev") {
        Ok(entries) => entries,
        Err(error) => return Ok(io_error("linux-loop", error, span)),
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("loop")
            || name.len() == 4
            || !name[4..].chars().all(|ch| ch.is_ascii_digit())
        {
            continue;
        }
        paths.push(entry.path());
    }
    paths.sort_unstable();
    Ok(Value::ok(Value::stream(StreamValue::from_live(
        "linux.loop_list",
        LoopDeviceStream {
            paths: paths.into_iter(),
        },
    ))))
}

struct LoopDeviceStream {
    paths: std::vec::IntoIter<PathBuf>,
}

impl LiveStream for LoopDeviceStream {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            let Some(path) = self.paths.next() else {
                return Ok(None);
            };
            match loop_device_record(&path, span)? {
                Some(record) => return Ok(Some(record)),
                None => continue,
            }
        }
    }
}

pub(crate) fn mkswap(device: &Path, span: Span) -> Result<Value, RuntimeError> {
    match write_swap_header(device, span) {
        Ok(()) => Ok(ok_unit()),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn swapon(device: &Path, priority: i64, span: Span) -> Result<Value, RuntimeError> {
    let device = cstring_path(device, "linux-swapon", span)?;
    let flags = if priority >= 0 {
        if priority > 32_767 {
            return Ok(error_value("linux-swapon", "priority is too large", span));
        }
        SWAP_FLAG_PREFER | ((priority as libc::c_int) << SWAP_FLAG_PRIO_SHIFT)
    } else {
        0
    };
    let rc = unsafe { libc::swapon(device.as_ptr(), flags) };
    if rc == 0 {
        Ok(ok_unit())
    } else {
        Ok(io_error("linux-swapon", io::Error::last_os_error(), span))
    }
}

pub(crate) fn swapoff(device: &Path, span: Span) -> Result<Value, RuntimeError> {
    let device = cstring_path(device, "linux-swapoff", span)?;
    let rc = unsafe { libc::swapoff(device.as_ptr()) };
    if rc == 0 {
        Ok(ok_unit())
    } else {
        Ok(io_error("linux-swapoff", io::Error::last_os_error(), span))
    }
}

fn free_loop_device() -> io::Result<PathBuf> {
    let control = File::open("/dev/loop-control")?;
    let index = unsafe { libc::ioctl(control.as_raw_fd(), LOOP_CTL_GET_FREE as _) };
    if index >= 0 {
        Ok(PathBuf::from(format!("/dev/loop{index}")))
    } else {
        Err(io::Error::last_os_error())
    }
}

fn loop_device_record(path: &Path, span: Span) -> Result<Option<Value>, RuntimeError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if is_inaccessible_loop_device(&error) => return Ok(None),
        Err(error) => {
            return Err(RuntimeError::host("linux-loop", &error).with_span(span));
        }
    };
    let mut info = LoopInfo64::default();
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), LOOP_GET_STATUS64 as _, &mut info) };
    if rc != 0 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(libc::ENXIO | libc::ENODEV) => Ok(None),
            _ if is_inaccessible_loop_device(&error) => Ok(None),
            _ => Err(RuntimeError::host("linux-loop", &error).with_span(span)),
        };
    }
    Ok(Some(Value::Record(crate::runtime::value::RecordMap::from(
        [
            (Arc::from("device"), Value::Path(path_value(path, span)?)),
            (
                Arc::from("file"),
                Value::Path(PathValue::new(c_string_from_bytes(&info.lo_file_name))?),
            ),
            (Arc::from("offset"), Value::Int(info.lo_offset as i64)),
            (Arc::from("size"), Value::Int(info.lo_sizelimit as i64)),
        ],
    ))))
}

fn is_inaccessible_loop_device(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM))
}

fn copy_file_name(dest: &mut [u8; LO_NAME_SIZE], bytes: &[u8]) {
    let len = bytes.len().min(dest.len().saturating_sub(1));
    dest[..len].copy_from_slice(&bytes[..len]);
}

fn c_string_from_bytes(bytes: &[u8]) -> Vec<u8> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    bytes[..end].to_vec()
}

fn write_swap_header(device: &Path, span: Span) -> Result<(), RuntimeError> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(device)
        .map_err(|error| RuntimeError::host("linux-mkswap", &error).with_span(span))?;
    let page_size = page_size(span)?;
    let size = device_size(&file, span)?;
    if size < (page_size as u64) * 10 {
        return Err(
            RuntimeError::new("linux-mkswap", "swap area needs to be at least 10 pages")
                .with_span(span),
        );
    }
    let last_page = size
        .checked_div(page_size as u64)
        .and_then(|pages| pages.checked_sub(1))
        .ok_or_else(|| {
            RuntimeError::new("linux-mkswap", "swap area is too small").with_span(span)
        })?;
    let mut header = vec![0_u8; SWAP_HEADER_SIZE];
    header[0..4].copy_from_slice(&1_u32.to_ne_bytes());
    header[4..8].copy_from_slice(&(last_page as u32).to_ne_bytes());
    fill_random(&mut header[SWAP_UUID_OFFSET..SWAP_UUID_OFFSET + 16], span)?;
    let magic_offset = page_size - SWAP_MAGIC.len();
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(&vec![0_u8; SWAP_HEADER_OFFSET as usize]))
        .and_then(|_| file.seek(SeekFrom::Start(SWAP_HEADER_OFFSET)))
        .and_then(|_| file.write_all(&header))
        .and_then(|_| file.seek(SeekFrom::Start(magic_offset as u64)))
        .and_then(|_| file.write_all(SWAP_MAGIC))
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all())
        .map_err(|error| RuntimeError::host("linux-mkswap", &error).with_span(span))
}

fn device_size(file: &File, span: Span) -> Result<u64, RuntimeError> {
    let mut size = 0_u64;
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), BLKGETSIZE64 as _, &mut size) };
    if rc == 0 && size > 0 {
        return Ok(size);
    }

    file.metadata()
        .map(|metadata| metadata.len())
        .map_err(|error| RuntimeError::host("linux-mkswap", &error).with_span(span))
}

fn fill_random(buffer: &mut [u8], span: Span) -> Result<(), RuntimeError> {
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(buffer))
        .map_err(|error| RuntimeError::host("linux-mkswap", &error).with_span(span))
}

fn page_size(_span: Span) -> Result<usize, RuntimeError> {
    Ok(rustix::param::page_size())
}

#[cfg(test)]
mod tests {
    use super::{STATUS_TRIES, again_while_busy};
    use std::io;
    use std::time::Duration;

    #[test]
    fn a_loop_device_with_cached_pages_is_set_up_again() {
        let answer = |number| io::Error::from_raw_os_error(number);
        let count = |answers: &dyn Fn(usize) -> io::Result<()>| {
            let mut calls = 0;
            let done = again_while_busy(Duration::ZERO, || {
                calls += 1;
                answers(calls)
            });
            (done.map_err(|error| error.raw_os_error()), calls)
        };
        assert_eq!(count(&|call| if call < 3 { Err(answer(libc::EAGAIN)) } else { Ok(()) }), (Ok(()), 3));
        assert_eq!(count(&|_| Err(answer(libc::EINVAL))), (Err(Some(libc::EINVAL)), 1));
        assert_eq!(count(&|_| Err(answer(libc::EAGAIN))), (Err(Some(libc::EAGAIN)), STATUS_TRIES));
    }
}
