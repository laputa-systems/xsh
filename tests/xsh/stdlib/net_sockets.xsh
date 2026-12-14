type TcpPair = {client: TcpConnection, server: TcpConnection}

proc loopback_pair() [net, error] -> Result[TcpPair] {
  let listener = net.listen("127.0.0.1", 0)?
  let client = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  let server = listener.accept(timeout: 5s)?
  Ok({client: client, server: server})
}

proc read_to_end(connection: TcpConnection) [net, error] -> Result[Bytes] {
  var received = b""
  while true {
    let chunk = connection.read(4096, timeout: 5s)?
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

  client.write(b"ping")
  client.shutdown()
  server.write(read_to_end(server)?)
  server.close()

  assert read_to_end(client)? == b"ping"
}

test test_tcp_accept_and_read_time_out {
  let listener = net.listen("127.0.0.1", 0)?
  assert listener.accept(timeout: 0ms) is Err(.Timeout {..})
  let started = time.monotonic()?
  assert listener.accept(timeout: 50ms) is Err(.Timeout {..})
  assert time.monotonic()? - started >= 50 * 1000 * 1000

  let pair = loopback_pair()?
  assert pair.server.read(1, timeout: 20ms) is Err(.Timeout {..})
  pair.client.write(b"ab")
  assert pair.server.read(1, timeout: 5s)? == b"a"
  assert pair.server.read(1, timeout: 5s)? == b"b"
}

test test_tcp_peer_close_ends_the_stream {
  let pair = loopback_pair()?
  pair.client.write(b"last")
  pair.client.close()
  assert read_to_end(pair.server)? == b"last"
  assert pair.server.read(1)? == b""
}

test test_tcp_write_after_local_shutdown_is_an_error_not_a_signal {
  let pair = loopback_pair()?
  pair.client.shutdown(how: .Write)
  assert pair.client.write(b"late") is Err(.Io {..})
  pair.server.write(b"still open")
  assert pair.client.read(64, timeout: 5s)? == b"still open"
}

test test_tcp_write_times_out_when_the_peer_does_not_read {
  let pair = loopback_pair()?
  var block = b"x"
  while block.len() < 64MiB {
    block = bytes.concat([block, block])
  }

  assert pair.client.write(block, timeout: 200ms) is Err(.Timeout {..})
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
    var head = b""
    while b"\r\n\r\n" not in head {
      let chunk = connection.read(4096, timeout: 10s)?
      assert chunk != b""
      head = bytes.concat([head, chunk])
    }

    assert head.utf8()?.starts_with("GET /greeting HTTP/1.1\r\n")
    connection.write(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
  }

  assert job.wait()?.body == b"hello"
}

test test_within_ends_a_blocked_accept {
  let listener = net.listen("127.0.0.1", 0)?
  let outcome = within 50ms {
    let _ = listener.accept()?
  }
  assert outcome is Err(_)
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
