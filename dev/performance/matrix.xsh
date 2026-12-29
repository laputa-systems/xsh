##! The workload and oracle matrix: which workloads exercise which production
##! activities, which checks judge them, and which gaps remain. `markdown`
##! renders `dev/performance/MATRIX.md`; `validate` checks that every source
##! file and location the rows name exists, and with a Laputa checkout that
##! the copied oracle fixtures in `dev/performance/oracle_mutants` still match
##! their Laputa sources.
##!
##!     xsh dev/performance/cli/matrix.xsh -- (--check | --markdown) [--laputa PATH]

## One workload row: its family, ID, defining source location, the production
## activity it represents, its input regimes, its oracle, the oracle's
## strength (`strong` or `weak`), its use and whether it is held out.
export type Workload = {
  family: Str,
  name: Str,
  location: Str,
  activity: Str,
  regime: Str,
  oracle: Str,
  strength: Str,
  usage: Str,
  held: Bool,
}

## A missing workload or oracle in a family, and why it matters.
export type Gap = {family: Str, missing: Str, reason: Str}

## How many source references `validate` checked, and how many name Laputa
## files it could not check without a Laputa checkout.
export type Checked = {checked: Int, unchecked: Int}

## A row or reference that fails validation; the message names it.
export error MatrixError = Invalid

## The workload families, in the order the summary lists them.
export const FAMILIES = [
  "preparation and checking",
  "text and filesystem processing",
  "structured data",
  "build orchestration",
  "parallel work",
  "long-running services",
  "deployment boundaries",
]

