##! Compares ordinary and profiled execution across the frozen workloads.
##!
##! Run it from the checkout:
##!
##!     xsh dev/performance/profile_bench.xsh -- --xsh XSH --xsht XSHT --repeats 5 --json RESULTS
##!
##! Each case runs once plainly and once under `xsht profile --quiet --json
##! REPORT` per pair: one first pair, reported on its own, then `--repeats`
##! measured pairs whose arm order alternates (or rotates, with a
##! `--base-xsht` baseline arm). Every run must print the case's frozen
##! expected stdout, exit 0, write nothing to stderr and leave its working
##! directory unchanged, and every profile must be a complete `xsht-profile/1`
##! attribution report. A result holds the first pair, the measured pairs,
##! their median, minimum and maximum wall and CPU seconds, and the
##! profile-to-plain ratios. `--instructions` also counts user instructions
##! with `perf stat`.
##!
##! The registry is the frozen workload matrix (startup, streaming, package
##! JSON and directory fixtures, spawn), the core command cases, and with
##! `--laputa` the PM entry points. The package and core fixtures are generated
##! here from the same frozen shapes as `dev/performance/consolidation_fixtures.xsh` and
##! `dev/performance/core_cases.py`, which other campaign slices own.

use performance.measure

## One registered case: the script to run, its arguments and the stdout its
## run must print. `expected_subprocesses` is carried for the registry's other
## readers; this harness does not check it.
export type Workload = {
  name: Str,
  family: Str,
  shape: Str,
  script: Path,
  arguments: List[Str],
  expected_stdout: Bytes,
  expected_subprocesses: Int,
}

## One measured command line and the stdout its run must print.
export type Invocation = {name: Str, expected_stdout: Bytes, argv: List[Str]}

## One run that met its oracle, in seconds, with its user instructions when
## they were counted.
export type Sample = {wall: Float, cpu: Float, instructions: Int?}

## What a validated profile report holds: whether it attributed any call
## site, and how many.
export type ProfileSummary = {attribution: Str, sites: Int}

## How `profile_case` runs a case.
export type CaseOptions = {
  allow_empty: Bool,
  window_lock: Path?,
  instructions: Bool,
  base_xsht: Path?,
  overlay: Map[Str],
  scratch: Path,
}

## The parsed command line.
export type Options = {
  xsh: Path?,
  xsht: Path?,
  cases: List[Str],
  list: Bool,
  laputa: Path?,
  source_root: Path?,
  repeats: Int,
  json: Path?,
  instructions: Bool,
  base_xsht: Path?,
  window_lock: Path?,
  help: Bool,
}

type Arm = {name: Str, argv: List[Str], report: Path?}

type Entry = {path: Str, kind: Str}

type Prepared = {case: Workload, cwd: Path}

type Keyed = {key: Int, line: Str}

type CoreShape = {bytes: Int, records: Int, files: Int}

## Package row counts of the common shapes `n`, `2n` and `4n`.
export const package_row_shapes = [2048, 4096, 8192]

## Package row counts of the demanding package-range shapes.
export const demanding_package_row_shapes = [16384, 32768, 65536]

## How the help ends: what an interrupt does.
export const interrupt_help = "Ctrl-C cancels the run and cleans temporary work; a second Ctrl-C forces exit. SIGINT and SIGTERM exit 3, the status of a canceled XSH script, after the running child is stopped."

const stream_shapes = ["n", "2n", "4n"]

const stream_items = [65536, 131072, 262144]

const core_families = ["wc", "sort", "awk", "traversal", "json"]

const core_shape_names = ["small", "medium", "large"]

const byte_loop_modes = ["control", "slice", "text", "ints"]

const usage = "usage: profile_bench.xsh [-h] [--xsh XSH] [--xsht XSHT] [--case CASE] [--list]\n                         [--laputa LAPUTA] [--source-root SOURCE_ROOT]\n                         [--repeats REPEATS] [--json JSON] [--instructions]\n                         [--base-xsht BASE_XSHT] [--window-lock WINDOW_LOCK]"

const awk_program = "{ total += $2; groups[$3]++ } END { print NR, total, groups[0], groups[12] }"

pure workload(
  name: Str,
  family: Str,
  shape: Str,
  script: Path,
  arguments: List[Str],
  expected_stdout: Bytes,
  expected_subprocesses: Int,
) -> Workload {
  Workload(name:, family:, shape:, script:, arguments:, expected_stdout:, expected_subprocesses:)
}

pure make_arm(name: Str, argv: List[Str], report: Path?) -> Arm {
  Arm(name:, argv:, report:)
}

pure make_entry(relative: Str, kind: Str) -> Entry {
  Entry(path: relative, kind:)
}

pure core_shape(shape: Str) -> CoreShape {
  match shape {
    "small" => CoreShape(bytes: 65536, records: 256, files: 32)
    "medium" => CoreShape(bytes: 1048576, records: 2048, files: 256)
    else => CoreShape(bytes: 16777216, records: 16384, files: 2048)
  }
}

