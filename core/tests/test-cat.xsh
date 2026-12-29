type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Runs core/cat.xsh by its real path inside `root`, capturing both streams.
proc cat_run(ctx: TestContext, root: Path, args: List[Str], input = b"") [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/cat.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

test test_cat_file_and_stdin { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  fp"{root}/in.txt".write(b"file\n")

  assert cat_run(ctx, root, ["in.txt"])?.stdout == b"file\n"
  assert cat_run(ctx, root, [], b"stdin\n")?.stdout == b"stdin\n"
  assert cat_run(ctx, root, ["in.txt", "-", "in.txt"], b"mid\n")?.stdout == b"file\nmid\nfile\n"
}

test test_cat_preserves_non_utf8_bytes_across_chunks { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  let block = b"\0\xff\xfe\nabc\r\n"
  let big = bytes.concat([block for _ in range(20000)])
  fp"{root}/big.bin".write(big)

  assert cat_run(ctx, root, ["big.bin"])?.stdout == big
  assert cat_run(ctx, root, [], big)?.stdout == big
}

test test_cat_numbers_squeezes_and_continues_across_files { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  fp"{root}/a".write(b"a\n\n")
  fp"{root}/b".write(b"\n\nb")

  assert cat_run(ctx, root, ["-s", "a", "b"])?.stdout == b"a\n\nb"
  assert cat_run(ctx, root, ["-n", "a", "b"])?.stdout == b"     1\ta\n     2\t\n     3\t\n     4\t\n     5\tb"
  assert cat_run(ctx, root, ["-b", "a", "b"])?.stdout == b"     1\ta\n\n\n\n     2\tb"
  assert cat_run(ctx, root, ["-n", "-b", "-n", "a"])?.stdout == b"     1\ta\n\n", "-b overrides -n"
  assert cat_run(ctx, root, ["-sn", "-"], b"a\n\n\nb")?.stdout == b"     1\ta\n     2\t\n     3\tb"
}

test test_cat_show_modes_use_gnu_notation { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?

  assert cat_run(ctx, root, ["-A"], b"\t\0\n")?.stdout == b"^I^@$\n"
  assert cat_run(ctx, root, ["-e", "-e"], b"\t\0\n")?.stdout == b"\t^@$\n"
  assert cat_run(ctx, root, ["-t"], b"\t\x01\n")?.stdout == b"^I^A\n"
  assert cat_run(ctx, root, ["-v"], b"\x7f\x80\xff\x89\n")?.stdout == b"^?M-^@M-^?M-^I\n"
  assert cat_run(ctx, root, ["-T"], b"\ta\0")?.stdout == b"^Ia\0"
  assert cat_run(ctx, root, ["--show-a", "-"], b"\t\n")?.stdout == b"^I$\n"
}

test test_cat_keeps_carriage_returns_unless_shown { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?

  assert cat_run(ctx, root, ["-n"], b"Hello\r\nWorld")?.stdout == b"     1\tHello\r\n     2\tWorld"
  assert cat_run(ctx, root, ["-E"], b"a\nb\r\n\rc\n\r\n\r")?.stdout == b"a$\nb^M$\n\rc$\n^M$\n\r"
  assert cat_run(ctx, root, ["-v"], b"a\r\nb\r")?.stdout == b"a^M\nb^M"
}

test test_cat_stream_display_spans_preserve_cr_at_chunk_and_operand_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "cat-stream-spans")?
  let prefix = b"x".repeat(65535)?
  let tail = b"\n\r\r\n\t\xff\r"
  let first = bytes.concat([prefix, b"\r"])
  fp"{root}/a".write(first)
  fp"{root}/b".write(tail)
  fp"{root}/combined".write(bytes.concat([first, tail]))

  let ends = bytes.concat([prefix, b"^M$\n\r^M$\n\t\xff\r"])
  let all = bytes.concat([prefix, b"^M$\n^M^M$\n^IM-^?^M"])
  for paths in [["a", "b"], ["combined"]] {
    let shown_ends = cat_run(ctx, root, ["-E"].extend(paths))?
    assert shown_ends.status == 0 and shown_ends.stderr == ""
    assert shown_ends.stdout == ends
    let shown_all = cat_run(ctx, root, ["-A"].extend(paths))?
    assert shown_all.status == 0 and shown_all.stderr == ""
    assert shown_all.stdout == all
  }
}

