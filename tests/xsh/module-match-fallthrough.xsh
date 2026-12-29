# A module's enum variants are declared under its namespace. Control-flow
# analysis must still tell a nullary variant pattern from a binding: `Missing`
# matches one variant, while `other` matches every value left.

const TYPES = """##! Steps.
## A step.
export enum Step { Missing, Found(Str) }
## Two nullary variants.
export enum Two { A, B }
## Three variants.
export enum Three { One, Middle, Last(Int) }
"""

const REPORT = """use steps
proc report(outcome: Result[Any, Error]) {
  match outcome {
    Ok(_) => print "ok"
    Err(e) => print f"error {e.message}"
  }
}
"""

const STEP_CALLS = """report(steps.show(steps.Missing))
report(steps.show(steps.Found("x")))
"""

const TWO_CALLS = """report(steps.show(steps.A))
report(steps.show(steps.B))
"""

const THREE_CALLS = """report(steps.show(steps.One))
report(steps.show(steps.Middle))
report(steps.show(steps.Last(3)))
"""

# Checks a program that imports the module without calling it, then runs one
# that calls it on both routes.
proc check_module(ctx: TestContext, name: Str, body: Str, calls: Str, expected: Str) [fs, process, env, error] {
  let root = test.temp_dir(ctx, name: f"module-match-{name}")?
  fp"{root}/steps.xsh".write(TYPES + "## Shows a value.\n" + body)
  let unused = test.temp_file(ctx, name: f"module-match-{name}-unused.xsh", contents: bytes.from_text("use steps\nprint \"loaded\"\n"))?
  let checked = run.capture --text XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$root "xsht" check $unused
  assert checked.status.ok, f"{name}: {checked.stdout}{checked.stderr}"
  let caller = test.temp_file(ctx, name: f"module-match-{name}-caller.xsh", contents: bytes.from_text(REPORT + calls))?
  let xsh = ctx.xsh_bin
  let direct = run.capture --text XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$root env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $caller
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$root $xsh $caller
  for output in [direct, frames] {
    assert output.status.ok, f"{name}: {output.stderr}"
    assert output.stdout == expected, f"{name}: {output.stdout}{output.stderr}"
  }
}

