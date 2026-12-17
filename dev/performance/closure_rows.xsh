##! Measures the short-command closure under each prepared-cache state.
##!
##! Every sample applies its row's cache policy at the launch, checks the
##! exact output against the closure oracle, and proves the cache state from
##! the cache directory before and after the run and from the runtime's own
##! receipt (`XSH_PREPARED_CACHE_RECEIPT`); an executable that writes no
##! receipt is recorded as proven by the directory alone. The hit row reads an
##! entry after its first hit, which may promote the entry in place, so it
##! measures the entry every later run finds. Raw samples keep
##! wall time, CPU, the pair, executable digest, revision, profile, target and
##! host load. Peak RSS and user instructions of the child are not observable
##! from XSH (XSH-440, XSH-441) and are recorded as null.
##!
##!     xsh dev/performance/closure_rows.xsh --baseline PATH/xsh@REVISION \
##!       [--candidate PATH/xsh@REVISION] --profile verification \
##!       --target x86_64-unknown-linux-musl [--repeats 6] [--json FILE]

use performance.cache_receipts
use performance.closure_fixture as fixture
use performance.measure

## The two entries of the fixture.
export const VARIANTS = ["static", "dynamic"]

## The cache rows, in measuring order.
export const ROWS = ["off", "miss", "hit", "edited", "comment"]

## The suffix of a prepared entry in the cache directory.
export const ENTRY_SUFFIX = ".xshprep"

## The variable that names the runtime receipt file.
export const RECEIPT_ENV = "XSH_PREPARED_CACHE_RECEIPT"

## The suffix of an unpublished temporary file in the cache directory.
export const TEMPORARY_SUFFIX = ".tmp"

const RSS_SCOPE = "not observed: XSH cannot read the peak RSS of one child (XSH-440)"
const CPU_SCOPE = "user plus system time of the measured child, which starts no children"
const INSTRUCTION_SCOPE = "not observed: XSH has no user instruction counter (XSH-441)"
# fresh_source.ENVIRONMENT: keeps a measured run on fresh-source preparation.
const FRESH_ENVIRONMENT: Map[Str] = {XSH_PREPARED_CACHE: "off"}
const INHERITED = ["XSH_PREPARED_CACHE", "XSH_MODULE_PATH"]
const USAGE = "usage: closure_rows.xsh --baseline PATH@REVISION [--candidate PATH@REVISION] --profile PROFILE --target TARGET [--repeats N] [--variant {static,dynamic}] [--row {off,miss,hit,edited,comment}] [--helpers N] [--timeout SECONDS] [--json FILE] [--window-lock FILE]"

## A sample whose observation contradicts the oracle or its cache row.
export error ClosureError = Rejected

## The entries of a cache directory, by name.
export type Snapshot = Map[measure.Entry]

## One measured executable.
export type Arm = {name: Str, xsh: Path, revision: Str}

## The environment of a launch: variables to set and inherited ones to drop.
export type LaunchEnvironment = {overlay: Map[Str], unset: List[Str]}

## The runtime receipt fields the cache state reads.
export type ReceiptEntry = {lookup: Str, store: Str}

## The runtime receipt fields the cache state reads.
export type Receipt = {receipt: Str, version: Int, policy: Str, entry: ReceiptEntry, modules: Map[Int]}

## One planned launch: its pair, cell, executable and place in the pair.
export type Placement = {pair: Str, variant: Str, row: Str, arm: Str, order: Int}

## The fixed state of one measuring window.
export type Runner = {
  given: fixture.Spec,
  arms: List[Arm],
  scratch: Path,
  timeout: Duration,
  window_lock: Path?,
  stable: Path,
  edited: Path,
  default_root: Path,
  receipts: Path,
  digests: Map[Str],
  expected: Map[Bytes],
}

## One observed run before its row is judged.
export type Run = {launch: measure.Launch, state: Str, receipt: Map[Any]?, before: Snapshot, after: Snapshot}

