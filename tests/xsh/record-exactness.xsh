enum ExactnessState: Str { Ready = "ready" }
type ExactnessLeaf = {name: Str, state: ExactnessState}
type ExactnessTree = {child: ExactnessLeaf, rows: List[ExactnessLeaf?], opaque: Any}
type ExactnessDefault = {name: Str, count: UInt = 4}
type ExactnessNullable = {name: Str, missing: Str?}
type ExactnessOptionalChild = {child: ExactnessNullable}
type ExactnessOtherBranch = {name: Str, value: Int}
type ExactnessCounts = {blanks: Int, blobs: Map[Int], code: Int, comments: Int, note: Str?}
type ExactnessNestedCounts = {child: ExactnessCounts}
nominal type ExactnessNamed = {name: Str}
type ExactnessShape = {name: Str}
type ExactnessFirst = {state: ExactnessState, wanted: Int}
type ExactnessSecond = {state: Str, other: Int}

test record_unknown_fields_preserve_reject_strip {
  let raw = json.decode(r"""{"name":"ok","state":"ready","future":{"v":1}}""")?
  let preserved = raw.require(ExactnessLeaf)?
  assert json.encode(preserved)? == r"""{"future":{"v":1},"name":"ok","state":"ready"}"""
  test.error_kind(raw.require_exact(ExactnessLeaf), "schema")
  if let Err(error) = raw.require_exact(ExactnessLeaf) {
    assert "future: unexpected field future" in error.message, error.message
  } else {
    assert false, "reject unknown fields"
  }

  let stripped: ExactnessLeaf = raw.require_stripped()?
  assert stripped.state == Ready
  assert json.encode(stripped)? == r"""{"name":"ok","state":"ready"}"""
  assert json.encode(raw)? == r"""{"future":{"v":1},"name":"ok","state":"ready"}"""
  let exact: ExactnessLeaf = stripped.require_exact()?
  assert exact.name == "ok"
}

test record_unknown_fields_recurse_and_keep_opaque_slots {
  let raw = json.decode(r"""{"child":{"name":"a","state":"ready","future":1},"rows":[{"name":"b","state":"ready","future":2},null],"opaque":{"anything":3},"root_extra":4}""")?
  let stripped = raw.require_stripped(ExactnessTree)?
  assert json.encode(stripped)? == r"""{"child":{"name":"a","state":"ready"},"opaque":{"anything":3},"rows":[{"name":"b","state":"ready"},null]}"""
  assert stripped.rows[0]?.state == Ready
  let nested: Any = {child: {name: "a", state: "ready", future: 1}, rows: [], opaque: null}
  if let Err(error) = nested.require_exact(ExactnessTree) {
    assert "child.future: unexpected field future" in error.message, error.message
  } else {
    assert false, "reject nested unknown field"
  }

  let erased = raw.require_stripped(Record)?
  assert json.encode(erased)? == json.encode(raw)?
  let opaque = raw.require_exact(Any)?
  assert json.encode(opaque)? == json.encode(raw)?
}

test record_unknown_fields_never_fill_defaults {
  let missing: Any = {name: "ok"}
  assert missing.require(ExactnessDefault) is Err(_)
  assert missing.require_exact(ExactnessDefault) is Err(_)
  assert missing.require_stripped(ExactnessDefault) is Err(_)
  assert missing.require_stripped(ExactnessNullable) is Err(_)
  let bad: Any = {name: "ok", count: -1, future: 2}
  assert bad.require_stripped(ExactnessDefault) is Err(_)
  let supplied: Any = {name: "ok", count: 9, future: 2}
  let checked = supplied.require_stripped(ExactnessDefault)?
  assert checked.count == 9
  assert ExactnessDefault(name: "ok").count == 4
}

