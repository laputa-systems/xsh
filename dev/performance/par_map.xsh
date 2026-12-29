##! Measures observable par-map setup, capture and nested-worker costs.
##!
##! Each pair runs two fixtures under `dev/performance/par_map` in alternating
##! order. Every execution runs once under plain `xsh`, for its output, wall
##! time and CPU time, and once under `xsht profile --json`, for the stage
##! report; the two outputs must agree. A pair's verdict compares the medians of
##! the stage totals. `--artifact-hashes SHAPE` instead times the
##! `artifact-hashes.xsh` fixture with 1 and 8 workers against digests that
##! one serial `hash.sha256` pass computes.
##!
##! Children run with `XSH_PREPARED_CACHE=off`, so every run prepares its
##! source fresh, whatever the caller set.

use performance.measure

const fresh_source: Map[Str] = {XSH_PREPARED_CACHE: "off"}
const block_size = 65536

## One compared pair: a name and the stems of the A and B fixtures.
export type Pair = {name: Str, first: Str, second: Str}

## The stage-profile fields the harness reads (extra fields are allowed).
export type Worker = {setup_ns: Int, start_delay_ns: Int, busy_ns: Int}

## One par-map stage of a profile report.
export type Stage = {
  workers: Int,
  items: Int,
  buffered_results: Int,
  buffered_bytes: Int,
  input_bytes: Int,
  worker: List[Worker],
}

## One profiled call site.
export type Site = {alloc_bytes: Int}

## The parts of `xsht profile --json` that the verdicts use.
export type Report = {complete: Bool, stages: List[Stage], sites: List[Site]}

## One execution of a fixture: its plain output, wall and CPU nanoseconds and
## the profile report of a second, profiled execution.
export type Sample = {output: Str, wall_ns: Int, cpu_ns: Int, report: Report}

## One evaluated pair: the median stage totals of each side, the paired B/A
## ratios and the verdict.
export type Row = {
  name: Str,
  output: Str,
  a: Map[Float],
  b: Map[Float],
  cpu_ratios: List[Float],
  wall_ratios: List[Float],
  verdict: Str,
}

## One finished command: its stdout, wall and CPU nanoseconds.
export type Done = {stdout: Str, wall_ns: Int, cpu_ns: Int}

## One timed run of the artifact-hashes fixture, in seconds.
export type Timing = {wall: Float, cpu: Float}

## The median, minimum and maximum of a sample of ratios.
export type Spread = {median: Float, min: Float, max: Float}

## The result of `--artifact-hashes SHAPE`.
export type ArtifactResult = {shape: Str, bytes: Int, files: Int, samples: Map[List[Timing]], wall_speedup: Spread}

## The compared pairs, in the order the runner measures and prints them.
export const PAIRS: List[Pair] = [
  {name: "setup-5", first: "setup-five-one", second: "setup-five"},
  {name: "setup-20", first: "setup-one", second: "setup-many"},
  {name: "capture", first: "capture-small", second: "capture-large"},
  {name: "nested-2", first: "flat-four", second: "nested-two"},
  {name: "nested-4", first: "flat", second: "nested"},
  {name: "retention", first: "retention-small", second: "retention-large"},
  {name: "ordered-buffering", first: "ordered-take", second: "ordered-full"},
]

## The stage totals, in the order the runner prints them.
export const TOTAL_KEYS = [
  "workers",
  "items",
  "setup_ns",
  "start_delay_ns",
  "busy_ns",
  "buffered_results",
  "buffered_bytes",
  "input_bytes",
  "site_alloc_bytes",
]

## The block counts of 64 KiB that an `--artifact-hashes` shape writes to its
## 16 files, or null for an unknown shape.
export pure shape_blocks(shape: Str) -> List[Int]? {
  match shape {
    "small" => [1 for _ in range(16)]
    "uniform" => [256 for _ in range(16)]
    "skewed" => [1024, @[4 for _ in range(15)]]
    else => null
  }
}

## Sums each counter over every stage, worker and call site of a report.
export pure stage_totals(report: Report) -> Map[Int] {
  var totals = {name: 0 for name in TOTAL_KEYS}
  for stage in report.stages {
    totals["workers"] += stage.workers
    totals["items"] += stage.items
    totals["buffered_results"] += stage.buffered_results
    totals["buffered_bytes"] += stage.buffered_bytes
    totals["input_bytes"] += stage.input_bytes
    for worker in stage.worker {
      totals["setup_ns"] += worker.setup_ns
      totals["start_delay_ns"] += worker.start_delay_ns
      totals["busy_ns"] += worker.busy_ns
    }
  }

  for site in report.sites {
    totals["site_alloc_bytes"] += site.alloc_bytes
  }

  totals
}