## The cache evidence of one sample.
export type CacheRecord = {
  policy: Str,
  observed: Str,
  receipt: Map[Any]?,
  receipt_state: Str?,
  evidence: Str,
  effective: Str,
  entries_before: Int,
  entries_after: Int,
  bytes_after: Int,
}

## One raw sample.
export type Sample = {
  pair: Str,
  order: Int,
  arm: Str,
  variant: Str,
  row: Str,
  executable: Str,
  executable_sha256: Str,
  revision: Str,
  profile: Str,
  target: Str,
  status: Int,
  oracle: Str,
  wall_ns: Int,
  cpu_ns: Int,
  wall_seconds: Float,
  cpu_seconds: Float,
  peak_rss_bytes: Int?,
  user_instructions: Int?,
  cache: CacheRecord,
  host_load: List[Float],
}

## The summary of one arm, variant and row, times in seconds.
export type Summary = {
  samples: Int,
  effective_cache_state: Str,
  receipted_samples: Int,
  wall_seconds: measure.Description,
  cpu_seconds: measure.Description,
  peak_rss_bytes: measure.Description?,
  cache_bytes_after: measure.Description,
}

type Readiness = {exit_code: Int, output: Str}

type Options = {
  baseline: Str?,
  candidate: Str,
  profile: Str?,
  target: Str?,
  repeats: Int,
  variant: List[Str],
  row: List[Str],
  helpers: Int,
  timeout: Str,
  json: Str,
  window_lock: Str,
}

## The cache state a row must show.
export pure expected_state(row: Str) -> Str {
  match row {
    "off" => "disabled"
    "hit" => "reused"
    else => "stored"
  }
}

## The fixture edit a row measures.
export pure row_edit(row: Str) -> Str {
  match row {
    "edited" => "value"
    "comment" => "comment"
    else => "none"
  }
}

pure reject(message: Str) -> Result[Str, Error] {
  Err(ClosureError.Rejected(message))
}

## The entries of a cache directory; none when there is no directory.
export proc snapshot(directory: Path?) -> Result[Snapshot, Error] {
  return Ok({}) when directory == null
  measure.entries(directory)
}

pure names_ending(found: Snapshot, suffix: Str) -> List[Str] {
  [name for name in found.keys() if name.ends_with(suffix)]
}

## The cache state the directory shows: `stored` when a prepared entry is new
## or changed, `reused` when every primed entry is unchanged, otherwise
## `disabled` for the `off` row and `unstored` for the others. A write to the
## default cache location, a leftover temporary file or a lost entry rejects
## the sample.
export pure observed_state(
  row: Str,
  before: Snapshot,
  after: Snapshot,
  default_before: Snapshot,
  default_after: Snapshot,
) -> Result[Str, Error] {
  guard default_before.is_empty() and default_after.is_empty() else {
    return reject(f"{row}: the run wrote the default cache location: {json.encode(default_after.keys())?}")
  }

  let leftovers = names_ending(after, TEMPORARY_SUFFIX)
  guard leftovers.is_empty() else {
    return reject(f"{row}: unpublished temporary files remain: {json.encode(leftovers)?}")
  }

  let images_before = names_ending(before, ENTRY_SUFFIX)
  let images_after = names_ending(after, ENTRY_SUFFIX)
  let removed = [name for name in images_before if name not in images_after]
  guard removed.is_empty() else {
    return reject(f"{row}: prepared entries disappeared: {json.encode(removed)?}")
  }

  for name in images_after {
    return Ok("stored") when name not in images_before or after[name] != before[name]
  }

  return Ok("reused") when ! images_before.is_empty()
  Ok(if row == "off" { "disabled" } else { "unstored" })
}

## The one receipt line the measured process appended, or null when the
## executable writes none.
export proc read_receipt(file: Path) -> Result[Map[Any]?, Error] {
  return Ok(null) unless file.exists()
  let lines = file.read_lines()?
  guard lines.len() == 1 else {
    return Err(ClosureError.Rejected(f"expected one runtime receipt, found {lines.len()}"))
  }
  Ok(json.decode(lines[0])?.require(Map[Any])?)
}

