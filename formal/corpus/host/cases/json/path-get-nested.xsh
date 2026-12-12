# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "get", "path": ["items", 1, "k"]}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.get(document, ["items", 1, "k"])?
print (json.encode({ok: json.encode(result)?}) ?? "")
