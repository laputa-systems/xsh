# host-trace {"section": "14", "model": {"kind": "path", "text": "{\"items\":[1,{\"k\":null}],\"name\":\"n\"}", "op": "get-or", "path": ["missing"], "value": "fallback"}}
let document = json.decode("""{"items":[1,{"k":null}],"name":"n"}""")?
let result = json.get(document, ["missing"], "fallback")
print (json.encode({ok: json.encode(result)?}) ?? "")