## The frozen workload names in registry order.
export pure frozen_names() -> List[Str] {
  collect {
    yield "startup-trivial"
    yield "startup-template"
    for shape in stream_shapes {
      for mode in ["count", "map-where"] { yield f"stream-{mode}-{shape}" }
    }
    for shape in stream_shapes {
      for family in ["json", "directory"] { yield f"{family}-{shape}" }
    }
    yield "spawn-128"
    for count in demanding_package_row_shapes {
      for family in ["json", "directory"] { yield f"{family}-package-range-{count}" }
    }
  }
}

## The core command cases, as the core benchmark names them.
export pure core_cases() -> List[Str] {
  [f"core-{family}-{shape}" for family in core_families for shape in core_shape_names]
}

## The default cohort: the frozen workloads, the core cases
## and, with a Laputa checkout, the PM entry points.
export pure registered(laputa: Bool) -> List[Str] {
  let pm = if laputa { ["pm-help", "pm-catalog"] } else { [] }
  [@frozen_names(), @core_cases(), @pm]
}

## All accepted selectors, including the opt-in one-byte loop controls.
export pure selectable(laputa: Bool) -> List[Str] {
  [@registered(laputa), @[f"one-byte-{mode}" for mode in byte_loop_modes]]
}

## The command line that runs `case` with `binary`.
export pure workload_argv(case: Workload, binary: Path) -> List[Str] {
  let script = case.script.display()
  return [binary.display(), script] when case.arguments.is_empty()
  [binary.display(), script, "--", @case.arguments]
}

## The command line that counts the user instructions of `argv` with `perf
## stat` into `stat`.
export pure counted(argv: List[Str], stat: Path) -> List[Str] {
  ["perf", "stat", "-x,", "-e", "instructions:u", "-o", stat.display(), "--", @argv]
}

## The user instruction count in a `perf stat -x,` report.
export proc user_instructions(stat: Path) -> Result[Int, Error] {
  for line in stat.lines()? {
    let fields = line.split(",")
    if fields.len() > 2 and fields[2].starts_with("instructions:u") and digits(fields[0]) {
      return Ok(fields[0] as UInt)
    }
  }
  fail "perf stat reported no user instructions"
}

pure digits(text: Str) -> Bool {
  ! text.is_empty() and text.delete("0123456789").is_empty()
}

pure field(record: Map[Any], key: Str) -> Any {
  record.get(key) ?? null
}

pure as_map(value: Any) -> Map[Any]? {
  if let Ok(found) = value.require(Map[Any]) {
    found
  } else {
    null
  }
}

pure as_list(value: Any) -> List[Any]? {
  if let Ok(found) = value.require(List[Any]) {
    found
  } else {
    null
  }
}

pure is_text(value: Any) -> Bool {
  value.require(Str) is Ok(_)
}

pure count_value(value: Any) -> Int? {
  if let Ok(found) = value.require(Int) {
    if found >= 0 { found } else { null }
  } else {
    null
  }
}

pure is_count(value: Any) -> Bool {
  count_value(value) != null
}

pure is_true(value: Any) -> Bool {
  if let Ok(found) = value.require(Bool) {
    found
  } else {
    false
  }
}

pure is_flag(value: Any) -> Bool {
  value.require(Bool) is Ok(_)
}

pure rows_valid(report: Map[Any], key: Str, strings: List[Str], counts: List[Str]) -> Bool {
  guard let rows = as_list(field(report, key)) else { return false }
  for row in rows {
    guard let record = as_map(row) else { return false }
    for name in strings {
      return false unless is_text(field(record, name))
    }
    for name in counts {
      return false unless is_count(field(record, name))
    }
  }

  true
}

pure imbalance_valid(value: Any) -> Bool {
  return true when is_count(value)
  if let Ok(found) = value.require(Float) {
    found >= 0.0 and found < 1.0e308 * 10.0 and found == found
  } else {
    false
  }
}

pure attribution_valid(report: Map[Any]) -> Bool {
  return false unless rows_valid(report, "sites", ["kind", "name", "file"], ["line", "exclusive_ns", "alloc_bytes", "calls"])
  return false unless rows_valid(report, "critical_path", ["kind", "name", "file"], ["line", "inclusive_ns"])
  return false unless rows_valid(report, "stages", ["file"], ["line", "items", "buffered_results"])
  for stage in as_list(field(report, "stages")) ?? [] {
    return false unless imbalance_valid(field(as_map(stage) ?? {}, "imbalance"))
  }

  true
}

pure drop_counts_valid(completeness: Map[Any]) -> Bool {
  guard let dropped = count_value(field(completeness, "dropped")) else { return false }
  let omitted_value = if "omitted_path_calls" in completeness.keys() { field(completeness, "omitted_path_calls") } else { 0 }
  guard let omitted = count_value(omitted_value) else { return false }
  omitted <= dropped
}

pure complete_report(report: Map[Any]) -> Bool {
  guard let completeness = as_map(field(report, "completeness")) else { return false }
  let status = field(report, "execution_status")
  field(report, "format") == "xsht-profile/1" and is_true(field(report, "complete")) and status.require(Int) is Ok(0)
    and drop_counts_valid(completeness) and count_value(field(completeness, "dropped")) == 0
    and field(completeness, "mode") == "attribution" and as_list(field(completeness, "opaque_regions")) != null
    and attribution_valid(report)
}

