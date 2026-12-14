##! Cgroup v2 resource observations of one performance case.
##!
##! `capture_current_cgroup` reads the process's unified cgroup membership from
##! `/proc/self/cgroup`, maps it through the cgroup2 mounts in
##! `/proc/self/mountinfo` to a visible directory, and reads that group's
##! memory, CPU, pids and pressure files. `validate_case_window` checks two
##! snapshots taken around one case and reports the case's counter deltas.
##!
##! A value that cannot be read never becomes zero: it is an `Unavailable`
##! record that says whether the kernel does not offer it (`unsupported`) or the
##! observation was malformed or changed (`incomplete`), and any such value in a
##! required field makes the window's telemetry incomplete. `capture` takes the
##! `/proc` root, so tests can run it on a fake tree; the cgroup paths come from
##! that tree's mountinfo. This is the port of `dev/performance/resources.py`.

## Why a value is unavailable: the kernel does not offer it, or the observation
## was malformed or changed while it was read.
export enum Availability: Str { Unsupported = "unsupported", Incomplete = "incomplete" }

## A value that could not be observed, and why.
export type Unavailable = {availability: Availability, reason: Str}

## A kernel counter, or why it is unavailable.
export type Counter = Union[Int, Unavailable]

## A file of named kernel counters, or why it is unavailable.
export type Counters = Union[Map[Int], Unavailable]

## An on/off kernel setting, or why it is unavailable.
export type Toggle = Union[Bool, Unavailable]

## A resource limit as the kernel writes it, or why it is unavailable.
export type Limit = Union[Str, Unavailable]

## Which processes the observed cgroup holds: only the case (with the
## container's init, the driver and the workers it starts), or a container
## shared by several cases.
export enum GroupScope: Str { FreshCaseContainer = "fresh_case_container_including_driver_init_workers", SharedContainer = "shared_container_aggregate" }

## The two snapshots do not describe one case of one cgroup.
export error ResourceWindowError = Invalid

## The cgroup directory and namespace that a snapshot observed.
export type CgroupIdentity = {device: Int, inode: Int, namespace_inode: Int, membership: Str}

## The cgroup identity, or why it is unavailable.
export type Identity = Union[CgroupIdentity, Unavailable]

## The pressure totals of each of `cpu`, `memory` and `io`.
export type Pressure = Map[Counters]

## One observation of the current cgroup and of the observing process.
export type CgroupSnapshot = {
  identity: Identity,
  memory_events_hierarchical: Toggle,
  pressure_accounting_enabled: Toggle,
  memory_peak_bytes: Counter,
  memory_current_bytes: Counter,
  memory_max: Limit,
  memory_stat: Counters,
  memory_events: Counters,
  cpu_stat: Counters,
  cpu_max: Limit,
  cpuset_cpus_effective: Limit,
  pids_current: Counter,
  pids_peak: Counter,
  pressure: Pressure,
  observer_pid: Int,
  observer_rss_bytes: Counter,
  observer_peak_rss_bytes: Counter,
}

## A process kind that the controller declares, and how many it starts.
export type DeclaredWorker = {name: Str, count: Int}

## The resources of one case window.
export type CaseResources = {
  scope: GroupScope,
  identity: CgroupIdentity,
  memory_events_hierarchical: Toggle,
  pressure_accounting_enabled: Toggle,
  memory_peak_sample_bytes: Counter,
  cpu_usage_ns: Counter,
  cpu_throttled_ns: Counter,
  cpu_throttled_periods: Counter,
  cpu_max: Limit,
  memory_max: Limit,
  cpuset_cpus_effective: Limit,
  memory_events_delta: Counters,
  pressure_stall_us: Pressure,
  declared_workers: List[DeclaredWorker],
  observed_cgroup_tasks_peak: Counter,
  observed_cgroup_tasks_current: Counter,
  observer_peak_rss_bytes: Counter,
  memory_stat_boundary: Counters,
  violations: List[Str],
  telemetry_complete: Bool,
}

## Runs between the first and the final reads of a snapshot, with the `/proc`
## root. Tests use it to change the tree while a snapshot is taken.
export type Midpoint = proc(proc_root: Path) [fs, env, error] -> Result[Unit, Error]

type Text = Union[Str, Unavailable]

type Location = {path: Path, memory_events_hierarchical: Toggle}

type Located = Union[Location, Unavailable]

type Candidate = {depth: Int, path: Path, hierarchy: Toggle}

