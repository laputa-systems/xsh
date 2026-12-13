type Action = {op: Str, rel: Str}

proc scan(root: Path) -> Result[Map[Str]] {
  var kinds: Map[Str] = {}
  for entry in fs.walk(root, gitignore: false, hidden: true)? {
    if entry.kind == "file" or entry.kind == "dir" {
      kinds[entry.path.relative_to(root).display()] = entry.kind
    }
  }

  kinds
}

## Mirror /work/src into /work/dst.
cli main(dry_run = false) {
  let src = scan(p"/work/src")?
  let dst = scan(p"/work/dst")?
  var removals: List[Action] = []
  var creations: List[Action] = []

  for rel in dst.keys() {
    if rel not in src.keys() or src[rel] != dst[rel] {
      removals += [Action(op: if dst[rel] == "dir" { "rmdir" } else { "delete" }, rel:)]
    }
  }

  for rel in src.keys() {
    if rel not in dst.keys() or src[rel] != dst[rel] {
      creations += [Action(op: if src[rel] == "dir" { "mkdir" } else { "add" }, rel:)]
    } else if src[rel] == "file" {
      if fp"/work/src/{rel}".read_bytes()?.len() != fp"/work/dst/{rel}".read_bytes()?.len() {
        creations += [Action(op: "update", rel:)]
      }
    }
  }

  for action in removals + creations |> sort-by .rel {
    print f"{action.op} {action.rel}"
  }

  if dry_run {
    return
  }

  for action in removals {
    fp"/work/dst/{action.rel}".remove()?
  }

  for action in creations |> sort-by .rel {
    let target = fp"/work/dst/{action.rel}"
    if action.op == "mkdir" {
      target.mkdir(parents: true)?
    } else {
      fp"/work/src/{action.rel}".copy(to: target, overwrite: true)?
    }
  }
}
