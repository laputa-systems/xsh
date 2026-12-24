# Linux procfs CPU progress lets the signal sender prove it overlapped the
# long call instead of relying on a sleep or a later checkpoint.
const BODY = """
  let me = process.current_pid()?
  let rows = [\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"] |> repeat(2000000)
  let text = rows.join(\"\")
  run sh -c r\"\"\"pid=\$1
  receipt=\$2
  read -r line < /proc/\$pid/stat || exit 1
  set -- \${line##*) }
  baseline=\${12}
  (
    count=0
    while [ \"\$count\" -lt 2000 ]; do
      read -r line < /proc/\$pid/stat || exit 1
      set -- \${line##*) }
      if [ \"\$((\${12} - baseline))\" -ge 3 ]; then
        before=\$(date +%s%6N); kill -USR1 \"\$pid\" || exit 1; after=\$(date +%s%6N); printf '%s %s\\n' \"\$before\" \"\$after\" > \"\$receipt\"
        exit
      fi
      count=\$((count + 1))
      sleep 0.001
    done
  ) > /dev/null 2>&1 &
  \"\"\" sh (me) (args[0])
  let value = [text] |> map { |s| 8 / (REPLACED.byte_len() - 2 * s.byte_len()) } |> collect()
  print value.len()

  """
# No checkpoint runs inside a replacement of plain text. A regex search has them.
const PLAIN = """s.replace(\"a\", with: \"bb\")"""
const REGEX = """rx\"a\".replace(s, with: \"bb\")"""

# The hook mutates its registration snapshot, not the root frame's live slot.
# Both early delivery and the materialized-map checkpoint must preserve that.
const CAPTURE_EXIT7 = r"""var captured: Int = 1
defer { print f"defer {captured}" }
on USR1 [io] { print f"hook {captured}"; captured = 77; print f"hook changed {captured}"; exit 7 }
captured = 2
"""
const CAPTURE_EXIT0 = r"""var captured: Int = 1
errdefer { print f"errdefer {captured}" }
defer { print f"defer {captured}" }
on USR1 [io] { print f"hook {captured}"; captured = 77; print f"hook changed {captured}"; exit 0 }
captured = 2
"""

# BusyBox date prints whole seconds for %6N, which cannot order the signal.
proc can_time_the_overlap() -> Bool {
  guard system.uname()?.sysname == "Linux" else { return false }
  let microseconds = run.text date "+%6N"
  microseconds.trim().byte_len() == 6
}

proc expect_overlap(ctx: TestContext, prefix: Str, status: Int, stdout: Str, name: Str, declined = false, interrupted = false) {
  let source = prefix + BODY.replace("REPLACED", with: if interrupted { REGEX } else { PLAIN })
  let method = if interrupted { "Regex.replace" } else { "Str.replace" }
  let receipt = test.temp_path(ctx, name: f"{name}.receipt")
  let trace = test.temp_path(ctx, name: f"{name}.trace")
  let output = test.run_xsht_trace(
    ctx,
    source,
    ["--raw", "--trace-limit", "10000", "--trace-file", trace.display()],
    script_args: [receipt.display()],
    env: {XSH_PREPARED_CACHE: "off"},
    name: f"{name}.xsh",
  )?
  assert output.status == status, output.stderr
  assert output.stdout == stdout, output.stdout
  if declined {
    assert "stream stage `map` item 0 failed: division by zero" in output.stderr, output.stderr
  } else {
    assert output.stderr.is_empty(), output.stderr
  }

  let lines = trace.read_lines()?
  let calls = [line for line in lines if f"kind=method.result name=\"{method}\"" in line]
  assert calls.len() == 1, lines.join("\n")
  let start = calls[0].split("start_us=")[1].split(" ")[0] as Int
  let duration = calls[0].split("duration_us=")[1].split(" ")[0] as Int
  let sent = receipt.read_text()?.trim().split(" ")
  assert sent.len() == 2
  let before = sent[0] as Int
  let after = sent[1] as Int
  assert start < before and before <= after, f"the signal came before {method}: {start} {before} {after}"
  assert interrupted or after < start + duration - 100000, f"signal did not overlap {method}: {start} {before} {after} {duration}"
  assert [line for line in lines if "kind=signal.received" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.enter" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.exit" in line].len() == 1
  assert [line for line in lines if "trace incomplete" in line].is_empty(), lines.join("\n")
  let map_exits = [line for line in lines if "kind=stream.stage.exit name=\"map\"" in line]
  let collect_exits = [line for line in lines if "kind=stream.stage.exit name=\"collect\"" in line]
  assert map_exits.len() == 1
  assert collect_exits.len() == 1
  if declined {
    let items = [line for line in lines if "kind=stream.item.error" in line]
    let terminal = [line for line in lines if "kind=runtime.error" in line]
    assert items.len() == 1 and terminal.len() == 1, lines.join("\n")
    assert "division-by-zero" in items[0] and "division-by-zero" in terminal[0]
    assert "division-by-zero" in map_exits[0] and "division-by-zero" in collect_exits[0]
  } else {
    assert [line for line in lines if "kind=stream.item.error" in line or "kind=runtime.error" in line].is_empty(), lines.join(
      "\n",
    )
    assert f"script aborted with status {status}" in map_exits[0]
    assert f"script aborted with status {status}" in collect_exits[0]
  }
}

