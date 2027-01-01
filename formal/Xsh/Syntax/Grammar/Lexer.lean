import Xsh.Syntax.Grammar.Basic

/-!
# The lexer

This module defines how XSH source text becomes tokens: `lex` reads the bytes
of a source file and gives its tokens with their byte spans, the offsets of
its `\` line continuations and its lexical diagnostics, and `grammarTokens`
turns those tokens into the stream that the grammar reads (`Tok`).

These definitions are the rule. The Rust lexer (`src/syntax/lexer.rs`), the
quoted-literal scanner (`src/syntax/literal.rs`) and the token-stream
adjustments (`grammar_tokens` in `src/syntax/grammar.rs`) implement them by
hand. Two checks keep the two in step:

- The lexer corpus (`formal/scripts/LexerCorpus.lean`) records what the Rust
  lexer gives for every `.xsh` file of the repository, for mutated copies of
  them, for every pair of representative tokens and for hand-written edge
  cases, and fails when `lex` or `lexGrammarTokens` gives something else.
- `lexerRustDigest` records the BLAKE3 digest of that Rust text. The Cargo
  test `lean_lexer_names_the_current_rust_lexer` fails when the text changes,
  so CI, which has no Lean, makes a change to the Rust revisit this module and
  rerun the corpus.

## Preparation checkpoints

The Rust runner can poll for process cancellation between completed lexical
steps and within long runs of whitespace and comments. A poll either ends
preparation without a lexer result or returns without changing the offset,
tokens, continuations or diagnostics. The byte windows do not split tokens
or their interpolations. An offset inside trivia is not a token boundary, and
polling does not slice the source there. `lexLoop` describes only the completed
lexical result, so it has no checkpoint or window state.

## Termination

Finding where an interpolation ends lexes the code inside it, and a string in
that code has interpolations of its own. Each such scan uses one level of
`rem`, which starts at `maxNestingDepth`; a scan asked for with no level left
is refused, and a refused scan refuses the whole source (`Lexed.refused`).
Inside one level, every loop takes `fuel`, which starts above the number of
bytes, and each step reads a later byte, so a loop never runs out of fuel
before it runs out of bytes.
-/

namespace Xsh.Syntax.Grammar

/-- The BLAKE3 digest of the Rust lexer text that implements this module. -/
def lexerRustDigest : String :=
  "3ea339cab26aab1683d391b216e4cad48cbc59060c7699bb9b9b0cf5191a8871"

/-- How many interpolation scans may be open at once (`MAX_NESTING_DEPTH`). -/
def maxNestingDepth : Nat := 128

/-! ## Bytes -/

abbrev Source := ByteArray

def byte (c : Char) : UInt8 := c.toNat.toUInt8

def at? (s : Source) (i : Nat) : Option UInt8 := s[i]?

def isByte (s : Source) (i : Nat) (c : Char) : Bool := at? s i == some (byte c)

/-- `s` holds the bytes of `text` at `i`. -/
private def startsAt (s : Source) (i : Nat) (text : String) : Bool :=
  (List.range text.utf8ByteSize).all fun k => at? s (i + k) == text.toUTF8[k]?

private def isDigit (b : UInt8) : Bool := byte '0' ≤ b && b ≤ byte '9'
private def isOctalDigit (b : UInt8) : Bool := byte '0' ≤ b && b ≤ byte '7'
private def isAlpha (b : UInt8) : Bool :=
  (byte 'a' ≤ b && b ≤ byte 'z') || (byte 'A' ≤ b && b ≤ byte 'Z')
private def isAlphanumeric (b : UInt8) : Bool := isAlpha b || isDigit b
def isHexDigit (b : UInt8) : Bool :=
  isDigit b || (byte 'a' ≤ b && b ≤ byte 'f') || (byte 'A' ≤ b && b ≤ byte 'F')

/-- An identifier starts with an ASCII letter or `_`. -/
def isIdentStart (b : UInt8) : Bool := isAlpha b || b == byte '_'

/-- An identifier goes on with ASCII letters, digits and `_`. -/
def isIdentContinue (b : UInt8) : Bool := isAlphanumeric b || b == byte '_'

def hexValue (b : UInt8) : Nat :=
  if isDigit b then (b - byte '0').toNat
  else if byte 'a' ≤ b && b ≤ byte 'f' then (b - byte 'a').toNat + 10
  else (b - byte 'A').toNat + 10

/-- The offset of the first byte at or after `i` that `p` rejects. -/
def skipWhile (s : Source) (p : UInt8 → Bool) (i : Nat) : Nat :=
  if h : i < s.size then
    if p s[i] then skipWhile s p (i + 1) else i
  else i
termination_by s.size - i

/-- The length of the UTF-8 character whose first byte is `b`. -/
def utf8Length (b : UInt8) : Nat :=
  if b < 0x80 then 1 else if b < 0xE0 then 2 else if b < 0xF0 then 3 else 4

/-! ## Vocabulary -/

/-- The kinds of quoted literal (`QuotedLiteralKind`). -/
inductive QuotedKind where
  | str
  | bytes
  | regex
  | path
  | glob
  | env
  | fmt
  | pathFmt
  deriving DecidableEq, Repr, Inhabited

/-- A quoted literal form, selected by the bytes before its opening quote
(`QuotedLiteralForm`). -/
structure QuotedForm where
  quotePrefix : String
  kind : QuotedKind
  /-- Escapes are not decoded. -/
  raw : Bool
  token : TokenTag
  deriving DecidableEq, Repr, Inhabited

/-- Every quoted literal prefix, longest first so the first match wins
(`QUOTED_LITERALS`). An environment string is raw because a valid name never
needs an escape. -/
def quotedLiterals : List QuotedForm := [
  { quotePrefix := "rx", kind := .regex, raw := true, token := .regex },
  { quotePrefix := "fp", kind := .pathFmt, raw := false, token := .pathFmtString },
  { quotePrefix := "b", kind := .bytes, raw := false, token := .bytes },
  { quotePrefix := "p", kind := .path, raw := false, token := .pathString },
  { quotePrefix := "g", kind := .glob, raw := false, token := .globString },
  { quotePrefix := "e", kind := .env, raw := true, token := .envString },
  { quotePrefix := "f", kind := .fmt, raw := false, token := .fmtString },
  { quotePrefix := "r", kind := .str, raw := true, token := .string },
  { quotePrefix := "", kind := .str, raw := false, token := .string }]

/-- The quoted literal form whose prefix and opening quote start at `i`
(`quoted_literal_at`). -/
def quotedLiteralAt (s : Source) (i : Nat) : Option QuotedForm :=
  quotedLiterals.find? fun form =>
    startsAt s i form.quotePrefix && isByte s (i + form.quotePrefix.utf8ByteSize) '"'

/-- Duration suffixes, longest first (`DURATION_SUFFIXES`). -/
def durationSuffixes : List String := ["ms", "s", "m", "h"]

/-- Size suffixes, in the order they are tried (`SIZE_SUFFIXES`). -/
def sizeSuffixes : List String := ["KiB", "MiB", "GiB", "KB", "MB", "GB"]

/-- The duration suffix right after an integer's digits (`duration_suffix_at`). -/
def durationSuffixAt (s : Source) (i : Nat) : Option String :=
  durationSuffixes.find? (startsAt s i)

/-- The size suffix right after an integer's digits; one that runs on into
more name characters is not a suffix: `1KBps` is not a size
(`size_suffix_at`). -/
def sizeSuffixAt (s : Source) (i : Nat) : Option String :=
  sizeSuffixes.find? fun suffix =>
    startsAt s i suffix &&
      !((at? s (i + suffix.utf8ByteSize)).map isIdentContinue).getD false

/-! ## Results -/

/-- A lexical diagnostic code. -/
inductive LexCode where
  | unexpectedCharacter
  | invalidOctal
  | invalidFloat
  | unterminatedFmtString
  | unterminatedPathFmtString
  | unterminatedString
  | unterminatedBytes
  | invalidEscape
  | invalidBytesEscape
  | invalidString
  deriving DecidableEq, Repr, Inhabited

/-- The code as diagnostics print it. -/
def LexCode.name : LexCode → String
  | .unexpectedCharacter => "lex.unexpected-character"
  | .invalidOctal => "lex.invalid-octal"
  | .invalidFloat => "lex.invalid-float"
  | .unterminatedFmtString => "lex.unterminated-fmt-string"
  | .unterminatedPathFmtString => "lex.unterminated-path-fmt-string"
  | .unterminatedString => "lex.unterminated-string"
  | .unterminatedBytes => "lex.unterminated-bytes"
  | .invalidEscape => "lex.invalid-escape"
  | .invalidBytesEscape => "lex.invalid-bytes-escape"
  | .invalidString => "lex.invalid-string"

/-- A diagnostic with the byte span of its primary label. -/
structure LexDiagnostic where
  code : LexCode
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- A token with its byte span. -/
structure RawToken where
  tag : TokenTag
  keyword : Option Keyword
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- What lexing one token gives: where the next token starts, the token if
there is one, its diagnostics, and the offset of a `\` line continuation. -/
structure Step where
  next : Nat
  produced : Option RawToken := none
  diagnostics : List LexDiagnostic := []
  continuation : Option Nat := none
  deriving Inhabited

/-- An interpolation scan past the nesting limit, which refuses the source. -/
structure Refused where
  deriving Inhabited

abbrev Scan := Except Refused

/-- A quoted literal that a scan found closed (`QuotedLiteral`). -/
structure QuotedLiteral where
  form : QuotedForm
  delimiterLength : Nat
  contentStart : Nat
  contentEnd : Nat
  stop : Nat
  deriving Inhabited

inductive QuotedScan where
  | terminated (literal : QuotedLiteral)
  /-- The literal runs to `stop` without its closing quote. -/
  | unterminated (stop : Nat)
  deriving Inhabited

/-- How the code after an f-string `{` ends (`InterpolationEnd`). -/
inductive InterpolationEnd where
  /-- The offset of the closing `}`. -/
  | close (offset : Nat)
  /-- A `#` comment starts here before the closing `}`. -/
  | comment (offset : Nat)
  | unclosed
  deriving Inhabited

