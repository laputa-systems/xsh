import Xsh.Json.Decode
import Xsh.Json.CodecError
import Xsh.Json.Text
import Xsh.Json.Compatibility
import scripts.HostTrace.Decode

/-!
Section 14 cases (JSON). Every line a case prints is one JSON object, read
back with `Xsh.Json.Decode.decode`: `{"ok": ...}` for a result, or
`{"error": "Syntax", "line": 1, "column": 3, "offset": 2}` for a
`CodecError` the script matched. A failure that is not a `CodecError`
(`schema`, `json-path`) propagates, and its kind is the first line of stderr
(`err: KIND: ...`). The model names the operation:

* `{"kind": "decode", "texts": [...]}`: one line per text. A text that
  decodes prints `{"ok": value}`; the value must equal what
  `Xsh.Json.Decode.decode` gives (Float leaves by their bits), and its text
  must be `Xsh.Json.Text.encode` when it has no Float. A failure prints its
  variant, which must be `CodecError.ofDecodeFailure` of the model's, and its
  line and column must be `CodecError.coordinates` of its offset.
* `{"kind": "nesting", "depth": n}`: as decode, for n `[` then n `]`; a
  value that decodes is printed as the text `{"ok":` value `}`, compared as
  text since it is one level too deep to read back.
* `{"kind": "encode", "value": V, "pretty": bool}`: one line,
  `{"ok": text}` with the text of `json.encode`, or the variant. V is a typed
  value (below); it projects with `Xsh.Json.Compatibility.project`, and a
  rejection must be `UnsupportedValue`.
* `{"kind": "lines", "values": [V...]}`: `{"ok": text}` of
  `json.encode_lines`, which must be `Xsh.Json.Text.encodeLines`.
* `{"kind": "require-set", "items": [...]}` (strings, or integers): a set of
  distinct items prints `{"ok": text}` with the set's encoding; a repeat must
  fail with `schema`.
* `{"kind": "path", "text": T, "op": "get" | "set" | "remove" | "get-or",
  "path": [...], "value": V}`: the decoded T and the operation of
  `Xsh.Json.Path` (or `Xsh.Json.Text.getOr`); a missing target or a bad
  segment must fail with `json-path`.

Typed values: JSON null, booleans, integers and strings stand for
themselves; `{"float": "2.5"}`, `{"nan": true}`, `{"list": [...]}`,
`{"record": {...}}`, `{"map": [[KEY, V], ...]}` where KEY is `{"str": ...}`
or `{"int": ...}`, `{"strset": [...]}` and `{"path": "a"}`.
-/

namespace HostTrace.Json

open Lean (Json)
open Xsh.Json.Path (Value)
open Xsh.Values

/-- Float leaves compare by bits and objects by their sorted fields. -/
partial def sameValue : Value → Value → Bool
  | .null, .null => true
  | .boolean a, .boolean b => a == b
  | .integer a, .integer b => a == b
  | .string a, .string b => a == b
  | .float a, .float b => a.val == b.val
  | .array a, .array b => a.length == b.length && (a.zip b).all fun (x, y) => sameValue x y
  | left, right =>
      match objectFields left, objectFields right with
      | some a, some b =>
          let a := Xsh.Json.Compatibility.sortFields a
          let b := Xsh.Json.Compatibility.sortFields b
          a.length == b.length && (a.zip b).all fun ((k, x), (l, y)) => k == l && sameValue x y
      | _, _ => false
where
  objectFields : Value → Option (List (String × Value))
    | .record fields | .map fields => some fields
    | _ => none

