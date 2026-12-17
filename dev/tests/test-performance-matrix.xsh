# Tests for the workload and oracle matrix (`dev/performance/matrix.xsh`) and
# the oracle fixtures it copies from Laputa. They port `test_matrix.py`: the
# reference and coverage checks on this checkout, the copied build oracle and
# archive assertions against representative mutants, and the Laputa
# provenance check against a synthetic Laputa tree, since no checkout is
# available here.
use performance.inference_measurement as measurement
use performance.matrix
use performance.oracle_mutants.service_oracle as service

const MUTANTS = "dev/performance/oracle_mutants"

# Stand-ins for the `jaq` and `rg` calls the build oracle makes, in shell:
# `jaq` answers the node count of the plan the test wrote, and `rg` searches
# with extended regular expressions.
const RG = """rg() {
  if [ "$1" = -q ]; then grep -Eq -- "$2" "$3"; return; fi
  n=$(grep -Ec -- "$2" "$3")
  [ "$n" -gt 0 ] && printf '%s\n' "$n"
}
"""

type Plan = {nodes: List[Any]}

pure observation(stdout: Bytes) -> measurement.ProcessRow {
  measurement.ProcessRow(status: 0, timed_out: false, stdout:, stderr: b"", effects: {})
}

proc refusal(outcome: Result[Any, Error]) -> Str {
  match outcome {
    Ok(_) => "accepted"
    Err(problem) => problem.message
  }
}

proc failure(result: Result[matrix.Checked, Error]) -> Str {
  match result {
    Ok(counts) => f"passed: {counts.checked} {counts.unchecked}"
    Err(error) => error.message
  }
}

# A Laputa tree that holds every file the matrix names, with each oracle
# fixture embedded in its source between the markers the check looks for.
proc fake_laputa(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = fs.cwd()?
  let laputa = test.temp_dir(ctx, name:)?
  for dir in ["pm", "packages/linux/tests", "profiles", "bench"] {
    fp"{laputa}/{dir}".mkdir()
  }

  for file in [
    "pm/execute.xsh",
    "pm/root.xsh",
    "packages/linux/kbuild.xsh",
    "packages/linux/kbuild-archive-analysis-worker.xsh",
    "profiles/qemu-tinyland-ghostty.xsh",
  ] {
    fp"{laputa}/{file}".write(f"# {file}\n")
  }

  let numbered = [f"# {line}\n" for line in range(200)]
  fp"{laputa}/packages/linux/tests/pyramid.xsh".write(numbered.join(""))
  fp"{laputa}/bench/registry.xsh".write(numbered[..19].join(""))
  let build = fp"{root}/{MUTANTS}/build_oracle.sh".read_text()?
  fp"{laputa}/bench/support.sh".write(f"#!/bin/bash\n\n{build}root_oracle() {{\n  :\n}}\n")
  let assertions = fp"{root}/{MUTANTS}/parallel_assertions.xsh".read_text()?
  let native = [
    "test test_kbuild_parallel_archive_analysis_matches_serial {\n",
    assertions,
    "    assert parallel.tasks.len() == 2\n}\n",
  ]
  fp"{laputa}/packages/linux/tests/main.xsh".write(native.join(""))
  let excerpt = fp"{root}/{MUTANTS}/service_oracle.xsh".read_text()?
  fp"{laputa}/bench/scenario_lib.xsh".write(excerpt)
  laputa
}

test test_service_oracle_rejects_stale_pid {
  let before = service.service_state(json.decode("""{"pid":0,"desired":"down"}""")?)
  let after = service.service_state(json.decode("""{"pid":42,"ready":true,"state":"running"}""")?)
  assert service.service_oracle(before, after, 42)
  # Break one conjunct at a time, including a zero PID matching the notifier.
  assert ! service.service_oracle(before, after, 41)
  assert ! service.service_oracle({...before, pid: 7}, after, 42)
  assert ! service.service_oracle({...before, wanted_down: false}, after, 42)
  assert ! service.service_oracle(before, {...after, pid: 0}, 0)
  assert ! service.service_oracle(before, {...after, ready: false}, 42)
  assert ! service.service_oracle(before, {...after, running: false}, 42)
}

