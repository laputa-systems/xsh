##! harness/prompts.py for Luna trials: the conditions and their aids, the initial prompt with the task's
##! facts, and the extraction rule.

use bindings
use boundary
use luna
use pytext
use tasks

# A block closes only at a fence that starts a line, as in CommonMark, so a program may hold ``` in a string.
const FENCE = rx"(?sm)```([^\n`]*)\n(.*?)^ {0,3}```"
const API_TIMEOUT = 60s

## prompts.EXTRACTION_RULE.
export const EXTRACTION_RULE = "Take the first fenced code block whose info string's first word is the arm's tag (xsh: `xsh`; ts: `ts`, `typescript` or `mts`); otherwise the first fenced block of any tag; otherwise the whole reply. Strip surrounding whitespace. An empty result is no answer."

## A condition of prompts.CONDITIONS, or ts as the Luna plans give it.
export enum ConditionName: Str {
  XshBaseline = "xsh-baseline",
  XshCandidate = "xsh-candidate",
  XshRevised = "xsh-revised",
  XshSelected = "xsh-selected",
  XshLuna = "xsh-luna",
  XshLuna2 = "xsh-luna2",
  XshLuna3 = "xsh-luna3",
  XshLuna4 = "xsh-luna4",
  XshLuna5 = "xsh-luna5",
  XshLuna6 = "xsh-luna6",
  XshLuna7 = "xsh-luna7",
  XshLuna8 = "xsh-luna8",
  XshLuna9 = "xsh-luna9",
  Ts = "ts",
}

## A condition: the arm it writes and the aid file under contexts/ it reads, if any.
export type Condition = {name: ConditionName, arm: luna.Arm, context: Str?}

## Whether an exploratory plan may use this XSH guide, prompts.EXPLORE_XSH.
export pure explore_xsh(name: ConditionName) -> Bool {
  let allowed: List[ConditionName] = [.XshLuna, .XshLuna2, .XshLuna3, .XshLuna4, .XshLuna5, .XshLuna6, .XshLuna7, .XshLuna8, .XshLuna9]
  name in allowed
}

## A program taken from a reply, and the rule that took it.
export type Extracted = {code: Str, rule: Str}

## prompts.CONDITIONS[name].
export pure condition(name: ConditionName) -> Condition {
  match name {
    XshBaseline => Condition(name:, arm: .Xsh, context: "baseline.md")
    XshCandidate => Condition(name:, arm: .Xsh, context: "candidate.md")
    XshRevised => Condition(name:, arm: .Xsh, context: "revised.md")
    XshSelected => Condition(name:, arm: .Xsh, context: "selected.md")
    XshLuna => Condition(name:, arm: .Xsh, context: "luna.md")
    XshLuna2 => Condition(name:, arm: .Xsh, context: "luna-2.md")
    XshLuna3 => Condition(name:, arm: .Xsh, context: "luna-3.md")
    XshLuna4 => Condition(name:, arm: .Xsh, context: "luna-4.md")
    XshLuna5 => Condition(name:, arm: .Xsh, context: "luna-5.md")
    XshLuna6 => Condition(name:, arm: .Xsh, context: "luna-6.md")
    XshLuna7 => Condition(name:, arm: .Xsh, context: "luna-7.md")
    XshLuna8 => Condition(name:, arm: .Xsh, context: "luna-8.md")
    XshLuna9 => Condition(name:, arm: .Xsh, context: "luna-9.md")
    Ts => Condition(name:, arm: .Ts, context: null)
  }
}

## Every condition, in prompts.CONDITIONS order.
export pure conditions() -> List[Condition] {
  [
    condition(.XshBaseline), condition(.XshCandidate), condition(.XshRevised), condition(.XshSelected),
    condition(.XshLuna), condition(.XshLuna2), condition(.XshLuna3), condition(.XshLuna4), condition(.XshLuna5),
    condition(.XshLuna6), condition(.XshLuna7), condition(.XshLuna8), condition(.XshLuna9), condition(.Ts),
  ]
}

## prompts.AUTHORED_GUIDES: the aid of every XSH condition but the baseline, in condition order.
export pure authored_guides() -> List[Str] {
  collect {
    for found in conditions() {
      if let file = found.context {
        yield file when found.arm == .Xsh and file != "baseline.md"
      }
    }
  }
}

## prompts.luna_condition: ts reads its own compact aid in a Luna plan.
export pure luna_condition(name: ConditionName) -> Condition {
  if name == .Ts { Condition(.Ts, .Ts, "typescript-sx.md") } else { condition(name) }
}

## prompts.luna_conditions: the XSH condition, then ts.
export pure luna_conditions(xsh: ConditionName) -> List[Condition] {
  [condition(xsh), luna_condition(.Ts)]
}

## prompts.context_text.
export proc context_text(contexts: Path, condition: Condition) [fs, error] -> Result[Str?, Error] {
  guard let file = condition.context else {
    return Ok(null)
  }
  let text: Str? = fp"{contexts}/{file}".read_text()?
  Ok(text)
}

## prompts.context_digest: the SHA-256 of the aid's text.
export proc context_digest(contexts: Path, condition: Condition) [fs, error] -> Result[Str?, Error] {
  guard let text = context_text(contexts, condition)? else {
    return Ok(null)
  }
  let digest: Str? = hash.sha256(bytes.from_text(text)).hex()
  Ok(digest)
}

pure tags(arm: luna.Arm) -> List[Str] {
  if arm == .Xsh { ["xsh"] } else { ["ts", "typescript", "mts"] }
}

