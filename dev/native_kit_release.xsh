##! Stage and reverify the additional native-kit release assets without publishing them.
use release

## The independent identity required by a native-kit consumer.
export type Identity = {
  runtime_revision: Str, target: Str, profile: Str,
  toolchain_envelope: Str, translator_sha256: Str,
}

## Values supplied independently by the exact producer and the release owner.
## The producer descriptor digest is not the digest of the final procurement descriptor.
export type Expected = {
  identity: Identity, archive_sha256: Str, archive_size: Int,
  manifest_sha256: Str, producer_descriptor_sha256: Str,
}

## The independently verified Buildlib installed-kit receipt. The caller obtains this from
## native_kit_install.acquire_installed; this module does not extract or execute the kit.
export type Installed = {
  path: Path, identity: Identity, archive_sha256: Str,
  manifest_sha256: Str, acquisition: Str, installation: Str,
}

## The exact asset names for one revision, target and profile.
export type Names = {
  archive: Str, manifest: Str, envelope: Str, descriptor: Str, checksums: Str,
}

## A portable verification receipt for a staged bundle, independent of its directory.
export type Staged = {
  identity: Identity, archive_sha256: Str, archive_size: Int,
  manifest_sha256: Str, descriptor_sha256: Str, checksums_sha256: Str,
}

type Archive = {sha256: Str, size: Int}
type ProducerDescriptor = {schema: Int, identity: Identity, archive: Archive, manifest_sha256: Str}
type Member = {name: Str, size: Int, sha256: Str, mode: Int}
type Manifest = {source_revision: Str, target: Str, profile: Str, envelope: Str, members: List[Member]}
type Input = {
  name: Str, version: Str, sha256: Str, urls: List[Str], size: Int?, role: Str?, target: Str?,
  license: Str?, purpose: Str?, extra: Map[Any],
}
type Pin = {schema: Int, identity: Identity, archive: Input, manifest_sha256: Str}

const REPOSITORY = "laputa-systems/xsh"
const PRODUCER_FILES = ["runtime-kit.tar.xz", "manifest.json", "envelope.txt", "envelope.sha256", "descriptor.json", "pack.txt"]

pure digest(value: Str) -> Bool { rx"^[0-9a-f]{64}$".matches(value) }

proc validate_expected(expected: Expected, tag: Str) -> Result[Unit, Error] {
  let identity = expected.identity
  guard rx"^[0-9a-f]{40}$".matches(identity.runtime_revision) and tag == f"release-{identity.runtime_revision}" else {
    fail "native-kit release tag does not name the expected revision"
  }
  guard identity.target == "x86_64-unknown-linux-musl" and identity.profile == "verification" else {
    fail "unsupported native-kit target or profile"
  }
  guard digest(identity.toolchain_envelope) and digest(identity.translator_sha256) and
    digest(expected.archive_sha256) and digest(expected.manifest_sha256) and digest(expected.producer_descriptor_sha256) and
    expected.archive_size > 0 else {
    fail "invalid native-kit digest or size pin"
  }
  ()
}

## Return the deterministic release names. These are separate from the normal
## Linux/Darwin platform archives and their SHA256SUMS inventory.
export proc asset_names(expected: Expected, tag: Str) -> Result[Names, Error] {
  validate_expected(expected, tag)?
  let stem = f"xsh-native-kit-{tag}-{expected.identity.target}-{expected.identity.profile}"
  Names(archive: f"{stem}.tar.xz", manifest: f"{stem}.manifest.json", envelope: f"{stem}.envelope.txt",
        descriptor: f"{stem}.descriptor.json", checksums: f"{stem}.SHA256SUMS")
}

pure payload_names(names: Names) -> List[Str] {
  [names.archive, names.manifest, names.envelope, names.descriptor] |> sort |> collect()
}

proc regular(root: Path, name: Str) -> Result[Path, Error] {
  let file = root / name
  guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file else {
    fail f"native-kit asset is not a canonical regular file: {name}"
  }
  file
}

