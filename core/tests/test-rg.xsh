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

type Ran = {out: Str, err: Str, status: Int}

# `rg` with WORDS in the directory ROOT, which gets INPUT through a pipe when there is one.
proc rg(ctx: TestContext, root: Path, words: List[Str], input: Str? = null) [fs, process, error] -> Result[Ran] {
  let out = test.temp_path(ctx, name: "rg.out")
  let err = test.temp_path(ctx, name: "rg.err")
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/rg.xsh".display(), "--"].extend(words)
  let env_vars = {LC_ALL: "C", XSH_MODULE_PATH: ctx.core_dir.display()}
  let plan = if let text = input {
    process.command_argv(ctx.xsh_bin, argv, root, env_vars, bytes.from_text(text), out, err)
  } else {
    process.command_argv(ctx.xsh_bin, argv, root, env_vars, p"/dev/null", out, err)
  }
  let status = process.run(plan)?
  Ok({out: out.read_text()?, err: err.read_text()?, status: status.exit_code()?})
}

proc rg_tree(ctx: TestContext) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name: "rg-tree")?
  fp"{root}/d/e".mkdir()
  fp"{root}/ignored".mkdir()
  fp"{root}/a".write("one\ntwo\nthree\nfour\nfive\n")
  fp"{root}/d/x.txt".write("a.b\naxb\none two one\n")
  fp"{root}/d/e/c.md".write("# c\nsome one\n\tc c\n")
  fp"{root}/.hidden".write("one hidden\n")
  fp"{root}/.gitignore".write("ignored\n")
  fp"{root}/ignored/z".write("one ignored\n")
  fp"{root}/data.bin".write(b"bin\x00ary one\nbin two\n")
  Ok(root)
}

# What ripgrep 14.1.0 printed for the same files.
test test_rg_prints_what_ripgrep_prints { |ctx|
  let root = rg_tree(ctx)?
  for case in [
    {words: ["one"], out: "a:one\nd/e/c.md:some one\nd/x.txt:one two one\n"},
    {words: ["one", "."], out: "./a:one\n./d/e/c.md:some one\n./d/x.txt:one two one\n"},
    {words: ["one", "a"], out: "one\n"},
    {words: ["-n", "-A1", "one", "a", "d"], out: "a:1:one\na-2-two\n--\nd/e/c.md:2:some one\nd/e/c.md-3-\tc c\n--\nd/x.txt:3:one two one\n"},
    {words: ["-n", "-C1", "three", "a"], out: "2-two\n3:three\n4-four\n"},
    {words: ["--passthru", "-n", "three", "a"], out: "1-one\n2-two\n3:three\n4-four\n5-five\n"},
    {words: ["--heading", "-n", "one", "a", "d"], out: "a\n1:one\n\nd/e/c.md\n2:some one\n\nd/x.txt\n3:one two one\n"},
    {words: ["--vimgrep", "one", "d"], out: "d/e/c.md:2:6:some one\nd/x.txt:3:1:one two one\nd/x.txt:3:9:one two one\n"},
    {words: ["-o", "-b", "one", "d/x.txt"], out: "8:one\n16:one\n"},
    {words: ["-c", "one"], out: "a:1\nd/e/c.md:1\nd/x.txt:1\n"},
    {words: ["--count-matches", "one", "d/x.txt"], out: "2\n"},
    {words: ["-l0", "two"], out: "a\0d/x.txt\0"},
    {words: ["--files-without-match", "two"], out: "d/e/c.md\n"},
    {words: ["-v", "-m2", "one", "a"], out: "two\nthree\n"},
    {words: ["-e", "one", "-e", "five", "a"], out: "one\nfive\n"},
    {words: ["-S", "ONE", "a"], out: ""},
    {words: ["-i", "ONE", "a"], out: "one\n"},
    {words: ["-F", "a.b", "d/x.txt"], out: "a.b\n"},
    {words: ["\\s+c", "d/e/c.md"], out: "# c\n\tc c\n"},
    {words: ["[^a]ne", "a"], out: "one\n"},
    {words: ["-U", "-n", "o\\ntw", "a"], out: ""},
    {words: ["-U", "-n", "e\\ntw", "a"], out: "1:one\n2:two\n"},
    {words: ["-r", "$2-$1", "(o)(ne)", "d/x.txt"], out: "ne-o two ne-o\n"},
    {words: ["--color", "always", "-n", "one", "a", "d/x.txt"], out: "\x1b[0m\x1b[35ma\x1b[0m:\x1b[0m\x1b[32m1\x1b[0m:\x1b[0m\x1b[1m\x1b[31mone\x1b[0m\n\x1b[0m\x1b[35md/x.txt\x1b[0m:\x1b[0m\x1b[32m3\x1b[0m:\x1b[0m\x1b[1m\x1b[31mone\x1b[0m two \x1b[0m\x1b[1m\x1b[31mone\x1b[0m\n"},
    {words: ["--trim", "c c"], out: "d/e/c.md:c c\n"},
  ] {
    let ran = rg(ctx, root, case.words)?
    assert ran.out == case.out, f"{case.words.join(" ")}: {ran.out}{ran.err}"
    assert ran.status == (if case.out == "" { 1 } else { 0 }), case.words.join(" ")
  }
}

