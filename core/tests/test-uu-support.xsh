use support.requires
use support.uu

# The applet reports which of its capability sets hold CAP_SYS_TIME (25). As
# root an exec can also restore it from the bounding set, so that counts too.
const CLOCK_PROBE = """let state = linux.privileges()?
let root = unix.id()?.euid == 0
print f"effective={25 in state.effective} permitted={25 in state.permitted} inheritable={25 in state.inheritable} ambient={25 in state.ambient} root_bounding={root and 25 in state.bounding}"
"""
const CLOCK_DENIED = "effective=false permitted=false inheritable=false ambient=false root_bounding=false\n"

test test_uu_support_append_creates_and_preserves_exact_bytes { |ctx|
  let s = uu.scene(ctx)?
  uu.append(s, "created", "é\0\n")
  assert uu.at(s, "created").read_bytes()? == bytes.from_text("é\0\n")
  uu.write_bytes(s, "binary", b"\xff\0prefix")
  let file = uu.at(s, "binary")
  let before = fs.stat(file)?
  let reader = unix.open_fd(file)?
  defer unix.close_fd(reader)
  assert unix.read_fd(reader, 2)? == b"\xff\0"
  uu.append(s, "binary", "é\0\n")
  assert fs.stat(file)?.ino == before.ino
  assert unix.read_fd(reader, 100)? == bytes.concat([b"prefix", bytes.from_text("é\0\n")])
  assert file.read_bytes()? == bytes.concat([b"\xff\0prefix", bytes.from_text("é\0\n")])
}

test test_uu_support_append_only_requires_write_permission { |ctx|
  if unix.id()?.uid == 0 { test.skip("write-only permissions require an unprivileged runner") }
  let s = uu.scene(ctx)?
  uu.write(s, "write-only", "prefix")
  let file = uu.at(s, "write-only")
  file.chmod(0o200)
  defer file.chmod(0o600)
  uu.append(s, "write-only", "suffix")
  file.chmod(0o600)
  assert file.read_bytes()? == b"prefixsuffix"
}

test test_uu_support_standalone_usage_name { |ctx|
  let s = uu.scene(ctx)?
  let r = uu.invoke(s, "basename", [])?
  uu.fails_with_code(r, 1)
  uu.stderr_only(r, "basename: missing operand\nTry 'basename --help' for more information.\n")
}

test test_uu_support_directory_stdin { |ctx|
  let s = uu.scene(ctx)?
  let r = uu.invoke_from_path(s, "tr", ["1", "1"], s.root)?
  uu.fails_with_code(r, 1)
  uu.stderr_contains(r, "tr: read error: Is a directory")
}

test test_uu_support_non_utf8_argv { |ctx|
  requires.raw_filenames(ctx)
  let s = uu.scene(ctx)?
  let name = b"file\xff" as Path
  let file = uu.at_bytes(s, b"file\xff")?
  file.write(b"data\xff")
  let r = uu.invoke_paths(s, "cat", [name])?
  uu.succeeds(r)
  uu.stdout_only_bytes(r, b"data\xff")
}

test test_uu_support_redirected_stdout { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "out", "first\n")
  let r = uu.invoke(s, "cat", [], stdin: b"second\n",
    stdout: uu.at(s, "out"), stdout_append: true)?
  uu.succeeds(r)
  uu.no_output(r)
  uu.file_is(s, "out", "first\nsecond\n")
}


test test_uu_support_text_assertions_reject_invalid_utf8 { |ctx|
  for assertion in [
    "uu.stdout_is(r, \"(non-UTF-8 output)\")",
    "uu.stderr_is(r, \"(non-UTF-8 output)\")",
    "uu.stdout_contains(r, \"output\")",
    "uu.stderr_contains(r, \"output\")",
    "uu.stdout_str_starts_with(r, \"(non-UTF\")",
  ] {
    let checked = test.run_script(ctx,
      "use support.uu as uu\nlet r: uu.Ran = {util: \"probe\", args: [], status: 0, stdout: b\"\\xff\", stderr: b\"\\xff\"}\n" + assertion + "\n",
      env: {XSH_MODULE_PATH: fp"{ctx.core_dir}/tests"})?
    assert ! checked.success, f"invalid UTF-8 passed {assertion}"
    assert "AssertionError" in checked.stderr, checked.stderr
  }
}

