test test_expand_initial_and_backspace { |ctx|
  let input = test.temp_file(ctx, name: "tabs", contents: b"\tx\t\nabc\x08\tx")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t 4 -i $input
  assert output == "    x\t\nabc\u{8}\tx"
}

test test_expand_initial_tabs_stop_at_backspace { |ctx|
  let input = test.temp_file(ctx, name: "backspace-tabs", contents: b"\x08\tzero\n \t\x08\tafter-indent\n\treset\tlast\n")?
  let initial = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t 4 --initial $input
  assert initial == b"\x08\tzero\n    \x08\tafter-indent\n    reset\tlast\n"
  let normal = run.bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t 4 $input
  assert normal == b"\x08    zero\n    \x08 after-indent\n    reset   last\n"
}

test test_expand_absolute_and_relative_stops { |ctx|
  let input = test.temp_file(ctx, name: "tabs", contents: b"\ta\tb\tc")?
  let relative = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t "1,+5" $input
  assert relative == " a    b    c"
  let absolute = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t "1,/5" $input
  assert absolute == " a   b    c"
}

test test_expand_does_not_allocate_for_unused_large_stop { |ctx|
  let input = test.temp_file(ctx, name: "plain", contents: b"plain\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t 2147483647 $input
  assert output == "plain\n"
}

test test_expand_utf8_bytes_count_as_columns { |ctx|
  let input = test.temp_file(ctx, name: "wide", contents: b"\xe4\xb8\xad\tX")?
  let output = run.text LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert output == "中     X"
}

test test_expand_accepts_non_utf8_path_bytes { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "expand-raw-path")?
  let input = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  input.write("a\tb\n")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert output == "a       b\n"
}

test test_expand_tab_list_errors_have_no_usage_hint { |ctx|
  let input = test.temp_file(ctx, name: "tabs", contents: b"a\n")?
  let error = test.temp_path(ctx, name: "tab-error")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- --tabs=0 $input 2> $error
  assert status.exited_with(1)
  assert error.read_text()? == "expand: tab size cannot be 0\n"
}

test test_expand_multibyte_columns_preserve_backspace_and_newline { |ctx|
  let input = test.temp_file(ctx, name: "multibyte", contents: bytes.from_text("😀\t|\n中\u{8}\t|\n"))?
  let output = run.text LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert output == "😀    |\n中\u{8}      |\n"
}

test test_expand_utf8_locale_preserves_display_columns { |ctx|
  let input = test.temp_file(ctx, name: "unicode", contents: bytes.from_text("中\t|\n😀\t|\n"))?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert output == "中      |\n😀      |\n"
}

test test_expand_character_locale_environment_precedence { |ctx|
  let input = test.temp_file(ctx, name: "locale", contents: bytes.from_text("中\t|"))?
  let ctype = run.text LC_ALL="" LC_CTYPE=C LANG=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert ctype == "中     |"
  let all = run.text LC_ALL=POSIX LC_CTYPE=C.UTF-8 LANG=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert all == "中     |"
  let lang = run.text LC_ALL="" LC_CTYPE="" LANG=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- $input
  assert lang == "中      |"
}

test test_expand_initial_uses_locale_breaking_blanks { |ctx|
  let applet = fp"{ctx.core_dir}/expand.xsh"
  let input = test.temp_file(ctx, name: "locale-blanks", contents: bytes.concat([
    bytes.from_text("\u{1680}\tA\n\u{2000}\tB\n\u{2001}\tC\n\u{2002}\tD\n\u{2003}\tE\n\u{2004}\tF\n\u{2005}\tG\n\u{2006}\tH\n"),
    bytes.from_text("\u{2008}\tI\n\u{2009}\tJ\n\u{200a}\tK\n\u{205f}\tL\n\u{3000}\tM\n"),
    bytes.from_text(" \u{2003}\tN\tO\n\u{a0}\tP\n\u{2007}\tQ\n\u{202f}\tR\n"),
    bytes.from_text("x\u{2003}\tS\n\u{a0}\u{2003}\tT\n\u{2003}\u{8}\tU\n"),
  ]))?
  let expected = bytes.concat([
    bytes.from_text("\u{1680}   A\n\u{2000}   B\n\u{2001}   C\n\u{2002}   D\n\u{2003}   E\n\u{2004}   F\n\u{2005}   G\n\u{2006}   H\n"),
    bytes.from_text("\u{2008}   I\n\u{2009}   J\n\u{200a}   K\n\u{205f}   L\n\u{3000}  M\n"),
    bytes.from_text(" \u{2003}  N\tO\n\u{a0}\tP\n\u{2007}\tQ\n\u{202f}\tR\n"),
    bytes.from_text("x\u{2003}\tS\n\u{a0}\u{2003}\tT\n\u{2003}\u{8}\tU\n"),
  ])
  let expanded = run.bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} $applet -- -t 4 --initial $input
  assert expanded == expected
  let byte_mode = run.bytes LC_ALL=C ${ctx.xsh_bin} $applet -- -t 4 --initial $input
  let posix = run.bytes LC_ALL=POSIX ${ctx.xsh_bin} $applet -- -t 4 --initial $input
  assert byte_mode == input.read_bytes()?
  assert posix == byte_mode
  let ordinary_input = test.temp_file(ctx, name: "ordinary", contents: bytes.from_text("\u{2003}\tX\n\u{3000}\tY\n\u{a0}\tZ\nx\u{2003}\tQ\n"))?
  let normal = run.bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} $applet -- -t 4 $ordinary_input
  assert normal == bytes.from_text("\u{2003}   X\n\u{3000}  Y\n\u{a0}   Z\nx\u{2003}  Q\n")
}

test test_expand_counts_nonprinting_controls_and_nul { |ctx|
  let input = test.temp_file(ctx, name: "control-columns", contents: b"a\0\tX\na\x1b\tY\na\x7f\tZ\na\xc2\x85\tK\n")?
  let byte = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t4 $input
  assert byte.status.exited_with(0) and byte.stderr == b""
  assert byte.stdout == b"a\0   X\na\x1b  Y\na\x7f  Z\na\xc2\x85 K\n"
  let utf8 = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t4 $input
  assert utf8.status.exited_with(0) and utf8.stderr == b""
  assert utf8.stdout == b"a\0   X\na\x1b  Y\na\x7f  Z\na\xc2\x85  K\n"
  let initial = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/expand.xsh" -- -t4 -i $input
  assert initial.status.exited_with(0) and initial.stderr == b""
  assert initial.stdout == input.read_bytes()?
}
