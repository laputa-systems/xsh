import Xsh.Syntax.Grammar.Lexer

/-!
# Quoted literal text

This module defines what a quoted literal in expression position stands for:
the text of a string, regex, path or glob literal, the bytes of a bytes
literal, the name of an environment string, and the text and `{...}` parts of
an f-string. It covers escapes, the `{{` and `}}` escapes of f-strings and
their diagnostics, the `${...}` and `$name` interpolations of a quoted
command word, and the block layout of triple-quoted strings.

`readLiteral` is the rule. The Rust parser implements it by hand in
`src/syntax/literal.rs` and `src/syntax/parser/literals.rs`. Two checks keep
the two in step:

- The lexer corpus (`formal/scripts/LexerCorpus.lean`) records, for every
  terminated quoted literal token of every corpus source, what the Rust
  parser reads from it and its diagnostics, and fails when `readLiteral`
  gives something else.
- `literalRustDigest` records the BLAKE3 digest of that Rust text. The Cargo
  test `lean_literal_names_the_current_rust_literals` fails when the text
  changes, so CI, which has no Lean, makes a change to the Rust revisit this
  module and rerun the corpus.

What an f-string's `{...}` body holds is an expression of the grammar, read
with its `:` width spec by the parser; this module gives only where each body
is.
-/

namespace Xsh.Syntax.Grammar

/-- The BLAKE3 digest of the Rust text that implements this module. -/
def literalRustDigest : String :=
  "aaa29dc74500ce1dcb97df2977e66d2ebf8b478665395118d25795d3576df26d"

/-! ## Results -/

/-- A diagnostic code of reading a literal. -/
inductive LiteralCode where
  | invalidEscape
  | invalidBytesEscape
  | invalidString
  | fmtLoneBrace
  | unterminatedInterpolation
  | fmtInterpolationComment
  | fmtInterpolationLineBreak
  | fmtEmptyInterpolation
  | fmtDollarInterpolation
  | blockStringMargin
  | pathStringInterpolation
  | envStringName
  deriving DecidableEq, Repr, Inhabited

/-- The code as diagnostics print it. -/
def LiteralCode.name : LiteralCode → String
  | .invalidEscape => "lex.invalid-escape"
  | .invalidBytesEscape => "lex.invalid-bytes-escape"
  | .invalidString => "lex.invalid-string"
  | .fmtLoneBrace => "parse.fmt-lone-brace"
  | .unterminatedInterpolation => "parse.unterminated-interpolation"
  | .fmtInterpolationComment => "parse.fmt-interpolation-comment"
  | .fmtInterpolationLineBreak => "parse.fmt-interpolation-line-break"
  | .fmtEmptyInterpolation => "parse.fmt-empty-interpolation"
  | .fmtDollarInterpolation => "parse.fmt-dollar-interpolation"
  | .blockStringMargin => "parse.block-string-margin"
  | .pathStringInterpolation => "parse.path-string-interpolation"
  | .envStringName => "parse.env-string-name"

/-- A diagnostic with the byte span of its primary label. -/
structure LiteralDiagnostic where
  code : LiteralCode
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- A slice of a literal's source: text, or the code of an interpolation
(`InterpolationChunk`). -/
inductive Chunk where
  | text (start stop : Nat)
  | expr (start stop : Nat)
  deriving DecidableEq, Repr, Inhabited

/-- What a quoted literal in expression position stands for. -/
inductive LiteralValue where
  /-- The UTF-8 text of a string, regex, path or glob literal. -/
  | text (bytes : List UInt8)
  | bytes (bytes : List UInt8)
  /-- The variable an environment string names. -/
  | name (bytes : List UInt8)
  /-- The parts of an f-string: decoded text, or the span of a `{...}` body. -/
  | parts (parts : List (List UInt8 ⊕ (Nat × Nat)))
  deriving DecidableEq, Repr, Inhabited

private def diag (code : LiteralCode) (start stop : Nat) : LiteralDiagnostic :=
  { code, start, stop }

private def isLineBreak (b : UInt8) : Bool := b == 10 || b == 13

