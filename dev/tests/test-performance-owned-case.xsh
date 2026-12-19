use leases
use performance.owned_case

# Native port of the owned_case cases in dev/performance/test_core_cases.py
# and test_frontend_cases.py. `execute` captures SIGINT and SIGTERM for the
# rest of its process, so every call runs in its own xsh, against a
# throwaway checkout (a `.git` directory) whose lease files it creates.

const preamble = r"""use leases
use performance.owned_case
use performance.owned_containers as owned
let root = fp"{args[0]}"
proc root_of(lease: leases.NativeLease) -> Path {
  lease.native.parent().parent().parent().parent()
}
"""

proc expect_case(
  ctx: TestContext,
  name: Str,
  body: Str,
  stdout: List[Str],
) [fs, process, env, time, error, io] -> Result[Path, Error] {
  let root = fp"{ctx.temp_root}/{name}"
  fp"{root}/.git".mkdir()
  test.expect(
    ctx,
    preamble + body,
    status: 0,
    stdout:,
    args: [root],
    env: {XSH_MODULE_PATH: fp"{fs.cwd()?}/dev"},
    name:,
  )?
  Ok(root)
}

test test_cleanup_unresolved_status_keeps_the_child_verdict {
  let table: List[List[Int?]] = [[1, 1], [2, 1], [130, 1], [-9, 2], [-11, 1], [-15, 1], [null, 2]]
  for row in table {
    assert owned_case.cleanup_unresolved_status(row[0]) == row[1]
  }
}

test test_a_passing_case_holds_the_native_lease_and_takes_no_cargo_lease { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: lease ownership reads Linux process ownership from /proc"); return }
  let body = r"""proc operation(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  let busy = leases.native_lease(root_of(lease)) is Err(_)
  Ok(f"busy={busy} shared={lease.performance.shared} suite_shared={lease.suite.shared}")
}
print f"status {owned_case.execute("core-pipeline", operation, root)?}"
"""
  let root = expect_case(ctx, "passing", body, ["core-pipeline passed; busy=true shared=true suite_shared=false", "status 0"])?
  let infra = fp"{root}/.work/consolidation/infra"
  assert fp"{infra}/final-performance.lock".exists()? and fp"{infra}/native-suite.lock".exists()?
  let held = leases.native_lease(root)?
  assert held.performance.shared and ! held.suite.shared
}

test test_a_busy_lease_is_incomplete { |ctx|
  let body = r"""let held = leases.native_lease(root)?
proc operation(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  fail "the operation ran without the lease"
}
print f"status {owned_case.execute("core-wc", operation, root)?} {held.performance.shared} {held.suite.shared}"
"""
  let _ = expect_case(ctx, "busy", body, ["core-wc incomplete: ", "status 2 true false"])?
}

test test_failures_and_unresolved_cleanup_keep_their_verdicts { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: lease ownership reads Linux process ownership from /proc"); return }
  let body = r"""proc wrong(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  Err(owned_case.WorkloadError.WorkloadFailure(message: "stdout differs"))
}
proc broken(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  fail "fixture missing"
}
print f"wrong {owned_case.execute("core-sort", wrong, root)?}"
print f"broken {owned_case.execute("core-sort", broken, root)?}"
proc unresolved(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  let raw = fp"{root_of(lease)}/raw".read_text()?.parse_int()?
  Err(owned_case.WorkloadError.ProcessCleanupUnresolved(message: "cleanup unresolved", child_status: raw))
}
for raw in [1, 2, 130, -9, -11, -15] {
  fp"{root}/raw".write(f"{raw}")
  print f"raw {raw} {owned_case.execute("core-spawn", unresolved, root)?}"
}
proc unknown(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  Err(owned_case.WorkloadError.ProcessCleanupUnresolved(message: "cleanup unresolved", child_status: null))
}
print f"raw null {owned_case.execute("core-spawn", unknown, root)?}"
"""
  let expected = [
    "core-sort failed: stdout differs",
    "wrong 1",
    "core-sort incomplete: fixture missing",
    "broken 2",
    "core-spawn failed: cleanup unresolved",
    "core-spawn incomplete: cleanup unresolved",
    "raw 1 1",
    "raw 2 1",
    "raw 130 1",
    "raw -9 2",
    "raw -11 1",
    "raw -15 1",
    "raw null 2",
  ]
  let _ = expect_case(ctx, "verdicts", body, expected)?
}

test test_termination_during_the_operation_is_a_cancellation { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: lease ownership reads Linux process ownership from /proc"); return }
  let body = r"""proc terminated(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  process.kill(process.current_pid()?, signal: "TERM")?
  time.sleep(50ms)
  Ok("finished anyway")
}
proc reported(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  Err(owned.OwnedError.SignalReceived(message: "SIGTERM", signum: 15))
}
proc interrupted(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  let cleanup: Map[Any] = {resolved: false}
  Err(owned.OwnedError.InterruptedRun(message: "SIGINT", signum: 2, cleanup: cleanup))
}
print f"terminated {owned_case.execute("core-traversal", terminated, root)?}"
print f"reported {owned_case.execute("core-traversal", reported, root)?}"
print f"interrupted {owned_case.execute("core-traversal", interrupted, root)?}"
"""
  let expected = [
    "core-traversal cancelled",
    "terminated 130",
    "reported 130",
    "Detail: owned cleanup unresolved: {\"resolved\":false}",
    "interrupted 130",
  ]
  let _ = expect_case(ctx, "cancelled", body, expected)?
}

test test_a_signal_before_the_lease_cancels_without_taking_it { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: lease ownership reads Linux process ownership from /proc"); return }
  let body = r"""let _ = owned.install_signal_handlers()?
process.kill(process.current_pid()?, signal: "TERM")?
time.sleep(50ms)
proc operation(lease: leases.NativeLease) [fs, process, time, env, io, error] -> Result[Str, Error] {
  fail "the operation ran after the signal"
}
print f"status {owned_case.execute("frontend-check", operation, root)?}"
"""
  let root = expect_case(ctx, "early", body, ["frontend-check cancelled", "status 130"])?
  assert ! fp"{root}/.work".exists()?
}

# The entry the case drivers (core_trace, frontend_scenario) call: a label,
# an operation and the checkout that owns the lease, returning the status.
type Runner = proc(label: Str, operation: owned_case.Operation, owner: Path) [fs, process, time, env, io, error] -> Result[Int, Error]

test test_execute_is_the_case_driver_entry {
  let runner: Runner = owned_case.execute
  assert runner == owned_case.execute
}
