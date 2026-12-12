# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "get", "path": []}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.get(document, [])?
print (json.encode({ok: json.encode(result)?}) ?? "")
