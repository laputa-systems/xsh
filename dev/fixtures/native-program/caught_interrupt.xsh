##! A caught propagated Result must not mask a later signal, deadline or fault.

use spin as loops
use traceback_inner as inner

pure caught_spin(limit: Int) -> Int {
  let start = inner.checked_inner(-1) ?? 0
  loops.spin(limit + start)
}

let root = fp"{args[0]}"
let sleep = args[1]
let sleeper = spawn process.command_argv(sleep, [sleep, "60"], same_group: true)?
fp"{root}/child".write_atomic(f"{sleeper.pid}")
defer { fp"{root}/cleanup".write_atomic("outer\n"); print "outer" }
fp"{root}/ready".write_atomic("ready")

if args[2] == "short" {
  let value = caught_spin(8)
  print $value
  exit 0
}
if args[2] == "deadline" {
  let value = within 750ms {
    caught_spin(1000000000000)
  }?
  fp"{root}/resumed".write("unexpected deadline completion")
  print $value
  exit 0
}
if args[2] in ["hard-nested", "hard-local"] {
  let value = if args[2] == "hard-local" { caught_overflow_local(9223372036854775807) } else { caught_overflow(9223372036854775807) }
  fp"{root}/resumed".write("unexpected arithmetic completion")
  print $value
  exit 0
}
let value = caught_spin(1000000000000)
fp"{root}/resumed".write("unexpected signal completion")
print f"unexpected completion: {value}"

pure caught_overflow(input: Int) -> Int {
  let start = inner.checked_inner(-1) ?? 0
  loops.increment_native(input + start)
}

pure caught_overflow_local(input: Int) -> Int {
  let start = inner.checked_inner(-1) ?? 0
  var result = input + start
  var offset = 0
  while offset < 1 {
    result += 1
    offset += 1
  }
  result
}
