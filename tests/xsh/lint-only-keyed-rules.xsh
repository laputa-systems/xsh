# Every rule that a `[lint]` key of `xsht-config.ini` turns on or off runs
# when `--only` names it, whatever the key says: naming a rule asks for it.

# A rule with a `[lint]` key: its code, the configuration under which a plain
# `xsht lint` does not run it, and a program it reports.
type KeyedRule = {code: Str, off: Str, source: Str}

const keyed_rules: List[KeyedRule] = [
  {
    code: "lint.prefer-inferred-pure-return",
    off: "",
    source: "pure label(name: Str) -> Str { name.trim() }\nprint label(\"ready\")\n",
  },
  {
    code: "lint.prefer-inferred-proc-return",
    off: "",
    source: "proc parsed(text: Str) -> Result[Int] {\n  text.parse_int()\n}\n\nlet total = parsed(\"1\")?\nassert total == 1\n",
  },
  {
    code: "lint.prefer-set",
    off: "",
    source: "let seen: Map[Str, Bool] = {a: false}\nprint seen.len()\n",
  },
  {
    code: "lint.prefer-text-pattern",
    off: "",
    source: "pure probe(line: Str) -> Str {\n  let parts = line.split(\"=\")\n  let key = parts[0]\n  let value = parts[1]\n  key + value\n}\n\nprint probe(\"a=b\")\n",
  },
  {
    code: "lint.prefer-inferred-private-effects",
    off: "[lint]\nprefer-inferred-private-effects = false\n",
    source: "proc parsed(text: Str) [error] -> Result[Int] {\n  text.parse_int()? + 1\n}\n\nlet total = parsed(\"1\")?\nassert total == 2\n",
  },
  {
    code: "lint.prefer-env-string",
    off: "[lint]\nprefer-env-string = false\n",
    source: "let home = env.get(\"HOME\") ?? \"\"\nassert home.byte_len() >= 0\n",
  },
  {
    code: "lint.prefer-item-shorthand",
    off: "[lint]\nprefer-item-shorthand = false\n",
    source: "type Hit = {url: Str, size: Int}\nlet hits = [Hit(url: \"/a\", size: 1), Hit(url: \"/b\", size: 2)]\nlet urls = hits |> count { |hit| hit.url }\nassert urls.len() == 2\n",
  },
  {
    code: "lint.prefer-tempdir-scope",
    off: "[lint]\nprefer-tempdir-scope = false\n",
    source: "let scratch = fs.tempdir()?\ndefer scratch.close()?\nlet log = fp\"{scratch.host_path()?}/app.log\"\nlog.write(\"ok\\n\")?\nprint log.name()\n",
  },
]

# How many findings with `code` `xsht lint FLAGS main.xsh` reports in `root`.
# The file must parse and check, so that an absent finding is a statement
# about the rule.
proc findings(root: Path, flags: List[Str], code: Str) [process, env, error] -> Result[Int] {
  let linted = cd (root) {
    run.capture --text "xsht" lint @flags main.xsh
  }?

  assert "err[" not in linted.stderr, linted.stderr
  Ok(linted.stderr.split(f"[{code}]").len() - 1)
}

test test_only_runs_every_rule_that_a_lint_key_governs { |ctx|
  for rule in keyed_rules {
    let root = test.temp_dir(ctx, name: "project")?
    fp"{root}/xsht-config.ini".write(rule.off)
    fp"{root}/main.xsh".write(rule.source)
    assert findings(root, [], rule.code)? == 0, f"{rule.code} ran without being asked"
    assert findings(root, ["--only", rule.code], rule.code)? > 0, f"--only {rule.code} did not run the rule"
  }
}

