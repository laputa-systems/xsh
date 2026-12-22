test test_stream_timeout_reaps_regrouped_stopped_producer { |ctx|
  let root = test.temp_dir(ctx, name: "stream-timeout-group")?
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
run printf "ready\n"
process.kill(pid, signal: "STOP")
""")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write(r"""let xsh = args[0]
let producer = args[1]
let marker = Path(args[2])
let rows = run.stream --text --timeout=1s $xsh $producer -- $marker ${args[3]} ?
var count = 0
let result = try {
  for row in rows { assert row == "ready"; count += 1 }
}
if let Err(err) = result { assert err is ProcessError.Timeout, err.message } else { assert false, "expected stream timeout" }
assert count == 1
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
    assert output.stderr.is_empty(), output.stderr
  }
}
