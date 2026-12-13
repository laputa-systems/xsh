##! The Laputa host adapter: runs the exact XSHT tests of one Laputa scenario in
##! a confined container and reconciles their event stream.
##!
##!     xsh dev/performance/laputa_plan.xsh -- --owner XSH --observe LAPUTA --observer XSH
##!     xsh dev/performance/laputa_plan.xsh -- --case ID --owner XSH --observe LAPUTA \
##!       --xsh XSH --observer XSH --xsht XSHT [--xshi XSHI] --scratch DIR --image sha256:... \
##!       [--platform linux/amd64] --xsh-source DIGEST --laputa-source DIGEST
##!
##! Without `--xsh` it prints the source digest of the `--observe` checkout,
##! which `dev/gate_source.xsh` of the `--owner` checkout computes. With the
##! products it runs the selected tests under the shared native lease in a
##! network-disabled, read-only container, observes both checkouts and the
##! product bytes and modes before and after, and exits with the verdict:
##! 0 passed, 1 failed, 2 incomplete, 130 cancelled. A container whose removal
##! cannot be proven keeps the lease's cleanup quarantine and its scratch.
##!
##! This replaces `laputa_plan.py`. It needs no Python: the result checks of
##! `results.py` and the owned-container cleanup of `check.py` that it used are
##! private parts of this module.

use leases

## The default scenario: the pure PM task graph planning contract.
export const CASE = "laputa/pm.make/plan"

## The tests of `CASE`.
export const IDS = [
  "tests/pm/pm_make.xsh::make_plan_preserves_graph_inventory_without_effects",
  "tests/pm/pm_make.xsh::make_plan_rejects_invalid_graphs",
]

## The synthetic Kbuild discovery scenario.
export const KBUILD_DISCOVERY_CASE = "laputa/kbuild/discovery"

## The tests of `KBUILD_DISCOVERY_CASE`.
export const KBUILD_DISCOVERY_IDS = [
  "packages/linux/tests/main.xsh::test_kbuild_discovers_configured_obj_y_dirs_and_objects",
]

## The synthetic Kbuild graph and cache scenario.
export const KBUILD_GRAPH_CASE = "laputa/kbuild/graph-cache"

## The tests of `KBUILD_GRAPH_CASE`.
export const KBUILD_GRAPH_IDS = [
  "packages/linux/tests/main.xsh::test_kbuild_plans_x86_efi_stub_objects",
  "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_binds_efi_stub_helper",
  "tests/pm/linux_recipe.xsh::test_linux_x86_efi_stubcopy_rejects_absolute_relocations",
  "packages/linux/tests/main.xsh::test_kbuild_local_record_graph_matches_default",
  "packages/linux/tests/main.xsh::test_kbuild_worker_records_bind_included_inputs",
  "packages/linux/tests/main.xsh::test_kbuild_local_record_cache_reuses_and_invalidates",
  "packages/linux/tests/main.xsh::test_kbuild_local_record_cache_binds_parsed_configuration",
  "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_local_records_after_make_semantics_change",
  "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_discovered_plan_cache",
  "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_compile_flags_cache",
  "packages/linux/tests/main.xsh::test_kbuild_compile_flags_cache_binds_parsed_include",
  "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_binds_parsed_compile_flags",
  "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_invalidates_when_source_appears",
  "packages/linux/tests/main.xsh::test_kbuild_parallel_archive_analysis_matches_serial",
  "packages/linux/tests/main.xsh::test_kbuild_plan_cache_invalidates_nested_and_included_makefiles",
  "packages/linux/tests/main.xsh::test_kbuild_plan_cache_distinguishes_source_architectures",
  "packages/linux/tests/main.xsh::test_kbuild_runs_archive_plan_output_from_json",
  "tests/pm/pm_make.xsh::make_tasks_rebuild_for_subsecond_input_changes",
  "tests/pm/linux_recipe.xsh::test_linux_discovery_pool_executes_worker_from_staged_recipe",
  "tests/pm/linux_recipe.xsh::test_linux_plan_cache_rejects_inputs_changed_after_worker_scan",
  "packages/linux/tests/main.xsh::test_kbuild_writes_text_plan",
]

## The Make semantics scenario.
export const KBUILD_MAKE_CASE = "laputa/kbuild/make-semantics"

## The tests of `KBUILD_MAKE_CASE`.
export const KBUILD_MAKE_IDS = [
  "packages/linux/tests/main.xsh::test_kbuild_expands_nested_make_functions_and_replaces_object_assignments",
  "packages/linux/tests/main.xsh::test_kbuild_simple_assignments_replace_prior_object_lists",
  "packages/linux/tests/main.xsh::test_kbuild_defined_empty_flags_reject_conditional_defaults",
  "packages/linux/tests/main.xsh::test_kbuild_applies_object_and_subdir_cflags",
  "packages/linux/tests/main.xsh::test_kbuild_applies_composite_makefile_cflags_to_subdir_members",
]

## The PM artifact reuse scenario, the only one that needs XSHI.
export const PM_REUSE_CASE = "laputa/pm.execute/reuse-count"

## The tests of `PM_REUSE_CASE`.
export const PM_REUSE_IDS = [
  "tests/pm/pm_execute.xsh::test_execute_counts_build_hooks_and_reused_artifacts",
]

## The root composition scenario.
export const PM_ROOT_CASE = "laputa/pm.root/compose"

## The tests of `PM_ROOT_CASE`.
export const PM_ROOT_IDS = [
  "tests/pm/pm_root.xsh::test_root_preserves_file_mode_symlink_and_empty_directory",
  "tests/pm/pm_root.xsh::test_root_plan_and_receipt_are_deterministic_for_multiple_artifacts",
  "tests/pm/pm_root.xsh::test_root_coalesces_identical_nested_directories_with_a_canonical_owner",
  "tests/pm/pm_root.xsh::test_root_rejects_collisions_and_same_owner_duplicate_entries_before_mutation",
  "tests/pm/pm_root.xsh::test_root_identifies_the_missing_payload_inventory_entry",
]

## The package graph inventory scenario.
export const PM_INVENTORY_CASE = "laputa/pm.plan/inventory"

## The tests of `PM_INVENTORY_CASE`.
export const PM_INVENTORY_IDS = [
  "tests/pm/pm_plan.xsh::test_build_plan_is_deterministic_and_has_dependency_first_order",
  "tests/pm/pm_plan.xsh::test_build_plan_reuses_exact_remote_and_carries_retrieval",
  "tests/pm/pm_plan.xsh::test_executor_payload_contract_changes_require_explicit_epoch_invalidation",
  "tests/pm/pm_plan.xsh::test_build_plan_keeps_same_package_dependency_edges_by_kind",
]

## The world host-plan scenario.
export const WORLD_PLAN_CASE = "laputa/world/host-plan"

## The tests of `WORLD_PLAN_CASE`.
export const WORLD_PLAN_IDS = [
  "tests/system/seed.xsh::test_world_host_plan_scopes_the_mirror_and_keeps_typed_selection",
]

## Every scenario, in the order the command line lists them.
export const CASES = [
  CASE,
  KBUILD_DISCOVERY_CASE,
  KBUILD_GRAPH_CASE,
  KBUILD_MAKE_CASE,
  PM_REUSE_CASE,
  PM_ROOT_CASE,
  PM_INVENTORY_CASE,
  WORLD_PLAN_CASE,
]

## The terminal outcomes of an XSHT case, in report order.
export const OUTCOMES = ["passed", "failed", "skipped", "timed_out", "cancelled", "not_executed"]

## The largest XSHT event stream the adapter reads.
export const EVENT_LIMIT = 16777216

## How long the container may run, in seconds.
export const TIMEOUT_SECONDS = 300

