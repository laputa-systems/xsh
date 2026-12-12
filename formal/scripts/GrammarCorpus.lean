import Lean.Data.Json
import Xsh.Syntax.Grammar.Recognizer
import Xsh.Syntax.Grammar.Productions

/-!
Checks the Lean grammar against the parser's verdicts on a corpus written by
the ignored Rust test `grammar::write_lean_grammar_corpus`
(`.work/grammar-corpus.jsonl`). Each line is one part with its grammar tokens
and whether the Rust parser accepts it. A part the Lean recognizer accepts is
a `Sentence` by `recognize_sound`; this script reports every part where that
verdict and the parser's differ.
-/

open Lean Xsh.Syntax.Grammar

private def usage :=
  "Usage: lean --run formal/scripts/GrammarCorpus.lean CORPUS [--limit N]\n" ++
  "Exit 0 when the Lean recognizer and the parser agree on every part, 1 when they differ, 2 on a usage or file error."

private def fuel : Nat := 1000000000

private def decodeToken (json : Json) : Except String Tok := do
  let tag ← json.getArrVal? 0 >>= (·.getNat?)
  let keyword ← json.getArrVal? 1 >>= (·.getInt?)
  let text ← json.getArrVal? 2 >>= (·.getStr?)
  let glued ← json.getArrVal? 3 >>= (·.getBool?)
  let nextGlued ← json.getArrVal? 4 >>= (·.getBool?)
  let some tag := TokenTag.all[tag]? | throw s!"unknown token tag {tag}"
  let keyword ← if keyword < 0 then pure none else
    match Keyword.all[keyword.toNat]? with
    | some keyword => pure (some keyword)
    | none => throw s!"unknown keyword {keyword}"
  return { tag, keyword, text, glued, nextGlued }

private def decodeLine (line : String) : Except String (String × Bool × List Tok) := do
  let json ← Json.parse line
  let source ← json.getObjValAs? String "source"
  let accepted ← json.getObjValAs? Bool "accepted"
  let tokens ← json.getObjVal? "tokens" >>= (·.getArr?)
  let tokens ← tokens.toList.mapM decodeToken
  return (source, accepted, tokens)

private def check (path : String) (limit : Option Nat) : IO UInt32 := do
  let text ← IO.FS.readFile path
  let lines := (text.splitOn "\n").filter (· ≠ "")
  let lines := match limit with
    | some n => lines.take n
    | none => lines
  let mut agree := 0
  let mut differ : Array String := #[]
  for line in lines do
    match decodeLine line with
    | .error message => IO.eprintln s!"malformed corpus line: {message}"; return 2
    | .ok (source, accepted, tokens) =>
      let lean := recognize binaryOperators (Input.ofList grammar tokens) fuel
      if lean == accepted then agree := agree + 1
      else differ := differ.push s!"{source}: parser {accepted}, Lean {lean}"
  IO.println s!"\{\"parts\":{lines.length},\"agree\":{agree},\"differ\":{differ.size}}"
  for entry in differ.toList.take 20 do IO.eprintln entry
  return if differ.isEmpty then 0 else 1

def main (args : List String) : IO UInt32 := do
  match args with
  | ["--help"] | ["-h"] => IO.println usage; return 0
  | [path] => check path none
  | [path, "--limit", n] =>
    match n.toNat? with
    | some n => check path (some n)
    | none => IO.eprintln usage; return 2
  | _ => IO.eprintln usage; return 2
