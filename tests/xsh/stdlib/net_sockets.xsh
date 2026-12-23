use core.tests.support.http_fixture

type TcpPair = {client: TcpConnection, server: TcpConnection}

proc loopback_pair() [net, error] -> Result[TcpPair] {
  let listener = net.listen("127.0.0.1", 0)?
  let client = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  let server = listener.accept(timeout: 5s)?
  Ok({client: client, server: server})
}

proc recv_to_end(connection: TcpConnection) [net, error] -> Result[Bytes] {
  var received = b""
  while true {
    let chunk = connection.recv(4096, timeout: 5s)?
    break when chunk == b""
    received = bytes.concat([received, chunk])
  }

  Ok(received)
}

test test_tcp_echo_over_loopback {
  let listener = net.listen("127.0.0.1", 0)?
  assert listener.host == "127.0.0.1"
  assert listener.port > 0

  let client = net.connect("127.0.0.1", listener.port)?
  let server = listener.accept()?
  assert client.peer_host == "127.0.0.1"
  assert client.peer_port == listener.port
  assert server.local_port == listener.port
  assert server.peer_port == client.local_port

  client.send(b"ping")
  client.shutdown()
  server.send(recv_to_end(server)?)
  server.close()

  assert recv_to_end(client)? == b"ping"
}

test test_tcp_accept_and_recv_time_out {
  let listener = net.listen("127.0.0.1", 0)?
  assert listener.accept(timeout: 0ms) is Err(.Timeout {..})
  let started = time.monotonic()?
  assert listener.accept(timeout: 50ms) is Err(.Timeout {..})
  assert time.monotonic()? - started >= 50 * 1000 * 1000

  let pair = loopback_pair()?
  assert pair.server.recv(1, timeout: 20ms) is Err(.Timeout {..})
  pair.client.send(b"ab")
  assert pair.server.recv(1, timeout: 5s)? == b"a"
  assert pair.server.recv(1, timeout: 5s)? == b"b"
}

test test_tcp_peer_close_ends_the_stream {
  let pair = loopback_pair()?
  pair.client.send(b"last")
  pair.client.close()
  assert recv_to_end(pair.server)? == b"last"
  assert pair.server.recv(1)? == b""
}

test test_tcp_send_after_local_shutdown_is_an_error_not_a_signal {
  let pair = loopback_pair()?
  pair.client.shutdown(how: .Write)
  assert pair.client.send(b"late") is Err(.Io {..})
  pair.server.send(b"still open")
  assert pair.client.recv(64, timeout: 5s)? == b"still open"
}

test test_tcp_send_times_out_when_the_peer_does_not_receive {
  let pair = loopback_pair()?
  var block = b"x"
  while block.len() < 64MiB {
    block = bytes.concat([block, block])
  }

  assert pair.client.send(block, timeout: 200ms) is Err(.Timeout {..})
}

test test_tcp_closed_sockets_fail {
  let listener = net.listen("127.0.0.1", 0)?
  let port = listener.port
  let alias = listener
  listener.close()
  assert alias.accept(timeout: 0ms) is Err(.Io {..})
  assert alias.close() is Err(.Io {..})
  assert alias.port == port
  assert net.connect("127.0.0.1", port) is Err(.Connect {..})
}

test test_tcp_scope_closes_its_sockets {
  var port = 0
  with listener = net.listen("127.0.0.1", 0)? {
    port = listener.port
    let _ = net.connect("127.0.0.1", port)?
  }

  assert net.connect("127.0.0.1", port) is Err(.Connect {..})
}

test test_tcp_listener_serves_a_network_job {
  let listener = net.listen("127.0.0.1", 0)?
  let job = net.start({method: "GET", url: f"http://127.0.0.1:{listener.port}/greeting", timeout: 10s})?
  with connection = listener.accept(timeout: 10s)? {
    let head = http_fixture.read_head(connection)?
    assert head.bytes.starts_with(b"GET /greeting HTTP/1.1\r\n")
    http_fixture.reply_ok(connection, b"hello")
  }

  assert job.wait()?.body == b"hello"
}


