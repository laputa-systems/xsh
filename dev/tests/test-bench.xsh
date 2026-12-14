use performance.bench
use performance.consolidation_fixtures as fixtures
use performance.qualified_bench as qualified

const report = b"xsht check: 1 file in 0.1s (thread time by stage: check 0.1s)\n"

proc repository(ctx: TestContext) -> Result[Path, Error] {
  ctx.file.parent().parent().parent().resolve()
}

type Outcome = {status: Int, stdout: Str, stderr: Str}

proc cargo_dev_bench(ctx: TestContext, args: List[Str]) -> Result[Outcome, Error] {
  let root = repository(ctx)?
  let result = cd (root) {
    run.capture --text $ctx.xsh_bin dev/main.xsh bench @args
  }?
  Ok(Outcome(status: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr))
}

proc selection(changes: bench.Options) -> Result[List[Str], Error] {
  Ok([row.name for row in bench.select(changes)?.selected])
}

proc tool_run(status: Int, stdout: Bytes, stderr: Bytes) -> qualified.ToolRun {
  qualified.ToolRun(status:, stdout:, stderr:)
}

test test_bench_selectors_reject_empty_unknown_and_full { |ctx|
  let unknown = cargo_dev_bench(ctx, ["--workload", "no-such-workload", "--dry-run"])?
  assert unknown.status != 0
  assert "unknown workload: no-such-workload" in unknown.stderr
  let empty = cargo_dev_bench(ctx, ["--tier", "edit", "--skip", "harness-tests", "--dry-run"])?
  assert empty.status != 0
  assert "selection is empty" in empty.stderr
  let full = cargo_dev_bench(ctx, ["--tier", "full", "--dry-run"])?
  assert full.status != 0
  assert "full requires --full" in full.stderr
}

test test_bench_ceiling_area_and_exclusions { |ctx|
  let selected = cargo_dev_bench(ctx, ["--tier", "change", "--area", "startup", "--dry-run"])?
  assert selected.status == 0, selected.stderr
  assert "consolidation-startup" in selected.stdout
  assert "excluded stdlib-cold: different area" in selected.stdout
  assert "excluded legacy-baseline: different area" in selected.stdout
  let mismatch = cargo_dev_bench(ctx, ["--workload", "consolidation-startup", "--area", "stdlib", "--dry-run"])?
  assert mismatch.status != 0
}

test test_dry_run_prints_native_harness_and_qualified_commands { |ctx|
  let edit = cargo_dev_bench(ctx, ["--tier", "edit", "--dry-run"])?
  assert edit.status == 0, edit.stderr
  let lines = edit.stdout.lines()
  assert lines[-1] == f"cargo run --quiet -p xsht -- test {bench.native_tests.join(" ")}"
  for file in bench.native_tests {
    assert fp"{repository(ctx)?}/{file}".exists()?
  }
  assert "python3" not in edit.stdout
  let tooling = cargo_dev_bench(ctx, ["--workload", "tooling-check", "--dry-run"])?
  assert tooling.status == 0, tooling.stderr
  assert "release/xsh dev/performance/qualified_bench.xsh -- tooling-check " in tooling.stdout
  assert "-e XSH_PREPARED_CACHE=off " in tooling.stdout
  assert "python3" not in tooling.stdout
}

test test_ceiling_and_exclusion {
  let selected = bench.select({...bench.defaults(), tier: "change"})?
  assert [row.name for row in selected.selected] == ["harness-tests", "consolidation-startup", "stdlib-cold"]
  assert bench.Exclusion(name: "legacy-baseline", reason: "above tier ceiling") in selected.excluded
  assert selection({...bench.defaults(), full: true})?.len() == bench.registry.len()
  assert bench.select({...bench.defaults(), area: "comparative", tier: "scenario"}) is Err(_)
}

test test_unknown_empty_and_full_guard {
  for changes in [
    {...bench.defaults(), workload: ["no-such-workload"]},
    {...bench.defaults(), tier: "edit", skip: ["harness-tests"]},
    {...bench.defaults(), tier: "full"},
    {...bench.defaults(), area: "nowhere"},
    bench.defaults(),
    {...bench.defaults(), workload: ["consolidation-full"]},
  ] {
    assert bench.select(changes) is Err(_)
  }

  assert bench.select({...bench.defaults(), list: true}) is Ok(_)
}

