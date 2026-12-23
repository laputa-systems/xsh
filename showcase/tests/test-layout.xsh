# Keep the Showcase tree flat and give each source script a native test.
# Only source entries at the root need a counterpart; tests do not.
proc layout_problem(root: Path) -> Result[Str?] {
  let entries = fs.children(root, stat: false)? |> collect()
  for entry in entries {
    let path = entry.path
    if entry.name == "tests" {
      guard path.is_dir() ?? false else {
        return Ok("showcase/tests must be a directory")
      }
      continue
    }
    return Ok(f"unexpected showcase subdirectory: {entry.name}") when path.is_dir() ?? false
    return Ok(f"showcase README belongs in a script header: {entry.name}") when path.ext() == "md"
  }

  let scripts = entries |> where { .name != "tests" and .path.ext() == "xsh" } |> map .path
  return Ok("showcase has no scripts") when scripts.is_empty()
  for script in scripts {
    let stem = script.with_ext("").basename()
    let name = f"test-{stem}.xsh"
    return Ok(f"missing showcase test: {name}") when ! (fp"{root}/tests/{name}".is_file() ?? false)
  }
  Ok(null)
}

test test_showcase_scripts_have_flat_layout_and_native_tests {
  let failure = layout_problem(p"showcase")?
  assert failure == null, failure ?? ""
}

test test_showcase_layout_rejects_missing_or_wrong_entry_types { |ctx|
  let root = test.temp_dir(ctx, name: "showcase-layout")?
  assert layout_problem(root)? == "showcase has no scripts"

  let tests = fp"{root}/tests"
  tests.write("")
  assert layout_problem(root)? == "showcase/tests must be a directory"
  tests.remove()
  tests.mkdir()

  let nested = fp"{root}/nested"
  nested.mkdir()
  assert layout_problem(root)? == "unexpected showcase subdirectory: nested"
  nested.remove()

  let readme = fp"{root}/README.md"
  readme.write("")
  assert layout_problem(root)? == "showcase README belongs in a script header: README.md"
  readme.remove()

  fp"{root}/.md".write("")
  fp"{root}/example.part.xsh".write("")
  fp"{tests}/test-example.xsh".write("")
  assert layout_problem(root)? == "missing showcase test: test-example.part.xsh"

  let expected = fp"{tests}/test-example.part.xsh"
  expected.mkdir()
  assert layout_problem(root)? == "missing showcase test: test-example.part.xsh"
  expected.remove()
  expected.write("")
  assert layout_problem(root)? == null
}
