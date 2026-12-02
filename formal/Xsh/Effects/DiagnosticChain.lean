import Xsh.Effects.InPlace

namespace Xsh.Semantics.Effects.Solver.DiagnosticChain

structure Chain where
  first : String
  rest : List String
  deriving DecidableEq

def Chain.names (chain : Chain) := chain.first :: chain.rest

def Chain.prepend (name : String) (chain : Chain) : Chain := ⟨name, chain.names⟩

def Preferred (left right : Chain) : Prop :=
  left.names.length < right.names.length ∨
    left.names.length = right.names.length ∧ left.names ≤ right.names

instance (left right : Chain) : Decidable (Preferred left right) := by unfold Preferred; infer_instance

private theorem preferred_refl (a : Chain) : Preferred a a := .inr ⟨rfl, List.le_refl _⟩

private theorem preferred_total (a b : Chain) : Preferred a b ∨ Preferred b a := by
  by_cases eq : a.names.length = b.names.length
  · rcases List.le_total a.names b.names with h | h
    · exact .inl (.inr ⟨eq,h⟩)
    · exact .inr (.inr ⟨eq.symm,h⟩)
  · rcases Nat.lt_or_gt_of_ne eq with h | h
    · exact .inl (.inl h)
    · exact .inr (.inl h)

private theorem preferred_trans {a b c : Chain} (ab : Preferred a b) (bc : Preferred b c) :
    Preferred a c := by
  rcases ab with h | ⟨h, lex⟩ <;> rcases bc with j | ⟨j, lex'⟩
  · exact .inl (by omega)
  · exact .inl (by omega)
  · exact .inl (by omega)
  · exact .inr ⟨h.trans j, List.le_trans lex lex'⟩

private theorem preferred_antisymm {a b : Chain} (ab : Preferred a b) (ba : Preferred b a) : a = b := by
  rcases ab with h | ⟨h, lex⟩ <;> rcases ba with j | ⟨j,lex'⟩
  · omega
  · omega
  · omega
  · have eq := List.le_antisymm lex lex'
    cases a; cases b; simpa [Chain.names] using eq

private theorem prepend_preferred (name : String) {a b : Chain} (h : Preferred a b) :
    Preferred (a.prepend name) (b.prepend name) := by
  rcases h with shorter | ⟨same,lex⟩
  · exact .inl (by simpa [Chain.prepend, Chain.names] using shorter)
  · exact .inr ⟨by simpa [Chain.prepend, Chain.names] using same,
      List.cons_le_cons_iff.mpr (.inr ⟨rfl,lex⟩)⟩

def choose : Option Chain → Option Chain → Option Chain
  | none, other | other, none => other
  | some old, some new => if Preferred old new then some old else some new

def NoWorse : Option Chain → Option Chain → Prop
  | _, none => True
  | none, some _ => False
  | some a, some b => Preferred a b

private theorem noWorse_refl (a : Option Chain) : NoWorse a a := by
  cases a with
  | none => trivial
  | some v => exact preferred_refl v

private theorem noWorse_trans {a b c : Option Chain} (ab : NoWorse a b) (bc : NoWorse b c) :
    NoWorse a c := by
  cases a <;> cases b <;> cases c <;> simp_all [NoWorse]
  exact preferred_trans ab bc

private theorem noWorse_antisymm {a b : Option Chain} (ab : NoWorse a b) (ba : NoWorse b a) :
    a = b := by
  cases a <;> cases b <;> simp_all [NoWorse]
  exact preferred_antisymm ab ba

private theorem choice_bounds (a b : Option Chain) :
    NoWorse (choose a b) a ∧ NoWorse (choose a b) b := by
  cases a with
  | none => exact ⟨True.intro, noWorse_refl b⟩
  | some old =>
    cases b with
    | none => exact ⟨preferred_refl _,True.intro⟩
    | some new =>
      by_cases h : Preferred old new
      · simp [choose, h, NoWorse, preferred_refl]
      · simp [choose, h, NoWorse, preferred_refl, (preferred_total old new).resolve_left h]

