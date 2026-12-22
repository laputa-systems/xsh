test test_break_reaps_process_stream_before_continuing { |ctx|
  test.expect(ctx, r"""var pid = 0
let rows = run.stream --text sh -c "printf '%s\\n' $$; exec sleep 30 2>/dev/null" ?
for row in rows {
  pid = row as Int
  break
}
assert pid > 0
test.error_kind(process.kill(pid, signal: "0"), "process-missing")
""", status: 0)?
}

test test_failed_notify_spawns_release_pipe_descriptors { |ctx|
  return when system.uname()?.sysname != "Linux"
  let worker = fp"{test.temp_dir(ctx, name: "failed-notify-spawn")?}/worker"
  worker.write("#!/xsh-missing-interpreter\n", mode: 0o755)
  test.expect(ctx, r"""proc descriptor_count() [fs, error] -> Int {
  fs.children(p"/proc/self/fd")? |> count()
}
let worker = Path(args[0])
let command = process.command_argv(worker, [worker])
let before = descriptor_count()
for _ in range(32) {
  assert unix.spawn_process_group(command, notify: true) is Err(_)
}
assert descriptor_count() == before
""", status: 0, args: [worker])?
}

test test_break_reaps_producer_that_leaves_its_group { |ctx|
  let root = test.temp_dir(ctx, name: "stream-group")?
  let producer = fp"{root}/producer.xsh"
  producer.write(r"""let pid = process.current_pid()?
process.set_group_id(pid, process.group_id(process.parent_pid()?)?)
print $pid
io.flush_stdout()?
process.kill(pid, signal: "STOP")
""")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write(r"""let xsh = args[0]
let producer = args[1]
var pid = 0
for row in run.stream --text $xsh $producer {
  pid = row as Int
  break
}
assert pid > 0
test.error_kind(process.kill(pid, signal: "0"), "process-missing")
""")
  let xsh = fp"{env.get_or("XSH_TEST_XSH_BIN", ctx.xsh_bin.display())?}"
  let output = run.capture --text --timeout=5s ${xsh} $consumer -- ${ctx.xsh_bin} $producer
  assert output.status.ok, output.stderr
}
