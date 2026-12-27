test test_tree_renders_sorted_branches_and_symlinks { |ctx|
  let root = test.temp_dir(ctx, name: "tree")?
  fp"{root}/dir".mkdir()
  fp"{root}/dir/file.txt".write("ok")
  fp"{root}/a.txt".write("a")
  fp"{root}/z.txt".write("z")
  fp"{root}/.hidden".write("dot")
  fp"{root}/link-a".symlink(to: fp"{root}/a.txt")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- $root
  let lines = output.lines().collect()
  assert lines[0] == root.display()
  assert lines[1] == "|-- a.txt"
  assert lines[2] == "|-- dir"
  assert lines[3] == "|   `-- file.txt"
  assert "link-a ->" in lines[4]
  assert lines[5] == "`-- z.txt"
  assert "2 directories, 4 files" in output
  assert ! (".hidden" in output)
  let all = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- -a $root
  assert ".hidden" in all
  let dirs = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- -d $root
  assert "dir" in dirs
  assert ! ("a.txt" in dirs)
  let shallow = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- -L 1 $root
  assert ! ("file.txt" in shallow)
}

test test_tree_supports_multiple_roots_and_rejects_flags { |ctx|
  let left = test.temp_dir(ctx, name: "tree-left")?
  let right = test.temp_dir(ctx, name: "tree-right")?
  fp"{left}/a".write("a")
  fp"{right}/b".write("b")
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- $left $right

  assert f"""{left}
`-- a
""" in output

  assert f"""
{right}
`-- b
""" in output

  let err = test.temp_path(ctx, name: "tree.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- -z $left 2> $err
  assert ! status.exited_with(0)
  assert err.read_text()? == "tree: invalid option -- 'z'\nTry 'tree --help' for more information.\n"
}

test test_tree_selects_and_describes_entries { |ctx|
  let root = test.temp_dir(ctx, name: "tree-options")?
  fp"{root}/d/e".mkdir()
  fp"{root}/d/e/c.md".write("3\n")
  fp"{root}/d/big".write("x".repeat(20000)?)
  fp"{root}/ig".mkdir()
  fp"{root}/ig/z.txt".write("")
  fp"{root}/run".write("1\n", mode: 0o750)
  fp"{root}/link".symlink(to: p"run")
  for case in [
    {args: ["-I", "ig|*.md", "."], out: ".\n|-- d\n|   |-- big\n|   `-- e\n|-- link -> run\n`-- run\n\n3 directories, 3 files\n"},
    {args: ["-P", "*.MD", "--ignore-case", "--prune"], out: ".\n`-- d\n    `-- e\n        `-- c.md\n\n3 directories, 1 file\n"},
    {args: ["-fi", "--noreport", "d"], out: "d\nd/big\nd/e\nd/e/c.md\n"},
    {args: ["-F", "-L", "1", "--noreport"], out: "./\n|-- d/\n|-- ig/\n|-- link -> run*\n`-- run*\n"},
    {args: ["--dirsfirst", "-r", "-L", "1", "--noreport"], out: ".\n|-- ig\n|-- d\n|-- run\n`-- link -> run\n"},
    {args: ["-d"], out: ".\n|-- d\n|   `-- e\n`-- ig\n\n4 directories\n"},
    {args: ["-h", "--noreport", "d/big"], out: "[ 20K]  d/big\n"},
    {args: ["-ps", "--noreport", "run"], out: "[-rwxr-x---           2]  run\n"},
    {args: ["--charset=utf-8", "d"], out: "d\n├── big\n└── e\n    └── c.md\n\n2 directories, 2 files\n"},
    {args: ["-A", "-L", "2", "--noreport", "."], out: ".\n├── d\n│\u{a0}\u{a0} ├── big\n│\u{a0}\u{a0} └── e\n├── ig\n│\u{a0}\u{a0} └── z.txt\n├── link -> run\n└── run\n"},
    {args: ["-J", "-s", "run", "ig"], out: "[\n  {\"type\":\"file\",\"name\":\"run\",\"size\":2},\n  {\"type\":\"directory\",\"name\":\"ig\",\"size\":IG,\"contents\":[\n    {\"type\":\"file\",\"name\":\"z.txt\",\"size\":0}\n  ]}\n,\n  {\"type\":\"report\",\"directories\":1,\"files\":2}\n]\n"},
    {args: ["--filelimit", "1", "ig", "d"], out: "ig\n`-- z.txt\nd  [2 entries exceeds filelimit, not opening dir]\n\n1 directory, 1 file\n"},
    {args: ["-Q", "--noreport", "--filesfirst", "-L", "1", "."], out: "\".\"\n|-- \"link\" -> \"run\"\n|-- \"run\"\n|-- \"d\"\n`-- \"ig\"\n"},
    {args: ["--si", "--noreport", "d/big"], out: "[ 20k]  d/big\n"},
    {args: ["-C", "-L", "1", "-I", "d", "--noreport"], out: "\x1b[01;34m.\x1b[0m\n|-- \x1b[01;34mig\x1b[0m\n|-- \x1b[01;36mlink\x1b[0m -> run\n`-- \x1b[01;32mrun\x1b[0m\n"},
  ] {
    let saved = test.temp_path(ctx, name: "tree.txt")
    let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/tree.xsh".display(), "--", @case.args]
    assert process.run(process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C"}, b"", saved))?.ok
    let listed = saved.read_text()?
    # A directory's own size is the file system's choice.
    let sized = case.out.replace("IG", with: f"{fs.stat(fp"{root}/ig")?.size}")
    assert listed == sized, f"{case.args.join(" ")}: {listed}"
  }

  let out = test.temp_path(ctx, name: "tree.out")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tree.xsh" -- fp"{root}/nosuch" > $out
  assert status.exited_with(2)
  assert "nosuch  [error opening dir]\n" in out.read_text()?
}
