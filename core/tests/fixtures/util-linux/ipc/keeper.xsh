##! IPC object keeper for the lsipc tests.
##!
##! Starts as root and creates the selected classes of System V and POSIX IPC
##! objects for an owner, some of them created by an observer and handed to
##! the owner, then seeds activity on each so that lsipc has send, receive,
##! attach and operation times and PIDs to show. It prints the objects as one
##! JSON line, answers "snapshot" with the kernel's current state of each and
##! removes every object at "release", at end of input, on any failure and on
##! TERM, INT or HUP, which end it with status 128 + N. Every call that the
##! kernel checks against credentials runs with the effective uid and gid of
##! the creator or the owner.
##!
##! Usage: xsh keeper.xsh --owner-uid N --owner-gid N --observer-uid N
##!          --observer-gid N --resource KIND [--resource KIND]...
##! KIND is sysv_queue, sysv_shmem, sysv_semaphore, posix_mqueue, posix_shmem
##! or posix_semaphore, each at most once.

const handled: Map[Int] = {TERM: 15, INT: 2, HUP: 1}
const kinds = ["sysv_queue", "sysv_shmem", "sysv_semaphore", "posix_mqueue", "posix_shmem", "posix_semaphore"]
const missing_errnos = [43, 22, 2]
const first_message = b"xsh-ipc-first"
const second_message = b"xsh-ipc-second"

type Ids = {uid: Int, gid: Int}

type Resource = {
  kind: Str,
  id: Int?,
  name: Str?,
  lookup_name: Str?,
  owner: Ids,
  creator: Ids,
  creator_pid: Int,
  mode: Int,
  size: Int,
  attachment: Int?,
  path: Path?,
  discovery_path: Path?,
}

type Options = {owner: Ids, observer: Ids, kinds: List[Str]}

## Takes the effective uid and gid of ids; the saved ids stay root.
proc become(ids: Ids) [process, error] -> Result[Unit, Error] {
  unix.set_resgid(real: null, effective: ids.gid, saved: null)?
  unix.set_resuid(real: null, effective: ids.uid, saved: null)?
  Ok()
}

proc become_root() [process, error] -> Result[Unit, Error] {
  unix.set_resuid(real: null, effective: 0, saved: null)?
  unix.set_resgid(real: null, effective: 0, saved: null)?
  Ok()
}

proc sysv_kind(kind: Str) -> Str {
  match kind {
    "sysv_queue" => "queue"
    "sysv_shmem" => "shmem"
    else => "semaphore"
  }
}

type Spec = {kind: Str, name: Str?, owner: Ids, creator: Ids, mode: Int, size: Int}

## The objects of one class, in creation order.
proc plan(kind: Str, token: Str, options: Options) -> List[Spec] {
  let owner = options.owner
  let observer = options.observer
  match kind {
    "posix_mqueue" => [
      Spec(kind: kind, name: f"/xi{token}r", owner: owner, creator: owner, mode: 0o644, size: 0),
      Spec(kind: kind, name: f"/xi{token}p", owner: owner, creator: owner, mode: 0o600, size: 0),
    ]
    "posix_shmem" => [
      Spec(kind: kind, name: f"/xs{token}r", owner: owner, creator: owner, mode: 0o644, size: 4096),
      Spec(kind: kind, name: f"/xs{token}p", owner: owner, creator: owner, mode: 0o600, size: 4096),
    ]
    "posix_semaphore" => [
      Spec(kind: kind, name: f"/xe{token}r", owner: owner, creator: owner, mode: 0o644, size: 0),
      Spec(kind: kind, name: f"/xe{token}p", owner: owner, creator: owner, mode: 0o600, size: 0),
    ]
    else => {
      let size = if kind == "sysv_shmem" { 4096 } else { 0 }
      [
        Spec(kind: kind, name: null, owner: owner, creator: owner, mode: 0o644, size: size),
        Spec(kind: kind, name: null, owner: owner, creator: owner, mode: 0o600, size: size),
        Spec(kind: kind, name: null, owner: owner, creator: observer, mode: 0o600, size: size),
      ]
    }
  }
}

## Creates the object as its creator, with one call, so that a failure leaves
## nothing behind and a success is registered for cleanup at once.
proc create(spec: Spec) [fs, process, error] -> Result[Resource, Error] {
  let name = spec.name ?? ""
  become(spec.creator)?
  let made = create_object(spec, name)
  become_root()?
  let id = made?
  let lookup_name = match spec.kind {
    "posix_mqueue" => spec.name
    "posix_shmem" | "posix_semaphore" => name[1..]
    else => null
  }
  Ok(Resource(kind: spec.kind, id: id, name: spec.name, lookup_name: lookup_name, owner: spec.owner,
    creator: spec.creator, creator_pid: process.current_pid()?, mode: spec.mode, size: spec.size,
    attachment: null, path: null, discovery_path: null))
}

