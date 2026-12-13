##! A shared task's service bindings, svc.xsh and svc.mts, as harness/bindings.py writes them, and the
##! fixture service spec. Capability inputs keep the order task.json declares them in.

use pytext

const KINDS = ["Timeout", "Unavailable", "RateLimited", "NotFound", "PermissionDenied", "Invalid", "Conflict", "Failed"]
const SERVICE_PORT = 8080
const DEFAULT_TIMEOUT_MS = 10000
const ERROR_DOC = "A failed service call. The variant names the failure kind; Timeout, Unavailable and RateLimited are transient, the others are not."
const TOKEN = rx"[A-Za-z_][A-Za-z0-9_]*|[\[\]{}:,?]"
const SCALARS = ["Str", "Int", "Float", "Bool"]

## One type expression rendered for XSH, for TypeScript, and as the JSON schema svc.mts conforms results to.
export type Rendered = {xsh: Str, ts: Str, schema: Str}

## A named input field of a capability.
export type Field = {name: Str, type: Rendered}

## A capability as bindings.Capability holds it.
export type Capability = {id: Str, effect: Str, idempotent: Bool, input: List[Field], output: Rendered, description: Str}

## A declared type alias.
export type Alias = {name: Str, type: Rendered, doc: Str}

## The parts of task.json the bindings read.
export type Service = {capabilities: List[Capability], types: List[Alias]}

const TS_RUNTIME = r"""
function conform(value: unknown, shape: Schema, at: string): void {
  if (typeof shape === "string") {
    const ok = shape === "Str" ? typeof value === "string" : shape === "Bool" ? typeof value === "boolean"
      : shape === "Int" ? Number.isInteger(value) : typeof value === "number";
    if (!ok) throw new ServiceError("Failed", `schema check failed at ${at || "result"}: expected ${shape}`);
    return;
  }
  if ("ref" in shape) return conform(value, SCHEMAS[shape.ref], at);
  if ("optional" in shape) {
    if (value === null || value === undefined) return;
    return conform(value, shape.optional, at);
  }
  if ("list" in shape) {
    if (!Array.isArray(value)) throw new ServiceError("Failed", `schema check failed at ${at || "result"}: expected List`);
    value.forEach((item, index) => conform(item, shape.list, `${at}[${index}]`));
    return;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new ServiceError("Failed", `schema check failed at ${at || "result"}: expected Record`);
  }
  for (const [field, inner] of shape.record) {
    conform((value as Record<string, unknown>)[field], inner, at ? `${at}.${field}` : field);
  }
}

async function call(operation: string, input: unknown, options: CallOptions | undefined, shape: Schema): Promise<unknown> {
  const timeoutMs = options?.timeoutMs ?? 10000;
  let response: Response;
  let text: string;
  try {
    response = await fetch(`http://127.0.0.1:8080/call/${operation}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(input),
      signal: AbortSignal.timeout(timeoutMs),
    });
    text = await response.text();
  } catch (error) {
    if (error instanceof Error && (error.name === "TimeoutError" || error.name === "AbortError")) {
      throw new ServiceError("Timeout", `${operation} did not answer within ${timeoutMs} ms`);
    }
    throw new ServiceError("Unavailable", `${operation}: ${String(error)}`);
  }
  const decoded = JSON.parse(text) as { output?: unknown; kind?: string; message?: string };
  if (response.status === 200) {
    conform(decoded.output, shape, "");
    return decoded.output;
  }
  const kind = (KINDS.includes(String(decoded.kind)) ? decoded.kind : "Failed") as ServiceErrorKind;
  throw new ServiceError(kind, String(decoded.message));
}

"""

type Parsed = {rendered: Rendered, next: Int}

type CapabilityFile = {id: Str, effect: Str, input: Map[Str], output: Str, description: Str}

type AliasFile = {type: Str, doc: Str}

pure ts_scalar(name: Str) -> Str {
  match name {
    "Str" => "string"
    "Bool" => "boolean"
    else => "number"
  }
}

pure quoted(text: Str) -> Result[Str, Error] {
  json.encode(text)
}

