type Rec = Map[Any]

type Parsed = {id: Str, rec: Rec}

proc parse_line(line: Str) -> Result[Parsed] {
  let rec = json.decode(line)?.require(Rec)?
  let id = rec.get("id")?.require(Str)?
  Parsed(id: id, rec: rec)
}

var merged: Map[Rec] = {}
var problems: List[Str] = []

for name in ["a.jsonl", "b.jsonl"] {
  let lines = fp"/work/{name}".read_text()?.lines()
  for i in range(lines.len()) {
    if lines[i].trim().is_empty() {
      continue
    }

    match parse_line(lines[i]) {
      Ok(item) => {
        let before: Rec = merged.get(item.id) ?? {}
        merged = merged.set(item.id, {...before, ...item.rec})
      }
      Err(error) => problems += [f"{name}:{i + 1}: {error.message}"]
    }
  }
}

if !problems.is_empty() {
  for problem in problems {
    eprint $problem
  }

}

for id in merged.keys() |> sort-by { |id| id } {
  print (json.encode(merged.get(id)?)?)
}

if !problems.is_empty() {
  exit 2
}
