##! The author calls: the pi call for Luna with its per-run agent directory, the reply read from
##! pi's JSON events, the attestation of the provider-reported route and budgets, and the backoff shared
##! by concurrent cells. The exploratory muse-ember route asks muse exec instead and reads its JSONL records.

use config
use pyjson
use pytext

const MESSAGE_UPDATE = "\"type\":\"message_update\""
const BACKOFF_SCHEDULE_S = [60, 120, 240, 480, 900, 1200, 1800, 1800]
const ERROR_TAIL = 800
const REASON_LIMIT = 500
const WAIT_STEP = 5s
const PILOT_UNEXPLAINED_LIMIT = 3
const PROVIDER_MARKERS = [
  "429", "rate limit", "rate-limit", "ratelimit", "too many requests", "quota", "overloaded", "503", "502", "504",
  "timeout", "timed out", "econnreset", "socket hang up", "fetch failed", "network", "unavailable", "insufficient",
  "limit exceeded", "free tier", "capacity", "api key", "login",
]

## The author could not be reached past the backoff budget.
export error AuthorError = ProviderUnavailable

## Where an attestation's evidence comes from.
export enum Source: Str { ProviderResponse = "provider-response", Fixture = "fixture" }

## What an attestation concluded.
export enum Attestation: Str {
  Attested = "attested",
  AuthorBudgetError = "author-budget-error",
  ProviderUnavailable = "provider-unavailable",
  AttestationUnavailable = "attestation-unavailable",
  AttestationMismatch = "attestation-mismatch",
  AuthorBoundaryError = "author-boundary-error",
}

## model.Usage.
export type Usage = {
  input: Int?,
  output: Int?,
  cache_read: Int?,
  cache_write: Int?,
  reasoning: Int?,
  total: Int?,
  cost_estimate: Float?,
  cost_from_provider: Bool?,
}

## model.Reply; duration_ms keeps the value the provider reported.
export type Reply = {
  text: Str,
  usage: Usage,
  stop_reason: Str?,
  error: Str?,
  provider_interruption: Bool,
  model: Str?,
  provider: Str?,
  thinking_level: Str?,
  duration_ms: Any,
  wall_seconds: Float,
  exit: Int?,
  content_kinds: List[Str],
  events: Int,
}

## A reply as a trial attempt records it, with its attestation.
export type Recorded = {
  text: Str,
  usage: Usage,
  stop_reason: Str?,
  error: Str?,
  provider_interruption: Bool,
  model: Str?,
  provider: Str?,
  thinking_level: Str?,
  duration_ms: Any,
  wall_seconds: Float,
  exit: Int?,
  content_kinds: List[Str],
  events: Int,
  attestation: Evidence,
}

## A reply and the source of its evidence.
export type Authored = {reply: Reply, source: Source}

## The route an attestation compares, requested or reported.
export type Route = {provider: Str?, model: Str?, reasoning: Str?}

## model.luna_attestation's record.
export type Evidence = {requested: Route, reported_actual: Route, source: Source, synthetic: Bool, status: Attestation}

## The backoff shared by every cell of a run: its state lives in a file under a lock.
export type Backoff = {state: Path, budget_s: Int}

type BackoffEntry = {at: Float, delay_s: Int, reason: Str}

type BackoffState = {until_ns: Int, waited_s: Int, streak: Int, log: List[BackoffEntry]}

## An empty usage record.
export pure no_usage() -> Usage {
  Usage(input: null, output: null, cache_read: null, cache_write: null, reasoning: null, total: null, cost_estimate: null, cost_from_provider: null)
}

## The route every call of an author route requests.
export pure requested(route: config.AuthorRoute) -> Route {
  match route {
    config.Luna => Route(provider: config.LUNA_PROVIDER, model: config.LUNA_MODEL, reasoning: config.LUNA_REASONING)
    config.MuseEmber => Route(provider: config.MUSE_PROVIDER, model: config.MUSE_MODEL, reasoning: config.MUSE_REASONING)
  }
}

