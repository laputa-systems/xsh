import Xsh.Values.FloatOps
import Xsh.Json.Path

/-!
SPEC 14, numbers in decoded JSON. A JSON number token (RFC 8259: an optional
`-`, `0` or a nonzero digit and more digits, an optional `.` and digits, an
optional `e` or `E`, sign and digits) decodes to `Int` or `Float`:

* A token with no fraction and no exponent is an integer token. It decodes to
  `Int` when it fits in i64 and fails with `CodecError.Overflow` otherwise.
* Any other token is rounded to the nearest binary64, ties to even
  (`Xsh.Values.FloatOps.roundToFloat`). A result that overflows to infinity
  fails with `CodecError.Overflow`. A finite result that is integral and fits
  in i64 normalizes to that `Int` (so `1.0`, `1e2` and `-0.0` decode as
  integers); every other finite result stays a `Float`.

`scanNumber` reads one token from the front of a text; `decodeNumber` states
the result. Encoding writes a Float leaf as text that reads back as the same
binary64 (`FloatTextReadsBack`).
-/

namespace Xsh.Json.Number

open Xsh.Values
open Xsh.Values.FloatArith
open Xsh.Values.FloatOps

/-- A scanned number token: its sign, all of its digits as one integer, how
many of them follow the `.`, its exponent, and whether it is an integer token
(no `.` and no exponent). -/
structure Token where
  negative : Bool
  digits : Nat
  fractionDigits : Nat
  exponent : Int
  integerToken : Bool
  deriving DecidableEq, Repr

/-- What a number token decodes to. -/
inductive Decoded where
  | int (value : Int)
  | float (bits : Xsh.Json.Path.FiniteFloat)

/-- Why a number token did not decode: the token breaks the grammar, or its
value has no `Int` or finite `Float` (`CodecError.Overflow`). -/
inductive Failure where
  | syntax
  | overflow
  deriving DecidableEq, Repr

def digitValue (char : Char) : Nat := char.toNat - '0'.toNat

/-- Split a run of decimal digits off the front. -/
def takeDigits (input : List Char) : List Char × List Char :=
  (input.takeWhile Char.isDigit, input.dropWhile Char.isDigit)

def digitsNat (digits : List Char) : Nat :=
  digits.foldl (fun total digit => total * 10 + digitValue digit) 0

/-- Read the integer part: `0` alone, or a nonzero digit and more digits. -/
def scanIntegerPart : List Char → Except Failure (List Char × List Char)
  | '0' :: rest => .ok (['0'], rest)
  | input@(first :: _) =>
      if first.isDigit then .ok (takeDigits input) else .error .syntax
  | [] => .error .syntax

/-- Read an optional fraction: `.` and at least one digit. -/
def scanFraction : List Char → Except Failure (List Char × List Char)
  | '.' :: rest =>
      let (digits, after) := takeDigits rest
      if digits.isEmpty then .error .syntax else .ok (digits, after)
  | input => .ok ([], input)

/-- Read an optional exponent: `e` or `E`, an optional sign and at least one digit. -/
def scanExponent : List Char → Except Failure (Option Int × List Char)
  | marker :: rest =>
      if marker = 'e' ∨ marker = 'E' then
        let (negative, afterSign) := match rest with
          | '-' :: more => (true, more)
          | '+' :: more => (false, more)
          | more => (false, more)
        let (digits, after) := takeDigits afterSign
        if digits.isEmpty then .error .syntax
        else
          let magnitude : Int := digitsNat digits
          .ok (some (if negative then -magnitude else magnitude), after)
      else .ok (none, marker :: rest)
  | [] => .ok (none, [])

/-- Read one number token from the front of a text, returning the rest. -/
def scanNumber (input : List Char) : Except Failure (Token × List Char) := do
  let (negative, afterSign) := match input with
    | '-' :: rest => (true, rest)
    | rest => (false, rest)
  let (whole, afterWhole) ← scanIntegerPart afterSign
  let (fraction, afterFraction) ← scanFraction afterWhole
  let (exponent, rest) ← scanExponent afterFraction
  let hasDot := match afterWhole with
    | '.' :: _ => true
    | _ => false
  return ({
    negative
    digits := digitsNat (whole ++ fraction)
    fractionDigits := fraction.length
    exponent := exponent.getD 0
    integerToken := !hasDot && exponent.isNone
  }, rest)

/-- The token's exact magnitude as a numerator over a denominator. -/
def Token.rational (token : Token) : Nat × Nat :=
  let shift := token.exponent - token.fractionDigits
  if 0 ≤ shift then (token.digits * 10 ^ shift.toNat, 1)
  else (token.digits, 10 ^ (-shift).toNat)

/-- `Int` is i64. -/
def fitsInt (value : Int) : Prop := signed64Min ≤ value ∧ value < signed64Limit

instance (value : Int) : Decidable (fitsInt value) := by
  unfold fitsInt; exact inferInstance

instance (bits : FloatBits) : Decidable (Xsh.Json.Path.isFiniteFloat bits) := by
  unfold Xsh.Json.Path.isFiniteFloat; exact inferInstance

