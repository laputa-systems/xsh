type JsonPackage = {name: Str, version: Str}

type PackageName = {name: Str}

test test_record_schema_validation_and_any_require {
  let required = json.decode("{\"name\":\"pkg\",\"version\":\"1\",\"extra\":1}")?.require(PackageName)?
  assert required.name == "pkg"
  assert "extra" in required
  if "version" in required {
    let _ = required.get("version")?.require(Str)?
  }

  test.error_kind({name: 1}.require(PackageName), "schema")
  let typed: JsonPackage = json.decode("{\"name\":\"pkg\",\"version\":\"1\"}")?.require()?
  assert typed.version == "1"
  let row = {name: "pkg", version: "1"}
  assert "version" in row
  assert row.name == "pkg"
  assert row.keys()[0] == "name"
  test.error_kind(row.get("missing"), "missing-field")
}

test test_standard_record_schemas_reject_bad_dynamic_records { |ctx|
  test.expect(
    ctx,
    r"""
proc entry_name(entry: FsEntry) -> Str {
  return entry.name
}

let raw: Record = {
  path: "not a path",
  name: "demo",
  kind: "file",
  ext: "",
  size: 1,
  mode: 0,
  uid: 0,
  gid: 0,
  modified: 0,
  accessed: 0,
}

print ${entry_name(raw)}
""",
    status: 2,
    stderr: ["check.dynamic-boundary"],
  )?
}

test test_schema_runtime_checks_unknown_values { |ctx|
  test.expect(
    ctx,
    r"""
type Package = { name: Str, root: Path }
let rows = "{\"name\":\"demo\"}\n" |> json.lines()
let pkg = rows[0].require(Package)?
print ${pkg.name}
""",
    status: 3,
    stderr: ["schema", "missing required field root"],
  )?
}

test test_schema_runtime_names_the_wrong_kind_of_value_for_a_record_slot { |ctx|
  let script = r"""
type Inner = { name: Str }
type Outer = { inner: Inner }
let value = json.decode("{\"inner\":VALUE}")?
print ${value.require(Outer)?.inner.name}
"""
  for case in [
    {value: "null", found: "Null"},
    {value: "7", found: "Int"},
    {value: "\\\"text\\\"", found: "Str"},
    {value: "[1]", found: "List"},
  ] {
    test.expect(
      ctx,
      script.replace("VALUE", with: case.value),
      status: 3,
      stderr: [f"schema check failed at inner: expected Record, found {case.found}"],
    )?
  }
}

type Seen = {names: Set[Str], counts: Map[Str, Int], extra: Map[Str, Int]?}

pure seen_once(seen: Seen, name: Str) -> Seen {
  Seen(names: seen.names.add(name), counts: seen.counts.set(name, (seen.counts.get(name) ?? 0) + 1), extra: seen.extra)
}

test test_an_empty_collection_call_takes_the_type_of_its_field {
  var seen = Seen(names: set.empty(), counts: map.empty(), extra: map.empty())
  for name in ["a", "b", "a"] { seen = seen_once(seen, name) }
  assert seen.names.len() == 2 and seen.counts.get("a") == Ok(2) and seen.counts.len() == 2
  assert seen.extra?.len() == 0
  let {names, counts, extra} = Seen(names: set.empty(), counts: map.empty(), extra: null)
  assert names.len() + counts.len() == 0 and extra == null
}
