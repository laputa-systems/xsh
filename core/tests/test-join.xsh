type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Runs core/join.xsh by its real path inside `root`, capturing both streams.
proc join_run(ctx: TestContext, root: Path, args: List[Str], input = b"", locale = "C") [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/join.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: locale}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

# Like join_run, but operands may be Paths so that undecodable bytes reach the
# applet unchanged.
proc join_run_mixed(ctx: TestContext, root: Path, args: List[Union[Str, Path]]) [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/join.xsh"]
  let plan = process.command_argv(ctx.xsh_bin, argv.extend(args), root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, b"", out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

proc join_fixtures(root: Path) [fs, error] {
  fp"{root}/f1".write("1\n2\n3\n5\n8\n")
  fp"{root}/f2".write("1 a\n2 b\n3 c\n4 d\n5 e\n6 f\n7 g\n8 h\n9 i\n")
  fp"{root}/f3".write("a 2 f\nb 3 g\nc 4 h\nf 5 i\ng 6 j\nh 7 k\ni 99 l\n")
}

test test_join_pairs_on_the_first_field { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  join_fixtures(root)

  assert join_run(ctx, root, ["f1", "f2"])?.stdout == b"1 a\n2 b\n3 c\n5 e\n8 h\n"
  assert join_run(ctx, root, ["-1", "2", "f3", "f2"])?.stdout == b"2 a f b\n3 b g c\n4 c h d\n5 f i e\n6 g j f\n7 h k g\n"
  assert join_run(ctx, root, ["-j", "2", "f3", "f3"])?.stdout.utf8()?.starts_with("2 a f a f\n")
  fp"{root}/c1".write("A 1\nb 2\n")
  fp"{root}/c2".write("a x\nB y\n")
  assert join_run(ctx, root, ["-i", "c1", "c2"])?.stdout == b"A 1 x\nb 2 y\n", "-i compares without regard to case"
  assert join_run(ctx, root, ["c1", "c2"])?.stdout == b"", "and is exact without it"
}

test test_join_unpairable_lines { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  join_fixtures(root)

  assert join_run(ctx, root, ["-a", "2", "f1", "f2"])?.stdout == b"1 a\n2 b\n3 c\n4 d\n5 e\n6 f\n7 g\n8 h\n9 i\n"
  assert join_run(ctx, root, ["-v", "2", "f1", "f2"])?.stdout == b"4 d\n6 f\n7 g\n9 i\n", "-v prints only the unpairable lines"
  assert join_run(ctx, root, ["-a", "1", "-v", "2", "f1", "f2"])?.stdout == b"4 d\n6 f\n7 g\n9 i\n"
}

test test_join_output_format_and_empty_filler { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  join_fixtures(root)

  assert join_run(ctx, root, ["-o", "2.2 1.1", "f1", "f2"])?.stdout == b"a 1\nb 2\nc 3\ne 5\nh 8\n"
  assert join_run(ctx, root, ["-o", "2.2", "-o", "1.1", "f1", "f2"])?.stdout == b"a 1\nb 2\nc 3\ne 5\nh 8\n", "-o accumulates"
  assert join_run(ctx, root, ["-o", "0,2.2", "f1", "f2"])?.stdout == b"1 a\n2 b\n3 c\n5 e\n8 h\n"
  assert join_run(ctx, root, ["-a", "2", "-e", "x", "-o", "0,1.2,2.2", "f1", "f2"])?.stdout == b"1 x a\n2 x b\n3 x c\n4 x d\n5 x e\n6 x f\n7 x g\n8 x h\n9 x i\n"

  let auto = join_run(ctx, root, ["-o", "auto", "f2", "f1"])?
  assert auto.stdout == b"1 a\n2 b\n3 c\n5 e\n8 h\n", auto.stdout as Str
}

test test_join_field_separators { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  fp"{root}/s1".write("1;a\n2;b\n")
  fp"{root}/s2".write("2;x\n3;y\n")
  fp"{root}/gap".write("a,,b\n")
  fp"{root}/sp".write(" a  ,,,b\n")

  assert join_run(ctx, root, ["-t", ";", "s1", "s2"])?.stdout == b"2;b;x\n"
  assert join_run(ctx, root, ["-t", ",", "gap", "gap"])?.stdout == b"a,,b,,b\n"
  assert join_run(ctx, root, ["-t", ",", "-e", "EMPTY", "gap", "gap"])?.stdout == b"a,EMPTY,b,EMPTY,b\n"
  assert join_run(ctx, root, ["sp", "-"], b" a  ,c ")?.stdout == b"a ,,,b ,c\n", "blank runs separate fields"
  fp"{root}/raw".write(b"a \xff \t\n")
  assert join_run(ctx, root, ["raw", "raw"])?.stdout == b"a \xff \xff\n", "trailing blanks also vanish from undecodable input"
  fp"{root}/lines".write("1 a\n8 h\n")
  assert join_run(ctx, root, ["-t", "", "lines", "lines"])?.stdout == b"1 a\n8 h\n", "an empty separator joins on the whole line"

  let multi = join_run(ctx, root, ["-t", "ab", "s1", "s2"])?
  assert multi.status == 1
  assert multi.stderr == "join: multi-character tab 'ab'\n", multi.stderr
}

test test_join_order_checks { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  fp"{root}/f2".write("1 a\n2 b\n3 c\n4 d\n5 e\n6 f\n7 g\n8 h\n9 i\n")
  fp"{root}/f4".write("2 c 1 cd\n3 d 2 de\n5 e 3 ef\n7 f 4 fg\n11 g 5 gh\n")

  let warned = join_run(ctx, root, ["f2", "f4"])?
  assert warned.status == 1
  assert warned.stdout.utf8()?.find("7 g f 4 fg") != null
  assert warned.stderr == "join: f4:5: is not sorted: 11 g 5 gh\njoin: input is not in sorted order\n", warned.stderr

  let fatal = join_run(ctx, root, ["--check-order", "f2", "f4"])?
  assert fatal.status == 1
  assert fatal.stdout.utf8()?.find("7 g f 4 fg") == null
  assert fatal.stderr == "join: f4:5: is not sorted: 11 g 5 gh\n", fatal.stderr

  assert join_run(ctx, root, ["--nocheck-order", "f2", "f4"])?.stderr == ""
}

test test_join_headers_and_errors { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  fp"{root}/h1".write("id field\n1 a\n2 b\n")
  fp"{root}/h2".write("id count\n1 10\n2 25\n")

  assert join_run(ctx, root, ["--header", "h1", "h2"])?.stdout == b"id field count\n1 a 10\n2 b 25\n"

  let both = join_run(ctx, root, ["-", "-"])?
  assert both.stderr == "join: both files cannot be standard input\n", both.stderr

  let fields = join_run(ctx, root, ["-j", "3", "-1", "5", "h1", "h2"])?
  assert fields.stderr == "join: incompatible join fields 2, 4\n", fields.stderr

  let wide = join_run(ctx, root, ["-j", "1000000000000000000", "-1", "5", "h1", "h2"])?
  assert wide.stderr == "join: incompatible join fields 999999999999999999, 4\n", wide.stderr

  let huge = join_run(ctx, root, ["-j", "18446744073709551615", "-1", "5", "h1", "h2"])?
  assert huge.stderr == "join: incompatible join fields 9223372036854775806, 4\n", huge.stderr

  let zero = join_run(ctx, root, ["-j", "0", "h1", "h2"])?
  assert zero.stderr == "join: invalid field number: '0'\n", zero.stderr

  let format = join_run(ctx, root, ["-o", "", "h1", "h2"])?
  assert format.stderr == "join: invalid file number in field spec: ''\n", format.stderr

  let missing = join_run(ctx, root, ["nosuch", "h2"])?
  assert missing.stderr == "join: nosuch: No such file or directory\n", missing.stderr
}

test test_join_non_utf8_separator { |ctx|
  let root = test.temp_dir(ctx, name: "join-raw-sep")?
  fp"{root}/s1".write(b"a\xa7b\n")
  fp"{root}/s2".write(b"a\xa7c\n")
  let sep: List[Union[Str, Path]] = ["-t", b"\xa7" as Path, "s1", "s2"]

  let joined = join_run_mixed(ctx, root, sep)?
  assert joined.status == 0, joined.stderr
  assert joined.stdout == b"a\xa7b\xa7c\n"

  let two: List[Union[Str, Path]] = ["-t", b"\xa7\xa7" as Path, "s1", "s2"]
  let multi = join_run_mixed(ctx, root, two)?
  assert multi.status == 1
  assert multi.stderr == "join: multi-character tab '\\247\\247'\n", multi.stderr
}

test test_join_non_utf8_file_names { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "join-raw-names")?
  Path.parse_bytes(bytes.concat([root.bytes(), b"/one-\xff\xfe.txt"]))?.write(b"a 1\n")
  Path.parse_bytes(bytes.concat([root.bytes(), b"/two-\xff\xfe.txt"]))?.write(b"a 2\n")
  let names: List[Union[Str, Path]] = [b"one-\xff\xfe.txt" as Path, b"two-\xff\xfe.txt" as Path]

  let joined = join_run_mixed(ctx, root, names)?
  assert joined.status == 0, joined.stderr
  assert joined.stdout == b"a 1 2\n"

  let missing: List[Union[Str, Path]] = [b"nosuch-\xff" as Path, b"two-\xff\xfe.txt" as Path]
  let absent = join_run_mixed(ctx, root, missing)?
  assert absent.status == 1
  assert absent.stderr.starts_with("join: 'nosuch-"), absent.stderr
  assert absent.stderr.ends_with(": No such file or directory\n"), absent.stderr
  assert absent.stderr.find("gnu-raw-argument") == null, "the argument marker is not shown"
}

test test_join_check_order_follows_the_collation { |ctx|
  let root = test.temp_dir(ctx, name: "join-collation")?
  fp"{root}/f1".write("abc:d 2\nab:d  1\n")
  fp"{root}/f2".write("abc:d y\nab:d  x\n")
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let words: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/join.xsh", "--check-order", "f1", "f2"]

  let collated = process.run(process.command_argv(ctx.xsh_bin, words, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "en_US.UTF-8"}, b"", out, err))?
  assert collated.exit_code()? == 0
  assert out.read_bytes()? == b"abc:d 2 y\nab:d 1 x\n"

  let plain = process.run(process.command_argv(ctx.xsh_bin, words, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C"}, b"", out, err))?
  assert plain.exit_code()? == 1
  assert err.read_text()? == "join: f1:2: is not sorted: ab:d  1\n"
}

test test_join_multibyte_separator_follows_character_locale { |ctx|
  let root = test.temp_dir(ctx, name: "join-multibyte")?
  fp"{root}/s1".write("a§b\n")
  fp"{root}/s2".write("a§c\n")
  let args = ["-t", "§", "s1", "s2"]
  let single_byte = join_run(ctx, root, args)?
  assert single_byte.status == 1
  assert single_byte.stderr == "join: multi-character tab '\\302\\247'\n", single_byte.stderr
  let utf8 = join_run(ctx, root, args, locale: "C.utf8")?
  assert utf8.status == 0, utf8.stderr
  assert utf8.stdout == bytes.from_text("a§b§c\n")
}

test test_join_separated_fields_and_records_keep_undecodable_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "join")?
  fp"{root}/one".write(b"a,\xff1,\xfex\nb,,2\nc\xff\n")
  fp"{root}/two".write(b"a,\xfe\nb,\xff\nc\xff,y\n")
  assert join_run(ctx, root, ["-t,", "one", "two"])?.stdout == b"a,\xff1,\xfex,\xfe\nb,,2,\xff\nc\xff,y\n"
  assert join_run(ctx, root, ["-t,", "-a1", "-a2", "-o", "auto", "-e", "E", "one", "two"])?.stdout == b"a,\xff1,\xfex,\xfe\nb,E,2,\xff\nc\xff,E,E,y\n"
}

