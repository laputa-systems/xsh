const date_form = rx"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"
const value_form = rx"^-?[0-9]+(\.[0-9]+)?$"

let text = p"/work/metrics.tsv".read_text()?
var lines = text.split("\n")
if lines[lines.len() - 1] == "" {
  lines = lines[0..lines.len() - 1]
}

if lines.is_empty() or lines[0] != "date\tmetric\tvalue" {
  eprint "metrics.tsv: the first line must be the header date, metric, value"
  exit 2
}

var cells: Map[Str] = {}
var clashes: List[Str] = []
var metrics: List[Str] = []
var dates: List[Str] = []
for number in range(1, lines.len()) {
  if lines[number] == "" {
    continue
  }

  let fields = lines[number].split("\t")
  if fields.len() != 3 or ! date_form.matches(fields[0]) or fields[1] == "" or ! value_form.matches(fields[2]) {
    eprint f"metrics.tsv line {number + 1}: not a valid row"
    exit 2
  }
}

for line in lines[1..] {
  if line == "" {
    continue
  }

  let fields = line.split("\t")
  let key = f"{fields[0]} {fields[1]}"
  match cells.get(key) {
    Ok(old) => {
      if old != fields[2] and key not in clashes {
        clashes += [key]
      }
    }
    Err(_) => {
      cells = cells.set(key, fields[2])
      if fields[0] not in dates {
        dates += [fields[0]]
      }

      if fields[1] not in metrics {
        metrics += [fields[1]]
      }
    }
  }
}

var table: List[List[Str]] = [["date"] + (metrics |> sort() |> collect())]
for date in dates |> sort() {
  var row = [date]
  for metric in metrics |> sort() {
    row += [cells.get(f"{date} {metric}") ?? ""]
  }

  table += [row]
}

p"/work/wide.csv".write_atomic(csv.encode(table, headers: false)?)?
print f"{dates.len()} dates, {metrics.len()} metrics"

if ! clashes.is_empty() {
  for key in clashes |> sort() {
    eprint f"conflict {key}"
  }

  exit 4
}
