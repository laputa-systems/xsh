##! Independent host-side qualification of the canonical prebuilt-kit ratchets.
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

type ReceiptBudget = {entries: Int, files: Int, bytes: Int}

proc regular_receipts(source: Path, destination: Path, depth: Int, initial: ReceiptBudget) -> Result[ReceiptBudget, Error] {
  guard depth <= 24 and source.resolve()? == source and fs.stat(source, follow_symlinks: false)?.kind == "dir" and
    destination.resolve()? == destination and fs.stat(destination, follow_symlinks: false)?.kind == "dir" else {
    fail "receipt traversal is not a bounded canonical directory"
  }
  var budget = initial
  for child in fs.children(source)? {
    let stat = fs.stat(child.path, follow_symlinks: false)?
    budget = {...budget, entries: budget.entries + 1}
    guard budget.entries <= 65536 else { fail "qualification receipt inventory exceeds 65536 entries" }
    let receipt_like = ([".json", ".log", ".txt", ".stderr", ".stdout", ".jsonl", ".trace"] |> any child.name.ends_with(.)) or child.name in ["stdout", "stderr", "cleanup", "hooks", "resumed"]
    if stat.kind == "dir" {
      let next = fp"{destination}/{child.name}"
      mkdir_private(next)
      budget = regular_receipts(child.path, next, depth + 1, budget)?
    } else if receipt_like {
      guard stat.kind == "file" else { fail "qualification receipt is not a regular file" }
      guard child.path.resolve()? == child.path and stat.size >= 0 and stat.size <= 16777216 and
        budget.bytes + stat.size <= 134217728 else { fail "qualification receipt exceeds bounded copy cap" }
      let next = fp"{destination}/{child.name}"
      guard !next.exists(follow_symlinks: false) else { fail "qualification receipt destination already exists" }
      let digest = measure.sha256_file(child.path)?
      child.path.copy(to: next)
      guard fs.stat(next, follow_symlinks: false)?.kind == "file" and next.resolve()? == next and fs.stat(next)?.size == stat.size and
        measure.sha256_file(next)? == digest and measure.sha256_file(child.path)? == digest else {
        fail "qualification raw receipt changed during copy"
      }
      budget = {...budget, files: budget.files + 1, bytes: budget.bytes + stat.size}
    }
  }
  budget
}

proc preserve(ctx: transport_host.Context, qualification: Path, owner: Str) {
  # Reclaim only the dedicated, newly created output directory, then copy bounded receipts (not executables).
  let _ = transport_host.checked(["sudo", "chown", "-R", owner, qualification.display()])?
  let destination = fp"{ctx.receipts}/qualification"
  mkdir_private(destination)
  let budget = regular_receipts(qualification, destination, 0, ReceiptBudget(entries: 0, files: 0, bytes: 0))?
  measure.write_json(fp"{ctx.receipts}/receipt-copy-inventory.json", budget)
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

proc main() {
  let ctx = transport_host.verify()?
  let start = fp"{ctx.receipts}/acquisition-start.txt".read_text()?.trim()
  let end = fp"{ctx.receipts}/acquisition-end.txt".read_text()?.trim()
  guard rx"^[1-9][0-9]{0,18}$".matches(start) and rx"^[1-9][0-9]{0,18}$".matches(end) and (end as Int) >= (start as Int) else {
    fail "same-run artifact transfer timestamp receipt invalid"
  }
  fp"{ctx.receipts}/separate-artifact-transfer.txt".write(f"run_id={ctx.run_id}\nrun_attempt={ctx.run_attempt}\nrevision={ctx.revision}\nartifact={ctx.artifact}\nstart_ns={start}\nend_ns={end}\nwall_ns={(end as Int) - (start as Int)}\n")
  let installer = install_bootstrap(ctx)?
  let inventory = fp"{ctx.inputs}/real-xsh.json"
  let inventory_lock = fp"{ctx.source}/dev/ci-native-lex-sources.lock.json"
  let preload = transport_host.checked([fp"{ctx.inputs}/xsh".display(), fp"{ctx.driver}/fetch-inventory.xsh".display(), "--", inventory_lock.display(), inventory.display()],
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
    @bound(fp"{ctx.driver}/install-kit.xsh", "/install-kit.xsh"),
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
  measure.write_json(fp"{ctx.receipts}/acquisition.json", {route: "same-run-a3f30492-artifact-offline-cache", archive_download_timing: "separate-artifact-transfer.txt", seed_ns, install_ns: installed_run.wall_ns})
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
  guard result.status == 0 else { fail "canonical ratchets failed; preserving receipts" }
  let timing = transport_host.checked(["sudo", "cat", fp"{qualification}/ratchets-timing.json".display()])?
  let report = json.decode(timing.stdout as Str)?.require(TimingReceipt)?
  guard report.route == "prebuilt-kit" and report.revision == ctx.revision and report.runtime_revision == ctx.revision and report.target == ctx.target and
    report.kit.require_proof and report.kit.manifest_sha256 == ctx.manifest_sha256 and report.kit.toolchain_envelope == ctx.envelope and
    report.kit.translator_sha256 == ctx.translator and report.cold.lower_speed >= 2.0 and report.warm.lower_speed >= 2.0 else {
    fail "canonical ratchets receipt did not meet the actual proof and twofold lower-bound gates"
  }
  transport_host.clean_source(ctx)
}
