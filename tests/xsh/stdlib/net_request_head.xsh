type Header = {name: Str, value: Str}

const request = b"POST /mcp?session=1 HTTP/1.1\r\nHost: localhost:80\r\nX-Trace: a\r\nAccept:\t application/json \r\nx-trace: b\r\nX-Empty:\r\n\r\n"

test test_request_head_keeps_every_header_in_order {
  let body = b"\x00\xff\r\n\r\nrest"
  guard let head = net.parse_request_head(bytes.concat([request, body]))? else { fail "the head is complete" }
  assert head.method == "POST"
  assert head.target == "/mcp?session=1"
  assert head.version == "HTTP/1.1"
  let headers: List[Header] = [
    {name: "Host", value: "localhost:80"},
    {name: "X-Trace", value: "a"},
    {name: "Accept", value: "application/json"},
    {name: "x-trace", value: "b"},
    {name: "X-Empty", value: ""},
  ]
  assert head.headers == headers
  assert head.consumed == request.len()
  assert bytes.concat([request, body])[head.consumed..] == body
}

test test_request_head_is_null_until_its_last_byte {
  for length in range(request.len()) {
    assert net.parse_request_head(request[..length])? == null
  }
  assert net.parse_request_head(request)? != null
}

test test_request_head_takes_one_of_two_pipelined_requests {
  let first = b"GET /1 HTTP/1.0\r\n\r\n"
  guard let head = net.parse_request_head(bytes.concat([first, request]))? else { fail "the head is complete" }
  assert head.target == "/1"
  assert head.version == "HTTP/1.0"
  assert head.headers.is_empty()
  assert head.consumed == first.len()
}

test test_request_head_refuses_malformed_bytes {
  for head in [
    b"GET\r\n\r\n",
    b"GET  HTTP/1.1\r\n\r\n",
    b"G@T / HTTP/1.1\r\n\r\n",
    b"GET / HTTP/2.0\r\n\r\n",
    b"GET /\xc3\xa9 HTTP/1.1\r\n\r\n",
    b"GET /\x01 HTTP/1.1\r\n\r\n",
    b"GET / HTTP/1.1\r\n: value\r\n\r\n",
    b"GET / HTTP/1.1\r\nHost\r\n\r\n",
    b"GET / HTTP/1.1\r\nHost : a\r\n\r\n",
    b"GET / HTTP/1.1\r\n Host: a\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Fold: a\r\n b\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Fold: a\r\n\tb\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Control: a\x00b\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Return: a\rb\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Latin: \xe9\r\n\r\n",
    b"GET / HTTP/1.1\r\nX-Utf8: \xc3\xa9\r\n\r\n",
    b"GET / HTTP/1.1\r\nX\xc3\xa9: a\r\n\r\n",
  ] {
    assert net.parse_request_head(head) is Err(.MalformedHead {..}), f"accepted {head.hex()}"
  }
  assert net.parse_request_head(b"\x16\x03\x01") is Err(.MalformedHead {..})
}

test test_request_head_is_bounded {
  let start = b"GET / HTTP/1.1\r\nX-Fill: "
  let end = b"\r\n\r\n"
  let room = 65536 - start.len() - end.len()
  let largest = bytes.concat([start, b"x".repeat(room)?, end])
  guard let head = net.parse_request_head(bytes.concat([largest, b"body"]))? else { fail "the head is complete" }
  assert head.consumed == 65536
  assert net.parse_request_head(largest[..65535])? == null
  assert net.parse_request_head(bytes.concat([start, b"x".repeat(room + 1)?, end])) is Err(.HeadTooLarge {..})
  assert net.parse_request_head(bytes.concat([start, b"x".repeat(room)?, b"\r\nxy"])) is Err(.HeadTooLarge {..})

  let line = b"GET / HTTP/1.1\r\n"
  guard let full = net.parse_request_head(bytes.concat([line, b"A: b\r\n".repeat(128)?, b"\r\n"]))? else {
    fail "the head is complete"
  }
  assert full.headers.len() == 128
  assert net.parse_request_head(bytes.concat([line, b"A: b\r\n".repeat(129)?, b"\r\n"])) is Err(.HeadTooLarge {..})
}
