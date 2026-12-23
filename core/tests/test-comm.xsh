type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Runs core/comm.xsh by its real path inside `root`, capturing both streams.
proc comm_run(ctx: TestContext, root: Path, args: List[Union[Str, Path]], input = b"", vars: Record = {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}) [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/comm.xsh", "--"]
  let plan = process.command_argv(ctx.xsh_bin, argv.extend(args), root, vars, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

test test_comm_three_columns_and_suppression { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/a".write("a\nz\n")
  fp"{root}/b".write("b\nz\n")

  assert comm_run(ctx, root, ["a", "b"])?.stdout == b"a\n\tb\n\t\tz\n"
  assert comm_run(ctx, root, ["a", "b", "-1"])?.stdout == b"b\n\tz\n"
  assert comm_run(ctx, root, ["a", "b", "-2"])?.stdout == b"a\n\tz\n"
  assert comm_run(ctx, root, ["a", "b", "-3"])?.stdout == b"a\n\tb\n"
  assert comm_run(ctx, root, ["-12", "a", "b"])?.stdout == b"z\n"
  assert comm_run(ctx, root, ["-123123", "a", "b"])?.stdout == b"", "options bundle and repeat"
}

test test_comm_output_delimiter_total_and_zero { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/a".write("a\nz\n")
  fp"{root}/b".write("b\nz\n")
  fp"{root}/an".write(b"a\0z\0")
  fp"{root}/bn".write(b"b\0z\0")

  assert comm_run(ctx, root, ["--output-delimiter=word", "a", "b"])?.stdout == b"a\nwordb\nwordwordz\n"
  assert comm_run(ctx, root, ["--output-delimiter", "-1", "a", "b"])?.stdout == b"a\n-1b\n-1-1z\n", "the delimiter may start with a hyphen"
  assert comm_run(ctx, root, ["--output-delimiter=", "a", "b"])?.stdout == b"a\n\0b\n\0\0z\n", "an empty delimiter is NUL"
  assert comm_run(ctx, root, ["--total", "a", "b"])?.stdout == b"a\n\tb\n\t\tz\n1\t1\t1\ttotal\n"
  assert comm_run(ctx, root, ["--total", "-123", "a", "b"])?.stdout == b"1\t1\t1\ttotal\n"
  assert comm_run(ctx, root, ["-z", "--total", "an", "bn"])?.stdout == b"a\0\tb\0\t\tz\01\t1\t1\ttotal\0"

  let clash = comm_run(ctx, root, ["--output-delimiter=x", "--output-delimiter=y", "a", "b"])?
  assert clash.status == 1
  assert clash.stderr == "comm: multiple output delimiters specified\n", clash.stderr
  assert comm_run(ctx, root, ["--output-delimiter=x", "--output-delimiter=x", "a", "b"])?.status == 0
}

test test_comm_preserves_raw_output_delimiters { |ctx|
  let root = test.temp_dir(ctx, name: "comm-raw-delimiter")?
  fp"{root}/a".write(b"a\nz\n")
  fp"{root}/b".write(b"b\nz\n")
  fp"{root}/an".write(b"a\0z\0")
  fp"{root}/bn".write(b"b\0z\0")
  let raw = b"\xff" as Path
  let other = b"\xfe" as Path
  let attached = b"--output-delimiter=\xff" as Path
  let abbreviated = b"--output-d=\xff" as Path

  let separate = comm_run(ctx, root, ["--output-delimiter", raw, "a", "b"])?
  assert separate.status == 0 and separate.stderr == "", separate.stderr
  assert separate.stdout == b"a\n\xffb\n\xff\xffz\n"

  let repeated = comm_run(ctx, root, [attached, "--output-delimiter", raw, "a", "b"])?
  assert repeated.status == 0 and repeated.stderr == "", repeated.stderr
  assert repeated.stdout == separate.stdout

  let total = comm_run(ctx, root, ["-z", "-1", "--total", abbreviated, "an", "bn"])?
  assert total.status == 0 and total.stderr == "", total.stderr
  assert total.stdout == b"b\0\xffz\01\xff1\xff1\xfftotal\0"

  let clash = comm_run(ctx, root, [attached, "--output-delimiter", other, "a", "b"])?
  assert clash.status == 1 and clash.stdout == b""
  assert clash.stderr == "comm: multiple output delimiters specified\n", clash.stderr
}

test test_comm_preserves_raw_operand_names { |ctx|
  let root = test.temp_dir(ctx, name: "comm-raw-operands")?
  let left = bytes.concat([root.bytes(), b"/left\xff"]) as Path
  let right = bytes.concat([root.bytes(), b"/--right\xfe"]) as Path
  if let Err(failure) = left.write(b"a\nz\n") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  right.write(b"b\nz\n")

  let raw_left = b"left\xff" as Path
  let raw_right = b"--right\xfe" as Path
  let merged = comm_run(ctx, root, ["--", raw_left, raw_right])?
  assert merged.status == 0 and merged.stderr == "", merged.stderr
  assert merged.stdout == b"a\n\tb\n\t\tz\n"

  let absent = b"file\xff" as Path
  let unreadable = comm_run(ctx, root, [absent, raw_left])?
  assert unreadable.status == 1 and unreadable.stdout == b""
  assert unreadable.stderr == "comm: 'file'$'\\377': No such file or directory\n", unreadable.stderr
  let one = comm_run(ctx, root, [absent])?
  assert one.status == 1 and one.stdout == b""
  assert one.stderr == "comm: missing operand after 'file\\377'\nTry 'comm --help' for more information.\n", one.stderr
  let extra = comm_run(ctx, root, ["a", "b", absent])?
  assert extra.status == 1 and extra.stdout == b""
  assert extra.stderr == "comm: extra operand 'file\\377'\nTry 'comm --help' for more information.\n", extra.stderr
}

test test_comm_order_checks { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/bad1".write("e\nd\nb\na\n")
  fp"{root}/bad2".write("e\nc\nb\na\n")
  fp"{root}/a".write("a\n")
  fp"{root}/c1".write("1\n3")
  fp"{root}/c2".write("3\n2")

  let checked = comm_run(ctx, root, ["--check-order", "bad1", "bad2"])?
  assert checked.status == 1
  assert checked.stdout == b"\t\te\n"
  assert checked.stderr == "comm: file 1 is not in sorted order\n", checked.stderr

  let unchecked = comm_run(ctx, root, ["--nocheck-order", "bad1", "bad2"])?
  assert unchecked.status == 0
  assert unchecked.stdout == b"\t\te\n\tc\n\tb\n\ta\nd\nb\na\n"
  assert unchecked.stderr == ""

  let default = comm_run(ctx, root, ["a", "bad1"])?
  assert default.status == 1
  assert default.stdout == b"a\n\te\n\td\n\tb\n\ta\n"
  assert default.stderr == "comm: file 2 is not in sorted order\ncomm: input is not in sorted order\n", default.stderr

  let sorted = comm_run(ctx, root, ["c1", "c2"])?
  assert sorted.stdout == b"1\n\t\t3\n\t2\n"
  assert sorted.stderr == "comm: file 2 is not in sorted order\ncomm: input is not in sorted order\n", sorted.stderr

  let same = comm_run(ctx, root, ["bad1", "bad1"])?
  assert same.status == 0, "a fully pairable sequence does not activate default disorder checking"
  assert same.stdout == b"\t\te\n\t\td\n\t\tb\n\t\ta\n"
  assert same.stderr == ""
}

test test_comm_checks_advanced_records_before_the_next_merge { |ctx|
  let root = test.temp_dir(ctx, name: "comm-order")?
  fp"{root}/one".write("e\nd\nb\na\n")
  fp"{root}/two".write("e\nc\nb\na\n")

  let checked = comm_run(ctx, root, ["--check-order", "one", "two"])?
  assert checked.stderr == "comm: file 1 is not in sorted order\n", checked.stderr

  fp"{root}/one".write("m\nh\nn\no\nc\np\n")
  fp"{root}/two".write("m\nh\nn\no\np\n")
  let default = comm_run(ctx, root, ["one", "two"])?
  assert default.status == 0
  assert default.stdout == b"\t\tm\n\t\th\n\t\tn\n\t\to\nc\n\t\tp\n"
  assert default.stderr == "", default.stderr
}

test test_comm_operand_and_file_errors { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/dir".mkdir()

  let none = comm_run(ctx, root, [])?
  assert none.status == 1
  assert none.stderr == "comm: missing operand\nTry 'comm --help' for more information.\n", none.stderr

  let one = comm_run(ctx, root, ["a"])?
  assert one.stderr == "comm: missing operand after 'a'\nTry 'comm --help' for more information.\n", one.stderr

  let extra = comm_run(ctx, root, ["a", "b", "c"])?
  assert extra.stderr == "comm: extra operand 'c'\nTry 'comm --help' for more information.\n", extra.stderr

  let missing = comm_run(ctx, root, ["nosuch1", "nosuch2"])?
  assert missing.status == 1
  assert missing.stderr == "comm: nosuch1: No such file or directory\n", missing.stderr

  let directory = comm_run(ctx, root, ["dir", "dir"])?
  assert directory.status == 1
  assert directory.stderr == "comm: dir: Is a directory\n", directory.stderr

  let left_read_error = comm_run(ctx, root, ["dir", "nosuch1"])?
  assert left_read_error.status == 1 and left_read_error.stdout == b""
  assert left_read_error.stderr == "comm: dir: Is a directory\n"
  let left_open_error = comm_run(ctx, root, ["nosuch1", "dir"])?
  assert left_open_error.status == 1 and left_open_error.stdout == b""
  assert left_open_error.stderr == "comm: nosuch1: No such file or directory\n"
}

test test_comm_reads_standard_input_and_help { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/b".write("b\nz\n")

  assert comm_run(ctx, root, ["-", "b"], b"a\nz\n")?.stdout == b"a\n\tb\n\t\tz\n"

  let help = comm_run(ctx, root, ["--help"])?
  assert help.status == 0
  assert help.stdout.utf8()?.starts_with("Usage: comm [OPTION]... FILE1 FILE2")
}

# The producer keeps stdin open until comm exits. The unsorted second
# record is sufficient, so neither side should need to wait for EOF.
proc check_open_disorder(ctx: TestContext, zero: Bool) [fs, process, error] {
  let root = test.temp_dir(ctx, name: "comm-open-disorder")?
  let ack = fp"{root}/ack"
  fs.mkfifo(ack, mode: 384)
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  fp"{root}/a".write(if zero { b"a\0c\0" } else { b"a\nc\n" })
  let handshake = r"""set -eu
(
  if [ "$2" = nul ]; then printf 'b\0a\0'; else printf 'b\na\n'; fi
  IFS= read -r done
) < "$1" | (
  exec 4> "$1"
  shift 2
  status=0
  "$@" || status=$?
  printf 'done\n' >&4
  exit "$status"
)
"""
  let mode = if zero { p"nul" } else { p"lines" }
  let flags = if zero { [p"-z"] } else { [] }
  let plan = process.command_argv(
    "sh",
    [
      p"sh", p"-c", handshake as Path, p"sh", ack, mode,
      ctx.xsh_bin, fp"{ctx.core_dir}/comm.xsh", p"--", @flags, p"--check-order", p"a", p"-",
    ],
    cwd: root, stdout: out, stderr: err, timeout: 5s,
  )
  assert process.run(plan)?.exited_with(1), err.read_text()?
  assert out.read_bytes()? == (if zero { b"a\0\tb\0" } else { b"a\n\tb\n" })
  assert err.read_text()? == "comm: file 2 is not in sorted order\n"
  Ok()
}

test test_comm_detects_disorder_before_stdin_eof { |ctx|
  check_open_disorder(ctx, false)
}

test test_comm_detects_nul_disorder_before_stdin_eof { |ctx|
  check_open_disorder(ctx, true)
}

test test_comm_merges_long_records_and_an_unterminated_tail { |ctx|
  let root = test.temp_dir(ctx, name: "comm-long-record")?
  var row = b"x"
  for _ in range(15) { row = bytes.concat([row, row]) }
  fp"{root}/a".write(bytes.concat([b"a\0", row, b"\0", b"z\xff"]))
  let input = bytes.concat([b"b\0", row, b"\0", b"z\xff\0"])
  let result = comm_run(ctx, root, ["-z", "--check-order", "--total", "a", "-"], input)?
  assert result.status == 0 and result.stderr == "", result.stderr
  assert result.stdout == bytes.concat([b"a\0\tb\0\t\t", row, b"\0\t\tz\xff\0", b"1\t1\t2\ttotal\0"])
}

test test_comm_rechecks_the_final_pair_across_chunks { |ctx|
  let root = test.temp_dir(ctx, name: "comm-chunk-order")?
  var prefix = b"b"
  for _ in range(15) { prefix = bytes.concat([prefix, prefix]) }
  let first = bytes.concat([prefix[..32767], b"\n"])
  fp"{root}/a".write(bytes.concat([first, b"a\n"]))
  fp"{root}/b".write(bytes.concat([first, b"z\n"]))

  let default = comm_run(ctx, root, ["a", "b"])?
  assert default.status == 1
  assert default.stdout == bytes.concat([b"\t\t", first, b"a\n\tz\n"])
  assert default.stderr == "comm: file 1 is not in sorted order\ncomm: input is not in sorted order\n"

  let checked = comm_run(ctx, root, ["--check-order", "a", "b"])?
  assert checked.status == 1
  assert checked.stdout == bytes.concat([b"\t\t", first])
  assert checked.stderr == "comm: file 1 is not in sorted order\n"
}

test test_comm_rechecks_final_pair_after_an_unpairable_record { |ctx|
  let root = test.temp_dir(ctx, name: "comm-final-order")?
  fp"{root}/one".write("b\na\n")
  fp"{root}/two".write("b\nz\n")
  let result = comm_run(ctx, root, ["one", "two"])?
  assert result.status == 1
  assert result.stdout == b"\t\tb\na\n\tz\n"
  assert result.stderr == "comm: file 1 is not in sorted order\ncomm: input is not in sorted order\n", result.stderr

  let checked = comm_run(ctx, root, ["--check-order", "one", "two"])?
  assert checked.status == 1
  assert checked.stdout == b"\t\tb\n"
  assert checked.stderr == "comm: file 1 is not in sorted order\n", checked.stderr
}

test test_comm_zero_records_keep_undecodable_bytes_and_an_unterminated_tail { |ctx|
  let root = test.temp_dir(ctx, name: "comm")?
  fp"{root}/a".write(b"\0a\xff\0b\xfe")
  fp"{root}/b".write(b"a\xff\0c\0")
  assert comm_run(ctx, root, ["-z", "a", "b"])?.stdout == b"\0\t\ta\xff\0b\xfe\0\tc\0"
}

test test_comm_lc_collate_changes_neither_merge_nor_order_checks { |ctx|
  let root = test.temp_dir(ctx, name: "comm-collate")?
  fp"{root}/upper-first".write("B\na\n")
  fp"{root}/a".write("a\n")
  fp"{root}/lower-first".write("a\nB\n")
  let vars = {XSH_EXECUTION_PHRASE: "", LC_ALL: "", LC_COLLATE: "en_US.UTF-8"}
  # Bytewise, "B" sorts before "a", so the merge pairs the two "a" lines.
  let merged = comm_run(ctx, root, ["-12", "upper-first", "a"], vars:)?
  assert merged.status == 0, merged.stderr
  assert merged.stdout == b"a\n"
  let sorted = comm_run(ctx, root, ["--check-order", "-3", "upper-first", "a"], vars:)?
  assert sorted.status == 0, sorted.stderr
  assert sorted.stdout == b"B\n"
  let unsorted = comm_run(ctx, root, ["--check-order", "lower-first", "a"], vars:)?
  assert unsorted.status == 1
  assert unsorted.stderr == "comm: file 1 is not in sorted order\n", unsorted.stderr
}

test test_comm_help_says_comparisons_are_bytewise { |ctx|
  let root = test.temp_dir(ctx, name: "comm-help")?
  let help = comm_run(ctx, root, ["--help"])?
  assert help.status == 0
  let text = help.stdout as Str
  assert "Comparisons use native byte values in every locale; LC_COLLATE does not\nchange the merge order or the sorted-order checks.\n" in text, text
  assert "honor the rules specified by" not in text
}
