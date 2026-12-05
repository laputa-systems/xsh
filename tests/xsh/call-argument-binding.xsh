# Calls bind arguments one at a time: an argument that needs frame work, a
# default, a spliced argument and a captured binding must all land in the
# parameter the checker chose, in source order, with effects once.

test test_call_arguments_that_need_frames_bind_in_source_order { |ctx|
  let result = test.expect(
    ctx,
    r"""proc tick(label: Str, value: Int) [io] -> Int {
  print f"{label}"
  return value
}
pure combine(a: Int, b: Int, c: Int, d: Int) -> Int { a * 1000 + b * 100 + c * 10 + d }
proc drive() [io] -> Int {
  return combine(tick("a", 1), tick("b", 2), tick("c", 3), tick("d", 4))
}
print f"{drive()}"
""",
    status: 0,
    args: [],
    env: {},
    stdin: b"",
    name: "call-argument-order.xsh",
  )?
  assert result.stdout == "a\nb\nc\nd\n1234\n", result.stdout
}

test test_call_arguments_mix_defaults_labels_and_spliced_records { |ctx|
  let result = test.expect(
    ctx,
    r"""pure join(a: Str, b: Str = "-", c: Str = "+", d: Str = "!") -> Str { a + b + c + d }
let fields = {a: "x", c: "z"}
print join("1") join("1", "2") join("1", d: "4") join(...fields) join(d: "q", a: "w")
""",
    status: 0,
    args: [],
    env: {},
    stdin: b"",
    name: "call-argument-defaults.xsh",
  )?
  assert result.stdout == "1-+! 12+! 1-+4 x-z! w-+q\n", result.stdout
}

test test_call_with_captured_mutation_writes_back_and_pure_calls_do_not_capture { |ctx|
  let result = test.expect(
    ctx,
    r"""var counter = 0
proc bump(by: Int, extra: Int) -> Int {
  counter += by + extra
  return counter
}
pure twice(n: Int, m: Int) -> Int { n + m }
let first = bump(1, 2)
let second = bump(twice(1, 1), 3)
print f"{first} {second} {counter}"
""",
    status: 0,
    args: [],
    env: {},
    stdin: b"",
    name: "call-capture-writeback.xsh",
  )?
  assert result.stdout == "3 8 8\n", result.stdout
}

test test_script_main_splice_arguments_and_helper_calls_keep_their_binding { |ctx|
  let result = test.expect(
    ctx,
    r"""proc helper(a: Str, b: Str) -> Str { a + b }
proc main(...rest: List[Str]) [io] {
  print f"{helper("x", "y")} {rest.len()}"
}
main(@args)
""",
    status: 0,
    args: ["one", "two"],
    env: {},
    stdin: b"",
    name: "call-script-main.xsh",
  )?
  assert result.stdout == "xy 2\n", result.stdout
}
