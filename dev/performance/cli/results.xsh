##! Reconciles a test runner's events with its selected cases, lists the
##! tests of a Cargo discovery stream, or prints the rendered messages of a
##! Cargo build's JSON output:
##!
##!     xsh dev/performance/cli/results.xsh -- --runner xsht --events FILE --cases-json FILE --child-status N [--outside-lane N]
##!     xsh dev/performance/cli/results.xsh -- --runner cargo --events FILE --discover-cargo
##!     xsh dev/performance/cli/results.xsh -- --runner cargo --events FILE --cargo-diagnostics
##!
##! It writes what `dev/performance/results.py` wrote and exits as it did:
##! with the reconciled status, 2 for a refused command line or an
##! unreadable or invalid input, and 1 or 130 when the runner failed or was
##! cancelled and its results cannot be read.

use performance.results

proc main(...argv: List[Str]) [fs, io, process, net, error] {
  let outcome = results.cli_main(argv)
  io.write_stdout(outcome.stdout)
  io.write_stderr(outcome.stderr)
  exit outcome.status
}
