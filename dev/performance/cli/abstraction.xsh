##! Abstraction costs entry: measure paired XSH abstraction costs and rank
##! execution ratios. Run it from the XSH checkout:
##!
##!     xsh dev/performance/cli/abstraction.xsh -- --repeats 7
##!
##! It prints the ranked pairs and, with contexts and instruction counts, each
##! context's gap against none, and exits 2 for a refused command line.

use performance.abstraction
use performance.m1

proc main(...argv: List[Str]) [fs, time, process, io, error] {
  let parsed = abstraction.parse_args(argv)
  if let Err(m1.UsageError.Help {..}) = parsed {
    io.write_stdout(abstraction.HELP)
    exit 0
  }

  if let Err(m1.UsageError.Invalid {message}) = parsed {
    io.write_stderr(abstraction.USAGE + f"abstraction.xsh: error: {message}\n")
    exit 2
  }

  let options = parsed?
  let root = m1.checkout_root()?
  let xsh = m1.absolute(options.xsh ?? f"{root}/target/verification/xsh")?
  let xsht = m1.absolute(options.xsht ?? f"{root}/target/verification/xsht")?
  let selection = abstraction.Selection(
    cases: options.cases,
    contexts: options.contexts,
    window_lock: options.window_lock,
    routes: options.routes,
    instructions: options.instructions,
  )
  let rows = abstraction.run_pairs(root, xsh, xsht, options.repeats, options.size, selection)?
  for line in abstraction.report_lines(rows, options.repeats, options.size, options.routes) {
    print $line
  }

  if options.json != null {
    options.json.write(json.encode(abstraction.json_value(rows), pretty: true)? + "\n")
  }
}
