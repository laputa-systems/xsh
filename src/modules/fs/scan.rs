//! `fs.scan`: every entry below a directory, with the totals of each subtree.

use super::discover::{interrupted, walk_error};
use crate::runtime::value::{RecordMap, RecordShape, RuntimeError, Value};
use crate::source::Span;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use xsh_fs::scan::{ScanExclusions, ScannedTree, open_root, scan_tree};
use xsh_fs::tree::{EntryType, ExclusionReason, NodeId, NodeRecord, NodeState};

const CODE: &str = "fs-scan";

static NODE_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| {
    RecordShape::new(
        [
            "allocated",
            "apparent",
            "descendants",
            "error",
            "first_child",
            "kind",
            "modified",
            "name",
            "next_sibling",
            "nlink",
            "parent",
            "state",
        ]
        .map(Arc::from)
        .to_vec(),
    )
});

pub(crate) fn scan_filesystem(root: &Path, exclude: Vec<PathBuf>, span: Span) -> Result<Value, RuntimeError> {
    let failed = |error| walk_error(&error, "fs.scan", CODE, span);
    let exclusions = ScanExclusions::from_paths(exclude).map_err(failed)?;
    let ScannedTree { tree, failures } =
        scan_tree(open_root(root).map_err(failed)?, exclusions, interrupted).map_err(failed)?;
    let mut errors = vec![None; tree.len()];
    for (node, message) in failures {
        errors[node.index()].get_or_insert(message);
    }
    let nodes = (0..).map_while(NodeId::from_index).zip(errors).map(|(id, error)| {
        let record = tree.record(id).expect("an error slot was made for each node");
        node_value(record, tree.name(id).expect("the tree holds the name"), error)
    });
    Ok(Value::List(nodes.collect()))
}

fn node_value(node: &NodeRecord, name: &[u8], error: Option<String>) -> Value {
    let link = |id: Option<NodeId>| id.map_or(Value::Null, |id| integer(id.index() as u64));
    Value::Record(RecordMap::shaped(
        &NODE_SHAPE,
        vec![
            integer(node.allocated_bytes),
            integer(node.apparent_bytes),
            integer(node.descendant_entries.into()),
            error.map_or(Value::Null, |message| Value::Str(Arc::from(message))),
            link(node.first_child()),
            Value::Str(Arc::from(kind_name(node.entry_type))),
            node.modified_time().unix_seconds().map_or(Value::Null, Value::Int),
            Value::Bytes(name.to_vec()),
            link(node.next_sibling()),
            integer(node.link_count),
            link(node.parent()),
            Value::Str(Arc::from(state_name(node.state))),
        ],
    ))
}

fn integer(value: u64) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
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
        NodeState::Scanning | NodeState::Incomplete | NodeState::Stale | NodeState::Tombstone => "incomplete",
    }
}
