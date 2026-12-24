type Row = {test: Str, status: Str}

proc parse_row(line: Str) -> Result[Row] {
  let value = json.decode(line)?
  value.require(Row)
}

if args.is_empty() {
  eprint "usage: test-merge RUN..."
  exit 2
}

var histories: Map[List[Str]] = {}
for path in args {
  let text = match fp"{path}".read_text() {
    Ok(found) => found
    Err(_) => {
      eprint f"cannot read {path}"
      exit 2
    }
  }
  for raw in text.split("\n") {
    let line = raw.trim()
    if line.is_empty() {
      continue
    }

    let row = match parse_row(line) {
      Ok(found) => found
      Err(_) => {
        eprint f"bad result line in {path}"
        exit 2
      }
    }
    if row.status != "pass" and row.status != "fail" {
      eprint f"bad status in {path}"
      exit 2
    }

    let history: List[Str] = histories.get(row.test) ?? []
    histories = histories.set(row.test, history + [row.status])
  }
}

var names: List[Str] = []
for raw in p"/work/tests.txt".read_text()?.split("\n") {
  let name = raw.trim()
  if ! name.is_empty() {
    names += [name]
  }
}

if names.is_empty() {
  print ""
}

var sick = false
for name in names |> sort-by { |value| value } {
  let history: List[Str] = histories.get(name) ?? []
  var verdict = "missing"
  if ! history.is_empty() {
    let all_pass = history |> all { |status| status == "pass" }
    let all_fail = history |> all { |status| status == "fail" }
    if all_pass {
      verdict = "passed"
    } else if all_fail {
      verdict = "failed"
    } else {
      verdict = "flaky"
    }
  }

  print f"{name} {verdict}"
  if verdict == "failed" or verdict == "missing" {
    sick = true
  }
}

if sick {
  exit 4
}
