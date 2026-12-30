use core.lib.btop_model as model
use core.lib.btop_rates as rates
use core.lib.btop_render as renderer
use core.lib.btop_source as source
use core.lib.btop_ui as ui
use core.lib.system_report as report
use core.tests.support.btop as fixture

pure default_processes() -> List[fixture.ProcessFixture] {
  [{pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 16384, uid: 1000}]
}

test test_btop_lifetime_cpu_withholds_impossible_young_process_values {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frame", 0, [
    {pid: 42, start_ticks: 1000, cpu_ticks: 21, rss_pages: 1, uid: 1000},
  ])
  bundle.write(p"frame/proc/uptime", "10.10 1.00\n")
  let current = capture(bundle, p"frame", "young", 1000000000)?
  let impossible = model.step(current, null).processes[0].cpu_average_percent
  assert impossible.state == .Unavailable and impossible.value == null
  fixture.write_b3_frame(bundle, "frame", 0, [
    {pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 1, uid: 1000},
  ])
  bundle.write(p"frame/proc/uptime", "10.10 1.00\n")
  let possible = capture(bundle, p"frame", "young", 2000000000)?
  let measured = model.step(possible, null).processes[0].cpu_average_percent
  assert measured.state == .Observed
  assert (measured.value ?? 0.0) > 99.0 and (measured.value ?? 0.0) < 101.0
  bundle.write(p"frame/proc/uptime", "10.00 1.00\n")
  let early = capture(bundle, p"frame", "young", 3000000000)?
  assert model.step(early, null).processes[0].cpu_average_percent.state == .Invalid
  bundle.write(p"frame/proc/uptime", "10.10 1.00\n")
  bundle.write(p"frame/proc/stat", "cpu 100 0 50 850 0 0 0 0 0 0\n")
  let no_cores = capture(bundle, p"frame", "young", 4000000000)?
  assert model.step(no_cores, null).processes[0].cpu_average_percent.state == .Unavailable
}

proc capture(root: FsRoot, prefix: RelPath, source_id: Str, at_ns: Int) [fs, error] -> Result[model.Observation, Error] {
  let frame_root = root.open_root(prefix)?
  defer frame_root.close()
  source.capture(frame_root, source_id, at_ns, 4096, 100)
}

test test_btop_model_matches_the_independent_b3_monitor_oracle {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(
    bundle,
    "frames/000001",
    1,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 35, rss_pages: 16384, uid: 1000}],
  )
  let before = capture(bundle, p"frames/000000", "b3", 1000000000)?
  let current = capture(bundle, p"frames/000001", "b3", 2000000000)?
  let first = model.step(before, null)
  let next = model.step(current, before)

  assert first.cpu_percent.state == .Warming
  assert (first.cpu_cores |> map .utilization.state) == [rates.Warming, rates.Warming]
  assert first.network.rx_bytes_per_second.state == .Warming
  assert first.processes[0].cpu_percent.state == .Warming
  assert first.processes[0].cpu_percent_per_core.state == .Warming
  assert next.cpu_percent.value?.format(precision: 1) == "40.0"
  assert (next.cpu_cores |> map .id) == [0, 1]
  assert next.cpu_cores[0].utilization.value == 40.0
  assert next.cpu_cores[1].utilization.value == 40.0
  assert next.processes[0].cpu_percent.value?.format(precision: 1) == "12.5"
  assert next.processes[0].cpu_percent_per_core.value?.format(precision: 1) == "25.0"
  assert next.processes[0].rss_bytes == 67108864
  assert next.processes[0].uid == 1000
  assert next.memory.used_bytes.value == 805306368
  assert next.network.interface_name == "eth0"
  assert next.network.rx_bytes_per_second.value == 10240.0
  assert next.network.tx_bytes_per_second.value == 2048.0
  assert [interface.name for interface in next.network.interfaces] == ["eth0", "lo"]
  assert next.network.interfaces[0].rx_bytes_per_second.value == 10240.0
  assert next.network.interfaces[1].rx_bytes_per_second.value == 0.0
  assert next.memory.swap_total_state == .Absent
  assert next.memory.swap_used_bytes.state == .Unavailable
}

