##! Extract the exact locked Crabc input before either proof container starts.
use locks
use safe_extract

const sha = "313290822e228acd2decb339f97a7a994ba26d592451bac9305b561eda9db912"
const revision = "68c0a7d5c889d92267567d6aec0bfbe660ef5e1c"
const triple = "x86_64-unknown-linux-musl"
proc main(...args: List[Str]) {
  guard args.len() == 2 else { fail "CRABC_ARCHIVE DEST" }
  let path = fp"{args[0]}".resolve()?
  let dest = fp"{args[1]}"
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and
    fs.stat(path)?.size == 2005652 and hash.sha256(path)?.hex() == sha and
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
