type Decision = {kind: Str, start_offset: Int, arms: Map[Str, Int]}
type Coverage = {
  file: Str,
  branches: List[Decision],
  executable_line_numbers: List[Int],
  line_tests: Map[Str, List[Str]],
  fused_branch_points: Int,
}
type Totals = {fused_branch_points: Int}
type Basis = {ast: Totals}
type Report = {source_coverage: List[Coverage], source_totals_by_basis: Basis}
type Sample = {source: Str, file: Coverage, ast_fused: Int}

proc coverage(ctx: TestContext, name: Str) -> Result[Sample] {
  let source = fp"{ctx.file.parent()}/../../crates/xsht/tests/fixtures/coverage/{name}.xsh".read_text()?
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  let path = f"tests/{name}.xsh"
  fp"{root}/{path}".write(source)
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let command = process.command_argv(tool, [tool, "test", "--cov-json", "report.json"], cwd: root, stdout: out, stderr: err)
  let status = process.run(command)?
  assert status.exited_with(0), out.read_text()? + err.read_text()?
  let report = json.read(fp"{root}/report.json")?.require(Report)?
  let files = [file for file in report.source_coverage if file.file == path]
  assert files.len() == 1, path
  Ok({source, file: files[0], ast_fused: report.source_totals_by_basis.ast.fused_branch_points})
}

proc arms_at(sample: Sample, kind: Str, marker: Str, advance = 0) -> Result[Map[Str, Int]] {
  let offset = sample.source.find(marker)
  assert offset != null, marker
  let rows = [row for row in sample.file.branches if row.kind == kind and row.start_offset == offset + advance]
  assert rows.len() == 1, marker
  Ok(rows[0].arms)
}

test test_coverage_reports_match_loop_and_assertion_decisions { |ctx|
  let sample = coverage(ctx, "branches")?
  let matched = arms_at(sample, "match", "match s")?
  assert matched["arm:0"] == 0
  assert matched["arm:1"] == 1
  assert matched["arm:2"] == 0
  let condition = arms_at(sample, "loop", "n < 2")?
  assert condition["true"] == 2
  assert condition["false"] == 1
  assert arms_at(sample, "bool", "false or")?["false"] == 1
  assert arms_at(sample, "bool", "or true", advance: 3)?["true"] == 1
}

test test_coverage_reports_fused_line_scan_decisions { |ctx|
  let sample = coverage(ctx, "scan-lines")?
  let file = sample.file
  for kind in ["if", "loop"] {
    let rows = [row for row in file.branches if row.kind == kind]
    assert rows.len() == 1, kind
    let arms = rows[0].arms
    assert arms["fused"] == 1
    let ordinary = if kind == "if" { ["arm:0", "arm:1", "else"] } else { ["true", "false"] }
    for arm in ordinary {
      assert arms[arm] == 0, arm
    }
  }
  assert file.fused_branch_points == 2
  assert sample.ast_fused == 2
  for line in [4, 5, 6, 7, 8, 9] {
    assert line in file.executable_line_numbers
    assert f"{line}" in file.line_tests
  }
}

test test_coverage_reports_fused_byte_scanner_without_selecting_branch_arms { |ctx|
  let sample = coverage(ctx, "scan-bytes")?
  let file = sample.file
  let begin = "while index < line_len"
  let stop = "\n    any_code ="
  let start = sample.source.find(begin)
  let end = sample.source.find(stop)
  assert start != null and end != null
  let fused = [row for row in file.branches if row.start_offset >= start and row.start_offset < end]
  assert ! fused.is_empty()
  for row in fused {
    assert row.arms["fused"] == 1
    for arm in row.arms.keys() {
      if arm != "fused" {
        assert row.arms[arm] == 0, f"selected {arm} at byte {row.start_offset}"
      }
    }
  }
  assert file.fused_branch_points >= fused.len()
  let first_line = sample.source.split(begin)[0].split("\n").len()
  let last_line = sample.source.split(stop)[0].split("\n").len()
  assert first_line in file.executable_line_numbers
  for line in file.executable_line_numbers {
    if line >= first_line and line <= last_line {
      assert f"{line}" in file.line_tests, f"uncovered scanner line {line}"
    }
  }
}
