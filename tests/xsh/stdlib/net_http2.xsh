# HTTP/2 connections over loopback sockets. The protocol's corner cases that
# need a misbehaving peer are tests of `crates/xsh-net/src/http2.rs`.

type Ends = {
  client: Http2Connection,
  server: Http2Connection,
}

type Files = {
  cert_chain: Path,
  key: Path,
  ca: Path,
}

type Offer = {
  offered: List[Str],
  known: List[Str],
  agreed: Str?,
}

pure fixtures(test_file: Path) -> Files {
  let root = fp"{test_file.parent()}/../../../core/tests/fixtures/http-tls"
  {cert_chain: fp"{root}/leaf.pem", key: fp"{root}/leaf.key", ca: fp"{root}/ca.pem"}
}

proc ends() [net, error] -> Result[Ends] {
  let listener = net.listen("127.0.0.1", 0)?
  let client = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  let server = listener.accept(timeout: 5s)?
  Ok({client: client.http2_client()?, server: server.http2_server()?})
}

# Waits for an event of `conn` while the other end moves on too.
proc event_of(conn: Http2Connection, other: Http2Connection) [net, error] -> Result[net.Http2Event] {
  for _ in range(0, 500) {
    match conn.next_event(timeout: 0ms) {
      Ok(event) => return Ok(event)
      Err(.Timeout {..}) => let _ = net.wait_ready([], http2: [conn, other], timeout: 10ms)?
      Err(problem) => return Err(problem)
    }
  }

  fail "no event arrived"
}

proc open(pair: Ends, end: Bool) [net, error] -> Result[Int] {
  let id = pair.client.request("POST", "/a", "host", end:, timeout: 5s)?
  assert event_of(pair.server, pair.client)? is .Request(_)
  Ok(id)
}

test test_http2_carries_a_call_with_trailers {
  let pair = ends()?
  let id = pair.client.request("POST", "/svc/M?x=1", "host:80", headers: [{name: "TE", value: "trailers"}], timeout: 5s)?
  pair.client.send(id, b"ping", end: true, timeout: 5s)
  let sent: net.Http2Event = .Request({
    id,
    method: "POST",
    path: "/svc/M?x=1",
    authority: "host:80",
    headers: [{name: "te", value: "trailers"}],
    end: false,
  })
  assert event_of(pair.server, pair.client)? == sent
  assert event_of(pair.server, pair.client)? == .Data({id, data: b"ping", end: true})

  pair.server.respond(id, 200, headers: [{name: "content-type", value: "application/grpc"}])
  pair.server.send(id, b"pong")
  pair.server.send_trailers(id, [{name: "grpc-status", value: "0"}])
  if let Ok(.Response({id: answered, status, headers, end})) = event_of(pair.client, pair.server) {
    assert answered == id and status == 200 and ! end
    assert headers == [{name: "content-type", value: "application/grpc"}]
  } else {
    fail "another event arrived"
  }

  assert event_of(pair.client, pair.server)? == .Data({id, data: b"pong", end: false})
  assert event_of(pair.client, pair.server)? == .Trailers({id, headers: [{name: "grpc-status", value: "0"}]})
  assert pair.client.next_event(timeout: 0ms) is Err(.Timeout {..})

  # The stream is over, which is an ordinary thing to run into.
  assert pair.client.send(id, b"late") is Err(.Io {..})
  assert pair.server.reset(id) is Err(.Io {..})
  pair.client.finish()
  assert event_of(pair.client, pair.server)? == .Closed({code: 0})
  assert event_of(pair.server, pair.client)? == .Closed({code: 0})
  assert pair.server.next_event(timeout: 0ms) is Err(.Io {..})
  assert pair.server.next_event(timeout: 0ms) is Err(.Io {..})
}

test test_http2_streams_interleave {
  let pair = ends()?
  let first = open(pair, false)?
  let second = open(pair, false)?
  pair.client.send(first, b"1a")
  pair.client.send(second, b"2a")
  pair.client.send(first, b"1b", end: true)
  var seen: Map[Int, List[Str]] = {[first]: [], [second]: []}
  for _ in range(0, 3) {
    if let Ok(.Data({id, data, ..})) = event_of(pair.server, pair.client) {
      seen[id] += [data as Str]
    } else {
      fail "another event arrived"
    }
  }

  assert seen == {[first]: ["1a", "1b"], [second]: ["2a"]}
}

