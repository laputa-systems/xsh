use svc

type QueueRow = {id: Str, pending: Int, limit: Int}
type Move = {from: Str, to: Str}
type Failed = {from: Str, to: Str, kind: Str}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout => "Timeout"
    svc.ServiceError.Unavailable => "Unavailable"
    svc.ServiceError.RateLimited => "RateLimited"
    svc.ServiceError.NotFound => "NotFound"
    svc.ServiceError.PermissionDenied => "PermissionDenied"
    svc.ServiceError.Invalid => "Invalid"
    svc.ServiceError.Conflict => "Conflict"
    else => "Failed"
  }
}

pure pick(queues: List[QueueRow], want_source: Bool) -> Int {
  var best = -1
  var score = 0
  for i in range(queues.len()) {
    let amount = if want_source {
      if queues[i].pending > queues[i].limit { queues[i].pending } else { 0 }
    } else {
      queues[i].limit - queues[i].pending
    }
    if amount <= 0 {
      continue
    }
    if best < 0 {
      best = i
      score = amount
    } else if amount > score {
      best = i
      score = amount
    } else if amount == score and queues[i].id < queues[best].id {
      best = i
      score = amount
    }
  }
  best
}

let pool = args[0]
var queues: List[QueueRow] = [
  QueueRow(id: q.id, pending: q.pending, limit: q.limit) for q in svc.queues_list(pool)?
]
var moved: List[Move] = []
var failed: Failed? = null
while true {
  let source_index = pick(queues, true)
  if source_index < 0 {
    break
  }
  let dest_index = pick(queues, false)
  let from_id = queues[source_index].id
  let to_id = queues[dest_index].id
  match svc.queues_move(from_id, to_id) {
    Ok(_) => {
      let source = queues[source_index]
      let dest = queues[dest_index]
      queues[source_index] = QueueRow(id: source.id, pending: source.pending - 1, limit: source.limit)
      queues[dest_index] = QueueRow(id: dest.id, pending: dest.pending + 1, limit: dest.limit)
      moved += [Move(from: from_id, to: to_id)]
    }
    Err(error) => {
      failed = Failed(from: from_id, to: to_id, kind: kind_of(error))
      break
    }
  }
}
print (json.encode({moved: moved, failed: failed})?)
if failed != null {
  exit 4
}