test test_http_fixture_reads_fragmented_head_at_exact_limit {
  let pair = loopback_pair()?
  let start = b"POST /echo HTTP/1.1\r\nX-Fill: "
  let first = bytes.concat([start, b"x".repeat(4094 - start.len())?, b"\r\n"])
  let body = b"a\x00\xff"
  let complete = bytes.concat([first, b"\r\n"])
  pair.client.send(first, timeout: 5s)
  pair.client.send(bytes.concat([b"\r\n", body]), timeout: 5s)
  pair.client.shutdown()

  # The terminator cannot fit into one recv, and the cap includes it exactly.
  let head = http_fixture.read_head(pair.server, limit: complete.len())?
  assert head.bytes == complete
  assert head.buffered_body.is_empty()
  assert recv_to_end(pair.server)? == body
}

test test_http_fixture_preserves_nonempty_body_readahead {
  let header = b"POST /echo HTTP/1.1\r\nContent-Length: 8\r\n\r\n"
  let body = b"\x00\xff\r\n\r\nhi"
  let pair = loopback_pair()?
  pair.client.send(bytes.concat([header, body]), timeout: 5s)

  let request = http_fixture.read_head(pair.server)?
  assert request.bytes == header
  assert request.buffered_body == body
}

test test_http_fixture_rejects_head_above_the_limit {
  let pair = loopback_pair()?
  let head = b"GET / HTTP/1.1\r\nX-Fill: x\r\n\r\n"
  pair.client.send(head, timeout: 5s)

  if let Err(error) = http_fixture.read_head(pair.server, limit: head.len() - 1) {
    assert error.message == "HTTP fixture request head exceeds its byte limit"
  } else {
    test.fail("HTTP fixture accepted a head beyond its limit")
  }
}

test test_http_fixture_rejects_eof_before_head_terminator {
  let pair = loopback_pair()?
  pair.client.send(b"GET / HTTP/1.1\r\nX-Fill: x\r\n", timeout: 5s)
  pair.client.shutdown()

  if let Err(error) = http_fixture.read_head(pair.server) {
    assert error.message == "HTTP fixture request ended before the head terminator"
  } else {
    test.fail("HTTP fixture accepted a truncated request head")
  }
}

test test_within_ends_a_blocked_accept {
  let listener = net.listen("127.0.0.1", 0)?
  let outcome = within 50ms {
    let _ = listener.accept()?
  }
  assert outcome is Err(_)
}

# Both connections carry data before either server may finish, so one worker
# serving them in turn would time out.
test test_two_workers_hold_connections_from_one_listener {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "serve", "request"] |> par-map(jobs: 3) { |role|
    if role == "serve" {
      let connection = listener.accept(timeout: 5s)?
      connection.send(b"held")
      recv_to_end(connection)?
    } else {
      let first = net.connect("127.0.0.1", listener.port, timeout: 5s)?
      let second = net.connect("127.0.0.1", listener.port, timeout: 5s)?
      assert first.recv(4, timeout: 5s)? == b"held"
      assert second.recv(4, timeout: 5s)? == b"held"
      first.send(b"done")
      second.send(b"done")
      b"served"
    }
  } |> collect()
  assert outcomes == [b"done", b"done", b"served"]
  assert listener.accept(timeout: 0ms) is Err(.Timeout {..})
}

test test_a_slow_handler_does_not_block_another_worker {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "serve", "request"] |> par-map(jobs: 3) { |role|
    if role == "serve" {
      let connection = listener.accept(timeout: 5s)?
      let request = connection.recv(16, timeout: 5s)?
      if request == b"slow" {
        assert connection.recv(16, timeout: 5s)? == b"release"
      }

      connection.send(request)
      request
    } else {
      let slow = net.connect("127.0.0.1", listener.port, timeout: 5s)?
      slow.send(b"slow")
      let quick = net.connect("127.0.0.1", listener.port, timeout: 5s)?
      quick.send(b"quick")
      assert quick.recv(16, timeout: 5s)? == b"quick"
      assert slow.recv(16, timeout: 50ms) is Err(.Timeout {..})
      slow.send(b"release")
      slow.recv(16, timeout: 5s)?
    }
  } |> collect()
  assert outcomes[2] == b"slow"
}

test test_worker_accepts_honor_their_timeout_and_deadline {
  let listener = net.listen("127.0.0.1", 0)?
  let timed_out = [1, 2] |> par-map(jobs: 2) { |_| listener.accept(timeout: 50ms) is Err(.Timeout {..}) } |> collect()
  assert timed_out == [true, true]

  let started = time.monotonic()?
  let outcome = within 100ms {
    [1, 2] |> par-map(jobs: 2) { |_|
      let _ = listener.accept()?
      1
    } |> count()
  }
  assert outcome is Err(_)
  assert time.monotonic()? - started < 5 * 1000 * 1000 * 1000
  let _ = net.connect("127.0.0.1", listener.port)?
  let _ = listener.accept(timeout: 5s)?
}

