##! A name server on the loopback interface for the tests of dig, host and
##! nslookup, over UDP and TCP, with one record of nearly every type.
## The server's address, its port, and the process to stop when a test is done.
export type Server = {host: Str, port: Str, handle: ProcessHandle}

const SERVER = r"""
use strict; use warnings; use IO::Socket::INET; use IO::Select;
my ($port_file) = @ARGV;
sub nm { my $n = shift; my $o = ''; $o .= pack('C/a*', $_) for grep { length } split /\./, $n; return $o . "\0"; }
sub txt { return join '', map { pack('C/a*', $_) } @_; }
sub ip6 { return pack('n8', map { hex } split /:/, shift); }
my %T = (A=>1, NS=>2, CNAME=>5, SOA=>6, PTR=>12, MX=>15, TXT=>16, AAAA=>28, SRV=>33, SSHFP=>44, HTTPS=>65, DS=>43, DNSKEY=>48, RRSIG=>46, NSEC=>47, TLSA=>52, NAPTR=>35, HINFO=>13, NSEC3PARAM=>51, CAA=>257);
my $soa = nm('ns1.example.test') . nm('hostmaster.example.test') . pack('N5', 2026122701, 7200, 3600, 1209600, 300);
my %Z = (
  'example.test' => [
    ['A', 300, pack('C4', 192,0,2,10)], ['A', 300, pack('C4', 192,0,2,11)],
    ['AAAA', 60, ip6('2001:db8:0:0:0:0:0:10')],
    ['MX', 3600, pack('n', 10) . nm('mail.example.test')], ['MX', 3600, pack('n', 20) . nm('mail2.example.test')],
    ['TXT', 3600, txt('v=spf1 -all')], ['TXT', 3600, txt('two "parts"', 'here; \\ '.chr(9).chr(200))],
    ['NS', 86400, nm('ns1.example.test')], ['NS', 86400, nm('ns2.example.test')],
    ['SOA', 3600, $soa], ['CAA', 3600, pack('C', 0) . txt('issue') . 'ca.example.test'],
  ],
  'www.example.test' => [['CNAME', 120, nm('example.test')]],
  'loop.example.test' => [['CNAME', 120, nm('gone.example.test')]],
  '_sip._tcp.example.test' => [['SRV', 60, pack('n3', 5, 10, 5060) . nm('sip.example.test')]],
  '10.2.0.192.in-addr.arpa' => [['PTR', 60, nm('host10.example.test')]],
  '0.1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa' => [['PTR', 60, nm('host10.example.test')]],
  'big.example.test' => [map { ['TXT', 60, txt("part $_ " . ('x' x 200))] } 1..12],
  'v6.example.test' => [['AAAA', 60, ip6('2001:db8:0:0:0:0:0:20')]],
  'v4.example.test' => [['A', 60, pack('C4', 192,0,2,30)]],
  'caa.example.test' => [['CAA', 60, pack('C', 0) . txt("is\x1b]0;x\x07 \"e") . "ca\x1b[2J"]],
  'forged.test' => [['A', 60, pack('C4', 192,0,2,60)]],
  'cut.test' => [['A', 60, pack('C4', 192,0,2,70)]],
  'plain.test' => [['A', 60, pack('C4', 192,0,2,40)], ['MX', 60, pack('n', 5) . nm('mx.plain.test')]],
  'txt.example.test' => [['TXT', 60, txt('only text')]],
  'aaaaaaaaaaaaaaaaaaaaaaaaaaa.example.test' => [['A', 1234567, pack('C4', 192,0,2,50)]],
  'sec.example.test' => [
    ['DS', 60, pack('nCC', 12345, 13, 2) . pack('H*', 'cd' x 32)],
    ['DNSKEY', 60, pack('nCC', 257, 3, 13) . ('k' x 64)],
    ['RRSIG', 60, pack('nCCNNNn', 1, 13, 3, 60, 1798761600, 1795000000, 4711) . nm('example.test') . ('s' x 64)],
    ['NSEC', 60, nm('next.example.test') . pack('CC', 0, 6) . pack('H*', '400000080003')],
    ['TLSA', 60, pack('CCC', 3, 1, 1) . pack('H*', 'ef' x 32)],
    ['NAPTR', 60, pack('nn', 100, 10) . txt('U', 'E2U+sip', '!^.*$!sip:info@example.test!') . nm('')],
    ['HINFO', 60, txt('PC', 'Linux')], ['NSEC3PARAM', 60, pack('CCn', 1, 0, 10) . pack('C/a*', 'ab')],
    ['HTTPS', 60, pack('n', 1) . nm('svc.example.test') . pack('nn/a*', 1, "\x02h2\x02h3") . pack('nn/a*', 3, pack('n', 8443)) . pack('nn/a*', 4, pack('C4', 192,0,2,1)) . pack('nn/a*', 6, ip6('2001:db8:0:0:0:0:0:1'))],
  ],
  'odd.example.test' => [['SSHFP', 60, pack('CC', 4, 2) . pack('H*', 'ab' x 32)], ['HTTPS', 60, pack('n', 1) . "\0" . pack('nn/a*', 1, "\x02h2")]],
);
my %R = ('refused.test' => 5, 'servfail.test' => 2);
sub answer {
  my ($q, $udp) = @_;
  my ($id, $flags) = unpack('nn', $q);
  my $p = 12; my @l;
  while (my $n = ord(substr($q, $p, 1))) { push @l, substr($q, $p + 1, $n); $p += $n + 1; }
  $p++; my ($type, $class) = unpack('nn', substr($q, $p, 4)); $p += 4;
  my $question = substr($q, 12, $p - 12);
  my $name = lc join '.', @l;
  return undef if $name eq 'silent.test';
  my $edns = length($q) > $p; my $do = $edns && (unpack('N', substr($q, $p + 5, 4)) & 0x8000) ? 0x8000 : 0;
  my @an; my $n = $name; my $rcode = $R{$name} // 0; my @ns;
  if (!$rcode) {
    for my $depth (0..4) {
      my $set = $Z{$n};
      if (!$set) { $rcode = 3; last; }
      my ($c) = grep { $_->[0] eq 'CNAME' } @$set;
      if ($c && $type != 5) {
        push @an, [$n, @$c]; my $t = $c->[2]; $n = ''; my $i = 0;
        while (my $len = ord(substr($t, $i, 1))) { $n .= ($n eq '' ? '' : '.') . substr($t, $i + 1, $len); $i += $len + 1; }
        next;
      }
      push @an, map { [$n, @$_] } grep { $type == 255 || $T{$_->[0]} == $type } @$set;
      last;
    }
    my $real = grep { $T{$_->[1]} == $type || $type == 255 } @an;
    @ns = (['example.test', 'SOA', 300, $soa]) unless $real;
  }
  my $enc = sub { my $o = ''; for (@_) { my $w = $_->[0] eq $name ? "\xc0\x0c" : nm($_->[0]); $o .= $w . pack('nnNn/a*', $T{$_->[1]}, 1, $_->[2], $_->[3]); } $o };
  my $opt = $edns ? "\0" . pack('nnNn', 41, 1232, $do, 0) : '';
  my $rf = 0x8080 | ($flags & 0x0110) | $rcode | ($name =~ /example\.test$|arpa$/ ? 0x0400 : 0);
  my $m = pack('n6', $id, $rf, 1, scalar @an, scalar @ns, $edns ? 1 : 0) . $question . $enc->(@an) . $enc->(@ns) . $opt;
  # Cut over UDP, and over TCP an answer that doesn't say what it answers.
  if ($name eq 'cut.test') { return $udp ? pack('n6', $id, $rf | 0x0200, 1, 0, 0, 0) . $question : pack('n6', $id, 0x8180, 0, 0, 0, 0); }
  $m = pack('n6', $id, $rf | 0x0200, 1, 0, 0, $edns ? 1 : 0) . $question . $opt if $udp && length($m) > ($edns ? 1232 : 512);
  return $m;
}
# The same answer with another address in it, from the port of the server on another host.
sub forge {
  my ($q, $peer) = @_; my $m = answer($q, 1); substr($m, index($m, pack('C4', 192,0,2,60)), 4) = pack('C4', 203,0,113,66);
  my $f = IO::Socket::INET->new(LocalAddr => '127.0.0.2', LocalPort => $_[2], Proto => 'udp') or return; $f->send($m, 0, $peer); close $f; select(undef, undef, undef, 0.1);
}
my ($u, $t);
for (1..50) {
  $t = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 8, ReuseAddr => 1, Proto => 'tcp') or die "tcp: $!";
  $u = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => $t->sockport, Proto => 'udp') and last;
  close $t;
}
die 'no port' unless $u;
open(my $o, '>', "$port_file.tmp") or die; print $o $t->sockport, "\n"; close $o; rename "$port_file.tmp", $port_file or die;
my $s = IO::Select->new($u, $t);
while (my @r = $s->can_read) {
  for my $h (@r) {
    if ($h == $u) { my $peer = $u->recv(my $b, 4096); my $m = eval { answer($b, 1) }; forge($b, $peer, $u->sockport) if $b =~ /\x06forged/; $u->send($m, 0, $peer) if defined $m; }
    else { my $c = $t->accept or next; my $l; if (sysread($c, $l, 2) == 2) { my $b = ''; my $n = unpack('n', $l); while (length $b < $n) { sysread($c, $b, $n - length $b, length $b) or last; } my $m = eval { answer($b, 0) }; syswrite($c, pack('n/a*', $m)) if defined $m; } close $c; }
  }
}
"""

