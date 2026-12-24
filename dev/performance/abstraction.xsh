##! Measure paired XSH abstraction costs and rank execution ratios.
##!
##! Each pair runs two fixtures from `dev/performance/abstraction/` that print
##! the same exact sum: formulation A and the abstraction B. The runner copies
##! the fixtures to scratch with the selected size, alternates A/B order on
##! successive repeats and ranks the median paired B/A CPU ratio. Each sample
##! combines a plain `xsh` run (CPU and wall), an `xsht runtime-stats` run
##! (phases and managed allocation) and, with instructions, a
##! `perf stat -e instructions:u` run. Children run with fresh-source
##! preparation. The entry is `dev/performance/cli/abstraction.xsh`.

use performance.m1

## A measured pair: its name and the labels of formulations A and B.
export type Pair = {name: Str, a_label: Str, b_label: Str}

## The pairs, in the order the runner measures them.
export const PAIRS = [
  Pair(name: "inline", a_label: "inline expression", b_label: "pure helper"),
  Pair(name: "import", a_label: "local helper", b_label: "imported helper"),
  Pair(name: "generic", a_label: "monomorphic helper", b_label: "generic helper"),
  Pair(name: "callable", a_label: "direct call", b_label: "typed callable"),
  Pair(name: "bindings", a_label: "annotated bindings", b_label: "inferred bindings"),
  Pair(name: "pipeline", a_label: "for loop", b_label: "map/where/reduce"),
  Pair(name: "record", a_label: "scalar arguments", b_label: "record argument"),
  Pair(name: "stage", a_label: "stage builtin method", b_label: "stage helper"),
  Pair(name: "local-return", a_label: "one-expression helper", b_label: "local binding and explicit return"),
  Pair(name: "branch", a_label: "inline branch", b_label: "branch helper"),
  Pair(name: "boolean", a_label: "inline predicate", b_label: "Boolean helper"),
  Pair(name: "record-return", a_label: "inline record", b_label: "record-returning helper"),
  Pair(name: "nested", a_label: "one helper", b_label: "nested helpers"),
  Pair(name: "higher-order", a_label: "direct helper", b_label: "helper passed as an argument"),
  Pair(name: "constrained", a_label: "typed record helper", b_label: "generic field and integer operations"),
  Pair(name: "import-constrained", a_label: "local generic record helper", b_label: "imported generic record helper"),
  Pair(name: "at-limit", a_label: "inline sum", b_label: "helper at the scalar plan limit"),
  Pair(name: "above-limit", a_label: "inline sum", b_label: "helper above the scalar plan limit"),
  Pair(name: "bytes", a_label: "byte_at per byte", b_label: "one-byte bytes.unpack_signed per byte"),
]

## The live operational contexts a pair can run inside.
export const CONTEXTS = ["none", "hook", "deadline", "child"]

## The fixture directory below the checkout.
export const FIXTURES = "dev/performance/abstraction"

## The command-line usage of `dev/performance/cli/abstraction.xsh`.
export const USAGE = """usage: abstraction.xsh [-h] [--repeats REPEATS] [--size SIZE] [--xsh XSH]
                       [--xsht XSHT] [--json JSON]
                       [--case {inline,import,generic,callable,bindings,pipeline,record,stage,local-return,branch,boolean,record-return,nested,higher-order,constrained,import-constrained,at-limit,above-limit,bytes}]
                       [--window-lock WINDOW_LOCK] [--routes]
                       [--context {none,hook,deadline,child}] [--instructions]
"""

## The help text of `dev/performance/cli/abstraction.xsh`.
export const HELP = """usage: abstraction.xsh [-h] [--repeats REPEATS] [--size SIZE] [--xsh XSH]
                       [--xsht XSHT] [--json JSON]
                       [--case {inline,import,generic,callable,bindings,pipeline,record,stage,local-return,branch,boolean,record-return,nested,higher-order,constrained,import-constrained,at-limit,above-limit,bytes}]
                       [--window-lock WINDOW_LOCK] [--routes]
                       [--context {none,hook,deadline,child}] [--instructions]

Measure paired XSH abstraction costs and rank execution ratios.

options:
  -h, --help            show this help message and exit
  --repeats REPEATS
  --size SIZE
  --xsh XSH
  --xsht XSHT
  --json JSON
  --case {inline,import,generic,callable,bindings,pipeline,record,stage,local-return,branch,boolean,record-return,nested,higher-order,constrained,import-constrained,at-limit,above-limit,bytes}
  --window-lock WINDOW_LOCK
  --routes              record observed helper routes with xsht profile
  --context {none,hook,deadline,child}
                        run each pair inside a block under this live
                        operational context
  --instructions        also count user instructions with perf stat
"""

