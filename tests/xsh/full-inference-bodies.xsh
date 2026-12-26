test test_full_inference_body_patterns_guards_and_while { |ctx|
  let output = test.expect(
    ctx,
    r"""error BodyChoiceError = Missing
pure choose(outcome, fallback) {
  var selected = fallback
  match outcome {
    Ok(value) if value != fallback => selected = value
    Ok(_) => selected = fallback
    Err(_) => selected = fallback
  }
  selected
}
pure count(items) {
  var index = 0
  while index < items.len() {
    index += 1
  }
  index
}
let number = choose(Ok(9), 4)
let word = choose(Ok("ready"), "waiting")
let missing: Result[Int, BodyChoiceError] = Err(BodyChoiceError.Missing())
let fallback = choose(missing, 6)
let numbers = count([1, 2, 3])
let words = count(["one", "two"])
print $number
print $word
print $fallback
print $numbers
print $words
""",
    status: 0,
    stdout: ["9\nready\n6\n3\n2\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_record_map_set_updates_and_comprehensions { |ctx|
  let output = test.expect(
    ctx,
    r"""pure rebuild(row) {
  let {name: name, items: items} = row
  let copied = [item for item in items]
  var indexed = {[0]: copied[0]}
  indexed[1] = copied[1]
  let unique = set.from([item for item in copied])
  let updated = {...row, name: name.upper(), items: copied.push(copied[0]), index: indexed, unique: unique}
  updated
}
let numbers = rebuild({name: "nums", items: [3, 1]})
let words = rebuild({name: "words", items: ["b", "a"]})
assert numbers.name == "NUMS"
assert numbers.items == [3, 1, 3]
assert numbers.index[1] == 1
assert numbers.unique == set.from([1, 3])
assert words.name == "WORDS"
assert words.items == ["b", "a", "b"]
assert words.index[1] == "a"
assert words.unique == set.from(["a", "b"])
print numbers.items.len()
print words.items.len()
""",
    status: 0,
    stdout: ["3\n3\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_index_slice_and_optional_fields { |ctx|
  let output = test.expect(
    ctx,
    r"""type IntRow = {name: Str, items: List[Int]}
type StrRow = {name: Str, items: List[Str]}
pure inspect(maybe, start, end) {
  let name = maybe?.name ?? "missing"
  let items = maybe?.items ?? []
  let selected = if items.len() == 0 { null } else { items[start] }
  let slice = items[start..end]
  {name: name, selected: selected, slice: slice}
}
let present: IntRow? = {name: "numbers", items: [2, 4, 6]}
let absent: IntRow? = null
let text: StrRow? = {name: "words", items: ["a", "b"]}
let selected = inspect(present, 1, 3)
let missing = inspect(absent, 0, 0)
let word = inspect(text, 1, 2)
print ${selected.name} ${selected.selected ?? -1} ${json.encode(selected.slice)?}
print ${missing.name} ${missing.selected ?? -1} ${missing.slice.len()}
print ${word.name} ${word.selected ?? "missing"} ${json.encode(word.slice)?}
""",
    status: 0,
    stdout: ["numbers 4 [4,6]\nmissing -1 0\nwords b [\"b\"]\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_defaults_spreads_splices_and_source_order { |ctx|
  let output = test.expect(
    ctx,
    r"""proc note(label: Str, value: Int) [io] -> Int {
  print $label
  return value
}
pure score(first: Int, second: Int = 5, ...rest: List[Int]) -> Int {
  var total = first + second
  for value in rest {
    total += value
  }
  total
}
proc forward(row) [io] {
  let {metadata: metadata, first: first, second: second, rest: rest} = row
  let options = {second: note("second", second), first: note("first", first)}
  let spread = score(...options, @rest)
  let defaulted = score(first: note("default", first))
  {metadata: metadata, spread: spread, defaulted: defaulted}
}
let number = forward({metadata: 11, first: 2, second: 3, rest: [4, 6]})?
let word = forward({metadata: "tag", first: 1, second: 2, rest: [3]})?
print ${number.metadata} ${number.spread} ${number.defaulted}
print ${word.metadata} ${word.spread} ${word.defaulted}
""",
    status: 0,
    stdout: ["second\nfirst\ndefault\nsecond\nfirst\ndefault\n11 15 7\ntag 6 6\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_ground_defaults_spreads_splices_and_source_order { |ctx|
  let output = test.expect(
    ctx,
    r"""type GroundForwardRow = {metadata: Str, first: Int, second: Int, rest: List[Int]}
type GroundForwardResult = {metadata: Str, spread: Int, defaulted: Int}
proc note(label: Str, value: Int) [io] -> Int {
  print $label
  return value
}
pure score(first: Int, second: Int = 5, ...rest: List[Int]) -> Int {
  var total = first + second
  for value in rest {
    total += value
  }
  total
}
proc forward(row: GroundForwardRow) [io] -> Result[GroundForwardResult] {
  let {metadata: metadata, first: first, second: second, rest: rest} = row
  let options = {second: note("second", second), first: note("first", first)}
  let spread = score(...options, @rest)
  let defaulted = score(first: note("default", first))
  return Ok({metadata: metadata, spread: spread, defaulted: defaulted})
}
let number = forward({metadata: "number", first: 2, second: 3, rest: [4, 6]})?
let word = forward({metadata: "tag", first: 1, second: 2, rest: [3]})?
print ${number.metadata} ${number.spread} ${number.defaulted}
print ${word.metadata} ${word.spread} ${word.defaulted}
""",
    status: 0,
    stdout: ["second\nfirst\ndefault\nsecond\nfirst\ndefault\nnumber 15 7\ntag 6 6\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_try_retry_and_captured_error { |ctx|
  let output = test.expect(
    ctx,
    r"""error RetryBodyError = Temporary(attempt: Int)
var attempts = 0
proc attempt(value: Int) [error] -> Result[Int, RetryBodyError] {
  attempts += 1
  if attempts < 2 {
    return Err(RetryBodyError.Temporary(attempt: attempts))
  }
  return Ok(value)
}
proc recover(row) [error, time] {
  let outcome = try {
    retry [0ms] on (RetryBodyError.Temporary) {
      attempt(row.value)?
    }?
  }
  {outcome: outcome, token: row.token}
}
let number = recover({value: 7, token: 42})?
let word = recover({value: 8, token: "kept"})?
assert number.outcome == Ok(7)
assert number.token == 42
assert word.outcome == Ok(8)
assert word.token == "kept"
print $attempts
""",
    status: 0,
    stdout: ["3\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_retry_delay_requires_time_effect { |ctx|
  test.expect(
    ctx,
    r"""error RetryBodyError = Temporary(attempt: Int)
type RetryRow = {value: Int, token: Int}
type RetryOutcome = {outcome: Result[Int, RetryBodyError], token: Int}
var attempts = 0
proc attempt(value: Int) [error] -> Result[Int, RetryBodyError] {
  attempts += 1
  if attempts < 2 {
    return Err(RetryBodyError.Temporary(attempt: attempts))
  }
  return Ok(value)
}
proc recover(row: RetryRow) [error] -> Result[RetryOutcome] {
  let outcome = try {
    retry [0ms] on (RetryBodyError.Temporary) {
      attempt(row.value)?
    }?
  }
  {outcome: outcome, token: row.token}
}
let number = recover({value: 7, token: 42})?
""",
    status: 2,
    stderr: ["[check.effect-violation]", "`retry` with delays requires the `time` effect"],
  )?
}

test test_full_inference_body_resource_tempdir_and_cleanup { |ctx|
  let output = test.expect(
    ctx,
    r"""proc materialize(row) [fs, error] {
  tempdir directory {
    let file = fp"{directory}/payload"
    file.write(row.text)?
    let text = file.read_text()?
    {length: text.byte_len(), token: row.token, directory: directory}
  }
}
let number = materialize({text: "alpha", token: 17})?
let word = materialize({text: "xy", token: "kept"})?
assert number.length == 5
assert number.token == 17
assert word.length == 2
assert word.token == "kept"
assert ! number.directory.exists()?
assert ! word.directory.exists()?
print $number.length
print $word.length
""",
    status: 0,
    stdout: ["5\n2\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_yield_delegation_closes_nested_streams { |ctx|
  let output = test.expect(
    ctx,
    r"""stream child(value, count) {
  defer { print "child closed" }
  for _ in range(count) {
    yield value
  }
}
stream parent(value, count) {
  defer { print "parent closed" }
  yield @child(value, count)
}
let producer = parent("row", 2)
let numbers = parent(7, 1)
print "created"
for value in producer {
  print $value
  break
}
for value in numbers {
  print $value
  break
}
print "done"
""",
    status: 0,
    stdout: ["created\nrow\nchild closed\nparent closed\n7\nchild closed\nparent closed\ndone\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_nested_stream_failure_runs_each_defer { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fail_stream() [] -> Result[Unit, Str] {
  return Err("stream failed")
}
stream child(value, fail_after) [io, error] {
  defer { print "child closed" }
  yield value
  if fail_after {
    fail_stream()?
  }
}
stream parent(value, fail_after) [io, error] {
  defer { print "parent closed" }
  yield @child(value, fail_after)
}
let outcome = try {
  for value in parent("row", true) {
    print $value
  }
}
assert outcome is Err(_)
print "failure captured"
""",
    status: 0,
    stdout: ["row\nchild closed\nparent closed\nfailure captured\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_ground_nested_stream_failure_runs_each_defer { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fail_stream() [] -> Result[Unit, Str] {
  return Err("stream failed")
}
stream child(value: Str, fail_after: Bool) [io, error] -> Stream[Str] {
  defer { print "child closed" }
  yield value
  if fail_after {
    fail_stream()?
  }
}
stream parent(value: Str, fail_after: Bool) [io, error] -> Stream[Str] {
  defer { print "parent closed" }
  yield @child(value, fail_after)
}
let outcome = try {
  for value in parent("row", true) {
    print $value
  }
}
assert outcome is Err(_)
print "failure captured"
""",
    status: 0,
    stdout: ["row\nchild closed\nparent closed\nfailure captured\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_body_rejects_non_indexable_instance { |ctx|
  let output = test.run_script(
    ctx,
    r"""pure first(values) { values[0] }
let invalid = first(42)
""",
  )?
  assert ! output.success, output.stdout
  assert "[check.index-type]" in output.stderr, output.stderr
}

test test_full_inference_body_rejects_incompatible_generic_branch { |ctx|
  let output = test.run_script(
    ctx,
    r"""pure identity(value) { value }
pure choose(flag: Bool, value: Int, token) -> Int {
  let preserved = identity(token)
  if flag { value } else { "different" }
}
let invalid = choose(true, 42, "tag")
""",
  )?
  assert ! output.success, output.stdout
  assert "[check.type-mismatch]" in output.stderr, output.stderr
}

test test_full_inference_index_receiver_domains_retain_literal_modes { |ctx|
  let output = test.expect(
    ctx,
    r"""pure select(values, key) { values[key] }
pure last(values) { values[-1] }
pure zeroth(values) { values[-0] }
let keyed: Map[Int, Str] = {[0]: "zero", [1]: "one", [-1]: "negative"}
assert select([3, 4], 1) == 4
assert select(keyed, 1) == "one"
assert last([3, 4]) == 4
assert last(keyed) == "negative"
assert zeroth([3, 4]) == 3
assert zeroth(keyed) == "zero"
print "index modes"
""",
    status: 0,
    stdout: ["index modes\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_slice_receiver_domains_preserve_scalar_units { |ctx|
  let output = test.expect(
    ctx,
    r"""pure clip(values, start, end) { values[start..end] }
assert clip([1, 2, 3], 1, 3) == [2, 3]
assert clip("aé🦀", 1, 3) == "é🦀"
assert clip(b"abcd", -3, -1) == b"bc"
print "slice domains"
""",
    status: 0,
    stdout: ["slice domains\n"],
  )?
  assert output.stderr == "", output.stderr
}

test test_full_inference_collect_yields_a_generic_slice_or_operator_result { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure tails(items) {
  collect { for at in range(items.len()) { yield items[at..] } }
}
pure sums(left, right) {
  collect { for at in range(left.len()) { yield left[at] + right[at] } }
}
let lists = tails([1, 2, 3])
let texts = tails(b"abc")
let integers = sums([1, 2], [3, 4])
let floats = sums([1.5], [2.5])
let second_sum = integers[1]
let first_float = floats[0]
print $lists.len()
print $texts.len()
print $second_sum
print $first_float
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n3\n6\n4\n"
}

test test_full_inference_pattern_condition_binds_an_optional_generic_subject { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure present_or(value, fallback) {
  if let present = value { present } else { fallback }
}
pure current_or(reader, fallback) {
  if let current = reader.current { current } else { fallback }
}
let missing: Int? = null
let known: Int? = 3
let name: Str? = "ada"
let integers = [present_or(missing, 5), present_or(known, 5)]
let text = present_or(name, "none")
let from_field = current_or({current: name}, "none")
let first = integers[0]
let second = integers[1]
print $first
print $second
print $text
print $from_field
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "5\n3\nada\nada\n"
}

test test_full_inference_pattern_condition_keeps_the_payload_and_fallback_one_type { |ctx|
  test.expect(
    ctx,
    r"""pure present_or(value, fallback) {
  if let present = value { present } else { fallback }
}
let name: Str? = "ada"
let rejected = present_or(name, 1)
""",
    status: 2,
    stderr: ["[check."],
  )?
}

test test_full_inference_pattern_capture_in_an_initializer_is_a_generic_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure ident(value) { value }
pure labelled(selected: Bytes) -> Str {
  let text = if let Ok(value) = selected.utf8() { ident(value) } else { "none" }
  text
}
let good = labelled(b"abc")
let bad = labelled(b"\xff")
print $good
print $bad
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "abc\nnone\n"
}

test test_full_inference_enum_annotated_local_reads_a_generic_row_field { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""enum Platform { Linux, Mac }
pure is_mac(value) {
  let platform: Platform = value.platform
  platform == Mac
}
let on_mac = is_mac({platform: Mac})
let on_linux = is_mac({platform: Linux})
print $on_mac
print $on_linux
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\nfalse\n"
}

test test_full_inference_null_test_narrows_an_optional_read_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure clip(name: Str, cut: Int?, marker) {
  if cut != null { name.byte_slice(0, length: cut) } else { name }
}
pure width(cut: Int?, marker) {
  if cut == null { 0 } else { cut + 1 }
}
let clipped = clip("abcdef", 2, "m")
let whole = clip("abcdef", null, 7)
let some = width(4, "m")
let none = width(null, "m")
print $clipped
print $whole
print $some
print $none
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "ab\nabcdef\n5\n0\n"
}

test test_full_inference_null_test_guards_the_right_operand_of_or_and_and { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure small_or_absent(count) { count == null or count > 1 }
pure present_and_big(count) { count != null and count > 1 }
print $small_or_absent(5)
print $small_or_absent(null)
print $present_and_big(5)
print $present_and_big(null)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\ntrue\ntrue\nfalse\n"
}

test test_full_inference_record_bound_element_returns_into_an_annotated_optional { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Ch = {name: Str, code: Int}
type Table = {chars: List[Ch]}
pure char_named(table, name: Str) -> Ch? { for char in table.chars { return char when char.name == name } null }
let t: Table = {chars: [{name: "a", code: 1}, {name: "b", code: 2}]}
let found = char_named(t, "b")
let missing = char_named(t, "z")
let a = if found == null { -1 } else { found.code }
let b = if missing == null { -1 } else { missing.code }
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2\n-1\n"
}

test test_full_inference_record_field_extends_with_a_literal_element { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Header = {name: Str, value: Str}
type Options = {quiet: Bool, headers: List[Header]}
pure with_header(options, name: Str) -> Options { {...options, headers: options.headers.extend([{name: name, value: ""}])} }
pure with_word(words, word: Str) { words.extend([word]) }
let options = with_header(with_header(Options(quiet: true, headers: []), "a"), "b")
for header in options.headers { print $header.name }
for word in with_word(["x"], "y") { print $word }
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "a\nb\nx\ny\n"
}

test test_full_inference_record_fields_each_flow_into_a_dynamic_parameter { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Clock = {epoch: Int, text: Str}
type Member = {key: Str, value: Any}
pure m(key: Str, value: Any) -> Member { {key: key, value: value} }
pure time_members(now) -> List[Member] { [m("time_t", now.epoch), m("asctime", now.text)] }
let clock: Clock = {epoch: 7, text: "Thu"}
for member in time_members(clock) { print $member.key }
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "time_t\nasctime\n"
}

test test_full_inference_guard_binds_a_pending_result_method { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc action(values) -> Bytes {
  guard let value = values.get("ACTION") else { return b"none" }
  value
}
proc has_path(values) -> Bool {
  guard let _ = values.get("DEVPATH") else { return false }
  true
}
let present: Map[Str, Bytes] = {ACTION: b"add", DEVPATH: b"/devices/x"}
let absent: Map[Str, Bytes] = {}
print (action(present).utf8() ?? "-")
print (action(absent).utf8() ?? "-")
print $has_path(present)
print $has_path(absent)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "add\nnone\ntrue\nfalse\n"
}

test test_full_inference_emptiness_family_is_a_generic_condition { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure label(items) { if items.is_empty() { "none" } else { "some" } }
pure first_or(opts, fallback) { if opts.delimiter.is_empty() { fallback } else { opts.delimiter[-1] } }
let empty: List[Int] = []
let none = label(empty)
let one = label([1])
let last = first_or({delimiter: ["a", "b"]}, "z")
let empty_names: List[Str] = []
let fallback = first_or({delimiter: empty_names}, "z")
print $none
print $one
print $last
print $fallback
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "none\nsome\nb\nz\n"
}

test test_full_inference_emptiness_and_length_settle_from_the_container { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type State = {left: Int, inner: Any}
proc empty(starts) -> Bool { starts.is_empty() }
proc count(starts) -> Int { starts.len() }
let states: List[State] = [{left: 0, inner: 1}]
assert !empty(states)
assert count(states) == 1
let none: List[State] = []
assert empty(none)
assert count(none) == 0
print "states"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "states\n"
  let maps = test.run_xsh(
    ctx,
    r"""type State = {left: Int, inner: Map[Any]}
proc empty(starts) -> Bool { starts.is_empty() }
proc count(starts) -> Int { starts.len() }
proc table_empty(table: Map[Any]) -> Bool { empty(table) }
proc table_count(table: Map[Any]) -> Int { count(table) }
let states: List[State] = [{left: 0, inner: {a: 1}}]
assert !empty(states)
assert count(states) == 1
assert !table_empty({a: 1})
assert table_count({a: 1}) == 1
print "maps"
""",
  )?
  assert maps.success, maps.stderr
  assert maps.stdout == "maps\n"
}

test test_full_inference_optional_method_result_in_a_producer_checked_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc digits(raw) [error] -> Result[Int] {
  let total = raw.len()
  var out = []
  var at = 0

  while at < total {
    let next = raw.byte_at(at) ?? 0

    if next == 48 or (next >= 49 and next <= 55) {
      out += [next - 48]
    }

    at += 1
  }

  Ok(bytes.from_ints(out)?.len())
}
proc main() [error, io] {
  let counted = digits(b"0a7")?
  print $counted
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2\n"
}

test test_generic_proc_propagates_callbacks_in_its_declared_error_domain { |ctx|
  let output = test.expect(
    ctx,
    r"""proc fail() -> Result[Unit, Str] { Err("bad") }
proc wrap(cb) -> Result[Int] { cb(); 1 }
proc keep(cb) -> Result[Int, Str] { cb(); 1 }
match wrap(fail) {
  Err(e) => print $e.message
  Ok(_) => {}
}
match keep(fail) {
  Err(e) => print $e
  Ok(_) => {}
}
""",
    status: 0,
  )?
  assert output.stdout == "bad\nbad\n"
}

test test_named_generic_list_arguments_use_the_contextual_type { |ctx|
  test.expect(
    ctx,
    r"""pure keep(value) { value }
let empty: List[Int] = keep(value: [])
let nullable: List[Str?] = keep(value: [null])
assert empty.len() == 0
assert nullable[0] == null
""",
    status: 0,
  )?
}

test test_generic_call_uses_the_contextual_empty_map_type { |ctx|
  test.expect(
    ctx,
    r"""pure keep(value) { value }
let checked: Map[Str, Int] = keep(map.empty())
assert checked.len() == 0
""",
    status: 0,
  )?
}

test test_full_inference_guard_let_over_an_unresolved_subject_binds_the_present_value { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Options = {archive: Str?}
pure label(opts) {
  guard let name = opts.archive else { return "none" }
  name
}
let present: Options = {archive: "a.tar"}
let absent: Options = {archive: null}
let a = label(present)
let b = label(absent)
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "a.tar\nnone\n"
}

test test_full_inference_module_overload_with_one_arity_binds_an_unresolved_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc probed(pid) [process, error] -> Int {
  if let Ok(threads) = process.threads(pid) {
    return 1
  }
  1
}
proc main() [process, error] {
  let seen = probed(1)
  print $seen
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n"
}

test test_full_inference_module_overload_still_rejects_an_argument_of_no_overload { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc visible(pid) [process, error] -> Bool {
  if let Ok(threads) = process.threads(pid) {
    return true
  }
  false
}
proc main() [process, error] {
  print $visible("x")
}
""",
  )?
  assert output.success == false
  assert "err[check." in output.stderr, output.stderr
}

test test_full_inference_single_receiver_method_is_a_retained_requirement { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure has_special(mode) { mode.bit_and(0o4000) != 0 }
pure ratio(count, span) { count.float() / span.float() }
pure widened(mode, extra) { mode.bit_or(extra).bit_and(0o7777) }
let a = has_special(0o4755)
let b = has_special(0o755)
let c = ratio(1, 4)
let d = widened(0o700, 0o55)
print $a
print $b
print $c
print $d
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\nfalse\n0.25\n493\n"
}

test test_full_inference_single_receiver_method_rejects_another_receiver { |ctx|
  let cases = [
    {name: "text receiver", source: "pure has_special(mode) { mode.bit_and(0o4000) != 0 }\nlet value = has_special(\"x\")\n"},
    {name: "list receiver", source: "pure ratio(count) { count.float() }\nlet value = ratio([1])\n"},
  ]
  for {name, source} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert "err[check." in output.stderr, f"{name}: {output.stderr}"
  }
}

test test_full_inference_local_stays_narrowed_after_an_early_exit { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Row = {n: Int?}
pure after_return(row) {
  let at = row.n
  return -1 when at == null
  at
}
pure after_block(row) {
  let at = row.n
  if at == null { return -1 }
  at + 1
}
pure after_guard(row) {
  let at = row.n
  guard at != null else { return -1 }
  at * 2
}
pure after_found(text) {
  let at = text.find("=")
  return -1 when at == null
  at
}
let present: Row = {n: 4}
let absent: Row = {n: null}
let a = after_return(present)
let b = after_return(absent)
let c = after_block(present)
let d = after_block(absent)
let e = after_found("ab=c")
let f = after_found("abc")
let g = after_guard(present)
let h = after_guard(absent)
print $a
print $b
print $c
print $d
print $e
print $f
print $g
print $h
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "4\n-1\n5\n-1\n2\n-1\n8\n-1\n"
}

test test_full_inference_fallback_after_an_early_exit_reads_the_narrowed_value { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Row = {n: Int?}
pure width(row) -> Int? {
  let at = row.n
  return null when at == null
  at ?? 0
}
let present: Row = {n: 4}
let absent: Row = {n: null}
let a = width(present) ?? -1
let b = width(absent) ?? -1
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "4\n-1\n"
}

test test_full_inference_value_pipeline_placeholder_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure add(left, right) { left + right }
pure scaled(value, factor) { value |> add(_, factor) |> add(_, 10) }
pure measured(items) { items |> count_of(_) }
pure count_of(values) { values.len() }
let a = scaled(1, 2)
let b = scaled(5, 5)
let c = measured([1, 2, 3])
print $a
print $b
print $c
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "13\n20\n3\n"
}

test test_full_inference_spawn_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc launch(marker) [process, io, error] {
  let child = spawn run echo spawned ?
  let _ = wait child ?
  print $marker
}
proc launch_plan(marker) [process, io, error] {
  let plan = process.command_argv("echo", ["echo", "planned"], p".", {})
  let child = spawn plan?
  let _ = wait child ?
  print $marker
}
proc main() [process, io, error] {
  launch("one")?
  launch_plan("two")?
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "spawned\none\nplanned\ntwo\n"
}

test test_full_inference_type_namespaced_call_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure to_path(value, marker) { Path.parse_bytes(value) }
pure joined(prefix, child) { Path.parse_bytes(bytes.concat([prefix, child])) }
let a = to_path(b"/etc/hosts", 1)?
let b = joined(b"/usr/", b"bin")?
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "/etc/hosts\n/usr/bin\n"
}

test test_full_inference_stream_collect_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc entry_count(root, marker) [fs, error] {
  let listing = fs.children(root)?
  let entries = listing.collect()
  entries.len()
}
proc main() [fs, io, error] {
  let counted = entry_count(p".", 1)?
  let plausible = counted >= 0
  print $plausible
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\n"
}

test test_full_inference_collect_uses_the_stream_collector { |ctx|
  let output = test.run_xsh(ctx, r"""error OnlyRows = Missing
stream numbers() [] -> Stream[Int] { yield 11; yield 17 }
stream read_numbers() [error] -> Stream[Int] { yield 11; yield "bad row".parse_int()? }
proc typed_count(rows: Stream[Int]) -> Result[Int, Error] { Ok(rows.collect().len()) }
proc inferred_count(rows) -> Result[Int, Error] { Ok(rows.collect().len()) }
proc narrow_list(items) -> Result[Int, OnlyRows] { Ok(items.collect().len()) }
print (typed_count(numbers())?)
print (inferred_count(numbers())?)
print (narrow_list([6, 8, 9]) ?? 0)
match inferred_count(read_numbers()) {
  Ok(_) => print "unexpected success"
  Err(_) => print "row error"
}
""")?
  assert output.success, output.stderr
  assert output.stdout == "2\n2\n3\nrow error\n", output.stdout
}

test test_full_inference_collect_checks_the_stream_result_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "collect-result-boundary")?
  let script = fp"{root}/collect.xsh"
  script.write(r"""error OnlyRows = Missing
stream read_numbers() [error] -> Stream[Int] { yield 11; yield "bad row".parse_int()? }
proc inferred_count(rows) -> Result[Int, OnlyRows] { Ok(rows.collect().len()) }
let _ = inferred_count(read_numbers())
""")
  let checked = run.capture --text "xsht" check $script
  assert ! checked.status.exited_with(0), checked.stdout
  assert "err[check." in checked.stderr, checked.stderr
}

test test_full_inference_fallback_handler_block_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc quiet_names(root, marker) [fs, error] {
  let names = fs.xattr_list(root) ?? { |failure| [] }
  let _ = marker
  names.len()
}
proc strict_names(root, marker) [fs, error] {
  let names = fs.xattr_list(root) ?? { |failure|
    if failure.errno == 2 { [] } else { return Err(failure) }
  }
  let _ = marker
  names.len()
}
proc main() [fs, io, error] {
  let missing = p"/nonexistent-xsh-fallback-handler"
  let a = quiet_names(missing, 1)?
  let b = strict_names(missing, 1)?
  print $a
  print $b
  match strict_names(p"/dev/null/below-a-file", 1) {
    Ok(_) => print "completed"
    Err(_) => print "returned the failure"
  }
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "0\n0\nreturned the failure\n"
}

test test_full_inference_inferred_variant_with_payload_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""enum Mode { Once(Int), Pair(Str, Int), Never }
type Plan = {mode: Mode, tag: Str}
pure delayed(tag, delay) {
  let mode: Mode = .Once(delay * 1000)
  let plan: Plan = {mode: mode, tag: tag}
  plan
}
pure fixed(tag) {
  let plan: Plan = {mode: .Pair("fixed", 7), tag: tag}
  plan
}
pure describe(plan: Plan) -> Str {
  match plan.mode {
    Once(after) => f"once {after}"
    Pair(label, count) => f"pair {label} {count}"
    Never => "never"
  }
}
print $describe(delayed("a", 2))
print $describe(fixed("b"))
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "once 2000\npair fixed 7\n"
}

test test_full_inference_regex_literal_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure keep(value, marker: Int) -> Int { marker }
let literal = keep(rx"[0-9]+", 1)
let stored = rx"[a-z]+"
let named = keep(stored, 2)
print $literal
print $named
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n2\n"
}

test test_full_inference_byte_access_is_a_generic_method_over_text_and_bytes { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure byte_or_none(source, at) { source.byte_at(at) ?? -1 }
pure relay(source) { byte_or_none(source, 1) }
let text = byte_or_none("abc", 1)
let data = byte_or_none(b"abc", 2)
let past = byte_or_none("abc", 9)
let relayed_text = relay("xyz")
let relayed_data = relay(b"xyz")
print $text
print $data
print $past
print $relayed_text
print $relayed_data
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "98\n99\n-1\n121\n121\n"
}

test test_full_inference_replace_is_a_generic_method_over_text_and_regex { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure swap(subject, pattern, replacement) { subject.replace(pattern, with: replacement) }
pure dashes(subject) { swap(subject, subject, "+") }
let text = swap("a-b-c", "-", "+")
let pattern_result = swap(rx"[-]", "a-b-c", "+")
let relayed = dashes("same")
print $text
print $pattern_result
print $relayed
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "a+b+c\na+b+c\n+\n"
}

test test_full_inference_result_follows_the_selected_overload_member { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure blank(subject) { subject.trim().is_empty() }
pure position(subject, needle) { subject.find(needle) ?? -1 }
pure entry(table, key) { table.get(key) ?? "none" }
pure names(table) { table.keys().len() }
pure grown(items, extra) { items.push(extra).len() }
let a = blank("   ")
let b = blank(b" x ")
let c = position("hello", "ll")
let strings: Map[Str, Str] = {x: "1"}
let counts: Map[Str, Int] = {x: 1, y: 2}
let f = entry(strings, "x")
let g = entry(strings, "y")
let h = names(counts)
let i = grown([1, 2], 3)
print $a
print $b
print $c
print $f
print $g
print $h
print $i
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\nfalse\n2\n1\nnone\n2\n3\n"
}

test test_full_inference_invalid_method_instance_does_not_reject_valid_instance { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure byte_or_none(source) { source.byte_at(0) ?? -1 }
let invalid = byte_or_none(1)
let valid: Int = byte_or_none("abc")
""",
  )?
  assert output.success == false
  assert ":2:15" in output.stderr, output.stderr
  assert ":3:18" not in output.stderr, output.stderr
}

test test_full_inference_invalid_operation_instance_does_not_reject_valid_instance { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure twice(value) { value + value }
let invalid = twice(true)
let valid: Int = twice(2)
""",
  )?
  assert output.success == false
  assert ":2:15" in output.stderr, output.stderr
  assert ":3:18" not in output.stderr, output.stderr
}

test test_full_inference_overloaded_method_without_a_unique_signature_is_rejected { |ctx|
  let cases = [
    {name: "receiver without the method", source: "pure byte_or_none(source, at) { source.byte_at(at) ?? -1 }\nlet value = byte_or_none([1, 2], 0)\n"},
    {name: "argument of the wrong type", source: "pure byte_or_none(source, at) { source.byte_at(at) ?? -1 }\nlet value = byte_or_none(\"abc\", \"x\")\n"},
    {name: "dynamic record receiver", source: "pure entry(table, key) { table.get(key) ?? \"none\" }\nlet value = entry({x: \"1\"}, \"x\")\n"},
    {name: "member result outside the body contract", source: "pure position(subject, needle) { subject.find(needle) ?? -1 }\nlet value = position(rx\"a\", \"b\")\n"},
    {name: "replacement pattern of the other receiver", source: "pure swap(subject, pattern) { subject.replace(pattern, with: \"+\") }\nlet value = swap(\"abc\", rx\"b\")\n"},
  ]
  for {name, source} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert "err[check." in output.stderr, f"{name}: {output.stderr}"
  }
}

test test_full_inference_which_is_a_generic_module_function_over_text_and_path { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc located(command) [process] {
  match process.which(command) {
    Ok(_) => true
    Err(_) => false
  }
}
proc relay(command) [process] { located(command) }
let text = located("sh")?
let by_path = located(p"/bin/sh")?
let missing = located("no-such-command-xsh")?
let relayed_text = relay("sh")?
let relayed_path = relay(p"/bin/sh")?
print $text
print $by_path
print $missing
print $relayed_text
print $relayed_path
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\ntrue\nfalse\ntrue\ntrue\n"
}

test test_full_inference_module_function_call_is_chosen_by_its_resolved_arguments { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc adapter(descriptor, mode) [process] {
  let table = linux.nvme_admin_command(descriptor, 20, 0, nsid: 4294967295, cdw10: mode)
  match table {
    Ok(_) => true
    Err(_) => false
  }
}
proc never(descriptor: Int, mode: Int) [process] {
  if descriptor < 0 { return adapter(descriptor, mode) }
  false
}
let result = never(3, 1)?
print $result
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "false\n"
}

test test_full_inference_module_function_overload_is_resolved_by_a_later_use_in_its_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc late(command) [process] {
  match process.which(command) {
    Ok(_) => command.upper()
    Err(_) => "none"
  }
}
let found = late("sh")?
let missing = late("no-such-command-xsh")?
print $found
print $missing
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "SH\nnone\n"
}

test test_full_inference_module_function_overload_over_environment_maps { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc relaunch(words: List[Str], environment) [process, error] {
  let plan = process.command_argv(words[0], words)
  if let variables = environment { unix.exec_env(plan, variables) } else { unix.exec(plan) }
}
proc relaunch_blocking(words: List[Str], environment, blocked) [process] {
  let plan = process.command_argv(words[0], words)
  unix.exec_env(plan, environment, block_signals: blocked)
}
proc go(flag: Bool) [process, error] {
  let strings: Map[Str, Str] = {A: "1"}
  let raw: Map[Str, Bytes] = {B: b"2"}
  if flag {
    relaunch(["true"], strings)
    relaunch(["true"], raw)
    relaunch_blocking(["true"], strings, ["HUP"])
    relaunch_blocking(["true"], raw, ["HUP"])
  }
}
go(false)
print "not replaced"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "not replaced\n"
}

test test_full_inference_overloaded_module_function_without_a_unique_member_is_rejected { |ctx|
  let which_candidates = ["candidates", "name: Str", "name: Path"]
  let environment_candidates = ["candidates", "environment: Map[Str]", "environment: Map[Bytes]"]
  let cases = [
    {name: "argument of no member", source: "proc located(command) [process] { process.which(command) }\nlet value = located(7)\n", expect: which_candidates},
    {name: "list argument", source: "proc located(command) [process] { process.which(command) }\nlet value = located([\"sh\"])\n", expect: which_candidates},
    {name: "definition no member accepts", source: "proc relaunch(environment) [process] { unix.exec_env(1, environment) }\n", expect: ["no standard API overload matches"]},
    {name: "parameter every member types alike", source: "proc relaunch(environment, blocked) [process] { unix.exec_env(process.command_argv(\"true\", [\"true\"]), environment, block_signals: blocked) }\nlet strings: Map[Str, Str] = {A: \"1\"}\nlet value = relaunch(strings, 7)\n", expect: ["List[Str]"]},
    {name: "dynamic argument", source: "proc located(command) [process] { process.which(command) }\nlet raw: Any = \"sh\"\nlet value = located(raw)\n", expect: which_candidates},
    {name: "record argument", source: "proc relaunch(environment) [process] { unix.exec_env(process.command_argv(\"true\", [\"true\"]), environment) }\nlet value = relaunch({A: 1})\n", expect: environment_candidates},
    {name: "map of another value type", source: "proc relaunch(environment) [process] { unix.exec_env(process.command_argv(\"true\", [\"true\"]), environment) }\nlet wrong: Map[Str, Int] = {A: 1}\nlet value = relaunch(wrong)\n", expect: environment_candidates},
  ]
  for {name, source, expect} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert "err[check." in output.stderr, f"{name}: {output.stderr}"
    for fragment in expect {
      assert fragment in output.stderr, f"{name}: {fragment}: {output.stderr}"
    }
  }
}

test test_full_inference_slice_of_a_typed_value_is_a_generic_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure width(input, marker) { input.len() }
pure head(value: Bytes, start: Int) -> Int { width(value[..start], 1) }
pure words(items: List[Str], count: Int) -> Int { width(items[..count], "m") }
let bytes_width = head(b"abcdef", 3)
let list_width = words(["a", "b", "c"], 2)
print $bytes_width
print $list_width
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n2\n"
}

test test_full_inference_comparison_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Spec = {conv: Str}
pure show(flag, tag: Int) -> Int { tag }
pure upper_case(spec: Spec) -> Int { show(spec.conv == "X", 1) }
pure bigger(left: Int, right: Int) -> Int { show(left > right and right != 0, 2) }
pure listed(items: List[Int], wanted: Int) -> Int { show(wanted in items, 3) }
let a = upper_case({conv: "X"})
let b = bigger(4, 2)
let c = listed([1, 2], 2)
print $a
print $b
print $c
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n2\n3\n"
}

test test_full_inference_comprehension_variable_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure scale(marker, value: Int) -> Int { value * 2 }
pure doubled(words: List[Int], tag: Str) -> List[Int] { [scale(tag, word) for word in words] }
pure positive(words: List[Int], tag: Str) -> List[Int] { [scale(tag, word) for word in words if word > 0] }
pure named(words: List[Int], tag: Str) -> Map[Int, Int] { {word: scale(tag, word) for word in words} }
let a = doubled([1, 2], "t")
let b = positive([-1, 3], "t")
let c = named([4], "t")
let first = a[1]
let only = b[0]
let mapped = c[4]
print $first
print $only
print $mapped
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "4\n6\n8\n"
}

test test_full_inference_ordered_generic_index_reads_in_a_condition { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure compare(left, right: List[Int]) -> Int {
  return -1 when left[0] < right[0]
  var at = left.len() - 1
  while at >= 0 {
    if left[at] > right[at] { return 1 }
    at -= 1
  }
  0
}
let smaller = compare([1, 2], [2, 2])
let larger = compare([3, 5], [3, 4])
let equal = compare([1, 2], [1, 2])
print $smaller
print $larger
print $equal
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "-1\n1\n0\n"
}

test test_full_inference_result_context_is_lowered_in_a_generic_body { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure parse_labeled(label, raw: Str) -> Result[Int] {
  raw.parse_int().context("usage", f"unsupported {label} '{raw}'")
}
let good = parse_labeled("count", "5")?
print $good
let bad = parse_labeled("count", "five")
match bad {
  Ok(_) => print "unexpected"
  Err(failure) => print $failure.message
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout.starts_with("5\n")
  assert "unsupported count 'five'" in output.stdout
}

test test_full_inference_command_argv_words_stay_generic_in_a_literal_list { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc echo_word(word) [process, error] -> Result[Int] {
  let status = process.run(process.command_argv("echo", ["echo", "word:", word], p".", {}))?
  status.shell_code()
}
proc main() [process, error, io] {
  let _ = echo_word("text")?
  let _ = echo_word(p"/tmp")?
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "word: text\nword: /tmp\n"
}

test test_full_inference_command_argv_word_rejects_a_caller_that_is_not_a_process_word { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc echo_word(word) [process, error] -> Result[Int] {
  let status = process.run(process.command_argv("echo", ["echo", word], p".", {}))?
  status.shell_code()
}
proc main() [process, error, io] {
  let _ = echo_word(5)?
}
""",
  )?
  assert output.success == false
  assert "Int cannot be used here" in output.stderr
  assert "command word, which must be Str or Path" in output.stderr
}

test test_full_inference_guard_only_scheme_is_called_from_a_ground_caller { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc comma_at(text, line: Int) -> Result[Int] {
  let at = text.find(",")
  return Err(error.failure(f"no comma in '{text}' on line {line}")) when at == null
  Ok(at ?? 0)
}
proc main() [error, io] {
  let found = comma_at("a,b", 1)?
  print $found
  let missing = comma_at("ab", 2)
  match missing {
    Ok(_) => print "unexpected"
    Err(failure) => print $failure.message
  }
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\nno comma in 'ab' on line 2\n"
}

test test_full_inference_erased_record_return_accepts_a_generic_record { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure address_of(socket) -> Record {
  {family: "unix", address: socket}
}
proc main() [io, error] {
  let row = address_of("/run/sock")
  let text = json.encode(row)?
  print $text
}
""",
  )?
  assert output.success, output.stderr
  assert "unix" in output.stdout
  assert "/run/sock" in output.stdout
}

test test_nested_generic_parent_preserves_path_and_relpath { |ctx|
  let declaration = r"""pure parent(value) { value.parent() }
pure nested(value) { parent(parent(value)) }
"""
  test.expect(ctx, declaration, status: 0)?
  test.expect(ctx, declaration + r"""let relative: RelPath = p"one/two/three"
let resolved: RelPath = nested(relative)
assert resolved == p"one"
assert nested(p"/one/two/three") == p"/one"
""", status: 0)?
}

test test_inferred_guard_can_read_an_optional_uint_as_int { |ctx|
  test.expect(ctx, r"""type Row = {count: UInt?}
pure read(row) {
  if row.count != null {
    let count: Int = row.count
    count
  } else { 0 }
}
let found: Row = {count: 1}
let absent: Row = {count: null}
assert read(found) == 1
assert read(absent) == 0
""", status: 0)?
}

test test_inferred_value_stored_in_optional_uint_keeps_the_range_check { |ctx|
  let declaration = r"""pure hold(value) {
  let stored: UInt? = value
  stored
}
"""
  test.expect(ctx, declaration + r"""let unsigned: UInt = 4
assert hold(7) == 7
assert hold(unsigned) == 4
assert hold(null) == null
""", status: 0)?
  test.expect(ctx, declaration + "let _ = hold(-1)\n", status: 3, stderr: ["value violates UInt constraint in UInt?"])?
}

test test_generic_pure_result_wraps_the_success_value_after_an_early_error { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure choose(flag: Bool, value) { return Err("bad") when flag; value }
pure choose_block(flag: Bool, value) { if flag { return Err("bad") }; value }
assert choose(false, 3) is Ok(3)
assert choose(true, 3) is Err("bad")
assert choose_block(false, "yes") is Ok("yes")
assert choose_block(true, "yes") is Err("bad")
""",
  )?
  assert output.success, output.stderr
}

test test_generic_record_constructor_accepts_an_optional_list_default { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Boxed[T] = {value: T, items: List[T]? = []}
pure boxed(value) { Boxed(value:) }
let numbers = boxed(7)
let words = boxed("word")
assert numbers.value == 7
assert words.value == "word"
assert numbers.items == []
assert words.items == []
""",
  )?
  assert output.success, output.stderr
}

test test_full_inference_null_fallback_over_a_generic_element_is_checked_at_the_call { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Capture = {start: Int, end: Int}
pure start_at(captures, index: Int) -> Int {
  if let capture = captures.get(index) ?? null {
    return capture.start
  }
  -1
}
let sparse: List[Capture?] = [{start: 4, end: 6}, null]
print $start_at(sparse, 0)
print $start_at(sparse, 1)
print $start_at(sparse, 5)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "4\n-1\n-1\n"
}

test test_full_inference_match_payload_binding_feeds_a_generic_call { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""enum Alias { AliasNone, AliasRename(Str), AliasLink(Str) }
pure label(text: Str, extra) -> Str { f"{text}:{extra}" }
pure resolve(alias: Alias, extra) -> Str {
  match alias {
    AliasNone => "none"
    AliasRename(name) => label(name, extra)
    AliasLink(target) => label(target, extra)
  }
}
print $resolve(AliasNone, 1)
print $resolve(AliasRename("a"), 2)
print $resolve(AliasLink("b"), "x")
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "none\na:2\nb:x\n"
}

test test_full_inference_constant_inside_a_receiver_list_stays_generic { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""const HEADERS = ["name", "size"]
pure table(rows: List[List[Str]], title) -> Int {
  let lines = [HEADERS].extend(rows)
  lines.len() + f"{title}".byte_len()
}
print $table([["a", "1"]], "t")
print $table([], 7)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n2\n"
}

test test_full_inference_generic_body_reads_a_literal_record_capture { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""let marker = {value: 1, nested: {items: [2, 3], name: "kept"}}
pure read(row) -> Int { let ignored = row.anchor; marker.value.bit_or(0) }
print $read({anchor: 1})
print $read({anchor: "x"})
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n1\n"
}

test test_full_inference_generic_capture_rejections_point_at_the_use { |ctx|
  let cases = [
    {name: "mutable capture", source: "var marker = {value: 1}\npure read(row) -> Int { let ignored = row.anchor; marker.value.bit_or(0) }\nprint $read({anchor: 1})\n", message: "generic body captures resource state", at: ":2:51"},
    {name: "computed record capture", source: "type Marker = {value: Int}\npure make() -> Marker { {value: 1} }\nlet marker = make()\npure read(row) -> Int { let ignored = row.anchor; marker.value.bit_or(0) }\nprint $read({anchor: 1})\n", message: "generic record capture has a nonliteral payload", at: ":4:51"},
  ]
  for {name, source, message, at} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert message in output.stderr, f"{name}: {output.stderr}"
    assert at in output.stderr, f"{name}: {output.stderr}"
  }
}

test test_full_inference_generic_namespace_capture_points_at_the_use { |ctx|
  let root = test.temp_dir(ctx, name: "generic-namespace-capture")?
  fp"{root}/api.xsh".write(r"""##! A fixture module.
## A marker value.
export const marker = 1
""")
  let output = test.expect(ctx, "use api\npure namespace_value(value) { let _ = api; value }\nprint $namespace_value(1)\n", status: 2, args: [], env: {XSH_MODULE_PATH: root})?
  assert "generic namespace capture escapes its callable projection" in output.stderr, output.stderr
  assert ":2:39" in output.stderr, output.stderr
}

test test_full_inference_row_override_rejections_name_the_cause_and_the_fix { |ctx|
  let cases = [
    {name: "named fields before an unknown spread", source: "pure a(r) { {n: 0, ...r} }\n", message: "cannot follow named fields", fix: "{...value, field: 1}", at: ":1:20"},
  ]
  for {name, source, message, fix, at} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert message in output.stderr, f"{name}: {output.stderr}"
    assert fix in output.stderr, f"{name}: {output.stderr}"
    assert at in output.stderr, f"{name}: {output.stderr}"
  }
}

test test_full_inference_row_override_after_the_spread_is_accepted { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure override(r) { {...r, n: 0} }
let a = override({n: 5, label: "kept"})
let b = override({label: "added"})
print $a.n
print $a.label
print $b.n
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "0\nkept\n0\n"
}

type ImportRoots = {first: Path, second: Path}

proc import_roots_fixture(ctx: TestContext, name: Str) [fs, process, error] -> Result[ImportRoots] {
  let first = test.temp_dir(ctx, name: f"{name}-first")?
  let second = test.temp_dir(ctx, name: f"{name}-second")?
  fp"{first}/alpha.xsh".write(r"""##! A generic list helper.
## Reads the first item of any list.
export pure first_of(items) {
  items[0]
}
""")
  fp"{second}/beta.xsh".write(r"""##! A generic selection helper.
## Chooses between two values of one type.
export pure pick(left, right, flag) {
  if flag { left } else { right }
}
""")
  Ok({first, second})
}

test test_full_inference_imported_generic_schemes_ignore_the_order_of_module_roots { |ctx|
  let roots = import_roots_fixture(ctx, "root-order")?
  let program = r"""use alpha
use beta
let number: Int = alpha.first_of([4, 5])
let word: Str = alpha.first_of(["w"])
let chosen: Str = beta.pick(alpha.first_of(["left"]), "right", false)
print $number
print $word
print $chosen
"""
  let forward = test.expect(ctx, program, status: 0, args: [], env: {XSH_MODULE_PATH: f"{roots.first}:{roots.second}"})?
  let backward = test.expect(ctx, program, status: 0, args: [], env: {XSH_MODULE_PATH: f"{roots.second}:{roots.first}"})?
  assert forward.stdout == "4\nw\nright\n", forward.stdout
  assert backward.stdout == forward.stdout, backward.stdout
}

test test_full_inference_named_and_imported_constants_match_inline_descriptors { |ctx|
  let root = test.temp_dir(ctx, name: "constant-descriptors")?
  fp"{root}/shapes.xsh".write(r"""##! Shared descriptors.
## A shared row.
export const SHARED = {label: "shared", weight: 3}
""")
  let reader = r"""pure label_of(row) {
  row.label
}
pure weight_of(row) {
  row.weight + 1
}
"""
  let inline = test.expect(ctx, reader + "let a = label_of({label: \"shared\", weight: 3})\nlet b = weight_of({label: \"shared\", weight: 3})\nprint $a\nprint $b\n", status: 0, args: [], env: {})?
  let named = test.expect(ctx, reader + "const LOCAL = {label: \"shared\", weight: 3}\nlet a = label_of(LOCAL)\nlet b = weight_of(LOCAL)\nprint $a\nprint $b\n", status: 0, args: [], env: {})?
  let imported = test.expect(ctx, "use shapes\n" + reader + "let a = label_of(shapes.SHARED)\nlet b = weight_of(shapes.SHARED)\nprint $a\nprint $b\n", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
  assert inline.stdout == "shared\n4\n", inline.stdout
  assert named.stdout == inline.stdout, named.stdout
  assert imported.stdout == inline.stdout, imported.stdout
}

test test_full_inference_extracting_a_helper_keeps_capture_and_cleanup_order { |ctx|
  let shared = "let marker = {tag: \"captured\"}\n"
  let direct = r"""proc work(value) [io, error] {
  defer { print "cleanup" }
  print $marker.tag
  value
}
"""
  let extracted = r"""proc announce(tag) [io, error] {
  print $tag
}
proc work(value) [io, error] {
  defer { print "cleanup" }
  announce(marker.tag)?
  value
}
"""
  let uses = "let a = work(1)?\nlet b = work(\"two\")?\nprint $a\nprint $b\n"
  let first = test.expect(ctx, shared + direct + uses, status: 0, args: [], env: {})?
  let second = test.expect(ctx, shared + extracted + uses, status: 0, args: [], env: {})?
  assert first.stdout == "captured\ncleanup\ncaptured\ncleanup\n1\ntwo\n", first.stdout
  assert second.stdout == first.stdout, second.stdout
}

test test_full_inference_slice_of_a_mutable_list_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc describe(host: Str, words) [io] {
  print $host
  print $words.len()
}
proc gather(args: List[Str]) [io, error] {
  var operands = []
  for word in args { operands += [word] }
  describe(operands[0], operands[1..])
}
proc main() [io, error] {
  gather(["a", "b", "c"])?
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "a\n2\n"
}

test test_full_inference_conditional_over_a_loop_variable_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc show(pid: Int, label) [io] {
  print $pid
  print $label
}
proc go(first: Int, flag: Bool) [io, error] {
  var targets = [first]
  if flag { targets = [first, 2] }
  for target in targets {
    show(if flag { target } else { 0 }, "new")?
  }
}
proc main() [io, error] {
  go(9, true)?
  go(9, false)?
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "9\nnew\n2\nnew\n0\nnew\n"
}

test test_full_inference_destructured_binding_is_a_generic_call_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Pair = {value: Float, tail: Str}
pure scale(x: Float, precision) -> Float { x }
pure go(p: Pair, precision) -> Float {
  let {value: whole, tail: rest, ..} = p
  let _ = rest
  scale(whole, precision)
}
let a = go({value: 2.5, tail: "t"}, 3)
let b = go({value: 4.0, tail: "u"}, "wide")
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2.5\n4\n"
}

test test_full_inference_environment_record_with_a_generic_field_reaches_the_child { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc launch(label) [process, error, io] {
  let environment = {LABEL: label, FIXED: "x"}
  let status = process.run(process.command_argv("sh", ["sh", "-c", "printf '%s-%s\n' \"$LABEL\" \"$FIXED\""], env: environment))?
  status.shell_code()
}
proc main() [process, error, io] {
  let a = launch("text")?
  let b = launch(Path("/tmp"))?
  print $a
  print $b
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "text-x\n/tmp-x\n0\n0\n"
}

test test_full_inference_record_override_of_known_fields_keeps_the_row_or_closes_the_view { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type State = {count: Int, label: Str}
pure bump(state) {
  {...state, count: state.count + 1}
}
pure closed(state) -> State {
  {...state, count: state.count + 1, label: state.label}
}
let a = bump({count: 1, label: "a", extra: true})
let b = closed({count: 5, label: "b"})
print $a.count
print $a.extra
print $b.count
print $b.label
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2\ntrue\n6\nb\n"
}

test test_full_inference_typed_locals_with_dynamic_fields_and_null_optionals_are_complete_storage { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Member = {name: Str, value: Any}
type Code = {code: Int}
type Slot = {label: Str, pending: Code?}
pure m(name: Str, value: Any) -> Member { {name: name, value: value} }
pure build(extra) {
  var block: List[Member] = [m("a", 1), m("b", "two")]
  block += [m("c", 3)]
  let slot: Slot = {label: "x", pending: null}
  let _ = extra
  f"{block.len()}{slot.label}"
}
let a = build(1)
let b = build("s")
print $a
print $b
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3x\n3x\n"
}

test test_full_inference_splice_of_an_unannotated_parameter_requires_a_list_at_the_call { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure extended(items, extra) {
  [@items, extra]
}
let numbers = extended([1, 2], 3)
let words = extended(["a"], "b")
print $numbers.len()
print $words.len()
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n2\n"
  let rejected = test.run_xsh(ctx, "pure extended(items, extra) { [@items, extra] }\nlet bad = extended(5, 3)\n")?
  assert rejected.success == false
  assert "err[check." in rejected.stderr, rejected.stderr
}

test test_full_inference_null_safe_path_method_with_a_stream_result_runs_for_present_and_absent_paths { |ctx|
  let root = test.temp_dir(ctx, name: "null-safe-lines")?
  fp"{root}/data.txt".write("one\ntwo\n")
  let output = test.expect(
    ctx,
    r"""proc probe(target: Path?) [fs, error, io] {
  let lines = target?.lines()
  if lines == null { print "absent" } else { print "present" }
}
proc main(...argv: List[Str]) [fs, error, io] {
  probe(null)?
  probe(Path(argv[0]))?
}
""",
    status: 0,
    args: [f"{root}/data.txt"],
    env: {},
  )?
  assert output.stdout == "absent\npresent\n", output.stdout
}

test test_full_inference_diverging_fallback_handler_in_a_generic_body_runs_both_paths { |ctx|
  let root = test.temp_dir(ctx, name: "diverging-handler")?
  fp"{root}/present.txt".write("contents")
  let program = r"""proc load(file) [fs, process, error, io] {
  let text = fp"{file}".read_text() ?? { |_|
    exit 7
  }
  print $text
}
proc main(...argv: List[Str]) [fs, process, error, io] {
  load(argv[0])?
}
"""
  let present = test.expect(ctx, program, status: 0, args: [f"{root}/present.txt"], env: {})?
  assert present.stdout == "contents\n", present.stdout
  let absent = test.expect(ctx, program, status: 7, args: [f"{root}/missing.txt"], env: {})?
  assert absent.stdout == "", absent.stdout
}

test test_full_inference_field_of_a_generic_call_initializes_a_local { |ctx|
  let output = test.expect(
    ctx,
    r"""type Span = {s: Int, e: Int}
pure make(items, end: Int) -> Span { {s: items[0], e: end} }
pure last(items: List[Int]) -> Int {
  let end = make(items, 9).e
  end
}
proc main(...argv: List[Str]) [io] {
  print $last([3, 4])
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "9\n", output.stdout
}

test test_full_inference_inferred_error_variant_in_a_generic_body_fails_with_its_family { |ctx|
  let output = test.expect(
    ctx,
    r"""error Failure = Fatal | Other

proc scan(data) [error] -> Result[Int, Failure] {
  if data.len() == 0 {
    fail .Fatal("premature end of file")
  }
  Ok(data.len())
}

proc main() [error, io] {
  let length = scan(b"abc")?
  print $length
  match scan(b"") {
    Err(failure) => print $failure.message
    Ok(_) => print "ok"
  }
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "3\npremature end of file\n", output.stdout
}

test test_full_inference_record_override_into_a_closed_result_keeps_the_unwritten_fields { |ctx|
  let output = test.expect(
    ctx,
    r"""type Run = {failed: Bool, name: Str, count: Int}
pure mark(state) -> Run { {...state, failed: true} }
proc main() [io] {
  let marked = mark({failed: false, name: "a", count: 4})
  print $marked.failed
  print $marked.name
  print $marked.count
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "true\na\n4\n", output.stdout
}

test test_full_inference_record_override_result_fits_its_schema_by_width { |ctx|
  let output = test.expect(
    ctx,
    r"""type Run = {failed: Bool, name: Str, count: Int}
pure mark(state) -> Run { {...state, failed: true} }
proc main() [io] {
  let marked = mark({failed: false, name: "a", count: 4, extra: 5})
  print $marked.failed
  print $marked.count
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "true\n4\n", output.stdout
}

test test_full_inference_open_record_override_result_constrains_known_fields { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""use lib.gnu

type NameFile = {name: Str, label: Str, state: Str, symlink: Bool, dir_watched: Bool, dev: Int, ino: Int, offset: Int}
type NameStep = {file: NameFile, last: Str, keep: Bool, failed: Bool, dir_removed: Bool}

proc name_gone(label: Str, failure: Error) [process, env] -> Unit {
  gnu.error(f"{gnu.quote(label)} has become inaccessible: {gnu.strerror(failure)}")
}

proc parent_missing(name) [fs] -> Bool {
  match fs.stat(fp"{name}".parent(), follow_symlinks: true) {
    Ok(_) => false
    Err(failure) => gnu.errno(failure) == 2
  }
}

proc gone_step(file, failure: Error, retrying: Bool, last: Str) [fs, process, env] -> NameStep {
  if file.state == "tailing" {
    name_gone(file.label, failure)
  }

  let was_tailed = file.state == "tailing" or file.state == "vanished"
  let state = if was_tailed { "vanished" } else { "waiting" }

  {file: {...file, state: state}, last: last, keep: retrying or was_tailed, failed: ! retrying, dir_removed: was_tailed and file.dir_watched and parent_missing(file.name)}
}

let f: NameFile = {name: "n", label: "l", state: "waiting", symlink: false, dir_watched: false, dev: 0, ino: 0, offset: 0}
""",
  )?
  assert output.success, output.stderr
}

test test_full_inference_record_argument_with_an_empty_list_field_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""use lib.gnu

type Parsed = {nodes: List[Int], root: Int, at: Int, opts: Int}

proc comma_expression(args, parsed: Parsed) -> Result[Parsed, Error] {
  Ok(parsed)
}

proc main(...operands: List[Bytes]) [process, error] {
  let prepared = gnu.prepare_arguments(operands)
  let {text: args, raw, ..} = prepared
  let expression_args: List[Str] = args[0..]
  let _ = comma_expression(expression_args, {nodes: [], root: -1, at: 0, opts: 0})?
}
""",
    status: 0,
    args: [],
    env: {},
  )?
}

test test_full_inference_forwarded_nullable_argument_reaches_a_guarded_generic_parameter { |ctx|
  let output = test.expect(
    ctx,
    r"""pure prompt(next_name) -> Str {
  if let following = next_name { f" (Next file: {following})" } else { " (END)" }
}
pure page(next_name) -> Str {
  prompt(next_name)
}
proc main() [io] {
  let n: Str? = null
  print $page(n)
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == " (END)\n", output.stdout
}

test test_full_inference_tail_match_value_keeps_the_declared_record_result { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Removal = {ok: Bool, removed: Bool, write_error: Error?}

proc remove(opts) [fs] -> Removal {
  let result: Removal = if true {
    match fs.access("/tmp", write: true) {
      Ok(writable) => {ok: true, removed: writable, write_error: null}
      Err(failure) => {
        if opts.force {
          remove(opts)
        } else {
          {ok: false, removed: false, write_error: null}
        }
      }
    }
  } else {
    {ok: true, removed: false, write_error: null}
  }
  result
}

let _ = remove({force: true})
""",
  )?
  assert output.success, output.stderr
}

test test_full_inference_map_comprehension_key_from_an_unresolved_field { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure f(value) {
  {node.name: node for node in value.nodes}
}
""",
  )?
  assert output.success, output.stderr
}

test test_full_inference_generic_proc_loop_tail_keeps_its_condition { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc f(socket_path) [io] {
  if true { exit 0 }
  while true {
    print $socket_path
  }
}
let _ = f("a")
""",
  )?
  assert output.success, output.stderr
}

test test_full_inference_boolean_chain_loop_condition_is_not_read_as_an_expression { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc pick(names: List[Str]) -> Int {
  var n = 0
  for name in names {
    continue when name != "a" or name == "b"
    n += 1
  }
  n
}
print $pick(["a", "c", "b"])
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n", output.stdout
}

test test_full_inference_generic_field_record_reaches_an_erased_record_parameter { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Opts = {timeout: Int}
pure inner(fd: Int, target: Record, opts) -> Int {
  if opts.timeout < 0 { return fd }
  fd + 1
}
pure outer(port, opts: Opts) -> Int {
  inner(1, {family: "inet", port: port}, opts)
}
print $outer(5, {timeout: 1})
print $outer("p", {timeout: -1})
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2\n1\n", output.stdout
}

test test_full_inference_generic_field_record_reaches_a_registered_module_call { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc attempt(port, fd: Int) [process, net] -> Bool {
  let address = {family: "inet", address: "127.0.0.1", port: port}
  linux.connect(fd, address) is Err(_)
}
proc deliver(port, fd: Int) [process, net] -> Bool {
  let address = {family: "inet", address: "127.0.0.1", port: port}
  linux.sendto(fd, b"x", address) is Err(_)
}
print $attempt(80, -1)
print $deliver(80, -1)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "true\ntrue\n", output.stdout
}

test test_full_inference_record_argument_with_a_computed_field_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""type Whole = {neg: Bool, mag: List[Int]}
pure text_of(value) -> Str { if value.neg { "-" } else { "+" } }
pure combine(a: Whole, b: Whole) -> Str { text_of({neg: a.neg != b.neg and ! a.mag.is_empty(), mag: a.mag}) }
proc main() [io] {
  print combine({neg: true, mag: [1]}, {neg: false, mag: [2]})
  print combine({neg: true, mag: [1]}, {neg: true, mag: [2]})
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "-\n+\n", output.stdout
}

test test_full_inference_proc_indexing_an_unannotated_parameter_fails_only_for_a_uint_map_key { |ctx|
  let program = r"""proc show(items, key: Int) [io, error] {
  let value = items[key]
  print $value
}
proc main(...argv: List[Str]) [io, error] {
  show(["a", "b"], 1)?
  var table: Map[UInt, Str] = {}
  table[3] = "three"
  show(table, 3)?
  if argv.len() > 0 { show(table, -1)? }
  print "end"
}
"""
  let listed = test.expect(ctx, program, status: 0, args: [], env: {})?
  assert listed.stdout == "b\nthree\nend\n", listed.stdout
  let rejected = test.expect(ctx, program, status: 3, args: ["negative"], env: {})?
  assert rejected.stdout == "b\nthree\n", rejected.stdout
}

test test_full_inference_proc_with_a_statement_error_call_and_an_index_on_an_unannotated_parameter { |ctx|
  let output = test.expect(
    ctx,
    r"""proc say(text: Str) [io, error] { print $text }
proc show(items) [io, error] {
  say("first")
  let value = items[0]
  print $value
}
proc main() [io, error] {
  show(["a", "b"])?
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "first\na\n", output.stdout
}

test test_full_inference_empty_list_branch_joins_a_generic_item_list { |ctx|
  let output = test.expect(
    ctx,
    r"""pure count(flag, item) {
  let items = if flag { [item] } else { [] }
  items.len()
}
proc main() [io] {
  print $count(true, "a")
  print $count(false, "a")
  print $count(true, 7)
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "1\n0\n1\n", output.stdout
}

test test_full_inference_conditional_argument_with_an_empty_list_arm_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""pure count(left: List[Bytes], layout) -> Int { left.len() + layout.n }
proc main() [io] {
  let row: List[Bytes] = [b"a", b"b"]
  print $count(if row.len() > 1 { row } else { [] }, {n: 10})
  print $count(if row.len() > 5 { row } else { [] }, {n: 10})
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "12\n10\n", output.stdout
}

test test_full_inference_byte_length_argument_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""pure add(left: Int, extra) -> Int { left + extra }
pure outer(first: Str, extra: Int) -> Int { add(first.byte_len(), extra) }
proc main() [io] {
  print $outer("abc", 4)
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "7\n", output.stdout
}

test test_full_inference_compound_assignment_over_a_generic_local_runs_for_each_domain { |ctx|
  let output = test.expect(
    ctx,
    r"""pure bump(start, step) {
  var total = start
  total += step
  total *= step
  total -= step
  total /= step
  total
}
pure join(first, more) {
  var items = first
  items += more
  items
}
proc main() [io] {
  print $bump(10, 2)
  print $bump(1.5, 2.0)
  print $join("ab", "cd")
  print $join(["x"], ["y"]).len()
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "11\n2.5\nabcd\n2\n", output.stdout
}

test test_full_inference_loop_counter_advanced_by_a_generic_slice_call_runs { |ctx|
  let output = test.expect(
    ctx,
    r"""proc drain(items, take: Int) [io] {
  var done = 0
  while done < 4 {
    let part = items[take..]
    done += part.len()
  }
  print $done
}
proc main() [io] {
  drain([1, 2, 3], 1)
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "4\n", output.stdout
}

test test_full_inference_rest_parameter_splices_into_a_typed_rest_parameter { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc count(...words: List[Str]) { print (words.len()) }
proc forward(...words) { count(@words) }
forward("a", "b", "c")
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n"
}

test test_full_inference_argument_to_any_preserves_caller_types { |ctx|
  let output = test.run_xsh(ctx, r"""pure keep(value: Any) -> Int { 1 }
pure forward(value) -> Int { keep(value) }
assert forward(1) == 1
assert forward("a") == 1
""")?
  assert output.success, output.stderr
}

test test_full_inference_optional_return_preserves_input_element_type { |ctx|
  let output = test.run_xsh(ctx, r"""pure tail(data) -> Bytes? {
  let rest = data[1..]
  if rest.is_empty() { null } else { rest }
}
pure words(data) -> List[Int]? {
  let rest = data[1..]
  if rest.is_empty() { null } else { rest }
}
pure text(data) -> Str? {
  let rest = data[1..]
  if rest.is_empty() { null } else { rest }
}
pure optional_identity(value) -> Bytes? { value }
let absent: Bytes? = null
assert tail(b"abc") == b"bc"
assert tail(b"a") == null
assert words([1, 2]) == [2]
assert words([1]) == null
assert text("ab") == "b"
assert text("a") == null
assert optional_identity(b"x") == b"x"
assert optional_identity(absent) == null
""")?
  assert output.success, output.stderr
  let mismatch = test.run_xsh(ctx, r"""pure tail(data) -> Str? { data[1..] }
print (tail(b"abc") ?? "")
""")?
  assert !mismatch.success and "check.operator-type" in mismatch.stderr, mismatch.stderr
}

test test_full_inference_command_stdin_accepts_bytes_and_path { |ctx|
  let output = test.run_xsh(ctx, r"""proc copy(input, output: Path) {
  let status = process.run(process.command_argv("/bin/cat", ["cat"], stdin: input, stdout: output))?
  assert status.exited_with(0)
}
tempdir root {
  let source = fp"{root}/source"
  let target = fp"{root}/target"
  source.write(b"from path")
  copy(b"from bytes", target)?
  assert target.read_bytes()? == b"from bytes"
  copy(source, target)?
  assert target.read_bytes()? == b"from path"
}
""")?
  assert output.success, output.stderr
  let invalid = test.run_xsh(ctx, r"""pure plan(input) { process.command_argv("cat", ["cat"], stdin: input) }
let _ = plan(true)
""")?
  assert !invalid.success and "check.type-mismatch" in invalid.stderr, invalid.stderr
}

test test_full_inference_optional_return_accepts_present_and_nullable_map_values { |ctx|
  let output = test.run_xsh(ctx, r"""pure lookup(row) -> Str? { if let Ok(text) = row.values.get("name") { text } else { null } }
let present: Map[Str, Str] = {name: "x"}
let absent: Map[Str, Str] = {other: "y"}
let nullable: Map[Str, Str?] = {name: null, other: null}
assert lookup({values: present}) == "x"
assert lookup({values: absent}) == null
assert lookup({values: nullable}) == null
""")?
  assert output.success, output.stderr
  let mismatch = test.run_xsh(ctx, r"""pure lookup(row) -> Str? { if let Ok(text) = row.values.get("name") { text } else { null } }
let counts: Map[Str, Int] = {name: 1}
let found = lookup({values: counts})
""")?
  assert !mismatch.success and "check.callable-mismatch" in mismatch.stderr, mismatch.stderr
}

test test_full_inference_null_tested_field_reads_keep_their_present_type { |ctx|
  let output = test.run_xsh(ctx, r"""pure label(opts) -> Str {
  if opts.name != null {
    let name = opts.name
    return name + "!"
  }
  "none"
}
proc open_dir(opts) -> Result[Unit] {
  if opts.root != null {
    let root = fs.open_root(opts.root)?
    root.close()
  }
}
type Named = {name: Str?}
type Rooted = {root: Path?}
proc main() {
  let named: Named = {name: "x"}
  let unnamed: Named = {name: null}
  assert label(named) == "x!"
  assert label(unnamed) == "none"
  let none: Rooted = {root: null}
  open_dir(none)?
}
main()
""")?
  assert output.success, output.stderr
}

test test_full_inference_proc_branch_tails_may_be_loops { |ctx|
  let output = test.run_xsh(ctx, r"""proc show(opts) {
  if opts.json { print "json" } else { for line in ["a", "b"] { print $line } }
}
proc count(opts) {
  if opts.quiet { print "quiet" } else { var n = 0
    while n < 2 { n += 1 }
    if n == 2 { print "two" } }
}
type Options = {json: Bool, quiet: Bool}
proc main() {
  let on: Options = {json: true, quiet: true}
  let off: Options = {json: false, quiet: false}
  show(on)
  show(off)
  count(on)
  count(off)
}
main()
""")?
  assert output.success, output.stderr
  assert output.stdout == "json\na\nb\nquiet\ntwo\n", output.stdout
}

test test_full_inference_membership_with_a_string_key_retains_no_validation { |ctx|
  let output = test.run_xsh(ctx, r"""pure match_method(value, names) -> List[Str] {
  return [value] when value in names

  [name for name in names if name.starts_with(value)]
}
let names: List[Str] = ["alpha", "beta", "betamax"]
assert match_method("alpha", names) == ["alpha"]
assert match_method("bet", names) == ["beta", "betamax"]
assert match_method("zeta", names).is_empty()
""")?
  assert output.success, output.stderr
}

test test_full_inference_proc_without_an_effect_clause_indexes_an_unannotated_parameter { |ctx|
  let output = test.expect(
    ctx,
    r"""proc first(words) -> Int { words[0] }
proc main() [io] {
  print $first([4, 5])
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "4\n", output.stdout
}

test test_full_inference_nullable_conditional_method_argument_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""type Settings = {pad: Int}
proc fmt(source: Str, settings, implicit: Int?) [error] -> Int { implicit ?? settings.pad }
proc caller(settings: Settings, n: Int, text: Str) [error] -> Int {
  fmt("a", settings, if n > 0 { text.byte_len() } else { null })
}
proc main() [io, error] {
  print $caller({pad: 9}, 1, "abc")
  print $caller({pad: 9}, 0, "abc")
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "3\n9\n", output.stdout
}

proc generic_managed_root(output_root: Path, marker, early: Bool) [fs, error] -> Result[Path] {
  let _ = marker
  with root = fs.tempdir_in(output_root.parent)? {
    let temporary = root.host_path()?
    return Ok(temporary) when early
    root.write(p"note", "payload")
    assert root.read_text(p"note")? == "payload"
    temporary
  }?
}

test test_full_inference_managed_resource_scope_releases_a_generic_call_resource { |ctx|
  let parent = test.temp_dir(ctx, name: "generic-managed-root")?
  let temporary = generic_managed_root(fp"{parent}/output", "marker", false)?
  assert !temporary.exists()?
  let early = generic_managed_root(fp"{parent}/output", 7, true)?
  assert !early.exists()?
}

proc generic_managed_value(output_root: Path, value) [fs, error] {
  with root = fs.tempdir_in(output_root.parent)? {
    let _ = root.host_path()?
    value
  }?
}

test test_full_inference_managed_resource_scope_preserves_symbolic_results { |ctx|
  let parent = test.temp_dir(ctx, name: "generic-managed-value")?
  assert generic_managed_value(fp"{parent}/output", 7)? == 7
  assert generic_managed_value(fp"{parent}/output", "seven")? == "seven"
  let failure: Result[Int, Str] = Err("nested failure")
  let nested = generic_managed_value(fp"{parent}/output", failure)?
  if let Err(message) = nested { assert message == "nested failure" } else { assert false }
}

test test_full_inference_managed_resource_scope_with_only_returns_releases_resources { |ctx|
  let output = test.expect(
    ctx,
    r"""proc select(root: Path, value, first: Bool) [fs, error] -> Result[Path] {
  let _ = value
  with temporary = fs.tempdir_in(root)? {
    let temporary_path = temporary.host_path()?
    if first { return Ok(temporary_path) } else { return Ok(temporary_path) }
  }?
}
proc select_value(root: Path, value, first: Bool, broken: Bool) [fs, error] {
  with temporary = fs.tempdir_in(root)?, held = fs.lock(fp"{root}/lock")? {
    let selected = {temporary: temporary.host_path()?, value: value}
    fp"{root}/seen".write(selected.temporary.display())
    if broken { let _ = fp"{root}/absent".read_text()? }
    if first { return selected } else { return selected }
  }?
}
proc finish(root: Path, value) [fs, error] {
  let _ = value
  with temporary = fs.tempdir_in(root)? {
    fp"{root}/unit".write(temporary.host_path()?.display())
    return
  }
  assert false, "fell through resource return"
}
tempdir parent {
  let first = select(parent, 7, true)?
  let second = select(parent, "second", false)?
  assert !first.exists()?
  assert !second.exists()?
  let integer = select_value(parent, 7, true, false)?
  let text = select_value(parent, "second", false, false)?
  assert integer.value == 7 and !integer.temporary.exists()?
  assert text.value == "second" and !text.temporary.exists()?
  assert select_value(parent, null, true, true) is Err(_)
  let failed_temporary = fp"{parent}/seen".read_text()? as Path
  assert !failed_temporary.exists()?
  let reacquired = fs.lock(fp"{parent}/lock", nonblocking: true)?
  fs.unlock(reacquired)
  finish(parent, false)?
  let unit_temporary = fp"{parent}/unit".read_text()? as Path
  assert !unit_temporary.exists()?
  print "released"
}
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "released\n", output.stdout
}

test test_full_inference_captures_a_computed_lookup_table { |ctx|
  let output = test.expect(
    ctx,
    r"""const DIGITS = "0123456789ABCDEF"
let pairs = [f"{DIGITS.byte_slice(item / 16, length: 1)}{DIGITS.byte_slice(item % 16, length: 1)}" for item in range(256)]
pure encode(value) -> Str {
  let bits = value.bit_and(4294967295)
  f"{pairs[bits / 16777216 % 256]}{pairs[bits / 65536 % 256]}{pairs[bits / 256 % 256]}{pairs[bits % 256]}"
}
print encode(0)
print encode(305419896)
print encode(4294967295)
print encode(4294967296)
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "00000000\n12345678\nFFFFFFFF\n00000000\n", output.stdout
}

test test_full_inference_conditional_result_reaches_a_generic_callee { |ctx|
  let output = test.expect(
    ctx,
    r"""type Options = {groups: Str?}
proc relay(marker, values: Result[List[Int]]) [error] -> Result[List[Int]] {
  let _ = marker
  values
}
proc select(spec: Str?) [error] -> Result[List[Int]] {
  let opts: Options = {groups: spec}
  let selected = if opts.groups != null { Ok([1, 2]) } else { Ok([]) }
  relay(opts, selected)
}
assert select("members")? == [1, 2]
assert select(null)?.is_empty()
print "selected"
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "selected\n", output.stdout
}

test test_full_inference_pure_collectors_preserve_upstream_error_capture { |ctx|
  let output = test.expect(
    ctx,
    r"""error PullFailure = Late(message: Str)
var released = 0
proc fail() [] -> Result[Unit, PullFailure] { Err(PullFailure.Late(message: "source failed")) }
stream values(item) [error] {
  defer { released += 1 }
  yield item
  fail()?
}
pure collect_values(source) { source |> collect }
pure collect_ints(source: Stream[Int]) -> List[Int] { source |> collect }
let integers = try { collect_values(values(1)) }
let strings = try { collect_values(values("text")) }
let typed = try { collect_ints(values(2)) }
assert match integers { Err(failure) => failure.message == "source failed"; Ok(_) => false }
assert match strings { Err(failure) => failure.message == "source failed"; Ok(_) => false }
assert match typed { Err(failure) => failure.message == "source failed"; Ok(_) => false }
assert released == 3
print $released
""",
    status: 0,
    args: [],
    env: {},
  )?
  assert output.stdout == "3\n", output.stdout
}

test test_full_inference_mutates_copies_of_inferred_records { |ctx|
  let output = test.expect(ctx, r"""pure field(row) { var copy = row; copy.n = 1; copy }
let original = {n: 4, label: "kept"}
let updated = field(original)
assert original.n == 4
assert updated.n == 1 and updated.label == "kept"
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_mutates_copies_of_inferred_collections { |ctx|
  let output = test.expect(ctx, r"""pure replace(items, key, value) { var copy = items; copy[key] = value; copy }
pure nested(row, key, value) { var copy = row; copy.rows[key] = value; copy }
let numbers = replace([1, 2], 0, 9)
let words = replace({["a"]: "old"}, "a", "new")
assert numbers == [9, 2]
assert words["a"] == "new"
let updated = nested({rows: [1, 2], label: "kept"}, 1, 8)
assert updated.rows == [1, 8] and updated.label == "kept"
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_rejects_invalid_inferred_field_writes { |ctx|
  let cases = [
    "pure change(row) { var local = row; local.n = 1; local }\nlet _ = change({other: 3})\n",
    "pure change(row) { var local = row; local.n = 1; local }\nlet _ = change({n: \"wrong\"})\n",
    "pure change(row) { let local = row; local.n = 1; local }\nlet _ = change({n: 3})\n",
  ]
  for source in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, output.stderr
  }
}

test test_full_inference_rejects_invalid_inferred_index_writes { |ctx|
  let cases = [
    "pure change(items, key, value) { var local = items; local[key] = value; local }\nlet _ = change([1], 0, \"wrong\")\n",
    "pure change(items, key, value) { var local = items; local[key] = value; local }\nlet _ = change(\"text\", 0, \"x\")\n",
    "pure change(items, key, value) { var local = items; local[key] = value; local }\nlet _ = change({name: 1}, \"name\", 2)\n",
    "pure change(items, key, value) { let local = items; local[key] = value; local }\nlet _ = change([1], 0, 2)\n",
    "pure change(items, value: Any) { var local = items; local[0] = value; local }\nlet _ = change([1], \"wrong\")\n",
    "pure change(items, key, value) { var local = items; local[key] = value; local }\nlet original: Map[Str, List[Str]] = {[\"x\"]: [\"a\"]}\nlet incompatible: List[Str?] = [null]\nlet _ = change(original, \"x\", incompatible)\n",
  ]
  for source in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, output.stderr
  }
}

test test_full_inference_compound_field_writes_keep_the_selected_storage { |ctx|
  let output = test.expect(ctx, r"""pure bump(row, step) { var copy = row; copy.n += step; copy }
let a = bump({n: 3, label: "kept"}, 2)
let b = bump({n: 1.5, label: "other"}, 2.0)
assert a.n == 5 and a.label == "kept"
assert b.n == 3.5 and b.label == "other"
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_index_writes_evaluate_selectors_before_rhs { |ctx|
  let output = test.expect(ctx, r"""pure change(items) {
  var root = items
  var seen: List[Str] = []
  root[if true { seen += ["selector"]; 0 } else { 1 }] += if true {
    seen += ["rhs"]
    root[0] = 10
    2
  } else { 0 }
  {root: root, seen: seen}
}
let result = change([1])
assert result.root == [12]
assert result.seen == ["selector", "rhs"]
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_index_writes_check_unsigned_keys { |ctx|
  let program = r"""proc replace(items, key: Int, value) [error] { var copy = items; copy[key] = value; copy }
proc main(...args: List[Str]) [io, error] {
  let list = replace([1], 0, 2)?
  var table: Map[UInt, Str] = {}
  table[3] = "old"
  let changed = replace(table, 3, "new")?
  print ${list[0]} ${changed[3]}
  if args.len() > 0 { let _ = replace(table, -1, "bad")? }
}
"""
  let ok = test.expect(ctx, program, status: 0, args: [])?
  assert ok.stdout == "2 new\n", ok.stdout
  let bad = test.expect(ctx, program, status: 3, args: ["negative"])?
  assert bad.stdout == "2 new\n", bad.stdout
}

test test_full_inference_index_writes_preserve_unsigned_storage { |ctx|
  let program = r"""proc replace(items, key: Int, value: Int) [error] { var copy = items; copy[key] = value; copy }
proc main(...args: List[Str]) [io, error] {
  let original: List[UInt] = [3]
  let valid = replace(original, 0, 2)?
  print ${valid[0]}
  if args.len() > 0 { let _ = replace(original, 0, -1)? }
}
"""
  let ok = test.expect(ctx, program, status: 0, args: [])?
  assert ok.stdout == "2\n", ok.stdout
  let bad = test.expect(ctx, program, status: 3, args: ["negative"])?
  assert bad.stdout == "2\n", bad.stdout
}

test test_full_inference_index_writes_preserve_any_storage { |ctx|
  let output = test.expect(ctx, r"""pure replace(items, value: Any) { var copy = items; copy[0] = value; copy }
let original: List[Any] = [1]
let changed = replace(original, "new")
assert changed[0] is Str
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_fresh_map_writes_derive_independent_domains { |ctx|
  let output = test.expect(ctx, r"""pure make(value) { var entries = map.empty(); entries["k"] = value; entries }
assert make(7).values() == [7]
assert make("text").values() == ["text"]
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_fresh_fold_seed_is_grounded_by_the_writer { |ctx|
  let output = test.expect(ctx, r"""let result = [1] |> fold(map.empty()) { |acc, item| var merged = acc; merged["k"] = item; merged }
let checked = [1] |> fold(map.empty()) { |acc, item| var merged = acc; merged["k"] = item; merged }
assert checked["k"] == 1
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_fresh_map_alias_keeps_input_storage_contract { |ctx|
  let program = r"""proc replace(input, value: Int) [error] {
  var local = map.empty()
  local = input
  local["key"] = value
  local
}

proc main(...args: List[Str]) [io, error] {
  var original: Map[Str, UInt] = {}
  original["key"] = 3
  let updated = replace(original, 2)?
  print ${updated["key"]} ${original["key"]}
  if args.len() > 0 { let _ = replace(original, -1)? }
}
"""
  let good = test.expect(ctx, program, status: 0, args: [])?
  assert good.stdout == "2 3\n", good.stdout
  let bad = test.expect(ctx, program, status: 3, args: ["negative"])?
  assert bad.stdout == "2 3\n", bad.stdout
}

test test_full_inference_pattern_fallback_keeps_nullable_record_fields { |ctx|
  let output = test.expect(ctx, r"""type Row = {current: Str?, label: Str?}
pure update(row: Row, marker) -> Row {
  let _ = marker
  if let current = row.current {
    {...row, label: current}
  } else {
    {...row, label: null}
  }
}
let absent: Row = {current: null, label: "old"}
let present: Row = {current: "new", label: null}
assert update(absent, 1).label == null
assert update(present, "marker").label == "new"
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_map_push_retains_its_key_and_item_domains { |ctx|
  let output = test.expect(ctx, r"""pure append(values, key, value) { values.push(key, value) }
let table: Map[UInt, List[Int]] = {}
let key: UInt = 1
assert append(table, key, 7)[key] == [7]
let words: Map[Str, List[Str]] = {}
assert append(words, "x", "word")["x"] == ["word"]
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_map_push_rejects_mismatched_inputs { |ctx|
  for call in ["append(table, true, 7)", r"""append(table, 1, "wrong")""", "append(table, 1, unknown)"] {
    let output = test.run_xsh(ctx, r"""pure append(values, key, value) { values.push(key, value) }
let table: Map[Int, List[Int]] = {}
let unknown: Any = 7
""" + call)?
    assert ! output.success, call
    assert "err[check." in output.stderr, output.stderr
  }
  let invalid_key = test.run_xsh(ctx, r"""pure append(values, key, value) { values.push(key, value) }
let table = append(map.empty(), [1], 7)
""")?
  assert ! invalid_key.success, invalid_key.stderr
  assert "err[check." in invalid_key.stderr, invalid_key.stderr
}

test test_full_inference_map_push_keeps_conditional_receiver_contract { |ctx|
  let output = test.expect(ctx, r"""pure append(values, key, value, enabled: Bool) {
  if enabled { values.push(key, value) } else { values }
}
let table: Map[Str, List[Int]] = {}
assert append(table, "x", 7, true)["x"] == [7]
assert append(table, "x", 7, false).len() == 0
""", status: 0)?
  assert output.stderr == "", output.stderr
}

test test_full_inference_context_scope_that_never_completes_matches_its_annotated_twin { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc quit_inferred(value, flag: Bool) [env, process, io, error] {
  let _ = value
  env ({SCOPED: "1"}) {
    match flag {
      true => {
        io.write_stdout("left\n")
        return
      }
      false => {
        io.write_stdout("exit\n")
        exit 3
      }
    }
  }
}
proc quit_annotated(value: Int, flag: Bool) [env, process, io, error] {
  let _ = value
  env ({SCOPED: "1"}) {
    match flag {
      true => {
        io.write_stdout("left\n")
        return
      }
      false => {
        io.write_stdout("exit\n")
        exit 3
      }
    }
  }
}
proc leave_inferred(value, flag: Bool) [env, process, error] {
  let _ = value
  cd (".") {
    if flag { exit 4 } else { exit 5 }
  }
}
quit_inferred(7, true)
quit_inferred("seven", true)
quit_annotated(7, true)
leave_inferred([7], false)
""",
  )?
  assert output.stdout == "left\nleft\nleft\n", output.stdout
  assert output.status == 5, output.stderr
}

test test_full_inference_record_branches_join_to_their_width_supertype { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Options = {name: Str}
proc probe(options) [process, error] -> Result[Int] {
  let overlay = if options.name == "" { {} } else { {XSH_JOIN_PROBE: options.name} }
  let command = process.command_argv("sh", ["sh", "-c", r"echo ${XSH_JOIN_PROBE:-unset}"], env: overlay)
  process.run(command)?.exit_code()?
}
proc probe_annotated(options: Options) [process, error] -> Result[Int] {
  let overlay = if options.name == "" { {} } else { {XSH_JOIN_PROBE: options.name} }
  let command = process.command_argv("sh", ["sh", "-c", r"echo ${XSH_JOIN_PROBE:-unset}"], env: overlay)
  process.run(command)?.exit_code()?
}
let _ = probe({name: ""})?
let _ = probe({name: "set"})?
let _ = probe_annotated({name: "set"})?
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "unset\nset\nset\n", output.stdout
  test.expect(
    ctx,
    "proc probe(options) {\n  let overlay = if options.name == \"\" { {XSH_JOIN_PROBE: options.name} } else { {} }\n  let _ = overlay\n}\n",
    status: 2,
    stderr: ["[check.schema-field]"],
  )?
}

test test_full_inference_propagated_pipeline_placeholder_reaches_a_generic_argument { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc split_records(data: Bytes, sep) [error] -> Result[List[Bytes]] {
  let marker = if sep == 0 { 0 } else { 10 }
  Ok([bytes.concat([data, bytes.from_ints([marker])?])])
}
proc split_annotated(data: Bytes, sep: Int) [error] -> Result[List[Bytes]] {
  let marker = if sep == 0 { 0 } else { 10 }
  Ok([bytes.concat([data, bytes.from_ints([marker])?])])
}
proc read_input(name: Str) -> Bytes { bytes.from_text(name) }
proc main() [error] {
  let left = read_input("left") |> split_records(_, 10)?
  let right = read_input("right") |> split_annotated(_, 10)?
  print $left.len()
  print $right.len()
  assert left[0] == b"left\n"
  assert right[0] == b"right\n"
}
main()?
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\n1\n", output.stdout
}

test test_full_inference_target_variant_equality_resolved_by_a_later_typed_call { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""enum Role { Owner, Member }
type Entry = {role: Role, id: Int?}
pure score(entry: Entry, entries: List[Entry]) -> Int { entries.len() }
proc rank(entries) -> Int {
  var total = 0
  for entry in entries {
    total += if entry.role == .Owner { 100 } else if let id = entry.id { id } else { 0 }
    for other in entries {
      total += score(other, entries)
    }
  }
  total
}
proc rank_annotated(entries: List[Entry]) -> Int {
  var total = 0
  for entry in entries {
    total += if entry.role == .Owner { 100 } else if let id = entry.id { id } else { 0 }
    for other in entries {
      total += score(other, entries)
    }
  }
  total
}
let entries: List[Entry] = [{role: Owner, id: null}, {role: Member, id: 5}, {role: Member, id: null}]
assert rank(entries) == rank_annotated(entries)
print $rank(entries)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "132\n", output.stdout
}

test test_full_inference_string_literal_arms_match_an_optional_subject { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure find_style(text: Str, names: List[Str]) -> Str? {
  for name in names {
    return name when name == text
  }
  null
}
const STYLES = ["full-iso", "long-iso"]
pure pick(options) -> Str {
  match find_style(options.style, STYLES) {
    "full-iso" => "full"
    "long-iso" => "long"
    else => "none"
  }
}
pure pick_annotated(style: Str) -> Str {
  match find_style(style, STYLES) {
    "full-iso" => "full"
    "long-iso" => "long"
    else => "none"
  }
}
for style in ["full-iso", "long-iso", "other"] {
  assert pick({style: style}) == pick_annotated(style)
  print pick({style: style})
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "full\nlong\nnone\n", output.stdout
}

test test_full_inference_union_parameter_of_a_native_function_generalizes_the_callable { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Options = {timeout: Int}
proc connect_inferred(fd: Int, target, options) [net, process, error] {
  return linux.connect(fd, target) when options.timeout < 0
  linux.connect(fd, target)
}
proc connect_annotated(fd: Int, target, options: Options) [net, process, error] {
  return linux.connect(fd, target) when options.timeout < 0
  linux.connect(fd, target)
}
let target = {family: "inet", address: "127.0.0.1", port: 9}
let first = connect_inferred(-1, target, {timeout: -1})
let second = connect_inferred(-1, target, {timeout: 5})
let twin = connect_annotated(-1, target, {timeout: 5})
assert first is Err(_)
assert second is Err(_)
assert twin is Err(_)
print "refused"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "refused\n", output.stdout
  test.expect(
    ctx,
    "proc connect_inferred(fd: Int, target, options) [net, process, error] {\n  return linux.connect(fd, target) when options.timeout < 0\n  linux.connect(fd, target)\n}\nlet _ = connect_inferred(-1, 5, {timeout: 1})\n",
    status: 2,
    stderr: ["[check.type-mismatch]", "expected Union[Record, Bytes], found Int"],
  )?
}

test test_full_inference_assignment_to_a_null_seed_waits_for_the_value_type { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure last_word(words) -> Str? {
  var found = null
  for word in words {
    found = word
    let measured: Str = word
    let _ = measured.byte_len()
  }
  found
}
pure last_word_annotated(words: List[Str]) -> Str? {
  var found = null
  for word in words {
    found = word
    let measured: Str = word
    let _ = measured.byte_len()
  }
  found
}
assert last_word(["a", "b"]) == last_word_annotated(["a", "b"])
assert last_word([]) == null
let shown = last_word(["a", "b"]) ?? "none"
print $shown
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "b\n", output.stdout
  test.expect(
    ctx,
    "pure last_word(words) -> Str? {\n  var found = null\n  for word in words {\n    found = word\n  }\n  found\n}\nlet _ = last_word([1])\n",
    status: 2,
    stderr: ["[check.callable-mismatch]", "expected `Str`, found `Int`"],
  )?
}

test test_full_inference_path_conversion_of_a_generic_operand_follows_each_instantiation { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type TextItem = {name: Str}
type BytesItem = {name: Bytes}
proc path_of_inferred(item) [error] -> Result[Path] {
  Ok(item.name as Path)
}
proc path_of_text(item: TextItem) [error] -> Result[Path] {
  Ok(item.name as Path)
}
proc path_of_bytes(item: BytesItem) [error] -> Result[Path] {
  Ok(item.name as Path)
}
let text = path_of_inferred({name: "alpha"})?
let raw = path_of_inferred({name: b"beta"})?
assert text == path_of_text({name: "alpha"})?
assert raw == path_of_bytes({name: b"beta"})?
print $text.display()
print $raw.display()
assert path_of_inferred({name: "bad\0name"}) is Err(_)
assert path_of_inferred({name: b"bad\0name"}) is Err(_)
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "alpha\nbeta\n", output.stdout
  test.expect(
    ctx,
    "proc path_of_inferred(item) [error] -> Result[Path] {\n  Ok(item.name as Path)\n}\nlet _ = path_of_inferred({name: 5})\n",
    status: 2,
    stderr: ["[check.type-mismatch]", "found Int"],
  )?
}
test test_generic_call_uses_the_checked_type_of_a_mutable_binding { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(x) { x }
var value = 1
value = 2
print ${identity(value)}
""",
    status: 0,
  )?
  assert output.stdout == "2\n"
}

test test_full_inference_bodies_whose_every_branch_returns { |ctx|
  let cases = [
    {source: r"""pure pick(result) -> Int { if let Ok(n) = result { return n } else { return 0 } }
let good: Result[Int] = Ok(4)
let bad: Result[Int] = Err(error.failure("x"))
print ${pick(good)} ${pick(bad)}
""", expect: "4 0\n"},
    {source: r"""pure same(value) { if value == value { return value } else { return value } }
print ${same(1)} ${same("a")}
""", expect: "1 a\n"},
    {source: r"""pure grade(n) -> Int { if n == 1 { if n == 2 { return 1 } else { return 5 } } else { 3 } }
print ${grade(1)} ${grade(2)}
""", expect: "5 3\n"},
    {source: r"""pure grade(n) -> Int { match n { 1 => { if n == 1 { return 4 } else { return 5 } } else => 9 } }
print ${grade(1)} ${grade(2)}
""", expect: "4 9\n"},
    {source: r"""pure grade(n) -> Result[Int] { if n == 1 { return Err(error.failure("one")) } else { return 2 } }
print ${grade(1) ?? 9} ${grade(2) ?? 9}
""", expect: "9 2\n"},
    {source: r"""pure spin(n) -> Int { if n == 1 { loop { return 4 } } else { 2 } }
print ${spin(1)} ${spin(2)}
""", expect: "4 2\n"},
    {source: r"""proc spin(n) [io] -> Int { if n == 1 { while true { return 4 } } else { 2 } }
print ${spin(1)} ${spin(2)}
""", expect: "4 2\n"},
    {source: r"""pure check(text) -> Result[Unit] { return Err(error.failure("empty")) when text == "" }
print ${check("") is Err(_)} ${check("b") is Ok(_)}
""", expect: "true true\n"},
    {source: r"""pure check(text) -> Result[Unit] { if text == "" { return Err(error.failure("empty")) } }
print ${check("") is Err(_)} ${check("b") is Ok(_)}
""", expect: "true true\n"},
    {source: r"""pure check(text) -> Result[Unit] { while text == "" { return Err(error.failure("empty")) } }
print ${check("") is Err(_)} ${check("b") is Ok(_)}
""", expect: "true true\n"},
  ]
  for {source, expect} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success, f"{source}: {output.stderr}"
    assert output.stdout == expect, source
  }
  let no_value = test.run_xsh(ctx, r"""pure grade(n) -> Int { if n == 1 { return 1 } }
print ${grade(1)}
""")?
  assert no_value.success == false
  assert "function can fall through without returning its declared type" in no_value.stderr, no_value.stderr
  let falls_through = test.run_xsh(ctx, r"""pure grade(n) -> Int { loop { if n == 1 { return 1 }; break } }
print ${grade(1)}
""")?
  assert falls_through.success == false
  assert "function can fall through without returning its declared type" in falls_through.stderr, falls_through.stderr
}

test test_full_inference_body_changes_the_environment_path { |ctx|
  let output = test.run_xsh(ctx, r"""proc view(tag) [io] { print $tag; env.PATH }
proc change(tag) [env, io, error] {
  let _ = tag
  env.PATH.append(p"/zz/last")
  env.PATH.prepend("/zz/first")
  let popped = env.PATH.pop()?
  print ${popped}
  let paths = env.PATH
  paths.append(p"/zz/held")
  view("view").append(p"/zz/viewed")
  print ${env.PATH.pop()?} ${env.PATH.pop()?}
}
change(1)
print ${(env("PATH") ?? "").starts_with("/zz/first:")}
""")?
  assert output.success, output.stderr
  assert output.stdout == "/zz/last\nview\n/zz/viewed /zz/held\ntrue\n", output.stdout
}

test test_full_inference_literal_splice_fills_fixed_parameters { |ctx|
  let cases = [
    {source: r"""pure accepts(value) { let _ = value; 0 }
pure forward(value) { accepts(@[value]) }
print ${accepts(@[1])} ${forward("a")}
""", expect: "0 0\n"},
    {source: r"""pure second(a, b = 5) { let _ = a; b }
pure forward(value) { second(@[value, value]) }
pure short(value) { second(@[value]) }
print ${forward(3)} ${short(3)}
""", expect: "3 5\n"},
    {source: r"""pure count(a, ...rest) { let _ = a; rest.len() }
pure forward(value) { count(@[value, value], value, @[value, value]) }
print ${forward(3)}
""", expect: "4\n"},
    {source: r"""proc say(n: Int) [io] -> Int { print ${n}; n }
pure second(a, b) { let _ = a; b }
proc forward(tag) [io] -> Int { let _ = tag; second(@[say(1), say(2)]) }
print ${forward(0)}
""", expect: "1\n2\n2\n"},
  ]
  for {source, expect} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success, f"{source}: {output.stderr}"
    assert output.stdout == expect, source
  }
  let refusals = [
    {source: r"""pure pair(a, b) { let _ = a; b }
let items = [1, 2]
print ${pair(@items)}
""", expect: "a positional splice of unknown length fills only the final rest parameter"},
    {source: r"""pure pair(a, b) { let _ = a; b }
pure forward(value) { pair(@[value, value, value]) }
print ${forward(1)}
""", expect: "incorrect function arity"},
  ]
  for {source, expect} in refusals {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, source
    assert expect in output.stderr, output.stderr
  }
}

test test_full_inference_nested_guard_branches_share_a_result { |ctx|
  let output = test.run_xsh(ctx, r"""pure left(name, other) {
  if let found = name { if let o = other { f"left {found} {o}" } else { f"left {found}" } } else { "left none" }
}
pure pick(a, b) { if let x = a { if let y = b { y } else { x } } else { 0 } }
pure deep(a, b, c) { if let x = a { if let y = b { if let z = c { x + y + z } else { x + y } } else { x } } else { 0 } }
let some: Int? = 5
let none: Int? = null
print ${left("a", "b")} / ${left("a", null)} / ${left(null, "b")} / ${left(some, none)}
print ${pick(1, 2)} ${pick(1, null)} ${pick(some, none)} ${pick(null, 2)}
print ${deep(1, 2, 3)} ${deep(1, some, none)} ${deep(1, null, 3)}
""")?
  assert output.success, output.stderr
  assert output.stdout == "left a b / left a / left none / left 5\n2 1 5 0\n6 6 1\n", output.stdout
}

test test_full_inference_error_handler_returns_from_the_body { |ctx|
  let output = test.run_xsh(ctx, r"""pure choose(outcome) {
  let selected = outcome ?? { |_| return 7 }
  selected
}
let good: Result[Int] = Ok(4)
let bad: Result[Int] = Err(error.failure("x"))
print ${choose(good)} ${choose(bad)}
""")?
  assert output.success, output.stderr
  assert output.stdout == "4 7\n", output.stdout
}

test test_full_inference_comprehension_items_fill_optional_storage { |ctx|
  let output = test.run_xsh(ctx, r"""pure targets(users) {
  let targets: List[Str?] = if users.is_empty() { [null] } else { [name for name in users] }
  targets
}
pure keyed(users) { let names: Map[Int, Str?] = {[1]: name for name in users}; names }
let none: List[Str] = []
print ${targets(["a", "b"]).len()} ${targets(none).len()} ${targets(["a"])[0] ?? "null"} ${keyed(["a"]).len()}
""")?
  assert output.success, output.stderr
  assert output.stdout == "2 1 a 1\n", output.stdout
  let refused = test.run_xsh(ctx, r"""pure targets(users) { let targets: List[Str?] = [name for name in users]; targets }
print ${targets([1]).len()}
""")?
  assert refused.success == false
  assert "expected `Str`, found `Int`" in refused.stderr, refused.stderr
}

test test_full_inference_parameter_is_an_archive_source { |ctx|
  let output = test.run_xsh(ctx, r"""proc count(location) {
  var count = 0
  for _ in archive.list(location, .Tar, compression: .Auto)? { count += 1 }
  Ok(count)
}
print ${count(p"/nonexistent-archive") ?? 9} ${count(b"") ?? 8}
""")?
  assert output.success, output.stderr
  assert output.stdout == "9 8\n", output.stdout
}

test test_full_inference_pattern_loops_bind_their_captures { |ctx|
  let output = test.run_xsh(ctx, r"""pure selected(outcome) { var value = 0; while let Ok(found) = outcome { value += found; break }; value }
pure drain(first) { var item = first; var n = 0; while let some = item { n += 1; if n > 3 { item = null } else { let _ = some } }; n }
let good: Result[Int] = Ok(4)
let bad: Result[Int] = Err(error.failure("x"))
let present: Int? = 2
print ${selected(good)} ${selected(bad)} ${drain(present)}
""")?
  assert output.success, output.stderr
  assert output.stdout == "4 0 4\n", output.stdout
}

test test_full_inference_empty_record_branch_settles_the_result { |ctx|
  let output = test.run_xsh(ctx, r"""pure parsed(result) { if let Ok(value) = result { value.params } else { {} } }
pure same(flag, value) { if flag { value } else { {} } }
let got = same(true, {})
print ${got == {}}
""")?
  assert output.success, output.stderr
  assert output.stdout == "true\n", output.stdout
  let refused = test.run_xsh(ctx, r"""pure same(flag, value) { if flag { value } else { {} } }
let got = same(true, 5)
""")?
  assert refused.success == false
  assert "err[check." in refused.stderr, refused.stderr
}

test test_full_inference_body_assigns_an_environment_variable { |ctx|
  let output = test.run_xsh(ctx, r"""proc store(value) [env] { e"XSH_GAP" = "changed"; value }
proc number(tag, n: Int) [env] { let _ = tag; e"XSH_GAP" = n }
proc captured(tag) {
  let _ = tag
  e"XSH_GAP" = run.text printf hi ?
  f"<{e"XSH_GAP"?}>"
}
let kept = store(3)?
let first = e"XSH_GAP"?
number("a", 4)?
let second = e"XSH_GAP"?
print $kept $first $second ${captured(1)?}
""")?
  assert output.success, output.stderr
  assert output.stdout == "3 changed 4 <hi>\n", output.stdout
}

test test_full_inference_body_constructs_a_declared_variant { |ctx|
  let output = test.run_xsh(ctx, r"""enum Choice { Text(Str), Count(UInt), Pair(Int, Str?), Limit(UInt?), Empty }
pure make(value) { let _ = value; Text("a") }
pure limit(tag, value) { if tag { Limit(value) } else { Limit(7) } }
pure text(value) { Text(value) }
pure count(tag, value: Int) { let _ = tag; if value > 5 { Empty } else { Count(value) } }
pure pair(tag, other) { let _ = tag; Pair(1, other) }
pure show(choice: Choice) -> Str {
  match choice { Text(t) => t; Count(n) => f"n{n}"; Pair(n, other) => f"{n}{other ?? "-"}"; Limit(n) => f"l{n ?? 0}"; Empty => "empty" }
}
print ${show(make(3))} ${show(text("q"))} ${show(count("a", 3))} ${show(count("a", 9))} ${show(pair(true, null))} ${show(pair(true, "z"))} ${show(limit(true, null))} ${show(limit(true, 4))} ${show(limit(false, 4))}
""")?
  assert output.success, output.stderr
  assert output.stdout == "a q n3 empty 1- 1z l0 l4 l7\n", output.stdout
  let refused = test.run_xsh(ctx, r"""enum Choice { Count(UInt), Empty }
pure count(tag, value: Int) { let _ = tag; Count(value) }
let _ = count("a", -3)
print "unreachable"
""")?
  assert refused.success == false
  assert refused.stdout == "", refused.stdout
  assert "value violates UInt constraint" in refused.stderr, refused.stderr
}

test test_full_inference_unit_result_parameter_is_returned { |ctx|
  let output = test.run_xsh(ctx, r"""proc inspect(tag, closed) -> Result[Unit] { closed }
proc done() -> Result[Unit] { Ok() }
proc stops() -> Result[Unit, ProcessError] { run false }
match inspect(1, done()) { Ok(_) => { print "ok" }; Err(_) => { print "err" } }
match inspect("a", stops()) { Ok(_) => { print "ok" }; Err(_) => { print "err" } }
""")?
  assert output.success, output.stderr
  assert output.stdout == "ok\nerr\n", output.stdout
  let refused = test.run_xsh(ctx, r"""proc inspect(tag, closed) -> Result[Unit] { closed }
inspect(1, 3)?
""")?
  assert refused.success == false
  assert "err[check.type-mismatch]" in refused.stderr, refused.stderr
}

test test_full_inference_body_uses_a_process_handle { |ctx|
  let output = test.run_xsh(ctx, r"""proc stop(child, tag) { let _ = tag; child.cancel(kill_after: 0ms) }
proc spawned(tag) {
  let child = spawn run sleep 5 ?
  let _ = tag
  child.cancel(kill_after: 0ms, signal: "KILL")?
  child.cancel("TERM")
}
proc talk(tag) {
  let child = process.spawn_duplex(process.command_argv("cat", ["cat"]), 5s)?
  let _ = tag
  let sent = child.write_stdin(b"hi\n")?
  child.close_stdin()
  let line = child.read_stdout_line(100, timeout: 2s)?
  child.cancel()?
  {sent: sent, line: line}
}
let child = spawn run sleep 5 ?
stop(child, 1)?
spawned(1)?
let reply = talk(1)?
print ${reply.sent} ${reply.line == b"hi"}
""")?
  assert output.success, output.stderr
  assert output.stdout == "3 true\n", output.stdout
}

test test_full_inference_body_calls_a_local_annotated_callable { |ctx|
  let output = test.run_xsh(ctx, r"""pure double(v: Int) -> Int { v * 2 }
pure scale(v: Int, by: Int) -> Int { v * by }
pure go(tag) {
  let bump: pure(v: Int) -> Int = double
  let scaled: pure(v: Int, by: Int) -> Int = scale
  f"{tag}{bump(1)}{scaled(by: 5, v: 3)}"
}
pure half(v: UInt) -> Int { v / 2 }
pure halved(tag, v: Int) {
  let part: pure(v: UInt) -> Int = half
  let _ = tag
  part(v) + part(4)
}
print ${go("a")} ${halved(1, 6)}
""")?
  assert output.success, output.stderr
  assert output.stdout == "a215 5\n", output.stdout
  let refused = test.run_xsh(ctx, r"""pure half(v: UInt) -> Int { v / 2 }
pure halved(tag, v: Int) { let part: pure(v: UInt) -> Int = half; let _ = tag; part(v) }
let _ = halved(1, -6)
print "unreachable"
""")?
  assert refused.success == false
  assert refused.stdout == "", refused.stdout
  assert "expected UInt" in refused.stderr, refused.stderr
}

test test_full_inference_body_calls_an_embedded_library_function { |ctx|
  let output = test.run_xsh(ctx, r"""pure show(tag) { f"{tag}{tui.reset()}" }
proc words(tag, text) [error] { let _ = tag; process.argv_words(text)?.len() }
proc page(tag, text: Str) [error] { template.render(text, {name: tag})? }
print ${show("a") == f"a{tui.reset()}"} ${words(1, "a 'b c'")?} ${page("z", "hi {{ .name }}")?}
""")?
  assert output.success, output.stderr
  assert output.stdout == "true 2 hi z\n", output.stdout
  let root = test.temp_dir(ctx, "embedded-library-body")?
  fp"{root}/shown.xsh".write(r"""##! Shown.
## Doc.
export pure show(tag) { f"{tag}{tui.reset()}" }
## Doc.
export proc words(tag, text: Str) -> Result[Int, Error] { let _ = tag; Ok(process.argv_words(text)?.len()) }
""")
  let loaded = test.expect(ctx, r"""type Shown = module {
  export pure show(tag: Str) -> Str
  export proc words(tag: Int, text: Str) -> Result[Int, Error]
}
let shown = module.load(Path(args[0]))?.require(Shown)?
print ${shown.show("a") == f"a{tui.reset()}"} ${shown.words(1, "a b")?}
""", status: 0, args: [f"{root}/shown.xsh"])?
  assert loaded.stdout == "true 2\n", loaded.stdout
}

test test_full_inference_argument_reads_a_collection_literal_through_a_wider_annotation { |ctx|
  test.expect(
    ctx,
    r"""pure same(v) { v }
let items: Any = [1]
let none: Any = []
let nested: Any = [[]]
let maybe: List[Int]? = []
let either: Union[List[Int], List[Str]] = [2]
pure local() -> Any { let items: Any = [3]; same(items) }
pure empty() -> Bool { let items: List[Int]? = []; same(items) == null }
assert same(items) == [1] and same(none) == [] and same(nested) == [[]]
assert same(maybe) == [] and same(either) == [2]
assert local() == [3] and empty() == false
""",
    status: 0,
  )?
}

test test_full_inference_body_builds_a_map_with_an_inferred_key { |ctx|
  test.expect(
    ctx,
    r"""pure one(k) { {[k]: 1} }
pure pair(k, v) { {[k]: v} }
pure last(k) { {[k]: 1, [k]: 2} }
pure field(row) { {[row.name]: row} }
pure each(keys) { [{[k]: 1} for k in keys] }
assert one("a")["a"] == 1 and one(3)[3] == 1 and one(p"/a")[p"/a"] == 1
assert pair("a", 2)["a"] == 2 and pair(3, "x")[3] == "x"
assert last("a")["a"] == 2 and field({name: "b"}).len() == 1 and each(["c"])[0]["c"] == 1
""",
    status: 0,
  )?
  test.expect(
    ctx,
    r"""pure one(k) { {[k]: 1} }
let listed = one([1])
""",
    status: 2,
    stderr: ["[check.type-mismatch]", "script.xsh"],
  )?
}

test test_full_inference_capture_counts_the_steps_of_a_tempdir_scope { |ctx|
  test.expect(
    ctx,
    r"""proc after(x) {
  try {
    tempdir d { assert d.exists()? }
    let _ = x?
    1
  }
}
proc inside(x) { try { let value = tempdir d { let _ = d; x? }; value? } }
proc named(x, at: Path) { try { tempdir d at at { let _ = d; let _ = x? }; 2 } }
proc again(x) { retry [1ms] { tempdir d { let _ = d }; x? } }
let failed: Result[Int, Str] = Err("no")
assert after(Ok(1))? == 1 and inside(Ok(3))? == 3 and again(Ok(4))? == 4
assert named(Ok(1), fs.temp_sibling(p"/tmp/xsh-694")?)? == 2
assert (after(failed) is Err(_)) and (inside(failed) is Err(_))
""",
    status: 0,
  )?
}

test test_a_tempdir_scope_adds_its_removal_failure_to_the_enclosing_try { |ctx|
  test.expect(
    ctx,
    r"""error E1 = Bad(message: Str)
proc bad() -> Result[Int, E1] { Ok(1) }
proc joined() [fs, error] -> Result[Int] { try { let made = tempdir d { let _ = d; 1 }; let _ = made; bad()? } }
assert joined()? == 1
""",
    status: 0,
  )?
  test.expect(
    ctx,
    r"""error E1 = Bad(message: Str)
proc bad() -> Result[Int, E1] { Ok(1) }
proc narrow() [fs, error] -> Result[Int, E1] { try { let made = tempdir d { 1 }; let _ = made; bad()? } }
""",
    status: 2,
    stderr: ["[check.type-mismatch]", ":3:65\n", "expected E1, found Error"],
  )?
}

test test_full_inference_capture_iterates_a_literal_that_propagates { |ctx|
  test.expect(
    ctx,
    r"""error E1 = Bad(message: Str)
proc thru(x) { if x == "bad" { return Err(E1.Bad(message: "b")) }; Ok(x) }
proc many(x) { if x == "bad" { return Err(E1.Bad(message: "b")) }; Ok([x]) }
proc item(w) { try { for n in [thru(w)?] { print f"{n}" } } }
proc source(w) { try { for n in many(w) { print f"{n}" } } }
proc unwrapped(w) { try { for n in many(w)? { print f"{n}" } } }
proc comprehended(w) { try { [f"{n}" for n in [thru(w)?]] } }
proc piped(w) { try { [thru(w)?] |> each { |n| print f"{n}" } } }
proc again(w) { retry [1ms] { for n in [thru(w)?] { print f"{n}" } } }
item("a")?
source("b")?
unwrapped("c")?
piped("d")?
again("e")?
assert comprehended("f")? == ["f"]
assert (item("bad") is Err(_)) and (source("bad") is Err(_)) and (unwrapped("bad") is Err(_))
assert (comprehended("bad") is Err(_)) and (piped("bad") is Err(_)) and (again("bad") is Err(_))
""",
    status: 0,
    stdout: ["a\nb\nc\nd\ne\n"],
  )?
}
