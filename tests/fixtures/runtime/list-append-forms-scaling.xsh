# The harness picks one append form (0 push, 1 extend, 2 plus, 3 compound) and a size to guard list accumulation against quadratic copying or scanning.
proc main() [env, error, io] {
  let size = env.int("XSH_LIST_APPEND_SIZE", 128)?
  let form = env.int("XSH_LIST_APPEND_FORM", 0)?
  var items: List[Int] = []
  var index = 0
  while index < size {
    match form {
      0 => items = items.push(index)
      1 => items = items.extend([index])
      2 => items = items + [index]
      else => items += [index]
    }
    index += 1
  }
  print f"{items.len()} {items.get(size - 1)?}"
}
