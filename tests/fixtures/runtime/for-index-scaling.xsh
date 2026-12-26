## `for index, item in source` counts the item's position itself: it must not
## build the `{index, value}` record the `enumerate` stage produces. Mode 0
## walks the list plainly, mode 1 binds the position beside each item, mode 2
## destructures the record the stage builds, and any other mode runs the
## empty inner loop.
proc main() [env, error, io] {
  let size = env.int("XSH_FOR_INDEX_SIZE", 400)?
  let mode = env.int("XSH_FOR_INDEX_MODE", 0)?
  let values = [(i * 7) % 11 for i in range(64)]
  var total = 0
  for _ in range(size) {
    if mode == 0 {
      for value in values {
        total += value
      }
    } else if mode == 1 {
      for index, value in values {
        total += value
        if index < 0 { total = 0 }
      }
    } else if mode == 2 {
      for row in values |> enumerate() {
        total += row.value
        if row.index < 0 { total = 0 }
      }
    } else {
      for value in values {
      }
    }
  }
  print f"{size} {total}"
}
