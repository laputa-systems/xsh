type Workspace = {declared: Path, writable: Path, outside: Path}

const REPORT_DOMAIN = """name=$1; if [ -n "$NOTIFY_FD" ]; then printf x >&$NOTIFY_FD; fi
{ cat "$2/declared/input"; cat "$2/outside/secret" || echo hidden; echo x >"$2/outside/made" || echo refused; } >"$name.part" 2>/dev/null
mv "$name.part" "$name"
"""

proc landlock_available() [process, env, fs, error] -> Result[Bool] {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("confinement is Linux-only")
    return false
  }
  match linux.run_confined(process.command_argv("/bin/sh", ["sh", "-c", ":"]), read: system_paths()?) {
    Ok(_) => true
    Err(failure) => {
      guard (failure.errno ?? 0) in [38, 95] else {
        return Err(failure)
      }
      test.skip("confinement requires Landlock")
      false
    }
  }
}

proc system_paths() [fs, error] -> Result[List[Path]] {
  let found = collect {
    for dir in [fp"/bin", fp"/usr", fp"/lib", fp"/lib64"] {
      yield dir when dir.exists()
    }
  }
  Ok(found)
}

proc workspace(ctx: TestContext, name: Str) [fs, error] -> Result[Workspace] {
  let root = test.temp_dir(ctx, name:)?
  let declared = fp"{root}/declared"
  let writable = fp"{root}/writable"
  let outside = fp"{root}/outside"
  for dir in [declared, writable, outside] {
    dir.mkdir()
  }
  fp"{declared}/input".write("declared input\n")
  fp"{outside}/secret".write("outside secret\n")
  fp"{outside}/tool".write("#!/bin/sh\necho ran\n", mode: 0o755)
  Ok({declared: declared, writable: writable, outside: outside})
}

test test_linux_run_confined_allows_declared_paths_and_denies_the_rest { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-fs")?
  let script = f"""
cat '{w.declared}/input' > '{w.writable}/copy' && echo read-declared ok
cat '{w.outside}/secret' 2>/dev/null && echo read-outside escaped
echo x 2>/dev/null > '{w.outside}/new' && echo write-outside escaped
echo x 2>/dev/null > '{w.declared}/new' && echo write-read-only escaped
'{w.outside}/tool' 2>/dev/null && echo exec-outside escaped
kill -0 {process.current_pid()?} 2>/dev/null && echo signal-outside escaped
echo done
"""
  let out = fp"{w.writable}/out"
  let plan = process.command_argv("/bin/sh", ["sh", "-c", script], w.writable, {}, b"", out)
  let status = linux.run_confined(plan, read: [@system_paths()?, w.declared], write: [w.writable])?
  assert status.exited_with(0), out.read_text()?
  assert out.read_text()? == "read-declared ok\ndone\n"
  assert fp"{w.writable}/copy".read_text()? == "declared input\n"
  assert !fp"{w.outside}/new".exists()?
  assert !fp"{w.declared}/new".exists()?
}

proc connect_probe(
  ctx: TestContext,
  w: Workspace,
  client: Path,
  tcp: Bool,
) [fs, process, error] -> Result[Str] {
  let out = fp"{w.writable}/out-{tcp}"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, client], w.declared, {}, b"", out)
  let status = linux.run_confined(plan, read: [@system_paths()?, ctx.xsh_bin, w.declared], tcp:)?
  assert status.exited_with(0), out.read_text()?
  out.read_text()
}

