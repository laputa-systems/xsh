import Xsh.Host.Argv
import Xsh.Host.ExitStatus
import scripts.HostTrace.Decode

/-!
Section 11.4 cases. The model states the target and arguments of one run form
as argv conversion sees them, and whether their types are known at check time:

    {"target": {"single": {"str": "true"}},
     "args": [{"word": {"str": "a b"}}, {"splice": {"list": [{"int": 1}]}}],
     "typed": true}

When `Xsh.Host.Argv.command` converts them, the first launch in the trace has
that target and vector. When it rejects them, nothing starts: a rejected kind
of value or a list in a word is a check failure where the types are known
(`typed`) and a runtime failure otherwise, and a NUL or an empty vector is a
runtime failure.
-/

namespace HostTrace.Argv

open Lean Xsh.Host Xsh.Host.Argv Xsh.Host.ExitStatus

private def kindOf : String → Except String Kind
  | "null" => pure .null | "bytes" => pure .bytes | "record" => pure .record
  | "map" => pure .map | "result" => pure .result | "status" => pure .status
  | "error" => pure .error | "handle" => pure .handle | "callable" => pure .callable
  | "unit" => pure .unit
  | other => throw s!"unknown kind {other}"

partial def decodeValue (json : Json) : Except String Value := do
  match json.getObjVal? "str", json.getObjVal? "path", json.getObjVal? "int",
      json.getObjVal? "uint", json.getObjVal? "bool", json.getObjVal? "list",
      json.getObjVal? "rejected" with
  | .ok text, _, _, _, _, _, _ => return .str (← text.getStr?)
  | _, .ok hex, _, _, _, _, _ => return .path (← hexBytes (← hex.getStr?))
  | _, _, .ok value, _, _, _, _ => return .int (← value.getInt?)
  | _, _, _, .ok value, _, _, _ => return .uint (← value.getNat?)
  | _, _, _, _, .ok value, _, _ => return .bool (← value.getBool?)
  | _, _, _, _, _, .ok items, _ => return .list (← (← items.getArr?).toList.mapM decodeValue)
  | _, _, _, _, _, _, .ok kind => return .rejected (← kindOf (← kind.getStr?))
  | _, _, _, _, _, _, _ => throw s!"unknown value {json.compress}"

def decodeArg (json : Json) : Except String Arg := do
  match json.getObjVal? "word", json.getObjVal? "standalone", json.getObjVal? "splice" with
  | .ok value, _, _ => return .word (← decodeValue value)
  | _, .ok value, _ => return .standalone (← decodeValue value)
  | _, _, .ok value => return .splice (← decodeValue value)
  | _, _, _ => throw s!"unknown argument {json.compress}"

def decodeTarget (json : Json) : Except String Target := do
  match json.getObjVal? "single", json.getObjVal? "vector" with
  | .ok value, _ => return .single (← decodeValue value)
  | _, .ok value => return .vector (← decodeValue value)
  | _, _ => throw s!"unknown target {json.compress}"

/-- How a rejection must show: as a check failure or a runtime failure. -/
def expectedEnding (typed : Bool) : Rejection → Ending
  | .kind _ | .list | .notAList => if typed then .rejected else .runtimeFailure
  | .nul | .emptyTarget => .runtimeFailure

def check (case : Case) : Except String Unit := do
  let target ← decodeTarget (← case.model.getObjVal? "target")
  let arguments ← (← case.model.getObjValAs? (Array Json) "args").toList.mapM decodeArg
  let typed ← case.model.getObjValAs? Bool "typed"
  let observed := launches case.observation.events
  match command target arguments with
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
    let ending := expectedEnding typed rejection
    unless case.observation.exitCode == ending.code do
      throw s!"{repr rejection} should end with {ending.code}, not {case.observation.exitCode}"

end HostTrace.Argv
