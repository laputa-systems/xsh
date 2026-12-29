use svc

type Desired = {name: Str, rtype: Str, value: Str}

pure key_of(name: Str, rtype: Str) -> Str {
  name + "\t" + rtype
}

let zone = args[0]
let owner = args[1]

var wanted: Map[Str] = {}
for line in fp"/work/records".read_text()?.lines() {
  let text = line.trim()
  if text.is_empty() or text.starts_with("#") {
    continue
  }

  let fields = text.fields()
  if fields.len() == 3 {
    wanted = wanted.set(key_of(fields[0], fields[1]), fields[2])
  }
}

var managed_id: Map[Str] = {}
var managed_value: Map[Str] = {}
var every_id: Map[Str] = {}
for record in svc.dns_list(zone)? {
  let key = key_of(record.name, record.rtype)
  every_id = every_id.set(key, record.id)
  if record.owner == owner {
    managed_id = managed_id.set(key, record.id)
    managed_value = managed_value.set(key, record.value)
  }
}

var created: List[Str] = []
var create_keys: List[Str] = []
for key in wanted.keys() {
  if ! (key in managed_id.keys()) {
    create_keys += [key]
  }
}
for key in create_keys |> sort-by { |item| item } {
  let parts = key.split("\t")
  let made = svc.dns_create(zone, parts[0], parts[1], wanted.get(key) ?? "", owner)?
  created += [made.id]
}

var updated: List[Str] = []
var update_keys: List[Str] = []
for key in wanted.keys() {
  if key in managed_id.keys() and (managed_value.get(key) ?? "") != (wanted.get(key) ?? "") {
    update_keys += [key]
  }
}
for key in update_keys |> sort-by { |item| item } {
  let made = svc.dns_update(managed_id.get(key) ?? "", wanted.get(key) ?? "")?
  updated += [made.id]
}

var deleted: List[Str] = []
var delete_keys: List[Str] = []
for key in every_id.keys() {
  if ! (key in wanted.keys()) {
    delete_keys += [key]
  }
}
for key in delete_keys |> sort-by { |item| item } {
  let made = svc.dns_delete(every_id.get(key) ?? "")?
  deleted += [made.id]
}

let text = json.encode({created: created, updated: updated, deleted: deleted})?
print $text
