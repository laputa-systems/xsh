use performance.cli_options as options
use performance.corpus.arguments as witness
use performance.corpus.pycompat as spans

# The argparse-compatible option reader of the performance harness entries.
# Expected messages are those of Python's argparse (3.12 to 3.15) for the same
# specification.

pure specification() -> List[options.Option] {
  [
    options.single("--xsh", required: true),
    options.choice("--case", ["a-one", "a-two", "b"], kind: .Repeated),
    options.integer("--repeats"),
    options.switch("--comparators"),
    options.single("--json"),
  ]
}

# The values the command line gave, or the refusal as text.
pure read(argv: List[Str]) -> Str {
  match options.parse(specification(), argv) {
    Ok(values) => json.encode(values) ?? "unencodable"
    Err(options.Refusal.Help) => "help"
    Err(options.Refusal.Invalid {message}) => f"error: {message}"
    Err(other) => f"unexpected: {other.message}"
  }
}

test test_values_come_with_or_without_equals_and_repeat_where_asked {
  assert read(["--xsh", "x", "--case", "a-one", "--case", "b"]) == "{\"--case\":[\"a-one\",\"b\"],\"--xsh\":[\"x\"]}"
  assert read(["--xsh=x", "--comparators"]) == "{\"--comparators\":[\"true\"],\"--xsh\":[\"x\"]}"
  assert read(["--xsh", "a", "--xsh", "b"]) == "{\"--xsh\":[\"b\"]}"
  assert read(["--xsh", "x", "--repeats", "-3"]) == "{\"--repeats\":[\"-3\"],\"--xsh\":[\"x\"]}"
}

test test_an_unambiguous_prefix_names_an_option {
  assert read(["--x", "v", "--js", "j"]) == "{\"--json\":[\"j\"],\"--xsh\":[\"v\"]}"
  assert read(["--xsh", "x", "--comp"]) == "{\"--comparators\":[\"true\"],\"--xsh\":[\"x\"]}"
  assert read(["--xsh", "x", "--c"]) == "error: ambiguous option: --c could match --case, --comparators"
}

test test_problems_are_reported_in_argparses_order {
  assert read([]) == "error: the following arguments are required: --xsh"
  assert read(["--xsh"]) == "error: argument --xsh: expected one argument"
  assert read(["--xsh", "--json", "j"]) == "error: argument --xsh: expected one argument"
  assert read(["--xsh", "x", "--repeats", "x"]) == "error: argument --repeats: invalid int value: 'x'"
  assert read(["--case", "zzz"]) == "error: argument --case: invalid choice: 'zzz' (choose from 'a-one', 'a-two', 'b')"
  # An invalid value is reported before the missing and the unknown.
  assert read(["--case", "zzz", "--bogus"]) == "error: argument --case: invalid choice: 'zzz' (choose from 'a-one', 'a-two', 'b')"
  # A missing option is reported before the unknown.
  assert read(["--bogus"]) == "error: the following arguments are required: --xsh"
  assert read(["--bogus", "--xsh", "x"]) == "error: unrecognized arguments: --bogus"
  assert read(["--xsh", "x", "stray"]) == "error: unrecognized arguments: stray"
  assert read(["--xsh", "x", "--comparators=1"]) == "error: argument --comparators: ignored explicit argument '1'"
}

test test_double_dash_leaves_the_rest_unrecognized {
  assert read(["--xsh", "x", "--", "--json", "j"]) == "error: unrecognized arguments: -- --json j"
}

test test_help_wins_when_it_is_reached {
  assert read(["-h", "--bogus"]) == "help"
  assert read(["--he"]) == "help"
  assert read(["--help"]) == "help"
  assert read(["--xsh", "x", "-h"]) == "help"
}

test test_integers_read_the_way_pythons_int_reads_them {
  assert options.integer_value("4") == 4
  assert options.integer_value(" 4 ") == 4
  assert options.integer_value("1_0") == 10
  assert options.integer_value("+2") == 2
  assert options.integer_value("-3") == -3
  assert options.integer_value("1__0") == null
  assert options.integer_value("_1") == null
  assert options.integer_value("1_") == null
  assert options.integer_value("") == null
  assert options.integer_value("1.5") == null
  assert options.integer_value("x") == null
}