## The reasoning effort a route's replies report: muse's records name no effort, so its effort is requested, never attested.
export pure reported_reasoning(route: config.AuthorRoute) -> Str? {
  match route {
    config.Luna => config.LUNA_REASONING
    config.MuseEmber => null
  }
}

pure differs(actual: Str?, wanted: Str?) -> Bool {
  actual != null and actual != wanted
}

## model.luna_attestation for a route: budgets first, then provider errors, then the evidence and the route it reports.
export pure attestation(route: config.AuthorRoute, reply: Reply, source: Source, synthetic: Bool) -> Evidence {
  let wanted = requested(route)
  let reasoning = reported_reasoning(route)
  let actual = Route(provider: reply.provider, model: reply.model, reasoning: reply.thinking_level)
  let expected_source: Source = if synthetic { .Fixture } else { .ProviderResponse }
  let output = reply.usage.output ?? 0
  let over_budget = reply.stop_reason == "timeout"
    or reply.wall_seconds > config.LUNA_AUTHOR_TIMEOUT_S.float()
    or (reply.usage.output != null and output > config.output_token_limit(route))
  let errored = reply.error != null and reply.stop_reason != "length"
  let mismatch = differs(actual.provider, wanted.provider) or differs(actual.model, wanted.model) or differs(actual.reasoning, reasoning)
  let incomplete = actual.provider == null or actual.model == null or (reasoning != null and actual.reasoning == null)
  let status: Attestation = if over_budget {
    .AuthorBudgetError
  } else if reply.provider_interruption or errored {
    .ProviderUnavailable
  } else if source != expected_source {
    .AttestationUnavailable
  } else if mismatch {
    .AttestationMismatch
  } else if incomplete {
    .AttestationUnavailable
  } else if !synthetic and reply.usage.output == null {
    .AttestationUnavailable
  } else {
    .Attested
  }
  Evidence(requested: wanted, reported_actual: actual, source:, synthetic:, status:)
}

## The reply with its attestation, as trial.run_trial records it.
export pure recorded(reply: Reply, evidence: Evidence) -> Recorded {
  Recorded(...reply, attestation: evidence)
}

pure whole(value: Any) -> Int? {
  if let Ok(number) = value.require(Int) {
    return number
  }
  if let Ok(fraction) = value.require(Float) {
    let magnitude = if fraction >= 0.0 { fraction } else { -fraction }
    if let Ok(number) = magnitude.floor() {
      return if fraction >= 0.0 { number } else { -number }
    }
  }
  null
}

pure decimal(value: Any) -> Float? {
  if let Ok(number) = value.require(Float) {
    return number
  }
  if let Ok(number) = value.require(Int) {
    return number.float()
  }
  null
}

## Usage.from_message.
export pure usage_of(usage: Any) -> Usage {
  guard usage.require(Map[Any]) is Ok(_) else {
    return no_usage()
  }
  let fields: Map[Any] = usage.require(Map[Any]) ?? {}
  let cost = json.get(fields, ["cost"], null)
  let costs: Map[Any] = if let Ok(found) = cost.require(Map[Any]) { found } else { {} }
  let from_provider = costs.get("totalFromProvider") ?? null
  Usage(
    input: whole(fields.get("input") ?? null),
    output: whole(fields.get("output") ?? null),
    cache_read: whole(fields.get("cacheRead") ?? null),
    cache_write: whole(fields.get("cacheWrite") ?? null),
    reasoning: whole(fields.get("reasoning") ?? null),
    total: whole(fields.get("totalTokens") ?? null),
    cost_estimate: decimal(costs.get("total") ?? null),
    cost_from_provider: if let Ok(flag) = from_provider.require(Bool) { flag } else { null },
  )
}

pure text_field(value: Any, key: Str) -> Str? {
  if let Ok(found) = json.get(value, [key], null).require(Str) { found } else { null }
}

pure shown(value: Str?) -> Str {
  value ?? "None"
}

pure tail(text: Str, limit: Int) -> Str {
  let size = text.count_chars()
  if size > limit { text[size - limit..] } else { text }
}

