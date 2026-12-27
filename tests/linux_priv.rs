#![cfg(target_os = "linux")]

#[macro_use]
#[path = "test_binary.rs"]
mod test_binary;

// Tests for Linux-specific XSH module functions that require elevated capabilities.
// Run with root and the capabilities needed for loop devices and mount namespaces.
// Cases report a missing capability when invoked without it.

use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use xsh::host::json::Value as JsonValue;

fn report_json(bytes: &[u8]) -> JsonValue {
    deser_json::from_str(std::str::from_utf8(bytes).expect("collector emits UTF-8 JSON"))
        .expect("collector emits one JSON report")
}

fn report_field<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    let Some(object) = (value).as_map() else {
        panic!("report field parent is not an object: {key}");
    };
    object
        .get(key)
        .unwrap_or_else(|| panic!("report field is absent: {key}"))
}

fn report_array(value: &JsonValue) -> &[JsonValue] {
    let Some(items) = (value).as_seq() else {
        panic!("report field is not an array");
    };
    items
}

fn report_text(value: &JsonValue) -> &str {
    let Some(text) = (value).as_str() else {
        panic!("report field is not text");
    };
    text
}

fn report_i64(value: &JsonValue) -> Option<i64> {
    value.as_i64()
}

/// Returns true when running as root (i.e. under test-linux-priv).
/// Use at the top of any test that needs CAP_SYS_ADMIN, CAP_MKNOD, or CAP_NET_ADMIN:
///
///   #[test]
///   fn example() {
///       if !is_root() {
///           eprintln!("skipped: example requires root and CAP_SYS_ADMIN");
///           return;
///       }
///       // ...
///   }
pub fn is_root() -> bool {
    unsafe { libc::getuid() == 0 }
}

/// Create a sparse image, attach it with the pinned image's BusyBox `losetup`,
/// call `f` with the device path, then detach. Cleanup runs even on panic.
/// Requires CAP_SYS_ADMIN — call is_root() first to skip gracefully.
fn with_loop_image<F: FnOnce(&Path, &Path)>(size_mb: u64, f: F) {
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-loop-")
        .tempdir()
        .expect("create loop image root");
    let image = root.path().join("image");
    {
        let file = std::fs::File::create(&image).expect("create loop image");
        file.set_len(size_mb * 1024 * 1024)
            .expect("set loop image size");
    }
    let _guard = LoopGuard {
        image: image.clone(),
        _root: root,
    };

    assert!(image.is_file(), "missing backing image: {}", image.display());
    // Another test can take the free device before this one does.
    let mut tries = 0;
    let device = loop {
        let free = Command::new("losetup")
            .arg("-f")
            .output()
            .expect("losetup -f");
        if !free.status.success() {
            eprintln!("skipped: no free loop device in the pinned Linux runner");
            return;
        }
        let device = PathBuf::from(
            String::from_utf8(free.stdout)
                .expect("loop device path is utf8")
                .trim(),
        );
        assert!(device.exists(), "missing free loop device: {}", device.display());
        eprintln!("loop fixture: {} backed by {}", device.display(), image.display());
        let out = Command::new("losetup")
            .arg(&device)
            .arg(&image)
            .output()
            .expect("losetup attach");
        if out.status.success() {
            break device;
        }
        if lacks_capability(&out) {
            eprintln!("skipped: CAP_SYS_ADMIN is required to attach a loop device");
            return;
        }
        tries += 1;
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(tries < 20 && stderr.contains("busy"), "losetup attach failed: {stderr}");
        std::thread::sleep(Duration::from_millis(10));
    };

    f(&device, &image);
}

fn run_script(source: &str) -> std::process::Output {
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-script-")
        .tempdir()
        .expect("create linux priv script root");
    let path = root.path().join("script.xsh");
    std::fs::write(&path, source).expect("write linux priv script");
    Command::new(test_bin!("xsh"))
        .arg(&path)
        .output()
        .expect("run xsh")
}

