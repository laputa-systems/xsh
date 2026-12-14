##! The focused workload adapter: one frozen workload (the json-n package case,
##! or a core workload) runs inside an offline, read-only container with the
##! XSH product under test, and a JSON report says whether its status, output,
##! error output and effects were exactly right. `focused.xsh` is the
##! command-line entry:
##!
##!     xsh dev/performance/focused.xsh -- --config FILE --case NAME
##!
##! The config binds the source checkout, the product, the scratch directory,
##! the fixtures, the report path, the Docker image and the gate's digests.
##! Under the native campaign lease the run checks the source and the product,
##! qualifies the fixtures, takes the resource admission, runs
##! `focused_driver.xsh` in the container, checks that nothing changed, and
##! publishes the report. Performance is not measured. The signal hooks live in
##! the entry, since an imported module cannot declare them.
##!
##! This is the XSH port of `dev/performance/focused.py`. Python loaded the
##! lease, fixture and core case owners from the checkout under test; the
##! modules imported here come from the checkout that holds this adapter, which
##! is the same checkout when the gate runs it.

use leases
use performance.check
use performance.consolidation_fixtures as consolidation
use performance.core_cases
use performance.focused_diagnostics as diagnostics
use performance.fresh_source
use performance.tokei_case as tokei
use performance.tokei_corpus as corpus
use performance.workloads

## Every case that the adapter qualifies.
export const CASE_NAMES = [
  "json-n",
  "core-wc-small",
  "core-wc-medium",
  "core-wc-large",
  "core-sort-small",
  "core-sort-medium",
  "core-sort-large",
  "core-traversal-small",
  "core-traversal-medium",
  "core-traversal-large",
  "core-awk-small",
  "core-awk-medium",
  "core-awk-large",
  "core-json-small",
  "core-json-medium",
  "core-json-large",
]

## The program name of the usage text: the entry script, where the Python entry
## printed `python3 -m dev.performance.focused`.
export const PROGRAM = "focused.xsh"

## The environment variable that hands the launch's quarantine to the step
## that resolves it once the container is gone.
export const QUARANTINE_VARIABLE = "XSH_FOCUSED_QUARANTINE"

const CONFIG_FIELDS = [
  "schema",
  "image_id",
  "platform",
  "source_root",
  "commit",
  "tree",
  "xsh",
  "scratch",
  "measurement",
  "gate_binding",
]
const BINDING_FIELDS = ["source_digest", "product_digest", "product_mode"]
const git_id = rx"^[0-9a-f]{40}$"
const sha256_digest = rx"^[0-9a-f]{64}$"
const image_digest = rx"^sha256:[0-9a-f]{64}$"
const platform_name = rx"^linux/(amd64|arm64)$"

## How long the container may run by default, in seconds.
export const DOCKER_TIMEOUT_SECONDS = 120

# The mode bits that a product's mode may hold, setuid and sticky included.
const MODE_MASK = 4096

# The long options of the command line, for abbreviations.
const LONG_OPTIONS = ["--config", "--case"]

const negative_number = rx"^-([0-9]+|[0-9]*\.[0-9]+)$"

const BOUND = "gate-prepared product bound to selected source"

const UNBOUND = "gate-prepared product binding not verified"

## A workload whose container run did not give the exact status, output, error
## output and effects. The run exits 1.
export error FocusedError = WorkloadFailure(message: Str)

## The checked focused config.
export type Config = {
  source_root: Path,
  commit: Str,
  tree: Str,
  xsh: Path,
  scratch: Path,
  fixtures: Path,
  output: Path,
  image_id: Str,
  platform: Str,
  source_digest: Str,
  product_digest: Str,
  product_mode: Int,
}

## What the run needs besides the config: the checkout that holds this adapter
## (its `.work/tmp` must hold the scratch directory), the container driver, the
## directory of the modules that the driver imports, the seconds the container
## may run, and the held native lease.
export type Runtime = {
  adapter_root: Path,
  driver: Path,
  module_root: Path,
  timeout_seconds: Int,
  lease: leases.NativeLease?,
}

## A product binary as the report records it.
export type ProductRecord = {path: Str, sha256: Str, bytes: Int, mode: Int}

## A product snapshot: its record and its file identity (device, inode, mode).
export type Product = {record: ProductRecord, identity: List[Int]}

## The resource admission command and its result.
export type Admission = {command: List[Str], exit_code: Int, stdout: Str, stderr: Str}

## The commit and tree of the source checkout.
export type Revision = {commit: Str, tree: Str}

