type Member = {name: Str, size: Int}

if args.len() != 0 {
  eprint "expected no arguments"
  exit 2
}

let data = p"/work/input.a".read_bytes()?
let signature = bytes.from_text("!<arch>\n")
if !data.starts_with(signature) {
  eprint "invalid archive signature"
  exit 2
}

let total = data.len()
var offset = 8
var members: List[Member] = []

while offset < total {
  if total - offset < 60 {
    eprint "incomplete member header"
    exit 2
  }

  let trailer = offset + 58
  if (data.byte_at(trailer) ?? -1) != 96 or (data.byte_at(trailer + 1) ?? -1) != 10 {
    eprint "invalid member header trailer"
    exit 2
  }

  var size = 0
  var digits = 0
  var spaces = false
  for i in range(10) {
    let b = data.byte_at(offset + 48 + i) ?? -1
    if b >= 48 and b <= 57 and !spaces {
      size = size * 10 + b - 48
      digits += 1
    } else if b == 32 {
      spaces = true
    } else {
      eprint "invalid member size"
      exit 2
    }
  }
  if digits == 0 {
    eprint "missing member size"
    exit 2
  }

  let payload = offset + 60
  if size > total - payload {
    eprint "incomplete member payload"
    exit 2
  }

  var next = payload + size
  if size % 2 != 0 {
    if (data.byte_at(next) ?? -1) != 10 {
      eprint "invalid member padding"
      exit 2
    }
    next += 1
  }

  let name_end = offset + 16
  let name_bytes = data[offset..name_end]
  let decoded = name_bytes.utf8()?
  var name = decoded.trim_end()
  if name.ends_with("/") {
    let end = name.byte_len() - 1
    name = name[0..end]
  }
  members += [Member(name: name, size: size)]
  offset = next
}

print (json.encode(members)?)
