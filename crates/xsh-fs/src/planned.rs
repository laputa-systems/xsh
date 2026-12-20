//! Removal of chosen entries of a scanned tree.

use crate::identity::{DIRECTORY_FLAGS, identity, retry, retry_errno};
use crate::tree::{EntryType, NodeId, NodeState, Tree};
use rustc_hash::FxHashSet;
use rustix::fs::{AtFlags, Mode};
use std::collections::BinaryHeap;
use std::ffi::OsStr;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

/// Directories that stay open on the way down. The others are reopened through `..`.
const MOST_OPEN: usize = 16;
const ENTRIES_PER_CHECK: usize = 256;
/// More workers mostly add contention inside the kernel.
const WORKERS: usize = 2;
/// Below this a second thread costs more than it saves, and a part is not split further.
const WORTH_SPLITTING: u32 = 1024;
const PARTS: usize = 64;
const FILES_PER_PART: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
enum Action {
    Keep,
    /// Keep the directory, which holds something to remove.
    Enter,
    Remove,
    /// An entered directory with nothing left to try.
    Done,
    Failed,
    Removed,
}

/// What removing some entries of a tree would do.
pub struct Plan {
    roots: Vec<NodeId>,
    actions: Vec<Action>,
    /// Entries to remove, directories included.
    pub entries: usize,
    pub apparent_bytes: u64,
    pub allocated_bytes: u64,
    /// What cannot be removed. A directory stands for everything below it when all of that is kept.
    pub skipped: Vec<NodeId>,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub removed: usize,
    pub failed: usize,
    /// The first failure, with the path it was for.
    pub failure: Option<String>,
}

struct Open {
    id: NodeId,
    children: Option<NodeId>,
    every_child_goes: bool,
    skipped_before: usize,
}

/// Plans the removal of `chosen` and what is below them.
///
/// Only an entry that was read in full is removed, and a directory only when all of its entries are. The
/// root, an unknown entry, a repeated one and one below another chosen entry add nothing to the plan.
pub fn plan(tree: &Tree, chosen: &[NodeId]) -> Plan {
    let mut plan = Plan {
        roots: Vec::new(),
        actions: vec![Action::Keep; tree.len()],
        entries: 0,
        apparent_bytes: 0,
        allocated_bytes: 0,
        skipped: Vec::new(),
    };
    let mut wanted: FxHashSet<NodeId> = chosen.iter().copied().collect();
    let covered = |id, wanted: &FxHashSet<NodeId>| ancestors(tree, id).any(|above| wanted.contains(&above));
    wanted.retain(|&id| id.index() < tree.len() && id != tree.root());
    let mut planned = FxHashSet::default();
    for &id in chosen {
        if wanted.contains(&id) && !covered(id, &wanted) && planned.insert(id) {
            plan.add(tree, id);
            if plan.actions[id.index()] != Action::Keep {
                plan.roots.push(id);
            }
        }
    }
    for id in (0..tree.len()).filter_map(NodeId::from_index) {
        let record = tree.record(id).expect("the index is below the length");
        let goes = |id: NodeId| plan.actions[id.index()] == Action::Remove;
        if goes(id) && !record.parent().is_some_and(goes) {
            plan.apparent_bytes += record.apparent_bytes;
            plan.allocated_bytes += record.allocated_bytes;
        }
    }
    plan
}

/// The entries above `id`, nearest first, ending with the root.
pub fn ancestors(tree: &Tree, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(parent(tree, id), |&id| parent(tree, id))
}

fn parent(tree: &Tree, id: NodeId) -> Option<NodeId> {
    tree.record(id)?.parent()
}

fn can_enter(tree: &Tree, id: NodeId) -> bool {
    tree.record(id).is_some_and(|record| {
        record.entry_type == EntryType::Directory && matches!(record.state, NodeState::Complete | NodeState::Incomplete)
    })
}

