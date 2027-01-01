##! Independently qualify seven exact installed XTS legacy-plan rows and ten per-step audit subjects.
use locks
use transport_host

const T = "5cf0778f6bb60b5e48bb7b48a11bc748e6b7178e"
const STUFF = "2de6d5a96fddd3605aeab7b28277e227e6de7368"
const VOXL = "0bc92e483bd36d24ff8afbfeaba975ffb7c12bf3"
type Identity = {runtime_revision: Str, target: Str, profile: Str, toolchain_envelope: Str, translator_sha256: Str}
const XTS_RUNTIME = "72cf45b24b4dbb02ef9ff7f34cef86637dbacdd2"
const XSH_SHA = "a0a332d49c2f89129bb878865d9ae92c9e448893d992ff4a3bb37f01cc5a5ca1"
const XSHT_SHA = "3c94380c0c9ec8f32a25b1bce88938febc6a9f2220d483634c6dec9ed5daacee"
type Asset = {url: Str, size: Int, sha256: Str}
type ToolLock = {revision: Str, targets: Map[Asset], xsht: Map[Asset]}

const XTS_PINS: Map[Str] = {
  "tools.toml": "18467a307f5cf4312422b131d93adb45c1d6472e0a0d675dc0aebfd57e8f7d33",
  "dev/perf/consumers.baseline.jsonl": "c1c3cda7c54501a124061f3b26d10799f771516a1098f9e48e5858a39d80ac51",
  "dev/perf/consumers.xsh": "f500688fc8d7bea10a9ed4df2ffc89fadd354cf11b8537e081dacbdf8fbadaa7",
  "dev/perf/native_acceptance.xsh": "d1f6f335e74a63e12177f6c2e66902f231dbc0113abbd0e52fa5e646ab6c7ac2",
  "dev/perf/native_acceptance_receipts.xsh": "dd3058e901193a86577117db602aa75d3bd898ff82c60ebea31c220b40c23440",
  "src/xts.xsh": "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70",
}
const ROWS = ["xts-emit-project", "xts-emit-tinyspy", "xts-transpile-tinyspy", "xts-bundle-tinyspy", "stuff-worker-transpile", "stuff-dashboard-transpile", "voxl-bundles"]
type FileDigest = {bytes: Int, sha256: Str}
type SourceRow = {id: Str, inputs: Map[Str]}
type Checkout = {revision: Str, tree: Str, status: FileDigest}
type SourceEvidence = {
  xts: Checkout, stuff: Checkout, voxl: Checkout, files: Map[FileDigest], tools: Map[FileDigest],
  inputs: Map[Map[FileDigest]],
}
type FileRecord = {name: Str, bytes: Int, sha256: Str}
type Inventory = {files: List[FileRecord], dirs: List[Str], bytes: Int}
type Precompiled = {available: Bool}
type CanonicalRow = {id: Str, mode: Str, skipped: Bool, gate: Str, differences: List[Str],
  precompiled: Precompiled?, rounds: Int, exit_status: Int}
type CanonicalMode = {mode: Str, workloads: List[CanonicalRow]}
type Canonical = {modes: List[Str], warmup: Int, results: List[CanonicalMode]}
type StepSummary = {identity: Identity, xts_revision: Str, buildlib_revision: Str, archive_sha256: Str,
  manifest_sha256: Str, program_sha256: Str, artifact_sha256: Str, rows: List[Str],
  modes: List[Str], step_subjects: Int, actual_step_processes: Int, no_performance_claim: Bool}

proc file_digest(path: Path) -> Result[Str, Error] {
  hash.sha256(path)?.hex()
}

proc exact_checkout(root: Path, revision: Str) {
  guard root.resolve()? == root and fs.stat(root, follow_symlinks: false)?.kind == "dir" else { fail "noncanonical XTS checkout" }
  let head = transport_host.checked(["git", "-C", root.display(), "rev-parse", "HEAD"])?
  let status = transport_host.checked(["git", "-C", root.display(), "status", "--porcelain", "--untracked-files=all"])?
  guard head.stdout == bytes.from_text(revision + "\n") and status.stdout.is_empty() and head.stderr.is_empty() and status.stderr.is_empty() else {
    fail "wrong or dirty XTS checkout"
  }
}

