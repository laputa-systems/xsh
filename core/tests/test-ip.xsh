use lib.ip_show
use lib.net_state

# Runs `ip` under the `linux` test fake, whose fixed interfaces and routes keep
# the output independent of the host.
proc ip_output(ctx: TestContext, argv: List[Str]) [fs, process, error] -> Str {
  test.linux_fake(ctx)
  let source = fp"{ctx.core_dir}/ip.xsh".read_text()?
  let output = test.expect(ctx, source, status: 0, args: argv, env: {}, stdin: b"", name: "ip")?
  output.stdout
}

test test_ip_addr_smoke { |ctx|
  let output = ip_output(ctx, ["addr"])
  assert "eth0" in output
}

test test_ip_route_list_patterns_accept_exact_command_forms { |ctx|
  let route = ip_output(ctx, ["route"])
  let explicit = ip_output(ctx, ["route", "show"])
  assert route == explicit
}

test test_ip_addr_alternatives_accept_address_show_and_device_forms { |ctx|
  let short = ip_output(ctx, ["addr"])
  for argv in [["address"], ["addr", "show"], ["address", "show"]] {
    assert ip_output(ctx, argv) == short
  }

  let device = ip_output(ctx, ["addr", "dev", "eth0"])
  for argv in [["address", "dev", "eth0"], ["addr", "show", "dev", "eth0"], ["address", "show", "dev", "eth0"]] {
    assert ip_output(ctx, argv) == device
  }
}

# The real `ip`, run in a new network namespace of its own, lists that
# namespace and not the host's devices: sysfs is a mount-scoped view of the
# namespace that mounted it, so `ip` must read interfaces and routes over
# netlink.
proc applet_in_new_netns(ctx: TestContext, tool: Str, args: List[Str]) [fs, process, error] -> Result[Str?] {
  let root = test.temp_dir(ctx, name: "ip-netns")?
  let out = fp"{root}/out"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/{tool}.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C"}, b"", out)
  if let Ok(status) = linux.run_in_namespaces(plan, unshare: ["user", "net"], map_root_user: true) {
    guard status.exited_with(0) else { return Ok(null) }
    Ok(out.read_text()?)
  } else {
    Ok(null)
  }
}

test test_ip_in_a_new_network_namespace_lists_only_that_namespace { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("network namespaces are Linux-only")
    return
  }
  let addr = applet_in_new_netns(ctx, "ip", ["addr"])?
  guard let listing = addr else {
    test.skip("the kernel refuses unprivileged user and network namespaces")
    return
  }
  # A new namespace holds a down loopback device and, where tunnel modules
  # are loaded, their fallback devices, which the outer namespace has too.
  let fallback = ["tunl0", "gre0", "gretap0", "erspan0", "ip_vti0", "ip6_vti0", "sit0", "ip6tnl0", "ip6gre0"]
  assert "lo:" in listing, listing
  for iface in net_state.observe()?.links {
    continue when iface.name == "lo" or iface.name in fallback
    assert !(f"{iface.name}:" in listing), f"{iface.name} leaked from the outer namespace into: {listing}"
  }

  let route = applet_in_new_netns(ctx, "ip", ["route"])?
  assert route == "", "a new network namespace has no routes"
}

test test_ifconfig_route_and_arp_list_only_the_new_network_namespace { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("network namespaces are Linux-only")
    return
  }
  let interfaces = applet_in_new_netns(ctx, "ifconfig", ["-a"])?
  guard let listing = interfaces else {
    test.skip("the kernel refuses unprivileged user and network namespaces")
    return
  }
  let fallback = ["tunl0", "gre0", "gretap0", "erspan0", "ip_vti0", "ip6_vti0", "sit0", "ip6tnl0", "ip6gre0"]
  assert "lo: flags=" in listing, listing
  for iface in net_state.observe()?.links {
    continue when iface.name == "lo" or iface.name in fallback
    assert !(f"{iface.name}: " in listing), f"{iface.name} leaked from the outer namespace into: {listing}"
  }

  let routes = applet_in_new_netns(ctx, "route", ["-n"])?
  assert routes == "Kernel IP routing table\nDestination     Gateway         Genmask         Flags Metric Ref    Use Iface\n", "a new network namespace has no IPv4 routes"
  let neighbours = applet_in_new_netns(ctx, "arp", ["-an"])?
  assert neighbours == "", "a new network namespace has no ARP entries"
}