test test_uu_support_file_text_assertion_rejects_invalid_utf8 { |ctx|
  let s = uu.scene(ctx)?
  uu.write_bytes(s, "invalid", b"\xff")
  let checked = test.run_script(ctx,
    "use support.uu as uu\nlet root = Path(args[0])\nlet context: TestContext = {name: \"assertion probe\", file: root, temp_root: root, core_dir: root, xsh_bin: root}\nlet s: uu.Scene = {ctx: context, root: root}\nuu.file_is(s, \"invalid\", \"(non-UTF-8 output)\")\n",
    args: [s.root], env: {XSH_MODULE_PATH: fp"{ctx.core_dir}/tests"})?
  assert ! checked.success
  assert "AssertionError" in checked.stderr, checked.stderr
}

test test_uu_support_clears_environment_and_preserves_defaults { |ctx|
  let s = uu.scene(ctx)?
  let r = uu.invoke(s, "printenv", [])?
  uu.succeeds(r)
  uu.stdout_contains(r, "LC_ALL=C\n")
  uu.stdout_contains(r, "TZ=UTC\n")
  assert "HOME=" not in r.stdout as Str
  assert "TMPDIR=" not in r.stdout as Str
  for line in r.stdout.utf8()?.split("\n") {
    if line != "" {
      let name = line.split("=")[0]
      let allowed = ["LC_ALL", "TZ", "PATH", "LD_PRELOAD", "LLVM_PROFILE_FILE"]
      assert name in allowed or (system.uname()?.sysname == "Darwin" and name == "__CF_USER_TEXT_ENCODING")
    }
  }
  let inherited_path = uu.invoke(s, "printenv", ["PATH"])?
  uu.succeeds(inherited_path)
  uu.stdout_only_bytes(inherited_path, bytes.concat([bytes.from_text(env.get("PATH")?), b"\n"]))
  let custom = uu.invoke(s, "printenv", ["LC_ALL", "TZ", "UU_CUSTOM"], vars: {UU_CUSTOM: "override"})?
  uu.succeeds(custom)
  uu.stdout_only_bytes(custom, b"C\nUTC\noverride\n")
  let overridden = uu.invoke(s, "printenv", ["LC_ALL", "TZ", "PATH"],
    vars: {LC_ALL: "POSIX", TZ: "GMT", PATH: "/caller/path"})?
  uu.succeeds(overridden)
  uu.stdout_only(overridden, "POSIX\nGMT\n/caller/path\n")
}


test test_uu_support_path_stdin_redirected_streams { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "input", "second\n")
  uu.write(s, "out", "first\n")
  uu.write(s, "err", "prior error\n")
  let r = uu.invoke_from_path(s, "cat", [], uu.at(s, "input"),
    stdout: uu.at(s, "out"), stderr: uu.at(s, "err"),
    stdout_append: true, stderr_append: true)?
  uu.succeeds(r)
  uu.no_output(r)
  uu.file_is(s, "out", "first\nsecond\n")
  uu.file_is(s, "err", "prior error\n")
}

test test_uu_support_same_input_append_output { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "file", "content")
  let file = uu.at(s, "file")
  let r = uu.invoke_from_path(s, "cat", [], file, stdout: file, stdout_append: true)?
  uu.fails(r)
  uu.no_stdout(r)
  uu.stderr_contains(r, "input file is output file")
  uu.file_is(s, "file", "content")
}


test test_uu_support_preserves_leading_double_dash { |ctx|
  let s = uu.scene(ctx)?
  uu.stdout_only(uu.invoke(s, "echo", ["--", "-n", "text"])?, "-- -n text\n")
  uu.stdout_only(uu.invoke_paths(s, "echo", [p"--", p"-n", p"text"])?, "-- -n text\n")
  uu.write(s, "input", "ignored")
  uu.stdout_only(uu.invoke_from_path(s, "echo", ["--", "-n", "text"], uu.at(s, "input"))?, "-- -n text\n")
}


test test_uu_support_timeout_bounds_every_launch_shape { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "input", "")
  for result in [
    uu.invoke(s, "sleep", ["1"], timeout: 50ms),
    uu.invoke_paths(s, "sleep", [p"1"], timeout: 50ms),
    uu.invoke_from_path(s, "sleep", ["1"], uu.at(s, "input"), timeout: 50ms),
  ] {
    assert result is Err(is Timeout), "applet must stop at its deadline"
  }
  uu.succeeds(uu.invoke(s, "sleep", ["0.01"])?)
}

