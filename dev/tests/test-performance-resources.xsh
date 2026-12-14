use performance.resources

# A fake `/proc` and cgroup2 tree, as `test_resources.py` builds it: the
# process belongs to `/case` of a cgroup2 mount at `cgroup`, whose root also
# holds a `memory.peak` that a snapshot must never read.
type Tree = {root: Path, cgroup: Path, case_group: Path, proc_root: Path}

const PRESSURE = "some avg10=0.00 avg60=0.00 avg300=0.00 total=11\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=4\n"

const WORKERS: Map[Int] = {driver: 1, workers: 2}

proc tree(ctx: TestContext) [fs, error] -> Result[Tree, Error] {
  let root = ctx.temp_root
  let cgroup = fp"{root}/cgroup"
  let case_group = fp"{cgroup}/case"
  let proc_root = fp"{root}/proc"
  case_group.mkdir()
  fp"{proc_root}/self/ns".mkdir()
  fp"{proc_root}/self/ns/cgroup".write("")
  fp"{proc_root}/self/cgroup".write("0::/case\n")
  fp"{proc_root}/self/mountinfo".write(f"42 1 0:42 / {cgroup} rw - cgroup2 cgroup2 rw\n")
  fp"{proc_root}/self/status".write("VmRSS:\t8 kB\nVmHWM:\t12 kB\n")
  let values: Map[Str] = {
    "memory.peak": "65536",
    "memory.current": "32768",
    "memory.max": "4194304",
    "cgroup.pressure": "1",
    "memory.stat": "anon 16384\nfile 8192\nkernel 8192\n",
    "memory.events": "oom 0\noom_kill 0\noom_group_kill 0\n",
    "cpu.stat": "usage_usec 100\nuser_usec 60\nsystem_usec 40\nnr_periods 3\nnr_throttled 1\nthrottled_usec 7\n",
    "cpu.max": "200000 100000",
    "cpuset.cpus.effective": "0-3",
    "pids.current": "2",
    "pids.peak": "4",
    "cpu.pressure": PRESSURE,
    "memory.pressure": PRESSURE,
    "io.pressure": PRESSURE,
  }
  for {key, value} in values {
    fp"{case_group}/{key}".write(value)
  }
  fp"{cgroup}/memory.peak".write("999999")
  Tree(root:, cgroup:, case_group:, proc_root:)
}

proc window(
  before: resources.CgroupSnapshot,
  after: resources.CgroupSnapshot,
  scope: resources.GroupScope = .FreshCaseContainer,
) [error] -> Result[resources.CaseResources, Error] {
  resources.validate_case_window(before, after, declared_workers: WORKERS, scope:)
}

pure availability(value: Any) -> Str {
  if let problem is resources.Unavailable = value {
    f"{problem.availability}"
  } else {
    "available"
  }
}

pure reason(value: Any) -> Str {
  if let problem is resources.Unavailable = value {
    problem.reason
  } else {
    ""
  }
}

pure counters(value: resources.Counters) -> Map[Int] {
  if let values is Map[Int] = value {
    values
  } else {
    let empty: Map[Int] = {}
    empty
  }
}

pure with_counter(values: resources.Counters, name: Str, count: Int) -> Map[Int] {
  var result = counters(values)
  result[name] = count
  result
}

pure pressure_of(some: Int, full: Int) -> resources.Pressure {
  var totals: Map[Int] = {}
  totals["some"] = some
  totals["full"] = full
  var result: resources.Pressure = {name: totals for name in ["cpu", "memory", "io"]}
  result
}

# The rejection message of a window, or the empty text when it was accepted.
proc rejection(result: Result[resources.CaseResources, Error]) -> Str {
  match result {
    Ok(_) => ""
    Err(resources.ResourceWindowError.Invalid {message}) => message
    Err(failure) => f"unexpected: {failure.message}"
  }
}

