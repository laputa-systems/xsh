# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["[\"é\" x]", "[\n  1,\n  2 x\n]", "\n\n  ]", "{\"ü\":\n\"ß\", 9}", "[\"🙂\",\n\"🙂\" x]"]}}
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

for text in ["[\"é\" x]", "[\n  1,\n  2 x\n]", "\n\n  ]", "{\"ü\":\n\"ß\", 9}", "[\"🙂\",\n\"🙂\" x]"] {
  print outcome(json.decode(text))
}
