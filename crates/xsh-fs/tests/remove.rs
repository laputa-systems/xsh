use std::fs;
use std::num::NonZeroUsize;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use xsh_fs::remove::{Access, empty_directory, remove_tree};
use xsh_fs::stale::{Requirements, is_stale};

fn files(directory: &Path, count: usize) {
    fs::create_dir_all(directory).unwrap();
    for file in 0..count {
        fs::write(directory.join(format!("file-{file:05}{}", "n".repeat(file % 120))), b"x").unwrap();
    }
}

fn is_empty(directory: &Path) -> bool {
    fs::read_dir(directory).unwrap().next().is_none()
}

#[test]
fn trees_of_every_shape_are_removed() {
    let temp = tempfile::tempdir().unwrap();
    let tree = temp.path().join("tree");
    for round in 0..8 {
        files(&tree, 3 * round);
        files(&tree.join("flat"), 130 * round);
        for outer in 0..15 {
            for inner in 0..round {
                files(&tree.join(format!("outer-{outer}/inner-{inner}")), (outer * inner) % 11);
            }
        }
        remove_tree(&tree).unwrap();
        assert!(is_empty(temp.path()));
    }
}

#[test]
fn large_directories_that_also_hold_directories_are_removed() {
    let temp = tempfile::tempdir().unwrap();
    let tree = temp.path().join("tree");
    for outer in 0..4 {
        files(&tree.join(format!("{outer}")), 1500);
        for inner in 0..40 {
            files(&tree.join(format!("{outer}/{inner}")), 20);
        }
    }
    remove_tree(&tree).unwrap();
    assert!(is_empty(temp.path()));
}

#[test]
fn depth_is_limited_by_neither_path_length_nor_descriptors() {
    use rustix::fs::{Mode, OFlags, mkdirat, openat};
    let temp = tempfile::tempdir().unwrap();
    let tree = temp.path().join("tree");
    fs::create_dir(&tree).unwrap();
    for branch in ["left", "right"] {
        files(&tree.join(branch), 300);
        let mut directory = fs::File::open(tree.join(branch)).unwrap().into();
        for level in 0..400 {
            let name = format!("level-{level}");
            mkdirat(&directory, &name, Mode::RWXU).unwrap();
            directory = openat(&directory, &name, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty()).unwrap();
        }
    }
    remove_tree(&tree).unwrap();
    assert!(is_empty(temp.path()));
}

#[test]
fn concurrent_walks_of_deep_trees_share_the_default_descriptor_limit() {
    const ROOT: &str = "XSH_FS_CONCURRENT_WALKS";
    let Some(root) = std::env::var_os(ROOT) else {
        let temp = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "concurrent_walks_of_deep_trees_share_the_default_descriptor_limit"])
            .env(ROOT, temp.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(is_empty(temp.path()));
        return;
    };
    let root = Path::new(&root);
    for tree in 0..4 {
        for branch in 0..8 {
            let mut directory = root.join(format!("{tree}/{branch}"));
            for level in 0..50 {
                directory.push(format!("{level}"));
                files(&directory, 7);
            }
        }
    }
    let limit = rustix::process::Rlimit { current: Some(256), maximum: Some(256) };
    rustix::process::setrlimit(rustix::process::Resource::Nofile, limit).unwrap();
    let owner = rustix::process::geteuid().as_raw();
    let requirements = Requirements { owner, before: i64::MAX };
    let together = |work: &(dyn Fn(&Path) + Sync)| {
        std::thread::scope(|scope| {
            for tree in 0..4 {
                scope.spawn(move || work(&root.join(format!("{tree}"))));
            }
        });
    };
    together(&|tree| assert!(is_stale(tree, requirements, NonZeroUsize::new(4).unwrap(), || false, |_| false).unwrap()));
    together(&|tree| remove_tree(tree).unwrap());
}

#[test]
fn the_report_of_the_descriptor_child_stays_out_of_this_harness() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "concurrent_walks_of_deep_trees_share_the_default_descriptor_limit"])
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}");
    assert_eq!(report.matches("running 1 test").count(), 1, "{report}");
}

#[test]
fn links_are_removed_and_their_targets_kept() {
    let temp = tempfile::tempdir().unwrap();
    let outside = temp.path().join("outside");
    files(&outside, 3);
    let tree = temp.path().join("tree");
    files(&tree, 2);
    symlink(&outside, tree.join("link")).unwrap();
    symlink("missing", tree.join("dangling")).unwrap();
    fs::hard_link(outside.join("file-00000"), tree.join("hard")).unwrap();
    remove_tree(&tree).unwrap();
    assert!(!tree.exists());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 3);

    symlink(&outside, &tree).unwrap();
    assert!(remove_tree(&tree).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 3);
}

#[test]
fn an_inaccessible_directory_stops_the_removal_unless_access_is_granted() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let locked = temp.path().join("tree/locked");
    let read_only = temp.path().join("tree/read-only");
    files(&locked.join("below"), 3);
    files(&read_only, 3);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(&read_only, fs::Permissions::from_mode(0o500)).unwrap();
    let error = remove_tree(&temp.path().join("tree")).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(locked.exists());

    let top = fs::File::open(temp.path()).unwrap();
    empty_directory(top.into(), Access::GrantOwner).unwrap();
    assert!(is_empty(temp.path()));
}

#[test]
fn a_missing_tree_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let error = remove_tree(&temp.path().join("missing")).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}
