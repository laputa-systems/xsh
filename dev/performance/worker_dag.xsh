##! Runs a 16-task graph whose every executed task is a fresh XSH worker
##! process, and checks each run against an independent model.
##!
##! The graph has leaves `L0`-`L7`, pairs `P0`-`P3` over two leaves each,
##! quarters `Q0` and `Q1`, a final `F` and an independent `I`. The driver
##! `worker_dag/driver.xsh` schedules it; each worker imports a generated
##! closure of 34 modules. Each row runs at jobs 1 and 4, under the cache state
##! it names, which the cache directory (and the runtime receipts, when the
##! executable writes them) must prove. Two untimed controls run concurrent
##! misses behind a barrier (under `strace`) and a failed leaf.
##!
##!     xsh dev/performance/worker_dag.xsh -- [--xsh PATH] [--row NAME]... \
##!         [--repeats N] [--part rows|controls|all] [--perf] [--json PATH]
##!
##! The generator's constants and leaf inputs were drawn by Python's
##! `random.Random(48)` in the former `worker_dag.py`; they are frozen below.
##! Without `perf` installed, `--perf` records `instructions` as null and says
##! so on standard error. Peak RSS of a process tree is not observable from XSH
##! (XSH-440), so `max_rss_kib` is null.

use performance.cache_receipts
use performance.measure

## The item modulus.
export const MOD = 1000003

const ITEMS = 8
const FUNCTIONS = 6
const LEAVES = 8
const MIDS = 16
const TOPS = 8
const SALTS: Map[Int] = {A: 11, B: 13}

## Every task, in graph order.
export const TASKS = ["L0", "L1", "L2", "L3", "L4", "L5", "L6", "L7", "P0", "P1", "P2", "P3", "Q0", "Q1", "F", "I"]

## The inputs of each task.
export const DEPS: Map[List[Str]] = {
  L0: [],
  L1: [],
  L2: [],
  L3: [],
  L4: [],
  L5: [],
  L6: [],
  L7: [],
  I: [],
  P0: ["L0", "L1"],
  P1: ["L2", "L3"],
  P2: ["L4", "L5"],
  P3: ["L6", "L7"],
  Q0: ["P0", "P1"],
  Q1: ["P2", "P3"],
  F: ["Q0", "Q1"],
}

const MIXED_MISSING = ["L0", "P0", "Q0", "F"]
const IMAGE_SUFFIX = ".xshprep"
const MANIFEST_SUFFIX = ".manifest.xshprep"
const PROOF_TAG = ".proof-"
const RECEIPT_ENV = "XSH_PREPARED_CACHE_RECEIPT"
# A completed rename onto a prepared entry in `strace -f` output.
const PUBLISH = rx"^(\d+) +rename\w*\(.*\x22([^\x22/]+\.xshprep)\x22(?:, \w+)?\) += 0$"

# The (multiplier, addend) pairs of each module's six functions: leaves,
# then intermediates, then tops, as `random.Random(48)` drew them
# (`rng.randrange(3, 9973), rng.randrange(1, 104729)`, six per module).
const CONSTANTS = [
  [[8984, 41348], [2163, 72995], [8764, 39617], [8282, 25260], [7144, 21711], [2536, 86163]],
  [[1764, 64630], [3614, 28581], [8385, 72950], [8335, 20306], [7732, 28457], [460, 9610]],
  [[6946, 8324], [2173, 65391], [2674, 16888], [930, 91508], [8983, 38241], [5558, 91580]],
  [[5536, 12432], [3911, 35641], [4344, 84943], [241, 74861], [4638, 82751], [2267, 46189]],
  [[7170, 23019], [3279, 52659], [9965, 36341], [438, 48018], [1601, 37883], [9384, 38192]],
  [[9666, 65137], [1910, 102061], [1888, 29591], [2409, 43250], [7731, 70121], [5233, 102505]],
  [[7054, 14561], [171, 102444], [6023, 55353], [6881, 41488], [15, 76320], [6646, 61590]],
  [[7012, 79252], [4242, 20327], [6044, 25267], [7649, 73960], [3655, 82977], [9362, 21566]],
  [[3658, 20337], [2603, 36320], [9520, 96082], [7126, 74594], [8649, 72046], [6421, 75547]],
  [[7040, 100553], [206, 59568], [8678, 38415], [681, 83384], [1552, 3536], [456, 97187]],
  [[50, 89362], [5505, 48200], [1494, 84959], [9847, 58781], [8361, 57530], [1585, 59043]],
  [[9581, 11288], [7912, 20934], [3554, 101938], [1186, 89274], [9891, 92831], [3243, 31812]],
  [[5779, 4187], [6471, 70551], [6975, 4745], [4460, 80555], [329, 98185], [5151, 52061]],
  [[6916, 11287], [3782, 60809], [5218, 100733], [2044, 85414], [791, 9158], [3152, 17189]],
  [[3444, 76421], [1738, 17774], [3896, 34518], [5275, 25441], [2161, 74087], [6915, 101823]],
  [[734, 9521], [9240, 77436], [1426, 51008], [8319, 1443], [4560, 82453], [2494, 16067]],
  [[2082, 11995], [1575, 99656], [6217, 70478], [8224, 59665], [9409, 88823], [5405, 61248]],
  [[6542, 86559], [4950, 103675], [4792, 62924], [3099, 16730], [248, 86257], [7493, 54306]],
  [[3613, 76113], [5084, 15777], [3259, 4590], [3026, 52792], [1559, 44021], [6634, 4915]],
  [[5884, 70062], [2696, 28261], [5606, 71997], [2400, 68852], [9107, 25217], [671, 6225]],
  [[7192, 18996], [8194, 49012], [1726, 6918], [3706, 2610], [1068, 7772], [2448, 28808]],
  [[6340, 12830], [668, 58733], [8149, 94093], [2750, 15054], [1750, 88376], [4986, 10112]],
  [[9004, 28950], [6869, 33298], [5665, 89374], [1194, 75347], [9187, 33685], [2914, 30914]],
  [[5383, 54366], [6620, 77709], [8895, 70719], [5497, 46848], [5655, 27246], [2691, 100595]],
  [[7981, 65642], [1406, 104623], [3708, 98096], [9830, 23037], [5067, 55766], [1252, 31654]],
  [[4104, 73784], [7840, 56053], [8563, 33556], [7521, 10526], [6651, 14465], [4964, 78347]],
  [[4488, 8178], [6235, 94240], [5786, 53892], [2907, 35213], [5253, 89097], [2936, 103370]],
  [[8953, 50697], [1156, 95179], [978, 71677], [40, 13455], [5460, 54372], [8341, 20220]],
  [[3852, 40318], [4838, 54353], [2587, 37618], [2872, 41022], [5623, 62341], [1147, 57113]],
  [[705, 78368], [3917, 70790], [156, 61408], [5634, 71159], [9846, 80872], [4646, 91920]],
  [[6915, 95962], [5677, 48749], [2635, 70740], [1021, 59773], [7115, 76893], [3821, 52167]],
  [[1526, 5167], [7643, 17309], [4893, 29295], [3496, 3313], [6261, 37067], [6792, 9009]],
]