test test_btop_model_tracks_sparse_cpu_ids_and_hotplug_without_inheriting_history {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(bundle, "frames/000001", 1, default_processes())
  fixture.write_b3_frame(bundle, "frames/000002", 1, default_processes())
  fixture.write_b3_frame(bundle, "frames/000003", 1, default_processes())
  bundle.write(
    p"frames/000000/proc/stat",
    "cpu 100 0 50 850 0 0 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0 0 0\ncpu4 50 0 25 425 0 0 0 0 0 0\n",
  )
  bundle.write(
    p"frames/000001/proc/stat",
    "cpu 160 0 70 970 0 0 0 0 0 0\ncpu4 80 0 35 485 0 0 0 0 0 0\ncpu9 80 0 35 485 0 0 0 0 0 0\n",
  )
  bundle.write(
    p"frames/000002/proc/stat",
    "cpu 220 0 90 1090 0 0 0 0 0 0\ncpu0 30 0 15 455 0 0 0 0 0 0\ncpu4 110 0 45 545 0 0 0 0 0 0\ncpu9 110 0 45 545 0 0 0 0 0 0\n",
  )
  bundle.write(
    p"frames/000003/proc/stat",
    "cpu 280 0 110 1210 0 0 0 0 0 0\ncpu0 40 0 20 480 0 0 0 0 0 0\ncpu4 20 0 10 560 0 0 0 0 0 0\ncpu9 140 0 55 605 0 0 0 0 0 0\n",
  )
  let first = capture(bundle, p"frames/000000", "cpu-hotplug", 1000000000)?
  let second = capture(bundle, p"frames/000001", "cpu-hotplug", 2000000000)?
  let third = capture(bundle, p"frames/000002", "cpu-hotplug", 3000000000)?
  let fourth = capture(bundle, p"frames/000003", "cpu-hotplug", 4000000000)?
  let initial = model.step(first, null)
  let hotplug = model.step(second, first)
  assert (initial.cpu_cores |> map .id) == [0, 4]
  assert (hotplug.cpu_cores |> map .id) == [4, 9]
  assert hotplug.cpu_cores[0].utilization.state == .Observed
  assert hotplug.cpu_cores[1].utilization.state == .Warming

  let returned = model.step(third, second)
  assert (returned.cpu_cores |> map .id) == [0, 4, 9]
  assert returned.cpu_cores[0].utilization.state == .Warming
  assert returned.cpu_cores[1].utilization.state == .Observed

  let reset = model.step(fourth, third)
  assert reset.cpu_percent.state == .Observed
  assert reset.cpu_cores[0].utilization.state == .Observed
  assert reset.cpu_cores[1].utilization.state == .Reset
}

test test_btop_model_ranks_equal_process_rates_by_pid_and_tracks_lifetimes {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(
    bundle,
    "frames/000000",
    0,
    [
      {pid: 43, start_ticks: 2000, cpu_ticks: 20, rss_pages: 20, uid: 1000},
      {pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 10, uid: 1000},
    ],
  )
  fixture.write_b3_frame(
    bundle,
    "frames/000001",
    1,
    [
      {pid: 43, start_ticks: 2000, cpu_ticks: 45, rss_pages: 20, uid: 1000},
      {pid: 42, start_ticks: 1000, cpu_ticks: 35, rss_pages: 10, uid: 1000},
    ],
  )
  fixture.write_b3_frame(
    bundle,
    "frames/000002",
    1,
    [
      {pid: 44, start_ticks: 4000, cpu_ticks: 5, rss_pages: 5, uid: 1000},
      {pid: 42, start_ticks: 3000, cpu_ticks: 50, rss_pages: 10, uid: 1000},
    ],
  )
  let before = capture(bundle, p"frames/000000", "lifetime", 1000000000)?
  let current = capture(bundle, p"frames/000001", "lifetime", 2000000000)?
  let next = capture(bundle, p"frames/000002", "lifetime", 3000000000)?
  let stable = model.step(current, before)
  assert [row.pid for row in stable.processes] == [42, 43]
  assert stable.processes[0].cpu_percent.value == stable.processes[1].cpu_percent.value

  let changed = model.step(next, current)
  assert [row.pid for row in changed.processes] == [42, 44]
  assert changed.processes[0].cpu_percent.state == .Warming
  assert changed.processes[1].cpu_percent.state == .Warming
}

