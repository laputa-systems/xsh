##! Tool-enabled agent sessions on the pilot route. The author writes fenced action
##! blocks, the harness runs them in the pinned containers, and the final main.xsh is judged once like a trial's program.

use bindings
use boundary
use config
use evaluate
use manifest
use model
use plan
use prompts
use pyjson
use pynum
use pytext
use tasks
use trial

const SESSION_SCHEMA = "codemode-session/2"
const MAX_TURNS = 8
const MAX_SECONDS = 600
const RESULT_CHARS = 12000
const BACKOFF_BUDGET_S = 7200
const EDITABLE_SUFFIX = ".xsh"
const READ_ONLY_MODULE = "svc.xsh"
const PROTOCOL = "harness-mediated actions in fenced blocks; one model call per turn"
const NO_ACTION = "No action was found in your reply: tool-call markup is not read. Write each action as a fenced block, for example a block opened with ```api holding `language:core`, or a block opened with ```check."
const ACTION = rx"(?s)```([a-z]+)([^\n]*)\n(.*?)```"
const FILE_ATTRIBUTE = rx"file=(\S+)"
const DONE = rx"(?m)^\s*DONE\s*$"
const WORDS = rx"\S+"
const SERVICE_PORT_NOTE = ", and the fixture service keeps its state"

## What a session ends by: it ran out of turns or time, the model said DONE, the provider stayed unavailable, or the
## container boundary failed.
export enum Stop: Str { Turns = "turns", Time = "time", Model = "model", Provider = "provider", Infra = "infra" }

## Where a session record ended up.
export enum State: Str { Done = "done", Interrupted = "interrupted", InfraError = "infra-error" }

## The file an edit writes.
export type Write = {path: Str, content: Str}

## One action of a reply.
export enum Action { Writes(Write), Queries(List[Str]), Checks, Runs(List[Str]) }

type Ran = {tool: Str, arguments: Any, is_error: Bool, seconds: Float, result_chars: Int}

type Skipped = {tool: Str, arguments: Any, skipped: Bool}

## One reply and the results of its actions, as the next prompt repeats them.
export type Exchange = {reply: Str, results: Str}

## One model call and the actions its reply asked for.
export type Turn = {
  index: Int,
  prompt_file: Str,
  reply_file: Str,
  reply: model.Reply,
  interruptions: List[model.Interruption],
  actions: List[Any],
  done: Bool,
}

type Unknown = {input: Int, output: Int, cache_read: Int, cache_write: Int, reasoning: Int, total: Int}

## Usage summed over a session's replies.
export type Totals = {
  input: Int,
  output: Int,
  cache_read: Int,
  cache_write: Int,
  reasoning: Int,
  total: Int,
  unknown: Unknown,
  cost_estimate: Float,
  cost_from_provider: Bool,
  thinking_levels: List[Str],
}

## How many times each tool ran, and how many edits it refused.
export type Counts = {api: Int, edit: Int, check: Int, run: Int, refused: Int, infra: Int}

## What the session changed in the fixture and the service.
export type Effects = {tree: evaluate.Tree, service_calls: Int, duplicate_writes: Int}

## session.json.
export type Session = {
  schema: Str,
  cell: Str,
  task: Str,
  task_digest: Str,
  condition: Str,
  context_digest: Str?,
  sample: Int,
  model: Str,
  thinking_requested: Str,
  state: State,
  error: Str?,
  turns: List[Turn],
  usage: Totals,
  tools: Counts,
  doc_bytes: Int,
  elapsed_seconds: Float,
  model_seconds: Float,
  tool_seconds: Float,
  stopped_by: Stop,
  session_effects: Effects,
  final: Any,
  verdict: Str,
  started: Float,
  finished: Float,
  protocol: Str,
  notes: List[Str],
}

type Live = {paths: config.Paths, judge: evaluate.Judge, pi: Path, backoff: model.Backoff}

type Tools = {judge: evaluate.Judge, workspace: Path, work: Path, service: Str?, timeout: Duration, env: List[List[Str]], log: Path}

type Called = {text: Str, is_error: Bool}

