##! Readers and validators for inference measurements.
##!
##! A process observation is a `ProcessRow`. `validate_output` checks a run of
##! a generated workload, the canonical readers narrow one entry-root
##! `xsht frontend-stats --json` record, and `collect_runtime_phase_diagnostic`
##! reads an `xsht runtime-stats --json` report. `source_maps` writes the
##! annotated and reduced source maps of `inference_workloads`.

use performance.inference_workloads as workloads
use performance.results

## The inference work counters `inference_work` must report.
export const METRIC_FIELDS = ["fresh_variables", "generated_constraints", "representative_hops", "compression_writes",
  "unifications", "occurs_visits", "row_field_visits", "scheme_instantiations",
  "successful_generic_call_resolutions", "worklist_wakeups", "host_candidate_trials",
  "host_obligation_requeues", "rollbacks", "rollback_changes", "level_adjustments",
  "effect_edge_visits", "candidate_tests", "diagnostic_work", "output_type_nodes",
  "evidence_nodes", "generalization_type_visits", "instantiation_type_visits", "schema_argument_visits",
  "constructor_generalizations", "constructor_template_binding_visits", "generalization_binding_clones"]

## The two source variants of every workload.
export const VARIANTS = ["annotated", "reduced"]

## The frontend allocation stages, in order.
export const ALLOCATION_STAGES = ["tokens", "cst", "ast_check", "lower", "after_drop"]

## The phases of a runtime-stats report.
export const PHASES = ["preparation_inclusive", "project_parse_load_exclusive",
  "check_solve_fact_build_exclusive", "declaration_publication_exclusive",
  "lower_verify_install_exclusive", "preparation_other_exclusive",
  "execution_finish_exclusive", "diagnostic_finish_exclusive"]

# The phases a report must time.
const REQUIRED_PHASES = ["preparation_inclusive", "preparation_other_exclusive"]

# The allocation counters of each stage.
const STAGE_FIELDS = ["alloc_count", "alloc_bytes", "retained_bytes", "peak_bytes", "item_count"]

# The prepared-program cache stays off so every run prepares its program
# fresh (Python: `fresh_source.ENVIRONMENT`).
const FRESH_ENVIRONMENT: Map[Str] = {XSH_PREPARED_CACHE: "off"}

# The timing summary line that `xsht check` ends its stderr with.
const CHECK_SUMMARY = r"^xsht check: ([1-9][0-9]*) (file|files) in [0-9]+\.[0-9]{2}s \(thread time by stage: discover [0-9]+\.[0-9]{2}s, load [0-9]+\.[0-9]{2}s, check [0-9]+\.[0-9]{2}s, lower [0-9]+\.[0-9]{2}s\)$"

## One observed process. `status` is the exit code, or the negated signal
## number, and null when none was observed. `effects` maps each path below the
## working directory that changed to a description of the change.
export type ProcessRow = {status: Int?, timed_out: Bool, stdout: Bytes, stderr: Bytes, effects: Map[Str]}

## What `validate_output` accepted.
export type OutputSummary = {status: Int, stdout_bytes: Int, stdout_sha256: Str, stderr_bytes: Int, stderr_sha256: Str, effects: Map[Str]}

## The allocation traffic of one frontend stage.
export type StageTraffic = {alloc_count: Int, alloc_bytes: Int, retained_bytes: Int, peak_bytes: Int, item_count: Int, tracking_active: Bool}

## A checked runtime phase diagnostic. Each clock maps a phase to its time in
## nanoseconds; a phase the report left untimed is absent.
export type PhaseDiagnostic = {status: Int, stdout_bytes: Int, stdout_sha256: Str, stderr_bytes: Int, wall_time_ns: Map[Int], cpu_time_ns: Map[Int]}

## What a sampler carries between calls: the native lease file its runs
## quarantine, and the output a run must print, when it checks one.
export type SamplerState = {lease_file: Path?, expected_stdout: Bytes?}

