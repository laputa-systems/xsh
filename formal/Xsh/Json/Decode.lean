import Xsh.Json.Number
import Xsh.Json.Limits

/-!
SPEC 14, `json.decode` and `json.read`: from one UTF-8 text to one JSON value
(RFC 8259), or the `CodecError` variant it fails with.

* Whitespace is space, tab, line feed and carriage return. The text is
  exactly one value with optional whitespace around it; anything after it is
  `Syntax`.
* Strings: a raw control character (below U+0020) is `Syntax`; escapes are
  `\" \\ \/ \b \f \n \r \t` and `\uXXXX`, where a high surrogate must be
  followed by an escaped low surrogate and a lone surrogate is `Syntax`.
* Numbers follow `Xsh.Json.Number`: `Int` or finite `Float`, or `Overflow`.
* Objects decode to string-keyed maps. A key that repeats an earlier key of
  the same object is `DuplicateKey`, reported once that pair's value and the
  separator after it have been read; an error inside the value, or a missing
  separator, comes first.
* Limits (`Xsh.Json.Limits`): the text, each string, nesting, the entries of
  one container and the events of the value; any excess is `Limit`.

Decoding is all or nothing: a failure yields no value.
-/

namespace Xsh.Json.Decode

open Xsh.Json.Path
open Xsh.Json.Number

/-- The `CodecError` variant a decode fails with. -/
inductive Failure where
  | syntax
  | overflow
  | duplicateKey (key : String)
  | limit (bound : Xsh.Json.Limits.Exceeded)
  deriving DecidableEq, Repr

def isWhitespace (char : Char) : Bool :=
  char = ' ' ∨ char = '\t' ∨ char = '\n' ∨ char = '\r'

def skipWhitespace (input : List Char) : List Char := input.dropWhile isWhitespace

def hexValue? (char : Char) : Option Nat :=
  if '0' ≤ char ∧ char ≤ '9' then some (char.toNat - '0'.toNat)
  else if 'a' ≤ char ∧ char ≤ 'f' then some (char.toNat - 'a'.toNat + 10)
  else if 'A' ≤ char ∧ char ≤ 'F' then some (char.toNat - 'A'.toNat + 10)
  else none

def hex4? (a b c d : Char) : Option Nat := do
  return (← hexValue? a) * 4096 + (← hexValue? b) * 256 + (← hexValue? c) * 16 + (← hexValue? d)

def isHighSurrogate (code : Nat) : Bool := 0xD800 ≤ code ∧ code < 0xDC00
def isLowSurrogate (code : Nat) : Bool := 0xDC00 ≤ code ∧ code < 0xE000

/-- The character of a simple escape such as `\n`. -/
def simpleEscape? : Char → Option Char
  | '"' => some '"'
  | '\\' => some '\\'
  | '/' => some '/'
  | 'b' => some (Char.ofNat 8)
  | 'f' => some (Char.ofNat 12)
  | 'n' => some '\n'
  | 'r' => some '\r'
  | 't' => some '\t'
  | _ => none

/-- Read a string body after its opening quote, up to and past the closing
quote. `seen` holds the characters read so far, last first. -/
def scanString : List Char → List Char → Except Failure (String × List Char)
  | seen, '"' :: rest => .ok (String.ofList seen.reverse, rest)
  | seen, '\\' :: 'u' :: a :: b :: c :: d :: rest =>
      match hex4? a b c d with
      | none => .error .syntax
      | some code =>
          if isLowSurrogate code then .error .syntax
          else if isHighSurrogate code then
            match rest with
            | '\\' :: 'u' :: e :: f :: g :: h :: after =>
                match hex4? e f g h with
                | some low =>
                    if isLowSurrogate low then
                      scanString (Char.ofNat (0x10000 + (code - 0xD800) * 1024 + (low - 0xDC00)) :: seen) after
                    else .error .syntax
                | none => .error .syntax
            | _ => .error .syntax
          else scanString (Char.ofNat code :: seen) rest
  | seen, '\\' :: escape :: rest =>
      match simpleEscape? escape with
      | some char => scanString (char :: seen) rest
      | none => .error .syntax
  | seen, char :: rest =>
      if char.toNat < 32 then .error .syntax else scanString (char :: seen) rest
  | _, [] => .error .syntax

