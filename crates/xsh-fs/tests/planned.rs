use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use xsh_fs::planned::{Outcome, Plan, path, plan, remove};
use xsh_fs::scan::{ScanExclusions, open_root, scan_tree};
use xsh_fs::tree::{ExclusionReason, NodeId, NodeState, NodeStatus, Tree};

struct Fixture {
    root: TempDir,
    tree: Tree,
}

impl Fixture {
    fn new(files: &[&str]) -> Self {
        let root = TempDir::new().unwrap();
        for file in files {
            let file = root.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"0123456789").unwrap();
        }
        Self::scanned(root, &[])
    }

    fn scanned(root: TempDir, exclude: &[&str]) -> Self {
        let exclusions = ScanExclusions::from_paths(exclude.iter().map(PathBuf::from)).unwrap();
        let tree = scan_tree(open_root(root.path()).unwrap(), exclusions, || false).unwrap().tree;
        Self { root, tree }
    }

    fn id(&self, wanted: &str) -> NodeId {
        (0..self.tree.len())
            .filter_map(NodeId::from_index)
            .find(|&id| path(&self.tree, Path::new(""), id) == Path::new(wanted))
            .unwrap_or_else(|| panic!("{wanted} was not scanned"))
    }

    fn ids(&self, wanted: &[&str]) -> Vec<NodeId> {
        wanted.iter().map(|name| self.id(name)).collect()
    }

    fn plan(&self, chosen: &[&str]) -> Plan {
        plan(&self.tree, &self.ids(chosen))
    }

    fn skipped(&self, plan: &Plan) -> Vec<PathBuf> {
        plan.skipped.iter().map(|&id| path(&self.tree, Path::new(""), id)).collect()
    }

    fn remove(&mut self, chosen: &[&str]) -> Outcome {
        let plan = self.plan(chosen);
        remove(&mut self.tree, self.root.path(), plan, || false).unwrap()
    }

    fn state(&self, wanted: &str) -> NodeState {
        self.tree.record(self.id(wanted)).unwrap().state
    }

    fn exists(&self, wanted: &str) -> bool {
        fs::symlink_metadata(self.root.path().join(wanted)).is_ok()
    }

    fn entries(&self) -> u32 {
        self.tree.record(self.tree.root()).unwrap().descendant_entries
    }
}

fn gone(removed: usize) -> Outcome {
    Outcome { removed, failed: 0, failure: None }
}

#[test]
fn a_complete_directory_goes_with_everything_below_it() {
    let mut fixture = Fixture::new(&["dir/file", "dir/deep/deeper/file", "other"]);
    let whole = fixture.plan(&["dir"]);
    assert_eq!((whole.entries, whole.apparent_bytes), (5, 20));
    assert!(whole.skipped.is_empty());
    let before = fixture.tree.record(fixture.tree.root()).unwrap().allocated_bytes;
    assert_eq!(fixture.remove(&["dir"]), gone(5));
    assert!(!fixture.exists("dir") && fixture.exists("other"));
    let root = fixture.tree.record(fixture.tree.root()).unwrap();
    assert_eq!((root.descendant_entries, root.apparent_bytes, root.state), (1, 10, NodeState::Complete));
    assert_eq!(root.allocated_bytes, before - whole.allocated_bytes);
    assert_eq!(fixture.state("dir/deep/deeper/file"), NodeState::Tombstone);
}

#[test]
fn what_could_not_be_read_stays_with_the_directories_above_it() {
    let mut fixture = Fixture::new(&["dir/unread", "dir/read", "dir/mounted/inside"]);
    for (name, state) in [
        ("dir/unread", NodeStatus::Incomplete),
        ("dir/mounted", NodeStatus::Excluded(ExclusionReason::MountBoundary)),
        ("dir", NodeStatus::Incomplete),
        ("", NodeStatus::Incomplete),
    ] {
        let id = if name.is_empty() { fixture.tree.root() } else { fixture.id(name) };
        fixture.tree.set_state(id, state);
    }
    let part = fixture.plan(&["dir"]);
    assert_eq!((part.entries, part.apparent_bytes), (1, 10));
    let mut skipped = fixture.skipped(&part);
    skipped.sort();
    assert_eq!(skipped, [Path::new("dir/mounted"), Path::new("dir/unread")]);
    assert_eq!(fixture.remove(&["dir"]), gone(1));
    assert!(fixture.exists("dir/unread") && fixture.exists("dir/mounted/inside") && !fixture.exists("dir/read"));
    assert_eq!(fixture.state("dir"), NodeState::Incomplete);
}

