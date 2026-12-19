##! Install the Buildlib-locked Lean archive into a fresh runner directory.

use locks
use safe_extract

error LeanSetupError = Invalid

const MAX_ARCHIVE_BYTES = 750000000
const MAX_PAYLOAD_BYTES = 4 * 1024 * 1024 * 1024

proc check_layout(members: List[safe_extract.Member]) -> Result[Unit, Error] {
  if members.is_empty() {
    return Err(LeanSetupError.Invalid("empty Lean archive"))
  }
  let root = members[0].name.split("/")[0]
  if !root.starts_with("lean-") {
    return Err(LeanSetupError.Invalid("unexpected Lean archive root"))
  }
  var bytes = 0
  for member in members {
    if member.name != root and !member.name.starts_with(f"{root}/") {
      return Err(LeanSetupError.Invalid("multiple roots in Lean archive"))
    }
    if member.size > MAX_PAYLOAD_BYTES - bytes {
      return Err(LeanSetupError.Invalid("Lean archive exceeds its unpacked size limit"))
    }
    bytes += member.size
  }
  Ok()
}

proc main(lock: Path, toolchain: Path, target: Str, work: Path) -> Result[Unit, Error] {
  let suffix = match target {
    "aarch64-unknown-linux-gnu" => "linux_aarch64"
    "x86_64-unknown-linux-gnu" => "linux"
    else => { return Err(LeanSetupError.Invalid(f"unsupported Lean host: {target}")) }
  }
  let source = locks.find_input(locks.load_sources(lock)?, target)?
  if source.target != target {
    return Err(LeanSetupError.Invalid("Lean lock target disagrees with host"))
  }
  if toolchain.read_text()? != f"leanprover/lean4:v{source.version}\n" {
    return Err(LeanSetupError.Invalid("formal/lean-toolchain disagrees with Lean source lock"))
  }
  let size = source.size ?? 0
  if size <= 0 or size > MAX_ARCHIVE_BYTES {
    return Err(LeanSetupError.Invalid("Lean source lock lacks a bounded archive size"))
  }
  let root = f"lean-{source.version}-{suffix}"
  let archive = fp"{work}/{root}.tar.zst"
  let out = fp"{work}/unpacked"
  let _ = locks.fetch_input(source, archive)?
  safe_extract.extract(archive, out, accept: check_layout)?
  let bin = fp"{out}/{root}/bin"
  if !fp"{bin}/lean".is_file()? or !fp"{bin}/lake".is_file()? {
    return Err(LeanSetupError.Invalid("Lean archive does not contain its expected lean and lake binaries"))
  }
  archive.remove()?
  print bin.display()
  Ok()
}