def scalarString (input : List Char) : Except Failure (String × List Char) := do
  let (text, rest) ← scanString [] input
  if Xsh.Json.Limits.scalarBytes < Xsh.Json.Limits.scalarSize text then
    throw (.limit .scalar)
  return (text, rest)

def numberFailure : Xsh.Json.Number.Failure → Failure
  | .syntax => .syntax
  | .overflow => .overflow

def decodedValue : Decoded → Value
  | .int value => .integer value
  | .float bits => .float bits

/-- Read a literal word such as `true` from the front. -/
def literal? : List Char → List Char → Option (List Char)
  | [], rest => some rest
  | expected :: more, char :: rest => if expected = char then literal? more rest else none
  | _ :: _, [] => none

mutual
/-- Read one value from the front of `input` (whitespace already skipped).
`depth` counts the containers open around it; `fuel` bounds the work and
is always enough for the text. -/
def parseValue : Nat → Nat → List Char → Except Failure (Value × List Char)
  | 0, _, _ => .error .syntax
  | fuel + 1, depth, input =>
      match input with
      | '"' :: rest => do
          let (text, rest) ← scalarString rest
          return (.string text, rest)
      | '[' :: rest =>
          if Xsh.Json.Limits.nesting ≤ depth then .error (.limit .nesting)
          else match skipWhitespace rest with
            | ']' :: after => .ok (.array [], after)
            | body => do
                let (items, after) ← parseItems fuel (depth + 1) [] body
                return (.array items, after)
      | '{' :: rest =>
          if Xsh.Json.Limits.nesting ≤ depth then .error (.limit .nesting)
          else match skipWhitespace rest with
            | '}' :: after => .ok (.map [], after)
            | body => do
                let (fields, after) ← parseFields fuel (depth + 1) [] body
                return (.map fields, after)
      | char :: _ =>
          if char = '-' ∨ char.isDigit then
            match scanNumber input with
            | .error failure => .error (numberFailure failure)
            | .ok (token, rest) =>
                match decodeToken token with
                | .error failure => .error (numberFailure failure)
                | .ok decoded => .ok (decodedValue decoded, rest)
          else match literal? "null".toList input with
            | some rest => .ok (.null, rest)
            | none => match literal? "true".toList input with
              | some rest => .ok (.boolean true, rest)
              | none => match literal? "false".toList input with
                | some rest => .ok (.boolean false, rest)
                | none => .error .syntax
      | [] => .error .syntax

/-- Read array items after `[` until the closing `]`. `items` holds the
items read so far, last first. -/
def parseItems : Nat → Nat → List Value → List Char → Except Failure (List Value × List Char)
  | 0, _, _, _ => .error .syntax
  | fuel + 1, depth, items, input => do
      if Xsh.Json.Limits.entries ≤ items.length then throw (.limit .entries)
      let (item, rest) ← parseValue fuel depth input
      match skipWhitespace rest with
      | ',' :: after => parseItems fuel depth (item :: items) (skipWhitespace after)
      | ']' :: after => return ((item :: items).reverse, after)
      | _ => throw .syntax