proc acquire_tool(name: Str, item: Asset, expected: Str, size: Int, directory: Path) {
  guard name in ["xsh", "xsht"] and item.sha256 == expected and item.size == size and
    item.url == f"https://github.com/laputa-systems/xsh/releases/download/release-{XTS_RUNTIME}/{name}-release-{XTS_RUNTIME}-x86_64-linux-musl" else {
    fail "XTS tool differs from exact qualified T lock"
  }
  let target = fp"{directory}/{name}"
  guard !target.exists(follow_symlinks: false) else { fail "XTS tool destination already exists" }
  let input = locks.Input(name:, version: XTS_RUNTIME, sha256: expected, urls: [item.url], size:,
    role: "tool", target: "x86_64-unknown-linux-musl", license: null, purpose: null, extra: {})
  let _ = locks.fetch_input(input, target)?
  locks.verify_file(target, input)
  target.chmod(0o755)
  locks.verify_file(target, input)
  guard target.resolve()? == target and target.executable() and file_digest(target)? == expected else { fail "XTS tool procurement mismatch" }
}

proc acquire_xts(xts: Path, receipts: Path) {
  let lock = toml.read(fp"{xts}/tools.toml")?.require(ToolLock)?
  guard lock.revision == XTS_RUNTIME else { fail "XTS pinned runtime changed" }
  let tools = fp"{xts}/.work/tools"
  guard !tools.exists(follow_symlinks: false) else { fail "XTS tool cache already exists" }
  tools.mkdir()
  acquire_tool("xsh", lock.targets["x86_64-linux-musl"], XSH_SHA, 31745000, tools)
  acquire_tool("xsht", lock.xsht["x86_64-linux-musl"], XSHT_SHA, 47880808, tools)
  let ver = transport_host.checked([f"{tools}/xsh", "--version"])?
  guard f"({XTS_RUNTIME})" in ver.stdout as Str else { fail "XTS bootstrap runtime version mismatch" }
  fp"{receipts}/xts-xsh-version.txt".write(ver.stdout)

}

proc allowed_cpu() -> Result[Str, Error] {
  let rows = [line for line in p"/proc/self/status".read_lines()? if line.starts_with("Cpus_allowed_list:")]
  guard rows.len() == 1 else { fail "missing CPU affinity receipt" }
  let value = rows[0]["Cpus_allowed_list:".byte_len()..].trim()
  guard rx"^[0-9]+(?:-[0-9]+)?(?:,[0-9]+(?:-[0-9]+)?)*$".matches(value) else { fail "malformed CPU affinity" }
  value.split(",")[0].split("-")[0]
}

proc mount(source: Path, destination: Str, readonly = true) -> Result[Str, Error] {
  guard source.resolve()? == source and "," not in source.display() and "," not in destination and destination.starts_with("/") else {
    fail "invalid container mount"
  }
  f"type=bind,src={source},dst={destination}" + (if readonly { ",readonly" } else { "" })
}

proc chown(user_group: Str, paths: List[Path]) {
  guard rx"^[0-9]+:[0-9]+$".matches(user_group) else { fail "invalid qualification owner" }
  let _ = transport_host.checked(["sudo", "-n", "chown", "-R", user_group, @[path.display() for path in paths]])?
}

proc owner() -> Result[Str, Error] {
  let uid = transport_host.checked(["id", "-u"])?.stdout.utf8()?.trim()
  let gid = transport_host.checked(["id", "-g"])?.stdout.utf8()?.trim()
  guard rx"^[0-9]+$".matches(uid) and rx"^[0-9]+$".matches(gid) else { fail "invalid hosted runner identity" }
  f"{uid}:{gid}"
}

