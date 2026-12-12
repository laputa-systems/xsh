##! The paired reference/candidate benchmark of the embedded standard-library
##! port, ported from `run.py`.
##!
##! Each workload runs alternately on the reference and candidate binaries so
##! that CPU frequency, cache and scheduler drift affect both sides equally.
##! Results retain independent rounds and report the median of their sample
##! medians. `run.xsh` and `parity.xsh` are the entry scripts; `run_main` and
##! `parity_main` return their exit status.

use port_parity

# The lines of the generated Unicode workload, repeated in order.
const UNICODE_SEEDS = [
  "The quick brown fox jumps over the lazy dog beside the river.",
  "  indented continuation with tabs\tand trailing space   ",
  "A tight line.",
  "café naïve résumé — punctuation and an em dash.",
  "日本語の行と中文的一行以及 emoji 😀 mixed in.",
  "",
]

## The container shell of a Linux round: it binds the committed fixtures over
## `/proc`, prints their digests and runs the measuring command.
export const LINUX_ROUND_SHELL = "mount --bind /work/bench/stdlib-port/fixtures/modules-200.txt /proc/modules && mount --bind /work/bench/stdlib-port/fixtures/meminfo.txt /proc/meminfo && mount --bind /work/bench/stdlib-port/fixtures/uptime.txt /proc/uptime && test \"$(wc -l </proc/modules)\" -eq 200 && sha256sum /proc/modules /proc/meminfo /proc/uptime && exec \"$@\""

const UNITS = "milliseconds, median of independent round medians of wall-clock samples"
const BUDGET_FORMULA = "cold: C - B <= max(0.05 * B, 1.0 ms); end_to_end: C - B <= max(0.10 * B, 2.0 ms)"
const LINUX_SKIP = "Linux-only workload; rerun in the pinned container with --linux"

## One frozen workload: its script `NAME.xsh`, its budget class (`cold` or
## `end_to_end`), its samples per round, and whether it reads Linux-only host
## paths and so runs only in the pinned container.
export type Workload = {name: Str, kind: Str, samples: Int, linux_only: Bool}

## Each workload class uses one frozen script. Linux-only workloads run in the
## pinned test container because their entries read `/proc` and `/sys`; the
## runner reports them as skipped when it is not given a Linux binary.
export const WORKLOADS: List[Workload] = [
  # Cold startup: a fresh process through a fixed tiny script.
  Workload(name: "cold_trivial", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_template", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_quote", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_pad", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_cli_parse", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_cli_usage", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_cli_error", kind: "cold", samples: 60, linux_only: false),
  Workload(name: "cold_dynamic_ref", kind: "cold", samples: 40, linux_only: false),
  # CLI.
  Workload(name: "cli_small_schema", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "cli_wide_schema", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "cli_repeated_parse", kind: "end_to_end", samples: 30, linux_only: false),
  # Text and formatting.
  Workload(name: "text_wrap_unicode", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "text_pad_batch", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "fmt_batch", kind: "end_to_end", samples: 30, linux_only: false),
  # Quoting and tokenization.
  Workload(name: "quote_batch", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "quote_edge_cases", kind: "end_to_end", samples: 30, linux_only: false),
  # MIME and INI.
  Workload(name: "mime_batch", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "ini_large_record", kind: "end_to_end", samples: 30, linux_only: false),
  # JSON.
  Workload(name: "json_path_ops", kind: "end_to_end", samples: 30, linux_only: false),
  # This workload takes many seconds per process. Ten samples in each of
  # three independent rounds retain 30 observations without a single long round.
  Workload(name: "json_lines_batch", kind: "end_to_end", samples: 10, linux_only: false),
  # Environment.
  Workload(name: "env_typed_lookups", kind: "end_to_end", samples: 30, linux_only: false),
  # Checksum parsing.
  Workload(name: "checksum_batch", kind: "end_to_end", samples: 30, linux_only: false),
  # Real commands and tooling (project-wide check/lint run outside the runner).
  Workload(name: "core_command", kind: "end_to_end", samples: 30, linux_only: false),
  # Linux entries under test: eager acquisition plus row interpretation,
  # measured separately from stream creation and from how much of the stream
  # a consumer takes. They read fixed host paths, so they run in the
  # Dockerfile.test container against fixtures staged at those fixed paths.
  Workload(name: "linux_uptime", kind: "end_to_end", samples: 30, linux_only: true),
  Workload(name: "linux_meminfo", kind: "end_to_end", samples: 30, linux_only: true),
  Workload(name: "linux_memory", kind: "end_to_end", samples: 30, linux_only: true),
  Workload(name: "linux_os_release", kind: "end_to_end", samples: 30, linux_only: true),
  Workload(name: "linux_modules_full", kind: "end_to_end", samples: 30, linux_only: true),
  Workload(name: "linux_modules_partial", kind: "end_to_end", samples: 30, linux_only: true),
  # Native controls: paths the port must not slow down.
  Workload(name: "native_control", kind: "end_to_end", samples: 30, linux_only: false),
  Workload(name: "native_hash_control", kind: "end_to_end", samples: 30, linux_only: false),
  # No gated Linux prototypes remain enabled: every measured prototype failed
  # its gate and returned to native code, so there is nothing ported to measure.
]

## Every frozen workload currently exits zero, including the handled CLI
## error. A future expected nonzero case must be named here so timing still
## rejects unexpected statuses while parity compares the exact result.
export const EXPECTED_STATUSES: Map[Int] = {}

## The exit status workload `name` must report.
export pure expected_status(name: Str) -> Int {
  EXPECTED_STATUSES.get(name) ?? 0
}

## One round of one workload: the side order of its warmup and of each sample
## pair, its raw samples in milliseconds, and their medians.
export type Round = {
  index: Int,
  warmup_order: List[Str],
  sample_order: List[List[Str]],
  reference_samples_ms: List[Float],
  candidate_samples_ms: List[Float],
  reference_median_ms: Float,
  candidate_median_ms: Float,
}

## The paired-round decision for one workload.
export type Summary = {
  reference_rounds: List[Float],
  candidate_rounds: List[Float],
  reference_samples: List[Float],
  candidate_samples: List[Float],
  reference_median_ms: Float,
  candidate_median_ms: Float,
  reference_round_mad_ms: Float?,
  candidate_round_mad_ms: Float?,
  delta_ms: Float,
  budget_ms: Float,
  spread_ms: Float?,
  verdict: Str,
  passed: Bool?,
}