/-- The length of the line break at `i`: `\r\n`, `\n` or `\r`
(`line_break_len`). -/
def lineBreakLength (s : Source) (i : Nat) : Nat :=
  if isByte s i '\r' && isByte s (i + 1) '\n' then 2
  else if isByte s i '\r' || isByte s i '\n' then 1
  else 0

/-- The first offset in `[i, stop)` whose byte `p` accepts, or `stop`. -/
private def findFrom (s : Source) (p : UInt8 → Bool) (stop : Nat) (i : Nat) : Nat :=
  if h : i < stop then
    if (at? s i).any p then i else findFrom s p stop (i + 1)
  else stop
termination_by stop - i

/-- Rust's `char::is_whitespace`: the Unicode `White_Space` property. -/
def isUnicodeWhitespace (c : Char) : Bool :=
  let n := c.toNat
  (0x09 ≤ n && n ≤ 0x0D) || n == 0x20 || n == 0x85 || n == 0xA0 || n == 0x1680 ||
  (0x2000 ≤ n && n ≤ 0x200A) || n == 0x2028 || n == 0x2029 || n == 0x202F ||
  n == 0x205F || n == 0x3000

/-- The bytes `[start, stop)` of `s` are all Unicode whitespace. Bytes that are
not UTF-8 are not whitespace. -/
private def allWhitespace (s : Source) (start stop : Nat) : Bool :=
  match String.fromUTF8? (s.extract start stop) with
  | some text => text.toList.all isUnicodeWhitespace
  | none => false

/-- `bytes` are UTF-8. -/
def isUtf8 (bytes : List UInt8) : Bool := (String.fromUTF8? ⟨bytes.toArray⟩).isSome

/-! ## Escapes -/

/-- How an escape in a decoded text is wrong (`EscapeIssueKind`). -/
inductive EscapeIssue where
  | invalid
  /-- `\u` in a bytes literal. -/
  | bytesUnicode
  deriving DecidableEq, Repr

/-- The escape diagnostic for `[start, stop)`; its label covers at least one
byte (`escape_issue_diagnostic`). -/
private def escapeDiagnostic (issue : EscapeIssue) (start stop : Nat) : LiteralDiagnostic :=
  let code := match issue with
    | .invalid => LiteralCode.invalidEscape
    | .bytesUnicode => LiteralCode.invalidBytesEscape
  diag code start (max stop (start + 1))

