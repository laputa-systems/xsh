##! Shared checks of the performance tools: validation helpers, Git queries and
##! the owned Docker container runner.
##!
##! This is the port of `dev/performance/check.py`. `ensure` (Python's
##! `require`, a name that a qualified call cannot use), `fields` and
##! `read_json` fail with `CheckError`; `read_json` decodes as
##! `results.decode_json` does and reports a repeated object key as Python's
##! `unique_object` did. Git runs without the caller's `GIT_*` variables,
##! optional locks, replace refs or user excludes, as `dev/gate_source.xsh`
##! runs it. `checked_docker` runs one `docker run` with a cidfile and owner
##! labels in a fresh `adapter-*` directory under the scratch directory, stops
##! the client's process group, removes the labelled containers and verifies
##! that they are gone; the directory, with the cidfile, stays when that
##! cannot be verified.
##!
##! Python's `baseline_owner` loaded a Python module from a checkout and has
##! no XSH counterpart. The runner takes the Docker client as a parameter and
##! an optional container cleaner, so tests can run it without a daemon.
use performance.results

## A failed check. The message names what was wrong.
export error CheckError = Failed

## A Git query that failed or timed out.
export error GitError = Failed

## The run of one owned container: the client's status (negative for a
## signal, as Python's `returncode`), and its standard output and error.
export type DockerRun = {status: Int, stdout: Bytes, stderr: Bytes}

## One command that the cleanup ran. `exit_code` is null when the command did
## not start or did not finish in time; `absent` and `invalid_inspect` are set
## for `docker inspect`.
export type CleanupCommand = {
  command: List[Str],
  exit_code: Int?,
  stdout: Str,
  stderr: Str,
  absent: Bool?,
  invalid_inspect: Bool?,
}

## A signal sent to the client's process group.
export type GroupSignal = {signal: Str, process_group: Int}

## Whether the client's process group is gone.
export type ProcessCleanup = {resolved: Bool, commands: List[GroupSignal]}

## Whether the owned containers are gone, which ones the cleanup found and
## removed, and the commands it ran.
export type ContainerCleanup = {
  resolved: Bool,
  container_ids: List[Str],
  cleaned_container_ids: List[Str],
  commands: List[CleanupCommand],
  cidfile: Str,
}

## The cleanup of one run. `process` is null when the client never started.
export type Cleanup = {resolved: Bool, process: ProcessCleanup?, containers: ContainerCleanup}

## What is known about a run whose cleanup failed or could not be verified.
## `cleanup_error` and `resolution_error` are the messages of the failures of
## the cleanup and of the `on_cleanup_verified` step.
export type CleanupFailure = {
  message: Str,
  child_status: Int?,
  stdout: Bytes?,
  stderr: Bytes?,
  cleanup: Cleanup?,
  cleanup_error: Str?,
  resolution_error: Str?,
}

## The owned container cleanup failed or could not be verified, and nothing
## failed before it.
export error DockerCleanupError = Failed(message: Str, failure: CleanupFailure)

## The container run itself failed: the client timed out or could not be
## started. `notes` hold what the cleanup added, as Python's exception notes;
## `cleanup_failure` is set when the cleanup also failed.
export error DockerRunError = Timeout(message: Str, seconds: Int, notes: List[Str], cleanup_failure: CleanupFailure?) | Failed(message: Str, notes: List[Str], cleanup_failure: CleanupFailure?)

## Removes the containers that a run labelled with `owner` and `stage`, and
## the one its cidfile names, with `docker` as the client.
export type ContainerCleaner = proc(docker: Str, cidfile: Path, owner: Str, stage: Str) [fs, process, env, time, error] -> Result[ContainerCleanup, Error]

## Runs once the cleanup of a run is verified, for example to resolve a lease's
## cleanup quarantine.
export type CleanupVerified = proc() [fs, process, env, time, error] -> Result[Unit, Error]

## How long a cleanup command may run, in seconds.
export const CLEANUP_TIMEOUT_SECONDS = 5

## How long `docker stop` waits before it kills a container, in seconds.
export const CLEANUP_STOP_GRACE_SECONDS = 3

