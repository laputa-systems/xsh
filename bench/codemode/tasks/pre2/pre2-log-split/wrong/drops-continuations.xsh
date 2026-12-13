const stamp = rx"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}"

var days: Map[List[Str]] = {}
var current = ""
var orphans = 0
var rows = p"/work/app.log".read_text()?.split("\n")
if rows[rows.len() - 1] == "" {
  rows = rows[0..rows.len() - 1]
}

for line in rows {
  if stamp.matches(line) {
    current = line.byte_slice(0, 10)
  }

  if ! stamp.matches(line) {
    continue
  }

  if current == "" {
    orphans += 1
    continue
  }

  days[current] = (days.get(current) ?? []) + [line]
}

p"/work/days".mkdir(parents: true)?
var written = 0
var unchanged = 0
for day in days.keys() {
  let lines = days.get(day)?
  let body = [line + "\n" for line in lines].join()
  let target = fp"/work/days/{day}.log"
  if (target.is_file() ?? false) and (target.read_text() ?? "") == body {
    unchanged += 1
    print f"unchanged {day} {lines.len()}"
  } else {
    target.write_atomic(body)?
    written += 1
    print f"written {day} {lines.len()}"
  }
}

print f"{written} written, {unchanged} unchanged"
if orphans > 0 {
  eprint f"orphaned {orphans}"
}
