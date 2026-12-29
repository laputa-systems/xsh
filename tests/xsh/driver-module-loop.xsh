const DRIVER_MODULES = r"""
use settings
use first
use second
type C = module { export pure tune(s: settings.Bare) -> settings.Bare }
let first_bound: C = first
pure level(m: C) -> Int { m.tune({name: "ok", level: 0}).level }
"""

proc driver_module_loop_fixtures(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "driver-module-loop")?
  fp"{root}/settings.xsh".write(r"""##! Settings.
## A nominal input and output.
export type Bare = {name: Str, level: Int}
## A structurally similar, distinct schema.
export type Different = {name: Str, level: Int = 1}
""")
  for donor in [{name: "first", level: 1}, {name: "second", level: 2}] {
    fp"{root}/{donor.name}.xsh".write(f"##! Tuner.\nuse settings\n## Adds its own adjustment.\nexport pure tune(s: settings.Bare) -> settings.Bare {{ {{name: s.name, level: s.level + {donor.level}}} }}\n")
  }
  fp"{root}/wrong.xsh".write(r"""##! Incompatible tuner.
use settings
## Uses the wrong schema.
export pure tune(s: settings.Different) -> settings.Different { s }
""")
  Ok(root)
}

test test_driver_checks_empty_module_loop_binding { |ctx|
  let source = r"""
type C = module { export pure item() -> Int }
let modules: List[C] = []
for module_item in modules { print "unreachable" }
print "after"
"""
  test.expect(ctx, source, status: 0, stdout: ["after"], env: {XSH_PREPARED_CACHE: "off"})?
  Ok()
}

test test_driver_matches_compatible_module_loop_items { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let named = "let modules = [first_bound, second]\nfor donor in modules { print level(donor) }\n"
  let inline = "for donor in [first_bound, second] { if true { print level(donor) } }\n"
  let typed = "let second_bound: C = second\nlet modules: List[C] = [first_bound, second_bound]\nfor donor in modules { print level(donor) }\n"
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  for body in [named, inline, typed] {
    assert test.expect(ctx, DRIVER_MODULES + body, status: 0, env:)?.stdout == "1\n2\n"
  }
  Ok()
}

test test_driver_module_loop_neighboring_contracts { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let named = "let modules = [first_bound, second]\nprint level(modules[1])\n"
  assert test.expect(ctx, DRIVER_MODULES + named, status: 0, env:)?.stdout == "2\n"
  let local = "proc local_loop() [process] {\nlet modules = [first_bound, second]\nfor donor in modules { print level(donor) }\n}\nlocal_loop()\n"
  assert test.expect(ctx, DRIVER_MODULES + local, status: 0, env:)?.stdout == "1\n2\n"
  let invalid = "use wrong\nlet modules: List[C] = [first_bound, wrong]\nfor donor in modules { print level(donor) }\n"
  test.expect(ctx, DRIVER_MODULES + invalid, status: 2, stderr: ["check.type-mismatch", "mismatched export"], env:)?
  Ok()
}

test test_driver_proves_module_loop_in_a_single_conditional_body { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let taken_body = "let modules = [first_bound, second]\nif args.len() == 0 {\n  if args.len() != 1 {\n    for donor in modules { print level(donor) }\n  }\n}\nprint \"after\"\n"
  assert test.expect(ctx, DRIVER_MODULES + taken_body, status: 0, env:)?.stdout == "1\n2\nafter\n"
  let skipped_body = "let modules = [first_bound, second]\nif args.len() == 1 {\n  for donor in modules { print level(donor) }\n}\nprint \"after\"\n"
  assert test.expect(ctx, DRIVER_MODULES + skipped_body, status: 0, env:)?.stdout == "after\n"
  Ok()
}

test test_driver_proves_module_loop_from_checked_list_splices { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let inputs = [
    {prefix: "[first_bound]", expected: "1\n2\n"},
    {prefix: "[]", expected: "2\n"},
  ]
  for fixture in inputs {
    let body = f"let prefix: List[C] = {fixture.prefix}\nfor donor in [@prefix, second] {{ print level(donor) }}\n"
    let result = test.expect(ctx, DRIVER_MODULES + body, status: 0, env:)?
    assert result.stdout == fixture.expected, result.stdout
    assert result.stderr == "", result.stderr
  }
  Ok()
}

