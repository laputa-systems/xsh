use prose

const rules = prose.Policy(
  pages: ["README.md", "docs/guide.md"],
  records: ["docs/rfc/"],
  leaving: [prose.Leaving(path: "docs/SPEC.md", ceiling: 3)],
  exceptions: [prose.Exception(path: "docs/guide.md", text: "quoted MUST", reason: "quotes another standard")],
)

proc prose_tree(ctx: TestContext) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name: "prose")?
  fp"{root}/docs/rfc".mkdir()
  fp"{root}/formal".mkdir()
  fp"{root}/README.md".write("# Readme\n")
  fp"{root}/docs/guide.md".write("Teaching `MUST` in code is fine.\n\n```text\nMUST in a fence\n```\n\nA quoted MUST stays.\n")
  fp"{root}/docs/rfc/XSH-1-idea.md".write("A proposal.\n")
  fp"{root}/docs/SPEC.md".write("one\ntwo\nthree\n")
  root
}

test clean_tree_passes { |ctx|
  let root = prose_tree(ctx)?
  assert prose.problems(root, rules)? == []
}

test unlisted_markdown_fails { |ctx|
  let root = prose_tree(ctx)?
  fp"{root}/docs/NEW.md".write("text\n")
  fp"{root}/formal/NOTES.md".write("text\n")
  let found = prose.problems(root, rules)?
  assert found.len() == 2
  assert found[0].starts_with("docs/NEW.md: not in the prose allowlist")
  assert found[1].starts_with("formal/NOTES.md: not in the prose allowlist")
}

test missing_listed_document_fails { |ctx|
  let root = prose_tree(ctx)?
  fp"{root}/docs/SPEC.md".remove()
  assert prose.problems(root, rules)? == ["docs/SPEC.md: listed in dev/prose.xsh but missing; delete its entry"]
}

test leaving_document_cannot_grow { |ctx|
  let root = prose_tree(ctx)?
  fp"{root}/docs/SPEC.md".write("one\ntwo\nthree\nfour\n")
  let found = prose.problems(root, rules)?
  assert found.len() == 1
  assert found[0].starts_with("docs/SPEC.md: 4 lines, ceiling 3")
}

test rule_language_in_a_page_fails { |ctx|
  let root = prose_tree(ctx)?
  fp"{root}/docs/guide.md".write("A value MUST be checked.\nstmt ::= expr\n```ebnf\nx = y ;\n```\n")
  fp"{root}/docs/rfc/XSH-2-rule.md".write("It SHALL fail.\n")
  let found = prose.problems(root, rules)?
  assert found.len() == 4
  assert found[0].starts_with("docs/guide.md:1: normative keyword")
  assert found[1].starts_with("docs/guide.md:2: grammar production")
  assert found[2].starts_with("docs/guide.md:3: grammar fence")
  assert found[3].starts_with("docs/rfc/XSH-2-rule.md:1: normative keyword")
}
