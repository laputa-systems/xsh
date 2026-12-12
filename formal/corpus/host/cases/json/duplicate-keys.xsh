# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["{\"a\":1,\"a\":2}", "{\"a\":1,\"b\":2,\"a\":3}", "{\"outer\":{\"x\":1,\"x\":2}}", "[{\"a\":1},{\"a\":1,\"a\":2}]", "{\"k\\u0065y\":1,\"key\":2}", "{\"a\":1,\"a\":2 x", "{\"a\":1,\"a\":99999999999999999999}", "{\"a\": 1,\n \"a\": 2}", "{\"a\":{\"x\":1,\"x\":2},\"a\":2}", "{\"a\":1,\"A\":2}"]}}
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
  "{\"a\":1,\"a\":2}",
  "{\"a\":1,\"b\":2,\"a\":3}",
  "{\"outer\":{\"x\":1,\"x\":2}}",
  "[{\"a\":1},{\"a\":1,\"a\":2}]",
  "{\"k\\u0065y\":1,\"key\":2}",
  "{\"a\":1,\"a\":2 x",
  "{\"a\":1,\"a\":99999999999999999999}",
  "{\"a\": 1,\n \"a\": 2}",
  "{\"a\":{\"x\":1,\"x\":2},\"a\":2}",
  "{\"a\":1,\"A\":2}",
] {
  print outcome(json.decode(text))
}
