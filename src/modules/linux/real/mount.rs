use super::common::error_value;
use super::common::{cstring_text, io_error, ok_unit};
use super::MountEntry;
use super::device::attach_loop;
use crate::modules::linux::block::blkid_info;
use crate::modules::linux::{LoopSetup, str_value};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use rustix::fs::{StatVfsMountFlags, statvfs};
use rustix::io::Errno;
use rustix::mount::{
    MountFlags, MountPropagationFlags, UnmountFlags, mount_bind, mount_bind_recursive,
    mount_change, mount_move, mount_remount, unmount,
};
use std::ffi::CString;
use std::fs;
use std::io;
use std::fs::File;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub(crate) fn mount(
    source: &[u8],
    target: &Path,
    fstype: &str,
    options: &[String],
    span: Span,
) -> Result<Value, RuntimeError> {
    Ok(match mount_one(source, target, fstype, options, span) {
        Ok(()) => ok_unit(),
        Err(error) => Value::err(Value::Error(Box::new(error))),
    })
}

pub(crate) fn umount_all(types: &[String], span: Span) -> Result<Value, RuntimeError> {
    let mounts = match read_mounts("/proc/mounts") {
        Ok(mounts) => mounts,
        Err(error) => return Ok(io_error("linux-umount-all", error, span)),
    };
    for mount in mounts.into_iter().rev() {
        if mount.target == "/" || !type_filter_matches(types, &mount.fstype) {
            continue;
        }
        if let Err(error) = unmount(mount.target.as_str(), UnmountFlags::empty())
            && error != Errno::INVAL
            && error != Errno::NOENT
        {
            return Ok(io_error("linux-umount-all", io::Error::from(error), span));
        }
    }
    Ok(ok_unit())
}

pub(crate) fn swapoff_all(span: Span) -> Result<Value, RuntimeError> {
    let text = match fs::read_to_string("/proc/swaps") {
        Ok(text) => text,
        Err(error) => return Ok(io_error("linux-swapoff-all", error, span)),
    };
    for line in text.lines().skip(1) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.is_empty() {
            continue;
        }
        let device = cstring_text(fields[0], "linux-swapoff-all", span)?;
        let rc = unsafe { libc::swapoff(device.as_ptr()) };
        if rc != 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::EINVAL) {
                return Ok(io_error("linux-swapoff-all", error, span));
            }
        }
    }
    Ok(ok_unit())
}

pub(crate) fn root_device(span: Span) -> Result<Value, RuntimeError> {
    let mounts = match read_mounts("/proc/mounts") {
        Ok(mounts) => mounts,
        Err(error) => return Ok(io_error("linux-root-device", error, span)),
    };
    for mount in mounts {
        if mount.target == "/" {
            return Ok(Value::ok(str_value(mount.source)));
        }
    }
    Ok(error_value(
        "linux-root-device",
        "root mount not found",
        span,
    ))
}

