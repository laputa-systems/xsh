use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use xsh_root::transfer::{
    Action, Boundary, Cancellation, Progress, PublishRequest, Session, observe_entry, publish_tree,
};

use super::support::{Fixture, open_directory, wait_ready};

const FILES: u32 = 64;
const BYTES_PER_FILE: usize = 512 * 1024;
const MARKER_NAME: &str = ".owned-copy-marker";
const MARKER_CONTENT: &[u8] = b"xsh-fs-private-stage-fixture-v1\0";

fn payload(index: u32) -> Vec<u8> {
    let mut bytes = vec![0; BYTES_PER_FILE];
    let seed = index.to_le_bytes();
    for (offset, byte) in bytes.iter_mut().enumerate() {
        *byte = seed[offset % seed.len()] ^ (offset as u8).wrapping_mul(31);
    }
    bytes
}

fn build_source(root: &Path) {
    let source = root.join("source");
    fs::create_dir(&source).expect("create source");
    fs::write(source.join(MARKER_NAME), MARKER_CONTENT).expect("write marker");
    for index in 0..FILES {
        fs::write(source.join(format!("payload-{index:03}")), payload(index))
            .expect("write payload");
    }
}

fn read_named(parent: &Path, name: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    File::open(parent.join(name))
        .expect("open fixture entry")
        .read_to_end(&mut bytes)
        .expect("read fixture entry");
    bytes
}

fn source_names() -> Vec<String> {
    std::iter::once(MARKER_NAME.to_owned())
        .chain((0..FILES).map(|index| format!("payload-{index:03}")))
        .collect()
}

fn source_bytes(name: &str) -> Vec<u8> {
    if name == MARKER_NAME {
        return MARKER_CONTENT.to_vec();
    }
    let index = name
        .strip_prefix("payload-")
        .and_then(|index| index.parse().ok())
        .unwrap_or_else(|| panic!("unexpected source name {name:?}"));
    payload(index)
}

fn assert_source_retained(root: &Path) {
    let source = root.join("source");
    for name in source_names() {
        assert_eq!(read_named(&source, &name), source_bytes(&name), "source {name} was not retained");
    }
}

fn assert_final_absent_or_complete(root: &Path) {
    let destination = root.join("destination");
    match fs::symlink_metadata(&destination) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => panic!("final destination metadata: {error}"),
        Ok(metadata) => assert!(metadata.file_type().is_dir(), "final destination is not a directory"),
    }
    let mut names = fs::read_dir(&destination)
        .expect("read final destination")
        .map(|entry| entry.expect("final destination entry").file_name().into_string().expect("final name"))
        .collect::<Vec<_>>();
    names.sort();
    let mut expected = source_names();
    expected.sort();
    assert_eq!(names, expected, "final destination is missing entries");
    for name in expected {
        let bytes = fs::read(destination.join(&name)).expect("read final destination entry");
        assert!(bytes == source_bytes(&name), "final destination {name} is partial: {} bytes", bytes.len());
    }
}

fn staged_entry(root: &Path) -> Option<PathBuf> {
    fs::read_dir(root)
        .expect("read fixture root")
        .map(|entry| entry.expect("fixture root entry"))
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".fdu-quarantine-v2-"))
        .map(|entry| entry.path().join("0.entry"))
        .find(|stage| fs::symlink_metadata(stage).is_ok())
}

fn staged_snapshot(stage: &Path) -> Vec<(String, Vec<u8>)> {
    let euid = rustix::process::geteuid().as_raw();
    let mut staged = fs::read_dir(stage)
        .expect("read staged entries")
        .map(|entry| {
            let entry = entry.expect("staged entry");
            let metadata = fs::symlink_metadata(entry.path()).expect("staged entry metadata");
            let name = entry.file_name().into_string().expect("staged name");
            assert!(metadata.file_type().is_file(), "unexpected staged object: {name:?}");
            assert_eq!(metadata.uid(), euid, "staged {name} owner");
            let bytes = fs::read(entry.path()).expect("read staged entry");
            assert!(
                source_bytes(&name).starts_with(&bytes),
                "staged {name} is not a prefix of its source: {} bytes",
                bytes.len()
            );
            (name, bytes)
        })
        .collect::<Vec<_>>();
    staged.sort();
    staged
}

fn in_flight(staged: &[(String, Vec<u8>)]) -> bool {
    staged.len() < source_names().len()
        || staged.iter().any(|(name, bytes)| bytes.len() < source_bytes(name).len())
}