private def diag (code : LexCode) (start stop : Nat) : LexDiagnostic :=
  { code, start, stop }

private def tokenStep (tag : TokenTag) (start stop : Nat) : Step :=
  { next := stop, produced := some { tag, keyword := none, start, stop } }

/-- `f"..."` and `fp"..."` interpolate `{expr}`. -/
private def QuotedForm.fmtInterpolates (form : QuotedForm) : Bool :=
  !form.raw && (form.kind == .fmt || form.kind == .pathFmt)

/-- A quoted command word interpolates `${expr}`. -/
private def QuotedForm.commandInterpolates (form : QuotedForm) : Bool :=
  !form.raw && form.kind == .str

/-- The offset just past the escape whose backslash is at `i`; `\u{HEX}` is
one unit, so its braces never read as an interpolation (`escape_end`). -/
def escapeEnd (s : Source) (i : Nat) : Nat :=
  if isByte s (i + 1) 'u' && isByte s (i + 2) '{' then
    let close := skipWhile s isHexDigit (i + 3)
    if isByte s close '}' then close + 1 else close
  else if isByte s (i + 1) '\r' && isByte s (i + 2) '\n' then i + 3
  else min (i + 2) s.size

/-- An escape in a decoded literal, at `start`, just after its backslash: the
offset after it, the bytes it stands for and its diagnostics
(`decode_escape`). -/
private def decodeEscape (s : Source) (bytes : Bool) (escapeStart : Nat) :
    Nat × List UInt8 × List LexDiagnostic :=
  let invalid (stop : Nat) := diag .invalidEscape escapeStart (max stop (escapeStart + 1))
  let i := escapeStart + 1
  match at? s i with
  | none => (i, [], [invalid i])
  | some b =>
    let i := i + 1
    if b == byte '\\' then (i, [byte '\\'], [])
    else if b == byte '"' then (i, [byte '"'], [])
    else if b == byte '$' && !bytes then (i, [byte '$'], [])
    else if b == byte 'n' then (i, [10], [])
    else if b == byte 'r' then (i, [13], [])
    else if b == byte 't' then (i, [9], [])
    else if b == byte '0' then (i, [0], [])
    else if b == byte 'x' then
      match at? s i, at? s (i + 1) with
      | some high, some low =>
        if isHexDigit high && isHexDigit low then
          (i + 2, [(hexValue high * 16 + hexValue low).toUInt8], [])
        else (i, [], [invalid i])
      | _, _ => (i, [], [invalid i])
    else if b == byte 'u' && !bytes && isByte s i '{' then
      let digitsStart := i + 1
      let digitsEnd := skipWhile s isHexDigit digitsStart
      if isByte s digitsEnd '}' then
        let value := ((s.extract digitsStart digitsEnd).toList.foldl
          (fun acc d => acc * 16 + hexValue d) 0)
        if digitsEnd > digitsStart && value.isValidChar then
          (digitsEnd + 1, (String.singleton (Char.ofNat value)).toUTF8.toList, [])
        else (digitsEnd + 1, [], [invalid (digitsEnd + 1)])
      else (digitsEnd, [], [invalid digitsEnd])
    else if b == byte 'u' && bytes then
      (i, [], [diag .invalidBytesEscape escapeStart i])
    else if b == byte '\r' && isByte s i '\n' then (i + 1, [], [invalid (i + 1)])
    else (i, [], [invalid i])

