test test_cleanup_stdin_observes_the_standard_signal_wait_gate { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux signal and FIFO behavior")
    return
  }
  let xsh = ctx.xsh_bin
  let script = test.temp_file(
    ctx,
    name: "cleanup-read.xsh",
    contents: bytes.from_text(r"""let marker = Path(args[0])
let me = process.current_pid()?
defer {
  marker.write("ready")
  print (io.stdin_line()?)
}
on USR1 [io] {
  print "hook"
}
process.kill(me, signal: "USR1")?
for _ in range(200) { time.sleep(10ms) }
print "unreachable"
"""),
  )?
  let drive = r"""mkfifo "$3" || exit 20
"$0" "$1" "$2" < "$3" &
child=$!
exec 3>"$3"
left=300
while [ ! -e "$2" ] && [ "$left" -gt 0 ]; do
  kill -0 "$child" 2>/dev/null || break
  sleep .01
  left=$((left - 1))
done
test -e "$2" || { kill -KILL "$child" 2>/dev/null; wait "$child"; exit 21; }
sleep .2
if [ "$4" = escalate ]; then
  kill -TERM "$child" || exit 22
else
  printf '%s\n' continued >&3 2>/dev/null || :
fi
wait "$child"
"""
  for mode in ["continue", "escalate"] {
    let root = test.temp_dir(ctx, name: mode)?
    let marker = fp"{root}/ready"
    let fifo = fp"{root}/input"
    let output = run.capture --text --timeout=8s sh -c $drive $xsh $script $marker $fifo $mode
    assert output.status.exited_with(128 + process.signal("USR1")?.number), output.stderr
    let expected = if mode == "continue" { "hook\ncontinued\n" } else { "hook\n" }
    assert output.stdout == expected, output.stdout + output.stderr
    let expected_stderr = if mode == "continue" { "" } else { "signal TERM escalated cleanup after USR1\n" }
    assert output.stderr == expected_stderr, output.stderr
  }
}