proc write_json(path: Path, value: Any) {
  path.write(json.encode(value)? + "\n")
}

# Source and actual installed bytes are independently rehashed by this host,
# separate from the XTS canonical and step processes in the container.
proc observed_file(path: Path) -> Result[FileDigest, Error] {
  guard path.resolve()? == path and fs.stat(path, follow_symlinks: false)?.kind == "file" else { fail f"noncanonical source or output file: {path}" }
  FileDigest(bytes: fs.stat(path)?.size, sha256: file_digest(path)?)
}

proc checkout_receipt(root: Path, revision: Str) -> Result[Checkout, Error] {
  exact_checkout(root, revision)
  let tree = transport_host.checked(["git", "-C", root.display(), "rev-parse", "HEAD^{tree}"])?
  let status = transport_host.checked(["git", "-C", root.display(), "status", "--porcelain", "--untracked-files=all"])?
  let spelling = tree.stdout.utf8()?.trim()
  guard rx"^[a-f0-9]{40}$".matches(spelling) and tree.stderr.is_empty() and
    status.stdout.is_empty() and status.stderr.is_empty() else { fail "wrong source tree or status" }
  Checkout(revision:, tree: spelling, status: FileDigest(bytes: status.stdout.len(), sha256: status.stdout.sha256().hex()))
}

proc input_path(name: Str, xts: Path, stuff: Path, voxl: Path) -> Result[Path, Error] {
  let root = if name.starts_with("../stuff/") { stuff } else if name.starts_with("../voxl/") { voxl } else { xts }
  let relative = if name.starts_with("../stuff/") { name["../stuff/".byte_len()..] } else if name.starts_with("../voxl/") { name["../voxl/".byte_len()..] } else { name }
  guard relative != "" and !relative.starts_with("/") and !(".." in relative.split("/")) and
    (root != xts or relative.starts_with("tests/")) else { fail "foreign baseline input path" }
  fp"{root}/{relative}"
}

proc source_receipt(xts: Path, stuff: Path, voxl: Path) -> Result[SourceEvidence, Error] {
  let xts_id = checkout_receipt(xts, T)?
  let stuff_id = checkout_receipt(stuff, STUFF)?
  let voxl_id = checkout_receipt(voxl, VOXL)?
  var files: Map[FileDigest] = {}
  for name in XTS_PINS.keys() {
    let row = observed_file(fp"{xts}/{name}")?
    guard row.sha256 == XTS_PINS[name] else { fail f"XTS source pin changed: {name}" }
    files[name] = row
  }
  let xsh = observed_file(fp"{xts}/.work/tools/xsh")?
  let xsht = observed_file(fp"{xts}/.work/tools/xsht")?
  guard xsh == FileDigest(bytes: 31745000, sha256: XSH_SHA) and xsht == FileDigest(bytes: 47880808, sha256: XSHT_SHA) else {
    fail "pinned XTS tool changed"
  }
  let baseline = fp"{xts}/dev/perf/consumers.baseline.jsonl"
  let rows: List[SourceRow] = [json.decode(line)?.require(SourceRow)? for line in baseline.read_lines()? if line.trim() != ""]
  guard rows.len() == 17 else { fail "wrong baseline inventory" }
  var inputs: Map[Map[FileDigest]] = {}
  for row in rows {
    if row.id in ROWS {
      guard row.id not in inputs else { fail "duplicate exact baseline row" }
      var observed: Map[FileDigest] = {}
      for name in row.inputs.keys() {
        let file = input_path(name, xts, stuff, voxl)?
        let data = observed_file(file)?
        guard data.sha256 == row.inputs[name] else { fail f"exact baseline input differs: {row.id}/{name}" }
        observed[name] = data
      }
      inputs[row.id] = observed
    }
  }
  guard (inputs.keys() |> sort) == (ROWS |> sort) else { fail "missing exact baseline source row" }
  SourceEvidence(xts: xts_id, stuff: stuff_id, voxl: voxl_id, files:, tools: {xsh, xsht}, inputs:)
}

