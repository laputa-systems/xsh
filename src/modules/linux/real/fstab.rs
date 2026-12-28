//! The filesystems and swap areas that `/etc/fstab` lists. One line that fails holds up no other line.

use super::common::{cstring_text, io_error, ok_unit};
use super::mount::{mount_one, sets_flags, unescape_field};
use super::{SWAP_FLAG_PREFER, SWAP_FLAG_PRIO_SHIFT};
use crate::modules::linux::block::{blkid_info, partition_uuid};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use rustix::fs::{StatVfsMountFlags, statvfs};
use rustix::mount::{UnmountFlags, unmount};
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const FSTAB: &str = "/etc/fstab";
const BLOCK_DEVICES: &str = "/sys/class/block";
// An error with this number is a `NotFound`, so a boot can tell a disk that may still appear from one that is broken.
const NO_DEVICE: i32 = libc::ENOENT;
// Options that ask for something else than a new filesystem.
const OPERATIONS: [&str; 7] = ["bind", "rbind", "move", "remount", "private", "shared", "slave"];

#[derive(Clone, Debug, Default, PartialEq)]
struct FstabEntry {
    spec: String,
    file: String,
    vfstype: String,
    mntops: Vec<String>,
}

/// A line of mountinfo.
struct MountInfo {
    id: u64,
    parent: u64,
    device: String,
    root: PathBuf,
    target: PathBuf,
    fstype: String,
    source: String,
}

/// The lines of an fstab, and the numbers of those that have too few fields.
struct Fstab {
    entries: Vec<FstabEntry>,
    malformed: Vec<usize>,
}

impl FstabEntry {
    fn has(&self, option: &str) -> bool {
        self.mntops.iter().any(|value| value == option)
    }

    fn is_swap(&self) -> bool {
        self.vfstype == "swap"
    }

    fn is_bind(&self) -> bool {
        self.has("bind") || self.has("rbind")
    }

    /// Whether the mount point, or what is bound to it, is in a directory below the mount point of OUTER.
    fn is_below(&self, outer: &Self) -> bool {
        [&self.file, &self.spec]
            .iter()
            .any(|path| path.as_str() != outer.file && Path::new(path).starts_with(&outer.file))
    }

    fn makes_filesystem(&self) -> bool {
        !OPERATIONS.iter().any(|option| self.has(option))
    }
}

/// Mount what fstab lists. Lines with `noauto`, the root and what is mounted already are left alone, and so is a
/// `nofail` line whose device is not there. Every other failure is in the error, after all lines were tried.
pub(crate) fn mount_all(span: Span) -> Result<Value, RuntimeError> {
    let fstab = match read_fstab(FSTAB) {
        Ok(fstab) => fstab,
        Err(error) => return Ok(io_error("linux-mount-all", error, span)),
    };
    let mut failures = fstab
        .malformed
        .iter()
        .map(|line| RuntimeError::new("linux-mount", format!("line {line} of {FSTAB} has fewer than four fields")))
        .collect::<Vec<_>>();
    let entries = fstab
        .entries
        .iter()
        .filter(|entry| !entry.is_swap() && !entry.has("noauto") && entry.file != "/")
        .collect::<Vec<_>>();
    let mut results = entries.iter().map(|entry| mount_entry(entry, span)).collect::<Vec<_>>();
    // A later line can mount over what an earlier one needs, so such an earlier one comes again, the outer ones first.
    let mut again = (0..entries.len())
        .filter(|index| entries[index + 1..].iter().any(|later| entries[*index].is_below(later)))
        .collect::<Vec<_>>();
    again.sort_by_key(|index| (entries[*index].is_bind(), Path::new(&entries[*index].file).components().count()));
    for index in again {
        results[index] = mount_entry(entries[index], span);
    }
    for (entry, result) in entries.iter().zip(results) {
        if let Err(error) = result {
            failures.push(named(&format!("{} ({})", entry.file, entry.spec), error));
        }
    }
    Ok(outcome("linux-mount", failures, span))
}