pure count(modules: Map[Int], name: Str) -> Result[Int, Error] {
  modules.get(name)
}

## The cache state a runtime receipt reports for a row.
export pure receipt_state(row: Str, raw: Map[Any]) -> Result[Str, Error] {
  let text = json.encode(raw)?
  # A decoded Map[Any] does not narrow to a record (`.require` reports
  # "expected Record, found Map"), so the receipt is narrowed from its text.
  guard let receipt = json.decode(text)?.require(Receipt) else {
    return reject(f"{row}: unknown runtime receipt {text}")
  }
  guard receipt.receipt == "xsh-prepared-cache" and receipt.version == 1 else {
    return reject(f"{row}: unknown runtime receipt {text}")
  }

  let policy = if row == "off" { "off" } else { "directory" }
  guard receipt.policy == policy else {
    return reject(f"{row}: runtime receipt policy {receipt.policy}, expected {policy}")
  }

  let {entry, modules, ..} = receipt
  let preparations = cache_receipts.ordered_entries(text, entry)?
  let entries = preparations ?? [entry]
  guard !(entries |> any { |item| item.lookup == "rejected" }) and count(modules, "rejected")? == 0 else {
    return reject(f"{row}: runtime receipt reports a rejected prepared entry: {text}")
  }

  guard !(entries |> any { |item| item.store == "store_failed" }) and count(modules, "store_failed")? == 0 else {
    return reject(f"{row}: runtime receipt reports a failed store: {text}")
  }

  if preparations != null {
    let wanted = expected_state(row)
    let allowed = match wanted {
      "disabled" => {lookup: "disabled", store: "none"}
      "reused" => {lookup: "hit", store: "none"}
      else => {lookup: "miss", store: "stored"}
    }
    guard entries |> all { |item| item == allowed } else {
      return reject(f"{row}: not every entry preparation agrees with {wanted}: {text}")
    }
  }
  return Ok("stored") when entry.store == "stored" or count(modules, "stored")? != 0
  var loads = 0
  for name in ["disabled", "hit", "hit_checked", "miss", "rejected"] {
    loads += count(modules, name)?
  }

  return Ok("disabled") when entry.lookup == "disabled" and count(modules, "disabled")? == loads
  return Ok("reused") when entry.lookup == "hit" and count(modules, "hit")? + count(modules, "hit_checked")? == loads
  Ok("unstored")
}

## The row's state once the receipt, when there is one, agrees with the
## directory and the directory shows what the row requires.
export pure effective_state(row: Str, observed: Str, receipt: Str?) -> Result[Str, Error] {
  if receipt != null and receipt != observed {
    return reject(f"{row}: runtime receipt {receipt} contradicts the cache directory ({observed})")
  }

  let wanted = expected_state(row)
  guard observed == wanted else {
    return reject(f"{row}: expected {wanted} but the cache directory shows {observed}")
  }

  Ok(observed)
}

## Rejects a run whose cache directory does not start as its row requires:
## empty for `off` and `miss`, primed for the others.
export pure check_preconditions(row: Str, before: Snapshot) -> Result[Unit, Error] {
  if row in ["off", "miss"] and ! before.is_empty() {
    return Err(ClosureError.Rejected(f"{row}: the cache directory was not empty before the run"))
  }

  if row in ["hit", "edited", "comment"] and names_ending(before, ENTRY_SUFFIX).is_empty() {
    return Err(ClosureError.Rejected(f"{row}: no primed prepared entry before the run"))
  }
}

pure shown(data: Bytes) -> Str {
  json.encode(data.utf8() ?? f"<{data.len()} bytes, not UTF-8>") ?? "<unprintable>"
}

