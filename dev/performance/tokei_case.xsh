##! The Tokei correctness scenario: on the pinned uutils Rust corpus, the XSH
##! product under test and Tokei 14.0.0 must select exactly the files of the
##! pinned Git source. `tokei_scenario.xsh` is the command-line entry:
##!
##!     xsh dev/performance/tokei_scenario.xsh -- --config FILE
##!
##! The config binds the source, the corpus, both products, the scratch
##! directory, the report path, the Docker image and the gate's digests. Under
##! the native campaign lease the scenario checks the source and the products,
##! projects the corpus (`tokei_corpus.xsh`), runs `tokei_driver.xsh` with the
##! XSH product inside an offline, read-only container to write both reports,
##! reconciles their file sets, checks that nothing changed, and publishes a
##! JSON report. Performance is not measured. The signal hooks live in the
##! entry, since an imported module cannot declare them.

use leases
use performance.tokei_corpus as corpus

## The case name in the report and in every status line.
export const CASE_NAME = "tokei-rust-correctness"

## The `tokei --version` line the reference must print.
export const TOKEI_VERSION = "tokei 14.0.0 compiled with serialization support: json"

## The Tokei source commit that the reference is expected to come from.
export const TOKEI_COMMIT = "8cdd6fa3a54f8cd69442d2f00effb29aa3110353"

const CONFIG_FIELDS = [
  "schema",
  "image_id",
  "platform",
  "source_root",
  "corpus_root",
  "commit",
  "tree",
  "xsh",
  "tokei",
  "scratch",
  "output",
  "gate_binding",
]
const BINDING_FIELDS = ["source_digest", "xsh_digest", "xsh_mode", "tokei_digest", "tokei_mode"]
const PATH_FIELDS = ["source_root", "corpus_root", "xsh", "tokei", "scratch", "output"]
const COUNT_FIELDS = ["code", "comments", "blanks"]
const git_id = rx"^[0-9a-f]{40}$"
const sha256_digest = rx"^[0-9a-f]{64}$"
const image_digest = rx"^sha256:[0-9a-f]{64}$"
const platform_name = rx"^linux/(amd64|arm64)$"
const container_id = rx"^[0-9a-f]{12,64}$"
const OWNER_LABEL = "org.xsh.final-performance.owner"
const STAGE_LABEL = "org.xsh.final-performance.stage"
const DOCKER_TIMEOUT_NS = 240000000000
const DOCKER_OUTPUT_LIMIT = 16777216
const hex_digits = "0123456789abcdef"
const printable = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"
const usage_text = "usage: tokei_scenario.xsh [-h] --config CONFIG"

## A scenario that could not be qualified.
export error CheckError = Invalid

## The checked scenario config.
export type Config = {
  source_root: Path,
  corpus_root: Path,
  commit: Str,
  tree: Str,
  xsh: Path,
  tokei: Path,
  scratch: Path,
  output: Path,
  image_id: Str,
  platform: Str,
  source_digest: Str,
  xsh_digest: Str,
  xsh_mode: Int,
  tokei_digest: Str,
  tokei_mode: Int,
}

## What the scenario runs with: the checkout that holds this adapter (its
## `.work/tmp` must hold the scratch directory), the driver script, the pinned
## corpus commit and its least file count, and the held native lease. Tests
## pin a fixture commit and lower the file count.
export type Runtime = {
  adapter_root: Path,
  driver: Path,
  corpus_revision: Str,
  corpus_min_files: Int,
  lease: leases.NativeLease?,
}

## A product binary as the report records it.
export type ProductRecord = {path: Str, sha256: Str, bytes: Int, mode: Int}

## A product snapshot: its record and its file identity (device, inode, mode).
export type Product = {record: ProductRecord, identity: List[Int]}

## The resource admission command and its result.
export type Admission = {command: List[Str], exit_code: Int, stdout: Str, stderr: Str}

## Rust line counts of one report.
export type Counts = {code: Int, comments: Int, blanks: Int}

## The Rust line counts of both reports and their difference.
export type LineCounts = {xsh: Counts, tokei: Counts, xsh_minus_tokei: Counts}

## The commit and tree of the source checkout.
export type Revision = {commit: Str, tree: Str}

## How each product is bound in the report.
export type ProductBindings = {xsh: Str, tokei: Str}

## The two product records of the report.
export type Products = {xsh: ProductRecord, tokei: ProductRecord}

## What the report says of the Tokei reference.
export type TokeiReference = {version: Str, expected_source_commit: Str, source_provenance: Str, binary_sha256: Str}

## The published scenario report.
export type Report = {
  schema: Int,
  mode: Str,
  case: Str,
  correctness_complete: Bool,
  cleanup_complete: Bool,
  full_cohort_run: Bool,
  performance_complete: Bool,
  timing_complete: Bool,
  performance_status: Str,
  source_commit: Str,
  source_tree: Str,
  source_digest: Str,
  image_id: Str,
  product_bindings: ProductBindings,
  products: Products,
  resource_admission: Admission,
  tokei_reference: TokeiReference,
  p0_qualification: Str,
  corpus: corpus.Projection,
  reconciliation: corpus.Reconciliation,
  rust_line_counts: LineCounts,
}