## The report entry of one measured workload.
export type WorkloadReport = {
  kind: Str,
  samples_per_round: Int,
  round_data: List[Round],
  parity: port_parity.Parity,
  reference_rounds: List[Float],
  candidate_rounds: List[Float],
  reference_samples: List[Float],
  candidate_samples: List[Float],
  reference_median_ms: Float,
  candidate_median_ms: Float,
  reference_round_mad_ms: Float?,
  candidate_round_mad_ms: Float?,
  delta_ms: Float,
  budget_ms: Float,
  spread_ms: Float?,
  verdict: Str,
  performance_passed: Bool?,
  passed: Bool?,
}

## The median of `values`, as `statistics.median` computes it.
export pure median(values: List[Float]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "no median for empty data" }
  let sorted = sorted_floats(values)
  let middle = sorted.len() / 2
  if sorted.len() % 2 == 1 { Ok(sorted[middle]) } else { Ok((sorted[middle - 1] + sorted[middle]) / 2.0) }
}

# `values` in ascending order. Pipeline sorts take no Float key.
pure sorted_floats(values: List[Float]) -> List[Float] {
  var sorted = []
  for value in values {
    var index = sorted.len()
    while index > 0 and sorted[index - 1] > value { index -= 1 }
    sorted = [@sorted[0..index], value, @sorted[index..]]
  }

  sorted
}

## The allowed candidate-minus-reference increase: `max(5% of reference, 1 ms)`
## for cold workloads and `max(10% of reference, 2 ms)` end to end.
export pure budget_for(kind: Str, reference_ms: Float) -> Result[Float, Error] {
  match kind {
    "cold" => Ok(larger(0.05 * reference_ms, 1.0))
    "end_to_end" => Ok(larger(0.10 * reference_ms, 2.0))
    else => fail f"unknown workload kind: {kind}"
  }
}

pure larger(left: Float, right: Float) -> Float {
  if left >= right { left } else { right }
}

pure absolute(value: Float) -> Float {
  if value < 0.0 { -value } else { value }
}

## Qualifies the fixed gate with paired round spread: a verdict needs at
## least five rounds, and the combined median absolute deviation of the round
## medians must lie wholly above (regression) or within (pass) the budget.
export pure summarize_rounds(kind: Str, rounds: List[Round]) -> Result[Summary, Error] {
  let reference_rounds = [round.reference_median_ms for round in rounds]
  let candidate_rounds = [round.candidate_median_ms for round in rounds]
  let reference = median(reference_rounds)?
  let candidate = median(candidate_rounds)?
  let budget = budget_for(kind, reference)?
  let reference_mad: Float? = if rounds.len() > 1 {
    median([absolute(value - reference) for value in reference_rounds])?
  } else {
    null
  }

  let candidate_mad: Float? = if rounds.len() > 1 {
    median([absolute(value - candidate) for value in candidate_rounds])?
  } else {
    null
  }

  let delta = median([candidate_rounds[index] - reference_rounds[index] for index in range(rounds.len())])?
  let spread: Float? = if let left = reference_mad { left + (candidate_mad ?? 0.0) } else { null }
  let combined = spread ?? 0.0
  let verdict = if rounds.len() < 5 {
    "inconclusive"
  } else if delta - combined > budget {
    "regression"
  } else if delta + combined <= budget {
    "pass"
  } else {
    "inconclusive"
  }

  let passed: Bool? = if verdict == "inconclusive" { null } else { verdict == "pass" }
  Ok(
    Summary(
      reference_rounds:,
      candidate_rounds:,
      reference_samples: [
        value
        for round in rounds
        for value in round.reference_samples_ms
      ],
      candidate_samples: [
        value
        for round in rounds
        for value in round.candidate_samples_ms
      ],
      reference_median_ms: reference,
      candidate_median_ms: candidate,
      reference_round_mad_ms: reference_mad,
      candidate_round_mad_ms: candidate_mad,
      delta_ms: delta,
      budget_ms: budget,
      spread_ms: spread,
      verdict:,
      passed:,
    ),
  )
}

## The exact bytes of `fixtures/unicode.txt`: the seed lines repeated until at
## least 1,100,000 bytes are written.
export pure unicode_fixture() -> Bytes {
  var written = 0
  var index = 0
  let chunks = collect {
    while written < 1100000 {
      let line = UNICODE_SEEDS[index % UNICODE_SEEDS.len()]
      yield line + "\n"
      written += line.byte_len() + 1
      index += 1
    }
  }

  bytes.from_text(chunks.join(""))
}

# Whether `file` is a regular file, following links, as `os.path.isfile` says.
proc is_regular(file: Path) [fs, error] -> Result[Bool, Error] {
  guard file.exists() else { return Ok(false) }
  Ok(fs.stat(file, follow_symlinks: true)?.kind == "file")
}

## Restores the generated workload input if its bytes differ from the fixed
## seed, and returns the digest of the expected bytes.
export proc ensure_unicode_fixture(file: Path) [fs, error] -> Result[Str, Error] {
  let expected = unicode_fixture()
  let digest = expected.sha256().hex()
  if ! is_regular(file) or port_parity.sha256_file(file)? != digest {
    file.write(expected)
  }

  Ok(digest)
}

## Restores the generated input and identifies every fixed workload fixture,
## keyed as `fixtures/NAME`.
export proc ensure_fixtures(here: Path) [fs, error] -> Result[Map[Str], Error] {
  let directory = fp"{here}/fixtures"
  directory.mkdir()
  let unicode = ensure_unicode_fixture(fp"{directory}/unicode.txt")?
  let modules = fp"{directory}/modules-200.txt"
  guard modules.read_lines()?.len() == 200 else { fail "modules-200.txt must contain exactly 200 rows" }
  for name in ["meminfo.txt", "uptime.txt"] {
    guard is_regular(fp"{directory}/{name}") else { fail f"missing committed Linux fixture: {name}" }
  }

  Ok(
    {
      "fixtures/unicode.txt": unicode,
      "fixtures/modules-200.txt": port_parity.sha256_file(modules)?,
      "fixtures/meminfo.txt": port_parity.sha256_file(fp"{directory}/meminfo.txt")?,
      "fixtures/uptime.txt": port_parity.sha256_file(fp"{directory}/uptime.txt")?,
    },
  )
}

