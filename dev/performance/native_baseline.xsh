##! Measure what preparing and running real XSH programs costs, for the native compilation baseline.
##! Every workload also runs as a copy that exits before its first statement, which costs only preparation.
##! `beside` puts that copy next to the entry, which then has to be in a scratch copy of its repository:
##! a copy elsewhere resolves its imports differently, and the cache can decline to store it.
##! A workload with a `source` is a program that the list itself holds.

type Workload = {
  name: Str, directory: Str, module_path: List[Str], entry: Str, arguments: List[Str], stop_before: Str,
  stop_with: Str, status: Int, beside: Bool, source: Str,
}

type Sample = {instructions: Int, cpu_ms: Float, rss_kib: Int}

type Spread = {median: Float, min: Float, max: Float}

type Row = {workload: Str, mode: Str, runs: Int, instructions: Spread, cpu_ms: Spread, rss_kib: Spread}

type Mode = {name: Str, cold: Bool, program: Bool}

const MODES: List[Mode] = [
  {name: "cold", cold: true, program: true}, {name: "warm", cold: false, program: true},
  {name: "cold-prepare", cold: true, program: false}, {name: "warm-prepare", cold: false, program: false},
]

pure expand(text: Str, roots: Map[Str]) -> Str {
  var out = text
  for {key, value} in roots { out = out.replace("$" + key, with: value) }
  out
}

pure expanded(item: Workload, roots: Map[Str]) -> Workload {
  {
    ...item,
    directory: expand(item.directory, roots),
    module_path: [expand(part, roots) for part in item.module_path],
    entry: expand(item.entry, roots),
    arguments: [expand(part, roots) for part in item.arguments],
  }
}

pure spread(values: List[Float]) -> Spread {
  let sorted = values |> sort |> collect
  let middle = sorted.len() / 2
  let median = if sorted.len() % 2 == 1 { sorted[middle] } else { (sorted[middle - 1] + sorted[middle]) / 2.0 }
  Spread(median:, min: sorted[0], max: sorted[-1])
}

proc prepare_only(item: Workload, directory: Path) -> Result[Path, Error] {
  let source = fp"{item.entry}"
  let copy = if item.beside { source.parent() / source.name.replace(".xsh", with: "_stop.xsh") } else { directory / source.name }
  let text = source.read_text()?
  directory.mkdir() unless item.beside
  if item.stop_before == "" {
    copy.write(text)
  } else {
    fail f"{item.name}: {item.stop_before} is not in {source} once" when text.split(item.stop_before).len() != 2
    copy.write(text.replace(item.stop_before, with: f"{item.stop_with}\n{item.stop_before}"))
  }
  copy
}

proc measured(xsh: Path, item: Workload, entry: Path, cache: Path, scratch: Path, status: Int) -> Result[Sample, Error] {
  let counters = scratch / "counters"
  let usage = scratch / "usage"
  let modules = [fp"{item.entry}".parent().display(), @item.module_path].join(":")
  let arguments = item.arguments
  let out = cd (fp"{item.directory}") {
    env ({XSH_PREPARED_CACHE: cache.display(), XSH_MODULE_PATH: modules}) {
      run.capture --text perf stat -x , -o $counters -e "instructions:u,task-clock" -- time -v -o $usage $xsh $entry -- @arguments
    }?
  }?
  let code = out.status.exit_code()?
  fail f"{item.name}: exit {code}, expected {status}: {out.stderr}" when code != status
  var instructions = 0
  var cpu_ms = 0.0
  for line in counters.lines()? {
    let fields = line.split(",")
    continue when fields.len() < 3

    if fields[2].starts_with("instructions") { instructions = fields[0] as Int }
    if fields[2].starts_with("task-clock") { cpu_ms = fields[0] as Float }
  }
  var rss_kib = 0
  for line in usage.lines()? {
    if "Maximum resident set size" in line { rss_kib = line.split(": ")[1].trim() as Int }
  }
  Sample(instructions:, cpu_ms:, rss_kib:)
}

cli main(xsh: Path, workloads: Path, scratch: Path, output: Path, roots: List[Str] = [], only: List[Str] = [], runs: Int = 7) with {
  help: "Measure the workloads of a JSON list. --root NAME=PATH fills in $NAME.",
  parameters: {roots: {form: "--root PLACE"}, only: {form: "--only WORKLOAD"}},
} {
  scratch.mkdir()
  var places: Map[Str] = {scratch: scratch.display(), here: workloads.parent().display()}
  for root in roots {
    let cut = root.split("=", maxsplit: 1)
    fail f"--root needs NAME=PATH, not {root}" when cut.len() != 2
    places[cut[0]] = cut[1]
  }
  let items = [
    expanded(item, places)
    for item in json.read(workloads)?.require(List[Workload])?
    if only.is_empty() or item.name in only
  ]

  for item in items {
    let own = item.source != "" or item.name == "empty"
    fp"{item.entry}".write(item.source) when own
  }

  var samples: Map[List[Sample]] = {}
  var copies: Map[Path] = {}
  tempdir work {
    for item in items {
      let copy = prepare_only(item, work / item.name)?
      copies[item.name] = copy
      for program in [true, false] {
        let cache = work / f"{item.name}-{program}"
        cache.mkdir()
        cache.chmod(0o700)
        for _ in range(2) {
          let entry = if program { fp"{item.entry}" } else { copy }
          let _ = measured(xsh, item, entry, cache, work, if program { item.status } else { 0 })?
        }
      }
    }
    for round in range(runs) {
      for item in items {
        for mode in MODES {
          let entry = if mode.program { fp"{item.entry}" } else { copies.get(item.name)? }
          let status = if mode.program { item.status } else { 0 }
          let key = f"{item.name} {mode.name}"
          let sample = if mode.cold {
            let cache = work / f"cold-{round}-{item.name}-{mode.program}"
            cache.mkdir()
            cache.chmod(0o700)
            measured(xsh, item, entry, cache, work, status)?
          } else {
            measured(xsh, item, entry, work / f"{item.name}-{mode.program}", work, status)?
          }
          samples[key] = [@samples.get(key) ?? [], sample]
        }
      }
      eprint f"round {round + 1} of {runs}, load {p"/proc/loadavg".read_text()?.trim()}"
    }
  }?

  let rows: List[Row] = collect {
    for item in items {
      for mode in MODES {
        let taken = samples.get(f"{item.name} {mode.name}")?
        yield Row(
          workload: item.name, mode: mode.name, runs:, instructions: spread([sample.instructions.float() for sample in taken]),
          cpu_ms: spread([sample.cpu_ms for sample in taken]), rss_kib: spread([sample.rss_kib.float() for sample in taken]),
        )
      }
    }
  }
  output.write(json.encode(rows)? + "\n")
  print "| Workload | Mode | Instructions, millions | min to max | CPU ms | min to max | Peak RSS MiB |"
  print "| --- | --- | ---: | ---: | ---: | ---: | ---: |"
  for row in rows {
    let {instructions, cpu_ms, rss_kib} = row
    print f"| {row.workload} | {row.mode} | {(instructions.median / 1.0e6).format(precision: 1)} | {(instructions.min / 1.0e6).format(precision: 1)} to {(instructions.max / 1.0e6).format(precision: 1)} | {cpu_ms.median.format(precision: 1)} | {cpu_ms.min.format(precision: 1)} to {cpu_ms.max.format(precision: 1)} | {(rss_kib.median / 1024.0).format(precision: 0)} |"
  }
}
