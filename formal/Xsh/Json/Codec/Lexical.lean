import Xsh.Json.Number

/-!
SPEC 14, lexical typing: `codec.decode_as(format, text, T)` for formats whose
fields are text (`ini`, `csv`, `tsv`; `Format.lexicalTyping`).

The format decodes first, so every field is a `Str` (CSV and TSV decode as
`Xsh.Json.Codec.Table` says). Each field is then read against the part of `T`
at its place, and the result must satisfy `T` as `require` checks it. Field
text is never trimmed.

* `Int` and `UInt` read an optional `+` or `-` and one or more ASCII digits
  (leading zeros allowed) whose value fits in i64. `UInt` then rejects a
  negative value; `-0` is `0`.
* `Float` reads an optional sign, digits with an optional `.` and more digits
  (at least one digit in all), and an optional `e` or `E`, sign and digits.
  The value rounds to the nearest binary64 and must be finite; it stays a
  `Float`, so `1` reads as `1.0` and `1e-400` as `0.0`.
* `Bool` reads exactly `true` or `false`.
* `T?` reads the empty field as null, and any other text as `T` does.
* A union that has a member admitting text (`Str`, `Any`, or a union or
  optional holding one) keeps the text: `Union[Int, Str]` reads `1` as `"1"`.
* Any other union reads the text once per member. A member whose reading
  equals an earlier member's accepted reading is skipped. Exactly one member
  must accept: none is "no lexical union interpretation satisfies the schema"
  and two are "ambiguous lexical union interpretations". So `Union[Int,
  Float]` reads `1.5` as a Float and fails on `1`, and `Union[Int, Bool]`
  reads `1` as an Int.
* Text no reading applies to stays a `Str`, and fails a target that needs
  something else with "expected T, found Str".

A failure is `CodecError.Schema` whose `value_path` names the field, as
`$[0].port`.
-/

namespace Xsh.Json.Codec.Lexical

open Xsh.Json.Number
open Xsh.Json.Path (FiniteFloat)

/-- The scalar parts of a target type. -/
inductive Target where
  | int
  | uint
  | float
  | bool
  | str
  | any
  | optional (inner : Target)
  | union (members : List Target)
  deriving Repr

/-- A field's value after reading. -/
inductive Read where
  | null
  | int (value : Int)
  | float (bits : FiniteFloat)
  | bool (value : Bool)
  | str (text : String)
  deriving DecidableEq

def Read.same : Read → Read → Bool
  | .null, .null => true
  | .int left, .int right => left == right
  | .float left, .float right => left.val == right.val
  | .bool left, .bool right => left == right
  | .str left, .str right => left == right
  | _, _ => false

inductive Failure where
  | expected
  | ambiguous
  | noInterpretation
  deriving DecidableEq, Repr

/-- `[+-]?[0-9]+`: the sign and the digits. -/
def integerText (text : List Char) : Option (Bool × List Char) :=
  let (negative, digits) := match text with
    | '-' :: rest => (true, rest)
    | '+' :: rest => (false, rest)
    | rest => (false, rest)
  if !digits.isEmpty ∧ digits.all Char.isDigit then some (negative, digits) else none

/-- An `Int` or `UInt` field: the integer, when it fits in i64. -/
def readInt (text : String) : Option Int := do
  let (negative, digits) ← integerText text.toList
  let magnitude : Int := digitsNat digits
  let value := if negative then -magnitude else magnitude
  if fitsInt value then some value else none

/-- A `Float` field's token, scanned with the lexical grammar. -/
def floatToken (text : List Char) : Option Token := do
  let (negative, afterSign) := match text with
    | '-' :: rest => (true, rest)
    | '+' :: rest => (false, rest)
    | rest => (false, rest)
  let (whole, afterWhole) := takeDigits afterSign
  let (fraction, afterFraction) := match afterWhole with
    | '.' :: rest => takeDigits rest
    | rest => ([], rest)
  if whole.isEmpty ∧ fraction.isEmpty then none
  let exponent ← match afterFraction with
    | [] => some 0
    | marker :: rest =>
        if marker = 'e' ∨ marker = 'E' then
          let (sign, digits) := match rest with
            | '-' :: more => (true, more)
            | '+' :: more => (false, more)
            | more => (false, more)
          if !digits.isEmpty ∧ digits.all Char.isDigit then
            let magnitude : Int := digitsNat digits
            some (if sign then -magnitude else magnitude)
          else none
        else none
  return {
    negative
    digits := digitsNat (whole ++ fraction)
    fractionDigits := fraction.length
    exponent
    integerToken := false
  }