#[test]
fn a_directory_with_nothing_to_remove_is_skipped_once() {
    let mut fixture = Fixture::new(&["dir/a", "dir/b", "top"]);
    for name in ["dir/a", "dir/b", "dir"] {
        let id = fixture.id(name);
        fixture.tree.set_state(id, NodeStatus::Incomplete);
    }
    let plan = fixture.plan(&["dir", "top"]);
    assert_eq!((plan.entries, fixture.skipped(&plan)), (1, vec![PathBuf::from("dir")]));
}

#[test]
fn the_root_and_repeated_or_covered_entries_add_nothing() {
    let fixture = Fixture::new(&["dir/file", "top"]);
    let mut chosen = fixture.ids(&["dir/file", "dir", "dir", "top"]);
    chosen.push(fixture.tree.root());
    chosen.extend(NodeId::from_index(fixture.tree.len()));
    let plan = plan(&fixture.tree, &chosen);
    assert_eq!((plan.entries, plan.apparent_bytes), (3, 20));
}

#[test]
fn an_excluded_path_keeps_its_parent() {
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("dir")).unwrap();
    for name in ["dir/a", "dir/keep"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let mut fixture = Fixture::scanned(root, &["dir/keep"]);
    assert_eq!(fixture.remove(&["dir"]), gone(1));
    assert!(fixture.exists("dir/keep") && !fixture.exists("dir/a"));
}

#[test]
fn a_directory_that_gained_an_entry_stays_and_becomes_stale() {
    let mut fixture = Fixture::new(&["dir/a", "other"]);
    fs::write(fixture.root.path().join("dir/late"), b"late").unwrap();
    let outcome = fixture.remove(&["dir"]);
    assert_eq!((outcome.removed, outcome.failed), (1, 1));
    let place = fixture.root.path().join("dir").display().to_string();
    assert!(outcome.failure.as_deref().is_some_and(|failure| failure.starts_with(&format!("{place}: "))), "{outcome:?}");
    assert!(fixture.exists("dir/late") && !fixture.exists("dir/a"));
    assert_eq!((fixture.state("dir"), fixture.state("other")), (NodeState::Stale, NodeState::Complete));
    assert_eq!(fixture.tree.record(fixture.tree.root()).unwrap().state, NodeState::Stale);
    assert_eq!(fixture.entries(), 2);
}

#[test]
fn a_directory_replaced_after_the_scan_is_not_followed() {
    for above in [false, true] {
        let mut fixture = Fixture::new(&["outer/dir/file", "elsewhere/dir/file"]);
        let place = |name: &str| fixture.root.path().join(name);
        let (moved, target) = if above { ("outer", "elsewhere") } else { ("outer/dir", "elsewhere/dir") };
        fs::rename(place(moved), place("moved")).unwrap();
        symlink(place(target), place(moved)).unwrap();
        let outcome = fixture.remove(&["outer/dir"]);
        assert_eq!((outcome.removed, outcome.failed), (0, 2), "{outcome:?}");
        assert!(fixture.exists("elsewhere/dir/file"));
    }
    let mut fixture = Fixture::new(&["dir/file"]);
    fs::rename(fixture.root.path().join("dir"), fixture.root.path().join("moved")).unwrap();
    fs::create_dir(fixture.root.path().join("dir")).unwrap();
    fs::write(fixture.root.path().join("dir/file"), b"new").unwrap();
    assert_eq!(fixture.remove(&["dir"]).removed, 0);
    assert!(fixture.exists("dir/file"));
}

