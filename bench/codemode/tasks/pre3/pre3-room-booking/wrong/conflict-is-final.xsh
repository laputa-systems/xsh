use svc

type Booking = {id: Str, start: Int, end: Int}

type Assignment = {id: Str, room: Str, reservation: Str}

type Failure = {id: Str, kind: Str}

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

var rooms: List[Str] = []
for raw in p"/work/rooms.txt".read_text()?.lines() {
  let name = raw.trim()
  if name != "" and name not in rooms {
    rooms += [name]
  }
}

let bookings = json.read(p"/work/bookings.json")?.require(List[Booking])?
var held: Map[List[Booking]] = {}
for room in rooms {
  held[room] = []
}

var assigned: List[Assignment] = []
var unassigned: List[Str] = []
var failed: List[Failure] = []

for booking in bookings {
  var settled = false
  for room in rooms {
    let clash = held[room] |> any { .start < booking.end and booking.start < .end }
    if clash {
      continue
    }

    match svc.rooms_reserve(room, booking.id, booking.start, booking.end) {
      Ok(made) => {
        held[room] = held[room] + [booking]
        assigned += [Assignment(id: booking.id, room:, reservation: made.id)]
        settled = true
      }
      Err(error) => {
        if kind_of(error) != "Conflict" {
          failed += [Failure(id: booking.id, kind: kind_of(error))]
        } else {
          unassigned += [booking.id]
        }

        settled = true
      }
    }

    if settled {
      break
    }
  }

  if ! settled {
    unassigned += [booking.id]
  }
}

print (json.encode({assigned: assigned, unassigned: unassigned, failed: failed})?)
if ! unassigned.is_empty() or ! failed.is_empty() {
  exit 4
}
