##! Qualified benchmark workloads behind `cargo dev bench`: tree memory,
##! check and lint throughput, and release artifact size.
##!
##! `dev/performance/bench.xsh` runs this script inside the pinned test image
##! with the release `xsh` from the measured products directory as its
##! interpreter: `xsh qualified_bench.xsh -- WORKLOAD PRODUCTS OUTPUT`. It
##! checks each workload's oracle, writes the measurement to OUTPUT and prints
##! it. The pure helpers (oracles, anchors, verdicts) are shared with the
##! driver.

## The release products whose sizes `artifact-size` sums.
export const products = ["xsh", "xsht", "xshi"]

## The fixed corpus that `tooling-check` and `tooling-lint` run over.
export const corpus = [
  "core/lib/search.xsh",
  "core/lib/dhcp_frame.xsh",
  "core/lib/text_input.xsh",
  "core/tests/test-sha512sum.xsh",
  "core/tests/test-touch.xsh",
  "core/tests/test-host.xsh",
]

## Measured `tree-memory` containers after the discarded warm-up.
export const tree_rounds = 5

## Measured corpus passes of a tooling workload.
export const tooling_samples = 21

## Discarded corpus passes before the measured ones.
export const tooling_warmup = 5

## The smallest anchor tolerance, as a fraction of the anchor value.
export const minimum_tolerance = 0.05

## Variables every measured child gets, whatever the caller sets: measured
## runs prepare from source rather than from a prepared-program cache.
export const fresh_environment: Map[Str] = {XSH_PREPARED_CACHE: "off"}

## One finished tooling child.
export type ToolRun = {status: Int, stdout: Bytes, stderr: Bytes}

## A workload's verdict against its anchor, with the reason when inconclusive.
export type Verdict = {verdict: Str, reason: Str?}

## The exact stdout of the tree-memory pipeline fixture for 16 lines.
export pure tree_output() -> Bytes {
  bytes.from_text([f"probe {index}\n" for index in range(16)].join(""))
}

## Whether a tree-memory run printed exactly the expected lines and nothing else.
export pure tree_complete(status: Int, stdout: Bytes, stderr: Bytes) -> Bool {
  status == 0 and stdout == tree_output() and stderr.is_empty()
}

## Whether every tooling run in a pass succeeded with an empty stdout and one
## summary line on stderr, and the pass ran `expected` files.
export pure tooling_complete(mode: Str, expected: Int, results: List[ToolRun]) -> Result[Bool, Error] {
  let report = regex.compile(
    f"^xsht {mode}: 1 file in [0-9.]+s \\(thread time by stage: [^\\n]+\\)\\n$",
  )?
  return Ok(false) unless results.len() == expected
  for result in results {
    return Ok(false) unless result.status == 0 and result.stdout.is_empty()
    if let Ok(text) = result.stderr.utf8() {
      return Ok(false) unless report.matches(text)
    } else {
      return Ok(false)
    }
  }

  Ok(true)
}

## Whether `sizes` names exactly the three products, each with a positive size.
export pure products_complete(sizes: Map[Int]) -> Bool {
  return false unless (sizes.keys() |> sort) == (products |> sort)
  for size in sizes.values() {
    return false unless size > 0
  }

  true
}

# The median of a non-empty sample, as Python's statistics.median: the middle
# value or the mean of the two middle values.
pure float_median(values: List[Float]) -> Result[Float, Error] {
  guard ! values.is_empty() else { fail "median of an empty sample" }
  var sorted = []
  for value in values {
    var index = sorted.len()
    while index > 0 and sorted[index - 1] > value {
      index -= 1
    }

    sorted = [@sorted |> take(index), value, @sorted |> drop(index)]
  }

  let middle = sorted.len() / 2
  return Ok(sorted[middle]) when sorted.len() % 2 == 1
  Ok((sorted[middle - 1] + sorted[middle]) / 2.0)
}

## The median absolute deviation of `samples` relative to their median.
export pure relative_spread(samples: List[Float]) -> Result[Float, Error] {
  let middle = float_median(samples)?
  float_median([(sample - middle).abs() for sample in samples])? / middle
}

