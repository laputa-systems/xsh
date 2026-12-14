##! The resource diagnostics of a focused workload.
##!
##! The container driver brackets the workload with two cgroup snapshots and
##! reports `diagnostic` of the window, or why there is none. The host
##! decides with `checked` whether a reported payload is well formed; a payload
##! that is not becomes an incomplete diagnostic. Diagnostics never gate
##! correctness and never claim performance.
##!
##! This is the port of the diagnostic parts of `dev/performance/focused.py`
##! and of the Python driver it ran in the container. The driver is an XSH
##! process now, so the declared workers are the container's init, the XSH
##! driver and the workload (Python declared `python_driver`).

use performance.resources

## The scope of every focused diagnostic: one fresh container per case.
export const SCOPE = "fresh_case_container_including_driver_init_workers"

## The processes that a focused case starts in its container, and how many.
export const DECLARED_WORKERS: Map[Int] = {container_init: 1, xsh_driver: 1, xsh_workload: 1}

const AUTHORITY = "diagnostic_only"

# The fields of a case window, which a complete or incomplete observation must
# all carry.
const OBSERVATION_FIELDS = [
  "cpu_max",
  "cpu_throttled_ns",
  "cpu_throttled_periods",
  "cpu_usage_ns",
  "cpuset_cpus_effective",
  "declared_workers",
  "identity",
  "memory_events_delta",
  "memory_events_hierarchical",
  "memory_max",
  "memory_peak_sample_bytes",
  "memory_stat_boundary",
  "observed_cgroup_tasks_current",
  "observed_cgroup_tasks_peak",
  "observer_peak_rss_bytes",
  "pressure_accounting_enabled",
  "pressure_stall_us",
  "scope",
  "telemetry_complete",
  "violations",
]

const IDENTITY_FIELDS = ["device", "inode", "membership", "namespace_inode"]

const COUNTER_FIELDS = [
  "memory_peak_sample_bytes",
  "cpu_usage_ns",
  "cpu_throttled_ns",
  "cpu_throttled_periods",
  "observed_cgroup_tasks_peak",
  "observed_cgroup_tasks_current",
  "observer_peak_rss_bytes",
]

# The declared workers as a list of `[name, count]` pairs.
const DECLARED_TEXT = "[[\"container_init\",1],[\"xsh_driver\",1],[\"xsh_workload\",1]]"

const OOM_EVENTS = ["oom", "oom_kill", "oom_group_kill"]

const ENVELOPE_FIELDS = ["authority", "schema", "scope", "status"]

# The character classes of Python's `str.isspace` that an ASCII name can hold.
const SPACE = " \t\n\u{b}\u{c}\r\u{1c}\u{1d}\u{1e}\u{1f}"

const UNAVAILABLE_KINDS = ["unsupported", "incomplete"]

const MALFORMED = "resource diagnostic payload is malformed"

pure object(value: Any) -> Map[Any]? {
  if let Ok(found) = value.require(Map[Any]) { found } else { null }
}

pure field(table: Map[Any], name: Str) -> Any {
  table.get(name) ?? null
}

# An integer that is not a Bool and is not negative.
pure natural(value: Any) -> Bool {
  if let Ok(number) = value.require(Int) { number >= 0 } else { false }
}

pure nonempty_text(value: Any) -> Bool {
  if let Ok(text) = value.require(Str) { text != "" } else { false }
}

# `{availability, reason}` with a known availability and a reason.
pure unavailable(value: Any) -> Bool {
  guard let table = object(value) else { return false }
  guard table.keys() == ["availability", "reason"] else { return false }
  let kind = field(table, "availability").require(Str) ?? ""
  kind in UNAVAILABLE_KINDS and nonempty_text(field(table, "reason"))
}

# A counter, or when the observation is incomplete, why there is none.
pure counter(value: Any, complete: Bool) -> Bool {
  natural(value) or (! complete and unavailable(value))
}

# An ASCII name without whitespace.
pure token(name: Str) -> Bool {
  guard name != "" and name.byte_len() == name.count_chars() else { return false }
  for character in name {
    return false when character in SPACE
  }

  true
}

# A file of named counters. A complete observation needs every `required`
# name; `filled` rejects an empty file.
pure counters(value: Any, required: List[Str], complete: Bool, filled: Bool) -> Bool {
  return ! complete when unavailable(value)
  guard let table = object(value) else { return false }
  return false when filled and table.keys().is_empty()
  if complete {
    for name in required {
      return false when name not in table.keys()
    }
  }

  for {key: name, value: count} in table {
    return false unless token(name) and natural(count)
  }

  true
}

# A setting that is on in a complete observation and on, off or unavailable in
# an incomplete one.
pure setting(value: Any, complete: Bool) -> Bool {
  if complete { value == true } else { value is Bool or unavailable(value) }
}

# A limit in the form the kernel writes it, or an unavailable one when the
# observation is incomplete.
pure limit(value: Any, valid: Bool, complete: Bool) -> Bool {
  valid or (! complete and unavailable(value))
}

pure text_of(value: Any) -> Str? {
  if let Ok(text) = value.require(Str) { text } else { null }
}

