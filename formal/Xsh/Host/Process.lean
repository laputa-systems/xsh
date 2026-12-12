import Xsh.Host.Trace
import Xsh.Host.Argv

/-!
Sections 11.1 to 11.3 of the reference: run forms, success and failure, and
run options.

External programs run only through a run form. `Form` lists them and
`Form.valueYield` says what each yields in value position; in statement
position every form discards what it yields, and plain `run` asserts success.
`Form.capturing` is every form but plain `run` and `run.status`: a capturing
form propagates a failed command as the same form followed by `?` does, and
only a capturing form may follow `try` (`check.try-result` otherwise). How a
run form's words end (`run_end`) is the grammar's.

A command's segments end as `SegmentEnd`. `accepted` is the `--accept` rule,
`excused` the `SIGPIPE` exception that keeps `cmd | head` usable, and
`rejected` the pipefail rule: a run fails when some segment is rejected, and
`reported` is the segment the error names. `failsOn` says which forms fail on
which `Failure` in which position, and `errorOf` which `ProcessError` variant
the failure is. `evaluate` is the evaluation order of a run form's operands
(11.3): a failing operand skips every later one and nothing starts.

The target and the vector the child receives are `Xsh.Host.Argv.command`
(11.1, 11.4). `formal/corpus/host/cases/processes/` holds the cases the
runtime is checked against (`scripts/HostTrace/Processes.lean`).
-/

namespace Xsh.Host.Process

open Xsh.Host

/-- The run forms of 11.1. -/
inductive Form where
  /-- `run cmd ...` -/
  | run
  /-- `run.status cmd ...` -/
  | status
  /-- `run.text cmd ...`: stdout as `Str`. -/
  | text
  /-- `run.bytes cmd ...`: stdout as `Bytes`. -/
  | bytes
  /-- `run.capture --text cmd ...`: `{status, stdout: Str, stderr: Str}`. -/
  | captureText
  /-- `run.capture --bytes cmd ...`: `{status, stdout: Bytes, stderr: Bytes}`. -/
  | captureBytes
  /-- `run.stream --text cmd ...`: `Stream[Str]` of stdout lines. -/
  | streamText
  /-- `run.stream --bytes cmd ...`: `Stream[Bytes]`. -/
  | streamBytes
  deriving DecidableEq, Repr

/-- Where a run form is written. -/
inductive Position where
  | value
  | statement
  deriving DecidableEq, Repr

/-- What a run form yields in value position. -/
inductive Yield where
  | status
  | str
  | bytes
  /-- `{status, stdout: Str, stderr: Str}` -/
  | captureText
  /-- `{status, stdout: Bytes, stderr: Bytes}` -/
  | captureBytes
  | streamStr
  | streamBytes
  deriving DecidableEq, Repr

/-- The value of each form in value position. In statement position a form's
value is discarded. -/
def Form.valueYield : Form → Yield
  | .run | .status => .status
  | .text => .str
  | .bytes => .bytes
  | .captureText => .captureText
  | .captureBytes => .captureBytes
  | .streamText => .streamStr
  | .streamBytes => .streamBytes

/-- A capturing form: every form but plain `run` and `run.status`. It fails the
enclosing function on a failed command exactly as the same form followed by
`?` does (the function must be able to fail, `check.try-context`, and the
propagation needs the `error` effect), and a `?` written after it adds
nothing (`lint.redundant-propagation`). -/
def Form.capturing : Form → Bool
  | .run | .status => false
  | _ => true

/-- `try` before a run form keeps its failure as a `Result` of what the form
yields and a `ProcessError`. Only a capturing form takes it; before plain
`run` or `run.status`, which yield a `Status`, it is `check.try-result`. -/
def Form.takesTry : Form → Bool := Form.capturing

/-- The text forms decode as UTF-8; the byte forms decode nothing. -/
def Form.decodesText : Form → Bool
  | .text | .captureText | .streamText => true
  | _ => false

