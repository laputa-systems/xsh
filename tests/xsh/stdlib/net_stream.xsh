use core.tests.support.http_fixture

const head = b"HTTP/1.1 200 OK\r\nX-Trace: a\r\nX-Trace: b\r\n"

proc accept_request(listener: TcpListener) [net, time, error] -> Result[TcpConnection] {
  let connection = listener.accept(timeout: 5s)?
  let _ = http_fixture.read_head(connection)?
  Ok(connection)
}

proc open(listener: TcpListener) [net, fs, env, error] -> Result[HttpStream] {
  net.open({method: "GET", url: f"http://127.0.0.1:{listener.port}/", timeout: 10s})
}

proc read_to_end(response: HttpStream) [net, error] -> Result[Bytes] {
  var body = b""
  while true {
    let part = response.read(4096, timeout: 5s)?
    if part == null { return Ok(body) }
    body = bytes.concat([body, part ?? b""])
  }
  fail "unreachable"
}

# Serves one response in one worker while another uses it.
proc exchange(listener: TcpListener, reply: Bytes) [net, fs, env, time, error] -> Result[Bytes] {
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      let connection = accept_request(listener)?
      connection.send(reply)
      b""
    } else {
      read_to_end(open(listener)?)?
    }
  } |> collect()
  Ok(outcomes[1])
}

# The server sends the rest only after a second connection arrives, which the
# client makes only once it holds the first bytes.
test test_first_bytes_arrive_while_the_server_holds_the_body_open {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      let connection = accept_request(listener)?
      connection.send(bytes.concat([head, b"Transfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n"]))
      let _ = listener.accept(timeout: 5s)?
      connection.send(b"4\r\nlast\r\n0\r\n\r\n")
      true
    } else {
      let response = open(listener)?
      assert response.status == 200
      assert response.reason == "OK"
      assert (response.headers |> where { |header| header.name == "X-Trace" } |> map { |header| header.value } |> collect()) == ["a", "b"]
      assert response.read(4096, timeout: 5s)? == b"first"
      assert response.read(4096, timeout: 20ms) is Err(.Timeout {..})
      let _ = net.connect("127.0.0.1", listener.port)?
      assert response.read(2, timeout: 5s)? == b"la"
      assert response.read(4096, timeout: 5s)? == b"st"
      assert response.read(4096, timeout: 5s)? == null
      assert response.read(4096, timeout: 5s)? == null
      true
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_stream_closed_early_disconnects_the_server {
  for explicit in [true, false] {
    let listener = net.listen("127.0.0.1", 0)?
    let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
      if role == "serve" {
        let connection = accept_request(listener)?
        connection.send(bytes.concat([head, b"Transfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n"]))
        let ended = connection.recv(1, timeout: 5s)
        assert ended is Err(.Io {..}) or ended == Ok(b"")
        # An abandoned connection is not reused for the next request.
        let next = accept_request(listener)?
        http_fixture.reply_ok(next, b"again")
        true
      } else {
        with response = open(listener)? {
          assert response.read(5, timeout: 5s)? == b"first"
          if explicit {
            response.close()
            assert response.read(1) is Err(.Io {..})
            assert response.close() is Err(.Io {..})
            assert response.status == 200
          }
        }
        net.request({method: "GET", url: f"http://127.0.0.1:{listener.port}/", timeout: 10s})?.body == b"again"
      }
    } |> collect()
    assert outcomes == [true, true]
  }
}

test test_stream_bodies_are_framed_by_length_chunks_or_close {
  let listener = net.listen("127.0.0.1", 0)?
  assert exchange(listener, bytes.concat([head, b"Content-Length: 7\r\n\r\na\x00\xffb\r\nc"]))? == b"a\x00\xffb\r\nc"
  assert exchange(listener, bytes.concat([head, b"Content-Length: 0\r\n\r\n"]))? == b""
  assert exchange(listener, bytes.concat([head, b"Transfer-Encoding: chunked\r\n\r\n1\r\na\r\nA\r\n0123456789\r\n0\r\n\r\n"]))? == b"a0123456789"
  assert exchange(listener, bytes.concat([head, b"Connection: close\r\n\r\nuntil close"]))? == b"until close"
}

