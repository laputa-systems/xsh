##! Outer runner for private util-linux contexts. It holds an exclusive flock in
##! the parent namespaces, exports that lock's identity to COMMAND, runs COMMAND
##! in its own process group and returns its status. A signal N that ends COMMAND, or
##! that reaches this runner as TERM, INT or HUP, becomes status 128 + N; the
##! runner then stops COMMAND's process group and removes the lock file, which
##! it creates in TMPDIR (default /t).
##!
##! Usage: xsh identity_keeper.xsh outer -- COMMAND...

const handled: Map[Int] = {TERM: 15, INT: 2, HUP: 1}

proc outer(command: List[Str]) [fs, process, env, error] -> Result[Int, Error] {
  let token = random.bytes(5)?.base32().lower()
  let directory = e"TMPDIR" ?? "/t"
  let target = fp"{directory}/util-linux-outside-{token}"
  assert ! target.exists()?, f"{target} already exists"
  let _lock = fs.lock(target, nonblocking: true)?
  defer target.remove()
  let metadata = fs.stat(target)?
  let vars = {
    XSH_UTIL_LINUX_OUTSIDE_PID: f"{process.current_pid()?}",
    XSH_UTIL_LINUX_OUTSIDE_LOCK_PATH: target.display(),
    XSH_UTIL_LINUX_OUTSIDE_DEV: f"{metadata.dev}",
    XSH_UTIL_LINUX_OUTSIDE_INO: f"{metadata.ino}",
  }
  let child = spawn process.command_argv(command[0], command, env: vars)?
  defer child.cancel(signal: "TERM", kill_after: 2s)
  unix.signal_setup(handled.keys())
  while true {
    if let completed = process.wait_timeout([child], 50ms)? {
      return completed.status.shell_code()
    }
    let received = unix.take_signals()?
    return Ok(128 + (handled.get(received[0]) ?? 0)) when ! received.is_empty()
  }
  Err(error.failure("the command was never observed to finish"))
}

proc main(...argv: List[Str]) [fs, process, env, io, error] {
  if argv.len() < 3 or argv[0] != "outer" or argv[1] != "--" {
    eprint "usage: identity_keeper.xsh outer -- COMMAND..."
    exit 2
  }
  exit outer(argv[2..])?
}
