##! The frozen XSH workload cohort, its helper-trace accounting and its runner.
##!
##! `frozen_workloads` lists the startup, streaming, consolidation package and
##! spawn workloads in the order the R13 cohort fixed, followed by the
##! demanding package ranges. `trace_counts` reconciles one `xsht trace
##! --syscalls` JSONL trace into its syscall total and the number of helper
##! processes that completed. `run_cohort` measures or attributes the cohort
##! through a caller's sampler and writes one report.
##!
##! This is the XSH port of `workloads.py`. The package row shapes are frozen
##! from `bench/consolidation/fixtures.py` and the fresh-source environment from
##! `dev/performance/fresh_source.py`; the test checks both against their
##! sources. The trace reader is a private port of `results.trace_records`.

## Items each streaming workload counts at shapes n, 2n and 4n.
export const STREAM_ITEMS = [65536, 131072, 262144]

## Package rows of the common consolidation fixtures (`PACKAGE_ROW_SHAPES`).
export const PACKAGE_ROW_SHAPES = [2048, 4096, 8192]

## Package rows of the demanding consolidation fixtures.
export const DEMANDING_PACKAGE_ROW_SHAPES = [16384, 32768, 65536]

## The environment that makes every workload prepare its source afresh
## (`fresh_source.ENVIRONMENT`).
export const FRESH_SOURCE_ENVIRONMENT: Map[Str] = {XSH_PREPARED_CACHE: "off"}

const shape_names = ["n", "2n", "4n"]

const trace_total_limit = 134217728

const trace_line_limit = 1048576

const process_kinds = [
  "run.start",
  "run.end",
  "pipeline.enter",
  "pipeline.exit",
  "pipeline.segment.start",
  "pipeline.segment.end",
  "spawn.start",
  "spawn.ready",
  "wait.start",
  "wait.end",
  "spawn.cancel",
]

const handle_kinds = ["spawn.start", "spawn.ready", "wait.start", "wait.end", "spawn.cancel"]

const pipeline_payloads = ["pipeline.end", "pipeline.segment.start", "pipeline.segment.end"]

const event_keys = ["kind", "event_id", "parent_event_id", "payload", "depth"]

## One frozen workload: the script, its arguments, and the exact stdout and
## helper count that a correct run produces.
export type Workload = {
  name: Str,
  family: Str,
  shape: Str,
  script: Path,
  arguments: List[Str],
  expected_stdout: Bytes,
  expected_subprocesses: Int,
}

## A reconciled trace: the syscall total and the completed helpers.
export type TraceCounts = {syscalls: Int, subprocesses: Int}

## The first complete line of the expected stdout, with its line ending, which
## the sampler waits for as the first useful output.
export pure useful_stdout_prefix(case: Workload) -> Result[Bytes, Error] {
  let data = case.expected_stdout
  guard ! data.is_empty() else { fail f"workload has no expected stdout: {case.name}" }
  let newline = data.find(b"\n")
  let carriage = data.find(b"\r")
  let ending = if let at = carriage {
    if let other = newline { if other < at { other } else { at } } else { at }
  } else {
    newline
  }
  guard let end = ending else { return Ok(data) }
  let width = if data.slice(end, length: 2) == b"\r\n" { 2 } else { 1 }
  Ok(data.slice(0, length: end + width))
}

## The command line that runs the workload with `binary`.
export pure argv(case: Workload, binary: Path) -> List[Str] {
  let tail = if case.arguments.is_empty() { [] } else { ["--", @case.arguments] }
  [binary.display(), case.script.display(), @tail]
}

## The records a correct run completes: the streamed count, the JSON rows, or
## the listed lines; null for startup and spawn workloads.
export pure expected_records(case: Workload) -> Result[Int?, Error] {
  if case.family == "streaming" {
    let text = case.expected_stdout as Str
    guard text.starts_with("value=") else { fail f"streaming output lacks value=: {case.name}" }
    return Ok(text["value=".byte_len()..].trim() as Int)
  }

  if case.name.starts_with("json-") {
    return Ok(json.decode(case.expected_stdout as Str)?.require(List[Any])?.len())
  }

  return Ok(case.expected_stdout.lines().len()) when case.family == "filesystem-process"
  Ok(null)
}

proc package_case(
  fixtures: Path,
  source_root: Path,
  script: Str,
  family: Str,
  shape: Str,
  count: Int,
) [fs, error] -> Result[Workload, Error] {
  let root = fp"{fixtures}/{count}"
  Ok(
    Workload(
      name: f"{script}-{shape}",
      family:,
      shape:,
      script: fp"{source_root}/bench/consolidation/xsh/{script}.xsh",
      arguments: [root.display()],
      expected_stdout: fp"{root}/expected/{script}".read_bytes()?,
      expected_subprocesses: 0,
    ),
  )
}