/-- A written Float reads back as the same `Float`, or as the `Int` it equals
when it is integral and fits in i64 (`Xsh.Json.Number.integralValue?`). -/
partial def readsBackAs : Value → Value → Bool
  | .float a, .float b => a.val == b.val
  | .float a, .integer b => Xsh.Json.Number.integralValue? a.val == some b
  | .array a, .array b => a.length == b.length && (a.zip b).all fun (x, y) => readsBackAs x y
  | .record a, .record b | .record a, .map b | .map a, .record b | .map a, .map b =>
      let a := Xsh.Json.Compatibility.sortFields a
      let b := Xsh.Json.Compatibility.sortFields b
      a.length == b.length && (a.zip b).all fun ((k, x), (l, y)) => k == l && readsBackAs x y
  | left, right => sameValue left right

partial def hasFloat : Value → Bool
  | .float _ => true
  | .array items => items.any hasFloat
  | .record fields | .map fields => fields.any (hasFloat ·.2)
  | _ => false

/-- Floats never reach `Text.encode` here: a value with a Float is compared
by reading its text back instead. -/
def noFloat : Xsh.Json.Path.FiniteFloat → String := fun _ => "<float>"

/-- One output line, read back with the Lean decoder. -/
def readLine (line : String) : Except String (List (String × Value)) :=
  match Xsh.Json.Decode.decode line with
  | .ok (.map fields) => pure fields
  | .ok _ => throw s!"output line is not an object: {line}"
  | .error failure => throw s!"output line does not decode ({repr failure}): {line}"

def outputLines (case : Case) : Except String (List String) := do
  let some text := String.fromUTF8? ⟨case.observation.stdout.toArray⟩
    | throw "stdout is not UTF-8"
  return (text.splitOn "\n").filter (!·.isEmpty)

def stderrKind (case : Case) : Option String := do
  let text ← String.fromUTF8? ⟨case.observation.stderr.toArray⟩
  let first := (text.splitOn "\n").headD ""
  let rest ← first.dropPrefix? "err: "
  some ((rest.toString.splitOn ":").headD "")

private def natField (fields : List (String × Value)) (name : String) : Option Nat :=
  match fields.lookup name with
  | some (.integer value) => if 0 ≤ value then some value.toNat else none
  | _ => none

/-- Compare a decode outcome with one output line. -/
def checkDecoded (text : String) (line : String) : Except String Unit := do
  let fields ← readLine line
  match Xsh.Json.Decode.decode text, fields.lookup "ok", fields.lookup "error" with
  | .ok expected, some actual, _ =>
      unless sameValue expected actual do throw s!"{repr text}: decoded {line}"
      unless hasFloat expected do
        let expectedLine := "{\"ok\":" ++ Xsh.Json.Text.encode noFloat false expected ++ "}"
        unless expectedLine == line do throw s!"{repr text}: encoded {line}, expected {expectedLine}"
  | .error failure, _, some (.string name) =>
      let expected := Xsh.Json.CodecError.ofDecodeFailure failure
      unless expected.name == name do
        throw s!"{repr text}: {name}, expected {expected.name} ({repr failure})"
      match natField fields "offset", natField fields "line", natField fields "column" with
      | some offset, some lineNumber, some column =>
          unless Xsh.Json.CodecError.coordinates text offset == some (lineNumber, column) do
            throw s!"{repr text}: offset {offset} is not line {lineNumber} column {column}"
      | _, _, _ => pure ()
  | .ok _, _, _ => throw s!"{repr text}: decodes, but printed {line}"
  | .error failure, _, _ => throw s!"{repr text}: fails with {repr failure}, but printed {line}"

def checkDecodeTexts (case : Case) (texts : List String) : Except String Unit := do
  let lines ← outputLines case
  unless lines.length == texts.length do
    throw s!"{texts.length} texts, {lines.length} output lines"
  for (text, line) in texts.zip lines do checkDecoded text line

/-- A float from its spelling in the model. -/
def floatBits (text : String) : Except String FloatBits := do
  match Xsh.Json.Number.scanNumber text.toList with
  | .ok (token, []) =>
      return Xsh.Values.FloatOps.roundToFloat token.negative token.rational.1 token.rational.2
  | _ => throw s!"bad float {text}"

