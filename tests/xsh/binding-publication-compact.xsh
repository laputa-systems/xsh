test test_published_stats_blob_nested_assignment { |ctx|
  test.expect(ctx, r"""let blobs: Map[Int] = {text: 4}
var counts = {blanks: 1, blobs: blobs, code: 2, comments: 3}
counts.blobs["text"] = 5
assert counts.blobs["text"] == 5
""", status: 0)?
}

test test_published_empty_stats_map_can_grow_at_depth { |ctx|
  test.expect(ctx, r"""let empty: Map[Int] = {}
var rows = [{blanks: 1, blobs: empty, code: 2, comments: 3}]
let before = rows
rows[0].blobs["text"] = 8
assert rows[0].blobs["text"] == 8
assert before[0].blobs.len() == 0
""", status: 0)?
}

test test_append_publishes_nested_compact_record { |ctx|
  test.expect(ctx, r"""type Counts = {blanks: Int, blobs: Map[Int], code: Int, comments: Int}
let blobs: Map[Int] = {text: 1}
var rows: List[Counts] = []
pure read() -> Int { rows[0].blobs["text"] }
if true {
  rows = rows.push({blanks: 1, blobs: blobs, code: 2, comments: 3})
  rows[0].blobs["text"] += 4
  let copy = {...rows[0], blanks: 4}
  assert copy.blobs["text"] == 5
  assert read() == 5
}
""", status: 0)?
}

test test_published_slice_views_and_shared_lists_survive_capture { |ctx|
  test.expect(ctx, r"""let text = "  row  ".trim()
let data = b"1234".slice(1, 2)
var rows = [{name: text, raw: data}]
pure read() -> Str { rows[0].name }
let snapshot = rows
rows[0].name = "replacement"
assert snapshot[0].name == "row"
assert snapshot[0].raw == b"23"
assert read() == "replacement"
""", status: 0)?
}

test test_returned_record_keeps_keys_from_every_module_generation { |ctx|
  test.timeout(ctx, 600s)
  let root = test.temp_dir(ctx, name: "record-generations")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Reload fixture.
use shared
## Construct a record in the dependency.
export pure make(n: Int) -> Any { shared.make(n) }
""")
  let result = test.expect(ctx, r"""type Plugin = module { export pure make(n: Int) -> Any }
proc read_record(n: Int) -> Any { module.load(Path(args[0]))?.require(Plugin)?.make(n) }
let source = Path(args[1])
let header = "##! Module fixture.\n## Construct the current record.\nexport pure make(n: Int) -> Any { {"
source.write(header + "original_foreign_key: n} }\n")
let old = read_record(1)
var tail = ""
var held: List[Any] = []
for i in range(270) {
  let field = f"dynamic_key_{i}" + ": n"
  match i % 2 {
    0 => { source.write(header + field + "} }\n") }
    else => { source.write(header + "payload: [{" + field + "}]} }\n") }
  }
  let current = read_record(i)
  held += [current]
  tail = json.encode(current)?
}
print ${json.encode(old)?}
for i in range(held.len()) {
  let actual = json.encode(held[i])?
  let record = "{\"" + f"dynamic_key_{i}" + "\":" + f"{i}" + "}"
  let expected = match i % 2 { 0 => record, else => "{\"payload\":[" + record + "]}" }
  assert actual == expected, f"generation {i}: {actual}"
}
print $tail
""", status: 0, args: [plugin, fp"{root}/shared.xsh"])?
  assert result.stdout == "{\"original_foreign_key\":1}\n{\"payload\":[{\"dynamic_key_269\":269}]}\n", result.stdout
}

test test_published_slice_views_at_native_consumers { |ctx|
  let result = test.expect(ctx, r"""let directive = "xf"[1..]
assert 12.375.format_number(directive, precision: 2)? == "12.38"
let data = b"xhello".slice(1)
run cat < $data
let columns = ["xname"[1..]]
[{name: "ok"}] |> table.print(columns: columns)
""", status: 0)?
  assert result.stdout == """hello┌──────┐
│ name │
├──────┤
│ ok   │
└──────┘
""", result.stdout
}

test test_published_text_view_in_exec_environment { |ctx|
  let result = test.expect(ctx, r"""let values: Map[Str, Str] = {["V"]: "xok"[1..]}
let cmd = process.command_argv(p"/bin/sh", ["sh", "-c", r"printf %s $V"])
unix.exec_env(cmd, values)?
""", status: 0)?
  assert result.stdout == "ok"
}

test test_published_text_view_spliced_into_main_path { |ctx|
  let result = test.expect(ctx, r"""proc main(p: Path) { print ${p.display()} }
let xs = ["x/tmp"[1..]]
main(@xs)
""", args: ["implicit"], status: 0)?
  assert result.stdout == "/tmp\nimplicit\n"
}