test test_arguments_parse_as_argparse_did {
  let requested = bench.parse(
    ["--tier=change", "--wo", "harness-tests", "--work", "stdlib-cold", "--skip", "x", "--dry"],
  )?
  guard let parsed = requested else { fail "parsed as --help" }
  assert parsed.tier == "change"
  assert parsed.workload == ["harness-tests", "stdlib-cold"]
  assert parsed.skip == ["x"]
  assert parsed.dry_run and ! parsed.list
  assert bench.parse(["-h"])? == null
  assert bench.parse(["--he"])? == null
  for case in [
    {
      args: [
        "--tier",
        "x",
      ],
      message: "argument --tier: invalid choice: 'x' (choose from 'edit', 'change', 'scenario', 'full')",
    },
    {
      args: [
        "--tier",
      ],
      message: "argument --tier: expected one argument",
    },
    {
      args: [
        "--area",
        "--list",
      ],
      message: "argument --area: expected one argument",
    },
    {
      args: [
        "--w",
        "x",
      ],
      message: "ambiguous option: --w could match --write-anchors, --workload",
    },
    {
      args: [
        "foo",
        "--list",
        "bar",
      ],
      message: "unrecognized arguments: foo bar",
    },
    {
      args: [
        "--list=1",
      ],
      message: "argument --list: ignored explicit argument '1'",
    },
  ] {
    let message = case.message
    let outcome = try { bench.parse(case.args)? }
    assert outcome is Err(_)
    if let Err(cause) = outcome {
      assert cause.message.ends_with(f"cargo dev bench: error: {message}"), cause.message
      assert cause.message.starts_with("usage: cargo dev bench [-h]")
    }
  }
}

test test_shell_words_match_python_shlex {
  for case in [
    {word: "", quoted: "''"},
    {word: "plain-word_1@%+=:,./", quoted: "plain-word_1@%+=:,./"},
    {word: "a b", quoted: "'a b'"},
    {word: "/x/.work/bench/<run>/y", quoted: "'/x/.work/bench/<run>/y'"},
    {word: "it's", quoted: "'it'\"'\"'s'"},
    {word: "é", quoted: "'é'"},
    {word: r"$HOME", quoted: r"'$HOME'"},
  ] {
    assert bench.shell_word(case.word) == case.quoted
  }

  assert bench.shell_line(["a", "b c", ""]) == "a 'b c' ''"
}

test test_hot_process_warning_makes_timing_inconclusive {
  assert bench.ready(bench.Readiness(0, ""))
  assert ! bench.ready(bench.Readiness(0, "perf-gate-ready: hot process tree"))
  assert ! bench.ready(bench.Readiness(1, ""))
  assert ! bench.ready(null)
}

test test_preflight_reports_missing_product_for_each_consumer { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: preflight probes products with linux.* primitives"); return }
  let settings = bench.config(repository(ctx)?)?
  let missing = {...settings, binary: p"/missing/xsh", products: p"/missing"}
  let rows = [row for row in bench.registry if row.name in ["consolidation-startup", "stdlib-cold", "tooling-check"]]
  let failures = bench.preflight(missing, rows)?
  assert "consolidation-startup: missing executable /missing/xsh; build a release xsh and retry" in failures, failures.join(
    "\n",
  )
  assert "stdlib-cold: missing executable /missing/xsh; build a release xsh and retry" in failures
  assert "tooling-check: missing release product /missing/xsh" in failures
  assert "tooling-check: missing release product /missing/xsht" in failures
}

test test_legacy_bench_commands_enable_required_features { |ctx|
  let root = repository(ctx)?
  let settings = env ({RUSTYBENCH: "rustybench"}) { bench.config(root)? }?
  let fast = bench.commands(settings, "legacy-fast", p"/output")?[0]
  let baseline = bench.commands(settings, "legacy-baseline", p"/output")?[0]
  assert fast[0..2] == ["rustybench", "baseline"]
  assert "--fast" in fast
  assert baseline[0..2] == ["rustybench", "baseline"]
  assert "--fast" not in baseline
  for argv in [fast, baseline] {
    let at = [index for index in range(argv.len()) if argv[index] == "--features"][0]
    assert argv[at + 1] == "benchmark,laputa-asterinas"
  }
}

