##! Install a producer's handoff offline through Buildlib, as a consumer that pins it would.
##! Run with Buildlib's modules on XSH_MODULE_PATH.
use locks
use native_kit
use native_kit_install

type Archive = {sha256: Str, size: Int}
type Descriptor = {schema: Int, identity: native_kit.Identity, archive: Archive, manifest_sha256: Str}

proc main(...args: List[Str]) {
  guard args.len() == 4 else { fail "expected HANDOFF DESCRIPTOR_SHA256 WORK RECEIPT" }
  let handoff = fp"{args[0]}".resolve()?
  let descriptor = handoff / "descriptor.json"
  guard hash.sha256(descriptor)?.hex() == args[1] else { fail "the handoff is not the one the producer described" }
  let found = json.read(descriptor)?.require(Descriptor)?
  let work = fp"{args[2]}"
  let archives = work / "archives"
  archives.mkdir()
  fs.install(handoff / "runtime-kit.tar.xz", archives / found.archive.sha256, 0o444, overwrite: false)
  let archive = locks.Input(name: "runtime-kit.tar.xz", version: found.identity.runtime_revision, sha256: found.archive.sha256,
                            urls: ["https://github.com/laputa-systems/xsh"], size: found.archive.size, role: "native-kit",
                            target: found.identity.target, license: null, purpose: null, extra: {})
  let pin = native_kit.Pin(schema: found.schema, identity: found.identity, archive:, manifest_sha256: found.manifest_sha256)
  let installed = native_kit_install.acquire_installed(pin, found.identity, archives, work / "installed", offline: true)?
  guard installed.acquisition == "hit" and installed.installation == "publish" else {
    fail "the kit was not installed fresh from the handoff"
  }
  fp"{args[3]}".write(json.encode({...installed, path: installed.path.display()}, pretty: true)? + "\n")
}