## The label that names the owner of a container.
export const OWNER_LABEL = "org.xsh.final-performance.owner"

## The label that names the stage of a container.
export const STAGE_LABEL = "org.xsh.final-performance.stage"

# An empty note list. An empty list literal as an error payload does not
# lower yet (XSH-437).
const NO_NOTES: List[Str] = []

# The errnos for which Python's `Path.is_file` answers false: ENOENT, EBADF,
# ENOTDIR and ELOOP.
const ABSENT_ERRNOS = [2, 9, 20, 40]

# The digits and printable ASCII characters of Python's `repr` of bytes.
const HEX = "0123456789abcdef"

const PRINTABLE = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"

## Fails with `message` unless `condition` holds.
export pure ensure(condition: Bool, message: Str) -> Result[Unit, Error] {
  return Err(CheckError.Failed(message)) unless condition
  Ok()
}

# A string as Python's `repr` writes it.
pure text_repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var result = quote
  for character in text {
    result += match character {
      "\\" => "\\\\"
      "\n" => "\\n"
      "\r" => "\\r"
      "\t" => "\\t"
      else => if character == quote { "\\" + character } else { character }
    }
  }
  result + quote
}

## Names in the form Python's `repr` gives a sorted list: `['a', 'b']`.
export pure names_repr(names: List[Str]) -> Str {
  "[" + [text_repr(name) for name in names |> sort()].join(", ") + "]"
}

## Fails unless `value` is an object whose fields are exactly `expected`.
export pure fields(value: Any, expected: List[Str], label: Str) -> Result[Unit, Error] {
  let message = f"{label}: expected fields {names_repr(expected)}"
  guard let object = value.require(Map[Any]) else { return Err(CheckError.Failed(message)) }
  let wanted = expected |> sort() |> unique-by { . }
  ensure(object.keys() == wanted, message)
}

## The JSON document at `file`, read as Python's `json.loads` reads it: a
## fraction or exponent makes a Float, `NaN` and `Infinity` are accepted, and
## a failure has Python's `OSError`, `UnicodeDecodeError` or
## `JSONDecodeError` text. A repeated object key fails with
## `duplicate JSON field: KEY`.
export proc read_json(file: Path) [fs, error] -> Result[Any, Error] {
  let data = file.read_bytes() ?? { |failure| return Err(results.os_failure(failure, file.display())) }
  match results.decode_json(results.utf8_text(data)?, true) {
    Ok(value) => Ok(value)
    Err(results.ResultError.Invalid {message}) => {
      let parts = rx"^duplicate field: (?s:(.*))$".captures(message)
      return Err(CheckError.Failed(f"duplicate JSON field: {parts[1]}")) when parts.len() == 2
      Err(results.ResultError.Invalid(message))
    }
    Err(failure) => Err(failure)
  }
}

# The text of `value` as Python's `PurePosixPath` normalizes it: repeated
# slashes and `.` components go, and exactly two leading slashes stay.
pure posix_text(value: Str) -> Str {
  let anchor = if value.starts_with("//") and ! value.starts_with("///") {
    "//"
  } else if value.starts_with("/") {
    "/"
  } else {
    ""
  }
  let parts = [part for part in value.split("/") if part != "" and part != "."]
  let text = anchor + parts.join("/")
  if text == "" { "." } else { text }
}

## `value` as an absolute path with no `..` component. It is normalized as
## Python's `Path` normalizes it.
export pure canonical(value: Str) -> Result[Path, Error] {
  ensure(value != "", "path must be explicit")
  let text = posix_text(value)
  let absolute = text.starts_with("/") and ".." not in value.split("/")
  ensure(absolute, f"path must be absolute and contain no symlinks: {text}")
  Ok(fp"{text}")
}

# The names of the caller's `GIT_*` variables, from the process environment
# and enclosing `env` scopes.
proc git_variables() [env, error] -> Result[List[Str], Error] {
  collect {
    for entry in env.entries()? {
      yield entry.name as Str when entry.name.starts_with(b"GIT_")
    }
  }
}

