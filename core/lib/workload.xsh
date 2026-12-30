##! Measures one program and everything it starts: exit code, time, CPU time,
##! time spent waiting for a CPU, and peak memory.
##!
##! Where the caller may divide its own cgroup, the program gets a cgroup below
##! it and the kernel's own counts are complete: they include descendants that
##! left the session or were never waited for. Elsewhere the figures come from
##! `wait4` and say so. A figure is never guessed; its status is `complete`,
##! `partial` or `unavailable`, with a note for the last two.

## The `format` of a report. A change of meaning changes it.
export const FORMAT = "xsh-workload-1"

const CGROUPS = p"/sys/fs/cgroup"
const SAMPLE = 100ms

## One measured value and how much of the workload it covers.
export type Figure = {value: Int?, status: Str, note: Str?}

## What one run used. Times are in microseconds and memory in bytes. A complete
## `peak_memory_bytes` is what the cgroup was charged, file cache included.
export type Workload = {
  format: Str,
  argv: List[Str],
  exit_code: Int,
  signal: Int?,
  wall_us: Int,
  cpu_user_us: Figure,
  cpu_system_us: Figure,
  cpu_pressure_us: Figure,
  cpu_wait_us: Figure,
  peak_memory_bytes: Figure,
  left_running: Figure,
}

# `lock` is held while the measurement uses `work`. A later one removes the
# scopes that nobody holds. Releases that take no lock name theirs
# workload-PID-N, which must not be reclaimed.
type Scope = {work: Path, lock: FsLock, note: Str?}

const SCOPE_NAME = rx"^workload-locked-[0-9]+-[0-9]+$"

type Waits = {last: Map[Int, Int], total: Int}

type Ended = {status: Status, waited_ns: Int}

pure complete(value: Int) -> Figure {
  Figure(value:, status: "complete", note: null)
}

pure partial(value: Int, note: Str) -> Figure {
  Figure(value:, status: "partial", note:)
}

pure unavailable(note: Str) -> Figure {
  Figure(value: null, status: "unavailable", note:)
}

pure observed(value: Int, populated: Bool) -> Figure {
  if ! populated { complete(value) } else { partial(value, "the workload still has running processes; this count stops at the program's end") }
}

proc open_scope() [fs, process, env, error] -> Result[Scope] {
  guard system.uname()?.sysname == "Linux" else { fail "this system has no cgroups" }
  let lines = p"/proc/self/cgroup".read_lines()?
  let mine = [line[3..] for line in lines if line.starts_with("0::")]
  guard mine.len() == 1 else { fail "cgroup v2 is not mounted" }
  let home = fp"{CGROUPS}{mine[0]}"
  let pid = process.current_pid()?
  guard fs.access(fp"{home}/cgroup.procs", write: true) else { fail "this process may not divide its cgroup: it cannot write cgroup.procs" }
  let _ = reclaim_scopes(home)
  var refused = ""
  for attempt in range(1000) {
    let work = fp"{home}/workload-locked-{pid}-{attempt}"
    if let Err(problem) = work.mkdir(parents: false) {
      refused = problem.message
      continue
    }
    # Another measurement may reclaim the directory before it is locked.
    let held = fs.lock(work, nonblocking: true)
    if let Ok(lock) = held {
      if work.exists() {
        let note: Str? = if fp"{work}/memory.peak".read_text() is Ok(_) { null } else { "memory.peak is unavailable in the workload cgroup" }
        return Scope(work:, lock:, note:)
      }
      fs.unlock(lock)
    }
  }
  fail f"this process may not divide its cgroup: {refused}"
}

proc reclaim_scopes(home: Path) [fs, error] {
  for entry in fs.children(home)? {
    continue when entry.kind != "dir" or ! SCOPE_NAME.matches(entry.name)
    if let Ok(lock) = fs.lock(entry.path, nonblocking: true) {
      if "populated 0" in (fp"{entry.path}/cgroup.events".read_lines() ?? []) { let _ = remove_scope_tree(entry.path) }
      fs.unlock(lock)
    }
  }
}

# A scope whose processes run on stays for a later measurement to remove.
proc close_scope(scope: Scope) [fs, error] {
  defer fs.unlock(scope.lock)
  return when "populated 1" in fp"{scope.work}/cgroup.events".read_lines()?
  remove_scope_tree(scope.work)
}

proc remove_scope_tree(work: Path) [fs, error] {
  for entry in fs.children(work)? {
    if entry.kind == "dir" { remove_scope_tree(entry.path) }
  }
  work.remove_dir()
}

proc abort_scope(scope: Scope) [fs, time, error] {
  defer fs.unlock(scope.lock)
  let killed = kill_scope(scope.work)
  if let Err(refused) = remove_scope_tree(scope.work) {
    if let Err(problem) = killed { fail f"cannot end the processes in {scope.work}: {problem.message}; cannot remove it: {refused.message}" }
    return Err(refused)
  }
}