const PAIR_NAMES = [
  "inline", "import", "generic", "callable", "bindings", "pipeline", "record", "stage", "local-return",
  "branch", "boolean", "record-return", "nested", "higher-order", "constrained", "import-constrained",
  "at-limit", "above-limit", "bytes",
]

const FLAGS = [
  m1.Flag(name: "--repeats", kind: "int", append: false, choices: []),
  m1.Flag(name: "--size", kind: "int", append: false, choices: []),
  m1.Flag(name: "--xsh", kind: "str", append: false, choices: []),
  m1.Flag(name: "--xsht", kind: "str", append: false, choices: []),
  m1.Flag(name: "--json", kind: "str", append: false, choices: []),
  m1.Flag(name: "--case", kind: "str", append: true, choices: PAIR_NAMES),
  m1.Flag(name: "--window-lock", kind: "str", append: false, choices: []),
  m1.Flag(name: "--routes", kind: "switch", append: false, choices: []),
  m1.Flag(name: "--context", kind: "str", append: true, choices: CONTEXTS),
  m1.Flag(name: "--instructions", kind: "switch", append: false, choices: []),
]

# Strings, raw strings, block strings and comments, whose delimiters do not
# count when the wrapper looks for the first statement.
const MASKED = "\"\"\"[\\s\\S]*?\"\"\"|\\br\"[^\"\\n]*\"|\"(?:\\\\.|[^\"\\\\])*\"|#[^\\n]*"

const DECLARATIONS = ["type", "use", "import", "pure", "proc"]

## One measurement of a fixture: the plain run's output, wall and CPU
## seconds, the instrumented phases in seconds, the managed allocation counts
## and, when counted, the user instructions.
export type Sample = {
  stdout: Str,
  wall: Float,
  cpu: Float,
  preparation: Float,
  execution: Float,
  run_inclusive: Float,
  alloc_count: Int,
  alloc_bytes: Int,
  peak_bytes: Int,
  instructions: Int?,
}

## The median, minimum and maximum of some samples.
export type Distribution = {median: Float, min: Float, max: Float}

## The distributions of one formulation's samples; `instructions` only when
## every sample of the pair counted them.
export type Side = {
  wall: Distribution,
  cpu: Distribution,
  preparation: Distribution,
  execution: Distribution,
  run_inclusive: Distribution,
  alloc_count: Distribution,
  alloc_bytes: Distribution,
  peak_bytes: Distribution,
  instructions: Distribution?,
}

## A cited cause that explains a row.
export type Cause = {description: Str, citation: Str}

## One observed callable site of a profile: its name and file relative to the
## fixture directory, its call-site span, and its calls and scalar-plan calls.
export type Route = {name: Str, file: Str, line: Int, call_site_span: Any, calls: Int, scalar_plan_calls: Int}

## Both formulations' routes.
export type Routes = {a: List[Route], b: List[Route]}

## Both formulations' samples.
export type SampleSet = {a: List[Sample], b: List[Sample]}

## One ranked row. `samples` and `size` are set by the runner, `call_routes`
## with `--routes` and `context` with `--context`.
export type Row = {
  name: Str,
  a_label: Str,
  b_label: Str,
  output: Str,
  a: Side,
  b: Side,
  cpu_ratio: Distribution,
  wall_ratio: Distribution,
  execution_ratio: Float,
  preparation_ratio: Float,
  explanation: Cause?,
  status: Str,
  samples: SampleSet?,
  call_routes: Routes?,
  size: Int?,
  context: Str?,
}

## The user-instruction gap of one side in one context against no context.
export type Gap = {name: Str, side: Str, context: Str, instructions: Float, gap: Float}

## The parsed options of `dev/performance/cli/abstraction.xsh`.
export type Options = {
  repeats: Int,
  size: Int,
  xsh: Str?,
  xsht: Str?,
  json: Path?,
  cases: List[Str],
  window_lock: Path?,
  routes: Bool,
  contexts: List[Str],
  instructions: Bool,
}

## What one run measures: the pairs (all when empty), the contexts (none
## when empty), an optional window lock, routes and instruction counts.
export type Selection = {cases: List[Str], contexts: List[Str], window_lock: Path?, routes: Bool, instructions: Bool}

# The runtime-stats phases, in nanoseconds; a phase may be unreported.
type Phases = {preparation_inclusive: Int?, execution_exclusive: Int?, run_inclusive: Int?}

# The managed execution allocation counters.
type Allocation = {alloc_count: Int, alloc_bytes: Int, peak_bytes: Int}

# The parts of an `xsht runtime-stats --json` report the runner reads.
type RuntimeStats = {status: Int, wall_time_ns: Phases, execution: Allocation, tracking_active: Bool}

## `numerator / denominator`; the denominator must be positive.
export proc ratio(numerator: Float, denominator: Float) [error] -> Result[Float, Error] {
  guard denominator > 0.0 else { fail "ratio denominator must be positive" }
  numerator / denominator
}

