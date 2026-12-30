use stdlib.github
use core.tests.support.http_loopback

test test_gh_client_sends_only_explicit_credential_and_headers { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip("requires perl for HTTP fixture"); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let client = github.client(fixture.base, "dummy-secret")?
  let response = github.call(client, "GET", "echo?x=1", null, headers: [github.Header(name: "X-Test", value: "yes")])?
  assert response.status == 200
  assert "GET /echo?x=1" in response.body
  assert "Authorization: Bearer dummy-secret" in response.body
  assert "X-Test: yes" in response.body
}
test test_gh_client_rejects_external_destinations_and_redirects { |ctx|
  assert github.client("http://example.com", "dummy-secret") is Err(_)
  assert github.client("https://user@example.com", "dummy-secret") is Err(_)
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip("requires perl for HTTP fixture"); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let client = github.client(fixture.base, "dummy-secret")?
  assert github.get(client, "https://example.com/steal") is Err(_)
  assert github.get(client, "redir/1") is Err(_)
}

test test_gh_cli_get_and_unsupported_method { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip("requires perl for HTTP fixture"); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let response = run.capture --text GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- api --method GET -H "X-Test: yes" echo
  assert response.status.exited_with(0), response.stderr
  assert "GET /echo" in response.stdout
  assert "Authorization: Bearer dummy-secret" in response.stdout
  assert "X-Test: yes" in response.stdout
  let unsupported = run.capture --text GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- api -X POST echo
  assert !unsupported.status.exited_with(0)
  assert "dummy-secret" not in unsupported.stderr
}

const GITHUB_FIXTURE = r"""
use strict;
use warnings;
use IO::Socket::INET;
my ($port_file, $log) = @ARGV;
my $server = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 10, ReuseAddr => 1) or die $!;
open(my $p, '>', $port_file) or die $!;
print $p $server->sockport;
close($p);
my $count = 0;
while (my $sock = $server->accept) {
  my $line = <$sock>;
  my ($method, $path) = split / /, $line;
  while (my $header = <$sock>) { last if $header =~ /^\r?\n$/; }
  open(my $out, '>>', $log) or die $!;
  print $out "$method $path\n";
  close($out);
  my ($status, $headers, $body) = ('200 OK', '', '{}');
  if ($path =~ m{^/pages\?per_page=100$}) {
    $headers = 'Link: <http://127.0.0.1:' . $server->sockport . '/pages?page=2>; rel="next"' . "\r\n";
    $body = '[1]';
  } elsif ($path eq '/pages?page=2') { $body = '[2]'; }
  elsif ($path =~ m{^/escape}) { $headers = "Link: <http://example.com/steal>; rel=\"next\"\r\n"; $body = '[]'; }
  elsif ($path eq '/retry') { $count++; if ($count < 3) { $status = '503 Unavailable'; } else { $body = 'done'; } }
  elsif ($path eq '/mutation') { $status = '503 Unavailable'; }
  elsif ($path eq '/limit') { $status = '403 Forbidden'; $headers = "X-RateLimit-Remaining: 0\r\n"; }
  elsif ($path eq '/repos/acme/tool') { $body = '{"full_name":"acme/tool","default_branch":"main"}'; }
  print $sock "HTTP/1.1 $status\r\n${headers}Content-Length: ".length($body)."\r\nConnection: close\r\n\r\n$body";
  close($sock);
}
"""

type Fixture = {base: Str, log: Path, handle: ProcessHandle}

proc github_fixture(ctx: TestContext) -> Result[Fixture, Error] {
  let root = test.temp_dir(ctx, name: "github-fixture")?
  let script = fp"{root}/server.pl"
  let port = fp"{root}/port"
  let log = fp"{root}/requests"
  script.write(GITHUB_FIXTURE)
  let handle = spawn run perl $script $port $log ?
  let started = time.now()
  while !port.exists() {
    if time.now() - started > 30000 {
      handle.cancel(signal: "KILL", kill_after: 0ms)
      return Err(error.failure("GitHub fixture did not start"))
    }
    time.sleep(20ms)
  }
  Ok(Fixture(base: "http://127.0.0.1:" + port.read_text()?.trim(), log: log, handle: handle))
}

test test_gh_pages_stay_on_origin_and_get_retries_are_bounded { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let client = github.client(fixture.base, "dummy-secret")?
  let pages = github.pages(client, "pages")?
  assert pages.len() == 2
  assert pages[0].body == "[1]"
  assert pages[1].body == "[2]"
  assert github.pages(client, "escape") is Err(_)
  assert (github.get(client, "retry")?).body == "done"
  let mutation = github.request(client, "POST", "mutation", "{}")?
  assert mutation.status == 503
  let limited = github.request(client, "GET", "limit", null)?
  assert limited.status == 403
  let requests = fixture.log.read_text()?
  assert requests.split("GET /retry\n").len() == 4
  assert requests.split("POST /mutation\n").len() == 2
  assert requests.split("GET /limit\n").len() == 2
  assert "example.com" not in requests
}

test test_gh_repo_view_projects_requested_fields { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let result = run.capture --text GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- repo view acme/tool --json defaultBranchRef,nameWithOwner
  assert result.status.exited_with(0), result.stderr
  let value = (json.decode(result.stdout)?).require(Map[Any])?
  let branch = (value.get("defaultBranchRef") ?? null).require(Map[Any])?
  assert (branch.get("name")?) == "main"
  assert (value.get("nameWithOwner")?) == "acme/tool"
}
