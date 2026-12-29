##! The tasks of the Luna commands: a split's task directories, validated as tasks.validate
##! does, their references and wrong programs, and the digest a plan pins.

use bindings
use luna

const REQUIRED = ["id", "split", "track", "families", "description", "variants", "exit_codes", "timeout_s", "xsh_api", "ts_modules"]
const CRASH_STATUSES = [1, 3]

## A task split.
export enum Split: Str { Dev = "dev", Held = "held", Session = "session", Pre = "pre", Pre2 = "pre2", Pre3 = "pre3", Pre4 = "pre4", Pre5 = "pre5" }

## A task as the planner, the prompt and the smoke read it.
export type Task = {
  id: Str,
  directory: Path,
  split: Split,
  track: luna.Track,
  description: Str,
  xsh_api: List[Str],
  ts_modules: List[Str],
  service: bindings.Service,
}

## A known-wrong program of a task.
export type Wrong = {name: Str, arm: luna.Arm, code: Str}

type TaskFile = {
  id: Str,
  split: Split,
  track: luna.Track,
  description: Str,
  exit_codes: List[Int],
  xsh_api: List[Str],
  ts_modules: List[Str],
}

type CapabilityInput = {id: Str, input: Map[Any]}

## Whether the task calls the fixture service.
export pure shared(task: Task) -> Bool {
  task.track == .Shared
}

proc read_task(directory: Path) [fs, error] -> Result[Task, Error] {
  let text = fp"{directory}/task.json".read_text()?
  let decoded = json.decode(text)?
  let raw: Map[Any] = decoded.require()?
  let missing = [key for key in REQUIRED if key not in raw]
  guard missing.is_empty() else {
    fail f"{directory}/task.json lacks {missing.join(", ")}"
  }
  let data = decoded.require(TaskFile)?
  guard data.id == directory.name() else {
    fail f"{directory}: id {data.id} differs from the directory name"
  }
  let capabilities = json.get(decoded, ["capabilities"], []).require(List[CapabilityInput])?
  if data.track == .Shared and capabilities.is_empty() {
    fail f"{directory}: a shared task declares capabilities"
  }
  let crash = [code for code in data.exit_codes if code in CRASH_STATUSES]
  if data.exit_codes.is_empty() or !crash.is_empty() {
    fail f"{directory}: exit_codes must be nonempty and exclude 1 and 3, the crash statuses"
  }
  for capability in capabilities {
    if capability.input.is_empty() {
      fail f"{directory}: {capability.id} declares no input field"
    }
  }
  Ok(Task(
    id: data.id,
    directory:,
    split: data.split,
    track: data.track,
    description: data.description,
    xsh_api: data.xsh_api,
    ts_modules: data.ts_modules,
    service: bindings.service(text)?,
  ))
}

## tasks.load: every task of a split in directory order, validated, keeping those `only` names.
export proc load(tasks_root: Path, split: Split, only: List[Str]) [fs, error] -> Result[List[Task], Error] {
  let root = fp"{tasks_root}/{split}"
  guard root.exists() else {
    return Ok([])
  }
  let directories = fs.children(root)? |> where .kind == "dir" |> map .path |> sort()
  let found: List[Task] = collect {
    for directory in directories {
      guard fp"{directory}/task.json".exists() else {
        continue
      }
      let task = read_task(directory)?
      yield task when only.is_empty() or task.id in only
    }
  }
  let known = found |> map .id
  let unknown = [id for id in only if id not in known] |> unique-by . |> sort()
  guard unknown.is_empty() else {
    fail f"no {split} task named {unknown.join(", ")}"
  }
  Ok(found)
}

## Task.digest: SHA-256 over each of task.json and fixture.py as name, NUL, content, NUL.
export proc digest(task: Task) [fs, error] -> Result[Str, Error] {
  let nul = bytes.from_ints([0])?
  let parts: List[Bytes] = collect {
    for name in ["task.json", "fixture.py"] {
      yield @[bytes.from_text(name), nul, fp"{task.directory}/{name}".read_bytes()?, nul]
    }
  }
  Ok(hash.sha256(bytes.concat(parts)).hex())
}

pure extension(arm: luna.Arm) -> Str {
  match arm {
    luna.Xsh => ".xsh"
    luna.Ts => ".mts"
  }
}

## Task.reference.
export proc reference(task: Task, arm: luna.Arm) [fs, error] -> Result[Str, Error] {
  fp"{task.directory}/reference{extension(arm)}".read_text()
}

## Task.wrong_programs: wrong/*.xsh and wrong/*.mts in name order.
export proc wrong_programs(task: Task) [fs, error] -> Result[List[Wrong], Error] {
  let wrong = fp"{task.directory}/wrong"
  guard wrong.exists() and wrong.is_dir() else {
    return Ok([])
  }
  let found: List[Wrong] = collect {
    for program in fs.children(wrong)? |> map .path |> sort() {
      let name = program.name()
      if name.ends_with(".xsh") {
        yield Wrong(name: name[..-4], arm: .Xsh, code: program.read_text()?)
      } else if name.ends_with(".mts") {
        yield Wrong(name: name[..-4], arm: .Ts, code: program.read_text()?)
      }
    }
  }
  Ok(found)
}
