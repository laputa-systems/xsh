# Forms from conventional languages that the checker accepts with a defined
# meaning: bare names in `print`, shadowed built-in names, method shorthand in
# pipeline stages, optional conversions and pair loops over a Map.

test test_print_reads_a_bare_name_bound_to_a_value { |ctx|
  let output = test.expect(
    ctx,
    r"""let greeting = "hello"
let count = 3
let row = {name: "disk", size: 7}
let items = ["first", "second"]
print greeting
eprint greeting
print count
print row.name row.size
print items[1]
for item in items { print item }
print word
print greeting done
""",
    status: 0,
  )?
  assert output.stdout == "hello\n3\ndisk 7\nsecond\nfirst\nsecond\nword\nhello done\n", output.stdout
  assert output.stderr == "hello\n", output.stderr
}

test test_print_checks_a_bare_name_like_its_value { |ctx|
  for case in [
    {source: "let row = {name: \"a\"}\nprint row.missing\n", code: "check.unknown-field"},
    {source: "let items = [1]\nprint items\n", code: "check.display-conversion"},
    {source: "let count: Int? = null\nprint count\n", code: "check.display-conversion"},
    {source: "print unbound.field\n", code: "check.bare-print-ident"},
    {source: "print two-words\n", code: "check.bare-print-ident"},
  ] {
    test.expect(ctx, case.source, status: 2, stderr: [f"[{case.code}]"])?
  }
}
