# Shared launcher for loopback HTTP fixture scripts. Each caller keeps its own response behavior.
export type Server = {base: Str, handle: ProcessHandle}

export proc start(ctx: TestContext, script_source: Str) [fs, process, time, error] -> Result[Server?] {
  let probe = try run.text perl -e "print 1"
  guard probe is Ok(_) else { return Ok(null) }

  let root = test.temp_dir(ctx, name: "curl-server")?
  let script = fp"{root}/server.pl"
  let port_file = fp"{root}/port"
  script.write(script_source)
  let handle = spawn run perl $script $port_file ?
  let started = time.now()
  while !port_file.exists() {
    if time.now() - started > 30000 {
      handle.cancel(signal: "KILL", kill_after: 0ms)
      return Err(error.failure("the HTTP fixture did not start"))
    }
    time.sleep(20ms)
  }
  let port = port_file.read_text()?.trim()
  Ok({base: f"http://127.0.0.1:{port}", handle: handle})
}
