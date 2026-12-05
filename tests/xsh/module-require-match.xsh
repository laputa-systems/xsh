const PLUGIN = """##! Plugin.
## Returns one.
export pure v() -> Int { 1 }
pure twice(x: Int) -> Int { x * 2 }
## Doubles its input.
export let id: pure(x: Int) -> Int = twice
"""

const CONTRACT = """type M = module {
  export pure v() -> Int
  export let id: pure(x: Int) -> Int
}
type Missing = module { export pure absent() -> Int }
"""

const TOP_LEVEL = CONTRACT + """let raw = module.load(Path(args[0]))?
match raw.require(M) {
  Ok(m) => print f"statement {m.v()} {m.id(3)}"
  Err(e) => print f"err {e.message}"
}
let n = match raw.require(M) {
  Ok(m) => m.v() + m.id(5)
  Err(_) => 0
}
print f"value {n}"
match raw.require(Missing) {
  Ok(m) => print f"unexpected {m.absent()}"
  Err(_) => print "missing"
}
if let Ok(m) = raw.require(M) { print f"if-let {m.id(7)}" }
"""

const NESTED = CONTRACT + """match module.load(Path(args[0])) {
  Ok(raw) => match raw.require(M) {
    Ok(m) => print f"nested {m.v()} {m.id(4)}"
    Err(e) => print f"require {e.message}"
  }
  Err(e) => print f"load {e.message}"
}
let again = module.load(Path(args[0]))?.require(M)?
print f"after {again.v()}"
"""

const IN_FUNCTION = CONTRACT + """proc load_value(file: Path) -> Int {
  let raw = module.load(file)?
  match raw.require(M) {
    Ok(m) => m.id(m.v() + 10)
    Err(_) => -1
  }
}
proc nested(file: Path) -> Int {
  match module.load(file) {
    Ok(raw) => match raw.require(M) {
      Ok(m) => m.id(20)
      Err(_) => -2
    }
    Err(_) => -3
  }
}
print f"proc {load_value(Path(args[0]))} {nested(Path(args[0]))}"
"""

test test_match_on_require_binds_the_module_at_top_level { |ctx|
  let root = test.temp_dir(ctx, name: "module-require-match-top")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(PLUGIN)
  let output = test.expect(ctx, TOP_LEVEL, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "statement 1 6\nvalue 11\nmissing\nif-let 14\n", output.stdout
}

test test_nested_and_proc_match_on_require_binds_the_module { |ctx|
  let root = test.temp_dir(ctx, name: "module-require-match-nested")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(PLUGIN)
  let output = test.expect(ctx, NESTED, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "nested 1 8\nafter 1\n", output.stdout
  let in_proc = test.expect(ctx, IN_FUNCTION, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert in_proc.stdout == "proc 22 40\n", in_proc.stdout
}

test test_match_on_require_still_rejects_an_unknown_export { |ctx|
  let source = CONTRACT + """let raw = module.load(Path(args[0]))?
match raw.require(M) {
  Ok(m) => print f"{m.absent()}"
  Err(_) => print "err"
}
"""
  test.expect(ctx, source, status: 2, args: ["unused"], stderr: ["err[check.unknown-method]"])?
}

test test_type_pattern_cannot_stand_in_for_require { |ctx|
  let source = CONTRACT + """let any: Any = module.load(Path(args[0]))?
match any {
  m is M => print f"typed {m.v()}"
  else => print "other"
}
"""
  test.expect(ctx, source, status: 2, args: ["unused"], stderr: ["err[check.callable-type]", "cannot bind"])?
  let value_only = """type V = module { export let x: Int }
let any: Any = 1
match any {
  _ is V => print "module"
  else => print "other"
}
"""
  let output = test.expect(ctx, value_only, status: 0)?
  assert output.stdout == "other\n", output.stdout
}

test test_match_rebinds_a_required_module { |ctx|
  let root = test.temp_dir(ctx, name: "module-require-rebind")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(PLUGIN)
  let source = CONTRACT + """let raw = module.load(Path(args[0]))?
match raw.require(M) {
  Ok(m) => match m {
    n => print f"rebind {n.v()}"
  }
  Err(e) => print f"err {e.message}"
}
"""
  let output = test.expect(ctx, source, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "rebind 1\n", output.stdout
}

test test_pattern_conditions_bind_a_required_module { |ctx|
  let root = test.temp_dir(ctx, name: "module-require-conditions")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(PLUGIN)
  let source = CONTRACT + """let raw = module.load(Path(args[0]))?
let label = if let Ok(m) = raw.require(M) { f"expr {m.v()}" } else { "none" }
print $label
var rounds = 0
while let Ok(m) = raw.require(M) {
  rounds = rounds + m.v()
  if rounds >= 2 { break }
}
print f"while {rounds}"
if let Ok(m) = raw.require(Missing) { print f"unexpected {m.absent()}" } else { print "missing" }
"""
  let output = test.expect(ctx, source, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "expr 1\nwhile 2\nmissing\n", output.stdout
}
