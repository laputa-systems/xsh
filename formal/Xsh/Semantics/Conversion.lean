import Xsh.Semantics.CoreControl

/-!
# Conversion: `value as T` (SPEC 6.11)

A conversion is never a new operation. Each pair of types it accepts names an
operation the language already has, one that returns a `Result`, and
`value as T` is that operation under `?`. This module is the definition of
which operation each pair names (`Row`), which pair a value and a written type
select (`Row.select`), and the `Result` the operation gives (`Row.apply`,
`convert`). `CoreControl.Machine.conversion` is the field a machine fills with
`convert`; the `?` around it is the machine's.

| Value | `as` | Is exactly | Fails with kind |
|---|---|---|---|
| `Str` | `Int` | `text.parse_int()` | `parse-int` |
| `Str` | `UInt` | `text.parse_uint()` | `parse-uint` |
| `Str` | `Float` | `text.parse_float()` | `parse-float` |
| `Str` | `Path` | `Path.parse_bytes(bytes.from_text(text))` | `nul-path` |
| `Bytes` | `Str` | `data.utf8()` | `invalid-utf8` |
| `Bytes` | `Path` | `Path.parse_bytes(data)` | `nul-path` |
| `Int` | `UInt` | `n.require(UInt)` | `schema` |
| `Int` or `UInt` | a bounded integer type `T` | `n.require(T)` | `schema` |

An optional operand `P?` converts where `P` does: `value.require(P)?` first,
so `null` fails with `schema` (`convertOptional`).

The pair is the operand's static type and the written type, matched exactly;
every other pair is the checker's `check.conversion`, so no conversion loses
information without saying so. At run time the operand's value already says
which row the checker chose: a `Str` value, a `Bytes` value or an integer. A
bounded value converts as the integer it is. Text converts to a bounded type
in two steps, `(text as Int) as Port`, so there is no text row for it.

The operations are the ones `CoreControl` already defines: `textMethod` for
`parse_int`, `parse_uint` and `parse_float`, `bytesMethod` for `utf8`, the
validation model's `requireValue` for `require`, and `pathParseBytes` below
for `Path.parse_bytes`. What each reads (whitespace, signs, radix prefixes,
`_` separators, exponents, `nan`, `inf`) is that operation's definition.
-/

namespace Xsh.Semantics.Conversion

open Xsh.Values
open Xsh.Core
open Xsh.Semantics.CoreEval
open Xsh.Semantics.CoreControl
open Xsh.Validation.Core.Require

variable {Declaration Identity Source : Type}

/-- The operation one accepted conversion performs, one per row of the
table. -/
inductive Row where
  /-- `Str as Int`: `text.parse_int()`. -/
  | textToInt
  /-- `Str as UInt`: `text.parse_uint()`. -/
  | textToUInt
  /-- `Str as Float`: `text.parse_float()`. -/
  | textToFloat
  /-- `Str as Path`: `Path.parse_bytes(bytes.from_text(text))`. -/
  | textToPath
  /-- `Bytes as Str`: `data.utf8()`. -/
  | bytesToText
  /-- `Bytes as Path`: `Path.parse_bytes(data)`. -/
  | bytesToPath
  /-- `Int as UInt`: `n.require(UInt)`. -/
  | intToUInt
  /-- An `Int` or `UInt` as the bounded integer type `bounds` names:
  `n.require(T)`. -/
  | intToBounded (bounds : Xsh.Validation.BoundedSpec)
  deriving DecidableEq

/-- The error kind a failed conversion of each row carries: its operation's. -/
def Row.errorKind : Row → String
  | .textToInt => "parse-int"
  | .textToUInt => "parse-uint"
  | .textToFloat => "parse-float"
  | .textToPath | .bytesToPath => "nul-path"
  | .bytesToText => "invalid-utf8"
  | .intToUInt | .intToBounded _ => "schema"

/-- The row a value and the type written after `as` select: a `Str` to `Int`,
`UInt`, `Float` or `Path`, `Bytes` to `Str` or `Path`, and an integer to
`UInt` or a bounded integer type. `none` is every other pair, which the
checker rejects as `check.conversion`. -/
def Row.select (value : Value Declaration Identity Source) (target : ValueType Declaration) : Option Row :=
  match value.eraseNominal, target with
  | .scalar (.string _), .primitive .integer => some .textToInt
  | .scalar (.string _), .primitive .unsignedInteger => some .textToUInt
  | .scalar (.string _), .primitive .float => some .textToFloat
  | .scalar (.string _), .primitive .path => some .textToPath
  | .scalar (.bytes _), .primitive .string => some .bytesToText
  | .scalar (.bytes _), .primitive .path => some .bytesToPath
  | .scalar (.integer _), .primitive .unsignedInteger => some .intToUInt
  | .scalar (.integer _), .boundedInteger bounds => some (.intToBounded bounds)
  | _, _ => none