pure wanted(requested: List[Str]?, name: Str) -> Bool {
  guard let names = requested else { return true }
  name in names
}

## The frozen cohort: two startup workloads, the streaming counts at n, 2n
## and 4n, the JSON and directory package workloads at the common shapes,
## 128 spawned helpers, then the demanding package ranges. `fixtures` holds
## one directory per package row count with the expected outputs under
## `expected/`; `source_root` is the checkout. `selected` keeps only the named
## workloads, and every name must exist.
export proc frozen_workloads(
  fixtures: Path,
  source_root: Path,
  selected: List[Str]? = null,
) [fs, error] -> Result[List[Workload], Error] {
  if let names = selected {
    guard ! names.is_empty() else { fail "selected workloads must be nonempty" }
  }

  var cases = [
    Workload(
      name: "startup-trivial",
      family: "startup",
      shape: "common",
      script: fp"{source_root}/bench/stdlib-port/cold_trivial.xsh",
      arguments: [],
      expected_stdout: b"hello\n",
      expected_subprocesses: 0,
    ),
    Workload(
      name: "startup-template",
      family: "startup",
      shape: "demanding",
      script: fp"{source_root}/bench/stdlib-port/cold_template.xsh",
      arguments: [],
      expected_stdout: b"hello xsh\n",
      expected_subprocesses: 0,
    ),
  ]
  cases = [case for case in cases if wanted(selected, case.name)]
  for index in range(shape_names.len()) {
    let shape = shape_names[index]
    let count = STREAM_ITEMS[index]
    for mode in ["count", "map-where"] {
      let name = f"stream-{mode}-{shape}"
      if wanted(selected, name) {
        cases += [
          Workload(
            name:,
            family: "streaming",
            shape:,
            script: fp"{source_root}/bench/stream-stage-cost.xsh",
            arguments: [mode, f"{count}"],
            expected_stdout: bytes.from_text(f"value={count}\n"),
            expected_subprocesses: 0,
          ),
        ]
      }
    }
  }

  for index in range(shape_names.len()) {
    for pair in [["json", "algorithms"], ["directory", "filesystem-process"]] {
      if wanted(selected, f"{pair[0]}-{shape_names[index]}") {
        cases += [package_case(fixtures, source_root, pair[0], pair[1], shape_names[index], PACKAGE_ROW_SHAPES[index])?]
      }
    }
  }

  if wanted(selected, "spawn-128") {
    let probes = [f"probe {index}\n" for index in range(128)].join("")
    cases += [
      Workload(
        name: "spawn-128",
        family: "filesystem-process",
        shape: "common",
        script: fp"{source_root}/bench/consolidation/xsh/spawn.xsh",
        arguments: [],
        expected_stdout: bytes.from_text(probes),
        expected_subprocesses: 128,
      ),
    ]
  }

  for count in DEMANDING_PACKAGE_ROW_SHAPES {
    for pair in [["json", "algorithms"], ["directory", "filesystem-process"]] {
      let shape = f"package-range-{count}"
      if wanted(selected, f"{pair[0]}-{shape}") {
        cases += [package_case(fixtures, source_root, pair[0], pair[1], shape, count)?]
      }
    }
  }

  if let names = selected {
    guard [case.name for case in cases].to_set() == names.to_set() else { fail "unknown selected workload" }
  }

  Ok(cases)
}

# Python's `type(value) is int`: an integer that is not a Bool.
pure is_int(value: Any) -> Bool {
  value is Int
}

pure int_of(value: Any) -> Int {
  value.require(Int) ?? 0
}

pure positive(value: Any) -> Bool {
  is_int(value) and int_of(value) > 0
}

pure object(value: Any) -> Map[Any]? {
  if let Ok(found) = value.require(Map[Any]) { found } else { null }
}

pure list_of(value: Any) -> List[Any]? {
  if let Ok(found) = value.require(List[Any]) { found } else { null }
}

pure keys_equal(value: Map[Any], names: List[Str]) -> Bool {
  value.keys().to_set() == names.to_set()
}

pure field(value: Map[Any], name: Str) -> Any {
  value.get(name) ?? null
}

pure lower_hex(text: Str) -> Bool {
  return false unless text.byte_len() % 2 == 0
  for digit in text {
    return false when digit not in "0123456789abcdef"
  }

  true
}

pure trace_argument(value: Any) -> Bool {
  guard let entry = object(value) else { return false }
  return false unless keys_equal(entry, ["display", "hex"])
  return false unless field(entry, "display") is Str
  guard let hex = field(entry, "hex").require(Str) else { return false }
  lower_hex(hex)
}

