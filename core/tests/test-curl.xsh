use core.lib.http_transfer
use core.tests.support.closed_stdout
use core.tests.support.http_loopback
use core.tests.support.http_tls

type Ran = {status: Int, stdout: Str, stderr: Str, dir: Path}

# The progress meter's second-to-last and last lines are timing dependent, so
# compare them by shape.
const METER_HEAD = "  % Total    % Received % Xferd  Average Speed  Time    Time    Time   Current\n                                 Dload  Upload  Total   Spent   Left   Speed\n"

const SKIP = "requires perl for the loopback HTTP fixture"

# Starts the fixture and waits for its port; null means this host cannot run
# it (no perl), which the caller reports as a skip.
# Runs core/curl.xsh by its real path in a fresh working directory, feeding
# `input` on stdin and capturing both streams.
proc curl(ctx: TestContext, args: List[Str], input = b"", dir: Path? = null, timeout = 20s) [fs, process, error] -> Result[Ran] {
  let root = dir ?? test.temp_dir(ctx, name: "curl")?
  let out = fp"{test.temp_dir(ctx, name: "curl-out")?}/stdout"
  let err = fp"{test.temp_dir(ctx, name: "curl-err")?}/stderr"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/curl.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, input, out, err, timeout:)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, stdout: out.read_bytes()?.utf8() ?? "", stderr: err.read_text()?, dir: root})
}

# Like `curl`, with a system trust store that holds nothing: the certificate
# file does not exist and the certificate directory is empty. An image without
# a CA bundle looks like this.
proc curl_without_trust_store(ctx: TestContext, args: List[Str]) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "curl")?
  let store = test.temp_dir(ctx, name: "curl-empty-store")?
  let out = fp"{test.temp_dir(ctx, name: "curl-out")?}/stdout"
  let err = fp"{test.temp_dir(ctx, name: "curl-err")?}/stderr"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/curl.xsh".display()].extend(args)
  let environment = {LC_ALL: "C", XSH_EXECUTION_PHRASE: "", SSL_CERT_FILE: f"{store}/absent.pem", SSL_CERT_DIR: f"{store}"}
  let plan = process.command_argv(ctx.xsh_bin, argv, root, environment, b"", out, err, timeout: 20s)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, stdout: out.read_bytes()?.utf8() ?? "", stderr: err.read_text()?, dir: root})
}

# The failure cause as a name, so tests can state the classification.
pure cause(failure: http_transfer.TransferFailure) -> Str {
  match failure {
    http_transfer.TransferFailure.Dns => "dns"
    http_transfer.TransferFailure.Connect => "connect"
    http_transfer.TransferFailure.ConnectTimeout => "connect-timeout"
    http_transfer.TransferFailure.Timeout => "timeout"
    http_transfer.TransferFailure.Certificate => "certificate"
    http_transfer.TransferFailure.Handshake => "handshake"
    http_transfer.TransferFailure.EmptyReply => "empty-reply"
    http_transfer.TransferFailure.Redirects => "redirects"
    http_transfer.TransferFailure.RefusedRedirect {scheme} => f"refused-redirect-{scheme}"
    http_transfer.TransferFailure.Status {code} => f"status-{code}"
    http_transfer.TransferFailure.Scheme => "scheme"
    http_transfer.TransferFailure.Write => "write"
    http_transfer.TransferFailure.TrustStore => "trust-store"
    http_transfer.TransferFailure.Other => "other"
  }
}

pure net_failure(variant: Str, status: Int? = null) -> Error {
  match variant {
    "dns" => NetError.Dns(message: "m", status: null)
    "connect" => NetError.Connect(message: "m", status: null)
    "connect-timeout" => NetError.ConnectTimeout(message: "m", status: null)
    "timeout" => NetError.Timeout(message: "m", status: null)
    "tls" => NetError.Tls(message: "m", status: null)
    "certificate" => NetError.Certificate(message: "m", status: null)
    "trust-store" => NetError.TrustStore(message: "m", status: null)
    "empty-reply" => NetError.EmptyReply(message: "m", status: null)
    "status" => NetError.Status(message: "m", status:)
    "redirect" => NetError.Redirect(message: "m", status: null)
    "unsupported" => NetError.Unsupported(message: "m", status: null)
    "write" => NetError.Write(message: "m", status: null)
    "io" => NetError.Io(message: "m", status: null)
    else => NetError.Other(message: "m", status: null)
  }
}

test test_curl_classifies_net_error_variants {
  assert cause(http_transfer.classify(net_failure("dns"))) == "dns"
  assert cause(http_transfer.classify(net_failure("connect"))) == "connect"
  assert cause(http_transfer.classify(net_failure("connect-timeout"))) == "connect-timeout"
  assert cause(http_transfer.classify(net_failure("timeout"))) == "timeout"
  assert cause(http_transfer.classify(net_failure("empty-reply"))) == "empty-reply"
  assert cause(http_transfer.classify(net_failure("redirect"))) == "redirects"
  assert cause(http_transfer.classify(net_failure("status", 404))) == "status-404"
  assert cause(http_transfer.classify(net_failure("certificate"))) == "certificate"
  assert cause(http_transfer.classify(net_failure("tls"))) == "handshake"
  assert cause(http_transfer.classify(net_failure("trust-store"))) == "trust-store"
  assert cause(http_transfer.classify(net_failure("unsupported"))) == "scheme"
  assert cause(http_transfer.classify(net_failure("write"))) == "write"
  assert cause(http_transfer.classify(net_failure("io"))) == "other"
  assert cause(http_transfer.classify(error.failure("not a net failure"))) == "other"
}

