##! Splits the Linux CI suites across jobs and checks that the split ran every
##! unit once.
##!
##! The units of the Rust suite are its Cargo test commands and the units of
##! the native suite are its test files. A job runs one shard, `INDEX/COUNT`,
##! of a suite's units. Units are packed largest first into the lightest shard,
##! weighted by the milliseconds recorded for them in `dev/ci-timings.json`. A
##! unit with no record weighs the median of the recorded units, and with no
##! records at all every unit weighs one, so the shards then hold equal counts.
##! Every job derives the same partition from the same units and records.
##!
##!     xsh dev/ci_shards.xsh -- verify rust|native PLAN_DIR RECORDS_DIR...
##!     xsh dev/ci_shards.xsh -- timings RECORDS_DIR...

## The two suites that CI splits.
export enum Suite { Rust, Native }

## One job's slice of a suite: slice `index` of `count`, counting from 1.
export type Shard = {index: Int, count: Int}

## Recorded run time in milliseconds of the units of each suite.
export type Timings = {native: Map[Int], rust: Map[Int]}

## Where the recorded times live, relative to the repository root.
export const TIMINGS_FILE = "dev/ci-timings.json"

## The name of the one test that runs apart from the others, in the Cargo test
## binary whose other tests form the unit that follows.
export const SPLIT_FILTER = "lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus"

## The name that the units of the test whose name holds `SPLIT_FILTER` start with.
export const SPLIT_FOCUSED = "test-xsht-lint-format"

## The unit of the other tests of that binary.
export const SPLIT_REST = "test-xsht"

## How many slices the test divides the repository corpus into, one unit each.
export const LINT_SLICES = 4

## Where a slice's record goes, under the records of its job.
export const LINT_SLICE_DIRECTORY = "lint-slices"

## The `XSH_LINT_SLICE` value that selects slice `index`, counting from 1.
export pure lint_slice_selection(index: Int) -> Str {
  f"{index}/{LINT_SLICES}"
}

## The unit that runs slice `index` of the split test, counting from 1.
export pure lint_slice_unit(index: Int) -> Str {
  f"{SPLIT_FOCUSED}-{index}of{LINT_SLICES}"
}

## The units that run the slices of the split test.
export pure lint_slice_units() -> List[Str] {
  [lint_slice_unit(index + 1) for index in range(LINT_SLICES)]
}

## The slice, counting from 1, that `unit` runs; none for any other unit.
export pure lint_slice_index(unit: Str) -> Int? {
  for index in range(1, LINT_SLICES + 1) {
    return index when unit == lint_slice_unit(index)
  }
  null
}

## A shard that is not `INDEX/COUNT`; a planned unit or corpus file that no job
## ran, that ran twice or that nobody planned; a native test that did not pass;
## or a record that has the wrong shape.
export error ShardError =
  BadShard(text: Str) |
  Uncovered(suite: Suite, unit: Str) |
  Repeated(suite: Suite, unit: Str) |
  Unplanned(suite: Suite, unit: Str) |
  NotPassed(suite: Suite, unit: Str) |
  BadShape(detail: Str)

type Ranked = {key: Int, unit: Str, ms: Int}

## Parses `INDEX/COUNT`, with `1 <= INDEX <= COUNT`.
export pure parse_shard(text: Str) -> Result[Shard, Error] {
  let parts = text.split("/")
  guard parts.len() == 2 else { return Err(ShardError.BadShard(text:)) }
  let index = parts[0].parse_int() ?? 0
  let count = parts[1].parse_int() ?? 0
  guard index >= 1 and index <= count else { return Err(ShardError.BadShard(text:)) }
  Shard(index:, count:)
}

## The test file of a native test ID, `FILE::NAME`.
export pure native_file(id: Str) -> Str {
  id.split("::", maxsplit: 1)[0]
}

pure median(values: List[Int]) -> Int {
  let ordered = values |> sort()
  ordered[ordered.len() / 2]
}

# The units with their weights, heaviest first and equal weights in name
# order. A unit without a record weighs the median record, and one without any
# record weighs one.
pure ranked(units: List[Str], recorded: Map[Int]) -> List[Ranked] {
  let known = [recorded.get(unit) ?? 0 for unit in units if unit in recorded]
  let fallback = if known.is_empty() { 1 } else { median(known) }
  let names = units |> sort()
  let total = names.len()
  let ranks = {[names[index]]: index for index in range(total)}
  let items = [
    Ranked(
      key: (recorded.get(unit) ?? fallback) * (total + 1) + total - (ranks.get(unit) ?? 0),
      unit:,
      ms: recorded.get(unit) ?? fallback,
    ) for unit in units
  ]
  items |> sort-by(desc: true) .key
}

