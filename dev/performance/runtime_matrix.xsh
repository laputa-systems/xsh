##! Times the runtime workloads of the selective LTO comparison for several
##! builds of the same XSH source, interleaved round by round:
##!
##!     xsh dev/performance/runtime_matrix.xsh -- --products DIR --arm ARM... \
##!         --laputa LAPUTA --stuff STUFF --buildlib BUILDLIB --json OUT [--rounds N]
##!
##! `DIR/ARM` holds each arm's `xsh` and `xsht`, as `build_matrix.xsh` leaves
##! them. Every round runs every workload once per arm, rotating the arm order.
##! A workload fails the run on a nonzero status or when its standard output
##! differs from the first arm's. Each sample is the CPU time (user plus system)
##! of the workload's process tree; the summary gives each arm's median and the
##! median, minimum and maximum of its per-round ratio to the first arm.
##!
##! LAPUTA and STUFF must be clean clones: the workloads read them and write
##! only below `--work`-style scratch under the products directory.

use performance.cli_options as options
use performance.measure

type Workload = {name: Str, argv: List[Str], cwd: Path, overlay: Map[Str]}

type Row = {workload: Str, arm: Str, round: Int, cpu_ns: Int, wall_ns: Int, load: Float}

type Summary = {workload: Str, arm: Str, median_cpu_s: Float, ratio_median: Float, ratio_min: Float, ratio_max: Float}

const workload_timeout = 30m

proc load_average() -> Result[Float, Error] {
  Ok(p"/proc/loadavg".read_text()?.split(" ")[0] as Float)
}

pure workloads(bin: Path, source: Path, laputa: Path, stuff: Path, buildlib: Path, home: Path, scratch: Path) -> List[Workload] {
  let xsh = (bin / "xsh").display()
  let xsht = (bin / "xsht").display()
  let laputa_env: Map[Str] = {XSH_ROOT: source.display(), XSH_MODULE_PATH: f"{laputa}:{source}/core", XSH_PM_REPO: "", TMPDIR: scratch.display()}
  let fleet_env: Map[Str] = {
    HOME: home.display(),
    XDG_CACHE_HOME: f"{home}/.cache",
    XDG_STATE_HOME: f"{home}/.state",
    REPOMOD_CATALOG: f"{stuff}/fleet/catalog.toml",
    TMPDIR: scratch.display(),
  }
  [
    Workload(name: "laputa-catalog", argv: [xsh, "bench/catalog.xsh"], cwd: laputa, overlay: laputa_env),
    Workload(name: "laputa-pm-check", argv: [xsht, "check", "pm"], cwd: laputa, overlay: laputa_env),
    Workload(name: "laputa-pm-plan", argv: [xsht, "test", "-j", "1", "tests/pm/pm_make.xsh"], cwd: laputa, overlay: laputa_env),
    Workload(name: "buildlib-plan", argv: [xsh, "fleet/tasks.xsh", "--", "plan", "lint", "--json"], cwd: stuff,
      overlay: {XSH_MODULE_PATH: f"{buildlib}/src/buildlib/xsh", TMPDIR: scratch.display()}),
    Workload(name: "repomod-validate", argv: [xsh, "xsh/fleet/cli.xsh", "validate", "--json"], cwd: stuff, overlay: fleet_env),
    Workload(name: "repomod-ready", argv: [xsh, "xsh/fleet/cli.xsh", "ready", "--freshness", "offline", "--json"], cwd: stuff, overlay: fleet_env),
    Workload(name: "core-bench", argv: [xsh, "dev/performance/cli/core_bench.xsh", "--", "--xsh", xsh, "--repeats", "1"], cwd: source,
      overlay: {TMPDIR: scratch.display()}),
  ]
}

pure rotated(names: List[Str], round: Int) -> List[Str] {
  let shift = round % names.len()
  [@names[shift..], @names[..shift]]
}

