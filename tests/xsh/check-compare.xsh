type Captured = {status: Status, stdout: Str, stderr: Str}

proc write_sources(root: Path, sources: Map[Str, Str]) [fs, error] {
  root.mkdir()
  for name in sources.keys() {
    let file = fp"{root}/{name}"
    file.parent().mkdir()
    file.write(sources[name])
  }
}

proc compare_trees(tool: Path, original: Path, candidate: Path, selected: Path) [process, env, error] -> Captured {
  run.capture --text $tool check --compare-with $original --candidate-root $candidate $selected
}

proc compare_fixture(
  ctx: TestContext,
  original: Map[Str, Str],
  candidate: Map[Str, Str],
) [fs, process, env, error] -> Captured {
  let root = test.temp_dir(ctx)?
  let old = fp"{root}/original"
  let new = fp"{root}/candidate"
  write_sources(old, original)
  write_sources(new, candidate)
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let outcome = compare_trees(tool, old, new, fp"{new}/main.xsh")
  for name in original.keys() {
    assert fp"{old}/{name}".read_text()? == original[name]
  }

  for name in candidate.keys() {
    assert fp"{new}/{name}".read_text()? == candidate[name]
  }

  outcome
}

test test_xsht_check_compare_qualifies_generic_equivalence_and_concrete_instances { |ctx|
  for row in [
    ["pure identity(value) { value }\n", "pure identity(value) { value }\n"],
    ["pure identity(value: Int) -> Int { value }\n", "pure identity(value) { value }\n"],
  ] {
    let original = row[0]
    let candidate = row[1]
    let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
    assert output.status.exited_with(0), output.stderr
    assert output.stdout == "xsht check interface qualification: 1 callable, 0 CLI\n"
  }
}

test test_xsht_check_compare_rejects_declaration_and_contract_mutations { |ctx|
  for row in [
    [
      "pure keep(value: Int) -> Int { value }\npure removed() -> Int { 1 }\n",
      "pure keep(value: Int) -> Int { value }\n",
      "missing candidate declaration",
    ],
    [
      "pure keep(value: Int) -> Int { value }\n",
      "pure keep(value: Int) -> Int { value }\npure extra() -> Int { 1 }\n",
      "extra candidate declaration",
    ],
    [
      "pure keep(value: Int) -> Int { value }\n",
      "let value = 1\n",
      "missing candidate declaration",
    ],
    [
      "pure choose(left, right) { left }\n",
      "pure choose(left, right) { right }\n",
      "contract mismatch",
    ],
    [
      "pure keep(value: Int) -> Int { value }\n",
      "proc keep(value: Int) -> Int { return value }\n",
      "contract mismatch",
    ],
    [
      "proc perform() [] {}\n",
      "proc perform() [io] { print \"changed effect\" }\n",
      "contract mismatch",
    ],
    [
      "pure keep(value: Int) -> Int { value }\n",
      "pure keep(value: Int) -> Int { \"wrong\" }\n",
      "qualification failed",
    ],
    [
      "pure choose(value: Str) -> Int { 1 }\n",
      "pure choose(value) { value }\n",
      "cannot establish interface compatibility",
    ],
    [
      "let value = 1\n",
      "let value = 1\n",
      "must contain callable declarations",
    ],
  ] {
    let original = row[0]
    let candidate = row[1]
    let diagnostic = row[2]
    let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
    assert output.status.exited_with(2), output.stderr
    assert diagnostic in output.stderr, output.stderr
  }
}

test test_xsht_check_compare_rejects_incomplete_or_mutating_options { |ctx|
  for args in [
    ["check", "--compare-with", "."],
    ["check", "--candidate-root", "."],
    ["check", "--compare-with", ".", "--candidate-root", "."],
    ["check", "--compare-with", ".", "--candidate-root", ".", "--annotate", "main.xsh"],
    ["check", "--compare-with", ".", "--candidate-root", ".", "--summary", "main.xsh"],
  ] {
    let output = run.capture --text fp"{ctx.xsh_bin.parent()}/xsht" @args
    assert output.status.exited_with(2), output.stderr
  }
}

