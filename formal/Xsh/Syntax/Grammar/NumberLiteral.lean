import Xsh.Syntax.Grammar.Literal
import Xsh.Values.IntegerOps
import Xsh.Values.DurationOps
import Xsh.Values.FloatLiterals

/-!
# Number, duration and size literals, and width specs

This module defines what a number token stands for and how the width spec of
an f-string part is read.

`lexNumber` in `Lexer.lean` defines how a number is written; `readNumber`
here gives the value of the token it lexes:

- An integer literal, decimal or `0o` octal, stands for its value as an
  `Int`; one at or above `2 ^ 63` has none, and the checker reports
  `check.int-literal`.
- A size literal, decimal digits and a unit of `sizeUnits`, stands for its
  count times the unit's bytes as a `UInt`; a product at or above `2 ^ 63` has
  none (`check.size-literal`).
- A float literal stands for `decimalFloat` of its text
  (`Values/FloatLiterals`): its exact decimal value rounded to the nearest
  binary64, ties to even, overflowing to infinity. It always has a value.
- A duration literal, decimal digits and a unit of `durationUnits`, stands
  for its count times the unit's milliseconds; a product at or above
  `2 ^ 64` has none (`check.duration-literal`). The check is
  `DurationOps.checkedMillis`.

`splitWidthSpec` reads the body of an f-string part: the body's expression
ends at its first `:` token outside brackets, and the text after that `:`,
without the whitespace at its end, is the width spec. `parseWidthSpec` reads
it: `>N` aligns right, `<N` aligns left and `0N` pads with zeros, where `N` is
ASCII digits for a width from 1 to `2 ^ 30 - 1`; any other spec is
`parse.fmt-spec`. That the expression ends at that `:` is a fact about the
grammar, whose expressions hold a `:` only inside brackets; the corpus checks
it wherever the Rust parser reads the expression without a diagnostic. What
the width does to the text is a matter of display, not of this module.

The Rust parser and checker implement these rules by hand: `IntLiteral`,
`FloatLiteral` and `DurationLiteral` in `src/syntax/node.rs`, `SIZE_SUFFIXES`
in `src/syntax/grammar.rs`, `parse_fmt_interpolation_for` and
`parse_format_spec` in `src/syntax/parser/literals.rs`, `MAX_FORMAT_WIDTH`
in `src/syntax/arena.rs`, and the literal arms
of `src/sema/check/expr.rs`. Two checks keep the two in step:

- The lexer corpus (`formal/scripts/LexerCorpus.lean`) records, for every
  number token of every corpus source, the value the Rust parser gives it,
  and for every part of every f-string, what follows the part's expression,
  and fails when `readNumber` or `splitWidthSpec` gives something else.
- `numberLiteralRustDigest` records the BLAKE3 digest of that Rust text. The
  Cargo test `lean_number_literal_names_the_current_rust_numbers` fails when
  the text changes.
-/

namespace Xsh.Syntax.Grammar

open Xsh.Values

/-- The BLAKE3 digest of the Rust text that implements this module. -/
def numberLiteralRustDigest : String :=
  "a4889b65fd6805c54addfdc8ca790162e343b0cada7dc10354a61eaf89fab823"

/-! ## Units -/

/-- Each size suffix with the bytes it stands for (`SIZE_SUFFIXES`): binary
units are powers of 1024 and decimal units powers of 1000. -/
def sizeUnits : List (String × Nat) :=
  [("KiB", 2 ^ 10), ("MiB", 2 ^ 20), ("GiB", 2 ^ 30), ("KB", 10 ^ 3), ("MB", 10 ^ 6), ("GB", 10 ^ 9)]

/-- The size units are the suffixes the lexer reads, in its order. -/
theorem sizeUnits_suffixes : sizeUnits.map Prod.fst = sizeSuffixes := rfl

/-- Each duration suffix with the milliseconds it stands for
(`DurationLiteral::millis`). -/
def durationUnits : List (String × Nat) :=
  [("ms", 1), ("s", 1000), ("m", 60 * 1000), ("h", 60 * 60 * 1000)]

/-- The duration units are the suffixes the lexer reads, in its order. -/
theorem durationUnits_suffixes : durationUnits.map Prod.fst = durationSuffixes := rfl

/-! ## Digits -/

/-- The value of a decimal digit byte. -/
def digitValue? (b : UInt8) : Option Nat :=
  if byte '0' ≤ b && b ≤ byte '9' then some (b - byte '0').toNat else none

