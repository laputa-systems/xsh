//! The filesystems and swap areas that `/etc/fstab` lists. One line that fails holds up no other line.

use super::common::{cstring_text, io_error, ok_unit};
use super::mount::{mount_one, read_mounts, sets_flags, unescape_field};
use super::{MountEntry, SWAP_FLAG_PREFER, SWAP_FLAG_PRIO_SHIFT};
use crate::modules::linux::block::{blkid_info, partition_uuid};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use rustix::fs::{StatVfsMountFlags, statvfs};
use rustix::mount::{UnmountFlags, unmount};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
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
    for entry in &fstab.entries {
        if entry.is_swap() || entry.has("noauto") || entry.file == "/" {
            continue;
        }
        if let Err(error) = mount_entry(entry, span) {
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
    if (entry.has("bind") || entry.has("rbind"))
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

/// Whether TARGET already shows what ENTRY asks for. A filesystem without a device is known by its type.
fn is_mounted(entry: &FstabEntry, source: &str, target: &Path) -> io::Result<bool> {
    if entry.has("bind") || entry.has("rbind") {
        let (from, to) = (fs::metadata(source)?, fs::metadata(target)?);
        return Ok((from.dev(), from.ino()) == (to.dev(), to.ino()));
    }
    let target = fs::canonicalize(target)?;
    let same_source = |mount: &MountEntry| {
        if source.starts_with('/') {
            real_path(&mount.source) == real_path(source)
        } else {
            mount.fstype == entry.vfstype
        }
    };
    Ok(entry.makes_filesystem()
        && read_mounts("/proc/mounts")?
            .iter()
            .any(|mount| Path::new(&mount.target) == target && same_source(mount)))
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
    if found.len() > 1 && found.iter().all(|path| filesystem(path) == "btrfs") {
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

fn filesystem(path: &str) -> String {
    blkid_info(Path::new(path)).map(|info| info.fstype).unwrap_or_default()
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
    use super::{FstabEntry, parse_fstab};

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
