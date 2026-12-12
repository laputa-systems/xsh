import Xsh.Json.Decode
import Xsh.Json.CodecError
import Xsh.Json.Text
import Xsh.Json.Codec.Format

/-!
SPEC 14, sequences: `codec.decode_all`, `codec.decode_all_bytes`,
`codec.read_all` and `codec.encode_all`.

A sequence format (`Format.sequence`: `json`, `yaml`, `csv`, `tsv`) frames
many values in one input: JSON Lines (one JSON text per line), YAML documents,
or CSV and TSV records under one header. `toml` and `ini` reject every
sequence operation with `CodecError.UnsupportedFormat`.

Decoding returns a stream. Building it reads nothing; each pull yields one
item, `Ok(value)` or `Err(CodecError)`, until the input ends or a terminal
item has been yielded (`run`):

* Items are numbered from 1, failed items included, and a failure's
  `value_path` is `[n]` for its number.
* A JSON line that fails with `Syntax`, `DuplicateKey` or `Overflow`, and a
  CSV or TSV record that fails, is recoverable: later items follow. A `Limit`
  failure, an encoding failure, a CSV or TSV header failure and every YAML
  failure are terminal.
* JSON Lines skips lines that are empty or only whitespace; every other line
  is one item (`jsonLines`), so one value cannot span lines.
* The input may total 256 MiB (`streamInputBytes`) and hold 1,000,000 items
  (`Limits.sequenceItems`); each frame may be 64 MiB (`Limits.inputBytes`).
  The item past either bound is a terminal `Limit` failure.
* The items share an output allowance of 128 MiB of logical payload
  (`Limits.outputBytes`), measured by `emittedCost`. The cost of the `Limit`
  failure for the item after the last possible one is reserved, so every
  other item must fit in what remains; an item that does not fit is replaced
  by a terminal `Limit` failure, which always fits.

Encoding takes a `List[Any]` and returns the whole text or an error
(`encodeAll`): JSON writes each value as compact JSON and a line feed; YAML
ends each document with `...` and starts the next with `---`; CSV and TSV
write one header from the first record and need every record to have the
same keys. More than 1,000,000 values, or more than 128 MiB of output, fails
with `Limit`.
-/

namespace Xsh.Json.Codec.Sequence

open Xsh.Json.Path (Value FiniteFloat)
open Xsh.Json.CodecError (Variant)

def streamInputBytes : Nat := 256 * Xsh.Json.Limits.mebibyte

/-- Whether a format frames sequences. -/
def supported (format : Format) : Bool := format.sequence

/-! The output allowance -/

/-- The runtime values a sequence emits, as the allowance measures them.
Texts, bytes and paths are measured by their byte length. -/
inductive Emitted where
  | null
  | unit
  | bool (value : Bool)
  | number
  | text (bytes : Nat)
  | list (items : List Emitted)
  | map (entries : List (Emitted × Emitted))
  | record (fields : List (Nat × Emitted))
  | result (payload : Emitted)
  /-- An error: the byte lengths of its family, variant, kind and message,
  its payload record, and its facets. -/
  | error (family variant kind message : Nat) (payload : List (Nat × Emitted)) (facets : List Nat)

def textCost (bytes : Nat) : Nat := 9 + bytes

mutual
def emittedCost : Emitted → Nat
  | .null | .unit => 1
  | .bool _ => 2
  | .number => 9
  | .text bytes => textCost bytes
  | .list items => 9 + itemsCost items
  | .map entries => 9 + entriesCost entries
  | .record fields => 9 + fieldsCost fields
  | .result payload => 1 + emittedCost payload
  | .error family variant kind message payload facets =>
      1 + textCost family + textCost variant + textCost kind + textCost message +
        (9 + fieldsCost payload) + 9 + (facets.map textCost).sum

def itemsCost : List Emitted → Nat
  | [] => 0
  | item :: rest => emittedCost item + itemsCost rest

def entriesCost : List (Emitted × Emitted) → Nat
  | [] => 0
  | (key, value) :: rest => emittedCost key + emittedCost value + entriesCost rest

def fieldsCost : List (Nat × Emitted) → Nat
  | [] => 0
  | (name, value) :: rest => textCost name + emittedCost value + fieldsCost rest
end

mutual
/-- How a decoded JSON value is emitted: objects become records. -/
def ofValue : Value → Emitted
  | .null => .null
  | .boolean value => .bool value
  | .integer _ | .float _ => .number
  | .string text => .text text.utf8ByteSize
  | .array items => .list (ofItems items)
  | .record fields | .map fields => .record (ofFields fields)

def ofItems : List Value → List Emitted
  | [] => []
  | item :: rest => ofValue item :: ofItems rest

def ofFields : List (String × Value) → List (Nat × Emitted)
  | [] => []
  | (key, value) :: rest => (key.utf8ByteSize, ofValue value) :: ofFields rest
end

/-! The stream -/

/-- What the format's reader produced for one item, before numbering and the
allowance: a value, or a failure and whether the reader can go on after it. -/
inductive Raw where
  | value (value : Value)
  | failure (variant : Variant) (recoverable : Bool)

/-- One pulled item. A failure carries its item number (`value_path` `[n]`). -/
inductive Item where
  | ok (value : Value)
  | err (variant : Variant) (number : Nat)

/-- The state between pulls: items yielded so far and allowance used. -/
structure State where
  items : Nat := 0
  used : Nat := 0

/-- Item `number` and whether it ends the stream. -/
def step (format : Format) (number : Nat) (raw : Raw) : Item × Bool :=
  if Xsh.Json.Limits.sequenceItems < number then (.err .limit number, true)
  else match raw with
    | .value value => (.ok value, false)
    | .failure variant recoverable =>
        (.err variant number, format = .yaml || !recoverable || variant = .limit)

