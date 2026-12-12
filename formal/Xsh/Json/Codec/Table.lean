import Xsh.Json.Compatibility
import Xsh.Json.Codec.Format
import Xsh.Json.CodecError

/-!
SPEC 14, CSV and TSV: `csv.decode`, `csv.encode`, `codec.decode("tsv", ...)`
and their options.

Two dialects share one record structure:

* CSV (`csv.*`, and `codec.*` with `"csv"`): a field is either bare text, or
  quoted with `"` (a `""` inside stands for one `"`, and a quoted field may
  hold the delimiter and line breaks). A `"` inside bare text is a syntax
  error, and so is anything but a delimiter or a line end after a closing
  quote.
* TSV (`codec.*` with `"tsv"`): no quoting. A backslash escapes the next
  character: `\t`, `\n`, `\r` and `\0` stand for tab, line feed, carriage
  return and NUL, and a backslash before any other character stands for that
  character. A backslash at the end of the input is a syntax error.

Records end at a line feed or a carriage return and line feed. An empty line
is no record. Every record has as many fields as the first one; a record
that does not is a syntax error at the line it starts on, column 1. Malformed
fields and width mismatches are both `CodecError.Syntax`. With
`headers: true` (the default) the first record names the fields, the names
must be unique (`DuplicateKey`), and each later record decodes as a
`Map[Str, Str]`; with `headers: false` every record decodes as a
`List[Str]`. Fields are never trimmed or typed (typing is `decode_as`,
`Xsh.Json.Codec.Lexical`).

A delimiter is one ASCII character other than NUL, CR, LF and `"`
(`CodecError.Options` otherwise). The default is `,` for CSV and tab for
TSV; `codec.*` uses the defaults and takes no options.

Encoding writes one line per row, each ending in a line feed:

* Rows that are records share one set of columns: `columns:` when given
  (no repeats, `Options` otherwise), else the first record's keys in key
  order. A record with a key that is not a column, or without one of the
  columns, is `UnsupportedValue`. The header line is written when `headers`
  is true.
* Rows that are lists have the first row's width and no header line;
  `columns:` needs record rows.
* A field is a `Str`, an `Int`, a `Float`, a `Bool` (`true`, `false`) or
  null (empty); anything else is `UnsupportedValue`, and so is mixing record
  and list rows or a row that is neither.
* CSV quotes a field that holds the delimiter, `"`, CR or LF, and the one
  field of a record whose only field is empty. With `escape_formulas: true`
  a field that starts with `=`, `+`, `-`, `@`, tab or CR gets a leading `'`
  and is quoted.
* TSV writes `\\`, `\t`, `\n` and `\r` for a backslash, tab, line feed and
  carriage return; a record whose only field is empty cannot be written.
-/

namespace Xsh.Json.Codec.Table

open Xsh.Json.Path (Value FiniteFloat)

inductive Dialect where
  | csv
  | tsv
  deriving DecidableEq, Repr

/-- The dialect `codec.*` uses for a table format. -/
def Dialect.ofFormat? : Format → Option Dialect
  | .csv => some .csv
  | .tsv => some .tsv
  | _ => none

def defaultDelimiter : Dialect → Char
  | .csv => ','
  | .tsv => '\t'

/-- One ASCII character other than NUL, CR, LF and `"`. -/
def validDelimiter (text : String) : Option Char :=
  match text.toList with
  | [char] =>
      if char.toNat < 128 ∧ char ≠ '\x00' ∧ char ≠ '\r' ∧ char ≠ '\n' ∧ char ≠ '"' then some char
      else none
  | _ => none

inductive Failure where
  /-- A malformed field in the record that starts at `line`. The runtime
  reports the line and column where the field goes wrong, which is on that
  line or a later one when a quoted field spans lines. -/
  | malformed (line : Nat)
  /-- A record whose width differs from the first record's, at the line it
  starts on and column 1. -/
  | width (line : Nat)
  /-- A repeated header name. -/
  | duplicateKey
  | unsupportedValue
  | options
  deriving DecidableEq, Repr

