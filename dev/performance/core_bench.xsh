##! The core command benchmark: times the core workloads against their
##! correctness oracles, and compares XSH with native commands and
##! standard-library Python. It also holds the helpers that other performance
##! harnesses share: the interrupt help line, the CPU pin of measured children
##! and the performance window lock.
##!
##! Run the benchmark through its entry,
##! `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH [--case NAME]... [--repeats N]
##! [--json RESULTS] [--comparators [--source-root ROOT] [--window-lock FILE]]`.
##! Each round runs every selected case once, alternating the order between
##! rounds, and every run must meet the shared oracle: status 0, the exact
##! stdout, no stderr, no timeout and an unchanged working directory.
##! `--comparators` runs the `wc`, `sort` and `awk` cases as XSH, as the
##! native command, and as `core_reference.py` (standard-library Python, which
##! stays Python because it is the subject of that row); `awk` also runs the
##! direct XSH aggregate.
##!
##! This is the port of `core_bench.py`. Samples are nanoseconds from
##! `time.measure`; the summaries are seconds. A thread's CPU mask is
##! inherited by every child that it starts, so a harness pins itself around a
##! measured child and restores the previous mask afterwards.

use performance.cli_options as options
use performance.core_cases as cases
use performance.fresh_source
use performance.measure

## The help line of a harness entry script that handles interruption.
export const INTERRUPT_HELP = "Ctrl-C cancels the run and cleans temporary work. SIGINT exits 130; other handled signals exit 128 plus the signal number."

## The case families of the benchmark.
export const FAMILIES = ["wc", "sort", "awk", "traversal", "json", "scan"]

## The shapes of every family, smallest first.
export const SHAPES = ["small", "medium", "large"]

# The families with a native and a Python comparator.
const COMPARED = ["wc", "sort", "awk"]

# How long one measured run may take, and one version probe.
const RUN_TIMEOUT = 60s
const PROBE_TIMEOUT = 5s

## The program name of the usage text.
export const PROGRAM = "core_bench.xsh"

## One run that met its oracle: wall and CPU nanoseconds, and the cycles when
## they were counted.
export type Sample = {wall_ns: Int, cpu_ns: Int, cycles: Int?}

## One measured command line and the stdout its run must print.
export type Invocation = {name: Str, expected_stdout: Bytes, argv: List[Str]}

## The distributions of one case: wall and CPU seconds, and cycles when every
## sample counted them.
export type Distributions = {wall: measure.Description, cpu: measure.Description, cycles: measure.Description?}

## The judged samples: how many rounds each case has, whether cycles were
## counted, and each case's distributions.
export type Evaluation = {samples: Int, cycles: Bool, cases: Map[Distributions]}

## Why a measurement is not usable. `Oracle` is a run that differs from its
## oracle, `Timeout` a run that outlived its limit, `Samples` samples that
## cannot be compared and `Comparator` a comparator that cannot run.
export error BenchError =
  Oracle(message: Str) |
  Timeout(message: Str) |
  Samples(message: Str) |
  Comparator(message: Str)

## The CPUs that this thread may run on. Fails when `core` is given and is not
## one of them.
export proc available_cpus(core: Int? = null) -> Result[List[Int], Error] {
  let available = process.affinity()?
  if core != null {
    guard core in available else { fail f"CPU {core} is outside the available affinity mask" }
  }

  Ok(available)
}

## Pins this thread, and so every child that it starts, to `core`, and returns
## the mask that `unpin` restores. A null `core` changes nothing.
export proc pin_cpu(core: Int?) -> Result[List[Int]?, Error] {
  return Ok(null) when core == null
  let previous = available_cpus(core)?
  process.set_affinity(0, [core])
  Ok(previous)
}

## Restores the mask that `pin_cpu` returned.
export proc unpin(previous: List[Int]?) -> Result[Unit, Error] {
  if previous != null {
    process.set_affinity(0, previous)
  }
}

## Takes the performance window lock at `lock`, creating the file, and holds
## it while the caller keeps the value. A null `lock` takes no lock.
export proc window(lock: Path?) -> Result[FsLock?, Error] {
  return Ok(null) when lock == null
  Ok(fs.lock(lock)?)
}