## prompts.extract.
export pure extract(reply: Str, arm: luna.Arm) -> Extracted {
  let blocks = [FENCE.captures(found.text) for found in FENCE.find(reply)]
  let wanted = tags(arm)
  for block in blocks {
    let tag = pytext.strip(block[1]).split(" ")[0].lower()
    return Extracted(code: pytext.strip(block[2]), rule: f"fence:{tag}") when tag in wanted
  }
  if !blocks.is_empty() {
    let tag = pytext.strip(blocks[0][1]).split(" ")[0].lower()
    return Extracted(code: pytext.strip(blocks[0][2]), rule: f"first-fence:{if tag.is_empty() { "untagged" } else { tag }}")
  }
  Extracted(code: pytext.strip(reply), rule: "whole-reply")
}

## What `xsht api --strict` printed for a task's selectors, or why they do not all resolve.
export enum ApiFacts { Found(Str), Unresolved(Str) }

## The lookup behind prompts.xsh_api_facts, with the selectors that do not resolve kept apart from other failures.
export proc lookup_api(selectors: List[Str], toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[ApiFacts, Error] {
  return Ok(.Found("")) when selectors.is_empty()
  let ran = boundary.run_xsht(["api", "--strict", @selectors], toolchain, API_TIMEOUT)?
  guard ran.exit == 0 else {
    return Ok(.Unresolved(f"xsht api --strict {selectors.join(" ")} exited {ran.exit ?? -1}: {ran.stderr}"))
  }
  Ok(.Found(pytext.strip(ran.stdout)))
}

## prompts.xsh_api_facts: what `xsht api --strict` prints for the task's selectors.
export proc xsh_api_facts(selectors: List[Str], toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[Str, Error] {
  match lookup_api(selectors, toolchain)? {
    Found(facts) => Ok(facts)
    Unresolved(problem) => fail problem
  }
}

pure behavior() -> Str {
  [f"- {note}" for note in bindings.behavior_notes()].join("\n")
}

## prompts.xsh_facts, given what xsht api printed.
export pure xsh_facts(task: tasks.Task, api_facts: Str) -> Str {
  let parts: List[Str] = collect {
    if ! api_facts.is_empty() {
      yield @["Standard-library and language entries, as `xsht api` prints them:", "", "```text", api_facts, "```", ""]
    }

    if tasks.shared(task) {
      yield @[
        "The service module `svc` (the file `svc.xsh` beside `main.xsh`; import it with `use svc` and call `svc.NAME(...)`, `svc.ServiceError.Timeout`, and so on). Its exported declarations:",
        "",
        "```xsh",
        pytext.rstrip(bindings.xsh_declarations(task.service)),
        "```",
        "",
        "How the service behaves:",
        "",
        behavior(),
        "",
      ]
    }
  }
  pytext.rstrip(parts.join("\n"))
}

## prompts.ts_facts.
export pure ts_facts(task: tasks.Task) -> Str {
  let modules = if task.ts_modules.is_empty() { "none" } else { [f"`{name}`" for name in task.ts_modules].join(", ") }
  var parts = [f"Node.js built-in modules relevant to this task: {modules}.", ""]
  if tasks.shared(task) {
    parts += [
      "The service module (the file `svc.mts` beside `main.mts`; import it with `import * as svc from \"./svc.mts\";`). Its exported declarations:",
      "",
      "```ts",
      pytext.rstrip(bindings.ts_declarations(task.service)),
      "```",
      "",
      "How the service behaves:",
      "",
      behavior(),
      "",
    ]
  }
  pytext.rstrip(parts.join("\n"))
}

pure run_section(task: tasks.Task, arm: luna.Arm) -> Str {
  let first = if arm == .Xsh {
    "Your program is the file `main.xsh`. It is checked with `xsht check main.xsh` and then run as `xsh main.xsh -- ARGS...` with the working directory `/work`."
  } else {
    "Your program is the TypeScript ES module `main.mts`. It is type-checked with `tsc` 7.0.2 (strict, `module: nodenext`, `erasableSyntaxOnly`, `@types/node` 26) and then run as `node main.mts ARGS...` on Node.js 26, which strips the types, with the working directory `/work`. Only Node.js built-in modules are available; there are no npm packages."
  }
  let network = if tasks.shared(task) { " other than the fixture service" } else { "" }
  first + "\n" + f"The program runs once per test in a fresh copy of the fixture. It has no network access{network}, and Python and Perl are not available."
}

pure reply_rule(arm: luna.Arm) -> Str {
  if arm == .Xsh {
    "Reply with one XSH program in a ```xsh code block, and nothing else."
  } else {
    "Reply with one TypeScript module in a ```ts code block, and nothing else."
  }
}

## prompts.initial_prompt, given the condition's aid text and the task's facts for its arm.
export pure initial_prompt(task: tasks.Task, arm: luna.Arm, context: Str?, facts: Str) -> Str {
  var parts = []
  if let text = context {
    parts += [pytext.rstrip(text), ""]
  }
  parts += ["## Your task", "", pytext.strip(task.description), ""]
  if !facts.is_empty() {
    parts += ["## Facts for this task", "", facts, ""]
  }
  parts += ["## How your program runs", "", run_section(task, arm), "", reply_rule(arm)]
  parts.join("\n") + "\n"
}

## The initial prompt of a task under a condition, its facts gathered as prompts.initial_prompt gathers them.
export proc prompt_for(task: tasks.Task, condition: Condition, contexts: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[Str, Error] {
  let facts = if condition.arm == .Xsh { xsh_api_facts(task.xsh_api, toolchain)? |> xsh_facts(task, _) } else { ts_facts(task) }
  Ok(initial_prompt(task, condition.arm, context_text(contexts, condition)?, facts))
}
