const MILLISECOND = 1000 * 1000

# Burns CPU for 200ms while holding 64 MiB.
proc busy_script(ctx: TestContext) [fs, error] -> Result[Path] {
  test.temp_file(
    ctx,
    name: "busy.xsh",
    contents: b"""var block = b"x"
while block.len() < 64MiB {
  block = bytes.concat([block, block])
}

let deadline = time.monotonic()? + 200 * 1000 * 1000
var spins = 0
while time.monotonic()? < deadline {
  spins += 1
}

assert block.len() > 0 and spins > 0
""",
  )
}

test test_status_usage_reports_a_busy_child { |ctx|
  let script = busy_script(ctx)?
  let status = run.status $ctx.xsh_bin $script
  assert status.exited_with(0)

  let usage = status.usage()?
  assert usage.user_ns + usage.system_ns >= 20 * MILLISECOND
  assert usage.user_ns + usage.system_ns < 60000 * MILLISECOND
  assert usage.max_rss_bytes >= 64MiB
  assert usage.max_rss_bytes < 4GiB
}

test test_status_usage_of_a_waited_child { |ctx|
  let script = busy_script(ctx)?
  let handle = spawn run $ctx.xsh_bin $script ?
  let usage = (wait handle ?).usage()?
  assert usage.user_ns + usage.system_ns >= 20 * MILLISECOND
  assert usage.max_rss_bytes >= 64MiB
}

test test_status_usage_covers_every_pipeline_segment { |ctx|
  let script = busy_script(ctx)?
  let alone = run.status $ctx.xsh_bin $script
  let piped = run.status $ctx.xsh_bin $script | run true
  assert piped.usage()?.user_ns + piped.usage()?.system_ns >= 20 * MILLISECOND
  assert piped.usage()?.max_rss_bytes >= 64MiB
  assert alone.usage()?.max_rss_bytes >= 64MiB
}

test test_status_usage_includes_waited_descendants { |ctx|
  let script = busy_script(ctx)?
  let usage = (run.status sh -c "\"$0\" \"$1\"; true" $ctx.xsh_bin $script).usage()?
  assert usage.user_ns + usage.system_ns >= 20 * MILLISECOND
  assert usage.max_rss_bytes >= 64MiB
}

test test_status_usage_fails_when_nothing_ran {
  let status = run.status xsh-no-such-command
  assert status.usage() is Err(_)
}
