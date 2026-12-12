##! Compares the behavior and persistent filesystem effects of every frozen
##! workload on two binaries. Run it from the repository root:
##!
##!     xsh bench/stdlib-port/parity.xsh -- --reference ABS --candidate ABS [--linux] [--out PATH]
##!     xsh bench/stdlib-port/parity.xsh -- --self-test
##!
##! It exits 1 when a workload differs, 2 for a refused command line and 0
##! otherwise.

use stdlib_port

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  exit stdlib_port.parity_main(argv, stdlib_port.script_directory()?)?
}
