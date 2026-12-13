const digits = rx"^[0-9]+$"
const dated_stem = rx"^(.+)-([0-9]{4})-([0-9]{2})-([0-9]{2})$"

type Backup = {name: Str, prefix: Str}

## The group a dated file belongs to, or null when its name is not dated.
proc prefix_of(name: Str) -> Str? {
  let stem = name.split(".", 1)[0]
  if ! dated_stem.matches(stem) {
    return null
  }

  let parts = dated_stem.captures(stem)
  match time.from_calendar(parts[2] as Int, parts[3] as Int, parts[4] as Int, utc: true) {
    Ok(_) => parts[1]
    Err(_) => null
  }
}

cli main(keep: Str, dry_run = false) {
  let count = if digits.matches(keep) { keep as Int } else { 0 }
  if count < 1 {
    eprint "usage: rotate [--dry-run] KEEP (KEEP is an integer of at least 1)"
    exit 2
  }

  let dir = p"/work/backups"
  let names = fs.children(dir)? |> where { |e| e.kind == "file" } |> map { |e| e.name } |> sort() |> collect()

  var backups: List[Backup] = []
  var deleted: List[Str] = []
  for name in names {
    let prefix = prefix_of(name)
    if prefix != null {
      backups += [Backup(name:, prefix: "")]
    }
  }

  for same in backups |> group-by .prefix {
    for old in same.items |> sort-by(desc: true) .name |> drop(count) {
      deleted += [old.name]
    }
  }

  for name in names {
    if prefix_of(name) == null {
      print f"skip {name}"
    } else if name in deleted {
      print f"delete {name}"
      if ! dry_run {
        fp"{dir}/{name}".remove()?
      }
    } else {
      print f"keep {name}"
    }
  }
}
