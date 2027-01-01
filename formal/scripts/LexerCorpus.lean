import Lean.Data.Json
import Xsh.Syntax.Grammar.DocBlocks
import Xsh.Syntax.Grammar.Lexer
import Xsh.Syntax.Grammar.Literal
import Xsh.Syntax.Grammar.NumberLiteral
import Xsh.Syntax.Grammar.Productions

/-!
Checks the Rust lexer against `Lexer.lean` on a corpus written by the ignored
Rust test `syntax::grammar::lean::tests::write_lean_lexer_corpus`
(`.work/lexer-corpus.jsonl`). Each line is one source with what the Rust lexer
gives for it: whether an interpolation scan was refused, the tokens with their
spans, the line continuations, the diagnostics with their codes and spans,
when there are no diagnostics, the grammar's token stream, and, for every
terminated quoted literal token, what the Rust parser reads from it
(`literal_records`), for every number token, the value the Rust parser gives
it (`number_records`), for every part of every f-string token, what follows
the part's expression (`fmt_spec_records`), and, unless the lexer refused the
source, the parser's top-level statements with the documentation that Rust
attaches to them and the diagnostics of checking the source's documentation
(none for the few sources the Rust parser panics on, which it counts as
`unparsed`).
This script reports every source where `lex`, `lexGrammarTokens`,
`readLiteral`, `readNumber`, `widthSpecs`, `attachDocs` or `docDiagnostics`
gives something else.
-/

open Lean Xsh.Syntax.Grammar

private def usage :=
  "Usage: lean --run formal/scripts/LexerCorpus.lean CORPUS [--limit N]\n" ++
  "Exit 0 when the Lean lexer gives what the Rust lexer gives for every source, 1 when they differ, 2 on a usage or file error."

private def nat (json : Json) (index : Nat) : Except String Nat :=
  json.getArrVal? index >>= (·.getNat?)

private def tagOf (index : Nat) : Except String TokenTag :=
  match TokenTag.all[index]? with
  | some tag => pure tag
  | none => throw s!"unknown token tag {index}"

private def keywordOf (index : Int) : Except String (Option Keyword) :=
  if index < 0 then pure none else
    match Keyword.all[index.toNat]? with
    | some keyword => pure (some keyword)
    | none => throw s!"unknown keyword {index}"

private def decodeToken (json : Json) : Except String RawToken := do
  let tag ← tagOf (← nat json 0)
  let keyword ← keywordOf (← json.getArrVal? 1 >>= (·.getInt?))
  return { tag, keyword, start := ← nat json 2, stop := ← nat json 3 }

private def decodeDiagnostic (json : Json) : Except String (String × Nat × Nat) := do
  let code ← json.getArrVal? 0 >>= (·.getStr?)
  return (code, ← nat json 1, ← nat json 2)

private def decodeTok (json : Json) : Except String Tok := do
  let fields ← json.getArr?
  if fields.size != 6 then throw s!"grammar token requires 6 fields, got {fields.size}"
  let tag ← tagOf (← nat json 0)
  let keyword ← keywordOf (← json.getArrVal? 1 >>= (·.getInt?))
  let text ← json.getArrVal? 2 >>= (·.getStr?)
  let glued ← json.getArrVal? 3 >>= (·.getBool?)
  let nextGlued ← json.getArrVal? 4 >>= (·.getBool?)
  let nextLineBreak ← json.getArrVal? 5 >>= (·.getBool?)
  return { tag, keyword, text, glued, nextGlued, nextLineBreak }

private def utf8 (text : String) : List UInt8 := text.toUTF8.toList

private def decodeValue (json : Json) : Except String (Option LiteralValue) := do
  if json.isNull then return none
  let kind ← json.getArrVal? 0 >>= (·.getStr?)
  let payload ← json.getArrVal? 1
  match kind with
  | "text" => return some (.text (utf8 (← payload.getStr?)))
  | "name" => return some (.name (utf8 (← payload.getStr?)))
  | "bytes" => return some (.bytes ((← payload.getArr?).toList.map fun b => (b.getNat?.toOption.getD 0).toUInt8))
  | "parts" =>
    let parts ← (← payload.getArr?).toList.mapM fun part =>
      match part.getStr? with
      | .ok text => pure (Sum.inl (utf8 text))
      | .error _ => do pure (Sum.inr (← nat part 0, ← nat part 1))
    return some (.parts parts)
  | other => throw s!"unknown literal value kind {other}"

