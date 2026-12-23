proc expect_spread_routes(ctx: TestContext, source: Str, status: Int, stdout: Str, diagnostic = "") [fs, process, error] {
  let xsh = ctx.xsh_bin
  let script = test.temp_file(ctx, name: "map-spread.xsh", contents: bytes.from_text(source))?
  let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  let frames = run.capture --text XSH_PREPARED_CACHE=off XSH_INTERNAL_TEST_FORCE_FRAMES=1 $xsh $script
  for output in [direct, frames] {
    assert output.status.shell_code()? == status, output.stderr
    assert output.stdout == stdout, output.stdout + output.stderr
    if diagnostic == "" {
      assert output.stderr == "", output.stderr
    } else {
      assert diagnostic in output.stderr, output.stderr
    }
  }
}

test test_fresh_map_spread_widens_copied_values { |ctx|
  expect_spread_routes(ctx, r"""
pure has_values(items: Map[Any]) -> Bool { !items.is_empty() }
let ints: Map[Int] = {a: 41}
if has_values({...ints}) { print "present" } else { print "empty" }
""", 0, "present\n")
}

test test_fresh_map_spread_keeps_overwrite_order { |ctx|
  expect_spread_routes(ctx, r"""
pure expected(items: Map[Any]) -> Bool {
  let a = items["a"].require(Int)?
  let b = items["b"].require(Str)?
  a == 23 and b == "word"
}
let ints: Map[Int] = {a: 41}
if expected({...ints, b: "word", a: 23}) { print "present" } else { print "wrong" }
""", 0, "present\n")
}

test test_map_spread_keeps_exact_and_contextual_empty_sources { |ctx|
  expect_spread_routes(ctx, r"""
pure has_values(items: Map[Int]) -> Bool { !items.is_empty() }
let ints: Map[Int] = {a: 41}
if has_values({...ints}) { print "same" } else { print "wrong" }
if has_values({...{}}) { print "wrong" } else { print "empty" }
""", 0, "same\nempty\n")
}

test test_fresh_map_spread_rejects_incompatible_keys_and_values { |ctx|
  expect_spread_routes(ctx, r"""
pure has_values(items: Map[Int, Any]) -> Bool { !items.is_empty() }
let ints: Map[Int] = {a: 41}
if has_values({...ints}) { print "wrong" }
""", 2, "", "check.type-mismatch")
  expect_spread_routes(ctx, r"""
pure has_values(items: Map[Str]) -> Bool { !items.is_empty() }
let ints: Map[Int] = {a: 41}
if has_values({...ints}) { print "wrong" }
""", 2, "", "check.type-mismatch")
}

test test_fresh_map_spread_does_not_validate_signed_values_as_uint { |ctx|
  expect_spread_routes(ctx, r"""
pure inspect(items: Map[UInt]) -> Bool { items["a"] > 0 }
let ints: Map[Int] = {a: -41}
if inspect({...ints}) { print "positive" } else { print "not positive" }
""", 2, "", "ground map spread has incompatible entries")
}
