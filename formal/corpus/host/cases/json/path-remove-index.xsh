# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "remove", "path": ["items", 0]}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.remove(document, ["items", 0])?
print (json.encode({ok: json.encode(result)?}) ?? "")
