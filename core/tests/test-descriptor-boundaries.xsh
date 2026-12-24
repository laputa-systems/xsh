type Captured = {code: Int, stdout: Bytes, stderr: Bytes}

proc descriptor_child(
  ctx: TestContext,
  root: Path,
  cwd: Path,
  argv: List[Path],
  umask: Int? = null,
) -> Result[Captured] {
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let fixture = fp"{ctx.core_dir}/tests/support/descriptor_boundary.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, fixture, p"--"].extend(argv), cwd,
    {LC_ALL: "C"}, p"/dev/null", out, err, timeout: 5s)
  let status = if let mask = umask { process.run(plan, umask: mask)? } else { process.run(plan)? }
  Ok({code: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_bytes()?})
}

test descriptor_exact_create_mode_leaves_existing_file_permissions_alone { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("child-only process umask requires Linux")
    return
  }
  let root = test.temp_dir(ctx, name: "descriptor-mode")?
  let existing = fp"{root}/existing"
  existing.write(b"prefix", mode: 0o660)
  assert fs.stat(existing)?.mode.bit_and(0o7777) == 0o660
  let result = descriptor_child(ctx, root, root, [p"mode"], umask: 0o600)?
  assert result.code == 0, result.stderr as Str
  for row in [
    {name: "new", mode: 0o600},
    {name: "existing", mode: 0o660},
    {name: "ordinary", mode: 0o066},
  ] {
    assert fs.stat(fp"{root}/{row.name}")?.mode.bit_and(0o7777) == row.mode, row.name
  }
  assert fp"{root}/new".read_bytes()? == b"new"
  assert existing.read_bytes()? == b"prefixsuffix"
}

test descriptor_saved_fd_closes_on_exec_but_explicit_inheritance_survives { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("Linux /proc/self/fd is required")
    return
  }
  let root = test.temp_dir(ctx, name: "descriptor-exec")?
  let fixture = fp"{ctx.core_dir}/tests/support/descriptor_boundary.xsh"
  let result = descriptor_child(ctx, root, root, [p"save", ctx.xsh_bin, fixture], umask: 0o022)?
  assert result.code == 0, result.stderr as Str
  assert result.stderr == b"saved"
}

proc cp_from_deleted_cwd(ctx: TestContext, existing: Bool) {
  let root = test.temp_dir(ctx, name: "cp-deleted-cwd")?
  let removed = fp"{root}/deleted-cwd"
  let source = fp"{root}/src"
  let target = fp"{root}/dst"
  fp"{source}/sub".mkdir()
  fp"{source}/sub/file".write(b"contents")
  removed.mkdir()
  target.mkdir() when existing
  let flags = [p"-Ra", p"--no-preserve=ownership", source, target]
  var reference = null
  for entry in env.entries()? {
    reference = entry.value as Path when entry.name == b"XSH_CORE_COMPAT_REFERENCE_DIR"
  }
  let argv = if let directory = reference {
    let tool = if directory.bytes() == b"" { p"cp" } else { fp"{directory}/cp" }
    [tool, p"cp"].extend(flags)
  } else {
    [ctx.xsh_bin, ctx.xsh_bin, fp"{ctx.core_dir}/cp.xsh", p"--"].extend(flags)
  }
  let result = descriptor_child(ctx, root, removed, [p"deleted-cwd", removed].extend(argv))?
  assert result.code == 0, result.stderr as Str
  let relative = if existing { "src/sub/file" } else { "sub/file" }
  assert fp"{target}/{relative}".read_bytes()? == b"contents"
}

# origin: uutils test_cp::test_cp_absolute_paths_from_deleted_cwd::case_1_existing_target
test cp_absolute_paths_from_deleted_cwd_with_existing_target { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("Linux /proc/self/cwd is required")
    return
  }
  cp_from_deleted_cwd(ctx, true)
}

# origin: uutils test_cp::test_cp_absolute_paths_from_deleted_cwd::case_2_new_target
test cp_absolute_paths_from_deleted_cwd_with_new_target { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("Linux /proc/self/cwd is required")
    return
  }
  cp_from_deleted_cwd(ctx, false)
}


# The original two boundary tests use child-only RLIMIT_NOFILE before exec.
# Keep the same limits and applet arguments, without changing the native
# runner's resource limit or relying on a shell/high-FD test shim.
proc descriptor_limited_applet(ctx: TestContext, root: Path, util: Str, args: List[Path], limit: Int) -> Result[Captured] {
  let launcher = fp"{root}/limit.xsh"
  launcher.write(r"""proc main(...words: List[Bytes]) {
  let limit = """ + f"{limit}" + r"""
  process.set_rlimit("nofile", soft: limit, hard: limit)
  let applied = process.rlimit("nofile")?
  assert applied.soft == limit and applied.hard == limit
  let command = [word as Path for word in words]
  unix.exec(process.command_argv(command[0], command))
}
""")
  var reference = null
  for entry in env.entries()? {
    reference = entry.value as Path when entry.name == b"XSH_CORE_COMPAT_REFERENCE_DIR"
  }
  let argv = if let directory = reference {
    let tool = if directory.bytes() == b"" { fp"{util}" } else { fp"{directory}/{util}" }
    [tool].extend(args)
  } else {
    [ctx.xsh_bin, fp"{ctx.core_dir}/{util}.xsh", p"--"].extend(args)
  }
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, launcher, p"--"].extend(argv), root,
    {LC_ALL: "C"}, p"/dev/null", out, err, timeout: 10s)
  let status = process.run(plan)?
  {code: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_bytes()?}
}

# origin: uutils test_cat::test_closes_file_descriptors
test test_cat_closes_file_descriptors_under_limit { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the original cat descriptor-budget fixture requires Linux")
    return
  }
  let root = test.temp_dir(ctx, name: "cat-fd-limit")?
  let content = b"abcde\nfghij\nklmno\npqrst\nuvwxyz\n"
  fp"{root}/alpha.txt".write(content)
  let result = descriptor_limited_applet(ctx, root, "cat", [p"alpha.txt" for _ in range(5)], 9)?
  assert result.code == 0, result.stderr as Str
  assert result.stdout == bytes.concat([content for _ in range(5)])
}

# origin: uutils test_cp::test_closes_file_descriptors
test test_cp_closes_file_descriptors_under_limit { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the original cp descriptor-budget fixture requires Linux procfs")
    return
  }
  let root = test.temp_dir(ctx, name: "cp-fd-limit")?
  let source = fp"{root}/dir_with_10_files"
  let target = fp"{root}/dir_with_10_files_new"
  source.mkdir()
  for number in range(10) {
    fp"{source}/{number}".write(b"")
  }
  # Match the original budget: the parent's current descriptor count,
  # including the enumeration directory, plus nine copy descriptors.
  let limit = (fs.children(p"/proc/self/fd")? |> count()) + 9
  let result = descriptor_limited_applet(ctx, root, "cp", [p"-r", p"--reflink=auto", p"dir_with_10_files/", p"dir_with_10_files_new/"], limit)?
  assert result.code == 0, result.stderr as Str
  assert (fs.children(target)? |> count()) == 10
  for number in range(10) {
    assert fp"{target}/{number}".read_bytes()? == b""
  }
}