## The environment that Git runs in: the caller's without its `GIT_*`
## variables, with optional locks and replace refs off.
export proc git_environment() [env, error] -> Result[Map[Bytes], Error] {
  var result: Map[Bytes] = {
    [entry.name as Str]: entry.value
    for entry in env.entries()?
    if ! entry.name.starts_with(b"GIT_")
  }
  result["GIT_OPTIONAL_LOCKS"] = b"0"
  result["GIT_NO_REPLACE_OBJECTS"] = b"1"
  result
}

## The arguments of `env(1)` that run a command in `git_environment()`. XSH
## cannot remove a variable for one child, so `env -u` removes each one.
export proc git_env_arguments() [env, error] -> Result[List[Str], Error] {
  let unset = collect {
    for name in git_variables()? {
      yield "-u"
      yield name
    }
  }
  [@unset, "GIT_OPTIONAL_LOCKS=0", "GIT_NO_REPLACE_OBJECTS=1"]
}

## Runs Git in `root` as `dev/gate_source.xsh` does and returns its standard
## output. A nonzero status or a timeout fails with `GitError`.
export proc git_output(root: Path, args: List[Str], timeout_seconds = 15) [process, env, error] -> Result[Bytes, Error] {
  let prefix = git_env_arguments()?
  let safe = f"safe.directory={root}"
  let attempt = try run.capture --bytes --timeout=time.seconds(timeout_seconds) env @prefix git -C $root -c $safe -c \
    core.excludesFile=/dev/null @args
  let result = match attempt {
    Ok(done) => done
    Err(ProcessError.Timeout {..}) => {
      return Err(GitError.Failed(f"git {args.join(" ")} timed out after {timeout_seconds} seconds"))
    }
    Err(failure) => {
      return Err(failure)
    }
  }
  let code = result.status.shell_code()?
  if code != 0 {
    let message = result.stderr.utf8() ?? "Git wrote a message that is not UTF-8"
    return Err(GitError.Failed(f"git {args.join(" ")} exited with status {code}: {message.trim().replace("\n", with: "; ")}"))
  }

  result.stdout
}

## The trimmed text that Git prints in `root`.
export proc git(root: Path, args: List[Str]) [process, env, error] -> Result[Str, Error] {
  git_output(root, args)?.utf8()?.trim()
}

## The SHA-256 of the file at `file`, as lowercase hex.
export proc owned_digest(file: Path) [fs, error] -> Result[Str, Error] {
  hash.digest_file(file, "sha256")?.hex()
}

## `command`, a `docker run` command, with the cidfile and owner labels of
## an owned container.
export pure owned_docker_command(command: List[Str], cidfile: Path, owner: Str, stage: Str) -> Result[List[Str], Error] {
  ensure(command.len() >= 2 and command[0] == "docker" and command[1] == "run",
    "owned container command must start with docker run")
  let owned = ["docker", "run", "--cidfile", cidfile.display(), "--label", f"{OWNER_LABEL}={owner}", "--label", f"{STAGE_LABEL}={stage}"]
  Ok(owned + command[2..])
}

pure output_text(data: Bytes) -> Str {
  data.utf8() ?? "<output is not UTF-8>"
}

# Runs one cleanup command. `command` starts with `docker`, which runs as the
# client `docker`.
proc cleanup_command(docker: Str, command: List[Str], timeout_seconds = CLEANUP_TIMEOUT_SECONDS) [process, error] -> CleanupCommand {
  let arguments = command[1..]
  match try run.capture --bytes --timeout=time.seconds(timeout_seconds) $docker @arguments {
    Ok(done) => {
      let code: Int? = if let Ok(value) = done.status.shell_code() { value } else { null }
      CleanupCommand(command:, exit_code: code, stdout: output_text(done.stdout), stderr: output_text(done.stderr), absent: null,
        invalid_inspect: null)
    }
    Err(ProcessError.Timeout {..}) => {
      CleanupCommand(command:, exit_code: null, stdout: "", stderr: f"Command '{names_repr_unsorted(command)}' timed out after {timeout_seconds} seconds", absent: null,
        invalid_inspect: null)
    }
    Err(failure) => CleanupCommand(command:, exit_code: null, stdout: "", stderr: failure.message, absent: null, invalid_inspect: null)
  }
}

