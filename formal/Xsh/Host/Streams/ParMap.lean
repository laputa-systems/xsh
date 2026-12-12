/-!
# `par-map` (SPEC 13.5)

`par-map` runs its callback on a pool of workers, so which items run, and
when, depends on scheduling. The model abstracts the schedule: a run gives
each input item what happened to it. An item either finished with its own
outcome (a value, a failure, or a flow that left the callback), was stopped by
the stage, or never started. A run is valid when every finished item has the
callback's own outcome for that item, and the stage stopped or skipped items
only if some item failed or left: a stop needs a cause.

`decide` is the stage's result: the values in input order when every item
finished with a value; otherwise the earliest item in input order that
failed or left on its own decides the stage. A stopped item never reports.

The facts below are the ones the schedule cannot change: when no item fails
the stage equals `map`, the reported failure is an item's own failure, and a
single failing item is always the one reported. `sequential` is the run with
one worker; with at most one failing item every valid run decides the same,
so the corpus checks multi-worker cases against it.
-/

namespace Xsh.Host.Streams.ParMap

variable {α β ε : Type}

/-- What an item's callback does on its own. -/
inductive Outcome (β ε : Type) where
  | value (result : β)
  | failure (error : ε)
  /-- A `return` that is not an `Err`, a `break` or a `continue`. -/
  | flow
  deriving DecidableEq, Repr

/-- An outcome that stops the stage. -/
def Outcome.ends : Outcome β ε → Bool
  | .value _ => false
  | .failure _ | .flow => true

/-- What happened to one item in a run. -/
inductive Run (β ε : Type) where
  | finished (outcome : Outcome β ε)
  /-- The stage stopped the item before it failed or left on its own. -/
  | stopped
  | notStarted
  deriving DecidableEq, Repr

def Run.ends : Run β ε → Bool
  | .finished outcome => outcome.ends
  | _ => false

def Run.halted : Run β ε → Bool
  | .stopped | .notStarted => true
  | .finished _ => false

/-- The stage's result. -/
inductive Decision (β ε : Type) where
  | values (results : List β)
  | failed (error : ε)
  /-- A flow left an item's callback; it leaves the stage the same way. -/
  | left
  deriving DecidableEq, Repr

def decide : List (Run β ε) → Decision β ε
  | [] => .values []
  | .finished (.value result) :: rest =>
    match decide rest with
    | .values results => .values (result :: results)
    | other => other
  | .finished (.failure error) :: _ => .failed error
  | .finished .flow :: _ => .left
  | .stopped :: rest | .notStarted :: rest => decide rest

/-- Each run belongs to its item: a finished item has its own outcome. -/
def fits (f : α → Outcome β ε) : List α → List (Run β ε) → Prop
  | [], [] => True
  | item :: items, run :: runs =>
    (∀ outcome, run = .finished outcome → outcome = f item) ∧ fits f items runs
  | _, _ => False

/-- A run the scheduler can produce. -/
def Valid (f : α → Outcome β ε) (items : List α) (runs : List (Run β ε)) : Prop :=
  fits f items runs ∧ ((∃ run ∈ runs, run.halted) → ∃ run ∈ runs, run.ends)

/-- One worker: items run in input order until one fails or leaves. -/
def sequential (f : α → Outcome β ε) : List α → List (Run β ε)
  | [] => []
  | item :: rest =>
    if (f item).ends then .finished (f item) :: rest.map fun _ => .notStarted
    else .finished (f item) :: sequential f rest

/-! ### Facts -/

private theorem no_ends_of_values (g : α → β) :
    ∀ (items : List α) (runs : List (Run β ε)), fits (fun item => .value (g item)) items runs →
      ∀ run ∈ runs, run.ends = false
  | [], [], _ => by simp
  | item :: items, run :: runs, ⟨here, rest⟩ => by
    intro other mem
    rcases List.mem_cons.mp mem with eq | mem
    · subst eq
      cases other with
      | finished outcome => simp [Run.ends, here outcome rfl, Outcome.ends]
      | stopped | notStarted => rfl
    · exact no_ends_of_values g items runs rest other mem
  | [], _ :: _, h | _ :: _, [], h => h.elim