pure one(tokens: List[Str], at: Int, text: Str) -> Result[Parsed, Error] {
  guard at < tokens.len() else {
    return Err(error.failure(f"type {text} ends early"))
  }
  let token = tokens[at]
  var next = at + 1
  var found = Rendered(xsh: token, ts: token, schema: "{\"ref\": " + quoted(token)? + "}")
  if token == "{" {
    let fields: List[Field] = collect {
      while next < tokens.len() and tokens[next] != "}" {
        let name = tokens[next]
        guard next + 1 < tokens.len() and tokens[next + 1] == ":" else {
          return Err(error.failure(f"expected ':' after {name} in {text}"))
        }
        let inner = one(tokens, next + 2, text)?
        yield Field(name:, type: inner.rendered)
        next = inner.next
        if next < tokens.len() and tokens[next] == "," {
          next += 1
        }
      }
    }
    guard next < tokens.len() else {
      return Err(error.failure(f"type {text} ends early"))
    }
    next += 1
    let schemas = [f"[{quoted(field.name)?}, {field.type.schema}]" for field in fields]
    found = Rendered(
      xsh: "{" + [f"{field.name}: {field.type.xsh}" for field in fields].join(", ") + "}",
      ts: "{ " + [f"{field.name}: {field.type.ts}" for field in fields].join("; ") + " }",
      schema: "{\"record\": [" + schemas.join(", ") + "]}",
    )
  } else if token == "List" {
    guard next < tokens.len() and tokens[next] == "[" else {
      return Err(error.failure(f"expected '[' after List in {text}"))
    }
    let inner = one(tokens, next + 1, text)?
    guard inner.next < tokens.len() and tokens[inner.next] == "]" else {
      return Err(error.failure(f"expected ']' in {text}"))
    }
    next = inner.next + 1
    let element = inner.rendered
    found = Rendered(
      xsh: f"List[{element.xsh}]",
      ts: if "|" in element.ts { f"({element.ts})[]" } else { f"{element.ts}[]" },
      schema: "{\"list\": " + element.schema + "}",
    )
  } else if token in SCALARS {
    found = Rendered(xsh: token, ts: ts_scalar(token), schema: quoted(token)?)
  }
  if next < tokens.len() and tokens[next] == "?" {
    next += 1
    found = Rendered(xsh: f"{found.xsh}?", ts: f"{found.ts} | null", schema: "{\"optional\": " + found.schema + "}")
  }
  Ok(Parsed(rendered: found, next:))
}

## bindings.parse_type, rendered for each consumer.
export pure parse_type(text: Str) -> Result[Rendered, Error] {
  let tokens = [found.text for found in TOKEN.find(text)]
  guard tokens.join("") == text.words().join("") else {
    return Err(error.failure(f"cannot read type {text}"))
  }
  let parsed = one(tokens, 0, text)?
  guard parsed.next == tokens.len() else {
    return Err(error.failure(f"unexpected {tokens[parsed.next]} in {text}"))
  }
  Ok(parsed.rendered)
}

## The capabilities and type aliases of task.json, in declaration order.
export pure service(text: Str) -> Result[Service, Error] {
  let task: Map[Any] = json.decode(text)?.require()?
  let declared = json.get(task, ["capabilities"], []).require(List[Any])?
  let order = yaml.compose(text)?[0]
  let capabilities: List[Capability] = collect {
    for index in range(declared.len()) {
      let entry = declared[index]
      let raw = entry.require(CapabilityFile)?
      let effect = raw.effect
      let idempotent = json.get(entry, ["idempotent"], effect == "read").require(Bool)?
      let names = input_order(order, index)?
      let input = [Field(name:, type: parse_type(raw.input.get(name)?)?) for name in names]
      yield Capability(
        id: raw.id, effect:, idempotent:, input:, output: parse_type(raw.output)?, description: raw.description,
      )
    }
  }
  let aliases: Map[AliasFile] = json.get(task, ["types"], {}).require()?
  let names = if "types" in task { json.declared_keys(text, path: ["types"])? } else { [] }
  let types = [Alias(name:, type: parse_type(aliases.get(name)?.type)?, doc: aliases.get(name)?.doc) for name in names]
  Ok(Service(capabilities:, types:))
}

type Pair = {key: Int, value: Int}

type Node = {
  column: Int,
  end_column: Int,
  end_line: Int,
  entries: List[Pair],
  items: List[Int],
  kind: Str,
  line: Int,
  style: Str,
  text: Str,
}

pure member(nodes: List[Node], at: Int, key: Str) -> Result[Int, Error] {
  for pair in nodes[at].entries {
    return Ok(pair.value) when nodes[pair.key].text == key
  }
  Err(error.failure(f"task.json has no {key} where the bindings expect one"))
}