# `result` with the inspection's findings.
pure marked(result: CleanupCommand, absent: Bool, invalid_inspect: Bool?) -> CleanupCommand {
  CleanupCommand(command: result.command, exit_code: result.exit_code, stdout: result.stdout, stderr: result.stderr, absent:,
    invalid_inspect:)
}

type Inspection = {labels: Map[Any]?, result: CleanupCommand}

proc inspect(docker: Str, id: Str) [process, error] -> Inspection {
  let result = cleanup_command(docker, ["docker", "inspect", id])
  if result.exit_code != 0 {
    let stderr = result.stderr.lower()
    let absent = "no such object" in stderr or "no such container" in stderr
    return Inspection(labels: null, result: marked(result, absent, null))
  }

  let invalid = Inspection(labels: null, result: marked(result, false, true))
  guard let decoded = json.decode(result.stdout) else { return invalid }
  guard let containers = decoded.require(List[Any]) else { return invalid }
  return invalid when containers.is_empty()
  guard let container = containers[0].require(Map[Any]) else { return invalid }
  let config = (container.get("Config") ?? null).require(Map[Any]) ?? {}
  let labels = (config.get("Labels") ?? null).require(Map[Any]) ?? {}
  Inspection(labels:, result: marked(result, false, null))
}

pure label(labels: Map[Any], name: Str) -> Str? {
  if let Ok(value) = (labels.get(name) ?? null).require(Str) { value } else { null }
}

## Removes the containers that a run labelled with `owner` and `stage`, and
## the one its cidfile names, and verifies with `docker inspect` that each is
## gone. A container whose labels name another owner is left alone and makes
## the cleanup unresolved.
export proc cleanup_cidfile_container(
  docker: Str,
  cidfile: Path,
  owner: Str,
  stage: Str,
  stop_grace_seconds = CLEANUP_STOP_GRACE_SECONDS,
) [fs, process, env, time, error] -> Result[ContainerCleanup, Error] {
  ensure(stop_grace_seconds >= 0, "container stop grace must be a nonnegative integer")
  var commands: List[CleanupCommand] = []
  var ids = []
  var resolved = true
  let is_file = match fs.stat(cidfile, follow_symlinks: true) {
    Ok(info) => info.kind == "file"
    Err(failure) => {
      return Err(failure) when (failure.errno ?? 0) not in ABSENT_ERRNOS
      false
    }
  }
  if is_file {
    match cidfile.read_bytes() {
      Ok(data) => {
        let id = data.utf8()?.trim()
        if id != "" {
          if rx"^[0-9a-f]{12,64}$".matches(id) {
            ids += [id]
          } else {
            resolved = false
          }
        }
      }
      Err(failure) => {
        commands += [
          CleanupCommand(command: ["read", cidfile.display()], exit_code: null, stdout: "", stderr: failure.message, absent: null,
            invalid_inspect: null),
        ]
        resolved = false
      }
    }
  }

  let query = cleanup_command(docker, [
    "docker",
    "ps",
    "--all",
    "--quiet",
    "--no-trunc",
    "--filter",
    f"label={OWNER_LABEL}={owner}",
    "--filter",
    f"label={STAGE_LABEL}={stage}",
  ])
  commands += [query]
  # A failed query leaves the cleanup unresolved, but the cidfile's container
  # is still removed.
  if query.exit_code == 0 {
    for line in query.stdout.lines() {
      let id = line.trim()
      ids += [id] when id != ""
    }
  } else {
    resolved = false
  }
  let owned = ids |> sort() |> unique-by { . }
  var cleaned = []
  for id in owned {
    let found = inspect(docker, id)
    commands += [found.result]
    guard let labels = found.labels else {
      resolved = false unless found.result.absent == true
      continue
    }
    if label(labels, OWNER_LABEL) != owner or label(labels, STAGE_LABEL) != stage {
      resolved = false
      continue
    }

    commands += [
      cleanup_command(docker, ["docker", "stop", "--time", f"{stop_grace_seconds}", id], timeout_seconds: stop_grace_seconds + CLEANUP_TIMEOUT_SECONDS),
    ]
    commands += [cleanup_command(docker, ["docker", "rm", "--force", id])]
    let remaining = inspect(docker, id)
    commands += [remaining.result]
    if remaining.labels != null or remaining.result.absent != true {
      resolved = false
    } else {
      cleaned += [id]
    }
  }
  ContainerCleanup(resolved:, container_ids: owned, cleaned_container_ids: cleaned, commands:, cidfile: cidfile.display())
}

