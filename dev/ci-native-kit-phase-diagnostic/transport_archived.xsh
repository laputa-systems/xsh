##! Verify an independently pinned, archived D3 native kit transport without executing any member.
use performance.measure

const TARGET = "x86_64-unknown-linux-musl"
const TRANSPORT = "c15befa75a744f5b6f6e3b48de2b0691a8894096"
const MEMBERS = ["descriptor.json", "envelope.sha256", "envelope.txt", "manifest.json", "pack.txt", "runtime-kit.tar.xz"]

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
  let run_id = "52835420499"
  let run_attempt = "1"
  let caller_revision = value("DIAGNOSTIC_DRIVER_REVISION")?
  guard revision == "a33a531857184e5e3ac04e9ef1650baba72bf920" and installer_revision == "c15fe0ec5c933e6bb6af0c03b110bbe3c1a557c8" else {
    fail "archived diagnostic requires exact C3 and installer"
  }
  guard [revision, installer_revision, caller_revision] |> all rx"^[a-f0-9]{40}$".matches(.) else { fail "invalid revision identity" }
  guard [archive_sha256, manifest_sha256, envelope, translator, descriptor_sha256] |> all rx"^[a-f0-9]{64}$".matches(.) else { fail "invalid digest identity" }
  guard [archive_size_text, run_id, run_attempt] |> all rx"^[1-9][0-9]*$".matches(.) else { fail "invalid artifact size or run identity" }
  let archive_size = archive_size_text as Int
  guard producer_revision == revision and artifact == f"xsh-native-kit-{revision}-{TARGET}-verification-{run_id}-{run_attempt}" else {
    fail "wrong producer revision or archived D3 artifact identity"
  }
  rootful()
  checkout(driver.parent().parent(), caller_revision, true)
  checkout(source, revision, true)
  checkout(transport_buildlib, TRANSPORT, false)
  checkout(installer_buildlib, installer_revision, true)
  let inputs = fp"{host}/inputs"
  let handoff = fp"{host}/handoff"
  let receipts = fp"{host}/receipts"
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
  fp"{receipts}/producer-output-identities.txt".write(f"runtime_revision={revision}\nartifact={artifact}\narchive_sha256={archive_sha256}\narchive_size={archive_size}\nmanifest_sha256={manifest_sha256}\nenvelope_sha256={envelope}\ntranslator_sha256={translator}\ndescriptor_sha256={descriptor_sha256}\ndiagnostic_driver_revision={caller_revision}\nproducer_caller_revision=0aaad8450b7d2800e9bfe064015b8d00c61fcfe6\nproducer_run_id={run_id}\nproducer_run_attempt={run_attempt}\ndiagnostic_run_id={value("GITHUB_RUN_ID")?}\n")
  Context(revision:, installer_revision:, host:, source:, transport_buildlib:, installer_buildlib:, driver:, artifact:,
    archive_sha256:, archive_size:, manifest_sha256:, envelope:, translator:, descriptor_sha256:, inputs:, handoff:, receipts:,
    archive:, manifest:, descriptor:, target: TARGET, run_id:, run_attempt:, caller_revision:)
}