## The median, minimum and maximum of nonempty `values`.
export pure describe(values: List[Float]) -> Distribution {
  let ordered = m1.sorted_floats(values)
  Distribution(median: m1.median(values), min: ordered[0], max: ordered[-1])
}

## The exact output of pair `name` at input size `size`, computed
## independently of the fixtures.
export proc expected_output(name: Str, size: Int) [error] -> Result[Str, Error] {
  guard name in PAIR_NAMES else { fail f"unknown pair: {name}" }
  let result = match name {
    "generic" => size * (size - 1) / 2
    "branch" => if size % 2 == 1 { size / 2 } else { -(size / 2) }
    "boolean" => (size + 1) / 2
    "at-limit" => 16 * size * (size - 1) / 2
    "above-limit" => 17 * size * (size - 1) / 2
    "stage" => size * (size + 1) / 2
    "bytes" => 10 * (size / 4) + (size % 4) * (size % 4 + 1) / 2
    "pipeline" => size * size - 3 * ((size + 1) / 3) * ((size + 1) / 3)
    else => size * size
  }
  f"{result}\n"
}

# `text` with every character but a newline replaced by a space.
pure blank(text: Str) -> Str {
  let lines = text.split("\n")
  [spaces(line.count_chars()) for line in lines].join("\n")
}

pure spaces(count: Int) -> Str {
  var text = ""
  for _ in range(count) {
    text += " "
  }

  text
}

# The opening minus the closing brackets of one line.
pure depth_change(line: Str) -> Int {
  var change = 0
  for character in line {
    if character in ["(", "{", "["] {
      change += 1
    } else if character in [")", "}", "]"] {
      change -= 1
    }
  }

  change
}

# The lines of `text`, keeping a trailing empty line before the last newline
# like Python's `splitlines`.
pure source_lines(text: Str) -> List[Str] {
  return [] when text == ""
  let parts = text.split("\n")
  if text.ends_with("\n") { parts[0..parts.len() - 1] } else { parts }
}

## Wraps the statements of `source` after its leading declarations in a block
## under `context`: `none` (`if true`), `hook` (a `USR1` hook that never
## fires), `deadline` (`within 1h`) or `child` (an owned `sleep` child that
## wrote `ready` before the block and is cancelled after it). Delimiters in
## strings and comments do not count.
export proc with_context(source: Str, context: Str, ready: Path) [error] -> Result[Str, Error] {
  guard context in CONTEXTS else { fail f"unknown context: {context}" }
  let lines = source_lines(source)
  let pattern = regex.compile(MASKED)?
  var masked = ""
  var position = 0
  for found in pattern.find(source) {
    masked += source.byte_slice(position, length: found.start - position) + blank(found.text)
    position = found.end
  }

  masked += source.byte_slice(position, length: source.byte_len() - position)
  var depth = 0
  var split = lines.len()
  let masked_lines = source_lines(masked)
  for index in range(masked_lines.len()) {
    let line = masked_lines[index]
    let words = line.fields()
    if depth == 0 and ! words.is_empty() and words[0] not in DECLARATIONS {
      split = index
      break
    }

    depth += depth_change(line)
  }

  var prefix = []
  var suffix = []
  if context == "hook" {
    prefix = ["on USR1 [] {", "}"]
  } else if context == "child" {
    prefix = [
      f"let context_ready = Path({json.encode(f"{ready}")?})",
      "let _ = context_ready.unlink()",
      r"""let context_child = spawn run sh -c r"printf ready > $0; exec sleep 600" $context_ready ?""",
      "while !context_ready.exists() { time.sleep(1ms) }",
    ]
    suffix = ["context_child.cancel(signal: \"TERM\", kill_after: 1s)?"]
  }

  let opener = if context == "deadline" { "within 1h {" } else { "if true {" }
  let body = [f"  {line}" for line in lines[split..]]
  [@lines[0..split], @prefix, opener, @body, "}", @suffix].join("\n") + "\n"
}

## For each row with a context and instruction counts, the median user
## instructions of each side in each context and the gap against the same
## side with no context. Rows are grouped by name and side in sorted order;
## contexts keep the order the rows had.
export pure context_gaps(rows: List[Row]) -> List[Gap] {
  var keys = []
  var cells: Map[List[Gap]] = {}
  for row in rows {
    continue when row.context == null or row.a.instructions == null
    for side in ["a", "b"] {
      let counted = side_of(row, side).instructions
      let median = if counted != null { counted.median } else { 0.0 }
      let key = f"{row.name}\n{side}"
      keys += [key] when key not in keys
      let gap = Gap(name: row.name, side:, context: row.context, instructions: median, gap: 0.0)
      let known = cells.get(key) ?? []
      let replaced = known |> any { .context == gap.context }
      cells[key] = if replaced { [if cell.context == gap.context { gap } else { cell } for cell in known] } else { [@known, gap] }
    }
  }

  collect {
    for key in keys |> sort() {
      let cell = cells[key]
      let baseline = [gap.instructions for gap in cell if gap.context == "none"]
      continue when baseline.is_empty()
      for gap in cell {
        let change = gap.instructions / baseline[0] - 1.0
        yield Gap(name: gap.name, side: gap.side, context: gap.context, instructions: gap.instructions, gap: change) when baseline[0] > 0.0
      }
    }
  }
}