# The client's status as Python's `returncode`: the exit code, or the negative
# signal number.
proc return_code(status: Status) [error] -> Result[Int, Error] {
  return Ok(0 - status.signal_number()?) when status.signaled()
  status.exit_code()
}

# Return to XSH between waits so the caller's signal hook can interrupt a
# long-running client and run the owned-container cleanup immediately.
proc wait_client(child: ProcessHandle, timeout_seconds: Int) [process, time, error] -> Result[Int?, Error] {
  let deadline = time.monotonic()? + timeout_seconds * 1000000000
  var remaining = timeout_seconds * 1000
  while remaining > 0 {
    let slice_ms = if remaining < 100 { remaining } else { 100 }
    if let done = process.wait_timeout([child], time.millis(slice_ms))? { return return_code(done.status) }
    remaining = (deadline - time.monotonic()? + 999999) / 1000000
  }
  if let done = process.wait_timeout([child], 0ms)? { return return_code(done.status) }
  Ok(null)
}

type Reaped = {cleanup: ProcessCleanup, status: Int?}

# Python's `terminate_process_group`: TERM to the client's process group, a
# bounded wait, then KILL and another bounded wait. A group that is already
# gone is not an error.
proc terminate_group(child: ProcessHandle, status: Int?) [process, time, error] -> Result[Reaped, Error] {
  var commands: List[GroupSignal] = []
  var reaped = status
  for signal in ["TERM", "KILL"] {
    match process.kill_group(child.pid, signal:) {
      Ok(_) => {
        commands += [GroupSignal(f"SIG{signal}", child.pid)]
      }
      Err(failure) => {
        return Err(failure) when failure.errno != 3
      }
    }
    if reaped == null {
      if let done = process.wait_timeout([child], time.seconds(CLEANUP_TIMEOUT_SECONDS))? {
        reaped = return_code(done.status)?
      }
    }

    return Ok(Reaped(ProcessCleanup(true, commands), reaped)) when reaped != null
  }
  Reaped(ProcessCleanup(false, commands), reaped)
}

# A printable ASCII byte as its character.
pure byte_char(code: Int) -> Str {
  PRINTABLE[code - 32..code - 31]
}

# Bytes as Python's `repr` writes them, or `None`.
pure bytes_repr(data: Bytes?) -> Str {
  guard let value = data else { return "None" }
  let quote = if b"'" in value and ! (b"\"" in value) { 34 } else { 39 }
  var out = if quote == 34 { "b\"" } else { "b'" }
  for index in range(value.len()) {
    let code = value.byte_at(index) ?? 0
    out += if code == 92 or code == quote {
      "\\" + byte_char(code)
    } else if code == 10 {
      "\\n"
    } else if code == 9 {
      "\\t"
    } else if code == 13 {
      "\\r"
    } else if code >= 32 and code < 127 {
      byte_char(code)
    } else {
      "\\x" + HEX[code / 16..code / 16 + 1] + HEX[code % 16..code % 16 + 1]
    }
  }
  out + (if quote == 34 { "\"" } else { "'" })
}

pure optional_repr(text: Str?) -> Str {
  if let value = text { text_repr(value) } else { "None" }
}

pure failure_text(failure: CleanupFailure) -> Result[Str, Error] {
  let status = if let code = failure.child_status { f"{code}" } else { "None" }
  let cleanup = if let value = failure.cleanup { json.encode(value)? } else { "None" }
  Ok(f"{failure.message}; child_status={status} stdout={bytes_repr(failure.stdout)} stderr={bytes_repr(failure.stderr)}; "
    + f"cleanup={cleanup}; cleanup_error={optional_repr(failure.cleanup_error)}; "
    + f"resolution_error={optional_repr(failure.resolution_error)}")
}

