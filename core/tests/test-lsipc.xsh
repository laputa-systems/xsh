use core.lib.gnu
use support.requires
use support.util_linux as ul
use support.util_linux_contexts as contexts
use support.uu

type LsipcPair = {reference: uu.Ran, candidate: uu.Ran}
type IpcResource = {
  kind: Str,
  id: Int?,
  name: Str?,
  lookup_name: Str?,
  owner_uid: Int,
  owner_gid: Int,
  creator_uid: Int,
  creator_gid: Int,
  creator_pid: Int,
  mode: Int,
  size: Int,
}
type KeeperReady = {pid: Int, owner_uid: Int, observer_uid: Int, resources: List[IpcResource]}
type SemaphoreElement = {value: Int, waiting_for_increase: Int, waiting_for_zero: Int, pid: Int}
type ApiObservation = {
  errno: Int?,
  value: Int?,
  waiting_for_increase: Int?,
  waiting_for_zero: Int?,
  pid: Int?,
}
type ApiReport = {before: Int, after: Int, observations: List[ApiObservation]}
type PosixMqueueAttributes = {maxmsg: Int, msgsize: Int, curmsgs: Int}
type PosixMqueueSnapshot = {
  uid: Int,
  gid: Int,
  mode: Int,
  size: Int,
  mtime_ns: Int,
  ctime_ns: Int,
  attributes: PosixMqueueAttributes,
}
type IpcKeeper = {handle: ul.Keeper, ready: KeeperReady}
type ResourceMode = {kind: Str, selector: Str, short_selector: Str, all_columns: Str}
type GlobalMode = {args: List[Str], resource: Str?}
type OptionAlias = {prefix: List[Str], long: List[Str], short: List[Str]}

const RESOURCE_MODES: List[ResourceMode] = [
  {kind: "sysv_queue", selector: "--queues", short_selector: "-q", all_columns: "KEY,ID,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,UID,USER,GID,GROUP,CTIME,USEDBYTES,MSGS,SEND,RECV,LSPID,LRPID"},
  {kind: "sysv_shmem", selector: "--shmems", short_selector: "-m", all_columns: "KEY,ID,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,UID,USER,GID,GROUP,CTIME,SIZE,NATTCH,STATUS,ATTACH,DETACH,COMMAND,CPID,LPID"},
  {kind: "sysv_semaphore", selector: "--semaphores", short_selector: "-s", all_columns: "KEY,ID,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,UID,USER,GID,GROUP,CTIME,NSEMS,OTIME"},
  {kind: "posix_mqueue", selector: "--posix-mqueues", short_selector: "-Q", all_columns: "NAME,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,MTIME"},
  {kind: "posix_shmem", selector: "--posix-shmems", short_selector: "-M", all_columns: "NAME,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,MTIME"},
  {kind: "posix_semaphore", selector: "--posix-semaphores", short_selector: "-S", all_columns: "NAME,OWNER,PERMS,CUID,CUSER,CGID,CGROUP,MTIME"},
]

const RESOURCE_KINDS = [
  "sysv_queue",
  "sysv_shmem",
  "sysv_semaphore",
  "posix_mqueue",
  "posix_shmem",
  "posix_semaphore",
]

const GLOBAL_MODES: List[GlobalMode] = [
  {args: ["--global", "--queues"], resource: "MSGMNI"},
  {args: ["--global", "--posix-mqueues"], resource: "MQUMNI"},
  {args: ["--global", "--shmems"], resource: "SHMMNI"},
  {args: ["--global", "--semaphores"], resource: "SEMMNI"},
  {args: ["--global", "--posix-shmems"], resource: null},
  {args: ["--global", "--posix-semaphores"], resource: null},
]

const GLOBAL_COLUMNS = "RESOURCE,DESCRIPTION,LIMIT,USED,USE%"

proc start_keeper(s: uu.Scene, kinds: List[Str]) [fs, process, env, net, time, error] -> Result[IpcKeeper, Error] {
  ul.require_private_namespace()
  var args = [
    "--owner-uid", "10001",
    "--owner-gid", "10001",
    "--observer-uid", "10002",
    "--observer-gid", "10002",
  ]
  for kind in kinds {
    args += ["--resource", kind]
  }
  let script = fp"{s.ctx.core_dir}/tests/fixtures/util-linux/ipc/keeper.py"
  let handle = ul.start_keeper(s, script:, args:)?
  let ready = json.decode(handle.ready)?.require(KeeperReady)?
  assert ready.owner_uid == 10001 and ready.observer_uid == 10002
  var expected_count = 0
  for kind in kinds {
    if kind.starts_with("sysv_") { expected_count += 3 } else { expected_count += 2 }
    let _ = resource_of(ready, kind)?
  }
  assert ready.resources.len() == expected_count
  for resource in ready.resources {
    assert resource.kind in kinds
    assert resource.creator_pid == ready.pid
    assert resource.owner_uid == ready.owner_uid
    assert resource.owner_gid == 10001
    assert resource.creator_uid in [ready.owner_uid, ready.observer_uid]
    assert resource.creator_gid in [10001, 10002]
    assert resource.size <= 1048576
  }
  Ok({handle: handle, ready: ready})
}

proc resource_of(ready: KeeperReady, kind: Str) [error] -> Result[IpcResource, Error] {
  for resource in ready.resources {
    return Ok(resource) when resource.kind == kind
  }
  Err(error.failure(f"fixture did not create {kind}"))
}

proc private_resource(ready: KeeperReady, kind: Str) [error] -> Result[IpcResource, Error] {
  for resource in ready.resources {
    return Ok(resource) when resource.kind == kind and resource.mode == 0o600
  }
  Err(error.failure(f"fixture did not create private {kind}"))
}

proc snapshot_resource_index(ready: KeeperReady, selected: IpcResource) [error] -> Result[Int, Error] {
  var index = 0
  for resource in ready.resources {
    return Ok(index) when resource == selected
    index += 1
  }
  Err(error.failure(f"fixture snapshot omitted {selected.kind}"))
}

proc observe_ipc_api(s: uu.Scene, uid: Int, operation: Str, identity: Str, index = 0) [fs, process, env, error] -> Result[ApiReport, Error] {
  assert uid in [10001, 10002]
  let output = fp"{s.root}/api-{uid}-{operation}.out"
  let errors = fp"{s.root}/api-{uid}-{operation}.err"
  let script = fp"{s.ctx.core_dir}/tests/data/util-linux/ipc/observe.xsh"
  let words = [
    p"/bin/setpriv",
    fp"--reuid={uid}",
    fp"--regid={uid}",
    p"--clear-groups",
    p"--bounding-set=-all",
    p"--inh-caps=-all",
    p"--ambient-caps=-all",
    p"--no-new-privs",
    p"--",
    s.ctx.xsh_bin,
    script,
    p"--",
    fp"{operation}",
    fp"{identity}",
    fp"{index}",
  ]
  let vars = {LC_ALL: "C", TZ: "UTC", XSH_MODULE_PATH: s.ctx.core_dir.display()}
  let plan = process.command_argv(p"/bin/setpriv", words, s.root, vars, b"", output, errors, timeout: 10s)
  let status = process.run(plan)?
  assert status.exited_with(0), errors.read_text()?
  assert errors.read_bytes()? == b""
  json.decode(output.read_text()?)?.require()
}

proc assert_api_reads(report: ApiReport, expected: ApiObservation) [error] {
  assert report.before == report.after, f"API call leaked a descriptor: {report.before} -> {report.after}"
  assert report.observations.len() == 8
  for observation in report.observations {
    assert observation == expected
  }
}

proc resource_args(mode: ResourceMode, resource: IpcResource) -> List[Str] {
  if resource.kind.starts_with("sysv_") {
    [mode.selector, "--id", f"{resource.id ?? -1}", "--output", "ID"]
  } else {
    [mode.selector, "--name", resource.lookup_name ?? "", "--output", "NAME"]
  }
}

proc keeper_snapshot(handle: ul.Keeper) [net, process, time, error] -> Result[Bytes, Error] {
  ul.keeper_send(handle, "snapshot")
  Ok(bytes.from_text(ul.keeper_receive(handle)?))
}

proc assert_seeded_activity(ready: KeeperReady, snapshot: Bytes) [error] {
  let document = json.decode(snapshot.utf8() ?? "")?
  var index = 0
  for resource in ready.resources {
    assert json.get(document, ["resources", index, "kind"])?.require(Str)? == resource.kind
    if resource.kind == "sysv_queue" {
      assert json.get(document, ["resources", index, "state", "qnum"])?.require(Str)? == "1"
      assert json.get(document, ["resources", index, "state", "cbytes"])?.require(Str)? == "14"
      assert json.get(document, ["resources", index, "state", "lspid"])?.require(Str)? == f"{ready.pid}"
      assert json.get(document, ["resources", index, "state", "lrpid"])?.require(Str)? == f"{ready.pid}"
      assert json.get(document, ["resources", index, "state", "stime"])?.require(Str)?.parse_int()? > 0
      assert json.get(document, ["resources", index, "state", "rtime"])?.require(Str)?.parse_int()? > 0
      assert json.get(document, ["resources", index, "state", "ctime"])?.require(Str)?.parse_int()? > 0
    } else if resource.kind == "sysv_shmem" {
      assert json.get(document, ["resources", index, "state", "size"])?.require(Str)? == "4096"
      assert json.get(document, ["resources", index, "state", "nattch"])?.require(Str)? == "1"
      assert json.get(document, ["resources", index, "state", "cpid"])?.require(Str)? == f"{ready.pid}"
      assert json.get(document, ["resources", index, "state", "lpid"])?.require(Str)? == f"{ready.pid}"
      assert json.get(document, ["resources", index, "state", "atime"])?.require(Str)?.parse_int()? > 0
      assert json.get(document, ["resources", index, "state", "dtime"])?.require(Str)?.parse_int()? > 0
      assert json.get(document, ["resources", index, "state", "ctime"])?.require(Str)?.parse_int()? > 0
    } else if resource.kind == "sysv_semaphore" {
      assert json.get(document, ["resources", index, "state", "nsems"])?.require(Str)? == "2"
      assert json.get(document, ["resources", index, "state", "values"])?.require(List[Int])? == [2, 3]
      assert json.get(document, ["resources", index, "state", "otime"])?.require(Str)?.parse_int()? > 0
      assert json.get(document, ["resources", index, "state", "ctime"])?.require(Str)?.parse_int()? > 0
    } else if resource.kind == "posix_mqueue" {
      assert json.get(document, ["resources", index, "state", "uid"])?.require(Int)? == resource.owner_uid
      assert json.get(document, ["resources", index, "state", "gid"])?.require(Int)? == resource.owner_gid
      assert json.get(document, ["resources", index, "state", "mode"])?.require(Int)? == resource.mode
      assert json.get(document, ["resources", index, "state", "attributes", "curmsgs"])?.require(Int)? == 1
      assert json.get(document, ["resources", index, "state", "mtime_ns"])?.require(Int)? > 0
      assert json.get(document, ["resources", index, "state", "ctime_ns"])?.require(Int)? > 0
    } else if resource.kind == "posix_shmem" {
      assert json.get(document, ["resources", index, "state", "uid"])?.require(Int)? == resource.owner_uid
      assert json.get(document, ["resources", index, "state", "gid"])?.require(Int)? == resource.owner_gid
      assert json.get(document, ["resources", index, "state", "mode"])?.require(Int)? == resource.mode
      assert json.get(document, ["resources", index, "state", "size"])?.require(Int)? == 4096
      assert json.get(document, ["resources", index, "state", "mtime_ns"])?.require(Int)? > 0
      assert json.get(document, ["resources", index, "state", "ctime_ns"])?.require(Int)? > 0
    } else if resource.kind == "posix_semaphore" {
      assert json.get(document, ["resources", index, "state", "uid"])?.require(Int)? == resource.owner_uid
      assert json.get(document, ["resources", index, "state", "gid"])?.require(Int)? == resource.owner_gid
      assert json.get(document, ["resources", index, "state", "mode"])?.require(Int)? == resource.mode
      assert json.get(document, ["resources", index, "state", "value"])?.require(Int)? == 1
      assert json.get(document, ["resources", index, "state", "mtime_ns"])?.require(Int)? > 0
      assert json.get(document, ["resources", index, "state", "ctime_ns"])?.require(Int)? > 0
    }
    index += 1
  }
}

