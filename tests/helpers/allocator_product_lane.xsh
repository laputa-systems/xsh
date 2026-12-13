type Service = {name: Str, port: Int, tags: List[Str]}

const raw = """
  [{"name": "api", "port": 8080, "tags": ["web", "public"]},
   {"name": "db", "port": 5432, "tags": ["storage"]}]
  """

let services = json.decode(raw)?.require(List[Service])?
let report = [f"{item.name}:{item.port}={item.tags.join(",")}" for item in services]
let messages = [f"{i}:{report.join(";")}" for i in range(128)]
assert messages.len() == 128
print report.join("|")
print f"records={messages.len()}"
