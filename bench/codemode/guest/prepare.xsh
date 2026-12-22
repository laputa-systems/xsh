##! Prepare the immutable files for a local arm64 FX guest. Network access is never needed.

use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.plan

const BUSYBOX = "busybox@sha256:3c6ae8008e2c2eedd141725c30b20d9c36b026eb796688f88205845ef17aa213"
const VM = "3980d97d2f9a62d1b09ba0c9fa49ad821b28afc23270ec981168675568525962"
const KERNEL = "d2c654b11ff8be128a8007e6183663f482b42cff6b7f4a7eec09f677c8f4f60d"
const FX = "05f60730003a92e04241670e38a65198a7461f695a276e514130214d9ffd38ba"

proc verify(file: Path, expected: Str) [fs, error] {
  let found = hash.sha256(file)?.hex()
  guard found == expected else { fail f"unexpected digest for {file}, found {found}" }
}

proc extract(image: Str, root: Path, member: Str, expected: Str) [process, fs, error] {
  let data = run.capture --bytes --timeout=20s docker run --pull=never --network none --rm --read-only --cap-drop ALL --entrypoint /bin/cat $image $member
  guard data.status.ok else { fail f"cannot read {member} from {image}" }
  let dest = fp"{root}{member}"
  dest.write(data.stdout, mode: 0o755)
  verify(dest, expected)
}

guard args.len() == 4 else {
  eprint "expected NEW_DIRECTORY BUILDLIB_VM KERNEL FX"
  exit 2
}
let kit = fp"{args[0]}"
let vm = fp"{args[1]}"
let kernel = fp"{args[2]}"
let fx = fp"{args[3]}"
let here = process.script_path()?.resolve()?.parent()
let paths = config.paths(fp"{here.parent()}/harness_xsh")?
guard config.native_arch()? == .Aarch64 and env.get("CODEMODE_MODULE_REVISION")? == plan.MODULE_REVISION else {
  eprint "expected the arm64 development track"
  exit 2
}
plan.verify_module_toolchain(paths.toolchain, .Aarch64)
run mkdir -m 700 $kit
let root = fp"{kit}/root"
for name in ["bin", "lib", "usr/lib", "proc", "sys", "dev", "home/probe/.fx", "etc", "tmp", "work", "modules"] {
  fp"{root}/{name}".mkdir()
}
run cp $vm "$kit/vm.xsh"
run cp $kernel "$kit/Image"
run cp $fx "$root/bin/fx"
verify(fp"{kit}/vm.xsh", VM)
verify(fp"{kit}/Image", KERNEL)
verify(fp"{root}/bin/fx", FX)
for name in ["xsh", "xsht"] {
  let source = fp"{paths.toolchain}/{name}"
  run cp $source "$root/bin/$name"
}
plan.verify_module_toolchain(fp"{root}/bin", .Aarch64)
extract(BUSYBOX, root, "/bin/busybox", "5cedfa78664f5f3dc5e0bb41d95b48aeda0f4583b46447783e5361f5b091e0cc")
extract(config.XSH_IMAGE, root, "/bin/bash", "0f7ac921592f54c48e7922a523496d043ca4f65c2cde2d04fafc9c75364fe446")
extract(config.XSH_IMAGE, root, "/lib/ld-musl-aarch64.so.1", "4723e4caefd84b40d4164d62762360d3e7ab0b968eae16ea4aa6781e6d59141e")
extract(config.XSH_IMAGE, root, "/usr/lib/libncursesw.so.6", "6cf4249b5aadaf217330119a4b7d83c99d65c4fb0c69fbe77d082e136780db17")
extract(config.XSH_IMAGE, root, "/usr/lib/libreadline.so.8", "5198380811cb85b106c5c5c011645395301e1bd854e3bff0be82794776ea06cb")
fp"{root}/lib/libc.musl-aarch64.so.1".symlink(to: p"ld-musl-aarch64.so.1")
fp"{root}/bin/sh".symlink(to: p"busybox")
for name in ["init", "agent", "forward"] {
  let dest = if name == "forward" { fp"{root}/bin/forward" } else { fp"{root}/{name}" }
  dest.write(fp"{here}/linux/{name}".read_bytes()?, mode: 0o755)
}
fp"{root}/snapshot.xsh".write(fp"{here}/linux/snapshot.xsh".read_bytes()?)
run chmod -R a+rX $root
fp"{kit}/imports.xsh".write(fp"{here}/imports.xsh".read_bytes()?)
fp"{kit}/boot.xsh".write(fp"{here}/boot.xsh.in".read_bytes()?)
