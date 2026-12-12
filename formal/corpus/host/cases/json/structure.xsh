# host-trace {"section": "14", "model": {"kind": "decode", "texts": ["[]", "{}", " [ ] ", "[1,2]", "[1 2]", "[1,]", "[,1]", "{\"a\":1,}", "[1] x", "", "   ", "[{\"index\":0,", "{\"b\":1,\"a\":[true,false,null]}", "nul", "nulls", "{1:2}", "{\"a\" 1}", "[\"a\"]]", "\n{\"z\": [\n  1,\n  2\n]}\n"]}}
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
  "[]",
  "{}",
  " [ ] ",
  "[1,2]",
  "[1 2]",
  "[1,]",
  "[,1]",
  "{\"a\":1,}",
  "[1] x",
  "",
  "   ",
  "[{\"index\":0,",
  "{\"b\":1,\"a\":[true,false,null]}",
  "nul",
  "nulls",
  "{1:2}",
  "{\"a\" 1}",
  "[\"a\"]]",
  "\n{\"z\": [\n  1,\n  2\n]}\n",
] {
  print outcome(json.decode(text))
}
