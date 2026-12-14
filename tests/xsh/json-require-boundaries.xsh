type BoundaryRow = {index: Int, value: Int, label: Str}

type BoundaryDocument = {name: Str, rows: List[BoundaryRow], tags: Map[Str, Int], extra: BoundaryRow?}

type BoundaryScalars = {n: UInt, f: Float, b: Bool}

pure boundary_outcome(label: Str, outcome: Result[Any]) -> Str {
  if let Err(error) = outcome {
    f"{label}: {error.message}"
  } else {
    f"{label}: ok"
  }
}

pure boundary_rows(label: Str, text: Str) -> Str {
  match json.decode(text) {
    Err(error) => f"{label} decode: {error.message}"
    Ok(decoded) => boundary_outcome(label, decoded.require(List[BoundaryRow]))
  }
}

test test_json_decode_require_rows_report_paths_and_decode_failures {
  let row = """{"index":0,"value":1,"label":"a"}"""
  let cases = [
    {label: "ok", text: f"[{row},{{\"index\":1,\"value\":2,\"label\":\"b\"}}]", expected: "ok: ok"},
    {label: "empty", text: "[]", expected: "empty: ok"},
    {label: "wrong-int", text: f"[{row},{{\"index\":\"1\",\"value\":2,\"label\":\"b\"}}]", expected: "wrong-int: schema check failed at $[1].index: expected Int, found Str"},
    {label: "wrong-float", text: """[{"index":0,"value":1.5,"label":"a"}]""", expected: "wrong-float: schema check failed at $[0].value: expected Int, found Float"},
    {label: "wrong-str", text: """[{"index":0,"value":1,"label":3}]""", expected: "wrong-str: schema check failed at $[0].label: expected Str, found Int"},
    {label: "missing", text: """[{"index":0,"label":"a"}]""", expected: "missing: schema check failed at $[0]: missing required field value"},
    {label: "extra", text: """[{"index":0,"value":1,"label":"a","more":true}]""", expected: "extra: ok"},
    {label: "not-list", text: """{"index":0}""", expected: "not-list: schema check failed at $: expected List, found Record"},
    {label: "not-record", text: "[1]", expected: "not-record: schema check failed at $[0]: expected Record, found Int"},
    {label: "null-item", text: "[null]", expected: "null-item: schema check failed at $[0]: expected Record, found Null"},
    {label: "whole-float", text: """[{"index":1.0,"value":1,"label":"a"}]""", expected: "whole-float: schema check failed at $[0].index: expected Int, found Float"},
    {label: "duplicate", text: """[{"index":0,"index":1,"value":1,"label":"a"}]""", expected: "duplicate decode: duplicate key `index`"},
    {label: "overflow", text: """[{"index":99999999999999999999,"value":1,"label":"a"}]""", expected: "overflow decode: integer exceeds i64"},
    {label: "trailing", text: f"[{row}] x", expected: "trailing decode: garbage after input"},
    {label: "truncated", text: """[{"index":0,""", expected: "truncated decode: unexpected end of file"},
  ]
  for case in cases {
    let actual = boundary_rows(case.label, case.text)
    assert actual == case.expected, actual
  }
}

test test_json_decode_nesting_limit_message_is_stable {
  var opened = ""
  var closed = ""
  for _ in range(200) {
    opened += "["
    closed += "]"
  }
  assert boundary_rows("deep", opened + closed) == "deep decode: recursion limit exceeded"
}

