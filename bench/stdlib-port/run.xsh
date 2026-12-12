##! Paired reference/candidate benchmark for the embedded standard-library port.
##! Run it from the repository root:
##!
##!     xsh bench/stdlib-port/run.xsh -- --reference ABS --candidate ABS [--rounds N]
##!         [--workload NAME]... [--samples N] [--out PATH] [--observe] [--linux]
##!     xsh bench/stdlib-port/run.xsh -- --self-test
##!
##! It exits 1 for a regression or parity failure, 2 for an inconclusive result
##! without failures or a refused command line, and 0 otherwise.

use stdlib_port

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  exit stdlib_port.run_main(argv, stdlib_port.script_directory()?)?
}