## The workloads, in the order the matrix lists them.
export const WORKLOADS: List[Workload] = [

  Workload(
    family: "preparation and checking",
    name: "frontend-inference",
    location: "dev/performance/inference_workloads.xsh:343",
    activity: "XSH checker and imported modules; representative of checking core and Laputa pm",
    regime: "52 generated annotated and reduced cases, 64–512 units, chains, records, diamonds and generics",
    oracle: "inference_measurement.validate_output checks status, exact stdout, stderr and effects; depth 512 expects a semantic rejection",
    strength: "strong",
    usage: "correctness and diagnostic; no accepted current timing",
    held: false,
  ),

  Workload(
    family: "preparation and checking",
    name: "profile-portfolio",
    location: "dev/performance/profile_bench.xsh:457",
    activity: "ordinary and profiled execution across the frozen workload registry",
    regime: "startup, streaming, core commands, package fixtures and optional Laputa entry points",
    oracle: "exact output, status, stderr and effects plus complete profile and attribution validation",
    strength: "strong",
    usage: "diagnostic; five paired samples and first pair",
    held: false,
  ),

  Workload(
    family: "preparation and checking",
    name: "prepared-closure-{static,dynamic}",
    location: "dev/performance/closure_rows.xsh:23",
    activity: "short commands over a 40-module import closure and 64 module.load plugins under the prepared-entry cache",
    regime: "generated 8-leaf, 16-intermediate, 16-command diamond closure at 24 helpers per module; cache off, empty miss, primed hit, value-edited leaf and comment-edited leaf",
    oracle: "closure_fixture computes the exact record (and every plugin record plus the aggregate) from the seeded specification; each sample also proves its cache state from the cache directory before and after the run",
    strength: "strong",
    usage: "diagnostic; raw paired samples with user instructions, CPU, single-process peak RSS and cache size",
    held: false,
  ),

  Workload(
    family: "preparation and checking",
    name: "tooling-check",
    location: "dev/performance/qualified_bench.xsh:15",
    activity: "xsht check on core/lib/search.xsh, dhcp_frame.xsh and text_input.xsh",
    regime: "fixed three-file corpus; sequential",
    oracle: "tooling_complete requires zero status, empty stdout and a check summary for each file; it does not compare semantic facts",
    strength: "weak",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "compression-gzip-zstd",
    location: "dev/performance/compression/shootout.xsh:1",
    activity: "file publication and stream compression of package data",
    regime: "tiny recipe, mixed logs, Mesa tar and held-out source package and packed Mesa archive",
    oracle: "independent decode, exact plaintext and frame checks, cross-product decode of identical streams, file mode and timestamp checks",
    strength: "strong",
    usage: "comparative performance benchmark with first and warm operation samples",
    held: true,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "core-wc-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:231",
    activity: "core/wc.xsh line counting",
    regime: "64 KiB, 1 MiB, 16 MiB; repeated text, NUL and invalid UTF-8",
    oracle: "equivalent checks exact line count and path, zero status, no stderr, timeout or working-directory effects",
    strength: "strong",
    usage: "correctness and diagnostic; native and Python comparators via core_bench --comparators",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "core-sort-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:238",
    activity: "core/sort.xsh numeric key ordering",
    regime: "256, 2048, 16384 reversed tab-separated records",
    oracle: "equivalent checks all exact sorted bytes, status, stderr, timeout and working-directory effects",
    strength: "strong",
    usage: "correctness and diagnostic; native and Python comparators via core_bench --comparators",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "core-awk-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:243",
    activity: "grouped text aggregation through core/awk.xsh and direct XSH",
    regime: "256, 2048, 16384 reversed records across 13 groups; the same input bytes go to XSH-hosted AWK, direct XSH, Python and native AWK",
    oracle: "an independently computed shared oracle checks exact count, sum and two group counts, status, stderr, timeout and working-directory effects for all four implementations",
    strength: "strong",
    usage: "correctness and diagnostic; four-way comparators via core_bench --comparators",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "core-traversal-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:248",
    activity: "fs.walk used by XSH filesystem scripts",
    regime: "32, 256, 2048 files, hidden paths, ignore file and three links",
    oracle: "equivalent checks ordered path, kind and file size for every entry, status, stderr, timeout and working-directory effects",
    strength: "strong",
    usage: "correctness and diagnostic; no accepted current timing",
    held: true,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "core-scan-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:261",
    activity: "file checks of the fleet's Git hook: name and content expressions, JSON, TOML and YAML parsing, and case conflicts against the whole listing",
    regime: "5, 256 and 12288 selected files of 1 to 3 KiB from a listing of 12288; planted key headers and malformed JSON; no Git",
    oracle: "equivalent checks every reported file, the file count and the bytes read, status, stderr, timeout and working-directory effects; a test adds case conflicts",
    strength: "strong",
    usage: "correctness and diagnostic; no accepted current timing",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "consolidation-directory",
    location: "dev/performance/workloads.xsh:198",
    activity: "bench/consolidation/xsh/directory.xsh package-tree scan",
    regime: "package fixtures at common and 16384–65536 row sizes; warm filesystem",
    oracle: "equivalent checks exact fixture stdout, status, stderr, timeout and working-directory effects",
    strength: "strong",
    usage: "performance benchmark; demanding sizes unqualified",
    held: false,
  ),

  Workload(
    family: "text and filesystem processing",
    name: "fingerprint-{tree,manifest}",
    location: "dev/performance/fingerprint.xsh:384",
    activity: "usr sync ownership fingerprint and Laputa pm confined per-file SHA-256 (XSH-241)",
    regime: "one 150 MiB file with a 16 MiB control, 2,400 files of 64 KiB, a metadata tree with modes, directories and internal, dangling and outside links, and a standalone sparse file",
    oracle: "an independent streaming SHA-256 oracle over the canonical encoding checks the exact digest or ordered manifest, exit and stderr; mode, content and link-target witnesses must change every consumer row with the oracle",
    strength: "strong",
    usage: "correctness and diagnostic; instruction, RSS and scratch rows decide XSH-241",
    held: false,
  ),

  Workload(
    family: "structured data",
    name: "core-json-{small,medium,large}",
    location: "dev/performance/core_cases.xsh:226",
    activity: "json.decode and typed records used in Laputa package metadata",
    regime: "256, 2048, 16384 ordered records with index, label and modular values",
    oracle: "fixture asserts each index, label and value; equivalent checks exact count and sum, status, stderr, timeout and effects",
    strength: "strong",
    usage: "correctness and diagnostic; no accepted current timing",
    held: false,
  ),

  Workload(
    family: "structured data",
    name: "consolidation-json",
    location: "dev/performance/workloads.xsh:198",
    activity: "bench/consolidation/xsh/json.xsh package metadata processing",
    regime: "common and 16384–65536 synthetic package records with a duplicate and an insertion",
    oracle: "equivalent checks exact fixture stdout, status, stderr, timeout and working-directory effects",
    strength: "strong",
    usage: "performance benchmark; demanding sizes unqualified",
    held: true,
  ),

  Workload(
    family: "build orchestration",
    name: "warm-rebuild",
    location: "laputa:bench/registry.xsh:15",
    activity: "Laputa pm/execute.xsh rebuilds the baselayout and xsh closure",
    regime: "five rounds, warm artifacts, one build job",
    oracle: "build_oracle requires nonempty plan, no build start, done or failure lines, and exactly one reuse-count line matching plan length",
    strength: "strong",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "build orchestration",
    name: "make-graph",
    location: "laputa:bench/registry.xsh:11",
    activity: "Laputa packages/linux/kbuild.xsh and make task execution",
    regime: "synthetic small and medium kernel graphs with two workers, fresh, reused and one changed source",
    oracle: "pyramid_graph_behavior checks task dependencies, outputs, reuse counts and changed-source invalidation; mutation calibration outstanding",
    strength: "weak",
    usage: "correctness and harness case",
    held: true,
  ),

  Workload(
    family: "parallel work",
    name: "artifact-hashes",
    location: "dev/performance/par_map/artifact-hashes.xsh:1",
    activity: "ordered SHA-256 inventory of package payloads on a warm filesystem",
    regime: "1 versus 8 workers, 16 files of 64 KiB or 16 MiB each, or one 64 MiB and fifteen 256 KiB files",
    oracle: "core_bench.measure checks all 16 digests from hashlib in input order, exit, stderr and working-directory effects",
    strength: "strong",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "parallel work",
    name: "kbuild-parallel-archive-analysis",
    location: "dev/performance/laputa_plan.xsh:58",
    activity: "Laputa packages/linux/kbuild-archive-analysis-worker.xsh archive planning",
    regime: "three object inputs, serial versus two workers",
    oracle: "native test compares archives, links, generated and missing objects; its archive equality rejects a dropped archive. Task ordering, arguments and dependencies are not mutation-calibrated",
    strength: "strong",
    usage: "correctness and harness case",
    held: true,
  ),

  Workload(
    family: "parallel work",
    name: "make-graph",
    location: "laputa:packages/linux/tests/pyramid.xsh:200",
    activity: "Laputa make task execution and kernel archive graph",
    regime: "two workers; selected closure, full build, reuse, changed source",
    oracle: "native test checks exact archive contents and per-task execution counts; mutation calibration outstanding",
    strength: "weak",
    usage: "correctness and harness case",
    held: true,
  ),

  Workload(
    family: "parallel work",
    name: "worker-dag-{jobs-1,jobs-4}",
    location: "dev/performance/worker_dag.xsh:217",
    activity: "an XSH driver in the shape of Laputa pm/execute.xsh starting a fresh XSH worker per uncached task under the prepared-entry cache",
    regime: "16-task graph of 8 leaves, 4 pairs, 2 quarters, a final and an independent task over a generated 34-module closure; cache off, empty shared cache, primed hit, all outputs current, four outputs missing and an edited import, each at jobs 1 and 4",
    oracle: "an independent Python model of every output and receipt plus the exact launched set, dependency order from driver and worker intervals, at most jobs live and observed overlap at jobs 4; cache state proven from the directory before and after; untimed barrier and failed-leaf controls",
    strength: "strong",
    usage: "diagnostic; one run per row with user instructions over the process tree, CPU, single-process peak RSS and cache size",
    held: false,
  ),

  Workload(
    family: "long-running services",
    name: "xinit-service-start",
    location: "laputa:bench/registry.xsh:19",
    activity: "Laputa xinit service scanner starts a notify service",
    regime: "five rounds in a disposable container, one service",
    oracle: "service_oracle checks old service down, new running and ready PID equals notifier; runner checks scanner and container cleanup",
    strength: "strong",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "deployment boundaries",
    name: "world-plan",
    location: "laputa:bench/registry.xsh:14",
    activity: "Laputa pm catalog and repo plan",
    regime: "five offline world plans for x86_64-linux-musl",
    oracle: "plan_oracle checks sorted package inventory and nonempty nodes, then stable plan digest across rounds; first digest is not independent",
    strength: "weak",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "deployment boundaries",
    name: "mirror-publish",
    location: "laputa:bench/registry.xsh:17",
    activity: "Laputa mirror publishes a package plan",
    regime: "five rounds against a private mirror and existing artifacts",
    oracle: "publish_oracle compares plan keys, row count, proof and fetched payload digests to local store; cleanup checked separately",
    strength: "weak",
    usage: "performance benchmark; mutation calibration outstanding",
    held: false,
  ),

  Workload(
    family: "deployment boundaries",
    name: "root-compose",
    location: "laputa:bench/registry.xsh:16",
    activity: "Laputa pm/root.xsh composes a root",
    regime: "five rounds, baselayout and xsh closure, warm artifacts",
    oracle: "root_oracle compares payload artifact keys and package names and requires nonempty entries; it does not compare every installed byte",
    strength: "weak",
    usage: "performance benchmark",
    held: false,
  ),

  Workload(
    family: "deployment boundaries",
    name: "profile-ready",
    location: "laputa:bench/registry.xsh:18",
    activity: "Laputa profiles/qemu-tinyland-ghostty.xsh boot",
    regime: "five x86_64 KVM and virgl boots",
    oracle: "boot_oracle checks readiness marker and absence of failure marker; process group cleanup checked separately",
    strength: "weak",
    usage: "performance benchmark",
    held: true,
  ),

]