/-- The value of a nonempty run of digits below `base`. -/
def digitsIn (base : Nat) (digits : List UInt8) : Option Nat :=
  if digits.isEmpty then none
  else digits.foldl (fun total digit => total.bind fun sum =>
    (digitValue? digit).bind fun value => if value < base then some (sum * base + value) else none)
    (some 0)

/-- `text` without `suffix` at its end, when it ends with it. -/
def stripSuffix (text : List UInt8) (suffix : String) : Option (List UInt8) :=
  let suffix := suffix.toUTF8.toList
  if suffix.isSuffixOf text then some (text.take (text.length - suffix.length)) else none

/-- The text before the first unit of `units` that `text` ends with, and that
unit's amount. -/
def splitUnit (units : List (String × Nat)) (text : List UInt8) : Option (List UInt8 × Nat) :=
  units.findSome? fun (suffix, amount) => (stripSuffix text suffix).map (·, amount)

/-! ## Numbers -/

/-- What a number literal stands for. -/
inductive NumberValue where
  | int (value : IntValue)
  /-- A size literal's byte count. -/
  | size (bytes : UIntValue)
  | float (bits : FloatBits)
  | duration (value : DurationValue)
  deriving DecidableEq, Repr

/-- The diagnostic the checker reports for a literal with no value. -/
inductive NumberCode where
  | intLiteral
  | sizeLiteral
  | durationLiteral
  deriving DecidableEq, Repr

/-- The code as diagnostics print it. -/
def NumberCode.name : NumberCode → String
  | .intLiteral => "check.int-literal"
  | .sizeLiteral => "check.size-literal"
  | .durationLiteral => "check.duration-literal"

/-- What a number token stands for. -/
inductive NumberReading where
  | value (value : NumberValue)
  /-- The literal is out of its type's range. -/
  | outOfRange (code : NumberCode)
  /-- The lexer rejects the token (`lex.invalid-octal`, `lex.invalid-float`). -/
  | malformed
  deriving DecidableEq, Repr

/-- An integer's value, checked against the `Int` range (`IntegerOps.checkedInt`). -/
def intReading (value : Nat) : NumberReading :=
  match IntegerOps.checkedInt value with
  | .value bounded => .value (.int bounded)
  | .fault _ => .outOfRange .intLiteral

/-- An `Int` token's text (`IntLiteral::from_text`): `0o` and octal digits,
or decimal digits and a size unit, or decimal digits. -/
def readInt (text : List UInt8) : NumberReading :=
  match text with
  | 0x30 :: 0x6F :: octal =>
    match digitsIn 8 octal with
    | some value => intReading value
    | none => .malformed
  | _ =>
    match splitUnit sizeUnits text with
    | some (count, bytes) =>
      match digitsIn 10 count with
      | some count =>
        match validateUInt? (count * bytes) with
        | some bytes => .value (.size bytes)
        | none => .outOfRange .sizeLiteral
      | none => .malformed
    | none =>
      match digitsIn 10 text with
      | some value => intReading value
      | none => .malformed

/-- A `Float` token's text (`FloatLiteral::from_text`). -/
def readFloat (text : List UInt8) : NumberReading :=
  match String.fromUTF8? ⟨text.toArray⟩ with
  | some lexeme =>
    match FloatLiterals.decimalFloat lexeme with
    | some bits => .value (.float bits)
    | none => .malformed
  | none => .malformed

/-- A `Duration` token's text (`DurationLiteral::from_text`): decimal digits
and a duration unit. -/
def readDuration (text : List UInt8) : NumberReading :=
  match splitUnit durationUnits text with
  | some (count, millis) =>
    match digitsIn 10 count with
    | some count =>
      match DurationOps.checkedMillis (count * millis) with
      | .millis value => .value (.duration value)
      | _ => .outOfRange .durationLiteral
    | none => .malformed
  | none => .malformed

/-- What the number token `token` of `s` stands for; `none` when it is not a
number token. -/
def readNumber (s : Source) (token : RawToken) : Option NumberReading :=
  let text := (s.extract token.start token.stop).toList
  match token.tag with
  | .int => some (readInt text)
  | .float => some (readFloat text)
  | .duration => some (readDuration text)
  | _ => none

