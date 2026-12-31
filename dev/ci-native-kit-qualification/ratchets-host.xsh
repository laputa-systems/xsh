##! Independent host-side qualification of the canonical prebuilt-kit ratchets.
use native_kit_release as kits
use performance.measure
use transport_host

type InstallerReceipt = {
  path: Str, identity: Map[Any], archive_sha256: Str, manifest_sha256: Str,
  acquisition: Str, installation: Str,
}
type Speed = {lower_speed: Float}
type KitRequirement = {require_proof: Bool, manifest_sha256: Str, toolchain_envelope: Str, translator_sha256: Str}
type TimingReceipt = {route: Str, revision: Str, runtime_revision: Str, target: Str, kit: KitRequirement, cold: Speed, warm: Speed}

proc mkdir_private(directory: Path) {
  guard !directory.exists(follow_symlinks: false) else { fail f"qualification directory already exists: {directory}" }
  directory.mkdir()
  directory.chmod(0o700)
}

proc regular_receipts(source: Path, destination: Path) {
  for child in fs.children(source)? {
    let kind = fs.stat(child.path, follow_symlinks: false)?.kind
    if kind == "dir" {
      let next = fp"{destination}/{child.name}"
      next.mkdir()
      regular_receipts(child.path, next)
    } else if kind == "file" and
      (([".json", ".log", ".txt", ".stderr"] |> any child.name.ends_with(.)) or child.name in ["stdout", "stderr", "cleanup", "hooks", "resumed"]) {
      child.path.copy(to: fp"{destination}/{child.name}")
    }
  }
}

proc preserve(ctx: transport_host.Context, qualification: Path, owner: Str) {
  # Reclaim only the dedicated, newly created output directory, then copy receipts (not executables).
  let _ = transport_host.checked(["sudo", "chown", "-R", owner, qualification.display()])?
  let destination = fp"{ctx.receipts}/qualification"
  destination.mkdir()
  regular_receipts(qualification, destination)
}

proc affinity_cpu() -> Result[Str, Error] {
  let rows = p"/proc/self/status".read_lines()? |> where .starts_with("Cpus_allowed_list:") |> collect
  guard rows.len() == 1 else { fail "no unique host CPU affinity list" }
  let cpus = rows[0].split(":")[1].trim()
  let cpu = cpus.split(",")[0].split("-")[0]
  guard rx"^[0-9]+$".matches(cpu) else { fail "invalid host CPU affinity" }
  cpu
}

proc install_bootstrap(ctx: transport_host.Context) -> Result[Path, Error] {
  let lock = fp"{ctx.installer_buildlib}/bootstrap/xsh-runtime.lock"
  let rows = lock.read_lines()? |> where .starts_with(ctx.target + " ") |> collect
  guard rows.len() == 1 else { fail "no unique locked installer interpreter target" }
  let fields = rows[0].split(" ")
  guard fields.len() == 5 and fields[0] == ctx.target else { fail "malformed installer interpreter lock" }
  let url = fields[1]
  let size = fields[2]
  let sha = fields[3]
  let revision = fields[4]
  guard rx"^[1-9][0-9]*$".matches(size) and rx"^[a-f0-9]{64}$".matches(sha) and rx"^[a-f0-9]{40}$".matches(revision) and
    url == f"https://github.com/laputa-systems/xsh/releases/download/release-{revision}/xsh-release-{revision}-x86_64-linux-musl" else {
    fail "invalid installer interpreter lock identity"
  }
  let interpreter = fp"{ctx.inputs}/installer-xsh"
  guard !interpreter.exists(follow_symlinks: false) else { fail "installer bootstrap path already exists" }
  let _ = transport_host.checked(["curl", "--proto", "=https", "--proto-redir", "=https", "--location", "--fail", "--silent", "--show-error", "--retry", "2",
    "--max-time", "120", "--max-filesize", size, url, "-o", interpreter.display()], timeout: 150s)?
  guard measure.sha256_file(interpreter)? == sha and fs.stat(interpreter)?.size == size as Int else { fail "installer bootstrap digest or size mismatch" }
  interpreter.chmod(0o755)
  let version = transport_host.checked([interpreter.display(), "--version"])?
  fp"{ctx.receipts}/installer-xsh-version.txt".write(version.stdout)
  let lines = version.stdout.utf8()?.lines()
  guard lines.len() == 1 and lines[0].starts_with("xsh ") and lines[0].ends_with(f" ({revision})") and lines[0].split(" ").len() == 3 else {
    fail "installer bootstrap version did not report the locked revision"
  }
  fp"{ctx.receipts}/installer-identity.txt".write(f"installer_revision={ctx.installer_revision}\ninstaller_xsh_sha256={sha}\ntransport_revision=c15befa75a744f5b6f6e3b48de2b0691a8894096\n")
  interpreter
}

