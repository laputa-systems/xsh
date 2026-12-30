##! Complexity regression suite: collection mutation, aliasing, iteration and
##! type-validation caches.
##!
##! Each case runs the same operations at two collection sizes, several
##! allocation layouts and two amounts of work, then compares the marginal
##! cost of the extra work: it must stay proportional to the work, not to the
##! collection. Allocation traffic is deterministic and checked exactly; CPU
##! time is checked with a wide bound and the least disturbed of repeated runs.
##!
##!     xsh dev/perf/complexity.xsh -- [--xsht PATH] [--case NAME] [--verbose]
##!
##! Exit 0 when every case scales, 1 when a case grows with the collection.

type ExecutionStats = {alloc_bytes: Int, alloc_count: Int}
type CpuStats = {execution_exclusive: Int}
type Report = {execution: ExecutionStats, cpu_time_ns: CpuStats}

# One case: a fixture source, the two collection sizes and the two work
## levels whose difference is the marginal cost of the work.
export type Case = {
  name: Str,
  source: Str,
  small: Int,
  large: Int,
  work_low: Int,
  work_high: Int,
  seeds: List[Int],
  repeat: Int,
  bytes_factor: Int,
  count_factor: Int,
  cpu_factor: Int,
  cpu_slack_ns: Int,
}

## A command line that this tool refuses.
export error Usage = Refused

type Cost = {bytes: Int, count: Int, cpu: Int, output: Str}
type Options = {xsht: Str, only: Str, verbose: Bool}

type CaseResult = {name: Str, passed: Bool, detail: Str}

const MS = 1000000

const PAD = r"""  var pad: List[List[Int]] = []
  for i in range((seed * 37) % 64) {
    pad = pad.push([j + i for j in range(1 + (i * 7 + seed) % 13)])
  }
"""

# Collection mutation: indexed writes into a local scalar list.
const INDEXED_WRITE = r"""proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var xs: List[Int] = [i for i in range(size)]
  for i in range(work) {
    xs[i % size] = i
  }
  print f"{size} {work} {xs[0] + xs[work % size] + pad.len()}"
}
main()
"""

# Collection mutation: field writes into a shared record list.
const SHARED_FIELD_WRITE = r"""type Row = {at: Int, x: Int}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var rows: List[Row] = [{at: i, x: 0} for i in range(size)]
  for i in range(work) {
    rows[i % size].x = i
  }
  print f"{size} {work} {rows[0].x + rows[work % size].x + pad.len()}"
}
main()
"""

# Collection mutation and type-validation cache: a nested field write into a
# shared record list, followed by a typed call that checks the whole list.
const CHECKED_WRITE = r"""type Inner = {x: Int}
type Row = {at: Int, inner: Inner}

pure touch(rows: List[Row]) -> Int {
  rows.len()
}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var rows: List[Row] = [{at: i, inner: {x: 0}} for i in range(size)]
  var total = 0
  for i in range(work) {
    let at = i % size
    rows[at].inner = {x: i}
    total += touch(rows)
  }
  print f"{size} {work} {rows[0].inner.x + rows[work % size].inner.x + total + pad.len()}"
}
main()
"""

# Collection mutation and extension cache: append to a list a typed call has
# accepted, calling the check again after every append.
const APPEND_CHECKED = r"""type Row = {at: Int, x: Int}

pure touch(rows: List[Row]) -> Int {
  rows.len()
}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var rows: List[Row] = [{at: i, x: 0} for i in range(size)]
  var total = touch(rows)
  for i in range(work) {
    rows = rows.push({at: i, x: i})
    total += touch(rows)
  }
  print f"{size} {work} {rows[size - 1].x + rows[size].x + total + pad.len()}"
}
main()
"""

# Collection mutation: inserts into a map that already holds many keys.
const MAP_INSERT = r"""proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var table: Map[Int, Int] = {[i]: i for i in range(size)}
  for i in range(work) {
    table[size + i] = i
  }
  print f"{size} {work} {table[size] + table[size + work - 1] + pad.len()}"
}
main()
"""

# Aliasing and copy-on-write: writes after a snapshot has been taken. The
# first write copies once; the marginal writes stay in place.
const ALIAS_WRITE = r"""type Row = {at: Int, x: Int}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  var rows: List[Row] = [{at: i, x: 0} for i in range(size)]
  let snapshot = rows
  for i in range(work) {
    rows[i % size].x = i
  }
  print f"{size} {work} {rows[0].x + snapshot[0].x + rows[work % size].x + pad.len()}"
}
main()
"""

# Iteration: a counted `for index, row in rows` pass over a shared list; the
# marginal cost of a pass is one scan with no allocation per item.
const FOR_INDEX_PASS = r"""type Row = {at: Int, x: Int}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  let rows: List[Row] = [{at: i, x: i} for i in range(size)]
  var total = 0
  for pass in range(work) {
    for index, row in rows {
      total += index + row.x
    }
  }
  print f"{size} {work} {total % 1000000 + pad.len()}"
}
main()
"""

