##! Check observable parity, then measure fresh processes in one pinned image.
##!
##! The harness of the comparative glue workloads, ported from `run.py`. The
##! entry script is `run.xsh`, which only declares the signal hooks; `run`
##! is a reserved word and cannot name an imported module, so the harness
##! lives here and `run.xsh` calls `run_main`. `invoke` runs one fresh process
##! as the leader of its own process group, relays nothing, captures both
##! outputs through FIFOs, stops the whole group at its deadline, and reports
##! the filesystem effects in its working directory.

use arguments
use fixtures

## The five workloads, in the order the report runs them.
export const WORKLOADS = ["startup", "spawn", "pipeline", "directory", "json"]

## The seven pinned comparators; `bun` joins them only when selected.
export const TOOLS = ["xsh", "dash", "bash", "nushell", "ysh", "elvish", "python"]

## The interpreter of each pinned comparator other than XSH.
export const BINARIES: Map[Str] = {
  dash: "/opt/comparators/bin/dash",
  bash: "/bin/bash",
  nushell: "/opt/comparators/bin/nu",
  ysh: "/opt/comparators/bin/ysh",
  elvish: "/opt/comparators/bin/elvish",
  python: "/usr/bin/python3",
}

## The container memory limit, which is also its memory-plus-swap limit.
export const MEMORY_LIMIT_BYTES = 4294967296

const DESCRIPTION = "Check observable parity, then measure fresh processes in one pinned image."
const IMMUTABLE_REFERENCE = "^(?:[^@]+@)?sha256:[0-9a-f]{64}$"
const CLEANUP_SECONDS = 5
const CHUNK_BYTES = 65536

## One change of a snapshot entry; a missing side is null.
export type Change = {before: fixtures.Entry?, after: fixtures.Entry?}

## What `invoke` observed of one process. `cpu_ns` and `max_rss_bytes` stay
## null: XSH has no `wait4` resource usage of the reaped leader.
export type Observation = {
  wall_ns: Int?,
  first_useful_stdout_ns: Int?,
  useful_stdout_observed: Bool,
  useful_stdout_prefix_bytes: Int?,
  cpu_ns: Int?,
  max_rss_bytes: Int?,
  resource_scope: Str?,
  status: Int?,
  timed_out: Bool,
  stdout_base64: Str,
  stderr_base64: Str,
  stdout_bytes: Int,
  stderr_bytes: Int,
  effects: Map[Change],
}

## A clock reading in nanoseconds, given the caller's `callback_token`.
export type Clock = proc(token: Str) [fs, process, env, time, error] -> Result[Int, Error]

## A launch or cleanup callback, given the caller's `callback_token`.
export type Hook = proc(token: Str) [fs, process, env, time, error] -> Result[Unit, Error]

## The failures of `invoke` that Python raised as `ProcessCleanupUnresolved`:
## the process group could not be shown stopped and reaped, or its output
## stayed open. `child_status` is the leader's status when it was reaped.
export error InvokeError = CleanupUnresolved(message: Str, child_status: Int?)

## One timing sample as `summarize_samples` reads it.
export type Timing = {tool: Str, workload: Str, round: Int, wall_ns: Int}

## The checked container limits that a report records.
export type Resources = {
  cpuset_cpus: Str,
  affinity_cpus: List[Int],
  memory_limit_bytes: Int,
  memory_swap_limit_bytes: Int,
  memory_swap_max_bytes: Int,
}

## The parsed command line of `run.xsh`.
export type Options = {
  image: Str?,
  xsh: Path?,
  bun: Path?,
  bun_sha256: Str?,
  tool: List[Str]?,
  fixtures: Path?,
  output: Path?,
  scratch: Path?,
  source_commit: Str,
  measure: Bool,
  workload: List[Str]?,
  rounds: Int,
  samples: Int?,
  source_dirty: Str,
  timeout: Float,
  inside: Bool,
  image_id: Str?,
  base_image: Str?,
  cpuset_cpus: Str?,
  host_cpus_allowed: Str?,
  memory_bytes: Int?,
}

## The state of one in-container run that `record` and `collect_rss` share.
export type Session = {
  here: Path,
  options: Options,
  fixtures: Path,
  scratch: Path,
  output: Path?,
  xsh: Path,
  timeout: Float,
  directories: Map[Path],
  environments: Map[Map[Str]],
  expected: Map[Bytes],
}

## A report in progress: the fixed header, the observation lists, the
## per-tool summary, the method once parity passed, and completion.
export type Report = {
  head: Map[Any],
  parity: List[Any],
  samples: List[Any],
  rss_samples: List[Any],
  summary: Map[Map[Any]],
  method: Map[Any]?,
  complete: Bool,
}

## Produces one observation map for `collect_rss`.
export type Recorder = proc(session: Session, tool: Str, workload: Str, measured: Bool, rss: Bool) [fs, net, process, env, time, error, io] -> Result[Map[Any], Error]

# Python's text of an optional integer.
pure shown(value: Int?) -> Str {
  if let number = value { f"{number}" } else { "None" }
}

# Python's text of a list of integers.
pure shown_list(values: List[Int]) -> Str {
  "[" + [f"{value}" for value in values].join(", ") + "]"
}

# `values` from last to first.
pure reversed(values: List[Str]) -> List[Str] {
  [values[values.len() - 1 - index] for index in range(values.len())]
}

## The argv of one tool and workload. `here` is the suite directory.
export pure argv_for(
  tool: Str,
  workload: Str,
  fixtures: Path,
  xsh: Path,
  bun: Path?,
  here: Path,
) -> Result[List[Str], Error] {
  let place: List[Str] = match tool {
    "xsh" => ["xsh", "xsh"],
    "dash" => ["posix", "sh"],
    "bash" => ["posix", "sh"],
    "nushell" => ["nushell", "nu"],
    "ysh" => ["ysh", "ysh"],
    "elvish" => ["elvish", "elv"],
    "python" => ["python", "py"],
    "bun" => ["bun", "js"],
    else => { fail f"unknown comparator: {tool}" },
  }
  let options: List[Str] = match tool {
    "bash" => ["--noprofile", "--norc"],
    "nushell" => ["--no-config-file"],
    "elvish" => ["-norc"],
    "python" => ["-I"],
    else => [],
  }
  let executable = if tool == "xsh" {
    xsh.display()
  } else if tool == "bun" {
    guard let program = bun else { fail "bun was not selected" }
    program.display()
  } else {
    BINARIES.get(tool)?
  }
  var argv = [executable, @options, fp"{here}/{place[0]}/{workload}.{place[1]}".display()]
  if workload != "startup" {
    argv += ["--"] when tool == "xsh"
    argv += [fixtures.display()]
  }

  argv += [fp"{here}/python/json.py".display()] when (tool == "dash" or tool == "bash") and workload == "json"
  Ok(argv)
}

## The order of `tools` for one sample: cyclic rotations distribute position;
## reversals distribute adjacent pairs.
export pure order_for(round_index: Int, sample_index: Int, tools = TOOLS) -> List[Str] {
  let offset = (round_index + sample_index / 2) % tools.len()
  let order = tools[offset..] + tools[0..offset]
  if (round_index + sample_index) % 2 == 1 { reversed(order) } else { order }
}

