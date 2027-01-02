use core.tests.support.http_loopback
use stdlib.github

const GITHUB_FIXTURE = r"""
use strict;
use warnings;
use IO::Socket::INET;
my ($port_file, $log) = @ARGV;
my $server = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 10, ReuseAddr => 1) or die $!;
open(my $p, '>', "$port_file.tmp") or die $!;
print $p $server->sockport;
close($p) or die $!;
rename("$port_file.tmp", $port_file) or die $!;
my $count = 0;
while (my $sock = $server->accept) {
  my $line = <$sock>;
  my ($method, $path) = split / /, $line;
  my $length = 0;
  while (my $header = <$sock>) {
    last if $header =~ /^\r?\n$/;
    $length = $1 if $header =~ /^Content-Length:\s*(\d+)/i;
  }
  my $payload = '';
  read($sock, $payload, $length) == $length or die "short body" if $length;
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
  elsif ($path eq '/user') { $body = '{"login":"fixture-user","extra":"private detail"}'; }
  elsif ($path eq '/invalid/user') { $status = '401 Unauthorized'; $body = '{"message":"private detail"}'; }
  elsif ($path eq '/echo/user') { $body = '{"login":"dummy-secret"}'; }
  elsif ($path eq '/mutation') { $status = '503 Unavailable'; }
  elsif ($path eq '/api/graphql' && $payload =~ /query Pull\(/) {
    die "missing number" unless $payload =~ /"number":\s*42\b/;
    $body = '{"data":{"repository":{"pullRequest":{"number":42,"state":"OPEN","isDraft":false,"isInMergeQueue":true,"mergeQueueEntry":{"id":"q","position":2,"state":"AWAITING_CHECKS","headCommit":null},"headRefName":"branch","headRefOid":"abc123","baseRefName":"main","baseRefOid":"def456","title":"example","url":"https://example.com/acme/tool/pull/42","isCrossRepository":false}}}}';
  }
  elsif ($path eq '/api/graphql') {
    $body = '{"data":' . $payload . '}';
  }
  elsif ($path eq '/graphql') {
    $body = '{"data":{"partial":true},"errors":[{"message":"sensitive fixture"}]}';
  }
  elsif ($path eq '/limit') { $status = '403 Forbidden'; $headers = "X-RateLimit-Remaining: 0\r\n"; }
  elsif ($path eq '/repos/acme/tool') { $body = '{"full_name":"acme/tool","default_branch":"main"}'; }
  print $sock "HTTP/1.1 $status\r\n${headers}Content-Length: ".length($body)."\r\nConnection: close\r\n\r\n$body";
  close($sock);
}
"""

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

test test_gh_configuration_matches_explicit_host_and_uses_nonempty_credential {
  env ({GH_HOST: "github.com", GITHUB_API_URL: "https://example.com/api/v3", GH_TOKEN: "dummy-public", GITHUB_TOKEN: "dummy-secondary", GH_ENTERPRISE_TOKEN: "dummy-enterprise", GITHUB_ENTERPRISE_TOKEN: "dummy-enterprise-secondary"}) {
    assert github.default_client() is Err(_)
  }
  env ({GH_HOST: "github.com", GITHUB_API_URL: "https://api.github.com///", GH_TOKEN: "", GITHUB_TOKEN: "dummy-secondary", GH_ENTERPRISE_TOKEN: "dummy-enterprise", GITHUB_ENTERPRISE_TOKEN: "dummy-enterprise-secondary"}) {
    let public = github.default_client()?
    assert public.api_url == "https://api.github.com"
    assert public.token == "dummy-secondary"
    assert github.host(public)? == "github.com"
  }
  env ({GH_HOST: "forge.example", GITHUB_API_URL: "https://forge.example/api/v3/", GH_TOKEN: "dummy-public", GITHUB_TOKEN: "dummy-secondary", GH_ENTERPRISE_TOKEN: "", GITHUB_ENTERPRISE_TOKEN: "dummy-enterprise-secondary"}) {
    let enterprise = github.default_client()?
    assert enterprise.token == "dummy-enterprise-secondary"
    assert github.host(enterprise)? == "forge.example"
  }
}