fn start_child(root: &Path) -> Child {
    Command::new(std::env::current_exe().expect("current test binary"))
        .args([
            "--exact",
            "interruption::child_copy_for_sigkill",
            "--nocapture",
        ])
        .env("XSH_FS_KILL_FIXTURE", root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn copy child")
}

enum Frozen {
    Stopped,
    Exited(libc::c_int),
}

fn wait_untraced(pid: libc::pid_t) -> libc::c_int {
    let mut status = 0;
    loop {
        if unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED) } == pid {
            return status;
        }
        let error = std::io::Error::last_os_error();
        assert_eq!(error.kind(), std::io::ErrorKind::Interrupted, "wait for copy child: {error}");
    }
}

fn freeze(pid: libc::pid_t) -> Frozen {
    assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0, "stop copy child");
    let status = wait_untraced(pid);
    if libc::WIFSTOPPED(status) {
        Frozen::Stopped
    } else {
        Frozen::Exited(status)
    }
}

fn kill_frozen(pid: libc::pid_t) {
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0, "kill copy child");
    let status = wait_untraced(pid);
    assert!(
        libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL,
        "copy child status {status:#x}"
    );
}

enum Attempt {
    Killed,
    Completed,
}

fn kill_first_inflight_state(root: &Path, slice: Duration) -> Attempt {
    let child = start_child(root);
    let pid = libc::pid_t::try_from(child.id()).expect("copy child pid");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match freeze(pid) {
            Frozen::Exited(status) => {
                assert!(
                    libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
                    "copy child status {status:#x}"
                );
                assert_final_absent_or_complete(root);
                assert!(root.join("destination").exists(), "completed copy published nothing");
                return Attempt::Completed;
            }
            Frozen::Stopped => {}
        }
        assert_final_absent_or_complete(root);
        if let Some(stage) = staged_entry(root) {
            let staged = staged_snapshot(&stage);
            if in_flight(&staged) {
                let metadata = fs::symlink_metadata(&stage).expect("staged metadata");
                assert!(metadata.file_type().is_dir());
                assert_eq!(metadata.uid(), rustix::process::geteuid().as_raw());
                assert_eq!(metadata.mode() & 0o777, 0o700);
                kill_frozen(pid);
                assert_eq!(staged_snapshot(&stage), staged, "staged state changed after SIGKILL");
                assert_source_retained(root);
                assert_final_absent_or_complete(root);
                return Attempt::Killed;
            }
        }
        if Instant::now() >= deadline {
            kill_frozen(pid);
            panic!("copy child made no observable progress within 60 seconds");
        }
        assert_eq!(unsafe { libc::kill(pid, libc::SIGCONT) }, 0, "continue copy child");
        std::thread::sleep(slice);
    }
}

#[test]
fn killing_an_inflight_copy_never_exposes_a_partial_final_file() {
    let mut slice = Duration::from_millis(2);
    for _ in 0..8 {
        let fixture = Fixture::new();
        build_source(fixture.root());
        match kill_first_inflight_state(fixture.root(), slice) {
            Attempt::Killed => return,
            Attempt::Completed => slice /= 4,
        }
    }
    panic!("every copy completed between two frozen observations");
}

fn tree_contains(root: &Path, needle: &[u8]) -> bool {
    let Ok(entries) = fs::read_dir(root) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_dir() {
            if tree_contains(&path, needle) {
                return true;
            }
        } else if metadata.file_type().is_file()
            && fs::read(&path).is_ok_and(|bytes| bytes == needle)
        {
            return true;
        }
    }
    false
}

