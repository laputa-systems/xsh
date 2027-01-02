##! Qualify the isolated release staging helper against a real installed kit.
## This script has no release credentials or publication capability.
use native_kit_release as kits

type InstalledWire = {
  path: Str, identity: kits.Identity, archive_sha256: Str,
  manifest_sha256: Str, acquisition: Str, installation: Str,
}

proc main(...args: List[Str]) {
  guard args.len() == 6 else {
    fail "expected HANDOFF EXPECTED TAG INSTALLED_RECEIPT WORK RECEIPTS"
  }
  let handoff = fp"{args[0]}".resolve()?
  let expected = json.read(fp"{args[1]}")?.require(kits.Expected)?
  let tag = args[2]
  let wire = json.read(fp"{args[3]}")?.require(InstalledWire)?
  guard wire.acquisition == "hit" and wire.installation == "publish" else {
    fail "the staging proof requires the verified fresh offline kit install"
  }
  let path = fp"{wire.path}"
  guard path == path.resolve()? else { fail "noncanonical installed receipt path" }
  let installed = kits.Installed(path:, identity: wire.identity, archive_sha256: wire.archive_sha256,
                                manifest_sha256: wire.manifest_sha256, acquisition: wire.acquisition,
                                installation: wire.installation)
  let work = fp"{args[4]}".resolve()?
  let receipts = fp"{args[5]}".resolve()?
  let destination = work / "assets"
  let names = kits.asset_names(expected, tag)?
  let receipt = kits.stage(handoff, destination, expected, tag, installed)?
  kits.verify_staged(destination, expected, tag, receipt)
  if let Err(failure) = kits.stage(handoff, destination, expected, tag, installed) {
    guard "must be absent" in failure.message else { fail "unexpected repeat-stage failure" }
  } else {
    fail "repeat stage overwrote the verified output directory"
  }
  kits.verify_staged(destination, expected, tag, receipt)
  fs.install(destination / names.descriptor, receipts / names.descriptor, 0o644, overwrite: false)
  fs.install(destination / names.checksums, receipts / names.checksums, 0o644, overwrite: false)
  guard !(receipts / "staging-receipt.json").exists(follow_symlinks: false) else {
    fail "staging receipt already exists"
  }
  (receipts / "staging-receipt.json").write(json.encode(receipt, pretty: true)? + "\n", mode: 0o644)
  print "native-kit actual staging, no-overwrite and re-verification passed"
}