## Runs `script` once with `binary` from `here`, its stdout discarded and its
## stderr kept in `errors`, and returns the wall time in milliseconds. An exit
## status other than `expected` fails with the start of its stderr.
export proc run_once(
  binary: Str,
  script: Path,
  expected: Int,
  here: Path,
  errors: Path,
) [fs, process, time, error] -> Result[Float, Error] {
  let command = process.command_argv(
    binary,
    [binary, script],
    cwd: here,
    stdout: p"/dev/null",
    stderr: errors,
  )
  let start = time.monotonic()?
  let status = process.run(command)?
  let elapsed = time.monotonic()? - start
  let code = port_parity.status_code(status)?
  if code != expected {
    let detail = port_parity.first_chars(port_parity.bytes_text(errors.read_bytes()?), 400)
    fail f"{binary} {script} exited {code}, expected {expected}: {detail}"
  }

  Ok(elapsed.float() / 1000000.0)
}

pure pair(first: Str, second: Str) -> List[Str] {
  [first, second]
}

## The side order of a round's warmup: reference first in even rounds.
export pure warmup_order(round_index: Int) -> List[Str] {
  if round_index % 2 == 1 { pair("candidate", "reference") } else { pair("reference", "candidate") }
}

## The side order of one sample pair: it alternates across samples and rounds.
export pure sample_sides(round_index: Int, index: Int) -> List[Str] {
  if (round_index + index) % 2 == 0 { pair("reference", "candidate") } else { pair("candidate", "reference") }
}

## Measures one workload with the two sides interleaved, keeping the order and
## the raw samples so the median can be checked without running it again.
export proc measure(
  reference: Str,
  candidate: Str,
  name: Str,
  samples: Int,
  round_index: Int,
  here: Path,
  errors: Path,
) [fs, process, time, error] -> Result[Round, Error] {
  let script = fp"{here}/{name}.xsh"
  let expected = expected_status(name)
  let warmup = warmup_order(round_index)
  for side in warmup {
    let _ = run_once(if side == "reference" { reference } else { candidate }, script, expected, here, errors)?
  }

  var ref = []
  var cand = []
  var order = []
  for index in range(samples) {
    let sides = sample_sides(round_index, index)
    order += [sides]
    for side in sides {
      if side == "reference" {
        ref += [run_once(reference, script, expected, here, errors)?]
      } else {
        cand += [run_once(candidate, script, expected, here, errors)?]
      }
    }
  }

  Ok(
    Round(
      index: round_index,
      warmup_order: warmup,
      sample_order: order,
      reference_samples_ms: ref,
      candidate_samples_ms: cand,
      reference_median_ms: median(ref)?,
      candidate_median_ms: median(cand)?,
    ),
  )
}

## The `docker run` arguments of one Linux round.
export pure linux_round_arguments(
  reference: Str,
  candidate: Str,
  workloads: List[Workload],
  round_index: Int,
  root: Path,
  image: Str,
) -> List[Str] {
  var arguments = [
    "run",
    "--rm",
    "--privileged",
    "--platform",
    "linux/arm64",
    "-v",
    f"{root}:/work:ro",
    "-v",
    f"{reference}:/bench/reference/xsh:ro",
    "-v",
    f"{candidate}:/bench/candidate/xsh:ro",
    "-w",
    "/work/bench/stdlib-port",
    "-e",
    "TARGET=aarch64-unknown-linux-musl",
    "-e",
    "XSH_LINUX_REAL=1",
    image,
    "sh",
    "-c",
    LINUX_ROUND_SHELL,
    "sh",
    "/bench/candidate/xsh",
    "/work/bench/stdlib-port/linux-runner.xsh",
    "--",
    "/bench/reference/xsh",
    "/bench/candidate/xsh",
    f"{round_index}",
  ]
  for workload in workloads {
    arguments += [workload.name, f"{workload.samples}", f"{expected_status(workload.name)}"]
  }

  arguments
}

# A Python `repr` of a row, for the error messages that quote one.
pure quoted(text: Str) -> Str {
  "'" + text.replace("\\", with: "\\\\").replace("'", with: "\\'").replace("\t", with: "\\t") + "'"
}

pure min_count(left: Int, right: Int) -> Int {
  if left <= right { left } else { right }
}

type LinuxRow = {
  warmup_order: List[Str],
  sample_order: List[List[Str]],
  reference_samples_ms: List[Float],
  candidate_samples_ms: List[Float],
}

## Interprets the output of `linux-runner.xsh` for one round: three
## `sha256sum` lines that must name the committed fixtures, then one
## tab-separated row per measurement (workload, phase, sample index, side,
## wall nanoseconds). The rows must be exactly the warmup and sample sequence
## that `measure` would run.
export pure parse_linux_round(
  lines: List[Str],
  workloads: List[Workload],
  round_index: Int,
  fixtures: Map[Str],
) -> Result[Map[Round], Error] {
  var expected_fixtures = [
    pair(fixtures.get(f"fixtures/{item[0]}") ?? "", item[1])
    for item in [
      pair("modules-200.txt", "/proc/modules"),
      pair("meminfo.txt", "/proc/meminfo"),
      pair("uptime.txt", "/proc/uptime"),
    ]
  ]
  let head = [line.words() for line in lines[0..min_count(3, lines.len())]]
  guard head == expected_fixtures else { fail "container /proc fixtures do not match the committed inputs" }
  var rows: Map[LinuxRow] = {}
  var expected = []
  let no_sides = []
  for workload in workloads {
    # `[[] for ...]` in a record field fails to lower (compact.indexed-build).
    rows[workload.name] = LinuxRow(
      warmup_order: [],
      sample_order: [
        no_sides
        for _ in range(workload.samples)
      ],
      reference_samples_ms: [],
      candidate_samples_ms: [],
    )
    for side in warmup_order(round_index) { expected += [f"{workload.name}\twarmup\t0\t{side}"] }
    for index in range(workload.samples) {
      for side in sample_sides(round_index, index) { expected += [f"{workload.name}\tsample\t{index}\t{side}"] }
    }
  }

  var actual = []
  for line in lines[min_count(3, lines.len())..] {
    let parts = line.split("\t")
    guard parts.len() == 5 else { fail f"invalid Linux benchmark row: {quoted(line)}" }
    let name = parts[0]
    let phase = parts[1]
    let side = parts[3]
    let index = parts[2].trim().parse_int() ?? { |_| fail f"invalid Linux benchmark measurement: {quoted(line)}" }
    let ns = parts[4].trim().parse_int() ?? { |_| fail f"invalid Linux benchmark measurement: {quoted(line)}" }
    let elapsed = ns.float() / 1000000.0
    guard side in ["reference", "candidate"] and elapsed >= 0.0 else {
      fail f"invalid Linux benchmark side or duration: {quoted(line)}"
    }

    actual += [f"{name}\t{phase}\t{index}\t{side}"]
    guard name in rows else { fail f"unexpected Linux workload: {name}" }
    if phase == "warmup" {
      rows[name].warmup_order += [side]
    } else if phase == "sample" and index >= 0 and index < rows[name].sample_order.len() {
      rows[name].sample_order[index] += [side]
      if side == "reference" {
        rows[name].reference_samples_ms += [elapsed]
      } else {
        rows[name].candidate_samples_ms += [elapsed]
      }
    }
  }

  guard actual == expected else { fail "Linux benchmark emitted an incomplete or reordered sample sequence" }
  let result: Map[Round] = {
    key: Round(
      ...value,
      index: round_index,
      reference_median_ms: median(value.reference_samples_ms)?,
      candidate_median_ms: median(value.candidate_samples_ms)?,
    )
    for {key, value} in rows
  }
  Ok(result)
}