## The result of an owned container run.
export type DockerResult = {status: Int, stdout: Bytes, stderr: Bytes}

type Observation = {tokei_version: Str, xsh_report: Str, tokei_report: Str}

type Quarantine = {marker_dev: Int, marker_ino: Int, lease_dev: Int, lease_ino: Int, message: Bytes}

type Cleanup = {resolved: Bool, detail: Str}

type CommandResult = {code: Int, stdout: Str, stderr: Str}

## A refused or help command line: its status and the text to print.
export type Refusal = {status: Int, text: Str}

pure invalid(message: Str) -> CheckError { .Invalid(message) }

## The runtime of the adapter checkout at `adapter_root`, without a lease.
export pure default_runtime(adapter_root: Path) -> Runtime {
  Runtime(
    adapter_root:,
    driver: fp"{adapter_root}/dev/performance/tokei_driver.xsh",
    corpus_revision: corpus.UUTILS_COMMIT,
    corpus_min_files: corpus.MIN_UUTILS_RUST_FILES,
    lease: null,
  )
}

# A list of names as Python's `repr` gives it: `['a', 'b']`.
pure names_repr(names: List[Str]) -> Str {
  "[" + [f"'{name}'" for name in names].join(", ") + "]"
}

# A byte as Python's `repr` shows it inside `b'...'`.
pure byte_text(code: Int, quote: Int) -> Str {
  return "\\\\" when code == 92
  return "\\'" when code == 39 and quote == 39
  return "\\n" when code == 10
  return "\\t" when code == 9
  return "\\r" when code == 13
  return printable[code - 32..code - 31] when code >= 32 and code < 127
  "\\x" + hex_digits[code / 16..code / 16 + 1] + hex_digits[code % 16..code % 16 + 1]
}

## Bytes in the form Python's `repr` gives them: `b'...'`.
export pure bytes_repr(data: Bytes) -> Str {
  let doubled = data.find(b"'") != null and data.find(b"\"") == null
  let quote = if doubled { 34 } else { 39 }
  let mark = if doubled { "\"" } else { "'" }
  "b" + mark + [byte_text(data.byte_at(index) ?? 0, quote) for index in range(data.len())].join("") + mark
}

# The decoded object `value` when it has exactly the `expected` fields.
pure fields(value: Any, expected: List[Str], label: Str) -> Result[Record, CheckError] {
  let wrong = invalid(f"{label}: expected fields {names_repr(expected |> sort)}")
  let record = value.require(Record) ?? { |_| return Err(wrong) }
  guard set.from(record.keys()) == set.from(expected) else { return Err(wrong) }
  Ok(record)
}

# An explicit absolute path as `check.canonical` took it: `.` components and
# repeated separators are dropped, and `..` is refused.
pure canonical(value: Any) -> Result[Path, CheckError] {
  let text = value.require(Str) ?? { |_| return Err(invalid("path must be explicit")) }
  guard text != "" else { return Err(invalid("path must be explicit")) }
  let parts = [part for part in text.split("/") if part != "" and part != "."]
  let normal = "/" + parts.join("/")
  guard text.starts_with("/") and ! (".." in parts) else {
    return Err(
      invalid(
        f"path must be absolute and contain no symlinks: {if text.starts_with("/") { normal } else { parts.join("/") }}",
      ),
    )
  }
  Ok(fp"{normal}")
}

# The kind of the entry at `entry` without following a final symlink, or null.
proc entry_kind(entry: Path) [fs, error] -> Result[Str?, Error] { leases.entry_kind(entry) }

# Whether `directory` is a directory whose path has no symlink.
proc unlinked_directory(directory: Path) [fs, error] -> Bool {
  guard (leases.entry_kind(directory, follow: true) ?? null) == "dir" else { return false }
  (directory.resolve() ?? p"") == directory
}

proc required_int(record: Record, name: Str) -> Int? {
  let value = record.get(name) ?? null
  if let number is Int = value { number } else { null }
}

proc required_text(record: Record, name: Str, pattern: Regex) -> Str? {
  let value = record.get(name) ?? null
  if let text is Str = value { if pattern.matches(text) { text } else { null } } else { null }
}