pure input_order(nodes: List[Node], index: Int) -> Result[List[Str], Error] {
  let listed = member(nodes, 0, "capabilities")?
  let input = member(nodes, nodes[listed].items[index], "input")?
  Ok([nodes[pair.key].text for pair in nodes[input].entries])
}

pure effect_note(capability: Capability) -> Str {
  if capability.effect == "read" {
    "read"
  } else if capability.idempotent {
    "write, idempotent"
  } else {
    "write, not idempotent"
  }
}

pure xsh_name(id: Str) -> Str {
  id.replace(".", with: "_")
}

pure ts_name(id: Str) -> Str {
  let parts = id.replace("_", with: ".").split(".")
  var name = parts[0]
  for part in parts[1..] {
    name += part[..1].upper() + part[1..]
  }
  name
}

pure xsh_signature(capability: Capability) -> Str {
  let params = [@[f"{field.name}: {field.type.xsh}" for field in capability.input], "timeout: Duration = 10s"]
  f"export proc {xsh_name(capability.id)}({params.join(", ")}) -> Result[{capability.output.xsh}, Error]"
}

pure xsh_input_literal(capability: Capability) -> Str {
  if capability.input.is_empty() {
    "json.decode(\"{}\")?"
  } else {
    "{" + [field.name for field in capability.input].join(", ") + "}"
  }
}

pure text_of(lines: List[Str]) -> Str {
  pytext.rstrip(lines.join("\n")) + "\n"
}

## bindings.xsh_declarations: the exported declarations of svc.xsh, as the prompt shows them.
export pure xsh_declarations(service: Service) -> Str {
  var lines = [f"## {ERROR_DOC}", "export error ServiceError = " + KINDS.join(" | "), ""]
  for alias in service.types {
    lines += [f"## {alias.doc}", f"export type {alias.name} = {alias.type.xsh}", ""]
  }
  for capability in service.capabilities {
    lines += [f"## {capability.description} Effect: {effect_note(capability)}.", xsh_signature(capability), ""]
  }
  text_of(lines)
}

## bindings.BEHAVIOR_NOTES: how the fixture service behaves, one note per item.
export pure behavior_notes() -> List[Str] {
  [
    "Every operation is one call to a local fixture service. A failed call carries a kind: \x60Timeout\x60, \x60Unavailable\x60, \x60RateLimited\x60, \x60NotFound\x60, \x60PermissionDenied\x60, \x60Invalid\x60, \x60Conflict\x60, or \x60Failed\x60, and a message. \x60Timeout\x60, \x60Unavailable\x60 and \x60RateLimited\x60 are transient; the others are not.",
    f"A call that has not answered within its timeout (default {DEFAULT_TIMEOUT_MS / 1000} seconds) is abandoned and fails with \x60Timeout\x60.",
    "An operation marked \x60read\x60 has no effect and may be repeated. An operation marked \x60write\x60 changes the service's state; repeating a write that already took effect fails with \x60Conflict\x60.",
    "An input the operation does not accept fails with \x60Invalid\x60, and the message says so.",
  ]
}

## svc.xsh for a shared task.
export pure xsh_module(service: Service) -> Str {
  let kinds = [f"    \"{kind}\" => ServiceError.{kind}(message)" for kind in KINDS[..-1]].join("\n")
  var lines = [
    "##! Bindings for this task's fixture service.",
    "",
    f"## {ERROR_DOC}",
    "export error ServiceError = " + KINDS.join(" | "),
    "",
  ]
  for alias in service.types {
    lines += [f"## {alias.doc}", f"export type {alias.name} = {alias.type.xsh}", ""]
  }
  lines += [
    "type Reply = {kind: Str, message: Str}",
    "",
    "pure failure(kind: Str, message: Str) -> ServiceError {",
    "  match kind {",
    kinds,
    "    else => ServiceError.Failed(message)",
    "  }",
    "}",
    "",
    "proc call(operation: Str, input: Any, timeout: Duration) -> Result[Any] {",
    "  let request = {",
    "    method: \"POST\",",
    "    url: f\"http://127.0.0.1:" + f"{SERVICE_PORT}" + "/call/{operation}\",",
    "    headers: [{name: \"content-type\", value: \"application/json\"}],",
    "    body: bytes.from_text(json.encode(input)?),",
    "    timeout: timeout,",
    "    fail_status: false,",
    "  }",
    "  let response = match net.request(request) {",
    "    Ok(answer) => answer",
    "    Err(is Timeout) => {",
    "      return Err(ServiceError.Timeout(f\"{operation} did not answer within {timeout}\"))",
    "    }",
    "    Err(error) => {",
    "      return Err(ServiceError.Unavailable(f\"{operation}: {error.message}\"))",
    "    }",
    "  }",
    "  let decoded = json.decode(response.body.utf8()?)?",
    "  if response.status == 200 {",
    "    return json.get(decoded, [\"output\"])",
    "  }",
    "  let reply = decoded.require(Reply)?",
    "  Err(failure(reply.kind, reply.message))",
    "}",
    "",
  ]
  for capability in service.capabilities {
    lines += [
      f"## {capability.description} Effect: {effect_note(capability)}.",
      xsh_signature(capability) + " {",
      f"  call(\"{capability.id}\", {xsh_input_literal(capability)}, timeout)?.require({capability.output.xsh})",
      "}",
      "",
    ]
  }
  text_of(lines)
}

