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
  var large = b"x"
  while large.len() < 32KiB {
    large = bytes.concat([large, large])
  }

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
