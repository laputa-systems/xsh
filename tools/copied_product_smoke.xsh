##! Exercise copied products and the packaged core archive without source files.
##!
##! Usage: `xsh tools/copied_product_smoke.xsh -- --bin-dir DIR --core-archive
##! ARCHIVE --out REPORT [--linux] [--linux-platform PLATFORM]`, from the
##! repository root. It copies `xsh`, `xshi` and `xsht` from DIR next to the
##! extracted core archive into a scratch directory, runs each product there
##! with a minimal environment, and writes a JSON report of the results.
##! `--linux` runs the same commands inside the `xsh-test` image.

use context
use release

## Why the smoke run failed. The command line prints the message and exits 1.
export error SmokeError = Failed(message: Str)

## What a packaged file must be: the source it came from and its permission bits.
export type Expected = {source: Path, mode: Int}

type State = {state: Str}

type Section = {status: State}

type LiveReport = {schema_version: Int, source_mode: Str, identity: Any, cpu: Section}

type ReplayReport = {schema_version: Int, identity: Any, cpu: Section}

type ApiSummary = {standard_modules: Int}

type Run = {stdout: Bytes, stderr: Bytes}

type Check = {name: Str, status: Int, stdout_sha256: Str, stderr_sha256: Str}

type Options = {bin_dir: Path, core_archive: Path, out: Path, linux: Bool, linux_platform: Str}

# The members are regular files: `S_IFREG`.
const REGULAR_FILE = 0o100000

const XSHI_DISABLED = "xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell\n"

const PRODUCTS = ["xsh", "xshi", "xsht"]

## Requires `package` to be a core archive that `release.xsh` wrote under
## `dist` in the repository `root`, with the checksum sidecar it wrote beside it.
export proc validate_core_sidecar(root: Path, package: Path) [fs, error] -> Result[Unit, Error] {
  guard package.starts_with(root) else { return Err(SmokeError.Failed("core archive is outside the repository")) }
  guard package.relative_to(root).display().starts_with("dist/") else {
    return Err(SmokeError.Failed("core archive is outside dist"))
  }

  let sidecar = fp"{package.parent()}/{package.name().replace(".tar.xz", with: ".sha256")}"
  guard sidecar.read_text()? == release.checksum_line(package)? else {
    return Err(SmokeError.Failed("core archive checksum sidecar disagrees with the artifact"))
  }
}

## The files a core archive must hold, keyed by archive name, from the scripts
## below `core`: commands without `.xsh` and mode 0755, libraries as they are
## with mode 0644, tests left out. It selects files as `release.core_sources` does.
export proc expected_core_entries(core: Path) [fs, error] -> Result[Map[Expected], Error] {
  var expected: Map[Expected] = {}
  for entry in fs.walk(core, hidden: true)? {
    continue unless entry.kind == "file" and entry.path.ext() == "xsh"

    let relative = entry.path.relative_to(core)
    continue when relative.display().starts_with("tests/")

    let library = relative.display().starts_with("lib/")
    expected[release.core_install_path(relative).display()] = Expected(entry.path, if library { 0o644 } else { 0o755 })
  }

  expected
}

## Requires `package` to hold exactly the `expected` regular files once each,
## with their source bytes and permission bits. `scratch` receives a copy of the
## unpacked archive.
export proc validate_core_archive(package: Path, expected: Map[Expected], scratch: Path) [fs, error] -> Result[Unit, Error] {
  let members = archive.list(package, .Tar, compression: .Xz)?.collect()
  let irregular = [member for member in members if member.kind != .File]
  guard irregular.is_empty() else {
    return Err(SmokeError.Failed("core archive contains a non-file member"))
  }

  let names = [member.path.display() for member in members]
  guard names.len() == (names |> unique-by { . }).len() else {
    return Err(SmokeError.Failed("core archive contains a duplicate member"))
  }

  let missing = [name for name in expected.keys() if name not in names]
  let extra = [name for name in names if name not in expected]
  guard missing.is_empty() and extra.is_empty() else {
    let differing = [@missing, @extra] |> sort()
    return Err(SmokeError.Failed(f"core archive source mismatch: {differing.join(", ")}"))
  }

  let unpacked = fp"{scratch}/unpacked"
  archive.extract(package, unpacked, .Tar, compression: .Xz)
  for member in members {
    let name = member.path.display()
    let want = expected[name]
    let mode = member.mode ?? -1
    guard mode in [want.mode, REGULAR_FILE + want.mode] and fp"{unpacked}/{name}".read_bytes()? == want.source.read_bytes()? else {
      return Err(SmokeError.Failed(f"packaged core content or executable mode differs: {name}"))
    }
  }
}