abbrev State (declarations : Nat) := Fin declarations → Option Chain

def contribution (name : Fin n → String) (state : State n) (edge : Edge n) : Option Chain :=
  if edge.readsContract then none else (state edge.target).map (Chain.prepend (name edge.target))

def update (name : Fin n → String) (state : State n) (visit : InPlace.Visit n) : State n :=
  fun node => if node = visit.1 then choose (state node) (contribution name state visit.2) else state node

def sweep (name : Fin n → String) (state : State n) (visits : List (InPlace.Visit n)) : State n :=
  visits.foldl (update name) state

inductive Route (graph : Graph n) (name : Fin n → String) (seed : State n) : Fin n → List (Fin n) → Chain → Prop
  | direct (atNode : seed node = some chain) : Route graph name seed node [] chain
  | via (edge : Edge n) (present : edge ∈ (graph.node node).edges) (readsSummary : edge.readsContract = false)
      (origin : Route graph name seed edge.target tail chain) :
      Route graph name seed node (edge.target :: tail) (chain.prepend (name edge.target))

private theorem contribution_mono (name : Fin n → String) (edge : Edge n) {left right : State n}
    (below : ∀ node, NoWorse (left node) (right node)) :
    NoWorse (contribution name left edge) (contribution name right edge) := by
  cases h : edge.readsContract
  · have order := below edge.target
    cases l : left edge.target <;> cases r : right edge.target <;> simp_all [contribution, NoWorse]
    exact prepend_preferred _ order
  · simp [contribution,h,NoWorse]

private theorem update_improves (name : Fin n → String) (state : State n) (visit : InPlace.Visit n)
    (node : Fin n) : NoWorse (update name state visit node) (state node) := by
  by_cases same : node = visit.1
  · simp only [update,same,ite_true]; exact (choice_bounds _ _).1
  · simpa [update,same] using noWorse_refl (state node)

private theorem sweep_improves (name : Fin n → String) (state : State n) (visits : List (InPlace.Visit n))
    (node : Fin n) : NoWorse (sweep name state visits node) (state node) := by
  induction visits generalizing state with
  | nil => exact noWorse_refl _
  | cons visit tail ih => exact noWorse_trans (ih _) (update_improves name state visit node)

private theorem swept_edge (name : Fin n → String) (state : State n) (visits : List (InPlace.Visit n))
    (included : (node,edge) ∈ visits) :
    NoWorse (sweep name state visits node) (contribution name state edge) := by
  induction visits generalizing state with
  | nil => simp at included
  | cons visit tail ih =>
    rcases List.mem_cons.mp included with same | rest
    · subst visit
      apply noWorse_trans (sweep_improves name (update name state (node,edge)) tail node)
      simpa [update] using (choice_bounds (state node) (contribution name state edge)).2
    · exact noWorse_trans (ih _ rest) (contribution_mono name edge (update_improves name state visit))

private theorem suffix_route {graph : Graph n} {name : Fin n → String} {seed : State n}
    {first : Fin n} {tail : List (Fin n)} {chain : Chain}
    (route : Route graph name seed first tail chain) (simple : (first :: tail).Nodup)
    (member : node ∈ first :: tail) :
    ∃ rest witness, Route graph name seed node rest witness ∧
      (node :: rest).Nodup ∧ witness.names.length ≤ chain.names.length := by
  induction route with
  | direct atNode =>
    simp at member
    subst node
    exact ⟨[], _, .direct atNode, simple, Nat.le_refl _⟩
  | via edge present reads origin ih =>
    rcases List.mem_cons.mp member with same | later
    · subst node
      exact ⟨_, _, .via edge present reads origin, simple, Nat.le_refl _⟩
    · obtain ⟨rest,witness,derived,nodup,len⟩ := ih simple.tail later
      exact ⟨rest,witness,derived,nodup, Nat.le_trans len (by simp [Chain.prepend, Chain.names])⟩

