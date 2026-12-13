proc clean_dir(dir: Path, rel: Str, protected: Bool, dry_run: Bool) -> Bool {
  if protected {
    return false
  }

  let children = fs.children(dir)? |> sort-by .name
  var has_keep = false
  for child in children {
    if child.name == ".keep" and child.kind == "file" {
      has_keep = true
    }
  }

  if has_keep {
    false
  } else {
    var empty = true
    for child in children {
      if child.kind == "dir" {
        let child_rel = if rel == "" {
          child.name
        } else {
          f"{rel}/{child.name}"
        }
        let removed = clean_dir(child.path, child_rel, false, dry_run)?
        if !removed {
          empty = false
        }
      } else {
        empty = false
      }
    }

    if empty and rel != "" {
      if dry_run {
        print f"would remove {rel}"
      } else {
        dir.remove_dir()?
        print f"removed {rel}"
      }
      true
    } else {
      false
    }
  }
}

var dry_run = false
var root_text = ""

if args.len() == 1 {
  if args[0].starts_with("-") {
    eprint "usage: xsh [--dry-run] ROOT"
    exit 2
  }
  root_text = args[0]
} else if args.len() == 2 {
  if args[0] == "--dry-run" {
    dry_run = true
    root_text = args[1]
  } else {
    eprint "usage: xsh [--dry-run] ROOT"
    exit 2
  }
} else {
  eprint "usage: xsh [--dry-run] ROOT"
  exit 2
}

let root = root_text as Path
if !root.exists()? {
  eprint "ROOT must be an existing directory"
  exit 2
}
if !root.is_dir()? {
  eprint "ROOT must be an existing directory"
  exit 2
}

let removed_root = clean_dir(root, "", false, dry_run)?
