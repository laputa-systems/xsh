import Xsh.Host.Argv
import Xsh.Core.DeadlinePolicy

/-!
Section 10.4 of the reference: the `cd`, `env`, `tempdir`, `within` and `with`
scopes.

**Context scopes.** `cd (path) { ... }` runs its body with another evaluator
working directory, and `env (overlay) { ... }` with environment overrides.
`exec` runs a block of `Step`s and states where each scope restores: when the
body ends for any reason (completion, propagation, `return`, loop control,
cancellation, failure), the scope runs the body's defers and then puts back
the directory or environment it entered with (`cd_restores_directory`,
`env_restores_environment`, `defers_run_inside_the_scope`). A `cd` scope
changes only the directory, so an environment assignment made in its body
stays (`cd_keeps_environment_writes`), while one made in an `env` scope's body
ends with that scope. Scopes never change the host process's own working
directory or environment: they change the evaluator's, which children inherit.
The command spellings `cd PATH { }` and `env NAME=value { }` are
`parse.scope-command`.

**Environment values.** An overlay value, a `NAME=value` word, an `e"NAME"`
assignment and the `env` of a command plan or native test run all convert a
value to an environment entry with `envBytes`: a scalar as its argv item
(11.4, `Xsh.Host.Argv.item`), and a `List[Path]` as its entries' native bytes
joined with `:`, where an entry containing `:` fails with `env-value` instead
of becoming two entries (`path_list_round_trips`). `null` is rejected rather
than meaning "unset". A list of anything else is `check.env-value` at check
time (`check.argv-conversion` in a `NAME=value` word) and `env-value` at run
time where its type is not known; a `NAME=$list` word keeps its older rule for
any other list, which accepts exactly one item.

**`within`.** `within DURATION { ... }` runs its body under a deadline. The
deadline is noticed at checkpoints. At a checkpoint the earliest passed
deadline among the open scopes is delivered (`Xsh.Core.DeadlinePolicy.choose`):
its own scope returns `Err` (an `Error` that implements `Timeout`), every scope
inside it ends without reporting, and scopes outside it stay open
(`checkpoint`, `nearest_deadline_wins`). A body that reaches its end returns
`Ok`, however late.

**`with`.** `with NAME = VALUE, ... { ... }` binds built-in resources (`FsRoot`,
`FsLock`, `SshSession`; any other type is `check.with-resource`) left to right
and releases them right to left on every way out (`withScope`,
`release_order_reverses_bind_order`). When a later value fails to open, the
resources already bound are released before the failure goes on. The scope's
`Err` is the first release failure in release order, and only after a body
that reached its end; after a body that failed or left early the body's
failure or exit stays primary and every release failure is a cleanup report.
A resource the body already released is skipped.

**`tempdir`.** `tempdir NAME { ... }` and `tempdir NAME at PATH { ... }` bind a
directory and register its removal as a deferred action before the body runs
(`tempdirScope`). The scope's `Err` reports only a failure to enter (create the
fresh directory, or clear `PATH` and create it); the body does not run. A
removal failure after a body that failed is a cleanup report and the body's
failure stays primary; after a body that succeeded it leaves the enclosing
function as any deferred action's failure does. The tail value is computed
before the directory is removed.
-/

namespace Xsh.Host.Scope

open Xsh.Host

/-! ## Context scopes -/

/-- The evaluator environment: names to values, one entry per name. -/
abbrev Env := List (Bytes × Bytes)

def Env.get (env : Env) (name : Bytes) : Option Bytes := env.lookup name

/-- Set one variable: the old entry goes, the new one is added. -/
def Env.set (env : Env) (name value : Bytes) : Env :=
  env.filter (fun entry => entry.1 != name) ++ [(name, value)]

/-- Apply an overlay's entries in order. -/
def Env.overlay (env : Env) (entries : List (Bytes × Bytes)) : Env :=
  entries.foldl (fun current entry => current.set entry.1 entry.2) env

/-- The evaluator state the context scopes change. -/
structure State where
  cwd : Bytes
  env : Env
  deriving DecidableEq, Repr