proc bound(path: Path, destination: Str, readonly = true) -> List[Str] {
  ["--mount", f"type=bind,src={path},dst={destination}" + (if readonly { ",readonly" } else { "" })]
}

type StageReceipt = {
  identity: Map[Any], archive_sha256: Str, archive_size: Int, manifest_sha256: Str,
  descriptor_sha256: Str, checksums_sha256: Str,
}

# Qualify the release staging helper against the already installed actual kit.
# It runs outside the timed ratchets and publishes no assets.
proc stage_installed(ctx: transport_host.Context, installer: Path, install_cache: Path, common: List[Str], image: Str, owner: Str) {
  transport_host.clean_source(ctx)
  guard measure.sha256_file(fp"{ctx.source}/dev/native_kit_release.xsh")? == "37164e479c1f4c19bb50631f3b6ebcef47a46a102b863e3bd2c57e945b4081a6" else {
    fail "staging helper does not match the qualified exact source"
  }
  let expected_identity = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(Map[Any])?
  let expected_file = fp"{ctx.inputs}/staging-expected.json"
  guard !expected_file.exists(follow_symlinks: false) and measure.sha256_file(ctx.descriptor)? == ctx.descriptor_sha256 else {
    fail "staging requires the independently verified producer descriptor"
  }
  measure.write_json(expected_file, {identity: expected_identity, archive_sha256: ctx.archive_sha256, archive_size: ctx.archive_size,
    manifest_sha256: ctx.manifest_sha256, producer_descriptor_sha256: ctx.descriptor_sha256})
  let stage_work = fp"{ctx.host}/staging-qualification"
  let stage_receipts = fp"{ctx.receipts}/staging"
  for directory in [stage_work, stage_receipts] {
    mkdir_private(directory)
    let _ = transport_host.checked(["sudo", "chown", "root:root", directory.display()])?
  }
  let argv = [@common, @bound(installer, "/installer-xsh"), @bound(fp"{ctx.source}/dev", "/stage-module"),
    @bound(fp"{ctx.driver}/stage-kit.xsh", "/stage-kit.xsh"), @bound(ctx.handoff, "/handoff"),
    @bound(fp"{install_cache}/installed", "/install/installed"), @bound(fp"{ctx.receipts}/installed-kit.json", "/installed-kit.json"),
    @bound(expected_file, "/staging-expected.json"),
    @bound(stage_work, "/staging", false), @bound(stage_receipts, "/stage-receipts", false),
    "-e", "XSH_MODULE_PATH=/stage-module", image, "/installer-xsh", "/stage-kit.xsh", "--",
    "/handoff", "/staging-expected.json", f"release-{ctx.revision}", "/installed-kit.json", "/staging", "/stage-receipts"]
  let result = transport_host.launch(argv, timeout: 900s)?
  fp"{ctx.receipts}/staging-qualification.log".write(bytes.concat([result.stdout, result.stderr]))
  let _ = transport_host.checked(["sudo", "chown", "-R", owner, stage_receipts.display()])?
  guard result.status == 0 else { fail "actual installed-kit staging qualification failed" }
  let stem = f"xsh-native-kit-release-{ctx.revision}-{ctx.target}-verification"
  let expected_members = [f"{stem}.descriptor.json", f"{stem}.SHA256SUMS", "staging-receipt.json"] |> sort
  let actual_members = fs.children(stage_receipts)? |> map .name |> sort |> collect
  guard actual_members == expected_members else { fail "staging must preserve exactly three portable receipt files" }
  for name in expected_members {
    let file = fp"{stage_receipts}/{name}"
    guard file.resolve()? == file and fs.stat(file, follow_symlinks: false)?.kind == "file" else { fail "invalid staging receipt member" }
  }
  let staged = json.read(fp"{stage_receipts}/staging-receipt.json")?.require(StageReceipt)?
  guard staged.identity == expected_identity and staged.archive_sha256 == ctx.archive_sha256 and staged.archive_size == ctx.archive_size and
    staged.manifest_sha256 == ctx.manifest_sha256 and
    measure.sha256_file(fp"{stage_receipts}/{stem}.descriptor.json")? == staged.descriptor_sha256 and
    measure.sha256_file(fp"{stage_receipts}/{stem}.SHA256SUMS")? == staged.checksums_sha256 else {
    fail "staged asset receipt does not match independently verified kit identity"
  }
  print "verified actual staged kit and exactly three portable receipts; no release publication"
}