test test_cat_reports_each_failure_and_exits_one { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  fp"{root}/dir".mkdir()
  fp"{root}/ok".write(b"ok\n")

  let result = cat_run(ctx, root, ["missing", "dir", "ok", "two words"])?
  assert result.status == 1
  assert result.stdout == b"ok\n"
  assert result.stderr == "cat: missing: No such file or directory\ncat: dir: Is a directory\ncat: 'two words': No such file or directory\n", result.stderr
}

test test_cat_reports_the_gnu_symlink_loop_error { |ctx|
  let root = test.temp_dir(ctx, name: "cat-loop")?
  fp"{root}/1".symlink(to: p"2")
  fp"{root}/2".symlink(to: p"3")
  fp"{root}/3".symlink(to: p"1")

  let result = cat_run(ctx, root, ["1"])?
  assert result.status == 1
  assert result.stderr == "cat: 1: Too many levels of symbolic links\n", result.stderr
}

test test_cat_refuses_to_copy_a_file_onto_itself { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  fp"{root}/loop".write(b"data\n")
  let script = fp"{ctx.core_dir}/cat.xsh"
  let err = fp"{root}/.err"

  cd (root) {
    let status = run.status sh -c "exec \"$0\" \"$1\" loop >> loop 2> .err" ${ctx.xsh_bin} $script
    assert ! status.exited_with(0)
  }

  assert fp"{root}/loop".read_text()? == "data\n"
  assert err.read_text()? == "cat: loop: input file is output file\n"
}

test test_cat_invalid_option_uses_getopt_wording { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  let short = cat_run(ctx, root, ["-q"])?
  assert short.status == 1
  assert short.stderr == "cat: invalid option -- 'q'\nTry 'cat --help' for more information.\n", short.stderr

  let long = cat_run(ctx, root, ["--no-such"])?
  assert long.stderr == "cat: unrecognized option '--no-such'\nTry 'cat --help' for more information.\n", long.stderr
}

test test_cat_help_and_version_go_to_stdout { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  let help = cat_run(ctx, root, ["--help"])?
  assert help.status == 0
  assert help.stderr == ""
  assert "Usage: cat [OPTION]... [FILE]..." in help.stdout as Str

  let version = cat_run(ctx, root, ["--version"])?
  assert version.stdout.starts_with(b"cat")
}

test test_cat_accepts_non_utf8_file_path_arguments { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "cat-raw-path")?
  let file = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  file.write(b"raw path data\n")
  let output = fp"{root}/out"
  let error = fp"{root}/err"
  let script = fp"{ctx.core_dir}/cat.xsh"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin.display(), script.display(), file]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", output, error)
  let status = process.run(plan)?

  assert status.exit_code()? == 0, error.read_text()?
  assert output.read_bytes()? == b"raw path data\n"
  assert error.read_text()? == ""
}

test test_cat_streams_show_all_from_an_unbounded_device { |ctx|
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }

  let root = test.temp_dir(ctx, name: "cat-device")?
  let script = fp"{ctx.core_dir}/cat.xsh"
  let head = p"/usr/bin/head"
  let output = fp"{root}/stdout"
  let error = fp"{root}/stderr"
  let command = "exec \"$1\" \"$2\" -A /dev/full | \"$3\" -c 2048 > \"$4\""
  let argv = ["/bin/sh", "-c", command, "cat-device", ctx.xsh_bin.display(), script.display(), head.display(), output.display()]
  let plan = process.command_argv(p"/bin/sh", argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, b"", p"/dev/null", error, timeout: 30s)
  let status = process.run(plan)?

  let data = output.read_bytes()?
  let code = status.shell_code()?
  let diagnostic = error.read_text()?
  assert data == bytes.concat([b"^@" for _ in range(1024)]), f"pipeline exited {code}: {diagnostic}"
  assert code == 0
  assert error.read_text()? == ""
}

test test_cat_closes_each_file_before_opening_the_next { |ctx|
  let root = test.temp_dir(ctx, name: "cat")?
  fp"{root}/alpha".write(b"alpha\n")

  # Five files under a descriptor limit of nine: an input left open per file
  # exhausts the descriptors, so each must be closed before the next opens.
  let argv = [
    "sh", "-c", "ulimit -n 9; exec \"$@\"", "sh",
    ctx.xsh_bin.display(), fp"{ctx.core_dir}/cat.xsh".display(),
    "alpha", "alpha", "alpha", "alpha", "alpha",
  ]
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let plan = process.command_argv("sh", argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, b"", out, err)

  assert process.run(plan)?.exit_code()? == 0, err.read_text()?
  assert out.read_bytes()? == b"alpha\nalpha\nalpha\nalpha\nalpha\n"
}
