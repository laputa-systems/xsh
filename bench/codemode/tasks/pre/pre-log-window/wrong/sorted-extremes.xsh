const entry = rx"^([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,3})?Z (DEBUG|INFO|WARN|ERROR) .+$"
const bound = rx"^([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,3})?Z$"

type Seen = {at: Str, text: Str}

pure instant(parts: List[Str]) -> Str {
  let digits = parts[2].replace(".", with: "")
  f"{parts[1]}.{(digits + "000").byte_slice(0, 3)}"
}

var start: Str? = null
var end: Str? = null
var next = 0
while next < args.len() {
  let name = args[next]
  let value = args.get(next + 1) ?? ""
  if (name != "--start" and name != "--end") or ! bound.matches(value) {
    eprint "usage: logwindow [--start TIME] [--end TIME], TIME as YYYY-MM-DDTHH:MM:SS[.fff]Z"
    exit 2
  }

  if name == "--start" {
    start = instant(bound.captures(value))
  } else {
    end = instant(bound.captures(value))
  }

  next += 2
}

var counts: Map[Int] = {DEBUG: 0, INFO: 0, WARN: 0, ERROR: 0}
var skipped = 0
var first: Seen? = null
var last: Seen? = null

for line in io.stdin_text()?.lines() {
  if ! entry.matches(line) {
    skipped += 1
    continue
  }

  let parts = entry.captures(line)
  let at = instant(parts)
  if (start != null and at < start) or (end != null and at >= end) {
    continue
  }

  counts[parts[3]] = (counts.get(parts[3]) ?? 0) + 1
  let text = line.split(" ", 1)[0]
  if first == null or text < first.text {
    first = Seen(at:, text:)
  }

  if last == null or text >= last.text {
    last = Seen(at:, text:)
  }
}

let report = {counts, kept: counts.values() |> sum(), skipped, first: first?.text, last: last?.text}
print (json.encode(report)?)
