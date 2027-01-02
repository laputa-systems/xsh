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

type TlsFiles = {cert_chain: Path, key: Path, ca: Path, client_ca: Path}

pure tls_files(repo: Path) -> TlsFiles {
  let root = fp"{repo}/core/tests/fixtures/http-tls"
  {cert_chain: fp"{root}/leaf.pem", key: fp"{root}/leaf.key", ca: fp"{root}/ca.pem", client_ca: fp"{root}/client-ca.pem"}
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
  let told = [1, 2] |> par-map(jobs: 2) { |_|
    if let Err(problem) = client.send(b"hi") { problem.message } else { "sent" }
  } |> collect()
  for message in told {
    assert "belongs to the worker or script that opened it" in message, message
  }

  client.send(b"hi")
  assert server.recv(16)? == b"hi"
}

pure net_variant(outcome: Result[Unit, NetError]) -> Str {
  match outcome {
    Ok(_) => "ok"
    Err(.Certificate {..}) => "certificate"
    Err(.Tls {..}) => "tls"
    Err(.TrustStore {..}) => "trust"
    Err(.Timeout {..}) => "timeout"
    Err(.Io {..}) => "io"
    Err(_) => "other"
  }
}

test test_tls_accept_with_client_ca_refuses_a_client_without_a_certificate { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      net_variant(server.tls_accept(
        cert_chain: files.cert_chain,
        key: files.key,
        client_ca: files.client_ca,
        timeout: 5s,
      ))
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      match client.tls_connect("localhost", ca_certificate: files.ca, timeout: 5s) {
        Err(.Tls {..}) => "tls",
        # TLS 1.3 finishes the client's side first, then reports the server's refusal on the read.
        Ok(_) => match client.recv(64, timeout: 5s) {
          Ok(b"") => "closed",
          Err(.Io {..}) => "io",
          Ok(_) => "data",
          Err(other) => net_variant(Err(other)),
        },
        Err(other) => net_variant(Err(other)),
      }
    }
  } |> collect()
  assert outcomes[0] == "tls", outcomes.join(",")
  assert outcomes[1] in ["tls", "io", "closed"], outcomes.join(",")
}

test test_tls_rejects_an_unusable_client_ca { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let dir = test.temp_dir(ctx, name: "tls-client-ca")?
  let garbage = fp"{dir}/garbage.pem"
  garbage.write("-----BEGIN CERTIFICATE-----\nnot base64\n-----END CERTIFICATE-----\n")
  let empty = fp"{dir}/empty.pem"
  empty.write("")
  let pair = loopback_pair()?
  let unusable = [p"/nonexistent/client-ca.pem", files.key, garbage, empty]
  for client_ca in unusable {
    assert pair.server.tls_accept(
      cert_chain: files.cert_chain,
      key: files.key,
      client_ca:,
      timeout: 10s,
    ) is Err(.TrustStore {..})
  }

  # Nothing reached the wire, so the connection is still the plain one.
  pair.client.send(b"plain")
  assert pair.server.recv(64, timeout: 5s)? == b"plain"
}

# Upgrades a plain connection the way STARTTLS protocols do and returns what
# each side reports. The server answers the request only once TLS is up.
proc starttls(files: TlsFiles, name: Str, ca: Path, version: net.TlsVersion) [net, error] -> Result[List[Str]] {
  let listener = net.listen("127.0.0.1", 0)?
  Ok(
    ["server", "client"] |> par-map(jobs: 2) { |role|
      if role == "server" {
        let server = listener.accept(timeout: 10s)?
        assert server.recv(1, timeout: 10s)? == b"?"
        server.send(b"S")
        let shaken = server.tls_accept(cert_chain: files.cert_chain, key: files.key, version:, timeout: 10s)
        if shaken is Ok(_) and server.recv(64, timeout: 10s)? == b"ping" { server.send(b"pong") }
        net_variant(shaken)
      } else {
        let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
        client.send(b"?")
        assert client.recv(1, timeout: 10s)? == b"S"
        let shaken = client.tls_connect(name, ca_certificate: ca, timeout: 10s)
        if shaken is Ok(_) {
          assert client.tls_connect(name, ca_certificate: ca) is Err(.Tls {..})
          client.send(b"ping")
          assert client.recv(64, timeout: 10s)? == b"pong"
          assert client.recv(64, timeout: 10s)? == b""
        } else {
          assert client.send(b"in the clear") is Err(.Io {..})
        }
    
        net_variant(shaken)
      }
    } |> collect(),
  )
}