type Conversation = {
  turns: List[Turn],
  replies: List[model.Reply],
  model_seconds: Float,
  tool_seconds: Float,
  stopped_by: Stop,
  error: Str?,
}

## What a sessions command asks for, its options parsed.
export type Request = {
  out: Path,
  split: tasks.Split,
  task: List[Str],
  conditions: List[prompts.ConditionName],
  samples: Int,
  seed: Int,
  resume: Bool,
}

## The tool an action calls.
export pure tool_of(action: Action) -> Str {
  match action {
    Writes(_) => "edit"
    Queries(_) => "api"
    Checks => "check"
    Runs(_) => "run"
  }
}

## The arguments an action records.
export pure arguments_of(action: Action) -> Any {
  let nothing: Map[Str] = {}
  match action {
    Writes(write) => write
    Queries(query) => {query: query}
    Checks => nothing
    Runs(args) => {args: args}
  }
}

## session.parse_actions: the fenced blocks of a reply that name a tool, in order.
export pure parse_actions(reply: Str) -> List[Action] {
  let actions: List[Action] = collect {
    for found in ACTION.find(reply) {
      let groups = ACTION.captures(found.text)
      let kind = groups[1]
      let attributes = groups[2]
      let body = groups[3]
      if kind == "xsh" {
        let named = FILE_ATTRIBUTE.find(attributes)
        let path = if named.is_empty() { "main.xsh" } else { FILE_ATTRIBUTE.captures(named[0].text)[1] }
        yield Writes(Write(path:, content: body))
      } else if kind == "api" {
        yield Queries([word.text for word in WORDS.find(body)])
      } else if kind == "check" {
        yield Checks
      } else if kind == "run" {
        yield Runs([line for line in pytext.splitlines(body) if line != ""])
      }
    }
  }
  actions
}

pure instructions(shared: Bool) -> Str {
  let module = if shared { ", beside the read-only `svc.xsh`" } else { "" }
  let service = if shared { SERVICE_PORT_NOTE } else { "" }
  [
    "You work in turns. Each reply may hold one or more actions, each a fenced block; they run in",
    "order, and the next message shows their results. The actions:",
    "",
    "- A block opened with ```xsh file=main.xsh holds a whole file and writes it to your workspace. Your",
    f"  program is `main.xsh`{module}; you may add other `.xsh` modules beside it.",
    "- A block opened with ```api holds `xsht api` selectors on one line, such as `language:core`,",
    "  `api:fs.walk` or `search:retry`, and returns the toolchain's reference text.",
    "- An empty block opened with ```check runs `xsht check main.xsh`.",
    "- A block opened with ```run holds the program's arguments, one per line (or nothing), and runs",
    "  `xsh main.xsh -- ARGS...` with the working directory `/work`, the task's fixture. The fixture keeps",
    f"  every change your runs make{service}.",
    "",
    "Python and Perl are not available, and there is no other network access. When the program is done,",
    "reply with the single word DONE and no action.",
    "",
    f"You have at most {MAX_TURNS} replies and {MAX_SECONDS / 60} minutes. When the budget ends, the `main.xsh` in your",
    "workspace is the answer. It is then run once per test in fresh copies of the fixture, including tests",
    "you cannot see, so make it follow the task's full contract, not just the visible fixture.",
  ].join("\n")
}

## session.session_prompt.
export proc session_prompt(contexts: Path, task: tasks.Task, condition: prompts.Condition) [fs, error] -> Result[Str, Error] {
  var parts = []
  if let context = prompts.context_text(contexts, condition)? {
    if !context.is_empty() {
      parts += [pytext.rstrip(context), ""]
    }
  }
  parts += ["## Your task", "", pytext.strip(task.description), ""]
  let shared = tasks.shared(task)
  if shared {
    parts += [
      "## Facts for this task",
      "",
      "The service module `svc` (the file `svc.xsh` beside `main.xsh`; import it with `use svc`). Its exported declarations:",
      "",
      "```text",
      pytext.rstrip(bindings.xsh_declarations(task.service)),
      "```",
      "",
      "How the service behaves:",
      "",
      prompts.behavior(),
      "",
    ]
  }
  parts += ["## Your tools and budget", "", instructions(shared)]
  Ok(parts.join("\n") + "\n")
}