# The container labels that identify a container this adapter owns.
const owner_label = "org.xsh.final-performance.owner"
const stage_label = "org.xsh.final-performance.stage"
const cleanup_timeout_seconds = 5
const cleanup_stop_grace_seconds = 3
# Keeps measured XSH runs on fresh-source preparation (fresh_source.py).
const fresh_source_arguments = ["-e", "XSH_PREPARED_CACHE=off"]
# Records the actual exit status of the XSHT child, so that a status of the
# Docker client is never read as an XSHT result.
const entrypoint = "status_file=\$1; shift; if \"\$@\"; then status=0; else status=\$?; fi; printf \"%s\\n\" \"\$status\" > \"\$status_file\"; exit \"\$status\""
const usage = "usage: laputa_plan.xsh [-h] [--case CASE] --observe OBSERVE --owner OWNER [--xsh XSH] [--observer OBSERVER] [--xsht XSHT] [--xshi XSHI] [--scratch SCRATCH] [--image IMAGE] [--platform PLATFORM] [--xsh-source XSH_SOURCE] [--laputa-source LAPUTA_SOURCE]"
const value_options = [
  "--case", "--observe", "--owner", "--xsh", "--observer", "--xsht", "--xshi", "--scratch", "--image", "--platform",
  "--xsh-source", "--laputa-source",
]

## Why a run is not a verdict. `Invalid` is a refused or unobservable input,
## `Cancelled` a signal, `CleanupUnresolved` a container whose removal could
## not be proven, with what was observed of the workload.
export error PlanError = Invalid(message: Str) | Cancelled(message: Str) | CleanupUnresolved(message: Str, child_status: Int?, workload_status: Int?, event_evidence: Str?)

## An XSHT event stream that contradicts the selected scope.
export error ResultError = Contradiction(message: Str)

## A Git checkout: its top level and its common Git directory.
export type Repository = {root: Path, metadata: Path}

## The bytes and permission bits of a product.
export type Product = {digest: Str, mode: Int}

## The terminal result of one selected case.
export type CaseResult = {outcome: Str, reason: Any, duration_ns: Int}

## A reconciled XSHT run, as `results.reconcile_xsht` returned it.
export type Reconciled = {
  runner: Str,
  selected: List[Str],
  cases: Map[CaseResult],
  child_status: Int,
  status: Int,
  reason: Any,
  coverage_complete: Bool,
  unreconciled_selected: List[Str],
  coverage_reason: Any,
}

## The verdict of one run, the Docker client's status and its output.
export type Outcome = {verdict: Int, status: Int, stdout: Bytes, stderr: Bytes}

# What the products and both checkouts looked like at one moment.
type Observed = {xsh_source: Str, laputa_source: Str, products: List[Product]}

# The Docker client's status and output.
type Finished = {status: Int, stdout: Bytes, stderr: Bytes}

# A container cleanup and the Docker commands it ran.
type Cleanup = {resolved: Bool, container_ids: List[Str], commands: List[Str]}

type Quarantine = {marker: Path, dev: Int, ino: Int, message: Bytes}

type CommandResult = {exit_code: Int?, stdout: Str, stderr: Str}

type Inspection = {labels: Map[Any]?, absent: Bool}

type RunState = {launched: Bool, verified: Bool, outcome: Outcome?, error: Error?}

type Args = {
  case: Str,
  observe: Str?,
  owner: Str?,
  xsh: Str?,
  observer: Str?,
  xsht: Str?,
  xshi: Str?,
  scratch: Str?,
  image: Str?,
  platform: Str,
  xsh_source: Str?,
  laputa_source: Str?,
}

## The exact test IDs of `case`.
export pure selected_ids(case: Str) -> Result[List[Str], Error] {
  match case {
    "laputa/pm.make/plan" => IDS
    "laputa/kbuild/discovery" => KBUILD_DISCOVERY_IDS
    "laputa/kbuild/graph-cache" => KBUILD_GRAPH_IDS
    "laputa/kbuild/make-semantics" => KBUILD_MAKE_IDS
    "laputa/pm.execute/reuse-count" => PM_REUSE_IDS
    "laputa/pm.root/compose" => PM_ROOT_IDS
    "laputa/pm.plan/inventory" => PM_INVENTORY_IDS
    "laputa/world/host-plan" => WORLD_PLAN_IDS
    else => Err(PlanError.Invalid(f"unknown Laputa case: {case}"))
  }
}

# The path Python's `Path(value)` makes of `value`: repeated separators, `.`
# components and a trailing separator are dropped; `..` stays.
pure lexical(value: Str) -> Str {
  let absolute = value.starts_with("/")
  let parts = [part for part in value.split("/") if part != "" and part != "."]
  let joined = parts.join("/")
  if absolute { "/" + joined } else if joined == "" { "." } else { joined }
}

