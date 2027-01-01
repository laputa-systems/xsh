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

Each line also records what the Rust lookaheads answer at every position of
the part. The definitions in `Lookahead.lean` must give the same answers, so
the hand-written Rust lookaheads are checked against them directly, not only
through the recognizer's verdict.
-/

open Lean Xsh.Syntax.Grammar

private def usage :=
  "Usage: lean --run formal/scripts/GrammarCorpus.lean CORPUS [--limit N]\n" ++
  "Exit 0 when the Lean recognizer and the parser agree on every part and the Lean and Rust lookaheads agree at every position, 1 when they differ, 2 on a usage or file error."

private def fuel : Nat := 1000000000

private def decodeToken (json : Json) : Except String Tok := do
  let fields ← json.getArr?
  if fields.size != 6 then throw s!"grammar token requires 6 fields, got {fields.size}"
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
  let nextLineBreak ← json.getArrVal? 5 >>= (·.getBool?)
  return { tag, keyword, text, glued, nextGlued, nextLineBreak }

private def decodeLine (line : String) : Except String (String × Bool × List Tok × String) := do
  let json ← Json.parse line
  let source ← json.getObjValAs? String "source"
  let accepted ← json.getObjValAs? Bool "accepted"
  let tokens ← json.getObjVal? "tokens" >>= (·.getArr?)
  let tokens ← tokens.toList.mapM decodeToken
  let lookaheads ← json.getObjValAs? String "lookaheads"
  return (source, accepted, tokens, lookaheads)

private def bit (value : Bool) : Char := if value then '1' else '0'

/-- The `Lookahead.lean` answers at the start of `ts`, in the corpus's
nine-character form. -/
private def lookaheadRecord (ts : List Tok) : List Char :=
  [bit (nameStatementMatches binaryOperators .expression ts),
   bit (nameStatementMatches binaryOperators .command ts),
   bit (nameStatementMatches binaryOperators .procCommand ts),
   bit (nameStatementMatches binaryOperators .context ts),
   bit (argumentStartsChain ts true),
   bit (argumentStartsChain ts false),
   (match contextScopeSuffix binaryOperators ts with
    | none => 'n'
    | some value => bit value),
   bit (runOptionGroupedBoundary (false, false) ts.head?),
   bit (runOptionGroupedBoundary (false, true) ts.head?)]

private def lookaheadNames : List String :=
  ["nameStatement expression", "nameStatement command", "nameStatement procCommand", "nameStatement context",
   "argumentStartsChain attached", "argumentStartsChain spaced", "contextScopeSuffix",
   "runOptionGroupedBoundary ordinary", "runOptionGroupedBoundary run-option"]

/-- The first position and lookahead where Lean and the recorded Rust answer
differ. -/
private def lookaheadDifference (tokens : List Tok) (recorded : List Char) : Option String := Id.run do
  if recorded.length != 9 * tokens.length then
    return some s!"{recorded.length} lookahead answers for {tokens.length} tokens"
  let mut rest := tokens
  let mut answers := recorded
  for position in [0:tokens.length] do
    let lean := lookaheadRecord rest
    let rust := answers.take 9
    for (name, l, r) in lookaheadNames.zip (lean.zip rust) do
      if l != r then return some s!"token {position}, {name}: Rust {r}, Lean {l}"
    rest := rest.drop 1
    answers := answers.drop 9
  return none

private def check (path : String) (limit : Option Nat) : IO UInt32 := do
  let text ← IO.FS.readFile path
  let lines := (text.splitOn "\n").filter (· ≠ "")
  let lines := match limit with
    | some n => lines.take n
    | none => lines
  let mut agree := 0
  let mut differ : Array String := #[]
  let mut positions := 0
  let mut lookaheadDiffer : Array String := #[]
  for line in lines do
    match decodeLine line with
    | .error message => IO.eprintln s!"malformed corpus line: {message}"; return 2
    | .ok (source, accepted, tokens, lookaheads) =>
      let lean := recognize binaryOperators (Input.ofList grammar tokens) fuel
      if lean == accepted then agree := agree + 1
      else differ := differ.push s!"{source}: parser {accepted}, Lean {lean}"
      positions := positions + tokens.length
      if let some difference := lookaheadDifference tokens lookaheads.toList then
        lookaheadDiffer := lookaheadDiffer.push s!"{source}: {difference}"
  IO.println (s!"\{\"parts\":{lines.length},\"agree\":{agree},\"differ\":{differ.size}," ++
    s!"\"lookahead_positions\":{positions},\"lookahead_differ\":{lookaheadDiffer.size}}")
  for entry in differ.toList.take 20 do IO.eprintln entry
  for entry in lookaheadDiffer.toList.take 20 do IO.eprintln entry
  return if differ.isEmpty && lookaheadDiffer.isEmpty then 0 else 1

def main (args : List String) : IO UInt32 := do
  match args with
  | ["--help"] | ["-h"] => IO.println usage; return 0
  | [path] => check path none
  | [path, "--limit", n] =>
    match n.toNat? with
    | some n => check path (some n)
    | none => IO.eprintln usage; return 2
  | _ => IO.eprintln usage; return 2
