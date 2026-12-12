import Xsh.Json.Codec.Format
import Xsh.Json.Codec.Table
import Xsh.Json.Codec.Lexical
import Xsh.Json.Codec.Sequence
import Xsh.Json.Codec.Yaml
import Xsh.Json.Codec.Ini
import scripts.HostTrace.Json

/-!
Section 14 cases (structured text codecs). As for the JSON cases, every line
a case prints is one JSON object: `{"ok": ...}`, or `{"error": VARIANT, ...}`
for a `CodecError`, with `line` for `Syntax` and `DuplicateKey` and
`value_path` for `Schema` and sequence items. JSON kinds go to
`HostTrace.Json.check`. The codec kinds:

* `{"kind": "formats", "unknown": [...], "unsequenced": [...]}`: one line per
  `codec.formats()` entry, in order, as `Xsh.Json.Codec.Xsh.Json.Codec.formats`
  gives; then one line per unknown identifier, which must fail with
  `UnsupportedFormat`; then one per unsequenced format, whose `decode_all`
  must fail the same way.
* `{"kind": "table-decode", "dialect": "csv" | "tsv", "headers": bool,
  "delimiter": D, "texts": [...]}`: one line per text, as
  `Table.decode` gives. A width mismatch must be reported at the record's
  line; a malformed field at that line or later.
* `{"kind": "delimiters", "delimiters": [...]}`: one line per
  `csv.decode("a\n", delimiter: D)`; an invalid delimiter (`Table.validDelimiter`)
  must fail with `Options`.
* `{"kind": "table-encode", "dialect": ..., "rows": JSON, "headers": bool,
  "delimiter": D, "columns": [...] | null, "escape_formulas": bool}`: the
  script encodes `json.decode(rows)`; one line, `{"ok": text}` with the text
  `Table.encode` gives, or its failure's variant.
* `{"kind": "lexical", "target": T, "cells": [...]}`: one line per cell, for
  `codec.decode_as("csv", "v\n" + cell + "\n", List[{v: T}])`, as
  `Lexical.readField` gives; a failure is `Schema` at `$[0].v` with the
  failure's message. T is `int`, `uint`, `float`, `bool`, `str`, `T?` or
  members joined by `|`.
* `{"kind": "sequence", "text": T}`: one line per item of
  `codec.decode_all("json", T)`, as `Sequence.run` over `Sequence.jsonRaw`
  gives (well inside the allowance).
* `{"kind": "encode-all", "values": JSON}`: `{"ok": text}` of
  `codec.encode_all("json", json.decode(values))`, as
  `Sequence.encodeAllJson` gives.
* `{"kind": "yaml", "documents": [[SOURCE, STYLE, TEXT], ...]}`: one line per
  `codec.decode("yaml", SOURCE)`, where SOURCE is `v: ` and one scalar node
  whose style is `plain`, `quoted`, `str` (tagged `!!str`) or `custom`; the
  result is `{"v": ...}` as `Yaml.resolve` gives.
* `{"kind": "ini", "texts": [...]}`: one line per `codec.decode("ini", T)`,
  as `Ini.decode` gives.
-/

namespace HostTrace.Codec

open Lean (Json)
open Xsh.Json.Path (Value)
open Xsh.Json.Codec
open HostTrace.Json (readLine outputLines sameValue readsBackAs noFloat)

def errorName (fields : List (String × Value)) : Option String :=
  match fields.lookup "error" with
  | some (.string name) => some name
  | _ => none

def stringField (fields : List (String × Value)) (name : String) : Option String :=
  match fields.lookup name with
  | some (.string value) => some value
  | _ => none

def natField (fields : List (String × Value)) (name : String) : Option Nat :=
  match fields.lookup name with
  | some (.integer value) => if 0 ≤ value then some value.toNat else none
  | _ => none

def expectError (line : String) (variant : Xsh.Json.CodecError.Variant) : Except String Unit := do
  let fields ← readLine line
  unless errorName fields == some variant.name do
    throw s!"expected {variant.name}, printed {line}"

def expectOk (line : String) (expected : Value) : Except String Unit := do
  let fields ← readLine line
  match fields.lookup "ok" with
  | some actual => unless readsBackAs expected actual do throw s!"printed {line}"
  | none => throw s!"expected a value, printed {line}"

def checkLines (case : Case) (count : Nat) (each : Nat → String → Except String Unit) :
    Except String Unit := do
  let lines ← outputLines case
  unless lines.length == count do throw s!"{count} expected lines, {lines.length} printed"
  for (line, index) in lines.zipIdx do each index line

/-! Formats -/

def capabilityValue (capabilities : Xsh.Json.Codec.Capabilities) : Value :=
  .map [("identifier", .string capabilities.identifier),
    ("lexical_typing", .boolean capabilities.lexicalTyping),
    ("sequence", .boolean capabilities.sequence), ("single", .boolean capabilities.single)]

