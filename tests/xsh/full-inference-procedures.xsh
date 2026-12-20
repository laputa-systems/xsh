test test_full_inference_path_strip_prefix_on_an_annotated_local_of_a_generic_field { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Roots = {sysfs_root: Path, label: Str}
pure relative(roots, sysfs_path: Path) -> Bytes {
  let root: Path = roots.sysfs_root
  if let Ok(inside) = sysfs_path.strip_prefix(root) { inside.bytes() } else { sysfs_path.bytes() }
}
pure relative_annotated(roots: Roots, sysfs_path: Path) -> Bytes {
  let root: Path = roots.sysfs_root
  if let Ok(inside) = sysfs_path.strip_prefix(root) { inside.bytes() } else { sysfs_path.bytes() }
}
let roots: Roots = {sysfs_root: p"/sys", label: "sys"}
for candidate in [p"/sys/class/net", p"/dev/console"] {
  let inferred = relative(roots, candidate)
  let annotated = relative_annotated(roots, candidate)
  assert inferred == annotated
  print $inferred.len()
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "9\n12\n"
  for header in ["pure relative(roots, sysfs_path: Path)", "pure relative(roots: Roots, sysfs_path: Path)"] {
    test.expect(
      ctx,
      "type Roots = {sysfs_root: Str, label: Str}\n" + header + " -> Bytes {\n  let root: Path = roots.sysfs_root\n  if let Ok(inside) = sysfs_path.strip_prefix(root) { inside.bytes() } else { sysfs_path.bytes() }\n}\nlet roots: Roots = {sysfs_root: \"/sys\", label: \"sys\"}\nlet checked = relative(roots, p\"/sys/class\")\n",
      status: 2,
      stderr: ["[check.type-mismatch]"],
    )?
  }
}

test test_full_inference_result_local_returned_as_the_tail_of_a_result_unit_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""type Event = {action: Int}
proc inner(event: Event) [error] -> Result[Unit] {
  if event.action == 1 { return Err(error.failure("bad")) }
  Ok()
}
proc outer(event) [error] -> Result[Unit] {
  let result = inner(event)
  result
}
proc outer_annotated(event: Event) [error] -> Result[Unit] {
  let result = inner(event)
  result
}
proc show(label: Str, outcome: Result[Unit]) {
  match outcome {
    Ok(_) => { print f"{label} ok" }
    Err(failure) => { print f"{label} {failure.message}" }
  }
}
for action in [0, 1] {
  let event: Event = {action: action}
  show("inferred", outer(event))
  show("annotated", outer_annotated(event))
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "inferred ok\nannotated ok\ninferred bad\nannotated bad\n"
  test.expect(
    ctx,
    "type Event = {action: Int}\nproc outer(event: Event) [error] -> Result[Unit] {\n  let result = event.action\n  result\n}\n",
    status: 2,
    stderr: ["[check.ignored-result]"],
  )?
  test.expect(
    ctx,
    "type Event = {action: Int}\nproc outer(event) [error] -> Result[Unit] {\n  let result = event.action\n  result\n}\nlet event: Event = {action: 1}\nlet checked = outer(event)\n",
    status: 2,
    stderr: ["err["],
  )?
}

test test_full_inference_proc_checked_twice_keeps_one_method_family_per_call_site { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc visit(environment) [error, io] {
  for name in environment.keys() {
    let value = environment.get(name) ?? b""
    io.write_stderr(f"{name}={value.len()}\n")
  }
}
proc visit_annotated(environment: Map[Str, Bytes]) [error, io] {
  for name in environment.keys() {
    let value = environment.get(name) ?? b""
    io.write_stderr(f"{name}={value.len()}\n")
  }
}
let environment: Map[Str, Bytes] = {HOME: b"/root"}
visit(environment)
visit_annotated(environment)
""",
  )?
  assert output.success, output.stderr
  assert output.stderr == "HOME=5\nHOME=5\n"
  test.expect(
    ctx,
    "proc visit(environment) [error, io] {\n  for name in environment.keys() {\n    let value = environment.get(name) ?? b\"\"\n    io.write_stderr(f\"{name}={value.len()}\\n\")\n  }\n}\nvisit(\"text\")\n",
    status: 2,
    stderr: ["err["],
  )?
}

test test_full_inference_map_key_fixed_to_text_after_the_lookup_matches_its_annotated_twin { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure lookup(environment, key) -> Bytes {
  let value = environment.get(key) ?? b""
  bytes.concat([bytes.from_text(key), b"=", value])
}
pure lookup_annotated(environment: Map[Str, Bytes], key: Str) -> Bytes {
  let value = environment.get(key) ?? b""
  bytes.concat([bytes.from_text(key), b"=", value])
}
let environment: Map[Str, Bytes] = {HOME: b"/root"}
for key in ["HOME", "PATH"] {
  assert lookup(environment, key) == lookup_annotated(environment, key)
  print $lookup(environment, key).len()
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "10\n5\n"
  for key_type in ["UInt", "Int"] {
    test.expect(
      ctx,
      "pure lookup(environment, key) -> Bytes {\n  let value = environment.get(key) ?? b\"\"\n  bytes.concat([bytes.from_text(key), b\"=\", value])\n}\nlet environment: Map[" + key_type + ", Bytes] = {}\nlet found = lookup(environment, \"HOME\")\n",
      status: 2,
      stderr: ["err["],
    )?
  }
}

proc full_inference_procedure_modules(ctx: TestContext) [fs, error] -> Result[Path] {
  let modules = test.temp_dir(ctx, name: "full-inference-procedure-modules")?
  let fixture = fp"{ctx.file.parent()}/../fixtures/modules/full-inference-procedures/wrappers.xsh"
  fp"{modules}/wrappers.xsh".write(fixture.read_text()?)
  modules
}

test test_full_inference_null_data_returns_keep_exact_shapes { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure only_null() { null }
pure null_data() { {raw: null, items: [null], outcome: Ok(null)} }
proc null_task() { null }
proc data_task() { null_data() }
pure optional(flag: Bool) { if flag { null } else { "present" } }
let exact: Null = only_null()
let absent: Str? = only_null()
let data = null_data()
let task_value: Null = null_task()?
let task_data = data_task()?
assert exact == null
assert absent == null
assert task_value == null
assert data.raw == null
assert data.items == [null]
assert data.outcome == Ok(null)
assert task_data == data
assert optional(true) == null
assert optional(false) == "present"
print "null data preserved"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "null data preserved\n"
  test.expect(
    ctx,
    r"""type External = {raw: Str?}
pure only_null() { null }
let decoded: External = only_null()
""",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
}

test test_full_inference_private_and_imported_generic_procs_preserve_result_values { |ctx|
  let modules = full_inference_procedure_modules(ctx)?
  let output = test.run_xsh(
    ctx,
    r"""use wrappers as imported
proc private_wrap(value) { value }
let private_integer = private_wrap(42)?
let private_text = private_wrap("private")?
let imported_integer = imported.wrap(7)?
let imported_text = imported.wrap("imported")?
let nested: Result[Int] = imported.wrap(Ok(7))?
let error_payload: Result[Int, Str] = imported.wrap(Err("kept"))?
assert private_integer == 42
assert private_text == "private"
assert imported_integer == 7
assert imported_text == "imported"
assert nested == Ok(7)
assert error_payload == Err("kept")
print $private_integer
print $private_text
print $imported_integer
print $imported_text
print "nested result preserved"
print "error payload preserved"
""",
    env: {XSH_MODULE_PATH: modules},
  )?
  assert output.success, output.stderr
  assert output.stdout == "42\nprivate\n7\nimported\nnested result preserved\nerror payload preserved\n"
}

test test_full_inference_finite_io_callback_passes_through_generic_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc report(value: Str) [io] -> Str {
  print $value
  return value
}
proc apply(callback, value) [io] {
  callback(value)
}
let result = apply(report, "ground helper")?
assert result == "ground helper"
print $result
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "ground helper\nground helper\n"
}

test test_full_inference_explicit_empty_effect_bound_rejects_io_callback { |ctx|
  test.expect(
    ctx,
    r"""proc report(value: Str) [io] -> Str {
  print $value
  return value
}
proc deny(callback, value) [] {
  callback(value)
}
let result = deny(report, "forbidden")?
""",
    status: 2,
    stderr: ["[check.effect-violation]"],
  )?
}

test test_full_inference_proc_mutable_capture_remains_monomorphic { |ctx|
  test.expect(
    ctx,
    r"""var captured = [1]
proc remember(value) {
  captured = captured.push(value)
  value
}
let integer = remember(42)?
let text = remember("demo")?
""",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
}

test test_full_inference_proc_immutable_prefix_preserves_the_tail_type { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc copy(value) [] {
  let copied = value
  copied
}
proc copy_integer(value: Int) [] -> Result[Int] {
  let copied = value
  copied
}
let inferred_integer = copy(42)?
let grounded_integer = copy_integer(42)?
let inferred_text = copy("demo")?
assert inferred_integer == 42
assert grounded_integer == 42
assert inferred_text == "demo"
print $inferred_integer
print $grounded_integer
print $inferred_text
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "42\n42\ndemo\n"
}

test test_full_inference_proc_branches_keep_one_int_or_str_result { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc mark(label: Str) [io] -> Bool {
  print $label
  return true
}
proc choose(flag, left, right) [io] {
  if flag {
    let selected = mark("left branch")
    left
  } else {
    let selected = mark("right branch")
    right
  }
}
proc choose_integer(flag: Bool, left: Int, right: Int) [io] -> Result[Int] {
  if flag {
    let selected = mark("left branch")
    left
  } else {
    let selected = mark("right branch")
    right
  }
}
proc choose_text(flag: Bool, left: Str, right: Str) [io] -> Result[Str] {
  if flag {
    let selected = mark("left branch")
    left
  } else {
    let selected = mark("right branch")
    right
  }
}
let inferred_integer = choose(true, 42, 7)?
let grounded_integer = choose_integer(true, 42, 7)?
let inferred_text = choose(false, "left", "right")?
let grounded_text = choose_text(false, "left", "right")?
assert inferred_integer == 42
assert grounded_integer == 42
assert inferred_text == "right"
assert grounded_text == "right"
print $inferred_integer
print $grounded_integer
print $inferred_text
print $grounded_text
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "left branch\nleft branch\nright branch\nright branch\n42\n42\nright\nright\n"
}

test test_full_inference_generic_statement_only_proc_returns_unit { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc announce(value) [io] {
  print $value
}
proc announce_integer(value: Int) [io] -> Result[Unit] {
  print $value
}
proc announce_text(value: Str) [io] -> Result[Unit] {
  print $value
}
let _ = announce(42)?
let _ = announce("demo")?
let _ = announce_integer(42)?
let _ = announce_text("demo")?
print "complete"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "42\ndemo\n42\ndemo\ncomplete\n"
}

test test_full_inference_inferred_effect_callback_passes_through_an_inferred_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc greet() { print "hello" }
proc relay(callback) { callback() }
proc run_relay() { relay(greet)? }
proc nested() { run_relay()? }
nested()?
let kept = run_relay
print "done"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "hello\ndone\n"
}

test test_full_inference_inferred_callback_effects_reach_the_caller_bound { |ctx|
  test.expect(
    ctx,
    r"""proc stamp() { let moment = time.now(); print $moment }
proc relay(callback) { callback() }
proc bounded() [error] { relay(stamp)? }
bounded()?
""",
    status: 2,
    stderr: ["[check.effect-violation]", "`time`"],
  )?
  test.expect(
    ctx,
    r"""proc stamp() { let moment = time.now(); print $moment }
proc relay(callback) { callback() }
proc inferred() { relay(stamp)? }
proc bounded() [error] { inferred()? }
bounded()?
""",
    status: 2,
    stderr: ["[check.effect-violation]", "`time`"],
  )?
}

test test_full_inference_statement_callback_calls_propagate_through_a_generic_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc show(value) { print $value }
proc twice(callback, value) { callback(value); callback(value) }
proc each_item(items, callback) { for item in items { callback(item) } }
proc guarded(callback, flag) { if flag { callback(1) }; 7 }
twice(show, 3)?
twice(show, "text")?
each_item([1, 2], show)?
let kept = guarded(show, true)?
assert kept == 7
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "3\n3\ntext\ntext\n1\n2\n1\n"
}

test test_full_inference_statement_callback_failure_joins_the_proc_error { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc fail(value) -> Result[Unit, Str] { return Err("failed: " + value) }
proc attempt(callback, value) { callback(value); 1 }
match attempt(fail, "now") {
  Err(message) => { print $message }
  Ok(_) => { print "unexpected" }
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "failed: now\n"
}

test test_full_inference_statement_callback_keeps_discard_and_effect_rules { |ctx|
  test.expect(
    ctx,
    "proc relay(callback) { callback(); 1 }\nproc value() { 5 }\nrelay(value)?\n",
    status: 2,
    stderr: ["[check.callable-mismatch]", "Unit"],
  )?
  test.expect(
    ctx,
    "proc relay(callback) [] { callback(); 1 }\n",
    status: 2,
    stderr: ["[check.effect-violation]", "`error`"],
  )?
  test.expect(
    ctx,
    "proc stamp() { let moment = time.now(); print $moment }\nproc relay(callback) { callback(); 1 }\nproc bounded() [error] { relay(stamp)? }\n",
    status: 2,
    stderr: ["[check.effect-violation]", "`time`"],
  )?
}

test test_full_inference_pure_statement_callback_requires_a_unit_result { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure ignore(value) -> Unit { let _ = value }
pure sweep(items, callback) { for item in items { callback(item) }; items.len() }
pure pair(callback, value) { callback(value); callback(value); 2 }
assert sweep([1, 2, 3], ignore) == 3
assert pair(ignore, "text") == 2
print "swept"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "swept\n"
  test.expect(
    ctx,
    "pure sweep(items, callback) { for item in items { callback(item) }; 1 }\npure keep(value) { value }\nlet rejected = sweep([1], keep)\n",
    status: 2,
    stderr: ["[check.callable-mismatch]", "Unit"],
  )?
}

test test_full_inference_authored_ok_and_err_join_in_a_generic_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc branch(flag, value) { if flag { Ok(value) } else { Err("declined") } }
proc early(flag, value) {
  if flag { return Err("early") }
  return Ok(value)
}
proc counted(flag, value) {
  if flag { return Ok(value) }
  Err(7)
}
match branch(true, 1) { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
match branch(false, "text") { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
match early(true, 1.5) { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
match early(false, 1.5) { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
match counted(false, "kept") { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "1\ndeclined\nearly\n1.5\n7\n"
  test.expect(
    ctx,
    "proc branch(flag, value) -> Result[Int, Error] { if flag { Ok(1) } else { Err(\"declined\") } }\n",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
}

test test_full_inference_only_proc_completions_convert_error_payloads { |ctx|
  for source in [
    "pure branch(flag, value: Int) { if flag { Ok(value) } else { Err(\"declined\") } }\nlet outcome = branch(false, 1)\n",
    "pure branch(flag, value) { if flag { Ok(value) } else { Err(\"declined\") } }\nlet outcome = branch(false, 1)\n",
    "pure branch(flag, value: Int) { if flag { Ok(value) } else { Err(7) } }\nlet outcome = branch(false, 1)\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["[check.type-mismatch]"])?
  }
  test.expect(
    ctx,
    "proc local(flag) { let outcome = if flag { Ok(1) } else { Err(\"declined\") }\n print \"unreachable\" }\nlocal(true)?\n",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
  let output = test.run_xsh(
    ctx,
    r"""error Failure = Lost(message: Str)
pure sorted(flag, value: Int) { if flag { Ok(value) } else { Err(Failure.Lost("lost")) } }
proc converted(flag, value) { if flag { Ok(value) } else { Err("declined") } }
match sorted(false, 1) { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
match converted(false, 1) { Ok(value) => { print $value }
  Err(error) => { print $error.message } }
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "lost\ndeclined\n"
}

test test_full_inference_ground_proc_returns_a_generic_callee_application_result { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc relay(callback) {
  let value = callback("input")?
  value
}
proc echo(text: Str) -> Result[Str] { text }
proc ground() { relay(echo) }
let result = ground()?
assert result == "input"
print $result
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "input\n"
}

test test_full_inference_pure_effect_rejection_reports_one_diagnostic { |ctx|
  let cases = [
    {name: "inferred proc", source: "proc log(value: Str) { print $value }\npure relay(value: Str) { log(value) }\n"},
    {name: "inferred proc from a generic caller", source: "proc log(value: Str) { print $value }\npure relay(value) { log(value) }\n"},
    {name: "generic inferred proc", source: "proc log(value) { print $value }\npure relay(value: Str) { log(value) }\n"},
    {name: "inferred stream", source: "stream numbers(items: List[Int]) { for item in items { yield item } }\npure relay(items: List[Int]) { numbers(items) }\n"},
    {name: "alias of a proc", source: "proc log(value: Str) { print $value }\nlet alias = log\npure relay(value: Str) { alias(value) }\n"},
  ]
  for {name, source} in cases {
    let output = test.run_xsh(ctx, source)?
    assert output.success == false, name
    assert "err[check.pure-effect]" in output.stderr, f"{name}: {output.stderr}"
    assert output.stderr.split("err[").len() == 2, f"{name}: {output.stderr}"
  }
}

test test_full_inference_generic_proc_may_exit_the_script { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc require_name(kind, name: Str) [io, process] {
  if name == "" {
    eprint f"missing name for {kind}"
    exit 2
  }
  print f"{kind}: {name}"
}
proc finish(kind) [io, process] {
  print f"finishing {kind}"
  exit 3
}
require_name("user", "root")
require_name(7, "ok")
finish("last")
print "not reached"
""",
  )?
  assert output.status == 3, output.stderr
  assert output.stdout == "user: root\n7: ok\nfinishing last\n", output.stdout
}

test test_full_inference_generic_proc_exit_reports_its_status_from_a_branch { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc require_name(kind, name: Str) [io, process] {
  if name == "" {
    eprint f"missing name for {kind}"
    exit 2
  }
  print f"{kind}: {name}"
}
require_name("user", "root")
require_name(7, "")
print "not reached"
""",
  )?
  assert output.status == 2, output.stderr
  assert output.stdout == "user: root\n", output.stdout
  assert "missing name for 7" in output.stderr, output.stderr
}

test test_full_inference_generic_proc_exits_from_a_branch_or_match_arm_tail { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc report(kind, name: Str) [io, process] {
  if name == "" { exit 4 } else { print f"{kind}: {name}" }
}
proc load(kind, name: Str) [fs, io, process] {
  match fp"{name}".read_text() {
    Ok(text) => { print f"{kind}: loaded" }
    Err(failure) => { exit 5 }
  }
}
report("first", "ready")
load("second", "/etc/hosts")
load("third", "/nonexistent-xsh-path")
print "not reached"
""",
  )?
  assert output.status == 5, output.stderr
  assert output.stdout == "first: ready\nsecond: loaded\n", output.stdout
}

test test_full_inference_proc_ending_in_a_returning_loop_has_no_unit_completion { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc spin(limit: Int) {
  var count = 0
  loop {
    count += 1
    if count > limit { return count }
  }
}
proc scan(limit: Int) {
  var at = 0
  while true {
    at += 2
    if at > limit { return at }
  }
}
let first = spin(3)?
let second = scan(5)?
print $first
print $second
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "4\n6\n"
}

test test_full_inference_proc_with_a_breaking_loop_still_completes_with_unit { |ctx|
  test.expect(
    ctx,
    r"""proc spin(limit: Int) {
  var count = 0
  loop {
    count += 1
    if count > limit { return count }
    break when count > 10
  }
}
let first = spin(3)?
""",
    status: 2,
    stderr: ["[check.type-mismatch]", "completions of proc `spin`"],
  )?
}

test test_full_inference_result_bool_condition_propagates_in_a_generic_proc { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc probe(marker, target: Path) [fs, io, error] {
  if target.exists() { print $marker } else { print "missing" }
  while target.is_dir() { return 1 }
  0
}
let first = probe("here", p"/")?
let second = probe(7, p"/etc/hosts")?
assert first == 1 and second == 0
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "here\n7\n"
}

test test_full_inference_failed_condition_propagates_from_a_generic_proc { |ctx|
  test.expect(
    ctx,
    r"""proc probe(marker, target: Path) [fs, io, error] {
  if target.is_dir() { print $marker }
  0
}
let missing = probe("here", p"/nonexistent-xsh-path")?
""",
    status: 3,
    stderr: ["fs-metadata"],
  )?
}

test test_full_inference_generic_proc_with_a_value_return_may_end_in_exit { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc number(option, text: Str) -> Int {
  return 7 when text == "ok"
  eprint f"bad ({option})"
  exit 6
}
let good = number("flag", "ok")
print $good
let bad = number("flag", "no")
print "not reached"
""",
  )?
  assert output.status == 6, output.stderr
  assert output.stdout == "7\n", output.stdout
  assert "bad (flag)" in output.stderr, output.stderr
}

