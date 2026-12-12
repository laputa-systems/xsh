import Xsh.Host.SignalShutdown
import Xsh.Host.SignalNames
import Xsh.Host.SignalCapture
import scripts.HostTrace.Decode

/-!
Sections 12.1 and 12.2 cases. The model lists the machine's inputs as the
script sees them, the ending the script reaches when no signal changes it,
and whether cleanup fails, as in

    {"inputs": ["arm USR1", "arrive USR1", "checkpoint", "hook-end finished"],
     "ending": "success"}

Inputs are `arm NAME`, `arrive NAME`, `decide ENDING [STATUS]`, `checkpoint`,
`budget-spent`, `hook-end finished`, `hook-end exit STATUS` and
`hook-end failed`; endings are spelled as for 12.3. The checker runs
`Xsh.Host.SignalShutdown.run` and compares its events with the recorded signal
events, and `finalEnding` with the recorded exit status. Cases with a
`diagnostic` instead of inputs are check-time rejections: the run must report
that code and exit 2. A `stdout` field, when present, must equal the output.

Capture cases name the signals given to `unix.signal_setup`, the signals
that arrive, and how many times the script calls `unix.take_signals()`,
printing each result joined with `,` on its own line:

    {"capture": ["USR2", "USR1"], "arrivals": ["USR1"], "takes": 2}
-/

namespace HostTrace.Signals

open Lean Xsh.Host Xsh.Host.ExitStatus Xsh.Host.SignalNames Xsh.Host.SignalShutdown
open Xsh.Host.SignalCapture (Capture)

def hookName (text : String) : Except String HookName :=
  match canonical? text.toList with
  | some name => pure name
  | none => throw s!"unknown hook signal {text}"

def ending (name : String) (argument : Option Nat) : Except String Ending :=
  match Ending.ofName? name argument with
  | some ending => pure ending
  | none => throw s!"unknown ending {name}"

def input (text : String) : Except String Input := do
  match text.splitOn " " with
  | ["arm", name] => return .arm (← hookName name)
  | ["arrive", name] => return .arrive (← hookName name)
  | ["decide", name] => return .decide (← ending name none)
  | ["decide", name, status] => return .decide (← ending name status.toNat?)
  | ["checkpoint"] => return .checkpoint
  | ["budget-spent"] => return .budgetSpent
  | ["hook-end", "finished"] => return .hookEnd .finished
  | ["hook-end", "failed"] => return .hookEnd .failed
  | ["hook-end", "exit", status] =>
    match status.toNat? with
    | some value =>
      if h : value < 256 then return .hookEnd (.exit ⟨value, h⟩ false)
      else throw s!"exit status {value} out of range"
    | none => throw s!"bad exit status {status}"
  | _ => throw s!"unknown input {text}"

def names (model : Json) (field : String) : Except String (List HookName) := do
  (← model.getObjValAs? (Array String) field).toList.mapM hookName

def textOf (number : Nat) : String :=
  match HookName.all.find? (·.number == number) with
  | some name => name.text
  | none => toString number

/-- The output of a capture case: each take's signals, joined, one take per line. -/
def captureOutput (capture : List HookName) (arrivals : List HookName) (takes : Nat) :
    Except String String := do
  let some installed := (Capture.setup (capture.map HookName.number)).toOption
    | throw "the model's capture is refused"
  let arrived := arrivals.foldl (fun state name => state.arrive name.number) installed
  let rec drain : Nat → Capture → List String
    | 0, _ => []
    | n + 1, state =>
      let (taken, next) := state.take
      ",".intercalate (taken.map textOf) :: drain n next
  return String.join ((drain takes arrived).map (· ++ "\n"))

def checkStdout (case : Case) (expected : String) : Except String Unit := do
  unless case.observation.stdout == (expected.toUTF8.toList) do
    throw s!"stdout differs from {repr expected}"

def check (case : Case) : Except String Unit := do
  if let .ok expected := case.model.getObjValAs? String "stdout" then
    checkStdout case expected
  if case.model.getObjVal? "capture" |>.toOption |>.isSome then
    let takes ← case.model.getObjValAs? Nat "takes"
    checkStdout case (← captureOutput (← names case.model "capture") (← names case.model "arrivals") takes)
    unless case.observation.exitCode == 0 do
      throw s!"exit status {case.observation.exitCode}, but a capture case succeeds"
    return
  if let .ok code := case.model.getObjValAs? String "diagnostic" then
    unless case.observation.diagnostics.contains code do
      throw s!"expected diagnostic {code}, got {case.observation.diagnostics}"
    unless case.observation.exitCode == Ending.rejected.code do
      throw s!"a rejected script exits 2, got {case.observation.exitCode}"
    return
  let inputs ← (← case.model.getObjValAs? (Array String) "inputs").toList.mapM input
  let scriptEnding ← ending (← case.model.getObjValAs? String "ending")
    (case.model.getObjValAs? Nat "status").toOption
  let cleanupFailed := (case.model.getObjValAs? Bool "cleanup-failed").toOption.getD false
  let (state, events) := run {} inputs
  let recorded := signalEvents case.observation.events
  unless recorded == events do
    throw s!"signal events {repr recorded}, but the model emits {repr events}"
  let expected := (finalEnding state scriptEnding cleanupFailed).code
  unless case.observation.exitCode == expected do
    throw s!"exit status {case.observation.exitCode}, but the model ends with {expected}"

end HostTrace.Signals
