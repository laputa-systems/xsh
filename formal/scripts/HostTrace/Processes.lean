import Xsh.Host.Argv
import Xsh.Host.Process
import Xsh.Host.ExitStatus
import scripts.HostTrace.Decode

/-!
Section 11.1 to 11.3 cases. Each model names what it checks:

* `"check": "outcome"`: one run form, as `{"form": "text", "position":
  "value", "accept": [null, [0, 1]], "caught": true}`. The recorded segment
  ends (the `pipeline.segment.end` events, or the `run.end` of a lone
  command) are the input; `Xsh.Host.Process` decides whether the form fails
  and with which `ProcessError`, and the recorded error and exit status must
  agree. `accept` has one entry per segment; `setup` names why a target that
  never ran failed (`not-found` by default); `never` names a failure that ends
  the run before it completes (`timeout`); `prints: "success"` says the case
  prints `status.success`.
* `"check": "order"`: the operands of a run form, each printing its tag when
  it evaluates: `{"segments": [{"options": ["timeout"], "env": ["A"],
  "rest": ["arg", "redirection"]}], "rejects": "0:arg:0"}`. Tags are
  `SEGMENT:option:NAME`, `SEGMENT:env:NAME`, `SEGMENT:target`,
  `SEGMENT:arg:N` and `SEGMENT:redirection:N`. Stdout must be the tags
  `Xsh.Host.Process.evaluate` lists, one per line, and a rejected operand
  starts nothing.
* `"check": "accept"`: a dynamic `--accept` list, `{"codes": [0, 300]}`:
  `validateAccept` decides whether the form starts.
* `"check": "try"`: `try` before a form, `{"form": "status"}`: a form that
  does not take `try` is `check.try-result`.
* `"check": "cpumax"`: `--cpumax` on segment `{"segment": 1}` of a pipeline:
  any segment but the first is `check.pipeline-cpumax`.
-/

namespace HostTrace.Processes

open Lean Xsh.Host Xsh.Host.Process Xsh.Host.ExitStatus

def formOf : String → Except String Form
  | "run" => pure .run | "status" => pure .status | "text" => pure .text
  | "bytes" => pure .bytes | "capture-text" => pure .captureText
  | "capture-bytes" => pure .captureBytes | "stream-text" => pure .streamText
  | "stream-bytes" => pure .streamBytes
  | other => throw s!"unknown form {other}"

def positionOf : String → Except String Position
  | "value" => pure .value | "statement" => pure .statement
  | other => throw s!"unknown position {other}"

def setupOf : String → Except String Setup
  | "not-found" => pure .notFound | "permission-denied" => pure .permissionDenied
  | "exec-format" => pure .execFormat
  | other => throw s!"unknown setup failure {other}"

def failureOfName : String → Except String Failure
  | "timeout" => pure .timeout | "canceled" => pure .canceled
  | "capture-limit" => pure .captureLimit | "decoding" => pure .decoding
  | other => throw s!"unknown failure {other}"

/-- The variant of a recorded error: the runtime's error kind, or the variant's name. -/
def errorOf : String → ProcessError
  | "not-found" | "NotFound" => .notFound
  | "permission-denied" | "not-executable" | "PermissionDenied" => .permissionDenied
  | "nonzero-exit" | "NonzeroExit" => .nonzeroExit
  | "unexpected-exit" | "UnexpectedExit" => .unexpectedExit
  | "signal" | "Signal" => .signal
  | "timeout" | "Timeout" => .timeout
  | "canceled" | "Canceled" => .canceled
  | "capture-limit" | "CaptureLimit" => .captureLimit
  | "invalid-utf8" | "InvalidUtf8" => .invalidUtf8
  | "pipeline-failure" | "PipelineFailure" => .pipelineFailure
  | "exec-failure" | "exec-format" | "ExecFailure" => .execFailure
  | "spawn" | "Spawn" => .spawn
  | "io" | "Io" => .io
  | "redirection" | "Redirection" => .redirection
  | "nul-target" | "empty-command" | "InvalidTarget" => .invalidTarget
  | _ => .unknown

