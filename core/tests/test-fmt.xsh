test test_fmt_joins_paragraphs_and_quick_wraps { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"one\ntwo\nthree\n\nfour five\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -q -w 8 $input
  assert output == "one two\nthree\n\nfour\nfive\n"
}

test test_fmt_prefix_leaves_other_lines { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"# one\n# two\nplain\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -q -p "# " $input
  assert output == "# one two\nplain\n"
}

test test_fmt_prefix_leading_spaces_set_minimum_indent { |ctx|
  let script = fp"{ctx.core_dir}/fmt.xsh"
  let input = test.temp_file(ctx, name: "prefixed", contents: b"// foo bar baz qux\n  // next words more\n    // other long words\n")?
  let actual = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -p "  //" -w 16 $input
  assert actual.status.exited_with(0)
  assert actual.stdout == "// foo bar baz qux\n  // next\n  // words more\n    // other\n    // long\n    // words\n"
  assert actual.stderr == ""
  let crown = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -c -p "  //" -w 16 $input
  assert crown.status.exited_with(0)
  assert crown.stdout == actual.stdout
  assert crown.stderr == ""

  let spaced = test.temp_file(ctx, name: "space-prefix", contents: b"  foo bar baz qux\n one two three four words\n    other long words\n")?
  let minimum = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -p "  " -w 16 $spaced
  assert minimum.status.exited_with(0)
  assert minimum.stdout == "  foo bar\n  baz qux\n one two three four words\n    other\n    long words\n"
  assert minimum.stderr == ""
}

test test_fmt_prefix_keeps_empty_comment_lines { |ctx|
  let script = fp"{ctx.core_dir}/fmt.xsh"
  let input = test.temp_file(ctx, name: "prefixed-blank", contents: b"  //\n  // foo bar baz\n   //\n")?
  let actual = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -p "  //" -w 16 $input
  assert actual.status.exited_with(0)
  assert actual.stdout == "  //\n  // foo bar baz\n   //\n"
  assert actual.stderr == ""
  let blank = test.temp_file(ctx, name: "space-prefix-blank", contents: b"\n \n  \n   \n")?
  let empty = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -p "  " -w 16 $blank
  assert empty.status.exited_with(0)
  assert empty.stdout == "\n\n\n  \n"
  assert empty.stderr == ""
}

test test_fmt_accepts_non_utf8_path_bytes { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "fmt-raw-path")?
  let input = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  input.write("one two\n")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- $input
  assert output == "one two\n"
}

test test_fmt_balances_paragraph_lines { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"aa bb cc dd ee")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -w 7 $input
  assert output == "aa\nbb cc\ndd ee\n"
}

test test_fmt_preserves_invalid_utf8_bytes { |ctx|
  let input = test.temp_file(ctx, name: "raw", contents: b"=\xa0=")?
  let output = test.temp_path(ctx, name: "formatted")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -s -w1 $input > $output
  assert status.exited_with(0)
  assert output.read_bytes()? == b"=\xa0=\n"
}

test test_fmt_avoids_false_sentence_breaks_and_sentence_widows { |ctx|
  let initials = test.temp_file(ctx, name: "initials", contents: b"Donald E. Knuth and Michael F. Plass wrote this paragraph formatting algorithm.")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -g25 -w30 $initials
  assert output == "Donald E. Knuth and Michael\nF. Plass wrote this paragraph\nformatting algorithm.\n"
  let sentences = test.temp_file(ctx, name: "sentences", contents: b"One short sentence.  A slightly longer sentence follows the first sentence.")?
  let balanced = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -g25 -w30 $sentences
  assert balanced == "One short sentence.\nA slightly longer sentence\nfollows the first sentence.\n"
}

# origin: gnu fmt/long-line.log
test test_fmt_split_only_handles_a_paragraph_longer_than_one_buffer { |ctx|
  # 1015 words is past GNU's 998-word buffer, so the paragraph is laid out in two flushes.
  var text = " y"
  for _ in range(1014) { text += " y" }
  let input = test.temp_file(ctx, name: "long", contents: bytes.from_text(text + "\n"))?
  var line = " y"
  for _ in range(34) { line += " y" }
  var expected = ""
  for _ in range(29) { expected += line + "\n" }
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -s $input
  assert output == expected
}

test test_fmt_width_and_goal_diagnostics { |ctx|
  let script = fp"{ctx.core_dir}/fmt.xsh"
  for flag in ["-w", "-g"] {
    let invalid = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- $flag "invalid"
    assert invalid.status.exited_with(1)
    assert invalid.stdout == ""
    assert invalid.stderr == "fmt: invalid width: 'invalid'\n", invalid.stderr
    let overflow = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- $flag "267672676527678256"
    assert overflow.status.exited_with(1)
    let reason = if flag == "-w" { "Numerical result out of range" } else { "Value too large for defined data type" }
    assert overflow.stderr == f"fmt: invalid width: '267672676527678256': {reason}\n", overflow.stderr
  }
  let too_wide = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- -w 2501
  assert too_wide.status.exited_with(1)
  assert too_wide.stderr == "fmt: invalid width: '2501': Numerical result out of range\n", too_wide.stderr
  for args in [["-g", "76"], ["-w", "8", "-g", "9"]] {
    let result = run.capture --text LC_ALL=C ${ctx.xsh_bin} $script -- @args
    assert result.status.exited_with(1)
    assert result.stderr == f"fmt: invalid width: '{args[-1]}': Value too large for defined data type\n", result.stderr
  }
}

test test_fmt_goal_only_sets_width_ten_above_goal { |ctx|
  var paragraph = ""
  for _ in range(35) { paragraph += "aaaa " }
  let input = test.temp_file(ctx, name: "goal-width", contents: bytes.from_text(paragraph + "\n"))?
  for goal in [65, 75] {
    let implicit = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -q -g $goal $input
    let explicit = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fmt.xsh" -- -q -w ${goal + 10} -g $goal $input
    assert implicit == explicit
  }
}

test test_fmt_trims_horizontal_blank_paragraph_separators { |ctx|
  let input = test.temp_file(ctx, name: "blank-paragraph-lines", contents: b"first row\n  \n\t\n \t \nsecond row\n  \r\n \t")?
  let script = fp"{ctx.core_dir}/fmt.xsh"
  for args in [[], ["-s"], ["-u"], ["-q"], ["-c"], ["-t"], ["-w20", "-g15"]] {
    let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} $script -- @args $input
    assert output.status.exited_with(0)
    assert output.stdout == b"first row\n\n\n\nsecond row\n  \r\n\n"
    assert output.stderr == b""
  }
}

test test_fmt_keeps_tabs_and_gives_the_rest_of_a_tagged_line_a_margin { |ctx|
  let script = fp"{ctx.core_dir}/fmt.xsh"
  let tabs = test.temp_file(ctx, name: "tabs", contents: b"\tone\t\ttwo\n\tthree\n")?
  let kept = run.text ${ctx.xsh_bin} $script -- $tabs
  assert kept == "\tone\t\ttwo three\n"
  # A paragraph of one line takes the margin of the one before, or another than its own.
  let tagged = test.temp_file(ctx, name: "tagged", contents: b"one two three four\n\ntag one\n  two\n\nfive six seven eight\n")?
  let output = run.text ${ctx.xsh_bin} $script -- -t -w 12 $tagged
  assert output == "one two\n   three\n   four\n\ntag one two\n\nfive six\n  seven\n  eight\n", output
}