/-- A `Float` field: the nearest binary64, when it is finite. -/
def readFloat (text : String) : Option FiniteFloat := do
  let token ← floatToken text.toList
  if finite : Xsh.Json.Path.isFiniteFloat token.bits then some ⟨token.bits, finite⟩ else none

/-- The reading a target gives a field's text, if any. -/
def atom : Target → String → Option Read
  | .optional _, "" => some .null
  | .optional inner, text => atom inner text
  | .int, text | .uint, text => (readInt text).map .int
  | .float, text => (readFloat text).map .float
  | .bool, "true" => some (.bool true)
  | .bool, "false" => some (.bool false)
  | _, _ => none

mutual
/-- Whether a target, or a member of it, takes text as it is. -/
def admitsText : Target → Bool
  | .str | .any => true
  | .optional inner => admitsText inner
  | .union members => admitsTextAny members
  | _ => false

def admitsTextAny : List Target → Bool
  | [] => false
  | member :: rest => admitsText member || admitsTextAny rest
end

/-- Whether a value satisfies a target, as `require` checks it. -/
def satisfies : Target → Read → Bool
  | .int, .int _ => true
  | .uint, .int value => 0 ≤ value
  | .float, .float _ => true
  | .bool, .bool _ => true
  | .str, .str _ => true
  | .any, _ => true
  | .optional _, .null => true
  | .optional inner, value => satisfies inner value
  | .union members, value => satisfiesAny members value
  | _, _ => false
where
  satisfiesAny : List Target → Read → Bool
    | [], _ => false
    | member :: rest, value => satisfies member value || satisfiesAny rest value

/-- Read a union member by member, keeping the one accepted reading. -/
def unionReads (text : String) : List Target → Option Read → Except Failure (Option Read)
  | [], accepted => .ok accepted
  | member :: rest, accepted =>
      let reading := (atom member text).getD (.str text)
      if accepted.any (·.same reading) then unionReads text rest accepted
      else if satisfies member reading then
        if accepted.isSome then .error .ambiguous else unionReads text rest (some reading)
      else unionReads text rest accepted

/-- `decode_as` of one text field against its target. -/
def readField (target : Target) (text : String) : Except Failure Read :=
  match target with
  | .union members =>
      if admitsTextAny members then .ok (.str text)
      else match unionReads text members none with
        | .ok (some reading) => .ok reading
        | .ok none => .error .noInterpretation
        | .error failure => .error failure
  | _ =>
      let reading := (atom target text).getD (.str text)
      if satisfies target reading then .ok reading else .error .expected

/-! Facts -/

theorem empty_optional_field_is_null (inner : Target) : readField (.optional inner) "" = .ok .null := by
  cases inner <;> rfl

theorem text_union_keeps_the_text (members : List Target) (text : String)
    (admits : admitsTextAny members = true) :
    readField (.union members) text = .ok (.str text) := by
  simp [readField, admits]

theorem bool_reads_exactly_true_and_false :
    readField .bool "true" = .ok (.bool true) ∧ readField .bool "false" = .ok (.bool false) ∧
      readField .bool "True" = .error .expected :=
  ⟨rfl, rfl, rfl⟩

theorem int_rejects_surrounding_space : readField .int " 5" = .error .expected := by rfl

theorem uint_rejects_a_negative : readField .uint "-5" = .error .expected := by rfl

theorem uint_reads_negative_zero : readField .uint "-0" = .ok (.int 0) := by rfl

theorem leading_zeros_are_allowed : readInt "007" = some 7 := by decide

theorem int_past_i64_does_not_read : readInt "9223372036854775808" = none := by decide

theorem int_and_bool_union_reads_one_as_int :
    (readField (.union [.int, .bool]) "1").toOption.map (·.same (.int 1)) = some true := by
  decide

theorem float_grammar_needs_a_digit :
    floatToken ".".toList = none ∧ floatToken "e5".toList = none ∧ floatToken "1e".toList = none := by
  decide

end Xsh.Json.Codec.Lexical