test test_xsht_check_compare_qualifies_cli_parsing_contracts { |ctx|
  let original = "cli main build(jobs: Int = 4, ...files: List[Str]) [] {}\ncli main status() [] {}\n"
  let candidate = "type Unrelated = Int\ncli main status() [] {}\ncli main build(jobs = 4, ...files: List[Str]) [] {}\n"
  let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "xsht check interface qualification: 0 callable, 2 CLI\n"
}

test test_xsht_check_compare_rejects_cli_parsing_mutations { |ctx|
  let original = "cli main build(jobs: Int = 4, ...files: List[Str]) [] {}\n"
  for candidate in [
    "cli main build(jobs: Int = 5, ...files: List[Str]) [] {}\n",
    "cli main build(jobs: UInt = 4, ...files: List[Str]) [] {}\n",
    "cli main build(workers: Int = 4, ...files: List[Str]) [] {}\n",
    "cli main build(jobs: Int = 4, files: List[Str] = []) [] {}\n",
    "cli main check(jobs: Int = 4, ...files: List[Str]) [] {}\n",
    "cli main build(jobs: Int = 4, ...files: List[Str]) [io] {}\n",
  ] {
    let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
    assert output.status.exited_with(2), output.stderr
    let stderr = output.stderr
    assert "CLI parsing contract" in stderr or "missing candidate declaration" in stderr, stderr
  }

  let original_default = "pure jobs() -> Int { 4 }\ncli main(count: Int = jobs()) [] {}\n"
  let candidate_default = "pure jobs() -> Int { 4 }\ncli main(count: Int = jobs() + 0) [] {}\n"
  let output = compare_fixture(ctx, {"main.xsh": original_default}, {"main.xsh": candidate_default})
  assert output.status.exited_with(2), output.stderr
  assert "CLI parsing contract" in output.stderr, output.stderr
}

test test_xsht_check_compare_accepts_equivalent_stream_and_nested_schema_contracts { |ctx|
  for source in [
    "stream numbers() [] -> Stream[Int] { yield 1 }\n",
    "type Item = {value: Int}\ntype Make = pure(value: Int) -> Item\npure keep(make: Make) -> Make { make }\n",
  ] {
    let shifted = f"type Unrelated = Int\n{source}"
    let output = compare_fixture(ctx, {"main.xsh": source}, {"main.xsh": shifted})
    assert output.status.exited_with(0), output.stderr
  }
}

test test_xsht_check_compare_rejects_export_visibility_changes { |ctx|
  for row in [
    ["export pure keep() -> Int { 1 }\n", "pure keep() -> Int { 1 }\n"],
    ["pure keep() -> Int { 1 }\n", "export pure keep() -> Int { 1 }\n"],
  ] {
    let original = row[0]
    let candidate = row[1]
    let control = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": original})
    assert control.status.exited_with(0), control.stderr
    let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
    assert output.status.exited_with(2), output.stderr
    assert "export visibility mismatch" in output.stderr, output.stderr
  }
}

test test_xsht_check_compare_rejects_changed_pipeline_selection_with_same_interface { |ctx|
  let original = "pure aggregate(items: List[Int]) -> Int { items |> count() }\n"
  let candidate = "pure aggregate(items: List[Int]) -> Int { items |> sum() }\n"
  for source in [original, candidate] {
    let control = compare_fixture(ctx, {"main.xsh": source}, {"main.xsh": source})
    assert control.status.exited_with(0), control.stderr
  }

  let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
  assert output.status.exited_with(2), output.stderr
  assert output.stdout == ""
  let stderr = output.stderr
  assert "checked body contract mismatch" in stderr, stderr
  assert "main.xsh::aggregate" in stderr, stderr
}

test test_xsht_check_compare_rejects_removed_unsigned_local_validation { |ctx|
  let original = "proc bounded(value: Int) [] -> Int { let checked: UInt = value; checked }\n"
  let candidate = "proc bounded(value: Int) [] -> Int { let checked = value; checked }\n"
  for source in [original, candidate] {
    let control = compare_fixture(ctx, {"main.xsh": source}, {"main.xsh": source})
    assert control.status.exited_with(0), control.stderr
  }

  let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
  assert output.status.exited_with(2), output.stderr
  assert output.stdout == ""
  let stderr = output.stderr
  assert "checked body contract mismatch" in stderr, stderr
  assert "main.xsh::bounded" in stderr, stderr
}

