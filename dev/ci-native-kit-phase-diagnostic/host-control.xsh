##! Rootful-runner preflight and receipt ownership restoration for the two independent consumers.
use transport_archived as transport_host

proc main(...argv: List[Str]) {
  guard argv.len() == 1 and argv[0] in ["preflight", "receipts"] else { fail "expected preflight or receipts" }
  if argv[0] == "preflight" {
    transport_host.rootful()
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
