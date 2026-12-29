import Xsh.Host.Trace
import Xsh.Host.ExitStatus
import Xsh.Host.SignalNames
import Xsh.Host.SignalBindingFixture
import Xsh.Core.CleanupOrder

/-!
Sections 12.1 and 12.2 of the reference: cancellation and signal hooks.

**Recording.** OS signal handlers only record that a signal arrived
(`Recorded.record`): the first handled signal is the primary one and the
second, whichever it is, the escalation; later ones change nothing. The
runner captures `INT` and `TERM` always and every other signal only while a
hook for it is installed, so only those arrive here.

**Checkpoints.** XSH code observes a recorded signal only at a checkpoint
(`Checkpoint`). The runner clears recorded signals before it installs its
handlers, and one independent run in a process clears them again before it
prepares; nested work shares the active run's state.

**Shutdown.** `step` is the machine: it reads one input, which is either
what the script does (`arm`, `decide`, `checkpoint`, the hook's end) or what
the host does (`arrive`, `budgetSpent`), and emits the trace events of
`Xsh.Host.Trace` the runtime records for it. At the first checkpoint after a
primary signal:

* with a hook for it armed when the signal arrived, the hook starts
  (`signalReceived`, `signalHookEnter`) and runs at most once. Children the
  run already started get the signal (`signalForward`) when the hook ends or
  when the hook reaches a checkpoint after its `--pre-cancel` budget
  (`budgetSpent`), whichever comes first. Work the hook starts itself is not
  sent the signal.
* with no hook, the run is canceled: running children get the same signal,
  then after a grace period `SIGKILL`; live handles and network jobs are
  canceled; cleanup runs; the ending is `canceled` (3) for `INT` and `TERM`.

A second signal escalates (`signalEscalate`): no hook starts again, owned
process groups get `SIGKILL` at once, including work a running hook started,
and the rest of cleanup may be skipped. The run then ends with the primary
signal's default ending, unless a running hook still ends and chooses one.
`SIGKILL` of the script itself runs nothing; children in their own process
groups outlive it, and XSH does not manage descendants that leave them.

**Decided outcomes.** A scope's outcome is decided at the checkpoint just
before its cleanup starts. The script's is decided with its last scope: after
its last top-level statement, or before the cleanup of an automatically
called `main` (`decide`). A signal recorded after the script was decided as a
success does not cancel it: a hook still runs, and the script keeps its
ending unless the hook ends nonzero (`hookEnding`) or cleanup fails
(`finalEnding`). Cleanup after a handled signal or a decided outcome, and the
body of a running hook, are not canceled by that signal: their waits run to
completion and only an escalation ends them.

**Hooks.** A hook is armed when its statement executes (`arm`). It sees the
procs, pure functions and top-level values evaluated before it, with binding
values captured when it is armed; helper calls share that snapshot, and the
hook's writes stay in it. A hook runs at a checkpoint of the statement the
signal interrupted, with its own defers, and a hook that fails fails that
statement there. `exit status` in a hook commits `status` and still cancels
owned children; `force: true` also skips defers. After the script was decided
as a success, a hook that ends nonzero makes it a failed script from that
point: the interrupted statement stops, and the `errdefer` actions cleanup has
not passed yet run with the remaining `defer` actions in their usual order.
Shutdown during top-level initialization skips the automatic `main` call, and
bindings whose initializers did not run stay uninitialized.

**Cleanup.** Cancellation leaves every open scope with an error, so every
`defer` and `errdefer` action of those scopes runs, in the order of
`Xsh.Core.CleanupOrder.unwind` (`cancellation_runs_every_action`).
-/

namespace Xsh.Host.SignalShutdown

open Xsh.Host Xsh.Host.ExitStatus Xsh.Host.SignalNames Xsh.Core

/-- The places XSH code observes a recorded signal. -/
inductive Checkpoint where
  | betweenStatements
  | loopIteration
  | aroundDeferredAction
  /-- After a self-send has synchronously recorded a signal for an armed
  hook, before evaluating any later operands of the same statement. -/
  | armedSelfSignal
  | processWait
  | pipelineWait
  | networkJobWait
  | sleep
  | pollFds
  /-- Scheduling or collecting parallel stream work. -/
  | parallelStreamWork
  /-- Before each read of a FIFO or device by `fs.copy_file`, which then
  fails with a `canceled` error. -/
  | copyFileRead
  /-- While the `xsh` runner prepares a program: once per parsed top-level
  statement, loaded module, checked top-level statement, type expansion,
  lowered function and verified function, including verifying a
  prepared-cache image. No hook is armed yet, so a signal here ends the run
  with status 3, no output and no partial cache entry. -/
  | preparation
  deriving DecidableEq, Repr

/-- The signals recorded so far: the first is the primary one, the second the escalation. -/
structure Recorded where
  primary : Option HookName := none
  escalation : Option HookName := none
  deriving DecidableEq, Repr

def Recorded.record (recorded : Recorded) (signal : HookName) : Recorded :=
  match recorded.primary, recorded.escalation with
  | none, _ => { recorded with primary := some signal }
  | some _, none => { recorded with escalation := some signal }
  | some _, some _ => recorded

/-- How a hook's body ends. -/
inductive HookResult where
  /-- The body ran to its end. -/
  | finished
  /-- `exit status` in the hook; `force: true` also skips the remaining defers. -/
  | exit (status : Fin 256) (force : Bool)
  /-- The body failed: the run exits 3 with a traceback. -/
  | failed
  deriving DecidableEq, Repr

inductive Phase where
  /-- No handled signal was serviced yet. -/
  | running
  /-- The hook for this signal is running. -/
  | hookRunning (signal : HookName)
  /-- Shutdown started; no hook starts any more. -/
  | shuttingDown
  deriving DecidableEq, Repr

/-- What the machine reads. -/
inductive Input where
  /-- A hook statement executes and arms the hook for its signal. -/
  | arm (signal : HookName)
  /-- The host delivers a handled signal. -/
  | arrive (signal : HookName)
  /-- The script's outcome is decided as this ending. -/
  | decide (ending : Ending)
  /-- XSH code reaches a checkpoint. -/
  | checkpoint
  /-- The running hook reaches a checkpoint after its `--pre-cancel` budget. -/
  | budgetSpent
  /-- The running hook's body ends. -/
  | hookEnd (result : HookResult)
  deriving DecidableEq, Repr

structure State where
  armed : List HookName := []
  /-- The hooks armed when the primary signal arrived. A hook armed later
  does not handle that signal. -/
  armedAtArrival : Option (List HookName) := none
  recorded : Recorded := {}
  decided : Option Ending := none
  phase : Phase := .running
  forwarded : Bool := false
  escalated : Bool := false
  hooksStarted : Nat := 0
  /-- The ending signal handling chose, once it has. -/
  verdict : Option Ending := none
  /-- A nonzero hook exit interrupted cleanup after a decided success. -/
  hookExitRequiresErrorCleanup : Bool := false
  deriving Repr

/-- The ending of a handled signal with no hook (or after an escalation):
`canceled` for `INT` and `TERM`, `128 + signal` otherwise. -/
def defaultEnding (signal : HookName) : Ending :=
  if signal.cancels then .canceled else .signalStatus signal.number

/-- The ending a hook chooses. `decided` is the ending the script selected
before the signal, if it had selected one. -/
def hookEnding (signal : HookName) (decided : Option Ending) : HookResult → Ending
  | .failed => .hookFailed
  | .exit status _ =>
    match decided with
    | some ending => if status.val = 0 then ending else .scriptChosen status
    | none => .scriptChosen status
  | .finished => decided.getD (defaultEnding signal)

/-- The signals a hook may still forward: only while it runs and has not forwarded. -/
def forwardEvents (signal : HookName) (forwarded : Bool) : List Event :=
  if forwarded then [] else [.signalForward signal.text]

/-- An escalation stops every hook from starting; a hook already running goes
on until its body ends, but the work it started is killed. -/
def escalatedPhase : Phase → Phase
  | .hookRunning signal => .hookRunning signal
  | _ => .shuttingDown

theorem escalatedPhase_not_running (phase : Phase) : escalatedPhase phase ≠ .running := by
  cases phase <;> simp [escalatedPhase]

/-- One step: the next state and the trace events the runtime records for it. -/
def step (state : State) : Input → State × List Event
  | .arm signal =>
    match state.phase with
    | .running => ({ state with armed := signal :: state.armed }, [])
    | _ => (state, [])
  | .arrive signal =>
    let armedAtArrival := if state.recorded.primary.isNone then some state.armed
      else state.armedAtArrival
    ({ state with recorded := state.recorded.record signal, armedAtArrival }, [])
  | .decide ending =>
    match state.decided with
    | none => ({ state with decided := some ending }, [])
    | some _ => (state, [])
  | .checkpoint =>
    match state.recorded.primary, state.recorded.escalation with
    | some primary, some _ =>
      if state.escalated then (state, [])
      else
        ({ state with
            escalated := true
            phase := escalatedPhase state.phase
            verdict := some (defaultEnding primary) },
          [.signalEscalate])
    | some primary, none =>
      match state.phase with
      | .running =>
        if primary ∈ state.armedAtArrival.getD [] then
          ({ state with phase := .hookRunning primary, hooksStarted := state.hooksStarted + 1 },
            [.signalReceived primary.text, .signalHookEnter primary.text])
        else
          ({ state with
              phase := .shuttingDown
              verdict := some (state.decided.getD (defaultEnding primary)) }, [])
      | _ => (state, [])
    | none, _ => (state, [])
  | .budgetSpent =>
    match state.phase with
    | .hookRunning signal =>
      ({ state with forwarded := true }, forwardEvents signal state.forwarded)
    | _ => (state, [])
  | .hookEnd result =>
    match state.phase with
    | .hookRunning signal =>
      let forwards := if state.decided.isNone then forwardEvents signal state.forwarded else []
      let hookExitRequiresErrorCleanup := match result with
        | .exit status _ => state.decided.isSome && status.val != 0
        | _ => false
      ({ state with
          phase := .shuttingDown
          hookExitRequiresErrorCleanup,
          forwarded := state.forwarded || state.decided.isNone
          verdict := some (hookEnding signal state.decided result) },
        .signalHookExit signal.text :: forwards)
    | _ => (state, [])

/-- Run the machine over inputs, collecting the events in order. -/
def run (state : State) : List Input → State × List Event
  | [] => (state, [])
  | input :: rest =>
    let (next, events) := step state input
    let (final, later) := run next rest
    (final, events ++ later)

/-- How the run ends: the ending signal handling chose, else the script's own,
then any cleanup failure on top (`Xsh.Host.ExitStatus.settle`). -/
def finalEnding (state : State) (scriptEnding : Ending) (cleanupFailed : Bool) : Ending :=
  settle (state.verdict.getD scriptEnding) (if cleanupFailed then .runtimeFailure else .success)

/-- For cleanup after an already-decided ending, a primary signal alone
does not interrupt the cleanup wait; a recorded escalation does. -/
def decidedCleanupWaitEnds (state : State) : Bool :=
  state.recorded.escalation.isSome ||
    (state.recorded.primary.isSome && state.decided.isNone)

example : decidedCleanupWaitEnds (run {} [.decide .runtimeFailure, .arrive .int]).1 = false := by decide
example : decidedCleanupWaitEnds (run {} [.decide .runtimeFailure, .arrive .term]).1 = false := by decide
example : decidedCleanupWaitEnds (run {} [.decide .runtimeFailure, .arrive .int, .arrive .term]).1 = true := by decide
example : decidedCleanupWaitEnds (run {} [.decide .success, .arrive .term]).1 = false := by decide
example : decidedCleanupWaitEnds (run {} [.arrive .int]).1 = true := by decide

/-- The native cleanup regression reads these rows from the same literal. -/
def decidedCleanupFixture : String := r#"INT success 1 continued 0
INT success 2 interrupted 3
INT failure 1 continued 3
INT failure 2 interrupted 3
TERM success 1 continued 0
TERM success 2 interrupted 3
TERM failure 1 continued 3
TERM failure 2 interrupted 3
"#

private def decidedCleanupRow (name : String) (signal : HookName) (ending : Ending)
    (count : Nat) : String :=
  let state := (run {} ([.decide ending, .arrive signal] ++
    (if count = 2 then [.arrive signal] else []))).1
  let outcome := if decidedCleanupWaitEnds state then "interrupted" else "continued"
  let status := (finalEnding (step state .checkpoint).1 ending false).code
  let endingName := if ending.isFailure then "failure" else "success"
  s!"{name} {endingName} {count} {outcome} {status}\n"

set_option maxRecDepth 2048 in
theorem decided_cleanup_native_fixture :
    (["INT", "TERM"].zip [.int, .term]).foldl (fun rows (name, signal) =>
      [.success, .runtimeFailure].foldl (fun rows ending =>
        [1, 2].foldl (fun rows count =>
          rows ++ decidedCleanupRow name signal ending count) rows) rows) "" =
      decidedCleanupFixture := by decide


/-- Whether remaining cleanup follows the error path and runs `errdefer` actions.
A hook can require error cleanup while still explicitly choosing the exit status. -/
def cleanupWithError (state : State) : Bool :=
  state.hookExitRequiresErrorCleanup || (state.verdict.map Ending.isFailure).getD false

/-- The signal events of a trace, in order: what `step` emits. -/
def signalEvents : List Event → List Event
  | [] => []
  | event :: rest =>
    match event with
    | .signalReceived _ | .signalHookEnter _ | .signalHookExit _
    | .signalForward _ | .signalEscalate => event :: signalEvents rest
    | _ => signalEvents rest

/-- How many hooks a trace entered. -/
def hookEntries (events : List Event) : Nat :=
  (events.filter fun event => match event with
    | .signalHookEnter _ => true
    | _ => false).length

/-! ## Facts -/

theorem record_keeps_primary (recorded : Recorded) (signal primary : HookName)
    (h : recorded.primary = some primary) : (recorded.record signal).primary = some primary := by
  unfold Recorded.record
  cases hp : recorded.primary <;> cases he : recorded.escalation <;> simp_all

theorem record_keeps_escalation (recorded : Recorded) (signal escalation : HookName)
    (h : recorded.escalation = some escalation) :
    (recorded.record signal).escalation = some escalation := by
  unfold Recorded.record
  cases hp : recorded.primary <;> cases he : recorded.escalation <;> simp_all

theorem second_signal_is_escalation (first second : HookName) :
    ((({} : Recorded).record first).record second).escalation = some second ∧
    ((({} : Recorded).record first).record second).primary = some first := by
  simp [Recorded.record]

/-- The invariant behind "a hook runs at most once": a hook starts only from
`running`, the machine never returns to `running`, and every start is one
`signalHookEnter` event. -/
structure Invariant (state : State) : Prop where
  atMostOne : state.hooksStarted ≤ 1
  runningFresh : state.phase = .running → state.hooksStarted = 0
  escalatedStops : state.escalated = true → state.phase ≠ .running

theorem initial_invariant : Invariant {} := by
  constructor <;> simp

theorem step_invariant (state : State) (input : Input) (inv : Invariant state) :
    Invariant (step state input).1 := by
  obtain ⟨atMostOne, runningFresh, escalatedStops⟩ := inv
  cases input with
  | arm signal =>
    simp only [step]
    split <;> exact ⟨atMostOne, runningFresh, escalatedStops⟩
  | arrive signal => exact ⟨atMostOne, runningFresh, escalatedStops⟩
  | decide ending =>
    simp only [step]
    split <;> exact ⟨atMostOne, runningFresh, escalatedStops⟩
  | checkpoint =>
    simp only [step]
    split
    · split
      · exact ⟨atMostOne, runningFresh, escalatedStops⟩
      · refine ⟨atMostOne, fun h => absurd h (escalatedPhase_not_running _), fun _ => escalatedPhase_not_running _⟩
    · split
      · rename_i running
        split
        · have := runningFresh running
          exact ⟨by simp; omega, by simp, by simp_all⟩
        · exact ⟨atMostOne, by simp, by simp⟩
      · exact ⟨atMostOne, runningFresh, escalatedStops⟩
    · exact ⟨atMostOne, runningFresh, escalatedStops⟩
  | budgetSpent =>
    simp only [step]
    split
    · rename_i signal phase
      exact ⟨atMostOne, by simp [phase], by simp [phase]⟩
    · exact ⟨atMostOne, runningFresh, escalatedStops⟩
  | hookEnd result =>
    simp only [step]
    split
    · exact ⟨atMostOne, by simp, by simp⟩
    · exact ⟨atMostOne, runningFresh, escalatedStops⟩

theorem run_invariant (state : State) (inputs : List Input) (inv : Invariant state) :
    Invariant (run state inputs).1 := by
  induction inputs generalizing state with
  | nil => exact inv
  | cons input rest ih => exact ih _ (step_invariant state input inv)

/-- A hook starts at most once in any run, whatever signals arrive. -/
theorem hook_runs_at_most_once (inputs : List Input) : (run {} inputs).1.hooksStarted ≤ 1 :=
  (run_invariant {} inputs initial_invariant).atMostOne

theorem step_hook_entries (state : State) (input : Input) :
    hookEntries (step state input).2 + state.hooksStarted = (step state input).1.hooksStarted := by
  cases input <;> simp only [step] <;> repeat' split
  all_goals (simp (config := { failIfUnchanged := false }) [hookEntries, forwardEvents] <;> omega)

theorem run_hook_entries (state : State) (inputs : List Input) :
    hookEntries (run state inputs).2 + state.hooksStarted = (run state inputs).1.hooksStarted := by
  induction inputs generalizing state with
  | nil => simp [run, hookEntries]
  | cons input rest ih =>
    simp only [run]
    have here := step_hook_entries state input
    have later := ih (step state input).1
    simp only [hookEntries, List.filter_append, List.length_append] at here later ⊢
    omega

/-- The trace of any run enters a hook at most once. -/
theorem trace_enters_hook_at_most_once (inputs : List Input) :
    hookEntries (run {} inputs).2 ≤ 1 := by
  have := run_hook_entries {} inputs
  have := hook_runs_at_most_once inputs
  simp at *
  omega

/-- After an escalation no hook starts again. -/
theorem no_hook_after_escalation (state : State) (inv : Invariant state)
    (escalated : state.escalated = true) :
    (step state .checkpoint).1.hooksStarted = state.hooksStarted := by
  have notRunning := inv.escalatedStops escalated
  simp only [step]
  repeat' split
  all_goals simp_all

/-- A second handled signal escalates at the next checkpoint. -/
theorem second_signal_escalates (state : State) (primary escalation : HookName)
    (hp : state.recorded.primary = some primary) (he : state.recorded.escalation = some escalation) :
    (step state .checkpoint).1.escalated = true := by
  simp only [step, hp, he]
  split <;> simp_all

/-- A signal that arrived before its hook was armed is handled as having no hook. -/
theorem signal_before_arming_has_no_hook (state : State) (primary : HookName)
    (hp : state.recorded.primary = some primary) (he : state.recorded.escalation = none)
    (notArmed : primary ∉ state.armedAtArrival.getD []) :
    (step state .checkpoint).1.hooksStarted = state.hooksStarted := by
  simp only [step, hp, he]
  split
  · simp [notArmed]
  · rfl

/-- A decided success is kept unless the hook ends nonzero: by failing or by
`exit` with a nonzero status. -/
theorem decided_success_kept (signal : HookName) (decided : Ending) (result : HookResult)
    (ends_zero : result = .finished ∨ ∃ force, result = .exit 0 force) :
    hookEnding signal (some decided) result = decided := by
  rcases ends_zero with h | ⟨force, h⟩ <;> subst h <;> simp [hookEnding]

theorem hook_failure_exits_three (signal : HookName) (decided : Option Ending) :
    (hookEnding signal decided .failed).code = 3 := rfl

/-- A hook that finishes normally before the outcome is decided ends `3` for
`INT` and `TERM` and `128 + signal` for the others. -/
theorem finished_hook_status (signal : HookName) :
    (hookEnding signal none .finished).code =
      if signal.cancels then 3 else 128 + signal.number := by
  cases signal <;> rfl

theorem hook_exit_commits_status (signal : HookName) (status : Fin 256) (force : Bool) :
    (hookEnding signal none (.exit status force)).code = status.val := rfl

/-- A signal with no hook before the outcome is decided cancels `INT` and `TERM` runs with status 3. -/
theorem unhooked_cancel_exits_three (signal : HookName) (cancels : signal.cancels = true) :
    (defaultEnding signal).code = 3 := by
  simp [defaultEnding, cancels, Ending.code]

/-- When the hook ends before the outcome is decided, the signal has been forwarded to
the children the run started. -/
theorem forwarded_after_undecided_hook (state : State) (signal : HookName) (result : HookResult)
    (running : state.phase = .hookRunning signal) (undecided : state.decided = none) :
    (step state (.hookEnd result)).1.forwarded = true := by
  simp [step, running, undecided]

/-- A cleanup failure after any ending is a runtime failure (status 3), except
that an earlier failure stays. -/
theorem cleanup_failure_after_decided_success (state : State) (ending : Ending)
    (kept : state.verdict = some ending) (success : ending.isFailure = false) :
    finalEnding state ending true = .runtimeFailure := by
  have failing : Ending.runtimeFailure.isFailure = true := rfl
  simp [finalEnding, kept, settle, success, failing]

/-- Cancellation leaves every open scope with an error, so cleanup runs every
`defer` and `errdefer` action of those scopes. -/
theorem cancellation_runs_every_action (actions : List CleanupOrder.Action) (i : Nat)
    (hi : i < actions.length) : i ∈ (CleanupOrder.unwind actions true).1 := by
  obtain ⟨action, ha⟩ : ∃ action, actions[i]? = some action :=
    ⟨actions[i], List.getElem?_eq_getElem hi⟩
  cases hk : action.kind with
  | onError =>
    exact (CleanupOrder.unwind_onError_due actions true i action hi ha hk).mpr (.inl rfl)
  | always => exact CleanupOrder.unwind_unconditional actions true i action hi ha (.inl hk)
  | managedRelease => exact CleanupOrder.unwind_unconditional actions true i action hi ha (.inr hk)

theorem canceled_cleanup_runs_with_error (state : State) (signal : HookName)
    (verdict : state.verdict = some (defaultEnding signal)) : cleanupWithError state = true := by
  unfold cleanupWithError defaultEnding at *
  rw [verdict]
  split <;> simp [Ending.isFailure]

private def finishTermHook (decided : Option Ending) (result : HookResult) : State :=
  (step { phase := .hookRunning .term, decided } (.hookEnd result)).1

example :
    let state := finishTermHook (some (.scriptChosen 5)) (.exit 4 false)
    cleanupWithError state = true ∧ finalEnding state .success false = .scriptChosen 4 := by decide

example :
    let state := finishTermHook (some (.scriptChosen 5)) (.exit 0 false)
    cleanupWithError state = false ∧ finalEnding state .success false = .scriptChosen 5 := by decide

example : cleanupWithError (finishTermHook none (.exit 4 false)) = false := by decide

example : cleanupWithError (finishTermHook (some .success) .failed) = true := by decide

/-! ## Startup dispositions -/

/-- A signal action a process inherits or installs. -/
inductive Disposition where
  | default | ignore | handler
  deriving DecidableEq, Repr

/-- The signals whose inherited action the script runner reads at startup. -/
inductive StartupSignal where
  | int | term | chld
  deriving DecidableEq, Repr

/-- The action the script runner leaves in place at startup. An inherited
ignored `INT` or `TERM` stays ignored across an `exec` into XSH; an inherited
ignored `CHLD` is restored to its default, because a kernel that discards child
statuses would leave every started command unobservable. -/
def startupDisposition : StartupSignal → Disposition → Disposition
  | .int, .ignore | .term, .ignore => .ignore
  | .int, _ | .term, _ => .handler
  | .chld, .ignore => .default
  | .chld, inherited => inherited

theorem ignored_cancel_signals_stay_ignored :
    startupDisposition .int .ignore = .ignore ∧ startupDisposition .term .ignore = .ignore :=
  ⟨rfl, rfl⟩

theorem child_status_never_ignored (inherited : Disposition) :
    startupDisposition .chld inherited ≠ .ignore := by
  cases inherited <;> simp [startupDisposition]

/-- Lexical binding observations at the three boundaries of a hook.
This model says nothing about external effects or values reached through them. -/
structure HookBindingObservation (α : Type) where
  hookBefore : α
  hookAfter : α
  cleanup : α
  deriving DecidableEq, Repr

/-- Enter with the value saved at arming, assignment changes only the hook's
binding, and return to the live-at-delivery binding for outer cleanup. -/
def observeHookBinding (armed live : α) (assign : α → α) : HookBindingObservation α :=
  ⟨armed, assign armed, live⟩

theorem hook_binding_is_local (armed live : α) (assign : α → α) :
    (observeHookBinding armed live assign).hookBefore = armed ∧
    (observeHookBinding armed live assign).hookAfter = assign armed ∧
    (observeHookBinding armed live assign).cleanup = live :=
  ⟨rfl, rfl, rfl⟩

private def bindingRows (observation : HookBindingObservation Nat) : String :=
  s!"hook before {observation.hookBefore}\nhook after {observation.hookAfter}\ndefer live {observation.cleanup}\n"

theorem signal_hook_binding_fixture :
    bindingRows (observeHookBinding 40 50 (fun _ => 1000)) = bindingFixture := by decide

theorem signal_hook_binding_fixture_rejects_live_read :
    bindingRows (observeHookBinding 50 50 (fun _ => 1000)) ≠ bindingFixture := by decide

theorem signal_hook_binding_fixture_rejects_copy_back :
    bindingRows (⟨40, 1000, 1000⟩ : HookBindingObservation Nat) ≠ bindingFixture := by decide

end Xsh.Host.SignalShutdown