/-- One unit of `magnitudeUnits` is 2^-1074, the least subnormal. -/
def unitsPerOne : Nat := 2 ^ 1074

/-- The `Int` a finite binary64 equals, when it is integral and fits in i64. -/
def integralValue? (bits : FloatBits) : Option Int :=
  match floatClass bits with
  | .finite negative units =>
      if units % unitsPerOne = 0 ∧ fitsInt (signedUnits negative (units / unitsPerOne)) then
        some (signedUnits negative (units / unitsPerOne))
      else none
  | _ => none

/-- The value of an integer token. -/
def Token.integerValue (token : Token) : Int :=
  if token.negative then -(token.digits : Int) else token.digits

/-- The nearest binary64 to a token's exact value. -/
def Token.bits (token : Token) : FloatBits :=
  roundToFloat token.negative token.rational.1 token.rational.2

/-- Every token decodes to one `Int`, one finite `Float`, or an overflow. -/
def decodeToken (token : Token) : Except Failure Decoded :=
  if token.integerToken then
    if fitsInt token.integerValue then .ok (.int token.integerValue) else .error .overflow
  else
    match integralValue? token.bits with
    | some value => .ok (.int value)
    | none =>
        if finite : Xsh.Json.Path.isFiniteFloat token.bits then .ok (.float ⟨token.bits, finite⟩)
        else .error .overflow

/-- The value of a whole text that is exactly one number token. -/
def decodeNumber (text : List Char) : Except Failure Decoded := do
  let (token, rest) ← scanNumber text
  if rest.isEmpty then decodeToken token else throw .syntax

/-- How encoding writes a Float leaf: as text that is one number token and
reads back as the same binary64. The shortest such text is what the runtime
writes, but only reading back is promised. -/
def FloatTextReadsBack (text : List Char) (bits : FloatBits) : Prop :=
  ∃ token, scanNumber text = .ok (token, []) ∧ token.bits = bits

theorem integer_token_in_range_is_int (token : Token) (integer : token.integerToken = true)
    (fits : fitsInt token.integerValue) :
    decodeToken token = .ok (.int token.integerValue) := by
  unfold decodeToken
  rw [ite_eq_left integer, ite_eq_left fits]

theorem integer_token_out_of_range_overflows (token : Token) (integer : token.integerToken = true)
    (wide : ¬ fitsInt token.integerValue) :
    decodeToken token = .error .overflow := by
  unfold decodeToken
  rw [ite_eq_left integer, ite_eq_right wide]

/-- A fraction or exponent token whose rounding is integral and fits in i64
decodes as that `Int`, not as a `Float`. -/
theorem integral_float_token_normalizes_to_int (token : Token) (value : Int)
    (notInteger : token.integerToken = false)
    (integral : integralValue? token.bits = some value) :
    decodeToken token = .ok (.int value) := by
  unfold decodeToken
  rw [ite_eq_right (by simp [notInteger]), integral]

/-- An `Int` from normalization always fits in i64. -/
theorem integral_value_fits (bits : FloatBits) (value : Int)
    (integral : integralValue? bits = some value) : fitsInt value := by
  unfold integralValue? at integral
  split at integral
  · split at integral
    · rename_i guard
      cases integral
      exact guard.2
    · cases integral
  · cases integral

/-- A token whose rounding overflows to infinity fails; no infinity is decoded. -/
theorem nonfinite_rounding_overflows (token : Token) (notInteger : token.integerToken = false)
    (nonfinite : ¬ Xsh.Json.Path.isFiniteFloat token.bits)
    (notIntegral : integralValue? token.bits = none) :
    decodeToken token = .error .overflow := by
  unfold decodeToken
  rw [ite_eq_right (by simp [notInteger]), notIntegral]
  simp only [dite_eq_right nonfinite]

/-- A decoded `Float` is never integral in the i64 range: such values are `Int`. -/
theorem decoded_float_is_not_an_int (token : Token) (bits : Xsh.Json.Path.FiniteFloat)
    (decoded : decodeToken token = .ok (.float bits)) : integralValue? bits.val = none := by
  unfold decodeToken at decoded
  split at decoded
  · split at decoded <;> cases decoded
  · split at decoded
    · cases decoded
    · rename_i missing
      split at decoded
      · cases decoded; exact missing
      · cases decoded

/-- The integer part admits one leading zero only: `01` stops after `0`. -/
theorem leading_zero_ends_the_integer_part (rest : List Char) :
    scanIntegerPart ('0' :: rest) = .ok (['0'], rest) := by
  simp [scanIntegerPart]

/-- A `.` must be followed by a digit. -/
theorem dot_needs_a_digit (rest : List Char) (noDigit : ∀ char ∈ rest.head?, ¬ char.isDigit) :
    scanFraction ('.' :: rest) = .error .syntax := by
  cases rest with
  | nil => simp [scanFraction, takeDigits]
  | cons first more =>
      have : first.isDigit = false := by simpa using noDigit first (by simp)
      simp [scanFraction, takeDigits, List.takeWhile, this]

end Xsh.Json.Number
