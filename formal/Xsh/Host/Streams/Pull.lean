import Xsh.Host.Trace

/-!
Section 13.2 of the reference: how a structured pipeline pulls items from a
live source.

A live source (`fs.walk`, `Path.lines()`, `run.stream`, a `stream` producer
and the others 13.2 lists) gives an item only when it is pulled. The
observer sees three things of it: each `pull`, the source running past its
last item (`exhausted`), and its cleanup (`closed`: a producer's defers).
Stage callbacks are observed as `visit`s. These are the observations a case
in `formal/corpus/host/cases/streams/` prints, and `scripts/HostTrace/Streams.lean`
compares the printed lines with `evaluate`.

Per-item stages (`Lazy`) run each pulled item to the end of the pipeline
before the next pull. A terminal is a fold that may know its answer early
(`Terminal.done`), as `first`, `any` and `all` do; `take` knows it when its
count is used up. Then the pipeline pulls nothing more and closes the
source. A materializing stage (`sort`, `shuffle`, `batch`, `par-map` and the
others 13.2 lists) pulls the whole source before the next stage sees an item;
what comes after it reads a buffer, which has nothing to pull or close.

`results_agree` states that laziness never changes a result: the value is the
terminal folded over the list semantics of the stages (`listSemantics`).
-/

namespace Xsh.Host.Streams

/-- What a run of a pipeline shows of its source and its callbacks, in order. -/
inductive Event (α : Type) where
  /-- The source gave `item` because the pipeline pulled. -/
  | pull (item : α)
  /-- Stage `stage` (counted from 0 in the written pipeline) ran its callback on `item`. -/
  | visit (stage : Nat) (item : α)
  /-- A pull found the source at its end: a producer ran past its last `yield`. -/
  | exhausted
  /-- The source's cleanup ran: a producer's defers, an open file's close. -/
  | closed
  deriving DecidableEq, Repr

/-- A stage that handles each item before the next pull. -/
inductive Lazy (α : Type) where
  | «where» (keep : α → Bool)
  | map (f : α → α)
  /-- `take(n)`: the count still allowed through. -/
  | take (n : Nat)
  /-- `drop(n)`: the count still to discard. -/
  | drop (n : Nat)

/-- A stage of a pipeline: per item, or materializing its whole input. -/
inductive Stage (α : Type) where
  | lazy (stage : Lazy α)
  /-- A stage that reads its whole input first, such as `sort`; `f` is what it
  makes of the list. -/
  | materialize (f : List α → List α)

/-- The end of a pipeline as a fold over the items that reach it. `done` says
that the answer is known, so nothing more is pulled. -/
structure Terminal (α σ : Type) where
  init : σ
  step : σ → α → σ
  done : σ → Bool
  /-- The terminal runs a callback on each item, such as the body of a `for`
  loop over the pipeline, observed as a visit after the last stage. -/
  observes : Bool := false

/-- `collect()`, and a pipeline that ends in a transformation stage. -/
def Terminal.collect : Terminal α (List α) :=
  { init := [], step := fun items item => items ++ [item], done := fun _ => false }

def Terminal.count : Terminal α Nat :=
  { init := 0, step := fun n _ => n + 1, done := fun _ => false }

/-- `first()`: the answer is known at the first item. `none` is the `Err` of an empty input. -/
def Terminal.first : Terminal α (Option α) :=
  { init := none, step := fun found item => found.or (some item), done := Option.isSome }

/-- `last()`. -/
def Terminal.last : Terminal α (Option α) :=
  { init := none, step := fun _ item => some item, done := fun _ => false }

/-- `any`: known at the first item that matches. -/
def Terminal.any (test : α → Bool) : Terminal α Bool :=
  { init := false, step := fun found item => found || test item, done := id }

/-- `all`: known at the first item that does not match. -/
def Terminal.all (test : α → Bool) : Terminal α Bool :=
  { init := true, step := fun held item => held && test item, done := fun held => !held }

/-- `fold(init) { |acc, item| ... }`: runs to the end of the input. -/
def Terminal.fold (init : σ) (step : σ → α → σ) : Terminal α σ :=
  { init, step, done := fun _ => false }

/-- `for item in pipeline { ... }` whose body leaves with `break` after the
first item that `stop` matches: the items the body saw, and whether it broke. -/
def Terminal.forBreak (stop : α → Bool) : Terminal α (List α × Bool) :=
  { init := ([], false)
    step := fun (seen, _) item => (seen ++ [item], stop item)
    done := Prod.snd
    observes := true }

/-- The terminal's value over a whole list, stopping where its answer is known. -/
def Terminal.feed (t : Terminal α σ) (state : σ) : List α → σ
  | [] => state
  | item :: rest => if t.done state then state else t.feed (t.step state item) rest

/-! ### List semantics -/

/-- What per-item stages make of a whole list. -/
def Lazy.list : List (Lazy α) → List α → List α
  | [], items => items
  | .where keep :: rest, items => Lazy.list rest (items.filter keep)
  | .map f :: rest, items => Lazy.list rest (items.map f)
  | .take n :: rest, items => Lazy.list rest (items.take n)
  | .drop n :: rest, items => Lazy.list rest (items.drop n)

/-- What a pipeline's stages make of a whole list. -/
def listSemantics : List (Stage α) → List α → List α
  | [], items => items
  | .lazy stage :: rest, items => listSemantics rest (Lazy.list [stage] items)
  | .materialize f :: rest, items => listSemantics rest (f items)

/-! ### Pulling one item at a time -/

/-- What one item does to the per-item stages: the callbacks it runs, the item
that comes out of the last stage, if any, and the stages' new counts. -/
structure Pushed (α : Type) where
  visits : List (Event α)
  out : Option α
  next : List (Lazy α)

/-- Push one item through per-item stages; `index` numbers the first of them. -/
def Lazy.push (index : Nat) : List (Lazy α) → α → Pushed α
  | [], item => { visits := [], out := some item, next := [] }
  | .where keep :: rest, item =>
    if keep item then
      let pushed := Lazy.push (index + 1) rest item
      { pushed with visits := .visit index item :: pushed.visits, next := .where keep :: pushed.next }
    else { visits := [.visit index item], out := none, next := .where keep :: rest }
  | .map f :: rest, item =>
    let pushed := Lazy.push (index + 1) rest (f item)
    { pushed with visits := .visit index item :: pushed.visits, next := .map f :: pushed.next }
  | .take 0 :: rest, _ => { visits := [], out := none, next := .take 0 :: rest }
  | .take (n + 1) :: rest, item =>
    let pushed := Lazy.push (index + 1) rest item
    { pushed with next := .take n :: pushed.next }
  | .drop 0 :: rest, item =>
    let pushed := Lazy.push (index + 1) rest item
    { pushed with next := .drop 0 :: pushed.next }
  | .drop (n + 1) :: rest, _ => { visits := [], out := none, next := .drop n :: rest }

/-- A `take` whose count is used up: no item can come out any more. -/
def Lazy.blocked : List (Lazy α) → Bool
  | [] => false
  | .take 0 :: _ => true
  | _ :: rest => Lazy.blocked rest

/-- The visit a terminal's own callback shows for an item that reached it. -/
def Terminal.seen (t : Terminal α σ) (stage : Nat) : Option α → List (Event α)
  | some item => if t.observes then [.visit stage item] else []
  | none => []

/-- The terminal state after an item, if one reached it. -/
def Terminal.after (t : Terminal α σ) (state : σ) : Option α → σ
  | some item => t.step state item
  | none => state

/-- Run per-item stages and a terminal over a source. Before each pull the
pipeline asks whether its answer is known; if so it closes the source. A
`live` source shows its pulls, its end and its close; a buffer shows only the
callbacks. A producer that was never pulled has not started, so it has no
cleanup to run: `started` says whether it has been pulled. -/
def runLazy (live : Bool) (index : Nat) (t : Terminal α σ) :
    Bool → List (Lazy α) → σ → List α → List (Event α) × σ
  | started, stages, state, items =>
    if Lazy.blocked stages || t.done state then
      (if live && started then [.closed] else [], state)
    else
      match items with
      | [] => (if live then [.exhausted, .closed] else [], state)
      | item :: rest =>
        let pushed := Lazy.push index stages item
        let (events, final) :=
          runLazy live index t true pushed.next (t.after state pushed.out) rest
        ((if live then [.pull item] else []) ++ pushed.visits ++
          t.seen (index + stages.length) pushed.out ++ events, final)
termination_by _ _ _ items => items.length

/-- The per-item stages at the front of a pipeline, and what follows them. -/
def splitLazy : List (Stage α) → List (Lazy α) × List (Stage α)
  | .lazy stage :: rest =>
    let (front, back) := splitLazy rest
    (stage :: front, back)
  | stages => ([], stages)

theorem splitLazy_length_le (stages : List (Stage α)) :
    (splitLazy stages).2.length ≤ stages.length := by
  induction stages with
  | nil => simp [splitLazy]
  | cons stage rest ih =>
    cases stage with
    | lazy s => simp [splitLazy]; omega
    | materialize f => simp [splitLazy]

/-- Run a pipeline over a source. Stages are numbered from `index`. A
materializing stage collects everything its front gives, which pulls the
whole source, then the rest of the pipeline reads its result as a buffer. -/
def evaluateFrom (live : Bool) (index : Nat) (t : Terminal α σ) :
    List (Stage α) → List α → List (Event α) × σ
  | stages, items =>
    match _h : splitLazy stages with
    | (front, []) => runLazy live index t false front t.init items
    | (front, .materialize f :: back) =>
      let (events, collected) := runLazy live index Terminal.collect false front [] items
      let (later, result) := evaluateFrom false (index + front.length + 1) t back (f collected)
      (events ++ later, result)
    | (_, .lazy _ :: _) => runLazy live index t false [] t.init items
termination_by stages => stages.length
decreasing_by
  have := splitLazy_length_le stages
  rw [_h] at this
  simp at this
  omega

/-- Run a pipeline over a live source; stages are numbered from 0. -/
def evaluate (t : Terminal α σ) (stages : List (Stage α)) (items : List α) : List (Event α) × σ :=
  evaluateFrom true 0 t stages items

/-- The items a run pulled, in order. -/
def pulled : List (Event α) → List α
  | [] => []
  | .pull item :: rest => item :: pulled rest
  | _ :: rest => pulled rest

/-! ### Facts -/

theorem pulled_append (left right : List (Event α)) :
    pulled (left ++ right) = pulled left ++ pulled right := by
  induction left with
  | nil => rfl
  | cons event rest ih => cases event <;> simp [pulled, ih]

theorem push_visits_only (index : Nat) (stages : List (Lazy α)) (item : α) :
    ∀ event ∈ (Lazy.push index stages item).visits, ∃ stage value, event = .visit stage value := by
  induction stages generalizing index item with
  | nil => simp [Lazy.push]
  | cons stage rest ih =>
    cases stage with
    | «where» keep =>
      by_cases kept : keep item
      · simp only [Lazy.push, kept, ite_true, List.mem_cons]
        intro event mem
        rcases mem with rfl | mem
        · exact ⟨_, _, rfl⟩
        · exact ih _ _ event mem
      · simp [Lazy.push, kept]
    | map f =>
      simp only [Lazy.push, List.mem_cons]
      intro event mem
      rcases mem with rfl | mem
      · exact ⟨_, _, rfl⟩
      · exact ih _ _ event mem
    | take n => cases n <;> simp [Lazy.push] <;> exact ih _ _
    | drop n => cases n <;> simp [Lazy.push] <;> exact ih _ _

theorem pulled_of_visits (events : List (Event α))
    (only : ∀ event ∈ events, ∃ stage value, event = .visit stage value) : pulled events = [] := by
  induction events with
  | nil => rfl
  | cons event rest ih =>
    obtain ⟨stage, value, rfl⟩ := only event (by simp)
    simp [pulled, ih (fun e m => only e (by simp [m]))]

theorem pulled_push (index : Nat) (stages : List (Lazy α)) (item : α) :
    pulled (Lazy.push index stages item).visits = [] :=
  pulled_of_visits _ (push_visits_only index stages item)

theorem push_list (index : Nat) (stages : List (Lazy α)) (item : α) (rest : List α) :
    Lazy.list stages (item :: rest) =
      (Lazy.push index stages item).out.toList ++ Lazy.list (Lazy.push index stages item).next rest := by
  induction stages generalizing index item rest with
  | nil => simp [Lazy.list, Lazy.push]
  | cons stage stages ih =>
    cases stage with
    | «where» keep =>
      by_cases kept : keep item
      · simp only [Lazy.list, Lazy.push, kept, List.filter_cons, ite_true]
        exact ih _ _ _
      · simp [Lazy.list, Lazy.push, kept]
    | map f => simp only [Lazy.list, Lazy.push, List.map_cons]; exact ih _ _ _
    | take n =>
      cases n with
      | zero => simp [Lazy.list, Lazy.push]
      | succ n => simp only [Lazy.list, Lazy.push, List.take_succ_cons]; exact ih _ _ _
    | drop n =>
      cases n with
      | zero => simp only [Lazy.list, Lazy.push, List.drop_zero]; exact ih _ _ _
      | succ n => simp [Lazy.list, Lazy.push]

theorem list_nil (stages : List (Lazy α)) : Lazy.list stages [] = [] := by
  induction stages with
  | nil => rfl
  | cons stage rest ih => cases stage <;> simp [Lazy.list, ih]

theorem list_blocked (stages : List (Lazy α)) (items : List α)
    (blocked : Lazy.blocked stages = true) : Lazy.list stages items = [] := by
  induction stages generalizing items with
  | nil => simp [Lazy.blocked] at blocked
  | cons stage rest ih =>
    cases stage with
    | take n =>
      cases n with
      | zero => simp [Lazy.list, list_nil]
      | succ n => exact ih _ (by simpa [Lazy.blocked] using blocked)
    | _ => exact ih _ (by simpa [Lazy.blocked] using blocked)

theorem feed_done (t : Terminal α σ) (state : σ) (items : List α) (done : t.done state = true) :
    t.feed state items = state := by
  cases items <;> simp [Terminal.feed, done]

theorem seen_visits_only (t : Terminal α σ) (stage : Nat) (out : Option α) :
    ∀ event ∈ t.seen stage out, ∃ stage value, event = .visit stage value := by
  cases out with
  | none => simp [Terminal.seen]
  | some item =>
    by_cases observes : t.observes
    · simp [Terminal.seen, observes]
    · simp [Terminal.seen, observes]

theorem pulled_seen (t : Terminal α σ) (stage : Nat) (out : Option α) :
    pulled (t.seen stage out) = [] :=
  pulled_of_visits _ (seen_visits_only t stage out)

/-- Per-item running gives the terminal folded over the list semantics. -/
theorem runLazy_result (live : Bool) (index : Nat) (t : Terminal α σ) (started : Bool)
    (stages : List (Lazy α)) (state : σ) (items : List α) :
    (runLazy live index t started stages state items).2 = t.feed state (Lazy.list stages items) := by
  induction items generalizing started stages state with
  | nil =>
    rw [runLazy]
    split <;> simp [list_nil, Terminal.feed]
  | cons item rest ih =>
    rw [runLazy]
    split
    · rename_i stop
      simp only [Bool.or_eq_true] at stop
      rcases stop with blocked | done
      · simp [list_blocked _ _ blocked, Terminal.feed]
      · simp [feed_done _ _ _ done]
    · rename_i go
      simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at go
      rw [push_list index]
      cases h : (Lazy.push index stages item).out with
      | none => simp [h, ih, Terminal.after]
      | some out => simp [h, ih, Terminal.feed, Terminal.after, go.2]

/-- The items a per-item run pulls are the source's first items, in order: a
pipeline never skips or reorders the source. -/
theorem runLazy_pulls_prefix (index : Nat) (t : Terminal α σ) (started : Bool)
    (stages : List (Lazy α)) (state : σ) (items : List α) :
    pulled (runLazy true index t started stages state items).1 <+: items := by
  induction items generalizing started stages state with
  | nil =>
    rw [runLazy]
    split <;> cases started <;> simp [pulled]
  | cons item rest ih =>
    rw [runLazy]
    split
    · cases started <;> simp [pulled]
    · simp only [pulled_append, pulled, pulled_push, pulled_seen, ite_true,
        List.singleton_append, List.append_nil]
      exact List.cons_prefix_cons.mpr ⟨rfl, ih _ _ _⟩

/-- Once a producer has started, the run closes it exactly once, as the last
thing the run shows: its defers run whether it ran out or was left early. -/
theorem runLazy_closes_once (index : Nat) (t : Terminal α σ)
    (stages : List (Lazy α)) (state : σ) (items : List α) :
    ∃ before, (runLazy true index t true stages state items).1 = before ++ [.closed] ∧
      .closed ∉ before := by
  induction items generalizing stages state with
  | nil =>
    rw [runLazy]
    split
    · exact ⟨[], by simp⟩
    · exact ⟨[.exhausted], by simp⟩
  | cons item rest ih =>
    rw [runLazy]
    split
    · exact ⟨[], by simp⟩
    · obtain ⟨before, equal, fresh⟩ := ih (Lazy.push index stages item).next
        (t.after state (Lazy.push index stages item).out)
      refine ⟨[.pull item] ++ (Lazy.push index stages item).visits ++
        t.seen (index + stages.length) (Lazy.push index stages item).out ++ before, ?_, ?_⟩
      · simp [equal]
      · intro mem
        simp only [List.mem_append, List.mem_singleton] at mem
        rcases mem with ((bad | bad) | bad) | bad
        · cases bad
        · obtain ⟨_, _, h⟩ := push_visits_only index stages item _ bad
          cases h
        · obtain ⟨_, _, h⟩ := seen_visits_only t _ _ _ bad
          cases h
        · exact fresh bad

/-- A run that pulled anything closes its source exactly once, last. A run
that pulled nothing (`take(0)`) never started a producer and closes nothing. -/
theorem runLazy_closes_if_pulled (index : Nat) (t : Terminal α σ)
    (stages : List (Lazy α)) (state : σ) (items : List α) :
    (pulled (runLazy true index t false stages state items).1 = [] ∧
        .closed ∉ (runLazy true index t false stages state items).1) ∨
      ∃ before, (runLazy true index t false stages state items).1 = before ++ [.closed] ∧
        .closed ∉ before := by
  cases items with
  | nil =>
    rw [runLazy]
    split
    · left; simp [pulled]
    · right; exact ⟨[.exhausted], by simp⟩
  | cons item rest =>
    rw [runLazy]
    split
    · left; simp [pulled]
    · right
      obtain ⟨before, equal, fresh⟩ := runLazy_closes_once index t (Lazy.push index stages item).next
        (t.after state (Lazy.push index stages item).out) rest
      refine ⟨[.pull item] ++ (Lazy.push index stages item).visits ++
        t.seen (index + stages.length) (Lazy.push index stages item).out ++ before, ?_, ?_⟩
      · simp [equal]
      · intro mem
        simp only [List.mem_append, List.mem_singleton] at mem
        rcases mem with ((bad | bad) | bad) | bad
        · cases bad
        · obtain ⟨_, _, h⟩ := push_visits_only index stages item _ bad
          cases h
        · obtain ⟨_, _, h⟩ := seen_visits_only t _ _ _ bad
          cases h
        · exact fresh bad

/-- `take n` at the front of a pipeline pulls at most `n` items. -/
theorem take_pulls_at_most (index : Nat) (t : Terminal α σ) (n : Nat) (started : Bool)
    (stages : List (Lazy α)) (state : σ) (items : List α) :
    (pulled (runLazy true index t started (.take n :: stages) state items).1).length ≤ n := by
  induction items generalizing n started stages state with
  | nil =>
    rw [runLazy]
    split <;> cases started <;> simp [pulled]
  | cons item rest ih =>
    rw [runLazy]
    split
    · cases started <;> simp [pulled]
    · rename_i go
      cases n with
      | zero => simp [Lazy.blocked] at go
      | succ n =>
        simp only [pulled_append, pulled, pulled_push, pulled_seen, ite_true,
          List.singleton_append, List.length_cons, List.append_nil]
        have := ih n true (Lazy.push (index + 1) stages item).next
          (t.after state (Lazy.push (index + 1) stages item).out)
        simpa [Lazy.push] using Nat.succ_le_succ this

/-- `first()` on a source with an item pulls that one item and closes the
source without running it to its end. -/
theorem first_pulls_one (item : α) (rest : List α) :
    evaluate Terminal.first [] (item :: rest) = ([.pull item, .closed], some item) := by
  unfold evaluate evaluateFrom
  simp only [splitLazy]
  rw [runLazy]
  simp [Lazy.blocked, Terminal.first, Lazy.push, Terminal.seen, Terminal.after]
  rw [runLazy.eq_def]
  simp [Lazy.blocked]

/-- `take(0)` pulls nothing, so a producer never starts and has nothing to close. -/
theorem take_zero_pulls_nothing (t : Terminal α σ) (stages : List (Stage α)) (items : List α)
    (lazyOnly : ∀ s ∈ stages, ∃ l, s = .lazy l) :
    (evaluate t (.lazy (.take 0) :: stages) items).1 = [] := by
  have split : ∀ (ss : List (Stage α)), (∀ s ∈ ss, ∃ l, s = .lazy l) → (splitLazy ss).2 = [] := by
    intro ss
    induction ss with
    | nil => simp [splitLazy]
    | cons s more ih =>
      intro all
      obtain ⟨l, rfl⟩ := all s (by simp)
      simpa [splitLazy] using ih (fun x m => all x (by simp [m]))
  unfold evaluate
  rw [evaluateFrom]
  split
  · rename_i front h
    have : front = Lazy.take 0 :: (splitLazy stages).1 := by
      simp [splitLazy] at h; exact h.1.symm
    subst this
    rw [runLazy.eq_def]
    simp [Lazy.blocked]
  · rename_i h; simp [splitLazy, split stages lazyOnly] at h
  · rename_i h; simp [splitLazy, split stages lazyOnly] at h

/-- Per-item stages with no `take`. -/
def Lazy.unbounded : List (Lazy α) → Bool
  | [] => true
  | .take _ :: _ => false
  | _ :: rest => Lazy.unbounded rest

theorem unbounded_not_blocked (stages : List (Lazy α)) (unbounded : Lazy.unbounded stages = true) :
    Lazy.blocked stages = false := by
  induction stages with
  | nil => rfl
  | cons stage rest ih => cases stage <;> simp_all [Lazy.unbounded, Lazy.blocked]

theorem push_unbounded (index : Nat) (stages : List (Lazy α)) (item : α)
    (unbounded : Lazy.unbounded stages = true) :
    Lazy.unbounded (Lazy.push index stages item).next = true := by
  induction stages generalizing index item with
  | nil => rfl
  | cons stage rest ih =>
    cases stage with
    | «where» keep =>
      by_cases kept : keep item
      · simp only [Lazy.push, kept, ite_true, Lazy.unbounded]
        exact ih _ _ (by simpa [Lazy.unbounded] using unbounded)
      · simpa [Lazy.push, kept, Lazy.unbounded] using unbounded
    | map f =>
      simp only [Lazy.push, Lazy.unbounded]
      exact ih _ _ (by simpa [Lazy.unbounded] using unbounded)
    | take n => simp [Lazy.unbounded] at unbounded
    | drop n =>
      cases n with
      | zero =>
        simp only [Lazy.push, Lazy.unbounded]
        exact ih _ _ (by simpa [Lazy.unbounded] using unbounded)
      | succ n => simpa [Lazy.push, Lazy.unbounded] using unbounded

/-- `collect()` after per-item stages without `take` pulls the whole source. -/
theorem collect_pulls_everything (index : Nat) (stages : List (Lazy α)) (state : List α)
    (items : List α) (unbounded : Lazy.unbounded stages = true) (started : Bool) :
    pulled (runLazy true index Terminal.collect started stages state items).1 = items := by
  induction items generalizing started stages state with
  | nil => rw [runLazy]; simp [unbounded_not_blocked _ unbounded, Terminal.collect, pulled]
  | cons item rest ih =>
    rw [runLazy]
    simp only [unbounded_not_blocked _ unbounded, Terminal.collect, Bool.false_or,
      Bool.false_eq_true, ite_false, ite_true, pulled_append, pulled, pulled_push, pulled_seen,
      List.singleton_append, List.append_nil]
    exact congrArg _ (by apply ih; exact push_unbounded index stages item unbounded)

theorem collect_feed (done : List α) (items : List α) :
    Terminal.collect.feed done items = done ++ items := by
  induction items generalizing done with
  | nil => simp [Terminal.feed]
  | cons item rest ih =>
    have notDone : Terminal.collect.done done = false := rfl
    simp only [Terminal.feed, notDone, Bool.false_eq_true, ↓reduceIte, ih]
    simp [Terminal.collect]

theorem list_cons (stage : Lazy α) (rest : List (Lazy α)) (items : List α) :
    Lazy.list (stage :: rest) items = Lazy.list rest (Lazy.list [stage] items) := by
  cases stage <;> rfl

theorem splitLazy_semantics (stages : List (Stage α)) (items : List α) :
    listSemantics stages items =
      listSemantics (splitLazy stages).2 (Lazy.list (splitLazy stages).1 items) := by
  induction stages generalizing items with
  | nil => rfl
  | cons stage rest ih =>
    cases stage with
    | lazy s =>
      show listSemantics rest (Lazy.list [s] items) =
        listSemantics (splitLazy rest).2 (Lazy.list (s :: (splitLazy rest).1) items)
      rw [list_cons s (splitLazy rest).1]
      exact ih _
    | materialize f => rfl

theorem splitLazy_back (stages : List (Stage α)) (s : Lazy α) (more : List (Stage α)) :
    (splitLazy stages).2 ≠ .lazy s :: more := by
  induction stages with
  | nil => simp [splitLazy]
  | cons stage rest ih =>
    cases stage with
    | lazy s' => simpa [splitLazy] using ih
    | materialize f => simp [splitLazy]

/-- Laziness never changes a result: running a pipeline gives its terminal
folded over what the stages make of the whole source. -/
theorem results_agree (live : Bool) (index : Nat) (t : Terminal α σ)
    (stages : List (Stage α)) (items : List α) :
    (evaluateFrom live index t stages items).2 = t.feed t.init (listSemantics stages items) := by
  fun_induction evaluateFrom live index t stages items with
  | case1 live index stages items front split =>
    rw [splitLazy_semantics, split, runLazy_result]
    rfl
  | case2 live index stages items =>
    rename_i split _ _ run _ _ later ih
    have collected := runLazy_result _ _ _ _ _ _ _ ▸ congrArg Prod.snd run
    simp only [collect_feed, List.nil_append] at collected
    have result := congrArg Prod.snd later ▸ ih
    simp only at result ⊢
    rw [result, ← collected, splitLazy_semantics (stages := stages), split]
    rfl
  | case3 live index stages items front s more split =>
    exact absurd split (fun h => splitLazy_back stages s more (by rw [h]))

/-- `map` keeps the order and the number of the items. -/
theorem map_keeps_order (f : α → α) (items : List α) :
    (evaluate Terminal.collect [.lazy (.map f)] items).2 = items.map f := by
  rw [evaluate, results_agree]
  simp only [listSemantics, Lazy.list]
  rw [show Terminal.collect.init = ([] : List α) from rfl, collect_feed]
  simp

theorem map_keeps_length (f : α → α) (items : List α) :
    (evaluate Terminal.collect [.lazy (.map f)] items).2.length = items.length := by
  simp [map_keeps_order]

end Xsh.Host.Streams