test test_full_inference_generic_proc_builds_a_process_command_from_literals { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc announce(label, word: Str) [process, error, io] {
  let status = process.run(process.command_argv("/bin/sh", ["sh", "-c", "echo $GREETING $0", word], env: {GREETING: "hello"}))?
  print $status.ok
  print $label
}
announce(1, "world")?
announce("tag", "again")?
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "hello world\ntrue\n1\nhello again\ntrue\ntag\n", output.stdout
}

test test_full_inference_generic_value_proc_ends_a_branch_in_exit { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc number(label, text: Str) -> Int {
  if let Ok(parsed) = text.parse_int() {
    if parsed < 0 {
      eprint f"negative {label}"
      exit 4
    }
    parsed
  } else {
    eprint f"invalid {label}"
    exit 5
  }
}
let good = number("count", "12")
print $good
let bad = number("count", "x")
print "not reached"
""",
  )?
  assert output.status == 5, output.stderr
  assert output.stdout == "12\n", output.stdout
  assert "invalid count" in output.stderr, output.stderr
}

test test_inferred_proc_forwards_its_callee_index_validation_beside_its_own { |ctx|
  let inferred = test.run_xsh(
    ctx,
    r"""proc first(items) {
  let value = items[0]
  print $value
}
proc relay(items) {
  let ignored = items[1]
  first(items)
}
relay([7, 8])
relay(["a", "b"])
""",
  )?
  let annotated = test.run_xsh(
    ctx,
    r"""proc first(items) {
  let value = items[0]
  print $value
}
proc relay(items: List[Int]) {
  let ignored = items[1]
  first(items)
}
relay([7, 8])
""",
  )?
  assert inferred.success, inferred.stderr
  assert annotated.success, annotated.stderr
  assert inferred.stdout == "7\na\n"
  assert annotated.stdout == "7\n"
}

test test_full_inference_empty_completion_branches_match_their_annotated_twins { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc quiet(flag, value) [process, error] {
  if flag {
  } else {
    print $value
  }
}
proc quiet_annotated(flag: Bool, value: Str) [process, error] {
  if flag {
  } else {
    print $value
  }
}
proc settle(outcome) [process, error] {
  match outcome {
    Ok(_) => {}
    Err(failure) => {
      print f"failed: {failure}"
    }
  }
}
proc settle_annotated(outcome: Result[Int, Str]) [process, error] {
  match outcome {
    Ok(_) => {}
    Err(failure) => {
      print f"failed: {failure}"
    }
  }
}
let good: Result[Int, Str] = Ok(1)
let bad: Result[Int, Str] = Err("bad")
quiet(true, "skipped")?
quiet(false, "shown")?
quiet_annotated(true, "skipped")?
quiet_annotated(false, "shown")?
settle(good)?
settle(bad)?
settle_annotated(good)?
settle_annotated(bad)?
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "shown\nshown\nfailed: bad\nfailed: bad\n"
  test.expect(
    ctx,
    "proc mixed(value) { if value == 1 { } else { 2 } }\nlet rejected = mixed(1)?\n",
    status: 2,
    stderr: ["[check.type-mismatch]", "`Int` and `Unit`"],
  )?
}

test test_full_inference_loop_transfer_fallback_handlers_match_their_annotated_twins { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""pure half(value: Int) -> Result[Int, Str] { if value % 2 == 0 { Ok(value / 2) } else { Err("odd") } }
proc skipping(items) [process, error] {
  for item in items {
    let halved = half(item) ?? { |_|
      continue
    }
    print $halved
  }
}
proc skipping_annotated(items: List[Int]) [process, error] {
  for item in items {
    let halved = half(item) ?? { |_|
      continue
    }
    print $halved
  }
}
proc stopping(items) [process, error] {
  for item in items {
    let halved = half(item) ?? { |_|
      break
    }
    print $halved
  }
}
proc stopping_annotated(items: List[Int]) [process, error] {
  for item in items {
    let halved = half(item) ?? { |_|
      break
    }
    print $halved
  }
}
skipping([4, 3, 8])?
skipping_annotated([4, 3, 8])?
stopping([4, 3, 8])?
stopping_annotated([4, 3, 8])?
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "2\n4\n2\n4\n2\n2\n"
  test.expect(
    ctx,
    "pure half(value: Int) -> Result[Int, Str] { Ok(value) }\nproc outside(item) [process, error] {\n  let halved = half(item) ?? { |_|\n    continue\n  }\n  print $halved\n}\n",
    status: 2,
    stderr: ["[check.loop-control]"],
  )?
}

test test_full_inference_spawned_command_words_match_their_annotated_twins { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc launch(word, flags) [process, env, error] -> Result[Status, Error] {
  let handle = spawn run $word @flags ?
  wait handle
}
proc launch_annotated(word: Str, flags: List[Str]) [process, env, error] -> Result[Status, Error] {
  let handle = spawn run $word @flags ?
  wait handle
}
let inferred = launch("true", ["unused"])?
let annotated = launch_annotated("true", ["unused"])?
assert inferred.ok
assert annotated.ok
print "launched"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "launched\n"
  test.expect(
    ctx,
    "proc launch(word) [process, env, error] -> Result[Status, Error] {\n  let handle = spawn run $word ?\n  wait handle\n}\nlet rejected = launch({a: 1})?\n",
    status: 2,
    stderr: ["[check.type-mismatch]", "command argument"],
  )?
}

test test_full_inference_union_parameter_selects_the_member_with_the_argument_shape { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""proc run_it(event_env, node_name) [fs, process, env, error] -> Result[Status, Error] {
  let environment = event_env.set("MDEV", node_name)
  process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", p"true", p"sh"], env: environment))
}
proc run_annotated(event_env: Map[Str, Bytes], node_name: Bytes) [fs, process, env, error] -> Result[Status, Error] {
  let environment = event_env.set("MDEV", node_name)
  process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", p"true", p"sh"], env: environment))
}
let base: Map[Str, Bytes] = {}
let inferred = run_it(base, b"node")?
let annotated = run_annotated(base, b"node")?
assert inferred.ok
assert annotated.ok
print "ran"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "ran\n"
  test.expect(
    ctx,
    "proc run_it(event_env, node_name) [fs, process, env, error] -> Result[Status, Error] {\n  let items = event_env.set(\"MDEV\", node_name)\n  process.run(process.command_argv(p\"/bin/sh\", [p\"/bin/sh\", p\"-c\", p\"true\", p\"sh\"], env: [items]))\n}\n",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
}

test test_generic_match_completes_failure_arm_from_result_join { |ctx|
  let source = r"""error WireError = Truncated
error MessageError = Wire(error: WireError)
pure lift_result(result) {
  match result {
    Ok(v) => Ok(v),
    Err(e) => Err(MessageError.Wire(error: e))
  }
}
let a: Result[Int, WireError] = Ok(42)
let b: Result[Str, WireError] = Ok("yes")
let x: Result[Int, Error] = lift_result(a)
let y: Result[Str, Error] = lift_result(b)
assert x is Ok(42)
assert y is Ok("yes")
let failed: Result[Int, WireError] = Err(WireError.Truncated())
assert lift_result(failed) is Err(_)
"""
  test.expect(ctx, source, status: 0)?
  for rejected in [
    "let narrow: Result[Int, MessageError] = lift_result(a)",
    "let wrong: Result[Str, Error] = lift_result(a)",
  ] {
    test.expect(ctx, source + rejected, status: 2, stderr: ["[check.type-mismatch]"])?
  }
}

test test_generic_failure_join_respects_concrete_error_returns { |ctx|
  test.expect(
    ctx,
    r"""error Failure = Missing
pure select_value(ok: Bool, value) {
  if ok { Ok(value) } else { Err(Failure.Missing()) }
}
let a: Result[Int, Error] = select_value(true, 43)
let b: Result[Str, Error] = select_value(false, "other")
assert a is Ok(43)
assert b is Err(_)
pure precise(ok: Bool, value) {
  if ! ok { return Err(Failure.Missing()) }
  value
}
let result: Result[Int, Failure] = precise(false, 12)
assert result is Err(_)
""",
    status: 0,
  )?
}