test test_tls_connect_upgrades_a_connection { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let versions: List[net.TlsVersion] = [.Tls12, .Tls13]
  for version in versions {
    for name in ["localhost", "127.0.0.1"] {
      assert starttls(files, name, files.ca, version)? == ["ok", "ok"], name
    }
  }
}

test test_tls_connect_refuses_a_certificate_it_cannot_trust { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let other_ca = fp"{ctx.file.parent()}/../../../crates/xsh-net/tests/fixtures/root-a.pem"
  assert starttls(files, "example.test", files.ca, .Tls13)? == ["tls", "certificate"]
  assert starttls(files, "127.0.0.2", files.ca, .Tls12)? == ["tls", "certificate"]
  assert starttls(files, "localhost", other_ca, .Tls13)? == ["tls", "certificate"]
}

test test_tls_connect_that_cannot_start_leaves_the_connection_plain { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let pair = loopback_pair()?
  assert net_variant(pair.client.tls_connect("not a name", ca_certificate: files.ca)) == "tls"
  assert net_variant(pair.client.tls_connect("", ca_certificate: files.ca)) == "tls"
  assert net_variant(pair.client.tls_connect("localhost", ca_certificate: p"/nonexistent/ca.pem")) == "trust"
  assert net_variant(pair.client.tls_connect("localhost", ca_certificate: files.key)) == "trust"

  pair.client.send(b"plain")
  assert pair.server.recv(64, timeout: 5s)? == b"plain"
}

test test_tls_connect_closes_a_connection_whose_handshake_fails { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let plain = loopback_pair()?
  plain.server.send(b"HTTP/1.1 400 Bad Request\r\n\r\n")
  assert net_variant(plain.client.tls_connect("localhost", ca_certificate: files.ca, timeout: 5s)) == "tls"
  assert plain.client.send(b"in the clear") is Err(.Io {..})

  let gone = loopback_pair()?
  gone.server.close()
  assert net_variant(gone.client.tls_connect("localhost", ca_certificate: files.ca, timeout: 5s)) == "io"

  let silent = loopback_pair()?
  assert net_variant(silent.client.tls_connect("localhost", ca_certificate: files.ca, timeout: 50ms)) == "timeout"
  assert b"in the clear" not in recv_to_end(silent.server)?
  assert silent.client.close() is Err(.Io {..})
}

test test_within_ends_a_blocked_tls_connect { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let pair = loopback_pair()?
  let outcome = within 50ms {
    pair.client.tls_connect("localhost", ca_certificate: files.ca)?
  }
  assert outcome is Err(_)
}

test test_wait_ready_names_every_socket_that_can_be_used {
  let listener = net.listen("127.0.0.1", 0)?
  let first = loopback_pair()?
  let second = loopback_pair()?
  let servers = [first.server, second.server]
  let idle = net.wait_ready(servers, listeners: [listener], timeout: 0ms)?
  assert idle == {readable: [], writable: [], listeners: [], http2: []}

  second.client.send(b"hi")
  assert net.wait_ready(servers, listeners: [listener], timeout: 5s)? == {readable: [1], writable: [], listeners: [], http2: []}
  # What is left unread keeps the connection ready.
  assert second.server.recv(1, timeout: 0ms)? == b"h"
  assert net.wait_ready(servers, timeout: 0ms)?.readable == [1]
  assert second.server.recv(16, timeout: 0ms)? == b"i"
  assert net.wait_ready(servers, timeout: 0ms)?.readable == []

  let joining = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  first.client.close()
  second.client.send(b"again")
  # Each event arrives on its own, and stays until it is taken.
  assert net.wait_ready([first.server], timeout: 5s)?.readable == [0]
  assert net.wait_ready([second.server], timeout: 5s)?.readable == [0]
  assert net.wait_ready([], listeners: [listener], timeout: 5s)?.listeners == [0]
  let ready = net.wait_ready(servers, writable: [joining, second.server], listeners: [listener], timeout: 5s)?
  assert ready == {readable: [0, 1], writable: [0, 1], listeners: [0], http2: []}
  assert first.server.recv(16, timeout: 0ms)? == b""
  let _ = listener.accept(timeout: 0ms)?
}