pure trace_invocation(payload: Map[Any]) -> Bool {
  return false unless trace_argument(field(payload, "target")) and trace_argument(field(payload, "cwd"))
  guard let arguments = field(payload, "argv").require(List[Any]) else { return false }
  for argument in arguments {
    return false unless trace_argument(argument)
  }

  guard let variables = field(payload, "env").require(List[Any]) else { return false }
  for item in variables {
    guard let variable = object(item) else { return false }
    return false unless keys_equal(variable, ["name", "value"])
    return false unless trace_argument(field(variable, "name")) and trace_argument(field(variable, "value"))
  }

  true
}

pure trace_status(value: Any) -> Bool {
  guard let status = object(value) else { return false }
  return false unless keys_equal(status, ["success", "kind", "code"])
  guard let success = field(status, "success").require(Bool) else { return false }
  let kind = field(status, "kind")
  return false unless kind == "exit" or kind == "signal" or kind == "exec"
  let code = field(status, "code")
  return false unless code == null or is_int(code)
  if kind == "exit" {
    return false unless is_int(code) and success == (int_of(code) == 0)
  } else {
    return false when success
  }

  kind != "exec" or code == null
}

pure trace_span(value: Any) -> Bool {
  guard let span = object(value) else { return false }
  let numbers = ["start_offset", "end_offset", "start_line", "start_column", "end_line", "end_column"]
  return false unless keys_equal(span, ["file", @numbers])
  guard let file = field(span, "file").require(Str) else { return false }
  return false when file == ""
  for name in numbers {
    return false unless is_int(field(span, name))
  }

  let start_offset = int_of(field(span, "start_offset"))
  let end_offset = int_of(field(span, "end_offset"))
  let start_line = int_of(field(span, "start_line"))
  let start_column = int_of(field(span, "start_column"))
  let end_line = int_of(field(span, "end_line"))
  let end_column = int_of(field(span, "end_column"))
  return false unless 0 <= start_offset and start_offset <= end_offset and start_line > 0 and start_column > 0
  return false unless end_line >= start_line and end_column > 0
  end_line != start_line or end_column >= start_column
}

pure status_succeeded(value: Any) -> Bool {
  guard let status = object(value) else { return false }
  keys_equal(status, ["kind", "code", "success"]) and field(status, "kind") == "exit" and is_int(field(status, "code"))
    and field(status, "code") == 0 and field(status, "success") == true
}

# One declared pipeline: its segments by index (as text) to pid.
type Pipeline = {segments: Map[Int], closed: Bool, expected: Int}

# A spawned handle's pid and whether it was waited.
type Handle = {pid: Int, waited: Bool}

# A spawn that started but is not ready yet.
type PendingSpawn = {identity: Int, parent: Any, span: Any}

# A wait that still expects completions, in handle order.
type PendingWait = {parent: Any, span: Any, queue: List[Int]}

pure unavailable(detail: Str) -> Error {
  error.failure(f"helper attribution unavailable: {detail}")
}