test test_window_distinguishes_container_peak_observer_rss_and_counter_deltas [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  var events: Map[Int] = {}
  events["oom"] = 1
  events["oom_kill"] = 1
  events["oom_group_kill"] = 0
  var cpu_stat = with_counter(before.cpu_stat, "usage_usec", 175)
  cpu_stat["throttled_usec"] = 12
  cpu_stat["nr_throttled"] = 3
  let report = window(before, {
    ...before,
    memory_peak_bytes: 131072,
    cpu_stat: cpu_stat,
    memory_events: events,
    pressure: pressure_of(18, 6),
  })?
  assert report.memory_peak_sample_bytes == 131072
  assert report.observer_peak_rss_bytes == 12KiB
  assert report.cpu_usage_ns == 75000
  assert report.cpu_throttled_ns == 5000
  assert report.cpu_throttled_periods == 2
  let memory_pressure = counters(report.pressure_stall_us["memory"])
  assert memory_pressure["some"] == 7 and memory_pressure["full"] == 2
  assert counters(report.memory_events_delta)["oom_kill"] == 1
  assert report.violations == ["memory.events oom increased by 1", "memory.events oom_kill increased by 1"]
  assert report.observed_cgroup_tasks_peak == 4
  assert report.observed_cgroup_tasks_current == 2
  assert [f"{worker.name}={worker.count}" for worker in report.declared_workers] == ["driver=1", "workers=2"]
  assert report.telemetry_complete
  let encoded = json.decode(resources.case_json(report)?)?.require(Map[Any])?
  assert json.encode(encoded["declared_workers"])? == """[["driver",1],["workers",2]]"""
}

test test_missing_and_malformed_fields_never_become_zero_or_complete [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.case_group}/memory.peak".remove()
  fp"{fake.case_group}/cpu.pressure".remove()
  fp"{fake.case_group}/cpu.stat".write("usage_usec 1\nusage_usec 2\n")
  fp"{fake.case_group}/memory.events".write("oom -1\n")
  let report = window(before, resources.capture(fake.proc_root)?)?
  assert ! report.telemetry_complete
  assert availability(report.memory_peak_sample_bytes) == "unsupported"
  assert reason(report.memory_peak_sample_bytes) == "memory.peak: No such file or directory"
  assert availability(report.cpu_usage_ns) == "incomplete"
  assert availability(report.memory_events_delta) == "incomplete"
  assert availability(report.pressure_stall_us["cpu"]) == "unsupported"
}

test test_counter_names_must_be_ascii_whitespace_free_tokens [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  for counter_file in ["anón 1\n", "bad key 1\n"] {
    fp"{fake.case_group}/memory.stat".write(counter_file)
    let after = resources.capture(fake.proc_root)?
    assert availability(after.memory_stat) == "incomplete", counter_file
    assert ! window(before, after)?.telemetry_complete, counter_file
  }
}

test test_disabled_or_missing_cgroup_pressure_never_counts_zero_stalls [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.case_group}/cgroup.pressure".write("0")
  let disabled = resources.capture(fake.proc_root)?
  assert disabled.pressure_accounting_enabled == false
  assert availability(disabled.pressure["cpu"]) == "unsupported"
  let disabled_report = window(before, disabled)?
  assert availability(disabled_report.pressure_accounting_enabled) == "incomplete"
  assert ! disabled_report.telemetry_complete
  let stable_disabled = window(disabled, disabled)?
  assert availability(stable_disabled.pressure_accounting_enabled) == "unsupported"
  assert ! stable_disabled.telemetry_complete

  fp"{fake.case_group}/cgroup.pressure".remove()
  let missing = resources.capture(fake.proc_root)?
  assert availability(missing.pressure_accounting_enabled) == "unsupported"
  assert availability(missing.pressure["memory"]) == "unsupported"
  assert ! window(before, missing)?.telemetry_complete
}

