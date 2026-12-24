proc assert_output(ctx: TestContext, source: Str, output: Str) [fs, process, error] {
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == output, source + ran.stdout
  assert ran.stderr == "", source + ran.stderr
}

test test_a_generic_alias_returns_its_callable_argument { |ctx|
  let prefix = r"""pure twice(value: Int) -> Int { value * 2 }
pure keep(f, value) { let _ = f(value); f }
"""
  let body = r"""let alias = keep
let doubled = alias(twice, 1)
print ${doubled(4)} ${doubled(...{value: 7})}
"""
  assert_output(ctx, prefix + body, "8 14\n")?
  assert_output(ctx, prefix + "if true {\n" + body + "}\n", "8 14\n")?
  assert_output(ctx, prefix + "proc go() {\n" + body + "}\ngo()\n", "8 14\n")?
}

test test_a_stored_callable_binds_to_a_wider_signature { |ctx|
  let prefix = r"""type Wide = proc(n: Int) [fs, error] -> Int
type Narrow = proc(n: Int) [error] -> Int
type Box = {step: Narrow}
proc same(n: Int) [error] -> Int { n }
"""
  let body = r"""let box: Box = {step: same}
let steps: List[Narrow] = [same]
let field: Wide = box.step
let item: Wide = steps[0]
print ${field(1)} ${item(2)}
"""
  assert_output(ctx, prefix + body, "1 2\n")?
  assert_output(ctx, prefix + "if true {\n" + body + "}\n", "1 2\n")?
  assert_output(ctx, prefix + "proc go() [fs, error] {\n" + body + "}\ngo()\n", "1 2\n")?
}

test test_an_alias_of_main_takes_only_a_splice_of_known_length { |ctx|
  let prefix = r"""proc main(name: Str = "none") { print $name }
let start = main
let names = ["a"]
"""
  for call in ["start(@names)", "start.call(@names)?", "proc go() { let inner = main; inner(@names) }\ngo()"] {
    let rejected = test.run_script(ctx, prefix + call + "\n")?
    assert !rejected.success, call
    assert "[check.splice-target]" in rejected.stderr, call + rejected.stderr
  }
  assert_output(ctx, prefix + "start(@[\"b\"])\n", "b\nnone\n")?
  assert_output(ctx, prefix + "main(@names)\n", "a\nnone\n")?
}
