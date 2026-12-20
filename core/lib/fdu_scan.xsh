##! Turns the nodes of `fs.scan` into fdu's tree model.
use core.lib.fdu_model as model

pure kind_from(text: Str) -> model.Kind {
  match text {
    "root" => .Root
    "dir" => .Directory
    "file" => .File
    "symlink" => .Symlink
    else => .Other
  }
}

pure state_from(text: Str) -> model.State {
  match text {
    "complete" => .Complete
    "incomplete" => .Incomplete
    "mount" => .Mount
    "alias" => .Alias
    else => .Incomplete
  }
}

## Scans `root` and returns the complete tree.
export proc tree(root: Path, excludes: List[Path] = [], name: Bytes? = null) [fs, error] -> Result[model.Tree, Error] {
  var nodes = [
    model.Node(
      parent: row.parent,
      first_child: row.first_child,
      next_sibling: row.next_sibling,
      name: row.name,
      kind: kind_from(row.kind),
      apparent: row.apparent,
      allocated: row.allocated,
      modified: row.modified,
      nlink: row.nlink,
      state: state_from(row.state),
      error: row.error,
      descendants: row.descendants,
    ) for row in fs.scan(root, exclude: excludes)?
  ]
  if name != null {
    var top = nodes[0]
    top.name = name
    nodes[0] = top
  }
  Ok({nodes: nodes, root: 0, location: root})
}
