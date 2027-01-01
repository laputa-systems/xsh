test test_rg_hidden_alias_excludes_git_descendants_below_the_search_root { |ctx|
  let root = test.temp_dir(ctx, name: "hidden")?
  let cli = fp"{ctx.core_dir}/rg.xsh"
  let nested = root / ".hidden"
  let repo = nested / ".git"
  repo.mkdir()
  (repo / "config").write("NEEDLE\n")
  (nested / "keep").write("Needle\n")
  let got = run.text ${ctx.xsh_bin} $cli -- --hidden -S -g "!.git" needle $root
  assert got == f"{nested}/keep:Needle\n"
  let files = run.text ${ctx.xsh_bin} $cli -- --hidden --files -g "!.git" $repo
  assert files == f"{repo}/config\n"
}

test test_rg_smart_case_uses_all_patterns_and_last_case_flag { |ctx|
  let file = test.temp_file(ctx, name: "case.txt", contents: b"foo\nFOO\nFoo\nBar\nBAR\nbar\n")?
  let cli = fp"{ctx.core_dir}/rg.xsh"
  let fold = run.text ${ctx.xsh_bin} $cli -- -S "^foo$" $file
  assert fold == "foo\nFOO\nFoo\n"
  let exact = run.text ${ctx.xsh_bin} $cli -- --smart-case -e foo -e Bar $file
  assert exact == "foo\nBar\n"
  let forced = run.text ${ctx.xsh_bin} $cli -- -Si Foo $file
  assert forced == fold
  let smart = run.text ${ctx.xsh_bin} $cli -- -iS Foo $file
  assert smart == "Foo\n"
  let sensitive = run.text ${ctx.xsh_bin} $cli -- -S --case-sensitive foo $file
  assert sensitive == "foo\n"
}

test test_rg_prefixes_preserve_path_bytes_and_first_byte_column { |ctx|
  let root = test.temp_dir(ctx, name: "rg-prefix")?
  let file = bytes.concat([root.bytes(), b"/file-\xff\n"]) as Path
  let written = file.write(b"\xc3\xa9foo foo\nnone\n")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  let cli = fp"{ctx.core_dir}/rg.xsh"
  let got = run.capture --bytes ${ctx.xsh_bin} $cli -- --column -0 foo $root
  assert got.status.exit_code()? == 0, got.stderr.decode_lossy()
  assert got.stdout == bytes.concat([file.bytes(), b"\0", b"1:3:\xc3\xa9foo foo\n"])
  let count = run.capture --bytes ${ctx.xsh_bin} $cli -- -0c foo $root
  assert count.status.exit_code()? == 0
  assert count.stdout == bytes.concat([file.bytes(), b"\0", b"1\n"])
  let inverted = run.capture --bytes ${ctx.xsh_bin} $cli -- -Iv --column foo $root
  assert inverted.status.exit_code()? == 0
  assert inverted.stdout == b"2:none\n"
}

test test_rg_column_without_line_and_binary_diagnostic { |ctx|
  let file = test.temp_file(ctx, name: "column.txt", contents: b"abcfoo\n")?
  let cli = fp"{ctx.core_dir}/rg.xsh"
  let got = run.capture --bytes ${ctx.xsh_bin} $cli -- --column --no-line-number foo $file
  assert got.status.exit_code()? == 0
  assert got.stdout == b"4:abcfoo\n"
  file.write(b"abc\0blah\n")
  let binary = run.capture --bytes ${ctx.xsh_bin} $cli -- -H0 abc $file
  assert binary.status.exit_code()? == 0
  assert binary.stdout == bytes.concat([file.bytes(), b": binary file matches (found \"\\0\" byte around offset 3)\n"])
}

