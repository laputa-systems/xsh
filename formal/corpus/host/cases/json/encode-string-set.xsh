# host-trace {"section": "14", "model": {"kind": "encode", "value": {"strset": ["pear", "apple", "Zebra", "fig"]}}}
pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode(set.from(["pear", "apple", "Zebra", "fig"])))
