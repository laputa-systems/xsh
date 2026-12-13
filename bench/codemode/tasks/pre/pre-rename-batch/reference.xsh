const separators = rx"[ _-]+"
const edge_dashes = rx"^-+|-+$"
const upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
const lowered = "abcdefghijklmnopqrstuvwxyz"

type Rename = {old: Str, new: Str}

pure ascii_lower(text: Str) -> Str {
  text.translate(upper, lowered)
}

pure normalize(name: Str) -> Str {
  let parts = name.split(".")
  let tail = parts[parts.len() - 1]
  let head = if parts.len() >= 2 { name.byte_slice(0, name.byte_len() - tail.byte_len() - 1) } else { "" }
  let has_extension = tail != "" and head != ""
  let stem = if has_extension { head } else { name }
  let extension = if has_extension { "." + tail } else { "" }
  let core = edge_dashes.replace(separators.replace(ascii_lower(stem), with: "-"), with: "")
  if core == "" {
    return name
  }

  core + ascii_lower(extension)
}

let inbox = p"/work/inbox"
let entries = fs.children(inbox)? |> collect()
let taken = [e.name for e in entries]
var renames: List[Rename] = []
for entry in entries |> where { .kind == "file" } |> sort-by .name {
  let new = normalize(entry.name)
  if new != entry.name {
    renames += [Rename(old: entry.name, new:)]
  }
}

var refused = false
var targets: List[Str] = []
for rename in renames {
  if rename.new in taken or rename.new in targets {
    eprint f"cannot rename {rename.old}: {rename.new} would clash"
    refused = true
  }

  targets += [rename.new]
}

if refused {
  exit 2
}

for rename in renames {
  fp"/work/inbox/{rename.old}".rename(to: fp"/work/inbox/{rename.new}")?
  print f"{rename.old} -> {rename.new}"
}
