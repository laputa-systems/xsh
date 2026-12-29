use svc

type Stop = {batch: Int, kind: Str}

const digits_rx = rx"^[0-9]+$"

proc load_upstream() -> Result[List[svc.Package], Error] {
  let text = p"/work/upstream.json".read_text()?
  let value = json.decode(text)?
  value.require(List[svc.Package])
}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    else => "Failed"
  }
}

if args.len() != 2 or ! digits_rx.matches(args[1]) {
  eprint "usage: mirror-verify MIRROR BATCH"
  exit 2
}

let mirror = args[0]
let batch = args[1].parse_int() ?? 0
if batch < 1 {
  eprint "usage: mirror-verify MIRROR BATCH"
  exit 2
}

let upstream = match load_upstream() {
  Ok(found) => found
  Err(_) => {
    eprint "cannot read upstream index"
    exit 2
  }
}

var mirrored: List[svc.Package] = []
var offset = 0
var reading = true
while reading {
  match svc.mirror_packages(mirror, offset, 3) {
    Ok(page) => {
      mirrored += page
      if page.len() < 3 {
        reading = false
      } else {
        offset += 3
      }
    }
    Err(_) => {
      eprint "cannot list mirror"
      exit 5
    }
  }
}

var present: Map[svc.Package] = {}
for item in mirrored {
  present = present.set(item.name, item)
}

var differing: List[svc.Package] = []
for item in upstream {
  var same = false
  match present.get(item.name) {
    Ok(other) => {
      same = other.version == item.version and other.sha256 == item.sha256
    }
    Err(_) => {}
  }
  if ! same {
    differing += [item]
  }
}

let ordered = differing |> sort-by { |item| item.name }
var requested: List[Str] = []
var stopped: Stop? = null
var index = 0
while index < ordered.len() {
  let end = if index + batch < ordered.len() { index + batch } else { ordered.len() }
  let chunk = ordered[index..end]
  let number = index / batch + 1
  match svc.mirror_resync(mirror, chunk) {
    Ok(_) => {
      for item in chunk {
        requested += [item.name]
      }
    }
    Err(error) => {
      if stopped == null {
        stopped = Stop(batch: number, kind: kind_of(error))
      }
    }
  }
  index = end
}

print (json.encode({requested: requested, stopped: stopped})?)
if stopped != null {
  exit 5
}
