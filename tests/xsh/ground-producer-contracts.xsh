test test_checked_list_storage_accepts_conditional_arms_with_null_and_empty_lists { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let nulls: List[Str?] = match -4 { 4 => [], 3 => ctx "label" { ["c"] }, else => [null] }
    let mixed: List[Str?] = if nulls.len() == 1 { ["c"] } else { ["c", null] }
    let empty: List[Str] = ctx "label" { [] }
    let appended: List[Bool] = [true, false] + []
    let braced: List[Int?] = { [86549, null] }
    out += [f"{nulls.len()}", f"{mixed.len()}", f"{empty.len()}", f"{appended.len()}", f"{braced.len()}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "1\n1\n0\n2\n2\n"
}

test test_negated_float_literal_in_list_receiver_lowers_as_float { |ctx|
  let output = test.expect(
    ctx,
    r"""const C0: Int = 18
enum E0 { E0V0(Int, Int), E0V1(Float, Int), E0V2 }
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let first: E0 = [E0V0(3, 15), E0V1(-7.75, 33)].get(1) ?? E0V2
    match first {
      E0V1(weight, _) => { out += [f"{weight}"] }
      else => {}
    }
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "-7.75\n"
}

test test_optional_field_guard_inside_optional_record_guard_narrows_the_read { |ctx|
  let output = test.expect(
    ctx,
    r"""type R0 = {f0: Int?, f1: Str}
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let counted: R0? = R0(f0: 4, f1: "a")
    let uncounted: R0? = R0(f0: null, f1: "b")
    let absent: R0? = null
    out += [if counted == null { "null" } else { if counted.f0 == null { "none" } else { f"{counted.f0}" } }]
    out += [if uncounted == null { "null" } else { if uncounted.f0 == null { "none" } else { f"{uncounted.f0}" } }]
    out += [if absent == null { "null" } else { if absent.f0 == null { "none" } else { f"{absent.f0}" } }]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "4\nnone\nnull\n"
}

test test_noncompleting_block_statements_discard_no_value { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    var count = 0
    while count < 3 {
      count += 1
      {
        break when count == 2
      }
    }
    out += [f"{count}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "2\n"
}

test test_map_comprehension_arguments_and_membership_containers_have_a_producer_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""proc measure(counts: Map[Int, Str], bonus: Int = 1) -> Int { counts.len() + bonus }
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    out += [f"{measure(counts: {[7]: "a" for x in [1, 2, 3]})}"]
    out += [f"{measure(...{counts: {[x]: "b" for x in [1, 2, 3]}, bonus: 10})}"]
    out += [f"{2 in {[x]: x for x in [1, 2]}}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "2\n13\ntrue\n"
}

test test_map_comprehension_takes_the_wider_value_type_of_its_function { |ctx|
  let output = test.expect(
    ctx,
    r"""pure by_name(names: List[Str], row: List[Union[Int, Str]?]) -> Map[Any] { {[names[i]]: row[i] for i in range(names.len())} }
pure returned(count: Int) -> Map[Int?] { return {[f"{i}"]: i for i in range(count)} }
proc wrapped(count: Int) -> Result[Map[Any]] { {[f"{i}"]: i for i in range(count)} }
pure nested(rows: List[List[Int?]]) -> List[Map[Any]] { [{[f"{i}"]: row[i] for i in range(row.len())} for row in rows] }
print (json.encode(by_name(["a", "b", "c"], [1, "x", null]))?)
print (json.encode(returned(2))?)
print (json.encode(wrapped(1)?)?)
print (json.encode(nested([[1, null], []]))?)
""",
    status: 0,
  )?
  assert output.stdout == """{"a":1,"b":"x","c":null}
{"0":0,"1":1}
{"0":0}
[{"0":1,"1":null},{}]
"""
  let refused = test.expect(ctx, "pure wrong(x: Int) -> Map[Str] { {[\"a\"]: x for _ in range(1)} }\nprint (json.encode(wrong(1))?)\n", status: 2)?
  assert "check.type-mismatch" in refused.stderr
}

test test_conditional_method_receiver_uses_each_arms_narrowed_type { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let name: Str? = if true { "ab" } else { "cd" }
    if name != null {
      out += [(if false { name } else { "ß" }).upper()]
      out += [(if true { name } else { "ß" }).upper()]
    }
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "SS\nAB\n"
}

test test_empty_map_call_survives_argument_reordering_and_conditional_storage { |ctx|
  let output = test.expect(
    ctx,
    r"""proc keyed(counts: Map[Str], bonus: Int = 9) -> Int { counts.len() + bonus }
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    out += [f"{keyed(map.empty(), bonus: 3)}"]
    let counts: Map[Int?] = match 6 { 3 => map.empty(), 4 => {["a"]: null}, else => {["b"]: 5, ["c"]: null} }
    out += [f"{counts.len()}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "3\n2\n"
}

test test_type_tested_dynamic_receiver_resolves_its_method { |ctx|
  let output = test.expect(
    ctx,
    r"""pure refine(value: Any) -> Str {
  guard value is Str else {
    return "unknown"
  }
  value.trim()
}
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    out += [refine(" a "), refine(3)]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "a\nunknown\n"
}

test test_narrowed_optional_conditions_are_boolean_controls { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let flag: Bool? = if true { true } else { false }
    if flag != null {
      let direct: Int = if flag { 1 } else { 2 }
      let chosen: Int = if if false { flag } else { true } { 15 } else { 12 }
      out += [f"{direct}", f"{chosen}"]
    }
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "1\n15\n"
}

test test_plain_run_value_is_a_status { |ctx|
  let output = test.expect(
    ctx,
    r"""proc check() [process] -> Result[Unit] {
  let status = run true
  guard status else {
    return error.fail("true failed")
  }
  print "ok"
}
check()?
""",
    status: 0,
  )?
  assert output.stdout == "ok\n"
}

test test_returned_conditional_tails_check_each_arm_against_the_result_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""type R0 = {weight: Float, f1: Int, f2: Bool?}
proc rows(pick: Bool) [] -> Result[List[R0?]] {
  match pick {
    false => if true {
      [R0(f1: 8, weight: 2500.0, f2: false), R0(f1: 21, f2: null, weight: 0.1)]
    } else {
      [null, R0(f1: 7, f2: false, weight: -7.75)]
    }
    true => if false {
      [R0(f1: 30, f2: null, weight: 1.25)]
    } else {
      [R0(f1: 6, f2: false, weight: 0.001), R0(f1: 10, weight: 0.5, f2: true)]
    }
  }
}
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    out += [f"{rows(false)?.len()}", f"{rows(true)?.len()}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "2\n2\n"
}

test test_returned_context_tail_checks_its_map_literal_against_the_function_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""pure labels(flag: Bool) -> Map[Str?] {
  if flag {
    {["a"]: "x", ["b"]: null}
  } else {
    ctx "scope" {
      {["c"]: "y"}
    }
  }
}
proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    out += [f"{labels(true).len()}", f"{labels(false).len()}"]
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "2\n1\n"
}

test test_comprehension_over_a_context_block_of_a_narrowed_optional_iterates_the_payload { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fuzz_main() [] -> Result[List[Str]] {
  try {
    var out: List[Str] = []
    let p0: Str? = if true { "ab" } else { null }
    if p0 != null {
      out += [f"{[x for x in ctx "" { p0 }].len()}"]
    }
    out
  }
}
for line in fuzz_main()? { print ${line} }
""",
    status: 0,
  )?
  assert output.stdout == "2\n"
}

test test_empty_list_argument_reaches_an_optional_list_parameter_by_name { |ctx|
  let output = test.expect(
    ctx,
    r"""pure first_word(words: List[Str]? = null) -> Bool {
  words != null
}
type Holder = {words: List[Str]}
pure held(holder: Holder?) -> Bool {
  holder != null
}
let named = first_word(words: [])
let positional = first_word([])
let absent = first_word()
let nested = held(holder: Holder(words: []))
assert first_word(words: [])
assert held(holder: {words: []})
print f"{named} {positional} {absent} {nested}"
""",
    status: 0,
  )?
  assert output.stdout == "true true false true\n"
}

test test_narrowed_optional_enum_field_of_a_pattern_binding_is_readable { |ctx|
  let output = test.expect(
    ctx,
    r"""enum Ordering: Str { Older = "lt", Same = "eq" }
type Installed = {version: Str, ordering: Ordering?}
enum State { Gone, There(Installed) }

pure holds(o: Ordering) -> Bool {
  o == .Same
}

pure classify(state: State) -> Str {
  match state {
    Gone => "gone"
    There(installed) => {
      if installed.ordering == null {
        "none"
      } else if holds(installed.ordering) {
        "holds"
      } else {
        "no"
      }
    }
  }
}

pure guarded(state: State) -> Bool {
  match state {
    Gone => false
    There(installed) => {
      guard installed.ordering != null else { return false }
      holds(installed.ordering)
    }
  }
}

print classify(.Gone)
print classify(.There(Installed(version: "1", ordering: null)))
print classify(.There(Installed(version: "1", ordering: .Same)))
print classify(.There(Installed(version: "1", ordering: .Older)))
print guarded(.There(Installed(version: "1", ordering: .Same)))
print guarded(.There(Installed(version: "1", ordering: null)))
""",
    status: 0,
  )?
  assert output.stdout == "gone\nnone\nholds\nno\ntrue\nfalse\n"
}

test test_empty_map_literal_reaches_a_map_of_any_in_every_argument_position { |ctx|
  let output = test.expect(
    ctx,
    r"""type Host = {name: Str, vars: Map[Str, Any]}
pure size(vars: Map[Str, Any]) -> Int {
  vars.len()
}
pure host_named(name: Str) -> Host {
  Host(name: name, vars: {})
}
pure pick(cond: Bool, table: Map[Str, Any]) -> Map[Str, Any] {
  let chosen = if cond { table } else { {} }
  chosen
}
pure fallback(table: Map[Str, Any]?) -> Host {
  Host(name: "fallback", vars: table ?? {})
}
pure conditional(cond: Bool, table: Map[Str, Any]) -> Int {
  size(vars: if cond { table } else { {} })
}
let table: Map[Str, Any] = {["k"]: 1}
print host_named("a").vars.len()
print size(vars: {})
print pick(false, table).len()
print pick(true, table).len()
print fallback(null).vars.len()
print fallback(table).vars.len()
print conditional(false, table)
print conditional(true, table)
""",
    status: 0,
  )?
  assert output.stdout == "0\n0\n0\n1\n0\n1\n0\n1\n"
}

test test_match_arm_block_without_a_tail_finishes_a_unit_result_function { |ctx|
  let output = test.expect(
    ctx,
    r"""proc ready(x: Int) -> Result[Int, Error] {
  Ok(x)
}

proc guarded(x: Int) -> Result[Unit, Error] {
  match ready(x) {
    Err(error) => Err(error)
    Ok(value) => {
      guard value > 0 else {
        return error.fail("not positive")
      }
    }
  }
}

proc bound(x: Int) -> Result[Unit, Error] {
  match x {
    0 => Ok()
    else => {
      let doubled = x * 2
      print f"doubled {doubled}"
    }
  }
}

proc outer(x: Int) -> Result[Str, Error] {
  match guarded(x) {
    Ok(_) => Ok("fine")
    Err(error) => Err(error)
  }
}

let fine = outer(1)?
let rejected = outer(0) is Err(_)
let skipped = bound(0) is Ok(_)
let finished = bound(2) is Ok(_)
print $fine
print $rejected
print $skipped
print $finished
""",
    status: 0,
  )?
  assert output.stdout == "doubled 4\nfine\ntrue\ntrue\ntrue\n"
}

test test_populated_map_argument_reaches_a_dynamic_map_parameter_by_name { |ctx|
  let output = test.expect(
    ctx,
    r"""pure size(w: Map[Str, Any]) -> Int {
  w.len()
}
let named = size(w: {["a"]: 1})
let positional = size({["a"]: 1})
print f"{named} {positional}"
""",
    status: 0,
  )?
  assert output.stdout == "1 1\n"
}

test test_record_passed_whole_after_a_null_test_on_its_proc_field { |ctx|
  let output = test.expect(
    ctx,
    r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}
type Outer = {registry: Registry, n: Int}

proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
pure offers(registry: Registry) -> Int { registry.offered.len() }
pure outer_offers(outer: Outer) -> Int { outer.n + offers(outer.registry) }
proc listen(registry: Registry, watch: Watcher) [error] -> Result[Int, Error] {
  Ok(offers(registry) + watch("now")?)
}

proc parameter(registry: Registry) [error] -> Result[Int, Error] {
  if let watch = registry.watch { return listen(registry, watch) }
  Ok(0)
}

proc tested(registry: Registry) -> Int {
  if registry.watch != null { return offers(registry) }
  0
}

proc local() -> Int {
  let registry = Registry(watch: tick, offered: {a: 1, b: 2})
  if let watch = registry.watch { return offers(registry) }
  0
}

proc reassigned(first: Registry) -> Int {
  var registry = first
  registry = Registry(watch: tick, offered: {a: 1, b: 2, c: 3})
  if let watch = registry.watch { return offers(registry) }
  0
}

proc looped(registries: List[Registry]) -> Int {
  var total = 0
  for registry in registries {
    if let watch = registry.watch { total += offers(registry) }
  }
  total
}

proc nested(outer: Outer) -> Int {
  if let watch = outer.registry.watch { return offers(outer.registry) + outer_offers(outer) }
  0
}

let some = Registry(watch: tick, offered: {a: 1})
let none = Registry(watch: null, offered: {a: 1})
print f"{parameter(some)?} {parameter(none)?}"
print f"{tested(some)} {tested(none)}"
print f"{local()} {reassigned(none)} {looped([some, none, some])}"
print f"{nested(Outer(registry: some, n: 10))} {nested(Outer(registry: none, n: 10))}"
""",
    status: 0,
  )?
  assert output.stdout == "8 0\n1 0\n2 3 2\n12 0\n"
}

test test_null_test_does_not_let_a_record_reach_a_stricter_parameter_later { |ctx|
  let output = test.expect(
    ctx,
    r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Loose = {watch: Watcher?, offered: Map[Any]}
type Strict = {watch: Watcher, offered: Map[Any]}

pure strict(value: Strict) -> Int { value.offered.len() }

proc route(first: Loose) -> Int {
  var value = first
  if let watch = value.watch {
    value = Loose(watch: null, offered: {})
    return strict(value)
  }
  0
}

print f"{route(Loose(watch: null, offered: {}))}"
""",
    status: 2,
  )?
  assert "check." in output.stderr
}

test test_list_given_away_as_any_and_empty_list_in_a_constructor_comprehension { |ctx|
  let output = test.expect(
    ctx,
    r"""enum Side { Left, Right }
type Item = {tags: List[Int], n: Int}
type Box = {items: List[Item]}

pure side(value: Side, m: Map[Int]) -> Int {
  match value {
    Left => return m.len()
    Right => return 0 - m.len()
  }
}

pure make(ns: List[Int]) -> Box { Box(items: [{tags: [], n: n} for n in ns]) }
proc loose(n: Int) -> Result[Any] { [n, 2] }

let given = loose(side(.Left, {a: 1}))?.require(List[Int])?
let made = make([4, 5])
print f"{given.len()} {given[0]} {made.items.len()} {made.items[1].n} {made.items[0].tags.len()}"
""",
    status: 0,
  )?
  assert output.stdout == "2 1 2 5 0\n"
}

test test_constructor_comprehension_still_answers_for_its_items { |ctx|
  let output = test.expect(
    ctx,
    r"""type Item = {tags: List[Int], n: Int}
type Box = {items: List[Item]}
pure make(ns: List[Str]) -> Box { Box(items: [{tags: [], n: n} for n in ns]) }
print make(["a"]).items.len()
""",
    status: 2,
  )?
  assert "check." in output.stderr
}

test test_proc_field_narrowed_by_an_earlier_exit { |ctx|
  let output = test.expect(
    ctx,
    r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}

proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
pure offers(registry: Registry) -> Int { registry.offered.len() }
proc hear(watch: Watcher) [error] -> Result[Int, Error] { watch("now") }

proc guarded(registry: Registry) [error] -> Result[Int, Error] {
  guard registry.watch != null else { return Ok(9) }
  let watch = registry.watch
  Ok(watch("now")? + registry.watch("now")? + hear(registry.watch)? + offers(registry))
}

proc returned(registry: Registry) [error] -> Result[Int, Error] {
  if registry.watch == null { return Ok(9) }
  let watch = registry.watch
  Ok(watch("now")? + registry.watch("now")? + hear(registry.watch)? + offers(registry))
}

proc otherwise(registry: Registry) [error] -> Result[Int, Error] {
  if registry.watch != null { let seen = 1 } else { return Ok(9) }
  registry.watch("now")
}

proc between(first: Registry) [error] -> Result[Int, Error] {
  var registry = first
  if registry.watch == null { return Ok(9) }
  let before = offers(registry)
  registry.offered = {}
  Ok(before + registry.watch("now")? + offers(registry))
}

proc looped(registries: List[Registry]) [error] -> Result[Int, Error] {
  var total = 0
  var registry = registries[0]
  for next in registries {
    registry = next
    if registry.watch == null { continue }
    total += registry.watch("now")? + offers(registry)
  }
  Ok(total)
}

let some = Registry(watch: tick, offered: {a: 1})
let none = Registry(watch: null, offered: {a: 1})
print f"{guarded(some)?} {guarded(none)?}"
print f"{returned(some)?} {returned(none)?}"
print f"{otherwise(some)?} {otherwise(none)?}"
print f"{between(some)?} {between(none)?}"
print f"{looped([some, none, some])?}"
""",
    status: 0,
  )?
  assert output.stdout == "22 9\n22 9\n7 9\n8 9\n16\n"
}

test test_proc_field_read_in_a_pipeline_stage_under_its_null_test { |ctx|
  let output = test.expect(
    ctx,
    r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}

proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
pure offers(registry: Registry) -> Int { registry.offered.len() }

proc branch(registry: Registry) -> Int {
  if let watch = registry.watch {
    return [1, 2] |> where { |i| i > 0 } |> map { |i| offers(registry) + i } |> sum
  }
  0
}

proc called(registry: Registry) [error] -> Result[Int, Error] {
  if registry.watch != null {
    return Ok([1, 2] |> map { |i| registry.watch("now")? + i } |> sum)
  }
  Ok(0)
}

proc after_exit(first: Registry) -> Int {
  var registry = first
  if registry.watch == null { return 9 }
  [1, 2] |> map { |i| offers(registry) + i } |> sum
}

let some = Registry(watch: tick, offered: {a: 1})
let none = Registry(watch: null, offered: {a: 1})
print f"{branch(some)} {branch(none)}"
print f"{called(some)?} {called(none)?}"
print f"{after_exit(some)} {after_exit(none)}"
""",
    status: 0,
  )?
  assert output.stdout == "5 0\n17 0\n5 9\n"
}

test test_proc_field_loses_its_narrowing_when_the_record_may_have_changed { |ctx|
  let prelude = r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}

proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
pure offers(registry: Registry) -> Int { registry.offered.len() }
var shared = Registry(watch: tick, offered: {})
proc wipe() { shared = Registry(watch: null, offered: {}) }
proc go(first: Registry) [error] -> Result[Int, Error] {
  var registry = first
"""
  let bodies = [
    "  if registry.watch == null { return Ok(9) }\n  registry = first",
    "  if registry.watch == null { return Ok(9) }\n  registry.watch = null",
    "  if registry.watch == null { return Ok(9) }\n  if true { registry = first }",
    "  if registry.watch == null { let unused = 1 }\n  let filler = 1",
    "  guard shared.watch != null else { return Ok(9) }\n  wipe()",
  ]
  for body in bodies {
    let read = if "shared" in body { "shared" } else { "registry" }
    let output = test.expect(ctx, f"{prelude}{body}\n  {read}.watch(\"now\")\n}}\nprint f\"{{go(shared)?}}\"\n", status: 2)?
    assert "err[check.unknown-method]" in output.stderr
    assert ":12:3" in output.stderr
  }
}

test test_top_level_optional_proc_field_uses_its_proved_read_view { |ctx|
  let prelude = r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}
proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
let enabled: Registry = Registry(watch: tick, offered: {a: 1})
let disabled = Registry(watch: null, offered: {a: 1})
"""
  let read = """print f"{enabled.watch("now")?}"
"""
  let bodies = [
    """if enabled.watch != null { print f"{enabled.watch("now")?}" }
if disabled.watch != null { print f"{disabled.watch("now")?}" }
""",
    "guard enabled.watch != null else { exit 9 }\n" + read,
    "assert enabled.watch != null\n" + read,
    "if enabled.watch == null { exit 9 }\n" + read,
  ]
  for body in bodies {
    assert test.expect(ctx, prelude + body, status: 0)?.stdout == "7\n"
  }

  let overwritten = r"""var current = enabled
if current.watch != null {
  current.watch = null
  print f"{current.watch("now")?}"
}
"""
  assert "err[check.unknown-method]" in test.expect(ctx, prelude + overwritten, status: 2)?.stderr
}

test test_optional_record_parameter_keeps_its_signature_under_proc_field_narrowing { |ctx|
  let source = r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}
proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
pure offers(registry: Registry) -> Int { registry.offered.len() }

proc nested(r: Registry?) [error] -> Result[Int] {
  if r != null {
    if r.watch != null { return Ok(offers(r)) }
  }
  Ok(0)
}

proc early(r: Registry?) [error] -> Result[Int] {
  if r == null { return Ok(0) }
  if r.watch == null { return Ok(0) }
  Ok(r.watch("now")? + offers(r))
}

let enabled = Registry(watch: tick, offered: {a: 1})
let disabled = Registry(watch: null, offered: {a: 1})
print f"{nested(enabled)?} {nested(disabled)?} {nested(null)?}"
print f"{early(enabled)?} {early(disabled)?} {early(null)?}"
"""
  assert test.expect(ctx, source, status: 0)?.stdout == "1 0 0\n8 0 0\n"

  let defaulted = source.replace("proc early(r: Registry?)", with: "proc early(r: Registry? = null)") + r"""print f"{early()?}"
"""
  assert test.expect(ctx, defaulted, status: 0)?.stdout == "1 0 0\n8 0 0\n0\n"
}

test test_scheme_record_field_still_requires_its_own_guard { |ctx|
  let shared = r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}
proc tick(since: Str) -> Result[Int, Error] { Ok(7) }
let enabled = Registry(watch: tick, offered: {a: 1})
"""
  let compatible = r"""pure offers(registry: Registry) -> Int { registry.offered.len() }
pure choose(registry: Registry?, value) {
  if let present = registry {
    if present.watch != null {
      if offers(present) > 0 { return value }
    }
  }
  null
}
let disabled = Registry(watch: null, offered: {a: 1})
let count: Int? = choose(enabled, 12)
let word: Str? = choose(enabled, "sky")
assert choose(disabled, 12) == null
assert choose(null, "sky") == null
print f"{count ?? 0} {word ?? "none"}"
"""
  assert test.expect(ctx, shared + compatible, status: 0)?.stdout == "12 sky\n"

  let missing_guard = r"""proc missing_guard(registry: Registry?, value) {
  if let present = registry {
    let _ = present.watch("now")?
  }
  value
}
print f"{missing_guard(enabled, 12)?}"
"""
  let rejected = test.expect(ctx, shared + missing_guard, status: 2)?
  assert "err[check.unknown-method]" in rejected.stderr
}

test test_guarded_proc_field_calls_load_when_every_producer_is_null { |ctx|
  let prelude = r"""type Watcher = proc(since: Str) [error] -> Result[Int, Error]
type Registry = {watch: Watcher?, offered: Map[Any]}
let disabled = Registry(watch: null, offered: {a: 1})
let missing: Registry? = null
"""
  for body in [
    """if disabled.watch != null { print f"{disabled.watch("now")?}" }
""",
    """if missing != null { if missing.watch != null { print f"{missing.watch("now")?}" } }
""",
    """proc call(r: Registry) [error] -> Result[Int] {
  if r.watch == null { return Ok(0) }
  Ok(r.watch("now")?)
}
let _ = call(disabled)?
""",
  ] {
    assert test.expect(ctx, prelude + body + "print \"done\"\n", status: 0)?.stdout == "done\n"
  }
}