pure kind_text(value: Any) -> Str {
  return "None" when value == null
  if let Ok(text) = value.require(Str) { text } else { json.encode(value) ?? "?" }
}

## model.parse_events: the JSON lines of pi's output and the assistant messages that ended.
export pure assistant_messages(stdout: Str) -> List[Any] {
  let events = [json.decode(line) ?? null for line in pytext.splitlines(stdout) if line.starts_with("{")]
  [json.get(event, ["message"], null) for event in events if event != null and text_field(event, "type") == "message_end" and text_field(json.get(event, ["message"], null), "role") == "assistant"]
}

pure event_count(stdout: Str) -> Int {
  [line for line in pytext.splitlines(stdout) if line.starts_with("{") and json.decode(line) is Ok(_)].len()
}

## model.reply_from: the last assistant message's text, usage, stop reason and reported route.
export pure reply_from(stdout: Str, stderr: Str, exit: Int?, wall: Float) -> Reply {
  let assistant = assistant_messages(stdout)
  var text = ""
  var error = null
  var usage = no_usage()
  var stop = null
  var model = null
  var provider = null
  var level = null
  var duration: Any = null
  let kinds: List[Str] = collect {
    if !assistant.is_empty() {
      let message = assistant[-1]
      let parts = json.get(message, ["content"], []).require(List[Any]) ?? []
      for part in parts {
        yield kind_text(json.get(part, ["type"], null))
        if text_field(part, "type") == "text" {
          text += kind_text(json.get(part, ["text"], ""))
        }
      }
      usage = usage_of(json.get(message, ["usage"], null))
      stop = text_field(message, "stopReason")
      model = text_field(message, "model")
      provider = text_field(message, "provider")
      level = text_field(message, "thinkingLevel")
      duration = json.get(message, ["durationMs"], null)
      if stop != "stop" and stop != "length" {
        error = f"the model stopped with {shown(stop)}: {text_field(message, "errorMessage") ?? ""}"
      } else if stop == "length" {
        error = "the model stopped with length: the reply hit the output limit"
      }
    }
  }
  if exit != 0 and error == null {
    error = f"pi exited {if let code = exit { f"{code}" } else { "None" }}: {tail(pytext.strip(stderr), ERROR_TAIL)}"
  }
  if assistant.is_empty() and error == null {
    error = f"pi produced no assistant message: {tail(pytext.strip(stderr), ERROR_TAIL)}"
  }
  Reply(
    text:, usage:, stop_reason: stop, error:, provider_interruption: error != null and stop != "length", model:, provider:,
    thinking_level: level, duration_ms: duration, wall_seconds: wall, exit:, content_kinds: kinds, events: event_count(stdout),
  )
}

## The events file pi's output leaves: every line but the streamed message updates.
export pure kept_events(stdout: Str) -> Str {
  [line + "\n" for line in pytext.splitlines(stdout) if MESSAGE_UPDATE not in (if line.count_chars() > 40 { line[..40] } else { line })].join("")
}

## model.luna_agent_dir: pi's agent directory. Its auth.json holds no profile (pi writes `{}` there), so pi takes
## the key from OPENAI_API_KEY, which ask_luna sets from the key the run read once at launch.
export proc luna_agent_dir(directory: Path) [fs, error] -> Result[Path, Error] {
  directory.mkdir()
  let profile = fp"{directory}/auth.json"
  if profile.exists() {
    guard let held = json.decode(profile.read_text()?)?.require(Map[Any]) else {
      fail f"{profile} is not a JSON object"
    }
    guard held.is_empty() else {
      fail f"{profile} holds an API profile, which pi would prefer to the run's key; remove it"
    }
  }
  Ok(directory)
}

proc seconds_since(start: Int) [time, error] -> Result[Float, Error] {
  Ok((time.monotonic()? - start).float() / 1000000000.0)
}

pure stderr_file(events: Path) -> Path {
  let name = events.name()
  let stem = if name.ends_with(".jsonl") { name[..-6] } else { name }
  fp"{events.parent()}/{stem}.stderr.txt"
}

type PiRun = {out: Str, err: Str, exit: Int?, wall: Float, timed_out: Bool}