private theorem decide_of_values (g : α → β) :
    ∀ (items : List α) (runs : List (Run β ε)), fits (fun item => .value (g item)) items runs →
      (∀ run ∈ runs, run.halted = false) → decide runs = .values (items.map g)
  | [], [], _, _ => rfl
  | item :: items, run :: runs, ⟨here, rest⟩, finished => by
    have tail := decide_of_values g items runs rest (fun other mem => finished other (by simp [mem]))
    cases run with
    | finished outcome => simp [here outcome rfl, decide, tail]
    | stopped | notStarted => simp [Run.halted] at finished
  | [], _ :: _, h, _ | _ :: _, [], h, _ => h.elim

/-- When no item fails or leaves, every valid run of `par-map` gives the
results of `map`, in input order. -/
theorem parMap_eq_map (g : α → β) (items : List α) (runs : List (Run β ε))
    (valid : Valid (fun item => .value (g item)) items runs) :
    decide runs = .values (items.map g) := by
  obtain ⟨fit, cause⟩ := valid
  apply decide_of_values g items runs fit
  intro run mem
  cases halted : run.halted
  · rfl
  · obtain ⟨other, other_mem, ends⟩ := cause ⟨run, mem, halted⟩
    simp [no_ends_of_values g items runs fit other other_mem] at ends

/-- A reported failure is the own failure of an item that finished, and no
earlier item in input order failed or left. -/
theorem failed_is_own_failure (f : α → Outcome β ε) :
    ∀ (items : List α) (runs : List (Run β ε)) (error : ε), fits f items runs →
      decide runs = .failed error →
      ∃ before item after, items = before ++ item :: after ∧ f item = .failure error ∧
        ∃ earlier later, runs = earlier ++ .finished (.failure error) :: later ∧
          earlier.length = before.length ∧ ∀ run ∈ earlier, run.ends = false
  | [], [], _, _, h => by simp [decide] at h
  | item :: items, run :: runs, error, ⟨here, rest⟩, h => by
    have step : run.ends = false → decide runs = .failed error →
        ∃ before found after, item :: items = before ++ found :: after ∧
          f found = .failure error ∧
          ∃ earlier later, run :: runs = earlier ++ .finished (.failure error) :: later ∧
            earlier.length = before.length ∧ ∀ other ∈ earlier, other.ends = false := by
      intro head_quiet tail
      obtain ⟨before, found, after, eq, own, earlier, later, runs_eq, len, quiet⟩ :=
        failed_is_own_failure f items runs error rest tail
      refine ⟨item :: before, found, after, by simp [eq], own, run :: earlier, later,
        by simp [runs_eq], by simp [len], ?_⟩
      intro other mem
      rcases List.mem_cons.mp mem with eq | mem
      · subst eq; exact head_quiet
      · exact quiet other mem
    cases run with
    | finished outcome =>
      cases outcome with
      | value result =>
        apply step rfl
        simp only [decide] at h
        split at h <;> simp_all
      | failure e =>
        simp only [decide, Decision.failed.injEq] at h
        subst h
        exact ⟨[], item, items, rfl, (here _ rfl).symm, [], runs, rfl, rfl, by simp⟩
      | flow => simp [decide] at h
    | stopped | notStarted => exact step rfl h
  | [], _ :: _, _, h, _ | _ :: _, [], _, h, _ => h.elim

private theorem fits_append (f : α → Outcome β ε) :
    ∀ (before : List α) (rest : List α) (runs : List (Run β ε)), fits f (before ++ rest) runs →
      ∃ earlier later, runs = earlier ++ later ∧ earlier.length = before.length ∧
        fits f before earlier ∧ fits f rest later
  | [], rest, runs, h => ⟨[], runs, rfl, rfl, trivial, h⟩
  | item :: before, rest, run :: runs, ⟨here, tail⟩ => by
    obtain ⟨earlier, later, eq, len, fit, fit'⟩ := fits_append f before rest runs tail
    exact ⟨run :: earlier, later, by simp [eq], by simp [len], ⟨here, fit⟩, fit'⟩
  | _ :: _, _, [], h => h.elim