test test_curl_url_helpers {
  assert http_transfer.url_scheme("HTTPS://h/p") == "https"
  assert http_transfer.url_scheme("h/p") == null
  assert http_transfer.url_host("http://user:pw@example.test:8080/a/b?q=1") == "example.test"
  assert http_transfer.url_port("http://example.test:8080/") == 8080
  assert http_transfer.url_port("https://example.test/") == 443
  assert http_transfer.url_authority("http://user:pw@example.test:8080/a") == "example.test:8080"
  assert http_transfer.url_path("http://example.test") == "/"
  assert http_transfer.url_file_name("http://example.test/a/b.txt?x=1#f") == "b.txt"
  assert http_transfer.url_file_name("http://example.test/a/") == ""
  let plain = http_transfer.without_credentials("http://example.test/a@b")
  assert plain.url == "http://example.test/a@b"
  assert plain.credentials == null
  let named = http_transfer.without_credentials("http://us%40er:p%3aw%zz@example.test:8080/a?b=c@d")
  assert named.url == "http://example.test:8080/a?b=c@d"
  assert named.credentials == "us@er:p:w%zz"
  assert http_transfer.without_credentials("http://user@example.test").credentials == "user:"
  assert http_transfer.percent_encode(b"a b&c", true) == "a+b%26c"
  assert http_transfer.percent_encode(b"a b", false) == "a%20b"
}

test test_curl_get_writes_the_body_to_stdout { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", f"{fixture.base}/ok"])?
  assert result.status == 0, result.stderr
  assert result.stdout == "hello\n"
  assert result.stderr == ""
}

test test_curl_reports_a_closed_stdout { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let applet = fp"{ctx.core_dir}/curl.xsh".display()
  let result = closed_stdout.run_closed(ctx, [ctx.xsh_bin.display(), applet, "-s", f"{fixture.base}/ok"])?
  assert result.status == "23", result.stderr
  assert result.stderr == ""
}

test test_curl_chunked_loopback_writes_only_decoded_body { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", f"{fixture.base}/chunked"])?
  assert result.status == 0, result.stderr
  assert result.stdout == "hello world"
  assert result.stderr == ""
}

test test_curl_progress_meter_for_a_file_download { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-o", "out.txt", f"{fixture.base}/ok"])?
  assert result.status == 0, result.stderr
  assert result.stdout == ""
  assert fp"{result.dir}/out.txt".read_text()? == "hello\n"
  assert result.stderr.starts_with(METER_HEAD), result.stderr
  let rows = result.stderr.byte_slice(METER_HEAD.byte_len()).split("\r")
  assert rows.len() == 3, result.stderr
  assert rows[0] == ""
  assert rows[1] == "  0      0   0      0   0      0      0      0                              0", rows[1]
  assert rx"^100      6 100      6   0      0 [ 0-9.kMG]{6}      0 {30}0\n$".matches(rows[2]), rows[2]
}

test test_curl_silent_hides_meter_and_show_error_restores_errors { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let quiet = curl(ctx, ["-s", "-f", f"{fixture.base}/status/404"])?
  assert quiet.status == 22
  assert quiet.stdout == ""
  assert quiet.stderr == ""

  let loud = curl(ctx, ["-sS", "-f", f"{fixture.base}/status/404"])?
  assert loud.status == 22
  assert loud.stderr == "curl: (22) The requested URL returned error: 404\n", loud.stderr

  let meter = curl(ctx, ["-f", f"{fixture.base}/status/404"])?
  assert meter.status == 22
  assert meter.stderr.starts_with(METER_HEAD)
  assert meter.stderr.ends_with("curl: (22) The requested URL returned error: 404\n"), meter.stderr
}

test test_curl_http_errors_are_data_without_fail { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let plain = curl(ctx, ["-s", f"{fixture.base}/status/404"])?
  assert plain.status == 0
  assert plain.stdout == "status 404\n"

  let body = curl(ctx, ["-sS", "--fail-with-body", f"{fixture.base}/status/404"])?
  assert body.status == 22
  assert body.stdout == "status 404\n"
  assert body.stderr == "curl: (22) The requested URL returned error: 404\n"
}

test test_curl_fail_writes_no_output_file { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-sf", "-o", "never.txt", f"{fixture.base}/status/500"])?
  assert result.status == 22
  assert !fp"{result.dir}/never.txt".exists()?

  let kept = curl(ctx, ["-s", "-o", "error.txt", f"{fixture.base}/status/500"])?
  assert kept.status == 0
  assert fp"{kept.dir}/error.txt".read_text()? == "status 500\n"
}

test test_curl_include_and_head_show_the_response_head { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let included = curl(ctx, ["-s", "-i", f"{fixture.base}/ok"])?
  assert included.status == 0
  assert included.stdout.starts_with("HTTP/1.1 200 OK\r\n"), included.stdout
  assert "X-Fixture: yes\r\n" in included.stdout
  assert included.stdout.ends_with("\r\n\r\nhello\n"), included.stdout

  let head = curl(ctx, ["-s", "-I", f"{fixture.base}/ok"])?
  assert head.status == 0
  assert head.stdout.starts_with("HTTP/1.1 200 OK\r\n")
  assert head.stdout.ends_with("\r\n\r\n")
  assert !("hello" in head.stdout)

  let failing = curl(ctx, ["-s", "-I", "-f", f"{fixture.base}/status/404"])?
  assert failing.status == 22
  assert failing.stdout.starts_with("HTTP/1.1 404 Not Found\r\n")
}

test test_curl_dump_header_writes_the_head_to_a_file { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", "-D", "head.txt", "-o", "body.txt", f"{fixture.base}/ok"])?
  assert result.status == 0
  assert result.stdout == ""
  let head = fp"{result.dir}/head.txt".read_text()?
  assert head.starts_with("HTTP/1.1 200 OK\r\n"), head
  assert head.ends_with("\r\n\r\n")
  assert fp"{result.dir}/body.txt".read_text()? == "hello\n"
}

test test_curl_request_options_reach_the_server { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", "-X", "PATCH", "-H", "X-A: 1", "-H", "X-B:2", "-A", "agent/1", "-e", "http://ref.test/", "-u", "user:pw", f"{fixture.base}/echo"])?
  assert result.status == 0, result.stderr
  assert result.stdout.starts_with("PATCH /echo\n"), result.stdout
  assert "\nX-A: 1\n" in result.stdout
  assert "\nX-B: 2\n" in result.stdout
  assert "\nUser-Agent: agent/1\n" in result.stdout
  assert "\nReferer: http://ref.test/\n" in result.stdout
  assert "\nAuthorization: Basic dXNlcjpwdw==\n" in result.stdout
}

