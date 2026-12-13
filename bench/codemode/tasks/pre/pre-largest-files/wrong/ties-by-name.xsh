type Found = {path: Str, bytes: Int}

pure extension(name: Str) -> Str? {
  let parts = name.split(".")
  if parts.len() < 2 or parts[parts.len() - 1].is_empty() {
    return null
  }

  if parts.len() == 2 and parts[0].is_empty() {
    return null
  }

  parts[parts.len() - 1]
}

## List the largest files under ROOT as JSON.
cli main(root: Path, count: Int = 5, ext: List[Str] = []) {
  if "" in ext {
    eprint "largest: --ext values must not be empty"
    exit 2
  }

  let wanted = ext |> map { |item| item.lower() } |> collect()

  if count < 1 {
    eprint "largest: --count must be at least 1"
    exit 2
  }

  if ! (root.is_dir() ?? false) {
    eprint f"largest: {root} is not a directory"
    exit 2
  }

  var kept: List[Found] = []
  for entry in fs.walk(root, gitignore: false, hidden: true)? {
    if entry.kind != "file" {
      continue
    }

    if ! wanted.is_empty() {
      let found = extension(entry.name)
      if found == null or found.lower() not in wanted {
        continue
      }
    }

    kept += [Found(path: entry.path.relative_to(root).display(), bytes: entry.size)]
  }

  let ordered = kept |> sort-by { |f| f.path.split("/")[f.path.split("/").len() - 1] } |> sort-by(desc: true) .bytes |> take(count) |> collect()
  print (json.encode(ordered)?)
}