test test_wait_ready_waits_for_the_first_event_or_its_timeout {
  let pair = loopback_pair()?
  let started = time.monotonic()?
  assert net.wait_ready([pair.server], timeout: 60ms)?.readable == []
  assert time.monotonic()? - started >= 60 * 1000 * 1000
  assert net.wait_ready([], timeout: 0ms)? == {readable: [], writable: [], listeners: [], http2: []}

  let port_listener = net.listen("127.0.0.1", 0)?
  let port = port_listener.port
  let outcomes = ["wait", "wake"] |> par-map(jobs: 2) { |role|
    if role == "wait" {
      let server = port_listener.accept(timeout: 5s)?
      let ready = net.wait_ready([server], timeout: 5s)?
      ready.readable == [0] and server.recv(16, timeout: 0ms)? == b"now"
    } else {
      let client = net.connect("127.0.0.1", port, timeout: 5s)?
      time.sleep(50ms)
      client.send(b"now")
      client.recv(1, timeout: 5s)? == b""
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_wait_ready_is_ended_by_a_deadline {
  let pair = loopback_pair()?
  let started = time.monotonic()?
  let outcome = within 50ms { net.wait_ready([pair.server])? }
  assert outcome is Err(_)
  assert time.monotonic()? - started < 5 * 1000 * 1000 * 1000
}

test test_wait_ready_refuses_sockets_it_cannot_wait_on {
  let ended = {listener: net.listen("127.0.0.1", 0)?}
  let pair = loopback_pair()?
  pair.server.close()
  assert net.wait_ready([pair.client, pair.server], timeout: 0ms) is Err(.Io {..})
  assert net.wait_ready([], writable: [pair.server], timeout: 0ms) is Err(.Io {..})
  ended.listener.close()
  assert net.wait_ready([], listeners: [ended.listener], timeout: 0ms) is Err(.Io {..})

  let told = [1, 2] |> par-map(jobs: 2) { |_|
    if let Err(problem) = net.wait_ready([pair.client], timeout: 0ms) { problem.message } else { "ready" }
  } |> collect()
  for message in told {
    assert "belongs to the worker or script that opened it" in message, message
  }
}

test test_wait_ready_sees_bytes_a_tls_session_already_holds { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      # One record: once part of it is read, nothing is left on the socket.
      server.send(b"abc")
      server.recv(1, timeout: 10s)? == b""
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      client.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s)
      let first = client.recv(1, timeout: 10s)?
      let ready = net.wait_ready([client], timeout: 0ms)?
      let rest = client.recv(16, timeout: 0ms)?
      first == b"a" and ready.readable == [0] and rest == b"bc" and net.wait_ready([client], timeout: 0ms)?.readable == []
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_send_some_reports_what_was_taken {
  let pair = loopback_pair()?
  assert pair.client.send_some(b"")? == 0
  let block = b"0123456789abcdef".repeat(1048576)?
  let taken = pair.client.send_some(block, timeout: 5s)?
  assert taken > 0 and taken < block.len()
  # The peer reads nothing, so the buffers fill and a call takes no more.
  var sent = taken
  while true {
    match pair.client.send_some(block[sent..], timeout: 0ms) {
      Ok(more) => sent += more
      Err(.Timeout {..}) => break
      Err(other) => fail other.message
    }
  }

  assert net.wait_ready([], writable: [pair.client], timeout: 0ms)?.writable == []
  var received = 0
  while received < sent {
    let chunk = pair.server.recv(1048576, timeout: 5s)?
    assert chunk == block[received..received + chunk.len()]
    received += chunk.len()
  }

  assert received == sent
  assert net.wait_ready([], writable: [pair.client], timeout: 5s)?.writable == [0]
  pair.client.shutdown()
  assert pair.client.send_some(b"late") is Err(.Io {..})
}

test test_send_some_carries_a_whole_body_over_tls { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let block = b"0123456789abcdef".repeat(262144)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      recv_to_end(server)? == block
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      client.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s)
      var sent = 0
      while sent < block.len() {
        match client.send_some(block[sent..], timeout: 0ms) {
          Ok(more) => sent += more
          Err(.Timeout {..}) => assert net.wait_ready([], writable: [client], timeout: 10s)?.writable == [0]
          Err(other) => fail other.message
        }
      }

      client.shutdown()
      true
    }
  } |> collect()
  assert outcomes == [true, true]
}

