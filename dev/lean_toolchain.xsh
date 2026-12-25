##! Installs the official Lean release that `formal/lean-sources.lock.json` pins.
##!
##! Usage: lean_toolchain.xsh -- TARGET DEST. TARGET names the lock entry, and DEST is a new directory
##! that receives `bin/lean` and `bin/lake`. DEST appears only when the archive has the pinned size and
##! SHA-256, has unpacked to its end, and its `lean` reports the version and target of the lock.
##!
##! The lock has the format of Buildlib's source locks.

use stdlib.source_locks

## A lock, an archive or a toolchain that is not the pinned release.
export error LeanToolchainError = Mismatch(detail: Str)

const MAX_UNPACKED: UInt = 4GiB

## The lock entry for `target`, whose version `pinned`, the text of a `lean-toolchain` file, must name.
export proc select(lock: Path, pinned: Str, target: Str) [fs, error] -> Result[source_locks.Input, Error] {
  for entry in source_locks.load_sources(lock)? {
    continue unless entry.name == target
    guard entry.target == target and entry.size != null else {
      return Err(LeanToolchainError.Mismatch(detail: f"{lock}: {target} needs its own target and a size"))
    }
    guard pinned == f"leanprover/lean4:v{entry.version}\n" else {
      return Err(LeanToolchainError.Mismatch(detail: f"lean-toolchain names {pinned.trim()}, {lock} pins {entry.version}"))
    }
    return Ok(entry)
  }
  Err(LeanToolchainError.Mismatch(detail: f"{lock} pins no Lean for {target}"))
}

## Unpacks the release `file` of `entry`, checks its toolchain and moves it to `dest`.
export proc install(entry: source_locks.Input, file: Path, dest: Path) [fs, process, error] -> Result[Unit, Error] {
  guard !dest.exists() else {
    return Err(LeanToolchainError.Mismatch(detail: f"{dest} already exists"))
  }
  let parent = dest.parent()
  parent.mkdir()
  let staging = fs.tempdir_in(parent)?
  let unpacked = fp"{staging.host_path()?}/unpacked"
  archive.extract(file, unpacked, .Tar, compression: .Zstd, strip_components: 1, max_output: MAX_UNPACKED)
  for name in ["lean", "lake"] {
    let tool = fp"{unpacked}/bin/{name}"
    guard fs.stat(tool, follow_symlinks: false)?.kind == "file" else {
      return Err(LeanToolchainError.Mismatch(detail: f"{file} has no regular file bin/{name}"))
    }
  }
  let lean = fp"{unpacked}/bin/lean"
  let reported = run.text $lean --version
  guard reported.starts_with(f"Lean (version {entry.version}, {entry.name}, ") else {
    return Err(LeanToolchainError.Mismatch(detail: f"the archive holds {reported.trim()}, not {entry.version} for {entry.name}"))
  }
  unpacked.rename(to: dest)
  Ok()
}

proc main(target: Str, dest: Path) [fs, net, process, error, io] {
  let entry = select(p"formal/lean-sources.lock.json", p"formal/lean-toolchain".read_text()?, target)?
  let parent = dest.parent()
  parent.mkdir()
  let download = fs.tempdir_in(parent)?
  let file = fp"{download.host_path()?}/lean.tar.zst"
  let _ = source_locks.fetch_input(entry, file)?
  install(entry, file, dest)
  print f"Lean {entry.version} for {target} in {dest}"
}
