test test_nl_numbering_sections_and_negative_zero_padding { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\n\n\\:\\:\nb")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -v -12 -n rz -w 6 $input
  assert output == "-00012\ta\n       \n\n-00012\tb\n"
}

test test_nl_reuses_numbering_patterns_across_section_switches { |ctx|
  let sections = test.temp_file(ctx, name: "pattern-sections", contents: b"B1\nbody\n\\:\\:\\:\nH2\nB3\n\\:\nF4\nH5\n\\:\\:\nB6\n\xff\n")?
  let numbered = run.bytes env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- "-bp^B" "-hp^H" "-fp^F" -p -w1 -s: $sections
  assert numbered == b"1:B1\n  body\n\n2:H2\n  B3\n\n3:F4\n  H5\n\n4:B6\n  \xff\n"

  let malformed = test.temp_file(ctx, name: "malformed", contents: b"\xff\n\ntext\n")?
  # Malformed UTF-8 is still matched as empty text by a pattern,
  # while an ordinary numbering style uses the original raw record.
  let matched = run.bytes env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- "-bp^$" -w1 -s: $malformed
  assert matched == b"1:\xff\n2:\n  text\n"
  let ordinary = run.bytes env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- $malformed
  assert ordinary == b"     1\t\xff\n       \n     2\ttext\n"
}

test test_nl_groups_blank_lines { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\n\n\nb\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -b a -l 2 -w 1 -s : $input
  assert output == "1:a\n  \n2:\n3:b\n"
}

test test_nl_separates_unterminated_file_records { |ctx|
  let first = test.temp_file(ctx, name: "first", contents: b"a")?
  let second = test.temp_file(ctx, name: "second", contents: b"b")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -w 1 -s : $first $second
  assert output == "1:a\n2:b\n"
}

test test_nl_numeric_errors_match_gnu { |ctx|
  let error = test.temp_path(ctx, name: "error")
  let zero_width = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -w0 2> $error
  assert zero_width.exited_with(1)
  assert error.read_text()? == "nl: invalid line number field width: '0': Result not representable\n"

  let large_width = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -w2147483648 2> $error
  assert large_width.exited_with(1)
  assert error.read_text()? == "nl: invalid line number field width: '2147483648': Value too large for data type\n"

  let invalid_blanks = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -linvalid 2> $error
  assert invalid_blanks.exited_with(1)
  assert error.read_text()? == "nl: invalid line number of blank lines: 'invalid'\n"

  let invalid_increment = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -i9223372036854775808 2> $error
  assert invalid_increment.exited_with(1)
  assert error.read_text()? == "nl: invalid line number increment: '9223372036854775808': Value too large for data type\n"
}

test test_nl_numeric_options_require_decimal_syntax { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\nb\n")?
  let output = test.temp_path(ctx, name: "stdout")
  let error = test.temp_path(ctx, name: "stderr")
  let cases = [
    {option: "--line-increment=0x10", what: "line number increment", value: "0x10"},
    {option: "-v0b10", what: "starting line number", value: "0b10"},
    {option: "-l0o10", what: "line number of blank lines", value: "0o10"},
    {option: "--number-width=1_2", what: "line number field width", value: "1_2"},
    {option: "--line-increment=12 ", what: "line number increment", value: "12 "},
    {option: "--line-increment=12\n", what: "line number increment", value: "12\\n"},
  ]
  for row in cases {
    let status = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- ${row.option} $input > $output 2> $error
    assert status.exited_with(1)
    assert output.read_bytes()? == b""
    assert error.read_text()? == f"nl: invalid {row.what}: '{row.value}'\n"
  }
}

test test_nl_accepts_signed_zero_padded_decimal_options { |ctx|
  let input = test.temp_file(ctx, name: "lines", contents: b"a\nb\n")?
  let output = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -w4 -w02 --line-increment=+02 -i 0003 -v " \t-01" -s : $input
  assert output == "-1:a\n 2:b\n"
}

test test_nl_preserves_non_utf8_paths_and_number_separators { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "nl-raw-arguments")?
  let input = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  input.write("test")
  let output = test.temp_path(ctx, name: "numbered")
  let command = "separator=$(printf '\\377\\376'); exec \"$1\" \"$2\" -- --number-separator=\"$separator\" \"$3\" > \"$4\""
  let status = run.status env LC_ALL=C sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" $input $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"     1\xff\xfetest\n"
}

