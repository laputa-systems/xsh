type RecordBuild = {jobs: Int, target: Str}

type RecordConfig = {root: Str, build: RecordBuild}

type NestedBindingItemInfo = {label: Str, points: Int}

type NestedBindingItem = {id: Int, info: NestedBindingItemInfo}

type NestedBindingGroup = {name: Str, items: List[NestedBindingItem]}

type DriverOptionalRecord = {maybe: Int?}

let {driver_value_block} = {
  let local = 7
  {driver_value_block: local}
}

const constant_manifest = {name: "core", build: {jobs: 3}}
const constant_entries = [{name: "first"}, {name: "second"}]

test test_driver_record_binding_keeps_initializer_local_values {
  assert driver_value_block == 7
}

test test_record_binding_keeps_optional_ascription_and_branch_types {
  let {maybe}: DriverOptionalRecord = {maybe: 12}
  let {branch_value} = if true { {branch_value: 14} } else { {branch_value: 15} }
  assert maybe == 12
  assert branch_value == 14
}

test test_nested_renamed_record_binding_preserves_field_types {
  let config = RecordConfig("src", {jobs: 3, target: "native"})
  let {root, build: {jobs, target: target_name, ..}, ..} = config
  assert root == "src"
  assert jobs + 1 == 4
  assert target_name.upper() == "NATIVE"
}

test test_nested_record_var_values_preserve_source_aliases {
  let config = RecordConfig("src", {jobs: 3, target: "native"})
  var {build: selected_build, root: _, ..} = config
  selected_build.jobs = 9
  assert config.build.jobs == 3
  var {build: {jobs: worker_count, target: _, ..}, ..} = config
  worker_count += 2
  assert worker_count == 5
  assert config.build.jobs == 3
}

test test_nested_record_iteration_and_comprehension_targets {
  let configs: List[RecordConfig] = [
    {
      root: "src",
      build: {
        jobs: 3,
        target: "native",
      },
    },
    {
      root: "lib",
      build: {
        jobs: 1,
        target: "other",
      },
    },
  ]
  var total = 0
  for {build: {jobs: workers, target: _, ..}, root: _, ..} in configs {
    total += workers
  }

  assert total == 4
  let selected = [target_name for {build: {jobs, target: target_name, ..}, ..} in configs if jobs > 1]
  assert selected == ["native"]
  let counts = {root: jobs for {root, build: {jobs, ..}, ..} in configs}
  assert (counts.get("src") ?? 0) == 3
}

test test_nested_record_comprehension_targets_resume_for_each_outer_item {
  let groups: List[NestedBindingGroup] = [
    {
      name: "first",
      items: [
        {id: 1, info: {label: "one", points: 1}},
        {id: 2, info: {label: "two", points: 0}},
      ],
    },
    {
      name: "empty",
      items: [],
    },
    {
      name: "last",
      items: [
        {id: 3, info: {label: "three", points: 3}},
      ],
    },
  ]

  let selected = [
    f"{group_name}:{id}:{label}"
    for {name: group_name, items, ..} in groups
    for {id, info: {label, points, ..}, ..} in items
    if points > 0
  ]

  assert selected == ["first:1:one", "last:3:three"]
}

pure record_config_result() -> Result[RecordConfig] {
  Ok({root: "src", build: {jobs: 3, target: "native"}})
}

test test_nested_record_guard_target {
  guard let {root, build: {jobs, target: target_name, ..}, ..} = record_config_result() else {
    return
  }
  assert root == "src"
  assert jobs == 3
  assert target_name == "native"
}

test test_nested_record_binding_rejects_duplicate_and_unknown_fields { |ctx|
  let prelude = """type Build = {jobs: Int, target: Str}
type Config = {root: Str, build: Build}
let config = Config(root: "src", build: {jobs: 3, target: "native"})
"""
  for fixture in [
    {
      binding: """let {root: name, build: {target: name, ..}, ..} = config
""",
      diagnostic: "check.duplicate-name",
    },
    {
      binding: """let {build: {missing, ..}, ..} = config
""",
      diagnostic: "check.destructure-field",
    },
  ] {
    let output = test.run_script(ctx, prelude + fixture.binding)?
    assert ! output.success, output.stderr
    assert fixture.diagnostic in output.stderr
  }
}

test test_nested_record_iteration_restores_shadowed_outer_bindings { |ctx|
  let output = test.run_script(
    ctx,
    r"""type RecordBuild = {jobs: Int, target: Str}
type RecordConfig = {root: Str, build: RecordBuild}
proc witness() [error] {
  let jobs = 40
  let configs: List[RecordConfig] = [{root: "src", build: {jobs: 3, target: "native"}}]
  for {build: {jobs, ..}, ..} in configs {
    assert jobs == 3
    for {build: {jobs, ..}, ..} in configs {
      assert jobs == 3
    }
    assert jobs == 3
  }
  assert jobs == 40
  let selected = [jobs for {build: {jobs, ..}, ..} in configs]
  assert selected == [3]
  assert jobs == 40
}
witness()
""",
  )?
  let {success: assertion_condition, stderr: assertion_message, ..} = output
  assert assertion_condition, assertion_message
  assert output.stdout == ""
}

