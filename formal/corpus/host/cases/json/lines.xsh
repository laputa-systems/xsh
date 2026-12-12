# host-trace {"section": "14", "model": {"kind": "lines", "values": [1, "a", {"record": {"z": 1, "y": null}}, {"list": []}]}}
let values: List[Any] = [1, "a", {z: 1, y: null}, []]

pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode_lines(values))
