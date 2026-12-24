use support.util_linux as ul
use support.uu

type Holder = {pid: Int, inode: Int, device: Str}
type Barrier = {holder_pid: Int, inode: Int, reference_row: Str, candidate_row: Str}
type ExitCodes = {reference: Int, candidate: Int}

proc reply(payload: Str) [error] -> Result[Any, Error] {
  let value = json.decode(payload)?
  if let Ok(failure) = json.get(value, ["error"]) {
    return Err(error.failure(failure.require()?))
  }
  Ok(value)
}

proc observation(s: uu.Scene, args: List[Path], label: Str, code: Int) [fs, error] -> Result[ul.Observed, Error] {
  let termination = if code < 0 { ul.Signaled(-code) } else { .Exited(code) }
  Ok({util: "lslocks", args: [word.display() for word in args], termination: termination,
    stdout: uu.at(s, f"{label}.stdout").read_bytes()?, stderr: uu.at(s, f"{label}.stderr").read_bytes()?})
}

test test_util_linux_lslocks_owner_exit_after_both_kernel_snapshots { |ctx|
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let target = uu.at(s, "owner-disappears-during-collection")
  let owner = ul.start_helper(s, "lock-keeper",
    ["hold", "posix--w", target.display(), "none"])?
  defer ul.stop_keeper(owner)
  let held = json.decode(owner.ready)?.require(Holder)?
  assert fs.stat(target)?.ino == held.inode
  let options = [p"--json", p"--pid", fp"{held.pid}", p"--output", p"PID,INODE,PATH"]
  let reference_words = ul.reference_argv(s, "lslocks", options)?
  let candidate_words = uu.argv(s, "lslocks", options)?
  let observer = ul.start_helper(s, "owner-exit-observer", [
    s.root.display(), f"{held.pid}", f"{held.inode}", held.device, f"{reference_words.len()}",
    @[word.display() for word in reference_words], @[word.display() for word in candidate_words],
  ])?
  defer ul.stop_keeper(observer)
  let barrier = reply(observer.ready)?.require(Barrier)?
  assert barrier.holder_pid == held.pid and barrier.inode == held.inode
  assert f" {held.pid} " in barrier.reference_row and f" {held.pid} " in barrier.candidate_row
  ul.keeper_send(owner, "DONE")
  ul.finish_keeper(owner)
  assert ! fp"/proc/{held.pid}".exists()?
  for line in p"/proc/locks".read_lines()? {
    let fields = line.fields()
    assert fields.len() < 6 or fields[4] != f"{held.pid}" or ! fields[5].ends_with(f":{held.inode}")
  }
  ul.keeper_send(observer, "RESUME")
  let completed = reply(ul.keeper_receive(observer)?)?.require(ExitCodes)?
  ul.finish_keeper(observer)
  let reference = observation(s, options, "reference", completed.reference)?
  let candidate = observation(s, options, "candidate", completed.candidate)?
  assert reference.termination == ul.Exited(0), reference.stderr as Str
  assert reference.stderr == b""
  let rows = json.get(json.decode(reference.stdout as Str)?, ["locks"])?.require(List[Any])?
  assert rows.len() == 1
  assert json.get(rows[0], ["pid"])?.require(Int)? == held.pid
  assert json.get(rows[0], ["inode"])?.require(Int)? == held.inode
  assert json.get(rows[0], ["path"])?.require(Str)? != target.display()
  assert reference == candidate, candidate.stdout.utf8() ?? "candidate output is not UTF-8"
}