## Every case the benchmark knows: each family at each shape.
export pure case_names() -> List[Str] {
  [f"core-{family}-{shape}" for family in FAMILIES for shape in SHAPES]
}

# The cases a comparison runs when none is named.
pure compared_names() -> List[Str] {
  [f"core-{family}-{shape}" for family in COMPARED for shape in SHAPES]
}

# `items` in reverse order.
pure reversed(items: List[Str]) -> List[Str] {
  [items[items.len() - 1 - index] for index in range(items.len())]
}

# `values` in ascending order. A stream cannot sort `Float`.
pure ascending(values: List[Float]) -> List[Float] {
  var ordered = []
  for value in values {
    var placed = false
    let next: List[Float] = collect {
      for present in ordered {
        if ! placed and value < present {
          yield value
          placed = true
        }

        yield present
      }

      yield value unless placed
    }
    ordered = next
  }

  ordered
}

## The median, minimum and maximum of non-empty float `values`.
export pure describe_floats(values: List[Float]) -> Result[measure.Description, Error] {
  describe_ordered_floats(ascending(values))
}

pure describe_ordered_floats(ordered: List[Float]) -> Result[measure.Description, Error] {
  guard ! ordered.is_empty() else { fail "describe of an empty sample" }
  let middle = ordered.len() / 2
  let median = if ordered.len() % 2 == 1 { ordered[middle] } else { (ordered[middle - 1] + ordered[middle]) / 2.0 }
  Ok(measure.Description(median:, min: ordered[0], max: ordered[-1]))
}

## The median, minimum and maximum of non-empty nanosecond `values`, in
## seconds.
export pure describe_seconds(values: List[Int]) -> Result[measure.Description, Error] {
  let spread = measure.describe(values)?
  Ok(measure.Description(median: spread.median / 1.0e9, min: spread.min / 1.0e9, max: spread.max / 1.0e9))
}

# The ns count `value` as seconds.
pure seconds(value: Int) -> Float {
  value.float() / 1.0e9
}

## Judges the samples of every case: there must be some, every case needs the
## same nonzero number of them, and cycles must be counted for all samples or
## none.
export pure evaluate(samples: Map[List[Sample]]) -> Result[Evaluation, Error] {
  guard ! samples.is_empty() else { return Err(BenchError.Samples("no cases measured")) }
  let counts = [rows.len() for {value: rows} in samples].to_set()
  guard counts.len() == 1 and 0 not in counts else {
    return Err(BenchError.Samples("every case needs the same nonzero sample count"))
  }

  let cycles = [
    row.cycles
    for {value: rows} in samples
    for row in rows
  ]
  let missing = [value for value in cycles if value == null]
  guard missing.is_empty() or missing.len() == cycles.len() else {
    return Err(BenchError.Samples("incomplete cycle measurements"))
  }

  let counted = missing.is_empty()
  var judged: Map[Distributions] = {}
  for {key: name, value: rows} in samples {
    let described = if counted {
      measure.describe([row.cycles ?? 0 for row in rows])?
    } else {
      null
    }
    judged[name] = Distributions(
      wall: describe_seconds([row.wall_ns for row in rows])?,
      cpu: describe_seconds([row.cpu_ns for row in rows])?,
      cycles: described,
    )
  }

  Ok(Evaluation(counts.to_list()[0], counted, judged))
}

## Every entry below `directory`: its kind, permission bits and a file's
## SHA-256 or a link's target, by relative path. Links are not followed. A
## run that changes the directory changes its snapshot.
export proc snapshot(directory: Path) -> Result[Map[Str], Error] {
  var found: Map[Str] = {}
  for entry in fs.walk(directory, gitignore: false, hidden: true)? {
    continue when entry.path == directory
    let relative = entry.path.relative_to(directory).display()
    let mode = entry.mode % 4096
    found[relative] = match entry.kind {
      "symlink" => f"link {mode} {entry.path.readlink()?.display()}",
      "dir" => f"dir {mode}",
      "file" => f"file {mode} {hash.sha256(entry.path)?.hex()}",
      other => { fail f"unsupported fixture kind: {other}: {entry.path}" },
    }
  }

  Ok(found)
}

