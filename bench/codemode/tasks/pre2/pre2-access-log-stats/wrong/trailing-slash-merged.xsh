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

  let text = raw.utf8() ?? ""
  if ! request_form.matches(text) {
    malformed += 1
    continue
  }

  let parts = request_form.captures(text)
  var target = parts[1].split("?", 1)[0]
  if target.byte_len() > 1 and target.ends_with("/") {
    target = target.byte_slice(0, target.byte_len() - 1)
  }

  requests += [Request(path: target, class: f"{parts[2]}xx")]
}

let paths = {
  bucket.key: {c: [r for r in bucket.items if r.class == c].len() for c in ["2xx", "3xx", "4xx", "5xx"]}
  for bucket in requests |> group-by .path |> sort-by .key
}
print (json.encode({malformed, paths})?)