test test_rg_chooses_files_by_glob_type_and_what_is_hidden { |ctx|
  let root = rg_tree(ctx)?
  for case in [
    {words: ["--files"], out: "a\nd/e/c.md\nd/x.txt\ndata.bin\n"},
    {words: ["--files", "-g", "*.md"], out: "d/e/c.md\n"},
    {words: ["--files", "-g", "!d"], out: "a\ndata.bin\n"},
    {words: ["--files", "-g", "!d/e", "-g", "!*.bin"], out: "a\nd/x.txt\n"},
    {words: ["--files", "-g", "d/*.{md,txt}"], out: "d/x.txt\n"},
    {words: ["--files", "-g", "d/**"], out: "d/e/c.md\nd/x.txt\n"},
    {words: ["--files", "-t", "md"], out: "d/e/c.md\n"},
    {words: ["--files", "-T", "md", "d"], out: "d/x.txt\n"},
    {words: ["--files", "--max-depth", "2"], out: "a\nd/x.txt\ndata.bin\n"},
    {words: ["-l", "--hidden", "one"], out: ".hidden\na\nd/e/c.md\nd/x.txt\n"},
    {words: ["-l", "-u", "ignored"], out: "ignored/z\n"},
    {words: ["-uu", "one", "-l"], out: ".hidden\na\nd/e/c.md\nd/x.txt\nignored/z\n"},
  ] {
    let ran = rg(ctx, root, case.words)?
    assert ran.out == case.out, f"{case.words.join(" ")}: {ran.out}{ran.err}"
  }
}

test test_rg_reads_a_pipe_when_no_path_is_given { |ctx|
  let root = rg_tree(ctx)?
  let ran = rg(ctx, root, ["-n", "two"], "one\nline two\n")?
  assert ran.out == "2:line two\n" and ran.status == 0, ran.out
  # Without a pipe the current directory is searched.
  assert rg(ctx, root, ["-l", "two"])?.out == "a\nd/x.txt\n"
}

test test_rg_reports_binary_files_and_what_it_cannot_read { |ctx|
  let root = rg_tree(ctx)?
  assert rg(ctx, root, ["bin", "data.bin"])?.out == "binary file matches (found \"\\0\" byte around offset 3)\n"
  assert rg(ctx, root, ["-a", "bin", "data.bin"])?.out == "bin\0ary one\nbin two\n"
  let missing = rg(ctx, root, ["one", "a", "gone"])?
  assert missing.out == "a:one\n" and missing.status == 2
  assert missing.err.starts_with("rg: gone: No such file or directory"), missing.err
  let broken = rg(ctx, root, ["[", "a"])?
  assert broken.status == 2 and broken.err.starts_with("rg: regex parse error: "), broken.err
}

test test_rg_ignores_the_case_of_letters_outside_ascii { |ctx|
  let root = test.temp_dir(ctx, name: "rg-accents")?
  fp"{root}/u".write("Élan\nélan vital\nelan\n")
  assert rg(ctx, root, ["-i", "ÉL", "u"])?.out == "Élan\nélan vital\n"
  assert rg(ctx, root, ["-S", "él", "-o", "u"])?.out == "Él\nél\n"
  assert rg(ctx, root, ["É", "u"])?.out == "Élan\n"
}

# What ripgrep 14.1.0 listed for the same tree. A link is only followed from a directory that is searched, and what is below it counts as
# below the directory that was named.
test test_rg_follows_links_only_where_it_searches { |ctx|
  let root = test.temp_dir(ctx, name: "rg-links")?
  for name in ["o/deep/a.md", "o/a.md", "o/b.txt", "t/d/x.md", "t/.h/y.md", "t/s/u/z.md"] {
    let file = fp"{root}/{name}"
    file.parent().mkdir()
    file.write("hit\n")
  }
  for link in [{at: "t/l", to: "../o"}, {at: "t/d/l", to: "../../o"}, {at: "t/.h/l", to: "../../o"}, {at: "t/s/u/l", to: "../../../o"}, {at: "t/s/up", to: ".."}] {
    fp"{root}/{link.at}".symlink(to: fp"{link.to}")
  }
  let direct = "t/d/x.md\nt/l/a.md\nt/l/b.txt\nt/s/u/z.md\n"
  let whole = "t/d/l/a.md\nt/d/l/b.txt\nt/d/l/deep/a.md\nt/d/x.md\nt/l/a.md\nt/l/b.txt\nt/l/deep/a.md\nt/s/u/l/a.md\nt/s/u/l/b.txt\nt/s/u/l/deep/a.md\nt/s/u/z.md\n"
  for case in [
    {words: ["-d", "1"], out: ""},
    {words: ["-d", "2"], out: "t/d/x.md\nt/l/a.md\nt/l/b.txt\n"},
    {words: ["-d", "3", "-g", "!t/d/l", "-g", "!t/l/deep"], out: direct},
    {words: [], out: whole},
    {words: ["-g", "!d", "-g", "!s"], out: "t/l/a.md\nt/l/b.txt\nt/l/deep/a.md\n"},
    {words: ["-g", "*.md", "-g", "!s"], out: "t/d/l/a.md\nt/d/l/deep/a.md\nt/d/x.md\nt/l/a.md\nt/l/deep/a.md\n"},
    {words: ["-g", "!l"], out: "t/d/x.md\nt/s/u/z.md\n"},
    {words: ["-g", "!*.md", "-g", "!s"], out: "t/d/l/b.txt\nt/l/b.txt\n"},
    {words: ["--hidden", "-g", "!s", "-g", "!d", "-g", "!t/l"], out: "t/.h/l/a.md\nt/.h/l/b.txt\nt/.h/l/deep/a.md\nt/.h/y.md\n"},
  ] {
    let ran = rg(ctx, root, ["-L", "-l", "--sort", "path", @case.words, "hit", "t"])?
    assert ran.out == case.out, f"{case.words.join(" ")}: {ran.out}{ran.err}"
  }
  let named = rg(ctx, root, ["-l", "-g", "!d/x.md", "-g", "!/t/s", "hit", f"{root}/t"])?
  assert named.out == f"{root}/t/d/x.md\n", named.out
}
