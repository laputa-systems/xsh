##! The focused workload adapter. Run it from inside the checkout:
##!
##!     xsh dev/performance/focused.xsh -- --config FILE --case NAME
##!
##! It qualifies one frozen workload in an offline container with the XSH
##! product the config names, under the native campaign lease, and publishes
##! the report the config names. It prints the qualified result and exits 0,
##! prints that the workload gave a wrong result and exits 1, or prints why the
##! run is incomplete and exits 2; INT or TERM stop it with 128 plus the signal
##! number, after it removed the container it started. The logic is in
##! `focused_case.xsh`, which replaces `python3 -m dev.performance.focused`.

use performance.focused_case as focused

on TERM [io] {
  let _ = io.write_stderr(focused.cancelled_text("SIGTERM"))
  exit 143
}

on INT [io] {
  let _ = io.write_stderr(focused.cancelled_text("SIGINT"))
  exit 130
}

proc main(...argv: List[Str]) [fs, process, io, time, env, error] {
  let adapter_root = process.script_path()?.resolve()?.parent().parent().parent()
  exit focused.run_main(argv, focused.default_runtime(adapter_root))?
}