/-- `Path.parse_bytes(data)`: `Ok` of the path the bytes spell, or, when they
contain NUL, `Err` of the `nul-path` error. Any other byte, UTF-8 or not, is
part of a path. -/
def pathParseBytes (errors : Errors Declaration Identity Source) (data : List UInt8) :
    Value Declaration Identity Source :=
  match NativePath.fromBytes? data with
  | some path => .ok (.scalar (.path path))
  | none => .err (errors.described "nul-path" "paths cannot contain NUL bytes")

/-- The `Result` a method call gives, or `none` when the method model has no
value for it. -/
def methodResult : Result Declaration Identity Source (Value Declaration Identity Source) →
    Option (Value Declaration Identity Source)
  | .value value => some value
  | _ => none

variable [DecidableEq Declaration]

/-- The `Result` one row's operation gives for a value: exactly the
operation of the table, given the runtime's errors and the boundary and error
family `require` validates with. `none` when the value is not the row's
operand. -/
def Row.apply (boundary : Boundary Declaration Identity Source) (family : Declaration)
    (errors : Errors Declaration Identity Source) :
    Row → Value Declaration Identity Source → Option (Value Declaration Identity Source)
  | row, value =>
    match row, value.eraseNominal with
    | .textToInt, .scalar (.string text) => methodResult (textMethod errors .parseInt text [])
    | .textToUInt, .scalar (.string text) => methodResult (textMethod errors .parseUint text [])
    | .textToFloat, .scalar (.string text) => methodResult (textMethod errors .parseFloat text [])
    | .textToPath, .scalar (.string text) => some (pathParseBytes errors text.toUTF8.toList)
    | .bytesToText, .scalar (.bytes data) => methodResult (bytesMethod errors .utf8 data [])
    | .bytesToPath, .scalar (.bytes data) => some (pathParseBytes errors data)
    | .intToUInt, .scalar (.integer n) =>
      some (requireValue boundary family .keep (.primitive .unsignedInteger) (.scalar (.integer n)))
    | .intToBounded bounds, .scalar (.integer n) =>
      some (requireValue boundary family .keep (.boundedInteger bounds) (.scalar (.integer n)))
    | _, _ => none

/-- `value as T`: the `Result` of the operation the value and the written
type select, before the `?` that propagates its `Err`. `none` is a pair the
table does not accept. -/
def convert (boundary : Boundary Declaration Identity Source) (family : Declaration)
    (errors : Errors Declaration Identity Source) (value : Value Declaration Identity Source)
    (target : ValueType Declaration) : Option (Value Declaration Identity Source) :=
  (Row.select value target).bind fun row => row.apply boundary family errors value

/-- `value as T` where the operand's static type is the optional `P?`: the
operand must first be a `P`, exactly `value.require(P)?`, and then converts
by the row `P` and `T` select. `null` fails with the `schema` error
`require` gives; that `Err` is the conversion's, which the machine's `?`
propagates like any other conversion failure. -/
def convertOptional (boundary : Boundary Declaration Identity Source) (family : Declaration)
    (errors : Errors Declaration Identity Source) (payload : ValueType Declaration)
    (value : Value Declaration Identity Source) (target : ValueType Declaration) :
    Option (Value Declaration Identity Source) :=
  match requireValue boundary family .keep payload value with
  | .ok present => convert boundary family errors present target
  | failed => some failed

/-- A present operand that `require` keeps as it is converts as a plain one. -/
theorem convertOptional_present (boundary : Boundary Declaration Identity Source) (family : Declaration)
    (errors : Errors Declaration Identity Source) (payload : ValueType Declaration)
    (value : Value Declaration Identity Source) (target : ValueType Declaration)
    (kept : requireValue boundary family .keep payload value = .ok value) :
    convertOptional boundary family errors payload value target = convert boundary family errors value target := by
  simp only [convertOptional, kept]

/-- An operand `require` rejects, `null` among them, fails with its error. -/
theorem convertOptional_rejected (boundary : Boundary Declaration Identity Source) (family : Declaration)
    (errors : Errors Declaration Identity Source) (payload : ValueType Declaration)
    (value : Value Declaration Identity Source) (target : ValueType Declaration)
    (failure : Value Declaration Identity Source)
    (rejected : requireValue boundary family .keep payload value = .err failure) :
    convertOptional boundary family errors payload value target = some (.err failure) := by
  simp only [convertOptional, rejected]