## The source files of a checkout by relative path: each entry has a `kind`
## (`file`, `link` or `deleted`) and the `mode`, `sha256` and `target` that
## kind has.
export type SourceSnapshot = Map[Map[Any]]

## The gate's binding of the report.
export type GateBinding = {source_digest: Str, product_digest: Str, product_mode: Int}

## What the oracle observed.
export type Oracle = {status: Int, stdout_sha256: Str, stderr_bytes: Int, effects: Map[Any]}

## The published report.
export type Report = {
  schema: Int,
  mode: Str,
  case: Str,
  script: Str,
  arguments: List[Str],
  correctness_complete: Bool,
  cleanup_complete: Bool,
  full_cohort_run: Bool,
  performance_complete: Bool,
  timing_complete: Bool,
  product: ProductRecord,
  product_source_binding: Str,
  gate_binding: GateBinding,
  performance_status: Str,
  performance_unresolved: Str,
  source_commit: Str,
  source_tree: Str,
  image_id: Str,
  tested_source: SourceSnapshot,
  fixture_root: Str,
  tested_fixtures: Any,
  resource_admission: Admission,
  resource_diagnostics: Any,
  oracle: Oracle,
}

## What a container run gave: the workload's stdout and the checked diagnostics.
export type Observed = {stdout: Bytes, diagnostics: Any}

## A case with its fixtures: the workload, its fixture root and the snapshot of
## the fixtures.
export type Qualified = {case: workloads.Workload, root: Path, fixtures: Any}

# The identity of the marker that a launch published, and the text it wrote.
type Quarantine = {lease: Str, marker_dev: Int, marker_ino: Int, lease_dev: Int, lease_ino: Int, message: Str}

## A refused or help command line: its status and the text to print.
export type Refusal = {status: Int, text: Str}

## The command line of a run.
export type Request = {config: Str, case: Str}

## The runtime of the adapter checkout at `adapter_root`, without a lease.
export pure default_runtime(adapter_root: Path) -> Runtime {
  Runtime(
    adapter_root:,
    driver: fp"{adapter_root}/dev/performance/focused_driver.xsh",
    module_root: fp"{adapter_root}/dev",
    timeout_seconds: DOCKER_TIMEOUT_SECONDS,
    lease: null,
  )
}

pure failed(message: Str) -> check.CheckError { .Failed(message) }

pure field(table: Map[Any], name: Str) -> Any {
  table.get(name) ?? null
}

# The integer `value` holds, which is not a Bool.
pure integer(value: Any) -> Int? {
  if let Ok(number) = value.require(Int) { number } else { null }
}

# The text `value` holds when it fully matches `pattern`.
pure matching(value: Any, pattern: Regex) -> Str? {
  if let Ok(text) = value.require(Str) {
    if pattern.matches(text) { text } else { null }
  } else {
    null
  }
}

# Whether `directory` is a directory whose path has no symlink.
proc unlinked_directory(directory: Path) [fs, error] -> Bool {
  guard (leases.entry_kind(directory, follow: true) ?? null) == "dir" else { return false }
  (directory.resolve() ?? p"") == directory
}

# `value` as an absolute path of the form `check.canonical` accepts.
pure path_field(value: Any) -> Result[Path, Error] {
  check.canonical(value.require(Str) ?? "")
}

## Fails when `path` holds a character that a Docker bind mount cannot carry.
export pure validate_mount_path(path: Path) -> Result[Unit, Error] {
  let value = path.display()
  check.ensure(
    ! (":" in value) and ! ("," in value),
    f"Docker bind mount path contains an unsupported delimiter: {path}",
  )
}

## The `--mount` value that binds `path` at the same path in the container.
export pure mount_spec(path: Path, readonly: Bool) -> Result[Str, Error] {
  validate_mount_path(path)
  Ok(f"type=bind,src={path},dst={path}" + (if readonly { ",readonly" } else { "" }))
}

