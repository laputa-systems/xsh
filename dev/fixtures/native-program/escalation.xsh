##! Interrupt a native-admissible loop, then escalate while the first hook is active.

use spin as loops

let root = fp"{args[0]}"
let sleep = args[1]
let sleeper = spawn process.command_argv(sleep, [sleep, "60"], same_group: true)?
fp"{root}/child".write_atomic(f"{sleeper.pid}")
defer { fp"{root}/cleanup".write_atomic("outer\n"); print "outer" }

on TERM [fs, time, error] {
  fp"{root}/hooks".write_atomic("term\n"); print "term-hook"
  fp"{root}/hook-ready".write_atomic("ready")
  while true { time.sleep(10ms) }
}

on INT [fs, error] { fp"{root}/hooks".write_atomic("unexpected-int\n"); print "unexpected-int" }

fp"{root}/ready".write_atomic("ready")
if args[2] == "nested" { let sample = loops.nested_spin(1000000000000); print $sample; exit 0 }
let value = loops.spin(1000000000000)
print f"unexpected completion: {value}"