# Side `a` or `b` of a row.
pure side_of(row: Row, which: Str) -> Side {
  if which == "a" { row.a } else { row.b }
}

# A Python string display, as `{value!r}` printed it.
pure python_repr(text: Str) -> Str {
  let escaped = text.replace("\\", with: "\\\\").replace("\n", with: "\\n").replace("\t", with: "\\t").replace("\r", with: "\\r")
  if "'" in escaped and "\"" not in escaped { f"\"{escaped}\"" } else { "'" + escaped.replace("'", with: "\\'") + "'" }
}

pure distribution(samples: List[Sample], field: Str) -> Distribution {
  describe([
    match field {
      "wall" => sample.wall
      "cpu" => sample.cpu
      "preparation" => sample.preparation
      "execution" => sample.execution
      "run_inclusive" => sample.run_inclusive
      "alloc_count" => sample.alloc_count.float()
      "alloc_bytes" => sample.alloc_bytes.float()
      "peak_bytes" => sample.peak_bytes.float()
      else => (sample.instructions ?? 0).float()
    }
    for sample in samples
  ])
}

pure summarize(samples: List[Sample], instructions: Bool) -> Side {
  Side(
    wall: distribution(samples, "wall"),
    cpu: distribution(samples, "cpu"),
    preparation: distribution(samples, "preparation"),
    execution: distribution(samples, "execution"),
    run_inclusive: distribution(samples, "run_inclusive"),
    alloc_count: distribution(samples, "alloc_count"),
    alloc_bytes: distribution(samples, "alloc_bytes"),
    peak_bytes: distribution(samples, "peak_bytes"),
    instructions: if instructions { distribution(samples, "instructions") } else { null },
  )
}

## Summarizes one pair's equally sized samples: each side's distributions,
## the paired CPU and wall ratios, the execution and preparation ratios of
## the medians, and the status (`explained` only with a cited `cause`).
## Every output must equal `expected`.
export proc evaluate(
  name: Str,
  a_label: Str,
  b_label: Str,
  expected: Str,
  a: List[Sample],
  b: List[Sample],
  cause: Cause? = null,
) [error] -> Result[Row, Error] {
  guard ! a.is_empty() and ! b.is_empty() and a.len() == b.len() else {
    fail f"{name}: expected equally sized nonempty samples"
  }

  let all_samples = [@a, @b]
  guard all_samples |> all { .stdout == expected } else { fail f"{name}: expected output {python_repr(expected)}" }
  if cause != null {
    guard cause.description != "" and cause.citation != "" else { fail f"{name}: explanation requires a cause and citation" }
  }

  let counted = all_samples |> all { .instructions != null }
  let side_a = summarize(a, counted)
  let side_b = summarize(b, counted)
  let cpu_ratios = collect {
    for index in range(a.len()) {
      yield ratio(b[index].cpu, a[index].cpu)?
    }
  }
  let wall_ratios = collect {
    for index in range(a.len()) {
      yield ratio(b[index].wall, a[index].wall)?
    }
  }
  Row(
    name:,
    a_label:,
    b_label:,
    output: a[0].stdout,
    a: side_a,
    b: side_b,
    cpu_ratio: describe(cpu_ratios),
    wall_ratio: describe(wall_ratios),
    execution_ratio: ratio(side_b.execution.median, side_a.execution.median)?,
    preparation_ratio: ratio(side_b.preparation.median, side_a.preparation.median)?,
    explanation: cause,
    status: if cause != null { "explained" } else { "unexplained" },
    samples: null,
    call_routes: null,
    size: null,
    context: null,
  )
}

## `rows` by descending median paired CPU ratio; equal ratios keep their
## order. `sort-by` takes no Float keys, so this is an insertion sort.
export pure rank(rows: List[Row]) -> List[Row] {
  var ranked: List[Row] = []
  for row in rows {
    var position = ranked.len()
    while position > 0 and ranked[position - 1].cpu_ratio.median < row.cpu_ratio.median {
      position -= 1
    }

    ranked = [@ranked[0..position], row, @ranked[position..]]
  }

  ranked
}

## A finished child's output, wall seconds and CPU seconds.
export type Execution = {stdout: Str, wall: Float, cpu: Float}