## Rejects an observation that differs from the oracle: a nonzero status,
## any stderr, or stdout other than the exact expected records.
export pure check_output(
  label: Str,
  status: Int,
  stdout: Bytes,
  stderr: Bytes,
  expected: Bytes,
) -> Result[Unit, Error] {
  let problems: List[Str] = collect {
    yield f"exit {status}" when status != 0
    if stdout != expected {
      let wanted = (expected.utf8() ?? "").lines()
      let got = (stdout.utf8() ?? "").lines()
      let missing = wanted.len() - got.len()
      let shared = if missing > 0 { got.len() } else { wanted.len() }
      var first = -1
      for index in range(shared) {
        guard wanted[index] == got[index] else {
          first = index
          break
        }
      }

      yield f"record {first} differs: expected {shown(bytes.from_text(wanted[first]))}, got {shown(bytes.from_text(got[first]))}" when first >= 0
      if missing > 0 {
        yield f"{missing} records missing"
      } else if missing < 0 {
        yield f"{-missing} records extra"
      }

      yield "stdout bytes differ" when first < 0 and missing == 0
    }

    if ! stderr.is_empty() {
      let head = if stderr.len() > 200 { stderr[..200] } else { stderr }
      yield f"stderr {shown(head)}"
    }
  }

  guard problems.is_empty() else {
    return Err(ClosureError.Rejected(f"{label}: observation differs from the closure oracle: {problems.join("; ")}"))
  }
}

## The launch environment of a row: `XDG_CACHE_HOME` at a private default
## location, `XSH_MODULE_PATH` dropped, and the row's cache policy (`off`
## without a directory, else the absolute directory) whatever the caller
## inherits.
export pure environment(policy: Path?, default_root: Path) -> Result[LaunchEnvironment, Error] {
  var overlay: Map[Str] = {XDG_CACHE_HOME: f"{default_root}"}
  if policy == null {
    for name in FRESH_ENVIRONMENT.keys() {
      overlay[name] = FRESH_ENVIRONMENT[name]
    }
  } else {
    guard f"{policy}".starts_with("/") else { fail f"cache rows need an absolute cache directory: {policy}" }
    overlay["XSH_PREPARED_CACHE"] = f"{policy}"
  }

  Ok(LaunchEnvironment(overlay:, unset: [name for name in INHERITED if name not in overlay.keys()]))
}

## The total size of the entries of a cache directory.
export proc directory_bytes(directory: Path?) -> Result[Int, Error] {
  var total = 0
  let found = snapshot(directory)?
  for name in found.keys() {
    total += found[name].size
  }

  Ok(total)
}

## Parses `PATH@REVISION` (split at the last `@`) into an arm with an
## absolute executable path.
export proc arm(text: Str, label: Str) -> Result[Arm, Error] {
  let parts = text.split("@")
  let revision = parts[-1]
  let location = parts[..parts.len() - 1].join("@")
  guard parts.len() >= 2 and location != "" and revision != "" else { fail f"{label}: expected PATH@REVISION" }
  let resolved = fp"{location}".resolve() ?? { |failure| fail f"{label}: {location}: {failure.message}" }
  Ok(Arm(name: label, xsh: resolved, revision:))
}

proc private_directory(directory: Path) -> Result[Path, Error] {
  guard ! directory.exists() else { fail f"{directory} already exists" }
  directory.mkdir()
  directory.chmod(0o700)
  Ok(directory)
}

## Prepares a measuring window under `scratch`: digests of every executable,
## the stable and the edited fixture, the private default cache home, the
## receipt directory and every expected output.
export proc runner(
  given: fixture.Spec,
  arms: List[Arm],
  scratch: Path,
  timeout: Duration,
  window_lock: Path?,
) -> Result[Runner, Error] {
  let digests = {item.name: measure.sha256_file(item.xsh)? for item in arms}
  let stable = fp"{scratch}/fixture"
  let edited = fp"{scratch}/edited-fixture"
  fixture.generate(stable, given)
  fixture.generate(edited, given)
  var expected: Map[Bytes] = {}
  for edit in fixture.EDITS {
    expected[f"static/{edit}"] = fixture.static_expected(given, edit:)?
    expected[f"dynamic/{edit}"] = fixture.dynamic_expected(given, edit:)?
  }

  Ok(
    Runner(
      given:,
      arms:,
      scratch:,
      timeout:,
      window_lock:,
      stable:,
      edited:,
      default_root: private_directory(fp"{scratch}/default-cache-home")?,
      receipts: private_directory(fp"{scratch}/receipts")?,
      digests:,
      expected:,
    ),
  )
}

