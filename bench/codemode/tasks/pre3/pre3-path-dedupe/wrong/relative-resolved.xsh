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
  } else {
    normal = if entry.starts_with("/") { normalize(entry) } else { normalize(f"/work/{entry}") }
    match fp"{normal}".resolve() {
      Ok(real) => {
        if ! (real.is_dir() ?? false) {
          reason = "missing"
        } else if normal in kept {
          reason = "duplicate"
        }
      }
      Err(_) => reason = "missing"
    }
  }

  if reason == null {
    kept += [normal]
  } else {
    eprint f"dropped [{entry}] {reason}"
  }
}

print kept.join(":")
