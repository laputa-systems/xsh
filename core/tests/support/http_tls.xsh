##! A local TLS HTTP peer for curl and wget tests.

## A ready TLS peer and the process its caller must stop.
export type TlsFixture = {url: Str, ca: Path, handle: ProcessHandle}

## Starts a peer and verifies its certificate and response before returning it.
## A peer that exits before it is ready fails at once with its status and stderr.
## The server stays in Python because XSH cannot accept TLS connections yet
## (XSH-407); the readiness probe is XSH and trusts only the fixture's CA.
export proc start(ctx: TestContext) [fs, process, net, time, error] -> Result[TlsFixture, Error] {
  let root = test.temp_dir(ctx, name: "http-tls")?
  let fixture = fp"{ctx.core_dir}/tests/fixtures/http-tls"
  let script = fp"{fixture}/server.py"
  let port_file = fp"{root}/port"
  let errors = fp"{root}/server.stderr"
  let exited = fp"{root}/server.exit"
  let server = "python3.15 \"$1\" \"$2\" 2>\"$3\"; echo $? >\"$4.partial\"; mv \"$4.partial\" \"$4\""
  let handle = spawn run /bin/sh -c $server http-tls $script $port_file $errors $exited ?
  var ready = false
  defer { if ! ready { handle.cancel(signal: "KILL", kill_after: 0ms) } }
  let started = time.now()
  while time.now() - started < 30000 {
    if exited.exists() {
      let status = exited.read_text()?.trim()
      return Err(
        error.failure(f"HTTP TLS fixture server exited with status {status} before it was ready: {errors.read_text()?.trim()}"),
      )
    }

    if port_file.exists() {
      let url = f"https://127.0.0.1:{port_file.read_text()?.trim()}/"
      let ca = fp"{fixture}/ca.pem"
      let probe = net.request({method: "GET", url: url, ca_certificate: ca, timeout: 1s})
      if let Ok(response) = probe {
        if response.status == 200 and response.body == b"http-tls fixture\n" {
          ready = true
          return Ok({url: url, ca: ca, handle: handle})
        }
      }
    }

    time.sleep(100ms)
  }

  Err(error.failure(f"HTTP TLS fixture readiness timed out after 30s; server stderr: {errors.read_text()?.trim()}"))
}