# The items of each task that has no inputs, as `random.Random(f"48:{task}")`
# drew them (`rng.randrange(MOD)`, eight per task).
const INPUTS: Map[List[Int]] = {
  L0: [374681, 296935, 24052, 980351, 362854, 680852, 843201, 684515],
  L1: [651997, 426544, 223277, 542537, 758199, 560318, 93048, 206351],
  L2: [996433, 162916, 133598, 719885, 226689, 792390, 900419, 264932],
  L3: [227383, 699326, 290439, 582321, 478154, 364520, 904435, 773418],
  L4: [190779, 332911, 639432, 480669, 925710, 370924, 1279, 222501],
  L5: [956753, 840039, 708249, 968441, 67514, 425924, 689006, 154719],
  L6: [272432, 616898, 265014, 65584, 728472, 42516, 553447, 480831],
  L7: [899166, 39228, 645215, 309644, 313923, 967644, 81396, 608720],
  I: [653619, 163658, 418386, 20609, 334778, 54322, 39505, 669019],
}

## One generated closure module.
export type ClosureModule = {name: Str, imports: List[Str], constants: List[List[Int]], weight: Int}

## A row: its cache state at launch, the tasks whose outputs are current before
## timing, and whether an import is edited after priming.
export type Row = {name: Str, cache: Str, current: List[Str], edit: Bool}

## One launch the driver reports.
export type LaunchRecord = {task: Str, spawned: Int, reaped: Int, status: Int}

## The driver's summary on standard output.
export type Summary = {launches: List[LaunchRecord], current: List[Str], failed: List[Str], blocked: List[Str]}

## The interval a worker measured inside itself.
export type Trace = {task: Str, start: Int, end: Int}

## A completed driver run as the checks see it.
export type Observed = {
  status: Int,
  stderr: Str,
  summary: Summary,
  outputs: Map[Bytes],
  receipts: Map[Bytes],
  traces: Map[Trace],
}

## The expected output and receipt bytes of every task under one closure
## version.
export type Oracle = {version: Str, outputs: Map[Bytes], receipts: Map[Bytes]}

## The largest number of live workers by driver intervals and by worker
## intervals.
export type Peaks = {launched_peak: Int, running_peak: Int}

## The cache entry and store outcome one process reports.
export type RuntimeEntry = {lookup: Str, store: Str}

## One line of the prepared-cache runtime receipt (XSH-238).
export type RuntimeReceipt = {receipt: Str, version: Int, policy: Str, entry: RuntimeEntry, preparations: List[RuntimeEntry]? = null}

type RuntimeReceiptHeader = {receipt: Str, version: Int, policy: Str, entry: RuntimeEntry}

## The per-process runtime receipts of a sample, counted by outcome.
export type ReceiptSummary = {processes: Int, entries: Map[Int]}

## The cache state a sample proved.
export type Evidence = {
  state: Str,
  images_before: Int,
  images_added: List[Str],
  bytes_after: Int,
  entries_after: List[Str],
  runtime_receipt: ReceiptSummary?,
  evidence: Str,
}

## One finished driver launch. `max_rss_kib` is null: XSH does not report the
## peak RSS of a process tree (XSH-440). `instructions` is null unless `perf`
## counted it.
export type DriverLaunch = {
  status: Int,
  stdout: Str,
  stderr: Str,
  wall: Float,
  cpu: Float,
  max_rss_kib: Int?,
  instructions: Int?,
  stray: List[Int],
  receipts: List[RuntimeReceipt]?,
}

## One timed sample of a row at one job count.
export type Sample = {
  row: Str,
  jobs: Int,
  workers: Int,
  wall: Float,
  cpu: Float,
  max_rss_kib: Int?,
  instructions: Int?,
  cache: Evidence,
  launched_peak: Int,
  running_peak: Int,
}

## The barrier control's result.
export type BarrierResult = {
  control: Str,
  concurrent_misses: Int,
  publishers: Map[Int],
  cache: Evidence,
  launched_peak: Int,
  running_peak: Int,
}

## The failed-leaf control's result.
export type FailedLeafResult = {control: Str, failed: Str, blocked: List[Str], completed: List[Str]}

# The paths of one prepared sample.
type Paths = {program: Path, work: Path, xdg: Path, cache: Path}

type Options = {xsh: Str, row: List[Str], repeats: Int, part: Str, perf: Bool, json: Str}

## The six rows, in run order.
export pure rows() -> List[Row] {
  [
    Row(name: "source-preparation", cache: "off", current: [], edit: false),
    Row(name: "empty-shared-cache", cache: "empty", current: [], edit: false),
    Row(name: "prepared-hit", cache: "primed", current: [], edit: false),
    Row(name: "application-hit", cache: "primed", current: TASKS, edit: false),
    Row(
      name: "mixed-application",
      cache: "primed",
      current: [
        task
        for task in TASKS
        if task not in MIXED_MISSING
      ],
      edit: false,
    ),
    Row(name: "edited-import", cache: "primed", current: [], edit: true),
  ]
}