pure regions_valid(completeness: Map[Any]) -> Bool {
  for region in as_list(field(completeness, "opaque_regions")) ?? [] {
    guard let record = as_map(region) else { return false }
    return false unless is_count(field(record, "count")) and is_count(field(record, "wall_ns"))
    return false unless is_text(field(record, "kind")) and is_flag(field(record, "overlapping"))
  }

  true
}

pure call_graph_valid(report: Map[Any], sites: Int) -> Bool {
  guard let edges = as_list(field(report, "edges")) else { return false }
  return false unless field(report, "critical_path_kind") == "dominant-aggregate-stack"
  guard let unobserved = as_list(field(report, "unobserved")) else { return false }
  for item in unobserved {
    return false unless is_text(item)
  }
  for edge in edges {
    guard let record = as_map(edge) else { return false }
    guard let caller = count_value(field(record, "caller")) else { return false }
    guard let callee = count_value(field(record, "callee")) else { return false }
    return false unless is_count(field(record, "calls")) and caller < sites and callee < sites
  }

  true
}

## Validates an `xsht profile --json` report: complete, with nothing dropped,
## in attribution mode, with well-formed sites, stages, critical path, opaque
## regions and call graph, and with at least one site unless `allow_empty`.
## Repeated JSON keys are refused.
export proc profile_report(report_path: Path, allow_empty: Bool) -> Result[ProfileSummary, Error] {
  let decoded = try { json.decode(report_path.read_text()?)? }
  let value = match decoded {
    Ok(found) => found
    Err(cause) => { fail f"invalid profile report: {cause.message}" }
  }
  guard let report = as_map(value) else { fail "invalid or incomplete profile report" }
  guard complete_report(report) else { fail "invalid or incomplete profile report" }
  let completeness = as_map(field(report, "completeness")) ?? {}
  guard regions_valid(completeness) else { fail "invalid profile opaque regions" }
  let sites = (as_list(field(report, "sites")) ?? []).len()
  guard call_graph_valid(report, sites) else { fail "invalid profile call graph" }
  guard sites > 0 or allow_empty else { fail "profile has no attribution sites" }
  Ok(ProfileSummary(if sites > 0 { "present" } else { "absent" }, sites))
}

# Every entry under `directory` but the directory itself, by relative path:
# its kind and permission bits, a file's SHA-256 and a link's target. Links
# are not followed.
proc snapshot(directory: Path) -> Result[Map[Str], Error] {
  var found: Map[Str] = {}
  for entry in fs.walk(directory, gitignore: false, hidden: true) {
    continue when entry.path == directory
    let relative = entry.path.strip_prefix(directory)?.display()
    let mode = entry.mode % 4096
    found[relative] = match entry.kind {
      "symlink" => f"link {mode} {entry.path.readlink()?.display()}"
      "dir" => f"dir {mode}"
      "file" => f"file {mode} {hash.sha256(entry.path)?.hex()}"
      other => { fail f"unsupported fixture kind: {other}: {entry.path}" }
    }
  }

  Ok(found)
}

proc launch_locked(argv: List[Str], directory: Path, overlay: Map[Str], timeout: Duration, scratch: Path, lock: Path) -> Result[measure.Launch, Error] {
  let _held = fs.lock(lock)?
  measure.launch(argv, directory, overlay, [], timeout, scratch)
}

## Runs `command` once in `directory` and checks it against its oracle: exit
## 0, the expected stdout, empty stderr and an unchanged directory. With a
## `window_lock`, only the run itself holds the lock, not the directory
## snapshots around it.
export proc observe(
  command: Invocation,
  directory: Path,
  timeout: Duration,
  window_lock: Path?,
  overlay: Map[Str],
  scratch: Path,
) -> Result[Sample, Error] {
  let initial = snapshot(directory)?
  let attempt = try {
    if let lock = window_lock {
      launch_locked(command.argv, directory, overlay, timeout, scratch, lock)?
    } else {
      measure.launch(command.argv, directory, overlay, [], timeout, scratch)?
    }
  }
  let done = attempt ?? { |cause| fail f"{command.name}: {cause.message}" }
  let effects = initial != snapshot(directory)?
  let differences = collect {
    yield f"exit {done.status}" when done.status != 0
    yield "stdout differs" when done.stdout != command.expected_stdout
    if ! done.stderr.is_empty() {
      let shown = done.stderr[..200]
      yield f"stderr {(shown.utf8() ?? "(not UTF-8)").trim()}"
    }
    yield "working directory changed" when effects
  }
  guard differences.is_empty() else { fail f"{command.name}: observation differs from the oracle: {differences.join(", ")}" }
  Ok(Sample(wall: done.wall_ns.float() / 1.0e9, cpu: (done.user_ns + done.system_ns).float() / 1.0e9, instructions: null))
}

pure sorted_floats(values: List[Float]) -> List[Float] {
  var sorted = []
  for value in values {
    var placed = false
    let next = collect {
      for present in sorted {
        if ! placed and value < present {
          yield value
          placed = true
        }
        yield present
      }
      yield value unless placed
    }
    sorted = next
  }

  sorted
}

