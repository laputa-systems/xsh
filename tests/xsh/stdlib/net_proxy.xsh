##! HTTP requests through a proxy that the environment names. The test plays the proxy on a
##! loopback listener. Behind a tunnel it also plays the server, with a certificate for
##! `origin.test`, a name that resolves nowhere, so a request that skips the proxy fails.

use core.tests.support.http_fixture

# `user:s3cret` in Basic authorization.
const authorization = "Basic dXNlcjpzM2NyZXQ="

type Files = {cert_chain: Path, key: Path, ca: Path}

pure files(ctx: TestContext) -> Files {
  let root = fp"{ctx.file.parent()}/../../fixtures/net-proxy"
  {cert_chain: fp"{root}/leaf.pem", key: fp"{root}/leaf.key", ca: fp"{root}/ca.pem"}
}

# Every proxy variable, so that none is left over from the environment of the test run.
pure settings(changed: Map[Str]) -> Map[Str] {
  let names = ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY"]
  {[name]: changed.get(name) ?? "" for name in names}
}

proc head_text(connection: TcpConnection) [net, time, error] -> Result[Str] {
  http_fixture.read_head(connection)?.bytes.utf8()
}

# The message of a request that failed to connect.
proc refusal(answer: Result[Any, Error]) -> Result[Str] {
  if let Err(problem) = answer {
    assert problem is NetError.Connect {..}, problem.message
    return problem.message
  }

  fail "the request passed"
}

test test_https_uses_a_tunnel_and_keeps_its_connection { |ctx|
  let served = files(ctx)
  let listener = net.listen("127.0.0.1", 0)?
  let request = {method: "GET", url: "https://origin.test/greeting", ca_certificate: served.ca, timeout: 10s}
  env (settings({https_proxy: f"http://user:s3cret@127.0.0.1:{listener.port}"})) {
    let first = net.start(request)?
    with connection = listener.accept(timeout: 10s)? {
      let asked = head_text(connection)?
      assert asked.starts_with("CONNECT origin.test:443 HTTP/1.1\r\nHost: origin.test:443\r\n"), asked
      assert f"\r\nProxy-Authorization: {authorization}\r\n" in asked, asked
      connection.send(b"HTTP/1.1 200 Connection established\r\nVia: test\r\n\r\n")
      connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s)
      let inner = head_text(connection)?
      assert inner.starts_with("GET /greeting HTTP/1.1\r\n") and "origin.test\r\n" in inner, inner
      assert "authorization" not in inner.lower(), inner
      connection.send(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello")
      assert first.wait()?.body == b"hello"

      # The next request to the same server reuses the tunnel.
      let second = net.start(request)?
      assert head_text(connection)?.starts_with("GET /greeting HTTP/1.1\r\n")
      http_fixture.reply_ok(connection, b"again")
      assert second.wait()?.body == b"again"
    }
  }
}

test test_a_tunnel_does_not_weaken_certificate_checks { |ctx|
  let served = files(ctx)
  let listener = net.listen("127.0.0.1", 0)?
  env (settings({https_proxy: f"http://127.0.0.1:{listener.port}"})) {
    # The certificate is good, but for another name.
    let job = net.start({method: "GET", url: "https://other.test/", ca_certificate: served.ca, timeout: 10s})?
    with connection = listener.accept(timeout: 10s)? {
      assert head_text(connection)?.starts_with("CONNECT other.test:443 ")
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      assert connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s) is Err(_)
    }

    assert job.wait() is Err(NetError.Certificate {..})
  }
}

test test_plain_http_is_forwarded_whole {
  let listener = net.listen("127.0.0.1", 0)?
  env (settings({http_proxy: f"http://user:s3cret@127.0.0.1:{listener.port}"})) {
    let job = net.start({method: "GET", url: "http://origin.test:8080/a?b=c", timeout: 10s})?
    with connection = listener.accept(timeout: 10s)? {
      let asked = head_text(connection)?
      assert asked.starts_with("GET http://origin.test:8080/a?b=c HTTP/1.1\r\n"), asked
      assert "\r\nhost: origin.test:8080\r\n" in asked.lower(), asked
      assert authorization in asked, asked
      http_fixture.reply_ok(connection, b"forwarded")
    }

    let answer = job.wait()?
    assert answer.status == 200 and answer.body == b"forwarded"
  }
}

