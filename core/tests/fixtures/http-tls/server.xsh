##! The loopback HTTPS peer for the curl and wget tests.

const BODY = b"http-tls fixture\n"
const MAX_HEADERS = 16384
const IO_TIMEOUT = 2s

proc reply(peer: TcpConnection) [net, error] {
  var request = b""
  while b"\r\n\r\n" not in request and request.len() < MAX_HEADERS {
    let chunk = peer.recv(4096, timeout: IO_TIMEOUT)?
    return when chunk.is_empty()
    request = bytes.concat([request, chunk])
  }
  return unless b"\r\n\r\n" in request and request.len() <= MAX_HEADERS
  return unless request[..4] == b"GET "
  let head = bytes.from_text(f"HTTP/1.0 200 OK\r\nContent-Length: {BODY.len()}\r\nConnection: close\r\n\r\n")
  peer.send(bytes.concat([head, BODY]), timeout: IO_TIMEOUT)
}

proc main(port_file: Path, fixture: Path) [fs, net, error] {
  let chain = fp"{fixture}/leaf.pem"
  let key = fp"{fixture}/leaf.key"
  with listener = net.listen("127.0.0.1", 0)? {
    port_file.write_atomic(f"{listener.port}\n")
    while true {
      with peer = listener.accept()? {
        match peer.tls_accept(cert_chain: chain, key:, timeout: IO_TIMEOUT) {
          Ok(_) => { let _ = reply(peer) }
          Err(.Credentials {message}) => { fail message }
          # The tests intentionally include peers that don't trust this CA.
          Err(_) => {}
        }
      }
    }
  }
}
