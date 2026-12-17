const rule = "lint.lookup-fallback"

proc assert_lookup_rewrite(ctx: TestContext, source: Str, expected: Str) [fs, process, env, error] {
  let file = test.temp_file(ctx, name: "lookup.xsh", contents: bytes.from_text(source))?
  let migrated = run.capture --text --accept=[0, 1, 2] "xsht" lint --only $rule --fix $file
  assert migrated.status.exited_with(0), migrated.stderr
  assert file.read_text()? == expected, file.read_text()?

  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  let formatted = run.capture --text "xsht" fmt $file
  assert formatted.status.exited_with(0), formatted.stderr
  let formatted_source = file.read_text()?
  let rechecked = run.capture --text "xsht" check $file
  assert rechecked.status.exited_with(0), rechecked.stderr

  let second = run.capture --text --accept=[0, 1, 2] "xsht" lint --only $rule --fix $file
  assert second.status.exited_with(0), second.stderr
  assert rule not in second.stderr, second.stderr
  assert file.read_text()? == formatted_source
  let stable = run.capture --text "xsht" fmt --check $file
  assert stable.status.exited_with(0), stable.stdout + stable.stderr
}

test test_lookup_literal_fallback_fix_rechecks_and_converges { |ctx|
  let source = "let entries: Map[Int] = {one: 1}\nlet value = entries.get(\"missing\", 7)\nlet octet = \"a\".byte_at(2, -1)\n"
  let expected = source.replace(
    "entries.get(\"missing\", 7)",
    with: "entries.get(\"missing\") ?? 7",
  ).replace("\"a\".byte_at(2, -1)", with: "\"a\".byte_at(2) ?? -1")
  assert_lookup_rewrite(ctx, source, expected)
}

test test_lookup_path_literal_fallback_fix_rechecks_and_converges { |ctx|
  let source = "let paths: List[Path] = [p\"one\"]\nlet selected = paths.get(4, p\".\")\nprint $selected\n"
  let expected = source.replace("paths.get(4, p\".\")", with: "paths.get(4) ?? p\".\"")
  assert_lookup_rewrite(ctx, source, expected)
}

test test_lookup_immutable_fallback_fix_preserves_typed_parameter_and_alias { |ctx|
  let source = "pure pick(values: List[Str], fallback: Str) -> Str {\n  let default_value = fallback\n  values.get(4, default_value)\n}\n"
  let expected = source.replace("values.get(4, default_value)", with: "values.get(4) ?? default_value")
  assert_lookup_rewrite(ctx, source, expected)
}

test test_lookup_fallback_fix_refuses_eager_effects_failure_comments_and_named_order { |ctx|
  let sources = [
    "pure fallback() -> Int { 1 / 0 }\nlet values = [1]\nlet value = values.get(0, fallback())\n",
    "let values = [1]\nlet value = values.get(0, 1 / 0)\n",
    "let values = [1]\nlet value = values.get(\n  0, # preserve this explanation\n  7\n)\n",
    "let values = [1]\nlet value = values.get(fallback: 7, index: 0)\n",
    "let values = [1]\nvar fallback = 7\nlet value = values.get(0, fallback)\nfallback = 8\n",
  ]
  for source in sources {
    let file = test.temp_file(ctx, name: "lookup-no-fix.xsh", contents: bytes.from_text(source))?
    let migrated = run.capture --text --accept=[0, 1, 2] "xsht" lint --only $rule --fix $file
    assert migrated.status.exited_with(1), migrated.stderr
    assert migrated.stderr.split(f"warn[{rule}]").len() == 2, migrated.stderr
    assert "note: no automatic fix:" in migrated.stderr, migrated.stderr
    assert "help:" not in migrated.stderr, migrated.stderr
    assert file.read_text()? == source, file.read_text()?
  }
}