/-- A typed value: the source value it builds, or the set's sorted strings. -/
partial def sourceOf (json : Json) : Except String Xsh.Json.Compatibility.SourceValue := do
  match json with
  | .null => return .null
  | .bool value => return .boolean value
  | .str value => return .string value
  | .num _ =>
      let value ← json.getInt?
      if valid : signed64Min ≤ value ∧ value < signed64Limit then return .integer ⟨value, valid⟩
      else throw s!"integer out of range {value}"
  | .arr _ => throw "write a list as {\"list\": [...]}"
  | .obj _ =>
      if let .ok text := json.getObjValAs? String "float" then return .float (← floatBits text)
      if let .ok _ := json.getObjVal? "nan" then return .float floatQuietNaN
      if let .ok _ := json.getObjValAs? String "path" then
        return .path Xsh.Json.Compatibility.samplePath
      if let .ok items := json.getObjValAs? (Array Json) "list" then
        return .list (← items.toList.mapM sourceOf)
      if let .ok items := json.getObjValAs? (Array String) "strset" then
        return .list ((match Xsh.Json.Text.stringSetValue items.toList with
          | .array items => items.filterMap fun
              | Value.string text => some text
              | _ => none
          | _ => []).map Xsh.Json.Compatibility.SourceValue.string)
      if let .ok (.obj fields) := json.getObjVal? "record" then
        return .record (← fields.toList.mapM fun (key, value) => return (key, ← sourceOf value))
      if let .ok entries := json.getObjValAs? (Array (Array Json)) "map" then
        return .map (← entries.toList.mapM fun entry => do
          let #[key, value] := entry | throw "map entries are [key, value]"
          let key ← match key.getObjValAs? String "str", key.getObjValAs? Int "int" with
            | .ok text, _ => pure (Xsh.Json.Compatibility.MapKey.string text)
            | _, .ok number => pure (Xsh.Json.Compatibility.MapKey.integer number)
            | _, _ => throw s!"unknown map key {key.compress}"
          return (key, ← sourceOf value))
      throw s!"unknown typed value {json.compress}"

def projectFuel : Nat := 1000

/-- Compare `{"ok": text}` with the expected text, reading Floats back. -/
def checkText (expected : Value) (render : Value → String) (line : String) :
    Except String Unit := do
  let fields ← readLine line
  let some (.string actual) := fields.lookup "ok" | throw s!"expected text, printed {line}"
  if hasFloat expected then
    match Xsh.Json.Decode.decode actual with
    | .ok readBack =>
        unless readsBackAs expected readBack do throw s!"text {repr actual} reads back differently"
    | .error failure => throw s!"text {repr actual} does not decode: {repr failure}"
  else
    let text := render expected
    unless text == actual do throw s!"text {repr actual}, expected {repr text}"

def checkEncode (case : Case) : Except String Unit := do
  let source ← sourceOf (← case.model.getObjVal? "value")
  let pretty := (case.model.getObjValAs? Bool "pretty").toOption.getD false
  let lines ← outputLines case
  let line := lines.headD ""
  match Xsh.Json.Compatibility.project projectFuel source with
  | .ok value => checkText value (Xsh.Json.Text.encode noFloat pretty) line
  | .error rejection =>
      let fields ← readLine line
      match fields.lookup "error" with
      | some (.string "UnsupportedValue") => pure ()
      | _ => throw s!"{repr rejection}: expected UnsupportedValue, printed {line}"

def checkLines (case : Case) : Except String Unit := do
  let sources ← (← case.model.getObjValAs? (Array Json) "values").toList.mapM sourceOf
  let values ← sources.mapM fun source =>
    match Xsh.Json.Compatibility.project projectFuel source with
    | .ok value => pure value
    | .error rejection => throw s!"lines cases use compatible values: {repr rejection}"
  let line := (← outputLines case).headD ""
  let fields ← readLine line
  let some (.string actual) := fields.lookup "ok" | throw s!"expected text, printed {line}"
  match Xsh.Json.Text.encodeLines noFloat values with
  | .ok text =>
      if values.any hasFloat then
        unless actual.endsWith "\n" do throw "the last line has no line feed"
      else unless text == actual do throw s!"text {repr actual}, expected {repr text}"
  | .error failure => throw s!"{repr failure}, but printed {line}"