/-- Why a target could not start: it was not found, not accessible or
executable, or its format is not one the host executes (`exec-format`; XSH
never hands it to a shell). -/
inductive Setup where
  | notFound
  | permissionDenied
  | execFormat
  deriving DecidableEq, Repr

/-- How one segment of a run form ended. -/
inductive SegmentEnd where
  | exited (code : Nat)
  | signaled (signal : Nat)
  | setupFailed (reason : Setup)
  deriving DecidableEq, Repr

/-- The `ChildStatus` the host trace records for a segment end. -/
def SegmentEnd.childStatus : SegmentEnd → ChildStatus
  | .exited code => .exited code
  | .signaled signal => .signaled signal
  | .setupFailed _ => .notExecuted

/-- `SIGPIPE` on the platform the corpus is recorded on (Linux). -/
def sigpipe : Nat := 13

/-- `--accept=CODES` after validation: `none` when the option is absent. -/
abbrev Accept := Option (List Nat)

/-- One segment of a run form: how it ended and its own `--accept` list. A
form without a pipeline has one segment. -/
structure Segment where
  ending : SegmentEnd
  accept : Accept := none
  deriving DecidableEq, Repr

/-- Whether an ending counts as success under an `--accept` list: an ordinary
exit whose code is `0` without a list, or is in the list with one (so a list
without `0` rejects `0`). A signal death or a setup failure is never accepted. -/
def accepted (accept : Accept) : SegmentEnd → Bool
  | .exited code =>
    match accept with
    | none => code == 0
    | some codes => codes.contains code
  | _ => false

def Segment.accepted (segment : Segment) : Bool := Process.accepted segment.accept segment.ending

def Segment.killedBySigpipe (segment : Segment) : Bool :=
  segment.ending == .signaled sigpipe

/-- The `cmd | head` exception: a segment killed by `SIGPIPE` is not a failure
when some later segment exited with an accepted code, because that segment
chose to stop reading. -/
def excused (segment : Segment) (later : List Segment) : Bool :=
  segment.killedBySigpipe && later.any Segment.accepted

/-- The rejected segments of a run form with their indices, in order. -/
def rejectedFrom (index : Nat) : List Segment → List (Nat × Segment)
  | [] => []
  | segment :: later =>
    if segment.accepted || excused segment later then rejectedFrom (index + 1) later
    else (index, segment) :: rejectedFrom (index + 1) later

def rejected (segments : List Segment) : List (Nat × Segment) := rejectedFrom 0 segments

/-- Pipefail: a run form fails when any segment is rejected. Every started
segment runs to completion and is reaped first; the decision reads them all. -/
def unsuccessful (segments : List Segment) : Bool := !(rejected segments).isEmpty

/-- The segment a failure names: the first rejected segment not killed by
`SIGPIPE`, and only when every rejected segment was killed by it, the first. -/
def reported (segments : List Segment) : Option (Nat × Segment) :=
  match (rejected segments).find? (fun entry => !entry.2.killedBySigpipe) with
  | some entry => some entry
  | none => (rejected segments).head?

/-- The `ProcessError` variants of a run form. -/
inductive ProcessError where
  | notFound
  | permissionDenied
  | nonzeroExit
  | unexpectedExit
  | signal
  | timeout
  | canceled
  | captureLimit
  | invalidUtf8
  | pipelineFailure
  | execFailure
  | spawn
  | io
  | redirection
  | invalidTarget
  | invalidSignal
  | unknown
  deriving DecidableEq, Repr

/-- The variant of a failure to start. -/
def Setup.error : Setup → ProcessError
  | .notFound => .notFound
  | .permissionDenied => .permissionDenied
  | .execFormat => .execFailure

/-- The variant of an unsuccessful run form, from the segment it names. A
setup failure keeps its own variant, in a pipeline too. Otherwise a pipeline
is `PipelineFailure`; a lone command that ran is `UnexpectedExit` when it has
an `--accept` list and exited, and otherwise `NonzeroExit` or `Signal`. -/
def completionError (segments : List Segment) : Option ProcessError :=
  (reported segments).map fun (_, segment) =>
    match segment.ending with
    | .setupFailed reason => reason.error
    | .exited _ =>
      if segments.length > 1 then .pipelineFailure
      else if segment.accept.isSome then .unexpectedExit else .nonzeroExit
    | .signaled _ => if segments.length > 1 then .pipelineFailure else .signal

