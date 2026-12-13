use svc

type Violation = {name: Str, license: Str?}

pure trim_ascii(text: Str) -> Str {
  var start = 0
  var end = text.count_chars()

  while start < end and (text[start..start + 1] == " " or text[start..start + 1] == "\t") {
    start += 1
  }
  while end > start and (text[end - 1..end] == " " or text[end - 1..end] == "\t") {
    end -= 1
  }

  text[start..end]
}

var allowed: List[Str] = []
for raw in p"/work/allowed.txt".read_text()?.lines() {
  let identifier = trim_ascii(raw)
  if identifier != "" and !identifier.starts_with("#") {
    allowed += [identifier]
  }
}

var names: List[Str] = []
var page_number = 1
var more = true

while more and page_number <= 20 {
  let page = svc.packages_page(page_number)?
  for name in page.names {
    if name not in names {
      names += [name]
    }
  }
  more = page.more
  page_number += 1
}

let results = names
  |> par-map(jobs: 4) { |name|
    svc.licenses_get(name)
  }
  |> collect()

var violations: List[Violation> = []
var unchecked: List[Str] = []

for i in range(results.len()) {
  let name = names[i]
  match results[i] {
    Ok(item) => {
      if item.license == null {
        violations += [Violation(name: name, license: null)]
      } else if item.license not in allowed {
        violations += [Violation(name: name, license: item.license)]
      }
    }
    Err(_) => unchecked += [name]
  }
}

let sorted_violations = violations |> sort-by .name
let sorted_unchecked = unchecked |> sort()
let output = json.encode({
  violations: sorted_violations,
  unchecked: sorted_unchecked
})?
print $output

if violations.len() > 0 or unchecked.len() > 0 {
  exit 4
}