test test_loopback_and_no_proxy_hosts_connect_directly {
  let refusing = net.listen("127.0.0.1", 0)?
  let origin = net.listen("127.0.0.1", 0)?
  let proxy = f"http://127.0.0.1:{refusing.port}"
  env (settings({http_proxy: proxy, https_proxy: proxy})) {
    let job = net.start({method: "GET", url: f"http://127.0.0.1:{origin.port}/", timeout: 10s})?
    with connection = origin.accept(timeout: 10s)? {
      assert head_text(connection)?.starts_with("GET / HTTP/1.1\r\n")
      http_fixture.reply_ok(connection, b"direct")
    }

    assert job.wait()?.body == b"direct"
  }

  let listed: Map[Str] = {http_proxy: proxy, https_proxy: proxy, no_proxy: "other.test, .origin.test"}
  # The client of a CGI program chooses this one.
  let cgi: Map[Str] = {HTTP_PROXY: proxy}
  for variables in [listed, cgi] {
    env (settings(variables)) {
      let answer = net.request({method: "GET", url: "http://www.origin.test/", timeout: 10s})
      assert answer is Err(NetError.Dns {..})
    }
  }

  assert refusing.accept(timeout: 0ms) is Err(.Timeout {..})
}

test test_a_refused_tunnel_fails_without_the_password {
  let listener = net.listen("127.0.0.1", 0)?
  let answers = {
    ["HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n"]: "answered HTTP 407 when asked for a tunnel to origin.test:443",
    ["HTTP/1.1 502 Bad Gateway\r\n\r\n"]: "answered HTTP 502 when asked for a tunnel to origin.test:443",
    ["HTTP/1.1 200 OK\r\n\r\nearly"]: "sent data before it opened a tunnel to origin.test:443",
    ["SSH-2.0-OpenSSH\r\n"]: "did not answer with HTTP when asked for a tunnel to origin.test:443",
    ["HTTP/1.1 200 OK\r\nVia: "]: "closed the connection before it opened a tunnel to origin.test:443",
  }
  env (settings({https_proxy: f"http://user:s3cret@127.0.0.1:{listener.port}"})) {
    for answer in answers {
      let job = net.start({method: "GET", url: "https://origin.test/", timeout: 10s})?
      with connection = listener.accept(timeout: 10s)? {
        let _ = head_text(connection)?
        connection.send(bytes.from_text(answer.key))
      }

      let message = refusal(job.wait())?
      assert message == f"proxy 127.0.0.1:{listener.port} {answer.value}", message
      # A refused tunnel must not turn into a direct connection or a second try.
      assert listener.accept(timeout: 50ms) is Err(.Timeout {..})
    }
  }
}

test test_an_unreachable_proxy_fails_the_request {
  let listener = net.listen("127.0.0.1", 0)?
  let port = listener.port
  listener.close()
  env (settings({https_proxy: f"http://user:s3cret@127.0.0.1:{port}"})) {
    let message = refusal(net.request({method: "GET", url: "https://origin.test/", timeout: 10s}))?
    assert message.starts_with(f"proxy 127.0.0.1:{port}: ") and "s3cret" not in message, message
  }

  env (settings({https_proxy: "socks5://user:s3cret@127.0.0.1:1"})) {
    let message = refusal(net.request({method: "GET", url: "https://origin.test/", timeout: 10s}))?
    assert message == "https_proxy names a proxy that is not an http:// proxy", message
  }
}

test test_a_proxy_that_dies_midway_fails_the_request { |ctx|
  let served = files(ctx)
  let listener = net.listen("127.0.0.1", 0)?
  env (settings({https_proxy: f"http://127.0.0.1:{listener.port}"})) {
    let request = {method: "GET", url: "https://origin.test/", ca_certificate: served.ca, timeout: 10s}
    # Before the TLS handshake ends.
    let unopened = net.start(request)?
    with connection = listener.accept(timeout: 10s)? {
      let _ = head_text(connection)?
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      let _ = connection.recv(1, timeout: 10s)?
    }

    assert unopened.wait() is Err(_)

    # In the middle of the body.
    let cut = net.start(request)?
    with connection = listener.accept(timeout: 10s)? {
      let _ = head_text(connection)?
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s)
      let _ = head_text(connection)?
      connection.send(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npart")
    }

    assert cut.wait() is Err(_)
  }
}

test test_a_silent_proxy_is_bounded_by_connect_timeout {
  let listener = net.listen("127.0.0.1", 0)?
  env (settings({https_proxy: f"http://127.0.0.1:{listener.port}"})) {
    let job = net.start({method: "GET", url: "https://origin.test/", connect_timeout: 200ms, timeout: 10s})?
    with connection = listener.accept(timeout: 10s)? {
      let _ = head_text(connection)?
      assert job.wait() is Err(NetError.ConnectTimeout {..})
    }
  }
}

