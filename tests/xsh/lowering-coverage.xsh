test test_root_resource_scopes_preserve_typed_boolean_producers { |ctx|
  let output = test.expect(
    ctx,
    r"""let ready: Bool = true
assert ready
tempdir site {
  let waiting: Bool = false
  assert ! waiting
  with root = fs.open_root(site)? {
    let active: Bool = true
    assert active
    print "active"
  }
  print "released"
}
""",
    status: 0,
  )?
  assert output.stdout == "active\nreleased\n"
}

test test_top_level_record_bindings_feed_generic_calls { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(value) { value }
let {text} = {text: "ready"}
assert identity(text) == "ready"
print $text
""",
    status: 0,
  )?
  assert output.stdout == "ready\n"
}

test test_top_level_guard_bindings_authenticate_scalar_optional_and_record_values { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(value) { value }
pure append(items: List[Int], row) -> List[Int] { items.push(row.value) }
guard let row = Ok({value: 2}) else { exit 3 }
assert append([1], row) == [1, 2]
guard let text = Ok("ready") else { exit 3 }
assert identity(text) == "ready"
let raw: Str? = "optional"
guard let value = raw else { exit 3 }
assert identity(value) == "optional"
guard let {nested: {name}} = Ok({nested: {name: "nested"}}) else { exit 3 }
assert identity(name) == "nested"
guard let _ = Ok(null) else { exit 3 }
print $text $value $name
""",
    status: 0,
  )?
  assert output.stdout == "ready optional nested\n"
}

test test_registered_calls_lower_named_entries_through_checked_bindings { |ctx|
  let root = test.temp_dir(ctx, name: "lowering-registered")?
  let output = test.expect(
    ctx,
    r"""let root = fp"{args[0]}"
let parsed = Path.parse_bytes(bytes: b"/tmp/parsed")?
print parsed.display()
fp"{root}/a.txt".write(data: b"a")?
fp"{root}/b.txt".write_atomic(data: b"b")?
fp"{root}/sub".mkdir(false)?
fp"{root}/sub/c.txt".write(data: b"c")?
let files = fs.files(path: root, hidden: false)?.collect()
let walked = fs.walk(hidden: false, path: root)?.collect()
print f"{files.len()} {walked.len()}"
archive.create(root: root, dest: fp"{root}/out.tar", entries: [p"a.txt"], format: .Tar, collision: .Replace)?
print f"{archive.list(fp"{root}/out.tar", .Tar)?.collect().len()}"
let found = mime.lookup_ext(ext: "txt")
print ${found != null}
let command = process.command_argv(argv: ["true"], target: "true")
print process.run(command)?.exited_with(0)
proc nested(base: Path) {
  print Path.parse_bytes(bytes: b"/tmp/nested")?.display()
  fp"{base}/d.txt".write(data: b"d")?
  print f"{fs.files(path: base)?.collect().len()}"
}
nested(root)
""",
    status: 0,
    args: [root],
  )?
  assert output.stdout == """/tmp/parsed
3 5
1
true
true
/tmp/nested
5
"""
}

test test_environment_path_views_lower_named_entries_and_bound_receivers { |ctx|
  let output = test.expect(
    ctx,
    r"""env.PATH.append(path: p"/opt/probe-a")?
let entries = env.PATH
entries.prepend(path: p"/opt/probe-b")?
print env.PATH.pop()?.display()
print ${p"/opt/probe-b" in env.PATH}
""",
    status: 0,
  )?
  assert output.stdout == """/opt/probe-a
true
"""
}

