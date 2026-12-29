type Outcome = {status: Int, stdout: Str, stderr: Str}

proc run_applet(ctx: TestContext, root: Path, args: List[Str], tempdir = "") [fs, process, error] -> Result[Outcome] {
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/dirname.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(args), root, {TMPDIR: tempdir, LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_dirname { |ctx|
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/dirname.xsh" -- /tmp/demo/file.txt
  assert output.trim() == "/tmp/demo"
  let many = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/dirname.xsh" -- /tmp/a/one.txt /tmp/b/two.txt
  assert "/tmp/a" in many
  assert "/tmp/b" in many
}


test test_dirname_lexical_components_and_nul { |ctx|
  let root = test.temp_dir(ctx, name: "dirname-lexical")?
  let result = run_applet(ctx, root, ["-z", "foo/./bar", "foo//bar///", "//", "", "foo/."])?
  assert result.status == 0
  assert result.stdout == "foo/.\0foo\0/\0.\0foo\0"
  assert run_applet(ctx, root, [])?.status == 1
}


test test_dirname_unicode_components { |ctx|
  let root = test.temp_dir(ctx, name: "dirname-unicode")?
  assert run_applet(ctx, root, ["emoji/😀", "😀/.", "😀///file"])?.stdout == "emoji\n😀\n😀\n"
}

test test_dirname_invalid_utf8_paths { |ctx|
  let root = test.temp_dir(ctx, name: "dirname-invalid-utf8")?
  let script = fp"{ctx.core_dir}/dirname.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let first_name = b"test_\xff\xfe/file.txt" as Path
  let words: List[Union[Str, Path]] = [ctx.xsh_bin, script, "--", first_name]
  let first = process.run(process.command_argv(ctx.xsh_bin, words, root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert first.exit_code()? == 0
  assert stdout.read_bytes()? == b"test_\xff\xfe\n"

  let second_name = b"/test_\xff\xfe/." as Path
  let second_words: List[Union[Str, Path]] = [ctx.xsh_bin, script, "--", second_name]
  let second = process.run(process.command_argv(ctx.xsh_bin, second_words, root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert second.exit_code()? == 0
  assert stdout.read_bytes()? == b"/test_\xff\xfe\n"
}

test test_dirname_distinguishes_raw_options_and_operands { |ctx|
  let root = test.temp_dir(ctx, name: "dirname-raw-options")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/dirname.xsh", "--"]
  let short_arguments: List[Union[Str, Path]] = [b"-x\xff" as Path]
  let short = process.command_argv(ctx.xsh_bin, prefix.extend(short_arguments), root, {LC_ALL: "C"}, b"", out, err)
  let short_status = process.run(short)?
  assert short_status.exited_with(1)
  assert out.read_bytes()? == b""
  assert err.read_bytes()? == b"dirname: invalid option -- 'x'\nTry 'dirname --help' for more information.\n"
  let long_arguments: List[Union[Str, Path]] = [b"--unknown=\xff" as Path]
  let long = process.command_argv(ctx.xsh_bin, prefix.extend(long_arguments), root, {LC_ALL: "C"}, b"", out, err)
  let long_status = process.run(long)?
  assert long_status.exited_with(1)
  assert out.read_bytes()? == b""
  assert err.read_bytes()? == b"dirname: unrecognized option '--unknown=\xff'\nTry 'dirname --help' for more information.\n"
  let positional_arguments: List[Union[Str, Path]] = ["-z", "--", b"-x\xff/a" as Path]
  let positional = process.command_argv(ctx.xsh_bin, prefix.extend(positional_arguments), root, {LC_ALL: "C"}, b"", out, err)
  let positional_status = process.run(positional)?
  assert positional_status.exited_with(0)
  assert out.read_bytes()? == b"-x\xff\0"
  assert err.read_bytes()? == b""
}
