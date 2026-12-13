##! Inventories the tracked XSH sources of one or more Git repositories and
##! writes the census report as JSON:
##!
##!     xsh dev/performance/cli/census.xsh -- --repo . [--repo PATH ...] --json .work/tmp/census.json
##!
##! It prints the counts by repository, role and status, then the totals. It
##! exits 1 when a file matches no role rule, 2 for a refused command line or
##! a failed scan.

use performance.census

proc main(...argv: List[Str]) [fs, env, io, process, error] {
  let options = census.parse_args(argv) ?? { |refused|
    eprint f"{census.USAGE}\ncensus.xsh: error: {refused.message}"
    exit 2
  }
  if options.help {
    io.write_stdout(census.HELP)
    exit 0
  }

  let written = try {
    let report = census.census(options.repos)?
    let target = options.json ?? p"census.json"
    target.write(json.encode(report, pretty: true)? + "\n")
    report
  }
  let report = written ?? { |error|
    eprint f"census: {error.message}"
    exit 2
  }
  for line in census.summary_lines(report) {
    print $line
  }

  exit 1 when report.summary.unclassified > 0
}