type Observer = {rss: Counter, peak: Counter}

type Cell = Union[Str, Int]

const PRESSURE_NAMES = ["cpu", "memory", "io"]

# The errnos that mean the kernel does not offer a file: ENOENT, EACCES, EPERM,
# ENODEV and EOPNOTSUPP. Any other read failure is incomplete.
const UNSUPPORTED_ERRNOS = [2, 13, 1, 19, 95]

# Python's `str.isspace` over ASCII.
const SPACE = " \t\n\u{b}\u{c}\r\u{1c}\u{1d}\u{1e}\u{1f}"

# Python's `str.splitlines` boundaries over ASCII, after `\r\n`.
const LINE_BREAKS = "\n\r\u{b}\u{c}\u{1c}\u{1d}\u{1e}"

const DIGITS = "0123456789"

# The largest Int. Python's unbounded `int` has no limit; a kernel counter or
# product beyond this is reported as incomplete, never as a wrapped or zero
# value.
const MAX_INT = 9223372036854775807

pure missing(reason: Str, incomplete = false) -> Unavailable {
  Unavailable(availability: if incomplete { .Incomplete } else { .Unsupported }, reason:)
}

# The words of `text` split at runs of whitespace, as Python's `str.split()`.
pure words(text: Str) -> List[Str] {
  var current = ""
  var inside = false
  let result: List[Str] = collect {
    for character in text {
      if character in SPACE {
        if inside {
          yield current
          current = ""
          inside = false
        }
      } else {
        current += character
        inside = true
      }
    }

    yield current when inside
  }
  result
}

# The lines of `text`, as Python's `str.splitlines()`.
pure lines_of(text: Str) -> List[Str] {
  var current = ""
  var after_cr = false
  let result: List[Str] = collect {
    for character in text {
      if after_cr and character == "\n" {
        after_cr = false
        continue
      }

      after_cr = character == "\r"
      if character in LINE_BREAKS {
        yield current
        current = ""
      } else {
        current += character
      }
    }

    yield current when current != ""
  }
  result
}

# `text` without leading and trailing whitespace, as Python's `str.strip()`.
pure stripped(text: Str) -> Str {
  let characters = [character for character in text]
  var start = 0
  var end = characters.len()
  while start < end and characters[start] in SPACE {
    start += 1
  }

  while end > start and characters[end - 1] in SPACE {
    end -= 1
  }

  characters[start..end].join("")
}

# Whether `text` is a nonempty run of ASCII digits, as `isascii() and isdecimal()`.
pure decimal(text: Str) -> Bool {
  return false when text == ""
  for character in text {
    return false when character not in DIGITS
  }

  true
}

# The OS description of a failed host operation, as Python's `strerror`.
pure strerror(failure: Error) -> Str {
  let parts = rx"^(?s:.*): ([^:]*) \(os error [0-9]+\)$".captures(failure.message)
  return failure.message when parts.len() != 2
  parts[1]
}

proc read_value(file: Path) [fs] -> Text {
  match file.read_bytes() {
    Ok(data) => {
      guard let text = data.utf8() else { return missing(f"{file.name()}: non-ASCII kernel counter", incomplete: true) }
      return missing(f"{file.name()}: non-ASCII kernel counter", incomplete: true) when text.byte_len() != text.count_chars()
      stripped(text.replace("\r\n", with: "\n").replace("\r", with: "\n"))
    }
    Err(failure) => {
      let unsupported = (failure.errno ?? 0) in UNSUPPORTED_ERRNOS
      missing(f"{file.name()}: {strerror(failure)}", incomplete: ! unsupported)
    }
  }
}

# The value of a run of ASCII digits, or null when `text` is not one or its
# value exceeds the Int range.
pure count_of(text: Str) -> Int? {
  return null unless decimal(text)
  if let Ok(number) = text.parse_int() {
    number
  } else {
    null
  }
}

# Whether the digit run `text` has a nonzero digit, as `int(text) > 0`.
pure positive(text: Str) -> Bool {
  return false unless decimal(text)
  for character in text {
    return true when character != "0"
  }

  false
}

# `text` without its leading zeros.
pure strip_zeros(text: Str) -> Str {
  var start = 0
  while start < text.byte_len() and (text.byte_at(start) ?? 0) == 48 {
    start += 1
  }

  text.byte_slice(start, length: text.byte_len() - start)
}