## The row with this name.
export pure row_named(name: Str) -> Result[Row, Error] {
  for row in rows() {
    return Ok(row) when row.name == name
  }

  fail f"unknown row {name}"
}

## The tasks a row launches: every task whose output is not current.
export pure launched(row: Row) -> List[Str] {
  [task for task in TASKS if task not in row.current]
}

## The closure version a row's outputs name.
export pure row_version(row: Row) -> Str {
  if row.edit { "B" } else { "A" }
}

## The 32 generated modules: eight leaves, sixteen intermediates over two
## leaves and eight tops over two intermediates.
export pure closure_modules() -> List[ClosureModule] {
  let leaves = [
    ClosureModule(name: f"leaf{k}", imports: [], constants: CONSTANTS[k], weight: k % 5 + 1)
    for k in range(LEAVES)
  ]
  let mids = [
    ClosureModule(
      name: f"mid{m}",
      imports: [f"leaf{m % LEAVES}", f"leaf{(m * 3 + 1) % LEAVES}"],
      constants: CONSTANTS[LEAVES + m],
      weight: m % 5 + 1,
    )
    for m in range(MIDS)
  ]
  let tops = [
    ClosureModule(
      name: f"top{t}",
      imports: [f"mid{2 * t}", f"mid{2 * t + 1}"],
      constants: CONSTANTS[LEAVES + MIDS + t],
      weight: t % 5 + 1,
    )
    for t in range(TOPS)
  ]
  [@leaves, @mids, @tops]
}

## The XSH source of one generated module.
export pure module_source(spec: ClosureModule) -> Str {
  let uses = [f"use {name}\n" for name in ["version", @spec.imports]].join("")
  let functions = collect {
    for i in range(spec.constants.len()) {
      let pair = spec.constants[i]
      yield f"pure f{i}(x: Int) -> Int {{\n  (x * {pair[0]} + {pair[1]}) % MOD\n}}\n\n"
    }
  }.join("")
  let chain = [f"  let a{i + 1} = f{i}(a{i})\n" for i in range(FUNCTIONS)].join("")
  let start = if spec.imports.is_empty() {
    "(x + version.SALT) % MOD"
  } else {
    let seed = [f"{name}.apply(x)" for name in spec.imports].join(" + ")
    f"({seed}) % MOD"
  }
  f"##! Generated worker-dag closure module {spec.name}.\n\n{uses}\n## A step result.\nexport type Cell = {{key: Int, weight: Int, tag: Str}}\n\n" + f"const MOD = {MOD}\nconst WEIGHT = {spec.weight}\n\n{functions}" + f"pure cell(x: Int) -> Cell {{\n  let a0 = x\n{chain}  Cell(key: a{FUNCTIONS}, weight: x % WEIGHT + 1, tag: \"{spec.name}\")\n}}\n\n" + f"## Applies this module and its imports to one item.\nexport pure apply(x: Int) -> Int {{\n  let c = cell({start})\n  (c.key * c.weight + c.tag.byte_len()) % MOD\n}}\n"
}

## The XSH source of the closure's entry module.
export pure closure_source(modules: List[ClosureModule]) -> Str {
  let tops = [spec.name for spec in modules if spec.name.starts_with("top")]
  let uses = [f"use {name}\n" for name in ["version", @tops]].join("")
  let total = [f"{name}.apply(x)" for name in tops].join(" + ")
  f"##! Generated worker-dag closure entry.\n\n{uses}\n## The item modulus.\nexport const MOD = {MOD}\n" + "## The closure version.\nexport const VERSION = version.VERSION\n\n" + f"## Applies the whole closure to one item.\nexport pure apply(x: Int) -> Int {{\n  ({total}) % MOD\n}}\n"
}

## The XSH source of the version module for closure version `A` or `B`.
export pure version_source(version: Str) -> Str {
  "##! Generated worker-dag closure version.\n\n## The version every output names.\n" + f"export const VERSION = \"{version}\"\n## The salt this version adds to every leaf.\nexport const SALT = {SALTS[version]}\n"
}

## Writes the driver, the worker and the generated closure under `directory`,
## copying the two scripts from `fixtures`.
export proc write_program(directory: Path, version: Str, fixtures: Path) -> Result[Unit, Error] {
  let library = fp"{directory}/lib"
  library.mkdir()
  for name in ["driver.xsh", "worker.xsh"] {
    fp"{fixtures}/{name}".copy(to: fp"{directory}/{name}")
  }

  let modules = closure_modules()
  for spec in modules {
    fp"{library}/{spec.name}.xsh".write(module_source(spec))
  }

  fp"{library}/closure.xsh".write(closure_source(modules))
  fp"{library}/version.xsh".write(version_source(version))
}

## Rewrites the version module of a written program.
export proc edit_version(directory: Path, version: Str) -> Result[Unit, Error] {
  fp"{directory}/lib/version.xsh".write(version_source(version))
}

## The items of a task that has no inputs.
export pure input_items(task: Str) -> List[Int] {
  INPUTS[task]
}

pure input_text(items: List[Int]) -> Str {
  [f"{item}\n" for item in items].join("")
}

## The graph file, byte for byte as `json.dumps` wrote it for the Python
## harness: entries in graph order with keys `name`, `deps`, `input`.
export pure graph_text() -> Str {
  let entries = collect {
    for task in TASKS {
      let deps = [f"\"{dep}\"" for dep in DEPS[task]].join(", ")
      let input = if DEPS[task].is_empty() { f"\"inputs/{task}.txt\"" } else { "null" }
      yield f"{{\"name\": \"{task}\", \"deps\": [{deps}], \"input\": {input}}}"
    }
  }
  f"[{entries.join(", ")}]"
}

