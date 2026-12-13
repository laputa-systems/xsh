const placeholder = rx"\{\{[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*\}\}"

type Source = {rel: Str, text: Str, mode: Int}

pure missing_in(source: Source, values: Map[Any]) -> List[Str] {
  var missing: List[Str] = []
  for hit in placeholder.find(source.text) {
    let name = placeholder.captures(hit.text)[1]
    if name not in values.keys() and name not in missing {
      missing += [name]
    }
  }

  missing
}

pure shown(value: Any) -> Str {
  match value {
    s is Str => s
    n is Int => f"{n}"
    else => ""
  }
}

pure render(text: Str, values: Map[Any]) -> Result[Str] {
  var out = ""
  var at = 0
  for hit in placeholder.find(text) {
    let name = placeholder.captures(hit.text)[1]
    out += text.byte_slice(at, hit.start - at) + shown(values.get(name)?)
    at = hit.end
  }

  Ok(out + text.byte_slice(at, text.byte_len() - at))
}

let root = p"/work/templates"
let values = json.read(p"/work/vars.json")?.require(Map[Any])?
var sources: List[Source] = []
let entries = fs.walk(root, gitignore: false, hidden: true)?
  |> where { .kind == "file" and .name.ends_with(".tmpl") }
  |> collect()
for entry in entries {
  let rel = entry.path.relative_to(root).display()
  sources += [Source(rel:, text: entry.path.read_text()?, mode: entry.mode.bit_and(4095))]
}

sources = sources |> sort-by .rel
var failed = false
for source in sources {
  let missing = missing_in(source, values)
  for name in missing {
    eprint f"{source.rel}: missing {name}"
    failed = true
  }

  if missing.is_empty() {
    let target = fp"/work/out/{source.rel.byte_slice(0, source.rel.byte_len() - 5)}"
    target.parent().mkdir(parents: true)?
    target.write(render(source.text, values)?)?
    target.chmod(source.mode)?
  }
}

if failed {
  exit 2
}

print f"rendered {sources.len()}"
