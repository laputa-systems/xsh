##! Compare record shapes against the runtime's stats specialization.
##!
##! Each fixture in `dev/performance/stats_shape/` prints the same result from
##! records of one shape. The exact shape is the baseline; a counterfactual
##! (renamed, extra or fewer fields) shows a cliff when its median is more
##! than 1.25 times the baseline's and its fastest sample is slower than the
##! baseline's slowest. Children run with fresh-source preparation, and their
##! CPU time comes from `time.measure`, which reads the waited-for children's
##! resource usage as Python's `getrusage(RUSAGE_CHILDREN)` did. The entry is
##! `dev/performance/cli/stats_shape.xsh`.

use performance.m1

## The fixture variants, the exact shape first.
export const VARIANTS = ["exact", "exact-blob", "renamed", "extra", "fewer", "wider-payload"]

## The variants whose slowdown shows a cliff.
export const COUNTERFACTUALS = ["renamed", "extra", "fewer"]

# The variants in reverse, for the odd rounds.
const REVERSED = ["wider-payload", "fewer", "extra", "renamed", "exact-blob", "exact"]

## The fixture directory below the checkout.
export const FIXTURES = "dev/performance/stats_shape"

## The command-line usage of `dev/performance/cli/stats_shape.xsh`.
export const USAGE = """usage: stats_shape.xsh [-h] [--repeats REPEATS] [--xsh XSH] [--xsht XSHT]
                       [--json JSON]
"""

## The help text of `dev/performance/cli/stats_shape.xsh`.
export const HELP = """usage: stats_shape.xsh [-h] [--repeats REPEATS] [--xsh XSH] [--xsht XSHT]
                       [--json JSON]

Compare record shapes against the runtime's stats specialization.

options:
  -h, --help         show this help message and exit
  --repeats REPEATS
  --xsh XSH
  --xsht XSHT
  --json JSON
"""

const FLAGS = [
  m1.Flag(name: "--repeats", kind: "int", append: false, choices: []),
  m1.Flag(name: "--xsh", kind: "str", append: false, choices: []),
  m1.Flag(name: "--xsht", kind: "str", append: false, choices: []),
  m1.Flag(name: "--json", kind: "str", append: false, choices: []),
]

## One run of a fixture: its output, CPU seconds and user cycles, if counted.
export type Sample = {stdout: Str, cpu: Float, cycles: Int?}

## The median, minimum and maximum of some samples.
export type Distribution = {median: Float, min: Float, max: Float}

## One variant's CPU distribution, its cycle distribution when cycles were
## counted, and its ratio to the exact variant's median in the chosen metric.
export type VariantResult = {cpu: Distribution, cycles: Distribution?, ratio: Float}

## The judged comparison: the metric (`cpu` or `cycles`), the verdict
## (`cliff shown` or `no cliff`), the common output and each variant's result.
export type Evaluation = {metric: Str, verdict: Str, output: Str, variants: Map[VariantResult]}

## The parsed options of `dev/performance/cli/stats_shape.xsh`; null products
## default to the checkout's verification binaries.
export type Options = {repeats: Int, xsh: Str?, xsht: Str?, json: Path?}

## The median, minimum and maximum of nonempty `values`.
export pure describe(values: List[Float]) -> Distribution {
  let ordered = m1.sorted_floats(values)
  Distribution(median: m1.median(values), min: ordered[0], max: ordered[-1])
}

## Judges the samples of every variant: each variant needs as many samples as
## the exact one and its output, cycles must be counted for all samples or
## none, and the exact median must be positive.
export proc evaluate(samples: Map[List[Sample]]) [error] -> Result[Evaluation, Error] {
  let names = [name for {key: name} in samples]
  let wanted = VARIANTS |> sort()
  guard names == wanted and ! (samples.get("exact") ?? []).is_empty() else {
    fail "expected samples for every variant"
  }

  let count = samples["exact"].len()
  let oracle = samples["exact"][0].stdout
  for name in VARIANTS {
    let rows = samples[name]
    guard rows.len() == count else { fail f"{name}: unequal sample count" }
    guard rows |> all { .stdout == oracle } else { fail f"{name}: output mismatch" }
  }

  let counted = [row.cycles for name in VARIANTS for row in samples[name]]
  let missing = [value for value in counted if value == null]
  guard missing.is_empty() or missing.len() == counted.len() else { fail "incomplete cycle measurements" }
  let metric = if missing.is_empty() { "cycles" } else { "cpu" }
  var results: Map[VariantResult] = {}
  for name in VARIANTS {
    let rows = samples[name]
    let cycles = if metric == "cycles" { describe([(row.cycles ?? 0).float() for row in rows]) } else { null }
    results[name] = VariantResult(cpu: describe([row.cpu for row in rows]), cycles:, ratio: 0.0)
  }

  let baseline = metric_of(results["exact"], metric)
  guard baseline.median > 0.0 else { fail "baseline must be positive" }
  for name in VARIANTS {
    let result = results[name]
    let ratio = metric_of(result, metric).median / baseline.median
    results[name] = VariantResult(cpu: result.cpu, cycles: result.cycles, ratio:)
  }

  let cliff = COUNTERFACTUALS |> any { |name|
    results[name].ratio > 1.25 and metric_of(results[name], metric).min > baseline.max
  }
  Evaluation(metric:, verdict: if cliff { "cliff shown" } else { "no cliff" }, output: oracle, variants: results)
}

