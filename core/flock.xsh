#!/bin/xsh
use lib.gnu
use lib.system_control as control

const USAGE = """Usage: flock [OPTION]... FILE COMMAND [ARGUMENT]...
       flock [OPTION]... FILE -c COMMAND
       flock [OPTION]... NUMBER
Hold a lock while COMMAND runs, or take the lock of a descriptor that the
shell has open, as in `exec 9>FILE; flock 9`.

  -s, --shared                   a lock that others can share
  -x, -e, --exclusive            a lock for one alone (the default)
  -n, --nonblock                 fail at once where another holds the lock
  -w, --timeout SECONDS          fail after this long, 0.5 for half a second
  -E, --conflict-exit-code CODE  the status of such a failure (1)
  -u, --unlock                   release the lock of NUMBER
  -o, --close                    keep the lock from COMMAND, so that what it
                                 leaves running doesn't hold it
  -F, --no-fork                  become COMMAND instead of waiting for it
  -c, --command COMMAND          run COMMAND with the shell
      --verbose                  say how long the wait was
  -h, --help                     print this help
  -V, --version                  print the version
"""

# How long to sleep between two tries: little at first, for a lock that is
# held for a moment only. Both are milliseconds.
const FIRST_PAUSE = 5
const LONGEST_PAUSE = 100

type Options = {
  shared: Bool,
  exclusive: Bool,
  nonblock: Bool,
  timeout: Str?,
  conflict: Str,
  unlock: Bool,
  close: Bool,
  no_fork: Bool,
  shell: Str?,
  verbose: Bool,
  help: Bool,
  version: Bool,
  operands: List[Str],
}

# Tries until the lock is there, or until `limit` milliseconds have passed:
# null waits on.
proc taken(fd: Int, shared: Bool, limit: Int?) [process, time, error] -> Result[Bool, Error] {
  let began = time.monotonic()?
  var pause = FIRST_PAUSE
  loop {
    return Ok(true) when unix.try_lock_fd(fd, shared:)
    let left = if let most = limit { most - (time.monotonic()? - began) / 1000000 } else { LONGEST_PAUSE }
    return Ok(false) when left <= 0
    time.sleep(time.millis(if left < pause { left } else { pause }))
    pause = if pause * 2 > LONGEST_PAUSE { LONGEST_PAUSE } else { pause * 2 }
  }
}

proc main(...argv: List[Str]) [fs, process, env, time, io, error] {
  let opts: Options = cli.applet(
    argv,
    {
      gnu: {status: 64, permute: false, unsupported: {"--fcntl": "open-file-description locking is not available"}},
      shared: {form: "-s --shared", default: false},
      exclusive: {form: "-x -e --exclusive", default: false},
      nonblock: {form: "-n --nb --nonblock", default: false},
      timeout: {form: "-w --timeout --wait SECONDS"},
      conflict: {form: "-E --conflict-exit-code CODE", default: "1"},
      unlock: {form: "-u --unlock", default: false},
      close: {form: "-o --close", default: false},
      no_fork: {form: "-F --no-fork", default: false},
      shell: {form: "-c --command COMMAND"},
      verbose: {form: "--verbose", default: false},
      help: {form: "-h --help", default: false, stop: true},
      version: {form: "-V --version", default: false, stop: true},
      operands: {form: "...ARG"},
    },
  )?
  if opts.help {
    gnu.help(USAGE)
    return
  }
  if opts.version {
    gnu.version("flock")
    return
  }
  if opts.shared and opts.exclusive { gnu.usage_error("--shared and --exclusive are mutually exclusive", 64) }
  let conflict = opts.conflict.parse_int() ?? -1
  if conflict < 0 or conflict > 255 { gnu.usage_error("conflict exit code must be 0 through 255", 64) }
  if opts.operands.is_empty() { gnu.usage_error("missing lock file", 64) }
  let limit = if opts.nonblock {
    0
  } else if let text = opts.timeout {
    let seconds = text.parse_float() ?? -1.0
    if seconds < 0.0 or seconds > 1000000000.0 { gnu.usage_error(f"invalid timeout value: {gnu.quote_value(text)}", 64) }
    (seconds * 1000.0).ceil()?
  } else {
    null
  }

  let name = opts.operands[0]
  let descriptor = if opts.operands.len() == 1 and opts.shell == null and rx"^[0-9]+$".matches(name) { name.parse_int() ?? -1 } else { null }
  if let fd = descriptor {
    # The shell that made the descriptor keeps the lock when flock is gone.
    if let Err(failure) = unix.fd_info(fd) {
      gnu.error(f"{fd}: {gnu.strerror(failure)}")
      exit 65
    }
    if opts.unlock {
      unix.unlock_fd(fd)
      return
    }
    wait_or_exit(fd, opts, limit, conflict)
    return
  }

  if opts.close and opts.no_fork { gnu.usage_error("the --no-fork and --close options are incompatible", 64) }
  if opts.shell != null and opts.operands.len() != 1 { gnu.usage_error("--command requires exactly one lock file", 64) }
  if opts.shell == null and opts.operands.len() < 2 {
    gnu.usage_error(if opts.unlock { "--unlock requires a file descriptor" } else { "missing command" }, 64)
  }
  let child_argv = if let line = opts.shell {
    ["/bin/sh", "-c", line]
  } else if opts.operands[1] in ["-c", "--command"] {
    if opts.operands.len() != 3 { gnu.usage_error("--command requires one shell command", 64) }
    ["/bin/sh", "-c", opts.operands[2]]
  } else {
    opts.operands[1..]
  }
  let command = control.command(child_argv) ?? { |failure|
    gnu.error(f"failed to execute {child_argv[0]}: {if failure is NotFound { "No such file or directory" } else { gnu.strerror(failure) }}")
    exit 69
  }
  let fd = opened(name)
  wait_or_exit(fd, opts, limit, conflict)
  unix.dup_fd(fd, fd) when !opts.close
  if opts.verbose { eprint f"flock: executing {child_argv[0]}" }
  io.flush_stdout()
  if opts.no_fork {
    if let Err(failure) = unix.exec(command) {
      gnu.error(f"failed to execute {child_argv[0]}: {gnu.strerror(failure)}")
      exit 69
    }
  }
  exit control.status_code(process.run(command)?)?
}

# A lock file that isn't there is made, and one that can only be read is
# locked all the same, a directory too.
proc opened(name: Str) [fs, process, env, error] -> Int {
  let place = fp"{name}"
  let first = unix.open_fd(place)
  let result = if let Err(failure) = first {
    if gnu.errno(failure) == 2 {
      if let Err(refused) = place.touch() { Err(refused) } else { unix.open_fd(place) }
    } else {
      first
    }
  } else {
    first
  }
  match result {
    Ok(fd) => fd
    Err(failure) => {
      gnu.error(f"cannot open lock file {name}: {gnu.strerror(failure)}")
      exit 66
    }
  }
}

proc wait_or_exit(fd: Int, opts: Options, limit: Int?, conflict: Int) [process, env, time, error] {
  let began = time.monotonic()?
  match taken(fd, opts.shared, limit) {
    Ok(true) => {
      if opts.verbose { eprint f"flock: getting lock took {((time.monotonic()? - began).float() / 1000000000.0).format(6)} seconds" }
    }
    Ok(false) => {
      if opts.verbose { eprint (if opts.nonblock { "flock: failed to get lock" } else { "flock: timeout while waiting to get lock" }) }
      exit conflict
    }
    Err(failure) => {
      gnu.error(gnu.strerror(failure))
      exit 71
    }
  }
}