## Packs `units` into `count` shards, heaviest unit first into the shard with
## the least weight so far, the lowest index on a tie. Each shard lists its
## units in name order, so the partition does not depend on the order of `units`.
export pure partition(units: List[Str], recorded: Map[Int], count: Int) -> List[List[Str]] {
  var loads = [0 for index in range(count)]
  var shards: List[List[Str]] = [[] for index in range(count)]
  for item in ranked(units, recorded) {
    var lightest = 0
    for index in range(count) {
      lightest = index when loads[index] < loads[lightest]
    }
    loads[lightest] += item.ms
    shards[lightest] += [item.unit]
  }
  [shard |> sort() for shard in shards]
}

## The units of `shard`, in the order of `units`.
export pure select(units: List[Str], recorded: Map[Int], shard: Shard) -> List[Str] {
  let chosen = partition(units, recorded, shard.count)[shard.index - 1].to_set()
  [unit for unit in units if unit in chosen]
}

## The `xsht test` filters that select the native tests of the files in `shard`.
## A filter is a file followed by `::`, which only IDs of that file contain, so a
## test runs with its file and a new test lands in exactly one shard.
export pure native_filters(ids: List[Str], recorded: Map[Int], shard: Shard) -> List[Str] {
  let files = [native_file(id) for id in ids] |> unique-by .
  [f"{file}::" for file in select(files, recorded, shard)]
}

## Requires that `ran` holds every planned unit once and nothing else.
export pure check_once(suite: Suite, planned: List[Str], ran: List[Str]) -> Result[Unit, Error] {
  var counts: Map[Int] = {}
  for unit in ran {
    counts[unit] = (counts.get(unit) ?? 0) + 1
  }
  for unit in planned {
    let times = counts.get(unit) ?? 0
    return Err(ShardError.Uncovered(suite:, unit:)) when times == 0
    return Err(ShardError.Repeated(suite:, unit:)) when times > 1
  }
  let known = planned.to_set()
  for unit in ran {
    return Err(ShardError.Unplanned(suite:, unit:)) when unit not in known
  }
  Ok(())
}

## The tests of the two halves of the split binary are disjoint by name: the
## focused unit ran only tests that hold the filter and the rest ran none.
export pure check_split(focused: List[Str], rest: List[Str]) -> Result[Unit, Error] {
  for name in focused {
    return Err(ShardError.Unplanned(suite: Rust, unit: name)) unless SPLIT_FILTER in name
  }
  for name in rest {
    return Err(ShardError.Repeated(suite: Rust, unit: name)) when SPLIT_FILTER in name
  }
  Ok(())
}

## The corpus files that one slice of the split test covered, as its record lists
## them next to every file of the corpus.
export type LintSliceRecord = {index: Int, count: Int, corpus: List[Str], covered: List[Str]}

## Requires that `records` hold slices 1 to `LINT_SLICES` of one corpus, each
## once, and that together they cover every file of that corpus once.
export pure check_lint_slices(records: List[LintSliceRecord]) -> Result[Unit, Error] {
  let found = [record.index for record in records] |> sort()
  let expected = [index + 1 for index in range(LINT_SLICES)]
  let counts = [record.count for record in records] |> unique-by .
  return Err(ShardError.BadShape(detail: f"the lint slices are not 1 to {LINT_SLICES}, each once")) when found != expected or counts != [LINT_SLICES]
  let corpus = records[0].corpus
  return Err(ShardError.BadShape(detail: "the lint slices have no corpus")) when corpus.is_empty()
  for record in records {
    return Err(ShardError.BadShape(detail: f"lint slice {record.index} saw another corpus than slice 1")) when record.corpus != corpus
  }
  let covered: List[Str] = collect {
    for record in records {
      yield @record.covered
    }
  }
  check_once(Rust, corpus, covered)
}

## The recorded times of the repository; an absent file records nothing.
export proc read_timings(root: Path) [fs, error] -> Result[Timings, Error] {
  let file = fp"{root}/{TIMINGS_FILE}"
  return Timings(native: {}, rust: {}) unless file.exists()
  json.read(file)?.require()?
}

## One job's record of the slice it ran, kept in its records directory.
export type ShardRecord = {suite: Str, index: Int, count: Int}

## A Rust unit and the milliseconds its command took.
export type UnitTime = {unit: Str, ms: Int}

