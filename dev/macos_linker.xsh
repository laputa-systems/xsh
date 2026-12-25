##! The pinned mold that links macOS debug and verification builds.
##!
##! A debug or verification Cargo step for the macOS target links with the mold
##! that `dev/tools.lock.json` pins. Coverage, release, dist and install
##! steps keep Apple's ld. `XSH_DEV_LINKER=system` keeps every step on it.
##!
##! The step finds a `cc` ahead of the system's on PATH that selects mold for
##! the links rustc makes. Cargo rebuilds every crate whose linker or Rust flags
##! change, so either setting would compile again what the `cargo dev` launcher
##! has just built. kache keys a link by the text of that `cc`, which names the
##! pinned mold, so the two linkers never share a cached link.
use stage_contract as contract

## The variable that selects the linker: unset for the pinned mold, or `system`.
export const variable = "XSH_DEV_LINKER"

const triple = "aarch64-apple-darwin"

const threads = 4

## A linker the environment cannot provide.
export error LinkerError = UnknownLinker(value: Str) | Unavailable(detail: Str)

pure cargo_profile(argv: List[Str]) -> Str {
  for index in range(argv.len()) {
    break when argv[index] == "--"
    return "release" when argv[index] in ["--release", "-r"]
    return argv[index + 1] when argv[index] == "--profile" and index + 1 < argv.len()
  }
  "dev"
}

## Whether a step is a macOS build that mold may link.
export pure links_with_mold(spec: contract.CommandSpec) -> Bool {
  return false unless spec.executable == "cargo" and spec.target == triple
  return false when spec.stage.starts_with("dist") or spec.stage.starts_with("coverage")

  cargo_profile(spec.argv) in ["dev", "verification"]
}

# The install directory of the locked mold: buildlib's cache entry, or the
# directory that holds the `ld64.mold` on PATH. Both are named by the digest of
# the archive they came from.
proc installed_mold(root: Path) [fs, process, env, error] -> Result[Path, Error] {
  let lock = json.read(fp"{root}/dev/tools.lock.json")?
  let digest = json.get(lock, ["tools", "mold", "assets", triple, "sha256"])?.require(Str)?
  let cache_home = env.get_or("XDG_CACHE_HOME", "")?.trim()
  let cache = if cache_home == "" { fp"{env.get_or("HOME", "")?}/.cache" } else { fp"{cache_home}" }
  let cached = fp"{cache}/laputa-tools/mold/{digest}"
  return cached when cached.exists()
  if let Ok(found) = process.which("ld64.mold") {
    let directory = found.resolve()?.parent().parent()
    return directory when directory.name() == digest
  }

  Err(LinkerError.Unavailable(detail: f"the locked mold {digest} is not installed"))
}

# The digest buildlib recorded for `bin/mold` when it unpacked the locked archive.
proc recorded_digest(directory: Path) [fs, error] -> Result[Str, Error] {
  for line in fp"{directory}/.buildlib-manifest".read_lines()? {
    let fields = line.fields()
    return fields[3] when fields.len() == 5 and fields[0] == "f" and fields[4] == "bin/mold"
  }

  Err(LinkerError.Unavailable(detail: f"{directory} records no digest for bin/mold"))
}

# rustc hides the warnings Apple's ld gives for C objects built for a newer macOS
# and for repeated libraries, but not the same warnings from mold, so `-w` does.
pure driver_text(compiler: Path, mold: Path) -> Str {
  f"""#!/bin/sh
[ -n "${{CARGO_CRATE_NAME-}}" ] || exec '{compiler}' "$@"
exec '{compiler}' '--ld-path={mold}' -Wl,--threads={threads},-w "$@"
"""
}

# The directory of the `cc` that links with the locked mold. Mold is hashed
# once for each state of its file, which the directory's name identifies.
proc prepare_driver(root: Path) [fs, process, env, error] -> Result[Path, Error] {
  let installed = installed_mold(root)?
  let mold = fp"{installed}/bin/mold"
  let state = fs.stat(mold)?
  let directory = fp"{root}/.work/tmp/macos-linker/{state.ino}-{state.size}-{state.ctime_ns}"
  let driver = fp"{directory}/cc"
  let text = driver_text(process.which("cc")?, fp"{installed}/bin/ld64.mold")
  return directory when driver.exists() and driver.read_text()? == text

  let expected = recorded_digest(installed)?
  let actual = hash.sha256(mold)?.hex()
  guard actual == expected else {
    return Err(LinkerError.Unavailable(detail: f"{mold} has SHA-256 {actual}, not {expected}"))
  }
  directory.mkdir()
  let staging = fs.tempdir_in(directory)?
  let staged = fp"{staging.host_path()?}/cc"
  staged.write(text, mode: 0o755)
  staged.rename(to: driver, overwrite: true)
  directory
}

proc report_system_linker(spec: contract.CommandSpec, reason: Str) [io] -> Str? {
  eprint f"[{spec.stage} target={spec.target}] linking with Apple's ld: {reason}"
  null
}

## The PATH a step runs under to link with the locked mold, or null to keep the
## system's linker. A mold that is missing or altered is reported on standard
## error, and the step links with Apple's ld.
export proc search_path(spec: contract.CommandSpec) [fs, process, env, error, io] -> Result[Str?, Error] {
  return null unless links_with_mold(spec)
  let choice = env.get_or(variable, "")?.trim()
  guard choice in ["", "system"] else {
    return Err(LinkerError.UnknownLinker(value: choice))
  }
  return null when choice == "system"

  match prepare_driver(spec.cwd) {
    Ok(directory) => f"{directory}:{env.get_or("PATH", "")?}"
    Err(LinkerError.Unavailable {detail}) => report_system_linker(spec, detail)
    Err(failure) => report_system_linker(spec, failure.message)
  }
}
