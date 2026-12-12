import Xsh.Host.Process
import Xsh.Core.CleanupOrder

/-!
Sections 11.7 to 11.9 of the reference: `spawn`, `wait` and `cancel`,
ownership of live resources, and command plans.

`Handles` is what each process handle a script holds stands for: a live
child, with the outcome waiting for it gives, or a child that a `wait`, a
`cancel` or its owning scope has consumed. `wait` consumes a live child and
fails with `Unknown` on a consumed one. `cancel` consumes the child too and is
idempotent: on a consumed handle it does nothing and succeeds
(`cancel_twice_is_cancel_once`); only an unknown signal name fails it.
`waitAll` is `wait [h1, h2, ...]`: it waits for each handle in order, a
repeated handle being an `Unknown` failure, keeps draining after an error
(`waitAll_drains`), and returns the first error without partial statuses. A
`NetJob` is consumed the same way, but either operation fails on a consumed
job (`netJobNotLive`).

`scopeExit` is the order of 11.8's two phases: the scope first stops what it
owns (`stop`), then runs its `defer` actions in `Xsh.Core.CleanupOrder.unwind`
order, then closes its still-owned roots and unlocks its still-owned locks,
newest first (`close`), skipping what a defer released. `owner` is the scope
that owns a resource after it flows into enclosing values; lending never moves
it. `releaseEstablished` is when `check.use-after-release` holds a local
consumed.

`PlanArg` is the named arguments of `process.command_argv`, `planArgs` their
check (`check.named-arg` for an unknown or duplicate argument),
`spawnConflict` the options `spawn` refuses together, and
`planChild` the vector the child receives: `argv` exactly, whatever `target`
names. `process.run(plan)` yields the outcome of waiting (`runPlan`): a status
for any completed process.

`formal/corpus/host/cases/processes/` holds the cases the runtime is checked
against (`scripts/HostTrace/Processes.lean`).
-/

namespace Xsh.Host.Process

open Xsh.Host

/-! ### 11.7 `spawn`, `wait`, and `cancel` -/

/-- A process handle's child. -/
inductive Handle where
  /-- A child no `wait` or `cancel` has consumed; waiting gives `outcome`: its
  status (a nonzero exit or signal death is data), or a failure such as `Timeout`. -/
  | live (outcome : Except ProcessError ChildStatus)
  | consumed
  deriving Repr

/-- Every handle a script holds, by handle id. -/
abbrev Handles := Nat → Handle

def consumeHandle (handles : Handles) (id : Nat) : Handles :=
  fun other => if other = id then .consumed else handles other

/-- `wait handle`. -/
def wait (handles : Handles) (id : Nat) : Handles × Except ProcessError ChildStatus :=
  match handles id with
  | .live outcome => (consumeHandle handles id, outcome)
  | .consumed => (handles, .error .unknown)

/-- Whether `cancel` names a signal it can send. -/
inductive SignalName where
  | known
  | unknown
  deriving DecidableEq, Repr

/-- The error of `cancel` with a signal name it cannot send. -/
def invalidSignal : ProcessError := .invalidSignal

/-- `handle.cancel(signal:, kill_after:)`: signals and reaps a live child, does
nothing on a consumed one, and fails only on an unknown signal name. -/
def cancel (handles : Handles) (id : Nat) (signal : SignalName := .known) :
    Handles × Except ProcessError Unit :=
  match signal with
  | .unknown => (handles, .error invalidSignal)
  | .known => (consumeHandle handles id, .ok ())

/-- `wait [h1, h2, ...]`. -/
def waitAll (handles : Handles) (ids : List Nat) : Handles × Except ProcessError (List ChildStatus) :=
  go handles [] [] none ids
where
  go (handles : Handles) (seen : List Nat) (statuses : List ChildStatus)
      (first : Option ProcessError) : List Nat → Handles × Except ProcessError (List ChildStatus)
    | [] => (handles, match first with
      | some error => .error error
      | none => .ok statuses.reverse)
    | id :: rest =>
      if id ∈ seen then go handles seen statuses (first.or (some .unknown)) rest
      else
        let (after, outcome) := wait handles id
        match outcome with
        | .ok status => go after (id :: seen) (status :: statuses) first rest
        | .error error => go after (id :: seen) statuses (first.or (some error)) rest

/-- A `NetJob`: its first `wait()` or `cancel()` consumes it. -/
inductive NetJob where
  | live
  | consumed
  deriving DecidableEq, Repr

inductive NetJobError where
  | netJobNotLive
  deriving DecidableEq, Repr

/-- `job.wait()` and `job.cancel()` alike. -/
def netJobRelease : NetJob → NetJob × Except NetJobError Unit
  | .live => (.consumed, .ok ())
  | .consumed => (.consumed, .error .netJobNotLive)