proc first_snapshot_difference(before: Bytes, after: Bytes) [error] -> Result[Str, Error] {
  let before_document = json.decode(before.utf8() ?? "")?
  let after_document = json.decode(after.utf8() ?? "")?
  let before_lines = json.encode(before_document, pretty: true)?.split("\n")
  let after_lines = json.encode(after_document, pretty: true)?.split("\n")
  var index = 0
  while index < before_lines.len() and index < after_lines.len() {
    guard before_lines[index] == after_lines[index] else {
      return Ok(f"JSON line {index + 1}: before={before_lines[index]} after={after_lines[index]}")
    }
    index += 1
  }
  if before_lines.len() != after_lines.len() {
    let before_line = if index < before_lines.len() { before_lines[index] } else { "<end>" }
    let after_line = if index < after_lines.len() { after_lines[index] } else { "<end>" }
    return Ok(f"JSON line {index + 1}: before={before_line} after={after_line}")
  }
  Ok("no JSON line difference")
}

proc assert_snapshot_read_preserves_state(ready: KeeperReady, before: Bytes, after: Bytes, mqueue_read_indices: List[Int], read_started_ms: Int, read_finished_ms: Int, label: Str) [error] {
  let before_document = json.decode(before.utf8() ?? "")?
  let after_document = json.decode(after.utf8() ?? "")?
  let before_resources = json.get(before_document, ["resources"])?.require(List[Any])?
  let after_resources = json.get(after_document, ["resources"])?.require(List[Any])?
  assert before_resources.len() == ready.resources.len()
  assert after_resources.len() == ready.resources.len()
  var index = 0
  for resource in ready.resources {
    assert json.get(before_document, ["resources", index, "kind"])?.require(Str)? == resource.kind
    assert json.get(after_document, ["resources", index, "kind"])?.require(Str)? == resource.kind
    assert json.get(before_document, ["resources", index, "id"])?.require(Int?)? == resource.id
    assert json.get(after_document, ["resources", index, "id"])?.require(Int?)? == resource.id
    assert json.get(before_document, ["resources", index, "name"])?.require(Str?)? == resource.name
    assert json.get(after_document, ["resources", index, "name"])?.require(Str?)? == resource.name
    let before_state = json.get(before_document, ["resources", index, "state"])?
    let after_state = json.get(after_document, ["resources", index, "state"])?
    if resource.kind == "posix_mqueue" {
      let old = before_state.require(PosixMqueueSnapshot)?
      let new = after_state.require(PosixMqueueSnapshot)?
      assert old.uid == new.uid, f"{label} changed mqueue {index} uid"
      assert old.gid == new.gid, f"{label} changed mqueue {index} gid"
      assert old.mode == new.mode, f"{label} changed mqueue {index} mode"
      assert old.size == new.size, f"{label} changed mqueue {index} size"
      assert old.mtime_ns == new.mtime_ns, f"{label} changed mqueue {index} mtime"
      assert old.attributes == new.attributes, f"{label} changed mqueue {index} attributes"
      if index in mqueue_read_indices {
        assert new.ctime_ns >= old.ctime_ns, f"{label} moved mqueue {index} ctime backward: {old.ctime_ns} -> {new.ctime_ns}"
        let earliest_read_ns = (read_started_ms - 1000) * 1000000
        let latest_read_ns = (read_finished_ms + 1000) * 1000000
        assert new.ctime_ns >= earliest_read_ns, f"{label} mqueue {index} ctime predates read interval: {new.ctime_ns} < {earliest_read_ns}"
        assert new.ctime_ns <= latest_read_ns, f"{label} mqueue {index} ctime exceeds read interval: {new.ctime_ns} > {latest_read_ns}"
      } else {
        assert old.ctime_ns == new.ctime_ns, f"{label} changed mqueue {index} ctime without reading its queue status: {old.ctime_ns} -> {new.ctime_ns}"
      }
    } else {
      assert before_state == after_state, f"{label} changed {resource.kind} state: {first_snapshot_difference(before, after)?}"
    }
    index += 1
  }
}

proc release_keeper(handle: ul.Keeper) [fs, net, process, error] {
  ul.keeper_send(handle, "release")
  ul.finish_keeper(handle)
  Ok()
}

proc run_both(s: uu.Scene, args: List[Str]) [fs, process, env, error] -> Result[LsipcPair, Error] {
  run_both_with_vars(s, args, vars: {LC_ALL: "C", TZ: "UTC"})
}

proc run_both_with_vars(s: uu.Scene, args: List[Str], vars: Record) [fs, process, env, error] -> Result[LsipcPair, Error] {
  requires.host_path(ul.reference_executable("lsipc")?, "util-linux lsipc reference executable is unavailable")
  let reference = ul.reference(s, "lsipc", args, timeout: 5s, vars:) ?? { |failure| return Err(error.failure(f"lsipc reference argv {args.join(" ")}: {failure.message}"), cause: failure) }
  let candidate = uu.invoke(s, "lsipc", args, vars:, timeout: 5s)?
  Ok({reference: reference, candidate: candidate})
}

proc known_reference_sigsegv_candidate_success(s: uu.Scene, args: List[Str]) [fs, process, env, error] -> Result[ul.Observed, Error] {
  assert args in [
    ["--posix-shmems", "--posix-mqueues"],
    ["--posix-mqueues", "--posix-shmems"],
    ["--posix-shmems", "--posix-mqueues", "--json"],
    ["--posix-mqueues", "--posix-shmems", "--json"],
    ["--posix-shmems", "--posix-semaphores"],
    ["--posix-semaphores", "--posix-shmems"],
    ["--posix-shmems", "--posix-semaphores", "--json"],
    ["--posix-semaphores", "--posix-shmems", "--json"],
    ["--posix-mqueues", "--posix-semaphores"],
    ["--posix-semaphores", "--posix-mqueues"],
    ["--posix-mqueues", "--posix-semaphores", "--json"],
    ["--posix-semaphores", "--posix-mqueues", "--json"],
    ["--posix-shmems", "--output", "NAME,NAME"],
  ]
  let vars = {LC_ALL: "C", TZ: "UTC"}
  let paths = [fp"{word}" for word in args]
  let reference = ul.observe_reference(s, "lsipc", paths, vars:, timeout: 5s)?
  assert reference.args == args
  assert reference.termination == ul.Signaled(11), f"reference did not retain the SIGSEGV for {args.join(" ")}"
  assert reference.stderr == b""
  let candidate = ul.observe_candidate(s, "lsipc", paths, vars:, timeout: 5s)?
  assert candidate.args == args
  assert candidate.termination == ul.Exited(0), f"candidate failed for {args.join(" ")}"
  assert candidate.stderr == b""
  assert candidate.stdout != b""
  Ok(candidate)
}

## One parsed JSON value as compact text and the offset just past it.
type JsonPiece = {text: Str, next: Int}

pure json_space(data: Bytes, start: Int) -> Int {
  var index = start
  while (data.byte_at(index) ?? 0) in [9, 10, 13, 32] { index += 1 }
  index
}

proc json_string_end(data: Bytes, start: Int) [error] -> Result[Int, Error] {
  assert data.byte_at(start) == 34, "expected a JSON string"
  var index = start + 1
  while true {
    let byte = data.byte_at(index) ?? -1
    assert byte >= 0, "unterminated JSON string"
    if byte == 92 { index += 2; continue }
    return Ok(index + 1) when byte == 34
    index += 1
  }
  Err(error.failure("unterminated JSON string"))
}

proc json_member(data: Bytes, start: Int, close: Int) [error] -> Result[Int, Error] {
  let next = json_space(data, start)
  let byte = data.byte_at(next) ?? -1
  return Ok(next + 1) when byte == close or byte == 44
  Err(error.failure(f"expected `,` or the end of a JSON container at byte {next}"))
}

## Parses one JSON value and returns it as compact text in which each object
## holds each key once.
proc fold_json_value(data: Bytes, start: Int) [error] -> Result[JsonPiece, Error] {
  let index = json_space(data, start)
  let byte = data.byte_at(index) ?? -1
  if byte == 34 {
    let end = json_string_end(data, index)?
    return Ok({text: data[index..end] as Str, next: end})
  }
  if byte == 91 {
    var items = []
    var next = json_space(data, index + 1)
    return Ok({text: "[]", next: next + 1}) when data.byte_at(next) == 93
    while true {
      let item: JsonPiece = fold_json_value(data, next)?
      items += [item.text]
      next = json_member(data, item.next, 93)?
      return Ok({text: "[" + items.join(",") + "]", next: next}) when data.byte_at(next - 1) == 93
    }
  }
  if byte == 123 {
    var keys = []
    var members: Map[Str] = {}
    var next = json_space(data, index + 1)
    return Ok({text: "{}", next: next + 1}) when data.byte_at(next) == 125
    while true {
      let key_start = json_space(data, next)
      let key_end = json_string_end(data, key_start)?
      let key = data[key_start..key_end] as Str
      let name = json.decode(key)?.require(Str)?
      let colon = json_space(data, key_end)
      assert data.byte_at(colon) == 58, f"expected `:` after JSON key at byte {colon}"
      let value: JsonPiece = fold_json_value(data, colon + 1)?
      if name in keys {
        assert (members.get(name) ?? "") == value.text, f"repeated key {key} carries different values"
      } else {
        keys += [name]
        members[name] = value.text
      }
      next = json_member(data, value.next, 125)?
      if data.byte_at(next - 1) == 125 {
        let text = [json.encode(member)? + ":" + (members.get(member) ?? "") for member in keys].join(",")
        return Ok({text: "{" + text + "}", next: next})
      }
    }
  }
  var end = index
  while ! ((data.byte_at(end) ?? 44) in [9, 10, 13, 32, 44, 93, 125]) { end += 1 }
  assert end > index, f"expected a JSON value at byte {index}"
  let scalar = data[index..end] as Str
  let _ = json.decode(scalar)?
  Ok({text: scalar, next: end})
}

## lsipc repeats a column key in one JSON object when two selected classes share
## the column. Folds each repeated key whose values are equal and rejects one
## whose values differ, so the result decodes as JSON.
proc merged_columns_json(output: Bytes) [error] -> Result[Str, Error] {
  let folded: JsonPiece = fold_json_value(output, 0)?
  assert json_space(output, folded.next) == output.len(), "trailing data after the JSON document"
  Ok(folded.text)
}

test test_lsipc_merged_columns_json_folds_equal_repeated_keys { |_|
  let document = b"""{"posix-messages": [{"name": "/a", "perms": "rw", "name": "/a"}, {"n": [1, -2.5e3, true, null, "x\\\"y"]}], "e": {}, "l": []}"""
  let folded = merged_columns_json(document)?
  assert folded == """{"posix-messages":[{"name":"/a","perms":"rw"},{"n":[1,-2.5e3,true,null,"x\\\"y"]}],"e":{},"l":[]}""", folded
  let _ = json.decode(folded)?
  for invalid in [b"""{"a": 1, "a": 2}""", b"""{"a": 1} x""", b"""{"a" 1}""", b"""[1 2]""", b"""{"a": tru}""", b"""["open"""] {
    assert try { merged_columns_json(invalid)? } is Err(_), invalid as Str
  }
}

