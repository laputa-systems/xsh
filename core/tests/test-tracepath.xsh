use core.lib.icmp
use core.lib.tracepath as pathlib

# tracepath over loopback: the destination answers with ICMP port unreachable
# from the first hop. The layouts are the ones iputils prints; round-trip
# times vary and are compared by shape.

type Ran = {status: Int, stdout: Str, stderr: Str}

const HOP_V4 = rx"^ 1:  127\.0\.0\.1 +[0-9]+\.[0-9]{3}ms reached$"

proc tracepath(ctx: TestContext, args: List[Str]) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "tracepath")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let entry = fp"{ctx.core_dir}/tracepath.xsh"
  let argv = [ctx.xsh_bin.display(), entry.display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", out, err, timeout: 40s)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

# Linux EPROTONOSUPPORT and EAFNOSUPPORT mean the family cannot do UDP.
pure udp_family_unavailable(errno: Int?) -> Bool {
  errno == 93 or errno == 97
}

# Linux EADDRNOTAVAIL is distinct from a failed socket or an occupied port.
pure loopback_address_unavailable(errno: Int?) -> Bool {
  errno == 99
}

# Skip only for the expected host limitation, not for a fixture error.
proc need_loopback(family: Str) [process, env, net, error] {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires a UDP socket for the requested address family")
    return
  }
  let c = linux.net_constants()
  let domain = if family == "inet6" { c.AF_INET6 } else { c.AF_INET }
  let address = if family == "inet6" { "::1" } else { "127.0.0.1" }
  let probe = linux.socket(domain, c.SOCK_DGRAM) ?? { |failure|
    assert udp_family_unavailable(failure.errno), failure.message
    eprint f"could not open a UDP probe for {family}"
    test.skip("requires a UDP socket for the requested address family")
    return
  }
  defer unix.close_fd(probe)
  if let Err(failure) = linux.bind(probe, {family: family, address: address, port: 0}) {
    assert loopback_address_unavailable(failure.errno), failure.message
    eprint f"could not bind the {family} loopback probe to {address}"
    test.skip("requires a configured loopback address")
  }
  Ok()
}

test test_tracepath_only_skips_for_an_unavailable_udp_family_or_loopback_address {
  assert udp_family_unavailable(93)
  assert udp_family_unavailable(97)
  assert loopback_address_unavailable(99)
  assert ! udp_family_unavailable(99)
  assert ! loopback_address_unavailable(97)

  # Missing errno, EACCES, EMFILE and EADDRINUSE are not unavailable addresses.
  assert ! udp_family_unavailable(null)
  assert ! loopback_address_unavailable(null)
  for errno in [13, 24, 98] {
    assert ! udp_family_unavailable(errno)
    assert ! loopback_address_unavailable(errno)
  }
}

test test_tracepath_clock_does_not_receive_its_own_probes {
  need_loopback("inet")

  let original = icmp.open_clock()?
  assert original.fd >= 0
  let port = linux.getsockname(original.fd)?.port
  let safe_base = if port > 64 { 1 } else { port + 1 }
  let same = pathlib.clock_outside_probe_ports(original, safe_base)?
  assert same == original

  let replacement = pathlib.clock_outside_probe_ports(same, port)?
  defer { if replacement.fd >= 0 { unix.close_fd(replacement.fd) } }
  # Descriptor numbers are process-wide and may already have been reused by
  # a sibling test. Check the live replacement's port and usable clock instead.
  if replacement.fd >= 0 {
    let replacement_port = linux.getsockname(replacement.fd)?.port
    assert replacement_port < port or replacement_port >= port + 64
    assert icmp.clock_ns(replacement)? > 0
  }

  let coarse = icmp.Clock(-1, b"")
  assert pathlib.clock_outside_probe_ports(coarse, 65535)? == coarse
}

test test_tracepath_reaches_the_loopback_destination_in_one_hop { |ctx|
  need_loopback("inet")
  # Keep the fixture's probes outside Linux's usual ephemeral port range.
  let ran = tracepath(ctx, ["-n", "-p", "5100", "127.0.0.1"])?
  assert ran.status == 0, ran.stderr
  assert ran.stderr == ""
  let lines = ran.stdout.split("\n")
  assert lines.len() == 3, ran.stdout
  assert HOP_V4.matches(lines[0]), lines[0]
  # The host name occupies a fixed 52-column field, then the right-aligned time.
  assert lines[0].byte_len() == 74
  assert lines[1] == "     Resume: pmtu 65535 hops 1 back 1 "
  assert lines[2] == ""
}