## How a finished run differs from its oracle, one phrase for each difference.
export pure differences(done: measure.Launch, expected: Bytes, effects: Bool) -> List[Str] {
  collect {
    yield f"exit {done.status}" when done.status != 0
    yield "stdout differs" when done.stdout != expected
    if ! done.stderr.is_empty() {
      let shown = done.stderr.slice(0, length: if done.stderr.len() < 200 { done.stderr.len() } else { 200 })
      yield f"stderr {(shown.utf8() ?? "(not UTF-8)").trim()}"
    }

    yield "working directory changed" when effects
  }
}

# Runs `argv` in `directory` under the window lock, if any. Only the run holds
# the lock.
proc launched(
  argv: List[Str],
  directory: Path,
  timeout: Duration,
  window_lock: Path?,
  scratch: Path,
) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  let _held = window(window_lock)?
  measure.launch(argv, directory, fresh_source.ENVIRONMENT, [], timeout, scratch)
}

## Runs `command` once in `directory` and checks it against its oracle: exit 0,
## the expected stdout, empty stderr and an unchanged directory. A run longer
## than `timeout` violates the oracle. With a `window_lock`, only the run
## itself holds the lock, not the snapshots around it. `scratch` is an
## existing directory for the run's captured output.
export proc measure_command(
  command: Invocation,
  directory: Path,
  timeout: Duration,
  window_lock: Path?,
  scratch: Path,
) [fs, process, env, time, error] -> Result[Sample, Error] {
  let program = fp"{command.argv[0]}"
  if "/" in command.argv[0] and ! program.exists() {
    fail f"[Errno 2] No such file or directory: '{program}'"
  }

  let initial = snapshot(directory)?
  let attempt = launched(command.argv, directory, timeout, window_lock, scratch)
  let done = attempt ?? { |failure|
    if failure is Timeout {
      return Err(BenchError.Timeout(f"{command.name}: timeout violates the oracle"))
    }

    return Err(failure)
  }
  let effects = initial != snapshot(directory)?
  let found = differences(done, command.expected_stdout, effects)
  guard found.is_empty() else {
    return Err(BenchError.Oracle(f"{command.name}: observation differs from the oracle: {found.join(", ")}"))
  }

  Ok(Sample(wall_ns: done.wall_ns, cpu_ns: done.user_ns + done.system_ns, cycles: null))
}

## The command line that runs `case` with `xsh`.
export pure workload_command(case: cases.Workload, xsh: Path) -> Invocation {
  let tail = if case.arguments.is_empty() { [] } else { ["--", @case.arguments] }
  Invocation(case.name, case.expected_stdout, [xsh.display(), case.script.display(), @tail])
}

# The scratch directory below `root`.
proc scratch_below(root: Path) [fs, error] -> Result[Path, Error] {
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  Ok(scratch)
}

## Times the `names` cases of the checkout `root` with `xsh`: one warmup run
## each, then `repeats` interleaved rounds whose order alternates. Every run
## must meet its oracle.
export proc time_cases(
  root: Path,
  xsh: Path,
  names: List[Str],
  repeats: Int,
) [fs, process, env, time, error] -> Result[Evaluation, Error] {
  let scratch = scratch_below(root)?
  let pid = process.current_pid()?
  let judged = tempdir temporary at fp"{scratch}/core-bench-{pid}" {
    let fixtures = temporary.resolve()?
    var commands: Map[Invocation] = {
      name: workload_command(cases.prepare_case(name, fixtures:, source_root: root)?, xsh)
      for name in names
    }
    for name in names {
      let _ = measure_command(commands[name], fp"{fixtures}/{name}", RUN_TIMEOUT, null, fixtures)?
    }

    var samples: Map[List[Sample]] = {name: [] for name in names}
    for index in range(repeats) {
      for name in if index % 2 == 0 { names } else { reversed(names) } {
        let sample = measure_command(commands[name], fp"{fixtures}/{name}", RUN_TIMEOUT, null, fixtures)?
        samples[name] = [@samples[name], sample]
      }
    }

    evaluate(samples)?
  }?
  Ok(judged)
}

