# A bare name in a module means what the module declares. The entry file's
# variants are not in scope there, so a module may reuse one of their names for
# a pattern binding, a function, or a variant of its own.

const TWO = """##! Steps.
## Two nullary variants.
export enum Two { A, B }
"""

const OTHER = """##! Other.
## Lowercase variants.
export enum Distance { far, near }
"""

# Runs an entry file that shares names with the module, on both routes.
proc check_scope(ctx: TestContext, name: Str, module: Str, root: Str, expected: Str) [fs, process, env, error] {
  let dir = test.temp_dir(ctx, name: f"variant-scope-{name}")?
  fp"{dir}/steps.xsh".write(module)
  fp"{dir}/other.xsh".write(OTHER)
  let entry = test.temp_file(ctx, name: f"variant-scope-{name}.xsh", contents: bytes.from_text("use steps\n" + root))?
  let xsh = ctx.xsh_bin
  let direct = run.capture --text XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$dir env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $entry
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off XSH_MODULE_PATH=$dir $xsh $entry
  for output in [direct, frames] {
    assert output.status.ok, f"{name}: {output.stderr}"
    assert output.stdout == expected, f"{name}: {output.stdout}{output.stderr}"
  }
}

test test_module_pattern_binding_may_share_an_entry_variant_name { |ctx|
  check_scope(
    ctx,
    name: "binding-catch-all",
    module: TWO + """## Shows.
export pure show(step: Two) -> Str {
  match step {
    idle => if idle == A { "bound A" } else { "bound B" }
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(steps.A))
print (steps.show(steps.B))
print (match idle { idle => "idle", busy(_) => "busy" })
""",
    expected: "bound A\nbound B\nidle\n",
  )
  check_scope(
    ctx,
    name: "binding-any",
    module: TWO + """## Shows.
export pure show(value: Any) -> Str {
  match value {
    idle => f"bound {idle is Int}"
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
print (steps.show(idle))
""",
    expected: "bound true\nbound false\n",
  )
  check_scope(
    ctx,
    name: "binding-int",
    module: TWO + """## Shows.
export pure show(value: Int) -> Int {
  match value {
    4 => 0
    idle => idle + 1
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
print (steps.show(5))
""",
    expected: "0\n6\n",
  )
  check_scope(
    ctx,
    name: "binding-list",
    module: TWO + """## Shows.
export pure show(value: List[Int]) -> Int {
  match value {
    [idle, busy] => idle + busy
    else => 0
  }
}
""",
    root: """enum Mode { idle, busy }
print (steps.show([4, 5]))
""",
    expected: "9\n",
  )
  check_scope(
    ctx,
    name: "binding-record",
    module: TWO + """## Row.
export type Row = {idle: Int}
## Shows.
export pure show(value: Row) -> Int {
  match value { {idle: idle} => idle, else => 0 }
}
""",
    root: """enum Mode { idle, busy }
print (steps.show({idle: 5}))
""",
    expected: "5\n",
  )
  check_scope(
    ctx,
    name: "binding-payload-field",
    module: """##! Steps.
## Own.
export enum Own { Some(Int), Pair(Int, Int) }
## Shows.
export pure show(step: Own) -> Int {
  match step { Some(idle) => idle, Pair(idle, busy) => idle + busy }
}
""",
    root: """enum Mode { idle, busy }
print (steps.show(steps.Some(5)))
print (steps.show(steps.Pair(5, 6)))
""",
    expected: "5\n11\n",
  )
  check_scope(
    ctx,
    name: "binding-proc",
    module: TWO + """## Shows.
export proc show(step: Two) {
  match step {
    A => print "a"
    idle => { fail "bound" }
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
steps.show(steps.A)?
match steps.show(steps.B) {
  Ok(_) => print "ok"
  Err(e) => print f"{e.message}"
}
""",
    expected: "a\nbound\n",
  )
}

# With an `Any` subject the wrong variant test compiled and matched nothing.
test test_module_pattern_binding_matches_every_dynamic_value { |ctx|
  check_scope(
    ctx,
    name: "binding-any-unused",
    module: TWO + """## Shows.
export pure show(value: Any) -> Str {
  match value { idle => "bound" }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
print (steps.show(idle))
""",
    expected: "bound\nbound\n",
  )
  check_scope(
    ctx,
    name: "binding-fallback-any",
    module: TWO + """## Shows.
export pure show(value: Any) -> Str {
  match value {
    4 => "four"
    idle => "bound"
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
print (steps.show(5))
""",
    expected: "four\nbound\n",
  )
}

# Controls: these forms already resolved names in the module.
test test_module_names_shadowing_entry_variants_controls { |ctx|
  check_scope(
    ctx,
    name: "binding-payload",
    module: TWO + """## Shows.
export pure show(value: Result[Int, Error]) -> Str {
  match value {
    Ok(idle) => f"ok {idle}"
    Err(_) => "err"
  }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(Ok(4)))
""",
    expected: "ok 4\n",
  )
  check_scope(
    ctx,
    name: "binding-lowercase-payload",
    module: TWO + """## Shows.
export pure show(value: Int) -> Int {
  match value { busy => busy + 1 }
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
""",
    expected: "5\n",
  )
  check_scope(
    ctx,
    name: "function-call",
    module: TWO + """pure busy(n: Int) -> Int { n * 10 }
## Shows.
export pure show(n: Int) -> Int { busy(n) + 1 }
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
print (match busy(2) { idle => 0, busy(n) => n })
""",
    expected: "41\n2\n",
  )
  check_scope(
    ctx,
    name: "function-call-any",
    module: TWO + """pure busy(n: Int) -> Any { n * 10 }
## Shows.
export pure show(n: Int) -> Any { busy(n) }
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4) is Int)
""",
    expected: "true\n",
  )
  check_scope(
    ctx,
    name: "function-value",
    module: TWO + """pure idle(n: Int) -> Int { n + 1 }
## Shows.
export pure show(n: Int) -> List[Int] { [n] |> map(idle) |> collect }
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4).len())
""",
    expected: "1\n",
  )
  check_scope(
    ctx,
    name: "function-param",
    module: TWO + """## Shows.
export pure show(busy: pure(n: Int) -> Int) -> Int { busy(4) }
""",
    root: """enum Mode { idle, busy(Int) }
pure ten(n: Int) -> Int { n * 10 }
print (steps.show(ten))
""",
    expected: "40\n",
  )
  check_scope(
    ctx,
    name: "nullary-function",
    module: TWO + """pure idle() -> Int { 7 }
## Shows.
export pure show() -> Int { idle() }
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show())
""",
    expected: "7\n",
  )
  check_scope(
    ctx,
    name: "local",
    module: TWO + """## Shows.
export pure show(n: Int) -> Int {
  let idle = n + 1
  idle
}
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(4))
""",
    expected: "5\n",
  )
  check_scope(
    ctx,
    name: "same-name-variant",
    module: """##! Steps.
## Own.
export enum Own { idle, busy(Str) }
## Shows.
export pure show(step: Own) -> Str {
  match step { idle => "own idle", busy(s) => s }
}
## Makes.
export pure make() -> Own { busy("own") }
""",
    root: """enum Mode { idle, busy(Int) }
print (steps.show(steps.make()))
print (steps.show(steps.idle))
print (match busy(3) { idle => 0, busy(n) => n })
""",
    expected: "own\nown idle\n3\n",
  )
  check_scope(
    ctx,
    name: "root-binding",
    module: TWO + """
""",
    root: """use other
pure pick(value: Int) -> Int { match value { far => far + 1 } }
print (pick(4))
""",
    expected: "5\n",
  )
}
