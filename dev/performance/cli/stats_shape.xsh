##! Stats shape entry: compare record shapes against the runtime's stats
##! specialization. Run it from the XSH checkout:
##!
##!     xsh dev/performance/cli/stats_shape.xsh -- --repeats 7
##!
##! It prints each variant's CPU seconds and ratio and the verdict, and exits
##! 2 for a refused command line.

use performance.m1
use performance.stats_shape

proc main(...argv: List[Str]) [fs, time, process, io, error] {
  let parsed = stats_shape.parse_args(argv)
  if let Err(m1.UsageError.Help {..}) = parsed {
    io.write_stdout(stats_shape.HELP)
    exit 0
  }

  if let Err(m1.UsageError.Invalid {message}) = parsed {
    io.write_stderr(stats_shape.USAGE + f"stats_shape.xsh: error: {message}\n")
    exit 2
  }

  let options = parsed?
  let root = m1.checkout_root()?
  let xsh = m1.absolute(options.xsh ?? f"{root}/target/verification/xsh")?
  let xsht = m1.absolute(options.xsht ?? f"{root}/target/verification/xsht")?
  let result = stats_shape.run_comparison(root, xsh, xsht, options.repeats)?
  for line in stats_shape.report_lines(result, options.repeats) {
    print $line
  }

  if options.json != null {
    options.json.write(json.encode(stats_shape.json_value(result), pretty: true)? + "\n")
  }
}