## session.turn_prompt: the first prompt, then every reply with the results of its actions, then the request for more.
export pure turn_prompt(initial: Str, turns: List[Exchange]) -> Str {
  var parts = [pytext.rstrip(initial), ""]
  for index in range(turns.len()) {
    let turn = turns[index]
    let number = index + 1
    parts += [f"## Your reply {number}", "", pytext.strip(turn.reply), "", f"## Results of reply {number}", "", turn.results, ""]
  }
  parts += ["Reply with your next actions, or DONE."]
  parts.join("\n") + "\n"
}

pure total_of(values: List[Int?]) -> Int {
  var sum = 0
  for value in values {
    if let found = value {
      sum += found
    }
  }
  sum
}

pure unknown_of(values: List[Int?]) -> Int {
  values |> where { |value| value == null } |> count()
}

## session.usage_totals.
export pure usage_totals(replies: List[model.Reply]) -> Totals {
  let usages = replies |> map .usage
  var cost = 0.0
  var levels = []
  for reply in replies {
    if let estimate = reply.usage.cost_estimate {
      cost += estimate
    }
    if let level = reply.thinking_level {
      levels += [level] when !level.is_empty() and level not in levels
    }
  }
  let inputs = usages |> map .input
  let outputs = usages |> map .output
  let cache_reads = usages |> map .cache_read
  let cache_writes = usages |> map .cache_write
  let reasonings = usages |> map .reasoning
  let totals = usages |> map .total
  Totals(
    input: total_of(inputs), output: total_of(outputs), cache_read: total_of(cache_reads), cache_write: total_of(cache_writes),
    reasoning: total_of(reasonings), total: total_of(totals),
    unknown: Unknown(
      input: unknown_of(inputs), output: unknown_of(outputs), cache_read: unknown_of(cache_reads),
      cache_write: unknown_of(cache_writes), reasoning: unknown_of(reasonings), total: unknown_of(totals),
    ),
    cost_estimate: cost, cost_from_provider: false, thinking_levels: levels |> sort(),
  )
}

## session_tools.clip.
export pure clip(text: Str) -> Str {
  if text.count_chars() <= RESULT_CHARS { text } else { text[..RESULT_CHARS] + "\n[output truncated]" }
}

pure shown(exit: Int?) -> Str {
  if let code = exit { f"{code}" } else { "None" }
}

## An edit's path as shown, and the file name it names directly under the workspace, if it names one.
export type Target = {display: Str, name: Str?}

## session_tools.Session.call's path rule for an edit.
export pure edit_target(path: Str) -> Target {
  var stack = []
  var escapes = path.starts_with("/")
  var shown_parts = []
  for part in path.split("/") {
    continue when part.is_empty() or part == "."
    shown_parts += [part]
    if part == ".." {
      if stack.is_empty() {
        escapes = true
      } else {
        stack = stack[..stack.len() - 1]
      }
    } else {
      stack += [part]
    }
  }
  let display = (if path.starts_with("/") { "/" } else { "" }) + shown_parts.join("/")
  let name = if !escapes and stack.len() == 1 { stack[0] } else { null }
  Target(display:, name:)
}

proc record(tools: Tools, members: List[pyjson.Member]) [fs, time, error] {
  let line = pyjson.object([@members, pyjson.Member(key: "time_ns", value: f"{time.now() * 1000000}")])?
  let before = if tools.log.exists() { tools.log.read_text()? } else { "" }
  tools.log.write(before + line + "\n")
}