/-- The directory `cd (path)` enters: an absolute path as written, a relative
one below the current directory. -/
def resolve (cwd path : Bytes) : Bytes :=
  if path.head? = some 47 then path else cwd ++ [47] ++ path

/-- A statement of a block, as far as context scopes see it. -/
inductive Step where
  /-- Start a child: it inherits the evaluator's directory and environment. -/
  | observe
  /-- `e"NAME" = value`. -/
  | assign (name value : Bytes)
  /-- `cd (path) { body }`. -/
  | cd (path : Bytes) (body : List Step)
  /-- `env (overlay) { body }`, the overlay already converted (`envBytes`). -/
  | env (overlay : List (Bytes × Bytes)) (body : List Step)
  /-- `defer { body }`: runs when the enclosing block ends. -/
  | defer (body : List Step)
  /-- The block stops here: a propagated failure, `return`, `break`, `continue`,
  `exit`, cancellation or a deadline. -/
  | leave
  /-- `try { body }`: a failure that leaves the body stops here. -/
  | try (body : List Step)
  deriving Repr

/-- The result of running steps: the state after them, the state each started
child saw, in order, and whether the block is being left early. -/
structure Outcome where
  state : State
  observed : List State
  leaving : Bool
  deriving Repr

mutual
/-- Run one step. -/
def execStep (state : State) : Step → Outcome
  | .observe => ⟨state, [state], false⟩
  | .assign name value => ⟨{ state with env := state.env.set name value }, [], false⟩
  | .cd path body =>
    let inner := execBlock { state with cwd := resolve state.cwd path } body
    ⟨{ inner.state with cwd := state.cwd }, inner.observed, inner.leaving⟩
  | .env overlay body =>
    let inner := execBlock { state with env := state.env.overlay overlay } body
    ⟨{ inner.state with env := state.env }, inner.observed, inner.leaving⟩
  | .defer _ => ⟨state, [], false⟩
  | .leave => ⟨state, [], true⟩
  | .try body =>
    let inner := execBlock state body
    ⟨inner.state, inner.observed, false⟩

/-- Run a block. A `defer` registers its body: it runs after the rest of the
block, however the rest ends, so deferred bodies run last-registered first. -/
def execBlock (state : State) : List Step → Outcome
  | [] => ⟨state, [], false⟩
  | .defer deferred :: rest =>
    let main := execBlock state rest
    let cleanup := execBlock main.state deferred
    ⟨cleanup.state, main.observed ++ cleanup.observed, main.leaving⟩
  | step :: rest =>
    let first := execStep state step
    if first.leaving then first
    else
      let after := execBlock first.state rest
      ⟨after.state, first.observed ++ after.observed, after.leaving⟩
end

/-- The states the children of a program saw, from an initial state. -/
def exec (state : State) (program : List Step) : List State :=
  (execBlock state program).observed

theorem cd_restores_directory (state : State) (path : Bytes) (body : List Step) :
    (execStep state (.cd path body)).state.cwd = state.cwd := rfl

theorem env_restores_environment (state : State) (overlay : List (Bytes × Bytes)) (body : List Step) :
    (execStep state (.env overlay body)).state.env = state.env := rfl

/-- However the body ends (with `leaving` either way), a `cd` scope restores the
directory, and its result reports the body's way out unchanged. -/
theorem cd_restores_on_every_exit (state : State) (path : Bytes) (body : List Step) :
    (execStep state (.cd path body)).state.cwd = state.cwd ∧
      (execStep state (.cd path body)).leaving =
        (execBlock { state with cwd := resolve state.cwd path } body).leaving :=
  ⟨rfl, rfl⟩

/-- A `cd` scope restores only the directory: an environment write in its body stays. -/
theorem cd_keeps_environment_writes (state : State) (path name value : Bytes) :
    (execStep state (.cd path [.assign name value])).state.env = state.env.set name value := by
  simp [execStep, execBlock]

/-- An `e"NAME"` write inside an `env` scope ends with the scope. -/
theorem env_scope_undoes_writes (state : State) (overlay : List (Bytes × Bytes))
    (name value : Bytes) :
    (execStep state (.env overlay [.assign name value])).state = state := by
  simp [execStep, execBlock]

