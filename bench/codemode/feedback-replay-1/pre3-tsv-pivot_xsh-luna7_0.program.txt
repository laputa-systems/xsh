pure csv_field(value: Str) -> Str {
  if "," in value or "\"" in value {
    f"\"{value.replace("\"", with: "\"\"")}\""
  } else {
    value
  }
}

const date_pattern = rx"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"
const value_pattern = rx"^-?[0-9]+(\.[0-9]+)?$"

let input_path = p"/work/metrics.tsv"
let text = input_path.read_text()?
let lines = text.split("\n")

if lines.len() == 0 or lines[0] != "date\tmetric\tvalue" {
  eprint "invalid input"
  exit 2
}

var values: Map[Str] = {}
var metric_seen: Map[Bool] = {}
var date_seen: Map[Bool] = {}
var metrics: List[Str] = []
var dates: List[Str] = []
var conflicting: List[Str] = []

for line in lines[1..] {
  if line != "" {
    let fields = line.split("\t")
    if fields.len() != 3 {
      eprint "invalid input"
      exit 2
    }

    let date = fields[0]
    let metric = fields[1]
    let value = fields[2]

    if !date_pattern.matches(date) or metric == "" or !value_pattern.matches(value) {
      eprint "invalid input"
      exit 2
    }

    if date not in date_seen {
      date_seen[date] = true
      dates += [date]
    }
    if metric not in metric_seen {
      metric_seen[metric] = true
      metrics += [metric]
    }

    let key = date + "\t" + metric
    if key in values {
      if values.get(key)? != value and key not in conflicting {
        conflicting += [key]
      }
    } else {
      values[key] = value
    }
  }
}

if conflicting.len() > 0 {
  var messages: List[Str] = []
  for key in conflicting {
    let parts = key.split("\t")
    messages += [f"conflict {parts[0]} {parts[1]}"]
  }
  for message in messages |> sort() {
    eprint message
  }
  exit 4
}

let ordered_metrics = metrics |> sort()
let ordered_dates = dates |> sort()

var output = "date"
for metric in ordered_metrics {
  output += "," + csv_field(metric)
}
output += "\n"

for date in ordered_dates {
  var fields: List[Str] = [csv_field(date)]
  for metric in ordered_metrics {
    let key = date + "\t" + metric
    fields += [csv_field(values.get(key) ?? "")]
  }
  output += fields.join(",") + "\n"
}

p"/work/wide.csv".write_atomic(output)?
print f"{ordered_dates.len()} dates, {ordered_metrics.len()} metrics"