test test_service_state_requires_typed_status_values {
  let before = service.service_state(json.decode("""{"desired":"down"}""")?)
  let after = service.service_state(json.decode("""{"pid":42,"ready":true,"state":"running"}""")?)
  assert service.service_oracle(before, after, 42)
  assert ! service.service_oracle(service.service_state(json.decode("{}")?), after, 42)
  for status in [
    """{"pid":"42","ready":true,"state":"running"}""",
    """{"pid":42,"ready":1,"state":"running"}""",
    """{"pid":42,"ready":true}""",
  ] {
    let invalid = service.service_state(json.decode(status)?)
    assert ! service.service_oracle(before, invalid, 42), status
  }
}

# The mutant the Python test also fed the inference check: a wrong result.
test test_inference_output_rejects_wrong_result { |_|
  let good = measurement.validate_output(observation(b"64\n"), b"64\n")?
  assert good.status == 0 and good.stdout_bytes == 3
  assert refusal(measurement.validate_output(observation(b"63\n"), b"64\n")).starts_with(
    "inference output/status/effects mismatch",
  )
}

test test_matrix_references_and_family_coverage { |_|
  let counts = matrix.validate(fs.cwd()?)?
  assert counts.checked > 0
  assert counts.unchecked > 0
  let covered = [row.family for row in matrix.WORKLOADS] + [gap.family for gap in matrix.GAPS]
  assert matrix.FAMILIES |> all { |family| family in covered }
  assert covered |> all { |family| family in matrix.FAMILIES }
}

test test_markdown_reproduces_the_committed_matrix { |_|
  assert matrix.markdown() == fp"{fs.cwd()?}/dev/performance/MATRIX.md".read_text()?
  assert matrix.markdown().starts_with("# Workload and oracle matrix\n")
  assert f"\n{matrix.summary()}\n" in matrix.markdown()
}

test test_missing_repository_source_is_rejected { |ctx|
  let empty = test.temp_dir(ctx, name: "matrix-empty")?
  assert failure(matrix.validate(empty)) == "missing source file: core/wc.xsh"
}

test test_laputa_provenance_matches_a_faithful_checkout { |ctx|
  let laputa = fake_laputa(ctx, "matrix-laputa")?
  let counts = matrix.validate(fs.cwd()?, laputa:)?
  assert counts.unchecked == 0
  assert counts.checked == matrix.validate(fs.cwd()?)?.checked + matrix.validate(fs.cwd()?)?.unchecked
}

test test_laputa_provenance_rejects_drifted_sources { |ctx|
  let root = fs.cwd()?
  let support = fake_laputa(ctx, "matrix-support")?
  let script = fp"{support}/bench/support.sh"
  script.write(script.read_text()?.replace("return 1\n", with: "return 2\n"))
  assert failure(matrix.validate(root, laputa: support)) == "Laputa oracle fixture differs: build_oracle.sh"

  let native = fake_laputa(ctx, "matrix-native")?
  let tests = fp"{native}/packages/linux/tests/main.xsh"
  tests.write(tests.read_text()?.replace("link_inputs ==", with: "link_inputs !="))
  assert failure(matrix.validate(root, laputa: native)) == "Laputa oracle fixture differs: parallel_assertions.xsh"

  let scenario = fake_laputa(ctx, "matrix-scenario")?
  let source = fp"{scenario}/bench/scenario_lib.xsh"
  source.write(source.read_text()?.replace("notified", with: "announced"))
  assert failure(matrix.validate(root, laputa: scenario)) == "Laputa oracle fixture differs: service_oracle.xsh"

  let short = fake_laputa(ctx, "matrix-short")?
  fp"{short}/bench/registry.xsh".write("# 1\n")
  assert failure(matrix.validate(root, laputa: short)) == "invalid source location: laputa:bench/registry.xsh:15"

  let missing = fake_laputa(ctx, "matrix-missing")?
  fp"{missing}/pm/root.xsh".remove()
  assert failure(matrix.validate(root, laputa: missing)) == "missing source file: laputa:pm/root.xsh"

  let unmarked = fake_laputa(ctx, "matrix-unmarked")?
  fp"{unmarked}/bench/support.sh".write("build_oracle() {\n}\n")
  assert failure(matrix.validate(root, laputa: unmarked)) == "substring not found: root_oracle() {"
}

