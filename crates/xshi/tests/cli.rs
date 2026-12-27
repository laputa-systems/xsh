#[macro_use]
#[path = "../../../tests/test_binary.rs"]
mod test_binary;

#[path = "program.rs"]
mod program;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod terminal_storm;

use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::io::Write;
use std::process::{Command, Output, Stdio};

/// A HOME outside the checkout. A temporary directory may lie inside it, where
/// denv finds the repository's `.envrc` and reports it as blocked.
fn private_home() -> tempfile::TempDir {
    tempfile::tempdir_in("/tmp").expect("temporary HOME")
}

/// Runs a freshly written executable, retrying while Linux refuses it as busy.
/// A sibling test thread that forks while the copy is open for writing hands
/// its writable descriptor to its child until that child execs, so the exec
/// fails with ETXTBSY for a few milliseconds after the copy closed.
fn output_of_fresh_executable(command: &mut Command) -> std::io::Result<Output> {
    const RETRIES: u32 = 20;
    let mut delay = std::time::Duration::from_millis(1);
    for _ in 0..RETRIES {
        match command.output() {
            Err(error) if error.raw_os_error() == Some(libc::ETXTBSY) => {
                std::thread::sleep(delay);
                delay = (delay * 2).min(std::time::Duration::from_millis(50));
            }
            result => return result,
        }
    }
    command.output()
}

/// Runs `xshi` against a private HOME so no test reads or writes the
/// developer's history, trust, or configuration.
fn xshi(args: &[&str]) -> (Output, tempfile::TempDir) {
    let home = private_home();
    let output = Command::new(program::xshi())
        .args(args)
        .env("HOME", home.path())
        .env("USER", "testuser")
        .current_dir(home.path())
        .output()
        .expect("run xshi");
    (output, home)
}

#[test]
fn xshi_reports_non_utf8_command_without_panicking() {
    let home = private_home();
    let raw_command = std::ffi::OsString::from_vec(b"print \"\xff\"".to_vec());
    let output = Command::new(program::xshi())
        .arg("-c")
        .arg(raw_command)
        .env("HOME", home.path())
        .output()
        .expect("run xshi");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xshi: argument 2 is not valid UTF-8\n"
    );
}

