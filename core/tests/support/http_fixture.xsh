##! Bounded HTTP/1.1 helpers for owned loopback test connections.

## The complete header section and any already-read body prefix.
export type RequestHead = {bytes: Bytes, buffered_body: Bytes}

## Reads one well-formed request head, retaining any bytes already read after it.
## The limit counts the blank line that ends the head. The caller owns the connection.
export proc read_head(connection: TcpConnection, limit = 16384) [net, time, error] -> Result[RequestHead, Error] {
  fail "HTTP fixture head limit must be positive" when limit <= 0
  within 10s {
    var head = b""
    while true {
      if let request = net.parse_request_head(head)? {
        return Ok({bytes: head[..request.consumed], buffered_body: head[request.consumed..]})
      }

      let remaining = limit - head.len()
      fail "HTTP fixture request head exceeds its byte limit" when remaining == 0
      let chunk = connection.recv(if remaining < 4096 { remaining } else { 4096 })?
      fail "HTTP fixture request ended before the head terminator" when chunk.is_empty()
      head = bytes.concat([head, chunk])
    }
  }
}

## Sends a fixed 200 response with byte-exact Content-Length and close framing.
export proc reply_ok(connection: TcpConnection, body: Bytes) [net, error] {
  let head = bytes.from_text(f"HTTP/1.1 200 OK\r\nContent-Length: {body.len()}\r\nConnection: close\r\n\r\n")
  connection.send(bytes.concat([head, body]), timeout: 10s)
}
