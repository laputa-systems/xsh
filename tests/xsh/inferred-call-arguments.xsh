proc assert_output(ctx: TestContext, source: Str, output: Str) [fs, process, error] {
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == output, source + ran.stdout
  assert ran.stderr == "", source + ran.stderr
}

test test_unannotated_functions_accept_inferred_arguments { |ctx|
  for fixture in [
    {
      declarations: "pure count(items) { items.len() }",
      body: r"""let three = 3
print ${count([].push(3))} ${count([].push(three))} ${count(map.empty().set("k", three))}
""",
      output: "1 1 1\n",
    },
    {
      declarations: r"""type Port = Int range 1..=65535
pure widen(port) { port }""",
      body: r"""for number in [8080, 70000] {
  if number is Port { print ${widen(number)} } else { print "none" }
}
let fixed = 443
if fixed is Port { print ${widen(fixed)} }
""",
      output: "8080\nnone\n443\n",
    },
    {
      declarations: r"""proc label(row) { if row.node == null { print "none" } else { print "some" } }
pure keep(row) { row }""",
      body: r"""let missing: Str? = null
let present: Str? = "sda"
label({node: missing})
label({node: present})
let outer = keep({inner: {node: present}, nodes: [missing]})
print ${outer.nodes.len()} ${outer.inner.node == null}
""",
      output: "none\nsome\n1 false\n",
    },
    {
      declarations: "pure identity(v) { v }",
      body: r"""var s = "a"
s = "b"
var n = 1
n = 2
print ${identity([s, "x"].join(s))} ${identity([n, 3][0])} ${identity({k: s}.k)}
print ${identity([@[s], "y"].len())} ${identity({[s]: n}.len())}
""",
      output: "bbx 2 b\n2 1\n",
    },
  ] {
    let prefix = fixture.declarations + "\n"
    assert_output(ctx, prefix + fixture.body, fixture.output)?
    assert_output(ctx, prefix + "if true {\n" + fixture.body + "}\n", fixture.output)?
    assert_output(ctx, prefix + "proc go() {\n" + fixture.body + "}\ngo()\n", fixture.output)?
  }
}
