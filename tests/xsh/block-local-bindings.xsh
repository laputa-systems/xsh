proc assert_output(ctx: TestContext, source: Str, output: Str) [fs, process, error] {
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == output, source + ran.stdout
  assert ran.stderr == "", source + ran.stderr
}

test test_block_locals_load_like_top_level_and_proc_locals { |ctx|
  for fixture in [
    {
      declarations: "type C = module { export pure item() -> Int }",
      body: r"""let modules: List[C] = []
let alias = modules
for item in alias { print ${item.item()} }
print "none"
""",
      output: "none\n",
    },
    {
      declarations: "stream values(value, count) { for _ in range(count) { yield value } }",
      body: r"""let producer = values("row", 2)
for item in producer { print $item }
let records = values({names: ["a", "b"]}, 1)
for item in records { print ${item.names.len()} }
""",
      output: "row\nrow\n2\n",
    },
    {
      declarations: "pure identity(value) { value }",
      body: r"""var {text, inner: {count}} = {text: "ready", inner: {count: 2}}
print ${identity(text)}
text = "set"
print ${identity(text)} ${identity([count]).len()}
""",
      output: "ready\nset 1\n",
    },
    {
      declarations: r"""type Row = {name: Str?}
pure accept(s: Str) -> Bool { s != "" }""",
      body: r"""let x: Str? = "ready"
let missing = x == null
print ${missing or accept(x)}
if !missing { print ${accept(x)} }
let row: Row = {name: ""}
let unnamed = row.name == null
print ${unnamed or accept(row.name)}
""",
      output: "true\ntrue\nfalse\n",
    },
    {
      declarations: "",
      body: r"""let input: Any = 1
let opaque: List[Any] = [].push(input)
let unread: List[Any] = [].push(input)
let table: Map[Str, Any] = map.empty().set("k", input)
print ${opaque.len()} ${table.len()}
""",
      output: "1 1\n",
    },
  ] {
    let prefix = fixture.declarations + "\n"
    assert_output(ctx, prefix + fixture.body, fixture.output)?
    assert_output(ctx, prefix + "if true {\n" + fixture.body + "}\n", fixture.output)?
    assert_output(ctx, prefix + "for _ in range(1) {\n" + fixture.body + "}\n", fixture.output)?
    assert_output(ctx, prefix + "proc go() {\n" + fixture.body + "}\ngo()\n", fixture.output)?
  }
}

test test_block_local_records_with_an_empty_list_field_are_reassigned { |ctx|
  assert_output(ctx, r"""if true {
  let row = {inert: [], typed: [1]}
  if true { let row = {inert: [], typed: ["a"]}; print ${row.typed.len()} }
  var changed = {inert: [], typed: [1]}
  changed = {inert: [], typed: [1, 2]}
  print ${changed.typed.len()}
  changed.typed += [3]
  let copy = changed
  print ${copy.typed.len()} ${row.typed[0]}
}
""", "1\n2\n3 1\n")?
}
