/-!
# Callbacks and errors (SPEC 13.4)

A stage callback that can fail is a function `α → Except ε β`. Without `?`
the stage keeps each callback's `Result` as an item and calls the callback on
every item (collect all). With `?` the first failure stops the stage and
becomes the stage's failure (short circuit). Each definition returns the items
the callback was called on, in order, beside its result, so a case can compare
the calls it prints with the model.

`fold` and `reduce` run serially; `unique-by` keeps the first item for each
key; `group-by` keeps groups in first-seen key order. A `fold` whose
accumulator is a `Result` keeps an `Err` as data: the accumulator is any type
and `fold` never inspects it.
-/

namespace Xsh.Host.Streams.Callbacks

variable {α β ε κ σ : Type}

/-- `map` without `?`: every item runs, and each result is kept as an item. -/
def collectAll (f : α → Except ε β) (items : List α) : List α × List (Except ε β) :=
  (items, items.map f)

/-- `map` with `?`: items run in order until the first failure, which stops
the stage and is its failure. -/
def shortCircuit (f : α → Except ε β) : List α → List α × Except ε (List β)
  | [] => ([], .ok [])
  | item :: rest =>
    match f item with
    | .error e => ([item], .error e)
    | .ok value =>
      let (calls, result) := shortCircuit f rest
      (item :: calls, result.map (value :: ·))

/-- `fold(init) { |acc, item| ... }`: serial, left to right. -/
def fold (init : σ) (step : σ → α → σ) (items : List α) : σ :=
  items.foldl step init

/-- `unique-by { key }` after the keys in `seen`: the first item for each
new key, in input order. -/
def uniqueByFrom [BEq κ] (key : α → κ) (seen : List κ) : List α → List α
  | [] => []
  | item :: rest =>
    if seen.contains (key item) then uniqueByFrom key seen rest
    else item :: uniqueByFrom key (key item :: seen) rest

def uniqueBy [BEq κ] (key : α → κ) (items : List α) : List α :=
  uniqueByFrom key [] items

/-- Adds one item to the groups: to the group with its key, or as a new last
group. -/
def addToGroup [BEq κ] (key : α → κ) (item : α) : List (κ × List α) → List (κ × List α)
  | [] => [(key item, [item])]
  | (k, members) :: rest =>
    if k == key item then (k, members ++ [item]) :: rest
    else (k, members) :: addToGroup key item rest

/-- `group-by { key }`: one group per key in first-seen order, each with its
items in input order. -/
def groupBy [BEq κ] (key : α → κ) (items : List α) : List (κ × List α) :=
  items.foldl (fun groups item => addToGroup key item groups) []

/-! ### Facts -/

theorem collectAll_calls_every_item (f : α → Except ε β) (items : List α) :
    (collectAll f items).1 = items := rfl

theorem collectAll_keeps_length (f : α → Except ε β) (items : List α) :
    (collectAll f items).2.length = items.length := by
  simp [collectAll]

/-- When no item fails, short circuit calls every item and agrees with `map`. -/
theorem shortCircuit_without_failure (f : α → β) (items : List α) :
    shortCircuit (ε := ε) (fun item => .ok (f item)) items = (items, .ok (items.map f)) := by
  induction items with
  | nil => rfl
  | cons item rest ih => simp [shortCircuit, ih, Except.map]

/-- Short circuit stops at the first failure: it calls exactly the items up
to and including that one, and fails with its error. -/
theorem shortCircuit_stops_at_first_failure (f : α → Except ε β)
    (before : List α) (failing : α) (after : List α) (e : ε)
    (fine : ∀ item ∈ before, ∃ value, f item = .ok value) (fails : f failing = .error e) :
    shortCircuit f (before ++ failing :: after) = (before ++ [failing], .error e) := by
  induction before with
  | nil => simp [shortCircuit, fails]
  | cons item rest ih =>
    obtain ⟨value, ok⟩ := fine item (by simp)
    have rest_ok := ih (fun other mem => fine other (by simp [mem]))
    simp [shortCircuit, ok, rest_ok, Except.map]

/-- Collect all and short circuit agree on which items fail. -/
theorem shortCircuit_ok_iff (f : α → Except ε β) (items : List α) :
    (∃ values, (shortCircuit f items).2 = .ok values) ↔
      ∀ result ∈ (collectAll f items).2, ∃ value, result = .ok value := by
  induction items with
  | nil => simp [shortCircuit, collectAll]
  | cons item rest ih =>
    simp only [collectAll, List.map_cons, List.forall_mem_cons] at ih ⊢
    cases h : f item with
    | error e => simp [shortCircuit, h]
    | ok value =>
      simp only [shortCircuit, h]
      constructor
      · rintro ⟨values, eq⟩
        refine ⟨⟨value, rfl⟩, ih.mp ?_⟩
        cases r : (shortCircuit f rest).2 with
        | ok vs => exact ⟨vs, rfl⟩
        | error e => simp [r, Except.map] at eq
      · rintro ⟨_, rest_ok⟩
        obtain ⟨vs, r⟩ := ih.mpr rest_ok
        exact ⟨value :: vs, by simp [r, Except.map]⟩

theorem uniqueByFrom_sublist [BEq κ] (key : α → κ) (seen : List κ) (items : List α) :
    (uniqueByFrom key seen items).Sublist items := by
  induction items generalizing seen with
  | nil => simp [uniqueByFrom]
  | cons item rest ih =>
    rw [uniqueByFrom]
    split
    · exact (ih seen).cons item
    · exact (ih _).cons_cons item

/-- `unique-by` keeps items in input order. -/
theorem uniqueBy_sublist [BEq κ] (key : α → κ) (items : List α) :
    (uniqueBy key items).Sublist items :=
  uniqueByFrom_sublist key [] items

/-- `unique-by` keeps the first item of the input. -/
theorem uniqueBy_head [BEq κ] (key : α → κ) (item : α) (rest : List α) :
    (uniqueBy key (item :: rest)).head? = some item := by
  simp [uniqueBy, uniqueByFrom]

theorem addToGroup_size [BEq κ] (key : α → κ) (item : α) (groups : List (κ × List α)) :
    ((addToGroup key item groups).map (·.2.length)).sum =
      (groups.map (·.2.length)).sum + 1 := by
  induction groups with
  | nil => simp [addToGroup]
  | cons group rest ih =>
    obtain ⟨k, members⟩ := group
    rw [addToGroup]
    split
    · simp; omega
    · simp [ih]; omega

/-- Every item lands in exactly one group. -/
theorem groupBy_size [BEq κ] (key : α → κ) (items : List α) :
    ((groupBy key items).map (·.2.length)).sum = items.length := by
  suffices ∀ groups : List (κ × List α),
      ((items.foldl (fun groups item => addToGroup key item groups) groups).map
        (·.2.length)).sum = (groups.map (·.2.length)).sum + items.length by
    simpa [groupBy] using this []
  induction items with
  | nil => simp
  | cons item rest ih =>
    intro groups
    simp only [List.foldl_cons, ih, addToGroup_size, List.length_cons]
    omega

end Xsh.Host.Streams.Callbacks