# Everything was taken, so the caller has nothing left to wait for writing with.
test test_wait_ready_goes_on_with_tls_records_send_some_left_queued { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let block = b"0123456789abcdef".repeat(4096)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      let side = listener.accept(timeout: 10s)?
      server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      # Reads nothing before the client could queue no more.
      let expected = side.recv(32, timeout: 10s)?.utf8()?.parse_int()?
      var received = 0
      while received < expected {
        let chunk = server.recv(32768, timeout: 5s)?
        assert chunk == block[received % 16..received % 16 + chunk.len()]
        received += chunk.len()
      }
      server.send(b"all")
      received == expected
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      let side = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      client.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s)
      var sent = 0
      while true {
        match client.send_some(block[sent % 65536..], timeout: 0ms) {
          Ok(more) => sent += more
          Err(.Timeout {..}) => break
          Err(other) => fail other.message
        }
      }
      side.send(bytes.from_text(f"{sent}"))
      let ready = net.wait_ready([client], timeout: 5s)?
      ready.readable == [0] and client.recv(16, timeout: 1s)? == b"all"
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_wait_ready_fails_when_another_worker_closes_a_listener {
  let shared = {listener: net.listen("127.0.0.1", 0)?}
  let port = shared.listener.port
  let outcomes = ["wait", "close"] |> par-map(jobs: 2) { |role|
    if role == "wait" {
      net.wait_ready([], listeners: [shared.listener], timeout: 10s) is Err(.Io {..})
    } else {
      time.sleep(100ms)
      shared.listener.close()
      true
    }
  } |> collect()
  assert outcomes == [true, true]
  assert net.connect("127.0.0.1", port, timeout: 1s) is Err(.Connect {..})
}

test test_wait_any_reports_ready_udp_connections_listeners_and_files { |ctx|
  let first = net.udp_bind("127.0.0.1", 0)?
  let second = net.udp_bind("127.0.0.1", 0)?
  let sender = net.udp_bind("127.0.0.1", 0)?
  let listener = net.listen("127.0.0.1", 0)?
  let pair = loopback_pair()?
  let dir = test.temp_dir(ctx, name: "wait-any")?
  let file = fs.open_file(fp"{dir}/data", create: true, exclusive: true)?

  assert net.wait_any([first, second], timeout: 0ms)? == {udp_readable: [], udp_writable: [], readable: [], writable: [], listeners: [], files: []}
  assert net.wait_any([], udp_writable: [second], timeout: 0ms)?.udp_writable == [0]
  assert net.wait_any([], tls_writable: [pair.client], timeout: 0ms)?.writable == [0]
  assert net.wait_any([], files: [file], timeout: 0ms)?.files == [0]

  let _ = sender.send_to(b"ping", "127.0.0.1", second.port)?
  pair.client.send(b"hi")
  let joining = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  let ready = net.wait_any(
    [first, second],
    tls_readable: [pair.server],
    tls_writable: [pair.client],
    listeners: [listener],
    files: [file],
    timeout: 5s,
  )?
  assert ready == {udp_readable: [1], udp_writable: [], readable: [0], writable: [0], listeners: [0], files: [0]}
  assert second.recv_from(timeout: 0ms)?.data == b"ping"
  assert net.wait_any([first, second], timeout: 0ms)?.udp_readable == []
  assert pair.server.recv(16, timeout: 0ms)? == b"hi"
  assert net.wait_any([], tls_readable: [pair.server], timeout: 0ms)?.readable == []
  let accepted = listener.accept(timeout: 0ms)?
  assert accepted.peer_port == joining.local_port
}