proc exact_files(root: Path, names: List[Str]) -> Result[Unit, Error] {
  guard fs.stat(root, follow_symlinks: false)?.kind == "dir" and root.resolve()? == root else {
    fail "native-kit input is not a canonical directory"
  }
  let actual = collect {
    for item in fs.walk(root, gitignore: false, hidden: true)? {
      continue when item.path == root
      yield item.path.strip_prefix(root)?.display()
    }
  }
  guard (actual |> sort |> collect()) == (names |> sort |> collect()) else {
    fail "native-kit asset inventory differs from the expected names"
  }
  for name in names { let _ = regular(root, name)? }
  ()
}

pure keys(fields: Map[Any]) -> List[Str] {
  [entry.key for entry in fields] |> sort |> collect()
}

proc check_descriptor(root: Path, expected: Expected) -> Result[Unit, Error] {
  let path = regular(root, "descriptor.json")?
  guard hash.sha256(path)?.hex() == expected.producer_descriptor_sha256 else {
    fail "native-kit producer descriptor digest mismatch"
  }
  let raw = json.read(path)?.require(Map[Any])?
  guard keys(raw) == ["archive", "identity", "manifest_sha256", "schema"] and
    keys(raw.get("archive")?.require(Map[Any])?) == ["sha256", "size"] and
    keys(raw.get("identity")?.require(Map[Any])?) == ["profile", "runtime_revision", "target", "toolchain_envelope", "translator_sha256"] else {
    fail "native-kit producer descriptor schema mismatch"
  }
  let found = json.read(path)?.require(ProducerDescriptor)?
  guard found.schema == 1 and found.identity == expected.identity and found.archive.sha256 == expected.archive_sha256 and
    found.archive.size == expected.archive_size and found.manifest_sha256 == expected.manifest_sha256 else {
    fail "native-kit producer descriptor does not match independent pins"
  }
  ()
}

proc check_payload(archive: Path, manifest_path: Path, envelope_path: Path, expected: Expected) -> Result[Unit, Error] {
  guard fs.stat(archive, follow_symlinks: false)?.size == expected.archive_size and
    hash.sha256(archive)?.hex() == expected.archive_sha256 else { fail "native-kit archive digest or size mismatch" }
  guard hash.sha256(manifest_path)?.hex() == expected.manifest_sha256 else { fail "native-kit manifest digest mismatch" }
  guard hash.sha256(envelope_path)?.hex() == expected.identity.toolchain_envelope else { fail "native-kit envelope digest mismatch" }
  let manifest = json.read(manifest_path)?.require(Manifest)?
  guard manifest.source_revision == expected.identity.runtime_revision and manifest.target == expected.identity.target and
    manifest.profile == expected.identity.profile and manifest.envelope == expected.identity.toolchain_envelope else {
    fail "native-kit manifest identity mismatch"
  }
  let translator = [row for row in manifest.members if row.name == "bin/native-lex"]
  guard translator.len() == 1 and translator[0].size > 0 and translator[0].mode == 0o755 and
    translator[0].sha256 == expected.identity.translator_sha256 else { fail "native-kit translator identity mismatch" }
  ()
}

proc check_installed(installed: Installed, expected: Expected) -> Result[Unit, Error] {
  guard installed.identity == expected.identity and installed.archive_sha256 == expected.archive_sha256 and
    installed.manifest_sha256 == expected.manifest_sha256 and installed.acquisition in ["hit", "ensure"] and
    installed.installation in ["hit", "publish"] else {
    fail "native-kit installed receipt does not match the independent pins"
  }
  guard fs.stat(installed.path, follow_symlinks: false)?.kind == "dir" and installed.path.resolve()? == installed.path else {
    fail "native-kit installed receipt does not name a canonical directory"
  }
  ()
}

pure procurement_pin(expected: Expected, tag: Str, names: Names) -> Pin {
  let identity = expected.identity
  let archive = Input(name: names.archive, version: identity.runtime_revision, sha256: expected.archive_sha256,
                      urls: [f"https://github.com/{REPOSITORY}/releases/download/{tag}/{names.archive}"],
                      size: expected.archive_size, role: "native-kit", target: identity.target,
                      license: null, purpose: null, extra: {})
  Pin(schema: 1, identity: identity, archive: archive, manifest_sha256: expected.manifest_sha256)
}

