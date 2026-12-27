type Box = {n: Int}

const OVERWRITTEN_TYPE_TEST = """proc f(start: Any) [] -> List[Int] {
  var v = start
  var out: List[Int] = []
  let ok = v is Int and [{
    let r: Int = v
    v = "text"
    out = out + [r]
    1
  } for _ in range(2)].len() == 2
  out
}
print f"{f(1).len()}"
"""

const OVERWRITTEN_NEGATED_TEST = """proc f(start: Any) [] -> List[Int] {
  var v = start
  var out: List[Int] = []
  let ok = !(v is Int) or [{
    let r: Int = v
    v = "text"
    out = out + [r]
    1
  } for _ in range(2)].len() == 2
  out
}
print f"{f(1).len()}"
"""

const TESTED_NODES = r"""type Inner = {name: Str?, tag: Union[Int, Str]}
type Node = {kind: Union[Int, Str], seen: Union[Int, Str]?, any: Any, inner: Inner?, n: Int}
let nodes: List[Node] = [
  {kind: 3, seen: null, any: 1, inner: {name: "b", tag: 1}, n: 1},
  {kind: "a", seen: 5, any: "a", inner: null, n: 2},
  {kind: 1, seen: "ab", any: null, inner: {name: null, tag: "t"}, n: 3},
]
"""

const OVERWRITTEN_NULL_TEST = """proc f(start: Int?) [] -> List[Int] {
  var v = start
  var out: List[Int] = []
  let ok = v != null and [{
    let r: Int = v
    v = null
    out = out + [r]
    1
  } for _ in range(2)].len() == 2
  out
}
print f"{f(1).len()}"
"""

const OVERWRITTEN_GENERIC_TEST = """proc f(start: Any, w) [] -> List[Int] {
  let _ = w
  var v = start
  var out: List[Int] = []
  let ok = v is Int and [{
    let r: Int = v
    v = "text"
    out = out + [r]
    1
  } for _ in range(2)].len() == 2
  out
}
print f"{f(1, 1).len()}"
"""

const OVERWRITTEN_GENERIC_FIELD_TEST = """type Row = {a: Any, b: Int?}
proc f(start: Row, w) [] -> List[Int] {
  let _ = w
  var v = start
  var out: List[Int] = []
  let ok = v.a is Int and v.b != null and [{
    let r: Int = v.a + v.b
    v = {a: "text", b: null}
    out = out + [r]
    1
  } for _ in range(2)].len() == 2
  out
}
print f"{f({a: 1, b: 2}, 1).len()}"
"""

const OVERWRITTEN_MAP_TEST = """proc f(start: Any) [] -> Int {
  var v = start
  if v is Int {
    let m = {[f"{i}"]: {
      let r: Int = v
      v = "text"
      r
    } for i in range(2)}
    m.len()
  } else { 0 }
}
print f"{f(1)}"
"""

const OVERWRITTEN_QUALIFIER_TEST = """proc f(start: Any) [] -> Int {
  var v = start
  if v is Int {
    [i for i in range(2) if {
      let r: Int = v
      v = "text"
      r == 1
    }].len()
  } else { 0 }
}
print f"{f(1)}"
"""

const KEPT_TYPE_TEST = """proc source(start: Any) [] -> Int {
  var v = start
  if v is Int { [i for i in range({ let n: Int = v; v = "text"; n })].len() } else { 0 }
}
proc read(start: Any) [] -> Int {
  var v = start
  if v is Int { [v for _ in range(1)].len() } else { 0 }
}
proc other(start: Any) [] -> Int {
  var v = start
  var w = 0
  if v is Int { let _ = [{ let r: Int = v; w = w + r; 1 } for _ in range(2)]; w } else { 0 }
}
print f"{source(2)} {read(1)} {other(1)}"
"""

pure early_return(fill: Bool) -> Box {
  var x: Box? = null
  if fill {
    x = {n: 1}
  }

  if x == null {
    let empty = Box(0)
    return empty
  }

  x
}