## The pinned test image: `XSH_TEST_IMAGE` when set and not empty, otherwise
## the first line of `dev/images.lock`.
export proc pinned_image(root: Path) [fs, env, error] -> Result[Str, Error] {
  if let Ok(chosen) = env.get("XSH_TEST_IMAGE") {
    return Ok(chosen) unless chosen.is_empty()
  }

  let lines = fp"{root}/dev/images.lock".read_lines()?
  guard ! lines.is_empty() else { fail "dev/images.lock is empty" }
  Ok(lines[0])
}

## Times the Linux children of one round inside one pinned container, outside
## Docker startup.
export proc measure_linux_round(
  reference: Str,
  candidate: Str,
  workloads: List[Workload],
  round_index: Int,
  fixtures: Map[Str],
  root: Path,
  image: Str,
) [process, error] -> Result[Map[Round], Error] {
  let arguments = linux_round_arguments(reference, candidate, workloads, round_index, root, image)
  let done = run.capture --bytes docker @arguments
  let code = port_parity.status_code(done.status)?
  if code != 0 {
    fail f"pinned Linux benchmark failed ({code}):\n{port_parity.last_chars(port_parity.bytes_text(done.stderr), 2000)}"
  }

  parse_linux_round(done.stdout.utf8()?.lines(), workloads, round_index, fixtures)
}

## A refused command line: the message `argparse` would print.
export error UsageError = Invalid(message: Str)

## The parsed options of `run.xsh`.
export type RunOptions = {
  reference: Str,
  candidate: Str,
  out: Str?,
  rounds: Int,
  workloads: List[Str],
  samples: Int?,
  observe: Bool,
  linux: Bool,
  help: Bool,
}

## The parsed options of `parity.xsh`.
export type ParityOptions = {reference: Str, candidate: Str, linux: Bool, out: Str?, help: Bool}

## The usage line of `run.xsh`, wrapped as `argparse` wraps it.
export pure run_usage() -> Str {
  let names = [workload.name for workload in WORKLOADS].join(",")
  [
    "usage: run.xsh [-h] --reference REFERENCE --candidate CANDIDATE [--out OUT]",
    "               [--rounds ROUNDS]",
    f"               [--workload {{{names}}}]",
    "               [--samples SAMPLES] [--observe] [--linux]",
  ].join("\n") + "\n"
}

## The `--help` text of `run.xsh`.
export pure run_help() -> Str {
  let names = [workload.name for workload in WORKLOADS].join(",")
  run_usage() + [
    "",
    "options:",
    "  -h, --help            show this help message and exit",
    "  --reference REFERENCE",
    "  --candidate CANDIDATE",
    "  --out OUT",
    "  --rounds ROUNDS",
    f"  --workload {{{names}}}",
    "  --samples SAMPLES",
    "  --observe",
    "  --linux               the binaries are Linux builds in the Dockerfile.test",
    "                        container; run the Linux-only workloads",
  ].join("\n") + "\n"
}

## The usage line of `parity.xsh`.
export pure parity_usage() -> Str {
  "usage: parity.xsh [-h] --reference REFERENCE --candidate CANDIDATE [--linux]\n                  [--out OUT]\n"
}

## The `--help` text of `parity.xsh`.
export pure parity_help() -> Str {
  parity_usage() + [
    "",
    "options:",
    "  -h, --help            show this help message and exit",
    "  --reference REFERENCE",
    "  --candidate CANDIDATE",
    "  --linux",
    "  --out OUT",
  ].join("\n") + "\n"
}

## The report of a refused command line for program `prog` with usage `usage`.
export pure usage_report(prog: Str, usage: Str, refused: UsageError) -> Str {
  match refused {
    UsageError.Invalid {message} => f"{usage}{prog}: error: {message}\n"
  }
}

# One option the parser accepts.
type OptionSpec = {name: Str, takes_value: Bool}

# One parsed option occurrence, or an unrecognized word when `name` is empty.
type Occurrence = {name: Str, value: Str}

# Whether `word` looks like a negative number to `argparse`.
pure negative_number(word: Str) -> Bool {
  guard word.starts_with("-") and word.byte_len() > 1 else { return false }
  var digits = 0
  var dots = 0
  for index in range(1, word.byte_len()) {
    let byte = word.byte_at(index) ?? 0
    if byte == 46 {
      dots += 1
    } else if byte >= 48 and byte <= 57 {
      digits += 1
    } else {
      return false
    }
  }

  digits > 0 and dots <= 1 and ! word.ends_with(".")
}

