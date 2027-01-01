//! Kernel-enforced rooted file opening for Linux 5.6+ and macOS 26+.
//!
//! Given a [`Root`] anchored to directory `R`, every successful open through
//! [`Root`] resolves entirely beneath `R`. Untrusted paths cannot escape using
//! `..`, absolute paths, symbolic links, or concurrent pathname manipulation.
//!
//! This is pathname-resolution protection, not a process sandbox. It does not
//! constrain code that opens host paths directly, mount points below `R`, or
//! special files that exist below `R`.

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("xsh-root supports only Linux 5.6+ and macOS 26+");

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod mutate;
pub mod staging;
pub mod transfer;

pub use mutate::{DirEntry, FileKind, Metadata, NodeKind, RenameMode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Resolve {
    Beneath,
    NoSymlinks,
}

use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// A held file descriptor acquired through a confined [`Root`] open.
/// There is no ambient path constructor or raw descriptor extraction.
pub struct RootedFile {
    file: File,
}

/// Metadata observed on the held descriptor, without resolving its pathname.
/// Keep both seconds and nanoseconds for mutation checks by callers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RootedFileStamp {
    pub is_file: bool,
    pub is_dir: bool,
    pub uid: u32,
    pub device: u64,
    pub inode: u64,
    pub link_count: u64,
    pub mode: u32,
    pub size: u64,
    pub modified: (i64, i64),
    pub changed: (i64, i64),
}

impl RootedFile {
    /// Read metadata from this held descriptor, not a fresh path lookup.
    pub fn stamp(&self) -> io::Result<RootedFileStamp> {
        let meta = self.file.metadata()?;
        Ok(RootedFileStamp {
            is_file: meta.is_file(),
            is_dir: meta.is_dir(),
            uid: meta.uid(),
            device: meta.dev(),
            inode: meta.ino(),
            link_count: meta.nlink(),
            mode: meta.mode(),
            size: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }

    /// Set the mode on the held descriptor, without reopening its pathname.
    pub fn set_mode(&self, mode: u32) -> io::Result<()> {
        self.file.set_permissions(std::fs::Permissions::from_mode(mode))
    }

    /// Flush data and metadata on the held descriptor.
    pub fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all()
    }
}

impl Read for RootedFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Write for RootedFile {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// An open directory descriptor that anchors kernel-enforced rooted opens.
pub struct Root {
    fd: OwnedFd,
}

impl Root {
    /// Opens `path` as a trusted root directory.
    ///
    /// Root creation is intentionally ambient: this establishes the trusted
    /// anchor used for later confined opens.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path_to_cstring(path.as_ref())?;
        platform::open_root(&path).map(|fd| Self { fd })
    }

    /// Opens an existing file beneath this root for reading.
    pub fn open_file(&self, path: impl AsRef<Path>) -> io::Result<File> {
        self.open_with(path, OpenOptions::new().read(true))
    }

    /// Opens an existing directory beneath this root for reading its entries.
    ///
    /// Unlike [`Root::open_dir`], this returns a readable descriptor. Requiring
    /// a directory during the confined open also prevents blocking on a FIFO.
    pub fn open_readable_dir(&self, path: impl AsRef<Path>) -> io::Result<File> {
        self.open_readable_dir_with(path.as_ref(), Resolve::Beneath)
    }

    fn open_readable_dir_with(&self, path: &Path, resolve: Resolve) -> io::Result<File> {
        let c_path = relative_path_to_cstring(path)?;
        match platform::open_file(
            self.fd.as_fd(),
            &c_path,
            libc::O_RDONLY | libc::O_DIRECTORY,
            0,
            resolve,
        ) {
            Ok(directory) => Ok(directory),
            Err(error)
                if path == Path::new(".")
                    && error.kind() == io::ErrorKind::PermissionDenied =>
            {
                platform::open_readable_dir(self.fd.as_fd())
            }
            Err(error) => Err(error),
        }
    }

    /// Opens a file or directory for descriptor-based metadata queries without reading its data.
    pub fn open_stat_target(&self, path: impl AsRef<Path>) -> io::Result<File> {
        let path = relative_path_to_cstring(path.as_ref())?;
        platform::open_stat_target(self.fd.as_fd(), &path)
    }

    /// Opens a file beneath this root using the supplied limited options.
    pub fn open_with(&self, path: impl AsRef<Path>, options: &OpenOptions) -> io::Result<File> {
        let path = relative_path_to_cstring(path.as_ref())?;
        let (flags, mode) = options.flags()?;
        let resolve = if options.no_symlinks {
            Resolve::NoSymlinks
        } else {
            Resolve::Beneath
        };
        platform::open_file(self.fd.as_fd(), &path, flags, mode, resolve)
    }

    /// Opens a confined descriptor without exposing an ambient file type.
    pub fn open_handle(
        &self,
        path: impl AsRef<Path>,
        options: &OpenOptions,
    ) -> io::Result<RootedFile> {
        self.open_with(path, options).map(|file| RootedFile { file })
    }

