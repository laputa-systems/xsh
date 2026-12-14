##! The core command benchmark entry. Run it from the XSH checkout:
##!
##!     xsh dev/performance/cli/core_bench.xsh -- --xsh XSH [--case NAME]... [--repeats N] [--json RESULTS]
##!     xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --comparators [--case NAME]... [--repeats N]
##!         [--json RESULTS] [--source-root ROOT] [--window-lock FILE]
##!
##! Without `--comparators` it times the cases against their oracles and
##! prints one line per case. With them it compares XSH with the native
##! command and standard-library Python and prints the result as JSON. See
##! `performance.core_bench`. It exits 0 after a complete measurement, 1 when a
##! measurement failed, 2 for a refused command line, and 128 plus the number
##! of a handled signal (INT 130, TERM 143, HUP 129, QUIT 131) after it has
##! removed its temporary work.

use performance.core_bench

on INT [io] {
  eprint "measurement interrupted; temporary work was removed"
  exit 130
}

on TERM [io] {
  eprint "measurement interrupted; temporary work was removed"
  exit 143
}

on HUP [io] {
  eprint "measurement interrupted; temporary work was removed"
  exit 129
}

on QUIT [io] {
  eprint "measurement interrupted; temporary work was removed"
  exit 131
}

proc main(...argv: List[Str]) [fs, process, env, time, io, error] {
  let root = process.script_path()?.resolve()?.parent().parent().parent().parent()
  exit core_bench.command_line(root, argv)?
}
