##! Runs one correctness case under the native campaign lease and reports it.
##!
##! `execute` captures SIGINT and SIGTERM, takes the native campaign lease of
##! the checkout (`final-performance.lock` shared, `native-suite.lock`
##! exclusive; no Cargo lease, because a case builds nothing), runs the
##! operation, and prints one verdict line. It returns the exit status:
##! 0 passed, 1 failed, 2 incomplete, 130 cancelled.
##!
##! This is the XSH port of `owned_case.py`. Python raised `SignalReceived`
##! from a handler; here a signal is captured and noticed before the lease is
##! taken, when the operation reports `OwnedError.SignalReceived` or
##! `InterruptedRun` (as `owned_containers.wait_for_owned_process` does), and
##! after the operation returns, so a signal is never lost but does not
##! interrupt an operation that does not poll.
use leases
use performance.owned_containers as owned

## Why a case did not pass. `WorkloadFailure` is a wrong result (exit 1).
## `ProcessCleanupUnresolved` is a child whose cleanup could not be proven,
## with its raw status (a negative signal number, as Python's returncode).
export error WorkloadError = WorkloadFailure(message: Str) | ProcessCleanupUnresolved(message: Str, child_status: Int?)

## One case, run while the lease is held. It returns the detail printed after
## `passed;`.
export type Operation = proc(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error]

# A pending SIGKILL ended the child; Python's `-signal.SIGKILL`.
const killed = -9

## The exit status for a child whose cleanup is unresolved: a child that
## failed on its own (a positive status, or a signal other than KILL) makes
## the case fail; an unknown status or a KILL that cleanup may have sent
## leaves it incomplete.
export pure cleanup_unresolved_status(child_status: Int?) -> Int {
  guard let status = child_status else { return 2 }
  return 1 when status > 0 or (status < 0 and status != killed)
  2
}

proc report_cancellation(label: Str, failure: Error?) [io, error] {
  print f"{label} cancelled"
  guard let cause = failure else { return }
  match cause {
    WorkloadError.ProcessCleanupUnresolved {message: message, child_status: _} => print f"Detail: {message}"
    owned.OwnedError.InterruptedRun {message: _, signum: _, cleanup: cleanup} => {
      if (cleanup.get("resolved") ?? false) != true {
        print f"Detail: owned cleanup unresolved: {json.encode(cleanup) ?? "{}"}"
      }
    }
    else => {}
  }
}

# The verdict and status for an operation's failure.
proc report_failure(label: Str, failure: Error) [io, error] -> Result[Int, Error] {
  match failure {
    WorkloadError.WorkloadFailure {message: message} => {
      print f"{label} failed: {message}"
      1
    }
    WorkloadError.ProcessCleanupUnresolved {message: message, child_status: status} => {
      let code = cleanup_unresolved_status(status)
      let verdict = if code == 1 { "failed" } else { "incomplete" }
      print f"{label} {verdict}: {message}"
      code
    }
    owned.OwnedError.SignalReceived {message: _, signum: _} => {
      report_cancellation(label, null)
      130
    }
    owned.OwnedError.InterruptedRun {message: _, signum: _, cleanup: _} => {
      report_cancellation(label, failure)
      130
    }
    else => {
      print f"{label} incomplete: {failure.message}"
      2
    }
  }
}

## Runs `operation` under the native lease of the checkout at `owner` and
## prints `LABEL passed; DETAIL`, `LABEL failed: ...`, `LABEL incomplete: ...`
## or `LABEL cancelled`. Returns 0, 1, 2 or 130. A lease that is busy or
## unsafe, and any other error, is incomplete.
export proc execute(label: Str, operation: Operation, owner: Path) [fs, process, time, env, io, error] -> Result[Int, Error] {
  let sysname = if let Ok(info) = system.uname() { info.sysname } else { "" }
  if sysname != "Linux" {
    print f"{label} incomplete: Linux process ownership is unavailable"
    return 2
  }

  match owned.pending_signal() {
    Ok(pending) => {
      guard pending == null else {
        report_cancellation(label, null)
        return 130
      }
    }
    Err(failure) => {
      print f"{label} incomplete: {failure.message}"
      return 2
    }
  }

  let lease = leases.native_lease(owner) ?? { |failure|
    print f"{label} incomplete: {failure.message}"
    return 2
  }
  let outcome = operation(lease)
  # A signal that arrived while the operation ran cancels the case, as the
  # Python handler's exception would have.
  if ! (unix.take_signals() ?? []).is_empty() {
    report_cancellation(label, if let Err(failure) = outcome { failure } else { null })
    return 130
  }

  match outcome {
    Ok(detail) => {
      print f"{label} passed; {detail}"
      0
    }
    Err(failure) => report_failure(label, failure)?,
  }
}
