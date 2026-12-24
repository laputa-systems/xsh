test test_empty_list_yielded_into_a_typed_collect_has_a_producer_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""type Entry = {raw: Bool, rest: List[Str]}
pure parse(lines: List[Str]) -> List[Entry] {
  let entries: List[Entry] = collect {
    for line in lines {
      yield {raw: true, rest: []}
    }
  }
  entries
}
pure nested(lines: List[Str]) -> List[List[Str]] {
  let rows: List[List[Str]] = collect {
    for line in lines {
      yield []
    }
  }
  rows
}
print ${parse(["a", "b"]).len()} ${nested(["a"]).len()}
""",
    status: 0,
  )?
  assert output.stdout == "2 1\n"
}

test test_typed_list_binding_accepts_conditional_branches_with_differing_item_types { |ctx|
  let output = test.expect(
    ctx,
    r"""pure targets(users: List[Str]) -> List[Str?] {
  let targets: List[Str?] = if users.is_empty() { [null] } else { [name for name in users] }
  targets
}
print ${targets([]).len()} ${targets(["a", "b"]).len()}
""",
    status: 0,
  )?
  assert output.stdout == "1 2\n"
}

test test_conditional_value_blocks_narrowed_by_a_null_test_keep_their_record_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""type Count = {saturated: Bool, value: Int}
pure pick(all: Bool, requested: Count?) -> Int {
  var count = {saturated: false, value: 4}
  if requested != null {
    count = if all { requested } else { requested }
  }
  if count.saturated { 0 } else { count.value }
}
print ${pick(true, null)} ${pick(false, {saturated: false, value: 9})} ${pick(true, {saturated: true, value: 9})}
""",
    status: 0,
  )?
  assert output.stdout == "4 9 0\n"
}

test test_error_transfer_in_a_proc_with_a_plain_return_type_is_bounded_by_its_error_effect { |ctx|
  test.expect(
    ctx,
    r"""proc read(flag: Bool) [error] -> Int {
  if ! flag { Err(error.failure("refused"))? }
  1
}
print ${read(true)}
read(false)
""",
    status: 3,
    stdout: ["1"],
    stderr: ["refused"],
  )?
}

test test_method_on_an_empty_list_literal_takes_its_receiver_contract_from_the_result { |ctx|
  let output = test.expect(
    ctx,
    r"""pure merge(names: List[Str]) -> List[Str] {
  let merged = [].extend(names)
  merged
}
print ${merge(["x", "y"]).len()}
""",
    status: 0,
  )?
  assert output.stdout == "2\n"
}

test test_equality_between_dynamic_record_fields_has_a_producer_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""proc main() [error] {
  let decoded = json.decode("{\"a\": {\"A\": 5, \"B\": 5}}")?
  let entry = json.get(decoded, ["a"])?.require(Record)?
  assert entry.B == entry.A
  print "equal"
}
""",
    status: 0,
  )?
  assert output.stdout == "equal\n"
}

test test_exit_inside_a_captured_match_arm_has_no_result_to_propagate { |ctx|
  let output = test.expect(
    ctx,
    r"""proc main() [fs, process, error] {
  let outcome = try {
    match fs.stat(p"/", follow_symlinks: true) {
      Ok(_) => {}
      Err(problem) => { print "cannot stat"; exit 1 }
    }
    1
  }
  print "done"
}
""",
    status: 0,
  )?
  assert output.stdout == "done\n"
}

test test_aggregate_arguments_without_an_item_type_take_the_imported_parameter_contract { |ctx|
  let root = test.temp_dir(ctx, name: "aggregate-arguments")?
  fp"{root}/layout.xsh".write_atomic(r"""##! Tab layout helpers.
## Tab stop layout.
export type Tabs = {stops: List[Int], interval: Int, relative: Bool}
## One report row.
export type Row = {name: Str, value: Int}
## Rows grouped for one report.
export type Report = {schema: Int, rows: List[Row]}
## Column of the next stop.
export pure next_stop(spec: Tabs, column: Int, unit = 1) -> Int {
  spec.interval * unit + column
}
""")
  let output = test.expect(
    ctx,
    r"""use layout
let width = 8
print ${layout.next_stop({stops: [], interval: width, relative: false}, 2, unit: width / 8)}
let report = layout.Report(schema: 1, rows: collect {})
print ${report.rows.len()}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "10\n0\n"
}