type Step = {name: Str, argv: List[Str], workdir: Path}

# Runs `argv` in `workdir`: on this host with a minimal environment, or with
# `linux` in the `xsh-test` image with `bundle` mounted at `/bundle`.
proc run_product(argv: List[Str], bundle: Path, workdir: Path, linux: Bool, platform: Str, expected_status: Int) [process, fs, env, error] -> Result[Run, Error] {
  let result = if linux {
    let inside = if workdir == bundle { "/bundle" } else { f"/bundle/{workdir.relative_to(bundle)}" }
    let mount = f"{bundle}:/bundle:rw"
    run.capture --bytes docker run --rm --platform $platform -v $mount -w $inside -e HOME=/bundle -e XSHI_ALLOW_NON_TTY_FOR_TESTS=1 xsh-test @argv
  } else {
    let home = f"HOME={bundle}"
    let temporary = f"TMPDIR={bundle}"
    cd (workdir) {
      run.capture --bytes env -i PATH=/usr/bin:/bin $home $temporary XSHI_ALLOW_NON_TTY_FOR_TESTS=1 @argv
    }?
  }

  guard result.status.exited_with(expected_status) else {
    let code = result.status.shell_code() ?? -1
    return Err(SmokeError.Failed(f"{argv[0]} exited {code}: {result.stderr.utf8() ?? "(not text)"}"))
  }

  Run(stdout: result.stdout, stderr: result.stderr)
}

# One check's entry of the report's `checks` object, indented two levels.
proc check_entry(check: Check) [error] -> Result[Str, Error] {
  let name = json.encode(check.name)?
  let out = json.encode(check.stdout_sha256)?
  let err = json.encode(check.stderr_sha256)?
  f"""    {name}: {{
      "status": {check.status},
      "stdout_sha256": {out},
      "stderr_sha256": {err}
    }}"""
}

# The report as `json.dumps(report, indent=2)` wrote it: keys in insertion
# order, not sorted.
proc render_report(host: Str, options: Options, image: Str?, products: List[Check], package_hash: Str, entries: Int, checks: List[Check]) [error] -> Result[Str, Error] {
  let platform = if options.linux { json.encode(options.linux_platform)? } else { "null" }
  let docker_image = if image != null { json.encode(image)? } else { "null" }
  let product_lines = [f"    {json.encode(product.name)?}: {json.encode(product.stdout_sha256)?}" for product in products]
  let check_blocks = [check_entry(check)? for check in checks]
  f"""{{
  "host": {json.encode(host)?},
  "linux": {if options.linux { "true" } else { "false" }},
  "linux_platform": {platform},
  "docker_image_id": {docker_image},
  "product_sha256": {{
{product_lines.join(",\n")}
  }},
  "core_archive_sha256": {json.encode(package_hash)?},
  "core_entries": {entries},
  "checks": {{
{check_blocks.join(",\n")}
  }}
}}
"""
}

# The expected standard output of the steps that have one.
pure expected_stdout(name: Str) -> Str? {
  match name {
    "xsh" => "'a b'\n"
    "xshi" => ""
    "xsht_check" => ""
    "core_module_check" => ""
    "core_ls" => "payload.txt\n"
    "core_cat" => "portable\n"
    "system_report_version" => "system-report schema v1\n"
    else => null
  }
}