pure ts_input(capability: Capability) -> Str {
  if capability.input.is_empty() {
    "input: Record<string, never> = {}"
  } else {
    "input: { " + [f"{field.name}: {field.type.ts}" for field in capability.input].join("; ") + " }"
  }
}

## bindings.ts_declarations: the exported declarations of svc.mts, as the prompt shows them.
export pure ts_declarations(service: Service) -> Str {
  let kinds = [f"\"{kind}\"" for kind in KINDS].join(" | ")
  var lines = [
    f"export type ServiceErrorKind = {kinds};",
    f"/** {ERROR_DOC} */",
    "export declare class ServiceError extends Error {",
    "  readonly kind: ServiceErrorKind;",
    "}",
    f"/** \x60timeoutMs\x60 defaults to {DEFAULT_TIMEOUT_MS}. */",
    "export type CallOptions = { timeoutMs?: number };",
    "",
  ]
  for alias in service.types {
    lines += [f"/** {alias.doc} */", f"export type {alias.name} = {alias.type.ts};", ""]
  }
  for capability in service.capabilities {
    let signature = f"export declare function {ts_name(capability.id)}({ts_input(capability)}, options?: CallOptions): Promise<{capability.output.ts}>"
    lines += [f"/** {capability.description} Effect: {effect_note(capability)}. */", signature.replace(" = {}", with: "") + ";", ""]
  }
  text_of(lines)
}

## svc.mts for a shared task.
export pure ts_module(service: Service) -> Result[Str, Error] {
  let kinds = [f"\"{kind}\"" for kind in KINDS].join(" | ")
  let schemas = [f"{quoted(alias.name)?}: {alias.type.schema}" for alias in service.types].join(", ")
  var lines = [
    f"export type ServiceErrorKind = {kinds};",
    "const KINDS: readonly string[] = [" + [f"\"{kind}\"" for kind in KINDS].join(", ") + "];",
    "",
    f"/** {ERROR_DOC} */",
    "export class ServiceError extends Error {",
    "  readonly kind: ServiceErrorKind;",
    "  constructor(kind: ServiceErrorKind, message: string) {",
    "    super(message);",
    "    this.name = \"ServiceError\";",
    "    this.kind = kind;",
    "  }",
    "}",
    "",
    f"/** `timeoutMs` defaults to {DEFAULT_TIMEOUT_MS}. */",
    "export type CallOptions = { timeoutMs?: number };",
    "",
  ]
  for alias in service.types {
    lines += [f"/** {alias.doc} */", f"export type {alias.name} = {alias.type.ts};", ""]
  }
  lines += [
    "type Schema = string | { ref: string } | { list: Schema } | { optional: Schema } | { record: [string, Schema][] };",
    "const SCHEMAS: Record<string, Schema> = {" + schemas + "};",
    "",
  ]
  lines += TS_RUNTIME.split("\n")
  for capability in service.capabilities {
    let output = capability.output.ts
    lines += [
      f"/** {capability.description} Effect: {effect_note(capability)}. */",
      f"export async function {ts_name(capability.id)}({ts_input(capability)}, options?: CallOptions): Promise<{output}>" + " {",
      f"  return (await call(\"{capability.id}\", input, options, {capability.output.schema})) as {output};",
      "}",
      "",
    ]
  }
  Ok(text_of(lines))
}

## The fixture service's spec.json for one variant's scripted responses, given as JSON text.
export pure service_spec(service: Service, responses: Str) -> Result[Str, Error] {
  let capabilities = [{id: capability.id, effect: capability.effect} for capability in service.capabilities]
  Ok("{\"capabilities\": " + json.encode(capabilities)? + ", \"responses\": " + responses + "}")
}
