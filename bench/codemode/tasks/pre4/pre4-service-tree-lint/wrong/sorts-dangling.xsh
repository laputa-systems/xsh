proc usage(message: Str) {
  eprint f"service-tree-lint: {message}"
  exit 2
}

proc in_cycle(name: Str, edges: Map[List[Str]]) -> Bool {
  var seen: List[Str] = []
  var queue: List[Str] = [name]
  while ! queue.is_empty() {
    let current = queue[0]
    queue = queue[1..]
    for dep in edges.get(current) ?? [] {
      if dep == name {
        return true
      }
      if dep not in seen {
        seen += [dep]
        queue += [dep]
      }
    }
  }
  false
}

if args.len() != 1 {
  usage("usage: service-tree-lint ROOT")
}

let root = fp"{args[0]}"
if ! (root.is_dir() ?? false) {
  usage(f"{root} is not a directory")
}

type Service = {name: Str, run_ok: Bool, run_exec: Bool, deps: List[Str]}

var names: List[Str] = []
var services: Map[Service] = {}
for entry in fs.children(root)? |> sort-by .name |> collect() {
  if entry.kind != "dir" {
    continue
  }
  names += [entry.name]
  var run_kind = "missing"
  var run_exec = false
  var deps_text: Str? = null
  for child in fs.children(entry.path)? |> collect() {
    if child.name == "run" {
      run_kind = child.kind
      run_exec = child.executable
    } else if child.name == "depends" {
      if child.kind != "file" {
        usage(f"{entry.name}/depends is not a regular file")
      }
      match child.path.read_text() {
        Ok(text) => deps_text = text
        Err(_) => usage(f"cannot read {entry.name}/depends")
      }
    }
  }
  var deps: List[Str] = []
  if let text = deps_text {
    for line in text.split("\n") {
      let dep = line.trim()
      if dep != "" and dep not in deps {
        deps += [dep]
      }
    }
  }
  services[entry.name] = Service(name: entry.name, run_ok: run_kind == "file", run_exec:, deps:)
}

var edges: Map[List[Str]] = {}
for name in names {
  let service = services.get(name) ?? Service(name: name, run_ok: false, run_exec: false, deps: [])
  edges[name] = [dep for dep in service.deps if dep in names]
}

var found = false
for name in names {
  let service = services.get(name) ?? Service(name: name, run_ok: false, run_exec: false, deps: [])
  if ! service.run_ok {
    print f"missing-run {name}"
    found = true
  } else if ! service.run_exec {
    print f"not-executable {name}"
    found = true
  }
  for dep in [d for d in service.deps if d not in names] |> sort() {
    print f"dangling {name} {dep}"
    found = true
  }
  if in_cycle(name, edges) {
    print f"cycle {name}"
    found = true
  }
}
if found {
  exit 4
}
