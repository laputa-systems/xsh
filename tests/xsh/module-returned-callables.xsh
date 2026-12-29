const MAKERS = """##! Callable makers.
pure five(v: Int) -> Int { v + 5 }
pure same(f) { f }
proc checked(v: Int) [error] -> Result[Int, Error] {
  fail "negative" when v < 0
  Ok(v * 10)
}
## Returns an adder.
export pure adder(n: Int) -> pure(v: Int) -> Int { five }
## Returns an adder through a generalized helper.
export pure identity() -> pure(v: Int) -> Int { same(five) }
## Returns a procedure that can fail.
export pure checker() -> proc(v: Int) [error] -> Result[Int, Error] { checked }
"""

const CURRIED = """##! Curried makers.
pure last(c: Int) -> Int { c * 100 }
pure middle(b: Int) -> pure(c: Int) -> Int { last }
## Returns a curried function of three arguments.
export pure curried(a: Int) -> pure(b: Int) -> pure(c: Int) -> Int { middle }
"""

const CURRIED_CALLS = """type C = module { export pure curried(a: Int) -> pure(b: Int) -> pure(c: Int) -> Int }
let m = module.load(Path(args[0]))?.require(C)?
let f = m.curried(1)
let g = f(2)
print f"stored {g(3)}"
print f"immediate {m.curried(1)(2)(4)} {f(5)(6)}"
proc in_proc(file: Path) -> Int {
  let local = module.load(file)?.require(C)?
  let first = local.curried(1)
  let second = first(2)
  second(7)
}
print f"proc {in_proc(Path(args[0]))}"
"""

const OPS = """##! Callback record.
pure ident(x) { x }
pure inc(x: Int) -> Int { x + 1 }
## Ops.
export type Ops = {apply: pure(x: Int) -> Int, name: Str}
## Returns the increment operations.
export pure ops() -> Ops { Ops(apply: inc, name: ident("inc")) }
## Applies an operation record.
export pure exec(o: Ops, v: Int) -> Int { o.apply(ident(v)) }
"""

const PRODUCER = """##! Producer.
## Wraps a value.
export pure boxed(n: Int) -> Any { n }
## Fails above zero.
export proc fail(code: Int) [error] -> Result[Int, Error] {
  fail f"bad {code}" when code > 0
  Ok(code)
}
"""

const CONSUMER = """##! Consumer.
## Classifies the result of a callback.
export proc classify(f: proc(code: Int) [error] -> Result[Int, Error], code: Int) [error] -> Result[Str, Error] {
  match f(code) {
    Ok(v) => Ok(f"ok {v}")
    Err(e) => Ok(f"err {e.message}")
  }
}
"""

const RETURNED = """type Makers = module {
  export pure adder(n: Int) -> pure(v: Int) -> Int
  export pure identity() -> pure(v: Int) -> Int
  export pure checker() -> proc(v: Int) [error] -> Result[Int, Error]
}
let m = module.load(Path(args[0]))?.require(Makers)?
let add5 = m.adder(5)
let same = m.identity()
let check = m.checker()
print f"stored {add5(10)} {same(7)} {check(2)?}"
print f"immediate {m.adder(5)(1)} {m.identity()(8)}"
match check(-1) {
  Ok(v) => print f"unexpected {v}"
  Err(e) => print f"effect {e.message}"
}
proc in_proc(file: Path) -> Int {
  let local = module.load(file)?.require(Makers)?
  let add = local.adder(5)
  add(100) + local.identity()(1)
}
print f"proc {in_proc(Path(args[0]))}"
"""

const RECORD = """type Ops = {apply: pure(x: Int) -> Int, name: Str}
type M = module {
  export pure ops() -> Ops
  export pure exec(o: Ops, v: Int) -> Int
}
pure triple(x: Int) -> Int { x * 3 }
let m = module.load(Path(args[0]))?.require(M)?
let o = m.ops()
print f"{o.apply(4)} {o.name} {m.exec(o, 5)} {m.exec({apply: triple, name: "t"}, 5)} {m.ops().apply(9)}"
"""

const CALLBACK = """type A = module {
  export pure boxed(n: Int) -> Any
  export proc fail(code: Int) [error] -> Result[Int, Error]
}
type B = module {
  export proc classify(f: proc(code: Int) [error] -> Result[Int, Error], code: Int) [error] -> Result[Str, Error]
}
proc relay(f: proc(code: Int) [error] -> Result[Int, Error]) [error] -> Result[Int, Error] { f(0) }
let a = module.load(Path(args[0]))?.require(A)?
let b = module.load(Path(args[1]))?.require(B)?
print (b.classify(a.fail, 3)?)
print (b.classify(a.fail, 0)?)
print f"relay {relay(a.fail)?}"
"""