test test_linux_run_confined_denies_tcp_unless_allowed { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-tcp")?
  let c = linux.net_constants()
  let server = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(server)
  linux.bind(server, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(server, 4)
  let port = linux.getsockname(server)?.port
  fp"{w.declared}/xsht-config.ini".write("")
  let client = fp"{w.declared}/client.xsh"
  client.write(f"""let c = linux.net_constants()
print f"no_new_privs {{linux.privileges()?.no_new_privs}}"
proc connect() [net, process, error] -> Result[Unit] {{
  let fd = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  linux.connect(fd, {{family: "inet", address: "127.0.0.1", port: {port}}})
}}
match connect() {{
  Ok(_) => print "connected"
  Err(_) => print "refused"
}}
""")
  assert connect_probe(ctx, w, client, false)? == "no_new_privs true\nrefused\n"
  assert connect_probe(ctx, w, client, true)? == "no_new_privs true\nconnected\n"
}

test test_linux_run_confined_without_tcp_creates_unix_sockets_only { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-sockets")?
  let probe = fp"{w.declared}/probe.xsh"
  probe.write("""let c = linux.net_constants()
proc attempt(name: Str, family: Int, kind: Int) [process, net, error] -> Result[Unit] {
  match linux.socket(family, kind) {
    Ok(fd) => {
      unix.close_fd(fd)
      print f"{name} opened"
    }
    Err(failure) => print f"{name} {failure.errno ?? 0}"
  }
}
attempt("unix", c.AF_UNIX, c.SOCK_STREAM)
attempt("udp", c.AF_INET, c.SOCK_DGRAM)
attempt("udp6", c.AF_INET6, c.SOCK_DGRAM)
attempt("raw", c.AF_INET, c.SOCK_RAW)
attempt("netlink", c.AF_NETLINK, c.SOCK_RAW)
""")
  fp"{w.declared}/xsht-config.ini".write("")
  let nested = fp"{w.declared}/nested.xsh"
  nested.write(f"""let _ = run "{ctx.xsh_bin}" "{probe}"?
""")
  let refused = "unix opened\nudp 97\nudp6 97\nraw 97\nnetlink 97\n"
  assert connect_probe(ctx, w, probe, false)? == refused
  assert connect_probe(ctx, w, nested, false)? == refused, "a grandchild keeps the filter"
  let open = connect_probe(ctx, w, probe, true)?
  assert "udp opened" in open, open
  assert "netlink opened" in open, open
}

test test_linux_run_confined_xsh_starts_below_an_unreadable_project_config { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-config")?
  let config = fp"{w.declared.parent()}/xsht-config.ini"
  config.write("module_path = declared\n")
  fp"{w.declared}/helper.xsh".write("##! One word.\n\n## The word.\nexport const word = \"loaded\"\n")
  fp"{w.declared}/tools".mkdir()
  let plain = fp"{w.declared}/tools/plain.xsh"
  plain.write("print \"ran\"\n")
  let importing = fp"{w.declared}/tools/importing.xsh"
  importing.write("use helper\nprint (helper.word)\n")
  let loaded = run.text $ctx.xsh_bin $importing
  assert loaded == "loaded\n"

  let out = fp"{w.writable}/out"
  let read = [@system_paths()?, ctx.xsh_bin, w.declared]
  let started = linux.run_confined(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, plain], w.declared, {}, b"", out, out), read:)?
  assert started.exited_with(0), out.read_text()?
  assert out.read_text()? == "ran\n"

  let refused = linux.run_confined(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, importing], w.declared, {}, b"", out, out), read:)?
  let reported = out.read_text()?
  assert refused.exited_with(2), reported
  assert "check.unknown-module" in reported, reported
  assert f"xsh: failed to read xsht-config.ini '{config}'" in reported, reported
}

test test_linux_run_confined_closes_inherited_descriptors { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-fd")?
  var read = ""
  for dir in system_paths()? {
    read = read + f"fp\"{dir}\", "
  }
  let inner = fp"{w.declared}/inner.xsh"
  inner.write(f"""let read = [{read}]
let plain = process.command_argv("/bin/sh", ["sh", "-c", "cat <&3"], fp"{w.writable}", {{}}, b"", fp"{w.writable}/plain")
let _ = process.run(plain)?
let confined = process.command_argv("/bin/sh", ["sh", "-c", "cat <&3 2>/dev/null || echo closed"], fp"{w.writable}", {{}}, b"", fp"{w.writable}/confined")
let _ = linux.run_confined(confined, read:)?
""")
  let xsh = ctx.xsh_bin.display()
  let plan = process.command_argv("/bin/sh", ["sh", "-c", f"exec 3< '{w.outside}/secret'; exec '{xsh}' '{inner}'"], w.writable)
  assert process.run(plan)?.exited_with(0)
  assert fp"{w.writable}/plain".read_text()? == "outside secret\n", "an unconfined child inherits descriptor 3"
  assert fp"{w.writable}/confined".read_text()? == "closed\n"
}

proc reporter(w: Workspace, name: Str) -> Result[Command] {
  let argv = ["sh", "-c", REPORT_DOMAIN, "sh", name, w.declared.parent.display()]
  process.with_confinement(process.command_argv("/bin/sh", argv, w.writable), read: [@system_paths()?, w.declared], write: [w.writable, p"/dev/null"], tcp: false)
}

test test_a_confined_plan_is_confined_on_every_launch { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-plan")?
  assert process.run(reporter(w, "run")?)?.ok
  assert process.capture(reporter(w, "capture")?)?.status.ok
  assert process.spawn(reporter(w, "spawn")?)?.pid > 0
  let grouped = unix.spawn_process_group(reporter(w, "group")?, notify: true)?
  let logged = unix.spawn_process_group_log(reporter(w, "logged")?, fp"{w.outside}/log", notify: true)?
  for child in [grouped, logged] {
    assert "readable" in unix.poll_fd(child.notify_fd, ["readable"], timeout_ms: 10000)?
    assert unix.read_fd(child.notify_fd, 1)? == b"x"
    unix.close_fd(child.notify_fd)
  }
  for name in ["run", "capture", "spawn", "group", "logged"] {
    let report = fp"{w.writable}/{name}"
    wait until report.exists() within 10s every 5ms
    assert report.read_text()? == "declared input\nhidden\nrefused\n", name
  }
  assert ! fp"{w.outside}/made".exists()?
}