test test_rg_uses_nested_rgignore_instead_of_fdignore { |ctx|
  let root = test.temp_dir(ctx, name: "rg-ignore")?
  let folder = root / "sub"
  folder.mkdir()
  (root / ".rgignore").write("gone\n")
  (root / ".fdignore").write("visible\n")
  (root / ".ignore").write("common\n")
  (folder / ".rgignore").write("!gone\nlocal\n")
  let files = [root / "gone", root / "visible", root / "common", folder / "gone", folder / "local"]
  for file in files { file.write("needle\n") }
  let cli = ctx.core_dir / "rg.xsh"
  let listing = run.bytes ${ctx.xsh_bin} $cli -- --files --null $root
  let expected = [(root / "visible").bytes(), (folder / "gone").bytes(), b""].to_set()
  assert listing.split(b"\0").to_set() == expected
  let matches = run.bytes ${ctx.xsh_bin} $cli -- -l -0 needle $root
  assert matches.split(b"\0").to_set() == expected
  let all = run.bytes ${ctx.xsh_bin} $cli -- --files --null --no-ignore $root
  assert all.split(b"\0").to_set() == [@[file.bytes() for file in files], b""].to_set()
}

test test_rg_files_consumers { |ctx|
  let root = test.temp_dir(ctx, name: "rg-books")?
  fp"{root}/.cache".mkdir()
  fp"{root}/.cache/hidden.epub".write("hidden")
  fp"{root}/.ignore".write("skip.epub\n")
  fp"{root}/skip.epub".write("ignored")
  fp"{root}/book-optimized.epub".write("optimized")
  fp"{root}/readme.txt".write("other")
  let book = fp"{root}/one\ntwo.ePuB"
  book.write("book")
  let got = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- --files --null --type-add "epub:*.[eE][pP][uU][bB]" --type epub --glob "!*-optimized.epub" -- $root
  assert got.status.exit_code()? == 0, got.stderr.decode_lossy()
  assert got.stdout == bytes.concat([book.bytes(), b"\0"])
  let empty = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- --files -g "*.missing" $root
  assert empty.status.exit_code()? == 1
  assert empty.stdout.is_empty()
  let argv = [ctx.xsh_bin.display(), f"{ctx.core_dir}/rg.xsh", "--", "--files", "--null"]
  let listing = process.capture(process.command_argv(ctx.xsh_bin, argv, cwd: root))?
  assert listing.status.exit_code()? == 0
  assert listing.stdout.split(b"\0").to_set() == [b"readme.txt", b"book-optimized.epub", b"one\ntwo.ePuB", b""].to_set()
}

test test_rg_reports_matches_with_line_numbers { |ctx|
  let file = test.temp_file(ctx, name: "notes.txt", contents: b"alpha\nbeta\nalphabet\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -n alpha $file
  assert "1:alpha" in output
  assert "3:alphabet" in output
}

test test_rg_count_and_filename { |ctx|
  let left = test.temp_file(ctx, name: "left.txt", contents: b"needle\n")?
  let right = test.temp_file(ctx, name: "right.txt", contents: b"needle\n")?
  let no_filename = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -h needle $left $right

  assert no_filename == """needle
needle
"""

  let count = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -c needle $left
  assert count.trim() == "1"
  let named_counts = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -c needle $left $right
  assert f"{left}:1" in named_counts
  assert f"{right}:1" in named_counts
}

test test_rg_word_line_pattern_and_globs { |ctx|
  let root = test.temp_dir(ctx, name: "rg-more")?
  let keep = fp"{root}/keep.txt"
  let drop = fp"{root}/drop.log"

  keep.write("""alpha
alphabet
needle
Needle
""")

  drop.write("""alpha
""")

  let word = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -w alpha $keep

  assert word == """alpha
"""

  let line = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -x needle $keep

  assert line == """needle
"""

  let fixed_case = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -F -i needle $keep
  assert "needle" in fixed_case
  assert "Needle" in fixed_case
  let globbed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -H -g "*.txt" -g "!*.log" alpha $root
  assert "keep.txt" in globbed
  assert ! ("drop.log" in globbed)
  let compact = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -eneedle $keep

  assert compact == """needle
"""
}

test test_rg_session_scan_fixed_patterns_and_stdin { |ctx|
  let file = test.temp_file(ctx, name: "session.jsonl", contents: b"first\r\nneedle one\nother two\n\xff needle\n")?
  let opts = ["--no-config", "--text", "--fixed-strings", "--no-filename", "--no-line-number", "--color", "never", "-e", "needle", "-e", "other", "--"]
  let actual = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- @opts $file
  assert actual.status.exit_code()? == 0
  assert actual.stdout == b"needle one\nother two\n\xff needle\n"
  let input = b"one\r\nneedle\nlast"
  let got_stdin = process.capture(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, f"{ctx.core_dir}/rg.xsh", "--", "--text", "-F", "-e", "needle"], stdin: input))?
  assert got_stdin.stdout == b"needle\n"
  assert got_stdin.status.exit_code()? == 0
}