## The verdict of a pair from the median totals of its A and B sides.
export pure verdict(name: Str, a: Map[Float], b: Map[Float]) -> Str {
  if name == "retention" {
    return "confirmed: buffered bytes scale with payload" when b["buffered_bytes"] > a["buffered_bytes"] * 1.8
    return "refuted: buffered bytes do not scale with payload"
  }

  if name == "ordered-buffering" {
    return "confirmed: take(1) buffers the full result" when a["buffered_bytes"] == b["buffered_bytes"] and a["buffered_bytes"] > 0.0
    return "refuted: buffered bytes differ"
  }

  return "inconclusive: extra workers observed but concurrent oversubscription is unmeasured" when name.starts_with(
    "nested",
  )
  if name.starts_with("setup") {
    # These are worker assignments, not thread creations: ordinary par-map
    # can run later stages on threads that its caller kept idle.
    return "inconclusive: worker assignments increased; thread creation unmeasured" when b["workers"] > a["workers"]
    return "inconclusive: worker assignments did not increase; thread creation unmeasured"
  }

  "inconclusive: parent cloning and per-worker allocation bytes are unobserved"
}

# The median of each total over a side's samples.
proc aggregate(samples: List[Sample]) -> Result[Map[Float], Error] {
  let totals = [stage_totals(sample.report) for sample in samples]
  var medians = {name: measure.median([row[name] for row in totals])? for name in TOTAL_KEYS}
  Ok(medians)
}

## Checks that both sides have the same nonzero sample count, one output and
## complete stage profiles, then compares their median totals.
export proc evaluate(name: Str, a: List[Sample], b: List[Sample]) -> Result[Row, Error] {
  guard ! a.is_empty() and a.len() == b.len() else { fail "expected equal nonempty samples" }
  let combined = [@a, @b]
  for sample in combined {
    guard sample.output == a[0].output else { fail f"{name}: output mismatch" }
  }

  for sample in combined {
    guard sample.report.complete and ! sample.report.stages.is_empty() else {
      fail f"{name}: incomplete or absent stage profile"
    }
  }

  let left = aggregate(a)?
  let right = aggregate(b)?
  Ok(
    Row(
      name:,
      output: a[0].output.trim(),
      a: left,
      b: right,
      cpu_ratios: [
        b[index].cpu_ns.float() / a[index].cpu_ns.float()
        for index in range(a.len())
      ],
      wall_ratios: [
        b[index].wall_ns.float() / a[index].wall_ns.float()
        for index in range(a.len())
      ],
      verdict: verdict(name, left, right),
    ),
  )
}

## Runs argv in `root` with fresh-source preparation and fails unless it
## exits 0. CPU is the user and system time of the whole waited tree.
export proc command(argv: List[Str], root: Path, scratch: Path) -> Result[Done, Error] {
  let launched = measure.launch(argv, root, fresh_source, [], 600s, scratch)?
  guard launched.status == 0 else {
    fail f"{argv.join(" ")}: exit {launched.status}: {launched.stderr.utf8() ?? "<binary stderr>"}"
  }
  Ok(Done(stdout: launched.stdout as Str, wall_ns: launched.wall_ns, cpu_ns: launched.user_ns + launched.system_ns))
}

## Runs a fixture under `xsh` and again under `xsht profile --json`, and
## checks that the profiled run printed the same output before its summary.
export proc measure_fixture(
  xsh: Str,
  xsht: Str,
  fixture: Path,
  report_path: Path,
  root: Path,
  scratch: Path,
) -> Result[Sample, Error] {
  let plain = command([xsh, fixture.display()], root, scratch)?
  let profiled = command([xsht, "profile", "--json", report_path.display(), fixture.display()], root, scratch)?
  let before_summary = profiled.stdout.split("profile: complete:", maxsplit: 1)[0]
  guard before_summary == plain.stdout else { fail f"{fixture}: profile output differs" }
  let report = json.decode(report_path.read_text()?)?.require(Report)?
  Ok(Sample(output: plain.stdout, wall_ns: plain.wall_ns, cpu_ns: plain.cpu_ns, report:))
}