test test_curl_default_headers_and_removal { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let plain = curl(ctx, ["-s", f"{fixture.base}/echo"])?
  assert "\nUser-Agent: curl/8.22.0\n" in plain.stdout, plain.stdout
  assert "\nAccept: */*\n" in plain.stdout

  let removed = curl(ctx, ["-s", "-H", "Accept:", "-H", "User-Agent: custom", f"{fixture.base}/echo"])?
  assert !("\nAccept:" in removed.stdout), removed.stdout
  assert "\nUser-Agent: custom\n" in removed.stdout
}

test test_curl_data_options_build_the_body { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let joined = curl(ctx, ["-s", "-d", "a=1", "-d", "b=2", f"{fixture.base}/echo"])?
  assert joined.stdout.starts_with("POST /echo\n"), joined.stdout
  assert joined.stdout.ends_with("\n--\na=1&b=2"), joined.stdout
  assert "\nContent-Type: application/x-www-form-urlencoded\n" in joined.stdout
  assert "\nContent-Length: 7\n" in joined.stdout

  let root = test.temp_dir(ctx, name: "curl-data")?
  fp"{root}/data.txt".write("line one\nline two\n")
  let stripped = curl(ctx, ["-s", "-d", "@data.txt", f"{fixture.base}/echo"], dir: root)?
  assert stripped.stdout.ends_with("\n--\nline oneline two"), stripped.stdout
  let binary = curl(ctx, ["-s", "--data-binary", "@data.txt", f"{fixture.base}/echo"], dir: root)?
  assert binary.stdout.ends_with("\n--\nline one\nline two\n"), binary.stdout

  let stdin = curl(ctx, ["-s", "-d", "@-", f"{fixture.base}/echo"], input: b"from stdin")?
  assert stdin.stdout.ends_with("\n--\nfrom stdin"), stdin.stdout

  let encoded = curl(ctx, ["-s", "--data-urlencode", "q=a b&c", f"{fixture.base}/echo"])?
  assert encoded.stdout.ends_with("\n--\nq=a+b%26c"), encoded.stdout

  let query = curl(ctx, ["-s", "-G", "-d", "a=1", "-d", "b=2", f"{fixture.base}/echo"])?
  assert query.stdout.starts_with("GET /echo?a=1&b=2\n"), query.stdout

  let explicit = curl(ctx, ["-s", "-H", "Content-Type: text/x-test", "--data-raw", "@literal", f"{fixture.base}/echo"])?
  assert "\nContent-Type: text/x-test\n" in explicit.stdout
  assert explicit.stdout.ends_with("\n--\n@literal"), explicit.stdout
}

test test_curl_upload_file_uses_put { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "curl-upload")?
  fp"{root}/payload.txt".write("uploaded bytes")
  let result = curl(ctx, ["-s", "-T", "payload.txt", f"{fixture.base}/echo"], dir: root)?
  assert result.status == 0, result.stderr
  assert result.stdout.starts_with("PUT /echo\n"), result.stdout
  assert result.stdout.ends_with("\n--\nuploaded bytes"), result.stdout
}

test test_curl_basic_credentials_prompt_for_a_missing_password { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", "-u", "user", f"{fixture.base}/auth"], input: b"pw\n")?
  assert result.stdout == "authorized\n", result.stdout
  assert result.stderr == "Enter host password for user 'user':"
}

test test_curl_takes_the_credentials_out_of_the_url { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let named = fixture.base.replace("http://", with: "http://user:pw@")
  let result = curl(ctx, ["-sS", f"{named}/auth"])?
  assert result.stdout == "authorized\n", result.stderr
  let echoed = curl(ctx, ["-sS", f"{named}/echo"])?
  assert f"\nHost: {fixture.base.byte_slice(7)}\n" in echoed.stdout, echoed.stdout

  let option = curl(ctx, ["-sS", "-u", "user:pw", f"{fixture.base.replace("http://", with: "http://other:x@")}/auth"])?
  assert option.stdout == "authorized\n", option.stderr
}

test test_curl_rejects_a_space_in_the_url { |ctx|
  let result = curl(ctx, ["-sS", "http://127.0.0.1:1/a b"])?
  assert result.status == 3
  assert result.stderr == "curl: (3) URL rejected: Malformed input to a URL function\n"
}

test test_curl_form_sends_fields_and_files { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "curl-form")?
  fp"{root}/note.txt".write("line one\n")
  fp"{root}/raw".write(b"\x00\r\nraw")
  let result = curl(ctx, [
    "-sS", "-F", "field=a;b", "-F", "quoted=\"a;b\"", "-F", "text=<note.txt", "-F", "note=@note.txt",
    "-F", "raw=@raw;type=text/plain; charset=utf-8;filename=\"o\\\"k\"", "--form-string", "plain=@x;y", f"{fixture.base}/echo",
  ], dir: root)?
  assert result.status == 0, result.stderr
  assert result.stdout.starts_with("POST /echo\n"), result.stdout
  let mark = rx"Content-Type: multipart/form-data; boundary=(\S+)\n".captures(result.stdout)
  assert ! mark.is_empty(), result.stdout
  let body = result.stdout.split("\n--\n", 1)[1]
  let head = f"--{mark[1]}\r\nContent-Disposition: form-data; name="
  let expected = f"{head}\"field\"\r\n\r\na\r\n{head}\"quoted\"\r\n\r\na;b\r\n{head}\"text\"\r\n\r\nline one\n\r\n{head}\"note\"; filename=\"note.txt\"\r\nContent-Type: text/plain\r\n\r\nline one\n\r\n{head}\"raw\"; filename=\"o%22k\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\0\r\nraw\r\n{head}\"plain\"\r\n\r\n@x;y\r\n--{mark[1]}--\r\n"
  assert body == expected, body

  let missing = curl(ctx, ["-s", "-F", "f=@nope", f"{fixture.base}/echo"], dir: root)?
  assert missing.status == 26
  let mixed = curl(ctx, ["-s", "-F", "a=b", "-d", "c=d", f"{fixture.base}/echo"], dir: root)?
  assert mixed.status == 2
}

test test_curl_json_sets_both_types { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-sS", "--json", "{\"a\":", "--json", "1}", f"{fixture.base}/echo"])?
  assert result.stdout.starts_with("POST /echo\n"), result.stdout
  assert "\nContent-Type: application/json\n" in result.stdout
  assert "\nAccept: application/json\n" in result.stdout
  assert result.stdout.ends_with("\n--\n{\"a\":1}"), result.stdout
}

