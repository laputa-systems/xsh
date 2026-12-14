##! Dev scoreboard for showcase/jq.xsh against jq's own upstream test corpus.
##!
##! Mirrors jq's `--run-tests` (src/jq_test.c): outputs are compared by value,
##! not textually, so `19.0` and `19` match and object key order is ignored.
##! This is the per-tranche gate: run it before and after each tranche and watch
##! the pass count rise with no regressions.
##!
##! Usage: `xsh dev/jq_score.xsh -- [TESTFILE] [--bin PATH] [--start N] [--end N]
##! [--show-fails N] [--list-fails]`, from the repository root, since each case
##! runs `showcase/jq.xsh` by that relative path. TESTFILE defaults to
##! `~/d/jq/tests/jq.test` and the binary to `target/debug/xsh`.

## One case of a jq test file: the line of its program, the `%%FAIL` mode, the
## program, its input and the expected output lines.
export type Case = {line: Int, fail_mode: Str?, program: Str, input: Str, expected: List[Str]}

## What a case printed: its exit status (-1 when it timed out), its output
## lines and its first line of diagnostics.
export type Observed = {code: Int, out: List[Str], err: Str}

type Failure = {case: Case, observed: Observed}

const CASE_TIMEOUT = 5s

## The cases of a jq test file. A case is a program line, an input line and the
## expected output lines up to a blank or comment line; `%%FAIL` before it
## says the program must error.
export pure parse_tests(text: Str) -> List[Case] {
  let lines = text.lines()
  let n = lines.len()
  var cases: List[Case] = []
  var i = 0
  while i < n {
    let line = lines[i]
    if line.trim() == "" or line.trim().starts_with("#") {
      i += 1
      continue
    }

    var fail_mode: Str? = null
    if line.trim() == "%%FAIL" or line.trim() == "%%FAIL IGNORE MSG" {
      fail_mode = if "IGNORE" in line { "ignore" } else { "msg" }
      i += 1
    }

    let number = i + 1
    let program = lines[i]
    i += 1
    break when i >= n
    let input = lines[i]
    i += 1
    var expected = []
    while i < n and lines[i].trim() != "" and !lines[i].trim().starts_with("#") {
      expected += [lines[i]]
      i += 1
    }

    cases += [Case(line: number, fail_mode:, program:, input:, expected:)]
  }

  cases
}

# A JSON number as a double, as jq compares numbers; null for any other value.
pure as_double(value: Any) -> Float? {
  if let Ok(whole) = value.require(Int) {
    return whole.float()
  }

  if let Ok(real) = value.require(Float) {
    return real
  }

  null
}

## Whether two JSON values are equal as jq's `jv_equal` sees them: numbers
## compare as doubles, objects ignore key order, and a Boolean equals only
## itself.
export pure jv_equal(a: Any, b: Any) -> Bool {
  if let Ok(left) = a.require(Bool) {
    if let Ok(right) = b.require(Bool) {
      return left == right
    }

    return false
  }

  return false when b.require(Bool) is Ok(_)

  let x = as_double(a)
  let y = as_double(b)
  return x == y when x != null and y != null

  if let Ok(left) = a.require(List[Any]) {
    guard let right = b.require(List[Any]) else { return false }
    return false when left.len() != right.len()
    for i in range(left.len()) {
      return false when !jv_equal(left[i], right[i])
    }

    return true
  }

  if let Ok(left) = a.require(Map[Any]) {
    guard let right = b.require(Map[Any]) else { return false }
    return false when left.keys() != right.keys()
    for key in left.keys() {
      return false when !jv_equal(left.get(key) ?? null, right.get(key) ?? null)
    }

    return true
  }

  a == b
}

## Whether two output lines hold equal JSON values. Lines that are not both
## JSON are equal only as text.
export pure same_output(actual: Str, expected: Str) -> Bool {
  if let Ok(a) = json.decode(actual) {
    if let Ok(e) = json.decode(expected) {
      return jv_equal(a, e)
    }
  }

  actual == expected
}

## Whether a case passed: a `%%FAIL` case must exit nonzero, any other case
## must exit zero and print the expected values.
export pure passes(case: Case, observed: Observed) -> Bool {
  guard case.fail_mode == null else { return observed.code != 0 }

  return false when observed.code != 0 or observed.out.len() != case.expected.len()
  for i in range(observed.out.len()) {
    return false when !same_output(observed.out[i], case.expected[i])
  }

  true
}

proc run_case(bin: Path, program: Str, input: Str, scratch: Path) [fs, process, error] -> Result[Observed, Error] {
  let file = fp"{scratch}/input"
  file.write(input + "\n")
  let outcome = try run.capture --text --timeout=CASE_TIMEOUT $bin showcase/jq.xsh -- -c $program < $file
  if let Ok(done) = outcome {
    Ok(Observed(done.status.exit_code() ?? -1, done.stdout.lines(), done.stderr))
  } else {
    Ok(Observed(-1, [], "TIMEOUT"))
  }
}

# A string as Python's `repr` writes it: single quotes unless the text holds
# a single quote and no double quote, with backslash, tab and return escaped.
pure quoted(text: Str) -> Str {
  let quote = if "'" in text and !("\"" in text) { "\"" } else { "'" }
  let escaped = text.replace("\\", with: "\\\\").replace("\t", with: "\\t").replace("\r", with: "\\r")
  quote + escaped.replace(quote, with: "\\" + quote) + quote
}

# A list of strings as Python's `repr` writes it.
pure listing(items: List[Str]) -> Str {
  "[" + [quoted(item) for item in items].join(", ") + "]"
}

proc show(failure: Failure) [io] {
  let {case, observed, ..} = failure
  print f"--- L{case.line} (exit {observed.code}) ---"
  print f"  prog : {case.program}"
  print f"  input: {case.input}"
  print f"  want : {listing(case.expected)}"
  print f"  got  : {listing(observed.out)}"
  let first = observed.err.trim().lines()
  print f"  err  : {first[0]}" when !first.is_empty()
}

type Options = {testfile: Str, bin: Path, start: Int, end: Int, show_fails: Int, list_fails: Bool}

proc main(...argv: List[Str]) [fs, process, io, env, error] {
  let options: Options = cli.parse(
    argv,
    {
      testfile: {form: "TESTFILE", default: ""},
      bin: {form: "--bin PATH", kind: "Path", default: p"target/debug/xsh"},
      start: {form: "--start N", default: 0},
      end: {form: "--end N", default: 1000000000},
      show_fails: {form: "--show-fails N", default: 0},
      list_fails: {form: "--list-fails", default: false},
    },
  )?
  let home = env.get_or("HOME", "")?
  let corpus = if options.testfile == "" { fp"{home}/d/jq/tests/jq.test" } else { fp"{options.testfile}" }
  var passed = 0
  var total = 0
  var failures: List[Failure] = []
  tempdir scratch {
    for case in parse_tests(corpus.read_text()?) {
      continue when case.line < options.start or case.line > options.end
      total += 1
      let observed = run_case(options.bin, case.program, case.input, scratch)?
      if passes(case, observed) {
        passed += 1
      } else {
        failures += [Failure(case:, observed:)]
      }
    }
  }

  if options.list_fails {
    for failure in failures {
      print f"L{failure.case.line}: {failure.case.program}"
    }
  }

  for failure in failures |> take(options.show_fails) {
    show(failure)
  }

  print f"{passed} / {total} passed ({total - passed} failed)"
}
