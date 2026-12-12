# host-trace {"section": "14", "model": {"kind": "encode", "value": {"list": ["quote \" backslash \\", "tab\tnewline\n", "\u0001\u001f", "é🙂"]}}}
const values = ["quote \" backslash \\", "tab\tnewline\n", "\u{1}\u{1f}", "é🙂"]

pure encoded(result: Result[Str]) -> Str {
  match result {
    Ok(text) => json.encode({ok: text}) ?? "unencodable"
    Err(CodecError.UnsupportedValue {..}) => json.encode({error: "UnsupportedValue"}) ?? ""
    Err(CodecError.Limit {..}) => json.encode({error: "Limit"}) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

print encoded(json.encode(values))
