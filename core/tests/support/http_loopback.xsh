##! Shared launcher for loopback HTTP fixture scripts. Each caller keeps its own response behavior.
## A loopback URL and the process to stop when the test is done.
export type Server = {base: Str, handle: ProcessHandle}

const SERVER = r"""
use strict;
use warnings;
use IO::Socket::INET;
use IO::Compress::Gzip qw(gzip $GzipError);

my ($port_file) = @ARGV;
$SIG{CHLD} = 'IGNORE';
$SIG{PIPE} = 'IGNORE';
my $server = IO::Socket::INET->new(
  LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 32, ReuseAddr => 1, Proto => 'tcp',
) or die "listen: $!";
open(my $out, '>', "$port_file.tmp") or die;
print $out $server->sockport, "\n";
close $out;
rename "$port_file.tmp", $port_file or die;

sub reply {
  my ($sock, $method, $status, $reason, $headers, $body) = @_;
  $body = '' unless defined $body;
  my %seen = map { lc((split /:/, $_, 2)[0]) => 1 } @$headers;
  my $head = "HTTP/1.1 $status $reason\r\n";
  $head .= "$_\r\n" for @$headers;
  $head .= "Content-Type: text/plain\r\n" unless $seen{'content-type'};
  $head .= "Content-Length: " . length($body) . "\r\n" unless $seen{'content-length'} || $seen{'transfer-encoding'};
  $head .= "Connection: close\r\n\r\n";
  print $sock $head;
  print $sock $body unless $method eq 'HEAD';
}

while (my $client = $server->accept) {
  my $pid = fork();
  if (!defined $pid) { close $client; next; }
  if ($pid) { close $client; next; }
  close $server;
  handle($client);
  close $client;
  exit 0;
}

sub handle {
  my ($sock) = @_;
  my $line = <$sock>;
  return unless defined $line;
  $line =~ s/\r?\n$//;
  my ($method, $target) = split / /, $line;
  my (@headers, %h);
  while (defined(my $l = <$sock>)) {
    $l =~ s/\r?\n$//;
    last if $l eq '';
    push @headers, $l;
    my ($n, $v) = split /:\s*/, $l, 2;
    $h{lc $n} = $v;
  }
  my $body = '';
  read($sock, $body, $h{'content-length'}) if defined $h{'content-length'};
  my ($path) = split /\?/, $target, 2;
  if ($path eq '/echo') {
    reply($sock, $method, 200, 'OK', [], "$method $target\n" . join('', map { "$_\n" } @headers) . "--\n$body");
  } elsif ($path =~ m{^/status/(\d+)$}) {
    my %reasons = (200 => 'OK', 404 => 'Not Found', 500 => 'Internal Server Error', 503 => 'Service Unavailable');
    reply($sock, $method, $1, $reasons{$1} // 'Status', [], "status $1\n");
  } elsif ($path =~ m{^/redir/(\d+)$}) {
    if ($1 > 0) {
      reply($sock, $method, 302, 'Found', ['Location: /redir/' . ($1 - 1)], "moved\n");
    } else {
      reply($sock, $method, 200, 'OK', [], "arrived\n");
    }
  } elsif ($path =~ m{^/moved/(30[1-8])$}) {
    reply($sock, $method, $1, 'Redirect', ['Location: /echo'], "moved\n");
  } elsif ($path =~ m{^/bytes/(\d+)$}) {
    reply($sock, $method, 200, 'OK', ['Content-Type: application/octet-stream'], 'x' x $1);
  } elsif ($path eq '/slow') {
    select(undef, undef, undef, 3);
    reply($sock, $method, 200, 'OK', [], "late\n");
  } elsif ($path eq '/auth') {
    if (($h{authorization} // '') eq 'Basic dXNlcjpwdw==') {
      reply($sock, $method, 200, 'OK', [], "authorized\n");
    } else {
      reply($sock, $method, 401, 'Unauthorized', ['WWW-Authenticate: Basic realm="fixture"'], "denied\n");
    }
  } elsif ($path eq '/gzip') {
    my $plain = "compressed body\n";
    if (($h{'accept-encoding'} // '') =~ /gzip/) {
      my $z;
      gzip(\$plain => \$z) or die $GzipError;
      reply($sock, $method, 200, 'OK', ['Content-Encoding: gzip'], $z);
    } else {
      reply($sock, $method, 200, 'OK', [], $plain);
    }
  } elsif ($path eq '/range') {
    my $all = join('', map { chr(ord('a') + $_ % 26) } 0 .. 99);
    if (($h{range} // '') =~ /^bytes=(\d+)-$/) {
      if ($1 >= 100) {
        reply($sock, $method, 416, 'Range Not Satisfiable', ['Content-Range: bytes */100'], '');
      } else {
        reply($sock, $method, 206, 'Partial Content', ["Content-Range: bytes $1-99/100"], substr($all, $1));
      }
    } else {
      reply($sock, $method, 200, 'OK', ['Accept-Ranges: bytes'], $all);
    }
  } elsif ($path =~ m{^/cut/(\w+)$}) {
    # The first 40 bytes of what is asked for, as when a connection breaks. A range from byte 80 on comes whole.
    # "whole" knows nothing of ranges and sends everything the second time.
    my $all = join('', map { chr(ord('a') + $_ % 26) } 0 .. 99);
    my $from = ($h{range} // '') =~ /^bytes=(\d+)-$/ ? $1 : 0;
    my $rest = substr($all, $from);
    my $sent = $from >= 80 ? $rest : substr($rest, 0, 40);
    if ($path eq '/cut/whole' && $from) {
      reply($sock, $method, 200, 'OK', [], $all);
    } elsif ($from) {
      reply($sock, $method, 206, 'Partial Content', ["Content-Range: bytes $from-99/100", 'Content-Length: ' . length($rest)], $sent);
    } else {
      reply($sock, $method, 200, 'OK', ['Content-Length: 100'], $sent);
    }
  } elsif ($path eq '/stall') {
    reply($sock, $method, 200, 'OK', ['Content-Length: 10'], 'abc');
    $sock->flush;
    select(undef, undef, undef, 4);
  } elsif ($path eq '/drip') {
    print $sock "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nfirst\n";
    $sock->flush;
    select(undef, undef, undef, 3);
    print $sock "last\n";
  } elsif ($path eq '/dated') {
    if (($h{'if-modified-since'} // '') eq 'Fri, 05 Jan 2024 10:00:00 GMT') {
      reply($sock, $method, 304, 'Not Modified', ['Content-Length: 0'], '');
    } else {
      reply($sock, $method, 200, 'OK', ['Last-Modified: Fri, 05 Jan 2024 10:00:00 GMT'], "dated\n");
    }
  } elsif ($path eq '/cookie') {
    reply($sock, $method, 200, 'OK', ['Set-Cookie: a=b; Path=/', 'Set-Cookie: c=d; Path=/x'], "cookies\n");
  } elsif ($path eq '/chunked') {
    reply($sock, $method, 200, 'OK', ['Transfer-Encoding: chunked'], "5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n");
  } elsif ($path eq '/drop') {
    return;
  } elsif ($path =~ m{^/dir/([^/]*)$}) {
    reply($sock, $method, 200, 'OK', [], "named $1\n");
  } elsif ($path eq '/named') {
    reply($sock, $method, 200, 'OK', ['Content-Disposition: attachment; filename="../given name.txt"', 'Last-Modified: Fri, 05 Jan 2024 10:00:00 GMT'], "given\n");
  } elsif ($path eq '/ok') {
    reply($sock, $method, 200, 'OK', ['X-Fixture: yes'], "hello\n");
  } elsif ($path eq '/') {
    reply($sock, $method, 200, 'OK', [], "root\n");
  } else {
    reply($sock, $method, 404, 'Not Found', [], "no route $path\n");
  }
}
"""

## Starts the Perl fixture and waits for its atomically published port.
export proc start(ctx: TestContext) [fs, process, time, error] -> Result[Server?, Error] {
  let probe = try run.text perl -e "print 1"
  guard probe is Ok(_) else { return Ok(null) }

  let root = test.temp_dir(ctx, name: "curl-server")?
  let script = fp"{root}/server.pl"
  let port_file = fp"{root}/port"
  script.write(SERVER)
  let handle = spawn run perl $script $port_file ?
  let started = time.now()
  while !port_file.exists() {
    if time.now() - started > 30000 {
      handle.cancel(signal: "KILL", kill_after: 0ms)
      return Err(error.failure("the HTTP fixture did not start"))
    }
    time.sleep(20ms)
  }
  let port = port_file.read_text()?.trim()
  Ok({base: f"http://127.0.0.1:{port}", handle: handle})
}
