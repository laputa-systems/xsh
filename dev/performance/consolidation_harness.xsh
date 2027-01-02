##! The comparative runner of the consolidation workloads: it checks that every
##! comparator produces the expected observable result, then measures fresh
##! processes inside one pinned container image.
##!
##! `dev/performance/consolidation-run.xsh` is the command-line entry. On the
##! host it validates the request and starts the container, which runs the same
##! entry again with `--inside` and the `xsh` under test; inside, it launches
##! each comparator of each workload in its own process group, with a fixed
##! environment, a deadline and an empty standard input, captures both outputs
##! and compares them with the expected output. This is the XSH port of
##! `bench/consolidation/run.py`; the report it writes has the same fields.
##!
##! A child runs with the environment of this process overlaid by the one it is
##! given, so the container starts the runner with exactly the variables that
##! every comparator shares. Timed samples record child wait CPU and raw
##! wait RSS, which on Linux can include the launcher's high-water mark.
##! Dedicated RSS runs keep their lighter `/usr/bin/time` launcher.
##!
##! The module imports only siblings, because the container mounts this
##! directory and nothing else of the checkout's tools.

use cli_options as options
use consolidation_environment as clean
use consolidation_fixtures as fixtures

## The workloads, in the order they run.
export const WORKLOADS = ["startup", "spawn", "pipeline", "directory", "json"]

## The comparators the image carries, in the order they run; Bun joins them
## when its executable is selected.
export const TOOLS = ["xsh", "dash", "bash", "nushell", "ysh", "elvish", "python"]

## The memory limit of the benchmark container.
export const MEMORY_LIMIT_BYTES = 4294967296

# How long a killed group has to release its output pipes and its leader.
const CLEANUP_WAIT_NS = 5000000000

# The `kill(2)` errnos that matter to group cleanup: no such process and not
# permitted.
const ESRCH = 3
const EPERM = 1

# The most one read takes from a pipe.
const READ_CHUNK = 65536

const HEX_DIGITS = "0123456789abcdef"

# Where the container mounts the workload scripts.
const CONTAINER_SUITE = "/suite"

# The helpers whose hashes the report records.
const EXTERNAL_HELPERS = [
  "/usr/bin/printf",
  "/usr/bin/awk",
  "/usr/bin/find",
  "/usr/bin/sort",
  "/usr/bin/python3",
  "/usr/bin/time",
  "/bin/rm",
]

## The program name of the usage text.
export const PROGRAM = "consolidation-run.xsh"

## The usage line of the command.
export const USAGE = "usage: consolidation-run.xsh [-h] [--image IMAGE] [--xsh XSH] [--bun BUN]\n                             [--bun-sha256 BUN_SHA256]\n                             [--tool {xsh,dash,bash,nushell,ysh,elvish,python,bun}]\n                             [--fixtures FIXTURES] [--output OUTPUT]\n                             [--scratch SCRATCH] --source-commit SOURCE_COMMIT\n                             [--measure]\n                             [--workload {startup,spawn,pipeline,directory,json}]\n                             [--rounds ROUNDS] [--samples SAMPLES]\n                             [--source-dirty SOURCE_DIRTY] [--timeout TIMEOUT]\n"

## The help text of the command.
export const HELP = "usage: consolidation-run.xsh [-h] [--image IMAGE] [--xsh XSH] [--bun BUN]\n                             [--bun-sha256 BUN_SHA256]\n                             [--tool {xsh,dash,bash,nushell,ysh,elvish,python,bun}]\n                             [--fixtures FIXTURES] [--output OUTPUT]\n                             [--scratch SCRATCH] --source-commit SOURCE_COMMIT\n                             [--measure]\n                             [--workload {startup,spawn,pipeline,directory,json}]\n                             [--rounds ROUNDS] [--samples SAMPLES]\n                             [--source-dirty SOURCE_DIRTY] [--timeout TIMEOUT]\n\nCheck observable parity, then measure fresh processes in one pinned image.\n\noptions:\n  -h, --help            show this help message and exit\n  --image IMAGE\n  --xsh XSH\n  --bun BUN             include this Bun executable in the comparison\n  --bun-sha256 BUN_SHA256\n                        expected SHA-256 of the selected Bun executable\n  --tool {xsh,dash,bash,nushell,ysh,elvish,python,bun}\n                        select a comparator; repeat to select more\n  --fixtures FIXTURES\n  --output OUTPUT\n  --scratch SCRATCH\n  --source-commit SOURCE_COMMIT\n  --measure\n  --workload {startup,spawn,pipeline,directory,json}\n  --rounds ROUNDS\n  --samples SAMPLES\n  --source-dirty SOURCE_DIRTY\n  --timeout TIMEOUT"

# The executables of the comparators other than XSH and Bun.
const BINARIES: Map[Str] = {
  dash: "/opt/comparators/bin/dash",
  bash: "/bin/bash",
  nushell: "/opt/comparators/bin/nu",
  ysh: "/opt/comparators/bin/ysh",
  elvish: "/opt/comparators/bin/elvish",
  python: "/usr/bin/python3",
}

# The directory and the file extension of each comparator's workload scripts.
const FOLDERS: Map[Str] = {
  xsh: "xsh",
  dash: "posix",
  bash: "posix",
  nushell: "nushell",
  ysh: "ysh",
  elvish: "elvish",
  python: "python",
  bun: "bun",
}

const EXTENSIONS: Map[Str] = {
  xsh: "xsh",
  dash: "sh",
  bash: "sh",
  nushell: "nu",
  ysh: "ysh",
  elvish: "elv",
  python: "py",
  bun: "js",
}

# The options that keep a comparator from reading its user configuration.
const QUIET_OPTIONS: Map[List[Str]] = {
  bash: ["--noprofile", "--norc"],
  nushell: ["--no-config-file"],
  elvish: ["-norc"],
  python: ["-I"],
}

## The command line of one comparator's run of `workload`. `suite` is the
## directory of the workload scripts and `fixtures` the generated inputs.
export pure argv_for(tool: Str, workload: Str, suite: Path, fixtures: Path, xsh: Path, bun: Path? = null) -> List[Str] {
  let executable = if tool == "xsh" {
    xsh.display()
  } else if tool == "bun" {
    (bun ?? p"bun").display()
  } else {
    BINARIES.get(tool) ?? tool
  }
  let script = fp"{suite}/{FOLDERS.get(tool) ?? tool}/{workload}.{EXTENSIONS.get(tool) ?? tool}"
  var argv = [executable, @QUIET_OPTIONS.get(tool) ?? [], script.display()]
  if workload != "startup" {
    argv += ["--"] when tool == "xsh"
    argv += [fixtures.display()]
  }

  # The POSIX shells run the JSON workload through the shared Python script.
  argv += [fp"{suite}/python/json.py".display()] when tool in ["dash", "bash"] and workload == "json"
  argv
}

