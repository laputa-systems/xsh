const octal_shape = rx"^[0-7]{3}$"

proc usage(message: Str) {
  eprint f"mode-audit: {message}"
  exit 2
}

pure parse_octal(text: Str) -> Int {
  let a = text.byte_slice(0, 1).parse_int() ?? 0
  let b = text.byte_slice(1, 1).parse_int() ?? 0
  let c = text.byte_slice(2, 1).parse_int() ?? 0
  a * 64 + b * 8 + c
}

pure octal_text(mode: Int) -> Str {
  f"{mode / 64}{mode / 8 % 8}{mode % 8}"
}

type Rule = {path: Str, mode: Int}
type Entry = {path: Str, fs_path: Path, mode: Int}
type Finding = {path: Str, fs_path: Path, actual: Int, expected: Int}

var fix = false
var root_text = ""
if args.len() == 1 {
  root_text = args[0]
} else if args.len() >= 2 and args[0] == "--fix" {
  fix = true
  root_text = args[1]
} else {
  usage("usage: mode-audit [--fix] ROOT")
}

let root = fp"{root_text}"
if ! (root.is_dir() ?? false) {
  usage(f"{root_text} is not a directory")
}

let policy_text = match p"/work/policy.txt".read_text() {
  Ok(text) => text
  Err(_) => {
    usage("cannot read /work/policy.txt")
    ""
  }
}

var rules: List[Rule] = []
for raw in policy_text.split("\n") {
  let line = raw.trim()
  if line == "" or line.starts_with("#") {
    continue
  }
  let fields = line.fields()
  if fields.len() != 2 {
    usage("a policy line must hold MODE and PATH")
  }
  let mode_text = fields[0]
  let path_text = fields[1]
  if ! octal_shape.matches(mode_text) {
    usage(f"bad mode {mode_text}")
  }
  if ! path_text.starts_with("/") or (path_text != "/" and path_text.ends_with("/")) {
    usage(f"bad rule path {path_text}")
  }
  rules += [Rule(path: path_text, mode: parse_octal(mode_text))]
}

pure expected_mode(path: Str, rules: List[Rule]) -> Int? {
  var best_len = -1
  var best_mode: Int? = null
  for rule in rules {
    let matches = rule.path == "/" or path == rule.path or path.starts_with(rule.path + "/")
    if matches and rule.path.byte_len() >= best_len {
      best_len = rule.path.byte_len()
      best_mode = rule.mode
    }
  }
  best_mode
}

proc visit(dir: Path, prefix: Str) -> Result[List[Entry]] {
  var found: List[Entry] = []
  for child in fs.children(dir)? |> collect() {
    if child.kind != "dir" and child.kind != "file" {
      continue
    }
    let path_text = f"{prefix}/{child.name}"
    found += [Entry(path: path_text, fs_path: child.path, mode: child.mode % 512)]
    if child.kind == "dir" {
      found += visit(child.path, path_text)?
    }
  }
  found
}

let root_info = root.metadata()?
var entries: List[Entry] = [Entry(path: root_text, fs_path: root, mode: root_info.mode % 512)]
entries += visit(root, root_text)?

var mismatches: List[Finding] = []
for entry in entries {
  if let expected = expected_mode(entry.path, rules) {
    if entry.mode != expected {
      mismatches += [Finding(path: entry.path, fs_path: entry.fs_path, actual: entry.mode, expected: expected)]
    }
  }
}

let ordered = mismatches |> sort-by .path |> collect()
for item in ordered {
  print f"{item.path} {octal_text(item.actual)} {octal_text(item.expected)}"
}

if fix {
  for index in range(mismatches.len()) {
    let item = mismatches[mismatches.len() - 1 - index]
    item.fs_path.chmod(item.expected)?
  }
  exit 0
}

if mismatches.is_empty() {
  exit 0
}
exit 4
