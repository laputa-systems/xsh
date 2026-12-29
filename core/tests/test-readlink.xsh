type Outcome = {status: Int, stdout: Str, stderr: Str}

proc run_applet(ctx: TestContext, root: Path, args: List[Str], tempdir = "") [fs, process, error] -> Result[Outcome] {
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/readlink.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(args), root, {TMPDIR: tempdir, LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_readlink { |ctx|
  let root = test.temp_dir(ctx, name: "readlink")?
  let target = fp"{root}/target.txt"
  let link = fp"{root}/link.txt"
  target.write("ok")
  link.symlink(to: target)
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/readlink.xsh" -- $link
  assert "target.txt" in output
  let resolved = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/readlink.xsh" -- -f $link
  assert resolved.trim() == target.resolve()?.display()
  let resolved_long = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/readlink.xsh" -- --canonicalize $link
  assert resolved_long.trim() == target.resolve()?.display()
}


test test_readlink_missing_components_and_silent_failure { |ctx|
  let root = test.temp_dir(ctx, name: "readlink-missing")?
  fp"{root}/link".symlink(to: p"missing")
  assert run_applet(ctx, root, ["-f", "link"])?.stdout == root.display() + "/missing\n"
  assert run_applet(ctx, root, ["-e", "link"])?.status == 1
  assert run_applet(ctx, root, ["-m", "absent/child/../last"])?.stdout == root.display() + "/absent/last\n"
  let silent = run_applet(ctx, root, ["not-a-link", "link"])?
  assert silent.status == 1
  assert silent.stderr == ""
  assert silent.stdout == "missing\n"
  assert run_applet(ctx, root, ["-z", "link"])?.stdout == "missing\0"
}

test test_readlink_without_a_file_reports_required_argument { |ctx|
  let root = test.temp_dir(ctx, name: "readlink-no-file")?
  let result = run_applet(ctx, root, [])?
  assert result.status == 1
  assert result.stderr == "readlink: missing operand\nTry 'readlink --help' for more information.\n", result.stderr
  assert result.stdout == ""
}

test test_readlink_accepts_non_utf8_symlink_names { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "readlink-invalid-utf8")?.resolve()?
  let target = bytes.concat([root.bytes(), b"/target_file"]) as Path
  let link = bytes.concat([root.bytes(), b"/symlink_\xff\xfe"]) as Path
  target.write("ok")
  link.symlink(to: target)
  let script = fp"{ctx.core_dir}/readlink.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let words: List[Union[Str, Path]] = [ctx.xsh_bin, script, link]
  let status = process.run(process.command_argv(ctx.xsh_bin, words, root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert status.exit_code()? == 0
  assert stdout.read_bytes()? == bytes.concat([target.bytes(), b"\n"])
  assert stderr.read_bytes()? == b""
}

test test_readlink_canonical_modes_keep_raw_components { |ctx|
  let root = test.temp_dir(ctx, name: "readlink-raw-canonical")?.resolve()?
  let raw_dir = bytes.concat([root.bytes(), b"/inside\xff"]) as Path
  if let Err(failure) = raw_dir.mkdir() {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let target = bytes.concat([root.bytes(), b"/inside\xff/child\xfe"]) as Path
  target.write("ok")
  fp"{root}/alias".symlink(to: b"inside\xff/child\xfe" as Path)
  fp"{root}/dangling".symlink(to: b"inside\xff/absent\xfe" as Path)
  let stdout = fp"{root}/out"
  let stderr = fp"{root}/err"
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/readlink.xsh", "--"]
  let absolute = bytes.concat([target.bytes(), b"\n"])
  let missing = bytes.concat([root.bytes(), b"/inside\xff/absent\xfe\n"])
  let args: List[List[Union[Str, Path]]] = [["alias"], ["-f", "alias"], ["-e", "alias"], ["-f", "dangling"], ["-m", b"inside\xff/new/child" as Path]]
  let outputs = [b"inside\xff/child\xfe\n", absolute, absolute, missing, bytes.concat([root.bytes(), b"/inside\xff/new/child\n"])]
  for i in range(args.len()) {
    let plan = process.command_argv(ctx.xsh_bin, prefix.extend(args[i]), root, {LC_ALL: "C"}, b"", stdout, stderr)
    let status = process.run(plan)?
    assert status.exited_with(0)
    assert stdout.read_bytes()? == outputs[i]
    assert stderr.read_bytes()? == b""
  }
  let failed: List[Union[Str, Path]] = ["-ev", "dangling"]
  let plan = process.command_argv(ctx.xsh_bin, prefix.extend(failed), root, {LC_ALL: "C"}, b"", stdout, stderr)
  let status = process.run(plan)?
  assert status.exited_with(1)
  assert stdout.read_bytes()? == b""
  assert stderr.read_bytes()? == b"readlink: dangling: No such file or directory\n"
}

test test_readlink_last_abbreviated_mode_wins { |ctx|
  let root = test.temp_dir(ctx, name: "readlink-abbreviated-mode")?.resolve()?
  fp"{root}/file".write("contents")
  let missing = run_applet(ctx, root, ["--canonicalize-existing", "--canonicalize-miss", "not/here"])?
  assert missing.status == 0 and missing.stderr == ""
  assert missing.stdout == root.display() + "/not/here\n"

  let existing = run_applet(ctx, root, ["-m", "--canonicalize-exist", "not/here"])?
  assert existing.status == 1 and existing.stdout == "" and existing.stderr == ""

  let verbose = run_applet(ctx, root, ["-q", "--verb", "file"])?
  assert verbose.status == 1 and verbose.stdout == ""
  assert verbose.stderr == "readlink: file: Invalid argument\n"
  let quiet = run_applet(ctx, root, ["-v", "--qui", "file"])?
  assert quiet.status == 1 and quiet.stdout == "" and quiet.stderr == ""
}
