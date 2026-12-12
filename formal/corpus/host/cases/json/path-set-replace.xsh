# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "set", "path": ["items", 1, "k"], "value": 5}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.set(document, ["items", 1, "k"], 5)?
print (json.encode({ok: json.encode(result)?}) ?? "")
