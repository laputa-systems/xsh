# Iterating a comprehension-built shared list must borrow its storage.
#
# mode 0 reads only the length; mode 1 walks the list in a `for` loop; mode 2
# walks it in a comprehension whose guard keeps no items. The Rust allocation
# harness compares modes at one large size: the walking modes must allocate
# no copy of the list.
proc main() [env, error, io] {
  let size = env.int("XSH_LIST_ITER_SIZE", 1000)?
  let mode = env.int("XSH_LIST_ITER_MODE", 0)?
  let xs = [index % 7 for index in range(size)]
  var total = 0
  if mode == 1 {
    for value in xs { total += value }
  } else if mode == 2 {
    let kept = [value for value in xs if value < 0]
    total = kept.len()
  }
  print f"{xs.len()} {total}"
}