test test_http2_send_some_reports_room_and_writable {
  let pair = ends()?
  let id = open(pair, false)?
  let other = open(pair, false)?
  let block = b"x".repeat(1048576)?
  var sent = pair.client.send_some(id, block, timeout: 5s)?
  assert sent > 0 and sent < block.len()
  # Nothing reads the id, so its window fills and stays full.
  while let Ok(more) = pair.client.send_some(id, block[sent..], timeout: 20ms) {
    sent += more
    let _ = net.wait_ready([], http2: [pair.server], timeout: 0ms)?
  }

  assert sent < block.len()
  assert net.wait_ready([], http2: [pair.client], timeout: 20ms)?.http2 == []
  # The other stream still has room.
  assert pair.client.send_some(other, b"y", end: true, timeout: 5s)? == 1

  var received = 0
  var writable = false
  while ! writable {
    if let .Data({id: from, data, ..}) = event_of(pair.server, pair.client)? {
      if from == id { received += data.len() }
    }

    if let Ok(event) = pair.client.next_event(timeout: 0ms) { writable = event == .Writable({id}) }
  }

  assert received > 0
  assert pair.client.send_some(id, block[sent..], timeout: 0ms)? > 0
}

test test_http2_an_unfinished_send_resets_the_stream {
  let block = b"x".repeat(4194304)?
  for how in ["timeout", "within"] {
    let pair = ends()?
    let id = open(pair, false)?
    let other = open(pair, false)?
    if how == "timeout" {
      assert pair.client.send(id, block, timeout: 50ms) is Err(.Timeout {..})
    } else {
      let outcome = within 50ms { pair.client.send(id, block)? }
      assert outcome is Err(_)
    }

    assert pair.client.send(id, b"more") is Err(.Io {..})
    var ended = false
    while ! ended {
      match event_of(pair.server, pair.client) {
        Ok(.Data({end, ..})) => assert ! end
        Ok(.Reset(reset)) => {
          assert reset == {id, code: 8}
          ended = true
        }
        else => fail "another event arrived"
      }
    }

    pair.client.send(other, b"fine", end: true, timeout: 5s)
    assert event_of(pair.server, pair.client)? == .Data({id: other, data: b"fine", end: true})
  }
}