## Runs `argv` in `root` with fresh-source preparation and a 120-second
## limit. A nonzero exit or any error output fails with Python's message.
export proc execute(argv: List[Str], root: Path, scratch: Path) [fs, time, process, error] -> Result[Execution, Error] {
  let done = m1.measured(argv, root, scratch, timeout: 120s)?
  guard done.status == 0 else { fail f"{m1.argv_text(argv)}: exit {done.status}\n{done.stderr}" }
  guard done.stderr == "" else { fail f"{m1.argv_text(argv)}: stderr: {done.stderr}" }
  Execution(stdout: done.stdout, wall: done.wall, cpu: done.cpu)
}

## The user instructions in a `perf stat -x,` report: the first
## `instructions:u` row with a numeric count.
export proc user_instructions(stat: Path) [fs, error] -> Result[Int, Error] {
  for line in stat.lines()? {
    let fields = line.split(",")
    if fields.len() > 2 and fields[2].starts_with("instructions:u") and digits(fields[0]) {
      return fields[0].parse_int()
    }
  }

  fail "perf stat reported no user instructions"
}

pure digits(text: Str) -> Bool {
  text != "" and text.count_chars() == [character for character in text if character in "0123456789"].len()
}

## Measures one fixture: a plain `xsh` run, with `instructions` a
## `perf stat -e instructions:u` run of the same command, and an
## `xsht runtime-stats` run whose output must match and whose report must
## have status 0, every phase and active allocation tracking.
export proc measure(
  xsh: Str,
  xsht: Str,
  script: Path,
  report: Path,
  root: Path,
  instructions = false,
) [fs, time, process, error] -> Result[Sample, Error] {
  let scratch = report.parent()
  let plain = execute([xsh, f"{script}"], root, scratch)?
  var counted = null
  if instructions {
    let stat = fp"{scratch}/perf.csv"
    let perf = ["perf", "stat", "-x,", "-e", "instructions:u", "-o", f"{stat}", "--", xsh, f"{script}"]
    let observed = execute(perf, root, scratch)?
    guard observed.stdout == plain.stdout else { fail f"{script}: perf stat output mismatch" }
    counted = user_instructions(stat)?
  }

  if report.exists() {
    report.remove()
  }

  let instrumented = execute([xsht, "runtime-stats", "--json", f"{report}", f"{script}"], root, scratch)?
  guard instrumented.stdout == plain.stdout else { fail f"{script}: runtime-stats output mismatch" }
  let decoded = json.decode(report.read_text()?)?
  let status = m1.field(decoded, "status")
  guard status == 0 else { fail f"{script}: runtime-stats status {m1.python_text(status)}" }
  let stats = decoded.require(RuntimeStats)?
  let phases = stats.wall_time_ns
  guard phases.preparation_inclusive != null and phases.execution_exclusive != null and phases.run_inclusive != null else {
    fail f"{script}: runtime-stats did not report required phases"
  }

  guard stats.tracking_active else { fail f"{script}: allocation tracking is inactive" }
  Sample(
    ...plain,
    preparation: phases.preparation_inclusive.float() / 1.0e9,
    execution: phases.execution_exclusive.float() / 1.0e9,
    run_inclusive: phases.run_inclusive.float() / 1.0e9,
    alloc_count: stats.execution.alloc_count,
    alloc_bytes: stats.execution.alloc_bytes,
    peak_bytes: stats.execution.peak_bytes,
    instructions: counted,
  )
}

## Checks a profile report as the profile benchmark does: a complete
## attribution profile with status 0, no dropped records, valid regions,
## rows and call graph, and sites unless `allow_empty`.
export proc profile_report(report: Path, allow_empty: Bool) [fs, error] -> Result[Int, Error] {
  let text = report.read_text() ?? { |error|
    fail f"invalid profile report: {error.message}"
  }
  let decoded = match json.decode(text) {
    Ok(value) => value
    Err(error) => {
      fail f"invalid profile report: {error.message}"
    }
  }
  let completeness = m1.field(decoded, "completeness")
  let valid = m1.is_object(decoded) and m1.field(decoded, "format") == "xsht-profile/1"
    and m1.is_true(m1.field(decoded, "complete")) and m1.field(decoded, "execution_status").require(Int) is Ok(0)
    and m1.is_object(completeness) and m1.valid_drop_counts(completeness)
    and m1.field(completeness, "dropped") == 0 and m1.field(completeness, "mode") == "attribution"
    and m1.field(completeness, "opaque_regions").require(List[Any]) is Ok(_) and m1.valid_attribution(decoded)
  guard valid else { fail "invalid or incomplete profile report" }
  let regions = m1.field(completeness, "opaque_regions").require(List[Any]) ?? []
  let regions_valid = regions |> all { |region|
    m1.is_object(region) and m1.nonnegative_integer(m1.field(region, "count"))
      and m1.nonnegative_integer(m1.field(region, "wall_ns")) and m1.is_text(m1.field(region, "kind"))
      and m1.field(region, "overlapping").require(Bool) is Ok(_)
  }
  guard regions_valid else { fail "invalid profile opaque regions" }
  let sites = m1.field(decoded, "sites").require(List[Any]) ?? []
  let unobserved = m1.field(decoded, "unobserved").require(List[Any])
  let edges = m1.field(decoded, "edges").require(List[Any])
  let texts = unobserved ?? [] |> all(m1.is_text)
  let linked = edges ?? [] |> all { |edge| valid_edge(edge, sites.len()) }
  let graph_valid = edges is Ok(_) and m1.field(decoded, "critical_path_kind") == "dominant-aggregate-stack"
    and unobserved is Ok(_) and texts and linked
  guard graph_valid else { fail "invalid profile call graph" }
  guard ! sites.is_empty() or allow_empty else { fail "profile has no attribution sites" }
  sites.len()
}