    /// Opens a readable confined directory descriptor.
    pub fn open_readable_dir_handle(&self, path: impl AsRef<Path>) -> io::Result<RootedFile> {
        self.open_readable_dir(path).map(|file| RootedFile { file })
    }

    /// Creates or truncates a file beneath this root for writing.
    pub fn create(&self, path: impl AsRef<Path>) -> io::Result<File> {
        self.open_with(
            path,
            OpenOptions::new().write(true).create(true).truncate(true),
        )
    }

    /// Opens a directory beneath this root as a new confined root.
    ///
    /// The new root composes the same kernel-enforced opening boundary for
    /// callers that need a narrower anchor.
    pub fn open_dir(&self, path: impl AsRef<Path>) -> io::Result<Self> {
        let path = relative_path_to_cstring(path.as_ref())?;
        platform::open_dir(self.fd.as_fd(), &path, Resolve::Beneath).map(|fd| Self { fd })
    }

    /// Opens a directory beneath this root, failing if any component of the
    /// path is a symbolic link.
    pub fn open_dir_strict(&self, path: impl AsRef<Path>) -> io::Result<Self> {
        let path = relative_path_to_cstring(path.as_ref())?;
        platform::open_dir(self.fd.as_fd(), &path, Resolve::NoSymlinks).map(|fd| Self { fd })
    }
}

impl AsFd for Root {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

/// Limited options for [`Root::open_with`].
///
/// The safe surface deliberately exposes ordinary opening intent rather than
/// platform flags. Every option is still opened through the root's confined
/// pathname resolver.
#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
    no_symlinks: bool,
    non_blocking: bool,
    mode: u32,
}

impl OpenOptions {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: 0o666,
            ..Self::default()
        }
    }

    pub fn read(&mut self, value: bool) -> &mut Self {
        self.read = value;
        self
    }

    pub fn write(&mut self, value: bool) -> &mut Self {
        self.write = value;
        self
    }

    pub fn append(&mut self, value: bool) -> &mut Self {
        self.append = value;
        self
    }

    pub fn truncate(&mut self, value: bool) -> &mut Self {
        self.truncate = value;
        self
    }

    pub fn create(&mut self, value: bool) -> &mut Self {
        self.create = value;
        self
    }

    pub fn create_new(&mut self, value: bool) -> &mut Self {
        self.create_new = value;
        self
    }

    /// Fails the open if any component of the path, including the last, is a
    /// symbolic link.
    pub fn no_symlinks(&mut self, value: bool) -> &mut Self {
        self.no_symlinks = value;
        self
    }

    /// Opens without waiting for a peer, so a FIFO swapped in for a regular
    /// file cannot block the open. Callers must check the opened kind.
    pub fn non_blocking(&mut self, value: bool) -> &mut Self {
        self.non_blocking = value;
        self
    }

    pub fn mode(&mut self, mode: u32) -> &mut Self {
        self.mode = mode;
        self
    }

    fn flags(&self) -> io::Result<(libc::c_int, libc::mode_t)> {
        let writes = self.write || self.append;
        if !self.read && !writes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "rooted open requires read, write, or append access",
            ));
        }
        if (self.create || self.create_new || self.truncate) && !writes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "create and truncate require write or append access",
            ));
        }
        if self.truncate && self.append {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "truncate and append cannot be combined",
            ));
        }

        let mut flags = match (self.read, writes) {
            (true, true) => libc::O_RDWR,
            (true, false) => libc::O_RDONLY,
            (false, true) => libc::O_WRONLY,
            (false, false) => unreachable!("access intent was validated"),
        };
        if self.append {
            flags |= libc::O_APPEND;
        }
        if self.truncate {
            flags |= libc::O_TRUNC;
        }
        if self.create_new {
            flags |= libc::O_CREAT | libc::O_EXCL;
        } else if self.create {
            flags |= libc::O_CREAT;
        }
        if self.non_blocking {
            flags |= libc::O_NONBLOCK;
        }
        Ok((flags, self.mode as libc::mode_t))
    }
}

fn path_to_cstring(path: &Path) -> io::Result<CString> {
    if path.as_os_str().is_empty() {
        return Err(invalid_path("path cannot be empty"));
    }
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| invalid_path("path cannot contain an embedded NUL byte"))
}

fn relative_path_to_cstring(path: &Path) -> io::Result<CString> {
    if path.is_absolute() {
        return Err(invalid_path("rooted path must be relative"));
    }
    path_to_cstring(path)
}

fn invalid_path(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(target_os = "linux")]
mod platform {
    pub(super) use crate::linux::{
        open_dir, open_file, open_readable_dir, open_root, open_stat_target,
    };
}

#[cfg(target_os = "macos")]
mod platform {
    pub(super) use crate::macos::{
        open_dir, open_file, open_readable_dir, open_root, open_stat_target,
    };
}
