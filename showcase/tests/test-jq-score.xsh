use showcase.jq_score

const sample = """# a comment
  # an indented comment

.
{"a":1}
{"a":1}

%%FAIL
{(0):1}
jq: error: Object keys must be strings

  %%FAIL IGNORE MSG
. as [] | 1
null
first
second
# stops the expected lines
.[0]
[1,2]
"""

test test_parse_tests_reads_cases_and_line_numbers {
  let cases = jq_score.parse_tests(sample)
  assert cases.len() == 4

  assert cases[0] == jq_score.Case(line: 4, fail_mode: null, program: ".", input: "{\"a\":1}", expected: ["{\"a\":1}"])
  assert cases[1] == jq_score.Case(
    line: 9,
    fail_mode: "msg",
    program: "{(0):1}",
    input: "jq: error: Object keys must be strings",
    expected: [],
  )
  # The marker may carry surrounding spaces; the program line is the next line.
  assert cases[2] == jq_score.Case(
    line: 13,
    fail_mode: "ignore",
    program: ". as [] | 1",
    input: "null",
    expected: ["first", "second"],
  )
  # A case at the end of the file needs no expected lines.
  assert cases[3] == jq_score.Case(line: 18, fail_mode: null, program: ".[0]", input: "[1,2]", expected: [])
}

test test_parse_tests_drops_a_program_without_input {
  assert jq_score.parse_tests(".\n") == []
  assert jq_score.parse_tests("%%FAIL\n") == []
  assert jq_score.parse_tests("") == []
  assert [c.line for c in jq_score.parse_tests(".\n1\n1\n\n.a\n")] == [1]
}

test test_parse_tests_splits_lines_as_python {
  # CRLF ends one line, a lone CR or U+2028 ends a line (the empty line after
  # U+2028 ends the case), and the final newline adds no empty line.
  let cases = jq_score.parse_tests(".\r\n1\r1\u{2028}\n.b\n2\n")
  assert cases.len() == 2
  assert cases[0].expected == ["1"]
  assert cases[1].line == 5
  assert jq_score.split_lines("a\n\nb\n") == ["a", "", "b"]
  assert jq_score.split_lines("a\u{c}b\u{85}c") == ["a", "b", "c"]
  assert jq_score.split_lines("") == []
}

test test_strip_matches_python_whitespace {
  assert jq_score.strip(" \t#x\u{1f} ") == "#x"
  assert jq_score.strip("\u{1c}\u{a0}") == ""
  assert jq_score.parse_tests("\u{1f}\n.\n1\n1\n")[0].line == 2
}

proc same(a: Str, b: Str) -> Result[Bool] {
  Ok(jq_score.jv_equal(jq_score.loads(a)?, jq_score.loads(b)?))
}

test test_jv_equal_compares_numbers_as_floats {
  assert same("19.0", "19")?
  assert same("1e2", "100")?
  assert same("-0", "0.0")?
  assert ! same("1", "1.5")?
  # Integers past 64 bits are numbers, compared after rounding to a float.
  assert same("123456789012345678901234567890", "1.2345678901234568e+29")?
  assert same("13911860366432393", "13911860366432392")?
  assert same("Infinity", "1e400")?
  assert ! same("NaN", "NaN")?

  # Values from native json.decode carry Int and Float; they compare the same way.
  let int_value = json.decode("19")?
  let float_value = json.decode("19.5")?
  let half: Any = 19.0
  assert jq_score.jv_equal(int_value, half)
  assert ! jq_score.jv_equal(int_value, float_value)
}

test test_jv_equal_walks_nested_values_and_ignores_key_order {
  assert same("{\"b\":[1,{\"c\":null}],\"a\":2.0}", "{\"a\":2,\"b\":[1.0,{\"c\":null}]}")?
  assert ! same("{\"a\":1}", "{\"a\":1,\"b\":1}")?
  assert ! same("{\"a\":1}", "{\"b\":1}")?
  assert ! same("[1,2]", "[2,1]")?
  assert ! same("[1]", "[1,1]")?
  assert ! same("[]", "{}")?
  # A repeated key keeps its last value, as in Python's json.loads.
  assert same("{\"a\":1,\"a\":2}", "{\"a\":2}")?
}

