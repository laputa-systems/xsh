import Xsh.Json.Codec.Lexical

/-!
SPEC 14, YAML scalars: how `yaml.decode` and `codec.decode("yaml", ...)` type
a plain (unquoted, untagged) scalar. This is the YAML 1.2 core schema:

* null: empty, `~`, `null`, `Null`, `NULL`.
* Bool: `true`, `True`, `TRUE`, `false`, `False`, `FALSE`. (`yes`, `on` and
  `y` are strings.)
* Int: `[-+]?[0-9]+`, `0o[0-7]+` or `0x[0-9a-fA-F]+`, within i64. A value
  outside i64 fails with `CodecError.Overflow`. (`0b1`, `1_000`, `0X1F` and
  `-0x1` are strings.)
* Float: `[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?`, rounded to
  the nearest binary64. A YAML Float stays a Float (`1e3` is `1000.0`, `-0.0`
  keeps its sign), unlike JSON's normalization. A result that overflows, and
  `.inf`, `.nan` in any of their core spellings, fail with `Overflow`, since
  XSH has no non-finite Float.
* Every other plain scalar is a string; so are dates such as `2024-01-01`.

A quoted scalar, and one tagged `!!str`, is a string. A custom tag fails with
`CodecError.UnsupportedValue`.
-/

namespace Xsh.Json.Codec.Yaml

open Xsh.Json.Number
open Xsh.Json.Path (FiniteFloat)

/-- A resolved scalar. -/
inductive Scalar where
  | null
  | bool (value : Bool)
  | int (value : Int)
  | float (bits : FiniteFloat)
  | str (text : String)
  deriving DecidableEq

inductive Failure where
  | overflow
  | unsupportedValue
  deriving DecidableEq, Repr

def nullTexts : List String := ["", "~", "null", "Null", "NULL"]
def trueTexts : List String := ["true", "True", "TRUE"]
def falseTexts : List String := ["false", "False", "FALSE"]
def infinityTexts : List String :=
  [".inf", ".Inf", ".INF", "+.inf", "+.Inf", "+.INF", "-.inf", "-.Inf", "-.INF"]
def nanTexts : List String := [".nan", ".NaN", ".NAN"]

def octalDigit (char : Char) : Bool := '0' ≤ char ∧ char ≤ '7'
def hexDigit? (char : Char) : Option Nat :=
  if char.isDigit then some (char.toNat - '0'.toNat)
  else if 'a' ≤ char ∧ char ≤ 'f' then some (char.toNat - 'a'.toNat + 10)
  else if 'A' ≤ char ∧ char ≤ 'F' then some (char.toNat - 'A'.toNat + 10)
  else none

def radixValue (radix : Nat) (digits : List Nat) : Nat :=
  digits.foldl (fun total digit => total * radix + digit) 0

/-- The integer a plain scalar spells in the core schema, if it spells one. -/
def integer? : List Char → Option Int
  | '0' :: 'o' :: digits@(_ :: _) =>
      if digits.all octalDigit then some (radixValue 8 (digits.map (·.toNat - '0'.toNat)))
      else none
  | '0' :: 'x' :: digits@(_ :: _) => (digits.mapM hexDigit?).map (radixValue 16 ·)
  | text => (Xsh.Json.Codec.Lexical.integerText text).map fun (negative, digits) =>
      let magnitude : Int := digitsNat digits
      if negative then -magnitude else magnitude

/-- How a plain scalar resolves. -/
def resolvePlain (text : String) : Except Failure Scalar :=
  if nullTexts.contains text then .ok .null
  else if trueTexts.contains text then .ok (.bool true)
  else if falseTexts.contains text then .ok (.bool false)
  else if infinityTexts.contains text ∨ nanTexts.contains text then .error .overflow
  else match integer? text.toList with
    | some value => if fitsInt value then .ok (.int value) else .error .overflow
    | none =>
        match Xsh.Json.Codec.Lexical.floatToken text.toList with
        | some token =>
            if finite : Xsh.Json.Path.isFiniteFloat token.bits then .ok (.float ⟨token.bits, finite⟩)
            else .error .overflow
        | none => .ok (.str text)

/-- How a scalar node resolves: its style and tag decide before its text. -/
inductive Node where
  | plain (text : String)
  | quoted (text : String)
  | strTag (text : String)
  | customTag (tag text : String)

def resolve : Node → Except Failure Scalar
  | .plain text => resolvePlain text
  | .quoted text | .strTag text => .ok (.str text)
  | .customTag _ _ => .error .unsupportedValue

/-! Facts -/

theorem quoted_scalars_are_strings (text : String) : resolve (.quoted text) = .ok (.str text) := rfl

theorem custom_tags_fail (tag text : String) : resolve (.customTag tag text) = .error .unsupportedValue := rfl

theorem yaml_one_one_booleans_are_strings :
    resolvePlain "yes" = .ok (.str "yes") ∧ resolvePlain "on" = .ok (.str "on") ∧
      resolvePlain "y" = .ok (.str "y") := ⟨rfl, rfl, rfl⟩

theorem core_nulls : resolvePlain "~" = .ok .null ∧ resolvePlain "" = .ok .null := ⟨rfl, rfl⟩

theorem infinity_and_nan_overflow :
    resolvePlain ".inf" = .error .overflow ∧ resolvePlain ".NaN" = .error .overflow := ⟨rfl, rfl⟩

theorem octal_and_hex : resolvePlain "0o17" = .ok (.int 15) ∧ resolvePlain "0x1F" = .ok (.int 31) :=
  ⟨rfl, rfl⟩

theorem underscores_and_binary_are_strings :
    resolvePlain "1_000" = .ok (.str "1_000") ∧ resolvePlain "0b1" = .ok (.str "0b1") := ⟨rfl, rfl⟩

theorem int_past_i64_overflows : resolvePlain "9223372036854775808" = .error .overflow := rfl

end Xsh.Json.Codec.Yaml
