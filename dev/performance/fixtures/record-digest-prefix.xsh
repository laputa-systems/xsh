type DigestPid = {digest: Digest, pid: Int}
proc make_rec(blob: Bytes) -> Result[DigestPid] {
  let r = {digest: blob.sha512(), pid: process.current_pid()?}
  Ok(r)
}
let r = make_rec(Path(args[0]).read_bytes()?)?
assert r.pid > 0
print r.digest.hex()
