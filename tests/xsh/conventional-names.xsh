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
    {source: "let counts: List[Int]? = null\nprint counts\n", code: "check.display-conversion"},
    {source: "print unbound.field\n", code: "check.bare-print-ident"},
    {source: "print two-words\n", code: "check.bare-print-ident"},
  ] {
    test.expect(ctx, case.source, status: 2, stderr: [f"[{case.code}]"])?
  }
}

test test_a_type_may_shadow_a_standard_type_name { |ctx|
  let output = test.expect(
    ctx,
    r"""type Group = {label: Str}
type User = {login: Str, groups: List[Group]}
type Command = {argv: List[Str]}
enum Status { Active, Idle }
let person = User(login: "ana", groups: [Group(label: "dev")])
print (person.groups[0].label)
let job: Command = {argv: ["true"]}
print (job.argv[0])
let raw = json.decode("{\"argv\": [\"ls\"]}")?.require(Command)?
print (raw.argv[0])
let state: Status = .Idle
print (state == .Idle)
let mine = group.current()?
print (mine.name.byte_len() > 0)
let out = run.capture --text true
print (out.status.ok)
""",
    status: 0,
  )?
  assert output.stdout == "dev\ntrue\nls\ntrue\ntrue\ntrue\n", output.stdout
}

test test_a_shadowing_type_is_not_the_standard_type { |ctx|
  # The standard library still returns its own type, which the module can no
  # longer name; the core value types stay reserved.
  for case in [
    {source: "type Group = {label: Str}\nlet mine: Group = group.current()?\n", code: "check.type-mismatch"},
    {source: "type Path = {text: Str}\n", code: "check.duplicate-name"},
    {source: "type Record = {text: Str}\n", code: "check.duplicate-name"},
  ] {
    test.expect(ctx, case.source, status: 2, stderr: [f"[{case.code}]"])?
  }
}

test test_print_reads_a_module_export_named_by_a_bare_field_path { |ctx|
  let root = test.temp_dir(ctx, name: "print-module-export")?
  fp"{root}/helper.xsh".write(r"""##! Helper values.
## A count.
export const value = 1
""")
  fp"{root}/main.xsh".write("use helper\nprint helper.value\n")
  let output = run.capture --text "xsh" fp"{root}/main.xsh"
  assert output.status.ok, output.stderr
  assert output.stdout == "1\n", output.stdout
  fp"{root}/main.xsh".write("use helper\nprint helper.missing\n")
  let missing = run.capture --text --accept=[2] "xsh" fp"{root}/main.xsh"
  assert "check.unknown-field" in missing.stderr, missing.stderr
}

test test_an_exported_type_may_shadow_a_standard_type_name { |ctx|
  let root = test.temp_dir(ctx, name: "shadowing-types")?
  fp"{root}/helper.xsh".write(r"""##! Helper types.
## A job to run.
export type Command = {argv: List[Str]}
## Builds a job.
export pure make(word: Str) -> Command { Command(argv: [word]) }
""")
  fp"{root}/main.xsh".write(r"""use helper
let job = helper.make("ls")
let other: helper.Command = {argv: ["pwd"]}
print f"{job.argv[0]} {other.argv[0]}"
""")
  let output = run.capture --text "xsh" fp"{root}/main.xsh"
  assert output.status.ok, output.stderr
  assert output.stdout == "ls pwd\n", output.stdout
}

test test_a_stage_item_name_calls_its_zero_argument_method { |ctx|
  # `.name` on a stage item that is not record-like is `.name()`; on a
  # record it stays the field.
  let output = test.expect(
    ctx,
    r"""let words = ["  a ", " bb", ""]
print ((words |> map .trim).join(","))
print (json.encode(words |> map .trim |> map .byte_len)?)
print (json.encode([[1, 2], [3]] |> map .len)?)
print (json.encode(words |> where .is_empty)?)
print (json.encode([fp"/tmp/x.txt"] |> map .name)?)
print ((["q"] |> map { .upper }).join(","))
let rows = [{name: "disk"}]
print ((rows |> map .name).join(","))
pure shout(xs: List[Str]) -> List[Str] { xs |> map .upper }
print (shout(["hi"]).join(","))
""",
    status: 0,
  )?
  assert output.stdout == "a,bb,\n[1,2,0]\n[2,1]\n[\"\"]\n[\"x.txt\"]\nQ\ndisk\nHI\n", output.stdout
}

