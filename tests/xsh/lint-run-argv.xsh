const head = "proc launch(argv: List[Str]) [process, error] -> Result[Status, ProcessError] {\n"
const rule = "lint.prefer-run-argv"
const warning = "warn[lint.prefer-run-argv]: a command vector is rebuilt to be run; `run.status @argv ?` runs it"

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

proc lint(file: Path, flags: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint --only $rule @flags $file
}

test test_run_argv_rewrites_whole_values { |ctx|
  let root = test.temp_dir(ctx, name: "run-argv")?
  let file = fp"{root}/command.xsh"
  for case in [
    {
      body: "  let status = process.run(process.command_argv(argv[0], argv))?\n  Ok(status)\n}\n",
      expected: "  let status = run.status @argv ?\n  Ok(status)\n}\n",
      count: 1,
    },
    {
      body: "  var status: Status = process.run(process.command_argv(argv[0], argv))?\n  status = process.run(process.command_argv(argv[0], argv))?\n  Ok(status)\n}\n",
      expected: "  var status: Status = run.status @argv ?\n  status = run.status @argv ?\n  Ok(status)\n}\n",
      count: 2,
    },
  ] {
    file.write(head + case.body)
    checked(file)
    let reported = lint(file, [])?
    assert reported.status.exited_with(1), reported.stderr
    assert headers(reported.stderr) == [warning for _ in range(case.count)], reported.stderr
    assert reported.stderr.split("help: run the vector").len() == case.count + 1, reported.stderr
    let fixed = lint(file, ["--fix"])?
    assert fixed.status.exited_with(0), fixed.stderr
    let expected = head + case.expected
    assert file.read_text()? == expected
    checked(file)
    let again = lint(file, [])?
    assert again.status.exited_with(0), again.stderr
    assert headers(again.stderr) == [], again.stderr
    let stable = lint(file, ["--fix"])?
    assert stable.status.exited_with(0), stable.stderr
    assert file.read_text()? == expected
  }
}

test test_run_argv_nested_values_warn_without_a_fix { |ctx|
  let root = test.temp_dir(ctx, name: "run-argv")?
  let file = fp"{root}/command.xsh"
  for body in [
    "  Ok(process.run(process.command_argv(argv[0], argv))?)\n}\n",
    "  let both = [process.run(process.command_argv(argv[0], argv))?]\n  Ok(both[0])\n}\n",
  ] {
    let source = head + body
    file.write(source)
    checked(file)
    let reported = lint(file, [])?
    assert reported.status.exited_with(1), reported.stderr
    assert headers(reported.stderr) == [warning], reported.stderr
    assert "help: " not in reported.stderr, reported.stderr
    let fixed = lint(file, ["--fix"])?
    assert fixed.status.exited_with(1), fixed.stderr
    assert headers(fixed.stderr) == [warning], fixed.stderr
    assert file.read_text()? == source
    checked(file)
  }
}

test test_run_argv_leaves_other_command_plans_unchanged { |ctx|
  let root = test.temp_dir(ctx, name: "run-argv")?
  let file = fp"{root}/command.xsh"
  for body in [
    "  let status = process.run(process.command_argv(\"busybox\", argv))?\n  Ok(status)\n}\n",
    "  let status = process.run(process.command_argv(argv[1], argv))?\n  Ok(status)\n}\n",
    "  let status = process.run(process.command_argv(argv[0], argv, p\"/\"))?\n  Ok(status)\n}\n",
    "  process.run(process.command_argv(argv[0], argv))\n}\n",
    "  let other = [\"true\"]\n  let status = process.run(process.command_argv(other[0], argv))?\n  Ok(status)\n}\n",
  ] {
    let source = head + body
    file.write(source)
    checked(file)
    let reported = lint(file, [])?
    assert reported.status.exited_with(0), reported.stderr
    assert headers(reported.stderr) == [], reported.stderr
    let fixed = lint(file, ["--fix"])?
    assert fixed.status.exited_with(0), fixed.stderr
    assert headers(fixed.stderr) == [], fixed.stderr
    assert file.read_text()? == source
  }
}