# The peer takes everything at once, so nothing but the clock ends the call.
test test_http2_a_send_to_a_quick_peer_ends_at_its_timeout {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let conn = listener.accept(timeout: 10s)?
      # The largest windows for a stream and for the connection.
      conn.send(b"\0\0\x06\x04\0\0\0\0\0\0\x04\x7f\xff\xff\xff\0\0\x04\x08\0\0\0\0\0\x7f\xff\0\0")
      while let Ok(part) = conn.recv(1048576, timeout: 10s) { break when part.is_empty() }
      true
    } else {
      let conn = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      let client = conn.http2_client()?
      let id = client.request("POST", "/", "h", timeout: 10s)?
      client.send(id, b"x".repeat(536870912)?, timeout: 5ms) is Err(.Timeout {..})
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_http2_paused_streams_hold_the_connection_window {
  let pair = ends()?
  let block = b"x".repeat(262144)?
  let streams: List[Int] = collect {
    for _ in range(0, 4) {
      let id = open(pair, false)?
      pair.server.pause(id)
      var sent = 0
      while sent < block.len() {
        sent += pair.client.send_some(id, block[sent..], timeout: 5s)?
        let _ = net.wait_ready([], http2: [pair.server, pair.client], timeout: 1ms)?
      }

      yield id
    }
  }
  let fifth = open(pair, false)?
  assert pair.client.send_some(fifth, b"x", timeout: 50ms) is Err(.Timeout {..})
  assert pair.server.next_event(timeout: 20ms) is Err(.Timeout {..})

  pair.server.reset(streams[0])
  assert event_of(pair.client, pair.server)? == .Reset({id: streams[0], code: 8})
  assert event_of(pair.client, pair.server)? == .Writable({id: fifth})
  assert pair.client.send_some(fifth, b"x", timeout: 5s)? == 1
  assert event_of(pair.server, pair.client)? == .Data({id: fifth, data: b"x", end: false})
  pair.server.pause(streams[1], paused: false)
  if let Ok(.Data({id, ..})) = event_of(pair.server, pair.client) {
    assert id == streams[1]
  } else {
    fail "another event arrived"
  }
}

test test_http2_a_server_can_answer_before_the_request_ends {
  let pair = ends()?
  let id = open(pair, false)?
  let answer = b"a".repeat(100000)?
  pair.server.respond(id, 200)
  pair.server.send(id, answer, timeout: 5s)
  pair.server.send_trailers(id, [{name: "grpc-status", value: "8"}])
  pair.server.reset(id, code: 0)
  assert event_of(pair.client, pair.server)? is .Response(_)
  var received = 0
  while received < answer.len() {
    if let Ok(.Data({data, ..})) = event_of(pair.client, pair.server) {
      received += data.len()
    } else {
      fail "another event arrived"
    }
  }

  assert event_of(pair.client, pair.server)? is .Trailers(_)
  assert pair.client.next_event(timeout: 20ms) is Err(.Timeout {..})
  assert pair.client.send(id, b"rest") is Err(.Io {..})
}

# One client stops reading. The loop never waits for it, so the other
# connection gets its answers.
test test_http2_a_slow_client_does_not_hold_up_the_others {
  let slow = ends()?
  let quick = ends()?
  let block = b"x".repeat(1048576)?
  let stuck = open(slow, true)?
  slow.server.respond(stuck, 200)
  var backlog = block
  let conns = [slow.server, quick.server]
  var answered = 0
  while let Ok(count) = slow.server.send_some(stuck, backlog, end: true, timeout: 0ms) { backlog = backlog[count..] }
  assert ! backlog.is_empty()
  for _ in range(0, 20) {
    let id = quick.client.request("GET", "/", "host", end: true, timeout: 5s)?
    let ready = net.wait_ready([], http2: conns, timeout: 5s)?
    assert ready.http2 == [1]
    assert quick.server.next_event(timeout: 0ms)? is .Request(_)
    quick.server.respond(id, 204, end: true)
    if let Ok(.Response({status, end, ..})) = event_of(quick.client, quick.server) {
      assert status == 204 and end
    } else {
      fail "another event arrived"
    }

    answered += 1
  }

  assert answered == 20
  # Once it reads again it gets the rest.
  var received = 0
  while received < block.len() {
    if let Ok(event) = slow.client.next_event(timeout: 10ms) {
      if let .Data({data, ..}) = event { received += data.len() }
    }

    if let Ok(event) = slow.server.next_event(timeout: 0ms) {
      if event == .Writable({id: stuck}) {
        let taken = slow.server.send_some(stuck, backlog, end: true, timeout: 0ms)?
        backlog = backlog[taken..]
      }
    }
  }
}

test test_http2_wait_ready_names_connections_with_events {
  let first = ends()?
  let second = ends()?
  let listener = net.listen("127.0.0.1", 0)?
  let servers = [first.server, second.server]
  # Greetings are no events.
  let quiet = net.wait_ready([], listeners: [listener], http2: servers, timeout: 50ms)?
  assert quiet == {readable: [], writable: [], listeners: [], http2: []}
  let id = second.client.request("GET", "/", "host", end: true, timeout: 5s)?
  let ready = net.wait_ready([], http2: servers, timeout: 5s)?
  assert ready.http2 == [1]
  assert second.server.next_event(timeout: 0ms)? is .Request(_)
  second.client.reset(id)
  assert net.wait_ready([], http2: servers, timeout: 5s)?.http2 == [1]
  assert second.server.next_event(timeout: 0ms)? == .Reset({id, code: 8})
  second.client.close()
  assert event_of(second.server, first.server)? == .Closed({code: 0})
  assert net.wait_ready([], http2: servers, timeout: 5s)?.http2 == [1]
}

test test_http2_negotiates_over_tls { |ctx|
  let files = fixtures(ctx.file)
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
    if role == "server" {
      let accepted = listener.accept(timeout: 10s)?
      assert accepted.alpn()? == null
      accepted.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s, alpn: ["h2", "http/1.1"])
      let protocol = accepted.alpn()?
      let server = accepted.http2_server()?
      var id = 0
      if let Ok(.Request({id: opened, path, ..})) = server.next_event(timeout: 10s) {
        assert path == "/tls"
        id = opened
      } else {
        fail "another event arrived"
      }

      server.respond(id, 204, end: true)
      server.finish()
      let last = server.next_event(timeout: 10s)?
      protocol == "h2" and last is .Closed({code: 0})
    } else {
      let conn = net.connect("127.0.0.1", listener.port, timeout: 10s)?
      conn.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s, alpn: ["h2"])
      let client = conn.http2_client()?
      let _ = client.request("GET", "/tls", "localhost", end: true, timeout: 10s)?
      let answered = client.next_event(timeout: 10s)? is .Response(_)
      answered and client.next_event(timeout: 10s)? is .Closed({code: 0})
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_http2_needs_h2_on_tls { |ctx|
  let files = fixtures(ctx.file)
  let listener = net.listen("127.0.0.1", 0)?
  # An offer the server ignores, one it accepts for another protocol, and one it refuses.
  let cases: List[Offer] = [
    {offered: ["h2"], known: [], agreed: null},
    {offered: ["h2", "http/1.1"], known: ["http/1.1"], agreed: "http/1.1"},
    {offered: ["h2"], known: ["http/1.1"], agreed: "refused"},
  ]
  for case in cases {
    let outcomes = ["server", "client"] |> par-map(jobs: 2) { |role|
      if role == "server" {
        let accepted = listener.accept(timeout: 10s)?
        let shaken = accepted.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s, alpn: case.known)
        if shaken is Ok(_) { let _ = accepted.recv(1, timeout: 10s) }
        true
      } else {
        let conn = net.connect("127.0.0.1", listener.port, timeout: 10s)?
        let shaken = conn.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s, alpn: case.offered)
        if case.agreed == "refused" {
          shaken is Err(.Tls {..})
        } else {
          conn.alpn()? == case.agreed and conn.http2_client() is Err(.Tls {..})
        }
      }
    } |> collect()
    assert outcomes == [true, true], case.agreed ?? "none"
  }
}