## The median, minimum and maximum of a non-empty sample of floats.
export pure describe(values: List[Float]) -> Result[measure.Description, Error] {
  guard ! values.is_empty() else { fail "describe of an empty sample" }
  let sorted = sorted_floats(values)
  let middle = sorted.len() / 2
  let median = if sorted.len() % 2 == 1 { sorted[middle] } else { (sorted[middle - 1] + sorted[middle]) / 2.0 }
  Ok(measure.Description(median:, min: sorted[0], max: sorted[-1]))
}

pure metric(sample: Sample, name: Str) -> Float {
  match name {
    "wall" => sample.wall
    "cpu" => sample.cpu
    else => (sample.instructions ?? 0).float()
  }
}

pure sample_json(sample: Sample, instructions: Bool) -> Map[Any] {
  var row: Map[Any] = {wall: sample.wall, cpu: sample.cpu}
  if instructions { row["instructions"] = sample.instructions }
  row
}

pure arm_order(arms: List[Arm], index: Int) -> List[Arm] {
  if arms.len() > 2 {
    let shift = index % arms.len()
    [@arms[shift..], @arms[..shift]]
  } else if index % 2 == 0 {
    arms
  } else {
    [arms[1], arms[0]]
  }
}

## Profiles one case: one first pair and `repeats` measured pairs of a plain
## and a profiled run (and a baseline profiler run with `base_xsht`), each
## checked against the case's oracle and each profile validated. `report` is
## where the profiler writes; it must lie outside `directory`.
export proc profile_case(
  case: Workload,
  xsh: Path,
  xsht: Path,
  directory: Path,
  report: Path,
  repeats: Int,
  options: CaseOptions,
) -> Result[Map[Any], Error] {
  let plain = workload_argv(case, xsh)
  let tail = plain[1..]
  var arms = [
    make_arm("plain", plain, null),
    make_arm("profile", [xsht.display(), "profile", "--quiet", "--json", report.display(), @tail], report),
  ]
  if let base = options.base_xsht {
    let base_report = fp"{report.parent()}/base-{report.name()}"
    arms += [make_arm("base-profile", [base.display(), "profile", "--quiet", "--json", base_report.display(), @tail], base_report)]
  }
  let metrics = if options.instructions { ["wall", "cpu", "instructions"] } else { ["wall", "cpu"] }
  let stat = fp"{report.parent()}/perf-stat.csv"
  var samples: List[Map[Sample]] = []
  var rows: List[Map[Any]] = []
  for index in range(repeats + 1) {
    var measured: Map[Sample] = {}
    var row: Map[Any] = {}
    for arm in arm_order(arms, index) {
      if let written = arm.report { written.remove() }
      var argv = arm.argv
      if options.instructions {
        stat.remove()
        argv = counted(argv, stat)
      }
      var sample = observe(Invocation(case.name, case.expected_stdout, argv), directory, 240s, options.window_lock, options.overlay, options.scratch)?
      if options.instructions { sample = Sample(wall: sample.wall, cpu: sample.cpu, instructions: user_instructions(stat)?) }
      measured[arm.name] = sample
      row[arm.name] = sample_json(sample, options.instructions)
      if let written = arm.report {
        let key = if arm.name == "profile" { "report" } else { f"{arm.name}-report" }
        row[key] = profile_report(written, options.allow_empty)?
      }
    }
    samples += [measured]
    rows += [row]
  }
  let names = [arm.name for arm in arms]
  let kept = samples[1..]
  var summary: Map[Any] = {}
  for name in names {
    let described = {key: describe([metric(pair[name], key) for pair in kept])? for key in metrics}
    summary[name] = described
  }
  var result: Map[Any] = {first: rows[0], pairs: rows[1..], summary: summary}
  result["profile_to_plain_ratio"] = ratios(kept, "profile", "plain", metrics)?
  if options.base_xsht != null {
    result["profile_to_base_profile_ratio"] = ratios(kept, "profile", "base-profile", metrics)?
  }

  Ok(result)
}

pure ratios(pairs: List[Map[Sample]], numerator: Str, denominator: Str, metrics: List[Str]) -> Result[Map[Any], Error] {
  var found: Map[Any] = {
    key: describe([metric(pair[numerator], key) / metric(pair[denominator], key) for pair in pairs])?
    for key in metrics
  }
  Ok(found)
}

pure package_name(index: Int) -> Str {
  f"pkg-{index:05}"
}

pure package_json(name: Str, version: Int) -> Str {
  f"{{\"name\":\"{name}\",\"version\":{version}}}"
}