# The ascending sort of `values`.
pure sorted_floats(values: List[Float]) -> List[Float] {
  var result = values
  for index in range(1, result.len()) {
    let item = result[index]
    var position = index
    while position > 0 and result[position - 1] > item {
      result[position] = result[position - 1]
      position -= 1
    }

    result[position] = item
  }

  result
}

# Python's `statistics.median` of integers: the middle integer of an odd
# count, or the mean of the middle pair as a float.
pure median_of_ints(values: List[Int]) -> Result[Any, Error] {
  guard ! values.is_empty() else { fail "no median for empty data" }
  let ordered = values |> sort
  let middle = ordered.len() / 2
  return Ok(ordered[middle]) when ordered.len() % 2 == 1
  Ok((ordered[middle - 1] + ordered[middle]).float() / 2.0)
}

# `statistics.median` of floats.
pure median_of_floats(values: List[Float]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "no median for empty data" }
  let ordered = sorted_floats(values)
  let middle = ordered.len() / 2
  return Ok(ordered[middle]) when ordered.len() % 2 == 1
  Ok((ordered[middle - 1] + ordered[middle]) / 2.0)
}

# The median of `values` and their median absolute deviation, with the
# integer or float types that Python's `statistics.median` gives.
pure median_and_mad(values: List[Int]) -> Result[List[Any], Error] {
  let median = median_of_ints(values)?
  if let whole is Int = median {
    let deviations = [if value > whole { value - whole } else { whole - value } for value in values]
    return Ok([median, median_of_ints(deviations)?])
  }

  let center = median.require(Float)?
  let deviations = [
    if value.float() > center { value.float() - center } else { center - value.float() }
    for value in values
  ]
  Ok([median, median_of_floats(deviations)?])
}

## The pooled median, median absolute deviation and per-round medians of one
## tool and workload, in nanoseconds.
export pure summarize_samples(samples: List[Timing], tool: Str, workload: Str) -> Result[Map[Any], Error] {
  let mine = [row for row in samples if row.tool == tool and row.workload == workload]
  let pooled = median_and_mad([row.wall_ns for row in mine])?
  var rounds = []
  for row in samples |> sort-by .round {
    rounds += [row.round] when rounds.is_empty() or rounds[-1] != row.round
  }

  let round_medians = [median_of_ints([row.wall_ns for row in mine if row.round == index])? for index in rounds]
  let summary: Map[Any] = {
    samples: mine.len(),
    median_ns: pooled[0],
    mad_ns: pooled[1],
    round_medians_ns: round_medians,
  }
  Ok(summary)
}

## The CPUs this process may run on, in order.
export proc host_allowed_cpus() [process, error] -> Result[List[Int], Error] {
  Ok(process.affinity()? |> sort)
}

# The text of a cgroup file, or null when it does not exist.
proc cgroup_text(file: Path) [fs, error] -> Result[Str?, Error] {
  guard fs.stat(file) is Ok(_) else { return Ok(null) }
  Ok(file.read_text()?.trim())
}

## The cgroup memory limit of this container; null when it is unlimited.
export proc cgroup_memory_limit() [fs, error] -> Result[Int?, Error] {
  for file in [p"/sys/fs/cgroup/memory.max", p"/sys/fs/cgroup/memory/memory.limit_in_bytes"] {
    if let value = cgroup_text(file)? {
      return Ok(null) when value == "max"
      return Ok(value as Int)
    }
  }

  fail "the benchmark container does not expose its cgroup memory limit"
}

## The cgroup swap limit of this container; null when it is unlimited.
export proc cgroup_memory_swap_limit() [fs, error] -> Result[Int?, Error] {
  if let value = cgroup_text(p"/sys/fs/cgroup/memory.swap.max")? {
    return Ok(null) when value == "max"
    return Ok(value as Int)
  }

  let memory = cgroup_text(p"/sys/fs/cgroup/memory/memory.limit_in_bytes")?
  let combined = cgroup_text(p"/sys/fs/cgroup/memory/memory.memsw.limit_in_bytes")?
  guard let memory_text = memory else { fail "the benchmark container does not expose its cgroup swap limit" }
  guard let combined_text = combined else { fail "the benchmark container does not expose its cgroup swap limit" }
  let difference = combined_text as Int - memory_text as Int
  Ok(if difference > 0 { difference } else { 0 })
}

## Check that the container runs on exactly `cpu_id` with the pinned memory
## limit and no swap.
export pure validate_container_resources(
  cpu_id: Int,
  memory_bytes: Int?,
  actual_cpu_ids: List[Int],
  actual_memory_bytes: Int?,
  actual_swap_bytes: Int?,
) -> Result[Resources, Error] {
  guard actual_cpu_ids == [cpu_id] else {
    fail f"container CPU affinity differs from its cpuset: {shown_list(actual_cpu_ids)}"
  }
  guard memory_bytes == MEMORY_LIMIT_BYTES and actual_memory_bytes == memory_bytes else {
    fail f"container memory limit differs from the pinned {MEMORY_LIMIT_BYTES}-byte limit: {shown(actual_memory_bytes)}"
  }
  guard actual_swap_bytes == 0 else { fail f"container swap limit must be zero: {shown(actual_swap_bytes)}" }
  Ok(
    Resources(
      cpuset_cpus: f"{cpu_id}",
      affinity_cpus: actual_cpu_ids,
      memory_limit_bytes: MEMORY_LIMIT_BYTES,
      memory_swap_limit_bytes: MEMORY_LIMIT_BYTES,
      memory_swap_max_bytes: 0,
    ),
  )
}

# Whether two snapshot entries are equal.
pure same_entry(left: fixtures.Entry?, right: fixtures.Entry?) -> Result[Bool, Error] {
  return Ok(left == null and right == null) when left == null or right == null
  Ok(json.encode(left)? == json.encode(right)?)
}

## The entries that differ between two snapshots.
export pure changes(before: Map[fixtures.Entry], after: Map[fixtures.Entry]) -> Result[Map[Change], Error] {
  var result: Map[Change] = {}
  let names = before.keys() + after.keys() |> unique-by . |> sort
  for name in names {
    let old: fixtures.Entry? = if let Ok(entry) = before.get(name) { entry } else { null }
    let new: fixtures.Entry? = if let Ok(entry) = after.get(name) { entry } else { null }
    result[name] = Change(before: old, after: new) unless same_entry(old, new)
  }

  Ok(result)
}

# The clock reading `invoke` uses: the caller's clock or the monotonic one.
proc reading(clock: Clock?, token: Str) [fs, process, env, time, error] -> Result[Int, Error] {
  if let read = clock { return read(token) }
  time.monotonic()
}

# Nanoseconds left before `deadline`.
proc remaining(deadline: Int) [time, error] -> Result[Int, Error] {
  Ok(deadline - time.monotonic()?)
}

# A poll timeout that covers `nanoseconds`, rounded up to milliseconds.
pure poll_timeout(nanoseconds: Int) -> Duration {
  time.millis(if nanoseconds > 0 { (nanoseconds + 999999) / 1000000 } else { 0 })
}

# One descriptor of a poll.
type PollEntry = {events: List[Str], fd: Int}

# What the output loop collected.
type Pumped = {
  stdout: List[Bytes],
  stderr: List[Bytes],
  head: Bytes,
  stdout_open: Bool,
  stderr_open: Bool,
  timed_out: Bool,
  useful: Bool,
  first_useful: Int?,
  finished: Int?,
}

