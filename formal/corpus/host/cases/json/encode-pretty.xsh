# host-trace {"section": "14", "model": {"kind": "encode", "pretty": true, "value": {"record": {"b": {"list": [1, {"record": {"d": 2, "c": {"list": []}}}]}, "a": {"record": {}}, "e": "x"}}}}
let inner: List[Any] = [1, {d: 2, c: []}]

pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode({b: inner, a: {}, e: "x"}, pretty: true))
