pure safe_path(text: Str) -> Bool {
  if text == "" {
    return false
  }
  for part in text.split("/") {
    if part == "" or part == "." or part == ".." {
      return false
    }
  }
  true
}

pure octal_digit(ch: Str) -> Int {
  match ch {
    "0" => 0
    "1" => 1
    "2" => 2
    "3" => 3
    "4" => 4
    "5" => 5
    "6" => 6
    else => 7
  }
}

pure octal(text: Str) -> Int {
  var value = 0
  for i in range(text.byte_len()) {
    value = value * 8 + octal_digit(text.byte_slice(i, 1))
  }
  value
}

proc parents_ok(path: Str) -> Bool {
  let parts = path.split("/")
  var prefix = ""
  var ok = true
  for i in range(parts.len() - 1) {
    prefix = if prefix == "" { parts[i] } else { f"{prefix}/{parts[i]}" }
    if ! (fp"/work/dest/{prefix}".is_dir() ?? false) {
      ok = false
    }
  }
  ok
}

var failed = false
var entries = 0
for raw in p"/work/manifest.txt".read_text()?.split("\n") {
  if raw == "" or raw.starts_with("#") {
    continue
  }
  entries += 1
  let parts = raw.split(" ")
  let kind = parts[0]
  let path = parts[1]
  let target = fp"/work/dest/{path}"
  if ! safe_path(path) {
    print f"refused {path} bad-path"
    failed = true
  } else if target.exists(follow_symlinks: false) ?? false {
    print f"refused {path} exists"
    failed = true
  } else if ! parents_ok(path) {
    print f"refused {path} parent"
    failed = true
  } else if kind == "dir" {
    target.mkdir()?
    target.chmod(octal(parts[2]))?
    print f"installed dir {path}"
  } else if kind == "file" {
    let source = parts[2]
    let src = fp"/work/src/{source}"
    if ! safe_path(source) or ! (src.is_file() ?? false) {
      print f"refused {path} source"
      failed = true
    } else {
      target.write(src.read_bytes()?, mode: octal(parts[3]))?
      print f"installed file {path}"
    }
  } else if kind == "link" {
    target.symlink(to: fp"{parts[2]}")?
    print f"installed link {path}"
  }
}
if entries == 0 {
  exit 4
}
if failed {
  exit 4
}