proc container(tools: Tools, argv: List[Str], network: Str, mount_work: Bool) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let name = boundary.container_name("session")?
  var flags = [@boundary.base_flags(name, network)?, @boundary.xsh_mounts(tools.judge.toolchain), "-v", f"{tools.workspace}:/task:ro"]
  if mount_work {
    flags += ["-v", f"{tools.work}:/work", "-w", "/work"]
    for pair in tools.env {
      flags += ["-e", f"{pair[0]}={pair[1]}"]
    }
  } else {
    flags += ["-w", "/task"]
  }
  match boundary.execute([@flags, config.XSH_IMAGE, @argv], name, tools.timeout + 60s, null) {
    Ok(done) => Ok(done)
    Err(failure is boundary.BoundaryError) => {
      record(tools, [pyjson.Member(key: "tool", value: "\"infra\""), pyjson.Member(key: "detail", value: json.encode(failure.message)?)])
      Err(failure)
    }
    Err(failure) => Err(failure)
  }
}

proc text_of(done: boundary.Execution) -> Str {
  pytext.strip(done.stdout + done.stderr)
}

proc strings(items: List[Str]) [error] -> Result[Str, Error] {
  Ok(pyjson.array([json.encode(item)? for item in items]))
}

proc call(tools: Tools, action: Action) [fs, process, time, error] -> Result[Called, Error] {
  match action {
    Queries(query) => {
      let done = container(tools, ["xsht", "api", @query], "none", false)?
      let text = text_of(done)
      record(tools, [
        pyjson.Member(key: "tool", value: "\"api\""),
        pyjson.Member(key: "query", value: strings(query)?),
        pyjson.Member(key: "exit", value: json.encode(done.exit)?),
        pyjson.Member(key: "bytes", value: f"{text.byte_len()}"),
        pyjson.Member(key: "seconds", value: json.encode(done.seconds)?),
      ])
      Ok(Called(clip(text), done.exit != 0))
    }
    Writes(write) => {
      let target = edit_target(write.path)
      let editable: Str? = if let found = target.name {
        if !found.is_empty() and found.ends_with(EDITABLE_SUFFIX) and found != EDITABLE_SUFFIX and found != READ_ONLY_MODULE { found } else { null }
      } else {
        null
      }
      guard let name = editable else {
        record(tools, [
          pyjson.Member(key: "tool", value: "\"edit\""),
          pyjson.Member(key: "path", value: json.encode(target.display)?),
          pyjson.Member(key: "refused", value: "true"),
        ])
        return Ok(Called("edit writes only .xsh files directly in the workspace, and svc.xsh is read-only.", true))
      }
      fp"{tools.workspace}/{name}".write(write.content)
      let size = write.content.byte_len()
      record(tools, [
        pyjson.Member(key: "tool", value: "\"edit\""),
        pyjson.Member(key: "path", value: json.encode(target.display)?),
        pyjson.Member(key: "bytes", value: f"{size}"),
      ])
      Ok(Called(f"wrote {target.display} ({size} bytes)", false))
    }
    Checks => {
      let done = container(tools, ["xsht", "check", "/task/main.xsh"], "none", false)?
      record(tools, [
        pyjson.Member(key: "tool", value: "\"check\""),
        pyjson.Member(key: "exit", value: json.encode(done.exit)?),
        pyjson.Member(key: "seconds", value: json.encode(done.seconds)?),
      ])
      Ok(Called(clip(f"exit status {shown(done.exit)}\n{text_of(done)}"), false))
    }
    Runs(args) => {
      let network = if let service = tools.service { f"container:{service}" } else { "none" }
      let tail = if args.is_empty() { [] } else { ["--", @args] }
      let done = container(tools, ["xsh", "/task/main.xsh", @tail], network, true)?
      record(tools, [
        pyjson.Member(key: "tool", value: "\"run\""),
        pyjson.Member(key: "args", value: strings(args)?),
        pyjson.Member(key: "exit", value: json.encode(done.exit)?),
        pyjson.Member(key: "timed_out", value: json.encode(done.timed_out)?),
        pyjson.Member(key: "seconds", value: json.encode(done.seconds)?),
      ])
      let status = if done.timed_out { "timed out" } else { f"exit status {shown(done.exit)}" }
      Ok(Called(clip(f"{status}\nstdout:\n{done.stdout}\nstderr:\n{done.stderr}"), false))
    }
  }
}