test test_signal_before_materialized_map_fault_owns_outcome { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  expect_overlap(ctx, "on USR1 [io] { print \"hook\"; exit 7 }\n", 7, "hook\n", "map-signal")
}

test test_signal_exit_zero_before_map_fault_preserves_root_cleanup_policy { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  let prefix = "errdefer { print \"root errdefer\" }\ndefer { print \"root defer\" }\non USR1 [io] { print \"hook\"; exit 0 }\n"
  expect_overlap(ctx, prefix, 0, "hook\nroot defer\nroot errdefer\n", "map-signal-zero")
}

test test_materialized_map_fault_without_pending_signal_keeps_item_error { |ctx|
  let source = r"""on USR1 [io] { print "hook"; exit 7 }
let value = ["aaa"] |> map { |s| 8 / (rx"a".replace(s, with: "b").byte_len() - s.byte_len()) } |> collect()
print value.len()
"""
  let output = test.run_xsht_trace(ctx, source, ["--raw"], env: {XSH_PREPARED_CACHE: "off"})?
  assert output.status == 3, output.stderr
  assert output.stdout.is_empty(), output.stdout
  assert "stream stage `map` item 0 failed: division by zero" in output.stderr, output.stderr
  assert "kind=stream.item.error" in output.stderr
  assert "kind=signal.received" not in output.stderr
}

proc expect_early_capture(ctx: TestContext, prefix: Str, status: Int, stdout: Str, name: Str) {
  let trace = test.temp_path(ctx, name: f"{name}.trace")
  let source = prefix + "let me = process.current_pid()?\nprocess.kill(me, signal: \"USR1\")?\nprint \"unreachable\"\n"
  let output = test.run_xsht_trace(
    ctx,
    source,
    ["--raw", "--trace-file", trace.display()],
    env: {XSH_PREPARED_CACHE: "off"},
    name: f"{name}.xsh",
  )?
  assert output.status == status, output.stderr
  assert output.stdout == stdout, output.stdout
  assert output.stderr.is_empty(), output.stderr
  let lines = trace.read_lines()?
  assert [line for line in lines if "kind=signal.received" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.enter" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.exit" in line].len() == 1
  assert [line for line in lines if "kind=stream.item.error" in line or "kind=runtime.error" in line or "trace incomplete" in line].is_empty(), lines.join(
    "\n",
  )
}

test test_materialized_map_signal_preserves_captured_int_snapshot_and_live_defer { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  let stdout = "hook 1\nhook changed 77\ndefer 2\n"
  expect_early_capture(ctx, CAPTURE_EXIT7, 7, stdout, "capture-early")
  expect_overlap(ctx, CAPTURE_EXIT7, 7, stdout, "capture-map")
}

test test_materialized_map_signal_exit_zero_preserves_captured_int_cleanup { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  let stdout = "hook 1\nhook changed 77\ndefer 2\nerrdefer 2\n"
  expect_early_capture(ctx, CAPTURE_EXIT0, 0, stdout, "capture-zero-early")
  expect_overlap(ctx, CAPTURE_EXIT0, 0, stdout, "capture-zero-map")
}

test test_materialized_map_without_signal_preserves_live_captured_int_defer { |ctx|
  let source = CAPTURE_EXIT7 + r"""let value = ["aaa"] |> map { |s| 8 / (rx"a".replace(s, with: "b").byte_len() - s.byte_len()) } |> collect()
print value.len()
"""
  let output = test.run_xsht_trace(ctx, source, ["--raw"], env: {XSH_PREPARED_CACHE: "off"})?
  assert output.status == 3, output.stderr
  assert output.stdout == "defer 2\n", output.stdout
  assert "stream stage `map` item 0 failed: division by zero" in output.stderr, output.stderr
  assert "kind=stream.item.error" in output.stderr
  assert "kind=signal.received" not in output.stderr
}

test test_materialized_map_signal_declines_non_int_captured_root { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  let prefix = r"""var captured: Str = "1"
defer { print f"defer {captured}" }
on USR1 [io] { print f"hook {captured}"; captured = "77"; print f"hook changed {captured}"; exit 7 }
captured = "2"
"""
  expect_overlap(ctx, prefix, 3, "hook 1\nhook changed 77\ndefer 2\n", "capture-str-decline", declined: true)
  expect_overlap(ctx, prefix, 7, "hook 1\nhook changed 77\ndefer 2\n", "capture-str-regex", interrupted: true)
}

test test_materialized_map_signal_declines_multiple_captured_int_slots { |ctx|
  guard can_time_the_overlap() else {
    test.skip("needs Linux procfs CPU progress and a date that prints microseconds")
    return
  }
  let prefix = r"""var captured: Int = 1
var second: Int = 11
defer { print f"defer {captured} second {second}" }
on USR1 [io] { print f"hook {captured} second {second}"; captured = 77; second = 88; print f"hook changed {captured}"; exit 7 }
captured = 2
second = 22
"""
  expect_overlap(
    ctx,
    prefix,
    3,
    "hook 1 second 11\nhook changed 77\ndefer 2 second 22\n",
    "capture-two-decline",
    declined: true,
  )
}
