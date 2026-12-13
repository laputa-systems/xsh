##! Milestone M1: profile Laputa's parallel source fetch and judge the profile.
##!
##! The workload is `pm.xsh -- sources fetch --all` over a warm source cache,
##! whose `fetch_sources` stage runs `par-map(jobs: 4)`. Plain and profiled
##! runs are interleaved. The profile fails the milestone when the profiled
##! run's output differs from the plain run's, when it claims completeness
##! after dropping data, or when no parallel-worker region shows that the stage
##! kept its parallel route. The entry is `dev/performance/cli/m1.xsh`.
##!
##! The module also holds what the other performance entries share: the
##! fresh-source child launch (`measured`), a profile report's attribution
##! checks, and the `argparse` subset their command lines use.

## The workload's arguments after the interpreter.
export const FETCH_ARGS = ["pm.xsh", "--", "sources", "fetch", "--repo", ".", "--all"]

## The environment that keeps a measured XSH child on fresh-source
## preparation, whatever the caller sets.
export const FRESH_SOURCE = {XSH_PREPARED_CACHE: "off"}

## The command-line usage of `dev/performance/cli/m1.xsh`.
export const USAGE = """usage: m1.xsh [-h] --laputa-root LAPUTA_ROOT [--xsh-root XSH_ROOT] [--xsh XSH]
              [--xsht XSHT] [--target TARGET] [--repeats REPEATS] [--json JSON]
"""

## The help text of `dev/performance/cli/m1.xsh`.
export const HELP = """usage: m1.xsh [-h] --laputa-root LAPUTA_ROOT [--xsh-root XSH_ROOT] [--xsh XSH]
              [--xsht XSHT] [--target TARGET] [--repeats REPEATS] [--json JSON]

Milestone M1: profile Laputa's parallel source fetch and judge the profile.

options:
  -h, --help            show this help message and exit
  --laputa-root LAPUTA_ROOT
  --xsh-root XSH_ROOT
  --xsh XSH
  --xsht XSHT
  --target TARGET
  --repeats REPEATS
  --json JSON
"""

const SUMMARY = rx"^sources summary (\d+) cached (\d+) fetched (\d+) bytes (\d+) failed cache .+$"

## One plain or profiled run of the workload.
export type Run = {status: Int, stdout: Str, stderr: Str, seconds: Float}

## A finished child: its exit status, outputs, wall seconds and the CPU
## seconds of the children waited for meanwhile (user plus system), as
## Python's `resource.getrusage(RUSAGE_CHILDREN)` difference measured them.
export type Measured = {status: Int, stdout: Str, stderr: Str, wall: Float, cpu: Float}

## One command-line option of the `argparse` subset: `kind` is `str`, `int`
## or `switch`; `append` collects every value; a nonempty `choices` limits
## the values.
export type Flag = {name: Str, kind: Str, append: Bool, choices: List[Str]}

## Why a command line was not parsed: `Help` asks for the help text,
## `Invalid` is a usage error to print after the usage text.
export error UsageError = Help(message: Str) | Invalid(message: Str)

## The parsed options of `dev/performance/cli/m1.xsh`.
export type Options = {
  laputa_root: Path,
  xsh_root: Path?,
  xsh: Str?,
  xsht: Str?,
  target: Str,
  repeats: Int,
  json: Path?,
}

const M1_FLAGS = [
  Flag(name: "--laputa-root", kind: "str", append: false, choices: []),
  Flag(name: "--xsh-root", kind: "str", append: false, choices: []),
  Flag(name: "--xsh", kind: "str", append: false, choices: []),
  Flag(name: "--xsht", kind: "str", append: false, choices: []),
  Flag(name: "--target", kind: "str", append: false, choices: []),
  Flag(name: "--repeats", kind: "int", append: false, choices: []),
  Flag(name: "--json", kind: "str", append: false, choices: []),
]