# `test_resources.py` patched `_toggle` to answer true, then false. Here the
# snapshot's midpoint hook turns PSI accounting off between its two reads.
proc disable_pressure(proc_root: Path) [fs, env, error] {
  fp"{proc_root.parent()}/cgroup/case/cgroup.pressure".write("0")
}

test test_psi_accounting_change_during_capture_invalidates_its_totals [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let snapshot = resources.capture(fake.proc_root, midpoint: disable_pressure)?
  assert availability(snapshot.pressure_accounting_enabled) == "incomplete"
  assert snapshot.pressure.values() |> all { availability(.) != "available" }
}

test test_partial_psi_rows_are_incomplete [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.case_group}/cpu.pressure".write("some avg10=0.00 avg60=0.00 avg300=0.00 total=11\n")
  let after = resources.capture(fake.proc_root)?
  assert availability(after.pressure["cpu"]) == "incomplete"
  let report = window(before, after)?
  assert ! report.telemetry_complete
  assert availability(report.pressure_stall_us["cpu"]) == "incomplete"
}

test test_shared_group_peak_sample_does_not_claim_case_attribution [fs, process, env, error] { |ctx|
  let before = resources.capture(tree(ctx)?.proc_root)?
  let report = window(before, before, scope: .SharedContainer)?
  assert report.memory_peak_sample_bytes == 65536
  assert report.scope == .SharedContainer
  assert ! report.telemetry_complete
}

test test_mountinfo_maps_nested_membership_to_its_visible_subtree [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  fp"{fake.proc_root}/self/cgroup".write("0::/tenant/case\n")
  fp"{fake.proc_root}/self/mountinfo".write(f"42 1 0:42 /tenant {fake.cgroup} rw - cgroup2 cgroup2 rw\n")
  let snapshot = resources.capture(fake.proc_root)?
  if let identity is resources.CgroupIdentity = snapshot.identity {
    assert identity.membership == "/tenant/case"
  } else {
    assert false, "identity unavailable"
  }

  assert snapshot.memory_peak_bytes == 65536
}

test test_memory_localevents_prevents_subtree_event_attribution [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.proc_root}/self/mountinfo".write(f"42 1 0:42 / {fake.cgroup} rw - cgroup2 cgroup2 rw,memory_localevents\n")
  let local_events = resources.capture(fake.proc_root)?
  assert local_events.memory_events_hierarchical == false
  assert availability(local_events.memory_events) == "incomplete"
  let stable_report = window(local_events, local_events)?
  assert stable_report.memory_events_hierarchical == false
  assert availability(stable_report.memory_events_delta) != "available"
  assert ! stable_report.telemetry_complete
  let changed_report = window(before, local_events)?
  assert availability(changed_report.memory_events_hierarchical) == "incomplete"
  assert availability(changed_report.memory_events_delta) != "available"
}

# `test_resources.py` patched `_unified_membership` to answer `/case`, then
# `/other`. Here the midpoint hook moves the process to `/other`.
proc move_process(proc_root: Path) [fs, env, error] {
  fp"{proc_root}/self/cgroup".write("0::/other\n")
}

test test_membership_change_at_snapshot_end_invalidates_identity [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let snapshot = resources.capture(fake.proc_root, midpoint: move_process)?
  assert availability(snapshot.identity) == "incomplete"
  assert "membership changed" in reason(snapshot.identity)
}

test test_mountinfo_unescapes_mountpoint_spaces [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let mountpoint = fp"{fake.root}/cgroup mount"
  fp"{mountpoint}/case".mkdir()
  fp"{mountpoint}/case/memory.peak".write("123456")
  let encoded = mountpoint.display().replace(" ", with: "\\040")
  fp"{fake.proc_root}/self/mountinfo".write(f"43 1 0:43 / {encoded} rw - cgroup2 cgroup2 rw\n")
  assert resources.capture(fake.proc_root)?.memory_peak_bytes == 123456
}

