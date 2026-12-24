# CLI counterparts of block_string_concatenation_fix_retains_dynamic_interpolation_comments_crlf_and_consumers in lint.rs.
# Bind the otherwise unresolved dynamic and assertion operands locally.
type Captured = {status: Status, stdout: Str, stderr: Str}

const rule = "lint.prefer-block-string"

proc lint(file: Path, flags: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @flags $file
  }?
}

proc assert_checked(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

proc assert_retained(file: Path, source: Str, advised: Bool) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  let reported = lint(file, [])?
  let fixed = lint(file, ["--fix"])?
  if advised {
    assert reported.status.exited_with(1), reported.stderr
    assert reported.stderr.split(f"warn[{rule}]").len() == 2, reported.stderr
    assert "comments, trailing code, and expression consumers need a manual rewrite" in reported.stderr, reported.stderr
    assert "help:" not in reported.stderr, reported.stderr
    assert fixed.status.exited_with(1), fixed.stderr
  } else {
    assert reported.status.exited_with(0), reported.stderr
    assert rule not in reported.stderr, reported.stderr
    assert fixed.status.exited_with(0), fixed.stderr
  }

  assert file.read_text()? == source, source
}

proc assert_output(file: Path, output: Str) [process, env, error] {
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stderr == "", ran.stderr
  assert ran.stdout == output, ran.stdout
}

proc assert_repaired(file: Path, prefix: Str, suffix: Str) [fs, process, env, error] {
  let reported = lint(file, [])?
  assert reported.status.exited_with(1), reported.stderr
  assert reported.stderr.split(f"warn[{rule}]").len() == 2, reported.stderr
  assert "help: preserve the exact decoded text" in reported.stderr, reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  let text = file.read_text()?
  # Only assert the semantic edit and untouched surrounding source. Blank
  # lines within a block can be represented without indentation spaces.
  assert text.starts_with(prefix), text
  assert text.ends_with(suffix), text
  assert text.split("\"\"\"").len() == 3, text
  assert "+" not in text, text
  assert_checked(file)
  let again = lint(file, [])?
  assert again.status.exited_with(0), again.stderr
}

test test_block_string_keeps_dynamic_interpolation_crlf_comments_and_consumers { |ctx|
  let root = test.temp_dir(ctx, name: "block-string-refusal")?
  let file = fp"{root}/case.xsh"
  for source in [
    "let dynamic = \"second\"\nlet value = \"first\\n\" + dynamic\n",
    "let dynamic = \"second\"\nlet value = \"first\\n\" + f\"{dynamic}\"\n",
    "let value = \"first\\r\\n\" + \"second\"\n",
  ] {
    assert_retained(file, source, advised: false)
  }

  for source in [
    "let value = \"first\\n\" + \"second\" # retain\n",
    "let size = (\"first\\n\" + \"second\").count_chars()\n",
  ] {
    assert_retained(file, source, advised: true)
  }
}

test test_block_string_grouping_and_existing_block_preserve_decoded_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "block-string-repair")?
  let file = fp"{root}/case.xsh"
  # This is a lint repair contract: the rule absorbs redundant parentheses.
  # Earlier checker releases rejected the original redundant grouping.
  file.write("let value = \"first\\nsecondthird\"\nassert value == (\"first\\n\" + \"second\" + \"third\")\n")
  assert_repaired(file, "let value = \"first\\nsecondthird\"\nassert value == \"\"\"", "\n")
  assert_output(file, "")

  # The ungrouped counterpart is valid before and after the repair.
  file.write(
    "let value = \"first\\nsecondthird\"\nassert value == \"first\\n\" + \"second\" + \"third\"\nprint \$value\n",
  )
  assert_checked(file)
  assert_output(file, "first\nsecondthird\n")
  assert_repaired(file, "let value = \"first\\nsecondthird\"\nassert value == \"\"\"", "print \$value\n")
  assert_output(file, "first\nsecondthird\n")

  file.write("let value = \"\"\"\n  first\n  \"\"\" + \"second\" + \"\\n\"\nprint \$value\n")
  assert_checked(file)
  assert_output(file, "\n  first\n  second\n\n")
  assert_repaired(file, "let value = \"\"\"", "print \$value\n")
  assert_output(file, "\n  first\n  second\n\n")
}