proc assert_posix_selector_pair_candidate(fixture: IpcKeeper, args: List[Str], candidate: ul.Observed) [fs, process, env, error] {
  let selectors = [args[0], args[1]]
  let json_output = args.len() == 3 and args[2] == "--json"
  let has_posix_mqueues = "--posix-mqueues" in selectors
  let has_posix_shmems = "--posix-shmems" in selectors
  let has_posix_semaphores = "--posix-semaphores" in selectors
  let expected_columns: List[Str] = collect {
    for selector in selectors {
      if selector == "--posix-mqueues" {
        yield @["NAME", "PERMS", "OWNER", "MTIME", "USEDBYTES", "MSGS"]
      } else if selector == "--posix-shmems" {
        yield @["NAME", "PERMS", "OWNER", "SIZE", "MTIME"]
      } else {
        assert selector == "--posix-semaphores"
        yield @["NAME", "PERMS", "OWNER", "MTIME", "SVAL"]
      }
    }
  }

  var expected_rows = 0
  for resource in fixture.ready.resources {
    if resource.kind == "posix_mqueue" and has_posix_mqueues { expected_rows += 1 }
    if resource.kind == "posix_shmem" and has_posix_shmems { expected_rows += 1 }
    if resource.kind == "posix_semaphore" {
      if has_posix_shmems { expected_rows += 1 }
      if has_posix_semaphores { expected_rows += 1 }
    }
  }

  if json_output {
    let document = json.decode(merged_columns_json(candidate.stdout)?)?.require(Record)?
    let table = if has_posix_semaphores { "posix-semaphores" } else if has_posix_shmems { "posix-sharedmemory" } else { "posix-messages" }
    assert document.keys() == [table]
    let rows = json.get(document, [table])?.require(List[Any])?
    assert rows.len() == expected_rows
    for resource in fixture.ready.resources {
      continue when resource.kind not in ["posix_mqueue", "posix_shmem", "posix_semaphore"]
      if let name = resource.lookup_name {
        var matching = [row for row in rows if json.get(row, ["name"])?.require(Str)? == name]
        let count = if resource.kind == "posix_mqueue" {
          if has_posix_mqueues { 1 } else { 0 }
        } else if resource.kind == "posix_shmem" {
          if has_posix_shmems { 1 } else { 0 }
        } else {
          (if has_posix_shmems { 1 } else { 0 }) + (if has_posix_semaphores { 1 } else { 0 })
        }
        assert matching.len() == count, f"candidate JSON reported {resource.kind} {name} {matching.len()} times, expected {count}"
        for row in matching {
          assert json.get(row, ["owner"])?.require(Str)? == f"{resource.owner_uid}"
          let permissions = if resource.mode == 0o600 { "rw-------" } else { "rw-r--r--" }
          assert json.get(row, ["perms"])?.require(Str)? == permissions
          assert !(json.get(row, ["mtime"])?.require(Str)?).is_empty()
          if has_posix_mqueues {
            let used_bytes = json.get(row, ["usedbytes"])?.require(Str?)?
            let messages = json.get(row, ["msgs"])?.require(Str?)?
            if resource.kind == "posix_mqueue" {
              assert used_bytes == "14B" and messages == "1"
            } else {
              assert used_bytes == null and messages == null
            }
          }
          if has_posix_shmems {
            let size = json.get(row, ["size"])?.require(Str?)?
            if resource.kind == "posix_shmem" {
              assert size == "4K"
            } else if resource.kind == "posix_mqueue" {
              assert size == null
            } else if resource.kind == "posix_semaphore" and !has_posix_semaphores {
              assert size == "32B"
            } else if resource.kind == "posix_semaphore" and size != null {
              assert size == "32B"
            }
          }
          if has_posix_semaphores {
            let value = json.get(row, ["sval"])?.require(Str?)?
            if resource.kind == "posix_semaphore" {
              if has_posix_shmems {
                assert value == null or value == "1"
              } else {
                assert value == "1"
              }
            } else {
              assert value == null
            }
          }
        }
        if resource.kind == "posix_semaphore" and has_posix_shmems and has_posix_semaphores {
          var inventory_rows = 0
          var semaphore_rows = 0
          for row in matching {
            let size = json.get(row, ["size"])?.require(Str?)?
            let value = json.get(row, ["sval"])?.require(Str?)?
            assert (size == "32B" and value == null) or (size == null and value == "1")
            if size == "32B" { inventory_rows += 1 }
            if value == "1" { semaphore_rows += 1 }
          }
          assert inventory_rows == 1 and semaphore_rows == 1
        }
      } else {
        assert false, f"fixture omitted the lookup name for {resource.kind}"
      }
    }
  } else {
    let output_lines = candidate.stdout.utf8()?.lines()
    assert !output_lines.is_empty()
    let headings = [field for field in output_lines[0].split(" ") if field != ""]
    assert headings == expected_columns, output_lines[0]
    let data_rows = [line for line in output_lines[1..] if !line.trim().is_empty()]
    assert data_rows.len() == expected_rows
    for resource in fixture.ready.resources {
      continue when resource.kind not in ["posix_mqueue", "posix_shmem", "posix_semaphore"]
      if let name = resource.lookup_name {
        let matching = [line for line in data_rows if name in line]
        let count = if resource.kind == "posix_mqueue" {
          if has_posix_mqueues { 1 } else { 0 }
        } else if resource.kind == "posix_shmem" {
          if has_posix_shmems { 1 } else { 0 }
        } else {
          (if has_posix_shmems { 1 } else { 0 }) + (if has_posix_semaphores { 1 } else { 0 })
        }
        assert matching.len() == count, f"candidate omitted or duplicated {resource.kind} {name}"
        let permissions = if resource.mode == 0o600 { "rw-------" } else { "rw-r--r--" }
        for line in matching {
          assert line.split(name).len() == 3, f"candidate did not render both NAME columns for {resource.kind} {name}"
          assert line.split("10001").len() == 3, line
          assert line.split(permissions).len() == 3, line
        }
      } else {
        assert false, f"fixture omitted the lookup name for {resource.kind}"
      }
    }
  }
  Ok()
}

proc run_both_as_user(s: uu.Scene, args: List[Str], uid: Int) [fs, process, env, error] -> Result[LsipcPair, Error] {
  let vars = {LC_ALL: "C", TZ: "UTC"}
  let reference = ul.reference_as_user(s, "lsipc", args, uid:, vars:, timeout: 5s)?
  let candidate = ul.candidate_as_user(s, "lsipc", args, uid:, vars:, timeout: 5s)?
  Ok({reference: reference, candidate: candidate})
}

proc compare_option_alias(s: uu.Scene, prefix: List[Str], long: List[Str], short: List[Str]) [fs, process, env, error] {
  let long_pair = run_both(s, prefix.extend(long))?
  let short_pair = run_both(s, prefix.extend(short))?
  ul.compare(long_pair.reference, long_pair.candidate)
  ul.compare(short_pair.reference, short_pair.candidate)
  assert long_pair.candidate.status == short_pair.candidate.status
  assert long_pair.candidate.stdout == short_pair.candidate.stdout
  assert long_pair.candidate.stderr == short_pair.candidate.stderr
  Ok()
}

test test_lsipc_help_lists_resource_modes_and_columns { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let pair = run_both(s, ["--help"])?
  ul.compare(pair.reference, pair.candidate)
  assert pair.candidate.status == 0
  assert pair.candidate.stderr == b""
  let stdout = pair.candidate.stdout.utf8() ?? ""
  assert "Usage:\n lsipc [options]" in stdout
  for name in [
    "--shmems",
    "--posix-shmems",
    "--queues",
    "--posix-mqueues",
    "--semaphores",
    "--posix-semaphores",
    "--global",
    "--id",
    "--name",
    "--output",
    "--noheadings",
    "--notruncate",
    "--export",
    "--json",
    "--list",
    "--newline",
    "--raw",
    "--shell",
    "--bytes",
    "--creator",
    "--numeric-perms",
    "--time",
    "--time-format",
    "--help",
    "--version",
    "KEY",
    "ID",
    "OWNER",
    "PERMS",
    "CUID",
    "CUSER",
    "CGID",
    "CGROUP",
    "UID",
    "USER",
    "GID",
    "GROUP",
    "CTIME",
    "NAME",
    "MTIME",
    "USEDBYTES",
    "MSGS",
    "SEND",
    "RECV",
    "LSPID",
    "LRPID",
    "SIZE",
    "NATTCH",
    "STATUS",
    "ATTACH",
    "DETACH",
    "COMMAND",
    "CPID",
    "LPID",
    "NSEMS",
    "OTIME",
    "RESOURCE",
    "DESCRIPTION",
    "LIMIT",
    "USED",
    "USE%",
    "SVAL",
  ] {
    assert name in stdout, f"missing {name} from help"
  }

  let short = run_both(s, ["-h"])?
  ul.compare(short.reference, short.candidate)
  assert stdout == (short.candidate.stdout.utf8() ?? "")
}

test test_lsipc_version_preserves_xsh_provenance { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let pair = run_both(s, ["--version"])?
  ul.version_identity(pair.reference, pair.candidate)
  assert pair.candidate.status == 0
  assert pair.candidate.stderr == b""
  let stdout = pair.candidate.stdout.utf8() ?? ""
  let expected = gnu.version_text("lsipc") + "\n"
  assert stdout == expected, stdout

  let short = run_both(s, ["-V"])?
  ul.version_identity(short.reference, short.candidate)
  assert short.candidate.stdout == pair.candidate.stdout
}

test test_lsipc_short_option_aliases_match_long_options { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)
  let queue_mode = RESOURCE_MODES[0]
  let queue = resource_of(fixture.ready, queue_mode.kind)?
  let queue_id = f"{queue.id ?? -1}"
  let mqueue_mode = RESOURCE_MODES[3]
  let mqueue = resource_of(fixture.ready, mqueue_mode.kind)?
  let mqueue_name = mqueue.lookup_name ?? ""
  let aliases: List[OptionAlias] = [
    {prefix: [], long: ["--global"], short: ["-g"]},
    {prefix: [queue_mode.selector], long: ["--id", queue_id], short: ["-i", queue_id]},
    {prefix: [mqueue_mode.selector], long: ["--name", mqueue_name], short: ["-N", mqueue_name]},
    {prefix: [queue_mode.selector], long: ["--output", queue_mode.all_columns], short: ["-o", queue_mode.all_columns]},
    {prefix: [queue_mode.selector], long: ["--export"], short: ["-e"]},
    {prefix: [queue_mode.selector], long: ["--json"], short: ["-J"]},
    {prefix: [queue_mode.selector], long: ["--list"], short: ["-l"]},
    {prefix: [queue_mode.selector], long: ["--newline"], short: ["-n"]},
    {prefix: [queue_mode.selector], long: ["--raw"], short: ["-r"]},
    {prefix: [queue_mode.selector, "--export"], long: ["--shell"], short: ["-y"]},
    {prefix: [queue_mode.selector], long: ["--bytes"], short: ["-b"]},
    {prefix: [queue_mode.selector], long: ["--creator"], short: ["-c"]},
    {prefix: [queue_mode.selector], long: ["--numeric-perms"], short: ["-P"]},
    {prefix: [queue_mode.selector], long: ["--time"], short: ["-t"]},
  ]
  for alias in aliases {
    compare_option_alias(s, alias.prefix, alias.long, alias.short)
  }
  release_keeper(fixture.handle)
}

test test_lsipc_long_option_abbreviations_match_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, ["sysv_queue", "posix_mqueue"])?
  defer ul.stop_keeper(fixture.handle)

  let unique = run_both(s, ["--que", "--output", "ID"])?
  ul.compare(unique.reference, unique.candidate)
  assert unique.candidate.status == 0
  assert unique.candidate.stdout != b""

  let unique_posix = run_both(s, ["--posix-m", "--raw"])?
  ul.compare(unique_posix.reference, unique_posix.candidate)
  assert unique_posix.candidate.status == 0
  assert unique_posix.candidate.stdout != b""

  let ambiguous = run_both(s, ["--posix"])?
  ul.compare(ambiguous.reference, ambiguous.candidate)
  assert ambiguous.candidate.status == 1
  assert ambiguous.candidate.stdout == b""
  assert "ambiguous" in (ambiguous.candidate.stderr.utf8() ?? "")
  release_keeper(fixture.handle)
}

test test_lsipc_rejects_unknown_time_format { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let pair = run_both(s, ["--time-format=invalid"])?
  ul.compare(pair.reference, pair.candidate)
  assert pair.candidate.status == 1
  assert pair.candidate.stdout == b""
  assert "unknown time format: invalid" in (pair.candidate.stderr.utf8() ?? "")
}

