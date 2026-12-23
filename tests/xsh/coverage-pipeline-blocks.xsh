type PipelineCoverageFile = {
  file: Str,
  executable_line_numbers: List[Int],
  line_tests: Map[Str, List[Str]],
  fused_branch_points: Int,
}
type PipelineApiHit = {events: Int, tests: Int}
type PipelineCoverageReport = {
  source_coverage: List[PipelineCoverageFile],
  api_hits: Map[Str, PipelineApiHit],
}

test test_coverage_keeps_pipeline_value_block_reports_equal { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  let path = "tests/blocks.xsh"
  let fixture = r"""
test test_blocks {
  let values = range(4) |> map { |i| 1 + {
    i * 2
  } } |> collect()
  assert values == [1, 3, 5, 7]
  let kept = range(5) |> where { |i| {
    i + 1
  } > 2 } |> collect()
  assert kept == [2, 3, 4]
  let kept_bool = range(5) |> where { |i| {
    i > 1
  } } |> collect()
  assert kept_bool == [2, 3, 4]
  let booleans = range(4) |> map { |i| {
    i > 1
  } } |> collect()
  assert booleans == [false, false, true, true]
  let folded = range(4) |> fold(0) { |acc, i| acc + {
    i * 2
  } }
  assert folded == 12
}
"""
  fp"{root}/{path}".write(fixture)
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let reports = collect {
    for forced in [false, true] {
      let options = if forced {
        ["--force-frames", "--cov", "--api", "--cov-json", "report.json"]
      } else {
        ["--cov", "--api", "--cov-json", "report.json"]
      }
      let command = process.command_argv(tool, [tool, "test", @options], cwd: root, stdout:, stderr:)
      let status = process.run(command)?
      assert status.exited_with(0), stdout.read_text()? + stderr.read_text()?
      let report = json.read(fp"{root}/report.json")?.require(PipelineCoverageReport)?
      let files = [file for file in report.source_coverage if file.file == path]
      assert files.len() == 1, path
      let file = files[0]
      for marker in ["i * 2", "i + 1", "i > 1"] {
        let line = fixture.split(marker)[0].split("\n").len()
        assert line in file.executable_line_numbers, marker
        assert f"{line}" in file.line_tests, marker
      }
      let fold_line = fixture.split("acc + {")[0].split("\n").len() + 1
      assert fold_line in file.executable_line_numbers
      assert f"{fold_line}" in file.line_tests
      assert file.fused_branch_points == 0
      for api in ["stream.map", "stream.where"] {
        assert report.api_hits[api] == {events: 2, tests: 1}, api
      }
      assert report.api_hits["stream.fold"] == {events: 1, tests: 1}
      assert report.api_hits["stream.collect"] == {events: 4, tests: 1}
      yield json.encode({file: file, api_hits: report.api_hits})?
    }
  }
  assert reports[0] == reports[1]
}