/-- Pull items until the reader ends or a terminal item is yielded.
`cost` measures an item as `emittedCost` does; `reserve` is the cost of the
limit failure reserved inside the allowance. -/
def run (format : Format) (cost : Item → Nat) (reserve : Nat) : State → List Raw → List Item
  | _, [] => []
  | state, raw :: rest =>
      let pulled := step format (state.items + 1) raw
      if state.used + cost pulled.1 ≤ Xsh.Json.Limits.outputBytes - reserve then
        if pulled.2 then [pulled.1]
        else pulled.1 :: run format cost reserve
          { items := state.items + 1, used := state.used + cost pulled.1 } rest
      else [.err .limit (state.items + 1)]

/-- The JSON Lines frames of a text: every line that is not empty or only
whitespace. -/
def jsonLines (text : String) : List (List Char) :=
  (text.toList.splitOn '\n').filter fun line => !line.all Xsh.Json.Decode.isWhitespace

/-- The raw item of one JSON line. -/
def jsonLine (line : List Char) : Raw :=
  match Xsh.Json.Decode.decodeChars line with
  | .ok value => .value value
  | .error failure =>
      let variant := Xsh.Json.CodecError.ofDecodeFailure failure
      .failure variant (variant ≠ .limit)

/-- `codec.decode_all("json", text)`, before the allowance. -/
def jsonRaw (text : String) : List Raw := (jsonLines text).map jsonLine

/-! Encoding -/

inductive EncodeFailure where
  | unsupportedFormat
  | limit
  deriving DecidableEq, Repr

/-- `codec.encode_all("json", values)`. -/
def encodeAllJson (floatText : FiniteFloat → String) (values : List Value) :
    Except EncodeFailure String :=
  if Xsh.Json.Limits.sequenceItems < values.length then .error .limit
  else
    let text := String.join (values.map fun value => Xsh.Json.Text.encode floatText false value ++ "\n")
    if Xsh.Json.Limits.outputBytes < text.utf8ByteSize then .error .limit else .ok text

/-! Facts -/

theorem unsequenced_formats : supported .toml = false ∧ supported .ini = false := by decide

theorem null_and_bool_costs : emittedCost .null = 1 ∧ emittedCost (.bool true) = 2 ∧
    emittedCost .number = 9 := by decide

theorem text_cost (bytes : Nat) : emittedCost (.text bytes) = 9 + bytes := rfl

theorem result_cost (payload : Emitted) : emittedCost (.result payload) = 1 + emittedCost payload := rfl

/-- A pull yields at most one item per raw item. -/
theorem run_length_le (format : Format) (cost : Item → Nat) (reserve : Nat) :
    ∀ (state : State) (raws : List Raw), (run format cost reserve state raws).length ≤ raws.length := by
  intro state raws
  induction raws generalizing state with
  | nil => simp [run]
  | cons raw rest ih =>
      simp only [run]
      split
      · split
        · simp
        · simp only [List.length_cons]
          exact Nat.succ_le_succ (ih _)
      · simp

/-- Nothing follows a terminal YAML failure. -/
theorem yaml_failure_is_terminal (cost : Item → Nat) (reserve : Nat) (state : State)
    (variant : Variant) (recoverable : Bool) (rest : List Raw)
    (inBound : state.items + 1 ≤ Xsh.Json.Limits.sequenceItems)
    (fits : state.used + cost (.err variant (state.items + 1)) ≤ Xsh.Json.Limits.outputBytes - reserve) :
    run .yaml cost reserve state (.failure variant recoverable :: rest) =
      [.err variant (state.items + 1)] := by
  have notOver : ¬ Xsh.Json.Limits.sequenceItems < state.items + 1 := by omega
  simp [run, step, notOver, fits]

/-- A recoverable JSON line failure is followed by the next item. -/
theorem json_failure_recovers (cost : Item → Nat) (reserve : Nat) (state : State)
    (variant : Variant) (rest : List Raw) (notLimit : variant ≠ .limit)
    (inBound : state.items + 1 ≤ Xsh.Json.Limits.sequenceItems)
    (fits : state.used + cost (.err variant (state.items + 1)) ≤ Xsh.Json.Limits.outputBytes - reserve) :
    run .json cost reserve state (.failure variant true :: rest) =
      .err variant (state.items + 1) ::
        run .json cost reserve { items := state.items + 1, used := state.used + cost (.err variant (state.items + 1)) } rest := by
  have notOver : ¬ Xsh.Json.Limits.sequenceItems < state.items + 1 := by omega
  simp [run, step, notOver, fits, notLimit]

/-- An item past 1,000,000 is a limit failure and ends the stream. -/
theorem item_past_the_bound_is_a_limit (format : Format) (cost : Item → Nat) (reserve : Nat)
    (state : State) (raw : Raw) (rest : List Raw)
    (over : Xsh.Json.Limits.sequenceItems < state.items + 1) :
    run format cost reserve state (raw :: rest) = [.err .limit (state.items + 1)] := by
  simp only [run, step, over, ↓reduceIte]
  split <;> simp

/-- Blank lines are no items: a text of only line feeds and spaces frames nothing. -/
theorem blank_lines_are_skipped : jsonLines "\n  \n\r\n" = [] := by decide

/-- A value split across lines is two failed lines, not one value. -/
theorem value_cannot_span_lines : jsonLines "[1,\n2]" = [['[', '1', ','], ['2', ']']] := by decide

/-- Encoding no values writes nothing. -/
theorem encode_all_json_empty (floatText : FiniteFloat → String) :
    encodeAllJson floatText [] = .ok "" := by
  simp [encodeAllJson]

end Xsh.Json.Codec.Sequence
