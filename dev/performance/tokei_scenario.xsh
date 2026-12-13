##! The Tokei correctness scenario on the pinned uutils Rust corpus. Run it
##! from inside the checkout:
##!
##!     xsh dev/performance/tokei_scenario.xsh -- --config FILE
##!
##! It prints the qualified result and exits 0, or prints why the scenario is
##! incomplete and exits 2; INT or TERM stop it with 128 plus the signal
##! number, after it removed the containers it started. The logic is in
##! `tokei_case.xsh`.

use performance.tokei_case

on TERM [io] {
  let _ = io.write_stderr(tokei_case.cancelled_text(15))
  exit 143
}

on INT [io] {
  let _ = io.write_stderr(tokei_case.cancelled_text(2))
  exit 130
}

proc main(...argv: List[Str]) [fs, net, process, io, time, env, error] {
  let adapter_root = process.script_path()?.resolve()?.parent().parent().parent()
  exit tokei_case.run_main(argv, tokei_case.default_runtime(adapter_root))?
}
