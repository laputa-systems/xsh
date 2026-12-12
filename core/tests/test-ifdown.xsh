type AppletRun = {success: Bool, status: Int, stdout: Str, stderr: Str, stdout_bytes: Bytes, stderr_bytes: Bytes}

# Runs a core applet under the `linux` test fake, which logs each linux.* call
# to `linux_log` instead of changing the host's network.
proc run_ifupdown(
  ctx: TestContext,
  name: Str,
  argv: List[Str],
  interfaces: Path,
  state: Path,
  linux_log: Path,
) [fs, process, error] -> AppletRun {
  test.linux_fake(ctx, {log: linux_log})
  let source = fp"{ctx.core_dir}/{name}.xsh".read_text()?
  let overlay = {
    XSH_IFUP_INTERFACES: interfaces.display(),
    XSH_IFUP_STATE: state.display(),
    XSH_DHCPC_LEASE_DIR: fp"{interfaces.parent()}/lease".display(),
    XSH_DHCPC_RUN_DIR: fp"{interfaces.parent()}/run".display(),
    XSH_DHCPC_RESOLV_DIR: fp"{interfaces.parent()}/etc".display(),
  }
  test.run_script(ctx, source, argv, overlay, b"", name)?
}

proc ifupdown_ok(
  ctx: TestContext,
  name: Str,
  argv: List[Str],
  interfaces: Path,
  state: Path,
  linux_log: Path,
) [fs, process, error] {
  let output = run_ifupdown(ctx, name, argv, interfaces, state, linux_log)
  assert output.success, output.stderr
}

proc write_interfaces(path_value: Path, hook_log: Path) [fs, error] {
  path_value.write(
    f"""auto lo eth0
iface lo inet loopback

iface eth0 inet static
    address 10.0.1.42
    netmask 255.255.255.0
    gateway 10.0.1.1
    pre-down echo "pre-down:\$IFACE:\$LOGICAL:\$ADDRFAM:\$METHOD" >> {hook_log}
    down echo "down:\$IFACE:\$IF_ADDRESS" >> {hook_log}
    post-down echo "post-down:\$PHASE" >> {hook_log}
""",
  )
}

test test_ifdown_all_removes_configured_interfaces { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-all")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/hooks.log"
  write_interfaces(interfaces, hook_log)

  # Bring up eth0 first.
  ifupdown_ok(ctx, "ifup", ["eth0"], interfaces, state, linux_log)

  assert "eth0=eth0" in state.read_text()?

  # Bring down with ifdown -a.
  ifupdown_ok(ctx, "ifdown", ["-a"], interfaces, state, linux_log)

  # State should be cleared after teardown.
  assert state.exists()? == false

  # Verify the teardown operations were logged.
  let linux_text = linux_log.read_text()?
  assert "\"op\":\"link_down\"" in linux_text
  assert "\"op\":\"flush_ipv4_addresses\"" in linux_text
  assert "\"op\":\"del_default_ipv4_route\"" in linux_text
  assert "\"interface\":\"eth0\"" in linux_text
}

test test_ifdown_runs_hooks { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-hooks")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/hooks.log"
  write_interfaces(interfaces, hook_log)

  ifupdown_ok(ctx, "ifup", ["eth0"], interfaces, state, linux_log)

  ifupdown_ok(ctx, "ifdown", ["eth0"], interfaces, state, linux_log)

  let hooks = hook_log.read_text()?
  assert "pre-down:eth0:eth0:inet:static" in hooks
  assert "down:eth0:10.0.1.42" in hooks
  assert "post-down:post-down" in hooks
}

test test_ifdown_dhcp_fails_loudly_and_keeps_the_record_when_the_owner_does_not_answer { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-dhcp-release")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  fp"{root}/run".mkdir()

  interfaces.write(
    """auto eth0
iface eth0 inet dhcp
""",
  )

  state.write("eth0=eth0")
  let owner = fs.lock(fp"{root}/run/eth0.lock")?
  let output = run_ifupdown(ctx, "ifdown", ["eth0", "--wait", "1"], interfaces, state, linux_log)
  fs.unlock(owner)

  assert ! output.success
  assert "the client holds the interface lock" in output.stderr, output.stderr
  assert state.read_text()? == "eth0=eth0", "the interface stays recorded until the client releases"
  assert fp"{root}/run/eth0.admin-down".exists()?, "the operator's intent survives a client restart"
  let linux_text = if linux_log.exists() { linux_log.read_text()? } else { "" }
  assert "flush_ipv4_addresses" not in linux_text and "del_default_ipv4_route" not in linux_text and "link_down" not in linux_text
}

test test_ifdown_skips_unconfigured_interface { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-skip")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"

  interfaces.write(
    """auto eth0
iface eth0 inet static
    address 10.0.1.42
    netmask 255.255.255.0
""",
  )

  # Don't pre-seed state — ifdown should be a no-op for unconfigured interfaces.
  ifupdown_ok(ctx, "ifdown", ["eth0"], interfaces, state, linux_log)

  assert linux_log.exists()? == false
}

test test_ifdown_logical_selection { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-logical")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"

  interfaces.write(
    """iface office inet static
    address 10.0.1.42
    netmask 255.255.255.0
""",
  )

  state.write("eth0=office")

  ifupdown_ok(ctx, "ifdown", ["eth0=office"], interfaces, state, linux_log)

  assert "\"interface\":\"eth0\"" in linux_log.read_text()?
  assert state.exists()? == false
}


test test_ifdown_verbose_reports_typed_actions_and_hook_environment { |ctx|
  let root = test.temp_dir(ctx, name: "ifdown-verbose")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/verbosity"
  interfaces.write(f"""iface eth0 inet static
    address 10.0.1.42
    netmask 255.255.255.0
    down printf '%s' \$VERBOSITY > {hook_log}
""")
  state.write("eth0=eth0")
  let output = run_ifupdown(ctx, "ifdown", ["--verbose", "eth0"], interfaces, state, linux_log)
  assert output.success, output.stderr
  assert "link_down eth0" in output.stdout
  assert hook_log.read_text()? == "1"
  assert "\"op\":\"link_down\"" in linux_log.read_text()?
  state.write("eth0=eth0")
  let quiet = run_ifupdown(ctx, "ifdown", ["eth0"], interfaces, state, linux_log)
  assert quiet.success, quiet.stderr
  assert quiet.stdout == ""
  assert hook_log.read_text()? == "0"
}

test test_ifdown_help_states_the_wait_default_and_what_happens_to_the_link { |ctx|
  test.expect(
    ctx,
    fp"{ctx.core_dir}/ifdown.xsh".read_text()?,
    status: 0,
    args: ["--help"],
    stdout: ["--wait SECONDS  wait this long for a running dhcpc to release (default 10); it keeps the link up, while without one ifdown releases the recorded lease and takes the link down\n"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    name: "ifdown",
  )?
}