# The distribution of the selected metric.
pure metric_of(result: VariantResult, metric: Str) -> Distribution {
  if metric == "cycles" { result.cycles ?? result.cpu } else { result.cpu }
}

## The finished child's output, error output and CPU seconds; a nonzero exit
## fails with the Python message `ARGV: exit N` and its error output.
export type Finished = {stdout: Str, stderr: Str, cpu: Float}

## Runs `argv` in `root` with fresh-source preparation and measures its CPU.
export proc command(argv: List[Str], root: Path, scratch: Path) [fs, time, process, error] -> Result[Finished, Error] {
  let done = m1.measured(argv, root, scratch)?
  guard done.status == 0 else { fail f"{m1.argv_text(argv)}: exit {done.status}\n{done.stderr}" }
  Finished(stdout: done.stdout, stderr: done.stderr, cpu: done.cpu)
}

## Runs one fixture with `xsh`; any error output fails the measurement.
export proc measure(xsh: Str, script: Path, root: Path, scratch: Path) [fs, time, process, error] -> Result[Sample, Error] {
  let done = command([xsh, f"{script}"], root, scratch)?
  guard done.stderr == "" else { fail f"{script}: unexpected stderr: {done.stderr}" }
  Sample(done.stdout, done.cpu, null)
}

## Checks every variant once under `xsht runtime-stats` for the common output
## and a zero status, then runs `repeats` interleaved rounds with `xsh`,
## reversing the order on odd rounds, and judges the samples. Scratch files
## live below the checkout's `.work/tmp`.
export proc run_comparison(root: Path, xsh: Str, xsht: Str, repeats: Int) [fs, time, process, error] -> Result[Evaluation, Error] {
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let temp = fs.tempdir_in(scratch)?
  let directory = temp.host_path()?
  let report = fp"{directory}/runtime.json"
  var oracle: Str? = null
  for name in VARIANTS {
    let fixture = fp"{root}/{FIXTURES}/{name}.xsh"
    let done = command([xsht, "runtime-stats", "--json", f"{report}", f"{fixture}"], root, directory)?
    oracle = oracle ?? done.stdout
    let status = json.decode(report.read_text()?)?.require(Map[Any])?.get("status") ?? null
    if done.stdout != oracle or status != 0 {
      fail f"{name}: runtime-stats output mismatch or failure"
    }
  }

  var samples: Map[List[Sample]] = {name: [] for name in VARIANTS}
  for index in range(repeats) {
    let order = if index % 2 == 0 { VARIANTS } else { REVERSED }
    for name in order {
      let sample = measure(xsh, fp"{root}/{FIXTURES}/{name}.xsh", root, directory)?
      guard sample.stdout == oracle else { fail f"{name}: output mismatch with runtime-stats" }
      samples[name] = samples[name] + [sample]
    }
  }

  evaluate(samples)
}

## The report's lines: the header, one line per variant and the verdict.
export pure report_lines(result: Evaluation, repeats: Int) -> List[Str] {
  var lines = [f"{repeats} interleaved runs; output: {result.output.trim()}"]
  for name in VARIANTS {
    let row = result.variants[name]
    var line = f"{name}: CPU seconds {row.cpu.median.format(precision: 6)} "
      + f"[{row.cpu.min.format(precision: 6)}, {row.cpu.max.format(precision: 6)}]"
    if row.cycles != null {
      let cycles = row.cycles
      line += f"; cycles:u {cycles.median.format(precision: 0)} [{cycles.min.format(precision: 0)}, {cycles.max.format(precision: 0)}]"
    }

    lines += [line + f"; {result.metric} ratio {row.ratio.format(precision: 3)}x"]
  }

  [@lines, f"verdict: {result.verdict} ({result.metric})"]
}

## The JSON value that `--json` writes. Like Python's, a variant without
## cycle counts has no `cycles` key.
export pure json_value(result: Evaluation) -> Any {
  var variants: Map[Any] = {}
  for {key: name, value: row} in result.variants {
    var entry: Map[Any] = {}
    entry["cpu"] = row.cpu
    entry["ratio"] = row.ratio
    if row.cycles != null {
      entry["cycles"] = row.cycles
    }

    variants[name] = entry
  }

  var object: Map[Any] = {}
  object["metric"] = result.metric
  object["verdict"] = result.verdict
  object["output"] = result.output
  object["variants"] = variants
  object
}

## Parses the command line of `dev/performance/cli/stats_shape.xsh`.
export proc parse_args(argv: List[Str]) [error] -> Result[Options, Error] {
  let values = m1.parse_flags(FLAGS, [], argv)?
  let repeats = m1.int_value(values, "--repeats", 7)
  guard repeats >= 1 else { return Err(m1.UsageError.Invalid("--repeats must be positive")) }
  let report = m1.last_value(values, "--json")
  Options(
    repeats:,
    xsh: m1.last_value(values, "--xsh"),
    xsht: m1.last_value(values, "--xsht"),
    json: if report == null { null } else { fp"{report}" },
  )
}
