##! Decides whether fdu may delete the marked entries, and says why not.
##!
##! Deletion is permanent and per entry: a directory is removed only when every
##! entry in it was removed, so a skipped or excluded path survives with its
##! parent. `FsTree.removal` applies that rule and `fs.remove_scanned` carries
##! it out. A read-only session never plans a deletion.
use core.lib.fdu_model as model

## Says why a read-only session refuses to plan a deletion.
export const READ_ONLY_REASON = "This session is read only; deletion is disabled."

## Names one reason that nothing can be deleted, and the entry it is about.
export type Rejection = {node: Int?, reason: Str}

## What deleting the marked entries would remove. `roots` are the marks it touches.
export type Plan = {
  marks: List[Int],
  roots: Int,
  entries: Int,
  apparent: Int,
  allocated: Int,
  skipped: Int,
}

## Either a plan or every reason the marked entries cannot be deleted.
export type Decision = {plan: Plan?, rejected: List[Rejection]}

pure skip_reason(state: model.State) -> Str {
  match state {
    model.Mount => "mount boundary is protected"
    model.Alias => "unsupported directory alias is protected"
    model.Complete => "nothing inside it can be deleted"
    model.Incomplete => "scan is incomplete"
    model.Stale => "entry totals are stale; rescan first"
    model.Removed => "entry has already been removed"
  }
}

pure refused(reason: Str) -> Decision {
  {plan: null, rejected: [{node: null, reason: reason}]}
}

## Plans the deletion of the marked entries.
export pure decide(tree: FsTree, marks: List[Int], read_only: Bool) -> Decision {
  return refused(READ_ONLY_REASON) when read_only
  return refused("no entries are selected") when marks.is_empty()
  return refused("the scan root is protected") when model.ROOT in marks
  return refused("root totals are stale; rescan first") when model.node(tree, model.ROOT).state == .Stale
  let removal = tree.removal(marks)
  if removal.entries == 0 {
    let kept = model.nodes(tree, removal.skipped)
    return {plan: null, rejected: [{node: node.id, reason: skip_reason(node.state)} for node in kept]}
  }
  let skipped = removal.skipped.to_set()
  {
    plan: {
      marks: marks,
      roots: [id for id in marks if id not in skipped].len(),
      entries: removal.entries,
      apparent: removal.apparent,
      allocated: removal.allocated,
      skipped: removal.skipped.len(),
    },
    rejected: [],
  }
}