pure valid_edge(edge: Any, sites: Int) -> Bool {
  let counts = ["caller", "callee", "calls"] |> all { |key| m1.nonnegative_integer(m1.field(edge, key)) }
  m1.is_object(edge) and counts and (m1.field(edge, "caller").require(Int) ?? sites) < sites
    and (m1.field(edge, "callee").require(Int) ?? sites) < sites
}

# `text` without `prefix` at its start, like Python's `removeprefix`.
pure without_prefix(text: Str, prefix: Str) -> Str {
  if text.starts_with(prefix) { text[prefix.count_chars()..] } else { text }
}

## Profiles `script` once with `xsht profile` and returns each `proc` and
## `pure` site's calls and scalar-plan calls, with file names relative to the
## fixture directory. A missing or impossible scalar-plan count fails.
export proc call_routes(
  xsht: Str,
  script: Path,
  expected: Str,
  report: Path,
  root: Path,
) [fs, time, process, error] -> Result[List[Route], Error] {
  if report.exists() {
    report.remove()
  }

  let output = execute([xsht, "profile", "--quiet", "--json", f"{report}", f"{script}"], root, report.parent())?
  guard output.stdout == expected else { fail f"{script}: profile output mismatch" }
  let _ = profile_report(report, true)?
  routes_from(json.decode(report.read_text()?)?, script)
}

## The routes of a decoded profile report of `script`.
export proc routes_from(decoded: Any, script: Path) [error] -> Result[List[Route], Error] {
  let directory = script.parent()
  let sites = m1.field(decoded, "sites").require(List[Any])?
  collect {
    for site in sites {
      let kind = m1.field(site, "kind")
      continue unless kind == "proc" or kind == "pure"
      let name = m1.python_text(m1.field(site, "name"))
      let calls = m1.field(site, "calls").require(Int) ?? -1
      let scalar = m1.field(site, "scalar_plan_calls").require(Int)
      guard let counted = scalar else { fail f"{script}: missing or invalid scalar plan count at {name}" }
      guard 0 <= counted and counted <= calls else { fail f"{script}: missing or invalid scalar plan count at {name}" }
      let span = m1.field(site, "call_site_span")
      let file = m1.python_text(m1.field(site, "file"))
      yield Route(
        name: without_prefix(name, f"{directory}/"),
        file: if fp"{file}".parent() == directory { fp"{file}".name() } else { file },
        line: m1.field(site, "line").require()?,
        call_site_span: relative_span(span, directory),
        calls:,
        scalar_plan_calls: counted,
      )
    }
  }
}

# A call-site span whose file is in `directory`, with that file's name only.
pure relative_span(span: Any, directory: Path) -> Any {
  guard let fields = span.require(Map[Any]) else { return span }
  let file = m1.field(span, "file").require(Str) ?? ""
  return span unless fp"{file}".parent() == directory
  var copy = fields
  copy["file"] = fp"{file}".name()
  copy
}

# The fixture that formulation A of `name` shares with another pair, if any.
pure direct_fixture(name: Str) -> Str {
  match name {
    "local-return" => "inline-b"
    "nested" => "inline-b"
    "higher-order" => "inline-b"
    "import-constrained" => "constrained-b"
    else => f"{name}-a"
  }
}

# One measured cell: a context (or none) and a side.
type Cell = {context: Str?, side: Str, script: Path}

# Measures every cell once, in `order`, holding `window_lock` meanwhile.
proc measure_round(
  cells: List[Cell],
  xsh: Str,
  xsht: Str,
  report: Path,
  root: Path,
  window_lock: Path?,
  instructions: Bool,
) [fs, time, process, error] -> Result[List[Sample], Error] {
  guard window_lock == null else {
    let held = fs.lock(window_lock)?
    let measured = measure_cells(cells, xsh, xsht, report, root, instructions)?
    fs.unlock(held)
    return Ok(measured)
  }

  measure_cells(cells, xsh, xsht, report, root, instructions)
}