## The value of `key` in a decoded JSON object, or null when `value` is not
## an object or lacks the key, like Python's `dict.get`.
export pure field(value: Any, key: Str) -> Any {
  if let Ok(object) = value.require(Map[Any]) {
    object.get(key) ?? null
  } else {
    null
  }
}

## Whether a decoded JSON value is an object (`isinstance(value, dict)`).
export pure is_object(value: Any) -> Bool {
  value.require(Map[Any]) is Ok(_)
}

## Whether a decoded JSON value is a string.
export pure is_text(value: Any) -> Bool {
  value.require(Str) is Ok(_)
}

## Whether a decoded JSON value is exactly `true`.
export pure is_true(value: Any) -> Bool {
  value.require(Bool) is Ok(true)
}

## Python's truth value of a decoded JSON value.
export pure truthy(value: Any) -> Bool {
  return false when value == null
  if let Ok(flag) = value.require(Bool) {
    return flag
  }

  if let Ok(number) = value.require(Int) {
    return number != 0
  }

  if let Ok(number) = value.require(Float) {
    return number != 0.0
  }

  if let Ok(text) = value.require(Str) {
    return text != ""
  }

  if let Ok(items) = value.require(List[Any]) {
    return ! items.is_empty()
  }

  if let Ok(object) = value.require(Map[Any]) {
    return ! object.is_empty()
  }

  true
}

## Python's `str` of a decoded JSON scalar, for messages: `None`, `True`,
## `False`, digits or the text itself; other values are their JSON text.
export pure python_text(value: Any) -> Str {
  return "None" when value == null
  if let Ok(flag) = value.require(Bool) {
    return if flag { "True" } else { "False" }
  }

  if let Ok(number) = value.require(Int) {
    return f"{number}"
  }

  if let Ok(text) = value.require(Str) {
    return text
  }

  json.encode(value) ?? "?"
}

## Whether a decoded JSON value is an integer from 0 to 2**64 - 1. Booleans
## and strings are not integers.
export pure nonnegative_integer(value: Any) -> Bool {
  if let Ok(number) = value.require(Int) {
    number >= 0
  } else {
    false
  }
}

## Whether a profile's completeness metadata has a valid dropped record count
## and no more omitted path calls than dropped records.
export pure valid_drop_counts(completeness: Any) -> Bool {
  guard let object = completeness.require(Map[Any]) else { return false }
  let dropped = field(completeness, "dropped")
  let omitted: Any = if let Ok(value) = object.get("omitted_path_calls") { value } else { 0 }
  return false unless nonnegative_integer(dropped) and nonnegative_integer(omitted)
  (omitted.require(Int) ?? 0) <= (dropped.require(Int) ?? 0)
}

pure rows_valid(report: Any, key: Str, strings: List[Str]) -> Bool {
  let rows = field(report, key)
  guard let items = rows.require(List[Any]) else { return false }
  items |> all { |row| is_object(row) and (strings |> all { |name| is_text(field(row, name)) }) }
}

pure rows_counted(report: Any, key: Str, integers: List[Str]) -> Bool {
  let items = field(report, key).require(List[Any]) ?? []
  items |> all { |row| integers |> all { |name| nonnegative_integer(field(row, name)) } }
}

## Whether every site, critical-path and stage row of a profile has its text
## fields and nonnegative integer counts, and every stage a nonnegative
## integer or finite nonnegative imbalance.
export pure valid_attribution(report: Any) -> Bool {
  return false unless rows_valid(report, "sites", ["kind", "name", "file"])
    and rows_counted(report, "sites", ["line", "exclusive_ns", "alloc_bytes", "calls"])
  return false unless rows_valid(report, "critical_path", ["kind", "name", "file"])
    and rows_counted(report, "critical_path", ["line", "inclusive_ns"])
  return false unless rows_valid(report, "stages", ["file"])
    and rows_counted(report, "stages", ["line", "items", "buffered_results"])
  let stages = field(report, "stages").require(List[Any]) ?? []
  stages |> all { |row|
    let imbalance = field(row, "imbalance")
    nonnegative_integer(imbalance) or finite_nonnegative(imbalance)
  }
}