proc kill_scope(work: Path) [fs, time, error] {
  if "populated 1" in fp"{work}/cgroup.events".read_lines()? {
    fp"{work}/cgroup.kill".write("1")
    wait until "populated 0" in fp"{work}/cgroup.events".read_lines()? within 10s every 10ms
  }
}

proc read_waits(work: Path, waits: Waits) [fs, error] -> Waits {
  var last: Map[Int, Int] = {}
  var total = waits.total
  for line in fp"{work}/cgroup.threads".read_lines() ?? [] {
    # A thread that ended since the listing keeps the wait already counted.
    let fields = (fp"/proc/{line}/schedstat".read_text() ?? "").fields()
    continue when fields.len() < 2
    let thread = line.parse_int() ?? 0
    let waited = fields[1].parse_int() ?? 0
    let before = waits.last.get(thread) ?? 0
    total += if waited >= before { waited - before } else { waited }
    last[thread] = waited
  }
  Waits(last:, total:)
}

pure counter(lines: List[Str], name: Str) -> Result[Int] {
  for line in lines {
    let fields = line.fields()
    return fields[1] as Int when fields.len() == 2 and fields[0] == name
  }
  fail f"no counter {name}"
}

proc pressure(work: Path) [fs, error] -> Result[Int] {
  for line in fp"{work}/cpu.pressure".read_lines()? {
    return line.split("total=")[1] as Int when line.starts_with("some ")
  }
  fail "cpu.pressure has no total"
}

# Waits for `child`, and meanwhile adds up what the threads of `work` waited.
proc finish(child: ProcessHandle, work: Path?) [fs, process, error] -> Result[Ended] {
  var waits = Waits({}, 0)
  while true {
    if let ended = process.wait_timeout([child], SAMPLE)? { return {status: ended.status, waited_ns: waits.total} }
    if work != null { waits = read_waits(work, waits) }
  }
}

## Runs `command` to its end and reports what it and its descendants used.
## `argv` is what the report names. The command's own streams are untouched. A
## command that cannot start fails, and there is no report. Arguments may contain
## secrets; use `measure_private` to omit them from the report.
export proc measure(command: Command, argv: List[Str]) [fs, process, env, time, error] -> Result[Workload, Error] {
  let opened = open_scope()
  let plan = if let Ok(scope) = opened { process.with_cgroup(command, scope.work) } else { command }
  var ended = false
  defer { if let Ok(scope) = opened { if ended { close_scope(scope) } else { abort_scope(scope) } } }
  let sampled: Path? = if let Ok(scope) = opened { if pressure(scope.work) is Err(_) { scope.work } else { null } } else { null }

  let started = time.monotonic()?
  let child = spawn plan?
  let {status, waited_ns} = finish(child, sampled)?
  ended = true
  let wall_us = (time.monotonic()? - started) / 1000
  let usage = status.usage()?
  let signal: Int? = if let Ok(number) = status.signal_number() { number } else { null }
  let common = {format: FORMAT, argv, exit_code: status.shell_code()?, signal, wall_us}

  match opened {
    Ok(scope) => {
      let stat = fp"{scope.work}/cpu.stat".read_lines()?
      let left = fp"{scope.work}/cgroup.procs".read_lines()?.len()
      let populated = counter(fp"{scope.work}/cgroup.events".read_lines()?, "populated")? != 0
      Ok({
        ...common,
        cpu_user_us: observed(counter(stat, "user_usec")?, populated),
        cpu_system_us: observed(counter(stat, "system_usec")?, populated),
        cpu_pressure_us: if let Ok(total) = pressure(scope.work) { observed(total, populated) } else { unavailable("this kernel does not report pressure") },
        cpu_wait_us: if sampled != null { partial(waited_ns / 1000, "threads in nested cgroups and threads that ended between samples of 100 ms are missing") } else { unavailable("not sampled where the kernel reports pressure") },
        peak_memory_bytes: if let note = scope.note { partial(usage.max_rss_bytes, f"the largest single process; {note}") } else { observed(fp"{scope.work}/memory.peak".read_text()?.trim() as Int, populated) },
        left_running: if ! populated { complete(0) } else { partial(left, f"processes still run in {scope.work}; the count excludes nested cgroups and figures stop at the program's end") },
      })
    }
    Err(problem) => {
      let why = f"counts only descendants that were waited for: {problem.message}"
      Ok({
        ...common,
        cpu_user_us: partial(usage.user_ns / 1000, why),
        cpu_system_us: partial(usage.system_ns / 1000, why),
        cpu_pressure_us: unavailable(problem.message),
        cpu_wait_us: unavailable(problem.message),
        peak_memory_bytes: partial(usage.max_rss_bytes, f"the largest single process; {problem.message}"),
        left_running: unavailable(problem.message),
      })
    }
  }
}

## Measures `command` without including its arguments in the report.
export proc measure_private(command: Command) [fs, process, env, time, error] -> Result[Workload, Error] {
  measure(command, [])
}