/-- The variant a failure that is not a completion is reported as. -/
def interruption : Failure → Option ProcessError
  | .timeout => some .timeout
  | .canceled => some .canceled
  | .captureLimit => some .captureLimit
  | .decoding => some .invalidUtf8
  | _ => none

/-- The segment statuses and the error of the run form in a trace: the
pipeline's when it has one, else the last `run.end`. -/
def recorded (events : List Event) : List ChildStatus × Option String :=
  let segments := events.filterMap fun
    | .pipelineSegmentEnd index (some status) => some (index, status)
    | _ => none
  let pipelineError := events.findSome? fun
    | .pipelineExit error => some error
    | _ => none
  match pipelineError with
  | some error =>
    ((segments.toArray.qsort (fun a b => a.1 < b.1)).toList.map Prod.snd, error)
  | none =>
    match events.reverse.findSome? (fun | .runEnd status error => some (status, error) | _ => none) with
    -- A run that never started ends with an error and no status.
    | some (none, some error) => ([.notExecuted], some error)
    | some (status, error) => (status.toList, error)
    | none => ([], none)

def toEnding (setup : Setup) : ChildStatus → SegmentEnd
  | .exited code => .exited code
  | .signaled signal => .signaled signal
  | .notExecuted => .setupFailed setup

def decodeAccept (json : Json) : Except String Accept :=
  match json with
  | .null => pure none
  | _ => do return some (← (← json.getArr?).toList.mapM fun code => code.getNat?)

def checkOutcome (case : Case) : Except String Unit := do
  let model := case.model
  let form ← formOf (← model.getObjValAs? String "form")
  let position ← positionOf (← model.getObjValAs? String "position")
  let setup ← match model.getObjValAs? String "setup" with
    | .ok name => setupOf name
    | .error _ => pure .notFound
  let accepts ← match model.getObjVal? "accept" with
    | .ok json => (← json.getArr?).toList.mapM decodeAccept
    | .error _ => pure []
  let caught := (model.getObjValAs? Bool "caught").toOption.getD false
  let (statuses, error) := recorded case.observation.events
  let segments := statuses.zipIdx.map fun (status, index) =>
    ({ ending := toEnding setup status, accept := (accepts[index]?).getD none } : Segment)
  let accepting := accepts.any Option.isSome
  let failure ← match model.getObjValAs? String "never" with
    | .ok name => some <$> failureOfName name
    | .error _ =>
      if segments.isEmpty then throw "no segment ended" else pure (failureOf segments)
  let fails := failure.any (failsOn form position accepting)
  if fails then
    let some failure := failure | throw "unreachable"
    let expected := (interruption failure).orElse fun _ => completionError segments
    let some text := error | throw s!"expected {repr expected}, but no error was recorded"
    unless some (errorOf text) == expected do
      throw s!"recorded error {text}, expected {repr expected}"
    let code := if caught then 0 else Ending.runtimeFailure.code
    unless case.observation.exitCode == code do
      throw s!"exit status {case.observation.exitCode}, expected {code}"
    -- An uncaught pipeline failure names its segment in the diagnostic.
    if let some (index, _) := reported segments then
      if !caught && segments.length > 1 && failure == .unsuccessful then
        let stderr := String.fromUTF8? ⟨case.observation.stderr.toArray⟩ |>.getD ""
        unless (stderr.splitOn s!"pipeline segment {index} ").length > 1 do
          throw s!"the failure should name pipeline segment {index}"
  else
    if let some text := error then
      throw s!"recorded error {text}, but the form does not fail"
    unless case.observation.exitCode == 0 do
      throw s!"exit status {case.observation.exitCode}, but the form does not fail"
  if (model.getObjValAs? String "prints").toOption == some "success" then
    let expected := utf8 s!"{statusSuccess segments}\n"
    unless case.observation.stdout == expected do
      throw s!"stdout {repr case.observation.stdout}, expected status.success {statusSuccess segments}"

