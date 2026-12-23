type Decision = {kind: Str, start_offset: Int, arms: Map[Str, Int]}

type Coverage = {
  file: Str,
  branches: List[Decision],
  executable_line_numbers: List[Int],
  line_tests: Map[Str, List[Str]],
  fused_branch_points: Int,
  covered_lines: Int,
  covered_branch_arms: Int,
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
  let report_path = run_coverage_suite(ctx, root, ["--cov-json", "report.json"])?
  let report = json.read(report_path)?.require(Report)?
  let files = [file for file in report.source_coverage if file.file == path]
  assert files.len() == 1, path
  Ok({source, file: files[0], ast_fused: report.source_totals_by_basis.ast.fused_branch_points})
}

proc arms_at(file: Coverage, source: Str, kind: Str, marker: Str, advance = 0, unique = true) -> Result[Map[Str, Int]] {
  let offset = source.find(marker)
  assert offset != null, marker
  let rows = [row for row in file.branches if row.kind == kind and row.start_offset == offset + advance]
  assert ! rows.is_empty(), marker
  if unique { assert rows.len() == 1, marker }
  Ok(rows[0].arms)
}

test test_coverage_reports_match_loop_and_assertion_decisions { |ctx|
  let sample = coverage(ctx, "branches")?
  let matched = arms_at(sample.file, sample.source, "match", "match s")?
  assert matched["arm:0"] == 0
  assert matched["arm:1"] == 1
  assert matched["arm:2"] == 0
  let condition = arms_at(sample.file, sample.source, "loop", "n < 2")?
  assert condition["true"] == 2
  assert condition["false"] == 1
  assert arms_at(sample.file, sample.source, "bool", "false or")?["false"] == 1
  assert arms_at(sample.file, sample.source, "bool", "or true", advance: 3)?["true"] == 1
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

test test_coverage_reports_the_lines_of_a_block_that_only_gives_a_value { |ctx|
  let sample = coverage(ctx, "value-blocks")?
  let choice = arms_at(sample.file, sample.source, "if", "if i < 2")?
  assert choice["arm:0"] == 2
  assert choice["else"] == 1
  for line in [4, 5, 7, 9] {
    assert line in sample.file.executable_line_numbers, f"{line}"
    assert f"{line}" in sample.file.line_tests, f"{line}"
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

type CalibrationReport = {
  source_coverage: List[Coverage],
  unobserved_children_possible: Bool,
  test_collection: Map[Str, Str],
}

proc run_coverage_suite(ctx: TestContext, root: Path, args: List[Str]) -> Result[Path] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let command = process.command_argv(tool, [tool, "test", @args], cwd: root, stdout: out, stderr: err)
  let status = process.run(command)?
  assert status.exited_with(0), out.read_text()? + err.read_text()?
  Ok(fp"{root}/report.json")
}

proc source_coverage(files: List[Coverage], path: Str) [error] -> Result[Coverage] {
  let rows = [row for row in files if row.file == path]
  assert rows.len() == 1, path
  Ok(rows[0])
}

type LineSets = {covered: List[Int], uncovered: List[Int]}

pure line_sets(file: Coverage) -> LineSets {
  {
    covered: [line for line in file.executable_line_numbers if f"{line}" in file.line_tests],
    uncovered: [line for line in file.executable_line_numbers if f"{line}" not in file.line_tests],
  }
}

test test_coverage_calibrates_lines_decisions_and_child_gaps { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  let fixtures = fp"{ctx.file.parent()}/../../crates/xsht/tests/fixtures/coverage"
  for name in ["calibration.xsh", "dynamic.xsh", "child_test.xsh", "plugin.xsh", "suffixless", "killed.xsh"] {
    let file = fp"{fixtures}/{name}"
    let nested = name in ["calibration.xsh", "dynamic.xsh", "child_test.xsh"]
    let target = if nested { fp"{root}/tests/{name}" } else { fp"{root}/{name}" }
    target.write(file.read_text()?)
  }

  let report_path = run_coverage_suite(ctx, root, ["--cov-json", "report.json"])?
  let report = json.read(report_path)?.require(CalibrationReport)?
  let path = "tests/calibration.xsh"
  let file = source_coverage(report.source_coverage, path)?
  let {covered, uncovered} = line_sets(file)
  assert covered == [2, 5, 6, 9, 13, 17, 22, 23, 24, 25, 26, 27, 28, 29]
  assert uncovered == [7, 10, 11, 14, 15, 18, 19, 20]

  let source = fp"{fixtures}/calibration.xsh".read_text()?
  let condition = arms_at(file, source, "bool", "if a and", advance: 3)?
  assert condition["false"] == 1 and condition["true"] == 0
  let skipped = arms_at(file, source, "bool", "b or c", unique: false)?
  assert skipped["false"] == 0 and skipped["true"] == 0
  let chosen = arms_at(file, source, "if", "if a and")?
  assert chosen["arm:0"] == 0 and chosen["else"] == 1

  let _ = run_coverage_suite(ctx, root, [])?
  assert report.unobserved_children_possible
  assert report.test_collection["tests/child_test.xsh::killed_child"] == "complete"
  assert source_coverage(report.source_coverage, "killed.xsh")?.covered_lines == 0
  assert line_sets(source_coverage(report.source_coverage, "tests/dynamic.xsh")?) == {covered: [3, 4], uncovered: []}
  assert line_sets(source_coverage(report.source_coverage, "plugin.xsh")?) == {covered: [4], uncovered: [5]}
  assert line_sets(source_coverage(report.source_coverage, "suffixless")?) == {covered: [2, 3], uncovered: [4, 5]}
}

test test_coverage_keeps_value_method_reports_equal_on_both_routes { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  let fixture = "test test_digest {\n  let field = b\" a \".trim()\n  let digest = field.sha256()\n  assert field == b\"a\" and digest.hex().byte_len() == 64\n}\n"
  fp"{root}/tests/scan.xsh".write(fixture)
  var reports = []
  for forced in [false, true] {
    let options = if forced {
      ["--force-frames", "--cov-json", "report.json"]
    } else {
      ["--cov-json", "report.json"]
    }
    let report_path = run_coverage_suite(ctx, root, options)?
    let report = json.read(report_path)?.require(Report)?
    let file = source_coverage(report.source_coverage, "tests/scan.xsh")?
    assert file.covered_branch_arms > 0
    assert line_sets(file).covered == [2, 3, 4]
    # Schema matching keeps extra fields, so compare the entire file record.
    reports += [json.encode(file)?]
  }

  assert reports[0] == reports[1]
}

test test_coverage_keeps_regex_pattern_reports_equal_on_both_routes { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  let fixture = r"""
pure extract(text: Str) -> Str {
  var selected = "miss"
  if let [_, captured] = rx"^(a+)$".captures(text) {
    selected = captured
  }
  selected
}

test test_extract {
  assert extract("aa") == "aa"
  assert extract("b") == "miss"
}
"""
  let path = "tests/scan.xsh"
  fp"{root}/{path}".write(fixture)
  let reports = collect {
    for forced in [false, true] {
      let options = if forced {
        ["--force-frames", "--cov-json", "report.json"]
      } else {
        ["--cov-json", "report.json"]
      }
      let report_path = run_coverage_suite(ctx, root, options)?
      let report = json.read(report_path)?.require(Report)?
      let file = source_coverage(report.source_coverage, path)?
      let choice = arms_at(file, fixture, "if", "if let")?
      assert choice["arm:0"] == 1 and choice["else"] == 1
      yield json.encode(file)?
    }
  }
  assert reports[0] == reports[1]
}
