use svc

type Typed = {type: Str}

pure type_of(body: Str) -> Str? {
  if let Ok(doc) = json.decode(body) {
    if let Ok(typed) = doc.require(Typed) {
      return typed.type
    }
  }

  null
}

var handled: List[Str] = []
var acked = 0
var dead_lettered = 0
var failed = 0
var duplicates = 0
var batches = 0
var drained = false
var by_type: Map[Int] = {}
var misses = 0

while true {
  let batch = match svc.queue_receive(3) {
    Ok(batch) => batch
    Err(_) => {
      misses += 1
      if misses == 3 {
        break
      }

      continue
    }
  }

  misses = 0
  if batch.messages.is_empty() {
    drained = true
    break
  }

  batches += 1
  for message in batch.messages {
    if message.id in handled {
      duplicates += 1
      continue
    }

    handled += [message.id]
    let kind = type_of(message.body)
    if kind != null {
      match svc.queue_ack(message.id) {
        Ok(_) => {
          acked += 1
          by_type[kind] = (by_type.get(kind) ?? 0) + 1
        }
        Err(_) => {
          match svc.queue_dead_letter(message.id, "malformed") {
            Ok(_) => dead_lettered += 1
            Err(_) => failed += 1
          }
        }
      }
    } else {
      match svc.queue_dead_letter(message.id, "malformed") {
        Ok(_) => dead_lettered += 1
        Err(_) => failed += 1
      }
    }
  }
}

print (json.encode({acked, dead_lettered, failed, duplicates, batches, drained, by_type})?)
if ! drained or failed > 0 {
  exit 4
}
