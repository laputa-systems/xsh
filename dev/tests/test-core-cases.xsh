use leases
use performance.core_cases

const SHAPES = ["small", "medium", "large"]

type Row = {index: Int, value: Int, label: Str}

# The checkout whose scripts the descriptors name.
pure source_root(ctx: TestContext) -> Path {
  ctx.file.parent().parent().parent()
}

proc fixtures(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  test.temp_dir(ctx, name:)?.resolve()
}

proc prepare(ctx: TestContext, parent: Path, name: Str) [fs, error] -> Result[core_cases.Workload, Error] {
  core_cases.prepare_case(name, fixtures: parent, source_root: source_root(ctx))
}

# The message of a failed validation, or "" when it passed.
proc validation_failure(ctx: TestContext, parent: Path, case: core_cases.Workload) [fs, error] -> Str {
  match core_cases.validate_case(case, fixtures: parent, source_root: source_root(ctx)) {
    Ok(_) => ""
    Err(failure) => failure.message
  }
}

# The message of a failed preparation, or "" when it passed.
proc preparation_failure(ctx: TestContext, parent: Path, name: Str) [fs, error] -> Str {
  match prepare(ctx, parent, name) {
    Ok(_) => ""
    Err(failure) => failure.message
  }
}

pure text_lines(data: Bytes) -> List[Str] {
  data.utf8() ?? "" |> split("\n") |> where { |line| line != "" }
}

test test_json_cases_count_and_validate_structured_records { |ctx|
  let parent = fixtures(ctx, "core-json")?
  for {shape, count} in [{shape: "small", count: 256}, {shape: "medium", count: 2048}, {shape: "large", count: 16384}] {
    let case = prepare(ctx, parent, f"core-json-{shape}")?
    let input = fp"{parent}/{case.name}/input"
    let rows = json.decode(input.read_text()?)?.require(List[Row])?
    assert rows.len() == count, shape
    assert [row.index for row in rows] == [index for index in range(count)], shape
    assert rows[1].label == "row-1", shape
    let total = rows |> map .value |> sum()
    assert case.expected_stdout == bytes.from_text(f"{count} {total}\n"), shape
    assert (core_cases.work_counts(case)?.get("input_records") ?? 0) == count, shape
    assert validation_failure(ctx, parent, case) == "", shape
    input.write("[]")
    assert "file changed" in validation_failure(ctx, parent, case), shape
  }
}

test test_json_input_keeps_python_key_order_and_compact_separators { |ctx|
  let parent = fixtures(ctx, "core-json-bytes")?
  let case = prepare(ctx, parent, "core-json-small")?
  let text = fp"{parent}/{case.name}/input".read_text()?
  assert text.starts_with("[{\"index\":0,\"value\":0,\"label\":\"row-0\"},{\"index\":1,\"value\":17,\"label\":\"row-1\"},"), text[..80]
  assert text.ends_with(",{\"index\":255,\"value\":239,\"label\":\"row-255\"}]"), text[text.byte_len() - 80..]
}

test test_each_family_scales_useful_work_and_keeps_exact_oracles { |ctx|
  let parent = fixtures(ctx, "core-scales")?
  for family in ["wc", "sort", "awk", "traversal", "pipeline", "spawn", "scan"] {
    var previous: Map[Int] = {}
    for shape in SHAPES {
      let case = prepare(ctx, parent, f"core-{family}-{shape}")?
      assert validation_failure(ctx, parent, case) == "", case.name
      let counts = core_cases.work_counts(case)?
      assert case.expected_stdout.ends_with(b"\n"), case.name
      let first = text_lines(case.expected_stdout)[0]
      assert core_cases.useful_stdout_prefix(case) == bytes.from_text(first + "\n"), case.name
      for {key, value} in previous {
        assert (counts.get(key) ?? 0) > value, f"{case.name} {key}"
      }
      previous = counts
    }
  }
}

test test_wc_reads_binary_lines_instead_of_metadata_only_size { |ctx|
  let parent = fixtures(ctx, "core-wc")?
  let case = prepare(ctx, parent, "core-wc-small")?
  let input = fp"{parent}/{case.name}/input"
  let data = input.read_bytes()?
  assert data.find(b"\x00\xff") != null
  assert data.len() == 65536
  assert case.arguments == ["--lines", input.display()]
  let newlines = data.split(b"\n").len() - 1
  assert case.expected_stdout == bytes.from_text(f"{newlines} {case.arguments[1]}\n")
}

