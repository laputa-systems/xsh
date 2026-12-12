#!/usr/bin/env -S xsh --
# jq-score — conformance scoreboard for showcase/jq.xsh against jq's own tests.
# Usage: xsh showcase/jq-score.xsh -- [TESTFILE] [--bin PATH] [--start N] [--end N]
#                                     [--show-fails N] [--list-fails]
# Example: xsh showcase/jq-score.xsh -- ~/d/jq/tests/jq.test --bin target/release/xsh
#
# Runs every case of jq's upstream tests/jq.test as `BIN showcase/jq.xsh -- -c
# PROGRAM` from the current directory, with the input line and a newline on
# stdin and a 5 s limit, and compares the output with jq's `--run-tests` rules
# (src/jq_test.c): by value, as `jv_equal` does, so `19.0` equals `19` and object
# key order is ignored; a line that is not JSON is compared as text. A `%%FAIL`
# case passes when the program exits nonzero. This is the per-tranche gate: run it
# before and after each tranche and watch the pass count rise with no regressions.
#
# Defaults: TESTFILE=~/d/jq/tests/jq.test, --bin target/debug/xsh. Only cases whose
# program line lies in [--start, --end] run. --list-fails prints `L<line>: PROGRAM`
# for each failure; --show-fails N prints details of the first N. The arguments
# and every output line are those of the Python scoreboard it replaced
# (jq-score.py), argparse's usage errors included.
use jq_score

type Options = {testfile: Str, bin: Str, start: Int, end: Int, show_fails: Int, list_fails: Bool}

type Outcome = {code: Int, out: List[Str], err: Str}

const usage = """usage: jq-score.xsh [-h] [--bin BIN] [--start START] [--end END]
                   [--show-fails SHOW_FAILS] [--list-fails]
                   [testfile]"""

const help = """

positional arguments:
  testfile

options:
  -h, --help            show this help message and exit
  --bin BIN
  --start START
  --end END
  --show-fails SHOW_FAILS
  --list-fails"""

const options = ["--help", "--bin", "--start", "--end", "--show-fails", "--list-fails"]

proc usage_error(message: Str) [io] {
  eprint $usage
  eprint f"jq-score.xsh: error: {message}"
  exit 2
}

# Python's int() of a command-line word: surrounding whitespace, a sign, and
# decimal digits with single underscores between them.
pure py_int(word: Str) -> Int? {
  let text = word.trim()
  let sign = text.byte_at(0) ?? -1
  let digits = if sign == 43 or sign == 45 { text.byte_slice(1) } else { text }

  return null when digits == "" or digits.starts_with("_") or digits.ends_with("_") or "__" in digits

  var value = 0

  for k in range(digits.byte_len()) {
    let b = digits.byte_at(k) ?? -1

    continue when b == 95

    return null unless b >= 48 and b <= 57

    value = value * 10 + b - 48
  }

  if sign == 45 { 0 - value } else { value }
}

# argparse's view of a word: an option unless it is `-`, a negative number, or
# contains a space.
pure option_like(word: Str) -> Bool {
  word.starts_with("-") and word != "-" and " " not in word and py_int(word) == null
}

