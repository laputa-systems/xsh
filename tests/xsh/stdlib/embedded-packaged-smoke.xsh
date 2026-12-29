# Exercise the shipped executable, not an installed tree or an ambient xsh.
test test_copied_xsh_runs_embedded_apis_from_a_clean_directory { |ctx|
  let root = test.temp_dir(ctx, name: "embedded-package")?.resolve()?
  let binary = fp"{root}/xsh-copy"
  ctx.xsh_bin.resolve()?.copy(to: binary)
  binary.chmod(0o700)
  fp"{root}/smoke.xsh".write("""
proc main() {
  assert env.get_or("XSH_MODULE_PATH", "__not_set__")? == "__not_set__"
  print shlex.quote("a b")
  print bytes.human(2048)
  print time.duration_compact(3661)
  let banner = tui.bold() + "x" + tui.reset()
  print $banner
}
""")
  let files = fs.children(root, stat: false)? |> map .name |> collect()
  assert files.len() == 2
  assert "xsh-copy" in files and "smoke.xsh" in files

  let stdout = test.temp_path(ctx, name: "xsh-copy.stdout")
  let stderr = test.temp_path(ctx, name: "xsh-copy.stderr")
  let command = process.command_argv(binary, [binary, p"smoke.xsh"], cwd: root, stdout:, stderr:, env_clear: true)
  let status = env ({XSH_MODULE_PATH: root}) { process.run(command)? }?
  assert status.exited_with(0), stderr.read_text()?
  assert stderr.read_bytes()? == b""
  assert stdout.read_bytes()? == b"'a b'\n2.0K\n   1h01m\n\x1b[1mx\x1b[0m\n"
}