# The option `word` names, allowing the unique prefixes `argparse` allows.
pure resolve_option(word: Str, specs: List[OptionSpec]) -> Result[OptionSpec?, UsageError] {
  for spec in specs {
    return Ok(spec) when spec.name == word
  }

  guard word.starts_with("--") and word.byte_len() > 2 else { return Ok(null) }
  let matching = [spec for spec in specs if spec.name.starts_with(word)]
  guard matching.len() <= 1 else {
    let names = [spec.name for spec in matching].join(", ")
    fail .Invalid(f"ambiguous option: {word} could match {names}")
  }

  if matching.is_empty() { Ok(null) } else { Ok(matching[0]) }
}

# The option occurrences of a command line, in order, with the words no option
# claims; `-h` and `--help` stop the parse as `argparse` does.
pure scan(argv: List[Str], specs: List[OptionSpec]) -> Result[List[Occurrence], UsageError] {
  var found: List[Occurrence] = []
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if word == "--" {
      # Python 3.13's `argparse` reports the separator with the words after it.
      for rest in argv[index - 1..] { found += [Occurrence(name: "", value: rest)] }

      break
    }

    if word == "-h" or word == "--help" or (word.starts_with("--h") and "--help".starts_with(word)) {
      found += [Occurrence(name: "--help", value: "")]
      break
    }

    if ! word.starts_with("-") or word == "-" or negative_number(word) {
      found += [Occurrence(name: "", value: word)]
      continue
    }

    let split = if word.starts_with("--") { word.find("=") ?? -1 } else { -1 }
    let head = if split >= 0 { word[0..split] } else { word }
    let spec = resolve_option(head, specs)?
    guard let option = spec else {
      found += [Occurrence(name: "", value: word)]
      continue
    }

    if ! option.takes_value {
      guard head == word else {
        fail .Invalid(f"argument {option.name}: ignored explicit argument '{word[split + 1..]}'")
      }
      found += [Occurrence(name: option.name, value: "")]
      continue
    }

    if head != word {
      found += [Occurrence(name: option.name, value: word[split + 1..])]
      continue
    }

    let next = if index < argv.len() { argv[index] } else { "" }
    guard index < argv.len() and (! next.starts_with("-") or next == "-" or negative_number(next)) else {
      fail .Invalid(f"argument {option.name}: expected one argument")
    }

    found += [Occurrence(name: option.name, value: next)]
    index += 1
  }

  Ok(found)
}

# `value` as an `int` argument of `option`.
pure int_argument(option: Str, value: Str) -> Result[Int, UsageError] {
  value.trim().parse_int() ?? { |_| fail .Invalid(f"argument {option}: invalid int value: '{value}'") }
}

# The required options that a command line did not give.
pure missing_required(found: List[Occurrence]) -> List[Str] {
  [name for name in ["--reference", "--candidate"] if ! (found |> any .name == name)]
}

# The words no option claimed, as `argparse` reports them.
pure unrecognized(found: List[Occurrence]) -> Result[Unit, UsageError] {
  let extras = [item.value for item in found if item.name == ""]
  guard extras.is_empty() else { fail .Invalid(f"unrecognized arguments: {extras.join(" ")}") }
  Ok()
}

## Parses the command line of `run.xsh` as `run.py`'s `argparse` parser did,
## including its checks after parsing; `--self-test` is handled before this.
export pure parse_run_options(argv: List[Str]) -> Result[RunOptions, UsageError] {
  let specs = [
    OptionSpec("--reference", true),
    OptionSpec("--candidate", true),
    OptionSpec("--out", true),
    OptionSpec("--rounds", true),
    OptionSpec("--workload", true),
    OptionSpec("--samples", true),
    OptionSpec("--observe", false),
    OptionSpec("--linux", false),
  ]
  let found = scan(argv, specs)?
  var options = RunOptions(
    reference: "",
    candidate: "",
    out: null,
    rounds: 1,
    workloads: [],
    samples: null,
    observe: false,
    linux: false,
    help: false,
  )
  let names = [workload.name for workload in WORKLOADS]
  for item in found {
    match item.name {
      "--help" => return Ok({...options, help: true})
      "--reference" => options = {...options, reference: item.value}
      "--candidate" => options = {...options, candidate: item.value}
      "--out" => options = {...options, out: item.value}
      "--rounds" => options = {...options, rounds: int_argument(item.name, item.value)?}
      "--samples" => options = {...options, samples: int_argument(item.name, item.value)?}
      "--observe" => options = {...options, observe: true}
      "--linux" => options = {...options, linux: true}
      "--workload" => {
        guard item.value in names else {
          let choices = [f"'{name}'" for name in names].join(", ")
          fail .Invalid(f"argument --workload: invalid choice: '{item.value}' (choose from {choices})")
        }

        options = {...options, workloads: [@options.workloads, item.value]}
      }
      else => {}
    }
  }

  let missing = missing_required(found)
  guard missing.is_empty() else {
    fail .Invalid(f"the following arguments are required: {missing.join(", ")}")
  }
  unrecognized(found)
  if let samples = options.samples {
    guard samples >= 1 else { fail .Invalid("--samples must be positive") }
  }

  let selected = selected_workloads(options)
  guard options.linux or (selected |> any ! .linux_only) else {
    fail .Invalid("selected workloads require --linux")
  }
  guard options.rounds >= 1 else { fail .Invalid("--rounds must be at least 1") }
  guard options.reference.starts_with("/") and options.candidate.starts_with("/") else {
    fail .Invalid("--reference and --candidate must be absolute paths")
  }

  Ok(options)
}

## Parses the command line of `parity.xsh` as `parity.py` did.
export pure parse_parity_options(argv: List[Str]) -> Result[ParityOptions, UsageError] {
  let specs = [
    OptionSpec("--reference", true),
    OptionSpec("--candidate", true),
    OptionSpec("--linux", false),
    OptionSpec("--out", true),
  ]
  let found = scan(argv, specs)?
  var options = ParityOptions(reference: "", candidate: "", linux: false, out: null, help: false)
  for item in found {
    match item.name {
      "--help" => return Ok({...options, help: true})
      "--reference" => options = {...options, reference: item.value}
      "--candidate" => options = {...options, candidate: item.value}
      "--linux" => options = {...options, linux: true}
      "--out" => options = {...options, out: item.value}
      else => {}
    }
  }

  let missing = missing_required(found)
  guard missing.is_empty() else {
    fail .Invalid(f"the following arguments are required: {missing.join(", ")}")
  }
  unrecognized(found)
  guard options.reference.starts_with("/") and options.candidate.starts_with("/") else {
    fail .Invalid("binary paths must be absolute")
  }

  Ok(options)
}