proc assigned_in_a_block(fill: Bool) [fs, error] -> Result[Box] {
  var x: Box? = null
  if fill {
    tempdir scratch {
      x = {n: if scratch.exists() { 1 } else { 2 }}
    }?
  }

  if x == null {
    let empty = Box(0)
    return Ok(empty)
  }

  x
}

pure larger_in_map(attempt: Int?, seen: Int) -> Map[Int] {
  var m: Map[Int] = {}
  if attempt != null {
    m = m.set("a", if attempt > seen { attempt } else { seen })
  }

  m
}

pure from_branches(attempt: Int?, seen: Int) -> Int {
  let absent = 0
  if attempt != null {
    let first = if seen > 0 { attempt } else { seen }
    let second = if seen > 0 { seen } else { attempt }
    let third = {
      let _ = seen
      attempt
    }
    return first * 100 + second * 10 + third
  }

  absent
}

pure lookup(value: Any, name: Str) -> Any {
  if value is Map[Any] and name in value { value[name] } else { null }
}

pure lookup_reassigned(source: Any, name: Str) -> Any {
  var value = source
  value = if value is Map[Any] and name in value { value[name] } else { null }
  value
}

pure starts_with_one(source: Any) -> Bool {
  var value = source
  while value is List[Int] and value.len() > 1 { value = value[0..1] }
  value is List[Int] and 1 in value and value[0] == 1
}

pure outside_or_missing(value: Any, name: Str) -> Bool {
  !(value is Map[Any]) or name not in value
}

pure present(value: Any, name: Str) -> Bool {
  guard value is Map[Any] else { return false }
  name in value
}

type Lease = {address: Int?, renewals: Int}

type Session = {lease: Lease, name: Str}

error LeaseError = Missing

proc copied_lease(lease: Lease) [error] -> Result[Lease] {
  guard lease.address == null else {
    let held = lease
    return Ok(held)
  }
  Ok(lease)
}

proc copied_address(session: Session) [error] -> Result[Int, LeaseError] {
  guard let _ = session.lease.address else { fail .Missing() }
  let held = session.lease
  Ok(held.address)
}

proc renewed(session: Session) [error] -> Result[Session] {
  guard session.lease.address != null else { return Ok(session) }
  let whole = {...session, lease.renewals: session.lease.renewals + 1}
  let parts = {lease: whole.lease, name: whole.name}
  Ok(parts)
}

proc named(lease: Lease) [error] -> Result[Session] {
  guard lease.address != null else { return Ok({lease, name: "none"}) }
  let session = {lease, name: "a"}
  Ok(session)
}

proc renewed_twice(lease: Lease) [error] -> Result[Lease] {
  guard lease.address != null else { return Ok(lease) }
  var held = {...lease, renewals: lease.renewals + 1}
  held = {...held, renewals: held.renewals + 1}
  Ok(held)
}

test test_a_type_test_narrows_the_rest_of_its_condition {
  assert lookup({a: 1}, "a").require(Int)? == 1
  assert lookup({a: 1}, "b") == null
  assert lookup([1], "a") == null
  assert lookup_reassigned({a: {a: 2}}, "a").require(Map[Int])?["a"] == 2
  assert lookup_reassigned("a", "a") == null
  assert starts_with_one([1, 2, 3])
  assert !starts_with_one([2, 1])
  assert !starts_with_one("1")
  assert outside_or_missing(1, "a") and outside_or_missing({b: 1}, "a")
  assert !outside_or_missing({a: 1}, "a")
  assert present({a: 1}, "a") and !present({a: 1}, "b") and !present("a", "a")
}

test test_a_record_read_after_an_early_return_is_narrowed {
  assert early_return(true).n == 1
  assert early_return(false).n == 0
  assert assigned_in_a_block(true)?.n == 1
  assert assigned_in_a_block(false)?.n == 0
}