## Creates a work directory: the graph, the leaf inputs and empty output
## directories.
export proc write_inputs(work: Path) -> Result[Unit, Error] {
  for name in ["inputs", "outputs", "receipts", "traces", "logs"] {
    fp"{work}/{name}".mkdir()
  }

  fp"{work}/graph.json".write(graph_text())
  for task in TASKS {
    if DEPS[task].is_empty() {
      fp"{work}/inputs/{task}.txt".write(input_text(input_items(task)))
    }
  }
}

# One module's value for an item, given the sum of its imports' values (or
# null for a leaf), as the generated `apply` computes it.
pure module_value(spec: ClosureModule, version: Str, imported: Int?, x: Int) -> Int {
  var value = if imported == null { (x + SALTS[version]) % MOD } else { imported % MOD }
  let weight = value % spec.weight + 1
  for pair in spec.constants {
    value = (value * pair[0] + pair[1]) % MOD
  }

  (value * weight + spec.name.byte_len()) % MOD
}

# The closure's value for an item, evaluating each module once, imports
# first (`closure_modules` lists leaves, then intermediates, then tops).
pure apply_closure(modules: List[ClosureModule], version: Str, x: Int) -> Int {
  var values: Map[Int] = {}
  for spec in modules {
    let imported: Int? = if spec.imports.is_empty() { null } else { [values[name] for name in spec.imports] |> sum }
    values[spec.name] = module_value(spec, version, imported, x)
  }

  ([values[f"top{t}"] for t in range(TOPS)] |> sum) % MOD
}

## The independent model of every task's output and receipt bytes for one
## closure version.
export pure oracle(version: Str) -> Result[Oracle, Error] {
  let modules = closure_modules()
  var outputs: Map[Bytes] = {}
  var receipts: Map[Bytes] = {}
  var values: Map[List[Int]] = {}
  for task in TASKS {
    let deps = DEPS[task]
    let inputs = if deps.is_empty() {
      input_items(task)
    } else {
      [([values[dep][i] for dep in deps] |> sum) % MOD for i in range(ITEMS)]
    }
    values[task] = [apply_closure(modules, version, x) for x in inputs]
    let lines = [f"{task} {version}", @[f"{value}" for value in values[task]]]
    outputs[task] = bytes.from_text(lines.join("\n") + "\n")
    let dep_digests = {dep: sha256(receipts[dep]) for dep in deps}
    let input = if deps.is_empty() { sha256(bytes.from_text(input_text(inputs))) } else { "" }
    let receipt = {deps: dep_digests, input, output: sha256(outputs[task]), task, version}
    receipts[task] = bytes.from_text(json.encode(receipt)?)
  }

  Ok(Oracle(version:, outputs:, receipts:))
}

## The SHA-256 of some bytes, in hex.
export pure sha256(data: Bytes) -> Str {
  hash.sha256(data).hex()
}

# Whether `files` holds `name` with exactly these bytes.
pure same(files: Map[Bytes], name: Str, want: Bytes) -> Bool {
  name in files.keys() and files[name] == want
}

# A list as Python's `repr` writes a list of strings, for messages.
pure listed(items: List[Str]) -> Str {
  "[" + [f"'{item}'" for item in items].join(", ") + "]"
}

proc named_files(directory: Path, suffix: Str) -> Result[Map[Bytes], Error] {
  var found: Map[Bytes] = {
    [child.name.byte_slice(0, length: child.name.byte_len() - suffix.byte_len())]: child.path.read_bytes()?
    for child in fs.children(directory)?
    if child.name.ends_with(suffix)
  }
  Ok(found)
}

## Reads a finished run's summary, outputs, receipts and traces.
export proc observe(work: Path, status: Int, stdout: Str, stderr: Str) -> Result[Observed, Error] {
  let decoded = try { json.decode(stdout)? }
  guard let summary_value = decoded else { fail f"driver summary is not JSON: {json.encode(stdout)?}" }
  let summary = summary_value.require(Summary)?
  let traces = named_files(fp"{work}/traces", ".json")?
  Ok(
    Observed(
      status:,
      stderr:,
      summary:,
      outputs: named_files(fp"{work}/outputs", ".txt")?,
      receipts: named_files(fp"{work}/receipts", ".json")?,
      traces: {
        name: json.decode(traces[name] as Str)?.require(Trace)?
        for name in traces.keys()
      },
    ),
  )
}

## The most intervals live at one instant; an interval that ends when another
## starts does not overlap it.
export pure max_overlap(intervals: List[List[Int]]) -> Int {
  let events = [@[interval[1] * 2 for interval in intervals], @[interval[0] * 2 + 1 for interval in intervals]] |> sort
  var live = 0
  var peak = 0
  for event in events {
    live += if event % 2 == 1 { 1 } else { -1 }
    peak = if live > peak { live } else { peak }
  }

  peak
}

## Checks one completed run against the independent model and returns its
## concurrency observations.
export pure verify(
  observed: Observed,
  version: Str,
  jobs: Int,
  launched: List[Str],
  current: List[Str],
  require_overlap: Bool,
) -> Result[Peaks, Error] {
  fail f"driver exit {observed.status}: {observed.stderr.trim()}" when observed.status != 0 or ! observed.stderr.is_empty()
  let model = oracle(version)?
  for task in TASKS {
    fail f"{task}: output missing or different" unless same(observed.outputs, task, model.outputs[task])
    fail f"{task}: receipt missing or different" unless same(observed.receipts, task, model.receipts[task])
  }

  let extra = [
    name
    for name in set.from([@observed.outputs.keys(), @observed.receipts.keys()]).to_list()
    if name not in TASKS
  ]
  fail f"unexpected outputs: {listed(extra)}" when ! extra.is_empty()
  let launches = observed.summary.launches
  let names = [launch.task for launch in launches]
  let distinct = set.from(names).to_list()
  let wanted = launched |> sort
  if distinct.len() != names.len() or distinct != wanted {
    fail f"launched {listed(names |> sort)}, expected {listed(wanted)} ({launched.len()} workers)"
  }

  let reported = observed.summary.current |> sort
  fail f"current {listed(reported)}, expected {listed(current |> sort)}" when reported != (current |> sort)
  let worker_failed = launches |> any .status != 0
  fail "a worker failed" when ! observed.summary.failed.is_empty() or ! observed.summary.blocked.is_empty() or worker_failed
  let traced = observed.traces.keys() |> sort
  fail f"worker traces for {listed(traced)}, expected {listed(wanted)}" when traced != wanted
  check_schedule(launches, observed.traces, jobs, require_overlap)
}

