##! Stateless Chat Completions author for the local development split.

use config
use model

## Requested effort. The endpoint does not report effective effort.
export const EFFORT = "low"

## The model to request and the loopback origin that serves it.
export type Server = {model: Str, origin: Str}

type Message = {role: Str, content: Str}
type Completion = {model: Str, choices: List[Any], usage: Any}

## The endpoint identifies the transport. Only the response can supply model and usage.
export pure parse_reply(raw: Str, wall: Float) -> Result[model.Reply, Error] {
  let reply = json.decode(raw)?.require(Completion)?
  guard reply.choices.len() == 1 else { fail "expected one local completion" }
  let choice = reply.choices[0]
  let finish = json.get(choice, ["finish_reason"], null).require(Str)?
  let message = json.get(choice, ["message"], null)
  guard json.get(message, ["role"], null).require(Str)? == "assistant" else { fail "expected assistant message" }
  let calls = json.get(message, ["tool_calls"], null)
  let tools = calls != null and !calls.require(List[Any])?.is_empty()
  let content = json.get(message, ["content"], null)
  let text = if content == null { "" } else { content.require(Str)? }
  let input = json.get(reply.usage, ["prompt_tokens"], null).require(Int)?
  let output = json.get(reply.usage, ["completion_tokens"], null).require(Int)?
  let cached = json.get(reply.usage, ["prompt_tokens_details", "cached_tokens"], 0).require(Int)?
  guard input >= cached and cached >= 0 and output >= 0 else { fail "invalid token counts" }
  let reasoning = json.get(reply.usage, ["completion_tokens_details", "reasoning_tokens"], null)
  let count = if reasoning == null { null } else { reasoning.require(Int)? }
  guard (count ?? 0) >= 0 and (count ?? 0) <= output else { fail "invalid reasoning count" }
  let usage = model.Usage(input: input - cached, output:, cache_read: cached, cache_write: null,
    reasoning: count,
    total: input + output, cost_estimate: null, cost_from_provider: null)
  let kinds = if tools or finish == "tool_calls" { ["tool"] } else { ["text"] }
  guard finish in ["length", "stop", "tool_calls"] else { fail f"unexpected finish reason {finish}" }
  Ok(model.Reply(text:, usage:, stop_reason: finish, error: null, provider_interruption: false,
    model: reply.model, provider: "omlx", thinking_level: null, duration_ms: null,
    wall_seconds: wall, exit: 0, content_kinds: kinds, events: 1))
}

## Each attempt sends only the system instruction and the harness's current prompt.
export proc ask(server: Server, prompt: Str, room: Path, events: Path) [fs, process, time, error] -> Result[model.Authored, Error] {
  let messages = [Message(role: "system", content: config.SYSTEM_PROMPT), Message(role: "user", content: prompt)]
  let request = fp"{room}/request.json"
  request.write(json.encode({model: server.model, messages, max_tokens: config.LUNA_OUTPUT_TOKEN_LIMIT, stream: false,
    temperature: 1.0, top_p: 0.95, top_k: 20, chat_template_kwargs: {reasoning_effort: EFFORT, enable_thinking: true}})?)
  let deadline = config.LUNA_AUTHOR_TIMEOUT_S
  let start = time.monotonic()?
  let payload = f"@{request}"
  let url = f"{server.origin}/v1/chat/completions"
  let result = run.capture --text curl --disable --noproxy "*" --max-time $deadline --fail --silent --show-error --max-filesize 8388608 -H "Content-Type: application/json" --data-binary $payload $url
  let wall = (time.monotonic()? - start).float() / 1000000000.0
  events.write(result.stdout + "\n")
  if !result.status.ok {
    let timed = result.status.exited() and result.status.exit_code()? == 28
    let reply = model.Reply(text: "", usage: model.no_usage(), stop_reason: if timed { "timeout" } else { null },
      error: result.stderr, provider_interruption: false, model: null, provider: null, thinking_level: null,
      duration_ms: null, wall_seconds: wall, exit: null, content_kinds: [], events: 0)
    return Ok(model.Authored(reply, .Loopback))
  }
  Ok(model.Authored(parse_reply(result.stdout, wall)?, .Loopback))
}
