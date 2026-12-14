pure normalize(text: Str) -> Str {
  var parts: List[Str] = []
  for part in text.split("/") {
    if part == "" or part == "." {
      continue
    }

    if part == ".." {
      if ! parts.is_empty() {
        parts = parts[..parts.len() - 1]
      }
    } else {
      parts += [part]
    }
  }

  "/" + parts.join("/")
}

proc is_directory(text: Str) -> Bool {
  match fp"{text}".resolve() {
    Ok(real) => real.is_dir() ?? false
    Err(_) => false
  }
}

if args.len() != 1 {
  eprint "usage: path-dedupe LIST"
  exit 2
}

var kept: List[Str] = []
for entry in args[0].split(":") {
  var reason: Str? = null
  var normal = ""
  if entry == "" {
    reason = "empty"
  } else if ! entry.starts_with("/") {
    reason = "relative"
  } else {
    normal = normalize(entry)
    if ! is_directory(normal) {
      reason = "missing"
    } else if normal in kept {
      reason = "duplicate"
    }
  }

  if reason == null {
    kept += [normal]
  } else {
    eprint f"dropped [{entry}] {reason}"
  }
}

print kept.join(":")