## The argv of one launch.
export pure command(state: Runner, item: Arm, variant: Str, root: Path) -> List[Str] {
  if variant == "static" {
    [f"{item.xsh}", f"{root}/{fixture.STATIC_ENTRY}", @fixture.static_arguments(state.given)]
  } else {
    [f"{item.xsh}", f"{root}/{fixture.DYNAMIC_ENTRY}", @fixture.dynamic_arguments(state.given)]
  }
}

proc launch_in_window(
  state: Runner,
  argv: List[Str],
  root: Path,
  overlay: Map[Str],
  unset: List[Str],
) -> Result[measure.Launch, Error] {
  guard state.window_lock == null else {
    let held = fs.lock(state.window_lock)?
    let launched = measure.launch(argv, root, overlay, unset, state.timeout, state.scratch)
    fs.unlock(held)
    return launched
  }

  measure.launch(argv, root, overlay, unset, state.timeout, state.scratch)
}

## Runs one launch and observes it: exact output, cache directory before and
## after, the default location and the runtime receipt.
export proc observe(
  state: Runner,
  item: Arm,
  variant: Str,
  row: Str,
  root: Path,
  cache: Path?,
  edit: Str,
) -> Result[Run, Error] {
  let label = f"{item.name}/{variant}/{row}"
  let before = snapshot(cache)?
  let default_before = snapshot(state.default_root)?
  let receipt_path = fp"{state.receipts}/{label.replace("/", with: "-")}.jsonl"
  receipt_path.remove()
  let launch_environment = environment(cache, state.default_root)?
  var overlay = launch_environment.overlay
  overlay[RECEIPT_ENV] = f"{receipt_path}"
  let argv = command(state, item, variant, root)
  let attempt = launch_in_window(state, argv, root, overlay, launch_environment.unset)
  guard let launched = attempt else {
    let message = if let Err(error) = attempt { error.message } else { "unknown failure" }
    return Err(ClosureError.Rejected(f"{label}: launch failed within {state.timeout}: {message}"))
  }

  let after = snapshot(cache)?
  check_output(label, launched.status, launched.stdout, launched.stderr, state.expected[f"{variant}/{edit}"])
  let observed = observed_state(row, before, after, default_before, snapshot(state.default_root)?)?
  Ok(Run(launch: launched, state: observed, receipt: read_receipt(receipt_path)?, before:, after:))
}

proc prime(state: Runner, item: Arm, variant: Str, root: Path, cache: Path) {
  let primed = observe(state, item, variant, "miss", root, cache, "none")?
  guard primed.state == "stored" else {
    return Err(ClosureError.Rejected(f"{item.name}/{variant}: priming stored no prepared entry ({primed.state})"))
  }
}

proc settle(state: Runner, item: Arm, variant: Str, root: Path, cache: Path) {
  let settled = observe(state, item, variant, "hit", root, cache, "none")?
  let receipted: Str? = if settled.receipt == null { null } else { receipt_state("hit", settled.receipt)? }
  guard settled.state == "reused" or (settled.state == "stored" and receipted == "reused") else {
    return Err(ClosureError.Rejected(f"{item.name}/{variant}: the first hit neither reused nor promoted the primed entry ({settled.state})"))
  }
}

## The 1, 5 and 15 minute load averages of the host.
export proc load_averages() -> Result[List[Float], Error] {
  let fields = p"/proc/loadavg".read_text()?.fields()
  Ok([fields[index] as Float for index in range(3)])
}

