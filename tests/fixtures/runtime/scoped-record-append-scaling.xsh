# Verify the full ordered result and one real snapshot after repeated writes
# to a published record's field inside an environment scope.
type Row = {id: Int, kind: Str, label: Str, value: Int}
type Inventory = {rows: List[Row]}
pure make_row(id: Int) -> Row {
  let kind = if id % 2 == 0 { "even" } else { "odd" }
  let padded = f"  item {id}  "
  {id: id, kind: kind, label: padded.trim(), value: id * 3 + 1}
}

let size = env.int("XSH_SCOPED_RECORD_APPEND_SIZE", 500)?
let outer = env.get_or("XSH_SCOPED_RECORD_APPEND_SCOPE", "absent")?
var inventory: Inventory = Inventory([])
var snapshot: List[Row] = []
env ({XSH_SCOPED_RECORD_APPEND_SCOPE: "inner"}) {
  for index in range(size) {
    inventory.rows += [make_row(index)]
    if index == size / 2 - 1 { snapshot = inventory.rows }
  }
}

assert env.get_or("XSH_SCOPED_RECORD_APPEND_SCOPE", "absent")? == outer
# Project once: the witness measures append, not the cost of repeating a
# projection of the growing list while checking its results.
let items = inventory.rows
assert items.len() == size
assert snapshot.len() == size / 2
var sum = 0
for index in range(size) {
  let row = items[index]
  assert row == make_row(index)
  if index < size / 2 { assert snapshot[index] == row }
  sum += row.value
}
print f"{items.len()} {snapshot.len()} {sum}"
