##! The offline Luna plan for the dev, pre, pre2, pre3 and explore splits, its
##! schedules, and the digests it pins, written in the layout Python's json.dumps gave recorded plans. The harness map pins this
##! port's files and the Python the fixtures run on.

use config
use luna
use prompts
use pyjson
use pyrandom
use tasks

const LUNA_SCHEMA = "codemode-luna-plan/1"
## Source of the arm64 development binaries, generated guide and API.
export const MODULE_REVISION = "bcdf9b71c45a7617005ab7ddee4e40a87d749646"
const DEV_TASKS = ["dev-audit-errors", "dev-config-set", "dev-config-sync", "dev-file-inventory", "dev-restock", "dev-run-jobs"]
const DEV_SEED = 20261211
const EXPLORE_SEED = 20261213
const CONTEXTS_PREFIX = "contexts/"

## The files of bench/codemode a Luna run executes, pinned by the plan.
export const HARNESS_FILES = [
  "harness/fixtures.py",
  "harness/service.mjs",
  "harness_xsh/bindings.xsh",
  "harness_xsh/boundary.xsh",
  "harness_xsh/codemode.xsh",
  "harness_xsh/config.xsh",
  "harness_xsh/contexts.xsh",
  "harness_xsh/evaluate.xsh",
  "harness_xsh/feedback_replay.xsh",
  "harness_xsh/fixture_host.py",
  "harness_xsh/luna.xsh",
  "harness_xsh/luna_report.xsh",
  "harness_xsh/manifest.xsh",
  "harness_xsh/model.xsh",
  "harness_xsh/parity.xsh",
  "harness_xsh/pilot.xsh",
  "harness_xsh/plan.xsh",
  "harness_xsh/prompts.xsh",
  "harness_xsh/pyjson.xsh",
  "harness_xsh/pynum.xsh",
  "harness_xsh/pyrandom.xsh",
  "harness_xsh/pytext.xsh",
  "harness_xsh/report.xsh",
  "harness_xsh/session.xsh",
  "harness_xsh/tasks.xsh",
  "harness_xsh/trial.xsh",
]

## A Luna plan's split, manifest.LUNA_SPLITS.
export enum Split: Str { Dev = "dev", Pre = "pre", Pre2 = "pre2", Pre3 = "pre3", Explore = "explore" }

## One scheduled cell.
export type Cell = {cell: Str, task: Str, condition: prompts.ConditionName, sample: Int, order: Int}

## A task with the digest the plan pins.
export type Pinned = {task: tasks.Task, digest: Str}

## A context the plan pins.
export type ContextPin = {name: prompts.ConditionName, file: Str, sha256: Str}

## What a plan is made from: everything it pins is read before it is built.
export type Inputs = {
  split: Split,
  tasks: List[Pinned],
  contexts: List[ContextPin],
  samples: Int,
  jobs: Int,
  arch: config.Arch,
  harness: List[pyjson.Member],
  registration: Registration?,
  route: config.AuthorRoute,
}

## A preregistration's frozen aid.
export type Aid = {file: Str, sha256: Str}

type Aids = {xsh: Aid, ts: Aid}

type Wanted = {split: tasks.Split, native: Int, shared_capability: Int}

type Design = {samples_per_arm: Int}

## The parts of a preregistration the plan reads, and the file's digest.
export type Registration = {aids: Aids, tasks: Wanted, design: Design, digest: Str}

type RegistrationFile = {aids: Aids, tasks: Wanted, design: Design}

type Draft = {task: Str, condition: prompts.ConditionName, sample: Int}

## Whether the split is one of manifest.PREREGISTERED_SPLITS.
export pure preregistered(split: Split) -> Bool {
  split == .Pre or split == .Pre2 or split == .Pre3
}

pure numbered(drafts: List[Draft]) -> List[Cell] {
  [Cell(cell: f"{drafts[order].task}/{drafts[order].condition}/{drafts[order].sample}", task: drafts[order].task, condition: drafts[order].condition, sample: drafts[order].sample, order:) for order in range(drafts.len())]
}