# The state field of `/proc/PID/stat`, or `Z` when it cannot be read.
proc process_state(pid: Int) [fs, error] -> Str {
  let text = fp"/proc/{pid}/stat".read_text() ?? ""
  let close = text.find(") ") ?? -1
  var last = close
  while close >= 0 {
    let next = text.find(") ", start: last + 1) ?? -1
    break when next < 0
    last = next
  }

  if last < 0 { "Z" } else { text.byte_slice(last + 2, length: 1) }
}

# Read whatever the descriptors have, waiting at most `wait_ns`.
proc pump_once(
  state: Pumped,
  stdout_fd: Int,
  stderr_fd: Int,
  wait_ns: Int,
  prefix: Bytes?,
  measured: Bool,
  started: Int,
  clock: Clock?,
  token: Str,
) [fs, net, process, env, time, error] -> Result[Pumped, Error] {
  var next = state
  var entries: List[PollEntry] = []
  entries += [{fd: stdout_fd, events: ["readable"]}] when next.stdout_open
  entries += [{fd: stderr_fd, events: ["readable"]}] when next.stderr_open
  let ready = unix.poll_fds(entries, timeout: poll_timeout(wait_ns))?
  for item in ready {
    let chunk = unix.read_fd(item.fd, CHUNK_BYTES)?
    if item.fd == stdout_fd {
      if chunk.is_empty() {
        next = {...next, stdout_open: false}
      } else {
        next = {...next, stdout: [@next.stdout, chunk]}
        if let wanted = prefix {
          next = {...next, head: bytes.concat([next.head, chunk])} when next.head.len() < wanted.len()
        }
      }
    } else if chunk.is_empty() {
      next = {...next, stderr_open: false}
    } else {
      next = {...next, stderr: [@next.stderr, chunk]}
    }

    if let wanted = prefix {
      if ! next.useful and next.head.starts_with(wanted) {
        next = {...next, useful: true}
        next = {...next, first_useful: reading(clock, token)? - started} when measured
      }
    }
  }

  Ok(next)
}

# Collect both outputs until they close and the leader exits, or until the
# deadline. The leader is left unreaped.
proc pump(
  child_pid: Int,
  stdout_fd: Int,
  stderr_fd: Int,
  deadline: Int,
  prefix: Bytes?,
  measured: Bool,
  started: Int,
  clock: Clock?,
  token: Str,
) [fs, net, process, env, time, error] -> Result[Pumped, Error] {
  var state = Pumped(
    stdout: [],
    stderr: [],
    head: bytes.from_text(""),
    stdout_open: true,
    stderr_open: true,
    timed_out: false,
    useful: false,
    first_useful: null,
    finished: null,
  )
  var spins = 0
  while true {
    let left = remaining(deadline)?
    if left <= 0 {
      state = {...state, timed_out: true}
      break
    }

    if state.stdout_open or state.stderr_open {
      state = pump_once(state, stdout_fd, stderr_fd, left, prefix, measured, started, clock, token)?
      continue
    }

    # The leader stays unreaped until its group was killed, as Python's pidfd
    # wait kept it; `process.wait_ready` would consume the handle.
    break when process_state(child_pid) == "Z"
    spins += 1
    if spins > 200 { time.sleep(1 * 1ms) }
  }

  if measured { state = {...state, finished: reading(clock, token)?} }
  Ok(state)
}

# Drain the outputs after the group was stopped, for at most five seconds.
proc drain(
  state: Pumped,
  stdout_fd: Int,
  stderr_fd: Int,
) [fs, net, process, env, time, error] -> Result[Pumped, Error] {
  let limit = time.monotonic()? + CLEANUP_SECONDS * 1000000000
  var next = state
  while next.stdout_open or next.stderr_open {
    let left = remaining(limit)?
    return Ok(next) when left <= 0
    next = pump_once(next, stdout_fd, stderr_fd, left, null, false, 0, null, "")?
  }

  Ok(next)
}

# Python's text of a bytes value, for cleanup messages.
pure bytes_repr(data: Bytes) -> Str {
  let text = data.utf8() ?? ""
  "b'" + text.replace("\\", with: "\\\\").replace("'", with: "\\'").replace("\n", with: "\\n") + "'"
}

# The `returncode` Python gives a reaped status.
proc status_code(status: Status) [error] -> Result[Int, Error] {
  return Ok(0 - status.signal_number()?) when status.signaled()
  status.exit_code()
}

# A unique directory name for one invocation's FIFOs.
proc pipes_directory(base: Path) [process, time, error] -> Result[Path, Error] {
  Ok(fp"{base}/.invoke-{process.current_pid()?}-{time.monotonic()?}")
}

