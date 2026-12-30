use lib.workload_trace
use support.requires

const TRACING = p"/sys/kernel/tracing"
const TRACED = ["execve", "openat", "close", "read", "write", "writev"]

test test_workload_trace_private_counts { |ctx|
  requires.linux_kernel("syscall census requires Linux")
  let secret = "trace-private-value"
  let noisy = "/bin/true; printf %s \"$1\"; printf %s \"$1\" >&2; exit 7"
  let counted = traced(ctx, ["/bin/sh", "-c", noisy, "sh", secret], 0)?
  let report = json.decode(counted.stdout)?.require(workload_trace.Summary)?
  assert report.exit_code == 7
  assert report.calls.execve == 2
  assert report.calls.write + report.calls.writev >= 2
  let expired = traced(ctx, ["/bin/sh", "-c", noisy.replace("exit 7", with: "exec /bin/sleep 30"), "sh", secret], 3)?
  let unstarted = traced(ctx, ["/no/such/program", secret], 3)?
  for output in [counted, expired, unstarted] {
    assert secret not in output.stdout and secret not in output.stderr
  }
}

# Everything a script shows of tracing `argv`, its rendered failure included.
proc traced(ctx: TestContext, argv: List[Str], status: Int) [fs, process, error] {
  test.expect(ctx, r"""use lib.workload_trace
print (json.encode(workload_trace.owned(args, 1s)?)?)
""", status:, args: argv)?
}

# Counts, for `root` and its descendants, the successful calls the kernel
# reported after `root` started its program. `trace` is in time order.
pure kernel_counts(trace: List[Str], root: Int) -> Map[Int] {
  let origin = rx"-([0-9]+) +\[[0-9]+\]"
  let forked = rx" sched_process_fork: .* child_pid=([0-9]+)$"
  let returned = rx" sys_([a-z]+) -> "
  var members: Set[Int] = set.empty()
  var totals: Map[Int] = {name: 0 for name in TRACED}
  for line in trace {
    let from = origin.captures(line)
    continue when from.is_empty()
    let pid = from[1].parse_int() ?? 0
    let call = returned.captures(line)
    if pid == root and (call.get(1) ?? "") == "execve" { members = members.add(root) }
    continue when pid not in members
    let child = forked.captures(line)
    if ! child.is_empty() { members = members.add(child[1].parse_int() ?? 0) }
    if ! call.is_empty() { totals[call[1]] = totals[call[1]] + 1 }
  }
  totals
}

test test_workload_trace_agrees_with_kernel_events { |ctx|
  requires.linux_kernel("syscall census requires Linux")
  let events = fp"{TRACING}/instances/xsh-census-{process.current_pid()?}"
  if events.mkdir(parents: false) is Err(_) { test.skip("this host does not let the caller trace its kernel"); return }
  defer events.remove_dir()
  fp"{events}/buffer_size_kb".write("4096")
  for name in TRACED {
    fp"{events}/events/syscalls/sys_exit_{name}/filter".write("ret >= 0")
    fp"{events}/events/syscalls/sys_exit_{name}/enable".write("1")
  }
  fp"{events}/events/sched/sched_process_fork/enable".write("1")

  let marker = test.temp_path(ctx, name: "root")
  let script = r"""printf '%s\n' $$ >"$1"; /bin/true; /bin/true; true 2>&- </no/such/file; exec dd if=/dev/zero of=/dev/null bs=1 count=100 status=none"""
  let report = workload_trace.owned(["/bin/sh", "-c", script, "sh", marker.display()], 10s)?
  fp"{events}/tracing_on".write("0")

  assert report.exit_code == 0
  assert report.calls.execve == 4
  assert report.calls.write + report.calls.writev == 101, json.encode(report)?
  assert report.calls.read >= 100
  for entry in fs.children(fp"{events}/per_cpu")? {
    let losses = [line for line in fp"{entry.path}/stats".read_lines()? if line.starts_with("overrun: ") or line.starts_with("dropped events: ")]
    assert losses == ["overrun: 0", "dropped events: 0"], losses.join(", ")
  }
  let counted = kernel_counts(fp"{events}/trace".read_lines()?, marker.read_text()?.trim() as Int)
  assert json.encode(counted)? == json.encode(report.calls)?
}

test test_workload_trace_refuses_invalid_plans {
  requires.linux_kernel("syscall census requires Linux")
  assert workload_trace.owned([], 5s) is Err(_)
  assert workload_trace.owned(["-p", "1"], 5s) is Err(_)
  assert workload_trace.owned(["/bin/true"], 0s) is Err(_)
  assert workload_trace.owned(["/bin/true"], 11s) is Err(_)
  assert workload_trace.owned(["/no/such/program"], 5s) is Err(workload_trace.TraceError.LaunchFailed {..})
  assert workload_trace.owned(["/etc/passwd"], 5s) is Err(workload_trace.TraceError.LaunchFailed {..})
}

test test_workload_trace_deadline_cleans_up { |ctx|
  requires.linux_kernel("syscall census requires Linux")
  let marker = test.temp_path(ctx, name: "started")
  let script = "printf '%s\\n' $$ \"$PWD\" > \"$1\"; exec /bin/sleep 30"
  assert workload_trace.owned(["/bin/sh", "-c", script, "sh", marker.display()], 1s) is Err(is Timeout)
  let started = marker.read_lines()?
  let pid = started[0] as Int
  wait until process.kill(pid, signal: "0") is Err(_) within 5s every 10ms
  assert !fp"{started[1]}".parent().exists()?
}

test test_workload_trace_requires_tracer { |ctx|
  requires.linux_kernel("syscall census requires Linux")
  let empty = test.temp_dir(ctx, name: "empty")?
  env ({PATH: empty}) {
    assert workload_trace.owned(["/bin/true"], 1s) is Err(is NotFound)
  }
}

test test_workload_trace_summary_contract {
  let border = "--------- ----------------"
  let header = ["    calls syscall", border]
  let footer = [border, "        3 total"]
  let valid = [@header, "        1 execve", "        2 write", @footer]
  let table = valid.join("\n")
  let counts = workload_trace.counts(bytes.from_text(table))?
  let padded = " ".repeat(1024 - table.byte_len())? + table
  assert workload_trace.counts(bytes.from_text(padded))? == counts
  assert workload_trace.counts(bytes.from_text(" " + padded)) is Err(_)
  assert counts.execve == 1 and counts.write == 2 and counts.close == 0
  let families = [@header, "1 execve", "2 openat", "3 close", "4 read", "5 write", "6 writev", border, "21 total"]
  assert workload_trace.counts(bytes.from_text(families.join("\n")))? == workload_trace.Counts(execve: 1, openat: 2, close: 3, read: 4, write: 5, writev: 6)
  for rows in [
    [@header, "1 execve"],
    [@header, "1 execve", @footer],
    [@header, "1 execve", "2 execve", @footer],
    [@header, "1 execve", "2 unknown", @footer],
    [@header, "1 execve", "2 write buffer", @footer],
    [@header, "3 read", @footer],
    [@header, "4 execve", "-1 write", @footer],
    [@header, "1 execve", "9223372036854775807 write", @footer],
  ] {
    assert workload_trace.counts(bytes.from_text(rows.join("\n"))) is Err(_)
  }
}
