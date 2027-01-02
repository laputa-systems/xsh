##! Compiles this checkout's `dev/ratchets.xsh` with a native kit, for a release. It runs offline in the kit's own
##! toolchain image and builds nothing else. The receipt names every source in the program, so that a caller can tell
##! whether the program still judges the ratchets it has.
use native_kit

const PROGRAM = "dev/ratchets.xsh"

type Identity = {runtime_revision: Str, target: Str, profile: Str, toolchain_envelope: Str, translator_sha256: Str}
type Archive = {sha256: Str, size: Int}
type Descriptor = {schema: Int, identity: Identity, archive: Archive, manifest_sha256: Str}
type Source = {name: Str, sha256: Str}

# The translator stores a name and a text for every source, each behind its length in eight bytes, lowest first.
proc packaged_sources(bundle: Bytes, root: Path) -> Result[List[Source], Error] {
  var position = 0
  let texts: List[Bytes] = collect {
    while position < bundle.len() {
      let start = position + 8
      let end = start + bytes.unpack_le(bundle, 8, position)?
      guard start <= end and end <= bundle.len() else { fail "the source bundle is cut off" }
      yield bundle[start..end]
      position = end
    }
  }
  guard ! texts.is_empty() and texts.len() % 2 == 0 else { fail "the source bundle has no text for its last name" }
  collect {
    for index in range(texts.len() / 2) {
      let path = fp"{texts[index * 2] as Str}"
      let text = texts[index * 2 + 1]
      guard path.starts_with(root) and path.read_bytes()? == text else { fail f"{path} is not a source of this checkout" }
      yield {name: path.relative_to(root).display(), sha256: text.sha256().hex()}
    }
  }
}

proc main(...args: List[Str]) {
  guard args.len() == 5 else { fail "expected KIT DESCRIPTOR DESCRIPTOR_SHA256 ROOT OUT" }
  let descriptor = fp"{args[1]}"
  guard hash.sha256(descriptor)?.hex() == args[2] else { fail "the kit is not the one the producer described" }
  let found = json.read(descriptor)?.require(Descriptor)?
  let kit = fp"{args[0]}".resolve()?
  let root = fp"{args[3]}".resolve()?
  let out = fp"{args[4]}".resolve()?
  let pin = native_kit.Pin(
    runtime_revision: found.identity.runtime_revision,
    target: found.identity.target,
    profile: found.identity.profile,
    manifest_sha256: found.manifest_sha256,
    toolchain_envelope: found.identity.toolchain_envelope,
    translator_sha256: found.identity.translator_sha256,
  )
  let work = fs.tempdir()?
  let build = work.host_path()?
  let result = native_kit.compile(kit, pin, root / PROGRAM, build, out / f"ratchets-{pin.target}")?
  fs.install(result.built, result.output, 0o755, overwrite: false)
  guard hash.sha256(result.output)?.hex() == result.output_sha256 else { fail "the published program differs from the built one" }
  let sources = packaged_sources((build / "package/sources").read_bytes()?, root)?
  let receipt = {
    program: PROGRAM,
    sources: sources,
    runtime_revision: pin.runtime_revision,
    asset: {name: result.output.name(), sha256: result.output_sha256, size: result.output_size},
  }
  fp"{result.output}.json".write(json.encode(receipt, pretty: true)? + "\n")
  print json.encode(receipt)?
}