# A `match` whose first arm exits still completes through its later arms.
test test_module_match_leading_exit_completes_after_later_arms { |ctx|
  check_module(ctx, name: "statement", body: """export proc show(step: Step) {
  match step {
    Missing => { fail "m" }
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "bound", body: """export proc show(step: Step) {
  let x = match step {
    Missing => { fail "m" }
    Found(token) => token
  }
  print $x
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "discarded", body: """export proc show(step: Step) {
  let _ = match step {
    Missing => { fail "m" }
    Found(token) => token
  }
}
""", calls: STEP_CALLS, expected: "error m\nok\n")
  check_module(ctx, name: "return", body: """export proc show(step: Step) {
  match step {
    Missing => { return }
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "ok\nx\nok\n")
  check_module(ctx, name: "payload-free", body: """export proc show(step: Two) {
  let x = match step {
    A => { fail "m" }
    B => "x"
  }
  print $x
}
""", calls: TWO_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "private", body: """export proc show(step: Step) { inner(step)? }
proc inner(step: Step) {
  match step {
    Missing => { fail "m" }
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "defer-scope", body: """export proc show(step: Step) {
  defer { print "closed" }
  match step {
    Missing => { fail "m" }
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "closed\nerror m\nx\nclosed\nok\n")
  check_module(ctx, name: "lower-variants", body: """export enum Mode { idle, busy(Int) }
## Shows a value.
export proc show(mode: Mode) {
  match mode {
    idle => { fail "idle" }
    busy(n) => print f"busy {n}"
  }
}
""", calls: "report(steps.show(steps.idle))\nreport(steps.show(steps.busy(2)))\n", expected: "error idle\nbusy 2\nok\n")
}

# The same analysis runs for a nested `match` and for one that ends a branch.
test test_module_match_nested_leading_exit_completes { |ctx|
  check_module(ctx, name: "nested", body: """export proc show(step: Three) {
  match step {
    One => {
      match step {
        One => { fail "one" }
        Middle => print "inner middle"
        Last(n) => print f"inner {n}"
      }
    }
    Middle => { fail "middle" }
    Last(n) => print f"last {n}"
  }
}
""", calls: THREE_CALLS, expected: "error one\nerror middle\nlast 3\nok\n")
  check_module(ctx, name: "nested-inner", body: """export proc show(step: Two) {
  match step {
    B => {
      match step {
        A => { fail "inner a" }
        B => print "b"
      }
    }
    A => { fail "a" }
  }
}
""", calls: TWO_CALLS, expected: "error a\nb\nok\n")
  check_module(ctx, name: "if-tail", body: """export proc show(step: Step) {
  if 1 + 1 == 2 {
    match step {
      Missing => { fail "m" }
      Found(token) => print $token
    }
  } else {
    fail "unreachable"
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "else-tail", body: """export proc show(step: Step) {
  if 1 + 1 == 3 {
    fail "unreachable"
  } else {
    match step {
      Missing => { fail "m" }
      Found(token) => print $token
    }
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "value-match", body: """export proc show(step: Two) {
  print (match step { A => { return }, B => "x" })
}
""", calls: TWO_CALLS, expected: "ok\nx\nok\n")
  check_module(ctx, name: "value-nested", body: """export proc show(step: Three) {
  let x = match step {
    One => { fail "one" }
    Middle => "mid"
    Last(n) => match step { One => { fail "never" }, Middle => "never", Last(_) => f"last {n}" }
  }
  print $x
}
""", calls: THREE_CALLS, expected: "error one\nmid\nok\nlast 3\nok\n")
}

# Alternations, aliases and groups hold variant patterns, not bindings.
test test_module_match_pattern_shapes_keep_variants_apart { |ctx|
  check_module(ctx, name: "or-pattern", body: """export proc show(step: Three) {
  match step {
    One | Middle => { fail "early" }
    Last(n) => print f"last {n}"
  }
}
""", calls: THREE_CALLS, expected: "error early\nerror early\nlast 3\nok\n")
  check_module(ctx, name: "else-last", body: """export proc show(step: Three) {
  match step {
    One => { fail "one" }
    else => print "rest"
  }
}
""", calls: THREE_CALLS, expected: "error one\nrest\nok\nrest\nok\n")
  check_module(ctx, name: "grouped-alias", body: """export proc show(step: Two) {
  match step {
    (A) as first => { fail "m" }
    B => print "x"
  }
}
""", calls: TWO_CALLS, expected: "error m\nx\nok\n")
}

# A loop or a stage callback completes when one arm does.
test test_module_match_leading_exit_in_loops_and_stages { |ctx|
  check_module(ctx, name: "infinite-loop", body: """export proc show(step: Step) {
  loop {
    match step {
      Missing => { fail "m" }
      Found(token) => { print $token; break }
    }
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "loop-continue-first", body: """export proc show(step: Step) {
  loop {
    match step {
      Missing => { return }
      Found(token) => { print $token; break }
    }
  }
  print "left"
}
""", calls: STEP_CALLS, expected: "ok\nx\nleft\nok\n")
  check_module(ctx, name: "lower", body: """export proc show(step: Two) {
  let xs = [1, 2] |> map { |n| match step { A => { return }, B => n } } |> collect
  print f"{xs.len()}"
}
""", calls: TWO_CALLS, expected: "ok\n2\nok\n")
}

# Inferred signatures lower through a separate path.
test test_module_match_leading_exit_in_inferred_signatures { |ctx|
  check_module(ctx, name: "generic", body: """export proc show(step) {
  match step {
    Missing => { fail "m" }
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "generic-stage", body: """export proc show(step: Two) {
  let xs = pick(step, 7)
  print f"{xs.len()}"
}
pure pick(step: Two, value) {
  [value] |> map { |n|
    let x = match step {
      A => { return [n, n] }
      B => n
    }
    x
  } |> collect
}
""", calls: TWO_CALLS, expected: "2\nok\n1\nok\n")
}

# Controls: these forms already loaded and ran.
test test_module_match_controls { |ctx|
  check_module(ctx, name: "loop-continue", body: """export proc show(step: Step) {
  for turn in [1, 2] {
    match step {
      Missing => { continue }
      Found(token) => print f"{token}{turn}"
    }
    print "after"
  }
}
""", calls: STEP_CALLS, expected: "ok\nx1\nafter\nx2\nafter\nok\n")
  check_module(ctx, name: "loop-break", body: """export proc show(step: Step) {
  for turn in [1, 2] {
    match step {
      Missing => { break }
      Found(token) => print f"{token}{turn}"
    }
    print "after"
  }
}
""", calls: STEP_CALLS, expected: "ok\nx1\nafter\nx2\nafter\nok\n")
  check_module(ctx, name: "loop-control", body: """export proc show(step: Step) {
  var turns = 0
  loop {
    turns += 1
    match step {
      Missing if turns == 2 => { break }
      Missing => { continue }
      Found(token) => { print $token; break }
    }
  }
  print f"turns {turns}"
}
""", calls: STEP_CALLS, expected: "turns 2\nok\nx\nturns 1\nok\n")
  check_module(ctx, name: "env-scope-tail", body: """export proc show(step: Step) {
  let r = env ({MODE: "x"}) {
    match step {
      Missing => { return }
      Found(token) => print $token
    }
  }
  r?
  print "after"
}
""", calls: STEP_CALLS, expected: "ok\nx\nafter\nok\n")
  check_module(ctx, name: "env-scope", body: """export proc show(step: Step) {
  env ({MODE: "x"}) {
    match step {
      Missing => { fail "m" }
      Found(token) => print $token
    }
  }?
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "guard", body: """export proc show(step: Three) {
  match step {
    One if 1 + 1 == 3 => { fail "never" }
    One => print "one"
    Middle => { fail "middle" }
    Last(n) => print f"last {n}"
  }
}
""", calls: THREE_CALLS, expected: "one\nok\nerror middle\nlast 3\nok\n")
  check_module(ctx, name: "guard-first", body: """export proc show(step: Step) {
  match step {
    Missing if 1 + 1 == 2 => { fail "m" }
    Missing => print "missing"
    Found(token) => print $token
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "last", body: """export proc show(step: Step) {
  match step {
    Found(token) => print $token
    Missing => { fail "m" }
  }
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "all-diverge", body: """export proc show(step: Step) {
  match step {
    Missing => { fail "m" }
    Found(token) => { fail token }
  }
}
""", calls: STEP_CALLS, expected: "error m\nerror x\n")
  check_module(ctx, name: "binding", body: """export proc show(step: Two) {
  match step {
    other => { fail f"all {other == A}" }
  }
}
""", calls: TWO_CALLS, expected: "error all true\nerror all false\n")
  check_module(ctx, name: "value", body: """export proc show(step: Step) -> Result[Int, Error] {
  match step {
    Missing => { fail "m" }
    Found(token) => token.byte_len()
  }
}
""", calls: STEP_CALLS, expected: "error m\nok\n")
  check_module(ctx, name: "after", body: """export proc show(step: Step) {
  match step {
    Missing => { fail "m" }
    Found(token) => print $token
  }
  return
}
""", calls: STEP_CALLS, expected: "error m\nx\nok\n")
  check_module(ctx, name: "stream", body: """export stream show(step: Step) -> Stream[Str] {
  match step {
    Missing => { return }
    Found(token) => yield token
  }
}
""", calls: "for step in [steps.Missing, steps.Found(\"x\")] { for item in steps.show(step) { print f\"item {item}\" } }\nprint \"end\"\n", expected: "item x\nend\n")
  check_module(ctx, name: "env-let", body: """export proc show(step: Step) {
  env ({MODE: "x"}) {
    let x = match step {
      Missing => { fail "m" }
      Found(token) => token
    }
    let _ = x
  }?
  print "after"
}
""", calls: STEP_CALLS, expected: "error m\nafter\nok\n")
}

# A value-returning body that really can reach its end is still refused.
test test_module_match_fallthrough_without_a_value_is_refused { |ctx|
  let root = test.temp_dir(ctx, name: "module-match-refused")?
  let body = """## Counts.
export proc count(step: Two) -> Int {
  match step {
    A => { return 1 }
    B => print "x"
  }
}
"""
  fp"{root}/steps.xsh".write(TYPES + body)
  let output = test.expect(ctx, "use steps\nprint f\"{steps.count(steps.B)}\"\n", status: 2, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "", output.stdout
  assert "expected Int, found Unit" in output.stderr, output.stderr
}
