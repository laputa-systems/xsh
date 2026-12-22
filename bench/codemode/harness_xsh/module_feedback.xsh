##! Usage: codemode module-feedback DIR
##! Check only the public module and prepare one repair prompt for a static rejection.

use boundary
use config
use parity
use plan

guard args.len() == 1 else {
  eprint "expected DIR"
  exit 2
}
let root = fp"{args[0]}".resolve()?
let paths = config.paths(process.script_path()?.resolve()?.parent())?
plan.verify_module_toolchain(paths.toolchain, config.native_arch()?)
let tools = boundary.Toolchain(xsh: fp"{paths.toolchain}/xsh", xsht: fp"{paths.toolchain}/xsht")
let code = fp"{root}/solution.xsh".read_text()?
let checked = tempdir task {
  fp"{task}/main.xsh".write(code)
  boundary.check_xsh(task, tools)?
}?
guard checked.exit == 2 and !checked.stderr.is_empty() else {
  eprint "no static rejection to repair"
  exit 3
}
let prompt = fp"{root}/prompt.md".read_text()?
let earlier = parity.Previous(code:, feedback: checked.stderr)
print (parity.repair_prompt(prompt, [earlier], "xsh"))