test test_join_repeated_empty_filler_compares_values_before_operands { |ctx|
  let root = test.temp_dir(ctx, name: "join-repeat-filler")?
  fp"{root}/one".write(b"a\n")
  fp"{root}/two".write(b"a sample\n")
  let opts = ["-o", "0,1.2,2.2"]

  for pair in [["-e", "PAD", "-ePAD"], ["-ePAD", "-e", "PAD"]] {
    let same = join_run(ctx, root, [@pair, @opts, "one", "two"])?
    assert same.status == 0 and same.stdout == b"a PAD sample\n" and same.stderr == "", same.stderr
  }

  let empty = join_run(ctx, root, ["-e", "", "-e", "", @opts, "one", "two"])?
  assert empty.status == 0 and empty.stdout == b"a  sample\n" and empty.stderr == "", empty.stderr

  for argv in [
    ["-ePAD", "-eOTHER", "one", "two"],
    ["-e", "", "-ePAD", "one", "two"],
    ["-ePAD", "-e", "", "one", "two"],
    ["-ePAD", "-eOTHER"],
    ["-ePAD", "-eOTHER", "--help"],
    ["-ePAD", "-eOTHER", "--version"],
    ["-ePAD", "-eOTHER", "missing", "two"],
  ] {
    let conflict = join_run(ctx, root, argv)?
    assert conflict.status == 1 and conflict.stdout == b""
    assert conflict.stderr == "join: conflicting empty-field replacement strings\n", conflict.stderr
  }

  let help = join_run(ctx, root, ["--help", "-ePAD", "-eOTHER"])?
  assert help.status == 0 and help.stdout.starts_with(b"Usage: join ") and help.stderr == "", help.stderr
}