private theorem simple_route {graph : Graph n} {name : Fin n → String} {seed : State n}
    (route : Route graph name seed node tail chain) :
    ∃ rest witness, Route graph name seed node rest witness ∧ (node :: rest).Nodup ∧ Preferred witness chain := by
  induction route with
  | direct atNode => exact ⟨[],_,.direct atNode, by simp, preferred_refl _⟩
  | @via node oldTail oldChain edge present reads prior ih =>
    obtain ⟨rest,witness,derived,nodup,order⟩ := ih
    by_cases returns : node ∈ edge.target :: rest
    · obtain ⟨rest',witness',route',simple,len⟩ := suffix_route derived nodup returns
      have shorter : Preferred witness' (witness.prepend (name edge.target)) :=
        .inl (Nat.lt_succ_of_le len)
      exact ⟨rest',witness',route',simple,preferred_trans shorter (prepend_preferred _ order)⟩
    · exact ⟨_,_,.via edge present reads derived, List.nodup_cons.mpr ⟨returns,nodup⟩, prepend_preferred _ order⟩

def runs (name : Fin n → String) (seed : State n) (order : Nat → List (InPlace.Visit n)) : Nat → State n
  | 0 => seed
  | k+1 => sweep name (runs name seed order k) (order k)

private theorem runs_improve (name : Fin n → String) (seed : State n) (order : Nat → List (InPlace.Visit n))
    (k : Nat) (node : Fin n) : NoWorse (runs name seed order k node) (seed node) := by
  induction k with
  | zero => exact noWorse_refl _
  | succ k ih => exact noWorse_trans (sweep_improves name _ _ node) ih

private theorem prefix_bound (name : Fin n → String) (state : State n) (edge : Edge n)
    (reads : edge.readsContract = false) (atTarget : NoWorse (state edge.target) (some chain)) :
    NoWorse (contribution name state edge) (some (chain.prepend (name edge.target))) := by
  cases h : state edge.target with
  | none => simp [h,NoWorse] at atTarget
  | some prior =>
    simp only [contribution,reads,Bool.false_eq_true,ite_false,h,Option.map_some,NoWorse]
    exact prepend_preferred _ (by simpa [h,NoWorse] using atTarget)

private theorem covered_route {graph : Graph n} {name : Fin n → String} {seed : State n}
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k))
    (route : Route graph name seed node tail chain) (k : Nat) (covered : tail.length ≤ k) :
    NoWorse (runs name seed order k node) (some chain) := by
  induction route generalizing k with
  | direct atNode => rw [← atNode]; exact runs_improve _ _ _ _ _
  | via edge present reads origin ih =>
    cases k with
    | zero => simp at covered
    | succ k =>
      exact noWorse_trans (swept_edge name _ _ ((complete k _ _).mpr present))
        (prefix_bound name _ edge reads (ih k (by simpa using covered)))

private def Attained (graph : Graph n) (name : Fin n → String) (seed state : State n) : Prop :=
  ∀ node chain, state node = some chain → ∃ tail, Route graph name seed node tail chain

private def Optimal (graph : Graph n) (name : Fin n → String) (seed state : State n) : Prop :=
  ∀ node tail chain, Route graph name seed node tail chain → NoWorse (state node) (some chain)

private theorem choice_source (left right : Option Chain) : choose left right = left ∨ choose left right = right := by
  cases left with
  | none => exact .inr rfl
  | some old =>
    cases right with
    | none => exact .inl rfl
    | some new => by_cases h : Preferred old new <;> simp [choose,h]

