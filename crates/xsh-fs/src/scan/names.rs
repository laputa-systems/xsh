//! Directory listing for callers that need only names and kinds.

use rustix::fs::FileType;
use std::ffi::CStr;
use std::io;
use std::os::fd::BorrowedFd;

#[cfg(target_os = "linux")]
pub(crate) struct Listing(Vec<std::mem::MaybeUninit<u8>>);

#[cfg(target_os = "linux")]
impl Listing {
    pub(crate) fn new() -> Self {
        const BUFFER_BYTES: usize = 64 * 1024;
        Self(vec![std::mem::MaybeUninit::uninit(); BUFFER_BYTES])
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn for_each_name(
    directory: BorrowedFd<'_>,
    listing: &mut Listing,
    mut each: impl FnMut(&CStr, FileType, u64),
) -> io::Result<()> {
    let mut entries = rustix::fs::RawDir::new(directory, &mut listing.0);
    while let Some(entry) = entries.next() {
        match entry {
            Ok(entry) if is_self_or_parent(entry.file_name()) => {}
            Ok(entry) => each(entry.file_name(), entry.file_type(), entry.ino()),
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) struct Listing(Vec<u64>);

#[cfg(target_os = "macos")]
impl Listing {
    pub(crate) fn new() -> Self {
        const BUFFER_BYTES: usize = 32 * 1024;
        Self(vec![0; BUFFER_BYTES / size_of::<u64>()])
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    // readdir(3) calls this libSystem function. It is not in the public headers, but the public
    // route needs a second open or a duplicated descriptor and a stream for every directory.
    fn __getdirentries64(
        descriptor: libc::c_int,
        buffer: *mut libc::c_void,
        length: libc::size_t,
        position: *mut libc::off_t,
    ) -> libc::ssize_t;
}

#[cfg(target_os = "macos")]
pub(crate) fn for_each_name(
    directory: BorrowedFd<'_>,
    listing: &mut Listing,
    mut each: impl FnMut(&CStr, FileType, u64),
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    const END_OF_DIRECTORY: u32 = 1;
    let length = size_of_val(listing.0.as_slice());
    let mut position = 0;
    loop {
        // SAFETY: the buffer is writable for `length` bytes and the descriptor is open.
        let filled = unsafe {
            __getdirentries64(directory.as_raw_fd(), listing.0.as_mut_ptr().cast(), length, &raw mut position)
        };
        let filled = match usize::try_from(filled) {
            Ok(0) => return Ok(()),
            Ok(filled) => filled,
            Err(_) => {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
        };
        // SAFETY: the vector was zeroed, so all of its bytes are initialized.
        let buffer = unsafe { std::slice::from_raw_parts(listing.0.as_ptr().cast::<u8>(), length) };
        // The kernel stores flags in the last four bytes of a buffer of at least 1,024 bytes.
        let (entries, flags) = buffer.split_at(length - size_of::<u32>());
        let finished = flags == END_OF_DIRECTORY.to_ne_bytes();
        let mut records = entries
            .get(..filled)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "macOS directory records exceed their buffer"))?;
        while !records.is_empty() {
            let (name, kind, inode, rest) = split_record(records)?;
            records = rest;
            if let Some(name) = name
                && !is_self_or_parent(name)
            {
                each(name, kind, inode);
            }
        }
        if finished {
            return Ok(());
        }
    }
}

/// Splits the first `struct dirent`, with its inode, off `records`. A record with inode 0 has no name.
#[cfg(target_os = "macos")]
fn split_record(records: &[u8]) -> io::Result<(Option<&CStr>, FileType, u64, &[u8])> {
    const INODE: usize = std::mem::offset_of!(libc::dirent, d_ino);
    const LENGTH: usize = std::mem::offset_of!(libc::dirent, d_reclen);
    const KIND: usize = std::mem::offset_of!(libc::dirent, d_type);
    const NAME: usize = std::mem::offset_of!(libc::dirent, d_name);
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "macOS directory record is malformed");
    let length = records.get(LENGTH..LENGTH + 2).ok_or_else(invalid)?;
    let length = usize::from(u16::from_ne_bytes([length[0], length[1]]));
    if length <= NAME {
        return Err(invalid());
    }
    let (record, rest) = records.split_at_checked(length).ok_or_else(invalid)?;
    let name = CStr::from_bytes_until_nul(&record[NAME..]).map_err(|_| invalid())?;
    let kind = match record[KIND] {
        libc::DT_DIR => FileType::Directory,
        libc::DT_REG => FileType::RegularFile,
        libc::DT_LNK => FileType::Symlink,
        libc::DT_FIFO => FileType::Fifo,
        libc::DT_SOCK => FileType::Socket,
        libc::DT_CHR => FileType::CharacterDevice,
        libc::DT_BLK => FileType::BlockDevice,
        _ => FileType::Unknown,
    };
    let inode = record[INODE..].first_chunk().map(|bytes| u64::from_ne_bytes(*bytes)).ok_or_else(invalid)?;
    Ok(((inode != 0).then_some(name), kind, inode, rest))
}

fn is_self_or_parent(name: &CStr) -> bool {
    matches!(name.to_bytes(), b"." | b"..")
}
