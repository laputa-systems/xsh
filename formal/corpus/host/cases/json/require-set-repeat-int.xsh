# host-trace {"section": "14", "model": {"kind": "require-set", "items": [1, 2, 2]}}
let decoded = json.decode("""[1, 2, 2]""")?
let items = decoded.require(Set[Int])?
print (json.encode({ok: json.encode(items)?}) ?? "")