/-- A float literal's value is the one `Values/FloatLiterals` gives it: the
rounding of its exact decimal value. -/
theorem readFloat_meaning (text : List UInt8) (bits : FloatBits)
    (read : readFloat text = .value (.float bits)) :
    ∃ lexeme, String.fromUTF8? ⟨text.toArray⟩ = some lexeme ∧
      FloatLiterals.FloatLiteralMeaning lexeme bits := by
  unfold readFloat at read
  cases decoded : String.fromUTF8? ⟨text.toArray⟩ with
  | none => simp [decoded] at read
  | some lexeme =>
    cases parsed : FloatLiterals.decimalFloat lexeme with
    | none => simp [decoded, parsed] at read
    | some found =>
      simp [decoded, parsed] at read
      subst read
      exact ⟨lexeme, rfl, FloatLiterals.decimal_float_meaning lexeme found parsed⟩

/-- A duration literal's value is its count times its unit in milliseconds. -/
theorem readDuration_value (text : List UInt8) (value : DurationValue)
    (read : readDuration text = .value (.duration value)) :
    ∃ count unit millis, splitUnit durationUnits text = some (count, unit) ∧
      digitsIn 10 count = some millis ∧ value.val = millis * unit := by
  unfold readDuration at read
  cases split : splitUnit durationUnits text with
  | none => simp [split] at read
  | some pair =>
    obtain ⟨count, unit⟩ := pair
    cases digits : digitsIn 10 count with
    | none => simp [split, digits] at read
    | some millis =>
      by_cases bound : millis * unit < signed64Width
      · simp [split, digits, DurationOps.checkedMillis, validateDuration?, bound] at read
        exact ⟨count, unit, millis, rfl, digits, by rw [← read]⟩
      · simp [split, digits, DurationOps.checkedMillis, validateDuration?, bound] at read

/-- The value of a number reading as an integer, for witnesses. -/
def NumberReading.raw? : NumberReading → Option Int
  | .value (.int number) => some number.val
  | .value (.size bytes) => some bytes.val
  | .value (.float bits) => some bits.val
  | .value (.duration millis) => some millis.val
  | _ => none

private def utf8 (text : String) : List UInt8 := text.toUTF8.toList

/-- Witnesses, as Rust's `IntLiteral`, `FloatLiteral` and `DurationLiteral`
read them. -/
theorem number_witnesses :
    (readInt (utf8 "007")).raw? = some 7 ∧
    (readInt (utf8 "9223372036854775807")).raw? = some 9223372036854775807 ∧
    readInt (utf8 "9223372036854775808") = .outOfRange .intLiteral ∧
    (readInt (utf8 "0o777")).raw? = some 511 ∧
    readInt (utf8 "0o1000000000000000000000") = .outOfRange .intLiteral ∧
    readInt (utf8 "0o") = .malformed ∧ readInt (utf8 "0o8") = .malformed ∧
    (readInt (utf8 "4KiB")).raw? = some 4096 ∧ (readInt (utf8 "64MB")).raw? = some 64000000 ∧
    (readInt (utf8 "8589934591GiB")).raw? = some 9223372035781033984 ∧
    readInt (utf8 "8589934592GiB") = .outOfRange .sizeLiteral ∧
    (readDuration (utf8 "1500ms")).raw? = some 1500 ∧ (readDuration (utf8 "2m")).raw? = some 120000 ∧
    (readDuration (utf8 "5124095576030h")).raw? = some 18446744073708000000 ∧
    readDuration (utf8 "5124095576031h") = .outOfRange .durationLiteral ∧
    (readFloat (utf8 "0.1")).raw? = some 4591870180066957722 ∧
    readFloat (utf8 "1e") = .malformed := by
  decide +kernel

/-! ## Width specs -/

/-- How a width spec pads (`FormatSpecKind`). -/
inductive WidthAlign where
  /-- `>N`: spaces before. -/
  | right
  /-- `<N`: spaces after. -/
  | left
  /-- `0N`: zeros before. -/
  | zero
  deriving DecidableEq, Repr

/-- A width spec (`FormatSpec`). -/
structure WidthSpec where
  align : WidthAlign
  width : Nat
  deriving DecidableEq, Repr

/-- One more than the widest width (`MAX_FORMAT_WIDTH`): the AST arena packs
a width spec into one `u32`, two bits of it for the alignment. -/
def widthLimit : Nat := 2 ^ 30