## Starts the Perl fixture, or answers null where Perl is missing.
export proc start(ctx: TestContext) [fs, process, time, error] -> Result[Server?, Error] {
  let probe = try run.text perl -e "print 1"
  guard probe is Ok(_) else { return Ok(null) }

  let root = test.temp_dir(ctx, name: "dns-server")?
  let script = fp"{root}/server.pl"
  let port_file = fp"{root}/port"
  script.write(SERVER)
  let handle = spawn run perl $script $port_file ?
  let started = time.now()
  while !port_file.exists() {
    if time.now() - started > 30000 {
      handle.cancel(signal: "KILL", kill_after: 0ms)
      return Err(error.failure("the DNS fixture did not start"))
    }
    time.sleep(20ms)
  }
  Ok({host: "127.0.0.1", port: port_file.read_text()?.trim(), handle})
}

## Output with everything that changes from run to run put to a fixed word.
export pure steady(text: Str, server: Server) -> Str {
  var out = rx"id: [0-9]+".replace(text, with: "id: ID")
  out = rx"(?m)^;; WHEN: .*$".replace(out, with: "WHEN")
  out = rx"Query time: [0-9]+".replace(out, with: "Query time: N")
  out = rx"in [0-9]+ ms".replace(out, with: "in N ms")
  out.replace(server.port, with: "PORT")
}
