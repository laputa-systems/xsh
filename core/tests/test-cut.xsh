test test_cut_fields { |ctx|
  let input = test.temp_file(ctx, name: "table.txt", contents: b"a,b,c\n1,2,3\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -d , -f 2 $input
  assert "b" in output
  assert "2" in output
}

test test_cut_reads_files_and_stdin_in_operand_order { |ctx|
  let first = test.temp_file(ctx, name: "first.txt", contents: b"a,b\n")?
  let middle = test.temp_file(ctx, name: "middle.txt", contents: b"c,d\n")?
  let last = test.temp_file(ctx, name: "last.txt", contents: b"e,f\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -d , -f 2 $first - $last < ${middle}
  assert output == """b
d
f
"""
}

test test_cut_complement_and_empty_selected_field { |ctx|
  let input = test.temp_file(ctx, name: "empty.csv", contents: b"a,,c\nplain\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -d , -f 2 -s $input
  assert output == "\n"
  let complement = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -b 2 --complement $input
  assert complement == "a,c\npain\n"
}

test test_cut_newline_delimiter_and_multibyte_tail { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\nb\nc\n")?
  let fields = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -d "\n" -f 2 $input
  assert fields == "b\n"
  let unicode = test.temp_file(ctx, name: "unicode", contents: b"\xc3\xbcZ\n")?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -b2- -n $unicode
  assert output == "üZ\n"
}

test test_cut_keeps_adjacent_range_boundaries { |ctx|
  let input = test.temp_file(ctx, name: "bytes", contents: b"abcd\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -b 1-2,3-4 --output-delimiter : $input
  assert output == "ab:cd\n"
}

test test_cut_no_partial_places_output_delimiters_at_selected_range_starts { |ctx|
  let crossing = test.temp_file(ctx, name: "crossing", contents: bytes.from_text("aée\n"))?
  let gap = test.temp_file(ctx, name: "gap", contents: bytes.from_text("a🙂X\n"))?
  let script = fp"{ctx.core_dir}/cut.xsh"
  for row in [
    {input: crossing, ranges: "1-2,3-4", expected: "aée\n"},
    {input: crossing, ranges: "1,2-4", expected: "a:ée\n"},
    {input: gap, ranges: "1-2,5-", expected: "aX\n"},
    {input: gap, ranges: "1-2,6-", expected: "a:X\n"},
  ] {
    let result = run.capture --text LC_ALL=C.UTF-8 ${ctx.xsh_bin} $script -- -n -b $row.ranges -O : $row.input
    assert result.status.exited_with(0) and result.stderr == "", result.stderr
    assert result.stdout == row.expected, row.ranges
  }
  let complement = run.capture --text LC_ALL=C.UTF-8 ${ctx.xsh_bin} $script -- -n -b 3-4 --complement -O : $gap
  assert complement.status.exited_with(0) and complement.stderr == "", complement.stderr
  assert complement.stdout == "aX\n"
}

test test_cut_whitespace_and_merged_fields { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"  one\ttwo   three  \n")?
  let trimmed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- --whitespace-delimited=trimmed -f 1,3 $input
  assert trimmed == "one\tthree\n"
  let merged = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F 1,3 -O : $input
  assert merged == ":two\n"
  let merged_trimmed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F 1,3 --whitespace-delimited=trimmed -O : $input
  assert merged_trimmed == "one:three\n"
}

test test_cut_unicode_field_delimiter { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"\xe4\xb8\xad\xf0\x9f\x97\xbfX\n")?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -d "🗿" -f 2 $input
  assert output == "X\n"
}

test test_cut_utf8_character_positions { |ctx|
  let input = test.temp_file(ctx, name: "unicode", contents: b"\xc3\xa9Z\n")?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -c2 $input
  assert output == "Z\n"
}

test test_cut_rejects_repeated_modes_and_keeps_fields_abbreviation { |ctx|
  let input = test.temp_file(ctx, name: "table", contents: b"a:b\n")?
  let abbreviated = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- --fie=2 -d: $input
  assert abbreviated == "b\n"
  let error = test.temp_path(ctx, name: "error")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -f1 -f2 $input 2> $error
  assert status.exited_with(1)
  assert "only one list may be specified" in error.read_text()?
}

test test_cut_range_lists_keep_empty_items_at_real_separators { |ctx|
  let input = test.temp_file(ctx, name: "cut-items", contents: b"abcd\n")?
  let delimited = test.temp_file(ctx, name: "cut-fields", contents: b"a:b:c:d\n")?
  let script = fp"{ctx.core_dir}/cut.xsh"
  for item in [
    {mode: "-b", message: "byte/character positions are numbered from 1"},
    {mode: "-c", message: "byte/character positions are numbered from 1"},
    {mode: "-f", message: "fields are numbered from 1"},
  ] {
    for spec in ["", ",1", "1,", "1,,3", "1, 3", "1  3", "1\t\t3"] {
      let result = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- $item.mode $spec $input
      assert result.status.exited_with(1) and result.stdout == "", spec
      assert result.stderr == f"cut: {item.message}\nTry 'cut --help' for more information.\n", result.stderr
    }
  }
  for spec in ["1,3", "1 3", "1\t3", "3,1-2,2"] {
    let expected = if spec == "3,1-2,2" { "abc\n" } else { "ac\n" }
    let bytes = run.text LC_ALL=C ${ctx.xsh_bin} $script -- -b $spec $input
    let characters = run.text LC_ALL=C ${ctx.xsh_bin} $script -- -c $spec $input
    let fields = run.text LC_ALL=C ${ctx.xsh_bin} $script -- -d: -f $spec $delimited
    assert bytes == expected and characters == expected, spec
    assert fields == (if spec == "3,1-2,2" { "a:b:c\n" } else { "a:c\n" }), spec
  }
}

test test_cut_range_errors_keep_the_original_suffix { |ctx|
  let input = test.temp_file(ctx, name: "cut-bad-range", contents: b"abcd\n")?
  let script = fp"{ctx.core_dir}/cut.xsh"
  for item in [
    {mode: "-b", spec: "1\n2,3", message: "invalid byte/character position '\\n2,3'"},
    {mode: "-c", spec: "1\r2,3", message: "invalid byte/character position '\\r2,3'"},
    {mode: "-f", spec: "1\u{b}2,3", message: "invalid field value '\\v2,3'"},
    {mode: "-b", spec: "1-2x,3", message: "invalid byte/character position 'x,3'"},
    {mode: "-f", spec: "1,2é3,4", message: "invalid field value '\\303\\2513,4'"},
  ] {
    let result = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- $item.mode $item.spec $input
    assert result.status.exited_with(1) and result.stdout == "", result.stderr
    assert result.stderr == f"cut: {item.message}\nTry 'cut --help' for more information.\n", result.stderr
  }
}

test test_cut_range_zero_start_and_decreasing_end_are_distinct_errors { |ctx|
  let input = test.temp_file(ctx, name: "table", contents: b"a:b\n")?
  let error = test.temp_path(ctx, name: "range-error")
  let decreasing = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -f 2-0 -d: $input 2> $error
  assert decreasing.exited_with(1)
  assert error.read_text()?.starts_with("cut: invalid decreasing range\n")
  let zero_start = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -f 0-2 -d: $input 2> $error
  assert zero_start.exited_with(1)
  assert error.read_text()?.starts_with("cut: fields are numbered from 1\n")
}

test test_cut_whitespace_delimiter_uses_unicode_blank_characters { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"one\xe3\x80\x80two three\n")?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -w -f2 $input
  assert output == "two\n"
}

test test_cut_preserves_gb18030_character_boundaries { |ctx|
  let input = test.temp_file(ctx, name: "gb", contents: b"\xb0\xa1w\xd6\xd0\n")?
  let output = run.text env LC_ALL=zh_CN.GB18030 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -c2 $input
  assert output == "w\n"
  let selected = test.temp_path(ctx, name: "selected")
  let status = run.status env LC_ALL=zh_CN.GB18030 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -b2 -n $input > $selected
  assert status.exited_with(0)
  assert selected.read_bytes()? == b"\xb0\xa1\n"
}

test test_cut_unicode_nobreak_spaces_are_not_blank_delimiters { |ctx|
  let input = test.temp_file(ctx, name: "spaces", contents: bytes.from_text("x\u{a0}y\nx\u{2007}y\nx\u{202f}y\n"))?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -s -w -f2 $input
  assert output == ""
}

test test_cut_accepts_non_utf8_path_and_delimiter_bytes { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "cut-raw-arguments")?
  let input = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  input.write(b"left\xadright\n")
  let output = test.temp_path(ctx, name: "output")
  let command = "delimiter=$(printf '\\255'); exec \"$1\" \"$2\" -- -d\"$delimiter\" -f2 \"$3\" > \"$4\""
  let status = run.status env LC_ALL=C sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" $input $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"right\n"
}