#[test]
fn a_symbolic_link_goes_and_its_target_stays() {
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join("target")).unwrap();
    fs::write(root.path().join("target/file"), b"x").unwrap();
    symlink("target", root.path().join("link")).unwrap();
    let mut fixture = Fixture::scanned(root, &[]);
    assert_eq!(fixture.remove(&["link"]), gone(1));
    assert!(fixture.exists("target/file") && !fixture.exists("link"));
}

#[test]
fn a_directory_can_go_after_some_of_its_entries() {
    let mut fixture = Fixture::new(&["dir/a", "dir/b", "dir/deep/c"]);
    assert_eq!(fixture.remove(&["dir/b", "dir/deep"]), gone(3));
    assert_eq!(fixture.entries(), 2);
    assert_eq!(fixture.remove(&["dir"]), gone(2));
    assert_eq!(fixture.entries(), 0);
    assert!(!fixture.exists("dir"));
}

#[test]
fn a_tree_deeper_than_the_open_directories_is_removed_bottom_up() {
    let names: Vec<String> = (0..60).map(|depth| format!("top{}/file", "/d".repeat(depth))).collect();
    let mut fixture = Fixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(fixture.remove(&["top"]), gone(120));
    assert!(!fixture.exists("top"));
}

#[test]
fn a_cancelled_removal_is_an_error() {
    let mut fixture = Fixture::new(&["dir/file"]);
    let plan = fixture.plan(&["dir"]);
    let error = remove(&mut fixture.tree, fixture.root.path(), plan, || true).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert!(fixture.exists("dir/file"));
}

#[test]
fn a_file_the_plan_skips_is_not_removed() {
    let mut fixture = Fixture::new(&["stale", "read"]);
    let stale = fixture.id("stale");
    fixture.tree.mark_stale_to_root(stale);
    assert_eq!(fixture.skipped(&fixture.plan(&["stale", "read"])), [PathBuf::from("stale")]);
    assert_eq!(fixture.remove(&["stale", "read"]), gone(1));
    assert!(fixture.exists("stale"));
    assert!(!fixture.exists("read"));
}

#[test]
fn every_worker_sees_a_cancellation() {
    let names: Vec<String> = (0..3000).map(|index| format!("many/{index}")).collect();
    let mut fixture = Fixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let plan = fixture.plan(&["many"]);
    let (caller, asked) = (std::thread::current().id(), AtomicBool::new(false));
    let cancelled = || {
        if std::thread::current().id() != caller {
            asked.store(true, Ordering::Relaxed);
            return true;
        }
        let started = Instant::now();
        while !asked.load(Ordering::Relaxed) && started.elapsed() < Duration::from_secs(5) {
            std::thread::yield_now();
        }
        false
    };
    let error = remove(&mut fixture.tree, fixture.root.path(), plan, cancelled).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
}

#[test]
fn a_removal_shared_between_workers_counts_each_entry_once() {
    let mut files: Vec<String> = (0..3000).map(|index| format!("top/flat/{index}")).collect();
    files.extend((0..40).flat_map(|dir| (0..50).map(move |index| format!("top/many/{dir}/{index}"))));
    files.push("other".to_owned());
    let mut fixture = Fixture::new(&files.iter().map(String::as_str).collect::<Vec<_>>());
    let before = fixture.entries();
    let late = fixture.root.path().join("top/many/7/late");
    fs::write(&late, b"").unwrap();
    fs::rename(fixture.root.path().join("top/many/9"), fixture.root.path().join("moved")).unwrap();
    fs::create_dir(fixture.root.path().join("top/many/9")).unwrap();
    fs::write(fixture.root.path().join("top/many/9/0"), b"").unwrap();

    let outcome = fixture.remove(&["top"]);

    let failed = 1 + 51 + ["top/many", "top"].len();
    assert_eq!((outcome.removed + outcome.failed, outcome.failed), (before as usize - 1, failed));
    assert_eq!(fixture.entries() as usize, 1 + failed);
    assert!(!fixture.exists("top/flat") && late.exists() && fixture.exists("top/many/9/0") && fixture.exists("moved/49"));
    assert_eq!(fs::read_dir(fixture.root.path().join("top/many")).unwrap().count(), 2);
    assert_eq!(fixture.state("top"), NodeState::Stale);
    assert_eq!(fixture.state("other"), NodeState::Complete);
}