test test_user_module_calls_lower_named_and_defaulted_entries { |ctx|
  let root = test.temp_dir(ctx, name: "lowering-module")?
  fp"{root}/helper.xsh".write_atomic(r"""##! Helper module for named argument lowering.

## Multiplies a value.
export pure scale(value: Int, by: Int = 2) -> Int { value * by }
## Counts a table.
export pure count(table: Map[Int] = {a: 1, b: 2}, extra: Int = 0) -> Int { table.len() + extra }
""")
  let output = test.expect(
    ctx,
    r"""use helper
print f"{helper.scale(by: 5, value: 3)} {helper.scale(3, by: 4)} {helper.scale(value: 3)}"
print f"{helper.count(extra: 1)} {helper.count(table: {z: 1})}"
proc nested() {
  let options = {value: 2}
  print f"{helper.scale(...options)}"
}
nested()
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == """15 12 6
3 1
4
"""
}

test test_imported_procedures_can_share_path_method_names { |ctx|
  let root = test.temp_dir(ctx, name: "lowering-path-names")?
  for name in [
    "write", "write_atomic", "mkdir", "remove", "chmod", "read_text",
    "read_bytes", "exists", "executable", "du", "metadata", "readlink", "resolve",
  ] {
    fp"{root}/helper.xsh".write(f"""##! Imported procedure with a shared method name.

## Returns the supplied value.
export proc {name}(value: Str = "default") -> Str {{ value }}
""")
    let output = test.expect(
      ctx,
      f"""use helper
print helper.{name}()
proc nested() {{
  print helper.{name}(value: "named")
}}
nested()
""",
      status: 0,
      env: {XSH_MODULE_PATH: root},
    )?
    assert output.stdout == "default\nnamed\n", f"{name}: {output.stdout}"
  }
}

test test_top_level_guard_bindings_publish_success_values { |ctx|
  let output = test.expect(
    ctx,
    r"""type Build = {jobs: Int, target: Str}
type Config = {root: Str, build: Build}
proc config(ok: Bool) [error] -> Result[Config] {
  if !ok { error.fail("missing")? }
  Ok({root: "src", build: {jobs: 3, target: "native"}})
}
guard let {root, build: {jobs, target: target_name, ..}, ..} = config(true) else {
  exit 3
}
print f"{root} {jobs} {target_name}"
guard let missing = config(false) else { |failure|
  print f"fallback {failure.message}"
  exit 4
}
print "unreachable ${missing.root}"
""",
    status: 4,
  )?
  assert output.stdout == """src 3 native
fallback missing
"""
}

# Top-level slots take the checker's binding type: a stream run binding is a
# Stream, so a signal hook's root snapshot can read it.
test test_signal_hooks_read_top_level_stream_run_bindings { |ctx|
  let output = test.expect(
    ctx,
    r"""let rows = run.stream --text printf "a\nb\n" ?
on USR1 [process, error] {
  print rows.collect().len()
  exit 0
}
run sh -c r"kill -USR1 $PPID; sleep 1" ?
""",
    status: 0,
  )?
  assert output.stdout == "2\n"
}

test test_map_parameter_defaults_encode_map_keys { |ctx|
  let output = test.expect(
    ctx,
    r"""pure size(table: Map[Int] = {["first"]: 1, second: 2}) -> Int { table.len() }
print ${size()}
""",
    status: 0,
  )?
  assert output.stdout == """2
"""
}

test test_members_without_a_checked_type_are_checker_errors { |ctx|
  # Each of these used to check as Unknown or Any, then failed preparation
  # with an internal encode error or ran into a runtime type error.
  for case in [
    {
      source: "let flag = false\nlet value = flag.upper()",
      code: "check.unknown-method",
    },
    {
      source: "enum Level { Low, High }\nlet level = Low\nlet value = level.upper()",
      code: "check.unknown-method",
    },
    {
      source: "let value = null.upper()",
      code: "check.unknown-method",
    },
    {
      source: "pure pick(flag: Bool) -> Str? {\n  if flag { \"x\" } else { null }\n}\nlet value = pick(false).upper()",
      code: "check.optional-method",
    },
    {
      source: "let value = p\"a/b\".missing",
      code: "check.unknown-field",
    },
    {
      source: "let value = rx\"a\".missing",
      code: "check.unknown-field",
    },
    {
      source: "error Failure = Bad(message: Str)\nlet failure = Failure.Bad(message: \"m\")\nlet value = failure.missing",
      code: "check.unknown-field",
    },
    {
      source: "let maybe: Int? = 3\nlet value = maybe?.missing",
      code: "check.field-access",
    },
    {
      source: "let value = fs.cwd",
      code: "check.module-member",
    },
    {
      source: "let value = fs.no_such_function",
      code: "check.module-member",
    },
    {
      source: "let value = system",
      code: "check.module-member",
    },
    {
      source: "let value = 99999999999999999999",
      code: "check.int-literal",
    },
    {
      source: "run echo @missing_words",
      code: "check.unresolved-name",
    },
    {
      source: "let raw = json.decode(\"1.25\")?.require(Any)?\nlet value = raw.format(precision: 2)",
      code: "check.dynamic-boundary",
    },
    {
      source: "pure helper(x: Int) -> Int { x }\nproc body() -> Int {\n  var total = 0\n  for helper in [{[1]: \"a\"}] {\n    total = helper(2)\n  }\n  total\n}\nlet value = body()",
      code: "check.call-target",
    },
    {
      source: "let value = 18446744073709551616ms",
      code: "check.duration-literal",
    },
    {
      source: "pure pick(flag: Bool) -> Int {\n  if flag {\n    1\n  } else {\n    let unused = 2\n  }\n}\nlet value = pick(false)",
      code: "check.type-mismatch",
    },
    {
      source: "pure pick(flag: Bool) -> Int {\n  match flag {\n    true => { 1 }\n    false => {}\n  }\n}\nlet value = pick(false)",
      code: "check.type-mismatch",
    },
  ] {
    let output = test.run_script(ctx, case.source + "\nprint ran\n")?
    assert ! output.success, case.source
    assert case.code in output.stderr, output.stderr
    assert "compact.indexed-build" not in output.stderr, output.stderr
    assert output.stdout == "", case.source
  }
}

test test_nested_declarations_are_checker_errors { |ctx|
  for declaration in [
    "use json",
    "export let shared = 3",
    "error Failure = Bad(message: Str)",
    "stream items() -> Stream[Int] { yield 1 }",
    "stream items(value) { yield value }",
    "type Point = {x: Int}",
    "enum Level { Low, High }",
    "pure helper() -> Int { 1 }",
    "proc step() -> Int { 1 }",
  ] {
    for lines in [
      ["proc body() -> Int {", "  " + declaration, "  7", "}", r"print ${body()}"],
      ["if true {", "  " + declaration, "}", "print done"],
    ] {
      let source = lines.join("\n") + "\n"
      let output = test.run_script(ctx, source)?
      assert ! output.success, source
      assert "check.nested-declaration" in output.stderr, output.stderr
      assert "compact.indexed-build" not in output.stderr, output.stderr
    }
  }

  let local = test.expect(
    ctx,
    r"""proc body() -> Int {
  const limit = 7
  limit
}
print ${body()}
""",
    status: 0,
  )?
  assert local.stdout == "7\n"
}

test test_top_level_collect_feeds_a_named_native_list_argument_under_propagation { |ctx|
  let output = test.run_script(
    ctx,
    r"""let paths = collect { for dir in [fp"/", fp"/xsh-84-missing"] { if dir.exists()? { yield dir } } }
let _ = linux.run_in_namespaces(process.command_argv("/bin/sh", ["sh", "-c", ":"]), join: paths)?
""",
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_null_safe_method_call_lowers_a_local_read_argument { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc source() -> Result[Str, Str] { Ok("x") }
proc demo() -> Result[Str, Str] {
  let body = "abc"
  let invalid = source()?.replace(body, with: f"{body}\n")
  Ok(invalid)
}
let _ = demo()?
print ok
""",
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_loop_local_string_var_rewritten_before_a_scalar_predicate_keeps_its_slot_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""for line in ["a", "b"] {
  var verdict = "failed"
  for _ in range(3) {
    if verdict == "failed" {
      verdict = "replayed"
    }
  }
  match verdict {
    "replayed" => print f"{line} replayed"
    else => print f"{line} kept"
  }
}
""",
    status: 0,
    stdout: ["a replayed\nb replayed\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_loop_local_string_var_rewritten_from_a_method_on_itself_keeps_its_slot_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""let sides = ["a", " bc "]
for _ in range(2) {
  var value = sides[1].trim()
  if value.starts_with("b") {
    value = value.byte_slice(1, 2)
  }
  var shout = " a b "
  for _ in range(3) {
    shout = shout.trim().upper() + shout.byte_slice(0, 1)
    if shout.starts_with("A") {
      print f"{value} {shout}"
    }
  }
}
""",
    status: 0,
    stdout: ["c A B \nc A BA\nc A BAA\nc A B \nc A BA\nc A BAA\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_loop_local_string_var_appended_with_a_compound_write_keeps_its_slot_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""for part in ["a", "b"] {
  var seen = ""
  var trail = "x"
  for _ in range(3) {
    seen += part
    trail += "-" + seen
    if seen == "aaa" {
      print f"{seen} {trail}"
    }
  }
  if trail.starts_with("x-") and seen.ends_with("a") {
    print "tail"
  }
}
""",
    status: 0,
    stdout: ["aaa x-a-aa-aaa\ntail\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_loop_local_optional_index_narrowed_for_an_indexed_write_keeps_its_slot_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""var groups: List[Int] = [10, 20]
for row in [20, 30] {
  var matched: Int? = null
  for i in range(groups.len()) {
    if matched == null and groups[i] == row {
      matched = i
    }
  }
  if matched != null {
    groups[matched] = row + 1
  }
}
print f"{groups[0]} {groups[1]}"
""",
    status: 0,
    stdout: ["10 21\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_top_level_early_exit_guard_narrows_an_immutable_optional_for_later_steps { |ctx|
  let output = test.expect(
    ctx,
    r"""let label: Str? = "kept"
if label == null {
  exit 2
}
let shown = fp"{label ?? "none"}"
print shown.display()
let upper = label ?? ""
print upper.trim()
""",
    status: 0,
    stdout: ["kept\nkept\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_top_level_early_exit_guard_narrows_a_rewritten_var_for_later_steps { |ctx|
  let output = test.expect(
    ctx,
    r"""var dir: Str? = null
var expecting: Str? = null
for arg in ["--keep", "5", "logs"] {
  if expecting != null {
    expecting = null
  } else if arg == "--keep" {
    expecting = "keep"
  } else {
    dir = arg
  }
}
if expecting != null or dir == null {
  eprint "usage"
  exit 2
}
let root = fp"{dir ?? ""}"
print root.display()
print root.name()
""",
    status: 0,
    stdout: ["logs\nlogs\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_top_level_early_exit_guard_narrows_an_optional_path_for_a_method_receiver { |ctx|
  let output = test.expect(
    ctx,
    r"""var bundle: Path? = p"/tmp/bundle"
for i in range(2) {
  if i == 1 {
    bundle = p"/tmp/second"
  }
}
if bundle == null {
  exit 4
}
let kept = bundle ?? p"/tmp/none"
print kept.display()
let home = bundle.display()
print $home
""",
    status: 0,
    stdout: ["/tmp/second\n/tmp/second\n"],
  )?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test test_top_level_early_exit_narrowing_does_not_survive_a_defer_that_clears_the_str_var_before_the_read { |ctx|
  let source = r"""var s: Str? = "kept"
if s == null { exit 2 }
let t = {
  {
    defer { s = null }
    print "in"
  }
  s.upper()
}
print $t
"""
  let output = test.run_script(ctx, source)?
  assert ! output.success, source
  assert "value violates" not in output.stderr, output.stderr
  assert "compact.indexed-build" in output.stderr or "check." in output.stderr, output.stderr
}

test test_top_level_early_exit_narrowing_does_not_survive_a_defer_that_clears_the_path_var_before_the_read { |ctx|
  let source = r"""var s: Path? = p"/a"
if s == null { exit 2 }
let t = {
  {
    defer { s = null }
    print "in"
  }
  s.display()
}
print $t
"""
  let output = test.run_script(ctx, source)?
  assert ! output.success, source
  assert "value violates" not in output.stderr, output.stderr
  assert "compact.indexed-build" in output.stderr or "check." in output.stderr, output.stderr
}

test test_top_level_early_exit_narrowing_does_not_survive_a_signal_hook_that_clears_the_var { |ctx|
  let source = r"""var s: Path? = p"/a"
on USR1 [process] {
  s = null
}
if s == null { exit 2 }
print s.display()
"""
  let output = test.run_script(ctx, source)?
  assert ! output.success, source
  assert "value violates" not in output.stderr, output.stderr
  assert "compact.indexed-build" in output.stderr or "check." in output.stderr, output.stderr
}

test test_any_narrowed_to_a_dynamic_container_takes_its_methods { |ctx|
  let output = test.expect(
    ctx,
    r"""for text in ["[1, 2]", "{\"k\": 2}", "3"] {
  let doc = json.decode(text)?
  if doc is List[Any] {
    print f"list {doc.len()}"
  } else if doc is Map[Any] {
    print f"map {doc.len()}"
  } else {
    print "scalar"
  }
}
""",
    status: 0,
  )?
  assert output.stdout == "list 2\nmap 1\nscalar\n"
}

test test_any_narrowed_to_a_dynamic_list_is_a_loop_source { |ctx|
  let output = test.expect(
    ctx,
    r"""for text in ["[1, \"a\", \"b\"]", "{}"] {
  let doc = json.decode(text)?
  var strings = 0
  if doc is List[Any] {
    for item in doc {
      if item is Str { strings += 1 }
    }
  }
  print $strings
}
""",
    status: 0,
  )?
  assert output.stdout == "2\n0\n"
}

test test_record_field_branch_reads_a_null_guarded_optional { |ctx|
  let output = test.expect(
    ctx,
    r"""type Low = {min: Int}
var low = Low(min: 5)
let readings: List[Int?] = [4, null, 7]
for reading in readings {
  if reading != null {
    low = Low(min: if reading < low.min { reading } else { low.min })
  }
}
print $low.min
""",
    status: 0,
  )?
  assert output.stdout == "4\n"
}

test test_block_local_result_reassigned_in_a_pattern_arm_lowers { |ctx|
  let output = test.expect(
    ctx,
    r"""error Fetch = Busy | Gone
pure fetch(n: Int) -> Result[Int, Error] {
  if n < 2 { Err(Fetch.Busy(f"busy {n}")) } else { Ok(n * 10) }
}
pure transient(e: Error) -> Bool {
  match e {
    Fetch.Busy {..} => true
    else => false
  }
}
var done = false
while !done {
  var attempt = 0
  var result = fetch(attempt)
  while result is Err(_) and attempt < 3 {
    match result {
      Err(e) => {
        if transient(e) {
          attempt += 1
          result = fetch(attempt)
        } else {
          attempt = 3
        }
      }
      else => attempt = 3
    }
  }
  match result {
    Ok(value) => print f"ok {value} after {attempt}"
    Err(e) => print f"failed: {e.message}"
  }
  done = true
}
""",
    status: 0,
  )?
  assert output.stdout == "ok 20 after 2\n", output.stdout
}

test test_top_level_match_statement_bindings_feed_generic_calls { |ctx|
  for case in [
    {
      source: r"""error Fetch = Busy | Gone
pure fetch(n: Int) -> Result[Int, Error] {
  if n < 1 { Err(Fetch.Busy(f"busy {n}")) } else { Ok(n * 10) }
}
pure identity(value) { value }
if true {
  var r = fetch(0)
  match r { Err(_) => { r = fetch(2) } else => {} }
  match r {
    Ok(v) => print f"{identity(v) + 1}"
    Err(e) => print $e.message
  }
}
""",
      stdout: "21\n",
    },
    {
      source: r"""error Fetch = Busy | Gone
pure fetch(n: Int) -> Result[Int, Error] {
  if n < 1 { Err(Fetch.Busy(f"busy {n}")) } else { Ok(n * 10) }
}
pure identity(value) { value }
if true {
  let r = fetch(3)
  match r {
    Ok(v) => print f"{identity(v) + 1}"
    Err(e) => print $e.message
  }
}
""",
      stdout: "31\n",
    },
    {
      source: r"""error Fetch = Busy | Gone
pure fetch(n: Int) -> Result[Int, Error] {
  if n < 1 { Err(Fetch.Busy(f"busy {n}")) } else { Ok(n * 10) }
}
pure identity(value) { value }
var r = fetch(0)
match r { Err(_) => { r = fetch(4) } else => {} }
match r {
  Ok(v) => print f"{identity(v) + 1}"
  Err(e) => print $e.message
}
""",
      stdout: "41\n",
    },
    {
      source: r"""error Fetch = Busy | Gone
pure fetch(n: Int) -> Result[Int, Error] {
  if n < 1 { Err(Fetch.Busy(f"busy {n}")) } else { Ok(n * 10) }
}
pure identity(value) { value }
match fetch(0) {
  Ok(v) => print f"{identity(v) + 1}"
  Err(e) => print f"{identity(e.message)}"
}
""",
      stdout: "busy 0\n",
    },
  ] {
    let output = test.expect(ctx, case.source, status: 0)?
    assert output.stdout == case.stdout, output.stdout
  }
}

test test_record_field_rejects_an_optional_read_whose_guard_a_defer_clears { |ctx|
  # The comparison runs after the inner block has cleared the guard.
  let after = test.expect(
    ctx,
    r"""type Low = {min: Int}
var r: Int? = 3
var low = Low(min: 9)
if r != null {
  low = Low(min: {
    {
      defer { r = null }
      print "in"
    }
    if r < low.min { r } else { low.min }
  })
}
print $low.min
""",
    status: 2,
  )?
  assert after.stdout == "", after.stdout
  assert "err[check.operator-type]" in after.stderr, after.stderr
  assert "err[check.type-mismatch]" in after.stderr, after.stderr
  assert "expected Int, found Int?" in after.stderr, after.stderr
  assert "compact." not in after.stderr, after.stderr

  # The tail read itself precedes cleanup. Keep the indexed rejection for
  # passing its result through the record field boundary.
  let tail = test.expect(
    ctx,
    r"""type Low = {min: Int}
var r: Int? = 3
var low = Low(min: 9)
if r != null {
  low = Low(min: if r < low.min { { defer { r = null }; r } } else { low.min })
}
print $low.min
""",
    status: 2,
  )?
  assert tail.stdout == "", tail.stdout
  assert "err[compact.indexed-build]" in tail.stderr, tail.stderr
}

test test_list_concatenation_of_records_holding_callable_fields { |ctx|
  let ticket = test.expect(
    ctx,
    r"""type T = {name: Str, f: proc(x: Int) -> Int}
proc id(x: Int) -> Int { x }
let xs = [T(name: f"a{i}", f: id) for i in range(3)]
let ys = xs + [T(name: "z", f: id)]
print f"{ys.len()}"
""",
    status: 0,
  )?
  assert ticket.stdout == "4\n", ticket.stdout

  let called = test.expect(
    ctx,
    r"""type T = {name: Str, f: proc(x: Int) -> Int}
proc id(x: Int) -> Int { x }
proc dbl(x: Int) -> Int { x * 2 }
let none: List[T] = []
let xs = [T(name: "a", f: id)]
let ys = xs + none + [T(name: "z", f: dbl)] + xs
for y in ys { print f"{y.name} {y.f(21)}" }
""",
    status: 0,
  )?
  assert called.stdout == "a 21\nz 42\na 21\n", called.stdout

  let pure_fields = test.expect(
    ctx,
    r"""type T = {name: Str, f: pure(x: Int) -> Int}
pure id(x: Int) -> Int { x }
let xs = [T(name: "a", f: id)]
let ys = xs + [T(name: "z", f: id)]
print f"{ys.len()} {ys[1].f(3)}"
""",
    status: 0,
  )?
  assert pure_fields.stdout == "2 3\n", pure_fields.stdout
}