test test_cut_delimiters_follow_utf8_and_gb18030_encoding { |ctx|
  let utf8 = test.temp_file(ctx, name: "utf8", contents: b"1\xe2\x82\xac2\xac3\n")?
  let utf8_output = test.temp_path(ctx, name: "utf8-output")
  let utf8_command = "delimiter=$(printf '\\254'); exec \"$1\" \"$2\" -- -d \"$delimiter\" -f2 \"$3\" > \"$4\""
  let utf8_status = run.status env LC_ALL=C.UTF-8 sh -c $utf8_command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" $utf8 $utf8_output
  assert utf8_status.exited_with(0)
  assert utf8_output.read_bytes()? == b"3\n"

  let gb = test.temp_file(ctx, name: "gb-delimiter", contents: b"red\xb0\xa1green\xb0\xa1blue\n")?
  let gb_output = test.temp_path(ctx, name: "gb-output")
  let gb_command = "delimiter=$(printf '\\260\\241'); exec \"$1\" \"$2\" -- -d \"$delimiter\" -f3 \"$3\" > \"$4\""
  let gb_status = run.status env LC_ALL=zh_CN.gb18030 sh -c $gb_command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" $gb $gb_output
  assert gb_status.exited_with(0)
  assert gb_output.read_bytes()? == b"blue\n"
}