proc create_object(spec: Spec, name: Str) [fs, process, error] -> Result[Int?, Error] {
  match spec.kind {
    "posix_mqueue" => {
      unix.close_fd(linux.mq_create(bytes.from_text(name), spec.mode)?)?
      Ok(null)
    }
    "posix_shmem" => {
      let fd = unix.open_fd(fp"/dev/shm/{name[1..]}", write: true, flags: ["create", "exclusive"], mode: spec.mode)?
      unix.close_fd(fd)?
      Ok(null)
    }
    "posix_semaphore" => {
      linux.posix_semaphore_create(bytes.from_text(name), spec.mode, value: 0)?
      Ok(null)
    }
    else => {
      let count = if spec.kind == "sysv_semaphore" { 2 } else { spec.size }
      Ok(linux.sysv_create(sysv_kind(spec.kind), spec.mode, size: count)?)
    }
  }
}

proc give_to_owner(target: Path, made: Resource) [fs, error] -> Result[Unit, Error] {
  fs.chown(target, {uid: made.owner.uid, gid: made.owner.gid, name: "", home: p"/", shell: "/"})?
  fs.chgrp(target, {gid: made.owner.gid, members: [], name: ""})?
  target.chmod(made.mode)?
  Ok()
}

## Hands a System V object from its creator to its owner.
proc hand_over(made: Resource) [process, error] -> Result[Unit, Error] {
  become(made.creator)?
  let changed = linux.sysv_set_owner(sysv_kind(made.kind), made.id ?? -1, uid: made.owner.uid,
    gid: made.owner.gid, mode: made.mode)
  become_root()?
  changed
}

## Seeds activity as the owner so that lsipc has times and PIDs to show. Returns
## the resource with what cleanup needs: a shared memory attachment or the
## semaphore's files.
proc seed(made: Resource) [fs, process, error] -> Result[Resource, Error] {
  let name = made.name ?? ""
  if made.kind.starts_with("sysv_") { hand_over(made)? }
  var paths = made
  if made.kind == "posix_semaphore" {
    let plain = fp"/dev/shm/{name[1..]}"
    let discovery = fp"/dev/shm/sem.{name[1..]}"
    if plain.exists()? {
      fs.link(plain, discovery)?
      paths.path = plain
      paths.discovery_path = discovery
    } else {
      guard discovery.exists()? else { return Err(error.failure(f"{plain}: semaphore file not found")) }
      paths.path = discovery
    }
  }
  become(made.owner)?
  let seeded = seed_as_owner(paths, name)
  become_root()?
  let result = seeded?
  match made.kind {
    "posix_mqueue" => give_to_owner(fp"/dev/mqueue/{name[1..]}", made)?
    "posix_shmem" => give_to_owner(fp"/dev/shm/{name[1..]}", made)?
    "posix_semaphore" => give_to_owner(result.path ?? p"/dev/null", made)?
    else => {}
  }
  Ok(result)
}

proc seed_as_owner(made: Resource, name: Str) [fs, process, error] -> Result[Resource, Error] {
  let id = made.id ?? -1
  match made.kind {
    "sysv_queue" => {
      linux.msg_send(id, first_message)?
      linux.msg_send(id, second_message)?
      let _ = linux.msg_receive(id, 256)?
      Ok(made)
    }
    "sysv_shmem" => {
      let first = linux.shm_attach(id)?
      linux.shm_write(first, 0, b"\x01")?
      linux.shm_detach(first)?
      var attached = made
      attached.attachment = linux.shm_attach(id)?
      Ok(attached)
    }
    "sysv_semaphore" => {
      linux.semop(id, 0, 1)?
      linux.semop(id, 0, -1)?
      linux.semop(id, 0, 2)?
      linux.semop(id, 1, 3)?
      Ok(made)
    }
    "posix_mqueue" => {
      let fd = linux.mq_open(bytes.from_text(name), write: true)?
      let sent = send_and_receive(fd)
      unix.close_fd(fd)?
      sent?
      Ok(made)
    }
    "posix_shmem" => {
      fp"/dev/shm/{name[1..]}".truncate(made.size)?
      Ok(made)
    }
    else => {
      linux.posix_semaphore_post(bytes.from_text(name))?
      Ok(made)
    }
  }
}

