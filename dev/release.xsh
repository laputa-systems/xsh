##! Release artifact names, packaging, core script staging, checksums, Crabc sysroot receipts, and validation.
use context
use libc
use stage as stages
use targets
use verify

const apparmor_userns_flag = p"/proc/sys/kernel/apparmor_restrict_unprivileged_userns"

## The project config in the core archive. It lets commands and library modules find `core.lib.*`
## and `lib.*` wherever the archive is unpacked.
export const CORE_CONFIG = "module_path = ..\n  .\n"

## The release asset that records the Crabc sysroot each Linux target links.
export const receipts_artifact = "crabc-sysroot-receipts.json"

## Returns the exact SHA-256 sidecar content using the sibling artifact name.
export proc checksum_line(artifact_path: Path) [fs, error] -> Result[Str, Error] {
  f"""{hash.sha256(artifact_path)?.hex()}  {artifact_path.name}
"""
}

## Packages `products`, by default every program, for the selected target into stable release artifact names.
export proc package_binaries(ctx: context.Context, tag: Str, products = targets.programs) [fs, process, error, io] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-package", target: ctx.target.triple, detail: "missing release tag"),
    )
  }

  verify.verify_all(ctx, false)
  let suffix = targets.release_suffix(ctx.target.triple)?
  stages.ensure_dir(ctx.artifact_dir)

  for product in products {
    let source = fp"{ctx.target_dir}/{ctx.target.triple}/dist/{product}".resolve()?
    let artifact = fp"{ctx.artifact_dir}/{product}-{tag}-{suffix}"
    fs.install(source, artifact, 0o755, parents: true, overwrite: true)
    fp"{artifact}.sha256".write(checksum_line(artifact)?)
  }
}

## Runs the release product smoke contract after the distribution build is complete.
export proc smoke(ctx: context.Context) [fs, process, error, io] -> Result[Unit, Error] {
  verify.verify_all(ctx, true)
  let xsh = fp"{ctx.target_dir}/{ctx.target.triple}/dist/xsh"
  let xshi = fp"{ctx.target_dir}/{ctx.target.triple}/dist/xshi"
  stages.execute(
    stages.command(
      "release-xsh-startup",
      ctx.target.triple,
      xsh.display(),
      [xsh.display(), "--startup"],
      ctx.root,
      {},
    ),
  )
  print f"[release-xshi-smoke target={ctx.target.triple}] {xshi} --no-config -c"
  # xshi opens its history below HOME, and the caller's own history is not part of the product.
  let scratch = fs.tempdir()?
  let home = scratch.host_path()?
  cd (p"/") {
    let ran = env ({HOME: home.display()}) {
      run.capture --text $xshi --no-config -c "echo ok"
    }
    if ! ran.status.ok or ran.stdout != "ok\n" or ran.stderr != "" {
      let detail = f"xshi did not run a command: {ran.stderr}"
      eprint $detail
      return Err(
        stages.StageError.Failed(
          stage: "release-xshi-smoke",
          target: ctx.target.triple,
          detail:,
        ),
      )
    }
  }
}

## Commands install without `.xsh`; library modules keep it so `use lib.*`
## resolves beside packaged commands through the normal module loader.
export pure core_install_path(relative_source: Path) -> Path {
  return fp"core/{relative_source}" when relative_source.display().starts_with("lib/")

  let relative = relative_source.display()
  let command = if relative.ends_with(".xsh") {
    relative.byte_slice(0, length: relative.byte_len() - 4)
  } else {
    relative
  }
  fp"core/{command}"
}

type AliasFile = {aliases: List[AliasEntry]}

type AppletEntry = {name: Str, source: Str}

type AliasEntry = {name: Str, target: Str}

type AppletManifest = {
  aliases: List[AliasEntry],
  applets: List[AppletEntry],
  generated_by: Str,
  libraries: List[Str],
}