## Runs `argv` in `cwd` with exactly `environment` for at most
## `timeout_seconds`.
export type Invoke = proc(state: SamplerState, argv: List[Str], cwd: Path, environment: Map[Str], timeout_seconds: Int) [fs, process, time, error] -> Result[ProcessRow, Error]

## A process sampler. XSH has no closures, so the state travels beside the
## proc that reads it: call `sampler.invoke(sampler.state, ...)`.
export type Sampler = {invoke: Invoke, state: SamplerState}

## A JSON integer, as Python's `type(value) is int` accepts it, or null.
export pure json_int(value: Any) -> Int? {
  guard let number = value.require(Int) else { return null }
  let shown = json.encode(value) ?? "."
  if "." in shown or "e" in shown or "E" in shown { null } else { number }
}

## A nonnegative JSON integer, or null.
export pure json_count(value: Any) -> Int? {
  guard let number = json_int(value) else { return null }
  if number < 0 { null } else { number }
}

# The field `name` of a decoded object, or null.
pure field(record: Map[Any], name: Str) -> Any {
  record.get(name) ?? null
}

# A decoded object, or null for any other value.
pure object(value: Any) -> Map[Any]? {
  if let Ok(found) = value.require(Map[Any]) {
    found
  } else {
    null
  }
}

# The printable ASCII characters, from code 32.
const PRINTABLE = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"

## Python's `repr` of a byte string.
export pure bytes_repr(data: Bytes) -> Str {
  let quote = if b"'" in data and b"\"" not in data { "\"" } else { "'" }
  var text = "b" + quote
  for index in range(data.len()) {
    let code = data.byte_at(index) ?? 0
    text += match code {
      92 => "\\\\"
      9 => "\\t"
      10 => "\\n"
      13 => "\\r"
      else => {
        if code < 32 or code >= 127 {
          "\\x" + "0123456789abcdef".byte_slice(code / 16, length: 1) + "0123456789abcdef".byte_slice(code % 16, length: 1)
        } else if code == 39 and quote == "'" {
          "\\'"
        } else {
          PRINTABLE.byte_slice(code - 32, length: 1)
        }
      }
    }
  }

  text + quote
}

# Python's `repr` of a sorted list of names.
pure names_repr(names: List[Str]) -> Str {
  "[" + ["'" + name + "'" for name in names].join(", ") + "]"
}

## The one entry-root record of a frontend-stats result.
export proc frontend_record(value: Any) [error] -> Result[Map[Any], Error] {
  guard let result = object(value) else { fail "canonical frontend-stats result is not an object" }
  let files = field(result, "files").require(List[Any]) ?? []
  guard files.len() == 1 else { fail "canonical frontend-stats expected one entry-root record" }
  guard let record = object(files[0]) else { fail "canonical frontend-stats expected one entry-root record" }
  Ok(record)
}

## The canonical inference counters of an entry-root record, with
## `function_body_check_entries` and `retained_typing_bytes`.
export proc canonical_inference_metrics(value: Any) [error] -> Result[Map[Int], Error] {
  let record = frontend_record(value)?
  guard let metrics = object(field(record, "inference_work")) else {
    fail "canonical inference counters unavailable: entry-root frontend-stats lacks inference_work"
  }
  let missing = [name for name in METRIC_FIELDS if name not in metrics.keys()] |> sort()
  if !missing.is_empty() {
    fail f"canonical inference counters unavailable: inference_work lacks {names_repr(missing)}"
  }

  var result: Map[Int] = {}
  for name in METRIC_FIELDS {
    guard let count = json_count(field(metrics, name)) else {
      fail "canonical inference counters unavailable: work and shape counts must be nonnegative integers"
    }
    result[name] = count
  }

  guard let retained = json_count(field(record, "semantic_retained_bytes")) else {
    fail "canonical inference counters unavailable: entry-root semantic_retained_bytes is missing"
  }
  guard let body_checks = json_count(field(record, "function_body_check_entries")) else {
    fail "canonical inference counters unavailable: function body check count is missing"
  }
  result["function_body_check_entries"] = body_checks
  result["retained_typing_bytes"] = retained
  Ok(result)
}