impl Plan {
    fn add(&mut self, tree: &Tree, root: NodeId) {
        let mut open: Vec<Open> = Vec::new();
        let mut next = Some(root);
        loop {
            if let Some(id) = next {
                let children = if can_enter(tree, id) { tree.children(id).next() } else { None };
                open.push(Open { id, children, every_child_goes: true, skipped_before: self.skipped.len() });
            }
            let Some(top) = open.last_mut() else { return };
            if let Some(child) = top.children {
                top.children = next_live_sibling(tree, child);
                next = Some(child);
                continue;
            }
            next = None;
            let Open { id, every_child_goes, skipped_before, .. } = open.pop().expect("the loop saw an open entry");
            let record = tree.record(id).expect("the walk follows the tree's links");
            let action = if record.state == NodeState::Complete && every_child_goes {
                self.entries += 1;
                Action::Remove
            } else if self.actions[id.index()] == Action::Enter {
                Action::Enter
            } else {
                self.skipped.truncate(skipped_before);
                self.skipped.push(id);
                Action::Keep
            };
            self.actions[id.index()] = action;
            if let Some(above) = open.last_mut() {
                above.every_child_goes &= action == Action::Remove;
                if action != Action::Keep {
                    self.actions[above.id.index()] = Action::Enter;
                }
            }
        }
    }
}

fn next_live_sibling(tree: &Tree, id: NodeId) -> Option<NodeId> {
    let mut next = tree.record(id)?.next_sibling();
    while let Some(id) = next {
        let record = tree.record(id)?;
        if record.state != NodeState::Tombstone {
            break;
        }
        next = record.next_sibling();
    }
    next
}

/// Removes the planned entries of `tree`, which was scanned at `location`, and updates the tree: what is
/// gone leaves every total, and the directories above a failure become stale.
///
/// Entries are unlinked through their directory, which must still be the one that was scanned. Symbolic
/// links are never followed. A failure is counted and the removal goes on.
///
/// # Errors
///
/// Returns an error when `cancelled` returned true. The tree then no longer matches the filesystem.
pub fn remove(tree: &mut Tree, location: &Path, plan: Plan, cancelled: impl Fn() -> bool + Sync) -> io::Result<Outcome> {
    let Plan { roots, actions, entries, .. } = plan;
    let actions = Actions(actions.into_iter().map(|action| AtomicU8::new(action as u8)).collect());
    let stop = AtomicBool::new(false);
    let stopped = || {
        if cancelled() {
            stop.store(true, Ordering::Relaxed);
        }
        stop.load(Ordering::Relaxed)
    };
    let mut removal = Removal::new(tree, location, &actions, &stopped);
    let mut failed = Vec::new();
    let mut outcome = Outcome::default();
    if entries >= WORTH_SPLITTING as usize {
        let parts = removal.split(&roots);
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let helpers: Vec<_> = (1..WORKERS)
                .filter_map(|_| {
                    let tree = removal.tree;
                    let (actions, parts, next, stopped) = (&actions, &parts, &next, &stopped);
                    let work = move || {
                        let mut helper = Removal::new(tree, location, actions, stopped);
                        helper.remove_parts(parts, next).map(|()| (helper.failed, helper.outcome))
                    };
                    std::thread::Builder::new().spawn_scoped(scope, work).ok()
                })
                .collect();
            removal.remove_parts(&parts, &next)?;
            for helper in helpers {
                let (more, found) = helper.join().expect("a worker's panic is passed on")?;
                failed.extend(more);
                outcome.add(found);
            }
            io::Result::Ok(())
        })?;
    }
    for &root in &roots {
        removal.remove_below(root)?;
    }
    failed.extend(removal.failed);
    outcome.add(removal.outcome);
    let mut pending = roots;
    while let Some(id) = pending.pop() {
        match actions.get(id) {
            Action::Removed => {
                tree.tombstone_subtree(id);
            }
            Action::Keep => {}
            _ => pending.extend(tree.children(id)),
        }
    }
    for id in failed {
        tree.mark_stale_to_root(id);
    }
    Ok(outcome)
}

impl Outcome {
    fn add(&mut self, other: Self) {
        self.removed += other.removed;
        self.failed += other.failed;
        self.failure = self.failure.take().or(other.failure);
    }
}

/// The action of each node. Workers only touch the nodes of their own parts.
struct Actions(Vec<AtomicU8>);

impl Actions {
    fn get(&self, id: NodeId) -> Action {
        const ALL: [Action; 6] =
            [Action::Keep, Action::Enter, Action::Remove, Action::Done, Action::Failed, Action::Removed];
        ALL[usize::from(self.0[id.index()].load(Ordering::Relaxed))]
    }

    fn set(&self, id: NodeId, action: Action) {
        self.0[id.index()].store(action as u8, Ordering::Relaxed);
    }
}

/// Planned entries that one worker removes on its own.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum Part {
    Below(NodeId),
    Files { directory: NodeId, files: Vec<NodeId> },
}

struct Removal<'a> {
    tree: &'a Tree,
    location: &'a Path,
    actions: &'a Actions,
    failed: Vec<NodeId>,
    outcome: Outcome,
    cancelled: &'a (dyn Fn() -> bool + Sync),
}