## The order in which the comparators run for one sample. Cyclic rotations
## spread each comparator over every position; reversals spread each adjacent
## pair.
export pure order_for(round_index: Int, sample_index: Int, tools: List[Str]) -> List[Str] {
  let offset = (round_index + sample_index / 2) % tools.len()
  let rotated = [@tools[offset..], @tools[..offset]]
  if (round_index + sample_index) % 2 == 1 {
    [rotated[rotated.len() - 1 - position] for position in range(rotated.len())]
  } else {
    rotated
  }
}

# Python's `statistics.median` of integers: the middle one, or the mean of the
# two middle ones as a float.
pure median_of(values: List[Int]) -> Any {
  let sorted = values |> sort
  let middle = sorted.len() / 2
  if sorted.len() % 2 == 1 {
    sorted[middle]
  } else {
    (sorted[middle - 1] + sorted[middle]).float() / 2.0
  }
}

# The median absolute deviation of integers, with the types Python's
# `statistics.median` gives it: an integer median keeps the deviations
# integers.
pure deviation_of(values: List[Int]) -> Any {
  let sorted = values |> sort
  let middle = sorted.len() / 2
  if sorted.len() % 2 == 1 {
    let median = sorted[middle]
    median_of([if value > median { value - median } else { median - value } for value in values])
  } else {
    # The deviations from a half-integer median are halves: count them doubled.
    let twice = sorted[middle - 1] + sorted[middle]
    let doubled = [if value * 2 > twice { value * 2 - twice } else { twice - value * 2 } for value in values] |> sort
    (doubled[middle - 1] + doubled[middle]).float() / 4.0
  }
}

## One timed sample, as the summary of a comparator's samples reads it.
export type Timing = {tool: Str, workload: Str, round: Int, wall_ns: Int}

## The count, median and median absolute deviation of the wall times of one
## comparator's samples of one workload, and the median of each round.
export proc summarize_samples(samples: List[Timing], tool: Str, workload: Str) -> Result[Map[Any], Error] {
  let mine = [sample for sample in samples if sample.tool == tool and sample.workload == workload]
  guard ! mine.is_empty() else { fail f"no samples for {tool}/{workload}" }
  let values = [sample.wall_ns for sample in mine]
  var distinct = []
  for sample in samples {
    distinct += [sample.round] when sample.round not in distinct
  }

  let rounds = distinct |> sort
  let round_medians: List[Any] = collect {
    for round_index in rounds {
      let own = [sample.wall_ns for sample in mine if sample.round == round_index]
      guard ! own.is_empty() else { fail f"no samples for {tool}/{workload} in round {round_index}" }
      yield median_of(own)
    }
  }

  Ok({
    samples: values.len(),
    median_ns: median_of(values),
    mad_ns: deviation_of(values),
    round_medians_ns: round_medians,
  })
}

## The entries of `after` that differ from `before`, by path, as the
## `{before, after}` pair of the two entries, null for an absent one.
export pure changes(before: fixtures.Snapshot, after: fixtures.Snapshot) -> Map[Any] {
  let known = [key for {key, value} in before]
  let paths = [@known, @[key for {key, value} in after if key not in known]] |> sort
  var result: Map[Any] = {}
  for path in paths {
    let old: Any = if path in before { before[path] } else { null }
    let new: Any = if path in after { after[path] } else { null }
    result[path] = {before: old, after: new} when old != new
  }

  result
}

## Why a failed `kill_group(pgid, ...)` leaves cleanup unresolved, or null when
## the group is gone. ESRCH means no member of the group is left. Darwin can
## also report EPERM for a group whose last member is exiting, or for an id
## reused by another user's process; once the leader has been reaped (we hold
## its status), the group we created is gone either way. Before the leader is
## reaped the group may still exist, so EPERM and other errors stay unresolved.
export pure group_cleanup_problem(errno: Int?, message: Str, leader_reaped: Bool) -> Str? {
  return null when errno == ESRCH
  return null when errno == EPERM and leader_reaped
  message
}

# Python's `repr` of a list of integers.
pure list_repr(values: List[Int]) -> Str {
  "[" + [f"{value}" for value in values].join(", ") + "]"
}

## Checks the container's CPU set, memory limit and swap limit against the
## pinned request and returns them as the report records them. A limit of
## `max` is null.
export proc validate_container_resources(
  cpu_id: Int,
  memory_bytes: Int,
  actual_cpu_ids: List[Int],
  actual_memory_bytes: Int?,
  actual_swap_bytes: Int?,
) [error] -> Result[Map[Any], Error] {
  guard actual_cpu_ids == [cpu_id] else {
    fail f"container CPU affinity differs from its cpuset: {list_repr(actual_cpu_ids)}"
  }

  guard memory_bytes == MEMORY_LIMIT_BYTES and actual_memory_bytes == memory_bytes else {
    let shown = if let actual = actual_memory_bytes { f"{actual}" } else { "None" }
    fail f"container memory limit differs from the pinned {MEMORY_LIMIT_BYTES}-byte limit: {shown}"
  }

  guard actual_swap_bytes == 0 else {
    let shown = if let actual = actual_swap_bytes { f"{actual}" } else { "None" }
    fail f"container swap limit must be zero: {shown}"
  }

  Ok({
    cpuset_cpus: f"{cpu_id}",
    affinity_cpus: actual_cpu_ids,
    memory_limit_bytes: actual_memory_bytes,
    memory_swap_limit_bytes: memory_bytes,
    memory_swap_max_bytes: actual_swap_bytes,
  })
}

## Why a child's cleanup could not be proven: the message to report, and the
## status of the child's group leader when one was observed.
export error HarnessError = CleanupUnresolved(message: Str, child_status: Int?)

## A reading of a monotonic clock in nanoseconds; a test injects its own.
export type Clock = proc() [fs, time, error] -> Result[Int, Error]

## The monotonic clock of the runner.
export proc monotonic_ns() [fs, time, error] -> Result[Int, Error] {
  Ok(time.monotonic()?)
}



type PollEntry = {fd: Int, events: List[Str]}

# What the two output pipes of a child have delivered so far.
type Pipes = {
  out_chunks: List[Bytes],
  err_chunks: List[Bytes],
  head: Bytes,
  out_open: Bool,
  err_open: Bool,
  observed: Bool,
  first_useful_ns: Int?,
}


# The printable ASCII characters from the space on.
const PRINTABLE = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"

# Python's `repr` of a byte string.
pure bytes_repr(data: Bytes) -> Str {
  let quote = if b"'" in data and b"\"" not in data { "\"" } else { "'" }
  var text = "b" + quote
  for index in range(data.len()) {
    let code = data.byte_at(index) ?? 0
    text += match code {
      92 => "\\\\",
      9 => "\\t",
      10 => "\\n",
      13 => "\\r",
      39 => if quote == "'" { "\\'" } else { "'" },
      else => {
        if code < 32 or code >= 127 {
          "\\x" + HEX_DIGITS.byte_slice(code / 16, length: 1) + HEX_DIGITS.byte_slice(code % 16, length: 1)
        } else {
          PRINTABLE.byte_slice(code - 32, length: 1)
        }
      },
    }
  }

  text + quote
}

