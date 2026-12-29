test test_paste_parallel_serial_and_delimiters { |ctx|
  let left = test.temp_file(ctx, name: "left.txt", contents: b"a\nb\n")?
  let right = test.temp_file(ctx, name: "right.txt", contents: b"1\n2\n3\n")?
  let parallel = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- $left $right
  let serial = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -s -d: $left $right

  assert parallel == f"""a	1
b	2
	3
"""

  assert serial == """a:b
1:2:3
"""
}

test test_paste_reads_stdin_and_rejects_flags { |ctx|
  let script = fp"{ctx.core_dir}/paste.xsh"

  let command = f"""printf 'a
b
' | {ctx.xsh_bin} {script} -- -s"""

  let output = run.text sh -c $command

  assert output == f"""a	b
"""

  let err = test.temp_path(ctx, name: "paste.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- --definitely-invalid 2> $err
  assert ! status.exited_with(0)
  assert "unrecognized option" in err.read_text()?
}

test test_paste_cycles_delimiters_and_serial_does_not_add_final_delimiter { |ctx|
  let first = test.temp_file(ctx, name: "first", contents: b"a\nb\nc")?
  let second = test.temp_file(ctx, name: "second", contents: b"1\n2\n")?
  let parallel = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -d ,: $first $second $first
  assert parallel == "a,1:a\nb,2:b\nc,:c\n"
  let serial = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -s -d ,: $first
  assert serial == "a,b:c\n"
}

test test_paste_unicode_and_control_delimiters { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\nb\nc\n")?
  let unicode = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -s -d "💐" $input
  assert unicode == "a💐b💐c\n"
  let control = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -s -d "\\r\\n" $input
  assert control == "a\rb\nc\n"
}

test test_paste_delimiter_character_width_follows_locale_precedence { |ctx|
  let root = test.temp_dir(ctx, name: "paste-delimiter-locale")?
  fp"{root}/lines".write(b"1\n2\n3\n")
  fp"{root}/a".write(b"a\0")
  fp"{root}/b".write(b"b\0")
  fp"{root}/c".write(b"c\0")
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/paste.xsh", "--"]
  let serial: List[Union[Str, Path]] = ["-sd", "é¢", "lines"]
  let parallel: List[Union[Str, Path]] = ["-zd", "\\é\\0¢", "a", "b", "c"]
  for row in [
    {all: "C", ctype: "C.UTF-8", lang: "C.UTF-8", single_byte: true},
    {all: "", ctype: "POSIX", lang: "C.UTF-8", single_byte: true},
    {all: "", ctype: "", lang: "C", single_byte: true},
    {all: "", ctype: "", lang: "", single_byte: true},
    {all: "en_US", ctype: "C.UTF-8", lang: "C.UTF-8", single_byte: true},
    {all: "", ctype: "fr_FR", lang: "C.UTF-8", single_byte: true},
    {all: "", ctype: "", lang: "de_DE", single_byte: true},
    {all: "en_US.utf8", ctype: "en_US", lang: "en_US", single_byte: false},
    {all: "C.UTF-8", ctype: "C", lang: "C", single_byte: false},
    {all: "", ctype: "", lang: "C.UTF-8", single_byte: false},
  ] {
    let environment = {LC_ALL: row.all, LC_CTYPE: row.ctype, LANG: row.lang}
    let serial_status = process.run(process.command_argv(ctx.xsh_bin, prefix.extend(serial), root, environment, b"", out, err))?
    assert serial_status.exited_with(0), err.read_text()?
    assert err.read_bytes()? == b""
    assert out.read_bytes()? == (if row.single_byte { b"1\xc32\xa93\n" } else { b"1\xc3\xa92\xc2\xa23\n" })

    let parallel_status = process.run(process.command_argv(ctx.xsh_bin, prefix.extend(parallel), root, environment, b"", out, err))?
    assert parallel_status.exited_with(0), err.read_text()?
    assert err.read_bytes()? == b""
    assert out.read_bytes()? == (if row.single_byte { b"a\xc3b\xa9c\0" } else { b"a\xc3\xa9bc\0" })
  }
}

test test_paste_streams_a_record_before_its_terminator { |ctx|
  # Leave room for the debug interpreter's preparation stack while bounding a regressed read.
  let command = "ulimit -v 524288; timeout 10 \"$1\" \"$2\" -- /dev/zero | /usr/bin/head -c1"
  let output = test.temp_path(ctx, name: "output")
  let status = run.status sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" > $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"\0"
}

test test_paste_accepts_non_utf8_paths_and_delimiters { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "paste-raw-arguments")?
  let left = bytes.concat([root.bytes(), b"/left\xff"]) as Path
  let right = bytes.concat([root.bytes(), b"/right\xfe"]) as Path
  left.write("1\n")
  right.write("a\n")
  let output = test.temp_path(ctx, name: "output")
  let command = "delimiter=$(printf '\\255'); exec \"$1\" \"$2\" -- --delimiters=\"$delimiter\" \"$3\" \"$4\" > \"$5\""
  let status = run.status env LC_ALL=C sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" $left $right $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"1\xada\n"
}