## Checks a decoded scenario config. The scratch directory must lie under
## `adapter_root/.work/tmp`.
export proc parse_config(value: Any, adapter_root: Path) [fs, error] -> Result[Config, Error] {
  let record = fields(value, CONFIG_FIELDS, "Tokei scenario config")?
  guard required_int(record, "schema") == 1 else { return Err(invalid("unsupported Tokei scenario config schema")) }
  guard let commit = required_text(record, "commit", git_id) else {
    return Err(invalid("Tokei scenario commit must be a full lowercase Git ID"))
  }
  guard let tree = required_text(record, "tree", git_id) else {
    return Err(invalid("Tokei scenario tree must be a full lowercase Git ID"))
  }
  var paths = {name: canonical(record.get(name)?)? for name in PATH_FIELDS}
  let scratch = paths.get("scratch")?
  let output = paths.get("output")?
  guard scratch.starts_with(fp"{adapter_root}/.work/tmp") else {
    return Err(invalid("Tokei scenario scratch must be under adapter .work/tmp"))
  }
  guard unlinked_directory(scratch) else { return Err(invalid("Tokei scenario scratch is unavailable or linked")) }
  guard output.starts_with(scratch) else { return Err(invalid("Tokei scenario output must be under owned scratch")) }
  guard unlinked_directory(output.parent()) else {
    return Err(invalid("Tokei scenario report parent is unavailable or linked"))
  }
  guard let image_id = required_text(record, "image_id", image_digest) else {
    return Err(invalid("Tokei scenario image ID must be a full sha256 digest"))
  }
  guard let platform = required_text(record, "platform", platform_name) else {
    return Err(invalid("Tokei scenario platform must be linux/amd64 or linux/arm64"))
  }
  let binding = fields(record.get("gate_binding")?, BINDING_FIELDS, "Tokei scenario gate binding")?
  var digests: Map[Str] = {}
  for name in ["source_digest", "xsh_digest", "tokei_digest"] {
    guard let digest = required_text(binding, name, sha256_digest) else {
      return Err(invalid(f"Tokei scenario {name} must be a full SHA-256 digest"))
    }
    digests[name] = digest
  }

  var modes: Map[Int] = {}
  for name in ["xsh_mode", "tokei_mode"] {
    let mode = required_int(binding, name) ?? -1
    guard mode >= 0 and mode <= 0o7777 else { return Err(invalid(f"Tokei scenario {name} must be mode bits")) }
    modes[name] = mode
  }

  Ok(
    Config(
      source_root: paths.get("source_root")?,
      corpus_root: paths.get("corpus_root")?,
      commit:,
      tree:,
      xsh: paths.get("xsh")?,
      tokei: paths.get("tokei")?,
      scratch:,
      output:,
      image_id:,
      platform:,
      source_digest: digests.get("source_digest")?,
      xsh_digest: digests.get("xsh_digest")?,
      xsh_mode: modes.get("xsh_mode")?,
      tokei_digest: digests.get("tokei_digest")?,
      tokei_mode: modes.get("tokei_mode")?,
    ),
  )
}

## Reads a scenario config file as JSON; a repeated key is refused.
export proc read_config(file: Path) [fs, error] -> Result[Any, Error] {
  let text = file.read_text() ?? { |failure|
    if failure.errno == 2 { return Err(invalid(f"[Errno 2] No such file or directory: '{file}'")) }
    return Err(failure)
  }
  json.decode(text) ?? { |failure|
    if failure.message.starts_with("duplicate key `") and failure.message.ends_with("`") {
      let key = failure.message["duplicate key `".count_chars()..failure.message.count_chars() - 1]
      return Err(invalid(f"duplicate JSON field: {key}"))
    }

    return Err(invalid(f"invalid config JSON: {failure.message}"))
  }
}

## The SHA-256 of a file's contents.
export proc owned_digest(file: Path) [fs, error] -> Result[Str, Error] { hash.sha256(file)?.hex() }

## Snapshots a product binary and checks it against its gate binding.
export proc product(file: Path, digest: Str, mode: Int, label: Str) [fs, error] -> Result[Product, Error] {
  guard (file.resolve() ?? p"") == file else { return Err(invalid(f"{label} product must not be linked")) }
  let info = fs.stat(file, follow_symlinks: false)?
  guard info.kind == "file" and file.executable() else {
    return Err(invalid(f"{label} product must be a regular executable"))
  }
  let record = ProductRecord(
    path: file.display(),
    sha256: owned_digest(file)?,
    bytes: info.size,
    mode: info.mode % 0o10000,
  )
  guard record.sha256 == digest and record.mode == mode else {
    return Err(invalid(f"{label} product differs from gate binding"))
  }
  Ok(Product(record:, identity: [info.dev, info.ino, info.mode]))
}

## The `--mount` value that binds `path` at the same path in the container.
export pure mount(file: Path, readonly: Bool) -> Result[Str, CheckError] {
  let value = file.display()
  guard ! (":" in value) and ! ("," in value) else {
    return Err(invalid(f"Docker bind mount path contains unsupported delimiter: {file}"))
  }
  Ok(f"type=bind,src={value},dst={value}" + (if readonly { ",readonly" } else { "" }))
}

## Runs `perf-gate-ready -s SCRATCH` and returns its record; any other result
## than status 0 makes the resources unavailable.
export proc admission(config: Config) [process, error] -> Result[Admission, Error] {
  let command = ["perf-gate-ready", "-s", config.scratch.display()]
  let result = try run.capture --text --timeout=15s perf-gate-ready -s $config.scratch
  let done = result ?? { |failure| return Err(invalid(f"focused resource admission unavailable: {failure.message}")) }
  let code = done.status.shell_code()?
  let reason = if done.stderr.trim() != "" { done.stderr.trim() } else { f"{code}" }
  guard code == 0 else { return Err(invalid(f"focused resource admission unavailable: {reason}")) }
  Ok(Admission(command:, exit_code: code, stdout: done.stdout, stderr: done.stderr))
}