## The workloads a run selects, in `WORKLOADS` order, with `--samples`
## replacing each one's samples per round.
export pure selected_workloads(options: RunOptions) -> List[Workload] {
  [{...workload, samples: options.samples ?? workload.samples} for workload in WORKLOADS if options.workloads.is_empty() or workload.name in options.workloads]
}

# The fixed-point text of `value` with three decimals, right-aligned to `width`.
pure fixed(value: Float, width: Int) -> Str {
  let text = value.format(precision: 3)
  var padding = ""
  for _ in range(width - text.byte_len()) { padding += " " }
  padding + text
}

# As `fixed`, with a sign on positive values too.
pure signed(value: Float, width: Int) -> Str {
  let text = value.format(precision: 3)
  let marked = if text.starts_with("-") { text } else { "+" + text }
  var padding = ""
  for _ in range(width - marked.byte_len()) { padding += " " }
  padding + marked
}

## The progress line of one measured round of one workload.
export pure round_line(round_index: Int, name: Str, reference: Float, candidate: Float, budget: Float) -> Str {
  let delta = candidate - reference
  let head = f"round={round_index + 1} {name:<20} ref={fixed(reference, 8)} cand={fixed(candidate, 8)} "
  head + f"delta={signed(delta, 8)} budget={fixed(budget, 7)} unqualified round"
}

## The exit status of a timed run: 1 for a regression or a parity failure
## (parity failures only under `--observe`), 2 when a result is inconclusive
## without `--observe`, and 0 otherwise.
export pure run_status(failed: List[Str], parity_failed: List[Str], inconclusive: List[Str], observe: Bool) -> Int {
  let failing = if observe { parity_failed } else { failed }
  if ! failing.is_empty() {
    1
  } else if ! inconclusive.is_empty() and ! observe {
    2
  } else {
    0
  }
}

# The workloads of one round, in that round's order.
pure round_order(selected: List[Workload], round_index: Int) -> List[Workload] {
  if round_index % 2 == 0 {
    selected
  } else {
    [selected[selected.len() - 1 - index] for index in range(selected.len())]
  }
}

# The timed run after its command line was accepted.
proc timed_run(options: RunOptions, here: Path) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let place = port_parity.layout(here)
  let root = place.root
  let fixtures = ensure_fixtures(here)?
  # Each workload is one frozen script; recording its digest with the result
  # makes "the same workload" checkable after the fact rather than assumed.
  var scripts: Map[Str] = {}
  for workload in WORKLOADS {
    let script = fp"{here}/{workload.name}.xsh"
    if is_regular(script) { scripts[workload.name] = port_parity.sha256_file(script)? }
  }

  var results: Map[Any] = {
    reference: options.reference,
    candidate: options.candidate,
    reference_sha256: port_parity.sha256_file(fp"{options.reference}")?,
    candidate_sha256: port_parity.sha256_file(fp"{options.candidate}")?,
    fixtures: fixtures,
    workload_scripts: scripts,
    rounds: options.rounds,
    units: UNITS,
    budget_formula: BUDGET_FORMULA,
  }
  var image = ""
  var container: port_parity.LinuxTarget? = null
  if options.linux {
    image = pinned_image(root)?
    let inspect = run.text docker image inspect --format "{{.Id}}" $image
    let image_id = inspect.trim()
    let described: Map[Any] = {
      image: image,
      image_id: image_id,
      platform: "linux/arm64",
      target: "aarch64-unknown-linux-musl",
      dockerfile_sha256: port_parity.sha256_file(fp"{root}/Dockerfile.test")?,
      target_policy_sha256: port_parity.sha256_file(fp"{root}/dev/targets.xsh")?,
      proc_modules_sha256: fixtures.get("fixtures/modules-200.txt") ?? "",
      proc_modules_rows: 200,
      proc_meminfo_sha256: fixtures.get("fixtures/meminfo.txt") ?? "",
      proc_uptime_sha256: fixtures.get("fixtures/uptime.txt") ?? "",
    }
    results["linux_container"] = described
    container = port_parity.LinuxTarget(image_id:, fixtures:)
  }

  let selected = selected_workloads(options)
  var parity: Map[port_parity.Parity] = {}
  var round_data: Map[List[Round]] = {}
  for workload in selected {
    continue when workload.linux_only and ! options.linux
    parity[workload.name] = port_parity.compare_workload(
      workload.name,
      options.reference,
      options.candidate,
      expected_status(workload.name),
      container,
      place,
    )?
    round_data[workload.name] = []
  }

  var skip_reasons: Map[Str] = {}
  var orders = []
  tempdir scratch {
    let errors = fp"{scratch}/stderr"
    for round_index in range(options.rounds) {
      let ordered = round_order(selected, round_index)
      let measured = [workload for workload in ordered if options.linux or ! workload.linux_only]
      let linux_round: Map[Round]? = if options.linux {
        measure_linux_round(options.reference, options.candidate, measured, round_index, fixtures, root, image)?
      } else {
        null
      }

      var order = []
      for workload in ordered {
        if workload.linux_only and ! options.linux {
          skip_reasons[workload.name] = LINUX_SKIP
          continue
        }

        order += [workload.name]
        let round = if let rows = linux_round {
          rows[workload.name]
        } else {
          measure(
            options.reference,
            options.candidate,
            workload.name,
            workload.samples,
            round_index,
            here,
            errors,
          )?
        }

        round_data[workload.name] += [round]
        let budget = budget_for(workload.kind, round.reference_median_ms)?
        print --flush round_line(
          round_index,
          workload.name,
          round.reference_median_ms,
          round.candidate_median_ms,
          budget,
        )
      }

      orders += [order]
    }
  }

  var reports: Map[WorkloadReport] = {}
  for workload in selected {
    continue unless workload.name in round_data
    let summary = summarize_rounds(workload.kind, round_data[workload.name])?
    let evidence = parity[workload.name]
    reports[workload.name] = WorkloadReport(
      kind: workload.kind,
      samples_per_round: workload.samples,
      round_data: round_data[workload.name],
      parity: evidence,
      reference_rounds: summary.reference_rounds,
      candidate_rounds: summary.candidate_rounds,
      reference_samples: summary.reference_samples,
      candidate_samples: summary.candidate_samples,
      reference_median_ms: summary.reference_median_ms,
      candidate_median_ms: summary.candidate_median_ms,
      reference_round_mad_ms: summary.reference_round_mad_ms,
      candidate_round_mad_ms: summary.candidate_round_mad_ms,
      delta_ms: summary.delta_ms,
      budget_ms: summary.budget_ms,
      spread_ms: summary.spread_ms,
      verdict: summary.verdict,
      performance_passed: summary.passed,
      passed: if evidence.passed {
        summary.passed
      } else {
        false
      },
    )
  }

  let failed = [key for {key, value} in reports if value.passed == false]
  let inconclusive = [key for {key, value} in reports if value.passed == null]
  let parity_failed = [key for {key, value} in reports if ! value.parity.passed]
  results["workload_order_by_round"] = orders
  results["workloads"] = reports
  results["failed"] = failed
  results["inconclusive"] = inconclusive
  results["parity_failed"] = parity_failed
  results["skipped"] = skip_reasons.keys()
  results["skip_reasons"] = skip_reasons
  let out = fp"{options.out ?? fp"{here}/results.json".display()}"
  out.write(json.encode(results, pretty: true)?)
  if ! parity_failed.is_empty() { print f"parity failures: {parity_failed.join(", ")}" }
  if failed.is_empty() { print "\nno failures" } else { print f"\nfailures: {failed.join(", ")}" }
  if ! inconclusive.is_empty() { print f"inconclusive: {inconclusive.join(", ")}" }
  Ok(run_status(failed, parity_failed, inconclusive, options.observe))
}

