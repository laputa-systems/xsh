##! Ranks the recorded timings of a native test run or of Cargo test
##! binaries: the slowest files and cases, each worker's busy and idle time
##! and the last cases to start, or the slowest Cargo tests.
##!
##!     xsh dev/performance/cli/rank.xsh -- [--limit N] [--json FILE] [--label TEXT] EVENTS...
##!
##! An input that starts with
##! `{` is a native `--events-jsonl` stream; any other input is the text
##! output of a Cargo test binary run with `-Z unstable-options
##! --report-time`. `--json` writes the summaries as Python's
##! `json.dumps(record, indent=2, sort_keys=True)` wrote them.

use performance.results

## One case of a native run: its ID, whether that ID is text, its duration,
## start offset and worker.
export type NativeCase = {name: Str, text: Bool, duration: Int, start: Int, worker: Int}

## Timing inputs shared by XSH reports, from a completed event stream.
export type NativeSchedule = {workers: Int, wall_ns: Int, cases: List[NativeCase]}

## A worker's busy and idle time over the run's wall time.
export type WorkerTime = {worker: Int, busy_ns: Int, idle_ns: Int}

## A test file's cases, their summed duration and the wall span from the
## first start to the last end.
export type FileTime = {file: Str, cases: Int, case_sum_ns: Int, span_ns: Int}

## A case and its duration.
export type CaseTime = {case: Str, duration_ns: Int}

## A case's start and end offsets and its worker.
export type TailCase = {case: Str, start_ns: Int, end_ns: Int, worker: Int}

## The case that ended last.
export type LastCase = {case: Str, worker: Int, start_ns: Int, duration_ns: Int}

## The summary of a native run; Python's `native_summary`.
export type NativeSummary = {
  wall_ns: Int,
  case_count: Int,
  case_sum_ns: Int,
  last_case_end_ns: Int,
  workers: List[WorkerTime],
  files: List[FileTime],
  cases: List[CaseTime],
  tail: List[TailCase],
  last_to_finish: LastCase?,
}

## The summary of a Cargo test binary's output; Python's `cargo_summary`.
export type CargoSummary = {case_count: Int, case_sum_ns: Int, cases: List[CaseTime]}

## A Cargo summary in the JSON record, with the name of its test binary.
export type CargoEntry = {binary: Str, case_count: Int, case_sum_ns: Int, cases: List[CaseTime]}

## The options of the command line.
export type Options = {events: List[Str], limit: Int, json: Str?, label: Str}

## The usage line of the command line, as `argparse` wraps it.
export const USAGE = """
  usage: rank.xsh [-h] [--limit LIMIT] [--json JSON] [--label LABEL]
                  events [events ...]

  """

## The help text of the command line, as `argparse` writes it.
export const HELP = USAGE + "\nRank recorded native or Cargo test timings\n\npositional arguments:\n  events\n\noptions:\n"
  + "  -h, --help     show this help message and exit\n"
  + "  --limit LIMIT\n"
  + "  --json JSON    also write the summaries to this JSON file\n"
  + "  --label LABEL  free-form identity stored in the JSON summary\n"

const SPECS = [
  results.ArgSpec(strings: ["-h", "--help"], kind: "help", choices: [], required: false),
  results.ArgSpec(strings: ["--limit"], kind: "int", choices: [], required: false),
  results.ArgSpec(strings: ["--json"], kind: "text", choices: [], required: false),
  results.ArgSpec(strings: ["--label"], kind: "text", choices: [], required: false),
]

# A failure that Python reported as a `KeyError`: the missing key's repr.
error MissingKey = Missing

## `ns` nanoseconds as seconds with six decimals, as Python's
## `f"{ns / 1_000_000_000:.6f}s"` writes them.
export pure seconds(ns: Int) -> Str {
  let value = ns.float() / 1000000000.0
  (value.format_number("f", precision: 6) ?? f"{value}") + "s"
}

