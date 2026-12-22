# An owned procedure-local record field with a checked append and real snapshot.
type Row = {items: List[UInt]}

proc accumulate(n: Int) -> Int {
  var row: Row = {items: []}
  var snapshot: List[UInt] = []
  for i in range(n) {
    row.items += [i]
    if i == n / 2 - 1 { snapshot = row.items }
  }
  assert snapshot.len() == n / 2
  assert snapshot[0] == 0 and snapshot[snapshot.len() - 1] == n / 2 - 1
  assert row.items[n - 1] == n - 1
  row.items.len()
}

let size = env.int("XSH_LOCAL_CHECKED_APPEND_SIZE", 400)?
print f"{accumulate(size)}"