## Run `argv` in `cwd` with `environment` added to the inherited one, as the
## leader of its own process group, with no input. Both outputs are captured
## until they close and the leader exits, or for at most `timeout` seconds;
## then the whole group gets `SIGKILL` before the leader is reaped. Measured
## runs time process creation through capture with `clock`, and the first
## time stdout begins with `useful_prefix`. `on_launch` runs right before the
## spawn; `on_cleanup_verified` runs after a failed spawn it followed, and
## after the group was stopped, reaped and its outputs closed, never when that
## cleanup is unresolved. Callbacks receive `callback_token`. The FIFOs live
## in a fresh directory under `pipes`, or under `TMPDIR`, outside `cwd`.
export proc invoke(
  argv: List[Str],
  cwd: Path,
  environment: Map[Str],
  timeout: Float,
  measured = false,
  useful_prefix: Bytes? = null,
  clock: Clock? = null,
  on_launch: Hook? = null,
  on_cleanup_verified: Hook? = null,
  callback_token = "",
  pipes: Path? = null,
) [fs, net, process, env, time, error] -> Result[Observation, Error] {
  if let prefix = useful_prefix {
    guard ! prefix.is_empty() else { fail "useful output prefix must be nonempty bytes" }
  }

  let before = fixtures.snapshot(cwd)?
  let base = pipes ?? fp"{env.get("TMPDIR") ?? "/tmp"}"
  let directory = pipes_directory(base)?
  directory.mkdir()
  defer { let _ = directory.remove() }
  let stdout_path = fp"{directory}/stdout"
  let stderr_path = fp"{directory}/stderr"
  fs.mkfifo(stdout_path, 0o600)
  fs.mkfifo(stderr_path, 0o600)
  let stdout_fd = unix.open_fd(stdout_path, nonblock: true)?
  defer { let _ = unix.close_fd(stdout_fd) }
  let stderr_fd = unix.open_fd(stderr_path, nonblock: true)?
  defer { let _ = unix.close_fd(stderr_fd) }
  # Hold the write ends until the child has its own, so neither reader sees end
  # of file before the child starts.
  let stdout_holder = unix.open_fd(stdout_path, write: true, nonblock: true)?
  let stderr_holder = unix.open_fd(stderr_path, write: true, nonblock: true)?
  var overlay = {key: bytes.from_text(value) for {key, value} in environment}
  let command = process.command_argv(
    argv[0],
    argv,
    cwd:,
    env: overlay,
    stdin: p"/dev/null",
    stdout: stdout_path,
    stderr: stderr_path,
  )
  # The FIFOs stand in for the pipes that Python's `Popen` created inside its
  # timed interval; preparing them first keeps their setup out of the interval.
  let started = if measured { reading(clock, callback_token)? } else { 0 }
  if let hook = on_launch {
    let launched = hook(callback_token)
    if let Err(problem) = launched {
      let _ = unix.close_fd(stdout_holder)
      let _ = unix.close_fd(stderr_holder)
      return Err(problem)
    }
  }

  let deadline = time.monotonic()? + (timeout * 1000000000.0).round()?
  let spawned = spawn command
  let _ = unix.close_fd(stdout_holder)
  let _ = unix.close_fd(stderr_holder)
  guard let child = spawned else {
    let failure = if let Err(problem) = spawned { problem.message } else { "spawn failed" }
    if let hook = on_cleanup_verified {
      if let Err(problem) = hook(callback_token) { fail f"{failure}\ncleanup verification failed: {problem.message}" }
    }

    fail failure
  }
  let pumped = pump(child.pid, stdout_fd, stderr_fd, deadline, useful_prefix, measured, started, clock, callback_token)
  let _ = try { process.kill_group(child.pid, "KILL") }
  let reaped = process.wait_timeout([child], time.seconds(CLEANUP_SECONDS))
  let collected = if let Ok(state) = pumped {
    state
  } else {
    Pumped(
      stdout: [],
      stderr: [],
      head: bytes.from_text(""),
      stdout_open: true,
      stderr_open: true,
      timed_out: false,
      useful: false,
      first_useful: null,
      finished: null,
    )
  }
  let drained = drain(collected, stdout_fd, stderr_fd)
  var status = null
  var unresolved = ""
  match reaped {
    Ok(done) => {
      if done != null {
        status = status_code(done.status)?
      } else {
        unresolved = "the leader was not reaped within 5 seconds"
      }
    }
    Err(problem) => unresolved = problem.message
  }

  let output = drained ?? collected
  if drained is Err(_) or output.stdout_open or output.stderr_open {
    unresolved = if unresolved == "" { "its output stayed open for 5 seconds" } else { unresolved }
  }

  let stdout = bytes.concat(output.stdout)
  let stderr = bytes.concat(output.stderr)
  if let Err(primary) = pumped {
    guard unresolved == "" else { fail f"{primary.message}\nprocess-group cleanup unresolved: {unresolved}" }
    if let hook = on_cleanup_verified { hook(callback_token) }
    return Err(primary)
  }

  if unresolved != "" {
    return Err(
      InvokeError.CleanupUnresolved(
        message: f"process-group cleanup unresolved for {child.pid}; status={shown(status)}; stdout={bytes_repr(stdout)}; stderr={bytes_repr(stderr)} ({unresolved})",
        child_status: status,
      ),
    )
  }

  if let hook = on_cleanup_verified { hook(callback_token) }
  let state = collected
  let wall = if let finished = state.finished { finished - started } else { null }
  let effects = changes(before, fixtures.snapshot(cwd)?)?
  Ok(
    Observation(
      wall_ns: if measured {
        wall
      } else {
        null
      },
      first_useful_stdout_ns: state.first_useful,
      useful_stdout_observed: state.useful,
      useful_stdout_prefix_bytes: if let prefix = useful_prefix {
        prefix.len()
      } else {
        null
      },
      cpu_ns: null,
      max_rss_bytes: null,
      resource_scope: null,
      status:,
      timed_out: state.timed_out,
      stdout_base64: stdout.base64(),
      stderr_base64: stderr.base64(),
      stdout_bytes: stdout.len(),
      stderr_bytes: stderr.len(),
      effects:,
    ),
  )
}

## Whether an observation shows exactly the expected stdout, nothing on
## stderr, status zero, no timeout and no effects.
export pure equivalent(observation: Observation, expected: Bytes) -> Result[Bool, Error] {
  Ok(
    fixtures.matches_expected(
      status: observation.status,
      stdout: observation.stdout_base64.base64_decode()?,
      stderr: observation.stderr_base64.base64_decode()?,
      timed_out: observation.timed_out,
      effects: ! observation.effects.is_empty(),
      expected:,
    ),
  )
}

# The pinned record of `versions.lock.json` in `here`.
proc lock_of(here: Path) [fs, error] -> Result[Map[Any], Error] {
  json.decode(fp"{here}/versions.lock.json".read_text()?)?.require()
}

## Check `root` against the pinned manifest hash and the manifest against the
## tree; returns the manifest hash.
export proc validate_fixtures(root: Path, here: Path) [fs, error] -> Result[Str, Error] {
  let pinned = (lock_of(here)?.get("fixtures_sha256") ?? null).require(Str)?
  let manifest_path = fp"{root}/manifest.json"
  guard fixtures.digest(manifest_path)? == pinned else { fail "fixture manifest differs from the pinned workload" }
  let manifest = json.decode(manifest_path.read_text()?)?
  let actual = fixtures.snapshot(root)?.remove("manifest.json")
  guard json.encode(actual)? == json.encode(manifest)? else {
    fail "fixture bytes, modes, entries, or symlink targets differ from manifest"
  }
  fixtures.digest(manifest_path)
}

## Bun measurement requires parity for all five workloads.
export pure validate_measure_workloads(bun: Path?, measure: Bool, workloads: List[Str]?) -> Result[Unit, Error] {
  if let selected = workloads {
    let distinct = selected |> unique-by . |> sort
    if bun != null and measure and ! selected.is_empty() and distinct != (WORKLOADS |> sort) {
      fail "Bun measurement requires parity for all workloads"
    }
  }

  Ok()
}

# Whether `name` is an executable regular file.
proc executable_file(name: Path) [fs, error] -> Bool {
  if let Ok(info) = fs.stat(name) {
    info.kind == "file" and info.mode % 512 / 64 % 2 == 1
  } else {
    false
  }
}

## The selected comparators. A Bun executable must match its digest, and a
## cohort that includes Bun must include XSH.
export proc selected_tools(
  bun: Path?,
  bun_sha256: Str?,
  requested: List[Str]? = null,
) [fs, error] -> Result[List[Str], Error] {
  let bun_missing = bun == null
  let digest_missing = bun_sha256 == null
  guard bun_missing == digest_missing else { fail "--bun and --bun-sha256 must be supplied together" }
  let available = if bun != null { [@TOOLS, "bun"] } else { TOOLS }
  if let program = bun {
    let expected = bun_sha256 ?? ""
    let hex = rx"^[0-9a-f]{64}$"
    guard hex.matches(expected) and executable_file(program) else { fail "Bun executable or digest is invalid" }
    guard fixtures.digest(program)? == expected else { fail "Bun executable digest differs from --bun-sha256" }
  }

  guard let chosen = requested else { return Ok(available) }
  guard (chosen |> unique-by . |> count()) == chosen.len() else { fail "a comparator was repeated" }
  guard [tool for tool in chosen if tool not in available].is_empty() else { fail "selected comparator is unavailable" }
  if bun != null and ! ("xsh" in chosen and "bun" in chosen) { fail "Bun comparison requires XSH and Bun" }
  Ok(chosen)
}

# Whether `text` holds `version` with no digit or dot on either side.
pure mentions_version(text: Str, version: Str) -> Bool {
  var start = 0
  while true {
    guard let index = text.find(version, start:) else { return false }
    let before = if index == 0 { 0 } else { text.byte_at(index - 1) ?? 0 }
    let after = text.byte_at(index + version.byte_len()) ?? 0
    let bounded = ! (before == 46 or (before >= 48 and before <= 57)) and ! (after == 46 or (after >= 48 and after <= 57))
    return true when bounded
    start = index + 1
  }

  false
}