## Checks a decoded focused config. The scratch directory must lie under
## `adapter_root/.work/tmp`.
export proc parse_config(value: Any, adapter_root: Path) [fs, error] -> Result[Config, Error] {
  check.fields(value, CONFIG_FIELDS, "focused config")
  let record = value.require(Map[Any])?
  check.ensure(integer(field(record, "schema")) == 1, "unsupported focused config schema")
  guard let commit = matching(field(record, "commit"), git_id) else {
    return Err(failed("focused commit must be a full lowercase Git ID"))
  }
  guard let tree = matching(field(record, "tree"), git_id) else {
    return Err(failed("focused tree must be a full lowercase Git ID"))
  }
  let source_root = path_field(field(record, "source_root"))?
  let xsh = path_field(field(record, "xsh"))?
  let scratch = path_field(field(record, "scratch"))?
  check.ensure(
    scratch.starts_with(fp"{adapter_root}/.work/tmp"),
    "focused scratch must be under the adapter checkout .work/tmp",
  )
  let measurement_value = field(record, "measurement")
  check.fields(measurement_value, ["fixtures", "output"], "focused measurement")
  let measurement = measurement_value.require(Map[Any])?
  let fixtures = path_field(field(measurement, "fixtures"))?
  let output = path_field(field(measurement, "output"))?
  for path in [source_root, xsh, scratch, fixtures] {
    validate_mount_path(path)
  }

  check.ensure(output.starts_with(scratch), "focused output must be under owned scratch")
  guard let image_id = matching(field(record, "image_id"), image_digest) else {
    return Err(failed("focused image_id must be an explicit full sha256 digest"))
  }
  guard let platform = matching(field(record, "platform"), platform_name) else {
    return Err(failed("focused platform must be linux/amd64 or linux/arm64"))
  }
  let binding_value = field(record, "gate_binding")
  check.fields(binding_value, BINDING_FIELDS, "focused gate binding")
  let binding = binding_value.require(Map[Any])?
  guard let source_digest = matching(field(binding, "source_digest"), sha256_digest) else {
    return Err(failed("focused gate source_digest must be a full lowercase SHA-256 digest"))
  }
  guard let product_digest = matching(field(binding, "product_digest"), sha256_digest) else {
    return Err(failed("focused gate product_digest must be a full lowercase SHA-256 digest"))
  }
  let product_mode = integer(field(binding, "product_mode")) ?? -1
  check.ensure(product_mode >= 0 and product_mode <= 0o7777, "focused gate product_mode must be mode bits")
  Ok(
    Config(
      source_root:,
      commit:,
      tree:,
      xsh:,
      scratch:,
      fixtures:,
      output:,
      image_id:,
      platform:,
      source_digest:,
      product_digest:,
      product_mode:,
    ),
  )
}

## The Git commit and tree of `config.source_root`, which must be the
## configured ones.
export proc source_revision(config: Config) [process, env, error] -> Result[Revision, Error] {
  let actual = Revision(
    commit: check.git(config.source_root, ["rev-parse", "HEAD"])?,
    tree: check.git(config.source_root, ["rev-parse", r"HEAD^{tree}"])?,
  )
  check.ensure(
    actual == Revision(commit: config.commit, tree: config.tree),
    "source commit or tree differs from focused configuration",
  )
  Ok(actual)
}

# One source file: a regular file by its mode and digest, a link by its target
# and, when it names a file, that file's digest, or a path that is gone.
proc source_entry(root: Path, relative: Path) [fs, env, error] -> Result[Map[Any], Error] {
  let entry = fp"{root}/{relative}"
  check.ensure(corpus.resolve_loose(entry)?.starts_with(root), f"source link escapes checkout: {relative}")
  let kind = leases.entry_kind(entry)?
  guard let found = kind else {
    let deleted: Map[Any] = {kind: "deleted"}
    return Ok(deleted)
  }
  if found == "symlink" {
    var link: Map[Any] = {kind: "link", target: entry.readlink()?.display()}
    if leases.entry_kind(corpus.resolve_loose(entry)?, follow: true)? == "file" {
      link["sha256"] = check.owned_digest(entry)?
    }

    return Ok(link)
  }

  check.ensure(found == "file", f"unsupported source input: {relative}")
  let regular: Map[Any] = {
    kind: "file",
    mode: fs.stat(entry, follow_symlinks: false)?.mode % MODE_MASK,
    sha256: check.owned_digest(entry)?,
  }
  Ok(regular)
}

