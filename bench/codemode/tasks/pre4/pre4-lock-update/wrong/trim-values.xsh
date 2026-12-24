const name_form = rx"^[A-Za-z0-9_.-]+$"

type Pin = {name: Str, value: Str, index: Int}

type Update = {name: Str, old: Str, new: Str, index: Int}

type Refusal = {line: Str, reason: Str}

var lock_lines = p"/work/lock.txt".read_text()?.split("\n")
var pins: Map[Pin] = {}
for i in range(lock_lines.len()) {
  let parts = lock_lines[i].split("=", 1)
  if parts.len() == 2 and name_form.matches(parts[0]) {
    pins = pins.set(parts[0], Pin(name: parts[0], value: parts[1], index: i))
  }
}

var accepted: List[Update] = []
var accepted_names: List[Str] = []
var refusals: List[Refusal] = []
for line in p"/work/updates.txt".read_text()?.split("\n") {
  if line == "" {
    continue
  }

  let parts = line.split("=", 1)
  if parts.len() != 2 or ! name_form.matches(parts[0]) {
    refusals += [Refusal(line: line, reason: "malformed")]
    continue
  }

  let name = parts[0]
  match pins.get(name) {
    Ok(found) => {
      if name in accepted_names {
        refusals += [Refusal(line: line, reason: "repeated")]
      } else {
        accepted_names += [name]
        accepted += [Update(name: name, old: found.value, new: parts[1].trim(), index: found.index)]
      }
    }
    Err(_) => refusals += [Refusal(line: line, reason: "unknown")]
  }
}

if ! refusals.is_empty() {
  for refusal in refusals {
    eprint f"refused {refusal.line} {refusal.reason}"
  }
  exit 2
}

for update in accepted {
  lock_lines[update.index] = f"{update.name}={update.new}"
}

p"/work/lock.txt".write_atomic(lock_lines.join("\n"))?
for update in accepted {
  print f"{update.name} {update.old} -> {update.new}"
}
