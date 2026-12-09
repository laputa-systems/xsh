enum Level { Info, Warn, Fault(Str) }

pure statement_label(level: Level) -> Str {
  var label = "unset"
  match level {
    Fault(reason) => label = f"fault: {reason}"
    Warn => label = "warn"
    else => label = "fine"
  }

  label
}

pure simple_statement_label(level: Level) -> Str {
  match level {
    Info() => "info"
    Warn() => "warn"
    else => "other"
  }
}

pure value_label(level: Level) -> Str {
  let label = match level {
    Info => "info",
    else => "other",
  }
  label
}

test test_match_else_runs_only_when_no_earlier_arm_selects {
  assert statement_label(Fault("disk")) == "fault: disk"
  assert statement_label(Info) == "fine"
  assert statement_label(Warn) == "warn"
  assert value_label(Info) == "info"
  assert value_label(Warn) == "other"
  assert value_label(Fault("disk")) == "other"
}

test test_simple_tag_statement_match_preserves_selection_and_fallback {
  assert simple_statement_label(Info) == "info"
  assert simple_statement_label(Warn) == "warn"
  assert simple_statement_label(Fault("disk")) == "other"

  var seen = []
  match Warn {
    Warn() => {
      defer { seen += ["cleanup"] }
      seen += ["selected"]
    }
    else => seen += ["fallback"]
  }
  assert seen == ["selected", "cleanup"]
}

test test_match_else_follows_guarded_and_wildcard_patterns {
  let pairs = [[1, 2], [3, 3], [0, 9]]
  var labels = [
    match pair {
      [0, _] => "zero",
      [a, b] if a == b => "same",
      else => "other",
    }
    for pair in pairs
  ]
  assert labels == ["other", "same", "zero"]
}

# An arm body that is an `if` without its own `else` ends at the line break:
# the `else =>` below it is the match's catch-all, not the `if`'s branch.
test test_match_else_after_an_if_arm_body {
  var seen = []
  for level in [Info, Warn] {
    match level {
      Info => if ! seen.is_empty() { seen += ["late info"] }
      else => seen += ["catch-all"]
    }
  }

  assert seen == ["catch-all"]
}

# `else` makes a value match exhaustive and a statement match over an enum
# complete.
test test_match_else_counts_as_the_catch_all { |ctx|
  let candidate = test.temp_file(
    ctx,
    name: "match-else-check.xsh",
    contents: bytes.from_text("""enum Level { Info, Warn, Fault(Str) }
const level: Level = Warn
match level {
  Info => print "info"
  else => {}
}
let label = match level { Info => "info", else => "other" }
print \$label
"""),
  )?
  let checked = run.capture --text --accept=[0, 1] "xsht" check $candidate
  let report = checked.stdout + checked.stderr
  assert checked.status.exited_with(0), report
  assert "check.non-exhaustive-match" not in report, report
  assert "check.match-value-exhaustive" not in report, report
}

test test_match_else_takes_no_guard { |ctx|
  let output = test.run_script(
    ctx,
    """let value = 3
match value {
  1 => print "one"
  else if value > 2 => print "big"
}
""",
  )?
  assert output.status != 0
  assert output.stdout == ""
  assert "parse.match-else-arm" in output.stderr, output.stderr
  assert "takes no guard" in output.stderr, output.stderr
  assert ":4:" in output.stderr, output.stderr
}

test test_match_else_must_be_the_last_arm { |ctx|
  for source in [
    """let value = 3
match value {
  else => print "other"
  1 => print "one"
}
""",
    """let value = 3
let label = match value {
  else => "other",
  1 => "one",
}
print \$label
""",
  ] {
    let output = test.run_script(ctx, source)?
    assert output.status != 0
    assert output.stdout == ""
    assert "parse.match-else-arm" in output.stderr, output.stderr
    assert "must be the last match arm" in output.stderr, output.stderr
    assert ":4:" in output.stderr, output.stderr
  }
}

# `else` is an arm head. Inside a pattern the wildcard is `_`.
test test_match_else_is_not_a_pattern { |ctx|
  let output = test.run_script(
    ctx,
    """enum Level { Info, Fault(Str) }
match Fault("disk") {
  Fault(else) => print "fault"
  Info => print "info"
}
""",
  )?
  assert output.status != 0
  assert output.stdout == ""
  assert "parse." in output.stderr, output.stderr
}

test test_unguarded_wildcard_arm_is_rejected_with_the_else_arm { |ctx|
  let output = test.run_script(
    ctx,
    """enum Level { Info, Warn, Fault(Str) }
const level: Level = Warn
match level {
  Info => print "info"
  _ => print "wildcard"
}
let label = match level { Info => "info", _ => "other" }
print \$label
""",
  )?
  assert output.status != 0
  assert output.stdout == ""
  assert output.stderr.split("parse.match-wildcard-arm").len() == 3, output.stderr
  assert "write `else => print \"wildcard\"`" in output.stderr, output.stderr
  assert "write `let label = match level { Info => \"info\", else => \"other\" }`" in output.stderr, output.stderr
  assert ":5:" in output.stderr, output.stderr
}

test test_guarded_and_nested_wildcards_stay_legal { |ctx|
  let output = test.expect(
    ctx,
    """enum Level { Info, Warn, Fault(Str) }
const level: Level = Fault("disk")
match level {
  Fault(_) if false => print "never"
  Fault(_) => print "fault"
  _ if false => print "never"
  else => print "other"
}
""",
    status: 0,
  )?
  assert output.stdout == "fault\n"
}

test test_match_else_formats_as_written { |ctx|
  let source = """enum Level { Info, Warn, Fault(Str) }
const level: Level = Warn
match level {
  Info => print "info"
  else   =>   print "else"
}
let label = match level { Info => "info", else => "other" }
print \$label
"""
  let before = test.expect(ctx, source, status: 0)?
  assert before.stdout == "else\nother\n"
  let candidate = test.temp_file(ctx, name: "match-else.xsh", contents: bytes.from_text(source))?
  let formatted = run.capture --text "xsht" fmt $candidate
  assert formatted.status.exited_with(0), formatted.stderr
  let text = candidate.read_text()?
  assert "  else => print \"else\"\n" in text, text
  assert "else => \"other\"" in text, text
  let stable = run.capture --text "xsht" fmt --check $candidate
  assert stable.status.exited_with(0), stable.stderr
}

# A guarded arm with an empty body still binds its capture for the guard, at
# top level and in a proc, on both routes.
test test_guarded_arm_with_an_empty_body_binds_its_capture { |ctx|
  for case in [
    [r"""let k = 1
match k { n if n > 0 => {} }
print "top"
""", "top\n"],
    [r"""pure f(x: Int) -> Int { x }
let g0 = f
match g0 { g if g(1) > 0 => {} }
print "callable"
""", "callable\n"],
    [r"""proc go(k: Int) -> Int {
  var seen = 0
  match k { n if n > 0 => {}, n => seen = n }
  seen
}
print f"{go(1)} {go(-2)}"
""", "0 -2\n"],
  ] {
    let script = test.temp_file(ctx, name: "empty-guarded-arm.xsh", contents: bytes.from_text(case[0]))?
    let xsh = ctx.xsh_bin
    let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
    let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
    for output in [direct, frames] {
      assert output.status.ok, output.stderr
      assert output.stdout == case[1], output.stdout + output.stderr
    }
  }
}