## Checks that Docker resolves `image_id` to itself and that the image
## declares no volumes.
export proc verify_image_id(image_id: Str) [process, error] {
  let id_format = "--format={{.Id}}"
  let inspected = try run.capture --text --timeout=15s docker image inspect $id_format $image_id
  let identity = inspected ?? { |failure|
    return Err(invalid(f"focused Docker image inspection failed: {failure.message}"))
  }
  guard identity.status.shell_code()? == 0 else {
    return Err(invalid(f"focused Docker image inspection failed: {identity.stderr.trim()}"))
  }
  guard identity.stdout.trim() == image_id else { return Err(invalid("Docker resolved a different focused image ID")) }
  let volume_format = "--format={{json .Config.Volumes}}"
  let listed = try run.capture --text --timeout=15s docker image inspect $volume_format $image_id
  let volumes = listed ?? { |failure|
    return Err(invalid(f"focused Docker volume inspection failed: {failure.message}"))
  }
  guard volumes.status.shell_code()? == 0 else {
    return Err(invalid(f"focused Docker volume inspection failed: {volumes.stderr.trim()}"))
  }
  let declared = json.decode(volumes.stdout) ?? { |_|
    return Err(invalid("focused Docker volume inspection returned malformed JSON"))
  }
  let empty = if let table is Record = declared { table.keys().is_empty() } else { declared == null }
  guard empty else { return Err(invalid("focused Docker image declares writable volumes")) }
}

# Runs Git in `root` without inherited `GIT_*` variables, optional locks,
# replace refs or user excludes, and returns its stdout.
proc git_output(root: Path, arguments: List[Str]) [process, env, error] -> Result[Bytes, Error] {
  let prefix = corpus.git_prefix()?.require(NonEmpty[Str])?
  let safe = f"safe.directory={root}"
  let result = try run.capture --bytes --timeout=15s @prefix GIT_OPTIONAL_LOCKS=0 git -C $root -c $safe -c \
    core.excludesFile=/dev/null @arguments
  let done = result ?? { |failure| return Err(invalid(f"git {arguments.join(" ")} failed: {failure.message}")) }
  let code = done.status.shell_code()?
  guard code == 0 else { return Err(invalid(f"git {arguments.join(" ")} returned non-zero exit status {code}")) }
  Ok(done.stdout)
}

proc git_text(root: Path, arguments: List[Str]) [process, env, error] -> Result[Str, Error] {
  Ok(git_output(root, arguments)?.utf8()?.trim())
}

## The commit and tree of `config.source_root`, which must be the configured
## ones.
export proc source_revision(config: Config) [process, env, error] -> Result[Revision, Error] {
  let actual = Revision(
    commit: git_text(config.source_root, ["rev-parse", "HEAD"])?,
    tree: git_text(config.source_root, ["rev-parse", r"HEAD^{tree}"])?,
  )
  guard actual == Revision(commit: config.commit, tree: config.tree) else {
    return Err(invalid("source commit or tree differs from focused configuration"))
  }
  Ok(actual)
}

