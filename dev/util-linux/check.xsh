##! The util-linux acceptance adapter. Run it from inside the checkout:
##!
##!     xsh dev/util-linux/check.xsh -- inventory --check
##!     xsh dev/util-linux/check.xsh -- harness --self-test
##!     xsh dev/util-linux/check.xsh -- qualify-runtime --products DIR
##!     xsh dev/util-linux/check.xsh -- source --check PATH...
##!     xsh dev/util-linux/check.xsh -- parity (--command NAME | --commands A,B | --all) [--case NAME] [--require-positive-boundaries]
##!
##! It exits 1 when a check fails, 2 for a refused command line, 75 when
##! another run holds a lease, and 128 plus the signal number when INT or TERM
##! stops it, after it removed the containers it started.

use util_linux

on TERM [io] {
  let _ = io.write_stderr(util_linux.cancelled_line(15))
  exit 143
}

on INT [io] {
  let _ = io.write_stderr(util_linux.cancelled_line(2))
  exit 130
}

proc main(...argv: List[Str]) [fs, process, io, time, env, error] {
  exit util_linux.run_main(argv)?
}
