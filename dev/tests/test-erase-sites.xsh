use performance.corpus.erase_sites

# The annotation erasure measurement (`dev/performance/corpus/erase_sites.xsh`), run against a
# fake `xsht` that reports a type mismatch when the `: Str` annotation is gone and, while it
# remains, a diagnostic for each marker word the source holds.

const FAKE_XSHT = """#!/bin/sh
text=$(cat "$2")
case $text in *": Str"*) ;; *) printf 'err[check.type-mismatch]: type mismatch\\n' >&2; exit 2 ;; esac
case $text in *UNSUPPORTED*) printf 'err[check.local-inference]: generic callable body requires something\\n' >&2; exit 2 ;; esac
case $text in *AMBIGUOUS*) printf 'err[check.ambiguous-overload]: method receiver has no unique registered operation\\n  main.xsh:3:5\\n    x.byte_at(i)\\n    ^^^^^^^^^^^^ no unique operation\\n' >&2; exit 2 ;; esac
case $text in *BROKEN*) printf 'err[check.parse]: broken\\n' >&2; exit 2 ;; esac
exit 0
"""

const SOURCE = "pure a(x: Int) -> Int { x }\npure b(y: Str) -> Str { y }\n"
const HEADER = "site\tproject\tpath\tkind\tdeclaration_kind\tvisibility\tedit_start\tedit_end\n"

type Span = {start: Int, end: Int}

type Fixture = {root: Path, xsht: Path, scratch: Path, base: Path}

type Outcome = {measured: erase_sites.Measured, summary: Str}

proc fixture(ctx: TestContext, name: Str, source: Str) [fs, error] -> Result[Fixture, Error] {
  let base = test.temp_dir(ctx, name:)?
  let root = fp"{base}/project"
  root.mkdir()
  fp"{root}/main.xsh".write(source)
  let xsht = fp"{base}/xsht"
  xsht.write(FAKE_XSHT, mode: 0o755)
  Ok(Fixture(root:, xsht:, scratch: fp"{base}/scratch", base:))
}

proc run_tool(setup: Fixture, spans: List[Span]) [fs, process, env, time, error] -> Result[Outcome, Error] {
  let rows = [
    f"{index}\tp\tmain.xsh\tparameter\tpure\tprivate\t{spans[index].start}\t{spans[index].end}\n"
    for index in range(spans.len())
  ]
  let inventory = fp"{setup.base}/sites.tsv"
  inventory.write(HEADER + rows.join(""))
  let sites = erase_sites.read_sites(inventory)?
  setup.scratch.mkdir()
  let measured = erase_sites.measure(sites, {p: setup.root}, setup.xsht.display(), setup.scratch, 2, 30)?
  Ok(Outcome(measured:, summary: erase_sites.summarize(measured)))
}

pure span(source: Str, needle: Str) -> Span {
  let start = source.find(needle) ?? -1
  Span(start:, end: start + needle.byte_len())
}

test test_an_erasure_that_breaks_the_check_is_reported_with_its_first_error { |ctx|
  let setup = fixture(ctx, "erase-sites-first-error", SOURCE)?
  let result = run_tool(setup, [span(SOURCE, ": Int"), span(SOURCE, ": Str")])?
  var statuses = {
    [single.site.get("site")?]: f"{single.status} {single.codes.join(",")}"
    for single in result.measured.singles
  }
  assert statuses.get("0")? == "pass ", statuses.get("0")?
  assert statuses.get("1")? == "fail check.type-mismatch", statuses.get("1")?
  assert "1/2 pass" in result.summary, result.summary
  assert "1 parameter check.type-mismatch" in result.summary, result.summary
}

test test_joint_erasure_applies_only_sites_that_passed_alone_and_restores_the_tree { |ctx|
  let setup = fixture(ctx, "erase-sites-joint", SOURCE)?
  let result = run_tool(setup, [span(SOURCE, ": Int"), span(SOURCE, "-> Int")])?
  let joint = result.measured.joint
  assert joint.len() == 1
  assert joint[0].project == "p" and joint[0].path == "main.xsh"
  assert joint[0].count == 2 and joint[0].status == "pass", f"{joint[0].count} {joint[0].status}"
  assert fp"{setup.root}/main.xsh".read_text()? == SOURCE
  assert "p/main.xsh: 2 sites, pass" in result.summary, result.summary
}

test test_local_inference_failures_are_grouped_by_their_message { |ctx|
  let source = SOURCE + "UNSUPPORTED\n"
  let setup = fixture(ctx, "erase-sites-local-inference", source)?
  let result = run_tool(setup, [span(source, ": Int")])?
  assert result.measured.singles[0].codes == ["check.local-inference: generic callable body requires something"]
  assert "check.local-inference: generic callable body requires something" in result.summary, result.summary
}

test test_ambiguous_overloads_are_grouped_by_the_called_method { |ctx|
  let source = SOURCE + "AMBIGUOUS\n"
  let setup = fixture(ctx, "erase-sites-ambiguous", source)?
  let result = run_tool(setup, [span(source, ": Int")])?
  assert result.measured.singles[0].codes == ["check.ambiguous-overload: byte_at"]
  assert "1 parameter check.ambiguous-overload: byte_at" in result.summary, result.summary
}

# The joint line counts each diagnostic as the Python script printed its `Counter` dictionary.
test test_a_failing_joint_erasure_prints_its_diagnostic_counts { |ctx|
  let source = SOURCE + "BROKEN-unless-Int\n"
  let setup = fixture(ctx, "erase-sites-joint-counts", source)?
  let summary = erase_sites.summarize(
    erase_sites.Measured(
      singles: [],
      joint: [
        erase_sites.Joint(
          project: "p",
          path: "main.xsh",
          count: 3,
          status: "fail",
          codes: [
            "check.parse",
            "check.it's",
            "check.parse",
          ],
        ),
      ],
    ),
  )
  assert summary == "single-site erasure: 0/0 pass\nfailing causes:\njoint erasure of every site that passed alone:\n  p/main.xsh: 3 sites, fail {'check.parse': 2, \"check.it's\": 1}\n", summary
  assert setup.root.exists()?
}

# The entry script reports usage errors as `argparse` did and prints the summary on success.
test test_the_entry_script_keeps_the_command_line { |ctx|
  let setup = fixture(ctx, "erase-sites-entry", SOURCE)?
  let entry = fp"{ctx.core_dir.parent()}/dev/performance/corpus/erase_sites.xsh"
  let refused = run.capture --text $ctx.xsh_bin $entry -- $setup.base
  assert refused.status.exit_code()? == 2
  assert refused.stderr.ends_with(
    "erase_sites.xsh: error: the following arguments are required: --root, --xsht, --scratch\n",
  ), refused.stderr
  let start = SOURCE.find(": Int") ?? 0
  let inventory = fp"{setup.base}/sites.tsv"
  inventory.write(HEADER + f"0\tp\tmain.xsh\tparameter\tpure\tprivate\t{start}\t{start + 5}\n")
  let done = run.capture --text $ctx.xsh_bin $entry -- $inventory --root f"p={setup.root}" --xsht $setup.xsht \
    --scratch f"{setup.base}/scratch" --jobs 1
  assert done.status.ok, done.stderr
  assert done.stdout == "single-site erasure: 1/1 pass\n  1/1 parameter pure private\nfailing causes:\njoint erasure of every site that passed alone:\n  p/main.xsh: 1 sites, pass\n", done.stdout
  let left = fs.children(fp"{setup.base}/scratch")? |> count()
  assert left == 0
}