test test_warm_rebuild_oracle_rejects_build { |ctx|
  let root = fs.cwd()?
  let oracle = fp"{root}/{MUTANTS}/build_oracle.sh".read_text()?
  let dir = test.temp_dir(ctx, name: "matrix-build")?
  let plan = fp"{dir}/plan.json"
  let log = fp"{dir}/log"
  plan.write("""{"nodes":[{},{}]}""")
  let nodes = json.decode(plan.read_text()?)?.require(Plan)?.nodes.len()
  let jaq = f"jaq() {{ [ {nodes} -gt 0 ] && printf '%s\\n' {nodes}; }}\n"
  let script = f"{jaq}{RG}{oracle}\nbuild_oracle \"$1\" \"$2\""
  for case in [
    {contents: "repo build abc123 2 artifacts", ok: true},
    {contents: "repo build start abc123\nrepo build abc123 2 artifacts", ok: false},
    {contents: "repo build abc123 1 artifacts", ok: false},
  ] {
    log.write(case.contents + "\n")
    let out = run.capture --text --timeout=10s bash -c $script oracle $plan $log
    assert out.status.ok == case.ok, case.contents
    if case.ok { assert out.stdout == "reused=2 builds=0\n" }
  }
}

test test_parallel_archive_oracle_rejects_dropped_archive { |ctx|
  let assertions = fp"{fs.cwd()?}/{MUTANTS}/parallel_assertions.xsh".read_text()?
  let fields = """link_inputs: ["l"], generated_objects: ["g"], missing_sources: ["m"]"""
  for case in [{archives: """["a", "b"]""", ok: true}, {archives: """["a"]""", ok: false}] {
    let source = [
      f"""let serial = {{archives: ["a", "b"], {fields}}}\n""",
      f"let parallel = {{archives: {case.archives}, {fields}}}\n",
      assertions,
    ]
    let out = test.run_script(ctx, source.join(""))?
    assert out.success == case.ok, case.archives
    if ! case.ok { assert "parallel.archives == serial.archives" in out.stderr, out.stderr }
  }
}

test test_parse_args_follows_the_argparse_interface { |_|
  let checked = matrix.parse_args(["--check"])?
  assert checked.mode == "check" and checked.laputa == null
  let rendered = matrix.parse_args(["--laputa", "/l", "--markdown"])?
  assert rendered.mode == "markdown" and rendered.laputa == p"/l"
  assert matrix.parse_args(["--check", "--laputa=/x"])?.laputa == p"/x"
  assert matrix.parse_args(["--check", "-h"])?.mode == "help"
  for case in [
    {argv: [""][..0], message: "one of the arguments --check --markdown is required"},
    {argv: ["--bogus"], message: "one of the arguments --check --markdown is required"},
    {argv: ["--check", "--markdown"], message: "argument --markdown: not allowed with argument --check"},
    {argv: ["--check", "--laputa"], message: "argument --laputa: expected one argument"},
    {argv: ["--check", "--laputa", "--markdown"], message: "argument --laputa: expected one argument"},
    {argv: ["--check", "x", "y"], message: "unrecognized arguments: x y"},
  ] {
    match matrix.parse_args(case.argv) {
      Ok(_) => assert false, case.message
      Err(error) => assert error.message == case.message
    }
  }
}
