const const_rule = "lint.prefer-const"
const list_rule = "lint.prefer-list-compound-assignment"
const slice_rule = "lint.prefer-slice"
const const_warning = "warn[lint.prefer-const]: module data can be declared as const"
const list_warning = "warn[lint.prefer-list-compound-assignment]: prefer list compound assignment for a local update"
const slice_warning = "warn[lint.prefer-slice]: prefer half-open slicing where bounds are equivalent"

type Captured = {status: Status, stdout: Str, stderr: Str}

pure headers(stderr: Str) -> List[Str] {
  collect {
    for line in stderr.lines() {
      yield line when line.starts_with("warn[") or line.starts_with("err[") or line.starts_with("note[")
    }
  }
}

proc checked(file: Path) [process, env, error] {
  let result = run.capture --text "xsht" check $file
  assert result.status.exited_with(0), result.stderr
}

proc lint(file: Path, rule: Str, flags: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint --only $rule @flags $file
}

proc expect_repair(file: Path, rule: Str, source: Str, expected: Str, warning: Str, count: Int) [fs, process, env, error] {
  file.write(source)
  checked(file)
  let reported = lint(file, rule, [])?
  assert reported.status.exited_with(1), source + reported.stderr
  assert headers(reported.stderr) == [warning for _ in range(count)], reported.stderr
  assert reported.stderr.split("help: ").len() == count + 1, reported.stderr
  let fixed = lint(file, rule, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == expected, source
  checked(file)
  let again = lint(file, rule, [])?
  assert again.status.exited_with(0), again.stderr
  assert headers(again.stderr) == [], again.stderr
  let stable = lint(file, rule, ["--fix"])?
  assert stable.status.exited_with(0), stable.stderr
  assert file.read_text()? == expected
}

proc expect_quiet(file: Path, rule: Str, source: Str) [fs, process, env, error] {
  file.write(source)
  checked(file)
  let reported = lint(file, rule, [])?
  assert reported.status.exited_with(0), source + reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
  let fixed = lint(file, rule, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert headers(fixed.stderr) == [], fixed.stderr
  assert file.read_text()? == source
}

test test_literal_origin_const_repairs_preserve_path_data_and_comments { |ctx|
  let root = test.temp_dir(ctx, name: "literal-origin")?
  let file = fp"{root}/literal.xsh"
  for source in [
    "# The path remains relative.\nlet destination = p\"../out/非 ascii\" # retained\n",
    "##! Path fixture.\n## Destination.\nexport   let destination: Path = p\"out\" # retained\n",
    "##! Constant fixture.\n## Version.\nexport\tlet version = 1 # retained\n",
    "let locations = {root: p\"out\", search: [p\".\", p\"lib\"]}\n",
  ] {
    let expected = source.replace("let ", with: "const ")
    expect_repair(file, const_rule, source, expected, const_warning, 1)
  }
}

test test_literal_origin_preserves_runtime_initialization_and_list_domains { |ctx|
  let root = test.temp_dir(ctx, name: "literal-origin")?
  let file = fp"{root}/literal.xsh"
  let source = "let root = Path(\"out\")\nlet copied = root\nlet joined = fp\"{root}/file\"\nproc paths() -> Path { let local = p\"out\"; local }\nproc delays() -> List[Duration] {\n  var values = [1s]\n  values = values.push(time.millis(2))\n  values\n}\nvar shared = [1s]\nshared = shared.push(time.millis(2))\n"
  expect_quiet(file, const_rule, source)
  let expected = source.replace("values = values.push(time.millis(2))", with: "values += [time.millis(2)]")
  expect_repair(file, list_rule, source, expected, list_warning, 1)
  let duration = "proc delays() -> List[Duration] {\n  var values = [1s]\n  values = values.push(2s)\n  values\n}\n"
  expect_repair(file, list_rule, duration, duration.replace("values = values.push(2s)", with: "values += [2s]"), list_warning, 1)
}

test test_literal_origin_byte_slices_preserve_alias_bounds_and_values { |ctx|
  let root = test.temp_dir(ctx, name: "literal-origin")?
  let original = fp"{root}/original.xsh"
  let file = fp"{root}/literal.xsh"
  let source = "let data = b\"a\\0\\xffbcd\"\nlet copied = data\nlet suffix = data.slice(3, data.len() - 3) # retained\nlet empty = copied.slice(6, length: copied.len() - 6)\nlet rest = copied.slice(2)\nlet bounded = data.slice(1, 2)\nlet named = data.slice(length: 2, offset: 3)\nlet whole = copied.slice(0, copied.len() - 0)\nlet saturated = data.slice(1, 9223372036854775807)\nlet marker = b\"#\".slice(0, 1)\n"
  let expected = "let data = b\"a\\0\\xffbcd\"\nlet copied = data\nlet suffix = data[3..] # retained\nlet empty = copied[6..]\nlet rest = copied[2..]\nlet bounded = data[1..3]\nlet named = data[3..5]\nlet whole = copied[0..]\nlet saturated = data[1..6]\nlet marker = b\"#\"[..1]\n"
  file.write(source)
  let reported = lint(file, slice_rule, [])?
  let hints = [line for line in reported.stderr.lines() if line.starts_with("help: ")]
  assert hints == [
    "help: rewrite equivalent byte slice -> data[3..]",
    "help: rewrite equivalent byte slice -> copied[6..]",
    "help: rewrite equivalent byte slice -> copied[2..]",
    "help: rewrite equivalent byte slice -> data[1..3]",
    "help: rewrite equivalent byte slice -> data[3..5]",
    "help: rewrite equivalent byte slice -> copied[0..]",
    "help: rewrite equivalent byte slice -> data[1..6]",
    "help: rewrite equivalent byte slice -> b\"#\"[..1]",
  ], reported.stderr
  expect_repair(file, slice_rule, source, expected, slice_warning, 8)

  let output = "print \${suffix.base64()}\nprint \${empty.base64()}\nprint \${rest.base64()}\nprint \${bounded.base64()}\nprint \${named.base64()}\nprint \${whole.base64()}\nprint \${saturated.base64()}\nprint \${marker.base64()}\n"
  original.write(source + output)
  file.write(expected + output)
  let before = run.capture --text "xsh" $original
  let after = run.capture --text "xsh" $file
  assert before.status.exited_with(0), before.stderr
  assert after.status.exited_with(0), after.stderr
  assert before.stdout == "YmNk\n\n/2JjZA==\nAP8=\nYmM=\nYQD/YmNk\nAP9iY2Q=\nIw==\n", before.stdout
  assert after.stdout == before.stdout, after.stdout
  assert before.stderr == "", before.stderr
  assert after.stderr == before.stderr, after.stderr
}

test test_literal_origin_byte_slices_refuse_unproven_bounds { |ctx|
  let root = test.temp_dir(ctx, name: "literal-origin")?
  let file = fp"{root}/literal.xsh"
  for source in [
    "pure suffix(data: Bytes) -> Bytes { data.slice(1, data.len() - 1) }\n",
    "var data = b\"abc\"\nlet suffix = data.slice(1, data.len() - 1)\n",
    "let data = b\"abc\"\nlet suffix = data.slice(4, data.len() - 4)\n",
    "let data = b\"abc\"\nlet suffix = data.slice(-1)\n",
    "let data = b\"abc\"\nlet other = b\"abcd\"\nlet suffix = data.slice(1, other.len() - 1)\n",
    "let data = b\"abc\"\nlet suffix = b\"#\".slice(0, # retain bounds explanation\n  1)\n",
    "let data = b\"abc\"\nlet suffix = data.slice(1, -1)\n",
    "pure produce() -> Bytes { b\"abc\" }\nlet suffix = produce().slice(1, produce().len() - 1)\n",
    "pure suffix(data: Bytes, offset: Int, length: Int) -> Bytes { data.slice(offset, length) }\n",
    "##! Fixed field fixture.\n## Reads a field.\nexport pure field(page: Bytes) -> Bytes { page.slice(120, length: 8) }\n",
    "##! Fixed field fixture.\n## Reads a field.\nexport pure field(data: Bytes) -> Bytes { data.slice(12, 1) }\n",
    "pure empty_name(data: Bytes) -> Bytes { data.slice(0, data.len() - 1) }\n",
    "pure short_message(data: Bytes) -> Bytes { data.slice(8, 4) }\n",
    "pure suffix(data: Bytes, size: Int) -> Bytes { data.slice(0, size) }\n",
    "pure negative_header(data: Bytes, size: Int) -> Bytes { data.slice(0, size) }\n",
    "proc dynamic_offset() [env] -> Int { let _ = env.get(\"HOME\"); 1 }\nproc dynamic_length() [env] -> Int { let _ = env.get(\"HOME\"); 2 }\nproc select(data: Bytes) [env] -> Bytes { data.slice(length: dynamic_length(), offset: dynamic_offset()) }\n",
    "pure produce() -> Bytes { b\"abc\" }\nlet part = produce().slice(1, produce().len() - 1)\n",
  ] {
    expect_quiet(file, slice_rule, source)
  }
}
