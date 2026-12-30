##! Independently qualify the real installed XTS emit-project row in a fresh hosted job.
use locks
use transport_host
use xts_receipt

const T = "fa2478fc55aa738b2ec7901eb3ff415002ec4037"
const XTS_RUNTIME = "72cf45b24b4dbb02ef9ff7f34cef86637dbacdd2"
const XSH_SHA = "a0a332d49c2f89129bb878865d9ae92c9e448893d992ff4a3bb37f01cc5a5ca1"
const XSHT_SHA = "3c94380c0c9ec8f32a25b1bce88938febc6a9f2220d483634c6dec9ed5daacee"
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
  guard e"XTS_REVISION"? == T else { fail "unexpected XTS revision pin" }
  let xts = fp"{e"XTS_SOURCE"?}".resolve()?
  exact_checkout(xts, T)
  acquire_xts(xts, ctx.receipts)
  let entry_sha = file_digest(fp"{xts}/src/xts.xsh")?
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

  fp"{ctx.source}/.work/native".mkdir()
  fp"{xts}/.work/tmp".mkdir()
  let _ = transport_host.checked(["git", "-C", ctx.source.display(), "check-ignore", "-q", ".work/native"])?
  let _ = transport_host.checked(["git", "-C", xts.display(), "check-ignore", "-q", ".work/tmp"])?
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  let original = owner()?
  let owned = [consumer, native_work, xts_tmp, ctx.source, ctx.installer_buildlib, xts]
  defer { chown(original, owned) }
  # Only the D job's freshly allocated directories and exact checkouts.
  chown("0:0", owned)
  let argv = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--user", "0:0", "--cap-drop", "ALL",
    "--security-opt", "no-new-privileges", "--network", "none", "--read-only", "--cpuset-cpus", cpu,
    "--tmpfs", "/tmp:rw,nosuid,nodev,exec,size=8g", "--tmpfs", "/run:rw,nosuid,nodev,size=64m",
    "--mount", mount(fp"{ctx.inputs}/forge", "/opt/forge")?, "--mount", mount(fp"{ctx.inputs}/crabc", "/opt/crabc")?,
    "--mount", mount(fp"{ctx.inputs}/empty-cargo", "/root/.cargo")?, "--mount", mount(fp"{ctx.inputs}/no-cargo", cargo)?,
    "--mount", mount(ctx.source, "/consumer-xsh")?, "--mount", mount(native_work, "/consumer-xsh/.work/native", false)?,
    "--mount", mount(ctx.installer_buildlib, "/consumer-buildlib")?, "--mount", mount(xts, "/consumer-xts")?,
    "--mount", mount(xts_tmp, "/consumer-xts/.work/tmp", false)?, "--mount", mount(consumer, "/consumer", false)?,
    "--mount", mount(fp"{ctx.driver}/xts-inner.xsh", "/xts-inner.xsh")?,
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "XSH_MODULE_PATH=.", "-e", "TMPDIR=/consumer-xts/.work/tmp",
    "-w", "/consumer-xts", image, "/consumer-xts/.work/tools/xsh", "/xts-inner.xsh"]
  let result = transport_host.launch(argv, timeout: 3600s)?
  chown(original, owned)
  fp"{ctx.receipts}/xts-native.stdout".write(result.stdout)
  fp"{ctx.receipts}/xts-native.stderr".write(result.stderr)
  let report = fp"{consumer}/result.json"
  if report.exists(follow_symlinks: false) and fs.stat(report, follow_symlinks: false)?.kind == "file" and report.resolve()? == report {
    fs.install(report, fp"{ctx.receipts}/xts-result.json", 0o400, overwrite: false)
  }
  guard result.status == 0 else { fail f"actual XTS native consumer exited {result.status}" }
  let receipt = xts_receipt.Expected(identity: expected, buildlib_revision: ctx.installer_revision, xts_revision: T,
    manifest_sha256: ctx.manifest_sha256, archive_sha256: ctx.archive_sha256, entry_sha256: entry_sha)
  xts_receipt.accept(json.read(report)?.require()?, receipt)
  let manifest = fp"{installed_cache}/{ctx.archive_sha256}/manifest.json"
  guard fs.stat(manifest, follow_symlinks: false)?.kind == "file" and manifest.resolve()? == manifest and
    file_digest(manifest)? == ctx.manifest_sha256 and file_digest(pin)? == pin_sha else { fail "installed manifest or pin changed during XTS qualification" }
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  fp"{ctx.receipts}/xts-qualification.txt".write("Qualified one installed XTS row; no deployment, release, performance-ratio or ratchets claim.\n")
}
