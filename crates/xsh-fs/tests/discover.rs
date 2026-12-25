use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use xsh_fs::discover::{Candidate, Options, Summary, Verdict, discover};

fn run(root: &Path, workers: usize, judge: impl Fn(&Candidate<'_>) -> Verdict + Sync) -> (Vec<PathBuf>, Summary) {
    let found = Mutex::new(Vec::new());
    let options = Options { workers: NonZeroUsize::new(workers).unwrap(), one_file_system: true };
    let summary = discover(root, options, || false, judge, |entry| {
        found.lock().unwrap().push(entry.path);
    })
    .unwrap();
    let mut found = found.into_inner().unwrap();
    found.sort_unstable();
    (found, summary)
}

#[test]
fn every_entry_is_judged_once_whatever_the_worker_count() {
    let temp = tempfile::tempdir().unwrap();
    let mut expected = BTreeSet::new();
    for outer in 0..40 {
        for inner in 0..5 {
            let directory = PathBuf::from(format!("outer-{outer}/inner-{inner}"));
            fs::create_dir_all(temp.path().join(&directory)).unwrap();
            for file in 0..7 {
                let path = directory.join(format!("file-{file}"));
                fs::write(temp.path().join(&path), b"").unwrap();
                expected.insert(path);
            }
        }
    }
    let wide = temp.path().join("wide");
    fs::create_dir(&wide).unwrap();
    for file in 0..4000 {
        let name = format!("{file:05}{}", "n".repeat(file % 200));
        fs::write(wide.join(&name), b"").unwrap();
        expected.insert(Path::new("wide").join(name));
    }
    for workers in [1, 2, 8] {
        let (found, summary) = run(temp.path(), workers, |candidate| {
            if candidate.kind.is_file() { Verdict::Report } else { Verdict::Enter }
        });
        assert_eq!(found, expected.iter().cloned().collect::<Vec<_>>());
        assert_eq!(summary.directories, 1 + 40 + 200 + 1);
        assert_eq!(summary.entries, expected.len() + 40 + 200 + 1);
        assert!(summary.unread.is_empty());
    }
}

#[test]
fn a_reported_or_skipped_directory_is_not_entered() {
    let temp = tempfile::tempdir().unwrap();
    for directory in ["target/target", "skipped/target", "project/target/debug", "project/skipped"] {
        fs::create_dir_all(temp.path().join(directory)).unwrap();
    }
    let (found, summary) = run(temp.path(), 2, |candidate| match candidate.name {
        b"target" => Verdict::Report,
        b"skipped" if candidate.is_top_level() => Verdict::Skip,
        _ => Verdict::Enter,
    });
    assert_eq!(found, [PathBuf::from("project/target"), PathBuf::from("target")]);
    assert_eq!(summary.directories, 3);
}

#[cfg(target_os = "linux")]
#[test]
fn names_that_are_not_utf8_keep_their_bytes() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let temp = tempfile::tempdir().unwrap();
    let path = Path::new(OsStr::from_bytes(b"dir-\xff")).join(OsStr::from_bytes(b"\xfe\nfile"));
    fs::create_dir(temp.path().join(path.parent().unwrap())).unwrap();
    fs::write(temp.path().join(&path), b"").unwrap();
    let (found, _) = run(temp.path(), 2, |candidate| {
        if candidate.name == b"\xfe\nfile" { Verdict::Report } else { Verdict::Enter }
    });
    assert_eq!(found, [path]);
}

#[test]
fn symbolic_links_are_reported_but_never_followed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root");
    fs::create_dir_all(root.join("real")).unwrap();
    fs::write(root.join("real/file"), b"").unwrap();
    symlink("real", root.join("link")).unwrap();
    symlink("..", root.join("real/up")).unwrap();
    let (found, _) = run(&root, 2, |candidate| {
        if candidate.kind.is_symlink() || candidate.kind.is_file() { Verdict::Report } else { Verdict::Enter }
    });
    assert_eq!(found, ["link", "real/file", "real/up"].map(PathBuf::from));
    symlink(&root, temp.path().join("to-root")).unwrap();
    assert_eq!(run(&temp.path().join("to-root"), 2, |_| Verdict::Enter).1.directories, 2);
}