# The run's primary failure with what the cleanup added.
pure with_notes(primary: Error, notes: List[Str], failure: CleanupFailure?) -> Error {
  match primary {
    DockerRunError.Timeout {message, seconds, notes: earlier} => {
      DockerRunError.Timeout(message:, seconds:, notes: earlier + notes, cleanup_failure: failure)
    }
    DockerRunError.Failed {message, notes: earlier} => DockerRunError.Failed(message:, notes: earlier + notes, cleanup_failure: failure)
    else => DockerRunError.Failed(message: primary.message, notes:, cleanup_failure: failure)
  }
}

type Settled = {cleanup: Cleanup?, cleanup_error: Str?, status: Int?}

proc settle(
  docker: Str,
  child: ProcessHandle?,
  status: Int?,
  cidfile: Path,
  owner: Str,
  cleaner: ContainerCleaner?,
) [fs, process, env, time, error] -> Settled {
  let stopped = try {
    if let started = child { terminate_group(started, status)? } else { null }
  }
  let reaped = stopped ?? { |failure| return Settled(cleanup: null, cleanup_error: failure.message, status:) }
  # The client's status once its group is stopped, as Python's `returncode`
  # after the cleanup, even when the container cleanup fails.
  let final_status = if let done = reaped { done.status } else { status }
  let removed = try {
    if let clean = cleaner {
      clean(docker, cidfile, owner, "adapter")?
    } else {
      cleanup_cidfile_container(docker, cidfile, owner, "adapter")?
    }
  }
  match removed {
    Ok(containers) => {
      let process_cleanup = reaped?.cleanup
      let process_resolved = if let done = process_cleanup { done.resolved } else { true }
      Settled(
        cleanup: Cleanup(resolved: process_resolved and containers.resolved, process: process_cleanup, containers:),
        cleanup_error: null,
        status: final_status,
      )
    }
    Err(failure) => Settled(cleanup: null, cleanup_error: failure.message, status: final_status)
  }
}