## One command line of a comparison, under its row name.
export type Contender = {key: Str, command: Invocation}

# The executable that `name` names on the search path.
proc native_executable(name: Str) -> Result[Path, Error] {
  process.which(name) ?? { |_| return Err(BenchError.Comparator(f"{name}: native comparator is unavailable")) }
}

## The rows of one comparison of `case`, in measurement order: `xsh`, the
## `native` command, the `python` reference and, for `awk`, `xsh_direct`.
## `root` is the checkout that holds the Python reference and the direct
## script; `python` is the interpreter that runs the reference.
export proc comparators(case: cases.Workload, xsh: Path, root: Path, python: Path) -> Result[List[Contender], Error] {
  let family = case.name.split("-")[1]
  guard family in COMPARED else {
    return Err(BenchError.Comparator(f"{case.name}: comparators only support wc, sort and awk"))
  }

  let executable = native_executable(family)?
  let source = workload_command(case, xsh)
  let input = case.arguments[-1]
  let native = if family == "wc" { ["-l", @case.arguments[1..]] } else { case.arguments }
  var rows = [
    Contender("xsh", source),
    Contender(
      "native",
      Invocation(case.name, case.expected_stdout, [executable.display(), @native]),
    ),
    Contender(
      "python",
      Invocation(
        case.name,
        case.expected_stdout,
        [
          python.display(),
          "-B",
          f"{root}/dev/performance/core_reference.py",
          family,
          input,
        ],
      ),
    ),
  ]
  if family == "awk" {
    rows += [
      Contender(
        "xsh_direct",
        Invocation(
          case.name,
          case.expected_stdout,
          [
            xsh.display(),
            f"{root}/dev/performance/fixtures/core-cases/direct-aggregate.xsh",
            "--",
            input,
          ],
        ),
      ),
    ]
  }

  Ok(rows)
}

## The identity of the native executable of `family`: for `awk`, the first
## banner line that names BusyBox, GNU Awk or mawk (or the first line that is
## not a usage or error line) of `--version` or `-W version`; otherwise its
## resolved path.
export proc native_identity(
  executable: Path,
  family: Str,
  window_lock: Path?,
  scratch: Path,
) [fs, process, env, time, error] -> Result[Str, Error] {
  let located = (executable.resolve() ?? executable).display()
  return Ok(located) when family != "awk"
  for arguments in [["--version"], ["-W", "version"]] {
    let probe = launched([executable.display(), @arguments], fs.cwd()?, PROBE_TIMEOUT, window_lock, scratch) ?? { |_|
      continue
    }
    let output = (probe.stdout.utf8() ?? "") + (probe.stderr.utf8() ?? "")
    let lines = [line.trim() for line in output.split("\n") if ! line.trim().is_empty()]
    let busybox = [line for line in lines if "BusyBox v" in line]
    return Ok(f"{busybox[0]} awk applet") when ! busybox.is_empty()
    var identity = ""
    for line in lines {
      if "GNU Awk " in line or "mawk " in line {
        identity = line
        break
      }
    }

    if identity == "" {
      for line in lines {
        let lowered = line.lower()
        if ! (lowered.starts_with("awk:") or lowered.starts_with("usage:")) {
          identity = line
          break
        }
      }
    }

    return Ok(identity) when probe.status == 0 and identity != ""
  }

  Ok(located)
}

## The order that round `index` of a comparison measures its rows in: rotated by
## the round, and reversed in odd rounds.
export pure rotation(keys: List[Str], index: Int) -> List[Str] {
  let shift = index % keys.len()
  let rotated = [@keys[shift..], @keys[..shift]]
  if index % 2 == 1 { reversed(rotated) } else { rotated }
}

# The nanoseconds of `metric` (`wall` or `cpu`) in `sample`.
pure metric_ns(sample: Sample, metric: Str) -> Int {
  if metric == "wall" { sample.wall_ns } else { sample.cpu_ns }
}