## Measures one sample of an arm, variant and row in pair `pair`, after the
## row's setup outside timing.
export proc sample(
  state: Runner,
  item: Arm,
  variant: Str,
  row: Str,
  pair: Str,
  order: Int,
  profile: Str,
  target: Str,
) -> Result[Sample, Error] {
  var root = state.stable
  var edit = "none"
  var cache = null
  if row == "miss" {
    cache = private_directory(fp"{state.scratch}/{pair}-{item.name}")?
  } else if row == "hit" {
    let primed = fp"{state.scratch}/primed-{item.name}-{variant}"
    if ! primed.exists() {
      let _ = private_directory(primed)?
      prime(state, item, variant, root, primed)
      settle(state, item, variant, root, primed)
    }

    cache = primed
  } else if row != "off" {
    root = state.edited
    let fresh = private_directory(fp"{state.scratch}/{pair}-{item.name}")?
    cache = fresh
    fixture.apply_edit(root, state.given, "none")
    prime(state, item, variant, root, fresh)
    edit = row_edit(row)
    fixture.apply_edit(root, state.given, edit)
  }

  check_preconditions(row, snapshot(cache)?)
  let load = load_averages()?
  let observed = observe(state, item, variant, row, root, cache, edit)?
  let receipted: Str? = if observed.receipt == null { null } else { receipt_state(row, observed.receipt)? }
  let effective = effective_state(row, observed.state, receipted)?
  let launched = observed.launch
  let cpu_ns = launched.user_ns + launched.system_ns
  let record = Sample(
    pair:,
    order:,
    arm: item.name,
    variant:,
    row:,
    executable: f"{item.xsh}",
    executable_sha256: state.digests[item.name],
    revision: item.revision,
    profile:,
    target:,
    status: launched.status,
    oracle: "passed",
    wall_ns: launched.wall_ns,
    cpu_ns:,
    wall_seconds: launched.wall_ns.float() / 1e9,
    cpu_seconds: cpu_ns.float() / 1e9,
    peak_rss_bytes: null,
    user_instructions: null,
    cache: CacheRecord(
      policy: if cache == null {
        "off"
      } else {
        "explicit absolute directory"
      },
      observed: observed.state,
      receipt: observed.receipt,
      receipt_state: receipted,
      evidence: if observed.receipt == null {
        "directory only: the executable wrote no runtime receipt"
      } else {
        "directory and runtime receipt"
      },
      effective:,
      entries_before: observed.before.len(),
      entries_after: observed.after.len(),
      bytes_after: directory_bytes(cache)?,
    ),
    host_load: load,
  )
  fixture.apply_edit(root, state.given, "none") when row in ["edited", "comment"]
  cache.remove() when cache != null and row in ["miss", "edited", "comment"]
  Ok(record)
}

## The launches of a window in order. Rounds alternate the cell order, and
## each pair alternates which arm goes first by round and cell.
export pure schedule(repeats: Int, variants: List[Str], rows: List[Str], arms: List[Str]) -> List[Placement] {
  let cells = [
    [variant, row]
    for variant in variants
    for row in rows
  ]
  let placements: List[Placement] = collect {
    for index in range(repeats) {
      for step in range(cells.len()) {
        let position = if index % 2 == 0 { step } else { cells.len() - 1 - step }
        let cell = cells[position]
        let ordered = if (index + position) % 2 == 0 {
          arms
        } else {
          [arms[arms.len() - 1 - item] for item in range(arms.len())]
        }
        for order in range(ordered.len()) {
          yield Placement(
            pair: f"{cell[0]}-{cell[1]}-{index}",
            variant: cell[0],
            row: cell[1],
            arm: ordered[order],
            order:,
          )
        }
      }
    }
  }

  placements
}

## Fails when an executable's digest changed since the window started.
export proc verify_digests(arms: List[Arm], digests: Map[Str]) -> Result[Unit, Error] {
  for item in arms {
    guard measure.sha256_file(item.xsh)? == digests[item.name] else { fail "an executable changed during the window" }
  }
}