## Builds the deterministic applet manifest from core sources and the alias table
## `core/aliases.json`. Each applet is installed as `core/NAME`; each alias
## is an extra executable name for one applet, so a consumer can materialize
## links from this file instead of a hand-maintained list. An alias that names a
## missing applet, or collides with an applet, fails the release.
export proc applet_manifest(ctx: context.Context) [fs, error] -> Result[Str, Error] {
  let sources = core_sources(ctx)?
  var applets: List[AppletEntry] = []
  var libraries = []

  for relative in sources {
    let text = relative.display()
    if text.starts_with("lib/") {
      libraries += [text]
    } else if "/" not in text {
      applets += [AppletEntry(name: text.byte_slice(0, length: text.byte_len() - 4), source: f"core/{text}")]
    }
  }

  let names = applets |> map .name
  let alias_file = fp"{ctx.root}/core/aliases.json"
  var aliases: List[AliasEntry] = []

  if alias_file.exists() {
    let table = json.read(alias_file)?.require(AliasFile)?
    for {name: key, target: value} in table.aliases {
      if value not in names {
        return Err(
          stages.StageError.Failed(
            stage: "release-core",
            target: ctx.target.triple,
            detail: f"alias {key} targets missing applet {value}",
          ),
        )
      }

      if key in names {
        return Err(
          stages.StageError.Failed(
            stage: "release-core",
            target: ctx.target.triple,
            detail: f"alias {key} collides with applet core/{key}.xsh",
          ),
        )
      }

      aliases += [AliasEntry(name: key, target: value)]
    }
  }

  let manifest = AppletManifest(
    aliases: aliases |> sort-by .name,
    applets: applets |> sort-by .name,
    generated_by: "dev/release.xsh",
    libraries: libraries |> sort,
  )
  json.encode(manifest, pretty: true)? + "\n"
}

## Collects core script sources deterministically while excluding the native test subtree.
export proc core_sources(ctx: context.Context) [fs, error] -> Result[List[Path], Error] {
  let core = fp"{ctx.root}/core"
  let sources: List[Path] = collect {
    for entry in fs.walk(core, hidden: true)? {
      if entry.kind == "file" and entry.path.ext() == "xsh" {
        let relative = entry.path.relative_to(core)

        yield relative unless relative.display().starts_with("tests/")
      }
    }
  }

  sources |> sort
}

## Stages, archives, and checksums the core scripts package with stable source ordering.
export proc package_core(ctx: context.Context, tag: Str) [fs, error] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-core", target: ctx.target.triple, detail: "missing release tag"),
    )
  }

  stages.ensure_dir(ctx.artifact_dir)
  let core_archive = fp"{ctx.artifact_dir}/core-{tag}.tar.xz"
  for entry in fs.files(ctx.artifact_dir, hidden: true)? {
    if entry.ext == "xz" and entry.path != core_archive {
      return Err(
        stages.StageError.Failed(
          stage: "release-core",
          target: ctx.target.triple,
          detail: f"unexpected compressed artifact {entry.path}",
        ),
      )
    }
  }

  let root_handle = fs.tempdir()?
  let stage = root_handle.host_path()?
  let core = fp"{ctx.root}/core"
  let sources = core_sources(ctx)?
  let archive_entries: List[Path] = collect {
    for relative in sources {
      let installed = core_install_path(relative)
      let mode = if relative.display().starts_with("lib/") { 0o644 } else { 0o755 }
      fs.install(
        fp"{core}/{relative}",
        fp"{stage}/{installed}",
        mode,
        parents: true,
        overwrite: true,
      )
      yield installed
    }
  }

  stages.ensure_dir(fp"{stage}/core")
  fp"{stage}/core/applets.json".write(applet_manifest(ctx)?)
  fp"{stage}/core/xsht-config.ini".write(CORE_CONFIG)
  let archived = [@archive_entries, p"core/applets.json", p"core/xsht-config.ini"]
  archive.create(core_archive, stage, archived, .Tar, compression: .Xz, collision: .Replace)

  if core_archive.metadata()?.size == 0 {
    return Err(
      stages.StageError.Failed(stage: "release-core", target: ctx.target.triple, detail: "core archive is empty"),
    )
  }

  fp"{ctx.artifact_dir}/core-{tag}.sha256".write(checksum_line(core_archive)?)
}