#[test]
fn a_deep_and_wide_tree_needs_few_descriptors() {
    const CHILD: &str = "XSH_FS_FEW_DESCRIPTORS";
    let Some(root) = std::env::var_os(CHILD) else {
        let temp = tempfile::tempdir().unwrap();
        for chain in 0..6 {
            let mut path = temp.path().join(format!("chain-{chain}"));
            for depth in 0..80 {
                path.push(format!("{depth}"));
                fs::create_dir_all(path.join("sibling/inner")).unwrap();
            }
            fs::write(path.join("sibling/inner/wanted"), b"").unwrap();
        }
        let test = std::env::current_exe().unwrap();
        let output = std::process::Command::new(test)
            .args(["--exact", "a_deep_and_wide_tree_needs_few_descriptors"])
            .env(CHILD, temp.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        return;
    };
    let limit = rustix::process::Rlimit { current: Some(192), maximum: Some(192) };
    rustix::process::setrlimit(rustix::process::Resource::Nofile, limit).unwrap();
    let (found, summary) = run(Path::new(&root), 4, |candidate| {
        if candidate.name == b"wanted" { Verdict::Report } else { Verdict::Enter }
    });
    assert_eq!(found.len(), 6);
    assert_eq!(summary.directories, 1 + 6 + 6 * 80 * 3);
    assert!(summary.unread.is_empty());
}

#[test]
fn the_report_of_the_descriptor_child_stays_out_of_this_harness() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_deep_and_wide_tree_needs_few_descriptors"])
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}");
    assert_eq!(report.matches("running 1 test").count(), 1, "{report}");
}

#[test]
fn an_unreadable_directory_is_listed_and_the_rest_is_searched() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let locked = temp.path().join("outer/locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(temp.path().join("outer/seen"), b"").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let (found, summary) = run(temp.path(), 2, |candidate| {
        if candidate.name == b"seen" { Verdict::Report } else { Verdict::Enter }
    });
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(found, [PathBuf::from("outer/seen")]);
    assert_eq!(summary.unread.len(), 1);
    assert_eq!(summary.unread[0].path, Path::new("outer/locked"));
    assert_eq!(summary.unread[0].error.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn a_panic_in_one_worker_ends_the_search() {
    let temp = tempfile::tempdir().unwrap();
    for directory in 0..50 {
        fs::create_dir_all(temp.path().join(format!("{directory}/inner"))).unwrap();
    }
    let (finished, outcome) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let panicked = AtomicBool::new(false);
        let search = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(temp.path(), 4, |candidate| {
                assert!(candidate.is_top_level() || panicked.swap(true, Ordering::Relaxed), "one worker fails");
                Verdict::Enter
            })
        }));
        finished.send(search.is_err()).unwrap();
    });
    assert!(outcome.recv_timeout(std::time::Duration::from_secs(60)).expect("the search ended"));
}

#[test]
fn a_missing_root_fails_and_a_cancelled_search_is_interrupted() {
    let temp = tempfile::tempdir().unwrap();
    for directory in 0..50 {
        fs::create_dir_all(temp.path().join(format!("{directory}/inner"))).unwrap();
    }
    let options = Options { workers: NonZeroUsize::new(2).unwrap(), one_file_system: true };
    let missing = discover(&temp.path().join("missing"), options, || false, |_| Verdict::Enter, |_| {});
    assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
    let cancelled = AtomicBool::new(false);
    let judged = discover(temp.path(), options, || cancelled.load(Ordering::Relaxed), |_| {
        cancelled.store(true, Ordering::Relaxed);
        Verdict::Enter
    }, |_| {});
    assert_eq!(judged.unwrap_err().kind(), io::ErrorKind::Interrupted);
}
