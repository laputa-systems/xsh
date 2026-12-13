const valid_name = rx"^[a-z][a-z0-9-]{0,31}$"

type Doc = Map[Any]

## The problem codes of one integer field, `low` and `high` being its inclusive bounds.
pure integer_problems(doc: Doc, key: Str, low: Int, high: Int, required: Bool) -> List[Str] {
  match doc.get(key) {
    Err(_) => if required { [f"{key}-missing"] } else { [] }
    Ok(value) => match value.require(Int) {
      Ok(number) => if number < low or number > high { [f"{key}-range"] } else { [] }
      Err(_) => [f"{key}-type"]
    }
  }
}

var names: List[Str] = []
var total = 0
var invalid = 0

for entry in fs.children(p"/work/configs")? |> where { .kind == "file" and .name.ends_with(".json") } |> sort-by .name {
  total += 1
  var found: List[Str] = []
  var candidate = ""
  match json.decode(entry.path.read_text()?) {
    Err(_) => found = ["invalid-json"]
    Ok(value) => match value.require(Doc) {
      Err(_) => found = ["not-an-object"]
      Ok(doc) => {
        match doc.get("name") {
          Err(_) => found += ["name-missing"]
          Ok(field) => match field.require(Str) {
            Ok(text) => {
              if valid_name.matches(text) {
                if text in names {
                  found += ["name-duplicate"]
                }

                candidate = text
              } else {
                found += ["name-invalid"]
              }
            }
            Err(_) => found += ["name-invalid"]
          }
        }

        found += integer_problems(doc, "port", 1, 65535, true)
        found += integer_problems(doc, "replicas", 1, 10, false)
        match doc.get("tags") {
          Ok(field) => match field.require(List[Str]) {
            Ok(_) => {}
            Err(_) => found += ["tags-invalid"]
          }
          Err(_) => {}
        }
      }
    }
  }

  if found.is_empty() and candidate != "" {
    names += [candidate]
  }

  if ! found.is_empty() {
    invalid += 1
  }

  for code in found |> sort() {
    print f"{entry.name}: {code}"
  }
}

print f"checked {total} configs, {invalid} invalid"
if invalid > 0 {
  exit 4
}