test test_closing_a_listener_ends_accepts_in_other_workers {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["accept", "accept", "close"] |> par-map(jobs: 3) { |role|
    if role == "accept" {
      listener.accept(timeout: 10s) is Err(.Io {..})
    } else {
      time.sleep(100ms)
      listener.close()
      listener.accept(timeout: 0ms) is Err(.Io {..})
    }
  } |> collect()
  assert outcomes == [true, true, true]
  assert listener.close() is Err(.Io {..})
}

test test_a_connection_stays_with_the_worker_that_owns_it {
  let pair = loopback_pair()?
  let moved = [1, 2] |> par-map(jobs: 2) { |_| pair.client.send(b"x") is Err(.Io {..}) } |> collect()
  assert moved == [true, true]
  pair.client.send(b"ok")
  assert pair.server.recv(16, timeout: 5s)? == b"ok"
}

test test_tcp_calls_require_the_net_effect { |ctx|
  test.expect(
    ctx,
    "proc probe() [process, error] { let _ = net.listen(\"127.0.0.1\", 0)? }",
    status: 2,
    stderr: ["`net`"],
  )?

  test.expect(
    ctx,
    "proc probe(listener: TcpListener) [error] { let _ = listener.accept()? }",
    status: 2,
    stderr: ["`net`"],
  )?
}

test test_udp_datagrams_over_loopback {
  let receiver = net.udp_bind("127.0.0.1", 0)?
  let sender = net.udp_bind("127.0.0.1", 0)?
  assert receiver.host == "127.0.0.1"
  assert receiver.port > 0

  assert sender.send_to(b"ping", "127.0.0.1", receiver.port)? == 4
  let request = receiver.recv_from(timeout: 5s)?
  assert request.data == b"ping"
  assert request.host == "127.0.0.1"
  assert request.port == sender.port

  let _ = receiver.send_to(b"pong", request.host, request.port)?
  assert sender.recv_from()?.data == b"pong"
}

test test_udp_keeps_datagrams_whole {
  let receiver = net.udp_bind("127.0.0.1", 0)?
  let sender = net.udp_bind("127.0.0.1", 0)?
  var limit = 32KiB
  if system.uname()?.sysname == "Darwin" {
    let probe = run.capture --text /usr/sbin/sysctl -n net.inet.udp.maxdgram
    if probe.status.ok {
      let host_max = probe.stdout.trim().parse_int() ?? limit
      if host_max > 0 and host_max < limit { limit = host_max }
    }
  }
  let large = bytes.zero(limit)?

  let _ = sender.send_to(large, "127.0.0.1", receiver.port)?
  let _ = sender.send_to(b"y", "127.0.0.1", receiver.port)?
  assert receiver.recv_from(timeout: 5s)?.data == large
  assert receiver.recv_from(timeout: 5s)?.data == b"y"
}

test test_udp_recv_times_out {
  let socket = net.udp_bind("127.0.0.1", 0)?
  assert socket.recv_from(timeout: 0ms) is Err(.Timeout {..})
  assert socket.recv_from(timeout: 20ms) is Err(.Timeout {..})
}

test test_udp_broadcast_carries_a_wake_on_lan_packet {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the macOS loopback interface has no broadcast address")
    return
  }

  var packet = b"\xff\xff\xff\xff\xff\xff"
  for _ in range(16) {
    packet = bytes.concat([packet, b"\x02\0\0\0\0\x01"])
  }

  let receiver = net.udp_bind("0.0.0.0", 0)?
  let plain = net.udp_bind("127.0.0.1", 0)?
  assert plain.send_to(packet, "127.255.255.255", receiver.port) is Err(.Io {..})

  let sender = net.udp_bind("127.0.0.1", 0, broadcast: true)?
  assert sender.send_to(packet, "127.255.255.255", receiver.port)? == 102
  assert receiver.recv_from(timeout: 5s)?.data == packet
}

test test_udp_binds_to_an_interface {
  let loopback = if system.uname()?.sysname == "Linux" { "lo" } else { "lo0" }
  let receiver = net.udp_bind("127.0.0.1", 0, interface: loopback)?
  let sender = net.udp_bind("127.0.0.1", 0, interface: loopback, broadcast: true)?
  let _ = sender.send_to(b"bound", "127.0.0.1", receiver.port)?
  assert receiver.recv_from(timeout: 5s)?.data == b"bound"
  assert net.udp_bind("127.0.0.1", 0, interface: "xsh-absent0") is Err(.Io {..})
  assert net.udp_bind("127.0.0.1", 0, interface: "a-name-longer-than-any-interface") is Err(.Io {..})
}