test test_btop_model_does_not_mix_source_identities_or_invalid_intervals {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(
    bundle,
    "frames/000001",
    1,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 35, rss_pages: 16384, uid: 1000}],
  )
  let before = capture(bundle, p"frames/000000", "first-source", 1000000000)?
  let next_source = capture(bundle, p"frames/000001", "second-source", 2000000000)?
  let changed_source = model.step(next_source, before)
  assert changed_source.cpu_percent.state == .Warming
  assert changed_source.network.rx_bytes_per_second.state == .Warming
  assert changed_source.processes[0].cpu_percent.state == .Warming

  let same_time = capture(bundle, p"frames/000001", "first-source", 1000000000)?
  let invalid = model.step(same_time, before)
  assert invalid.cpu_percent.state == .Invalid
  assert invalid.network.rx_bytes_per_second.state == .Invalid
  assert invalid.processes[0].cpu_percent.state == .Invalid

  let reversed_time = capture(bundle, p"frames/000001", "first-source", 999999999)?
  let reversed = model.step(reversed_time, before)
  assert reversed.cpu_percent.state == .Invalid
  assert reversed.network.rx_bytes_per_second.state == .Invalid
  assert reversed.processes[0].cpu_percent.state == .Invalid
}

test test_btop_model_marks_missed_samples_as_gaps_and_ignores_uptime_jumps_for_rates {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(
    bundle,
    "frames/000001",
    1,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 35, rss_pages: 16384, uid: 1000}],
  )
  let before = capture(bundle, p"frames/000000", "clock", 1000000000)?
  let current = capture(bundle, p"frames/000001", "clock", 2000000000)?
  let shifted_uptime: model.Observation = model.Observation(
    source_id: current.source_id,
    at_ns: current.at_ns,
    page_size_bytes: current.page_size_bytes,
    clock_ticks_per_second: current.clock_ticks_per_second,
    cpu: {...current.cpu, uptime: {state: report.Observed, seconds: 604800.0}},
    memory: current.memory,
    network: current.network,
    processes: current.processes,
    telemetry: current.telemetry,
    storage: current.storage,
  )

  let ordinary = model.step(current, before)
  let after_uptime_jump = model.step(shifted_uptime, before)
  assert after_uptime_jump.cpu_percent == ordinary.cpu_percent
  assert after_uptime_jump.network.rx_bytes_per_second == ordinary.network.rx_bytes_per_second
  assert after_uptime_jump.processes[0].cpu_percent == ordinary.processes[0].cpu_percent

  let gap = model.step(current, before, gap: true)
  assert gap.cpu_percent.state == .Gap and gap.cpu_percent.value == null
  assert gap.cpu_cores[0].utilization.state == .Gap
  assert gap.network.rx_bytes_per_second.state == .Gap
  assert gap.processes[0].cpu_percent.state == .Gap
}