pure finite_nonnegative(value: Any) -> Bool {
  if let Ok(number) = value.require(Float) {
    number >= 0.0 and number < 1.0e308 * 10.0
  } else {
    false
  }
}

## The lines of `text` without their endings, like Python's `splitlines`
## for `\n` and `\r\n` endings.
export pure split_lines(text: Str) -> List[Str] {
  text.lines()
}

# The lines of `text` with their endings, like `splitlines(keepends=True)`.
pure lines_with_ends(text: Str) -> List[Str] {
  return [] when text == ""
  let parts = text.split("\n")
  let last = parts.len() - 1
  collect {
    for index in range(parts.len()) {
      if index < last {
        yield parts[index] + "\n"
      } else if parts[index] != "" {
        yield parts[index]
      }
    }
  }
}

## The `sources summary ` lines of a run's standard output.
export pure summary_lines(stdout: Str) -> List[Str] {
  [line for line in split_lines(stdout) if line.starts_with("sources summary ")]
}

## Whether two lists hold the same items as multisets, like comparing two
## Python `Counter`s.
export pure same_items(left: List[Str], right: List[Str]) -> Bool {
  left.len() == right.len() and (left |> sort()) == (right |> sort())
}

## The failures of one warm run against the expected source and crate items
## of each phase: one summary per nonempty phase with every item cached and
## nothing fetched or failed, and exactly the expected progress lines.
export pure warm_failures(sample: Run, expected: List[List[Str]]) -> List[Str] {
  let phases = [phase for phase in expected if ! phase.is_empty()]
  let summaries = split_lines(sample.stdout)
  if phases.is_empty() or expected.is_empty() or expected[0].is_empty() or summaries.len() != phases.len() {
    return ["warm fetch has missing or unexpected summary phases"]
  }

  var failures = []
  for index in range(phases.len()) {
    let found = SUMMARY.captures(summaries[index])
    let counts = if found.is_empty() { [] } else { [part.parse_int() ?? -1 for part in found[1..]] }
    if counts != [phases[index].len(), 0, 0, 0] {
      failures += [f"warm fetch phase {index + 1} has invalid summary or counts"]
    }
  }

  let wanted = collect {
    for phase in phases {
      yield @phase
    }
  }
  if ! same_items(split_lines(sample.stderr), wanted) {
    failures += ["warm fetch progress differs from expected source and crate items"]
  }

  failures
}

## The expected source and crate items from the inventory that
## `dev/performance/m1_expected.xsh` prints: `phase sources`, its items,
## `phase crates` and its items, every item a `sources cached ` line.
export proc expected_items(output: Str) [error] -> Result[List[List[Str]], Error] {
  let lines = split_lines(output)
  let markers = [line for line in lines if line == "phase crates"]
  guard ! lines.is_empty() and lines[0] == "phase sources" and markers.len() == 1 else {
    fail "invalid expected source inventory"
  }

  var split = 0
  for index in range(lines.len()) {
    if lines[index] == "phase crates" {
      split = index
      break
    }
  }

  let phases = [lines[1..split], lines[split + 1..]]
  let malformed = phases |> any { |phase| phase |> any { |line| ! line.starts_with("sources cached ") } }
  guard ! phases[0].is_empty() and ! malformed else { fail "invalid expected source inventory" }
  phases
}

# Whether one opaque region has its count, wall time, kind and overlap flag.
pure valid_region(region: Any) -> Bool {
  is_object(region) and nonnegative_integer(field(region, "count"))
    and nonnegative_integer(field(region, "wall_ns")) and is_text(field(region, "kind"))
    and field(region, "overlapping").require(Bool) is Ok(_)
}

