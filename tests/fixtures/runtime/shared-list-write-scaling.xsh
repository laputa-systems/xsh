# Indexed field writes into a shared record list, each followed by a typed
# call that checks the list, must cost the same per write at any list size:
# the harness compares the cost of the same writes at two list sizes.
type Inner = {x: Int}
type Row = {at: Int, inner: Inner}

proc touch(rows: List[Row]) -> Int {
  rows.len()
}

proc main() [env, error, io] {
  let size = env.int("XSH_SHARED_LIST_SIZE", 2000)?
  let writes = env.int("XSH_SHARED_LIST_WRITES", 0)?
  var rows: List[Row] = [{at: i, inner: {x: 0}} for i in range(size)]
  var total = 0
  for i in range(writes) {
    let at = i % size
    rows[at].inner = {x: i}
    total += touch(rows)
  }
  let last = (writes + size - 1) % size
  print f"{size} {writes} {rows[last].inner.x} {total}"
}