proc seconds_since(start: Int) [time, error] -> Result[Float, Error] {
  Ok((time.monotonic()? - start).float() / 1000000000.0)
}

proc now_seconds() [time] -> Float {
  time.now().float() / 1000.0
}

proc converse(tools: Tools, live: Live, initial: Str, directory: Path) [fs, io, process, time, error] -> Result[Conversation, Error] {
  var turns: List[Turn] = []
  var history: List[Exchange] = []
  var replies: List[model.Reply] = []
  var model_seconds = 0.0
  var tool_seconds = 0.0
  var stopped: Stop = .Turns
  var error = null
  let budget = MAX_SECONDS.float()
  for index in range(MAX_TURNS) {
    if model_seconds + tool_seconds >= budget {
      stopped = .Time
      break
    }
    let prompt = if history.is_empty() { initial } else { turn_prompt(initial, history) }
    let prompt_file = fp"{directory}/prompt-{index}.md"
    prompt_file.write(prompt)
    let asking = model.ask_pilot_with_backoff(live.pi, prompt, directory, fp"{directory}/events-{index}.jsonl", live.backoff)
    let asked: model.Piloted? = match asking {
      Ok(found) => found
      Err(failure is model.AuthorError) => {
        error = failure.message
        null
      }
      Err(failure) => {
        return Err(failure)
      }
    }
    guard let piloted = asked else {
      stopped = .Provider
      break
    }
    let reply = piloted.reply
    replies += [reply]
    model_seconds += reply.wall_seconds
    let reply_file = fp"{directory}/reply-{index}.md"
    reply_file.write(reply.text)
    if reply.error != null and reply.text.is_empty() {
      error = reply.error
      stopped = .Provider
      turns += [Turn(
        index:, prompt_file: prompt_file.name(), reply_file: reply_file.name(), reply:, interruptions: piloted.interruptions,
        actions: [], done: false,
      )]
      break
    }
    let actions = parse_actions(reply.text)
    var results = []
    var records: List[Any] = []
    var failed = null
    for action in actions {
      let tool = tool_of(action)
      if model_seconds + tool_seconds >= budget {
        results += [f"### {tool}\nnot run: the time budget is spent"]
        let skipped: Any = Skipped(tool:, arguments: arguments_of(action), skipped: true)
        records += [skipped]
        continue
      }
      let clock = time.monotonic()?
      let calling = call(tools, action)
      match calling {
        Ok(called) => {
          let spent = seconds_since(clock)?
          tool_seconds += spent
          results += [f"### {tool}\n{called.text}"]
          let ran: Any = Ran(tool:, arguments: arguments_of(action), is_error: called.is_error, seconds: spent, result_chars: called.text.count_chars())
          records += [ran]
        }
        Err(failure is boundary.BoundaryError) => {
          failed = failure.message
        }
        Err(failure) => {
          return Err(failure)
        }
      }
      break when failed != null
    }
    if let message = failed {
      error = f"infrastructure: {message}"
      stopped = .Infra
      break
    }
    let done = !DONE.find(reply.text).is_empty() and actions.is_empty()
    turns += [Turn(
      index:, prompt_file: prompt_file.name(), reply_file: reply_file.name(), reply:, interruptions: piloted.interruptions,
      actions: records, done:,
    )]
    if done {
      stopped = .Model
      break
    }
    history += [Exchange(reply: reply.text, results: if results.is_empty() { NO_ACTION } else { results.join("\n\n") })]
  }
  Ok(Conversation(turns:, replies:, model_seconds:, tool_seconds:, stopped_by: stopped, error:))
}

type Tally = {counts: Counts, doc_bytes: Int}

