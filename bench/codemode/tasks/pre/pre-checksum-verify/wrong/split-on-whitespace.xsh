type Entry = {digest: Str, name: Str}

const well_formed = rx"^([0-9a-fA-F]{64}) [ *](.+)$"

let list = p"/work/SHA256SUMS"
let text = match list.read_text() {
  Ok(text) => text
  Err(error) => {
    eprint f"cannot read {list}: {error.message}"
    exit 2
  }
}

var entries: List[Entry] = []
var bad = false
let lines = text.lines()
for index in range(lines.len()) {
  let line = lines[index]
  if line.trim().is_empty() {
    continue
  }

  let parts = well_formed.captures(line)
  if parts.len() == 3 {
    let words = line.trim().split(" ")
    entries += [Entry(digest: parts[1].lower(), name: words[words.len() - 1])]
  } else {
    eprint f"SHA256SUMS line {index + 1}: not a checksum line"
    bad = true
  }
}

if bad {
  exit 2
}

var ok = 0
var failed = 0
var missing = 0
for entry in entries {
  let file = fp"/work/{entry.name}"
  let state = if ! file.exists()? or ! file.is_file()? {
    missing += 1
    "MISSING"
  } else if file.read_bytes()?.sha256().hex() == entry.digest {
    ok += 1
    "OK"
  } else {
    failed += 1
    "FAILED"
  }

  print f"{state} {entry.name}"
}

print f"ok={ok} failed={failed} missing={missing}"
if failed > 0 or missing > 0 {
  exit 4
}