test test_a_callers_headers_reach_only_their_reader { |ctx|
  let served = files(ctx)
  let listener = net.listen("127.0.0.1", 0)?
  let proxy = f"http://user:s3cret@127.0.0.1:{listener.port}"
  let headers = [{name: "Proxy-Authorization", value: "Bearer mine"}, {name: "Host", value: "named.test"}]
  env (settings({http_proxy: proxy, https_proxy: proxy})) {
    # The proxy reads a forwarded request, so the caller's own header replaces the URL's password.
    let plain = net.start({method: "GET", url: "http://origin.test/", headers, timeout: 10s})?
    with connection = listener.accept(timeout: 10s)? {
      let asked = head_text(connection)?
      assert asked.starts_with("GET http://origin.test/ HTTP/1.1\r\n"), asked
      assert "Bearer mine" in asked and authorization not in asked, asked
      assert "\r\nhost: named.test\r\n" in asked.lower(), asked
      http_fixture.reply_ok(connection, b"")
    }

    assert plain.wait()?.status == 200

    # The server reads what is inside a tunnel.
    let secure = net.start({method: "GET", url: "https://origin.test/", headers, ca_certificate: served.ca, timeout: 10s})?
    with connection = listener.accept(timeout: 10s)? {
      let asked = head_text(connection)?
      assert asked.starts_with("CONNECT origin.test:443 ") and authorization in asked, asked
      assert "named.test" not in asked and "Bearer" not in asked, asked
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s)
      let inner = head_text(connection)?
      assert "\r\nhost: named.test\r\n" in inner.lower() and "proxy-authorization" not in inner.lower(), inner
      http_fixture.reply_ok(connection, b"")
    }

    assert secure.wait()?.status == 200
  }
}

test test_a_redirect_leaves_the_proxy_credentials_behind {
  let listener = net.listen("127.0.0.1", 0)?
  let direct = net.listen("127.0.0.1", 0)?
  let sent = [[], [{name: "Proxy-Authorization", value: "Bearer mine"}]]
  env (settings({http_proxy: f"http://user:s3cret@127.0.0.1:{listener.port}"})) {
    for headers in sent {
      let job = net.start({method: "GET", url: "http://origin.test/", headers, timeout: 10s})?
      with connection = listener.accept(timeout: 10s)? {
        assert "proxy-authorization: " in head_text(connection)?.lower()
        let location = f"http://127.0.0.1:{direct.port}/landed"
        connection.send(bytes.from_text(f"HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n"))
      }

      with connection = direct.accept(timeout: 10s)? {
        let landed = head_text(connection)?
        assert landed.starts_with("GET /landed HTTP/1.1\r\n"), landed
        assert "proxy-authorization" not in landed.lower(), landed
        http_fixture.reply_ok(connection, b"")
      }

      assert job.wait()?.redirect_count == 1
    }

    # A host that is never proxied gets no header that was meant for the proxy.
    let bypassed = net.start({method: "GET", url: f"http://127.0.0.1:{direct.port}/", headers: sent[1], timeout: 10s})?
    with connection = direct.accept(timeout: 10s)? {
      assert "proxy-authorization" not in head_text(connection)?.lower()
      http_fixture.reply_ok(connection, b"")
    }

    assert bypassed.wait()?.status == 200
  }
}

# Reads until the other side closes. A connection that stays open times out.
proc ended(connection: TcpConnection) [net, error] -> Bool {
  while true {
    match connection.recv(4096, timeout: 5s) {
      Ok(chunk) => return true when chunk.is_empty()
      Err(.Timeout {..}) => return false
      Err(_) => return true
    }
  }
}

