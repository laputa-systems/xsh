use core.tests.support.dns_loopback

const SKIP = "Perl is needed for the name server"

test test_host_localhost { |ctx|
  if env.bool("XSH_SKIP_NET_TESTS") {
    test.skip("net feature disabled")
  }

  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/host.xsh" -- localhost
  assert "localhost" in output
}

test test_host_type_and_usage { |ctx|
  if env.bool("XSH_SKIP_NET_TESTS") {
    test.skip("net feature disabled")
  }

  let typed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/host.xsh" -- -t A localhost
  assert "localhost" in typed
  assert "localhost has address 127.0.0.1\n" in typed, typed
  let err = test.temp_path(ctx, name: "host.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/host.xsh" -- localhost extra third 2> $err
  assert ! status.exited_with(0)
  assert "expected NAME [SERVER]" in err.read_text()?
}

test test_host_answers_as_host_does { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  for case in [
    {
      args: ["example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test has address 192.0.2.10\nexample.test has address 192.0.2.11\nexample.test has IPv6 address 2001:db8::10\nexample.test mail is handled by 10 mail.example.test.\nexample.test mail is handled by 20 mail2.example.test.\n",
    },
    {
      args: ["www.example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nwww.example.test is an alias for example.test.\nexample.test has address 192.0.2.10\nexample.test has address 192.0.2.11\nexample.test has IPv6 address 2001:db8::10\nexample.test mail is handled by 10 mail.example.test.\nexample.test mail is handled by 20 mail2.example.test.\n",
    },
    {
      args: ["loop.example.test"],
      status: 1,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nHost loop.example.test not found: 3(NXDOMAIN)\n",
    },
    {
      args: ["gone.example.test"],
      status: 1,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nHost gone.example.test not found: 3(NXDOMAIN)\n",
    },
    {
      args: ["txt.example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n",
    },
    {
      args: ["192.0.2.10"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n10.2.0.192.in-addr.arpa domain name pointer host10.example.test.\n",
    },
    {
      args: ["192.0.2.99"],
      status: 1,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nHost 99.2.0.192.in-addr.arpa. not found: 3(NXDOMAIN)\n",
    },
    {
      args: ["2001:db8::10"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n0.1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa domain name pointer host10.example.test.\n",
    },
    {
      args: ["-t", "MX", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test mail is handled by 10 mail.example.test.\nexample.test mail is handled by 20 mail2.example.test.\n",
    },
    {
      args: ["-t", "TXT", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test descriptive text \"v=spf1 -all\"\nexample.test descriptive text \"two \\\"parts\\\"\" \"here; \\\\ \\009\\200\"\n",
    },
    {
      args: ["-t", "SOA", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test has SOA record ns1.example.test. hostmaster.example.test. 2026122701 7200 3600 1209600 300\n",
    },
    {
      args: ["-t", "NS", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test name server ns1.example.test.\nexample.test name server ns2.example.test.\n",
    },
    {
      args: ["-t", "PTR", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test has no PTR record\n",
    },
    {
      args: ["-t", "SRV", "_sip._tcp.example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n_sip._tcp.example.test has SRV record 5 10 5060 sip.example.test.\n",
    },
    {
      args: ["-t", "CAA", "example.test"],
      status: 0,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nexample.test has CAA record 0 issue \"ca.example.test\"\n",
    },
    {
      args: ["refused.test"],
      status: 1,
      out: "Using domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\nHost refused.test not found: 5(REFUSED)\n",
    },
    {
      args: ["-a", "v4.example.test"],
      status: 0,
      out: "Trying \"v4.example.test\"\nUsing domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 1, AUTHORITY: 0, ADDITIONAL: 0\n\n;; QUESTION SECTION:\n;v4.example.test.\t\tIN\tANY\n\n;; ANSWER SECTION:\nv4.example.test.\t60\tIN\tA\t192.0.2.30\n\nReceived 49 bytes from 127.0.0.1#PORT in N ms\n",
    },
    {
      args: ["-v", "-t", "A", "v4.example.test"],
      status: 0,
      out: "Trying \"v4.example.test\"\nUsing domain server:\nName: 127.0.0.1\nAddress: 127.0.0.1#PORT\nAliases: \n\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 1, AUTHORITY: 0, ADDITIONAL: 0\n\n;; QUESTION SECTION:\n;v4.example.test.\t\tIN\tA\n\n;; ANSWER SECTION:\nv4.example.test.\t60\tIN\tA\t192.0.2.30\n\nReceived 49 bytes from 127.0.0.1#PORT in N ms\n",
    },
    {
      args: ["silent.test"],
      status: 1,
      out: ";; communications error to 127.0.0.1#PORT: timed out\n;; communications error to 127.0.0.1#PORT: timed out\n;; no servers could be reached\n",
    },
  ] {
    let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/host.xsh" -- -p ${fixture.port} -W 1 @(case.args) ${fixture.host}
    let seen = dns_loopback.steady(result.stdout + result.stderr, fixture)
    assert result.status.exited_with(case.status), seen
    assert seen == case.out, f"{case.args.join(" ")}\n{seen}"
  }
}