# The distribution of the ratios of `tops` to `bottoms`, round by round, of
# one metric.
pure ratio_spread(tops: List[Sample], bottoms: List[Sample], metric: Str) -> Result[measure.Description, Error] {
  let ratios: List[Float] = collect {
    for index in range(tops.len()) {
      let bottom = metric_ns(bottoms[index], metric)
      guard bottom > 0 else { return Err(BenchError.Samples("a comparator took no measurable time")) }
      yield metric_ns(tops[index], metric).float() / bottom.float()
    }
  }

  # Measured integer nanoseconds divided by positive integers are finite.
  describe_ordered_floats(ratios |> sort())
}

# The wall and CPU ratios of `tops` to `bottoms`.
pure ratio_row(tops: List[Sample], bottoms: List[Sample]) -> Result[Map[measure.Description], Error] {
  Ok({wall: ratio_spread(tops, bottoms, "wall")?, cpu: ratio_spread(tops, bottoms, "cpu")?})
}

# The wall and CPU distributions of `rows`, in seconds.
pure summary_row(rows: List[Sample]) -> Result[Map[measure.Description], Error] {
  Ok({wall: describe_seconds([row.wall_ns for row in rows])?, cpu: describe_seconds([row.cpu_ns for row in rows])?})
}

# The resolved path of the executable that `argv` starts.
proc resolved_program(argv: List[Str]) -> Str {
  let program = fp"{argv[0]}"
  (program.resolve() ?? program).display()
}

# The value of environment variable `name`, or null when it is not set.
proc optional_env(name: Str) [env] -> Str? {
  if let Ok(value) = env.get(name) { value } else { null }
}

# The text of the Python interpreter's version, as `sys.version`.
proc python_version(python: Path) [process, error] -> Result[Str, Error] {
  let text = run.text --timeout=5s $python -I -c "import sys; sys.stdout.write(sys.version)"
  Ok(text)
}

# The measurements of one compared case below `fixtures`.
proc compare_case(
  name: Str,
  fixtures: Path,
  xsh: Path,
  root: Path,
  source_root: Path,
  repeats: Int,
  python: Path,
  window_lock: Path?,
) [fs, process, env, time, error] -> Result[Map[Any], Error] {
  let case = cases.prepare_case(name, fixtures:, source_root:)?
  let rows = comparators(case, xsh, root, python)?
  let directory = fp"{fixtures}/{name}"
  let keys = [row.key for row in rows]
  var commands: Map[Invocation] = {}
  var first: Map[Sample] = {}
  var samples: Map[List[Sample]] = {}
  for row in rows {
    commands[row.key] = row.command
    first[row.key] = measure_command(row.command, directory, RUN_TIMEOUT, window_lock, fixtures)?
    samples[row.key] = []
  }

  for index in range(repeats) {
    for key in rotation(keys, index) {
      let sample = measure_command(commands[key], directory, RUN_TIMEOUT, window_lock, fixtures)?
      samples[key] = [@samples[key], sample]
    }
  }

  var ratios: Map[Any] = {}
  var summary: Map[Any] = {}
  var series: Map[Any] = {}
  var firsts: Map[Any] = {}
  var argvs: Map[Any] = {}
  var executables: Map[Any] = {}
  for key in keys {
    summary[key] = summary_row(samples[key])?
    series[key] = [timing_json(sample) for sample in samples[key]]
    firsts[key] = timing_json(first[key])
    argvs[key] = commands[key].argv
    executables[key] = resolved_program(commands[key].argv)
    ratios[key] = ratio_row(samples["xsh"], samples[key])? when key != "xsh"
  }

  let environment: Map[Any] = {
    LC_ALL: optional_env("LC_ALL"),
    LC_CTYPE: optional_env("LC_CTYPE"),
    LANG: optional_env("LANG"),
  }
  let identity = native_identity(fp"{commands["native"].argv[0]}", case.name.split("-")[1], window_lock, fixtures)?
  var row: Map[Any] = {
    commands: argvs,
    executables: executables,
    native_identity: identity,
    python_version: python_version(python)?,
    environment: environment,
    first: firsts,
    samples: series,
    summary: summary,
    xsh_to_comparator_ratio: ratios,
  }
  if "xsh_direct" in samples.keys() {
    row["xsh_direct_to_python_ratio"] = ratio_row(samples["xsh_direct"], samples["python"])?
  }

  Ok(row)
}

