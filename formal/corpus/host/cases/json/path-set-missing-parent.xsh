# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "set", "path": ["absent", "k"], "value": 1}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.set(document, ["absent", "k"], 1)?
print (json.encode({ok: json.encode(result)?}) ?? "")