# Whether the digit run `first` is greater than the digit run `second`, as
# `int(first) > int(second)` without the Int range.
pure digits_greater(first: Str, second: Str) -> Bool {
  let left = strip_zeros(first)
  let right = strip_zeros(second)
  return left.byte_len() > right.byte_len() when left.byte_len() != right.byte_len()
  left > right
}

proc integer(file: Path) [fs] -> Counter {
  match read_value(file) {
    value is Str => {
      guard let number = count_of(value) else {
        return missing(f"{file.name()}: expected a nonnegative integer", incomplete: true)
      }
      number
    }
    problem is Unavailable => problem
  }
}

proc toggle(file: Path) [fs] -> Toggle {
  match read_value(file) {
    value is Str => {
      return missing(f"{file.name()}: expected 0 or 1", incomplete: true) when value not in ["0", "1"]
      value == "1"
    }
    problem is Unavailable => problem
  }
}

## Whether `value` is a cgroup `memory.max` value: `max` or a byte count.
export pure valid_memory_limit(value: Str) -> Bool {
  value == "max" or decimal(value)
}

## Whether `value` is a cgroup `cpu.max` value: a positive quota or `max`, and a
## positive period.
export pure valid_cpu_limit(value: Str) -> Bool {
  let fields = words(value)
  return false when fields.len() != 2
  (fields[0] == "max" or positive(fields[0])) and positive(fields[1])
}

proc limit(file: Path, cpu_limit = false) [fs] -> Limit {
  match read_value(file) {
    value is Str => {
      let valid = if cpu_limit { valid_cpu_limit(value) } else { valid_memory_limit(value) }
      return value when valid
      missing(f"{file.name()}: malformed resource limit", incomplete: true)
    }
    problem is Unavailable => problem
  }
}

## Whether `value` is a CPU list such as `0-3,8`, with no descending range.
export pure valid_cpuset(value: Str) -> Bool {
  return false unless rx"^[0-9]+(-[0-9]+)?(,[0-9]+(-[0-9]+)?)*$".matches(value)
  for item in value.split(",") {
    let bounds = item.split("-")
    return false when bounds.len() == 2 and digits_greater(bounds[0], bounds[1])
  }

  true
}

proc cpuset(file: Path) [fs] -> Limit {
  match read_value(file) {
    value is Str => {
      return value when valid_cpuset(value)
      missing(f"{file.name()}: malformed effective CPU set", incomplete: true)
    }
    problem is Unavailable => problem
  }
}

proc counters(file: Path) [fs] -> Counters {
  let text = match read_value(file) {
    value is Str => value,
    problem is Unavailable => { return problem },
  }
  var result: Map[Int] = {}
  for line in lines_of(text) {
    let fields = words(line)
    if fields.len() != 2 or fields[0] in result or ! decimal(fields[1]) {
      return missing(f"{file.name()}: malformed or duplicate counter", incomplete: true)
    }

    guard let count = count_of(fields[1]) else {
      return missing(f"{file.name()}: counter exceeds the 64-bit range", incomplete: true)
    }

    result[fields[0]] = count
  }

  return missing(f"{file.name()}: empty counters", incomplete: true) when result.is_empty()
  result
}

proc pressure_totals(file: Path) [fs] -> Counters {
  let text = match read_value(file) {
    value is Str => value,
    problem is Unavailable => { return problem },
  }
  var result: Map[Int] = {}
  for line in lines_of(text) {
    let fields = words(line)
    if fields.is_empty() or fields[0] not in ["some", "full"] or fields[0] in result {
      return missing(f"{file.name()}: malformed or duplicate pressure row", incomplete: true)
    }

    let totals = [word[6..] for word in fields[1..] if word.starts_with("total=")]
    if totals.len() != 1 or ! decimal(totals[0]) {
      return missing(f"{file.name()}: missing pressure total", incomplete: true)
    }

    guard let total = count_of(totals[0]) else {
      return missing(f"{file.name()}: pressure total exceeds the 64-bit range", incomplete: true)
    }

    result[fields[0]] = total
  }

  if "some" not in result or "full" not in result {
    return missing(f"{file.name()}: incomplete some/full pressure totals", incomplete: true)
  }

  result
}