/-- What can end a run form other than a successful completion. -/
inductive Failure where
  /-- Every segment ran to completion and some segment is rejected. -/
  | unsuccessful
  /-- A target could not start. -/
  | setup (reason : Setup)
  /-- `--timeout` expired; the child was terminated. -/
  | timeout
  | canceled
  /-- A captured stream exceeded its limit (11.5). -/
  | captureLimit
  /-- `--text` output that is not UTF-8 (11.5). -/
  | decoding
  deriving DecidableEq, Repr

/-- Whether the run forms keeps a completed run as data: plain `run` and
`run.status` yield the `Status` (in value position, and `run.status` in
statement position too, where it is discarded), and `run.capture` yields its
record with the status in it. -/
def keepsCompletion : Form → Position → Bool
  | .run, .value | .status, _ | .captureText, _ | .captureBytes, _ => true
  | _, _ => false

/-- Whether a form fails for a failure, in a position. `accepting` says that
some segment has an `--accept` list.

Without one, plain `run` in statement position fails on everything; plain
`run` and `run.status` keep a completed run as `Status` data, for a pipeline
too, and so is a target that could not start: its `Status` has kind `exec`.
`run.text`, `run.bytes` and `run.stream` fail on an unsuccessful completion.
`run.capture` yields its record for any completed run and fails only on
setup, timeout, cancellation, capture-limit and decoding failures.

With an `--accept` list every form fails on a rejected segment: a rejected
exit is `Err(UnexpectedExit)` for the `Result` forms and a propagated failure
for the status forms. Every form fails on a timeout or a cancellation: a run
that never completed has no `Status` to yield. -/
def failsOn (form : Form) (position : Position) (accepting : Bool) : Failure → Bool
  | .unsuccessful => accepting || !keepsCompletion form position
  | .setup _ => accepting || !(keepsCompletion form position && !form.capturing)
  | _ => true

/-- The failure of a run whose segments all ended: a segment that could not
start, else an unsuccessful completion under pipefail. -/
def failureOf (segments : List Segment) : Option Failure :=
  match segments.find? (fun segment => segment.ending matches .setupFailed _) with
  | some { ending := .setupFailed reason, .. } => some (.setup reason)
  | _ => if unsuccessful segments then some .unsuccessful else none

/-- `status.success` of the `Status` a run yields. It reports what each
segment did, not the `--accept` lists: a segment succeeded when it exited `0`
or the `SIGPIPE` exception excused it. So `run.status --accept=[0, 1]` of a
command that exits `1` does not fail, and its `status.success` is false. -/
def statusSuccess : List Segment → Bool
  | [] => false
  | segments => go segments
where
  go : List Segment → Bool
    | [] => true
    | segment :: later =>
      (segment.ending == .exited 0 || excused segment later) && go later

/-- `--accept` values before validation, and why a list is malformed. -/
inductive AcceptError where
  | empty
  | outOfRange (code : Int)
  | duplicate (code : Nat)
  deriving DecidableEq, Repr

/-- `--accept=CODES`: a non-empty list of unique codes in `0..=255`, checked
left to right and evaluated once before anything starts. A malformed list
that is not known at check time is a runtime error before any child starts. -/
def validateAccept (codes : List Int) : Except AcceptError (List Nat) :=
  if codes.isEmpty then .error .empty else go [] codes
where
  go (seen : List Nat) : List Int → Except AcceptError (List Nat)
    | [] => .ok seen.reverse
    | code :: rest =>
      if code < 0 ∨ code > 255 then .error (.outOfRange code)
      else if seen.contains code.toNat then .error (.duplicate code.toNat)
      else go (code.toNat :: seen) rest