## The finished cases of a native run, in finish order, after checking its
## start and end events and its schedule; Python's `native_cases`.
export pure native_cases(rows: List[Map[Any]]) -> Result[List[NativeCase], Error] {
  let first = rows[0]
  let last = rows[-1]
  if results.str_of(results.field(first, "event")) != "run_started" or results.str_of(results.field(last, "event")) != "run_finished" {
    return Err(results.ResultError.Invalid("native events must start with run_started and end with run_finished"))
  }
  let workers = results.int_of(results.field(first, "workers")) ?? 0
  results.ensure(results.integer(results.field(first, "workers")) and workers >= 1, "invalid worker count")
  var starts: Map[NativeCase] = {}
  let cases: List[NativeCase] = collect {
    for row in rows[1..rows.len() - 1] {
      let identity = results.field(row, "case_id")
      let name = results.py_str(identity)?
      let compound = identity.require(List[Any]) is Ok(_) or identity.require(Map[Any]) is Ok(_)
      let key = results.py_dumps(identity)?
      let event = results.str_of(results.field(row, "event"))
      if event == "case_started" {
        let worker = results.field(row, "worker")
        let start = results.field(row, "start_offset_ns")
        let valid = ! compound and ! (key in starts) and results.integer(worker) and (results.int_of(worker) ?? workers) < workers
          and results.integer(start)
        return Err(results.ResultError.Invalid(f"invalid case start: {name}")) unless valid
        starts[key] = NativeCase(
          name:,
          text: results.str_of(identity) != null,
          duration: 0,
          start: results.int_of(start) ?? 0,
          worker: results.int_of(worker) ?? 0,
        )
      } else if event == "case_finished" and ! compound and key in starts {
        let duration = results.field(row, "duration_ns")
        return Err(results.ResultError.Invalid(f"invalid case duration: {name}")) unless results.integer(duration)
        let started = starts.get(key)?
        yield NativeCase(
          name: started.name,
          text: started.text,
          duration: results.int_of(duration) ?? 0,
          start: started.start,
          worker: started.worker,
        )
      }
    }
  }
  return Err(results.ResultError.Invalid("a started native case has no finish event")) when cases.len() != starts.len()
  Ok(cases)
}

## Decode the compatibility event stream into the typed schedule.
export pure native_schedule(text: Str) -> Result[NativeSchedule, Error] {
  let rows = results.records(text)?
  let summary = rows[-1]
  let cases = native_cases(rows)?
  return Err(MissingKey.Missing("'duration_ns'")) unless "duration_ns" in summary
  guard let wall = results.int_of(results.field(summary, "duration_ns")) else {
    return Err(results.ResultError.Invalid("the run_finished duration_ns is not an integer"))
  }
  Ok(NativeSchedule(workers: results.int_of(results.field(rows[0], "workers")) ?? 0, wall_ns: wall, cases:))
}

## Produce the timing report directly from the typed schedule.
export pure summarize_native(schedule: NativeSchedule, limit: Int) -> Result[NativeSummary, Error] {
  let cases = schedule.cases
  let wall = schedule.wall_ns
  let workers = schedule.workers
  var grouped: Map[List[NativeCase]] = {}
  var busy: Map[Int] = {}
  let order: List[Str] = collect {
    for entry in cases {
      return Err(results.ResultError.Invalid(f"case ID is not a string: {entry.name}")) unless entry.text
      let parts = entry.name.split("::")
      let file = if parts.len() > 1 { parts[..parts.len() - 1].join("::") } else { entry.name }
      if ! (file in grouped) {
        yield file
        grouped[file] = []
      }
      grouped[file] = [@grouped.get(file) ?? [], entry]
      busy[f"{entry.worker}"] = (busy.get(f"{entry.worker}") ?? 0) + entry.duration
    }
  }
  let files: List[FileTime] = collect {
    for file in order {
      let entries = grouped.get(file) ?? []
      let ends = [entry.start + entry.duration for entry in entries]
      let starts = [entry.start for entry in entries]
      yield FileTime(file:, cases: entries.len(), case_sum_ns: entries |> map { .duration } |> sum(),
        span_ns: ((ends |> max()) ?? 0) - ((starts |> min()) ?? 0))
    }
  }
  var last: NativeCase? = null
  for entry in cases {
    if let best = last {
      last = entry when entry.start + entry.duration > best.start + best.duration
    } else {
      last = entry
    }
  }
  let worker_times: List[WorkerTime] = collect {
    for worker in range(workers) {
      let used = busy.get(f"{worker}") ?? 0
      yield WorkerTime(worker:, busy_ns: used, idle_ns: if wall - used > 0 { wall - used } else { 0 })
    }
  }
  let ranked = cases |> sort-by { -.duration }
  let late = cases |> sort-by { -.start }
  Ok(NativeSummary(
    wall_ns: wall,
    case_count: cases.len(),
    case_sum_ns: cases |> map { .duration } |> sum(),
    last_case_end_ns: if cases.is_empty() { 0 } else { (cases |> map { .start + .duration } |> max()) ?? 0 },
    workers: worker_times,
    files: (files |> sort-by { -.case_sum_ns })[..limit],
    cases: [CaseTime(entry.name, entry.duration) for entry in ranked][..limit],
    tail: [TailCase(case: entry.name, start_ns: entry.start, end_ns: entry.start + entry.duration, worker: entry.worker) for entry in late][..limit],
    last_to_finish: if let best = last { LastCase(case: best.name, worker: best.worker, start_ns: best.start, duration_ns: best.duration) } else { null },
  ))
}