proc observer_memory(proc_root: Path) [fs] -> Observer {
  let text = match read_value(fp"{proc_root}/self/status") {
    value is Str => value,
    problem is Unavailable => { return Observer(rss: problem, peak: problem) },
  }
  var values: Map[Int] = {}
  for line in lines_of(text) {
    let fields = words(line)
    if ! fields.is_empty() and fields[0] in ["VmRSS:", "VmHWM:"] {
      if fields[0] in values or fields.len() != 3 or fields[2] != "kB" or ! decimal(fields[1]) {
        let problem = missing("observer status: malformed RSS", incomplete: true)
        return Observer(rss: problem, peak: problem)
      }

      let kilobytes = count_of(fields[1]) ?? MAX_INT
      if kilobytes > MAX_INT / 1024 {
        let problem = missing("observer status: RSS exceeds the 64-bit range", incomplete: true)
        return Observer(rss: problem, peak: problem)
      }

      values[fields[0]] = kilobytes * 1024
    }
  }

  let rss: Counter = if "VmRSS:" in values { values["VmRSS:"] } else { missing("observer VmRSS unavailable") }
  let peak: Counter = if "VmHWM:" in values { values["VmHWM:"] } else { missing("observer VmHWM unavailable") }
  Observer(rss:, peak:)
}

## `value` when it is an absolute cgroup path with no empty, `.` or `..`
## component, or why it is not.
export pure absolute_posix_path(value: Str) -> Text {
  return missing("cgroup path is not absolute", incomplete: true) when ! value.starts_with("/") or "\0" in value
  if value != "/" {
    for part in value.split("/")[1..] {
      return missing("cgroup path is not canonical", incomplete: true) when part in ["", ".", ".."]
    }
  }

  value
}

# The path that mountinfo writes with octal escapes for space, tab, newline and
# backslash.
pure decode_mountinfo_path(value: Str) -> Text {
  let characters = [character for character in value]
  var decoded = ""
  var index = 0
  while index < characters.len() {
    guard characters[index] == "\\" else {
      decoded += characters[index]
      index += 1
      continue
    }

    let escape = characters[index + 1..index + 4].join("")
    decoded += match escape {
      "040" => " ",
      "011" => "\t",
      "012" => "\n",
      "134" => "\\",
      else => { return missing("mountinfo contains an invalid path escape", incomplete: true) },
    }
    index += 4
  }

  decoded
}

proc unified_membership(proc_root: Path) [fs] -> Text {
  let text = match read_value(fp"{proc_root}/self/cgroup") {
    value is Str => value,
    problem is Unavailable => { return problem },
  }
  let memberships: List[Str] = collect {
    for line in lines_of(text) {
      let fields = line.split(":", maxsplit: 2)
      return missing("malformed process cgroup membership", incomplete: true) when fields.len() != 3
      yield fields[2] when fields[0] == "0" and fields[1] == ""
    }
  }
  if memberships.len() != 1 {
    return missing("unified cgroup v2 membership unavailable", incomplete: memberships.len() > 1)
  }

  match absolute_posix_path(memberships[0]) {
    value is Str => value
    problem is Unavailable => problem
  }
}

# The components of a canonical absolute path after the root.
pure components(value: Str) -> List[Str] {
  return [] when value == "/"
  value.split("/")[1..]
}