test test_uu_support_command_preserves_parallel_input_and_append_output { |ctx|
  let s = uu.scene(ctx)?
  let output = uu.at(s, "output")
  output.write("")
  let children = collect {
    for index in range(3) {
      let plan = uu.command(s, "cat", [], stdin: bytes.from_text(f"child-{index}\n"),
        stdout: output, stderr: uu.at(s, f"stderr-{index}"), stdout_append: true, timeout: 2s)?
      yield spawn plan?
    }
  }
  for child in children { assert (wait child?).exited_with(0) }
  let lines = [line for line in output.read_text()?.split("\n") if line != ""] |> sort
  assert lines == ["child-0", "child-1", "child-2"]
  for index in range(3) { uu.file_is(s, f"stderr-{index}", "") }
}


test test_uu_support_child_umask_preserves_runner_and_launch_contract { |ctx|
  let s = uu.scene(ctx)?
  let original = fs.umask()?
  for mask in [0o000, 0o022, 0o077, 0o160, 119] {
    let name = f"masked-{mask}"
    uu.succeeds(uu.invoke(s, "mkdir", [name], umask: mask)?)
    assert uu.mode(s, name)? == 0o777.clear_bits(mask)
    assert fs.umask()? == original
  }
  uu.succeeds(uu.invoke(s, "mkdir", ["default"])?)
  assert uu.mode(s, "default")? == 0o777.clear_bits(original)
  let usage = uu.invoke(s, "basename", [], umask: 0o077)?
  uu.fails(usage)
  uu.stderr_contains(usage, "Try 'basename --help' for more information.")
  let overridden = uu.invoke(s, "printenv", ["LC_ALL", "TZ", "UU_CHILD"],
    vars: {LC_ALL: "POSIX", UU_CHILD: "preserved"}, umask: 0o077)?
  uu.stdout_only(overridden, "POSIX\nUTC\npreserved\n")
  let environment = uu.invoke(s, "printenv", [], umask: 0o077)?
  uu.succeeds(environment)
  for line in environment.stdout.utf8()?.split("\n") {
    if line != "" {
      let name = line.split("=")[0]
      let allowed = ["LC_ALL", "TZ", "PATH", "LD_PRELOAD", "LLVM_PROFILE_FILE"]
      assert name in allowed or (system.uname()?.sysname == "Darwin" and name == "__CF_USER_TEXT_ENCODING")
    }
  }
}

test test_uu_support_child_umask_applies_to_path_and_parallel_commands { |ctx|
  let s = uu.scene(ctx)?
  let raw = b"raw\xff" as Path
  uu.stdout_only_bytes(uu.invoke_paths(s, "echo", [raw], umask: 0o077)?, b"raw\xff\n")
  uu.succeeds(uu.invoke_paths(s, "mkdir", [p"from-path"], umask: 0o077)?)
  assert uu.mode(s, "from-path")? == 0o700
  uu.write(s, "input", "")
  uu.succeeds(uu.invoke_from_path(s, "mkdir", ["from-input"], uu.at(s, "input"), umask: 0o027)?)
  assert uu.mode(s, "from-input")? == 0o750
  let children = collect {
    for index in range(3) {
      let plan = uu.command(s, "mkdir", [f"parallel-{index}"], umask: 0o022,
        stdout: uu.at(s, f"stdout-{index}"), stderr: uu.at(s, f"stderr-{index}"))?
      yield spawn plan?
    }
  }
  for child in children { assert (wait child?).exited_with(0) }
  for index in range(3) { assert uu.mode(s, f"parallel-{index}")? == 0o755 }
}


test test_uu_support_child_umask_rejects_non_permission_bits { |ctx|
  let s = uu.scene(ctx)?
  for mask in [-1, 512] {
    let checked = test.run_script(ctx,
      "use support.uu as uu\nlet root = Path(args[0])\nlet context: TestContext = {name: \"mask probe\", file: root, temp_root: root, core_dir: root, xsh_bin: root}\nlet s: uu.Scene = {ctx: context, root: root}\nlet _ = uu.command(s, \"mkdir\", [\"rejected\"], umask: " + f"{mask}" + ")?\n",
      args: [s.root], env: {XSH_MODULE_PATH: fp"{ctx.core_dir}/tests"})?
    assert ! checked.success
    assert "umask must contain only permission bits" in checked.stderr, checked.stderr
  }
  assert ! uu.exists(s, "rejected")?
}