/-- A literal token's start, what it stands for and its diagnostics. -/
private abbrev LiteralRecord := Nat × Option LiteralValue × List (String × Nat × Nat)

private def decodeLiteral (json : Json) : Except String LiteralRecord := do
  let start ← nat json 0
  let value ← decodeValue (← json.getArrVal? 1)
  let diagnostics ← (← json.getArrVal? 2 >>= (·.getArr?)).toList.mapM decodeDiagnostic
  return (start, value, diagnostics)

private def quotedTags : List TokenTag :=
  [.string, .regex, .pathString, .globString, .envString, .fmtString, .pathFmtString, .bytes]

/-- What `readLiteral` reads from every quoted literal token. -/
private def leanLiterals (s : Source) (tokens : Array RawToken) : Except String (List LiteralRecord) :=
  tokens.toList.filterMapM fun token => do
    if !quotedTags.contains token.tag then return none
    match readLiteral s token.start with
    | .error _ => throw s!"literal at {token.start} refused"
    | .ok none => return none
    | .ok (some (value, diagnostics)) =>
      return some (token.start, value, diagnostics.map fun d => (d.code.name, d.start, d.stop))

/-- A number token's start, its kind and its value, `none` when it has none. -/
private abbrev NumberRecord := Nat × String × Option Int

private def decodeNumber (json : Json) : Except String NumberRecord := do
  let start ← nat json 0
  let kind ← json.getArrVal? 1 >>= (·.getStr?)
  let value ← json.getArrVal? 2
  if value.isNull then return (start, kind, none)
  return (start, kind, some (← value.getInt?))

/-- What the Rust parser found after a part's expression: `none` when it read
nothing after it (the expression has diagnostics, or a token other than `:`
follows it, `"unread"` and `"trailing"`). -/
private abbrev SpecRecord := Nat × String × Option WidthSplit

private def decodeAlign : String → Except String WidthAlign
  | "right" => pure .right
  | "left" => pure .left
  | "zero" => pure .zero
  | other => throw s!"unknown width alignment {other}"

private def decodeSpec (json : Json) : Except String SpecRecord := do
  let start ← nat json 0
  let outcome ← json.getArrVal? 1
  match outcome.getStr? with
  | .ok "end" => return (start, "end", some .noSpec)
  | .ok other => return (start, other, none)
  | .error _ =>
    let colon ← nat outcome 1
    let spec ← outcome.getArrVal? 2
    if spec.isNull then return (start, "spec", some (.spec colon none))
    let align ← decodeAlign (← spec.getArrVal? 0 >>= (·.getStr?))
    return (start, "spec", some (.spec colon (some { align, width := ← nat spec 1 })))

/-- A float whose exponent has more than this many digits is not read: its
exact value has too many digits to compute. -/
private def exponentDigitLimit : Nat := 6

private def hugeExponent (text : List UInt8) : Bool :=
  let afterMarker := text.dropWhile fun b => b != byte 'e' && b != byte 'E'
  let digits := (afterMarker.drop 1).filter fun b => byte '0' ≤ b && b ≤ byte '9'
  digits.length > exponentDigitLimit

/-- The kind of a number token the Lean reading gives, and its value. -/
private def leanNumber : NumberReading → Option (String × Option Int)
  | .value (.int number) => some ("int", some number.val)
  | .value (.size bytes) => some ("size", some bytes.val)
  | .value (.float bits) => some ("float", some bits.val)
  | .value (.duration millis) => some ("duration", some millis.val)
  | .outOfRange .intLiteral => some ("int", none)
  | .outOfRange .sizeLiteral => some ("size", none)
  | .outOfRange .durationLiteral => some ("duration", none)
  | .malformed => none

/-- Counts of what the number and width spec comparison read. -/
private structure Counts where
  numbers : Nat := 0
  outOfRange : Nat := 0
  malformed : Nat := 0
  skipped : Nat := 0
  specs : Nat := 0
  invalidSpecs : Nat := 0
  noSpecs : Nat := 0
  unread : Nat := 0

private def Counts.add (a b : Counts) : Counts :=
  { numbers := a.numbers + b.numbers, outOfRange := a.outOfRange + b.outOfRange,
    malformed := a.malformed + b.malformed, skipped := a.skipped + b.skipped,
    specs := a.specs + b.specs, invalidSpecs := a.invalidSpecs + b.invalidSpecs,
    noSpecs := a.noSpecs + b.noSpecs, unread := a.unread + b.unread }