/// Turn on every swap area that fstab lists, by the same rules as [`mount_all`].
pub(crate) fn swapon_all(span: Span) -> Result<Value, RuntimeError> {
    let fstab = match read_fstab(FSTAB) {
        Ok(fstab) => fstab,
        Err(error) => return Ok(io_error("linux-swapon-all", error, span)),
    };
    let mut failures = Vec::new();
    for entry in &fstab.entries {
        if !entry.is_swap() || entry.has("noauto") {
            continue;
        }
        if let Err(error) = swapon_entry(entry, span) {
            failures.push(named(&format!("swap {}", entry.spec), error));
        }
    }
    Ok(outcome("linux-swapon-all", failures, span))
}

/// One failure stays as it is, with its error number. Several become one error that names them all, a line for each.
fn outcome(kind: &str, mut failures: Vec<RuntimeError>, span: Span) -> Value {
    let error = match failures.len() {
        0 => return ok_unit(),
        1 => failures.remove(0),
        _ => {
            let messages = failures.iter().map(|error| error.message.as_str()).collect::<Vec<_>>();
            let error = RuntimeError::new(kind, messages.join("\n"));
            if failures.iter().any(|failure| failure.errno() == Some(NO_DEVICE.into())) {
                error.with_host_facet(&io::Error::from_raw_os_error(NO_DEVICE))
            } else {
                error
            }
        }
    };
    Value::err(Value::Error(Box::new(error.with_span(span))))
}

fn named(name: &str, mut error: RuntimeError) -> RuntimeError {
    error.message = format!("{name}: {}", error.message);
    error
}

fn mount_entry(entry: &FstabEntry, span: Span) -> Result<(), RuntimeError> {
    let host = |error: io::Error| RuntimeError::host("linux-mount", &error);
    let Some(source) = resolve_spec(&entry.spec).map_err(host)? else {
        return missing_device(entry, "linux-mount");
    };
    let target = Path::new(&entry.file);
    if !target.exists() {
        return Err(RuntimeError::new("linux-mount", "the mount point does not exist"));
    }
    if is_mounted(entry, &source, target).map_err(host)? {
        return Ok(());
    }
    let mut fstype = entry.vfstype.clone();
    if fstype == "auto" && entry.makes_filesystem() {
        fstype = blkid_info(Path::new(&source)).map_err(host)?.fstype;
        if fstype.is_empty() {
            return Err(RuntimeError::new("linux-mount", format!("cannot tell the filesystem of {source}")));
        }
    }
    mount_one(source.as_bytes(), target, &fstype, &entry.mntops, span)?;
    if entry.is_bind()
        && let Err(error) = set_bind_flags(entry, target, span)
    {
        let _ = unmount(target, UnmountFlags::DETACH);
        return Err(error);
    }
    Ok(())
}

/// The kernel ignores `ro` and its like while it binds, and takes them in a second step. That step sets every flag,
/// so it has to repeat those that the bind took over from its source.
fn set_bind_flags(entry: &FstabEntry, target: &Path, span: Span) -> Result<(), RuntimeError> {
    if !sets_flags(&entry.mntops) {
        return Ok(());
    }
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
    .chain(entry.mntops.iter().filter(|option| *option != "rbind").cloned())
    .chain(["remount".to_string(), "bind".to_string()])
    .collect::<Vec<_>>();
    mount_one(b"none", target, "", &options, span)
}

