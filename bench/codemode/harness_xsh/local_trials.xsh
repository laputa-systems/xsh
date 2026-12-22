##! Usage: xsh local_trials.xsh -- OUT MODEL DEV_TASK...
##! Independent XSH-only development trials on the loopback oMLX server.

use config
use luna
use plan
use prompts
use tasks
use trial

guard args.len() >= 3 else {
  eprint "expected OUT MODEL DEV_TASK..."
  exit 2
}
let out = fp"{args[0]}"
let id = args[1]
let paths = config.paths(process.script_path()?.resolve()?.parent())?
let arch = config.native_arch()?
plan.verify_toolchain(paths.toolchain, arch)
let images = plan.image_pins(arch)?
let selected = tasks.load(fp"{paths.bench}/tasks", .Dev, args[2..])?
guard !selected.is_empty() and id != "" else {
  eprint "expected a model and development tasks"
  exit 2
}
let condition = prompts.condition(.XshSelected)
let contexts = fp"{paths.bench}/contexts"
let digest = prompts.context_digest(contexts, condition)?
let judge = trial.judge_for(paths)
guard !out.exists() else {
  eprint "choose a fresh output directory"
  exit 2
}
out.mkdir()
let names = selected |> map .id
fp"{out}/inputs.json".write(json.encode({model: id, tasks: names, images, context: digest, toolchain: config.toolchain_sha256(arch)})?)
for task in selected {
  let ready = trial.ready_task(task)?
  let cell = trial.Cell(task:, judged: ready.judged, digest: ready.digest, condition:, sample: 0, out:, contexts:, expected_context: digest, judge:)
  let record = trial.run_trial(cell, .Local(id), false)?
  let statuses = record.attempts |> map .status
  print f"{task.id} {record.state} {statuses.join(", ")}"
  exit 3 unless record.state == .Done
}
