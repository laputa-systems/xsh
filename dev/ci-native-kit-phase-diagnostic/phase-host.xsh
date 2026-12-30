##! Run separate phase diagnostics using the frozen D3 transport and exact XTS emit-project workload.
use forge_geometry_receipt as geometry
use forge_phase_receipt as forge
use locks
use transport_archived as transport_host
use xts_receipt

const T = "fa2478fc55aa738b2ec7901eb3ff415002ec4037"
const XTS_RUNTIME = "72cf45b24b4dbb02ef9ff7f34cef86637dbacdd2"
const XSH_SHA = "a0a332d49c2f89129bb878865d9ae92c9e448893d992ff4a3bb37f01cc5a5ca1"
const XSHT_SHA = "3c94380c0c9ec8f32a25b1bce88938febc6a9f2220d483634c6dec9ed5daacee"
const C3 = "a33a531857184e5e3ac04e9ef1650baba72bf920"
const D3_BINARY = "92c38e9c91e01f293e177aa4d09077ac8dff96e57cf5791cfc7317ff3857dccf"
const ARCHIVE_ZIP = "02f6d1c760c470f673dd14bfedd10abc7397a8f8a30091ed0a4061f598dad957"
const RECEIPT_ZIP = "3135c25d877b571e0a0438c5c45e0e832c703015468b96a5b51ed6ba086ff2c8"
const overlay_pins: Map[Str] = {
  "native.xsh": "ac1675765e44e6e5c56c80e074e4c06f5f77162f66dcda6ce43972ec71bfa1cd",
  "native_kit.xsh": "76d8b0249a6c6bb2b3a8e1a81c752adde0e06ec949be9d1d306df7bcbd6cdf8f",
  "native_kit_timing.xsh": "06f3a3aceadb97ae241826911e8f70e4a2c338d0c0700523115554632c467888",
}
proc zip_file(root: Path, digest: Str, size: Int) -> Result[Path,Error] {
  guard root.resolve()? == root and fs.stat(root, follow_symlinks: false)?.kind == "dir" else { fail "invalid downloaded ZIP directory" }
  let entries = fs.children(root)? |> collect
  guard entries.len() == 1 else { fail "unexpected downloaded ZIP inventory" }
  let zip = fp"{root}/{entries[0].name}"
  guard fs.stat(zip, follow_symlinks: false)?.kind == "file" and zip.resolve()? == zip and
    fs.stat(zip)?.size == size and file_digest(zip)? == digest else { fail "archived artifact outer digest or size mismatch" }
  zip
}
proc extract(host: Path) {
  let zip = zip_file(fp"{host}/raw-kit", ARCHIVE_ZIP, 111214120)?
  let receipt_zip = zip_file(fp"{host}/raw-xts", RECEIPT_ZIP, 55036)?
  let handoff = fp"{host}/handoff"
  guard fs.stat(handoff, follow_symlinks: false)?.kind == "dir" and handoff.resolve()? == handoff and
    (fs.children(handoff)? |> collect).is_empty() else { fail "prepared handoff must be a canonical empty directory" }
  let original = fp"{host}/original-xts-result.json"
  guard !original.exists(follow_symlinks: false) else { fail "archived XTS receipt destination already exists" }
  let names = transport_host.checked(["unzip", "-Z1", zip.display()])?.stdout.utf8()?.lines() |> sort
  guard names == ["descriptor.json", "envelope.sha256", "envelope.txt", "manifest.json", "pack.txt", "runtime-kit.tar.xz"] else { fail "unexpected archived kit ZIP inventory" }
  let _ = transport_host.checked(["unzip", "-qn", zip.display(), "-d", handoff.display()])?
  let raw = transport_host.checked(["unzip", "-p", receipt_zip.display(), "xts-result.json"])?
  guard raw.stderr.is_empty() else { fail "cannot read original XTS receipt" }
  original.write(raw.stdout, mode: 0o400)
}
proc overlay(source: Path, driver: Path) {
  exact_checkout(source, C3)
  for name in ["native.xsh", "native_kit.xsh", "native_kit_timing.xsh"] {
    let original = fp"{driver}/overlay/{name}"
    guard original.resolve()? == original and fs.stat(original, follow_symlinks: false)?.kind == "file" and
      file_digest(original)? == overlay_pins[name] else { fail "wrong diagnostic overlay source" }
    fp"{source}/dev/{name}".write(original.read_bytes()?, mode: 0o644)
  }
  verify_overlay(source)
}
proc verify_overlay(source: Path) {
  let head = transport_host.checked(["git", "-C", source.display(), "rev-parse", "HEAD"])?
  let status = transport_host.checked(["git", "-C", source.display(), "status", "--porcelain", "--untracked-files=all"])?
  guard head.stdout == bytes.from_text(C3 + "\n") and
    (status.stdout.utf8()?.lines() |> sort) == [" M dev/native.xsh", " M dev/native_kit.xsh", "?? dev/native_kit_timing.xsh"] else {
    fail "unexpected diagnostic checkout modifications"
  }
  for name in ["native.xsh", "native_kit.xsh", "native_kit_timing.xsh"] {
    guard file_digest(fp"{source}/dev/{name}")? == overlay_pins[name] else { fail "diagnostic source changed" }
  }
}