private def isFixed (s : Source) (start next : Nat) (text : String) : Bool :=
  next == start + text.utf8ByteSize && startsAt s start text

/-- The tag of a non-raw-quoted literal's token. -/
private def stringTag : QuotedKind → TokenTag
  | .str => .string
  | .bytes => .bytes
  | .regex => .regex
  | .path => .pathString
  | .glob => .globString
  | .env => .envString
  | .fmt => .fmtString
  | .pathFmt => .pathFmtString

/-- Lexes the number at `start` (`lex_number`): `0o` octal, or decimal digits
with an optional fraction (`.` and a digit) and exponent, which make a float,
or else an optional duration or size suffix. -/
private def lexNumber (s : Source) (start : Nat) : Step :=
  if isByte s start '0' && isByte s (start + 1) 'o' then
    let digitsStart := start + 2
    let digitsEnd := skipWhile s isOctalDigit digitsStart
    let (stop, found) :=
      if (at? s digitsEnd).map isIdentContinue |>.getD false then
        let stop := skipWhile s isIdentContinue (digitsEnd + 1)
        (stop, [diag .invalidOctal start stop])
      else (digitsEnd, [])
    let found := if stop == digitsStart then found ++ [diag .invalidOctal start stop] else found
    { tokenStep .int start stop with diagnostics := found }
  else
    let digitsEnd := skipWhile s isDigit start
    let (afterFraction, fraction) :=
      if isByte s digitsEnd '.' && ((at? s (digitsEnd + 1)).map isDigit).getD false then
        (skipWhile s isDigit (digitsEnd + 1), true)
      else (digitsEnd, false)
    if isByte s afterFraction 'e' || isByte s afterFraction 'E' then
      let signEnd := if isByte s (afterFraction + 1) '+' || isByte s (afterFraction + 1) '-'
        then afterFraction + 2 else afterFraction + 1
      let stop := skipWhile s isDigit signEnd
      let found := if stop == signEnd then [diag .invalidFloat start stop] else []
      { tokenStep .float start stop with diagnostics := found }
    else if fraction then tokenStep .float start afterFraction
    else match durationSuffixAt s digitsEnd with
      | some suffix => tokenStep .duration start (digitsEnd + suffix.utf8ByteSize)
      | none =>
        -- A size literal is an integer literal spelled with a unit.
        let stop := match sizeSuffixAt s digitsEnd with
          | some suffix => digitsEnd + suffix.utf8ByteSize
          | none => digitsEnd
        tokenStep .int start stop