# The archive retained for independent host/offline review contains only the
# bounded receipt/artifact subtree, never the kit, installed runtime or executable.
proc walk_inventory(root: Path, directory: Path, depth: Int) -> Result[Inventory, Error] {
  guard depth <= 12 and directory.resolve()? == directory and fs.stat(directory, follow_symlinks: false)?.kind == "dir" else {
    fail "invalid bounded receipt directory"
  }
  var files: List[FileRecord] = []
  var dirs: List[Str] = []
  var total = 0
  for child in fs.children(directory)? {
    let file = child.path
    guard file.resolve()? == file else { fail "noncanonical receipt member" }
    let kind = fs.stat(file, follow_symlinks: false)?.kind
    let name = f"{file.strip_prefix(root)?}"
    guard name != "" and !name.starts_with("/") and !(".." in name.split("/")) else { fail "invalid receipt member name" }
    if kind == "dir" {
      let next = walk_inventory(root, file, depth + 1)?
      dirs += [name, @next.dirs]
      files += next.files
      total += next.bytes
    } else if kind == "file" {
      let row = observed_file(file)?
      guard row.bytes <= 16MiB else { fail "oversized bounded receipt member" }
      files += [FileRecord(name:, bytes: row.bytes, sha256: row.sha256)]
      total += row.bytes
    } else { fail "nonregular receipt member" }
    guard files.len() + dirs.len() <= 2000 and total <= 16MiB else { fail "bounded receipt inventory exceeded" }
  }
  Inventory(files: files |> sort-by .name, dirs: dirs |> sort, bytes: total)
}

proc preserve_steps(source: Path, destination: Path) -> Result[Inventory, Error] {
  let inventory = walk_inventory(source, source, 0)?
  guard !destination.exists(follow_symlinks: false) else { fail "step receipt destination already exists" }
  destination.mkdir()
  for dir in inventory.dirs { fp"{destination}/{dir}".mkdir() }
  for item in inventory.files {
    let input = fp"{source}/{item.name}"
    let output = fp"{destination}/{item.name}"
    fs.install(input, output, 0o400, overwrite: false)
    guard observed_file(output)? == FileDigest(bytes: item.bytes, sha256: item.sha256) else { fail "copied step receipt differs" }
  }
  guard walk_inventory(destination, destination, 0)? == inventory and walk_inventory(source, source, 0)? == inventory else {
    fail "step receipt inventory changed"
  }
  inventory
}

proc canonical_gate(report: Path) {
  let data = json.read(report)?.require(Canonical)?
  guard data.modes == ["precompiled"] and data.warmup == 1 and data.results.len() == 1 else { fail "wrong canonical report modes" }
  let mode = data.results[0]
  guard mode.mode == "precompiled" and [row.id for row in mode.workloads] == ROWS else { fail "missing canonical seven-row inventory" }
  for row in mode.workloads {
    guard row.mode == "precompiled" and !row.skipped and row.gate == "ok" and row.differences.is_empty()
      and row.precompiled != null and row.precompiled.available and row.rounds == 3 and row.exit_status == 0 else {
      fail "canonical row did not qualify"
    }
  }
}