test test_item_shorthand_uses_project_width_for_single_line_eligibility { |ctx|
  let root = test.temp_dir(ctx, name: "item-shorthand-configured-width")?
  fp"{root}/xsht-config.ini".write("[format]\nline-width = 40\n")
  let source = "type Hit = {url: Str}\nlet hits = [Hit(url: \"https://example.invalid/item\")]\nlet urls = hits |> map { |hit| hit.url.trim().upper().replace(\"this string makes the callback longer than forty columns\", with: \"short\") }\nprint urls.len()\n"
  fp"{root}/main.xsh".write(source)

  let checked = run.capture --text "xsht" check fp"{root}/main.xsh"
  assert checked.status.exited_with(0), checked.stderr
  let linted = run.capture --text "xsht" lint --only lint.prefer-item-shorthand fp"{root}/main.xsh"
  assert linted.status.exited_with(1), linted.stderr
  assert "help: rewrite this callback with an implicit item -> .url.trim()\n" in linted.stderr, linted.stderr
  assert "  .replace(\n" in linted.stderr, linted.stderr
  assert "this string makes the callback longer than forty columns" in linted.stderr, linted.stderr
}

test test_item_shorthand_preserves_inferred_variants_in_handlers { |ctx|
  let root = test.temp_dir(ctx, name: "item-shorthand-inferred-variant")?
  let code = "lint.prefer-item-shorthand"
  fp"{root}/main.xsh".write("""
error ParseFailure = Refused

proc parse(text: Str) -> Result[Int, ParseFailure] {
  let value = text.parse_int() ?? { |failure|
    fail .Refused(failure.message)
  }
  Ok(value)
}
""")
  assert findings(root, ["--only", code], code)? == 0

  fp"{root}/main.xsh".write("""
let value = "bad".parse_int() ?? { |failure| failure.message.byte_len() }
assert value > 0
""")
  assert findings(root, ["--only", code], code)? == 1
  let fixed = cd (root) {
    run.capture --text "xsht" lint --fix --only $code main.xsh
  }?
  assert "err[" not in fixed.stderr, fixed.stderr
  assert ".message.byte_len()" in fp"{root}/main.xsh".read_text()?
  let checked = run.capture --text "xsht" check fp"{root}/main.xsh"
  assert checked.status.exited_with(0), checked.stderr
}

test test_item_shorthand_keeps_a_program_that_runs_running { |ctx|
  let root = test.temp_dir(ctx, name: "item-shorthand-narrowed-field")?
  let main = fp"{root}/main.xsh"
  let blocks = [
    {block: "{ |n| n.verdict != null and n.verdict != \"a\" }", shorthand: ".verdict != null and .verdict != \"a\""},
    {block: "{ |n| n.verdict == null or n.verdict > \"a\" }", shorthand: ".verdict == null or .verdict > \"a\""},
    {block: "{ |n| n.part != null and n.part.name != null }", shorthand: ".part != null and .part.name != null"},
    {block: "{ |n| if n.size != null { n.size > 1 } else { false } }", shorthand: "{ if .size != null { .size > 1 } else { false } }"},
  ]
  for case in blocks {
    main.write(f"""
type Part = {{name: Str?}}
type Node = {{verdict: Str?, size: Int?, part: Part?}}

pure matching(nodes: List[Node]) -> Int {{
  nodes |> where {case.block} |> count()
}}

print ${{matching([
  {{verdict: "b", size: 2, part: {{name: null}}}},
  {{verdict: "a", size: null, part: null}},
  {{verdict: null, size: 1, part: {{name: "p"}}}},
])}}
""")
    let before = run.capture --text "xsh" $main
    assert before.status.exited_with(0), before.stderr
    let _ = run.capture --text "xsht" lint --fix --only lint.prefer-item-shorthand $main
    let fixed = main.read_text()?
    assert f"where {case.shorthand} |>" in fixed, fixed
    let checked = run.capture --text "xsht" check $main
    assert checked.status.exited_with(0), checked.stderr
    let after = run.capture --text "xsh" $main
    assert after.status.exited_with(0) and after.stdout == before.stdout, after.stderr
  }
}

# A project whose `check --annotate` writes return annotations keeps them: the
# two rules that remove a return stay off there however they are asked for.
test test_only_does_not_remove_returns_that_annotate_writes { |ctx|
  for rule in keyed_rules {
    continue unless rule.code in ["lint.prefer-inferred-pure-return", "lint.prefer-inferred-proc-return"]
    let root = test.temp_dir(ctx, name: "project")?
    fp"{root}/xsht-config.ini".write("[check]\nannotate = returns\n")
    fp"{root}/main.xsh".write(rule.source)
    assert findings(root, ["--only", rule.code], rule.code)? == 0, rule.code
  }
}