# One pi call: the prompt on stdin in the given working directory, killed past the limit. The events file keeps every
# line of its output but the streamed message updates.
proc run_pi(argv: List[Str], prompt: Str, workdir: Path, events: Path, limit: Duration, key: Str?) [fs, process, time, error] -> Result[PiRun, Error] {
  workdir.mkdir()
  var overlay: Map[Bytes] = {}
  if let found = key {
    overlay["OPENAI_API_KEY"] = bytes.from_text(found)
  }
  let ran = tempdir capture {
    let stdout = fp"{capture}/stdout"
    let stderr = fp"{capture}/stderr"
    let input = bytes.from_text(prompt.replace("\u{0}", with: "\\u0000"))
    let clock = time.monotonic()?
    let handle = spawn process.command_argv(argv[0], argv, cwd: workdir, env: overlay, stdin: input, stdout:, stderr:)?
    let finished = process.wait_timeout([handle], limit)?
    if finished == null {
      handle.cancel(signal: "KILL", kill_after: 0ms)
    }
    let wall = seconds_since(clock)?
    let out = stdout.read_bytes()?.decode_lossy()
    events.write(kept_events(out))
    guard let done = finished else {
      return Ok(PiRun(out:, err: "", exit: null, wall:, timed_out: true))
    }
    let err = stderr.read_bytes()?.decode_lossy()
    let exit: Int? = if done.status.exited() { done.status.exit_code()? } else { -done.status.signal_number()? }
    PiRun(out:, err:, exit:, wall:, timed_out: false)
  }?
  Ok(ran)
}

## model.ask_luna: one stateless pi call in the given room, killed past the per-call budget.
export proc ask_luna(pi: Path, prompt: Str, room: Path, events: Path, agent_dir: Path, key: Str) [fs, process, time, error] -> Result[Authored, Error] {
  let argv = [
    pi.display(), "-p", "--mode", "json", @config.PI_ISOLATION, "--agent-dir", agent_dir.display(),
    "--provider", config.LUNA_PROVIDER, "--model", config.LUNA_MODEL, "--thinking", config.LUNA_REASONING,
    "--system-prompt", config.SYSTEM_PROMPT,
  ]
  let ran = run_pi(argv, prompt, room, events, time.seconds(config.LUNA_AUTHOR_TIMEOUT_S), key)?
  guard !ran.timed_out else {
    stderr_file(events).write(f"pi ran longer than the {config.LUNA_AUTHOR_TIMEOUT_S} s Luna author budget")
    let timed_out = Reply(
      text: "", usage: no_usage(), stop_reason: "timeout", error: f"the author exceeded the {config.LUNA_AUTHOR_TIMEOUT_S} s per-call budget",
      provider_interruption: false, model: null, provider: null, thinking_level: null, duration_ms: null, wall_seconds: ran.wall,
      exit: null, content_kinds: [], events: 0,
    )
    return Ok(Authored(timed_out, .ProviderResponse))
  }
  stderr_file(events).write(ran.err)
  Ok(Authored(reply_from(ran.out, ran.err, ran.exit, ran.wall), .ProviderResponse))
}

## model.ask: one stateless pi call on the pilot route, in the given working directory. A call past the limit is killed
## and read as pi exiting without a status.
export proc ask_pilot(pi: Path, prompt: Str, workdir: Path, events: Path) [fs, process, time, error] -> Result[Reply, Error] {
  let argv = [
    pi.display(), "-p", "--mode", "json", @config.PI_ISOLATION, "--model", config.PILOT_MODEL, "--thinking", config.PILOT_THINKING,
    "--system-prompt", config.SYSTEM_PROMPT,
  ]
  let ran = run_pi(argv, prompt, workdir, events, time.seconds(config.PILOT_CALL_TIMEOUT_S), null)?
  let err = if ran.timed_out { f"pi ran longer than {config.PILOT_CALL_TIMEOUT_S} seconds" } else { ran.err }
  stderr_file(events).write(err)
  Ok(reply_from(ran.out, err, ran.exit, ran.wall))
}

