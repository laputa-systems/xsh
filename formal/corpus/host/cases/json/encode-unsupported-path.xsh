# host-trace {"section": "14", "model": {"kind": "encode", "value": {"record": {"items": {"list": [1, {"path": "a"}]}}}}}
const path_item = p"a"
let item: Any = path_item

pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode({items: [1, item]}))