## The entry of `run.xsh`: `--self-test` anywhere runs the self-test;
## otherwise the timed comparison. Returns the exit status after reporting a
## refused command line or a failure on stderr.
export proc run_main(argv: List[Str], here: Path) [fs, process, env, time, error, io] -> Result[Int, Error] {
  return finish(self_test(here)) when "--self-test" in argv
  let options = parse_run_options(argv) ?? { |refused|
    io.write_stderr(usage_report("run.xsh", run_usage(), refused))
    return Ok(2)
  }
  if options.help {
    io.write_stdout(run_help())
    return Ok(0)
  }

  finish(timed_run(options, here))
}

# The exit status of a finished run, reporting its failure on stderr.
proc finish(outcome: Result[Int, Error]) [error, io] -> Result[Int, Error] {
  match outcome {
    Ok(status) => Ok(status)
    Err(failure) => {
      io.write_stderr(failure.message + "\n")
      Ok(1)
    }
  }
}

## The entry of `parity.xsh`: compares every workload (Linux-only ones only
## with `--linux`), prints one line per workload and optionally writes JSON.
export proc parity_main(argv: List[Str], here: Path) [fs, process, env, time, error, io] -> Result[Int, Error] {
  return finish(port_parity.self_test(here)) when "--self-test" in argv
  let options = parse_parity_options(argv) ?? { |refused|
    io.write_stderr(usage_report("parity.xsh", parity_usage(), refused))
    return Ok(2)
  }
  if options.help {
    io.write_stdout(parity_help())
    return Ok(0)
  }

  finish(parity_run(options, here))
}

# The standalone parity comparison after its command line was accepted.
proc parity_run(options: ParityOptions, here: Path) [fs, process, env, error, io] -> Result[Int, Error] {
  let place = port_parity.layout(here)
  let fixtures = ensure_fixtures(here)?
  var container: port_parity.LinuxTarget? = null
  if options.linux {
    let image = env.get("XSH_TEST_IMAGE") ?? "xsh-test"
    let inspect = port_parity.docker(["image", "inspect", "--format", "{{.Id}}", image])?
    container = port_parity.LinuxTarget(image_id: port_parity.bytes_text(inspect.stdout).trim(), fixtures:)
  }

  var results: Map[port_parity.Parity] = {}
  var failed = false
  let skipped = collect {
    for workload in WORKLOADS {
      if workload.linux_only and ! options.linux {
        yield workload.name
        continue
      }

      let result = port_parity.compare_workload(
        workload.name,
        options.reference,
        options.candidate,
        expected_status(workload.name),
        container,
        place,
      )?
      results[workload.name] = result
      let verdict = if result.passed { "identical" } else { "DIFFERS" }
      print --flush f"{workload.name:<22} {verdict}"
      failed = failed or ! result.passed
    }
  }

  if let out = options.out {
    let report: Map[Any] = {workloads: results, skipped: skipped}
    fp"{out}".write(json.encode(report, pretty: true)?)
  }

  Ok(if failed { 1 } else { 0 })
}

# Checks one self-test expectation.
pure expect(condition: Bool, label: Str) -> Result[Unit, Error] {
  guard condition else { fail f"self-test failed: {label}" }
  Ok()
}

# A round with one sample per side.
pure single_round(reference: Float, candidate: Float) -> Round {
  Round(
    index: 0,
    warmup_order: [],
    sample_order: [],
    reference_samples_ms: [reference],
    candidate_samples_ms: [candidate],
    reference_median_ms: reference,
    candidate_median_ms: candidate,
  )
}

## One budget case of the self-test.
export type BudgetCase = {kind: Str, reference_ms: Float, delta_ms: Float, budget_ms: Float, passed: Bool}

## The budget arithmetic the self-test pins. The floors are the interesting
## part: a reference under 20 ms takes the absolute floor, and a reference
## above it takes the proportional allowance.
export const BUDGET_CASES: List[BudgetCase] = [
  BudgetCase(kind: "end_to_end", reference_ms: 94.0, delta_ms: 0.0, budget_ms: 9.4, passed: true),
  BudgetCase(kind: "end_to_end", reference_ms: 115.0, delta_ms: 0.0, budget_ms: 11.5, passed: true),
  BudgetCase(kind: "cold", reference_ms: 10.0, delta_ms: 1.0, budget_ms: 1.0, passed: true),
  BudgetCase(kind: "cold", reference_ms: 10.0, delta_ms: 1.001, budget_ms: 1.0, passed: false),
  BudgetCase(kind: "end_to_end", reference_ms: 15.0, delta_ms: 2.0, budget_ms: 2.0, passed: true),
  BudgetCase(kind: "end_to_end", reference_ms: 15.0, delta_ms: 2.001, budget_ms: 2.0, passed: false),
  BudgetCase(kind: "end_to_end", reference_ms: 25.0, delta_ms: 2.5, budget_ms: 2.5, passed: true),
  BudgetCase(kind: "end_to_end", reference_ms: 25.0, delta_ms: 2.501, budget_ms: 2.5, passed: false),
]