proc send_and_receive(fd: Int) [process, error] -> Result[Unit, Error] {
  linux.mq_send(fd, first_message)?
  linux.mq_send(fd, second_message)?
  let _ = linux.mq_receive(fd, linux.mq_attributes(fd)?.msgsize)?
  Ok()
}

## The row of /proc/sysvipc/TABLE for the object, every column as text.
proc sysv_snapshot(made: Resource) [fs, process, error] -> Result[Map[Any], Error] {
  let table = match made.kind {
    "sysv_queue" => "msg"
    "sysv_shmem" => "shm"
    else => "sem"
  }
  let column = match made.kind {
    "sysv_queue" => "msqid"
    "sysv_shmem" => "shmid"
    else => "semid"
  }
  let lines = fp"/proc/sysvipc/{table}".read_lines()?
  let columns = lines[0].fields()
  let id = made.id ?? -1
  var id_index = 0
  while id_index < columns.len() and columns[id_index] != column { id_index += 1 }
  for line in lines[1..] {
    let values = line.fields()
    if values.len() != columns.len() or values[id_index] != f"{id}" { continue }
    var state: Map[Any] = {}
    for index in range(columns.len()) {
      state[columns[index]] = values[index]
    }
    if made.kind == "sysv_semaphore" {
      var elements: List[Map[Any]] = []
      var element_values: List[Int] = []
      for index in range(2) {
        let element = linux.system_v_semaphore_element(id, index)?
        elements += [{value: element.value, waiting_for_increase: element.waiting_for_increase,
          waiting_for_zero: element.waiting_for_zero, pid: element.pid}]
        element_values += [element.value]
      }
      state["elements"] = elements
      state["values"] = element_values
    }
    return Ok(state)
  }
  Err(error.failure(f"registered System V IPC id disappeared: {id}"))
}

proc stat_snapshot(target: Path) [fs, error] -> Result[Map[Any], Error] {
  let metadata = fs.stat(target)?
  Ok({
    uid: metadata.uid,
    gid: metadata.gid,
    mode: metadata.mode % 0o10000,
    size: metadata.size,
    mtime_ns: metadata.mtime_ns,
    ctime_ns: metadata.ctime_ns,
  })
}

proc posix_snapshot(made: Resource) [fs, process, error] -> Result[Map[Any], Error] {
  let name = made.name ?? ""
  match made.kind {
    "posix_shmem" => stat_snapshot(fp"/dev/shm/{name[1..]}")
    "posix_semaphore" => {
      var state = stat_snapshot(made.path ?? fp"/dev/shm/sem.{name[1..]}")?
      state["value"] = linux.posix_semaphore_value(bytes.from_text(name))?
      Ok(state)
    }
    else => {
      var state = stat_snapshot(fp"/dev/mqueue/{name[1..]}")?
      let fd = linux.mq_open(bytes.from_text(name))?
      let attributes = linux.mq_attributes(fd)
      unix.close_fd(fd)?
      let read = attributes?
      state["attributes"] = {maxmsg: read.maxmsg, msgsize: read.msgsize, curmsgs: read.curmsgs}
      Ok(state)
    }
  }
}

proc snapshot(created: List[Resource]) [fs, process, error] -> Result[Str, Error] {
  var states: List[Map[Any]] = []
  for made in created {
    become(made.owner)?
    let state = if made.kind.starts_with("sysv_") { sysv_snapshot(made) } else { posix_snapshot(made) }
    become_root()?
    states += [{kind: made.kind, id: made.id, name: made.name, state: state?}]
  }
  json.encode({resources: states})
}

proc removal(made: Resource) [fs, process, error] -> Result[Unit, Error] {
  let name = made.name ?? ""
  match made.kind {
    "sysv_queue" | "sysv_semaphore" => linux.sysv_remove(sysv_kind(made.kind), made.id ?? -1)
    "sysv_shmem" => {
      if let attachment = made.attachment { linux.shm_detach(attachment)? }
      linux.sysv_remove("shmem", made.id ?? -1)
    }
    "posix_mqueue" => linux.mq_unlink(bytes.from_text(name))
    "posix_shmem" => fp"/dev/shm/{name[1..]}".remove()
    else => {
      let unlinked = linux.posix_semaphore_unlink(bytes.from_text(name))
      if let discovery = made.discovery_path {
        if discovery.exists()? { discovery.remove()? }
      }
      unlinked
    }
  }
}