/-- The `CodecError` variant a failure is reported as. -/
def Failure.variant : Failure → Xsh.Json.CodecError.Variant
  | .malformed _ | .width _ => .syntax
  | .duplicateKey => .duplicateKey
  | .unsupportedValue => .unsupportedValue
  | .options => .options

/-- A record and the line it starts on. -/
structure Record where
  line : Nat
  fields : List String
  deriving DecidableEq, Repr

/-- The end of a record: a line feed, a carriage return and line feed, or the
end of the input. The rest after it, if it is one. -/
def lineEnd? : List Char → Option (List Char)
  | [] => some []
  | '\n' :: rest => some rest
  | '\r' :: '\n' :: rest => some rest
  | _ => none

def newlines (chars : List Char) : Nat := (chars.filter (· = '\n')).length

/-- The rest of a quoted CSV field after its opening quote: its text and what
follows the closing quote. -/
def quoted : List Char → List Char → Option (String × List Char)
  | seen, '"' :: '"' :: rest => quoted ('"' :: seen) rest
  | seen, '"' :: rest => some (String.ofList seen.reverse, rest)
  | seen, char :: rest => quoted (char :: seen) rest
  | _, [] => none

/-- Bare CSV text up to a delimiter or a line end; a quote in it fails. -/
def bare (delimiter : Char) : List Char → List Char → Option (String × List Char)
  | seen, [] => some (String.ofList seen.reverse, [])
  | seen, char :: rest =>
      if char = delimiter ∨ (lineEnd? (char :: rest)).isSome then
        some (String.ofList seen.reverse, char :: rest)
      else if char = '"' then none
      else bare delimiter (char :: seen) rest

/-- A TSV field up to a delimiter or a line end, with its escapes undone. -/
def escaped (delimiter : Char) : List Char → List Char → Option (String × List Char)
  | seen, [] => some (String.ofList seen.reverse, [])
  | _, ['\\'] => none
  | seen, '\\' :: char :: rest =>
      let decoded := match char with
        | 't' => '\t'
        | 'n' => '\n'
        | 'r' => '\r'
        | '0' => '\x00'
        | other => other
      escaped delimiter (decoded :: seen) rest
  | seen, char :: rest =>
      if char = delimiter ∨ (lineEnd? (char :: rest)).isSome then
        some (String.ofList seen.reverse, char :: rest)
      else escaped delimiter (char :: seen) rest

/-- One field, and the input after it. -/
def field (dialect : Dialect) (delimiter : Char) (input : List Char) :
    Option (String × List Char) :=
  match dialect, input with
  | .csv, '"' :: rest => do
      let (text, after) ← quoted [] rest
      match after with
      | char :: _ =>
          if char = delimiter ∨ (lineEnd? after).isSome then some (text, after) else none
      | [] => some (text, [])
  | .csv, _ => bare delimiter [] input
  | .tsv, _ => escaped delimiter [] input

/-- The fields of one record and the input after its line end. `fuel` bounds
the number of fields. -/
def fields (dialect : Dialect) (delimiter : Char) :
    Nat → List Char → Option (List String × List Char)
  | 0, _ => none
  | fuel + 1, input => do
      let (text, after) ← field dialect delimiter input
      match after with
      | char :: rest =>
          if char = delimiter then do
            let (more, tail) ← fields dialect delimiter fuel rest
            some (text :: more, tail)
          else do
            let tail ← lineEnd? after
            some ([text], tail)
      | [] => some ([text], [])

/-- Every record of the input, skipping empty lines. -/
def records (dialect : Dialect) (delimiter : Char) :
    Nat → Nat → List Char → Except Failure (List Record)
  | 0, _, _ => .ok []
  | _ + 1, _, [] => .ok []
  | fuel + 1, line, '\n' :: rest => records dialect delimiter fuel (line + 1) rest
  | fuel + 1, line, '\r' :: '\n' :: rest => records dialect delimiter fuel (line + 1) rest
  | fuel + 1, line, input =>
      match fields dialect delimiter (input.length + 1) input with
      | none => .error (.malformed line)
      | some (texts, rest) =>
          let used := input.take (input.length - rest.length)
          match records dialect delimiter fuel (line + newlines used) rest with
          | .ok more => .ok ({ line, fields := texts } :: more)
          | .error failure => .error failure