type PasteOptionCase = {arguments: List[Union[Str, Path]], expected: Bytes}

test test_paste_keeps_raw_delimiters_in_option_prefixes { |ctx|
  let root = test.temp_dir(ctx, name: "paste-raw-delimiter-prefix")?
  fp"{root}/left".write(b"a\nz\n")
  fp"{root}/right".write(b"b\nz\n")
  fp"{root}/left-zero".write(b"a\0z\0")
  fp"{root}/right-zero".write(b"b\0z\0")
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/paste.xsh", "--"]
  let raw = b"\xff" as Path
  let full = b"--delimiters=\xff" as Path
  let abbreviated = b"--delim=\xff" as Path
  let bundled = b"-sd\xff" as Path
  let cases: List[PasteOptionCase] = [
    {arguments: ["--delimiters", raw, "left", "right"], expected: b"a\xffb\nz\xffz\n"},
    {arguments: [full, "left", "right"], expected: b"a\xffb\nz\xffz\n"},
    {arguments: [abbreviated, "left", "right"], expected: b"a\xffb\nz\xffz\n"},
    {arguments: [bundled, "left", "right"], expected: b"a\xffz\nb\xffz\n"},
    {arguments: ["-z", abbreviated, "left-zero", "right-zero"], expected: b"a\xffb\0z\xffz\0"},
  ]
  for row in cases {
    let plan = process.command_argv(ctx.xsh_bin, prefix.extend(row.arguments), root, {LC_ALL: "C"}, b"", out, err)
    let status = process.run(plan)?
    assert status.exited_with(0), err.read_text()?
    assert err.read_bytes()? == b""
    assert out.read_bytes()? == row.expected
  }
}

test test_paste_non_utf8_delimiter_in_a_gb18030_locale { |ctx|
  let root = test.temp_dir(ctx, name: "paste-non-utf8-delimiter")?
  let left = fp"{root}/f1"
  let right = fp"{root}/f2"
  left.write("1\n2\n")
  right.write("a\nb\n")
  let output = test.temp_path(ctx, name: "output")
  let command = "delimiter=$(printf '\\242\\343'); exec \"$1\" \"$2\" -- -d \"$delimiter\" \"$3\" \"$4\" > \"$5\""
  let status = run.status env LC_ALL=zh_CN.gb18030 sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" $left $right $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"1\xa2\xe3a\n2\xa2\xe3b\n"
}

test test_paste_trailing_backslash_diagnostic_matches_gnu { |ctx|
  let err = test.temp_path(ctx, name: "paste.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- -d "\\" 2> $err
  assert ! status.exited_with(0)
  let expected = bytes.concat([bytes.from_text("paste: delimiter list ends with an unescaped backslash: "), b"\\\n"])
  assert err.read_bytes()? == expected
}

test test_paste_parallel_read_error_preserves_columns_and_rows { |ctx|
  let root = test.temp_dir(ctx, name: "paste-read-error")?
  let directory = fp"{root}/directory"
  directory.mkdir()
  let left = fp"{root}/left"
  let right = fp"{root}/right"
  let script = fp"{ctx.core_dir}/paste.xsh"
  left.write(b"a\nb\n")
  right.write(b"1\n2\n3\n")
  let diagnostic = bytes.from_text(f"paste: {directory}: Is a directory\n")
  for item in [
    {paths: [directory, left, right], expected: b",a:1\n,b:2\n,:3\n"},
    {paths: [left, directory, right], expected: b"a,:1\nb,:2\n,:3\n"},
    {paths: [left, right, directory], expected: b"a,1:\nb,2:\n,3:\n"},
  ] {
    let paths = item.paths
    let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} $script -- -d ",:" @paths
    assert output.status.exited_with(1)
    assert output.stdout == item.expected
    assert output.stderr == diagnostic
  }

  left.write(b"a\0b\0")
  right.write(b"1\0")
  let nul = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} $script -- -z -d ",:" $left $directory $right
  assert nul.status.exited_with(1)
  assert nul.stdout == b"a,:1\0b,:\0"
  assert nul.stderr == diagnostic
}

test test_paste_open_failure_still_aborts_before_output { |ctx|
  let root = test.temp_dir(ctx, name: "paste-open-error")?
  let left = fp"{root}/left"
  let missing = fp"{root}/missing"
  left.write(b"a\nb\n")
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/paste.xsh" -- $left $missing $left
  assert output.status.exited_with(1)
  assert output.stdout == b""
  assert output.stderr == bytes.from_text(f"paste: {missing}: No such file or directory\n")
}
