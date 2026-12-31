##! Observe four actual same-revision package builds with strict XTS parity.
use locks
use transport_host
use xts_receipt

const T = "fa2478fc55aa738b2ec7901eb3ff415002ec4037"
const XTS_RUNTIME = "72cf45b24b4dbb02ef9ff7f34cef86637dbacdd2"
const XSH_SHA = "a0a332d49c2f89129bb878865d9ae92c9e448893d992ff4a3bb37f01cc5a5ca1"
const XSHT_SHA = "3c94380c0c9ec8f32a25b1bce88938febc6a9f2220d483634c6dec9ed5daacee"
const SUPPORT = "ad1f11a1a8748b4984055069f804a1397a6793a5"
const D3_STDOUT = "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a"
const overlay_pins: Map[Str] = {
  "native.xsh": "ac1675765e44e6e5c56c80e074e4c06f5f77162f66dcda6ce43972ec71bfa1cd",
  "native_kit.xsh": "76d8b0249a6c6bb2b3a8e1a81c752adde0e06ec949be9d1d306df7bcbd6cdf8f",
  "native_kit_timing.xsh": "06f3a3aceadb97ae241826911e8f70e4a2c338d0c0700523115554632c467888",
}
proc verify_e(source: Path, revision: Str) {
  exact_checkout(source, revision)
  let start = transport_host.checked(["git", "-C", source.display(), "hash-object", "experiments/native-lex/start.rs"])?
  let main_blob = transport_host.checked(["git", "-C", source.display(), "hash-object", "experiments/native-lex/main.rs"])?
  guard start.stdout.utf8()?.trim() == "30f4b4fffd4af0a520836ac3d90bc3609462d1ca" and
    main_blob.stdout.utf8()?.trim() == "f4407cb1628e9a399e96dd7d58755be0f37f876c" else { fail "E source is not the reviewed package instrumentation" }
}
proc overlay(source: Path, driver: Path, revision: Str) {
  verify_e(source, revision)
  guard file_digest(fp"{source}/dev/native.xsh")? == "bfd06ad68c1a75f49c939bce0a6fccab15dc37153ecb95daf5382437560d25d1" and
    file_digest(fp"{source}/dev/native_kit.xsh")? == "738ccd356a96841c082f6c9d41625c8b77639df64de3e9ca2fa6356ea8385422" and
    !fp"{source}/dev/native_kit_timing.xsh".exists(follow_symlinks: false) else { fail "E builder preimages differ from reviewed timing overlay" }
  for name in ["native.xsh", "native_kit.xsh", "native_kit_timing.xsh"] {
    let original = fp"{driver}/overlay/{name}"
    guard original.resolve()? == original and fs.stat(original, follow_symlinks: false)?.kind == "file" and
      file_digest(original)? == overlay_pins[name] else { fail "wrong diagnostic overlay source" }
    fp"{source}/dev/{name}".write(original.read_bytes()?, mode: 0o644)
  }
  verify_overlay(source, revision)
}
proc verify_overlay(source: Path, revision: Str) {
  let head = transport_host.checked(["git", "-C", source.display(), "rev-parse", "HEAD"])?
  let status = transport_host.checked(["git", "-C", source.display(), "status", "--porcelain", "--untracked-files=all"])?
  guard head.stdout == bytes.from_text(revision + "\n") and
    (status.stdout.utf8()?.lines() |> sort) == [" M dev/native.xsh", " M dev/native_kit.xsh", "?? dev/native_kit_timing.xsh"] else {
    fail "unexpected diagnostic checkout modifications"
  }
  for name in ["native.xsh", "native_kit.xsh", "native_kit_timing.xsh"] {
    guard file_digest(fp"{source}/dev/{name}")? == overlay_pins[name] else { fail "diagnostic source changed" }
  }
}