# Runs Git as dev/gate_source.xsh does: without inherited `GIT_*` variables,
# optional locks or replace refs.
proc git_output(root: Path, args: List[Str]) [process, env, time, error, io] -> Result[Str, Error] {
  let unset = collect {
    for entry in env.entries() {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  let safe = f"safe.directory={root}"
  let result = run.capture --bytes --timeout=15s env @unset GIT_OPTIONAL_LOCKS=0 GIT_NO_REPLACE_OBJECTS=1 git -C $root -c $safe @args
  let code = result.status.shell_code()?
  guard code == 0 else {
    let _ = io.write_stderr_bytes(result.stderr)
    return Err(PlanError.Invalid(f"git {args.join(" ")} exited with status {code}"))
  }

  let text = result.stdout as Str
  if text.ends_with("\n") { text.byte_slice(0, length: text.byte_len() - 1) } else { text }
}

## Checks that `value` is the absolute, canonical top level of a Git worktree
## and returns it with its canonical common Git directory.
export proc repository(value: Str) [fs, process, env, time, error, io] -> Result[Repository, Error] {
  let text = lexical(value)
  let canonical = text.starts_with("/") and ".." not in text.split("/") and canonical_path(fp"{text}") == fp"{text}"
  guard canonical else { return Err(PlanError.Invalid("repository root must be an absolute canonical path")) }
  let root = fp"{text}"
  guard git_output(root, ["rev-parse", "--show-toplevel"])? == text else {
    return Err(PlanError.Invalid("repository root must be the Git top level"))
  }

  let common = git_output(root, ["rev-parse", "--path-format=absolute", "--git-common-dir"])? |> lexical(_)
  let metadata = fp"{common}"
  let resolved = canonical_path(metadata)
  guard common.starts_with("/") and resolved == metadata and leases.entry_kind(metadata)? == "dir" else {
    return Err(PlanError.Invalid("Git common directory must be canonical"))
  }

  Ok(Repository(root:, metadata:))
}

# The canonical form of `file`, or null when it cannot be resolved.
proc canonical_path(file: Path) [fs] -> Path? {
  if let Ok(value) = try { file.resolve()? } { value } else { null }
}

type Fingerprint = {kind: Str, dev: Int, ino: Int, mode: Int, size: Int, mtime_ns: Int, ctime_ns: Int}

proc fingerprint(entry: Path) [fs, error] -> Result[Fingerprint, Error] {
  let info = fs.stat(entry, follow_symlinks: false)?
  Ok(Fingerprint(kind: info.kind, dev: info.dev, ino: info.ino, mode: info.mode, size: info.size, mtime_ns: info.mtime_ns,
    ctime_ns: info.ctime_ns))
}

## The SHA-256 digest and permission bits of the executable regular file at
## `path`, which must be absolute and canonical and stay unchanged while it is
## read.
export proc product(file: Path) [fs, error] -> Result[Product, Error] {
  let resolved = canonical_path(file)
  guard file.starts_with(p"/") and resolved == file else {
    return Err(PlanError.Invalid("product must be an absolute canonical file"))
  }

  let before = fingerprint(file)?
  guard before.kind == "file" and before.mode.bit_and(0o111) != 0 else {
    return Err(PlanError.Invalid("product must be an executable regular file"))
  }

  let digest = hash.sha256(file)?.hex()
  guard fingerprint(file)? == before else { return Err(PlanError.Invalid("product changed during inspection")) }
  Ok(Product(digest:, mode: before.mode.bit_and(0o7777)))
}

## The source digest of the checkout at `root`, as `observer` runs the source
## observer of the `owner` checkout there.
export proc snapshot(owner: Path, root: Path, observer: Path) [fs, process, env, time, error, io] -> Result[Str, Error] {
  let script = fp"{owner}/dev/gate_source.xsh"
  let result = cd (root) { env ({GIT_OPTIONAL_LOCKS: "0"}) { run.capture --bytes --timeout=30s $observer $script }? }?
  let _ = io.write_stderr_bytes(result.stderr)
  let code = result.status.shell_code()?
  guard code == 0 else {
    return Err(PlanError.Invalid(f"source observer {observer} {script} exited with status {code}"))
  }

  result.stdout.utf8()?.trim()
}

## The Docker bind mount of `path` at the same path.
export pure mount(file: Path, readonly: Bool) -> Result[Str, Error] {
  let value = file.display()
  guard "," not in value and "\n" not in value else { return Err(PlanError.Invalid("unsupported Docker mount path")) }
  f"type=bind,src={value},dst={value}" + (if readonly { ",readonly" } else { "" })
}

# The real user and group IDs of this process, which the container runs as.
proc process_ids() [fs, error] -> Result[Str, Error] {
  var uid = null
  var gid = null
  for line in p"/proc/self/status".read_text()?.split("\n") {
    let fields = [word for word in line.replace("\t", with: " ").split(" ") if word != ""]
    if fields.len() >= 2 and fields[0] == "Uid:" { uid = fields[1] }
    if fields.len() >= 2 and fields[0] == "Gid:" { gid = fields[1] }
  }
  guard let user_id = uid else { fail "the process user ID is unavailable" }
  guard let group_id = gid else { fail "the process group ID is unavailable" }
  f"{user_id}:{group_id}"
}

## The `docker run` command that runs the tests of `case` with `xsht`: no
## network, a read-only root, two CPUs and 4 GiB, Laputa, its Git metadata and
## the products mounted read-only, and `scratch` as the only writable mount.
export proc command(
  image: Str,
  laputa: Path,
  metadata: Path,
  xsh: Path,
  xsht: Path,
  scratch: Path,
  platform = "linux/amd64",
  case = CASE,
  xshi: Path? = null,
) [fs, error] -> Result[List[Str], Error] {
  guard regex.compile(r"^sha256:[0-9a-f]{64}$")?.matches(image) else {
    return Err(PlanError.Invalid("image must be an explicit immutable Docker image ID"))
  }
  return Err(PlanError.Invalid("PM reuse requires the XSHI product")) when case == PM_REUSE_CASE and xshi == null
  return Err(PlanError.Invalid("XSHI is only required for the PM reuse case")) when case != PM_REUSE_CASE and xshi != null
  var paths = [laputa, metadata, xsh, xsht]
  if let reuse = xshi {
    let names = [xsh.name(), xsht.name(), reuse.name()]
    let siblings = xsh.parent() == xsht.parent() and xsht.parent() == reuse.parent()
    guard names == ["xsh", "xsht", "xshi"] and siblings else {
      return Err(PlanError.Invalid("PM reuse requires sibling xsh, xsht and xshi executables"))
    }
    paths += [reuse]
  }

  for file in paths {
    guard ! file.starts_with(scratch) and ! scratch.starts_with(file) else {
      return Err(PlanError.Invalid("scratch overlaps a read-only input"))
    }
  }

  var argv = [
    "docker", "run", "--rm", "--init", "--platform", platform, "--network", "none", "--read-only", "--cpus=2",
    "--memory=4g", "--memory-swap=4g", "--user", process_ids()?,
  ]
  var mounted = []
  for file in paths {
    if file not in mounted {
      mounted += [file]
      argv += ["--mount", mount(file, true)?]
    }
  }

  argv += [
    "--mount", mount(scratch, false)?, "-w", laputa.display(), "-e", f"HOME={scratch}", "-e", f"TMPDIR={scratch}", "-e",
    f"PATH={xsh.parent()}:/usr/bin:/bin", @fresh_source_arguments, "--entrypoint", "/bin/sh", image, "-c", entrypoint,
    "laputa-plan", fp"{scratch}/xsht-status".display(), xsht.display(), "test", "--jobs", "1", "--events-jsonl",
    fp"{scratch}/events.jsonl".display(),
  ]
  for id in selected_ids(case)? { argv += ["--exact-id", id] }
  argv
}

# Reads a regular file without following a symlink or waiting on a FIFO;
# null when there is none or it is larger than `limit`.
proc read_regular(file: Path, limit: Int) [fs, error] -> Result[Bytes?, Error] {
  guard leases.entry_kind(file)? == "file" else { return Ok(null) }
  let size = fs.stat(file, follow_symlinks: false)?.size
  return Ok(null) when size > limit
  bytes.read_at(file, 0, size, regular: true)
}

## The XSHT status that the container's entrypoint recorded in `work`, when it
## is one of 0, 1, 2 and 130 and equals the Docker status; otherwise null, so
## that a status of the Docker client is never taken for a test result.
export proc workload_status(work: Path, docker_status: Int?) [fs, error] -> Int? {
  let data = try { read_regular(fp"{work}/xsht-status", 16)? } ?? { |_| null }
  guard let recorded = data else { return null }
  let status = match recorded {
    b"0\n" => 0
    b"1\n" => 1
    b"2\n" => 2
    b"130\n" => 130
    else => null
  }
  if status != null and status == docker_status { status } else { null }
}

## The XSHT event stream in `work`, which must be a regular file of at most
## `EVENT_LIMIT` bytes.
export proc event_bytes(work: Path) [fs, error] -> Result[Bytes, Error] {
  let file = fp"{work}/events.jsonl"
  guard leases.entry_kind(file)? == "file" else { return Err(PlanError.Invalid("XSHT events must be a regular file")) }
  let size = fs.stat(file, follow_symlinks: false)?.size
  return Err(PlanError.Invalid("XSHT event stream exceeds limit")) when size > EVENT_LIMIT
  bytes.read_at(file, 0, size, regular: true)
}

pure contradiction(message: Str) -> Error {
  ResultError.Contradiction(message)
}

pure natural(value: Any) -> Bool {
  if let number is Int = value { number >= 0 } else { false }
}

pure integer(value: Any) -> Int? {
  if let number is Int = value { number } else { null }
}

pure string_of(value: Any) -> Str? {
  if let word is Str = value { word } else { null }
}

pure field(row: Map[Any], name: Str) -> Any {
  row.get(name) ?? null
}

# A decoded JSON object as a map. A type pattern `is Map[Any]` also matches the
# record that `json.decode` returns, but keeps it a record.
pure object(value: Any) -> Map[Any]? {
  if let Ok(found) = value.require(Map[Any]) { found } else { null }
}

pure is_reason(value: Any) -> Bool {
  if let reason = object(value) {
    (string_of(field(reason, "kind")) ?? "") != "" and string_of(field(reason, "detail")) != null
  } else {
    false
  }
}

# Python's `json.dumps(value, sort_keys=True)` for decoded JSON values. Unlike
# Python's default, non-ASCII text is written as is.
pure dumps(value: Any) -> Result[Str, Error] {
  if let found = object(value) {
    return Ok("{" + [f"{json.encode(name)?}: {dumps(field(found, name))?}" for name in found.keys() |> sort].join(", ") + "}")
  }
  if let items is List[Any] = value { Ok("[" + [dumps(item)? for item in items].join(", ") + "]") } else { json.encode(value) }
}

# The decoded rows of a complete stream of JSON objects, one per line.
pure records(text: Str) -> Result[List[Map[Any]], Error] {
  return Err(contradiction("truncated or empty event stream")) when text == "" or ! text.ends_with("\n")
  let lines = text.split("\n")
  let rows: List[Map[Any]] = collect {
    for line in lines[..-1] {
      let decoded = try { json.decode(line)? }
      let value = match decoded {
        Ok(value) => value
        Err(failure) => { return Err(contradiction(f"malformed event stream: {failure.message}")) }
      }
      let row = if let found = object(value) { found } else { return Err(contradiction("events must be objects")) }
      yield row
    }
  }

  rows
}

# The selected IDs, sorted, which must be distinct nonempty strings.
pure ids(selected: Any) -> Result[List[Str], Error] {
  let items = if let found is List[Any] = selected { found } else { return Err(contradiction("selected IDs must be nonempty strings")) }
  var names = []
  for item in items {
    let name = string_of(item) ?? ""
    return Err(contradiction("selected IDs must be nonempty strings")) when name == ""
    return Err(contradiction("duplicate selected ID")) when name in names
    names += [name]
  }
  return Err(contradiction("selected IDs must be nonempty strings")) when names.is_empty()
  [name for name in names |> sort]
}

pure has_fields(row: Map[Any], extra: List[Str]) -> Bool {
  let expected = ["schema", "run_id", "event", @extra]
  row.keys().len() == expected.len() and [name for name in row.keys() if name not in expected].is_empty()
}

pure require_fields(row: Map[Any], extra: List[Str]) -> Result[Unit, Error] {
  return Err(contradiction("missing or unknown native event fields")) when ! has_fields(row, extra)
  Ok()
}

pure state(states: Map[Str], name: Str) -> Str {
  states.get(name) ?? ""
}

pure require(condition: Bool, message: Str) -> Result[Unit, Error] {
  return Err(contradiction(message)) when ! condition
  Ok()
}

pure count(cases: Map[CaseResult], outcome: Str) -> Int {
  [name for name in cases.keys() if (cases.get(name) ?? CaseResult(outcome: "", reason: null, duration_ns: 0)).outcome == outcome].len()
}

pure outcomes(cases: Map[CaseResult]) -> List[Str] {
  [(cases.get(name) ?? CaseResult(outcome: "", reason: null, duration_ns: 0)).outcome for name in cases.keys()]
}

pure reason_kind(reason: Any) -> Str {
  if let found = object(reason) { string_of(field(found, "kind")) ?? "" } else { "" }
}

# Checks the stream against the selected scope and the child status
# (`results._reconcile_xsht`).
pure parse_xsht(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  let scope = ids(selected)?
  let rows = records(text)?
  var states: Map[Str] = {}
  for name in scope { states = states.set(name, "pending") }
  var cases: Map[CaseResult] = {}
  var run_id = ""
  var workers = 0
  var summaries = []
  var index = 0
  for row in rows {
    require(integer(field(row, "schema")) == 1, "unsupported XSHT event schema")
    let identity = string_of(field(row, "run_id")) ?? ""
    require(identity != "", "missing run identity")
    let event = string_of(field(row, "event")) ?? ""
    if index == 0 {
      index += 1
      require(event == "run_started", "missing initial run_started")
      require_fields(row, ["selected", "workers"])
      require(natural(field(row, "workers")) and (integer(field(row, "workers")) ?? 0) > 0, "invalid worker count")
      workers = integer(field(row, "workers")) ?? 0
      let values = if let found is List[Any] = field(row, "selected") { found } else { return Err(contradiction("selected scope differs from runner")) }
      require(ids(values)? == scope, "selected scope differs from runner")
      run_id = identity
      continue
    }

    index += 1
    require(identity == run_id, "mixed run identities")
    require(summaries.is_empty(), "event after final summary")
    if event == "case_started" or event == "case_finished" {
      let name = string_of(field(row, "case_id")) ?? ""
      require(name in states.keys(), "unselected case result")
      if event == "case_started" {
        require_fields(row, ["case_id", "worker", "start_offset_ns"])
        let scheduled = natural(field(row, "worker")) and (integer(field(row, "worker")) ?? 0) < workers and natural(field(row, "start_offset_ns"))
        require(scheduled, f"invalid schedule: {name}")
        require(state(states, name) == "pending", f"duplicate or out-of-order start: {name}")
        states = states.set(name, "running")
      } else {
        require_fields(row, ["case_id", "outcome", "reason", "duration_ns"])
        let outcome = string_of(field(row, "outcome")) ?? ""
        require(outcome in OUTCOMES, f"unknown terminal outcome: {name}")
        let ordered = (state(states, name) == "running" and outcome != "not_executed") or (state(states, name) == "pending" and outcome == "not_executed")
        require(ordered, f"duplicate or out-of-order terminal: {name}")
        require(natural(field(row, "duration_ns")), f"invalid duration: {name}")
        let reason = field(row, "reason")
        require(if outcome == "passed" { reason == null } else { is_reason(reason) }, f"invalid terminal reason: {name}")
        states = states.set(name, "finished")
        cases = cases.set(name, CaseResult(outcome:, reason:, duration_ns: integer(field(row, "duration_ns")) ?? 0))
      }
    } else if event == "run_finished" {
      require_fields(row, ["status", "reason", "selected", "completed", "counts", "duration_ns"])
      require([name for name in states.keys() if state(states, name) != "finished"].is_empty(), "missing mandatory terminal result")
      let scoped = integer(field(row, "selected")) == scope.len() and integer(field(row, "completed")) == scope.len()
      require(scoped, "summary scope count mismatch")
      let counts = if let found = object(field(row, "counts")) { found } else { return Err(contradiction("summary outcome counts mismatch")) }
      require(counts.keys() == [outcome for outcome in OUTCOMES |> sort], "summary outcome counts mismatch")
      for outcome in OUTCOMES {
        require(integer(field(counts, outcome)) == count(cases, outcome), "summary outcome counts mismatch")
      }
      require(natural(field(row, "duration_ns")), "invalid run duration")
      require((integer(field(row, "status")) ?? -1) in [0, 1, 2, 130], "invalid runner status")
      require(field(row, "reason") == null or is_reason(field(row, "reason")), "invalid run reason")
      summaries += [row]
    } else {
      return Err(contradiction(f"unknown or out-of-order event: {event}"))
    }
  }

  return Err(contradiction("missing final summary")) when summaries.is_empty()
  let finished = summaries[0]
  require(integer(field(finished, "status")) == child_status, "child status contradicts summary")
  let seen = outcomes(cases)
  require(child_status == 130 or "cancelled" not in seen, "cancelled case contradicts run status")
  let run_reason = field(finished, "reason")
  let case_failed = "failed" in seen or "timed_out" in seen
  if run_reason != null {
    let kind = reason_kind(run_reason)
    let explained = (kind in ["cleanup_failure", "runner_failure"] and (child_status == 2 or (child_status == 1 and case_failed)))
      or (kind == "coverage_failure" and child_status == 1) or (kind == "cancellation" and child_status == 130)
    require(explained, "run reason contradicts status")
  }

  let all_passed = [outcome for outcome in seen if outcome != "passed"].is_empty()
  require(child_status != 0 or all_passed, "successful summary has unresolved required results")
  require(child_status != 0 or run_reason == null, "successful summary has unresolved run reason")
  require(child_status == 0 or run_reason != null or ! all_passed, "nonzero status has no unresolved result or run reason")
  require(child_status != 2 or run_reason != null or ! case_failed, "incomplete status contradicts a failed case")
  let status = if child_status == 130 or "cancelled" in seen {
    130
  } else if case_failed or child_status == 1 {
    1
  } else if child_status != 0 or ! all_passed {
    2
  } else {
    0
  }
  Reconciled(runner: "xsht", selected: scope, cases:, child_status:, status:, reason: run_reason, coverage_complete: true,
    unreconciled_selected: [], coverage_reason: null)
}

## Reconciles an XSHT event stream with the selected IDs and the runner's
## exit status (`results.reconcile_xsht`). A contradiction is an error, unless
## the runner was cancelled (130) or failed (any status but 0 and 2): the
## result then names every selected case as unreconciled.
export pure reconcile_xsht(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  let scope = ids(selected)?
  let cancellation = child_status == 130
  let child_failure = child_status != 0 and child_status != 130 and child_status != 2
  let parsed = try { parse_xsht(text, scope, child_status)? }
  match parsed {
    Ok(result) => {
      return result when ! cancellation
      let cancelled: Any = {kind: "cancellation", detail: "controller observed user cancellation"}
      let reason: Any = if result.reason == null { cancelled } else { result.reason }
      Reconciled(runner: result.runner, selected: result.selected, cases: result.cases, child_status: result.child_status, status: 130,
        reason:, coverage_complete: result.coverage_complete, unreconciled_selected: result.unreconciled_selected,
        coverage_reason: result.coverage_reason)
    }
    Err(failure) => {
      return Err(failure) when ! cancellation and ! child_failure
      let reason = if cancellation {
        {kind: "cancellation", detail: "controller observed user cancellation"}
      } else {
        {kind: "child_failure", detail: f"required xsht invocation exited {child_status}"}
      }
      Reconciled(runner: "xsht", selected: scope, cases: {}, child_status:, status: if cancellation { 130 } else { 1 }, reason:,
        coverage_complete: false, unreconciled_selected: scope,
        coverage_reason: {kind: "unreconciled_results", detail: failure.message})
    }
  }
}

## The scope report of a reconciled run (`results.render_report`).
export pure render_report(result: Reconciled) -> Result[Str, Error] {
  let verdict = match result.status {
    0 => "passed"
    1 => "failed"
    2 => "incomplete"
    130 => "cancelled"
    else => { return Err(contradiction(f"invalid result status: {result.status}")) }
  }
  let unresolved: List[Str] = collect {
    for name in result.cases.keys() {
      let case = result.cases.get(name)?
      if case.outcome != "passed" { yield f"{json.encode(name)?}: {case.outcome} {dumps(case.reason)?}" }
    }
    if result.reason != null {
      yield "run: " + dumps(result.reason)?
    } else if result.child_status != 0 {
      yield f"runner exited {result.child_status}"
    }
  }
  let coverage = if result.coverage_complete { "complete" } else { "incomplete: " + dumps(result.coverage_reason)? }
  let counted = [f"{outcome}={count(result.cases, outcome)}" for outcome in OUTCOMES if count(result.cases, outcome) > 0]
  let lines = [
    f"Selected scope: {verdict} ({result.selected.len()} cases; {result.runner})",
    "Results: " + (if counted.is_empty() { "none reconciled" } else { counted.join(", ") }),
    f"Child status: {result.child_status}",
    "Coverage: " + coverage,
    "Unresolved: " + (if unresolved.is_empty() { "none" } else { unresolved.join("; ") }),
    "Full: not run",
  ]
  lines.join("\n") + "\n"
}

# The complete lines of `data`: everything up to its last newline.
pure complete_lines(data: Bytes) -> Bytes? {
  let pieces = data.split(b"\n")
  return null when pieces.len() < 2
  data[0..data.len() - pieces[-1].len()]
}

proc evidence_of(work: Path, selected: List[Str]) [fs, error] -> Result[Str?, Error] {
  let data = event_bytes(work)?
  guard let complete_bytes = complete_lines(data) else { return Ok(null) }
  let complete = complete_bytes as Str
  let rows = records(complete)?
  return Ok(null) when rows.is_empty()
  let first = rows[0]
  require_fields(first, ["selected", "workers"])
  let workers = integer(field(first, "workers")) ?? 0
  let run_id = string_of(field(first, "run_id")) ?? ""
  let started = integer(field(first, "schema")) == 1 and string_of(field(first, "event")) == "run_started" and run_id != ""
  return Ok(null) when ! started or ! natural(field(first, "workers")) or workers == 0
  return Ok(null) when ids(field(first, "selected"))? != ids(selected)?
  var states: Map[Str] = {}
  for name in selected { states = states.set(name, "pending") }
  var observed = null
  var index = 0
  for row in rows {
    index += 1
    continue when index == 1
    return Ok(null) when integer(field(row, "schema")) != 1 or string_of(field(row, "run_id")) != run_id
    let event = string_of(field(row, "event")) ?? ""
    if event == "run_finished" {
      let status = integer(field(row, "status")) ?? -1
      return Ok(null) when index != rows.len() or status not in [0, 1, 2, 130]
      let reconciled = reconcile_xsht(complete, selected, status)?
      return Ok(if reconciled.status == 130 { "cancelled" } else if reconciled.status == 1 { "failed" } else { null })
    }

    let name = string_of(field(row, "case_id")) ?? ""
    return Ok(null) when name not in states.keys()
    if event == "case_started" {
      require_fields(row, ["case_id", "worker", "start_offset_ns"])
      let worker = integer(field(row, "worker")) ?? 0
      let scheduled = natural(field(row, "worker")) and worker < workers and natural(field(row, "start_offset_ns"))
      return Ok(null) when ! scheduled or state(states, name) != "pending"
      states = states.set(name, "running")
    } else if event == "case_finished" {
      require_fields(row, ["case_id", "outcome", "reason", "duration_ns"])
      let outcome = string_of(field(row, "outcome")) ?? ""
      let reason = field(row, "reason")
      let current = state(states, name)
      let valid = outcome in OUTCOMES and natural(field(row, "duration_ns")) and (if outcome == "passed" { reason == null } else { is_reason(reason) })
        and ((current == "running" and outcome != "not_executed") or (current == "pending" and outcome == "not_executed"))
      return Ok(null) when ! valid
      states = states.set(name, "finished")
      if outcome == "cancelled" {
        observed = "cancelled"
      } else if (outcome == "failed" or outcome == "timed_out") and observed != "cancelled" {
        observed = "failed"
      }
    } else {
      return Ok(null)
    }
  }

  Ok(observed)
}

## What the complete lines of an interrupted XSHT event stream in `work`
## prove: `cancelled` or `failed` when a selected case of this run ended so,
## or the run's own summary says so; otherwise, and for any stream that does
## not belong to `selected`, null.
export proc interrupted_evidence(work: Path, selected = IDS) [fs, error] -> Str? {
  if let Ok(value) = try { evidence_of(work, selected)? } { value } else { null }
}

## Checks that Docker resolves `image` to itself and that it declares no
## volumes.
export proc verify_image(image: Str, docker = "docker") [process, time, error] {
  let identity = run.capture --bytes --timeout=15s $docker image inspect "--format={{.Id}}" $image
  guard identity.status.shell_code()? == 0 and (identity.stdout.utf8() ?? "").trim() == image else {
    return Err(PlanError.Invalid("Docker image inspection did not resolve the requested image ID"))
  }

  let volumes = run.capture --bytes --timeout=15s $docker image inspect "--format={{json .Config.Volumes}}" $image
  let declared = json.decode((volumes.stdout.utf8() ?? "").trim()) ?? "invalid"
  let empty = declared == null or (object(declared)?.keys()?.is_empty() ?? false)
  guard volumes.status.shell_code()? == 0 and empty else {
    return Err(PlanError.Invalid("Docker image declares writable volumes"))
  }
}

# A new private directory below `parent`, like Python's `tempfile.mkdtemp`.
proc temporary_directory(parent: Path, prefix: Str) [fs, env, error] -> Result[Path, Error] {
  let directory = fp"{parent}/{prefix}{random.bytes(6)?.sha256().hex()[0..8]}"
  directory.mkdir()
  directory.chmod(0o700)
  directory
}

# Fences the next run until the container is proven gone: the marker beside
# the native lease file and its text in the lease file (`leases.py`
# `prepare_cleanup_unresolved`).
proc prepare_cleanup_unresolved(lease: leases.NativeLease, detail: Str) [fs, error] -> Result[Quarantine, Error] {
  leases.mark_cleanup_unresolved(lease, detail)
  let marker = leases.marker_path(lease.native)
  let info = fs.stat(marker, follow_symlinks: false)?
  Ok(Quarantine(marker:, dev: info.dev, ino: info.ino, message: bytes.from_text(f"cleanup-unresolved: util-linux {detail}\n")))
}

# Lifts the fence after a proven cleanup, if the marker is still the one this
# run wrote. A failed removal restores the lease text.
proc resolve_cleanup_unresolved(lease: leases.NativeLease, quarantine: Quarantine) [fs, error] {
  let info = fs.stat(quarantine.marker, follow_symlinks: false)?
  guard info.kind == "file" and info.dev == quarantine.dev and info.ino == quarantine.ino else {
    fail "cleanup marker identity changed before resolution"
  }

  lease.native.truncate(0)
  fs.sync_path(lease.native)
  match quarantine.marker.unlink() {
    Ok(_) => fs.sync_path(lease.native.parent())
    Err(failure) => {
      let _ = bytes.write_at(lease.native, 0, quarantine.message, regular: true)
      let _ = fs.sync_path(lease.native)
      Err(failure)
    }
  }
}

# One Docker command with the cleanup timeout. Null exit code: it could not
# run or did not finish.
proc docker_command(docker: Str, args: List[Str], timeout_seconds = cleanup_timeout_seconds) [process, time, error] -> CommandResult {
  match try { run.capture --bytes --timeout=time.millis(timeout_seconds * 1000) $docker @args } {
    Ok(done) => {
      {exit_code: code_of(done.status), stdout: done.stdout.utf8() ?? "", stderr: done.stderr.utf8() ?? ""}
    }
    Err(failure) => {exit_code: null, stdout: "", stderr: failure.message}
  }
}

# Inspects a container: its labels, or null with whether it is absent.
proc inspect_labels(docker: Str, id: Str) [process, time, error] -> Inspection {
  let result = docker_command(docker, ["inspect", id])
  if result.exit_code != 0 {
    let stderr = result.stderr.lower()
    return {labels: null, absent: "no such object" in stderr or "no such container" in stderr}
  }

  let decoded = try { json.decode(result.stdout)?.require(List[Any])?[0].require(Map[Any])? }
  let container = if let Ok(found) = decoded { found } else { return {labels: null, absent: false} }
  let config: Map[Any] = if let found = object(field(container, "Config")) { found } else { {} }
  let labels: Map[Any] = if let found = object(field(config, "Labels")) { found } else { {} }
  {labels: labels, absent: false}
}

# Removes the containers that carry this run's owner and stage labels, or that
# the cidfile names, and proves each is gone (`owned_containers.py`
# `cleanup_cidfile_container`).
proc cleanup_cidfile_container(docker: Str, cidfile: Path, owner: Str, stage: Str) [fs, process, time, error] -> Result[Cleanup, Error] {
  var container_ids = []
  var commands = []
  var resolved = true
  if leases.entry_kind(cidfile, follow: true)? == "file" {
    match try { cidfile.read_text()? } {
      Ok(content) => {
        let id = content.trim()
        if id != "" {
          if regex.compile(r"^[0-9a-f]{12,64}$")?.matches(id) { container_ids += [id] } else { resolved = false }
        }
      }
      Err(failure) => {
        commands += [f"read {cidfile}: {failure.message}"]
        resolved = false
      }
    }
  }

  let query = [
    "ps", "--all", "--quiet", "--no-trunc", "--filter", f"label={owner_label}={owner}", "--filter",
    f"label={stage_label}={stage}",
  ]
  let listed = docker_command(docker, query)
  commands += [f"docker {query.join(" ")}: exit {listed.exit_code ?? -1}"]
  if listed.exit_code == 0 {
    for line in listed.stdout.split("\n") {
      let id = line.trim()
      container_ids += [id] when id != "" and id not in container_ids
    }
    container_ids = [id for id in container_ids |> sort]
  } else {
    resolved = false
  }

  for id in container_ids {
    let container = inspect_labels(docker, id)
    guard let labels = container.labels else {
      resolved = false when ! container.absent
      continue
    }
    if string_of(field(labels, owner_label)) != owner or string_of(field(labels, stage_label)) != stage {
      resolved = false
      continue
    }
    let stop = docker_command(docker, ["stop", "--time", f"{cleanup_stop_grace_seconds}", id],
      timeout_seconds: cleanup_stop_grace_seconds + cleanup_timeout_seconds)
    let remove = docker_command(docker, ["rm", "--force", id])
    commands += [f"docker stop {id}: exit {stop.exit_code ?? -1}", f"docker rm {id}: exit {remove.exit_code ?? -1}"]
    let remaining = inspect_labels(docker, id)
    resolved = false when remaining.labels != null or ! remaining.absent
  }

  Ok(Cleanup(resolved:, container_ids:, commands:))
}

# Stops the Docker client's process group if it still runs: TERM, then KILL.
proc terminate_client(child: ProcessHandle, running: Bool) [process, time, error] -> Bool {
  return true when ! running
  let _ = try { process.kill_group(child.pid, "TERM") }
  let limit = time.millis(cleanup_timeout_seconds * 1000)
  return true when (try { process.wait_timeout([child], limit)? } ?? null) != null
  let _ = try { process.kill_group(child.pid, "KILL") }
  (try { process.wait_timeout([child], limit)? } ?? null) != null
}

pure code_of(status: Status) -> Int? {
  if let Ok(code) = status.shell_code() { code } else { null }
}

pure bytes_text(data: Bytes?) -> Str {
  guard let value = data else { return "None" }
  json.encode(value.utf8() ?? "<not UTF-8>") ?? "<unprintable>"
}

pure status_text(status: Int?) -> Str {
  if let value = status { f"{value}" } else { "None" }
}

# Runs `argv` as an owned container: labelled with a fresh owner, its ID in a
# cidfile, a deadline, and a cleanup that proves the container gone before the
# quarantine is lifted (`check.py` `checked_docker`). A captured INT or TERM
# stops the wait.
proc checked_docker(
  docker: Str,
  argv: List[Str],
  scratch: Path,
  timeout_seconds: Int,
  lease: leases.NativeLease,
  quarantine: Quarantine,
) [fs, process, env, time, error] -> Result[Finished, Error] {
  let directory = temporary_directory(scratch, "adapter-")?
  let cidfile = fp"{directory}/container.cid"
  let owner = directory.name()
  let stdout_path = fp"{directory}/stdout"
  let stderr_path = fp"{directory}/stderr"
  let owned = [
    docker, "run", "--cidfile", cidfile.display(), "--label", f"{owner_label}={owner}", "--label", f"{stage_label}=adapter",
    @argv[2..],
  ]
  var primary = null
  var signalled = null
  var status = null
  var running = false
  let started = try { spawn process.command_argv(docker, owned, stdout: stdout_path, stderr: stderr_path)? }
  let deadline = time.monotonic()? + timeout_seconds * 1000000000
  match started {
    Ok(child) => {
      running = true
      while primary == null and signalled == null and running {
        if let done = process.wait_timeout([child], 50ms)? {
          status = done.status.shell_code()?
          running = false
        } else {
          let pending = unix.take_signals() ?? []
          if ! pending.is_empty() {
            signalled = "SIG" + pending[0]
          } else if time.monotonic()? >= deadline {
            primary = f"Command {json.encode(owned)?} timed out after {timeout_seconds} seconds"
          }
        }
      }
      if ! terminate_client(child, running) { primary = (primary ?? signalled ?? "") + "; the Docker client survived termination" }
    }
    Err(failure) => {
      primary = failure.message
    }
  }

  let stdout = if leases.entry_kind(stdout_path)? == "file" { stdout_path.read_bytes()? } else { b"" }
  let stderr = if leases.entry_kind(stderr_path)? == "file" { stderr_path.read_bytes()? } else { b"" }
  let cleanup = try { cleanup_cidfile_container(docker, cidfile, owner, "adapter")? }
  let resolved = if let Ok(result) = cleanup { result.resolved } else { false }
  let cleanup_text = match cleanup {
    Ok(result) => f"cleanup=resolved={result.resolved} containers={json.encode(result.container_ids)?} commands={json.encode(result.commands)?}"
    Err(failure) => f"cleanup_error={failure.message}"
  }
  var resolution_error = null
  var scratch_error = null
  if resolved {
    match try { resolve_cleanup_unresolved(lease, quarantine)? } {
      Ok(_) => {}
      Err(failure) => {
        resolution_error = failure.message
      }
    }
    match directory.remove() {
      Ok(_) => {}
      Err(failure) => {
        scratch_error = f"owned scratch removal failed at {directory}: {failure.message}"
      }
    }
  }

  let details = f"child_status={status_text(status)} stdout={bytes_text(stdout)} stderr={bytes_text(stderr)}; {cleanup_text}"
  if let signal = signalled {
    let note = if ! resolved {
      f"; cleanup unresolved; owned cidfile retained at {cidfile}; {details}"
    } else if let failure = resolution_error {
      f"; failed to resolve cleanup quarantine after verified container cleanup: {failure}"
    } else {
      ""
    }
    return Err(PlanError.Cancelled(signal + note))
  }

  if let failure = primary {
    let note = if ! resolved { f"; cleanup unresolved; owned cidfile retained at {cidfile}; {details}" } else { "" }
    return Err(PlanError.Invalid(failure + note))
  }

  if let failure = resolution_error {
    return Err(PlanError.CleanupUnresolved(
      f"container cleanup verified but cleanup quarantine resolution failed; {details}; resolution_error={failure}",
      child_status: status,
      workload_status: null,
      event_evidence: null,
    ))
  }

  if ! resolved {
    return Err(PlanError.CleanupUnresolved(f"cleanup unresolved; owned cidfile retained at {cidfile}; {details}",
      child_status: status, workload_status: null, event_evidence: null))
  }

  if let failure = scratch_error { fail failure }
  guard let code = status else { fail "the Docker client status is unavailable" }
  Finished(status: code, stdout:, stderr:)
}

proc observe_all(owner: Path, laputa: Path, observer: Path, products: List[Path]) [fs, process, env, time, error, io] -> Result[Observed, Error] {
  let xsh_source = snapshot(owner, owner, observer)?
  let laputa_source = snapshot(owner, laputa, observer)?
  Ok(Observed(xsh_source:, laputa_source:, products: [product(file)? for file in products]))
}

# A captured INT or TERM, as a cancellation; nothing when no capture is
# installed.
proc pending_signal() [process, error] {
  let pending = unix.take_signals() ?? []
  return Err(PlanError.Cancelled("SIG" + pending[0])) when ! pending.is_empty()
  Ok()
}

# The verdict after a run whose container cleanup was verified.
proc settle(
  case: Str,
  work: Path,
  selected: List[Str],
  finished: Finished,
  before: Observed,
  owner: Path,
  laputa: Path,
  observer: Path,
  products: List[Path],
) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let status = finished.status
  if workload_status(work, status) == null {
    let evidence = interrupted_evidence(work, selected)
    eprint f"{case}: XSHT completion was not observed; Docker status={status}; evidence={evidence ?? "None"}"
    return Ok(if evidence == "cancelled" { 130 } else if evidence == "failed" { 1 } else { 2 })
  }

  let after = try { observe_all(owner, laputa, observer, products)? } ?? { |failure|
      eprint f"{case}: source inspection incomplete: {failure.message}"
      return Ok(130) when status == 130
      let evidence = interrupted_evidence(work, selected)
      return Ok(130) when evidence == "cancelled"
      return Ok(1) when evidence == "failed"
      return Ok(if status == 2 { 2 } else { 1 }) when status != 0
      return Err(failure)
  }
  let reconciled = try { reconcile_xsht(event_bytes(work)?.utf8()?, selected, status)? }
  let result_status = match reconciled {
    Ok(result) => {
      print (render_report(result)?)
      result.status
    }
    Err(failure) => {
      let evidence = interrupted_evidence(work, selected)
      eprint f"{case}: result stream incomplete: {failure.message}; evidence={evidence ?? "None"}"
      if evidence == "cancelled" { 130 } else if evidence == "failed" or status not in [0, 2, 130] { 1 } else { 2 }
    }
  }
  if status == 130 or result_status == 130 {
    130
  } else if result_status == 1 {
    1
  } else if status != 0 {
    if status == 2 { 2 } else { 1 }
  } else if before != after {
    2
  } else {
    result_status
  }
}

# The part of a run that holds the lease and owns `work`.
proc launch(
  docker: Str,
  owner: Path,
  laputa: Repository,
  xsh: Path,
  xsht: Path,
  work: Path,
  image: Str,
  expected: List[Str]?,
  platform: Str,
  case: Str,
  xshi: Path?,
  observer: Path,
  lease: leases.NativeLease,
) [fs, process, env, time, error, io] -> Result[RunState, Error] {
  let selected = selected_ids(case)?
  let argv = command(image, laputa.root, laputa.metadata, xsh, xsht, work, platform:, case:, xshi:)?
  let products = if let reuse = xshi { [xsh, xsht, reuse] } else { [xsh, xsht] }
  let before = observe_all(owner, laputa.root, observer, products)?
  if let sources = expected {
    return Err(PlanError.Invalid("source changed since selection")) when sources != [before.xsh_source, before.laputa_source]
  }
  verify_image(image, docker:)
  pending_signal()
  let quarantine = prepare_cleanup_unresolved(lease, f"{case}: container launch in progress")?
  let ran = try { checked_docker(docker, argv, work, TIMEOUT_SECONDS, lease, quarantine)? }
  let finished = match ran {
    Ok(value) => value
    Err(PlanError.CleanupUnresolved {message: message, child_status: child_status, ..}) => {
      let failure = PlanError.CleanupUnresolved(message, child_status:, workload_status: workload_status(work, child_status),
        event_evidence: interrupted_evidence(work, selected))
      return Ok({launched: true, verified: false, outcome: null, error: failure})
    }
    Err(failure) => { return Ok({launched: true, verified: false, outcome: null, error: failure}) }
  }
  match try { settle(case, work, selected, finished, before, owner, laputa.root, observer, products)? } {
    Ok(verdict) => {
      Ok({launched: true, verified: true, outcome: Outcome(verdict:, ...finished), error: null})
    }
    Err(failure) => Ok({launched: true, verified: true, outcome: null, error: failure})
  }
}

## Runs the tests of `case` from the Laputa checkout at `laputa` with the
## products in a confined container under the native lease of `owner`, and
## returns the verdict, the Docker status and its output. `expected` holds the
## two source digests the run was selected for; `observer` (default `xsh`)
## runs the source observer.
export proc run_plan(
  owner: Path,
  laputa: Path,
  xsh: Path,
  xsht: Path,
  scratch: Path,
  image: Str,
  expected: List[Str]? = null,
  platform = "linux/amd64",
  case = CASE,
  xshi: Path? = null,
  observer: Path? = null,
  docker = "docker",
) [fs, process, env, time, error, io] -> Result[Outcome, Error] {
  let owner_root = repository(owner.display())?.root
  let checkout = repository(laputa.display())?
  let resolved = canonical_path(scratch)
  let under = scratch.starts_with(fp"{owner_root}/.work/tmp")
  guard resolved == scratch and leases.entry_kind(scratch)? == "dir" and under else {
    return Err(PlanError.Invalid("scratch must be a canonical directory under XSH .work/tmp"))
  }

  let lease = leases.native_lease(owner_root)?
  let work = temporary_directory(scratch, "laputa-plan-")?
  let attempt = try { launch(docker, owner_root, checkout, xsh, xsht, work, image, expected, platform, case, xshi, observer ?? xsh, lease)? }
  let run_state = attempt ?? { |failure| {launched: false, verified: false, outcome: null, error: failure} }
  if run_state.verified or ! run_state.launched {
    match work.remove() {
      Ok(_) => {}
      Err(failure) => {
        let verdict = if let outcome = run_state.outcome { outcome.verdict } else { -1 }
        return Err(failure) when verdict != 1 and verdict != 130
        eprint f"{case}: scratch cleanup failed: {failure.message}"
      }
    }
  }

  if let outcome = run_state.outcome { return Ok(outcome) }
  guard let failure = run_state.error else { fail "the run ended without a verdict" }
  Err(failure)
}

## The exit status after a container cleanup that could not be proven: the
## workload's own status or its event evidence when either shows a
## cancellation or a failure, otherwise incomplete.
export pure cleanup_verdict(workload_status: Int?, event_evidence: Str?) -> Int {
  if workload_status == 130 or event_evidence == "cancelled" {
    130
  } else if workload_status == 1 or event_evidence == "failed" {
    1
  } else {
    2
  }
}

pure option(values: Map[Str], name: Str) -> Str? {
  if let Ok(value) = values.get(name) { value } else { null }
}

# Parses the command line as Python's argparse did: options take one value,
# as `--name value` or `--name=value`, and a repeated option keeps the last.
pure parse(argv: List[Str]) -> Result[Args, Error] {
  var values: Map[Str] = {}
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    return Err(PlanError.Invalid("help")) when word == "-h" or word == "--help"
    let split = word.find("=")
    let name = if let at = split { word.byte_slice(0, length: at) } else { word }
    return Err(PlanError.Invalid(f"unrecognized arguments: {word}")) when name not in value_options
    if let at = split {
      values = values.set(name, word.byte_slice(at + 1, length: word.byte_len() - at - 1))
      index += 1
    } else {
      return Err(PlanError.Invalid(f"argument {name}: expected one argument")) when index + 1 >= argv.len() or argv[index + 1].starts_with("--")
      values = values.set(name, argv[index + 1])
      index += 2
    }
  }

  let missing = [name for name in ["--observe", "--owner"] if name not in values.keys()]
  return Err(PlanError.Invalid(f"the following arguments are required: {missing.join(", ")}")) when ! missing.is_empty()
  let case = values.get("--case") ?? CASE
  guard case in CASES else {
    let choices = [f"'{choice}'" for choice in CASES].join(", ")
    return Err(PlanError.Invalid(f"argument --case: invalid choice: '{case}' (choose from {choices})"))
  }

  Args(
    case:,
    observe: option(values, "--observe"),
    owner: option(values, "--owner"),
    xsh: option(values, "--xsh"),
    observer: option(values, "--observer"),
    xsht: option(values, "--xsht"),
    xshi: option(values, "--xshi"),
    scratch: option(values, "--scratch"),
    image: option(values, "--image"),
    platform: values.get("--platform") ?? "linux/amd64",
    xsh_source: option(values, "--xsh-source"),
    laputa_source: option(values, "--laputa-source"),
  )
}