/-- Decodes the text `[i, stop)` of `s`: each byte stands for itself, and an
escape for what `decodeEscapeAt` says (`decode_string_text`). `\u{HEX}` is an
escape only when `unicode` holds. -/
def decodeTextLoop (s : Source) (stop : Nat) (unicode : Bool) (i : Nat)
    (decoded : Array UInt8) (diagnostics : Array LiteralDiagnostic) (fuel : Nat) :
    Array UInt8 × Array LiteralDiagnostic :=
  match fuel with
  | 0 => (decoded, diagnostics)
  | fuel + 1 =>
    let get (j : Nat) : Option UInt8 := if j < stop then at? s j else none
    match get i with
    | none => (decoded, diagnostics)
    | some b =>
      if b != byte '\\' then
        decodeTextLoop s stop unicode (i + 1) (decoded.push b) diagnostics fuel
      else
        let escapeStart := i
        match get (i + 1) with
        | none =>
          (decoded.push (byte '\\'), diagnostics.push (escapeDiagnostic .invalid escapeStart stop))
        | some e =>
          let next := i + 1 + utf8Length e
          let simple : Option UInt8 :=
            if e == byte '\\' then some (byte '\\')
            else if e == byte '"' then some (byte '"')
            else if e == byte '$' then some (byte '$')
            else if e == byte 'n' then some 10
            else if e == byte 'r' then some 13
            else if e == byte 't' then some 9
            else if e == byte '0' then some 0
            else none
          match simple with
          | some value => decodeTextLoop s stop unicode next (decoded.push value) diagnostics fuel
          | none =>
            if e == byte 'x' then
              -- Up to two ASCII bytes after `\x`.
              let ascii := ((List.range 2).takeWhile fun k => (get (next + k)).any (· < 0x80)).length
              let hexEnd := next + ascii
              match get next, get (next + 1) with
              | some high, some low =>
                if ascii == 2 && isHexDigit high && isHexDigit low then
                  decodeTextLoop s stop unicode (next + 2)
                    (decoded.push (hexValue high * 16 + hexValue low).toUInt8) diagnostics fuel
                else
                  decodeTextLoop s stop unicode hexEnd decoded
                    (diagnostics.push (escapeDiagnostic .invalid escapeStart hexEnd)) fuel
              | _, _ =>
                decodeTextLoop s stop unicode hexEnd decoded
                  (diagnostics.push (escapeDiagnostic .invalid escapeStart hexEnd)) fuel
            else if e == byte 'u' && unicode && get next == some (byte '{') then
              let digitsStart := next + 1
              let close := findFrom s (· == byte '}') stop digitsStart
              let terminated := close < stop
              let after := if terminated then close + 1 else close
              let digits := (s.extract digitsStart close).toList
              let value := digits.foldl (fun acc d => acc * 16 + hexValue d) 0
              if !digits.isEmpty && terminated && digits.all isHexDigit && value.isValidChar then
                decodeTextLoop s stop unicode after
                  (decoded ++ (String.singleton (Char.ofNat value)).toUTF8.data) diagnostics fuel
              else
                decodeTextLoop s stop unicode after decoded
                  (diagnostics.push (escapeDiagnostic .invalid escapeStart after)) fuel
            else if e == byte 'u' then
              let issue := if unicode then EscapeIssue.invalid else .bytesUnicode
              decodeTextLoop s stop unicode next decoded
                (diagnostics.push (escapeDiagnostic issue escapeStart next)) fuel
            else
              -- Any other escape stands for the character escaped.
              decodeTextLoop s stop unicode next (decoded ++ (s.extract (i + 1) next).data)
                (diagnostics.push (escapeDiagnostic .invalid escapeStart next)) fuel

/-- Decodes the text `[start, stop)` of `s` (`decode_string_text`). -/
def decodeText (s : Source) (start stop : Nat) (unicode : Bool) :
    List UInt8 × List LiteralDiagnostic :=
  let (decoded, diagnostics) := decodeTextLoop s stop unicode start #[] #[] (stop - start + 1)
  (decoded.toList, diagnostics.toList)

/-! ## F-string chunks -/

private def pushText (chunks : Array Chunk) (start stop : Nat) : Array Chunk :=
  if stop > start then chunks.push (.text start stop) else chunks

/-- How the scan of an f-string's chunks ends. -/
private structure FmtState where
  chunks : Array Chunk := #[]
  diagnostics : Array LiteralDiagnostic := #[]
  textStart : Nat

