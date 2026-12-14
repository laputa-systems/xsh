##! Compares the behavior and filesystem effects of two xsh binaries on the
##! frozen standard-library workloads.
##!
##!     xsh dev/performance/stdlib-port-parity.xsh -- --reference BIN --candidate BIN [--linux] [--out FILE]
##!
##! This replaces `python3 bench/stdlib-port/parity.py`. It exits 0 when every
##! workload matches, 1 when one differs or fails to run and 2 for a refused
##! command line; its self-test is `dev/tests/test-stdlib-port.xsh`.

use stdlib_parity as parity

on INT [io] { exit 130 }
on TERM [io] { exit 143 }
let here = process.script_path()?.resolve()?.parent()
exit parity.run_main(here.parent().parent(), args)?