test test_tracepath_packet_length_sets_the_path_mtu { |ctx|
  need_loopback("inet")
  let ran = tracepath(ctx, ["-n", "-p", "5200", "-l", "100", "127.0.0.1"])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout.split("\n")[1] == "     Resume: pmtu 100 hops 1 back 1 "
}

test test_tracepath_names_the_hop_with_b_and_accepts_a_port { |ctx|
  need_loopback("inet")
  let both = tracepath(ctx, ["-b", "-p", "5000", "127.0.0.1"])?
  assert both.status == 0, both.stderr
  assert rx"^ 1:  [^ ]+ \(127\.0\.0\.1\) +[0-9]+\.[0-9]{3}ms reached$".matches(both.stdout.split("\n")[0]), both.stdout
  let slash = tracepath(ctx, ["-n", "127.0.0.1/5000"])?
  assert slash.status == 0, slash.stderr
  assert HOP_V4.matches(slash.stdout.split("\n")[0]), slash.stdout
}

test test_tracepath_stops_at_the_hop_limit { |ctx|
  need_loopback("inet")
  let ran = tracepath(ctx, ["-n", "-m", "0", "127.0.0.1"])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "     Too many hops: pmtu 65535\n     Resume: pmtu 65535 \n", ran.stdout
}

test test_tracepath_discovers_the_ipv6_loopback_mtu { |ctx|
  need_loopback("inet6")
  let ran = tracepath(ctx, ["-n", "-p", "5300", "::1"])?
  assert ran.status == 0, ran.stderr
  let lines = ran.stdout.split("\n")
  # The first probe is larger than the interface MTU: the local stack reports
  # the MTU and the hop is probed again at that size.
  let reached = [line for line in lines if rx"^ 1:  ::1 +[0-9]+\.[0-9]{3}ms reached$".matches(line)]
  assert reached.len() >= 1, ran.stdout
  assert rx"^     Resume: pmtu [0-9]+ hops 1 back 1 $".matches(lines[-2]), ran.stdout
  for line in lines {
    if line.starts_with(" 1?:") {
      assert rx"^ 1\?: \[LOCALHOST\] +[0-9]+\.[0-9]{3}ms pmtu [0-9]+$".matches(line), line
    }
  }
}

test test_tracepath_reports_a_send_failure_to_a_broadcast_address { |ctx|
  need_loopback("inet")
  let ran = tracepath(ctx, ["-n", "127.255.255.255"])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == " 1:  send failed\n     Resume: pmtu 65535 \n", ran.stdout
}

test test_tracepath_rejects_bad_values_and_prints_usage { |ctx|
  for case in [
    {args: ["-l", "5", "127.0.0.1"], status: 1, stderr: "tracepath: pktlen must be within: 28 < value <= 2147483647\n"},
    {args: ["-p", "x", "127.0.0.1"], status: 1, stderr: "tracepath: invalid argument: 'x'\n"},
    {args: ["-m", "-1", "127.0.0.1"], status: 1, stderr: "tracepath: invalid argument: '-1': out of range: 0 <= value <= 255\n"},
    {args: ["-4", "-6", "127.0.0.1"], status: 1, stderr: "tracepath: Only one -4 or -6 option may be specified\n"},
    {args: ["nosuchhost.invalid"], status: 1, stderr: "tracepath: nosuchhost.invalid: Name or service not known\n"},
  ] {
    let ran = tracepath(ctx, case.args)?
    assert ran.status == case.status, f"{case.args.join(" ")}: status {ran.status}"
    assert ran.stderr == case.stderr, f"{case.args.join(" ")}: {ran.stderr}"
    assert ran.stdout == ""
  }
  for args in [[], ["-h"]] {
    let ran = tracepath(ctx, args)?
    assert ran.status == 255
    assert ran.stdout == ""
    assert ran.stderr.starts_with("\nUsage\n  tracepath [options] <destination>\n"), ran.stderr
  }
  let unknown = tracepath(ctx, ["-z", "127.0.0.1"])?
  assert unknown.status == 255
  assert unknown.stderr.starts_with("tracepath: invalid option -- 'z'\n"), unknown.stderr
  let version = tracepath(ctx, ["-V"])?
  assert version.status == 0
  assert rx"^tracepath \(XSH core\) ".matches(version.stdout), version.stdout
}