## A snapshot of every tracked and unignored untracked file of the checkout
## at `root`: its kind, mode and SHA-256, or its link target.
export proc source_snapshot(root: Path) [fs, process, env, error] -> Result[Map[Str], Error] {
  guard (root.resolve() ?? p"") == root and unlinked_directory(root) else {
    return Err(invalid("source root must be an existing nonsymlink directory"))
  }
  guard git_text(root, ["rev-parse", "--show-toplevel"])? == root.display() else {
    return Err(invalid("source root must be a Git repository root"))
  }
  let names = git_output(root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?
  var result: Map[Str] = {}
  for raw in names.split(b"\0") {
    continue when raw.is_empty()
    let relative = (Path.parse_bytes(raw) ?? p"?").display()
    let entry = fp"{root}/{relative}"
    guard corpus.resolve_loose(entry)?.starts_with(root) else {
      return Err(invalid(f"source link escapes checkout: {relative}"))
    }
    let kind = entry_kind(entry)?
    if kind == null {
      result[relative] = "deleted"
      continue
    }

    if kind == "symlink" {
      let target = entry.readlink()?.display()
      let followed = leases.entry_kind(entry, follow: true)?
      result[relative] = if followed == "file" { f"link {target} {owned_digest(entry)?}" } else { f"link {target}" }
      continue
    }

    guard kind == "file" else { return Err(invalid(f"unsupported source input: {relative}")) }
    result[relative] = f"file {fs.stat(entry, follow_symlinks: false)?.mode % 0o10000} {owned_digest(entry)?}"
  }

  Ok(result)
}

## The digest that `XSH dev/gate_source.xsh` prints for the checkout at
## `root`.
export proc gate_source_digest(root: Path, xsh: Path) [fs, process, env, error] -> Result[Str, Error] {
  let observer = fp"{root}/dev/gate_source.xsh"
  let result = cd (root) { try run.capture --text --timeout=30s $xsh $observer }?
  let done = result ?? { |failure| return Err(invalid(f"gate source observation failed: {failure.message}")) }
  guard done.status.shell_code()? == 0 else {
    return Err(invalid(f"gate source observation failed: {done.stderr.trim()}"))
  }
  let digest = done.stdout.trim()
  guard sha256_digest.matches(digest) else {
    return Err(invalid("gate source observation returned an invalid SHA-256 digest"))
  }
  Ok(digest)
}

# Fences the native lease before a container starts: the marker and the lease
# text name the launch until `resolve_quarantine` clears them.
proc prepare_quarantine(lease: leases.NativeLease, detail: Str) [fs, error] -> Result[Quarantine, Error] {
  let before = fs.stat(lease.native, follow_symlinks: false)?
  leases.mark_cleanup_unresolved(lease, detail)
  let marker = fs.stat(leases.marker_path(lease.native), follow_symlinks: false)?
  Ok(
    Quarantine(
      marker_dev: marker.dev,
      marker_ino: marker.ino,
      lease_dev: before.dev,
      lease_ino: before.ino,
      message: bytes.from_text(f"cleanup-unresolved: util-linux {detail}\n"),
    ),
  )
}

# Clears the fence once the container is proven gone: empties the lease file,
# then removes the marker. When the marker cannot be removed, the lease text
# is restored.
proc resolve_quarantine(lease: leases.NativeLease, quarantine: Quarantine) [fs, error] {
  let marker = leases.marker_path(lease.native)
  let current = fs.stat(marker, follow_symlinks: false)?
  guard current.kind == "file" and current.dev == quarantine.marker_dev and current.ino == quarantine.marker_ino else {
    return Err(invalid("cleanup marker identity changed before resolution"))
  }
  let native = fs.stat(lease.native, follow_symlinks: false)?
  guard native.kind == "file" and native.dev == quarantine.lease_dev and native.ino == quarantine.lease_ino else {
    return Err(invalid("native lease identity changed before resolution"))
  }
  lease.native.truncate(0)
  fs.sync_path(lease.native)
  match marker.remove(missing_ok: false) {
    Ok(_) => fs.sync_path(marker.parent())
    Err(failure) => {
      let _ = try {
        let _ = bytes.write_at(lease.native, 0, quarantine.message, regular: true)?
        lease.native.truncate(quarantine.message.len())
      }
      return Err(failure)
    }
  }
}

# Runs one cleanup command; a command that cannot start or times out counts
# as a failed one.
proc cleanup_command(arguments: List[Str], seconds = 5) [fs, process, time, error] -> Result[CommandResult, Error] {
  # The signal hook may have committed an exit before this defer runs.
  # Spawn and wait explicitly so the cleanup command has its own status.
  let scratch = fs.tempdir()?
  let root = scratch.host_path()?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv("docker", ["docker", @arguments], stdout:, stderr:)
  let result = try {
    let child = spawn command?
    var reaped = false
    defer {
      if ! reaped {
        let _ = try { process.kill_group(child.pid, "KILL") }
        let _ = process.wait_timeout([child], 1s)
      }
    }
    guard let done = process.wait_timeout([child], time.millis(seconds * 1000))? else {
      fail "docker cleanup command timed out"
    }
    reaped = true
    CommandResult(code: done.status.shell_code()?, stdout: stdout.read_text()?, stderr: stderr.read_text()?)
  }
  match result {
    Ok(done) => Ok(done)
    Err(failure) => Ok(CommandResult(code: -1, stdout: "", stderr: failure.message))
  }
}

# Whether `docker inspect` reports the container gone, and its labels when it
# is not.
proc inspect_absent(identifier: Str) [fs, process, time, error] -> Result[Bool?, Error] {
  let result = cleanup_command(["inspect", identifier])?
  if result.code != 0 {
    let message = result.stderr.lower()
    return Ok(if "no such object" in message or "no such container" in message { true } else { null })
  }

  Ok(false)
}

# Stops and removes every container of `owner`: the one the cidfile names and
# any that carry its labels. Resolved only when each is proven gone.
proc cleanup_owned(cidfile: Path, owner: Str) [fs, process, time, error] -> Result[Cleanup, Error] {
  var resolved = true
  var ids = []
  var notes = []
  if entry_kind(cidfile)? == "file" {
    match cidfile.read_text() {
      Ok(text) => {
        let found = text.trim()
        if found != "" {
          if container_id.matches(found) { ids += [found] } else { resolved = false }
        }
      }
      Err(failure) => {
        resolved = false
        notes += [failure.message]
      }
    }
  }

  let owner_filter = f"label={OWNER_LABEL}={owner}"
  let stage_filter = f"label={STAGE_LABEL}=adapter"
  let query = cleanup_command(
    ["ps", "--all", "--quiet", "--no-trunc", "--filter", owner_filter, "--filter", stage_filter],
  )?
  if query.code != 0 {
    return Ok(Cleanup(false, f"docker ps failed: {query.stderr.trim()}"))
  }

  for line in query.stdout.lines() {
    let found = line.trim()
    if found != "" and ! (found in ids) { ids += [found] }
  }

  ids = ids |> sort
  for identifier in ids {
    let labels_format = "--format={{json .Config.Labels}}"
    let inspected = cleanup_command(["inspect", labels_format, identifier])?
    if inspected.code != 0 {
      let message = inspected.stderr.lower()
      continue when "no such object" in message or "no such container" in message
      resolved = false
      notes += [f"inspect {identifier}: {inspected.stderr.trim()}"]
      continue
    }

    let labels = (json.decode(inspected.stdout) ?? null).require(Map[Str]) ?? {}
    if (labels.get(OWNER_LABEL) ?? "") != owner or (labels.get(STAGE_LABEL) ?? "") != "adapter" {
      resolved = false
      notes += [f"container {identifier} is not owned by {owner}"]
      continue
    }

    let _ = cleanup_command(["stop", "--time", "3", identifier], seconds: 8)?
    let _ = cleanup_command(["rm", "--force", identifier])?
    if inspect_absent(identifier)? != true {
      resolved = false
      notes += [f"container {identifier} remains"]
    }
  }

  Ok(Cleanup(resolved:, detail: notes.join("; ")))
}

## Runs `docker run ARGUMENTS` as an owned container: with a cidfile and
## owner labels under a fresh directory in `scratch`, within 240 seconds and
## bounded output. Afterwards, or when the run fails or is cancelled, every
## owned container is stopped and removed; only a proven cleanup clears the
## lease fence and removes the directory.
export proc checked_docker(
  arguments: List[Str],
  scratch: Path,
  lease: leases.NativeLease,
  quarantine: Quarantine,
) [fs, net, process, env, time, error] -> Result[DockerResult, Error] {
  let directory = fp"{scratch}/adapter-{random.bytes(8)?.sha256().hex()[0..16]}"
  directory.mkdir()
  directory.chmod(0o700)
  let cidfile = fp"{directory}/container.cid"
  let owner = directory.name()
  let argv = [
    "docker",
    "run",
    "--cidfile",
    cidfile.display(),
    "--label",
    f"{OWNER_LABEL}={owner}",
    "--label",
    f"{STAGE_LABEL}=adapter",
    @arguments,
  ]
  var settled = false
  defer {
    if ! settled {
      # Cancelled: the client's process group is gone; remove what it started.
      let cleanup = cleanup_owned(cidfile, owner) ?? Cleanup(false, "")
      if cleanup.resolved {
        let _ = resolve_quarantine(lease, quarantine)
        let _ = directory.remove()
      }
    }
  }
  let deadline = time.monotonic()? + DOCKER_TIMEOUT_NS
  let attempt = corpus.run_bounded(
    argv,
    deadline,
    DOCKER_OUTPUT_LIMIT,
    stderr_limit: DOCKER_OUTPUT_LIMIT,
    label: "docker",
    scratch_parent: directory,
  )
  let cleanup = cleanup_owned(cidfile, owner)?
  settled = true
  if ! cleanup.resolved {
    let reason = match attempt {
      Ok(_) => "",
      Err(failure) => f"{failure.message}; ",
    }
    return Err(invalid(f"{reason}cleanup unresolved; owned cidfile retained at {cidfile}: {cleanup.detail}"))
  }

  resolve_quarantine(lease, quarantine)
  let removed = directory.remove()
  let done = attempt?
  removed?
  Ok(DockerResult(status: done.status.shell_code()?, stdout: done.stdout, stderr: done.stderr))
}

## Runs the driver with the XSH product in an offline, read-only container to
## write both reports, after the resource admission and the image check, and
## returns the admission record.
export proc observe(
  config: Config,
  projection: Path,
  xsh_report: Path,
  tokei_report: Path,
  work: Path,
  rt: Runtime,
) [fs, net, process, env, time, error] -> Result[Admission, Error] {
  guard let lease = rt.lease else { return Err(invalid("container execution requires the original native lease")) }
  let who = user.current()?
  var arguments = [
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
    "--user",
    f"{who.uid}:{who.gid}",
  ]
  var mounted = []
  for entry in [config.source_root, config.xsh, config.tokei, projection, work, rt.driver] {
    continue when entry.display() in mounted
    mounted += [entry.display()]
    arguments += ["--mount", mount(entry, entry != work)?]
  }

  arguments += [
    "--env",
    "XSH_PREPARED_CACHE=off",
    "-w",
    config.source_root.display(),
    config.image_id,
    config.xsh.display(),
    rt.driver.display(),
    "--",
    config.xsh.display(),
    fp"{config.source_root}/showcase/tokei.xsh".display(),
    projection.display(),
    config.tokei.display(),
    xsh_report.display(),
    tokei_report.display(),
    work.display(),
  ]
  let admitted = admission(config)?
  verify_image_id(config.image_id)
  let quarantine = prepare_quarantine(lease, f"{CASE_NAME}: container launch in progress")?
  let result = checked_docker(arguments, config.scratch, lease, quarantine)?
  guard result.status == 0 and result.stderr.is_empty() else {
    return Err(
      invalid(f"Tokei scenario observation failed: status={result.status}, stderr={bytes_repr(result.stderr)}"),
    )
  }
  let decoded = try { json.decode(result.stdout as Str)?.require(Observation)? }
  let observed = decoded ?? { |_| return Err(invalid("Tokei scenario returned malformed observation JSON")) }
  let fields_seen = json.decode(result.stdout as Str)?.require(Record)?.keys().len()
  guard fields_seen == 3 and observed == Observation(
    tokei_version: TOKEI_VERSION,
    xsh_report: xsh_report.display(),
    tokei_report: tokei_report.display(),
  ) else {
    return Err(invalid("Tokei scenario observation binding mismatch"))
  }
  Ok(admitted)
}

## Writes `report` as indented JSON with sorted keys to the new file `output`,
## through a private temporary file beside it.
export proc publish(output: Path, report: Report) [fs, error] {
  let staged = fs.temp_sibling(fp"{output.parent()}/.tokei-scenario-")?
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

## The Rust code, comment and blank line counts of both reports.
export proc line_counts(xsh_report: Path, tokei_report: Path) [fs, error] -> Result[LineCounts, Error] {
  var counts: List[Counts] = []
  for {name, report} in [{name: "xsh", report: xsh_report}, {name: "tokei", report: tokei_report}] {
    let rust = (corpus.read_report(report)?.get("Rust") ?? null).require(Record) ?? { |_|
      return Err(invalid(f"{name} Rust line counts are unavailable or invalid"))
    }
    let values = [required_int(rust, key) ?? -1 for key in COUNT_FIELDS]
    guard values |> all . >= 0 else { return Err(invalid(f"{name} Rust line counts are unavailable or invalid")) }
    counts += [Counts(code: values[0], comments: values[1], blanks: values[2])]
  }

  let xsh = counts[0]
  let tokei = counts[1]
  Ok(
    LineCounts(
      xsh:,
      tokei:,
      xsh_minus_tokei: Counts(
        code: xsh.code - tokei.code,
        comments: xsh.comments - tokei.comments,
        blanks: xsh.blanks - tokei.blanks,
      ),
    ),
  )
}

## Qualifies the scenario under the held lease and publishes its report.
export proc qualify(config: Config, rt: Runtime) [fs, net, process, env, time, error] -> Result[Report, Error] {
  guard rt.lease != null else { return Err(invalid("container execution requires the original native lease")) }
  guard unlinked_directory(config.output.parent()) and entry_kind(config.output)? == null else {
    return Err(invalid("Tokei scenario report path must be fresh under owned scratch"))
  }
  let revision = source_revision(config)?
  let source = source_snapshot(config.source_root)?
  let source_digest = gate_source_digest(config.source_root, config.xsh)?
  guard source_digest == config.source_digest else { return Err(invalid("source differs from gate selection")) }
  let xsh_product = product(config.xsh, config.xsh_digest, config.xsh_mode, "XSH")?
  let tokei_product = product(config.tokei, config.tokei_digest, config.tokei_mode, "Tokei")?
  let directory = fs.tempdir_in(config.scratch)?
  let base = directory.host_path()?
  let work = fp"{base}/work"
  work.mkdir()
  let projection = fp"{base}/uutils-rust"
  let xsh_report = fp"{work}/xsh.json"
  let tokei_report = fp"{work}/tokei.json"
  let projected = corpus.project_commit(
    config.corpus_root,
    projection,
    rt.corpus_revision,
    min_files: rt.corpus_min_files,
  )?
  let admitted = observe(config, projection, xsh_report, tokei_report, work, rt)?
  let reconciliation = corpus.reconcile(
    config.corpus_root,
    projection,
    xsh_report,
    tokei_report,
    revision: rt.corpus_revision,
    min_files: rt.corpus_min_files,
  )?
  guard reconciliation.exact else {
    return Err(invalid("XSH and Tokei selected file sets differ from pinned Rust corpus"))
  }
  let counts = line_counts(xsh_report, tokei_report)?
  directory.close()
  guard source_revision(config)? == revision else {
    return Err(invalid("XSH source revision changed during Tokei scenario"))
  }
  guard source_snapshot(config.source_root)? == source else {
    return Err(invalid("XSH source changed during Tokei scenario"))
  }
  guard gate_source_digest(config.source_root, config.xsh)? == source_digest else {
    return Err(invalid("gate source selection changed during Tokei scenario"))
  }
  guard product(config.xsh, config.xsh_digest, config.xsh_mode, "XSH")? == xsh_product else {
    return Err(invalid("XSH product changed during Tokei scenario"))
  }
  guard product(config.tokei, config.tokei_digest, config.tokei_mode, "Tokei")? == tokei_product else {
    return Err(invalid("Tokei product changed during Tokei scenario"))
  }
  let report = Report(
    schema: 1,
    mode: "focused-correctness",
    case: CASE_NAME,
    correctness_complete: true,
    cleanup_complete: true,
    full_cohort_run: false,
    performance_complete: false,
    timing_complete: false,
    performance_status: "not-measured",
    source_commit: revision.commit,
    source_tree: revision.tree,
    source_digest:,
    image_id: config.image_id,
    product_bindings: ProductBindings(
      xsh: "gate-prepared-and-bound-to-selected-source-snapshot",
      tokei: "version-checked-binary-digest-and-mode-snapshot",
    ),
    products: Products(xsh: xsh_product.record, tokei: tokei_product.record),
    resource_admission: admitted,
    tokei_reference: TokeiReference(
      version: TOKEI_VERSION,
      expected_source_commit: TOKEI_COMMIT,
      source_provenance: "unqualified",
      binary_sha256: tokei_product.record.sha256,
    ),
    p0_qualification: "unqualified",
    corpus: projected,
    reconciliation:,
    rust_line_counts: counts,
  )
  publish(config.output, report)
  Ok(report)
}

## The stderr lines of a scenario that stopped incomplete.
export pure incomplete_text(reason: Str) -> Str {
  f"{CASE_NAME}: incomplete\nReason: {reason}\nPerformance: not measured\nFull cohort: not run\n"
}

## The stderr lines of a scenario that a signal stopped.
export pure cancelled_text(signal: Int) -> Str {
  let name = if signal == 2 { "SIGINT" } else if signal == 15 { "SIGTERM" } else { f"signal {signal}" }
  f"{CASE_NAME}: cancelled\nReason: {name}\n"
}

## The config path of the command line, or the usage report and status of a
## refused or help request.
export pure parse_arguments(argv: List[Str]) -> Result[Str, Refusal] {
  var config = null
  var index = 0
  let extra: List[Str] = collect {
    while index < argv.len() {
      let word = argv[index]
      index += 1
      if word in ["-h", "--help"] {
        return Err(
          Refusal(
            0,
            f"{usage_text}\n\noptions:\n  -h, --help       show this help message and exit\n  --config CONFIG\n",
          ),
        )
      }

      let split = word.find("=")
      let name = if word.starts_with("--") and split != null { word[0..split] } else { word }
      if word.starts_with("--") and name.byte_len() > 2 and "--config".starts_with(name) {
        if split != null {
          config = word[split + 1..]
        } else {
          guard index < argv.len() and ! argv[index].starts_with("-") else {
            return Err(
              Refusal(2, f"{usage_text}\ntokei_scenario.xsh: error: argument --config: expected one argument\n"),
            )
          }
          config = argv[index]
          index += 1
        }

        continue
      }

      yield word
    }
  }

  guard let found = config else {
    return Err(Refusal(2, f"{usage_text}\ntokei_scenario.xsh: error: the following arguments are required: --config\n"))
  }
  guard extra.is_empty() else {
    return Err(Refusal(2, f"{usage_text}\ntokei_scenario.xsh: error: unrecognized arguments: {extra.join(" ")}\n"))
  }
  Ok(found)
}

## Runs the scenario for the command line `argv` and returns its exit status:
## 0 when it qualified, 2 when it is incomplete or the command line is refused.
## `rt` gives the adapter checkout; its lease is taken here.
export proc run_main(argv: List[Str], rt: Runtime) [fs, net, process, env, time, error, io] -> Result[Int, Error] {
  let config_path = parse_arguments(argv) ?? { |refused|
    if refused.status == 0 { io.write_stdout(refused.text) } else { io.write_stderr(refused.text) }
    return Ok(refused.status)
  }
  let outcome = try {
    let config = parse_config(read_config(fp"{config_path}")?, rt.adapter_root)?
    let lease = leases.native_lease(config.source_root)?
    qualify(
      config,
      Runtime(
        adapter_root: rt.adapter_root,
        driver: rt.driver,
        corpus_revision: rt.corpus_revision,
        corpus_min_files: rt.corpus_min_files,
        lease:,
      ),
    )?
  }
  match outcome {
    Ok(report) => {
      guard report.correctness_complete and report.reconciliation.exact else {
        io.write_stderr(incomplete_text("Tokei scenario did not qualify the exact file set"))
        return Ok(2)
      }
      print f"{CASE_NAME}: selected file sets passed"
      print "Product binding: XSH source-bound; Tokei binary snapshot verified"
      print "Tokei source provenance: unqualified; P0: not qualified"
      print "Performance: not measured"
      print "Full cohort: not run"
      Ok(0)
    }
    Err(failure) => {
      io.write_stderr(incomplete_text(failure.message))
      Ok(2)
    }
  }
}
