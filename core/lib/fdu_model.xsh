##! Owns fdu's directory tree, per-node state, and path helpers.
##!
##! Nodes are addressed by their index in `Tree.nodes`; children are a sibling
##! chain, so a directory with many entries does not copy a per-node child list.
use tui_surface

## Names the filesystem object kind a node records.
export enum Kind { Root, Directory, File, Symlink, Other }

## Names the scan or deletion state of a node.
export enum State { Pending, Complete, Incomplete, Mount, Alias, Stale, Tombstone }

## One directory entry and its accumulated subtree totals.
export type Node = {
  parent: Int?,
  first_child: Int?,
  next_sibling: Int?,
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

## Retains the node arena, the root index, and the directory the root stands for.
export type Tree = {nodes: List[Node], root: Int, location: Path}

## Takes removed nodes out of their ancestors' totals and marks failed ones and their live ancestors stale.
export pure after_deletion(tree: Tree, removed: List[Int], failed: List[Int]) -> Tree {
  var nodes = tree.nodes
  for id in removed {
    var node = nodes[id]
    node.state = Tombstone
    nodes[id] = node
    var current = node.parent
    while current != null {
      let at = current
      var upper = nodes[at]
      upper.apparent -= node.apparent
      upper.allocated -= node.allocated
      upper.descendants -= 1
      nodes[at] = upper
      current = upper.parent
    }
  }
  for id in failed {
    var current: Int? = id
    while current != null {
      let at = current
      var node = nodes[at]
      if node.state != Tombstone {
        node.state = Stale
        nodes[at] = node
      }
      current = node.parent
    }
  }
  {...tree, nodes: nodes}
}

## Returns the path a node had when it was scanned.
export pure location(tree: Tree, id: Int) -> Path {
  var parts = [tree.location.bytes()]
  let chain = chain_to_root(tree, id)
  var index = chain.len()
  while index > 0 {
    index -= 1
    parts += [b"/", tree.nodes[chain[index]].name]
  }
  bytes.concat(parts) as Path
}

## Returns a node's direct children in index order.
export pure children(tree: Tree, id: Int) -> List[Int] {
  var child = tree.nodes[id].first_child
  let found: List[Int] = collect {
    while child != null {
      let at = child
      yield at
      child = tree.nodes[at].next_sibling
    }
  }
  found
}

## Returns the node indices from `id` up to the root, excluding the root.
export pure chain_to_root(tree: Tree, id: Int) -> List[Int] {
  var current: Int? = id
  let found: List[Int] = collect {
    while current != null {
      let at = current
      yield at when at != tree.root
      current = tree.nodes[at].parent
    }
  }
  found
}

## Reports whether `node` lies anywhere below `ancestor`.
export pure is_inside(tree: Tree, node: Int, ancestor: Int) -> Bool {
  var current = tree.nodes[node].parent
  while current != null {
    let at = current
    return true when at == ancestor
    current = tree.nodes[at].parent
  }
  false
}

## Returns the nearest marked directory above `id`, if any.
export pure marked_ancestor(tree: Tree, id: Int, marks: Set[Int]) -> Int? {
  var current = tree.nodes[id].parent
  while current != null {
    let at = current
    return at when at in marks
    current = tree.nodes[at].parent
  }
  null
}

## Renders a root-relative path with control and malformed bytes escaped.
export pure relative_display(tree: Tree, id: Int) -> Str {
  let chain = chain_to_root(tree, id)
  var index = chain.len()
  let parts: List[Str] = collect {
    while index > 0 {
      index -= 1
      yield tui_surface.escape_name(tree.nodes[chain[index]].name)
    }
  }
  parts.join("/")
}
