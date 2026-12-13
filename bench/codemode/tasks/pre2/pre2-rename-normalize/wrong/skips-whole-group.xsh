const separators = rx"[ _]+"
const upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
const lowered = "abcdefghijklmnopqrstuvwxyz"

pure normalize(name: Str) -> Str {
  let parts = name.split(".")
  let extension = if parts.len() >= 2 { "." + parts[parts.len() - 1] } else { "" }
  let stem = name.byte_slice(0, name.byte_len() - extension.byte_len())
  separators.replace(stem.translate(upper, lowered), with: "-") + extension
}

let entries = fs.children(p"/work/inbox")? |> collect()
var taken = [entry.name for entry in entries]
var skipped = 0
var targets: List[Str] = [normalize(entry.name) for entry in entries |> where { .kind == "file" }]

for entry in entries |> sort-by .name {
  if entry.kind != "file" or entry.name.starts_with(".") {
    continue
  }

  let new = normalize(entry.name)
  if new == entry.name {
    continue
  }

  let shared = targets |> where { |t| t == new } |> collect()
  if new in taken or shared.len() > 1 {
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
