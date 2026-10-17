use dev.system_report_check as report_checks

test test_collection_reduction_keeps_nonempty_unexpected_names {
  let candidate = """{"storage":{"devices":[{"name":"new-device","firmware":{"state":"absent","value":null},"io_counters":[]}]}}"""
  let compared = report_checks.compare_block_queue_sources(candidate, [], [])?
  assert compared.unexpected_names == ["new-device"]
  assert compared.candidate_count == 1
  assert compared.matched_count == 0
  assert ! compared.exact
}
