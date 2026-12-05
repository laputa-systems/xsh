test record_symbols_survive_producer_boundaries { |ctx|
  let root = test.temp_dir(ctx)?
  fp"{root}/row_source.xsh".write("""##! A record exported across a program boundary.

## A record with a preloaded and a dynamic field name.
export let row = {name: "module", field_lookup_witness: 20}
""")
  let child_path = fp"{root}/row_source.xsh"
  let dynamic_path = fp"{root}/dynamic_row.xsh"
  dynamic_path.write("""##! A separate program with a private field spelling.

## A dynamic module record with a field absent from the caller's program.
export let foreign = {lane63_child_only: 60}
""")
  test.expect(
    ctx,
    r"""use row_source

type Row = {name: Str, field_lookup_witness: Int}
type Plugin = module { export let row: Row }
type DynamicPlugin = module { export let foreign: Record }

proc check_row(input: Row, expected: Int) [error] {
  var row = input
  assert row.name == input.name
  assert row.field_lookup_witness == expected
  let field = ["field", "lookup", "witness"].join("_")
  assert row.get(field)? == expected
  assert field in row
  let absent = ["unseen", "record", "field", "63"].join("_")
  assert absent not in row
  match row.get(absent) {
    Err(error) => {
      assert error.message == "missing field `unseen_record_field_63`"
    }
    Ok(_) => assert false
  }
  row.field_lookup_witness += 1
  let spread = {...row, name: input.name + "!"}
  let updated = {...{row: spread}, row.field_lookup_witness: expected + 2}
  match updated.row {
    {name, field_lookup_witness: value} => {
      assert value == expected + 2
      assert name == input.name + "!"
    }
  }
  assert input.field_lookup_witness == expected
}

check_row({name: "literal", field_lookup_witness: 10}, 10)
check_row(row_source.row, 20)
let plugin = module.load(Path(args[0]))?.require(Plugin)?
check_row(plugin.row, 20)
let json_row = json.decode("{\"name\":\"decoded\",\"field_lookup_witness\":30}")?.require(Row)?
check_row(json_row, 30)
let rows = [40, 50] |> par-map (jobs: 2) { |n| {name: "worker", field_lookup_witness: n} }
check_row(rows[0], 40)
check_row(rows[1], 50)
let dynamic = module.load(Path(args[1]))?.require(DynamicPlugin)?
let foreign_field = ["lane63", "child", "only"].join("_")
assert dynamic.foreign.get(foreign_field)? == 60
""",
    status: 0,
    args: [child_path, dynamic_path],
    env: {XSH_MODULE_PATH: root},
  )?
}