# Type-validation cache on reads: the same typed call repeated over an
# unchanged shared record list.
const CHECK_READ = r"""type Row = {at: Int, x: Int}

pure touch(rows: List[Row]) -> Int {
  rows.len()
}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  let rows: List[Row] = [{at: i, x: i} for i in range(size)]
  var total = 0
  for i in range(work) {
    total += touch(rows)
  }
  print f"{size} {work} {total % 1000000 + pad.len()}"
}
main()
"""

# Type-validation cache on entries: the same typed call repeated over an
# unchanged map.
const CHECK_MAP_READ = r"""pure count(table: Map[Int, Int]) -> Int {
  table.len()
}

proc main() [env, error, io] {
  let size = env.int("XSH_COMPLEXITY_SIZE", 2000)?
  let work = env.int("XSH_COMPLEXITY_WORK", 0)?
  let seed = env.int("XSH_COMPLEXITY_SEED", 0)?
""" + PAD + r"""  let table: Map[Int, Int] = {[i]: i for i in range(size)}
  var total = 0
  for i in range(work) {
    total += count(table)
  }
  print f"{size} {work} {total % 1000000 + pad.len()}"
}
main()
"""

# The case table. `cpu_factor` bounds how much the larger collection may cost
# per unit of work over the smaller one: 4 for O(1)-per-operation shapes and
## the size ratio times one and a half for a full scan.
export const CASES: List[Case] = [
  Case(name: "list-indexed-write", source: INDEXED_WRITE, small: 2000, large: 16000, work_low: 50, work_high: 250, seeds: [0], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "shared-list-field-write", source: SHARED_FIELD_WRITE, small: 2000, large: 32000, work_low: 50, work_high: 250, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "shared-list-checked-write", source: CHECKED_WRITE, small: 2000, large: 32000, work_low: 50, work_high: 250, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "list-append-checked", source: APPEND_CHECKED, small: 2000, large: 16000, work_low: 25, work_high: 125, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "map-insert", source: MAP_INSERT, small: 2000, large: 16000, work_low: 50, work_high: 250, seeds: [1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "alias-write-after-snapshot", source: ALIAS_WRITE, small: 2000, large: 32000, work_low: 50, work_high: 250, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "for-index-pass", source: FOR_INDEX_PASS, small: 2000, large: 16000, work_low: 1, work_high: 5, seeds: [0, 1, 2], repeat: 1, bytes_factor: 12, count_factor: 3, cpu_factor: 12, cpu_slack_ns: 40 * MS),
  Case(name: "check-read-shared-list", source: CHECK_READ, small: 2000, large: 32000, work_low: 50, work_high: 250, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
  Case(name: "check-read-map", source: CHECK_MAP_READ, small: 2000, large: 16000, work_low: 50, work_high: 250, seeds: [0, 1], repeat: 1, bytes_factor: 3, count_factor: 3, cpu_factor: 4, cpu_slack_ns: 40 * MS),
]

# Parses `--xsht PATH`, `--case NAME` and `--verbose`.
pure parse_options(argv: List[Str]) -> Result[Options, Error] {
  var xsht = "xsht"
  var only = ""
  var verbose = false
  var position = 0
  while position < argv.len() {
    let word = argv[position]
    position += 1
    if word == "--xsht" or word == "--case" {
      if position >= argv.len() { return Err(Usage.Refused(f"argument {word}: expected one value")) }
      let value = argv[position]
      position += 1
      if word == "--xsht" { xsht = value } else { only = value }
    } else if word == "--verbose" {
      verbose = true
    } else {
      return Err(Usage.Refused(f"unrecognized argument: {word}"))
    }
  }
  Ok(Options(xsht:, only:, verbose:))
}

# One measurement: the report of a single run of the fixture.
proc measure(xsht: Str, script: Path, report: Path, size: Int, work: Int, seed: Int) [fs, process, env, error] -> Result[Cost] {
  let output = env ({
    XSH_PREPARED_CACHE: "off",
    XSH_COMPLEXITY_SIZE: f"{size}",
    XSH_COMPLEXITY_WORK: f"{work}",
    XSH_COMPLEXITY_SEED: f"{seed}",
  }) {
    run.capture --text $xsht runtime-stats --json $report $script
  }
  assert output.status.exited_with(0), f"{script} size={size} work={work} seed={seed}: {output.stderr}"
  let parsed = json.decode(report.read_text()?)?.require(Report)?
  Ok(Cost(
    bytes: parsed.execution.alloc_bytes,
    count: parsed.execution.alloc_count,
    cpu: parsed.cpu_time_ns.execution_exclusive,
    output: output.stdout,
  ))
}

# The least disturbed of `repeat` runs of one (size, work, seed) point.
proc sample(xsht: Str, script: Path, report: Path, repeat: Int, size: Int, work: Int, seed: Int) [fs, process, env, error] -> Result[Cost] {
  var best = measure(xsht, script, report, size, work, seed)?
  for _ in range(repeat - 1) {
    let next = measure(xsht, script, report, size, work, seed)?
    assert next.output == best.output, f"{script.name()} changed output between identical runs"
    if next.cpu < best.cpu { best = next }
  }
  Ok(best)
}

# The marginal cost of the extra work at one size and seed: the high work
# level minus the low one.
pure nonneg(value: Int) -> Int {
  if value < 0 { 0 } else { value }
}

proc marginal(xsht: Str, script: Path, report: Path, case: Case, size: Int, seed: Int) [fs, process, env, error] -> Result[Cost] {
  let low = sample(xsht, script, report, case.repeat, size, case.work_low, seed)?
  let high = sample(xsht, script, report, case.repeat, size, case.work_high, seed)?
  assert low.output.split(" ")[0] == f"{size}" and low.output.split(" ")[1] == f"{case.work_low}", f"{script}: unexpected output {low.output.trim()}"
  assert high.output.split(" ")[0] == f"{size}" and high.output.split(" ")[1] == f"{case.work_high}", f"{script}: unexpected output {high.output.trim()}"
  Ok(Cost(
    bytes: nonneg(high.bytes - low.bytes),
    count: nonneg(high.count - low.count),
    cpu: nonneg(high.cpu - low.cpu),
    output: high.output,
  ))
}

proc check_case(xsht: Str, root: Path, case: Case, verbose: Bool) [fs, process, env, error] -> Result[CaseResult] {
  let dir = fp"{root}/{case.name}"
  dir.mkdir()
  let script = fp"{dir}/fixture.xsh"
  script.write(case.source)
  let report = fp"{dir}/report.json"
  var small_cpu = 0
  var large_cpu = 0
  var small_bytes = 0
  var large_bytes = 0
  var small_count = 0
  var large_count = 0
  var worst = ""
  var passed = true
  for seed in case.seeds {
    let small = marginal(xsht, script, report, case, case.small, seed)?
    let large = marginal(xsht, script, report, case, case.large, seed)?
    let bytes_ok = large.bytes <= small.bytes * case.bytes_factor
    let count_ok = large.count <= small.count * case.count_factor
    let cpu_ok = large.cpu <= small.cpu * case.cpu_factor + case.cpu_slack_ns
    if !bytes_ok or !count_ok or !cpu_ok {
      passed = false
      worst = f"seed={seed} small=({small.bytes} B/{small.count} ac/{small.cpu / MS} ms) large=({large.bytes} B/{large.count} ac/{large.cpu / MS} ms)"
    }
    if seed == case.seeds[0] or large.cpu * small_cpu > small.cpu * large_cpu {
      small_cpu = small.cpu
      large_cpu = large.cpu
      small_bytes = small.bytes
      large_bytes = large.bytes
      small_count = small.count
      large_count = large.count
    }
    if verbose {
      print f"  {case.name} seed={seed} small_bytes={small.bytes} large_bytes={large.bytes} small_count={small.count} large_count={large.count} small_cpu={small.cpu / MS}ms large_cpu={large.cpu / MS}ms"
    }
  }
  let ratios = f"{case.small}->{case.large} items: bytes {small_bytes}->{large_bytes}, allocs {small_count}->{large_count}, cpu {small_cpu / MS}ms->{large_cpu / MS}ms"
  let detail = if passed { ratios } else { f"{ratios}; FAILED {worst}" }
  Ok(CaseResult(name: case.name, passed:, detail:))
}

proc main(...raw: List[Str]) [fs, process, env, error, io] {
  let options = if let Ok(options) = parse_options(raw) {
    options
  } else {
    print "usage: xsh dev/perf/complexity.xsh -- [--xsht PATH] [--case NAME] [--verbose]"
    exit 2
  }
  let root = fs.tempdir()?
  let root_path = root.host_path()?
  var failed = 0
  var ran = 0
  for case in CASES {
    continue when options.only != "" and case.name != options.only
    ran += 1
    let result = check_case(options.xsht, root_path, case, options.verbose)?
    if !result.passed { failed += 1 }
    let mark = if result.passed { "ok  " } else { "FAIL" }
    print f"{mark} {result.name}: {result.detail}"
  }
  if ran == 0 {
    print f"no case matched {options.only}"
    exit 2
  }
  if failed > 0 {
    print f"complexity: {failed} of {ran} cases grow with the collection"
    exit 1
  }
  print f"complexity: {ran} cases scale with the work, not the collection"
}