## Validates the release artifact set and checksum sidecars for `triples`,
## by default every release target.
export proc validate_artifacts(
  ctx: context.Context,
  tag: Str,
  triples = targets.release_triples,
) [fs, error] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-validate", target: ctx.target.triple, detail: "missing release tag"),
    )
  }

  let expected_files: List[Str] = collect {
    for triple in triples {
      let suffix = targets.release_suffix(triple)?

      for product in targets.programs {
        let artifact = fp"{ctx.artifact_dir}/{product}-{tag}-{suffix}"
        yield @[artifact.name, f"{artifact.name}.sha256"]
        if artifact.exists() {
          artifact.chmod(0o755)
        }

        if ! artifact.exists() or ! artifact.executable() or artifact.metadata()?.size == 0 {
          return Err(
            stages.StageError.Failed(
              stage: "release-validate",
              target: triple,
              detail: f"missing artifact {artifact}",
            ),
          )
        }

        let checksum = fp"{artifact}.sha256"
        if ! checksum.exists() {
          return Err(
            stages.StageError.Failed(
              stage: "release-validate",
              target: triple,
              detail: f"missing checksum {artifact}.sha256",
            ),
          )
        }

        if checksum.read_text()? != checksum_line(artifact)? {
          return Err(
            stages.StageError.Failed(
              stage: "release-validate",
              target: triple,
              detail: f"invalid checksum {checksum}",
            ),
          )
        }
      }
    }
  }

  for entry in fs.files(ctx.artifact_dir, hidden: true)? {
    if entry.kind == "file" and entry.name not in expected_files and entry.name != receipts_artifact {
      return Err(
        stages.StageError.Failed(
          stage: "release-validate",
          target: ctx.target.triple,
          detail: f"unexpected artifact {entry.path}",
        ),
      )
    }
  }
}

## Bundles the validated binaries of each of `triples` (by default every
## release target) into a deterministic platform archive and lists the
## archives in `SHA256SUMS` in lexical target order, in `sha256sum -c` format.
## `xsh` and `xsht` carry mode 0755, `xshi` is a link to `xsh`, and every entry
## has zero owner and time. The per-program release assets are left unchanged.
export proc package_archives(
  artifact_dir: Path,
  tag: Str,
  triples = targets.release_triples,
) [fs, error] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-archive", target: "", detail: "missing release tag"),
    )
  }

  let entries = [fp"{product}" for product in targets.products |> sort]
  let linked = [product for product in targets.products if product not in targets.programs]
  var listing = ""
  for triple in triples |> sort {
    let suffix = targets.release_suffix(triple)?
    let archive_path = fp"{artifact_dir}/xsh-{tag}-{triple}.tar.xz"
    let handle = fs.tempdir()?
    let stage = handle.host_path()?

    for product in targets.programs {
      fs.install(fp"{artifact_dir}/{product}-{tag}-{suffix}", fp"{stage}/{product}", 0o755, overwrite: true)
    }
    for product in linked {
      fp"{stage}/{product}".symlink(to: p"xsh")
    }

    archive.create(archive_path, stage, entries, .Tar, compression: .Xz, collision: .Replace)
    listing += checksum_line(archive_path)?
  }

  fp"{artifact_dir}/SHA256SUMS".write(listing)
}

# The lines of a `SHA256SUMS` listing that name Linux archives.
pure linux_archives(listing: Str) -> List[Str] {
  [line for line in listing.lines() if line.ends_with("-linux-musl.tar.xz")]
}

## Adds the Darwin programs in the artifact directory to the pre-release `tag`, which has the Linux
## assets, with their archive and the `SHA256SUMS` of all targets. It uploads nothing if the archives of
## the published Linux programs differ from those that the pre-release lists.
export proc add_darwin(ctx: context.Context, tag: Str, repository: Str) [fs, process, error, io] -> Result[Unit, Error] {
  let dist = ctx.artifact_dir
  let published = run.text gh release download $tag --repo $repository --pattern SHA256SUMS --output -
  run gh release download $tag --repo $repository --dir $dist --pattern "*-linux-musl" --pattern "*-linux-musl.sha256"
  validate_artifacts(ctx, tag)
  package_archives(dist, tag)
  let listing = fp"{dist}/SHA256SUMS"
  let darwin = "aarch64-apple-darwin"
  guard linux_archives(listing.read_text()?) == linux_archives(published) else {
    return Err(
      stages.StageError.Failed(stage: "release-darwin", target: darwin, detail: f"the Linux archives of {tag} changed"),
    )
  }

  let suffix = targets.release_suffix(darwin)?
  let programs = collect {
    for product in targets.programs {
      let artifact = fp"{dist}/{product}-{tag}-{suffix}"
      yield @[artifact, fp"{artifact}.sha256"]
    }
  }
  run gh release upload $tag --repo $repository --clobber @programs fp"{dist}/xsh-{tag}-{darwin}.tar.xz" $listing
  run gh release edit $tag --repo $repository --notes ""
}