## The compatibility entry point for consumers with a JSONL capture.
export pure native_summary(text: Str, limit: Int) -> Result[NativeSummary, Error] {
  summarize_native(native_schedule(text)?, limit)
}

## The text report of a native summary; Python's `render_native`.
export pure render_native(data: NativeSummary) -> Str {
  var lines = [
    f"Native run: wall {seconds(data.wall_ns)}, last case ends at {seconds(data.last_case_end_ns)}, case sum {seconds(data.case_sum_ns)}",
    "Files (case sum, wall span):",
  ]
  lines += [f"  {seconds(file.case_sum_ns)} {seconds(file.span_ns)} {file.file}" for file in data.files]
  lines += ["Cases (duration):"]
  lines += [f"  {seconds(entry.duration_ns)} {entry.case}" for entry in data.cases]
  lines += ["Workers (busy, idle over run wall):"]
  lines += [f"  {worker.worker}: {seconds(worker.busy_ns)} {seconds(worker.idle_ns)}" for worker in data.workers]
  lines += ["Tail (last starts; end offset):"]
  lines += [f"  start {seconds(entry.start_ns)} end {seconds(entry.end_ns)} worker {entry.worker} {entry.case}" for entry in data.tail]
  if let last = data.last_to_finish {
    lines += [f"Last to finish: {last.case} (worker {last.worker}, start {seconds(last.start_ns)}, duration {seconds(last.duration_ns)})"]
  }
  lines.join("\n")
}

## The summary of a Cargo test binary's `--report-time` output, with at most
## `limit` cases, after checking that its test lines agree with its result
## lines; Python's `cargo_summary`.
export pure cargo_summary(text: Str, limit: Int) -> Result[CargoSummary, Error] {
  var passed = 0
  var failed = 0
  var ignored = 0
  var summaries = 0
  let cases: List[CaseTime] = collect {
    for line in results.py_splitlines(text) {
      let totals = rx"^test result: (?:ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored;".captures(line)
      if totals.len() == 4 {
        summaries += 1
        passed -= totals[1] as Int
        failed -= totals[2] as Int
        ignored -= totals[3] as Int
        continue
      }

      let parts = rx"^test (.+?) \.\.\. (ok|FAILED|ignored)(?:, [^<]*)?(?: <([0-9]+(?:\.[0-9]+)?)s>)?$".captures(line)
      continue unless parts.len() == 4
      if parts[2] == "ok" {
        passed += 1
      } else if parts[2] == "FAILED" {
        failed += 1
      } else {
        ignored += 1
        continue
      }

      if parts[3] == "" {
        return Err(
          results.ResultError.Invalid(f"Cargo test duration missing for {parts[1]}; record with --report-time"),
        )
      }

      yield CaseTime(parts[1], results.rounded_ns(parts[3] as Float))
    }
  }
  if summaries == 0 or passed != 0 or failed != 0 or ignored != 0 {
    return Err(results.ResultError.Invalid("incomplete Cargo output: test lines and result summaries disagree"))
  }
  Ok(CargoSummary(case_count: cases.len(), case_sum_ns: cases |> map .duration_ns |> sum(),
    cases: (cases |> sort-by { -.duration_ns })[..limit]))
}

## The text report of a Cargo summary; Python's `render_cargo`.
export pure render_cargo(data: CargoSummary) -> Str {
  var lines = [f"Cargo cases: {data.case_count}, case sum {seconds(data.case_sum_ns)}", "Cases (duration):"]
  lines += [f"  {seconds(entry.duration_ns)} {entry.case}" for entry in data.cases]
  lines.join("\n")
}

## The test binary that a recorded Cargo output file names: its file name
## without a `cargo-` prefix, an extension and Cargo's 16-digit hash suffix;
## Python's `cargo_binary`.
export pure cargo_binary(name: Str) -> Str {
  var base = if name.starts_with("cargo-") { name.byte_slice(6) } else { name }
  let dot = rx"\.[^.]*$".find(base)
  base = base.byte_slice(0, length: dot[0].start) unless dot.is_empty()
  return base unless rx"^.+-[0-9a-f]{16}$".matches(base)
  base.byte_slice(0, length: base.byte_len() - 17)
}

# The last component of a normalized path, as Python's `Path.name`.
pure path_name(text: Str) -> Str {
  return "" when text == "." or text == "/" or text == "//"
  let parts = text.split("/")
  parts[-1]
}

