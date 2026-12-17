##! Native tests of `dev/performance/corpus/erase_sites.xsh`, which measures how
##! many inventory annotation sites a compiler lets a source tree drop. A fake
##! `xsht` stands for the compiler: it accepts a source that still holds a
##! `: Str` and names the error that the source asks for.

type Run = {code: Int, stdout: Str, stderr: Str}

# A tree and the inventory over it, with the files that a run leaves behind.
type Case = {run: Run, root: Path, scratch: Path}

# The byte span that one inventory site erases.
type Span = {start: Int, end: Int}

const SOURCE = "pure a(x: Int) -> Int { x }\npure b(y: Str) -> Str { y }\n"

const HEADER = "site\tproject\tpath\tkind\tdeclaration_kind\tvisibility\tedit_start\tedit_end\n"

# The fake compiler. The first argument is `check` and the second the source.
const FAKE_XSHT = r"""#!/bin/sh
[ "$1" = check ] || exit 9
text=$(cat "$2")
case $text in
  *": Str"*) ;;
  *QUOTES*) printf "err[check.local-inference]: it's \"q\" \\\\ back\nnoise line\nerr[check.local-inference]: it's \"q\" \\\\ back\nerr[check.type-mismatch]: m\n" >&2; exit 2 ;;
  *) printf 'err[check.type-mismatch]: type mismatch\n' >&2; exit 2 ;;
esac
case $text in
  *MIXED_UTF8*) printf 'err[check.local-inference]: caf\303\251 \377\n' >&2; exit 2 ;;
  *UNSUPPORTED*) printf 'err[check.local-inference]: generic callable body requires something\n' >&2; exit 2 ;;
  *AMBIGUOUS*) printf 'err[check.ambiguous-overload]: method receiver has no unique registered operation\n  main.xsh:3:5\n    x.byte_at(i)\n    ^^^^^^^^^^^^ no unique operation\n' >&2; exit 2 ;;
  *BROKEN*) printf 'err[check.parse]: broken\n' >&2; exit 2 ;;
  *SLOW*) exec sleep 30 ;;
  *NOISY*) printf 'warn: nothing\nerr[check.a]: one\nerr[check.b]: two\n  l1\n  l2\n  l3\nerr[check.a]: three\n' >&2; exit 2 ;;
  *LATE*) printf 'err[check.a]: only a header\n  l1\n' >&2; exit 2 ;;
esac
exit 0
"""

const USAGE = "usage: erase_sites.xsh [-h] --root PROJECT=DIR --xsht XSHT --scratch SCRATCH\n                       [--jobs JOBS] [--timeout TIMEOUT] [--kind KIND]\n                       inventory\n"

pure at(text: Str, needle: Str, from = 0) -> Int {
  text.find(needle, start: from) ?? -1
}

pure span_of(needle: Str, width: Int) -> Span {
  let start = at(SOURCE, needle)
  Span(start:, end: start + width)
}

proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# Runs `erase_sites.xsh` with the xsh of this test.
proc entry(ctx: TestContext, args: List[Str]) [fs, process, env, error] -> Result[Run, Error] {
  let repo = repository(ctx)?
  let path = fp"{repo}/dev/performance/corpus/erase_sites.xsh"
  let result = run.capture --text --timeout=120s $ctx.xsh_bin $path -- @args
  Ok(Run(code: result.status.shell_code()?, stdout: result.stdout, stderr: result.stderr))
}

# Writes the project, the fake compiler and the inventory below a fresh
# directory and runs the tool over it with two workers.
proc measure(
  ctx: TestContext,
  name: Str,
  source: Str,
  spans: List[Span],
  extra: List[Str],
) [fs, process, env, error] -> Result[Case, Error] {
  let base = test.temp_dir(ctx, name:)?.resolve()?
  let root = fp"{base}/project"
  root.mkdir()
  fp"{root}/main.xsh".write(source)
  let xsht = fp"{base}/xsht"
  xsht.write(FAKE_XSHT, mode: 0o755)
  var rows = ""
  for index in range(spans.len()) {
    rows += f"{index}\tp\tmain.xsh\tparameter\tpure\tprivate\t{spans[index].start}\t{spans[index].end}\n"
  }

  let inventory = fp"{base}/sites.tsv"
  inventory.write(HEADER + rows)
  let scratch = fp"{base}/scratch"
  let args = [
    f"{inventory}",
    "--root",
    f"p={root}",
    "--xsht",
    f"{xsht}",
    "--scratch",
    f"{scratch}",
    "--jobs",
    "2",
    "--timeout",
    "30",
    @extra,
  ]
  Ok(Case(run: entry(ctx, args)?, root:, scratch:))
}

proc scratch_entries(scratch: Path) [fs, error] -> Result[Int, Error] {
  Ok(fs.children(scratch)? |> count())
}

