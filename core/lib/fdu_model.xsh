##! Names what fdu shows of a scanned tree.
##!
##! The tree itself stays in an `FsTree`; only the entries that are drawn or
##! acted on become `Node` values.
use tui_surface

## The identifier of the directory that was scanned.
export const ROOT = 0

## Names the filesystem object kind a node records.
export enum Kind { Root, Directory, File, Symlink, Other }

## Names the scan or deletion state of a node.
export enum State { Complete, Incomplete, Mount, Alias, Stale, Removed }

## One directory entry and the totals of what is below it.
export type Node = {
  id: Int,
  parent: Int?,
  name: Bytes,
  kind: Kind,
  apparent: Int,
  allocated: Int,
  modified: Int?,
  nlink: Int,
  state: State,
  error: Str?,
  descendants: Int,
}

pure kind_from(text: Str) -> Kind {
  match text {
    "root" => Root
    "dir" => Directory
    "file" => File
    "symlink" => Symlink
    else => Other
  }
}

pure state_from(text: Str) -> State {
  match text {
    "complete" => Complete
    "mount" => Mount
    "alias" => Alias
    "stale" => Stale
    "removed" => Removed
    else => Incomplete
  }
}

## Returns the entries with the given identifiers, in their order.
export pure nodes(tree: FsTree, ids: List[Int]) -> List[Node] {
  [{...row, kind: kind_from(row.kind), state: state_from(row.state)} for row in tree.nodes(ids)]
}

## Returns one entry.
export pure node(tree: FsTree, id: Int) -> Node {
  nodes(tree, [id])[0]
}

## Returns the nearest marked directory above `id`, if any.
export pure marked_ancestor(tree: FsTree, id: Int, marks: Set[Int]) -> Int? {
  for above in tree.ancestors(id) {
    return above when above in marks
  }
  null
}

## Renders a root-relative path with control and malformed bytes escaped.
export pure relative_display(tree: FsTree, id: Int) -> Str {
  let chain = [at for at in [id, @tree.ancestors(id)] if at != ROOT]
  [tui_surface.escape_name(row.name) for row in tree.nodes(chain |> sort)].join("/")
}
