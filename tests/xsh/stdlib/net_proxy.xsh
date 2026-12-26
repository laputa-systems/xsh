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