test test_an_erasure_that_breaks_the_check_is_reported_with_its_first_error { |ctx|
  let spans = [span_of(": Int", 5), span_of(": Str", 5)]
  let case = measure(ctx, "breaks", SOURCE, spans, [])?
  assert case.run.code == 0, case.run.stderr
  assert case.run.stderr == ""
  let expected = [
    "single-site erasure: 1/2 pass",
    "  1/2 parameter pure private",
    "failing causes:",
    "  1 parameter check.type-mismatch",
    "joint erasure of every site that passed alone:",
    "  p/main.xsh: 1 sites, pass",
  ]
  assert case.run.stdout == expected.join("\n") + "\n", case.run.stdout
}

test test_joint_erasure_applies_only_sites_that_passed_alone_and_restores_the_tree { |ctx|
  let spans = [span_of(": Int", 5), span_of("-> Int", 7)]
  let case = measure(ctx, "joint", SOURCE, spans, [])?
  assert case.run.code == 0, case.run.stderr
  assert "p/main.xsh: 2 sites, pass\n" in case.run.stdout, case.run.stdout
  assert fp"{case.root}/main.xsh".read_text()? == SOURCE
  assert scratch_entries(case.scratch)? == 0
}

test test_local_inference_failures_are_grouped_by_their_message { |ctx|
  let source = SOURCE + "UNSUPPORTED\n"
  let case = measure(ctx, "inference", source, [span_of(": Int", 5)], [])?
  assert case.run.code == 0, case.run.stderr
  let cause = "check.local-inference: generic callable body requires something"
  assert f"  1 parameter {cause}\n" in case.run.stdout, case.run.stdout
  assert "joint erasure of every site that passed alone:\n" == case.run.stdout.split("failing causes:\n")[1].split(
    "  1 parameter",
  )[1].split(cause + "\n")[1]
}

test test_malformed_stderr_does_not_discard_valid_utf8 { |ctx|
  let case = measure(ctx, "mixed-utf8", SOURCE + "MIXED_UTF8\n", [span_of(": Int", 5)], [])?
  assert case.run.code == 0, case.run.stderr
  assert case.run.stderr == ""
  assert "  1 parameter check.local-inference: café \u{fffd}\n" in case.run.stdout, case.run.stdout
}

test test_ambiguous_overloads_are_grouped_by_the_called_method { |ctx|
  let source = SOURCE + "AMBIGUOUS\n"
  let case = measure(ctx, "ambiguous", source, [span_of(": Int", 5)], [])?
  assert case.run.code == 0, case.run.stderr
  assert "  1 parameter check.ambiguous-overload: byte_at\n" in case.run.stdout, case.run.stdout
}

test test_other_codes_are_grouped_by_code_alone_and_the_first_error_names_the_cause { |ctx|
  let case = measure(ctx, "broken", SOURCE + "BROKEN\n", [span_of(": Int", 5)], [])?
  assert "  1 parameter check.parse\n" in case.run.stdout, case.run.stdout
  let noisy = measure(ctx, "noisy", SOURCE + "NOISY\n", [span_of(": Int", 5)], [])?
  assert "  1 parameter check.a\n" in noisy.run.stdout, noisy.run.stdout
  let late = measure(ctx, "late", SOURCE + "LATE\n", [span_of(": Int", 5)], [])?
  assert "  1 parameter check.a\n" in late.run.stdout, late.run.stdout
}

test test_a_joint_failure_names_each_cause_once_with_its_count_as_a_python_dict { |ctx|
  let source = "pure b(y: Str) -> Str { y }\npure c(z: Str) -> Int { 0 }\n"
  let first = at(source, ": Str")
  let second = at(source, ": Str", from: first + 1)
  let spans = [Span(start: first, end: first + 5), Span(start: second, end: second + 5)]
  let plain = measure(ctx, "joint-plain", source, spans, [])?
  assert plain.run.code == 0, plain.run.stderr
  assert "single-site erasure: 2/2 pass\n" in plain.run.stdout, plain.run.stdout
  assert "  p/main.xsh: 2 sites, fail {'check.type-mismatch': 1}\n" in plain.run.stdout, plain.run.stdout
  let quoted = measure(ctx, "joint-quotes", source + "QUOTES\n", spans, [])?
  let cause = "{'check.local-inference: it\\'s \"q\" \\\\ back': 2, 'check.type-mismatch': 1}"
  assert f"  p/main.xsh: 2 sites, fail {cause}\n" in quoted.run.stdout, quoted.run.stdout
}

test test_a_check_past_the_timeout_is_a_timeout_failure { |ctx|
  let case = measure(ctx, "timeout", SOURCE + "SLOW\n", [span_of(": Int", 5)], ["--timeout", "1"])?
  assert case.run.code == 0, case.run.stderr
  assert "single-site erasure: 0/1 pass\n" in case.run.stdout, case.run.stdout
  assert "  1 parameter timeout\n" in case.run.stdout, case.run.stdout
  assert scratch_entries(case.scratch)? == 0
}

test test_the_kind_option_measures_only_those_kinds { |ctx|
  let spans = [span_of(": Int", 5), span_of(": Str", 5)]
  let none = measure(ctx, "kind-none", SOURCE, spans, ["--kind", "return"])?
  assert none.run.stdout == "single-site erasure: 0/0 pass\nfailing causes:\njoint erasure of every site that passed alone:\n", none.run.stdout
  let some = measure(ctx, "kind-some", SOURCE, spans, ["--kind", "return", "--kind", "parameter"])?
  assert "single-site erasure: 1/2 pass\n" in some.run.stdout, some.run.stdout
}