test test_curl_saves_under_the_servers_name_and_time { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-sS", "-R", "-J", "-O", f"{fixture.base}/named"])?
  assert result.status == 0, result.stderr
  let saved = fp"{result.dir}/given name.txt"
  assert saved.read_text()? == "given\n"
  assert fs.stat(saved)?.mtime_ns == 1704448800000000000

  saved.write("mine\n")
  let again = curl(ctx, ["-sS", "-JO", f"{fixture.base}/named"], dir: result.dir)?
  assert again.status == 23
  assert saved.read_text()? == "mine\n"

  # A link of that name that leads nowhere is not followed either.
  saved.remove()
  saved.symlink(to: p"elsewhere")
  let linked = curl(ctx, ["-sS", "-JO", f"{fixture.base}/named"], dir: result.dir)?
  assert linked.status == 23, linked.stderr
  assert ! fp"{result.dir}/elsewhere".exists()?
}

test test_curl_redirects_are_followed_only_with_location { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let followed = curl(ctx, ["-sSL", f"{fixture.base}/redir/3"])?
  assert followed.status == 0, followed.stderr
  assert followed.stdout == "arrived\n"

  let capped = curl(ctx, ["-sSL", "--max-redirs", "1", f"{fixture.base}/redir/3"])?
  assert capped.status == 47
  assert capped.stderr == "curl: (47) Maximum (1) redirects followed\n", capped.stderr

  # Without -L the redirect is the response: its body is printed and the
  # transfer succeeds.
  let returned = curl(ctx, ["-sS", f"{fixture.base}/redir/1"])?
  assert returned.status == 0, returned.stderr
  assert returned.stdout == "moved\n"
}

test test_curl_write_out_reports_the_redirect_chain { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let format = "%{http_code} %{num_redirects} %{url_effective} [%{redirect_url}]"

  let single = curl(ctx, ["-s", "-o", "/dev/null", "-w", format, f"{fixture.base}/redir/1"])?
  assert single.stdout == f"302 0 {fixture.base}/redir/1 [{fixture.base}/redir/0]", single.stdout

  let chain = curl(ctx, ["-sL", "-o", "/dev/null", "-w", format, f"{fixture.base}/redir/2"])?
  assert chain.stdout == f"200 2 {fixture.base}/redir/0 []", chain.stdout
}

test test_curl_proto_limits_the_first_protocol { |ctx|
  for value in ["=https", "-http", "=http,=https", "-all,https", "=HTTPS"] {
    let denied = curl(ctx, ["-sS", "--proto", value, "http://127.0.0.1:1/"])?
    assert denied.status == 1, f"{value}: {denied.stderr}"
    assert denied.stderr == "curl: (1) Protocol \"http\" is disabled\n", f"{value}: {denied.stderr}"
    let implied = curl(ctx, ["-sS", "--proto", value, "127.0.0.1:1/"])?
    assert implied.status == 1, f"{value}: {implied.stderr}"
  }
  for value in ["=http", "http", "+https", "=https,http", "-https", "=all"] {
    let allowed = curl(ctx, ["-sS", "--proto", value, "http://127.0.0.1:1/"])?
    assert allowed.status == 7, f"{value}: {allowed.stderr}"
  }
}

test test_curl_proto_rejects_names_it_does_not_know { |ctx|
  let usage = "curl: try 'curl --help' or 'curl --manual' for more information\n"
  for option in ["--proto", "--proto-redir"] {
    let unknown = curl(ctx, ["-sS", option, "=https,bogus", "http://127.0.0.1:1/"])?
    assert unknown.status == 2
    assert unknown.stderr == f"curl: unrecognized protocol 'bogus'\ncurl: option {option}: is badly used here\n{usage}", unknown.stderr
    let bare = curl(ctx, ["-sS", option, "-", "http://127.0.0.1:1/"])?
    assert bare.status == 2
    assert bare.stderr == f"curl: unrecognized protocol ''\ncurl: option {option}: is badly used here\n{usage}", bare.stderr
    let none = curl(ctx, ["-sS", option, "-all", "http://127.0.0.1:1/"])?
    assert none.status == 2
    assert none.stderr == f"curl: option {option}: is badly used here\n{usage}", none.stderr
  }
}

test test_curl_proto_redir_refuses_a_redirect_before_requesting_it { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let refusal = "curl: (1) Protocol \"http\" is disabled (in redirect)\n"

  let dir = test.temp_dir(ctx, name: "curl-proto")?
  let refused = curl(ctx, ["-sSL", "--proto-redir", "=https", "-o", "new", f"{fixture.base}/redir/1"], dir:)?
  assert refused.status == 1, refused.stderr
  assert refused.stderr == refusal, refused.stderr
  assert ! fp"{dir}/new".exists()?

  fp"{dir}/kept".write("before\n")
  let kept = curl(ctx, ["-sSL", "--proto-redir", "-http", "-o", "kept", f"{fixture.base}/redir/1"], dir:)?
  assert kept.status == 1, kept.stderr
  assert fp"{dir}/kept".read_text()? == "before\n"

  # A reply that is no redirect, and a redirect nobody asked to follow, pass.
  let direct = curl(ctx, ["-sSL", "--proto-redir", "=https", f"{fixture.base}/redir/0"])?
  assert direct.status == 0, direct.stderr
  assert direct.stdout == "arrived\n"
  let returned = curl(ctx, ["-sS", "--proto-redir", "=https", f"{fixture.base}/redir/1"])?
  assert returned.status == 0, returned.stderr
  assert returned.stdout == "moved\n"
}