proc parse_options(argv: List[Str]) [env, error, io] -> Result[Options] {
  let home = env.get("HOME") ?? user.current()?.home.display()
  var bin = "target/debug/xsh"
  var start = 0
  var end = 1000000000
  var show_fails = 0
  var list_fails = false
  var positionals = []
  var extras = []
  var i = 0
  var only_positionals = false

  while i < argv.len() {
    let word = argv[i]
    i += 1

    if only_positionals or ! option_like(word) {
      positionals += [word]
      continue
    }

    if word == "--" {
      only_positionals = true
      continue
    }

    var name = word
    var explicit = null

    if word.starts_with("--") and "=" in word {
      let parts = word.split("=", maxsplit: 1)
      name = parts[0]
      explicit = parts[1]
    }

    if name == "-h" {
      name = "--help"
    } else if name != "--help" and word.starts_with("--") and name not in options {
      let matches = options |> where { |option| option.starts_with(name) }

      if matches.len() > 1 {
        usage_error(f"ambiguous option: {word} could match {matches.join(", ")}")
      }

      name = if matches.len() == 1 { matches[0] } else { "" }
    }

    if name not in options {
      extras += [word]
      continue
    }

    if name == "--help" or name == "--list-fails" {
      if explicit != null {
        let label = if name == "--help" { "-h/--help" } else { name }
        usage_error(f"argument {label}: ignored explicit argument {jq_score.py_repr(explicit)}")
      }

      if name == "--help" {
        print (usage + help)
        exit 0
      }

      list_fails = true
      continue
    }

    var value = explicit ?? ""

    if explicit == null {
      if i >= argv.len() or option_like(argv[i]) {
        usage_error(f"argument {name}: expected one argument")
      }

      value = argv[i]
      i += 1
    }

    if name == "--bin" {
      bin = value
      continue
    }

    let number = py_int(value)

    if number == null {
      usage_error(f"argument {name}: invalid int value: {jq_score.py_repr(value)}")
      continue
    }

    if name == "--start" {
      start = number
    } else if name == "--end" {
      end = number
    } else {
      show_fails = number
    }
  }

  let testfile = if ! positionals.is_empty() { positionals[0] } else { f"{home}/d/jq/tests/jq.test" }

  extras = positionals[1..] + extras when positionals.len() > 1

  usage_error(f"unrecognized arguments: {extras.join(" ")}") unless extras.is_empty()

  Ok(Options(testfile:, bin:, start:, end:, show_fails:, list_fails:))
}

# Run one case; a run that outlives 5 s counts as exit -1 with no output, and a
# signal ends it with the negative signal number, as Python's subprocess reports.
proc run_case(bin: Str, program: Str, input: Str) [process, error] -> Result[Outcome] {
  let argv = ["showcase/jq.xsh", "--", "-c", program]
  let stdin = bytes.from_text(input + "\n")

  match try run.capture --text --timeout=5s $bin @argv < $stdin {
    Ok(done) => {
      let code = if done.status.signaled() { 0 - done.status.signal_number()? } else { done.status.exit_code()? }
      Ok(Outcome(code:, out: jq_score.split_lines(done.stdout), err: done.stderr))
    }
    Err(ProcessError.Timeout {..}) => Ok(Outcome(-1, [], "TIMEOUT"))
    Err(error) => Err(error)
  }
}

let opts = parse_options(args)?
let text = fp"{opts.testfile}".read_text() ?? { |error|
  eprint f"jq-score.xsh: cannot read {opts.testfile}: {error.message}"
  exit 1
}

type Failure = {case_: jq_score.Case, outcome: Outcome}

var passed = 0
var total = 0

let fails: List[Failure] = collect {
  for case_ in jq_score.parse_tests(text) {
    continue when case_.line < opts.start or case_.line > opts.end

    total += 1
    let outcome = run_case(opts.bin, case_.program, case_.input)?
    let ok = if case_.fail_mode != null {
      outcome.code != 0
    } else {
      outcome.code == 0 and jq_score.outputs_match(outcome.out, case_.expected)
    }

    if ok {
      passed += 1
    } else {
      yield Failure(case_:, outcome:)
    }
  }
}

if opts.list_fails {
  for fail in fails {
    print f"L{fail.case_.line}: {fail.case_.program}"
  }
}

if opts.show_fails != 0 {
  # Python's fails[:N]: a negative N leaves off the last -N failures.
  let shown = if opts.show_fails > 0 { opts.show_fails } else { fails.len() + opts.show_fails }

  for fail in fails |> take(if shown > 0 { shown } else { 0 }) {
    let {case_, outcome, ..} = fail
    print f"--- L{case_.line} (exit {outcome.code}) ---"
    print f"  prog : {case_.program}"
    print f"  input: {case_.input}"
    print f"  want : {jq_score.py_repr_list(case_.expected)}"
    print f"  got  : {jq_score.py_repr_list(outcome.out)}"
    let err = jq_score.strip(outcome.err)

    if err != "" {
      print f"  err  : {jq_score.split_lines(err)[0]}"
    }
  }
}

print f"{passed} / {total} passed ({total - passed} failed)"
