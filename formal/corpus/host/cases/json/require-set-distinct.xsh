# host-trace {"section": "14", "model": {"kind": "require-set", "items": ["pear", "apple", "Zebra"]}}
let decoded = json.decode("""["pear", "apple", "Zebra"]""")?
let items = decoded.require(Set[Str])?
print (json.encode({ok: json.encode(items)?}) ?? "")
