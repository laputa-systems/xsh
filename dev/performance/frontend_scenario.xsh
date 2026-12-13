##! The frontend diagnostic scenario. Run it from anywhere:
##!
##!     xsh dev/performance/frontend_scenario.xsh -- --xsh XSH --xsht XSHT --scratch SCRATCH
##!
##! It holds the native campaign lease, writes the edit-tier frontend cases
##! below SCRATCH, and checks each case's frontend statistics, runtime output
##! and preparation phases with the given products. It prints one outcome line
##! and exits 0 when the cases passed, 1 when a check failed, 2 when the run
##! could not complete or the command line was refused, and 130 when INT or
##! TERM stopped it.

use performance.frontend_run as frontend

on TERM [io] {
  print f"{frontend.LABEL} cancelled"
  exit 130
}

on INT [io] {
  print f"{frontend.LABEL} cancelled"
  exit 130
}

let root = process.script_path()?.resolve()?.parent().parent().parent()
exit frontend.run_main(root, args)?