test test_nested_record_source_once_and_stream_cleanup { |ctx|
  let output = test.run_script(
    ctx,
    """
type Build = {jobs: Int, target: Str}
type Config = {root: Str, build: Build}
proc make_config() [io] -> Config {
  print "source"
  return {root: "src", build: {jobs: 3, target: "native"}}
}
let {root, build: {jobs, target: target_name, ..}, ..} = make_config()
print "\${root}:\${jobs}:\${target_name}"
proc close() [io] { print "closed" }
stream configs() [io, error] -> Stream[Config] {
  defer close()
  yield {root: "src", build: {jobs: 3, target: "native"}}
  print "unreached"
}
for {build: {target: target_name, ..}, ..} in configs() {
  print \${target_name}
  break
}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """source
src:3:native
native
closed
"""
}

test test_top_level_record_destructuring_publishes_fresh_and_shadowed_slots { |ctx|
  let output = test.run_script(
    ctx,
    r"""var {value} = {value: 7}
value += 1
var {outer: {value: nested}} = {outer: {value: 10}}
nested += 2
if true {
  var {value} = {value: value + 92}
  value += 1
  print $value
}
print $value $nested
""",
  )?
  let {success: succeeded, stderr: failure_details, ..} = output
  assert succeeded, failure_details
  assert output.stdout == """101
8 12
"""
}

test test_nested_record_dynamic_stream_target_requires_validation { |ctx|
  let output = test.run_script(
    ctx,
    """
proc close() [io] { print "closed" }
stream records() [io, error] -> Stream[Record] {
  defer close()
  yield {first: 1, nested: {present: 2}}
  print "unreached"
}
for {first, nested: {missing, ..}, ..} in records() {
  print "body"
}
""",
  )?
  {
    let assertion_condition = ! output.success
    let assertion_message = output.stderr
    assert assertion_condition, assertion_message
  }
  assert output.stdout == ""
  assert "check.destructure-type" in output.stderr
}

test test_nested_record_dynamic_stream_validation_failure_runs_cleanup { |ctx|
  let output = test.run_script(
    ctx,
    """
type Nested = {missing: Int}
type Selected = {first: Int, nested: Nested}
proc close() [io] { print "closed" }
stream records() [io, error] -> Stream[Record] {
  defer close()
  yield {first: 1, nested: {present: 2}}
  print "unreached"
}
for row in records() {
  let {first, nested: {missing, ..}, ..} = row.require(Selected)?
  print "body"
}
""",
  )?
  {
    let assertion_condition = ! output.success
    let assertion_message = output.stderr
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """closed
"""
  assert "schema check failed at nested: missing required field missing" in output.stderr
}

test test_nested_record_binding_rejects_contract_violations { |ctx|
  for {source, code} in [
    {
      source: "let {outer: {missing}} = {outer: {known: 1}}\n",
      code: "check.destructure-field",
    },
    {
      source: "let {outer: {value}} = {outer: 1}\n",
      code: "check.destructure-type",
    },
    {
      source: "let {a: same, b: {c: same}} = {a: 1, b: {c: 2}}\n",
      code: "check.duplicate-name",
    },
    {
      source: "let {a: one, a: two} = {a: 1}\n",
      code: "check.destructure-field",
    },
    {
      source: "type Fields = {a: Int}\npure take(value: Any) -> Unit { let {a}: Fields = value }\n",
      code: "check.destructure-type",
    },
    {
      source: "let {a: fs} = {a: 1}\nprint $fs.fsync\n",
      code: "check.standard-module-shadow",
    },
    {
      source: "type Inner = {a: Int}\ntype Outer = {inner: Inner}\npure take(value: Any) -> Unit { let {inner: {a}}: Outer = {inner: value} }\n",
      code: "check.destructure-type",
    },
  ] {
    test.expect(ctx, source, status: 2, stderr: [f"[{code}]"])?
  }
}

test test_nested_record_binding_keeps_selected_field_types { |ctx|
  test.expect(
    ctx,
    "let {outer: {value: selected}} = {outer: {value: 1}}\nlet wrong: Str = selected\n",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
  let discards = test.expect(ctx, "let {a: _, b: {c: _, ..}, ..} = {a: 1, b: {c: 2}}\n", status: 0)?
  assert discards.stderr == "", discards.stderr
}

let {name: constant_name, build: {jobs: constant_jobs}} = constant_manifest

test test_driver_record_binding_uses_checked_constant_types {
  assert constant_name == "core"
  assert constant_jobs == 3
  let names = [name for {name} in constant_entries]
  assert names == ["first", "second"]
}

test test_constant_nominal_ascription_requires_constructor { |ctx|
  let result = test.run_script(
    ctx,
    """nominal type Package = {name: Str}
const value: Package = {name: "core"}
""",
  )?
  assert ! result.success
}
