test test_fd_finds_by_name_extension_and_type { |ctx|
  let root = test.temp_dir(ctx, name: "fd")?
  fp"{root}/alpha.txt".write("a")
  fp"{root}/beta.log".write("b")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- alpha -t f -e txt $root
  assert "alpha.txt" in output
  assert ! ("beta.log" in output)
}

test test_fd_hidden_and_glob { |ctx|
  let root = test.temp_dir(ctx, name: "fd-hidden")?
  fp"{root}/.hidden.txt".write("hidden")
  fp"{root}/visible.txt".write("visible")
  let hidden_default = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- hidden $root
  assert hidden_default == ""
  let hidden = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --hidden hidden $root
  assert ".hidden.txt" in hidden
  let globbed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --glob "*.txt" $root
  assert "visible.txt" in globbed
}

test test_fd_multiple_roots_exclude_depth_and_executable { |ctx|
  let left = test.temp_dir(ctx, name: "fd-left")?
  let right = test.temp_dir(ctx, name: "fd-right")?
  fp"{left}/keep.sh".write("echo keep", mode: 0o755)
  fp"{left}/skip.log".write("skip")
  fp"{left}/nested".mkdir()
  fp"{left}/nested/deep.sh".write("deep")
  fp"{right}/other.sh".write("other", mode: 0o755)
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --glob "*.sh" -t x -E "skip*" -d1 $left $right
  assert "keep.sh" in output
  assert "other.sh" in output
  assert ! ("skip.log" in output)
  assert ! ("deep.sh" in output)
}

test test_fd_executable_type_omits_symlinks { |ctx|
  let root = test.temp_dir(ctx, name: "fd-link")?
  fp"{root}/tool.sh".write("echo tool", mode: 0o755)
  fp"{root}/alias.sh".symlink(to: p"tool.sh")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --glob "*.sh" -t x $root
  assert "tool.sh" in output
  assert ! ("alias.sh" in output)
}

type Ran = {status: Int, stdout: Str, stderr: Str}

proc fd(ctx: TestContext, root: Path, args: List[Str]) [fs, process, error] -> Result[Ran] {
  let out = test.temp_path(ctx, name: "fd.out")
  let err = test.temp_path(ctx, name: "fd.err")
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/fd.xsh".display(), "--"].extend(args)
  let status = process.run(process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", PATH: "/usr/bin:/bin"}, b"", out, err))?
  Ok({status: status.exit_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_fd_lists_the_current_directory_and_prints_paths_as_given { |ctx|
  let root = test.temp_dir(ctx, name: "fd-paths")?
  fp"{root}/d/e".mkdir()
  fp"{root}/d/e/c.md".write("3\n")
  fp"{root}/d/B.txt".write("22\n")
  fp"{root}/a".write("1\n", mode: 0o755)
  fp"{root}/built".mkdir()
  fp"{root}/built/out.txt".write("")
  fp"{root}/.gitignore".write("built\n")
  fp"{root}/.git".mkdir()
  fp"{root}/.git/HEAD".write("x\n")
  for case in [
    {args: [], out: "a\nd/\nd/B.txt\nd/e/\nd/e/c.md\n"},
    {args: ["-H"], out: ".gitignore\na\nd/\nd/B.txt\nd/e/\nd/e/c.md\n"},
    {args: ["-I", "-tf"], out: "a\nbuilt/out.txt\nd/B.txt\nd/e/c.md\n"},
    {args: ["b"], out: "d/B.txt\n"},
    {args: ["-s", "b"], out: ""},
    {args: [".", "d"], out: "d/B.txt\nd/e/\nd/e/c.md\n"},
    {args: [".", "./d/e/"], out: "./d/e/c.md\n"},
    {args: ["-a", "md", "d"], out: f"{root.resolve()?}/d/e/c.md\n"},
    {args: ["-e", "txt", "-e", "MD"], out: "d/B.txt\nd/e/c.md\n"},
    {args: ["-td", "-tx"], out: ""},
    {args: ["-tf", "-tx"], out: "a\n"},
    {args: ["-g", "*.{md,txt}"], out: "d/B.txt\nd/e/c.md\n"},
    {args: ["-F", "c.m"], out: "d/e/c.md\n"},
    {args: ["-p", "d/e"], out: "d/e/\nd/e/c.md\n"},
    {args: ["-E", "e", "-tf"], out: "a\nd/B.txt\n"},
    {args: ["--exact-depth", "2"], out: "d/B.txt\nd/e/\n"},
    {args: ["-S", "+3b"], out: "d/B.txt\n"},
    {args: ["--changed-before", "1d"], out: ""},
    {args: ["-1", "c"], out: "d/e/c.md\n"},
    {args: ["-0", "a$"], out: "./a\0"},
    {args: ["-tf", "-x", "echo", "{/}", "{//}", "{/.}"], out: "a . a\nB.txt ./d B\nc.md ./d/e c\n"},
    {args: ["-tf", "-X", "echo", "has"], out: "has ./a ./d/B.txt ./d/e/c.md\n"},
    {args: ["-q", "md"], out: ""},
  ] {
    let result = fd(ctx, root, case.args)?
    assert result.stdout == case.out, case.args.join(" ")
    assert result.status == 0, result.stderr
  }
}

test test_fd_reports_failures_in_its_status { |ctx|
  let root = test.temp_dir(ctx, name: "fd-status")?
  fp"{root}/a".write("")
  for case in [
    {args: ["-q", "zz"], err: ""},
    {args: ["a", "-x", "false"], err: ""},
    {args: ["a", "nosuch"], err: "[fd error]: Search path 'nosuch' is not a directory.\n[fd error]: no valid search path given\n"},
    {args: ["-t", "q"], err: "[fd error]: 'q' is not a type: use f, d, l, x, e, s or p\n"},
    {args: ["-S", "big"], err: "[fd error]: 'big' is not a valid size, such as +10k or -1mi\n"},
  ] {
    let result = fd(ctx, root, case.args)?
    assert result.status == 1, case.args.join(" ")
    assert result.stderr == case.err, result.stderr
  }
}
