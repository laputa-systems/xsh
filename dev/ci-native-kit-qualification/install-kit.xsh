##! Installs the exact independently pinned native-kit archive offline.
use native_kit
use native_kit_install

proc main(...args: List[Str]) {
  guard args.len() == 4 else { fail "expected PIN EXPECTED ARCHIVE_CACHE INSTALLED_CACHE" }
  let pin = json.read(fp"{args[0]}")?.require(native_kit.Pin)?
  let expected = json.read(fp"{args[1]}")?.require(native_kit.Identity)?
  let archive = fp"{args[2]}".resolve()?
  let installed = fp"{args[3]}".resolve()?
  let result = native_kit_install.acquire_installed(pin, expected, archive, installed, offline: true)?
  guard result.acquisition == "hit" and result.installation == "publish" else {
    fail "fresh offline install did not publish the pinned package"
  }
  print json.encode({path: result.path.display(), identity: result.identity, archive_sha256: result.archive_sha256, manifest_sha256: result.manifest_sha256, acquisition: result.acquisition, installation: result.installation})?
}