## The failures of one profile report: its format, execution status,
## completeness and dropped counts, a parallel-worker region of at least two
## overlapping workers, attribution sites and stages, and valid rows.
export pure profile_failures(report: Any) -> List[Str] {
  if ! is_object(report) or field(report, "format") != "xsht-profile/1" {
    return ["missing or unsupported profile report"]
  }

  var failures = []
  let status = field(report, "execution_status").require(Int)
  if let Ok(number) = status {
    failures += ["missing or invalid profile execution status"] unless 0 <= number and number <= 255
  } else {
    failures += ["missing or invalid profile execution status"]
  }

  let completeness = field(report, "completeness")
  return ["invalid profile completeness metadata"] unless is_object(completeness)
  let listed = field(completeness, "opaque_regions").require(List[Any])
  guard let regions = listed else { return ["invalid opaque regions"] }
  return ["invalid opaque regions"] unless regions |> all(valid_region)

  let dropped = field(completeness, "dropped")
  failures += ["missing or invalid dropped record count"] unless valid_drop_counts(completeness)
  let complete = is_true(field(report, "complete"))
  if complete and truthy(dropped) {
    failures += [f"profile claims completeness after dropping {python_text(dropped)} records"]
  }

  failures += [f"profile is incomplete: dropped {python_text(dropped)}"] unless complete
  let workers = [field(region, "count").require(Int) ?? 0 for region in regions
    if field(region, "kind") == "parallel-workers" and is_true(field(region, "overlapping"))]
  if workers.is_empty() or (workers |> fold(0) { |most, count| if count > most { count } else { most } }) < 2 {
    failures += ["no parallel-worker region: the fetch stage did not run in parallel"]
  }

  failures += ["no attribution sites in profile"] unless truthy(field(report, "sites"))
  failures += ["no parallel stages in profile"] unless truthy(field(report, "stages"))
  failures += ["invalid profile attribution rows"] unless valid_attribution(report)
  failures
}

## The M1 failures over interleaved plain runs, profiled runs and their
## profile reports (null where a report was missing or unreadable). With more
## than one repetition each failure names its repetition.
export pure evaluate(plain: List[Run], profiled: List[Run], reports: List[Any], expected: List[List[Str]]) -> List[Str] {
  if plain.is_empty() or plain.len() != profiled.len() or plain.len() != reports.len() {
    return ["expected one plain run, profiled run and report per repetition"]
  }

  var failures = []
  for index in range(plain.len()) {
    let baseline = plain[index]
    let observed = profiled[index]
    let report = reports[index]
    var found = []
    found += [f"plain run exited {baseline.status}"] when baseline.status != 0
    found += [f"profiled run exited {observed.status}"] when observed.status != 0
    if summary_lines(baseline.stdout) != summary_lines(observed.stdout) {
      found += ["profiled summary differs from the plain run"]
    }

    found += ["profiled stdout differs from the plain run"] when baseline.stdout != observed.stdout
    if ! same_items(lines_with_ends(baseline.stderr), lines_with_ends(observed.stderr)) {
      found += ["profiled progress lines differ from the plain run"]
    }

    found += [f"plain {failure}" for failure in warm_failures(baseline, expected)]
    found += [f"profiled {failure}" for failure in warm_failures(observed, expected)]
    found += profile_failures(report)
    if is_object(report) {
      if let Ok(status) = field(report, "execution_status").require(Int) {
        if status != observed.status {
          found += [f"profile execution status {status} differs from profiled exit {observed.status}"]
        }
      }
    }

    if plain.len() > 1 {
      found = [f"repetition {index + 1}: {failure}" for failure in found]
    }

    failures += found
  }

  failures
}

# Right-aligns `text` in `width` columns, like a Python format width.
pure right(text: Str, width: Int) -> Str {
  let missing = width - text.count_chars()
  # Unlike Python's, `range` of a negative count counts down.
  return text when missing <= 0
  var padded = text
  for _ in range(missing) {
    padded = " " + padded
  }

  padded
}

