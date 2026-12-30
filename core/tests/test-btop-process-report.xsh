use core.lib.btop_model as model
use core.lib.btop_process_report as report
use core.lib.btop_rates as rates
use core.lib.btop_source as source
use core.tests.support.btop as fixture

pure row(pid: Int, parent_pid: Int, start_ticks: Int, command: Str, cpu: rates.Rate, rss: Int?) -> model.ProcessRow {
  {
    pid: pid, parent_pid: parent_pid, start_ticks: start_ticks, thread_count: 1,
    uid: 1234, uid_state: model.Fresh, command: command,
    cpu_percent: cpu, cpu_percent_per_core: cpu, cpu_average_percent: cpu, rss_bytes: rss,
  }
}

test test_process_report_scopes_tree_and_omits_private_text {
  let cpu = rates.Rate(rates.Observed, 2.0)
  let rows = [
    row(10, 0, 100, "secret-root", cpu, 100),
    row(11, 10, 110, "secret-child --token=hidden", cpu, 20),
    row(12, 0, 120, "secret-unrelated", cpu, 99),
  ]
  let view = report.subtree(rows, 10, 100)?
  assert view.root_pid == 10
  assert view.processes.len() == 2
  assert view.processes[0].pid == 10 and view.processes[1].pid == 11
  assert view.processes[0].cpu_total.value == 4.0
  assert view.processes[0].rss_total_bytes == 120
  assert view.processes[1].parent_pid == 10
  let encoded = json.encode(view, pretty: false)?
  assert ! ("secret" in encoded)
  assert ! ("hidden" in encoded)
  assert ! ("command" in encoded)
  assert ! ("uid" in encoded)
}

test test_process_report_rejects_stale_or_ambiguous_root_identity {
  let cpu = rates.Rate(rates.Warming, null)
  let root = row(10, 0, 100, "private", cpu, null)
  assert report.subtree([root], 10, 101) is Err(_)
  assert report.subtree([root, root], 10, 100) is Err(_)
  assert report.subtree([], 10, 100) is Err(_)
}

test test_process_report_subtree_totals_preserve_unknowns_and_reset_depth {
  let observed = rates.Rate(rates.Observed, 1.0)
  let warming = rates.Rate(rates.Warming, null)
  let view = report.subtree([
    row(1, 0, 10, "parent", observed, 10),
    row(2, 1, 20, "root", observed, 20),
    row(3, 2, 30, "child", warming, null),
    row(4, 1, 40, "sibling", observed, 40),
  ], 2, 20)?
  assert view.processes.len() == 2
  assert view.processes[0].parent_pid == null and view.processes[0].depth == 0
  assert view.processes[1].parent_pid == 2 and view.processes[1].depth == 1
  assert view.processes[0].cpu_total.state == .Unavailable
  assert view.processes[0].rss_total_bytes == null
}

test test_process_report_omits_fixture_command_line_and_environment {
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_frame(bundle, "frame", 0, [
    {pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 2, uid: 1000},
  ])
  bundle.write(p"frame/proc/42/cmdline", "fixture-argv-private")
  bundle.write(p"frame/proc/42/environ", "fixture-environment-private")
  let root = bundle.open_root(p"frame")?
  defer root.close()
  let observation = source.capture(root, "fixture", 1000000000, 4096, 100)?
  let view = report.subtree(model.step(observation, null).processes, 42, 1000)?
  assert view.processes[0].rss_bytes == 8192
  let encoded = json.encode(view, pretty: false)?
  assert ! ("fixture-argv-private" in encoded)
  assert ! ("fixture-environment-private" in encoded)
  assert ! ("sample worker" in encoded)
}