## Source files the workloads exercise; `laputa:` names a file in a Laputa
## checkout.
export const SOURCE_FILES = [
  "core/wc.xsh",
  "core/sort.xsh",
  "core/awk.xsh",
  "core/lib/search.xsh",
  "core/lib/dhcp_frame.xsh",
  "core/lib/text_input.xsh",
  "dev/performance/inference_measurement.xsh",
  "bench/consolidation/xsh/directory.xsh",
  "bench/consolidation/xsh/json.xsh",
  "laputa:pm/execute.xsh",
  "laputa:pm/root.xsh",
  "laputa:packages/linux/kbuild.xsh",
  "laputa:packages/linux/kbuild-archive-analysis-worker.xsh",
  "laputa:packages/linux/tests/pyramid.xsh",
  "laputa:packages/linux/tests/main.xsh",
  "laputa:profiles/qemu-tinyland-ghostty.xsh",
  "laputa:bench/support.sh",
  "laputa:bench/scenario_lib.xsh",
]

## Missing workloads and oracles, in the order the matrix lists them.
export const GAPS: List[Gap] = [

  Gap(
    family: "preparation and checking",
    missing: "Semantic checking oracle for real corpora",
    reason: "A successful check summary does not prove inferred facts or diagnostics are correct.",
  ),

  Gap(
    family: "text and filesystem processing",
    missing: "Byte content and broad skew coverage",
    reason: "Traversal checks sizes and names rather than file contents; generated inputs do not represent all real distributions.",
  ),

  Gap(
    family: "structured data",
    missing: "Corruption preserving aggregate values",
    reason: "The JSON output check alone cannot detect compensating changes; the fixture assertions cover the generated records.",
  ),

  Gap(
    family: "build orchestration",
    missing: "Package build throughput",
    reason: "Warm reuse at one job does not measure building packages or concurrent throughput.",
  ),

  Gap(
    family: "build orchestration",
    missing: "Graph mutation calibration",
    reason: "The native graph oracle has not been fed a stale reuse mutant in this matrix.",
  ),

  Gap(
    family: "parallel work",
    missing: "Calibrated representative parallel benchmark",
    reason: "The archive equality rejects a dropped item, but task-order and graph checks lack mutation calibration and a performance baseline; upstream consumption, failure selection and cleanup need coverage.",
  ),

  Gap(
    family: "long-running services",
    missing: "Sustained load and shutdown",
    reason: "A one-service startup does not measure steady-state throughput, tail latency or long-lived resource cleanup.",
  ),

  Gap(
    family: "deployment boundaries",
    missing: "Install, remove and generation-switch latency",
    reason: "Root composition does not measure PM installation, removal or activation transitions.",
  ),

  Gap(
    family: "deployment boundaries",
    missing: "Independent world-plan and boot behavior oracles",
    reason: "A self-consistent plan digest and readiness marker can accept a consistently wrong plan or unusable system.",
  ),

  Gap(
    family: "deployment boundaries",
    missing: "Mirror and root mutation calibration",
    reason: "The available checks have not been tested here against dropped artifacts or incorrect installed content.",
  ),

  Gap(
    family: "preparation and checking",
    missing: "Historical held-out provenance",
    reason: "The held-out selections in this matrix are reserved for future tuning; prior tuning history is not established.",
  ),

]

