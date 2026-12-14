use performance.cli_options as options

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