## Measures every pair `repeats` times, alternating which side runs first.
export proc run_pairs(xsh: Str, xsht: Str, repeats: Int, checkout: Path) -> Result[List[Row], Error] {
  let root = checkout.resolve()?
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let fixtures = fp"{root}/dev/performance/par_map"
  var rows: List[Row] = []
  tempdir temp at fp"{scratch}/par-map" {
    let report = fp"{temp}/profile.json"
    for pair in PAIRS {
      var first: List[Sample] = []
      var second: List[Sample] = []
      for index in range(repeats) {
        let order = if index % 2 == 0 { [0, 1] } else { [1, 0] }
        for side in order {
          let stem = if side == 0 { pair.first } else { pair.second }
          let sample = measure_fixture(xsh, xsht, fp"{fixtures}/{stem}.xsh", report, root, temp)?
          if side == 0 { first += [sample] } else { second += [sample] }
        }
      }

      rows += [evaluate(pair.name, first, second)?]
    }
  }?
  Ok(rows)
}

# Insertion sort: a stream cannot sort Float.
pure sorted_floats(values: List[Float]) -> List[Float] {
  var sorted = []
  for value in values {
    var index = 0
    while index < sorted.len() and sorted[index] <= value {
      index += 1
    }

    sorted = [@sorted[..index], value, @sorted[index..]]
  }

  sorted
}

## The median, minimum and maximum of a nonempty list of floats, as Python's
## `statistics.median`, `min` and `max` give them.
export pure spread(values: List[Float]) -> Result[Spread, Error] {
  guard ! values.is_empty() else { fail "spread of an empty sample" }
  let sorted = sorted_floats(values)
  let middle = sorted.len() / 2
  let median = if sorted.len() % 2 == 1 { sorted[middle] } else { (sorted[middle - 1] + sorted[middle]) / 2.0 }
  Ok(Spread(median:, min: sorted[0], max: sorted[-1]))
}

# Every entry under `directory` with its kind, permission bits and content
# digest or link target, as the shared fixture oracle snapshots a directory.
proc snapshot(directory: Path) -> Result[Map[Str], Error] {
  var found: Map[Str] = {}
  let prefix = f"{directory}/"
  for entry in fs.walk(directory, gitignore: false, hidden: true)? {
    continue when ! entry.path.display().starts_with(prefix)
    let relative = entry.path.display().byte_slice(prefix.byte_len())
    let detail = match entry.kind {
      "file" => measure.sha256_file(entry.path)?,
      "symlink" => entry.path.readlink()?.display(),
      else => "",
    }
    found[relative] = f"{entry.kind} {entry.mode % 4096} {detail}"
  }

  Ok(found)
}

## Runs one artifact-hashes case in `directory` and checks the oracle: exit 0,
## the expected stdout, no stderr and no change under `directory`.
export proc artifact_case(argv: List[Str], directory: Path, expected: Bytes, scratch: Path) -> Result[Timing, Error] {
  let initial = snapshot(directory)?
  let launched = measure.launch(argv, directory, fresh_source, [], 60s, scratch)?
  let effects = initial != snapshot(directory)?
  var differences = []
  differences += [f"exit {launched.status}"] when launched.status != 0
  differences += ["stdout differs"] when launched.stdout != expected
  differences += [f"stderr {launched.stderr.utf8() ?? "<binary>"}"] when ! launched.stderr.is_empty()
  differences += ["working directory changed"] when effects
  guard differences.is_empty() else {
    fail f"artifact-hashes: observation differs from the oracle: {differences.join(", ")}"
  }
  Ok(Timing(wall: launched.wall_ns.float() / 1e9, cpu: (launched.user_ns + launched.system_ns).float() / 1e9))
}