## The allocation traffic of each frontend stage of an entry-root record.
export proc canonical_allocation_traffic(value: Any) [error] -> Result[Map[StageTraffic], Error] {
  let record = frontend_record(value)?
  guard let stages = field(record, "stages").require(List[Any]) else {
    fail "canonical allocation traffic is unavailable: frontend-stats stages are missing"
  }
  # Like Python's dict, a repeated name keeps the last stage.
  var by_name: Map[Map[Any]] = {}
  var unnamed = false
  for item in stages {
    guard let stage = object(item) else { continue }
    if let Ok(name) = field(stage, "name").require(Str) {
      by_name[name] = stage
    } else {
      unnamed = true
    }
  }

  let expected_names = ALLOCATION_STAGES |> sort()
  if unnamed or by_name.keys() != expected_names {
    fail "canonical allocation traffic is unavailable: frontend-stats stage set changed"
  }

  var result: Map[StageTraffic] = {}
  for name in ALLOCATION_STAGES {
    let stage = by_name.get(name)?
    let counts = [json_count(field(stage, counter)) for counter in STAGE_FIELDS]
    if counts |> any { . == null } {
      fail f"canonical allocation traffic is malformed for {name}"
    }

    guard let active = field(stage, "tracking_active").require(Bool) else {
      fail f"canonical allocation tracking state is missing for {name}"
    }
    result[name] = StageTraffic(alloc_count: counts[0] ?? 0, alloc_bytes: counts[1] ?? 0, retained_bytes: counts[2] ?? 0,
      peak_bytes: counts[3] ?? 0, item_count: counts[4] ?? 0, tracking_active: active)
  }

  Ok(result)
}

## `stderr` without the timing summary line that `xsht check` ends with, or
## all of it when its last line is not exactly such a summary.
export pure check_diagnostics(stderr: Bytes) -> Bytes {
  return stderr when !stderr.ends_with(b"\n")
  let body = stderr[0..stderr.len() - 1]
  # Python's `splitlines` also ends a line at a carriage return.
  return stderr when body.ends_with(b"\r")
  var start = body.len()
  while start > 0 {
    let code = body.byte_at(start - 1) ?? 0
    break when code == 10 or code == 13
    start -= 1
  }

  guard let line = body[start..].utf8() else { return stderr }
  guard let pattern = regex.compile(CHECK_SUMMARY) else { return stderr }
  let groups = pattern.captures(line)
  return stderr when groups.len() != 3
  let single = groups[1] == "1"
  return stderr when single != (groups[2] == "file")
  stderr[0..start]
}

## Checks that a workload run completed with `expected_status`, exactly
## `expected_stdout`, no diagnostics and no effects. A `check` stage may end
## its standard error with the timing summary. With
## `expected_depth_rejection`, the run must instead reach the semantic type
## depth rejection.
export proc validate_output(row: ProcessRow, expected_stdout: Bytes, expected_status = 0, expected_depth_rejection = false, stage: Str? = null) [error] -> Result[OutputSummary, Error] {
  guard let status = row.status else { fail "inference sample did not complete with an observed process status" }
  if row.timed_out { fail "inference sample did not complete with an observed process status" }
  let diagnostics = if stage == "check" { check_diagnostics(row.stderr) } else { row.stderr }
  if expected_depth_rejection {
    if status != 2 or b"parse.nesting-depth" in row.stderr or b"type depth limit" not in row.stderr.lower() {
      fail "512-level deep-record control did not reach the semantic type-depth rejection"
    }
  } else if status != expected_status or row.stdout != expected_stdout or !diagnostics.is_empty() or !row.effects.is_empty() {
    let effects: Any = row.effects
    fail f"inference output/status/effects mismatch: status={status} stdout={bytes_repr(row.stdout)} stderr={bytes_repr(row.stderr)} effects={results.py_str(effects)?}"
  }

  Ok(OutputSummary(status:, stdout_bytes: row.stdout.len(), stdout_sha256: row.stdout.sha256().hex(),
    stderr_bytes: row.stderr.len(), stderr_sha256: row.stderr.sha256().hex(), effects: row.effects))
}