test test_sort_oracle_preserves_all_records_and_orders_numeric_keys { |ctx|
  let parent = fixtures(ctx, "core-sort")?
  let case = prepare(ctx, parent, "core-sort-small")?
  let original = text_lines(fp"{parent}/{case.name}/input".read_bytes()?)
  let output = text_lines(case.expected_stdout)
  assert (output |> sort()) == (original |> sort())
  assert output != original
  assert [line.split("\t")[1] as Int for line in output] == [index for index in range(256)]
}

test test_awk_oracle_observes_all_records_and_array_groups { |ctx|
  let parent = fixtures(ctx, "core-awk")?
  let case = prepare(ctx, parent, "core-awk-small")?
  assert case.expected_stdout == b"256 32640 20 19\n"
  assert "groups[$3]++" in case.arguments[0]
  assert "NR" in case.arguments[0]
}

test test_traversal_oracle_requires_hidden_entries_metadata_and_unfollowed_links { |ctx|
  let parent = fixtures(ctx, "core-traversal")?
  let case = prepare(ctx, parent, "core-traversal-small")?
  let listing = case.expected_stdout as Str
  assert ".hidden-0001/file 000016.txt\tfile\t11\n" in listing
  assert "link-parent\tlink\t-\n" in listing
  assert "link-dangling\tlink\t-\n" in listing
  assert ".gitignore\tfile\t6\n" in listing
  let counts = core_cases.work_counts(case)?
  assert text_lines(case.expected_stdout).len() == (counts.get("completed_entries") ?? 0)
  assert (counts.get("regular_files") ?? 0) == 33
}

# The stdout of the scan script over the fixture root of `case`.
proc scanned(ctx: TestContext, case: core_cases.Workload) [fs, process, error] -> Result[Str, Error] {
  let arguments = case.arguments
  run.text $ctx.xsh_bin $case.script -- @arguments
}

test test_scan_reports_each_defect_it_reads { |ctx|
  let parent = fixtures(ctx, "core-scan")?
  let small = prepare(ctx, parent, "core-scan-small")?
  assert small.expected_stdout == b"5 files, 13281 bytes, 0 problems\n"
  let medium = prepare(ctx, parent, "core-scan-medium")?
  assert scanned(ctx, medium)? == medium.expected_stdout as Str
  assert "core/part-000/item-00012.txt: private key\n" in medium.expected_stdout as Str
  assert "core/part-128/item-08205.json: malformed\n" in medium.expected_stdout as Str
}

test test_scan_finds_a_case_conflict_for_few_and_many_files { |ctx|
  let parent = fixtures(ctx, "core-scan-conflict")?
  for shape in ["small", "large"] {
    let case = prepare(ctx, parent, f"core-scan-{shape}")?
    let names = fp"{parent}/{case.name}/names"
    names.write(bytes.concat([names.read_bytes()?, b"core/part-000/ITEM-00000.rs\0"]))
    let lines = scanned(ctx, case)?.split("\n")
    assert "core/part-000/item-00000.rs: case conflict" in lines, shape
    assert "core/part-000/ITEM-00000.rs: case conflict" in lines, shape
  }
}

test test_pipeline_counts_total_starts_and_completed_output { |ctx|
  let parent = fixtures(ctx, "core-pipeline")?
  let case = prepare(ctx, parent, "core-pipeline-small")?
  assert case.expected_stdout == b"probe 0\nprobe 1\n"
  assert case.expected_subprocesses == 4
  let expected: Map[Int] = {completed_pipelines: 2, subprocess_starts: 4, completed_records: 2}
  assert core_cases.work_counts(case)? == expected
}

test test_corrupt_inputs_or_oracles_and_extra_cleanup_artifacts_reject { |ctx|
  let parent = fixtures(ctx, "core-corrupt")?
  let case = prepare(ctx, parent, "core-awk-small")?
  let root = fp"{parent}/{case.name}"
  let wrong = core_cases.Workload(name: case.name, family: case.family, shape: case.shape, script: case.script,
    arguments: case.arguments, expected_stdout: b"wrong\n", expected_subprocesses: case.expected_subprocesses)
  assert "descriptor" in validation_failure(ctx, parent, wrong)
  fp"{root}/input".write(b"corrupt\n")
  assert "file changed" in validation_failure(ctx, parent, case)
  let empty = prepare(ctx, parent, "core-pipeline-small")?
  fp"{parent}/{empty.name}/leftover".write(b"unexpected")
  assert "file changed" in validation_failure(ctx, parent, empty)
}

test test_extra_directories_and_other_entries_reject { |ctx|
  let parent = fixtures(ctx, "core-extra")?
  let case = prepare(ctx, parent, "core-pipeline-small")?
  fp"{parent}/{case.name}/extra".mkdir()
  assert validation_failure(ctx, parent, case) == "core fixture entries changed"
  let other = prepare(ctx, parent, "core-spawn-small")?
  let fifo = fp"{parent}/{other.name}/fifo"
  run mkfifo $fifo
  assert validation_failure(ctx, parent, other) == "unsupported core fixture entry"
  let missing = prepare(ctx, parent, "core-traversal-small")?
  fp"{parent}/{missing.name}/tree/.gitignore".remove()
  assert validation_failure(ctx, parent, missing) == "core fixture entries changed"
}