fn run_script_in_private_mount_namespace(
    source: &str,
    root: &Path,
    fstab: Option<&Path>,
) -> std::io::Result<std::process::Output> {
    let script = root.join("mount.xsh");
    std::fs::write(&script, source)?;
    let mut command = Command::new(test_bin!("xsh"));
    command.arg(script);
    let fstab_source = fstab.map(|path| {
        std::ffi::CString::new(path.as_os_str().as_bytes()).expect("fstab fixture path is cstr")
    });
    // This Rust harness owns the privilege boundary. The script asserts the
    // XSH result while the child namespace prevents mount propagation.
    unsafe {
        command.pre_exec(move || {
            if libc::unshare(libc::CLONE_NEWNS) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::mount(
                std::ptr::null(),
                c"/".as_ptr(),
                std::ptr::null(),
                (libc::MS_REC | libc::MS_PRIVATE) as libc::c_ulong,
                std::ptr::null(),
            ) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            if let Some(source) = &fstab_source
                && libc::mount(
                    source.as_ptr(),
                    c"/etc/fstab".as_ptr(),
                    std::ptr::null(),
                    libc::MS_BIND as libc::c_ulong,
                    std::ptr::null(),
                ) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command.output()
}

fn xsh_string_literal(text: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\0' => quoted.push_str("\\0"),
            ch => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

fn assert_no_child_process_trace(trace: &str) {
    let mut initial_execs = 0;
    for line in trace.lines() {
        let Some((call_prefix, _)) = line.split_once('(') else {
            continue;
        };
        let syscall = call_prefix.split_whitespace().last().unwrap_or("");
        if syscall == "execve" || syscall == "execveat" {
            initial_execs += 1;
        }
        assert!(
            syscall != "fork" && syscall != "vfork",
            "collector created a child: {line}"
        );
        if syscall == "clone" || syscall == "clone3" {
            assert!(
                line.contains("CLONE_THREAD"),
                "collector attempted a process clone: {line}"
            );
        }
    }
    assert_eq!(initial_execs, 1, "collector performed a secondary exec");
}

fn lacks_capability(output: &std::process::Output) -> bool {
    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr.contains("Operation not permitted")
        || stderr.contains("operation not permitted")
        || stderr.contains("Permission denied")
        || stderr.contains("permission denied")
}

fn wait_for_path(path: &Path, timeout: Duration, child: &mut Child) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return;
        }
        if let Some(status) = child.try_wait().expect("poll child") {
            panic!("child exited before marker: {status}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("timed out waiting for marker {}", path.display());
}

fn wait_child_status(child: &mut Child, timeout: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("poll child") {
            return status;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let status = child.wait().expect("wait killed child");
    panic!("timed out waiting for child: {status}");
}

fn mount_visible_in_parent(path: &Path) -> bool {
    let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").expect("read mountinfo");
    mountinfo
        .lines()
        .any(|line| line.split_whitespace().nth(4) == path.to_str())
}

// The mount and its optional bind-mounted fstab exist only in a child mount
// namespace. TempDir removes the fixture after the child exits or on panic.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_tmpfs_mount_is_mountpoint_disk_usage_and_cleanup() {
    if !is_root() {
        eprintln!("skipped: private mount namespace requires root and CAP_SYS_ADMIN");
        return;
    }
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-mount-")
        .tempdir()
        .expect("create mount test root");
    let target = root.path().join("target");
    std::fs::create_dir_all(&target).expect("create tmpfs target");
    assert!(!mount_visible_in_parent(&target));
    let source = format!(
        "\
let target = Path({})
  linux.mount(b\"none\", target, fstype: \"tmpfs\", options: [\"size=4m\", \"nosuid\", \"nodev\"])?
  let mounted = linux.is_mountpoint(target)?
  let usage = linux.disk_usage(target)?.collect()
  print ${{mounted}} ${{usage[0].mount == target.display()}} ${{usage[0].fstype == \"tmpfs\"}} ${{usage[0].total > 0}}
",
        xsh_string_literal(target.to_str().unwrap())
    );

    let output = match run_script_in_private_mount_namespace(&source, root.path(), None) {
        Ok(output) => output,
        Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
            eprintln!("skipped: CAP_SYS_ADMIN is required to create a private mount namespace");
            return;
        }
        Err(error) => panic!("start private mount test: {error}"),
    };
    assert!(
        !mount_visible_in_parent(&target),
        "mount escaped its namespace"
    );
    if !output.status.success() && lacks_capability(&output) {
        eprintln!("skipped: CAP_SYS_ADMIN is required for the tmpfs mount");
        return;
    }

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "true true true true\n"
    );
    root.close().expect("remove mount test root");
    assert!(!target.exists(), "mount test root was not removed");
}

// A read-only remount of a bind mount has to leave the filesystem it shows
// writable through its other mounts.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_bind_remount_changes_only_the_bind_mount() {
    if !is_root() {
        eprintln!("skipped: private mount namespace requires root and CAP_SYS_ADMIN");
        return;
    }
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-remount-")
        .tempdir()
        .expect("create remount test root");
    let source_dir = root.path().join("source");
    let target = root.path().join("target");
    std::fs::create_dir_all(&source_dir).expect("create source");
    std::fs::create_dir_all(&target).expect("create target");
    let source = format!(
        "\
let source = Path({})
let target = Path({})
linux.mount(b\"none\", source, fstype: \"tmpfs\", options: [\"size=4m\"])?
linux.mount(source.bytes(), target, options: [\"bind\"])?
linux.mount(source.bytes(), target, options: [\"remount\", \"bind\", \"ro\"])?
let refused = fp\"{{target}}/refused\".write(\"x\") is Err(_)
fp\"{{source}}/written\".write(\"x\")?
let seen = fp\"{{target}}/written\".exists()?
print ${{refused}} ${{seen}}
",
        xsh_string_literal(source_dir.to_str().unwrap()),
        xsh_string_literal(target.to_str().unwrap())
    );

    let output = match run_script_in_private_mount_namespace(&source, root.path(), None) {
        Ok(output) => output,
        Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
            eprintln!("skipped: CAP_SYS_ADMIN is required to create a private mount namespace");
            return;
        }
        Err(error) => panic!("start remount test: {error}"),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true true\n");
}

// The failing calls run after private mount propagation is established in the
// child. TempDir removes the fixture even if an assertion fails.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_mount_and_switch_root_fail_within_private_namespace() {
    if !is_root() {
        eprintln!("skipped: private mount namespace requires root and CAP_SYS_ADMIN");
        return;
    }
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-failure-")
        .tempdir()
        .expect("create failure test root");
    let target = root.path().join("target");
    let missing_root = root.path().join("missing-root");
    let fstab = root.path().join("fstab");
    std::fs::create_dir_all(&target).expect("create mount target");
    std::fs::write(
        &fstab,
        format!("none {} xsh_missing_fs defaults 0 0\n", target.display()),
    )
    .expect("write fstab fixture");
    let parent_fstab = std::fs::read_to_string("/etc/fstab").expect("read parent fstab");
    // This host test creates the mount namespace before XSH starts. A native
    // test cannot safely establish that privilege boundary by itself.
    let source = format!(
        "\
let target = Path({})
let missing_root = Path({})
  match linux.mount(b\"none\", target, fstype: \"xsh_missing_fs\") {{
    Err(error) => test.error_kind(error, \"linux-mount\")?
    Ok(_) => test.fail(\"mount with unknown filesystem succeeded\")?
  }}
  test.ok(! linux.is_mountpoint(target)?)?
  match linux.mount_all() {{
    Err(error) => test.error_kind(error, \"linux-mount\")?
    Ok(_) => test.fail(\"mount_all with unknown filesystem succeeded\")?
  }}
  test.ok(! linux.is_mountpoint(target)?)?
  match linux.switch_root(missing_root, p\"/sbin/init\") {{
    Err(error) => test.error_kind(error, \"linux-switch-root\")?
    Ok(_) => test.fail(\"switch_root with missing root succeeded\")?
  }}
  print \"failure paths checked\"
",
        xsh_string_literal(target.to_str().unwrap()),
        xsh_string_literal(missing_root.to_str().unwrap()),
    );

    let output = match run_script_in_private_mount_namespace(&source, root.path(), Some(&fstab)) {
        Ok(output) => output,
        Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
            eprintln!("skipped: CAP_SYS_ADMIN is required to create a private mount namespace");
            return;
        }
        Err(error) => panic!("start private mount failure test: {error}"),
    };
    assert!(
        !mount_visible_in_parent(&target),
        "mount escaped its namespace"
    );
    assert_eq!(
        std::fs::read_to_string("/etc/fstab").expect("read parent fstab after child"),
        parent_fstab,
        "fstab fixture escaped its namespace"
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "failure paths checked\n"
    );
    root.close().expect("remove failure test root");
    assert!(!target.exists(), "failure test root was not removed");
}

// Real ext4 images on loop devices, and an fstab that exists only in the child's
// mount namespace. The script rewrites that fstab for each case.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_every_fstab_line_is_mounted_or_named() {
    if !is_root() {
        eprintln!("skipped: loop devices and mounts require root and CAP_SYS_ADMIN");
        return;
    }
    with_loop_image(8, |first, _| {
        with_loop_image(8, |second, _| {
            // A label is looked for on every disk of the machine, so it has to be this test's own.
            let label = format!("xsh {}", std::process::id());
            for (device, label) in [(first, label.as_str()), (second, "xsh-second")] {
                let made = Command::new("mke2fs")
                    .args(["-q", "-F", "-t", "ext4", "-L", label])
                    .arg(device)
                    .output()
                    .expect("run mke2fs");
                assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
            }
            let root = tempfile::Builder::new()
                .prefix("xsh-linux-priv-fstab-")
                .tempdir()
                .expect("create fstab test root");
            let fstab = root.path().join("fstab");
            std::fs::write(&fstab, "").expect("write fstab fixture");
            let source = FSTAB_CASES
                .replace("@FIRST@", &xsh_string_literal(first.to_str().unwrap()))
                .replace("@SECOND@", &xsh_string_literal(second.to_str().unwrap()))
                .replace("@LABEL@", &xsh_string_literal(&label))
                .replace("@WORK@", &xsh_string_literal(root.path().to_str().unwrap()));
            let output = match run_script_in_private_mount_namespace(&source, root.path(), Some(&fstab)) {
                Ok(output) => output,
                Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
                    eprintln!("skipped: CAP_SYS_ADMIN is required to create a private mount namespace");
                    return;
                }
                Err(error) => panic!("start fstab test: {error}"),
            };
            assert!(
                output.status.success(),
                "stdout: {}\nstderr: {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(String::from_utf8(output.stdout).unwrap(), "every line checked\n");
        });
    });
}

const FSTAB_CASES: &str = r#"
let first = @FIRST@
let second = @SECOND@
let label = @LABEL@
let spec = "LABEL=" + label.replace(" ", with: "\\040")
let work = Path(@WORK@)
let one = fp"{work}/one"
let two = fp"{work}/zwei é"
let place = f"{work}/zwei\\040é"

proc mounts() -> Result[Map[Str], Error] {
  var found: Map[Str] = {}
  for line in p"/proc/self/mounts".read_text()?.lines() {
    let fields = line.split(" ")
    let shown = f"{fields[0]} {fields[3]}"
    if fields[1] == one.display() { found["one"] = shown }
    if fields[1] == place { found["two"] = shown }
  }
  Ok(found)
}

type Boot = {mounts: Map[Str], error: Str, missing: Bool}

# The mounts and the error that TEXT leads to. Nothing stays mounted.
proc booted(text: Str) -> Result[Boot, Error] {
  fp"{work}/fstab".write(text)
  let result = linux.mount_all()
  let left = mounts()?
  if "one" in left { linux.umount(one) }
  if "two" in left { linux.umount(two) }
  if let Err(problem) = result {
    return Ok(Boot(mounts: left, error: problem.message, missing: problem is NotFound))
  }
  Ok(Boot(mounts: left, error: "", missing: false))
}

proc main() {
  one.mkdir()
  two.mkdir()
  for option in ["defaults", "nofail", "auto", "_netdev", "exec", "suid", "dev", "async", "atime", "comment=x", "x-systemd.automount", "ro,rw", "users,suid,dev,exec"] {
    let {mounts, error, ..} = booted(f"{first} {one} ext4 {option} 0 2\n")?
    let shown = mounts.get("one") ?? ""
    test.ok(error == "" and shown == f"{first} rw,relatime", f"{option}: {error} {shown}")?
  }
  test.eq(booted(f"{first} {one} ext4 user,exec,ro 0 2\n")?.mounts["one"], f"{first} ro,nosuid,nodev,relatime")?

  # A tag names one device. Names can hold spaces and letters outside ASCII.
  let named = booted(f"{spec} {one} auto defaults 0 2\nUUID={linux.blkid(Path(second))?.uuid.upper()} {place} ext4 nofail 0 2\n")?
  test.eq(named.error, "")?
  test.ok(named.mounts["one"].starts_with(first) and named.mounts["two"].starts_with(second))?

  # A line that fails is named, and the next one is mounted.
  let rest = f"{second} {place} ext4 defaults 0 2\n"
  let gone = booted(f"LABEL=xsh-gone {one} ext4 defaults 0 2\n" + rest)?
  test.eq(gone.error, f"{one} (LABEL=xsh-gone): there is no such device")?
  test.ok(gone.missing and "two" in gone.mounts)?
  test.eq(booted(f"LABEL=xsh-gone {one} ext4 nofail 0 2\n" + rest)?.error, "")?
  let broken = booted(f"{first} {one} iso9660 nofail 0 2\n{first} {work}/none ext4 defaults 0 2\n{first} {one}\n" + rest)?
  test.eq([line.split(": ")[0] for line in broken.error.lines()], ["line 3 of /etc/fstab has fewer than four fields", f"{one} ({first})", f"{work}/none ({first})"])?
  test.ok(! broken.missing and "two" in broken.mounts)?

  # What is mounted already stays as it is.
  fp"{work}/fstab".write(f"{first} {one} ext4 defaults 0 2\n/dev/xsh-root / ext4 defaults 0 1\n{one} {place} none bind,ro 0 0\n")
  linux.mount_all()
  let once = p"/proc/self/mounts".read_text()?
  linux.mount_all()
  test.eq(p"/proc/self/mounts".read_text()?, once)?
  test.eq(mounts()?["two"], f"{first} ro,relatime")?
  linux.umount(two)
  linux.umount(one)

  # A bind keeps what its source forbids, and adds what its own line forbids.
  let binds = [
    {option: "bind", flags: "rw,nosuid,relatime"},
    {option: "bind,nodev", flags: "rw,nosuid,nodev,relatime"},
    {option: "bind,suid,noexec", flags: "rw,noexec,relatime"},
  ]
  for {option, flags} in binds {
    fp"{work}/fstab".write(f"{first} {one} ext4 nosuid 0 2\n{one} {place} none {option} 0 0\n")
    linux.mount_all()
    test.eq(mounts()?["two"], f"{first} {flags}")?
    linux.umount(two)
    linux.umount(one)
  }

  # The outer disk comes late, or stands below the inner one in the file. The inner one is not left hidden below it.
  let inner = fp"{one}/photos"
  linux.mount(bytes.from_text(first), one, fstype: "ext4")
  inner.mkdir()
  linux.umount(one)
  inner.mkdir()
  linux.mount(bytes.from_text(second), two, fstype: "ext4")
  fp"{two}/mark".write("")
  linux.umount(two)
  let disk = fp"{work}/disk"
  let outer = f"{disk} {one} ext4 defaults 0 2\n"
  let photos = f"{second} {inner} ext4 defaults 0 2\n"
  for text in [outer + photos, photos + outer] {
    fp"{work}/fstab".write(text)
    test.ok(linux.mount_all() is Err(_))?
    disk.symlink(to: Path(first))
    linux.mount_all()
    test.ok(fp"{inner}/mark".exists()?, f"a disk is hidden: {text}")?
    let stack = p"/proc/self/mounts".read_text()?
    linux.mount_all()
    test.eq(p"/proc/self/mounts".read_text()?, stack)?
    for place in [inner, one, inner] { linux.umount(place) }
    disk.remove()
  }

  # Lines that share a mount point are mounted once each, and a directory can be bound to itself.
  fp"{work}/fstab".write(f"{first} {one} ext4 defaults 0 2\n{second} {one} ext4 defaults 0 2\n{place} {place} none bind,ro 0 0\n{place} {one} none bind 0 0\ntmpfs {one} tmpfs defaults 0 0\n")
  linux.mount_all()
  test.ok(" ro," in mounts()?["two"])?
  let shared = p"/proc/self/mounts".read_text()?
  linux.mount_all()
  test.eq(p"/proc/self/mounts".read_text()?, shared)?
  linux.umount(two)
  for _ in [1, 2, 3, 4] { linux.umount(one) }

  # A file with a filesystem is mounted through a device of its own, once, and that device goes with it.
  let image = fp"{work}/image"
  image.write("")
  image.truncate(4194304)
  run mke2fs -q -F -t ext4 $image
  let loops = linux.loop_list()?.collect().len()
  fp"{work}/fstab".write(f"{image} {one} ext4 loop,ro 0 0\n{image} {place} auto offset=0 0 0\n")
  linux.mount_all()
  let imaged = p"/proc/self/mounts".read_text()?
  linux.mount_all()
  test.eq(p"/proc/self/mounts".read_text()?, imaged)?
  test.eq([line.words().collect()[2..4].join(" ") for line in imaged.lines() if f" {place} " in line or f" {one} " in line], ["ext4 ro,relatime", "ext4 rw,relatime"])?
  linux.umount(two)
  linux.umount(one)
  linux.mount(bytes.from_text(f"{image}"), one, options: ["ro"])
  linux.umount(one)
  for _ in range(100) {
    if linux.loop_list()?.collect().len() == loops { break }
    time.sleep(10ms)?
  }
  test.eq(linux.loop_list()?.collect().len(), loops)?

  # Also a bind asked for by itself takes what its options forbid.
  linux.mount(bytes.from_text(first), one, fstype: "ext4", options: ["nosuid"])
  linux.mount(bytes.from_text(f"{one}"), two, options: ["bind", "ro"])
  test.eq(mounts()?["two"], f"{first} ro,nosuid,relatime")?
  linux.umount(two)
  linux.umount(one)

  # Two devices with one label: neither is a guess worth making.
  run mke2fs -q -F -t ext4 -L $label $second
  let twins = booted(f"{spec} {one} ext4 defaults 0 2\n")?
  test.ok(twins.mounts.is_empty() and first in twins.error and second in twins.error, twins.error)?

  # A block device has no length of its own, and is recognized all the same.
  linux.mkswap(Path(second))
  test.eq(linux.blkid(Path(second))?.type, "swap")?
  print "every line checked"
}
"#;

// Character-device creation is limited to a private temporary directory in
// the pinned container; TempDir removes the node on success and on panic.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_mknod_creates_character_device_when_permitted() {
    if !is_root() {
        eprintln!("skipped: character-device creation requires root and CAP_MKNOD");
        return;
    }
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-mknod-")
        .tempdir()
        .expect("create mknod root");
    let node = root.path().join("xsh-null");
    let source = format!(
        "\
let node = Path({})
  linux.mknod(node, \"char\", 1, 3)?
  print ${{node.exists()?}}
",
        xsh_string_literal(node.to_str().unwrap())
    );

    let output = run_script(&source);
    if !output.status.success() && lacks_capability(&output) {
        eprintln!("skipped: CAP_MKNOD is required to create a character device");
        return;
    }

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
}

// LoopGuard detaches a loop device still backed by the temporary image on
// success or panic; its TempDir then removes that image.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_loop_attach_list_and_detach_release_device() {
    if !is_root() {
        eprintln!("skipped: loop device access requires root and CAP_SYS_ADMIN");
        return;
    }
    with_loop_image(1, |device, image| {
        // The host harness owns the real loop device and its panic-safe cleanup;
        // XSH observes and releases it through its public Linux API.
        let source = format!(
            "\
let device = Path({})
let image = Path({})
proc listed_until_released(device: Path) -> Bool {{
  var tries = 0
  while tries < 100 {{
    return false unless linux.loop_list()?.collect() |> any .device == device
    time.sleep(10ms)?
    tries += 1
  }}
  true
}}
  test.ok(linux.loop_list()?.collect() |> any .device == device)?
  linux.loop_detach(device)?
  test.ok(! listed_until_released(device))?
  let attached = linux.loop_attach(image, device)?
  test.ok(attached == device)?
  test.ok(! linux.blockdev_info(attached)?.read_only)?
  test.ok(linux.loop_list()?.collect() |> any .device == attached)?
  linux.loop_detach(attached)?
  test.ok(! listed_until_released(attached))?
  print \"detached\"
",
            xsh_string_literal(device.to_str().unwrap()),
            xsh_string_literal(image.to_str().unwrap()),
        );
        let output = run_script(&source);
        assert!(
            output.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "detached\n");
    });
}

/// An empty ext2 superblock with a label, which is all that a search for the label reads.
fn write_labeled_image(path: &Path, label: &str) {
    let mut image = vec![0_u8; 1 << 20];
    image[1024 + 56..1024 + 58].copy_from_slice(&0xef53_u16.to_le_bytes());
    image[1024 + 120..1024 + 120 + label.len()].copy_from_slice(label.as_bytes());
    std::fs::write(path, image).expect("write labeled image");
}

#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_two_devices_with_one_label_are_named_and_not_guessed() {
    if !is_root() {
        eprintln!("skipped: loop device access requires root and CAP_SYS_ADMIN");
        return;
    }
    let label = format!("xsh{}", std::process::id());
    with_loop_image(1, |first, image| {
        write_labeled_image(image, &label);
        let find = |expected: &str| {
            let output = run_script(&format!(
                "match linux.find_device(\"LABEL\", \"{label}\") {{\n  Ok(found) => print ${{found ?? p\"none\"}}\n  Err(failure) => print ${{failure.message}}\n}}\n"
            ));
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(String::from_utf8(output.stdout).unwrap().trim_end(), expected);
        };
        find(first.to_str().unwrap());
        with_loop_image(1, |second, image| {
            write_labeled_image(image, &label);
            let mut both = [first.to_str().unwrap(), second.to_str().unwrap()];
            both.sort_unstable();
            find(&format!("{} all have LABEL={label}", both.join(", ")));
        });
    });
}

// A private PID namespace and matching proc mount contain the process-wide
// signal. The test harness is its init, so neither concurrent tests nor the
// container's supervising process can be signalled by the fixture.
#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_kill_all_signals_contained_new_session_process() {
    if !is_root() {
        eprintln!("skipped: kill_all fixture requires root in an isolated PID namespace");
        return;
    }
    const ISOLATED: &str = "XSH_TEST_KILL_ALL_ISOLATED";
    if std::env::var_os(ISOLATED).is_none() {
        let output = Command::new("unshare")
            .args(["--pid", "--fork", "--mount-proc"])
            .arg(std::env::current_exe().expect("current privileged test executable"))
            .args([
                "--exact",
                "linux_priv_kill_all_signals_contained_new_session_process",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(ISOLATED, "1")
            .output()
            .expect("start private PID namespace");
        if !output.status.success() && lacks_capability(&output) {
            eprintln!("skipped: CAP_SYS_ADMIN is required for a private PID namespace");
            return;
        }
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "isolated rerun did not pass exactly this test\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    assert_eq!(
        unsafe { libc::getpid() },
        1,
        "fixture must be namespace init"
    );
    // The inherited outer session has no visible ID in this PID namespace.
    // Give descendants a local session before XSH inspects process identity.
    assert!(
        unsafe { libc::setsid() } > 0,
        "create namespace-local session"
    );
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-kill-all-")
        .tempdir()
        .expect("create kill_all fixture root");
    let marker = root.path().join("ready");
    let mut child = unsafe {
        let mut command = Command::new(test_bin!("xsh-test-helper"));
        command
            .arg("ready-sleep")
            .arg(&marker)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        ChildCleanup(command.spawn().expect("spawn new-session helper"))
    };
    wait_for_path(&marker, Duration::from_secs(3), &mut child.0);

    let output = run_script(
        "\
  linux.kill_all(signal: \"TERM\", except_pid1: true)?
  print \"done\"
",
    );
    if !output.status.success() && lacks_capability(&output) {
        eprintln!("skipped: permission to signal the isolated child session is unavailable");
        return;
    }

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "done\n");
    let status = wait_child_status(&mut child.0, Duration::from_secs(3));
    assert!(!status.success(), "{status}");

    let mut stderr = Vec::new();
    child
        .0
        .stderr
        .take()
        .expect("child stderr")
        .read_to_end(&mut stderr)
        .expect("read child stderr");
    assert!(stderr.is_empty(), "{}", String::from_utf8_lossy(&stderr));
}

#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn linux_priv_fuser_separates_six_digit_holder_pids() {
    if !is_root() {
        eprintln!("skipped: fuser PID namespace fixture requires root");
        return;
    }
    const ISOLATED: &str = "XSH_TEST_FUSER_PID_ISOLATED";
    if std::env::var_os(ISOLATED).is_none() {
        let output = Command::new("unshare")
            .args(["--pid", "--fork", "--mount-proc"])
            .arg(std::env::current_exe().expect("current privileged test executable"))
            .args([
                "--exact",
                "linux_priv_fuser_separates_six_digit_holder_pids",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(ISOLATED, "1")
            .output()
            .expect("start private PID namespace");
        if !output.status.success() && lacks_capability(&output) {
            eprintln!("skipped: CAP_SYS_ADMIN is required for a private PID namespace");
            return;
        }
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "isolated rerun did not pass exactly this test\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    assert_eq!(std::process::id(), 1);
    std::fs::write("/proc/sys/kernel/ns_last_pid", "100000\n")
        .expect("set private PID namespace counter");

    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join(".work/tmp");
    std::fs::create_dir_all(&scratch).expect("create ignored test scratch directory");
    let root = tempfile::Builder::new()
        .prefix("xsh-linux-priv-fuser-")
        .tempdir_in(scratch)
        .expect("create fuser fixture");
    let held = root.path().join("held");
    std::fs::write(&held, "held").expect("write held file");
    let first = ChildCleanup(
        Command::new("sleep")
            .arg("30")
            .stdin(Stdio::from(
                std::fs::File::open(&held).expect("open held file for first holder"),
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start first file holder"),
    );
    let second = ChildCleanup(
        Command::new("sleep")
            .arg("30")
            .stdin(Stdio::from(
                std::fs::File::open(&held).expect("open held file for second holder"),
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start second file holder"),
    );
    let expected = [first.0.id().to_string(), second.0.id().to_string()];
    assert!(
        expected.iter().all(|pid| {
            pid.parse::<u32>()
                .is_ok_and(|number| number >= 100_000)
        }),
        "{expected:?}"
    );

    let fuser = Path::new(env!("CARGO_MANIFEST_DIR")).join("core/fuser.xsh");
    let output = Command::new(test_bin!("xsh"))
        .arg(fuser)
        .arg("--")
        .arg("-v")
        .arg(&held)
        .output()
        .expect("run fuser on the held file");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("fuser stdout is UTF-8");
    let actual = stdout.split_whitespace().collect::<Vec<_>>();
    let expected = expected.iter().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(actual, expected);
    let stderr = String::from_utf8(output.stderr).expect("fuser stderr is UTF-8");
    for pid in &expected {
        assert!(
            stderr
                .lines()
                .any(|line| line.split_whitespace().any(|field| field == *pid)),
            "fuser table does not contain PID {pid}: {stderr}"
        );
    }
}

#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn system_report_sysctl_denial_as_unprivileged_reader_creates_no_child() {
    assert_eq!(
        unsafe { libc::geteuid() },
        0,
        "the denied-source fixture requires root to drop privileges"
    );
    let fixture = tempfile::Builder::new()
        .prefix("xsh-system-report-denied-")
        .tempdir_in("/tmp")
        .expect("create denied-source fixture");
    let root = fixture.path();
    for directory in [
        root.to_path_buf(),
        root.join("proc"),
        root.join("proc/sys"),
        root.join("proc/sys/kernel"),
        root.join("proc/sys/vm"),
    ] {
        std::fs::create_dir_all(&directory).expect("create fixture directory");
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755))
            .expect("make fixture directory traversable by the unprivileged reader");
    }
    std::fs::write(root.join("proc/cmdline"), "quiet\n").expect("write fixture command line");
    std::fs::write(root.join("proc/modules"), "").expect("write fixture module list");
    let denied = root.join("proc/sys/kernel/pid_max");
    std::fs::write(&denied, "4194304\n").expect("write denied sysctl");
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o000))
        .expect("deny sysctl read to the unprivileged reader");
    std::fs::write(root.join("proc/sys/vm/swappiness"), "60\n")
        .expect("write readable neighboring sysctl");
    for readable in [
        root.join("proc/cmdline"),
        root.join("proc/modules"),
        root.join("proc/sys/vm/swappiness"),
    ] {
        std::fs::set_permissions(&readable, std::fs::Permissions::from_mode(0o644))
            .expect("make valid source readable by the unprivileged reader");
    }
    let script = root.join("collect.xsh");
    let source = format!(
        "use core.lib.system_report_live as collector\nuse core.lib.system_report as model\nlet root = fs.open_root(fp{})?\nlet report = collector.collect_from_root(root, \"fixture-arch\", 4096, 100, \"kernel\", true)?\nlet encoded = model.encode_report_json(report, true, false)?\nprint $encoded\n",
        xsh_string_literal(root.to_str().expect("fixture path is UTF-8")),
    );
    std::fs::write(&script, source).expect("write collector fixture script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o644))
        .expect("make collector fixture script readable");
    let trace = root.join("process.trace");
    std::fs::write(&trace, "").expect("create process trace");
    std::fs::set_permissions(&trace, std::fs::Permissions::from_mode(0o666))
        .expect("make process trace writable by the unprivileged tracer");

    let output = Command::new("/usr/bin/strace")
        .args(["-f", "-qq", "-s", "4096", "-e", "trace=process", "-o"])
        .arg(&trace)
        .arg("--")
        .arg(test_bin!("xsh"))
        .arg(&script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .uid(65534)
        .gid(65534)
        .env_clear()
        .env("PATH", "/nonexistent")
        .env("HOME", "/nonexistent")
        .env("LANG", "C")
        .env("XSH_MODULE_PATH", env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run collector as an unprivileged reader");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let process_trace = std::fs::read_to_string(&trace).expect("read process trace");
    assert_no_child_process_trace(&process_trace);
    let report = report_json(&output.stdout);
    let sysctls = report_array(report_field(report_field(&report, "kernel"), "sysctls"));
    let pid_max = sysctls
        .iter()
        .find(|item| report_text(report_field(item, "name")) == "kernel.pid_max")
        .expect("pid_max observation is retained");
    let pid_max_value = report_field(pid_max, "value");
    assert_eq!(
        report_text(report_field(pid_max_value, "state")),
        "permission_denied"
    );
    assert!(report_field(pid_max_value, "value").is_null());
    let swappiness = sysctls
        .iter()
        .find(|item| report_text(report_field(item, "name")) == "vm.swappiness")
        .expect("neighboring sysctl is retained");
    let swappiness_value = report_field(swappiness, "value");
    assert_eq!(
        report_text(report_field(swappiness_value, "state")),
        "observed"
    );
    assert_eq!(report_text(report_field(swappiness_value, "value")), "60");
    assert!(
        report_array(report_field(&report, "issues"))
            .iter()
            .any(|issue| {
                report_text(report_field(issue, "section")) == "kernel"
                    && report_text(report_field(issue, "field")) == "sysctl.kernel.pid_max"
                    && report_text(report_field(issue, "state")) == "permission_denied"
                    && report_i64(report_field(issue, "errno")) == Some(i64::from(libc::EACCES))
            })
    );
}

#[test]
#[ignore = "requires root; run by the privileged test stage"]
fn system_report_pci_keeps_numeric_ids_without_a_label_database_or_helper() {
    let fixture = tempfile::Builder::new()
        .prefix("xsh-system-report-no-ids-")
        .tempdir_in("/tmp")
        .expect("create database-free source root");
    let root = fixture.path();
    let device = root.join("sys/bus/pci/devices/0000:00:01.0");
    std::fs::create_dir_all(&device).expect("create PCI source directory");
    for (name, value) in [
        ("vendor", "0x1234\n"),
        ("device", "0xabcd\n"),
        ("subsystem_vendor", "0x1234\n"),
        ("subsystem_device", "0x0001\n"),
        ("class", "0x020000\n"),
        ("revision", "0x01\n"),
    ] {
        std::fs::write(device.join(name), value).expect("write numeric PCI source");
    }
    let script = root.join("collect.xsh");
    let source = format!(
        "use core.lib.system_report_live as collector\nuse core.lib.system_report as model\nlet root = fs.open_root(fp{})?\nlet report = collector.collect_from_root(root, \"fixture-arch\", 4096, 100, \"pci\", true)?\nlet encoded = model.encode_report_json(report, true, false)?\nprint $encoded\n",
        xsh_string_literal(root.to_str().expect("fixture path is UTF-8")),
    );
    std::fs::write(&script, source).expect("write database-free collector script");
    let trace = root.join("process-and-files.trace");
    let output = Command::new("/usr/bin/strace")
        .args(["-f", "-qq", "-s", "4096", "-e", "trace=process,file", "-o"])
        .arg(&trace)
        .arg("--")
        .arg(test_bin!("xsh"))
        .arg(&script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_clear()
        .env("PATH", "/nonexistent")
        .env("HOME", "/nonexistent")
        .env("LANG", "C")
        .env("XSH_MODULE_PATH", env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run PCI collector without command search or label database");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let syscall_trace = std::fs::read_to_string(&trace).expect("read collector trace");
    assert_no_child_process_trace(&syscall_trace);
    for database in ["pci.ids", "usb.ids", "hwdb.bin", "/usr/share/hwdata"] {
        assert!(
            !syscall_trace.contains(database),
            "collector accessed a label database: {database}"
        );
    }
    let report = report_json(&output.stdout);
    let functions = report_array(report_field(report_field(&report, "pci"), "functions"));
    assert_eq!(functions.len(), 1);
    assert_eq!(
        report_text(report_field(&functions[0], "address")),
        "0000:00:01.0"
    );
    assert_eq!(
        report_i64(report_field(&functions[0], "vendor_id")),
        Some(0x1234)
    );
    assert_eq!(
        report_i64(report_field(&functions[0], "device_id")),
        Some(0xabcd)
    );
}

struct ChildCleanup(Child);

impl Drop for ChildCleanup {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct LoopGuard {
    image: PathBuf,
    _root: tempfile::TempDir,
}

impl Drop for LoopGuard {
    fn drop(&mut self) {
        if let Ok(output) = Command::new("losetup").arg("-a").output() {
            let backing = self.image.to_string_lossy();
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let Some((device, status)) = line.split_once(':') else {
                    continue;
                };
                // util-linux puts the file in parentheses, BusyBox doesn't.
                let file = status.split_whitespace().last().unwrap_or_default();
                if file.trim_matches(['(', ')']) == backing {
                    let _ = Command::new("losetup").arg("-d").arg(device).output();
                }
            }
        }
    }
}
