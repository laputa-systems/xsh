##! Usage: xsh local_trials.xsh -- OUT MODEL SPLIT GUIDES [TASK...]
##! Compare XSH guides on one split with a stateless author on a loopback oMLX server.
##! GUIDES is a directory of NAME.md files. Each task runs once with every guide, and
##! the order of the guides reverses on every other task.

use config
use luna
use omlx
use plan
use prompts
use tasks
use trial

guard args.len() >= 4 else {
  eprint "expected OUT MODEL SPLIT GUIDES [TASK...]"
  exit 2
}
let out = fp"{args[0]}"
let id = args[1]
let paths = config.paths(process.script_path()?.resolve()?.parent())?
let arch = config.native_arch()?
plan.verify_toolchain(paths.toolchain, arch)
let images = plan.image_pins(arch)?
let split = args[2].require(tasks.Split)?
guard split != .Held else {
  eprint "the held split stays sealed"
  exit 2
}
let selected = tasks.load(fp"{paths.bench}/tasks", split, args[4..])?
let guides = fs.children(fp"{args[3]}")? |> where .name.ends_with(".md") |> map .path |> sort()
guard !selected.is_empty() and !guides.is_empty() and id != "" else {
  eprint "expected a model, tasks and guides"
  exit 2
}
let judge = trial.judge_for(paths)
let server = omlx.Server(model: id, origin: env.get("CODEMODE_OMLX") ?? "http://127.0.0.1:8000")
guard !out.exists() else {
  eprint "choose a fresh output directory"
  exit 2
}
let contexts = fp"{out}/guides"
contexts.mkdir()
var digests: Map[Str] = {}
for guide in guides {
  let text = guide.read_text()?
  fp"{contexts}/{guide.name()}".write(text)
  digests[guide.name()] = hash.sha256(bytes.from_text(text)).hex()
}
let names = selected |> map .id
fp"{out}/inputs.json".write(json.encode({
  model: id, split: f"{split}", tasks: names, images, guides: digests, toolchain: config.toolchain_sha256(arch),
})?)
var reversed = false
for task in selected {
  let ready = trial.ready_task(task)?
  let order = if reversed { guides |> sort-by(desc: true) .name() } else { guides }
  reversed = !reversed
  for guide in order {
    let name = guide.name()
    let condition = prompts.Condition(name: .XshSelected, arm: .Xsh, context: name)
    let cell = trial.Cell(
      task:, judged: ready.judged, digest: ready.digest, condition:, sample: 0, out: fp"{out}/{name[..-3]}", contexts:,
      expected_context: digests[name], judge:,
    )
    let record = trial.run_trial(cell, .Local(server), false)?
    let statuses = record.attempts |> map .status
    print f"{task.id} {name} {record.state} {statuses.join(", ")}"
    exit 3 unless record.state == .Done
  }
}