test test_an_abandoned_forward_closes_its_connection {
  let listener = net.listen("127.0.0.1", 0)?
  let url = "http://origin.test/"
  let part = b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\npart"
  let cases = [
    {name: "headers", answer: b"", headers_timeout: 200ms, body_idle_timeout: 20s, timeout: 20s},
    {name: "body", answer: part, headers_timeout: 20s, body_idle_timeout: 200ms, timeout: 20s},
    {name: "total", answer: b"", headers_timeout: 20s, body_idle_timeout: 20s, timeout: 200ms},
    {name: "total in the body", answer: part, headers_timeout: 20s, body_idle_timeout: 20s, timeout: 400ms},
  ]
  env (settings({http_proxy: f"http://127.0.0.1:{listener.port}"})) {
    for case in cases {
      let {headers_timeout, body_idle_timeout, timeout, ..} = case
      let job = net.start({method: "GET", url, headers_timeout, body_idle_timeout, timeout})?
      with connection = listener.accept(timeout: 10s)? {
        let _ = head_text(connection)?
        connection.send(case.answer) unless case.answer.is_empty()
        assert job.wait() is Err(NetError.Timeout {..}), case.name
        assert ended(connection), case.name
      }
    }

    for answer in [b"", part] {
      let job = net.start({method: "GET", url, timeout: 20s})?
      with connection = listener.accept(timeout: 10s)? {
        let _ = head_text(connection)?
        connection.send(answer) unless answer.is_empty()
        job.cancel()
        assert ended(connection), "canceled"
      }
    }
  }
}

test test_http2_negotiates_through_a_tunnel { |ctx|
  let served = files(ctx)
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["proxy", "client"] |> par-map(jobs: 2) { |role|
    if role == "proxy" {
      let connection = listener.accept(timeout: 10s)?
      assert head_text(connection)?.starts_with("CONNECT origin.test:443 ")
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s, alpn: ["h2", "http/1.1"])
      let protocol = connection.alpn()?
      let server = connection.http2_server()?
      # Both requests are streams of the one tunneled connection.
      for _ in range(2) {
        if let Ok(.Request({id, path, ..})) = server.next_event(timeout: 10s) {
          assert path == "/h2"
          server.respond(id, 204, end: true)
        } else {
          fail "another event arrived"
        }
      }

      let _ = server.next_event(timeout: 5s)
      protocol == "h2"
    } else {
      var statuses = []
      env (settings({https_proxy: f"http://127.0.0.1:{listener.port}"})) {
        for _ in range(2) {
          let request = {method: "GET", url: "https://origin.test/h2", timeout: 10s}
          let answers = net.request_many({requests: [request], ca_certificate: served.ca})?
          statuses = [@statuses, answers[0]?.status]
        }
      }

      net.close_all_pools()
      statuses == [204, 204]
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_two_proxy_settings_never_share_a_connection { |ctx|
  let served = files(ctx)
  let first = net.listen("127.0.0.1", 0)?
  let second = net.listen("127.0.0.1", 0)?
  let request = {method: "GET", url: "https://origin.test/", ca_certificate: served.ca, timeout: 10s}
  var kept = []
  # The last round differs from the second only in its password.
  for round in [{at: first, user: ""}, {at: second, user: ""}, {at: second, user: "user:s3cret@"}] {
    env (settings({https_proxy: f"http://{round.user}127.0.0.1:{round.at.port}"})) {
      let job = net.start(request)?
      let connection = round.at.accept(timeout: 10s)?
      assert head_text(connection)?.starts_with("CONNECT origin.test:443 ")
      connection.send(b"HTTP/1.1 200 OK\r\n\r\n")
      connection.tls_accept(cert_chain: served.cert_chain, key: served.key, timeout: 10s)
      let _ = head_text(connection)?
      # The connection stays open and could serve the next request.
      connection.send(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
      assert job.wait()?.status == 200
      kept = [@kept, connection]
    }
  }

  for connection in kept {
    connection.close()
  }
}

test test_a_proxy_password_is_never_printed { |ctx|
  let listener = net.listen("127.0.0.1", 0)?
  let closed = listener.port
  listener.close()
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let script = ctx.temp_root / "request.xsh"
  script.write("""proc main_request() [net, error] {
  let _ = net.request({method: "GET", url: "https://origin.test/", timeout: 5s})?
}

main_request()?
""")
  for value in [
    f"http://user:s3cret@127.0.0.1:{closed}",
    "http://user:s3cret@",
    "http://user:s3cret@127.0.0.1:port",
    "https://user:s3cret@127.0.0.1:1",
    "user:s3cret",
  ] {
    env (settings({https_proxy: value})) {
      let plain = run.capture --text ${ctx.xsh_bin} $script
      let traced = run.capture --text $tool trace --raw --trace-format jsonl $script
      for ran in [plain, traced] {
        let printed = ran.stdout + ran.stderr
        assert ! ran.status.ok and ("https_proxy " in printed or "proxy 127.0.0.1:" in printed), printed
        assert "s3cret" not in printed, printed
      }
    }
  }
}