test test_lsipc_rejects_unknown_and_inapplicable_columns { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let unknown = run_both(s, ["--queues", "--output", "NOT_A_COLUMN"])?
  ul.compare(unknown.reference, unknown.candidate)
  assert unknown.candidate.status == 1
  assert unknown.candidate.stdout == b""
  assert "unknown column: NOT_A_COLUMN" in (unknown.candidate.stderr.utf8() ?? "")

  let inapplicable = run_both(s, ["--queues", "--output", "SVAL"])?
  ul.compare(inapplicable.reference, inapplicable.candidate)
  assert inapplicable.candidate.status == 1
  assert inapplicable.candidate.stdout == b""
  assert "column SVAL does not apply to the specified IPC" in (inapplicable.candidate.stderr.utf8() ?? "")

  let posix_semaphore = run_both(s, ["--posix-semaphores", "--output", "SVAL"])?
  ul.compare(posix_semaphore.reference, posix_semaphore.candidate)
  assert posix_semaphore.candidate.status == 1
  assert posix_semaphore.candidate.stdout == b""
  assert "column SVAL does not apply to the specified IPC" in (posix_semaphore.candidate.stderr.utf8() ?? "")

  let mqueue_default_columns = run_both(s, ["--posix-mqueues", "--output", "USEDBYTES,MSGS"])?
  ul.compare(mqueue_default_columns.reference, mqueue_default_columns.candidate)
  assert mqueue_default_columns.candidate.status == 1
  assert mqueue_default_columns.candidate.stdout == b""
  assert mqueue_default_columns.candidate.stderr == b"lsipc: column USEDBYTES,MSGS does not apply to the specified IPC\n"

  for entry in [
    {selector: "--posix-mqueues", column: "MSGS"},
    {selector: "--posix-shmems", column: "SIZE"},
  ] {
    let pair = run_both(s, [entry.selector, "--output", entry.column])?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 1, f"{entry.selector} {entry.column}"
    assert pair.candidate.stdout == b"", f"{entry.selector} {entry.column}"
    assert pair.candidate.stderr != b"", f"{entry.selector} {entry.column}"
  }

  for columns in ["", ",ID", "ID,,OWNER"] {
    let pair = run_both(s, ["--queues", "--output", columns])?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 1, columns
    assert pair.candidate.stdout == b"", columns
  }

  let global_column = run_both(s, ["--global", "--queues", "--output", "USEDBYTES"])?
  ul.compare(global_column.reference, global_column.candidate)
  assert global_column.candidate.status == 1
  assert global_column.candidate.stdout == b""
  assert global_column.candidate.stderr != b""
}

test test_lsipc_output_column_capacity_matches_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  ul.require_private_namespace()
  var columns: List[Str] = ["ID" for _ in range(74)]
  let accepted = run_both(s, ["--queues", "--noheadings", "--output", columns.join(",")])?
  ul.compare(accepted.reference, accepted.candidate)
  assert accepted.candidate.status == 0
  assert accepted.candidate.stdout == b""
  assert accepted.candidate.stderr == b""

  columns += ["ID"]
  let rejected = run_both(s, ["--queues", "--noheadings", "--output", columns.join(",")])?
  ul.compare(rejected.reference, rejected.candidate)
  assert rejected.candidate.status == 1
  assert rejected.candidate.stdout == b""
  assert rejected.candidate.stderr == b""

  columns = []
  for _ in range(66) {
    columns += ["ID"]
  }
  let appended = run_both(s, ["--queues", "--noheadings", "--output", "+" + columns.join(",")])?
  ul.compare(appended.reference, appended.candidate)
  assert appended.candidate.status == 0
  assert appended.candidate.stdout == b""
  assert appended.candidate.stderr == b""

  columns += ["ID"]
  let appended_overflow = run_both(s, ["--queues", "--noheadings", "--output", "+" + columns.join(",")])?
  ul.compare(appended_overflow.reference, appended_overflow.candidate)
  assert appended_overflow.candidate.status == 1
  assert appended_overflow.candidate.stdout == b""
  assert appended_overflow.candidate.stderr == b""
}

test test_lsipc_rejects_invalid_options_and_missing_arguments { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let cases = [
    ["--not-a-real-option"],
    ["--id"],
    ["--name"],
    ["--output"],
    ["--time-format"],
    ["--queues", "--id", "not-an-id"],
    ["--queues", "--id", "0x1"],
    ["--queues", "--id", "1_0"],
    ["--queues", "--id", "1 "],
    ["--queues", "--id", "2147483648"],
    ["--queues", "--id", "-2147483649"],
    ["--id", "not-an-id", "--help"],
    ["--time-format", "invalid", "--help"],
  ]
  for args in cases {
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 1, f"accepted malformed arguments {args.join(" ")}"
    assert pair.candidate.stdout == b"", f"wrote stdout for malformed arguments {args.join(" ")}"
    assert pair.candidate.stderr != b"", f"omitted diagnostics for malformed arguments {args.join(" ")}"
  }
}

proc parse_reference_json(output: Bytes) [error] -> Result[Unit] {
  match try { json.decode(output as Str)? } {
    Ok(_) => Ok()
    Err(CodecError.DuplicateKey) => Ok()
    Err(failure) => Err(failure)
  }
}

test test_lsipc_exclusive_options_and_resource_selector_combinations_match_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)
  let pairs = [
    ["--json", "--export"],
    ["--json", "--list"],
    ["--json", "--newline"],
    ["--json", "--raw"],
    ["--export", "--list"],
    ["--export", "--newline"],
    ["--export", "--raw"],
    ["--list", "--newline"],
    ["--list", "--raw"],
    ["--newline", "--raw"],
    ["--name", "/owned", "--global"],
    ["--name", "/owned", "--id", "1"],
    ["--global", "--id", "1"],
    ["--creator", "--output", "ID"],
    ["--creator", "--time"],
    ["--output", "ID", "--time"],
    ["--shmems", "--queues"],
    ["--shmems", "--semaphores"],
    ["--queues", "--shmems"],
    ["--semaphores", "--shmems"],
    ["--queues", "--semaphores"],
    ["--semaphores", "--queues"],
  ]
  for pair in pairs {
    let both = run_both(s, pair)?
    ul.compare(both.reference, both.candidate)
    assert both.candidate.status == 1, f"accepted exclusive options {pair.join(" ")}"
    assert both.candidate.stdout == b"", f"wrote stdout for {pair.join(" ")}"
    assert both.candidate.stderr != b"", f"omitted diagnostics for {pair.join(" ")}"
  }

  let posix_shmem_inventory = run_both(s, ["--posix-shmems", "--output", "NAME"])?
  ul.compare(posix_shmem_inventory.reference, posix_shmem_inventory.candidate)
  assert posix_shmem_inventory.candidate.status == 0
  let inventory_lines = posix_shmem_inventory.candidate.stdout.utf8()?.lines()
  assert ! inventory_lines.is_empty()
  let inventory_headings = [field for field in inventory_lines[0].split(" ") if field != ""]
  assert inventory_headings == ["NAME"], inventory_lines[0]
  let inventory_rows = [line for line in inventory_lines[1..] if !line.trim().is_empty()]
  var expected_inventory_rows = 0
  for resource in fixture.ready.resources {
    if resource.kind in ["posix_shmem", "posix_semaphore"] {
      if let name = resource.lookup_name {
        let matching = [line for line in inventory_rows if name in line]
        assert matching.len() == 1, f"reference inventory omitted or duplicated {resource.kind} {name}"
        assert matching[0].trim() == name, matching[0]
        expected_inventory_rows += 1
      } else {
        assert false, f"fixture omitted a {resource.kind} lookup name"
      }
    }
  }
  assert expected_inventory_rows == 4
  assert inventory_rows.len() == expected_inventory_rows

  let accepted_resource_pairs = [
    ["--shmems", "--posix-shmems"],
    ["--shmems", "--posix-mqueues"],
    ["--shmems", "--posix-semaphores"],
    ["--queues", "--posix-shmems"],
    ["--queues", "--posix-mqueues"],
    ["--queues", "--posix-semaphores"],
    ["--semaphores", "--posix-shmems"],
    ["--semaphores", "--posix-mqueues"],
    ["--semaphores", "--posix-semaphores"],
    ["--posix-shmems", "--posix-mqueues"],
    ["--posix-shmems", "--posix-semaphores"],
    ["--posix-mqueues", "--posix-semaphores"],
  ]
  for args in accepted_resource_pairs {
    let posix_pair = args[0].starts_with("--posix-") and args[1].starts_with("--posix-")
    if posix_pair {
      let accepted = known_reference_sigsegv_candidate_success(s, args)?
      assert_posix_selector_pair_candidate(fixture, args, accepted)
    } else {
      let accepted = run_both(s, args)?
      ul.compare(accepted.reference, accepted.candidate)
      assert accepted.candidate.status == 0, f"rejected reference resource selectors {args.join(" ")}"
      assert accepted.candidate.stdout != b"", f"omitted selected resource rows {args.join(" ")}"
    }
    let reversed_args = [args[1], args[0]]
    if posix_pair {
      let reversed = known_reference_sigsegv_candidate_success(s, reversed_args)?
      assert_posix_selector_pair_candidate(fixture, reversed_args, reversed)
    } else {
      let reversed = run_both(s, reversed_args)?
      ul.compare(reversed.reference, reversed.candidate)
      assert reversed.candidate.status == 0, f"rejected reversed resource selectors {args.join(" ")}"
    }

    let json_args = args.extend(["--json"])
    if posix_pair {
      let json_output = known_reference_sigsegv_candidate_success(s, json_args)?
      assert_posix_selector_pair_candidate(fixture, json_args, json_output)
    } else {
      let json_output = run_both(s, json_args)?
      ul.compare(json_output.reference, json_output.candidate)
      assert json_output.candidate.status == 0, f"rejected JSON resource selectors {args.join(" ")}"
      parse_reference_json(json_output.candidate.stdout)
    }
    let reversed_json_args = [args[1], args[0], "--json"]
    if posix_pair {
      let reversed_json = known_reference_sigsegv_candidate_success(s, reversed_json_args)?
      assert_posix_selector_pair_candidate(fixture, reversed_json_args, reversed_json)
    } else {
      let reversed_json = run_both(s, reversed_json_args)?
      ul.compare(reversed_json.reference, reversed_json.candidate)
      assert reversed_json.candidate.status == 0, f"rejected reversed JSON resource selectors {args.join(" ")}"
      parse_reference_json(reversed_json.candidate.stdout)
    }
  }

  let duplicate_name = known_reference_sigsegv_candidate_success(s, ["--posix-shmems", "--output", "NAME,NAME"])?
  let duplicate_output = duplicate_name.stdout as Str
  let duplicate_lines = duplicate_output.lines()
  assert ! duplicate_lines.is_empty()
  let headings = [field for field in duplicate_lines[0].split(" ") if field != ""]
  assert headings == ["NAME", "NAME"], duplicate_lines[0]
  let duplicate_rows = [line for line in duplicate_lines[1..] if !line.trim().is_empty()]
  var expected_rows = 0
  for resource in fixture.ready.resources {
    if resource.kind in ["posix_shmem", "posix_semaphore"] {
      if let name = resource.lookup_name {
        let matching = [line for line in duplicate_rows if name in line]
        assert matching.len() == 1, f"candidate did not report {resource.kind} {name} once"
        let fields = [field for field in matching[0].trim().split(" ") if field != ""]
        assert fields == [name, name], matching[0]
        expected_rows += 1
      } else {
        assert false, f"fixture omitted a {resource.kind} lookup name"
      }
    }
  }
  assert expected_rows == 4
  assert duplicate_rows.len() == expected_rows

  let sysv_columns_last = run_both(s, ["--posix-mqueues", "--queues", "--output", "MSGS"])?
  ul.compare(sysv_columns_last.reference, sysv_columns_last.candidate)
  assert sysv_columns_last.candidate.status == 0
  let posix_columns_last = run_both(s, ["--queues", "--posix-mqueues", "--output", "MSGS"])?
  ul.compare(posix_columns_last.reference, posix_columns_last.candidate)
  assert posix_columns_last.candidate.status == 1
  assert posix_columns_last.candidate.stdout == b""
  assert posix_columns_last.candidate.stderr != b""

  release_keeper(fixture.handle)
}

test test_lsipc_rejects_id_and_name_without_matching_modes { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let id = run_both(s, ["--id", "1"])?
  ul.compare(id.reference, id.candidate)
  assert id.candidate.status == 1
  assert id.candidate.stdout == b""
  assert "--global is mutually exclusive" in (id.candidate.stderr.utf8() ?? "")

  let name = run_both(s, ["--name", "/owned"])?
  ul.compare(name.reference, name.candidate)
  assert name.candidate.status == 1
  assert name.candidate.stdout == b""
  assert "--global is mutually exclusive" in (name.candidate.stderr.utf8() ?? "")
}