## The command-line options: `mode` is `check`, `markdown` or `help`.
export type Options = {mode: Str, laputa: Path?}

## A refused command line; the message is the argparse-style error.
export error UsageError = Refused

## The usage line of the entry script.
export const USAGE = "usage: matrix.xsh [-h] (--check | --markdown) [--laputa LAPUTA]"

## The help text of the entry script.
export const HELP = """usage: matrix.xsh [-h] (--check | --markdown) [--laputa LAPUTA]

options:
  -h, --help       show this help message and exit
  --check
  --markdown
  --laputa LAPUTA
"""

const LAPUTA = "laputa:"

# The oracle fixture copies, each with its Laputa source file and the markers
# that bound the copied text.
type FixtureCopy = {name: Str, source: Str}

const FIXTURE_COPIES: List[FixtureCopy] = [
  FixtureCopy(name: "build_oracle.sh", source: "bench/support.sh"),
  FixtureCopy(name: "parallel_assertions.xsh", source: "packages/linux/tests/main.xsh"),
  FixtureCopy(name: "service_oracle.xsh", source: "bench/scenario_lib.xsh"),
]

proc is_file(file: Path) [fs, error] -> Result[Bool, Error] {
  Ok(file.exists()? and file.is_file()?)
}

# The file a reference names: under the Laputa checkout for a `laputa:` prefix,
# otherwise under the repository. Null when it names Laputa and no checkout
# was given.
pure resolve(root: Path, laputa: Path?, reference: Str) -> Path? {
  if reference.starts_with(LAPUTA) {
    let rest = reference.byte_slice(LAPUTA.byte_len(), length: reference.byte_len() - LAPUTA.byte_len())
    if laputa == null { null } else { fp"{laputa}/{rest}" }
  } else {
    fp"{root}/{reference}"
  }
}