#[test]
fn killing_publication_at_each_journal_step_leaves_a_complete_destination() {
    let old = vec![b'o'; 64 * 1024];
    let new = (0..64 * 1024)
        .map(|index| ((index * 37 + 11) % 251) as u8)
        .collect::<Vec<_>>();
    let cases = [
        (Boundary::SessionStarted, false),
        (Boundary::StageRegistered, false),
        (Boundary::TransferComplete, false),
        (Boundary::BeforePublish, false),
        (Boundary::IntentPublished, false),
        (Boundary::Published, true),
        (Boundary::BeforeCapture, true),
        (Boundary::Captured, true),
        (Boundary::CaptureParentSynced, true),
        (Boundary::CaptureDirectorySynced, true),
        (Boundary::BeforeUnlink, true),
        (Boundary::Unlinked, true),
        (Boundary::RemovalDirectorySynced, true),
        (Boundary::BeforeParentSync, true),
        (Boundary::ParentSynced, true),
        (Boundary::IntentRemoved, true),
        (Boundary::IntentRemovalSynced, true),
        (Boundary::StageCleared, true),
        (Boundary::Finished, true),
    ];
    for (boundary, new_visible) in cases {
        let fixture = Fixture::new();
        let root = fixture.root();
        fs::write(root.join("source"), &new).expect("write source file");
        fs::write(root.join("destination"), &old).expect("write destination file");
        let mut child = Command::new(std::env::current_exe().expect("current test binary"))
            .args([
                "--exact",
                "interruption::child_replace_at_boundary",
                "--nocapture",
            ])
            .env("XSH_PUBLICATION_CRASH_ROOT", root)
            .env("XSH_PUBLICATION_CRASH_BOUNDARY", format!("{boundary:?}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn publication child");
        wait_ready(&mut child, boundary);
        child.kill().expect("kill publication child");
        assert!(!child.wait().expect("reap publication child").success());

        let root_file = File::open(root).expect("open publication root");
        let _ = Session::check_recovery(root_file.as_fd());

        let destination = fs::read(root.join("destination")).expect("read destination");
        if new_visible {
            assert_eq!(destination, new, "{boundary:?}");
        } else {
            assert_eq!(destination, old, "{boundary:?}");
        }
        assert_eq!(fs::read(root.join("source")).expect("read source"), new);

        let prior_removed = matches!(
            boundary,
            Boundary::Unlinked
                | Boundary::RemovalDirectorySynced
                | Boundary::BeforeParentSync
                | Boundary::ParentSynced
                | Boundary::IntentRemoved
                | Boundary::IntentRemovalSynced
                | Boundary::StageCleared
                | Boundary::Finished
        );
        if !prior_removed {
            assert!(
                destination == old.as_slice() || tree_contains(root, &old),
                "the prior destination was lost at {boundary:?}"
            );
        }
    }
}

#[test]
fn child_replace_at_boundary() {
    let Some(root) = std::env::var_os("XSH_PUBLICATION_CRASH_ROOT") else {
        return;
    };
    let boundary = std::env::var("XSH_PUBLICATION_CRASH_BOUNDARY").expect("crash boundary");
    let root = PathBuf::from(root);
    let parent = open_directory(&root).expect("open publication root");
    let expected_source = observe_entry(parent.as_fd(), OsStr::new("source")).expect("observe source");
    let expected_destination =
        observe_entry(parent.as_fd(), OsStr::new("destination")).expect("observe destination");
    let cancellation = Cancellation::default();
    let mut progress = Progress::default();
    publish_tree(
        PublishRequest {
            source_parent: parent.as_fd(),
            source_name: OsStr::new("source"),
            destination_parent: parent.as_fd(),
            destination_name: OsStr::new("destination"),
            expected_source,
            expected_destination: Some(expected_destination),
            action: Action::Replace,
            engine: xsh_root::transfer::EngineOptions::default(),
            cancellation: &cancellation,
            progress: &mut progress,
            live: None,
        },
        |point| {
            if format!("{point:?}") == boundary {
                println!("ready");
                std::io::stdout().flush().expect("flush readiness");
                loop {
                    std::thread::park();
                }
            }
            Ok(())
        },
    )
    .expect("publication completed unexpectedly");
    panic!("crash boundary was not reached");
}

#[test]
fn child_copy_for_sigkill() {
    let Some(root) = std::env::var_os("XSH_FS_KILL_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let source = open_directory(&root).expect("open fixture root");
    let destination = open_directory(&root).expect("open fixture root");
    let expected = observe_entry(source.as_fd(), OsStr::new("source")).expect("observe source");
    let cancellation = Cancellation::default();
    let mut progress = Progress::default();
    publish_tree(
        PublishRequest {
            source_parent: source.as_fd(),
            source_name: OsStr::new("source"),
            destination_parent: destination.as_fd(),
            destination_name: OsStr::new("destination"),
            expected_source: expected,
            expected_destination: None,
            action: Action::Transfer,
            engine: xsh_root::transfer::EngineOptions::default(),
            cancellation: &cancellation,
            progress: &mut progress,
            live: None,
        },
        |_| Ok(()),
    )
    .expect("publish child copy");
}
