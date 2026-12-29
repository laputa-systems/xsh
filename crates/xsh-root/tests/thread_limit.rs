#![cfg(target_os = "linux")]

use std::fs;
use std::os::fd::AsFd;
use std::process::Command;

use rustix::process::{Resource, Rlimit, geteuid, setrlimit};
use xsh_root::transfer::{
    Action, Cancellation, EngineOptions, Progress, PublishRequest, SyncOperands, SyncOptions,
    SyncRequest, observe_entry, publish_tree, sync_tree,
};

const CHILD: &str = "XSH_TRANSFER_WITHOUT_THREADS";

#[test]
fn a_transfer_without_worker_threads_fails_and_leaves_no_destination() {
    if geteuid().is_root() {
        return;
    }
    if std::env::var_os(CHILD).is_none() {
        let child = Command::new(std::env::current_exe().unwrap()).env(CHILD, "1").output().unwrap();
        assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stdout));
        return;
    }
    let base = tempfile::tempdir().unwrap();
    fs::create_dir(base.path().join("source")).unwrap();
    fs::create_dir(base.path().join("synced")).unwrap();
    fs::write(base.path().join("source/file"), "data").unwrap();
    let parent = fs::File::open(base.path()).unwrap();
    setrlimit(Resource::Nproc, Rlimit { current: Some(1), maximum: Some(1) }).unwrap();

    let refused = publish_tree(
        PublishRequest {
            source_parent: parent.as_fd(),
            source_name: "source".as_ref(),
            destination_parent: parent.as_fd(),
            destination_name: "copied".as_ref(),
            expected_source: observe_entry(parent.as_fd(), "source".as_ref()).unwrap(),
            expected_destination: None,
            action: Action::Transfer,
            engine: EngineOptions::default(),
            cancellation: &Cancellation::default(),
            progress: &mut Progress::default(),
            live: None,
        },
        |_| Ok(()),
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("could not start a transfer worker"), "{refused}");

    let refused = sync_tree(SyncRequest {
        cwd: parent.as_fd(),
        operands: SyncOperands::Contents { source: "source".into(), directory: "synced".into() },
        options: SyncOptions::default(),
        cancellation: &Cancellation::default(),
    })
    .unwrap_err()
    .to_string();
    assert!(refused.contains("could not start a transfer worker"), "{refused}");

    let mut names: Vec<_> =
        fs::read_dir(base.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["source", "synced"]);
    assert_eq!(fs::read_dir(base.path().join("synced")).unwrap().count(), 0);
}
