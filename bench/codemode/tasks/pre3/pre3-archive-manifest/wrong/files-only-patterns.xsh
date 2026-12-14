type Entry = {path: Str, size: Int, sha256: Str}

const punctuation = ["\\", ".", "+", "(", ")", "[", "]", "{", "}", "^", "$", "|", "#", "&", "-", "~"]

pure pattern_regex(pattern: Str) -> Result[Regex] {
  var source = "^"
  for char in pattern.split("") {
    if char == "*" {
      source += ".*"
    } else if char == "?" {
      source += "."
    } else if char in punctuation {
      source += "\\" + char
    } else {
      source += char
    }
  }

  regex.compile(source + "$")
}

var rules: List[Regex] = []
let exclude = p"/work/exclude.txt"
if exclude.exists()? {
  for raw in exclude.read_text()?.lines() {
    let line = raw.trim()
    if line == "" or line.starts_with("#") {
      continue
    }

    rules += [pattern_regex(line)?]
  }
}

pure excluded(relative: Str, rules: List[Regex]) -> Bool {
  for part in relative.split("/") {
    for rule in rules {
      if rule.matches(part) {
        return true
      }
    }
  }

  false
}

let root = p"/work/tree"
var entries: List[Entry] = []
for found in fs.walk(root, gitignore: false, hidden: true)? |> where { .kind == "file" } {
  let relative = f"{found.path.relative_to(root)}"
  if excluded(f"{found.name}", rules) {
    continue
  }

  let content = found.path.read_bytes()?
  entries += [Entry(path: relative, size: content.len(), sha256: content.sha256().hex())]
}

let sorted = entries |> sort-by .path
let target = p"/work/manifest.json"
var current = false
if target.exists()? {
  match json.read(target) {
    Ok(value) => {
      match value.require(List[Entry]) {
        Ok(old) => current = old == sorted
        Err(_) => {}
      }
    }
    Err(_) => {}
  }
}

if current {
  print f"unchanged {sorted.len()}"
} else {
  target.write_atomic(json.encode(sorted)? + "\n")
  print f"updated {sorted.len()}"
}