## The executable, digest and version of each selected tool.
export proc identities(
  xsh: Path,
  lock: Map[Any],
  source_commit: Str,
  tools = TOOLS,
  bun: Path? = null,
) [fs, process, error] -> Result[Map[Any], Error] {
  let pinned = (lock.get("versions") ?? null).require(Map[Any])?
  var result: Map[Any] = {}
  for tool in tools {
    let binary = if tool == "xsh" {
      xsh
    } else if tool == "bun" {
      bun ?? p"/missing-bun"
    } else {
      fp"{BINARIES.get(tool)?}"
    }
    let flag = if tool == "elvish" { "-version" } else { "--version" }
    var version = null
    if tool in ["bash", "python", "nushell", "ysh", "elvish", "bun"] {
      let program = binary.display()
      let printed = run.text --timeout=15s $program $flag
      version = printed.trim()
    }

    if tool != "bun" {
      if let text = version {
        let wanted = (pinned.get(tool) ?? null).require(Str)?
        guard text == "" or mentions_version(text, wanted) else { fail f"{tool} version differs from lock: {text}" }
      }
    }

    let source_version: Any = if tool == "xsh" {
      source_commit
    } else if tool == "bun" {
      version
    } else {
      pinned.get(tool) ?? null
    }
    let identity: Map[Any] = {
      executable: binary.display(),
      resolved_executable: binary.resolve()?.display(),
      sha256: fixtures.digest(binary)?,
      version_output: version,
      source_version: source_version,
    }
    result[tool] = identity
  }

  Ok(result)
}

# The observation as a report map.
pure observation_map(observation: Observation) -> Result[Map[Any], Error] {
  var effects: Map[Any] = {}
  for {key, value} in observation.effects {
    let item: Map[Any] = {before: value.before, after: value.after}
    effects[key] = item
  }

  let result: Map[Any] = {
    wall_ns: observation.wall_ns,
    first_useful_stdout_ns: observation.first_useful_stdout_ns,
    useful_stdout_observed: observation.useful_stdout_observed,
    useful_stdout_prefix_bytes: observation.useful_stdout_prefix_bytes,
    cpu_ns: observation.cpu_ns,
    max_rss_bytes: observation.max_rss_bytes,
    resource_scope: observation.resource_scope,
    status: observation.status,
    timed_out: observation.timed_out,
    stdout_base64: observation.stdout_base64,
    stderr_base64: observation.stderr_base64,
    stdout_bytes: observation.stdout_bytes,
    stderr_bytes: observation.stderr_bytes,
    effects: effects,
  }
  Ok(result)
}

# The report as one JSON value.
pure report_value(report: Report) -> Map[Any] {
  var value = report.head
  value["parity"] = report.parity
  value["samples"] = report.samples
  value["rss_samples"] = report.rss_samples
  value["summary"] = report.summary
  if let method = report.method { value["method"] = method }
  value["complete"] = true when report.complete
  value
}

## Write `report` to the session's output, as Python's
## `json.dumps(indent=2, sort_keys=True)` writes it.
export proc write_report(session: Session, report: Report) [fs, error] -> Result[Unit, Error] {
  if let output = session.output { output.write(json.encode(report_value(report), pretty: true)? + "\n") }
  Ok()
}

# Read the peak RSS that `/usr/bin/time` wrote, then remove its report; the
# token names the report and the file that keeps the peak.
proc collect_peak(token: Str) [fs, process, env, time, error] {
  let parts = token.split("\t")
  let report = fp"{parts[0]}"
  defer { let _ = report.remove() }
  let kib = report.read_text()?.trim() as Int
  fp"{parts[1]}".write(f"{kib * 1024}")
  Ok()
}

## Run one tool and workload and judge it against the expected output; with
## `rss`, under `/usr/bin/time`, which reports the child's peak RSS.
export proc record(
  session: Session,
  tool: Str,
  workload: Str,
  measured: Bool,
  rss: Bool,
) [fs, net, process, env, time, error, io] -> Result[Map[Any], Error] {
  let key = f"{tool}/{workload}"
  let directory = session.directories.get(key)?
  let argv = argv_for(tool, workload, session.fixtures, session.xsh, session.options.bun, session.here)?
  let report_path = fp"{directory}/tmp/rss-kib"
  let peak_path = fp"{session.scratch}/.rss-{tool}-{workload}"
  let command = if rss { ["/usr/bin/time", "-f", "%M", "-o", report_path.display(), @argv] } else { argv }
  let expected = session.expected.get(workload)?
  let prefix_length = (expected.find(bytes.from_text("\n")) ?? expected.len() - 1) + 1
  let prefix = expected.slice(0, prefix_length)
  let environment = session.environments.get(key)?
  let token = f"{report_path}\t{peak_path}"
  let observed = if rss {
    invoke(
      command,
      directory,
      environment,
      session.timeout,
      measured:,
      useful_prefix: prefix,
      on_cleanup_verified: collect_peak,
      callback_token: token,
      pipes: session.scratch,
    )?
  } else {
    invoke(
      command,
      directory,
      environment,
      session.timeout,
      measured:,
      useful_prefix: prefix,
      callback_token: token,
      pipes: session.scratch,
    )?
  }
  var observation = observation_map(observed)?
  if rss {
    observation["max_rss_bytes"] = peak_path.read_text()?.parse_int()?
    observation["resource_scope"] = "time_wait4_child_peak"
    let _ = peak_path.remove()
  }

  let equal = equivalent(observed, expected)?
  observation["tool"] = tool
  observation["workload"] = workload
  observation["argv"] = command
  observation["equal"] = equal
  observation["failure_count"] = if equal { 0 } else { 1 }
  Ok(observation)
}

## Measure peak RSS in three dedicated fresh processes per tool and workload,
## and add their median and range to the summary.
export proc collect_rss(
  session: Session,
  tools: List[Str],
  workloads: List[Str],
  report: Report,
  recorder: Recorder,
) [fs, net, process, env, time, error, io] -> Result[Report, Error] {
  var current = report
  for workload in workloads {
    for sample_index in range(3) {
      for tool in order_for(0, sample_index, tools) {
        var observation = recorder(session, tool, workload, false, true)?
        observation["sample"] = sample_index
        let equal = (observation.get("equal") ?? false).require(Bool)?
        let peak = observation.get("max_rss_bytes") ?? null
        if ! equal or peak == null {
          current = {...current, rss_samples: current.rss_samples + [observation]}
          write_report(session, current)
          fail f"RSS parity failed: {tool}/{workload}"
        }

        current = {...current, rss_samples: current.rss_samples + [observation.remove("stdout_base64")]}
      }

      write_report(session, current)
    }
  }

  var method = current.method ?? {}
  method["rss"] = "three dedicated fresh processes per tool and workload; /usr/bin/time child wait4 peak; not aggregate process-tree RSS"
  current = {...current, method: method}
  var summary = current.summary
  for workload in workloads {
    for tool in tools {
      let values: List[Int] = collect {
        for sample in current.rss_samples {
          let row = sample.require(Map[Any])?
          continue unless (row.get("tool") ?? null) == tool and (row.get("workload") ?? null) == workload
          yield (row.get("max_rss_bytes") ?? null).require(Int)?
        }
      }
      let ordered = values |> sort
      var entry = summary.get(f"{tool}/{workload}") ?? {}
      entry["rss_median_bytes"] = median_of_ints(values)?
      entry["rss_range_bytes"] = [ordered[0], ordered[-1]]
      summary[f"{tool}/{workload}"] = entry
    }
  }

  Ok({...current, summary: summary})
}

