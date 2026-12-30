##! Extract the exact locked Crabc input before the producer or proof container starts.
use locks
use safe_extract

const historical_sha = "2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888"
const historical_revision = "d783a6435c41f0878d7556039c93f2fdb12867ba"
const triple = "x86_64-unknown-linux-musl"
proc main(...args: List[Str]) {
  guard args.len() in [2, 5] else { fail "CRABC_ARCHIVE DEST [SHA256 SIZE REVISION]" }
  let sha = if args.len() == 5 { args[2] } else { historical_sha }
  let size = if args.len() == 5 { args[3].parse_int() ?? 0 } else { 2000916 }
  let revision = if args.len() == 5 { args[4] } else { historical_revision }
  guard rx"^[0-9a-f]{64}$".matches(sha) and rx"^[0-9a-f]{40}$".matches(revision) and size > 0 else { fail "invalid locked Crabc identity" }
  let path = fp"{args[0]}".resolve()?
  let dest = fp"{args[1]}"
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and
    fs.stat(path)?.size == size and hash.sha256(path)?.hex() == sha and
    !dest.exists(follow_symlinks: false) else { fail "wrong Crabc input or existing destination" }
  safe_extract.extract(path, dest)?
  let tree = fp"{dest}/crabc-static-{triple}"
  for name in ["sysroot/share/crabc/manifest.json", "sysroot/usr/include/stdio.h", "sysroot/usr/lib/rcrt1.o",
               "sysroot/usr/lib/crti.o", "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libc.a",
               "sysroot/usr/lib/libcrabc-builtins.a", "unwind/libcrabc-unwind.a"] {
    guard fs.stat(fp"{tree}/{name}")?.kind == "file" else { fail f"Crabc product missing {name}" }
  }
  guard hash.sha256(path)?.hex() == sha else { fail "Crabc archive changed during extraction" }
  print f"Crabc verified: {revision} {sha}"
}