test test_join_repeated_empty_filler_preserves_original_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "join-repeat-raw-filler")?
  fp"{root}/one".write(b"a\n")
  fp"{root}/two".write(b"a sample\n")

  let same: List[Union[Str, Path]] = ["-e", b"\xff" as Path, b"-e\xff" as Path, "-o0,1.2,2.2", "one", "two"]
  let filled = join_run_mixed(ctx, root, same)?
  assert filled.status == 0 and filled.stdout == b"a \xff sample\n" and filled.stderr == "", filled.stderr

  let different: List[Union[Str, Path]] = [b"-e\xff" as Path, "-e", b"\xfe" as Path, "one", "two"]
  let conflict = join_run_mixed(ctx, root, different)?
  assert conflict.status == 1 and conflict.stdout == b""
  assert conflict.stderr == "join: conflicting empty-field replacement strings\n", conflict.stderr
}

test test_join_repeated_separators_validate_each_occurrence { |ctx|
  let root = test.temp_dir(ctx, name: "join-repeat-separator")?
  fp"{root}/one".write(b"a:x\n")
  fp"{root}/two".write(b"a:y\n")

  for pair in [["-t:", "-t", ":"], ["-t", ":", "-t:"]] {
    let same = join_run(ctx, root, [@pair, "one", "two"])?
    assert same.status == 0 and same.stdout == b"a:x:y\n" and same.stderr == "", same.stderr
  }

  for argv in [
    ["-t:", "-t,", "one", "two"],
    ["-t", "", "-t:", "one", "two"],
    ["-t", "\\0", "-t:", "one", "two"],
    ["-t:", "-t,", "--help"],
    ["-t:", "-t,", "missing", "two"],
  ] {
    let conflict = join_run(ctx, root, argv)?
    assert conflict.status == 1 and conflict.stdout == b""
    assert conflict.stderr == "join: incompatible tabs\n", conflict.stderr
  }

  for pair in [["-tzz", "-t:"], ["-t:", "-tzz"]] {
    let invalid = join_run(ctx, root, [@pair, "one", "two"])?
    assert invalid.status == 1 and invalid.stdout == b""
    assert invalid.stderr == "join: multi-character tab 'zz'\n", invalid.stderr
  }

  let help = join_run(ctx, root, ["--help", "-t:", "-t,"])?
  assert help.status == 0 and help.stdout.starts_with(b"Usage: join ") and help.stderr == "", help.stderr
}

