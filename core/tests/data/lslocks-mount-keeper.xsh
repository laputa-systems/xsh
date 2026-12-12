##! Mounts two tmpfs directories under ROOT whose first files share an inode
##! number, holds an exclusive flock on the second mount's file while
##! descriptor 0 points at the first mount's file, and compares the PATH and
##! SIZE that the reference lslocks and the candidate report for this process.
##! In fallback mode the second mount's name is not UTF-8 and the process is
##! not dumpable, so neither lslocks can read its descriptors. Prints one JSON
##! line with both outputs in hex and waits for a line on its original stdin.
##!
##! usage: lslocks-mount-keeper.xsh ROOT fallback|second XSH LSLOCKS_XSH

const hex_digits = "0123456789abcdef"

proc hex(data: Bytes) -> Str {
  var text = ""
  for byte in data {
    text = text + hex_digits[byte / 16..byte / 16 + 1] + hex_digits[byte % 16..byte % 16 + 1]
  }
  text
}

type Observed = {stdout: Str, stderr: Str, status: Int}

## Runs argv under a new user namespace mapped to root, capturing its output.
proc observe(root: Path, name: Str, argv: List[Path]) [fs, process, error] -> Result[Observed, Error] {
  let stdout = fp"{root}/{name}.stdout"
  let stderr = fp"{root}/{name}.stderr"
  let words = [p"/usr/bin/unshare", p"-U", p"-r", @argv]
  let plan = process.command_argv(words[0], words, root, {LC_ALL: "C", TZ: "UTC"}, b"", stdout, stderr, timeout: 10s)
  let status = process.run(plan)?
  let observed = {stdout: hex(stdout.read_bytes()?), stderr: hex(stderr.read_bytes()?), status: status.exit_code() ?? -1}
  stdout.remove()
  stderr.remove()
  Ok(observed)
}

cli main(root: Path, mode: Str, xsh: Path, lslocks: Path) {
  guard mode in ["fallback", "second"] else { fail "mode must be fallback or second" }
  let second_name = if mode == "fallback" { b"mount-\xff" } else { b"second" }
  let mounts = [fp"{root}/first", bytes.concat([root.bytes(), b"/", second_name]) as Path]
  var mounted: List[Path] = []
  defer {
    var index = mounted.len() - 1
    while index >= 0 {
      linux.umount(mounted[index])
      index = index - 1
    }
  }
  for directory in mounts {
    directory.mkdir()
    linux.mount(b"tmpfs", directory, fstype: "tmpfs")?
    mounted += [directory]
  }
  let wrong = unix.open_fd(fp"{mounts[0]}/wrong", write: true, flags: ["create"], mode: 0o600)?
  defer unix.close_fd(wrong)
  let locked = unix.open_fd(fp"{mounts[1]}/locked", write: true, flags: ["create"], mode: 0o600)?
  defer unix.close_fd(locked)
  let _ = unix.write_fd(locked, b"locked data")?
  assert fs.stat(fp"{mounts[0]}/wrong")?.ino == fs.stat(fp"{mounts[1]}/locked")?.ino
  let control = unix.duplicate_fd(0, min_fd: 3)?
  defer unix.close_fd(control)
  unix.dup_fd(wrong, 0)?
  unix.lock_fd(locked, "flock", "write")?
  if mode == "fallback" { linux.set_dumpable(false)? }
  let pid = process.current_pid()?
  let args = [p"-p", fp"{pid}", p"-n", p"-o", p"PATH,SIZE"]
  let reference = observe(root, "reference", [p"/usr/bin/lslocks", @args])?
  let candidate = observe(root, "candidate", [xsh, lslocks, p"--", @args])?
  io.write_stdout(json.encode({
    pid: pid,
    reference: reference.stdout,
    candidate: candidate.stdout,
    reference_error: reference.stderr,
    candidate_error: candidate.stderr,
    reference_status: reference.status,
    candidate_status: candidate.status,
  })? + "\n")
  io.flush_stdout()
  # Waiting in poll lets SIGTERM end the wait and still run the unmounts.
  let _ = unix.poll_fd(control, ["readable"], timeout_ms: -1)?
  let _ = unix.read_fd(control, 128)?
}