# One sample as the `wall` and `cpu` seconds of a result row.
pure timing_json(sample: Sample) -> Map[Float] {
  {wall: seconds(sample.wall_ns), cpu: seconds(sample.cpu_ns)}
}

## Compares XSH with the native command and the Python reference on each of
## the `names` cases of the checkout `root`: `repeats` rotating rounds after a
## first run, every run meeting its oracle. Case scripts come from
## `source_root`. The result maps each case to its commands, executables,
## environment, samples, summaries and ratios. `target` is rewritten with the
## results so far after each case.
export proc compare(
  root: Path,
  xsh: Path,
  names: List[Str],
  repeats: Int,
  source_root: Path,
  window_lock: Path?,
  target: Path?,
) [fs, process, env, time, error] -> Result[Map[Any], Error] {
  let scratch = scratch_below(root)?
  let python = native_executable("python3")?
  var results: Map[Any] = {}
  let pid = process.current_pid()?
  tempdir temporary at fp"{scratch}/core-comparators-{pid}" {
    let fixtures = temporary.resolve()?
    for name in names {
      results[name] = compare_case(name, fixtures, xsh, root, source_root, repeats, python, window_lock)?
      if let written = target { measure.write_json(written, results) }
    }
  }?
  Ok(results)
}

## The parsed command line.
export type Request = {
  xsh: Path,
  cases: List[Str]?,
  repeats: Int,
  json: Path?,
  source_root: Path?,
  window_lock: Path?,
  comparators: Bool,
}

# The `{core-wc-small,...}` choice list of the usage text.
pure choice_list() -> Str {
  "{" + case_names().join(",") + "}"
}

## The usage text that precedes every usage error.
export pure usage() -> Str {
  let pad = "                      "
  f"usage: core_bench.xsh [-h] --xsh XSH\n{pad}[--case {choice_list()}]\n{pad}[--repeats REPEATS] [--json JSON]\n{pad}[--source-root SOURCE_ROOT] [--window-lock WINDOW_LOCK]\n{pad}[--comparators]\n"
}

## The text of `--help`.
export pure help_text() -> Str {
  let lines = [
    "",
    "Time the core command workloads against their correctness oracles.",
    "",
    "options:",
    "  -h, --help            show this help message and exit",
    "  --xsh XSH",
    f"  --case {choice_list()}",
    "  --repeats REPEATS",
    "  --json JSON",
    "  --source-root SOURCE_ROOT",
    "                        source checkout for comparator runs",
    "  --window-lock WINDOW_LOCK",
    "                        serialize each measured child with this lock",
    "  --comparators         compare XSH with native and Python core text commands",
    "",
    "Example: xsh dev/performance/cli/core_bench.xsh -- --xsh target/xsh",
    "--comparators --case core-wc-small. Ctrl-C cancels the run and cleans",
    "temporary work. SIGINT exits 130; other handled signals exit 128 plus the",
    "signal number.",
  ]
  usage() + lines.join("\n") + "\n"
}