/-- The end of a `'text'` that closes on its line (`report_single_quoted_text`). -/
private def singleQuotedEnd (s : Source) (start : Nat) : Option Nat :=
  let close := skipWhile s (fun b => b != byte '\'' && b != 10) (start + 1)
  if isByte s close '\'' then some (close + 1) else none

/-- The end of a `$(...)` whose parentheses close on its line
(`report_command_substitution`), scanning from its `(` at `i`. -/
private def commandSubstitutionEnd (s : Source) (i depth : Nat) : Nat → Option Nat
  | 0 => none
  | fuel + 1 =>
    match at? s i with
    | none => none
    | some b =>
      if b == byte '(' then commandSubstitutionEnd s (i + 1) (depth + 1) fuel
      else if b == byte ')' then
        if depth - 1 == 0 then some (i + 1) else commandSubstitutionEnd s (i + 1) (depth - 1) fuel
      else if b == 10 then none
      else commandSubstitutionEnd s (i + 1) depth fuel

/-! ## The scanners -/

mutual

/-- Scans the quoted literal that starts at `start`, prefix included
(`scan_quoted_literal`). A single-quoted literal stops at a line break when
`stopOnNewline` holds. -/
def scanQuoted (s : Source) (rem : Nat) (start : Nat) (stopOnNewline : Bool) :
    Scan (Option QuotedScan) :=
  match quotedLiteralAt s start with
  | none => pure none
  | some form =>
    let quote := start + form.quotePrefix.utf8ByteSize
    let delimiterLength := if startsAt s quote "\"\"\"" then 3 else 1
    let contentStart := quote + delimiterLength
    some <$> scanQuotedLoop s rem form delimiterLength contentStart stopOnNewline contentStart
      (s.size + 1)
termination_by (rem, 1, 0)