## Reconciles one syscall trace. Every run, pipeline segment and spawned
## handle must have a complete, well-formed lifecycle, and the trace must
## carry exactly one syscall summary. `expected_pipeline_segments` declares
## the segment count of each pipeline in order; without it a pipeline is
## refused. Fails with a message containing `attribution unavailable`.
export proc trace_counts(
  rows: List[Map[Any]],
  expected_pipeline_segments: List[Int]? = null,
) [error] -> Result[TraceCounts, Error] {
  if let declared = expected_pipeline_segments {
    for count in declared {
      fail "helper attribution unavailable: invalid expected pipeline segments" when count <= 0
    }
  }

  let summaries = [row for row in rows if field(row, "type") == "syscall.summary"]
  var runs: Map[Bool] = {}
  var process_events: Set[Str] = set.empty()
  var pipelines: Map[Pipeline] = {}
  var handles: Map[Handle] = {}
  var pending_spawn: PendingSpawn? = null
  var pending_wait: PendingWait? = null
  var last_event_id = 0
  for row in rows {
    if field(row, "type") == "syscall.summary" {
      for name in event_keys {
        fail "syscall attribution unavailable: summary cannot also be an event" when name in row
      }

      continue
    }

    let payload_value = row.get("payload") ?? {}
    guard let payload = object(payload_value) else { return Err(unavailable("invalid trace payload")) }
    let kind = field(row, "kind")
    let identity = field(row, "event_id")
    if kind != null {
      if ! (kind is Str) or ! is_int(identity) or int_of(identity) <= last_event_id {
        return Err(unavailable("invalid trace event order"))
      }

      last_event_id = int_of(identity)
    }

    let parent = field(row, "parent_event_id")
    let payload_type = field(payload, "type")
    let id_key = f"{int_of(identity)}"
    let fresh = positive(identity) and id_key not in process_events
    if kind == "pipeline.enter" {
      guard let declared = expected_pipeline_segments else {
        return Err(unavailable("pipeline lifecycle is not reconciled"))
      }
      let none: Any = {type: "none"}
      if payload_value != none or ! fresh or pipelines.len() >= declared.len() {
        return Err(unavailable("pipeline lifecycle is not reconciled"))
      }

      process_events = process_events.add(id_key)
      pipelines[id_key] = Pipeline({}, false, declared[pipelines.len()])
    } else if kind == "pipeline.segment.end" {
      let parent_key = f"{int_of(parent)}"
      let found: Pipeline? = if is_int(parent) and parent_key in pipelines { pipelines[parent_key] } else { null }
      guard let pipeline = found else { return Err(unavailable("incomplete pipeline segment")) }
      let index = field(payload, "index")
      let pid = field(payload, "pid")
      let index_key = f"{int_of(index)}"
      let valid = fresh and ! pipeline.closed and payload_type == "pipeline.segment.end"
        and keys_equal(payload, ["type", "index", "pid", "status", "error"])
        and is_int(index) and int_of(index) >= 0 and index_key not in pipeline.segments
        and positive(pid) and int_of(pid) not in pipeline.segments.values()
        and field(payload, "error") == null and status_succeeded(field(payload, "status"))
      return Err(unavailable("incomplete pipeline segment")) unless valid
      process_events = process_events.add(id_key)
      var segments = pipeline.segments
      segments[index_key] = int_of(pid)
      pipelines[parent_key] = Pipeline(segments, false, pipeline.expected)
    } else if kind == "pipeline.exit" {
      let parent_key = f"{int_of(parent)}"
      let found: Pipeline? = if is_int(parent) and parent_key in pipelines { pipelines[parent_key] } else { null }
      guard let pipeline = found else { return Err(unavailable("incomplete pipeline lifecycle")) }
      let indexes = [f"{index}" for index in range(pipeline.expected)]
      let complete = pipeline.segments.len() == pipeline.expected
        and pipeline.segments.keys().to_set() == indexes.to_set()
      let ended = payload_type == "pipeline.end" and keys_equal(payload, ["type", "status", "error"])
        and field(payload, "error") == null and status_succeeded(field(payload, "status"))
      let valid = fresh and ! pipeline.closed and complete and ended
      return Err(unavailable("incomplete pipeline lifecycle")) unless valid
      process_events = process_events.add(id_key)
      pipelines[parent_key] = Pipeline(pipeline.segments, true, pipeline.expected)
    } else if kind == "pipeline.segment.start" or payload_type in pipeline_payloads {
      return Err(unavailable("unsupported pipeline event"))
    }

    if kind == "run.start" or payload_type == "run.start" {
      let valid = kind == "run.start" and payload_type == "run.start" and fresh
        and keys_equal(payload, ["type", "target", "argv", "cwd", "env"]) and trace_invocation(payload)
      return Err(unavailable("invalid process start")) unless valid
      process_events = process_events.add(id_key)
      runs[id_key] = false
    } else if kind == "run.end" or payload_type == "run.end" {
      let parent_key = f"{int_of(parent)}"
      let valid = kind == "run.end" and payload_type == "run.end" and is_int(parent) and fresh
        and parent_key in runs and ! (runs.get(parent_key) ?? true) and positive(field(payload, "pid"))
        and keys_equal(payload, ["type", "pid", "status", "error"]) and field(payload, "error") == null
        and trace_status(field(payload, "status"))
      return Err(unavailable("incomplete process trace")) unless valid
      process_events = process_events.add(id_key)
      runs[parent_key] = true
    } else if kind in handle_kinds or payload_type in handle_kinds {
      let span = field(row, "source_span")
      if kind != payload_type or ! fresh or ! positive(parent) or ! trace_span(span) {
        return Err(unavailable("process handles are not reconciled"))
      }

      process_events = process_events.add(id_key)
      if kind == "spawn.start" {
        let valid = pending_spawn == null and pending_wait == null
          and keys_equal(payload, ["type", "handle_id", "target", "argv", "cwd", "env", "detached"])
          and field(payload, "handle_id") == null and field(payload, "detached") == false and trace_invocation(payload)
        return Err(unavailable("process handles are not reconciled")) unless valid
        pending_spawn = PendingSpawn(identity: int_of(identity), parent:, span:)
      } else if kind == "spawn.ready" {
        guard let started = pending_spawn else { return Err(unavailable("process handles are not reconciled")) }
        let handle = field(payload, "handle_id")
        let pid = field(payload, "pid")
        let live = [entry.pid for entry in handles.values() if ! entry.waited]
        let valid = int_of(identity) == started.identity + 1 and parent == started.parent and span == started.span
          and keys_equal(payload, ["type", "handle_id", "pid"])
          and positive(handle) and f"{int_of(handle)}" not in handles
          and positive(pid) and int_of(pid) not in live
        return Err(unavailable("process handles are not reconciled")) unless valid
        handles[f"{int_of(handle)}"] = Handle(int_of(pid), false)
        pending_spawn = null
      } else if kind == "wait.start" {
        let selected = list_of(field(payload, "handle_ids"))
        let valid = pending_spawn == null and pending_wait == null and keys_equal(payload, ["type", "handle_ids"]) and selected != null
        return Err(unavailable("process handles are not reconciled")) unless valid
        let chosen = selected ?? []
        for item in chosen {
          let handle_key = f"{int_of(item)}"
          let waited = (handles.get(handle_key) ?? Handle(0, true)).waited
          return Err(unavailable("process handles are not reconciled")) unless is_int(item) and handle_key in handles and ! waited
        }

        let queue = [int_of(item) for item in chosen]
        return Err(unavailable("process handles are not reconciled")) unless queue.to_set().len() == queue.len()
        pending_wait = if queue.is_empty() { null } else { PendingWait(parent:, span:, queue:) }
      } else if kind == "wait.end" {
        guard let waiting = pending_wait else { return Err(unavailable("process handles are not reconciled")) }
        let handle = field(payload, "handle_id")
        let valid = pending_spawn == null and parent == waiting.parent and span == waiting.span
          and ! waiting.queue.is_empty() and is_int(handle) and int_of(handle) == waiting.queue[0]
          and keys_equal(payload, ["type", "handle_id", "pid", "status", "error"])
        return Err(unavailable("process handles are not reconciled")) unless valid
        let handle_key = f"{int_of(handle)}"
        let entry = handles.get(handle_key) ?? Handle(0, true)
        let completed = is_int(field(payload, "pid")) and int_of(field(payload, "pid")) == entry.pid
          and field(payload, "error") == null and trace_status(field(payload, "status"))
        return Err(unavailable("process handles are not reconciled")) unless completed
        handles[handle_key] = Handle(entry.pid, true)
        let rest = waiting.queue[1..]
        pending_wait = if rest.is_empty() {
          null
        } else {
          PendingWait(parent: waiting.parent, span: waiting.span, queue: rest)
        }
      } else if kind == "spawn.cancel" {
        let handle = field(payload, "handle_id")
        let handle_key = f"{int_of(handle)}"
        let signal_name = field(payload, "signal")
        let valid = pending_spawn == null and pending_wait == null
          and keys_equal(payload, ["type", "handle_id", "pid", "signal", "kill_after_ms", "error"])
          and is_int(handle) and handle_key in handles and (handles.get(handle_key) ?? Handle(0, false)).waited
          and field(payload, "pid") == null and field(payload, "error") == null and signal_name is Str and signal_name != ""
          and is_int(field(payload, "kill_after_ms")) and int_of(field(payload, "kill_after_ms")) >= 0
        return Err(unavailable("process handles are not reconciled")) unless valid
      }
    }
  }

  let count = if summaries.len() == 1 { field(summaries[0], "syscall_count") } else { null }
  guard is_int(count) and int_of(count) >= 0 else {
    fail "syscall attribution unavailable: expected one complete syscall summary"
  }
  let all_ran = [finished for finished in runs.values() if ! finished].is_empty()
  let all_waited = [entry for entry in handles.values() if ! entry.waited].is_empty()
  let all_closed = [pipeline for pipeline in pipelines.values() if ! pipeline.closed].is_empty()
  let declared_count = if let declared = expected_pipeline_segments { declared.len() } else { pipelines.len() }
  let mixed = (! pipelines.is_empty() and ! runs.is_empty()) or (! handles.is_empty() and (! runs.is_empty() or ! pipelines.is_empty()))
  if ! all_ran or mixed or pending_spawn != null or pending_wait != null or ! all_waited or ! all_closed or pipelines.len() != declared_count {
    return Err(unavailable("incomplete process trace"))
  }

  let segments = [pipeline.segments.len() for pipeline in pipelines.values()] |> sum
  Ok(TraceCounts(syscalls: int_of(count), subprocesses: runs.len() + handles.len() + segments))
}

