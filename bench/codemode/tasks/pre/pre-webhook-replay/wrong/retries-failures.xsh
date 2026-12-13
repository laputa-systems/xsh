use svc

type Delivery = {id: Str, endpoint: Str, attempts: Int}

const give_up = 5

pure parse(line: Str) -> Delivery? {
  if let Ok(doc) = json.decode(line) {
    if let Ok(delivery) = doc.require(Delivery) {
      return delivery
    }
  }

  null
}

pure outcome_of(result: Result[svc.Replay, Error]) -> Str {
  match result {
    Ok(receipt) => if receipt.status >= 200 and receipt.status <= 299 { "replayed" } else { "failed" }
    Err(svc.ServiceError.Conflict {..}) => "replayed"
    Err(svc.ServiceError.NotFound {..}) => "dropped"
    Err(_) => "failed"
  }
}

proc replay_until_settled(delivery: Delivery) -> Str {
  var verdict = outcome_of(svc.webhooks_replay(delivery.id, delivery.endpoint))
  var tries = 1
  while verdict == "failed" and tries < 3 {
    verdict = outcome_of(svc.webhooks_replay(delivery.id, delivery.endpoint))
    tries += 1
  }

  verdict
}

let failed = p"/work/failed.jsonl"
let done = p"/work/replayed.txt"
var kept: List[Str] = []
var replayed: List[Str] = []
var dropped = 0
var paused: Map[Bool] = {}

for line in failed.read_text()?.lines() {
  if line.trim().is_empty() {
    continue
  }

  let delivery = parse(line)
  if delivery == null or delivery.attempts >= give_up {
    kept += [line]
    continue
  }

  if delivery.endpoint not in paused.keys() {
    paused[delivery.endpoint] = match svc.endpoints_state(delivery.endpoint) {
      Ok(state) => state.paused
      Err(_) => true
    }
  }

  if paused[delivery.endpoint] {
    kept += [line]
    continue
  }

  match replay_until_settled(delivery) {
    "replayed" => replayed += [delivery.id]
    "dropped" => dropped += 1
    else => kept += [json.encode(json.set(json.decode(line)?, ["attempts"], delivery.attempts + 1)?)?]
  }
}

if ! replayed.is_empty() {
  let earlier = if done.exists() ?? false { done.read_text()? } else { "" }
  done.write(earlier + [f"{id}\n" for id in replayed].join(""))?
}

failed.write_atomic([f"{line}\n" for line in kept].join(""))?
print f"replayed={replayed.len()} dropped={dropped} kept={kept.len()}"
if ! kept.is_empty() {
  exit 4
}