test test_lsipc_default_and_global_summary_outputs_match_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  let default = run_both(s, [])?
  ul.compare(default.reference, default.candidate)
  assert default.candidate.status == 0
  assert default.candidate.stdout != b""
  let default_text = default.candidate.stdout.utf8() ?? ""
  for resource in ["MSGMNI", "MQUMNI", "SHMMNI", "SEMMNI"] {
    assert resource in default_text, f"default summary omitted {resource}"
  }

  let explicit_global = run_both(s, ["--global"])?
  ul.compare(explicit_global.reference, explicit_global.candidate)
  assert explicit_global.candidate.stdout == default.candidate.stdout

  let explicit_columns = run_both(s, ["--global", "--output", GLOBAL_COLUMNS])?
  ul.compare(explicit_columns.reference, explicit_columns.candidate)
  assert explicit_columns.candidate.status == 0

  for mode in GLOBAL_MODES {
    let pair = run_both(s, mode.args)?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 0, mode.args.join(" ")
    if let resource = mode.resource {
      assert resource in (pair.candidate.stdout.utf8() ?? ""), mode.args.join(" ")
    }

    let columns = run_both(s, mode.args.extend(["--output", GLOBAL_COLUMNS]))?
    ul.compare(columns.reference, columns.candidate)
    assert columns.candidate.status == 0, mode.args.join(" ")
  }
  release_keeper(fixture.handle)
}

test test_lsipc_keeper_reference_observes_all_classes_and_release_removes_them { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  let before = keeper_snapshot(fixture.handle)?
  var mqueue_read_indices = []
  let reference_started_ms = time.now()
  assert_seeded_activity(fixture.ready, before)
  for mode in RESOURCE_MODES {
    let resource = resource_of(fixture.ready, mode.kind)?
    if resource.kind == "posix_mqueue" {
      var index = 0
      for candidate in fixture.ready.resources {
        if candidate.kind == "posix_mqueue" and index not in mqueue_read_indices { mqueue_read_indices += [index] }
        index += 1
      }
    }
    let args = resource_args(mode, resource)
    let reference = ul.reference(s, "lsipc", args, timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
    let identifier = if resource.kind.starts_with("sysv_") {
      f"{resource.id ?? -1}"
    } else {
      resource.lookup_name ?? ""
    }
    assert reference.status == 0, args.join(" ")
    assert reference.stderr == b"", args.join(" ")
    assert identifier in (reference.stdout.utf8() ?? ""), args.join(" ")
  }
  let after = keeper_snapshot(fixture.handle)?
  let reference_finished_ms = time.now()
  assert_snapshot_read_preserves_state(fixture.ready, before, after, mqueue_read_indices, reference_started_ms, reference_finished_ms, "reference resource selection")

  release_keeper(fixture.handle)
  for mode in RESOURCE_MODES {
    let resource = resource_of(fixture.ready, mode.kind)?
    let args = resource_args(mode, resource)
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
    let identifier = if resource.kind.starts_with("sysv_") {
      f"{resource.id ?? -1}"
    } else {
      resource.lookup_name ?? ""
    }
    assert pair.candidate.status == 0, args.join(" ")
    assert pair.candidate.stderr != b"", args.join(" ")
    assert identifier not in (pair.candidate.stdout.utf8() ?? ""), args.join(" ")
  }
}

test test_lsipc_keeper_cancellation_removes_registered_resources { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  let selected = [
    {mode: RESOURCE_MODES[0], resource: resource_of(fixture.ready, "sysv_queue")?},
    {mode: RESOURCE_MODES[1], resource: resource_of(fixture.ready, "sysv_shmem")?},
    {mode: RESOURCE_MODES[2], resource: resource_of(fixture.ready, "sysv_semaphore")?},
    {mode: RESOURCE_MODES[3], resource: resource_of(fixture.ready, "posix_mqueue")?},
    {mode: RESOURCE_MODES[4], resource: resource_of(fixture.ready, "posix_shmem")?},
    {mode: RESOURCE_MODES[5], resource: resource_of(fixture.ready, "posix_semaphore")?},
  ]
  fixture.handle.child.cancel(signal: "TERM", kill_after: 2s)

  for entry in selected {
    let args = resource_args(entry.mode, entry.resource)
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
    let identifier = if entry.resource.kind.starts_with("sysv_") {
      f"{entry.resource.id ?? -1}"
    } else {
      entry.resource.lookup_name ?? ""
    }
    assert pair.candidate.status == 0, args.join(" ")
    assert pair.candidate.stderr != b"", args.join(" ")
    assert identifier not in (pair.candidate.stdout.utf8() ?? ""), args.join(" ")
  }
}

test test_lsipc_default_and_explicit_columns_cover_all_six_resource_modes { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    let defaults = run_both(s, [mode.selector])?
    ul.compare(defaults.reference, defaults.candidate)
    assert defaults.candidate.status == 0, mode.selector
    assert defaults.candidate.stdout != b"", mode.selector

    let short = run_both(s, [mode.short_selector])?
    ul.compare(short.reference, short.candidate)
    assert short.candidate.stdout == defaults.candidate.stdout, mode.short_selector

    let columns = run_both(s, [mode.selector, "--output", mode.all_columns])?
    ul.compare(columns.reference, columns.candidate)
    assert columns.candidate.status == 0, f"{mode.selector}: {columns.candidate.stderr.utf8() ?? ""}"
    assert columns.candidate.stdout != b"", mode.selector
  }

  let appended = run_both(s, ["--queues", "--output", "+ID"])?
  ul.compare(appended.reference, appended.candidate)
  assert appended.candidate.status == 0
  assert appended.candidate.stdout != b""

  let trailing_comma = run_both(s, ["--queues", "--output", "ID,"])?
  ul.compare(trailing_comma.reference, trailing_comma.candidate)
  assert trailing_comma.candidate.status == 1
  assert trailing_comma.candidate.stdout == b""
  assert trailing_comma.candidate.stderr == b"lsipc: unknown column: ID,\n"

  for columns in ["ke,ms", "C"] {
    let unknown = run_both(s, ["--queues", "--output", columns])?
    ul.compare(unknown.reference, unknown.candidate)
    assert unknown.candidate.status == 1
    assert unknown.candidate.stdout == b""
    assert unknown.candidate.stderr == bytes.from_text(f"lsipc: unknown column: {columns}\n")
  }

  let upper_case = run_both(s, ["--queues", "--output", "ID"])?
  let lower_case = run_both(s, ["--queues", "--output", "id"])?
  let full_name = run_both(s, ["--queues", "--output", "CUID"])?
  ul.compare(upper_case.reference, upper_case.candidate)
  ul.compare(lower_case.reference, lower_case.candidate)
  ul.compare(full_name.reference, full_name.candidate)
  assert upper_case.candidate.status == 0
  assert lower_case.candidate.stdout == upper_case.candidate.stdout
  assert full_name.candidate.status == 0
  release_keeper(fixture.handle)
}

test test_lsipc_id_and_name_select_registered_objects { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    let resource = resource_of(fixture.ready, mode.kind)?
    if mode.kind.starts_with("sysv_") {
      let id = resource.id ?? -1
      assert id >= 0, mode.kind
      let pair = run_both(s, [mode.selector, "--id", f"{id}"])?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, mode.kind
      assert pair.candidate.stdout != b"", mode.kind

      let leading_whitespace = run_both(s, [mode.selector, "--id", f" {id}"])?
      ul.compare(leading_whitespace.reference, leading_whitespace.candidate)
      assert leading_whitespace.candidate.status == 0, mode.kind
      assert leading_whitespace.candidate.stdout == pair.candidate.stdout, mode.kind

      let explicit_sign = run_both(s, [mode.selector, "--id", f"+{id}"])?
      ul.compare(explicit_sign.reference, explicit_sign.candidate)
      assert explicit_sign.candidate.status == 0, mode.kind
      assert explicit_sign.candidate.stdout == pair.candidate.stdout, mode.kind
    } else {
      let name = resource.lookup_name ?? ""
      assert name != "", mode.kind
      let pair = run_both(s, [mode.selector, "--name", name])?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, mode.kind
      assert pair.candidate.stdout != b"", mode.kind
    }
  }
  for mode in [RESOURCE_MODES[0], RESOURCE_MODES[1], RESOURCE_MODES[2]] {
    for id in ["-1", "-2"] {
      let pair = run_both(s, [mode.selector, "--id", id, "--raw"])?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, mode.selector
      let output = pair.candidate.stdout.utf8() ?? ""
      for resource in fixture.ready.resources {
        if resource.kind == mode.kind {
          assert f"{resource.id ?? -1}" in output, f"{mode.selector} --id {id}"
        }
      }
    }
  }
  release_keeper(fixture.handle)
}

test test_lsipc_id_option_order_controls_detail_columns { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, ["sysv_queue", "sysv_shmem", "sysv_semaphore"])?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES[0..3] {
    let resource = resource_of(fixture.ready, mode.kind)?
    let id = f"{resource.id ?? -1}"
    let id_last = run_both(s, [mode.selector, "--bytes", "--id", id])?
    ul.compare(id_last.reference, id_last.candidate)
    assert id_last.candidate.status == 0, mode.selector
    assert id_last.candidate.stdout != b"", mode.selector

    let appended = run_both(s, [mode.selector, "--id", id, "-o", "+ID", "--bytes"])?
    ul.compare(appended.reference, appended.candidate)

    let flag_last = run_both(s, [mode.selector, "--id", id, "--bytes"])?
    ul.compare(flag_last.reference, flag_last.candidate)
    assert flag_last.candidate.status == 0, mode.selector
    assert flag_last.candidate.stdout != b"", mode.selector
    assert id_last.candidate.stdout != flag_last.candidate.stdout, mode.selector
  }
  release_keeper(fixture.handle)
}

test test_lsipc_missing_ids_and_names_preserve_reference_status_and_diagnostics { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    let resource = resource_of(fixture.ready, mode.kind)?
    let args = if mode.kind.starts_with("sysv_") {
      [mode.selector, "--id", "2147483647"]
    } else {
      let name = resource.lookup_name ?? ""
      assert name != "", mode.kind
      [mode.selector, "--name", f"{name}-missing"]
    }
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 0, args.join(" ")
    assert pair.candidate.stderr != b"", args.join(" ")
  }
  release_keeper(fixture.handle)
}

test test_lsipc_creator_and_time_options_report_live_metadata { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)
  var distinct_creator = false
  for resource in fixture.ready.resources {
    if resource.kind.starts_with("sysv_") and resource.creator_uid != resource.owner_uid {
      distinct_creator = true
    }
  }
  assert distinct_creator

  for mode in RESOURCE_MODES {
    let pair = run_both(s, [mode.selector, "--creator"])?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 0, mode.selector
    assert pair.candidate.stdout != b"", mode.selector

    let raw = run_both(s, [mode.selector, "--creator", "--raw"])?
    ul.compare(raw.reference, raw.candidate)
    assert raw.candidate.status == 0, mode.selector
    if mode.kind.starts_with("sysv_") {
      let output = raw.candidate.stdout.utf8() ?? ""
      assert "10001" in output, mode.selector
      assert "10002" in output, mode.selector
    }
  }

  for mode in RESOURCE_MODES[0..3] {
    let timed = run_both(s, [mode.selector, "--time"])?
    ul.compare(timed.reference, timed.candidate)
    assert timed.candidate.status == 0, mode.selector
    for format in ["short", "full", "iso"] {
      let pair = run_both(s, [mode.selector, "--time", "--time-format", format])?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, f"{mode.selector} {format}"
      assert pair.candidate.stdout != b"", f"{mode.selector} {format}"
    }
  }
  release_keeper(fixture.handle)
}

test test_lsipc_bytes_and_numeric_permissions_match_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    for option in ["--bytes", "--numeric-perms"] {
      let pair = run_both(s, [mode.selector, option])?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, f"{mode.selector} {option}"
      assert pair.candidate.stdout != b"", f"{mode.selector} {option}"
    }
  }
  let global = run_both(s, ["--global", "--bytes"])?
  ul.compare(global.reference, global.candidate)
  assert global.candidate.status == 0
  release_keeper(fixture.handle)
}

