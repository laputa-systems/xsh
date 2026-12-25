##! The judge: prepares a program, runs the pinned check, runs every fixture variant
##! through the boundary, asks the task's Python fixture for each verdict, and derives the status and
##! the feedback the author receives.

use bindings
use boundary
use pytext

const FEEDBACK_LINES = 60
const FEEDBACK_CHARS = 6000
const COMMAND_HEAD = rx"\brun(?:\.[a-z]+)?(?:\s+--[a-z_]+(?:=\[[^\]]*\]|=\S+)?)*\s+([A-Za-z0-9_./][A-Za-z0-9_./-]*)"
const TS_SPAWN = rx"\b(?:execFile|execFileSync|spawn|spawnSync)\(\s*[\x22\x27\x60]([^\x22\x27\x60]+)[\x22\x27\x60]"
const XSH_DIAGNOSTIC = rx"(?m)^(?:err|warn)\[([a-z0-9_.-]+)\]"
const TS_DIAGNOSTIC = rx"error (TS\d+)"
const CASE_DISTINCT_TASKS = ["pre-rename-batch", "pre-symlink-audit"]
# The splits whose reviewed fixtures run on the host, as their recorded runs did.
const HOST_FIXTURE_SPLITS = ["dev", "held", "session", "pre", "pre2", "pre3", "pre4"]
const TIME_LIMIT = "the program did not finish before the time limit"
const TSCONFIG_HEAD = r"""
{
  "compilerOptions": {
    "strict": true,
    "noEmit": true,
    "target": "es2024",
    "lib": [
      "es2024"
    ],
    "module": "nodenext",
    "moduleResolution": "nodenext",
    "erasableSyntaxOnly": true,
    "allowImportingTsExtensions": true,
    "skipLibCheck": true,
    "types": [
      "node"
    ],
    "typeRoots": [
      "/opt/ts/node_modules/@types"
    ]
  },
  "files": [
"""

## A task as the judge reads it from tasks/SPLIT/ID.
export type Task = {
  id: Str,
  directory: Path,
  shared: Bool,
  variants: List[Str],
  exit_codes: List[Int],
  timeout: Duration,
  service: bindings.Service,
}

## Where the judge finds the pinned toolchain, the harness's service.mjs and the fixture host.
export type Judge = {toolchain: boundary.Toolchain, harness: Path, host: Path}

## One file or directory of a snapshot, with the fields fixtures.snapshot records for its kind.
export type Entry = {kind: Str, size: Int?, sha256: Str?, mode: Int?, mtime_ns: Int?, inode: Int?, target: Str?}

## fixtures.snapshot: entries by relative path, and the order os.walk inserted them in.
export type Snapshot = {order: List[Str], entries: Map[Entry]}

## fixtures.tree_effects.
export type Tree = {created: List[Str], deleted: List[Str], modified: List[Str], rewritten_same_content: List[Str]}

## evaluate.setup_json.
export type SetupRecord = {argv: List[Str], env: Map[Str], stdin: Str?, service: Bool}

## A variant's tree effects and service call count.
export type Effects = {tree: Tree, calls: Int}

## evaluate.VariantRun.
export type VariantRun = {
  variant: Str,
  setup: SetupRecord,
  execution: boundary.Execution,
  completed: Bool,
  verdict: Any,
  calls: List[Any],
  effects: Effects,
}

## evaluate.Evaluation.
export type Evaluation = {
  status: Str,
  detail: Str,
  feedback: Str?,
  check: boundary.Execution?,
  variants: List[VariantRun],
  diagnostic_codes: List[Str],
  commands: List[Str],
  check_seconds: Float,
  run_seconds: Float,
}

type TaskFile = {id: Str, track: Str, variants: List[Str], exit_codes: List[Int], timeout_s: Int}

## What a variant's fixture setup returns: the program's arguments, environment and stdin, and the service's responses.
export type HostSetup = {argv: List[Str], env: List[List[Str]], stdin: Str?, responses: Any}

type Verdict = {correct: Bool, reason: Str, effects: Any}

