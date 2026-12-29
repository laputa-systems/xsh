##! The portable release: `xsh` and `xsht` of one published release built for every x86-64 processor.
##!
##! It is a prerelease `portable-SHA` beside `release-SHA`, holding both binaries and their checksums.
##! docs/RELENG.md has the two commands.
use context
use dist
use release
use stage as stages
use targets

const repository = "laputa-systems/xsh"
const guest_passed = "portable guest passed"

proc refuse(detail: Str) [error] {
  return Err(stages.StageError.Failed(stage: "release-portable", target: targets.default_triple, detail:))
}

pure asset(root: Path, sha: Str, product: Str) -> Path {
  fp"{root}/target/portable/assets/{product}-portable-{sha}-x86_64-linux-musl"
}

## The commit that `tag` releases, when this checkout is exactly that commit.
export proc released_commit(root: Path, tag: Str) [process, error] -> Result[Str, Error] {
  let named = rx"^release-([0-9a-f]{40})$".captures(tag)
  refuse(f"--tag must name a release-SHA, not '{tag}'") when named.is_empty()
  let sha = named[1]
  let head = run.text git -C $root rev-parse HEAD
  refuse(f"the checkout is at {head.trim()}, not {sha}") when head.trim() != sha
  let changes = run.text git -C $root status --porcelain
  refuse(f"the checkout has changes:\n{changes}") when changes != ""
  sha
}

# A kernel this host boots; any x86-64 kernel with a serial console does.
proc guest_kernel() [fs, env, error] -> Result[Path, Error] {
  let named = env.get_or("XSH_GUEST_KERNEL", "")?.trim()
  return fp"{named}" when named != ""
  let found = [entry.path for entry in fs.children(p"/boot")? if entry.name.starts_with("vmlinuz")] |> sort
  refuse("no /boot/vmlinuz*; name a kernel with XSH_GUEST_KERNEL") when found.is_empty()
  found[0]
}

## Boots `xsh` as the only program of an emulated Core 2, which raises an illegal-instruction
## fault for every instruction newer than SSE4.1, and runs dev/portable_guest.xsh there.
export proc boot_guest(root: Path, xsh: Path, xsht: Path) [fs, process, env, error, io] -> Result[Unit, Error] {
  let kernel = guest_kernel()?
  stages.ensure_dir(fp"{root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{root}/.work/tmp")?
  let work = scratch.host_path()?
  let image = fp"{work}/image"
  for directory in ["dev", "proc", "tmp"] {
    fp"{image}/{directory}".mkdir()
  }
  fs.install(xsh, fp"{image}/xsh", 0o755)
  fs.install(xsht, fp"{image}/xsht", 0o755)
  fs.install(fp"{root}/dev/portable_guest.xsh", fp"{image}/guest.xsh", 0o644)
  let initramfs = fp"{work}/initramfs"
  archive.create(initramfs, image, [p"dev", p"proc", p"tmp", p"xsh", p"xsht", p"guest.xsh"], .Cpio, compression: .Plain)
  print f"[release-portable-guest] {xsh} on {kernel}, qemu -accel tcg -cpu Penryn"
  let ran = run.capture --text --timeout=10m qemu-system-x86_64 -accel tcg -cpu Penryn -smp 2 -m 4096 -nic none \
    -nographic -no-reboot -kernel $kernel -initrd $initramfs \
    -append "console=ttyS0 quiet panic=-1 rdinit=/xsh -- /guest.xsh"
  print $ran.stdout
  refuse(f"the guest check failed: {ran.stderr}") unless ran.status.ok and guest_passed in ran.stdout
}

## Builds, checks and packages the portable `xsh` and `xsht` of the release `tag` names.
export proc build(root: Path, tag: Str) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let sha = released_commit(root, tag)?
  env ({
    XSH_PORTABLE: "1",
    TARGET: targets.default_triple,
    CARGO_TARGET_DIR: "",
    DIST_PROFILE: "dist",
    XSH_CODEGEN: "llvm",
    XSH_LIBC: "crabc",
    CARGO_INCREMENTAL: "0",
    XSH_SOURCE_REVISION: sha,
    XSH_SOURCE_DIRTY: "",
  }) {
    let ctx = {...context.create()?, artifact_dir: asset(root, sha, "xsh").parent()}
    dist.build_distribution(ctx, dist.parse_docker_policy("always")?, true)
    stages.ensure_dir(fp"{root}/.work/tmp")
    let home = fs.tempdir_in(fp"{root}/.work/tmp")?
    env ({HOME: home.host_path()?.display()}) {
      release.smoke(ctx)
    }
    boot_guest(root, fp"{ctx.target_dir}/{ctx.target.triple}/dist/xsh", fp"{ctx.target_dir}/{ctx.target.triple}/dist/xsht")
    release.package_binaries(ctx, f"portable-{sha}", ["xsh", "xsht"])
  }
  for product in ["xsh", "xsht"] {
    print f"packaged {asset(root, sha, product)}"
  }
}

## Publishes the packaged portable `xsh` and `xsht` as the prerelease `portable-SHA`.
export proc publish(root: Path, tag: Str) [fs, process, error, io] -> Result[Unit, Error] {
  let sha = released_commit(root, tag)?
  let portable_tag = f"portable-{sha}"
  var assets: List[Path] = []
  for product in ["xsh", "xsht"] {
    let binary = asset(root, sha, product)
    let checksum = fp"{binary}.sha256"
    refuse(f"{checksum} does not match {binary}") when checksum.read_text()? != release.checksum_line(binary)?
    let version = run.text $binary --version
    refuse(f"{binary} is {version.trim()}") unless version.trim().ends_with(f"({sha})")
    assets = assets.push(binary).push(checksum)
  }

  let draft = run.text gh release view $tag --repo $repository --json isDraft --jq .isDraft
  refuse(f"{tag} is a draft") when draft.trim() != "false"
  let tags = run.text gh api f"repos/{repository}/git/matching-refs/tags/{portable_tag}" --jq length
  refuse(f"the tag {portable_tag} exists") when tags.trim() != "0"
  run gh release create $portable_tag @assets --repo $repository --target $sha --prerelease \
    --title $portable_tag --notes f"The xsh and xsht of {tag} for x86-64 processors without x86-64-v3, such as a Core 2. HTTP requests (plain http included), SSH, HMAC and Ed25519 still need a processor with AES, PCLMULQDQ, ADX and AVX2."
}