## manifest.schedule: every task, condition and sample, shuffled by random.Random(seed).
export pure schedule(task_ids: List[Str], conditions: List[prompts.ConditionName], samples: Int, seed: Int) -> Result[List[Cell], Error] {
  var drafts: List[Draft] = [
    Draft(task:, condition:, sample:)
    for task in task_ids
    for condition in conditions
    for sample in range(samples)
  ]
  let order = pyrandom.shuffled_indices(seed, drafts.len())?
  Ok(numbered([drafts[index] for index in order]))
}

## manifest.alternating_schedule: tasks in id order; xsh runs first when the task index plus the sample is even.
export pure alternating_schedule(task_ids: List[Str], xsh: prompts.ConditionName, samples: Int) -> List[Cell] {
  let sorted = task_ids |> sort()
  let drafts: List[Draft] = collect {
    for sample in range(samples) {
      for index in range(sorted.len()) {
        let task = sorted[index]
        let first: List[prompts.ConditionName] = if (index + sample) % 2 == 0 { [xsh, .Ts] } else { [.Ts, xsh] }
        yield @[Draft(task:, condition:, sample:) for condition in first]
      }
    }
  }
  numbered(drafts)
}

## manifest.preregistration: the registration file of a preregistered split.
export proc registration_file(bench: Path, split: Split) [fs, error] -> Result[Path, Error] {
  match split {
    Pre => Ok(fp"{bench}/preregistration.json")
    Pre2 => Ok(fp"{bench}/preregistration-2.json")
    Pre3 => Ok(fp"{bench}/preregistration-3.json")
    else => fail f"the {split} split has no preregistration"
  }
}

## Reads a preregistration and its digest.
export proc read_registration(bench: Path, split: Split) [fs, error] -> Result[Registration, Error] {
  let file = registration_file(bench, split)?
  let raw = json.read(file)?.require(RegistrationFile)?
  Ok(Registration(...raw, digest: hash.sha256(file)?.hex()))
}

## manifest.registered_xsh: the XSH condition that reads the aid a preregistration froze.
export pure registered_xsh(registration: Registration, split: Split) -> Result[prompts.ConditionName, Error] {
  let file = registration.aids.xsh.file
  let frozen = if file.starts_with(CONTEXTS_PREFIX) { file[CONTEXTS_PREFIX.count_chars()..] } else { file }
  for condition in prompts.conditions() {
    return Ok(condition.name) when condition.arm == .Xsh and condition.context == frozen
  }
  fail f"the {split} preregistration freezes {frozen}, which no XSH condition reads"
}

## The XSH condition a plan uses: a preregistered split fixes it, only explore may pick another than xsh-luna.
export pure plan_xsh(split: Split, requested: prompts.ConditionName, registration: Registration?) -> Result[prompts.ConditionName, Error] {
  if let registered = registration {
    let frozen = registered_xsh(registered, split)?
    guard requested == .XshLuna or requested == frozen else {
      fail f"the {split} preregistration freezes {frozen}"
    }
    return Ok(frozen)
  }
  guard requested == .XshLuna or split == .Explore else {
    fail "only an exploratory plan may use another XSH guide"
  }
  Ok(requested)
}

## The author route a plan uses: preregistered and development plans keep Luna, only an exploratory plan may pick another.
export pure plan_route(split: Split, route: config.AuthorRoute) -> Result[config.AuthorRoute, Error] {
  guard route == .Luna or split == .Explore else {
    fail f"the {split} split runs the luna route; --route {route} is only for --split explore"
  }
  Ok(route)
}

## The author route a stored plan records; a plan without a route key is a Luna plan.
export pure stored_route(text: Str) -> Result[config.AuthorRoute, Error] {
  let found = json.get(json.decode(text)?, ["route"], null)
  if found == null { Ok(.Luna) } else { found.require(Str)?.require() }
}