## Writes the package fixture for `package_rows` rows at `root`, which must
## not exist: the file tree, the package index with its replacement and
## addition, and the expected stdout of the JSON and directory workloads. The
## bytes equal those `dev/performance/consolidation_fixtures.xsh` writes; its pipeline
## header, startup and spawn oracles and manifest, which no case here reads,
## are left out.
export proc generate_package_fixture(root: Path, package_rows: Int) -> Result[Unit, Error] {
  guard package_rows in [@package_row_shapes, @demanding_package_row_shapes] else {
    fail "package rows must be one of the frozen shapes: 2048, 4096, 8192, 16384, 32768, 65536"
  }
  guard ! root.exists() else { fail f"fixture already exists: {root}" }
  root.mkdir()
  let tree = fp"{root}/tree"
  tree.mkdir()
  let entries: List[Entry] = collect {
    for directory in range(package_rows / 64) {
      let hidden = directory % 2 == 1
      let base = f"{if hidden { "hidden" } else { "group" }}-{directory:03}"
      let name = if hidden { "." + base } else { base }
      fp"{tree}/{name}".mkdir()
      yield make_entry(name, "dir")
      for file in range(32) {
        let leaf = f"{name}/file {file:03} [x]*.txt"
        fp"{tree}/{leaf}".write("fixture\n")
        yield make_entry(leaf, "file")
      }
      if directory % 4 == 0 {
        fp"{tree}/{name}/.nested".mkdir()
        fp"{tree}/{name}/.nested/leaf".write("leaf\n")
        yield @[make_entry(f"{name}/.nested", "dir"), make_entry(f"{name}/.nested/leaf", "file")]
      }
    }
    fp"{tree}/.gitignore".write("*.txt\n")
    fp"{tree}/link-directory".symlink(to: p"group-000")
    fp"{tree}/link-file".symlink(to: p"group-000/file 000 [x]*.txt")
    fp"{tree}/link-dangling".symlink(to: p"missing")
    fp"{tree}/link-parent".symlink(to: p".")
    yield make_entry(".gitignore", "file")
    yield @[make_entry(link, "link") for link in ["link-directory", "link-file", "link-dangling", "link-parent"]]
  }
  var rows = [package_json(package_name(index), index) for index in range(package_rows - 1, -1)]
  rows = [@rows[..19], package_json("pkg-00500", -1), @rows[19..]]
  fp"{root}/index.json".write(f"[{rows.join(",")}]\n")
  fp"{root}/replacement.json".write(package_json("pkg-00500", 9000) + "\n")
  fp"{root}/addition.json".write(package_json("pkg-added", 1) + "\n")
  let expected = fp"{root}/expected"
  expected.mkdir()
  let listing = entries |> sort-by .path |> map { |entry| f"{entry.path}\t{entry.kind}\n" } |> collect
  fp"{expected}/directory".write(listing.join(""))
  let updated = collect {
    for index in range(package_rows) {
      if index == 500 {
        yield package_json("pkg-00500", 9000)
        yield package_json("pkg-00500", 9000)
      } else {
        yield package_json(package_name(index), index)
      }
    }
    yield package_json("pkg-added", 1)
  }
  fp"{expected}/json".write(f"[{updated.join(",")}]\n")
}

## The frozen workloads in registry order, or the `selected` ones, reading the
## package oracles from `fixtures/ROWS/expected`.
export proc frozen_workloads(fixtures: Path, source_root: Path, selected: List[Str]?) -> Result[List[Workload], Error] {
  let names = frozen_names()
  if let wanted = selected {
    guard ! wanted.is_empty() else { fail "selected workloads must be nonempty" }
    for name in wanted {
      guard name in names else { fail "unknown selected workload" }
    }
  }
  let found: List[Workload] = collect {
    for name in names {
      if let wanted = selected {
        continue unless name in wanted
      }
      yield frozen_workload(name, fixtures, source_root)?
    }
  }

  Ok(found)
}

pure shape_index(shape: Str) -> Int {
  match shape {
    "n" => 0
    "2n" => 1
    else => 2
  }
}

pure stream_count(shape: Str) -> Int {
  stream_items[shape_index(shape)]
}

pure package_rows(shape: Str) -> Result[Int, Error] {
  let prefix = "package-range-"
  return Ok(shape.byte_slice(prefix.byte_len()) as Int) when shape.starts_with(prefix)
  Ok(package_row_shapes[shape_index(shape)])
}

proc frozen_workload(name: Str, fixtures: Path, source_root: Path) -> Result[Workload, Error] {
  match name {
    "startup-trivial" => return Ok(workload(name, "startup", "common", fp"{source_root}/bench/stdlib-port/cold_trivial.xsh", [], b"hello\n", 0))
    "startup-template" => return Ok(workload(name, "startup", "demanding", fp"{source_root}/bench/stdlib-port/cold_template.xsh", [], b"hello xsh\n", 0))
    "spawn-128" => {
      let probes = [f"probe {index}\n" for index in range(128)].join("")
      return Ok(workload(name, "filesystem-process", "common", fp"{source_root}/bench/consolidation/xsh/spawn.xsh", [], bytes.from_text(probes), 128))
    }
    else => {}
  }
  let parts = name.split("-")
  if parts[0] == "stream" {
    let shape = parts[-1]
    let mode = parts[1..-1].join("-")
    let count = stream_count(shape)
    return Ok(workload(name, "streaming", shape, fp"{source_root}/bench/stream-stage-cost.xsh", [mode, f"{count}"], bytes.from_text(f"value={count}\n"), 0))
  }
  let script = parts[0]
  let shape = parts[1..].join("-")
  let root = fp"{fixtures}/{package_rows(shape)?}"
  let family = if script == "json" { "algorithms" } else { "filesystem-process" }
  Ok(workload(name, family, shape, fp"{source_root}/bench/consolidation/xsh/{script}.xsh", [root.display()], fp"{root}/expected/{script}".read_bytes()?, 0))
}

