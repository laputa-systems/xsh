##! A local TLS HTTP peer for curl and wget tests.

## A ready TLS peer and the process its caller must stop.
export type TlsFixture = {url: Str, ca: Path, handle: ProcessHandle}

## Starts a peer and verifies its certificate and response before returning it.
export proc start(ctx: TestContext) [fs, process, time, error] -> Result[TlsFixture, Error] {
  let root = test.temp_dir(ctx, name: "http-tls")?
  let fixture = fp"{ctx.core_dir}/tests/fixtures/http-tls"
  let script = fp"{fixture}/server.py"
  let port_file = fp"{root}/port"
  let handle = spawn run python3.15 $script $port_file ?
  var ready = false
  defer { if ! ready { handle.cancel(signal: "KILL", kill_after: 0ms) } }
  let started = time.now()
  while time.now() - started < 30000 {
    if port_file.exists() {
      let url = f"https://127.0.0.1:{port_file.read_text()?.trim()}/"
      let probe = run.capture --text python3.15 $script probe $url
      if probe.status.ok {
        ready = true
        return Ok({url: url, ca: fp"{fixture}/ca.pem", handle: handle})
      }
    }
    time.sleep(100ms)
  }
  Err(error.failure("HTTP TLS fixture readiness timed out after 30s"))
}
