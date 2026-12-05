# The harness picks one append form (0 push, 1 extend, 2 plus, 3 compound) and a size to guard a script's top-level list against quadratic copying or publication.
let size = env.int("XSH_LIST_APPEND_SIZE", 128)?
let form = env.int("XSH_LIST_APPEND_FORM", 0)?
var items: List[Int] = []
var index = 0
if form == 0 {
  while index < size {
    items = items.push(index)
    index += 1
  }
} else if form == 1 {
  while index < size {
    items = items.extend([index])
    index += 1
  }
} else if form == 2 {
  while index < size {
    items = items + [index]
    index += 1
  }
} else {
  while index < size {
    items += [index]
    index += 1
  }
}
print f"{items.len()} {items.get(size - 1)?}"
