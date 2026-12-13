type FileRow = {path: Str, size: Int, sha256: Str}

pure trim_line(text: Str) -> Str {
  var start = 0
  var end = text.count_chars()

  while start < end and (text[start..start + 1] == " " or text[start..start + 1] == "\t") {
    start += 1
  }
  while start < end and (text[end - 1..end] == " " or text[end - 1..end] == "\t") {
    end -= 1
  }

  text[start..end]
}

pure glob_match(pattern: Str, text: Str) -> Bool {
  if pattern.count_chars() == 0 {
    text.count_chars() == 0
  } else {
    let first = pattern[0..1]
    if first == "*" {
      glob_match(pattern[1..], text) or (text.count_chars() > 0 and glob_match(pattern, text[1..]))
    } else if first == "?" {
      text.count_chars() > 0 and glob_match(pattern[1..], text[1..])
    } else {
      text.count_chars() > 0 and first == text[0..1] and glob_match(pattern[1..], text[1..])
    }
  }
}

pure is_excluded(name: Str, patterns: List[Str]) -> Bool {
  for pattern in patterns {
    if glob_match(pattern, name) {
      return true
    }
  }
  false
}

proc scan_tree(dir: Path, root: Path, patterns: List[Str]) -> List[FileRow] {
  var rows: List[FileRow] = []

  for entry in fs.children(dir)? {
    if !is_excluded(entry.name, patterns) {
      if entry.kind == "dir" {
        for row in scan_tree(entry.path, root, patterns)? {
          rows += [row]
        }
      } else if entry.kind == "file" {
        let content = entry.path.read_bytes()?
        rows += [FileRow(
          path: entry.path.relative_to(root).display(),
          size: entry.size,
          sha256: content.sha256().hex()
        )]
      }
    }
  }

  rows
}

let root = p"/work/tree"
let exclude_file = p"/work/exclude.txt"
let manifest_file = p"/work/manifest.json"
var patterns: List[Str] = []

if exclude_file.exists()? {
  for line in exclude_file.lines()? {
    let pattern = trim_line(line)
    if pattern != "" and !pattern.starts_with("#") {
      patterns += [pattern]
    }
  }
}

let rows = scan_tree(root, root, patterns)? |> sort-by .path
let encoded = json.encode(rows)?
let expected = json.decode(encoded)?

var unchanged = false
if manifest_file.exists()? {
  let current = json.read(manifest_file)
  match current {
    Ok(value) => {
      unchanged = value == expected
    }
    Err(error) => {}
  }
}

if unchanged {
  print f"unchanged {rows.len()}"
} else {
  manifest_file.write_atomic(encoded)?
  print f"updated {rows.len()}"
}