test test_xsht_check_compare_accepts_removed_plain_integer_local_annotation { |ctx|
  let original = "pure copy(value: Int) -> Int { let checked: Int = value; checked }\n"
  let candidate = "pure copy(value: Int) -> Int { let checked = value; checked }\n"
  for source in [original, candidate] {
    let control = compare_fixture(ctx, {"main.xsh": source}, {"main.xsh": source})
    assert control.status.exited_with(0), control.stderr
  }

  let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
  assert output.status.exited_with(0), output.stderr
  assert ! ("checked body contract mismatch" in output.stderr)
}

test test_xsht_check_compare_rejects_changed_required_effects_with_same_interface { |ctx|
  let original = "proc observe() [time] -> Int { let _ = time.now(); 1 }\n"
  let candidate = "proc observe() [time] -> Int { 1 }\n"
  for source in [original, candidate] {
    let control = compare_fixture(ctx, {"main.xsh": source}, {"main.xsh": source})
    assert control.status.exited_with(0), control.stderr
  }

  let output = compare_fixture(ctx, {"main.xsh": original}, {"main.xsh": candidate})
  assert output.status.exited_with(2), output.stderr
  assert output.stdout == ""
  let stderr = output.stderr
  assert "checked body contract mismatch" in stderr, stderr
  assert "main.xsh::observe" in stderr, stderr
}

test test_xsht_check_compare_preserves_imported_nominal_identity_and_candidate_bytes { |ctx|
  let original: Map[Str, Str] = {
    "main.xsh": "use model as original\npure keep(value: original.Item) -> original.Item { value }\n",
    "model.xsh": "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: 1) }\n",
  }
  let candidate: Map[Str, Str] = {
    "main.xsh": "use model as renamed\npure keep(value: renamed.Item) -> renamed.Item { value }\n",
    "model.xsh": "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: 2) }\n",
  }
  let output = compare_fixture(ctx, original, candidate)
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "xsht check interface qualification: 2 callable, 0 CLI\n"
  let invalid_import: Map[Str, Str] = {
    "main.xsh": candidate["main.xsh"],
    "model.xsh": "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: \"invalid candidate bytes\") }\n",
  }
  let invalid = compare_fixture(ctx, original, invalid_import)
  assert invalid.status.exited_with(2), invalid.stderr
  assert "model.xsh" in invalid.stderr, invalid.stderr
}

test test_xsht_check_compare_rejects_unpaired_sources { |ctx|
  let output = compare_fixture(
    ctx,
    {
      "main.xsh": "use helper\npure keep() -> Int { helper.value() }\n",
      "helper.xsh": "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n",
    },
    {"main.xsh": "use helper\npure keep() -> Int { helper.value() }\n"},
  )
  assert output.status.exited_with(2), output.stderr
  assert "missing candidate source" in output.stderr, output.stderr
  let extra = compare_fixture(
    ctx,
    {"main.xsh": "pure keep() -> Int { 1 }\n"},
    {"main.xsh": "pure keep() -> Int { 1 }\n", "extra.xsh": "pure extra() -> Int { 2 }\n"},
  )
  assert extra.status.exited_with(2), extra.stderr
  assert "extra.xsh" in extra.stderr, extra.stderr
}

test test_xsht_check_compare_skips_irrelevant_symlinks_and_rejects_external_imports { |ctx|
  let root = test.temp_dir(ctx)?
  let original = fp"{root}/original"
  let candidate = fp"{root}/candidate"
  original.mkdir()
  candidate.mkdir()
  for directory in [original, candidate] {
    fp"{directory}/main.xsh".write("pure keep() -> Int { 1 }\n")
  }

  fp"{candidate}/broken".symlink(to: p"absent")
  fp"{candidate}/loop".symlink(to: p".")
  let control = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, fp"{candidate}/main.xsh")
  assert control.status.exited_with(0), control.stderr
  let external = fp"{root}/external.xsh"
  external.write("##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n")
  for directory in [original, candidate] {
    fp"{directory}/external.xsh".symlink(to: external)
    fp"{directory}/main.xsh".write("use external\npure keep() -> Int { external.value() }\n")
  }

  let output = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, fp"{candidate}/main.xsh")
  assert output.status.exited_with(2), output.stderr
  assert "must be a file inside" in output.stderr, output.stderr
}