/-- The body's defers run inside the scope: a child started by a deferred
action still sees the scope's directory, and the directory is restored after. -/
theorem defers_run_inside_the_scope (state : State) (path : Bytes) :
    (execStep state (.cd path [.defer [.observe], .leave])).observed =
      [{ state with cwd := resolve state.cwd path }] := by
  simp [execStep, execBlock]

/-- A child started in a `cd` scope sees the scope's directory. -/
theorem child_sees_scope_directory (state : State) (path : Bytes) :
    exec state [.cd path [.observe]] = [{ state with cwd := resolve state.cwd path }] := by
  simp [exec, execStep, execBlock]

/-- A failure that leaves a scope is stopped by the enclosing `try`, and the
code after it runs in the restored directory. -/
theorem try_after_scope_failure (state : State) (path : Bytes) :
    exec state [.try [.cd path [.leave]], .observe] = [state] := by
  simp [exec, execStep, execBlock]

/-! ## Environment values -/

/-- A value as it becomes an environment entry. -/
inductive EnvValue where
  /-- A scalar, converted as an argv item. -/
  | scalar (value : Argv.Value)
  /-- A `List[Path]`, its entries' native bytes. -/
  | pathList (entries : List Bytes)
  deriving Repr

/-- Why a value did not become an environment entry. -/
inductive EnvRejection where
  /-- The scalar did not convert (11.4), including `null` and NUL bytes. -/
  | argv (rejection : Argv.Rejection)
  /-- A path-list entry contains the separator `:` (`env-value`). -/
  | separator (index : Nat)
  /-- A list value that is not a `List[Path]` (`check.env-value`, or `env-value`
  at run time). -/
  | notPathList
  deriving DecidableEq, Repr

/-- The separator of a search path: `:`. -/
def separator : UInt8 := 58

/-- Join path-list entries with `:`. -/
def joinPathList : List Bytes → Bytes
  | [] => []
  | [entry] => entry
  | entry :: rest => entry ++ [separator] ++ joinPathList rest

/-- Read a search path back, as `env.PathList.NAME` does: split on `:`. -/
def splitPathList (value : Bytes) : List Bytes :=
  (value.splitOn separator)

/-- The first entry that contains the separator, if any. -/
def separatorIndex (entries : List Bytes) : Option Nat :=
  entries.findIdx? (fun entry => separator ∈ entry)

/-- The bytes of one environment value. -/
def envBytes : EnvValue → Except EnvRejection Bytes
  | .scalar (.list _) => .error .notPathList
  | .scalar value =>
    match Argv.item value with
    | .ok bytes => .ok bytes
    | .error rejection => .error (.argv rejection)
  | .pathList entries =>
    match separatorIndex entries with
    | some index => .error (.separator index)
    | none =>
      let joined := joinPathList entries
      if 0 ∈ joined then .error (.argv .nul) else .ok joined

/-- A `NAME=$list` word's older rule for a list that is not a `List[Path]`:
exactly one item, which converts as a scalar. -/
def wordListValue (items : List Argv.Value) : Except EnvRejection Bytes :=
  match items with
  | [item] =>
    match Argv.item item with
    | .ok bytes => .ok bytes
    | .error rejection => .error (.argv rejection)
  | _ => .error .notPathList

theorem empty_path_list_is_empty_value : envBytes (.pathList []) = .ok [] := by
  simp [envBytes, separatorIndex, joinPathList]

theorem null_is_not_unset : envBytes (.scalar (.rejected .null)) = .error (.argv (.kind .null)) := rfl

theorem entry_with_separator_fails (entries : List Bytes) (index : Nat)
    (found : separatorIndex entries = some index) :
    envBytes (.pathList entries) = .error (.separator index) := by
  simp [envBytes, found]

/-- A list of entries none of which contains `:` reads back as itself. -/
theorem path_list_round_trips (entries : List Bytes) (nonempty : entries ≠ [])
    (noSeparator : ∀ entry ∈ entries, separator ∉ entry) :
    splitPathList (joinPathList entries) = entries := by
  induction entries with
  | nil => exact absurd rfl nonempty
  | cons entry rest ih =>
    have here : separator ∉ entry := noSeparator entry (by simp)
    cases rest with
    | nil => simpa [splitPathList, joinPathList] using List.splitOn_eq_singleton here
    | cons next more =>
      have tail := ih (by simp) (fun e mem => noSeparator e (by simp_all))
      simp only [splitPathList, joinPathList] at tail ⊢
      rw [List.append_assoc, List.singleton_append, List.splitOn_append_cons_self_of_not_mem here,
        tail]