fn swapon_entry(entry: &FstabEntry, span: Span) -> Result<(), RuntimeError> {
    let host = |error: io::Error| RuntimeError::host("linux-swapon-all", &error);
    let Some(source) = resolve_spec(&entry.spec).map_err(host)? else {
        return missing_device(entry, "linux-swapon-all");
    };
    let flags = entry
        .mntops
        .iter()
        .filter_map(|option| option.strip_prefix("pri=")?.parse::<i16>().ok())
        .find(|priority| *priority >= 0)
        .map_or(0, |priority| {
            SWAP_FLAG_PREFER | (libc::c_int::from(priority) << SWAP_FLAG_PRIO_SHIFT)
        });
    let device = cstring_text(&source, "linux-swapon-all", span)?;
    if unsafe { libc::swapon(device.as_ptr(), flags) } == 0 {
        return Ok(());
    }
    match io::Error::last_os_error() {
        // It is on already.
        error if error.raw_os_error() == Some(libc::EBUSY) => Ok(()),
        error => Err(host(error)),
    }
}

fn missing_device(entry: &FstabEntry, kind: &str) -> Result<(), RuntimeError> {
    if entry.has("nofail") {
        return Ok(());
    }
    Err(RuntimeError::new(kind, "there is no such device")
        .with_host_facet(&io::Error::from_raw_os_error(NO_DEVICE)))
}

/// Whether ENTRY is mounted on TARGET as TARGET is seen now. A mount below one that came later, further up the tree,
/// doesn't count, while one below another on the same mount point does: something that fstab lists is seen there.
/// A filesystem without a device is known by its type.
fn is_mounted(entry: &FstabEntry, source: &str, target: &Path) -> io::Result<bool> {
    let target = fs::canonicalize(target)?;
    let table = fs::read_to_string("/proc/self/mountinfo")?;
    let mounts = table.lines().filter_map(parse_mountinfo_line).collect::<Vec<_>>();
    let stack = mounts_on(&mounts, &target)?;
    if entry.is_bind() {
        let source = fs::canonicalize(source)?;
        let id = mount_id(&source)?;
        let Some(holder) = mounts.iter().find(|mount| mount.id == id) else {
            return Ok(false);
        };
        let inside = source.strip_prefix(&holder.target).unwrap_or(&source);
        let root = holder.root.components().chain(inside.components()).collect::<PathBuf>();
        return Ok(stack.iter().any(|mount| mount.device == holder.device && mount.root == root));
    }
    Ok(entry.makes_filesystem()
        && stack.iter().any(|mount| {
            if source.starts_with('/') {
                real_path(&mount.source) == real_path(source)
            } else {
                mount.fstype == entry.vfstype
            }
        }))
}

/// The mounts on TARGET itself, from the one that is seen down to the first.
fn mounts_on<'a>(mounts: &'a [MountInfo], target: &Path) -> io::Result<Vec<&'a MountInfo>> {
    let mut stack = Vec::new();
    let mut id = mount_id(target)?;
    while let Some(mount) = mounts.iter().find(|mount| mount.id == id && mount.target == target) {
        stack.push(mount);
        id = mount.parent;
    }
    Ok(stack)
}

/// The number of the mount that PATH is on, which mountinfo lists too.
fn mount_id(path: &Path) -> io::Result<u64> {
    let file = fs::File::options().read(true).custom_flags(libc::O_PATH).open(path)?;
    fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd()))?
        .lines()
        .find_map(|line| line.strip_prefix("mnt_id:")?.trim().parse().ok())
        .ok_or_else(|| io::Error::from_raw_os_error(libc::ENOSYS))
}

/// ID PARENT DEVICE ROOT TARGET OPTIONS [TAG...] - FSTYPE SOURCE OPTIONS
fn parse_mountinfo_line(line: &str) -> Option<MountInfo> {
    let (mount, filesystem) = line.split_once(" - ")?;
    let mut mount = mount.split(' ');
    let mut filesystem = filesystem.split(' ');
    Some(MountInfo {
        id: mount.next()?.parse().ok()?,
        parent: mount.next()?.parse().ok()?,
        device: mount.next()?.to_string(),
        root: unescape_field(mount.next()?).into(),
        target: unescape_field(mount.next()?).into(),
        fstype: filesystem.next()?.to_string(),
        source: unescape_field(filesystem.next()?),
    })
}

