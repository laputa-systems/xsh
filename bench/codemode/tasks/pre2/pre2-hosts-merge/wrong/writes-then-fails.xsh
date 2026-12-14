type Source = {addr: Str, file: Str}

type Conflict = {name: Str, first: Source, second: Source}

let fragments = fs.children(p"/work/hosts.d")?
  |> where { |e| e.kind == "file" and e.name.ends_with(".hosts") }
  |> sort-by .name

var first: Map[Source] = {}
var conflicts: Map[Conflict] = {}
var addresses: List[Str] = []
var listed: Map[List[Str]] = {}
var malformed: List[Str] = []

for fragment in fragments {
  let lines = fragment.path.read_text()?.split("\n")
  for i in range(lines.len()) {
    let fields = lines[i].split("#")[0].fields()
    if fields.is_empty() {
      continue
    }

    if fields.len() == 1 {
      malformed += [f"malformed {fragment.name} {i + 1}"]
      continue
    }

    let addr = fields[0]
    for word in fields[1..] {
      let name = word.lower()
      if name not in first.keys() {
        first = first.set(name, Source(addr:, file: fragment.name))
        if addr not in addresses {
          addresses += [addr]
        }

        listed = listed.set(addr, (listed.get(addr) ?? []) + [name])
      } else {
        let seen = first.get(name)?
        if seen.addr != addr and name not in conflicts.keys() {
          conflicts = conflicts.set(name, Conflict(name:, first: seen, second: Source(addr:, file: fragment.name)))
        }
      }
    }
  }
}

p"/work/hosts".write_atomic([f"{a} {(listed.get(a) ?? []).join(" ")}\n" for a in addresses].join(""))?
let problems = malformed + [
  f"conflict {c.name} {c.first.addr} {c.first.file} {c.second.addr} {c.second.file}"
  for c in conflicts.values() |> sort-by .name
]

if ! problems.is_empty() {
  for problem in problems {
    eprint $problem
  }

  exit 4
}

let merged = [f"{addr} {(listed.get(addr) ?? []).join(" ")}\n" for addr in addresses].join("")
p"/work/hosts".write_atomic(merged)?
print first.len()