test test_udp_closed_sockets_fail {
  let socket = net.udp_bind("127.0.0.1", 0)?
  let alias = socket
  socket.close()
  assert alias.send_to(b"late", "127.0.0.1", 9) is Err(.Io {..})
  assert alias.recv_from(timeout: 0ms) is Err(.Io {..})
  assert alias.close() is Err(.Io {..})
}

test test_udp_scope_closes_its_socket {
  var port = 0
  with socket = net.udp_bind("127.0.0.1", 0)? {
    port = socket.port
  }

  let deadline = time.monotonic()? + 5 * 1000 * 1000 * 1000
  var free = false
  while ! free and time.monotonic()? < deadline {
    free = net.udp_bind("127.0.0.1", port) is Ok(_)
  }

  assert free
}

test test_udp_bind_requires_the_net_effect { |ctx|
  test.expect(
    ctx,
    "proc probe() [process, error] { let _ = net.udp_bind(\"127.0.0.1\", 0)? }",
    status: 2,
    stderr: ["`net`"],
  )?
}

type TlsFiles = {cert_chain: Path, key: Path, ca: Path}

pure tls_files(repo: Path) -> TlsFiles {
  let root = fp"{repo}/core/tests/fixtures/http-tls"
  {cert_chain: fp"{root}/leaf.pem", key: fp"{root}/leaf.key", ca: fp"{root}/ca.pem"}
}

# Reads one request, headers and the body its Content-Length announces.
proc read_request(connection: TcpConnection, body_bytes: Int) [net, error] -> Result[Bytes] {
  var request = b""
  while b"\r\n\r\n" not in request or request.len() < body_bytes {
    let chunk = connection.recv(65536, timeout: 10s)?
    assert chunk != b""
    request = bytes.concat([request, chunk])
  }

  Ok(request)
}

test test_tls_serves_an_https_request { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let job = net.start(
    {method: "GET", url: f"https://127.0.0.1:{listener.port}/greeting", ca_certificate: files.ca, timeout: 10s},
  )?
  with connection = listener.accept(timeout: 10s)? {
    connection.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
    assert connection.tls_accept(cert_chain: files.cert_chain, key: files.key) is Err(.Tls {..})
    let head = http_fixture.read_head(connection)?
    assert head.bytes.starts_with(b"GET /greeting HTTP/1.1\r\n")
    http_fixture.reply_ok(connection, b"hello")
  }

  assert job.wait()?.body == b"hello"
}

test test_tls_accept_serves_each_pinned_version { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let versions: List[net.TlsVersion] = [.Tls12, .Tls13]
  for version in versions {
    let listener = net.listen("127.0.0.1", 0)?
    let job = net.start(
      {method: "GET", url: f"https://127.0.0.1:{listener.port}/", ca_certificate: files.ca, timeout: 10s},
    )?
    with connection = listener.accept(timeout: 10s)? {
      connection.tls_accept(cert_chain: files.cert_chain, key: files.key, version:, timeout: 10s)
      let _ = http_fixture.read_head(connection)?
      http_fixture.reply_ok(connection, b"hello")
    }

    assert job.wait()?.body == b"hello"
  }
}