fn real_path(path: &str) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

/// The source that SPEC names, or nothing when no such device is there.
fn resolve_spec(spec: &str) -> io::Result<Option<String>> {
    let Some((tag, value)) = spec.split_once('=').filter(|(tag, _)| {
        matches!(*tag, "LABEL" | "UUID" | "PARTLABEL" | "PARTUUID")
    }) else {
        return Ok((!spec.starts_with('/') || Path::new(spec).exists()).then(|| spec.to_string()));
    };
    let value = value.trim_matches('"');
    let mut found = devices_with_tag(tag, value)?;
    match found.len() {
        0 => Ok(None),
        1 => Ok(Some(found.remove(0))),
        _ => Err(io::Error::other(format!("{} all have {tag}={value}", found.join(", ")))),
    }
}

/// The devices that carry a tag. A device that another one is made of, such as a disk of a RAID, does not count, and
/// neither does a whole disk when one of its partitions matches.
fn devices_with_tag(tag: &str, value: &str) -> io::Result<Vec<String>> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut volumes = Vec::new();
    let mut disks = Vec::new();
    for device in fs::read_dir(BLOCK_DEVICES)? {
        let device = device?.path();
        let Some(name) = uevent_field(&device, "DEVNAME") else {
            continue;
        };
        let path = format!("/dev/{name}");
        let held = |device: &Path| has_entries(&device.join("holders"));
        if held(&device) || disk_of(&device).is_some_and(|disk| held(&disk)) || !has_tag(tag, value, &device, &path) {
            continue;
        }
        if has_partitions(&device) {
            disks.push(path);
        } else {
            volumes.push(path);
        }
    }
    let mut found = if volumes.is_empty() { disks } else { volumes };
    found.sort_unstable();
    // Every disk of a btrfs filesystem has its tags, and each of them mounts the whole.
    if found.len() > 1 && same_btrfs(&found)? {
        found.truncate(1);
    }
    Ok(found)
}

fn has_tag(tag: &str, value: &str, device: &Path, path: &str) -> bool {
    match tag {
        "PARTLABEL" => uevent_field(device, "PARTNAME").is_some_and(|name| name == value),
        "PARTUUID" => partition_tag(device).is_some_and(|uuid| uuid.eq_ignore_ascii_case(value)),
        _ => blkid_info(Path::new(path)).is_ok_and(|info| {
            if tag == "LABEL" {
                info.label == value
            } else {
                info.uuid.eq_ignore_ascii_case(value)
            }
        }),
    }
}

/// The PARTUUID of a partition in sysfs.
fn partition_tag(device: &Path) -> Option<String> {
    let number = |path: PathBuf| fs::read_to_string(path).ok()?.trim().parse::<u32>().ok();
    let partition = number(device.join("partition")).filter(|partition| *partition > 0)?;
    let disk = disk_of(device)?;
    let sector_size = number(disk.join("queue/logical_block_size"))?;
    let path = format!("/dev/{}", uevent_field(&disk, "DEVNAME")?);
    partition_uuid(Path::new(&path), sector_size.into(), partition).ok()
}

/// The disk that a partition is on.
fn disk_of(partition: &Path) -> Option<PathBuf> {
    partition.join("partition").exists().then_some(())?;
    Some(fs::canonicalize(partition).ok()?.parent()?.to_path_buf())
}

fn uevent_field(device: &Path, name: &str) -> Option<String> {
    fs::read_to_string(device.join("uevent"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('=').map(str::to_string))
}

fn same_btrfs(paths: &[impl AsRef<Path>]) -> io::Result<bool> {
    let mut first = None;
    for path in paths {
        let info = blkid_info(path.as_ref())?;
        if info.fstype != "btrfs" || info.uuid.is_empty() || first.as_ref().is_some_and(|id| id != &info.uuid) {
            return Ok(false);
        }
        first = Some(info.uuid);
    }
    Ok(first.is_some())
}

fn has_entries(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|mut entries| entries.next().is_some())
}