test record_require_completes_absent_nullable_fields {
  let missing = json.decode(r"""{"name":"ok"}""")?
  let preserve = missing.require(ExactnessNullable)?
  let exact = missing.require_exact(ExactnessNullable)?
  assert preserve.missing == null and exact.missing == null
  assert json.encode(exact)? == r"""{"missing":null,"name":"ok"}"""
  assert json.encode(missing)? == r"""{"name":"ok"}"""
  assert missing.require_stripped(ExactnessNullable) is Err(_)

  let explicit_null = json.decode(r"""{"name":"ok","missing":null}""")?
  assert explicit_null.require_stripped(ExactnessNullable)?.missing == null
  let explicit_value = json.decode(r"""{"name":"ok","missing":"present"}""")?
  assert explicit_value.require_exact(ExactnessNullable)?.missing == "present"
  let wrong_value = json.decode(r"""{"name":"ok","missing":1}""")?
  test.error_kind(wrong_value.require_exact(ExactnessNullable), "schema")
  let only_extra = json.decode(r"""{"name":"ok","future":1}""")?
  assert only_extra.require(ExactnessNullable)?.missing == null
  test.error_kind(only_extra.require_exact(ExactnessNullable), "schema")
  let missing_required = json.decode("{}")?
  test.error_kind(missing_required.require(ExactnessNullable), "schema")

  let nested = json.decode(r"""{"child":{"name":"ok"}}""")?
  assert nested.require(ExactnessOptionalChild)?.child.missing == null
  let rows = json.decode(r"""[{"name":"ok"},{"name":"second","missing":"present"}]""")?
  let list = rows.require_exact(List[ExactnessNullable])?
  assert list[0].missing == null and list[1].missing == "present"

  let constructed: Any = {name: "ok"}
  assert constructed.require_exact(ExactnessNullable)?.missing == null
}

test record_require_union_uses_first_branch_with_nullable_completion {
  let missing = json.decode(r"""{"name":"ok","value":2}""")?
  let explicit = json.decode(r"""{"name":"ok","value":2,"missing":null}""")?
  let first = missing.require(Union[ExactnessNullable, ExactnessOtherBranch])?
  let with_null = explicit.require(Union[ExactnessNullable, ExactnessOtherBranch])?
  assert json.encode(first)? == r"""{"missing":null,"name":"ok","value":2}"""
  assert json.encode(first)? == json.encode(with_null)?
}

test record_require_completes_nested_compact_counts {
  let empty: Map[Int] = {}
  let populated: Map[Int] = {kept: 4}
  let counts: Any = {blanks: 1, blobs: empty, code: 2, comments: 3}
  let counts_blob: Any = {blanks: 1, blobs: populated, code: 2, comments: 3}
  let nested: Any = {child: counts}
  let preserved = nested.require(ExactnessNestedCounts)?
  assert preserved.child.note == null and preserved.child.code == 2
  let nested_blob: Any = {child: counts_blob}
  let preserved_blob = nested_blob.require(ExactnessNestedCounts)?
  assert preserved_blob.child.note == null and preserved_blob.child.blobs.get("kept")? == 4
  let exact = nested_blob.require_exact(ExactnessNestedCounts)?
  assert exact.child.note == null and exact.child.blanks == 1 and exact.child.comments == 3
  assert nested_blob.require_stripped(ExactnessNestedCounts) is Err(_)
}

test record_unknown_fields_keep_nominal_and_width_contracts {
  let wide = {name: "ok", future: 1}
  let compatible: ExactnessNamed = wide.require_stripped()?
  assert compatible.name == "ok"
  assert json.encode(compatible)? == r"""{"name":"ok"}"""
  let structural: ExactnessShape = wide
  assert structural.name == "ok"
  let dynamic: Any = wide
  assert dynamic is ExactnessShape
  assert wide.require_exact(ExactnessNamed) is Err(_)
}

test record_unknown_fields_union_failure_is_atomic {
  let raw: Any = {state: "ready", other: 2, extra: 3}
  let selected = raw.require_stripped(Union[ExactnessFirst, ExactnessSecond])?
  assert json.encode(selected)? == r"""{"other":2,"state":"ready"}"""
  assert json.encode(raw)? == r"""{"extra":3,"other":2,"state":"ready"}"""
  assert raw.require_exact(Union[ExactnessFirst, ExactnessSecond]) is Err(_)
  let rows: Any = [{name: "ok", state: "ready", extra: 1}]
  let nonempty = rows.require_stripped(NonEmpty[ExactnessLeaf])?
  assert nonempty.first().state == Ready
  assert json.encode(nonempty)? == r"""[{"name":"ok","state":"ready"}]"""
  let empty: Any = []
  assert empty.require_stripped(NonEmpty[ExactnessLeaf]) is Err(_)
}