proc need(condition: Bool, message: Str) [error] {
  fail message unless condition
}

## Reads an `xsht trace --trace-format jsonl` file as `results.trace_records`
## does: a regular file of at most 128 MiB, complete lines of at most 1 MiB,
## objects only, contiguous event IDs under one root, the syscall summary
## after the root exits, and no change while it was read.
export proc trace_records(file: Path) [fs, error] -> Result[List[Map[Any]], Error] {
  let before = fs.stat(file, follow_symlinks: false)?
  need(before.kind == "file", "trace file must be a regular file")
  need(before.size <= trace_total_limit, "trace file exceeds 128 MiB")
  let data = file.read_bytes()?
  need(data.len() <= trace_total_limit, "trace file exceeds 128 MiB")
  need(! data.is_empty(), "empty trace file")
  var last_event_id = 0
  var root_closed = false
  var summary_seen = false
  var start = 0
  let rows: List[Map[Any]] = collect {
    while start < data.len() {
      let end = data.find(b"\n", start:)
      let line_end = end ?? data.len()
      need(line_end + 1 - start <= trace_line_limit, "trace record exceeds 1 MiB")
      need(end != null, "truncated trace record")
      let text = data.slice(start, length: line_end - start).utf8() ?? { |failure|
        return Err(error.failure(f"malformed trace record: {failure.message}"))
      }
      let decoded = json.decode(text) ?? { |failure|
        return Err(error.failure(f"malformed trace record: {failure.message}"))
      }
      guard let row = object(decoded) else { fail "trace records must be objects" }
      if field(row, "type") == "syscall.summary" {
        need(root_closed and ! summary_seen, "trace summary is out of order")
        for name in event_keys {
          need(name not in row, "trace summary cannot also be an event")
        }

        summary_seen = true
      } else {
        need(! root_closed and ! summary_seen, "trace event follows its root exit")
        let identity = field(row, "event_id")
        let kind = field(row, "kind")
        let parent = field(row, "parent_event_id")
        need(
          is_int(identity) and int_of(identity) == last_event_id + 1 and kind is Str,
          "trace event IDs must be contiguous",
        )
        let none: Any = {type: "none"}
        if int_of(identity) == 1 {
          need(
            kind == "script.enter" and parent == null and field(row, "depth") == 0 and field(row, "payload") == none,
            "trace root entry is unavailable",
          )
        } else {
          let parent_ok = is_int(parent) and int_of(parent) > 0 and int_of(parent) < int_of(identity)
          need(parent == null or parent_ok, "trace event parent is unavailable")
          need(parent_ok, "process trace parent is unavailable") when kind in process_kinds
          if kind == "script.exit" and parent == 1 {
            need(field(row, "depth") == 0 and field(row, "payload") == none, "trace root exit is malformed")
            root_closed = true
          }
        }

        last_event_id = int_of(identity)
      }

      yield row
      start = line_end + 1
    }
  }

  need(summary_seen, "trace root exit or syscall summary is unavailable")
  let after = fs.stat(file, follow_symlinks: false)?
  let unchanged = after.dev == before.dev and after.ino == before.ino and after.mode == before.mode
    and after.size == before.size and after.mtime_ns == before.mtime_ns and after.ctime_ns == before.ctime_ns
  need(unchanged, "trace file changed during inspection")
  Ok(rows)
}

