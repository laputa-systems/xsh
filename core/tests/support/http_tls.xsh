##! A local TLS HTTP peer for curl and wget tests.

## A ready TLS peer and the process its caller must stop.
export type TlsFixture = {url: Str, ca: Path, handle: ProcessHandle}

## What an unverified request must report where an administrator installed a
## Laputa trust policy: the network layer refuses to turn verification off.
export const UNVERIFIED_REFUSED = "TLS verification cannot be disabled while a Laputa trust policy is installed"

## Whether this system has a Laputa trust policy.
export proc trust_policy_installed() [fs, error] -> Result[Bool, Error] {
  p"/etc/laputa/trust-policy".exists()
}

## Starts a peer and verifies its certificate and response before returning it.
## A peer that exits before it is ready fails at once with its status and stderr.
## The readiness probe trusts only the fixture's CA.
export proc start(ctx: TestContext) [fs, process, net, time, error] -> Result[TlsFixture, Error] {
  let root = test.temp_dir(ctx, name: "http-tls")?
  let fixture = fp"{ctx.core_dir}/tests/fixtures/http-tls"
  let script = fp"{fixture}/server.xsh"
  let port_file = fp"{root}/port"
  let errors = fp"{root}/server.stderr"
  let args = [ctx.xsh_bin, script, port_file, fixture]
  let handle = spawn process.command_argv(ctx.xsh_bin, args, root, stderr: errors)?
  let ca = fp"{fixture}/ca.pem"
  var ready = false
  defer { if ! ready { handle.cancel(signal: "KILL", kill_after: 0ms) } }
  let started = time.monotonic()?
  while time.monotonic()? - started < 30000000000 {
    if let stopped = process.wait_timeout([handle], 0ms)? {
      let status = stopped.status.shell_code()?
      return Err(
        error.failure(f"HTTP TLS fixture server exited with status {status} before it was ready: {errors.read_text()?.trim()}"),
      )
    }

    if port_file.exists() {
      let url = f"https://127.0.0.1:{port_file.read_text()?.trim()}/"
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