pure route_members(route: config.AuthorRoute) -> Result[List[pyjson.Member], Error] {
  match route {
    config.Luna => Ok([
      pyjson.Member(key: "provider", value: text(config.LUNA_PROVIDER)?),
      pyjson.Member(key: "model", value: text(config.LUNA_MODEL)?),
      pyjson.Member(key: "reasoning", value: text(config.LUNA_REASONING)?),
    ])
    config.MuseEmber => Ok([
      pyjson.Member(key: "provider", value: text(config.MUSE_PROVIDER)?),
      pyjson.Member(key: "model", value: text(config.MUSE_MODEL)?),
      pyjson.Member(key: "reasoning", value: text(config.MUSE_REASONING)?),
    ])
  }
}

pure route_identity(route: config.AuthorRoute) -> Result[List[pyjson.Member], Error] {
  match route {
    config.Luna => Ok([pyjson.Member(key: "isolation", value: pyjson.array([text(flag)? for flag in config.PI_ISOLATION]))])
    config.MuseEmber => Ok([
      pyjson.Member(key: "route", value: text(f"{route}")?),
      pyjson.Member(key: "isolation", value: pyjson.array([text(flag)? for flag in config.MUSE_ISOLATION])),
      pyjson.Member(key: "system_setting", value: text(config.MUSE_SYSTEM_PROMPT_KEY)?),
    ])
  }
}

pure without_prefix(file: Str) -> Str {
  if file.starts_with(CONTEXTS_PREFIX) { file[CONTEXTS_PREFIX.count_chars()..] } else { file }
}

pure pinned_digest(contexts: List[ContextPin], file: Str) -> Str? {
  for context in contexts {
    return context.sha256 when context.file == file
  }
  null
}

pure registered_cells(inputs: Inputs, registration: Registration, xsh: prompts.ConditionName) -> Result[List[Cell], Error] {
  let wanted = registration.tasks
  guard [pinned for pinned in inputs.tasks if pinned.task.split != wanted.split].is_empty() else {
    fail f"the preregistered plan only accepts tasks from the {wanted.split} split"
  }
  let native = [pinned for pinned in inputs.tasks if pinned.task.track == .Native].len()
  let shared = [pinned for pinned in inputs.tasks if pinned.task.track == .Shared].len()
  guard native == wanted.native and shared == wanted.shared_capability else {
    fail f"the preregistration needs {wanted.native} native and {wanted.shared_capability} shared tasks, found {native} and {shared}"
  }
  for aid in [registration.aids.xsh, registration.aids.ts] {
    let name = without_prefix(aid.file)
    guard pinned_digest(inputs.contexts, name) == aid.sha256 else {
      fail f"{name} differs from the digest the preregistration froze"
    }
  }
  Ok(alternating_schedule(inputs.tasks |> map { |pinned| pinned.task.id }, xsh, registration.design.samples_per_arm))
}

pure text(value: Str) -> Result[Str, Error] {
  json.encode(value)
}

pure members(pairs: List[pyjson.Member]) -> Result[Str, Error] {
  pyjson.object(pairs)
}

## One scheduled cell as the JSON object a plan or manifest lists.
export pure cell_json(cell: Cell) -> Result[Str, Error] {
  members([
    pyjson.Member(key: "cell", value: text(cell.cell)?),
    pyjson.Member(key: "task", value: text(cell.task)?),
    pyjson.Member(key: "condition", value: text(f"{cell.condition}")?),
    pyjson.Member(key: "sample", value: f"{cell.sample}"),
    pyjson.Member(key: "order", value: f"{cell.order}"),
  ])
}