/-- The platforms `--cpumax` distinguishes. -/
inductive Platform where
  | linux
  | macos
  | other
  deriving DecidableEq, Repr

/-- What `--cpumax=N` does: a quota of `N` percent of one core, `N` above 100
allowed. -/
inductive CpuMax where
  /-- Linux enforces it with cgroups v2. -/
  | enforced
  /-- Linux without cgroups v2 fails the form with a `ProcessError`. -/
  | fails
  /-- macOS ignores it. -/
  | ignored
  /-- Other platforms reject it. -/
  | rejected
  deriving DecidableEq, Repr

def cpuMax (platform : Platform) (cgroupsV2 : Bool) : CpuMax :=
  match platform with
  | .linux => if cgroupsV2 then .enforced else .fails
  | .macos => .ignored
  | .other => .rejected

/-- In a pipeline `--cpumax` is allowed only on the first segment, and covers
the whole pipeline. -/
def cpuMaxAllowed (segmentIndex : Nat) : Bool := segmentIndex == 0

/-- One operand of a run form segment. -/
inductive Operand where
  /-- The value of an option such as `--timeout`, by name. -/
  | option (name : String)
  /-- The value of a `NAME=value` overlay, by name. -/
  | env (name : String)
  | target
  /-- An argument, by its position among the arguments. -/
  | arg (index : Nat)
  /-- A redirection target, by its position among the redirections. -/
  | redirection (index : Nat)
  deriving DecidableEq, Repr

/-- The operands of one segment as written. Arguments and redirections are
one list, in the order they are written. -/
structure Operands where
  options : List String
  env : List String
  rest : List Operand
  deriving Repr

/-- The order a segment's operands evaluate in: option values in written
order, then environment values, then the target, then arguments and
redirection targets in written order. -/
def Operands.order (operands : Operands) : List Operand :=
  operands.options.map .option ++ operands.env.map .env ++ [.target] ++ operands.rest

/-- Evaluates operands in order, each converted and checked before the next.
The first that fails ends the list: later operands never evaluate. Returns the
operands that evaluated and whether all of them converted. -/
def evaluateAll {α : Type} (converts : α → Bool) : List α → List α × Bool
  | [] => ([], true)
  | operand :: rest =>
    if converts operand then
      let (done, ok) := evaluateAll converts rest
      (operand :: done, ok)
    else ([operand], false)

/-- Every operand of a run form, with the index of its segment, in evaluation order. -/
def ordered (segments : List Operands) : List (Nat × Operand) :=
  segments.zipIdx.flatMap fun (operands, segment) => operands.order.map (segment, ·)

/-- A run form's operands, segment by segment. Children start only after every
segment's operands have evaluated, so a failure starts nothing. -/
def evaluate (converts : Nat × Operand → Bool) (segments : List Operands) :
    List (Nat × Operand) × Bool :=
  evaluateAll converts (ordered segments)

/-- Whether the form starts its children. -/
def starts (converts : Nat × Operand → Bool) (segments : List Operands) : Bool :=
  (evaluate converts segments).2

/-- How a bare target is found (11.1): a word with no `/` is looked up in
`PATH`; a target with a `/` is a relative or absolute path. A `Path` value is
its native bytes and a `Str` its UTF-8 (11.4). -/
inductive Lookup where
  | searchPath
  | path
  deriving DecidableEq, Repr

def lookup (target : Bytes) : Lookup :=
  if (47 : UInt8) ∈ target then .path else .searchPath

/-- What a failed command's diagnostic shows: the working directory and the
argv vector, never the environment overlay. -/
structure FailureContext where
  cwd : Bytes
  argv : List Bytes
  deriving DecidableEq, Repr

def failureContext (launch : Launch) : FailureContext :=
  { cwd := launch.cwd, argv := launch.argv }

/-! Facts the reference promises. -/

theorem accepted_never_signal (accept : Accept) (signal : Nat) :
    accepted accept (.signaled signal) = false := rfl

theorem accepted_never_setup (accept : Accept) (reason : Setup) :
    accepted accept (.setupFailed reason) = false := rfl

