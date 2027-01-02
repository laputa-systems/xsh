##! Verify the exact archived a3f30492 native kit transport without executing any member.
use performance.measure

const TARGET = "x86_64-unknown-linux-musl"
const TRANSPORT = "c15befa75a744f5b6f6e3b48de2b0691a8894096"
const MEMBERS = ["descriptor.json", "envelope.sha256", "envelope.txt", "manifest.json", "pack.txt", "runtime-kit.tar.xz"]
const ARCHIVE_ZIP = "12e58fc58f09948428e222341d5fca4661909347cea7abf10b1338c3679945c4"
const PRODUCER_ZIP = "236e5484f937155a9c86633476c10407482dc082e7386130af79f499b8025ac4"
const PRODUCER_MEMBERS = ["bootstrap-version.txt", "capture-rustc", "generated-build.stderr", "generated-build.stdout", "generated-rustc.txt", "image-index.json", "image-manifest.json", "kit-manifest.json", "probe-dispatch.stderr", "probe-dispatch.stdout", "probe-interpreted.stderr", "probe-interpreted.stdout", "probe-native.stderr", "probe-native.stdout", "probe-package.stderr", "probe-package.stdout", "producer-pins.txt", "producer.log", "runtime-build.stderr", "runtime-build.stdout", "selected.json", "stage.stderr", "stage.stdout"]

## The immutable producer and consumer paths and independently checked identities.
export type Context = {
  revision: Str, installer_revision: Str, host: Path, source: Path, transport_buildlib: Path,
  installer_buildlib: Path, driver: Path, artifact: Str, archive_sha256: Str, archive_size: Int,
  manifest_sha256: Str, envelope: Str, translator: Str, descriptor_sha256: Str,
  inputs: Path, handoff: Path, receipts: Path, archive: Path, manifest: Path, descriptor: Path,
  target: Str, run_id: Str, run_attempt: Str, caller_revision: Str,
}

type Identity = {runtime_revision: Str, target: Str, profile: Str, toolchain_envelope: Str, translator_sha256: Str}
type Member = {name: Str, sha256: Str}
type Manifest = {source_revision: Str, target: Str, profile: Str, envelope: Str, members: List[Member]}
type Archive = {sha256: Str, size: Int}
type Descriptor = {schema: Int, identity: Identity, archive: Archive, manifest_sha256: Str}

## Launch a legitimate executable with exact arguments, without shell evaluation.
export proc launch(argv: List[Str], cwd = p".", overlay: Map[Str] = {}, timeout = 900s) -> Result[measure.Launch, Error] {
  tempdir scratch at p"/tmp/native-kit-qualification" {
    measure.launch(argv, cwd, overlay, [], timeout, scratch)?
  }
}

## Run a command which must succeed.
export proc checked(argv: List[Str], cwd = p".", overlay: Map[Str] = {}, timeout = 900s) -> Result[measure.Launch, Error] {
  let result = launch(argv, cwd, overlay, timeout)?
  guard result.status == 0 else { fail f"{argv[0]} exited {result.status}: {result.stderr.utf8() ?? "<bytes>"}" }
  result
}

proc value(name: Str) -> Result[Str, Error] {
  let found = env.get(name)?
  guard found != "" else { fail f"missing qualification identity: {name}" }
  found
}

## Require the rootful Docker route before provisioning or executing a consumer.
export proc rootful() -> Result[Unit, Error] {
  let inspection = checked(["docker", "info", "--format", "{{json .SecurityOptions}}"])?
  let options = json.decode(inspection.stdout as Str)?.require(List[Str])?
  guard options |> all !("name=rootless" in .) else { fail "rootless Docker is not supported by this qualification" }
  Ok(())
}

proc checkout(path: Path, revision: Str, clean: Bool) {
  let head = checked(["git", "-C", path.display(), "rev-parse", "HEAD"])?
  guard head.stdout == bytes.from_text(revision + "\n") else { fail f"wrong checked-out revision: {path}" }
  if clean {
    let status = checked(["git", "-C", path.display(), "status", "--porcelain", "--untracked-files=all"])?
    guard status.stdout.is_empty() else { fail f"dirty checked-out revision: {path}" }
  }
  Ok(())
}

## Require exact clean source identity after qualification.
export proc clean_source(ctx: Context) -> Result[Unit, Error] {
  checkout(ctx.source, ctx.revision, true)
}