test test_the_result_does_not_depend_on_the_number_of_workers { |ctx|
  let spans = [span_of(": Int", 5), span_of(": Str", 5), span_of("-> Int", 7), span_of("-> Str", 7), span_of("x }", 1)]
  let single = measure(ctx, "one-worker", SOURCE, spans, ["--jobs", "1"])?
  let many = measure(ctx, "five-workers", SOURCE, spans, ["--jobs", "5"])?
  assert single.run.code == 0, single.run.stderr
  assert single.run.stdout == many.run.stdout, many.run.stdout
}

test test_a_missing_project_root_or_inventory_or_compiler_is_a_failure_that_cleans_up { |ctx|
  let case = measure(ctx, "missing-compiler", SOURCE, [span_of(": Int", 5)], ["--xsht", "/nonexistent/xsht"])?
  assert case.run.code == 1
  assert case.run.stdout == ""
  assert case.run.stderr != ""
  assert scratch_entries(case.scratch)? == 0
  let base = test.temp_dir(ctx, name: "missing-inputs")?.resolve()?
  let absent = entry(ctx, [f"{base}/absent.tsv", "--root", f"p={base}", "--xsht", "x", "--scratch", f"{base}/scratch"])?
  assert absent.code == 1
  assert absent.stdout == ""
  fp"{base}/sites.tsv".write(HEADER + "0\tp\tmain.xsh\tparameter\tpure\tprivate\t1\t2\n")
  let unrooted = entry(ctx, [f"{base}/sites.tsv", "--root", f"q={base}", "--xsht", "x", "--scratch", f"{base}/scratch"])?
  assert unrooted.code == 1
  assert unrooted.stdout == ""
  let workerless = measure(ctx, "no-workers", SOURCE, [span_of(": Int", 5)], ["--jobs", "0"])?
  assert workerless.run.code == 1
  assert "max_workers must be greater than 0\n" in workerless.run.stderr, workerless.run.stderr
  assert scratch_entries(workerless.scratch)? == 0
}

test test_help_prints_the_python_help_text_and_exits_zero { |ctx|
  let expected = USAGE + "\nMeasure how many inventory annotation sites a compiler lets a source tree\ndrop. Each site is erased alone, then every site that passed alone is erased\ntogether. Nothing is recorded: the summary goes to standard output and the\nscratch trees, built from hard links, are removed on exit.\n\npositional arguments:\n  inventory\n\noptions:\n  -h, --help          show this help message and exit\n  --root PROJECT=DIR\n  --xsht XSHT\n  --scratch SCRATCH\n  --jobs JOBS\n  --timeout TIMEOUT\n  --kind KIND         measure only these site kinds\n"
  for words in [["-h"], ["--help"], ["--he"], ["a", "--root", "p=q", "-h"]] {
    let help = entry(ctx, words)?
    assert help.code == 0, words.join(" ")
    assert help.stdout == expected, words.join(" ") + ": " + help.stdout
    assert help.stderr == ""
  }
}

test test_command_line_refusals_exit_two_with_the_usage_and_the_reason { |ctx|
  let cases = [
    {
      words: [],
      reason: "the following arguments are required: inventory, --root, --xsht, --scratch",
    },
    {
      words: [
        "i",
      ],
      reason: "the following arguments are required: --root, --xsht, --scratch",
    },
    {
      words: [
        "i",
        "--root",
        "p=q",
        "--xsht",
        "x",
        "--scratch",
        "s",
        "--jobs",
        "many",
      ],
      reason: "argument --jobs: invalid int value: 'many'",
    },
    {
      words: [
        "i",
        "--root",
        "p=q",
        "--xsht",
        "x",
        "--scratch",
        "s",
        "--timeout",
        "1.5",
      ],
      reason: "argument --timeout: invalid int value: '1.5'",
    },
    {
      words: [
        "i",
        "--root",
        "p=q",
        "--xsht",
        "x",
        "--scratch",
      ],
      reason: "argument --scratch: expected one argument",
    },
    {
      words: [
        "i",
        "--root",
        "p=q",
        "--xsht",
        "x",
        "--scratch",
        "s",
        "extra",
        "--bogus",
      ],
      reason: "unrecognized arguments: extra --bogus",
    },
    {
      words: [
        "i",
        "--x",
        "x",
        "--s",
        "s",
        "--r",
        "p=q",
        "--k",
        "a",
        "--unknown",
      ],
      reason: "unrecognized arguments: --unknown",
    },
  ]
  for case in cases {
    let refused = entry(ctx, case.words)?
    assert refused.code == 2, case.words.join(" ") + ": " + refused.stdout
    assert refused.stdout == ""
    assert refused.stderr == USAGE + f"erase_sites.xsh: error: {case.reason}\n", case.words.join(" ") + ": " + refused.stderr
  }
}
