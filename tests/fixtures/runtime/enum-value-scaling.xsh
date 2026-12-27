## Enum values built by `if` expressions and matched by helpers must stay on
## the driver: mode 0 is the integer control, mode 1 binds an enum picked by an
## `if` expression and compares it, mode 2 calls a helper that matches on its
## enum argument, mode 3 binds an annotated enum value. Every mode adds the
## same count per iteration as the control.
enum E { A, B }

pure is_a(e: E) -> Bool { match e { A => true, B => false } }

proc main() [env, error, io] {
  let size = env.int("XSH_ENUM_VALUE_SIZE", 400)?
  let mode = env.int("XSH_ENUM_VALUE_MODE", 0)?
  var total = 0
  if mode == 0 {
    for i in range(size) {
      let x = if i % 2 == 0 { 1 } else { 2 }
      total += x - 1
    }
  } else if mode == 1 {
    for i in range(size) {
      let e = if i % 2 == 0 { A } else { B }
      if e == A { total += 1 }
    }
  } else if mode == 2 {
    for i in range(size) {
      if is_a(if i % 2 == 0 { A } else { B }) { total += 1 }
    }
  } else {
    for _ in range(size) {
      let e: E = A
      if is_a(e) { total += 1 }
    }
  }
  print f"{size} {total}"
}