test test_rg_invalid_pattern_and_no_match_status { |ctx|
  let file = test.temp_file(ctx, name: "plain.txt", contents: b"needle\n")?
  let invalid = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- "(" $file
  assert invalid.status.exit_code()? == 2
  assert invalid.stdout == b""
  assert ! invalid.stderr.is_empty()
  let missing = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- absent $file
  assert missing.status.exit_code()? == 1
  assert missing.stdout == b""
}

test test_rg_fixed_word_treats_regex_metacharacters_literally { |ctx|
  let file = test.temp_file(ctx, name: "literal.txt", contents: b"a+b\naab\n")?
  let got = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -F -w "a+b" $file
  assert got.status.exit_code()? == 0
  assert got.stdout == b"a+b\n"
}

test test_rg_preserves_nul_input_and_reports_unsupported_inputs { |ctx|
  let file = test.temp_file(ctx, name: "binary.dat", contents: b"a\0b\n")?
  let binary = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- --text -F b $file
  assert binary.status.exit_code()? == 0
  assert binary.stdout == b"a\0b\n"
  let explicit = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -F b $file
  assert explicit.status.exit_code()? == 0
  assert explicit.stdout == b"binary file matches (found \"\\0\" byte around offset 1)\n"
  let root = test.temp_dir(ctx, name: "binary-tree")?
  fp"{root}/binary".write(b"a\0b\n")
  let discovered = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -F b $root
  assert discovered.status.exit_code()? == 1
  assert discovered.stdout.is_empty()
  let malformed = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- "(?=x)" $file
  assert malformed.status.exit_code()? == 2
  let missing = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- x fp"{ctx.temp_root}/absent"
  assert missing.status.exit_code()? == 2
}

test test_rg_no_ignore_and_I_no_filename { |ctx|
  let root = test.temp_dir(ctx, name: "rg-ignore")?
  fp"{root}/.git".mkdir()
  fp"{root}/.gitignore".write("ignored.txt\n")
  fp"{root}/ignored.txt".write("needle ignored\n")
  fp"{root}/shown.txt".write("needle shown\n")
  let normal = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -l needle $root
  assert normal.status.exit_code()? == 0
  assert normal.stdout == bytes.from_text(f"{root}/shown.txt\n")
  let all = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- --no-ignore -l needle $root
  assert all.status.exit_code()? == 0
  let ignored = bytes.from_text(f"{root}/ignored.txt\n")
  let shown = bytes.from_text(f"{root}/shown.txt\n")
  assert all.stdout in [bytes.concat([ignored, shown]), bytes.concat([shown, ignored])]
  let no_names = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -I needle fp"{root}/shown.txt" fp"{root}/ignored.txt"
  assert no_names.status.exit_code()? == 0
  assert no_names.stdout == b"needle shown\nneedle ignored\n"
}

test test_rg_files_with_matches_preserves_raw_name { |ctx|
  let root = test.temp_dir(ctx, name: "rg-raw-path")?
  let raw = bytes.concat([root.bytes(), b"/bad-\xff"])
  let file = raw as Path
  let written = file.write(b"needle\n")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  let got = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -l -0 needle $root
  assert got.status.exit_code()? == 0, got.stderr.decode_lossy()
  assert got.stdout == bytes.concat([raw, b"\0"])
}

test test_rg_numeric_pattern_is_not_null_option { |ctx|
  let file = test.temp_file(ctx, name: "numeric.txt", contents: b"-0\n")?
  let got = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -e -0 $file
  assert got.status.exit_code()? == 0
  assert got.stdout == b"-0\n"
  let positional = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/rg.xsh" -- -- -0 $file
  assert positional.status.exit_code()? == 0
  assert positional.stdout == b"-0\n"
}
