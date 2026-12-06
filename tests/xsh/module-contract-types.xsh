const NEGATIVES = """##! Negative integers behind `Int` returns.
type Row = {a: Int, b: Str}
## A negative integer.
export pure neg() -> Int { -1 }
## A negative integer inside a result.
export pure res() -> Result[Int, Error] { Ok(-2) }
## A negative integer inside a record.
export pure rec() -> Row { {a: -3, b: "x"} }
## A negative integer inside a union.
export pure uni() -> Union[Int, Str] { -4 }
## A negative integer inside a record inside a result.
export pure nested() -> Result[Row, Error] { Ok({a: -5, b: "y"}) }
"""

const RETURN_CONTRACTS = """type Unsigned = {a: UInt}
type Signed = {a: Int}
type Top = module { export pure neg() -> UInt }
type InResult = module { export pure res() -> Result[UInt, Error] }
type InRecord = module { export pure rec() -> Unsigned }
type InUnion = module { export pure uni() -> Union[UInt, Str] }
type Nested = module { export pure nested() -> Result[Unsigned, Error] }
type Narrower = module { export pure nested() -> Result[Signed, Error] }
"""

# Runs `source` with a loaded module with the prepared cache off, then with
# a cache, cold and warm. Every run must print `stdout`. `xsht test
# --force-frames` runs the same file on the frame route.
proc expect_cached_and_uncached(ctx: TestContext, source: Str, root: Path, args: List[Str], stdout: Str) [fs, process, error] -> Result[Unit] {
  let off = test.expect(ctx, source, status: 0, args:, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  assert off.stdout == stdout, f"cache off: {off.stdout}"
  let cache = fp"{root}/cache".display()
  for round in ["cold", "warm"] {
    let cached = test.expect(ctx, source, status: 0, args:, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: cache})?
    assert cached.stdout == stdout, f"{round} cache: {cached.stdout}"
  }
  Ok()
}

test test_loaded_contract_refuses_an_int_return_where_it_promises_uint { |ctx|
  let root = test.temp_dir(ctx, name: "contract-return-uint-loaded")?
  fp"{root}/negatives.xsh".write(NEGATIVES)
  let source = f"""{RETURN_CONTRACTS}
let raw = module.load(Path(args[0]))?
match raw.require(Top) {{
  Ok(m) => print f"top accepted {{m.neg()}}"
  Err(error) => {{ assert error is MismatchedExport; print "top refused" }}
}}
match raw.require(InResult) {{
  Ok(_) => print "result accepted"
  Err(error) => {{ assert error is MismatchedExport; print "result refused" }}
}}
match raw.require(InRecord) {{
  Ok(_) => print "record accepted"
  Err(error) => {{ assert error is MismatchedExport; print "record refused" }}
}}
match raw.require(InUnion) {{
  Ok(_) => print "union accepted"
  Err(error) => {{ assert error is MismatchedExport; print "union refused" }}
}}
match raw.require(Nested) {{
  Ok(_) => print "nested accepted"
  Err(error) => {{ assert error is MismatchedExport; print "nested refused" }}
}}
print f"narrower {{raw.require(Narrower)?.nested()?.a}}"
"""
  expect_cached_and_uncached(ctx, source, root, [f"{root}/negatives.xsh"], "top refused\nresult refused\nrecord refused\nunion refused\nnested refused\nnarrower -5\n")?
}