struct Level {
    id: NodeId,
    /// Absent while deeper directories hold the open descriptors.
    descriptor: Option<OwnedFd>,
    directories: Vec<NodeId>,
}

impl<'a> Removal<'a> {
    fn new(tree: &'a Tree, location: &'a Path, actions: &'a Actions, cancelled: &'a (dyn Fn() -> bool + Sync)) -> Self {
        Self { tree, location, actions, failed: Vec::new(), outcome: Outcome::default(), cancelled }
    }

    /// Splits what is below `roots` into disjoint parts, largest first. The directories that were split
    /// are in none of them.
    fn split(&self, roots: &[NodeId]) -> Vec<Part> {
        let mut parts: BinaryHeap<(u32, Part)> = roots.iter().map(|&root| self.part_below(root)).collect();
        while parts.len() < PARTS {
            match parts.pop() {
                Some((entries, Part::Below(id))) if entries >= WORTH_SPLITTING => {
                    let (files, directories) = self.planned_in(id);
                    parts.extend(directories.into_iter().map(|id| self.part_below(id)));
                    parts.extend(files.chunks(FILES_PER_PART).map(|files| {
                        (files.len() as u32, Part::Files { directory: id, files: files.to_vec() })
                    }));
                }
                Some(part) => {
                    parts.push(part);
                    break;
                }
                None => break,
            }
        }
        parts.into_sorted_vec().into_iter().rev().map(|(_, part)| part).collect()
    }

    fn part_below(&self, id: NodeId) -> (u32, Part) {
        (self.tree.record(id).map_or(0, |record| record.descendant_entries), Part::Below(id))
    }

    fn remove_parts(&mut self, parts: &[Part], next: &AtomicUsize) -> io::Result<()> {
        while let Some(part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
            match part {
                Part::Below(id) => {
                    self.remove_below(*id)?;
                    if self.actions.get(*id) == Action::Enter {
                        self.actions.set(*id, Action::Done);
                    }
                }
                Part::Files { directory, files } => match self.open_from_root(*directory) {
                    Ok(directory) => self.unlink_all(directory.as_fd(), files)?,
                    Err(error) => files.iter().for_each(|&id| self.fail_planned(id, &error)),
                },
            }
        }
        Ok(())
    }

    fn remove_below(&mut self, root: NodeId) -> io::Result<()> {
        let above = parent(self.tree, root).expect("the plan leaves out the scan root");
        let directory = match self.open_from_root(above) {
            Ok(directory) => directory,
            Err(error) => {
                self.fail_all(root, &error);
                return Ok(());
            }
        };
        if !self.is_directory(root) {
            self.unlink(directory.as_fd(), root);
            return Ok(());
        }
        let mut levels = vec![Level { id: above, descriptor: Some(directory), directories: vec![root] }];
        while let Some(level) = levels.last_mut() {
            let current = level.descriptor.as_ref().expect("the deepest directory is open").as_fd();
            if let Some(id) = level.directories.pop() {
                match open_scanned(self.tree, current, OsStr::from_bytes(self.name(id)), id) {
                    Ok(descriptor) => {
                        self.check_cancelled()?;
                        let directories = self.unlink_files(descriptor.as_fd(), id)?;
                        levels.push(Level { id, descriptor: Some(descriptor), directories });
                        if let Some(hidden) = levels.len().checked_sub(MOST_OPEN + 1) {
                            levels[hidden].descriptor = None;
                        }
                    }
                    Err(error) => self.fail_all(id, &error),
                }
                continue;
            }
            let Level { id, descriptor, .. } = levels.pop().expect("the loop saw a level");
            let Some(parent) = levels.last_mut() else { break };
            if parent.descriptor.is_none() {
                let below = descriptor.expect("the deepest directory is open");
                match open_scanned(self.tree, below.as_fd(), OsStr::new(".."), parent.id) {
                    Ok(reopened) => parent.descriptor = Some(reopened),
                    Err(error) => {
                        self.fail_planned(id, &error);
                        while let Some(level) = levels.pop() {
                            for id in level.directories {
                                self.fail_all(id, &error);
                            }
                            if !levels.is_empty() {
                                self.fail_planned(level.id, &error);
                            }
                        }
                        break;
                    }
                }
            }
            if self.actions.get(id) == Action::Remove {
                let parent = levels.last().and_then(|level| level.descriptor.as_ref()).expect("reopened above");
                self.unlink(parent.as_fd(), id);
            }
        }
        Ok(())
    }