test test_curl_proto_redir_follows_allowed_redirects_like_an_unrestricted_one { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)
  let limit = ["--proto-redir", "=http"]

  let format = "%{http_code} %{num_redirects} %{url_effective}"
  let chain = curl(ctx, ["-sSL", @limit, "-o", "/dev/null", "-w", format, f"{fixture.base}/redir/3"])?
  assert chain.status == 0, chain.stderr
  assert chain.stdout == f"200 3 {fixture.base}/redir/0", chain.stdout

  let capped = curl(ctx, ["-sSL", @limit, "--max-redirs", "1", f"{fixture.base}/redir/3"])?
  assert capped.status == 47
  assert capped.stderr == "curl: (47) Maximum (1) redirects followed\n", capped.stderr

  let late = curl(ctx, ["-sSL", @limit, "--max-time", "1", f"{fixture.base}/slow"])?
  assert late.status == 28, late.stderr

  let rewritten = curl(ctx, ["-sSL", @limit, "-d", "a=b", f"{fixture.base}/moved/302"])?
  assert rewritten.stdout.starts_with("GET /echo\n"), rewritten.stdout
  let repeated = curl(ctx, ["-sSL", @limit, "-d", "a=b", f"{fixture.base}/moved/307"])?
  assert repeated.stdout.starts_with("POST /echo\n"), repeated.stdout
}

test test_curl_redirect_rewrites_post_like_curl { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  for code in ["301", "302", "303"] {
    let rewritten = curl(ctx, ["-sL", "-d", "a=b", f"{fixture.base}/moved/{code}"])?
    assert rewritten.stdout.starts_with("GET /echo\n"), f"{code}: {rewritten.stdout}"
    assert rewritten.stdout.ends_with("\n--\n"), f"{code}: {rewritten.stdout}"
    assert "Content-Length" not in rewritten.stdout and "Content-Type" not in rewritten.stdout, f"{code}: {rewritten.stdout}"
  }
  for code in ["307", "308"] {
    let kept = curl(ctx, ["-sL", "-d", "a=b", f"{fixture.base}/moved/{code}"])?
    assert kept.stdout.starts_with("POST /echo\n"), f"{code}: {kept.stdout}"
    assert kept.stdout.ends_with("\n--\na=b"), f"{code}: {kept.stdout}"
  }
}

test test_curl_output_names { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let named = curl(ctx, ["-s", "-O", f"{fixture.base}/dir/name.txt"])?
  assert named.status == 0
  assert fp"{named.dir}/name.txt".read_text()? == "named name.txt\n"

  let target_dir = fp"{named.dir}/target-dir"
  target_dir.mkdir()
  let linked_dir = fp"{named.dir}/linked-dir"
  linked_dir.symlink(to: target_dir)
  let linked = curl(ctx, ["-s", "-o", f"{linked_dir}/linked.txt", f"{fixture.base}/ok"], dir: named.dir)?
  assert linked.status == 0, linked.stderr
  assert fp"{target_dir}/linked.txt".read_text()? == "hello\n"

  let nameless = curl(ctx, ["-O", f"{fixture.base}/"])?
  assert nameless.status == 0
  assert fp"{nameless.dir}/curl_response".read_text()? == "root\n"
  assert nameless.stderr.starts_with("Warning: No remote filename, uses \"curl_response\"\n"), nameless.stderr

  let nested = curl(ctx, ["-s", "--create-dirs", "-o", "sub/dir/out.txt", f"{fixture.base}/ok"])?
  assert nested.status == 0
  assert fp"{nested.dir}/sub/dir/out.txt".read_text()? == "hello\n"

  let dash = curl(ctx, ["-s", "-o", "-", f"{fixture.base}/ok"])?
  assert dash.stdout == "hello\n"
}

test test_curl_several_urls_pair_with_outputs_and_exit_with_the_last { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-sf", "-o", "first.txt", f"{fixture.base}/ok", f"{fixture.base}/status/404", f"{fixture.base}/ok"])?
  assert result.status == 0
  assert fp"{result.dir}/first.txt".read_text()? == "hello\n"
  assert result.stdout == "hello\n"

  let last = curl(ctx, ["-sf", f"{fixture.base}/ok", f"{fixture.base}/status/404"])?
  assert last.status == 22
  assert last.stdout == "hello\n"
}

test test_curl_write_out_variables { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let url = f"{fixture.base}/ok"
  let result = curl(ctx, ["-s", "-o", "/dev/null", "-w", "%{http_code} %{size_download} %{url_effective} %{content_type} %{exitcode} %{method} %{scheme}\\n", url])?
  assert result.stdout == f"200 6 {url} text/plain 0 GET http\n", result.stdout

  let escapes = curl(ctx, ["-s", "-o", "/dev/null", "-w", "[%header{x-fixture}]%%\\t|%{http_version}|%{size_header}\\n", url])?
  assert escapes.stdout == "[yes]%\t|1.1|99\n", escapes.stdout

  let streams = curl(ctx, ["-s", "-o", "/dev/null", "-w", "out%{stderr}err%{stdout}again", url])?
  assert streams.stdout == "outagain", streams.stdout
  assert streams.stderr == "err", streams.stderr

  let unknown = curl(ctx, ["-s", "-o", "/dev/null", "-w", "%{no_such_variable}", url])?
  assert unknown.stdout == ""
  assert unknown.stderr == "curl: unknown --write-out variable: 'no_such_variable'\n"
}