## Explicit, dependency-aware source check for the two proof-path helpers.
## The caller supplies the actual source-built checker, not a downloaded
## substitute. This is an untimed check and never publishes any asset.
proc check_imports(xsht: Path, installer_root: Path, transport_root: Path, receipts: Path) {
  let source = fs.cwd()?.resolve()?
  let revision = e"XSH_SOURCE_REVISION"?
  let installer_revision = "83de3dcef95196aa90ced1ea041a0f56108113cb"
  let transport_revision = "c15befa75a744f5b6f6e3b48de2b0691a8894096"
  guard rx"^[a-f0-9]{40}$".matches(revision) else { fail "invalid release-helper source revision" }
  let built_xsht = fp"{source}/target/x86_64-unknown-linux-musl/release/xsht"
  let packaged_xsht = fp"{source}/dist/xsht-release-{revision}-x86_64-linux-musl"
  guard xsht in [built_xsht, packaged_xsht] and xsht.resolve()? == xsht and fs.stat(xsht, follow_symlinks: false)?.kind == "file" and
    fs.stat(xsht, follow_symlinks: false)?.mode.bit_and(0o111) != 0 else { fail "expected an actual source-built executable checker" }
  let checkouts = [
    {path: source, revision: revision},
    {path: installer_root, revision: installer_revision},
    {path: transport_root, revision: transport_revision},
  ]
  for checkout in checkouts {
    verify_helper_checkout(checkout.path, checkout.revision)
  }
  mkdir_private(receipts)
  let checker_sha = measure.sha256_file(xsht)?
  if xsht == packaged_xsht {
    let sidecar = fp"{xsht}.sha256"
    guard fs.stat(sidecar, follow_symlinks: false)?.kind == "file" and sidecar.resolve()? == sidecar and
      sidecar.read_text()? == f"{checker_sha}  {xsht.name}\n" else { fail "packaged checker checksum differs" }
  }
  let version = measure.launch([xsht.display(), "--version"], source, {}, [], 120s, receipts)?
  let lines = version.stdout.utf8()?.lines()
  guard version.status == 0 and lines.len() == 1 and lines[0].starts_with("xsht ") and lines[0].ends_with(f" ({revision})") and lines[0].split(" ").len() == 3 else {
    fail "checker does not report the exact clean source revision"
  }
  fp"{receipts}/checker-version.txt".write(version.stdout)
  for row in [
    {name: "install", file: fp"{source}/experiments/native-kit/install-kit.xsh", modules: fp"{installer_root}/src/buildlib/xsh"},
    {name: "inventory", file: fp"{source}/experiments/native-kit/fetch-inventory.xsh", modules: fp"{transport_root}/src/buildlib/xsh"},
  ] {
    guard fs.stat(row.file, follow_symlinks: false)?.kind == "file" and row.file.resolve()? == row.file and
      fs.stat(row.modules, follow_symlinks: false)?.kind == "dir" and row.modules.resolve()? == row.modules else {
      fail "helper source or pinned dependency directory differs"
    }
    for action in ["check", "lint"] {
      let result = measure.launch([xsht.display(), action, row.file.display()], source,
        {XSH_MODULE_PATH: row.modules.display(), XSH_PREPARED_CACHE: "off"}, [], 120s, receipts)?
      fp"{receipts}/{row.name}-{action}.stdout".write(result.stdout)
      fp"{receipts}/{row.name}-{action}.stderr".write(result.stderr)
      fp"{receipts}/{row.name}-{action}.status".write(f"{result.status}\n")
      print ${result.stdout as Str}
      let stderr = result.stderr as Str
      print $stderr
      let summary = stderr.lines() |> where .starts_with(f"xsht {action}: 1 file in ") |> collect()
      guard result.status == 0 and summary.len() == 1 else { fail f"dependency-aware {action} failed or skipped {row.file}" }
    }
  }
  guard measure.sha256_file(xsht)? == checker_sha else { fail "release helper checker changed during checks" }
  for checkout in checkouts {
    verify_helper_checkout(checkout.path, checkout.revision)
  }
  fp"{receipts}/identity.txt".write(f"source_revision={revision}\ninstaller_revision={installer_revision}\ntransport_revision={transport_revision}\nxsht_sha256={checker_sha}\nchecked=2\nlinted=2\n")
  print "both exact dependency-aware release helper checks and lints passed"
}