test test_ambiguous_mounts_do_not_choose_a_cgroup_by_list_order [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let mountpoint = fp"{fake.root}/other cgroup"
  fp"{mountpoint}/case".mkdir()
  fp"{mountpoint}/case/memory.peak".write("123456")
  let first = fake.cgroup.display().replace(" ", with: "\\040")
  let second = mountpoint.display().replace(" ", with: "\\040")
  fp"{fake.proc_root}/self/mountinfo".write(
    f"42 1 0:42 / {first} rw - cgroup2 cgroup2 rw\n43 1 0:43 / {second} rw - cgroup2 cgroup2 rw\n",
  )
  let snapshot = resources.capture(fake.proc_root)?
  assert "ambiguous visible mounts" in reason(snapshot.identity)
  assert availability(snapshot.memory_peak_bytes) != "available"
}

test test_unmapped_membership_never_falls_back_to_mount_root_counters [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  fp"{fake.proc_root}/self/cgroup".write("0::/outside/case\n")
  fp"{fake.proc_root}/self/mountinfo".write(f"42 1 0:42 /tenant {fake.cgroup} rw - cgroup2 cgroup2 rw\n")
  let snapshot = resources.capture(fake.proc_root)?
  assert "outside visible cgroup2 mounts" in reason(snapshot.identity)
  assert availability(snapshot.memory_peak_bytes) != "available"
  let encoded = json.decode(resources.snapshot_json(snapshot)?)?.require(Map[Any])?
  assert json.encode(encoded["memory_peak_bytes"])? == json.encode(encoded["identity"])?
}

test test_absent_cgroup2_mount_is_unsupported [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  fp"{fake.proc_root}/self/mountinfo".write("24 1 0:1 / /proc rw - proc proc rw\n")
  let snapshot = resources.capture(fake.proc_root)?
  assert availability(snapshot.identity) == "unsupported"
  assert availability(snapshot.memory_peak_bytes) != "available"
}

test test_identity_and_cumulative_counter_changes_are_rejected [fs, process, env, error] { |ctx|
  let before = resources.capture(tree(ctx)?.proc_root)?
  let identity = if let value is resources.CgroupIdentity = before.identity {
    value
  } else {
    fail "the fake tree has an identity"
  }
  let changes: List[resources.CgroupSnapshot] = [
    {...before, identity: {...identity, inode: identity.inode + 1}},
    {...before, cpu_stat: with_counter(before.cpu_stat, "usage_usec", 1)},
    {...before, memory_peak_bytes: 1},
    {...before, observer_pid: before.observer_pid + 1},
    {...before, cpu_max: "100000 100000"},
    {...before, memory_max: "2097152"},
    {...before, cpuset_cpus_effective: "0-1"},
  ]
  let messages = [rejection(window(before, after)) for after in changes]
  assert messages == [
    "cgroup identity changed during the case",
    "cpu.stat: cumulative counter decreased",
    "container lifetime memory peak decreased",
    "observer process changed during the case",
    "container cpu_max changed during the case",
    "container memory_max changed during the case",
    "container cpuset_cpus_effective changed during the case",
  ]
}

test test_limits_and_required_fields_retain_unsupported_or_incomplete_status [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.case_group}/memory.max".write("unknown")
  fp"{fake.case_group}/cpu.max".write("0 100000")
  fp"{fake.case_group}/cpuset.cpus.effective".write("4-1")
  let malformed = resources.capture(fake.proc_root)?
  assert reason(malformed.cpuset_cpus_effective) == "cpuset.cpus.effective: malformed effective CPU set"
  assert ! window(before, malformed)?.telemetry_complete
  var reduced: Map[Int] = {}
  reduced["usage_usec"] = 100
  let report = window(before, {...before, cpu_stat: reduced})?
  assert availability(report.cpu_usage_ns) == "incomplete"
  assert ! report.telemetry_complete
}

