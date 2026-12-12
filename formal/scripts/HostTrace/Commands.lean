import Xsh.Host.Command
import Xsh.Host.CommandOutput
import scripts.HostTrace.Decode
import scripts.HostTrace.Argv

/-!
Section 10 cases. Every case's model may name a check-time diagnostic,
`{"diagnostic": "check.module-command-syntax"}`: the run then ends with status 2 and
reports that code. Otherwise the section's facet states what the definitions
compute and the checker compares it with the recorded run:

- 10.1 `{"head": "module", "next": "argument"}`: `Xsh.Host.Command.classify`.
  A command or an expression runs (status 0); a rejection reports its code.
- 10.2 `{"target": ..., "args": [{"word": [{"text": "-j"}, {"interp": {"int": 4}}]},
  {"splice": ...}, {"typed": ...}], "typed": true}`: the first launch has the
  vector `Xsh.Host.Command.arguments` gives, or nothing starts.
- 10.3 `{"writes": [{"print": [{"str": "a"}]}, {"eprint": [...]},
  {"write": "stdout", "text": "x", "flush": false}, {"child": "stdout", "text": "y\n"}]}`:
  stdout and stderr are `Xsh.Host.CommandOutput.render`.
-/

namespace HostTrace.Commands

open Lean Xsh.Host

/-! ## Shared -/

def checkDiagnostic (case : Case) (code : String) : Except String Unit := do
  unless case.observation.diagnostics.contains code do
    throw s!"expected diagnostic {code}, got {case.observation.diagnostics}"
  unless case.observation.exitCode == 2 do
    throw s!"a check failure ends with 2, not {case.observation.exitCode}"

def expectOutput (case : Case) (stdout stderr : Bytes) : Except String Unit := do
  unless case.observation.stdout == stdout do
    throw s!"stdout {repr (String.fromUTF8! (ByteArray.mk case.observation.stdout.toArray))}, expected {repr (String.fromUTF8! (ByteArray.mk stdout.toArray))}"
  unless case.observation.stderr == stderr do
    throw s!"stderr {repr (String.fromUTF8! (ByteArray.mk case.observation.stderr.toArray))}, expected {repr (String.fromUTF8! (ByteArray.mk stderr.toArray))}"

def lines (items : List String) : Bytes := utf8 (String.join (items.map (· ++ "\n")))

def bytesText (bytes : Bytes) : String := String.fromUTF8! (ByteArray.mk bytes.toArray)

def textField (json : Json) (field : String) : Except String Bytes := do
  match json.getObjValAs? String field with
  | .ok text => return utf8 text
  | .error _ => hexField json (field ++ "Hex")

def withDiagnostic (case : Case) (check : Case → Except String Unit) : Except String Unit :=
  match case.model.getObjValAs? String "diagnostic" with
  | .ok code => checkDiagnostic case code
  | .error _ => check case

/-! ## 10.1 -/

def decodeHead : String → Except String Command.Head
  | "core" => pure .coreCommand | "run" => pure .runForm | "module" => pure .moduleApi
  | "proc" => pure .userProc | "other" => pure .other
  | other => throw s!"unknown head {other}"

def decodeNext : String → Except String Command.Next
  | "pipe" => pure .pipe | "binop" => pure .binaryOp | "argument" => pure .argument
  | "call" => pure .call | "end" => pure .statementEnd
  | other => throw s!"unknown next {other}"

def checkStatement (case : Case) : Except String Unit := do
  let statement :=
    match case.model.getObjValAs? String "declaration" with
    | .ok name => pure ((Command.declarationCheck name).map Command.Statement.rejected
        |>.getD .expression)
    | .error _ => do
      return Command.classify (← decodeHead (← case.model.getObjValAs? String "head"))
        (← decodeNext (← case.model.getObjValAs? String "next"))
  match ← statement with
  | .rejected code => checkDiagnostic case code
  | _ =>
    unless case.observation.exitCode == 0 do
      throw s!"a command or expression runs, but the case ended with {case.observation.exitCode}"

def checkStatements (case : Case) : Except String Unit := withDiagnostic case checkStatement

/-! ## 10.2 -/

def decodePart (json : Json) : Except String Command.Part := do
  match json.getObjVal? "interp", json.getObjVal? "display" with
  | .ok value, _ => return .interp (← Argv.decodeValue value)
  | _, .ok text => return .display (← text.getStr?)
  | _, _ => return .text (← textField json "text")