# Fail unless `reference` is an immutable image reference or ID.
pure immutable_reference(reference: Str) -> Result[Bool, Error] {
  Ok(regex.compile(IMMUTABLE_REFERENCE)?.matches(reference))
}

# The digests of the workload scripts, keyed by their path in the suite.
proc script_digests(here: Path) [fs, error] -> Result[Map[Any], Error] {
  var result: Map[Any] = {}
  for folder in ["xsh", "posix", "nushell", "ysh", "elvish", "python", "bun"] {
    let entries = fs.children(fp"{here}/{folder}")? |> where .kind == "file" |> sort-by .name
    for entry in entries { result[f"{folder}/{entry.name}"] = fixtures.digest(entry.path)? }
  }

  Ok(result)
}

# Python's `platform.platform()` without its C library suffix.
proc platform_text() [env, error] -> Result[Str, Error] {
  let machine = system.uname()?
  Ok(f"{machine.sysname}-{machine.release}-{machine.machine}")
}

# The target triple of a machine name.
pure target_of(machine: Str) -> Result[Str, Error] {
  match machine {
    "x86_64" => Ok("x86_64-unknown-linux-musl")
    "aarch64" => Ok("aarch64-unknown-linux-musl")
    else => fail f"unsupported machine: {machine}"
  }
}

# The architecture name of a machine name.
pure architecture_of(machine: Str) -> Result[Str, Error] {
  match machine {
    "x86_64" => Ok("amd64")
    "aarch64" => Ok("arm64")
    else => fail f"unsupported machine: {machine}"
  }
}

## Run the parity checks and, with `--measure`, the timed and RSS samples,
## inside the comparator image. Returns the closing line.
export proc inside(options: Options, here: Path) [fs, net, process, env, time, error, io] -> Result[Str, Error] {
  guard fs.stat(p"/.dockerenv") is Ok(_) and options.image_id != null and options.base_image != null else {
    fail "workloads must run inside the explicitly identified test image overlay"
  }
  validate_measure_workloads(options.bun, options.measure, options.workload)
  let workloads = options.workload ?? WORKLOADS
  let lock = lock_of(here)?
  let machine = system.uname()?.machine
  let architecture = architecture_of(machine)?
  let bases = (lock.get("base_images") ?? null).require(Map[Any])?
  if let Ok(pinned) = bases.get(architecture) {
    guard options.base_image == pinned.require(Str)? else {
      fail "comparator image parent differs from the committed architecture pin"
    }
  }

  guard fixtures.digest(fp"{here}/versions.lock.json")? == fixtures.digest(
    p"/opt/comparators/source/versions.lock.json",
  )? else {
    fail "comparator image was prepared with a different version lock"
  }
  guard fixtures.digest(fp"{here}/sources.lock.json")? == fixtures.digest(p"/opt/comparators/source/sources.lock.json")? else {
    fail "comparator image was prepared with a different source lock"
  }
  let cpu_id = (options.cpuset_cpus ?? "") as Int
  let resources = validate_container_resources(
    cpu_id,
    options.memory_bytes,
    process.affinity()? |> sort,
    cgroup_memory_limit()?,
    cgroup_memory_swap_limit()?,
  )?
  guard let fixture_root = options.fixtures else { fail "supply --fixtures" }
  guard let scratch = options.scratch else { fail "supply --scratch" }
  guard let xsh = options.xsh else { fail "supply --xsh" }
  let fixture_hash = validate_fixtures(fixture_root, here)?
  scratch.mkdir()
  defer { let _ = scratch.remove() }
  let tools = selected_tools(options.bun, options.bun_sha256, requested: options.tool)?
  let tool_identities = identities(xsh, lock, options.source_commit, tools:, bun: options.bun)?
  var helpers = {
    helper: fixtures.digest(fp"{helper}")?
    for helper in [
      "/usr/bin/printf",
      "/usr/bin/awk",
      "/usr/bin/find",
      "/usr/bin/sort",
      "/usr/bin/python3",
      "/usr/bin/time",
      "/bin/rm",
    ]
  }
  let host_cpus = [text as Int for text in (options.host_cpus_allowed ?? "").split(",")]
  let clock: Map[Any] = {
    adjustable: false,
    implementation: "clock_gettime(CLOCK_MONOTONIC)",
    monotonic: true,
    resolution: 1e-09,
  }
  let resource_record: Map[Any] = {
    host_allowed_cpus: host_cpus,
    cpuset_cpus: resources.cpuset_cpus,
    affinity_cpus: resources.affinity_cpus,
    memory_limit_bytes: resources.memory_limit_bytes,
    memory_swap_limit_bytes: resources.memory_swap_limit_bytes,
    memory_swap_max_bytes: resources.memory_swap_max_bytes,
  }
  var head: Map[Any] = {
    schema: 1,
    mode: if options.measure { "measure" } else { "parity" },
    source_commit: options.source_commit,
    source_dirty: options.source_dirty,
    image_id: options.image_id,
    base_image: options.base_image,
    platform: platform_text()?,
    machine: machine,
    target: target_of(machine)?,
    cpuinfo: p"/proc/cpuinfo".read_text()?,
    clock: clock,
    resources: resource_record,
    fixtures_sha256: fixture_hash,
    lock_sha256: fixtures.digest(fp"{here}/versions.lock.json")?,
    sources_lock_sha256: fixtures.digest(fp"{here}/sources.lock.json")?,
    harness_sha256: fixtures.digest(fp"{here}/runner.xsh")?,
    harness_entry_sha256: fixtures.digest(fp"{here}/run.xsh")?,
    fixture_generator_sha256: fixtures.digest(fp"{here}/fixtures.xsh")?,
    tools: tool_identities,
    scripts: script_digests(here)?,
    external_helpers: helpers,
  }
  var directories: Map[Path] = {}
  var environments: Map[Map[Str]] = {}
  for tool in tools {
    for workload in workloads {
      let key = f"{tool}/{workload}"
      let directory = fp"{scratch}/{tool}-{workload}"
      guard fs.stat(directory, follow_symlinks: false) is Err(_) else { fail f"[Errno 17] File exists: '{directory}'" }
      directory.mkdir()
      for name in ["home", "tmp", "config", "cache", "data"] { fp"{directory}/{name}".mkdir() }
      directories[key] = directory
      environments[key] = {
        PATH: "/opt/comparators/bin:/usr/local/bin:/usr/bin:/bin",
        LC_ALL: "C",
        LANG: "C",
        TZ: "UTC",
        HOME: fp"{directory}/home".display(),
        TMPDIR: fp"{directory}/tmp".display(),
        XDG_CONFIG_HOME: fp"{directory}/config".display(),
        XDG_CACHE_HOME: fp"{directory}/cache".display(),
        XDG_DATA_HOME: fp"{directory}/data".display(),
        PYTHONDONTWRITEBYTECODE: "1",
        NO_COLOR: "1",
      }
    }
  }

  var environment_record = {key: value for {key, value} in environments}
  head["environment"] = environment_record
  var expected = {workload: fp"{fixture_root}/expected/{workload}".read_bytes()? for workload in workloads}
  let session = Session(
    here:,
    options:,
    fixtures: fixture_root,
    scratch:,
    output: options.output,
    xsh:,
    timeout: options.timeout,
    directories:,
    environments:,
    expected:,
  )
  var report = Report(head:, parity: [], samples: [], rss_samples: [], summary: {}, method: null, complete: false)
  let output_name = (options.output ?? p"report.json").display()
  for workload in workloads {
    for tool in tools {
      let observation = record(session, tool, workload, false, false)?
      report = {...report, parity: report.parity + [observation]}
      write_report(session, report)
      guard (observation.get("equal") ?? false).require(Bool) else {
        fail f"observable parity failed: {tool}/{workload}; see {output_name}"
      }
    }
  }

  let samples_per_round = options.samples ?? 30
  let method: Map[Any] = {
    rounds: options.rounds,
    samples_per_tool_per_round: samples_per_round,
    startup_samples_per_tool_per_round: options.samples ?? 60,
    filesystem: "warm",
    process: "fresh",
    timing: "serialized wall clock including process creation, script loading/checking, helpers, stdout/stderr capture",
    first_useful_stdout: "first complete expected stdout line observed on the host pipe; not first byte",
    order: "cyclic rotation with alternating reversal; offsets include round index",
    warmups_per_tool_workload: 1,
  }
  report = {...report, method: method}
  var timings: List[Timing] = []
  if options.measure {
    for workload in workloads {
      for tool in tools {
        let warmup = record(session, tool, workload, false, false)?
        guard (warmup.get("equal") ?? false).require(Bool) else { fail f"warmup parity failed: {tool}/{workload}" }
      }

      for round_index in range(options.rounds) {
        let count = options.samples ?? (if workload == "startup" { 60 } else { 30 })
        for sample_index in range(count) {
          let order = order_for(round_index, sample_index, tools)
          for position in range(order.len()) {
            let tool = order[position]
            var observation = record(session, tool, workload, true, false)?
            observation["round"] = round_index
            observation["sample"] = sample_index
            observation["position"] = position
            observation["order"] = order
            let stdout = (observation.get("stdout_base64") ?? null).require(Str)?.base64_decode()?
            observation["stdout_sha256"] = hash.sha256(stdout).hex()
            let equal = (observation.get("equal") ?? false).require(Bool)?
            let wall = (observation.get("wall_ns") ?? null).require(Int)?
            timings += [Timing(tool:, workload:, round: round_index, wall_ns: wall)]
            if equal {
              report = {...report, samples: report.samples + [observation.remove("stdout_base64")]}
            } else {
              report = {...report, samples: report.samples + [observation]}
              write_report(session, report)
              fail f"sample parity failed: {tool}/{workload}"
            }
          }

          write_report(session, report)
        }
      }

      var summary = report.summary
      for tool in tools { summary[f"{tool}/{workload}"] = summarize_samples(timings, tool, workload)? }
      report = {...report, summary: summary}
    }

    report = collect_rss(session, tools, workloads, report, record)?
  }

  guard validate_fixtures(fixture_root, here)? == fixture_hash else { fail "fixtures changed during the run" }
  report = {...report, complete: true}
  write_report(session, report)
  Ok(f"{report.parity.len()} parity checks passed; {report.samples.len()} timing samples")
}

