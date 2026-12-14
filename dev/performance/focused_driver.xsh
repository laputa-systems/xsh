##! The driver that a focused workload runs inside its container with the XSH
##! product under test:
##!
##!     XSH focused_driver.xsh -- WORK XSH SCRIPT [-- ARGS...]
##!
##! It brackets one run of `XSH SCRIPT ...` in `WORK` with two snapshots of the
##! container's cgroup, runs it with a fixed environment as the leader of its
##! own process group within 60 seconds (`frontend_run.invoke`), and prints one
##! JSON object: the `workload` row (status, timeout flag, base64 output and
##! error output, and the changes to `WORK`) and the `resource_diagnostics`
##! of the window. Diagnostics are never an error. A failure to run the
##! workload, or to snapshot the cgroup, prints its message to standard error
##! and exits 1.
##!
##! This replaces the Python driver of `dev/performance/focused.py`.

use performance.focused_diagnostics as diagnostics
use performance.fresh_source
use performance.frontend_run as frontend
use performance.resources

# How long the workload may run, in seconds.
const TIMEOUT_SECONDS = 60

# The workload's environment: a fixed search path and locale, `work` as its
# home and temporary directory, and fresh-source preparation.
pure environment(work: Path) -> Map[Str] {
  {
    PATH: "/usr/bin:/bin",
    LC_ALL: "C",
    LANG: "C",
    TZ: "UTC",
    HOME: work.display(),
    TMPDIR: work.display(),
    ...fresh_source.ENVIRONMENT,
  }
}

# A cgroup value that cannot be read is unavailable in the snapshot, and the
# diagnostic says so; only a snapshot that cannot be taken at all fails.
proc observe(argv: List[Str]) [fs, process, env, time, error, io] {
  guard argv.len() >= 2 else { fail "usage: focused_driver.xsh WORK XSH SCRIPT [-- ARGS...]" }
  let work = fp"{argv[0]}"
  let before = resources.capture_current_cgroup()?
  let row = frontend.invoke(argv[1..], work, environment(work), TIMEOUT_SECONDS)?
  let after = resources.capture_current_cgroup()?
  let workload = {
    status: row.status,
    timed_out: row.timed_out,
    stdout_base64: row.stdout.base64(),
    stderr_base64: row.stderr.base64(),
    effects: row.effects,
  }
  print (json.encode({workload: workload, resource_diagnostics: diagnostics.diagnostic(before, after)?})?)
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  match observe(argv) {
    Ok(_) => {}
    Err(failure) => {
      eprint $failure.message
      exit 1
    }
  }
}
