import Lean.Data.Json
import Xsh.Syntax.Diagnostic.Render

/-!
Checks the Rust diagnostic renderer against `Render.lean` on a corpus written
by the ignored Rust test `syntax::grammar::lean::tests::write_lean_diagnostic_corpus`
(`.work/diagnostic-corpus.jsonl`). Each line is one source with diagnostics
on it: the lexer, parser and documentation diagnostics of the source, and for
repository files and edge cases diagnostics whose labels are drawn from the
source's tokens and lines or put at its offsets. Each diagnostic comes with
what the Rust renderer prints for it without color, the machine span of each
label and of the diagnostic's own span, and the line says whether every
colored rendering shows the same text. This script reports every source where
`renderDiagnostic` or `machineSpan` gives something else, or where the colored
rendering differs.
-/

open Lean Xsh.Syntax.Diagnostic

private def usage :=
  "Usage: diagnostic-corpus CORPUS [--limit N]\n" ++
  "Exit 0 when the Lean renderer gives what the Rust renderer gives for every diagnostic, 1 when they differ, 2 on a usage or file error."

/-- The file name the corpus renders. -/
private def fileName : String := "corpus.xsh"

private def nat (json : Json) (index : Nat) : Except String Nat :=
  json.getArrVal? index >>= (·.getNat?)

private def optionalString (json : Json) : Except String (Option String) :=
  if json.isNull then pure none else some <$> json.getStr?

private def decodeSeverity : String → Except String Severity
  | "error" => pure .error
  | "warning" => pure .warning
  | "info" => pure .info
  | "note" => pure .note
  | other => throw s!"unknown severity {other}"

private def decodeLabel (json : Json) : Except String Label := do
  return { primary := ← json.getArrVal? 0 >>= (·.getBool?), start := ← nat json 1, stop := ← nat json 2,
           message := ← optionalString (← json.getArrVal? 3) }

private def decodeHint (json : Json) : Except String FixHint := do
  return { message := ← json.getArrVal? 0 >>= (·.getStr?),
           replacement := ← optionalString (← json.getArrVal? 1) }

private abbrev MachineSpan := Option (Nat × Nat × Nat × Nat)

private def decodeMachine (json : Json) : Except String MachineSpan := do
  if json.isNull then return none
  return some (← nat json 0, ← nat json 1, ← nat json 2, ← nat json 3)

private structure Recorded where
  diagnostic : Diagnostic
  machine : List MachineSpan
  spanMachine : MachineSpan
  rendered : String

private def decodeDiagnostic (json : Json) : Except String Recorded := do
  let list {α} (key : String) (f : Json → Except String α) : Except String (List α) := do
    (← json.getObjVal? key >>= (·.getArr?)).toList.mapM f
  let span ← match ← json.getObjVal? "span" with
    | .null => pure none
    | value => pure (some (← nat value 0, ← nat value 1))
  let diagnostic : Diagnostic := {
    severity := ← decodeSeverity (← json.getObjValAs? String "severity")
    code := ← optionalString (← json.getObjVal? "code")
    message := ← json.getObjValAs? String "message"
    span
    labels := ← list "labels" decodeLabel
    notes := ← list "notes" (·.getStr?)
    hints := ← list "hints" decodeHint }
  return { diagnostic, machine := ← list "machine" decodeMachine,
           spanMachine := ← decodeMachine (← json.getObjVal? "spanMachine"),
           rendered := ← json.getObjValAs? String "rendered" }

private def leanMachine (f : SourceText) (start stop : Nat) : MachineSpan :=
  (machineSpan f start stop).map fun (a, b) => (a.line, a.column, b.line, b.column)

/-- The first place where the Lean renderer and the recorded Rust renderer
differ for one diagnostic. -/
private def difference (f : SourceText) (recorded : Recorded) : Option String := Id.run do
  let d := recorded.diagnostic
  let rendered := renderDiagnostic fileName f d
  if rendered != recorded.rendered then
    let rust := recorded.rendered.splitOn "\n"
    let lean := rendered.splitOn "\n"
    for index in [0:max rust.length lean.length] do
      if rust[index]? != lean[index]? then
        return some s!"rendered line {index + 1}:\n  Rust: {repr rust[index]?}\n  Lean: {repr lean[index]?}"
  let machine := d.labels.map fun label => leanMachine f label.start label.stop
  if machine != recorded.machine then
    return some s!"label machine spans: Rust {recorded.machine}, Lean {machine}"
  let spanMachine := (d.span.map fun (start, stop) => leanMachine f start stop).join
  if spanMachine != recorded.spanMachine then
    return some s!"machine span: Rust {recorded.spanMachine}, Lean {spanMachine}"
  return none

private structure Counts where
  sources : Nat := 0
  diagnostics : Nat := 0
  labels : Nat := 0
  agree : Nat := 0
  differ : Nat := 0

/-- Checks one corpus line; the error is a malformed line. -/
private def checkLine (counts : Counts) (line : String) : ExceptT String IO Counts := do
  let json ← liftExcept (Json.parse line)
  let name ← liftExcept (json.getObjValAs? String "name")
  let source ← liftExcept (json.getObjValAs? String "source")
  let color ← liftExcept (json.getObjValAs? Bool "color")
  let diagnostics ← liftExcept ((← liftExcept (json.getObjVal? "diagnostics" >>= (·.getArr?))).toList.mapM
    decodeDiagnostic)
  let f := SourceText.of source.toUTF8
  let mut reason : Option String :=
    if color then none else some "the colored rendering shows other text"
  for recorded in diagnostics do
    if reason.isNone then reason := difference f recorded
  let counts := { counts with
    sources := counts.sources + 1
    diagnostics := counts.diagnostics + diagnostics.length
    labels := counts.labels + (diagnostics.map fun (r : Recorded) => r.diagnostic.labels.length).sum }
  match reason with
  | none => return { counts with agree := counts.agree + 1 }
  | some why =>
    if counts.differ < 20 then IO.println s!"{name}: {why}"
    return { counts with differ := counts.differ + 1 }
where
  liftExcept {α} (e : Except String α) : ExceptT String IO α := ExceptT.mk (pure e)

private partial def loop (handle : IO.FS.Handle) (limit : Option Nat) (counts : Counts) :
    IO (Except String Counts) := do
  if limit.any (· ≤ counts.sources) then return .ok counts
  let line ← handle.getLine
  if line.isEmpty then return .ok counts
  let line := if line.back == '\n' then String.ofList line.toList.dropLast else line
  if line.isEmpty then return ← loop handle limit counts
  match ← (checkLine counts line).run with
  | .error e => return .error e
  | .ok counts => loop handle limit counts

def main (args : List String) : IO UInt32 := do
  let (path, limit) ← match args with
    | [path] => pure (path, none)
    | [path, "--limit", n] => match n.toNat? with
      | some n => pure (path, some n)
      | none => IO.eprintln usage *> return ("", none)
    | _ => IO.eprintln usage *> return ("", none)
  if path.isEmpty then return 2
  let handle ← try IO.FS.Handle.mk path .read catch e => do
    IO.eprintln s!"cannot read {path}: {e}"
    return 2
  match ← loop handle limit {} with
  | .error e =>
    IO.eprintln s!"bad corpus line: {e}"
    return 2
  | .ok counts =>
    IO.println s!"\{\"sources\":{counts.sources},\"diagnostics\":{counts.diagnostics},\"labels\":{counts.labels},\"agree\":{counts.agree},\"differ\":{counts.differ}}"
    return if counts.differ == 0 then 0 else 1