test test_missing_oom_group_counter_cannot_be_reported_as_complete [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let before = resources.capture(fake.proc_root)?
  fp"{fake.case_group}/memory.events".write("oom 0\noom_kill 0\n")
  let report = window(before, resources.capture(fake.proc_root)?)?
  assert ! report.telemetry_complete
  assert availability(report.memory_events_delta) != "available"
}

test test_missing_pressure_category_is_incomplete [fs, process, env, error] { |ctx|
  let before = resources.capture(tree(ctx)?.proc_root)?
  var pressure: resources.Pressure = {}
  for {key, value} in before.pressure {
    pressure[key] = value when key != "io"
  }
  let report = window(before, {...before, pressure: pressure})?
  assert ! report.telemetry_complete
  assert availability(report.pressure_stall_us["io"]) != "available"
}

# The Python test also passed a scope string and a `True` count; the record
# types make both impossible here.
test test_controller_scope_and_worker_counts_are_required [fs, process, env, error] { |ctx|
  let before = resources.capture(tree(ctx)?.proc_root)?
  let empty: Map[Int] = {}
  let zero: Map[Int] = {worker: 0}
  let negative: Map[Int] = {worker: -1}
  var unnamed: Map[Int] = {}
  unnamed[""] = 1
  for workers in [empty, zero, negative, unnamed] {
    let result = resources.validate_case_window(before, before, declared_workers: workers, scope: .FreshCaseContainer)
    assert rejection(result) == "declared workers require names, nonnegative integer counts and at least one process"
  }
  let idle: Map[Int] = {driver: 1, workers: 0}
  let valid = resources.validate_case_window(before, before, declared_workers: idle, scope: .FreshCaseContainer)?
  assert [f"{worker.name}={worker.count}" for worker in valid.declared_workers] == ["driver=1", "workers=0"]
}

test test_real_proc_snapshot_never_reports_a_missing_file_as_zero [fs, process, env, error] {
  let snapshot = resources.capture_current_cgroup()?
  assert snapshot.observer_pid == process.current_pid()?
  if snapshot.identity is resources.Unavailable {
    assert availability(snapshot.memory_peak_bytes) != "available"
  }
}

# The kernel's counters are unsigned 64-bit; XSH integers are signed, so a
# value above the signed range must be reported incomplete, never as zero or
# a wrapped number.
test test_values_beyond_the_integer_range_are_incomplete_never_zero [fs, process, env, error] { |ctx|
  let fake = tree(ctx)?
  let huge = "9223372036854775808"
  fp"{fake.case_group}/memory.stat".write(f"anon {huge}\nfile 8192\n")
  fp"{fake.case_group}/cpu.pressure".write(f"some avg10=0.00 avg60=0.00 avg300=0.00 total={huge}\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=4\n")
  fp"{fake.proc_root}/self/status".write(f"VmRSS:\t{huge} kB\nVmHWM:\t12 kB\n")
  let snapshot = resources.capture(fake.proc_root)?
  assert availability(snapshot.memory_stat) == "incomplete"
  assert "64-bit" in reason(snapshot.memory_stat)
  assert availability(snapshot.pressure["cpu"]) == "incomplete"
  assert "64-bit" in reason(snapshot.pressure["cpu"])
  assert availability(snapshot.observer_rss_bytes) != "available"
  fp"{fake.case_group}/memory.peak".write(huge)
  fp"{fake.case_group}/cpu.max".write(f"{huge} 100000")
  fp"{fake.case_group}/cpuset.cpus.effective".write("0-99999999999999999999")
  let limits = resources.capture(fake.proc_root)?
  assert availability(limits.memory_peak_bytes) != "available"
  assert availability(limits.cpu_max) == "available"
  assert availability(limits.cpuset_cpus_effective) == "available"
  fp"{fake.case_group}/cpuset.cpus.effective".write("9223372036854775808-9223372036854775807")
  assert availability(resources.capture(fake.proc_root)?.cpuset_cpus_effective) != "available"
}