test test_driver_rejects_incompatible_and_non_list_module_splices { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let wrong_schema = "use wrong\nlet prefix = [wrong]\nfor donor in [@prefix, first_bound] { print level(donor) }\n"
  test.expect(ctx, DRIVER_MODULES + wrong_schema, status: 2, stderr: ["check.type-mismatch", "mismatched export"], env:)?
  let not_a_list = "use wrong\nlet prefix = wrong\nfor donor in [@prefix, first_bound] { print level(donor) }\n"
  test.expect(ctx, DRIVER_MODULES + not_a_list, status: 2, stderr: ["check.list-splice-type"], env:)?
  Ok()
}

test test_driver_proves_immutable_named_module_splice_writers { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let inputs = [
    {body: "let donors = [@prefix, second]\n", output: "1\n2\n"},
    {body: "let spliced = [@prefix, second]\nlet donors = spliced\n", output: "1\n2\n"},
    {body: "let spliced = [@prefix, second]\nlet donors = [@spliced, first_bound]\n", output: "1\n2\n1\n"},
    {body: "let donors = [@prefix]\n", output: "1\n"},
  ]
  for fixture in inputs {
    let source = DRIVER_MODULES + "let prefix: List[C] = [first_bound]\n" + fixture.body + "for donor in donors { print level(donor) }\n"
    let result = test.expect(ctx, source, status: 0, env:)?
    assert result.stdout == fixture.output, result.stdout
    assert result.stderr == "", result.stderr
  }
  Ok()
}

test test_driver_keeps_iterative_aliases_out_of_module_splice_depth { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let prefix = DRIVER_MODULES + "let prefix: List[C] = [first_bound]\n"
  var aliases = ""
  for index in range(1, 13) {
    aliases += f"let donor{index} = donor{index - 1}\n"
  }
  for declaration in [
    "let donor0 = [first_bound, second]\n",
    "let donor0: List[C] = [@prefix, second]\n",
    "let donor0 = [@prefix, second]\n",
  ] {
    let source = prefix + declaration + aliases + "for donor in donor12 { print level(donor) }\n"
    let result = test.expect(ctx, source, status: 0, env:)?
    assert result.stdout == "1\n2\n", result.stdout
    assert result.stderr == "", result.stderr
  }
  Ok()
}

test test_driver_rejects_cyclic_and_incompatible_named_module_splices { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let cycle = "let donors = [@donors, second]\nfor donor in donors { print level(donor) }\n"
  test.expect(ctx, DRIVER_MODULES + cycle, status: 2, stderr: ["check.unresolved-name"], env:)?
  let wrong_schema = "use wrong\nlet prefix: List[C] = [first_bound]\nlet donors = [@prefix, wrong]\nfor donor in donors { print level(donor) }\n"
  test.expect(ctx, DRIVER_MODULES + wrong_schema, status: 2, stderr: ["check.type-mismatch", "mismatched export"], env:)?
  Ok()
}

test test_driver_proves_module_loops_at_any_statement_depth { |ctx|
  let root = driver_module_loop_fixtures(ctx)?
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let modules = "let modules = [first_bound, second]\n"
  let each = "for donor in modules { print level(donor) }"
  let inputs = [
    {body: f"if true {{\n  print \"a\"\n  {each}\n  print \"b\"\n}}\n", output: "a\n1\n2\nb\n"},
    {body: f"if args.len() == 1 {{ print \"x\" }} else {{ {each} }}\n", output: "1\n2\n"},
    {body: f"if args.len() == 1 {{ {each} }} else if args.len() == 0 {{ {each} }} else {{ print \"c\" }}\n", output: "1\n2\n"},
    {body: f"if true {{\n  {each}\n  {each}\n}}\n", output: "1\n2\n1\n2\n"},
    {body: f"for _ in range(2) {{ {each} }}\n", output: "1\n2\n1\n2\n"},
    {body: f"var turn = 0\nwhile turn < 2 {{\n  turn += 1\n  {each}\n}}\n", output: "1\n2\n1\n2\n"},
    {body: f"match 1 {{ 1 => {{ {each} }}, else => {{}} }}\n", output: "1\n2\n"},
    {body: f"match \"a\" {{ \"a\" => {{ {each} }}, else => {{}} }}\n", output: "1\n2\n"},
    {body: "for left in modules { for right in modules { print (level(left) * 10 + level(right)) } }\n", output: "11\n12\n21\n22\n"},
    {body: "if true {\n  let local = [first_bound, second]\n  for donor in local { print level(donor) }\n}\n", output: "1\n2\n"},
  ]
  for fixture in inputs {
    let result = test.expect(ctx, DRIVER_MODULES + modules + fixture.body, status: 0, env:)?
    assert result.stdout == fixture.output, fixture.body + result.stdout
    assert result.stderr == "", result.stderr
  }
  Ok()
}