/-! ## Each conversion is exactly its operation -/

section Exactly

variable (boundary : Boundary Declaration Identity Source) (family : Declaration)
  (errors : Errors Declaration Identity Source)

theorem convert_text_int (text : String) :
    convert boundary family errors (.scalar (.string text)) (.primitive .integer) =
      methodResult (textMethod errors .parseInt text []) := rfl

theorem convert_text_uint (text : String) :
    convert boundary family errors (.scalar (.string text)) (.primitive .unsignedInteger) =
      methodResult (textMethod errors .parseUint text []) := rfl

theorem convert_text_float (text : String) :
    convert boundary family errors (.scalar (.string text)) (.primitive .float) =
      methodResult (textMethod errors .parseFloat text []) := rfl

theorem convert_text_path (text : String) :
    convert boundary family errors (.scalar (.string text)) (.primitive .path) =
      some (pathParseBytes errors text.toUTF8.toList) := rfl

theorem convert_bytes_text (data : List UInt8) :
    convert boundary family errors (.scalar (.bytes data)) (.primitive .string) =
      methodResult (bytesMethod errors .utf8 data []) := rfl

theorem convert_bytes_path (data : List UInt8) :
    convert boundary family errors (.scalar (.bytes data)) (.primitive .path) =
      some (pathParseBytes errors data) := rfl

theorem convert_int_uint_require (n : IntValue) :
    convert boundary family errors (.scalar (.integer n)) (.primitive .unsignedInteger) =
      some (requireValue boundary family .keep (.primitive .unsignedInteger) (.scalar (.integer n))) := rfl

theorem convert_int_bounded_require (bounds : Xsh.Validation.BoundedSpec) (n : IntValue) :
    convert boundary family errors (.scalar (.integer n)) (.boundedInteger bounds) =
      some (requireValue boundary family .keep (.boundedInteger bounds) (.scalar (.integer n))) := rfl

/-- A bounded value converts as the integer it is: the nominal wrapper is
not part of the conversion. -/
theorem convert_erases_nominal (declaration : Declaration) (value : Value Declaration Identity Source)
    (target : ValueType Declaration) :
    convert boundary family errors (.nominal declaration value) target =
      convert boundary family errors value target := by
  unfold convert Row.select Row.apply
  simp only [Value.eraseNominal]