pure path_of(value: Str?) -> Path? {
  if let text = value { fp"{lexical(text)}" } else { null }
}

# The command line after parsing: observes or runs, and returns the exit status.
proc dispatch(args: Args, docker: Str) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let owner = repository(lexical(args.owner ?? ""))?.root
  let root = repository(lexical(args.observe ?? ""))?.root
  guard let xsh = path_of(args.xsh) else {
    guard let observer = path_of(args.observer) else { return Err(PlanError.Invalid("source observation requires --observer")) }
    print (snapshot(owner, root, observer)?)
    return Ok(0)
  }

  let required = [args.xsht, args.scratch, args.image, args.xsh_source, args.laputa_source]
  guard [value for value in required if value == null].is_empty() else {
    return Err(PlanError.Invalid("execution requires products, image, scratch and selection observations"))
  }

  let xsht = fp"{lexical(args.xsht ?? "")}"
  let scratch = fp"{lexical(args.scratch ?? "")}"
  let image = args.image ?? ""
  let xsh_source = args.xsh_source ?? ""
  let laputa_source = args.laputa_source ?? ""
  return Err(PlanError.Invalid("PM reuse execution requires XSHI")) when args.case == PM_REUSE_CASE and args.xshi == null
  return Err(PlanError.Invalid("XSHI is only accepted for the PM reuse case")) when args.case != PM_REUSE_CASE and args.xshi != null
  let outcome = run_plan(owner, root, xsh, xsht, scratch, image, expected: [xsh_source, laputa_source], platform: args.platform,
    case: args.case, xshi: path_of(args.xshi), observer: path_of(args.observer), docker:)?
  io.write_stdout_bytes(outcome.stdout)
  io.write_stderr_bytes(outcome.stderr)
  print f"{args.case}: raw_status={outcome.status}, verdict={outcome.verdict}"
  outcome.verdict
}

## Runs the command line in `argv` and returns its exit status: the verdict
## of a run, 0 after an observation, 2 for a refused command line or an
## incomplete run, 130 after INT or TERM. `docker` names the Docker client.
export proc command_line(argv: List[Str], docker = "docker") [fs, process, env, time, error, io] -> Int {
  let args = try { parse(argv)? } ?? { |failure|
      if failure.message == "help" {
        print $usage
        return 0
      }
      eprint $usage
      eprint f"laputa_plan.xsh: error: {failure.message}"
      return 2
  }
  match try { dispatch(args, docker)? } {
    Ok(status) => status
    Err(PlanError.Cancelled {message: message}) => {
      eprint f"{args.case}: cancelled: {message}"
      130
    }
    Err(PlanError.CleanupUnresolved {message: message, child_status: child_status, workload_status: workload,
      event_evidence: evidence}) => {
      eprint f"{args.case}: cleanup unresolved; raw_status={status_text(child_status)}: {message}"
      cleanup_verdict(workload, evidence)
    }
    Err(failure) => {
      eprint f"{args.case}: incomplete: {failure.message}"
      2
    }
  }
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  unix.signal_setup(["INT", "TERM"])
  exit command_line(argv)
}