pure core_parts(name: Str) -> Result[List[Str], Error] {
  let parts = name.split("-")
  guard parts.len() == 3 and parts[0] == "core" and parts[1] in core_families and parts[2] in core_shape_names else { fail "unknown core workload" }
  Ok(parts)
}

pure sort_rows(records: Int) -> List[Keyed] {
  [Keyed(index * 17 % records, f"key-{index:06}\t{index * 17 % records}\t{index % 13}\n") for index in range(records - 1, -1)]
}

pure traversal_directory(index: Int) -> Str {
  f"{if index / 16 % 2 == 1 { ".hidden" } else { "group" }}-{index / 16:04}"
}

## Writes the inputs of a core command case under `fixtures/NAME` and returns
## its workload, as `dev/performance/core_cases.py` prepares it: the same
## input bytes, script, arguments and expected stdout. `fixtures` must be an
## existing resolved directory.
export proc prepare_core_case(name: Str, fixtures: Path, source_root: Path) -> Result[Workload, Error] {
  let parts = core_parts(name)?
  let family = parts[1]
  let shape = parts[2]
  guard fixtures.is_dir() and fixtures.resolve()? == fixtures else { fail "core fixture parent must be an existing nonsymlink directory" }
  let root = fp"{fixtures}/{name}"
  guard ! root.exists() else { fail f"core fixture root already exists: {root}" }
  root.mkdir()
  let size = core_shape(shape)
  let records = size.records
  let script_root = fp"{source_root}/dev/performance/fixtures/core-cases"
  let input = fp"{root}/input"
  match family {
    "wc" => {
      let block = bytes.concat([b"alpha beta\n\x00\xffz\n", bytes.from_text(["x" for _ in range(49)].join("") + "\n")])
      let whole = size.bytes / block.len()
      let rest = size.bytes % block.len()
      input.write(bytes.concat([@[block for _ in range(whole)], block.slice(0, length: rest)]))
      let lines = whole * 3 + block.slice(0, length: rest).split(b"\n").len() - 1
      Ok(workload(name, "byte-stream", shape, fp"{source_root}/core/wc.xsh", ["--lines", input.display()], bytes.from_text(f"{lines} {input}\n"), 0))
    }
    "sort" => {
      let rows = sort_rows(records)
      input.write([row.line for row in rows].join(""))
      let ordered = rows |> sort-by .key |> map { |row| row.line } |> collect
      Ok(workload(name, "records-ordering", shape, fp"{source_root}/core/sort.xsh", ["-t", "\t", "-k2,2n", input.display()], bytes.from_text(ordered.join("")), 0))
    }
    "awk" => {
      input.write([row.line for row in sort_rows(records)].join(""))
      let expected = f"{records} {records * (records - 1) / 2} {(records + 12) / 13} {records / 13}\n"
      Ok(workload(name, "records-awk", shape, fp"{source_root}/core/awk.xsh", [awk_program, input.display()], bytes.from_text(expected), 0))
    }
    "json" => {
      let rows = [f"{{\"index\":{index},\"value\":{index * 17 % records},\"label\":\"row-{index}\"}}" for index in range(records)]
      input.write(f"[{rows.join(",")}]")
      let expected = f"{records} {records * (records - 1) / 2}\n"
      Ok(workload(name, "structured-data", shape, fp"{script_root}/json.xsh", [input.display()], bytes.from_text(expected), 0))
    }
    else => {
      let tree = fp"{root}/tree"
      tree.mkdir()
      let entries: List[Entry] = collect {
        for index in range(size.files / 16) {
          fp"{tree}/{traversal_directory(index * 16)}".mkdir()
          yield make_entry(traversal_directory(index * 16), "dir\t-")
        }
        for index in range(size.files) {
          let relative = f"{traversal_directory(index)}/file {index:06}.txt"
          let payload = f"payload {index}\n"
          fp"{tree}/{relative}".write(payload)
          yield make_entry(relative, f"file\t{payload.byte_len()}")
        }
        fp"{tree}/.gitignore".write("*.txt\n")
        yield make_entry(".gitignore", "file\t6")
        fp"{tree}/link-file".symlink(to: p"group-0000/file 000000.txt")
        fp"{tree}/link-parent".symlink(to: p".")
        fp"{tree}/link-dangling".symlink(to: p"missing")
        yield @[make_entry(link, "link\t-") for link in ["link-file", "link-parent", "link-dangling"]]
      }
      let listing = entries |> sort-by .path |> map { |entry| f"{entry.path}\t{entry.kind}\n" } |> collect
      Ok(workload(name, "filesystem-process", shape, fp"{script_root}/traversal.xsh", [tree.display()], bytes.from_text(listing.join("")), 0))
    }
  }
}