# The status Python's `Popen.returncode` reports: the exit code, or the negated
# signal number.
proc return_code(status: Status) [error] -> Result[Int, Error] {
  if status.signaled() { Ok(0 - status.signal_number()?) } else { status.exit_code() }
}

# One read from a nonblocking pipe: null at the end of the pipe, no bytes when
# nothing was ready after all.
proc read_chunk(fd: Int) [net, process, error] -> Result[Bytes?, Error] {
  match unix.read_fd(fd, READ_CHUNK) {
    Ok(chunk) => if chunk.is_empty() { Ok(null) } else { Ok(chunk) }
    Err(failure) => {
      # EAGAIN is 11 on Linux and 35 on macOS.
      return Ok(b"") when (failure.errno ?? 0) in [11, 35]
      Err(failure)
    }
  }
}

# Reads both pipes until both end or `deadline` (a monotonic reading) passes.
# While `prefix` has not appeared at the start of the output, each chunk is
# checked for it, and a measured run records when it first did.
proc pump(
  out_fd: Int,
  err_fd: Int,
  pipes: Pipes,
  deadline: Int,
  prefix: Bytes?,
  started: Int?,
  clock: Clock,
) [fs, net, process, time, error] -> Result[Pipes, Error] {
  var state = pipes
  while state.out_open or state.err_open {
    let left = deadline - time.monotonic()?
    return Ok(state) when left <= 0
    let entries: List[PollEntry] = collect {
      yield PollEntry(out_fd, ["readable"]) when state.out_open
      yield PollEntry(err_fd, ["readable"]) when state.err_open
    }
    for ready in unix.poll_fds(entries, timeout: time.millis(left / 1000000 + 1))? {
      if ready.fd == out_fd {
        if let chunk = read_chunk(out_fd)? {
          state = {...state, out_chunks: [@state.out_chunks, chunk]}
          if let wanted = prefix {
            if ! state.observed {
              # Only the start of the output can hold the prefix.
              let head = if state.head.len() < wanted.len() { bytes.concat([state.head, chunk]) } else { state.head }
              state = {...state, head: head}
              if head.starts_with(wanted) {
                var first = null
                if let begin = started { first = clock()? - begin }
                state = {...state, observed: true, first_useful_ns: first}
              }
            }
          }
        } else {
          state = {...state, out_open: false}
        }
      } else {
        if let chunk = read_chunk(err_fd)? {
          state = {...state, err_chunks: [@state.err_chunks, chunk]}
        } else {
          state = {...state, err_open: false}
        }
      }
    }
  }

  Ok(state)
}

## Runs `argv` in `cwd`, with the environment of this process overlaid by
## `environment`, no input, and as the leader of its own process group and
## session, for at most `timeout_ns` nanoseconds. Both outputs pass through
## FIFOs made below `capture`, which must not be inside `cwd`. The group is
## killed afterwards. The row reports the status, the outputs, whether the
## deadline passed and how `cwd` changed. A measured run adds its wall time
## and when `useful_prefix` first began the output, read from `clock` once
## before the launch, once when the prefix appears and once at the end. With
## `rss_report`, the file that `/usr/bin/time -o` wrote supplies the peak
## memory once the group is proven gone; the file is removed either way.
export proc invoke(
  argv: List[Str],
  cwd: Path,
  capture: Path,
  environment: Map[Str],
  timeout_ns: Int,
  measured = false,
  useful_prefix: Bytes? = null,
  clock: Clock = monotonic_ns,
  rss_report: Path? = null,
) [fs, net, process, time, error] -> Result[Map[Any], Error] {
  if let prefix = useful_prefix {
    fail "useful output prefix must be nonempty bytes" when prefix.is_empty()
  }

  guard ! argv.is_empty() else { fail "an invocation needs a program" }
  defer {
    if let report = rss_report { let _ = try { report.remove()? } }
  }

  let before = fixtures.snapshot(cwd)?
  let scratch = fs.tempdir_in(capture)?
  let base = scratch.host_path()?
  let out_path = fp"{base}/stdout"
  let err_path = fp"{base}/stderr"
  fs.mkfifo(out_path, 0o600)
  fs.mkfifo(err_path, 0o600)
  let out_fd = unix.open_fd(out_path, nonblock: true)?
  defer { let _ = unix.close_fd(out_fd) }
  let err_fd = unix.open_fd(err_path, nonblock: true)?
  defer { let _ = unix.close_fd(err_fd) }
  # A reader sees the end of a pipe when its last writer closes. These two
  # writers keep the pipes open until the child holds them.
  let out_holder = unix.open_fd(out_path, write: true, nonblock: true)?
  let err_holder = unix.open_fd(err_path, write: true, nonblock: true)?
  var overlay = {key: bytes.from_text(value) for {key, value} in environment}
  let command = process.command_argv(
    argv[0],
    argv,
    cwd:,
    env: overlay,
    stdin: p"/dev/null",
    stdout: out_path,
    stderr: err_path,
    new_session: true,
  )
  let deadline = time.monotonic()? + timeout_ns
  let started: Int? = if measured { clock()? } else { null }
  let launched = spawn command
  let _ = unix.close_fd(out_holder)
  let _ = unix.close_fd(err_holder)
  let child = launched?
  var finished = false
  # An interruption ends the run here: the runtime has stopped the child by
  # then, and the group goes with it.
  defer {
    if ! finished {
      let _ = try { process.kill_group(child.pid, "KILL") }
      let _ = try { process.wait_timeout([child], 10ms)? }
    }
  }

  var pipes = Pipes(
    out_chunks: [],
    err_chunks: [],
    head: b"",
    out_open: true,
    err_open: true,
    observed: false,
    first_useful_ns: null,
  )
  pipes = pump(out_fd, err_fd, pipes, deadline, useful_prefix, started, clock)?
  var exited = null
  var timed_out = pipes.out_open or pipes.err_open
  if ! timed_out {
    let left = deadline - time.monotonic()?
    exited = process.wait_timeout([child], time.millis((if left > 0 { left } else { 0 }) / 1000000 + 1))?
    timed_out = exited == null
  }

  let ended: Int? = if measured { clock()? } else { null }
  var problem = null
  match process.kill_group(child.pid, "KILL") {
    Ok(_) => {}
    Err(failure) => {
      if let cause = group_cleanup_problem(failure.errno, failure.message, leader_reaped: exited != null) {
        problem = cause
      }
    }
  }

  var status = null
  if let done = exited {
    status = return_code(done.status)?
  } else if let done = process.wait_timeout([child], time.millis(CLEANUP_WAIT_NS / 1000000))? {
    status = return_code(done.status)?
  } else {
    problem = problem ?? "the killed process group leader did not exit"
  }

  pipes = pump(out_fd, err_fd, pipes, time.monotonic()? + CLEANUP_WAIT_NS, null, null, clock)?
  if pipes.out_open or pipes.err_open {
    problem = problem ?? "a process outside the killed group still holds the output pipes"
  }

  let usage = if measured and !timed_out {
    if let done = exited { done.status.usage()? } else { null }
  } else {
    null
  }
  var peak = null
  if problem == null {
    if let report = rss_report {
      match try { report.read_text()?.trim() as Int } {
        Ok(kib) => peak = kib * 1024
        Err(failure) => problem = failure.message
      }

      # The report is not an effect of the run: remove it before the directory is compared.
      let _ = try { report.remove()? }
    }
  }

  finished = true
  let stdout = bytes.concat(pipes.out_chunks)
  let stderr = bytes.concat(pipes.err_chunks)
  if let cause = problem {
    let shown_out = bytes_repr(stdout)
    let shown_err = bytes_repr(stderr)
    return Err(
      HarnessError.CleanupUnresolved(
        f"process-group cleanup unresolved for {child.pid}; status={status ?? -1}; stdout={shown_out}; stderr={shown_err}: {cause}",
        child_status: status,
      ),
    )
  }

  var elapsed = null
  if let begin = started {
    if let end = ended { elapsed = end - begin }
  }

  let row: Map[Any] = {
    wall_ns: elapsed,
    first_useful_stdout_ns: pipes.first_useful_ns,
    useful_stdout_observed: pipes.observed,
    useful_stdout_prefix_bytes: if let prefix = useful_prefix { prefix.len() } else { null },
    cpu_ns: if let used = usage { used.user_ns + used.system_ns } else { null },
    max_rss_bytes: peak,
    status_max_rss_bytes: if let used = usage { used.max_rss_bytes } else { null },
    resource_scope: if peak == null { null } else { "time_wait4_child_peak" },
    status: status,
    timed_out: timed_out,
    stdout_base64: stdout.base64(),
    stderr_base64: stderr.base64(),
    stdout_bytes: stdout.len(),
    stderr_bytes: stderr.len(),
    effects: changes(before, fixtures.snapshot(cwd)?),
  }
  Ok(row)
}