## Removes every object, newest first, as its owner. An object that is already
## gone counts as removed; any other failure is reported after the rest.
proc cleanup(created: List[Resource]) [fs, io, process, error] -> Result[Unit, Error] {
  become_root()?
  var failures: List[Str] = []
  var index = created.len()
  while index > 0 {
    index -= 1
    let made = created[index]
    become(made.owner)?
    let removed = removal(made)
    become_root()?
    if let Err(failure) = removed {
      if (failure.errno ?? 0) in missing_errnos { continue }
      let label = if let id = made.id { f"{id}" } else { made.name ?? "" }
      failures += [f"{made.kind} {label}: {failure.message}"]
    }
  }
  guard failures.is_empty() else {
    return Err(error.failure("IPC fixture cleanup failed: " + failures.join("; ")))
  }
  Ok()
}

proc parse_options(argv: List[Str]) [error] -> Result[Options, Error] {
  var numbers: Map[Int] = {}
  var selected: List[Str] = []
  var index = 0
  while index < argv.len() {
    guard index + 1 < argv.len() else { return Err(error.failure(f"{argv[index]} needs a value")) }
    let option = argv[index]
    let value = argv[index + 1]
    if option == "--resource" {
      guard value in kinds else { return Err(error.failure(f"unsupported IPC resource class: {value}")) }
      guard value not in selected else { return Err(error.failure("each IPC resource class may be selected only once")) }
      selected += [value]
    } else if option in ["--owner-uid", "--owner-gid", "--observer-uid", "--observer-gid"] {
      numbers[option] = value.parse_int()?
    } else {
      return Err(error.failure(f"unknown option {option}"))
    }
    index += 2
  }
  guard numbers.len() == 4 and ! selected.is_empty() else {
    return Err(error.failure("--owner-uid, --owner-gid, --observer-uid, --observer-gid and --resource are required"))
  }
  let owner = Ids(uid: numbers.get("--owner-uid")?, gid: numbers.get("--owner-gid")?)
  let observer = Ids(uid: numbers.get("--observer-uid")?, gid: numbers.get("--observer-gid")?)
  guard owner.uid > 0 and owner.gid > 0 and observer.uid > 0 and observer.gid > 0 else {
    return Err(error.failure("IPC fixture identities must be non-root"))
  }
  guard owner.uid != observer.uid else { return Err(error.failure("owner and observer UIDs must differ")) }
  Ok(Options(owner: owner, observer: observer, kinds: selected))
}

proc send(line: Str) [io, error] -> Result[Unit, Error] {
  io.write_stdout(line + "\n")
  io.flush_stdout()
  Ok()
}

proc serve(argv: List[Str]) [fs, io, process, time, error] -> Result[Int, Error] {
  guard applet.current_euid() == 0 else { return Err(error.failure("IPC fixture keeper must start with effective UID 0")) }
  let options = parse_options(argv)?
  unix.signal_setup(handled.keys())
  var created: List[Resource] = []
  defer {
    if let Err(failure) = cleanup(created) { eprint "IPC fixture keeper: ${failure.message}" }
  }
  let token = random.bytes(5)?.base32().lower()
  for kind in options.kinds {
    for spec in plan(kind, token, options) {
      let made = create(spec)?
      created += [made]
      let seeded = seed(made)?
      created = created[..created.len() - 1] + [seeded]
    }
  }
  var listed: List[Map[Any]] = []
  for made in created {
    listed += [{
      kind: made.kind, id: made.id, name: made.name, lookup_name: made.lookup_name,
      owner_uid: made.owner.uid, owner_gid: made.owner.gid,
      creator_uid: made.creator.uid, creator_gid: made.creator.gid, creator_pid: made.creator_pid,
      mode: made.mode, size: made.size,
    }]
  }
  send(json.encode({pid: process.current_pid()?, owner_uid: options.owner.uid,
    observer_uid: options.observer.uid, resources: listed})?)?
  while true {
    let received = unix.take_signals()?
    return Ok(128 + (handled.get(received[0]) ?? 0)) when ! received.is_empty()
    if unix.poll_fd(0, ["readable"], timeout_ms: 50)?.is_empty() {
      continue
    }
    let request = io.stdin_line() ?? "release"
    if request == "release" { return Ok(0) }
    guard request == "snapshot" else {
      return Err(error.failure("IPC fixture keeper expected snapshot or release on stdin"))
    }
    send(snapshot(created)?)?
  }
  Ok(0)
}

match serve(args) {
  Ok(code) => exit code
  Err(failure) => {
    eprint "IPC fixture keeper: ${failure.message}"
    exit 1
  }
}
