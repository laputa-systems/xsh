# host-trace {"section": "14", "model": {"kind": "nesting", "depth": 128}}
pure outcome(result: Result[Any]) -> Str {
  match result {
    Ok(value) => "{\"ok\":" + (json.encode(value) ?? "unencodable") + "}"
    Err(CodecError.Syntax {line, column, offset, ..}) => json.encode(
      {error: "Syntax", line: line, column: column, offset: offset},
    ) ?? ""
    Err(CodecError.Overflow {line, column, offset, ..}) => json.encode(
      {error: "Overflow", line: line, column: column, offset: offset},
    ) ?? ""
    Err(CodecError.DuplicateKey {line, column, offset, ..}) => json.encode(
      {error: "DuplicateKey", line: line, column: column, offset: offset},
    ) ?? ""
    Err(CodecError.Limit {line, column, offset, ..}) => json.encode(
      {error: "Limit", line: line, column: column, offset: offset},
    ) ?? ""
    Err(CodecError.Encoding {line, column, offset, ..}) => json.encode(
      {error: "Encoding", line: line, column: column, offset: offset},
    ) ?? ""
    Err(error) => json.encode({error: "other", message: error.message}) ?? ""
  }
}

var opened = ""
var closed = ""

for _ in range(128) {
  opened += "["
  closed += "]"
}

print outcome(json.decode(opened + closed))
