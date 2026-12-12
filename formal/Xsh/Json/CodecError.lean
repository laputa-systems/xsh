import Xsh.Json.Decode

/-!
SPEC 14, `CodecError`: how every codec (JSON, YAML, TOML, INI, CSV, TSV)
fails. An error is one variant and a fixed set of facets.

* `message` and `format` are always present; `input_path` when the text came
  from a file; `line`, `column` and `offset` when the position is known; and
  `value_path` when the failure is inside a value.
* `offset` is the zero-based byte offset into the input. `line` is one plus
  the number of line feeds before it, and `column` is one plus the number of
  characters (Unicode scalars, not bytes) between the last line feed and it.
* Which shared error kinds a variant implements: `Syntax`, `Encoding`,
  `Overflow` and `DuplicateKey` implement `InvalidData`; `Limit` implements
  `CaptureLimit`.

The message wording is not part of the contract.
-/

namespace Xsh.Json.CodecError

/-- The variants of `CodecError`. -/
inductive Variant where
  | syntax
  | encoding
  | unsupportedFormat
  | unsupportedValue
  | overflow
  | duplicateKey
  | limit
  | options
  | schema
  deriving DecidableEq, Repr

/-- The variant's name as a script matches it, as in `CodecError.Syntax`. -/
def Variant.name : Variant → String
  | .syntax => "Syntax"
  | .encoding => "Encoding"
  | .unsupportedFormat => "UnsupportedFormat"
  | .unsupportedValue => "UnsupportedValue"
  | .overflow => "Overflow"
  | .duplicateKey => "DuplicateKey"
  | .limit => "Limit"
  | .options => "Options"
  | .schema => "Schema"

def Variant.all : List Variant :=
  [.syntax, .encoding, .unsupportedFormat, .unsupportedValue, .overflow,
   .duplicateKey, .limit, .options, .schema]

def Variant.ofName? (name : String) : Option Variant :=
  Variant.all.find? (·.name == name)

/-- Variants that implement the shared `InvalidData` error kind. -/
def Variant.invalidData : Variant → Bool
  | .syntax | .encoding | .overflow | .duplicateKey => true
  | _ => false

/-- Variants that implement the shared `CaptureLimit` error kind. -/
def Variant.captureLimit : Variant → Bool
  | .limit => true
  | _ => false

/-- The facets every `CodecError` carries. -/
structure Facets where
  message : String
  format : String
  inputPath : Option String
  line : Option Nat
  column : Option Nat
  offset : Option Nat
  valuePath : Option String
  deriving DecidableEq, Repr

structure CodecError where
  variant : Variant
  facets : Facets
  deriving DecidableEq, Repr

/-- The variant of a JSON decode failure. -/
def ofDecodeFailure : Xsh.Json.Decode.Failure → Variant
  | .syntax => .syntax
  | .overflow => .overflow
  | .duplicateKey _ => .duplicateKey
  | .limit _ => .limit

/-- The line and column of a byte offset in a text, or none when the offset
is not at the start of a character or is past the end. -/
def coordinates (text : String) (offset : Nat) : Option (Nat × Nat) :=
  let rec go : List Char → Nat → Nat → Nat → Option (Nat × Nat)
    | rest, at_, line, column =>
        if at_ = offset then some (line, column)
        else if offset < at_ then none
        else match rest with
          | [] => none
          | char :: more =>
              if char = '\n' then go more (at_ + char.utf8Size) (line + 1) 1
              else go more (at_ + char.utf8Size) line (column + 1)
  go text.toList 0 1 1

/-- The start of a text is line 1, column 1. -/
theorem start_is_line_one_column_one (text : String) :
    coordinates text 0 = some (1, 1) := by
  unfold coordinates
  cases text.toList <;> rw [coordinates.go] <;> simp

/-- Names round-trip, so a recorded variant name identifies one variant. -/
theorem variant_names_round_trip (variant : Variant) :
    Variant.ofName? variant.name = some variant := by
  cases variant <;> rfl

/-- No variant is both `InvalidData` and `CaptureLimit`. -/
theorem invalid_data_and_capture_limit_are_disjoint (variant : Variant) :
    ¬ (variant.invalidData = true ∧ variant.captureLimit = true) := by
  cases variant <;> simp [Variant.invalidData, Variant.captureLimit]

/-- Every JSON decode failure is `InvalidData` or `CaptureLimit`. -/
theorem decode_failures_are_classified (failure : Xsh.Json.Decode.Failure) :
    (ofDecodeFailure failure).invalidData = true ∨
      (ofDecodeFailure failure).captureLimit = true := by
  cases failure <;> simp [ofDecodeFailure, Variant.invalidData, Variant.captureLimit]

end Xsh.Json.CodecError