# What `ip` prints for each of COMMANDS, run one after the other in a new network
# namespace with the devices v0 and v1 joined, or null when the kernel refuses
# such a namespace to this user.
proc ip_session(ctx: TestContext, commands: List[List[Str]]) [fs, process, error] -> Result[Str?] {
  let root = test.temp_dir(ctx, name: "ip-change")?
  let source = """use lib.nettools_fixture as fixture

proc main(...argv: List[Str]) [fs, process, net, io, error] {
  fixture.link_add_veth("v0", "v1", "02:00:00:00:00:02", "02:00:00:00:00:03")
  fixture.run_commands(argv)
}
"""
  let child = test.temp_file(ctx, name: "session.xsh", contents: bytes.from_text(source))?
  var argv = [ctx.xsh_bin.display(), child.display(), ctx.xsh_bin.display(), fp"{ctx.core_dir}/ip.xsh".display()]
  for command in commands {
    argv = argv.extend(command).push("--")
  }
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let child_env = {LC_ALL: "C", XSH_EXECUTION_PHRASE: "", XSH_MODULE_PATH: ctx.core_dir.display()}
  let plan = process.command_argv(ctx.xsh_bin, argv, root, child_env, b"", out, err, timeout: 60s)
  guard let status = linux.run_in_namespaces(plan, unshare: ["user", "net"], map_root_user: true) else {
    return Ok(null)
  }
  assert status.shell_code()? == 0, err.read_text()?
  # The kernel numbers devices, and takes a moment to test an IPv6 address and to
  # notice a lost carrier.
  Ok([rx"^[0-9]+: ".replace(line, with: "N: ") for line in out.read_text()?.replace("tentative ", with: "").replace("linkdown ", with: "").split("\n")].join("\n"))
}

# `ip` changes links, addresses and routes through the same typed operations
# a controller uses, and its listing is rendered from the observation those
# operations converge to.
test test_ip_changes_links_addresses_and_routes_and_lists_what_the_kernel_converged_to { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("network namespaces are Linux-only")
    return
  }
  let commands = [
    ["link", "set", "dev", "v0", "up"],
    ["link", "set", "dev", "v1", "up"],
    ["addr", "add", "192.0.2.2/24", "broadcast", "192.0.2.255", "dev", "v0"],
    ["addr", "add", "192.0.2.2/24", "dev", "v0"],
    ["route", "add", "default", "via", "192.0.2.1", "dev", "v0", "metric", "100"],
    ["route", "add", "203.0.113.0/24", "dev", "v0"],
    ["-4", "addr", "show", "dev", "v0"],
    ["-br", "a", "show", "to", "192.0.2.0/24"],
    ["-o", "-4", "a", "s", "v0"],
    ["r"],
    ["r", "show", "203.0.113.0/24"],
    ["route", "get", "203.0.113.5"],
    ["route", "replace", "default", "via", "192.0.2.3", "metric", "100"],
    ["route", "show", "default"],
    # The kernel refuses these two, and the route to the world stays.
    ["route", "replace", "default", "via", "198.51.100.1", "metric", "100"],
    ["route", "replace", "default", "via", "192.0.2.4", "src", "192.0.2.77", "metric", "100"],
    ["route", "show", "default"],
    ["route", "del", "default"],
    ["route", "del", "default"],
    ["addr", "del", "192.0.2.2/24", "dev", "v0"],
    ["addr", "add", "192.0.2.4/24", "brd", "+", "dev", "v0"],
    ["addr", "add", "192.0.2.5/24", "dev", "v0"],
    ["addr", "flush", "v0"],
    ["-4", "addr", "show", "dev", "v0"],
    ["link", "set", "dev", "v0", "down"],
    ["link", "set", "v0", "name", "wan0", "mtu", "1400"],
    ["link", "show", "dev", "wan0"],
    ["route"],
    ["addr", "add", "192.0.2.2/24", "dev", "nosuch0"],
  ]
  guard let transcript = ip_session(ctx, commands)? else {
    test.skip("the kernel refuses unprivileged user and network namespaces")
    return
  }
  assert transcript == """$ link set dev v0 up
rc=0
$ link set dev v1 up
rc=0
$ addr add 192.0.2.2/24 broadcast 192.0.2.255 dev v0
rc=0
$ addr add 192.0.2.2/24 dev v0
2> RTNETLINK answers: File exists
rc=2
$ route add default via 192.0.2.1 dev v0 metric 100
rc=0
$ route add 203.0.113.0/24 dev v0
rc=0
$ -4 addr show dev v0
N: v0@v1: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc noqueue state UP group default qlen 1000
    inet 192.0.2.2/24 brd 192.0.2.255 scope global v0
       valid_lft forever preferred_lft forever
rc=0
$ -br a show to 192.0.2.0/24
v0@v1            UP             192.0.2.2/24 \nrc=0
$ -o -4 a s v0
N: v0    inet 192.0.2.2/24 brd 192.0.2.255 scope global v0\\       valid_lft forever preferred_lft forever
rc=0
$ r
default via 192.0.2.1 dev v0 metric 100 \n192.0.2.0/24 dev v0 proto kernel scope link src 192.0.2.2 \n203.0.113.0/24 dev v0 scope link \nrc=0
$ r show 203.0.113.0/24
203.0.113.0/24 dev v0 scope link \nrc=0
$ route get 203.0.113.5
203.0.113.5 dev v0 src 192.0.2.2 uid 0 \n    cache \nrc=0
$ route replace default via 192.0.2.3 metric 100
rc=0
$ route show default
default via 192.0.2.3 dev v0 metric 100 \nrc=0
$ route replace default via 198.51.100.1 metric 100
2> RTNETLINK answers: Network is unreachable
rc=2
$ route replace default via 192.0.2.4 src 192.0.2.77 metric 100
2> RTNETLINK answers: Invalid argument
rc=2
$ route show default
default via 192.0.2.3 dev v0 metric 100 \nrc=0
$ route del default
rc=0
$ route del default
2> ip: no route matches "default"
rc=1
$ addr del 192.0.2.2/24 dev v0
rc=0
$ addr add 192.0.2.4/24 brd + dev v0
rc=0
$ addr add 192.0.2.5/24 dev v0
rc=0
$ addr flush v0
rc=0
$ -4 addr show dev v0
rc=0
$ link set dev v0 down
rc=0
$ link set v0 name wan0 mtu 1400
rc=0
$ link show dev wan0
N: wan0@v1: <BROADCAST,MULTICAST> mtu 1400 qdisc noqueue state DOWN mode DEFAULT group default qlen 1000
    link/ether 02:00:00:00:00:02 brd ff:ff:ff:ff:ff:ff
rc=0
$ route
rc=0
$ addr add 192.0.2.2/24 dev nosuch0
2> ip: cannot find device "nosuch0"
rc=1
""", transcript
}