proc located_path(proc_root: Path, membership: Str) [fs] -> Located {
  let mountinfo = match read_value(fp"{proc_root}/self/mountinfo") {
    value is Str => value,
    problem is Unavailable => { return problem },
  }
  let member = match absolute_posix_path(membership) {
    value is Str => components(value),
    problem is Unavailable => { return problem },
  }
  var cgroup2_mount_seen = false
  let candidates: List[Candidate] = collect {
    for line in lines_of(mountinfo) {
      let separator = line.find(" - ")
      let before = if let at = separator { line.byte_slice(0, length: at) } else { line }
      let after = if let at = separator { line.byte_slice(at + 3, length: line.byte_len() - at - 3) } else { "" }
      let fields = words(before)
      let filesystem = words(after)
      if separator == null or fields.len() < 6 or filesystem.is_empty() {
        return missing("malformed process mountinfo", incomplete: true)
      }

      continue when filesystem[0] != "cgroup2"
      cgroup2_mount_seen = true
      let root_text = decode_mountinfo_path(fields[3])
      let mount_text = decode_mountinfo_path(fields[4])
      let mount_root = match root_text {
        value is Str => absolute_posix_path(value),
        problem is Unavailable => { return problem },
      }
      let mount_point = match mount_text {
        value is Str => absolute_posix_path(value),
        problem is Unavailable => { return problem },
      }
      let root = match mount_root {
        value is Str => components(value),
        problem is Unavailable => { return problem },
      }
      let point = match mount_point {
        value is Str => value,
        problem is Unavailable => { return problem },
      }
      var hierarchy: Toggle = missing("cgroup2 super-options unavailable", incomplete: true)
      if filesystem.len() >= 3 and filesystem[2] != "" {
        let super_options = filesystem[2].split(",")
        hierarchy = if "" in super_options {
          missing("cgroup2 super-options malformed", incomplete: true)
        } else {
          "memory_localevents" not in super_options
        }
      }

      continue when member.len() < root.len() or member[0..root.len()] != root
      let relative = member[root.len()..]
      let joined = if relative.is_empty() {
        point
      } else if point == "/" {
        "/" + relative.join("/")
      } else {
        point + "/" + relative.join("/")
      }
      yield Candidate(depth: root.len() + 1, path: fp"{joined}", hierarchy:)
    }
  }
  if candidates.is_empty() {
    return missing("no visible cgroup2 mount") unless cgroup2_mount_seen
    return missing("process cgroup membership is outside visible cgroup2 mounts", incomplete: true)
  }

  let specificity = candidates |> map .depth |> fold(0) { |most, depth| if depth > most { depth } else { most } }
  let selected = candidates |> where .depth == specificity
  var identities = []
  for candidate in selected {
    match fs.stat(candidate.path, follow_symlinks: true) {
      Ok(info) => {
        let identity = f"{info.dev}:{info.ino}"
        identities += [identity] when identity not in identities
      }
      Err(failure) => return missing(f"cgroup path unavailable: {strerror(failure)}", incomplete: true)
    }
  }

  return missing("process cgroup maps to ambiguous visible mounts", incomplete: true) when identities.len() != 1
  let first = selected[0].hierarchy
  let agreed = selected |> all .hierarchy == first
  let hierarchy: Toggle = if agreed { first } else { missing("cgroup2 mount super-options disagree", incomplete: true) }
  Location(selected[0].path, hierarchy)
}

# Whether `value` is the flag `wanted`, not an unavailable value.
pure flag_is(value: Toggle, wanted: Bool) -> Bool {
  if let flag is Bool = value {
    flag == wanted
  } else {
    false
  }
}

pure stable_toggle(before: Toggle, after: Toggle, label: Str) -> Toggle {
  return before when before == after
  missing(f"{label} changed or became unavailable during the case", incomplete: true)
}

pure each_pressure(value: Counters) -> Pressure {
  var result: Pressure = {name: value for name in PRESSURE_NAMES}
  result
}

pure absent(snapshot_identity: Identity, problem: Unavailable, observer: Observer, pid: Int) -> CgroupSnapshot {
  CgroupSnapshot(
    identity: snapshot_identity,
    memory_events_hierarchical: problem,
    pressure_accounting_enabled: problem,
    memory_peak_bytes: problem,
    memory_current_bytes: problem,
    memory_max: problem,
    memory_stat: problem,
    memory_events: problem,
    cpu_stat: problem,
    cpu_max: problem,
    cpuset_cpus_effective: problem,
    pids_current: problem,
    pids_peak: problem,
    pressure: each_pressure(problem),
    observer_pid: pid,
    observer_rss_bytes: observer.rss,
    observer_peak_rss_bytes: observer.peak,
  )
}

