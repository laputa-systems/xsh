/-!
# Queues and work lists (SPEC 13.5)

A queue is a stream whose items are a list. `List.to_queue()` starts it, a
pull takes the oldest item, a pull that finds it empty ends it, and a push
adds a newest item. A push to an ended queue fails with `stream-push`.

A `for` loop over a queue piped straight into one `par-map` stage is a work
list. The loop starts the oldest queued items while fewer than `jobs` run.
When an item finishes, its result goes to the loop body, the body's pushes join
the queue, and the loop starts items again. Which running item finishes next
is the scheduler's choice, given here as an index, so results reach the body
in completion order. The loop ends when the queue is empty and nothing runs.
Item failures end the loop as they end the eager stage (`ParMap`); this model
covers the loop when no item fails.
-/

namespace Xsh.Host.Streams.WorkList

variable {α β : Type}

structure Queue (α : Type) where
  items : List α
  ended : Bool := false
  deriving Repr

def Queue.pull (queue : Queue α) : Option α × Queue α :=
  match queue.items with
  | [] => (none, { queue with ended := true })
  | item :: rest => (some item, { queue with items := rest })

def Queue.push (queue : Queue α) (item : α) : Except String (Queue α) :=
  if queue.ended then .error "stream-push" else .ok { queue with items := queue.items ++ [item] }


/-- A work list's state: items queued, items running (oldest start first),
and results handed to the body so far. -/
structure State (α β : Type) where
  queue : List α
  running : List α
  delivered : List β

/-- Start the oldest queued items while fewer than `jobs` run. -/
def fill (jobs : Nat) (state : State α β) : State α β :=
  let starting := state.queue.take (jobs - state.running.length)
  { state with queue := state.queue.drop starting.length, running := state.running ++ starting }

/-- The running item at `choice` finishes: the body gets its result and
pushes `body result` to the queue, then the loop starts items again. -/
def step (jobs : Nat) (f : α → β) (body : β → List α) (state : State α β) (choice : Nat) :
    State α β :=
  match state.running[choice]? with
  | none => state
  | some item =>
    fill jobs
      { queue := state.queue ++ body (f item)
        running := state.running.eraseIdx choice
        delivered := state.delivered ++ [f item] }

/-- Runs a schedule: each entry chooses which running item finishes next. -/
def run (jobs : Nat) (f : α → β) (body : β → List α) (items : List α) (schedule : List Nat) :
    State α β :=
  schedule.foldl (step jobs f body) (fill jobs { queue := items, running := [], delivered := [] })

def State.finished (state : State α β) : Bool :=
  state.queue.isEmpty && state.running.isEmpty

/-- The loop with one worker, or always finishing the oldest running item:
`fuel` bounds the number of results. -/
def oldestFirst (jobs : Nat) (f : α → β) (body : β → List α) : Nat → State α β → State α β
  | 0, state => state
  | fuel + 1, state => if state.running.isEmpty then state
    else oldestFirst jobs f body fuel (step jobs f body state 0)

/-! ### Facts -/

theorem pull_takes_oldest (item : α) (rest : List α) (ended : Bool) :
    (Queue.pull { items := item :: rest, ended }).1 = some item := rfl

theorem pull_of_empty_ends (queue : Queue α) (empty : queue.items = []) :
    (queue.pull).1 = none ∧ (queue.pull).2.ended = true := by
  simp [Queue.pull, empty]

theorem push_to_ended_fails (queue : Queue α) (item : α) (ended : queue.ended = true) :
    queue.push item = .error "stream-push" := by
  simp [Queue.push, ended]

/-- A push adds the newest item. -/
theorem push_is_newest (queue : Queue α) (item : α) (live : queue.ended = false) :
    (queue.push item).map (·.items) = .ok (queue.items ++ [item]) := by
  simp [Queue.push, live, Except.map]

theorem fill_bounded (jobs : Nat) (state : State α β) (bounded : state.running.length ≤ jobs) :
    (fill jobs state).running.length ≤ jobs := by
  simp only [fill, List.length_append, List.length_take]
  omega

/-- No more than `jobs` items ever run. -/
theorem step_bounded (jobs : Nat) (f : α → β) (body : β → List α) (state : State α β)
    (choice : Nat) (bounded : state.running.length ≤ jobs) :
    (step jobs f body state choice).running.length ≤ jobs := by
  unfold step
  split
  · exact bounded
  · apply fill_bounded
    simp only [List.length_eraseIdx]
    split <;> omega

