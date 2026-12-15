use tooling.coverage_report

test test_shared_api_report_preserves_each_heading_and_exact_ellipsis_boundary {
  for count in [79, 80, 81] {
    let data = coverage_report.ApiReport(totals: [], uncovered: [f"api.{index}" for index in range(count)], covered: [])
    let native_rows = coverage_report.render_api(data, true)
    let blended = coverage_report.render_api(data, false)
    assert "APIs covered by tests" in native_rows
    assert "APIs covered by examples/tests" in blended
    assert "  ..." in native_rows == (count >= 80)
    assert "  ..." in blended == (count > 80)
    assert "  api.79" in native_rows == (count >= 80)
    assert ! ("  api.80" in native_rows)
  }
}

test test_native_coverage_report_source_rows_keep_basis_and_order {
  let api = coverage_report.ApiReport(totals: [coverage_report.ApiTotal(group: "core", covered: 1, total: 2)], uncovered: [], covered: [coverage_report.ApiCount("a", 1)])
  let first = coverage_report.SourceFile(file: "z", basis: "lines", category: "root", executable_lines: 6, covered_lines: 3, total_procs: 0, covered_procs: 0)
  let second = coverage_report.SourceFile(file: "x", basis: "ast", category: "root", executable_lines: 2, covered_lines: 1, total_procs: 2, covered_procs: 1)
  let data = coverage_report.NativeReport(complete: 1, incomplete: 0, missing: 1, observed: 2, files: [second, first], unavailable: ["gone"], api:)
  let rendered = coverage_report.render_native(data)
  let rows = rendered.lines()
  assert "source lines (ast): 1/2 (50.0%)" in rows
  assert "source lines (lines): 3/6 (50.0%)" in rows
  assert ! ("source lines: 4/8 (50.0%)" in rows)
  assert (rendered.find("  z ") ?? -1) < (rendered.find("  x ") ?? -1)
  assert "  gone (unreadable)" in rows
  assert rendered.ends_with("APIs covered by tests\n  a: 1\n")
}