## Three times the samples' relative spread, rounded to four places and at
## least the minimum tolerance; the minimum when there are no samples.
export pure anchor_tolerance(samples: List[Float]?) -> Result[Float, Error] {
  let observed = samples ?? []
  return Ok(minimum_tolerance) when observed.is_empty()
  let scaled = (3.0 * relative_spread(observed)? * 10000.0).round()?.float() / 10000.0
  Ok(if scaled > minimum_tolerance { scaled } else { minimum_tolerance })
}

# Python's integer median for an odd count keeps the middle peak an Int.
pure middle_peak(peaks: List[Int]) -> Any {
  let sorted = peaks |> sort
  return sorted[sorted.len() / 2] when sorted.len() % 2 == 1
  (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]).float() / 2.0
}

## Combines the measured tree-memory rounds into one result: the first round's
## fields with the median peak, every peak and the combined scope.
export pure combine_tree_rounds(rounds: List[Map[Any]]) -> Result[Map[Any], Error] {
  guard rounds.len() == tree_rounds else {
    fail f"expected {tree_rounds} measured tree rounds, got {rounds.len()}"
  }
  let peaks = [(round.get("value") ?? null).require(Int)? for round in rounds]
  var combined = rounds[0]
  combined["value"] = middle_peak(peaks)
  combined["samples_bytes"] = peaks
  combined["scope"] = f"median of {tree_rounds} fresh container cgroup v2 peaks after one discarded warm-up container, including workload tree and XSH driver"
  Ok(combined)
}

# A JSON number as a Float; null for anything else, Booleans included.
pure number(value: Any) -> Float? {
  match value {
    whole is Int => whole.float()
    fraction is Float => fraction
    else => null
  }
}

# A decoded JSON object, or null for any other value.
pure object(value: Any) -> Map[Any]? {
  if let fields is Map[Any] = value {
    fields
  } else {
    null
  }
}

# Python truthiness of a decoded JSON value.
pure truthy(value: Any) -> Bool {
  match value {
    _ is Null => false
    flag is Bool => flag
    whole is Int => whole != 0
    fraction is Float => fraction != 0.0
    text is Str => text != ""
    items is List[Any] => ! items.is_empty()
    fields is Map[Any] => ! fields.keys().is_empty()
    else => true
  }
}

## Judges `value` against its anchor. Inconclusive when the host was not ready,
## the anchor is missing or malformed, or (with `host`) it was taken on
## another host; otherwise within budget or a regression.
export pure verdict(value: Float, anchor: Any, host_ready: Bool, host: Str? = null) -> Verdict {
  var reasons = []
  reasons += ["host readiness check failed"] unless host_ready
  reasons += ["anchor missing"] when anchor is Null
  return Verdict(verdict: "inconclusive", reason: reasons.join("; ")) unless reasons.is_empty()
  let invalid = Verdict(verdict: "inconclusive", reason: "invalid anchor")
  guard let fields = object(anchor) else { return invalid }
  for key in ["commit", "host", "date"] {
    return invalid unless truthy(fields.get(key) ?? null)
  }

  let anchored = number(fields.get("value") ?? null)
  let tolerance = number(fields.get("tolerance") ?? null)
  guard let anchored_value = anchored else { return invalid }
  guard let tolerance_value = tolerance else { return invalid }
  return invalid unless anchored_value > 0.0 and tolerance_value >= 0.0 and tolerance_value < 1.0
  if let expected_host = host {
    let anchor_host = (fields.get("host") ?? null).require(Str) ?? ""
    return Verdict(verdict: "inconclusive", reason: "anchor host differs") unless anchor_host == expected_host
  }

  let in_budget = value <= anchored_value * (1.0 + tolerance_value)
  Verdict(verdict: if in_budget { "within budget" } else { "regression" }, reason: null)
}

## A file's path and SHA-256, as a result records each measured binary.
export proc identity(file: Path) -> Result[Map[Str], Error] {
  Ok({path: file.display(), sha256: hash.sha256(file)?.hex()})
}

# Captured output for an error message: the text when it is UTF-8, else its
# byte count.
pure shown(data: Bytes) -> Str {
  if let Ok(text) = data.utf8() {
    json.encode(text) ?? text
  } else {
    f"<{data.len()} bytes>"
  }
}