# The final component of a path string, like Python's `Path(text).name`.
pure base_name(text: Str) -> Str {
  let parts = [part for part in text.split("/") if part != ""]
  return "" when parts.is_empty()
  parts[-1]
}

pure as_float(value: Any) -> Float {
  if let Ok(whole) = value.require(Int) {
    return whole.float()
  }

  value.require(Float) ?? 0.0
}

pure as_int(value: Any) -> Int {
  value.require(Int) ?? 0
}

## The `limit` sites with the most exclusive time, one line each: seconds,
## megabytes allocated, calls, kind, name and `file:line`.
export pure top_sites(report: Any, limit: Int) -> List[Str] {
  let sites = field(report, "sites").require(List[Any]) ?? []
  let ranked = sites |> sort-by(desc: true) { |site| as_int(field(site, "exclusive_ns")) } |> take(limit)
  [
    f"{right((as_float(field(site, "exclusive_ns")) / 1.0e9).format(precision: 3), 8)}s "
      + f"{right((as_float(field(site, "alloc_bytes")) / 1.0e6).format(precision: 1), 9)}MB "
      + f"{right(f"{as_int(field(site, "calls"))}", 6)} {python_text(field(site, "kind"))} "
      + f"{python_text(field(site, "name"))} {base_name(python_text(field(site, "file")))}:{as_int(field(site, "line"))}"
    for site in ranked
  ]
}

## The lines printed for a faithful profile: the top sites, the dominant
## stack, each parallel stage and each opaque region.
export pure report_details(report: Any, limit: Int) -> List[Str] {
  var rows = top_sites(report, limit)
  for site in field(report, "critical_path").require(List[Any]) ?? [] {
    let seconds = (as_float(field(site, "inclusive_ns")) / 1.0e9).format(precision: 3)
    rows += [f"dominant stack {python_text(field(site, "kind"))} {python_text(field(site, "name"))}: {seconds}s"]
  }

  for stage in field(report, "stages").require(List[Any]) ?? [] {
    let imbalance = as_float(field(stage, "imbalance")).format(precision: 2)
    rows += [
      f"stage {python_text(field(stage, "file"))}:{as_int(field(stage, "line"))}: {as_int(field(stage, "items"))} items, "
        + f"imbalance {imbalance}, buffered {as_int(field(stage, "buffered_results"))}",
    ]
  }

  for region in field(field(report, "completeness"), "opaque_regions").require(List[Any]) ?? [] {
    let seconds = (as_float(field(region, "wall_ns")) / 1.0e9).format(precision: 3)
    rows += [
      f"opaque {python_text(field(region, "kind"))}: {seconds}s over {as_int(field(region, "count"))}, "
        + f"overlapping={python_text(field(region, "overlapping"))}",
    ]
  }

  rows
}

## The median of nonempty `values`, like Python's `statistics.median`.
export pure median(values: List[Float]) -> Float {
  let ordered = sorted_floats(values)
  let middle = ordered.len() / 2
  return ordered[middle] when ordered.len() % 2 == 1
  (ordered[middle - 1] + ordered[middle]) / 2.0
}

## `values` in ascending order. `sort()` takes no Float keys, so this is an
## insertion sort for the few samples a measurement holds.
export pure sorted_floats(values: List[Float]) -> List[Float] {
  var ordered = []
  for value in values {
    var position = ordered.len()
    while position > 0 and ordered[position - 1] > value {
      position -= 1
    }

    ordered = [@ordered[0..position], value, @ordered[position..]]
  }

  ordered
}

## A signed percentage with `digits` decimals, like Python's `{value:+.1%}`.
export pure signed_percent(value: Float, digits: Int) -> Str {
  let text = (value * 100.0).format(precision: digits)
  if text.starts_with("-") { f"{text}%" } else { f"+{text}%" }
}