## The PM help case: `pm.xsh --help` must print the text of its `PM_HELP`
## constant.
export proc pm_help_case(laputa: Path) -> Result[Workload, Error] {
  let source = fp"{laputa}/pm.xsh".read_text()?
  let opening = "const PM_HELP = \"\"\""
  guard let start = source.find(opening) else { fail "pm.xsh has no PM_HELP constant" }
  let body = source.byte_slice(start + opening.byte_len())
  guard let end = body.find("\"\"\"") else { fail "pm.xsh has an unterminated PM_HELP constant" }
  let text = body.byte_slice(0, length: end)
  Ok(workload("pm-help", "preparation", "fresh-source", fp"{laputa}/pm.xsh", ["--help"], bytes.from_text(text + "\n"), 0))
}

## The PM catalog case: `bench/catalog.xsh` must validate every package of
## the checked-in x86_64 musl catalog oracle.
export proc pm_catalog_case(laputa: Path) -> Result[Workload, Error] {
  let names = fp"{laputa}/bench/catalog-x86_64-musl.txt".read_lines()?
  guard "baselayout" in names else { fail "catalog oracle lacks baselayout" }
  let expected = f"validated {names.len()} packages including baselayout\n"
  Ok(workload("pm-catalog", "preparation", "fresh-source", fp"{laputa}/bench/catalog.xsh", [], bytes.from_text(expected), 0))
}

pure option_value(arguments: List[Str], index: Int, name: Str) -> Result[Str, Error] {
  let argument = arguments[index]
  return Ok(argument.byte_slice(name.byte_len() + 1)) when argument.starts_with(name + "=")
  guard index + 1 < arguments.len() else { fail f"argument {name}: expected one argument" }
  Ok(arguments[index + 1])
}

## Parses the command line as the Python harness's argparse did, without
## prefix abbreviations. An `Err` is a usage error.
export pure parse_options(arguments: List[Str]) -> Result[Options, Error] {
  var options = Options(
    xsh: null,
    xsht: null,
    cases: [],
    list: false,
    laputa: null,
    source_root: null,
    repeats: 5,
    json: null,
    instructions: false,
    base_xsht: null,
    window_lock: null,
    help: false,
  )
  var index = 0
  let valued = ["--xsh", "--xsht", "--case", "--laputa", "--source-root", "--repeats", "--json", "--base-xsht", "--window-lock"]
  while index < arguments.len() {
    let argument = arguments[index]
    let name = if argument.starts_with("--") and "=" in argument { argument.split("=")[0] } else { argument }
    if name in valued {
      let value = option_value(arguments, index, name)?
      index += if argument == name { 2 } else { 1 }
      match name {
        "--xsh" => options = {...options, xsh: fp"{value}"}
        "--xsht" => options = {...options, xsht: fp"{value}"}
        "--case" => options = {...options, cases: [@options.cases, value]}
        "--laputa" => options = {...options, laputa: fp"{value}"}
        "--source-root" => options = {...options, source_root: fp"{value}"}
        "--repeats" => {
          let repeats = if let Ok(found) = value.parse_int_decimal() {
            found
          } else {
            fail f"argument --repeats: invalid int value: '{value}'"
          }
          options = {...options, repeats: repeats}
        }
        "--json" => options = {...options, json: fp"{value}"}
        "--base-xsht" => options = {...options, base_xsht: fp"{value}"}
        else => options = {...options, window_lock: fp"{value}"}
      }
      continue
    }
    match argument {
      "-h" | "--help" => options = {...options, help: true}
      "--list" => options = {...options, list: true}
      "--instructions" => options = {...options, instructions: true}
      else => { fail f"unrecognized arguments: {argument}" }
    }
    index += 1
  }
  guard options.help or options.repeats >= 1 else { fail "--repeats must be positive" }

  Ok(options)
}

## The `--help` text.
export pure help_text() -> Str {
  let lines = [
    usage,
    "",
    "Compare ordinary and profiled execution across the frozen workloads.",
    "",
    "options:",
    "  -h, --help            show this help message and exit",
    "  --xsh XSH             XSH executable",
    "  --xsht XSHT           XSHT executable",
    "  --case CASE           select a registered case, repeatable",
    "  --list                list registered and opt-in cases",
    "  --case one-byte-MODE  profile a byte loop (control, slice, text, ints)",
    "  --laputa LAPUTA       Laputa checkout for PM cases",
    "  --source-root SOURCE_ROOT",
    "                        XSH source checkout",
    "  --repeats REPEATS     number of measured pairs (default: 5)",
    "  --json JSON           write completed cases as JSON",
    "  --instructions        also count user instructions with perf stat",
    "  --base-xsht BASE_XSHT",
    "                        also run this XSHT as a baseline profiler arm",
    "  --window-lock WINDOW_LOCK",
    "                        serialize each measured child with this lock",
    "",
    f"Example: xsh dev/performance/profile_bench.xsh -- --xsh target/xsh --xsht target/xsht --case core-wc-small. {interrupt_help}",
  ]
  lines.join("\n") + "\n"
}

proc usage_error(message: Str) -> Int {
  eprint $usage
  eprint f"profile_bench.xsh: error: {message}"
  2
}