## Checks dependency order and the job limit from the driver's and the
## workers' intervals, and that jobs above one overlapped when required.
export pure check_schedule(
  launches: List[LaunchRecord],
  traces: Map[Trace],
  jobs: Int,
  require_overlap: Bool,
) -> Result[Peaks, Error] {
  let by_task = {launch.task: launch for launch in launches}
  for launch in launches {
    let task = launch.task
    let trace = traces[task]
    if ! (launch.spawned <= trace.start and trace.start <= trace.end and trace.end <= launch.reaped) {
      fail f"{task}: worker ran outside its launch interval"
    }

    for dep in DEPS[task] {
      if dep in by_task.keys() and (launch.spawned <= by_task[dep].reaped or trace.start <= traces[dep].end) {
        fail f"{task} started before its input {dep} finished"
      }
    }
  }

  let launched_peak = max_overlap([[launch.spawned, launch.reaped] for launch in launches])
  let running_peak = max_overlap([[traces[name].start, traces[name].end] for name in traces.keys()])
  fail f"{launched_peak} workers live at once with jobs {jobs}" when launched_peak > jobs
  fail f"jobs {jobs} never ran two workers at once" when require_overlap and running_peak < 2
  Ok(Peaks(launched_peak:, running_peak:))
}

## The prepared images among cache entries: whole images, not manifests or proofs.
export pure images(entries: Map[measure.Entry]) -> Map[measure.Entry] {
  {
    name: entries[name]
    for name in entries.keys()
    if name.ends_with(IMAGE_SUFFIX) and ! name.ends_with(MANIFEST_SUFFIX) and PROOF_TAG not in name
  }
}

## Every receipt line the driver and its workers appended, or null when the
## executable writes none.
export proc read_receipts(file: Path) -> Result[List[RuntimeReceipt]?, Error] {
  return Ok(null) unless file.exists()
  let receipts = collect {
    for line in file.read_lines()? {
      let header = json.decode(line)?.require(RuntimeReceiptHeader)?
      let preparations = cache_receipts.ordered_entries(line, header.entry)?
      yield RuntimeReceipt(...header, preparations:)
    }
  }
  Ok(receipts)
}

## Checks the per-process runtime receipts against the sample's label and
## counts their outcomes.
export pure receipt_summary(
  cache: Str,
  receipts: List[RuntimeReceipt],
  processes: Int,
) -> Result[ReceiptSummary, Error] {
  fail f"{receipts.len()} runtime receipts for {processes} XSH processes" when receipts.len() != processes
  let policy = if cache == "off" { "off" } else { "directory" }
  var entries: Map[Int] = {}
  for receipt in receipts {
    if receipt.receipt != "xsh-prepared-cache" or receipt.version != 1 {
      fail f"unknown runtime receipt {json.encode(receipt)?}"
    }

    fail f"runtime receipt policy {receipt.policy} under the {cache} cache" when receipt.policy != policy
    for entry in receipt.preparations ?? [receipt.entry] {
      if entry.lookup == "rejected" or entry.store == "store_failed" {
        fail f"runtime receipt reports {entry.lookup} and {entry.store}"
      }

      let key = f"{entry.lookup}/{entry.store}"
      entries[key] = (entries.get(key) ?? 0) + 1
    }
  }

  let stored = entries.get("miss/stored") ?? 0
  let allowed = match cache {
    "off" => ["disabled/none"],
    "empty" => ["miss/stored", "hit/none"],
    "primed" => ["hit/none"],
    else => ["miss/stored", "hit/none"],
  }
  let stores_expected = cache == "empty" or cache == "edited"
  if (entries.keys() |> any { |key| key not in allowed }) or stores_expected != (stored > 0) {
    fail f"runtime receipts {json.encode(entries)?} contradict the {cache} cache"
  }

  Ok(ReceiptSummary(processes: receipts.len(), entries:))
}

## Proves a sample's effective cache state from the cache directory before and
## after it and, when the executable writes them, from the per-process runtime
## receipts (XSH-238), which must agree with the label.
export pure cache_evidence(
  cache: Str,
  before: Map[measure.Entry],
  after: Map[measure.Entry],
  leaked: Map[measure.Entry],
  receipts: List[RuntimeReceipt]? = null,
  processes = 0,
) -> Result[Evidence, Error] {
  fail f"a launch wrote the default cache directory: {listed(leaked.keys())}" when ! leaked.is_empty()
  let temporary = [name for name in after.keys() if name.ends_with(".tmp")]
  fail f"cache keeps partial entries: {listed(temporary)}" when ! temporary.is_empty()
  let kept = [name for name in after.keys() if name in before.keys() and before[name] == after[name]]
  fail "a prepared entry was replaced or removed" when kept.len() != before.len()
  let images_before = images(before).len()
  let added = [name for name in images(after).keys() if name not in before.keys()]
  let expected = match cache {
    "off" => [0, 0],
    "empty" => [0, 2],
    "primed" => [2, 0],
    else => [2, 1],
  }
  if images_before != expected[0] or added.len() != expected[1] {
    fail f"{cache} cache: {images_before} images before and {added.len()} added, expected {expected[0]} and {expected[1]}"
  }

  let summary: ReceiptSummary? = if receipts == null { null } else { receipt_summary(cache, receipts, processes)? }
  let evidence = if receipts == null {
    "directory only: the executable wrote no runtime receipt"
  } else {
    "directory and runtime receipts"
  }
  Ok(
    Evidence(
      state: cache,
      images_before:,
      images_added: added,
      bytes_after: [after[name].size for name in after.keys()] |> sum,
      entries_after: after.keys(),
      runtime_receipt: summary,
      evidence:,
    ),
  )
}

