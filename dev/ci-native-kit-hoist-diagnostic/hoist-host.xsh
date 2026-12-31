##! Isolate matched E/F comparisons with archived E and same-run F kits.
use locks
use transport_host
use xts_receipt

const E = "f5a2e1b10f15a58845632736508a6f1073f5f37b"
const F = "7324628893434bddf705c6b01e9e0a46f20a256a"
const XLD = "e80578ed35c5f4c978d84aac330cf0df92ef6b08"
const XLD_ENTRY = "22f328611e1f14d4a0733e723795b1f0810bfc3e50cbb80dafe2290a5327a73a"
const PACKAGE_SUPPORT = "4d168ae5280c15b142cd7c2b66ca7e86df1a5ac0"
const E_ZIP = "e6e37f4ccc0ddeb4a9279e675315a49f4b6840812aa704651d9593e60f3668a6"
const E_ARCHIVE = "9d81af1976318ef65036b0390c858999b2d3a08c0eb908f4ab5a0ba8f7bc1bec"
const E_MANIFEST = "86c4b0b379b9d624b89effd72ed990a72b63db7dfe5a89bee0592ab3ea4ea655"
const E_ENVELOPE = "7e05e644834f6981d46df2b238f0235a3dce164cf18856b952abbc79cdb52e7e"
const E_TRANSLATOR = "a36ec7fa03e9d62a5b5b49bb63cde571298c029f7950b7ff0b332146bf3bab32"
const E_DESCRIPTOR = "ad4c7d5113b3dca0b10b8c961d1aef4a4469396be70abbf1a16ab1cabb53b82f"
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
proc verify_f(source: Path, revision: Str) {
  guard revision == F else { fail "wrong exact F source revision" }
  exact_checkout(source, revision)
  let translated = transport_host.checked(["git", "-C", source.display(), "hash-object", "experiments/native-lex/translate.rs"])?
  let start = transport_host.checked(["git", "-C", source.display(), "hash-object", "experiments/native-lex/start.rs"])?
  let main_blob = transport_host.checked(["git", "-C", source.display(), "hash-object", "experiments/native-lex/main.rs"])?
  guard start.stdout.utf8()?.trim() == "30f4b4fffd4af0a520836ac3d90bc3609462d1ca" and
    main_blob.stdout.utf8()?.trim() == "f4407cb1628e9a399e96dd7d58755be0f37f876c" and
    translated.stdout.utf8()?.trim() == "e96e7a55afee5c311c38b0d22f5b78f3b147f326" else { fail "F source is not the reviewed hoist and inherited package instrumentation" }
}
proc overlay(source: Path, driver: Path, revision: Str) {
  verify_f(source, revision)
  guard file_digest(fp"{source}/dev/native.xsh")? == "bfd06ad68c1a75f49c939bce0a6fccab15dc37153ecb95daf5382437560d25d1" and
    file_digest(fp"{source}/dev/native_kit.xsh")? == "738ccd356a96841c082f6c9d41625c8b77639df64de3e9ca2fa6356ea8385422" and
    !fp"{source}/dev/native_kit_timing.xsh".exists(follow_symlinks: false) else { fail "F builder preimages differ from exact reviewed timing overlay" }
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


type DirectSummary = {workload: Str, hybrid: Bool, observations: List[Any]}
type BuildSummary = {observations: List[Any], proofs: List[Any]}
type XldSummary = {observations: List[Any], witnesses: List[Any]}
type ResultSummary = {gate: Str, e_revision: Str, f_revision: Str, direct: List[DirectSummary], whole_xts: BuildSummary, whole_xld: XldSummary}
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

type ArchivedArchive = {sha256: Str, size: Int}
type ArchivedDescriptor = {schema: Int, identity: xts_receipt.Identity, archive: ArchivedArchive, manifest_sha256: Str}
type ArchivedMember = {name: Str, sha256: Str}
type ArchivedManifest = {source_revision: Str, target: Str, profile: Str, envelope: Str, members: List[ArchivedMember]}
type Archived = {archive: Path, pin: Path, expected: Path}
type Seed = {pin_sha256: Str, plan_sha256: Str}

# Preserve all ordered tool/material rows. The first exact revision row is
# the sole cross-revision difference; each entire envelope is independently pinned.
pure envelope_material(text: Str, revision: Str) -> Result[Str, Error] {
  let rows = text.split("\n")
  let keys = ["image-index", "image", "image-id", "buildlib", "buildlib-tree", "bootstrap", "crabc",
    "forge-tree", "crabc-tree", "tools-lock", "forge-archive", "crabc-lock", "bootstrap-lock"]
  guard rows.len() == 15 and rows[0] == f"revision={revision}" and rows[14] == "" else { fail "invalid whole envelope structure" }
  var index = 1
  for key in keys {
    let prefix = key + "="
    guard rows[index].starts_with(prefix) and rows[index].byte_len() > prefix.byte_len() else { fail "invalid ordered envelope material row" }
    index += 1
  }
  rows[1..].join("\n")
}

proc archived_e(ctx: transport_host.Context) -> Result[Archived, Error] {
  let root = fp"{ctx.host}/raw-e-kit"
  guard root.resolve()? == root and fs.stat(root, follow_symlinks: false)?.kind == "dir" else { fail "invalid raw archived E directory" }
  let entries = fs.children(root)? |> collect
  guard entries.len() == 1 else { fail "unexpected archived E ZIP inventory" }
  let zip = fp"{root}/{entries[0].name}"
  guard zip.resolve()? == zip and fs.stat(zip, follow_symlinks: false)?.kind == "file" and
    fs.stat(zip)?.size == 111328396 and file_digest(zip)? == E_ZIP else { fail "wrong archived E ZIP bytes" }
  let names = transport_host.checked(["unzip", "-Z1", zip.display()])?.stdout.utf8()?.lines() |> sort
  let wanted = ["descriptor.json", "envelope.sha256", "envelope.txt", "manifest.json", "pack.txt", "runtime-kit.tar.xz"]
  guard names == wanted else { fail "unexpected archived E ZIP members" }
  let dir = fp"{ctx.host}/archived-e"
  guard !dir.exists(follow_symlinks: false) else { fail "archived E destination not fresh" }
  dir.mkdir()
  dir.chmod(0o700)
  let _ = transport_host.checked(["unzip", "-qn", zip.display(), "-d", dir.display()])?
  guard (fs.children(dir)? |> map .name |> sort |> collect) == wanted else { fail "unexpected extracted E inventory" }
  for name in wanted {
    let file = fp"{dir}/{name}"
    guard file.resolve()? == file and fs.stat(file, follow_symlinks: false)?.kind == "file" else { fail "invalid archived E regular member" }
  }
  let archive = fp"{dir}/runtime-kit.tar.xz"
  let manifest = fp"{dir}/manifest.json"
  let descriptor = fp"{dir}/descriptor.json"
  guard fs.stat(archive)?.size == 111134932 and file_digest(archive)? == E_ARCHIVE and
    file_digest(manifest)? == E_MANIFEST and file_digest(descriptor)? == E_DESCRIPTOR and
    ctx.envelope != E_ENVELOPE and ctx.revision == F and ctx.target == "x86_64-unknown-linux-musl" else { fail "archived E/F exact identity or common envelope mismatch" }
  guard fp"{dir}/pack.txt".read_text()? == f"archive_sha256={E_ARCHIVE} archive_size=111134932 manifest_sha256={E_MANIFEST}\n" and
    fp"{dir}/envelope.sha256".read_text()? == E_ENVELOPE + "\n" and
    file_digest(fp"{dir}/envelope.txt")? == E_ENVELOPE and file_digest(fp"{ctx.inputs}/envelope.txt")? == ctx.envelope else { fail "archived E producer receipt/envelope changed" }
  let e_material = envelope_material(fp"{dir}/envelope.txt".read_text()?, E)?
  let f_material = envelope_material(fp"{ctx.inputs}/envelope.txt".read_text()?, F)?
  guard e_material == f_material else { fail "archived E and fresh F tool/material envelope rows changed" }
  let material_sha256 = hash.sha256(bytes.from_text(e_material)).hex()
  write_json(fp"{ctx.receipts}/common-envelope.json", {e_envelope_sha256: E_ENVELOPE, f_envelope_sha256: ctx.envelope,
    material_sha256: material_sha256, material_rows: 13})
  let actual = json.read(manifest)?.require(ArchivedManifest)?
  let translators = [item for item in actual.members if item.name == "bin/native-lex"]
  guard actual.source_revision == E and actual.target == ctx.target and actual.profile == "verification" and
    actual.envelope == E_ENVELOPE and translators.len() == 1 and translators[0].sha256 == E_TRANSLATOR else { fail "archived E manifest identity mismatch" }
  let expected = xts_receipt.Identity(runtime_revision: E, target: ctx.target, profile: "verification",
    toolchain_envelope: E_ENVELOPE, translator_sha256: E_TRANSLATOR)
  guard json.read(descriptor)?.require(ArchivedDescriptor)? ==
    ArchivedDescriptor(schema: 1, identity: expected, archive: {sha256: E_ARCHIVE, size: 111134932}, manifest_sha256: E_MANIFEST) else {
    fail "archived E descriptor identity mismatch"
  }
  let expected_file = fp"{dir}/expected-identity.json"
  write_json(expected_file, expected)
  let urls: List[Str] = []
  let extra: Map[Any] = {}
  let pin = fp"{dir}/kit-pin.json"
  write_json(pin, {schema: 1, identity: expected, manifest_sha256: E_MANIFEST, archive: {
    name: "runtime-kit.tar.xz", version: E, sha256: E_ARCHIVE, size: 111134932, urls: urls,
    role: "native-kit", target: ctx.target, license: null, purpose: null, extra: extra,
  }})
  for file in [descriptor, manifest, fp"{dir}/pack.txt", fp"{dir}/envelope.txt", expected_file, pin] {
    fs.install(file, fp"{ctx.receipts}/E-{file.name()}", 0o400, overwrite: false)
  }
  write_json(fp"{ctx.receipts}/archived-E-transport.json", {runtime_revision: E, run_id: "52894468786", run_attempt: "1",
    archive_artifact_id: 18300983371, archive_zip_sha256: E_ZIP, archive_zip_size: 111328396, archive_sha256: E_ARCHIVE,
    archive_size: 111134932, manifest_sha256: E_MANIFEST, envelope_sha256: E_ENVELOPE, descriptor_sha256: E_DESCRIPTOR,
    translator_sha256: E_TRANSLATOR})
  Archived(archive:, pin:, expected: expected_file)
}

proc seed(ctx: transport_host.Context, consumer: Path, label: Str, archive: Path, archive_sha256: Str, archive_size: Int,
    manifest_sha256: Str, input_pin: Path, expected_file: Path) -> Result[Seed, Error] {
  let archive_cache = fp"{consumer}/{label}-archive"
  let installed_cache = fp"{consumer}/{label}-installed"
  for directory in [archive_cache, installed_cache] {
    guard !directory.exists(follow_symlinks: false) else { fail "matched cache not fresh" }
    directory.mkdir()
    directory.chmod(0o700)
  }
  let expected = json.read(expected_file)?.require(xts_receipt.Identity)?
  let seed_start = time.monotonic()?
  let seeded = fp"{archive_cache}/{archive_sha256}"
  fs.install(archive, seeded, 0o400, overwrite: false)
  guard file_digest(seeded)? == archive_sha256 and fs.stat(seeded)?.size == archive_size else { fail "matched cache seed identity mismatch" }
  let seed_ns = time.monotonic()? - seed_start
  let pin = fp"{consumer}/{label}-pin.json"
  fs.install(input_pin, pin, 0o400, overwrite: false)
  let pin_sha256 = file_digest(pin)?
  let plan = fp"{consumer}/{label}-plan.json"
  write_json(plan, {expected: expected, manifest_sha256: manifest_sha256, archive_sha256: archive_sha256, pin_file: f"/consumer/{label}-pin.json", pin_sha256: pin_sha256,
    archive_cache: f"/consumer/{label}-archive", installed_cache: f"/consumer/{label}-installed", offline: true,
    buildlib_checkout: "/consumer-buildlib", buildlib_revision: ctx.installer_revision, xsh_checkout: "/consumer-xsh", xts_revision: T})
  plan.chmod(0o400)
  let plan_sha256 = file_digest(plan)?
  fs.install(expected_file, fp"{consumer}/{label}-expected-identity.json", 0o400, overwrite: false)
  fs.install(pin, fp"{ctx.receipts}/{label}-pin.json", 0o400, overwrite: false)
  fs.install(plan, fp"{ctx.receipts}/{label}-plan.json", 0o400, overwrite: false)
  write_json(fp"{ctx.receipts}/{label}-cache-seed.json", {route: "pinned-artifact-offline-cache",
    archive_download_timing: "not-measured-by-this-receipt", seed_ns: seed_ns})
  Seed(pin_sha256:, plan_sha256:)
}

proc verify_seed(consumer: Path, label: Str, recorded: Seed, archive_sha: Str, manifest_sha: Str) {
  let manifest = fp"{consumer}/{label}-installed/{archive_sha}/manifest.json"
  guard manifest.resolve()? == manifest and fs.stat(manifest, follow_symlinks: false)?.kind == "file" and
    file_digest(manifest)? == manifest_sha and file_digest(fp"{consumer}/{label}-pin.json")? == recorded.pin_sha256 and
    file_digest(fp"{consumer}/{label}-plan.json")? == recorded.plan_sha256 else { fail "matched installed manifest or plan changed" }
}

pure evidence_names() -> List[Str] {
  let pairs = ["aa1", "ab1", "ab2", "aa2", "aa3", "ab3"]
  [
    "hoist-result.json", "E-install-timing.json", "F-install-timing.json",
    @[f"{label}-{kind}.{suffix}" for label in ["E", "F"] for kind in ["install", "xts-ordinary", "xld-ordinary", "xld-refusal"] for suffix in ["stdout", "stderr"]],
    @[f"generator-{label}-{file}-{repeat}.{suffix}" for label in ["E", "F"] for file in ["generated.rs", "generated_inventory.rs", "generated_cases.rs", "generated_cases_hybrid.rs"]
      for repeat in ["first", "repeat"] for suffix in ["stdout", "stderr"]],
    @[f"{workload}-{pair}-{order}.{suffix}" for workload in ["xts-default", "xld-default"] for pair in pairs for order in ["first", "second"]
      for suffix in ["stdout", "stderr", "generated.rs"]],
    @[f"xld-hybrid-parity-{order}.{suffix}" for order in ["first", "second"] for suffix in ["stdout", "stderr", "generated.rs"]],
    @[f"xts-build-{pair}-{ordinal}-{arm}-{kind}.{suffix}" for pair in pairs for ordinal in [1, 2] for arm in ["cold", "rebuild"]
      for kind in ["build", "run"] for suffix in ["stdout", "stderr"]],
    @[f"{label}-{mode}.{suffix}" for label in ["E", "F"] for mode in ["trusted", "full", "oracle"] for suffix in ["stdout", "stderr", "json"]],
    @[f"xld-{label}-checked-failure.{suffix}" for label in ["E", "F"] for suffix in ["stdout", "stderr"]],
    @[f"xld-full-{label}-{kind}.{suffix}" for label in ["E", "F"] for kind in ["build", "run"] for suffix in ["stdout", "stderr"]],
    @[f"xld-{label}-{mode}.{suffix}" for label in ["E", "F"] for mode in ["trusted", "full", "oracle"] for suffix in ["stdout", "stderr", "json"]],
  ]
}

proc main() {
  let ctx = transport_host.verify()?
  verify_f(ctx.source, ctx.revision)
  let driver_revision = e"DIAGNOSTIC_DRIVER_REVISION"?
  guard rx"^[a-f0-9]{40}$".matches(driver_revision) else { fail "invalid matched diagnostic driver pin" }
  exact_checkout(ctx.driver.parent().parent(), driver_revision)
  let support = fp"{e"DIAGNOSTIC_SUPPORT"?}".resolve()?
  exact_checkout(support.parent().parent(), SUPPORT)
  let package_support = fp"{e"DIAGNOSTIC_PACKAGE_SUPPORT"?}".resolve()?
  exact_checkout(package_support.parent().parent(), PACKAGE_SUPPORT)
  let diagnostic = fp"{e"DIAGNOSTIC_SOURCE"?}".resolve()?
  overlay(diagnostic, package_support, ctx.revision)
  let old = archived_e(ctx)?
  guard e"XTS_REVISION"? == T else { fail "unexpected XTS revision pin" }
  let xts = fp"{e"XTS_SOURCE"?}".resolve()?
  let xld = fp"{e"XLD_SOURCE"?}".resolve()?
  exact_checkout(xts, T)
  exact_checkout(xld, XLD)
  acquire_xts(xts, ctx.receipts)
  let entry_sha = file_digest(fp"{xts}/src/xts.xsh")?
  guard entry_sha == "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70" and
    file_digest(fp"{xts}/tools.toml")? == "18467a307f5cf4312422b131d93adb45c1d6472e0a0d675dc0aebfd57e8f7d33" and
    file_digest(fp"{xts}/dev/perf/consumers.baseline.jsonl")? == "c1c3cda7c54501a124061f3b26d10799f771516a1098f9e48e5858a39d80ac51" and
    file_digest(fp"{xld}/src/main.xsh")? == XLD_ENTRY else { fail "matched workloads differ from pinned inputs" }
  let expected = json.read(fp"{ctx.inputs}/expected-identity.json")?.require(xts_receipt.Identity)?
  guard expected.runtime_revision == F and expected.target == ctx.target and expected.profile == "verification" and
    expected.toolchain_envelope == ctx.envelope and expected.translator_sha256 == ctx.translator else { fail "same-run F producer identity changed" }
  write_json(fp"{ctx.receipts}/matched-diagnostic-identity.json", {e_revision: E, f_revision: F,
    diagnostic_driver_revision: driver_revision, support_revision: SUPPORT, package_support_revision: PACKAGE_SUPPORT,
    producer_caller_revision: ctx.caller_revision, run_id: ctx.run_id, run_attempt: ctx.run_attempt, overlay_sha256: overlay_pins,
    xts_revision: T, xts_entry_sha256: entry_sha, xld_revision: XLD, xld_entry_sha256: XLD_ENTRY,
    semantic_reference_run: "52835420499", semantic_reference_stdout_sha256: D3_STDOUT,
    e_diagnostic_run: "52894468786", e_artifact_sha256: "03577aed5d10052b0200e9a1de8b19da45a8a0b935478f153ba495db23214490"})
  let controls_env: Map[Str] = {XSH_MODULE_PATH: f"{xts}:{ctx.driver}:{package_support}:{package_support}/overlay", XSH_PREPARED_CACHE: "off"}
  let controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{ctx.driver}/hoist_match_test.xsh"], cwd: xts, overlay: controls_env)?
  guard controls.stderr.is_empty() else { fail "matched diagnostic controls emitted stderr" }
  fp"{ctx.receipts}/matched-controls.stdout".write(controls.stdout)
  let original_controls = transport_host.checked([f"{xts}/.work/tools/xsh", f"{package_support}/package_diagnostic_test.xsh"], cwd: xts, overlay: controls_env)?
  guard original_controls.stderr.is_empty() else { fail "original package controls emitted stderr" }
  fp"{ctx.receipts}/package-controls.stdout".write(original_controls.stdout)

  let consumer = fp"{ctx.host}/matched-consumer"
  let native_work = fp"{ctx.host}/matched-native-work"
  let xts_tmp = fp"{ctx.host}/matched-xts-tmp"
  for directory in [consumer, native_work, xts_tmp] {
    guard !directory.exists(follow_symlinks: false) else { fail "matched qualification directory already exists" }
    directory.mkdir()
    directory.chmod(0o700)
  }
  let e_seed = seed(ctx, consumer, "E", old.archive, E_ARCHIVE, 111134932, E_MANIFEST, old.pin, old.expected)?
  let f_seed = seed(ctx, consumer, "F", ctx.archive, ctx.archive_sha256, ctx.archive_size, ctx.manifest_sha256,
    fp"{ctx.inputs}/kit-pin.json", fp"{ctx.inputs}/expected-identity.json")?
  let common = fp"{consumer}/common-envelope.json"
  fs.install(fp"{ctx.receipts}/common-envelope.json", common, 0o400, overwrite: false)
  let common_sha = file_digest(common)?
  let image = fp"{ctx.inputs}/image".read_text()?.trim()
  let cargo = fp"{ctx.inputs}/cargo-path".read_text()?.trim()
  let cpu = allowed_cpu()?
  guard image == "oci.17166969.xyz/xsh/test@sha256:f06533e6ddd73826ee85c0aa19eee72bbebd63284a70bc22c5e2428c0b79f497" and
    rx"^/root/\.rustup/toolchains/[^/]+/bin/cargo$".matches(cargo) else { fail "matched container image or Cargo mask differs from E" }
  write_json(fp"{ctx.receipts}/matched-consumer-identity.json", {cpu: cpu, image: image, e_revision: E, f_revision: F,
    buildlib_revision: ctx.installer_revision, e_archive_sha256: E_ARCHIVE, f_archive_sha256: ctx.archive_sha256,
    e_manifest_sha256: E_MANIFEST, f_manifest_sha256: ctx.manifest_sha256,
    e_envelope_sha256: E_ENVELOPE, f_envelope_sha256: ctx.envelope, e_translator_sha256: E_TRANSLATOR, f_translator_sha256: ctx.translator,
    descriptor_sha256: ctx.descriptor_sha256, run_id: ctx.run_id, run_attempt: ctx.run_attempt, caller_revision: ctx.caller_revision})

  fp"{diagnostic}/.work/native".mkdir()
  fp"{xts}/.work/tmp".mkdir()
  let _ = transport_host.checked(["git", "-C", diagnostic.display(), "check-ignore", "-q", ".work/native"])?
  let _ = transport_host.checked(["git", "-C", xts.display(), "check-ignore", "-q", ".work/tmp"])?
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  exact_checkout(xld, XLD)
  let original = owner()?
  let owned = [consumer, native_work, xts_tmp, diagnostic, ctx.installer_buildlib, xts]
  defer { chown(original, owned) }
  chown("0:0", owned)
  let argv = ["docker", "run", "--rm", "--init", "--platform", "linux/amd64", "--user", "0:0", "--cap-drop", "ALL",
    "--security-opt", "no-new-privileges", "--network", "none", "--read-only", "--cpuset-cpus", cpu,
    "--tmpfs", "/tmp:rw,nosuid,nodev,exec,size=8g", "--tmpfs", "/run:rw,nosuid,nodev,size=64m",
    "--mount", mount(fp"{ctx.inputs}/forge", "/opt/forge")?, "--mount", mount(fp"{ctx.inputs}/crabc", "/opt/crabc")?,
    "--mount", mount(fp"{ctx.inputs}/empty-cargo", "/root/.cargo")?, "--mount", mount(fp"{ctx.inputs}/no-cargo", cargo)?,
    "--mount", mount(diagnostic, "/consumer-xsh")?, "--mount", mount(native_work, "/consumer-xsh/.work/native", false)?,
    "--mount", mount(ctx.installer_buildlib, "/consumer-buildlib")?, "--mount", mount(xts, "/consumer-xts")?,
    "--mount", mount(xld, "/consumer-xld")?, "--mount", mount(xts_tmp, "/consumer-xts/.work/tmp", false)?,
    "--mount", mount(consumer, "/consumer", false)?, "--mount", mount(ctx.driver, "/diagnostic")?,
    "--mount", mount(support, "/diagnostic-support")?, "--mount", mount(package_support, "/package-support")?,
    "-e", "LC_ALL=C", "-e", "XSH_PREPARED_CACHE=off", "-e", "XSH_MODULE_PATH=/consumer-xts:/diagnostic:/package-support:/consumer-xsh/dev",
    "-e", "TMPDIR=/consumer-xts/.work/tmp", "-w", "/consumer-xts", image,
    "/consumer-xts/.work/tools/xsh", "/diagnostic/hoist-inner.xsh"]
  let result = transport_host.launch(argv, timeout: 4800s)?
  chown(original, owned)
  fp"{ctx.receipts}/matched-native.stdout".write(result.stdout)
  fp"{ctx.receipts}/matched-native.stderr".write(result.stderr)
  for name in evidence_names() {
    let file = fp"{consumer}/{name}"
    if file.exists(follow_symlinks: false) {
      guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file else { fail "invalid matched diagnostic raw receipt" }
      fs.install(file, fp"{ctx.receipts}/{name}", 0o400, overwrite: false)
    } else {
      guard result.status != 0 else { fail f"missing matched diagnostic receipt {name}" }
    }
  }
  guard result.status == 0 else { fail f"actual matched diagnostic exited {result.status}" }
  let summary = json.read(fp"{consumer}/hoist-result.json")?.require(ResultSummary)?
  guard summary.gate == "ok" and summary.e_revision == E and summary.f_revision == F and summary.direct.len() == 3 and
    summary.direct[0].workload == "xts" and !summary.direct[0].hybrid and summary.direct[0].observations.len() == 12 and
    summary.direct[1].workload == "xld" and !summary.direct[1].hybrid and summary.direct[1].observations.len() == 12 and
    summary.direct[2].workload == "xld" and summary.direct[2].hybrid and summary.direct[2].observations.len() == 2 and
    summary.whole_xts.observations.len() == 24 and summary.whole_xts.proofs.len() == 2 and summary.whole_xld.observations.len() == 2 and summary.whole_xld.witnesses.len() == 2 else {
    fail "invalid matched actual comparison scope"
  }
  guard file_digest(common)? == common_sha else { fail "common envelope comparison receipt changed" }
  verify_seed(consumer, "E", e_seed, E_ARCHIVE, E_MANIFEST)
  verify_seed(consumer, "F", f_seed, ctx.archive_sha256, ctx.manifest_sha256)
  transport_host.clean_source(ctx)
  exact_checkout(xts, T)
  exact_checkout(xld, XLD)
  verify_overlay(diagnostic, ctx.revision)
  exact_checkout(ctx.driver.parent().parent(), driver_revision)
  exact_checkout(support.parent().parent(), SUPPORT)
  exact_checkout(package_support.parent().parent(), PACKAGE_SUPPORT)
  fp"{ctx.receipts}/matched-qualification.txt".write("Same-host E/F diagnostic, exact generated-code parity and complete pinned XLD builds; no release or whole-XLD link throughput claim.\n")
}