type EventKind = {event: Str}

type CaseResult = {case_id: Str, outcome: Str, duration_ns: Int}

type NativeSummary = {selected: Int, completed: Int, status: Int}

type Finished = {id: Str, ns: Int}

# The finished native cases of one events file, each of which passed or was
# skipped.
proc finished_cases(file: Path) [fs, error] -> Result[List[Finished], Error] {
  var started = false
  var finished = false
  var completed = 0
  collect {
    for line in file.read_lines()? {
      let decoded = json.decode(line)?
      let event = decoded.require(EventKind)?.event
      return Err(ShardError.BadShape(detail: "event after native shard summary")) when finished
      if !started {
        return Err(ShardError.BadShape(detail: "missing initial native shard start")) unless event == "run_started"
        started = true
        continue
      }
      match event {
        "case_started" => {}
        "case_finished" => {
          let result = decoded.require(CaseResult)?
          return Err(ShardError.NotPassed(suite: Native, unit: result.case_id)) when result.outcome not in ["passed", "skipped"]
          completed += 1
          yield Finished(result.case_id, result.duration_ns)
        }
        "run_finished" => {
          let summary = decoded.require(NativeSummary)?
          return Err(ShardError.BadShape(detail: "native shard summary does not confirm successful completion")) unless summary.status == 0 and summary.selected == completed and summary.completed == completed
          finished = true
        }
        else => { return Err(ShardError.BadShape(detail: f"unknown native shard event: {event}")) }
      }
    }
    return Err(ShardError.BadShape(detail: "missing final native shard summary")) unless finished
  }
}

pure suite_of(text: Str) -> Result[Suite, Error] {
  match text {
    "rust" => Ok(Rust)
    "native" => Ok(Native)
    else => Err(ShardError.BadShape(detail: f"unknown suite {text}"))
  }
}

# The test names in a libtest output, one per `test NAME ... STATUS` line.
pure libtest_names(text: Str) -> List[Str] {
  let rows = [line.fields() for line in text.lines() if line.starts_with("test ")]
  [fields[1] for fields in rows if fields.len() > 2 and fields[2] == "..."]
}

# The tests that the units of the split test's slices ran in one job.
proc slice_tests(records: Path) [fs, error] -> Result[List[Str], Error] {
  collect {
    for unit in lint_slice_units() {
      yield @unit_tests(records, unit)?
    }
  }
}

# The slice records that one job kept.
proc slice_records(records: Path) [fs, error] -> Result[List[LintSliceRecord], Error] {
  let directory = fp"{records}/{LINT_SLICE_DIRECTORY}"
  return [] unless directory.exists()
  collect {
    for entry in fs.children(directory)? {
      yield json.read(entry.path)?.require(LintSliceRecord)?
    }
  }
}

# The tests that one Rust unit ran, from the libtest outputs in its directory.
proc unit_tests(records: Path, unit: Str) [fs, error] -> Result[List[Str], Error] {
  let directory = fp"{records}/cargo/{unit}"
  return [] unless directory.exists()
  collect {
    for entry in fs.children(directory)? {
      yield @libtest_names(entry.path.read_text()?)
    }
  }
}

type Job = {directory: Path, suite: Suite, index: Int, count: Int}

proc read_jobs(records: List[Path]) [fs, error] -> Result[List[Job], Error] {
  collect {
    for directory in records {
      let record = json.read(fp"{directory}/shard.json")?.require(ShardRecord)?
      yield Job(directory:, suite: suite_of(record.suite)?, index: record.index, count: record.count)
    }
  }
}

# The jobs of a suite are slices 1 to COUNT of one count, each once.
pure check_slices(jobs: List[Job]) -> Result[Unit, Error] {
  return Err(ShardError.BadShape(detail: "no job ran a slice of the suite")) when jobs.is_empty()
  let expected = [index + 1 for index in range(jobs[0].count)]
  let found = [job.index for job in jobs] |> sort()
  let counts = [job.count for job in jobs] |> unique-by .
  return Err(ShardError.BadShape(detail: "the jobs of a suite are not slices 1 to COUNT, each once")) when found != expected or counts.len() != 1
  Ok(())
}