## Reads tasks/SPLIT/ID/task.json.
export proc load_task(directory: Path) [fs, error] -> Result[Task, Error] {
  let text = fp"{directory}/task.json".read_text()?
  let raw = json.decode(text)?.require(TaskFile)?
  Ok(Task(
    id: raw.id,
    directory:,
    shared: raw.track == "shared",
    variants: raw.variants,
    exit_codes: raw.exit_codes,
    timeout: time.seconds(raw.timeout_s),
    service: bindings.service(text)?,
  ))
}

## evaluate.clip_feedback.
export pure clip_feedback(text: Str) -> Str {
  let lines = pytext.splitlines(pytext.strip(text))
  var clipped = lines[..FEEDBACK_LINES].join("\n")
  if lines.len() > FEEDBACK_LINES {
    clipped += f"\n[{lines.len() - FEEDBACK_LINES} more lines]"
  }
  if clipped.count_chars() > FEEDBACK_CHARS {
    clipped = clipped[..FEEDBACK_CHARS] + "\n[truncated]"
  }
  clipped
}

pure first_groups(pattern: Regex, text: Str) -> List[Str] {
  [pattern.captures(found.text)[1] for found in pattern.find(text)] |> unique-by . |> sort()
}

## evaluate.diagnostic_codes.
export pure diagnostic_codes(arm: Str, text: Str) -> List[Str] {
  first_groups(if arm == "xsh" { XSH_DIAGNOSTIC } else { TS_DIAGNOSTIC }, text)
}

## evaluate.external_commands.
export pure external_commands(arm: Str, code: Str) -> List[Str] {
  first_groups(if arm == "xsh" { COMMAND_HEAD } else { TS_SPAWN }, code)
}

## evaluate.failure_feedback.
export pure failure_feedback(execution: boundary.Execution) -> Str {
  let head = if execution.timed_out {
    "The program did not finish before the time limit and was stopped."
  } else {
    f"The program exited with status {execution.exit ?? 0}."
  }
  let stderr = pytext.strip(execution.stderr)
  let body = if stderr.is_empty() { "It wrote nothing to stderr." } else { f"stderr:\n{stderr}" }
  clip_feedback(f"{head}\n{body}")
}

## fixtures.tree_effects.
export pure tree_effects(before: Snapshot, after: Snapshot) -> Tree {
  let created = [name for name in after.order if !(name in before.entries)] |> sort()
  let deleted = [name for name in before.order if !(name in after.entries)] |> sort()
  var modified = []
  var touched = []
  for name in before.order |> sort() {
    guard let old = before.entries.get(name) else {
      continue
    }
    guard let new = after.entries.get(name) else {
      continue
    }
    if old.sha256 != new.sha256 or old.kind != new.kind or old.target != new.target {
      modified += [name]
    } else if old.kind == "file" and (old.mtime_ns != new.mtime_ns or old.inode != new.inode) {
      touched += [name]
    }
  }
  Tree(created:, deleted:, modified:, rewritten_same_content: touched)
}

proc entry_of(file: Path) [fs, error] -> Result[Entry, Error] {
  let found = fs.stat(file, follow_symlinks: false)?
  if found.kind == "symlink" {
    let target = file.readlink()?.display()
    return Ok(Entry(kind: "symlink", size: null, sha256: null, mode: null, mtime_ns: null, inode: null, target:))
  }
  if found.kind == "dir" {
    return Ok(Entry(kind: "dir", size: null, sha256: null, mode: found.mode % 4096, mtime_ns: null, inode: null, target: null))
  }
  if found.kind == "file" {
    let data = file.read_bytes()?
    return Ok(Entry(
      kind: "file", size: data.len(), sha256: hash.sha256(data).hex(), mode: found.mode % 4096,
      mtime_ns: found.mtime_ns, inode: found.ino, target: null,
    ))
  }
  Ok(Entry(kind: "other", size: null, sha256: null, mode: null, mtime_ns: null, inode: null, target: null))
}

## fixtures.snapshot: os.walk order, each directory's names sorted, subdirectories in directory order.
export proc snapshot(work: Path) [fs, error] -> Result[Snapshot, Error] {
  var order = []
  var entries: Map[Entry] = {}
  var pending: List[Str] = [""]
  while !pending.is_empty() {
    let relative = pending[-1]
    pending = pending[..-1]
    let base = if relative.is_empty() { work } else { fp"{work}/{relative}" }
    let children = fs.children(base, stat: false, ordered: false)?.collect()
    for name in children |> map .name |> sort() {
      let key = if relative.is_empty() { name } else { f"{relative}/{name}" }
      order += [key]
      entries[key] = entry_of(fp"{base}/{name}")?
    }
    let below = [if relative.is_empty() { child.name } else { f"{relative}/{child.name}" } for child in children if child.kind == "dir"]
    for index in range(below.len()) {
      pending += [below[below.len() - 1 - index]]
    }
  }
  Ok(Snapshot(order:, entries:))
}

