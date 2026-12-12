# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "set", "path": ["added"], "value": true}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.set(document, ["added"], true)?
print (json.encode({ok: json.encode(result)?}) ?? "")
