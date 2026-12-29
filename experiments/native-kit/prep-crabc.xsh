##! Extract the exact locked Crabc input before either proof container starts.
use locks
use safe_extract

const sha = "2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888"
const revision = "d783a6435c41f0878d7556039c93f2fdb12867ba"
const triple = "x86_64-unknown-linux-musl"
proc main(...args: List[Str]) {
  guard args.len() == 2 else { fail "CRABC_ARCHIVE DEST" }
  let path = fp"{args[0]}".resolve()?
  let dest = fp"{args[1]}"
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and
    fs.stat(path)?.size == 2000916 and hash.sha256(path)?.hex() == sha and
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