def checkRequireSet (case : Case) : Except String Unit := do
  let items ← (← case.model.getObjValAs? (Array Json) "items").toList.mapM fun
    | .str text => pure (Xsh.Json.Text.SetKey.str text)
    | json => do pure (Xsh.Json.Text.SetKey.int (← json.getInt?))
  match Xsh.Json.Text.requireSet items with
  | .error index =>
      unless stderrKind case == some "schema" do
        throw s!"item {index} repeats, so the require must fail with schema"
      unless case.observation.exitCode != 0 do throw "the failure must end the run"
  | .ok accepted =>
      let strings := accepted.filterMap fun
        | .str text => some text
        | _ => none
      unless strings.length == accepted.length do throw "accepted sets are written for Str items"
      let line := (← outputLines case).headD ""
      checkText (Xsh.Json.Text.stringSetValue strings) (Xsh.Json.Text.encode noFloat false) line

def segmentOf (json : Json) : Xsh.Json.Text.SegmentArgument :=
  match json with
  | .str key => .str key
  | _ => match json.getInt? with
    | .ok value => .int value
    | .error _ => .other

def checkPath (case : Case) : Except String Unit := do
  let text ← case.model.getObjValAs? String "text"
  let op ← case.model.getObjValAs? String "op"
  let arguments := (← case.model.getObjValAs? (Array Json) "path").toList.map segmentOf
  let document ← match Xsh.Json.Decode.decode text with
    | .ok value => pure value
    | .error failure => throw s!"the document does not decode: {repr failure}"
  let operand ← match case.model.getObjVal? "value" with
    | .ok json => do
        match Xsh.Json.Compatibility.project projectFuel (← sourceOf json) with
        | .ok value => pure (some value)
        | .error rejection => throw s!"operand: {repr rejection}"
    | .error _ => pure none
  let expected : Option Value := do
    let path ← Xsh.Json.Text.path? arguments
    match op, operand with
    | "get", _ => Xsh.Json.Path.getAtPath document path
    | "get-or", some fallback => some (Xsh.Json.Text.getOr document path fallback)
    | "set", some value => Xsh.Json.Path.setAtPath document path value
    | "remove", _ => Xsh.Json.Path.removeAtPath document path
    | _, _ => none
  match expected with
  | some value =>
      let line := (← outputLines case).headD ""
      checkText value (Xsh.Json.Text.encode noFloat false) line
  | none =>
      unless stderrKind case == some "json-path" do
        throw s!"{op} must fail with json-path; stderr kind is {stderrKind case}"

def check (case : Case) : Except String Unit := do
  match ← case.model.getObjValAs? String "kind" with
  | "decode" => checkDecodeTexts case (← case.model.getObjValAs? (Array String) "texts").toList
  | "nesting" =>
      let depth ← case.model.getObjValAs? Nat "depth"
      let text := String.ofList (Xsh.Json.Decode.nestedArrays depth)
      match Xsh.Json.Decode.decode text, ← outputLines case with
      | .ok value, [line] =>
          -- A value at the nesting bound cannot sit inside `{"ok": ...}` and
          -- still decode, so its line is compared as text.
          let expected := "{\"ok\":" ++ Xsh.Json.Text.encode noFloat false value ++ "}"
          unless line == expected do throw s!"printed {line}, expected {expected}"
      | .ok _, lines => throw s!"1 text, {lines.length} output lines"
      | .error _, _ => checkDecodeTexts case [text]
  | "encode" => checkEncode case
  | "lines" => checkLines case
  | "require-set" => checkRequireSet case
  | "path" => checkPath case
  | other => throw s!"unknown JSON case kind {other}"

end HostTrace.Json
