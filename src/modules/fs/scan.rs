//! `fs.scan`: every entry below a directory, with the totals of each subtree, held as one compact tree.

use super::discover::{interrupted, walk_error};
use crate::runtime::value::{RecordMap, RecordShape, RuntimeError, Value};
use crate::source::Span;
use rustc_hash::FxHashMap;
use std::cmp::{Ordering, Reverse};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use xsh_fs::planned;
use xsh_fs::scan::{ScanExclusions, ScannedTree, open_root, scan_tree};
use xsh_fs::tree::{EntryType, ExclusionReason, NodeId, NodeRecord, NodeState, Tree};

/// A scanned directory tree. Copies share one index, which never changes.
#[derive(Clone)]
pub struct FsTreeValue(Arc<Scanned>);

#[derive(Clone)]
struct Scanned {
    tree: Tree,
    location: PathBuf,
    errors: FxHashMap<NodeId, String>,
}

impl PartialEq for FsTreeValue {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for FsTreeValue {}

impl fmt::Debug for FsTreeValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "FsTree({})", self.0.location.display())
    }
}

static NODE_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| {
    shape(&["allocated", "apparent", "descendants", "error", "id", "kind", "modified", "name", "nlink", "parent", "state"])
});
static SUMMARY_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| shape(&["aliases", "entries", "mounts", "unread"]));
static REMOVAL_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| shape(&["allocated", "apparent", "entries", "skipped"]));
static REMOVED_SHAPE: LazyLock<RecordShape> =
    LazyLock::new(|| shape(&["failed", "failure", "removed", "skipped", "tree"]));

fn shape(names: &[&str]) -> RecordShape {
    RecordShape::new(names.iter().copied().map(Arc::from).collect())
}

pub(crate) fn scan_filesystem(root: &Path, exclude: Vec<PathBuf>, span: Span) -> Result<Value, RuntimeError> {
    let failed = |error| walk_error(&error, "fs.scan", "fs-scan", span);
    let exclusions = ScanExclusions::from_paths(exclude).map_err(failed)?;
    let ScannedTree { tree, failures } =
        scan_tree(open_root(root).map_err(failed)?, exclusions, interrupted).map_err(failed)?;
    let mut errors = FxHashMap::default();
    for (node, message) in failures {
        errors.entry(node).or_insert(message);
    }
    Ok(Value::FsTree(FsTreeValue(Arc::new(Scanned { tree, location: root.to_path_buf(), errors }))))
}

pub(crate) fn remove_scanned(scanned: &FsTreeValue, chosen: &[i64], span: Span) -> Result<Value, RuntimeError> {
    let plan = planned::plan(&scanned.0.tree, &scanned.node_ids(chosen, span)?);
    let skipped = plan.skipped.len();
    let mut next = Scanned::clone(&scanned.0);
    let outcome = planned::remove(&mut next.tree, &next.location, plan, interrupted)
        .map_err(|error| walk_error(&error, "fs.remove_scanned", "fs-remove-scanned", span))?;
    Ok(record(
        &REMOVED_SHAPE,
        vec![
            count(outcome.failed),
            outcome.failure.map_or(Value::Null, text),
            count(outcome.removed),
            count(skipped),
            Value::FsTree(FsTreeValue(Arc::new(next))),
        ],
    ))
}

impl FsTreeValue {
    pub(crate) fn summary(&self) -> Value {
        let (mut aliases, mut entries, mut mounts) = (0, 0, 0);
        for node in self.0.records() {
            match node.state {
                NodeState::Tombstone => continue,
                NodeState::Excluded(ExclusionReason::UnsupportedAlias) => aliases += 1,
                NodeState::Excluded(ExclusionReason::MountBoundary) => mounts += 1,
                _ => {}
            }
            entries += 1;
        }
        let unread = self.0.errors.keys().filter(|&&id| !is_excluded(self.0.node(id).state)).count();
        record(&SUMMARY_SHAPE, vec![count(aliases), count(entries - 1), count(mounts), count(unread)])
    }

    pub(crate) fn nodes(&self, ids: &[i64], span: Span) -> Result<Value, RuntimeError> {
        Ok(Value::List(self.node_ids(ids, span)?.into_iter().map(|id| self.0.node_value(id)).collect()))
    }

