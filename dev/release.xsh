##! Release artifact names, packaging, core script staging, checksums, validation, and the copied-product smoke.
use context
use stage as stages
use targets
use verify

const apparmor_userns_flag = p"/proc/sys/kernel/apparmor_restrict_unprivileged_userns"

## Archive member of the applet manifest, beside the core scripts.
export const applet_manifest_entry = "core/applets.json"

## Permission bits of the applet manifest in the core archive.
export const applet_manifest_mode = 0o644

const regular_file_bits = 0o100000

const check_timing = rx"^xsht check: 1 file in [0-9.]+s \(thread time by stage: [^\n]*\)\n$"

## Returns the exact SHA-256 sidecar content using the sibling artifact name.
export proc checksum_line(artifact_path: Path) [fs, error] -> Result[Str, Error] {
  f"""{hash.sha256(artifact_path)?.hex()}  {artifact_path.name}
"""
}

## Packages all products for the selected target into stable release artifact names.
export proc package_binaries(ctx: context.Context, tag: Str) [fs, process, error, io] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-package", target: ctx.target.triple, detail: "missing release tag"),
    )
  }

  verify.verify_all(ctx, false)
  let suffix = targets.release_suffix(ctx.target.triple)?
  stages.ensure_dir(ctx.artifact_dir)

  for product in targets.products {
    let source = fp"{ctx.target_dir}/{ctx.target.triple}/dist/{product}"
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
  cd (ctx.root) {
    let stub = run.capture --text $xshi --no-config -c "print \"ok\""
    if ! stub.status.exited_with(1) or stub.stdout != ""
      or "disabled" not in stub.stderr or "laputa-asterinas" not in stub.stderr {
      let detail = f"xshi did not reject interactive execution as the distribution stub: {stub.stderr}"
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

## Library modules install readable; commands install executable.
export pure core_install_mode(relative_source: Path) -> Int {
  if relative_source.display().starts_with("lib/") { 0o644 } else { 0o755 }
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
      fs.install(
        fp"{core}/{relative}",
        fp"{stage}/{installed}",
        core_install_mode(relative),
        parents: true,
        overwrite: true,
      )
      yield installed
    }
  }

  stages.ensure_dir(fp"{stage}/core")
  fp"{stage}/{applet_manifest_entry}".write(applet_manifest(ctx)?, mode: applet_manifest_mode)
  let archived = [@archive_entries, fp"{applet_manifest_entry}"]
  archive.create(core_archive, stage, archived, .Tar, compression: .Xz, collision: .Replace)

  if core_archive.metadata()?.size == 0 {
    return Err(
      stages.StageError.Failed(stage: "release-core", target: ctx.target.triple, detail: "core archive is empty"),
    )
  }

  fp"{ctx.artifact_dir}/core-{tag}.sha256".write(checksum_line(core_archive)?)
}

## A copied product or packaged core archive that breaks the release contract.
export error CopiedProductError = Rejected

## One member that the packaged core archive must hold: its exact bytes and
## permission bits.
export type CoreEntry = {name: Str, content: Bytes, mode: Int}

## What one isolated command returned, by digest.
export type CheckRecord = {status: Int, stdout_sha256: Str, stderr_sha256: Str}

## Where the copied products and core archive come from and how they run:
## directly with a cleared environment, or in `image` under `--platform`.
export type CopiedSmokeOptions = {
  bin_dir: Path,
  core_archive: Path,
  out: Path,
  linux: Bool,
  linux_platform: Str,
  image: Str,
}

## The JSON report that the copied-product smoke writes.
export type CopiedSmokeReport = {
  host: Str,
  linux: Bool,
  linux_platform: Str?,
  docker_image_id: Str?,
  product_sha256: Map[Str],
  core_archive_sha256: Str,
  core_entries: Int,
  core_scripts: Int,
  checks: Map[CheckRecord],
}

type Captured = {status: Int, stdout: Bytes, stderr: Bytes}

type SmokeCommand = {name: Str, argv: List[Str], unrelated: Bool}

pure rejected(detail: Str) -> Error {
  CopiedProductError.Rejected(detail)
}

## Lists the members that `package_core` archives for this checkout, with the
## bytes and modes it gives them.
export proc expected_core_entries(ctx: context.Context) [fs, error] -> Result[List[CoreEntry], Error] {
  let core = fp"{ctx.root}/core"
  let scripts: List[CoreEntry] = collect {
    for relative in core_sources(ctx)? {
      yield CoreEntry(
        core_install_path(relative).display(),
        fp"{core}/{relative}".read_bytes()?,
        core_install_mode(relative),
      )
    }
  }

  let manifest = CoreEntry(applet_manifest_entry, bytes.from_text(applet_manifest(ctx)?), applet_manifest_mode)
  [@scripts, manifest]
}

## Fails unless the `NAME.sha256` sibling of `NAME.tar.xz` is exactly the
## `checksum_line` that `package_core` writes for it.
export proc validate_core_sidecar(core_archive: Path) [fs, error] -> Result[Unit, Error] {
  let name = core_archive.name()
  guard name.ends_with(".tar.xz") else {
    return Err(rejected(f"core archive {core_archive} is not a .tar.xz file"))
  }

  let stem = name.byte_slice(0, length: name.byte_len() - 7)
  let sidecar = fp"{core_archive.parent()}/{stem}.sha256"
  guard sidecar.exists() else {
    return Err(rejected(f"core archive checksum sidecar {sidecar} is missing"))
  }

  guard sidecar.read_text()? == checksum_line(core_archive)? else {
    return Err(rejected("core archive checksum sidecar disagrees with the artifact"))
  }
}

## Checks that the archive holds exactly the expected members, each once, as a
## regular file with its permission bits (a header may also carry the
## regular-file type bits), then extracts it below `dest` and compares bytes.
export proc validate_core_archive(
  core_archive: Path,
  expected: List[CoreEntry],
  dest: Path,
) [fs, error] -> Result[Unit, Error] {
  let members = archive.list(core_archive, .Tar, compression: .Xz)? |> collect()
  for member in members {
    guard member.kind == .File else {
      return Err(rejected(f"core archive contains a non-file member: {member.path}"))
    }
  }

  var seen: Map[Bool] = {}
  for member in members {
    let name = member.path.display()
    guard name not in seen else {
      return Err(rejected(f"core archive contains a duplicate member: {name}"))
    }

    seen[name] = true
  }

  let modes = {entry.name: entry.mode for entry in expected}
  let missing = [entry.name for entry in expected if entry.name not in seen]
  let extra = [name for {key: name, value: _} in seen if name not in modes]
  let mismatch = [@missing, @extra] |> sort
  guard mismatch.is_empty() else {
    return Err(rejected(f"core archive source mismatch: {mismatch.join(", ")}"))
  }

  for member in members {
    let name = member.path.display()
    let want = modes[name]
    let mode = member.mode ?? 0
    guard mode == want or mode == want.bit_or(regular_file_bits) else {
      return Err(rejected(f"packaged core content or executable mode differs: {name}"))
    }
  }

  archive.extract(core_archive, dest, .Tar, compression: .Xz)
  for entry in expected {
    guard fp"{dest}/{entry.name}".read_bytes()? == entry.content else {
      return Err(rejected(f"packaged core content or executable mode differs: {entry.name}"))
    }
  }
}

proc run_isolated(
  argv: List[Str],
  bundle: Path,
  workdir: Path,
  options: CopiedSmokeOptions,
) [fs, process, env, error] -> Result[Captured, Error] {
  let out = if options.linux {
    let inside = if workdir == bundle { "/bundle" } else { f"/bundle/{workdir.relative_to(bundle)}" }
    let mount = f"{bundle}:/bundle:rw"
    let {linux_platform: platform, image, ..} = options
    run.capture --bytes --timeout=600s docker run --rm --platform $platform -v $mount -w $inside \
      -e HOME=/bundle -e XSHI_ALLOW_NON_TTY_FOR_TESTS=1 $image @argv
  } else {
    let home = f"HOME={bundle}"
    let scratch = f"TMPDIR={bundle}"
    cd (workdir) {
      run.capture --bytes --timeout=300s /usr/bin/env -i PATH=/usr/bin:/bin $home $scratch \
        XSHI_ALLOW_NON_TTY_FOR_TESTS=1 @argv
    }?
  }

  {status: out.status.exit_code()?, stdout: out.stdout, stderr: out.stderr}
}

pure first_line(data: Bytes) -> Bytes {
  let end = data.find(bytes.from_text("\n")) ?? data.len()
  data.slice(0, length: end)
}

# Fails unless one command's status and output match the copied-product contract.
proc check_command(name: Str, captured: Captured) [error] {
  let stdout = captured.stdout as Str
  let stderr = captured.stderr as Str
  if name == "xshi" {
    # The distribution ships the disabled stub; a laputa-asterinas build runs the command.
    let stub = captured.status == 1 and stdout == "" and "disabled" in stderr and "laputa-asterinas" in stderr
    let interactive = captured.status == 0 and stdout == "ok\n" and stderr == ""
    guard stub or interactive else {
      return Err(rejected(f"xshi exited {captured.status} as neither the stub nor an interactive build: {stderr}"))
    }

    return
  }

  guard captured.status == 0 else {
    return Err(rejected(f"{name} exited {captured.status}: {stderr}"))
  }

  let timed = name == "xsht_check" or name == "core_module_check"
  guard stderr == "" or (timed and check_timing.matches(stderr)) else {
    return Err(rejected(f"{name} wrote stderr: {stderr}"))
  }

  let expected_stdout = match name {
    "xsh" => "'a b'\n"
    "xsht_check" => ""
    "core_module_check" => ""
    "core_ls" => "payload.txt\n"
    "core_cat" => "portable\n"
    "system_report_version" => "system-report schema v1\n"
    else => stdout
  }
  guard stdout == expected_stdout else {
    return Err(rejected(f"{name} stdout differs: {stdout}"))
  }

  if name == "xsht_api" {
    let summary = json.decode(first_line(captured.stdout) as Str)?.require(ApiSummary)?
    guard summary.standard_modules >= 35 else {
      return Err(rejected("xsht api omitted standard modules"))
    }
  }

  if name == "system_report_identity" {
    let live = if let Ok(report) = json.decode(stdout)?.require(LiveIdentityReport) {
      report.schema_version == 1 and report.source_mode == "live_linux"
        and report.identity.status.state in ["complete", "partial"]
        and report.cpu.status.state == "not_requested"
    } else {
      false
    }
    guard live else {
      return Err(rejected("packaged system-report did not collect live identity"))
    }
  }
}

type ApiSummary = {standard_modules: Int}

type SectionStatus = {state: Str}

type ReportSection = {status: SectionStatus}

type IdentityReport = {schema_version: Int, identity: ReportSection, cpu: ReportSection}

type LiveIdentityReport = {schema_version: Int, source_mode: Str, identity: ReportSection, cpu: ReportSection}

pure identity_json(text: Str) -> Result[Str, Error] {
  let document = json.decode(text)?.require(Map[Any])?
  json.encode(document.get("identity") ?? null)?
}

proc record(captured: Captured) [error] -> Result[CheckRecord, Error] {
  {
    status: captured.status,
    stdout_sha256: captured.stdout.sha256().hex(),
    stderr_sha256: captured.stderr.sha256().hex(),
  }
}

## Copies the three products into an empty temporary directory, validates and
## extracts the packaged core archive there, and runs each product and packaged
## core script with nothing else from the checkout. With `linux` the commands
## run in the test image instead of on the host, and the packaged
## system-report also collects and replays its live identity. Writes the
## report to `options.out` and returns it.
export proc copied_product_smoke(
  ctx: context.Context,
  options: CopiedSmokeOptions,
) [fs, process, env, error] -> Result[CopiedSmokeReport, Error] {
  var products: Map[Path] = {}
  var product_sha256: Map[Str] = {}
  for product in targets.products {
    let source = fp"{options.bin_dir}/{product}".resolve()?
    products[product] = source
    product_sha256[product] = hash.sha256(source)?.hex()
  }

  let core_archive = options.core_archive.resolve()?
  let archive_sha256 = hash.sha256(core_archive)?.hex()
  validate_core_sidecar(core_archive)
  let expected = expected_core_entries(ctx)?

  var checks: Map[CheckRecord] = {}
  tempdir bundle {
    for {key: product, value: source} in products {
      fs.install(source, fp"{bundle}/{product}", 0o755)
    }

    validate_core_archive(core_archive, expected, bundle)
    fp"{bundle}/payload.txt".write("portable\n")
    fp"{bundle}/smoke.xsh".write("proc main() [io] { print shlex.quote(\"a b\") }\n")
    let unrelated = fp"{bundle}/unrelated-workdir"
    unrelated.mkdir()

    let prefix = if options.linux { "/bundle" } else { bundle.display() }
    let xsh = f"{prefix}/xsh"
    let xsht = f"{prefix}/xsht"
    let report = f"{prefix}/core/system-report"
    var commands: List[SmokeCommand] = [
      {name: "xsh", argv: [xsh, "smoke.xsh"], unrelated: false},
      {name: "xshi", argv: [f"{prefix}/xshi", "--no-config", "-c", "print \"ok\""], unrelated: false},
      {name: "xsht_check", argv: [xsht, "check", "smoke.xsh"], unrelated: false},
      {name: "xsht_api", argv: [xsht, "api", "summary", "--format", "jsonl"], unrelated: false},
      {name: "core_module_check", argv: [xsht, "check", "core/getty"], unrelated: false},
      {name: "core_ls", argv: [xsh, "core/ls", "payload.txt"], unrelated: false},
      {name: "core_cat", argv: [xsh, "core/cat", "payload.txt"], unrelated: false},
      {name: "system_report_version", argv: [xsh, report, "--", "--version"], unrelated: true},
    ]
    if options.linux {
      commands += [
        {
          name: "system_report_identity",
          argv: [xsh, report, "--", "--section", "identity", "--json"],
          unrelated: true,
        },
      ]
    }

    var live_identity = ""
    for command in commands {
      let workdir = if command.unrelated { unrelated } else { bundle }
      let captured = run_isolated(command.argv, bundle, workdir, options)?
      check_command(command.name, captured)
      if command.name == "system_report_identity" {
        live_identity = captured.stdout as Str
        fp"{bundle}/saved-identity.json".write(captured.stdout)
      }

      checks[command.name] = record(captured)?
    }

    if options.linux {
      let replay = run_isolated(
        [xsh, report, "--", "--from", "/bundle/saved-identity.json", "--section", "identity", "--json"],
        bundle,
        unrelated,
        options,
      )?
      guard replay.status == 0 else {
        let detail = replay.stderr as Str
        return Err(rejected(f"system_report_replay exited {replay.status}: {detail}"))
      }

      let replayed = replay.stdout as Str
      let same = if let Ok(shape) = json.decode(replayed)?.require(IdentityReport) {
        shape.schema_version == 1 and shape.cpu.status.state == "not_requested"
          and identity_json(replayed)? == identity_json(live_identity)?
      } else {
        false
      }
      guard same and replay.stderr.is_empty() else {
        return Err(rejected("packaged system-report replay differs from saved identity"))
      }

      checks["system_report_replay"] = record(replay)?
    }
  }

  let uname = system.uname()?
  let image_id: Str? = if options.linux {
    let image = options.image
    let inspected = run.text --timeout=60s docker image inspect --format "{{.Id}}" $image
    inspected.trim()
  } else {
    null
  }
  let report = CopiedSmokeReport(
    host: f"{uname.sysname}-{uname.release}-{uname.machine}",
    linux: options.linux,
    linux_platform: if options.linux { options.linux_platform } else { null },
    docker_image_id: image_id,
    product_sha256:,
    core_archive_sha256: archive_sha256,
    core_entries: expected.len(),
    core_scripts: expected.len() - 1,
    checks:,
  )
  options.out.parent().mkdir()
  options.out.write_atomic(json.encode(report, pretty: true)? + "\n")
  report
}

## Validates the full nine-product release artifact set and checksum sidecars.
export proc validate_artifacts(ctx: context.Context, tag: Str) [fs, error] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-validate", target: ctx.target.triple, detail: "missing release tag"),
    )
  }

  let expected_files: List[Str] = collect {
    for triple in targets.release_triples {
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

## Bundles each target's validated binaries into a deterministic platform
## archive and lists the archives in `SHA256SUMS`, in `sha256sum -c` format.
## Entries carry mode 0755 and zero owner and time; the per-product release
## assets are left unchanged.
export proc package_archives(artifact_dir: Path, tag: Str) [fs, error] -> Result[Unit, Error] {
  if tag.trim() == "" {
    return Err(
      stages.StageError.Failed(stage: "release-archive", target: "", detail: "missing release tag"),
    )
  }

  let entries = [fp"{product}" for product in targets.products |> sort]
  var listing = ""
  for triple in targets.release_triples {
    let suffix = targets.release_suffix(triple)?
    let archive_path = fp"{artifact_dir}/xsh-{tag}-{triple}.tar.xz"
    let handle = fs.tempdir()?
    let stage = handle.host_path()?

    for product in targets.products {
      fs.install(fp"{artifact_dir}/{product}-{tag}-{suffix}", fp"{stage}/{product}", 0o755, overwrite: true)
    }

    archive.create(archive_path, stage, entries, .Tar, compression: .Xz, collision: .Replace)
    listing += checksum_line(archive_path)?
  }

  fp"{artifact_dir}/SHA256SUMS".write(listing)
}

## Runs the native release suite on a hosted Linux runner. Ubuntu's AppArmor
## blocks the unprivileged user namespaces the suite creates, so the
## restriction is lifted first when the kernel has it.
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
      {},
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

## Runs the native release suite on the hosted macOS runner. The suite needs
## GNU `timeout`, which macOS lacks, so a `timeout` link to Homebrew's
## `gtimeout` goes first on PATH. TMPDIR is the resolved `.work/tmp`, because
## the path checks in the suite fail below a symlinked temporary root.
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

  env ({PATH: search_path, TMPDIR: scratch.display()}) {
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