proc case_workload(name: Str, base: Path, source_root: Path, laputa: Path?) -> Result[Prepared, Error] {
  if name == "pm-help" or name == "pm-catalog" {
    guard let checkout = laputa else { fail "PM cases need --laputa" }
    if name == "pm-help" {
      let cwd = fp"{base}/run-pm-help"
      cwd.mkdir()
      return Ok(Prepared(pm_help_case(checkout)?, cwd))
    }
    return Ok(Prepared(pm_catalog_case(checkout)?, checkout))
  }
  if name in core_cases() {
    return Ok(Prepared(prepare_core_case(name, base, source_root)?, fp"{base}/{name}"))
  }
  if name.starts_with("one-byte-") {
    let mode = name.split("-")[-1]
    let cwd = fp"{base}/run-{name}"
    cwd.mkdir()
    let case = workload(name, "bytes", mode, fp"{source_root}/dev/performance/fixtures/one-byte-loop.xsh", [mode], b"200000\n", 0)
    return Ok(Prepared(case, cwd))
  }
  let parts = name.split("-")
  if parts[0] in ["json", "directory"] {
    let rows = package_rows(parts[1..].join("-"))?
    let fixture = fp"{base}/{rows}"
    if ! fixture.exists() { generate_package_fixture(fixture, rows) }
  }
  let case = frozen_workloads(base, source_root, [name])?[0]
  var cwd = fp"{base}/run-{name}"
  cwd.mkdir()
  if case.family in ["algorithms", "filesystem-process"] and ! case.arguments.is_empty() { cwd = fp"{case.arguments[0]}" }

  Ok(Prepared(case, cwd))
}

## Runs the selected cases and prints one JSON line per completed case; with
## `--json`, the results so far are rewritten after each case.
export proc run_cases(options: Options, checkout: Path) -> Result[Unit, Error] {
  guard let xsh_option = options.xsh else { fail "--xsh and --xsht are required" }
  guard let xsht_option = options.xsht else { fail "--xsh and --xsht are required" }
  let names = if options.cases.is_empty() { registered(options.laputa != null) } else { options.cases }
  let scratch = fp"{checkout}/.work/tmp"
  scratch.mkdir()
  let source_root = (options.source_root ?? checkout).resolve()?
  let xsh = xsh_option.resolve()?
  let xsht = xsht_option.resolve()?
  let base_xsht = if let base = options.base_xsht { base.resolve()? } else { null }
  var overlay: Map[Str] = {XSH_PREPARED_CACHE: "off"}
  var laputa = null
  if let checkout_option = options.laputa {
    let resolved = checkout_option.resolve()?
    laputa = resolved
    overlay["XSH_MODULE_PATH"] = f"{resolved}:{source_root}/core"
    overlay["XSH_PM_OFFLINE"] = "1"
  }
  var results: Map[Any] = {}
  if let target = options.json { measure.write_json(target, results) }
  let pid = process.current_pid()?
  tempdir temporary at fp"{scratch}/profile-bench-{pid}" {
    let base = temporary.resolve()?
    for name in names {
      let prepared = case_workload(name, base, source_root, laputa)?
      let case_options = CaseOptions(
        allow_empty: name in ["pm-help", "spawn-128"],
        window_lock: options.window_lock,
        instructions: options.instructions,
        base_xsht:,
        overlay:,
        scratch: base,
      )
      let result = profile_case(prepared.case, xsh, xsht, prepared.cwd, fp"{base}/profile.json", options.repeats, case_options)?
      results[name] = result
      if let target = options.json { measure.write_json(target, results) }
      var line: Map[Any] = {}
      line[name] = result
      print json.encode(line)?
      io.flush_stdout()
    }
  }?
}

## The command line: 0 after every case met its oracle, 1 when a measurement
## failed and 2 for a usage error.
export proc command_line(arguments: List[Str], checkout: Path) -> Int {
  let options = parse_options(arguments) ?? { |cause| return usage_error(cause.message) }
  if options.help {
    print help_text()
    return 0
  }
  let known = selectable(options.laputa != null)
  if options.list {
    return usage_error("--list cannot be combined with execution options") when ! options.cases.is_empty() or options.xsh != null or options.xsht != null or options.json != null
    for name in known { print $name }
    return 0
  }
  return usage_error("--xsh and --xsht are required") when options.xsh == null or options.xsht == null
  let names = options.cases
  let unique = names.to_set()
  let unknown = [name for name in names if name not in known]
  return usage_error("unknown or repeated case") when unique.len() != names.len() or ! unknown.is_empty()
  match run_cases(options, checkout) {
    Ok(_) => 0
    Err(cause) => {
      eprint f"measurement failed: {cause.message}"
      1
    }
  }
}

proc main(...arguments: List[Str]) [fs, process, env, error, io, time] {
  # A canceled run unwinds through here after its scopes stopped the child and
  # removed the temporary tree; a finished one has set its status first.
  var finished = false
  errdefer {
    if ! finished { eprint "measurement interrupted; temporary work was removed" }
  }
  let checkout = process.script_path()?.resolve()?.parent().parent().parent()
  let status = command_line(arguments, checkout)
  finished = true
  exit status
}
