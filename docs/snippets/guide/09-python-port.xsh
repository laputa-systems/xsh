type Row = {name: Str, enabled: Bool}

let raw = json.decode("""
  [{"name": "web two", "enabled": true},
   {"name": "mail", "enabled": true},
   {"name": "db", "enabled": false}]
  """)?
let rows = raw.require(List[Row])?
let names = [row.name for row in rows if row.enabled] |> sort()
let output = run.text printf "<%s>\n" @names
print (output.trim())
