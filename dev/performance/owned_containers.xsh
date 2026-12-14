##! Bounded cleanup for containers started by the performance tools.
##!
##! `owned_docker_command` labels a `docker run` with an owner and a stage and
##! records its container ID in a cidfile. `cleanup_cidfile_container` removes
##! exactly the containers that carry both labels (or the one the cidfile
##! names, if its labels still match) and proves each is gone;
##! `cleanup_mount_container` does the same for a container recognised by its
##! image and its scratch and output mounts. Every result is a JSON object of
##! the same shape the Python module (`owned_containers.py`) returned, with the
##! Docker commands it ran, so a report can carry it unchanged.
##!
##! Python raised `SignalReceived` from a SIGINT or SIGTERM handler. A module
##! cannot declare signal hooks, so this port captures the two signals with
##! `unix.signal_setup` and polls for them while it waits for a child
##! (`wait_for_owned_process`). Cleanup never polls, so a signal that arrives
##! during cleanup does not interrupt it, as Python's cleanup window did, and
##! is then discarded. The capture lasts until the process ends: XSH cannot
##! restore the previous dispositions earlier.
use leases

## Seconds each cleanup Docker command may take.
export const CLEANUP_TIMEOUT_SECONDS = 5

## Seconds `docker stop` waits before it kills an owned container.
export const CLEANUP_STOP_GRACE_SECONDS = 3

## Seconds `docker stop` waits for a container that writes build output.
export const BUILD_OUTPUT_STOP_GRACE_SECONDS = 60

## The owner label every owned container carries.
export const OWNER_LABEL = "org.xsh.final-performance.owner"

## The stage label every owned container carries.
export const STAGE_LABEL = "org.xsh.final-performance.stage"

## Why an owned run stopped. `SignalReceived` is a captured INT or TERM that
## arrived before cleanup started; `InterruptedRun` carries the cleanup that
## followed it; `CleanupUnresolved` is a cleanup that could not be proven.
export error OwnedError = SignalReceived(message: Str, signum: Int) | InterruptedRun(message: Str, signum: Int, cleanup: Map[Any]) | CleanupUnresolved(message: Str, cleanup: Map[Any])

## A cleanup the caller supplies, such as a bound `cleanup_cidfile_container`.
export type Cleanup = proc() [fs, process, time, error] -> Result[Map[Any], Error]

const container_id_pattern = r"^[0-9a-f]{12,64}$"

## Starts capturing SIGINT and SIGTERM, if this process does not already, and
## returns the names of the captured signals already pending. Unlike Python's
## handler installation, nothing can restore the earlier dispositions: the
## capture ends with the process.
export proc install_signal_handlers() [process, error] -> Result[List[Str], Error] {
  if let Ok(pending) = unix.take_signals() { return Ok(pending) }
  unix.signal_setup(["INT", "TERM"])
  Ok([])
}

## The first captured signal still pending, as an `OwnedError.SignalReceived`,
## or null. Installs the capture if it is missing.
export proc pending_signal() [process, error] -> Result[Error?, Error] {
  let pending = install_signal_handlers()?
  return Ok(null) when pending.is_empty()
  Ok(signal_received(pending[0])?)
}

proc signal_received(name: Str) [process, error] -> Result[Error, Error] {
  let number = process.signal(name)?.number
  Ok(OwnedError.SignalReceived(message: f"SIG{name}", signum: number))
}

## `command` with the cidfile and the owner and stage labels added after
## `docker run`. Any other command is refused.
export pure owned_docker_command(command: List[Str], cidfile: Path, owner: Str, stage: Str) -> Result[List[Str], Error] {
  guard command.len() >= 2 and command[0] == "docker" and command[1] == "run" else {
    fail "owned container command must start with docker run"
  }
  Ok([
    "docker",
    "run",
    "--cidfile",
    cidfile.display(),
    "--label",
    f"{OWNER_LABEL}={owner}",
    "--label",
    f"{STAGE_LABEL}={stage}",
    @command[2..],
  ])
}

