type Task = {name: Str, deps: List[Str], input: Str?}
type Running = {handle: ProcessHandle, name: Str, spawned: Int}
type Launch = {task: Str, spawned: Int, reaped: Int, status: Int}

let root = fp"{args[0]}"
let jobs = args[1] as Int
let xsh = args[2]
let cache = args[3]
let barrier = args[4..]
let worker = fp"{process.script_path()?.parent()}/worker.xsh"
let graph = json.read(fp"{root}/graph.json")?.require(List[Task])?

var done: Set[Str] = set.empty()
var stopped: Set[Str] = set.empty()
var current: List[Str] = []
var failed: List[Str] = []
var blocked: List[Str] = []
var launches: List[Launch] = []
var pending = graph
var running: List[Running] = []

while ! pending.is_empty() or ! running.is_empty() {
  var waiting: List[Task] = []
  for task in pending {
    if task.deps |> any { |dep| dep in stopped } {
      stopped = stopped.add(task.name)
      blocked += [task.name]
      continue
    }
    let ready = task.deps |> all { |dep| dep in done }
    if ! ready or running.len() >= jobs {
      waiting += [task]
      continue
    }
    if fp"{root}/receipts/{task.name}.json".exists() {
      done = done.add(task.name)
      current += [task.name]
      continue
    }
    let log = fp"{root}/logs/{task.name}.log"
    let argv = ["xsh", worker.display(), root.display(), task.name, @barrier]
    let command = process.command_argv(xsh, argv, root, env: {XSH_PREPARED_CACHE: cache}, stdout: log, stderr: log)
    let spawned = time.boottime()?
    let handle = spawn command?
    running += [{handle, name: task.name, spawned}]
  }
  pending = waiting
  if running.is_empty() {
    guard pending.is_empty() else {
      eprint f"worker-dag: no task can start; {pending.len()} wait on missing inputs"
      exit 1
    }
    break
  }
  let next = process.wait_any([entry.handle for entry in running])?
  let reaped = time.boottime()?
  let entry = running[next.index]
  running = [other for other in running if other.name != entry.name]
  let status = next.status.exit_code() ?? -1
  launches += [{task: entry.name, spawned: entry.spawned, reaped, status}]
  if next.status.ok {
    done = done.add(entry.name)
  } else {
    stopped = stopped.add(entry.name)
    failed += [entry.name]
  }
}

print (json.encode({launches, current, failed, blocked})?)
if ! failed.is_empty() {
  eprint f"worker-dag: failed: {failed.join(", ")}; blocked: {blocked.join(", ")}"
  exit 1
}