## Runs one workload invocation for the cohort: argv, working directory,
## environment, timeout in seconds, whether it is a measured sample, and the
## first useful stdout line. Returns the sampler's row.
export type Invoke = proc(argv: List[Str], directory: Path, environment: Map[Str], timeout: Int, measured: Bool, useful_prefix: Bytes) [fs, process, env, time, error, io] -> Result[Map[Any], Error]

## Whether a sampler row has the expected stdout, status and effects.
export type Equivalent = proc(row: Map[Any], expected: Bytes) [fs, process, env, time, error, io] -> Result[Bool, Error]

## Summarises the samples of one tool and workload.
export type Summarize = proc(samples: List[Any], tool: Str, workload: Str) [fs, process, env, time, error, io] -> Result[Map[Any], Error]

## Snapshots the resources (cgroup memory) around the batch.
export type Snapshot = proc() [fs, process, env, time, error, io] -> Result[Any, Error]

pure default_report() -> Map[Any] {
  {
    schema: 1,
    mode: "measure",
    parity: [],
    samples: [],
    summary: {},
    complete: false,
    timing_complete: false,
    attribution_complete: false,
    attribution: {},
    method: {
      rounds: 3,
      samples_per_tool_per_round: 30,
      startup_samples_per_tool_per_round: 60,
      filesystem: "warm",
      process: "fresh",
      warmups_per_tool_workload: 1,
      first_useful_stdout: "first complete expected stdout line observed on the host pipe; not first byte",
      readiness: "one host window shared by the entire timed batch",
      resource_scope: "wait4 owned leader; CPU includes only descendant usage waited by leader; RSS is Linux ru_maxrss, not summed or cgroup memory",
    },
  }
}