test test_a_copy_of_a_narrowed_record_keeps_the_narrowed_type {
  let held = Lease(address: 7, renewals: 1)
  let empty = Lease(address: null, renewals: 1)
  assert copied_lease(held)?.address == 7
  assert copied_lease(empty)?.address == null
  assert copied_address({lease: held, name: "a"}) == Ok(7)
  assert copied_address({lease: empty, name: "a"}) is Err(.Missing)
  assert renewed({lease: held, name: "a"})? == {lease: {address: 7, renewals: 2}, name: "a"}
  assert renewed({lease: empty, name: "a"})?.lease.renewals == 1
  assert named(held)? == {lease: held, name: "a"}
  assert named(empty)? == {lease: empty, name: "none"}
  assert renewed_twice(held)?.renewals == 3
  assert renewed_twice(empty)?.renewals == 1
}

test test_a_narrowed_value_from_a_branch_or_block_has_the_payload_type {
  assert (larger_in_map(3, 1).get("a") ?? 0) == 3
  assert (larger_in_map(3, 7).get("a") ?? 0) == 7
  assert larger_in_map(null, 7).is_empty()
  assert from_branches(3, 1) == 313
  assert from_branches(null, 1) == 0
}

test test_a_condition_does_not_narrow_a_loop_that_overwrites_the_value { |ctx|
  for case in [
    {source: OVERWRITTEN_TYPE_TEST, code: "check.dynamic-boundary", at: ":5:18"},
    {source: OVERWRITTEN_NEGATED_TEST, code: "check.dynamic-boundary", at: ":5:18"},
    {source: OVERWRITTEN_NULL_TEST, code: "check.type-mismatch", at: ":5:18"},
    {source: OVERWRITTEN_GENERIC_TEST, code: "check.dynamic-boundary", at: ":6:18"},
    {source: OVERWRITTEN_GENERIC_FIELD_TEST, code: "check.dynamic-boundary", at: ":7:18"},
    {source: OVERWRITTEN_MAP_TEST, code: "check.dynamic-boundary", at: ":5:20"},
    {source: OVERWRITTEN_QUALIFIER_TEST, code: "check.dynamic-boundary", at: ":5:20"},
  ] {
    let script = test.temp_file(ctx, name: "overwritten.xsh", contents: bytes.from_text(case.source))?
    let output = run.capture --text XSH_PREPARED_CACHE=off ${ctx.xsh_bin} $script
    assert output.status.exited_with(2) and output.stdout.is_empty(), output.stdout + output.stderr
    assert case.code in output.stderr and case.at in output.stderr, output.stderr
    assert "full_ir_verification" not in output.stderr, output.stderr
  }

  let kept = test.expect(ctx, KEPT_TYPE_TEST, status: 0)?
  assert kept.stdout == "2 1 2\n", kept.stdout
}

