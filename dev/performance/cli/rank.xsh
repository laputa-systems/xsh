##! Ranks recorded native or Cargo test timings; the command line of
##! `performance.rank`.
##!
##!     xsh dev/performance/cli/rank.xsh -- [--limit N] [--json FILE] [--label TEXT] EVENTS...

use performance.rank

proc main(...argv: List[Str]) [fs, io, process, net, error] {
  let outcome = rank.cli_main(argv)
  io.write_stdout(outcome.stdout)
  io.write_stderr(outcome.stderr)
  exit outcome.status
}
