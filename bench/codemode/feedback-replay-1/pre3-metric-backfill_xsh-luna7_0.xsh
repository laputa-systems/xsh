use svc

pure is_leap(year: Int) -> Bool {
  year % 400 == 0 or (year % 4 == 0 and year % 100 != 0)
}

pure month_days(year: Int, month: Int) -> Int {
  if month == 2 {
    if is_leap(year) { 29 } else { 28 }
  } else if month == 4 or month == 6 or month == 9 or month == 11 {
    30
  } else {
    31
  }
}

pure valid_day(text: Str) -> Bool {
  if text.byte_len() != 10 {
    false
  } else if text[4..5] != "-" or text[7..8] != "-" {
    false
  } else {
    let year_text = text[0..4]
    let month_text = text[5..7]
    let day_text = text[8..10]
    if year_text.delete("0123456789") != "" or month_text.delete("0123456789") != "" or day_text.delete("0123456789") != "" {
      false
    } else {
      let year = year_text as Int
      let month = month_text as Int
      let day = day_text as Int
      year >= 1 and month >= 1 and month <= 12 and day >= 1 and day <= month_days(year, month)
    }
  }
}

pure next_day(text: Str) -> Str {
  let year = text[0..4] as Int
  let month = text[5..7] as Int
  let day = text[8..10] as Int
  let next_year = if month == 12 and day == 31 { year + 1 } else { year }
  let next_month = if day == month_days(year, month) {
    if month == 12 { 1 } else { month + 1 }
  } else {
    month
  }
  let next_date = if day == month_days(year, month) { 1 } else { day + 1 }
  let month_text = if next_month < 10 { f"0{next_month}" } else { f"{next_month}" }
  let day_text = if next_date < 10 { f"0{next_date}" } else { f"{next_date}" }
  f"{next_year}-{month_text}-{day_text}"
}

pure date_range(current: Str, last: Str) -> List[Str] {
  if current == last {
    [current]
  } else {
    [current] + date_range(next_day(current), last)
  }
}

type CsvRow = {day: Str, value: Str}

if args.len() != 4 {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let metric = args[0]
let from_day = args[1]
let to_day = args[2]
let batch_text = args[3]

if !valid_day(from_day) or !valid_day(to_day) or from_day > to_day or batch_text.byte_len() == 0 or batch_text.delete("0123456789") != "" {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let batch_size = batch_text as Int
if batch_size < 1 {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let days = date_range(from_day, to_day)
let points = svc.series_points(metric, from_day, to_day)?
var existing: Map[Bool] = {}
for point in points {
  existing[point.day] = true
}

let csv_text = p"/work/fill.csv".read_text()?
let rows = csv.decode(csv_text)?.require(List[CsvRow])?
var fills: Map[Int] = {}
for row in rows {
  fills[row.day] = row.value as Int
}

var gaps: List[Str] = []
var fillable: List[Str] = []
var unfilled: List[Str] = []
for day in days {
  if day not in existing {
    gaps += [day]
    if day in fills {
      fillable += [day]
    } else {
      unfilled += [day]
    }
  }
}

var filled: List[Str] = []
var failed: List[Str] = []
var batch_points: List[svc.Point] = []
var batch_days: List[Str] = []

for day in fillable {
  batch_points += [svc.Point(day: day, value: fills[day])]
  batch_days += [day]
  if batch_points.len() == batch_size {
    let result = svc.series_backfill(metric, batch_points)
    match result {
      Ok(_) => filled += batch_days
      Err(_) => failed += batch_days
    }
    batch_points = []
    batch_days = []
  }
}

if batch_points.len() > 0 {
  let result = svc.series_backfill(metric, batch_points)
  match result {
    Ok(_) => filled += batch_days
    Err(_) => failed += batch_days
  }
}

print (json.encode({gaps: gaps.len(), filled: filled, unfilled: unfilled, failed: failed})?)
if failed.len() > 0 {
  exit 4
}
