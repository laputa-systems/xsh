##! The core trace diagnostic. Run it from anywhere:
##!
##!     xsh dev/performance/core_trace.xsh -- --xsht XSHT --scratch SCRATCH [--case NAME]
##!
##! It holds the native campaign lease, runs the workload NAME (by default
##! `core-pipeline-small`) under `xsht trace --syscalls` below SCRATCH, and
##! checks the exact output, the cleanup and the helper trace. It prints one
##! outcome line and exits 0 when the case passed, 1 when a check failed, 2
##! when the run could not complete or the command line was refused, and 130
##! when a signal stopped it.
##!
##! The diagnostic needs Linux: elsewhere it reports the run as incomplete.
##! A signal that arrives while the traced child runs takes effect when the
##! child ends, at the latest after its 60 second limit.

use leases
use performance.cli_options as options
use performance.core_trace_run as trace
use performance.owned_case

let root = process.script_path()?.resolve()?.parent().parent().parent()

let request = trace.parse_request(args) ?? { |refusal|
  match refusal {
    options.Refusal.Help {..} => {
      io.write_stdout(trace.HELP)
      exit 0
    }
    options.Refusal.Invalid {message} => {
      io.write_stderr(f"{trace.USAGE}{trace.PROGRAM}: error: {message}\n")
      exit 2
    }
    else => {
      io.write_stderr(f"{trace.USAGE}{trace.PROGRAM}: error: {refusal.message}\n")
      exit 2
    }
  }
}

proc operation(lease: leases.NativeLease) [fs, net, process, env, time, error, io] -> Result[Str, Error] {
  trace.detail(request, root, lease)
}

exit owned_case.execute(trace.LABEL, operation, root)?
