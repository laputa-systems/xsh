proc visit(dir: Path, rel: Str, inherited_protection: Bool, is_root: Bool, dry_run: Bool) -> Bool {
  let entries = fs.children(dir, stat: true)? |> sort-by .name

  var has_keep = false
  for entry in entries {
    if entry.name == ".keep" and entry.kind == "file" {
      has_keep = true
    }
  }

  let protected = inherited_protection or has_keep
  if protected and !is_root {
    false
  } else {
    var has_survivor = false

    for entry in entries {
      if entry.kind == "dir" {
        let child_rel = if rel == "" { entry.name } else { f"{rel}/{entry.name}" }
        let child_removed = visit(entry.path, child_rel, protected, false, dry_run)?
        if !child_removed {
          has_survivor = true
        }
      } else {
        has_survivor = true
      }
    }

    if is_root or has_survivor {
      false
    } else {
      if dry_run {
        print f"would remove {rel}"
      } else {
        entry_path_placeholder
      }
      true
    }
  }
}

var dry_run = false
var root_text: Str? = null

if args.len() == 1 and !args[0].starts_with("-") {
  root_text = args[0]
} else if args.len() == 2 and args[0] == "--dry-run" {
  dry_run = true
  root_text = args[1]
} else {
  eprint "usage: main.xsh [--dry-run] ROOT"
  exit 2
}

let root_word = root_text ?? ""
let root = root_word as Path

if !root.exists()? {
  eprint "usage: main.xsh [--dry-run] ROOT"
  exit 2
}
if !root.is_dir()? {
  eprint "usage: main.xsh [--dry-run] ROOT"
  exit 2
}

let ignored = visit(root, "", false, true, dry_run)?