# The kind of the entry at `entry` without following a link, or null when
# there is none.
proc entry_kind(entry: Path) [fs, error] -> Result[Str?] {
  match fs.stat(entry, follow_symlinks: false) {
    Ok(info) => Ok(info.kind)
    Err(failure) => {
      return Ok(null) when (failure.errno ?? 0) in [2, 20]
      Err(failure)
    }
  }
}

## Writes both source maps of every workload below `root`, which must not
## exist yet, as `root/NAME/VARIANT/FILE`, and returns each workload's
## variant directories.
export proc source_maps(selected: List[workloads.InferenceWorkload], root: Path) [fs, error] -> Result[Map[Map[Path]], Error] {
  guard entry_kind(root)? == null else { fail f"[Errno 17] File exists: '{root}'" }
  root.mkdir()
  var materialized: Map[Map[Path]] = {}
  for workload in selected {
    var variants: Map[Path] = {}
    for variant in VARIANTS {
      let sources = if variant == "annotated" { workload.annotated_sources } else { workload.reduced_sources }
      let directory = fp"{root}/{workload.name}/{variant}"
      if entry_kind(directory)? != null { fail f"[Errno 17] File exists: '{directory}'" }
      directory.mkdir()
      for {key: relative, value: content} in sources {
        let destination = fp"{directory}/{relative}"
        destination.parent().mkdir()
        destination.write(content)
      }

      variants[variant] = directory
    }

    materialized[workload.name] = variants
  }

  Ok(materialized)
}

## The SHA-256 of every file below `directory`, by relative path. A symlink
## anywhere below it is an error.
export proc source_map_snapshot(directory: Path) [fs, error] -> Result[Map[Str], Error] {
  guard entry_kind(directory)? == "dir" else { fail f"generated source map is missing: {directory}" }
  var rows: Map[Str] = {}
  for entry in fs.walk(directory, gitignore: false, stat: false, hidden: true)? {
    let relative = entry.path.relative_to(directory).display()
    continue when relative == "." or relative == ""
    if entry.kind == "symlink" { fail f"generated source map contains a symlink: {entry.path}" }
    if entry.kind == "file" { rows[relative] = hash.sha256(entry.path)?.hex() }
  }

  Ok(rows)
}

## The decoded frontend-stats result whose one record is `entry`.
export proc frontend_json(stdout: Bytes, entry: Path) [error] -> Result[Any, Error] {
  let decoded = try { results.decode_json(results.utf8_text(stdout)?, false)? }
  let value = decoded ?? { |error|
    fail f"canonical inference counters unavailable: frontend-stats did not return JSON: {error.message}"
  }
  if reported_entry(value) != entry.display() {
    fail "canonical inference counters unavailable: frontend-stats did not report the exact entry root"
  }

  Ok(value)
}

# The path of the one record of a frontend-stats result, or null.
pure reported_entry(value: Any) -> Str? {
  guard let result = object(value) else { return null }
  guard let entries = field(result, "files").require(List[Any]) else { return null }
  return null when entries.len() != 1
  guard let record = object(entries[0]) else { return null }
  if let Ok(found) = field(record, "path").require(Str) {
    found
  } else {
    null
  }
}