## The processes whose command line contains `marker`.
export proc owned_processes(marker: Str) -> Result[List[Int], Error] {
  let needle = bytes.from_text(marker)
  let owned = collect {
    for entry in fs.children(p"/proc")? {
      let pid = entry.name.parse_int() ?? -1
      continue when pid < 0
      let command = try { fp"/proc/{entry.name}/cmdline".read_bytes()? }
      guard let line = command else { continue }
      yield pid when line.find(needle) != null
    }
  }
  Ok(owned)
}

## Whether `perf` can be run from `PATH`.
export proc perf_available() -> Bool {
  ! (process.which("perf") is Err(_))
}

proc counted_instructions(counter: Path) -> Result[Int, Error] {
  for line in counter.lines()? {
    return Ok(line.split(",")[0] as Int) when "instructions:u" in line
  }

  fail f"no instructions:u count in {counter}"
}

## Runs the driver once, in `work`, with the row's cache policy and a private
## `XDG_CACHE_HOME`, kills any process of the program that outlived it, and
## reads the runtime receipts. With `perf`, `perf stat` counts
## `instructions:u` over the process tree; `wrapper` runs before everything.
export proc launch_driver(
  xsh: Path,
  program: Path,
  work: Path,
  jobs: Int,
  policy: Str,
  xdg: Path,
  perf: Bool,
  barrier: List[Str] = [],
  wrapper: List[Str] = [],
  worker: Path? = null,
  timeout = 600s,
) -> Result[DriverLaunch, Error] {
  let receipt_file = fp"{work.parent()}/{work.name()}-cache-receipts.jsonl"
  receipt_file.remove()
  var overlay: Map[Str] = {XSH_PREPARED_CACHE: policy, XDG_CACHE_HOME: xdg.display()}
  overlay[RECEIPT_ENV] = receipt_file.display()
  let worker_path = worker ?? xsh
  let driver = [
    xsh.display(),
    fp"{program}/driver.xsh".display(),
    work.display(),
    f"{jobs}",
    worker_path.display(),
    policy,
    @barrier,
  ]
  let counter = fp"{work.parent()}/perf.csv"
  let counted = if perf {
    ["perf", "stat", "-x,", "-e", "instructions:u", "-o", counter.display(), "--", @driver]
  } else {
    driver
  }
  let outcome = try { measure.launch([@wrapper, @counted], work, overlay, [], timeout, work.parent())? }
  let stray = owned_processes(program.display())?
  for pid in stray {
    let _ = try { process.kill(pid, "KILL")? }
  }

  let done = outcome?
  let instructions: Int? = if perf { counted_instructions(counter)? } else { null }
  Ok(
    DriverLaunch(
      status: done.status,
      stdout: done.stdout as Str,
      stderr: done.stderr as Str,
      wall: done.wall_ns.float() / 1000000000.0,
      cpu: (done.user_ns + done.system_ns).float() / 1000000000.0,
      max_rss_kib: null,
      instructions:,
      stray:,
      receipts: read_receipts(receipt_file)?,
    ),
  )
}

## Creates a directory that only its owner can enter.
export proc private_directory(directory: Path) -> Result[Path, Error] {
  directory.mkdir()
  directory.chmod(0o700)
  Ok(directory)
}

## Builds one sample outside timing: program, inputs, cache and current
## outputs for the row. The primed cache is filled from the sample's own work
## directory, because prepared-program keys include the working directory; the
## priming run's results then move aside. A second run on fresh inputs takes
## each entry's first hit, which may store its proof, so the row measures
## the entries every later run finds; the row then starts from fresh inputs.
export proc prepare(root: Path, row: Row, xsh: Path, fixtures: Path) -> Result[Paths, Error] {
  let program = fp"{root}/program"
  let work = fp"{root}/work"
  let xdg = private_directory(fp"{root}/xdg")?
  write_program(program, "A", fixtures)
  write_inputs(work)
  let cache = fp"{root}/cache"
  if row.cache == "primed" {
    let _ = private_directory(cache)?
    let prime = fp"{root}/prime"
    let done = launch_driver(xsh, program, work, 1, cache.display(), xdg, false)?
    let _ = verify(observe(work, done.status, done.stdout, done.stderr)?, "A", 1, TASKS, [], false)?
    work.rename(to: prime)
    write_inputs(work)
    let settled = launch_driver(xsh, program, work, 1, cache.display(), xdg, false)?
    let _ = verify(observe(work, settled.status, settled.stdout, settled.stderr)?, "A", 1, TASKS, [], false)?
    if settled.receipts != null {
      let _ = receipt_summary("primed", settled.receipts, 1 + TASKS.len())?
    }

    work.remove()
    write_inputs(work)
    for task in row.current {
      fp"{prime}/outputs/{task}.txt".copy(to: fp"{work}/outputs/{task}.txt")
      fp"{prime}/receipts/{task}.json".copy(to: fp"{work}/receipts/{task}.json")
    }

    edit_version(program, "B") when row.edit
  } else if row.cache == "empty" {
    let _ = private_directory(cache)?
  }

  Ok(Paths(program:, work:, xdg:, cache:))
}