/-- Read object fields after `{` until the closing `}`. `fields` holds the
fields read so far, last first. -/
def parseFields : Nat → Nat → List (String × Value) → List Char →
    Except Failure (List (String × Value) × List Char)
  | 0, _, _, _ => .error .syntax
  | fuel + 1, depth, fields, input => do
      if Xsh.Json.Limits.entries ≤ fields.length then throw (.limit .entries)
      let (key, rest) ← match input with
        | '"' :: rest => scalarString rest
        | _ => throw .syntax
      let rest ← match skipWhitespace rest with
        | ':' :: after => pure (skipWhitespace after)
        | _ => throw .syntax
      let (item, rest) ← parseValue fuel depth rest
      let separator := skipWhitespace rest
      let more ← match separator with
        | ',' :: _ => pure true
        | '}' :: _ => pure false
        | _ => throw .syntax
      if fields.any (·.1 == key) then throw (.duplicateKey key)
      match more, separator with
      | true, _ :: after => parseFields fuel depth ((key, item) :: fields) (skipWhitespace after)
      | _, _ :: after => return (((key, item) :: fields).reverse, after)
      | _, [] => throw .syntax
end

/-- Decode one whole text. -/
def decode (text : String) : Except Failure Value := do
  if Xsh.Json.Limits.inputBytes < text.utf8ByteSize then throw (.limit .input)
  let input := text.toList
  let (value, rest) ← parseValue (2 * input.length + 2) 0 (skipWhitespace input)
  unless (skipWhitespace rest).isEmpty do throw .syntax
  if Xsh.Json.Limits.events < Xsh.Json.Limits.valueEvents value then throw (.limit .events)
  return value

/-- `decode` on a list of characters, for statements about concrete texts. -/
def decodeChars (input : List Char) : Except Failure Value := do
  let (value, rest) ← parseValue (2 * input.length + 2) 0 (skipWhitespace input)
  unless (skipWhitespace rest).isEmpty do throw .syntax
  if Xsh.Json.Limits.events < Xsh.Json.Limits.valueEvents value then throw (.limit .events)
  return value

/-- `n` opening brackets and `n` closing ones. -/
def nestedArrays (n : Nat) : List Char :=
  List.replicate n '[' ++ List.replicate n ']'

/-- The 129th open container is a `Limit` failure, whatever follows. -/
theorem container_past_the_nesting_bound_is_a_limit (fuel : Nat) (rest : List Char) :
    parseValue (fuel + 1) Xsh.Json.Limits.nesting ('[' :: rest) = .error (.limit .nesting) ∧
      parseValue (fuel + 1) Xsh.Json.Limits.nesting ('{' :: rest) = .error (.limit .nesting) := by
  simp [parseValue]

/-- A raw control character inside a string is a syntax error. -/
theorem raw_control_character_is_syntax (seen rest : List Char) (char : Char)
    (control : char.toNat < 32) (notQuote : char ≠ '"') (notBackslash : char ≠ '\\') :
    scanString seen (char :: rest) = .error .syntax := by
  cases rest <;> simp [scanString, control, notBackslash]

/-- A low surrogate with no high surrogate before it is a syntax error. -/
theorem lone_low_surrogate_is_syntax (seen rest : List Char) (a b c d : Char) (code : Nat)
    (read : hex4? a b c d = some code) (low : isLowSurrogate code = true) :
    scanString seen ('\\' :: 'u' :: a :: b :: c :: d :: rest) = .error .syntax := by
  simp [scanString, read, low]

/-- A high surrogate must be followed by an escaped low surrogate. -/
theorem high_surrogate_needs_a_pair (seen rest : List Char) (a b c d : Char) (code : Nat)
    (read : hex4? a b c d = some code) (high : isHighSurrogate code = true)
    (unpaired : ∀ e f g h after, rest ≠ '\\' :: 'u' :: e :: f :: g :: h :: after) :
    scanString seen ('\\' :: 'u' :: a :: b :: c :: d :: rest) = .error .syntax := by
  have notLow : isLowSurrogate code = false := by
    simp [isHighSurrogate, isLowSurrogate] at high ⊢; omega
  simp only [scanString, read, notLow, high]
  split
  · rfl
  · split
    · rfl
    · contradiction

/-- A failed decode yields no value: the result is all or nothing. -/
theorem failure_yields_no_value (text : String) (failure : Failure)
    (failed : decode text = .error failure) : (decode text).toOption = none := by
  simp [failed, Except.toOption]

end Xsh.Json.Decode
