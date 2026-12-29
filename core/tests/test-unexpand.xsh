test test_unexpand_initial_and_all { |ctx|
  let input = test.temp_file(ctx, name: "spaces", contents: b"        a       b\n")?
  let initial = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- $input
  assert initial == "\ta       b\n"
  let all = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert all == "\ta\tb\n"
}

test test_unexpand_backspace_ends_initial_blanks_until_newline { |ctx|
  let input = test.temp_file(ctx, name: "leading-backspace", contents: b"\x08        a\n        b\n")?
  let script = fp"{ctx.core_dir}/unexpand.xsh"
  let default = run.bytes LC_ALL=C ${ctx.xsh_bin} $script -- $input
  assert default == b"\x08        a\n\tb\n"

  let narrow = test.temp_file(ctx, name: "backspace-mixed-tabs", contents: b"   \x08  \x08\t\t\n  a\n")?
  let first = run.bytes LC_ALL=C ${ctx.xsh_bin} $script -- --first-only -t1 $narrow
  assert first == b"\t\t\t\x08  \x08\t\t\n\t\ta\n"
}

test test_unexpand_backspace_keeps_all_mode_column_accounting { |ctx|
  let input = test.temp_file(ctx, name: "backspace-column", contents: b"    \x08 x\n    \x08  x\n")?
  let script = fp"{ctx.core_dir}/unexpand.xsh"
  let all = run.bytes LC_ALL=C ${ctx.xsh_bin} $script -- -a -t4 $input
  assert all == b"\t\x08 x\n\t\x08\t x\n"
}

test test_unexpand_finite_stops_and_single_spaces { |ctx|
  let input = test.temp_file(ctx, name: "spaces", contents: b"      a b c\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -t 2,4 $input
  assert output == "\t\t  a b c\n"
}

test test_unexpand_final_finite_stop_preserves_one_nonleading_blank { |ctx|
  let data = b"abc d\nabc  d\nab  d\nab   d\na  b\n    d\n     d\nabc  \nabc\t d\n    \x08  d\n"
  let input = test.temp_file(ctx, name: "final-stop", contents: data)?
  let script = fp"{ctx.core_dir}/unexpand.xsh"
  let finite = b"abc d\nabc  d\nab\td\nab\t d\na\t b\n\t\td\n\t\t d\nabc  \nabc\t d\n\t\t\x08  d\n"
  let extended = b"abc d\nabc\t d\nab\td\nab\t d\na\t b\n\t\td\n\t\t d\nabc\t \nabc\t d\n\t\t\x08\t d\n"
  for fixture in [
    {args: ["-t2,4"], expected: finite},
    {args: ["-t2", "-t4"], expected: finite},
    {args: ["-t4"], expected: b"abc d\nabc\t d\nab\td\nab\t d\na  b\n\td\n\t d\nabc\t \nabc\t d\n\t\x08\t d\n"},
    {args: ["-t2,4,+3"], expected: extended},
    {args: ["-t2,4,/4"], expected: extended},
  ] {
    let args = fixture.args
    let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} $script -- @args $input
    assert output.status.exited_with(0)
    assert output.stderr == b""
    assert output.stdout == fixture.expected, args.join(" ")
  }
}

test test_unexpand_unicode_display_columns { |ctx|
  let input = test.temp_file(ctx, name: "wide", contents: b"\xe4\xb8\xad      X")?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output == "中\tX"
}

test test_unexpand_ideographic_blanks_preserve_unconverted_bytes { |ctx|
  let input = test.temp_file(ctx, name: "wide", contents: b"\xe3\x80\x80\xe3\x80\x80\xe3\x80\x80\xe3\x80\x80Z\na\xe3\x80\x80b\n")?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output == "\tZ\na　b\n"
}

test test_unexpand_does_not_split_wide_blank_at_a_tab_stop { |ctx|
  let input = test.temp_file(ctx, name: "wide", contents: b"   \xe3\x80\x80X\ty\n")?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a -t4 $input
  assert output == "   \u{3000}X\ty\n"
}

test test_unexpand_accepts_non_utf8_path_bytes { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "unexpand-raw-path")?
  let input = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  input.write("a       b\n")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output == "a\tb\n"
}

test test_unexpand_obsolete_tab_stop_overflow_omits_the_value { |ctx|
  let input = test.temp_file(ctx, name: "tabs", contents: b"a\n")?
  let error = test.temp_path(ctx, name: "tab-error")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -18446744073709551616 $input 2> $error
  assert status.exited_with(1)
  assert error.read_text()? == "unexpand: tab stop is too large\n"
  let explicit = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -t 18446744073709551616 $input 2> $error
  assert explicit.exited_with(1)
  assert "unexpand: tab stop is too large " in error.read_text()?, "the -t form quotes the value"
}


test test_unexpand_first_only_has_no_short_alias { |ctx|
  let input = test.temp_file(ctx, name: "spaces", contents: b"        a       b\n")?
  let first = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -t8 --first-only $input
  assert first == "\ta       b\n"
  let invalid = run.capture --text LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -f $input
  assert invalid.status.exited_with(1)
  assert invalid.stderr == "unexpand: invalid option -- 'f'\nTry 'unexpand --help' for more information.\n"
}


test test_unexpand_c_locale_preserves_unicode_blanks { |ctx|
  let data = bytes.from_text("　　　　Z\n")
  let input = test.temp_file(ctx, name: "unicode-blanks", contents: data)?
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output.status.exited_with(0)
  assert output.stdout == data
}

test test_unexpand_c_locale_counts_multibyte_text_as_bytes { |ctx|
  let data = bytes.from_text("1ΔΔΔ5   99999\n")
  let input = test.temp_file(ctx, name: "multibyte", contents: data)?
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output.status.exited_with(0)
  assert output.stdout == data
}

test test_unexpand_c_locale_counts_wide_text_as_bytes { |ctx|
  let input = test.temp_file(ctx, name: "wide-text", contents: bytes.from_text("－      X\n"))?
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output.status.exited_with(0)
  assert output.stdout == bytes.from_text("－\t X\n")
}


test test_unexpand_c_locale_preserves_binary_column_controls { |ctx|
  let input = test.temp_file(ctx, name: "binary-columns", contents: b"\0\xff\x08       X\n\x1b       Y\n")?
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a $input
  assert output.status.exited_with(0)
  assert output.stdout == b"\0\xff\x08       X\n\x1b\tY\n"
}

test test_unexpand_counts_nonprinting_controls_without_losing_columns { |ctx|
  let input = test.temp_file(ctx, name: "control-columns", contents: b"a\x1b  X\na\x7f  Y\na\xc2\x85  Z\na\0   K\na\x1b   Q\n")?
  let utf8 = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a -t4 $input
  assert utf8.status.exited_with(0) and utf8.stderr == b""
  assert utf8.stdout == b"a\x1b\tX\na\x7f\tY\na\xc2\x85\tZ\na\0\tK\na\x1b\t Q\n"
  let byte = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- -a -t4 $input
  assert byte.status.exited_with(0) and byte.stderr == b""
  assert byte.stdout == b"a\x1b\tX\na\x7f\tY\na\xc2\x85\t Z\na\0\tK\na\x1b\t Q\n"
  let initial = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/unexpand.xsh" -- --first-only -t4 $input
  assert initial.status.exited_with(0) and initial.stderr == b""
  assert initial.stdout == input.read_bytes()?
}
