# Linux procfs CPU progress lets the signal sender prove it overlapped the
# long Regex.replace call instead of relying on a sleep or a later checkpoint.
const BODY = """
  let me = process.current_pid()?
  let rows = [\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"] |> repeat(500000)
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
  let value = [text] |> map { |s| 8 / (rx\"a\".replace(s, with: \"b\").byte_len() - s.byte_len()) } |> collect()
  print value.len()

  """

proc expect_overlap(ctx: TestContext, source: Str, status: Int, stdout: Str, name: Str) [fs, process, error] {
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
  assert output.stderr.is_empty(), output.stderr
  let lines = trace.read_lines()?
  let calls = [line for line in lines if "kind=method.result name=\"Regex.replace\"" in line]
  assert calls.len() == 1, lines.join("\n")
  let start = calls[0].split("start_us=")[1].split(" ")[0] as Int
  let duration = calls[0].split("duration_us=")[1].split(" ")[0] as Int
  let sent = receipt.read_text()?.trim().split(" ")
  assert sent.len() == 2
  let before = sent[0] as Int
  let after = sent[1] as Int
  assert start < before and before <= after and after < start + duration - 100000, f"signal did not overlap Regex.replace: {start} {before} {after} {duration}"
  assert [line for line in lines if "kind=signal.received" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.enter" in line].len() == 1
  assert [line for line in lines if "kind=signal.hook.exit" in line].len() == 1
  assert [line for line in lines if "kind=stream.item.error" in line or "kind=runtime.error" in line or "trace incomplete" in line].is_empty(), lines.join(
    "\n",
  )
  assert [line for line in lines if "kind=stream.stage.exit name=\"map\"" in line].len() == 1
  assert [line for line in lines if "kind=stream.stage.exit name=\"collect\"" in line].len() == 1
}

test test_signal_before_materialized_map_fault_owns_outcome { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("overlap receipt uses Linux procfs CPU progress")
    return
  }
  expect_overlap(ctx, "on USR1 [io] { print \"hook\"; exit 7 }\n" + BODY, 7, "hook\n", "map-signal")
}

test test_signal_exit_zero_before_map_fault_preserves_root_cleanup_policy { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("overlap receipt uses Linux procfs CPU progress")
    return
  }
  let prefix = "errdefer { print \"root errdefer\" }\ndefer { print \"root defer\" }\non USR1 [io] { print \"hook\"; exit 0 }\n"
  expect_overlap(ctx, prefix + BODY, 0, "hook\nroot defer\nroot errdefer\n", "map-signal-zero")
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