pure items(value: Any, path: List[Any]) -> List[Any] {
  json.get(value, path, null).require(List[Any]) ?? []
}

pure whole_at(value: Any, key: Str) -> Int {
  whole(json.get(value, [key], null)) ?? 0
}

pure muse_records(stdout: Str) -> List[Any] {
  [record for record in [json.decode(line) ?? null for line in pytext.splitlines(stdout) if line.starts_with("{")] if record != null]
}

pure one_name(names: List[Str]) -> Str? {
  let distinct = names |> unique-by .
  if distinct.is_empty() { null } else { distinct.join(",") }
}

pure tool_kind(record: Any) -> Str? {
  let kind = text_field(record, "payload_type") ?? ""
  return kind when "tool" in kind
  if kind == "task.lifecycle.proposed" {
    let task = text_field(json.get(record, ["payload", "event"], null), "task_kind") ?? ""
    return task when !task.starts_with("model.")
  }
  null
}

## The reply in muse exec's JSONL: the terminal record's text, run.usage's token counts, and the model and provider
## that the provider facets of task.lifecycle.status report. muse names no reasoning effort, so thinking_level stays null.
export pure muse_reply_from(stdout: Str, stderr: Str, exit: Int?, wall: Float) -> Reply {
  let records = muse_records(stdout)
  let terminals = [record for record in records if (text_field(record, "payload_type") ?? "").starts_with("run.terminal.")]
  let usages: List[Any] = collect {
    for record in records {
      yield @items(record, ["payload", "models"]) when text_field(record, "payload_type") == "run.usage"
    }
  }
  let providers = [
    json.get(facet, ["detail"], null)
    for record in records if text_field(record, "payload_type") == "task.lifecycle.status"
    for facet in items(record, ["payload", "event", "details", "facets"])
    if text_field(json.get(facet, ["detail"], null), "kind") == "provider"
  ]
  let reported_models: List[Str] = collect {
    for entry in [@providers, @usages] {
      if let found = text_field(entry, "model") {
        yield found
      }
    }
  }
  let reported_providers: List[Str] = collect {
    for detail in providers {
      if let found = text_field(detail, "provider") {
        yield found
      }
    }
  }
  let tools: List[Str] = collect {
    for record in records {
      if let found = tool_kind(record) {
        yield found
      }
    }
  }
  let input = usages |> map { |entry| whole_at(entry, "input_tokens") } |> sum()
  let cached = usages |> map { |entry| whole_at(entry, "cached_tokens") } |> sum()
  let output = usages |> map { |entry| whole_at(entry, "output_tokens") } |> sum()
  let reasoning = usages |> map { |entry| whole_at(entry, "reasoning_tokens") } |> sum()
  let usage = if usages.is_empty() {
    no_usage()
  } else {
    # muse's input_tokens is uncached plus cached input and it bills no cache writes, so cache_write is a known 0.
    Usage(input: input - cached, output:, cache_read: cached, cache_write: 0, reasoning:, total: input + output, cost_estimate: null, cost_from_provider: null)
  }
  var text = ""
  var stop = null
  var error = null
  if !terminals.is_empty() {
    let terminal = terminals[-1]
    let ending = text_field(json.get(terminal, ["payload"], null), "terminal") ?? "unknown"
    text = text_field(json.get(terminal, ["payload"], null), "text") ?? ""
    if ending == "completed" {
      stop = "stop"
    } else {
      stop = ending
      error = f"muse ended {ending}: {text_field(json.get(terminal, ["payload"], null), "reason") ?? ""}"
    }
  }
  if exit != 0 and error == null {
    error = f"muse exited {if let code = exit { f"{code}" } else { "None" }}: {tail(pytext.strip(stderr), ERROR_TAIL)}"
  }
  if terminals.is_empty() and error == null {
    error = f"muse produced no terminal record: {tail(pytext.strip(stderr), ERROR_TAIL)}"
  }
  let kinds: List[Str] = [@if reasoning > 0 { ["thinking"] } else { [] }, @tools, @if text.is_empty() { [] } else { ["text"] }]
  Reply(
    text:, usage:, stop_reason: stop, error:, provider_interruption: error != null, model: one_name(reported_models),
    provider: one_name(reported_providers), thinking_level: null, duration_ms: null, wall_seconds: wall, exit:,
    content_kinds: kinds, events: records.len(),
  )
}

