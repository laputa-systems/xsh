type Entry = {rel: Str, content: Str}

## Every file and symbolic link below root, with a text that is equal exactly when their contents are.
proc entries(root: Path) -> Result[List[Entry]] {
  var found: List[Entry] = []
  for item in fs.walk(root, gitignore: false, hidden: true, stat: false)? {
    let rel = f"{item.path.strip_prefix(root)?}"
    if item.kind == "symlink" {
      found += [Entry(rel:, content: f"link:{item.path.readlink()?}")]
    } else if item.kind == "file" {
      found += [Entry(rel:, content: f"file:{item.path.read_bytes()?.sha256().hex()}")]
    }
  }

  Ok(found)
}

let left = p"/work/a"
let right = p"/work/b"
if ! (left.is_dir() ?? false) or ! (right.is_dir() ?? false) {
  eprint "both /work/a and /work/b must be directories"
  exit 2
}

let before = {e.rel: e.content for e in entries(left)?}
let after = {e.rel: e.content for e in entries(right)?}
let paths = [k for k in before.keys()] + [k for k in after.keys() if (before.get(k) ?? "") == ""] |> sort() |> collect()

var removed: List[Str] = []
var added: List[Str] = []
var changed: List[Str] = []
for rel in paths {
  let old = before.get(rel) ?? ""
  let new = after.get(rel) ?? ""
  if new == "" {
    removed += [f"- {rel}"]
  } else if old == "" {
    added += [f"+ {rel}"]
  } else if old != new {
    changed += [f"~ {rel}"]
  }
}

for line in removed + added + changed {
  print $line
}

let reported = removed.len() + added.len() + changed.len()

if reported > 0 {
  exit 4
}