## Every sample of the window, then a check that no executable changed.
export proc measure_window(
  state: Runner,
  repeats: Int,
  variants: List[Str],
  rows: List[Str],
  profile: Str,
  target: Str,
) -> Result[List[Sample], Error] {
  let samples: List[Sample] = collect {
    for placement in schedule(repeats, variants, rows, [item.name for item in state.arms]) {
      let item = [candidate for candidate in state.arms if candidate.name == placement.arm][0]
      yield sample(state, item, placement.variant, placement.row, placement.pair, placement.order, profile, target)?
    }
  }

  verify_digests(state.arms, state.digests)
  Ok(samples)
}

## Whether each arm went first equally often in every cell.
export pure balanced(placements: List[Placement], arms: List[Str]) -> Bool {
  return true when arms.len() < 2
  var first: Map[List[Str]] = {}
  for placement in placements {
    continue when placement.order != 0
    let key = f"{placement.variant}/{placement.row}"
    first[key] = [@first.get(key) ?? [], placement.arm]
  }

  for key in first.keys() {
    let names = first[key]
    return false when [name for name in names if name == arms[0]].len() != [name for name in names if name == arms[1]].len()
  }

  true
}

pure seconds(nanoseconds: measure.Description) -> measure.Description {
  measure.Description(median: nanoseconds.median / 1e9, min: nanoseconds.min / 1e9, max: nanoseconds.max / 1e9)
}

## The samples grouped by `arm/variant/row`, with medians, minima and maxima.
export pure summarize(samples: List[Sample]) -> Result[Map[Summary], Error] {
  var groups: Map[List[Sample]] = {}
  for record in samples {
    let key = f"{record.arm}/{record.variant}/{record.row}"
    groups[key] = (groups.get(key) ?? []) + [record]
  }

  var summary: Map[Summary] = {}
  for key in groups.keys() {
    let records = groups[key]
    summary[key] = Summary(
      samples: records.len(),
      effective_cache_state: records[0].cache.effective,
      receipted_samples: [record for record in records if record.cache.receipt != null].len(),
      wall_seconds: seconds(measure.describe([record.wall_ns for record in records])?),
      cpu_seconds: seconds(measure.describe([record.cpu_ns for record in records])?),
      peak_rss_bytes: null,
      cache_bytes_after: measure.describe([record.cache.bytes_after for record in records])?,
    )
  }

  Ok(summary)
}

proc readiness() -> Result[Readiness?, Error] {
  let found = process.which("perf-gate-ready")
  return Ok(null) when found is Err(_)
  let program = found?
  let done = run.capture --text --timeout=120s $program
  let output = done.stdout + done.stderr
  let tail = if output.byte_len() > 2000 { output.byte_slice(output.byte_len() - 2000, length: 2000) } else { output }
  Ok(Readiness(done.status.exit_code()?, tail))
}

type Settings = {
  arms: List[Arm],
  given: fixture.Spec,
  repeats: Int,
  variants: List[Str],
  rows: List[Str],
  profile: Str,
  target: Str,
  timeout: Duration,
  json: Str,
  window_lock: Path?,
}

proc settings(options: Options) -> Result[Settings, Error] {
  guard let baseline = options.baseline else { fail "the following arguments are required: --baseline" }
  guard let profile = options.profile else { fail "the following arguments are required: --profile" }
  guard let target = options.target else { fail "the following arguments are required: --target" }
  for variant in options.variant {
    guard variant in VARIANTS else { fail f"argument --variant: invalid choice: '{variant}'" }
  }

  for row in options.row {
    guard row in ROWS else { fail f"argument --row: invalid choice: '{row}'" }
  }

  guard options.repeats >= 1 else { fail "--repeats must be positive" }
  guard let seconds_value = try { options.timeout as Float } else {
    fail f"argument --timeout: invalid float value: '{options.timeout}'"
  }

  var arms = [arm(baseline, "baseline")?]
  arms += [arm(options.candidate, "candidate")?] when options.candidate != ""
  guard arms.len() == 1 or options.repeats % 2 == 0 else {
    fail "a baseline and candidate need an even --repeats to balance their order"
  }

  Ok(
    Settings(
      arms:,
      given: fixture.spec(helpers: options.helpers)?,
      repeats: options.repeats,
      variants: if options.variant.is_empty() {
        VARIANTS
      } else {
        options.variant
      },
      rows: if options.row.is_empty() {
        ROWS
      } else {
        options.row
      },
      profile:,
      target:,
      timeout: time.millis((seconds_value * 1000.0).round()?),
      json: options.json,
      window_lock: if options.window_lock == "" {
        null
      } else {
        fp"{options.window_lock}"
      },
    ),
  )
}