proc tally(log: Path) [fs, error] -> Result[Tally, Error] {
  var api = 0
  var edit = 0
  var check = 0
  var executed = 0
  var refused = 0
  var infra = 0
  var doc_bytes = 0
  if log.exists() {
    for line in pytext.splitlines(log.read_text()?) {
      let entry = json.decode(line)?
      let tool = json.get(entry, ["tool"], null).require(Str)?
      match tool {
        "api" => {
          api += 1
          doc_bytes += json.get(entry, ["bytes"], 0).require(Int)?
        }
        "edit" => {
          edit += 1
        }
        "check" => {
          check += 1
        }
        "run" => {
          executed += 1
        }
        "infra" => {
          infra += 1
        }
        else => {
          fail f"{log}: unknown tool {tool}"
        }
      }
      refused += if json.get(entry, ["refused"], false) == true { 1 } else { 0 }
    }
  }
  Ok(Tally(counts: Counts(api:, edit:, check:, run: executed, refused:, infra:), doc_bytes:))
}

proc duplicate_writes(calls: List[Str]) [error] -> Result[Int, Error] {
  var count = 0
  for line in calls {
    count += if json.get(json.decode(line)?, ["outcome"], null) == "duplicate-write" { 1 } else { 0 }
  }
  Ok(count)
}

pure directory_of(out: Path, task: Str, condition: prompts.ConditionName, sample: Int) -> Path {
  fp"{out}/sessions/{task}/{condition}-{sample}"
}

proc stored(finished: Session, file: Path) [fs, error] {
  file.write(pyjson.indented(json.encode(finished)?)?)
}

proc run_session(live: Live, ready: trial.Ready, condition: prompts.Condition, sample: Int, out: Path, expected_context: Str?) [fs, io, process, time, error] -> Result[Session, Error] {
  let task = ready.task
  let directory = directory_of(out, task.id, condition.name, sample)
  guard !fp"{directory}/session.json".exists() else {
    fail f"{directory} already holds a session"
  }
  let contexts = fp"{live.paths.bench}/contexts"
  let digest = prompts.context_digest(contexts, condition)?
  guard digest == expected_context else {
    fail f"{condition.name}: context digest {digest ?? "None"} differs from the manifest's {expected_context ?? "None"}"
  }
  let state = fp"{directory}/state"
  let workspace = fp"{state}/workspace"
  let work = fp"{state}/work"
  workspace.mkdir()
  work.mkdir()
  let shared = tasks.shared(task)
  if shared {
    fp"{workspace}/svc.xsh".write(bindings.xsh_module(task.service))
  }
  let judged = ready.judged
  let setup = evaluate.host_setup(live.judge, judged, judged.variants[0], work, fp"{directory}/setup-stdin")?
  let before = evaluate.snapshot(work)?
  let service: boundary.Service? = if shared {
    guard setup.responses != null else {
      fail f"{task.id}: a shared task's setup returns service responses"
    }
    let spec = bindings.service_spec(task.service, json.encode(setup.responses)?)?
    let hosted = boundary.ServiceRun(spec:, directory: fp"{directory}/service", harness: live.judge.harness)
    boundary.start_service(boundary.container_name("svc")?, hosted)?
  } else {
    null
  }
  let tools = Tools(
    judge: live.judge, workspace:, work:, service: if let running = service { running.name } else { null },
    timeout: judged.timeout, env: setup.env, log: fp"{state}/tools.jsonl",
  )
  let started = now_seconds()
  let held = session_prompt(contexts, task, condition)
  let conversing = match held {
    Ok(initial) => converse(tools, live, initial, directory)
    Err(failure) => Err(failure)
  }
  if let running = service {
    boundary.stop(running)
  }
  let talk = conversing?
  let after = evaluate.snapshot(work)?
  let calls = if let running = service { boundary.calls(running)? } else { [] }
  let effects = Effects(tree: evaluate.tree_effects(before, after), service_calls: calls.len(), duplicate_writes: duplicate_writes(calls)?)
  let counted = tally(tools.log)?
  let program = fp"{workspace}/main.xsh"
  var final: Any = null
  var verdict = "no-program"
  if program.exists() and talk.stopped_by != .Infra {
    let result = evaluate.evaluate(live.judge, "xsh", judged, program.read_text()?, fp"{directory}/final")?
    final = result
    verdict = result.status
  }
  let ended: State = match talk.stopped_by {
    Provider => .Interrupted
    Infra => .InfraError
    else => .Done
  }
  let finished = Session(
    schema: SESSION_SCHEMA, cell: f"{task.id}/{condition.name}/{sample}", task: task.id, task_digest: ready.digest,
    condition: f"{condition.name}", context_digest: digest, sample:, model: config.PILOT_MODEL, thinking_requested: config.PILOT_THINKING,
    state: ended, error: talk.error, turns: talk.turns, usage: usage_totals(talk.replies), tools: counted.counts,
    doc_bytes: counted.doc_bytes, elapsed_seconds: talk.model_seconds + talk.tool_seconds, model_seconds: talk.model_seconds,
    tool_seconds: talk.tool_seconds, stopped_by: talk.stopped_by, session_effects: effects, final:, verdict:, started:,
    finished: now_seconds(), protocol: PROTOCOL, notes: [],
  )
  stored(finished, fp"{directory}/session.json")
  Ok(finished)
}