## Checks the records of the jobs of one suite against the plan: each Rust unit
## or each native test ran once, each native test ran in its planned slice and
## passed or was skipped, and the jobs are slices 1 to COUNT.
export proc verify(suite: Suite, plan: Path, records: List[Path], native_timings: Map[Int] = {}) [fs, error] -> Result[Unit, Error] {
  let jobs = [job for job in read_jobs(records)? if job.suite == suite]
  check_slices(jobs)
  match suite {
    Rust => {
      let ran: List[Str] = collect {
        for job in jobs {
          let times = json.read(fp"{job.directory}/rust-units.json")?.require(List[UnitTime])?
          check_split(slice_tests(job.directory)?, unit_tests(job.directory, SPLIT_REST)?)
          yield @[time.unit for time in times]
        }
      }
      let slices: List[LintSliceRecord] = collect {
        for job in jobs {
          yield @slice_records(job.directory)?
        }
      }
      check_once(Rust, json.read(fp"{plan}/rust-units.json")?.require()?, ran)
      check_lint_slices(slices)
    }
    Native => {
      let planned: List[Str] = json.read(fp"{plan}/native-ids.json")?.require()?
      let files = [native_file(id) for id in planned] |> unique-by .
      let partitions = partition(files, native_timings, jobs[0].count)
      var assigned: Map[Int] = {}
      for index in range(partitions.len()) {
        for file in partitions[index] {
          assigned[file] = index + 1
        }
      }
      let ran: List[Str] = collect {
        for job in jobs {
          for case in finished_cases(fp"{job.directory}/native-events.jsonl")? {
            let expected = assigned.get(native_file(case.id)) ?? 0
            return Err(ShardError.BadShape(detail: f"native shard {job.index} ran {case.id}, which belongs to shard {expected}")) when expected != 0 and expected != job.index
            yield case.id
          }
        }
      }
      check_once(Native, planned, ran)
    }
  }
}

## Sums the records of the jobs into the contents of `TIMINGS_FILE`: a Rust unit's
## command time and the case time of each native file, at least a millisecond.
export proc recorded_times(records: List[Path]) [fs, error] -> Result[Timings, Error] {
  var native_ns: Map[Int] = {}
  var rust: Map[Int] = {}
  for directory in records {
    let record = json.read(fp"{directory}/shard.json")?.require(ShardRecord)?
    match suite_of(record.suite)? {
      Rust => {
        for time in json.read(fp"{directory}/rust-units.json")?.require(List[UnitTime])? {
          rust[time.unit] = time.ms
        }
      }
      Native => {
        for case in finished_cases(fp"{directory}/native-events.jsonl")? {
          let file = native_file(case.id)
          native_ns[file] = (native_ns.get(file) ?? 0) + case.ns
        }
      }
    }
  }
  Timings(native: {[file]: ns / 1000000 + 1 for {key: file, value: ns} in native_ns}, rust:)
}

proc run_command(argv: List[Str]) [fs, error, io] -> Result[Unit, Error] {
  let paths = [fp"{word}" for word in argv[1..]]
  match argv[0] {
    "verify" if argv.len() >= 4 => {
      let suite = suite_of(argv[1])?
      let native_timings: Map[Int] = if suite == Native { read_timings(fs.cwd()?)?.native } else { {} }
      verify(suite, paths[1], paths[2..], native_timings:)
    }
    "timings" if ! paths.is_empty() => {
      print (json.encode(recorded_times(paths)?, pretty: true)?)
    }
    else => Err(ShardError.BadShard(text: argv.join(" ")))
  }
}

proc main(...argv: List[Str]) [fs, error, io] {
  guard ! argv.is_empty() else {
    eprint "ci_shards: expected verify SUITE PLAN_DIR RECORDS_DIR... or timings RECORDS_DIR..."
    exit 2
  }
  match run_command(argv) {
    Ok(_) => {}
    Err(ShardError.BadShard {text, ..}) => {
      eprint f"ci_shards: cannot use '{text}': expected verify SUITE PLAN_DIR RECORDS_DIR... or timings RECORDS_DIR..."
      exit 2
    }
    Err(ShardError.Uncovered {unit, ..}) => {
      eprint f"ci_shards: no job ran {unit}"
      exit 1
    }
    Err(ShardError.Repeated {unit, ..}) => {
      eprint f"ci_shards: {unit} ran more than once"
      exit 1
    }
    Err(ShardError.Unplanned {unit, ..}) => {
      eprint f"ci_shards: {unit} ran but is not in the plan"
      exit 1
    }
    Err(ShardError.NotPassed {unit, ..}) => {
      eprint f"ci_shards: {unit} did not pass"
      exit 1
    }
    Err(ShardError.BadShape {detail, ..}) => {
      eprint f"ci_shards: {detail}"
      exit 1
    }
    Err(error) => {
      eprint f"ci_shards: {error.message}"
      exit 1
    }
  }
}