proc verify_helper_checkout(path: Path, revision: Str) {
  guard path.resolve()? == path and fs.stat(path, follow_symlinks: false)?.kind == "dir" else {
    fail "helper checkout is not a canonical directory"
  }
  let head = run.capture --text git -C $path rev-parse HEAD
  let status = run.capture --text git -C $path status --porcelain --untracked-files=all
  guard head.status.ok and status.status.ok and head.stdout == revision + "\n" and status.stdout.is_empty() else {
    fail f"release helper checkout identity mismatch: {path}"
  }
}

proc main(...args: List[Str]) {
  if args.len() == 5 and args[0] == "check-imports" {
    check_imports(fp"{args[1]}", fp"{args[2]}", fp"{args[3]}", fp"{args[4]}")
    return
  }
  guard args.is_empty() or args == ["release-stage"] else { fail "expected no argument, release-stage, or check-imports XSHT INSTALLER TRANSPORT RECEIPTS" }
  let release_stage = args == ["release-stage"]
  let ctx = transport_host.verify()?
  if release_stage {
    let minimum = e"KIT_MINIMUM_RELEASE_REVISION"?
    guard rx"^[0-9a-f]{40}$".matches(minimum) and e"RELEASE_SHA"? == ctx.revision and
      e"RELEASE_TAG"? == f"release-{ctx.revision}" else { fail "release stage identity differs from qualified runtime" }
    let _ = transport_host.checked(["git", "-C", ctx.source.display(), "merge-base", "--is-ancestor", minimum, ctx.revision])?
  }
  let installer = install_bootstrap(ctx)?
  let inventory = fp"{ctx.inputs}/real-xsh.json"
  let inventory_lock = fp"{ctx.source}/dev/ci-native-lex-sources.lock.json"
  let preload = transport_host.checked([fp"{ctx.inputs}/xsh".display(), fp"{ctx.source}/experiments/native-kit/fetch-inventory.xsh".display(), "--", inventory_lock.display(), inventory.display()],
    overlay: {XSH_PREPARED_CACHE: "off", XSH_MODULE_PATH: fp"{ctx.transport_buildlib}/src/buildlib/xsh".display()})?
  fp"{ctx.receipts}/inventory-fetch.txt".write(preload.stdout)
  fp"{ctx.receipts}/inventory-identities.txt".write(f"{measure.sha256_file(inventory_lock)?}  {inventory_lock}\n{measure.sha256_file(inventory)?}  {inventory}\n")
  let image = fp"{ctx.inputs}/image".read_text()?.trim()
  let cargo_path = fp"{ctx.inputs}/cargo-path".read_text()?.trim()
  let cpu = affinity_cpu()?
  guard rx"^.+@sha256:[a-f0-9]{64}$".matches(image) and rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo_path) else {
    fail "invalid locked image or Cargo shadow path"
  }
  fp"{ctx.receipts}/consumer-identity.txt".write(f"cpu={cpu}\nimage={image}\nrevision={ctx.revision}\narchive_sha256={ctx.archive_sha256}\narchive_size={ctx.archive_size}\nmanifest_sha256={ctx.manifest_sha256}\nenvelope_sha256={ctx.envelope}\ntranslator_sha256={ctx.translator}\n")
  let install_cache = fp"{ctx.host}/installer-work"
  let qualification = fp"{ctx.host}/qualification"
  let native_work = fp"{ctx.host}/canonical-native-work"
  for directory in [install_cache, qualification, native_work, fp"{install_cache}/archive", fp"{install_cache}/installed"] { mkdir_private(directory) }
  let seed = time.monotonic()?
  let seeded = fp"{install_cache}/archive/{ctx.archive_sha256}"
  ctx.archive.copy(to: seeded)
  seeded.chmod(0o400)
  guard measure.sha256_file(seeded)? == ctx.archive_sha256 else { fail "offline archive cache seed differs" }
  let seed_ns = time.monotonic()? - seed
  let mountpoint = fp"{ctx.source}/.work/native"
  if !mountpoint.exists() {
    if !fp"{ctx.source}/.work".exists() { fp"{ctx.source}/.work".mkdir() }
    mountpoint.mkdir()
  }
  let uid = transport_host.checked(["id", "-u"])?.stdout.utf8()?.trim()
  let gid = transport_host.checked(["id", "-g"])?.stdout.utf8()?.trim()
  guard rx"^[0-9]+$".matches(uid) and rx"^[0-9]+$".matches(gid) else { fail "invalid receipt owner identity" }
  for directory in [install_cache, qualification, native_work] {
    let _ = transport_host.checked(["sudo", "chown", "-R", "root:root", directory.display()])?
  }
  defer { preserve(ctx, qualification, f"{uid}:{gid}") }
  let common = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
    "--network", "none", "--read-only", "--cpuset-cpus", cpu,
    "--tmpfs", "/tmp:rw,nosuid,nodev,exec,size=8g", "--tmpfs", "/run:rw,nosuid,nodev,size=64m",
    @bound(fp"{ctx.inputs}/forge", "/opt/forge"),
    @bound(fp"{ctx.inputs}/crabc", "/opt/crabc"),
    @bound(fp"{ctx.inputs}/empty-cargo", "/root/.cargo"),
    @bound(fp"{ctx.inputs}/no-cargo", cargo_path),
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "FORGE_HOME=/tmp/forge-home"]
  let install_argv = [@common,
    @bound(installer, "/installer-xsh"),
    @bound(fp"{ctx.installer_buildlib}/src/buildlib/xsh", "/installer-modules"),
    @bound(fp"{ctx.source}/experiments/native-kit/install-kit.xsh", "/install-kit.xsh"),
    @bound(fp"{ctx.driver}/isolated-ratchets.xsh", "/isolated-ratchets.xsh"),
    @bound(fp"{ctx.inputs}/kit-pin.json", "/kit-pin.json"),
    @bound(fp"{ctx.inputs}/expected-identity.json", "/expected-identity.json"),
    @bound(install_cache, "/install", false),
    "-e", "XSH_MODULE_PATH=/installer-modules", image, "/installer-xsh", "/isolated-ratchets.xsh", "--", "install"]
  let installed_run = transport_host.launch(install_argv, timeout: 900s)?
  fp"{ctx.receipts}/installed-kit.json".write(installed_run.stdout)
  fp"{ctx.receipts}/installed-kit.stderr".write(installed_run.stderr)
  guard installed_run.status == 0 else { fail "offline installed-kit qualification failed" }
  let receipt = json.decode(installed_run.stdout as Str)?.require(InstallerReceipt)?
  let expected = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(Map[Any])?
  guard receipt.archive_sha256 == ctx.archive_sha256 and receipt.manifest_sha256 == ctx.manifest_sha256 and
    receipt.path == f"/install/installed/{ctx.archive_sha256}" and receipt.identity == expected and receipt.acquisition == "hit" and receipt.installation == "publish" else {
    fail "installed kit receipt does not match exact fresh offline acquisition"
  }
  let installed = fp"{install_cache}/installed/{ctx.archive_sha256}"
  let _ = transport_host.checked(["sudo", "test", "-d", installed.display()])?
  let installed_manifest = fp"{installed}/manifest.json"
  let installed_digest = transport_host.checked(["sudo", "sha256sum", installed_manifest.display()])?
  guard installed_digest.stdout.utf8()?.split(" ")[0] == ctx.manifest_sha256 else { fail "verified installed manifest digest mismatch" }
  measure.write_json(fp"{ctx.receipts}/acquisition.json", {route: "same-run-artifact-offline-cache", archive_download_timing: "not-measured-by-this-receipt", seed_ns, install_ns: installed_run.wall_ns})
  let qualify_argv = [@common, @bound(installed, "/relocated-kit"),
    @bound(ctx.source, "/consumer-source"), @bound(native_work, "/consumer-source/.work/native", false),
    @bound(qualification, "/qualification", false), @bound(inventory, "/real-xsh.json"),
    @bound(fp"{ctx.driver}/isolated-ratchets.xsh", "/isolated-ratchets.xsh"),
    "-e", f"XSH_SOURCE_REVISION={ctx.revision}", "-e", f"KIT_MANIFEST_SHA={ctx.manifest_sha256}",
    "-e", f"KIT_ENVELOPE={ctx.envelope}", "-e", f"KIT_TRANSLATOR={ctx.translator}",
    "-e", "GIT_OPTIONAL_LOCKS=0", "-e", "GIT_CONFIG_COUNT=1", "-e", "GIT_CONFIG_KEY_0=safe.directory",
    "-e", "GIT_CONFIG_VALUE_0=/consumer-source", "-w", "/consumer-source",
    image, "/relocated-kit/bin/xsh", "/isolated-ratchets.xsh", "--", "ratchets"]
  let result = transport_host.launch(qualify_argv, timeout: 7200s)?
  fp"{ctx.receipts}/canonical-ratchets.log".write(bytes.concat([result.stdout, result.stderr]))
  # Staging follows the measurement invocation, even when the timed gate reports failure.
  stage_installed(ctx, installer, install_cache, common, image, f"{uid}:{gid}")
  guard result.status == 0 else { fail "canonical ratchets failed; preserving receipts" }
  let timing = transport_host.checked(["sudo", "cat", fp"{qualification}/ratchets-timing.json".display()])?
  let report = json.decode(timing.stdout as Str)?.require(TimingReceipt)?
  guard report.route == "prebuilt-kit" and report.revision == ctx.revision and report.runtime_revision == ctx.revision and report.target == ctx.target and
    report.kit.require_proof and report.kit.manifest_sha256 == ctx.manifest_sha256 and report.kit.toolchain_envelope == ctx.envelope and
    report.kit.translator_sha256 == ctx.translator and report.cold.lower_speed >= 2.0 and report.warm.lower_speed >= 2.0 else {
    fail "canonical ratchets receipt did not meet the actual proof and twofold lower-bound gates"
  }
  transport_host.clean_source(ctx)
  if release_stage {
    let stage_work = fp"{ctx.host}/staging-qualification"
    let _ = transport_host.checked(["sudo", "chown", "-R", f"{uid}:{gid}", stage_work.display()])?
    let staging_expected = json.read(fp"{ctx.inputs}/staging-expected.json")?.require(kits.Expected)?
    let receipt_file = fp"{ctx.receipts}/staging/staging-receipt.json"
    let staging_receipt = json.read(receipt_file)?.require(kits.Staged)?
    kits.verify_staged(fp"{stage_work}/assets", staging_expected, f"release-{ctx.revision}", staging_receipt)
    let output = fp"{e"GITHUB_OUTPUT"?}"
    output.write(output.read_text()? + f"receipt_sha256={measure.sha256_file(receipt_file)?}\n")
  }
}