proc regular(file: Path) {
  guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file else {
    fail f"handoff member is not a regular canonical file: {file}"
  }
  Ok(())
}


proc exact_zip(root: Path, digest: Str, size: Int, expected: List[Str]) -> Result[Path, Error] {
  guard root.resolve()? == root and fs.stat(root, follow_symlinks: false)?.kind == "dir" else { fail "invalid downloaded ZIP directory" }
  let entries = fs.children(root)? |> collect
  guard entries.len() == 1 else { fail "unexpected downloaded ZIP inventory" }
  let zip = entries[0].path
  regular(zip)
  guard fs.stat(zip)?.size == size and measure.sha256_file(zip)? == digest else { fail "archived outer ZIP identity mismatch" }
  let names = checked(["unzip", "-Z1", zip.display()])?.stdout.utf8()?.lines() |> sort
  guard names == expected else { fail "unexpected archived ZIP member names" }
  let info = checked(["unzip", "-Z", "-l", zip.display()])?.stdout.utf8()?.lines()
  let members = info |> where rx"^[-dlcbps][rwxstST-]{9} ".matches(.) |> collect
  guard members.len() == expected.len() and (members |> all .starts_with("-")) else { fail "nonregular archived ZIP member" }
  let _ = checked(["unzip", "-tq", zip.display()])?
  zip
}

proc extract_archived(host: Path, expected_pins: Str, manifest: Str, envelope: Str) {
  let kit = exact_zip(fp"{host}/raw-kit", ARCHIVE_ZIP, 111907125, MEMBERS)?
  let producer = exact_zip(fp"{host}/raw-producer", PRODUCER_ZIP, 99441, PRODUCER_MEMBERS)?
  let handoff = fp"{host}/handoff"
  let receipts = fp"{host}/receipts"
  guard handoff.resolve()? == handoff and fs.stat(handoff, follow_symlinks: false)?.kind == "dir" and (fs.children(handoff)? |> collect).is_empty() else { fail "expected canonical empty handoff" }
  let pins = checked(["unzip", "-p", producer.display(), "producer-pins.txt"])?
  guard pins.stderr.is_empty() and pins.stdout as Str == expected_pins else { fail "producer receipt differs from independently pinned output identity" }
  let old_manifest = checked(["unzip", "-p", producer.display(), "kit-manifest.json"])?
  guard old_manifest.stderr.is_empty() and old_manifest.stdout.sha256().hex() == manifest else { fail "producer receipt manifest identity differs" }
  let index = checked(["unzip", "-p", producer.display(), "image-index.json"])?
  let platform = checked(["unzip", "-p", producer.display(), "image-manifest.json"])?
  guard index.stderr.is_empty() and platform.stderr.is_empty() and
    index.stdout.sha256().hex() == "b95d844cc19c1534c80a0ee1908537fca29b9f972cf1dce8d36491669491d80f" and
    platform.stdout.sha256().hex() == "f06533e6ddd73826ee85c0aa19eee72bbebd63284a70bc22c5e2428c0b79f497" else { fail "producer OCI receipts differ" }
  let _ = checked(["unzip", "-qn", kit.display(), "-d", handoff.display()])?
  for name in MEMBERS { regular(fp"{handoff}/{name}") }
  guard fp"{handoff}/manifest.json".read_bytes()? == old_manifest.stdout and fp"{handoff}/envelope.sha256".read_text()? == envelope + "\n" else { fail "producer receipt and handoff member mismatch" }
  fp"{receipts}/producer-pins.txt".write(pins.stdout)
  fp"{receipts}/producer-manifest.json".write(old_manifest.stdout)
  fp"{receipts}/producer-image-index.json".write(index.stdout)
  fp"{receipts}/producer-image-manifest.json".write(platform.stdout)
  let start_text = fp"{receipts}/acquisition-start.txt".read_text()?.trim()
  let end_text = fp"{receipts}/acquisition-end.txt".read_text()?.trim()
  guard rx"^[1-9][0-9]{0,18}$".matches(start_text) and rx"^[1-9][0-9]{0,18}$".matches(end_text) else {
    fail "invalid separate artifact transfer wall markers"
  }
  let start = start_text as Int
  let end = end_text as Int
  guard end >= start else { fail "invalid separate artifact transfer wall markers" }
  fp"{receipts}/separate-artifact-transfer.txt".write(f"producer_run_id=53237647806\nproducer_run_attempt=1\narchive_artifact_id=18441308083\narchive_zip_sha256={ARCHIVE_ZIP}\narchive_zip_size=111907125\nproducer_receipt_artifact_id=18442400342\nproducer_receipt_zip_sha256={PRODUCER_ZIP}\nproducer_receipt_zip_size=99441\nstart_ns={start}\nend_ns={end}\ncombined_action_transfer_wall_ns={end - start}\n")
}