test test_normalized_paths_follow_pathlib {
  assert options.normalized("/a//b/./c/../d/") == p"/a/b/c/../d"
  assert options.normalized("") == p"."
  assert options.normalized("./x") == p"x"
  assert options.normalized("//a") == p"//a"
  assert options.normalized("///a") == p"/a"
  assert options.last({"--xsh": ["a", "b"]}, "--xsh") == "b"
  assert options.last({"--xsh": ["a"]}, "--json") == null
}


# Exercise all three public interfaces with the same spelling. They share a
# reader, not an option policy: witness tools deliberately reject prefixes.
const WITNESS = witness.Spec(
  program: "tool", usage: "usage", required: ["input"], optional: ["output"],
  flags: ["--comparators"],
  options: [
    witness.Option(name: "--case", arity: 1, choices: ["a-one", "a-two", "b"]),
    witness.Option(name: "--pair", arity: 2, choices: []),
  ],
)

const SPANS = spans.CommandLine(
  program: "tool", usage: "usage", help: "help text",
  positionals: ["input"], required: [],
  flags: [
    spans.Flag(name: "--case", number: false, repeat: true),
    spans.Flag(name: "--comparators", number: false, repeat: false),
    spans.Flag(name: "--jobs", number: true, repeat: false),
  ],
)

pure witness_error(words: List[Str]) -> Str {
  if let Err(failure) = witness.parse(WITNESS, words) { failure.message } else { "accepted" }
}

pure spans_outcome(words: List[Str]) -> Str {
  match spans.parse(SPANS, words) {
    Err(spans.ArgumentExit.Help {message}) => message
    Err(spans.ArgumentExit.Usage {message}) => message
    Err(_) => "unexpected error"
    Ok(_) => "accepted"
  }
}

test test_reader_preserves_prefix_and_help_precedence {
  assert read(["--xsh=x", "--ca=b"]) == "{\"--case\":[\"b\"],\"--xsh\":[\"x\"]}"
  let parsed = spans.parse(SPANS, ["in", "--ca=b", "--case", "-.5"])?
  assert parsed.repeated.get("--case")? == ["b", "-.5"]
  assert witness_error(["in", "--ca=b"]) == "unrecognized arguments: --ca=b"
  assert read(["--help", "--c=b"]) == "help"
  assert spans_outcome(["--help", "--c=b"]) == "usage\ntool: error: ambiguous option: --c=b could match --case, --comparators\n"
  assert spans_outcome(["-hx"]) == "help text"
  assert spans_outcome(["-h=x"]) == "usage\ntool: error: argument -h/--help: ignored explicit argument 'x'\n"
  assert witness.parse(WITNESS, ["--help=x"])?.flags == ["--help"]
}

test test_reader_respects_each_end_of_options_contract {
  assert read(["--xsh=x", "--", "--help"]) == "error: unrecognized arguments: -- --help"
  assert spans.parse(SPANS, ["--", "--help"])?.positionals == ["--help"]
  assert spans_outcome(["in", "--"]) == "accepted"
  assert spans_outcome(["in", "--jobs=2", "--"]) == "usage\ntool: error: unrecognized arguments: --\n"
  assert witness.parse(WITNESS, ["--", "--help", "--"])?.operands == ["--help", "--"]
}

test test_witness_preserves_pair_arity_and_orders_flags_and_refusals {
  let parsed = witness.parse(WITNESS, ["--comparators", "--pair=x=y", "-2", "in", "--comparators", "out"])?
  assert parsed.operands == ["in", "out"]
  assert parsed.flags == ["--comparators", "--comparators"]
  assert parsed.values.get("--pair")? == ["x=y", "-2"]
  assert witness_error(["--pair", "a", "--comparators"]) == "argument --pair: expected 2 arguments"
  assert witness_error(["--pair=a", "-.5"]) == "argument --pair: expected 2 arguments"
  assert witness_error(["--comparators=x", "i", "o", "extra"]) == "unrecognized arguments: extra --comparators=x"
  assert witness_error(["--case=no", "--bad"]) == "argument --case: invalid choice: 'no' (choose from 'a-one', 'a-two', 'b')"
  assert witness_error(["--bad"]) == "the following arguments are required: input"
}
