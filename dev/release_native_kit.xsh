##! Stage the native-kit assets of a release from a producer's handoff and its offline installation.
use native_kit_release as kits

type Archive = {sha256: Str, size: Int}
type Descriptor = {schema: Int, identity: kits.Identity, archive: Archive, manifest_sha256: Str}
type Receipt = {path: Str, identity: kits.Identity, archive_sha256: Str, manifest_sha256: Str, acquisition: Str, installation: Str}

proc main(...args: List[Str]) {
  guard args.len() == 5 else { fail "expected HANDOFF DESCRIPTOR_SHA256 TAG INSTALLED_RECEIPT DESTINATION" }
  let handoff = fp"{args[0]}".resolve()?
  # The producer's job output pins the descriptor, and the descriptor pins every other file.
  let descriptor = handoff / "descriptor.json"
  guard hash.sha256(descriptor)?.hex() == args[1] else { fail "the handoff is not the one the producer described" }
  let found = json.read(descriptor)?.require(Descriptor)?
  let expected = kits.Expected(identity: found.identity, archive_sha256: found.archive.sha256, archive_size: found.archive.size,
                               manifest_sha256: found.manifest_sha256, producer_descriptor_sha256: args[1])
  let receipt = json.read(fp"{args[3]}")?.require(Receipt)?
  let installed = kits.Installed(path: fp"{receipt.path}", identity: receipt.identity, archive_sha256: receipt.archive_sha256,
                                 manifest_sha256: receipt.manifest_sha256, acquisition: receipt.acquisition,
                                 installation: receipt.installation)
  let destination = fp"{args[4]}"
  let staged = kits.stage(handoff, destination.parent().resolve()? / destination.name(), expected, args[2], installed)?
  kits.verify_staged(destination.resolve()?, expected, args[2], staged)
  print json.encode(staged)?
}
