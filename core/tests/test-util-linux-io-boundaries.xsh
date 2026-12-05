use support.fixture_links
use support.util_linux as ul
use support.uu

type OutputFailure = {termination: ul.Termination, stdout: Bytes, stderr: Bytes}

type CommandCase = {util: Str, args: List[Path], error_args: List[Path]}

pure termination_label(termination: ul.Termination) -> Str {
  match termination {
    ul.Signaled(number) => f"signal {number}"
    ul.Exited(status) => f"exit {status}"
  }
}

proc output_failure(s: uu.Scene, util: Str, args: List[Path], is_reference: Bool, output_stream: Str) [fs, process, env, error] -> Result[OutputFailure, Error] {
  assert output_stream in ["stdout", "stderr"]
  let vars = {LC_ALL: "C", TZ: "UTC"}
  let words = if is_reference {
    ul.reference_argv(s, util, args, vars:)?
  } else {
    uu.argv(s, util, args, vars:)?
  }
  let stdout = if output_stream == "stdout" { p"/dev/full" } else { uu.at(s, f".{util}-stdout") }
  let stderr = if output_stream == "stderr" { p"/dev/full" } else { uu.at(s, f".{util}-stderr") }
  let status = process.run(process.command_argv(
    words[0], words, s.root, vars, b"", stdout, stderr, timeout: 3s,
  ))?
  let stdout_bytes = if output_stream == "stderr" { stdout.read_bytes()? } else { b"" }
  let stderr_bytes = if output_stream == "stdout" { stderr.read_bytes()? } else { b"" }
  if output_stream == "stderr" { stdout.remove() }
  if output_stream == "stdout" { stderr.remove() }
  let termination = if status.signaled() {
    ul.Signaled(status.signal_number()?)
  } else {
    .Exited(status.exit_code()?)
  }
  Ok({termination: termination, stdout: stdout_bytes, stderr: stderr_bytes})
}

proc closed_reader(s: uu.Scene, util: Str, args: List[Path], is_reference: Bool, pipe_action: Str) [fs, process, env, net, error] -> Result[OutputFailure, Error] {
  let invocation = f"{pipe_action}-{if is_reference { "reference" } else { "candidate" }}"
  let stdout = uu.at(s, f".{util}-{invocation}-stdout-fifo")
  let ready = uu.at(s, f".{util}-{invocation}-ready-fifo")
  let release = uu.at(s, f".{util}-{invocation}-release-fifo")
  let stderr = uu.at(s, f".{util}-{invocation}-pipe-stderr")
  fs.mkfifo(stdout, 0o600)
  fs.mkfifo(ready, 0o600)
  fs.mkfifo(release, 0o600)
  let stdout_reader = unix.open_fd(stdout, write: false)?
  var stdout_reader_open = true
  defer { if stdout_reader_open { unix.close_fd(stdout_reader) } }
  let ready_channel = unix.open_fd(ready, write: true)?
  defer unix.close_fd(ready_channel)
  let release_channel = unix.open_fd(release, write: true)?
  defer unix.close_fd(release_channel)

  let wrapper = uu.at(s, "closed-reader.xsh")
  uu.write(s, "closed-reader.xsh",
    """
    let ready_fd = unix.open_fd(Path(args[0]), write: true)?
    defer unix.close_fd(ready_fd)
    let release_fd = unix.open_fd(Path(args[1]))?
    defer unix.close_fd(release_fd)
    assert unix.write_fd(ready_fd, b\"R\")? == 1
    let events = unix.poll_fd(release_fd, [\"readable\"], timeout_ms: 3000)?
    assert \"readable\" in events
    assert unix.read_fd(release_fd, 1)? == b\"R\"
    assert args[2] in [\"default\", \"ignore\"]
    let words = [Path(word) for word in args[3..]]
    process.set_signal_action(\"PIPE\", args[2])?
    unix.exec(process.command_argv(words[0], words))?

    """)

  let vars = {LC_ALL: "C", TZ: "UTC"}
  let command_words = if is_reference {
    ul.reference_argv(s, util, args, vars:)?
  } else {
    uu.argv(s, util, args, vars:)?
  }
  let wrapper_words = [s.ctx.xsh_bin, wrapper, ready, release, pipe_action as Path].extend(command_words)
  let plan = process.command_argv(
    s.ctx.xsh_bin,
    wrapper_words,
    s.root,
    vars,
    b"",
    stdout,
    stderr,
    timeout: 5s,
  )
  let child = spawn plan?
  defer child.cancel(signal: "TERM", kill_after: 1s)
  let ready_events = unix.poll_fd(ready_channel, ["readable"], timeout_ms: 3000)?
  assert "readable" in ready_events, f"{util} did not reach the close barrier"
  assert unix.read_fd(ready_channel, 1)? == b"R"
  unix.close_fd(stdout_reader)
  stdout_reader_open = false
  assert unix.write_fd(release_channel, b"R")? == 1
  guard let completed = process.wait_timeout([child], 3s)? else {
    return Err(error.failure(f"{util} did not finish after stdout closed"))
  }
  let stderr_bytes = stderr.read_bytes()?
  let termination = if completed.status.signaled() {
    ul.Signaled(completed.status.signal_number()?)
  } else {
    .Exited(completed.status.exit_code()?)
  }
  Ok({termination: termination, stdout: b"", stderr: stderr_bytes})
}