test test_tls_carries_a_streamed_response { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      let connection = listener.accept(timeout: 10s)?
      connection.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      let _ = http_fixture.read_head(connection)?
      connection.send(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n")
      !(connection.recv(1, timeout: 10s) is Err(.Timeout {..}))
    } else {
      let response = net.open(
        {method: "GET", url: f"https://127.0.0.1:{listener.port}/", ca_certificate: files.ca, timeout: 10s},
      )?
      assert response.read(64, timeout: 10s)? == b"first"
      response.close()
      true
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_tls_close_ends_the_session { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let url = f"https://127.0.0.1:{listener.port}/"
  # A response without Content-Length ends with the session, which the client
  # accepts only when the server ends it before closing the socket.
  let job = net.start({method: "GET", url: url, ca_certificate: files.ca, timeout: 10s})?
  let connection = listener.accept(timeout: 10s)?
  connection.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
  let _ = http_fixture.read_head(connection)?
  connection.send(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nto the end")
  connection.close()

  assert job.wait()?.body == b"to the end"
}

test test_tls_moves_bodies_larger_than_the_socket_buffers { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  var block = b"x"
  while block.len() < 8MiB {
    block = bytes.concat([block, block])
  }

  let job = net.start(
    {
      method: "POST",
      url: f"https://127.0.0.1:{listener.port}/",
      ca_certificate: files.ca,
      body: block,
      max_body_bytes: 16777216,
      timeout: 60s,
    },
  )?
  with connection = listener.accept(timeout: 10s)? {
    connection.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
    let request = read_request(connection, block.len() + 1)?
    assert request.len() > block.len()
    connection.send(bytes.concat([bytes.from_text(f"HTTP/1.1 200 OK\r\nContent-Length: {block.len()}\r\n\r\n"), block]))
    connection.shutdown(how: .Write)
    assert connection.send(b"late") is Err(.Io {..})
    assert job.wait()?.body == block
  }
}

test test_tls_rejects_unusable_credentials { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let garbage = fp"{test.temp_dir(ctx, name: "tls-credentials")?}/garbage.pem"
  garbage.write("-----BEGIN PRIVATE KEY-----\nnot base64\n-----END PRIVATE KEY-----\n")
  let pair = loopback_pair()?
  let unusable = [
    {cert_chain: p"/nonexistent/leaf.pem", key: files.key},
    {cert_chain: files.cert_chain, key: p"/nonexistent/leaf.key"},
    {cert_chain: files.key, key: files.key},
    {cert_chain: files.cert_chain, key: files.cert_chain},
    {cert_chain: files.cert_chain, key: garbage},
    {cert_chain: garbage, key: files.key},
    {cert_chain: files.ca, key: files.key},
  ]
  for entry in unusable {
    assert pair.server.tls_accept(...entry) is Err(.Credentials {..})
  }

  # Nothing reached the wire, so the connection is still the plain one.
  pair.client.send(b"plain")
  assert pair.server.recv(64, timeout: 5s)? == b"plain"
}

test test_tls_accept_fails_when_the_client_does_not_speak_tls { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let pair = loopback_pair()?
  pair.client.send(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
  assert pair.server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 5s) is Err(.Tls {..})
  assert pair.server.send(b"in the clear") is Err(.Io {..})
  assert pair.server.close() is Err(.Io {..})
  assert b"HTTP" not in recv_to_end(pair.client)?
}

test test_tls_accept_fails_when_the_client_rejects_the_certificate { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let other_ca = fp"{ctx.file.parent()}/../../../crates/xsh-net/tests/fixtures/root-a.pem"
  let url = f"https://127.0.0.1:{listener.port}/"
  let job = net.start({method: "GET", url: url, ca_certificate: other_ca, timeout: 10s})?
  let connection = listener.accept(timeout: 10s)?
  assert connection.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s) is Err(.Tls {..})
  assert job.wait() is Err(NetError.Certificate {..})
}

test test_tls_accept_fails_when_the_client_leaves { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let silent = loopback_pair()?
  silent.client.close()
  assert silent.server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 5s) is Err(.Io {..})

  let partial = loopback_pair()?
  partial.client.send(b"\x16\x03\x01")
  partial.client.close()
  assert partial.server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 5s) is Err(.Io {..})
}

test test_tls_accept_times_out_and_closes_the_connection { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let pair = loopback_pair()?
  assert pair.server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 50ms) is Err(.Timeout {..})
  assert pair.client.recv(64, timeout: 5s)? == b""
  assert pair.server.tls_accept(cert_chain: files.cert_chain, key: files.key) is Err(.Io {..})
}

test test_within_ends_a_blocked_tls_accept { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let pair = loopback_pair()?
  let outcome = within 50ms {
    pair.server.tls_accept(cert_chain: files.cert_chain, key: files.key)?
  }
  assert outcome is Err(_)
  assert pair.client.recv(64, timeout: 5s)? == b""
}

test test_a_worker_is_told_that_a_captured_socket_is_not_its_own {
  let listener = net.listen("127.0.0.1", 0)?
  let client = net.connect("127.0.0.1", listener.port)?
  let server = listener.accept()?
  let told = [1, 2] |> par-map(jobs: 2) { |_n|
    if let Err(problem) = client.send(b"hi") { problem.message } else { "sent" }
  } |> collect()
  for message in told {
    assert "belongs to the worker or script that opened it" in message, message
  }

  client.send(b"hi")?
  assert server.recv(16)? == b"hi"
}
