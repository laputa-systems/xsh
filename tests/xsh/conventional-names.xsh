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