theorem consumeHandle_twice (handles : Handles) (id : Nat) :
    consumeHandle (consumeHandle handles id) id = consumeHandle handles id := by
  funext other
  simp only [consumeHandle]
  split <;> simp_all

theorem cancel_twice_is_cancel_once (handles : Handles) (id : Nat) :
    cancel (cancel handles id).1 id = cancel handles id := by
  simp [cancel, consumeHandle_twice]

theorem cancel_always_succeeds (handles : Handles) (id : Nat) : (cancel handles id).2 = .ok () := rfl

theorem cancel_after_wait_succeeds (handles : Handles) (id : Nat) :
    (cancel (wait handles id).1 id).2 = .ok () := rfl

theorem wait_consumes (handles : Handles) (id : Nat) : (wait handles id).1 id = .consumed := by
  unfold wait
  split <;> simp_all [consumeHandle]

theorem wait_of_consumed (handles : Handles) (id : Nat) (consumed : handles id = .consumed) :
    wait handles id = (handles, .error .unknown) := by
  simp [wait, consumed]

theorem wait_after_wait_fails (handles : Handles) (id : Nat) :
    (wait (wait handles id).1 id).2 = .error .unknown := by
  rw [wait_of_consumed _ _ (wait_consumes handles id)]

theorem wait_after_cancel_fails (handles : Handles) (id : Nat) :
    (wait (cancel handles id).1 id).2 = .error .unknown := by
  rw [wait_of_consumed _ _ (by simp [cancel, consumeHandle])]

theorem exit_status_is_data (handles : Handles) (id : Nat) (status : ChildStatus)
    (running : handles id = .live (.ok status)) : (wait handles id).2 = .ok status := by
  simp [wait, running]

theorem waitAll_go_keeps_consumed (handles : Handles) (seen : List Nat) (statuses : List ChildStatus)
    (first : Option ProcessError) (ids : List Nat) (id : Nat) (consumed : handles id = .consumed) :
    (waitAll.go handles seen statuses first ids).1 id = .consumed := by
  induction ids generalizing handles seen statuses first with
  | nil => simpa [waitAll.go]
  | cons next rest ih =>
    simp only [waitAll.go]
    split
    · exact ih _ _ _ _ consumed
    · have after : (wait handles next).1 id = .consumed := by
        by_cases same : id = next
        · subst same; exact wait_consumes handles id
        · unfold wait; split <;> simp_all [consumeHandle]
      split <;> exact ih _ _ _ _ after

theorem waitAll_go_drains (handles : Handles) (seen : List Nat) (statuses : List ChildStatus)
    (first : Option ProcessError) (ids : List Nat) (id : Nat) (member : id ∈ ids)
    (seenConsumed : ∀ old ∈ seen, handles old = .consumed) :
    (waitAll.go handles seen statuses first ids).1 id = .consumed := by
  induction ids generalizing handles seen statuses first with
  | nil => simp at member
  | cons next rest ih =>
    simp only [waitAll.go]
    have seenAfter : ∀ old ∈ next :: seen, (wait handles next).1 old = .consumed := by
      intro old oldMember
      by_cases same : old = next
      · subst same; exact wait_consumes handles old
      · have : old ∈ seen := by simpa [same] using oldMember
        unfold wait; split <;> simp_all [consumeHandle]
    split
    · rename_i repeated
      rcases List.mem_cons.mp member with here | later
      · subst here
        exact waitAll_go_keeps_consumed _ _ _ _ _ _ (seenConsumed id repeated)
      · exact ih _ _ _ _ later seenConsumed
    · rcases List.mem_cons.mp member with here | later
      · subst here
        split <;> exact waitAll_go_keeps_consumed _ _ _ _ _ _ (wait_consumes handles id)
      · split <;> exact ih _ _ _ _ later seenAfter

theorem waitAll_drains (handles : Handles) (ids : List Nat) (id : Nat) (member : id ∈ ids) :
    (waitAll handles ids).1 id = .consumed :=
  waitAll_go_drains handles [] [] none ids id member (by simp)

theorem waitAll_go_keeps_first (handles : Handles) (seen : List Nat) (statuses : List ChildStatus)
    (error : ProcessError) (ids : List Nat) :
    (waitAll.go handles seen statuses (some error) ids).2 = .error error := by
  induction ids generalizing handles seen statuses with
  | nil => simp [waitAll.go]
  | cons next rest ih =>
    simp only [waitAll.go]
    split
    · simpa using ih handles seen statuses
    · split <;> simpa using ih _ _ _

theorem waitAll_repeat_fails (handles : Handles) (id : Nat) :
    ∃ error, (waitAll handles [id, id]).2 = .error error := by
  simp only [waitAll, waitAll.go, List.not_mem_nil, ite_false, List.mem_singleton, ite_true]
  split
  · exact ⟨_, rfl⟩
  · exact ⟨_, rfl⟩