test test_anchors_round_trip_byte_for_byte { |ctx|
  let file = fp"{repository(ctx)?}/dev/performance/anchors.json"
  let text = file.read_text()?
  assert bench.anchors_text(json.decode(text)?.require()?)? == text
  let added: Map[Any] = {extra: {date: "d", value: 1, note: "n"}}
  assert bench.anchors_text(added)? == "{\n  \"extra\": {\n    \"value\": 1,\n    \"date\": \"d\",\n    \"note\": \"n\"\n  }\n}\n"
}

test test_fixture_snapshot_matches_manifest_shape { |ctx|
  let root = fp"{ctx.temp_root}/fixtures"
  fp"{root}/dir".mkdir()
  fp"{root}/dir/file".write("data\n", mode: 0o640)
  fp"{root}/dir".chmod(0o750)
  fp"{root}/link".symlink(to: p"dir/file")
  let snapshot = fixtures.snapshot(root)?
  let expected = json.decode(
    r"""{"dir": ["dir", 488], "link": ["link", 511, "dir/file"]}""",
  )?.require(Map[Any])?
  assert snapshot["dir"].require(List[Any])? == expected["dir"].require(List[Any])?
  let link = snapshot["link"].require(List[Any])?
  assert link[0].require(Str)? == "link" and link[2].require(Str)? == "dir/file"
  # macOS gives a symlink the umask's mode, so only Linux pins 0777.
  if system.uname()?.sysname == "Linux" {
    assert link == expected["link"].require(List[Any])?
  }
  let file_entry = snapshot["dir/file"].require(List[Any])?
  assert file_entry[0].require(Str)? == "file" and file_entry[1].require(Int)? == 416
  assert file_entry[2].require(Str)? == hash.sha256(fp"{root}/dir/file")?.hex()
  fp"{root}/manifest.json".write("{}")
  assert fixtures.validate_fixtures(root, fp"{repository(ctx)?}/bench/consolidation/versions.lock.json") is Err(_)
}

test test_tree_output {
  assert qualified.tree_complete(0, qualified.tree_output(), b"")
  assert ! qualified.tree_complete(0, b"wrong\n", b"")
  assert ! qualified.tree_complete(1, qualified.tree_output(), b"")
  assert qualified.tree_output().utf8()?.starts_with("probe 0\nprobe 1\n")
  assert qualified.tree_output().utf8()?.ends_with("probe 15\n")
}

test test_tooling_output {
  assert qualified.tooling_complete("check", 2, [tool_run(0, b"", report), tool_run(0, b"", report)])?
  assert ! qualified.tooling_complete("check", 2, [tool_run(0, b"", report)])?
  assert ! qualified.tooling_complete("check", 1, [tool_run(0, b"warning\n", report)])?
  assert ! qualified.tooling_complete("check", 1, [tool_run(2, b"", report)])?
  assert ! qualified.tooling_complete("check", 1, [tool_run(0, b"", bytes.concat([b"warning\n", report]))])?
  assert ! qualified.tooling_complete("lint", 1, [tool_run(0, b"", report)])?
}

test test_products {
  assert qualified.products_complete({xsh: 10, xsht: 20, xshi: 30})
  assert ! qualified.products_complete({xsh: 10, xsht: 20})
  assert ! qualified.products_complete({xsh: 10, xsht: 20, xshi: 0})
}

test test_verdict {
  let anchor = json.decode(
    r"""{"value": 100, "tolerance": 0.05, "commit": "abc", "host": "host", "date": "2026-01-01"}""",
  )?
  assert qualified.verdict(105.0, anchor, true) == qualified.Verdict(verdict: "within budget", reason: null)
  assert qualified.verdict(106.0, anchor, true) == qualified.Verdict(verdict: "regression", reason: null)
  assert qualified.verdict(100.0, anchor, false) == qualified.Verdict(
    verdict: "inconclusive",
    reason: "host readiness check failed",
  )
  assert qualified.verdict(100.0, anchor, true, host: "other") == qualified.Verdict(
    verdict: "inconclusive",
    reason: "anchor host differs",
  )
  assert qualified.verdict(100.0, anchor, true, host: "host").verdict == "within budget"
  assert qualified.verdict(100.0, null, true) == qualified.Verdict(verdict: "inconclusive", reason: "anchor missing")
  assert qualified.verdict(100.0, null, false) == qualified.Verdict(
    verdict: "inconclusive",
    reason: "host readiness check failed; anchor missing",
  )
  for invalid in [
    r"""{"value": 100, "tolerance": 1, "commit": "abc", "host": "host", "date": "d"}""",
    r"""{"value": 0, "tolerance": 0.05, "commit": "abc", "host": "host", "date": "d"}""",
    r"""{"value": true, "tolerance": 0.05, "commit": "abc", "host": "host", "date": "d"}""",
    r"""{"value": 100, "tolerance": 0.05, "commit": "", "host": "host", "date": "d"}""",
    r"""{"value": 100, "tolerance": 0.05, "host": "host", "date": "d"}""",
    r"""[1]""",
  ] {
    assert qualified.verdict(100.0, json.decode(invalid)?, true) == qualified.Verdict(
      verdict: "inconclusive",
      reason: "invalid anchor",
    )
  }
}