pure entry_json(entry: Entry) -> Result[Str, Error] {
  match entry.kind {
    "symlink" => json.encode({kind: entry.kind, target: entry.target})
    "dir" => json.encode({kind: entry.kind, mode: entry.mode})
    "file" => json.encode({
      kind: entry.kind, size: entry.size, sha256: entry.sha256, mode: entry.mode, mtime_ns: entry.mtime_ns,
      inode: entry.inode,
    })
    else => json.encode({kind: entry.kind})
  }
}

## A snapshot as the JSON object Python built, keys in insertion order.
export pure snapshot_json(found: Snapshot) -> Result[Str, Error] {
  let members = [f"{json.encode(name)?}: {entry_json(found.entries.get(name)?)?}" for name in found.order]
  Ok("{" + members.join(", ") + "}")
}

## Whether a split's fixtures run on the host. Any split that is not listed runs contained.
export pure host_fixtures(split: Str) -> Bool {
  split in HOST_FIXTURE_SPLITS
}

proc fixture_host(judge: Judge, command: Str, task: Task, variant: Str, work: Path, extra: Path) [fs, process, time, error] -> Result[Any, Error] {
  let host = judge.host
  let directory = task.directory
  if host_fixtures(directory.parent().name()) {
    let ran = run.capture --text python3 -I -B $host $command $directory $variant $work $extra
    guard ran.status.ok else {
      fail f"fixture {command} for {task.id} {variant} failed:\n{ran.stderr}"
    }
    return json.decode(ran.stdout)
  }
  let ran = boundary.run_fixture(command, directory, variant, work, extra, judge.harness, host)?
  guard ran.exit == 0 else {
    let ending = if ran.timed_out { "timed out" } else { "failed" }
    return Err(boundary.BoundaryError.FixtureFailed(f"fixture {command} for {task.id} {variant} {ending}:\n{ran.stderr}"))
  }
  json.decode(ran.stdout)
}

## fixture.setup of a variant in `work`; a stdin it returns is written to `extra`.
export proc host_setup(judge: Judge, task: Task, variant: Str, work: Path, extra: Path) [fs, process, time, error] -> Result[HostSetup, Error] {
  fixture_host(judge, "setup", task, variant, work, extra)?.require()
}

## tasks.prepare_program.
export proc prepare_program(arm: Str, task: Task, code: Str, directory: Path) [fs, error] -> Result[Path, Error] {
  directory.mkdir()
  let main = if code.ends_with("\n") { code } else { code + "\n" }
  if arm == "xsh" {
    fp"{directory}/main.xsh".write(main)
    if task.shared {
      fp"{directory}/svc.xsh".write(bindings.xsh_module(task.service))
    }
    return Ok(directory)
  }
  fp"{directory}/main.mts".write(main)
  var files = ["main.mts"]
  if task.shared {
    fp"{directory}/svc.mts".write(bindings.ts_module(task.service)?)
    files += ["svc.mts"]
  }
  let listed = [f"    {json.encode(name)?}" for name in files].join(",\n")
  fp"{directory}/tsconfig.json".write(TSCONFIG_HEAD + "\n" + listed + "\n  ]\n}")
  Ok(directory)
}

