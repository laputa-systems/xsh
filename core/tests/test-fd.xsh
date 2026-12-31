test test_fd_prune_respects_selected_kind_and_depth { |ctx|
  let root = test.temp_dir(ctx, name: "fd-selection")?
  let cli = fp"{ctx.core_dir}/fd.xsh"
  fp"{root}/match/match".mkdir()
  fp"{root}/match/match/match.txt".write("inner")
  fp"{root}/other/match".mkdir()
  fp"{root}/match.txt".write("outer")
  let files = run.text ${ctx.xsh_bin} $cli -- --prune -j 1 -t f -e txt match $root
  assert files == f"{root}/match.txt\n{root}/match/match/match.txt\n" or files == f"{root}/match/match/match.txt\n{root}/match.txt\n"
  let dirs = run.bytes ${ctx.xsh_bin} $cli -- --prune -t d -d 1 -0 match $root
  assert dirs == bytes.concat([root.bytes(), b"/match/\0"])
  let empty = run.bytes ${ctx.xsh_bin} $cli -- -d 0 match $root
  assert empty == b""
  let invalid = run.capture --text ${ctx.xsh_bin} $cli -- -t unknown match $root
  assert !invalid.status.ok and invalid.stdout == ""
  let zero = run.capture --text ${ctx.xsh_bin} $cli -- -j 0 match $root
  assert !zero.status.ok and zero.stdout == ""
}

test test_fd_hidden_alias_file_selection_keeps_non_vcs_ignores { |ctx|
  let root = test.temp_dir(ctx, name: "fd-hidden-files")?
  fp"{root}/.git".mkdir()
  fp"{root}/.git/target".write("metadata")
  fp"{root}/.gitignore".write("vcs/\n")
  fp"{root}/.ignore".write("ignored/\n")
  fp"{root}/.fdignore".write("private/\n")
  for dir in ["vcs", "ignored", "private", "target", ".hidden"] { fp"{root}/{dir}".mkdir() }
  for dir in ["vcs", "ignored", "private", "target", ".hidden"] { fp"{root}/{dir}/target".write("data") }
  let cli = fp"{ctx.core_dir}/fd.xsh"
  let got = run.capture --bytes ${ctx.xsh_bin} $cli -- --prune --no-ignore-vcs -H -E ".git/" -t f -0 target $root
  assert got.status.exit_code()? == 0, got.stderr.decode_lossy()
  assert got.stdout == bytes.concat([fp"{root}/.hidden/target".bytes(), b"\0", fp"{root}/target/target".bytes(), b"\0", fp"{root}/vcs/target".bytes(), b"\0"])
  let absent = run.capture --bytes ${ctx.xsh_bin} $cli -- --prune --no-ignore-vcs -H -E ".git/" -t f absent $root
  assert absent.status.exit_code()? == 0 and absent.stdout == b""
  let visible = run.capture --bytes ${ctx.xsh_bin} $cli -- --prune --no-ignore-vcs -E ".git/" -t f -0 target $root
  assert visible.status.exit_code()? == 0
  assert visible.stdout == bytes.concat([fp"{root}/target/target".bytes(), b"\0", fp"{root}/vcs/target".bytes(), b"\0"])
  let invalid = run.capture --bytes ${ctx.xsh_bin} $cli -- --prune --no-ignore-vcs -E "/" -t f target $root
  assert !invalid.status.ok and invalid.stdout == b""
  let missing = run.capture --bytes ${ctx.xsh_bin} $cli -- --prune --no-ignore-vcs -t f target fp"{root}/missing"
  assert !missing.status.ok and missing.stdout == b""
}

test test_fd_no_ignore_vcs_skips_unreadable_children { |ctx|
  if unix.id()?.euid == 0 { test.skip("requires an unprivileged user for directory permissions") }
  let root = test.temp_dir(ctx, name: "fd-unreadable")?
  let locked = root / "locked"
  locked.mkdir()
  fp"{root}/target".write("data")
  locked.chmod(0o000)
  defer { locked.chmod(0o700) }
  let got = run.capture --bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune --no-ignore-vcs -H -E ".git/" -t f target $root
  assert got.status.exit_code()? == 0 and got.stderr == b""
  assert got.stdout == bytes.from_text(f"{root}/target\n")
}

test test_fd_glob_matches_the_complete_raw_basename { |ctx|
  let root = test.temp_dir(ctx, name: "fd-globs")?
  let raw = bytes.concat([root.bytes(), b"/a-\xff-b3.TXT"]) as Path
  let written = raw.write("raw")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  fp"{root}/a-x-b3.txt.tmp".write("extra suffix")
  fp"{root}/a-x-b5.txt".write("out of range")
  fp"{root}/a-x-b2.txt".write("excluded")
  let cli = fp"{ctx.core_dir}/fd.xsh"
  let output = run.bytes ${ctx.xsh_bin} $cli -- -g -0 -E "*-b2.*" "a-?-b[1-4].txt" $root
  assert output == bytes.concat([raw.bytes(), b"\0"])
  let multiple = run.bytes ${ctx.xsh_bin} $cli -- -g -0 -s "a*x*b5.txt" $root
  assert multiple == bytes.concat([root.bytes(), b"/a-x-b5.txt\0"])
}