/-- Splits the content of an f-string into text and `{...}` chunks (`fmt_chunks`).
`{{` and `}}` end one text chunk after their first brace and start the next
after their second. A chunk's code is everything between `{` and its closing
`}`, `:spec` included. After a comment or an unclosed `{`, the rest of the
content is text. -/
def fmtChunksLoop (s : Source) (literal : QuotedLiteral) (i : Nat) (state : FmtState)
    (fuel : Nat) : Scan FmtState := do
  let stop := literal.contentEnd
  match fuel with
  | 0 => pure state
  | fuel + 1 =>
    if i < stop then
      match at? s i with
      | none => pure state
      | some b =>
        if b == byte '\\' then
          fmtChunksLoop s literal (max (min (escapeEnd s i) stop) (i + 1)) state fuel
        else if (b == byte '{' || b == byte '}') && i + 1 < stop && at? s (i + 1) == some b then
          fmtChunksLoop s literal (i + 2)
            { state with chunks := pushText state.chunks state.textStart (i + 1), textStart := i + 2 }
            fuel
        else if b == byte '}' then
          fmtChunksLoop s literal (i + 1)
            { state with diagnostics := state.diagnostics.push (diag .fmtLoneBrace i (i + 1)) } fuel
        else if b == byte '$' && isByte s (i + 1) '{' && !isByte s (i + 2) '{' then
          fmtChunksLoop s literal (i + 1)
            { chunks := pushText state.chunks state.textStart i,
              diagnostics := state.diagnostics.push (diag .fmtDollarInterpolation i (i + 2)),
              textStart := i + 1 }
            fuel
        else if b == byte '{' then
          let opening := i
          match ← interpolationEndLoop s (maxNestingDepth - 1) (opening + 1) 0 (s.size + 1) with
          | .close close =>
            if close < stop then
              let chunks := pushText state.chunks state.textStart opening
              let state :=
                if allWhitespace s (opening + 1) close then
                  { state with
                    chunks,
                    diagnostics := state.diagnostics.push
                      (diag .fmtEmptyInterpolation opening (close + 1)) }
                else
                  let lineBreak := findFrom s isLineBreak close (opening + 1)
                  let diagnostics :=
                    if literal.delimiterLength == 1 && lineBreak < close then
                      state.diagnostics.push
                        (diag .fmtInterpolationLineBreak lineBreak (lineBreak + 1))
                    else state.diagnostics
                  { state with chunks := chunks.push (.expr (opening + 1) close), diagnostics }
              fmtChunksLoop s literal (close + 1) { state with textStart := close + 1 } fuel
            else
              pure { state with
                diagnostics := state.diagnostics.push
                  (diag .unterminatedInterpolation opening (opening + 1)) }
          | .comment pos =>
            if pos < stop then
              pure { state with
                diagnostics := state.diagnostics.push
                  (diag .fmtInterpolationComment pos (findFrom s isLineBreak stop pos)) }
            else
              pure { state with
                diagnostics := state.diagnostics.push
                  (diag .unterminatedInterpolation opening (opening + 1)) }
          | .unclosed =>
            pure { state with
              diagnostics := state.diagnostics.push
                (diag .unterminatedInterpolation opening (opening + 1)) }
        else fmtChunksLoop s literal (i + 1) state fuel
    else pure state

/-- The chunks of an f-string and their diagnostics (`fmt_chunks`). -/
def fmtChunks (s : Source) (literal : QuotedLiteral) :
    Scan (List Chunk × List LiteralDiagnostic) := do
  let state ← fmtChunksLoop s literal literal.contentStart { textStart := literal.contentStart }
    (s.size + 1)
  let chunks := pushText state.chunks state.textStart literal.contentEnd
  pure (chunks.toList, state.diagnostics.toList)

/-! ## Command-word chunks -/

/-- The `$` at `i` of `r` follows an odd number of backslashes (`is_escaped`). -/
def isEscaped (r : Source) (i : Nat) : Bool :=
  let backslashes := ((List.range i).reverse.takeWhile fun j => isByte r j '\\').length
  backslashes % 2 == 1

/-- The end of the `name` or `name.field...` that starts at `i` (`shorthand_end`). -/
def shorthandEnd (r : Source) (i : Nat) : Nat :=
  let rec fields (j : Nat) (fuel : Nat) : Nat :=
    match fuel with
    | 0 => j
    | fuel + 1 =>
      if isByte r j '.' && (at? r (j + 1)).any isIdentStart then
        fields (skipWhile r isIdentContinue (j + 1)) fuel
      else j
  fields (skipWhile r isIdentContinue i) (r.size + 1)

/-- The chunks of a quoted command word's content `r`: text, and the code of
each `${...}` and `$name` (`interpolation_chunks`). Offsets are into `r`.
`none` when a `${` has no closing `}`. -/
def commandChunksLoop (r : Source) (restStart searchStart : Nat) (chunks : Array Chunk)
    (fuel : Nat) : Scan (Option (Array Chunk)) := do
  match fuel with
  | 0 => pure (some (pushText chunks restStart r.size))
  | fuel + 1 =>
    let dollar := findFrom r (· == byte '$') r.size searchStart
    if dollar ≥ r.size then pure (some (pushText chunks restStart r.size))
    else if isEscaped r dollar then commandChunksLoop r restStart (dollar + 1) chunks fuel
    else
      match at? r (dollar + 1) with
      | none => pure (some (pushText chunks restStart r.size))
      | some next =>
        if next == byte '{' then
          match ← interpolationCloseLoop r (maxNestingDepth - 1) (dollar + 2) 0 (r.size + 1) with
          | none => pure none
          | some close =>
            let chunks := (pushText chunks restStart dollar).push (.expr (dollar + 2) close)
            commandChunksLoop r (close + 1) (close + 1) chunks fuel
        else if isIdentStart next then
          let close := shorthandEnd r (dollar + 1)
          let chunks := (pushText chunks restStart dollar).push (.expr (dollar + 1) close)
          commandChunksLoop r close close chunks fuel
        else commandChunksLoop r restStart (dollar + 1) chunks fuel

