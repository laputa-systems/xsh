# What an HTTP/2 connection says about its end, against a peer that writes raw
# frames and counts what it really receives. Every scenario runs with this
# implementation as server and as client, with and without TLS.
#
# In all of them the peer's side of stream 1 is over at once, and this side
# sends a body and trailers.

type Setup = {
  scenario: Str,
  # The part this implementation plays.
  part: Str,
  tls: Bool,
  # Whether the peer ends its TLS session before it closes the socket.
  clean: Bool,
}

type Files = {
  cert_chain: Path,
  key: Path,
  ca: Path,
}

type Frame = {
  kind: Int,
  flags: Int,
  id: Int,
  payload: Bytes,
}

# What one side saw: this side's events and how much it queued on stream 1, or
# how much of that the peer received.
type Account = {
  events: List[Str],
  body: Int,
  ended: Bool,
}

# The socket took the whole answer before the peer could lower the window, so the
# scenario did not happen.
error Missed = Drained

pure fixtures(test_file: Path) -> Files {
  let root = fp"{test_file.parent()}/../../../core/tests/fixtures/http-tls"
  {cert_chain: fp"{root}/leaf.pem", key: fp"{root}/leaf.key", ca: fp"{root}/ca.pem"}
}

pure frame(kind: Int, flags: Int, id: Int, payload: Bytes) -> Result[Bytes] {
  let size = bytes.pack_be(payload.len(), 4)?[1..]
  Ok(bytes.concat([size, bytes.pack_be(kind, 1)?, bytes.pack_be(flags, 1)?, bytes.pack_be(id, 4)?, payload]))
}

# SETTINGS_INITIAL_WINDOW_SIZE.
pure window(size: Int) -> Result[Bytes] {
  frame(4, 0, 0, bytes.concat([b"\0\x04", bytes.pack_be(size, 4)?]))
}

pure reset(id: Int, code: Int) -> Result[Bytes] { frame(3, 0, id, bytes.pack_be(code, 4)?) }

proc read_exactly(conn: TcpConnection, count: Int) [net, error] -> Result[Bytes?] {
  var left = count
  let parts: List[Bytes] = collect {
    while left > 0 {
      let part = conn.recv(left, timeout: 10s)?
      return Ok(null) when part.is_empty()
      left -= part.len()
      yield part
    }
  }

  Ok(bytes.concat(parts))
}

proc read_frame(conn: TcpConnection) [net, error] -> Result[Frame?] {
  let head = read_exactly(conn, 9)?
  return Ok(null) when head == null
  let size = bytes.unpack_be(head, 4)? / 256
  let payload = if size == 0 { b"" } else { read_exactly(conn, size)? }
  return Ok(null) when payload == null
  let found: Frame = Frame(
    kind: bytes.unpack_be(head, 1, 3)?,
    flags: bytes.unpack_be(head, 1, 4)?,
    id: bytes.unpack_be(head, 4, 5)?,
    payload:,
  )
  Ok(found)
}

proc answer(conn: TcpConnection, goal: Str, reply: Bytes) [net, error] {
  let sent = conn.send(reply)
  return when goal == "close" and sent is Err(.Io {..})
  sent?
}

# Reads until a ping comes back, the end of stream 1, or the end of the
# connection, and answers what must be answered. The answer to a ping follows
# everything that the window lets out. When the end is the goal, a reset is one
# too: the other side can be gone before it has read an answer.
proc read_until(conn: TcpConnection, goal: Str, before: Account) [net, error] -> Result[Account] {
  var {events, body, ended} = before
  if goal == "ping" { conn.send(frame(6, 0, 0, b"barrier!")?) }
  while true {
    let found = read_frame(conn)
    break when goal == "close" and found is Err(NetError.Io {..})
    let next = found?
    break when next == null
    match next.kind {
      0 => {
        if next.id == 1 {
          body += next.payload.len()
          ended = next.flags % 2 == 1
        }
      }
      1 => if next.id == 1 and next.flags % 2 == 1 { ended = true }
      4 => if next.flags == 0 { answer(conn, goal, frame(4, 1, 0, b"")?) }
      6 => {
        if next.flags == 0 {
          answer(conn, goal, frame(6, 1, 0, next.payload)?)
        } else {
          # Answers to other pings of the scenario can come first.
          break when goal == "ping" and next.payload == b"barrier!"
        }
      }
      7 => events += [f"goaway {bytes.unpack_be(next.payload, 4, 4)?}"]
      else => {}
    }

    break when goal == "end" and ended
  }

  Ok({events, body, ended})
}

