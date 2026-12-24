# CLI-observable cases of lint_redundant_default_remove_tests.rs.
# The registry implementation/default consistency test stays in Rust.
type Captured = {status: Status, stdout: Str, stderr: Str}

const rule = "lint.redundant-default"

proc lint(file: Path, flags: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @flags $file
  }?
}

proc assert_checked(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

proc assert_removed(file: Path) [process, env, error] {
  # The source only creates and removes "stale" and "tree" underneath
  # the private test directory.
  let ran = cd (file.parent()) {
    run.capture --text "xsh" $file
  }?
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stderr == "", ran.stderr
  assert ran.stdout == "false false\nfalse false\n", ran.stdout
}

test test_redundant_remove_default_rewrites_all_four_call_shapes_and_preserves_execution { |ctx|
  let dir = test.temp_dir(ctx, name: "remove-default-lint")?
  let file = fp"{dir}/case.xsh"
  let source = r"""proc clean(stale: Path, root: Path) [fs, error] {
  stale.remove(missing_ok: true)
  root.remove(missing_ok: true)
  root.remove(
    missing_ok: true,
  )
  let _ = fp"{root}/cache".remove(missing_ok: true)
}
"""
  let tail = r"""
let stale = p"stale"
let tree = p"tree"
stale.write("text")
tree.mkdir()
fp"{tree}/cache".write("leaf")
clean(stale, tree)
print (stale.exists()?) (tree.exists()?)
clean(stale, tree)
print (stale.exists()?) (tree.exists()?)
"""
  file.write(source + tail)
  assert_checked(file)
  assert_removed(file)

  let reported = lint(file, [])?
  assert reported.status.exited_with(1), reported.stderr
  assert reported.stderr.split("warn[lint.redundant-default]: `missing_ok: true` is redundant").len() == 5, reported.stderr
  assert reported.stderr.split("help: remove redundant argument").len() == 5, reported.stderr
  let wanted = [
    "stale.remove(missing_ok: true)",
    "root.remove(missing_ok: true)",
    "missing_ok: true,",
    "let _ = fp\"{root}/cache\".remove(missing_ok: true)",
  ]
  let labels = collect {
    for line in reported.stderr.lines() {
      let label = line.trim()
      yield label when label in wanted
    }
  }
  assert labels == wanted, reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  let rewritten = file.read_text()?
  assert rewritten.starts_with("proc clean(stale: Path, root: Path) [fs, error] {"), rewritten
  assert rewritten.ends_with(tail), rewritten
  # Inspect the four call shapes, not the layout of the emptied argument lists.
  let body = rewritten.split(tail)[0]
  let call_shape = body.replace("\n", with: "").replace("\r", with: "").replace("\t", with: "").replace(" ", with: "")
  assert "missing_ok" not in call_shape, rewritten
  assert call_shape.split(".remove(").len() == 5, rewritten
  assert call_shape.split("stale.remove()").len() == 2, rewritten
  assert call_shape.split("root.remove()").len() == 3, rewritten
  assert "fp\"{root}/cache\".remove()" in call_shape, rewritten
  assert_checked(file)
  assert_removed(file)
  let again = lint(file, [])?
  assert again.status.exited_with(0), again.stderr
}

test test_redundant_remove_default_keeps_strict_dynamic_and_other_remove_contracts { |ctx|
  let dir = test.temp_dir(ctx, name: "remove-default-refusal")?
  let file = fp"{dir}/case.xsh"
  let source = r"""proc remove(stale: Path, missing_ok: Bool = false) [fs, error] {
  stale.remove(missing_ok: false)
  stale.remove(missing_ok: missing_ok)
}

proc clean(stale: Path, root: FsRoot, seen: Map[Int]) [fs, error] {
  var counts = seen
  counts = counts.remove("stale")
  root.remove(p"cache", dir: true)
  remove(stale, missing_ok: true)
  tempdir scratch at stale {
    fp"{scratch}/stamp".write("staged")
  }
  atomically replace stale as partial {
    partial.write(f"{counts.len()}")
  }
}
"""
  # These arbitrary-path functions are checked and linted only, never run.
  file.write(source)
  assert_checked(file)
  let reported = lint(file, [])?
  assert reported.status.exited_with(0), reported.stderr
  assert rule not in reported.stderr, reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == source, source
}