test test_constructor_list_field_of_dynamic_records_accepts_an_empty_literal { |ctx|
  let output = test.expect(
    ctx,
    r"""type Member = {key: Str, value: Any}
type Session = {members: List[Member], notes: List[Str]}
pure make() -> Int {
  var session: Session = Session(members: [], notes: [])
  session.notes.len()
}
print ${make()}
""",
    status: 0,
  )?
  assert output.stdout == "0\n"
}

test test_top_level_empty_collections_compare_after_they_grow { |ctx|
  for source in [
    r"""var seen = []
assert seen == []
seen += [1]
assert seen == [1]
assert [1] == seen
assert seen != [2]
print "equal"
""",
    r"""var seen = []
for name in ["a", "b"] { seen += [{name, tags: ["x"]}] }
assert seen == [{name: "a", tags: ["x"]}, {name: "b", tags: ["x"]}]
print "equal"
""",
    r"""var state = {seen: []}
state.seen += [1]
assert state == {seen: [1]}
print "equal"
""",
  ] {
    let output = test.run_xsh(ctx, source)?
    assert output.status == 0, output.stderr
    assert output.stdout == "equal\n"
  }
}

test test_equality_of_different_item_types_is_still_refused { |ctx|
  let output = test.run_xsh(ctx, "let seen = [1]\nassert seen == [\"x\"]\n")?
  assert output.status == 2
  assert "expected List[Int], found List[Str]" in output.stderr, output.stderr
}

test test_filesystem_children_stream_inside_a_captured_block { |ctx|
  let data = test.temp_dir(ctx, name: "captured-children")?
  fp"{data}/a.txt".write("one")
  for source in [
    r"""let found = try {
  var count = 0
  for entry in fs.children(p"DATA")? { count += entry.name.byte_len() }
  count
}?
print $found
""",
    r"""let found = try {
  let entries = fs.children(p"DATA")?
  var count = 0
  for entry in entries { count += entry.name.byte_len() }
  count
}?
print $found
""",
    r"""let found = try { fs.children(p"DATA")? |> map { .name.byte_len() } |> sum() }?
print $found
""",
    r"""proc size() [fs, error] -> Result[Int] {
  try {
    var count = 0
    for entry in fs.children(p"DATA")? { count += entry.name.byte_len() }
    count
  }
}
print ${size()?}
""",
  ] {
    let output = test.run_script(ctx, source.replace("DATA", with: f"{data}"))?
    assert output.status == 0, source + output.stderr
    assert output.stdout == "5\n", source + output.stdout
  }
}

test test_top_level_collected_items_reach_stream_calls { |ctx|
  let data = test.temp_dir(ctx, name: "collected-items")?
  fp"{data}/a.txt".write("one")
  for source in [
    r"""let roots = collect { yield p"DATA" }
for root in roots {
  let found = fs.children(root)
  if found is Err(_) { print "refused" } else { print "listed" }
}
""",
    r"""type Entry = {path: Path, size: Int}
let roots = collect { yield Entry(path: p"DATA", size: 1) }
for root in roots {
  let found = fs.walk(root.path)
  if found is Err(_) { print "refused" } else { print "listed" }
}
""",
    r"""let groups = collect { yield collect { yield p"DATA" } }
for group in groups {
  for root in group {
    let found = fs.children(root)
    if found is Err(_) { print "refused" } else { print "listed" }
  }
}
""",
    r"""let roots = loop { break [p"DATA"] }
for root in roots {
  let found = fs.children(root)
  if found is Err(_) { print "refused" } else { print "listed" }
}
""",
    r"""var turns = 0
let roots = loop {
  turns += 1
  if turns > 5 { break [] }
  if turns > 2 { break [p"DATA"] }
}
for root in roots {
  let found = fs.files(root)
  if found is Err(_) { print "refused" } else { print "listed" }
}
""",
  ] {
    let output = test.run_script(ctx, source.replace("DATA", with: f"{data}"))?
    assert output.status == 0, source + output.stderr
    assert output.stdout == "listed\n", source + output.stdout
  }
}

test test_top_level_collected_functions_can_be_called { |ctx|
  let output = test.expect(
    ctx,
    r"""pure increment(n: Int) -> Int { n + 1 }
pure double(n: Int) -> Int { n * 2 }
let steps: List[pure(n: Int) -> Int] = collect {
  yield increment
  yield double
}
for step in steps { print ${step(3)} }
""",
    status: 0,
  )?
  assert output.stdout == "4\n6\n", output.stdout
}
