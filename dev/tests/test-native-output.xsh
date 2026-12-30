use native

test test_native_output_replaces_only_the_executable_and_preserves_inputs { |ctx|
  let root = test.temp_dir(ctx, name: "native-output")?
  let built = root / "built"
  let program = root / "program.xsh"
  let out = root / "bin" / "program"
  program.write("pure main() -> Int { 1 }", mode: 0o755)
  built.write("first", mode: 0o755)
  native.publish_executable(built, program, out)
  assert out.read_text()? == "first"
  assert out.executable()?
  let first = fs.stat(out, follow_symlinks: false)?
  native.publish_executable(built, program, out)
  assert out.read_text()? == "first"
  assert fs.stat(out, follow_symlinks: false)?.ino != first.ino
  built.write("second", mode: 0o755)
  native.publish_executable(built, program, out)
  assert out.read_text()? == "second"
  assert out.metadata()?.mode % 512 == 0o755
  assert program.read_text()? == "pure main() -> Int { 1 }"
  assert built.read_text()? == "second"
  assert (fs.children(out.parent())? |> map .name |> collect) == ["program"]
}

test test_native_output_refuses_symlinks_nonexecutables_and_aliases { |ctx|
  let root = test.temp_dir(ctx, name: "native-output-refusal")?
  let built = root / "built"
  let program = root / "program.xsh"
  let text = root / "text"
  let link = root / "link"
  let dangling = root / "dangling"
  let directory = root / "directory"
  let alias = root / "alias"
  let built_alias = root / "built-alias"
  built.write("binary", mode: 0o755)
  program.write("source", mode: 0o755)
  text.write("text", mode: 0o644)
  link.symlink(to: program)
  dangling.symlink(to: p"missing")
  directory.mkdir()
  program.hardlink(at: alias)
  built.hardlink(at: built_alias)
  for refused in [text, link, dangling, directory, program, built, alias, built_alias] {
    assert native.publish_executable(built, program, refused) is Err(_), refused.display()
  }
  assert program.read_text()? == "source"
  assert built.read_text()? == "binary"
  assert text.read_text()? == "text"
  assert link.readlink()? == program
  assert dangling.readlink()? == p"missing"
  assert ! (root / "missing").exists()?
  assert fs.stat(directory, follow_symlinks: false)?.kind == "dir"
  assert alias.read_text()? == "source"
  assert built_alias.read_text()? == "binary"
  let previous = root / "previous"
  previous.write("previous", mode: 0o755)
  assert native.publish_executable(root / "missing-build", program, previous) is Err(_)
  assert previous.read_text()? == "previous"
}