/-- Compares `readNumber` with the Rust values: a value or a range failure
agrees in kind and value; a malformed token has no Rust value and a lexer
diagnostic that starts where it does. -/
private def compareNumbers (s : Source) (tokens : Array RawToken)
    (lexDiagnostics : Array LexDiagnostic) (recorded : List NumberRecord) :
    Except String Counts := do
  let numberTokens := tokens.toList.filter fun token =>
    token.tag == .int || token.tag == .float || token.tag == .duration
  if numberTokens.length != recorded.length then
    throw s!"numbers: Rust {recorded.length}, Lean {numberTokens.length}"
  let mut counts : Counts := {}
  for (token, (start, kind, value)) in numberTokens.zip recorded do
    if token.start != start then
      throw s!"number at {token.start}: Rust starts at {start}"
    let text := (s.extract token.start token.stop).toList
    if token.tag == .float && hugeExponent text then
      counts := { counts with skipped := counts.skipped + 1 }
      continue
    match readNumber s token with
    | none => throw s!"number at {start} not read"
    | some reading =>
      counts := { counts with numbers := counts.numbers + 1 }
      match leanNumber reading with
      | some (leanKind, leanValue) =>
        if leanValue.isNone then counts := { counts with outOfRange := counts.outOfRange + 1 }
        if (leanKind, leanValue) != (kind, value) then
          throw s!"number at {start}: Rust {kind} {value}, Lean {leanKind} {leanValue}"
      | none =>
        counts := { counts with malformed := counts.malformed + 1 }
        if value.isSome then
          throw s!"number at {start}: Rust {kind} {value}, Lean malformed"
        if !lexDiagnostics.any (·.start == start) then
          throw s!"number at {start}: Lean malformed without a lexer diagnostic"
  return counts

/-- Compares `widthSpecs` with the Rust splits wherever the Rust parser read
past the part's expression. -/
private def compareSpecs (s : Source) (tokens : Array RawToken) (recorded : List SpecRecord) :
    Except String Counts := do
  let lean ← tokens.toList.flatMapM fun token => do
    if token.tag != .fmtString && token.tag != .pathFmtString then return []
    match widthSpecs s token.start with
    | .ok parts => return parts
    | .error _ => throw s!"f-string at {token.start} refused"
  if lean.length != recorded.length then
    throw s!"f-string parts: Rust {recorded.length}, Lean {lean.length}"
  let mut counts : Counts := {}
  for ((leanStart, leanSplit), (start, kind, split)) in lean.zip recorded do
    if leanStart != start then
      throw s!"f-string part at {leanStart}: Rust starts at {start}"
    match split with
    | none => counts := { counts with unread := counts.unread + 1 }
    | some split =>
      match split with
      | .noSpec => counts := { counts with noSpecs := counts.noSpecs + 1 }
      | .spec _ none => counts := { counts with specs := counts.specs + 1, invalidSpecs := counts.invalidSpecs + 1 }
      | .spec _ (some _) => counts := { counts with specs := counts.specs + 1 }
      if leanSplit != some split then
        throw s!"f-string part at {start}: Rust {kind} {repr split}, Lean {repr leanSplit}"
  return counts

private def span (json : Json) : Except String (Nat × Nat) := do
  return (← nat json 0, ← nat json 1)

private def indexedSpan (json : Json) : Except String (Nat × Nat × Nat) := do
  return (← nat json 0, ← nat json 1, ← nat json 2)

/-- The documentation that Rust attaches and its diagnostics. -/
private structure RecordedDocs where
  statements : List Statement
  module : Option (Nat × Nat)
  exports : List (Nat × Nat × Nat)
  cliEntries : List (Nat × Nat × Nat)
  orphaned : List (Nat × Nat)
  duplicates : List (Nat × Nat)
  diagnostics : List (String × Nat × Nat)

private def decodeStatement (json : Json) : Except String Statement := do
  let kind ← match ← nat json 0 with
    | 0 => pure StatementKind.exportDecl
    | 1 => pure .cliMain
    | _ => pure .other
  return { kind, start := ← nat json 1, stop := ← nat json 2 }