test test_nl_matches_raw_section_delimiters { |ctx|
  let pair_input = test.temp_file(ctx, name: "pair-sections", contents: b"a\n\xff\xfe\xff\xfe\xff\xfe\nb")?
  let pair_output = test.temp_path(ctx, name: "pair-numbered")
  let pair_command = "delimiter=$(printf '\\377\\376'); exec \"$1\" \"$2\" -- --section-delimiter=\"$delimiter\" \"$3\" > \"$4\""
  let pair_status = run.status env LC_ALL=C sh -c $pair_command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" $pair_input $pair_output
  assert pair_status.exited_with(0)
  assert pair_output.read_bytes()? == b"     1\ta\n\n       b\n"

  let byte_input = test.temp_file(ctx, name: "byte-sections", contents: b"a\n\xff:\xff:\xff:\nb")?
  let byte_output = test.temp_path(ctx, name: "byte-numbered")
  let byte_command = "delimiter=$(printf '\\377'); exec \"$1\" \"$2\" -- -d\"$delimiter\" \"$3\" > \"$4\""
  let byte_status = run.status env LC_ALL=C sh -c $byte_command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" $byte_input $byte_output
  assert byte_status.exited_with(0)
  assert byte_output.read_bytes()? == b"     1\ta\n\n       b\n"
}

test test_nl_treats_section_delimiters_as_bytes { |ctx|
  let input = test.temp_file(ctx, name: "sections", contents: bytes.from_text("a\nä:ä:ä:\nä\nb"))?
  let output = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- "-dä" $input
  assert output == "     1\ta\n     2\tä:ä:ä:\n\n       b\n"
}

test test_nl_names_invalid_numbering_sections { |ctx|
  let error = test.temp_path(ctx, name: "error")
  for section in ["header", "body", "footer"] {
    let option = f"--{section}-numbering=invalid"
    let status = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- $option 2> $error
    assert status.exited_with(1)
    assert error.read_text()? == f"nl: invalid {section} numbering style: 'invalid'\nTry 'nl --help' for more information.\n"
  }
}

test test_nl_reports_invalid_regular_expressions { |ctx|
  let error = test.temp_path(ctx, name: "error")
  for section in ["header", "body", "footer"] {
    let option = f"--{section}-numbering=p["
    let status = run.status env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- $option 2> $error
    assert status.exited_with(1)
    assert error.read_text()? == "nl: Invalid regular expression\n"
  }
}

test test_nl_utf8_locale_counts_characters_and_malformed_bytes_separately { |ctx|
  # In a UTF-8 locale "ä" is one character, so `-dä` means "ä:".
  let input = test.temp_file(ctx, name: "utf8-sections", contents: bytes.from_text("a\nä:ä:ä:\nä\nb"))?
  let output = run.text env LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- "-dä" $input
  assert output == "     1\ta\n\n       ä\n       b\n"

  # A lead byte followed by a byte that cannot continue it is two units, so no
  # colon is added and the pair itself is the delimiter.
  let paired = test.temp_file(ctx, name: "malformed-sections", contents: b"a\n\xc3\xff\xc3\xff\xc3\xff\nb")?
  let paired_output = test.temp_path(ctx, name: "malformed-numbered")
  let command = "delimiter=$(printf '\\303\\377'); exec \"$1\" \"$2\" -- -d\"$delimiter\" \"$3\" > \"$4\""
  let status = run.status env LC_ALL=C.UTF-8 sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" $paired $paired_output
  assert status.exited_with(0)
  assert paired_output.read_bytes()? == b"     1\ta\n\n       b\n"

  let colon = test.temp_file(ctx, name: "malformed-colon", contents: b"a\n\xc3\xff:\xc3\xff:\xc3\xff:\nb")?
  let colon_output = test.temp_path(ctx, name: "malformed-colon-numbered")
  let colon_status = run.status env LC_ALL=C.UTF-8 sh -c $command sh ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" $colon $colon_output
  assert colon_status.exited_with(0)
  assert colon_output.read_bytes()? == b"     1\ta\n     2\t\xc3\xff:\xc3\xff:\xc3\xff:\n     3\tb\n"
}

test test_nl_retains_blank_groups_across_sections { |ctx|
  let input = test.temp_file(ctx, name: "sections", contents: b"\n\\:\\:\\:\nignored\n\\:\\:\n\n")?
  let output = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -ba -l2 -w1 -s: $input
  assert output == "  \n\n  ignored\n\n1:\n"

  let other_styles = test.temp_file(ctx, name: "other-styles", contents: b"\n\\:\\:\\:\nheader\n\\:\nfooter\n\\:\\:\n\n")?
  let held = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -ba -ht "-fp^footer$" -l2 -w1 -s: -p $other_styles
  assert held == "  \n\n1:header\n\n2:footer\n\n3:\n"

  let all_styles = test.temp_file(ctx, name: "all-styles", contents: b"\n\\:\\:\\:\n\n\\:\\:\n\n\n")?
  let all = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -ba -ha -l2 -w1 -s: $all_styles
  assert all == "  \n\n1:\n\n  \n1:\n"

  let reset = test.temp_file(ctx, name: "reset", contents: b"\n\\:\\:\\:\nnumbered\n\\:\\:\n\n\n")?
  let reset_output = run.text env LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/nl.xsh" -- -ba -ha -l2 -w1 -s: $reset
  assert reset_output == "  \n\n1:numbered\n\n  \n1:\n"
}