type TargetReceipt = {
  target: Str,
  crabc_release: Str,
  crabc_commit: Str,
  archive_url: Str,
  archive_size: Int,
  archive_sha256: Str,
  libc_member_count: Int,
  libc_members: List[libc.ArchiveMember],
  xsh_source_revision: Str,
  xsh_binary_sha256: Str,
  xsht_binary_sha256: Str,
}

type SysrootReceipt = {schema_version: Int, targets: List[TargetReceipt]}

# The release tag's source revision: `release-` followed by 40 lowercase hex digits.
pure release_revision(tag: Str) -> Result[Str, Error] {
  let prefix = "release-"
  guard tag.starts_with(prefix) else {
    return Err(stages.StageError.Failed(stage: "release-receipts", target: "", detail: f"release tag {tag} names no source revision"))
  }
  let revision = tag[prefix.byte_len()..]
  guard libc.lowercase_hex(revision, 40) else {
    return Err(stages.StageError.Failed(stage: "release-receipts", target: "", detail: f"release tag {tag} does not name 40 lowercase hex digits"))
  }
  revision
}

# The first marker text `data` does not carry, or null when every text is embedded.
pure missing_marker(data: Bytes, marker: List[Str]) -> Str? {
  for text in marker {
    guard (data.find(bytes.from_text(text)) ?? -1) >= 0 else {
      return text
    }
  }
  null
}

## Builds the deterministic receipt document: schema 1, one entry per target
## in lexical target order.
export pure receipt_document(targets: List[TargetReceipt]) -> SysrootReceipt {
  SysrootReceipt(1, targets |> sort-by .target)
}

## Writes `crabc-sysroot-receipts.json` beside the release artifacts: for each
## of `triples` (by default the Linux release targets), the pinned Crabc
## archive, the members of its sysroot `libc.a`, the XSH source revision the
## tag names, and the SHA-256 of the delivered products. Each delivered `xsh`
## and `xsht` must carry the build-info marker naming the revision, Crabc
## commit and sysroot digest.
export proc write_crabc_receipts(
  ctx: context.Context,
  tag: Str,
  triples = targets.crabc_release_triples,
) [fs, process, env, error, io] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(stages.StageError.Failed(stage: "release-receipts", target: "", detail: "missing release tag"))
  }
  let revision = release_revision(tag)?
  let ordered = triples |> sort
  guard ! ordered.is_empty() else {
    return Err(stages.StageError.Failed(stage: "release-receipts", target: "", detail: "no target to receipt"))
  }

  var receipts: List[TargetReceipt] = []
  for triple in ordered {
    let target = targets.resolve(triple)?
    guard target.static_musl else {
      return Err(stages.StageError.Failed(stage: "release-receipts", target: triple, detail: "only Linux musl targets link a Crabc sysroot"))
    }
    let suffix = targets.release_suffix(triple)?
    let locked = libc.pin(ctx.root, triple)?
    let product = libc.pinned_product_root(ctx.root, triple)?
    let members = libc.archive_members(fp"{product}/sysroot/usr/lib/libc.a".read_bytes()?)?
    guard ! members.is_empty() else {
      return Err(stages.StageError.Failed(stage: "release-receipts", target: triple, detail: "sysroot libc.a has no members"))
    }
    let xsh_artifact = fp"{ctx.artifact_dir}/xsh-{tag}-{suffix}"
    let xsht_artifact = fp"{ctx.artifact_dir}/xsht-{tag}-{suffix}"
    for artifact in [xsh_artifact, xsht_artifact] {
      guard artifact.exists() and artifact.is_file() else {
        return Err(stages.StageError.Failed(stage: "release-receipts", target: triple, detail: f"missing artifact {artifact}"))
      }
    }
    let xsh_data = xsh_artifact.read_bytes()?
    let xsht_data = xsht_artifact.read_bytes()?
    let marker = [revision, locked.revision, locked.sha256]
    for artifact in [{name: "xsh", data: xsh_data}, {name: "xsht", data: xsht_data}] {
      if let missing = missing_marker(artifact.data, marker) {
        return Err(
          stages.StageError.Failed(
            stage: "release-receipts",
            target: triple,
            detail: f"{artifact.name}-{tag}-{suffix} does not carry build-info marker {missing}",
          ),
        )
      }
    }
    receipts += [
      TargetReceipt(
        target: triple,
        crabc_release: libc.crabc_release(locked.url)?,
        crabc_commit: locked.revision,
        archive_url: locked.url,
        archive_size: locked.size,
        archive_sha256: locked.sha256,
        libc_member_count: members.len(),
        libc_members: members,
        xsh_source_revision: revision,
        xsh_binary_sha256: hash.sha256(xsh_data).hex(),
        xsht_binary_sha256: hash.sha256(xsht_data).hex(),
      ),
    ]
  }

  let document = receipt_document(receipts)
  fp"{ctx.artifact_dir}/{receipts_artifact}".write(json.encode(document, pretty: true)? + "\n")
}

