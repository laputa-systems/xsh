##! The paired reference and candidate benchmark of the embedded
##! standard-library port.
##!
##! Each workload runs alternately on the reference and the candidate binary so
##! that CPU frequency, cache and scheduler drift affect both sides equally.
##! Results keep independent rounds and report the median of their sample
##! medians. This is the XSH port of `bench/stdlib-port/run.py`; its self-test
##! is `dev/tests/test-stdlib-port.xsh`.
##!
##! A sample is the wall time of one child from `time.measure`, which starts
##! at the spawn, where the Python program started its clock before
##! `subprocess.run`. A run's JSON has the same fields; its Unicode text is
##! written as UTF-8, not escaped.

use cli_options as options
use stdlib_parity as parity
use stdlib_port as port

const PROGRAM = "stdlib-port-run.xsh"

const COLUMN_USAGE = "usage: stdlib-port-run.xsh [-h] --reference REFERENCE --candidate CANDIDATE\n                           [--out OUT] [--rounds ROUNDS]\n                           [--workload {"

const SKIPPED = "Linux-only workload; rerun in the pinned container with --linux"

## Child wait accounting for one wall-time sample. On Linux the raw RSS
## includes the launcher high-water mark, so it does not rank child memory.
export type Resources = {cpu_ns: Int, status_max_rss_bytes: Int}

## One measured child and its wait accounting.
export type Sample = {wall_ms: Float, resources: Resources}

## One independent round of one workload: the order of the two sides in the
## warmup and each sample, the raw samples and their medians, in milliseconds.
export type Round = {
  index: Int,
  warmup_order: List[Str],
  sample_order: List[List[Str]],
  reference_samples_ms: List[Float],
  candidate_samples_ms: List[Float],
  reference_resources: List[Resources],
  candidate_resources: List[Resources],
  reference_median_ms: Float,
  candidate_median_ms: Float,
}

## What the rounds of one workload say: round medians and their spread, the
## paired delta against the budget and the verdict. `passed` is null while the
## verdict is inconclusive.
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

## The middle value of a non-empty sample, or the mean of the two middle values:
## Python's `statistics.median`.
export pure median(values: List[Float]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "median of an empty sample" }
  var ordered = []
  for value in values {
    var at = ordered.len()
    while at > 0 and ordered[at - 1] > value {
      at -= 1
    }

    ordered = [@ordered[..at], value, @ordered[at..]]
  }

  let middle = ordered.len() / 2
  if ordered.len() % 2 == 1 { Ok(ordered[middle]) } else { Ok((ordered[middle - 1] + ordered[middle]) / 2.0) }
}

## The most a candidate may be slower than its reference: a twentieth of the
## reference or a millisecond for a cold start, a tenth or two milliseconds for
## a program that does work.
export pure budget_for(kind: port.Kind, reference_ms: Float) -> Float {
  let share = if kind == .Cold { 0.05 * reference_ms } else { 0.10 * reference_ms }
  let floor = if kind == .Cold { 1.0 } else { 2.0 }
  if share > floor { share } else { floor }
}

# The median of the distances of `values` from `center`.
pure spread_around(values: List[Float], center: Float) -> Result[Float, Error] {
  median([(value - center).abs() for value in values])
}