## The environment each workload runs with: a fixed PATH, C locale, UTC,
## and its own home, temporary and XDG directories under `directory`.
export pure workload_environment(directory: Path) -> Map[Str] {
  {
    PATH: "/usr/local/bin:/usr/bin:/bin",
    LC_ALL: "C",
    LANG: "C",
    TZ: "UTC",
    HOME: fp"{directory}/home".display(),
    TMPDIR: fp"{directory}/tmp".display(),
    XDG_CONFIG_HOME: fp"{directory}/config".display(),
    XDG_CACHE_HOME: fp"{directory}/cache".display(),
    XDG_DATA_HOME: fp"{directory}/data".display(),
    NO_COLOR: "1",
    PYTHONDONTWRITEBYTECODE: "1",
    ...FRESH_SOURCE_ENVIRONMENT,
  }
}

proc record(
  case: Workload,
  command: List[Str],
  directory: Path,
  environment: Map[Str],
  measured: Bool,
  invoke: Invoke,
  equivalent: Equivalent,
) [fs, process, env, time, error, io] -> Result[Map[Any], Error] {
  var row = invoke(command, directory, environment, 60, measured, useful_stdout_prefix(case)?)?
  let equal = equivalent(row, case.expected_stdout)?
  row["tool"] = "xsh"
  row["workload"] = case.name
  row["family"] = case.family
  row["shape"] = case.shape
  row["argv"] = command
  row["equal"] = equal
  row["failure_count"] = if equal { 0 } else { 1 }
  row["completed_records"] = if equal { expected_records(case)? } else { null }
  Ok(row)
}

# Python's `json.dumps(report, indent=2, sort_keys=True)`: keys sorted at
# every level. Non-ASCII text stays unescaped, unlike Python's default.
pure sorted_value(value: Any) -> Any {
  if let Ok(entries) = value.require(Map[Any]) {
    return {key: sorted_value(entries[key]) for key in entries.keys() |> sort}
  }

  if let Ok(items) = value.require(List[Any]) {
    return [sorted_value(item) for item in items]
  }

  value
}

proc publish(output: Path, report: Map[Any]) [fs, error] {
  output.write(json.encode(sorted_value(report), pretty: true)? + "\n")
}

pure ints(rows: List[Map[Any]], name: Str) -> List[Int] {
  [int_of(field(row, name)) for row in rows]
}