test test_curl_connection_failures_have_curl_exit_codes { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let refused = curl(ctx, ["-sS", "http://127.0.0.1:1/"])?
  assert refused.status == 7
  assert rx"^curl: \(7\) Failed to connect to 127\.0\.0\.1:1 after [0-9]+ ms: Could not connect to server\n$".matches(refused.stderr), refused.stderr

  let timed = curl(ctx, ["-sS", "-m", "1", f"{fixture.base}/slow"])?
  assert timed.status == 28
  assert rx"^curl: \(28\) Operation timed out after [0-9]+ milliseconds with 0 bytes received\n$".matches(timed.stderr), timed.stderr

  let empty = curl(ctx, ["-sS", f"{fixture.base}/drop"])?
  assert empty.status == 52
  assert empty.stderr == "curl: (52) Empty reply from server\n"

  let missing = curl(ctx, ["-sS", "http://nonexistent.invalid/"])?
  assert missing.status == 6
  assert missing.stderr == "curl: (6) Could not resolve host: nonexistent.invalid (Domain name not found)\n", missing.stderr
}

test test_curl_usage_and_unsupported_options { |ctx|
  let none = curl(ctx, [])?
  assert none.status == 2
  assert none.stderr == "curl: try 'curl --help' or 'curl --manual' for more information\n"

  let no_url = curl(ctx, ["-s"])?
  assert no_url.status == 2
  assert no_url.stderr == "curl: (2) no URL specified\ncurl: try 'curl --help' or 'curl --manual' for more information\n", no_url.stderr

  let unknown = curl(ctx, ["--bogus", "http://x/"])?
  assert unknown.status == 2
  assert unknown.stderr == "curl: option --bogus: is unknown\ncurl: try 'curl --help' or 'curl --manual' for more information\n"

  let number = curl(ctx, ["--max-time", "abc", "http://x/"])?
  assert number.status == 2
  assert number.stderr == "curl: option --max-time: expected a proper numerical parameter\ncurl: try 'curl --help' or 'curl --manual' for more information\n"

  let missing_value = curl(ctx, ["-o"])?
  assert missing_value.status == 2
  assert missing_value.stderr.starts_with("curl: option -o: requires parameter\n")

  let proxy = curl(ctx, ["-x", "http://proxy.test:3128", "http://x/"])?
  assert proxy.status == 4
  assert proxy.stderr.starts_with("curl: option -x: the installed libcurl version doesn't support this\n"), proxy.stderr

  let scheme = curl(ctx, ["-sS", "ftp://127.0.0.1/file"])?
  assert scheme.status == 1
  assert scheme.stderr == "curl: (1) Protocol \"ftp\" not supported\n"

  let method = curl(ctx, ["-sS", "-X", "OPTIONS", "http://127.0.0.1:1/"])?
  assert method.status == 4
  assert method.stderr == "curl: (4) HTTP method OPTIONS is not supported by this implementation\n"

  let glob = curl(ctx, ["-sS", "http://127.0.0.1:1/[1-3]"])?
  assert glob.status == 3

  let data = curl(ctx, ["-s", "-d", "@/nonexistent/file", "http://x/"])?
  assert data.status == 26
  assert data.stderr == "curl: Failed to open /nonexistent/file\ncurl: option -d: error encountered when reading a file\ncurl: try 'curl --help' or 'curl --manual' for more information\n"
}

test test_curl_version_and_help { |ctx|
  let version = curl(ctx, ["--version"])?
  assert version.status == 0
  assert version.stdout.starts_with("curl 8.22.0 "), version.stdout
  assert "Protocols: http https\n" in version.stdout

  let help = curl(ctx, ["-h"])?
  assert help.status == 0
  assert help.stdout.starts_with("Usage: curl [options...] <url>\n")
}

test test_curl_write_failure_exits_23 { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "curl-write-failure")?
  let parent = fp"{root}/missing"
  let output = fp"{parent}/out"
  let result = curl(ctx, ["-sS", "-o", f"{output}", f"{fixture.base}/ok"])?
  assert result.status == 23
  assert result.stderr.starts_with("curl: (23) client returned ERROR on write"), result.stderr
  assert !parent.exists()?

  let file_parent = fp"{root}/file-parent"
  file_parent.write("")
  let invalid = curl(ctx, ["-sS", "-o", f"{file_parent}/out", f"{fixture.base}/ok"])?
  assert invalid.status == 23
  assert invalid.stderr.starts_with("curl: (23) client returned ERROR on write"), invalid.stderr
}

test test_curl_retry_repeats_transient_failures { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-o", "/dev/null", "--retry", "2", "--retry-delay", "1", f"{fixture.base}/status/503"])?
  assert result.status == 0
  assert "Warning: Problem : HTTP error. Retrying in 1 second. 2 retries left.\n" in result.stderr, result.stderr
  assert "Warning: Problem : HTTP error. Retrying in 1 second. 1 retry left.\n" in result.stderr, result.stderr

  let failing = curl(ctx, ["-sS", "-f", "--retry", "1", "--retry-delay", "1", f"{fixture.base}/status/503"])?
  assert failing.status == 22
  assert failing.stderr == "curl: (22) The requested URL returned error: 503\ncurl: (22) The requested URL returned error: 503\n", failing.stderr

  let permanent = curl(ctx, ["-sS", "-f", "--retry", "2", "--retry-delay", "1", f"{fixture.base}/status/404"])?
  assert permanent.status == 22
  assert permanent.stderr == "curl: (22) The requested URL returned error: 404\n"

  let refused = curl(ctx, ["--retry", "1", "--retry-delay", "1", "--retry-connrefused", "http://127.0.0.1:1/"])?
  assert refused.status == 7
  assert "Warning: Problem : connection refused. Retrying in 1 second. 1 retry left.\n" in refused.stderr, refused.stderr
}