test test_changed_links_and_linked_fixture_parents_reject { |ctx|
  let parent = fixtures(ctx, "core-links")?
  let case = prepare(ctx, parent, "core-traversal-small")?
  let link = fp"{parent}/{case.name}/tree/link-parent"
  link.unlink()
  link.symlink(to: parent)
  assert "link changed" in validation_failure(ctx, parent, case)
  let alias = fp"{parent}/alias"
  alias.symlink(to: parent)
  assert "nonsymlink" in preparation_failure(ctx, alias, "core-wc-small")
  assert "nonsymlink" in preparation_failure(ctx, fp"{parent}/missing", "core-wc-small")
}

test test_unknown_shapes_and_overwrites_fail_before_changing_fixtures { |ctx|
  let parent = fixtures(ctx, "core-unknown")?
  for name in ["../escape", "core-wc-huge", "core-cat-small", "core-wc-small/escape"] {
    assert preparation_failure(ctx, parent, name) == "unknown core workload", name
  }
  assert (fs.children(parent)? |> count()) == 0
  let case = prepare(ctx, parent, "core-wc-small")?
  assert preparation_failure(ctx, parent, case.name) != ""
  assert validation_failure(ctx, parent, case) == ""
}

test test_snapshot_names_the_case_and_its_work_after_validation { |ctx|
  let parent = fixtures(ctx, "core-snapshot")?
  let case = prepare(ctx, parent, "core-traversal-small")?
  let root = fp"{parent}/{case.name}"
  let observed = core_cases.snapshot(root, source_root: source_root(ctx))?
  assert observed.case == case.name
  assert observed.work == core_cases.work_counts(case)?
  let expected: Map[Int] = {completed_entries: 38, regular_files: 33, regular_file_bytes: 348}
  assert observed.work == expected
  fp"{root}/unexpected".write(b"changed\n")
  match core_cases.snapshot(root, source_root: source_root(ctx)) {
    Ok(_) => assert false, "a changed root must not snapshot"
    Err(failure) => assert "file changed" in failure.message, failure.message
  }
}

test test_the_command_line_prepares_one_case_and_refuses_bad_arguments { |ctx|
  let parent = fixtures(ctx, "core-cli")?
  let script = fp"{source_root(ctx)}/dev/performance/core-cases.xsh"
  let usage = "usage: core-cases.xsh [-h] --fixtures FIXTURES --case CASE\n"

  let prepared = run.capture --text $ctx.xsh_bin $script --fixtures $parent --case core-wc-small
  assert prepared.status.exited_with(0), prepared.stderr
  assert prepared.stdout == "" and prepared.stderr == ""
  let case = core_cases.describe_case("core-wc-small", fixtures: parent, source_root: source_root(ctx))?
  assert validation_failure(ctx, parent, case) == ""

  let missing = run.capture --text $ctx.xsh_bin $script --fixtures $parent
  assert missing.status.exited_with(2), missing.stderr
  assert missing.stderr == usage + "core-cases.xsh: error: the following arguments are required: --case\n", missing.stderr

  let unknown = run.capture --text $ctx.xsh_bin $script "--fixtures=$parent" --case core-json-small --verbose
  assert unknown.status.exited_with(2), unknown.stderr
  assert unknown.stderr == usage + "core-cases.xsh: error: unrecognized arguments: --verbose\n", unknown.stderr
  assert leases.entry_kind(fp"{parent}/core-json-small")? == null

  let valueless = run.capture --text $ctx.xsh_bin $script --case --fixtures $parent
  assert valueless.status.exited_with(2), valueless.stderr
  assert valueless.stderr == usage + "core-cases.xsh: error: argument --case: expected one argument\n", valueless.stderr

  let again = run.capture --text $ctx.xsh_bin $script --fixtures $parent --case core-wc-small
  assert again.status.exited_with(1), again.stderr
  let unknown_case = run.capture --text $ctx.xsh_bin $script --fixtures $parent --case core-wc-huge
  assert unknown_case.status.exited_with(1), unknown_case.stderr
  assert unknown_case.stderr == "core-cases.xsh: unknown core workload\n", unknown_case.stderr

  let help = run.capture --text $ctx.xsh_bin $script --help
  assert help.status.exited_with(0), help.stderr
  assert help.stdout.starts_with(usage), help.stdout
}
