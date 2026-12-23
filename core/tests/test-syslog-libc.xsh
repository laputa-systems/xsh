type Scene = {log: Str, err: Str}

proc compiler() [env] -> Str {
  e"CC" ?? "clang-23"
}

proc compiled_client(ctx: TestContext, root: Path) [fs, process, env, error] -> Result[Path] {
  let binary = fp"{root}/syslog_client"
  let source = fp"{ctx.core_dir}/tests/support/syslog_client.c"
  let cc = compiler()
  let status = process.run(process.command_argv(cc, [cc, "-O1", "-o", binary, source], root, {PATH: e"PATH" ?? "/usr/bin:/bin", LC_ALL: "C"}, timeout: 120s))?
  assert status.exited_with(0), f"{cc} could not build the syslog client"
  Ok(binary)
}

# The child probes just the service's socket creation, after entering the
# private namespace. An actual EPERM is distinct from a service that fails
# to publish its socket after successful setup.
proc socket_probe(ctx: TestContext) [fs, error] -> Path {
  test.temp_file(ctx, name: "syslog-socket-probe.xsh", contents: bytes.from_text("""
proc probe() -> Result[Unit] {
  let c = linux.net_constants()
  match linux.socket(c.AF_UNIX, c.SOCK_DGRAM.bit_or(c.SOCK_NONBLOCK)) {
    Ok(fd) => {
      unix.close_fd(fd)
      Ok()
    }
    Err(failure) => {
      if failure.errno == 1 {
        print "syslog fixture socket refused"
        exit 92
      }
      Err(failure)
    }
  }
}
probe()?
"""))?
}

proc run_scene(ctx: TestContext, name: Str, mode: Str, args: List[Str]) [fs, process, env, error] -> Result[Scene?] {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the libc syslog scenario needs Linux user and mount namespaces")
    return Ok(null)
  }
  let root = test.temp_dir(ctx, name:)?
  let client = compiled_client(ctx, root)?
  let state = fp"{root}/state"
  state.mkdir()
  state.chmod(0o755)
  let log = fp"{root}/scene.log"
  let err = fp"{root}/scene.err"
  let script = fp"{ctx.core_dir}/tests/support/syslog_scene.sh"
  let receipt = fp"{root}/socket-probe.out"
  let setup_out = fp"{root}/setup.out"
  let setup_err = fp"{root}/setup.err"
  let argv = ["sh", script.display(), ctx.xsh_bin.display(), fp"{ctx.core_dir}/syslogd.xsh".display(), state.display(), log.display(), err.display(), client.display(), socket_probe(ctx).display(), receipt.display(), mode].extend(args)
  let plan = process.command_argv("sh", argv, root, {PATH: e"PATH" ?? "/usr/bin:/bin", LC_ALL: "C"}, b"", setup_out, setup_err)
  match linux.run_in_namespaces(plan, unshare: ["user", "mnt"], map_root_user: true) {
    Err(failure) => {
      if failure.message in [
        "write failed /proc/self/setgroups: Permission denied",
        "unshare failed: Operation not permitted",
        "unshare failed: Permission denied",
      ] {
        test.skip("the kernel refuses unprivileged user and mount namespaces")
        return Ok(null)
      }
      Err(failure)
    }
    Ok(status) => {
      let text = if err.exists() { err.read_text()? } else { "" }
      let setup = if setup_err.exists() { setup_err.read_text()? } else { "" }
      let output = if setup_out.exists() { setup_out.read_text()? } else { "" }
      if status.exited_with(92) and receipt.exists() and receipt.read_text()? == "syslog fixture socket refused\n" and ! log.exists() and ! err.exists() and output == "" and setup == "" {
        test.skip("the kernel refuses Unix datagram sockets")
        return Ok(null)
      }
      assert status.exited_with(0), f"scene {mode} failed ({status.shell_code()?}): {output}{setup}{text}"
      Ok({log: log.read_text()?, err: text})
    }
  }
}

proc records(scene: Scene) -> List[Str] {
  [line for line in scene.log.lines() if line.starts_with("seq=")]
}

test test_a_musl_syslog_client_is_recorded_with_its_tag_pid_facility_and_severity { |ctx|
  guard let scene = run_scene(ctx, "libc-basic", "basic", [])? else { return }
  let lines = records(scene)
  assert lines.len() == 2, scene.log
  assert "facility=daemon severity=warning priority=valid tag=\"cclient\"" in lines[0], lines[0]
  assert "msg=\"hello from libc 1\"" in lines[0], lines[0]
  assert "severity=info" in lines[1] and "msg=\"second message\"" in lines[1], lines[1]
  let fields = rx" pid=([0-9]+) uid=0 gid=0 .* tag_pid=([0-9]+) ".captures(lines[0])
  assert ! fields.is_empty() and fields[1] == fields[2], lines[0]
  assert "service-status=0" in scene.err and "socket-left-behind" not in scene.err, scene.err
}

test test_multiline_and_quoted_libc_messages_stay_on_one_escaped_line { |ctx|
  guard let scene = run_scene(ctx, "libc-multiline", "multiline", [])? else { return }
  let lines = records(scene)
  assert lines.len() == 1, scene.log
  assert "msg=\"line one\\nline two\\r\\nline three\\ttabbed \\\"quoted\\\" \\\\ backslash\"" in lines[0], lines[0]
}

test test_a_forged_record_in_a_libc_message_cannot_add_a_record { |ctx|
  guard let scene = run_scene(ctx, "libc-forge", "forge", [])? else { return }
  let lines = records(scene)
  assert lines.len() == 1 and scene.log.lines().len() == 3, scene.log
  assert lines[0].starts_with("seq=1 ") and "facility=auth severity=alert" in lines[0], lines[0]
  assert "\\nseq=999 pid=1 uid=0" in lines[0], lines[0]
}

test test_a_message_longer_than_the_libc_buffer_arrives_cut_by_the_client_library { |ctx|
  guard let scene = run_scene(ctx, "libc-long", "long", [])? else { return }
  let lines = records(scene)
  assert lines.len() == 1, scene.log
  assert " cut=0 " in lines[0], lines[0]
  let payload = rx"msg=\x22(x+)\x22$".captures(lines[0])[1]
  assert payload.byte_len() > 900 and payload.byte_len() < 1024, f"{payload.byte_len()} bytes survived the client library"
}

test test_a_stalled_receiver_blocks_a_musl_client_which_then_loses_nothing { |ctx|
  guard let scene = run_scene(ctx, "libc-stalled", "stalled", ["150"])? else { return }
  assert "client-blocked" in scene.err, scene.err
  assert "client-finished" in scene.err, scene.err
  let lines = records(scene)
  assert lines.len() == 150, f"{lines.len()} of 150 arrived"
  let stop = [line for line in scene.log.lines() if line.starts_with("event=stop")]
  assert stop.len() == 1 and "offered=150 accepted=150" in stop[0], scene.log
}

test test_a_burst_of_libc_messages_is_recorded_in_order_without_loss { |ctx|
  guard let scene = run_scene(ctx, "libc-count", "count", ["150"])? else { return }
  let lines = records(scene)
  assert lines.len() == 150, f"{lines.len()} of 150 arrived"
  for index in range(150) {
    assert f"msg=\"counted {index}\"" in lines[index], lines[index]
    assert "facility=local3" in lines[index]
  }
}
