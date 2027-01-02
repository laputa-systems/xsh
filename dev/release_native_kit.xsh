##! Reverify the independently qualified native-kit bundle immediately before
##! the existing release publisher. This driver does not publish a release.
use native_kit_release as kits
use native_kit_release_publish as publish

proc value(name: Str) -> Result[Str, Error] {
  let found = env.get(name)?
  guard found != "" else { fail f"missing release native-kit output: {name}" }
  found
}

proc main(...args: List[Str]) {
  guard args.len() == 3 else { fail "expected STAGED_ASSETS STAGED_RECEIPT DIST" }
  let revision = value("RELEASE_SHA")?
  let tag = value("RELEASE_TAG")?
  guard rx"^[0-9a-f]{40}$".matches(revision) and tag == f"release-{revision}" and
    value("KIT_PRODUCER_REVISION")? == revision else { fail "native-kit release revision mismatch" }
  let size = value("KIT_SIZE")?
  let receipt_sha = value("KIT_STAGE_RECEIPT_SHA")?
  guard rx"^[1-9][0-9]*$".matches(size) and rx"^[0-9a-f]{64}$".matches(receipt_sha) else { fail "invalid native-kit release size or receipt digest" }
  let expected = kits.Expected(identity: kits.Identity(runtime_revision: revision, target: "x86_64-unknown-linux-musl",
    profile: "verification", toolchain_envelope: value("KIT_ENVELOPE")?, translator_sha256: value("KIT_TRANSLATOR_SHA")?),
    archive_sha256: value("KIT_SHA")?, archive_size: size as Int, manifest_sha256: value("KIT_MANIFEST_SHA")?,
    producer_descriptor_sha256: value("KIT_DESCRIPTOR_SHA")?)
  let receipt_file = fp"{args[1]}"
  guard fs.stat(receipt_file, follow_symlinks: false)?.kind == "file" and receipt_file.resolve()? == receipt_file and
    hash.sha256(receipt_file)?.hex() == receipt_sha else { fail "native-kit transported staging receipt digest mismatch" }
  let receipt = json.read(receipt_file)?.require(kits.Staged)?
  publish.append_verified(fp"{args[0]}", fp"{args[2]}", expected, tag, receipt)
  print "verified and appended exactly five release native-kit assets; ordinary checksum inventory unchanged"
}