test test_lsipc_output_modes_and_table_controls_match_reference { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    for args in [
      [mode.selector, "--json"],
      [mode.selector, "--export"],
      [mode.selector, "--list"],
      [mode.selector, "--newline"],
      [mode.selector, "--raw"],
      [mode.selector, "--export", "--shell"],
      [mode.selector, "--noheadings"],
      [mode.selector, "--notruncate"],
    ] {
      let pair = run_both(s, args)?
      ul.compare(pair.reference, pair.candidate)
      assert pair.candidate.status == 0, args.join(" ")
      assert pair.candidate.stdout != b"", args.join(" ")
      if "--json" in args { let _ = json.decode(pair.candidate.stdout.utf8() ?? "")? }
    }
  }

  let width = {LC_ALL: "C", TZ: "UTC", COLUMNS: "24"}
  let truncated = run_both_with_vars(s, ["--shmems", "--output", "ID,COMMAND"], vars: width)?
  ul.compare(truncated.reference, truncated.candidate)
  let notruncated = run_both_with_vars(s, ["--shmems", "--output", "ID,COMMAND", "--notruncate"], vars: width)?
  ul.compare(notruncated.reference, notruncated.candidate)
  let keeper_path = f"{s.ctx.core_dir}/tests/fixtures/util-linux/ipc/keeper.py"
  assert truncated.candidate.stdout == notruncated.candidate.stdout
  assert keeper_path in (truncated.candidate.stdout.utf8() ?? "")
  assert keeper_path in (notruncated.candidate.stdout.utf8() ?? "")

  let terminal_args = [p"--shmems", p"--output", p"ID,COMMAND"]
  let terminal_vars = {LC_ALL: "C", TZ: "UTC"}
  let narrow_reference = contexts.terminal_reference(s, "lsipc", terminal_args, columns: 24, vars: terminal_vars)?
  let narrow_candidate = contexts.terminal_candidate(s, "lsipc", terminal_args, columns: 24, vars: terminal_vars)?
  assert ul.observed_equal(narrow_reference, narrow_candidate)
  assert keeper_path not in (narrow_reference.stdout.utf8() ?? "")
  let wide_reference = contexts.terminal_reference(s, "lsipc", terminal_args, columns: 120, vars: terminal_vars)?
  let wide_candidate = contexts.terminal_candidate(s, "lsipc", terminal_args, columns: 120, vars: terminal_vars)?
  assert ul.observed_equal(wide_reference, wide_candidate)
  assert narrow_reference.stdout != wide_reference.stdout
  assert keeper_path in (wide_reference.stdout.utf8() ?? "")
  let terminal_notruncate_args = terminal_args.extend([p"--notruncate"])
  let terminal_notruncated_reference = contexts.terminal_reference(s, "lsipc", terminal_notruncate_args, columns: 24, vars: terminal_vars)?
  let terminal_notruncated_candidate = contexts.terminal_candidate(s, "lsipc", terminal_notruncate_args, columns: 24, vars: terminal_vars)?
  assert ul.observed_equal(terminal_notruncated_reference, terminal_notruncated_candidate)
  assert keeper_path in (terminal_notruncated_reference.stdout.utf8() ?? "")

  let process_columns = run_both(s, ["--shmems", "--notruncate", "--output", "CPID,LPID,COMMAND"])?
  ul.compare(process_columns.reference, process_columns.candidate)
  assert process_columns.candidate.status == 0
  let process_output = process_columns.candidate.stdout.utf8() ?? ""
  assert f"{fixture.ready.pid}" in process_output
  assert keeper_path in process_output

  let ordered = run_both(s, ["--queues", "--output", "LRPID,ID,KEY,LRPID"])?
  ul.compare(ordered.reference, ordered.candidate)
  assert ordered.candidate.status == 0
  assert ordered.candidate.stdout != b""
  for mode in ["--json", "--export", "--list", "--raw"] {
    let args = ["--global", mode]
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
    assert pair.candidate.status == 0, args.join(" ")
    assert pair.candidate.stdout != b"", args.join(" ")
    if "--json" in args { let _ = json.decode(pair.candidate.stdout.utf8() ?? "")? }
  }
  release_keeper(fixture.handle)
}

test test_lsipc_visibility_matches_for_owner_and_unprivileged_observer { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    let owner = run_both_as_user(s, [mode.selector], 10001)?
    ul.compare(owner.reference, owner.candidate)
    assert owner.candidate.status == 0, f"owner {mode.selector}"
    assert owner.candidate.stdout != b"", f"owner {mode.selector}"

    let observer = run_both_as_user(s, [mode.selector], 10002)?
    ul.compare(observer.reference, observer.candidate)
    assert observer.candidate.status == 0, f"observer {mode.selector}"
    if mode.kind == "posix_semaphore" {
      assert observer.reference.stdout == b""
      assert observer.candidate.stdout == b""
      assert owner.candidate.stdout != observer.candidate.stdout, mode.selector
    } else {
      assert observer.candidate.stdout != b"", f"observer {mode.selector}"
    }
    if mode.kind == "posix_mqueue" {
      assert owner.candidate.stdout != observer.candidate.stdout, mode.selector
    }
  }
  release_keeper(fixture.handle)
}

test test_lsipc_collectors_preserve_state_except_mqueue_ctime_read_effect { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  for mode in RESOURCE_MODES {
    let before = keeper_snapshot(fixture.handle)?
    var index = 0
    let mqueue_read_indices: List[Int] = collect {
      if mode.kind == "posix_mqueue" {
        for resource in fixture.ready.resources {
          yield index when resource.kind == "posix_mqueue"
          index += 1
        }
      }
    }
    let reference_started_ms = time.now()
    let reference = ul.reference(s, "lsipc", [mode.selector], timeout: 5s, vars: {LC_ALL: "C", TZ: "UTC"})?
    let after_reference = keeper_snapshot(fixture.handle)?
    let reference_finished_ms = time.now()
    let candidate_started_ms = time.now()
    let candidate = uu.invoke(s, "lsipc", [mode.selector], vars: {LC_ALL: "C", TZ: "UTC"}, timeout: 5s)?
    let after_candidate = keeper_snapshot(fixture.handle)?
    let candidate_finished_ms = time.now()
    assert_snapshot_read_preserves_state(fixture.ready, before, after_reference, mqueue_read_indices, reference_started_ms, reference_finished_ms, f"reference {mode.kind}")
    assert_snapshot_read_preserves_state(fixture.ready, after_reference, after_candidate, mqueue_read_indices, candidate_started_ms, candidate_finished_ms, f"candidate {mode.kind}")
    if ! mqueue_read_indices.is_empty() {
      ul.compare(reference, candidate)
    } else {
      ul.compare(reference, candidate, reference_state: after_reference, candidate_state: after_candidate)
    }
  }
  release_keeper(fixture.handle)
}

test test_linux_ipc_readers_match_live_state_permissions_and_descriptor_lifecycle { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  ul.require_private_namespace()
  let fixture = start_keeper(s, RESOURCE_KINDS)?
  defer ul.stop_keeper(fixture.handle)

  let before = keeper_snapshot(fixture.handle)?
  assert_seeded_activity(fixture.ready, before)
  let snapshot = json.decode(before.utf8() ?? "")?
  let semaphore = private_resource(fixture.ready, "posix_semaphore")?
  let queue = private_resource(fixture.ready, "posix_mqueue")?
  let sysv = private_resource(fixture.ready, "sysv_semaphore")?
  let semaphore_index = snapshot_resource_index(fixture.ready, semaphore)?
  let queue_index = snapshot_resource_index(fixture.ready, queue)?
  let sysv_index = snapshot_resource_index(fixture.ready, sysv)?
  let semaphore_value = json.get(snapshot, ["resources", semaphore_index, "state", "value"])?.require(Int)?
  let queue_messages = json.get(snapshot, ["resources", queue_index, "state", "attributes", "curmsgs"])?.require(Int)?
  let sysv_element = json.get(snapshot, ["resources", sysv_index, "state", "elements", 0])?.require(SemaphoreElement)?
  let sysv_element_second = json.get(snapshot, ["resources", sysv_index, "state", "elements", 1])?.require(SemaphoreElement)?

  let semaphore_identity = semaphore.name ?? ""
  let semaphore_owner = observe_ipc_api(s, fixture.ready.owner_uid, "posix_semaphore", semaphore_identity)?
  assert_api_reads(semaphore_owner, {errno: null, value: semaphore_value, waiting_for_increase: null, waiting_for_zero: null, pid: null})
  let semaphore_observer = observe_ipc_api(s, fixture.ready.observer_uid, "posix_semaphore", semaphore_identity)?
  assert_api_reads(semaphore_observer, {errno: 13, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})

  let queue_identity = queue.name ?? ""
  let queue_owner = observe_ipc_api(s, fixture.ready.owner_uid, "posix_mqueue", queue_identity)?
  assert_api_reads(queue_owner, {errno: null, value: queue_messages, waiting_for_increase: null, waiting_for_zero: null, pid: null})
  let queue_observer = observe_ipc_api(s, fixture.ready.observer_uid, "posix_mqueue", queue_identity)?
  assert_api_reads(queue_observer, {errno: 13, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})

  let sysv_identity = f"{sysv.id ?? -1}"
  let sysv_owner = observe_ipc_api(s, fixture.ready.owner_uid, "sysv_semaphore", sysv_identity)?
  assert_api_reads(sysv_owner, {
    errno: null,
    value: sysv_element.value,
    waiting_for_increase: sysv_element.waiting_for_increase,
    waiting_for_zero: sysv_element.waiting_for_zero,
    pid: sysv_element.pid,
  })
  let sysv_owner_second = observe_ipc_api(s, fixture.ready.owner_uid, "sysv_semaphore", sysv_identity, index: 1)?
  assert_api_reads(sysv_owner_second, {
    errno: null,
    value: sysv_element_second.value,
    waiting_for_increase: sysv_element_second.waiting_for_increase,
    waiting_for_zero: sysv_element_second.waiting_for_zero,
    pid: sysv_element_second.pid,
  })
  let sysv_observer = observe_ipc_api(s, fixture.ready.observer_uid, "sysv_semaphore", sysv_identity)?
  assert_api_reads(sysv_observer, {errno: 13, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})
  let sysv_observer_second = observe_ipc_api(s, fixture.ready.observer_uid, "sysv_semaphore", sysv_identity, index: 1)?
  assert_api_reads(sysv_observer_second, {errno: 13, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})

  let after = keeper_snapshot(fixture.handle)?
  assert before == after, "read-only Linux IPC observations changed registered fixture state"
  release_keeper(fixture.handle)

  let missing_semaphore = observe_ipc_api(s, fixture.ready.owner_uid, "posix_semaphore", semaphore_identity)?
  assert_api_reads(missing_semaphore, {errno: 2, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})
  let missing_queue = observe_ipc_api(s, fixture.ready.owner_uid, "posix_mqueue", queue_identity)?
  assert_api_reads(missing_queue, {errno: 2, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})
  let missing_sysv = observe_ipc_api(s, fixture.ready.owner_uid, "sysv_semaphore", sysv_identity)?
  assert_api_reads(missing_sysv, {errno: 22, value: null, waiting_for_increase: null, waiting_for_zero: null, pid: null})
}

test test_lsipc_global_shell_percent_heading { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  for mode in [[], ["-e"], ["-r"], ["-n"], ["-J"]] {
    let pair = run_both(s, ["-g", "-y"].extend(mode))?
    assert pair.reference.status == 0
    assert pair.reference.stderr == b""
    ul.compare(pair.reference, pair.candidate)
  }
}

test test_lsipc_non_utf8_posix_name { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  let name = b"/a\xff" as Path
  for selector in [p"-M", p"-Q", p"-S"] {
    let args = [selector, p"-N", name]
    let reference = ul.reference_paths(s, "lsipc", args)?
    let candidate = uu.invoke_paths(s, "lsipc", args, timeout: 5s)?
    assert reference.status == 0
    assert reference.stdout == b""
    ul.compare(reference, candidate)
  }
  let args = [p"-Q", p"-N", b"a\xff" as Path]
  let reference = ul.reference_paths(s, "lsipc", args)?
  assert reference.status == 0 and reference.stdout == b""
  assert reference.stderr == b"lsipc: message queue name must start with '/': a\xff\n"
  ul.compare(reference, uu.invoke_paths(s, "lsipc", args, timeout: 5s)?)
}