type ResultSummary = {artifact_sha256: Str, builds: Int, gate: Str, runtime_revision: Str}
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
  let ctx = transport_host.verify()?
  verify_e(ctx.source, ctx.revision)
  let driver_revision = e"DIAGNOSTIC_DRIVER_REVISION"?
  guard rx"^[a-f0-9]{40}$".matches(driver_revision) else { fail "invalid diagnostic driver pin" }
  exact_checkout(ctx.driver.parent().parent(), driver_revision)
  let support = fp"{e"DIAGNOSTIC_SUPPORT"?}".resolve()?
  exact_checkout(support.parent().parent(), SUPPORT)
  let diagnostic = fp"{e"DIAGNOSTIC_SOURCE"?}".resolve()?
  overlay(diagnostic, ctx.driver, ctx.revision)
  guard e"XTS_REVISION"? == T else { fail "unexpected XTS revision pin" }
  let xts = fp"{e"XTS_SOURCE"?}".resolve()?
  exact_checkout(xts, T)
  acquire_xts(xts, ctx.receipts)
  let entry_sha = file_digest(fp"{xts}/src/xts.xsh")?
  guard entry_sha == "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70" and
    file_digest(fp"{xts}/tools.toml")? == "18467a307f5cf4312422b131d93adb45c1d6472e0a0d675dc0aebfd57e8f7d33" and
    file_digest(fp"{xts}/dev/perf/consumers.baseline.jsonl")? == "c1c3cda7c54501a124061f3b26d10799f771516a1098f9e48e5858a39d80ac51" else {
    fail "XTS source/baseline/tool identity differs from D3"
  }
  let expected = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(xts_receipt.Identity)?
  guard expected.runtime_revision == ctx.revision and expected.target == ctx.target and expected.profile == "verification" and
    expected.toolchain_envelope == ctx.envelope and expected.translator_sha256 == ctx.translator else { fail "shared E transport identity changed" }
  write_json(fp"{ctx.receipts}/package-diagnostic-identity.json", {runtime_revision: ctx.revision,
    diagnostic_driver_revision: driver_revision, support_revision: SUPPORT, producer_caller_revision: ctx.caller_revision,
    run_id: ctx.run_id, run_attempt: ctx.run_attempt, overlay_sha256: overlay_pins,
    semantic_reference_run: "52835420499", semantic_reference_artifact: 18279050428,
    semantic_reference_zip_sha256: "3135c25d877b571e0a0438c5c45e0e832c703015468b96a5b51ed6ba086ff2c8",
    semantic_reference_stdout_sha256: D3_STDOUT})
  let controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{ctx.driver}/package_diagnostic_test.xsh"],
    cwd: xts, overlay: {XSH_MODULE_PATH: f"{xts}:{ctx.driver}:{ctx.driver}/overlay", XSH_PREPARED_CACHE: "off"})?
  guard controls.stderr.is_empty() else { fail "nested package receipt controls emitted stderr" }
  fp"{ctx.receipts}/package-controls.stdout".write(controls.stdout)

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
  fs.install(fp"{ctx.inputs}/expected-identity.json", fp"{consumer}/expected-identity.json", 0o400, overwrite: false)
  fs.install(pin, fp"{ctx.receipts}/pin.json", 0o400, overwrite: false)
  fs.install(plan, fp"{ctx.receipts}/plan.json", 0o400, overwrite: false)
  write_json(fp"{ctx.receipts}/xts-cache-seed.json", {route: "same-run-artifact-offline-cache", archive_download_timing: "not-measured-by-this-receipt", seed_ns})

  let image = fp"{ctx.inputs}/image".read_text()?.trim()
  let cargo = fp"{ctx.inputs}/cargo-path".read_text()?.trim()
  let cpu = allowed_cpu()?
  guard rx"^[^ \t\r\n]+@sha256:[a-f0-9]{64}$".matches(image) and rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo) else {
    fail "independently prepared container image or Cargo mask is invalid"
  }
  write_json(fp"{ctx.receipts}/xts-consumer-identity.json", {cpu, image, runtime_revision: ctx.revision, xts_revision: T,
    buildlib_revision: ctx.installer_revision, archive_sha256: ctx.archive_sha256, archive_size: ctx.archive_size,
    manifest_sha256: ctx.manifest_sha256, envelope_sha256: ctx.envelope, translator_sha256: ctx.translator,
    descriptor_sha256: ctx.descriptor_sha256, run_id: ctx.run_id, run_attempt: ctx.run_attempt, caller_revision: ctx.caller_revision})

  fp"{diagnostic}/.work/native".mkdir()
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
    "--mount", mount(ctx.driver, "/diagnostic")?, "--mount", mount(support, "/diagnostic-support")?,
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "XSH_MODULE_PATH=/consumer-xts:/diagnostic:/consumer-xsh/dev", "-e", "TMPDIR=/consumer-xts/.work/tmp",
    "-w", "/consumer-xts", image, "/consumer-xts/.work/tools/xsh", "/diagnostic/package-inner.xsh"]
  let result = transport_host.launch(argv, timeout: 3600s)?
  chown(original, owned)
  fp"{ctx.receipts}/xts-native.stdout".write(result.stdout)
  fp"{ctx.receipts}/xts-native.stderr".write(result.stderr)
  let report = fp"{consumer}/package-result.json"
  if report.exists(follow_symlinks: false) and fs.stat(report, follow_symlinks: false)?.kind == "file" and report.resolve()? == report {
    fs.install(report, fp"{ctx.receipts}/package-result.json", 0o400, overwrite: false)
  }
  let names = ["install.stdout", "install.stderr", "ordinary.stdout", "ordinary.stderr",
    @[f"{stage}.{suffix}" for stage in ["off-cold-build", "off-rebuild-build", "on-cold-build", "on-rebuild-build", "off-cold-run", "off-rebuild-run", "on-cold-run", "on-rebuild-run"] for suffix in ["stdout", "stderr"]],
    @[f"{cohort}-{mode}.{suffix}" for cohort in ["off", "on"] for mode in ["trusted", "full", "oracle"] for suffix in ["stdout", "stderr", "json"]]]
  for name in names {
    let file = fp"{consumer}/{name}"
    if file.exists(follow_symlinks: false) {
      guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file else { fail "invalid package diagnostic raw receipt" }
      fs.install(file, fp"{ctx.receipts}/{name}", 0o400, overwrite: false)
    } else {
      guard result.status != 0 else { fail "missing package diagnostic receipt" }
    }
  }
  guard result.status == 0 else { fail f"actual XTS package diagnostic exited {result.status}" }
  let summary = json.read(report)?.require(ResultSummary)?
  guard summary.builds == 4 and summary.gate == "ok" and summary.runtime_revision == ctx.revision and rx"^[a-f0-9]{64}$".matches(summary.artifact_sha256) else {
    fail "invalid four-live-build package diagnostic result"
  }
  let manifest = fp"{installed_cache}/{ctx.archive_sha256}/manifest.json"
  guard fs.stat(manifest, follow_symlinks: false)?.kind == "file" and manifest.resolve()? == manifest and
    file_digest(manifest)? == ctx.manifest_sha256 and file_digest(pin)? == pin_sha else { fail "installed manifest or pin changed during XTS qualification" }
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  verify_overlay(diagnostic, ctx.revision)
  exact_checkout(ctx.driver.parent().parent(), driver_revision)
  exact_checkout(support.parent().parent(), SUPPORT)
  fp"{ctx.receipts}/xts-qualification.txt".write("Observed four same-E live builds and parity; no cross-revision binary equality, release, or performance-ratio claim.\n")
}