## A snapshot of every tracked and unignored untracked file of the checkout at
## `root`.
export proc source_snapshot(root: Path) [fs, process, env, error] -> Result[SourceSnapshot, Error] {
  check.ensure(unlinked_directory(root), "source root must be an existing nonsymlink directory")
  check.ensure(
    check.git(root, ["rev-parse", "--show-toplevel"])? == root.display(),
    "source root must be a Git repository root",
  )
  let names = check.git_output(root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?
  var result: SourceSnapshot = {}
  for raw in names.split(b"\0") {
    continue when raw.is_empty()
    let relative = raw as Path
    result[relative.display()] = source_entry(root, relative)?
  }

  Ok(result)
}

## Runs the gate's source observer with the product, which prints the digest
## of the selected source.
export proc gate_source_digest(root: Path, xsh: Path) [fs, process, env, error] -> Result[Str, Error] {
  tokei.gate_source_digest(root, xsh)
}

## Snapshots the product binary: it must be an existing, unlinked, executable
## regular file.
export proc product_snapshot(file: Path) [fs, error] -> Result[Product, Error] {
  let message = "focused product must be an existing nonsymlink executable"
  check.ensure((file.resolve() ?? p"") == file, message)
  let info = fs.stat(file, follow_symlinks: false)?
  check.ensure(info.kind == "file" and (file.executable() ?? false), message)
  let record = ProductRecord(
    path: file.display(),
    sha256: check.owned_digest(file)?,
    bytes: info.size,
    mode: info.mode % MODE_MASK,
  )
  Ok(Product(record:, identity: [info.dev, info.ino, info.mode]))
}

## Runs `perf-gate-ready -s SCRATCH`; any result but status 0 means that the
## resources are unavailable.
export proc admission(config: Config) [process, error] -> Result[Admission, Error] {
  let command = ["perf-gate-ready", "-s", config.scratch.display()]
  let attempt = try run.capture --text --timeout=15s perf-gate-ready -s $config.scratch
  let done = attempt ?? { |failure| return Err(failed(f"focused resource admission unavailable: {failure.message}")) }
  let code = done.status.shell_code()?
  let detail = if done.stderr.trim() != "" { done.stderr.trim() } else { f"{code}" }
  check.ensure(code == 0, f"focused resource admission unavailable: {detail}")
  Ok(Admission(command:, exit_code: code, stdout: done.stdout, stderr: done.stderr))
}

# The fixture snapshot of a case: the entries of the package fixtures, or the
# work counts of a core case.
proc fixture_snapshot(config: Config, case_name: Str, root: Path) [fs, error] -> Result[Any, Error] {
  if case_name == "json-n" {
    let entries: Any = consolidation.snapshot(root)?
    Ok(entries)
  } else {
    json.decode(json.encode(core_cases.snapshot(root, config.source_root)?)?)
  }
}

# The json-n case: the fixtures that the gate prepared must be exactly the
# fixtures that the generator writes, and the frozen workload must be bound to
# them.
proc package_case(config: Config) [fs, error] -> Result[Qualified, Error] {
  let root = fp"{config.fixtures}/{consolidation.PACKAGE_ROW_SHAPES[0]}"
  check.ensure(unlinked_directory(root), "focused fixture root unavailable or linked")
  let directory = fs.tempdir_in(config.scratch)?
  defer { let _ = directory.close() }
  let reference = fp"{directory.host_path()?}/{consolidation.PACKAGE_ROW_SHAPES[0]}"
  consolidation.generate(reference, consolidation.PACKAGE_ROW_SHAPES[0])
  let snapshot = consolidation.snapshot(root)?
  check.ensure(snapshot == consolidation.snapshot(reference)?, "focused fixture/golden mismatch")
  let cases = workloads.frozen_workloads(config.fixtures, config.source_root, selected: ["json-n"])?
  check.ensure(cases.len() == 1 and cases[0].name == "json-n", "focused workload selection mismatch")
  let case = cases[0]
  check.ensure(case.arguments == [root.display()], "focused workload input binding mismatch")
  let entries: Any = snapshot
  Ok(Qualified(case:, root:, fixtures: entries))
}

# A core case: the descriptor and the fixture tree must be exactly the ones
# that the case generator describes.
proc core_case(config: Config, case_name: Str) [fs, error] -> Result[Qualified, Error] {
  let case = core_cases.describe_case(case_name, config.fixtures, config.source_root)?
  core_cases.validate_case(case, config.fixtures, config.source_root)
  let root = fp"{config.fixtures}/{case_name}"
  Ok(Qualified(case:, root:, fixtures: fixture_snapshot(config, case_name, root)?))
}

## The workload `case_name` with its fixture root and the snapshot of its
## fixtures, after the fixtures were checked against their generator.
export proc qualified_case(config: Config, case_name: Str) [fs, error] -> Result[Qualified, Error] {
  check.ensure(case_name in CASE_NAMES, "unsupported focused workload")
  if case_name == "json-n" { package_case(config) } else { core_case(config, case_name) }
}

## The report path, which must be fresh in a scratch directory that has no
## symlink.
export proc output_path(config: Config) [fs, error] -> Result[Path, Error] {
  check.ensure(unlinked_directory(config.scratch), "focused scratch unavailable or linked")
  let output = config.output
  let parent = output.parent()
  let fresh = output.starts_with(config.scratch) and unlinked_directory(parent) and leases.entry_kind(output)? == null
  check.ensure(fresh, "focused output must be fresh and under owned scratch")
  Ok(output)
}

## Checks that the output of the product, the source, the fixtures and the gate
## selection are those of the start of the run.
export proc assert_unchanged(
  config: Config,
  source: SourceSnapshot,
  source_digest: Str,
  revision: Revision,
  product: Product,
  case_name: Str,
  root: Path,
  fixtures: Any,
) [fs, process, env, error] -> Result[Unit, Error] {
  check.ensure(source_revision(config)? == revision, "source commit or tree changed during focused check")
  check.ensure(source_snapshot(config.source_root)? == source, "tested source changed during focused check")
  check.ensure(
    gate_source_digest(config.source_root, config.xsh)? == source_digest,
    "gate source selection changed during focused check",
  )
  let current = product_snapshot(config.xsh)?
  check.ensure(current == product, "tested product changed during focused check")
  check.ensure(
    current.record.sha256 == config.product_digest and current.record.mode == config.product_mode,
    "gate-prepared product changed during focused check",
  )
  check.ensure(fixture_snapshot(config, case_name, root)? == fixtures, "tested fixtures changed during focused check")
}

# Fences the native lease before a container starts: the marker and the lease
# text name the launch until `resolve_launch_quarantine` clears them.
proc prepare_quarantine(lease: leases.NativeLease, detail: Str) [fs, error] -> Result[Quarantine, Error] {
  let before = fs.stat(lease.native, follow_symlinks: false)?
  leases.mark_cleanup_unresolved(lease, detail)
  let marker = fs.stat(leases.marker_path(lease.native), follow_symlinks: false)?
  Ok(
    Quarantine(
      lease: lease.native.display(),
      marker_dev: marker.dev,
      marker_ino: marker.ino,
      lease_dev: before.dev,
      lease_ino: before.ino,
      message: f"{leases.UNRESOLVED_PREFIX} util-linux {detail}\n",
    ),
  )
}

## Clears the fence of the launch whose quarantine `QUARANTINE_VARIABLE`
## holds, once the container is proven gone: empties the lease file, then
## removes the marker. A marker or lease that is not the launch's, or one that
## cannot be removed, keeps the fence.
export proc resolve_launch_quarantine() [fs, process, env, time, error] -> Result[Unit, Error] {
  let quarantine = json.decode(env.get(QUARANTINE_VARIABLE)?)?.require(Quarantine)?
  let lease = fp"{quarantine.lease}"
  let marker = leases.marker_path(lease)
  let current = fs.stat(marker, follow_symlinks: false)?
  check.ensure(
    current.kind == "file" and current.dev == quarantine.marker_dev and current.ino == quarantine.marker_ino,
    "cleanup marker identity changed before resolution",
  )
  let native = fs.stat(lease, follow_symlinks: false)?
  check.ensure(
    native.kind == "file" and native.dev == quarantine.lease_dev and native.ino == quarantine.lease_ino,
    "native lease identity changed before resolution",
  )
  lease.truncate(0)
  fs.sync_path(lease)
  match marker.remove(missing_ok: false) {
    Ok(_) => fs.sync_path(marker.parent())
    Err(failure) => {
      let restored = bytes.from_text(quarantine.message)
      let _ = try {
        let _ = bytes.write_at(lease, 0, restored, regular: true)?
        lease.truncate(restored.len())
      }
      return Err(failure)
    }
  }
}

## The `docker run` command of a case: offline, read-only, with the product, the
## fixtures and the modules mounted read-only, `work` the one writable mount,
## and the driver as the container's command.
export proc launch_command(
  config: Config,
  case: workloads.Workload,
  work: Path,
  rt: Runtime,
) [fs, env, error] -> Result[List[Str], Error] {
  let who = user.current()?
  var command = [
    "docker",
    "run",
    "--rm",
    "--init",
    "--platform",
    config.platform,
    "--network",
    "none",
    "--read-only",
    "--cpus=2",
    "--memory=4g",
    "--memory-swap=4g",
    "--tmpfs",
    "/tmp",
    "--user",
    f"{who.uid}:{who.gid}",
  ]
  var mounted = []
  var wanted = [config.source_root, config.xsh, config.fixtures, work]
  wanted += [rt.module_root] when ! rt.module_root.starts_with(config.source_root)
  for path in wanted {
    continue when path in mounted
    mounted += [path]
    command += ["--mount", mount_spec(path, path != work)?]
  }

  var variables: Map[Str] = {XSH_MODULE_PATH: rt.module_root.display()}
  for {key, value} in fresh_source.ENVIRONMENT {
    variables[key] = value
  }

  for {key, value} in variables {
    command += ["--env", f"{key}={value}"]
  }

  command += [
    "-w",
    config.source_root.display(),
    config.image_id,
    config.xsh.display(),
    rt.driver.display(),
    "--",
    work.display(),
  ]
  Ok(command + workloads.argv(case, config.xsh))
}

# A decoded JSON document in which a repeated key is a check failure, as
# `check.read_json` reports it.
pure decode_unique(text: Str) -> Result[Any, Error] {
  match json.decode(text) {
    Ok(value) => Ok(value)
    Err(failure) => {
      let parts = rx"^duplicate key `(.*)`$".captures(failure.message)
      return Err(failed(f"duplicate JSON field: {parts[1]}")) when parts.len() == 2
      Err(failed("focused observation driver returned malformed JSON"))
    }
  }
}

# The bytes of a base64 field, or the failure that malformed output is.
pure decoded_output(value: Any) -> Result[Bytes, Error] {
  let text = value.require(Str) ?? { |_| return Err(failed("malformed focused observation output")) }
  if let Ok(data) = text.base64_decode() {
    Ok(data)
  } else {
    Err(failed("malformed focused observation output"))
  }
}

## What the driver reported for `case`: its stdout, and its diagnostics after
## the check that they are well formed. The workload's status, output, error
## output and effects must be exactly right, or the run is a workload failure.
export pure observation(container: check.DockerRun, case: workloads.Workload) -> Result[Observed, Error] {
  check.ensure(
    container.status == 0 and container.stderr.is_empty(),
    f"focused observation driver failed: status={container.status}, stderr={tokei.bytes_repr(container.stderr)}",
  )
  let text = container.stdout.utf8() ?? { |_| return Err(failed("focused observation driver returned malformed JSON")) }
  let decoded = decode_unique(text)?
  let malformed = failed("malformed focused observation")
  let envelope = decoded.require(Map[Any]) ?? { |_| return Err(malformed) }
  let workload = field(envelope, "workload").require(Map[Any]) ?? { |_| return Err(malformed) }
  guard field(workload, "stdout_base64").require(Str) is Ok(_) else { return Err(malformed) }
  let actual_stdout = decoded_output(field(workload, "stdout_base64"))?
  let actual_stderr = decoded_output(field(workload, "stderr_base64"))?
  let exact = integer(field(workload, "status")) == 0
    and field(workload, "timed_out") == false
    and actual_stderr.is_empty()
    and (json.encode(field(workload, "effects")) ?? "") == "{}"
    and actual_stdout == case.expected_stdout
  if ! exact {
    return Err(FocusedError.WorkloadFailure("focused workload status/output/stderr/effects oracle failed"))
  }

  Ok(Observed(stdout: actual_stdout, diagnostics: diagnostics.checked(field(envelope, "resource_diagnostics"))))
}

## Runs the case in its container under the held lease, after the image check,
## and returns what the driver reported. The lease is fenced from just before
## the launch until the container is proven gone.
export proc observe(
  config: Config,
  case: workloads.Workload,
  work: Path,
  rt: Runtime,
) [fs, process, env, time, error, io] -> Result[Observed, Error] {
  guard let lease = rt.lease else { return Err(failed("container execution requires the original native lease")) }
  let command = launch_command(config, case, work, rt)?
  tokei.verify_image_id(config.image_id)
  let quarantine = prepare_quarantine(lease, f"focused {case.name}: container launch in progress")?
  let overlay: Map[Str] = {XSH_FOCUSED_QUARANTINE: json.encode(quarantine)?}
  let finished = env (overlay) {
    check.checked_docker(command, config.scratch, rt.timeout_seconds, on_cleanup_verified: resolve_launch_quarantine)?
  }?
  observation(finished, case)
}

## Writes `report` as indented JSON with sorted keys to the new file
## `output`, through a private temporary file beside it. An existing `output`
## is left as it is.
export proc publish_report(output: Path, report: Report) [fs, error] -> Result[Unit, Error] {
  let staged = fs.temp_sibling(output)?
  staged.write(json.encode(report, pretty: true)? + "\n", mode: 0o600)
  fs.sync_path(staged)
  match fs.rename_noreplace(staged, output) {
    Ok(_) => {}
    Err(failure) => {
      let _ = staged.remove()
      return Err(failure)
    }
  }
}

# The admission and the container run of a case.
type Contained = {admission: Admission, observed: Observed}

# The container run of a case in a fresh work directory under the scratch
# directory, which is removed afterwards.
proc contained(
  config: Config,
  case: workloads.Workload,
  rt: Runtime,
) [fs, process, env, time, error, io] -> Result[Contained, Error] {
  let directory = fs.tempdir_in(config.scratch)?
  defer { let _ = directory.close() }
  let work = fp"{directory.host_path()?}/work"
  work.mkdir()
  let admitted = admission(config)?
  let observed = observe(config, case, work, rt)?
  Ok(Contained(admission: admitted, observed:))
}

## Qualifies the case under the held lease and publishes its report. The
## report says that correctness was observed and that no performance was.
export proc qualify(
  config: Config,
  case_name: Str,
  rt: Runtime,
) [fs, process, env, time, error, io] -> Result[Report, Error] {
  guard rt.lease != null else { return Err(failed("container execution requires the original native lease")) }
  let output = output_path(config)?
  let revision = source_revision(config)?
  let source = source_snapshot(config.source_root)?
  let source_digest = gate_source_digest(config.source_root, config.xsh)?
  check.ensure(source_digest == config.source_digest, "source differs from gate selection")
  let product = product_snapshot(config.xsh)?
  check.ensure(
    product.record.sha256 == config.product_digest and product.record.mode == config.product_mode,
    "product differs from gate preparation",
  )
  let ready = qualified_case(config, case_name)?
  let script = ready.case.script
  check.ensure(
    (leases.entry_kind(script, follow: true) ?? null) == "file" and (script.resolve() ?? p"") == script,
    "focused workload script unavailable or linked",
  )
  let ran = contained(config, ready.case, rt)?
  let stdout_digest = hash.sha256(ran.observed.stdout).hex()
  assert_unchanged(config, source, source_digest, revision, product, case_name, ready.root, ready.fixtures)
  let report = Report(
    schema: 1,
    mode: "focused-correctness",
    case: ready.case.name,
    script: script.display(),
    arguments: ready.case.arguments,
    correctness_complete: true,
    cleanup_complete: true,
    full_cohort_run: false,
    performance_complete: false,
    timing_complete: false,
    product: product.record,
    product_source_binding: "gate-prepared-product-bound-to-source-snapshot",
    gate_binding: GateBinding(source_digest:, product_digest: config.product_digest, product_mode: config.product_mode),
    performance_status: "not-measured",
    performance_unresolved: "controlled performance measurements are not qualified",
    source_commit: revision.commit,
    source_tree: revision.tree,
    image_id: config.image_id,
    tested_source: source,
    fixture_root: ready.root.display(),
    tested_fixtures: ready.fixtures,
    resource_admission: ran.admission,
    resource_diagnostics: ran.observed.diagnostics,
    oracle: Oracle(status: 0, stdout_sha256: stdout_digest, stderr_bytes: 0, effects: {}),
  )
  publish_report(output, report)
  Ok(report)
}

## The usage text of the entry.
export pure usage_text() -> Str {
  let indent = [" " for position in range("usage: ".byte_len() + PROGRAM.byte_len() + 1)].join("")
  f"usage: {PROGRAM} [-h] --config CONFIG\n{indent}--case {case_choices()}\n"
}

pure case_choices() -> Str {
  "{" + CASE_NAMES.join(",") + "}"
}

## The help text of the entry.
export pure help_text() -> Str {
  usage_text() + f"\noptions:\n  -h, --help            show this help message and exit\n  --config CONFIG\n  --case {case_choices()}\n"
}

pure refused(message: Str) -> Refusal {
  Refusal(2, f"{usage_text()}{PROGRAM}: error: {message}\n")
}

# Whether `argparse` reads `word` as an option and not as a value: it starts
# with a dash, is not a lone dash, a negative number or a word with a space.
pure option_like(word: Str) -> Bool {
  word.starts_with("-") and word != "-" and ! negative_number.matches(word) and ! (" " in word)
}

# The long options that `name` abbreviates, as `argparse` allows.
pure abbreviated(name: Str) -> List[Str] {
  [option for option in LONG_OPTIONS if option.starts_with(name)]
}

## The command line as `argparse` read it: `--config FILE` and
## `--case NAME`, each as `--option=value` or abbreviated, the last of a
## repeated option winning. `-h` or `--help` is a help request that returns
## status 0; every refusal returns status 2 with the usage and the reason.
export pure parse_arguments(argv: List[Str]) -> Result[Request, Refusal] {
  var config = null
  var case = null
  var index = 0
  let extra: List[Str] = collect {
    while index < argv.len() {
      let word = argv[index]
      index += 1
      if word == "--" {
        yield @argv[index - 1..]
        index = argv.len()
        continue
      }

      if word == "--help" or (word.starts_with("-h") and ! word.starts_with("--")) {
        return Err(Refusal(0, help_text()))
      }

      if ! word.starts_with("--") {
        yield word
        continue
      }

      let split = word.find("=")
      let name = if let at = split { word.byte_slice(0, length: at) } else { word }
      if "--help".starts_with(name) and name.byte_len() > 2 {
        if let at = split {
          return Err(refused(f"argument -h/--help: ignored explicit argument '{word.byte_slice(at + 1)}'"))
        }

        return Err(Refusal(0, help_text()))
      }

      let options = if name in LONG_OPTIONS { [name] } else { abbreviated(name) }
      if options.is_empty() {
        yield word
        continue
      }

      return Err(refused(f"ambiguous option: {word} could match {options.join(", ")}")) when options.len() > 1
      let option = options[0]
      var value = null
      if let at = split {
        value = word.byte_slice(at + 1)
      } else if index < argv.len() and ! option_like(argv[index]) {
        value = argv[index]
        index += 1
      }

      guard let given = value else { return Err(refused(f"argument {option}: expected one argument")) }
      if option == "--case" {
        if given not in CASE_NAMES {
          let choices = [f"'{choice}'" for choice in CASE_NAMES].join(", ")
          return Err(refused(f"argument --case: invalid choice: '{given}' (choose from {choices})"))
        }

        case = given
      } else {
        config = given
      }
    }
  }

  var missing = []
  missing += ["--config"] when config == null
  missing += ["--case"] when case == null
  return Err(refused(f"the following arguments are required: {missing.join(", ")}")) when ! missing.is_empty()
  return Err(refused(f"unrecognized arguments: {extra.join(" ")}")) when ! extra.is_empty()
  Ok(Request(config: config ?? "", case: case ?? ""))
}

pure limits(binding: Str) -> Str {
  f"Product source binding: {binding}\nPerformance: not measured\nFull cohort: not run\n"
}

## The stdout lines of a run that qualified its case.
export pure passed_text(case_name: Str) -> Str {
  f"Selected workload: {case_name} correctness passed\n{limits(BOUND)}"
}

## The stderr lines of a run that stopped incomplete.
export pure incomplete_text(reason: Str) -> Str {
  f"Selected workload: incomplete\nReason: {reason}\n{limits(UNBOUND)}"
}

## The stderr lines of a run whose workload gave a wrong result.
export pure failed_text(reason: Str) -> Str {
  f"Selected workload: failed\nReason: {reason}\n{limits(UNBOUND)}"
}

## The stderr lines of a run that the signal `name` stopped.
export pure cancelled_text(name: Str) -> Str {
  f"Selected workload: cancelled\nReason: {name}\n{limits(UNBOUND)}"
}

## A failure as the run reports it: its message, then a `Detail:` line for
## each note that the container cleanup attached.
export pure reason(failure: Error) -> Str {
  match failure {
    check.DockerRunError.Timeout {message, notes, ..} => [message, @[f"Detail: {note}" for note in notes]].join("\n")
    check.DockerRunError.Failed {message, notes, ..} => [message, @[f"Detail: {note}" for note in notes]].join("\n")
    else => failure.message
  }
}

## Runs the command line `argv` and returns its exit status: 0 when the case
## qualified, 1 when its workload gave a wrong result, 2 when the run is
## incomplete or the command line was refused. `rt` gives the adapter checkout;
## its lease is taken here, after the config is checked. A signal ends the
## run in the entry's hook.
export proc run_main(argv: List[Str], rt: Runtime) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let request = parse_arguments(argv) ?? { |refusal|
    if refusal.status == 0 { io.write_stdout(refusal.text) } else { io.write_stderr(refusal.text) }
    return Ok(refusal.status)
  }
  let outcome = try {
    let config = parse_config(check.read_json(fp"{request.config}")?, rt.adapter_root)?
    let lease = leases.native_lease(config.source_root)?
    qualify(
      config,
      request.case,
      Runtime(
        adapter_root: rt.adapter_root,
        driver: rt.driver,
        module_root: rt.module_root,
        timeout_seconds: rt.timeout_seconds,
        lease:,
      ),
    )?
  }
  match outcome {
    Ok(report) => {
      io.write_stdout(passed_text(report.case))
      Ok(0)
    }
    Err(FocusedError.WorkloadFailure {message}) => {
      io.write_stderr(failed_text(message))
      Ok(1)
    }
    Err(failure) => {
      io.write_stderr(incomplete_text(reason(failure)))
      Ok(2)
    }
  }
}