test test_fd_preserves_root_raw_bytes_and_directory_separator { |ctx|
  let root = test.temp_dir(ctx, name: "fd-paths")?
  let folder = fp"{root}/child"
  folder.mkdir()
  let raw = bytes.concat([folder.bytes(), b"/file-\xff\n"]) as Path
  let written = raw.write("raw")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  let output = run.bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- -H -I -0 "" $root
  assert output == bytes.concat([folder.bytes(), b"/\0", raw.bytes(), b"\0"])
}

test test_fd_pruned_glob_stops_at_a_matching_directory { |ctx|
  let root = test.temp_dir(ctx, name: "fd-pruned")?
  fp"{root}/src/Cache/inner/Cache".mkdir()
  fp"{root}/.nested".mkdir()
  fp"{root}/.nested/Cache".write("cache")
  let output = run.bytes ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune --print0 -H -I -g Cache $root
  assert output == bytes.from_text(f"{root}/.nested/Cache\0{root}/src/Cache/\0")
  let all = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune -H -I -g "*" $root
  assert all == f"{root}/.nested/\n{root}/src/\n"
  let unsupported = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune -H -I -i -g CACHE $root
  assert !unsupported.status.ok
  assert "case-sensitive glob" in unsupported.stderr
  assert unsupported.stdout == ""
}

test test_fd_interactive_aliases_prune_after_ignore_rules { |ctx|
  let root = test.temp_dir(ctx, name: "fd-aliases")?
  fp"{root}/.git".mkdir()
  fp"{root}/.git/target".write("metadata")
  fp"{root}/Target/target".mkdir()
  fp"{root}/hidden".mkdir()
  fp"{root}/nested".mkdir()
  fp"{root}/private".mkdir()
  fp"{root}/hidden/.target".write("hidden")
  fp"{root}/.gitignore".write("vcs/\n")
  fp"{root}/vcs/target".mkdir()
  fp"{root}/nested/.ignore".write("target\n")
  fp"{root}/nested/target".write("ignored")
  fp"{root}/.fdignore".write("private/\n")
  fp"{root}/private/target".mkdir()
  let normal = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune target $root
  assert normal == f"{root}/Target/\n"
  let hidden = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- --prune --no-ignore-vcs -H -E ".git/" target $root
  assert hidden == f"{root}/Target/\n{root}/hidden/.target\n{root}/vcs/target/\n"
}

test test_fd_nul_keeps_the_implicit_dot_prefix { |ctx|
  let root = test.temp_dir(ctx, name: "fd-nul")?
  let cli = fp"{ctx.core_dir}/fd.xsh"
  fp"{root}/-option".write("file")
  fp"{root}/nested".mkdir()
  let raw = bytes.concat([root.bytes(), b"/nested/\xff.txt"]) as Path
  let written = raw.write("raw")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  cd (root) {
    let plain = run.bytes ${ctx.xsh_bin} $cli -- option
    assert plain == b"./-option\n"
    let nul = run.bytes ${ctx.xsh_bin} $cli -- -0 option
    assert nul == b"./-option\0"
    let pruned = run.bytes ${ctx.xsh_bin} $cli -- --prune --print0 -t d nested
    assert pruned == b"./nested/\0"
    let implicit = run.bytes ${ctx.xsh_bin} $cli -- -g -0 "?.txt"
    assert implicit == b"./nested/\xff.txt\0"
    let lines = run.bytes ${ctx.xsh_bin} $cli -- -g "?.txt"
    assert lines == b"nested/\xff.txt\n"
    let explicit = run.bytes ${ctx.xsh_bin} $cli -- -g -0 "?.txt" nested
    assert explicit == b"nested/\xff.txt\0"
    let absolute = run.bytes ${ctx.xsh_bin} $cli -- -g -0 -a "?.txt"
    assert absolute == bytes.concat([raw.bytes(), b"\0"])
  }
}

test test_fd_relative_root_depth_case_and_ignore { |ctx|
  let root = test.temp_dir(ctx, name: "fd-depth")?
  fp"{root}/src/deep".mkdir()
  fp"{root}/src/.ignore".write("omit.txt\n")
  for name in ["Note.TXT", "omit.txt", "deep/Note.txt"] {
    fp"{root}/src/{name}".write("content")
  }
  cd (root) {
    let observed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- -e txt -d 1 note src
    assert observed == "src/Note.TXT\n"
    let omitted = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- omit src
    assert omitted == ""
    let included = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- -I omit src
    assert included == "src/omit.txt\n"
    let implicit = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fd.xsh" -- -s Note
    assert implicit == "src/Note.TXT\nsrc/deep/Note.txt\n"
  }
}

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
