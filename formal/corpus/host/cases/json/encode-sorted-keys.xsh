# host-trace {"section": "14", "model": {"kind": "encode", "value": {"record": {"zeta": 1, "alpha": {"record": {"d": null, "c": {"list": [3, 1, 2]}}}, "Mid": "m", "a_b": -7}}}}
pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode({zeta: 1, alpha: {d: null, c: [3, 1, 2]}, Mid: "m", a_b: -7}))
