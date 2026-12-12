# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["0", "-0", "7", "-42", "9223372036854775807", "-9223372036854775808", "9223372036854775808", "-9223372036854775809", "18446744073709551616", "  7  "]}}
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

for text in [
  "0",
  "-0",
  "7",
  "-42",
  "9223372036854775807",
  "-9223372036854775808",
  "9223372036854775808",
  "-9223372036854775809",
  "18446744073709551616",
  "  7  ",
] {
  print outcome(json.decode(text))
}