## The muse command and the run's config directory, muse_config_home's.
export type MuseCaller = {muse: Str, config_home: Path}

## The run's own config directory for muse: links to the login in `user`, and none of the user's rules, skills or settings.
## The result is absolute, because each call runs in its own room.
export proc muse_config_home(user: Path, directory: Path) [fs, error] -> Result[Path, Error] {
  guard fp"{user}/{config.MUSE_LOGIN_FILES[0]}".exists() else {
    fail f"muse has no login in {user}; run muse login"
  }
  let own = fp"{directory}/muse"
  own.mkdir()
  for name in config.MUSE_LOGIN_FILES {
    let link = fp"{own}/{name}"
    if link.exists(follow_symlinks: false) {
      guard link.is_symlink() else {
        fail f"{link} is not a link to the login; start a fresh run"
      }
    } else {
      link.symlink(to: fp"{user}/{name}")
    }
  }
  Ok(path.absolute(directory)?)
}

## The argv of one muse-ember call: the system prompt replaces muse's base instructions, the prompt is read from a file.
export pure muse_argv(muse: Str, room: Path, prompt_file: Path) -> Result[List[Str], Error] {
  Ok([
    muse, "exec", "--json", @config.MUSE_ISOLATION, "--model", config.MUSE_MODEL, "--reasoning-effort", config.MUSE_REASONING,
    "--workspace", room.display(), "-c", f"{config.MUSE_SYSTEM_PROMPT_KEY}={json.encode(config.SYSTEM_PROMPT)?}",
    "--prompt-file", prompt_file.display(),
  ])
}

## One stateless muse exec call in the given room, killed past the per-call budget like the Luna call.
export proc ask_muse(caller: MuseCaller, prompt: Str, room: Path, events: Path) [fs, process, time, error] -> Result[Authored, Error] {
  room.mkdir()
  let ran = tempdir capture {
    let stdout = fp"{capture}/stdout"
    let stderr = fp"{capture}/stderr"
    let prompt_file = fp"{capture}/prompt.md"
    prompt_file.write(prompt)
    let argv = muse_argv(caller.muse, room, prompt_file)?
    let env = {XDG_CONFIG_HOME: caller.config_home.display(), MUSE_NO_AUTO_UPDATE: "1"}
    let clock = time.monotonic()?
    let handle = spawn process.command_argv(argv[0], argv, cwd: room, env:, stdin: b"", stdout:, stderr:)?
    let finished = process.wait_timeout([handle], time.seconds(config.LUNA_AUTHOR_TIMEOUT_S))?
    if finished == null {
      handle.cancel(signal: "KILL", kill_after: 0ms)
    }
    let wall = seconds_since(clock)?
    let out = stdout.read_bytes()?.decode_lossy()
    events.write(out)
    let err = stderr.read_bytes()?.decode_lossy()
    guard let done = finished else {
      stderr_file(events).write(f"muse ran longer than the {config.LUNA_AUTHOR_TIMEOUT_S} s author budget\n{err}")
      let timed_out = Reply(
        text: "", usage: no_usage(), stop_reason: "timeout", error: f"the author exceeded the {config.LUNA_AUTHOR_TIMEOUT_S} s per-call budget",
        provider_interruption: false, model: null, provider: null, thinking_level: null, duration_ms: null, wall_seconds: wall,
        exit: null, content_kinds: [], events: 0,
      )
      return Ok(Authored(timed_out, .ProviderResponse))
    }
    stderr_file(events).write(err)
    let exit: Int? = if done.status.exited() { done.status.exit_code()? } else { -done.status.signal_number()? }
    muse_reply_from(out, err, exit, wall)
  }?
  Ok(Authored(ran, .ProviderResponse))
}

