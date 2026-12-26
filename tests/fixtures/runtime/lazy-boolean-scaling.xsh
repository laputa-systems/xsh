## Lazy `and`/`or` expressions in value positions must stay on the in-place
## driver: mode 0 binds `or` in a `let`, mode 1 compares in an `if` condition,
## mode 2 binds `and` in a `let`, mode 3 yields `or` from an `if` expression,
## mode 4 runs the same test with a plain `if` chain, mode 5 calls a helper
## whose match arm is an `or`, and any other mode is an empty loop.
enum E { A, B }

pure arm_or(e: E, x: Int) -> Bool {
  match e {
    A => x == 1 or x == 2,
    B => false,
  }
}

proc main() [env, error, io] {
  let size = env.int("XSH_LAZY_BOOLEAN_SIZE", 400)?
  let mode = env.int("XSH_LAZY_BOOLEAN_MODE", 0)?
  var total = 0
  if mode == 0 {
    for i in range(size) {
      let x = i % 3
      let hit = x == 1 or x == 2
      if hit { total += 1 }
    }
  } else if mode == 1 {
    for i in range(size) {
      let x = i % 3
      if x == 1 or x == 2 { total += 1 }
    }
  } else if mode == 2 {
    for i in range(size) {
      let x = i % 3
      let both = x >= 1 and x <= 2
      if both { total += 1 }
    }
  } else if mode == 3 {
    for i in range(size) {
      let x = i % 3
      total += if x == 1 or x == 2 { 1 } else { 0 }
    }
  } else if mode == 4 {
    for i in range(size) {
      let x = i % 3
      let hit = if x == 1 { true } else { x == 2 }
      if hit { total += 1 }
    }
  } else if mode == 5 {
    for i in range(size) {
      let x = i % 3
      if arm_or(if x == 1 { A } else { B }, x) { total += 1 }
    }
  } else {
    for i in range(size) {
      let x = i % 3
      let _ = x
    }
  }
  print f"{size} {total}"
}