private theorem sweep_attained (graph : Graph n) (name : Fin n → String) (seed state : State n)
    (visits : List (InPlace.Visit n)) (valid : ∀ v ∈ visits, v.2 ∈ (graph.node v.1).edges)
    (initial : Attained graph name seed state) : Attained graph name seed (sweep name state visits) := by
  induction visits generalizing state with
  | nil => exact initial
  | cons v rest ih =>
    apply ih (update name state v) (fun w hw => valid w (List.mem_cons_of_mem _ hw))
    intro node chain reached
    by_cases target : node = v.1
    · subst node
      simp only [update,ite_true] at reached
      rcases choice_source (state v.1) (contribution name state v.2) with old | added
      · exact initial _ _ (old.symm.trans reached)
      · have fromTarget := added.symm.trans reached
        cases reads : v.2.readsContract with
        | true => simp [contribution,reads] at fromTarget
        | false =>
          cases targetValue : state v.2.target with
          | none => simp [contribution,reads,targetValue] at fromTarget
          | some witness =>
            have eq : witness.prepend (name v.2.target) = chain := by simpa [contribution,reads,targetValue] using fromTarget
            subst chain
            obtain ⟨tail,origin⟩ := initial _ _ targetValue
            exact ⟨_,.via v.2 (valid v List.mem_cons_self) reads origin⟩
    · exact initial _ _ (by simpa [update,target] using reached)

private theorem runs_attained (graph : Graph n) (name : Fin n → String) (seed : State n)
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k)) (k : Nat) :
    Attained graph name seed (runs name seed order k) := by
  induction k with
  | zero => exact fun _ _ h => ⟨[], .direct h⟩
  | succ k ih => exact sweep_attained graph name seed _ _ (fun v hv => (complete k _ _).mp hv) ih

private theorem bounded_optimal (graph : Graph n) (name : Fin n → String) (seed : State n)
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k))
    (k : Nat) (enough : n ≤ k) : Optimal graph name seed (runs name seed order k) := by
  intro node tail chain route
  obtain ⟨rest,witness,origin,simple,preferred⟩ := simple_route route
  have bound := simple.length_le_of_subset (l₂ := List.finRange n) (fun x _ => List.mem_finRange x)
  simp only [List.length_cons,List.length_finRange] at bound
  exact noWorse_trans (covered_route order complete origin k (by omega)) preferred

private theorem optimal_dominates {graph : Graph n} {name : Fin n → String} {seed left right : State n}
    (best : Optimal graph name seed left) (real : Attained graph name seed right) (node : Fin n) :
    NoWorse (left node) (right node) := by
  cases h : right node with
  | none => cases left node <;> trivial
  | some witness =>
    obtain ⟨tail,route⟩ := real _ _ h
    exact best node tail witness route

private theorem unique_answer {graph : Graph n} {name : Fin n → String} {seed left right : State n}
    (bestLeft : Optimal graph name seed left) (realLeft : Attained graph name seed left)
    (bestRight : Optimal graph name seed right) (realRight : Attained graph name seed right) : left = right := by
  funext node
  exact noWorse_antisymm (optimal_dominates bestLeft realRight node) (optimal_dominates bestRight realLeft node)

theorem complete_sweeps_choose_best (graph : Graph n) (name : Fin n → String) (seed : State n)
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k)) :
    (∀ node chain, runs name seed order n node = some chain → ∃ tail, Route graph name seed node tail chain) ∧
    (∀ node tail chain, Route graph name seed node tail chain → NoWorse (runs name seed order n node) (some chain)) ∧
    ∀ other : Nat → List (InPlace.Visit n), (∀ k, InPlace.Complete graph (other k)) →
      ∀ k, n ≤ k → runs name seed other k = runs name seed order n := by
  have real := runs_attained graph name seed order complete n
  have best := bounded_optimal graph name seed order complete n (Nat.le_refl _)
  exact ⟨real,best,fun other covered k enough => unique_answer
    (bounded_optimal graph name seed other covered k enough) (runs_attained graph name seed other covered k) best real⟩