# A row field read as the type the runner wrote.
proc row_int(row: Map[Any], name: Str) [error] -> Result[Int, Error] {
  (row.get(name) ?? null).require()
}

proc row_text(row: Map[Any], name: Str) [error] -> Result[Str, Error] {
  (row.get(name) ?? null).require()
}

proc row_flag(row: Map[Any], name: Str) [error] -> Result[Bool, Error] {
  (row.get(name) ?? null).require()
}

## Whether a run is exactly the expected one: exit 0, within the deadline,
## the expected output, nothing on standard error and no change to its
## directory.
export proc equivalent(observation: Map[Any], expected: Bytes) [error] -> Result[Bool, Error] {
  let stdout = row_text(observation, "stdout_base64")?.base64_decode()?
  let effects = (observation.get("effects") ?? null).require(Map[Any])?
  Ok(
    (observation.get("status") ?? null) == 0 and ! row_flag(observation, "timed_out")? and stdout == expected
      and row_text(observation, "stderr_base64")? == "" and effects.is_empty(),
  )
}

## Refuses a Bun measurement that does not cover every workload.
export pure validate_measure_workloads(bun: Path?, measure: Bool, workloads: List[Str]) -> Result[Unit, Error] {
  if bun != null and measure and ! workloads.is_empty() {
    let missing = [workload for workload in WORKLOADS if workload not in workloads]
    let extra = [workload for workload in workloads if workload not in WORKLOADS]
    fail "Bun measurement requires parity for all workloads" when ! missing.is_empty() or ! extra.is_empty()
  }
}

## The comparators of a run, in order. An explicit Bun executable must come
## with its SHA-256 and joins the others; `requested` selects some of them,
## and a selection with Bun must hold XSH as well.
export proc selected_tools(
  bun: Path?,
  bun_sha256: Str?,
  requested: List[Str] = [],
) [fs, process, error] -> Result[List[Str], Error] {
  let bun_absent = bun == null
  let digest_absent = bun_sha256 == null
  guard bun_absent == digest_absent else { fail "--bun and --bun-sha256 must be supplied together" }
  var available = TOOLS
  if let executable = bun {
    let wanted = bun_sha256 ?? ""
    let launchable = try { process.which(executable)? }
    let usable = rx"^[0-9a-f]{64}$".matches(wanted) and executable.is_file()? and launchable is Ok(_)
    guard usable else { fail "Bun executable or digest is invalid" }
    guard hash.sha256(executable)?.hex() == wanted else { fail "Bun executable digest differs from --bun-sha256" }
    available = [@TOOLS, "bun"]
  }

  return Ok(available) when requested.is_empty()
  var seen = []
  for tool in requested {
    fail "a comparator was repeated" when tool in seen
    seen += [tool]
  }

  fail "selected comparator is unavailable" when ! [tool for tool in requested if tool not in available].is_empty()
  if bun != null and ! ("xsh" in requested and "bun" in requested) {
    fail "Bun comparison requires XSH and Bun"
  }

  Ok(requested)
}

# Whether `version` is in `output` as a whole version: neither a digit nor a
# dot touches either end. Python's `(?<![\d.])VERSION(?![\d.])`.
pure has_version(output: Str, version: Str) -> Bool {
  var start = 0
  while let at = output.find(version, start:) {
    let after = at + version.byte_len()
    let before_ok = at == 0 or output.byte_slice(at - 1, length: 1) not in [
      "0",
      "1",
      "2",
      "3",
      "4",
      "5",
      "6",
      "7",
      "8",
      "9",
      ".",
    ]
    let after_ok = after >= output.byte_len() or output.byte_slice(after, length: 1) not in [
      "0",
      "1",
      "2",
      "3",
      "4",
      "5",
      "6",
      "7",
      "8",
      "9",
      ".",
    ]
    return true when before_ok and after_ok
    start = at + 1
  }

  false
}

## The executable, hash and version of every selected comparator. The version
## of each pinned tool must be the one the lock names; XSH is identified by
## the commit it was built from, and Bun by its own version output.
export proc identities(
  xsh: Path,
  lock: Map[Any],
  source_commit: Str,
  tools: List[Str],
  bun: Path?,
) [fs, process, time, error] -> Result[Map[Any], Error] {
  let versions = (lock.get("versions") ?? null).require(Map[Str])?
  var result: Map[Any] = {}
  for tool in tools {
    let binary = if tool == "xsh" {
      xsh
    } else if tool == "bun" {
      bun ?? p"bun"
    } else {
      fp"{BINARIES.get(tool) ?? tool}"
    }
    let flag = if tool == "elvish" { "-version" } else { "--version" }
    let queried = tool in ["bash", "python", "nushell", "ysh", "elvish", "bun"]
    var version = null
    if queried {
      let query = [binary.display(), flag]
      version = run.text --timeout=15s @query
      version = version?.trim()
    }

    if tool != "bun" and queried {
      let pinned = versions.get(tool)?
      guard has_version(version ?? "", pinned) else { fail f"{tool} version differs from lock: {version ?? ""}" }
    }

    let source_version = if tool == "xsh" {
      source_commit
    } else if tool == "bun" {
      version ?? ""
    } else {
      versions.get(tool)?
    }
    result[tool] = {
      executable: binary.display(),
      resolved_executable: binary.resolve()?.display(),
      sha256: hash.sha256(binary)?.hex(),
      version_output: version,
      source_version: source_version,
    }
  }

  Ok(result)
}