/-! ## `within` -/

/-- The deadlines of the open `within` scopes, outermost first, as ticks. The
deadline policy picks the earliest passed one, the outermost among equals. -/
def deadlineState (deadlines : List Nat) : Core.DeadlinePolicy.State Nat Unit :=
  ⟨(List.range deadlines.length).zip deadlines |>.map (fun (index, tick) => ⟨index, tick, (), false⟩), false⟩

/-- How each open `within` scope ends at a checkpoint at time `now`. -/
inductive WithinEnd where
  /-- The scope returns `Err`, an `Error` that implements `Timeout`. -/
  | timedOut
  /-- The scope ends without reporting: an outer deadline passed. -/
  | endedByOuter
  /-- The scope stays open. -/
  | open
  deriving DecidableEq, Repr

/-- The index of the scope whose deadline is delivered at a checkpoint. -/
def delivered (now : Nat) (deadlines : List Nat) : Option Nat :=
  Core.DeadlinePolicy.choose now (deadlineState deadlines).deadlines

/-- What each open scope does at a checkpoint at time `now`. -/
def checkpoint (now : Nat) (deadlines : List Nat) : List WithinEnd :=
  match delivered now deadlines with
  | none => deadlines.map fun _ => .open
  | some owner =>
    (List.range deadlines.length).map fun index =>
      if index < owner then .open else if index = owner then .timedOut else .endedByOuter

/-- At most one scope reports the deadline, and only scopes inside it end with it. -/
theorem one_scope_reports (now : Nat) (deadlines : List Nat) (owner : Nat)
    (chosen : delivered now deadlines = some owner) :
    ∀ index < deadlines.length,
      ((checkpoint now deadlines)[index]? = some .timedOut ↔ index = owner) ∧
      ((checkpoint now deadlines)[index]? = some .open ↔ index < owner) := by
  intro index bound
  simp only [checkpoint, chosen]
  simp [bound]
  constructor
  · by_cases lt : index < owner
    · simp [lt]; omega
    · by_cases eq : index = owner <;> simp [lt, eq]
  · by_cases lt : index < owner
    · simp [lt]; omega
    · by_cases eq : index = owner <;> simp [lt, eq]

private theorem deadlineState_get (deadlines : List Nat) (index : Nat) (bound : index < deadlines.length) :
    ∃ h : index < (deadlineState deadlines).deadlines.length,
      ((deadlineState deadlines).deadlines[index]).tick = deadlines[index] ∧
        ((deadlineState deadlines).deadlines[index]).delivered = false := by
  refine ⟨by simp [deadlineState, bound], ?_⟩
  simp [deadlineState]

/-- The nearest deadline wins: the delivered deadline has passed, and no other
open scope's deadline passed before it. -/
theorem nearest_deadline_wins (now : Nat) (deadlines : List Nat) (owner : Nat)
    (chosen : delivered now deadlines = some owner) :
    ∃ h : owner < deadlines.length, deadlines[owner] ≤ now ∧
      ∀ other (ho : other < deadlines.length), deadlines[other] ≤ now →
        deadlines[owner] ≤ deadlines[other] := by
  have law := (Core.DeadlinePolicy.policy_contract now (deadlineState deadlines) 0 0 ()
    []).1.2 owner chosen
  obtain ⟨h, passed, least⟩ := law
  have hOwner : owner < deadlines.length := by simpa [deadlineState] using h
  refine ⟨hOwner, ?_, ?_⟩
  · simpa [Core.DeadlinePolicy.eligible, deadlineState] using passed
  · intro other ho otherPassed
    have hOther : other < (deadlineState deadlines).deadlines.length := by
      simpa [deadlineState] using ho
    have := (least other hOther (by
      simpa [Core.DeadlinePolicy.eligible, deadlineState] using otherPassed)).1
    simpa [deadlineState] using this

