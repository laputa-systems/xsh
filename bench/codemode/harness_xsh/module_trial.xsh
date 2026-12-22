##! Usage: codemode module DIR [MODEL [--off]]
##! Author a module from prompt.md, or run an existing solution.xsh against main.xsh and input.json.

use boundary
use config
use luna
use model
use omlx
use plan
use prompts

guard args.len() in [1, 2] or (args.len() == 3 and args[2] == "--off") else {
  eprint "expected DIR [MODEL [--off]]"
  exit 2
}
let root = fp"{args[0]}".resolve()?
let paths = config.paths(process.script_path()?.resolve()?.parent())?
plan.verify_module_toolchain(paths.toolchain, config.native_arch()?)
let tools = boundary.Toolchain(xsh: fp"{paths.toolchain}/xsh", xsht: fp"{paths.toolchain}/xsht")
let solution = fp"{root}/solution.xsh"
if args.len() >= 2 {
  guard !solution.exists() else {
    eprint "use a fresh directory for authoring"
    exit 2
  }
  let id = args[1]
  let effort: omlx.Effort = if args.len() == 3 { .Off } else { .Low }
  let prompt = fp"{root}/prompt.md".read_text()?
  let response = tempdir room {
    omlx.ask(id, prompt, room, fp"{root}/events.jsonl", effort)?
  }?
  let reply = response.reply
  let wanted = model.Route(provider: "omlx", model: id, reasoning: f"{effort}")
  let evidence = model.attest_reply(wanted, null, reply, response.source, .Loopback, false)
  fp"{root}/reply.json".write(json.encode(model.recorded(reply, evidence))?)
  guard evidence.status == .Attested and reply.content_kinds == ["text"] else {
    eprint "local author failed attestation or returned tool calls"
    exit 3
  }
  let code = prompts.extract(reply.text, luna.Xsh).code
  exit 0 when code.is_empty()
  solution.write(code)
}
let input = fp"{root}/input.json".read_text()?
let result = tempdir task {
  fp"{task}/main.xsh".write(fp"{root}/main.xsh".read_text()?)
  fp"{task}/solution.xsh".write(solution.read_text()?)
  let name = boundary.container_name("module")?
  let flags = boundary.base_flags(name, "none")?
  let command = [@flags, "--pull=never", @boundary.xsh_mounts(tools), "-v", f"{task}:/task:ro",
    "-w", "/task", config.XSH_IMAGE, "xsh", "/task/main.xsh", "--", input]
  boundary.execute(command, name, 20s, null)?
}?
fp"{root}/execution.json".write(json.encode(result)?)
