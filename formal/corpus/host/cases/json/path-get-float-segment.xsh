# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "get", "path": ["items", {"float": "1.5"}]}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.get(document, ["items", 1.5])?
print (json.encode({ok: json.encode(result)?}) ?? "")