test test_a_stage_item_name_without_a_method_is_a_field_error { |ctx|
  for case in [
    {source: "let xs = [\"a\"] |> map .nosuch\n", code: "check.field-access"},
    {source: "let xs = [{name: \"a\"}] |> map .trim\n", code: "check.unknown-field"},
    {source: "let xs = [\"a\"] |> map .split\n", code: "check.field-access"},
  ] {
    test.expect(ctx, case.source, status: 2, stderr: [f"[{case.code}]"])?
  }
}

test test_an_optional_operand_converts_or_fails_on_null { |ctx|
  # `T? as U` is `value.require(T)?` and then `T as U`: `null` fails with
  # the conversion's `schema` error, which `?` propagates.
  let output = test.expect(
    ctx,
    r"""proc to_path(text: Str?) -> Result[Path] {
  let path = text as Path
  return path
}
let present: Str? = "/tmp/report.txt"
print (to_path(present)?.name())
let absent: Str? = null
match to_path(absent) {
  Ok(_) => print "converted"
  Err(error) => print (error.message)
}
let digits: Str? = "41"
let number = digits as Int
print (number + 1)
""",
    status: 0,
  )?
  assert output.stdout == "report.txt\nschema check failed at $: expected Str, found Null\n42\n", output.stdout
  test.expect(ctx, "let n: Int? = 1\nlet f = n as Float\n", status: 2, stderr: ["[check.conversion]", "use `.float()`"])?
}

test test_an_optional_interpolation_displays_or_fails_on_null { |ctx|
  # A present value displays as its payload; `null` fails at run time with
  # the display-conversion error, as an index out of range does.
  let output = test.expect(
    ctx,
    r"""let name: Str? = "x"
let count: Int? = 4
print f"[{name}] [{count}]"
print fp"/tmp/{name}"
pure label(word: Str?) -> Str { f"<{word}>" }
print (label("w"))
""",
    status: 0,
  )?
  assert output.stdout == "[x] [4]\n/tmp/x\n<w>\n", output.stdout
  for source in [
    "let name: Str? = null\nprint f\"[{name}]\"\n",
    "let name: Str? = null\nprint fp\"/tmp/{name}\"\n",
  ] {
    test.expect(ctx, source, status: 3, stderr: ["display-conversion: cannot display Null"])?
  }
  test.expect(ctx, "let items: List[Int]? = [1]\nprint f\"{items}\"\n", status: 2, stderr: ["[check.display-conversion]"])?
}

test test_a_loop_pair_binds_the_key_and_value_of_each_entry { |ctx|
  # `(KEY, VALUE)` in a loop or comprehension is `{key: KEY, value: VALUE}`:
  # a Map yields its entries in key order, as `for {key, value} in m` does.
  let output = test.expect(
    ctx,
    r"""var counts: Map[Int] = {}
counts["b"] = 2
counts["a"] = 1
for {key, value} in counts { print f"{key}={value}" }
for (name, count) in counts { print f"{name}:{count}" }
print ([f"{k}{v}" for (k, v) in counts].join(","))
let numbered = {[2]: "y", [1]: "x"}
for (number, word) in numbered { print f"{number}-{word}" }
let rows = [{key: "r", value: 9}]
for index, (k, v) in rows { print f"{index}{k}{v}" }
""",
    status: 0,
  )?
  assert output.stdout == "a=1\nb=2\na:1\nb:2\na1,b2\n1-x\n2-y\n0r9\n", output.stdout
  test.expect(ctx, "for (a, b) in [1, 2] { print a }\n", status: 2, stderr: ["[check.destructure-type]"])?
  test.expect(ctx, "for (a) in [1] { print a }\n", status: 2, stderr: ["expected `,` between the key and value names"])?
}