test test_curl_cookie_jar_round_trips { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let root = test.temp_dir(ctx, name: "curl-cookies")?
  let stored = curl(ctx, ["-s", "-c", "jar.txt", f"{fixture.base}/cookie"], dir: root)?
  assert stored.status == 0
  let jar = fp"{root}/jar.txt".read_text()?
  assert jar.starts_with("# Netscape HTTP Cookie File\n# https://curl.se/docs/http-cookies.html\n"), jar
  assert "127.0.0.1\tFALSE\t/\tFALSE\t0\ta\tb\n" in jar
  assert "127.0.0.1\tFALSE\t/x\tFALSE\t0\tc\td\n" in jar

  let sent = curl(ctx, ["-s", "-b", "jar.txt", f"{fixture.base}/echo"], dir: root)?
  assert "\nCookie: a=b\n" in sent.stdout, sent.stdout

  let literal = curl(ctx, ["-s", "-b", "k=v; z=y", f"{fixture.base}/echo"])?
  assert "\nCookie: k=v; z=y\n" in literal.stdout, literal.stdout
}

test test_curl_compressed_requests_and_decodes_gzip { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", "--compressed", f"{fixture.base}/gzip"])?
  assert result.status == 0, result.stderr
  assert result.stdout == "compressed body\n"

  let raw = curl(ctx, ["-s", f"{fixture.base}/gzip"])?
  assert raw.stdout == "compressed body\n"
}

test test_curl_keeps_what_arrived_before_a_transfer_broke_off { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let url = f"{fixture.base}/cut/again"
  let cut = curl(ctx, ["-sS", "-w", "%{size_download} %{exitcode}", "-O", url])?
  assert cut.status == 18 and cut.stderr == "curl: (18) end of response with 60 bytes missing\n", cut.stderr
  assert cut.stdout == "40 18" and fp"{cut.dir}/again".read_bytes()?.len() == 40, cut.stdout
  assert curl(ctx, ["-sS", "-C", "-", "-O", url], dir: cut.dir)?.status == 18
  assert curl(ctx, ["-sS", "-C", "-", "-O", url], dir: cut.dir)?.status == 0
  let whole = fp"{cut.dir}/again".read_text()?
  assert whole.byte_len() == 100 and whole.ends_with("qrstuv"), whole
  let removed = curl(ctx, ["-sS", "--remove-on-error", "-O", url])?
  assert removed.status == 18 and ! fp"{removed.dir}/again".exists()?

  let stalled = curl(ctx, ["-sS", "-m", "1", "-o", "part", f"{fixture.base}/stall"])?
  assert stalled.status == 28 and stalled.stderr.ends_with(" milliseconds with 3 out of 10 bytes received\n"), stalled.stderr
  assert fp"{stalled.dir}/part".read_text()? == "abc"

  # An error page, or a server without ranges, doesn't take the place of the part that is here.
  let part = fp"{cut.dir}/part"; part.write("keep")
  for path in ["/status/404", "/ok"] {
    let refused = curl(ctx, ["-sS", "-C", "-", "-o", "part", f"{fixture.base}{path}"], dir: cut.dir)?
    assert refused.status == 33 and part.read_text()? == "keep", refused.stderr
  }
}

test test_curl_passes_output_on_as_it_arrives { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  # The limit ends the transfer before the server's last line, so the first was passed on on its own.
  let early = curl(ctx, ["-sSN", "-m", "1", f"{fixture.base}/drip"])?
  assert early.status == 28 and early.stdout == "first\n", early.stdout
  let started = time.now()
  assert curl(ctx, ["-sS", "--limit-rate", "1k", f"{fixture.base}/bytes/512"])?.stdout.byte_len() == 512
  assert time.now() - started >= 500
}

test test_curl_chooses_where_and_when_to_write { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let placed = curl(ctx, ["-sS", "--output-dir", "out", "--create-dirs", "-O", f"{fixture.base}/ok"])?
  assert placed.status == 0 and fp"{placed.dir}/out/ok".read_text()? == "hello\n", placed.stderr
  assert curl(ctx, ["-sS", "--no-clobber", "-o", "out/ok", f"{fixture.base}/dir/x"], dir: placed.dir)?.status == 0
  assert fp"{placed.dir}/out/ok".read_text()? == "hello\n" and fp"{placed.dir}/out/ok.1".read_text()? == "named x\n"

  let dated = curl(ctx, ["-sSR", "-O", f"{fixture.base}/dated"])?
  let file = fp"{dated.dir}/dated"
  assert dated.status == 0 and fs.stat(file)?.mtime_ns == 1704448800000000000, dated.stderr
  let same = curl(ctx, ["-sS", "-z", "dated", "-o", "dated", "-w", "%{http_code}", f"{fixture.base}/dated"], dir: dated.dir)?
  assert same.status == 0 and same.stdout == "304" and file.read_text()? == "dated\n", same.stderr

  let stopped = curl(ctx, ["-sf", "--fail-early", f"{fixture.base}/status/404", f"{fixture.base}/ok"])?
  assert stopped.status == 22 and stopped.stdout == ""
  # The way that install pages write it.
  let install = curl(ctx, ["--proto", "=http", "--tlsv1.2", "-sSf", f"{fixture.base}/ok"])?
  assert install.status == 0 and install.stdout == "hello\n", install.stderr
}

test test_curl_ranges_and_resume { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let part = curl(ctx, ["-s", "-r", "0-4", f"{fixture.base}/echo"])?
  assert part.status == 0
  assert "\nRange: bytes=0-4\n" in part.stdout, part.stdout

  let root = test.temp_dir(ctx, name: "curl-resume")?
  fp"{root}/file.bin".write("abcdefghijklmnopqrst")
  let resumed = curl(ctx, ["-s", "-C", "-", "-o", "file.bin", f"{fixture.base}/range"], dir: root)?
  assert resumed.status == 0, resumed.stderr
  assert fp"{root}/file.bin".read_bytes()?.len() == 100

  let complete = curl(ctx, ["-s", "-C", "-", "-o", "file.bin", f"{fixture.base}/range"], dir: root)?
  assert complete.status == 0
  assert fp"{root}/file.bin".read_bytes()?.len() == 100
}

test test_curl_max_filesize { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-sS", "--max-filesize", "3", f"{fixture.base}/ok"])?
  assert result.status == 63
  assert result.stdout == ""
  assert result.stderr == "curl: (63) Maximum file size exceeded\n"
}

