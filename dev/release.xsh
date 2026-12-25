##! Release artifact names, packaging, core script staging, checksums, and validation.
use context
use stage as stages
use targets
use verify

const apparmor_userns_flag = p"/proc/sys/kernel/apparmor_restrict_unprivileged_userns"

## The project config in the core archive. It lets commands and library modules find `core.lib.*`
## and `lib.*` wherever the archive is unpacked.
export const CORE_CONFIG = "module_path = ..\n  .\n"

## Returns the exact SHA-256 sidecar content using the sibling artifact name.
export proc checksum_line(artifact_path: Path) [fs, error] -> Result[Str, Error] {
  f"""{hash.sha256(artifact_path)?.hex()}  {artifact_path.name}
"""
}

## Packages `products`, by default all of them, for the selected target into stable release artifact names.
export proc package_binaries(ctx: context.Context, tag: Str, products = targets.products) [fs, process, error, io] -> Result[Unit, Error] {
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
  cd (p"/") {
    let ran = run.capture --text $xshi --no-config -c "echo ok"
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

      for product in targets.products {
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
    if entry.kind == "file" and entry.name not in expected_files {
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
## has zero owner and time. The per-product release assets are left unchanged:
## `xshi` there is a full copy of the program.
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