## Qualifies the fixed gate with the spread between the paired rounds. Fewer
## than five rounds are inconclusive; five or more pass when even the delta
## plus the spread fits the budget and regress when even the delta minus the
## spread does not.
export pure summarize_rounds(kind: port.Kind, rounds: List[Round]) -> Result[Summary, Error] {
  let reference_rounds = [round.reference_median_ms for round in rounds]
  let candidate_rounds = [round.candidate_median_ms for round in rounds]
  let reference = median(reference_rounds)?
  let candidate = median(candidate_rounds)?
  let budget = budget_for(kind, reference)
  var reference_mad = null
  var candidate_mad = null
  if rounds.len() > 1 {
    reference_mad = spread_around(reference_rounds, reference)?
    candidate_mad = spread_around(candidate_rounds, candidate)?
  }

  let deltas = [candidate_rounds[index] - reference_rounds[index] for index in range(rounds.len())]
  let delta = median(deltas)?
  var spread = null
  if let first = reference_mad {
    spread = first + (candidate_mad ?? 0.0)
  }

  var verdict = "inconclusive"
  if rounds.len() >= 5 {
    let width = spread ?? 0.0
    if delta - width > budget {
      verdict = "regression"
    } else if delta + width <= budget {
      verdict = "pass"
    }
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

## Runs `binary script` once in `here` with its output discarded and returns
## its wall time in milliseconds. A status other than `expected` fails with the
## start of its stderr; `scratch` holds the stderr file.
export proc run_once(
  binary: Str,
  script: Path,
  expected: Int,
  here: Path,
  scratch: Path,
) [fs, process, time, error] -> Result[Sample, Error] {
  let err = fp"{scratch}/stderr"
  let command = process.command_argv(
    binary,
    [binary, script],
    cwd: here,
    stdout: p"/dev/null",
    stderr: err,
    accept: [
      code
      for code in range(256)
    ],
  )
  let measured = time.measure(command)?
  let status = measured.status.shell_code()?
  if status != expected {
    let text = err.read_bytes()?.utf8() ?? "(not text)"
    let head = if text.byte_len() > 400 { text.byte_slice(0, length: 400) } else { text }
    fail f"{binary} {script} exited {status}, expected {expected}: {head}"
  }

  let usage = measured.status.usage()?
  Ok(Sample(
    measured.wall_ns.float() / 1000000.0,
    Resources(cpu_ns: usage.user_ns + usage.system_ns, status_max_rss_bytes: usage.max_rss_bytes),
  ))
}

# The two sides in the order a warmup or sample runs them: the first side
# alternates across samples and rounds.
pure side_order(flipped: Bool) -> List[Str] {
  if flipped { ["candidate", "reference"] } else { ["reference", "candidate"] }
}

## Measures one workload with the two sides interleaved. The order and the raw
## samples are kept so the median can be checked without running it again.
export proc measure(
  reference: Str,
  candidate: Str,
  name: Str,
  samples: Int,
  round_index: Int,
  here: Path,
  scratch: Path,
) [fs, process, time, error] -> Result[Round, Error] {
  let script = fp"{here}/{name}.xsh"
  let expected = port.expected_status(name)
  let warmup_order = side_order(round_index % 2 == 1)
  for side in warmup_order {
    let _ = run_once(if side == "reference" { reference } else { candidate }, script, expected, here, scratch)?
  }

  var reference_samples: List[Sample] = []
  var candidate_samples: List[Sample] = []
  var sample_order = []
  for index in range(samples) {
    let order = side_order((round_index + index) % 2 != 0)
    sample_order += [order]
    for side in order {
      if side == "reference" {
        reference_samples += [run_once(reference, script, expected, here, scratch)?]
      } else {
        candidate_samples += [run_once(candidate, script, expected, here, scratch)?]
      }
    }
  }

  measured_round(round_index, warmup_order, sample_order, reference_samples, candidate_samples)
}

pure measured_round(
  round_index: Int, warmup_order: List[Str], sample_order: List[List[Str]],
  reference_samples: List[Sample], candidate_samples: List[Sample],
) -> Result[Round, Error] {
  let reference_ms = [sample.wall_ms for sample in reference_samples]
  let candidate_ms = [sample.wall_ms for sample in candidate_samples]
  Ok(
    Round(
      index: round_index,
      warmup_order:,
      sample_order:,
      reference_samples_ms: reference_ms,
      candidate_samples_ms: candidate_ms,
      reference_resources: [sample.resources for sample in reference_samples],
      candidate_resources: [sample.resources for sample in candidate_samples],
      reference_median_ms: median(reference_ms)?,
      candidate_median_ms: median(candidate_ms)?,
    ),
  )
}

# The image of the pinned test container: `XSH_TEST_IMAGE` or the first line of
# `dev/images.lock`.
proc test_image(root: Path) [fs, env, error] -> Result[Str, Error] {
  let configured = env.get_or("XSH_TEST_IMAGE", "")?
  return Ok(configured) when configured != ""
  Ok(fp"{root}/dev/images.lock".read_lines()?[0])
}

# The rows of a Linux round, one per workload, with the sample order that the
# container is expected to run.
type Expected = {rows: Map[Round], sequence: List[Str]}

# The empty rows of `workloads` and the sequence of warmups and samples that the
# container must report for `round_index`.
pure expected_rows(workloads: List[port.Workload], round_index: Int) -> Expected {
  var rows: Map[Round] = {}
  let sequence: List[Str] = collect {
    for item in workloads {
      let empty = []
      rows[item.name] = Round(
        index: round_index,
        warmup_order: empty,
        sample_order: [
          empty
          for sample in range(item.samples)
        ],
        reference_samples_ms: [],
        candidate_samples_ms: [],
        reference_resources: [],
        candidate_resources: [],
        reference_median_ms: 0.0,
        candidate_median_ms: 0.0,
      )
      for side in side_order(round_index % 2 == 1) {
        yield f"{item.name}\twarmup\t0\t{side}"
      }

      for index in range(item.samples) {
        for side in side_order((round_index + index) % 2 != 0) {
          yield f"{item.name}\tsample\t{index}\t{side}"
        }
      }
    }
  }

  Expected(rows:, sequence:)
}

## Times the Linux children of `workloads` inside one pinned container, outside
## Docker's startup, and returns each workload's round. `reference` and
## `candidate` are Linux builds; the checkout `root` is mounted read-only.
export proc measure_linux_round(
  reference: Str,
  candidate: Str,
  workloads: List[port.Workload],
  round_index: Int,
  fixtures: Map[Str],
  root: Path,
) [fs, process, env, error] -> Result[Map[Round], Error] {
  let image = test_image(root)?
  let shell = r"""
mount --bind /work/bench/stdlib-port/fixtures/modules-200.txt /proc/modules &&
mount --bind /work/bench/stdlib-port/fixtures/meminfo.txt /proc/meminfo &&
mount --bind /work/bench/stdlib-port/fixtures/uptime.txt /proc/uptime &&
test "$(wc -l </proc/modules)" -eq 200 &&
sha256sum /proc/modules /proc/meminfo /proc/uptime &&
exec "$@"
"""
  var argv = [
    "docker",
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
    shell,
    "sh",
    "/bench/candidate/xsh",
    "/work/bench/stdlib-port/linux-runner.xsh",
    "--",
    "/bench/reference/xsh",
    "/bench/candidate/xsh",
    f"{round_index}",
  ]
  for item in workloads {
    argv += [item.name, f"{item.samples}", f"{port.expected_status(item.name)}"]
  }

  let finished = run.capture --text @argv
  if finished.status.shell_code()? != 0 {
    let text = finished.stderr
    let tail = if text.byte_len() > 2000 { text.byte_slice(text.byte_len() - 2000) } else { text }
    fail f"pinned Linux benchmark failed ({finished.status.shell_code()?}):\n{tail}"
  }

  let lines = finished.stdout.split("\n")
  let bound = [
    [fixtures["fixtures/modules-200.txt"], "/proc/modules"],
    [fixtures["fixtures/meminfo.txt"], "/proc/meminfo"],
    [fixtures["fixtures/uptime.txt"], "/proc/uptime"],
  ]
  let reported = [[word for word in line.split(" ") if word != ""] for line in lines[..3]]
  fail "container /proc fixtures do not match the committed inputs" unless reported == bound
  let expected = expected_rows(workloads, round_index)
  var rows = expected.rows
  var warmups: Map[List[Str]] = {}
  var orders: Map[Map[List[Str]]] = {}
  var references: Map[List[Sample]] = {}
  var candidates: Map[List[Sample]] = {}
  for item in workloads {
    warmups[item.name] = []
    var empty_orders: Map[List[Str]] = {[f"{index}"]: [] for index in range(item.samples)}
    orders[item.name] = empty_orders
    references[item.name] = []
    candidates[item.name] = []
  }

  let actual: List[Str] = collect {
    for line in lines[3..] {
      continue when line == ""
      let parts = line.split("\t")
      fail f"invalid Linux benchmark row: {line}" unless parts.len() == 7
      let name = parts[0]
      let phase = parts[1]
      let side = parts[3]
      let index = parts[2].parse_int() ?? { |_| fail f"invalid Linux benchmark measurement: {line}" }
      let elapsed = (parts[4].parse_int() ?? { |_| fail f"invalid Linux benchmark measurement: {line}" }).float() / 1000000.0
      let cpu = parts[5].parse_int() ?? { |_| fail f"invalid Linux benchmark CPU time: {line}" }
      let peak = parts[6].parse_int() ?? { |_| fail f"invalid Linux benchmark peak RSS: {line}" }
      if side not in ["reference", "candidate"] or elapsed < 0.0 or cpu < 0 or peak < 0 {
        fail f"invalid Linux benchmark side or accounting: {line}"
      }

      yield line.split("\t")[..4].join("\t")
      fail f"unexpected Linux workload: {name}" unless name in rows
      if phase == "warmup" {
        warmups[name] = [@warmups[name], side]
      } else if phase == "sample" and index >= 0 and index < rows[name].sample_order.len() {
        var held = orders[name]
        held[f"{index}"] = [@held[f"{index}"], side]
        orders[name] = held
        let sample = Sample(elapsed, Resources(cpu_ns: cpu, status_max_rss_bytes: peak))
        if side == "reference" {
          references[name] = [@references[name], sample]
        } else {
          candidates[name] = [@candidates[name], sample]
        }
      }
    }
  }

  fail "Linux benchmark emitted an incomplete or reordered sample sequence" unless actual == expected.sequence
  var finished_rows: Map[Round] = {}
  for item in workloads {
    let name = item.name
    let order = [orders[name][f"{index}"] for index in range(item.samples)]
    finished_rows[name] = measured_round(round_index, warmups[name], order, references[name], candidates[name])?
  }

  Ok(finished_rows)
}

# The `--workload` choices, in table order.
pure workload_choices() -> List[Str] {
  port.workload_names()
}

## The usage text: the `--workload` choices are the workload table's.
export pure usage_text() -> Str {
  COLUMN_USAGE + workload_choices().join(",") + "}]\n                           [--samples SAMPLES] [--observe] [--linux]\n"
}

# The help text: the usage, then each option.
pure help_text() -> Str {
  usage_text() + "\noptions:\n  -h, --help            show this help message and exit\n  --reference REFERENCE\n  --candidate CANDIDATE\n  --out OUT\n  --rounds ROUNDS\n  --workload {" + workload_choices().join(
    ",",
  ) + "}\n  --samples SAMPLES\n  --observe\n  --linux               the binaries are Linux builds in the Dockerfile.test\n                        container; run the Linux-only workloads\n"
}

pure option_list() -> List[options.Option] {
  [
    options.single("--reference", required: true),
    options.single("--candidate", required: true),
    options.single("--out"),
    options.integer("--rounds"),
    options.choice("--workload", workload_choices(), kind: .Repeated),
    options.integer("--samples"),
    options.switch("--observe"),
    options.switch("--linux"),
  ]
}

## What the command line asks for.
export type Request = {
  reference: Str,
  candidate: Str,
  out: Str?,
  rounds: Int,
  workloads: List[Str],
  samples: Int?,
  observe: Bool,
  linux: Bool,
}

## Reads the command line as the Python program's `argparse` parser did,
## including its checks of the values.
export pure parse_request(argv: List[Str]) -> Result[Request, Error] {
  let values = port.read_options(PROGRAM, usage_text(), help_text(), option_list(), argv)?
  let samples: Int? = if let text = options.last(values, "--samples") { options.integer_value(text) } else { null }
  let rounds = if let text = options.last(values, "--rounds") { options.integer_value(text) ?? 1 } else { 1 }
  let request = Request(
    reference: options.last(values, "--reference") ?? "",
    candidate: options.last(values, "--candidate") ?? "",
    out: options.last(values, "--out"),
    rounds:,
    workloads: values.get("--workload") ?? [],
    samples:,
    observe: "--observe" in values,
    linux: "--linux" in values,
  )
  if (samples ?? 1) < 1 {
    return Err(port.refusal(PROGRAM, usage_text(), "--samples must be positive"))
  }

  let selected = [item for item in port.workloads() if request.workloads.is_empty() or item.name in request.workloads]
  if ! request.linux and [item for item in selected if ! item.linux_only].is_empty() {
    return Err(port.refusal(PROGRAM, usage_text(), "selected workloads require --linux"))
  }

  if rounds < 1 {
    return Err(port.refusal(PROGRAM, usage_text(), "--rounds must be at least 1"))
  }

  if ! request.reference.starts_with("/") or ! request.candidate.starts_with("/") {
    return Err(port.refusal(PROGRAM, usage_text(), "--reference and --candidate must be absolute paths"))
  }

  Ok(request)
}

# One workload's evidence while the rounds run.
type Entry = {workload: port.Workload, parity: Map[Any], rounds: List[Round]}

# `value` with `places` decimals, with a leading plus sign when `signed` and
# the value is not negative.
pure decimals(value: Float, places: Int, signed = false) -> Str {
  let text = value.format(places)
  if signed and value >= 0.0 { "+" + text } else { text }
}

pure json_resource(item: Resources) -> Map[Any] {
  {cpu_ns: item.cpu_ns, status_max_rss_bytes: item.status_max_rss_bytes}
}

# One round as the result records it.
pure round_json(round: Round) -> Map[Any] {
  {
    index: round.index,
    warmup_order: round.warmup_order,
    sample_order: round.sample_order,
    reference_samples_ms: round.reference_samples_ms,
    candidate_samples_ms: round.candidate_samples_ms,
    reference_resources: [json_resource(item) for item in round.reference_resources],
    candidate_resources: [json_resource(item) for item in round.candidate_resources],
    reference_median_ms: round.reference_median_ms,
    candidate_median_ms: round.candidate_median_ms,
  }
}

# The record of one finished workload: its rounds, parity and summary.
pure entry_json(entry: Entry, summary: Summary, passed: Bool?) -> Map[Any] {
  {
    kind: port.label(entry.workload.kind),
    samples_per_round: entry.workload.samples,
    round_data: [round_json(round) for round in entry.rounds],
    parity: entry.parity,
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
    passed: passed,
    performance_passed: summary.passed,
  }
}

# The workloads of `names` newest first.
pure reversed(items: List[port.Workload]) -> List[port.Workload] {
  [items[items.len() - 1 - index] for index in range(items.len())]
}

# Compares, times and reports; returns the command's status.
proc benchmark(root: Path, argv: List[Str]) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let request = parse_request(argv)?
  let where = parity.tree_of(root)
  let fixtures = port.ensure_fixtures(fp"{where.here}/fixtures")?
  let selected = [
    port.Workload(item.name, item.kind, request.samples ?? item.samples, item.linux_only)
    for item in port.workloads()
    if request.workloads.is_empty() or item.name in request.workloads
  ]
  # Each workload is one frozen script; recording its digest with the result
  # makes "the same workload" checkable after the fact rather than assumed.
  var scripts: Map[Str] = {}
  for item in port.workloads() {
    let script = fp"{where.here}/{item.name}.xsh"
    scripts[item.name] = port.sha256_file(script)? when script.exists()
  }

  var results: Map[Any] = {
    reference: request.reference,
    candidate: request.candidate,
    reference_sha256: port.sha256_file(fp"{request.reference}")?,
    candidate_sha256: port.sha256_file(fp"{request.candidate}")?,
    fixtures: fixtures,
    workload_scripts: scripts,
    rounds: request.rounds,
    units: "milliseconds, median of independent round medians of wall-clock samples",
    budget_formula: "cold: C - B <= max(0.05 * B, 1.0 ms); end_to_end: C - B <= max(0.10 * B, 2.0 ms)",
  }
  var linux: parity.Linux? = null
  if request.linux {
    let image = test_image(root)?
    let identity = parity.image_id(image)?
    linux = parity.Linux(image_id: identity, fixtures:)
    results["linux_container"] = {
      image: image,
      image_id: identity,
      platform: "linux/arm64",
      target: "aarch64-unknown-linux-musl",
      dockerfile_sha256: port.sha256_file(fp"{root}/Dockerfile.test")?,
      target_policy_sha256: port.sha256_file(fp"{root}/dev/targets.xsh")?,
      proc_modules_sha256: fixtures["fixtures/modules-200.txt"],
      proc_modules_rows: 200,
      proc_meminfo_sha256: fixtures["fixtures/meminfo.txt"],
      proc_uptime_sha256: fixtures["fixtures/uptime.txt"],
    }
  }

  var entries: Map[Entry] = {}
  for item in selected {
    continue when item.linux_only and ! request.linux
    let evidence = parity.compare_workload(
      item.name,
      request.reference,
      request.candidate,
      port.expected_status(item.name),
      linux,
      where,
    )?
    entries[item.name] = Entry(workload: item, parity: evidence, rounds: [])
  }

  var skip_reasons: Map[Str] = {}
  var order_by_round = []
  tempdir scratch {
    for round_index in range(request.rounds) {
      let ordered = if round_index % 2 == 0 { selected } else { reversed(selected) }
      let chosen = [item for item in ordered if request.linux or ! item.linux_only]
      let linux_round: Map[Round]? = if request.linux {
        measure_linux_round(request.reference, request.candidate, chosen, round_index, fixtures, root)?
      } else {
        null
      }

      var names = []
      for item in ordered {
        if item.linux_only and ! request.linux {
          skip_reasons[item.name] = SKIPPED
          continue
        }

        names += [item.name]
        let round = if let held = linux_round {
          held[item.name]
        } else {
          measure(request.reference, request.candidate, item.name, item.samples, round_index, where.here, scratch)?
        }

        var entry = entries[item.name]
        entry.rounds += [round]
        entries[item.name] = entry
        let {reference_median_ms: ref, candidate_median_ms: cand, ..} = round
        let budget = budget_for(item.kind, ref)
        io.write_stdout(
          f"round={round_index + 1} {item.name:<20} ref={decimals(ref, 3):>8} cand={decimals(cand, 3):>8} delta={decimals(cand - ref, 3, true):>8} budget={decimals(budget, 3):>7} unqualified round\n",
        )
      }

      order_by_round += [names]
    }
  }

  var records: Map[Any] = {}
  var failed = []
  var inconclusive = []
  var parity_failed = []
  for name in entries.keys() |> sort {
    let entry = entries[name]
    let summary = summarize_rounds(entry.workload.kind, entry.rounds)?
    let parity_passed = (entry.parity.get("passed") ?? false).require(Bool) ?? false
    let passed: Bool? = if parity_passed { summary.passed } else { false }
    records[name] = entry_json(entry, summary, passed)
    if let known = passed {
      failed += [name] unless known
    } else {
      inconclusive += [name]
    }

    parity_failed += [name] unless parity_passed
  }

  results["workload_order_by_round"] = order_by_round
  results["workloads"] = records
  results["failed"] = failed
  results["inconclusive"] = inconclusive
  results["parity_failed"] = parity_failed
  results["skipped"] = skip_reasons.keys() |> sort
  results["skip_reasons"] = skip_reasons
  let out = if let given = request.out { fp"{given}" } else { fp"{where.here}/results.json" }
  out.write(json.encode(results, pretty: true)?)
  io.write_stdout("parity failures: " + parity_failed.join(", ") + "\n") unless parity_failed.is_empty()
  io.write_stdout(if failed.is_empty() { "\nno failures\n" } else { "\nfailures: " + failed.join(", ") + "\n" })
  io.write_stdout("inconclusive: " + inconclusive.join(", ") + "\n") unless inconclusive.is_empty()
  return Ok(if parity_failed.is_empty() { 0 } else { 1 }) when request.observe

  return Ok(1) unless failed.is_empty()
  Ok(if inconclusive.is_empty() { 0 } else { 2 })
}

## The command: reads `argv`, compares and times the workloads of the checkout
## at `root` and returns the exit status: 0 when nothing failed, 1 for a
## failure (parity failures only with `--observe`), 2 for a refused command
## line or, without `--observe`, an inconclusive result.
export proc run_main(root: Path, argv: List[Str]) [fs, process, env, time, error, io] -> Result[Int, Error] {
  port.finish(PROGRAM, benchmark(root, argv))
}
