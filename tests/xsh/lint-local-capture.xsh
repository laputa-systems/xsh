const rule = "lint.prefer-try-capture"
const warning = "warn[lint.prefer-try-capture]: use a local Result capture for this single-use closed helper"

type Captured = {status: Status, stdout: Str, stderr: Str}
type ReadCase = {contents: Str?, expected: Str}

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

proc lint(file: Path, flags: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint --only $rule @flags $file
}

proc expect_repair(file: Path, source: Str, expected: Str, location: Str) [fs, process, env, error] {
  file.write(source)
  checked(file)
  let reported = lint(file, [])?
  assert reported.status.exited_with(1), source + reported.stderr
  assert headers(reported.stderr) == [warning], reported.stderr
  assert f"{location}\n" in reported.stderr, reported.stderr
  assert "the body stays at its eager fallback use; the helper trace and traceback frame are removed" in reported.stderr, reported.stderr
  assert "help: capture the fallible body locally -> try {" in reported.stderr, reported.stderr
  assert "help: remove the private helper with no remaining references" in reported.stderr, reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == expected, source
  checked(file)
  let again = lint(file, [])?
  assert again.status.exited_with(0), again.stderr
  assert headers(again.stderr) == [], again.stderr
  let stable = lint(file, ["--fix"])?
  assert stable.status.exited_with(0), stable.stderr
  assert file.read_text()? == expected
}

proc expect_quiet(file: Path, source: Str) [fs, process, env, error] {
  file.write(source)
  checked(file)
  let reported = lint(file, [])?
  assert reported.status.exited_with(0), source + reported.stderr
  assert headers(reported.stderr) == [], reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert headers(fixed.stderr) == [], fixed.stderr
  assert file.read_text()? == source
}

test test_try_capture_local_read_preserves_fallback_results { |ctx|
  let root = test.temp_dir(ctx, name: "local-capture")?
  let original = fp"{root}/original.xsh"
  let repaired = fp"{root}/capture.xsh"
  let port = fp"{root}/port"
  let source = "proc read_port() [fs, error] -> Result[Int] {\n  let content = p\"port\".read_text()?\n  content.trim().parse_int()?\n}\nlet port = read_port() ?? 8080\nprint \$port\n"
  let expected = "\nlet port = try {\n  let content = p\"port\".read_text()?\n  content.trim().parse_int()?\n} ?? 8080\nprint \$port\n"
  original.write(source)
  expect_repair(repaired, source, expected, "capture.xsh:1:1")
  for case in [
    ReadCase(contents: " 9090\n", expected: "9090\n"),
    ReadCase(contents: "invalid", expected: "8080\n"),
    ReadCase(contents: null, expected: "8080\n"),
  ] {
    if case.contents == null {
      port.remove()
    } else {
      port.write(case.contents ?? "")
    }
    let before = cd (root) { run.capture --text "xsh" $original }?
    let after = cd (root) { run.capture --text "xsh" $repaired }?
    assert before.status.exited_with(0), before.stderr
    assert after.status.exited_with(0), after.stderr
    assert before.stdout == case.expected, before.stdout
    assert after.stdout == before.stdout, after.stdout
    assert before.stderr == "", before.stderr
    assert after.stderr == before.stderr, after.stderr
  }
}

test test_try_capture_repairs_scalar_and_retains_unicode_comments { |ctx|
  let root = test.temp_dir(ctx, name: "local-capture")?
  let file = fp"{root}/capture.xsh"
  expect_repair(file, "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\nprint \$port\n", "\nlet port = try { \"7\".parse_int()? } ?? 8080\nprint \$port\n", "capture.xsh:1:1")
  expect_repair(file, "let label = \"préfix\"\n\nproc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080 # fallback remains\n# Report the observed value.\nprint \$label \$port\n", "let label = \"préfix\"\n\n\nlet port = try { \"7\".parse_int()? } ?? 8080 # fallback remains\n# Report the observed value.\nprint \$label \$port\n", "capture.xsh:3:1")
}

test test_try_capture_refuses_other_references_control_and_non_scalar_bodies { |ctx|
  let root = test.temp_dir(ctx, name: "local-capture")?
  let file = fp"{root}/capture.xsh"
  for source in [
    "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\nlet other = read_port()\n",
    "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\nlet other = {read_port}\n",
    "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\nlet alias = read_port\n",
    "##! Exported helper fixture.\n## Reads the value.\nexport proc read_port() [error] -> Result[Int, Error] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nprint before\nlet port = read_port() ?? 8080\n",
    "# Keep the callable boundary.\nproc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { # explain parsing\n \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "let content = \"7\"\nproc read_port() [error] -> Result[Int] { content.parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port(value: Str = \"7\") [error] -> Result[Int] { value.parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { return \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { let value = retry [] { \"7\".parse_int()? }?; value }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { let value = try { \"7\".parse_int()? }?; value }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { defer { print cleanup }; \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [fs, error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] { \"7\".parse_int()? }\nlet port = read_port() ?? { |_| 8080 }\n",
    "proc read_port() [error] -> Result[Result[Int]] { let value = \"7\".parse_int()?; Ok(Ok(value)) }\nlet port: Result[Int] = read_port() ?? Ok(8080)\n",
    "proc outer() -> Result[Int] { let value = retry [] { return Ok(7) }?; value }\nlet nested = retry [] { Ok(7) }\n",
    "pure empty() -> Unit {}\nproc consume() [error] -> Result[Unit] { assert false }\nlet outcome: Unit = consume() ?? empty()\n",
    "test helper [error] { assert false }\n",
    "proc read_port() [error] -> Result[Int] {\n  let content = if true { \"7\" } else { \"8\" }\n  content.parse_int()?\n}\nlet port = read_port() ?? 8080\n",
    "proc read_port() [error] -> Result[Int] {\n  let contents = [\"7\"]\n  \"7\".parse_int()?\n}\nlet port = read_port() ?? 8080\n",
  ] {
    expect_quiet(file, source)
  }
}

test test_try_capture_keeps_bounded_expression_walk { |ctx|
  let root = test.temp_dir(ctx, name: "local-capture")?
  let file = fp"{root}/capture.xsh"
  expect_repair(file, "proc read_port() [error] -> Result[Int] {\n  let first = \"7\".trim().trim()\n  let second = first.trim().trim()\n  second.trim().trim().parse_int()?\n}\n\nlet port = read_port() ?? 8080\n", "\n\nlet port = try {\n  let first = \"7\".trim().trim()\n  let second = first.trim().trim()\n  second.trim().trim().parse_int()?\n} ?? 8080\n", "capture.xsh:1:1")
  expect_quiet(file, "proc read_port() [error] -> Result[Int] {\n  let first = \"7\".trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim()\n  let second = first.trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim()\n  second.trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().trim().parse_int()?\n}\n\nlet port = read_port() ?? 8080\n")
}