pure design(inputs: Inputs, xsh: prompts.ConditionName) -> Result[List[pyjson.Member], Error] {
  let task_ids = inputs.tasks |> map { |pinned| pinned.task.id }
  let conditions: List[prompts.ConditionName] = [xsh, .Ts]
  match inputs.split {
    Dev => {
      let foreign = [pinned for pinned in inputs.tasks if pinned.task.id not in DEV_TASKS or pinned.task.split != .Dev]
      guard foreign.is_empty() else {
        fail "the Luna development plan only accepts the registered development tasks"
      }
      let cells = schedule(task_ids, conditions, 1, DEV_SEED)?
      Ok([
        pyjson.Member(key: "purpose", value: text("development-only")?),
        pyjson.Member(key: "samples", value: "1"),
        pyjson.Member(key: "seed", value: f"{DEV_SEED}"),
        pyjson.Member(key: "schedule", value: pyjson.array([cell_json(cell)? for cell in cells])),
      ])
    }
    Explore => {
      let foreign = [pinned for pinned in inputs.tasks if pinned.task.split != .Dev and pinned.task.split != .Held]
      guard foreign.is_empty() else {
        fail "an exploratory plan only takes tasks from dev, held"
      }
      let cells = schedule(task_ids, conditions, inputs.samples, EXPLORE_SEED)?
      Ok([
        pyjson.Member(key: "purpose", value: text("exploratory")?),
        pyjson.Member(key: "samples", value: f"{inputs.samples}"),
        pyjson.Member(key: "seed", value: f"{EXPLORE_SEED}"),
        pyjson.Member(key: "schedule", value: pyjson.array([cell_json(cell)? for cell in cells])),
      ])
    }
    else => {
      guard let registration = inputs.registration else {
        fail f"the {inputs.split} plan needs its preregistration"
      }
      let cells = registered_cells(inputs, registration, xsh)?
      let samples = registration.design.samples_per_arm
      Ok([
        pyjson.Member(key: "purpose", value: text("preregistered")?),
        pyjson.Member(key: "preregistration", value: text(registration.digest)?),
        pyjson.Member(key: "samples", value: f"{samples}"),
        pyjson.Member(key: "schedule", value: pyjson.array([cell_json(cell)? for cell in cells])),
      ])
    }
  }
}

## manifest.luna_plan as the text of luna-plan.json, final newline included.
export pure luna_plan(inputs: Inputs, xsh: prompts.ConditionName) -> Result[Str, Error] {
  guard !inputs.tasks.is_empty() else {
    fail "a Luna plan needs at least one task"
  }
  let pins = config.toolchain_sha256(inputs.arch)
  let route = members(route_members(plan_route(inputs.split, inputs.route)?)?)?
  let budget = members([
    pyjson.Member(key: "programs", value: f"{config.MAX_PROGRAMS}"),
    pyjson.Member(key: "cpus", value: text(config.CONTAINER_CPUS)?),
    pyjson.Member(key: "memory", value: text(config.CONTAINER_MEMORY)?),
    pyjson.Member(key: "pids", value: text(config.CONTAINER_PIDS)?),
    pyjson.Member(key: "output_tokens_per_call", value: f"{config.LUNA_OUTPUT_TOKEN_LIMIT}"),
    pyjson.Member(key: "author_seconds_per_call", value: f"{config.LUNA_AUTHOR_TIMEOUT_S}"),
  ])?
  let contexts = members([
    pyjson.Member(key: f"{context.name}", value: members([pyjson.Member(key: "file", value: text(context.file)?), pyjson.Member(key: "sha256", value: text(context.sha256)?)])?)
    for context in inputs.contexts
  ])?
  let plan = members([
    pyjson.Member(key: "schema", value: text(LUNA_SCHEMA)?),
    pyjson.Member(key: "split", value: text(f"{inputs.split}")?),
    pyjson.Member(key: "requested", value: route),
    pyjson.Member(key: "required_evidence", value: text("provider-response")?),
    pyjson.Member(key: "system", value: text(config.SYSTEM_PROMPT)?),
    @route_identity(inputs.route)?,
    pyjson.Member(key: "budget", value: budget),
    pyjson.Member(key: "extraction_rule", value: text(prompts.EXTRACTION_RULE)?),
    pyjson.Member(key: "arch", value: text(f"{inputs.arch}")?),
    pyjson.Member(key: "toolchain_expected", value: members([pyjson.Member(key: "xsh", value: text(pins.xsh)?), pyjson.Member(key: "xsht", value: text(pins.xsht)?)])?),
    pyjson.Member(key: "images_expected", value: members([
      pyjson.Member(key: "xsh", value: text(config.XSH_IMAGE)?),
      pyjson.Member(key: "ts_tree", value: text(config.ts_tree_sha256(inputs.arch))?),
      pyjson.Member(key: "ts_base", value: text(config.TS_BASE_IMAGE)?),
    ])?),
    pyjson.Member(key: "harness", value: members(inputs.harness)?),
    pyjson.Member(key: "contexts", value: contexts),
    pyjson.Member(key: "tasks", value: members([pyjson.Member(key: pinned.task.id, value: text(pinned.digest)?) for pinned in inputs.tasks])?),
    pyjson.Member(key: "jobs", value: f"{inputs.jobs}"),
    @design(inputs, xsh)?,
  ])?
  Ok(pyjson.indented(plan)? + "\n")
}