proc descriptor_text(expected: Expected, tag: Str, names: Names) -> Result[Str, Error] {
  json.encode(procurement_pin(expected, tag, names), pretty: true)? + "\n"
}

proc checksum_text(root: Path, names: Names) -> Result[Str, Error] {
  var lines = ""
  for name in payload_names(names) {
    lines += release.checksum_line(regular(root, name)?)?
  }
  lines
}

proc observe(root: Path, expected: Expected, tag: Str, names: Names) -> Result[Staged, Error] {
  let all_names = payload_names(names) + [names.checksums]
  exact_files(root, all_names)?
  for name in all_names {
    guard fs.stat(root / name, follow_symlinks: false)?.mode.bit_and(0o7777) == 0o644 else {
      fail f"native-kit released asset mode mismatch: {name}"
    }
  }
  check_payload(root / names.archive, root / names.manifest, root / names.envelope, expected)?
  let descriptor = root / names.descriptor
  guard descriptor.read_text()? == descriptor_text(expected, tag, names)? else {
    fail "native-kit release descriptor differs from the expected procurement pin"
  }
  let checksum = root / names.checksums
  guard checksum.read_text()? == checksum_text(root, names)? else {
    fail "native-kit release checksum inventory mismatch"
  }
  Staged(identity: expected.identity, archive_sha256: expected.archive_sha256, archive_size: expected.archive_size,
         manifest_sha256: expected.manifest_sha256, descriptor_sha256: hash.sha256(descriptor)?.hex(),
         checksums_sha256: hash.sha256(checksum)?.hex())
}

## Verify a previously staged bundle after transport, using the independent pins and the
## read-only staging job's receipt. This validation never runs a kit or writes any file.
export proc verify_staged(root: Path, expected: Expected, tag: Str, receipt: Staged) -> Result[Unit, Error] {
  let names = asset_names(expected, tag)?
  guard observe(root, expected, tag, names)? == receipt else { fail "native-kit staging receipt mismatch" }
  ()
}

## Prepare only the additional kit assets in an absent directory, after the caller's independent
## installed-kit qualification. The handoff is read-only, trusted staging input. The resulting
## descriptor binds the immutable release URL but is not a substitute for an independently pinned
## identity. The checked archive, manifest, envelope, descriptor and kit-specific checksum
## inventory are published as one fresh directory; an existing destination is never replaced.
export proc stage(handoff: Path, destination: Path, expected: Expected, tag: Str, installed: Installed) -> Result[Staged, Error] {
  let names = asset_names(expected, tag)?
  guard !destination.exists(follow_symlinks: false)? and destination.parent().resolve()? == destination.parent() else {
    fail "native-kit release staging destination must be absent with a canonical parent"
  }
  exact_files(handoff, PRODUCER_FILES)?
  check_descriptor(handoff, expected)?
  check_payload(handoff / "runtime-kit.tar.xz", handoff / "manifest.json", handoff / "envelope.txt", expected)?
  guard (handoff / "envelope.sha256").read_text()? == expected.identity.toolchain_envelope + "\n" and
    (handoff / "pack.txt").read_text()? ==
      f"archive_sha256={expected.archive_sha256} archive_size={expected.archive_size} manifest_sha256={expected.manifest_sha256}\n" else {
    fail "native-kit producer digest receipts mismatch"
  }
  check_installed(installed, expected)?
  let handle = fs.tempdir_in(destination.parent())?
  defer { handle.close()? }
  let tree = handle.host_path()? / "assets"
  tree.mkdir()?
  fs.install(handoff / "runtime-kit.tar.xz", tree / names.archive, 0o644, overwrite: false)?
  fs.install(handoff / "manifest.json", tree / names.manifest, 0o644, overwrite: false)?
  fs.install(handoff / "envelope.txt", tree / names.envelope, 0o644, overwrite: false)?
  (tree / names.descriptor).write(descriptor_text(expected, tag, names)?, mode: 0o644)?
  (tree / names.checksums).write(checksum_text(tree, names)?, mode: 0o644)?
  let receipt = observe(tree, expected, tag, names)?
  tree.rename(to: destination, overwrite: false)?
  receipt
}
