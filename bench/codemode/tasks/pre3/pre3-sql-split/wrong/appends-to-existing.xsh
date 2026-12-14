const lead = rx"^[ \t\r\n]+"
const create_rx = rx"(?i)^create\s+table\s+(?:if\s+not\s+exists\s+)?([A-Za-z0-9_]+)"
const insert_rx = rx"(?i)^insert\s+into\s+([A-Za-z0-9_]+)"

pure table_of(statement: Str) -> Str? {
  let created = create_rx.captures(statement)
  if created.len() == 2 {
    return created[1]
  }

  let inserted = insert_rx.captures(statement)
  if inserted.len() == 2 {
    return inserted[1]
  }

  null
}

let dump = p"/work/dump.sql".read_text()?
let parts = dump.split("'")
if parts.len() % 2 == 0 {
  eprint "dump.sql: the dump ends inside a string"
  exit 2
}

var statements: List[Str] = []
var current = ""
for i in range(parts.len()) {
  if i % 2 == 1 {
    current += "'" + parts[i] + "'"
  } else {
    let pieces = parts[i].split(";")
    for j in range(pieces.len()) {
      current += pieces[j]
      if j < pieces.len() - 1 {
        statements += [lead.replace(current, with: "") + ";"]
        current = ""
      }
    }
  }
}

if ! current.trim().is_empty() {
  eprint "dump.sql: text after the last semicolon"
  exit 2
}

var tables: Map[List[Str]] = {}
var skipped = 0
var kept = 0
for statement in statements {
  let name = table_of(statement)
  if name == null {
    skipped += 1
  } else {
    tables[name] = (tables.get(name) ?? []) + [statement]
    kept += 1
  }
}

p"/work/tables".mkdir(parents: true)?
for name in tables.keys() {
  let body = [statement + "\n" for statement in tables.get(name)?].join()
  let target = fp"/work/tables/{name}.sql"
  let old = if target.exists() { target.read_text()? } else { "" }
  target.write_atomic(old + body)?
}

print f"tables={tables.len()} statements={kept} skipped={skipped}"