theorem unchanged_sweep_chooses_best (graph : Graph n) (name : Fin n → String) (seed : State n)
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k)) (k : Nat)
    (stable : runs name seed order (k+1) = runs name seed order k) :
    runs name seed order k = runs name seed order n := by
  apply unique_answer _ (runs_attained graph name seed order complete k)
    (bounded_optimal graph name seed order complete n (Nat.le_refl _)) (runs_attained graph name seed order complete n)
  intro node tail chain route
  induction route with
  | direct atNode => rw [← atNode]; exact runs_improve _ _ _ _ _
  | via edge present reads origin ih =>
    have h := swept_edge name (runs name seed order k) (order k) ((complete k _ _).mpr present)
    rw [← runs, stable] at h
    exact noWorse_trans h (prefix_bound name _ edge reads ih)

private theorem choice_present (a b : Option Chain) : (choose a b).isSome = (a.isSome || b.isSome) := by
  cases a with
  | none => rfl
  | some a =>
    cases b with
    | none => rfl
    | some b => by_cases h : Preferred a b <;> simp [choose,h]

private theorem pass_present (graph : Graph n) (name : Fin n → String) (state : State n)
    (facts : SolverState n) (visits : List (InPlace.Visit n))
    (contracts : ∀ v ∈ visits, v.2.readsContract = true → ((graph.node v.2.target).declared).isSome)
    (same : ∀ i, (state i).isSome = facts i none) :
    ∀ i, (sweep name state visits i).isSome = InPlace.sweep graph facts visits i none := by
  induction visits generalizing state facts with
  | nil => exact same
  | cons v rest ih =>
    apply ih (update name state v) (InPlace.update graph facts v) (fun w hw => contracts w (List.mem_cons_of_mem _ hw))
    intro i
    by_cases eq : i = v.1
    · simp only [update,InPlace.update,eq,ite_true,choice_present,same]
      congr 1
      have visible : ∀ f, visibleEdgeFacts v.2 f none = f none := by
        intro f
        cases cap : v.2.capturesError <;> simp [visibleEdgeFacts,captureErrorFacts,cap]
      simp only [edgeContribution,visible,readEdge,contribution]
      cases h : v.2.readsContract with
      | false => simp [same]
      | true =>
        obtain ⟨decl,hd⟩ := Option.isSome_iff_exists.mp (contracts v List.mem_cons_self h)
        simp [hd,declaredFacts]
    · simpa [update,InPlace.update,eq] using same i

theorem best_chain_present_iff_unresolved (graph : Graph n) (name : Fin n → String) (seed : State n)
    (order : Nat → List (InPlace.Visit n)) (complete : ∀ k, InPlace.Complete graph (order k))
    (direct : ∀ i, (seed i).isSome = (graph.node i).direct none)
    (contracts : ∀ i e, e ∈ (graph.node i).edges → e.readsContract = true → ((graph.node e.target).declared).isSome)
    (node : Fin n) : (runs name seed order n node).isSome = solve graph node none := by
  have faithful (k : Nat) : ∀ i, (runs name seed order k i).isSome = InPlace.runs graph order k i none := by
    induction k with
    | zero => exact direct
    | succ k ih => exact pass_present graph name _ _ _ (fun v hv => contracts _ _ ((complete k _ _).mp hv)) ih
  have bound : n ≤ iterationLimit n := by
    have lower (xs : List (Fin n)) : xs.length ≤ (xs.map (fun _ => allEffects.length + 1)).sum := by
      induction xs with
      | nil => simp
      | cons x xs ih => simp only [List.length_cons,List.map_cons,List.sum_cons]; omega
    simpa [iterationLimit,stateSlots,List.length_flatMap,factsUniverse] using lower (List.finRange n)
  have best := (complete_sweeps_choose_best graph name seed order complete).2.2 order complete (iterationLimit n) bound
  rw [← best, faithful, (InPlace.complete_sweeps_solve graph order complete).1]

end Xsh.Semantics.Effects.Solver.DiagnosticChain
