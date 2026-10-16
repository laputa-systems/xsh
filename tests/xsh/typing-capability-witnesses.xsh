proc typing_module_fixture(ctx: TestContext, name: Str) [fs, error] -> Result[Str] {
  fp"{ctx.file.parent()}/modules/{name}".read_text()
}

test test_typing_identity_and_open_record_projection { |ctx|
  let output = test.run_script(
    ctx,
    r"""pure identity(value) {
  value
}

pure name_of(value) {
  value.name
}

let integer: Int = identity(42)
let text: Str = identity("demo")
let bool: Bool = identity(false)
let sizes: List[UInt] = identity([1KiB, 2KiB])
assert integer == 42
assert text == "demo"
assert bool == false
assert sizes == [1KiB, 2KiB]
assert !bool
let package_name: Str = name_of({name: "package", version: "1.0"})
let numeric_name: Int = name_of({name: 42, enabled: true})
let boolean_name: Bool = name_of({name: false, enabled: true})
assert package_name == "package"
assert numeric_name == 42
assert boolean_name == false
assert !boolean_name
""",
    [],
    {},
    b"",
    "typing-relationships.xsh",
  )?
  assert output.success, output.stderr
  assert output.stdout == ""
}

test test_typing_identity_rejects_a_wrong_context { |ctx|
  test.expect(
    ctx,
    r"""pure identity(value) {
  value
}

let wrong: Str = identity(42)
""",
    status: 2,
    stderr: ["[check.type-mismatch]"],
  )?
}

test test_typing_open_record_projection_requires_the_projected_field { |ctx|
  test.expect(
    ctx,
    r"""pure name_of(value) {
  value.name
}

let missing: Str = name_of({version: "1.0"})
""",
    status: 2,
    stderr: ["[check.unknown-field]"],
  )?
}

test test_typing_annotated_projection_missing_field_remains_rejected { |ctx|
  test.expect(
    ctx,
    r"""type MissingName = {version: Str}

pure name_of(value: MissingName) -> Str {
  value.name
}

let missing = name_of({version: "1.0"})
""",
    status: 2,
    stderr: ["[check.unknown-field]"],
  )?
}

test test_typing_dynamic_values_do_not_gain_a_concrete_type { |ctx|
  test.expect(
    ctx,
    r"""pure identity(value: Any) -> Any {
  value
}

let raw: Any = 42
let concrete: Int = identity(raw)
""",
    status: 2,
    stderr: ["[check.dynamic-boundary]"],
  )?
}

test test_typing_exported_scheme_is_independent_of_other_importers { |ctx|
  let module_dir = test.temp_dir(ctx, name: "typing-importers")?
  let identity = typing_module_fixture(ctx, "typing-capability-identity.xsh")?
  let reordered_identity = typing_module_fixture(ctx, "typing-capability-identity-reordered.xsh")?
  let integer_importer = typing_module_fixture(ctx, "typing-capability-import-int.xsh")?
  let text_importer = typing_module_fixture(ctx, "typing-capability-import-text.xsh")?
  let integer_root = typing_module_fixture(ctx, "typing-capability-root-int.xsh")?
  let text_root = typing_module_fixture(ctx, "typing-capability-root-text.xsh")?
  let joint_root = typing_module_fixture(ctx, "typing-capability-root-joint.xsh")?
  let bool_root = typing_module_fixture(ctx, "typing-capability-root-bool.xsh")?

  fp"{module_dir}/typing-capability-identity.xsh".write(identity)?
  fp"{module_dir}/typing-capability-import-int.xsh".write(integer_importer)?
  let only_integer = test.run_script(
    ctx,
    integer_root,
    [],
    {XSH_MODULE_PATH: module_dir},
    b"",
    "typing-root-int.xsh",
  )?

  fp"{module_dir}/typing-capability-import-text.xsh".write(text_importer)?
  let only_text = test.run_script(
    ctx,
    text_root,
    [],
    {XSH_MODULE_PATH: module_dir},
    b"",
    "typing-root-text.xsh",
  )?
  let both_importers = test.run_script(
    ctx,
    joint_root,
    [],
    {XSH_MODULE_PATH: module_dir},
    b"",
    "typing-root-joint.xsh",
  )?

  fp"{module_dir}/typing-capability-import-text.xsh".remove(missing_ok: false)?
  let after_text_removal = test.run_script(
    ctx,
    integer_root,
    [],
    {XSH_MODULE_PATH: module_dir},
    b"",
    "typing-root-int-after-removal.xsh",
  )?

  fp"{module_dir}/typing-capability-identity.xsh".write(reordered_identity)?
  let reordered_bool = test.run_script(
    ctx,
    bool_root,
    [],
    {XSH_MODULE_PATH: module_dir},
    b"",
    "typing-root-bool-after-reorder.xsh",
  )?

  let all_succeeded = only_integer.success and only_text.success and both_importers.success and after_text_removal.success and reordered_bool.success
  assert all_succeeded, f"integer-only: {only_integer.stderr}; text-only: {only_text.stderr}; both: {both_importers.stderr}; after removal: {after_text_removal.stderr}; reordered bool: {reordered_bool.stderr}"
  assert only_integer.stdout == "42\n"
  assert only_text.stdout == "demo\n"
  assert both_importers.stdout == "42\ndemo\n"
  assert after_text_removal.stdout == only_integer.stdout
  assert reordered_bool.stdout == ""
}