test test_join_repeated_whole_record_separators_preserve_line_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "join-repeat-whole-row")?
  fp"{root}/one".write(b"a\0a\nb\0")
  fp"{root}/two".write(b"a\0a\nb\0")

  for args in [["-t", "\n"], ["-t", "", "-t", "\n"], ["-t", "\n", "-t", ""]] {
    let formatted = join_run(ctx, root, ["-z", @args, "-o0,0", "one", "two"])?
    assert formatted.status == 0 and formatted.stderr == "", formatted.stderr
    assert formatted.stdout == b"a\na\0a\nb\na\nb\0", formatted.stdout.base64()
  }

  let empty = join_run(ctx, root, ["-z", "-t", "", "-t", "", "-o0,0", "one", "two"])?
  assert empty.status == 0 and empty.stderr == "", empty.stderr
  assert empty.stdout == b"a a\0a\nb a\nb\0", empty.stdout.base64()

  let nul = join_run(ctx, root, ["-z", "-t\\0", "-t", "\\0", "-o0,0", "one", "two"])?
  assert nul.status == 0 and nul.stderr == "", nul.stderr
  assert nul.stdout == b"a\0a\0a\nb\0a\nb\0", nul.stdout.base64()
}

test test_join_repeated_field_separators_compare_original_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "join-repeat-raw-separator")?
  fp"{root}/one".write(b"a\xffx\n")
  fp"{root}/two".write(b"a\xffy\n")
  let same: List[Union[Str, Path]] = ["-t", b"\xff" as Path, b"-t\xff" as Path, "one", "two"]
  let joined = join_run_mixed(ctx, root, same)?
  assert joined.status == 0 and joined.stdout == b"a\xffx\xffy\n" and joined.stderr == "", joined.stderr

  let different: List[Union[Str, Path]] = [b"-t\xff" as Path, "-t", b"\xfe" as Path, "one", "two"]
  let conflict = join_run_mixed(ctx, root, different)?
  assert conflict.status == 1 and conflict.stdout == b""
  assert conflict.stderr == "join: incompatible tabs\n", conflict.stderr

  fp"{root}/one".write("a§x\n")
  fp"{root}/two".write("a§y\n")
  let wide = join_run(ctx, root, ["-t§", "-t", "§", "one", "two"], locale: "C.utf8")?
  assert wide.status == 0 and wide.stdout == bytes.from_text("a§x§y\n") and wide.stderr == "", wide.stderr
}