# Python's `Path.resolve()` that tolerates a missing tail.
proc resolved(name: Path) [fs, error] -> Result[Path, Error] {
  let absolute = if name.starts_with(p"/") { name } else { fp"{fs.cwd()?}/{name}" }
  if let Ok(real) = absolute.resolve() { return Ok(real) }
  let parent = absolute.parent()
  return Ok(absolute.normalize()) when parent.display() == absolute.display()
  Ok(fp"{resolved(parent)?}/{absolute.name()}")
}

# Whether `name` is `/tmp` or below it.
proc under_tmp(name: Path) [fs, error] -> Result[Bool, Error] {
  let real = resolved(name)?
  let text = real.display()
  Ok(text == "/tmp" or text.starts_with("/tmp/"))
}

## Start the comparator image once, pinned to the first allowed CPU, with the
## suite, XSH, fixtures and optional Bun read-only, and run `run.xsh
## --inside` in it with the mounted XSH. Scratch is removed afterwards.
export proc host(options: Options, here: Path) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  guard let image = options.image else { fail "supply --image, --xsh, --fixtures, --output, and --scratch" }
  guard let xsh = options.xsh else { fail "supply --image, --xsh, --fixtures, --output, and --scratch" }
  guard let fixture_root = options.fixtures else { fail "supply --image, --xsh, --fixtures, --output, and --scratch" }
  guard let output = options.output else { fail "supply --image, --xsh, --fixtures, --output, and --scratch" }
  guard let scratch = options.scratch else { fail "supply --image, --xsh, --fixtures, --output, and --scratch" }
  for name in [output, scratch] {
    guard ! under_tmp(name) else { fail "results and scratch must live on disk outside /tmp" }
  }

  let _ = selected_tools(options.bun, options.bun_sha256, requested: options.tool)?
  validate_measure_workloads(options.bun, options.measure, options.workload)
  let porcelain = cd (here) { run.text git status --porcelain }?
  let source_dirty = if porcelain.trim() == "" { "clean" } else { "dirty" }
  let inspection = run.text docker image inspect $image
  let image_info = json.decode(inspection)?.require(List[Map[Any]])?[0]
  let image_id = (image_info.get("Id") ?? null).require(Str)?
  let config = (image_info.get("Config") ?? null).require(Map[Any]?)? ?? {}
  let labels = (config.get("Labels") ?? null).require(Map[Any]?)? ?? {}
  let base_image = (labels.get("org.xsh.comparative.base") ?? null).require(Str?)? ?? ""
  guard immutable_reference(base_image) else {
    fail "image must be a prepared overlay of the immutable Dockerfile.test image"
  }
  let available_cpus = host_allowed_cpus()?
  guard ! available_cpus.is_empty() else { fail "the benchmark host has no allowed CPUs" }
  let cpu_id = available_cpus[0]
  output.parent().mkdir()
  guard fs.stat(scratch, follow_symlinks: false) is Err(_) else { fail f"[Errno 17] File exists: '{scratch}'" }
  scratch.mkdir()
  defer { let _ = scratch.remove() }
  let identity = unix.id()?
  let architecture = (image_info.get("Architecture") ?? null).require(Str)?
  let suite = resolved(here)?
  var command: NonEmpty[Str] = [
    "docker",
    "run",
    "--rm",
    "--init",
    "--network",
    "none",
    "--read-only",
    "--platform",
    f"linux/{architecture}",
    "--cpuset-cpus",
    f"{cpu_id}",
    "--memory",
    f"{MEMORY_LIMIT_BYTES}",
    "--memory-swap",
    f"{MEMORY_LIMIT_BYTES}",
    "--user",
    f"{identity.uid}:{identity.gid}",
    "-v",
    f"{suite}:/suite:ro",
    "-v",
    f"{resolved(xsh)?}:/bench/xsh:ro",
    "-v",
    f"{resolved(fixture_root)?}:/fixtures:ro",
    "-v",
    f"{resolved(output.parent())?}:/results",
    "-v",
    f"{resolved(scratch)?}:/scratch",
    "-w",
    "/suite",
  ]
  if let program = options.bun { command += ["-v", f"{resolved(program)?}:/bench/bun:ro"] }
  command += [
    image_id,
    "/bench/xsh",
    "/suite/run.xsh",
    "--",
    "--inside",
    "--xsh",
    "/bench/xsh",
    "--fixtures",
    "/fixtures",
    "--output",
    f"/results/{output.name()}",
    "--scratch",
    "/scratch/run",
    "--image-id",
    image_id,
    "--base-image",
    base_image,
    "--source-commit",
    options.source_commit,
    "--timeout",
    f"{options.timeout}",
    "--cpuset-cpus",
    f"{cpu_id}",
    "--host-cpus-allowed",
    [f"{allowed}" for allowed in available_cpus].join(","),
    "--memory-bytes",
    f"{MEMORY_LIMIT_BYTES}",
  ]
  command += ["--rounds", f"{options.rounds}", "--source-dirty", source_dirty]
  if options.bun != null { command += ["--bun", "/bench/bun", "--bun-sha256", options.bun_sha256 ?? ""] }
  for tool in options.tool ?? [] { command += ["--tool", tool] }
  if let samples = options.samples { command += ["--samples", f"{samples}"] }
  for workload in options.workload ?? [] { command += ["--workload", workload] }
  command += ["--measure"] when options.measure
  run @command
  Ok()
}