/-- The chunks of the command word content `[start, stop)` of `s`, with
offsets into `s` (`interpolation_chunks`). -/
def commandChunks (s : Source) (start stop : Nat) : Scan (Option (List Chunk)) := do
  let r := s.extract start stop
  let shift : Chunk → Chunk
    | .text a b => .text (a + start) (b + start)
    | .expr a b => .expr (a + start) (b + start)
  pure ((← commandChunksLoop r 0 0 #[] (r.size + 1)).map fun chunks => chunks.toList.map shift)

/-! ## Block layout -/

/-- Where block layout removes margins: the ranges it removes and the lines
that lack the margin. -/
structure Layout where
  removed : Array (Nat × Nat) := #[]
  issues : Array (Nat × Nat) := #[]

/-- The first interpolation at or after `index` that does not end by `i`. -/
private def skipPassed (expressions : Array (Nat × Nat)) (i index : Nat) : Nat → Nat
  | 0 => index
  | fuel + 1 =>
    match expressions[index]? with
    | some (_, exprStop) => if exprStop ≤ i then skipPassed expressions i (index + 1) fuel else index
    | none => index

/-- Walks the lines of a block string from `i` to `stop`, skipping the code of
each interpolation in `expressions`, and compares the start of each line with
the margin `[marginStart, marginStop)`. -/
def layoutLoop (s : Source) (marginStart marginStop stop : Nat)
    (expressions : Array (Nat × Nat)) (i expressionIndex : Nat) (lineStart : Bool)
    (layout : Layout) (fuel : Nat) : Layout :=
  match fuel with
  | 0 => layout
  | fuel + 1 =>
    if i < stop then
      let expressionIndex := skipPassed expressions i expressionIndex (expressions.size + 1)
      let margin := marginStop - marginStart
      let (i, layout) :=
        if lineStart then
          let lineEnd := findFrom s isLineBreak stop i
          let blank := allWhitespace s i lineEnd
          let matching := ((List.range (min margin (lineEnd - i))).takeWhile fun k =>
            at? s (marginStart + k) == at? s (i + k)).length
          if !blank && matching != margin then
            (i, { layout with issues := layout.issues.push (i, min (i + max margin 1) lineEnd) })
          else if matching > 0 then
            (i + matching, { layout with removed := layout.removed.push (i, i + matching) })
          else (i, layout)
        else (i, layout)
      if i ≥ stop then layout
      else
        let atExpression := match expressions[expressionIndex]? with
          | some (exprStart, exprStop) => if exprStart == i then some exprStop else none
          | none => none
        match atExpression with
        | some exprStop =>
          layoutLoop s marginStart marginStop stop expressions exprStop (expressionIndex + 1)
            false layout fuel
        | none =>
          let newline := lineBreakLength s i
          if newline > 0 then
            layoutLoop s marginStart marginStop stop expressions (i + newline) expressionIndex true
              layout fuel
          else
            layoutLoop s marginStart marginStop stop expressions (i + 1) expressionIndex false
              layout fuel
    else layout

/-- The text chunk `[start, stop)` without the removed ranges, clipped to
`[low, high)`. -/
private def cutText (removed : List (Nat × Nat)) (low high start stop : Nat) : List Chunk :=
  let limit := min stop high
  let (cursor, pieces) := removed.foldl (fun (cursor, pieces) (cutStart, cutStop) =>
    if cutStart ≥ limit || cutStop ≤ cursor then (cursor, pieces)
    else
      let pieces := if cursor < cutStart then pieces.push (Chunk.text cursor cutStart) else pieces
      (max cursor cutStop, pieces)) (max start low, (#[] : Array Chunk))
  (if cursor < limit then pieces.push (.text cursor limit) else pieces).toList

/-- Block layout (`block_string_chunks`). A triple-quoted `"""`, `r"""` or
`f"""` literal whose opening delimiter is followed by a line break, and whose
closing delimiter has only spaces and tabs before it on its line and after it,
loses its opening and closing line breaks, and each line loses the closing
delimiter's indentation, its margin. A line that is not blank and does not
start with the margin is a diagnostic. The code of an interpolation keeps its
layout. Any other literal keeps its chunks. -/
def blockChunks (s : Source) (literal : QuotedLiteral) (chunks : List Chunk) :
    List Chunk × List LiteralDiagnostic :=
  let kind := literal.form.kind
  let opening := lineBreakLength s literal.contentStart
  if literal.delimiterLength != 3 || !(kind == .str || kind == .fmt) || opening == 0 then
    (chunks, [])
  else
    -- The closing delimiter's line starts after the last line break before it.
    let closingLine := match ((List.range literal.contentEnd).reverse.find? fun j =>
        (at? s j).any isLineBreak) with
      | some j => j + 1
      | none => 0
    let spaceOrTab (b : UInt8) : Bool := b == byte ' ' || b == byte '\t'
    let marginClean := (List.range (literal.contentEnd - closingLine)).all fun k =>
      (at? s (closingLine + k)).any spaceOrTab
    let suffixStop := findFrom s isLineBreak s.size literal.stop
    let suffixClean := (List.range (suffixStop - literal.stop)).all fun k =>
      (at? s (literal.stop + k)).any spaceOrTab
    if !marginClean || !suffixClean then (chunks, [])
    else
      let start := literal.contentStart + opening
      let closingBreak :=
        if closingLine > 1 && isByte s (closingLine - 2) '\r' && isByte s (closingLine - 1) '\n'
        then closingLine - 2 else closingLine - 1
      let stop := max closingBreak start
      -- The source of each interpolation, delimiters included.
      let expressions := chunks.filterMap fun
        | .expr a b =>
          if kind == .fmt then some (a - 1, b + 1)
          else if a ≥ 2 && isByte s (a - 2) '$' && isByte s (a - 1) '{' then some (a - 2, b + 1)
          else some (a - 1, b)
        | .text _ _ => none
      let layout := layoutLoop s closingLine literal.contentEnd stop expressions.toArray start 0 true
        {} (s.size + 1)
      let removed := layout.removed.toList
      let result := chunks.flatMap fun
        | .expr a b => [.expr a b]
        | .text a b => cutText removed start stop a b
      (result, layout.issues.toList.map fun (a, b) => diag .blockStringMargin a b)

/-! ## Reading a literal -/

/-- The chunks of a literal's content and their diagnostics
(`quoted_text_chunks`). Unless `interpolates` holds and the literal is not
raw, the content is one text chunk. The token's span is `literalStart` to the
literal's end. -/
def textChunks (s : Source) (literalStart : Nat) (literal : QuotedLiteral) (interpolates : Bool) :
    Scan (List Chunk × List LiteralDiagnostic) := do
  let whole := [Chunk.text literal.contentStart literal.contentEnd]
  let (chunks, found) ←
    if !interpolates || literal.form.raw then pure (whole, [])
    else if literal.form.kind == .fmt || literal.form.kind == .pathFmt then fmtChunks s literal
    else
      match ← commandChunks s literal.contentStart literal.contentEnd with
      | some chunks => pure (chunks, [])
      | none => pure (whole, [diag .unterminatedInterpolation literalStart literal.stop])
  let (chunks, margins) := blockChunks s literal chunks
  pure (chunks, found ++ margins)

/-- The text `[start, stop)` decoded, with its diagnostics; decoded text that
is not UTF-8 is a diagnostic on the whole literal
(`decode_interpolation_text_for`). A raw literal's text is its bytes. -/
def decodeChunk (s : Source) (literalStart literalStop : Nat) (raw : Bool) (start stop : Nat) :
    List UInt8 × List LiteralDiagnostic :=
  if raw then ((s.extract start stop).toList, [])
  else
    let (bytes, found) := decodeText s start stop true
    (bytes, if isUtf8 bytes then found else found ++ [diag .invalidString literalStart literalStop])

/-- The text of a literal read without interpolation (`decoded_quoted_text`). -/
def decodedText (s : Source) (literalStart : Nat) (literal : QuotedLiteral) (raw : Bool) :
    Scan (List UInt8 × List LiteralDiagnostic) := do
  let (chunks, found) ← textChunks s literalStart literal false
  pure <| chunks.foldl (fun (text, diagnostics) chunk =>
    match chunk with
    | .text a b =>
      let (bytes, more) := decodeChunk s literalStart literal.stop raw a b
      (text ++ bytes, diagnostics ++ more)
    | .expr _ _ => (text, diagnostics)) ([], found)

/-- The parts of an f-string: adjacent text chunks decoded and joined, and the
span of each `{...}` body (`fmt_text_parts`). -/
def fmtParts (s : Source) (literalStart : Nat) (literal : QuotedLiteral) (raw : Bool) :
    Scan (List (List UInt8 ⊕ (Nat × Nat)) × List LiteralDiagnostic) := do
  let (chunks, found) ← textChunks s literalStart literal true
  let (parts, diagnostics) := chunks.foldl (fun (parts, diagnostics) chunk =>
    match chunk with
    | .expr a b => (parts.push (Sum.inr (a, b)), diagnostics)
    | .text a b =>
      let (bytes, more) := decodeChunk s literalStart literal.stop raw a b
      let parts := match parts.back? with
        | some (.inl text) => parts.pop.push (.inl (text ++ bytes))
        | _ => parts.push (.inl bytes)
      (parts, diagnostics ++ more)) ((#[] : Array (List UInt8 ⊕ (Nat × Nat))), found)
  pure (parts.toList, diagnostics)

/-- An environment variable name is an ASCII identifier
(`is_env_string_name`). -/
def isEnvName (name : List UInt8) : Bool :=
  match name with
  | first :: rest => isIdentStart first && rest.all isIdentContinue
  | [] => false

/-- What the terminated quoted literal at `start` stands for in expression
position, when reading it gives no diagnostic, and its diagnostics. The code
of an f-string's interpolations is read by the grammar. -/
def readQuoted (s : Source) (start : Nat) (literal : QuotedLiteral) :
    Scan (Option LiteralValue × List LiteralDiagnostic) := do
  let content := (s.extract literal.contentStart literal.contentEnd).toList
  let (value, found) ← match literal.form.kind with
    | .str | .regex | .glob => do
      let (text, found) ← decodedText s start literal literal.form.raw
      pure (LiteralValue.text text, found)
    | .path => do
      -- A path literal does not interpolate (`reject_path_string_interpolation`).
      let interpolates := match ← commandChunks s literal.contentStart literal.contentEnd with
        | some chunks => chunks.any fun | .expr _ _ => true | .text _ _ => false
        | none => false
      let (text, found) ← decodedText s start literal false
      let rejected := if interpolates then [diag .pathStringInterpolation start literal.stop] else []
      pure (.text text, rejected ++ found)
    | .env =>
      -- One identifier on one line (`env_string_name`).
      let valid := literal.delimiterLength == 1 && isEnvName content
      pure (.name content, if valid then [] else [diag .envStringName start literal.stop])
    | .fmt | .pathFmt => do
      let (parts, found) ← fmtParts s start literal literal.form.raw
      pure (.parts parts, found)
    | .bytes =>
      -- Bytes have no layout and no `\u` (`decode_bytes_literal_for`).
      let (bytes, found) := decodeText s literal.contentStart literal.contentEnd false
      pure (.bytes bytes, found)
  pure (if found.isEmpty then some value else none, found)

/-- Reads the quoted literal token at `start`: `none` when no terminated
literal starts there, and a refusal when an interpolation scan is refused. -/
def readLiteral (s : Source) (start : Nat) :
    Scan (Option (Option LiteralValue × List LiteralDiagnostic)) := do
  match ← scanQuoted s maxNestingDepth start true with
  | some (.terminated literal) => some <$> readQuoted s start literal
  | _ => pure none

end Xsh.Syntax.Grammar