test test_http2_takes_the_connection_over {
  let listener = net.listen("127.0.0.1", 0)?
  let held = {conn: net.connect("127.0.0.1", listener.port, timeout: 5s)?}
  let client = held.conn.http2_client()?
  assert client.peer_port == listener.port
  assert held.conn.send(b"plain") is Err(.Io {..})
  assert held.conn.http2_client() is Err(.Io {..})
  assert held.conn.close() is Err(.Io {..})
  # A server that speaks something else.
  let accepted = listener.accept(timeout: 5s)?
  let other = net.connect("127.0.0.1", listener.port, timeout: 5s)?
  let server = listener.accept(timeout: 5s)?.http2_server()?
  other.send(b"GET / HTTP/1.1\r\nHost: h\r\n\r\n")
  assert server.next_event(timeout: 5s)? == .Closed({code: 1})
  assert accepted.recv(3, timeout: 5s)? == b"PRI"
}

test test_http2_refuses_what_does_not_fit { |ctx|
  let pair = ends()?
  assert pair.client.request("GET", "/", "host", headers: [{name: "connection", value: "close"}]) is Err(.Other {..})
  assert pair.client.request("GET", "no-slash", "host") is Err(.Other {..})
  let id = open(pair, false)?
  pair.client.reset(id)

  # A mistake in the script stops it, unlike what a peer can cause.
  for case in [
    {call: "server.send(id, b\"x\")?", reason: "needs respond before a body"},
    {call: "client.send(id + 2, b\"x\")?", reason: "invalid-argument"},
    {call: "let _ = server.request(\"GET\", \"/\", \"host\")?", reason: "invalid-argument"},
  ] {
    let source = f"""use net

let listener = net.listen("127.0.0.1", 0)?
let client = net.connect("127.0.0.1", listener.port)?.http2_client()?
let server = listener.accept()?.http2_server()?
let id = client.request("GET", "/", "host")?
let _ = server.next_event(timeout: 5s)?
{case.call}
print "went on"
"""
    let output = test.run_script(ctx, source)?
    assert ! output.success and "went on" not in output.stdout, case.call
    assert case.reason in output.stderr, output.stderr
  }
}