pure identity_valid(value: Any) -> Bool {
  guard let table = object(value) else { return false }
  guard table.keys() == IDENTITY_FIELDS else { return false }
  for name in ["device", "inode", "namespace_inode"] {
    return false unless natural(field(table, name))
  }

  guard let membership = text_of(field(table, "membership")) else { return false }
  match resources.absolute_posix_path(membership) {
    path is Str => path == membership
    _ is resources.Unavailable => false
  }
}

pure pressure_valid(value: Any, complete: Bool) -> Bool {
  guard let table = object(value) else { return false }
  guard table.keys() == ["cpu", "io", "memory"] else { return false }
  for {value: stall} in table {
    if unavailable(stall) {
      return false when complete
    } else {
      guard let parts = object(stall) else { return false }
      guard parts.keys() == ["full", "some"] else { return false }
      for {value: count} in parts {
        return false unless counter(count, complete)
      }
    }
  }

  true
}

# The violation lines that the oom deltas of `events` require.
pure expected_violations(events: Any) -> List[Str] {
  guard let table = object(events) else { return [] }
  collect {
    for name in OOM_EVENTS {
      if let Ok(count) = field(table, name).require(Int) {
        yield f"memory.events {name} increased by {count}" when count > 0
      }
    }
  }
}

pure workers_declared(value: Any) -> Bool {
  guard let workers = value.require(List[Any]) else { return false }
  (json.encode(workers) ?? "") == DECLARED_TEXT
}

## Whether `value` is a case window that is as complete as `complete` says,
## with every field the kernel can report well formed and the violations
## exactly those of the memory events.
export pure valid_observation(value: Any, complete: Bool) -> Bool {
  guard let table = object(value) else { return false }
  guard table.keys() == OBSERVATION_FIELDS else { return false }
  return false unless identity_valid(field(table, "identity"))
  return false unless field(table, "scope") == SCOPE
  return false unless field(table, "telemetry_complete") == complete
  return false unless setting(field(table, "memory_events_hierarchical"), complete)
  return false unless setting(field(table, "pressure_accounting_enabled"), complete)
  for name in COUNTER_FIELDS {
    return false unless counter(field(table, name), complete)
  }

  let cpu = text_of(field(table, "cpu_max"))
  let memory = text_of(field(table, "memory_max"))
  let cpuset = text_of(field(table, "cpuset_cpus_effective"))
  return false unless limit(
    field(table, "cpu_max"),
    if let text = cpu {
      resources.valid_cpu_limit(text)
    } else {
      false
    },
    complete,
  )
  return false unless limit(
    field(table, "memory_max"),
    if let text = memory {
      resources.valid_memory_limit(text)
    } else {
      false
    },
    complete,
  )
  return false unless limit(
    field(table, "cpuset_cpus_effective"),
    if let text = cpuset {
      resources.valid_cpuset(text)
    } else {
      false
    },
    complete,
  )
  let events = field(table, "memory_events_delta")
  return false unless counters(events, OOM_EVENTS, complete, true)
  return false unless counters(field(table, "memory_stat_boundary"), [], complete, true)
  return false unless pressure_valid(field(table, "pressure_stall_us"), complete)
  return false unless workers_declared(field(table, "declared_workers"))
  guard let reported = field(table, "violations").require(List[Str]) else { return false }
  return false when reported |> any . == ""
  reported == expected_violations(events)
}

# The diagnostic of a payload that is not well formed.
pure malformed() -> Any {
  {schema: 1, authority: AUTHORITY, scope: SCOPE, status: "incomplete", reason: MALFORMED}
}

## The diagnostic that `value` reports, or an incomplete one that says the
## payload is malformed.
export pure checked(value: Any) -> Any {
  guard let table = object(value) else { return malformed() }
  guard field(table, "schema") is Int and field(table, "schema") == 1 else { return malformed() }
  guard field(table, "authority") == AUTHORITY and field(table, "scope") == SCOPE else { return malformed() }
  let status = field(table, "status")
  let with_observation = [@ENVELOPE_FIELDS, "observation"] |> sort
  let with_reason = [@ENVELOPE_FIELDS, "reason"] |> sort
  if status == "complete" and table.keys() == with_observation and valid_observation(field(table, "observation"), true) {
    return value
  }

  if status == "incomplete" {
    return value when table.keys() == with_reason and nonempty_text(field(table, "reason"))
    return value when table.keys() == with_observation and valid_observation(field(table, "observation"), false)
  }

  malformed()
}

pure observed(status: Str, observation: Any) -> Any {
  {schema: 1, authority: AUTHORITY, scope: SCOPE, status: status, observation: observation}
}

pure explained(reason: Str) -> Any {
  {schema: 1, authority: AUTHORITY, scope: SCOPE, status: "incomplete", reason: reason}
}

## The diagnostic of the window between two snapshots: complete when every
## value was observed, incomplete with the observation when some were not, and
## incomplete with the reason when the snapshots do not describe one window.
export proc diagnostic(
  before: resources.CgroupSnapshot,
  after: resources.CgroupSnapshot,
) [error] -> Result[Any, Error] {
  match resources.validate_case_window(before, after, DECLARED_WORKERS, .FreshCaseContainer) {
    Ok(window) => {
      let observation = json.decode(resources.case_json(window)?)?
      Ok(observed(if window.telemetry_complete { "complete" } else { "incomplete" }, observation))
    }
    Err(resources.ResourceWindowError.Invalid {message}) => Ok(explained(message))
    Err(failure) => Err(failure)
  }
}
