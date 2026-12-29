##! Holds a flock whose inode number matches an open descriptor on another
##! mount, runs the reference and candidate `lslocks` against it from a user
##! namespace, and reports both outputs as hex in one JSON line.
##! `xsh lslocks-mount-keeper.xsh ROOT MODE XSH LSLOCKS REFERENCE`: MODE `fallback`
##! (the lock sits on a mount whose name is not UTF-8, and the keeper is not
##! dumpable) or `second`. It waits for a line on its original standard input,
##! then unmounts both filesystems.
##!
##! XSH has no prctl(PR_SET_DUMPABLE). The kernel clears the flag whenever the
##! effective UID changes, so `fallback` mode switches to an unprivileged UID
##! and back. That leaves the flag at fs.suid_dumpable, which hides
##! /proc/PID/fd from a process in another user namespace for the values 0 and 2.

const digits = "0123456789abcdef"
const unprivileged = 65534

pure hex(data: Bytes) -> Str {
  var text = ""
  for i in range(data.len()) {
    let value = data.byte_at(i) ?? 0
    text += digits[value / 16..value / 16 + 1] + digits[value % 16..value % 16 + 1]
  }
  text
}

proc make_undumpable() [process, error] {
  unix.set_resuid(real: null, effective: unprivileged, saved: null)?
  unix.set_resuid(real: null, effective: 0, saved: null)?
}

proc main(root: Path, mode: Str, xsh_bin: Path, script: Path, oracle: Path) [fs, io, process, env, error] {
  fail f"unknown mode {mode}" when mode not in ["fallback", "second"]
  let first = bytes.concat([root.bytes(), b"/first"]) as Path
  let second = bytes.concat([root.bytes(), if mode == "fallback" { b"/mount-\xff" } else { b"/second" }]) as Path
  var mounted: List[Path] = []
  defer {
    for directory in mounted { linux.umount(directory)? }
  }
  for directory in [first, second] {
    directory.mkdir()?
    linux.mount(b"tmpfs", directory, fstype: "tmpfs")?
    mounted = [directory, @mounted]
  }
  let wrong_path = bytes.concat([first.bytes(), b"/wrong"]) as Path
  let locked_path = bytes.concat([second.bytes(), b"/locked"]) as Path
  wrong_path.write("", 0o600)?
  locked_path.write("locked data", 0o600)?
  assert fs.stat(wrong_path)?.ino == fs.stat(locked_path)?.ino
  let wrong = unix.open_fd(wrong_path, write: true)?
  defer unix.close_fd(wrong)
  let locked = unix.open_fd(locked_path, write: true)?
  defer unix.close_fd(locked)
  let control = unix.duplicate_fd(0)?
  defer unix.close_fd(control)
  unix.dup_fd(wrong, 0)?
  # Standard input cannot be closed, so give it back its pipe before the unmount.
  defer unix.dup_fd(control, 0)
  let held = fs.lock(locked_path)?
  defer fs.unlock(held)
  if mode == "fallback" { make_undumpable()? }
  let lslocks_args = ["-p", f"{process.current_pid()?}", "-n", "-o", "PATH,SIZE"]
  let reference = env ({LC_ALL: "C"}) {
    run.capture --bytes --timeout=10s /usr/bin/unshare -U -r $oracle @lslocks_args
  }?
  let candidate = env ({LC_ALL: "C"}) {
    run.capture --bytes --timeout=10s /usr/bin/unshare -U -r $xsh_bin $script -- @lslocks_args
  }?
  io.write_stdout(json.encode({
    pid: process.current_pid()?,
    reference: hex(reference.stdout),
    candidate: hex(candidate.stdout),
    reference_error: hex(reference.stderr),
    candidate_error: hex(candidate.stderr),
    reference_status: reference.status.exit_code()?,
    candidate_status: candidate.status.exit_code()?,
  })? + "\n")
  io.flush_stdout()
  # Poll in short turns: a blocking read would defer a TERM, and the unmounts with it.
  var events: List[Str] = []
  while events.is_empty() { events = unix.poll_fd(control, ["readable"], timeout_ms: 200)? }
  let _ = unix.read_fd(control, 128)?
}