test test_an_if_let_guard_fallthrough_keeps_a_mutable_read_verifiable { |ctx|
  let source = """var rows: List[Int] = [1, 2]
let x: Result[Int, Str] = Ok(1)
if let Err(_) = x { exit 1 }
print rows.len()
"""
  let script = test.temp_file(ctx, name: "pattern-guard-fallthrough.xsh", contents: bytes.from_text(source))?
  let output = run.capture --text XSH_PREPARED_CACHE=off ${ctx.xsh_bin} $script
  assert output.status.exited_with(0), output.stdout + output.stderr
  assert output.stdout == "2\n", output.stdout
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_type_tests_narrow_reads_in_a_block { |ctx|
  test.expect(
    ctx,
    f"""{TESTED_NODES}pure whole(n: Node) -> Int {{ n.n }}
# At the top level of a file.
assert nodes |> any {{ |n| n.kind is Int and n.kind > 2 }}
assert nodes |> any .kind is Str and .kind.starts_with("a")
assert (nodes |> where {{ |n| n.kind is Int and whole(n) == 1 }} |> count()) == 1
let sums: List[Int] = nodes |> map {{ |n| if n.kind is Int {{ n.kind + n.n }} else {{ 0 }} }} |> collect()
assert sums == [4, 0, 4]
let locals: List[Int] = nodes |> map {{ |n| let k = n.kind; if k is Int {{ k + 1 }} else {{ 0 }} }} |> collect()
assert locals == [4, 0, 2]
assert [n.n for n in nodes if n.kind is Str and n.kind.starts_with("a")] == [2]
assert [n.n for n in nodes if n.any is Str and n.any.starts_with("a")] == [2]
assert (nodes |> where {{ |n| n.inner != null and n.inner.tag is Str and n.inner.tag.starts_with("t") }} |> count()) == 1
for n in nodes {{ if n.kind is Str and n.kind.starts_with("a") {{ print f"{{n.kind.upper()}}" }} }}
# In a function.
pure big(nodes: List[Node]) -> Bool {{ nodes |> any {{ |n| n.kind is Int and n.kind > 2 }} }}
pure texts(nodes: List[Node]) -> List[Str] {{ nodes |> map {{ |n| if n.kind is Str {{ n.kind.upper() }} else {{ "-" }} }} |> collect() }}
pure tagged(nodes: List[Node]) -> Int {{ nodes |> where .inner != null and .inner.tag is Int and .inner.tag > 0 |> count() }}
assert big(nodes) and texts(nodes) == ["-", "A", "-"] and tagged(nodes) == 1
""",
    status: 0,
    stdout: ["A\n"],
  )?
}

test test_a_type_test_and_a_null_test_leave_one_member_of_a_nullable_union { |ctx|
  test.expect(
    ctx,
    f"""{TESTED_NODES}pure show(v: Union[Int, Str]?) -> Str {{
  return "none" when v == null
  return f"{{v + 1}}" when v is Int
  v.upper()
}}
pure field(n: Node) -> Str {{
  if n.seen == null {{ return "none" }}
  if n.seen is Int {{ return f"{{n.seen + 1}}" }}
  n.seen.upper()
}}
pure either(n: Node, x) -> Bool {{ let _ = x; n.seen != null and n.seen is Str and n.seen.starts_with("a") }}
assert [show(n.seen) for n in nodes] == ["none", "6", "AB"]
assert [field(n) for n in nodes] == ["none", "6", "AB"]
assert [either(n, 1) for n in nodes] == [false, false, true]
assert (nodes |> where {{ |n| n.seen != null and n.seen is Str and n.seen.starts_with("a") }} |> count()) == 1
""",
    status: 0,
  )?
}

test test_null_tests_of_two_levels_narrow_a_read_at_the_top_level { |ctx|
  test.expect(
    ctx,
    f"""{TESTED_NODES}let first = nodes |> where {{ |n| n.inner != null and n.inner.name != null and n.inner.name != "a" }} |> collect()
assert first.len() == 1
assert nodes |> any .inner != null and .inner.name != null and .inner.name.starts_with("b")
assert [n.n for n in nodes if n.inner != null and n.inner.name != null and n.inner.name.starts_with("b")] == [1]
assert nodes |> any {{ |n| let i = n.inner; i != null and i.name != null and i.name.starts_with("b") }}
for n in nodes {{
  if n.inner != null {{
    if n.inner.name != null {{ print f"{{n.inner.name.upper()}}" }}
  }}
}}
""",
    status: 0,
    stdout: ["B\n"],
  )?
}

test test_a_null_test_narrows_a_local_and_an_item_of_generic_code { |ctx|
  test.expect(
    ctx,
    r"""type Node = {verdict: Str?}
let nodes: List[Node] = [{verdict: "b"}, {verdict: null}]
pure item(nodes) { nodes |> any { |x| x.verdict != null and x.verdict != "a" } }
pure short(nodes) { nodes |> any .verdict != null and .verdict != "a" }
pure mapped(nodes) { nodes |> map { |x| x.verdict != null and x.verdict.starts_with("b") } |> collect() }
pure comprehended(nodes) { [x.verdict != null and x.verdict != "a" for x in nodes] }
pure local(nodes) { let x = nodes[0]; x.verdict != null and x.verdict != "a" }
pure copied(nodes) { let x = nodes[0]; let v = x.verdict; v != null and v.starts_with("b") }
pure whole(words) { words |> any { |w| w != null and w != "a" } }
let words: List[Str?] = ["a", null]
let none: List[Node] = [{verdict: null}]
assert item(nodes) and short(nodes) and mapped(nodes) == [true, false]
assert comprehended(nodes) == [true, false]
assert local(nodes) and copied(nodes) and !whole(words)
assert !item(none) and !local(none)
""",
    status: 0,
  )?
}
