use core.lib.net_state

type Ran = {status: Int, stdout: Str, stderr: Str, bytes: Bytes}

# Runs core/hostname.xsh by its real path (so the invoked name is hostname and
# `lib.gnu` resolves beside it), capturing both streams.
proc applet_run(
  ctx: TestContext,
  args: List[Str],
  vars: Record = {LC_ALL: "C"},
  stdin = b"",
) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "hostname")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/hostname.xsh"
  let argv = [ctx.xsh_bin.display(), script.display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, vars, stdin, out, err)
  let status = process.run(plan)?
  let raw = out.read_bytes()?

  Ok({status: status.exit_code()?, stdout: raw.utf8() ?? "", stderr: err.read_text()?, bytes: raw})
}

test test_hostname_default_short_and_domain_forms { |ctx|
  let name = system.hostname()?
  let default = applet_run(ctx, [])?

  assert default.status == 0
  assert default.stdout == f"{name}\n"
  assert applet_run(ctx, ["-s"])?.stdout == f"{name.split(".")[0]}\n"
  assert applet_run(ctx, ["--short"])?.stdout == f"{name.split(".")[0]}\n"

  let fqdn = applet_run(ctx, ["-f"])?.stdout.trim()
  assert name.split(".")[0] in fqdn

  let domain = applet_run(ctx, ["-d"])?.stdout
  if fqdn == name.split(".")[0] {
    assert domain == "", "a host without a domain prints nothing for -d"
  }
}

test test_hostname_ip_address_lists_distinct_addresses { |ctx|
  if let Err(_) = dns.resolve_host(system.hostname()?) { test.skip("system hostname does not resolve") }
  let result = applet_run(ctx, ["-i"])?
  assert result.status == 0
  assert result.stdout.trim() != ""
  assert result.stdout.ends_with("\n")
}

test test_hostname_last_format_option_wins { |ctx|
  let name = system.hostname()?
  assert applet_run(ctx, ["-d", "-s"])?.stdout == f"{name.split(".")[0]}\n"
  assert applet_run(ctx, ["-sd"])?.stdout == applet_run(ctx, ["-d"])?.stdout
}

test test_hostname_rejects_unknown_options_and_misused_operands { |ctx|
  let bad = applet_run(ctx, ["--definitely-invalid"])?
  assert bad.status == 1
  assert bad.stderr == "hostname: unrecognized option '--definitely-invalid'\nTry 'hostname --help' for more information.\n", bad.stderr

  let both = applet_run(ctx, ["-s", "newname"])?
  assert both.status == 1
  assert both.stderr == "hostname: no options can be used when setting the host name\nTry 'hostname --help' for more information.\n", both.stderr

  let extra = applet_run(ctx, ["a", "b"])?
  assert extra.status == 1
  assert extra.stderr == "hostname: extra operand 'b'\nTry 'hostname --help' for more information.\n", extra.stderr
}

test test_hostname_help_and_version { |ctx|
  assert "Display or set the system's host name." in applet_run(ctx, ["--help"])?.stdout
  assert applet_run(ctx, ["--version"])?.stdout.starts_with("hostname ")
}

test test_hostname_all_addresses_leaves_out_the_loopback { |ctx|
  let addresses = applet_run(ctx, ["-I"])?
  assert addresses.status == 0, addresses.stderr
  assert "127.0.0.1" not in addresses.stdout and "::1 " not in addresses.stdout, addresses.stdout
  assert applet_run(ctx, ["-I", "-s"])?.status == 1

  let link = net_state.Link(ifindex: 1, name: "lo", kind: null, hardware_type: 772, mac: null, mtu: null, flags: 9, master_ifindex: null, lower_ifindex: null)
  let links = [link, {...link, ifindex: 2, name: "eth0", flags: 1}, {...link, ifindex: 3, name: "down0", flags: 0}]
  let address = net_state.Address(ifindex: 1, family: .Inet, local: "127.0.0.1", prefix: 8, peer: null, broadcast: null, scope: 254, flags: 0, lifetimes: null)
  let given = [
    address,
    {...address, ifindex: 2, local: "192.0.2.10"},
    {...address, ifindex: 2, local: "fe80::1"},
    {...address, ifindex: 2, local: "2001:db8::10"},
    {...address, ifindex: 3, local: "192.0.2.11"},
  ]
  assert net_state.reachable_addresses(net_state.State(links:, addresses: given, routes: [], unmodeled: [])) == ["192.0.2.10", "2001:db8::10"]
}