test test_anchor_tolerance_follows_observed_spread {
  assert qualified.anchor_tolerance([100.0, 100.0, 100.0, 100.0, 100.0])? == qualified.minimum_tolerance
  assert qualified.anchor_tolerance([90.0, 95.0, 100.0, 105.0, 110.0])? == 0.15
  assert qualified.anchor_tolerance(null)? == qualified.minimum_tolerance
  assert qualified.anchor_tolerance([])? == qualified.minimum_tolerance
  assert qualified.relative_spread([1.0, 2.0, 3.0, 4.0])? == 0.4
}

test test_tree_rounds_take_the_median_peak {
  let rounds = [
    json.decode(f"""{{"value": {peak}, "unit": "bytes", "completed_lines": 16}}""")?.require(Map[Any])?
    for peak in [30, 10, 12, 11, 13]
  ]
  let combined = qualified.combine_tree_rounds(rounds)?
  assert combined["value"].require(Int)? == 12
  assert combined["samples_bytes"].require(List[Int])? == [30, 10, 12, 11, 13]
  assert combined["unit"].require(Str)? == "bytes"
  assert "XSH driver" in combined["scope"].require(Str)?
  assert qualified.combine_tree_rounds(rounds[0..4]) is Err(_)
}

# Python patched subprocess.run to see each child's environment; here fake
# products record XSH_PREPARED_CACHE in a log the test reads.
test test_children_get_fresh_source_whatever_the_caller_sets { |ctx|
  let products = fp"{ctx.temp_root}/products"
  products.mkdir()
  let log = fp"{ctx.temp_root}/environment.log"
  fp"{products}/xsh".write(f"#!/bin/sh\necho \"\$XSH_PREPARED_CACHE\" >> {log}\necho wrong\n", mode: 0o755)
  fp"{products}/xsht".write(
    f"#!/bin/sh\necho \"\$XSH_PREPARED_CACHE\" >> {log}\nprintf 'xsht check: 1 file in 0.1s (thread time by stage: check 0.1s)\\n' >&2\n",
    mode: 0o755,
  )
  let root = repository(ctx)?
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    log.write("")
    let overlay: Map[Str] = if caller == "" { {} } else { {XSH_PREPARED_CACHE: caller} }
    let tree = env (overlay) { try { qualified.measure("tree-memory", products, root)? } }?
    assert tree is Err(_)
    let tooling = env (overlay) { qualified.measure("tooling-check", products, root)? }?
    assert tooling["completed_files"].require(Int)? == 6
    assert tooling["samples_seconds"].require(List[Float])?.len() == qualified.tooling_samples
    let seen = log.read_lines()?
    assert seen.len() == 1 + (qualified.tooling_warmup + qualified.tooling_samples) * qualified.corpus.len()
    assert [line for line in seen if line != "off"].is_empty(), seen.join(",")
  }
}

test test_artifact_size_sums_elf_products { |ctx|
  let products = fp"{ctx.temp_root}/elf"
  products.mkdir()
  for product in [{name: "xsh", size: 8}, {name: "xsht", size: 16}, {name: "xshi", size: 32}] {
    let padding = bytes.from_text(["x" for _ in range(product.size - 4)].join(""))
    fp"{products}/{product.name}".write(bytes.concat([b"\x7fELF", padding]))
  }

  let measured = qualified.measure("artifact-size", products, repository(ctx)?)?
  assert measured["value"].require(Int)? == 56
  let sizes: Map[Int] = {xsh: 8, xsht: 16, xshi: 32}
  assert measured["product_bytes"].require(Map[Int])? == sizes
  fp"{products}/xshi".write("#!/bin/sh\n")
  assert qualified.measure("artifact-size", products, repository(ctx)?) is Err(_)
}