# Greets as the other part would, and ends the peer's side of stream 1.
proc greet(conn: TcpConnection, setup: Setup) [net, error] {
  let greeting = bytes.concat([window(1073741824)?, frame(8, 0, 0, bytes.pack_be(1073676288, 4)?)?])
  if setup.part == "server" {
    # POST, `/`, `http` and an authority.
    conn.send(bytes.concat([b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", greeting, frame(1, 5, 1, b"\x83\x84\x86A\x01h")?]))
    return
  }

  let _ = read_exactly(conn, 24)?
  conn.send(greeting)
  while let Ok(next) = read_frame(conn) {
    guard next != null else { fail "the client left" }
    break when next.kind == 1
  }

  if setup.scenario != "goaway" { conn.send(frame(1, 5, 1, b"\x88")?) }
  Ok()
}

proc peer(conn: TcpConnection, gate: TcpListener, setup: Setup) [net, error] -> Result[Account] {
  let nothing: Account = Account([], 0, false)
  greet(conn, setup)
  var seen = nothing
  match setup.scenario {
    "lowered" | "raised" | "reset held back" => {
      # The socket is full and the rest waits, so nothing has been read yet.
      let _ = gate.accept(timeout: 10s)?
      conn.send(window(0)?)
      seen = read_until(conn, "ping", seen)?
      return Err(Missed.Drained()) when seen.ended
      if setup.scenario == "raised" {
        let short = seen.body
        conn.send(frame(8, 0, 1, bytes.pack_be(1073741824, 4)?)?)
        seen = read_until(conn, "end", seen)?
        assert seen.body > short
      } else if setup.scenario == "reset held back" {
        conn.send(reset(1, 8)?)
        seen = read_until(conn, "ping", seen)?
      }
    }
    "reset during" | "stop during" => {
      let _ = gate.accept(timeout: 10s)?
      conn.send(reset(1, if setup.scenario == "stop during" { 0 } else { 8 })?)
      seen = read_until(conn, "ping", seen)?
    }
    "pings during" | "settings during" => {
      # The other side reads both questions while it can't write an answer.
      let signal = gate.accept(timeout: 10s)?
      let question = if setup.scenario == "pings during" { frame(6, 0, 0, b"question")? } else { window(1073741823)? }
      conn.send(bytes.concat([question, question, reset(1, 8)?]))
      assert signal.recv(1, timeout: 10s)? == b"."
      seen = read_until(conn, "ping", seen)?
    }
    "abandoned during" | "cut during" => {
      let _ = gate.accept(timeout: 10s)?
    }
    "no trailers" | "cut after" => while seen.body < 1000 { seen = read_until(conn, "ping", seen)? }
    "whole" => seen = read_until(conn, "end", seen)?
    "reset before" => {
      conn.send(reset(1, 8)?)
      seen = read_until(conn, "ping", seen)?
    }
    "reset after" | "stop after" => {
      seen = read_until(conn, "end", seen)?
      conn.send(reset(1, if setup.scenario == "stop after" { 0 } else { 8 })?)
      seen = read_until(conn, "ping", seen)?
    }
    "goaway" => {
      if setup.part == "server" {
        # It handled no stream of the server, and still wants its answer.
        conn.send(frame(7, 0, 0, b"\0\0\0\0\0\0\0\0")?)
      } else {
        # Stream 3 came after the last one this server handles.
        let _ = gate.accept(timeout: 10s)?
        conn.send(bytes.concat([frame(7, 0, 0, b"\0\0\0\x01\0\0\0\0")?, frame(1, 5, 1, b"\x88")?]))
      }

      # Nothing is left to do after that, so the other side leaves.
      seen = read_until(conn, "close", seen)?
    }
    "finish" => {
      let _ = gate.accept(timeout: 10s)?
      # The request crosses the server's goodbye.
      if setup.part == "server" { conn.send(frame(1, 5, 3, b"\x83\x84\x86A\x01h")?) }

      seen = read_until(conn, "close", seen)?
    }
    else => fail setup.scenario
  }

  # What is still on its way is read, so the socket closes without a reset.
  if setup.scenario not in ["finish", "goaway", "lowered"] { seen = read_until(conn, "ping", seen)? }

  if setup.clean { let _ = conn.shutdown(.Write) }
  conn.close()
  Ok(seen)
}

pure name(outcome: Result[net.Http2Event, NetError]) -> Str {
  match outcome {
    Ok(.Request({id, ..})) => f"request {id}"
    Ok(.Response({id, ..})) => f"response {id}"
    Ok(.Data({id, ..})) => f"data {id}"
    Ok(.Trailers({id, ..})) => f"trailers {id}"
    Ok(.Reset({id, code})) => f"reset {id} code {code}"
    Ok(.Writable({id})) => f"writable {id}"
    Ok(.Closed({code})) => f"closed {code}"
    Err(.Io {..}) => "lost"
    else => "another failure"
  }
}

proc ours(conn: Http2Connection, gate: Int, setup: Setup) [net, error] -> Result[Account] {
  var events = []
  if setup.part == "server" {
    events += [name(conn.next_event(timeout: 10s))]
  } else {
    assert conn.request("POST", "/", "h", timeout: 10s)? == 1
    if setup.scenario == "goaway" {
      assert conn.request("POST", "/", "h", end: true, timeout: 10s)? == 3
    } else {
      events += [name(conn.next_event(timeout: 10s))]
    }
  }

  var body = 0
  var ended = false
  if setup.scenario == "reset before" {
    events += [name(conn.next_event(timeout: 10s))]
    if setup.part == "server" { assert conn.respond(1, 200) is Err(.Io {..}) }
    assert conn.send(1, b"late", timeout: 10s) is Err(.Io {..})
  } else {
    if setup.part == "server" { conn.respond(1, 200) }
    if setup.scenario in ["lowered", "raised", "reset held back", "reset during", "stop during", "pings during", "settings during", "abandoned during", "cut during"] {
      let block = b"x".repeat(262144)?
      # One stall can be a slow machine. Several in a row mean that the socket is full.
      var stalls = 0
      while stalls < 4 {
        if let Ok(count) = conn.send_some(1, block, timeout: 100ms) {
          body += count
          stalls = 0
        } else {
          stalls += 1
        }
      }
    } else {
      conn.send(1, b"x".repeat(1000)?, timeout: 10s)
      body = 1000
    }

    if setup.scenario not in ["no trailers", "cut during", "cut after"] {
      conn.send_trailers(1, [{name: "status", value: "0"}])
      ended = true
    }
  }

  if setup.scenario in ["abandoned during", "cut during", "cut after"] { conn.reset(1, code: 0) }
  if setup.scenario == "finish" { conn.finish() }
  let opened = net.connect("127.0.0.1", gate, timeout: 10s)?
  while true {
    let event = name(conn.next_event(timeout: 10s))
    events += [event]
    if event == "request 3" { conn.respond(3, 204, end: true) }
    if setup.scenario in ["pings during", "settings during"] and event == "reset 1 code 8" { opened.send(b".") }
    break when event.starts_with("closed") or event in ["lost", "another failure"]
  }

  opened.close()
  Ok({events, body, ended})
}

proc play(setup: Setup, files: Files) [net, error] -> Result[List[Account]] {
  let listener = net.listen("127.0.0.1", 0)?
  let gate = net.listen("127.0.0.1", 0)?
  let port = gate.port
  ["server", "client"] |> par-map(jobs: 2) { |part|
    let conn = if part == "server" {
      listener.accept(timeout: 10s)?
    } else {
      net.connect("127.0.0.1", listener.port, timeout: 10s)?
    }
    if setup.tls {
      if part == "server" {
        conn.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s, alpn: ["h2"])
      } else {
        conn.tls_connect("localhost", ca_certificate: files.ca, timeout: 10s, alpn: ["h2"])
      }
    }

    if part != setup.part {
      peer(conn, gate, setup)?
    } else {
      let session = if part == "server" { conn.http2_server()? } else { conn.http2_client()? }
      ours(session, port, setup)?
    }
  } |> collect()
}

# Runs one scenario in every setup. `expected` holds this side's events after
# the first of stream 1.
proc check(scenario: Str, files: Files, expected: List[Str], client: List[Str]? = null) [net, error] {
  for part in ["server", "client"] {
    for wire in ["clear", "tls", "tls cut off"] {
      let setup = Setup(scenario:, part:, tls: wire != "clear", clean: wire != "tls cut off")
      var played = play(setup, files)
      # A kernel can grow a full socket. One that always takes everything is a window that nobody obeys.
      for _ in range(4) {
        break unless played is Err(Missed.Drained)
        played = play(setup, files)
      }

      let accounts = played?
      let mine = accounts[if part == "server" { 0 } else { 1 }]
      let received = accounts[if part == "server" { 1 } else { 0 }]
      let wanted = if part == "client" { client ?? ["response 1", @expected] } else { ["request 1", @expected] }
      let label = f"{scenario}, {part}, {wire}: {mine.events.join(", ")}, queued {mine.body} {mine.ended}, received {received.body} {received.ended}"
      assert mine.events == wanted, label
      # The promise of code 0: all of it, or a reset that says otherwise.
      let whole = received.body == mine.body and received.ended == mine.ended
      let told = mine.events |> any { |event| event.starts_with("reset 1") }
      assert whole or told or mine.events[-1] == "lost", label
      assert ! whole or mine.events[-1] == "closed 0" or ! mine.ended, label
    }
  }

  Ok()
}

test test_http2_peer_lowers_the_window_and_leaves { |ctx|
  check("lowered", fixtures(ctx.file), ["lost"])
}

test test_http2_peer_lowers_the_window_and_raises_it { |ctx|
  check("raised", fixtures(ctx.file), ["closed 0"])
}

test test_http2_peer_leaves_before_the_trailers { |ctx|
  check("no trailers", fixtures(ctx.file), ["lost"])
}

test test_http2_peer_leaves_after_the_trailers { |ctx|
  check("whole", fixtures(ctx.file), ["closed 0"])
}

test test_http2_peer_resets_around_an_answer { |ctx|
  let files = fixtures(ctx.file)
  check("reset before", files, ["reset 1 code 8", "closed 0"])
  check("reset during", files, ["reset 1 code 8", "closed 0"])
  check("reset held back", files, ["reset 1 code 8", "closed 0"])
  check("reset after", files, ["closed 0"])
}

test test_http2_peer_pings_while_it_reads_nothing { |ctx|
  check("pings during", fixtures(ctx.file), ["reset 1 code 8", "closed 0"])
}

test test_http2_peer_changes_settings_while_it_reads_nothing { |ctx|
  check("settings during", fixtures(ctx.file), ["reset 1 code 8", "closed 0"])
}

test test_http2_peer_stops_an_upload_with_code_zero { |ctx|
  let files = fixtures(ctx.file)
  check("stop during", files, ["reset 1 code 0", "closed 0"])
  check("stop after", files, ["closed 0"])
}

# The reset drops what the full socket holds back, and nothing else tells so.
test test_http2_stream_reset_with_code_zero_still_counts { |ctx|
  let files = fixtures(ctx.file)
  check("abandoned during", files, ["lost"])
  check("cut during", files, ["lost"])
  check("cut after", files, ["closed 0"])
}

test test_http2_peer_says_goodbye_with_streams_on_both_sides_of_its_last { |ctx|
  check("goaway", fixtures(ctx.file), ["closed 0"], client: ["response 1", "reset 3 code 7", "closed 0"])
}

test test_http2_finish_crosses_a_new_request { |ctx|
  check("finish", fixtures(ctx.file), ["request 3", "closed 0"], client: ["response 1", "closed 0"])
}

# `net.request_many` uses the same engine when a server chooses HTTP/2.
test test_http2_server_pings_during_an_upload_it_does_not_read { |ctx|
  let files = fixtures(ctx.file)
  let listener = net.listen("127.0.0.1", 0)?
  let port = listener.port
  let size = 33554432
  let sides = ["server", "client"] |> par-map(jobs: 2) { |side|
    if side == "client" {
      let body = b"x".repeat(size)?
      let replies = net.request_many({
        requests: [{method: "POST", url: f"https://localhost:{port}/", body: body, timeout: 20s}],
        concurrency: 1,
        ca_certificate: files.ca,
      })?
      replies[0]?.status
    } else {
      let conn = listener.accept(timeout: 10s)?
      conn.tls_accept(cert_chain: files.cert_chain, key: files.key, timeout: 10s, alpn: ["h2"])
      let _ = read_exactly(conn, 24)?
      conn.send(bytes.concat([window(1073741824)?, frame(8, 0, 0, bytes.pack_be(1073676288, 4)?)?]))
      while let Ok(next) = read_frame(conn) {
        guard next != null else { fail "the client left" }
        break when next.kind == 1
      }

      # The client fills the socket. The kernel can still take a little more
      # each time, so two pings do not always find it full.
      time.sleep(500ms)
      for _ in range(12) {
        conn.send(frame(6, 0, 0, b"question")?)
        time.sleep(30ms)
      }

      # The client answers until it has its reply, so the last ping comes first.
      let seen = read_until(conn, "ping", read_until(conn, "end", Account([], 0, false))?)?
      conn.send(frame(1, 5, 1, b"\x88")?)
      conn.close()
      seen.body
    }
  } |> collect()
  assert sides == [size, 200], f"{sides[0]} bytes, status {sides[1]}"
}