def decodeArgSyntax (json : Json) : Except String Command.ArgSyntax := do
  match json.getObjVal? "word", json.getObjVal? "splice", json.getObjVal? "typed" with
  | .ok parts, _, _ => return .word (← (← parts.getArr?).toList.mapM decodePart)
  | _, .ok value, _ => return .splice (← Argv.decodeValue value)
  | _, _, .ok value => return .typed (← Argv.decodeValue value)
  | _, _, _ => throw s!"unknown argument {json.compress}"

def checkArguments (case : Case) : Except String Unit := do
  let target ← Argv.decodeTarget (← case.model.getObjVal? "target")
  let written ← (← case.model.getObjValAs? (Array Json) "args").toList.mapM decodeArgSyntax
  let typed ← case.model.getObjValAs? Bool "typed"
  let observed := launches case.observation.events
  let expected : Except Xsh.Host.Argv.Rejection (Bytes × List Bytes) := do
    let items ← Command.arguments written
    let (first, vector) ← Xsh.Host.Argv.command target []
    return (first, vector ++ items)
  match expected with
  | .ok (expectedTarget, expectedArgv) =>
    match observed with
    | [] => throw "no launch, but the arguments convert"
    | launch :: _ =>
      unless launch.target == expectedTarget do
        throw s!"target {repr launch.target}, expected {repr expectedTarget}"
      unless launch.argv == expectedArgv do
        throw s!"argv {repr launch.argv}, expected {repr expectedArgv}"
  | .error rejection =>
    unless observed.isEmpty do
      throw s!"{repr rejection}, but a process started"
    let ending := Argv.expectedEnding typed rejection
    unless case.observation.exitCode == ending.code do
      throw s!"{repr rejection} should end with {ending.code}, not {case.observation.exitCode}"

def checkArgumentList (case : Case) : Except String Unit := withDiagnostic case checkArguments

/-! ## 10.3 -/

def decodeShown (json : Json) : Except String CommandOutput.Shown := do
  match json.getObjVal? "str", json.getObjVal? "int", json.getObjVal? "uint",
      json.getObjVal? "displayed", json.getObjVal? "bool", json.getObjVal? "path",
      json.getObjVal? "wire" with
  | .ok v, _, _, _, _, _, _ => return .str (← v.getStr?)
  | _, .ok v, _, _, _, _, _ => return .int (← v.getInt?)
  | _, _, .ok v, _, _, _, _ => return .uint (← v.getNat?)
  | _, _, _, .ok v, _, _, _ => return .displayed (← v.getStr?)
  | _, _, _, _, .ok v, _, _ => return .bool (← v.getBool?)
  | _, _, _, _, _, .ok v, _ => return .path (← v.getStr?)
  | _, _, _, _, _, _, .ok v => return .wire (← v.getStr?)
  | _, _, _, _, _, _, _ => throw s!"unknown shown value {json.compress}"

def decodeStream : String → Except String CommandOutput.Stream
  | "stdout" => pure .stdout | "stderr" => pure .stderr
  | other => throw s!"unknown stream {other}"

def decodeWrite (json : Json) : Except String CommandOutput.Write := do
  let flush := (json.getObjValAs? Bool "flush").toOption.getD false
  match json.getObjVal? "print", json.getObjVal? "eprint", json.getObjVal? "write",
      json.getObjVal? "child" with
  | .ok args, _, _, _ =>
    return .script .stdout (CommandOutput.printBytes (← (← args.getArr?).toList.mapM decodeShown)) flush
  | _, .ok args, _, _ =>
    return .script .stderr (CommandOutput.printBytes (← (← args.getArr?).toList.mapM decodeShown)) flush
  | _, _, .ok stream, _ => return .script (← decodeStream (← stream.getStr?)) (← textField json "text") flush
  | _, _, _, .ok stream => return .child (← decodeStream (← stream.getStr?)) (← textField json "text")
  | _, _, _, _ => throw s!"unknown write {json.compress}"

def checkOutput (case : Case) : Except String Unit := do
  let writes ← (← case.model.getObjValAs? (Array Json) "writes").toList.mapM decodeWrite
  let streams := CommandOutput.render writes
  expectOutput case streams.stdout streams.stderr

def checkOutputs (case : Case) : Except String Unit := withDiagnostic case checkOutput

end HostTrace.Commands