test test_ip_changes_ipv6_addresses_and_routes { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("network namespaces are Linux-only")
    return
  }
  guard p"/proc/net/if_inet6".exists() else {
    test.skip("this kernel has no IPv6")
    return
  }
  let commands = [
    ["link", "set", "dev", "v0", "up"],
    ["link", "set", "dev", "v1", "up"],
    ["addr", "add", "2001:db8::2/64", "dev", "v0"],
    ["route", "add", "2001:db8:5::/48", "via", "2001:db8::1", "dev", "v0"],
    ["addr", "show", "dev", "v0"],
    ["-6", "route"],
    # The kernel gives an IPv6 route a metric of its own when the command names none.
    ["route", "replace", "2001:db8:5::/48", "via", "2001:db8::9", "dev", "v0"],
    ["-6", "route", "show", "2001:db8:5::/48"],
    ["route", "replace", "2001:db8:5::/48", "via", "2001:db8:7::1", "dev", "v0"],
    ["-6", "route", "show", "2001:db8:5::/48"],
    ["addr", "flush", "dev", "v0"],
    ["addr", "show", "dev", "v0"],
    ["-6", "route"],
  ]
  guard let transcript = ip_session(ctx, commands)? else {
    test.skip("the kernel refuses unprivileged user and network namespaces")
    return
  }
  assert transcript == """$ link set dev v0 up
rc=0
$ link set dev v1 up
rc=0
$ addr add 2001:db8::2/64 dev v0
rc=0
$ route add 2001:db8:5::/48 via 2001:db8::1 dev v0
rc=0
$ addr show dev v0
N: v0@v1: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc noqueue state UP group default qlen 1000
    link/ether 02:00:00:00:00:02 brd ff:ff:ff:ff:ff:ff
    inet6 2001:db8::2/64 scope global \n       valid_lft forever preferred_lft forever
    inet6 fe80::ff:fe00:2/64 scope link \n       valid_lft forever preferred_lft forever
rc=0
$ -6 route
2001:db8::/64 dev v0 proto kernel metric 256 pref medium
2001:db8:5::/48 via 2001:db8::1 dev v0 metric 1024 pref medium
fe80::/64 dev v1 proto kernel metric 256 pref medium
fe80::/64 dev v0 proto kernel metric 256 pref medium
rc=0
$ route replace 2001:db8:5::/48 via 2001:db8::9 dev v0
rc=0
$ -6 route show 2001:db8:5::/48
2001:db8:5::/48 via 2001:db8::9 dev v0 metric 1024 pref medium
rc=0
$ route replace 2001:db8:5::/48 via 2001:db8:7::1 dev v0
2> RTNETLINK answers: No route to host
rc=2
$ -6 route show 2001:db8:5::/48
2001:db8:5::/48 via 2001:db8::9 dev v0 metric 1024 pref medium
rc=0
$ addr flush dev v0
rc=0
$ addr show dev v0
N: v0@v1: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc noqueue state UP group default qlen 1000
    link/ether 02:00:00:00:00:02 brd ff:ff:ff:ff:ff:ff
rc=0
$ -6 route
2001:db8:5::/48 via 2001:db8::9 dev v0 metric 1024 pref medium
fe80::/64 dev v1 proto kernel metric 256 pref medium
rc=0
""", transcript
}