## Verify all producer output identities and bind the exact typed offline installer input.
export proc verify() -> Result[Context, Error] {
  let revision = value("KIT_REVISION")?
  let installer_revision = value("INSTALLER_REVISION")?
  let host = fp"{value("KIT_HOST")?}".resolve()?
  let source = fp"{value("KIT_SOURCE")?}".resolve()?
  let transport_buildlib = fp"{value("KIT_BUILDLIB")?}".resolve()?
  let installer_buildlib = fp"{value("INSTALLER_BUILDLIB")?}".resolve()?
  let driver = fp"{value("QUAL_DRIVER")?}".resolve()?
  let artifact = value("KIT_ARTIFACT")?
  let archive_sha256 = value("KIT_SHA")?
  let archive_size_text = value("KIT_SIZE")?
  let manifest_sha256 = value("KIT_MANIFEST_SHA")?
  let envelope = value("KIT_ENVELOPE")?
  let translator = value("KIT_TRANSLATOR_SHA")?
  let descriptor_sha256 = value("KIT_DESCRIPTOR_SHA")?
  let producer_revision = value("KIT_PRODUCER_REVISION")?
  let run_id = "53237647806"
  let run_attempt = "1"
  let caller_revision = value("GITHUB_SHA")?
  guard [revision, installer_revision, caller_revision] |> all rx"^[a-f0-9]{40}$".matches(.) else { fail "invalid revision identity" }
  guard [archive_sha256, manifest_sha256, envelope, translator, descriptor_sha256] |> all rx"^[a-f0-9]{64}$".matches(.) else { fail "invalid digest identity" }
  guard [archive_size_text, run_id, run_attempt] |> all rx"^[1-9][0-9]*$".matches(.) else { fail "invalid artifact size or run identity" }
  let archive_size = archive_size_text as Int
  guard producer_revision == revision and artifact == f"xsh-native-kit-{revision}-{TARGET}-verification-{run_id}-{run_attempt}" else {
    fail "wrong producer revision or archived artifact identity"
  }
  guard revision == "a3f304922c65d80d4e13558b65ea1d45eafe095e" and installer_revision == "e0bbbd71e5cd40cd2f9ae8e6d2f4e126bd73233e" else { fail "wrong exact a3f30492 consumer pins" }
  rootful()
  checkout(driver.parent().parent(), caller_revision, true)
  checkout(source, revision, true)
  checkout(transport_buildlib, TRANSPORT, true)
  checkout(installer_buildlib, installer_revision, true)
  let inputs = fp"{host}/inputs"
  let handoff = fp"{host}/handoff"
  let receipts = fp"{host}/receipts"
  let expected_pins = f"runtime_revision={revision}\ntranslator_sha256={translator}\nproducer_descriptor_sha256={descriptor_sha256}\narchive_sha256={archive_sha256}\narchive_size={archive_size}\nmanifest_sha256={manifest_sha256}\nenvelope_sha256={envelope}\n"
  extract_archived(host, expected_pins, manifest_sha256, envelope)
  let archive = fp"{handoff}/runtime-kit.tar.xz"
  let manifest = fp"{handoff}/manifest.json"
  let descriptor = fp"{handoff}/descriptor.json"
  guard fs.stat(handoff, follow_symlinks: false)?.kind == "dir" and handoff.resolve()? == handoff else { fail "invalid handoff directory" }
  let entries = fs.children(handoff)? |> map .name |> sort |> collect
  guard entries == MEMBERS else { fail "unexpected handoff inventory" }
  for name in MEMBERS { regular(fp"{handoff}/{name}") }
  guard measure.sha256_file(archive)? == archive_sha256 and fs.stat(archive)?.size == archive_size and
    measure.sha256_file(manifest)? == manifest_sha256 and measure.sha256_file(descriptor)? == descriptor_sha256 else {
    fail "archive, manifest or descriptor identity mismatch"
  }
  let pack = f"archive_sha256={archive_sha256} archive_size={archive_size} manifest_sha256={manifest_sha256}\n"
  guard fp"{handoff}/pack.txt".read_text()? == pack else { fail "producer pack receipt mismatch" }
  guard fp"{inputs}/image".read_text()?.trim() == "oci.17166969.xyz/xsh/test@sha256:f06533e6ddd73826ee85c0aa19eee72bbebd63284a70bc22c5e2428c0b79f497" else { fail "independently provisioned platform image differs" }
  let local_envelope = fp"{inputs}/envelope.txt"
  guard measure.sha256_file(local_envelope)? == envelope and fp"{inputs}/envelope.sha256".read_text()? == envelope + "\n" and
    fp"{handoff}/envelope.sha256".read_text()? == envelope + "\n" and local_envelope.read_bytes()? == fp"{handoff}/envelope.txt".read_bytes()? else {
    fail "producer and independently prepared envelopes differ"
  }
  let actual = json.read(manifest)?.require(Manifest)?
  let translators = actual.members |> where .name == "bin/native-lex" |> collect
  guard actual.source_revision == revision and actual.target == TARGET and actual.profile == "verification" and actual.envelope == envelope and
    translators.len() == 1 and translators[0].sha256 == translator else { fail "manifest runtime identity mismatch" }
  let expected = Identity(runtime_revision: revision, target: TARGET, profile: "verification", toolchain_envelope: envelope, translator_sha256: translator)
  let decoded = json.read(descriptor)?
  let keys = decoded.require(Map[Any])?.keys() |> sort
  guard keys == ["archive", "identity", "manifest_sha256", "schema"] and decoded.require(Descriptor)? ==
    Descriptor(schema: 1, identity: expected, archive: Archive(archive_sha256, archive_size), manifest_sha256:) else {
    fail "producer descriptor identity mismatch"
  }
  # Exact nested object key checks: typed record admission permits additional fields.
  let map = decoded.require(Map[Any])?
  guard (map["identity"].require(Map[Any])?.keys() |> sort) ==
    ["profile", "runtime_revision", "target", "toolchain_envelope", "translator_sha256"] and
    (map["archive"].require(Map[Any])?.keys() |> sort) == ["sha256", "size"] else { fail "unexpected descriptor nested field" }
  let urls: List[Str] = []
  let extra: Map[Any] = {}
  let pin = {schema: 1, identity: expected, manifest_sha256, archive: {
    name: "runtime-kit.tar.xz", version: revision, sha256: archive_sha256, size: archive_size, urls,
    role: "native-kit", target: TARGET, license: null, purpose: null, extra,
  }}
  measure.write_json(fp"{inputs}/expected-identity.json", expected)
  measure.write_json(fp"{inputs}/kit-pin.json", pin)
  for file in [descriptor, manifest, fp"{handoff}/pack.txt", local_envelope, fp"{inputs}/expected-identity.json", fp"{inputs}/kit-pin.json"] {
    file.copy(to: fp"{receipts}/{file.name()}")
  }
  fp"{receipts}/producer-output-identities.txt".write(f"runtime_revision={revision}\nartifact={artifact}\narchive_sha256={archive_sha256}\narchive_size={archive_size}\nmanifest_sha256={manifest_sha256}\nenvelope_sha256={envelope}\ntranslator_sha256={translator}\ndescriptor_sha256={descriptor_sha256}\ncaller_revision={caller_revision}\nproducer_run_id={run_id}\nproducer_run_attempt={run_attempt}\nconsumer_run_id={value("GITHUB_RUN_ID")?}\nconsumer_run_attempt={value("GITHUB_RUN_ATTEMPT")?}\n")
  Context(revision:, installer_revision:, host:, source:, transport_buildlib:, installer_buildlib:, driver:, artifact:,
    archive_sha256:, archive_size:, manifest_sha256:, envelope:, translator:, descriptor_sha256:, inputs:, handoff:, receipts:,
    archive:, manifest:, descriptor:, target: TARGET, run_id:, run_attempt:, caller_revision:)
}
