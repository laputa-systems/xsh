type FileRow = {path: Str, size: Int, sha256: Str}

pure glob_match(pattern: Str, name: Str, pi: Int, ni: Int) -> Bool {
  let plen = pattern.count_chars()
  let nlen = name.count_chars()

  if pi == plen {
    ni == nlen
  } else {
    let ch = pattern[pi..pi + 1]
    if ch == "*" {
      glob_match(pattern, name, pi + 1, ni) or
        (ni < nlen and glob_match(pattern, name, pi, ni + 1))
    } else if ch == "?" {
      ni < nlen and glob_match(pattern, name, pi + 1, ni + 1)
    } else {
      ni < nlen and name[ni..ni + 1] == ch and
        glob_match(pattern, name, pi + 1, ni + 1)
    }
  }
}

pure excluded(name: Str, patterns: List[Str]) -> Bool {
  for pattern in patterns {
    if glob_match(pattern, name, 0, 0) {
      return true
    }
  }
  false
}

proc collect(dir: Path, root: Path, patterns: List[Str]) -> List[FileRow] {
  var rows: List[FileRow] = []
  for entry in fs.children(dir)? {
    if !excluded(entry.name, patterns) {
      if entry.kind == "file" {
        let data = entry.path.read_bytes()?
        rows += [FileRow(
          path: entry.path.relative_to(root).display(),
          size: entry.size,
          sha256: data.sha256().hex()
        )]
      } else if entry.kind == "dir" {
        rows += collect(entry.path, root, patterns)?
      }
    }
  }
  rows
}

let root = p"/work/tree"
let exclude_file = p"/work/exclude.txt"
let manifest = p"/work/manifest.json"

var patterns: List[Str] = []
if exclude_file.exists()? {
  for line in exclude_file.lines()? {
    let pattern = line.trim()
    if pattern != "" and !pattern.starts_with("#") {
      patterns += [pattern]
    }
  }
}

let rows = collect(root, root, patterns)? |> sort-by .path
let text = json.encode(rows)?
let desired = json.decode(text)?
let existing = try { json.read(manifest)? }

let unchanged = match existing {
  Ok(value) => value == desired
  Err(_) => false
}

if unchanged {
  print f"unchanged {rows.len()}"
} else {
  manifest.write_atomic(text)?
  print f"updated {rows.len()}"
}
