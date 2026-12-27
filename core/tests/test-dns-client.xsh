use core.lib.dns_client
use core.tests.support.dns_loopback

const SKIP = "Perl is needed for the name server"

type Ran = {out: Str, err: Str, status: Int}

proc asked(ctx: TestContext, tool: Str, args: List[Str]) [process, error] -> Result[Ran] {
  let ran = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/{tool}.xsh" -- @args
  Ok({out: ran.stdout, err: ran.stderr, status: ran.status.exit_code()?})
}

# The words that make each program ask the server for NAME.
pure words(tool: Str, server: dns_loopback.Server, name: Str, kind: Str) -> List[Str] {
  match tool {
    "dig" => [f"@{server.host}", "-p", server.port, "+time=2", "+tries=1", "+short", name, kind]
    "host" => ["-p", server.port, "-W", "2", "-R", "1", "-t", kind, name, server.host]
    else => [f"-port={server.port}", "-timeout=2", "-retry=0", f"-type={kind}", name, server.host]
  }
}

test test_dns_takes_no_answer_from_another_host { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  for tool in ["dig", "host", "nslookup"] {
    let ran = asked(ctx, tool, words(tool, fixture, "forged.test", "A"))?
    assert ran.status == 0 and "192.0.2.60" in ran.out and "203.0.113.66" not in ran.out, f"{tool}: {ran.out}{ran.err}"
  }
  # Another spelling of the address, and no address at all, still name the server.
  let both = net.udp_bind("::", 0)
  if let Ok(socket) = both { socket.close() }
  for host in if both is Ok(_) { ["0.0.0.0", "::ffff:127.0.0.1", "::ffff:7f00:1"] } else { ["0.0.0.0"] } {
    let ran = asked(ctx, "dig", words("dig", {...fixture, host}, "plain.test", "A"))?
    assert ran.out == "192.0.2.40\n", f"{host}: {ran.out}{ran.err}"
  }
}

test test_dns_refuses_an_answer_over_tcp_without_its_question { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  for tool in ["dig", "host", "nslookup"] {
    let ran = asked(ctx, tool, words(tool, fixture, "cut.test", "A"))?
    assert ran.status != 0 and "answer to another question" in ran.out, f"{tool}: {ran.out}{ran.err}"
    assert ran.err == "", ran.err
  }
}

test test_dns_escapes_what_a_server_sends { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  for tool in ["dig", "host", "nslookup"] {
    let ran = asked(ctx, tool, words(tool, fixture, "caa.example.test", "CAA"))?
    assert "0 is\\027]0\\059x\\007\\ \\\"e \"ca\\027[2J\"" in ran.out.replace(";", with: "\\059"), f"{tool}: {ran.out}"
    assert "\x1b" not in ran.out and "\x07" not in ran.out, tool
  }
}

test test_dns_refuses_a_zone_transfer { |ctx|
  for case in [
    {tool: "dig", args: ["@127.0.0.1", "example.test", "AXFR"], status: 1, word: "AXFR"},
    {tool: "dig", args: ["@127.0.0.1", "example.test", "-t", "axfr"], status: 1, word: "axfr"},
    {tool: "dig", args: ["@127.0.0.1", "example.test", "IXFR=7"], status: 1, word: "IXFR=7"},
    {tool: "dig", args: ["@127.0.0.1", "example.test", "TYPE252"], status: 1, word: "TYPE252"},
    {tool: "host", args: ["-t", "AXFR", "example.test", "127.0.0.1"], status: 2, word: "AXFR"},
    {tool: "nslookup", args: ["-type=ixfr", "example.test", "127.0.0.1"], status: 1, word: "ixfr"},
  ] {
    let ran = asked(ctx, case.tool, case.args)?
    assert ran.status == case.status and ran.out == "", f"{case.tool}: {ran.out}"
    assert f"{case.word}: zone transfers are not supported\n" in ran.err, ran.err
  }
}

test test_dns_client_tries_the_domains_only_for_a_name_without_dots {
  let configuration = "nameserver 127.0.0.1\ndomain old.test\nsearch one.test two.test. .\n"
  assert dns_client.names_to_try("web", configuration) == ["web.one.test", "web.two.test", "web"]
  assert dns_client.names_to_try("web.site", configuration) == ["web.site"]
  assert dns_client.names_to_try("web.", configuration) == ["web."]
  assert dns_client.names_to_try("web", "nameserver 127.0.0.1\n") == ["web"]
  let more = configuration + "options timeout:2 ndots:2\n"
  assert dns_client.names_to_try("web.site", more) == ["web.site.one.test", "web.site.two.test", "web.site"]
  assert dns_client.names_to_try("web.site.org", more) == ["web.site.org"]
}
