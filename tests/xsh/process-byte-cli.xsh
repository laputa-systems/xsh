proc drive(ctx: TestContext, source: Str, arguments: List[Path] = []) -> Result[Bytes] {
  let xsh = ctx.xsh_bin
  let peer = fp"{ctx.file.parent().parent()}/fixtures/runtime/process-byte-probe.xsh".resolve()?
  let child = test.temp_file(ctx, name: "process-byte-driver.xsh", contents: bytes.from_text(source))?
  let output = run.capture --bytes --timeout=10s $xsh $child -- $xsh $peer @arguments
  assert output.status.ok, output.stderr.utf8() ?? "process driver emitted invalid UTF-8 on stderr"
  Ok(output.stdout)
}

test test_bytes_stdin_capture_drains_both_outputs_while_feeding_large_input { |ctx|
  let output = drive(ctx, r"""
let xsh = Path(args[0])
let peer = Path(args[1])
let payload = bytes.concat([b"a\0\xff\n", bytes.zero(2097152)?])
let copied = run.capture --bytes --timeout=3s (xsh) (peer) bytes-echo stderr < (payload) ?
if copied.stderr != payload { error.fail("stderr payload changed")? }
io.write_stdout_bytes(copied.stdout)?
""")?
  assert output == bytes.concat([b"a\0\xff\n", bytes.zero(2097152)?])
}

test test_bytes_stdin_early_close_and_first_pipeline_keep_success_status { |ctx|
  let output = drive(ctx, r"""
let xsh = Path(args[0])
let peer = Path(args[1])
let payload = bytes.zero(1048576)?
let copied = run.bytes --timeout=3s (xsh) (peer) bytes-prefix 1 < (payload) ?
io.write_stdout_bytes(copied)?
run (xsh) (peer) bytes-echo < b"pipe\0\xff" | run cat
""")?
  assert output == b"\0pipe\0\xff"
}

test test_bytes_stdin_owned_spawn_feeds_before_wait_and_closes_on_timeout_or_cancel { |ctx|
  let root = test.temp_dir(ctx, name: "owned-byte-stdin")?
  let output = drive(ctx, r"""
let xsh = Path(args[0])
let peer = Path(args[1])
let payload = bytes.zero(262144)?
let marker = Path(args[2])
let ready = Path(args[3])
let handle = spawn run --timeout=3s (xsh) (peer) bytes-sink-marker (marker) < (payload) ?
var attempts = 0
while marker.exists()? == false and attempts < 200 { time.sleep(10ms)?; attempts += 1 }
let contents = marker.read_text()?
print $contents
let completed = wait handle?
let timed = spawn run --timeout=20ms (xsh) (peer) ready-sleep (ready) < (payload) ?
let failure = wait timed
if failure is Ok(_) { error.fail("timeout expected")? }
let cancelled = spawn run (xsh) (peer) ready-sleep (ready) < (payload) ?
cancelled.cancel(kill_after: 0ms)?
""", [fp"{root}/marker", fp"{root}/ready"])?
  assert output == b"262144\n"
}

test test_process_argv_words_command_argv_and_run_execute { |ctx|
  let output = drive(ctx, r"""
let xsh = Path(args[0])
let peer = Path(args[1])
let words = process.argv_words("show show-argv ignored 'two words' escaped\\ space")?
let command = process.command_argv(xsh, [words[0], peer, @words[1..]])
let status = process.run(command)?
let env_command = process.command_argv("printenv", ["printenv", "XSH_PLAN"], Path("."), {XSH_PLAN: "ready"})
let env_status = process.run(env_command)?
let false_status = process.run(process.command_argv("false", ["false"]))?
print ${status.ok} ${env_status.ok} ${false_status.exited_with(1)}
""")?
  assert output == b"69676e6f726564\n74776f20776f726473\n65736361706564207370616365\nready\ntrue true true\n"
}