const GUARDED = """type A = module {
  export pure boxed(n: Int) -> Any
  export proc fail(code: Int) [error] -> Result[Int, Error]
}
type B = module {
  export proc classify(f: proc(code: Int) [error] -> Result[Int, Error], code: Int) [error] -> Result[Str, Error]
}
proc relay(f: proc(code: Int) [error] -> Result[Int, Error]) [error] -> Result[Int, Error] { f(0) }
var a_opt: A? = null
var b_opt: B? = null
if args.len() == 2 {
  a_opt = module.load(Path(args[0]))?.require(A)?
  b_opt = module.load(Path(args[1]))?.require(B)?
}
guard let a = a_opt else { exit 9 }
guard let b = b_opt else { exit 9 }
print (b.classify(a.fail, 3)?)
print f"relay {relay(a.fail)?}"
"""

test test_callable_returned_by_a_module_export_is_called { |ctx|
  let root = test.temp_dir(ctx, name: "module-returned-callable")?
  let makers = fp"{root}/makers.xsh"
  makers.write(MAKERS)
  let output = test.expect(ctx, RETURNED, status: 0, args: [f"{makers}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "stored 15 12 20\nimmediate 6 13\neffect negative\nproc 111\n", output.stdout
}

test test_record_with_a_callable_field_returned_by_a_module_export { |ctx|
  let root = test.temp_dir(ctx, name: "module-returned-record")?
  let ops = fp"{root}/ops.xsh"
  ops.write(OPS)
  let output = test.expect(ctx, RECORD, status: 0, args: [f"{ops}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "5 inc 6 15 10\n", output.stdout
}

test test_module_export_passed_as_a_callback_to_another_module { |ctx|
  let root = test.temp_dir(ctx, name: "module-export-callback")?
  let producer = fp"{root}/producer.xsh"
  let consumer = fp"{root}/consumer.xsh"
  producer.write(PRODUCER)
  consumer.write(CONSUMER)
  let output = test.expect(ctx, CALLBACK, status: 0, args: [f"{producer}", f"{consumer}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "err bad 3\nok 0\nrelay 0\n", output.stdout
}

test test_returned_callable_still_rejects_a_mistyped_argument { |ctx|
  let source = """type Makers = module { export pure adder(n: Int) -> pure(v: Int) -> Int }
let m = module.load(Path(args[0]))?.require(Makers)?
let add5 = m.adder(5)
print f"{add5("ten")}"
"""
  test.expect(ctx, source, status: 2, args: ["unused"], stderr: ["err[check.type-mismatch]"])?
}

test test_curried_callable_returned_across_a_module_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "module-curried-callable")?
  let curried = fp"{root}/curried.xsh"
  curried.write(CURRIED)
  let output = test.expect(ctx, CURRIED_CALLS, status: 0, args: [f"{curried}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "stored 300\nimmediate 400 600\nproc 700\n", output.stdout
}

test test_curried_callable_held_in_a_local_binding { |ctx|
  let source = """pure last(c: Int) -> Int { c * 100 }
pure middle(b: Int) -> pure(c: Int) -> Int { last }
pure curried(a: Int) -> pure(b: Int) -> pure(c: Int) -> Int { middle }
let h: pure(a: Int) -> pure(b: Int) -> pure(c: Int) -> Int = curried
let f = h(1)
let g = f(2)
print f"{g(3)} {h(1)(2)(4)}"
"""
  let output = test.expect(ctx, source, status: 0)?
  assert output.stdout == "300 400\n", output.stdout
}

test test_curried_callable_result_keeps_its_return_contract { |ctx|
  let source = """type C = module { export pure curried(a: Int) -> pure(b: Int) -> pure(c: Int) -> Int }
let m = module.load(Path(args[0]))?.require(C)?
let f = m.curried(1)
let g: pure(c: Int) -> Str = f(2)
print g(3)
"""
  test.expect(ctx, source, status: 2, args: ["unused"], stderr: ["err[check.type-mismatch]"])?
}

test test_export_read_through_a_guarded_optional_module_variable { |ctx|
  let root = test.temp_dir(ctx, name: "module-guarded-optional")?
  let producer = fp"{root}/producer.xsh"
  let consumer = fp"{root}/consumer.xsh"
  producer.write(PRODUCER)
  consumer.write(CONSUMER)
  let output = test.expect(ctx, GUARDED, status: 0, args: [f"{producer}", f"{consumer}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "err bad 3\nrelay 0\n", output.stdout
  test.expect(ctx, GUARDED, status: 9, args: [f"{producer}"], env: {XSH_MODULE_PATH: root})?
}

test test_recursive_enum_callable_result_keeps_its_physical_targets { |ctx|
  let enum_source = """enum Step {
  Next(pure(x: Int) -> Step),
  Done
}
pure go(x: Int) -> Step { Done }
"""
  let recursive = enum_source + """pure walk(cur: Step) -> Int {
  match cur {
    Next(f) => walk(f(1))
    Done => 0
  }
}
print f"{walk(Next(go))}"
"""
  let looping = enum_source + """pure count() -> Int {
  var cur: Step = Next(go)
  var n = 0
  while true {
    match cur {
      Next(f) => {
        cur = f(1)
        n += 1
      }
      Done => break
    }
  }
  n
}
print f"{count()}"
"""
  let chain = enum_source + """pure middle(x: Int) -> Step { Next(go) }
pure start(x: Int) -> Step { Next(middle) }
pure depth(cur: Step) -> Int {
  match cur {
    Next(f) => 1 + depth(f(1))
    Done => 0
  }
}
print f"{depth(Next(start))}"
"""
  let declared = enum_source + """pure depth(cur: Step) -> Int {
  match cur {
    Next(f) => 1 + depth(f(1))
    Done => 0
  }
}
print f"{depth(Done)}"
"""
  for row in [[recursive, "0\n"], [looping, "1\n"], [chain, "3\n"], [declared, "0\n"]] {
    let output = test.expect(ctx, row[0], status: 0)?
    assert output.stdout == row[1], output.stdout
    assert output.stderr == "", output.stderr
  }
  let rejected = test.expect(ctx, enum_source + """pure wrong(x: Int) -> Int { x }
let _ = Next(wrong)
""", status: 2, stderr: ["[check.callable-mismatch]", "it returns Int, expected Step"])?
  assert rejected.stdout == "", rejected.stdout
}

test test_export_read_through_a_guarded_require_result { |ctx|
  let root = test.temp_dir(ctx, name: "module-guarded-require")?
  let producer = fp"{root}/producer.xsh"
  let consumer = fp"{root}/consumer.xsh"
  producer.write(PRODUCER)
  consumer.write(CONSUMER)
  let source = """type A = module {
  export pure boxed(n: Int) -> Any
  export proc fail(code: Int) [error] -> Result[Int, Error]
}
proc relay(f: proc(code: Int) [error] -> Result[Int, Error]) [error] -> Result[Int, Error] { f(0) }
let raw = module.load(Path(args[0]))?
guard let m = raw.require(A) else { exit 9 }
print f"relay {relay(m.fail)?}"
"""
  let output = test.expect(ctx, source, status: 0, args: [f"{producer}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "relay 0\n", output.stdout
  test.expect(ctx, source, status: 9, args: [f"{consumer}"], env: {XSH_MODULE_PATH: root})?
}

# A `require` on a value held as `Any`, at top level and in a proc, binds its
# success payload by `guard let`; the export it reads is proved by the
# contract, on both routes.
test test_export_read_through_a_guarded_require_of_a_dynamic_value { |ctx|
  let root = test.temp_dir(ctx, name: "module-guarded-dynamic-require")?
  let producer = fp"{root}/producer.xsh"
  producer.write(PRODUCER)
  let header = """type A = module {
  export pure boxed(n: Int) -> Any
  export proc fail(code: Int) [error] -> Result[Int, Error]
}
proc relay(f: proc(code: Int) [error] -> Result[Int, Error]) [error] -> Result[Int, Error] { f(0) }
"""
  for case in [
    [header + """let raw: Any = if args.len() == 1 { module.load(Path(args[0]))? } else { 0 }
guard let m = raw.require(A) else { exit 9 }
print f"relay {relay(m.fail)?}"
""", "relay 0\n"],
    [header + """proc go(raw: Any) [error] -> Result[Int, Error] {
  guard let m = raw.require(A) else { return Ok(9) }
  relay(m.fail)
}
print f"{go(0)?} {go(module.load(Path(args[0]))?)?}"
""", "9 0\n"],
  ] {
    let script = test.temp_file(ctx, name: "guarded-dynamic-require.xsh", contents: bytes.from_text(case[0]))?
    let xsh = ctx.xsh_bin
    let direct = run.capture --text XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$root env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script $producer
    let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$root $xsh $script $producer
    for output in [direct, frames] {
      assert output.status.ok, output.stderr
      assert output.stdout == case[1], output.stdout + output.stderr
    }
  }
  let source = header + """let raw: Any = 0
guard let m = raw.require(A) else { exit 9 }
print f"relay {relay(m.fail)?}"
"""
  test.expect(ctx, source, status: 9, env: {XSH_MODULE_PATH: root})?
}
