type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Runs core/head.xsh by its real path inside `root`, capturing both streams.
proc head_run(ctx: TestContext, root: Path, args: List[Str], input = b"") [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/head.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

test test_head_lines_bytes_and_obsolete_counts { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let twenty = bytes.concat([bytes.from_text(f"{n}\n") for n in range(1, 21)])
  fp"{root}/n20".write(twenty)

  assert head_run(ctx, root, ["n20"])?.stdout == bytes.concat([bytes.from_text(f"{n}\n") for n in range(1, 11)])
  assert head_run(ctx, root, ["-n2", "n20"])?.stdout == b"1\n2\n"
  assert head_run(ctx, root, ["--lines=1", "n20"])?.stdout == b"1\n"
  assert head_run(ctx, root, ["-3"], twenty)?.stdout == b"1\n2\n3\n"
  assert head_run(ctx, root, ["-c", "5", "n20"])?.stdout == b"1\n2\n3"
  assert head_run(ctx, root, ["-1c"], b"abc")?.stdout == b"a"
  assert head_run(ctx, root, ["-n", "3", "-c", "2", "n20"])?.stdout == b"1\n", "the last of -n and -c wins"
  assert head_run(ctx, root, ["-n", "0", "n20"])?.stdout == b""
}

test test_head_obsolete_option_letters_are_read_in_order { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = bytes.concat([b"a\n" for _ in range(1000)])
  fp"{root}/f".write(b"a\n")

  assert head_run(ctx, root, ["-2b"], input)?.stdout == input[..1024], "b selects bytes with a 512 multiplier"
  assert head_run(ctx, root, ["-1k"], input)?.stdout == input[..1024]
  assert head_run(ctx, root, ["-1kc"], input)?.stdout == b"a", "c after a multiplier drops it"
  assert head_run(ctx, root, ["-2l"], input)?.stdout == b"a\na\n"
  assert head_run(ctx, root, ["-2bl"], input)?.stdout == input, "l after b keeps the multiplier on a line count"
  assert head_run(ctx, root, ["-1qv", "f"])?.stdout == b"==> f <==\na\n", "the last of q and v wins"

  let bad = head_run(ctx, root, ["-1K"], input)?
  assert bad.status == 1
  assert bad.stdout == b""
  assert bad.stderr == "head: invalid trailing option -- K\nTry 'head --help' for more information.\n", bad.stderr
}

test test_head_reads_standard_input_across_chunks { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = bytes.concat([b"x\n" for _ in range(40000)])
  let expected = bytes.concat([b"x\n" for _ in range(32769)])

  assert head_run(ctx, root, ["-n", "32769"], input)?.stdout == expected
}

test test_head_elides_the_tail_with_a_leading_minus { |ctx|
  let root = test.temp_dir(ctx, name: "head")?

  assert head_run(ctx, root, ["-n", "-1"], b"x\ny")?.stdout == b"x\n"
  assert head_run(ctx, root, ["-n", "-1"], b"x\ny\n")?.stdout == b"x\n"
  assert head_run(ctx, root, ["-c", "-3"], b"abcdefgh")?.stdout == b"abcde"
  assert head_run(ctx, root, ["-c", "-20"], b"abc")?.stdout == b""
  assert head_run(ctx, root, ["--lines=-0"], b"a\nb")?.stdout == b"a\nb"
  assert head_run(ctx, root, ["--bytes=-0"], b"qwerty")?.stdout == b"qwerty"
  assert head_run(ctx, root, ["-n", "-116265256266241262252526"], b"a\n")?.stdout == b""
}

test test_head_counts_accept_gnu_suffixes_and_reject_others { |ctx|
  let root = test.temp_dir(ctx, name: "head")?

  assert head_run(ctx, root, ["-n", "2048m"], b"a\n")?.stdout == b"a\n"
  assert head_run(ctx, root, ["-c", "1b"], bytes.concat([b"x" for _ in range(600)]))?.stdout.len() == 512
  assert head_run(ctx, root, ["-c", "1kB"], bytes.concat([b"x" for _ in range(1100)]))?.stdout.len() == 1000
  assert head_run(ctx, root, ["-c", "+5"], b"abcdefgh")?.stdout == b"abcde"

  for suffix in ["g", "t", "R2", "1fb"] {
    let result = head_run(ctx, root, ["-c", f"2{suffix}"], b"x")?
    assert result.status == 1, suffix
    assert result.stderr == f"head: invalid number of bytes: '2{suffix}'\n", result.stderr
  }

  let lines = head_run(ctx, root, ["-n", "00x"])?
  assert lines.stderr == "head: invalid number of lines: '00x'\n", lines.stderr
}

test test_head_rejects_an_explicit_empty_count { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = b"one\ntwo\n"

  for args in [["-n", ""], ["--lines="], ["-c2", "--lines="]] {
    let result = head_run(ctx, root, args, input)?
    assert result.status == 1
    assert result.stdout == b""
    assert result.stderr == "head: invalid number of lines: ''\n", result.stderr
  }
  for args in [["-c", ""], ["--bytes="], ["-n1", "--bytes="]] {
    let result = head_run(ctx, root, args, input)?
    assert result.status == 1
    assert result.stdout == b""
    assert result.stderr == "head: invalid number of bytes: ''\n", result.stderr
  }
}

test test_head_zero_terminated_lines { |ctx|
  let root = test.temp_dir(ctx, name: "head")?

  assert head_run(ctx, root, ["-z", "-n", "1"], b"x\0y")?.stdout == b"x\0"
  assert head_run(ctx, root, ["-z", "-n", "2"], b"x\0y")?.stdout == b"x\0y"
  assert head_run(ctx, root, ["-z", "-n", "-1"], b"x\0y\0z\0")?.stdout == b"x\0y\0"
  assert head_run(ctx, root, ["-5zv"], b"1\0002\0003\0004\0005\0006")?.stdout == b"==> 'standard input' <==\n1\0002\0003\0004\0005\0"
}

test test_head_keeps_non_utf8_bytes_and_crlf { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = b"\xfc\x80\xaf\r\nb\xff\r\nc"

  assert head_run(ctx, root, ["-n", "2"], input)?.stdout == b"\xfc\x80\xaf\r\nb\xff\r\n"
  assert head_run(ctx, root, ["-c", "6"], input)?.stdout == b"\xfc\x80\xaf\r\nb"
  assert head_run(ctx, root, ["-n", "-1"], input)?.stdout == b"\xfc\x80\xaf\r\nb\xff\r\n"
}

test test_head_headers_quote_names_and_follow_the_open_result { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  fp"{root}/plain".write(b"p\n")
  fp"{root}/two words".write(b"w\n")
  fp"{root}/dir".mkdir()

  assert head_run(ctx, root, ["-n1", "plain", "two words"])?.stdout == b"==> plain <==\np\n\n==> 'two words' <==\nw\n"
  assert head_run(ctx, root, ["-q", "plain", "plain"])?.stdout == b"p\np\n"
  assert head_run(ctx, root, ["-v", "plain"])?.stdout == b"==> plain <==\np\n"
  assert head_run(ctx, root, ["-v", "-q", "plain", "plain"])?.stdout == b"p\np\n", "the last of -q and -v wins"
  assert head_run(ctx, root, ["plain", "-", "plain"], b"s\n")?.stdout == b"==> plain <==\np\n\n==> 'standard input' <==\ns\n\n==> plain <==\np\n"

  let result = head_run(ctx, root, ["-c", "5", "dir", "plain", "missing"])?
  assert result.status == 1
  assert result.stdout == b"==> dir <==\n\n==> plain <==\np\n"
  assert result.stderr == "head: error reading 'dir': Is a directory\nhead: cannot open 'missing' for reading: No such file or directory\n", result.stderr
}

# An endless device is read as far as the count asks, past the 64 MiB that bounds
# applets which hold their whole input.
test test_head_byte_count_from_an_endless_device { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let result = head_run(ctx, root, ["-c", "67108865", "/dev/zero"])?

  assert result.status == 0, result.stderr
  assert result.stdout.len() == 67108865
}

test test_head_zero_count_reads_nothing { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  fp"{root}/dir".mkdir()

  assert head_run(ctx, root, ["-c", "0", "dir"])?.status == 0
  assert head_run(ctx, root, ["-n", "0", "dir"])?.stdout == b""
  assert head_run(ctx, root, ["-c", "0", "dir", "dir"])?.stdout == b"==> dir <==\n\n==> dir <==\n"
}

test test_head_getopt_diagnostics_and_help { |ctx|
  let root = test.temp_dir(ctx, name: "head")?

  let bad = head_run(ctx, root, ["--definitely-invalid"])?
  assert bad.status == 1
  assert bad.stderr == "head: unrecognized option '--definitely-invalid'\nTry 'head --help' for more information.\n", bad.stderr

  let late = head_run(ctx, root, ["-n", "1", "-5"])?
  assert late.stderr == "head: invalid option -- '5'\nTry 'head --help' for more information.\n", late.stderr

  assert head_run(ctx, root, ["---presume-input-pipe", "-n1"], b"a\nb\n")?.stdout == b"a\n"
  assert "Usage: head [OPTION]... [FILE]..." in head_run(ctx, root, ["--help"])?.stdout as Str
  assert head_run(ctx, root, ["--version"])?.stdout.starts_with(b"head")
}

test test_head_accepts_non_utf8_file_path_arguments { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "head-raw-path")?
  let file = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  file.write(b"one\ntwo\nthree\n")
  let output = fp"{root}/out"
  let error = fp"{root}/err"
  let script = fp"{ctx.core_dir}/head.xsh"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin.display(), script.display(), file]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", output, error)
  let status = process.run(plan)?

  assert status.exit_code()? == 0, error.read_text()?
  assert output.read_bytes()? == b"one\ntwo\nthree\n"
  assert error.read_text()? == ""
}

