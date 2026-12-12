import Xsh.Host.Trace

/-!
Section 12.3 of the reference: the exit status of `xsh` and `xsht`.

`Ending` is how a run ends and `Ending.code` its exit status. `settle` states
which ending wins when a run has more than one: a tool or runtime failure
replaces a status the script chose. `xshi` statuses are defined in
`docs/SPEC-INTERACTIVE.md`. Signal numbers are the platform's.
-/

namespace Xsh.Host.ExitStatus

/-- How one run of `xsh` or `xsht` ends. -/
inductive Ending where
  /-- The script finished with nothing chosen. -/
  | success
  /-- A final top-level `Int` or `UInt` value, or `exit status` (8.9). -/
  | scriptChosen (status : Fin 256)
  /-- `xsht lint` findings, an `xsht fmt --check` mismatch, or an `xsht test` failure. -/
  | toolFindings
  /-- A usage error, or a source, parse or check failure, including invalid
  arguments to `cli main` (3.2). -/
  | rejected
  /-- A runtime failure or a top-level `Err` that propagated. -/
  | runtimeFailure
  /-- Cancellation by `SIGINT` or `SIGTERM` (12.1). -/
  | canceled
  /-- A signal hook that failed (12.2). -/
  | hookFailed
  /-- An internal implementation error. -/
  | internalError
  /-- Tooling interrupted by a signal, or a hook for a signal other than
  `INT` and `TERM` that finished normally before the script's outcome was
  decided as success (12.2). -/
  | signalStatus (signal : Nat)
  deriving DecidableEq, Repr

/-- The exit status of each ending. -/
def Ending.code : Ending → Nat
  | .success => 0
  | .scriptChosen status => status.val
  | .toolFindings => 1
  | .rejected => 2
  | .runtimeFailure | .canceled | .hookFailed => 3
  | .internalError => 4
  | .signalStatus signal => 128 + signal

/-- A tool or runtime failure, as opposed to an ending the script asked for. -/
def Ending.isFailure : Ending → Bool
  | .success | .scriptChosen _ => false
  | _ => true

/-- The ending of a run that chose `chosen` and then also met `later`
(for example `exit 5` followed by a failing deferred action): a failure takes
precedence over a status the script chose, and otherwise the first ending stays. -/
def settle (chosen later : Ending) : Ending :=
  if chosen.isFailure then chosen
  else if later.isFailure then later
  else chosen

theorem code_lt_256_of_not_signal (ending : Ending)
    (notSignal : ∀ signal, ending ≠ .signalStatus signal) : ending.code < 256 := by
  cases ending with
  | scriptChosen status => exact status.isLt
  | signalStatus signal => exact absurd rfl (notSignal signal)
  | _ => decide

theorem success_is_zero : Ending.success.code = 0 := rfl

theorem script_chosen_status_is_exit_status (status : Fin 256) :
    (Ending.scriptChosen status).code = status.val := rfl

theorem failure_codes_are_nonzero (ending : Ending) (failure : ending.isFailure = true) :
    ending.code ≠ 0 := by
  cases ending <;> simp [Ending.isFailure, Ending.code] at failure ⊢

theorem failure_takes_precedence_over_script_status (status : Fin 256) (failure : Ending)
    (isFailure : failure.isFailure = true) :
    settle (.scriptChosen status) failure = failure := by
  have notChosen : (Ending.scriptChosen status).isFailure = false := rfl
  simp [settle, notChosen, isFailure]

theorem first_failure_stays (first later : Ending) (isFailure : first.isFailure = true) :
    settle first later = first := by
  simp [settle, isFailure]

theorem rejection_is_two : Ending.rejected.code = 2 := rfl

theorem cancellation_and_runtime_failure_share_three :
    Ending.canceled.code = 3 ∧ Ending.runtimeFailure.code = 3 ∧ Ending.hookFailed.code = 3 :=
  ⟨rfl, rfl, rfl⟩

/-- Decode an ending from the corpus spelling of a case's model. -/
def Ending.ofName? (name : String) (argument : Option Nat) : Option Ending :=
  match name, argument with
  | "success", none => some .success
  | "script", some status => if h : status < 256 then some (.scriptChosen ⟨status, h⟩) else none
  | "tool-findings", none => some .toolFindings
  | "rejected", none => some .rejected
  | "runtime-failure", none => some .runtimeFailure
  | "canceled", none => some .canceled
  | "hook-failed", none => some .hookFailed
  | "internal-error", none => some .internalError
  | "signal", some signal => some (.signalStatus signal)
  | _, _ => none

end Xsh.Host.ExitStatus
