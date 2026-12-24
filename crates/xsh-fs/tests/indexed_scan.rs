use rustc_hash::FxHashMap;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use xsh_fs::scan::{ScanExclusions, ScannedTree, open_root, open_root_no_follow, scan_tree, start_indexed_scan};
use xsh_fs::tree::{DirectoryToken, EntryType, NodeId, NodeState, ScanEvent, Tree};

type Facts = (EntryType, u64, u64, u64, i64);

fn scan(root: &Path, exclude: &[&str]) -> ScannedTree {
    let exclusions = ScanExclusions::from_paths(exclude.iter().map(PathBuf::from)).unwrap();
    scan_tree(open_root_no_follow(root).unwrap(), exclusions, || false).unwrap()
}

fn indexed(tree: &Tree) -> BTreeMap<PathBuf, (NodeId, Facts)> {
    let mut found = BTreeMap::new();
    let mut pending = vec![(tree.root(), PathBuf::new())];
    while let Some((parent, path)) = pending.pop() {
        for id in tree.children(parent) {
            let record = tree.record(id).unwrap();
            let path = path.join(OsStr::from_bytes(tree.name(id).unwrap()));
            let directory = record.entry_type == EntryType::Directory;
            let facts = (
                record.entry_type,
                record.inode,
                if directory { 0 } else { record.apparent_bytes },
                if directory { 0 } else { record.allocated_bytes },
                record.modified_time().unix_seconds().unwrap(),
            );
            pending.push((id, path.clone()));
            assert!(found.insert(path, (id, facts)).is_none());
        }
    }
    found
}

fn listed(root: &Path) -> BTreeMap<PathBuf, Facts> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let (entry_type, sizes) = if metadata.is_dir() {
                pending.push(path.clone());
                (EntryType::Directory, (0, 0))
            } else {
                let entry_type = if metadata.is_file() {
                    EntryType::RegularFile
                } else if metadata.is_symlink() {
                    EntryType::Symlink
                } else {
                    EntryType::Other
                };
                (entry_type, (metadata.len(), metadata.blocks() * 512))
            };
            let facts = (entry_type, metadata.ino(), sizes.0, sizes.1, metadata.mtime());
            found.insert(path.strip_prefix(root).unwrap().to_path_buf(), facts);
        }
    }
    found
}

fn fixture(root: &Path) {
    for outer in 0..24 {
        for inner in 0..6 {
            let directory = root.join(format!("outer-{outer}/inner-{inner}"));
            fs::create_dir_all(&directory).unwrap();
            for file in 0..9 {
                fs::write(directory.join(format!("file-{file}")), vec![b'x'; file * 700]).unwrap();
            }
        }
    }
    let wide = root.join("wide");
    fs::create_dir(&wide).unwrap();
    for file in 0..3000 {
        fs::write(wide.join(format!("{file:05}-{}", "n".repeat(file % 90))), b"").unwrap();
    }
    fs::hard_link(root.join("outer-0/inner-0/file-8"), root.join("linked")).unwrap();
    symlink("outer-1", root.join("to-directory")).unwrap();
    symlink("missing", root.join("dangling")).unwrap();
    rustix::fs::mknodat(rustix::fs::CWD, root.join("pipe"), rustix::fs::FileType::Fifo, 0o600.into(), 0).unwrap();
}

#[test]
fn the_index_matches_a_plain_walk() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    let scanned = scan(temp.path(), &[]);
    assert!(scanned.failures.is_empty(), "{:?}", scanned.failures);
    let found = indexed(&scanned.tree);
    let expected = listed(temp.path());
    assert_eq!(found.iter().map(|(path, (_, facts))| (path.clone(), *facts)).collect::<BTreeMap<_, _>>(), expected);

    let root = scanned.tree.record(scanned.tree.root()).unwrap();
    assert_eq!(root.state, NodeState::Complete);
    assert_eq!(root.descendant_entries as usize, expected.len());
    assert_eq!(root.apparent_bytes, expected.values().map(|facts| facts.2).sum::<u64>());
    assert_eq!(root.allocated_bytes, expected.values().map(|facts| facts.3).sum::<u64>());
    assert_eq!(scanned.tree.record(found[Path::new("linked")].0).unwrap().link_count, 2);
    assert_eq!(scanned.tree.children(found[Path::new("to-directory")].0).count(), 0);
}

