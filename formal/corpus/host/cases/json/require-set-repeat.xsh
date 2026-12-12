# host-trace {"section": "14", "model": {"kind": "require-set", "items": ["a", "b", "a"]}}
let decoded = json.decode("""["a", "b", "a"]""")?
let items = decoded.require(Set[Str])?
print (json.encode({ok: json.encode(items)?}) ?? "")