private def decodeDocs (json : Json) : Except String (Option RecordedDocs) := do
  if json.isNull then return none
  let list {α} (key : String) (f : Json → Except String α) : Except String (List α) := do
    (← json.getObjVal? key >>= (·.getArr?)).toList.mapM f
  let module ← match ← json.getObjVal? "module" with
    | .null => pure none
    | value => some <$> span value
  return some {
    statements := ← list "statements" decodeStatement
    module
    exports := ← list "exports" indexedSpan
    cliEntries := ← list "cli" indexedSpan
    orphaned := ← list "orphaned" span
    duplicates := ← list "duplicates" span
    diagnostics := ← list "diagnostics" decodeDiagnostic }

/-- The first place where `attachDocs` or `docDiagnostics` differs from Rust. -/
private def docsDifference (s : Source) (tokens : Array RawToken) (recorded : RecordedDocs) :
    Option String :=
  let docs := attachDocs s tokens recorded.statements
  let blockSpan (b : DocBlock) := (b.start, b.stop)
  let diagnostics := (docDiagnostics s tokens recorded.statements).map fun d => (d.code.name, d.start, d.stop)
  if docs.module.map blockSpan != recorded.module then
    some s!"module doc: Rust {recorded.module}, Lean {docs.module.map blockSpan}"
  else if docs.exports != recorded.exports then
    some s!"export docs: Rust {recorded.exports}, Lean {docs.exports}"
  else if docs.cliEntries != recorded.cliEntries then
    some s!"cli main docs: Rust {recorded.cliEntries}, Lean {docs.cliEntries}"
  else if docs.orphaned.map blockSpan != recorded.orphaned then
    some s!"orphaned docs: Rust {recorded.orphaned}, Lean {docs.orphaned.map blockSpan}"
  else if docs.duplicateModules.map blockSpan != recorded.duplicates then
    some s!"duplicate module docs: Rust {recorded.duplicates}, Lean {docs.duplicateModules.map blockSpan}"
  else if diagnostics != recorded.diagnostics then
    some s!"doc diagnostics: Rust {recorded.diagnostics}, Lean {diagnostics}"
  else none

private structure Recorded where
  name : String
  source : String
  refused : Bool
  tokens : Array RawToken
  continuations : Array Nat
  diagnostics : Array (String × Nat × Nat)
  grammar : Option (List Tok)
  literals : List LiteralRecord
  numbers : List NumberRecord
  specs : List SpecRecord
  docs : Option RecordedDocs

private def decodeLine (line : String) : Except String Recorded := do
  let json ← Json.parse line
  let name ← json.getObjValAs? String "name"
  let source ← json.getObjValAs? String "source"
  let refused ← json.getObjValAs? Bool "refused"
  let tokens ← (← json.getObjVal? "tokens" >>= (·.getArr?)).mapM decodeToken
  let continuations ← (← json.getObjVal? "continuations" >>= (·.getArr?)).mapM (·.getNat?)
  let diagnostics ← (← json.getObjVal? "diagnostics" >>= (·.getArr?)).mapM decodeDiagnostic
  let grammar ← match ← json.getObjVal? "grammar" with
    | .null => pure none
    | value => some <$> (← value.getArr?).toList.mapM decodeTok
  let literals ← (← json.getObjVal? "literals" >>= (·.getArr?)).toList.mapM decodeLiteral
  let numbers ← (← json.getObjVal? "numbers" >>= (·.getArr?)).toList.mapM decodeNumber
  let specs ← (← json.getObjVal? "specs" >>= (·.getArr?)).toList.mapM decodeSpec
  let docs ← decodeDocs (← json.getObjVal? "docs")
  return { name, source, refused, tokens, continuations, diagnostics, grammar, literals, numbers, specs, docs }

private def showToken (token : RawToken) : String :=
  s!"{repr token.tag}{(token.keyword.map fun k => s!" {k.spelling}").getD ""} {token.start}..{token.stop}"