test test_head_reports_a_failed_standard_output_write { |ctx|
  if ! p"/dev/full".exists() {
    test.skip("/dev/full is not available")
  }

  let root = test.temp_dir(ctx, name: "head")?
  let stderr = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/head.xsh".display(), "-n1"]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, b"x\ny\n", p"/dev/full", stderr)
  let status = process.run(plan)?

  assert status.exit_code()? == 1
  assert stderr.read_text()? == "head: write error: No space left on device\n", stderr.read_text()?
}

test test_head_leaves_unread_standard_input_for_the_next_reader { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = fp"{root}/input"
  input.write(b"abc\ndef\n")
  let script = fp"{ctx.core_dir}/head.xsh"
  let args: List[Union[Str, Path]] = ["sh", "-c", "exec 3<\"$3\"; \"$1\" \"$2\" -c 2 <&3; cat <&3", "sh", ctx.xsh_bin, script, input]

  let output = run.text @args
  assert output == "abc\ndef\n"
}

test test_head_leaves_the_lines_after_its_own_in_a_file_and_in_a_pipe { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = fp"{root}/input"
  let lines = [f"line {n}\n" for n in range(3000)].join("")
  input.write(lines)
  let script = fp"{ctx.core_dir}/head.xsh"
  for {feed, count} in [{feed: "", count: 1}, {feed: "", count: 2500}, {feed: "cat |", count: 1}, {feed: "cat |", count: 100}] {
    let argv = ["sh", "-c", f"{feed} {{ \"$1\" \"$2\" -n {count} && cat; }}", "sh", f"{ctx.xsh_bin}", f"{script}"]
    let output = run.text @argv < $input
    assert output == lines, f"{feed} {count}"
  }
}