## Runs the native release suite on the shipped Linux products. Ubuntu's AppArmor
## blocks the unprivileged user namespaces the suite creates, so the
## restriction is lifted first when the kernel has it. The dist profile checks
## the product receipt and runs the full native suite on the files
## `cargo dev dist` built; the split tests and the test-capable xsh that
## native-test children use still build from source.
export proc test_runner_linux(
  ctx: context.Context,
  apparmor_flag = apparmor_userns_flag,
) [fs, process, error, io] -> Result[Unit, Error] {
  let triple = ctx.target.triple
  if apparmor_flag.exists() and apparmor_flag.is_file() {
    stages.execute(
      stages.command(
        "release-test-apparmor",
        triple,
        "sudo",
        ["sudo", "sysctl", "-w", "kernel.apparmor_restrict_unprivileged_userns=0"],
        ctx.root,
        {},
      ),
    )
  }

  stages.execute(
    stages.command(
      "release-test-linux",
      triple,
      "cargo",
      ["cargo", "dev", "test", "linux", "--ci", "--target", triple],
      ctx.root,
      {DIST_PROFILE: "dist"},
    ),
  )
}

proc homebrew_gnu_timeout(ctx: context.Context) [fs, process, error, io] -> Result[Path, Error] {
  if let Ok(found) = process.which("gtimeout") {
    return found
  }

  stages.execute(
    stages.command(
      "release-test-coreutils",
      ctx.target.triple,
      "brew",
      ["brew", "install", "coreutils"],
      ctx.root,
      {},
    ),
  )

  if let Ok(found) = process.which("gtimeout") {
    return found
  }

  Err(
    stages.StageError.Failed(
      stage: "release-test-coreutils",
      target: ctx.target.triple,
      detail: "GNU timeout is missing after installing Homebrew coreutils",
    ),
  )
}

## Runs the native release suite on the hosted macOS runner. CI has no macOS
## lane at the same commit, so this keeps the verification Rust and native
## suite rather than testing only the shipped products. The suite needs GNU
## `timeout`, which macOS lacks, so a `timeout` link to Homebrew's `gtimeout`
## goes first on PATH. TMPDIR is the resolved `.work/tmp`, because the path
## checks in the suite fail below a symlinked temporary root.
export proc test_runner_darwin(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  let triple = ctx.target.triple
  let requested = fp"{ctx.root}/.work/tmp"
  requested.mkdir()
  let scratch = requested.resolve()?
  let handle = fs.tempdir_in(scratch)?
  let tools = handle.host_path()?
  var search_path = env.get_or("PATH", "")?

  if process.which("timeout") is Err(_) {
    let gnu = homebrew_gnu_timeout(ctx)?
    fp"{tools}/timeout".symlink(to: gnu)
    search_path = f"{tools}:{search_path}"
  }

  env ({PATH: search_path, TMPDIR: scratch.display(), XSH_DEV_LINKER: "system"}) {
    stages.execute(
      stages.command(
        "release-test-macos",
        triple,
        "cargo",
        ["cargo", "dev", "test", "macos", "--ci", "--target", triple],
        ctx.root,
        {},
      ),
    )
  }
}
