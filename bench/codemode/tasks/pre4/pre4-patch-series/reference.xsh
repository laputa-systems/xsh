var listed: Map[Int] = {}
for line in fp"/work/series".read_text()?.lines() {
  let name = line.trim()
  if name.is_empty() or name.starts_with("#") {
    continue
  }

  listed = listed.set(name, (listed.get(name) ?? 0) + 1)
}

var files: Map[Int] = {}
for entry in fs.children(p"/work/patches")? {
  if entry.kind == "file" {
    files = files.set(entry.name, entry.size)
  }
}

var lines: List[Str] = []

var duplicates: List[Str] = []
for name in listed.keys() {
  if (listed.get(name) ?? 0) > 1 {
    duplicates += [name]
  }
}
for name in duplicates |> sort-by { |item| item } {
  lines += [f"duplicate {name}"]
}

var missing: List[Str] = []
for name in listed.keys() {
  if ! (name in files.keys()) {
    missing += [name]
  }
}
for name in missing |> sort-by { |item| item } {
  lines += [f"missing {name}"]
}

var unlisted: List[Str] = []
for name in files.keys() {
  if ! (name in listed.keys()) {
    unlisted += [name]
  }
}
for name in unlisted |> sort-by { |item| item } {
  lines += [f"unlisted {name}"]
}

var empty: List[Str] = []
for name in files.keys() {
  if (files.get(name) ?? -1) == 0 {
    empty += [name]
  }
}
for name in empty |> sort-by { |item| item } {
  lines += [f"empty {name}"]
}

for line in lines {
  print $line
}
if ! lines.is_empty() {
  exit 4
}