test test_head_elided_standard_input_is_rewound_to_the_unprinted_tail { |ctx|
  let root = test.temp_dir(ctx, name: "head")?
  let input = fp"{root}/input"
  input.write(b"x\ny\nz\n")
  let script = fp"{ctx.core_dir}/head.xsh"
  let args: List[Union[Str, Path]] = ["sh", "-c", "exec 3<\"$3\"; \"$1\" \"$2\" -n -1 <&3; cat <&3", "sh", ctx.xsh_bin, script, input]

  let output = run.text @args
  assert output == "x\ny\nz\n"
}

test test_head_reads_a_regular_file_shorter_than_its_stat_size { |ctx|
  let attribute = p"/sys/kernel/profiling"
  if ! attribute.exists() {
    test.skip("/sys/kernel/profiling is not available")
  }

  let root = test.temp_dir(ctx, name: "head")?
  let content = attribute.read_bytes()?
  assert head_run(ctx, root, ["-c", "-1", "/sys/kernel/profiling"])?.stdout == content[..content.len() - 1]
  assert head_run(ctx, root, ["-c", "100", "/sys/kernel/profiling"])?.stdout == content
}

test test_head_reports_an_immediate_standard_output_write_failure { |ctx|
  if ! p"/dev/full".exists() {
    test.skip("/dev/full is not available")
  }

  let root = test.temp_dir(ctx, name: "head-write")?
  let stderr = fp"{root}/.err"
  let input = bytes.concat([b"x" for _ in range(4096)])
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/head.xsh".display(), "-c4096"]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, input, p"/dev/full", stderr)
  let status = process.run(plan)?

  assert status.exit_code()? == 1
  assert stderr.read_text()? == "head: error writing 'standard output': No space left on device\n", stderr.read_text()?
}

test test_head_count_parsing_accepts_leading_ascii_whitespace { |ctx|
  let root = test.temp_dir(ctx, name: "head-count-whitespace")?
  fp"{root}/file".write(b"a\nb\nc")
  for count in [" 1", "\t1", "\n1", "\r1", "\u{b}1", " +1", "+1"] {
    let result = head_run(ctx, root, ["-n", count, "file"])?
    assert result.status == 0 and result.stderr == "", result.stderr
    assert result.stdout == b"a\n"
    let bytes = head_run(ctx, root, ["-c", count, "file"])?
    assert bytes.status == 0 and bytes.stderr == "" and bytes.stdout == b"a"
  }
  let elide = head_run(ctx, root, ["-n", "- +1", "file"])?
  assert elide.status == 0 and elide.stderr == "" and elide.stdout == b"a\nb\n"
  let suffix = head_run(ctx, root, ["-c", " 1K", "file"])?
  assert suffix.status == 0 and suffix.stderr == "" and suffix.stdout == b"a\nb\nc"

  for row in [
    {count: "1\n2", message: "1\\n2"},
    {count: "1\n", message: "1\\n"},
    {count: "+ 1", message: "+ 1"},
    {count: " + 1", message: " + 1"},
    {count: "+K", message: "+K"},
    {count: " K", message: " K"},
    {count: " -1", message: " -1"},
    {count: "1 ", message: "1 "},
  ] {
    let result = head_run(ctx, root, ["-n", row.count, "file"])?
    assert result.status == 1 and result.stdout == b""
    assert result.stderr == f"head: invalid number of lines: '{row.message}'\n", result.stderr
  }
}
