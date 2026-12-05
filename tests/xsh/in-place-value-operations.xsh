test test_scanned_values_under_deadline_pipeline_and_signal_hook { |ctx|
  let marker = test.temp_path(ctx, name: "scan-started")
  let output = test.expect(ctx, r"""pure scan(data: Bytes, at: Int) -> Int {
  let field = data[at..at + 2]
  return field.trim().len() + (field.byte_at(0) ?? 0)
}
on USR1 [process] {
  print scan(b"cab", 1)
  exit 0
}
let fields = within 30s {
  range(3) |> map { |at| scan(b"cab", at) } |> collect()
}
assert fields? == [101, 99, 99]
var items = [1, 2]
let before = items
items = items.push(items.get(0)?)
assert items == [1, 2, 1] and before == [1, 2]
let marker = Path(args[0])
let pid = process.current_pid()?
let sender = spawn run sh -c "while ! test -f \"$1\"; do sleep 0.01; done; kill -USR1 $2" sh $marker $pid ?
var iterations = 0
while iterations < 1000000 {
  iterations += b"x"[0..1].trim().len()
  if iterations == 1 { marker.touch()? }
}
let _ = wait sender
""", status: 0, args: [marker])?
  assert output.stdout == "99\n"
}

test test_value_operation_errors_keep_their_sites { |ctx|
  let index = test.expect(ctx, r"""pure index_at(values: List[Int], at: Int) -> Result[Int] {
  let size = values.get(at)?
  Ok(size)
}
let value = index_at([1], 2)?
""", status: 3, stderr: ["err: index-out-of-bounds: list index 2 is out of bounds\n", ":2:14-2:29\ncall path:\n  1. pure index_at at ", ":5:13-5:29\n"])?
  assert index.stdout == ""
  let section = r"""pure section(value: Str, start: Int, size: Int) -> Str {
  value.byte_slice(start, length: size)
}
"""
  for case in [
    {args: "-1, 1", reason: "offset cannot be negative"},
    {args: "3, 1", reason: "offset is past end of text"},
    {args: "0, -1", reason: "length cannot be negative"},
    {args: "1, 1", reason: "slice must align to UTF-8 boundaries"},
    {args: "0, 1", reason: "slice must align to UTF-8 boundaries"},
  ] {
    let script = section + f"print section(\"é\", {case.args})\n"
    let output = test.expect(ctx, script, status: 3, stderr: [f"err: text-byte-slice: {case.reason}\n", ":2:3-2:40\n"])?
    assert output.stdout == ""
  }
  let overflow = test.expect(ctx, r"""pure size(value: Bytes, offset: Int) -> Int { offset + value.len() }
print size(b"x", 9223372036854775807)
""", status: 3, stderr: ["err: integer-overflow: integer overflow\n", ":1:47-1:67\n"])?
  assert overflow.stdout == ""
  let capacity = test.expect(ctx, r"""proc items(start: Int, end: Int) -> Int {
  let items = range(start, end).collect()
  return items.len()
}
print items(0, 9223372036854775807)
""", status: 3, stderr: ["err: range: ", "(os error 12)\n", ":2:15-2:32\n"])?
  assert capacity.stdout == ""
}

test test_deadline_interrupts_a_loop_over_value_operations {
  let result = within 10ms {
    var steps = 0
    while steps < 1000000 { steps += b"x"[0..1].trim().len() }
    steps
  }
  assert result is Err(is Timeout)
}

test test_scanner_decisions_and_short_circuits {
  let data = b"zaa"
  let wanted = b"a"
  var selected = 0
  for at in range(4) {
    let field = data[at..at + wanted.len()].trim()
    if field == wanted and (field.byte_at(0) ?? -1) == 97 {
      selected += 1
    }
  }
  assert selected == 2
  assert "éa"[0..1].byte_len() == 2
  assert "éa"[1..].starts_with("a")
  assert b"a".byte_at(1) == null
}
