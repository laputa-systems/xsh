proc visit(dir: Path, root: Path, dry_run: Bool, shielded: Bool) -> Result[Bool] {
  let entries = fs.children(dir)? |> sort-by .name |> collect()
  let marked = entries |> any { |e| e.name == ".keep" and e.kind == "file" }
  let shield = shielded or marked
  var remaining = 0
  for entry in entries {
    if entry.kind == "dir" and visit(entry.path, root, dry_run, shield)? {
      continue
    }

    remaining += 1
  }

  if remaining > 0 or shield {
    return false
  }

  let relative = dir.strip_prefix(root)?
  if dry_run {
    print f"would remove {relative}"
  } else {
    dir.remove_dir()?
    print f"removed {relative}"
  }

  true
}

cli main(root: Path, dry_run = false) {
  if ! (root.is_dir() ?? false) {
    eprint f"prune: {root} is not a directory"
    exit 2
  }

  for entry in fs.children(root)? |> sort-by .name |> collect() {
    if entry.kind == "dir" {
      let _ = visit(entry.path, root, dry_run, false)?
    }
  }
}