## Prepares and times one sample of a row at one job count, then checks it.
export proc sample(root: Path, row: Row, jobs: Int, xsh: Path, perf: Bool, fixtures: Path) -> Result[Sample, Error] {
  root.mkdir()
  let paths = prepare(root, row, xsh, fixtures)?
  let policy = if row.cache == "off" { "off" } else { paths.cache.display() }
  let before = measure.entries(paths.cache)?
  let done = launch_driver(xsh, paths.program, paths.work, jobs, policy, paths.xdg, perf)?
  fail f"workers outlived the driver: {json.encode(done.stray)?}" when ! done.stray.is_empty()
  let after = measure.entries(paths.cache)?
  let state = if row.edit { "edited" } else { row.cache }
  let evidence = cache_evidence(
    state,
    before,
    after,
    measure.entries(paths.xdg)?,
    done.receipts,
    1 + launched(row).len(),
  )?
  let observed = observe(paths.work, done.status, done.stdout, done.stderr)?
  let full = launched(row).len() == TASKS.len()
  let peaks = verify(observed, row_version(row), jobs, launched(row), row.current, jobs > 1 and full)?
  root.remove()
  Ok(
    Sample(
      row: row.name,
      jobs:,
      workers: launched(row).len(),
      wall: done.wall,
      cpu: done.cpu,
      max_rss_kib: done.max_rss_kib,
      instructions: done.instructions,
      cache: evidence,
      ...peaks,
    ),
  )
}

## Times every row at jobs 1 and 4, alternating their order between repeats.
export proc run_rows(
  scratch: Path,
  rows: List[Row],
  repeats: Int,
  xsh: Path,
  perf: Bool,
  fixtures: Path,
) -> Result[List[Sample], Error] {
  # A private directory per run, as `tempfile.mkdtemp` gave the Python harness.
  let owner = fs.tempdir_in(scratch)?
  tempdir temp at fp"{owner.host_path()?}/worker-dag-rows" {
    let samples: List[Sample] = collect {
      for index in range(repeats) {
        for row in rows {
          let order = if index % 2 == 0 { [1, 4] } else { [4, 1] }
          for jobs in order {
            yield sample(fp"{temp}/{row.name}-j{jobs}-{index}", row, jobs, xsh, perf, fixtures)?
          }
        }
      }
    }
    samples
  }
}

## Maps each prepared entry name but a proof's, which a hit stores, to the
## processes that renamed a complete entry into it, from an `strace -f` trace
## of rename calls.
export proc publishes(trace: Path) -> Result[Map[List[Int]], Error] {
  var published: Map[List[Int]] = {}
  for line in trace.lines()? {
    let found = PUBLISH.captures(line)
    if ! found.is_empty() and PROOF_TAG not in found[2] {
      let pid = found[1] as Int
      let pids = published.get(found[2]) ?? []
      published[found[2]] = set.from([@pids, pid]).to_list()
    }
  }

  Ok(published)
}

## The gate script that holds the first four workers before `exec`.
export pure gate_script(gate: Path, xsh: Path) -> Str {
  let quoted_gate = shlex.quote(gate.display())
  let quoted_xsh = shlex.quote(xsh.display())
  "#!/bin/sh\nset -eu\n" + f": > {quoted_gate}/$$\n" + f"while [ \"$(ls {quoted_gate} | wc -l)\" -lt 4 ]; do sleep 0.01; done\n" + f"exec {quoted_xsh} \"$@\"\n"
}

## Untimed: the first four workers start preparing together against the empty
## cache, then meet at a barrier inside XSH, so their misses are concurrent and
## the workers provably overlap. Needs `strace`.
export proc barrier_control(scratch: Path, xsh: Path, fixtures: Path) -> Result[BarrierResult, Error] {
  let owner = fs.tempdir_in(scratch)?
  tempdir root at fp"{owner.host_path()?}/barrier" {
    let paths = prepare(root, row_named("empty-shared-cache")?, xsh, fixtures)?
    let arrivals = private_directory(fp"{root}/arrivals")?
    let gate = fp"{root}/gate.sh"
    gate.write(gate_script(private_directory(fp"{root}/gate")?, xsh), mode: 0o700)
    let trace = fp"{root}/renames.strace"
    let wrapper = ["strace", "-f", "-qq", "-e", "trace=rename,renameat,renameat2", "-o", trace.display()]
    let done = launch_driver(
      xsh,
      paths.program,
      paths.work,
      4,
      paths.cache.display(),
      paths.xdg,
      false,
      barrier: [arrivals.display(), "4"],
      wrapper:,
      worker: gate,
    )?
    fail f"workers outlived the driver: {json.encode(done.stray)?}" when ! done.stray.is_empty()
    let peaks = verify(observe(paths.work, done.status, done.stdout, done.stderr)?, "A", 4, TASKS, [], true)?
    let arrived = [child.name for child in fs.children(arrivals)?] |> sort
    fail f"barrier arrivals {listed(arrived)}" when arrived != (TASKS |> sort)
    let evidence = cache_evidence(
      "empty",
      {},
      measure.entries(paths.cache)?,
      measure.entries(paths.xdg)?,
      done.receipts,
      1 + TASKS.len(),
    )?
    let published = publishes(trace)?
    let most = [published[name].len() for name in published.keys()] |> max
    fail f"no concurrent same-key misses: {json.encode(published)?}" when (most ?? 0) < 2
    let reuse = fp"{root}/reuse"
    write_inputs(reuse)
    let before = measure.entries(paths.cache)?
    let again = launch_driver(xsh, paths.program, reuse, 4, paths.cache.display(), paths.xdg, false)?
    let _ = verify(observe(reuse, again.status, again.stdout, again.stderr)?, "A", 4, TASKS, [], false)?
    let _ = cache_evidence(
      "primed",
      before,
      measure.entries(paths.cache)?,
      measure.entries(paths.xdg)?,
      again.receipts,
      1 + TASKS.len(),
    )?
    BarrierResult(
      control: "barrier",
      concurrent_misses: most ?? 0,
      publishers: {
        name: published[name].len()
        for name in published.keys()
      },
      ...peaks,
      cache: evidence,
    )
  }
}

## Every task `task` depends on, itself included.
export pure closure_of(task: Str) -> List[Str] {
  var found = [task]
  for dep in DEPS[task] {
    found += closure_of(dep)
  }

  set.from(found).to_list()
}