test test_stream_cut_short_is_an_error_after_its_bytes {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      accept_request(listener)?.send(bytes.concat([head, b"Content-Length: 9\r\n\r\nshort"]))
      true
    } else {
      let response = open(listener)?
      assert response.read(64, timeout: 5s)? == b"short"
      assert response.read(64, timeout: 5s) is Err(.Io {..})
      true
    }
  } |> collect()
  assert outcomes == [true, true]
}

test test_stream_backpressure_keeps_every_byte_of_a_large_body {
  let listener = net.listen("127.0.0.1", 0)?
  let size = 3 * 1024 * 1024
  let body = bytes.from_text("0123456789abcdef").repeat(size / 16)?
  let received = exchange(listener, bytes.concat([head, bytes.from_text(f"Content-Length: {size}\r\n\r\n"), body]))?
  assert received.len() == size
  assert hash.sha256(received) == hash.sha256(body)
}

test test_open_honors_request_options {
  let listener = net.listen("127.0.0.1", 0)?
  let url = f"http://127.0.0.1:{listener.port}/"
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      accept_request(listener)?.send(b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
      accept_request(listener)?.send(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbody")
      accept_request(listener)?.send(b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\nConnection: close\r\n\r\ngone")
      accept_request(listener)?.send(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbody")
      let silent = accept_request(listener)?
      let _ = silent.recv(1, timeout: 5s)
      let stalled = accept_request(listener)?
      stalled.send(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nbo")
      let _ = stalled.recv(1, timeout: 5s)
      true
    } else {
      let redirected = net.open({method: "GET", url: url, timeout: 10s})?
      assert redirected.url == url
      assert redirected.effective_url == f"{url}next"
      assert redirected.redirect_count == 1
      assert read_to_end(redirected)? == b"body"
      assert net.open({method: "GET", url: url, fail_status: true, timeout: 10s}) is Err(.Status {..})
      let limited = net.open({method: "GET", url: url, max_body_bytes: 3, timeout: 10s})?
      assert limited.read(64, timeout: 5s)? == b"bod"
      assert limited.read(64, timeout: 5s) is Err(.Other {..})
      assert net.open({method: "GET", url: url, headers_timeout: 50ms}) is Err(.Timeout {..})
      let stalled = net.open({method: "GET", url: url, body_idle_timeout: 50ms})?
      assert stalled.read(64, timeout: 5s)? == b"bo"
      assert stalled.read(64, timeout: 5s) is Err(.Timeout {..})
      assert stalled.read(64, timeout: 5s) is Err(.Timeout {..})
      true
    }
  } |> collect()
  assert outcomes == [true, true]
  listener.close()
  assert net.open({method: "GET", url: url}) is Err(.Connect {..})
}

test test_within_ends_a_blocked_open_and_read {
  let listener = net.listen("127.0.0.1", 0)?
  let opened = within 50ms {
    let _ = net.open({method: "GET", url: f"http://127.0.0.1:{listener.port}/"})?
  }
  assert opened is Err(_)
  let abandoned = listener.accept(timeout: 5s)?
  let _ = http_fixture.read_head(abandoned)?
  assert !(abandoned.recv(1, timeout: 5s) is Err(.Timeout {..}))
}

test test_open_responses_are_bounded_and_leave_room_for_requests {
  let listener = net.listen("127.0.0.1", 0)?
  let outcomes = ["serve", "read"] |> par-map(jobs: 2) { |role|
    if role == "serve" {
      let held = range(16) |> map { |_|
        let connection = accept_request(listener)?
        connection.send(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\n")
        connection
      } |> collect()
      http_fixture.reply_ok(accept_request(listener)?, b"request")
      http_fixture.reply_ok(accept_request(listener)?, b"reopened")
      held.len()
    } else {
      let held = range(16) |> map { |_| open(listener)? } |> collect()
      let url = f"http://127.0.0.1:{listener.port}/"
      assert net.open({method: "GET", url: url, timeout: 10s}) is Err(.Other {..})
      assert net.request({method: "GET", url: url, timeout: 10s})?.body == b"request"
      held[0].close()
      assert read_to_end(open(listener)?)? == b"reopened"
      held.len()
    }
  } |> collect()
  assert outcomes == [16, 16]
}

test test_open_requires_the_net_effect { |ctx|
  test.expect(
    ctx,
    "proc probe(response: HttpStream) [error] { let _ = response.read(1)? }",
    status: 2,
    stderr: ["`net`"],
  )?
}
