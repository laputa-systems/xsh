type Entry = {line: Int, mount: Str, options: List[Str]}

type Requirement = {mount: Str, options: List[Str]}

pure first_entry(entries: List[Entry], mount: Str) -> Entry? {
  var found: Entry? = null
  for entry in entries {
    if entry.mount == mount {
      found = entry
      break
    }
  }
  found
}

var malformed: List[Int] = []
var entries: List[Entry] = []
var number = 0
for line in fp"/work/fstab".read_text()?.lines() {
  number += 1
  let text = line.trim()
  if text.is_empty() or text.starts_with("#") {
    continue
  }

  let fields = text.fields()
  var bad = fields.len() != 6
  if ! bad and ! fields[1].starts_with("/") {
    bad = true
  }
  if ! bad {
    for option in fields[3].split(",") {
      if option.is_empty() {
        bad = true
      }
    }
  }

  if bad {
    malformed += [number]
  } else {
    entries += [Entry(line: number, mount: fields[1], options: fields[3].split(","))]
  }
}

var requirements: List[Requirement] = []
for line in fp"/work/required".read_text()?.lines() {
  let text = line.trim()
  if text.is_empty() or text.starts_with("#") {
    continue
  }

  let fields = text.fields()
  requirements += [Requirement(mount: fields[0], options: fields[1..])]
}

var lines: List[Str] = []
for n in malformed {
  lines += [f"malformed {n}"]
}

var counts: Map[Int] = {}
for entry in entries {
  counts = counts.set(entry.mount, (counts.get(entry.mount) ?? 0) + 1)
}

var duplicates: List[Str] = []
for mount in counts.keys() {
  if (counts.get(mount) ?? 0) > 1 {
    duplicates += [mount]
  }
}
for mount in duplicates |> sort-by { |name| name } {
  lines += [f"duplicate {mount}"]
}

for requirement in requirements |> sort-by { |req| req.mount } {
  let found = first_entry(entries, requirement.mount)
  if found != null {
    for option in requirement.options {
      if ! (option in found.options) {
        lines += [f"wrong-option {requirement.mount} {option}"]
      }
    }
  } else {
    lines += [f"missing {requirement.mount}"]
  }
}

for line in lines {
  print $line
}
if ! lines.is_empty() {
  exit 4
}