test record_unknown_fields_map_values_and_optional_targets {
  let typed: Map[Str, Any] = {["first"]: {name: "ok", extra: 1}}
  let typed_preserved = typed.require(Map[Str, ExactnessShape])?
  assert json.encode(typed_preserved)? == r"""{"first":{"extra":1,"name":"ok"}}"""
  let typed_stripped = typed.require_stripped(Map[Str, ExactnessShape])?
  assert json.encode(typed_stripped)? == r"""{"first":{"name":"ok"}}"""
  if let Err(error) = typed.require_exact(Map[Str, ExactnessShape]) {
    assert "[\"first\"].extra" in error.message, error.message
  } else {
    assert false, "reject unknown fields in typed map values"
  }

  let raw = json.decode(r"""{"first":{"name":"ok","state":"ready","extra":1}}""")?
  let values = raw.require_stripped(Map[Str, ExactnessLeaf])?
  assert values.get("first")?.state == Ready
  assert json.encode(values)? == r"""{"first":{"name":"ok","state":"ready"}}"""
  if let Err(error) = raw.require_exact(Map[Str, ExactnessLeaf]) {
    assert "[\"first\"].extra" in error.message, error.message
  } else {
    assert false, "reject unknown fields in map values"
  }

  let optional: Any = null
  let checked: ExactnessLeaf? = optional.require_exact()?
  assert checked == null
}

test record_unknown_fields_linter_retains_explicit_policies { |ctx|
  for method in ["require_exact", "require_stripped"] {
    let source = f"type Entry = {{name: Str}}\npure checked(row: Entry) -> Result[Entry] {{ row.{method}(Entry) }}\n"
    let file = test.temp_file(ctx, name: f"{method}.xsh", contents: bytes.from_text(source))?
    let checked = run.capture --text "xsht" check $file
    assert checked.status.exited_with(0), checked.stderr
    let linted = run.capture --text "xsht" lint --only lint.redundant-require $file
    assert linted.status.exited_with(0), linted.stderr
    assert "lint.redundant-require" not in linted.stderr, linted.stderr
  }
}

type MapSchemaEntry = {id: Str, state: ExactnessState}

test record_schema_accepts_string_keyed_maps {
  let raw = json.decode(r"""{"id":"a","state":"ready","extra":1}""")?
  let fields: Map[Any] = raw.require()?
  let entry = fields.require(MapSchemaEntry)?
  assert entry.id == "a"
  assert entry.state == Ready
  assert json.encode(entry)? == r"""{"extra":1,"id":"a","state":"ready"}"""
  assert json.encode(fields)? == r"""{"extra":1,"id":"a","state":"ready"}"""
  let stripped = fields.require_stripped(MapSchemaEntry)?
  assert stripped.state == Ready
  assert json.encode(stripped)? == r"""{"id":"a","state":"ready"}"""
  if let Err(error) = fields.require_exact(MapSchemaEntry) {
    assert "extra: unexpected field extra" in error.message, error.message
  } else {
    assert false, "reject unknown map field"
  }
  let clean: Map[Any] = {["id"]: "b", ["state"]: "ready"}
  assert clean.require_exact(MapSchemaEntry)?.id == "b"
}

test record_schema_reports_invalid_map_fields {
  let wrong: Map[Any] = {["id"]: 3, ["state"]: "ready"}
  if let Err(error) = wrong.require(MapSchemaEntry) {
    assert "id: expected Str, found Int" in error.message, error.message
  } else {
    assert false, "reject wrong field type"
  }
  let missing: Map[Any] = {["id"]: "a"}
  if let Err(error) = missing.require(MapSchemaEntry) {
    assert "missing required field state" in error.message, error.message
  } else {
    assert false, "reject missing field"
  }
  let numeric: Any = {[1]: "ready"}
  if let Err(error) = numeric.require_stripped(MapSchemaEntry) {
    assert "non-string map key" in error.message, error.message
  } else {
    assert false, "reject non-string map keys even when stripping"
  }
}

type MapSchemaLeaf = {id: Str}
type MapSchemaEnvelope = {item: MapSchemaLeaf, maybe: MapSchemaLeaf?, rows: List[MapSchemaLeaf]}

test record_schema_publishes_nested_map_conversions {
  let source: Any = {item: {["id"]: "nested"}, maybe: {["id"]: "optional"}, rows: [{["id"]: "listed"}]}
  let value = source.require(MapSchemaEnvelope)?
  assert value.item.id == "nested"
  assert value.maybe?.id == "optional"
  assert value.rows[0].id == "listed"
}