private theorem quiet_of_values (f : α → Outcome β ε) :
    ∀ (items : List α) (runs : List (Run β ε)), fits f items runs →
      (∀ item ∈ items, (f item).ends = false) → ∀ run ∈ runs, run.ends = false
  | [], [], _, _ => by simp
  | item :: items, run :: runs, ⟨here, rest⟩, fine => by
    intro other mem
    rcases List.mem_cons.mp mem with eq | mem
    · subst eq
      cases other with
      | finished outcome => simp [Run.ends, here outcome rfl, fine item (by simp)]
      | stopped | notStarted => rfl
    · exact quiet_of_values f items runs rest (fun x m => fine x (by simp [m])) other mem
  | [], _ :: _, h, _ | _ :: _, [], h, _ => h.elim

private theorem decide_append_quiet :
    ∀ (earlier later : List (Run β ε)), (∀ run ∈ earlier, run.ends = false) →
      (∃ error, decide later = .failed error) →
      decide (earlier ++ later) = decide later
  | [], _, _, _ => rfl
  | run :: earlier, later, quiet, ⟨error, failed⟩ => by
    have tail := decide_append_quiet earlier later (fun r m => quiet r (by simp [m])) ⟨error, failed⟩
    cases run with
    | finished outcome =>
      cases outcome with
      | value _ => simp [decide, tail, failed]
      | failure _ | flow => simp [Run.ends, Outcome.ends] at quiet
    | stopped | notStarted => simp [decide, tail]

/-- One failing item is always the one reported, whatever the schedule. -/
theorem single_failure_reported (f : α → Outcome β ε) (before after : List α) (item : α)
    (error : ε) (fails : f item = .failure error)
    (others : ∀ other ∈ before ++ after, (f other).ends = false)
    (runs : List (Run β ε)) (valid : Valid f (before ++ item :: after) runs) :
    decide runs = .failed error := by
  obtain ⟨fit, cause⟩ := valid
  obtain ⟨earlier, rest, eq, _, fit_before, fit_rest⟩ := fits_append f before (item :: after) runs fit
  cases rest with
  | nil => exact fit_rest.elim
  | cons run later =>
    obtain ⟨here, fit_after⟩ := fit_rest
    have quiet_before := quiet_of_values f before earlier fit_before
      (fun x m => others x (by simp [m]))
    have quiet_after := quiet_of_values f after later fit_after
      (fun x m => others x (by simp [m]))
    have finished : run = .finished (.failure error) := by
      cases halted : run.halted
      · cases run with
        | finished outcome => rw [here outcome rfl, fails]
        | stopped | notStarted => simp [Run.halted] at halted
      · exfalso
        obtain ⟨other, mem, ends⟩ := cause ⟨run, by simp [eq], halted⟩
        rw [eq] at mem
        rcases List.mem_append.mp mem with m | m
        · simp [quiet_before other m] at ends
        · rcases List.mem_cons.mp m with e | m
          · subst e; cases other <;> simp [Run.ends, Run.halted] at ends halted
          · simp [quiet_after other m] at ends
    subst finished
    rw [eq, decide_append_quiet earlier _ quiet_before ⟨error, by simp [decide]⟩]
    simp [decide]

/-- The one-worker run is valid. -/
theorem sequential_valid (f : α → Outcome β ε) (items : List α) :
    Valid f items (sequential f items) := by
  induction items with
  | nil => exact ⟨trivial, by simp [sequential]⟩
  | cons item rest ih =>
    obtain ⟨fit, cause⟩ := ih
    unfold sequential
    split
    · rename_i ends
      refine ⟨⟨fun _ h => (Run.finished.inj h).symm, ?_⟩, fun _ => ⟨.finished (f item), by simp, by simp [Run.ends, ends]⟩⟩
      clear fit cause
      induction rest with
      | nil => trivial
      | cons _ _ ih => exact ⟨fun _ h => by simp at h, ih⟩
    · refine ⟨⟨fun _ h => (Run.finished.inj h).symm, fit⟩, ?_⟩
      rintro ⟨run, mem, halted⟩
      rcases List.mem_cons.mp mem with e | mem
      · subst e; simp [Run.halted] at halted
      · obtain ⟨other, m, ends⟩ := cause ⟨run, mem, halted⟩
        exact ⟨other, by simp [m], ends⟩

end Xsh.Host.Streams.ParMap