def checkFormats (case : Case) : Except String Unit := do
  let unknown := (← case.model.getObjValAs? (Array String) "unknown").toList
  let unsequenced := (← case.model.getObjValAs? (Array String) "unsequenced").toList
  for identifier in unknown do
    if (Xsh.Json.Codec.parse? identifier).isSome then throw s!"{identifier} is a format"
  for identifier in unsequenced do
    match Xsh.Json.Codec.parse? identifier with
    | some format => if format.sequence then throw s!"{identifier} has sequences"
    | none => throw s!"{identifier} is not a format"
  let listed := Xsh.Json.Codec.formats
  let lines ← outputLines case
  unless lines.length == listed.length + unknown.length + unsequenced.length do
    throw s!"{lines.length} lines printed"
  for (line, capabilities) in lines.zip listed do
    let fields ← readLine line
    unless sameValue (.map fields) (capabilityValue capabilities) do
      throw s!"{capabilities.identifier}: printed {line}"
  for line in lines.drop listed.length do expectError line .unsupportedFormat

/-! Tables -/

def dialectOf (case : Case) : Except String Table.Dialect := do
  match ← case.model.getObjValAs? String "dialect" with
  | "csv" => pure .csv
  | "tsv" => pure .tsv
  | other => throw s!"unknown dialect {other}"

def delimiterOf (case : Case) (dialect : Table.Dialect) : Except String Char := do
  match case.model.getObjValAs? String "delimiter" with
  | .ok text =>
      match Table.validDelimiter text with
      | some char => pure char
      | none => throw s!"invalid delimiter {repr text} in a decode case"
  | .error _ => pure (Table.defaultDelimiter dialect)

def checkTableOutcome (line : String) : Except Table.Failure Value → Except String Unit
  | .ok value => expectOk line value
  | .error failure => do
      let fields ← readLine line
      unless errorName fields == some failure.variant.name do
        throw s!"expected {failure.variant.name}, printed {line}"
      match failure, natField fields "line" with
      | .width expected, some actual =>
          unless actual == expected ∧ natField fields "column" == some 1 do
            throw s!"width mismatch at line {expected}, printed {line}"
      | .malformed expected, some actual =>
          unless expected ≤ actual do throw s!"record starts at line {expected}, printed {line}"
      | .duplicateKey, some actual => unless actual == 1 do throw s!"header line, printed {line}"
      | _, _ => pure ()

def checkTableDecode (case : Case) : Except String Unit := do
  let dialect ← dialectOf case
  let delimiter ← delimiterOf case dialect
  let headers := (case.model.getObjValAs? Bool "headers").toOption.getD true
  let texts := (← case.model.getObjValAs? (Array String) "texts").toList
  checkLines case texts.length fun index line =>
    checkTableOutcome line (Table.decode dialect delimiter headers (texts.getD index ""))

def checkDelimiters (case : Case) : Except String Unit := do
  let delimiters := (← case.model.getObjValAs? (Array String) "delimiters").toList
  checkLines case delimiters.length fun index line =>
    match Table.validDelimiter (delimiters.getD index "") with
    | some char => checkTableOutcome line (Table.decode .csv char true "a\n")
    | none => expectError line .options

def checkTableEncode (case : Case) : Except String Unit := do
  let dialect ← dialectOf case
  let delimiter ← delimiterOf case dialect
  let rowsText ← case.model.getObjValAs? String "rows"
  let rows ← match Xsh.Json.Decode.decode rowsText with
    | .ok (.array rows) => pure rows
    | _ => throw "rows must be a JSON array"
  let columns := match case.model.getObjValAs? (Array String) "columns" with
    | .ok names => some names.toList
    | .error _ => none
  let options : Table.EncodeOptions := {
    delimiter
    headers := (case.model.getObjValAs? Bool "headers").toOption.getD true
    columns
    escapeFormulas := (case.model.getObjValAs? Bool "escape_formulas").toOption.getD false
  }
  checkLines case 1 fun _ line =>
    match Table.encode noFloat dialect options rows with
    | .ok text => expectOk line (.string text)
    | .error failure => expectError line failure.variant

/-! Lexical typing -/

partial def targetOf (text : String) : Except String Lexical.Target := do
  let members := text.splitOn "|"
  if 1 < members.length then return .union (← members.mapM targetOf)
  if text.endsWith "?" then return .optional (← targetOf (String.ofList text.toList.dropLast))
  match text with
  | "int" => pure .int
  | "uint" => pure .uint
  | "float" => pure .float
  | "bool" => pure .bool
  | "str" => pure .str
  | "any" => pure .any
  | other => throw s!"unknown target {other}"