## Checks a run whose leaf failed: its dependents are blocked, independent work
## completes and the driver names the failure.
export pure verify_failed_leaf(observed: Observed, stray: List[Int], leaf = "L3") -> Result[FailedLeafResult, Error] {
  let blocked = [task for task in TASKS if task != leaf and leaf in closure_of(task)]
  if observed.status != 1 or f"failed: {leaf}" not in observed.stderr {
    fail f"driver exit {observed.status}, stderr {json.encode(observed.stderr)?}"
  }

  let reported_blocked = observed.summary.blocked |> sort
  if observed.summary.failed != [leaf] or reported_blocked != (blocked |> sort) {
    fail f"failed {listed(observed.summary.failed)}, blocked {listed(observed.summary.blocked)}"
  }

  let launches = observed.summary.launches
  let ran = set.from([launch.task for launch in launches]).to_list()
  let expected = [task for task in TASKS if task not in blocked] |> sort
  fail "launched set differs or a worker outlived the driver" when ran != expected or ! stray.is_empty()
  let completed = [task for task in TASKS if task != leaf and task not in blocked]
  let model = oracle("A")?
  for task in completed {
    fail f"{task}: output or receipt differs" unless same(observed.outputs, task, model.outputs[task]) and same(
      observed.receipts,
      task,
      model.receipts[task],
    )
  }

  if observed.outputs.keys() != (completed |> sort) or observed.receipts.keys() != (completed |> sort) {
    fail "a failed or blocked task published output"
  }

  let _ = check_schedule([launch for launch in launches if launch.task != leaf], observed.traces, 4, false)?
  Ok(FailedLeafResult(control: "failed-leaf", failed: leaf, blocked: blocked |> sort, completed:))
}

## Untimed: `L3` gets a malformed input; its dependents must not run and the
## rest must complete.
export proc failed_leaf_control(scratch: Path, xsh: Path, fixtures: Path) -> Result[FailedLeafResult, Error] {
  let owner = fs.tempdir_in(scratch)?
  tempdir root at fp"{owner.host_path()?}/failed-leaf" {
    let paths = prepare(root, row_named("source-preparation")?, xsh, fixtures)?
    let damaged = fp"{paths.work}/inputs/L3.txt"
    damaged.write(damaged.read_text()? + "not-a-number\n")
    let done = launch_driver(xsh, paths.program, paths.work, 4, "off", paths.xdg, false)?
    verify_failed_leaf(observe(paths.work, done.status, done.stdout, done.stderr)?, done.stray)?
  }?
}

# An integer with thousands separators.
pure grouped(value: Int) -> Str {
  let digits = f"{if value < 0 { -value } else { value }}"
  var out = ""
  for i in range(digits.byte_len()) {
    let left = digits.byte_len() - i
    out += digits.byte_slice(i, length: 1)
    out += "," when left > 1 and (left - 1) % 3 == 0
  }

  if value < 0 { "-" + out } else { out }
}

## The table of samples the command line prints.
export pure describe(samples: List[Sample]) -> List[Str] {
  let header = "row                  jobs workers  instructions:u   wall s   cpu s  rss MiB  cache KiB  peaks"
  let lines = [
    {
      let count = if item.instructions == null { "-" } else { grouped(item.instructions) }
      let rss = if item.max_rss_kib == null { "-" } else { (item.max_rss_kib.float() / 1024.0).format(precision: 1) }
      let wall = item.wall.format(precision: 3)
      let cpu_s = item.cpu.format(precision: 3)
      let cache = (item.cache.bytes_after.float() / 1024.0).format(precision: 1)
      f"{item.row:<20} {item.jobs:>4} {item.workers:>7} {count:>15} {wall:>8} {cpu_s:>7} {rss:>8} {cache:>10}  {item.launched_peak}/{item.running_peak}"
    }
    for item in samples
  ]
  [header, @lines]
}

proc usage_error(message: Str) [io] {
  eprint "usage: worker_dag.xsh [--xsh PATH] [--row NAME]... [--repeats N] [--part rows|controls|all] [--perf] [--json PATH]"
  eprint f"worker_dag.xsh: error: {message}"
  exit 2
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  let root = process.script_path()?.resolve()?.parent().parent().parent()
  let default_xsh = fp"{root}/target/x86_64-unknown-linux-musl/verification/xsh".display()
  let options: Options = cli.parse(
    argv,
    {
      xsh: {form: "--xsh PATH", default: ""},
      row: {form: "--row NAME", repeated: true},
      repeats: {form: "--repeats N", kind: "Int", default: 1},
      part: {form: "--part PART", default: "all"},
      perf: {form: "--perf", default: false},
      json: {form: "--json PATH", default: ""},
    },
  )?
  let names = [row.name for row in rows()]
  for name in options.row {
    usage_error(
      f"argument --row: invalid choice: '{name}' (choose from {[f"'{choice}'" for choice in names].join(", ")})",
    ) when name not in names
  }

  usage_error(f"argument --part: invalid choice: '{options.part}' (choose from 'rows', 'controls', 'all')") when options.part not in [
    "rows",
    "controls",
    "all",
  ]
  usage_error("--repeats must be positive") when options.repeats < 1
  let perf = options.perf and perf_available()
  if options.perf and ! perf {
    eprint "worker-dag: perf is not installed; instructions:u is recorded as null"
  }

  let xsh = fp"{if options.xsh == "" { default_xsh } else { options.xsh }}".resolve()?
  let fixtures = fp"{root}/dev/performance/worker_dag"
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  var controls: List[Any] = []
  if options.part != "rows" {
    let barrier = barrier_control(scratch, xsh, fixtures)?
    print (json.encode(barrier)?)
    let failed = failed_leaf_control(scratch, xsh, fixtures)?
    print (json.encode(failed)?)
    controls = [barrier, failed]
  }

  var samples: List[Sample] = []
  if options.part != "controls" {
    let selected = [row_named(name)? for name in if options.row.is_empty() { names } else { options.row }]
    samples = run_rows(scratch, selected, options.repeats, xsh, perf, fixtures)?
    print describe(samples).join("\n")
  }

  if options.json != "" {
    measure.write_json(
      fp"{options.json}",
      {xsh: xsh.display(), xsh_sha256: measure.sha256_file(xsh)?, controls, samples},
    )
  }
}