theorem accept_without_zero_rejects_zero (codes : List Nat) (noZero : 0 ∉ codes) :
    accepted (some codes) (.exited 0) = false := by
  simp [accepted, noZero]

theorem accept_absent_is_zero (code : Nat) : accepted none (.exited code) = (code == 0) := rfl

private theorem mem_rejectedFrom (index : Nat) (segments : List Segment) (entry : Nat × Segment) :
    entry ∈ rejectedFrom index segments ↔
      ∃ position, ∃ (inRange : position < segments.length),
        entry = (index + position, segments[position]) ∧
        (segments[position].accepted || excused segments[position] (segments.drop (position + 1))) = false := by
  induction segments generalizing index with
  | nil => simp [rejectedFrom]
  | cons segment later ih =>
    simp only [rejectedFrom]
    split
    · rename_i passes
      rw [ih]
      constructor
      · rintro ⟨position, inRange, rfl, fails⟩
        exact ⟨position + 1, by simp; omega, by simp; omega, by simpa using fails⟩
      · rintro ⟨position, inRange, rfl, fails⟩
        cases position with
        | zero => simp at fails; simp [fails] at passes
        | succ position =>
          exact ⟨position, by simp at inRange; omega, by simp; omega, by simpa using fails⟩
    · rename_i fails
      simp only [List.mem_cons, ih]
      constructor
      · rintro (rfl | ⟨position, inRange, rfl, rejected⟩)
        · exact ⟨0, by simp, by simp, by simpa using fails⟩
        · exact ⟨position + 1, by simp; omega, by simp; omega, by simpa using rejected⟩
      · rintro ⟨position, inRange, rfl, rejected⟩
        cases position with
        | zero => exact .inl (by simp)
        | succ position =>
          exact .inr ⟨position, by simp at inRange; omega, by simp; omega, by simpa using rejected⟩

/-- Pipefail: a run form is unsuccessful exactly when some segment is neither
accepted nor excused by the `SIGPIPE` exception. -/
theorem unsuccessful_iff (segments : List Segment) :
    unsuccessful segments = true ↔
      ∃ position, ∃ (inRange : position < segments.length),
        segments[position].accepted = false ∧
        excused segments[position] (segments.drop (position + 1)) = false := by
  unfold unsuccessful rejected
  constructor
  · intro nonempty
    cases hList : rejectedFrom 0 segments with
    | nil => simp [hList] at nonempty
    | cons entry rest =>
      have member : entry ∈ rejectedFrom 0 segments := by simp [hList]
      obtain ⟨position, inRange, -, fails⟩ := (mem_rejectedFrom 0 segments entry).mp member
      simp only [Bool.or_eq_false_iff] at fails
      exact ⟨position, inRange, fails.1, fails.2⟩
  · rintro ⟨position, inRange, notAccepted, notExcused⟩
    have member : (0 + position, segments[position]) ∈ rejectedFrom 0 segments :=
      (mem_rejectedFrom 0 segments _).mpr ⟨position, inRange, rfl, by simp [notAccepted, notExcused]⟩
    cases hList : rejectedFrom 0 segments with
    | nil => simp [hList] at member
    | cons => simp

/-- One segment that exits with an accepted code is a successful run. -/
theorem single_accepted_succeeds (segment : Segment) (ok : segment.accepted = true) :
    unsuccessful [segment] = false := by
  simp [unsuccessful, rejected, rejectedFrom, ok]

/-- A lone command has no `SIGPIPE` exception: nothing after it read its output. -/
theorem lone_sigpipe_fails (accept : Accept) :
    unsuccessful [{ ending := .signaled sigpipe, accept }] = true := by
  simp [unsuccessful, rejected, rejectedFrom, Segment.accepted, accepted, excused]