/-- The first record whose width differs from the first record's. -/
def checkWidths : List Record → Except Failure Unit
  | [] => .ok ()
  | first :: rest =>
      match rest.find? (·.fields.length ≠ first.fields.length) with
      | some record => .error (.width record.line)
      | none => .ok ()

/-- `csv.decode(text, headers:, delimiter:)` and `codec.decode` of CSV or TSV. -/
def decode (dialect : Dialect) (delimiter : Char) (headers : Bool) (text : String) :
    Except Failure Value := do
  let found ← records dialect delimiter (text.length + 1) 1 text.toList
  checkWidths found
  if headers then
    match found with
    | [] => return .array []
    | header :: rows =>
        unless header.fields.Nodup do throw .duplicateKey
        return .array (rows.map fun row =>
          .map (header.fields.zip (row.fields.map Value.string)))
  else
    return .array (found.map fun row => .array (row.fields.map Value.string))

/-! Encoding -/

/-- A field's text before quoting or escaping. -/
def cellText (floatText : FiniteFloat → String) : Value → Except Failure String
  | .string text => .ok text
  | .integer value => .ok (toString value)
  | .float bits => .ok (floatText bits)
  | .boolean value => .ok (if value then "true" else "false")
  | .null => .ok ""
  | _ => .error .unsupportedValue

def startsFormula (text : String) : Bool :=
  match text.toList with
  | char :: _ => char = '=' ∨ char = '+' ∨ char = '-' ∨ char = '@' ∨ char = '\t' ∨ char = '\r'
  | [] => false

/-- One CSV field as written. `alone` says it is a record's only field. -/
def csvField (delimiter : Char) (escapeFormulas alone : Bool) (text : String) : String :=
  let formula := escapeFormulas && startsFormula text
  let text := if formula then "'" ++ text else text
  let special := text.toList.any fun char =>
    char = delimiter ∨ char = '"' ∨ char = '\r' ∨ char = '\n'
  if formula ∨ special ∨ (alone ∧ text.isEmpty) then
    "\"" ++ String.join (text.toList.map fun char => if char = '"' then "\"\"" else String.ofList [char]) ++ "\""
  else text

/-- One TSV field as written. -/
def tsvField (text : String) : String :=
  String.join (text.toList.map fun char =>
    match char with
    | '\\' => "\\\\"
    | '\t' => "\\t"
    | '\n' => "\\n"
    | '\r' => "\\r"
    | other => String.ofList [other])

/-- One line: the fields joined by the delimiter, then a line feed. -/
def line (dialect : Dialect) (delimiter : Char) (escapeFormulas : Bool) (texts : List String) :
    Except Failure String :=
  match dialect, texts with
  | .tsv, [""] => .error .unsupportedValue
  | .csv, [text] => .ok (csvField delimiter escapeFormulas true text ++ "\n")
  | .csv, _ => .ok (String.intercalate (String.ofList [delimiter])
      (texts.map (csvField delimiter escapeFormulas false)) ++ "\n")
  | .tsv, _ => .ok (String.intercalate (String.ofList [delimiter]) (texts.map tsvField) ++ "\n")

structure EncodeOptions where
  headers : Bool := true
  delimiter : Char
  columns : Option (List String) := none
  escapeFormulas : Bool := false
  deriving Repr

def objectFields : Value → Option (List (String × Value))
  | .record fields | .map fields => some fields
  | _ => none

/-- The fields of a record row in column order. -/
def recordCells (columns : List String) (fields : List (String × Value)) :
    Except Failure (List Value) := do
  unless fields.all (fun (key, _) => columns.contains key) do throw .unsupportedValue
  columns.mapM fun column =>
    match fields.lookup column with
    | some value => .ok value
    | none => .error .unsupportedValue