    pub(crate) fn children(&self, id: i64, by: &str, filter: &str, span: Span) -> Result<Value, RuntimeError> {
        let id = self.node_id(id, span)?;
        let tree = &self.0.tree;
        let wanted = filter.to_lowercase();
        let mut rows: Vec<(NodeId, &NodeRecord, &[u8])> = tree
            .children(id)
            .map(|id| (id, self.0.node(id), self.0.name(id)))
            .filter(|(_, _, name)| {
                wanted.is_empty() || String::from_utf8_lossy(name).to_lowercase().contains(&wanted)
            })
            .collect();
        let order: fn(&NodeRecord, &NodeRecord) -> Ordering = match by {
            "name" => |_, _| Ordering::Equal,
            "allocated" => |a, b| b.allocated_bytes.cmp(&a.allocated_bytes),
            "apparent" => |a, b| b.apparent_bytes.cmp(&a.apparent_bytes),
            "modified" => |a, b| {
                Reverse(a.modified_time().unix_seconds()).cmp(&Reverse(b.modified_time().unix_seconds()))
            },
            _ => {
                return Err(RuntimeError::new(
                    "invalid-argument",
                    format!("FsTree.children cannot order by {by:?}; use name, allocated, apparent or modified"),
                )
                .with_span(span));
            }
        };
        rows.sort_unstable_by(|a, b| order(a.1, b.1).then_with(|| a.2.cmp(b.2)));
        Ok(Value::List(rows.into_iter().map(|(id, ..)| count(id.index())).collect()))
    }

    pub(crate) fn ancestors(&self, id: i64, span: Span) -> Result<Value, RuntimeError> {
        let id = self.node_id(id, span)?;
        Ok(Value::List(planned::ancestors(&self.0.tree, id).map(|id| count(id.index())).collect()))
    }

    pub(crate) fn removal(&self, chosen: &[i64], span: Span) -> Result<Value, RuntimeError> {
        let plan = planned::plan(&self.0.tree, &self.node_ids(chosen, span)?);
        Ok(record(
            &REMOVAL_SHAPE,
            vec![
                integer(plan.allocated_bytes),
                integer(plan.apparent_bytes),
                count(plan.entries),
                Value::List(plan.skipped.into_iter().map(|id| count(id.index())).collect()),
            ],
        ))
    }

    fn node_ids(&self, ids: &[i64], span: Span) -> Result<Vec<NodeId>, RuntimeError> {
        ids.iter().map(|&id| self.node_id(id, span)).collect()
    }

    fn node_id(&self, id: i64, span: Span) -> Result<NodeId, RuntimeError> {
        usize::try_from(id)
            .ok()
            .filter(|&index| index < self.0.tree.len())
            .and_then(NodeId::from_index)
            .ok_or_else(|| RuntimeError::new("index-out-of-range", format!("the tree has no node {id}")).with_span(span))
    }
}

impl Scanned {
    fn records(&self) -> impl Iterator<Item = &NodeRecord> {
        (0..self.tree.len()).filter_map(NodeId::from_index).map(|id| self.node(id))
    }

    fn node(&self, id: NodeId) -> &NodeRecord {
        self.tree.record(id).expect("the identifier was checked against this tree")
    }

    fn name(&self, id: NodeId) -> &[u8] {
        self.tree.name(id).expect("the identifier was checked against this tree")
    }

    fn node_value(&self, id: NodeId) -> Value {
        let node = self.node(id);
        record(
            &NODE_SHAPE,
            vec![
                integer(node.allocated_bytes),
                integer(node.apparent_bytes),
                integer(node.descendant_entries.into()),
                self.errors.get(&id).map_or(Value::Null, |message| text(message.clone())),
                count(id.index()),
                Value::Str(Arc::from(kind_name(node.entry_type))),
                node.modified_time().unix_seconds().map_or(Value::Null, Value::Int),
                Value::Bytes(self.name(id).to_vec()),
                integer(node.link_count.into()),
                node.parent().map_or(Value::Null, |parent| count(parent.index())),
                Value::Str(Arc::from(state_name(node.state))),
            ],
        )
    }
}

fn record(shape: &RecordShape, values: Vec<Value>) -> Value {
    Value::Record(RecordMap::shaped(shape, values))
}

fn text(value: String) -> Value {
    Value::Str(Arc::from(value))
}

fn count(value: usize) -> Value {
    integer(value as u64)
}

fn integer(value: u64) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

fn is_excluded(state: NodeState) -> bool {
    matches!(state, NodeState::Excluded(_))
}

fn kind_name(kind: EntryType) -> &'static str {
    match kind {
        EntryType::Root => "root",
        EntryType::Directory => "dir",
        EntryType::RegularFile => "file",
        EntryType::Symlink => "symlink",
        EntryType::Other => "other",
    }
}

fn state_name(state: NodeState) -> &'static str {
    match state {
        NodeState::Complete => "complete",
        NodeState::Excluded(ExclusionReason::MountBoundary) => "mount",
        NodeState::Excluded(ExclusionReason::UnsupportedAlias) => "alias",
        NodeState::Scanning | NodeState::Incomplete => "incomplete",
        NodeState::Stale => "stale",
        NodeState::Tombstone => "removed",
    }
}