## A snapshot of the cgroup that `{proc_root}/self` belongs to. `midpoint`
## runs after the first reads and before the reads that recheck them.
export proc capture(
  proc_root: Path,
  midpoint: Midpoint? = null,
) [fs, process, env, error] -> Result[CgroupSnapshot, Error] {
  let pid = process.current_pid()?
  let membership = unified_membership(proc_root)
  let member = match membership {
    value is Str => value,
    problem is Unavailable => {
      return Ok(absent(problem, problem, observer_memory(proc_root), pid))
    },
  }
  let location = match located_path(proc_root, member) {
    value is Location => value,
    problem is Unavailable => {
      return Ok(absent(problem, problem, observer_memory(proc_root), pid))
    },
  }
  let namespace_file = fp"{proc_root}/self/ns/cgroup"
  let cgroup_path = location.path
  var identity: Identity = missing("cgroup identity unavailable", incomplete: true)
  var initial = ""
  match try { [fs.stat(cgroup_path, follow_symlinks: true)?, fs.stat(namespace_file, follow_symlinks: true)?] } {
    Ok(infos) => {
      initial = f"{infos[0].dev}:{infos[0].ino}:{infos[1].ino}"
      identity = CgroupIdentity(
        device: infos[0].dev,
        inode: infos[0].ino,
        namespace_inode: infos[1].ino,
        membership: member,
      )
    }
    Err(failure) => {
      let problem = missing(f"cgroup identity: {strerror(failure)}", incomplete: true)
      return Ok(absent(problem, problem, observer_memory(proc_root), pid))
    }
  }

  var memory_events_hierarchical = location.memory_events_hierarchical
  var pressure_accounting_enabled = toggle(fp"{cgroup_path}/cgroup.pressure")
  let observer = observer_memory(proc_root)
  let memory_peak = integer(fp"{cgroup_path}/memory.peak")
  let memory_current = integer(fp"{cgroup_path}/memory.current")
  let memory_max = limit(fp"{cgroup_path}/memory.max")
  let memory_stat = counters(fp"{cgroup_path}/memory.stat")
  var memory_events: Counters = match memory_events_hierarchical {
    problem is Unavailable => problem,
    hierarchical is Bool => {
      if hierarchical {
        counters(fp"{cgroup_path}/memory.events")
      } else {
        missing("memory_localevents makes memory.events local-only", incomplete: true)
      }
    },
  }
  let cpu_stat = counters(fp"{cgroup_path}/cpu.stat")
  let cpu_max = limit(fp"{cgroup_path}/cpu.max", cpu_limit: true)
  let cpuset_value = cpuset(fp"{cgroup_path}/cpuset.cpus.effective")
  let pids_current = integer(fp"{cgroup_path}/pids.current")
  let pids_peak = integer(fp"{cgroup_path}/pids.peak")
  var pressure: Pressure = match pressure_accounting_enabled {
    problem is Unavailable => each_pressure(problem),
    enabled is Bool => {
      if enabled {
        var totals: Pressure = {name: pressure_totals(fp"{cgroup_path}/{name}.pressure") for name in PRESSURE_NAMES}
        totals
      } else {
        each_pressure(missing("cgroup PSI accounting is disabled"))
      }
    },
  }
  if let hook = midpoint {
    hook(proc_root)
  }

  match try { [fs.stat(cgroup_path, follow_symlinks: true)?, fs.stat(namespace_file, follow_symlinks: true)?] } {
    Ok(infos) => {
      if f"{infos[0].dev}:{infos[0].ino}:{infos[1].ino}" != initial {
        identity = missing("cgroup identity changed during snapshot", incomplete: true)
      }
    }
    Err(failure) => identity = missing(f"cgroup identity: {strerror(failure)}", incomplete: true)
  }

  match located_path(proc_root, member) {
    problem is Unavailable => {
      identity = missing("cgroup mount mapping became unavailable during snapshot", incomplete: true)
      memory_events_hierarchical = problem
      memory_events = problem
    }
    final is Location => {
      if final.path != cgroup_path {
        identity = missing("cgroup mount mapping changed during snapshot", incomplete: true)
        let problem = missing("memory.events subtree attribution changed during snapshot", incomplete: true)
        memory_events_hierarchical = problem
        memory_events = problem
      } else {
        memory_events_hierarchical = stable_toggle(
          memory_events_hierarchical,
          final.memory_events_hierarchical,
          "memory.events subtree attribution",
        )
        if ! flag_is(memory_events_hierarchical, true) {
          memory_events = if let problem is Unavailable = memory_events_hierarchical {
            problem
          } else {
            missing("memory_localevents makes memory.events local-only", incomplete: true)
          }
        }
      }
    }
  }

  let final_pressure_accounting = toggle(fp"{cgroup_path}/cgroup.pressure")
  pressure_accounting_enabled = stable_toggle(
    pressure_accounting_enabled,
    final_pressure_accounting,
    "cgroup PSI accounting",
  )
  if ! flag_is(pressure_accounting_enabled, true) {
    pressure = if let problem is Unavailable = pressure_accounting_enabled {
      each_pressure(problem)
    } else {
      each_pressure(missing("cgroup PSI accounting is disabled"))
    }
  }

  let final_membership = unified_membership(proc_root)
  if final_membership != membership {
    identity = missing("process cgroup membership changed or became unavailable during snapshot", incomplete: true)
  }

  CgroupSnapshot(
    identity:,
    memory_events_hierarchical:,
    pressure_accounting_enabled:,
    memory_peak_bytes: memory_peak,
    memory_current_bytes: memory_current,
    memory_max:,
    memory_stat:,
    memory_events:,
    cpu_stat:,
    cpu_max:,
    cpuset_cpus_effective: cpuset_value,
    pids_current:,
    pids_peak:,
    pressure:,
    observer_pid: pid,
    observer_rss_bytes: observer.rss,
    observer_peak_rss_bytes: observer.peak,
  )
}

