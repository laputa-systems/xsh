##! Prepares a checksummed comparator overlay without changing
##! `Dockerfile.test`.
##!
##!     xsh dev/performance/consolidation-prepare.xsh -- [--arch amd64|arm64] [--base-image IMAGE] [--tag TAG] [--build] DESTINATION
##!
##! This replaces `python3 bench/consolidation/prepare.py`. It exits 2 for a
##! refused command line and 1 when the overlay cannot be prepared.

use consolidation_prepare as prepare

on INT [io] { exit 130 }
on TERM [io] { exit 143 }
let here = process.script_path()?.resolve()?.parent()
exit prepare.run_main(fp"{here.parent().parent()}/bench/consolidation", applet.current_exe()?, args)?