/-- The tag a case prints when an operand of segment `segment` evaluates. -/
def tag (segment : Nat) : Operand → String
  | .option name => s!"{segment}:option:{name}"
  | .env name => s!"{segment}:env:{name}"
  | .target => s!"{segment}:target"
  | .arg index => s!"{segment}:arg:{index}"
  | .redirection index => s!"{segment}:redirection:{index}"

/-- Numbers the arguments and redirections of a segment as written. -/
def numberRest (kinds : List String) : Except String (List Operand) :=
  go 0 0 kinds
where
  go (args redirections : Nat) : List String → Except String (List Operand)
    | [] => pure []
    | "arg" :: rest => (Operand.arg args :: ·) <$> go (args + 1) redirections rest
    | "redirection" :: rest =>
      (Operand.redirection redirections :: ·) <$> go args (redirections + 1) rest
    | other :: _ => throw s!"unknown operand {other}"

def checkOrder (case : Case) : Except String Unit := do
  let segments ← (← case.model.getObjValAs? (Array Json) "segments").toList.mapM fun json => do
    return ({
      options := (← json.getObjValAs? (Array String) "options").toList
      env := (← json.getObjValAs? (Array String) "env").toList
      rest := ← numberRest (← json.getObjValAs? (Array String) "rest").toList
    } : Operands)
  let rejects := (case.model.getObjValAs? String "rejects").toOption
  let converts := fun ((segment, operand) : Nat × Operand) => some (tag segment operand) != rejects
  let (evaluated, starts) := evaluate converts segments
  let expected := evaluated.map fun (segment, operand) => tag segment operand
  let printed := (String.fromUTF8? ⟨case.observation.stdout.toArray⟩ |>.getD "").splitOn "\n"
    |>.filter (· ≠ "")
  unless printed == expected do
    throw s!"operands evaluated {printed}, expected {expected}"
  let launched := !(launches case.observation.events).isEmpty
  if starts then
    unless launched do throw "every operand converted, but nothing started"
  else
    if launched then throw s!"{rejects.getD ""} was rejected, but a process started"
    unless case.observation.exitCode == Ending.runtimeFailure.code do
      throw s!"exit status {case.observation.exitCode}, expected a runtime failure"

def checkAccept (case : Case) : Except String Unit := do
  let codes ← (← case.model.getObjValAs? (Array Json) "codes").toList.mapM Json.getInt?
  let launched := !(launches case.observation.events).isEmpty
  match validateAccept codes with
  | .ok _ =>
    unless launched do throw "the list is valid, but nothing started"
  | .error reason =>
    if launched then throw s!"{repr reason}, but a process started"
    unless case.observation.exitCode == Ending.runtimeFailure.code do
      throw s!"exit status {case.observation.exitCode}, expected a runtime failure"

def checkTry (case : Case) : Except String Unit := do
  let form ← formOf (← case.model.getObjValAs? String "form")
  let rejected := case.observation.diagnostics.contains "check.try-result"
  if form.takesTry then
    if rejected then throw "check.try-result, but the form takes try"
  else
    unless rejected do throw "the form does not take try, but check.try-result was not reported"
    unless case.observation.exitCode == Ending.rejected.code do
      throw s!"exit status {case.observation.exitCode}, expected a rejection"

def checkCpuMax (case : Case) : Except String Unit := do
  let segment ← case.model.getObjValAs? Nat "segment"
  let rejected := case.observation.diagnostics.contains "check.pipeline-cpumax"
  if cpuMaxAllowed segment then
    if rejected then throw "check.pipeline-cpumax on the first segment"
  else
    unless rejected do throw s!"--cpumax on segment {segment} was not rejected"

def check (case : Case) : Except String Unit := do
  match ← case.model.getObjValAs? String "check" with
  | "outcome" => checkOutcome case
  | "order" => checkOrder case
  | "accept" => checkAccept case
  | "try" => checkTry case
  | "cpumax" => checkCpuMax case
  | other => throw s!"unknown check {other}"

end HostTrace.Processes