## One paired-round spread case of the self-test: the round medians of each
## side and the verdict they must give.
export type SpreadCase = {references: List[Float], candidates: List[Float], verdict: Str}

## The spread verdicts the self-test pins.
export const SPREAD_CASES: List[SpreadCase] = [
  SpreadCase(
    references: [
      10.0,
      8.0,
      12.0,
      6.0,
      14.0,
    ],
    candidates: [
      13.0,
      11.0,
      15.0,
      9.0,
      17.0,
    ],
    verdict: "inconclusive",
  ),
  SpreadCase(
    references: [
      9.0,
      9.0,
      10.0,
      11.0,
      11.0,
    ],
    candidates: [
      11.5,
      11.5,
      12.5,
      13.5,
      13.5,
    ],
    verdict: "inconclusive",
  ),
  SpreadCase(
    references: [
      10.0,
      10.0,
      10.0,
      10.0,
      10.0,
    ],
    candidates: [
      13.0,
      13.0,
      13.0,
      13.0,
      13.0,
    ],
    verdict: "regression",
  ),
  SpreadCase(references: [10.0, 10.0, 10.0, 10.0], candidates: [13.0, 13.0, 13.0, 13.0], verdict: "inconclusive"),
  SpreadCase(references: [10.0, 10.0, 10.0, 10.0, 10.0], candidates: [11.0, 11.0, 11.0, 11.0, 11.0], verdict: "pass"),
  SpreadCase(
    references: [
      10.0,
      8.0,
      12.0,
      6.0,
      14.0,
    ],
    candidates: [
      11.0,
      9.0,
      13.0,
      7.0,
      15.0,
    ],
    verdict: "inconclusive",
  ),
  SpreadCase(references: [10.0, 10.0, 10.0, 10.0, 20.0], candidates: [10.0, 10.0, 10.0, 20.0, 20.0], verdict: "pass"),
]

## The summary of a spread case's rounds.
export pure spread_summary(case: SpreadCase) -> Result[Summary, Error] {
  summarize_rounds(
    "end_to_end",
    [
      single_round(case.references[index], case.candidates[index])
      for index in range(case.references.len())
    ],
  )
}

## Checks the budget and spread arithmetic on known synthetic sets.
export pure check_arithmetic() -> Result[Unit, Error] {
  for case in BUDGET_CASES {
    let budget = budget_for(case.kind, case.reference_ms)?
    expect(absolute(budget - case.budget_ms) < 0.000000001, f"budget of {case.kind} {case.reference_ms}")
    expect((case.delta_ms <= budget) == case.passed, f"decision of {case.kind} {case.reference_ms} {case.delta_ms}")
  }

  let summary = summarize_rounds(
    "end_to_end",
    [single_round(10.0, 12.0), single_round(12.0, 12.0), single_round(14.0, 14.0)],
  )?
  expect(summary.reference_median_ms == 12.0, "reference median")
  expect(summary.candidate_median_ms == 12.0, "candidate median")
  expect(summary.reference_round_mad_ms == 2.0, "reference MAD")
  expect(summary.candidate_round_mad_ms == 0.0, "candidate MAD")
  expect(summary.reference_samples == [10.0, 12.0, 14.0], "reference samples")
  expect(summary.verdict == "inconclusive", "three-round verdict")
  var last = summary
  for case in SPREAD_CASES {
    let result = spread_summary(case)?
    expect(result.verdict == case.verdict, f"spread verdict {case.verdict}: {result.verdict}")
    let passed: Bool? = if case.verdict == "inconclusive" { null } else { case.verdict == "pass" }
    expect(result.passed == passed, f"spread passed {case.verdict}")
    last = result
  }

  expect(last.delta_ms == 0.0, "median delta of the last spread case")
}

## Checks that timing rejects an unexpected exit status and that the Unicode
## fixture is restored byte for byte, in a scratch directory.
export proc check_status_and_fixture(here: Path) [fs, process, time, error] -> Result[Unit, Error] {
  tempdir directory {
    let binary = fp"{directory}/exit-seven"
    binary.write("#!/bin/sh\nexit 7\n", mode: 0o755)
    let errors = fp"{directory}/stderr"
    let script = fp"{here}/cold_trivial.xsh"
    expect(run_once(binary.display(), script, 7, here, errors)? >= 0.0, "expected nonzero status")
    expect(run_once(binary.display(), script, 0, here, errors) is Err(_), "unexpected exit status must fail timing")
    let fixture = fp"{directory}/unicode.txt"
    let digest = ensure_unicode_fixture(fixture)?
    let data = fixture.read_bytes()?
    let replacement = if data.byte_at(0) == 88 { b"Y" } else { b"X" }
    fixture.write(bytes.concat([replacement, data.slice(1)]))
    expect(port_parity.sha256_file(fixture)? != digest, "damaged fixture differs")
    expect(ensure_unicode_fixture(fixture)? == digest, "restored digest")
    expect(port_parity.sha256_file(fixture)? == digest, "restored fixture")
  }?
  Ok()
}

## The self-test of `run.xsh`: the budget and spread arithmetic, the status
## check of timing and the restoration of the Unicode fixture.
export proc self_test(here: Path) [fs, process, time, error, io] -> Result[Int, Error] {
  check_arithmetic()
  check_status_and_fixture(here)
  print f"self-test: {BUDGET_CASES.len()} budget cases and {SPREAD_CASES.len()} spread cases match"
  Ok(0)
}

## The absolute directory of the running entry script, as `os.path.abspath`
## gives it.
export proc script_directory() [fs, process, error] -> Result[Path, Error] {
  let script = process.script_path()?
  let full = if script.starts_with(p"/") { script } else { fp"{fs.cwd()?}/{script}" }
  Ok(full.normalize().parent())
}
