const WRAPPER = """##! Generalized exports.
## Returns its argument.
export pure wrap(f) { f }
## Applies a callback.
export pure apply(callback, value) { callback(value) }
"""

const INSTANCES = """type Ints = module { export pure wrap(f: Int) -> Int }
type Strs = module { export pure wrap(f: Str) -> Str }
type Callbacks = module {
  export pure wrap(f: pure(x: Int) -> Int) -> pure(x: Int) -> Int
  export pure apply(callback: pure(x: Int) -> Int, value: Int) -> Int
}
pure inc(x: Int) -> Int { x + 1 }
let raw = module.load(Path(args[0]))?
let ints = raw.require(Ints)?
let strs = raw.require(Strs)?
let callbacks = raw.require(Callbacks)?
let wrapped = callbacks.wrap(inc)
print f"{ints.wrap(3)} {strs.wrap("s")} {wrapped(1)} {callbacks.apply(inc, 9)}"
proc in_proc(file: Path) -> Int {
  let local = module.load(file)?.require(Ints)?
  local.wrap(40) + 2
}
print f"proc {in_proc(Path(args[0]))}"
"""

const MISMATCH = """type Bad = module { export pure wrap(f: Int) -> Str }
match module.load(Path(args[0]))?.require(Bad) {
  Ok(_) => print "unexpected"
  Err(e) => print $e.message
}
"""

test test_generalized_export_satisfies_concrete_contracts { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-export")?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write(WRAPPER)
  let output = test.expect(ctx, INSTANCES, status: 0, args: [f"{wrapper}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "3 s 2 10\nproc 42\n", output.stdout
}

test test_generalized_export_rejects_a_contract_it_cannot_instantiate { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-mismatch")?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write(WRAPPER)
  let output = test.expect(ctx, MISMATCH, status: 0, args: [f"{wrapper}"], env: {XSH_MODULE_PATH: root})?
  assert "mismatched export `wrap`" in output.stdout, output.stdout
}