test test_xsht_check_compare_rejects_retargeted_reachable_symlinks { |ctx|
  for directory_link in [false, true] {
    let root = test.temp_dir(ctx)?
    let original = fp"{root}/original"
    let candidate = fp"{root}/candidate"
    for directory in [original, candidate] {
      directory.mkdir()
      if directory_link {
        fp"{directory}/a".mkdir()
        fp"{directory}/b".mkdir()
        fp"{directory}/a/item.xsh".write(
          "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n",
        )
        fp"{directory}/b/item.xsh".write(
          "##! String values.\n## Return a string.\nexport pure value() -> Str { \"wrong target\" }\n",
        )
        fp"{directory}/main.xsh".write(
          "use helper.item as h\nuse a.item as a\nuse b.item as b\npure keep() -> Int { h.value() }\n",
        )
      } else {
        fp"{directory}/a.xsh".write("##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n")
        fp"{directory}/b.xsh".write(
          "##! String values.\n## Return a string.\nexport pure value() -> Str { \"wrong target\" }\n",
        )
        fp"{directory}/main.xsh".write("use helper as h\nuse a\nuse b\npure keep() -> Int { h.value() }\n")
      }
    }

    if directory_link {
      fp"{original}/helper".symlink(to: p"a")
      fp"{candidate}/helper".symlink(to: p"a")
    } else {
      fp"{original}/helper.xsh".symlink(to: p"a.xsh")
      fp"{candidate}/helper.xsh".symlink(to: p"a.xsh")
    }

    let control = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, fp"{candidate}/main.xsh")
    assert control.status.exited_with(0), control.stderr
    if directory_link {
      fp"{candidate}/helper".unlink()
      fp"{candidate}/helper".symlink(to: p"b")
    } else {
      fp"{candidate}/helper.xsh".unlink()
      fp"{candidate}/helper.xsh".symlink(to: p"b.xsh")
    }

    let output = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, fp"{candidate}/main.xsh")
    assert output.status.exited_with(2), output.stderr
    assert "candidate import resolution differs" in output.stderr, output.stderr
  }
}

test test_xsht_check_compare_rejects_retargeted_entry_symlinks { |ctx|
  for directory_link in [false, true] {
    let root = test.temp_dir(ctx)?
    let original = fp"{root}/original"
    let candidate = fp"{root}/candidate"
    for directory in [original, candidate] {
      directory.mkdir()
      if directory_link {
        fp"{directory}/a".mkdir()
        fp"{directory}/b".mkdir()
        fp"{directory}/a/main.xsh".write("pure value() -> Int { 1 }\n")
        fp"{directory}/b/main.xsh".write("pure value() -> Str { \"other entry\" }\n")
        fp"{directory}/entry".symlink(to: p"a")
      } else {
        fp"{directory}/a.xsh".write("pure value() -> Int { 1 }\n")
        fp"{directory}/b.xsh".write("pure value() -> Str { \"other entry\" }\n")
        fp"{directory}/main.xsh".symlink(to: p"a.xsh")
      }
    }

    let selected = if directory_link { fp"{candidate}/entry/main.xsh" } else { fp"{candidate}/main.xsh" }
    let control = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, selected)
    assert control.status.exited_with(0), control.stderr
    if directory_link {
      fp"{candidate}/entry".unlink()
      fp"{candidate}/entry".symlink(to: p"b")
    } else {
      fp"{candidate}/main.xsh".unlink()
      fp"{candidate}/main.xsh".symlink(to: p"b.xsh")
    }

    let output = compare_trees(fp"{ctx.xsh_bin.parent()}/xsht", original, candidate, selected)
    assert output.status.exited_with(2), output.stderr
    assert "candidate entry resolution differs" in output.stderr, output.stderr
  }
}
