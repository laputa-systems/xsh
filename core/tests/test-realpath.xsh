type Outcome = {status: Int, stdout: Str, stderr: Str}

proc run_applet(ctx: TestContext, root: Path, args: List[Str], tempdir = "") [fs, process, error] -> Result[Outcome] {
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/realpath.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(args), root, {TMPDIR: tempdir, LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_realpath { |ctx|
  let root = test.temp_dir(ctx, name: "realpath")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/realpath.xsh" -- $root
  assert output.trim() == root.resolve()?.display()
}


test test_realpath_physical_logical_relative_and_missing { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-resolution")?
  fp"{root}/dir/inner".mkdir()
  fp"{root}/alias".symlink(to: p"dir/inner")
  assert run_applet(ctx, root, ["alias/.."])?.stdout == root.display() + "/dir\n"
  assert run_applet(ctx, root, ["-L", "alias/.."])?.stdout == root.display() + "\n"
  assert run_applet(ctx, root, ["--relative-to=dir", "dir/inner"])?.stdout == "inner\n"
  assert run_applet(ctx, root, ["-m", "--relative-to=dir", "absent"])?.stdout == "../absent\n"
  assert run_applet(ctx, root, ["-e", "absent"])?.status == 1
  assert run_applet(ctx, root, ["-s", "alias"])?.stdout == root.display() + "/alias\n"
}


test test_realpath_canonical_modes_in_order_and_trailing_slashes { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-trailing")?
  fp"{root}/file".write("data")
  fp"{root}/link".symlink(to: p"absent")
  assert run_applet(ctx, root, ["link/"])?.stdout == root.display() + "/absent\n"
  assert run_applet(ctx, root, ["-e", "-m", "absent/child"])?.status == 0
  assert run_applet(ctx, root, ["-m", "-e", "absent/child"])?.status == 1
  assert run_applet(ctx, root, ["-s", "file/."])?.status == 1
  assert run_applet(ctx, root, ["-m", "file/child"])?.stdout == root.display() + "/file/child\n"
}


test test_realpath_empty_relative_options_fail { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-relative-empty")?
  assert run_applet(ctx, root, ["--relative-to=", "."])?.status == 1
  assert run_applet(ctx, root, ["--relative-base=", "--relative-to=.", "."])?.status == 1
}

test test_realpath_accepts_non_utf8_existing_paths { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "realpath-invalid-utf8")?.resolve()?
  let target = bytes.concat([root.bytes(), b"/test_\xff\xfe.txt"]) as Path
  target.write("ok")
  let script = fp"{ctx.core_dir}/realpath.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let words: List[Union[Str, Path]] = [ctx.xsh_bin, script, target]
  let status = process.run(process.command_argv(ctx.xsh_bin, words, root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert status.exit_code()? == 0
  assert stdout.read_bytes()? == bytes.concat([target.bytes(), b"\n"])
  assert stderr.read_bytes()? == b""

  let relative_words: List[Union[Str, Path]] = [ctx.xsh_bin, script, "--", "--relative-to=.", target]
  let relative_status = process.run(process.command_argv(ctx.xsh_bin, relative_words, root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert relative_status.exit_code()? == 0
  assert stdout.read_bytes()? == b"test_\xff\xfe.txt\n"
}

type RawOutcome = {status: Int, stdout: Bytes, stderr: Bytes}
type RawCase = {arguments: List[Union[Str, Path]], expected: Bytes}

proc run_raw_applet(ctx: TestContext, root: Path, arguments: List[Union[Str, Path]]) [fs, process, error] -> Result[RawOutcome] {
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/realpath.xsh", "--"]
  let stdout = fp"{root}/out"
  let stderr = fp"{root}/err"
  let status = process.run(process.command_argv(ctx.xsh_bin, prefix.extend(arguments), root, {LC_ALL: "C"}, b"", stdout, stderr))?
  Ok({status: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

test test_realpath_keeps_raw_relative_roots_and_symlink_targets { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-raw-relative")?.resolve()?
  let raw_dir = bytes.concat([root.bytes(), b"/inside\xff"]) as Path
  if let Err(failure) = raw_dir.mkdir() {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let child = bytes.concat([root.bytes(), b"/inside\xff/child\xfe"]) as Path
  let inner = bytes.concat([root.bytes(), b"/inside\xff/inner"]) as Path
  child.write("ok")
  inner.mkdir()
  fp"{root}/sibling".write("ok")
  fp"{root}/link".symlink(to: b"inside\xff/child\xfe" as Path)
  fp"{root}/alias".symlink(to: b"inside\xff/inner" as Path)
  let relative = b"inside\xff" as Path
  let attached = b"--relative-to=inside\xff" as Path
  let abbreviated = b"--relative-t=inside\xff" as Path
  let absent = b"inside\xff/absent" as Path
  let cases: List[RawCase] = [
    {arguments: ["--relative-to", relative, child], expected: b"child\xfe\n"},
    {arguments: [attached, child], expected: b"child\xfe\n"},
    {arguments: [abbreviated, child], expected: b"child\xfe\n"},
    {arguments: [b"--relative-base=inside\xff" as Path, child, "sibling"], expected: bytes.concat([b"child\xfe\n", root.bytes(), b"/sibling\n"])},
    {arguments: [attached, absent], expected: b"absent\n"},
    {arguments: ["-m", attached, b"inside\xff/absent/child" as Path], expected: b"absent/child\n"},
    {arguments: [attached, "link"], expected: b"child\xfe\n"},
    {arguments: [attached, "alias/.."], expected: b".\n"},
    {arguments: ["-L", attached, "alias/.."], expected: b"..\n"},
    {arguments: ["-s", attached, "alias"], expected: b"../alias\n"},
    {arguments: ["-z", attached, child], expected: b"child\xfe\0"},
  ]
  for c in cases {
    let output = run_raw_applet(ctx, root, c.arguments)?
    assert output.status == 0, output.stderr.utf8() ?? ""
    assert output.stdout == c.expected
    assert output.stderr == b""
  }
  let missing = run_raw_applet(ctx, root, ["-e", attached, absent])?
  assert missing.status == 1
  assert missing.stdout == b""
  assert missing.stderr == b"realpath: 'inside'$'\\377''/absent': No such file or directory\n"
}

test test_realpath_relative_option_value_does_not_set_mode { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-mode-value")?
  fp"{root}/-L".mkdir()
  fp"{root}/-m".mkdir()
  fp"{root}/inside/inner".mkdir()
  fp"{root}/alias".symlink(to: p"inside/inner")
  let physical = run_applet(ctx, root, ["-P", "--relative-to", "-L", "alias/.."])?
  assert physical.status == 0
  assert physical.stdout == "../inside\n"
  assert physical.stderr == ""
  let missing = run_applet(ctx, root, ["-e", "--relative-b", "-m", "inside/absent"])?
  assert missing.status == 1
  assert missing.stdout == ""
  assert missing.stderr == "realpath: inside/absent: No such file or directory\n"
}

test test_realpath_last_abbreviated_mode_wins { |ctx|
  let root = test.temp_dir(ctx, name: "realpath-abbreviated-mode")?.resolve()?
  fp"{root}/inside/inner".mkdir()
  fp"{root}/alias".symlink(to: p"inside/inner")
  let missing = run_applet(ctx, root, ["--canonicalize-existing", "--canonicalize-miss", "not/here"])?
  assert missing.status == 0 and missing.stderr == ""
  assert missing.stdout == root.display() + "/not/here\n"

  let existing = run_applet(ctx, root, ["-m", "--canonicalize-exist", "not/here"])?
  assert existing.status == 1 and existing.stdout == ""
  assert existing.stderr == "realpath: not/here: No such file or directory\n"

  let logical = run_applet(ctx, root, ["-P", "--log", "alias/.."])?
  assert logical.status == 0 and logical.stderr == "" and logical.stdout == root.display() + "\n"
  let physical = run_applet(ctx, root, ["-L", "--phys", "alias/.."])?
  assert physical.status == 0 and physical.stderr == "" and physical.stdout == root.display() + "/inside\n"
}
