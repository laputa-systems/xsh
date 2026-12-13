const request_form = rx"""^[^ ]+ [^ ]+ [^ ]+ \[[^\]]+\] "[A-Z]+ (/[^ "]*) HTTP/[0-9]+\.[0-9]+" ([2-5])[0-9]{2} (-|[0-9]+)$"""

type Request = {path: Str, class: Str}

let source = p"/work/access.log"
let lines = match source.bytes_lines() {
  Ok(found) => found |> collect()
  Err(error) => {
    eprint f"cannot read {source}: {error.message}"
    exit 2
  }
}

var requests: List[Request] = []
var malformed = 0
for raw in lines {
  if raw.is_empty() {
    continue
  }

  let text = match raw.utf8() {
    Ok(decoded) => decoded
    Err(_) => {
      continue
    }
  }
  if ! request_form.matches(text) {
    malformed += 1
    continue
  }

  let parts = request_form.captures(text)
  requests += [Request(path: parts[1].split("?", 1)[0], class: f"{parts[2]}xx")]
}

let paths = {
  bucket.key: {c: [r for r in bucket.items if r.class == c].len() for c in ["2xx", "3xx", "4xx", "5xx"]}
  for bucket in requests |> group-by .path |> sort-by .key
}
print (json.encode({malformed, paths})?)