## An empty JSON object, the report printed when the last one is missing.
export pure empty_object() -> Any {
  let object: Map[Any] = {}
  object
}

## The JSON summary that `--json` writes: the failures, both medians, every
## repetition's report and the last report.
export type M1Result = {failures: List[Str], plain_s: Float, profiled_s: Float, reports: List[Any], report: Any}

## The XSH checkout that holds the working directory: the nearest directory
## at or above it with `dev/performance/m1_expected.xsh`. Python found it
## from the module's own path; an XSH script has no such path, so run the
## entries from inside the checkout.
export proc checkout_root() [fs, error] -> Result[Path, Error] {
  var directory = fs.cwd()?.resolve()?
  while ! fp"{directory}/dev/performance/m1_expected.xsh".exists() {
    let parent = directory.parent()
    guard parent != directory else { fail "run this from inside the XSH checkout" }
    directory = parent
  }

  directory
}

## `text` as an absolute, lexically normalized path string, like Python's
## `os.path.abspath`.
export proc absolute(text: Str) [fs, error] -> Result[Str, Error] {
  let joined = if text.starts_with("/") { fp"{text}" } else { fp"{fs.cwd()?}/{text}" }
  Ok(f"{joined.normalize()}")
}

## A Python list display of `argv`, as Python's error messages print it.
export pure argv_text(argv: List[Str]) -> Str {
  let quoted = [f"'{word}'" for word in argv]
  "[" + quoted.join(", ") + "]"
}

## Runs `argv` in `cwd` with `environment` over the inherited one and
## `XSH_PREPARED_CACHE=off` on top, capturing both outputs through files in
## `scratch`. A positive `timeout` stops the child; a nonzero exit is data.
export proc measured(
  argv: List[Str],
  cwd: Path,
  scratch: Path,
  environment: Map[Str] = {},
  timeout: Duration = 0s,
) [fs, time, process, error] -> Result[Measured, Error] {
  var overlay: Map[Bytes] = {key: bytes.from_text(value) for {key, value} in environment}
  overlay["XSH_PREPARED_CACHE"] = bytes.from_text(FRESH_SOURCE.XSH_PREPARED_CACHE)

  let out = fp"{scratch}/.measured-stdout"
  let err = fp"{scratch}/.measured-stderr"
  let command = if timeout > 0s {
    process.command_argv(argv[0], argv, cwd:, env: overlay, stdout: out, stderr: err, timeout:)
  } else {
    process.command_argv(argv[0], argv, cwd:, env: overlay, stdout: out, stderr: err)
  }
  let done = time.measure(command, quiet: true)?
  guard out.exists() else { fail f"No such file or directory: '{argv[0]}'" }
  let stdout = out.read_text()?
  let stderr = err.read_text()?
  out.remove()
  err.remove()
  let status = done.status.shell_code()?
  Measured(
    status:,
    stdout:,
    stderr:,
    wall: done.wall_ns.float() / 1.0e9,
    cpu: (done.user_ns + done.system_ns).float() / 1.0e9,
  )
}

# The option that `token` names, exactly or as a unique prefix like
# `argparse`; an ambiguous prefix is a usage error.
proc resolve_flag(flags: List[Flag], token: Str) [error] -> Result[Flag?, Error] {
  let name = token.split("=", maxsplit: 1)[0]
  for flag in flags {
    return Ok(flag) when flag.name == name
  }

  let matches = [flag for flag in flags if flag.name.starts_with(name)]
  return Ok(null) when matches.is_empty() or ! name.starts_with("--")
  return Ok(matches[0]) when matches.len() == 1
  let names = [flag.name for flag in matches].join(", ")
  Err(UsageError.Invalid(f"ambiguous option: {name} could match {names}"))
}