theorem net_job_release_twice_fails (job : NetJob) :
    (netJobRelease (netJobRelease job).1).2 = .error .netJobNotLive := by
  cases job <;> rfl

/-! ### 11.8 Ownership of live resources -/

/-- A live resource a scope can own. -/
inductive Resource where
  | stream
  | handle (detached : Bool)
  | netJob
  | root (temporary : Bool)
  | lock
  | sshSession
  deriving DecidableEq, Repr

structure Owned where
  id : Nat
  resource : Resource
  deriving DecidableEq, Repr

/-- What scope exit does, in order. -/
inductive Step where
  | cancelStream (id : Nat)
  | cancelAndReap (id : Nat)
  | releaseToReaper (id : Nat)
  | cancelAndDrain (id : Nat)
  | runDefer (index : Nat)
  /-- Closing a temporary root also removes its directory, through the opened
  directory and never the saved path. -/
  | closeRoot (id : Nat) (removes : Bool)
  | unlock (id : Nat)
  deriving DecidableEq, Repr

/-- The first phase: stopping an owned activity. -/
def stop (owned : Owned) : Option Step :=
  match owned.resource with
  | .stream => some (.cancelStream owned.id)
  | .handle false => some (.cancelAndReap owned.id)
  | .handle true => some (.releaseToReaper owned.id)
  | .netJob => some (.cancelAndDrain owned.id)
  | _ => none

/-- The last phase: closing a still-owned capability. -/
def close (owned : Owned) : Option Step :=
  match owned.resource with
  | .root temporary => some (.closeRoot owned.id temporary)
  | .lock => some (.unlock owned.id)
  | _ => none

/-- Scope exit for the resources a scope owns, in creation order, the ids a
defer released early, and the scope's `defer` actions in registration order. -/
def scopeExit (owned : List Owned) (released : List Nat) (defers : List Xsh.Core.CleanupOrder.Action)
    (leavesWithError : Bool) : List Step :=
  owned.filterMap stop ++
    (Xsh.Core.CleanupOrder.unwind defers leavesWithError).1.map .runDefer ++
    (owned.reverse.filter (fun item => item.id ∉ released)).filterMap close

/-- Where a value holding a resource goes. -/
inductive Flow where
  /-- It becomes part of a value of the enclosing scope at this depth: a
  returned or block value, a `break` value, an assignment to an outer binding,
  or a yielded value. -/
  | into (depth : Nat)
  /-- It is passed as an argument. -/
  | lent
  deriving DecidableEq, Repr

/-- The depth of the scope that owns a resource created at `created`. -/
def owner (created : Nat) (flows : List Flow) : Nat :=
  flows.foldl (fun depth flow => match flow with
    | .into receiving => min depth receiving
    | .lent => depth) created

/-- Where a consuming operation is written, for `check.use-after-release`. -/
inductive Placement where
  | direct
  | branch
  | loop
  | comprehension
  | deferred
  | shortCircuit
  | comparisonOperand
  | pipeline
  | otherFunction
  deriving DecidableEq, Repr

/-- Whether a consuming operation on an exact local establishes that the local
was consumed: only a direct, unconditional one does. -/
def releaseEstablished : Placement → Bool
  | .direct => true
  | _ => false

/-- Whether a later use of a consumed local is `check.use-after-release`.
`ProcessHandle.cancel` stays allowed because it is idempotent. -/
def useAfterRelease (placement : Placement) (laterIsHandleCancel : Bool) : Bool :=
  releaseEstablished placement && !laterIsHandleCancel

theorem stop_precedes_defers (owned : List Owned) (released : List Nat)
    (defers : List Xsh.Core.CleanupOrder.Action) (flag : Bool) :
    scopeExit owned released defers flag =
      owned.filterMap stop ++ ((Xsh.Core.CleanupOrder.unwind defers flag).1.map .runDefer ++
        (owned.reverse.filter (fun item => item.id ∉ released)).filterMap close) := by
  simp [scopeExit, List.append_assoc]

theorem released_is_skipped (owned : List Owned) (released : List Nat)
    (defers : List Xsh.Core.CleanupOrder.Action) (flag : Bool) (id : Nat) (removes : Bool)
    (early : id ∈ released) :
    Step.closeRoot id removes ∉ (owned.reverse.filter (fun item => item.id ∉ released)).filterMap close ∧
      Step.unlock id ∉ (owned.reverse.filter (fun item => item.id ∉ released)).filterMap close := by
  constructor <;>
  · intro member
    obtain ⟨item, kept, closed⟩ := List.mem_filterMap.mp member
    have : item.id ∉ released := by simpa using (List.mem_filter.mp kept).2
    unfold close at closed
    split at closed <;> simp_all