test test_lsipc_unknown_non_utf8_column_after_known_column { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  if system.uname()?.sysname != "Linux" { test.skip("requires Linux"); return }
  let s = uu.scene(ctx)?
  for args in [[p"-g", p"-o", b"LIMIT,\xff" as Path], [p"-g", b"-oLIMIT,\xff" as Path], [p"-g", b"--output=LIMIT,\xff" as Path]] {
    let reference = ul.reference_paths(s, "lsipc", args)?
    assert reference.status == 1 and reference.stdout == b""
    assert reference.stderr == b"lsipc: unknown column: \xff\n"
    ul.compare(reference, uu.invoke_paths(s, "lsipc", args, timeout: 5s)?)
  }
}

test test_lsipc_empty_semaphore_command_has_no_padding { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/ipcmk.out"
  let err = fp"{s.root}/ipcmk.err"
  let create = process.command_argv(p"/usr/bin/ipcmk", [p"/usr/bin/ipcmk", p"-S", p"2"], s.root, {}, b"", out, err, timeout: 5s)
  assert process.run(create)?.exited_with(0)
  let id = out.read_text()?.trim().fields()[-1]
  let remove = process.command_argv(p"/usr/bin/ipcrm", [p"/usr/bin/ipcrm", p"-s", fp"{id}"], s.root, {}, b"", out, err, timeout: 5s)
  defer { let _ = process.run(remove) }
  for extra in [[], ["--notruncate"], ["-c"], ["-P"], ["-o", "ID"]] {
    let pair = run_both(s, ["-s", "-i", id].extend(extra))?
    assert b"     0     0      0      0   0 \n" in pair.reference.stdout
    ul.compare(pair.reference, pair.candidate)
  }
  let script = uu.at(s, "semop-keeper.py")
  uu.write(s, "semop-keeper.py", "import ctypes,os,sys\nclass Op(ctypes.Structure): _fields_=[('num',ctypes.c_ushort),('op',ctypes.c_short),('flags',ctypes.c_short)]\nlibc=ctypes.CDLL(None)\nassert libc.semop(int(sys.argv[1]),ctypes.byref(Op(0,1,0)),1)==0\nprint('ready',flush=True)\nos.execv('/bin/cat',['cat'])\n")
  let keeper = ul.start_keeper(s, script, [id])?
  defer ul.stop_keeper(keeper)
  time.sleep(100ms)
  let live = run_both(s, ["-s", "-i", id])?
  ul.compare(live.reference, live.candidate)
  let terminal_args = [p"-s", p"-i", fp"{id}"]
  let vars = {LC_ALL: "C", TZ: "UTC"}
  let reference = contexts.terminal_reference(s, "lsipc", terminal_args, columns: 120, vars:)?
  let candidate = contexts.terminal_candidate(s, "lsipc", terminal_args, columns: 120, vars:)?
  assert ul.observed_equal(reference, candidate)
}

test test_lsipc_posix_name_preserves_and_escapes_bytes { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let object_path = b"/dev/shm/xsh-lsipc-\xc3\xa9\xff\\\"$`-test" as Path
  object_path.write(b"")
  defer object_path.remove()
  for locale in ["C", "C.UTF-8"] {
    for mode in [[], ["-l"], ["-r"], ["-e"], ["-n"], ["-J"]] {
      let pair = run_both_with_vars(s, ["-M", "-o", "NAME,OWNER"].extend(mode), vars: {LC_ALL: locale, TZ: "UTC"})?
      assert pair.reference.status == 0
      assert pair.reference.stdout == pair.candidate.stdout, f"{locale} {mode.join(" ")}"
      ul.compare(pair.reference, pair.candidate)
    }
  }
  let name = b"xsh-lsipc-\xc3\xa9\xff\\\"$`-test" as Path
  let args = [p"-M", p"-N", name, p"-o", p"NAME"]
  let reference = ul.reference_paths(s, "lsipc", args)?
  let candidate = uu.invoke_paths(s, "lsipc", args, timeout: 5s)?
  ul.compare(reference, candidate)
}

test test_lsipc_creator_command_preserves_and_escapes_bytes { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let script = uu.at(s, "command-keeper.py")
  uu.write(s, "command-keeper.py",
    """
import ctypes, os, signal, sys
if len(sys.argv) == 1:
    os.execv(os.fsencode(sys.executable), [os.fsencode(sys.executable), os.fsencode(__file__), b'', bytes([195,169,92,34,36]), b'a`b', bytes([255]), b'A' * 1100])
libc = ctypes.CDLL(None, use_errno=True)
identity = libc.shmget(0, 4096, 0o1600)
if identity < 0: raise OSError(ctypes.get_errno(), 'shmget')
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
try:
    print(identity, flush=True)
    sys.stdin.readline()
finally:
    libc.shmctl(identity, 0, None)

    """)
  let keeper = ul.start_keeper(s, script, [])?
  defer ul.stop_keeper(keeper)
  let id = keeper.ready
  for mode in [[], ["-l"], ["-r"], ["-e"], ["-n"], ["-J"]] {
    let pair = run_both(s, ["-m", "-o", "ID,COMMAND", "--notruncate"].extend(mode))?
    assert pair.reference.status == 0
    ul.compare(pair.reference, pair.candidate)
    if p"/dev/full".exists() {
      let args = [p"-m", p"-o", p"ID,COMMAND", p"--notruncate"].extend([fp"{item}" for item in mode])
      let vars = {LC_ALL: "C", TZ: "UTC"}
      let reference_words = ul.reference_argv(s, "lsipc", args, vars)?
      let candidate_words = uu.argv(s, "lsipc", args, vars)?
      let errors = uu.at(s, "full-error")
      let reference_status = process.run(process.command_argv(reference_words[0], reference_words, s.root, vars, b"", p"/dev/full", errors, timeout: 5s))?
      let reference_error = errors.read_bytes()?
      let candidate_status = process.run(process.command_argv(candidate_words[0], candidate_words, s.root, vars, b"", p"/dev/full", errors, timeout: 5s))?
      assert reference_status.exit_code()? == candidate_status.exit_code()?
      assert reference_error == errors.read_bytes()?
    }
  }
  let terminal_args = [p"-m", p"-o", p"ID,COMMAND", p"--notruncate"]
  let terminal_vars = {LC_ALL: "C", TZ: "UTC"}
  let reference = contexts.terminal_reference(s, "lsipc", terminal_args, columns: 120, vars: terminal_vars)?
  let candidate = contexts.terminal_candidate(s, "lsipc", terminal_args, columns: 120, vars: terminal_vars)?
  assert ul.observed_equal(reference, candidate)
  assert id != ""
  ul.keeper_send(keeper, "release")
  ul.finish_keeper(keeper)
}

test test_lsipc_regression_unicode_short_options { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  for locale in ["C", "C.UTF-8"] {
    for option in ["-é", "-bé"] {
      let pair = run_both_with_vars(s, [option], vars: {LC_ALL: locale, TZ: "UTC"})?
      ul.compare(pair.reference, pair.candidate)
    }
  }
}

test test_lsipc_regression_json_environment { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  for mode in ["compact", "lines", "other"] {
    let pair = run_both_with_vars(s, ["-g", "-J"], vars: {LC_ALL: "C", TZ: "UTC", LIBSMARTCOLS_JSON: mode})?
    ul.compare(pair.reference, pair.candidate)
  }
}

test test_lsipc_regression_repeated_selector_limit { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  let s = uu.scene(ctx)?
  for args in [["-m", "-m", "-m", "-m", "-m", "-m", "-m"], ["-qqqqqqqqqqqq", "-c", "-t"]] {
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
  }
}

test test_lsipc_regression_unicode_table { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let names = ["n一x", "nAx", "x\u{200c}", "x\u{200f}", "x\u{202a}", "x\u{202e}", "x\u{205f}", "x\u{206f}", "x\u{feff}", "x\u{fff9}", "x\u{fffa}", "x\u{fffb}", "x\u{fffe}", "x\u{ffff}", "x\u{10ffff}"]
  for name in names { fp"/dev/shm/{name}".write(b"") }
  defer { for name in names { fp"/dev/shm/{name}".remove() } }
  let pair = run_both_with_vars(s, ["-M", "-o", "NAME,PERMS"], vars: {LC_ALL: "C.UTF-8", TZ: "UTC"})?
  ul.compare(pair.reference, pair.candidate)
}

test test_lsipc_regression_detail_terminator { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/ipcmk.out"
  let err = fp"{s.root}/ipcmk.err"
  let create = process.command_argv(p"/usr/bin/ipcmk", [p"/usr/bin/ipcmk", p"-Q"], s.root, {}, b"", out, err, timeout: 5s)
  assert process.run(create)?.exited_with(0)
  let id = out.read_text()?.trim().fields()[-1]
  let remove = process.command_argv(p"/usr/bin/ipcrm", [p"/usr/bin/ipcrm", p"-q", fp"{id}"], s.root, {}, b"", out, err, timeout: 5s)
  defer { let _ = process.run(remove) }
  let pair = run_both(s, ["-q", "-i", id, "--"])?
  ul.compare(pair.reference, pair.candidate)
  let target = p"/dev/shm/--"
  target.write(b"")
  defer target.remove()
  let name = run_both(s, ["-M", "-N", "--"])?
  ul.compare(name.reference, name.candidate)
}

test test_lsipc_regression_mixed_detail_and_missing_id { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/ipcmk.out"
  let err = fp"{s.root}/ipcmk.err"
  let create = process.command_argv(p"/usr/bin/ipcmk", [p"/usr/bin/ipcmk", p"-Q"], s.root, {}, b"", out, err, timeout: 5s)
  assert process.run(create)?.exited_with(0)
  let id = out.read_text()?.trim().fields()[-1]
  let remove = process.command_argv(p"/usr/bin/ipcrm", [p"/usr/bin/ipcrm", p"-q", fp"{id}"], s.root, {}, b"", out, err, timeout: 5s)
  defer { let _ = process.run(remove) }
  let object = p"/dev/shm/xsh-lsipc-regression"
  object.write(b"")
  defer object.remove()
  for args in [["-q", "-i", id, "-M"], ["-q", "-i", "2147483647", "-M"], ["-M", "-N", "xsh-lsipc-regression", "-q"]] {
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
  }
}

test test_lsipc_regression_terminal_width { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let script = uu.at(s, "terminal-keeper.py")
  uu.write(s, "terminal-keeper.py", "import ctypes,os,sys\nif len(sys.argv)==1: os.execv(sys.executable,[sys.executable,__file__,'X'*370])\nlibc=ctypes.CDLL(None)\nid=libc.shmget(0,4096,0o1600)\nlibc.shmat.restype=ctypes.c_void_p\nlibc.shmat(id,None,0)\nlibc.shmctl(id,0,None)\nprint(id,flush=True)\nsys.stdin.readline()\n")
  let fixture = ul.start_keeper(s, script, [])?
  defer ul.stop_keeper(fixture)
  for args in [[p"-m", p"-o", p"COMMAND,COMMAND"], [p"-m", p"--noheadings"], [p"-m", p"--noheadings", p"--notruncate"]] {
    for columns in [40, 80, 270, 400] {
      let vars = {LC_ALL: "C", TZ: "UTC", COLUMNS: "200"}
      let reference = contexts.terminal_reference(s, "lsipc", args, columns:, vars:)?
      let candidate = contexts.terminal_candidate(s, "lsipc", args, columns:, vars:)?
      assert ul.observed_equal(reference, candidate), f"args={[a.display() for a in args].join(" ")} cols={columns} ref={reference.stdout.utf8() ?? ""} candidate={candidate.stdout.utf8() ?? ""}"
    }
  }
}

test test_lsipc_regression_display_cell_padding { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let paths = [p"/dev/shm/n一x", p"/dev/shm/nAx", p"/dev/shm/\u{301}x", p"/dev/shm/n\u{601}x", p"/dev/shm/n\u{ad}x", p"/dev/shm/n\u{2065}x"]
  for target in paths { target.write(b"") }
  defer { for target in paths { target.remove() } }
  let pair = run_both_with_vars(s, ["-M", "-o", "NAME,PERMS"], vars: {LC_ALL: "C.UTF-8", TZ: "UTC"})?
  ul.compare(pair.reference, pair.candidate)
}

