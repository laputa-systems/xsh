use svc

type Entry = {enabled: Bool, percent: Int}

## Write /work/flags.json from the flag service's current rows.
cli main(environment: Str) {
  let rows = match svc.flags_list(environment) {
    Ok(rows) => rows
    Err(failure) => {
      eprint f"flags: cannot list flags: {failure.message}"
      exit 4
    }
  }

  var current: Map[svc.Flag] = {}
  for row in rows {
    if row.name not in current.keys() or row.version > current[row.name].version {
      current[row.name] = row
    }
  }

  var entries: Map[Entry] = {}
  for name in current.keys() |> sort() {
    let row = current[name]
    if ! row.archived {
      entries[name] = Entry(enabled: row.enabled, percent: row.percent)
    }
  }

  let text = json.encode(entries)? + "\n"
  let file = p"/work/flags.json"
  if file.exists()? and file.read_text()? == text {
    print "unchanged"
  } else {
    file.write_atomic(text)?
    print "changed"
  }
}
