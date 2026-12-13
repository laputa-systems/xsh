const separators = rx"[ _]+"
const upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
const lowered = "abcdefghijklmnopqrstuvwxyz"

pure normalize(name: Str) -> Str {
  let parts = name.split(".")
  let extension = if parts.len() >= 2 { "." + parts[parts.len() - 1] } else { "" }
  let stem = name.byte_slice(0, name.byte_len() - extension.byte_len())
  separators.replace((stem + extension).translate(upper, lowered), with: "-")
}

let entries = fs.children(p"/work/inbox")? |> collect()
var taken = [entry.name for entry in entries]
var skipped = 0

for entry in entries |> sort-by .name {
  if entry.kind != "file" or entry.name.starts_with(".") {
    continue
  }

  let new = normalize(entry.name)
  if new == entry.name {
    continue
  }

  if new in taken {
    print f"skip {entry.name} -> {new}"
    skipped += 1
  } else {
    entry.path.rename(to: fp"/work/inbox/{new}")?
    taken += [new]
    print f"rename {entry.name} -> {new}"
  }
}

if skipped > 0 {
  exit 4
}
