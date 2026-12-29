//! Unix stream sockets named by a filesystem path of any length.
//!
//! `sockaddr_un` holds 107 bytes of path on Linux and 103 on macOS. A longer
//! path is addressed through the kernel's own short name for an existing file:
//! `/proc/self/fd/N` for a held descriptor on Linux, and `/.vol/DEVICE/INODE`
//! on macOS. Neither changes the working directory, which other threads share.

use crate::runtime::value::RuntimeError;
use crate::source::Span;
use rustix::fd::{BorrowedFd, OwnedFd};
use rustix::fs::{self as rfs, CWD, Mode, RenameFlags};
use rustix::io::Errno;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketType};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
const PATH_LIMIT: (usize, &str) = (107, "/proc");
#[cfg(not(target_os = "linux"))]
const PATH_LIMIT: (usize, &str) = (103, "/.vol");
const ACCEPT: &str = "unix-accept-stream";
const BACKLOG: i32 = 128;
const OWNER_ONLY: Mode = Mode::RUSR.union(Mode::WUSR);

/// The address of a socket file, with what keeps that address valid.
pub(crate) struct Peer {
    pub(crate) address: SocketAddrUnix,
    _held: Option<OwnedFd>,
}

/// A short name for a file or directory that exists.
struct ShortName {
    path: PathBuf,
    held: Option<OwnedFd>,
}

impl ShortName {
    fn of(path: &Path) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        let name = {
            use std::os::fd::AsRawFd;
            let held = rfs::open(path, rfs::OFlags::PATH | rfs::OFlags::CLOEXEC, Mode::empty())?;
            ShortName { path: PathBuf::from(format!("/proc/self/fd/{}", held.as_raw_fd())), held: Some(held) }
        };
        #[cfg(not(target_os = "linux"))]
        let name = {
            let stat = rfs::stat(path)?;
            ShortName { path: PathBuf::from(format!("/.vol/{}/{}", stat.st_dev, stat.st_ino)), held: None }
        };
        let (limit, names) = PATH_LIMIT;
        rfs::stat(&name.path).map_err(|_| io::Error::other(format!(
            "path is longer than the {limit} bytes a socket address holds, and {names} cannot name it")))?;
        Ok(name)
    }
}

/// The address of the socket at `path`, following symbolic links.
pub(crate) fn peer(path: &Path) -> io::Result<Peer> {
    match SocketAddrUnix::new(path) {
        Ok(address) => Ok(Peer { address, _held: None }),
        Err(Errno::NAMETOOLONG) => {
            let ShortName { path, held } = ShortName::of(path)?;
            Ok(Peer { address: SocketAddrUnix::new(&path)?, _held: held })
        }
        Err(error) => Err(error.into()),
    }
}

/// A nonblocking close-on-exec stream socket.
pub(crate) fn socket() -> Result<OwnedFd, Errno> {
    #[cfg(target_os = "linux")]
    return net::socket_with(AddressFamily::UNIX, SocketType::STREAM,
        net::SocketFlags::CLOEXEC | net::SocketFlags::NONBLOCK, None);
    #[cfg(not(target_os = "linux"))]
    net::socket(AddressFamily::UNIX, SocketType::STREAM, None).and_then(prepared)
}

#[cfg(not(target_os = "linux"))]
fn prepared(socket: OwnedFd) -> Result<OwnedFd, Errno> {
    rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC)?;
    let flags = rfs::fcntl_getfl(&socket)?;
    rfs::fcntl_setfl(&socket, flags | rfs::OFlags::NONBLOCK)?;
    Ok(socket)
}

/// Creates the socket file `path` with mode 0600 and listens on it. An
/// existing file of any kind fails with `EADDRINUSE` and stays as it is.
pub(crate) fn listen(path: &Path) -> io::Result<OwnedFd> {
    let socket = socket()?;
    match SocketAddrUnix::new(path) {
        Ok(address) => listen_at(&socket, &address, path)?,
        Err(Errno::NAMETOOLONG) => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(Errno::INVAL.into());
            };
            let directory = ShortName::of(parent)?;
            let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let staged = directory.path.join(format!(".xsh-{}-{nonce}", std::process::id()));
            listen_at(&socket, &SocketAddrUnix::new(&staged)?, &staged)?;
            if let Err(error) = rfs::renameat_with(CWD, &staged, CWD, directory.path.join(name), RenameFlags::NOREPLACE) {
                let _ = rfs::unlink(&staged);
                return Err(if error == Errno::EXIST { Errno::ADDRINUSE } else { error }.into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(socket)
}

// No client can connect between bind and listen, so none sees the mode that
// bind gives the file on macOS.
fn listen_at(socket: &OwnedFd, address: &SocketAddrUnix, path: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    rfs::fchmod(socket, OWNER_ONLY)?;
    net::bind(socket, address)?;
    #[cfg(target_os = "linux")]
    let restricted = Ok(());
    #[cfg(not(target_os = "linux"))]
    let restricted = rfs::chmodat(CWD, path, OWNER_ONLY, rfs::AtFlags::SYMLINK_NOFOLLOW);
    restricted.and_then(|()| net::listen(socket, BACKLOG)).map_err(|error| {
        let _ = rfs::unlink(path);
        error.into()
    })
}

/// The listener a script names by descriptor number. It fails for a closed
/// number at once, before the runtime opens a descriptor that takes the number.
pub(crate) fn listener(fd: i64, span: Span) -> Result<BorrowedFd<'static>, RuntimeError> {
    let fd = super::raw_fd_arg(fd, ACCEPT, span)?;
    // SAFETY: the number is only addressed by value; the kernel refuses a
    // descriptor that is not open.
    let listener = unsafe { BorrowedFd::borrow_raw(fd) };
    match net::sockopt::socket_type(listener) {
        Ok(_) => Ok(listener),
        Err(error) => Err(RuntimeError::host(ACCEPT, &io::Error::from(error)).with_span(span)),
    }
}

/// The next waiting connection as a nonblocking close-on-exec descriptor, or
/// none when its client left before this call or another process took it.
pub(crate) fn accept(listener: BorrowedFd<'_>, span: Span) -> Result<Option<OwnedFd>, RuntimeError> {
    #[cfg(target_os = "linux")]
    let accepted = net::accept_with(listener, net::SocketFlags::CLOEXEC | net::SocketFlags::NONBLOCK);
    #[cfg(not(target_os = "linux"))]
    let accepted = net::accept(listener).and_then(prepared);
    match accepted {
        Ok(connection) => Ok(Some(connection)),
        Err(Errno::AGAIN | Errno::INTR | Errno::CONNABORTED) => Ok(None),
        Err(error) => Err(RuntimeError::host(ACCEPT, &io::Error::from(error)).with_span(span)),
    }
}