/-- `cmd | head`: an upstream segment killed by `SIGPIPE` before a segment that
exits `0` is not a failure. -/
theorem sigpipe_before_success_succeeds (upstream : Accept) :
    unsuccessful [{ ending := .signaled sigpipe, accept := upstream }, { ending := .exited 0 }] =
      false := by
  simp [unsuccessful, rejected, rejectedFrom, Segment.accepted, accepted, excused,
    Segment.killedBySigpipe]

/-- The segment a failure names is a rejected one. -/
theorem reported_is_rejected (segments : List Segment) (entry : Nat × Segment)
    (named : reported segments = some entry) : entry ∈ rejected segments := by
  unfold reported at named
  split at named
  · rename_i found
    cases named
    exact List.mem_of_find?_eq_some found
  · exact List.mem_of_mem_head? named

/-- When some rejected segment was not killed by `SIGPIPE`, the failure names
one that was not. -/
theorem reported_prefers_other_than_sigpipe (segments : List Segment) (entry : Nat × Segment)
    (other : entry ∈ rejected segments) (notSigpipe : entry.2.killedBySigpipe = false) :
    ∃ named, reported segments = some named ∧ named.2.killedBySigpipe = false := by
  unfold reported
  cases found : (rejected segments).find? (fun entry => !entry.2.killedBySigpipe) with
  | some named =>
    have := List.find?_some found
    exact ⟨named, rfl, by simpa using this⟩
  | none =>
    have := List.find?_eq_none.mp found entry other
    simp [notSigpipe] at this

theorem unsuccessful_iff_reported (segments : List Segment) :
    unsuccessful segments = true ↔ (reported segments).isSome = true := by
  unfold unsuccessful reported
  cases hList : rejected segments with
  | nil => simp
  | cons first rest =>
    simp only [List.isEmpty_cons, Bool.not_false, true_iff]
    split <;> simp

/-- Without an `--accept` list, plain `run` and `run.status` in value position
never fail on a completed run: the status is data. -/
theorem status_forms_keep_status_as_data (form : Form) (status : form = .run ∨ form = .status) :
    failsOn form .value false .unsuccessful = false := by
  rcases status with rfl | rfl <;> rfl

/-- Without an `--accept` list, `run.capture` yields its record for any completed run. -/
theorem capture_keeps_unsuccessful_record (position : Position) :
    failsOn .captureText position false .unsuccessful = false ∧
      failsOn .captureBytes position false .unsuccessful = false := by
  cases position <;> exact ⟨rfl, rfl⟩

/-- With an `--accept` list every form fails on a rejected segment. -/
theorem accept_makes_every_form_fail (form : Form) (position : Position) :
    failsOn form position true .unsuccessful = true := by
  simp [failsOn]

/-- Every form fails on a timeout or a cancellation. -/
theorem every_form_fails_when_never_completed (form : Form) (position : Position)
    (accepting : Bool) :
    failsOn form position accepting .timeout = true ∧
      failsOn form position accepting .canceled = true := ⟨rfl, rfl⟩

/-- A capturing form fails when its target cannot start. -/
theorem capturing_forms_fail_to_start (form : Form) (position : Position) (accepting : Bool)
    (reason : Setup) (capturing : form.capturing = true) :
    failsOn form position accepting (.setup reason) = true := by
  cases form <;> cases position <;> simp_all [Form.capturing, failsOn]

/-- `status.success` never counts an `--accept` list: with one, a run can
complete without failing and still report `false`. -/
theorem accept_keeps_status_success_false (code : Nat) (codes : List Nat) (nonzero : code ≠ 0)
    (listed : code ∈ codes) :
    unsuccessful [{ ending := .exited code, accept := some codes }] = false ∧
      statusSuccess [{ ending := .exited code, accept := some codes }] = false := by
  simp [unsuccessful, rejected, rejectedFrom, Segment.accepted, accepted, listed, statusSuccess,
    statusSuccess.go, excused, Segment.killedBySigpipe, nonzero]

theorem only_capturing_forms_take_try (form : Form) :
    form.takesTry = true ↔ form ≠ .run ∧ form ≠ .status := by
  cases form <;> simp [Form.takesTry, Form.capturing]

