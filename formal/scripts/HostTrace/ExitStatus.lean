import Xsh.Host.ExitStatus
import scripts.HostTrace.Decode

/-!
Section 12.3 cases: the model names the ending, as in
`{"ending": "script", "status": 7}`, and the recorded exit status must be its code.
-/

namespace HostTrace.ExitStatus

open Lean Xsh.Host.ExitStatus

def check (case : Case) : Except String Unit := do
  let name ← case.model.getObjValAs? String "ending"
  let argument := (case.model.getObjValAs? Nat "status").toOption
  let some ending := Ending.ofName? name argument
    | throw s!"unknown ending {name}"
  unless case.observation.exitCode == ending.code do
    throw s!"exit status {case.observation.exitCode}, but {name} is {ending.code}"

end HostTrace.ExitStatus
