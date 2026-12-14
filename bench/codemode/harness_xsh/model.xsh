##! harness/model.py for Luna: the pi author call with its per-run agent directory, the reply read from
##! pi's JSON events, the attestation of the provider-reported route and budgets, and the backoff shared
##! by concurrent cells.

use config
use pyjson
use pytext

const MESSAGE_UPDATE = "\"type\":\"message_update\""
const BACKOFF_SCHEDULE_S = [60, 120, 240, 480, 900, 1200, 1800, 1800]
const ERROR_TAIL = 800
const REASON_LIMIT = 500
const WAIT_STEP = 5s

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

## The route every Luna call requests.
export pure requested() -> Route {
  Route(provider: config.LUNA_PROVIDER, model: config.LUNA_MODEL, reasoning: config.LUNA_REASONING)
}

pure differs(actual: Str?, wanted: Str?) -> Bool {
  actual != null and actual != wanted
}

## model.luna_attestation: budgets first, then provider errors, then the evidence and the route it reports.
export pure luna_attestation(reply: Reply, source: Source, synthetic: Bool) -> Evidence {
  let wanted = requested()
  let actual = Route(provider: reply.provider, model: reply.model, reasoning: reply.thinking_level)
  let expected_source: Source = if synthetic { .Fixture } else { .ProviderResponse }
  let output = reply.usage.output ?? 0
  let over_budget = reply.stop_reason == "timeout"
    or reply.wall_seconds > config.LUNA_AUTHOR_TIMEOUT_S.float()
    or (reply.usage.output != null and output > config.LUNA_OUTPUT_TOKEN_LIMIT)
  let errored = reply.error != null and reply.stop_reason != "length"
  let mismatch = differs(actual.provider, wanted.provider) or differs(actual.model, wanted.model) or differs(actual.reasoning, wanted.reasoning)
  let incomplete = actual.provider == null or actual.model == null or actual.reasoning == null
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

## model.ask_luna: one stateless pi call in the given room, killed past the per-call budget.
export proc ask_luna(pi: Path, prompt: Str, room: Path, events: Path, agent_dir: Path, key: Str) [fs, process, time, error] -> Result[Authored, Error] {
  let argv = [
    pi.display(), "-p", "--mode", "json", @config.PI_ISOLATION, "--agent-dir", agent_dir.display(),
    "--provider", config.LUNA_PROVIDER, "--model", config.LUNA_MODEL, "--thinking", config.LUNA_REASONING,
    "--system-prompt", config.SYSTEM_PROMPT,
  ]
  room.mkdir()
  let ran = tempdir capture {
    let stdout = fp"{capture}/stdout"
    let stderr = fp"{capture}/stderr"
    let input = bytes.from_text(prompt.replace("\u{0}", with: "\\u0000"))
    let clock = time.monotonic()?
    let handle = spawn process.command_argv(argv[0], argv, cwd: room, env: {OPENAI_API_KEY: key}, stdin: input, stdout:, stderr:)?
    let finished = process.wait_timeout([handle], time.seconds(config.LUNA_AUTHOR_TIMEOUT_S))?
    if finished == null {
      handle.cancel(signal: "KILL", kill_after: 0ms)
    }
    let wall = seconds_since(clock)?
    let out = pytext.decode_replace(stdout.read_bytes()?)?
    events.write(kept_events(out))
    guard let done = finished else {
      stderr_file(events).write(f"pi ran longer than the {config.LUNA_AUTHOR_TIMEOUT_S} s Luna author budget")
      let timed_out = Reply(
        text: "", usage: no_usage(), stop_reason: "timeout", error: f"the author exceeded the {config.LUNA_AUTHOR_TIMEOUT_S} s per-call budget",
        provider_interruption: false, model: null, provider: null, thinking_level: null, duration_ms: null, wall_seconds: wall,
        exit: null, content_kinds: [], events: 0,
      )
      return Ok(Authored(timed_out, .ProviderResponse))
    }
    let err = pytext.decode_replace(stderr.read_bytes()?)?
    stderr_file(events).write(err)
    let exit: Int? = if done.status.exited() { done.status.exit_code()? } else { -done.status.signal_number()? }
    reply_from(out, err, exit, wall)
  }?
  Ok(Authored(ran, .ProviderResponse))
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

## Backoff.interrupted: schedules the next delay, or fails once the budget would be exceeded.
export proc interrupted(shared: Backoff, reason: Str) [fs, time, error] {
  let lock = fs.lock(fp"{shared.state}.lock")?
  let state = read_state(shared)?
  let delay = BACKOFF_SCHEDULE_S[if state.streak < BACKOFF_SCHEDULE_S.len() { state.streak } else { BACKOFF_SCHEDULE_S.len() - 1 }]
  if state.waited_s + delay > shared.budget_s {
    shared.state.write_atomic(json.encode(BackoffState(until_ns: state.until_ns, waited_s: state.waited_s, streak: state.streak + 1, log: state.log))?)
    return Err(AuthorError.ProviderUnavailable(f"the provider stayed unavailable past {budget_hours(shared.budget_s)} h of backoff: {reason}"))
  }
  let resume_at = time.monotonic()? + delay * 1000000000
  let entry = BackoffEntry(time.now().float() / 1000.0, delay, if reason.count_chars() > REASON_LIMIT { reason[..REASON_LIMIT] } else { reason })
  shared.state.write_atomic(json.encode(BackoffState(
    until_ns: if resume_at > state.until_ns { resume_at } else { state.until_ns }, waited_s: state.waited_s + delay, streak: state.streak + 1,
    log: [@state.log, entry],
  ))?)
  fs.unlock(lock)
}

## Backoff.succeeded.
export proc succeeded(shared: Backoff) [fs, error] {
  let lock = fs.lock(fp"{shared.state}.lock")?
  let state = read_state(shared)?
  shared.state.write_atomic(json.encode(BackoffState(until_ns: state.until_ns, waited_s: state.waited_s, streak: 0, log: state.log))?)
  fs.unlock(lock)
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

## model.ask_luna_with_backoff: a provider-unavailable reply backs off and asks again.
export proc ask_luna_with_backoff(pi: Path, prompt: Str, room: Path, events: Path, shared: Backoff, agent_dir: Path, key: Str) [fs, process, time, error] -> Result[Authored, Error] {
  while true {
    wait_turn(shared)
    let authored = ask_luna(pi, prompt, room, events, agent_dir, key)?
    if luna_attestation(authored.reply, authored.source, false).status != .ProviderUnavailable {
      succeeded(shared)
      return Ok(authored)
    }
    interrupted(shared, authored.reply.error ?? "unknown")
  }
  fail "unreachable"
}