#[test]
fn script_mode_is_refused_like_the_reference_shell() {
    let (output, _home) = xshi(&["script.sh"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("interactive-only"), "{stderr}");
    assert!(stderr.contains("usage: xshi"), "{stderr}");
    assert!(output.stdout.is_empty());
}

#[test]
fn version_and_help_need_no_terminal() {
    let (output, _home) = xshi(&["-V"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{}\n", xsh::version::version_line("xshi", env!("CARGO_PKG_VERSION")))
    );
    let (output, _home) = xshi(&["--version"]);
    assert!(output.status.success());

    for flag in ["-h", "--help"] {
        let (output, _home) = xshi(&[flag]);
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("usage: xshi"), "{stdout}");
        assert!(stdout.contains("--no-config"), "{stdout}");
    }
}

#[test]
fn missing_option_arguments_are_usage_errors() {
    for args in [&["-c"][..], &["--config"][..]] {
        let (output, _home) = xshi(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn command_mode_exit_builtin_sets_process_status() {
    let (output, _home) = xshi(&["-c", "exit 3"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[cfg(target_os = "linux")]
#[test]
fn deep_type_diagnostic_survives_a_small_process_main_stack() {
    let home = private_home();
    let source = format!(
        "let value = {}1{}; print $value",
        "[".repeat(120),
        "]".repeat(120)
    );
    let mut command = Command::new(program::xshi());
    command
        .args(["--no-config", "-c", &source])
        .env("HOME", home.path())
        .current_dir(home.path());
    // The submitted program stays below XSH's nesting limit but forces the
    // checker to render a deeply nested value type before reporting the error.
    unsafe {
        command.pre_exec(|| {
            let stack_limit = libc::rlimit {
                rlim_cur: 256 * 1024,
                rlim_max: 256 * 1024,
            };
            if libc::setrlimit(libc::RLIMIT_STACK, &stack_limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().expect("run xshi with a small main stack");

    assert_eq!(
        output.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("err[check.display-conversion]"),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn interactive_session_preserves_its_exit_status_on_the_worker() {
    let home = private_home();
    let mut child = Command::new(program::xshi())
        .args(["--no-config"])
        .env("HOME", home.path())
        .env("XSHI_ALLOW_NON_TTY_FOR_TESTS", "1")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run xshi session");
    child
        .stdin
        .take()
        .expect("session stdin")
        .write_all(b"exit\n")
        .expect("submit exit command");
    let output = child.wait_with_output().expect("wait for xshi session");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn explicit_config_replaces_the_default_and_warns_when_missing() {
    let home = private_home();
    std::fs::create_dir_all(home.path().join(".config/xshi")).unwrap();
    std::fs::write(
        home.path().join(".config/xshi/config.ish"),
        "alias probe echo from-default\n",
    )
    .unwrap();
    let custom = home.path().join("custom.ish");
    std::fs::write(&custom, "alias probe echo from-custom\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(program::xshi())
            .args(args)
            .env("HOME", home.path())
            .output()
            .expect("run xshi")
    };
    let default = run(&["-c", "probe"]);
    assert_eq!(String::from_utf8(default.stdout).unwrap(), "from-default\n");

    let explicit = run(&["--config", custom.to_str().unwrap(), "-c", "probe"]);
    assert_eq!(String::from_utf8(explicit.stdout).unwrap(), "from-custom\n");

    let none = run(&["--no-config", "-c", "probe"]);
    assert_eq!(none.status.code(), Some(127));

    let missing = run(&["--config", "/nonexistent/config.ish", "-c", "true"]);
    let stderr = String::from_utf8(missing.stderr).unwrap();
    assert!(stderr.contains("/nonexistent/config.ish"), "{stderr}");
    assert!(
        missing.status.success(),
        "a missing config is a warning, not fatal"
    );
}

#[test]
fn the_program_is_the_shell_only_under_the_names_of_the_shell() {
    let answers = |argv0: &str| {
        let output = Command::new(test_bin!("xsh")).arg0(argv0).arg("--version").output().expect("run xsh");
        assert!(output.status.success(), "{argv0:?}");
        String::from_utf8(output.stdout).expect("version text").split(' ').next().expect("program name").to_owned()
    };
    for argv0 in ["xshi", "-xshi", "/bin/xshi", "-/usr/bin/xshi", "./xshi", "sh", "-sh", "/bin/sh"] {
        assert_eq!(answers(argv0), "xshi", "{argv0:?}");
    }
    for argv0 in ["xsh", "-xsh", "/bin/xsh", "/opt/xshi/xsh", "xshi/", "", "-", "--xshi", "tool", "xshim", "bash", "xsh-release-0-x86_64-linux-musl"] {
        assert_eq!(answers(argv0), "xsh", "{argv0:?}");
    }
}

/// The kernel starts a script's interpreter under the interpreter's own path,
/// so neither the script's name nor a link to it chooses the shell.
#[test]
fn a_script_linked_under_a_name_of_the_shell_still_runs() {
    let scratch = tempfile::tempdir().expect("temporary directory");
    let interpreter = scratch.path().join("xsh");
    std::os::unix::fs::symlink(test_bin!("xsh"), &interpreter).unwrap();
    let script = scratch.path().join("hello");
    std::fs::write(&script, format!("#!{}\nprint \"ran\"\n", interpreter.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    for name in ["xshi", "sh"] {
        let link = scratch.path().join(name);
        std::os::unix::fs::symlink(&script, &link).unwrap();
        let output = Command::new(&link).output().expect("run the linked script");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n", "{name}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// The layout of a release: `PREFIX/bin/xshi`, a link to `xsh` beside it, and the core archive in `PREFIX/lib/xsh`, whose commands
/// have no extension.
#[test]
fn fdu_runs_from_an_unpacked_core_archive() {
    let prefix = tempfile::tempdir().expect("temporary prefix");
    let source = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/core"));
    let core = prefix.path().join("lib/xsh/core");
    std::fs::create_dir_all(core.join("lib")).unwrap();
    std::fs::create_dir_all(prefix.path().join("bin")).unwrap();
    std::fs::copy(source.join("fdu.xsh"), core.join("fdu")).unwrap();
    std::fs::write(core.join("xsht-config.ini"), "module_path = ..\n  .\n").unwrap();
    for module in std::fs::read_dir(source.join("lib")).unwrap() {
        let module = module.unwrap();
        std::fs::copy(module.path(), core.join("lib").join(module.file_name())).unwrap();
    }
    let installed = prefix.path().join("bin/xshi");
    std::fs::copy(test_bin!("xsh"), prefix.path().join("bin/xsh")).unwrap();
    std::os::unix::fs::symlink("xsh", &installed).unwrap();

    let home = private_home();
    std::fs::create_dir(home.path().join("folder")).unwrap();
    let output = output_of_fresh_executable(
        Command::new(&installed)
            .args(["--no-config", "-c", "fdu --summary ."])
            .env("HOME", home.path())
            .current_dir(home.path()),
    )
    .expect("run the installed xshi");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stdout.contains("folder"), "{stdout}{stderr}");
}

/// An `exFAT` disk image, which cannot hold the transfer journal.
#[cfg(target_os = "macos")]
struct ExfatVolume {
    scratch: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl ExfatVolume {
    fn attach() -> Self {
        let scratch = tempfile::tempdir().expect("temporary image directory");
        let volume = Self { scratch };
        let image = volume.scratch.path().join("volume.dmg");
        std::fs::create_dir(volume.path()).expect("create mount point");
        volume.hdiutil(&["create", "-quiet", "-size", "32m", "-fs", "ExFAT", "-volname", "xshi"], &image);
        let mount_point = volume.path();
        volume.hdiutil(
            &["attach", "-quiet", "-nobrowse", "-mountpoint", mount_point.to_str().unwrap()],
            &image,
        );
        volume
    }

    fn path(&self) -> std::path::PathBuf {
        self.scratch.path().join("volume")
    }

    fn hdiutil(&self, arguments: &[&str], target: &std::path::Path) {
        let status = Command::new("/usr/bin/hdiutil")
            .args(arguments)
            .arg(target)
            .status()
            .expect("run hdiutil");
        assert!(status.success(), "hdiutil {arguments:?} {}", target.display());
    }
}

#[cfg(target_os = "macos")]
impl Drop for ExfatVolume {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(self.path())
            .status();
    }
}

#[cfg(target_os = "macos")]
#[test]
fn copies_and_moves_reach_a_volume_that_cannot_hold_the_journal() {
    let volume = ExfatVolume::attach();
    let home = private_home();
    let here = |name: &str| home.path().join(name);
    let there = |name: &str| volume.path().join(name);
    let run = |answer: &str, command: String| {
        let mut child = Command::new(program::xshi())
            .args(["-c", &command])
            .env("HOME", home.path())
            .env("USER", "testuser")
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run xshi");
        let written = child.stdin.take().unwrap().write_all(answer.as_bytes());
        let output = child.wait_with_output().expect("wait for xshi");
        if let Err(error) = written {
            assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
        }
        (output.status.code(), String::from_utf8(output.stderr).unwrap())
    };
    let target = volume.path().display().to_string();

    std::fs::create_dir_all(here("tree/sub")).unwrap();
    std::fs::write(here("tree/leaf"), b"leaf").unwrap();
    std::fs::write(here("tree/sub/deep"), b"deep").unwrap();
    std::os::unix::fs::symlink("leaf", here("tree/link")).unwrap();

    let (status, stderr) = run("", format!("cp tree {target}/copy"));
    assert_eq!(status, Some(0), "{stderr}");
    assert!(stderr.contains("copying directly without journaled staging"), "{stderr}");
    assert_eq!(std::fs::read(there("copy/sub/deep")).unwrap(), b"deep");

    let (status, stderr) = run("n\n", format!("mv tree {target}/moved"));
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stderr.contains("Continue with a lossy move? [y/N]"), "{stderr}");
    assert!(here("tree/leaf").exists());
    assert!(!there("moved").exists());

    let (status, stderr) = run("y\n", format!("mv tree {target}/moved"));
    assert_eq!(status, Some(0), "{stderr}");
    assert!(!here("tree").exists());

    let (status, stderr) = run("", format!("mv {target}/moved {target}/renamed"));
    assert_eq!((status, stderr.as_str()), (Some(0), ""));

    let (status, stderr) = run("y\n", format!("mv {target}/renamed back"));
    assert_eq!(status, Some(0), "{stderr}");
    assert!(!there("renamed").exists());
    assert_eq!(std::fs::read(here("back/sub/deep")).unwrap(), b"deep");
    assert_eq!(std::fs::read_link(here("back/link")).unwrap().to_str(), Some("leaf"));

    std::fs::write(there("old"), b"old").unwrap();
    std::fs::write(there("new"), b"new").unwrap();
    let (status, stderr) = run("y\n", format!("mv --replace {target}/new {target}/old"));
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(std::fs::read(there("old")).unwrap(), b"new");
    assert!(!there("new").exists());
}

/// Every command of a list writes to the same streams, so the output has the
/// order of the commands, whether the shell or a program wrote it.
#[test]
fn a_list_writes_in_the_order_of_its_commands() {
    let (output, _home) = xshi(&[
        "--no-config",
        "-c",
        "echo one; /bin/sh -c 'echo two'; echo three && /bin/sh -c 'echo four; exit 3' || printf '%s\\n' five; X=$(echo in; /bin/echo side); echo \"$X\"",
    ]);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "one\ntwo\nthree\nfour\nfive\nin\nside\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(0));
}

/// The kernel tells only the leader of a session that its terminal is gone. Below
/// a leader that lives on, the shell finds out when it reads.
#[test]
fn xshi_ends_when_its_terminal_goes() {
    use std::os::fd::{FromRawFd as _, OwnedFd};

    for typed in ["echo half a line", "\x12half a search", "sleep 1\r"] {
        let home = private_home();
        let (mut master, mut slave) = (-1, -1);
        let size = libc::winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: openpty writes both descriptors before it succeeds and only reads the size.
        let opened = unsafe {
            libc::openpty(&raw mut master, &raw mut slave, std::ptr::null_mut(), std::ptr::null_mut(), (&raw const size).cast_mut())
        };
        assert_eq!(opened, 0, "openpty failed");
        // SAFETY: openpty returned these descriptors and nothing else owns them.
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        let end = |fd: &OwnedFd| Stdio::from(fd.try_clone().expect("clone the terminal"));
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "trap '' HUP; \"$1\"; echo $? > ended", "sh"])
            .arg(program::xshi())
            .env_clear()
            .env("HOME", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("TERM", "xterm-256color")
            .env("XSHI_PROFILE_PATH", "/dev/null")
            .current_dir(home.path())
            .stdin(end(&slave))
            .stdout(end(&slave))
            .stderr(end(&slave));
        // SAFETY: the child only makes system calls before it execs.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        // SAFETY: the descriptor is open, and the child must not hold this end of the terminal.
        assert_eq!(unsafe { libc::ioctl(std::os::fd::AsRawFd::as_raw_fd(&master), libc::FIOCLEX) }, 0);
        let mut child = command.spawn().expect("run xshi in a terminal");
        drop((command, slave));
        let mut terminal = std::fs::File::from(master);
        let mut shown = Vec::new();
        let mut read_until = |terminal: &mut std::fs::File, needle: &str| {
            let mut bytes = [0; 4096];
            while !String::from_utf8_lossy(&shown).contains(needle) {
                let count = std::io::Read::read(terminal, &mut bytes).expect("read the terminal");
                assert!(count > 0, "the terminal closed early");
                shown.extend_from_slice(&bytes[..count]);
            }
        };
        read_until(&mut terminal, "$ ");
        terminal.write_all(typed.as_bytes()).expect("type");
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(terminal);
        let started = std::time::Instant::now();
        let ended = loop {
            if child.try_wait().expect("wait").is_some() {
                break true;
            }
            if started.elapsed() > std::time::Duration::from_secs(10) {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        if !ended {
            // SAFETY: the child leads a session of its own, which holds the shell.
            unsafe { libc::kill(-libc::pid_t::try_from(child.id()).expect("pid"), libc::SIGKILL) };
            let _ = child.wait();
        }
        assert!(ended, "{typed:?}: the shell goes on without a terminal");
        assert_eq!(std::fs::read_to_string(home.path().join("ended")).expect("status").trim(), "0", "{typed:?}");
    }
}