test test_uu_support_argv_shell_wrapper_preserves_launch_contract { |ctx|
  let s = uu.scene(ctx)?
  let output = uu.at(s, "wrapped-output")
  let error = uu.at(s, "wrapped-error")
  let vars = {LC_ALL: "POSIX", UU_WRAPPED: "preserved"}
  let words = uu.argv(s, "printenv", [p"LC_ALL", p"TZ", p"UU_WRAPPED"], vars, umask: 0o077)?
  let wrapper = [p"/bin/sh", p"-c", r"""exec "$@"; """ as Path, p"uu-wrapper"].extend(words)
  let status = process.run(process.command_argv(p"/bin/sh", wrapper, s.root, vars,
    stdout: output, stderr: error, timeout: 2s))?
  assert status.exited_with(0)
  assert output.read_bytes()? == b"POSIX\nUTC\npreserved\n"
  assert error.read_bytes()? == b""
  let raw = b"raw\xff" as Path
  let echo = [p"/bin/sh", p"-c", r"""exec "$@"; """ as Path, p"uu-wrapper"]
    .extend(uu.argv(s, "echo", [p"--", raw])?)
  assert process.run(process.command_argv(p"/bin/sh", echo, s.root,
    stdout: output, stderr: error, timeout: 2s))?.exited_with(0)
  assert output.read_bytes()? == b"-- raw\xff\n"
  let mkdir = [p"/bin/sh", p"-c", r"""exec "$@"; """ as Path, p"uu-wrapper"]
    .extend(uu.argv(s, "mkdir", [p"wrapped-directory"], umask: 0o077)?)
  assert process.run(process.command_argv(p"/bin/sh", mkdir, s.root,
    stdout: output, stderr: error, timeout: 2s))?.exited_with(0)
  assert uu.mode(s, "wrapped-directory")? == 0o700
}


test test_uu_support_dir_alias_preserves_name_and_defaults { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "a b", "")
  uu.write(s, "c", "")
  uu.stdout_only(uu.invoke(s, "dir", [])?, "a\\ b  c\n")
  let invalid = uu.invoke(s, "dir", ["-/"])?
  uu.fails_with_code(invalid, 2)
  uu.stderr_only(invalid, "dir: invalid option -- '/'\nTry 'dir --help' for more information.\n")
}

test test_uu_support_bracket_alias_requires_closing_operand { |ctx|
  let s = uu.scene(ctx)?
  let valid = uu.invoke(s, "[", ["value", "]"])?
  uu.succeeds(valid)
  uu.no_output(valid)
  let missing = uu.invoke_paths(s, "[", [p"value"])?
  uu.fails_with_code(missing, 2)
  uu.stderr_only(missing, "[: missing ']'\n")
}

test test_uu_support_unknown_applet_remains_missing { |ctx|
  let s = uu.scene(ctx)?
  let result = uu.invoke(s, "uu-no-such-applet", [])?
  uu.fails(result)
  uu.stderr_contains(result, "uu-no-such-applet.xsh")
}

# A scene whose core directory holds only a copy of the launcher and the
# CLOCK_PROBE applet.
proc clock_probe_scene(ctx: TestContext) [fs, error] -> Result[uu.Scene, Error] {
  let s = uu.scene(ctx)?
  s.root.chmod(0o755)
  uu.mkdir(s, "tests/support")
  fp"{s.ctx.core_dir}/tests/support/uu-launch.xsh".copy(to: uu.at(s, "tests/support/uu-launch.xsh"))
  uu.write(s, "clock-probe.xsh", CLOCK_PROBE)
  Ok(uu.Scene({...ctx, core_dir: s.root}, s.root))
}

# A runner with CAP_SYS_TIME, such as root on a VM, must not pass it to an
# applet: the transcribed `date --set` cases would then move the host clock.
test test_uu_support_applets_cannot_set_the_system_clock { |ctx|
  requires.linux_kernel("capability sets are a Linux facility")
  let s = clock_probe_scene(ctx)?
  let r = uu.invoke(s, "clock-probe", [])?
  uu.succeeds(r)
  uu.stdout_only(r, CLOCK_DENIED)
}

# Root of a new user namespace holds every capability there, CAP_SYS_TIME
# included, so this checks the launcher's removal from any runner.
test test_uu_support_applets_cannot_set_the_system_clock_as_namespace_root { |ctx|
  requires.linux_kernel("capability sets are a Linux facility")
  let s = clock_probe_scene(ctx)?
  let out = uu.at(s, ".probe-stdout")
  let err = uu.at(s, ".probe-stderr")
  let argv = uu.argv(s, "clock-probe", [])?
  let plan = process.command_argv(s.ctx.xsh_bin, argv, s.root, {}, b"", out, err, timeout: 60s)
  match linux.run_in_namespaces(plan, unshare: ["user"], map_root_user: true) {
    Ok(status) => {
      assert status.shell_code()? == 0, err.read_text()?
      assert out.read_text()? == CLOCK_DENIED, out.read_text()?
    }
    Err(failure) => test.skip(f"the kernel refuses a private user namespace: {failure.message}")
  }
}