test test_btop_network_name_changes_and_replacement_start_new_counter_epochs {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(bundle, "frames/000001", 1, default_processes())
  let before = capture(bundle, p"frames/000000", "net-epoch", 1000000000)?
  let previous = model.step(before, null)

  bundle.write(p"frames/000001/sys/class/net/eth0/ifindex", "3\n")
  let replaced = capture(bundle, p"frames/000001", "net-epoch", 2000000000)?
  let replacement = model.step(replaced, before)
  assert replacement.network.interface_name == "eth0"
  assert replacement.network.rx_bytes_per_second.state == .Warming

  bundle.write(
    p"frames/000001/proc/net/dev",
    "Inter-| Receive                                                | Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\nenp0: 1010240 100 0 0 0 0 0 0 502048 100 0 0 0 0 0 0\nlo: 64 1 0 0 0 0 0 0 64 1 0 0 0 0 0 0\n",
  )
  bundle.mkdir(p"frames/000001/sys/class/net/enp0", parents: true)
  bundle.write(p"frames/000001/sys/class/net/enp0/ifindex", "2\n")
  let renamed = capture(bundle, p"frames/000001", "net-epoch", 2000000000)?
  let rename_step = model.step(renamed, before)
  assert rename_step.network.interface_name == "enp0"
  assert rename_step.network.rx_bytes_per_second.state == .Warming

  bundle.write(
    p"frames/000001/proc/net/dev",
    "Inter-| Receive                                                | Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\neth0: 999999 100 0 0 0 0 0 0 499999 100 0 0 0 0 0 0\nlo: 64 1 0 0 0 0 0 0 64 1 0 0 0 0 0 0\n",
  )
  bundle.write(p"frames/000001/sys/class/net/eth0/ifindex", "2\n")
  let reset = capture(bundle, p"frames/000001", "net-epoch", 2000000000)?
  let reset_step = model.step(reset, before)
  assert reset_step.network.rx_bytes_per_second.state == .Reset
  assert previous.network.rx_bytes_per_second.state == .Warming

  var previous_observation = before
  for index in range(40) {
    let epoch = 10 + index
    bundle.write(p"frames/000001/sys/class/net/eth0/ifindex", f"{epoch}\n")
    let current = capture(bundle, p"frames/000001", "net-epoch", 3000000000 + index * 1000000000)?
    let current_model = model.step(current, previous_observation)
    assert current_model.network.rx_bytes_per_second.state == .Warming
    previous_observation = current
  }
}

test test_btop_process_uid_cache_expires_and_invalidates_on_exec_or_credentials {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(bundle, "frames/000001", 1, default_processes())
  let first = capture(bundle, p"frames/000000", "uid-cache", 1000000000)?
  let second = capture(bundle, p"frames/000001", "uid-cache", 2000000000)?
  let seeded = model.step_cached(first, null, model.empty_metadata_cache("uid-cache"))
  assert seeded.metadata.by_pid.len() == 1
  assert seeded.value.processes[0].uid_state == .Fresh

  let missing_uid: model.Observation = model.Observation(
    source_id: second.source_id,
    at_ns: second.at_ns,
    page_size_bytes: second.page_size_bytes,
    clock_ticks_per_second: second.clock_ticks_per_second,
    cpu: second.cpu,
    memory: second.memory,
    network: second.network,
    processes: {...second.processes, processes: [{...second.processes.processes[0], uid: null}]},
    telemetry: second.telemetry,
    storage: second.storage,
  )
  let stale = model.step_cached(missing_uid, first, seeded.metadata)
  assert stale.value.processes[0].uid == 1000
  assert stale.value.processes[0].uid_state == .Stale
  assert stale.metadata.by_pid.len() == 1
  let stale_screen = renderer.render_view(stale.value, ui.initial(stale.value, 1), 80, 24)?
  assert (stale_screen.lines |> join("\n")).find("~1000") != null

  let expired_input: model.Observation = model.Observation(
    source_id: missing_uid.source_id,
    at_ns: 6000000000,
    page_size_bytes: missing_uid.page_size_bytes,
    clock_ticks_per_second: missing_uid.clock_ticks_per_second,
    cpu: missing_uid.cpu,
    memory: missing_uid.memory,
    network: missing_uid.network,
    processes: missing_uid.processes,
    telemetry: missing_uid.telemetry,
    storage: missing_uid.storage,
  )
  let expired = model.step_cached(expired_input, missing_uid, stale.metadata)
  assert expired.value.processes[0].uid == null
  assert expired.value.processes[0].uid_state == .Unavailable
  assert expired.metadata.by_pid.is_empty()

  let changed_command: model.Observation = model.Observation(
    source_id: missing_uid.source_id,
    at_ns: 3000000000,
    page_size_bytes: missing_uid.page_size_bytes,
    clock_ticks_per_second: missing_uid.clock_ticks_per_second,
    cpu: missing_uid.cpu,
    memory: missing_uid.memory,
    network: missing_uid.network,
    processes: {...missing_uid.processes, processes: [{...missing_uid.processes.processes[0], command: "exec-worker"}]},
    telemetry: missing_uid.telemetry,
    storage: missing_uid.storage,
  )
  let after_exec = model.step_cached(changed_command, missing_uid, seeded.metadata)
  assert after_exec.value.processes[0].uid == null
  assert after_exec.value.processes[0].uid_state == .Unavailable
  assert after_exec.metadata.by_pid.is_empty()

  let changed_credentials: model.Observation = model.Observation(
    source_id: second.source_id,
    at_ns: 3000000000,
    page_size_bytes: second.page_size_bytes,
    clock_ticks_per_second: second.clock_ticks_per_second,
    cpu: second.cpu,
    memory: second.memory,
    network: second.network,
    processes: {...second.processes, processes: [{...second.processes.processes[0], uid: 2000}]},
    telemetry: second.telemetry,
    storage: second.storage,
  )
  let refreshed = model.step_cached(changed_credentials, first, seeded.metadata)
  assert refreshed.value.processes[0].uid == 2000
  assert refreshed.value.processes[0].uid_state == .Fresh
}