## The options of a command line, or null when it asked for help, or the
## `argparse` error that refused it.
export pure parse_args(argv: List[Str]) -> Result[Options?, Error] {
  let read = results.parse_argv(argv, SPECS, positional: "events")?
  return Ok(null) when read.help
  let limit = results.py_int(read.values.get("--limit") ?? "10") ?? 10
  return Err(results.UsageError.Refused("--limit must be positive")) when limit < 1
  let json_file: Str? = if let Ok(text) = read.values.get("--json") { text } else { null }
  Ok(Options(events: read.positionals, limit:, json: json_file, label: read.values.get("--label") ?? ""))
}

# What the inputs printed, the JSON record, and the failure that stopped
# them, if any.
type Ranked = {output: Str, record: Map[Any], failure: Str?}

# The JSON value of a case time.
pure case_json(entry: CaseTime) -> Any {
  let value: Map[Any] = {case: entry.case, duration_ns: entry.duration_ns}
  value
}

# The JSON value of a native summary of the event file named `source`.
pure native_json(source: Str, data: NativeSummary) -> Any {
  let workers: List[Any] = [{worker: spent.worker, busy_ns: spent.busy_ns, idle_ns: spent.idle_ns} for spent in data.workers]
  let files: List[Any] = [{file: file.file, cases: file.cases, case_sum_ns: file.case_sum_ns, span_ns: file.span_ns} for file in data.files]
  let tail: List[Any] = [{case: entry.case, start_ns: entry.start_ns, end_ns: entry.end_ns, worker: entry.worker} for entry in data.tail]
  var last: Any = null
  if let best = data.last_to_finish {
    let value: Map[Any] = {case: best.case, worker: best.worker, start_ns: best.start_ns, duration_ns: best.duration_ns}
    last = value
  }
  let value: Map[Any] = {
    source: source,
    wall_ns: data.wall_ns,
    case_count: data.case_count,
    case_sum_ns: data.case_sum_ns,
    last_case_end_ns: data.last_case_end_ns,
    workers: workers,
    files: files,
    cases: [case_json(entry) for entry in data.cases],
    tail: tail,
    last_to_finish: last,
  }
  value
}

# The JSON value of a Cargo summary.
pure cargo_json(entry: CargoEntry) -> Any {
  let value: Map[Any] = {binary: entry.binary, case_count: entry.case_count, case_sum_ns: entry.case_sum_ns,
    cases: [case_json(item) for item in entry.cases]}
  value
}

# The reports of every input and the JSON record, or the reports before the
# first failure and that failure.
proc rank_inputs(options: Options) [fs, process, net, error] -> Ranked {
  var output = ""
  var native: List[Any] = []
  var cargo: List[CargoEntry] = []
  for argument in options.events {
    let normalized = results.py_path(argument)
    let step = try {
      let text = results.event_file(fp"{normalized}")?
      output += f"{normalized}:\n"
      if text.starts_with("{") {
        let data = native_summary(text, options.limit)?
        native += [native_json(path_name(normalized), data)]
        output += render_native(data) + "\n"
      } else {
        let data = cargo_summary(text, options.limit)?
        cargo += [CargoEntry(binary: cargo_binary(path_name(normalized)), ...data)]
        output += render_cargo(data) + "\n"
      }
    }
    if let Err(failure) = step {
      return Ranked(output:, record: {}, failure: failure.message)
    }
  }
  let ordered = [cargo_json(entry) for entry in cargo |> sort-by { -.case_sum_ns }]
  let record: Map[Any] = {schema: 1, label: options.label, native: native, cargo: ordered}
  Ranked(output:, record:, failure: null)
}

## What Python's `main` wrote for the command line `argv`, and its exit
## status. `--json` writes its file only when every input was read.
export proc cli_main(argv: List[Str]) [fs, process, net, error] -> results.CliOutcome {
  let parsed = parse_args(argv) ?? { |failure| return results.CliOutcome(stdout: "", stderr: f"{USAGE}rank.xsh: error: {failure.message}\n", status: 2) }
  guard let options = parsed else { return results.CliOutcome(stdout: HELP, stderr: "", status: 0) }
  let ranked = rank_inputs(options)
  if let failure = ranked.failure {
    return results.CliOutcome(stdout: ranked.output, stderr: f"rank: {failure}\n", status: 2)
  }
  if let target = options.json {
    let record: Any = ranked.record
    let written = try {
      let text = results.py_dumps(record, indent: 2)?
      fp"{results.py_path(target)}".write(text + "\n")?
    }
    if let Err(failure) = written {
      return results.CliOutcome(stdout: ranked.output, stderr: f"rank: {failure.message}\n", status: 1)
    }
  }
  results.CliOutcome(stdout: ranked.output, stderr: "", status: 0)
}