## Writes 16 package files of the given shape and times `artifact-hashes.xsh`
## with 1 and 8 workers, after one discarded warm-up round. The expected
## digests come from one serial `hash.sha256` pass.
export proc artifact_hashes(xsh: Path, repeats: Int, shape: Str, checkout: Path) -> Result[ArtifactResult, Error] {
  let root = checkout.resolve()?
  let blocks = shape_blocks(shape) ?? []
  guard ! blocks.is_empty() else { fail f"unknown artifact-hashes shape {shape}" }
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let fixture = fp"{root}/dev/performance/par_map/artifact-hashes.xsh"
  tempdir temp at fp"{scratch}/artifact-hashes" {
    let execution = fp"{temp}/execution"
    execution.mkdir()
    var files = []
    var digests = []
    for index in range(blocks.len()) {
      let file = fp"{temp}/package-{index}"
      var block = bytes.from_ints([index])?
      while block.len() < block_size {
        block = bytes.concat([block, block])
      }

      bytes.resize(file, 0, create: true)
      for count in range(blocks[index]) {
        let _ = bytes.write_at(file, (count * block_size) as UInt, block)?
      }

      files += [file.display()]
      digests += [hash.sha256(file)?.hex()]
    }

    let expected = bytes.from_text(digests.join("\n") + "\n")
    var samples: Map[List[Timing]] = {"1": [], "8": []}
    for index in range(repeats + 1) {
      let order = if index % 2 == 0 { [1, 8] } else { [8, 1] }
      for jobs in order {
        let argv = [xsh.display(), fixture.display(), "--", f"{jobs}", @files]
        let timing = artifact_case(argv, execution, expected, temp)?
        samples[f"{jobs}"] += [timing] when index > 0
      }
    }

    let one = samples["1"]
    let eight = samples["8"]
    ArtifactResult(
      shape:,
      bytes: block_size * (blocks |> sum),
      files: files.len(),
      samples:,
      wall_speedup: spread([one[index].wall / eight[index].wall for index in range(one.len())])?,
    )
  }
}

# Python prints a median of an even count as a float (`3.0`), and XSH writes
# an integral float without its fraction.
pure python_number(value: Float, integral: Bool) -> Result[Str, Error] {
  return Ok(f"{value.round()?}") when integral
  let text = f"{value}"
  return Ok(text) when "." in text or "e" in text or "inf" in text or "NaN" in text or "nan" in text
  Ok(text + ".0")
}

## Renders median totals as the Python runner printed its dict: keys in
## TOTAL_KEYS order, integers for an odd sample count.
export pure python_totals(totals: Map[Float], count: Int) -> Result[Str, Error] {
  let fields = collect {
    for name in TOTAL_KEYS {
      yield f"'{name}': {python_number(totals[name], count % 2 == 1)?}"
    }
  }
  Ok("{" + fields.join(", ") + "}")
}

# Formats a ratio as `1.26x`.
pure ratio_text(value: Float) -> Result[Str, Error] {
  Ok(value.format_number("f", precision: 2)? + "x")
}

## The lines the runner prints for one row.
export pure row_lines(row: Row) -> Result[List[Str], Error] {
  let count = row.cpu_ratios.len()
  let cpu_spread = spread(row.cpu_ratios)?
  let wall_spread = spread(row.wall_ratios)?
  Ok(
    [
      f"{row.name}: {row.verdict}; output {row.output}",
      f"  profile medians: {python_totals(row.a, count)?} -> {python_totals(row.b, count)?}",
      f"  paired B/A ratios: CPU {ratio_text(cpu_spread.median)?} ({ratio_text(cpu_spread.min)?}-{ratio_text(cpu_spread.max)?}), wall {ratio_text(wall_spread.median)?} ({ratio_text(wall_spread.min)?}-{ratio_text(wall_spread.max)?})",
    ],
  )
}

type Options = {xsh: Str, xsht: Str, repeats: Int, artifact_hashes: Str}

proc main(...argv: List[Str]) {
  let script = process.script_path()?
  let absolute = if script.starts_with(p"/") { script } else { fp"{fs.cwd()?}/{script}" }
  let root = absolute.resolve()?.parent().parent().parent()
  let options = cli.parse(
    argv,
    {
      xsh: {form: "--xsh PATH", default: fp"{root}/target/verification/xsh".display()},
      xsht: {form: "--xsht PATH", default: fp"{root}/target/verification/xsht".display()},
      repeats: {form: "--repeats N", kind: "Int", default: 5, min: 1},
      artifact_hashes: {form: "--artifact-hashes SHAPE", default: ""},
    },
  )?.require(Options)?
  if options.artifact_hashes != "" {
    guard shape_blocks(options.artifact_hashes) != null else {
      eprint f"par_map: error: argument --artifact-hashes: invalid choice: '{options.artifact_hashes}' (choose from 'small', 'uniform', 'skewed')"
      exit 2
    }

    let xsh = if options.xsh.starts_with("/") { fp"{options.xsh}" } else { fp"{fs.cwd()?}/{options.xsh}" }
    let result = artifact_hashes(xsh, options.repeats, options.artifact_hashes, root)?
    print (json.encode(result)?)
    return
  }

  for row in run_pairs(options.xsh, options.xsht, options.repeats, root)? {
    for line in row_lines(row)? {
      print $line
    }
  }
}