/-- No deadline has passed: every scope stays open. -/
theorem nothing_passed_stays_open (now : Nat) (deadlines : List Nat)
    (early : ∀ tick ∈ deadlines, now < tick) :
    checkpoint now deadlines = deadlines.map fun _ => .open := by
  have : delivered now deadlines = none := by
    cases h : delivered now deadlines with
    | none => rfl
    | some owner =>
      obtain ⟨hOwner, passed, _⟩ := nearest_deadline_wins now deadlines owner h
      have := early _ (List.getElem_mem hOwner)
      omega
  simp [checkpoint, this]

/-! ## `with` -/

/-- One binding of a `with` scope, as far as its outcome depends on it. -/
structure Binding where
  /-- The value opened (`fs.open_root(path)?` succeeded). -/
  opened : Bool := true
  /-- The release would succeed. -/
  releases : Bool := true
  /-- The body released it already (`root.close()`, `fs.unlock(lock)`). -/
  releasedEarly : Bool := false
  deriving DecidableEq, Repr

/-- How the body of a `with` or `tempdir` scope ended. -/
inductive BodyEnd where
  /-- The body reached its end. -/
  | complete
  /-- `return`, `break`, `continue`, `exit`, cancellation, a deadline, or a
  failure that propagates: the body's own way out. -/
  | early
  deriving DecidableEq, Repr

/-- What a `with` scope did. -/
structure WithOutcome where
  /-- The bindings released, in order, by index. -/
  released : List Nat
  /-- The binding whose failure to open goes on, if one failed. -/
  openFailure : Option Nat
  /-- Whether the body ran. -/
  bodyRan : Bool
  /-- The scope's `Err`: a release that failed after the body reached its end. -/
  err : Option Nat
  /-- Release failures reported as cleanup failures (8.7). -/
  cleanupReports : List Nat
  deriving DecidableEq, Repr

/-- The bindings that opened, from the left, before the first that did not. -/
def boundCount (bindings : List Binding) : Nat :=
  (bindings.takeWhile (·.opened)).length

/-- Release order: right to left over the bound bindings, skipping one the body
released already. -/
def releaseOrder (bindings : List Binding) (bound : Nat) : List Nat :=
  ((List.range bound).filter fun index =>
    !((bindings[index]?.map (·.releasedEarly)).getD false)).reverse

/-- The release failures, in release order. -/
def releaseFailures (bindings : List Binding) (bound : Nat) : List Nat :=
  (releaseOrder bindings bound).filter fun index =>
    !((bindings[index]?.map (·.releases)).getD true)

/-- The outcome of `with` over `bindings` with a body that ends as `body`. -/
def withScope (bindings : List Binding) (body : BodyEnd) : WithOutcome :=
  let bound := boundCount bindings
  let failures := releaseFailures bindings bound
  if bound < bindings.length then
    ⟨releaseOrder bindings bound, some bound, false, none, failures⟩
  else
    match body with
    | .complete => ⟨releaseOrder bindings bound, none, true, failures.head?, failures.drop 1⟩
    | .early => ⟨releaseOrder bindings bound, none, true, none, failures⟩

theorem withScope_released (bindings : List Binding) (body : BodyEnd) :
    (withScope bindings body).released = releaseOrder bindings (boundCount bindings) := by
  by_cases h : boundCount bindings < bindings.length <;> cases body <;> simp [withScope, h]

private theorem takeWhile_all {α : Type} (p : α → Bool) :
    ∀ (items : List α), (∀ item ∈ items, p item = true) → items.takeWhile p = items
  | [], _ => rfl
  | item :: rest, all => by
    rw [List.takeWhile_cons_of_pos (all item (by simp))]
    rw [takeWhile_all p rest (fun x mem => all x (by simp [mem]))]