proc main() {
  let ctx = transport_host.verify()?
  guard e"XTS_REVISION"? == T else { fail "unexpected XTS revision pin" }
  let xts = fp"{e"XTS_SOURCE"?}".resolve()?
  let stuff = fp"{e"XTS_STUFF_SOURCE"?}".resolve()?
  let voxl = fp"{e"XTS_VOXL_SOURCE"?}".resolve()?
  guard e"XTS_STUFF_REVISION"? == STUFF and e"XTS_VOXL_REVISION"? == VOXL else { fail "unexpected XTS sibling revision pin" }
  exact_checkout(xts, T)
  exact_checkout(stuff, STUFF)
  exact_checkout(voxl, VOXL)
  acquire_xts(xts, ctx.receipts)
  let before = source_receipt(xts, stuff, voxl)?
  write_json(fp"{ctx.receipts}/xts-source-before.json", before)
  let entry_sha = file_digest(fp"{xts}/src/xts.xsh")?
  let expected = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(Identity)?
  guard expected.runtime_revision == ctx.revision and expected.target == ctx.target and expected.profile == "verification" and
    expected.toolchain_envelope == ctx.envelope and expected.translator_sha256 == ctx.translator else { fail "shared transport identity changed" }

  let consumer = fp"{ctx.host}/xts-consumer"
  let native_work = fp"{ctx.host}/xts-native-work"
  let xts_tmp = fp"{ctx.host}/xts-tmp"
  for directory in [consumer, native_work, xts_tmp] {
    guard !directory.exists(follow_symlinks: false) else { fail "qualification directory already exists" }
    directory.mkdir()
    directory.chmod(0o700)
  }
  let archive_cache = fp"{consumer}/archive"
  let installed_cache = fp"{consumer}/installed"
  for directory in [archive_cache, installed_cache] { directory.mkdir()
    directory.chmod(0o700) }
  let seed_start = time.monotonic()?
  let seeded = fp"{archive_cache}/{ctx.archive_sha256}"
  fs.install(ctx.archive, seeded, 0o400, overwrite: false)
  guard file_digest(seeded)? == ctx.archive_sha256 and fs.stat(seeded)?.size == ctx.archive_size else { fail "cache seed identity mismatch" }
  let seed_ns = time.monotonic()? - seed_start
  guard (fs.children(installed_cache)? |> collect).is_empty() else { fail "installed cache is not fresh" }
  let pin = fp"{consumer}/pin.json"
  fs.install(fp"{ctx.inputs}/kit-pin.json", pin, 0o400, overwrite: false)
  let pin_sha = file_digest(pin)?
  let plan = fp"{consumer}/plan.json"
  write_json(plan, {expected, manifest_sha256: ctx.manifest_sha256, archive_sha256: ctx.archive_sha256,
    pin_file: "/consumer/pin.json", pin_sha256: pin_sha, archive_cache: "/consumer/archive", installed_cache: "/consumer/installed",
    offline: true, buildlib_checkout: "/consumer-buildlib", buildlib_revision: ctx.installer_revision,
    xsh_checkout: "/consumer-xsh", xts_revision: T})
  plan.chmod(0o400)
  fs.install(pin, fp"{ctx.receipts}/pin.json", 0o400, overwrite: false)
  fs.install(plan, fp"{ctx.receipts}/plan.json", 0o400, overwrite: false)
  write_json(fp"{ctx.receipts}/xts-cache-seed.json", {route: "archived-R8303-artifact-offline-cache", archive_download_timing: "separate-artifact-transfer.txt", seed_ns})

  let image = fp"{ctx.inputs}/image".read_text()?.trim()
  let cargo = fp"{ctx.inputs}/cargo-path".read_text()?.trim()
  let cpu = allowed_cpu()?
  guard rx"^[^ \t\r\n]+@sha256:[a-f0-9]{64}$".matches(image) and rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo) else {
    fail "independently prepared container image or Cargo mask is invalid"
  }
  write_json(fp"{ctx.receipts}/xts-consumer-identity.json", {cpu, image, runtime_revision: ctx.revision, xts_revision: T,
    buildlib_revision: ctx.installer_revision, stuff_revision: STUFF, voxl_revision: VOXL, archive_sha256: ctx.archive_sha256, archive_size: ctx.archive_size,
    manifest_sha256: ctx.manifest_sha256, envelope_sha256: ctx.envelope, translator_sha256: ctx.translator,
    descriptor_sha256: ctx.descriptor_sha256, run_id: ctx.run_id, run_attempt: ctx.run_attempt, caller_revision: ctx.caller_revision})

  fp"{ctx.source}/.work/native".mkdir()
  fp"{xts}/.work/tmp".mkdir()
  let _ = transport_host.checked(["git", "-C", ctx.source.display(), "check-ignore", "-q", ".work/native"])?
  let _ = transport_host.checked(["git", "-C", xts.display(), "check-ignore", "-q", ".work/tmp"])?
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  exact_checkout(stuff, STUFF)
  exact_checkout(voxl, VOXL)
  let original = owner()?
  let owned = [consumer, native_work, xts_tmp, ctx.source, ctx.installer_buildlib, xts]
  defer { chown(original, owned) }
  # Only this job's freshly allocated directories and exact checkouts.
  chown("0:0", owned)
  let argv = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--user", "0:0", "--cap-drop", "ALL",
    "--security-opt", "no-new-privileges", "--network", "none", "--read-only", "--cpuset-cpus", cpu,
    "--tmpfs", "/tmp:rw,nosuid,nodev,exec,size=8g", "--tmpfs", "/run:rw,nosuid,nodev,size=64m",
    "--mount", mount(fp"{ctx.inputs}/forge", "/opt/forge")?, "--mount", mount(fp"{ctx.inputs}/crabc", "/opt/crabc")?,
    "--mount", mount(fp"{ctx.inputs}/empty-cargo", "/root/.cargo")?, "--mount", mount(fp"{ctx.inputs}/no-cargo", cargo)?,
    "--mount", mount(ctx.source, "/consumer-xsh")?, "--mount", mount(native_work, "/consumer-xsh/.work/native", false)?,
    "--mount", mount(ctx.installer_buildlib, "/consumer-buildlib")?, "--mount", mount(xts, "/consumer-xts")?,
    "--mount", mount(xts_tmp, "/consumer-xts/.work/tmp", false)?, "--mount", mount(consumer, "/consumer", false)?,
    "--mount", mount(stuff, "/stuff")?, "--mount", mount(voxl, "/voxl")?,
    "--mount", mount(fp"{ctx.driver}/xts-inner.xsh", "/xts-inner.xsh")?,
    "--mount", mount(fp"{ctx.driver}/xts-step-audit.xsh", "/xts-step-audit.xsh")?,
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "XSH_MODULE_PATH=.", "-e", "TMPDIR=/consumer-xts/.work/tmp",
    "-w", "/consumer-xts", image, "/consumer-xts/.work/tools/xsh", "/xts-inner.xsh"]
  let result = transport_host.launch(argv, timeout: 7200s)?
  chown(original, owned)
  fp"{ctx.receipts}/xts-native.stdout".write(result.stdout)
  fp"{ctx.receipts}/xts-native.stderr".write(result.stderr)
  let report = fp"{consumer}/result.json"
  if report.exists(follow_symlinks: false) and fs.stat(report, follow_symlinks: false)?.kind == "file" and report.resolve()? == report {
    fs.install(report, fp"{ctx.receipts}/xts-result.json", 0o400, overwrite: false)
  }
  write_json(fp"{ctx.receipts}/xts-native-process.json", {status: result.status,
    stdout: FileDigest(bytes: result.stdout.len(), sha256: result.stdout.sha256().hex()),
    stderr: FileDigest(bytes: result.stderr.len(), sha256: result.stderr.sha256().hex())})
  let evidence = fp"{consumer}/step-evidence"
  let copied = fp"{ctx.receipts}/xts-step-evidence"
  if evidence.exists(follow_symlinks: false) {
    let inventory = preserve_steps(evidence, copied)?
    write_json(fp"{ctx.receipts}/xts-step-inventory.json", inventory)
  }
  let after = source_receipt(xts, stuff, voxl)?
  write_json(fp"{ctx.receipts}/xts-source-after.json", after)
  guard before == after else { fail "exact source, inputs or tools changed during XTS qualification" }
  guard result.status == 0 else { fail f"actual XTS native consumer exited {result.status}; partial receipts preserved" }
  canonical_gate(report)
  guard copied.exists(follow_symlinks: false) else { fail "missing actual step receipts" }
  let manifest = fp"{installed_cache}/{ctx.archive_sha256}/manifest.json"
  let manifest_data = observed_file(manifest)?
  let archive_data = observed_file(seeded)?
  let plan_data = observed_file(plan)?
  let pin_data = observed_file(pin)?
  let report_data = observed_file(report)?
  let binary = fp"{consumer}/step-work/xts-native"
  let binary_data = observed_file(binary)?
  guard manifest_data.sha256 == ctx.manifest_sha256 and archive_data == FileDigest(bytes: ctx.archive_size, sha256: ctx.archive_sha256)
    and pin_data.sha256 == pin_sha and pin_data == observed_file(fp"{ctx.receipts}/pin.json")?
    and plan_data == observed_file(fp"{ctx.receipts}/plan.json")?
    and report_data == observed_file(fp"{ctx.receipts}/xts-result.json")? and binary.executable() else {
    fail "physical installed archive, plan, pin, report or executable identity mismatch"
  }
  let summary = json.read(fp"{copied}/summary.json")?.require(StepSummary)?
  guard summary.identity == expected and summary.xts_revision == T and summary.buildlib_revision == ctx.installer_revision
    and summary.archive_sha256 == ctx.archive_sha256 and summary.manifest_sha256 == ctx.manifest_sha256
    and summary.program_sha256 == entry_sha and summary.artifact_sha256 == binary_data.sha256 and summary.rows == ROWS
    and summary.modes == ["interpreted", "plain-native", "trusted", "full", "oracle"]
    and summary.step_subjects == 10 and summary.actual_step_processes == 50 and summary.no_performance_claim else {
    fail "step audit scope or actual binary identity mismatch"
  }
  fs.install(manifest, fp"{ctx.receipts}/xts-installed-manifest.json", 0o400, overwrite: false)
  let binary_mode = fs.stat(binary, follow_symlinks: false)?.mode.bit_and(0o7777)
  guard binary_data.bytes > 0 and binary_mode in [0o700, 0o755] else { fail "unexpected actual executable file mode" }
  let exported = binary_data.bytes <= 256MiB
  if exported {
    let export_root = fp"{ctx.host}/xts-binary-evidence"
    guard !export_root.exists(follow_symlinks: false) else { fail "audit binary export already exists" }
    export_root.mkdir()
    let exported_file = fp"{export_root}/xts-native"
    # Preserve exact bytes, but intentionally remove execution permission on the evidence copy.
    fs.install(binary, exported_file, 0o400, overwrite: false)
    guard observed_file(exported_file)? == binary_data and !exported_file.executable()
      and fs.stat(exported_file, follow_symlinks: false)?.mode.bit_and(0o7777) == 0o400 else {
      fail "audit binary evidence copy differs"
    }
  }
  write_json(fp"{ctx.receipts}/xts-host-physical-identities.json", {identity: expected,
    archive: archive_data, installed_manifest: manifest_data, pin: pin_data, plan: plan_data, canonical_report: report_data,
    audit_binary: binary_data, audit_binary_executable: true, audit_binary_mode: binary_mode,
    audit_binary_exported: exported, audit_binary_export_mode: if exported { 0o400 } else { 0 },
    source_before: observed_file(fp"{ctx.receipts}/xts-source-before.json")?,
    source_after: observed_file(fp"{ctx.receipts}/xts-source-after.json")?,
    step_inventory: observed_file(fp"{ctx.receipts}/xts-step-inventory.json")?,
    step_summary: observed_file(fp"{copied}/summary.json")?,
    independent_offline_verifier_pending: true, no_performance_claim: true})
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  exact_checkout(stuff, STUFF)
  exact_checkout(voxl, VOXL)
  fp"{ctx.receipts}/xts-qualification-collected.txt".write("Collected actual seven-row and ten-step XTS evidence; independent offline verifier pending. No final admission, deployment, release, performance-ratio or ratchets claim.\n")
}
