type Row = {date: Str, metric: Str, value: Str}

pure csv_field(value: Str) -> Str {
  if "," in value or "\"" in value {
    f"\"{value.replace("\"", with: "\"\"")}\""
  } else {
    value
  }
}

const date_pattern = rx"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"
const value_pattern = rx"^-?[0-9]+(\.[0-9]+)?$"

let input_text = p"/work/metrics.tsv".read_text()?
let lines = input_text.split("\n")
var invalid = input_text.byte_len() == 0
var rows: List[Row] = []

if !invalid and lines[0] != "date\tmetric\tvalue" {
  invalid = true
}

if !invalid {
  for i in range(lines.len()) {
    if i > 0 and lines[i] != "" {
      let fields = lines[i].split("\t")
      if fields.len() != 3 {
        invalid = true
      } else if !date_pattern.matches(fields[0]) or fields[1].count_chars() == 0 or !value_pattern.matches(fields[2]) {
        invalid = true
      } else {
        rows += [Row(date: fields[0], metric: fields[1], value: fields[2])]
      }
    }
  }
}

if invalid {
  eprint "invalid input"
  exit 2
}

var values: Map[Str] = {}
var conflict_keys: Map[Bool] = {}
var metrics_seen: Map[Bool] = {}
var dates_seen: Map[Bool] = {}
var metrics: List[Str] = []
var dates: List[Str] = []

for row in rows {
  let key = row.date + "\t" + row.metric
  if key in values {
    if values.get(key)? != row.value {
      conflict_keys[key] = true
    }
  } else {
    values[key] = row.value
  }

  if row.metric not in metrics_seen {
    metrics_seen[row.metric] = true
    metrics += [row.metric]
  }
  if row.date not in dates_seen {
    dates_seen[row.date] = true
    dates += [row.date]
  }
}

if conflict_keys.len() > 0 {
  var messages: List[Str] = []
  for {key, value} in conflict_keys {
    let fields = key.split("\t")
    messages += [f"conflict {fields[0]} {fields[1]}"]
  }
  let sorted_messages = messages |> sort()
  for message in sorted_messages {
    eprint message
  }
  exit 4
}

let sorted_metrics = metrics |> sort()
let sorted_dates = dates |> sort()
var output = ""

var header: List[Str] = ["date"]
header += sorted_metrics
var encoded_header: List[Str] = []
for field in header {
  encoded_header += [csv_field(field)]
}
output += encoded_header.join(",") + "\n"

for date in sorted_dates {
  var fields: List[Str] = [date]
  for metric in sorted_metrics {
    let key = date + "\t" + metric
    fields += [values.get(key) ?? ""]
  }
  var encoded_fields: List[Str] = []
  for field in fields {
    encoded_fields += [csv_field(field)]
  }
  output += encoded_fields.join(",") + "\n"
}

p"/work/wide.csv".write_atomic(output)?
print f"{sorted_dates.len()} dates, {sorted_metrics.len()} metrics"
