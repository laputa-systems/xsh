proc check_replay(ctx: TestContext, source: Str, expected: Str, error: Str? = null) [fs, process, error] {
  let script = test.temp_file(ctx, name: "replay.xsh", contents: bytes.from_text(source))?
  let root = test.temp_dir(ctx, name: "replay")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let fast = process.run(process.command_argv(
    ctx.xsh_bin, [ctx.xsh_bin, script], root,
    env: {XSH_PREPARED_CACHE: "off"}, stdout:, stderr:, timeout: 30s,
  ))?
  let fast_out = stdout.read_text()?
  let fast_err = stderr.read_text()?
  let frames = process.run(process.command_argv(
    p"/usr/bin/env",
    ["/usr/bin/env", "XSH_INTERNAL_TEST_FORCE_FRAMES=1", ctx.xsh_bin, script],
    root, env: {XSH_PREPARED_CACHE: "off"}, stdout:, stderr:, timeout: 30s,
  ))?
  let frame_out = stdout.read_text()?
  let frame_err = stderr.read_text()?
  let code = if error == null { 0 } else { 3 }
  assert fast.exited_with(code), fast_err
  assert frames.exited_with(code), frame_err
  assert frame_out == expected
  assert fast_out == expected, source
  assert fast_err == frame_err
  if let message = error {
    assert message in fast_err
  }
}

pure replay_source(expression: Str, context: Str) -> Str {
  let declarations = r"""
pure first(_a: Unit, b: List[Int]) -> Int { b.len() }

"""
  let queue = "let q = [1].to_queue()\n"
  let body = "let first_arg = first\nlet _ = " + expression + "\n"
  let drain = r"""
var seen: List[Int] = []
for item in q |> par-map(jobs: 1) { |n| n } {
  seen += [item]
}
print (seen.len())
"""
  let script = queue + body + drain
  declarations + (match context {
    "proc" => "proc replay() [io, error] {\n" + script + "}\nreplay()\n"
    "pure" => "pure replay(q: Stream[Int]) -> Int {\n" + body + "0\n}\n" +
      queue + "let helper = replay\nlet _ = helper(q)\n" + drain
    "deadline" => "within 1h {\n" + script + "}\n"
    "signal" => "on USR1 [] {}\n" + script
    else => script
  })
}

test effects_in_composite_expressions_run_once { |ctx|
  let shapes = [
    r"{a: q.push(2), b: [n for n in [1]]}",
    r"{a: [n for n in [1]], b: q.push(2)}",
    r"{a: {a: q.push(2), b: [n for n in [1]]}, b: [n for n in [1]]}",
    r"[{a: q.push(2), b: [n for n in [1]]}]",
    r"if true { {a: q.push(2), b: [n for n in [1]]} } else { {a: q.push(3), b: [4]} }",
    r"""f"{({a: q.push(2), b: [n for n in [1]]}).b.len()}" """,
    r"first_arg(q.push(2), [n for n in [1]])",
    r"first_arg(q.push(2), [1])",
    r"if {a: q.push(2), b: true}.b { [n for n in [1]] } else { [0] }",
    r"if true { let r = {a: q.push(2), b: [n for n in [1]]}; r.b.len() } else { 0 }",
  ]
  for context in ["top", "proc", "pure", "deadline", "signal"] {
    for expression in shapes {
      check_replay(ctx, replay_source(expression, context), "2\n")
    }
  }
}

test a_failing_sibling_keeps_the_effect_and_diagnostic { |ctx|
  check_replay(ctx, r"""
let q = [1].to_queue()
let outcome = try {
  let _ = {a: q.push(2), b: [n for n in [1]], c: "invalid sibling".parse_int()?}
  0
}
var seen: List[Int] = []
for item in q |> par-map(jobs: 1) { |n| n } {
  seen += [item]
}
print (seen.len())
let _ = outcome?
""", "2\n", error: "invalid sibling")
}

test scalar_stage_errors_match_frames { |ctx|
  for expression in [
    "range(1000) |> map { |i| 100 / (600 - i) } |> collect()",
    "range(1000) |> where { |i| 100 / (600 - i) > 0 } |> collect()",
    "range(1000) |> reduce(0) { |_, i| 100 / (600 - i) }",
  ] {
    check_replay(ctx, "let _ = " + expression, "", error: "division by zero")
  }
}

test a_stream_operand_is_consumed_once { |ctx|
  check_replay(ctx, r"""
let q = [1, 2].to_queue()
let result = {consumed: q.collect(), later: [n for n in [3]]}
print (result.consumed.len())
""", "2\n")
}

test a_native_environment_change_runs_once { |ctx|
  check_replay(ctx, r"""
env ({PATH: "/first:/second"}) {
  let _ = {removed: env.PATH.pop(), later: [n for n in [1]]}
  print (env.path_list("PATH")?.len())
}
""", "1\n")
}

test a_scalar_record_child_uses_the_current_machine_at_the_limit { |ctx|
  check_replay(ctx, r"""
pure keep(n: Int, _unused: Str) -> Int { n }

stream nested(n: Int) -> Stream[Int] {
  if n == 0 {
    let r = {value: keep(n, "ok")}
    yield r.value
  } else {
    let values = nested(n - 1) |> collect()
    yield @values
  }
}

let values = nested(30) |> collect()
print (values[0])
""", "0\n")
}
