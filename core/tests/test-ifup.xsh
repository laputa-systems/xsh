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
    pre-up echo "pre:\$IFACE:\$LOGICAL:\$ADDRFAM:\$METHOD" >> {hook_log}
    up echo "up:\$IFACE:\$IF_ADDRESS:\$IF_GATEWAY" >> {hook_log}
    post-up echo "post:\$PHASE" >> {hook_log}
""",
  )
}

test test_ifup_all_applies_auto_static_and_hooks { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-all")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/hooks.log"
  write_interfaces(interfaces, hook_log)

  ifupdown_ok(ctx, "ifup", ["-a"], interfaces, state, linux_log)

  let linux_text = linux_log.read_text()?
  assert "\"op\":\"link_up\"" in linux_text
  assert "\"interface\":\"lo\"" in linux_text
  assert "\"interface\":\"eth0\"" in linux_text
  assert "\"op\":\"set_ipv4_address\"" in linux_text
  assert "\"address\":\"10.0.1.42\"" in linux_text
  assert "\"op\":\"add_default_ipv4_route\"" in linux_text
  assert "\"gateway\":\"10.0.1.1\"" in linux_text
  let hooks = hook_log.read_text()?
  assert "pre:eth0:eth0:inet:static" in hooks
  assert "up:eth0:10.0.1.42:10.0.1.1" in hooks
  assert "post:post-up" in hooks
  assert "eth0=eth0" in state.read_text()?
}

test test_ifup_dhcp_never_starts_a_second_acquisition_beside_a_running_owner { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-dhcp")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  fp"{root}/run".mkdir()

  interfaces.write(
    """auto eth0
iface eth0 inet dhcp
""",
  )

  let owner = fs.lock(fp"{root}/run/eth0.lock")?
  let output = run_ifupdown(ctx, "ifup", ["-a", "--wait", "1"], interfaces, state, linux_log)
  fs.unlock(owner)

  assert ! output.success
  assert "the client holds the interface lock" in output.stderr, output.stderr
  assert ! fp"{root}/lease/eth0.lease".exists()? and ! fp"{root}/run/eth0.control".exists()?, "no second client opened its state"
  assert ! state.exists()?, "an interface that did not come up is not recorded"
  let linux_text = if linux_log.exists() { linux_log.read_text()? } else { "" }
  assert "link_up" not in linux_text
}

test test_ifup_state_skips_configured_interface { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-state")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/hooks.log"
  write_interfaces(interfaces, hook_log)

  ifupdown_ok(ctx, "ifup", ["eth0"], interfaces, state, linux_log)

  ifupdown_ok(ctx, "ifup", ["eth0"], interfaces, state, linux_log)

  assert hook_log.read_text()?.split("up:eth0").len() == 2
}

test test_ifup_logical_selection { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-logical")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"

  interfaces.write(
    """iface office inet static
    address 10.0.1.42
    netmask 255.255.255.0
""",
  )

  ifupdown_ok(ctx, "ifup", ["eth0=office"], interfaces, state, linux_log)

  assert "\"interface\":\"eth0\"" in linux_log.read_text()?
  assert "eth0=office" in state.read_text()?
}

test test_ifup_source_glob { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-source")?
  let interfaces = fp"{root}/interfaces"
  let sourced = fp"{root}/interfaces.d"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  sourced.mkdir()

  interfaces.write(
    f"""source {sourced}/*
auto eth0
""",
  )

  fp"{sourced}/eth0".write(
    """iface eth0 inet static
    address 10.0.1.42
    netmask 255.255.255.0
""",
  )

  ifupdown_ok(ctx, "ifup", ["-a"], interfaces, state, linux_log)

  assert "\"address\":\"10.0.1.42\"" in linux_log.read_text()?
}


test test_ifup_verbose_reports_typed_actions_and_hook_environment { |ctx|
  let root = test.temp_dir(ctx, name: "ifup-verbose")?
  let interfaces = fp"{root}/interfaces"
  let state = fp"{root}/ifstate"
  let linux_log = fp"{root}/linux.jsonl"
  let hook_log = fp"{root}/verbosity"
  interfaces.write(f"""iface eth0 inet static
    address 10.0.1.42
    netmask 255.255.255.0
    up printf '%s' \$VERBOSITY > {hook_log}
""")
  let output = run_ifupdown(ctx, "ifup", ["--verbose", "eth0"], interfaces, state, linux_log)
  assert output.success, output.stderr
  assert "link_up eth0" in output.stdout
  assert hook_log.read_text()? == "1"
  assert "\"op\":\"link_up\"" in linux_log.read_text()?
  state.remove(missing_ok: false)
  let quiet = run_ifupdown(ctx, "ifup", ["eth0"], interfaces, state, linux_log)
  assert quiet.success, quiet.stderr
  assert quiet.stdout == ""
  assert hook_log.read_text()? == "0"
}

test test_ifup_help_states_the_wait_default_and_the_one_shot_lease { |ctx|
  test.expect(
    ctx,
    fp"{ctx.core_dir}/ifup.xsh".read_text()?,
    status: 0,
    args: ["--help"],
    stdout: ["--wait SECONDS  wait this long for the DHCP client (default 10); without a running dhcpc, a DHCP interface gets one lease that is not renewed\n"],
    env: {XSH_MODULE_PATH: ctx.core_dir},
    name: "ifup",
  )?
}