type RustcPhase = {rustc_link_ns: Int}
type ObservedTiming = {phases: RustcPhase}
type ObservedBuild = {timing: ObservedTiming}
type DiagnosticResult = {artifact_sha256: Str, builds: Int, gate: Str, forge: forge.Timing, forge_log_sha256: Str,
  forge_outer_start_ms: Int, forge_outer_end_ms: Int, second_outer_wall_ns: Int, second: ObservedBuild,
  forge_geometry: geometry.Geometry, forge_geometry_stderr_sha256: Str}
type Asset = {url: Str, size: Int, sha256: Str}
type ToolLock = {revision: Str, targets: Map[Asset], xsht: Map[Asset]}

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
  let identities = [f"{file_digest(path)?}  {path}" for path in [fp"{xts}/tools.toml", fp"{xts}/dev/perf/consumers.baseline.jsonl", fp"{xts}/src/xts.xsh"]]
  fp"{receipts}/xts-source-identities.txt".write_lines(identities)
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

proc main() {
  let host = fp"{e"KIT_HOST"?}".resolve()?
  extract(host)
  let ctx = transport_host.verify()?
  let diagnostic = fp"{e"DIAGNOSTIC_SOURCE"?}".resolve()?
  overlay(diagnostic, ctx.driver)
  let original_result = fp"{host}/original-xts-result.json"
  write_json(fp"{ctx.receipts}/archived-transport.json", {producer_run_id: "52835420499", producer_run_attempt: "1", producer_runtime_revision: C3,
    archive_artifact_id: 18275079527, archive_zip_sha256: ARCHIVE_ZIP, archive_zip_size: 111214120,
    reference_artifact_id: 18279050428, reference_zip_sha256: RECEIPT_ZIP, reference_zip_size: 55036,
    reference_result_sha256: file_digest(original_result)?, diagnostic_driver_revision: ctx.caller_revision,
    diagnostic_run_id: e"GITHUB_RUN_ID"?, diagnostic_run_attempt: e"GITHUB_RUN_ATTEMPT"?, overlay_sha256: overlay_pins})
  let original_receipt = xts_receipt.Expected(identity: json.read(fp"{ctx.inputs}/expected-identity.json")?.require()?, buildlib_revision: ctx.installer_revision, xts_revision: T, manifest_sha256: ctx.manifest_sha256, archive_sha256: ctx.archive_sha256, entry_sha256: "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70")
  xts_receipt.accept(json.read(original_result)?.require()?, original_receipt)
  guard e"XTS_REVISION"? == T else { fail "unexpected XTS revision pin" }
  let xts = fp"{e"XTS_SOURCE"?}".resolve()?
  exact_checkout(xts, T)
  acquire_xts(xts, ctx.receipts)
  let controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{ctx.driver}/phase_diagnostic_test.xsh"],
    cwd: xts, overlay: {XSH_MODULE_PATH: f"{xts}:{ctx.driver}:{ctx.driver}/overlay", XSH_PREPARED_CACHE: "off"})?
  guard controls.stderr.is_empty() else { fail "diagnostic receipt controls emitted stderr" }
  fp"{ctx.receipts}/phase-controls.stdout".write(controls.stdout)
  let forge_controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{ctx.driver}/forge_phase_test.xsh"],
    cwd: xts, overlay: {XSH_MODULE_PATH: f"{xts}:{ctx.driver}:{ctx.driver}/overlay", XSH_PREPARED_CACHE: "off"})?
  guard forge_controls.stderr.is_empty() else { fail "Forge receipt controls emitted stderr" }
  fp"{ctx.receipts}/forge-controls.stdout".write(forge_controls.stdout)
  let geometry_controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{ctx.driver}/forge_geometry_test.xsh"],
    cwd: xts, overlay: {XSH_MODULE_PATH: f"{xts}:{ctx.driver}:{ctx.driver}/overlay", XSH_PREPARED_CACHE: "off"})?
  guard geometry_controls.stderr.is_empty() else { fail "Forge geometry controls emitted stderr" }
  fp"{ctx.receipts}/forge-geometry-controls.stdout".write(geometry_controls.stdout)
  let entry_sha = file_digest(fp"{xts}/src/xts.xsh")?
  guard entry_sha == original_receipt.entry_sha256 and file_digest(fp"{xts}/tools.toml")? == "18467a307f5cf4312422b131d93adb45c1d6472e0a0d675dc0aebfd57e8f7d33" and
    file_digest(fp"{xts}/dev/perf/consumers.baseline.jsonl")? == "c1c3cda7c54501a124061f3b26d10799f771516a1098f9e48e5858a39d80ac51" else { fail "unexpected XTS source/baseline/tool identity" }
  let expected = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(xts_receipt.Identity)?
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
  write_json(fp"{ctx.receipts}/xts-cache-seed.json", {route: "archived-D3-artifact-offline-cache", archive_download_timing: "not-measured-by-this-receipt", seed_ns})

  let image = fp"{ctx.inputs}/image".read_text()?.trim()
  let cargo = fp"{ctx.inputs}/cargo-path".read_text()?.trim()
  guard image == "oci.17166969.xyz/xsh/test@sha256:f06533e6ddd73826ee85c0aa19eee72bbebd63284a70bc22c5e2428c0b79f497" else { fail "container differs from D3" }
  let cpu = allowed_cpu()?
  guard rx"^[^ \t\r\n]+@sha256:[a-f0-9]{64}$".matches(image) and rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo) else {
    fail "independently prepared container image or Cargo mask is invalid"
  }
  write_json(fp"{ctx.receipts}/xts-consumer-identity.json", {cpu, image, runtime_revision: ctx.revision, xts_revision: T,
    buildlib_revision: ctx.installer_revision, archive_sha256: ctx.archive_sha256, archive_size: ctx.archive_size,
    manifest_sha256: ctx.manifest_sha256, envelope_sha256: ctx.envelope, translator_sha256: ctx.translator,
    descriptor_sha256: ctx.descriptor_sha256, producer_run_id: ctx.run_id, producer_run_attempt: ctx.run_attempt, diagnostic_driver_revision: ctx.caller_revision,
    diagnostic_run_id: e"GITHUB_RUN_ID"?, diagnostic_run_attempt: e"GITHUB_RUN_ATTEMPT"?})

  fp"{diagnostic}/.work/native".mkdir()
  fs.install(original_result, fp"{consumer}/original-xts-result.json", 0o400, overwrite: false)
  fs.install(fp"{ctx.inputs}/expected-identity.json", fp"{consumer}/expected-identity.json", 0o400, overwrite: false)
  fp"{xts}/.work/tmp".mkdir()
  let _ = transport_host.checked(["git", "-C", diagnostic.display(), "check-ignore", "-q", ".work/native"])?
  let _ = transport_host.checked(["git", "-C", xts.display(), "check-ignore", "-q", ".work/tmp"])?
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  let original = owner()?
  let owned = [consumer, native_work, xts_tmp, diagnostic, ctx.installer_buildlib, xts]
  defer { chown(original, owned) }
  # Only the D job's freshly allocated directories and exact checkouts.
  chown("0:0", owned)
  let argv = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--user", "0:0", "--cap-drop", "ALL",
    "--security-opt", "no-new-privileges", "--network", "none", "--read-only", "--cpuset-cpus", cpu,
    "--tmpfs", "/tmp:rw,nosuid,nodev,exec,size=8g", "--tmpfs", "/run:rw,nosuid,nodev,size=64m",
    "--mount", mount(fp"{ctx.inputs}/forge", "/opt/forge")?, "--mount", mount(fp"{ctx.inputs}/crabc", "/opt/crabc")?,
    "--mount", mount(fp"{ctx.inputs}/empty-cargo", "/root/.cargo")?, "--mount", mount(fp"{ctx.inputs}/no-cargo", cargo)?,
    "--mount", mount(diagnostic, "/consumer-xsh")?, "--mount", mount(native_work, "/consumer-xsh/.work/native", false)?,
    "--mount", mount(ctx.installer_buildlib, "/consumer-buildlib")?, "--mount", mount(xts, "/consumer-xts")?,
    "--mount", mount(xts_tmp, "/consumer-xts/.work/tmp", false)?, "--mount", mount(consumer, "/consumer", false)?,
    "--mount", mount(ctx.driver, "/diagnostic")?,
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "XSH_MODULE_PATH=/consumer-xts:/diagnostic:/consumer-xsh/dev", "-e", "TMPDIR=/consumer-xts/.work/tmp",
    "-w", "/consumer-xts", image, "/consumer-xts/.work/tools/xsh", "/diagnostic/phase-inner.xsh"]
  let result = transport_host.launch(argv, timeout: 3600s)?
  chown(original, owned)
  fp"{ctx.receipts}/xts-native.stdout".write(result.stdout)
  fp"{ctx.receipts}/xts-native.stderr".write(result.stderr)
  let report = fp"{consumer}/phase-result.json"
  if report.exists(follow_symlinks: false) and fs.stat(report, follow_symlinks: false)?.kind == "file" and report.resolve()? == report {
    fs.install(report, fp"{ctx.receipts}/phase-result.json", 0o400, overwrite: false)
  }
  for name in ["install.stdout", "install.stderr", "first-build.stdout", "first-build.stderr", "second-build.stdout", "second-build.stderr",
      "ordinary.stdout", "ordinary.stderr", "first-run.stdout", "first-run.stderr", "second-run.stdout", "second-run.stderr",
      "first-trusted.json", "first-trusted.stdout", "first-trusted.stderr", "forge-timings.tsv",
      "trusted.json", "full.json", "oracle.json", "trusted.stdout", "trusted.stderr", "full.stdout", "full.stderr", "oracle.stdout", "oracle.stderr"] {
    let file = fp"{consumer}/{name}"
    if file.exists(follow_symlinks: false) {
      guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file else { fail "invalid diagnostic raw receipt" }
      fs.install(file, fp"{ctx.receipts}/{name}", 0o400, overwrite: false)
    } else {
      guard result.status != 0 else { fail "missing diagnostic raw receipt" }
    }
  }
  guard result.status == 0 else { fail f"actual XTS diagnostic consumer exited {result.status}" }
  let observed = json.read(report)?.require(DiagnosticResult)?
  guard observed.artifact_sha256 == D3_BINARY and observed.builds == 2 and observed.gate == "ok" else { fail "wrong independent diagnostic result" }
  let forge_raw = fp"{ctx.receipts}/forge-timings.tsv"
  guard file_digest(forge_raw)? == observed.forge_log_sha256 and observed.forge == forge.check(forge_raw.read_text()?,
    f"xts-native-{file_digest(plan)?}", observed.forge_outer_start_ms, observed.forge_outer_end_ms,
    observed.second_outer_wall_ns, observed.second.timing.phases.rustc_link_ns)? else {
    fail "Forge raw timing receipt differs from independent host recheck"
  }
  let geometry_raw = fp"{ctx.receipts}/second-build.stderr"
  let control_raw = fp"{ctx.receipts}/first-build.stderr"
  guard file_digest(geometry_raw)? == observed.forge_geometry_stderr_sha256 and
    observed.forge_geometry == geometry.check(geometry_raw.read_text()?, observed.second.timing.phases.rustc_link_ns)? and
    !(control_raw.read_lines()? |> any .starts_with("[forge] ")) else {
    fail "Forge geometry stderr differs from independent host recheck"
  }
  let manifest = fp"{installed_cache}/{ctx.archive_sha256}/manifest.json"
  guard fs.stat(manifest, follow_symlinks: false)?.kind == "file" and manifest.resolve()? == manifest and
    file_digest(manifest)? == ctx.manifest_sha256 and file_digest(pin)? == pin_sha else { fail "installed manifest or pin changed during XTS qualification" }
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  verify_overlay(diagnostic)
  fp"{ctx.receipts}/xts-qualification.txt".write("Observed separate live C3 builds with Forge timing and geometry off and on; not a new qualification, release, ratchet or speedup claim.\n")
}
