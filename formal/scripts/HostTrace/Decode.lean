import Lean.Data.Json
import Xsh.Host.Trace

/-!
Decodes one line of the host trace corpus (`formal/corpus/host/*.jsonl`) into
a case: its name, its section, the model the case states, and the
`Xsh.Host.Observation` recorded from the runtime. `formal/corpus/host/record.xsh` writes
the lines; `docs/TESTING.md` (Host trace corpus) says how.
-/

namespace HostTrace

open Lean Xsh.Host

/-- One recorded case. -/
structure Case where
  name : String
  sectionId : String
  model : Json
  observation : Observation

private def hexDigit (char : Char) : Except String Nat :=
  if '0' ≤ char ∧ char ≤ '9' then pure (char.toNat - '0'.toNat)
  else if 'a' ≤ char ∧ char ≤ 'f' then pure (char.toNat - 'a'.toNat + 10)
  else throw s!"bad hex digit {char}"

/-- Lowercase hexadecimal text to bytes. -/
def hexBytes (text : String) : Except String Bytes := do
  let rec go : List Char → Except String Bytes
    | [] => pure []
    | high :: low :: rest => do
      let byte := (← hexDigit high) * 16 + (← hexDigit low)
      return (UInt8.ofNat byte) :: (← go rest)
    | [_] => throw "odd hex length"
  go text.toList

def hexField (json : Json) (field : String) : Except String Bytes := do
  hexBytes (← json.getObjValAs? String field)

private def optStr (json : Json) (field : String) : Except String (Option String) :=
  match json.getObjVal? field with
  | .ok .null | .error _ => pure none
  | .ok value => some <$> value.getStr?

private def optNat (json : Json) (field : String) : Except String (Option Nat) :=
  match json.getObjVal? field with
  | .ok .null | .error _ => pure none
  | .ok value => some <$> value.getNat?

def decodeStatus (json : Json) : Except String (Option ChildStatus) := do
  match json with
  | .null => pure none
  | _ =>
    let kind ← json.getObjValAs? String "kind"
    match kind with
    | "exit" => return some (.exited (← json.getObjValAs? Nat "code"))
    | "signal" => return some (.signaled (← json.getObjValAs? Nat "code"))
    | "exec" => return some .notExecuted
    | other => throw s!"unknown status kind {other}"

/-- A launch event. The trace lists the arguments after `argv[0]`; the child's
`argv[0]` is the target as written (11.1), so it leads the decoded vector. -/
def decodeLaunch (json : Json) : Except String Launch := do
  let target ← hexField json "target"
  let arguments ← (← json.getObjValAs? (Array String) "argv").toList.mapM hexBytes
  let env ← (← json.getObjValAs? (Array Json) "env").toList.mapM fun entry => do
    return { name := ← hexField entry "name", value := ← hexField entry "value" }
  return { target, argv := target :: arguments, cwd := ← hexField json "cwd", env }

private def statusField (json : Json) : Except String (Option ChildStatus) :=
  match json.getObjVal? "status" with
  | .ok value => decodeStatus value
  | .error _ => pure none

def decodeEvent (json : Json) : Except String Event := do
  let kind ← json.getObjValAs? String "kind"
  match kind with
  | "run.start" => return .runStart (← decodeLaunch json)
  | "run.end" => return .runEnd (← statusField json) (← optStr json "error")
  | "spawn.start" =>
    return .spawnStart (← json.getObjValAs? Nat "handle") (← decodeLaunch json)
      (← json.getObjValAs? Bool "detached")
  | "wait.end" => return .waitEnd (← optNat json "handle") (← statusField json) (← optStr json "error")
  | "spawn.cancel" => return .spawnCancel (← json.getObjValAs? Nat "handle")
  | "pipeline.enter" => return .pipelineEnter (← json.getObjValAs? Nat "segments")
  | "pipeline.segment.start" =>
    return .pipelineSegmentStart (← json.getObjValAs? Nat "index") (← decodeLaunch json)
  | "pipeline.segment.end" =>
    return .pipelineSegmentEnd (← json.getObjValAs? Nat "index") (← statusField json)
  | "pipeline.exit" => return .pipelineExit (← optStr json "error")
  | "cwd.enter" => return .cwdEnter (← hexField json "path")
  | "cwd.exit" => return .cwdExit (← hexField json "path")
  | "signal.received" => return .signalReceived (← json.getObjValAs? String "signal")
  | "signal.hook.enter" => return .signalHookEnter (← json.getObjValAs? String "signal")
  | "signal.hook.exit" => return .signalHookExit (← json.getObjValAs? String "signal")
  | "signal.forward" => return .signalForward (← json.getObjValAs? String "signal")
  | "signal.escalate" => return .signalEscalate
  | "stream.enter" => return .streamEnter
  | "stream.exit" => return .streamExit
  | "stream.stage.enter" => return .streamStageEnter (← json.getObjValAs? String "stage")
  | "stream.stage.exit" => return .streamStageExit (← json.getObjValAs? String "stage")
  | "runtime.error" => return .runtimeError (← json.getObjValAs? String "error")
  | other => return .other other

def decodeCase (line : String) : Except String Case := do
  let json ← Json.parse line
  let events ← (← json.getObjValAs? (Array Json) "events").toList.mapM decodeEvent
  let diagnostics := (← json.getObjValAs? (Array String) "diagnostics").toList
  return {
    name := ← json.getObjValAs? String "case"
    sectionId := ← json.getObjValAs? String "section"
    model := ← json.getObjVal? "model"
    observation := {
      events
      stdout := ← hexField json "stdout"
      stderr := ← hexField json "stderr"
      exitCode := ← json.getObjValAs? Nat "exit"
      diagnostics
    }
  }

end HostTrace
