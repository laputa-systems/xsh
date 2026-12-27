use core.lib.dns_message
use core.lib.net_diagnostics as diagnostics
use core.tests.support.dns_loopback

const SKIP = "Perl is needed for the name server"

test test_dig_options {
  let opts = diagnostics.dig_options(["@127.0.0.1", "-p", "5353", "+short", "+time=1", "+tries=2", "fixture.test", "AAAA"])?
  assert opts.server == "127.0.0.1"
  assert opts.port == 5353
  let lookup = opts.lookups[0]
  assert lookup.name == "fixture.test"
  assert lookup.record == "AAAA"
  assert lookup.short
  assert lookup.timeout == 1s
  assert lookup.attempts == 2
  assert diagnostics.dig_options(["+trace", "fixture.test"]) is Err(_)
}

test test_dig_options_belong_to_the_name_before_them {
  let opts = diagnostics.dig_options(["+noall", "one.test", "MX", "+answer", "two.test", "-x", "192.0.2.10", "+norec"])?
  assert [f"{item.name} {item.record} {item.answer} {item.recurse}" for item in opts.lookups] == [
    "one.test MX true true",
    "two.test A false true",
    "10.2.0.192.in-addr.arpa. PTR false false",
  ]
  assert diagnostics.dig_options([])?.lookups[0].record == "NS"
  for wrong in [["+time", "a.test"], ["+tries=0", "a.test"], ["-p", "0", "a.test"], ["-x", "a.test"], ["-t", "NONE", "a.test"], ["+t=1", "a.test"], ["@", "a.test"]] {
    assert diagnostics.dig_options(wrong) is Err(_), wrong.join(" ")
  }
}

test test_dig_answer_presentation {
  let answer = dns_message.ResourceRecord(name: "fixture.test.", kind: 1, class: 1, ttl: 60, data: "192.0.2.10", parts: ["192.0.2.10"])
  assert diagnostics.record_text(answer) == "fixture.test.\t\t60\tIN\tA\t192.0.2.10"
}

test test_dig_reads_no_broken_message {
  let question = dns_message.encode(
    dns_message.Query(id: 7, name: "a.test", kind: 1, class: 1, recurse: true, edns: null),
  )?
  assert question.hex() == "00070100000100000000000001610474657374000001" + "0001"
  assert dns_message.decode(question)?.questions[0].name == "a.test."
  for length in range(question.len()) {
    assert dns_message.decode(question.slice(0, length:)) is Err(_), f"{length}"
  }
  # A name that points at itself, and one that points ahead.
  let head = b"\x00\x07\x81\x80\x00\x01\x00\x00\x00\x00\x00\x00"
  assert dns_message.decode(bytes.concat([head, b"\xc0\x0c\x00\x01\x00\x01"])) is Err(_)
  assert dns_message.decode(bytes.concat([head, b"\xc0\x20\x00\x01\x00\x01"])) is Err(_)
  for name in ["a..test", ".test", "x".repeat(64)? + ".test", "abcdefgh.".repeat(29)?] {
    assert dns_message.encode_name(name) is Err(_), name
  }
  assert dns_message.encode_name("a\\.b\\032c.test")? == b"\x05a.b c\x04test\x00"
}

test test_dig_usage_error_exits_with_status { |ctx|
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/dig.xsh" -- +unsupported fixture.test
  assert result.status.exited_with(1)
  assert result.stdout == ""
  assert result.stderr == "dig: unsupported modifier '+unsupported'\nTry 'dig --help' for more information.\n", result.stderr
}

test test_dig_owned_dns_server { |ctx|
  let server = env.get_or("XSH_DNS_TEST_SERVER", "")?
  if server == "" { test.skip("requires the owned loopback DNS fixture"); return }
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/dig.xsh" -- f"@{server}" +short fixture.test A
  assert result.status.exited_with(0), result.stderr
  assert result.stdout == "192.0.2.10\n"
}

