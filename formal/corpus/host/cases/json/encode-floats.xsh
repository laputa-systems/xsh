# host-trace {"section": "14", "model": {"kind": "encode", "value": {"list": [{"float": "2.5"}, {"float": "0.1"}, {"float": "1e300"}, {"float": "-1.5e-7"}, {"float": "5e-324"}, {"float": "1.0"}]}}}
let values = [2.5, 0.1, 1e300, -1.5e-7, 5e-324, 1.0]

pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode(values))
