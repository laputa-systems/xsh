use std::fs::{self, File, FileTimes};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};
use xsh_fs::scan::newest_mtime_in_subtree;

const OLD: i64 = 1_000_000_000;
const RECENT: i64 = 1_700_000_000;

fn set_mtime(path: &Path, seconds: i64) {
    let time = UNIX_EPOCH + Duration::from_secs(seconds.unsigned_abs());
    File::open(path).unwrap().set_times(FileTimes::new().set_modified(time)).unwrap();
}

#[test]
fn the_newest_file_deep_in_the_tree_counts_and_the_parent_does_not() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("root");
    let deep = root.join("a/b/c");
    fs::create_dir_all(&deep).unwrap();
    let recent = deep.join("recent");
    fs::write(&recent, b"").unwrap();
    for directory in [&deep, &root.join("a/b"), &root.join("a"), &root] {
        set_mtime(directory, OLD);
    }
    set_mtime(&recent, OLD);
    assert_eq!(newest_mtime_in_subtree(&root, 100).unwrap(), (OLD, 4));
    set_mtime(&recent, RECENT);
    assert_eq!(newest_mtime_in_subtree(&root, 100).unwrap(), (RECENT, 4));
}

#[test]
fn the_budget_bounds_the_entries_examined() {
    let root = tempfile::tempdir().unwrap();
    for index in 0..64 {
        fs::create_dir(root.path().join(format!("d{index}"))).unwrap();
        fs::write(root.path().join(format!("d{index}/f")), b"").unwrap();
    }
    assert_eq!(newest_mtime_in_subtree(root.path(), 8).unwrap().1, 8);
    assert_eq!(newest_mtime_in_subtree(root.path(), 100).unwrap().1, 100);
    assert_eq!(newest_mtime_in_subtree(root.path(), 1000).unwrap().1, 128);
}
