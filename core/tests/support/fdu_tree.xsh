##! Builds small fdu trees for tests that need no real directory.
use core.lib.fdu_model as model

## One entry of a tree under construction; `parent` is the index of an earlier entry.
export type Entry = {
  parent: Int?,
  name: Bytes,
  kind: model.Kind,
  apparent: Int,
  allocated: Int,
  modified: Int?,
  state: model.State,
}

## Describes one entry.
export pure entry(
  parent: Int?,
  name: Bytes,
  kind: model.Kind,
  apparent: Int = 0,
  allocated: Int = 0,
  modified: Int? = null,
  state: model.State = model.Complete,
) -> Entry {
  Entry(parent:, name:, kind:, apparent:, allocated:, modified:, state:)
}

pure below(entries: List[Entry], id: Int, ancestor: Int) -> Bool {
  var current = entries[id].parent
  while current != null {
    let at = current
    return true when at == ancestor
    current = entries[at].parent
  }
  false
}

## Links the entries and adds up each subtree. The first entry is the root.
export pure tree_of(entries: List[Entry]) -> model.Tree {
  let nodes: List[model.Node] = collect {
    for id in range(entries.len()) {
      let item = entries[id]
      let children = [at for at in range(entries.len()) if entries[at].parent == id]
      let later = [at for at in range(id + 1, entries.len()) if item.parent != null and entries[at].parent == item.parent]
      let covered = [at for at in range(entries.len()) if at == id or below(entries, at, id)]
      var apparent = 0
      var allocated = 0
      for at in covered {
        apparent += entries[at].apparent
        allocated += entries[at].allocated
      }
      yield model.Node(
        parent: item.parent,
        first_child: if children.is_empty() { null } else { children[0] },
        next_sibling: if later.is_empty() { null } else { later[0] },
        name: item.name,
        kind: item.kind,
        apparent:,
        allocated:,
        modified: item.modified,
        nlink: 1,
        state: item.state,
        error: null,
        descendants: covered.len() - 1,
      )
    }
  }
  {nodes: nodes, root: 0, location: p"/root"}
}