proc output_failure_mismatches(s: uu.Scene, util: Str, args: List[Path], output_stream: Str) [fs, process, env, error] -> Result[List[Str], Error] {
  let reference = output_failure(s, util, args, true, output_stream)?
  let candidate = output_failure(s, util, args, false, output_stream)?
  let mismatches: List[Str] = collect {
    if reference.termination == ul.Exited(0) {
      yield f"{util} {output_stream}: reference exited successfully"
    }

    if output_stream == "stderr" and ! reference.stdout.is_empty() {
      yield f"{util} stderr: reference unexpectedly wrote stdout {reference.stdout as Str}"
    }

    if candidate.termination != reference.termination {
      yield f"{util} {output_stream}: reference {termination_label(reference.termination)}; candidate {termination_label(candidate.termination)}"
    }

    if candidate.stdout != reference.stdout {
      yield f"{util} {output_stream}: stdout differs; reference={reference.stdout as Str}; candidate={candidate.stdout as Str}"
    }

    if candidate.stderr != reference.stderr {
      yield f"{util} {output_stream}: stderr differs; reference={reference.stderr as Str}; candidate={candidate.stderr as Str}"
    }
  }
  Ok(mismatches)
}

test test_util_linux_stdout_and_stderr_write_failures_match_reference { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let memory_root = uu.at(s, "memory")
  memory_root.mkdir()
  let source = fp"{ctx.core_dir}/tests/fixtures/util-linux/memory/sparse"
  let _ = fs.copy_tree(source, memory_root, overwrite: true, follow_symlinks: false)?
  fixture_links.create_fixture_links(source, memory_root)
  let commands: List[CommandCase] = [
    {util: "lslocks", args: [p"--list-columns"], error_args: [p"--output", p"NO_SUCH_COLUMN"]},
    {util: "lsipc", args: [p"--global"], error_args: [p"--time-format=invalid"]},
    {util: "lsmem", args: [p"--sysroot", memory_root], error_args: [p"--summary=invalid"]},
    {util: "mountpoint", args: [p"--show", p"/proc"], error_args: [p"--not-an-option"]},
    {util: "namei", args: [p"--", s.root], error_args: [p"-Z"]},
  ]
  let write_mismatches: List[Str] = collect {
    for command in commands {
      yield @output_failure_mismatches(s, command.util, command.args, "stdout")?
      yield @output_failure_mismatches(s, command.util, command.error_args, "stderr")?
    }
  }
  assert write_mismatches.is_empty(), write_mismatches.join("\n")
  for command in commands {
    let reference = ul.reference_paths(s, command.util, command.error_args, timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
    let candidate = uu.invoke_paths(s, command.util, command.error_args, timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
    ul.compare(reference, candidate)
    assert reference.status != 0 and reference.stdout.is_empty() and ! reference.stderr.is_empty(), command.util
  }
}

test test_util_linux_closed_reader_termination_matches_reference { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let memory_root = uu.at(s, "memory")
  memory_root.mkdir()
  let source = fp"{ctx.core_dir}/tests/fixtures/util-linux/memory/sparse"
  let _ = fs.copy_tree(source, memory_root, overwrite: true, follow_symlinks: false)?
  fixture_links.create_fixture_links(source, memory_root)
  let commands: List[CommandCase] = [
    {util: "lslocks", args: [p"--list-columns"], error_args: []},
    {util: "lsipc", args: [p"--global"], error_args: []},
    {util: "lsmem", args: [p"--sysroot", memory_root], error_args: []},
    {util: "mountpoint", args: [p"--show", p"/proc"], error_args: []},
    {util: "namei", args: [p"--", s.root], error_args: []},
  ]
  let mismatches: List[Str] = collect {
    for pipe_action in ["default", "ignore"] {
      for command in commands {
        let reference = closed_reader(s, command.util, command.args, true, pipe_action)?
        let candidate = closed_reader(s, command.util, command.args, false, pipe_action)?
        assert reference.termination != ul.Exited(0), f"{command.util} {pipe_action}"
        if reference.termination != candidate.termination {
          yield f"{command.util} {pipe_action}: reference {termination_label(reference.termination)} stderr={reference.stderr as Str}; candidate {termination_label(candidate.termination)} stderr={candidate.stderr as Str}"
        }

        if reference.stderr != candidate.stderr {
          yield f"{command.util} {pipe_action}: stderr differs: reference {reference.stderr as Str}; candidate {candidate.stderr as Str}"
        }
      }
    }
  }
  assert mismatches.is_empty(), mismatches.join("\n")
}

test test_util_linux_lsmem_preserves_raw_sysroot_argv { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  let s = uu.scene(ctx)?
  let memory_root = uu.at_bytes(s, b"memory-\xff")?
  memory_root.mkdir()
  let source = fp"{ctx.core_dir}/tests/fixtures/util-linux/memory/sparse"
  let _ = fs.copy_tree(source, memory_root, overwrite: true, follow_symlinks: false)?
  fixture_links.create_fixture_links(source, memory_root)
  let args = [p"--sysroot", memory_root]
  let reference = ul.reference_paths(s, "lsmem", args, timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
  let candidate = uu.invoke_paths(s, "lsmem", args, timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
  ul.compare(reference, candidate)
}

test test_util_linux_lsipc_preserves_raw_option_error_bytes { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  let s = uu.scene(ctx)?
  let option = b"--time-format=\xff" as Path
  let reference = ul.reference_paths(s, "lsipc", [option], timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
  let candidate = uu.invoke_paths(s, "lsipc", [option], timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
  ul.compare(reference, candidate)
  assert reference.status != 0
  assert reference.stdout.is_empty()
  assert ! reference.stderr.is_empty()
}

test test_namei_loop_diagnostic_precedes_stdout_write_error { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }
  let s = uu.scene(ctx)?
  uu.symlink(s, "loop1", "loop1")
  let reference = output_failure(s, "namei", [p"loop1"], true, "stdout")?
  let candidate = output_failure(s, "namei", [p"loop1"], false, "stdout")?
  assert reference.termination == ul.Exited(1)
  assert reference.stderr == b"namei: loop1: exceeded limit of symlinks\nnamei: write error\n"
  assert reference == candidate
}

test test_namei_loop_closed_stdout_pipe { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  let s = uu.scene(ctx)?
  uu.symlink(s, "loop1", "loop1")
  for action in ["default", "ignore"] {
    let reference = closed_reader(s, "namei", [p"loop1"], true, action)?
    let candidate = closed_reader(s, "namei", [p"loop1"], false, action)?
    if action == "default" {
      assert reference.termination == ul.Signaled(13) and reference.stderr == b""
    } else {
      assert reference.termination == ul.Exited(1)
      assert reference.stderr == b"namei: loop1: exceeded limit of symlinks\nnamei: write error\n"
    }
    assert reference == candidate
  }
}