pub(super) fn mount_one(
    source: &[u8],
    target: &Path,
    fstype: &str,
    options: &[String],
    span: Span,
) -> Result<(), RuntimeError> {
    let mut spec = mount_options(options);
    let host = |error: io::Error| RuntimeError::host("linux-mount", &error).with_span(span);
    let image = image_loop(source, fstype, &mut spec).map_err(host)?;
    // The device is held until it is mounted.
    let (source, fstype, _held) = match image {
        Some((device, held)) => {
            let found = if matches!(fstype, "" | "auto") {
                blkid_info(&device).map_err(host)?.fstype
            } else {
                fstype.to_string()
            };
            (device.into_os_string().into_vec(), found, Some(held))
        }
        None => (source.to_vec(), fstype.to_string(), None),
    };
    let (source, fstype) = (source.as_slice(), fstype.as_str());
    let joined = spec.data.join(",");
    let data = (!joined.is_empty()).then_some(joined.as_str());

    // mount(2) dispatches on the flags with a fixed priority: a remount, bind,
    // or move request is handled before a propagation-type change, which in
    // turn precedes an ordinary new mount. rustix exposes each operation as its
    // own call, so we mirror that priority here.
    let result = if spec.remount {
        // With MS_BIND the flags change this mount alone, not its filesystem.
        let scope = if spec.bind {
            MountFlags::BIND
        } else {
            MountFlags::empty()
        };
        mount_remount(target, spec.flags | scope, data.unwrap_or(""))
    } else if spec.bind {
        if spec.recursive {
            mount_bind_recursive(source, target)
        } else {
            mount_bind(source, target)
        }
    } else if spec.relocate {
        mount_move(source, target)
    } else if !spec.propagation.is_empty() {
        let mut propagation = spec.propagation;
        if spec.recursive {
            propagation |= MountPropagationFlags::REC;
        }
        mount_change(target, propagation)
    } else {
        let data_c = match data.map(CString::new).transpose() {
            Ok(data_c) => data_c,
            Err(_) => {
                return Err(
                    RuntimeError::new("linux-mount", "mount data contains NUL").with_span(span)
                );
            }
        };
        rustix::mount::mount(source, target, fstype, spec.flags, data_c.as_deref())
    };

    result.map_err(|error| RuntimeError::host("linux-mount", &error).with_span(span))?;
    if spec.bind
        && !spec.remount
        && !spec.flags.is_empty()
        && let Err(error) = set_bind_flags(options, target, span)
    {
        let _ = unmount(target, UnmountFlags::DETACH);
        return Err(error);
    }
    Ok(())
}

/// A device that shows the file SOURCE, for a new filesystem from a file: with the option `loop`, and also without it
/// where the filesystem is one that needs a device. The options `loop`, `offset` and `sizelimit` are for that device
/// and leave SPEC. The device lets go of the file with its last use, so an unmount is enough to end both.
fn image_loop(source: &[u8], fstype: &str, spec: &mut MountSpec) -> io::Result<Option<(PathBuf, File)>> {
    if spec.remount || spec.bind || spec.relocate || !spec.propagation.is_empty() {
        return Ok(None);
    }
    let asked = spec.data.iter().any(|option| option == "loop" || option.starts_with("loop="));
    let source = Path::new(std::ffi::OsStr::from_bytes(source));
    if !asked && !(is_image(source) && needs_device(fstype)) {
        return Ok(None);
    }
    let mut device = None;
    let mut setup = LoopSetup {
        read_only: spec.flags.contains(MountFlags::RDONLY),
        auto_clear: true,
        ..LoopSetup::default()
    };
    for option in std::mem::take(&mut spec.data) {
        let (name, value) = option.split_once('=').unwrap_or((&option, ""));
        match name {
            "loop" => device = (!value.is_empty()).then(|| PathBuf::from(value)),
            "offset" => setup.offset = byte_count(value)?,
            "sizelimit" => setup.limit = byte_count(value)?,
            _ => spec.data.push(option),
        }
    }
    let attached = attach_loop(source, device.as_deref(), setup);
    // A file that can't be written is shown as it is, to be read.
    match attached {
        Err(error) if !setup.read_only && matches!(error.raw_os_error(), Some(libc::EROFS | libc::EACCES)) => {
            spec.flags |= MountFlags::RDONLY;
            attach_loop(source, device.as_deref(), LoopSetup { read_only: true, ..setup }).map(Some)
        }
        attached => attached.map(Some),
    }
}