## What a run needs to launch and record the comparators: where the scripts and
## fixtures are, the scratch directory every comparator's run uses, the report
## file, the deadline of one run, and per comparator and workload a working
## directory (`TOOL/WORKLOAD`), an environment and the expected output.
export type Session = {
  suite: Path,
  fixtures: Path,
  xsh: Path,
  bun: Path?,
  capture: Path,
  output: Path,
  timeout_ns: Int,
  directories: Map[Str],
  environments: Map[Map[Str]],
  expected: Map[Bytes],
}

## Runs one comparator's workload and returns the observation.
export type Recorder = proc(session: Session, tool: Str, workload: Str, measured: Bool, rss: Bool) [fs, net, process, time, error] -> Result[Map[Any], Error]

# The first line of `expected`, newline included: the useful output of a run.
pure first_line(expected: Bytes) -> Bytes {
  if let at = expected.find(b"\n") { expected.slice(0, length: at + 1) } else { expected }
}

## Runs `tool` on `workload` and compares the outcome with the expected one.
## A memory run goes through `/usr/bin/time`, whose report names the peak
## memory of the child. The observation adds the comparator, the workload, the
## command, whether the run was `equal` to the expected one and how many
## failures that is.
export proc record(
  session: Session,
  tool: Str,
  workload: Str,
  measured: Bool,
  rss: Bool,
) [fs, net, process, time, error] -> Result[Map[Any], Error] {
  let key = f"{tool}/{workload}"
  let argv = argv_for(tool, workload, session.suite, session.fixtures, session.xsh, session.bun)
  let directory = fp"{session.directories.get(key)?}"
  let report_path = fp"{directory}/tmp/rss-kib"
  let command = if rss { ["/usr/bin/time", "-f", "%M", "-o", report_path.display(), @argv] } else { argv }
  let expected = session.expected.get(workload)?
  let observation = invoke(
    command,
    directory,
    session.capture,
    session.environments.get(key)?,
    session.timeout_ns,
    measured:,
    useful_prefix: first_line(expected),
    rss_report: if rss {
      report_path
    } else {
      null
    },
  )?
  let equal = equivalent(observation, expected)?
  Ok(
    {...observation, tool: tool, workload: workload, argv: command, equal: equal, failure_count: if equal { 0 } else { 1 }},
  )
}

# `report` with `item` added to the list under `key`.
pure appended(report: Map[Any], key: Str, item: Any) -> Result[Map[Any], Error] {
  let items = (report.get(key) ?? null).require(List[Any])?
  Ok({...report, [key]: [@items, item]})
}

# `row` without the field `name`.
pure without(row: Map[Any], name: Str) -> Map[Any] {
  {field: value for {key: field, value} in row if field != name}
}

# `report` with `fields` set in the summary of `name`.
pure summarized(report: Map[Any], name: Str, fields: Map[Any]) -> Result[Map[Any], Error] {
  let summary = (report.get("summary") ?? null).require(Map[Any])?
  let entry = (summary.get(name) ?? null).require(Map[Any])?
  let merged: Map[Any] = {...entry, ...fields}
  let revised: Map[Any] = {...summary, [name]: merged}
  Ok({...report, summary: revised})
}

## Writes the report to the run's output file.
export proc write_report(session: Session, report: Map[Any]) [fs, error] -> Result[Unit, Error] {
  session.output.write(json.encode(report, pretty: true)? + "\n")
}

## Takes three dedicated fresh memory observations of each comparator and
## workload, in rotating order, and adds each comparator's median and range of
## peak memory to the summary. An observation that differs from the expected
## run, or has no peak, is reported and fails the run.
export proc collect_rss(
  session: Session,
  tools: List[Str],
  workloads: List[Str],
  report: Map[Any],
  record_run: Recorder,
) [fs, net, process, time, error] -> Result[Map[Any], Error] {
  var current = report
  for workload in workloads {
    for sample_index in range(3) {
      for tool in order_for(0, sample_index, tools) {
        let observation: Map[Any] = {...record_run(session, tool, workload, false, true)?, sample: sample_index}
        let usable = row_flag(observation, "equal")? and (observation.get("max_rss_bytes") ?? null) != null
        if ! usable {
          current = appended(current, "rss_samples", observation)?
          write_report(session, current)
          fail f"RSS parity failed: {tool}/{workload}"
        }

        current = appended(current, "rss_samples", without(observation, "stdout_base64"))?
      }

      write_report(session, current)
    }
  }

  let method = (current.get("method") ?? null).require(Map[Any])?
  let described: Map[Any] = {
    ...method,
    rss: "three dedicated fresh processes per tool and workload; /usr/bin/time child wait4 peak; not aggregate process-tree RSS",
  }
  current = {...current, method: described}
  let rows = (current.get("rss_samples") ?? null).require(List[Map[Any]])?
  for workload in workloads {
    for tool in tools {
      let peaks: List[Int] = collect {
        for row in rows {
          yield row_int(row, "max_rss_bytes")? when row_text(row, "tool")? == tool and row_text(row, "workload")? == workload
        }
      }

      let sorted = peaks |> sort
      guard ! sorted.is_empty() else { fail f"no memory observations for {tool}/{workload}" }
      current = summarized(
        current,
        f"{tool}/{workload}",
        {
          rss_median_bytes: median_of(peaks),
          rss_range_bytes: [sorted[0], sorted[-1]],
        },
      )?
    }
  }

  Ok(current)
}