test test_ip_shortens_words_and_reports_what_it_does_not_know { |ctx|
  let whole = ip_output(ctx, ["address", "show"])
  for argv in [["a"], ["a", "s"], ["ad", "list"], ["addr", "lst"]] {
    assert ip_output(ctx, argv) == whole, argv.join(" ")
  }
  assert ip_output(ctx, ["r"]) == ip_output(ctx, ["route", "show"])
  assert ip_output(ctx, ["l"]) == ip_output(ctx, ["link", "show"])
  assert ip_output(ctx, ["a", "show", "eth0"]) == ip_output(ctx, ["addr", "show", "dev", "eth0"])
  assert ip_output(ctx, ["--brief", "address"]) == ip_output(ctx, ["-br", "a"])

  test.linux_fake(ctx)
  let source = fp"{ctx.core_dir}/ip.xsh".read_text()?
  for case in [
    {args: ["a", "show", "nosuch"], status: 1, err: "Device \"nosuch\" does not exist.\n"},
    {args: ["foo"], status: 1, err: "Object \"foo\" is unknown, try \"ip help\".\n"},
    {args: ["r", "foo"], status: 255, err: "Command \"foo\" is unknown, try \"ip route help\".\n"},
    {args: ["--bogus", "a"], status: 255, err: "Option \"--bogus\" is unknown, try \"ip -help\".\n"},
    {args: ["addr", "show", "dev"], status: 255, err: "Command line is not complete. Try option \"help\"\n"},
    {args: ["r", "show", "192.0.2.0/33"], status: 1, err: "Error: any valid prefix is expected rather than \"192.0.2.0/33\".\n"},
  ] {
    let output = test.run_script(ctx, source, args: case.args, env: {}, stdin: b"")?
    assert output.stderr == case.err, output.stderr
    assert output.status == case.status, case.args.join(" ")
  }
}

test test_ip_prints_a_learned_ipv6_route {
  let view: ip_show.View = ip_show.View(family: "inet6", narrow: false, brief: false, oneline: false, stats: false, color: false)
  let known: ip_show.Known = ip_show.Known(device: false, protocol: false, table: false, scope: false, gateway: false)
  let route: LinuxNetworkRoute = {
    family: "inet6", destination_prefix_length: 0, source_prefix_length: 0, destination: null, source: null, gateway: "fe80::1",
    preferred_source: null, output_ifindex: 2, input_ifindex: null, table: 254, tos: 0, priority: 1024, route_type: 1, protocol: 9,
    scope: 0, flags: 0, nexthops: [],
    attributes: [
      {kind: 8, data: bytes.concat([bytes.pack_le(8, 2)?, bytes.pack_le(10, 2)?, bytes.pack_le(64, 4)?])},
      {kind: 12, data: bytes.concat([bytes.zero(8)?, bytes.pack_le(179500, 4)?, bytes.zero(20)?])},
      {kind: 20, data: b"\x00"},
    ],
  }
  var names: Map[Int, Str] = {[2]: "eth0"}
  assert ip_show.route_entry(view, route, names, known) == "default via fe80::1 dev eth0 proto ra metric 1024 expires 1795sec hoplimit 64 pref medium"
}