theorem run_bounded (jobs : Nat) (f : α → β) (body : β → List α) (items : List α)
    (schedule : List Nat) : (run jobs f body items schedule).running.length ≤ jobs := by
  unfold run
  generalize start : fill jobs { queue := items, running := [], delivered := [] } = initial
  have : initial.running.length ≤ jobs := by
    subst start; exact fill_bounded jobs _ (by simp)
  clear start
  induction schedule generalizing initial with
  | nil => exact this
  | cons choice rest ih => exact ih _ (step_bounded jobs f body initial choice this)

/-- With a worker, an item is running whenever any is queued: the loop
ends only when the queue is empty and nothing runs. -/
theorem fill_runs_when_queued (jobs : Nat) (state : State α β) (workers : 0 < jobs)
    (queued : state.queue ≠ []) : (fill jobs state).running ≠ [] := by
  simp only [fill, ne_eq, List.append_eq_nil_iff, not_and]
  intro idle
  simp [idle]
  cases h : state.queue with
  | nil => exact absurd h queued
  | cons _ _ => simp; omega

theorem fill_keeps (jobs : Nat) (state : State α β) :
    (fill jobs state).running ++ (fill jobs state).queue = state.running ++ state.queue ∧
      (fill jobs state).delivered = state.delivered := by
  refine ⟨?_, rfl⟩
  simp only [fill, List.append_assoc]
  congr 1
  generalize jobs - state.running.length = k
  rw [List.length_take]
  by_cases h : k ≤ state.queue.length
  · rw [Nat.min_eq_left h, List.take_append_drop]
  · rw [Nat.min_eq_right (by omega), List.take_of_length_le (by omega), List.drop_length,
      List.append_nil]

theorem perm_eraseIdx (items : List α) (choice : Nat) (lt : choice < items.length) :
    items.Perm (items[choice] :: items.eraseIdx choice) := by
  rw [List.eraseIdx_eq_take_drop_succ]
  conv => lhs; rw [← List.take_append_drop choice items, List.drop_eq_getElem_cons lt]
  exact List.perm_middle

/-- Every item is accounted for: when the body pushes nothing, the results
delivered and the items still running or queued are, up to order, the
results of the items before the step. So a finished loop delivered every
item's result once, in completion order. -/
theorem step_accounts (jobs : Nat) (f : α → β) (state : State α β) (choice : Nat) :
    List.Perm
      ((step jobs f (fun _ => []) state choice).delivered ++
        ((step jobs f (fun _ => []) state choice).running ++
          (step jobs f (fun _ => []) state choice).queue).map f)
      (state.delivered ++ (state.running ++ state.queue).map f) := by
  unfold step
  split
  · exact List.Perm.refl _
  · rename_i item chosen
    obtain ⟨lt, eq⟩ := List.getElem?_eq_some_iff.mp chosen
    obtain ⟨keeps, delivered⟩ := fill_keeps jobs
      { queue := state.queue ++ ([] : List α), running := state.running.eraseIdx choice,
        delivered := state.delivered ++ [f item] }
    rw [keeps, delivered]
    simp only [List.append_nil, List.map_append, List.append_assoc]
    apply List.Perm.append_left
    have perm := (perm_eraseIdx state.running choice lt).map f
    rw [eq] at perm
    simp only [List.map_cons] at perm
    exact (perm.append_right _).symm

theorem run_accounts (jobs : Nat) (f : α → β) (items : List α) (schedule : List Nat) :
    List.Perm
      ((run jobs f (fun _ => []) items schedule).delivered ++
        ((run jobs f (fun _ => []) items schedule).running ++
          (run jobs f (fun _ => []) items schedule).queue).map f)
      (items.map f) := by
  unfold run
  generalize start : fill jobs { queue := items, running := [], delivered := [] } = initial
  have base : List.Perm (initial.delivered ++ (initial.running ++ initial.queue).map f)
      (items.map f) := by
    subst start
    obtain ⟨keeps, delivered⟩ := fill_keeps jobs
      ({ queue := items, running := [], delivered := [] } : State α β)
    rw [keeps, delivered]
    simp
  clear start
  induction schedule generalizing initial with
  | nil => exact base
  | cons choice rest ih => exact ih _ ((step_accounts jobs f initial choice).trans base)

/-- When the body pushes nothing, a finished loop delivered the result of
every item exactly once. -/
theorem finished_delivers_all (jobs : Nat) (f : α → β) (items : List α) (schedule : List Nat)
    (finished : (run jobs f (fun _ => []) items schedule).finished) :
    List.Perm (run jobs f (fun _ => []) items schedule).delivered (items.map f) := by
  have := run_accounts jobs f items schedule
  simp only [State.finished, Bool.and_eq_true, List.isEmpty_iff] at finished
  rw [finished.1, finished.2] at this
  simpa using this

end Xsh.Host.Streams.WorkList