## The usage text of `run.xsh`, as `argparse` wraps it.
export pure usage() -> Str {
  [
    "usage: run.xsh [-h] [--image IMAGE] [--xsh XSH] [--bun BUN]",
    "               [--bun-sha256 BUN_SHA256]",
    "               [--tool {xsh,dash,bash,nushell,ysh,elvish,python,bun}]",
    "               [--fixtures FIXTURES] [--output OUTPUT] [--scratch SCRATCH]",
    "               --source-commit SOURCE_COMMIT [--measure]",
    "               [--workload {startup,spawn,pipeline,directory,json}]",
    "               [--rounds ROUNDS] [--samples SAMPLES]",
    "               [--source-dirty SOURCE_DIRTY] [--timeout TIMEOUT]",
  ].join("\n") + "\n"
}

# The `--help` text of `run.xsh`.
pure help() -> Str {
  usage() + "\n" + DESCRIPTION + "\n\n" + [
    "options:",
    "  -h, --help            show this help message and exit",
    "  --image IMAGE",
    "  --xsh XSH",
    "  --bun BUN             include this Bun executable in the comparison",
    "  --bun-sha256 BUN_SHA256",
    "                        expected SHA-256 of the selected Bun executable",
    "  --tool {xsh,dash,bash,nushell,ysh,elvish,python,bun}",
    "                        select a comparator; repeat to select more",
    "  --fixtures FIXTURES",
    "  --output OUTPUT",
    "  --scratch SCRATCH",
    "  --source-commit SOURCE_COMMIT",
    "  --measure",
    "  --workload {startup,spawn,pipeline,directory,json}",
    "  --rounds ROUNDS",
    "  --samples SAMPLES",
    "  --source-dirty SOURCE_DIRTY",
    "  --timeout TIMEOUT",
  ].join("\n") + "\n"
}

# The specs of the `run.xsh` options.
pure specs() -> List[arguments.Spec] {
  [
    arguments.value("--image"),
    arguments.value("--xsh"),
    arguments.value("--bun"),
    arguments.value("--bun-sha256"),
    arguments.repeated("--tool", choices: [@TOOLS, "bun"]),
    arguments.value("--fixtures"),
    arguments.value("--output"),
    arguments.value("--scratch"),
    arguments.value("--source-commit", required: true),
    arguments.flag("--measure"),
    arguments.repeated("--workload", choices: WORKLOADS),
    arguments.value("--rounds", value_type: "int"),
    arguments.value("--samples", value_type: "int"),
    arguments.value("--source-dirty"),
    arguments.value("--timeout", value_type: "float"),
    arguments.flag("--inside"),
    arguments.value("--image-id"),
    arguments.value("--base-image"),
    arguments.value("--cpuset-cpus"),
    arguments.value("--host-cpus-allowed"),
    arguments.value("--memory-bytes", value_type: "int"),
  ]
}

# A text option, or null.
pure text_option(values: Map[Str], name: Str) -> Str? {
  if let Ok(text) = values.get(name) { text } else { null }
}

# A path option, or null.
pure path_option(values: Map[Str], name: Str) -> Path? {
  if let Ok(text) = values.get(name) { fp"{text}" } else { null }
}

# An integer option, or null.
pure int_option(values: Map[Str], name: Str) -> Result[Int?, Error] {
  if let Ok(text) = values.get(name) { Ok(text.trim() as Int) } else { Ok(null) }
}

## The options of a parsed command line.
export pure options_of(parsed: arguments.Parsed) -> Result[Options, Error] {
  let values = parsed.values
  Ok(
    Options(
      image: text_option(values, "--image"),
      xsh: path_option(values, "--xsh"),
      bun: path_option(values, "--bun"),
      bun_sha256: text_option(values, "--bun-sha256"),
      tool: if let Ok(list) = parsed.lists.get("--tool") {
        list
      } else {
        null
      },
      fixtures: path_option(values, "--fixtures"),
      output: path_option(values, "--output"),
      scratch: path_option(values, "--scratch"),
      source_commit: values.get("--source-commit") ?? "",
      measure: "--measure" in parsed.flags,
      workload: if let Ok(list) = parsed.lists.get("--workload") {
        list
      } else {
        null
      },
      rounds: int_option(values, "--rounds")? ?? 3,
      samples: int_option(values, "--samples")?,
      source_dirty: values.get("--source-dirty") ?? "unknown",
      timeout: (values.get("--timeout") ?? "60").trim() as Float,
      inside: "--inside" in parsed.flags,
      image_id: text_option(values, "--image-id"),
      base_image: text_option(values, "--base-image"),
      cpuset_cpus: text_option(values, "--cpuset-cpus"),
      host_cpus_allowed: text_option(values, "--host-cpus-allowed"),
      memory_bytes: int_option(values, "--memory-bytes")?,
    ),
  )
}

## Run `run.xsh` with `argv` from the suite directory `here`; returns the exit
## status: 0 on success, 2 for a refused command line, 1 for a failure.
export proc run_main(argv: List[Str], here: Path) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let parsed = arguments.parse(argv, specs(), [], "run.xsh", usage(), help())
  guard let found = parsed.options else { return Ok(parsed.status) }
  let options = options_of(found)?
  if options.rounds < 1 or (options.samples ?? 1) < 1 {
    arguments.refuse("run.xsh", usage(), "rounds and samples must be positive")
    return Ok(2)
  }

  let outcome = if options.inside {
    inside(options, here)
  } else {
    try {
      host(options, here)
      ""
    }
  }
  match outcome {
    Ok(line) => {
      print $line when line != ""
      Ok(0)
    }
    Err(failure) => {
      io.write_stderr(f"run.xsh: error: {failure.message}\n")
      Ok(1)
    }
  }
}