pure all_digits(text: Str) -> Bool {
  for ch in text {
    return false when ch < "0" or ch > "9"
  }

  ! text.is_empty()
}

# Python's `str.index`: the byte offset of the first occurrence at or after
# `start`, or an error naming what is missing.
pure find_index(text: Str, needle: Str, start = 0) -> Result[Int, Error] {
  let found = text.find(needle, start:)
  guard found != null else { return Err(MatrixError.Invalid(f"substring not found: {needle}")) }
  Ok(found)
}

pure between(text: Str, start: Int, end: Int) -> Str {
  if end <= start { "" } else { text.byte_slice(start, length: end - start) }
}

# The text each fixture copies from its Laputa source.
proc expected_copy(laputa: Path, copy: FixtureCopy) [fs, error] -> Result[Str, Error] {
  let text = fp"{laputa}/{copy.source}".read_text()?
  match copy.name {
    "build_oracle.sh" => between(text, find_index(text, "build_oracle() {")?, find_index(text, "root_oracle() {")?)
    "parallel_assertions.xsh" => {
      let start = find_index(text, "test test_kbuild_parallel_archive_analysis_matches_serial")?
        |> find_index(text, "    assert parallel.archives == serial.archives", start: _)?
      find_index(text, "    assert parallel.tasks.len()", start:)? |> between(text, start, _)
    }
    else => {
      # Copy the status type and both functions, not the intervening boot and plan helpers.
      let state = find_index(text, "export type ServiceState =")?
      let fields = find_index(text, "## Read the oracle fields", start: state)?
      let oracle = find_index(text, "export pure service_oracle(", start: fields)?
      let end = find_index(text, "\n}\n", start: oracle)? + 3
      between(text, 0, find_index(text, "\n\n", start: state)? + 2) + between(text, fields, end)
    }
  }
}