pure negative_number(token: Str) -> Bool {
  token.starts_with("-") and token.byte_len() > 1 and token[1..].parse_int() is Ok(_)
}

## Parses `argv` like `argparse` with these options and `-h`/`--help`:
## `--name VALUE` and `--name=VALUE`, unique prefixes, `int` values,
## choices, appended values and required options. Each option's values are
## returned under its name (a switch has `"true"`); a missing value, a bad
## value, an unknown argument or a missing required option is
## `UsageError.Invalid` with `argparse`'s message.
export proc parse_flags(flags: List[Flag], required: List[Str], argv: List[Str]) [error] -> Result[Map[List[Str]], Error] {
  var values: Map[List[Str]] = {}
  var unknown = []
  var index = 0
  while index < argv.len() {
    let token = argv[index]
    index += 1
    if token == "--" {
      unknown += argv[index..]
      break
    }

    if token == "-h" or (token.starts_with("--") and token.byte_len() > 2 and "--help".starts_with(token)) {
      return Err(UsageError.Help("help"))
    }

    if ! token.starts_with("-") or token == "-" or negative_number(token) {
      unknown += [token]
      continue
    }

    guard let flag = resolve_flag(flags, token)? else {
      unknown += [token]
      continue
    }

    let attached = token.split("=", maxsplit: 1)
    var value = ""
    if flag.kind == "switch" {
      if attached.len() > 1 {
        return Err(UsageError.Invalid(f"argument {flag.name}: ignored explicit argument '{attached[1]}'"))
      }

      value = "true"
    } else if attached.len() > 1 {
      value = attached[1]
    } else {
      if index >= argv.len() or (argv[index].starts_with("-") and ! negative_number(argv[index]) and argv[index] != "-") {
        return Err(UsageError.Invalid(f"argument {flag.name}: expected one argument"))
      }

      value = argv[index]
      index += 1
    }

    if flag.kind == "int" and value.trim().parse_int() is Err(_) {
      return Err(UsageError.Invalid(f"argument {flag.name}: invalid int value: '{value}'"))
    }

    if ! flag.choices.is_empty() and value not in flag.choices {
      let listed = [f"'{choice}'" for choice in flag.choices].join(", ")
      return Err(UsageError.Invalid(f"argument {flag.name}: invalid choice: '{value}' (choose from {listed})"))
    }

    values[flag.name] = if flag.append { [@values.get(flag.name) ?? [], value] } else { [value] }
  }

  let missing = [name for name in required if name not in values]
  if ! missing.is_empty() {
    return Err(UsageError.Invalid(f"the following arguments are required: {missing.join(", ")}"))
  }

  if ! unknown.is_empty() {
    return Err(UsageError.Invalid(f"unrecognized arguments: {unknown.join(" ")}"))
  }

  values
}

## The last value given for `name`, or null.
export pure last_value(values: Map[List[Str]], name: Str) -> Str? {
  let given = values.get(name) ?? []
  return null when given.is_empty()
  given[-1]
}

## The integer value of `name`, or `default`; the parser already checked it.
export pure int_value(values: Map[List[Str]], name: Str, default: Int) -> Int {
  let given = last_value(values, name)
  return default when given == null
  given.trim().parse_int() ?? default
}

## Parses the command line of `dev/performance/cli/m1.xsh`.
export proc parse_args(argv: List[Str]) [error] -> Result[Options, Error] {
  let values = parse_flags(M1_FLAGS, ["--laputa-root"], argv)?
  let repeats = int_value(values, "--repeats", 3)
  return Err(UsageError.Invalid("--repeats must be positive")) when repeats < 1

  let root = last_value(values, "--xsh-root")
  let report = last_value(values, "--json")
  Options(
    laputa_root: fp"{last_value(values, "--laputa-root") ?? ""}",
    xsh_root: if root == null { null } else { fp"{root}" },
    xsh: last_value(values, "--xsh"),
    xsht: last_value(values, "--xsht"),
    target: last_value(values, "--target") ?? "x86_64-linux-musl",
    repeats:,
    json: if report == null { null } else { fp"{report}" },
  )
}

