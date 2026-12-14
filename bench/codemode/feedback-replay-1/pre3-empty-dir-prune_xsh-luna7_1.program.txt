proc visit(dir: Path, rel: Str, can_remove: Bool, dry_run: Bool) -> Bool {
  let entries = fs.children(dir, stat: true)? |> sort-by { |entry| entry.name }
  var has_keep = false
  for entry in entries {
    if entry.name == ".keep" and entry.kind == "file" {
      has_keep = true
    }
  }

  if has_keep {
    return false
  }

  var remains = false
  for entry in entries {
    if entry.kind == "dir" {
      let child_rel = if rel == "" { entry.name } else { f"{rel}/{entry.name}" }
      let child_removed = visit(entry.path, child_rel, true, dry_run)?
      if !child_removed {
        remains = true
      }
    } else {
      remains = true
    }
  }

  if !remains and can_remove {
    if dry_run {
      print f"would remove {rel}"
      true
    } else {
      dir.remove_dir()?
      print f"removed {rel}"
      true
    }
  } else {
    false
  }
}

var dry_run = false
var valid = true
var root_text: Str? = null

if args.len() == 1 {
  if args[0] == "--dry-run" {
    valid = false
  } else if args[0].starts_with("-") {
    valid = false
  } else {
    root_text = args[0]
  }
} else if args.len() == 2 {
  if args[0] == "--dry-run" {
    dry_run = true
    root_text = args[1]
  } else {
    valid = false
  }
} else {
  valid = false
}

if !valid or root_text == null {
  eprint "usage: xsh [--dry-run] ROOT"
  exit 2
}

let root_path = (root_text ?? "") as Path
let root_is_dir = root_path.is_dir() ?? false
if !root_is_dir {
  eprint "usage: xsh [--dry-run] ROOT"
  exit 2
}

let ignored = visit(root_path, "", false, dry_run)?