/-- Reads the text after an f-string part's `:` (`parse_format_spec`): `>`,
`<` or `0`, then ASCII digits for a width from 1 to below `widthLimit`.
`none` is `parse.fmt-spec`. -/
def parseWidthSpec (text : List UInt8) : Option WidthSpec :=
  let split : Option (WidthAlign × List UInt8) := match text with
    | 0x3E :: digits => some (.right, digits)
    | 0x3C :: digits => some (.left, digits)
    | 0x30 :: digits => some (.zero, digits)
    | _ => none
  split.bind fun (align, digits) =>
    (digitsIn 10 digits).bind fun width =>
      if 0 < width ∧ width < widthLimit then some { align, width } else none

/-- `text` without the Unicode whitespace at its end (`str::trim_end`). Text
that is not UTF-8 is kept. -/
def trimEnd (text : List UInt8) : List UInt8 :=
  match String.fromUTF8? ⟨text.toArray⟩ with
  | some decoded =>
    utf8 (String.ofList (decoded.toList.reverse.dropWhile isUnicodeWhitespace).reverse)
  | none => text

/-- The offset of the first `:` token outside brackets. `(`, `[`, `{` and
`${` open a bracket, and `)`, `]` and `}` close one. -/
def topLevelColon (tokens : List RawToken) : Option Nat :=
  let rec go (depth : Nat) : List RawToken → Option Nat
    | [] => none
    | token :: rest =>
      match token.tag with
      | .lParen | .lBracket | .lBrace | .dollarLBrace => go (depth + 1) rest
      | .rParen | .rBracket | .rBrace => go (depth - 1) rest
      | .colon => if depth == 0 then some token.start else go depth rest
      | _ => go depth rest
  go 0 tokens

/-- What follows the expression of an f-string part. -/
inductive WidthSplit where
  /-- The expression runs to the end of the body. -/
  | noSpec
  /-- The `:` at this offset of the body starts a width spec; `none` when
  the spec is invalid (`parse.fmt-spec`). -/
  | spec (colon : Nat) (spec : Option WidthSpec)
  deriving DecidableEq, Repr

/-- The width spec of the f-string part whose body is `[start, stop)` of `s`
(`parse_fmt_interpolation_for`); `none` when lexing the body is refused. -/
def splitWidthSpec (s : Source) (start stop : Nat) : Option WidthSplit :=
  let body := s.extract start stop
  let lexed := lex body
  if lexed.refused then none
  else
    match topLevelColon lexed.tokens.toList with
    | none => some .noSpec
    | some colon =>
      some (.spec colon (parseWidthSpec (trimEnd (body.extract (colon + 1) body.size).toList)))

/-- The width spec of each part of the terminated f-string token at `start`,
with the offset of the part's body. -/
def widthSpecs (s : Source) (start : Nat) : Scan (List (Nat × Option WidthSplit)) := do
  match ← scanQuoted s maxNestingDepth start true with
  | some (.terminated literal) =>
    if literal.form.kind == .fmt || literal.form.kind == .pathFmt then
      let (parts, _) ← fmtParts s start literal literal.form.raw
      pure (parts.filterMap fun
        | .inr (bodyStart, bodyStop) => some (bodyStart, splitWidthSpec s bodyStart bodyStop)
        | .inl _ => none)
    else pure []
  | _ => pure []

/-- Witnesses, as Rust's `parse_format_spec` reads them. -/
theorem width_spec_witnesses :
    parseWidthSpec (utf8 ">4") = some ⟨.right, 4⟩ ∧
    parseWidthSpec (utf8 "<007") = some ⟨.left, 7⟩ ∧
    parseWidthSpec (utf8 "05") = some ⟨.zero, 5⟩ ∧
    parseWidthSpec (utf8 "0") = none ∧ parseWidthSpec (utf8 "00") = none ∧
    parseWidthSpec (utf8 ">0") = none ∧ parseWidthSpec (utf8 " >4") = none ∧
    parseWidthSpec (utf8 "^4") = none ∧ parseWidthSpec (utf8 ">+4") = none ∧
    parseWidthSpec (utf8 ">1073741823") = some ⟨.right, 1073741823⟩ ∧
    parseWidthSpec (utf8 "<1073741824") = none ∧
    parseWidthSpec (utf8 ">18446744073709551615") = none ∧
    trimEnd (utf8 ">4 \t　") = utf8 ">4" := by
  decide +kernel

end Xsh.Syntax.Grammar