theorem release_order_reverses_bind_order (bindings : List Binding)
    (noneEarly : ∀ binding ∈ bindings, binding.releasedEarly = false)
    (allOpen : ∀ binding ∈ bindings, binding.opened = true) (body : BodyEnd) :
    (withScope bindings body).released = (List.range bindings.length).reverse := by
  have bound : boundCount bindings = bindings.length := by
    simp only [boundCount]
    rw [takeWhile_all _ bindings allOpen]
  have keep : ∀ index ∈ List.range bindings.length,
      (!((bindings[index]?.map (·.releasedEarly)).getD false)) = true := by
    intro index mem
    have lt : index < bindings.length := by simpa using mem
    simp [List.getElem?_eq_getElem lt, noneEarly _ (List.getElem_mem lt)]
  have order : releaseOrder bindings bindings.length = (List.range bindings.length).reverse := by
    simp only [releaseOrder]
    rw [List.filter_eq_self.mpr keep]
  cases body <;> simp [withScope, bound, order]

/-- Each bound resource is released at most once. -/
theorem released_once (bindings : List Binding) (body : BodyEnd) :
    (withScope bindings body).released.Nodup := by
  have range : (List.range (boundCount bindings)).Nodup := List.nodup_range
  have filtered := range.sublist (List.filter_sublist (p := fun index =>
    !((bindings[index]?.map (·.releasedEarly)).getD false)) (l := List.range (boundCount bindings)))
  have this : (releaseOrder bindings (boundCount bindings)).Nodup := by
    simp only [releaseOrder, List.Nodup]
    rw [List.pairwise_reverse]
    exact filtered.imp (fun h => fun eq => h eq.symm)
  rw [withScope_released]
  exact this

/-- The scope's `Err` is the first release failure in release order, and only
after a body that reached its end. -/
theorem err_is_first_release_failure (bindings : List Binding) (body : BodyEnd) :
    (withScope bindings body).err =
      if boundCount bindings < bindings.length ∨ body = .early then none
      else (releaseFailures bindings (boundCount bindings)).head? := by
  by_cases h : boundCount bindings < bindings.length <;> cases body <;> simp [withScope, h]

/-- A release never replaces the body's failure: after a body that left early,
every release failure is a cleanup report. -/
theorem early_exit_keeps_body_primary (bindings : List Binding) :
    (withScope bindings .early).err = none ∧
      (withScope bindings .early).cleanupReports =
        releaseFailures bindings (boundCount bindings) := by
  by_cases h : boundCount bindings < bindings.length <;> simp [withScope, h]

/-- When a later value fails to open, the body does not run and the resources
already bound are released. -/
theorem open_failure_releases_bound (bindings : List Binding) (body : BodyEnd)
    (failed : boundCount bindings < bindings.length) :
    (withScope bindings body).bodyRan = false ∧
      (withScope bindings body).openFailure = some (boundCount bindings) ∧
      (withScope bindings body).released = releaseOrder bindings (boundCount bindings) := by
  simp [withScope, failed]

/-! ## `tempdir` -/

/-- What a `tempdir` scope did. -/
structure TempdirOutcome where
  /-- The scope's `Err`: the directory could not be made (or `PATH` cleared). -/
  err : Bool
  bodyRan : Bool
  /-- The removal ran (after the body's defers). -/
  removed : Bool
  /-- The removal failed after a body that succeeded: the failure leaves the
  enclosing function as a deferred action's does. -/
  removalPropagates : Bool
  /-- The removal failed after a body that failed: a cleanup report. -/
  removalReported : Bool
  deriving DecidableEq, Repr

/-- The outcome of a `tempdir` scope. -/
def tempdirScope (entered : Bool) (body : BodyEnd) (removalSucceeds : Bool) : TempdirOutcome :=
  if !entered then ⟨true, false, false, false, false⟩
  else
    match body with
    | .complete => ⟨false, true, true, !removalSucceeds, false⟩
    | .early => ⟨false, true, true, false, !removalSucceeds⟩

theorem tempdir_err_only_on_entry (entered : Bool) (body : BodyEnd) (removalSucceeds : Bool) :
    (tempdirScope entered body removalSucceeds).err = !entered := by
  cases entered <;> cases body <;> rfl

theorem tempdir_removed_whenever_entered (body : BodyEnd) (removalSucceeds : Bool) :
    (tempdirScope true body removalSucceeds).removed = true := by
  cases body <;> rfl

theorem tempdir_body_failure_stays_primary (removalSucceeds : Bool) :
    (tempdirScope true .early removalSucceeds).removalPropagates = false := rfl

end Xsh.Host.Scope