/-- `csv.encode(rows, headers:, delimiter:, columns:, escape_formulas:)` and
`codec.encode` of CSV or TSV. -/
def encode (floatText : FiniteFloat → String) (dialect : Dialect) (options : EncodeOptions)
    (rows : List Value) : Except Failure String := do
  let write := fun (texts : List String) => line dialect options.delimiter options.escapeFormulas texts
  let cells := fun (values : List Value) => values.mapM (cellText floatText)
  match rows with
  | [] => return ""
  | first :: _ =>
      match objectFields first with
      | some firstFields =>
          let columns := options.columns.getD
            ((Xsh.Json.Compatibility.sortFields firstFields).map Prod.fst)
          unless columns.Nodup do throw .options
          let body ← rows.mapM fun row => do
            let some fields := objectFields row | throw .unsupportedValue
            write (← cells (← recordCells columns fields))
          let header ← if options.headers then write columns else pure ""
          return header ++ String.join body
      | none =>
          match first with
          | .array firstItems =>
              if options.columns.isSome then throw .unsupportedValue
              let body ← rows.mapM fun row => do
                let .array items := row | throw .unsupportedValue
                unless items.length = firstItems.length do throw .unsupportedValue
                write (← cells items)
              return String.join body
          | _ => throw .unsupportedValue

/-! Facts -/

theorem default_delimiters_are_valid :
    validDelimiter (String.ofList [defaultDelimiter .csv]) = some ',' ∧
      validDelimiter (String.ofList [defaultDelimiter .tsv]) = some '\t' := by
  decide

/-- The quote can never be a delimiter, so quoting stays unambiguous. -/
theorem quote_is_not_a_delimiter : validDelimiter "\"" = none := by decide

/-- A two-character delimiter is rejected. -/
theorem delimiter_is_one_character (first second : Char) :
    validDelimiter (String.ofList [first, second]) = none := by
  simp [validDelimiter]

/-- A `""` inside a quoted field stands for one quote. -/
theorem doubled_quote_is_one_quote (seen rest : List Char) :
    quoted seen ('"' :: '"' :: rest) = quoted ('"' :: seen) rest := by
  simp [quoted]

/-- An unterminated quoted field fails. -/
theorem unterminated_quote_fails (seen : List Char) : quoted seen [] = none := by
  simp [quoted]

/-- A record with too few or too many fields is a syntax error at its line. -/
theorem width_mismatch_is_syntax (first other : Record) (rest : List Record)
    (narrower : other.fields.length ≠ first.fields.length)
    (onlyOne : ∀ record ∈ rest, record.fields.length = first.fields.length) :
    checkWidths (first :: other :: rest) = .error (.width other.line) := by
  have none : rest.find? (·.fields.length ≠ first.fields.length) = none := by
    simp only [List.find?_eq_none]
    intro record member
    simpa using onlyOne record member
  simp [checkWidths, List.find?_cons, narrower]

/-- Encoding no rows writes nothing. -/
theorem no_rows_is_empty (floatText : FiniteFloat → String) (dialect : Dialect)
    (options : EncodeOptions) : encode floatText dialect options [] = .ok "" := by
  simp [encode]; rfl

/-- A nested value is not a field. -/
theorem nested_value_is_not_a_field (floatText : FiniteFloat → String) (items : List Value) :
    cellText floatText (.array items) = .error .unsupportedValue := rfl

/-- A TSV record whose only field is empty cannot be written. -/
theorem tsv_lone_empty_field_fails (delimiter : Char) (escapeFormulas : Bool) :
    line .tsv delimiter escapeFormulas [""] = .error .unsupportedValue := rfl

/-- A CSV record whose only field is empty is written as `""`, so it reads back
as a record rather than an empty line. -/
theorem csv_lone_empty_field_is_quoted (delimiter : Char) (escapeFormulas : Bool) :
    line .csv delimiter escapeFormulas [""] = .ok "\"\"\n" := by
  simp [line, csvField, startsFormula]

end Xsh.Json.Codec.Table
