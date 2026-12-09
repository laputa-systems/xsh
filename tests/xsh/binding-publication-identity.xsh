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

test test_capture_refresh_preserves_types_and_resource_identity { |ctx|
  test.expect(ctx, r"""var selected: Any = 1
proc install(v: Any) { selected = v }
type Left = {n: Int}
type Right = {n: Int}
stream one(n: Int) [] -> Stream[Int] { yield n }
var active = one(1)
proc replace_stream(s: Stream[Int]) { active = s }
let a = fs.tempdir()?
let b = fs.tempdir()?
a.write(p"marker", "a")?
b.write(p"marker", "b")?
if true {
  install(1.0)
  assert selected.require(Float)? == 1.0
  install(p"label")
  assert selected.require(Path)? == p"label"
  install("label")
  assert selected.require(Str)? == "label"
  let left: Left = {n: 1}
  let right: Right = {n: 1}
  install(left)
  install(right)
  assert selected.require(Right)?.n == 1
  install(a)
  install(b)
  assert selected.require(FsRoot)?.read_text(p"marker")? == "b"
  replace_stream(one(2))
  var seen = 0
  for n in active { seen += n }
  assert seen == 2
}
""", status: 0)?
}
