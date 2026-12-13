const wanted = ["order_id", "user_id", "name", "country", "amount"]

pure column(header: List[Str], name: Str) -> Int? {
  let found = [i for i in range(header.len()) if header[i] == name]
  if found.is_empty() { null } else { found[0] }
}

proc table(file: Path) -> Result[List[List[Str]]] {
  [line.split(",") for line in file.read_text()?.lines() if ! line.is_empty()]
}

let users = table(p"/work/users.csv")?
let orders = table(p"/work/orders.csv")?
let user_key = column(users[0], "user_id")
let user_name = column(users[0], "name")
let user_country = column(users[0], "country")
let order_id = column(orders[0], "order_id")
let order_user = column(orders[0], "user_id")
let order_amount = column(orders[0], "amount")

if user_key == null or user_name == null or user_country == null or order_id == null or order_user == null or order_amount == null {
  eprint "users.csv needs user_id, name, country; orders.csv needs order_id, user_id, amount"
  exit 2
}

var by_id: Map[List[Str]] = {}
for row in users[1..] {
  if row.len() != users[0].len() {
    continue
  }

  by_id = by_id.set(row[user_key], row)
}

var joined: List[List[Str]] = [wanted]
var skipped = 0
for row in orders[1..] {
  if row.len() != orders[0].len() {
    continue
  }

  match by_id.get(row[order_user]) {
    Ok(owner) => joined += [[row[order_id], row[order_user], owner[user_name], owner[user_country], row[order_amount]]]
    Err(_) => skipped += 1
  }
}

p"/work/joined.csv".write_atomic(csv.encode(joined, headers: false)?)?
print (joined.len() - 1)
if skipped > 0 {
  eprint f"skipped {skipped}"
}
