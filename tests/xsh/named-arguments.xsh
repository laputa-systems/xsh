pure named_argument_values(first: Int, second: Int, third = 30) -> List[Int] {
  [first, second, third]
}

test test_named_argument_puns_use_lexical_values {
  let first = 10
  let second = 20
  let third = 40
  assert named_argument_values(first:, second:) == [10, 20, 30]
  assert named_argument_values(1, second:, third:) == [1, 20, 40]
  assert named_argument_values(
    first:,
    second: second + 1,
    third:,
  ) == [10, 21, 40]
}

test test_named_argument_puns_preserve_source_order_and_effects { |ctx|
  let executed = test.run_script(
    ctx,
    """proc marked(label: Str, value: Int) -> Int {
  print $label
  return value
}

pure combine(first: Int, second: Int, third: Int) -> Int {
  first + second + third
}

let second = 20
let result = combine(first: marked("first", 10), second:, third: marked("third", 30))
print $result
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = executed
    assert assertion_condition, assertion_message
  }
  assert executed.stdout == """first
third
60
"""
}

test test_named_argument_puns_keep_resolution_and_call_errors { |ctx|
  let missing = test.run_script(
    ctx,
    """pure accept(value: Int) -> Int { value }
let config = {value: 42}
let result = accept(value:)
print $result
""",
  )?
  {
    let assertion_condition = ! missing.success
    let assertion_message = missing.stderr
    assert assertion_condition, assertion_message
  }
  assert "check.unresolved-name" in missing.stderr
  assert "accept(value:)" in missing.stderr

  let duplicate = test.run_script(
    ctx,
    """pure accept(value: Int) -> Int { value }
let value = 42
let result = accept(value:, value: 2)
print $result
""",
  )?
  {
    let assertion_condition = ! duplicate.success
    let assertion_message = duplicate.stderr
    assert assertion_condition, assertion_message
  }
  assert "check.named-arg" in duplicate.stderr
  assert "parameter `value` supplied more than once" in duplicate.stderr

  let wrong_type = test.run_script(
    ctx,
    """pure accept(value: Int) -> Int { value }
let value = "text"
let result = accept(value:)
print $result
""",
  )?
  {
    let assertion_condition = ! wrong_type.success
    let assertion_message = wrong_type.stderr
    assert assertion_condition, assertion_message
  }
  assert "Int" in wrong_type.stderr
  assert "Str" in wrong_type.stderr
}

test test_named_argument_puns_apply_to_module_and_method_calls { |ctx|
  let name = "punned-temp.xsh"
  let contents = b"punning"
  let candidate = test.temp_file(ctx, name:, contents:)?
  assert candidate.read_bytes()? == contents
  let method_call = test.run_script(
    ctx,
    r"""let offset = 1
let length = 3
assert b"abcde".slice(offset:, length:) == b"bcd"
""",
  )?
  let {success: method_success, stderr: method_message, ..} = method_call
  assert method_success, method_message
}

test test_named_argument_pun_tooling_preserves_behavior_and_is_idempotent { |ctx|
  let source = p"tests/fixtures/syntax/valid/named-argument-pun-explicit.xsh".read_text()?
  let before = test.run_script(ctx, source)?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = before
    assert assertion_condition, assertion_message
  }
  let candidate = test.temp_file(ctx, name: "named-pun-fix.xsh", contents: bytes.from_text(source))?
  let first = run.capture --text "xsht" lint --fix $candidate
  {
    let assertion_condition = first.status.exited_with(0)
    let assertion_message = first.stderr
    assert assertion_condition, assertion_message
  }
  let fixed = candidate.read_text()?
  assert "accept(value:)" in fixed
  assert "# Preserve this comment." in fixed
  let after = test.run_script(ctx, fixed)?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = after
    assert assertion_condition, assertion_message
  }
  assert after.stdout == before.stdout
  let second = run.capture --text "xsht" lint --fix $candidate
  {
    let assertion_condition = second.status.exited_with(1)
    let assertion_message = second.stderr
    assert assertion_condition, assertion_message
  }
  assert "lint.prefer-named-argument-pun" in second.stderr
  assert candidate.read_text()? == fixed
  let formatted = run.capture --text "xsht" fmt --check $candidate
  {
    let assertion_condition = formatted.status.exited_with(0)
    let assertion_message = formatted.stderr
    assert assertion_condition, assertion_message
  }
}

test test_named_argument_pun_fixes_shared_import_once { |ctx|
  let root = test.temp_dir(ctx, name: "named-pun-shared")?
  let helper = fp"{root}/helper.xsh"
  helper.write_atomic(p"tests/fixtures/syntax/valid/named-argument-pun-module.xsh".read_text()?)
  let first_entry = fp"{root}/first.xsh"
  let second_entry = fp"{root}/second.xsh"
  first_entry.write_atomic(r"""use helper
print ${helper.relay(1)}
""")
  second_entry.write_atomic(r"""use helper
print ${helper.relay(2)}
""")
  let applied = run.capture --text "xsht" lint --fix $root
  {
    let assertion_condition = applied.status.exited_with(0)
    let assertion_message = applied.stderr
    assert assertion_condition, assertion_message
  }
  let fixed = helper.read_text()?
  assert "accept(value:)" in fixed
  let repeated = run.capture --text "xsht" lint --fix $root
  {
    let assertion_condition = repeated.status.exited_with(0)
    let assertion_message = repeated.stderr
    assert assertion_condition, assertion_message
  }
  assert helper.read_text()? == fixed
  let checked = run.capture --text "xsht" check $root
  {
    let assertion_condition = checked.status.exited_with(0)
    let assertion_message = checked.stderr
    assert assertion_condition, assertion_message
  }
}

test test_named_arguments_run_in_written_order_whatever_the_parameters { |ctx|
  let executed = test.expect(
    ctx,
    """proc marked(label: Str, value: Int) -> Int {
  print $label
  return value
}

pure combine(first: Int, second: Int, third = 5) -> Str { f"{first} {second} {third}" }

for i in range(2) {
  print (combine(first: marked("a", i), second: marked("b", 2)))
  print (combine(second: marked("b", 2), first: marked("a", i), third: marked("c", 3)))
  print (combine(marked("a", i), third: marked("c", 3), second: marked("b", 2)))
}
""",
    status: 0,
  )?
  let expected = [f"a\nb\n{i} 2 5\nb\na\nc\n{i} 2 3\na\nc\nb\n{i} 2 3\n" for i in range(2)]
  assert executed.stdout == expected.join(""), executed.stdout
}

test test_a_failing_named_argument_stops_the_ones_after_it { |ctx|
  let executed = test.run_script(
    ctx,
    """proc marked(label: Str) -> Int {
  print $label
  return 1
}

print (bytes.unpack_le(b"ab", marked("size"), offset: "x".parse_int()?)?)
print (marked("later"))
""",
  )?
  assert ! executed.success
  assert executed.stdout == "size\n", executed.stdout
  assert "parse-int" in executed.stderr, executed.stderr
}

type NamedSite = {name: Str, kind: Str, calls: Int, alloc_bytes: Int}

type NamedProfile = {complete: Bool, sites: List[NamedSite]}

test test_naming_arguments_costs_no_allocation { |ctx|
  let root = test.temp_dir(ctx, name: "named-arguments")?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let script = fp"{root}/probe.xsh"
  let report = fp"{root}/profile.json"
  script.write(
    """pure size(items: Map[Int], more: Int) -> Int { items.len() + more }

proc positional(items: Map[Int], data: Bytes) -> Result[Int] {
  var total = 0
  for i in range(200) { total += size(items, i) + bytes.unpack_le(data, 1, 1)? }
  Ok(total)
}

proc named(items: Map[Int], data: Bytes) -> Result[Int] {
  var total = 0
  for i in range(200) { total += size(items:, more: i) + bytes.unpack_le(data, 1, offset: 1)? }
  Ok(total)
}

let items: Map[Int] = {a: 1}
print (positional(items, b"ab")? == named(items, b"ab")?)
""",
  )
  let clean: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
  let status = process.run(
    process.command_argv(
      xsht,
      [xsht, "profile", "--quiet", "--json", report, script],
      cwd: root,
      stdout: fp"{root}/stdout",
      env_clear: true,
      env: clean,
    ),
  )?
  assert status.exited_with(0)
  assert fp"{root}/stdout".read_text()? == "true\n"
  let profile = json.decode(report.read_text()?)?.require(NamedProfile)?
  assert profile.complete
  let costs = {site.name: site.alloc_bytes for site in profile.sites if site.kind == "proc"}
  assert costs["named"] <= costs["positional"]
}