# Runs the tree-memory fixture once and reads the container's cgroup peak.
proc measure_tree(product_dir: Path, root: Path, cgroup_peak: Path) -> Result[Map[Any], Error] {
  let xsh = fp"{product_dir}/xsh"
  let fixture = fp"{root}/dev/performance/fixtures/core-cases/pipeline.xsh"
  let launched = env (fresh_environment) {
    run.capture --bytes $xsh $fixture -- 16
  }?
  let status = launched.status.shell_code()?
  guard tree_complete(status, launched.stdout, launched.stderr) else {
    fail f"tree oracle failed: status={status} stdout={shown(launched.stdout)} stderr={shown(launched.stderr)}"
  }
  let peak = cgroup_peak.read_text()?.trim() as Int
  guard peak > 0 else { fail "invalid cgroup memory peak" }
  Ok({
    value: peak,
    unit: "bytes",
    scope: "fresh container cgroup v2 including workload tree and XSH driver",
    completed_lines: 16,
  })
}

# Runs the corpus through `xsht MODE` for the warm-up and measured passes.
proc measure_tooling(mode: Str, product_dir: Path, root: Path) -> Result[Map[Any], Error] {
  let xsht = fp"{product_dir}/xsht"
  var samples_ns = []
  for index in range(tooling_warmup + tooling_samples) {
    let started = time.monotonic()?
    let results: List[ToolRun] = collect {
      for file in corpus {
        let target = fp"{root}/{file}"
        let launched = env (fresh_environment) {
          run.capture --bytes $xsht $mode $target
        }?
        yield ToolRun(status: launched.status.shell_code()?, stdout: launched.stdout, stderr: launched.stderr)
      }
    }

    let elapsed = time.monotonic()? - started
    guard tooling_complete(mode, corpus.len(), results) else {
      let runs = [f"({result.status}, {shown(result.stdout)}, {shown(result.stderr)})" for result in results].join(", ")
      fail f"{mode} oracle failed: [{runs}]"
    }
    samples_ns += [elapsed] when index >= tooling_warmup
  }

  let samples = [sample.float() / 1000000000.0 for sample in samples_ns]
  let middle = float_median(samples)?
  Ok({
    value: middle,
    unit: "seconds per corpus",
    samples_seconds: samples,
    files: corpus,
    completed_files: corpus.len(),
    expected_findings: 0,
    files_per_second: corpus.len().float() / middle,
  })
}

# Sums the products' ELF sizes.
proc measure_artifacts(product_dir: Path) -> Result[Map[Any], Error] {
  var sizes: Map[Int] = {}
  for product in products {
    let file = fp"{product_dir}/{product}"
    guard file.read_prefix(4)? == b"\x7fELF" else { fail f"{product}: not an ELF product" }
    sizes[product] = fs.stat(file)?.size
  }

  guard products_complete(sizes) else { fail "artifact oracle failed" }
  var total = 0
  for size in sizes.values() {
    total += size
  }

  Ok({
    value: total,
    unit: "bytes",
    scope: "sum of unstripped release xsh, xsht and xshi ELF files",
    product_bytes: sizes,
  })
}

## Measures one qualified workload against the products in `product_dir`,
## with fixtures under `root`. `cgroup_peak` is the container's peak memory
## file that tree-memory reads.
export proc measure(
  name: Str,
  product_dir: Path,
  root: Path,
  cgroup_peak: Path = p"/sys/fs/cgroup/memory.peak",
) -> Result[Map[Any], Error] {
  match name {
    "tree-memory" => measure_tree(product_dir, root, cgroup_peak)
    "tooling-check" => measure_tooling("check", product_dir, root)
    "tooling-lint" => measure_tooling("lint", product_dir, root)
    "artifact-size" => measure_artifacts(product_dir)
    else => fail f"unknown workload {name}"
  }
}

## The products a workload measures, whose identities its result records.
export pure measured_products(name: Str) -> List[Str] {
  match name {
    "artifact-size" => products
    "tree-memory" => ["xsh"]
    else => ["xsht"]
  }
}

proc main(...arguments: List[Str]) {
  guard arguments.len() == 3 else {
    eprint "usage: qualified_bench.xsh -- WORKLOAD PRODUCTS OUTPUT"
    exit 2
  }
  let product_dir = fp"{arguments[1]}"
  let root = process.script_path()?.parent().parent().parent()
  var result = measure(arguments[0], product_dir, root)?
  result["binaries"] = [identity(fp"{product_dir}/{product}")? for product in measured_products(arguments[0])]
  fp"{arguments[2]}".write(json.encode(result, pretty: true)? + "\n")
  print (json.encode(result)?)
}