# Runs one cleanup command and records it as Python's `_command` did: a
# command that cannot start or exceeds `timeout_seconds` has a null exit code
# and the failure in stderr.
proc command(argv: List[Str], timeout_seconds = CLEANUP_TIMEOUT_SECONDS) [process, error] -> Map[Any] {
  guard let program = argv.require(NonEmpty[Str]) else { return {command: argv, exit_code: null, stdout: "", stderr: "empty command"} }
  match try run.capture --text --timeout=time.millis(timeout_seconds * 1000) @program {
    Ok(done) => {
      let code: Int = if done.status.exited() {
        done.status.exit_code() ?? -1
      } else {
        0 - (done.status.signal_number() ?? 0)
      }
      {command: argv, exit_code: code, stdout: done.stdout, stderr: done.stderr}
    }
    Err(ProcessError.Timeout {..}) => {
      {command: argv, exit_code: null, stdout: "", stderr: f"Command '{list_repr(argv)}' timed out after {timeout_seconds} seconds"}
    }
    Err(failure) => {command: argv, exit_code: null, stdout: "", stderr: failure.message}
  }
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

# A list of strings as Python's `repr` writes it.
pure list_repr(items: List[Str]) -> Str {
  "[" + [text_repr(item) for item in items].join(", ") + "]"
}

pure succeeded(result: Map[Any]) -> Bool {
  (result.get("exit_code") ?? null) == 0
}

pure field_text(result: Map[Any], name: Str) -> Str {
  (result.get(name) ?? "").require(Str) ?? ""
}

pure lines(text: Str) -> List[Str] {
  [line.trim() for line in text.lines() if line.trim() != ""]
}

# The cidfile's container ID and the labelled containers, sorted and
# distinct, with the commands that found them. A cidfile that cannot be read
# or does not hold an ID leaves the cleanup unresolved.
type Owned = {ids: List[Str], commands: List[Any], resolved: Bool}

proc owned_ids(owner: Str, stage: Str, cidfile: Path) [fs, process, error] -> Result[Owned, Error] {
  var commands = no_commands()
  var ids = []
  var resolved = true
  if (leases.entry_kind(cidfile, follow: true) ?? null) == "file" {
    match cidfile.read_text() {
      Ok(text) => {
        let container_id = text.trim()
        if container_id != "" {
          if regex.compile(container_id_pattern)?.matches(container_id) {
            ids += [container_id]
          } else {
            resolved = false
          }
        }
      }
      Err(failure) => {
        let unread: Map[Any] = {command: ["read", cidfile.display()], exit_code: null, stderr: failure.message}
        commands += [unread]
        resolved = false
      }
    }
  }

  let query = [
    "docker",
    "ps",
    "--all",
    "--quiet",
    "--no-trunc",
    "--filter",
    f"label={OWNER_LABEL}={owner}",
    "--filter",
    f"label={STAGE_LABEL}={stage}",
  ]
  let result = command(query)
  commands += [result]
  return Ok(Owned(ids:, commands:, resolved: false)) unless succeeded(result)
  ids += lines(field_text(result, "stdout"))
  Ok(Owned(ids: ids.to_set().to_list() |> sort, commands:, resolved:))
}

# One `docker inspect`: the container object, or null with the command marked
# `absent` when Docker reports no such container.
type Inspection = {container: Map[Any]?, record: Map[Any]}

proc inspect(container_id: Str) [process, error] -> Inspection {
  let result = command(["docker", "inspect", container_id])
  if ! succeeded(result) {
    let stderr = field_text(result, "stderr").lower()
    let absent = "no such object" in stderr or "no such container" in stderr
    return Inspection(container: null, record: {...result, absent: absent})
  }

  let invalid: Map[Any] = {...result, absent: false, invalid_inspect: true}
  let decoded = json.decode(field_text(result, "stdout")) ?? { |_| return Inspection(container: null, record: invalid) }
  let items = decoded.require(List[Any]) ?? { |_| return Inspection(container: null, record: invalid) }
  return Inspection(container: null, record: invalid) when items.is_empty()
  let value = items[0].require(Map[Any]) ?? { |_| return Inspection(container: null, record: invalid) }
  Inspection(container: value, record: {...result, absent: false})
}

pure is_absent(record: Map[Any]) -> Bool {
  (record.get("absent") ?? false) == true
}

pure label(container: Map[Any], name: Str) -> Any {
  let config = (container.get("Config") ?? null).require(Map[Any]) ?? {}
  let labels = (config.get("Labels") ?? null).require(Map[Any]) ?? {}
  labels.get(name) ?? null
}

## Stops and removes every container that carries both labels, or that the
## cidfile names and still carries them, and proves each is gone. The result
## is resolved only when every container was found, matched and removed.
export proc cleanup_cidfile_container(
  cidfile: Path,
  owner: Str,
  stage: Str,
  stop_grace_seconds = CLEANUP_STOP_GRACE_SECONDS,
) [fs, process, error] -> Result[Map[Any], Error] {
  guard stop_grace_seconds >= 0 else { fail "container stop grace must be a nonnegative integer" }
  let found = owned_ids(owner, stage, cidfile)?
  var commands = found.commands
  var resolved = found.resolved
  var cleaned = []
  for container_id in found.ids {
    let first = inspect(container_id)
    commands += [first.record]
    guard let container = first.container else {
      resolved = false unless is_absent(first.record)
      continue
    }
    if label(container, OWNER_LABEL) != owner or label(container, STAGE_LABEL) != stage {
      resolved = false
      continue
    }

    commands += [command(
      ["docker", "stop", "--time", f"{stop_grace_seconds}", container_id],
      timeout_seconds: stop_grace_seconds + CLEANUP_TIMEOUT_SECONDS,
    )]
    commands += [command(["docker", "rm", "--force", container_id])]
    let last = inspect(container_id)
    commands += [last.record]
    if last.container != null or ! is_absent(last.record) {
      resolved = false
    } else {
      cleaned += [container_id]
    }
  }

  Ok({
    resolved: resolved,
    container_ids: found.ids,
    cleaned_container_ids: cleaned,
    commands: commands,
    cidfile: cidfile.display(),
  })
}

pure mounted(container: Map[Any], source: Str, destination: Str) -> Bool {
  let mounts = (container.get("Mounts") ?? null).require(List[Any]) ?? []
  for item in mounts {
    let mount = item.require(Map[Any]) ?? {}
    return true when (mount.get("Source") ?? null) == source and (mount.get("Destination") ?? null) == destination
  }

  false
}

## Stops and removes every container of `image_id` that mounts `scratch` at
## `/scratch` and `output_parent` at `/results`, and proves each is gone. A
## container of the image with other mounts is not touched.
export proc cleanup_mount_container(scratch: Path, output_parent: Path, image_id: Str) [fs, process, error] -> Result[Map[Any], Error] {
  let result = command(["docker", "ps", "--all", "--quiet", "--filter", f"ancestor={image_id}"])
  var commands: List[Any] = [result]
  return Ok({resolved: false, container_ids: [], commands: commands}) unless succeeded(result)
  var owned = []
  var resolved = true
  let scratch_path = scratch.resolve()?.display()
  let output_path = output_parent.resolve()?.display()
  for container_id in lines(field_text(result, "stdout")) {
    let first = inspect(container_id)
    commands += [first.record]
    guard let container = first.container else {
      resolved = false unless is_absent(first.record)
      continue
    }
    let has_scratch = mounted(container, scratch_path, "/scratch")
    let has_output = mounted(container, output_path, "/results")
    continue when (container.get("Image") ?? null) != image_id or ! (has_scratch and has_output)
    owned += [container_id]
    commands += [command(["docker", "stop", "--time", "3", container_id])]
    commands += [command(["docker", "rm", "--force", container_id])]
    let last = inspect(container_id)
    commands += [last.record]
    resolved = false when last.container != null or ! is_absent(last.record)
  }

  Ok({
    resolved: resolved,
    container_ids: owned,
    commands: commands,
    ownership_mounts: {scratch: scratch_path, output: output_path},
  })
}

# Sends `signal` to the child's process group; a group that is already gone
# (ESRCH) records nothing.
proc signal_group(pid: Int, signal: Str) [process, error] -> Result[Map[Any]?, Error] {
  match process.kill_group(pid, signal) {
    Ok(_) => {
      let sent: Map[Any] = {signal: f"SIG{signal}", process_group: pid}
      Ok(sent)
    }
    Err(failure) => {
      return Ok(null) when (failure.errno ?? 0) == 3
      Err(failure)
    }
  }
}

## Terminates the child's process group: TERM, then KILL after
## `CLEANUP_TIMEOUT_SECONDS`, and records the signals sent. Resolved when the
## child was reaped. The child must lead its own group, as an XSH `spawn` does.
export proc terminate_process_group(child: ProcessHandle) [process, time, error] -> Result[Map[Any], Error] {
  var commands: List[Any] = []
  if let sent = signal_group(child.pid, "TERM")? { commands += [sent] }
  let timeout = time.millis(CLEANUP_TIMEOUT_SECONDS * 1000)
  if process.wait_timeout([child], timeout)? == null {
    if let sent = signal_group(child.pid, "KILL")? { commands += [sent] }
    return Ok({resolved: false, commands: commands}) when process.wait_timeout([child], timeout)? == null
  }

  Ok({resolved: true, commands: commands})
}

pure is_resolved(result: Map[Any]) -> Bool {
  (result.get("resolved") ?? false) == true
}

## Terminates the child's group and runs `cleanup` after an ordinary end,
## timeout, failure or signal, and returns both results. Neither step polls
## for signals; a signal that arrived meanwhile is discarded, as Python's
## cleanup window ignored it.
export proc cleanup_container_process(child: ProcessHandle, cleanup: Cleanup) [fs, process, time, error] -> Result[Map[Any], Error] {
  let terminated = terminate_process_group(child)?
  let containers = cleanup()?
  let _ = unix.take_signals()
  Ok({
    resolved: is_resolved(terminated) and is_resolved(containers),
    process: terminated,
    containers: containers,
  })
}

## Waits for the child while polling for captured signals. A signal
## terminates the child's group, runs `cleanup`, and fails with
## `OwnedError.InterruptedRun` carrying both results. Install the capture
## before the child starts so an early signal is not lost.
export proc wait_for_owned_process(child: ProcessHandle, cleanup: Cleanup, poll = 50ms) [fs, process, time, error] -> Result[Status, Error] {
  var pending = install_signal_handlers()?
  while pending.is_empty() {
    if let finished = process.wait_timeout([child], poll)? { return Ok(finished.status) }
    pending = unix.take_signals()?
  }

  let number = process.signal(pending[0])?.number
  let result = cleanup_container_process(child, cleanup)?
  Err(OwnedError.InterruptedRun(message: f"SIG{pending[0]}", signum: number, cleanup: result))
}

# An empty command log. A bare `[]` here lets the checker infer an element
# type that the IR builder then rejects (see the port's report).
pure no_commands() -> List[Any] {
  []
}