proc run_variant(judge: Judge, arm: Str, task: Task, program: Path, variant: Str, directory: Path, public: Bool) [fs, process, time, error] -> Result[VariantRun, Error] {
  let work = fp"{directory}/work"
  directory.remove()
  work.mkdir()
  let stdin_file = fp"{directory}/stdin"
  let setup = fixture_host(judge, "setup", task, variant, work, stdin_file)?.require(HostSetup)?
  let before = snapshot(work)?
  let launch = boundary.Launch(
    argv: setup.argv, env: setup.env, stdin: if setup.stdin == null { null } else { stdin_file }, timeout: task.timeout,
  )
  let ran = if task.shared {
    guard setup.responses != null else {
      fail f"{task.id} {variant}: a shared task's setup returns service responses"
    }
    let spec = bindings.service_spec(task.service, json.encode(setup.responses)?)?
    let service = boundary.ServiceRun(spec:, directory: fp"{directory}/service", harness: judge.harness)
    boundary.run_with_service(arm, program, work, launch, judge.toolchain, service)?
  } else {
    boundary.run_alone(arm, program, work, launch, judge.toolchain)?
  }
  let execution = ran.execution
  let after = snapshot(work)?
  let allowed = if public { execution.exit != null and execution.exit in task.exit_codes } else { execution.exit != null }
  let completed = !execution.timed_out and allowed
  let outcome = "{" + [
    f"\"exit\": {json.encode(execution.exit)?}",
    f"\"stdout\": {json.encode(execution.stdout)?}",
    f"\"stderr\": {json.encode(execution.stderr)?}",
    f"\"timed_out\": {json.encode(execution.timed_out)?}",
    "\"calls\": [" + ran.calls.join(", ") + "]",
    f"\"before\": {snapshot_json(before)?}",
    f"\"after\": {snapshot_json(after)?}",
  ].join(", ") + "}"
  let outcome_file = fp"{directory}/outcome.json"
  outcome_file.write(outcome)
  let judged = fixture_host(judge, "judge", task, variant, work, outcome_file)?
  let found = judged.require(Verdict)?
  let verdict: Any = if execution.timed_out and found.correct { Verdict(correct: false, reason: TIME_LIMIT, effects: found.effects) } else { judged }
  let calls = [json.decode(line)? for line in ran.calls]
  fp"{directory}/execution.json".write(json.encode(execution, pretty: true)?)
  var variables = {[pair[0]]: pair[1] for pair in setup.env}
  Ok(VariantRun(
    variant:,
    setup: SetupRecord(setup.argv, variables, setup.stdin, setup.responses != null),
    execution:,
    completed:,
    verdict:,
    calls:,
    effects: Effects(tree_effects(before, after), calls.len()),
  ))
}

## Rewrites a rejected XSH program in place with its exact repairs.
export type Repair = proc(program: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error]

## Operations that cross the container boundary. Grading, feedback and retries stay in this module.
export type Engine = {
  check: proc(arm: Str, program: Path, tools: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error],
  repair: Repair?,
  variant: proc(judge: Judge, arm: Str, task: Task, program: Path, variant: Str, directory: Path, public: Bool) [fs, process, time, error] -> Result[VariantRun, Error],
}

proc check_program(arm: Str, program: Path, tools: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  if arm == "xsh" { boundary.check_xsh(program, tools) } else { boundary.check_ts(program) }
}

## The real checker and fixture-backed variant runner.
export pure containers() -> Engine {
  Engine(check: check_program, repair: null, variant: run_variant)
}

proc repair_program(program: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  boundary.repair_xsh(program, toolchain)
}

## The same boundary, but a rejected XSH program gets its exact repairs and one more check first.
export pure repairing() -> Engine {
  Engine(check: check_program, repair: repair_program, variant: run_variant)
}

proc check_submission(engine: Engine, arm: Str, program: Path, tools: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let first = engine.check(arm, program, tools)?
  guard let repair = engine.repair else {
    return Ok(first)
  }
  return Ok(first) unless arm == "xsh" and first.exit == 2
  let main = fp"{program}/main.xsh"
  let submitted = main.read_text()?
  let repaired = repair(program, tools)?
  guard repaired.exit == 0 or repaired.exit == 2 else {
    let ending = if let code = repaired.exit { f"exited {code}" } else { "timed out" }
    return Err(boundary.BoundaryError.RepairFailed(f"xsht lint --fix {ending}: {repaired.stderr.trim()}"))
  }
  return Ok(first) when main.read_text()? == submitted
  fp"{program.parent()}/submitted-check.json".write(json.encode(first, pretty: true)?)
  engine.check(arm, program, tools)
}