## A snapshot of the cgroup of this process.
export proc capture_current_cgroup() [fs, process, env, error] -> Result[CgroupSnapshot, Error] {
  capture(p"/proc")
}

pure delta(before: Counters, after: Counters, label: Str) -> Result[Counters, Error] {
  let initial = match before {
    problem is Unavailable => { return Ok(problem) },
    values is Map[Int] => values,
  }
  let final = match after {
    problem is Unavailable => { return Ok(problem) },
    values is Map[Int] => values,
  }
  if initial.keys() != final.keys() {
    return Ok(missing(f"{label}: counter set changed during the case", incomplete: true))
  }

  var result: Map[Int] = {}
  for {key, value} in initial {
    let later = final.get(key) ?? 0
    return Err(ResourceWindowError.Invalid(f"{label}: cumulative counter decreased")) when later < value
    result[key] = later - value
  }

  Ok(result)
}

pure counter(values: Counters, name: Str, multiplier = 1) -> Counter {
  match values {
    problem is Unavailable => problem
    counts is Map[Int] => {
      guard let count = counts.get(name) else { return missing(f"required counter {name} unavailable") }
      return missing(f"counter {name} exceeds the 64-bit range", incomplete: true) when count > MAX_INT / multiplier
      count * multiplier
    }
  }
}

pure unavailable(value: Any) -> Bool {
  value is Unavailable
}

pure peak_decreased(before: Counter, after: Counter) -> Bool {
  if let first is Int = before {
    if let last is Int = after {
      last < first
    } else {
      false
    }
  } else {
    false
  }
}

pure changed_limit(before: Limit, after: Limit) -> Bool {
  before is Str and after is Str and before != after
}