test test_join_ignore_case_folds_only_ascii_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "join-ascii-case")?
  fp"{root}/left".write("A first\nß sharp\n")
  fp"{root}/right".write("a second\nSS capitals\nß exact\n")

  for locale in ["C", "C.utf8", "en_US.UTF-8"] {
    let joined = join_run(ctx, root, ["-i", "--check-order", "left", "right"], locale:)?
    assert joined.status == 0 and joined.stderr == "", joined.stderr
    assert joined.stdout == bytes.from_text("A first second\nß sharp exact\n")

    let all = join_run(ctx, root, ["-i", "-a2", "left", "right"], locale:)?
    assert all.status == 0 and all.stderr == "", all.stderr
    assert all.stdout == bytes.from_text("A first second\nSS capitals\nß sharp exact\n")
  }
}

test test_join_ignore_case_orders_raw_keys_like_sort_fold { |ctx|
  let root = test.temp_dir(ctx, name: "join-raw-case-order")?
  fp"{root}/left".write(b"z\xff left\n[\xff bracket-left\n")
  fp"{root}/right".write(b"Z\xff right\n[\xff bracket-right\n")

  for locale in ["C", "C.utf8", "en_US.UTF-8"] {
    let joined = join_run(ctx, root, ["--ignore-case", "--check-order", "left", "right"], locale:)?
    assert joined.status == 0 and joined.stderr == "", joined.stderr
    assert joined.stdout == b"z\xff left right\n[\xff bracket-left bracket-right\n"
  }
}

