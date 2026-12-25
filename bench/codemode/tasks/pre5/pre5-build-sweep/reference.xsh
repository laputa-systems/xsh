type Rule = {
  negated: Bool,
  dir_only: Bool,
  wildcard: Bool,
  prefix: Str,
  suffix: Str
}
type ScanDir = {path: Path, prefix: Str}
type PlanEntry = {path: Path, relative: Str, is_dir: Bool}

pure matches_rule(rule: Rule, name: Str, is_dir: Bool) -> Bool {
  if rule.dir_only and !is_dir {
    return false
  }
  if !rule.wildcard {
    return name == rule.prefix
  }
  name.byte_len() >= rule.prefix.byte_len() + rule.suffix.byte_len() and name.starts_with(rule.prefix) and name.ends_with(rule.suffix)
}

let dry_run = args.len() == 1 and args[0] == "--dry-run"
if args.len() != 0 and !dry_run {
  eprint "usage: main.xsh [--dry-run]"
  exit 2
}

let text = p"/work/sweep.rules".read_text()?
var rules: List[Rule] = []
for line in text.split("\n") {
  continue if line.is_empty()
  let negated = line.starts_with("!")
  let dir_only = line.ends_with("/")
  let start = if negated { 1 } else { 0 }
  let stop = line.byte_len() - (if dir_only { 1 } else { 0 })
  if start >= stop {
    eprint "malformed sweep rule"
    exit 2
  }

  var star = -1
  for offset in range(stop - start) {
    let pos = start + offset
    let b = line.byte_at(pos) ?? -1
    if b == 42 {
      if star != -1 {
        eprint "malformed sweep rule: more than one wildcard"
        exit 2
      }
      star = pos
    } else {
      let letter = (b >= 65 and b <= 90) or (b >= 97 and b <= 122)
      let digit = b >= 48 and b <= 57
      if !(letter or digit or b == 46 or b == 95 or b == 45) {
        eprint "malformed sweep rule: invalid pattern character"
        exit 2
      }
    }
  }

  if star == -1 {
    rules += [Rule(negated: negated, dir_only: dir_only, wildcard: false, prefix: line[start..stop], suffix: "")]
  } else {
    let after = star + 1
    rules += [Rule(negated: negated, dir_only: dir_only, wildcard: true, prefix: line[start..star], suffix: line[after..stop])]
  }
}

var frontier: List[ScanDir] = [ScanDir(path: p"/work/tree", prefix: "")]
var layers: List[List[PlanEntry]] = []
while !frontier.is_empty() {
  var next_dirs: List[ScanDir] = []
  var selected: List[PlanEntry] = []
  for dir in frontier {
    for child in fs.children(dir.path)? {
      let is_dir = child.kind == "dir"
      continue if !is_dir and child.kind != "file"
      let relative = dir.prefix + child.name
      if is_dir {
        next_dirs += [ScanDir(path: child.path, prefix: relative + "/")]
      }

      var keep = false
      for rule in rules {
        if matches_rule(rule, child.name, is_dir) {
          keep = !rule.negated
        }
      }
      if keep {
        selected += [PlanEntry(path: child.path, relative: relative, is_dir: is_dir)]
      }
    }
  }
  if !selected.is_empty() {
    let ordered = selected |> sort-by .relative
    layers += [ordered]
  }
  frontier = next_dirs
}

var plan: List[PlanEntry] = []
for i in range(layers.len()) {
  plan += layers[layers.len() - 1 - i]
}
let planned = [entry.relative for entry in plan]

var deleted: List[Str] = []
var failed: Str? = null
if !dry_run {
  for entry in plan {
    let removal = try {
      if entry.is_dir {
        entry.path.remove_dir()?
      } else {
        entry.path.unlink()?
      }
    }
    match removal {
      Ok(_) => {
        deleted += [entry.relative]
      }
      Err(error) => {
        failed = entry.relative
        eprint f"deletion failed for {entry.relative}: {error.message}"
        break
      }
    }
  }
}

print (json.encode({planned, deleted, failed})?)
exit 4 if failed != null
exit 0
