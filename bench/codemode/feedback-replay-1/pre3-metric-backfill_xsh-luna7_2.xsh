use svc

type Batch = List[svc.Point]
type Report = {gaps: Int, filled: List[Str], unfilled: List[Str], failed: List[Str]}

pure leap_year(year: Int) -> Bool {
  year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
}

pure valid_day(day: Str) -> Bool {
  if day.count_chars() != 10 {
    false
  } else if day[4..5] != "-" or day[7..8] != "-" {
    false
  } else if day[..4].delete("0123456789") != "" or day[5..7].delete("0123456789") != "" or day[8..].delete("0123456789") != "" {
    false
  } else {
    let year = day[..4] as Int
    let month = day[5..7] as Int
    let date = day[8..] as Int
    if year < 1 or month < 1 or month > 12 or date < 1 {
      false
    } else if month == 2 {
      if leap_year(year) { date <= 29 } else { date <= 28 }
    } else if month == 4 or month == 6 or month == 9 or month == 11 {
      date <= 30
    } else {
      date <= 31
    }
  }
}

pure two_digits(n: Int) -> Str {
  if n < 10 { f"0{n}" } else { f"{n}" }
}

pure four_digits(n: Int) -> Str {
  if n < 10 {
    f"000{n}"
  } else if n < 100 {
    f"00{n}"
  } else if n < 1000 {
    f"0{n}"
  } else {
    f"{n}"
  }
}

pure next_day(day: Str) -> Str {
  let year = day[..4] as Int
  let month = day[5..7] as Int
  let date = day[8..] as Int
  let limit = if month == 2 {
    if leap_year(year) { 29 } else { 28 }
  } else if month == 4 or month == 6 or month == 9 or month == 11 {
    30
  } else {
    31
  }
  if date < limit {
    f"{day[..8]}{two_digits(date + 1)}"
  } else if month < 12 {
    f"{four_digits(year)}-{two_digits(month + 1)}-01"
  } else {
    f"{four_digits(year + 1)}-01-01"
  }
}

if args.len() != 4 {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let metric = args[0]
let from_day = args[1]
let to_day = args[2]
let batch_text = args[3]

if !valid_day(from_day) or !valid_day(to_day) or from_day > to_day or batch_text == "" or batch_text.delete("0123456789") != "" {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let batch_size = batch_text as Int
if batch_size < 1 {
  eprint "usage: METRIC FROM TO BATCH"
  exit 2
}

let response = svc.series_points(metric, from_day, to_day)?
var existing: List[Str] = []
for point in response {
  existing += [point.day]
}

var fill_values: Map[Int] = {}
for line in p"/work/fill.csv".lines()? {
  if line != "day,value" and line.count_chars() >= 12 and line[10..11] == "," {
    let day = line[..10]
    if valid_day(day) {
      fill_values[day] = line[11..] as Int
    }
  }
}

var all_days: List[Str] = []
var day = from_day
while day <= to_day {
  all_days += [day]
  day = next_day(day)
}

var gaps = 0
var fillable: List[svc.Point> = []
var unfilled: List[Str] = []
for current_day in all_days {
  if current_day not in existing {
    gaps += 1
    if current_day in fill_values {
      fillable += [svc.Point(day: current_day, value: fill_values.get(current_day)?)]
    } else {
      unfilled += [current_day]
    }
  }
}

var batches: List[Batch] = []
var current_batch: Batch = []
for point in fillable {
  current_batch += [point]
  if current_batch.len() == batch_size {
    batches += [current_batch]
    current_batch = []
  }
}
if current_batch.len() > 0 {
  batches += [current_batch]
}

var filled: List[Str] = []
var failed: List[Str] = []
for points in batches {
  let result = svc.series_backfill(metric, points)
  match result {
    Ok(_) => {
      for point in points {
        filled += [point.day]
      }
    }
    Err(_) => {
      for point in points {
        failed += [point.day]
      }
    }
  }
}

let report = Report(gaps: gaps, filled: filled, unfilled: unfilled, failed: failed)
print (json.encode(report)?)
exit 4 when failed.len() > 0
