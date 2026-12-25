proc check_replay(ctx: TestContext, source: Str, expected: Str, error: Str? = null, args: List[Str] = []) [fs, process, error] {
  let script = test.temp_file(ctx, name: "replay.xsh", contents: bytes.from_text(source))?
  let root = test.temp_dir(ctx, name: "replay")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let fast = process.run(process.command_argv(
    ctx.xsh_bin, [ctx.xsh_bin, script, @args], root,
    env: {XSH_PREPARED_CACHE: "off"}, stdout:, stderr:, timeout: 30s,
  ))?
  let fast_out = stdout.read_text()?
  let fast_err = stderr.read_text()?
  let frames = process.run(process.command_argv(
    p"/usr/bin/env",
    ["/usr/bin/env", "XSH_INTERNAL_TEST_FORCE_FRAMES=1", ctx.xsh_bin, script, @args],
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

test typed_stage_boundaries_match_frames { |ctx|
  for expression in [
    "[9223372036854775806, 1] |> reduce(0) { |sum, n| sum + n }",
    "[9223372036854775806] |> map { |n| n + 1 } |> reduce(0) { |_, n| n }",
    "[-9223372036854775807, -1] |> reduce(0) { |sum, n| sum + n }",
  ] {
    check_replay(ctx, "print (" + expression + ")", match expression {
      e if e.starts_with("[-") => "-9223372036854775808\n"
      else => "9223372036854775807\n"
    })
  }
  for expression in [
    "[9223372036854775807, 1] |> reduce(0) { |sum, n| sum + n }",
    "[1, 9223372036854775807] |> map { |n| n + 1 } |> collect()",
    "[1, 9223372036854775807] |> where { |n| n * 2 > 0 } |> collect()",
    "[1, 0 - 9223372036854775807] |> map { |n| n - 2 } |> collect()",
  ] {
    check_replay(ctx, "let _ = " + expression, "", error: "overflow")
  }
  check_replay(ctx, r"""
let flags = [true, false, true]
print (flags |> where { |flag| flag } |> count())
print (flags |> map { |flag| !flag } |> where { |flag| flag } |> count())
print (flags |> reduce(true) { |all, flag| all and flag })
let statuses = [process.run(process.command_argv(p"/bin/sh", ["sh", "-c", "exit 0"], p"/"))?,
  process.run(process.command_argv(p"/bin/sh", ["sh", "-c", "exit 1"], p"/"))?]
print (statuses |> where { |status| status.ok } |> count())
print (statuses |> map { |status| status.exited_with(1) } |> where { |flag| flag } |> count())
""", "2\n1\nfalse\n1\n1\n")
}

test a_failing_scalar_callee_reports_the_same_call_path { |ctx|
  let leaf = "pure leaf(x: Int) -> Int { 10 / x }\n"
  let forms = [
    "pure mid(x: Int) -> Int { leaf(x) * 2 }\npure outer(x: Int) -> Int { mid(x) + 1 }\n",
    "pure apply(f: pure(x: Int) -> Int, x: Int) -> Int { f(x) }\npure outer(x: Int) -> Int { apply(leaf, x) }\n",
    "type P = {a: Int, b: Int}\npure mk(x: Int) -> P { {a: leaf(x), b: x} }\npure outer(x: Int) -> Int { mk(x).a }\n",
    "pure outer(x: Int) -> Int { let y = leaf(x); y + 1 }\n",
  ]
  for form in forms {
    for call in [
      "print outer(0)\n",
      "pure caller(x: Int) -> Int { let y = outer(x); y }\nprint caller(0)\n",
      "proc wrapped(x: Int) -> Result[Int] { let y = outer(x); Ok(y) }\nlet _ = [5, 0] |> map { |x| wrapped(x)? } |> collect()\n",
    ] {
      check_replay(ctx, leaf + form + call, "", error: "division by zero")
    }
  }
}

test a_value_block_releases_a_discarded_lock { |ctx|
  let attempt = "{ (fs.lock(path, nonblocking: true) is Ok(_)) }"
  let forms = [
    f"let got = {attempt}\n  print (got)",
    f"let got = if true {attempt} else {{ false }}\n  print (got)",
    f"let got = match 1 {{\n    1 => {attempt}\n    else => false\n  }}\n  print (got)",
    f"let got = [1, 2] |> map {{ |_| {attempt} }} |> collect()\n  print (got[0] and got[1])",
  ]
  for form in forms {
    let body = "  " + form + "\n  " + form.replace("got", with: "again") + "\n"
    check_replay(ctx, "const path = p\"replay.lock\"\nproc hold() [fs, error] {\n  path.write(\"x\")\n" +
      body + "}\nhold()?\n", "true\ntrue\n")
  }
}

test a_receiver_survives_a_failing_argument { |ctx|
  check_replay(ctx, r"""
proc bad(_x: Int) [error] -> Result[Int] { Err(error.failure("refused")) }
proc grow() [io, error] {
  var items = [1, 2, 3]
  let pushed = try { items = items.push(bad(1)?) }
  print (pushed is Ok(_)) (items.len())
  defer { print (items.len()) }
  items = items.push([3][bad(5) ?? 7])
}
grow()?
""", "false 3\n3\n", error: "index")
}

test a_loaded_module_reads_either_argument_kind_after_an_effect { |ctx|
  let module_source = r"""
##! A reader of the script arguments.

## Describes the first argument after an effect.
export proc describe(q: Stream[Int]) [error] -> Result[Str, Error] {
  let r = {a: q.push(2), b: args[0]WORD.trim()}
  Ok(r.b)
}
"""
  let load = r"""
type Reader = module { export proc describe(q: Stream[Int]) [error] -> Result[Str, Error] }
proc show() [fs, io, error] {
  let q = [1].to_queue()
  let reader = module.load(p"./reader.xsh")?.require(Reader)?
  print (reader.describe(q)?) (q.collect().len())
}
"""
  let text = f"p\"reader.xsh\".write(r\"\"\"{module_source.replace("WORD", with: "")}\"\"\")\n"
  let raw = f"p\"reader.xsh\".write(r\"\"\"{module_source.replace("WORD", with: ".utf8()?")}\"\"\")\n"
  check_replay(ctx, load + text + "show()?\n", "word 2\n", args: [" word "])
  check_replay(ctx, load + raw + "proc main(..._argv: List[Bytes]) [fs, io, error] { show()? }\n", "word 2\n", args: [" word "])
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

test a_type_tested_value_is_used_as_an_optional { |ctx|
  check_replay(ctx, r"""
type Row = {n: Int}
pure int(v: Any) -> Int? { if v is Int { v } else { null } }
pure text(v: Any) -> Str? { if v is Str { v } else { null } }
pure row(v: Any) -> Row? { if v is Row { v } else { null } }
pure ints(v: Any) -> List[Int]? { if v is List[Int] { v } else { null } }
pure matched(v: Any) -> Int? { match v { x is Int => x, else => null } }
pure returned(v: Any) -> Int? {
  if v is Int { return v }
  null
}
proc annotated(v: Any) [] -> Int {
  let found: Int? = if v is Int { v } else { null }
  found ?? 0
}
pure wanted(v: Int?) -> Int { v ?? 0 }
pure passed(v: Any) -> Int { if v is Int { wanted(v) } else { 0 } }
let dynamic: List[Any] = [7, "x"]
print ${int(1) ?? 0} ${int("x") ?? 0}
print ${text("a") ?? "none"} ${text(1) ?? "none"}
print ${(row({n: 4}) ?? {n: 0}).n} ${(row(1) ?? {n: 0}).n}
print ${(ints([1, 2]) ?? []).len()} ${(ints(1) ?? []).len()}
print ${matched(3) ?? 0} ${matched("x") ?? 0}
print ${returned(5) ?? 0} ${returned("x") ?? 0}
print ${annotated(6)} ${annotated("x")}
print ${passed(8)} ${passed("x")}
for found in dynamic |> map { |v| let found: Int? = if v is Int { v } else { null }; found } { print ${found ?? 0} }
""", "1 0\na none\n4 0\n2 0\n3 0\n5 0\n6 0\n8 0\n7\n0\n")
}

test a_type_tested_union_member_is_used_as_an_optional { |ctx|
  check_replay(ctx, r"""
type Row = {field: Union[Int, Str]}
pure int(v: Union[Int, Str]) -> Int? { if v is Int { v } else { null } }
pure rest(v: Union[Int, Str]) -> Str? { if v is Int { null } else { v } }
pure members(v: Union[Int, Str, Bool]) -> Union[Int, Str]? { if v is Bool { null } else { v } }
pure field(r: Row) -> Int? { if r.field is Int { r.field } else { null } }
print ${int(1) ?? 0} ${int("x") ?? 0}
print ${rest(1) ?? "none"} ${rest("a") ?? "none"}
print ${members(true) is null} ${members(1) is null}
print ${field({field: 2}) ?? 0} ${field({field: "x"}) ?? 0}
""", "1 0\nnone a\ntrue false\n2 0\n")
}

test a_type_test_narrows_a_read_in_a_generic_body { |ctx|
  check_replay(ctx, r"""
type Port = Int range 1..=65535
type Row = {field: Any, count: Int?}
type Outer = {row: Row}
error Fault = Bad | Late
pure port(p: Port) -> Int { p }
pure late(e: Fault) -> Str { e.message }
pure int(v: Any, w) -> Int { let _ = w; if v is Int { v } else { 0 } }
pure optional(v: Any, w) -> Int? { let _ = w; if v is Int { v } else { null } }
pure ints(v: Any, w) -> Int { let _ = w; if v is List[Int] { v.len() } else { 0 } }
pure member(v: Union[Int, Str], w) -> Int { let _ = w; if v is Int { v } else { 0 } }
pure validated(v: Int, w) -> Int { let _ = w; if v is Port { port(v) } else { 0 } }
pure fault(v: Any, w) -> Str { let _ = w; if v is Fault { late(v) } else { "none" } }
pure local(v: Any, w) -> Int { let _ = w; let held = v; if held is Int { held } else { 0 } }
pure guarded(v: Any, w) -> Int {
  let _ = w
  if !(v is Int) { return 0 }
  v
}
pure field(r: Row, w) -> Int { let _ = w; if r.field is Int { r.field } else { 0 } }
pure sum(r: Row, w) -> Int { let _ = w; if r.field is Int and r.count != null { r.field + r.count } else { 0 } }
pure nested(o: Outer, w) -> Int { let _ = w; if o.row.field is Int and o.row.field > 1 { o.row.field } else { 0 } }
pure total(items: List[Any], w) -> Int {
  let _ = w
  var sum = 0
  for item in items { if item is Int { sum = sum + item } }
  sum
}
proc rewritten(start: Any, w) [] -> Int {
  let _ = w
  var v = start
  if v is Int { return v }
  v = 2
  if v is Int { return v }
  0
}
let row = {field: 3, count: 4}
let text = {field: "x", count: null}
print ${int(1, ())} ${int("x", ())}
print ${optional(1, ()) ?? 0} ${optional("x", ()) ?? 0}
print ${ints([1, 2], ())} ${ints(1, ())}
print ${member(1, ())} ${member("x", ())}
print ${validated(80, ())} ${validated(0, ())}
print ${fault(Fault.Bad("bad"), ())} ${fault(1, ())}
print ${local(1, ())} ${local("x", ())}
print ${guarded(1, ())} ${guarded("x", ())}
print ${field(row, ())} ${field(text, ())}
print ${sum(row, ())} ${sum(text, ())}
print ${nested({row: row}, ())} ${nested({row: text}, ())}
print ${total([1, "x", 2], ())}
print ${rewritten(1, ())} ${rewritten("x", ())}
""", "1 0\n1 0\n2 0\n1 0\n80 0\nbad none\n1 0\n1 0\n3 0\n7 0\n3 0\n3\n1 2\n")
}

test a_generic_try_counts_the_errors_of_code_that_never_runs { |ctx|
  check_replay(ctx, r"""
stream bad() [error] -> Stream[Int] {
  yield 1
  let _ = "x".parse_int()?
}
proc mapped(x) { let r = try { let _ = x?; (range(0) |> map { |n| "x".parse_int()? } |> collect()).len() }; r is Err(_) }
proc flattened(x) { let r = try { let _ = x?; ([1] |> take(0) |> flat-map { |n| bad() } |> collect()).len() }; r is Err(_) }
proc source(x) { let r = try { let _ = x?; (range(0) |> map { |n| x? } |> collect()).len() }; r is Err(_) }
proc counted(x) { let r = try { let _ = x?; range(3).collect().len() }; r is Err(_) }
proc looped(x) {
  let r = try {
    let _ = x?
    for n in range(2) { let _ = [m for m in range(n)] }
    1
  }
  r is Err(_)
}
proc after_return(x, stop: Bool) -> Bool {
  let r = try {
    let _ = x?
    if stop {
      return true
      let _ = range(2).collect().len() + bad().collect().len()
    }
    1
  }
  r is Err(_)
}
proc ran(x) { let r = try { let _ = x?; (range(1) |> map { |n| "x".parse_int()? } |> collect()).len() }; r is Err(_) }
let good: Result[Int] = Ok(1)
let failed: Result[Int] = Err(error.failure("refused"))
print ${mapped(good)?} ${flattened(good)?} ${source(good)?} ${counted(good)?} ${looped(good)?} ${after_return(good, false)} ${ran(good)?}
print ${mapped(failed)?} ${flattened(failed)?} ${source(failed)?} ${counted(failed)?} ${looped(failed)?} ${after_return(failed, false)} ${ran(failed)?}
""", "false false false false false false true\ntrue true true true true true true\n")
}

test a_generic_try_counts_every_source_of_failure_in_order { |ctx|
  check_replay(ctx, r"""
error Narrow = Small(n: Int)
pure nar(n: Int) -> Result[Int, Narrow] { if n > 5 { Err(Narrow.Small(n)) } else { Ok(n) } }
stream bad() [error] -> Stream[Int] {
  yield 1
  let _ = "x".parse_int()?
}
proc repeated(x) { let r = try { let _ = x?; ([1] |> repeat(2) |> collect()).len() }; r is Err(_) }
proc ranged(x) { let r = try { let _ = x?; (["a"] |> range(0, 3) |> collect()).len() }; r is Err(_) }
proc narrowed(x) { let r = try { let _ = x?; ([1] |> repeat(2) |> map { |n| nar(n)? } |> collect()).len() }; r is Err(_) }
proc zipped(x) { let r = try { let _ = x?; ([1] |> zip(bad()) |> map { |p| nar(p.left)? } |> collect()).len() }; r is Err(_) }
proc flattened(x) { let r = try { let _ = x?; ([1] |> flat-map { |_| bad() } |> map { |n| nar(n)? } |> collect()).len() }; r is Err(_) }
proc looped(x) { let r = try { let _ = x?; for n in bad() { let _ = nar(n)? }; 1 }; r is Err(_) }
proc listed(x) { let r = try { let _ = x?; [n for n in bad()].len() }; r is Err(_) }
let good: Result[Int] = Ok(1)
let failed: Result[Int] = Err(error.failure("refused"))
print ${repeated(good)?} ${ranged(good)?} ${narrowed(good)?} ${zipped(good)?} ${flattened(good)?} ${looped(good)?} ${listed(good)?}
print ${repeated(failed)?} ${ranged(failed)?} ${narrowed(failed)?} ${zipped(failed)?} ${flattened(failed)?} ${looped(failed)?} ${listed(failed)?}
""", "false false false true true true true\ntrue true true true true true true\n")
}

test a_generic_try_counts_the_errors_of_a_comprehension_in_the_order_it_runs { |ctx|
  check_replay(ctx, r"""
error Narrow = Small(n: Int)
error Other = Low(n: Int)
pure nar(n: Int) -> Result[Int, Narrow] { if n > 5 { Err(Narrow.Small(n)) } else { Ok(n) } }
pure oth(n: Int) -> Result[Int, Other] { if n > 5 { Err(Other.Low(n)) } else { Ok(n) } }
stream few() [error] -> Stream[Int] { yield 1 }
proc ranged(x) { let r = try { let _ = x?; [nar(n)? for n in range(2)].len() }; r is Err(_) }
proc streamed(x) { let r = try { let _ = x?; [nar(n)? for n in few()].len() }; r is Err(_) }
proc filtered(x) { let r = try { let _ = x?; [nar(n)? for n in [1] if oth(n)? == 1].len() }; r is Err(_) }
proc nested(x) { let r = try { let _ = x?; [[nar(n)? for n in [oth(m)?]] for m in few()].len() }; r is Err(_) }
proc source(x) { let r = try { let _ = x?; [nar(n)? for n in [oth(m)? for m in few()]].len() }; r is Err(_) }
proc propagated(x) { let r = try { [x? for n in [oth(1)?]].len() }; r is Err(_) }
proc mapped(x) { let r = try { let _ = x?; {[f"{nar(n)?}"]: oth(n)? for n in few()}.len() }; r is Err(_) }
proc keyed(x) { let r = try { {[x?]: nar(n)? for n in [oth(1)?]}.len() }; r is Err(_) }
proc asserted(x) {
  let r = try {
    let _ = x?
    assert nar(1)? == 1, f"{oth(1)?}"
    1
  }
  r is Err(_)
}
let good: Result[Int] = Ok(1)
let failed: Result[Int] = Err(error.failure("refused"))
print ${ranged(good)?} ${streamed(good)?} ${filtered(good)?} ${nested(good)?} ${source(good)?} ${propagated(good)?} ${mapped(good)?} ${keyed(good)?} ${asserted(good)?}
print ${ranged(failed)?} ${streamed(failed)?} ${filtered(failed)?} ${nested(failed)?} ${source(failed)?} ${propagated(failed)?} ${mapped(failed)?} ${keyed(failed)?} ${asserted(failed)?}
""", "false false false false false false false false false\ntrue true true true true true true true true\n")
}

test a_generic_body_binds_a_stream_of_unsigned_items { |ctx|
  check_replay(ctx, r"""
type Row = {size: UInt}
stream sizes() [] -> Stream[UInt] { yield 1 }
stream rows() [] -> Stream[Row] { yield {size: 2} }
proc entries(x) { let _ = x; let s = archive.list(b"", .Tar)?; s.collect().len() }
proc numbers(x) { let _ = x; let s = sizes(); s.collect().len() }
proc records(x) { let _ = x; let s = rows(); s.collect().len() }
print ${entries(1) is Err(_)} ${numbers(1)?} ${records(1)?}
""", "true 1 1\n")
}

test a_negated_type_test_narrows_its_other_branch { |ctx|
  check_replay(ctx, r"""
error Fault = Bad
pure int(v: Any) -> Int { if !(v is Int) { 0 } else { v } }
pure text(v: Any) -> Str? { if !(v is Str) { null } else { v } }
pure guarded(v: Any) -> Int {
  if !(v is Int) { return 0 }
  v
}
proc fault(v: Any) [] -> Str {
  if !(v is Error) { "none" } else { v.message }
}
pure other(v: Any) -> Int { if !(v is Str) and v is Int { v } else { 0 } }
pure either(v: Any) -> Int { if v is Str or !(v is Int) { 0 } else { v } }
pure member(v: Union[Int, Str, Bool]) -> Int { if !(v is Str) and !(v is Bool) { v } else { 0 } }
print ${int(1)} ${int("x")}
print ${text("a") ?? "none"} ${text(1) ?? "none"}
print ${guarded(2)} ${guarded("x")}
print ${fault(Fault.Bad("bad"))} ${fault(1)}
print ${other(3)} ${other("x")}
print ${either(4)} ${either("x")} ${either(true)}
print ${member(5)} ${member("x")} ${member(true)}
""", "1 0\na none\n2 0\nbad none\n3 0\n4 0 0\n5 0 0\n")
}

test a_comprehension_reaches_a_native_list_parameter { |ctx|
  check_replay(ctx, r"""
let db = sqlite.memory()?
print ${db.query("SELECT ? AS a", [null for _ in range(1)])?.rows.len()}
print ${db.query("SELECT ? AS a, ? AS b", [if n == 0 { null } else { n } for n in range(2)])?.rows[0][1] == 1}
print ${db.query(params: ["x" for _ in range(1)], sql: "SELECT ? AS a")?.rows[0][0] == "x"}
db.close()?
""", "1\ntrue\ntrue\n")
}
