##! Rootful-runner preflight and receipt ownership restoration for the two independent consumers.
use transport_host

proc main(...argv: List[Str]) {
  guard argv.len() == 1 and argv[0] in ["preflight", "receipts", "acquisition-start", "acquisition-end"] else { fail "expected preflight, receipts or acquisition marker" }
  if argv[0] == "preflight" {
    transport_host.rootful()
  } else if argv[0] in ["acquisition-start", "acquisition-end"] {
    let directory = fp"{e"KIT_HOST"?}/receipts"
    guard directory.resolve()? == directory and fs.stat(directory, follow_symlinks: false)?.kind == "dir" else { fail "invalid acquisition receipt directory" }
    let marker = fp"{directory}/{argv[0]}.txt"
    guard !marker.exists(follow_symlinks: false) else { fail "duplicate acquisition marker" }
    let stamp = transport_host.checked(["date", "+%s%N"])?.stdout.utf8()?.trim()
    guard rx"^[0-9]+$".matches(stamp) else { fail "invalid acquisition wall timestamp" }
    marker.write(stamp + "\n", mode: 0o400)
  } else {
    let directory = fp"{e"KIT_HOST"?}/receipts"
    if directory.exists(follow_symlinks: false) {
      guard fs.stat(directory, follow_symlinks: false)?.kind == "dir" and directory.resolve()? == directory else {
        fail "receipt destination is not the expected canonical directory"
      }
      let uid = transport_host.checked(["id", "-u"])?.stdout.utf8()?.trim()
      let gid = transport_host.checked(["id", "-g"])?.stdout.utf8()?.trim()
      guard rx"^[0-9]+$".matches(uid) and rx"^[0-9]+$".matches(gid) else { fail "invalid receipt owner identity" }
      let _ = transport_host.checked(["sudo", "chown", "-R", f"{uid}:{gid}", directory.display()])?
    }
  }
}
