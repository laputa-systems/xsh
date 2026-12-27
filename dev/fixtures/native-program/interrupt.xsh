##! Enter a native-admissible loop with both an outer defer and an owned child.

use spin as loops

let root = fp"{args[0]}"
let sleep = args[1]
let sleeper = spawn process.command_argv(sleep, [sleep, "60"], same_group: true)?
fp"{root}/child".write_atomic(f"{sleeper.pid}")
defer { fp"{root}/cleanup".write_atomic("outer\n"); print "outer" }
fp"{root}/ready".write_atomic("ready")
let action = args[2]
if action == "short" { let sample = loops.spin(8); print $sample; exit 0 }
if action == "overflow_scalar" { let sample = loops.increment(9223372036854775807); print $sample; exit 0 }
if action == "overflow" { let sample = loops.increment_native(9223372036854775807); print $sample; exit 0 }
let value = loops.spin_outer(1000000000000)
print f"unexpected completion: {value}"