## The plain runs, profiled runs, profile reports and expected items of one
## M1 measurement. A missing or unreadable report is null in its repetition.
export type Measurement = {plain: List[Run], profiled: List[Run], reports: List[Any], expected: List[List[Str]]}

## The environment of the M1 children: Laputa and the checkout's `core` as
## the module path, Laputa's source cache and repository root, and the
## target. `measured` adds fresh-source preparation.
export pure child_environment(laputa_root: Path, xsh_root: Path, target: Str) -> Map[Str] {
  var environment: Map[Str] = {}
  environment["XSH_MODULE_PATH"] = f"{laputa_root}:{xsh_root}/core"
  environment["LAPUTA_SOURCE_CACHE"] = f"{laputa_root}/.cache/sources"
  environment["XSH_M1_TARGET"] = target
  environment["XSH_PM_REPOSITORY_ROOT"] = f"{laputa_root}"
  environment
}

proc execute(argv: List[Str], cwd: Path, environment: Map[Str], scratch: Path) [fs, time, process, error] -> Result[Run, Error] {
  let done = measured(argv, cwd, scratch, environment:)?
  Run(status: done.status, stdout: done.stdout, stderr: done.stderr, seconds: done.wall)
}

## Derives the expected items with `dev/performance/m1_expected.xsh`, then
## runs `repeats` interleaved plain and `xsht profile` runs of the warm fetch
## in `laputa_root`, keeping each repetition's report.
export proc run_measurement(
  laputa_root: Path,
  xsh_root: Path,
  xsh: Str,
  xsht: Str,
  target: Str,
  repeats: Int,
) [fs, time, process, error] -> Result[Measurement, Error] {
  let environment = child_environment(laputa_root, xsh_root, target)
  let measurement = tempdir scratch {
    measure_in(laputa_root, xsh_root, xsh, xsht, target, repeats, environment, scratch)?
  }?
  Ok(measurement)
}

proc measure_in(
  laputa_root: Path,
  xsh_root: Path,
  xsh: Str,
  xsht: Str,
  target: Str,
  repeats: Int,
  environment: Map[Str],
  scratch: Path,
) [fs, time, process, error] -> Result[Measurement, Error] {
  let oracle = execute([xsh, f"{xsh_root}/dev/performance/m1_expected.xsh"], laputa_root, environment, scratch)?
  if oracle.status != 0 or oracle.stderr != "" {
    fail f"expected source inventory failed: exit {oracle.status}: {oracle.stderr}"
  }

  let expected = expected_items(oracle.stdout)?
  let workload = [@FETCH_ARGS, "--target", target]
  let rounds: List[Round] = collect {
    for index in range(repeats) {
      let report_path = fp"{scratch}/profile-{index}.json"
      let plain = execute([xsh, @workload], laputa_root, environment, scratch)?
      let profile_argv = [xsht, "profile", "--quiet", "--json", f"{report_path}", @workload]
      let profiled = execute(profile_argv, laputa_root, environment, scratch)?
      yield Round(plain:, profiled:, report: read_report(report_path))
    }
  }
  Measurement(
    plain: [round.plain for round in rounds],
    profiled: [round.profiled for round in rounds],
    reports: [round.report for round in rounds],
    expected:,
  )
}

# One repetition: the plain run, the profiled run and its report.
type Round = {plain: Run, profiled: Run, report: Any}

# The decoded profile report at `report`, or null when it is missing or not
# JSON, as Python's `OSError`, `UnicodeError` and `JSONDecodeError` gave None.
proc read_report(report: Path) [fs] -> Any {
  if let Ok(text) = report.read_text() {
    if let Ok(value) = json.decode(text) {
      return value
    }
  }

  null
}