test test_jv_equal_keeps_booleans_and_null_apart {
  assert same("true", "true")?
  assert ! same("true", "false")?
  assert ! same("true", "1")?
  assert ! same("0", "false")?
  assert ! same("[false]", "[0]")?
  assert same("null", "null")?
  assert ! same("null", "false")?
  assert ! same("null", "0")?
  assert ! same("\"1\"", "1")?
  assert same("\"\\u00e9\"", "\"é\"")?
}

test test_loads_follows_python_json_syntax {
  for good in [" [1, 2] ", "-Infinity", "{\"a\" : [ ]}", "\"\\ud83d\\ude00\""] {
    assert jq_score.loads(good) is Ok(_), good
  }

  for bad in ["", "01", "1.", "[1,]", "{\"a\":1,}", "nan", "'a'", "[1] x", "abc", "\"a\tb\""] {
    assert jq_score.loads(bad) is Err(_), bad
  }
}

test test_non_json_lines_compare_as_text {
  assert jq_score.line_matches("abc", "abc")
  assert ! jq_score.line_matches("abc", "abd")
  assert ! jq_score.line_matches("1", "one")
  assert ! jq_score.line_matches("one", "1")
  # Whitespace differences matter only when a side is not JSON.
  assert jq_score.line_matches("[1, 2]", "[1,2]")
  assert ! jq_score.line_matches("a b", "a  b")
  assert jq_score.outputs_match(["1", "x"], ["1.0", "x"])
  assert ! jq_score.outputs_match(["1"], ["1", "2"])
}

test test_py_repr_list_matches_python {
  assert jq_score.py_repr_list([]) == "[]"
  assert jq_score.py_repr_list(["a", "it's", "\"q\"", "both ' \""]) == "['a', \"it's\", '\"q\"', 'both \\' \"']"
  assert jq_score.py_repr_list(["\\u00e9 é", "\t\u{7f}\u{a0}\u{2028}"]) == "['\\\\u00e9 é', '\\t\\x7f\\xa0\\u2028']"
}

# The scoreboard end to end against showcase/jq.xsh, with the default output,
# --list-fails and --show-fails.
test test_scoreboard_reports_passes_and_failures { |ctx|
  let cases = test.temp_file(
    ctx,
    name: "cases.test",
    contents: bytes.from_text("""# value comparison
{a: .}
1.0
{"a":1}

%%FAIL
{(0):1}
jq: error: Object keys must be strings

[.[] | . * 2]
[1,2]
[2,5]
"""),
  )?
  let xsh = ctx.xsh_bin
  let plain = run.text "xsh" showcase/jq-score.xsh -- $cases --bin $xsh
  assert plain == "2 / 3 passed (1 failed)\n"

  let report = run.text "xsh" showcase/jq-score.xsh -- $cases --bin=$xsh --list-fails --show-fails 1 --start 1 --end 99
  assert report == """L10: [.[] | . * 2]
--- L10 (exit 0) ---
  prog : [.[] | . * 2]
  input: [1,2]
  want : ['[2,5]']
  got  : ['[2,4]']
2 / 3 passed (1 failed)
"""

  let ranged = run.text "xsh" showcase/jq-score.xsh -- $cases --bin $xsh --sta 3 --end 9
  assert ranged == "1 / 1 passed (0 failed)\n"
}

test test_scoreboard_usage_errors_match_argparse {
  let usage = """usage: jq-score.xsh [-h] [--bin BIN] [--start START] [--end END]
                   [--show-fails SHOW_FAILS] [--list-fails]
                   [testfile]
"""

  for {argv, message} in [
    {argv: ["--start", "x"], message: "argument --start: invalid int value: 'x'"},
    {argv: ["--s", "1"], message: "ambiguous option: --s could match --start, --show-fails"},
    {argv: ["a", "b"], message: "unrecognized arguments: b"},
    {argv: ["--list-fails=1"], message: "argument --list-fails: ignored explicit argument '1'"},
    {argv: ["--bin"], message: "argument --bin: expected one argument"},
    {argv: ["--end", "--list-fails"], message: "argument --end: expected one argument"},
  ] {
    let out = run.capture --text "xsh" showcase/jq-score.xsh -- @argv
    assert out.status.exited_with(2), argv.join(" ")
    assert out.stdout == ""
    assert out.stderr == f"{usage}jq-score.xsh: error: {message}\n"
  }

  let help = run.text "xsh" showcase/jq-score.xsh -- -h
  assert help.starts_with(usage + "\npositional arguments:\n  testfile\n")
}
