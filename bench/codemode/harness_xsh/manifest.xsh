##! The pilot route's manifest: create and load of the manifest.json of a trials or sessions matrix, with the
##! shuffled schedule and the toolchain, image, context and task digests the matrix runs on.

use config
use contexts
use plan
use prompts
use pyjson
use tasks

const SCHEMA = "codemode-manifest/1"

## A context the manifest pins by digest.
export type Pin = {file: Str, sha256: Str, bytes: Int}

## manifest.json as the matrix commands read it back.
export type Manifest = {
  schema: Str,
  phase: Str,
  split: tasks.Split,
  created: Str,
  model: Str,
  thinking_requested: Str,
  pi_version: Str,
  contexts: Map[Pin?],
  tasks: Map[Str],
  samples: Int,
  seed: Int,
  jobs: Int,
  schedule: List[plan.Cell],
}

## What a matrix is made of.
export type Matrix = {
  phase: Str,
  split: tasks.Split,
  tasks: List[tasks.Task],
  conditions: List[prompts.ConditionName],
  samples: Int,
  seed: Int,
  jobs: Int,
}

pure text(value: Str) -> Result[Str, Error] {
  json.encode(value)
}

## manifest.log_event: one line of events.jsonl under out, stamped with the time.
export proc log_event(out: Path, members: List[pyjson.Member]) [fs, time, error] {
  let lock = fs.lock(fp"{out}/events.jsonl.lock")?
  let at = time.format(time.now() * 1000000, "%Y-%m-%dT%H:%M:%SZ", utc: true)?
  let line = pyjson.object([pyjson.Member(key: "at", value: json.encode(at)?), @members])?
  let events = fp"{out}/events.jsonl"
  let before = if events.exists() { events.read_text()? } else { "" }
  events.write_atomic(before + line + "\n")
  fs.unlock(lock)
}

## The member that names an event.
export pure event_name(name: Str) -> Result[pyjson.Member, Error] {
  Ok(pyjson.Member(key: "event", value: json.encode(name)?))
}

## manifest.harness_revision: the checkout the matrix ran from, as the events log and the manifest record it.
export proc harness_revision(root: Path) [process, error] -> Result[List[pyjson.Member], Error] {
  let head = run.text git -C $root rev-parse HEAD
  let changes = run.text git -C $root status --porcelain -- bench/codemode
  Ok([
    pyjson.Member(key: "head", value: text(head.trim())?),
    pyjson.Member(key: "bench_dirty", value: json.encode(!changes.trim().is_empty())?),
    pyjson.Member(key: "lane_base", value: text(config.LANE_BASE)?),
    pyjson.Member(key: "toolchain_revision", value: text(config.TOOLCHAIN_REVISION)?),
    pyjson.Member(key: "sx_revision", value: text(config.SX_REVISION)?),
  ])
}

proc pin_json(paths: config.Paths, condition: prompts.Condition) [fs, error] -> Result[Str, Error] {
  let contexts_root = fp"{paths.bench}/contexts"
  guard let body = prompts.context_text(contexts_root, condition)? else {
    return Ok("null")
  }
  let file = condition.context ?? ""
  pyjson.object([
    pyjson.Member(key: "file", value: text(file)?),
    pyjson.Member(key: "sha256", value: text(contexts.digest(body))?),
    pyjson.Member(key: "bytes", value: f"{body.byte_len()}"),
  ])
}

proc pi_version(pi: Path) [process, error] -> Result[Str, Error] {
  let ran = run.capture --text $pi --version
  Ok(ran.stdout.trim())
}

## manifest.create: writes manifest.json under out, which must not hold one, and reads it back.
export proc create(paths: config.Paths, out: Path, matrix: Matrix, pi: Path) [env, fs, process, time, error] -> Result[Manifest, Error] {
  let file = fp"{out}/manifest.json"
  guard !file.exists() else {
    fail f"{file} exists; resume it with --resume or pick a new --out"
  }
  out.mkdir()
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  let images = plan.image_pins(arch)?
  let pins = config.toolchain_sha256(arch)
  let root = paths.bench.parent().parent()
  let created = time.format(time.now() * 1000000, "%Y-%m-%dT%H:%M:%SZ", utc: true)?
  let uname = system.uname()?
  let contexts_json = pyjson.object([
    pyjson.Member(key: f"{name}", value: pin_json(paths, prompts.condition(name))?) for name in matrix.conditions
  ])?
  let digests = pyjson.object([pyjson.Member(key: task.id, value: text(tasks.digest(task)?)?) for task in matrix.tasks])?
  let task_ids = matrix.tasks |> map { |task| task.id }
  let cells = plan.schedule(task_ids, matrix.conditions, matrix.samples, matrix.seed)?
  let schedule = pyjson.array([plan.cell_json(cell)? for cell in cells])
  let body = pyjson.object([
    pyjson.Member(key: "schema", value: text(SCHEMA)?),
    pyjson.Member(key: "phase", value: text(matrix.phase)?),
    pyjson.Member(key: "split", value: text(f"{matrix.split}")?),
    pyjson.Member(key: "created", value: text(created)?),
    pyjson.Member(key: "model", value: text(config.PILOT_MODEL)?),
    pyjson.Member(key: "thinking_requested", value: text(config.PILOT_THINKING)?),
    pyjson.Member(key: "pi_version", value: text(pi_version(pi)?)?),
    pyjson.Member(key: "toolchain", value: pyjson.object([
      pyjson.Member(key: "xsh", value: text(pins.xsh)?), pyjson.Member(key: "xsht", value: text(pins.xsht)?),
    ])?),
    pyjson.Member(key: "images", value: pyjson.object([
      pyjson.Member(key: "xsh", value: text(images.xsh)?),
      pyjson.Member(key: "xsh_id", value: text(images.xsh_id)?),
      pyjson.Member(key: "ts_tag", value: text(images.ts_tag)?),
      pyjson.Member(key: "ts_id", value: text(images.ts_id)?),
      pyjson.Member(key: "ts_tree", value: text(images.ts_tree)?),
      pyjson.Member(key: "ts_base", value: text(images.ts_base)?),
    ])?),
    pyjson.Member(key: "harness", value: pyjson.object(harness_revision(root)?)?),
    pyjson.Member(key: "host", value: pyjson.object([
      pyjson.Member(key: "platform", value: text(f"{uname.sysname}-{uname.release}-{uname.machine}")?),
    ])?),
    pyjson.Member(key: "extraction_rule", value: text(prompts.EXTRACTION_RULE)?),
    pyjson.Member(key: "contexts", value: contexts_json),
    pyjson.Member(key: "tasks", value: digests),
    pyjson.Member(key: "samples", value: f"{matrix.samples}"),
    pyjson.Member(key: "seed", value: f"{matrix.seed}"),
    pyjson.Member(key: "jobs", value: f"{matrix.jobs}"),
    pyjson.Member(key: "schedule", value: schedule),
  ])?
  file.write(pyjson.indented(body)?)
  load(out)
}

## manifest.load: the manifest under out, which must be a codemode-manifest/1 file.
export proc load(out: Path) [fs, error] -> Result[Manifest, Error] {
  let file = fp"{out}/manifest.json"
  let found: Manifest = json.read(file)?.require()?
  guard found.schema == SCHEMA else {
    fail f"{file} is not a {SCHEMA} manifest"
  }
  Ok(found)
}