test test_wait_any_waits_for_the_first_event_or_its_timeout {
  let pair = loopback_pair()?
  let started = time.monotonic()?
  assert net.wait_any([], tls_readable: [pair.server], timeout: 60ms)? == {udp_readable: [], udp_writable: [], readable: [], writable: [], listeners: [], files: []}
  assert time.monotonic()? - started >= 60 * 1000 * 1000
  assert net.wait_any([], timeout: 0ms)? == {udp_readable: [], udp_writable: [], readable: [], writable: [], listeners: [], files: []}

  let listener = net.listen("127.0.0.1", 0)?
  let port = listener.port
  let outcomes = ["wait", "wake"] |> par-map(jobs: 2) { |role|
    if role == "wait" {
      let server = listener.accept(timeout: 5s)?
      let ready = net.wait_any([], tls_readable: [server], timeout: 5s)?
      ready.readable == [0] and server.recv(16, timeout: 0ms)? == b"now"
    } else {
      let client = net.connect("127.0.0.1", port, timeout: 5s)?
      time.sleep(50ms)
      client.send(b"now")
      client.recv(1, timeout: 5s)? == b""
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_wait_any_is_ended_by_a_deadline {
  let pair = loopback_pair()?
  let started = time.monotonic()?
  let outcome = within 50ms { net.wait_any([], tls_readable: [pair.server])? }
  assert outcome is Err(_)
  assert time.monotonic()? - started < 5 * 1000 * 1000 * 1000
}

test test_wait_any_refuses_sockets_and_files_it_cannot_wait_on { |ctx|
  let ended = {listener: net.listen("127.0.0.1", 0)?, socket: net.udp_bind("127.0.0.1", 0)?}
  let pair = loopback_pair()?
  pair.server.close()
  assert net.wait_any([], tls_readable: [pair.server], timeout: 0ms) is Err(.Io {..})
  assert net.wait_any([], tls_writable: [pair.server], timeout: 0ms) is Err(.Io {..})
  ended.listener.close()
  assert net.wait_any([], listeners: [ended.listener], timeout: 0ms) is Err(.Io {..})
  ended.socket.close()
  assert net.wait_any([ended.socket], timeout: 0ms) is Err(.Io {..})
  assert net.wait_any([], udp_writable: [ended.socket], timeout: 0ms) is Err(.Io {..})

  let dir = test.temp_dir(ctx, name: "wait-any-closed")?
  let file = fs.open_file(fp"{dir}/data", create: true)?
  let closed_file = file
  file.close()
  assert net.wait_any([], files: [closed_file], timeout: 0ms) is Err(.Io {..})

  let shared_socket = net.udp_bind("127.0.0.1", 0)?
  let shared_file = fs.open_file(fp"{dir}/shared", create: true)?
  let told = [1, 2] |> par-map(jobs: 2) { |_|
    let socket_message = if let Err(problem) = net.wait_any([shared_socket], timeout: 0ms) { problem.message } else { "ready" }
    let file_message = if let Err(problem) = net.wait_any([], files: [shared_file], timeout: 0ms) { problem.message } else { "ready" }
    [socket_message, file_message]
  } |> collect()
  for messages in told {
    assert "the socket belongs to the worker or script that opened it" in messages[0], messages[0]
    assert "the file belongs to the worker or script that opened it" in messages[1], messages[1]
  }
}

test test_wait_any_sees_bytes_a_tls_session_already_holds { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      # One record: once part of it is read, nothing is left on the socket.
      server.send(b"abc")
      server.recv(1, timeout: 10s)? == b""
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      client.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s)
      let first = client.recv(1, timeout: 10s)?
      let ready = net.wait_any([], tls_readable: [client], timeout: 0ms)?
      let rest = client.recv(16, timeout: 0ms)?
      first == b"a" and ready.readable == [0] and rest == b"bc" and net.wait_any([], tls_readable: [client], timeout: 0ms)?.readable == []
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_wait_any_goes_on_with_tls_records_send_some_left_queued { |ctx|
  let files = tls_files(fp"{ctx.file.parent()}/../../..")
  let listener = net.listen("127.0.0.1", 0)?
  let block = b"0123456789abcdef".repeat(4096)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let server = listener.accept(timeout: 10s)?
      let side = listener.accept(timeout: 10s)?
      server.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s)
      # Reads nothing before the client could queue no more.
      let expected = side.recv(32, timeout: 10s)?.utf8()?.parse_int()?
      var received = 0
      while received < expected {
        let chunk = server.recv(32768, timeout: 5s)?
        assert chunk == block[received % 16..received % 16 + chunk.len()]
        received += chunk.len()
      }
      server.send(b"all")
      received == expected
    } else {
      let client = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      let side = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      client.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s)
      var sent = 0
      while true {
        match client.send_some(block[sent % 65536..], timeout: 0ms) {
          Ok(more) => sent += more
          Err(.Timeout {..}) => break
          Err(other) => fail other.message
        }
      }
      side.send(bytes.from_text(f"{sent}"))
      let ready = net.wait_any([], tls_readable: [client], timeout: 5s)?
      ready.readable == [0] and client.recv(16, timeout: 1s)? == b"all"
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_wait_any_fails_when_another_worker_closes_a_listener {
  let shared = {listener: net.listen("127.0.0.1", 0)?}
  let port = shared.listener.port
  let outcomes = ["wait", "close"] |> par-map(jobs: 2) { |role|
    if role == "wait" {
      net.wait_any([], listeners: [shared.listener], timeout: 10s) is Err(.Io {..})
    } else {
      time.sleep(100ms)
      shared.listener.close()
      true
    }
  } |> collect()
  assert outcomes == [true, true]
  assert net.connect("127.0.0.1", port, timeout: 1s) is Err(.Connect {..})
}