## Checks that two snapshots observe one case of one cgroup and reports the
## case's counter deltas. A change of cgroup, observer process or limit, a
## decreasing cumulative counter, or an invalid worker declaration fails with
## `ResourceWindowError`.
export proc validate_case_window(
  before: CgroupSnapshot,
  after: CgroupSnapshot,
  declared_workers: Map[Int],
  scope: GroupScope,
) [error] -> Result[CaseResources, Error] {
  let counts = declared_workers.values()
  let nonnegative = counts |> all . >= 0
  let started = counts |> any . > 0
  let workers_valid = nonnegative and started and "" not in declared_workers
  guard workers_valid else {
    return Err(
      ResourceWindowError.Invalid("declared workers require names, nonnegative integer counts and at least one process"),
    )
  }

  let initial_identity = match before.identity {
    problem is Unavailable => {
      return Err(ResourceWindowError.Invalid(f"cgroup identity unavailable: {problem.reason}"))
    },
    value is CgroupIdentity => value,
  }
  let final_identity = match after.identity {
    problem is Unavailable => {
      return Err(ResourceWindowError.Invalid(f"cgroup identity unavailable: {problem.reason}"))
    },
    value is CgroupIdentity => value,
  }
  return Err(ResourceWindowError.Invalid("cgroup identity changed during the case")) when initial_identity != final_identity
  return Err(ResourceWindowError.Invalid("observer process changed during the case")) when before.observer_pid != after.observer_pid
  return Err(ResourceWindowError.Invalid("container memory_max changed during the case")) when changed_limit(
    before.memory_max,
    after.memory_max,
  )
  return Err(ResourceWindowError.Invalid("container cpu_max changed during the case")) when changed_limit(
    before.cpu_max,
    after.cpu_max,
  )
  if changed_limit(before.cpuset_cpus_effective, after.cpuset_cpus_effective) {
    return Err(ResourceWindowError.Invalid("container cpuset_cpus_effective changed during the case"))
  }

  if peak_decreased(before.memory_peak_bytes, after.memory_peak_bytes) {
    return Err(ResourceWindowError.Invalid("container lifetime memory peak decreased"))
  }

  let cpu_delta = delta(before.cpu_stat, after.cpu_stat, "cpu.stat")?
  let memory_events_hierarchical = stable_toggle(
    before.memory_events_hierarchical,
    after.memory_events_hierarchical,
    "memory.events subtree attribution",
  )
  let events: Counters = match memory_events_hierarchical {
    problem is Unavailable => problem,
    hierarchical is Bool => {
      if hierarchical {
        delta(before.memory_events, after.memory_events, "memory.events")?
      } else {
        missing("memory_localevents makes memory.events local-only", incomplete: true)
      }
    },
  }
  let pressure_state = stable_toggle(
    before.pressure_accounting_enabled,
    after.pressure_accounting_enabled,
    "cgroup PSI accounting",
  )
  let pressure_accounting_enabled: Toggle = if flag_is(pressure_state, false) {
    missing("cgroup PSI accounting is disabled")
  } else {
    pressure_state
  }
  var pressure: Pressure = {}
  if flag_is(pressure_accounting_enabled, true) {
    for name in PRESSURE_NAMES {
      let initial: Counters = before.pressure.get(name) ?? missing(f"{name}.pressure unavailable")
      let final: Counters = after.pressure.get(name) ?? missing(f"{name}.pressure unavailable")
      pressure[name] = delta(initial, final, f"{name}.pressure")?
    }
  } else {
    pressure = if let problem is Unavailable = pressure_accounting_enabled {
      each_pressure(problem)
    } else {
      each_pressure(missing("cgroup PSI accounting is disabled"))
    }
  }

  let case_peak_attribution: Counter = match scope {
    FreshCaseContainer => after.memory_peak_bytes,
    SharedContainer => missing("shared container memory peak is not a per-case peak"),
  }
  let usage = counter(cpu_delta, "usage_usec", multiplier: 1000)
  let throttled = counter(cpu_delta, "throttled_usec", multiplier: 1000)
  let periods = counter(cpu_delta, "nr_throttled")
  let violations: List[Str] = collect {
    for name in ["oom", "oom_kill", "oom_group_kill"] {
      if let count is Int = counter(events, name) {
        yield f"memory.events {name} increased by {count}" when count > 0
      }
    }
  }
  let required: List[Any] = [
    case_peak_attribution,
    after.memory_peak_bytes,
    before.memory_peak_bytes,
    before.memory_current_bytes,
    after.memory_current_bytes,
    memory_events_hierarchical,
    pressure_accounting_enabled,
    usage,
    throttled,
    periods,
    counter(events, "oom"),
    counter(events, "oom_kill"),
    counter(events, "oom_group_kill"),
    after.pids_current,
    after.pids_peak,
    after.observer_peak_rss_bytes,
    after.memory_stat,
    after.cpu_max,
    before.cpu_max,
    after.memory_max,
    before.memory_max,
    after.cpuset_cpus_effective,
    before.cpuset_cpus_effective,
  ]
  let pressure_complete = pressure.values() |> all ! unavailable(.)
  let workers = [DeclaredWorker(key, value) for {key, value} in declared_workers]
  CaseResources(
    scope:,
    identity: final_identity,
    memory_events_hierarchical:,
    pressure_accounting_enabled:,
    memory_peak_sample_bytes: after.memory_peak_bytes,
    cpu_usage_ns: usage,
    cpu_throttled_ns: throttled,
    cpu_throttled_periods: periods,
    cpu_max: after.cpu_max,
    memory_max: after.memory_max,
    cpuset_cpus_effective: after.cpuset_cpus_effective,
    memory_events_delta: events,
    pressure_stall_us: pressure,
    declared_workers: workers,
    observed_cgroup_tasks_peak: after.pids_peak,
    observed_cgroup_tasks_current: after.pids_current,
    observer_peak_rss_bytes: after.observer_peak_rss_bytes,
    memory_stat_boundary: after.memory_stat,
    violations:,
    telemetry_complete: pressure_complete and ! (required |> any unavailable(.)),
  )
}

pure worker_pair(worker: DeclaredWorker) -> List[Cell] {
  let name: Cell = worker.name
  let count: Cell = worker.count
  [name, count]
}

## The window as JSON in the shape of Python's `dataclasses.asdict`, with
## sorted keys: declared workers are `[name, count]` pairs.
export pure case_json(resources: CaseResources) -> Result[Str, Error] {
  json.encode({...resources, declared_workers: [worker_pair(worker) for worker in resources.declared_workers]})
}

## The snapshot as JSON in the shape of Python's `dataclasses.asdict`, with
## sorted keys.
export pure snapshot_json(snapshot: CgroupSnapshot) -> Result[Str, Error] {
  json.encode(snapshot)
}