## Runs `command`, which starts with `docker run`, as one owned container with
## `docker` as the client, and returns its status and output. The client runs
## at most `timeout_seconds`; afterwards its process group is stopped and the
## owned containers removed. When the removal is verified, the scratch
## directory goes and `on_cleanup_verified` runs; otherwise the directory and
## its cidfile stay. A cancellation runs the same cleanup.
export proc checked_docker(
  command: List[Str],
  scratch: Path,
  timeout_seconds: Int,
  on_cleanup_verified: CleanupVerified? = null,
  docker = "docker",
  cleaner: ContainerCleaner? = null,
) [fs, process, env, time, error, io] -> Result[DockerRun, Error] {
  let owner = f"adapter-{random.bytes(16)?.sha256().hex()[0..8]}"
  let directory = fp"{scratch}/{owner}"
  let cidfile = fp"{directory}/container.cid"
  let argv = owned_docker_command(command, cidfile, owner, "adapter")?
  directory.mkdir(parents: false)
  directory.chmod(0o700)
  let stdout_file = fp"{directory}/stdout"
  let stderr_file = fp"{directory}/stderr"
  var state = "running"
  var child = null
  defer {
    if state == "running" {
      # Only cancellation leaves the run unsettled: clean up here and say so,
      # since no error can carry it. The cancellation already signalled the
      # client's process group and released its handle.
      let settled = settle(docker, null, null, cidfile, owner, cleaner)
      let _ = stdout_file.remove()
      let _ = stderr_file.remove()
      let resolved = settled.cleanup?.resolved ?? false
      if resolved {
        let verified = if let resolve = on_cleanup_verified { try { resolve()? } } else { Ok() }
        let _ = directory.remove()
        if verified is Err(_) {
          let _ = io.write_stderr("container cleanup verified but cleanup quarantine resolution failed\n")
        }
      } else {
        let _ = io.write_stderr(f"cleanup unresolved; owned cidfile retained at {cidfile}\n")
      }
    }
  }
  let plan = process.command_argv(docker, argv, stdout: stdout_file, stderr: stderr_file)
  var primary: Error? = null
  var status = null
  let launched = spawn plan
  match launched {
    Ok(started) => {
      child = started
      match wait_client(started, timeout_seconds) {
        Ok(done) => {
          if let finished = done {
            status = finished
          } else {
            primary = DockerRunError.Timeout(message: f"Command '{names_repr_unsorted(argv)}' timed out after {timeout_seconds} seconds",
              seconds: timeout_seconds, notes: NO_NOTES, cleanup_failure: null)
          }
        }
        Err(failure) => primary = failure
      }
    }
    Err(failure) => {
      primary = DockerRunError.Failed(message: failure.message, notes: NO_NOTES, cleanup_failure: null)
    }
  }
  let settled = settle(docker, child, status, cidfile, owner, cleaner)
  state = "settled"
  let observed = if primary == null and status != null {
    DockerRun(status:, stdout: stdout_file.read_bytes() ?? b"", stderr: stderr_file.read_bytes() ?? b"")
  } else {
    null
  }
  let _ = stdout_file.remove()
  let _ = stderr_file.remove()
  let child_status = settled.status
  let stdout = observed?.stdout
  let stderr = observed?.stderr
  guard let cleanup = settled.cleanup else {
    let failure = CleanupFailure(message: "owned container cleanup failed", child_status:, stdout:, stderr:, cleanup: null, cleanup_error: settled.cleanup_error, resolution_error: null)
    let text = failure_text(failure)?
    if let first = primary {
      return Err(with_notes(first, [text], failure))
    }

    return Err(DockerCleanupError.Failed(message: text, failure:))
  }
  var resolution_error = null
  var scratch_error = null
  if cleanup.resolved {
    if let resolve = on_cleanup_verified {
      match try { resolve()? } {
        Ok(_) => {}
        Err(failure) => resolution_error = failure.message
      }
    }

    match directory.remove() {
      Ok(_) => {}
      Err(failure) => scratch_error = failure.message
    }
  }

  let scratch_note = if let problem = scratch_error { [f"owned scratch removal failed at {directory}: {problem}"] } else { [] }
  if let first = primary {
    var failure: CleanupFailure? = null
    let notes = collect {
      if ! cleanup.resolved {
        let unresolved = CleanupFailure(
          message: f"cleanup unresolved; owned cidfile retained at {cidfile}",
          child_status:,
          stdout:,
          stderr:,
          cleanup:,
          cleanup_error: null,
          resolution_error:,
        )
        yield failure_text(unresolved)?
        failure = unresolved
      }

      if resolution_error != null {
        let unresolved = CleanupFailure(
          message: "failed to resolve cleanup quarantine after verified container cleanup",
          child_status:,
          stdout:,
          stderr:,
          cleanup:,
          cleanup_error: null,
          resolution_error:,
        )
        yield failure_text(unresolved)?
        failure = unresolved
      }
    }

    return Err(with_notes(first, notes + scratch_note, failure))
  }

  if resolution_error != null {
    let failure = CleanupFailure(message: "container cleanup verified but cleanup quarantine resolution failed", child_status:, stdout:, stderr:, cleanup:, cleanup_error: null, resolution_error:)
    let text = [failure_text(failure)?, @scratch_note].join("\n")
    return Err(DockerCleanupError.Failed(message: text, failure:))
  }

  if ! cleanup.resolved {
    let failure = CleanupFailure(message: f"cleanup unresolved; owned cidfile retained at {cidfile}", child_status:, stdout:, stderr:, cleanup:, cleanup_error: null, resolution_error: null)
    return Err(DockerCleanupError.Failed(message: failure_text(failure)?, failure:))
  }

  if let problem = scratch_error {
    fail problem
  }

  observed ?? DockerRun(status: child_status ?? 0, stdout: b"", stderr: b"")
}

# A list of strings as Python's `repr` writes it, in its own order.
pure names_repr_unsorted(names: List[Str]) -> Str {
  "[" + [text_repr(name) for name in names].join(", ") + "]"
}