test test_btop_process_uid_cache_evicts_exits_and_pid_reuse {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frames/000000", 0, default_processes())
  fixture.write_b3_frame(bundle, "frames/000001", 1, default_processes())
  let first = capture(bundle, p"frames/000000", "uid-churn", 1000000000)?
  let seeded = model.step_cached(first, null, model.empty_metadata_cache("uid-churn"))

  let reused: model.Observation = model.Observation(
    source_id: first.source_id,
    at_ns: 2000000000,
    page_size_bytes: first.page_size_bytes,
    clock_ticks_per_second: first.clock_ticks_per_second,
    cpu: first.cpu,
    memory: first.memory,
    network: first.network,
    processes: {...first.processes, processes: [{...first.processes.processes[0], start_ticks: 9000, uid: null}]},
    telemetry: first.telemetry,
    storage: first.storage,
  )
  let reused_step = model.step_cached(reused, first, seeded.metadata)
  assert reused_step.value.processes[0].uid == null
  assert reused_step.value.processes[0].uid_state == .Unavailable
  assert reused_step.metadata.by_pid.is_empty()

  let exited: model.Observation = model.Observation(
    source_id: first.source_id,
    at_ns: 3000000000,
    page_size_bytes: first.page_size_bytes,
    clock_ticks_per_second: first.clock_ticks_per_second,
    cpu: first.cpu,
    memory: first.memory,
    network: first.network,
    processes: {...first.processes, processes: []},
    telemetry: first.telemetry,
    storage: first.storage,
  )
  let exited_step = model.step_cached(exited, first, seeded.metadata)
  assert exited_step.value.processes == []
  assert exited_step.metadata.by_pid.is_empty()

  var churn_cache = model.empty_metadata_cache("uid-churn")
  var churn_previous: model.Observation? = null
  for index in range(40) {
    let row = {pid: 100 + index, start_ticks: 1000 + index, cpu_ticks: index, rss_pages: 1, uid: 1000}
    let frame_path = fp"frames/churn-{index}".require(RelPath)?
    fixture.write_b3_frame(bundle, frame_path, 0, [row])
    let current = capture(bundle, frame_path, "uid-churn", 4000000000 + index * 1000000000)?
    let next = model.step_cached(current, churn_previous, churn_cache)
    assert next.metadata.by_pid.len() <= 1
    churn_cache = next.metadata
    churn_previous = current
  }
}
