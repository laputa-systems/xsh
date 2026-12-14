use svc

pure kind_of(failure: Error) -> Str {
  match failure {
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

pure retryable(failure: Error) -> Bool {
  failure is (svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.RateLimited {..})
}

let chunk = args[0].parse_int_decimal()?
let file = p"/work/payload.txt"
let text = file.read_text()?
let size = text.byte_len()

let session = match svc.uploads_open("payload.txt", size) {
  Ok(found) => found
  Err(failure) => {
    eprint kind_of(failure)
    exit 5
  }
}

var committed = 0
var failures = 0
while committed < size {
  let length = if size - committed < chunk { size - committed } else { chunk }
  match svc.uploads_append(session.id, committed, text.byte_slice(committed, length)) {
    Ok(ack) => {
      committed = ack.committed
      failures = 0
    }
    Err(failure) => {
      failures += 1
      if ! retryable(failure) or failures == 3 {
        eprint kind_of(failure)
        exit 5
      }

      match svc.uploads_status(session.id) {
        Ok(state) => {
          committed = state.committed
        }
        Err(lookup) => {
          eprint kind_of(lookup)
          exit 5
        }
      }
    }
  }
}

let done = match svc.uploads_finish(session.id) {
  Ok(found) => found
  Err(failure) => {
    eprint kind_of(failure)
    exit 5
  }
}

let digest = hash.sha256(file)?.hex()
if done.size != size or done.sha256 != digest {
  eprint "checksum mismatch"
  exit 4
}

print f"uploaded {size} {digest}"