pure tools_text(counts: Counts) -> Str {
  f"{{'api': {counts.api}, 'edit': {counts.edit}, 'check': {counts.check}, 'run': {counts.run}, 'refused': {counts.refused}, 'infra': {counts.infra}}}"
}

proc run_cell(live: Live, ready: Map[trial.Ready], loaded: manifest.Manifest, out: Path, item: plan.Cell) [fs, io, process, time, error] -> Result[Int, Error] {
  let directory = directory_of(out, item.task, item.condition, item.sample)
  let file = fp"{directory}/session.json"
  let secs = time.now() / 1000
  if file.exists() {
    let previous = json.read(file)?
    return Ok(0) when json.get(previous, ["state"], null) == "done"
    directory.rename(to: fp"{directory.parent()}/{directory.name()}.interrupted-{secs}")
  } else if directory.exists() {
    directory.rename(to: fp"{directory.parent()}/{directory.name()}.incomplete-{secs}")
  }
  let pin = loaded.contexts.get(f"{item.condition}")?
  let ended = run_session(
    live, ready.get(item.task)?, prompts.condition(item.condition), item.sample, out, if let found = pin { found.sha256 } else { null },
  )?
  let note = if ended.error == null { "" } else { f" ERROR {ended.error}" }
  print f"{item.cell:<44} {f"{ended.state}":<11} {ended.verdict:<9} turns {ended.turns.len()} tools {tools_text(ended.tools)} {pynum.fixed(ended.elapsed_seconds, 0)}s stopped by {ended.stopped_by}{note}"
  io.flush_stdout()
  Ok(if ended.state == .Interrupted { 3 } else { 0 })
}

## codemode.run_sessions: runs or resumes the sessions of a matrix, one at a time. Exit status 3 means a provider interruption.
export proc run_sessions(paths: config.Paths, request: Request) [env, fs, io, process, time, error] -> Result[Int, Error] {
  let out = request.out
  let home = env.get("HOME")?
  let pi = fp"{home}/.local/bin/pi"
  let loaded = if request.resume {
    manifest.load(out)?
  } else {
    let selected = tasks.load(fp"{paths.bench}/tasks", request.split, request.task)?
    manifest.create(paths, out, manifest.Matrix(
      phase: "sessions", split: request.split, tasks: selected, conditions: request.conditions, samples: request.samples,
      seed: request.seed, jobs: 1,
    ), pi)?
  }
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  let wanted = tasks.load(fp"{paths.bench}/tasks", loaded.split, loaded.tasks.keys() |> sort())?
  var ready: Map[trial.Ready] = {}
  for task in wanted {
    let found = trial.ready_task(task)?
    guard found.digest == loaded.tasks.get(task.id)? else {
      fail f"{task.id} changed since the manifest was written"
    }
    ready[task.id] = found
  }
  var status = 0
  tempdir scratch {
    let shared = model.new_backoff(fp"{scratch}/backoff.json", BACKOFF_BUDGET_S)?
    let live = Live(paths:, judge: trial.judge_for(paths), pi:, backoff: shared)
    for item in loaded.schedule {
      let code = run_cell(live, ready, loaded, out, item)?
      if code != 0 {
        status = 3
      }
    }
  }
  Ok(status)
}
