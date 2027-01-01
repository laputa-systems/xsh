# A `for` loop over a stream at a script's top level keeps the script's
# bindings current for every reader: the loop body, a script producer pulled
# inside the loop, a function called from the body, and code after the loop,
# including after `break` and `continue`.

test test_top_level_stream_loops_keep_bindings_current { |ctx|
  let output = test.run_script(ctx, r"""
stream doubled(limit: Int) -> Stream[Int] {
  for i in range(limit) {
    yield i * 2
  }
}

pure plus(left: Int, right: Int) -> Int { left + right }

var total = 0
var trail: List[Int] = []
for i in range(5) {
  total += i
  trail = trail + [total]
}
print f"range total={total} trail={trail.len()} last={trail[4]}"

var outer = 10
for _ in range(3) {
  outer += 1
  for value in doubled(2) {
    outer = plus(outer, value)
  }
}
print f"nested outer={outer}"

var kept = 0
for i in range(10) {
  continue when i % 2 == 0
  break when i > 6
  kept += i
}
print f"control kept={kept}"

var length = 0
for line in "a\nbb\nccc".lines() {
  length += line.byte_len()
}
print f"lines length={length}"
""")?
  assert output.status == 0, f"{output.stdout}{output.stderr}"
  assert output.stdout == [
    "range total=10 trail=5 last=10",
    "nested outer=19",
    "control kept=9",
    "lines length=6",
    "",
  ].join("\n"), output.stdout
}

test test_top_level_bindings_open_line_streams { |ctx|
  let data = test.temp_dir(ctx, name: "line-streams")?
  fp"{data}/a.txt".write("one\ntwo\n")
  for source in [
    r"""for found in [p"DATA/a.txt"] { let lines = found.lines()?; print ${lines |> count()} }""",
    r"""for found in [p"DATA/a.txt"] { let lines = found.bytes_lines()?; print ${lines |> count()} }""",
    r"""for _ in range(1) { for found in [p"DATA/a.txt"] { print ${found.lines()? |> count()} } }""",
    r"""type Entry = {path: Path, size: Int}
for entry in [Entry(path: p"DATA/a.txt", size: 1)] { print ${entry.path.lines()? |> count()} }""",
    r"""type Entry = {path: Path, size: Int}
for entry in [Entry(path: p"DATA/a.txt", size: 1)] {
  let found = entry.path
  if entry.size == 1 { print ${found.lines()? |> count()} }
}""",
    r"""type Entry = {path: Path, size: Int}
for {path, size} in [Entry(path: p"DATA/a.txt", size: 1)] { print ${path.lines()? |> count()} }""",
    r"""for entry in fs.children(p"DATA")? { print ${entry.path.lines()? |> count()} }""",
    r"""for entry in fs.children(p"DATA")? |> where .name == "a.txt" { print ${entry.path.lines()? |> count()} }""",
    r"""fs.children(p"DATA")? |> each { |entry| print ${entry.path.lines()? |> count()} }""",
    r"""let table: Map[Str, Path] = {a: p"DATA/a.txt"}
for entry in table { print ${entry.value.lines()? |> count()} }""",
    r"""let maybe: Path? = p"DATA/a.txt"
if let found = maybe { print ${found.lines()? |> count()} }""",
    r"""let outcome: Result[Path] = Ok(p"DATA/a.txt")
match outcome {
  Ok(found) => { print ${found.lines()? |> count()} }
  Err(problem) => { print ${problem.message} }
}""",
    r"""for count in [found.lines()? |> count() for found in [p"DATA/a.txt"]] { print $count }""",
  ] {
    let output = test.run_script(ctx, source.replace("DATA", with: f"{data}"))?
    assert output.status == 0, source + output.stderr
    assert output.stdout == "2\n", source + output.stdout
  }
}

# A stream field read on a record bound inside a top-level block has a checked
# field fact whose receiver is a temporary slot. The verifier proves the field
# type through the binding's initializer, so the fact matches its receiver.
test test_top_level_stream_field_reads_in_nested_blocks { |ctx|
  let output = test.run_script(ctx, r"""
type Row = {value: Int}
type Box = {rows: Stream[Row]}
type Cursor = {columns: List[Str], rows: Stream[Row]}
type Outcome = {cursor: Cursor}

stream rows() -> Stream[Row] {
  yield Row(value: 1)
  yield Row(value: 2)
}

proc execute() -> Outcome {
  Outcome(cursor: Cursor(columns: ["value"], rows: rows()))
}

var row_total = 0
var rounds = 0
while rounds < 2 {
  let outcome_loop = execute()
  for row in outcome_loop.cursor.rows {
    row_total += row.value
  }
  rounds += 1
}

var box_total = 0
if true {
  let box = Box(rows: rows())
  for row in box.rows {
    box_total += row.value
  }
}
print f"while={row_total} if={box_total}"
""")?
  assert output.status == 0, f"{output.stdout}{output.stderr}"
  assert output.stdout == "while=6 if=3\n", output.stdout
}