# Whether `text` is the single timing line that `xsht check` writes when it succeeds.
pure is_check_summary(text: Bytes) -> Bool {
  let line = text.utf8() ?? ""
  line.starts_with("xsht check: ") and line.lines().len() == 1 and line.ends_with("\n")
}

# Runs every step of the smoke test, writes the report and prints the tally.
proc smoke(options: Options, root: Path, scratch: Path) [fs, process, env, io, error] {
  let products = [Check(name:, status: 0, stdout_sha256: hash.sha256(fp"{options.bin_dir}/{name}".resolve()?)?.hex(), stderr_sha256: "") for name in PRODUCTS]
  let package = options.core_archive.resolve()?
  let package_hash = hash.sha256(package)?.hex()
  validate_core_sidecar(root, package)

  let ctx = cd (root) { context.create()? }?
  let manifest = fp"{scratch}/applets.json"
  manifest.write(release.applet_manifest(ctx)?)
  var expected = expected_core_entries(fp"{root}/core")?
  let scripts = expected.len()
  expected["core/applets.json"] = Expected(manifest, 0o644)
  validate_core_archive(package, expected, scratch)

  let bundle = fp"{scratch}/bundle"
  bundle.mkdir()
  for name in PRODUCTS {
    let source = fp"{options.bin_dir}/{name}".resolve()?
    fs.install(source, fp"{bundle}/{name}", fs.stat(source, follow_symlinks: true)?.mode.bit_and(0o7777))
  }

  archive.extract(package, bundle, .Tar, compression: .Xz)
  fp"{bundle}/payload.txt".write("portable\n")
  fp"{bundle}/smoke.xsh".write("proc main() [io] { print shlex.quote(\"a b\") }\n")
  let unrelated = fp"{bundle}/unrelated-workdir"
  unrelated.mkdir()

  let linux = options.linux
  let binary = {
    xsh: if linux { "/bundle/xsh" } else { f"{bundle}/xsh" },
    xshi: if linux { "/bundle/xshi" } else { f"{bundle}/xshi" },
    xsht: if linux { "/bundle/xsht" } else { f"{bundle}/xsht" },
  }
  let packaged_report = if linux { "/bundle/core/system-report" } else { f"{bundle}/core/system-report" }
  var steps = [
    Step(name: "xsh", argv: [binary.xsh, "smoke.xsh"], workdir: bundle),
    Step(name: "xshi", argv: [binary.xshi, "--no-config", "-c", "print \"ok\""], workdir: bundle),
    Step(name: "xsht_check", argv: [binary.xsht, "check", "smoke.xsh"], workdir: bundle),
    Step(name: "xsht_api", argv: [binary.xsht, "api", "summary", "--format", "jsonl"], workdir: bundle),
    Step(name: "core_module_check", argv: [binary.xsht, "check", "core/getty"], workdir: bundle),
    Step(name: "core_ls", argv: [binary.xsh, "core/ls", "payload.txt"], workdir: bundle),
    Step(name: "core_cat", argv: [binary.xsh, "core/cat", "payload.txt"], workdir: bundle),
    Step(name: "system_report_version", argv: [binary.xsh, packaged_report, "--", "--version"], workdir: unrelated),
  ]
  if linux {
    steps += [Step(name: "system_report_identity", argv: [binary.xsh, packaged_report, "--", "--section", "identity", "--json"], workdir: unrelated)]
  }

  var checks: List[Check] = []
  var live_identity: Any = null
  for step in steps {
    let status = if step.name == "xshi" { 1 } else { 0 }
    let ran = run_product(step.argv, bundle, step.workdir, linux, options.linux_platform, status)?
    let want = expected_stdout(step.name)
    if want != null and ran.stdout != bytes.from_text(want) {
      return Err(SmokeError.Failed(f"{step.name} stdout differs: {ran.stdout.utf8() ?? "(not text)"}"))
    }

    # `xsht check` ends with its one-line timing summary on standard error.
    let summary_only = step.name in ["xsht_check", "core_module_check"] and is_check_summary(ran.stderr)
    let disabled_stub = step.name == "xshi" and ran.stderr == bytes.from_text(XSHI_DISABLED)
    if (!ran.stderr.is_empty() and !summary_only and !disabled_stub) or (step.name == "xshi" and !disabled_stub) {
      return Err(SmokeError.Failed(f"{step.name} wrote stderr: {ran.stderr.utf8() ?? "(not text)"}"))
    }

    if step.name == "xsht_api" {
      let summary = json.decode(ran.stdout.utf8()?.lines()[0])?.require(ApiSummary)?
      if summary.standard_modules < 35 {
        return Err(SmokeError.Failed("xsht api omitted standard modules"))
      }
    }

    if step.name == "system_report_identity" {
      let parsed = try { json.decode(ran.stdout as Str)?.require(LiveReport)? }
      guard let report = parsed else {
        return Err(SmokeError.Failed("packaged system-report did not collect live identity"))
      }

      let identity = try { report.identity.require(Section)? }
      let state = if let Ok(section) = identity { section.status.state } else { "" }
      if report.schema_version != 1 or report.source_mode != "live_linux" or state not in ["complete", "partial"] or report.cpu.status.state != "not_requested" {
        return Err(SmokeError.Failed("packaged system-report did not collect live identity"))
      }

      live_identity = report.identity
      fp"{bundle}/saved-identity.json".write(ran.stdout)
    }

    checks += [Check(name: step.name, status:, stdout_sha256: ran.stdout.sha256().hex(), stderr_sha256: ran.stderr.sha256().hex())]
  }

  if linux {
    let replayed = run_product([binary.xsh, packaged_report, "--", "--from", "/bundle/saved-identity.json", "--section", "identity", "--json"], bundle, unrelated, linux, options.linux_platform, 0)?
    let replay = try { json.decode(replayed.stdout as Str)?.require(ReplayReport)? }
    guard let again = replay else {
      return Err(SmokeError.Failed("packaged system-report replay differs from saved identity"))
    }

    if again.schema_version != 1 or again.identity != live_identity or again.cpu.status.state != "not_requested" or !replayed.stderr.is_empty() {
      return Err(SmokeError.Failed("packaged system-report replay differs from saved identity"))
    }

    checks += [Check(name: "system_report_replay", status: 0, stdout_sha256: replayed.stdout.sha256().hex(), stderr_sha256: replayed.stderr.sha256().hex())]
  }

  let image: Str? = if linux {
    let format = "{{.Id}}"
    run.text docker image inspect --format $format xsh-test |> trim()
  } else {
    null
  }
  let uname = system.uname()?
  let report = render_report(f"{uname.sysname}-{uname.release}-{uname.machine}", options, image, products, package_hash, scripts, checks)?
  options.out.parent().mkdir()
  options.out.write(report)
  print f"passed {checks.len()} isolated checks; {scripts} packaged core scripts"
}

proc main(...argv: List[Str]) [fs, process, env, io, error] {
  let options: Options = cli.parse(
    argv,
    {
      bin_dir: {form: "--bin-dir DIR", kind: "Path", required: true},
      core_archive: {form: "--core-archive PATH", kind: "Path", required: true},
      out: {form: "--out PATH", kind: "Path", required: true},
      linux: {form: "--linux", default: false},
      linux_platform: {form: "--linux-platform PLATFORM", default: "linux/arm64"},
    },
  )?
  let root = context.require_root()?
  var failed = false
  tempdir scratch {
    let outcome = smoke(options, root, scratch)
    if let Err(problem) = outcome {
      eprint $problem.message
      failed = true
    }
  }

  exit 1 when failed
}