/-- The pairs the language spells another way do not convert: `Float` to
`Int` (the rounding is the author's), `Int` to `Float` (`.float()`), `Path`
to `Str` (`.display()`), `Str` to `Bytes` (`bytes.from_text`), and a value to
its own type. -/
theorem convert_rejects_other_pairs (x : FloatBits) (n : IntValue) (path : NativePath) (text : String) :
    convert boundary family errors (.scalar (.float x)) (.primitive .integer) = none ∧
    convert boundary family errors (.scalar (.float x)) (.primitive .unsignedInteger) = none ∧
    convert boundary family errors (.scalar (.integer n)) (.primitive .float) = none ∧
    convert boundary family errors (.scalar (.path path)) (.primitive .string) = none ∧
    convert boundary family errors (.scalar (.string text)) (.primitive .bytes) = none ∧
    convert boundary family errors (.scalar (.string text)) (.primitive .string) = none ∧
    convert boundary family errors (.scalar (.integer n)) (.primitive .integer) = none :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end Exactly

/-! ## Integers -/

section Integers

private theorem digit_bounds {c : Char} (h : c.isDigit = true) : 48 ≤ c.toNat ∧ c.toNat ≤ 57 := by
  simpa using Char.isDigit_iff_toNat.mp h

private theorem digit_cases {c : Char} (h : c.isDigit = true) :
    c = '0' ∨ c = '1' ∨ c = '2' ∨ c = '3' ∨ c = '4' ∨ c = '5' ∨ c = '6' ∨ c = '7' ∨ c = '8' ∨ c = '9' := by
  have hb := digit_bounds h
  have e : c.toNat = 48 ∨ c.toNat = 49 ∨ c.toNat = 50 ∨ c.toNat = 51 ∨ c.toNat = 52 ∨ c.toNat = 53 ∨
      c.toNat = 54 ∨ c.toNat = 55 ∨ c.toNat = 56 ∨ c.toNat = 57 := by omega
  simp only [← Char.toNat_inj]
  simpa using e

private theorem radixDigit_ten {c : Char} (h : c.isDigit = true) : radixDigit 10 c = some (c.toNat - 48) := by
  have hb := digit_bounds h
  have low : '0' ≤ c := by
    rw [Char.le_def, UInt32.le_iff_toNat_le, Char.toNat_val, Char.toNat_val]; simp; omega
  have high : c ≤ '9' := by
    rw [Char.le_def, UInt32.le_iff_toNat_le, Char.toNat_val, Char.toNat_val]; simp; omega
  simp only [radixDigit, low, high, and_self, ite_true, Option.bind_some]
  have : c.toNat - 48 < 10 := by omega
  simp [this]

private theorem foldl_digits (l : List Char) (h : ∀ c ∈ l, c.isDigit = true) (acc : Nat) :
    l.foldl (fun total char => total.bind fun sum => (radixDigit 10 char).map (sum * 10 + ·)) (some acc) =
      some (Nat.ofDigitChars 10 l acc) := by
  induction l generalizing acc with
  | nil => simp
  | cons c cs ih =>
    simp only [List.foldl_cons, Option.bind_some, radixDigit_ten (h c (by simp)), Option.map_some]
    rw [ih (fun d hd => h d (by simp [hd])), Nat.ofDigitChars_cons, Nat.mul_comm]
    rfl

private theorem digitsValue_digits (l : List Char) (nonempty : l ≠ []) (h : ∀ c ∈ l, c.isDigit = true) :
    digitsValue 10 l = some (Nat.ofDigitChars 10 l 0) := by
  unfold digitsValue
  have : l.isEmpty = false := by cases l <;> simp_all
  simp only [this, Bool.false_eq_true, ite_false]
  exact foldl_digits l h 0

private theorem digit_not_whitespace {c : Char} (h : c.isDigit = true) : isUnicodeWhitespace c = false := by
  have hb := digit_bounds h
  have hv : c.val.toNat = c.toNat := Char.toNat_val
  unfold isUnicodeWhitespace
  simp only [hv] at *
  simp [UInt32.le_iff_toNat_le, ← UInt32.toNat_inj]
  omega

private theorem trimWhitespace_of_none (l : List Char) (none : ∀ c ∈ l, isUnicodeWhitespace c = false) :
    trimWhitespace l = l := by
  have drop : ∀ m : List Char, (∀ c ∈ m, isUnicodeWhitespace c = false) → m.dropWhile isUnicodeWhitespace = m := by
    intro m hm
    cases m with
    | nil => rfl
    | cons c cs => simp [List.dropWhile, hm c (by simp)]
  unfold trimWhitespace
  rw [drop l none, drop l.reverse (by simpa using none), List.reverse_reverse]

private theorem digits_filter (l : List Char) (h : ∀ c ∈ l, c.isDigit = true) : l.filter (· != '_') = l := by
  rw [List.filter_eq_self]
  intro c hc
  have := digit_bounds (h c hc)
  have : c ≠ '_' := by rintro rfl; simp at this
  simpa using this

/-- `parse_int` reads a run of decimal digits as its value. -/
private theorem parseIntText_digits (l : List Char) (nonempty : l ≠ []) (h : ∀ c ∈ l, c.isDigit = true)
    (bound : Nat.ofDigitChars 10 l 0 ≤ 9223372036854775807) :
    parseIntText (String.ofList l) = .ok (Nat.ofDigitChars 10 l 0) := by
  obtain ⟨c, cs, rfl⟩ := List.exists_cons_of_ne_nil nonempty
  have hl : ∀ d ∈ cs, d.isDigit = true := fun d hd => h d (by simp [hd])
  have value := digitsValue_digits (c :: cs) nonempty h
  have bound' : (Nat.ofDigitChars 10 (c :: cs) 0 : Int) ≤ 9223372036854775807 := by omega
  unfold parseIntText
  rw [String.toList_ofList, trimWhitespace_of_none _ fun d hd => digit_not_whitespace (h d hd)]
  rcases digit_cases (h c (by simp)) with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl
  case inl =>
    cases cs with
    | nil => simp_all
    | cons d ds =>
      rcases digit_cases (hl d (by simp)) with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
        simp_all [digits_filter]
  all_goals simp_all [digits_filter]

/-- `parse_int` reads `-` and a run of decimal digits as the negated value. -/
private theorem parseIntText_negative_digits (l : List Char) (nonempty : l ≠ []) (h : ∀ c ∈ l, c.isDigit = true)
    (bound : Nat.ofDigitChars 10 l 0 ≤ 9223372036854775808) :
    parseIntText (String.ofList ('-' :: l)) = .ok (-(Nat.ofDigitChars 10 l 0 : Int)) := by
  obtain ⟨c, cs, rfl⟩ := List.exists_cons_of_ne_nil nonempty
  have hl : ∀ d ∈ cs, d.isDigit = true := fun d hd => h d (by simp [hd])
  have value := digitsValue_digits (c :: cs) nonempty h
  have low : -9223372036854775808 ≤ -(Nat.ofDigitChars 10 (c :: cs) 0 : Int) := by omega
  have high : -(Nat.ofDigitChars 10 (c :: cs) 0 : Int) ≤ 9223372036854775807 := by omega
  have spaces : ∀ d ∈ '-' :: c :: cs, isUnicodeWhitespace d = false := by
    intro d hd
    rcases List.mem_cons.mp hd with rfl | hd
    · decide
    · exact digit_not_whitespace (h d hd)
  unfold parseIntText
  rw [String.toList_ofList, trimWhitespace_of_none _ spaces]
  rcases digit_cases (h c (by simp)) with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl
  case inl =>
    cases cs with
    | nil => simp_all
    | cons d ds =>
      rcases digit_cases (hl d (by simp)) with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
        simp_all [digits_filter]
  all_goals simp_all [digits_filter]

private theorem validateInt_val (n : IntValue) : validateInt? n.val = some n := by
  unfold validateInt?
  rw [dite_eq_left n.property]

private theorem toDigits_facts (m : Nat) :
    Nat.toDigits 10 m ≠ [] ∧ (∀ c ∈ Nat.toDigits 10 m, c.isDigit = true) ∧
      Nat.ofDigitChars 10 (Nat.toDigits 10 m) 0 = m :=
  ⟨Nat.toDigits_ne_nil, fun _ member => Nat.isDigit_of_mem_toDigits (by decide) (by decide) member,
    Nat.ofDigitChars_ten_toDigits⟩

variable (boundary : Boundary Declaration Identity Source) (family : Declaration)
  (errors : Errors Declaration Identity Source)

/-- Every `Int` formatted as text converts back to itself:
`f"{n}" as Int == n`, `Int`'s least value included. -/
theorem convert_int_text_round_trip (n : IntValue) :
    convert boundary family errors (.scalar (.string (toString n.val))) (.primitive .integer) =
      some (.ok (.scalar (.integer n))) := by
  rw [convert_text_int]
  obtain ⟨v, range⟩ := n
  have range' := range
  unfold signed64Min signed64Limit at range'
  have parsed : parseIntText (toString v) = .ok v := by
    cases v with
    | ofNat m =>
      simp only [Int.ofNat_eq_natCast] at range'
      obtain ⟨nonempty, digits, value⟩ := toDigits_facts m
      have bound : Nat.ofDigitChars 10 (Nat.toDigits 10 m) 0 ≤ 9223372036854775807 := by
        rw [value]; omega
      have := parseIntText_digits _ nonempty digits bound
      rw [value, ← Nat.repr_eq_ofList_toDigits] at this
      exact this
    | negSucc m =>
      rw [Int.negSucc_eq] at range'
      obtain ⟨nonempty, digits, value⟩ := toDigits_facts (m + 1)
      have bound : Nat.ofDigitChars 10 (Nat.toDigits 10 (m + 1)) 0 ≤ 9223372036854775808 := by
        rw [value]; omega
      have := parseIntText_negative_digits _ nonempty digits bound
      rw [value] at this
      show parseIntText ("-" ++ Nat.repr (m + 1)) = .ok (Int.negSucc m)
      rw [Nat.repr_eq_ofList_toDigits, show ("-" : String) = String.ofList ['-'] from rfl, ← String.ofList_append]
      exact this
  show methodResult (textMethod errors .parseInt (toString v) []) = _
  simp only [textMethod, parsed, methodResult]
  rw [validateInt_val ⟨v, range⟩]

private theorem int64FromRadix_plain (base : Nat) (c : Char) (cs : List Char) (plus : c ≠ '+') (minus : c ≠ '-') :
    int64FromRadix base (c :: cs) = (digitsValue base (c :: cs)).bind fun (value : Nat) =>
      if (value : Int) ≤ 9223372036854775807 then some (value : Int) else none := by
  unfold int64FromRadix
  split <;> simp_all

private theorem int64FromRadix_digits (l : List Char) (nonempty : l ≠ []) (h : ∀ c ∈ l, c.isDigit = true)
    (bound : Nat.ofDigitChars 10 l 0 ≤ 9223372036854775807) :
    int64FromRadix 10 l = some ((Nat.ofDigitChars 10 l 0 : Nat) : Int) := by
  obtain ⟨c, cs, rfl⟩ := List.exists_cons_of_ne_nil nonempty
  have value := digitsValue_digits (c :: cs) nonempty h
  have bound' : ((Nat.ofDigitChars 10 (c :: cs) 0 : Nat) : Int) ≤ 9223372036854775807 := by omega
  have hc := digit_bounds (h c (by simp))
  have plus : c ≠ '+' := by rintro rfl; simp at hc
  have minus : c ≠ '-' := by rintro rfl; simp at hc
  rw [int64FromRadix_plain 10 c cs plus minus, value]
  simp only [Option.bind_some, bound', ite_true]

private theorem asciiDigits_of_digits (l : List Char) (h : ∀ c ∈ l, c.isDigit = true) : asciiDigits l = true := by
  unfold asciiDigits
  rw [List.all_eq_true]
  intro c hc
  have hb := digit_bounds (h c hc)
  have low : '0' ≤ c := by
    rw [Char.le_def, UInt32.le_iff_toNat_le, Char.toNat_val, Char.toNat_val]; simp; omega
  have high : c ≤ '9' := by
    rw [Char.le_def, UInt32.le_iff_toNat_le, Char.toNat_val, Char.toNat_val]; simp; omega
  simp [low, high]

omit [DecidableEq Declaration] in
private theorem textMethod_parseUint_digits (text : String) (l : List Char) (v : Int)
    (trimmed : trimWhitespace text.toList = l) (signless : ∀ c ∈ l.head?, c ≠ '+' ∧ c ≠ '-')
    (nonempty : l.isEmpty = false) (ascii : asciiDigits l = true) (parsed : int64FromRadix 10 l = some v) :
    textMethod (Declaration := Declaration) (Identity := Identity) (Source := Source) errors .parseUint text [] =
      match validateInt? v with
      | some valid => Result.value (.ok (.scalar (.integer valid)))
      | none => Result.unsupported := by
  simp only [textMethod]
  rw [trimmed]
  have : (decide (l.head? = some '+') || decide (l.head? = some '-')) = false := by
    cases l with
    | nil => simp at nonempty
    | cons c cs => simp [(signless c (by simp)).1, (signless c (by simp)).2]
  rw [this]
  simp only [nonempty, ascii, Bool.not_true, Bool.or_false, Bool.false_eq_true, ite_false, parsed]
  rfl

/-- A non-negative `Int` formatted as text converts to `UInt` as itself:
`f"{n}" as UInt == n`. -/
theorem convert_uint_text_round_trip (n : IntValue) (nonnegative : 0 ≤ n.val) :
    convert boundary family errors (.scalar (.string (toString n.val))) (.primitive .unsignedInteger) =
      some (.ok (.scalar (.integer n))) := by
  rw [convert_text_uint]
  obtain ⟨v, range⟩ := n
  dsimp only at nonnegative
  have facts : ∃ l, trimWhitespace (toString v).toList = l ∧ (∀ c ∈ l.head?, c ≠ '+' ∧ c ≠ '-') ∧
      l.isEmpty = false ∧ asciiDigits l = true ∧ int64FromRadix 10 l = some v := by
    have range' := range
    unfold signed64Min signed64Limit at range'
    obtain ⟨m, rfl⟩ := Int.eq_ofNat_of_zero_le nonnegative
    obtain ⟨nonempty, digits, value⟩ := toDigits_facts m
    have bound : Nat.ofDigitChars 10 (Nat.toDigits 10 m) 0 ≤ 9223372036854775807 := by
      rw [value]; omega
    have parsed := int64FromRadix_digits _ nonempty digits bound
    rw [value] at parsed
    obtain ⟨c, cs, split⟩ := List.exists_cons_of_ne_nil nonempty
    have hc := digit_bounds (digits c (by simp [split]))
    have plus : c ≠ '+' := by rintro rfl; simp at hc
    have minus : c ≠ '-' := by rintro rfl; simp at hc
    refine ⟨c :: cs, ?_, by simp [plus, minus], rfl, split ▸ asciiDigits_of_digits _ digits, split ▸ parsed⟩
    show trimWhitespace (Nat.repr m).toList = _
    rw [Nat.repr_eq_ofList_toDigits, String.toList_ofList,
      trimWhitespace_of_none _ fun d hd => digit_not_whitespace (digits d hd), split]
  obtain ⟨l, trimmed, signless, nonempty, ascii, parsed⟩ := facts
  show methodResult (textMethod errors .parseUint (toString v) []) = _
  rw [textMethod_parseUint_digits errors _ l v trimmed signless nonempty ascii parsed,
    validateInt_val ⟨v, range⟩]
  rfl

/-- `Int as UInt` is `Ok` of the same integer when it is not negative, and
otherwise `Err` of the `schema` error `require` raises at the value itself. -/
theorem convert_int_uint (n : IntValue) :
    convert boundary family errors (.scalar (.integer n)) (.primitive .unsignedInteger) =
      some (if 0 ≤ n.val then .ok (.scalar (.integer n))
        else .err (.error (schemaError family ⟨[], .mismatch⟩))) := by
  rw [convert_int_uint_require]
  congr 1
  unfold Xsh.Validation.Core.Require.requireValue
  by_cases member : Membership.value boundary.world (.primitive .unsignedInteger)
      (Value.scalar (Declaration := Declaration) (Identity := Identity) (Source := Source) (.integer n))
  · have converted : Xsh.Validation.Core.Require.convert boundary .keep [] (.primitive .unsignedInteger)
        (.scalar (.integer n)) = .ok (.scalar (.integer n)) := by
      simp only [Xsh.Validation.Core.Require.convert]
      exact checkMember_ok.mpr ⟨member, rfl⟩
    have : 0 ≤ n.val := by simpa [Membership.value, Membership.primitive, Value.eraseNominal] using member
    simp [converted, this]
  · have converted : Xsh.Validation.Core.Require.convert boundary .keep [] (.primitive .unsignedInteger)
        (.scalar (.integer n)) = .error ⟨[], .mismatch⟩ := by
      simp only [Xsh.Validation.Core.Require.convert, checkMember]
      have : ¬ Membership.check boundary.world boundary.contracts (.primitive .unsignedInteger)
          (Value.scalar (Declaration := Declaration) (Identity := Identity) (Source := Source) (.integer n)) = true :=
        fun checked => member ((Membership.check_iff _ _ _ _).mp checked)
      simp [this]
    have : ¬ 0 ≤ n.val := by simpa [Membership.value, Membership.primitive, Value.eraseNominal] using member
    simp [converted, this]

/-- `n as T` for a bounded integer type `T` is `Ok` of the same integer when
`T`'s bounds hold it, and otherwise `Err` of the `schema` error. -/
theorem convert_int_bounded (bounds : Xsh.Validation.BoundedSpec) (n : IntValue) :
    convert boundary family errors (.scalar (.integer n)) (.boundedInteger bounds) =
      some (if bounds.accepts n.val then .ok (.scalar (.integer n))
        else .err (.error (schemaError family ⟨[], .mismatch⟩))) := by
  rw [convert_int_bounded_require]
  congr 1
  unfold Xsh.Validation.Core.Require.requireValue
  by_cases member : Membership.value boundary.world (.boundedInteger bounds)
      (Value.scalar (Declaration := Declaration) (Identity := Identity) (Source := Source) (.integer n))
  · have converted : Xsh.Validation.Core.Require.convert boundary .keep [] (.boundedInteger bounds)
        (.scalar (.integer n)) = .ok (.scalar (.integer n)) := by
      simp only [Xsh.Validation.Core.Require.convert]
      exact checkMember_ok.mpr ⟨member, rfl⟩
    have : bounds.accepts n.val := by simpa [Membership.value, Value.eraseNominal] using member
    simp [converted, this]
  · have converted : Xsh.Validation.Core.Require.convert boundary .keep [] (.boundedInteger bounds)
        (.scalar (.integer n)) = .error ⟨[], .mismatch⟩ := by
      simp only [Xsh.Validation.Core.Require.convert, checkMember]
      have : ¬ Membership.check boundary.world boundary.contracts (.boundedInteger bounds)
          (Value.scalar (Declaration := Declaration) (Identity := Identity) (Source := Source) (.integer n)) = true :=
        fun checked => member ((Membership.check_iff _ _ _ _).mp checked)
      simp [this]
    have : ¬ bounds.accepts n.val := by simpa [Membership.value, Value.eraseNominal] using member
    simp [converted, this]

/-- `parse_int` reads one sign: a second sign is not an integer. -/
theorem convert_text_int_second_sign :
    (∃ message, convert boundary family errors (.scalar (.string "--5")) (.primitive .integer) =
      some (.err (errors.described "parse-int" message))) ∧
    (∃ message, convert boundary family errors (.scalar (.string "+-5")) (.primitive .integer) =
      some (.err (errors.described "parse-int" message))) := by
  exact ⟨⟨"invalid integer `--5`", rfl⟩, ⟨"invalid integer `+-5`", rfl⟩⟩

end Integers


section Bytes

variable (boundary : Boundary Declaration Identity Source) (family : Declaration)
  (errors : Errors Declaration Identity Source)

private theorem toList_loop (bs : ByteArray) (k : Nat) : ∀ (i : Nat) (r : List UInt8), bs.size - i = k → i ≤ bs.size →
    ByteArray.toList.loop bs i r = r.reverse ++ bs.data.toList.drop i := by
  induction k with
  | zero =>
    intro i r hk hi
    have : i = bs.size := by omega
    subst this
    rw [ByteArray.toList.loop.eq_1, ite_eq_right (Nat.lt_irrefl _)]
    have : bs.data.toList.drop bs.size = [] := by
      apply List.drop_of_length_le; rw [Array.length_toList]; exact Nat.le_refl _
    rw [this, List.append_nil]
  | succ k ih =>
    intro i r hk hi
    have lt : i < bs.size := by omega
    rw [ByteArray.toList.loop.eq_1, ite_eq_left lt, ih (i + 1) _ (by omega) (by omega)]
    have lt' : i < bs.data.toList.length := by rw [Array.length_toList]; exact lt
    have get : bs.get! i = bs.data.toList[i]'lt' := by
      obtain ⟨data⟩ := bs
      exact getElem!_pos data i lt
    rw [get, List.reverse_cons, List.append_assoc, List.singleton_append, ← List.drop_eq_getElem_cons lt']

private theorem byteArray_toList (bs : ByteArray) : bs.toList = bs.data.toList := by
  rw [ByteArray.toList, toList_loop bs _ 0 [] rfl (Nat.zero_le _)]
  simp

/-- Text encoded as UTF-8 bytes converts back to the same text:
`s.bytes() as Str == s`. -/
theorem convert_bytes_text_round_trip (text : String) :
    convert boundary family errors (.scalar (.bytes text.toUTF8.toList)) (.primitive .string) =
      some (.ok (.scalar (.string text))) := by
  rw [convert_bytes_text]
  have array : (⟨text.toUTF8.toList.toArray⟩ : ByteArray) = text.toByteArray := by
    rw [byteArray_toList, String.toUTF8_eq_toByteArray, Array.toArray_toList]
  simp only [bytesMethod, array, String.fromUTF8?, dite_eq_left text.isValidUTF8, methodResult]
  rfl

/-- Bytes with no NUL byte convert to the path of exactly those bytes. -/
theorem convert_bytes_path_ok (data : List UInt8) (clean : ∀ byte ∈ data, byte ≠ 0) :
    convert boundary family errors (.scalar (.bytes data)) (.primitive .path) =
      some (.ok (.scalar (.path ⟨data, clean⟩))) := by
  rw [convert_bytes_path]
  unfold pathParseBytes NativePath.fromBytes?
  rw [dite_eq_left clean]

/-- A path's own bytes convert back to it: `p.bytes() as Path == p`. -/
theorem convert_bytes_path_round_trip (path : NativePath) :
    convert boundary family errors (.scalar (.bytes path.bytes)) (.primitive .path) =
      some (.ok (.scalar (.path path))) :=
  convert_bytes_path_ok boundary family errors path.bytes path.noNul

/-- Bytes holding a NUL byte fail to convert to `Path` with a `nul-path` error. -/
theorem convert_bytes_path_nul (data : List UInt8) (nul : (0 : UInt8) ∈ data) :
    convert boundary family errors (.scalar (.bytes data)) (.primitive .path) =
      some (.err (errors.described "nul-path" "paths cannot contain NUL bytes")) := by
  rw [convert_bytes_path]
  unfold pathParseBytes NativePath.fromBytes?
  rw [dite_eq_right (fun clean => absurd rfl (clean 0 nul))]

/-- `Str as Path` is `Bytes as Path` of the text's UTF-8 encoding, so text
converts to a path exactly when it has no NUL character. -/
theorem convert_text_path_bytes (text : String) :
    convert boundary family errors (.scalar (.string text)) (.primitive .path) =
      convert boundary family errors (.scalar (.bytes text.toUTF8.toList)) (.primitive .path) := rfl

end Bytes

end Xsh.Semantics.Conversion
