# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["-0.0", "1.0", "1e2", "1E+2", "-1.5e1", "0.1", "2.5", "1e-2", "9007199254740993", "9007199254740993.0", "9223372036854775808.0", "-9223372036854775808.0", "1e18", "1e300", "5e-324", "1.7976931348623157e308", "1e999", "-1e999"]}}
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
  "-0.0",
  "1.0",
  "1e2",
  "1E+2",
  "-1.5e1",
  "0.1",
  "2.5",
  "1e-2",
  "9007199254740993",
  "9007199254740993.0",
  "9223372036854775808.0",
  "-9223372036854775808.0",
  "1e18",
  "1e300",
  "5e-324",
  "1.7976931348623157e308",
  "1e999",
  "-1e999",
] {
  print outcome(json.decode(text))
}