theorem validate_accept_rejects_empty : validateAccept [] = .error .empty := rfl

private theorem validate_go_bounded (seen : List Nat) (codes : List Int) (result : List Nat)
    (bounded : ∀ code ∈ seen, code ≤ 255)
    (valid : validateAccept.go seen codes = .ok result) : ∀ code ∈ result, code ≤ 255 := by
  induction codes generalizing seen with
  | nil =>
    simp [validateAccept.go] at valid
    subst valid
    simpa using bounded
  | cons code rest ih =>
    simp only [validateAccept.go] at valid
    split at valid
    · cases valid
    · split at valid
      · cases valid
      · rename_i inRange _
        refine ih _ ?_ valid
        intro member hMember
        simp only [List.mem_cons] at hMember
        rcases hMember with rfl | hMember
        · omega
        · exact bounded member hMember

/-- A validated `--accept` list holds only codes in `0..=255`. -/
theorem validated_accept_in_range (codes : List Int) (result : List Nat)
    (valid : validateAccept codes = .ok result) : ∀ code ∈ result, code ≤ 255 := by
  unfold validateAccept at valid
  split at valid
  · cases valid
  · exact validate_go_bounded [] codes result (by simp) valid

theorem cpumax_only_first_segment (index : Nat) : cpuMaxAllowed index = true ↔ index = 0 := by
  simp [cpuMaxAllowed]

private theorem evaluateAll_prefix {α : Type} (converts : α → Bool) (operands : List α) :
    (evaluateAll converts operands).1 <+: operands := by
  induction operands with
  | nil => simp [evaluateAll]
  | cons operand rest ih =>
    simp only [evaluateAll]
    split
    · exact List.cons_prefix_cons.mpr ⟨rfl, ih⟩
    · exact List.cons_prefix_cons.mpr ⟨rfl, List.nil_prefix⟩

private theorem evaluateAll_failure_last {α : Type} (converts : α → Bool) (operands : List α)
    (failed : (evaluateAll converts operands).2 = false) :
    ∃ before failing, (evaluateAll converts operands).1 = before ++ [failing] ∧
      converts failing = false ∧ ∀ operand ∈ before, converts operand = true := by
  induction operands with
  | nil => simp [evaluateAll] at failed
  | cons operand rest ih =>
    simp only [evaluateAll] at failed ⊢
    split
    · rename_i passes
      split at failed
      · obtain ⟨before, failing, hDone, hFails, hBefore⟩ := ih failed
        refine ⟨operand :: before, failing, by simp [hDone], hFails, ?_⟩
        intro member hMember
        simp only [List.mem_cons] at hMember
        rcases hMember with rfl | hMember
        · exact passes
        · exact hBefore member hMember
      · contradiction
    · rename_i fails
      exact ⟨[], operand, rfl, by simpa using fails, by simp⟩

/-- Operands evaluate in their order, and a failing operand is the last one
that evaluates: every earlier one converted and no later one runs. -/
theorem failure_skips_later_operands (converts : Nat × Operand → Bool) (segments : List Operands)
    (failed : starts converts segments = false) :
    ∃ before failing, (evaluate converts segments).1 = before ++ [failing] ∧
      before ++ [failing] <+: ordered segments ∧
      converts failing = false ∧ ∀ operand ∈ before, converts operand = true := by
  obtain ⟨before, failing, hDone, hFails, hBefore⟩ :=
    evaluateAll_failure_last converts _ failed
  refine ⟨before, failing, hDone, ?_, hFails, hBefore⟩
  rw [← hDone]
  exact evaluateAll_prefix converts _

/-- Within a segment, options come first and the target follows the
environment values. -/
theorem target_after_options_and_env (operands : Operands) :
    operands.order = operands.options.map .option ++ operands.env.map .env ++
      .target :: operands.rest := by
  simp [Operands.order]

theorem failure_context_omits_environment (launch : Launch) (entries : List EnvEntry) :
    failureContext { launch with env := entries } = failureContext launch := rfl

end Xsh.Host.Process
