const trailing = rx"[ \t\r]+$"

var paths: List[Path] = []
for argument in args {
  let source = fp"{argument}"
  if ! (source.is_file() ?? false) {
    eprint f"dedupe-lines: not a regular file: {argument}"
    exit 2
  }

  paths += [source]
}

var seen: Map[Bool] = {}
var kept: List[Str] = []
for source in paths {
  for raw in source.read_text()?.lines() {
    let line = trailing.replace(raw, with: "")
    if line == "" or line in seen.keys() {
      continue
    }

    seen[line] = true
    kept += [line]
  }
}

p"/work/out.txt".write_atomic([line + "\n" for line in kept].join())?
print f"{kept.len()}"