/-- The first place where the Lean lexer and the recorded Rust lexer differ. -/
private def lexDifference (recorded : Recorded) : Option String := Id.run do
  let s := recorded.source.toUTF8
  let lexed := lex s
  if lexed.refused != recorded.refused then
    return some s!"refused: Rust {recorded.refused}, Lean {lexed.refused}"
  if lexed.refused then return none
  for index in [0:max lexed.tokens.size recorded.tokens.size] do
    let lean := lexed.tokens[index]?
    let rust := recorded.tokens[index]?
    if lean != rust then
      return some s!"token {index}: Rust {(rust.map showToken).getD "none"}, Lean {(lean.map showToken).getD "none"}"
  if lexed.continuations != recorded.continuations then
    return some s!"continuations: Rust {recorded.continuations}, Lean {lexed.continuations}"
  let leanDiagnostics := lexed.diagnostics.map fun d => (d.code.name, d.start, d.stop)
  if leanDiagnostics != recorded.diagnostics then
    return some s!"diagnostics: Rust {recorded.diagnostics}, Lean {leanDiagnostics}"
  let grammar := lexGrammarTokens binaryOperators s
  if grammar != recorded.grammar then
    match grammar, recorded.grammar with
    | some lean, some rust =>
      for index in [0:max lean.length rust.length] do
        if lean[index]? != rust[index]? then
          return some s!"grammar token {index}: Rust {repr rust[index]?}, Lean {repr lean[index]?}"
      return some "grammar tokens differ"
    | _, _ => return some s!"grammar tokens: Rust {recorded.grammar.isSome}, Lean {grammar.isSome}"
  match leanLiterals s lexed.tokens with
  | .error e => return some e
  | .ok literals =>
    for index in [0:max literals.length recorded.literals.length] do
      if literals[index]? != recorded.literals[index]? then
        return some s!"literal {index}: Rust {repr recorded.literals[index]?}, Lean {repr literals[index]?}"
  match recorded.docs with
  | none => return none
  | some docs => return docsDifference s lexed.tokens docs

/-- The first place where the Lean definitions and the recorded Rust differ,
or what the number and width spec comparison read. -/
private def difference (recorded : Recorded) : Except String Counts := do
  if let some reason := lexDifference recorded then throw reason
  let s := recorded.source.toUTF8
  let lexed := lex s
  if lexed.refused then return {}
  let numbers ← compareNumbers s lexed.tokens lexed.diagnostics recorded.numbers
  let specs ← compareSpecs s lexed.tokens recorded.specs
  return numbers.add specs

def main (args : List String) : IO UInt32 := do
  let (path, limit) ← match args with
    | [path] => pure (path, none)
    | [path, "--limit", n] => match n.toNat? with
      | some n => pure (path, some n)
      | none => IO.eprintln usage *> return ("", none)
    | _ => IO.eprintln usage *> return ("", none)
  if path.isEmpty then return 2
  let text ← try IO.FS.readFile path catch e => do
    IO.eprintln s!"cannot read {path}: {e}"
    return 2
  let lines := (text.splitOn "\n").filter (!·.isEmpty)
  let lines := match limit with
    | some n => lines.take n
    | none => lines
  let mut agree := 0
  let mut differ := 0
  let mut refused := 0
  let mut literals := 0
  let mut counts : Counts := {}
  let mut statements := 0
  let mut docDiagnostics := 0
  let mut unparsed := 0
  for line in lines do
    match decodeLine line with
    | .error e =>
      IO.eprintln s!"bad corpus line: {e}"
      return 2
    | .ok recorded =>
      if recorded.refused then refused := refused + 1
      literals := literals + recorded.literals.length
      if let some docs := recorded.docs then
        statements := statements + docs.statements.length
        docDiagnostics := docDiagnostics + docs.diagnostics.length
      else if !recorded.refused then unparsed := unparsed + 1
      match difference recorded with
      | .ok found =>
        agree := agree + 1
        counts := counts.add found
      | .error reason =>
        differ := differ + 1
        if differ ≤ 20 then IO.println s!"{recorded.name}: {reason}"
  IO.println (s!"\{\"sources\":{lines.length},\"agree\":{agree},\"differ\":{differ},\"refused\":{refused},\"literals\":{literals}," ++
    s!"\"numbers\":{counts.numbers},\"numbersOutOfRange\":{counts.outOfRange},\"numbersMalformed\":{counts.malformed}," ++
    s!"\"floatsSkipped\":{counts.skipped},\"widthSpecs\":{counts.specs},\"invalidWidthSpecs\":{counts.invalidSpecs}," ++
    s!"\"partsWithoutSpec\":{counts.noSpecs},\"partsUnread\":{counts.unread},\"statements\":{statements},\"docDiagnostics\":{docDiagnostics},\"unparsed\":{unparsed}}")
  return if differ == 0 then 0 else 1