fn has_partitions(device: &Path) -> bool {
    fs::read_dir(device).is_ok_and(|entries| {
        entries.flatten().any(|entry| entry.path().join("partition").exists())
    })
}

fn read_fstab(path: &str) -> io::Result<Fstab> {
    Ok(parse_fstab(&fs::read_to_string(path)?))
}

fn parse_fstab(text: &str) -> Fstab {
    let mut fstab = Fstab { entries: Vec::new(), malformed: Vec::new() };
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let fields = line.split_whitespace().collect::<Vec<_>>();
        match fields.as_slice() {
            [] => {}
            [spec, file, vfstype, mntops, ..] => fstab.entries.push(FstabEntry {
                spec: unescape_field(spec),
                file: unescape_field(file),
                vfstype: (*vfstype).to_string(),
                mntops: mntops
                    .split(',')
                    .filter(|option| !option.is_empty())
                    .map(str::to_string)
                    .collect(),
            }),
            _ => fstab.malformed.push(index + 1),
        }
    }
    fstab
}

#[cfg(test)]
mod tests {
    use super::{FstabEntry, parse_fstab, same_btrfs};
    use crate::modules::linux::{BTRFS_FSID_OFFSET, BTRFS_LABEL_OFFSET, BTRFS_MAGIC_OFFSET, BTRFS_SUPER_OFFSET, BTRFS_SUPER_SIZE};

    #[test]
    fn matching_btrfs_labels_need_the_same_filesystem_id() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["a", "b"].map(|name| dir.path().join(name));
        let write = |path: &std::path::Path, id: u8| {
            let mut image = vec![0; BTRFS_SUPER_OFFSET as usize + BTRFS_SUPER_SIZE];
            let block = &mut image[BTRFS_SUPER_OFFSET as usize..];
            block[BTRFS_MAGIC_OFFSET..BTRFS_MAGIC_OFFSET + 8].copy_from_slice(b"_BHRfS_M");
            block[BTRFS_LABEL_OFFSET..BTRFS_LABEL_OFFSET + 4].copy_from_slice(b"data");
            block[BTRFS_FSID_OFFSET..BTRFS_FSID_OFFSET + 16].fill(id);
            std::fs::write(path, image).unwrap();
        };
        write(&paths[0], 1);
        write(&paths[1], 2);
        assert!(!same_btrfs(&paths).unwrap());
        write(&paths[1], 1);
        assert!(same_btrfs(&paths).unwrap());
        write(&paths[0], 0);
        write(&paths[1], 0);
        assert!(!same_btrfs(&paths).unwrap());
        std::fs::remove_file(&paths[1]).unwrap();
        assert_eq!(same_btrfs(&paths[1..]).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn fstab_fields_are_unescaped_as_utf8() {
        let fstab = parse_fstab(
            "# disks\n\nLABEL=a /mnt/caf\u{e9}\\040b ext4 rw,,nofail 0 2 # photos\n/x /caf\\303\\251 none bind\n/dev/b /b ext4\nnone\n/\\\u{e9} /\\9 tmpfs defaults\n",
        );
        let entry = |spec: &str, file: &str, vfstype: &str, mntops: &[&str]| FstabEntry {
            spec: spec.to_string(),
            file: file.to_string(),
            vfstype: vfstype.to_string(),
            mntops: mntops.iter().map(|option| option.to_string()).collect(),
        };
        assert_eq!(
            fstab.entries,
            [
                entry("LABEL=a", "/mnt/caf\u{e9} b", "ext4", &["rw", "nofail"]),
                entry("/x", "/caf\u{e9}", "none", &["bind"]),
                entry("/\\\u{e9}", "/\\9", "tmpfs", &["defaults"]),
            ]
        );
        assert_eq!(fstab.malformed, [5, 6]);
    }
}
