##! The comparative runner of the consolidation workloads.
##!
##!     xsh dev/performance/consolidation-run.xsh -- --image IMAGE --xsh XSH ...
##!
##! This replaces `python3 bench/consolidation/run.py`: it checks that every
##! comparator produces the expected observable result and, with `--measure`,
##! times fresh processes in one pinned container image. `-h` lists the
##! options. The exit status is 0 for a run that passed, 2 for a refused command
##! line and 1 for any other failure; an interruption ends the run with 130 or
##! 143 after the process group of the running child is killed.

use consolidation_harness as harness

on INT [io] {
  exit 130
}

on TERM [io] {
  exit 143
}

exit harness.run_main(process.script_path()?.resolve()?.parent(), args)?