## The command line of the runner, as read. `inside` and the fields after it
## are the options the host passes to the container.
export type Request = {
  image: Str?,
  xsh: Path?,
  bun: Path?,
  bun_sha256: Str?,
  tools: List[Str],
  fixtures: Path?,
  output: Path?,
  scratch: Path?,
  source_commit: Str,
  measure: Bool,
  workloads: List[Str],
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

# The runner's options.
pure option_list() -> List[options.Option] {
  [
    options.single("--image"),
    options.single("--xsh"),
    options.single("--bun"),
    options.single("--bun-sha256"),
    options.choice("--tool", [@TOOLS, "bun"], .Repeated),
    options.single("--fixtures"),
    options.single("--output"),
    options.single("--scratch"),
    options.single("--source-commit", required: true),
    options.switch("--measure"),
    options.choice("--workload", WORKLOADS, .Repeated),
    options.integer("--rounds"),
    options.integer("--samples"),
    options.single("--source-dirty"),
    options.single("--timeout"),
    options.switch("--inside"),
    options.single("--image-id"),
    options.single("--base-image"),
    options.single("--cpuset-cpus"),
    options.single("--host-cpus-allowed"),
    options.integer("--memory-bytes"),
  ]
}

# The path option `name`, normalized as Python's `Path` does, or null.
pure path_option(values: Map[List[Str]], name: Str) -> Path? {
  if let text = options.last(values, name) { options.normalized(text) } else { null }
}

## Why the command line gives no request: `Help` carries the help text and
## `Usage` the text for standard error, usage line included.
export error CommandLine = Help(message: Str) | Usage(message: Str)

## Reads the command line as the Python entry's `argparse` parser did. A usage
## error fails with `Usage`, `-h` with `Help`.
export pure parse_request(argv: List[Str]) -> Result[Request, Error] {
  let values = match options.parse(option_list(), argv) {
    Ok(found) => found,
    Err(options.Refusal.Help {..}) => { return Err(CommandLine.Help(HELP)) },
    Err(options.Refusal.Invalid {message}) => { return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: {message}\n")) },
    else => { return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: unreadable command line\n")) },
  }
  var timeout = 60.0
  if let text = options.last(values, "--timeout") {
    if let Ok(seconds) = text.parse_float() {
      timeout = seconds
    } else {
      return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: argument --timeout: invalid float value: '{text}'\n"))
    }
  }

  let rounds = (options.last(values, "--rounds") ?? "3").parse_int() ?? 3
  let samples: Int? = if let text = options.last(values, "--samples") { text.parse_int() ?? 0 } else { null }
  if rounds < 1 or (samples ?? 1) < 1 {
    return Err(CommandLine.Usage(f"{USAGE}{PROGRAM}: error: rounds and samples must be positive\n"))
  }

  Ok(
    Request(
      image: options.last(values, "--image"),
      xsh: path_option(values, "--xsh"),
      bun: path_option(values, "--bun"),
      bun_sha256: options.last(values, "--bun-sha256"),
      tools: values.get("--tool") ?? [],
      fixtures: path_option(values, "--fixtures"),
      output: path_option(values, "--output"),
      scratch: path_option(values, "--scratch"),
      source_commit: options.last(values, "--source-commit") ?? "",
      measure: "--measure" in values,
      workloads: values.get("--workload") ?? [],
      rounds:,
      samples:,
      source_dirty: options.last(values, "--source-dirty") ?? "unknown",
      timeout:,
      inside: "--inside" in values,
      image_id: options.last(values, "--image-id"),
      base_image: options.last(values, "--base-image"),
      cpuset_cpus: options.last(values, "--cpuset-cpus"),
      host_cpus_allowed: options.last(values, "--host-cpus-allowed"),
      memory_bytes: if let text = options.last(values, "--memory-bytes") {
        text.parse_int() ?? 0
      } else {
        null
      },
    ),
  )
}

# The integer a cgroup limit file holds, null for \`max\`.
proc read_limit(file: Path) [fs, error] -> Result[Int?, Error] {
  let text = file.read_text()?.trim()
  var limit = null
  if text != "max" { limit = text as Int }
  Ok(limit)
}

## The memory limit of this container's cgroup, null when it has none.
export proc cgroup_memory_limit() [fs, error] -> Result[Int?, Error] {
  for path in ["/sys/fs/cgroup/memory.max", "/sys/fs/cgroup/memory/memory.limit_in_bytes"] {
    let file = fp"{path}"
    continue when ! file.exists()
    return read_limit(file)
  }

  fail "the benchmark container does not expose its cgroup memory limit"
}

## The swap limit of this container's cgroup, null when it has none. A
## version 1 hierarchy reports memory plus swap, so the difference is the swap.
export proc cgroup_memory_swap_limit() [fs, error] -> Result[Int?, Error] {
  let version_two = p"/sys/fs/cgroup/memory.swap.max"
  return read_limit(version_two) when version_two.exists()
  let memory = p"/sys/fs/cgroup/memory/memory.limit_in_bytes"
  let combined = p"/sys/fs/cgroup/memory/memory.memsw.limit_in_bytes"
  guard memory.exists() and combined.exists() else {
    fail "the benchmark container does not expose its cgroup swap limit"
  }
  let swap = (read_limit(combined)? ?? 0) - (read_limit(memory)? ?? 0)
  Ok(if swap > 0 { swap } else { 0 })
}

# The names and values of this process's environment.
proc environment_now() [env, error] -> Result[Map[Str], Error] {
  var found = {[entry.name as Str]: entry.value as Str for entry in env.entries()?}
  Ok(found)
}

# Refuses a runner whose own environment differs from the one the comparators
# share, because every child inherits it.
proc check_environment() [env, error] {
  let actual = environment_now()?
  guard actual == clean.SHARED_ENVIRONMENT else {
    let names = [key for {key, value} in actual] |> sort
    fail f"the runner must start with exactly the comparators' shared environment; it has {names.join(", ")}"
  }
}

# The SHA-256 of each regular file of a script folder, by `FOLDER/NAME`.
proc script_digests(suite: Path, folder: Str) [fs, error] -> Result[Map[Str], Error] {
  var digests: Map[Str] = {}
  let directory = fp"{suite}/{folder}"
  return Ok(digests) unless directory.exists()
  for entry in fs.children(directory)? {
    let file = fp"{directory}/{entry.name}"
    digests[f"{folder}/{entry.name}"] = hash.sha256(file)?.hex() when file.is_file()
  }

  Ok(digests)
}

# The working directory and the environment of each comparator's workload.
type Prepared = {directories: Map[Str], environments: Map[Map[Str]]}

proc prepare_scratch(scratch: Path, tools: List[Str], workloads: List[Str]) [fs, error] -> Result[Prepared, Error] {
  var directories: Map[Str] = {}
  var environments: Map[Map[Str]] = {}
  for tool in tools {
    for workload in workloads {
      let directory = fp"{scratch}/{tool}-{workload}"
      directory.mkdir()
      for name in ["home", "tmp", "config", "cache", "data"] {
        fp"{directory}/{name}".mkdir()
      }

      var environment = clean.SHARED_ENVIRONMENT
      environment["HOME"] = f"{directory}/home"
      environment["TMPDIR"] = f"{directory}/tmp"
      environment["XDG_CONFIG_HOME"] = f"{directory}/config"
      environment["XDG_CACHE_HOME"] = f"{directory}/cache"
      environment["XDG_DATA_HOME"] = f"{directory}/data"
      directories[f"{tool}/{workload}"] = directory.display()
      environments[f"{tool}/{workload}"] = environment
    }
  }

  Ok(Prepared(directories:, environments:))
}

# The text of a required option.
proc required_text(value: Str?, name: Str) [error] -> Result[Str, Error] {
  guard let text = value else { fail f"{name} is required" }
  Ok(text)
}

# The required path of an option.
proc required_path(value: Path?, name: Str) [error] -> Result[Path, Error] {
  guard let path = value else { fail f"{name} is required" }
  Ok(path)
}

## Checks every comparator's observable result, and with `--measure` times
## fresh processes and records peak memory, inside the container. `here` is the
## directory of the runner's sources, which the container mounts.
export proc inside(request: Request, here: Path) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let image_id = request.image_id ?? ""
  let base_image = request.base_image ?? ""
  guard p"/.dockerenv".exists() and image_id != "" and base_image != "" else {
    fail "workloads must run inside the explicitly identified test image overlay"
  }

  validate_measure_workloads(request.bun, request.measure, request.workloads)
  check_environment()
  let workloads = if request.workloads.is_empty() { WORKLOADS } else { request.workloads }
  let suite = fp"{CONTAINER_SUITE}"
  let lock_file = fp"{suite}/versions.lock.json"
  let lock = json.decode(lock_file.read_text()?)?.require(Map[Any])?
  let uname = system.uname()?
  let architecture = match uname.machine {
    "x86_64" => "amd64",
    "aarch64" => "arm64",
    else => { fail f"unsupported machine: {uname.machine}" },
  }
  let target = f"{uname.machine}-unknown-linux-musl"
  let pins = (lock.get("base_images") ?? null).require(Map[Str])?
  if architecture in pins {
    fail "comparator image parent differs from the committed architecture pin" when base_image != pins[architecture]
  }

  let lock_digest = hash.sha256(lock_file)?.hex()
  let sources_file = fp"{suite}/sources.lock.json"
  let sources_digest = hash.sha256(sources_file)?.hex()
  guard lock_digest == hash.sha256(p"/opt/comparators/source/versions.lock.json")?.hex() else {
    fail "comparator image was prepared with a different version lock"
  }

  guard sources_digest == hash.sha256(p"/opt/comparators/source/sources.lock.json")?.hex() else {
    fail "comparator image was prepared with a different source lock"
  }

  let cpu_id = required_text(request.cpuset_cpus, "--cpuset-cpus")? as Int
  let memory_bytes = request.memory_bytes ?? 0
  let resources = validate_container_resources(
    cpu_id,
    memory_bytes,
    process.affinity(0)? |> sort,
    cgroup_memory_limit()?,
    cgroup_memory_swap_limit()?,
  )?
  let fixtures_dir = required_path(request.fixtures, "--fixtures")?
  let fixture_hash = fixtures.validate_fixtures(fixtures_dir, lock_file)?
  let scratch = required_path(request.scratch, "--scratch")?
  scratch.mkdir() unless scratch.exists()
  let output = required_path(request.output, "--output")?
  let tools = selected_tools(request.bun, request.bun_sha256, request.tools)?
  let identified = identities(required_path(request.xsh, "--xsh")?, lock, request.source_commit, tools, request.bun)?
  var scripts = {
    key: value
    for folder in ["xsh", "posix", "nushell", "ysh", "elvish", "python", "bun"]
    for {key, value} in script_digests(suite, folder)?
  }
  var helpers = {helper: hash.sha256(fp"{helper}")?.hex() for helper in EXTERNAL_HELPERS}
  let prepared = prepare_scratch(scratch, tools, workloads)?
  let capture = fp"{scratch}/capture"
  capture.mkdir()
  var expected = {workload: fp"{fixtures_dir}/expected/{workload}".read_bytes()? for workload in workloads}
  let timeout_ns = (request.timeout * 1000000000.0).round()?
  let session = Session(
    suite:,
    fixtures: fixtures_dir,
    xsh: required_path(request.xsh, "--xsh")?,
    bun: request.bun,
    capture:,
    output:,
    timeout_ns:,
    ...prepared,
    expected:,
  )
  var report: Map[Any] = {
    schema: 1,
    mode: if request.measure { "measure" } else { "parity" },
    source_commit: request.source_commit,
    source_dirty: request.source_dirty,
    image_id: image_id,
    base_image: base_image,
    platform: f"{uname.sysname}-{uname.release}-{uname.machine}",
    machine: uname.machine,
    target: target,
    cpuinfo: p"/proc/cpuinfo".read_text()?,
    clock: {
      implementation: "clock_gettime(CLOCK_MONOTONIC)",
      monotonic: true,
      adjustable: false,
      resolution: 0.000000001,
    },
    resources: {
      host_allowed_cpus: [
        text as Int
        for text in required_text(request.host_cpus_allowed, "--host-cpus-allowed")?.split(",")
      ],
      cpuset_cpus: resources.get("cpuset_cpus") ?? null,
      affinity_cpus: resources.get("affinity_cpus") ?? null,
      memory_limit_bytes: resources.get("memory_limit_bytes") ?? null,
      memory_swap_limit_bytes: resources.get("memory_swap_limit_bytes") ?? null,
      memory_swap_max_bytes: resources.get("memory_swap_max_bytes") ?? null,
    },
    fixtures_sha256: fixture_hash,
    lock_sha256: lock_digest,
    sources_lock_sha256: sources_digest,
    harness_sha256: hash.sha256(fp"{here}/consolidation_harness.xsh")?.hex(),
    fixture_generator_sha256: hash.sha256(fp"{here}/consolidation_fixtures.xsh")?.hex(),
    tools: identified,
    scripts: scripts,
    external_helpers: helpers,
    parity: [],
    samples: [],
    rss_samples: [],
    summary: {},
    environment: prepared.environments,
  }
  defer { let _ = scratch.remove() }
  var timings: List[Timing] = []
  for workload in workloads {
    for tool in tools {
      let observation = record(session, tool, workload, false, false)?
      report = appended(report, "parity", observation)?
      write_report(session, report)
      fail f"observable parity failed: {tool}/{workload}; see {output}" when ! row_flag(observation, "equal")
    }
  }

  let per_round = request.samples ?? 30
  let per_round_startup = request.samples ?? 60
  report = {
    ...report,
    method: {
      rounds: request.rounds,
      samples_per_tool_per_round: per_round,
      startup_samples_per_tool_per_round: per_round_startup,
      filesystem: "warm",
      process: "fresh",
      timing: "serialized wall clock including process creation, script loading/checking, helpers, stdout/stderr capture",
      cpu: "child wait user + system CPU in nanoseconds, including waited descendants",
      status_rss: "raw child wait peak bytes; Linux includes the launcher high-water mark; not comparable to dedicated RSS samples",
      first_useful_stdout: "first complete expected stdout line observed on the host pipe; not first byte",
      order: "cyclic rotation with alternating reversal; offsets include round index",
      warmups_per_tool_workload: 1,
    },
  }
  if request.measure {
    for workload in workloads {
      for tool in tools {
        let warmup = record(session, tool, workload, false, false)?
        fail f"warmup parity failed: {tool}/{workload}" when ! row_flag(warmup, "equal")
      }

      for round_index in range(request.rounds) {
        for sample_index in range(if workload == "startup" { per_round_startup } else { per_round }) {
          let order = order_for(round_index, sample_index, tools)
          for position in range(order.len()) {
            let tool = order[position]
            let taken = record(session, tool, workload, true, false)?
            let digest = hash.sha256(row_text(taken, "stdout_base64")?.base64_decode()?).hex()
            let observation: Map[Any] = {
              ...taken,
              round: round_index,
              sample: sample_index,
              position: position,
              order: order,
              stdout_sha256: digest,
            }
            if row_flag(observation, "equal") {
              # The successful output is kept once, in the parity row; the hash binds it.
              report = appended(report, "samples", without(observation, "stdout_base64"))?
              timings += [Timing(tool:, workload:, round: round_index, wall_ns: row_int(observation, "wall_ns")?)]
            } else {
              report = appended(report, "samples", observation)?
              write_report(session, report)
              fail f"sample parity failed: {tool}/{workload}"
            }
          }

          write_report(session, report)
        }
      }

      for tool in tools {
        let summary = (report.get("summary") ?? null).require(Map[Any])?
        let described: Map[Any] = {...summary, [f"{tool}/{workload}"]: summarize_samples(timings, tool, workload)?}
        report = {...report, summary: described}
      }
    }

    report = collect_rss(session, tools, workloads, report, record)?
  }

  guard fixtures.validate_fixtures(fixtures_dir, lock_file)? == fixture_hash else {
    fail "fixtures changed during the run"
  }
  report = {...report, complete: true}
  write_report(session, report)
  let parity_count = (report.get("parity") ?? null).require(List[Any])?.len()
  let sample_count = (report.get("samples") ?? null).require(List[Any])?.len()
  print f"{parity_count} parity checks passed; {sample_count} timing samples"
  Ok(0)
}

## Validates the request on the host and runs the comparators in the prepared
## container image, which starts this runner again with `--inside`. `here` is
## the directory of the runner's sources: the container mounts it beside the
## workload scripts.
export proc host(request: Request, here: Path) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let image = request.image ?? ""
  guard image != "" and request.xsh != null and request.fixtures != null and request.output != null and request.scratch != null else {
    fail "supply --image, --xsh, --fixtures, --output, and --scratch"
  }

  let xsh = required_path(request.xsh, "--xsh")?
  let fixtures_dir = required_path(request.fixtures, "--fixtures")?
  let output = required_path(request.output, "--output")?
  let scratch = required_path(request.scratch, "--scratch")?
  for path in [output, scratch] {
    let resolved = path.resolve() ?? path
    fail "results and scratch must live on disk outside /tmp" when resolved == p"/tmp" or resolved.starts_with(p"/tmp")
  }

  let _ = selected_tools(request.bun, request.bun_sha256, request.tools)?
  validate_measure_workloads(request.bun, request.measure, request.workloads)
  let suite = fp"{here.parent().parent()}/bench/consolidation"
  let status = cd (suite) { run.text git status --porcelain }?
  let dirty = if status.trim() != "" { "dirty" } else { "clean" }
  let inspected = run.text docker image inspect $image
  let info = json.decode(inspected)?.require(List[Map[Any]])?[0]
  let image_id = (info.get("Id") ?? null).require(Str)?
  let architecture = (info.get("Architecture") ?? null).require(Str)?
  let image_config = (info.get("Config") ?? null).require(Map[Any])?
  let labels = (image_config.get("Labels") ?? null).require(Map[Any]) ?? {}
  let base_image = (labels.get("org.xsh.comparative.base") ?? null).require(Str) ?? ""
  guard rx"^(?:[^@]+@)?sha256:[0-9a-f]{64}$".matches(base_image) else {
    fail "image must be a prepared overlay of the immutable Dockerfile.test image"
  }

  let available = process.affinity(0)? |> sort
  guard ! available.is_empty() else { fail "the benchmark host has no allowed CPUs" }
  let cpu_id = available[0]
  output.parent().mkdir() unless output.parent().exists()
  fail f"[Errno 17] File exists: '{scratch}'" when scratch.exists()
  scratch.mkdir()
  defer { let _ = scratch.remove() }
  let account = unix.id()?
  var command = [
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
    f"{account.uid}:{account.gid}",
    "-v",
    f"{suite}:{CONTAINER_SUITE}:ro",
    "-v",
    f"{here.resolve()?}:/harness:ro",
    "-v",
    f"{xsh.resolve()?}:/bench/xsh:ro",
    "-v",
    f"{fixtures_dir.resolve()?}:/fixtures:ro",
    "-v",
    f"{output.parent().resolve()?}:/results",
    "-v",
    f"{scratch.resolve()?}:/scratch",
    "-w",
    CONTAINER_SUITE,
  ]
  if let bun = request.bun { command += ["-v", f"{bun.resolve()?}:/bench/bun:ro"] }
  command += [
    image_id,
    "/bench/xsh",
    "/harness/consolidation-exec.xsh",
    "--",
    "/bench/xsh",
    "/harness/consolidation-run.xsh",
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
    request.source_commit,
    "--timeout",
    f"{request.timeout}",
    "--cpuset-cpus",
    f"{cpu_id}",
    "--host-cpus-allowed",
    [f"{cpu}" for cpu in available].join(","),
    "--memory-bytes",
    f"{MEMORY_LIMIT_BYTES}",
    "--rounds",
    f"{request.rounds}",
    "--source-dirty",
    dirty,
  ]
  if request.bun != null { command += ["--bun", "/bench/bun", "--bun-sha256", request.bun_sha256 ?? ""] }
  for tool in request.tools {
    command += ["--tool", tool]
  }

  if let count = request.samples { command += ["--samples", f"{count}"] }
  for workload in request.workloads {
    command += ["--workload", workload]
  }

  command += ["--measure"] when request.measure
  run @command
  Ok(0)
}

## The command: reads `argv`, runs the host or the container side and returns
## the exit status. A usage error is 2 and any other failure 1.
export proc run_main(here: Path, argv: List[Str]) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let parsed = parse_request(argv)
  let request = match parsed {
    Ok(found) => found,
    Err(CommandLine.Help {message}) => {
      io.write_stdout(message)
      return Ok(0)
    },
    Err(CommandLine.Usage {message}) => {
      io.write_stderr(message)
      return Ok(2)
    },
    Err(failure) => { return Err(failure) },
  }
  let outcome = if request.inside { inside(request, here) } else { host(request, here) }
  match outcome {
    Ok(status) => Ok(status)
    Err(failure) => {
      io.write_stderr(f"{PROGRAM}: {failure.message}\n")
      Ok(1)
    }
  }
}
