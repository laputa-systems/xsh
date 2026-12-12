# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["\"\"", "\"plain\"", "\"\\u00e9\\u00E9\"", "\"\\ud83d\\ude42\"", "\"a\\nb\\t\\\"c\\\\d\\/\"", "\"\\b\\f\\r\"", "\"\\u0000\"", "\"\\ud800\"", "\"\\udc00\"", "\"\\ud800\\u0041\"", "\"\\ud800x\"", "\"a\tb\"", "\"\\x\"", "\"\\u12\"", "\"unterminated"]}}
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
  "\"\"",
  "\"plain\"",
  "\"\\u00e9\\u00E9\"",
  "\"\\ud83d\\ude42\"",
  "\"a\\nb\\t\\\"c\\\\d\\/\"",
  "\"\\b\\f\\r\"",
  "\"\\u0000\"",
  "\"\\ud800\"",
  "\"\\udc00\"",
  "\"\\ud800\\u0041\"",
  "\"\\ud800x\"",
  "\"a\tb\"",
  "\"\\x\"",
  "\"\\u12\"",
  "\"unterminated",
] {
  print outcome(json.decode(text))
}
