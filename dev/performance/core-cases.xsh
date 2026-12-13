##! Prepares one core workload case: its generated fixture tree below an
##! existing, resolved directory.
##!
##!     xsh dev/performance/core-cases.xsh -- --fixtures DIR --case NAME
##!
##! The case is `core-FAMILY-SHAPE` (see `dev/performance/core_cases.xsh`). It
##! exits 2 for a refused command line and 1 when the case cannot be prepared.

use performance.core_cases

let source_root = process.script_path()?.resolve()?.parent().parent().parent()
exit core_cases.run_main(args, source_root)?