## pi with the run's agent directory and the API key the run read once at launch.
export type PiCaller = {pi: Path, agent_dir: Path, key: Str}

## How a live run reaches its author.
export enum Caller { Pi(PiCaller), Muse(MuseCaller) }

## The route a caller requests.
export pure route_of(caller: Caller) -> config.AuthorRoute {
  match caller {
    Pi(_) => .Luna
    Muse(_) => .MuseEmber
  }
}

## One author call through the caller.
export proc ask(caller: Caller, prompt: Str, room: Path, events: Path) [fs, process, time, error] -> Result[Authored, Error] {
  match caller {
    Pi(pi) => ask_luna(pi.pi, prompt, room, events, pi.agent_dir, pi.key)
    Muse(muse) => ask_muse(muse, prompt, room, events)
  }
}

## model.vault_key: the secret `vault get NAME` prints, or null when it fails or does not answer within the timeout.
## A run reads its key once: a locked identity waits for its owner, and vault's identity cache expires after
## 15 idle minutes, which a provider backoff outlasts.
export proc vault_key(vault: Str, name: Str, timeout: Duration) [process, error] -> Result[Str?, Error] {
  let got = try run.capture --text --timeout=timeout $vault get $name
  guard let out = got else {
    return Ok(null)
  }
  let key = out.stdout.trim()
  Ok(if out.status.ok and !key.is_empty() { key } else { null })
}

## A fresh backoff whose state lives at the given path.
export proc new_backoff(state: Path, budget_s: Int) [fs, error] -> Result[Backoff, Error] {
  state.write(json.encode(BackoffState(until_ns: 0, waited_s: 0, streak: 0, log: []))?)
  Ok(Backoff(state:, budget_s:))
}

proc read_state(shared: Backoff) [fs, error] -> Result[BackoffState, Error] {
  json.read(shared.state)?.require()
}

## Backoff.wait_turn: sleeps until no cell's backoff is pending.
export proc wait_turn(shared: Backoff) [fs, time, error] {
  while true {
    let remaining = read_state(shared)?.until_ns - time.monotonic()?
    return when remaining <= 0
    time.sleep(if remaining > 5000000000 { WAIT_STEP } else { time.millis(remaining / 1000000 + 1) })
  }
}

pure budget_hours(seconds: Int) -> Str {
  let tenths = (seconds * 10 + 1800) / 3600
  f"{tenths / 10}.{tenths % 10}"
}

## Backoff.interrupted: schedules the next delay and returns it in seconds, or fails once the budget would be exceeded.
export proc interrupted(shared: Backoff, reason: Str) [fs, time, error] -> Result[Int, Error] {
  # The lock is released however the body ends: a cell that exhausts the budget must not leave it held for the others.
  let scheduled: Int? = with held = fs.lock(fp"{shared.state}.lock")? {
    let state = read_state(shared)?
    let delay = BACKOFF_SCHEDULE_S[if state.streak < BACKOFF_SCHEDULE_S.len() { state.streak } else { BACKOFF_SCHEDULE_S.len() - 1 }]
    if state.waited_s + delay > shared.budget_s {
      shared.state.write_atomic(json.encode(BackoffState(until_ns: state.until_ns, waited_s: state.waited_s, streak: state.streak + 1, log: state.log))?)
      null
    } else {
      let resume_at = time.monotonic()? + delay * 1000000000
      let entry = BackoffEntry(time.now().float() / 1000.0, delay, if reason.count_chars() > REASON_LIMIT { reason[..REASON_LIMIT] } else { reason })
      shared.state.write_atomic(json.encode(BackoffState(
        until_ns: if resume_at > state.until_ns { resume_at } else { state.until_ns }, waited_s: state.waited_s + delay, streak: state.streak + 1,
        log: [@state.log, entry],
      ))?)
      delay
    }
  }?
  guard let delay = scheduled else {
    return Err(AuthorError.ProviderUnavailable(f"the provider stayed unavailable past {budget_hours(shared.budget_s)} h of backoff: {reason}"))
  }
  Ok(delay)
}

