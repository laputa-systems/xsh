pure parents(rel: Str) -> List[Str] {
  let parts = rel.split("/")
  var prefix = parts[0]
  var result: List[Str] = []
  for i in range(parts.len() - 1) {
    result += [prefix]
    prefix += "/" + parts[i + 1]
  }
  result
}

if args.len() != 0 {
  eprint "usage: main.xsh takes no arguments"
  exit 2
}

let packages = p"/work/packages"
let target = p"/work/target"
let selection = p"/work/selection.txt".read_text()?

var available: Map[Bool] = {}
for entry in fs.children(packages)? {
  if entry.kind == "dir" {
    let relative = entry.path.relative_to(packages)
    let name = relative.bytes().utf8()?
    available[name] = true
  }
}

var selected: Map[Bool] = {}
if !selection.is_empty() {
  # Make any empty input line an interior field of the split.
  let lines = (selection + "\n.").split("\n")
  var count = lines.len() - 1
  if selection.ends_with("\n") {
    count = count - 1
  }
  for i in range(count) {
    let name = lines[i]
    if available.get(name) ?? false {
      selected[name] = true
    } else {
      eprint f"invalid package name on selection line {i + 1}"
      exit 2
    }
  }
}

var sources: Map[Path] = {}
var bad: Map[Bool] = {}
for name in selected.keys() {
  let package = packages / name
  for entry in fs.walk(package, gitignore: false, hidden: true)? {
    if entry.kind == "file" {
      let relative = entry.path.relative_to(package)
      let rel = relative.bytes().utf8()?
      if sources.get(rel) is Ok(_) {
        bad[rel] = true
      } else {
        sources[rel] = package / rel
      }
    }
  }
}

let destinations = sources.keys() |> sort()
var created: List[Str] = []
var unchanged: List[Str] = []

for rel in destinations {
  var parents_present = true
  for prefix in parents(rel) {
    if sources.get(prefix) is Ok(_) {
      bad[prefix] = true
    }
    if parents_present {
      let ancestor = target / prefix
      if ancestor.is_symlink() ?? false {
        bad[rel] = true
        parents_present = false
      } else if ancestor.exists() ?? false {
        if !ancestor.is_dir()? {
          bad[rel] = true
          parents_present = false
        }
      } else {
        parents_present = false
      }
    }
  }

  if !parents_present {
    created += [rel]
  } else {
    let dest = target / rel
    if dest.is_symlink() ?? false {
      let stored = dest.readlink()?
      let source = sources.get(rel)?
      if stored.bytes().hex() == source.bytes().hex() {
        unchanged += [rel]
      } else {
        bad[rel] = true
      }
    } else if dest.exists() ?? false {
      bad[rel] = true
    } else {
      created += [rel]
    }
  }
}

let conflicts = [rel for rel in destinations if bad.get(rel) ?? false]
if !conflicts.is_empty() {
  print (json.encode({conflicts})?)
  exit 4
}

for rel in created {
  for prefix in parents(rel) {
    let dir = target / prefix
    let present = dir.exists() ?? false
    if !present {
      dir.mkdir()?
    }
  }
  fs.symlink(sources.get(rel)?, target / rel)?
}

print (json.encode({created, unchanged})?)