proc measure_cells(
  cells: List[Cell],
  xsh: Str,
  xsht: Str,
  report: Path,
  root: Path,
  instructions: Bool,
) [fs, time, process, error] -> Result[List[Sample], Error] {
  let measured: List[Sample] = collect {
    for cell in cells {
      yield measure(xsh, xsht, cell.script, report, root, instructions:)?
    }
  }
  Ok(measured)
}

# Records both sides' routes, holding `window_lock` meanwhile.
proc locked_routes(
  xsht: Str,
  a: Path,
  b: Path,
  expected: Str,
  report: Path,
  root: Path,
  window_lock: Path?,
) [fs, time, process, error] -> Result[Routes, Error] {
  guard window_lock == null else {
    let held = fs.lock(window_lock)?
    let routes = Routes(a: call_routes(xsht, a, expected, report, root)?, b: call_routes(xsht, b, expected, report, root)?)
    fs.unlock(held)
    return Ok(routes)
  }

  Routes(a: call_routes(xsht, a, expected, report, root)?, b: call_routes(xsht, b, expected, report, root)?)
}

## Runs the selected pairs at `size` for `repeats` rounds and returns the
## ranked rows. Fixtures are copied with the size substituted to scratch
## below the checkout's `.work/tmp`, beside the imported helper modules.
export proc run_pairs(
  root: Path,
  xsh: Str,
  xsht: Str,
  repeats: Int,
  size: Int,
  selection: Selection,
) [fs, time, process, error] -> Result[List[Row], Error] {
  let scratch_root = fp"{root}/.work/tmp"
  scratch_root.mkdir()
  let temp = fs.tempdir_in(scratch_root)?
  let scripts = temp.host_path()?
  let report = fp"{scripts}/runtime.json"
  for imported in ["helper.xsh", "projection.xsh"] {
    fp"{scripts}/{imported}".write(fp"{root}/{FIXTURES}/{imported}".read_text()?)
  }

  let variants: List[Str?] = if selection.contexts.is_empty() { [null] } else { [context for context in selection.contexts] }
  var rows: List[Row] = []
  for pair in PAIRS {
    continue unless selection.cases.is_empty() or pair.name in selection.cases
    let cells: List[Cell] = collect {
      for context in variants {
        for side in ["a", "b"] {
          let fixture = if side == "a" { direct_fixture(pair.name) } else { f"{pair.name}-b" }
          let original = fp"{root}/{FIXTURES}/{fixture}.xsh".read_text()?
          guard original.split("200000").len() == 2 else { fail f"{pair.name}-{side}: expected one size literal" }
          var source = original.replace("200000", with: f"{size}")
          let stem = if context == null { f"{pair.name}-{side}" } else { f"{pair.name}-{side}-{context}" }
          if context != null {
            source = with_context(source, context, fp"{scripts}/child-ready")?
          }

          let script = fp"{scripts}/{stem}.xsh"
          script.write(source)
          yield Cell(context:, side:, script:)
        }
      }
    }

    var measured: Map[List[Sample]] = {}
    for index in range(repeats) {
      let order = collect {
        for context in variants {
          let sides = [cell for cell in cells if cell.context == context]
          let ordered = if index % 2 == 0 { sides } else { [sides[1], sides[0]] }
          yield @ordered
        }
      }
      let round = measure_round(order, xsh, xsht, report, root, selection.window_lock, selection.instructions)?
      for position in range(order.len()) {
        let key = cell_key(order[position])
        let earlier = measured.get(key) ?? []
        measured[key] = [@earlier, round[position]]
      }
    }

    for context in variants {
      let a_cell = [cell for cell in cells if cell.context == context and cell.side == "a"][0]
      let b_cell = [cell for cell in cells if cell.context == context and cell.side == "b"][0]
      let a = measured[cell_key(a_cell)]
      let b = measured[cell_key(b_cell)]
      var row = evaluate(pair.name, pair.a_label, pair.b_label, expected_output(pair.name, size)?, a, b)?
      row.samples = SampleSet(a:, b:)
      if selection.routes {
        row.call_routes = locked_routes(xsht, a_cell.script, b_cell.script, row.output, fp"{scripts}/profile.json", root, selection.window_lock)?
      }

      row.size = size
      row.context = context
      rows += [row]
    }
  }

  rank(rows)
}

pure cell_key(cell: Cell) -> Str {
  f"{cell.context ?? "*"}/{cell.side}"
}

## A distribution as `median [min, max]` with four decimals.
export pure format_distribution(value: Distribution) -> Str {
  f"{value.median.format(precision: 4)} [{value.min.format(precision: 4)}, {value.max.format(precision: 4)}]"
}