## Checks every row, every source file and source location the rows name,
## and the family coverage. Locations under `laputa:` are checked against the
## `laputa` checkout when one is given, together with the provenance of the
## oracle fixture copies; otherwise they are counted as unchecked.
export proc validate(root: Path, laputa: Path? = null) [fs, error] -> Result[Checked, Error] {
  var checked = 0
  var unchecked = 0
  for source in SOURCE_FILES {
    let target = resolve(root, laputa, source)
    if target == null {
      unchecked += 1
      continue
    }

    guard is_file(target) else { return Err(MatrixError.Invalid(f"missing source file: {source}")) }
    checked += 1
  }

  var ids = []
  for row in WORKLOADS {
    let id = f"{row.family}\n{row.name}"
    guard row.family in FAMILIES and id not in ids else {
      return Err(MatrixError.Invalid(f"invalid family or duplicate workload: {row.family} {row.name}"))
    }

    ids += [id]
    let complete = [row.name, row.activity, row.regime, row.oracle, row.usage] |> all { ! .is_empty() }
    guard complete and row.strength in ["strong", "weak"] else {
      return Err(MatrixError.Invalid(f"incomplete workload: {row.name}"))
    }

    let parts = row.location.split(":")
    guard parts.len() > 1 else { return Err(MatrixError.Invalid(f"invalid source location: {row.location}")) }
    let source = parts[..-1].join(":")
    let line = parts[-1]
    guard all_digits(line) and line as Int > 0 else {
      return Err(MatrixError.Invalid(f"invalid source location: {row.location}"))
    }

    let target = resolve(root, laputa, source)
    if target == null {
      unchecked += 1
      continue
    }

    guard is_file(target) and line as Int <= target.read_lines()?.len() else {
      return Err(MatrixError.Invalid(f"invalid source location: {row.location}"))
    }

    checked += 1
  }

  for gap in GAPS {
    guard gap.family in FAMILIES and ! gap.missing.is_empty() and ! gap.reason.is_empty() else {
      return Err(MatrixError.Invalid(f"invalid gap: {gap.family} {gap.missing}"))
    }
  }

  let covered = [row.family for row in WORKLOADS] + [gap.family for gap in GAPS]
  guard FAMILIES |> all { |family| family in covered } else { return Err(MatrixError.Invalid("family coverage incomplete")) }
  if laputa != null {
    for copy in FIXTURE_COPIES {
      let fixture = fp"{root}/dev/performance/oracle_mutants/{copy.name}".read_text()?
      guard fixture == expected_copy(laputa, copy)? else {
        return Err(MatrixError.Invalid(f"Laputa oracle fixture differs: {copy.name}"))
      }
    }
  }

  Checked(checked:, unchecked:)
}

