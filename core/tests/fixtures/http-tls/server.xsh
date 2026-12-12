##! The TLS peer for the curl and wget tests. It listens on 127.0.0.1 with the
##! fixture's leaf certificate, writes its port to the given file once it can
##! accept, and answers every GET with "http-tls fixture\n". A client that
##! fails the handshake, stalls or hangs up costs only its own connection.
##! core/tests/support/http_tls.xsh starts it and probes it.

const body = "http-tls fixture\n"
const request_limit = 65536

## Reads the request head, waiting at most two seconds for each part of it.
proc read_head(plain: Int) [process, net, error] -> Result[Bytes, Error] {
  var head = b""
  while head.find(b"\r\n\r\n") == null {
    let ready = unix.poll_fd(plain, ["readable"], timeout_ms: 2000)?
    if ready.is_empty() { return Err(error.failure("request head timed out")) }
    let chunk = unix.read_fd(plain, 4096)?
    if chunk.is_empty() { return Err(error.failure("client closed before the request head ended")) }
    head = bytes.concat([head, chunk])
    if head.len() > request_limit { return Err(error.failure("request head is too long")) }
  }
  Ok(head)
}

## Answers one decrypted request and closes the connection.
proc answer(plain: Int) [process, net, error] -> Result[Unit, Error] {
  defer unix.close_fd(plain)
  let head = read_head(plain)?
  let response = if head.starts_with(b"GET ") {
    f"HTTP/1.0 200 OK\r\nContent-Length: {body.byte_len()}\r\nConnection: close\r\n\r\n{body}"
  } else {
    "HTTP/1.0 501 Not Implemented\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
  }
  var rest = bytes.from_text(response)
  while ! rest.is_empty() {
    let written = unix.write_fd(plain, rest)?
    rest = rest.slice(written)
  }
  Ok()
}

cli main(port_file: Path) {
  let root = process.script_path()?.parent()
  let chain = fp"{root}/leaf.pem".read_bytes()?
  let key = fp"{root}/leaf.key".read_bytes()?
  let c = linux.net_constants()
  let listener = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  linux.bind(listener, {family: "inet", address: "127.0.0.1", port: 0})?
  linux.listen(listener, 16)?
  let port = linux.getsockname(listener)?.port
  port_file.write_atomic(f"{port}")?
  loop {
    # Waiting in poll rather than accept lets SIGTERM stop the server.
    let _ = unix.poll_fd(listener, ["readable"], timeout_ms: -1)?
    let accepted = linux.accept(listener)?
    match net.tls_accept(accepted.fd, chain, key, timeout: 2s) {
      Ok(plain) => { if let Err(_) = answer(plain) {} }
      Err(_) => {}
    }
  }
}
