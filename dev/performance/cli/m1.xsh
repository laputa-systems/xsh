##! Milestone M1 entry: profile Laputa's parallel source fetch and judge the
##! profile. Run it from the XSH checkout:
##!
##!     xsh dev/performance/cli/m1.xsh -- --laputa-root ../laputa
##!
##! It prints the plain and profiled medians, the profile details when the
##! profile is faithful, each failure on stderr, and exits 1 when any check
##! fails or 2 for a refused command line.

use performance.m1

proc main(...argv: List[Str]) [fs, time, process, io, error] {
  let parsed = m1.parse_args(argv)
  if let Err(m1.UsageError.Help {..}) = parsed {
    io.write_stdout(m1.HELP)
    exit 0
  }

  if let Err(m1.UsageError.Invalid {message}) = parsed {
    io.write_stderr(m1.USAGE + f"m1.xsh: error: {message}\n")
    exit 2
  }

  let options = parsed?
  let xsh_root = (options.xsh_root ?? m1.checkout_root()?).resolve()?
  let xsh = options.xsh ?? f"{xsh_root}/target/verification/xsh"
  let xsht = options.xsht ?? f"{xsh_root}/target/verification/xsht"
  let measurement = m1.run_measurement(options.laputa_root.resolve()?, xsh_root, xsh, xsht, options.target, options.repeats)?
  let failures = m1.evaluate(measurement.plain, measurement.profiled, measurement.reports, measurement.expected)
  let last = measurement.reports[-1]
  let report: Any = if m1.is_object(last) { last } else { m1.empty_object() }
  let plain = m1.median([sample.seconds for sample in measurement.plain])
  let profiled = m1.median([sample.seconds for sample in measurement.profiled])
  let overhead = m1.signed_percent(profiled / plain - 1.0, 1)
  print f"plain median {plain.format(precision: 3)}s, profiled median {profiled.format(precision: 3)}s, overhead {overhead} over {options.repeats} interleaved pairs"
  if failures.is_empty() {
    for line in m1.report_details(report, 10) {
      print $line
    }
  }

  if options.json != null {
    let result = m1.M1Result(failures:, plain_s: plain, profiled_s: profiled, reports: measurement.reports, report:)
    options.json.write(json.encode(result)? + "\n")
  }

  for failure in failures {
    eprint f"M1 FAIL: {failure}"
  }

  print f"M1 profile: {if failures.is_empty() { "faithful" } else { "not faithful" }}"
  exit 1 unless failures.is_empty()
}