pure count(rows: List[Str], family: Str) -> Int {
  rows |> where . == family |> count()
}

## The per-family table of workloads, weak oracles, held-out workloads and
## gaps, as Markdown without a final newline.
export pure summary() -> Str {
  let workloads = [row.family for row in WORKLOADS]
  let weak = [row.family for row in WORKLOADS if row.strength == "weak"]
  let held = [row.family for row in WORKLOADS if row.held]
  let gaps = [gap.family for gap in GAPS]
  let rows = [
    "| Family | Workloads | Weak oracles | Held out | Gaps |",
    "| --- | ---: | ---: | ---: | ---: |",
    @[
      f"| {family} | {count(workloads, family)} | {count(weak, family)} | {count(held, family)} | {count(gaps, family)} |"
      for family in FAMILIES
    ],
  ]
  rows.join("\n")
}

## The whole matrix document, `dev/performance/MATRIX.md`.
export pure markdown() -> Str {
  let intro = [
    "# Workload and oracle matrix",
    "",
    "This reference maps existing workloads to production activities and their actual checks. Strong means the named check rejects a representative mutant, not that it proves all behavior. Weak includes uncalibrated checks. Held-out cases are reserved for future tuning, not a claim about past use. Performance benchmark identifies an accepted benchmark definition, not a current measurement.",
    "",
    "Oracle fixtures copy the build, archive comparison and service checks from Laputa `bench/support.sh`, `packages/linux/tests/main.xsh` and `bench/scenario_lib.xsh`; `--check --laputa PATH` checks their provenance against the checkout.",
    "",
    summary(),
    "",
    "## Workloads",
    "",
    "| Family | ID and definition | Production activity | Input regimes | Oracle | Strength | Use | Held out |",
    "| --- | --- | --- | --- | --- | --- | --- | --- |",
  ]
  let workloads = [
    f"| {row.family} | {row.name} ({row.location}) | {row.activity} | {row.regime} | {row.oracle} | {row.strength} | {row.usage} | {if row.held { "yes" } else { "no" }} |"
    for row in WORKLOADS
  ]
  let gaps = [
    "",
    "## Gaps",
    "",
    "| Family | Missing workload or oracle | Why it matters |",
    "| --- | --- | --- |",
    @[f"| {gap.family} | {gap.missing} | {gap.reason} |" for gap in GAPS],
  ]
  [@intro, @workloads, @gaps].join("\n") + "\n"
}

## Parses the arguments as the Python entry's argparse parser did: exactly
## one of `--check` and `--markdown`, and an optional `--laputa PATH`.
export pure parse_args(argv: List[Str]) -> Result[Options, Error] {
  var mode = ""
  var laputa = null
  var position = 0
  let unknown: List[Str] = collect {
    while position < argv.len() {
      let word = argv[position]
      position += 1
      if word == "-h" or word == "--help" {
        return Ok(Options(mode: "help", laputa:))
      } else if word == "--check" or word == "--markdown" {
        let chosen = word.byte_slice(2, length: word.byte_len() - 2)
        if mode != "" and mode != chosen {
          return Err(UsageError.Refused(f"argument {word}: not allowed with argument --{mode}"))
        }

        mode = chosen
      } else if word == "--laputa" {
        if position >= argv.len() or (argv[position].starts_with("-") and argv[position] != "-") {
          return Err(UsageError.Refused("argument --laputa: expected one argument"))
        }

        laputa = fp"{argv[position]}"
        position += 1
      } else if word.starts_with("--laputa=") {
        laputa = fp"{word.byte_slice(9, length: word.byte_len() - 9)}"
      } else {
        yield word
      }
    }
  }

  if mode == "" { return Err(UsageError.Refused("one of the arguments --check --markdown is required")) }
  if ! unknown.is_empty() { return Err(UsageError.Refused(f"unrecognized arguments: {unknown.join(" ")}")) }
  Options(mode:, laputa:)
}