test test_join_ignore_case_ignores_locale_collation_for_order { |ctx|
  let root = test.temp_dir(ctx, name: "join-ascii-order")?
  fp"{root}/left".write("z letter-left\n[ bracket-left\n")
  fp"{root}/right".write("Z letter-right\n[ bracket-right\n")

  let joined = join_run(ctx, root, ["-i", "--check-order", "left", "right"], locale: "en_US.UTF-8")?
  assert joined.status == 0 and joined.stderr == "", joined.stderr
  assert joined.stdout == b"z letter-left letter-right\n[ bracket-left bracket-right\n"
}

test test_join_ignore_case_keeps_bytes_at_raw_chunk_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "join-case-chunks")?
  var lower = b"a"
  var upper = b"A"
  for _ in range(13) {
    lower = bytes.concat([lower, lower])
    upper = bytes.concat([upper, upper])
  }

  # At offset 8191 a valid two-byte character straddles the chunk boundary.
  # The next whole chunk is valid UTF-8; the final chunk has a malformed byte.
  let left_key = bytes.concat([lower[..8191], b"\xc3\xa4", lower, lower, b"\xff"])
  let right_key = bytes.concat([upper[..8191], b"\xc3\xa4", upper, upper, b"\xff"])
  fp"{root}/left".write(bytes.concat([left_key, b":one\n"]))
  fp"{root}/right".write(bytes.concat([right_key, b":two\n"]))
  let joined = join_run(ctx, root, ["-i", "-t:", "--check-order", "left", "right"])?
  assert joined.status == 0 and joined.stderr == "", joined.stderr
  assert joined.stdout == bytes.concat([left_key, b":one:two\n"])
}

test test_join_default_fields_follow_character_locale { |ctx|
  let root = test.temp_dir(ctx, name: "join-blank-locale")?
  let left = fp"{root}/left"
  let right = fp"{root}/right"
  for separator in ["\u{1680}", "\u{2003}", "\u{200a}", "\u{205f}", "\u{3000}"] {
    left.write(f"{separator}id{separator}left{separator}\n")
    right.write(f"id{separator}right\n")
    let utf8 = join_run(ctx, root, ["left", "right"], locale: "C.UTF-8")?
    assert utf8.status == 0 and utf8.stderr == "" and utf8.stdout == b"id left right\n"
    let byte_locale = join_run(ctx, root, ["left", "right"])?
    assert byte_locale.status == 0 and byte_locale.stderr == "" and byte_locale.stdout == b""
  }
  # These look like whitespace but are not GNU blank separators.
  for separator in ["\u{a0}", "\u{2007}", "\u{202f}", "\u{b}", "\u{c}"] {
    left.write(f"id{separator}left\n")
    right.write(f"id{separator}right\n")
    let nonblank = join_run(ctx, root, ["left", "right"], locale: "C.UTF-8")?
    assert nonblank.status == 0 and nonblank.stderr == "" and nonblank.stdout == b""
  }

  # One malformed byte must not disable valid multibyte blank recognition.
  left.write(b"id\xff\xe2\x80\x83left\0")
  right.write(b"id\xff\xe3\x80\x80right\0")
  let raw = join_run(ctx, root, ["-z", "left", "right"], locale: "C.UTF-8")?
  assert raw.status == 0 and raw.stderr == "" and raw.stdout == b"id\xff left right\0"

  # Explicit separators and whole-record mode retain their existing meaning.
  left.write("id:left\u{2003}word\n")
  right.write("id:right\n")
  let explicit = join_run(ctx, root, ["-t:", "left", "right"], locale: "C.UTF-8")?
  assert explicit.status == 0 and explicit.stderr == "" and explicit.stdout == bytes.from_text("id:left\u{2003}word:right\n")
  let whole = join_run(ctx, root, ["-t", "", "left", "right"], locale: "C.UTF-8")?
  assert whole.status == 0 and whole.stderr == "" and whole.stdout == b""
}