test test_gh_uses_secondary_enterprise_credential_for_override { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip("requires perl for HTTP fixture"); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  env ({GH_HOST: "", GITHUB_API_URL: base, GH_TOKEN: "dummy-public", GITHUB_TOKEN: "dummy-public-secondary", GH_ENTERPRISE_TOKEN: "", GITHUB_ENTERPRISE_TOKEN: "dummy-enterprise-secondary"}) {
    let response = github.get(github.default_client()?, "echo")?
    assert "Authorization: Bearer dummy-enterprise-secondary" in response.body
    assert "dummy-public" not in response.body
  }
}

test test_gh_rejects_authority_and_auth_headers_before_network { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let client = github.client(fixture.base, "dummy-secret")?
  for name in ["Host", "hOSt", " Host ", "Authorization", "authorization", "Proxy-Authorization"] {
    assert github.call(client, "GET", "echo", null, headers: [github.Header(name:, value: "dummy")]) is Err(_)
  }
  assert !fixture.log.exists()?
}

test test_gh_cli_checks_hostname_and_unsupported_options_before_network { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let host = base.byte_slice("http://".byte_len())
  let applet = fp"{ctx.core_dir}/gh.xsh"
  let mismatch = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $applet -- api --hostname wrong.example echo
  assert !mismatch.status.exited_with(0)
  let include = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $applet -- api --include echo
  assert !include.status.exited_with(0)
  let query = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $applet -- api --jq ".unsupported[]" echo
  assert !query.status.exited_with(0)
  assert !fixture.log.exists()?
  let matched = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $applet -- api --hostname $host echo
  assert matched.status.exited_with(0), matched.stderr
  assert "GET /echo" in fixture.log.read_text()?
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
  let response = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- api --method GET -H "X-Test: yes" echo
  assert response.status.exited_with(0), response.stderr
  assert "GET /echo" in response.stdout
  assert "Authorization: Bearer dummy-secret" in response.stdout
  assert "X-Test: yes" in response.stdout
  let unsupported = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- api -X POST echo
  assert !unsupported.status.exited_with(0)
  assert "dummy-secret" not in unsupported.stderr
}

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
  Ok(Fixture(base: "http://127.0.0.1:" + port.read_text()?.trim(), log:, handle:))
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

test test_gh_graphql_branch_variables_and_partial_response { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base + "/api/v3"
  let query = r"query($owner: String!, $name: String!, $ref: String!) { repository(owner: $owner, name: $name) { ref(qualifiedName: $ref) { target { oid } } } }"
  let result = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- api graphql -F owner=acme -F name=tool -F "ref=refs/heads/a=b" -f f"query={query}"
  assert result.status.exited_with(0), result.stderr
  let response = json.decode(result.stdout)?.require(Map[Any])?
  let data = response.get("data")?.require(Map[Any])?
  assert data.get("query")? == query
  let variables = data.get("variables")?.require(Map[Any])?
  assert variables.get("owner")? == "acme"
  assert variables.get("name")? == "tool"
  assert variables.get("ref")? == "refs/heads/a=b"
  let client = github.client(fixture.base, null)?
  assert github.graphql(client, query, {}) is Err(github.GithubError.Api {status: 200, ..})
  assert fixture.log.read_text()? == "POST /api/graphql\nPOST /graphql\n"
}

test test_gh_auth_status_checks_only_selected_host { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let host = github.host(github.client(base, null)?)?
  let cli = fp"{ctx.core_dir}/gh.xsh"
  let valid = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- auth status --hostname $host
  assert valid.status.ok, valid.stderr
  assert valid.stdout == f"Logged in to {host} account fixture-user\n" and valid.stderr == ""
  let wrong = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- auth status --hostname github.com
  assert !wrong.status.ok and "dummy-secret" not in wrong.stderr
  let missing = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN="" GITHUB_ENTERPRISE_TOKEN="" ${ctx.xsh_bin} $cli -- auth status
  assert !missing.status.ok
  for suffix in ["/invalid", "/echo"] {
    let api = base + suffix
    let denied = run.capture --text GH_HOST="" GITHUB_API_URL=$api GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- auth status
    assert !denied.status.ok and denied.stdout == ""
    assert "dummy-secret" not in denied.stderr and "private detail" not in denied.stderr
  }
  assert fixture.log.read_text()? == "GET /user\nGET /invalid/user\nGET /echo/user\n"
}

