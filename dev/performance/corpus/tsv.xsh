##! Tab-separated tables as Python's `csv.reader` and `csv.writer` handle them
##! with `delimiter="\t"` and the default quoting.
##!
##! `rows` splits text into rows of fields. A blank line is an empty row and a
##! final newline adds no row. A field that starts with a double quote runs to
##! the closing quote and may hold tabs, newlines and doubled quotes; a quote
##! elsewhere in a field is literal. `render` writes rows with a `\n` after
##! each, quoting a field that holds a tab, a quote or a line break.

## A table that cannot be read as tab-separated rows.
export error TableError = Malformed

## Splits table text into rows of fields.
export pure rows(text: Str) -> Result[List[List[Str]], Error] {
  return plain_rows(text) when "\"" not in text and "\r" not in text
  return quoted_rows(text) when "\r" in text
  # A quote inside a field is literal, so only a line that has a field starting
  # with one needs the character reader, from that line on.
  let lines = text.split("\n")
  var offset = 0
  for index in range(lines.len()) {
    if lines[index].starts_with("\"") or "\t\"" in lines[index] {
      return Ok(plain_rows(text.byte_slice(0, length: offset)) + quoted_rows(text.byte_slice(offset))?)
    }
    offset += lines[index].byte_len() + 1
  }
  plain_rows(text)
}

# Rows of a table without quotes or carriage returns: one row per line.
pure plain_rows(text: Str) -> List[List[Str]] {
  var lines = text.split("\n")
  if lines[-1] == "" {
    lines = lines[..lines.len() - 1]
  }
  [row_fields(line) for line in lines]
}

pure row_fields(line: Str) -> List[Str] {
  if line == "" { [] } else { line.split("\t") }
}

# Rows of a table with quoted fields or carriage returns, character by
# character: a state for the start of a field, an unquoted field, a quoted
# field and a quote seen inside a quoted field.
enum ReaderState { FieldStart, Unquoted, Quoted, QuoteInQuoted }

pure quoted_rows(text: Str) -> Result[List[List[Str]], Error] {
  var table = []
  var row = []
  var field = ""
  var state: ReaderState = FieldStart
  var skip_line_feed = false
  var pending_row = false
  for ch in text {
    if skip_line_feed {
      skip_line_feed = false
      continue when ch == "\n"
    }
    if state == Quoted {
      if ch == "\"" { state = QuoteInQuoted } else { field += ch }
      continue
    }
    if state == QuoteInQuoted {
      if ch == "\"" {
        field += ch
        state = Quoted
        continue
      }
      state = Unquoted
    }
    if ch == "\t" {
      row += [field]
      field = ""
      state = FieldStart
      pending_row = true
    } else if ch == "\n" or ch == "\r" {
      if pending_row or field != "" or state != FieldStart {
        row += [field]
      }
      table += [row]
      row = []
      field = ""
      state = FieldStart
      pending_row = false
      skip_line_feed = ch == "\r"
    } else if ch == "\"" and state == FieldStart {
      state = Quoted
      pending_row = true
    } else {
      field += ch
      state = Unquoted
      pending_row = true
    }
  }
  if state == Quoted {
    return Err(TableError.Malformed("unexpected end of data inside a quoted field"))
  }
  if pending_row or field != "" or state != FieldStart {
    row += [field]
    table += [row]
  }
  table
}

# One field as `csv.writer` writes it with minimal quoting.
pure render_field(field: Str) -> Str {
  if "\t" in field or "\"" in field or "\n" in field or "\r" in field {
    "\"" + field.replace("\"", with: "\"\"") + "\""
  } else {
    field
  }
}

## Writes rows as a table, each followed by a newline. A row with one empty
## field is written as `""`, as `csv.writer` does.
export pure render(table: List[List[Str]]) -> Str {
  [render_row(row) for row in table].join("")
}

pure render_row(row: List[Str]) -> Str {
  if row.len() == 1 and row[0] == "" {
    "\"\"\n"
  } else {
    [render_field(field) for field in row].join("\t") + "\n"
  }
}
