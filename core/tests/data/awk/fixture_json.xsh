##! Serialization shared by the GNU awk fixture generator and its byte-exact test.

## One row of cases.json, as the native test reads it. Mappings are lists of [key, value] pairs; text that is not
## valid UTF-8 is in the matching `_b64` field instead.
export type Stored = {
  name: Str,
  args: List[Str],
  stdin: Str,
  stdin_b64: Str,
  files: List[List[Str]],
  files_b64: List[List[Str]],
  modes: List[List[Str]],
  links: List[List[Str]],
  dirs: List[Str],
  env: List[List[Str]],
  stdout: Str,
  stdout_b64: Str,
  stderr: Str,
  stderr_b64: Str,
  status: Int,
  xsh: List[List[Str]],
  loose: List[Str],
}

# One row as Python's json.dump wrote it: fields in declaration order, compact separators, non-ASCII text kept.
proc encoded(row: Stored) [error] -> Result[Str] {
  json.encode(row, field_order: [
    "name", "args", "stdin", "stdin_b64", "files", "files_b64", "modes", "links", "dirs", "env",
    "stdout", "stdout_b64", "stderr", "stderr_b64", "status", "xsh", "loose",
  ])
}

## Serialize cases.json or a matrix shard, including its final newline.
export proc encode_rows(rows: List[Stored]) [error] -> Result[Str, Error] {
  let texts = [encoded(row)? for row in rows]
  Ok("[" + texts.join(",") + "]\n")
}