test test_gh_auth_token_selects_only_matching_host { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let host = github.host(github.client(base, null)?)?
  let cli = fp"{ctx.core_dir}/gh.xsh"
  let selected = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_TOKEN=dummy-public GH_ENTERPRISE_TOKEN=dummy-enterprise ${ctx.xsh_bin} $cli -- auth token --hostname $host
  assert selected.status.ok, selected.stderr
  assert selected.stdout == "dummy-enterprise\n" and selected.stderr == ""
  let wrong = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-enterprise ${ctx.xsh_bin} $cli -- auth token --hostname github.com
  assert !wrong.status.ok and wrong.stdout == "" and "dummy-enterprise" not in wrong.stderr
  let missing = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN="" GITHUB_ENTERPRISE_TOKEN="" ${ctx.xsh_bin} $cli -- auth token
  assert !missing.status.ok and missing.stdout == ""
  assert !fixture.log.exists()?
}

test test_gh_queue_reconciles_only_the_qualified_head { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let client = github.client(fixture.base + "/api/v3", null)?
  let pull = github.pull_request(client, "acme", "tool", 42)?
  let head = github.QualifiedHead("abc123")
  let wire = {number: 42, state: "OPEN", isDraft: false, headRefOid: "abc123", isInMergeQueue: false, mergeQueueEntry: null}
  let data = {repository: {pullRequest: wire}}
  assert github.decode_pull(json.encode({data: data})?, 42)?.entry == null
  assert github.decode_pull(json.encode({data: data})?, 43) is Err(_)
  assert github.decode_pull(json.encode({data: data, errors: [{message: "partial"}]})?, 42) is Err(_)
  let previous = github.EntryId("q")
  guard let entry = pull.entry else { fail "missing entry" }
  assert entry.id == "q" and entry.position == 2 and entry.headCommit == null
  assert entry.state == .AwaitingChecks
  assert github.integration(pull, head, null) is .InQueue(_)
  assert github.integration(pull, head, github.EntryId("previous")) == .Replaced
  let ready: github.QueueEntry = {...entry, state: .Mergeable, headCommit: {oid: "group"}}
  assert github.integration({...pull, entry: ready}, head, previous) is .InQueue(_)
  let failed: github.QueueEntry = {...entry, state: .Unmergeable}
  assert github.integration({...pull, entry: failed}, head, previous) is .InQueue(_)
  let out: github.PullRequest = {...pull, entry: null}
  assert github.integration(out, head, null) == .Pending
  assert github.integration(out, head, previous) == .Removed
  assert github.integration({...out, state: .Closed}, head, previous) == .Abandoned
  let merged: github.PullRequest = {...out, state: .Merged}
  assert github.integration(merged, head, previous) == .Integrated
  assert github.integration(merged, github.QualifiedHead("changed"), previous) == .Stale
  assert fixture.log.read_text()? == "POST /api/graphql\n"
}

test test_gh_pr_watch_reads_only_requested_fields { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base + "/api/v3"
  let cli = fp"{ctx.core_dir}/gh.xsh"
  let watch = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- pr view 42 --repo acme/tool --json headRefOid
  assert watch.status.exited_with(0), watch.stderr
  assert watch.stdout == "{\"headRefOid\":\"abc123\"}\n"
  let state = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- pr view 42 -R acme/tool --json state,isDraft
  assert state.status.exited_with(0), state.stderr
  assert state.stdout == "{\"isDraft\":false,\"state\":\"OPEN\"}\n"
  let checks = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} $cli -- pr view 42 --repo acme/tool --json statusCheckRollup
  assert !checks.status.ok and checks.stdout == ""
  assert fixture.log.read_text()? == "POST /api/graphql\nPOST /api/graphql\n"
}

test test_gh_repo_view_projects_requested_fields { |ctx|
  let fixture = github_fixture(ctx)?
  defer fixture.handle.cancel(kill_after: 100ms)
  let base = fixture.base
  let result = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- repo view acme/tool --json defaultBranchRef,nameWithOwner
  assert result.status.exited_with(0), result.stderr
  let value = json.decode(result.stdout)?.require(Map[Any])?
  let branch = (value.get("defaultBranchRef") ?? null).require(Map[Any])?
  assert branch.get("name")? == "main"
  assert value.get("nameWithOwner")? == "acme/tool"
  let unicode = run.capture --text GH_HOST="" GITHUB_API_URL=$base GH_ENTERPRISE_TOKEN=dummy-secret ${ctx.xsh_bin} fp"{ctx.core_dir}/gh.xsh" -- repo view "acme/café" --json nameWithOwner
  assert unicode.status.exited_with(0), unicode.stderr
  assert "GET /repos/acme/caf%C3%A9\n" in fixture.log.read_text()?
}
