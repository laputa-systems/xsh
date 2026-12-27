use core.lib.net_diagnostics as diagnostics
use core.tests.support.dns_loopback

const SKIP = "Perl is needed for the name server"

test test_nslookup_options {
  let opts = diagnostics.nslookup_options(["-type=AAAA", "-port=5353", "-timeout=2", "fixture.test", "127.0.0.1"])?
  assert opts.name == "fixture.test"
  assert opts.record == "AAAA"
  assert opts.server == "127.0.0.1"
  assert opts.port == 5353
  assert opts.timeout == 2s
}

test test_nslookup_owned_dns_server { |ctx|
  let server = env.get_or("XSH_DNS_TEST_SERVER", "")?
  if server == "" { test.skip("requires the owned loopback DNS fixture"); return }
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/nslookup.xsh" -- -type=A fixture.test $server
  assert result.status.exited_with(0), result.stderr
  assert "Name:\tfixture.test" in result.stdout
  assert "Address: 192.0.2.10" in result.stdout
}

test test_nslookup_answers_as_nslookup_does { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  for case in [
    {
      args: ["example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nName:\texample.test\nAddress: 192.0.2.10\nName:\texample.test\nAddress: 192.0.2.11\nName:\texample.test\nAddress: 2001:db8::10\n\n",
    },
    {
      args: ["www.example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nwww.example.test\tcanonical name = example.test.\nName:\texample.test\nAddress: 192.0.2.10\nName:\texample.test\nAddress: 192.0.2.11\nName:\texample.test\nAddress: 2001:db8::10\n\n",
    },
    {
      args: ["gone.example.test"],
      status: 1,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\n** server can't find gone.example.test: NXDOMAIN\n\n",
    },
    {
      args: ["txt.example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\n*** Can't find txt.example.test: No answer\n\n",
    },
    {
      args: ["plain.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nNon-authoritative answer:\nName:\tplain.test\nAddress: 192.0.2.40\n\n",
    },
    {
      args: ["-type=mx", "plain.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nNon-authoritative answer:\nplain.test\tmail exchanger = 5 mx.plain.test.\n\nAuthoritative answers can be found from:\n\n",
    },
    {
      args: ["-type=txt", "plain.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nNon-authoritative answer:\n*** Can't find plain.test: No answer\n\nAuthoritative answers can be found from:\nexample.test\n\torigin = ns1.example.test\n\tmail addr = hostmaster.example.test\n\tserial = 2026122701\n\trefresh = 7200\n\tretry = 3600\n\texpire = 1209600\n\tminimum = 300\n\n",
    },
    {
      args: ["-type=MX", "example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nexample.test\tmail exchanger = 10 mail.example.test.\nexample.test\tmail exchanger = 20 mail2.example.test.\n\n",
    },
    {
      args: ["-type=ns", "example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nexample.test\tnameserver = ns1.example.test.\nexample.test\tnameserver = ns2.example.test.\n\n",
    },
    {
      args: ["-type=txt", "example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nexample.test\ttext = \"v=spf1 -all\"\nexample.test\ttext = \"two \\\"parts\\\"\" \"here; \\\\ \\009\\200\"\n\n",
    },
    {
      args: ["-type=soa", "example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nexample.test\n\torigin = ns1.example.test\n\tmail addr = hostmaster.example.test\n\tserial = 2026122701\n\trefresh = 7200\n\tretry = 3600\n\texpire = 1209600\n\tminimum = 300\n\n",
    },
    {
      args: ["-type=cname", "www.example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\nwww.example.test\tcanonical name = example.test.\n\n",
    },
    {
      args: ["-type=srv", "_sip._tcp.example.test"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\n_sip._tcp.example.test\tservice = 5 10 5060 sip.example.test.\n\n",
    },
    {
      args: ["192.0.2.10"],
      status: 0,
      out: "10.2.0.192.in-addr.arpa\tname = host10.example.test.\n\n",
    },
    {
      args: ["192.0.2.99"],
      status: 1,
      out: "** server can't find 99.2.0.192.in-addr.arpa: NXDOMAIN\n\n",
    },
    {
      args: ["-type=PTR", "192.0.2.10"],
      status: 0,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\n10.2.0.192.in-addr.arpa\tname = host10.example.test.\n\n",
    },
    {
      args: ["refused.test"],
      status: 1,
      out: "Server:\t\t127.0.0.1\nAddress:\t127.0.0.1#PORT\n\n** server can't find refused.test: REFUSED\n\n",
    },
    {
      args: ["silent.test"],
      status: 1,
      out: ";; communications error to 127.0.0.1#PORT: timed out\n;; no servers could be reached\n\n",
    },
  ] {
    let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/nslookup.xsh" -- -port=${fixture.port} -timeout=1 -retry=0 @(case.args) ${fixture.host}
    let seen = dns_loopback.steady(result.stdout + result.stderr, fixture)
    assert result.status.exited_with(case.status), seen
    assert seen == case.out, f"{case.args.join(" ")}\n{seen}"
  }
}
