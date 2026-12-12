import Lean.Data.Json
import Xsh.Syntax.Grammar.Lexer
import Xsh.Syntax.Grammar.Literal
import Xsh.Syntax.Grammar.Productions

/-!
Checks the Rust lexer against `Lexer.lean` on a corpus written by the ignored
Rust test `syntax::grammar::lean::tests::write_lean_lexer_corpus`
(`.work/lexer-corpus.jsonl`). Each line is one source with what the Rust lexer
gives for it: whether an interpolation scan was refused, the tokens with their
spans, the line continuations, the diagnostics with their codes and spans,
when there are no diagnostics, the grammar's token stream, and, for every
terminated quoted literal token, what the Rust parser reads from it
(`literal_records`). This script reports every source where `lex`,
`lexGrammarTokens` or `readLiteral` gives something else.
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
  let tag ← tagOf (← nat json 0)
  let keyword ← keywordOf (← json.getArrVal? 1 >>= (·.getInt?))
  let text ← json.getArrVal? 2 >>= (·.getStr?)
  let glued ← json.getArrVal? 3 >>= (·.getBool?)
  let nextGlued ← json.getArrVal? 4 >>= (·.getBool?)
  return { tag, keyword, text, glued, nextGlued }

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

private structure Recorded where
  name : String
  source : String
  refused : Bool
  tokens : Array RawToken
  continuations : Array Nat
  diagnostics : Array (String × Nat × Nat)
  grammar : Option (List Tok)
  literals : List LiteralRecord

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
  return { name, source, refused, tokens, continuations, diagnostics, grammar, literals }

private def showToken (token : RawToken) : String :=
  s!"{repr token.tag}{(token.keyword.map fun k => s!" {k.spelling}").getD ""} {token.start}..{token.stop}"

/-- The first place where the Lean lexer and the recorded Rust lexer differ. -/
private def difference (recorded : Recorded) : Option String := Id.run do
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
  return none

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
  for line in lines do
    match decodeLine line with
    | .error e =>
      IO.eprintln s!"bad corpus line: {e}"
      return 2
    | .ok recorded =>
      if recorded.refused then refused := refused + 1
      literals := literals + recorded.literals.length
      match difference recorded with
      | none => agree := agree + 1
      | some reason =>
        differ := differ + 1
        if differ ≤ 20 then IO.println s!"{recorded.name}: {reason}"
  IO.println s!"\{\"sources\":{lines.length},\"agree\":{agree},\"differ\":{differ},\"refused\":{refused},\"literals\":{literals}}"
  return if differ == 0 then 0 else 1