proc main(...argv: List[Str]) {
  let options: Options = cli.parse(
    argv,
    {
      baseline: {form: "--baseline PATH@REVISION"},
      candidate: {form: "--candidate PATH@REVISION", default: ""},
      profile: {form: "--profile PROFILE"},
      target: {form: "--target TARGET"},
      repeats: {form: "--repeats N", default: 6},
      variant: {form: "--variant VARIANT", repeated: true},
      row: {form: "--row ROW", repeated: true},
      helpers: {form: "--helpers N", default: 24},
      timeout: {form: "--timeout SECONDS", default: "600"},
      json: {form: "--json FILE", default: ""},
      window_lock: {form: "--window-lock FILE", default: ""},
    },
  )?
  let parsed = settings(options)
  if let Err(error) = parsed {
    eprint $USAGE
    eprint f"closure_rows.xsh: error: {error.message}"
    exit 2
  }

  let chosen = parsed?
  let given = chosen.given
  let root = process.script_path()?.resolve()?.parent().parent().parent()
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let host_before = readiness()?
  var digests: Map[Str] = {}
  let samples = tempdir temporary at fp"{scratch}/closure-rows-{process.current_pid()?}" {
    let state = runner(given, chosen.arms, temporary.resolve()?, chosen.timeout, chosen.window_lock)?
    digests = state.digests
    measure_window(state, chosen.repeats, chosen.variants, chosen.rows, chosen.profile, chosen.target)?
  }?

  let placements = [
    Placement(pair: record.pair, variant: record.variant, row: record.row, arm: record.arm, order: record.order)
    for record in samples
  ]
  guard balanced(placements, [item.name for item in chosen.arms]) else {
    fail "baseline and candidate order is unbalanced"
  }
  let summary = summarize(samples)?
  let result = {
    spec: {
      seed: given.seed,
      helpers: given.helpers,
      plugin_helpers: given.plugin_helpers,
      command: fixture.command_name(given),
      argument: given.argument,
      edited_leaf: fixture.edited_leaf(given)?,
    },
    identity: {
      arms: [
        {
          name: item.name,
          executable: f"{item.xsh}",
          sha256: digests[item.name],
          revision: item.revision,
        }
        for item in chosen.arms
      ],
      profile: chosen.profile,
      target: chosen.target,
      host: system.hostname()?,
      cpus: process.affinity()?.len(),
      harness: "dev/performance/closure_rows.xsh",
    },
    scopes: {
      rss: RSS_SCOPE,
      cpu: CPU_SCOPE,
      instructions: INSTRUCTION_SCOPE,
    },
    host_readiness: {
      before: host_before,
      after: readiness()?,
    },
    samples,
    summary,
  }
  measure.write_json(fp"{chosen.json}", result) when chosen.json != ""
  for name in summary.keys() {
    let row = summary[name]
    let cpu_text = row.cpu_seconds.median.format(precision: 4)
    let wall_text = row.wall_seconds.median.format(precision: 4)
    print f"{name}: {row.effective_cache_state} (receipts {row.receipted_samples}/{row.samples}); CPU {cpu_text} s; wall {wall_text} s; RSS null; cache {row.cache_bytes_after.median} B"
  }
}