#[test]
fn directories_finish_once_and_after_everything_inside_them() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    let (sender, events) = sync_channel(1);
    let (_recycled, returned_batches) = sync_channel(1);
    let root = open_root_no_follow(temp.path()).unwrap();
    let worker = start_indexed_scan(root, ScanExclusions::default(), sender, returned_batches, Arc::default());
    let mut open = FxHashMap::<DirectoryToken, Option<DirectoryToken>>::default();
    open.insert(DirectoryToken(0), None);
    let mut root_listed = false;
    for event in events {
        match event {
            ScanEvent::Entries(batch) => {
                for entry in batch.entries {
                    assert!(open.contains_key(&entry.parent));
                    if let Some(token) = entry.directory_token {
                        assert!(open.insert(token, Some(entry.parent)).is_none());
                    }
                }
            }
            ScanEvent::RootListed => root_listed = true,
            ScanEvent::DirectoriesFinished(finished) => {
                for (directory, complete) in finished {
                    assert!(complete);
                    assert!(!open.values().any(|parent| *parent == Some(directory)));
                    assert!(open.remove(&directory).is_some());
                }
            }
            ScanEvent::DirectoryFailed { message, .. } | ScanEvent::Failed { message } => panic!("{message}"),
            _ => {}
        }
    }
    worker.join().unwrap();
    assert!(root_listed);
    assert!(open.is_empty());
}

#[test]
fn exclusions_name_exact_paths_and_leave_ancestors_incomplete() {
    let temp = tempfile::tempdir().unwrap();
    for directory in ["omit", "keep/omit"] {
        fs::create_dir_all(temp.path().join(directory)).unwrap();
        fs::write(temp.path().join(directory).join("file"), b"data").unwrap();
    }
    let scanned = scan(temp.path(), &["./omit"]);
    let found = indexed(&scanned.tree);
    let paths = found.keys().map(|path| path.to_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(paths, ["keep", "keep/omit", "keep/omit/file"]);
    assert_eq!(scanned.tree.record(found[Path::new("keep")].0).unwrap().state, NodeState::Complete);
    assert_eq!(scanned.tree.record(scanned.tree.root()).unwrap().state, NodeState::Incomplete);
    for refused in ["", ".", "../up", "/absolute"] {
        assert!(ScanExclusions::from_paths([PathBuf::from(refused)]).is_err(), "{refused:?}");
    }
}

#[test]
fn an_unreadable_directory_is_reported_and_the_rest_is_indexed() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let locked = temp.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("hidden"), b"").unwrap();
    fs::write(temp.path().join("seen"), b"").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let scanned = scan(temp.path(), &[]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    let found = indexed(&scanned.tree);
    assert_eq!(found.len(), 2);
    let metadata = fs::symlink_metadata(&locked).unwrap();
    let (id, facts) = found[Path::new("locked")];
    assert_eq!(facts, (EntryType::Directory, metadata.ino(), 0, 0, metadata.mtime()));
    assert_eq!(u64::from(scanned.tree.record(id).unwrap().link_count), metadata.nlink());
    assert_eq!(scanned.failures.len(), 1);
    let (directory, message) = &scanned.failures[0];
    assert_eq!(*directory, found[Path::new("locked")].0);
    assert!(message.contains("ermission denied"), "{message}");
    assert_eq!(scanned.tree.record(found[Path::new("locked")].0).unwrap().state, NodeState::Incomplete);
    assert_eq!(scanned.tree.record(found[Path::new("seen")].0).unwrap().state, NodeState::Complete);
    assert_eq!(scanned.tree.record(scanned.tree.root()).unwrap().state, NodeState::Incomplete);
}

#[test]
fn only_open_root_follows_a_symlink_to_the_root() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("file"), b"").unwrap();
    let link = temp.path().join("link");
    symlink(&target, &link).unwrap();
    assert!(open_root_no_follow(&link).is_err());
    let followed = scan_tree(open_root(&link).unwrap(), ScanExclusions::default(), || false).unwrap();
    assert_eq!(indexed(&followed.tree).len(), 1);
}

#[test]
fn a_cancelled_scan_returns_interrupted() {
    let temp = tempfile::tempdir().unwrap();
    fixture(temp.path());
    for polls in 0..200_u32 {
        let left = Cell::new(polls);
        let reported = Cell::new(false);
        let scanned = scan_tree(open_root(temp.path()).unwrap(), ScanExclusions::default(), || {
            let cancelled = left.replace(left.get().saturating_sub(1)) == 0;
            reported.set(reported.get() || cancelled);
            cancelled
        });
        let error = scanned.err().map(|error| error.kind());
        assert_eq!(error, reported.get().then_some(io::ErrorKind::Interrupted), "cancelled at poll {polls}");
    }
}