test test_lsipc_regression_missing_id_with_other_resource { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let target = p"/dev/shm/xsh-lsipc-missing"
  target.write(b"")
  defer target.remove()
  let pair = run_both(s, ["-q", "-i", "2147483647", "-M"])?
  assert pair.reference.stderr == b"lsipc: id 2147483647 not found\n"
  ul.compare(pair.reference, pair.candidate)
  let args = [p"-q", p"-i", p"2147483647", p"-M"]
  let vars = {LC_ALL: "C", TZ: "UTC"}
  let reference = contexts.terminal_reference(s, "lsipc", args, columns: 120, vars:)?
  let candidate = contexts.terminal_candidate(s, "lsipc", args, columns: 120, vars:)?
  assert ul.observed_equal(reference, candidate)
  let words = uu.argv(s, "lsipc", args, vars)?
  let ref_words = ul.reference_argv(s, "lsipc", args, vars)?
  let output = fp"{s.root}/missing-id.out"
  let reference_status = process.run(process.command_argv(ref_words[0], ref_words, s.root, vars, b"", output, p"/dev/full", timeout: 5s))?
  let reference_output = output.read_bytes()?
  let status = process.run(process.command_argv(words[0], words, s.root, vars, b"", output, p"/dev/full", timeout: 5s))?
  assert reference_status.exited_with(1) and status.exited_with(1)
  assert reference_output == output.read_bytes()?
}

test test_lsipc_regression_negative_id_detail { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/ipcmk.out"
  let err = fp"{s.root}/ipcmk.err"
  let create = process.command_argv(p"/usr/bin/ipcmk", [p"/usr/bin/ipcmk", p"-M", p"4096"], s.root, {}, b"", out, err, timeout: 5s)
  assert process.run(create)?.exited_with(0)
  let first = out.read_text()?.trim().fields()[-1]
  let remove_first = process.command_argv(p"/usr/bin/ipcrm", [p"/usr/bin/ipcrm", p"-m", fp"{first}"], s.root, {}, b"", out, err, timeout: 5s)
  defer { let _ = process.run(remove_first) }
  assert process.run(create)?.exited_with(0)
  let second = out.read_text()?.trim().fields()[-1]
  let remove_second = process.command_argv(p"/usr/bin/ipcrm", [p"/usr/bin/ipcrm", p"-m", fp"{second}"], s.root, {}, b"", out, err, timeout: 5s)
  defer { let _ = process.run(remove_second) }
  for args in [["-m", "-i", first, "-o", "+SIZE", "-b"], ["-m", "-i", first, "-o", "+SIZE", "--"]] {
    let detail = run_both(s, args)?
    ul.compare(detail.reference, detail.candidate)
  }
  let pair = run_both(s, ["-m", "-i", "-7"])?
  ul.compare(pair.reference, pair.candidate)
}

test test_lsipc_regression_zero_limit { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let oracle = ul.reference_executable("lsipc")?
  let out = fp"{s.root}/zero.out"
  let err = fp"{s.root}/zero.err"
  let script = """
    set -eu
    export LC_ALL=C TZ=UTC
    qid=\$(/usr/bin/ipcmk -Q | awk '{print \$NF}')
    trap '/usr/bin/ipcrm -q \"\$qid\" 2>/dev/null || true' EXIT
    echo 0 > /proc/sys/kernel/msgmni
    env -u LIBSMARTCOLS_JSON \"\$4\" -g -J > \"\$1/ref\"
    env -u LIBSMARTCOLS_JSON \"\$2\" \"\$3/lsipc.xsh\" -- -g -J > \"\$1/cand\"
    cmp \"\$1/ref\" \"\$1/cand\"
    grep -q 'inf%' \"\$1/ref\"
    /usr/bin/ipcrm -q \"\$qid\"
    trap - EXIT
    env -u LIBSMARTCOLS_JSON \"\$4\" -g -J > \"\$1/ref\"
    env -u LIBSMARTCOLS_JSON \"\$2\" \"\$3/lsipc.xsh\" -- -g -J > \"\$1/cand\"
    cmp \"\$1/ref\" \"\$1/cand\"
    grep -q -- '-nan%' \"\$1/ref\"
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-c", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir, oracle]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 10s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}

test test_lsipc_regression_terminal_ignores_columns_when_sized { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let script = uu.at(s, "columns-keeper.py")
  uu.write(s, "columns-keeper.py", "import ctypes,sys\nlibc=ctypes.CDLL(None)\nid=libc.shmget(0,4096,0o1600)\nprint(id,flush=True)\nsys.stdin.readline()\nlibc.shmctl(id,0,None)\n")
  let fixture = ul.start_keeper(s, script, [])?
  defer ul.stop_keeper(fixture)
  let args = [p"-m", p"-o", p"ID,COMMAND"]
  for columns in [40, 80] {
    let vars = {LC_ALL: "C", TZ: "UTC", COLUMNS: "200"}
    let reference = contexts.terminal_reference(s, "lsipc", args, columns:, vars:)?
    let candidate = contexts.terminal_candidate(s, "lsipc", args, columns:, vars:)?
    assert ul.observed_equal(reference, candidate)
  }
}

test test_lsipc_without_procfs_empty_namespace { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let oracle = ul.reference_executable("lsipc")?
  let out = fp"{s.root}/no-proc.out"
  let err = fp"{s.root}/no-proc.err"
  let script = """
    mount -t tmpfs none /proc
    LC_ALL=C \"\$4\" -m > \"\$1/ref\" 2> \"\$1/referr\"
    LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -m > \"\$1/cand\" 2> \"\$1/canderr\"
    cmp \"\$1/ref\" \"\$1/cand\" && cmp \"\$1/referr\" \"\$1/canderr\"
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir, oracle]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 10s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}

test test_lsipc_global_without_procfs_fails_cleanly { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/no-proc-global.out"
  let err = fp"{s.root}/no-proc-global.err"
  let script = """
    mount -t tmpfs none /proc
    set +e
    LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -g > \"\$1/cand\" 2> \"\$1/canderr\"
    status=\$?
    set -e
    test \"\$status\" = 1
    test ! -s \"\$1/cand\"
    printf 'lsipc: cannot read IPC limits: System V IPC tables are unavailable\\n' | cmp - \"\$1/canderr\"
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 10s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}

test test_lsipc_posix_shmem_symlink_targets { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  assert (run.capture --text mount -t tmpfs none /dev/shm).status.exited_with(0)
  defer { run.status umount /dev/shm }
  p"/dev/shm/link".symlink(to: p"/etc/hostname")
  p"/dev/shm/dangle".symlink(to: p"/nonexistent-xsh-target")
  for args in [["-M"], ["-M", "-N", "dangle"]] {
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
  }
}

test test_lsipc_inaccessible_semaphore_elements { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let oracle = ul.reference_executable("lsipc")?
  let created = run.capture --text ipcmk -S 2 -p 000
  assert created.status.exited_with(0)
  let id = created.stdout.trim().fields()[-1]
  defer { run.status ipcrm -s $id }
  let script = fp"{ctx.core_dir}/lsipc.xsh"
  let reference = run.capture --text setpriv --inh-caps=-all --bounding-set=-all $oracle -s -i $id
  let candidate = run.capture --text setpriv --inh-caps=-all --bounding-set=-all ${ctx.xsh_bin} $script -- -s -i $id
  assert reference.status.exited_with(1) and candidate.status.exited_with(1)
  assert reference.stdout == candidate.stdout and reference.stderr == candidate.stderr
}

test test_lsipc_global_shared_memory_overflow { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let code = "import ctypes\nl=ctypes.CDLL(None); l.shmget.argtypes=[ctypes.c_int,ctypes.c_size_t,ctypes.c_int]\nfor n in [2**62,2**62+2**61,2**62]:\n i=l.shmget(0,n,0o11600); assert i>=0; print(i)"
  let created = run.capture --text python3 -c $code
  assert created.status.exited_with(0)
  let ids = created.stdout.fields()
  defer { for id in ids { run.status ipcrm -m $id } }
  assert ids.len() == 3
  for args in [["-g"], ["-g", "-m"]] {
    let pair = run_both(s, args)?
    ul.compare(pair.reference, pair.candidate)
  }
}


test test_lsipc_missing_global_limits { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let oracle = ul.reference_executable("lsipc")?
  let out = fp"{s.root}/limits.out"
  let err = fp"{s.root}/limits.err"
  let script = """
    mount -t tmpfs none /proc/sys/fs/mqueue
    for args in '-g' '-g -Q'; do
      LC_ALL=C \"\$4\" \$args > \"\$1/ref\"
      LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- \$args > \"\$1/cand\"
      cmp \"\$1/ref\" \"\$1/cand\"
    done
    mount -t tmpfs none /proc/sys
    for mode in -q -Q -m -s; do
      status=0; LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -g \$mode > \"\$1/cand\" 2> \"\$1/canderr\" || status=\$?
      test \"\$status\" = 1 && test ! -s \"\$1/cand\"
      grep -q '/proc/sys/' \"\$1/canderr\" && ! grep -q 'err\\[runtime' \"\$1/canderr\"
    done
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir, oracle]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 30s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}


test test_lsipc_global_page_sum_exceeds_int { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let code = """
    import ctypes, os, subprocess, sys
    libc = ctypes.CDLL(None, use_errno=True)
    libc.shmget.argtypes = [ctypes.c_int, ctypes.c_size_t, ctypes.c_int]
    ids = []
    try:
     for _ in range(4097):
      ident = libc.shmget(0, 2**63-1, 0o11600)
      assert ident >= 0, ctypes.get_errno()
      ids.append(ident)
     result = subprocess.run([sys.argv[1], sys.argv[2] + '/lsipc.xsh', '--', '-g', '-m', '-b', '--raw', '-o', 'RESOURCE,USED'], text=True, capture_output=True)
     assert result.returncode == 0, result.stderr
     rows = dict(line.split() for line in result.stdout.splitlines()[1:])
     assert int(rows['SHMALL']) == 4097 * (2**63-1) // os.sysconf('SC_PAGE_SIZE'), rows
    finally:
     for ident in ids: assert libc.shmctl(ident, 0, None) == 0
    
    """
  uu.write(s, "large-pages.py", code)
  let script = "echo 4097 > /proc/sys/kernel/shmmni\nexec python3 \"$1/large-pages.py\" \"$2\" \"$3\"\n"
  let out = fp"{s.root}/pages.out"
  let err = fp"{s.root}/pages.err"
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 120s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}


test test_lsipc_proc_subset_diagnostic { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/subset.out"
  let err = fp"{s.root}/subset.err"
  let script = """
    mount -t proc -o subset=pid proc /proc
    LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -m > \"\$1/cand\" 2> \"\$1/canderr\"
    test ! -s \"\$1/cand\" && test ! -s \"\$1/canderr\"
    status=0; LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -g -m > \"\$1/cand\" 2> \"\$1/canderr\" || status=\$?
    test \"\$status\" = 1 && test ! -s \"\$1/cand\"
    grep -q 'System V IPC tables are unavailable' \"\$1/canderr\" && ! grep -q 'procfs is not mounted' \"\$1/canderr\"
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 10s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}


test test_lsipc_missing_system_v_table { |ctx|
  return when ul.rerun_ipc_isolated(ctx)
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let out = fp"{s.root}/tables.out"
  let err = fp"{s.root}/tables.err"
  let script = """
    mount -t tmpfs none /proc/sysvipc
    for mode in -m -q -s; do
      LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- \$mode > \"\$1/cand\" 2> \"\$1/canderr\"
      test ! -s \"\$1/cand\" && test ! -s \"\$1/canderr\"
      status=0; LC_ALL=C \"\$2\" \"\$3/lsipc.xsh\" -- -g \$mode > \"\$1/cand\" 2> \"\$1/canderr\" || status=\$?
      test \"\$status\" = 1 && test ! -s \"\$1/cand\"
      grep -q 'System V IPC tables are unavailable' \"\$1/canderr\"
    done
    
    """
  let argv = [p"/usr/bin/unshare", p"-i", p"-m", p"-p", p"-f", p"--mount-proc", p"--propagation", p"private", p"/bin/sh", p"-ec", fp"{script}", p"test", s.root, s.ctx.xsh_bin, s.ctx.core_dir]
  let plan = process.command_argv(p"/usr/bin/unshare", argv, s.root, {}, b"", out, err, timeout: 10s)
  assert process.run(plan)?.exited_with(0), err.read_text()?
}