## Runs `xsht runtime-stats` on `entry` through `sampler` and checks that the
## run printed exactly `expected_stdout` and that its report times
## preparation on both clocks.
export proc collect_runtime_phase_diagnostic(xsht: Path, entry: Path, report_path: Path, sampler: Sampler, environment: Map[Str], expected_stdout: Bytes) [fs, process, time, error] -> Result[PhaseDiagnostic, Error] {
  let invoke = sampler.invoke
  let row = invoke(sampler.state, [xsht.display(), "runtime-stats", "--json", report_path.display(), entry.display()], entry.parent(), environment, 60)?
  if row.timed_out or row.status != 0 {
    fail "inference runtime phase diagnostic did not complete successfully"
  }

  if row.stdout != expected_stdout or !row.stderr.is_empty() or !row.effects.is_empty() {
    fail "inference runtime phase diagnostic changed program output or effects"
  }

  let read: Result[Bytes, Error] = match report_path.read_bytes() {
    Ok(found) => Ok(found)
    Err(failure) => Err(results.os_failure(failure, report_path.display()))
  }
  let loaded = try { results.decode_json(results.utf8_text(read?)?, false)? }
  let decoded = loaded ?? { |error| fail f"inference runtime phase diagnostic report is unavailable: {error.message}" }
  guard let report = object(decoded) else { fail "inference runtime phase diagnostic report does not describe the checked program run" }
  if json_int(field(report, "status")) != 0 or json_int(field(report, "stdout_bytes")) != expected_stdout.len()
      or json_int(field(report, "stderr_bytes")) != 0 or (field(report, "tracking_active").require(Bool) ?? false) != true {
    fail "inference runtime phase diagnostic report does not describe the checked program run"
  }

  let wall = clock_phases(report, "wall_time_ns", "monotonic_wall")?
  let process_cpu = clock_phases(report, "cpu_time_ns", "process_cpu")?
  Ok(PhaseDiagnostic(status: row.status ?? 0, stdout_bytes: row.stdout.len(), stdout_sha256: row.stdout.sha256().hex(),
    stderr_bytes: row.stderr.len(), wall_time_ns: wall, cpu_time_ns: process_cpu))
}

# The phase times of one clock of a runtime-stats report.
proc clock_phases(report: Map[Any], name: Str, clock: Str) [error] -> Result[Map[Int]] {
  let values = object(field(report, name))
  guard let phases = values else { fail f"inference runtime phase diagnostic lacks {clock} phase data" }
  let named = field(phases, "clock").require(Str) ?? ""
  if named != clock {
    fail f"inference runtime phase diagnostic lacks {clock} phase data"
  }

  if REQUIRED_PHASES |> any { json_count(field(phases, .)) == null } {
    fail f"inference runtime phase diagnostic has invalid {clock} preparation time"
  }

  var result: Map[Int] = {}
  for phase in PHASES {
    guard let value = phases.get(phase) else { fail f"inference runtime phase diagnostic lacks the {clock} {phase} phase" }
    let shown = json.encode(value) ?? ""
    continue when shown == "null"
    guard let elapsed = json_count(value) else { fail f"inference runtime phase diagnostic has invalid {clock} phase time" }
    result[phase] = elapsed
  }

  Ok(result)
}

## Whether a phase diagnostic completed and timed preparation on both clocks.
export pure phase_diagnostic_valid(value: PhaseDiagnostic) -> Bool {
  return false when value.status != 0
  for phases in [value.wall_time_ns, value.cpu_time_ns] {
    for name in REQUIRED_PHASES {
      let elapsed = phases.get(name) ?? -1
      return false when elapsed < 0
    }
  }

  true
}

## The clean environment of a workload run in `directory`, with private
## home, temporary, configuration, cache and data directories below it.
export proc environment_for(directory: Path) [fs, error] -> Result[Map[Str], Error] {
  var paths: Map[Path] = {}
  for name in ["home", "tmp", "config", "cache", "data"] {
    let created = fp"{directory}/{name}"
    if entry_kind(created)? != "dir" { created.mkdir(parents: false) }
    paths[name] = created
  }

  var environment: Map[Str] = {
    PATH: "/usr/local/bin:/usr/bin:/bin",
    LC_ALL: "C",
    LANG: "C",
    TZ: "UTC",
    HOME: paths.get("home")?.display(),
    TMPDIR: paths.get("tmp")?.display(),
    XDG_CONFIG_HOME: paths.get("config")?.display(),
    XDG_CACHE_HOME: paths.get("cache")?.display(),
    XDG_DATA_HOME: paths.get("data")?.display(),
    NO_COLOR: "1",
    PYTHONDONTWRITEBYTECODE: "1",
  }
  for {key, value} in FRESH_ENVIRONMENT { environment[key] = value }
  Ok(environment)
}