test test_curl_verbose_describes_the_exchange { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl(ctx, ["-s", "-v", f"{fixture.base}/ok"])?
  assert result.stdout == "hello\n"
  assert "> GET /ok HTTP/1.1\n" in result.stderr, result.stderr
  assert "\n> User-Agent: curl/8.22.0\n" in result.stderr
  assert "\n< HTTP/1.1 200 OK\n" in result.stderr
  assert "\n< X-Fixture: yes\n" in result.stderr
  assert "\n{ [6 bytes data]\n" in result.stderr
}

test test_curl_progress_bar_and_stderr_redirection { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let bar = curl(ctx, ["-#", "-o", "/dev/null", f"{fixture.base}/ok"])?
  assert bar.stderr == "\r########################################################################" + " 100.0%\n", bar.stderr

  let quiet = curl(ctx, ["--no-progress-meter", "-o", "/dev/null", f"{fixture.base}/ok"])?
  assert quiet.stderr == ""

  let redirected = curl(ctx, ["-sS", "--stderr", "-", "http://127.0.0.1:1/"])?
  assert redirected.stderr == ""
  assert redirected.stdout.starts_with("curl: (7) Failed to connect to 127.0.0.1:1")
}

test test_curl_unreadable_trust_file_is_a_usage_error { |ctx|
  let result = curl(ctx, ["-sS", "--cacert", "/nonexistent/ca.pem", "https://127.0.0.1:1/"])?
  assert result.status == 2
  assert result.stderr == "curl: The file '/nonexistent/ca.pem' provided to --cacert does not exist\ncurl: option --cacert: is badly used here\ncurl: try 'curl --help' or 'curl --manual' for more information\n", result.stderr
}

test test_curl_tls_verification { |ctx|
  let tls = http_tls.start(ctx)?
  defer tls.handle.cancel(kill_after: 100ms)

  let untrusted = curl(ctx, ["-sS", tls.url])?
  assert untrusted.status == 60, untrusted.stderr
  assert untrusted.stderr.starts_with("curl: (60) SSL certificate problem: "), untrusted.stderr
  assert "More details here: https://curl.se/docs/sslcerts.html\n" in untrusted.stderr

  let insecure = curl(ctx, ["-sSk", "-o", "/dev/null", "-w", "%{http_code}", tls.url])?
  if http_tls.trust_policy_installed() {
    assert insecure.status == 35, insecure.stderr
    assert http_tls.UNVERIFIED_REFUSED in insecure.stderr, insecure.stderr
  } else {
    assert insecure.status == 0, insecure.stderr
    assert insecure.stdout == "200"
  }

  let trusted = curl(ctx, ["-sS", "--cacert", f"{tls.ca}", "-o", "/dev/null", "-w", "%{http_code}", tls.url])?
  assert trusted.status == 0, trusted.stderr
  assert trusted.stdout == "200"

  let bad = curl(ctx, ["-sS", "--cacert", f"{fp"{tls.ca.parent()}/leaf.key"}", tls.url])?
  assert bad.status == 77, bad.stderr
}

test test_curl_plain_http_needs_no_trust_store { |ctx|
  let server = http_loopback.start(ctx)?
  guard let fixture = server else { test.skip(SKIP); return }
  defer fixture.handle.cancel(kill_after: 100ms)

  let result = curl_without_trust_store(ctx, ["-sS", f"{fixture.base}/ok"])?
  assert result.status == 0, result.stderr
  assert result.stdout == "hello\n"
  assert result.stderr == ""
}

test test_curl_https_with_an_empty_trust_store_fails_unless_told_otherwise { |ctx|
  let tls = http_tls.start(ctx)?
  defer tls.handle.cancel(kill_after: 100ms)

  let distrusted = curl_without_trust_store(ctx, ["-sS", tls.url])?
  assert distrusted.status != 0, "an empty trust store must not verify a server"

  let insecure = curl_without_trust_store(ctx, ["-sSk", "-o", "/dev/null", "-w", "%{http_code}", tls.url])?
  if http_tls.trust_policy_installed() {
    assert insecure.status == 35, insecure.stderr
    assert http_tls.UNVERIFIED_REFUSED in insecure.stderr, insecure.stderr
  } else {
    assert insecure.status == 0, insecure.stderr
    assert insecure.stdout == "200"
  }

  let pinned = curl_without_trust_store(ctx, ["-sS", "--cacert", f"{tls.ca}", "-o", "/dev/null", "-w", "%{http_code}", tls.url])?
  assert pinned.status == 0, pinned.stderr
  assert pinned.stdout == "200"
}

test test_curl_cookie_expiry_adds_a_positive_max_age_to_the_wall_second {
  assert http_transfer.cookie_expiry(1700000000, 3600) == 1700003600
  assert http_transfer.cookie_expiry(0, 60) == 60
}

test test_curl_cookie_expiry_never_collapses_into_a_session_cookie {
  assert http_transfer.cookie_expiry(1700000000, 0) == 1
  assert http_transfer.cookie_expiry(1700000000, -1) == 1
  assert http_transfer.cookie_expiry(1700000000, -1700000000) == 1
  assert http_transfer.cookie_expiry(1700000000, -9223372036854775807) == 1
}

test test_curl_cookie_expiry_saturates_a_huge_max_age {
  let widest = 9223372036854775807
  assert http_transfer.cookie_expiry(1700000000, widest) == widest
  assert http_transfer.cookie_expiry(1700000000, widest - 1700000000) == widest
  assert http_transfer.cookie_expiry(1700000000, widest - 1700000001) == widest - 1
}

test test_curl_cookie_expiry_follows_an_injected_wall_jump {
  assert http_transfer.cookie_expiry(1700000000, 600) == 1700000600
  assert http_transfer.cookie_expiry(1699996400, 600) == 1699997000
  assert http_transfer.cookie_expiry(1700003600, 600) == 1700004200
}