pure ratio_summary(rows: List[Row], workload: Str, arm: Str, baseline: Str) -> Result[Summary, Error] {
  let mine = [row for row in rows if row.workload == workload and row.arm == arm]
  let base = [row for row in rows if row.workload == workload and row.arm == baseline]
  let ratios: List[Int] = collect {
    for row in mine {
      for other in base {
        yield row.cpu_ns * 1000000 / other.cpu_ns when other.round == row.round
      }
    }
  }
  let spread = measure.describe(ratios)?
  Ok(Summary(
    workload:,
    arm:,
    median_cpu_s: measure.median([row.cpu_ns for row in mine])? / 1000000000.0,
    ratio_median: spread.median / 1000000.0,
    ratio_min: spread.min / 1000000.0,
    ratio_max: spread.max / 1000000.0,
  ))
}

proc main(...argv: List[Str]) [fs, process, env, time, io, error] {
  let specification = [
    options.single("--products", required: true),
    options.Option(name: "--arm", kind: .Repeated, choices: [], integer: false, required: true),
    options.single("--laputa", required: true),
    options.single("--stuff", required: true),
    options.single("--buildlib", required: true),
    options.single("--json", required: true),
    options.integer("--rounds"),
    options.choice("--workload", ["laputa-catalog", "laputa-pm-check", "laputa-pm-plan", "buildlib-plan", "repomod-validate", "repomod-ready", "core-bench"], kind: .Repeated),
  ]
  let values = options.parse(specification, argv) ?? {}
  guard "--products" in values.keys() and "--json" in values.keys() else {
    eprint "usage: runtime_matrix.xsh --products DIR --arm ARM... --laputa DIR --stuff DIR --buildlib DIR --json OUT [--rounds N] [--workload NAME]..."
    exit 2
  }
  let arms_given: List[Str] = values.get("--arm") ?? []
  let named: List[Str] = values.get("--workload") ?? []
  let rounds = options.integer_value(options.last(values, "--rounds") ?? "5") ?? 5
  let products = path.absolute(options.normalized(options.last(values, "--products") ?? ""))?
  let laputa = path.absolute(options.normalized(options.last(values, "--laputa") ?? ""))?
  let stuff = path.absolute(options.normalized(options.last(values, "--stuff") ?? ""))?
  let buildlib = path.absolute(options.normalized(options.last(values, "--buildlib") ?? ""))?
  let out = path.absolute(options.normalized(options.last(values, "--json") ?? ""))?
  let source = process.script_path()?.resolve()?.parent().parent().parent()
  let scratch = products / "runtime-tmp"
  let home = products / "runtime-home"
  scratch.mkdir(parents: true)?
  home.mkdir(parents: true)?
  var rows: List[Row] = []
  var expected: Map[Str] = {}
  for round in range(rounds) {
    for arm in rotated(arms_given, round) {
      for workload in workloads(products / arm, source, laputa, stuff, buildlib, home, scratch) {
        continue when !named.is_empty() and workload.name not in named
        let load = load_average()?
        let done = measure.launch(workload.argv, workload.cwd, workload.overlay, [], workload_timeout, scratch)?
        if done.status != 0 {
          eprint (done.stderr.utf8() ?? "(stderr is not text)")
          fail f"{workload.name} exited {done.status} for arm {arm}"
        }
        let digest = hash.sha256(done.stdout).hex()
        if workload.name != "core-bench" {
          if let Ok(first) = expected.get(workload.name) {
            fail f"{workload.name} output for arm {arm} differs from arm {arms_given[0]}" when first != digest
          } else {
            expected[workload.name] = digest
          }
        }
        let row = Row(workload: workload.name, arm:, round:, cpu_ns: done.user_ns + done.system_ns, wall_ns: done.wall_ns, load:)
        print (json.encode(row)?)
        rows += [row]
      }
    }
  }
  let names = [@expected.keys(), "core-bench"]
  let summaries: List[Summary] = collect {
    for name in names {
      continue when !named.is_empty() and name not in named
      for arm in arms_given {
        yield ratio_summary(rows, name, arm, arms_given[0])?
      }
    }
  }
  measure.write_json(out, {rows: rows, summaries: summaries})?
  for row in summaries {
    print f"{row.workload} {row.arm}: CPU {row.median_cpu_s.format(precision: 3)} s, ratio {row.ratio_median.format(precision: 4)} [{row.ratio_min.format(precision: 4)}, {row.ratio_max.format(precision: 4)}]"
  }
}