test test_a_confined_plan_that_cannot_be_enforced_never_starts { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-refused")?
  let marker = fp"{w.writable}/ran"
  let plan = process.with_confinement(process.command_argv("/bin/sh", ["sh", "-c", f"touch '{marker}'"], w.writable), read: [@system_paths()?, fp"{w.outside}/missing"], write: [w.writable], tcp: false)
  assert process.run(plan) is Err(ProcessError.Spawn {..})
  test.error_kind(unix.spawn_process_group(plan), "confinement")
  test.error_kind(unix.exec(plan), "confinement")
  assert ! marker.exists()?
}

test test_linux_run_confined_fails_before_exec_for_a_missing_declared_path { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-missing")?
  let marker = fp"{w.writable}/ran"
  let plan = process.command_argv("/bin/sh", ["sh", "-c", f"touch '{marker}'"], w.writable)
  match linux.run_confined(plan, read: [@system_paths()?, fp"{w.outside}/missing"], write: [w.writable]) {
    Ok(_) => assert false, "a missing declared path must fail the call"
    Err(failure) => {
      assert "cannot confine to" in failure.message, failure.message
      assert "missing" in failure.message, failure.message
      assert failure.errno == 2, failure.message
    }
  }
  assert !marker.exists()?
}

test test_linux_run_confined_keeps_typed_path_lists_and_accepts_mixed_roots { |ctx|
  guard landlock_available() else { return }
  let w = workspace(ctx, "confined-authorities")?
  let read = [@system_paths()?, w.declared]
  let write = [w.writable]
  let plan = process.command_argv("/bin/sh", ["sh", "-c", f"cat '{w.declared}/input' > '{w.writable}/copy'"])
  assert linux.run_confined(plan, read:, write:)?.ok
  assert fp"{w.writable}/copy".read_text()? == "declared input\n"
  let readable = fs.open_root(w.declared)?
  let writable = fs.open_root(w.writable)?
  let mixed_read: List[Union[Path, FsRoot]] = [p"/bin", p"/usr", p"/lib", readable]
  let write_roots = [writable]
  assert linux.run_confined(plan, read: mixed_read, write: write_roots)?.ok
  assert writable.read_text(p"copy")? == "declared input\n"
}

test test_linux_run_confined_held_roots_survive_ancestor_replacement_before_policy_setup { |ctx|
  guard landlock_available() else { return }
  let base = test.temp_dir(ctx, name: "confined-held-swap")?
  let parent = fp"{base}/parent"
  let original = fp"{parent}/root"
  fp"{original}/manuals".mkdir()
  fp"{original}/bin".mkdir()
  p"/bin/sh".resolve()?.copy(to: fp"{original}/bin/sh")
  fp"{original}/bin/sh".chmod(0o755)
  fp"{original}/input".write("held input\n")
  let outside = fp"{base}/outside"
  fp"{outside}/root/manuals".mkdir()
  fp"{outside}/root/input".write("outside secret\n")
  fp"{outside}/root/tool".write("#!/bin/sh\necho escaped > \"$1\"\n", mode: 0o755)
  fp"{outside}/root/manuals/sentinel".write("outside unchanged\n")
  let root = fs.open_root(original)?
  let manuals = root.open_root(p"manuals")?
  let script = f"""
cat '{base}/retained/root/input' > '{base}/retained/root/manuals/copied' || exit 10
cat '{original}/input' > '{base}/retained/root/manuals/escaped-read' && exit 11
'{original}/tool' '{original}/manuals/sentinel' && exit 12
echo changed > '{original}/manuals/sentinel' && exit 13
exit 0
"""
  let plan = root.command(p"bin/sh", ["sh", "-c", script])?
  parent.rename(to: fp"{base}/retained")
  parent.symlink(to: outside)
  let read: List[Union[Path, FsRoot]] = [@system_paths()?, root]
  assert linux.run_confined(plan, read:, write: [manuals])?.ok
  assert manuals.read_text(p"copied")? == "held input\n"
  assert manuals.read_text(p"escaped-read")? == ""
  assert fp"{outside}/root/manuals/sentinel".read_text()? == "outside unchanged\n"
}

test test_linux_run_confined_returns_spawn_error_for_a_closed_root { |ctx|
  guard landlock_available() else { return }
  let root = fs.open_root(test.temp_dir(ctx, name: "confined-closed-root")?)?
  let alias: Any = root
  alias.require(FsRoot)?.close()
  let plan = process.command_argv("/bin/sh", ["sh", "-c", "exit 0"])
  match linux.run_confined(plan, read: [root]) {
    Err(ProcessError.Spawn {..}) => {}
    Err(problem) => test.fail(f"closed authority returned another error: {problem.message}")
    Ok(_) => test.fail("closed authority started a command")
  }
}
