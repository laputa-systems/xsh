pure editing_fixture(count: Int, final_line: Str) -> Bytes {
  let bodies = [
    f"pure pick_{index}" + "(n: Int) -> Int {\n  let chosen = match n {\n    1 => 10,\n    else => 20,\n  }\n  " + final_line + "\n}\n\n"
    for index in range(count)
  ]
  bytes.from_text(bodies.join("") + r"""print ${pick_0(1)}
""")
}

proc interrupt_edit(
  ctx: TestContext, root: Path, arguments: List[Str], signal: Str, limit_ms: Int,
) {
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  # Prime the executable before timing, particularly for macOS first-launch
  # assessment. The same warmup and live-child check guard both CLI cases.
  let warmup = process.command_argv(
    xsht, [xsht, "help"], cwd: root, stdout: p"/dev/null", stderr: p"/dev/null", timeout: 20s,
  )
  assert process.run(warmup)?.exited_with(0), "xsht help did not launch"

  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(xsht, [xsht, @arguments], cwd: root, stdout:, stderr:)
  let child = spawn command?
  defer child.cancel(signal: "KILL", kill_after: 0ms)
  time.sleep(300ms)
  assert process.wait_timeout([child], 0ms)? == null, "xsht finished before the signal"
  process.kill(child.pid, signal:)
  let started = time.monotonic()?
  guard let done = process.wait_timeout([child], time.millis(limit_ms))? else {
    fail f"xsht did not respond to SIG{signal} in {limit_ms} ms"
  }
  let elapsed = time.monotonic()? - started
  let expected = 128 + process.signal(signal)?.number
  assert done.status.exited_with(expected), stderr.read_text()?
  assert stdout.read_bytes()?.is_empty()
  assert f"interrupted by SIG{signal}" in stderr.read_text()?
  assert elapsed < limit_ms * 1000000, f"SIG{signal} response took {elapsed} ns"
}

test test_lint_fix_cancellation_writes_no_file { |ctx|
  let source = editing_fixture(1000, "chosen + 1")
  for signal in ["TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"lint-cancel-{signal}")?
    for index in range(96) {
      fp"{root}/module_{index}.xsh".write(source)
    }
    interrupt_edit(ctx, root, ["lint", "--fix", "."], signal, 10000)
    for index in range(96) {
      let path = fp"{root}/module_{index}.xsh"
      assert path.read_bytes()? == source, f"SIG{signal} changed {path}"
    }
  }
}

test test_fmt_cancellation_during_one_large_file_is_prompt_and_writes_no_file { |ctx|
  let source = editing_fixture(100000, "chosen   + 1")
  for signal in ["TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"fmt-cancel-{signal}")?
    let path = fp"{root}/large.xsh"
    path.write(source)
    interrupt_edit(ctx, root, ["fmt", "large.xsh"], signal, 1000)
    assert path.read_bytes()? == source, f"SIG{signal} changed {path}"
  }
}
