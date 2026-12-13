use svc

const day_form = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})$"
const digits = rx"^[0-9]+$"
const day_ns = 86400000000000

type Fill = {day: Str, value: Int}

error DayError = Bad(text: Str)

## The epoch nanoseconds of a real calendar day written YYYY-MM-DD.
proc day_start(text: Str) -> Result[Int] {
  let parts = day_form.captures(text)
  if parts.is_empty() {
    return Err(DayError.Bad(text:))
  }

  time.from_calendar(parts[1] as Int, parts[2] as Int, parts[3] as Int, utc: true)
}

cli main(metric: Str, first: Str, last: Str, batch: Str) {
  let from_ns: Int? = match day_start(first) {
    Ok(ns) => ns
    Err(_) => null
  }

  let to_ns: Int? = match day_start(last) {
    Ok(ns) => ns
    Err(_) => null
  }

  if from_ns == null or to_ns == null or from_ns > to_ns or ! digits.matches(batch) or batch as Int < 1 {
    eprint "usage: METRIC FROM TO BATCH, with FROM and TO written YYYY-MM-DD, FROM not after TO, and BATCH a positive integer"
    exit 2
  }

  let size = batch as Int
  var local: Map[Int] = {}
  for row in csv.read(p"/work/fill.csv", headers: false)?.require(List[List[Str]])? |> drop(1) {
    local = local.set(row[0], row[1] as Int)
  }

  let held = [p.day for p in svc.series_points(metric, first, last)?]
  var gaps: List[Str] = []
  var moment: Int = from_ns
  while moment <= to_ns {
    let day = time.format(moment, "%Y-%m-%d", utc: true)?
    if day not in held {
      gaps += [day]
    }

    moment += day_ns
  }

  let known = local.keys()
  let fillable = [d for d in gaps if d in known]
  var filled: List[Str] = []
  var failed: List[Str] = []
  var start = 0
  while start < fillable.len() {
    let stop = if start + size > fillable.len() { fillable.len() } else { start + size }
    let days = fillable[start..stop]
    let points = [Fill(day: d, value: local.get(d) ?? 0) for d in days]
    match svc.series_backfill(metric, points) {
      Ok(_) => filled += days
      Err(_) => failed += days
    }

    start = stop
  }

  if fillable.is_empty() {
    let _ = svc.series_backfill(metric, [])
  }

  let unfilled = [d for d in gaps if d not in fillable]
  print (json.encode({gaps: gaps.len(), filled: filled, unfilled: unfilled, failed: failed})?)
  if ! failed.is_empty() {
    exit 4
  }
}
