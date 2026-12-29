use svc

type Total = {team: Str, service: Str, cents: Int}

pure valid_cents(text: Str, start: Int) -> Bool {
  let size = text.byte_len()
  if size == start {
    return false
  }
  for i in range(size - start) {
    let digit = text.byte_at(start + i) ?? -1
    if digit < 48 or digit > 57 {
      return false
    }
  }
  true
}

pure read_cents(text: Str, start: Int) -> Int {
  var amount = 0
  for i in range(text.byte_len() - start) {
    let digit = text.byte_at(start + i) ?? 48
    amount = amount * 10 + (digit - 48)
  }
  if start == 1 { -amount } else { amount }
}

if args.len() != 1 {
  eprint "usage: main.xsh YYYY-MM"
  exit 2
}

let month = args[0]
let months = ["01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12"]
if month[0..4] == "0000" or month[5..7] not in months {
  eprint "invalid billing month"
  exit 2
}

let roster = svc.teams_list(month)?
var known: Map[Bool] = {}
for team in roster {
  known[team] = true
}

var unknown: Map[Bool] = {}
let empty_services: Map[Int] = {}
var by_team: Map[Map[Int]] = {}
var malformed = 0
var cursor = ""

while true {
  let response = svc.billing_page(cursor)
  if response is Err(_) {
    eprint "could not read billing page"
    exit 4
  }
  let page = response?

  for charge in page.records {
    continue if charge.month != month

    let start = if charge.cents.starts_with("-") { 1 } else { 0 }
    if !valid_cents(charge.cents, start) {
      malformed += 1
      continue
    }

    let team = charge.team
    if !(known.get(team) ?? false) {
      unknown[team] = true
      continue
    }

    let service = charge.service
    let amount = read_cents(charge.cents, start)
    var by_service = by_team.get(team) ?? empty_services
    let previous = by_service.get(service) ?? 0
    by_service[service] = previous + amount
    by_team[team] = by_service
  }

  if page.next == "" {
    break
  }
  cursor = page.next
}

var totals: List[Total] = []
let ordered_teams = by_team.keys() |> sort()
for team in ordered_teams {
  let by_service = by_team.get(team)?
  let ordered_services = by_service.keys() |> sort()
  for service in ordered_services {
    let cents = by_service.get(service)?
    totals += [Total(team: team, service: service, cents: cents)]
  }
}

let unknown_teams = unknown.keys() |> sort()
let report = {month: month, totals: totals, unknownTeams: unknown_teams, malformed: malformed}
print (json.encode(report)?)