## Backoff.succeeded.
export proc succeeded(shared: Backoff) [fs, error] {
  with held = fs.lock(fp"{shared.state}.lock")? {
    let state = read_state(shared)?
    shared.state.write_atomic(json.encode(BackoffState(until_ns: state.until_ns, waited_s: state.waited_s, streak: 0, log: state.log))?)
  }?
}

## The backoff log as events.jsonl records it.
export proc backoff_log(shared: Backoff) [fs, error] -> Result[Str, Error] {
  let entries = read_state(shared)?.log
  Ok(pyjson.array([pyjson.object([
    pyjson.Member(key: "at", value: json.encode(entry.at)?),
    pyjson.Member(key: "delay_s", value: f"{entry.delay_s}"),
    pyjson.Member(key: "reason", value: json.encode(entry.reason)?),
  ])? for entry in entries]))
}

## model.ask_luna_with_backoff for any caller: a provider-unavailable reply backs off and asks again. Each backoff is
## printed, since a run that waits for the provider writes no cells meanwhile and must not read as finished.
export proc ask_with_backoff(caller: Caller, prompt: Str, room: Path, events: Path, shared: Backoff) [fs, io, process, time, error] -> Result[Authored, Error] {
  while true {
    wait_turn(shared)
    let authored = ask(caller, prompt, room, events)?
    if attestation(route_of(caller), authored.reply, authored.source, false).status != .ProviderUnavailable {
      succeeded(shared)
      return Ok(authored)
    }
    let reason = authored.reply.error ?? "unknown"
    let delay = interrupted(shared, reason)?
    print f"    {events.parent().name()}: provider unavailable, backing off {delay} s before asking again: {tail(reason, ERROR_TAIL)}"
    io.flush_stdout()
  }
  fail "unreachable"
}


## A provider interruption a pilot call survived, as a trial attempt records it.
export type Interruption = {at: Float, error: Str?, usage: Usage}

## A pilot reply and the interruptions that came before it.
export type Piloted = {reply: Reply, interruptions: List[Interruption]}

## model.looks_like_provider: whether an error reads as a provider outage rather than a fault of the call.
export pure looks_like_provider(text: Str) -> Bool {
  let lowered = text.lower()
  PROVIDER_MARKERS |> any { |marker| marker in lowered }
}

## model.ask_with_backoff: a pilot call that backs off when the provider is interrupted. Three interruptions that do not read
## as a provider outage end the call with the last reply.
export proc ask_pilot_with_backoff(pi: Path, prompt: Str, workdir: Path, events: Path, shared: Backoff) [fs, io, process, time, error] -> Result[Piloted, Error] {
  pilot_waiting(pi, prompt, workdir, events, shared, wait_turn)
}

## A pilot's wait between calls. Scheduling and enforcing the budget stay in interrupted.
export type Wait = proc(shared: Backoff) [fs, time, error] -> Result[Unit, Error]

## Run the pilot loop with the given wait, keeping the real backoff ledger and interruption history.
export proc pilot_waiting(pi: Path, prompt: Str, workdir: Path, events: Path, shared: Backoff, wait_for_turn: Wait) [fs, io, process, time, error] -> Result[Piloted, Error] {
  var interruptions: List[Interruption] = []
  var unexplained = 0
  while true {
    wait_for_turn(shared)
    let reply = ask_pilot(pi, prompt, workdir, events)?
    if !reply.provider_interruption {
      succeeded(shared)
      return Ok(Piloted(reply:, interruptions:))
    }
    interruptions += [Interruption(time.now().float() / 1000.0, reply.error, reply.usage)]
    if !looks_like_provider(reply.error ?? "") {
      unexplained += 1
      return Ok(Piloted(reply:, interruptions:)) when unexplained >= PILOT_UNEXPLAINED_LIMIT
    }
    let reason = reply.error ?? "unknown"
    let delay = interrupted(shared, reason)?
    print f"    {events.parent().name()}: provider unavailable, backing off {delay} s before asking again: {tail(reason, ERROR_TAIL)}"
    io.flush_stdout()
  }
  fail "unreachable"
}