test test_dig_answers_as_dig_does { |ctx|
  let server = dns_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  for case in [
    {
      args: ["example.test"],
      status: 0,
      out: "\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 example.test\n; (1 server found)\n;; global options: +cmd\n;; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 2, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;example.test.\t\t\tIN\tA\n\n;; ANSWER SECTION:\nexample.test.\t\t300\tIN\tA\t192.0.2.10\nexample.test.\t\t300\tIN\tA\t192.0.2.11\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (UDP)\nWHEN\n;; MSG SIZE  rcvd: 73\n\n",
    },
    {
      args: ["www.example.test"],
      status: 0,
      out: "\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 www.example.test\n; (1 server found)\n;; global options: +cmd\n;; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 3, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;www.example.test.\t\tIN\tA\n\n;; ANSWER SECTION:\nwww.example.test.\t120\tIN\tCNAME\texample.test.\nexample.test.\t\t300\tIN\tA\t192.0.2.10\nexample.test.\t\t300\tIN\tA\t192.0.2.11\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (UDP)\nWHEN\n;; MSG SIZE  rcvd: 127\n\n",
    },
    {
      args: ["gone.example.test"],
      status: 0,
      out: "\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 gone.example.test\n; (1 server found)\n;; global options: +cmd\n;; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NXDOMAIN, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 0, AUTHORITY: 1, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;gone.example.test.\t\tIN\tA\n\n;; AUTHORITY SECTION:\nexample.test.\t\t300\tIN\tSOA\tns1.example.test. hostmaster.example.test. 2026122701 7200 3600 1209600 300\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (UDP)\nWHEN\n;; MSG SIZE  rcvd: 133\n\n",
    },
    {
      args: ["big.example.test", "TXT", "+noanswer"],
      status: 0,
      out: ";; Truncated, retrying in TCP mode.\n\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 big.example.test TXT +noanswer\n; (1 server found)\n;; global options: +cmd\n;; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 12, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;big.example.test.\t\tIN\tTXT\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (TCP)\nWHEN\n;; MSG SIZE  rcvd: 2688\n\n",
    },
    {
      args: ["example.test", "MX", "v4.example.test", "+nostats", "+nocmd"],
      status: 0,
      out: ";; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 2, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;example.test.\t\t\tIN\tMX\n\n;; ANSWER SECTION:\nexample.test.\t\t3600\tIN\tMX\t10 mail.example.test.\nexample.test.\t\t3600\tIN\tMX\t20 mail2.example.test.\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (UDP)\nWHEN\n;; MSG SIZE  rcvd: 108\n\n;; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 1, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n;; QUESTION SECTION:\n;v4.example.test.\t\tIN\tA\n\n;; ANSWER SECTION:\nv4.example.test.\t60\tIN\tA\t192.0.2.30\n\n",
    },
    {
      args: ["example.test", "ANY", "+noall", "+answer"],
      status: 0,
      out: "example.test.\t\t300\tIN\tA\t192.0.2.10\nexample.test.\t\t300\tIN\tA\t192.0.2.11\nexample.test.\t\t60\tIN\tAAAA\t2001:db8::10\nexample.test.\t\t3600\tIN\tMX\t10 mail.example.test.\nexample.test.\t\t3600\tIN\tMX\t20 mail2.example.test.\nexample.test.\t\t3600\tIN\tTXT\t\"v=spf1 -all\"\nexample.test.\t\t3600\tIN\tTXT\t\"two \\\"parts\\\"\" \"here; \\\\ \\009\\200\"\nexample.test.\t\t86400\tIN\tNS\tns1.example.test.\nexample.test.\t\t86400\tIN\tNS\tns2.example.test.\nexample.test.\t\t3600\tIN\tSOA\tns1.example.test. hostmaster.example.test. 2026122701 7200 3600 1209600 300\nexample.test.\t\t3600\tIN\tCAA\t0 issue \"ca.example.test\"\n",
    },
    {
      args: ["sec.example.test", "ANY", "+noall", "+answer"],
      status: 0,
      out: "sec.example.test.\t60\tIN\tDS\t12345 13 2 CDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCD CDCDCDCD\nsec.example.test.\t60\tIN\tDNSKEY\t257 3 13 a2tra2tra2tra2tra2tra2tra2tra2tra2tra2tra2tra2tra2tra2tr a2tra2tra2tra2tra2tra2tra2traw==\nsec.example.test.\t60\tIN\tRRSIG\tA 13 3 60 20270101000000 20261118110640 4711 example.test. c3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nz c3Nzc3Nzc3Nzc3Nzc3Nzc3Nzc3Nzcw==\nsec.example.test.\t60\tIN\tNSEC\tnext.example.test. A AAAA RRSIG NSEC\nsec.example.test.\t60\tIN\tTLSA\t3 1 1 EFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEFEF EFEFEFEF\nsec.example.test.\t60\tIN\tNAPTR\t100 10 \"U\" \"E2U+sip\" \"!^.*$!sip:info@example.test!\" .\nsec.example.test.\t60\tIN\tHINFO\t\"PC\" \"Linux\"\nsec.example.test.\t60\tIN\tNSEC3PARAM 1 0 10 6162\nsec.example.test.\t60\tIN\tHTTPS\t1 svc.example.test. alpn=\"h2,h3\" port=8443 ipv4hint=192.0.2.1 ipv6hint=2001:db8::1\n",
    },
    {
      args: ["-x", "192.0.2.10", "+noall", "+answer"],
      status: 0,
      out: "10.2.0.192.in-addr.arpa. 60\tIN\tPTR\thost10.example.test.\n",
    },
    {
      args: ["-x", "2001:db8::10", "+noall", "+question", "+answer"],
      status: 0,
      out: ";0.1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa. IN PTR\n0.1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa. 60 IN\tPTR host10.example.test.\n",
    },
    {
      args: ["example.test", "MX", "+noall", "+answer", "+nottlid"],
      status: 0,
      out: "example.test.\t\tIN\tMX\t10 mail.example.test.\nexample.test.\t\tIN\tMX\t20 mail2.example.test.\n",
    },
    {
      args: ["example.test", "MX", "+nocomments"],
      status: 0,
      out: "\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 example.test MX +nocomments\n; (1 server found)\n;; global options: +cmd\n;example.test.\t\t\tIN\tMX\nexample.test.\t\t3600\tIN\tMX\t10 mail.example.test.\nexample.test.\t\t3600\tIN\tMX\t20 mail2.example.test.\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (UDP)\nWHEN\n;; MSG SIZE  rcvd: 108\n\n",
    },
    {
      args: ["+short", "www.example.test", "example.test", "MX"],
      status: 0,
      out: "example.test.\n192.0.2.10\n192.0.2.11\n10 mail.example.test.\n20 mail2.example.test.\n",
    },
    {
      args: ["+short", "gone.example.test"],
      status: 0,
      out: "",
    },
    {
      args: ["refused.test", "+noall", "+comments"],
      status: 0,
      out: ";; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: REFUSED, id: ID\n;; flags: qr rd ra; QUERY: 1, ANSWER: 0, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags:; udp: 1232\n",
    },
    {
      args: ["v4.example.test", "+norecurse", "+dnssec", "+noall", "+comments"],
      status: 0,
      out: ";; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa ra; QUERY: 1, ANSWER: 1, AUTHORITY: 0, ADDITIONAL: 1\n\n;; OPT PSEUDOSECTION:\n; EDNS: version: 0, flags: do; udp: 1232\n",
    },
    {
      args: ["v4.example.test", "+noedns", "+tcp", "+nocmd"],
      status: 0,
      out: ";; Got answer:\n;; ->>HEADER<<- opcode: QUERY, status: NOERROR, id: ID\n;; flags: qr aa rd ra; QUERY: 1, ANSWER: 1, AUTHORITY: 0, ADDITIONAL: 0\n\n;; QUESTION SECTION:\n;v4.example.test.\t\tIN\tA\n\n;; ANSWER SECTION:\nv4.example.test.\t60\tIN\tA\t192.0.2.30\n\n;; Query time: N msec\n;; SERVER: 127.0.0.1#PORT(127.0.0.1) (TCP)\nWHEN\n;; MSG SIZE  rcvd: 49\n\n",
    },
    {
      args: ["silent.test"],
      status: 9,
      out: ";; communications error to 127.0.0.1#PORT: timed out\n\n; <<>> dig <<>> @127.0.0.1 -p PORT +time=1 +tries=1 silent.test\n; (1 server found)\n;; global options: +cmd\n;; no servers could be reached\n",
    },
  ] {
    let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/dig.xsh" -- f"@{fixture.host}" -p ${fixture.port} +time=1 +tries=1 @(case.args)
    let seen = dns_loopback.steady(result.stdout + result.stderr, fixture)
    assert result.status.exited_with(case.status), seen
    assert seen == case.out, f"{case.args.join(" ")}\n{seen}"
  }
}