## Measures the cohort, or with `diagnostic` attributes it, through the
## caller's sampler, and keeps `output` current. A measured workload gets two
## parity runs, then three rounds of 60 (startup) or 30 samples, each checked
## for exact output and CPU and RSS accounting; its summary adds CPU, wall
## and first-useful-stdout ranges. A diagnostic workload runs once under
## `xsht runtime-stats` and once under `xsht trace --syscalls`, and its helper
## count must match. The resource snapshot after the batch is written even
## when the batch fails; a failure there is added to the batch's failure.
## `cases` replaces the frozen cohort (for tests).
export proc run_cohort(
  fixtures: Path,
  xsh: Path,
  xsht: Path,
  scratch: Path,
  output: Path,
  invoke: Invoke,
  equivalent: Equivalent,
  summarize_samples: Summarize,
  cgroup_snapshot: Snapshot,
  source_root: Path,
  diagnostic = false,
  cases: List[Workload]? = null,
) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let selected = cases ?? frozen_workloads(fixtures, source_root)?
  var report = if output.exists() { json.decode(output.read_text()?)?.require(Map[Any])? } else { default_report() }
  guard ! scratch.exists() else { fail f"scratch already exists: {scratch}" }
  scratch.mkdir()
  var parity = list_of(field(report, "parity")) ?? []
  var samples = list_of(field(report, "samples")) ?? []
  var summary = object(field(report, "summary")) ?? {}
  var attribution = object(field(report, "attribution")) ?? {}
  let before_key = if diagnostic { "diagnostic_cgroup_before" } else { "timed_batch_cgroup_before" }
  let after_key = if diagnostic { "diagnostic_cgroup_after" } else { "timed_batch_cgroup_after" }
  report[before_key] = cgroup_snapshot()?
  publish(output, report)
  let primary = try {
    for case in selected {
      let directory = fp"{scratch}/{case.name}"
      directory.mkdir()
      for name in ["home", "tmp", "config", "cache", "data"] {
        fp"{directory}/{name}".mkdir()
      }

      let environment = workload_environment(directory)
      if diagnostic {
        let phase = fp"{scratch}/{case.name}.runtime-stats.json"
        let trace = fp"{scratch}/{case.name}.trace.jsonl"
        let tail = argv(case, xsht)[1..]
        var observations: List[Any] = []
        for command in [
          [xsht.display(), "runtime-stats", "--json", phase.display(), @tail],
          [xsht.display(), "trace", "--syscalls", "--trace-format", "jsonl", "--trace-file", trace.display(), @tail],
        ] {
          let row = record(case, command, directory, environment, false, invoke, equivalent)?
          observations += [row]
          attribution[case.name] = {observations: observations}
          report["attribution"] = attribution
          publish(output, report)
          need(field(row, "equal") == true, f"diagnostic output/status/effects failed: {case.name}")
        }

        let counts = trace_counts(trace_records(trace)?)?
        let phase_report = json.decode(phase.read_text()?)?.require(Map[Any])?
        need(
          field(phase_report, "tracking_active") == true and field(phase_report, "status") == 0,
          f"ordinary runtime allocation attribution unavailable: {case.name}",
        )
        let cpu_clock = field(object(field(phase_report, "cpu_time_ns")) ?? {}, "clock")
        let wall_clock = field(object(field(phase_report, "wall_time_ns")) ?? {}, "clock")
        need(
          cpu_clock == "process_cpu" and wall_clock == "monotonic_wall",
          f"ordinary runtime phase attribution unavailable: {case.name}",
        )
        attribution[case.name] = {
          observations: observations,
          syscalls: counts.syscalls,
          subprocesses: counts.subprocesses,
          runtime_stats: phase.display(),
          syscall_trace: trace.display(),
          syscall_scope: "instrumented indexed XSH process; detached external helper descendants excluded",
          production_syscalls: null,
        }
        report["attribution"] = attribution
        publish(output, report)
        need(counts.subprocesses == case.expected_subprocesses, f"unexpected helper count: {case.name}")
        continue
      }

      for _ in range(2) {
        let row = record(case, argv(case, xsh), directory, environment, false, invoke, equivalent)?
        parity += [row]
        report["parity"] = parity
        publish(output, report)
        need(
          field(row, "equal") == true and field(row, "useful_stdout_observed") == true,
          f"workload parity failed: {case.name}",
        )
      }

      let per_round = if case.family == "startup" { 60 } else { 30 }
      for round_index in range(3) {
        for sample_index in range(per_round) {
          var row = record(case, argv(case, xsh), directory, environment, true, invoke, equivalent)?
          row["round"] = round_index
          row["sample"] = sample_index
          row["position"] = 0
          row["order"] = ["xsh"]
          let stdout = field(row, "stdout_base64").require(Str)?.base64_decode()?
          row["stdout_sha256"] = stdout.sha256().hex()
          let equal = field(row, "equal") == true
          if equal { row = row.remove("stdout_base64") }
          samples += [row]
          report["samples"] = samples
          need(
            equal and field(row, "first_useful_stdout_ns") != null,
            f"measured output/status/effects failed: {case.name}",
          )
          need(
            field(row, "cpu_ns") != null and field(row, "max_rss_bytes") != null,
            f"CPU/RSS accounting unavailable: {case.name}",
          )
        }

        publish(output, report)
      }

      let rows = [object(item) ?? {} for item in samples if field(object(item) ?? {}, "workload") == case.name]
      let cpus = ints(rows, "cpu_ns")
      let walls = ints(rows, "wall_ns")
      let useful = ints(rows, "first_useful_stdout_ns")
      let rss_sorted = ints(rows, "max_rss_bytes") |> sort
      let cpu_sorted = cpus |> sort
      let wall_sorted = walls |> sort
      let useful_sorted = useful |> sort
      var entry = summarize_samples(samples, "xsh", case.name)?
      entry["median_cpu_ns"] = measure_median(cpus)?
      entry["min_cpu_ns"] = cpu_sorted[0]
      entry["cpu_range_ns"] = [cpu_sorted[0], cpu_sorted[-1]]
      entry["wall_range_ns"] = [wall_sorted[0], wall_sorted[-1]]
      entry["median_first_useful_stdout_ns"] = measure_median(useful)?
      entry["first_useful_stdout_range_ns"] = [useful_sorted[0], useful_sorted[-1]]
      entry["max_rss_bytes"] = rss_sorted[-1]
      summary[f"xsh/{case.name}"] = entry
      report["summary"] = summary
    }

    report[if diagnostic { "attribution_complete" } else { "timing_complete" }] = true
  }
  let finalized = try {
    report[after_key] = cgroup_snapshot()?
    publish(output, report)?
  }
  match primary {
    Ok(_) => finalized
    Err(failure) => {
      if let Err(late) = finalized {
        return Err(error.failure(f"{failure.message}\nfailed resource/report finalization: {late.message}"))
      }

      Err(failure)
    }
  }
}

# Python's `statistics.median` of integer samples as JSON: an integer for an
# odd count, the mean as a float for an even one.
pure measure_median(values: List[Int]) -> Result[Any, Error] {
  guard ! values.is_empty() else { fail "median of an empty sample" }
  let sorted = values |> sort
  let middle = sorted.len() / 2
  return Ok(sorted[middle]) when sorted.len() % 2 == 1
  Ok((sorted[middle - 1] + sorted[middle]).float() / 2.0)
}