## Module diagnostics can opt into an independently qualified Linux pair.
export proc verify_module_toolchain(toolchain: Path, arch: config.Arch) [env, fs, error] {
  if let Ok(revision) = env.get("CODEMODE_MODULE_REVISION") {
    guard revision == MODULE_REVISION and arch == .Aarch64 else {
      fail f"unsupported module toolchain {revision} on {arch}"
    }
    let pins = config.ToolchainPins(
      xsh: "a9ae147664db20b74f59da18039a124cb559c4b7833ec5438ccb98e272d433be",
      xsht: "d25cf3c2ccfe573ce53ca605521c35352b9f367c90d069cb210e070e279f2395",
    )
    verify_pair(toolchain, pins)
  } else {
    verify_toolchain(toolchain, arch)
  }
}

## manifest.verify_toolchain: the toolchain's digests must equal the architecture's pins.
export proc verify_toolchain(toolchain: Path, arch: config.Arch) [fs, error] {
  verify_pair(toolchain, config.toolchain_sha256(arch))
}

proc verify_pair(toolchain: Path, expected: config.ToolchainPins) [fs, error] {
  let found = config.ToolchainPins(xsh: hash.sha256(fp"{toolchain}/xsh")?.hex(), xsht: hash.sha256(fp"{toolchain}/xsht")?.hex())
  guard found == expected else {
    fail f"toolchain changed: {json.encode(found)?} != {json.encode(expected)?}"
  }
}

proc image_layers(reference: Str) [process, error] -> Result[List[Str], Error] {
  let format = "{{json .RootFS.Layers}}"
  let found = run.capture --text docker image inspect $reference --format $format
  guard found.status.ok else {
    fail f"image {reference} is not loaded: {found.stderr.trim()}"
  }
  json.decode(found.stdout)?.require()
}

## The images a run executes in: the pinned names, the IDs they load as and the digest of the TypeScript tree.
export type Images = {xsh: Str, xsh_id: Str, ts_tag: Str, ts_id: Str, ts_tree: Str, ts_base: Str}

## manifest.verify_images: the TypeScript image is built on the pinned base and holds the pinned /opt/ts, and
## the XSH image is loaded.
export proc verify_images(arch: config.Arch) [process, time, error] {
  let _ = image_pins(arch)?
}