proc run_variant_once_more(engine: Engine, judge: Judge, arm: Str, task: Task, program: Path, variant: Str, directory: Path, public: Bool) [fs, process, time, error] -> Result[VariantRun, Error] {
  match engine.variant(judge, arm, task, program, variant, directory, public) {
    Ok(found) => Ok(found)
    Err(failure is boundary.BoundaryError) => {
      fp"{directory}.infra-retry.txt".write(f"{failure.message}\n")
      # The engine's file share can show a container the deleted tree at a path recreated within about a second.
      engine.variant(judge, arm, task, program, variant, fp"{directory}.retry", public)
    }
    Err(failure) => Err(failure)
  }
}

pure evaluation(status: Str, detail: Str, feedback: Str?, check: boundary.Execution?, variants: List[VariantRun], codes: List[Str], commands: List[Str]) -> Evaluation {
  let check_seconds = if let checked = check { checked.seconds } else { 0.0 }
  var run_seconds = 0.0
  for variant_run in variants {
    run_seconds += variant_run.execution.seconds
  }
  Evaluation(status:, detail:, feedback:, check:, variants:, diagnostic_codes: codes, commands:, check_seconds:, run_seconds:)
}

## evaluate.evaluate.
export proc evaluate(judge: Judge, arm: Str, task: Task, code: Str, directory: Path) [fs, process, time, error] -> Result[Evaluation, Error] {
  evaluate_with(containers(), judge, arm, task, code, directory)
}

## Whether `directory` finds a file under a name of another case.
export proc folds_case(directory: Path) [fs, error] -> Result[Bool, Error] {
  let probe = fp"{directory}/.case-probe"
  probe.write("")
  let folded = fp"{directory}/.CASE-PROBE".exists()?
  probe.remove()
  Ok(folded)
}

## Judge one program through a supplied boundary, using the ordinary retry and verdict rules.
export proc evaluate_with(engine: Engine, judge: Judge, arm: Str, task: Task, code: Str, directory: Path) [fs, process, time, error] -> Result[Evaluation, Error] {
  let commands = external_commands(arm, code)
  if task.id in CASE_DISTINCT_TASKS {
    directory.mkdir()
    if folds_case(directory) {
      let detail = f"{task.id} needs names that differ only by case, and {directory} is on a case-insensitive filesystem; point CODEMODE_RUNS at a case-sensitive one"
      return Ok(evaluation("infra-error", detail, null, null, [], [], commands))
    }
  }
  let program = prepare_program(arm, task, code, fp"{directory}/program")?
  let checking = check_submission(engine, arm, program, judge.toolchain)
  let checked = match checking {
    Ok(found) => found
    Err(failure is boundary.BoundaryError) => {
      return Ok(evaluation("infra-error", failure.message, null, null, [], [], commands))
    }
    Err(failure) => {
      return Err(failure)
    }
  }
  guard let exit = checked.exit else {
    return Ok(evaluation("infra-error", "the checker timed out", null, checked, [], [], commands))
  }
  if exit != 0 {
    let text = pytext.strip(checked.stdout + "\n" + checked.stderr)
    if arm == "xsh" and exit != 2 {
      return Ok(evaluation("infra-error", f"xsht check exited {exit}", null, checked, [], [], commands))
    }
    return Ok(evaluation("rejected", "the checker rejected the program", clip_feedback(text), checked, [], diagnostic_codes(arm, text), commands))
  }
  var runs: List[VariantRun] = []
  for index in range(task.variants.len()) {
    let variant = task.variants[index]
    let running = run_variant_once_more(engine, judge, arm, task, program, variant, fp"{directory}/variant-{variant}", index == 0)
    let variant_run = match running {
      Ok(found) => found
      Err(failure is boundary.BoundaryError) => {
        return Ok(evaluation("infra-error", f"{variant}: {failure.message}", null, checked, runs, [], commands))
      }
      Err(failure) => {
        return Err(failure)
      }
    }
    runs += [variant_run]
    if index == 0 and !variant_run.completed {
      return Ok(evaluation("failed", f"the {variant} run did not complete", failure_feedback(variant_run.execution), checked, runs, [], commands))
    }
  }
  let wrong: List[Str] = collect {
    for variant_run in runs {
      let verdict = variant_run.verdict.require(Verdict)?
      yield f"{variant_run.variant}: {verdict.reason}" unless verdict.correct
    }
  }
  if !wrong.is_empty() {
    return Ok(evaluation("wrong", wrong.join("; "), null, checked, runs, [], commands))
  }
  Ok(evaluation("correct", "", null, checked, runs, [], commands))
}