test test_json_decode_require_nested_records_maps_and_policies_report_paths {
  let nested = json.decode("""{"name":"n","rows":[{"index":0,"value":1,"label":"a"},{"index":1,"value":"x","label":"b"}],"tags":{"a":1,"b":"z"},"extra":null}""")?
  assert boundary_outcome("nested", nested.require(BoundaryDocument)) == "nested: schema check failed at rows[1].value: expected Int, found Str"
  let tags = json.decode("""{"name":"n","rows":[],"tags":{"a":1,"b":"z"},"extra":null}""")?
  assert boundary_outcome("tags", tags.require(BoundaryDocument)) == "tags: schema check failed at tags[\"b\"]: expected Int, found Str"
  let extra = json.decode("""{"name":"n","rows":[],"tags":{"a":1},"extra":{"index":1,"value":2,"label":3}}""")?
  assert boundary_outcome("extra", extra.require(BoundaryDocument)) == "extra: schema check failed at extra.label: expected Str, found Int"
  let unsigned = json.decode("""{"n":-1,"f":1.5,"b":true}""")?
  assert boundary_outcome("unsigned", unsigned.require(BoundaryScalars)) == "unsigned: schema check failed at n: expected UInt, found Int"
  let float = json.decode("""{"n":1,"f":"x","b":true}""")?
  assert boundary_outcome("float", float.require(BoundaryScalars)) == "float: schema check failed at f: expected Float, found Str"
  let integral = json.decode("""{"n":1,"f":2,"b":true}""")?
  assert boundary_outcome("integral", integral.require(BoundaryScalars)) == "integral: schema check failed at f: expected Float, found Int"
  let flag = json.decode("""{"n":1,"f":2.5,"b":1}""")?
  assert boundary_outcome("flag", flag.require_exact(BoundaryScalars)) == "flag: schema check failed at b: expected Bool, found Int"
  let unknown = json.decode("""{"n":1,"f":2.5,"b":true,"z":1}""")?
  assert boundary_outcome("unknown", unknown.require_exact(BoundaryScalars)) == "unknown: schema check failed at z: unexpected field z"
  assert boundary_outcome("stripped", unknown.require_stripped(BoundaryScalars)) == "stripped: ok"
  let grouped = json.decode("""{"a":[{"index":0,"value":1,"label":"a"}],"b":[{"index":0,"value":"q","label":"a"}]}""")?
  assert boundary_outcome("grouped", grouped.require(Map[Str, List[BoundaryRow]])) == "grouped: schema check failed at $[\"b\"][0].value: expected Int, found Str"
  let lists = json.decode("""[[{"index":0,"value":1,"label":"a"}],[{"index":0,"value":1}]]""")?
  assert boundary_outcome("lists", lists.require(List[List[BoundaryRow]])) == "lists: schema check failed at $[1][0]: missing required field label"
  let exact = json.decode("""[{"index":0,"value":1,"label":"a"},{"index":1,"value":2,"label":"b","z":1}]""")?
  assert boundary_outcome("exact", exact.require_exact(List[BoundaryRow])) == "exact: schema check failed at $[1].z: unexpected field z"
}

test test_json_decode_require_rows_keep_values_and_order {
  let rows = json.decode("""[{"label":"b","index":1,"value":5},{"index":0,"value":7,"label":"a","more":1}]""")?.require(List[BoundaryRow])?
  assert rows.len() == 2
  assert rows[0].index == 1 and rows[0].value == 5 and rows[0].label == "b"
  assert rows[1].index == 0 and rows[1].value == 7 and rows[1].label == "a"
}

type WideBoundary = {a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int, h: Int, i: Int, j: Int, k: Int, l: Int, m: Int, n: Int, o: Int, p: Int, q: Int, r: Int, s: Int, t: Int, u: Int, v: Str}

test test_json_decode_require_wide_records_report_paths {
  let good = """{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8,"i":9,"j":10,"k":11,"l":12,"m":13,"n":14,"o":15,"p":16,"q":17,"r":18,"s":19,"t":20,"u":21,"v":"w"}"""
  let wide = json.decode(f"[{good}]")?.require(List[WideBoundary])?
  assert wide[0].u == 21 and wide[0].v == "w"
  let bad = json.decode("""[{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8,"i":9,"j":10,"k":11,"l":12,"m":13,"n":14,"o":15,"p":16,"q":17,"r":18,"s":19,"t":20,"u":"x","v":"w"}]""")?
  assert boundary_outcome("wide", bad.require(List[WideBoundary])) == "wide: schema check failed at $[0].u: expected Int, found Str"
  let missing = json.decode("""[{"a":1}]""")?
  assert boundary_outcome("missing", missing.require(List[WideBoundary])) == "missing: schema check failed at $[0]: missing required field b"
}