## manifest.verify_images' record of the images it verified.
export proc image_pins(arch: config.Arch) [process, time, error] -> Result[Images, Error] {
  let base = image_layers(config.TS_BASE_IMAGE)?
  let layers = image_layers(config.TS_IMAGE_TAG)?
  guard layers.len() >= base.len() and layers[..base.len()] == base else {
    fail f"{config.TS_IMAGE_TAG} is not built on {config.TS_BASE_IMAGE}; rebuild bench/codemode/ts"
  }
  let digest_tree = "cd /opt/ts && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum"
  let image = config.TS_IMAGE_TAG
  let digested = run.capture --text --timeout=300s docker run --rm --network none $image sh -c $digest_tree
  guard digested.status.ok else {
    fail f"could not digest /opt/ts in {config.TS_IMAGE_TAG}: {digested.stderr.trim()}"
  }
  let tree = digested.stdout.fields()[0]
  let expected = config.ts_tree_sha256(arch)
  guard tree == expected else {
    fail f"{config.TS_IMAGE_TAG} holds /opt/ts {tree}, not the pinned {arch} {expected}; rebuild bench/codemode/ts"
  }
  Ok(Images(
    xsh: config.XSH_IMAGE, xsh_id: image_id(config.XSH_IMAGE)?, ts_tag: config.TS_IMAGE_TAG, ts_id: image_id(config.TS_IMAGE_TAG)?,
    ts_tree: tree, ts_base: config.TS_BASE_IMAGE,
  ))
}

## manifest.image_id: the ID of a loaded image.
export proc image_id(reference: Str) [process, error] -> Result[Str, Error] {
  let format = "{{.Id}}"
  let inspected = run.capture --text docker image inspect $reference --format $format
  guard inspected.status.ok else {
    fail f"image {reference} is not loaded: {inspected.stderr.trim()}"
  }
  Ok(inspected.stdout.trim())
}

## codemode.luna_tasks: the tasks a Luna plan over the split draws from, keeping those \`only\` names.
export proc luna_tasks(tasks_root: Path, split: Split, only: List[Str]) [fs, error] -> Result[List[tasks.Task], Error] {
  match split {
    Dev => tasks.load(tasks_root, .Dev, if only.is_empty() { DEV_TASKS } else { only })
    Explore => {
      let found = [@tasks.load(tasks_root, .Dev, [])?, @tasks.load(tasks_root, .Held, [])?]
      let known = found |> map .id
      let unknown = [id for id in only if id not in known] |> unique-by . |> sort()
      guard unknown.is_empty() else {
        fail f"no explore task named {unknown.join(", ")}"
      }
      Ok([task for task in found if only.is_empty() or task.id in only])
    }
    Pre => tasks.load(tasks_root, .Pre, only)
    Pre2 => tasks.load(tasks_root, .Pre2, only)
    Pre3 => tasks.load(tasks_root, .Pre3, only)
  }
}

## The plan's inputs, read from the checkout: task and context digests, this port's file digests and the preregistration.
export proc read_inputs(paths: config.Paths, split: Split, only: List[Str], samples: Int, jobs: Int, requested: prompts.ConditionName, route: config.AuthorRoute) [env, fs, error] -> Result[Inputs, Error] {
  let _ = plan_route(split, route)?
  let registration: Registration? = if preregistered(split) { read_registration(paths.bench, split)? } else { null }
  let xsh = plan_xsh(split, requested, registration)?
  let contexts_root = fp"{paths.bench}/contexts"
  let contexts: List[ContextPin] = collect {
    for condition in prompts.luna_conditions(xsh) {
      guard let file = condition.context else {
        fail f"the Luna {condition.name} condition reads no aid"
      }
      guard let digest = prompts.context_digest(contexts_root, condition)? else {
        fail f"the Luna {condition.name} condition reads no aid"
      }
      yield ContextPin(name: condition.name, file:, sha256: digest)
    }
  }
  let selected = luna_tasks(fp"{paths.bench}/tasks", split, only)?
  let pinned = [Pinned(task:, digest: tasks.digest(task)?) for task in selected]
  let harness = [pyjson.Member(key: name, value: json.encode(hash.sha256(fp"{paths.bench}/{name}")?.hex())?) for name in HARNESS_FILES]
  Ok(Inputs(split:, tasks: pinned, contexts:, samples:, jobs:, arch: config.native_arch()?, harness:, registration:, route:))
}

## The XSH condition a plan built from these inputs uses.
export pure xsh_of(inputs: Inputs, requested: prompts.ConditionName) -> Result[prompts.ConditionName, Error] {
  plan_xsh(inputs.split, requested, inputs.registration)
}
