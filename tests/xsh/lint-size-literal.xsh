const rule = "lint.prefer-size-literal"

type Captured = {status: Status, stdout: Str, stderr: Str}

type RepairCase = {source: Str, expected: Str, literal: Str}

type AdviceCase = {source: Str, literals: List[Str]}

pure headers(stderr: Str) -> List[Str] {
  collect {
    for line in stderr.lines() {
      yield line when line.starts_with("warn[") or line.starts_with("err[") or line.starts_with("note[")
    }
  }
}

pure warning(literal: Str) -> Str {
  f"warn[lint.prefer-size-literal]: a byte count written as a product is the size literal `{literal}`"
}

proc checked(file: Path) [process, env, error] {
  let result = run.capture --text "xsht" check $file
  assert result.status.exited_with(0), result.stderr
}

proc lint(file: Path, flags: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint --only $rule @flags $file
}

test test_size_literal_repairs_products_in_typed_contexts { |ctx|
  let root = test.temp_dir(ctx, name: "size-literal")?
  let file = fp"{root}/size.xsh"
  for case in [
    RepairCase(
      source: "let size: Int = 67108864\nassert size == 64 * 1024 * 1024\n",
      expected: "let size: Int = 67108864\nassert size == 64MiB\n",
      literal: "64MiB",
    ),
    RepairCase(
      source: "let size: Int = 1\nlet small = size < 4 * 1024\n",
      expected: "let size: Int = 1\nlet small = size < 4KiB\n",
      literal: "4KiB",
    ),
    RepairCase(
      source: "let used: Int = 0\nlet raw = used + used / 4 + 1024 * 1024 * 64\n",
      expected: "let used: Int = 0\nlet raw = used + used / 4 + 64MiB\n",
      literal: "64MiB",
    ),
    RepairCase(
      source: "const limit: UInt = 5 * 1024 * 1024 * 1024\n",
      expected: "const limit: UInt = 5GiB\n",
      literal: "5GiB",
    ),
    RepairCase(source: "var chunk: Int = 1024 * 1024\n", expected: "var chunk: Int = 1MiB\n", literal: "1MiB"),
    RepairCase(
      source: "let total: Int = 1\nlet blocks = total / (1024 * 1024)\n",
      expected: "let total: Int = 1\nlet blocks = total / 1MiB\n",
      literal: "1MiB",
    ),
    RepairCase(
      source: "let size: Int = 1\nif ( 1024 * 1024 ) <= size { print big }\n",
      expected: "let size: Int = 1\nif 1MiB <= size { print big }\n",
      literal: "1MiB",
    ),
    RepairCase(
      source: "pure align(n: Int) -> Int { n }\nlet size: Int = 1\nlet padded = align(4 * 1024 + size)\n",
      expected: "pure align(n: Int) -> Int { n }\nlet size: Int = 1\nlet padded = align(4KiB + size)\n",
      literal: "4KiB",
    ),
    RepairCase(
      source: "let big: Int = 2 * 1024 * 1024 * 1024 * 1024\n",
      expected: "let big: Int = 2048GiB\n",
      literal: "2048GiB",
    ),
    RepairCase(
      source: "let image = p\"image\"\nlet size: Int = 20 * 1024 * 1024\nimage.truncate(size)\n",
      expected: "let image = p\"image\"\nlet size: Int = 20MiB\nimage.truncate(size)\n",
      literal: "20MiB",
    ),
  ] {
    file.write(case.source)
    let reported = lint(file, [])?
    assert reported.status.exited_with(1), case.source + reported.stderr
    assert headers(reported.stderr) == [warning(case.literal)], reported.stderr
    assert f"help: use the size literal -> {case.literal}" in reported.stderr, reported.stderr
    let fixed = lint(file, ["--fix"])?
    assert fixed.status.exited_with(0), fixed.stderr
    assert file.read_text()? == case.expected, case.source
    checked(file)
    let again = lint(file, [])?
    assert again.status.exited_with(0), again.stderr
    assert headers(again.stderr) == [], again.stderr
    let stable = lint(file, ["--fix"])?
    assert stable.status.exited_with(0), stable.stderr
    assert file.read_text()? == case.expected
  }
}

test test_size_literal_advice_keeps_inferred_types_and_layout { |ctx|
  let root = test.temp_dir(ctx, name: "size-literal")?
  let file = fp"{root}/size.xsh"
  for case in [
    AdviceCase("let chunk = 1024 * 1024\n", ["1MiB"]),
    AdviceCase("var remaining = 8 * 1024\n", ["8KiB"]),
    AdviceCase("let image = p\"image\"\nimage.truncate(128 * 1024 * 1024)?\n", ["128MiB"]),
    AdviceCase("let sizes = [4 * 1024, 8 * 1024]\n", ["4KiB", "8KiB"]),
    AdviceCase("run head -c (64 * 1024) file\n", ["64KiB"]),
    AdviceCase("proc reserve() { return 16 * 1024 * 1024 }\n", ["16MiB"]),
    AdviceCase("let size: Int = 1\nlet ok = size == 64 *\n  1024 * 1024\n", ["64MiB"]),
    AdviceCase(
      "proc range(start: Int, count: Int) -> Int { return count }\nfp\"range-shadow-output\".truncate(range(0, 5 * 1024 * 1024))?\n",
      [
        "5MiB",
      ],
    ),
  ] {
    file.write(case.source)
    checked(file)
    let reported = lint(file, [])?
    assert reported.status.exited_with(1), case.source + reported.stderr
    let wanted = [warning(literal) for literal in case.literals]
    assert headers(reported.stderr) == wanted, reported.stderr
    assert reported.stderr.split("a size literal is `UInt` and the product is `Int`").len() == case.literals.len() + 1, reported.stderr
    assert "help: " not in reported.stderr, reported.stderr
    let fixed = lint(file, ["--fix"])?
    assert fixed.status.exited_with(1), fixed.stderr
    assert headers(fixed.stderr) == wanted, fixed.stderr
    assert file.read_text()? == case.source
  }
}

test test_size_literal_leaves_other_products_and_iteration_counts { |ctx|
  let root = test.temp_dir(ctx, name: "size-literal")?
  let file = fp"{root}/size.xsh"
  for source in [
    "let megabytes: Int = 2\nlet bytes = megabytes * 1024 * 1024\n",
    "let megabytes: Int = 2\nlet bytes = 1024 * 1024 * megabytes\n",
    "let page_size: Int = 4096\nlet bytes = 4 * page_size\n",
    "let millis = 60 * 1000\n",
    "let pixels = 1920 * 1080\n",
    "let total = 2 * 8 * 1024\n",
    "let mode = 0o2000 * 1024\n",
    "let scaled = 1.5 * 1024.0\n",
    "let sized = 4KiB * 1024\n",
    "let offset = -4 * 1024\n",
    "let chunk = 64KiB\n",
    "let indexes = range(0, 5 * 1024 * 1024)\n",
  ] {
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
}