def readValue : Lexical.Read → Value
  | .null => .null
  | .int value => .integer value
  | .float bits => .float bits
  | .bool value => .boolean value
  | .str text => .string text

def failureMessage : Lexical.Failure → String
  | .expected => "expected"
  | .ambiguous => "ambiguous lexical union interpretations"
  | .noInterpretation => "no lexical union interpretation satisfies the schema"

def checkLexical (case : Case) : Except String Unit := do
  let target ← targetOf (← case.model.getObjValAs? String "target")
  let cells := (← case.model.getObjValAs? (Array String) "cells").toList
  checkLines case cells.length fun index line => do
    let cell := cells.getD index ""
    if cell.isEmpty then throw "an empty cell is a blank CSV line, not a field"
    match Lexical.readField target cell with
    | .ok reading => expectOk line (.array [.map [("v", readValue reading)]])
    | .error failure =>
        let fields ← readLine line
        unless errorName fields == some "Schema" do throw s!"{repr cell}: expected Schema, printed {line}"
        unless stringField fields "value_path" == some "$[0].v" do
          throw s!"{repr cell}: value_path, printed {line}"
        let some (.string message) := fields.lookup "message" | throw s!"no message: {line}"
        unless (message.splitOn (failureMessage failure)).length > 1 do
          throw s!"{repr cell}: {repr failure}, printed {line}"

/-! Sequences -/

def checkSequence (case : Case) : Except String Unit := do
  let text ← case.model.getObjValAs? String "text"
  let items := Sequence.run .json (fun _ => 0) 0 {} (Sequence.jsonRaw text)
  checkLines case items.length fun index line =>
    match items.getD index (.ok .null) with
    | .ok value => expectOk line value
    | .err variant number => do
        expectError line variant
        let fields ← readLine line
        unless stringField fields "value_path" == some s!"[{number}]" do
          throw s!"item {number}: value_path, printed {line}"

def checkEncodeAll (case : Case) : Except String Unit := do
  let valuesText ← case.model.getObjValAs? String "values"
  let values ← match Xsh.Json.Decode.decode valuesText with
    | .ok (.array values) => pure values
    | _ => throw "values must be a JSON array"
  checkLines case 1 fun _ line =>
    match Sequence.encodeAllJson noFloat values with
    | .ok text => expectOk line (.string text)
    | .error .limit => expectError line .limit
    | .error .unsupportedFormat => expectError line .unsupportedFormat

/-! YAML and INI -/

def scalarValue : Yaml.Scalar → Value
  | .null => .null
  | .bool value => .boolean value
  | .int value => .integer value
  | .float bits => .float bits
  | .str text => .string text

def checkYaml (case : Case) : Except String Unit := do
  let documents := (← case.model.getObjValAs? (Array (Array String)) "documents").toList
  checkLines case documents.length fun index line => do
    let #[_, style, text] := documents.getD index #[] | throw "documents are [source, style, text]"
    let node ← match style with
      | "plain" => pure (Yaml.Node.plain text)
      | "quoted" => pure (.quoted text)
      | "str" => pure (.strTag text)
      | "custom" => pure (.customTag "custom" text)
      | other => throw s!"unknown style {other}"
    match Yaml.resolve node with
    | .ok scalar => expectOk line (.map [("v", scalarValue scalar)])
    | .error .overflow => expectError line .overflow
    | .error .unsupportedValue => expectError line .unsupportedValue

def iniValue (document : Ini.Document) : Value :=
  let text := fun (chars : List Char) => Value.string (String.ofList chars)
  .map (document.globals.map (fun (key, value) => (String.ofList key, text value)) ++
    document.sections.map fun (name, table) =>
      (String.ofList name, .map (table.map fun (key, value) => (String.ofList key, text value))))

def checkIni (case : Case) : Except String Unit := do
  let texts := (← case.model.getObjValAs? (Array String) "texts").toList
  checkLines case texts.length fun index line =>
    match Ini.decode (texts.getD index "") with
    | .ok document => expectOk line (iniValue document)
    | .error .duplicateKey => expectError line .duplicateKey
    | .error (.syntax number) => do
        expectError line .syntax
        let fields ← readLine line
        unless natField fields "line" == some number do throw s!"syntax at line {number}, printed {line}"

def check (case : Case) : Except String Unit := do
  match ← case.model.getObjValAs? String "kind" with
  | "formats" => checkFormats case
  | "table-decode" => checkTableDecode case
  | "delimiters" => checkDelimiters case
  | "table-encode" => checkTableEncode case
  | "lexical" => checkLexical case
  | "sequence" => checkSequence case
  | "encode-all" => checkEncodeAll case
  | "yaml" => checkYaml case
  | "ini" => checkIni case
  | _ => HostTrace.Json.check case

end HostTrace.Codec
