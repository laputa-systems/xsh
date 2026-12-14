use jq_score as score

const CORPUS = """# Simple values. Input is irrelevant.

true
null
true

# Several outputs, then the end of the file without a blank line
.[]
[1,2.0]
1
2

%%FAIL
{(0):1}
null
jq: error: Object keys must be strings at <top-level>, line 1:

  %%FAIL IGNORE MSG
.a
1

# A program line without its input line ends the file
orphan"""

const FAKE_JQ = """#!/bin/sh
# Stands in for xsh: argv is showcase/jq.xsh -- -c PROGRAM, input on stdin.
test "$1 $2 $3" = "showcase/jq.xsh -- -c" || exit 9
case "$4" in
  .) cat ;;
  .[]) tr -d '[]' | tr ',' '\n' ;;
  fail) echo oops >&2; exit 3 ;;
  wrong) echo '"other"' ;;
  *) exit 0 ;;
esac
"""

const SCORED = """.
{"b":2,"a":1}
{"a":1,"b":2}

.[]
[1,2]
1
2

fail
null

%%FAIL
fail
null

%%FAIL
.
null

wrong
null
"x"
"""

test test_the_corpus_is_split_into_cases_with_their_line_numbers_and_fail_modes {
  let cases = score.parse_tests(CORPUS)
  assert cases.len() == 4
  assert cases[0].line == 3 and cases[0].program == "true" and cases[0].input == "null"
  assert cases[0].expected == ["true"] and cases[0].fail_mode == null
  assert cases[1].line == 8 and cases[1].expected == ["1", "2"]
  assert cases[2].line == 14 and cases[2].fail_mode == "msg" and cases[2].program == "{(0):1}"
  assert cases[2].expected == ["jq: error: Object keys must be strings at <top-level>, line 1:"]
  assert cases[3].line == 19 and cases[3].fail_mode == "ignore" and cases[3].expected == []
}

test test_values_compare_as_jq_compares_them {
  let equal = [
    ["19", "19.0"], ["{\"a\":1,\"b\":[1,2]}", "{\"b\":[1.0,2],\"a\":1}"],
    ["[0.1,1000000000000000002]", "[1e-1, 1000000000000000000]"], ["\"x\"", "\"x\""], ["null", "null"],
    ["not json", "not json"], ["[]", "[ ]"],
  ]
  for pair in equal {
    assert score.same_output(pair[0], pair[1]), f"{pair[0]} should equal {pair[1]}"
  }

  let different = [
    ["true", "1"], ["1", "true"], ["false", "0"], ["null", "false"], ["\"1\"", "1"], ["[1,2]", "[2,1]"], ["[1]", "[1,1]"],
    ["{\"a\":1}", "{\"a\":1,\"b\":2}"], ["{\"a\":1}", "{\"b\":1}"], ["not json", "also not json"], ["[1,", "[1,2]"],
  ]
  for pair in different {
    assert !score.same_output(pair[0], pair[1]), f"{pair[0]} should differ from {pair[1]}"
  }
}

test test_a_case_passes_on_its_exit_status_and_output_values {
  let cases = score.parse_tests(CORPUS)
  let ok = score.Observed(0, ["1", "2.0"], "")
  assert score.passes(cases[1], ok)
  assert !score.passes(cases[1], score.Observed(0, ["1"], ""))
  assert !score.passes(cases[1], score.Observed(1, ["1", "2"], ""))
  assert !score.passes(cases[1], score.Observed(-1, [], "TIMEOUT"))
  # A %%FAIL case passes on any nonzero status and ignores the output.
  assert score.passes(cases[2], score.Observed(3, [], "boom"))
  assert score.passes(cases[2], score.Observed(-1, [], "TIMEOUT"))
  assert !score.passes(cases[2], score.Observed(0, ["x"], ""))
}

# The scoring script's own path, and a corpus beside a fake xsh that answers
# the program names in it.
proc fixture(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name: "jq-score")?
  fp"{root}/fake-xsh".write(FAKE_JQ, mode: 0o755)
  let corpus = fp"{root}/jq.test"
  corpus.write(SCORED)
  corpus
}

pure scorer(ctx: TestContext) -> Path {
  fp"{ctx.file.parent().parent()}/jq_score.xsh"
}

test test_a_run_reports_passed_over_total { |ctx|
  let corpus = fixture(ctx)?
  let bin = fp"{corpus.parent()}/fake-xsh"
  let script = scorer(ctx)
  let out = run.capture --text $ctx.xsh_bin $script -- $corpus --bin $bin
  assert out.status.exited_with(0), out.stderr
  assert out.stdout == "3 / 6 passed (3 failed)\n", out.stdout
  assert out.stderr == "", out.stderr
}

test test_failures_are_listed_in_order_and_shown_in_python_repr { |ctx|
  let corpus = fixture(ctx)?
  let bin = fp"{corpus.parent()}/fake-xsh"
  let script = scorer(ctx)
  let listed = run.capture --text $ctx.xsh_bin $script -- $corpus --bin $bin --list-fails
  assert listed.stdout == "L10: fail\nL18: .\nL21: wrong\n3 / 6 passed (3 failed)\n", listed.stdout

  # --show-fails N shows the first N failures after the list.
  let shown = run.capture --text $ctx.xsh_bin $script -- $corpus --bin $bin --show-fails 2
  let expected = """--- L10 (exit 3) ---
  prog : fail
  input: null
  want : []
  got  : []
  err  : oops
--- L18 (exit 0) ---
  prog : .
  input: null
  want : []
  got  : ['null']
3 / 6 passed (3 failed)
"""
  assert shown.stdout == expected, shown.stdout
}

test test_start_and_end_select_cases_by_the_line_of_their_program { |ctx|
  let corpus = fixture(ctx)?
  let bin = fp"{corpus.parent()}/fake-xsh"
  let script = scorer(ctx)
  let middle = run.capture --text $ctx.xsh_bin $script -- $corpus --bin $bin --start 5 --end 12 --list-fails
  assert middle.stdout == "L10: fail\n1 / 2 passed (1 failed)\n", middle.stdout
  let none = run.capture --text $ctx.xsh_bin $script -- $corpus --bin $bin --start 100
  assert none.stdout == "0 / 0 passed (0 failed)\n", none.stdout
}

test test_a_missing_corpus_fails_without_a_score { |ctx|
  let root = test.temp_dir(ctx, name: "jq-score-missing")?
  let script = scorer(ctx)
  let absent = fp"{root}/absent.test"
  let out = run.capture --text $ctx.xsh_bin $script -- $absent
  assert !out.status.exited_with(0)
  assert out.stdout == "", out.stdout
  assert "absent.test" in out.stderr, out.stderr
}

test test_the_showcase_jq_scores_against_a_small_corpus { |ctx|
  let root = test.temp_dir(ctx, name: "jq-score-real")?
  let corpus = fp"{root}/jq.test"
  corpus.write(""".a
{"a":[1,2]}
[1,2]

map(.+1)
[1,2]
[2,3]

%%FAIL
error("x")
null

.a
{"a":1}
2
""")
  let repository = ctx.file.parent().parent().parent()
  let script = scorer(ctx)
  let bin = ctx.xsh_bin
  let out = cd (repository) { run.capture --text $bin $script -- $corpus --bin $bin --list-fails }?
  assert out.status.exited_with(0), out.stderr
  assert out.stdout == "L13: .a\n3 / 4 passed (1 failed)\n", out.stdout
}
