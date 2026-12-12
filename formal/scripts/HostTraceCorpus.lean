import scripts.HostTrace.Decode
import scripts.HostTrace.Argv
import scripts.HostTrace.ExitStatus
import scripts.HostTrace.Processes

/-!
Checks the host trace corpus against the Lean definitions of sections 10 to
14. Each argument is a `formal/corpus/host/*.jsonl` file of cases recorded
from the runtime by `formal/corpus/host/record.xsh`. Each case names its
section, and the checker for that section compares the recorded observation
with what the definitions say. Prints the number of cases and every case that
differs; exits 1 when any differs or a section has no checker, 2 on a usage or
file error.
-/

open HostTrace

/-- The checker for each section. A section's checker is in `scripts/HostTrace/`. -/
def checkers : List (String × (Case → Except String Unit)) := [
  ("11.1", Processes.check),
  ("11.2", Processes.check),
  ("11.3", Processes.check),
  ("11.5", Processes.check),
  ("11.6", Processes.check),
  ("11.7", Processes.check),
  ("11.8", Processes.check),
  ("11.9", Processes.check),
  ("11.4", Argv.check),
  ("12.3", ExitStatus.check)
]

def checkCase (case : Case) : Except String Unit :=
  match checkers.lookup case.sectionId with
  | some check => check case
  | none => throw s!"no checker for section {case.sectionId}"

def main (arguments : List String) : IO UInt32 := do
  if arguments.isEmpty then
    IO.eprintln "Usage: host-trace-corpus CORPUS.jsonl..."
    return 2
  let mut total := 0
  let mut failed := 0
  for file in arguments do
    let text ← try IO.FS.readFile file catch error => do
      IO.eprintln s!"{file}: {error}"
      return 2
    for line in text.splitOn "\n" do
      if line.all Char.isWhitespace then continue
      total := total + 1
      match decodeCase line with
      | .error message =>
        failed := failed + 1
        IO.println s!"FAIL {file}: {message}"
      | .ok case =>
        if let .error message := checkCase case then
          failed := failed + 1
          IO.println s!"FAIL {case.name}: {message}"
  IO.println s!"{total} cases, {total - failed} agree, {failed} differ"
  return if failed == 0 then 0 else 1