## The command line, as `argparse` read it. A failure is a `Refusal`: `Help`
## or `Invalid` with the message that follows `core_bench.xsh: error: `.
export pure parse_request(argv: List[Str]) -> Result[Request, Error] {
  let specification = [
    options.single("--xsh", required: true),
    options.choice("--case", case_names(), kind: .Repeated),
    options.integer("--repeats"),
    options.single("--json"),
    options.single("--source-root"),
    options.single("--window-lock"),
    options.switch("--comparators"),
  ]
  let values = options.parse(specification, argv)?
  let repeats = options.integer_value(options.last(values, "--repeats") ?? "7") ?? 7
  guard repeats >= 1 else { return Err(options.Refusal.Invalid("--repeats must be positive")) }
  let compared = "--comparators" in values.keys()
  let source_root = if let text = options.last(values, "--source-root") { options.normalized(text) } else { null }
  let window_lock = if let text = options.last(values, "--window-lock") { options.normalized(text) } else { null }
  if ! compared and (source_root != null or window_lock != null) {
    return Err(options.Refusal.Invalid("--source-root and --window-lock require --comparators"))
  }

  let named = values.get("--case") ?? []
  let json = if let text = options.last(values, "--json") { options.normalized(text) } else { null }
  Ok(
    Request(
      xsh: options.normalized(options.last(values, "--xsh") ?? ""),
      cases: if named.is_empty() {
        null
      } else {
        named
      },
      repeats:,
      json:,
      source_root:,
      window_lock:,
      comparators: compared,
    ),
  )
}

## The report of an evaluated run: its header line, then each of `names`.
export pure report_lines(evaluation: Evaluation, names: List[Str]) -> List[Str] {
  collect {
    yield f"{evaluation.samples} interleaved rounds; every run matched its oracle"
    for name in names {
      if let Ok(found) = evaluation.cases.get(name) {
        let {wall, cpu, ..} = found
        yield f"{name}: wall {wall.median.format(precision: 4)} [{wall.min.format(precision: 4)}, {wall.max.format(precision: 4)}] s; CPU {cpu.median.format(precision: 4)} [{cpu.min.format(precision: 4)}, {cpu.max.format(precision: 4)}] s"
      }
    }
  }
}

# `path` made absolute against the working directory, resolving links when it
# exists, as Python's `Path.resolve`.
proc resolved(path: Path) [fs, error] -> Result[Path, Error] {
  if let Ok(found) = path.resolve() { return Ok(found) }
  if path.starts_with(p"/") { Ok(path) } else { Ok(fp"{fs.cwd()?}/{path}") }
}

## The evaluation as the JSON object the benchmark writes: each case's wall and
## CPU distributions, and its cycles only when they were counted.
export pure evaluation_json(evaluation: Evaluation) -> Map[Any] {
  var cases: Map[Any] = {}
  for {key: name, value: row} in evaluation.cases {
    var entry: Map[Any] = {wall: row.wall, cpu: row.cpu}
    if let counted = row.cycles { entry["cycles"] = counted }
    cases[name] = entry
  }

  {samples: evaluation.samples, cycles: evaluation.cycles, cases: cases}
}

# Measures what `request` asks for and prints the report.
proc report(root: Path, request: Request) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let xsh = resolved(request.xsh)?
  if request.comparators {
    let names = request.cases ?? compared_names()
    if let target = request.json { measure.write_json(target, {}) }
    let source = resolved(request.source_root ?? root)?
    let result = compare(root, xsh, names, request.repeats, source, request.window_lock, request.json)?
    print (json.encode(result, pretty: true)?)
  } else {
    let names = request.cases ?? case_names()
    let evaluation = time_cases(root, xsh, names, request.repeats)?
    for line in report_lines(evaluation, names) {
      print $line
    }

    if let target = request.json { measure.write_json(target, evaluation_json(evaluation)) }
  }
}

## Runs the benchmark command line for the checkout `root` and returns its exit
## status: 0 after a complete measurement, 1 when a measurement failed and 2
## for a refused command line. Help goes to standard output; usage errors and
## failures go to standard error.
export proc command_line(root: Path, argv: List[Str]) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let request = parse_request(argv) ?? { |refusal|
    match refusal {
      options.Refusal.Help {..} => {
        io.write_stdout(help_text())
        return Ok(0)
      }
      options.Refusal.Invalid {message} => {
        io.write_stderr(f"{usage()}{PROGRAM}: error: {message}\n")
        return Ok(2)
      }
      else => {
        io.write_stderr(f"{usage()}{PROGRAM}: error: {refusal.message}\n")
        return Ok(2)
      }
    }
  }
  match report(root, request) {
    Ok(_) => Ok(0)
    Err(failure) => {
      io.write_stderr(f"measurement failed: {failure.message}\n")
      Ok(1)
    }
  }
}