def scanQuotedLoop (s : Source) (rem : Nat) (form : QuotedForm) (delimiterLength contentStart : Nat)
    (stopOnNewline : Bool) (i : Nat) (fuel : Nat) : Scan QuotedScan :=
  match fuel with
  | 0 => pure (.unterminated i)
  | fuel + 1 =>
    match at? s i with
    | none => pure (.unterminated i)
    | some b =>
      let closed (stop : Nat) : QuotedScan :=
        .terminated { form, delimiterLength, contentStart, contentEnd := i, stop }
      if delimiterLength == 3 && startsAt s i "\"\"\"" then pure (closed (i + 3))
      else if delimiterLength == 1 && b == byte '"' then pure (closed (i + 1))
      else if form.fmtInterpolates && (b == byte '{' || b == byte '}') then
        if at? s (i + 1) == some b then
          scanQuotedLoop s rem form delimiterLength contentStart stopOnNewline (i + 2) fuel
        else if b == byte '{' then
          match rem with
          | 0 => throw {}
          | rem' + 1 => do
            let next := match ← interpolationEndLoop s rem' (i + 1) 0 (s.size + 1) with
              | .close close => close + 1
              | _ => i + 1
            scanQuotedLoop s (rem' + 1) form delimiterLength contentStart stopOnNewline next fuel
        else scanQuotedLoop s rem form delimiterLength contentStart stopOnNewline (i + 1) fuel
      else if form.commandInterpolates && b == byte '$' && isByte s (i + 1) '{' then
        match rem with
        | 0 => throw {}
        | rem' + 1 => do
          let next := match ← interpolationCloseLoop s rem' (i + 2) 0 (s.size + 1) with
            | some close => close + 1
            | none => i + 2
          scanQuotedLoop s (rem' + 1) form delimiterLength contentStart stopOnNewline next fuel
      else if stopOnNewline && delimiterLength == 1 && (b == 10 || b == 13) then
        pure (.unterminated i)
      else if b == byte '\\' && !form.raw then
        scanQuotedLoop s rem form delimiterLength contentStart stopOnNewline (escapeEnd s i) fuel
      else scanQuotedLoop s rem form delimiterLength contentStart stopOnNewline (i + 1) fuel
termination_by (rem, 0, fuel)

/-- The `}` that closes the command-word interpolation whose code starts at
`i`, just after its `${`, found by brackets alone (`interpolation_close`).
One scan level is already taken for it. -/
def interpolationCloseLoop (s : Source) (rem : Nat) (i depth : Nat) (fuel : Nat) :
    Scan (Option Nat) :=
  match fuel with
  | 0 => pure none
  | fuel + 1 =>
    match at? s i with
    | none => pure none
    | some b =>
      if (quotedLiteralAt s i).isSome then do
        -- A string inside is skipped whole, without reading its
        -- interpolations as brackets (`skip_string_in_expr`).
        match ← scanQuoted s rem i false with
        | some (.terminated literal) => interpolationCloseLoop s rem literal.stop depth fuel
        | _ => pure none
      else if b == byte '#' then
        interpolationCloseLoop s rem (skipWhile s (fun b => b != 10 && b != 13) i) depth fuel
      else if b == byte '(' || b == byte '[' || b == byte '{' then
        interpolationCloseLoop s rem (i + 1) (depth + 1) fuel
      else if b == byte ')' || b == byte ']' then
        interpolationCloseLoop s rem (i + 1) (depth - 1) fuel
      else if b == byte '}' then
        if depth == 0 then pure (some i)
        else interpolationCloseLoop s rem (i + 1) (depth - 1) fuel
      else interpolationCloseLoop s rem (i + 1) depth fuel
termination_by (rem, 3, fuel)

/-- The end of the f-string interpolation whose code starts at `i`, just
after its `{`, found by lexing tokens: the closing `}` is the first one
outside every bracket, string and nested f-string, so the expression parser
and this boundary agree (`interpolation_end`). One scan level is already
taken for it. -/
def interpolationEndLoop (s : Source) (rem : Nat) (i depth : Nat) (fuel : Nat) :
    Scan InterpolationEnd :=
  match fuel with
  | 0 => pure .unclosed
  | fuel + 1 =>
    let tokenStart := skipWhile s (fun b => b == byte ' ' || b == byte '\t') i
    match at? s tokenStart with
    | none => pure .unclosed
    | some b =>
      if b == byte '#' then pure (.comment tokenStart)
      else do
        let step ← lexToken s rem tokenStart
        let next := if step.next == tokenStart then tokenStart + 1 else step.next
        let fixed := isFixed s tokenStart next
        if fixed "(" || fixed "[" || fixed "{" || fixed "${" then
          interpolationEndLoop s rem next (depth + 1) fuel
        else if fixed ")" || fixed "]" then
          interpolationEndLoop s rem next (depth - 1) fuel
        else if fixed "}" then
          if depth == 0 then pure (.close tokenStart)
          else interpolationEndLoop s rem next (depth - 1) fuel
        else interpolationEndLoop s rem next depth fuel
termination_by (rem, 4, fuel)

/-- Lexes a decoded literal's content from `i` to `contentEnd`: the bytes
it stands for and its diagnostics. A command word's `${...}` is copied as
written (`lex_string`). -/
def decodeLoop (s : Source) (rem : Nat) (form : QuotedForm) (contentEnd : Nat) (i : Nat)
    (decoded : List UInt8) (diagnostics : List LexDiagnostic) (fuel : Nat) :
    Scan (List UInt8 × List LexDiagnostic) :=
  match fuel with
  | 0 => pure (decoded, diagnostics)
  | fuel + 1 =>
    if i < contentEnd then
      match at? s i with
      | none => pure (decoded, diagnostics)
      | some b =>
        if b == byte '$' && isByte s (i + 1) '{' && form.kind == .str && !form.raw then
          match rem with
          | 0 => throw {}
          | rem' + 1 => do
            match ← interpolationCloseLoop s rem' (i + 2) 0 (s.size + 1) with
            | some close =>
              if close < contentEnd then
                decodeLoop s (rem' + 1) form contentEnd (close + 1)
                  (decoded ++ (s.extract i (close + 1)).toList) diagnostics fuel
              else
                decodeLoop s (rem' + 1) form contentEnd (i + 2)
                  (decoded ++ [byte '$', byte '{']) diagnostics fuel
            | none =>
              decodeLoop s (rem' + 1) form contentEnd (i + 2)
                (decoded ++ [byte '$', byte '{']) diagnostics fuel
        else if b == byte '\\' && !form.raw then
          let (next, value, found) := decodeEscape s (form.kind == .bytes) i
          decodeLoop s rem form contentEnd next (decoded ++ value) (diagnostics ++ found) fuel
        else decodeLoop s rem form contentEnd (i + 1) (decoded ++ [b]) diagnostics fuel
    else pure (decoded, diagnostics)
termination_by (rem, 2, fuel)

/-- Lexes the token at `start` (`lex_token`). -/
def lexToken (s : Source) (rem : Nat) (start : Nat) : Scan Step :=
  match at? s start with
  | none => pure { next := start }
  | some b =>
    let next? := at? s (start + 1)
    let is (c : Char) : Bool := next? == some (byte c)
    let unexpected (stop : Nat) : Step :=
      { next := stop, diagnostics := [diag .unexpectedCharacter start stop] }
    if b == byte ' ' || b == byte '\t' then
      pure { next := skipWhile s (fun b => b == byte ' ' || b == byte '\t') start }
    else if b == byte '\\' then
      -- A `\` after a space or tab that ends its line joins the line to the
      -- next one; any other `\` outside a string is an error.
      let afterSpace := start > 0 && (isByte s (start - 1) ' ' || isByte s (start - 1) '\t')
      let lineBreak := if startsAt s (start + 1) "\r\n" then 2
        else if isByte s (start + 1) '\n' then 1 else 0
      if afterSpace && lineBreak > 0 then
        pure { next := start + 1 + lineBreak, continuation := some start }
      else pure (unexpected (start + 1))
    else if b == 13 && is '\n' then pure (tokenStep .newline start (start + 2))
    else if b == 10 then pure (tokenStep .newline start (start + 1))
    else if b == byte '#' then
      pure (tokenStep .comment start (skipWhile s (fun b => b != 10 && b != 13) (start + 1)))
    else match quotedLiteralAt s start with
    | some form => lexQuoted s rem form start
    | none =>
      if b == byte 'E' && is '>' && isByte s (start + 2) '>' then
        pure (tokenStep .errorGtGt start (start + 3))
      else if b == byte 'E' && is '>' then pure (tokenStep .errorGt start (start + 2))
      else if isIdentStart b then
        let stop := skipWhile s (fun b => isIdentContinue b || b == byte '-') (start + 1)
        let text := s.extract start stop
        let keyword := Keyword.all.find? fun k => k.spelling.toUTF8 == text
        let tag := match keyword with
          | some _ => TokenTag.keyword
          | none => if text.toList.contains (byte '-') then .procIdent else .ident
        pure { next := stop, produced := some { tag, keyword, start, stop } }
      else if isDigit b then pure (lexNumber s start)
      else if b == byte '$' && is '?' then pure (tokenStep .lastStatus start (start + 2))
      else if b == byte '$' && is '{' then pure (tokenStep .dollarLBrace start (start + 2))
      else if b == byte '$' && (next?.map isIdentStart).getD false then
        pure (tokenStep .dollarIdent start (skipWhile s isIdentContinue (start + 2)))
      else
        let two := [("->", TokenTag.arrow), ("=>", .fatArrow), ("==", .eqEq), ("!=", .bangEq),
          ("<=", .le), (">=", .ge), (">>", .gtGt), ("??", .questionQuestion), ("|>", .pipeGt)]
        match two.find? (fun (text, _) => startsAt s start text) with
        | some (_, tag) => pure (tokenStep tag start (start + 2))
        | none =>
          let one := [("(", TokenTag.lParen), (")", .rParen), ("{", .lBrace), ("}", .rBrace),
            ("[", .lBracket), ("]", .rBracket), (",", .comma), (":", .colon),
            (";", .semicolon), (".", .dot), ("@", .at), ("?", .question), ("=", .equals),
            ("!", .bang), ("<", .lt), (">", .gt), ("+", .plus), ("-", .minus), ("*", .star),
            ("/", .slash), ("%", .percent), ("|", .pipe), ("&", .amp)]
          match one.find? (fun (text, _) => startsAt s start text) with
          | some (_, tag) => pure (tokenStep tag start (start + 1))
          | none =>
            if b == byte '\'' && (singleQuotedEnd s start).isSome then
              -- Shell and Python habit: `'text'` on one line is one error.
              pure (unexpected ((singleQuotedEnd s start).getD start))
            else if b == byte '$' && is '(' then
              -- Shell habit: `$(command)` on one line is one error.
              pure (unexpected ((commandSubstitutionEnd s (start + 1) 0 (s.size + 1)).getD
                (start + 1)))
            else pure (unexpected (start + utf8Length b))
termination_by (rem, 3, 0)

/-- Lexes the quoted literal at `start` (`lex_fmt_string`,
`lex_path_fmt_string` and `lex_string`). An f-string is not decoded here; any
other literal that decodes escapes must decode to UTF-8 unless it is bytes. -/
def lexQuoted (s : Source) (rem : Nat) (form : QuotedForm) (start : Nat) : Scan Step := do
  match ← scanQuoted s rem start true with
  | none => pure { next := start }
  | some (.unterminated stop) =>
    let code := match form.kind with
      | .fmt => LexCode.unterminatedFmtString
      | .pathFmt => .unterminatedPathFmtString
      | .bytes => .unterminatedBytes
      | _ => .unterminatedString
    pure { next := stop, diagnostics := [diag code start stop] }
  | some (.terminated literal) =>
    if form.kind == .fmt || form.kind == .pathFmt then
      pure (tokenStep form.token start literal.stop)
    else do
      let (decoded, diagnostics) ←
        decodeLoop s rem form literal.contentEnd literal.contentStart [] [] (s.size + 1)
      if form.kind == .bytes || (String.fromUTF8? (ByteArray.mk decoded.toArray)).isSome then
        pure {
          next := literal.stop
          produced := some { tag := stringTag form.kind, keyword := none, start, stop := literal.stop }
          diagnostics }
      else
        pure {
          next := literal.stop
          diagnostics := diagnostics ++ [diag .invalidString start literal.stop] }
termination_by (rem, 2, s.size + 2)

end

/-! ## A source -/

/-- What lexing a source gives (`CompactLexerOutput`). -/
structure Lexed where
  /-- The tokens in source order, ending with `eof`. -/
  tokens : Array RawToken := #[]
  /-- The offset of each `\` that joins its line to the next one. -/
  continuations : Array Nat := #[]
  diagnostics : Array LexDiagnostic := #[]
  /-- An interpolation scan went past `maxNestingDepth`. The source is
  rejected with `parse.nesting-depth` and nothing after the token is read, so
  the other fields say nothing. -/
  refused : Bool := false
  deriving Inhabited

private def lexLoop (s : Source) (i : Nat) (lexed : Lexed) : Nat → Lexed
  | 0 => lexed
  | fuel + 1 =>
    if i < s.size then
      match lexToken s maxNestingDepth i with
      | .error _ => { lexed with refused := true }
      | .ok step =>
        lexLoop s step.next {
          lexed with
          tokens := lexed.tokens ++ step.produced.toArray
          continuations := lexed.continuations ++ step.continuation.toArray
          diagnostics := lexed.diagnostics ++ step.diagnostics.toArray } fuel
    else
      { lexed with tokens := lexed.tokens.push { tag := .eof, keyword := none, start := i, stop := i } }

/-- Lexes a source file from its first byte (`Lexer::lex_compact`). -/
def lex (s : Source) : Lexed := lexLoop s 0 {} (s.size + 1)

/-! ## The grammar's token stream -/

variable (operators : List BinaryOperator)

private def RawToken.stub (token : RawToken) : Tok :=
  { tag := token.tag, keyword := token.keyword, text := "", glued := false, nextGlued := false }

/-- Whether a line that begins with `first` (followed by `second`) continues
the expression on the line before it: `|>`, `.` before a name, or a binary
operator whose row says so (`line_continuation`). -/
def continuesLine (first : RawToken) (second : Option RawToken) : Bool :=
  first.tag == .pipeGt ||
    (first.tag == .dot &&
      (second.map fun t => [TokenTag.ident, .procIdent, .keyword].contains t.tag).getD false) ||
    ((binaryOperatorAt operators first.stub (second.map RawToken.stub)).map
      (·.continuesLine)).getD false

private def isLineBreak (token : RawToken) : Bool :=
  token.tag == .newline || token.tag == .comment

/-- The first token at or after `index` that is not a line break or comment. -/
private def skipLineBreaks (tokens : Array RawToken) (length index : Nat) : Nat → Nat
  | 0 => length
  | fuel + 1 =>
    if index < length && (tokens[index]?.map isLineBreak).getD false then
      skipLineBreaks tokens length (index + 1) fuel
    else min index length

private def grammarLoop (s : Source) (tokens : Array RawToken) (length : Nat) (index : Nat)
    (continued : Bool) (out : Array Tok) : Nat → Array Tok
  | 0 => out
  | fuel + 1 =>
    match tokens[index]? with
    | none => out
    | some token =>
      if index ≥ length then out
      else
        let nextGlued := (tokens[index + 1]?.map (·.start)) == some token.stop
        let nextLineBreak := (tokens[index + 1]?.map isLineBreak).getD false
        if token.tag == .comment then grammarLoop s tokens length (index + 1) continued out fuel
        else if token.tag == .newline then
          let next := skipLineBreaks tokens length index (length + 1)
          let joins := next < length &&
            match tokens[next]? with
            | some first => continuesLine operators first
                (if next + 1 < length then tokens[next + 1]? else none) &&
                !(first.tag == .dot && (out.back?.map (·.tag == .lBrace)).getD false)
            | none => false
          if joins then grammarLoop s tokens length next true out fuel
          else
            let out := if (out.back?.map (·.tag != .newline)).getD false then
                out.push { tag := .newline, keyword := none, text := "\n", glued := false, nextGlued, nextLineBreak }
              else out
            grammarLoop s tokens length next continued out fuel
        else
          let adjacent := index > 0 &&
            match tokens[index - 1]? with
            | some previous => !isLineBreak previous && previous.stop == token.start
            | none => false
          let text := (String.fromUTF8? (s.extract token.start token.stop)).getD ""
          grammarLoop s tokens length (index + 1) false
            (out.push { tag := token.tag, keyword := token.keyword, text,
                        glued := adjacent || continued, nextGlued, nextLineBreak }) fuel

/-- The token stream that the grammar reads (`grammar_tokens`): comments
dropped; a run of line breaks and comments dropped when the next line begins
with a token that continues the line, which is then glued (except a member
continuation after an opening brace), and otherwise one `NEWLINE`, with none
at the start; and no `eof`. A token is glued when it is
written directly after the previous token on its line. -/
def grammarTokens (s : Source) (tokens : Array RawToken) : List Tok :=
  let length := if (tokens.back?.map (·.tag == .eof)).getD false then tokens.size - 1
    else tokens.size
  (grammarLoop operators s tokens length 0 false #[] (tokens.size + 1)).toList

/-- The grammar's tokens for a source. An invalid octal spelling can still
be read as a bare command word part, but not an integer
(`lex_grammar_tokens`). -/
def lexGrammarTokens (s : Source) : Option (List Tok) :=
  let lexed := lex s
  if lexed.refused || lexed.diagnostics.any (fun d => d.code != .invalidOctal) then none
  else some (grammarTokens operators s lexed.tokens)

end Xsh.Syntax.Grammar