## The report's lines, as the Python entry printed them.
export pure report_lines(rows: List[Row], repeats: Int, size: Int, routes: Bool) -> List[Str] {
  var lines = [f"{repeats} interleaved pairs, size {size}; seconds: median [min, max]"]
  for position in range(rows.len()) {
    let row = rows[position]
    let context = if row.context != null { f" [{row.context}]" } else { "" }
    lines += [
      f"{position + 1}. {row.name}{context}: {row.a_label} -> {row.b_label}; "
        + f"paired CPU B/A {format_distribution(row.cpu_ratio)}, "
        + f"paired wall B/A {format_distribution(row.wall_ratio)}; {row.status}",
    ]
    for side in ["a", "b"] {
      let data = side_of(row, side)
      lines += [
        f"   {side.upper()} CPU {format_distribution(data.cpu)}, wall {format_distribution(data.wall)}, "
          + f"preparation {format_distribution(data.preparation)}, "
          + f"execution {format_distribution(data.execution)}, "
          + f"run inclusive {format_distribution(data.run_inclusive)}",
        f"     managed execution bytes allocated {data.alloc_bytes.median.format(precision: 0)}, "
          + f"peak {data.peak_bytes.median.format(precision: 0)}",
      ]
      if data.instructions != null {
        lines += [f"     user instructions {format_distribution(data.instructions)}"]
      }

      if routes and row.call_routes != null {
        let sites = if side == "a" { row.call_routes.a } else { row.call_routes.b }
        lines += [f"     {site.name}: {site.scalar_plan_calls} scalar-plan calls of {site.calls}" for site in sites]
      }
    }

    lines += [f"   expected output: {row.output.trim()}"]
    if row.explanation != null {
      lines += [f"   cause: {row.explanation.description} ({row.explanation.citation})"]
    }
  }

  for gap in context_gaps(rows) {
    let percent = m1.signed_percent(gap.gap, 2)
    lines += [f"{gap.name} {gap.side.upper()} [{gap.context}]: {gap.instructions.format(precision: 0)} user instructions, {percent} against no context"]
  }

  lines
}

pure side_json(data: Side) -> Any {
  var object: Map[Any] = {}
  object["wall"] = data.wall
  object["cpu"] = data.cpu
  object["preparation"] = data.preparation
  object["execution"] = data.execution
  object["run_inclusive"] = data.run_inclusive
  object["alloc_count"] = data.alloc_count
  object["alloc_bytes"] = data.alloc_bytes
  object["peak_bytes"] = data.peak_bytes
  if data.instructions != null {
    object["instructions"] = data.instructions
  }

  object
}

## The JSON value that `--json` writes. Like Python's, a side without
## instruction counts has no `instructions` key, and a row has
## `call_routes` only with routes and `context` only with a context.
export pure json_value(rows: List[Row]) -> Any {
  let values = [row_json(row) for row in rows]
  values
}

pure row_json(row: Row) -> Any {
  var object: Map[Any] = {}
  object["name"] = row.name
  object["a_label"] = row.a_label
  object["b_label"] = row.b_label
  object["output"] = row.output
  object["a"] = side_json(row.a)
  object["b"] = side_json(row.b)
  object["cpu_ratio"] = row.cpu_ratio
  object["wall_ratio"] = row.wall_ratio
  object["execution_ratio"] = row.execution_ratio
  object["preparation_ratio"] = row.preparation_ratio
  object["explanation"] = row.explanation
  object["status"] = row.status
  if row.samples != null {
    object["samples"] = row.samples
  }

  if row.call_routes != null {
    object["call_routes"] = row.call_routes
  }

  if row.size != null {
    object["size"] = row.size
  }

  if row.context != null {
    object["context"] = row.context
  }

  object
}

## Parses the command line of `dev/performance/cli/abstraction.xsh`.
export proc parse_args(argv: List[Str]) [error] -> Result[Options, Error] {
  let values = m1.parse_flags(FLAGS, [], argv)?
  let repeats = m1.int_value(values, "--repeats", 7)
  guard repeats >= 1 else { return Err(m1.UsageError.Invalid("--repeats must be positive")) }
  let size = m1.int_value(values, "--size", 200000)
  guard 1 <= size and size <= 1000000 else { return Err(m1.UsageError.Invalid("--size must be between 1 and 1000000")) }
  let report = m1.last_value(values, "--json")
  let lock = m1.last_value(values, "--window-lock")
  Options(
    repeats:,
    size:,
    xsh: m1.last_value(values, "--xsh"),
    xsht: m1.last_value(values, "--xsht"),
    json: if report == null { null } else { fp"{report}" },
    cases: values.get("--case") ?? [],
    window_lock: if lock == null { null } else { fp"{lock}" },
    routes: "--routes" in values,
    contexts: values.get("--context") ?? [],
    instructions: "--instructions" in values,
  )
}
