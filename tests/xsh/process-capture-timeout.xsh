test test_capture_timeout_reaps_regrouped_child { |ctx|
  let root = test.temp_dir(ctx, name: "capture-timeout-group")?
  let producer = fp"{root}/producer.xsh"
  producer.write(r"""let pid = process.current_pid()?
if args[1] == "regroup" {
  let parent_group = process.group_id(process.parent_pid()?)?
  process.set_group_id(pid, parent_group)
  assert process.group_id(pid)? == parent_group
} else {
  assert process.group_id(pid)? == pid
}
fp"{args[0]}".write(f"{pid}\n")
process.kill(pid, signal: "STOP")
""")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write(r"""let xsh = args[0]
let producer = args[1]
let marker = fp"{args[2]}"
let captured = try run.capture --text --timeout=1s $xsh $producer -- $marker ${args[3]}
if let Err(err) = captured {
  assert err is ProcessError.Timeout, err.message
} else {
  assert false, "expected capture timeout"
}
let pid = marker.read_text()?.trim() as Int
assert pid > 0
assert process.kill(pid, signal: "0") is Err(_)
print "reaped"
""")
  for mode in ["own-group", "regroup"] {
    let marker = fp"{root}/{mode}"
    let output = run.capture --text --timeout=5s ${ctx.xsh_bin} $consumer -- ${ctx.xsh_bin} $producer $marker $mode
    assert output.status.ok, output.stderr
    assert output.stdout == "reaped\n"
    assert output.stderr == ""
  }
}
