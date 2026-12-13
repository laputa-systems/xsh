type Row = {path: Str, size: Int, sha256: Str}

pure glob_matches(pattern: Str, name: Str) -> Bool {
  let pattern_len = pattern.count_chars()
  let name_len = name.count_chars()
  var pattern_index = 0
  var name_index = 0
  var last_star: Int? = null
  var star_name_index = 0

  while name_index < name_len {
    if pattern_index < pattern_len {
      let pattern_char = pattern[pattern_index..pattern_index + 1]
      let name_char = name[name_index..name_index + 1]
      if pattern_char == "?" or pattern_char == name_char {
        pattern_index += 1
        name_index += 1
      } else if pattern_char == "*" {
        last_star = pattern_index
        pattern_index += 1
        star_name_index = name_index
      } else if last_star != null {
        pattern_index = (last_star ?? 0) + 1
        star_name_index += 1
        name_index = star_name_index
      } else {
        return false
      }
    } else if last_star != null {
      pattern_index = (last_star ?? 0) + 1
      star_name_index += 1
      name_index = star_name_index
    } else {
      return false
    }
  }

  while pattern_index < pattern_len and pattern[pattern_index..pattern_index + 1] == "*" {
    pattern_index += 1
  }
  pattern_index == pattern_len
}

pure is_excluded(name: Str, patterns: List[Str]) -> Bool {
  for pattern in patterns {
    if glob_matches(pattern, name) {
      return true
    }
  }
  false
}

proc gather(dir: Path, rootdir: Path, patterns: List[Str]) -> List[Row] {
  var rows: List[Row] = []
  for entry in fs.children(dir)? {
    if !is_excluded(entry.name, patterns) {
      if entry.kind == "dir" {
        rows += gather(entry.path, rootdir, patterns)?
      } else if entry.kind == "file" {
        let contents = entry.path.read_bytes()?
        let relative = entry.path.relative_to(rootdir).display()
        rows += [Row(path: relative, size: entry.size, sha256: contents.sha256().hex())]
      }
    }
  }
  rows
}

let rootdir = p"/work/tree"
let exclude_path = p"/work/exclude.txt"
let manifest_path = p"/work/manifest.json"

var patterns: List[Str] = []
if exclude_path.exists()? {
  for line in exclude_path.lines()? {
    let line_len = line.count_chars()
    var start = 0
    var finish = line_len
    while start < finish and (line[start..start + 1] == " " or line[start..start + 1] == "\t") {
      start += 1
    }
    while finish > start and (line[finish - 1..finish] == " " or line[finish - 1..finish] == "\t") {
      finish -= 1
    }
    let trimmed = line[start..finish]
    if trimmed != "" and !trimmed.starts_with("#") {
      patterns += [trimmed]
    }
  }
}

let files = gather(rootdir, rootdir, patterns)? |> sort-by .path
let new_text = json.encode(files)?
var unchanged = false

if manifest_path.exists()? {
  let previous = json.read(manifest_path)
  match previous {
    Ok(value) => {
      let previous_text = json.encode(value)?
      unchanged = previous_text == new_text
    }
    Err(error) => unchanged = false
  }
}

if unchanged {
  print f"unchanged {files.len()}"
} else {
  manifest_path.write_atomic(new_text)?
  print f"updated {files.len()}"
}
