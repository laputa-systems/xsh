##! Times two xsh binaries against each other on the frozen standard-library
##! workloads, alternating them so that drift affects both sides equally.
##!
##!     xsh dev/performance/stdlib-port-run.xsh -- --reference BIN --candidate BIN [--rounds N] [--workload NAME]... [--samples N] [--observe] [--linux] [--out FILE]
##!
##! This replaces `python3 bench/stdlib-port/run.py`. The binaries must be named
##! by absolute path. It exits 0 when every workload passed, 1 when one failed
##! (without `--observe`) or differed (with it), and 2 for a refused command
##! line or an inconclusive result; its self-test is
##! `dev/tests/test-stdlib-port.xsh`.

use stdlib_run as run_stdlib

on INT [io] { exit 130 }
on TERM [io] { exit 143 }
let here = process.script_path()?.resolve()?.parent()
exit run_stdlib.run_main(here.parent().parent(), args)?