test test_cut_delimited_fields_keep_undecodable_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "cut-undecodable-fields")?
  let input = test.temp_file(ctx, name: "raw", contents: b",a\xff,,b\xfe,\n\xff\nx,,,y\n,\n\n")?
  let cut = fp"{ctx.core_dir}/cut.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for locale in ["C", "C.UTF-8"] {
    for case in [
      {args: ["-d,", "-f2"], expected: b"a\xff\n\xff\n\n\n\n"},
      {args: ["-d,", "-f1,3-"], expected: b",,b\xfe,\n\xff\nx,,y\n\n\n"},
      {args: ["-s", "-d,", "-f2"], expected: b"a\xff\n\n\n"},
      {args: ["-d,", "-F2,3"], expected: b"a\xff \n\xff\n \n\n\n"},
      {args: ["-d,", "-F1"], expected: b"\n\xff\nx\n\n\n"},
      {args: ["-z", "-d,", "-f2"], expected: b"a\xff\0"},
    ] {
      let result = process.run(process.command_argv(ctx.xsh_bin,
        [ctx.xsh_bin, "--", cut, @case.args, input], root, {LC_ALL: locale}, b"", stdout, stderr))?
      assert result.exit_code()? == 0, stderr.read_text()?
      assert stdout.read_bytes()? == case.expected, f"{locale} {case.args.join(" ")}"
    }
  }
}

test test_cut_merged_fields_keep_outer_empty_fields { |ctx|
  let input = test.temp_file(ctx, name: "outer-fields", contents: b"  word  \nword \n word\nplain\n   \n\nx y\n")?
  let selected = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F2 -s $input
  assert selected == b"word\n\nword\n\ny\n"
  let plain = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F2 $input
  assert plain == b"word\n\nword\nplain\n\n\ny\n"
  let trimmed = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F2 --whitespace-delimited=trimmed -s $input
  assert trimmed == b"y\n"

  let unicode = test.temp_file(ctx, name: "unicode-outer-fields", contents: bytes.from_text("\u{2003}one\u{2003}two\u{3000}three\u{2003}\n"))?
  let utf8 = run.bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F1,3 -O : $unicode
  assert utf8 == b":two\n"
}

test test_cut_merged_mode_preserves_explicit_empty_fields { |ctx|
  let input = test.temp_file(ctx, name: "explicit-fields", contents: b",,foo,,bar,,,baz,,\n")?
  let selected = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F2 -d, $input
  assert selected == b"\n"
  let all = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F1- -d, $input
  assert all == b"  foo  bar   baz  \n"
  let unicode = test.temp_file(ctx, name: "unicode-fields", contents: bytes.from_text("🗿a🗿🗿b🗿\nx🗿🗿y\n"))?
  let selected_utf8 = run.bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/cut.xsh" -- -F2,3 -d "🗿" $unicode
  assert selected_utf8 == b"a \n y\n"
}