theorem stop_never_closes (owned : Owned) (step : Step) (stopped : stop owned = some step) :
    ∀ id removes, step ≠ .closeRoot id removes ∧ step ≠ .unlock id := by
  intro id removes
  unfold stop at stopped
  split at stopped <;> simp_all <;> subst stopped <;> simp

theorem lending_keeps_owner (created : Nat) (count : Nat) :
    owner created (List.replicate count .lent) = created := by
  unfold owner
  induction count with
  | zero => rfl
  | succ n ih => simpa [List.replicate_succ'] using ih

theorem owner_is_outermost (created : Nat) (flows : List Flow) : owner created flows ≤ created := by
  unfold owner
  suffices ∀ start, flows.foldl (fun depth flow => match flow with
      | .into receiving => min depth receiving
      | .lent => depth) start ≤ start from this created
  induction flows with
  | nil => simp
  | cons flow rest ih =>
    intro start
    simp only [List.foldl_cons]
    cases flow with
    | into receiving => exact Nat.le_trans (ih _) (Nat.min_le_left _ _)
    | lent => exact ih _

theorem only_direct_release_counts (placement : Placement) :
    releaseEstablished placement = true ↔ placement = .direct := by
  cases placement <;> decide

theorem cancel_after_release_is_allowed (placement : Placement) :
    useAfterRelease placement true = false := by
  simp [useAfterRelease]

/-! ### 11.9 Command plans -/

/-- The named arguments of `process.command_argv`. -/
inductive PlanArg where
  | cwd
  | env
  | stdin
  | stdout
  | stderr
  | stdoutAppend
  | stderrAppend
  | timeout
  | cpuMax
  | accept
  | detach
  | newSession
  | ignoreHup
  | sameGroup
  deriving DecidableEq, Repr

def PlanArg.name : PlanArg → String
  | .cwd => "cwd"
  | .env => "env"
  | .stdin => "stdin"
  | .stdout => "stdout"
  | .stderr => "stderr"
  | .stdoutAppend => "stdout_append"
  | .stderrAppend => "stderr_append"
  | .timeout => "timeout"
  | .cpuMax => "cpu_max"
  | .accept => "accept"
  | .detach => "detach"
  | .newSession => "new_session"
  | .ignoreHup => "ignore_hup"
  | .sameGroup => "same_group"

def PlanArg.all : List PlanArg :=
  [.cwd, .env, .stdin, .stdout, .stderr, .stdoutAppend, .stderrAppend, .timeout, .cpuMax,
    .accept, .detach, .newSession, .ignoreHup, .sameGroup]

def PlanArg.ofName? (name : String) : Option PlanArg :=
  PlanArg.all.find? (·.name == name)

/-- Why a plan's named arguments are a check-time error (`check.named-arg`). -/
inductive PlanError where
  | unknown (name : String)
  | duplicate (arg : PlanArg)
  deriving DecidableEq, Repr

/-- The check of a plan's named arguments, as written. -/
def planArgs (names : List String) : Except PlanError (List PlanArg) :=
  go [] names
where
  go (seen : List PlanArg) : List String → Except PlanError (List PlanArg)
    | [] => pure seen.reverse
    | name :: rest => do
      let some arg := PlanArg.ofName? name | throw (.unknown name)
      if seen.contains arg then throw (.duplicate arg)
      go (arg :: seen) rest

/-- Whether `spawn plan` refuses the plan before starting it (`Spawn`):
`same_group` keeps the child in the caller's process group, which `detach` and
`new_session` leave. `process.run` does not read `same_group`. -/
def spawnConflict (args : List PlanArg) : Bool :=
  args.contains .sameGroup && (args.contains .detach || args.contains .newSession)

/-- The program a plan runs and the vector its child receives: `argv` exactly,
whatever `target` names. -/
def planChild (target : Bytes) (argv : List Bytes) : Bytes × List Bytes := (target, argv)

/-- `process.run(plan)`: the outcome of waiting for the child, a status for any
completed process. -/
def runPlan (outcome : Except ProcessError ChildStatus) : Except ProcessError ChildStatus := outcome

theorem plan_argv0_is_the_first_item (target : Bytes) (first : Bytes) (rest : List Bytes) :
    (planChild target (first :: rest)).2.head? = some first := rfl

theorem every_plan_arg_has_its_name (arg : PlanArg) : PlanArg.ofName? arg.name = some arg := by
  cases arg <;> rfl

theorem same_group_conflicts_with_detach :
    spawnConflict [.sameGroup, .detach] = true ∧ spawnConflict [.sameGroup, .newSession] = true := by
  decide

theorem duplicate_plan_arg_is_rejected :
    planArgs ["cwd", "cwd"] = .error (.duplicate .cwd) := by
  rfl

theorem plan_run_status_is_data (status : ChildStatus) : runPlan (.ok status) = .ok status := rfl

end Xsh.Host.Process
