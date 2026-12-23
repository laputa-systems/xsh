type Ran = {status: Int, stdout: Bytes, stderr: Str}
type RawRun = {status: Int, stdout: Bytes, stderr: Bytes}

# Runs core/tsort.xsh by its real path inside `root`, capturing both streams.
proc tsort_run_bytes(ctx: TestContext, root: Path, args: List[Str], input = b"") [fs, process, error] -> Result[RawRun] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/tsort.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_bytes()?})
}

proc tsort_run(ctx: TestContext, root: Path, args: List[Str], input = b"") [fs, process, error] -> Result[Ran] {
  let raw = tsort_run_bytes(ctx, root, args, input)?
  Ok({status: raw.status, stdout: raw.stdout, stderr: raw.stderr as Str})
}

test test_tsort_help_version_and_invalid_short_flags { |ctx|
  let root = test.temp_dir(ctx, name: "tsort-options")?
  let help = tsort_run(ctx, root, ["--help"])?
  let version = tsort_run(ctx, root, ["--version"])?

  assert help.status == 0
  assert help.stdout.utf8()?.starts_with("Usage: tsort")
  assert version.status == 0

  for flag in ["h", "V"] {
    let result = tsort_run(ctx, root, ["-" + flag])?
    assert result.status == 1
    assert result.stdout == b""
    assert result.stderr == f"tsort: invalid option -- '{flag}'\nTry 'tsort --help' for more information.\n"
  }
}

test test_tsort_orders_by_dependency_then_name { |ctx|
  let root = test.temp_dir(ctx, name: "tsort")?

  assert tsort_run(ctx, root, [], b"a b b c c d d e e f f g\n")?.stdout == b"a\nb\nc\nd\ne\nf\ng\n"
  assert tsort_run(ctx, root, [], b"b a\nd c\nz h x h r h\n")?.stdout == b"b\nd\nr\nx\nz\na\nc\nh\n", "ready nodes come out in name order"
  assert tsort_run(ctx, root, [], b"a b c c d e\ng g\nf g e f\nh h\n")?.stdout == b"a\nc\nd\nh\nb\ne\nf\ng\n"
  assert tsort_run(ctx, root, [], b"a b b c c d d e e f f g\nc x x y y z\n")?.stdout == b"a\nb\nc\nx\nd\ny\ne\nz\nf\ng\n"
  assert tsort_run(ctx, root, [], b"first first\nfirst second second second")?.stdout == b"first\nsecond\n", "self edges add no dependency"
  assert tsort_run(ctx, root, [], b"d d\nc c\na a\nb b")?.stdout == b"a\nb\nc\nd\n"
  assert tsort_run(ctx, root, [], b"")?.stdout == b""
}

test test_tsort_reports_and_breaks_loops { |ctx|
  let root = test.temp_dir(ctx, name: "tsort")?

  let one = tsort_run(ctx, root, [], b"a b b c c d c b")?
  assert one.status == 1
  assert one.stdout == b"a\nb\nc\nd\n"
  assert one.stderr == "tsort: -: input contains a loop:\ntsort: b\ntsort: c\n", one.stderr

  let two = tsort_run(ctx, root, [], b"a b b c c b b d d b")?
  assert two.stdout == b"a\nb\nd\nc\n"
  assert two.stderr == "tsort: -: input contains a loop:\ntsort: b\ntsort: c\ntsort: -: input contains a loop:\ntsort: b\ntsort: d\n", two.stderr

  let warn = tsort_run(ctx, root, ["-w"], b"a a\na b\na c\nc a\nb a")?
  assert warn.status == 1
  assert warn.stdout == b"a\nc\nb\n"
  assert warn.stderr == "tsort: -: input contains a loop:\ntsort: a\ntsort: b\ntsort: -: input contains a loop:\ntsort: a\ntsort: c\n", warn.stderr

  fp"{root}/f".write("t b\nt s\ns t\n")
  let named = tsort_run(ctx, root, ["f"])?
  assert named.stdout == b"s\nt\nb\n"
  assert named.stderr == "tsort: f: input contains a loop:\ntsort: s\ntsort: t\n", named.stderr
}

test test_tsort_cycle_diagnostics_keep_original_label_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "tsort-raw-cycle")?
  let unrelated = tsort_run_bytes(ctx, root, [], b"a b\nb a\n\xff \xff\n")?
  assert unrelated.status == 1
  assert unrelated.stdout == b"\xff\na\nb\n"
  assert unrelated.stderr == b"tsort: -: input contains a loop:\ntsort: a\ntsort: b\n"

  let raw_cycle = tsort_run_bytes(ctx, root, [], b"a \xff\n\xff a\n")?
  assert raw_cycle.status == 1
  assert raw_cycle.stdout == b"a\n\xff\n"
  assert raw_cycle.stderr == b"tsort: -: input contains a loop:\ntsort: a\ntsort: \xff\n"

  let utf8 = tsort_run_bytes(ctx, root, [], b"e \xc3\xa9\n\xc3\xa9 e\n")?
  assert utf8.status == 1
  assert utf8.stdout == b"e\n\xc3\xa9\n"
  assert utf8.stderr == b"tsort: -: input contains a loop:\ntsort: e\ntsort: \xc3\xa9\n"
}

test test_tsort_accepts_non_utf8_file_path_operands { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "tsort-raw-path")?
  let file = bytes.concat([root.bytes(), b"/file\xff\xfe"]) as Path
  file.write(b"a b\nb c\n")
  let output = fp"{root}/out"
  let error = fp"{root}/err"
  let script = fp"{ctx.core_dir}/tsort.xsh"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin.display(), script.display(), file]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", output, error)
  let status = process.run(plan)?

  assert status.exit_code()? == 0, error.read_text()?
  assert output.read_bytes()? == b"a\nb\nc\n"
  assert error.read_text()? == ""

  let missing = bytes.concat([root.bytes(), b"/missing\xff"]) as Path
  let missing_argv: List[Union[Str, Path]] = [ctx.xsh_bin.display(), script.display(), missing]
  let missing_plan = process.command_argv(ctx.xsh_bin, missing_argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", output, error)
  let missing_status = process.run(missing_plan)?

  assert missing_status.exit_code()? == 1
  assert output.read_bytes()? == b""
  assert error.read_text()?.starts_with("tsort: "), error.read_text()?
}

test test_tsort_binary_tokens_and_errors { |ctx|
  let root = test.temp_dir(ctx, name: "tsort")?

  let binary = tsort_run(ctx, root, [], b"hrllo\nawuyues\napple\niphone\niphone\na\n\xff\n\xff\n")?
  assert binary.stdout == b"apple\nhrllo\n\xff\niphone\nawuyues\na\n", "tokens that are not UTF-8 survive and sort bytewise"

  let odd = tsort_run(ctx, root, [], b"a\n")?
  assert odd.status == 1
  assert odd.stderr == "tsort: -: input contains an odd number of tokens\n", odd.stderr

  let extra = tsort_run(ctx, root, ["f", "g"])?
  assert extra.stderr == "tsort: extra operand 'g'\nTry 'tsort --help' for more information.\n", extra.stderr

  let missing = tsort_run(ctx, root, ["nosuchfile.txt"])?
  assert missing.stderr == "tsort: nosuchfile.txt: No such file or directory\n", missing.stderr

  fp"{root}/dir".mkdir()
  let directory = tsort_run(ctx, root, ["dir"])?
  assert directory.stderr == "tsort: dir: read error: Is a directory\n", directory.stderr
}
