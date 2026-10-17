use core.lib.system_report_live as collector
use core.lib.system_report as model

test test_network_fixture_reports_unavailable_live_collection {
  let root = fs.tempdir()?
  defer root.close()
  let report = collector.collect_from_root(root, "fixture-arch", 4096, 100, "network", sensitive: true, include_local_mount_usage: false)?
  assert report.network.status.state == model.SectionUnsupported
  assert report.network.links == []
  assert report.network.routes == []
  assert report.network.rules == []
  let issues = report.issues |> where .section == "network" and .field == "section"
  assert issues.len() == 1
  assert issues[0].state == model.Unsupported
  assert issues[0].error_kind == "collector_not_implemented"
  assert issues[0].errno == null
  assert issues[0].detail.state == model.Unsupported
  assert issues[0].detail.value == null
  assert issues[0].detail.raw_bytes_base64 == null
}
