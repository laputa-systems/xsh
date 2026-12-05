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
