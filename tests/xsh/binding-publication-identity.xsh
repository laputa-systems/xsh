test test_capture_replaces_callable_specialization { |ctx|
  test.expect(ctx, r"""pure identity(value) { value }
let numbers: pure(value: Int) -> Int = identity
let words: pure(value: Str) -> Str = identity
var selected: Pure = numbers
proc install(replacement: Pure) { selected = replacement }
if true {
  install(words)
  assert selected.call("ready") == "ready"
}
""", status: 0)?
}

test test_root_assignment_publishes_equal_declaration_with_new_contract { |ctx|
  test.expect(ctx, r"""pure identity(value) { value }
let numbers: pure(value: Int) -> Int = identity
let words: pure(value: Str) -> Str = identity
var selected: Pure = numbers
proc read() -> Any { selected.call("ready") }
if true {
  selected = words
  assert read() == "ready"
}
""", status: 0)?
}
