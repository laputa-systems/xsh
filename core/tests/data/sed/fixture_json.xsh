##! Serialization shared by the GNU sed fixture generator and its byte-exact test.
use cases

# Match json.dumps separators, escapes and documented row order.
proc json_row(case: cases.Case) [error] -> Result[Str] {
  let environment = case.env |> sort-by { |word| word.split("=")[0] }
  json.encode({...case, env: environment}, ensure_ascii: true, spaced: true, field_order: [
    "name", "args", "stdin", "show", "env", "setup", "skip",
  ])
}

## Serialize cases.jsonl, including the newline after each row.
export proc encode_rows(rows: List[cases.Case]) [error] -> Result[Str, Error] {
  let lines = [json_row(case)? + "\n" for case in rows]
  Ok(lines.join(""))
}