/// Whether PATH is a file that can hold a filesystem.
pub(super) fn is_image(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// The filesystems on a device whose kernel module may not be loaded yet, so that the kernel doesn't name them.
const DEVICE_FILESYSTEMS: &[&str] = &[
    "bcachefs", "btrfs", "erofs", "exfat", "ext2", "ext3", "ext4", "f2fs", "gfs2", "hfs", "hfsplus", "iso9660", "jfs",
    "minix", "msdos", "nilfs2", "ntfs", "ntfs3", "ocfs2", "reiserfs", "squashfs", "udf", "ufs", "vfat", "xfs",
];

fn needs_device(fstype: &str) -> bool {
    let known = fs::read_to_string("/proc/filesystems").unwrap_or_default();
    lives_on_device(fstype, &known)
}

/// Whether FSTYPE is a filesystem on a device by the kernel's list KNOWN. One that neither the list nor we know, such
/// as virtiofs before its module is loaded, is none: its source may be a name that a file here happens to have.
fn lives_on_device(fstype: &str, known: &str) -> bool {
    matches!(fstype, "" | "auto")
        || DEVICE_FILESYSTEMS.contains(&fstype)
        || known.lines().any(|line| line.strip_prefix('\t').is_some_and(|name| name.trim() == fstype))
}

/// `2048`, `4K` or `1M`.
fn byte_count(text: &str) -> io::Result<u64> {
    let digits = text.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let unit: u64 = match text[digits.len()..].to_ascii_uppercase().as_str() {
        "" => 1,
        "K" | "KIB" => 1 << 10,
        "M" | "MIB" => 1 << 20,
        "G" | "GIB" => 1 << 30,
        "T" | "TIB" => 1 << 40,
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|count| count.checked_mul(unit))
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

/// The kernel ignores `ro` and its like while it binds, and takes them in a second step. That step sets every flag,
/// so it has to repeat those that the bind took over from its source.
fn set_bind_flags(options: &[String], target: &Path, span: Span) -> Result<(), RuntimeError> {
    let taken = statvfs(target)
        .map_err(|error| RuntimeError::host("linux-mount", &error))?
        .f_flag;
    let options = [
        (StatVfsMountFlags::RDONLY, "ro"),
        (StatVfsMountFlags::NOSUID, "nosuid"),
        (StatVfsMountFlags::NODEV, "nodev"),
        (StatVfsMountFlags::NOEXEC, "noexec"),
        (StatVfsMountFlags::NOATIME, "noatime"),
    ]
    .iter()
    .filter(|(flag, _)| taken.contains(*flag))
    .map(|(_, option)| (*option).to_string())
    .chain(options.iter().filter(|option| *option != "rbind").cloned())
    .chain(["remount".to_string(), "bind".to_string()])
    .collect::<Vec<_>>();
    mount_one(b"none", target, "", &options, span)
}

/// Parsed mount options, split the way rustix's typed mount API expects: plain
/// filesystem `flags`, the mount operation (`remount`/`bind`/`relocate`),
/// propagation-type changes, and any leftover free-form `data`.
struct MountSpec {
    flags: MountFlags,
    propagation: MountPropagationFlags,
    remount: bool,
    bind: bool,
    relocate: bool,
    recursive: bool,
    data: Vec<String>,
}

fn mount_options(options: &[String]) -> MountSpec {
    let mut spec = MountSpec {
        flags: MountFlags::empty(),
        propagation: MountPropagationFlags::empty(),
        remount: false,
        bind: false,
        relocate: false,
        recursive: false,
        data: Vec::new(),
    };
    for option in options {
        match option.as_str() {
            "" | "defaults" => {}
            "ro" => spec.flags |= MountFlags::RDONLY,
            "rw" => spec.flags -= MountFlags::RDONLY,
            "nosuid" => spec.flags |= MountFlags::NOSUID,
            "suid" => spec.flags -= MountFlags::NOSUID,
            "nodev" => spec.flags |= MountFlags::NODEV,
            "dev" => spec.flags -= MountFlags::NODEV,
            "noexec" => spec.flags |= MountFlags::NOEXEC,
            "exec" => spec.flags -= MountFlags::NOEXEC,
            "sync" => spec.flags |= MountFlags::SYNCHRONOUS,
            "async" => spec.flags -= MountFlags::SYNCHRONOUS,
            "dirsync" => spec.flags |= MountFlags::DIRSYNC,
            "remount" => spec.remount = true,
            "mand" => spec.flags |= MountFlags::PERMIT_MANDATORY_FILE_LOCKING,
            "nomand" => spec.flags -= MountFlags::PERMIT_MANDATORY_FILE_LOCKING,
            "noatime" => spec.flags |= MountFlags::NOATIME,
            "atime" => spec.flags -= MountFlags::NOATIME,
            "nodiratime" => spec.flags |= MountFlags::NODIRATIME,
            "diratime" => spec.flags -= MountFlags::NODIRATIME,
            "bind" => spec.bind = true,
            "rbind" => {
                spec.bind = true;
                spec.recursive = true;
            }
            "move" => spec.relocate = true,
            "rec" => spec.recursive = true,
            "silent" => spec.flags |= MountFlags::SILENT,
            "loud" => spec.flags -= MountFlags::SILENT,
            // rustix has no `MS_POSIXACL` constant; it is bit 1 << 16.
            "posixacl" => spec.flags |= MountFlags::from_bits_retain(1 << 16),
            "unbindable" => spec.propagation |= MountPropagationFlags::UNBINDABLE,
            "private" => spec.propagation |= MountPropagationFlags::PRIVATE,
            "slave" => spec.propagation |= MountPropagationFlags::DOWNSTREAM,
            "shared" => spec.propagation |= MountPropagationFlags::SHARED,
            "relatime" => spec.flags |= MountFlags::RELATIME,
            "norelatime" => spec.flags -= MountFlags::RELATIME,
            "strictatime" => spec.flags |= MountFlags::STRICTATIME,
            "nostrictatime" => spec.flags -= MountFlags::STRICTATIME,
            // What a mount that users may do themselves implies. A later option can lift it.
            "user" | "users" => {
                spec.flags |= MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC;
            }
            "owner" | "group" => spec.flags |= MountFlags::NOSUID | MountFlags::NODEV,
            // These tell mount(8) and service managers something and mean nothing to a filesystem.
            "auto" | "noauto" | "nofail" | "nouser" | "nousers" | "noowner" | "nogroup"
            | "_netdev" => {}
            value if value.starts_with("x-") || value.starts_with("X-") => {}
            value if value.starts_with("comment=") => {}
            value => spec.data.push(value.to_string()),
        }
    }
    spec
}

pub(super) fn read_mounts(path: &str) -> io::Result<Vec<MountEntry>> {
    let text = fs::read_to_string(path)?;
    Ok(text.lines().filter_map(parse_mount_line).collect())
}

fn parse_mount_line(line: &str) -> Option<MountEntry> {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    if fields.len() < 3 {
        return None;
    }
    Some(MountEntry {
        source: unescape_field(fields[0]),
        target: unescape_field(fields[1]),
        fstype: fields[2].to_string(),
    })
}

fn type_filter_matches(filters: &[String], fstype: &str) -> bool {
    let excluded = filters
        .iter()
        .filter_map(|item| item.strip_prefix("no"))
        .collect::<Vec<_>>();
    if excluded.contains(&fstype) {
        return false;
    }
    let included = filters
        .iter()
        .filter(|item| !item.starts_with("no"))
        .map(String::as_str)
        .collect::<Vec<_>>();
    included.is_empty() || included.contains(&fstype)
}

/// Undo the octal escapes that fstab and the kernel use, such as `\040` for a space.
pub(super) fn unescape_field(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if let Some(b"\\") = bytes.get(index..index + 1)
            && let Some(digits) = bytes.get(index + 1..index + 4)
            && let Ok(digits) = std::str::from_utf8(digits)
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(decoded) = u8::from_str_radix(digits, 8)
        {
            result.push(decoded);
            index += 4;
        } else {
            result.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&result).into_owned()
}

#[cfg(test)]
mod tests {
    use super::lives_on_device;

    #[test]
    fn a_file_becomes_a_device_only_for_filesystems_known_to_live_on_one() {
        let known = "nodev\ttmpfs\nnodev\toverlay\n\text4\n\tfuseblk\n";
        for fstype in ["", "auto", "ext4", "fuseblk", "vfat", "iso9660"] {
            assert!(lives_on_device(fstype, known), "{fstype}");
        }
        for fstype in ["tmpfs", "overlay", "virtiofs", "9p", "fuse.sshfs", "nfs4", "cifs"] {
            assert!(!lives_on_device(fstype, known), "{fstype}");
        }
    }
}