    /// Removes what is planned directly inside `directory` and returns the directories to go into.
    fn unlink_files(&mut self, directory: BorrowedFd<'_>, id: NodeId) -> io::Result<Vec<NodeId>> {
        let (files, directories) = self.planned_in(id);
        self.unlink_all(directory, &files)?;
        Ok(directories)
    }

    /// The planned files directly inside a directory, in inode order, and the directories to go into.
    fn planned_in(&self, id: NodeId) -> (Vec<NodeId>, Vec<NodeId>) {
        let mut files = Vec::new();
        let mut directories = Vec::new();
        for child in self.tree.children(id) {
            match self.actions.get(child) {
                Action::Remove | Action::Enter if self.is_directory(child) => directories.push(child),
                Action::Remove => files.push((self.tree.record(child).map(|record| record.inode), child)),
                _ => {}
            }
        }
        files.sort_unstable();
        (files.into_iter().map(|(_, child)| child).collect(), directories)
    }

    fn unlink_all(&mut self, directory: BorrowedFd<'_>, files: &[NodeId]) -> io::Result<()> {
        for chunk in files.chunks(ENTRIES_PER_CHECK) {
            self.check_cancelled()?;
            for &file in chunk {
                self.unlink(directory, file);
            }
        }
        Ok(())
    }

    fn check_cancelled(&self) -> io::Result<()> {
        if (self.cancelled)() { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
    }

    fn unlink(&mut self, directory: BorrowedFd<'_>, id: NodeId) {
        let flags = if self.is_directory(id) { AtFlags::REMOVEDIR } else { AtFlags::empty() };
        match retry(|| rustix::fs::unlinkat(directory, OsStr::from_bytes(self.name(id)), flags)) {
            Ok(()) => {
                self.actions.set(id, Action::Removed);
                self.outcome.removed += 1;
            }
            Err(error) => self.fail_planned(id, &error),
        }
    }

    fn fail_all(&mut self, id: NodeId, error: &io::Error) {
        let mut pending = vec![id];
        while let Some(id) = pending.pop() {
            pending.extend(self.tree.children(id));
            self.fail_planned(id, error);
        }
    }

    fn fail_planned(&mut self, id: NodeId, error: &io::Error) {
        if self.actions.get(id) == Action::Remove {
            self.actions.set(id, Action::Failed);
            self.failed.push(id);
            self.outcome.failed += 1;
            self.outcome.failure.get_or_insert_with(|| format!("{}: {error}", path(self.tree, self.location, id).display()));
        }
    }

    fn open_from_root(&self, id: NodeId) -> io::Result<OwnedFd> {
        let mut directory = open_root(self.tree, self.location)?;
        let mut chain: Vec<_> = std::iter::once(id).chain(ancestors(self.tree, id)).collect();
        chain.pop();
        for id in chain.into_iter().rev() {
            directory = open_scanned(self.tree, directory.as_fd(), OsStr::from_bytes(self.name(id)), id)?;
        }
        Ok(directory)
    }

    fn name(&self, id: NodeId) -> &[u8] {
        self.tree.name(id).expect("the walk follows the tree's links")
    }

    fn is_directory(&self, id: NodeId) -> bool {
        self.tree.record(id).is_some_and(|record| record.entry_type == EntryType::Directory)
    }
}

/// Where `id` was when the tree was scanned at `location`.
pub fn path(tree: &Tree, location: &Path, id: NodeId) -> PathBuf {
    let names = tree.materialize_path(id).unwrap_or_default();
    names.into_iter().fold(location.to_path_buf(), |path, name| path.join(OsStr::from_bytes(name)))
}

fn open_root(tree: &Tree, location: &Path) -> io::Result<OwnedFd> {
    let root = crate::scan::open_root(location)?;
    let expected = tree.identity(tree.root());
    if Some(root.identity) == expected { root.try_clone_fd() } else { Err(replaced()) }
}

fn open_scanned(tree: &Tree, from: BorrowedFd<'_>, name: &OsStr, id: NodeId) -> io::Result<OwnedFd> {
    let directory = retry_errno(|| rustix::fs::openat(from, name, DIRECTORY_FLAGS, Mode::empty()))?;
    let found = identity(&retry(|| rustix::fs::fstat(&directory))?)?;
    let expected = tree.identity(id);
    if Some(found) == expected { Ok(directory) } else { Err(replaced()) }
}

fn replaced() -> io::Error {
    io::Error::other("directory was replaced after the scan")
}
