import Xsh.Effects.Specialization

namespace Xsh.Semantics.Effects.RecursiveSymbolic

open Xsh.Syntax
open Xsh.Core (EffectExpression SymbolicContract)
open Specialization (Summary slot)

abbrev State (scope : Fin n → Nat) := (node : Fin n) → EffectExpression (scope node)

inductive Callee (n : Nat) where
  | local (node : Fin n)
  | external (parameters : Nat) (value : Summary parameters)
  | declared (effects : Xsh.Core.EffectSet)

def Callee.parameters (scope : Fin n → Nat) : Callee n → Nat
  | .local node => scope node
  | .external count _ => count
  | .declared _ => 0

def Callee.expression (scope : Fin n → Nat) (state : State scope) (callee : Callee n) :
    EffectExpression (callee.parameters scope) :=
  match callee with
  | .local node => state node
  | .external _ value => value.known
  | .declared effects => .finite effects

structure Call (scope : Fin n → Nat) (owner : Fin n) where
  target : Callee n
  argument : Fin (target.parameters scope) → SymbolicContract (scope owner)
  capturesError : Bool

structure Graph (n : Nat) where
  scope : Fin n → Nat
  names : Fin n → String
  direct : State scope
  calls : (owner : Fin n) → List (Call scope owner)

def contribution (g : Graph n) (state : State g.scope) (e : Call g.scope owner) :
    EffectExpression (g.scope owner) :=
  let source : Summary (e.target.parameters g.scope) := ⟨e.target.expression _ state, none⟩
  (Specialization.acrossCall (Specialization.applyArguments source e.argument (g.names owner)) none e.capturesError).known

abbrev Visit (g : Graph n) := (owner : Fin n) × Call g.scope owner

def update (g : Graph n) (state : State g.scope) (v : Visit g) : State g.scope :=
  fun node => if eq : v.1 = node then eq ▸ ((state v.1).union (contribution g state v.2)) else state node

def LeExpr (left right : EffectExpression p) : Prop :=
  ∀ (position : Option (Fin p)) (effect : Effect), (slot left position).contains effect = true →
    (slot right position).contains effect = true

def Below {scope : Fin n → Nat} (left right : State scope) : Prop := ∀ node, LeExpr (left node) (right node)

private theorem below_refl {scope : Fin n → Nat} (s : State scope) : Below s s :=
  fun _ _ _ h => h

private theorem below_trans {scope : Fin n → Nat} {a b c : State scope} (ab : Below a b) (bc : Below b c) :
    Below a c := fun i j e h => bc i j e (ab i j e h)

private theorem union_slot (left right : EffectExpression p) (position : Option (Fin p)) (effect : Effect) :
    (slot (left.union right) position).contains effect = true ↔
      (slot left position).contains effect = true ∨ (slot right position).contains effect = true := by
  cases position <;> simp [Specialization.slot,EffectExpression.union,Vector.get,Fin.cast]

private theorem target_mono (g : Graph n) {a b : State g.scope} (ab : Below a b) (callee : Callee n) :
    LeExpr (callee.expression _ a) (callee.expression _ b) := by
  cases callee with
  | «local» node => exact ab node
  | external => exact fun _ _ h => h
  | declared => exact fun _ _ h => h

private theorem transfer_slots (g : Graph n) (s : State g.scope) (e : Call g.scope owner)
    (position : Option (Fin (g.scope owner))) (effect : Effect) :
    (slot (contribution g s e) position).contains effect = true ↔
      (e.capturesError = false ∨ effect ≠ .error) ∧
      ((position = none ∧ (e.target.expression _ s).direct.contains effect = true) ∨
       ∃ i value, e.argument i = .known value ∧ ((e.target.expression _ s).coefficients.get i).contains effect = true ∧
        (slot value position).contains effect = true) := by
  let source : Summary (e.target.parameters g.scope) := ⟨e.target.expression _ s,none⟩
  exact (Specialization.checked_call_transfer source (fun i => some (e.argument i)) e.argument (g.names owner)
    (List.finRange _) List.mem_finRange (fun _ _ => rfl) none e.capturesError).2 position effect

private theorem contribution_mono (g : Graph n) {a b : State g.scope} (ab : Below a b) (e : Call g.scope owner) :
    LeExpr (contribution g a e) (contribution g b e) := by
  intro position effect member
  obtain ⟨capture,origin⟩ := (transfer_slots g a e position effect).mp member
  apply (transfer_slots g b e position effect).mpr
  refine ⟨capture,?_⟩
  rcases origin with ⟨absent,direct⟩ | ⟨i,value,actual,coefficient,member⟩
  · exact .inl ⟨absent,target_mono g ab e.target none effect direct⟩
  · exact .inr ⟨i,value,actual,target_mono g ab e.target (some i) effect coefficient,member⟩

private theorem update_owner (g : Graph n) (s : State g.scope) (v : Visit g) :
    update g s v v.1 = (s v.1).union (contribution g s v.2) := by
  simp [update]

private theorem update_extends (g : Graph n) (s : State g.scope) (v : Visit g) : Below s (update g s v) := by
  intro node position effect member
  by_cases eq : v.1 = node
  · subst node
    rw [update_owner]
    exact (union_slot _ _ _ _).mpr (.inl member)
  · simpa [update,eq] using member

def Closed (g : Graph n) (s : State g.scope) : Prop :=
  Below g.direct s ∧ ∀ owner e, e ∈ g.calls owner → LeExpr (contribution g s e) (s owner)

private theorem update_below_closed (g : Graph n) {s bound : State g.scope} (witness : Closed g bound)
    (below : Below s bound) (v : Visit g) (member : v.2 ∈ g.calls v.1) : Below (update g s v) bound := by
  intro node position effect has
  by_cases eq : v.1 = node
  · subst node
    rw [update_owner] at has
    rcases (union_slot _ _ _ _).mp has with old | new
    · exact below _ _ _ old
    · exact witness.2 _ _ member _ _ (contribution_mono g below v.2 _ _ new)
  · exact below _ _ _ (by simpa [update,eq] using has)

def slots (scope : Fin n → Nat) : List ((i : Fin n) × Option (Fin (scope i))) :=
  (List.finRange n).flatMap fun i => (none :: (List.finRange (scope i)).map some).map (Sigma.mk i)

private theorem slot_in_list (scope : Fin n → Nat) (i : Fin n) (p : Option (Fin (scope i))) :
    Sigma.mk i p ∈ slots scope := by
  apply List.mem_flatMap.mpr
  refine ⟨i,List.mem_finRange _,List.mem_map.mpr ⟨p,?_,rfl⟩⟩
  cases p <;> simp

def asFacts (scope : Fin n → Nat) (s : State scope) : Solver.SolverState (slots scope).length :=
  fun pos fact => match fact with
    | none => false
    | some e =>
      let index := (slots scope).get pos
      (slot (s index.1) index.2).contains e

private theorem facts_mono (scope : Fin n → Nat) {a b : State scope} (below : Below a b) :
    Solver.stateLe (asFacts scope a) (asFacts scope b) := by
  intro pos fact yes
  cases fact with
  | none => exact yes
  | some e => exact below _ _ _ yes

private theorem faithful (scope : Fin n → Nat) {a b : State scope} (same : asFacts scope a = asFacts scope b) :
    a = b := by
  funext i
  have eq (p : Option (Fin (scope i))) (e : Effect) :
      (slot (a i) p).contains e = (slot (b i) p).contains e := by
    obtain ⟨pos,atPos⟩ := List.mem_iff_get.mp (slot_in_list scope i p)
    have h := congrFun (congrFun same pos) (some e)
    have data : (slots scope).get pos = ⟨i,p⟩ := atPos
    let read (s : State scope) (index : (j : Fin n) × Option (Fin (scope j))) :=
      (slot (s index.1) index.2).contains e
    change read a ((slots scope).get pos) = read b ((slots scope).get pos) at h
    exact (congrArg (read a) data).symm.trans (h.trans (congrArg (read b) data))
  exact EffectExpression.ext (Xsh.Core.EffectSet.ext_contains (eq none))
    (fun j => Xsh.Core.EffectSet.ext_contains (eq (some j)))

private theorem below_antisymm {scope : Fin n → Nat} {a b : State scope} (ab : Below a b) (ba : Below b a) : a = b := by
  apply faithful scope
  funext i fact
  exact Bool.eq_iff_iff.mpr ⟨facts_mono scope ab i fact,facts_mono scope ba i fact⟩

def sweep (g : Graph n) (s : State g.scope) (visits : List (Visit g)) : State g.scope :=
  visits.foldl (update g) s

def Complete (g : Graph n) (visits : List (Visit g)) : Prop :=
  ∀ owner e, (⟨owner,e⟩ : Visit g) ∈ visits ↔ e ∈ g.calls owner

def runs (g : Graph n) (order : Nat → List (Visit g)) : Nat → State g.scope
  | 0 => g.direct
  | k+1 => sweep g (runs g order k) (order k)

private theorem sweep_extends (g : Graph n) (s : State g.scope) (visits : List (Visit g)) : Below s (sweep g s visits) := by
  induction visits generalizing s with
  | nil => exact below_refl _
  | cons v rest ih => exact below_trans (update_extends g s v) (ih _)

private theorem sweep_covers (g : Graph n) (s : State g.scope) (v : Visit g) (visits : List (Visit g))
    (member : v ∈ visits) : LeExpr (contribution g s v.2) (sweep g s visits v.1) := by
  induction visits generalizing s with
  | nil => simp at member
  | cons head rest ih =>
    intro pos effect has
    rcases List.mem_cons.mp member with h | later
    · subst head
      apply sweep_extends g (update g s v) rest v.1 pos effect
      rw [update_owner]
      exact (union_slot _ _ _ _).mpr (.inr has)
    · exact ih _ later pos effect (contribution_mono g (update_extends g s head) v.2 pos effect has)

private theorem sweep_below (g : Graph n) (visits : List (Visit g)) {s bound : State g.scope}
    (valid : ∀ v ∈ visits, v.2 ∈ g.calls v.1) (closed : Closed g bound) (below : Below s bound) :
    Below (sweep g s visits) bound := by
  induction visits generalizing s with
  | nil => exact below
  | cons v rest ih =>
    exact ih (fun w h => valid w (List.mem_cons_of_mem _ h))
      (update_below_closed g closed below v (valid v List.mem_cons_self))

private theorem runs_below (g : Graph n) (order : Nat → List (Visit g)) (all : ∀ k, Complete g (order k))
    {bound : State g.scope} (closed : Closed g bound) (k : Nat) : Below (runs g order k) bound := by
  induction k with
  | zero => exact closed.1
  | succ k ih => exact sweep_below g _ (fun v h => (all k _ _).mp h) closed ih

private theorem runs_above_direct (g : Graph n) (order : Nat → List (Visit g)) (k : Nat) : Below g.direct (runs g order k) := by
  induction k with
  | zero => exact below_refl _
  | succ k ih => exact below_trans ih (sweep_extends g _ _)

private theorem closed_on_stop (g : Graph n) (order : Nat → List (Visit g)) (all : ∀ k, Complete g (order k))
    (k : Nat) (stop : runs g order (k+1) = runs g order k) : Closed g (runs g order k) := by
  refine ⟨runs_above_direct g order k,?_⟩
  intro owner e present
  have h := sweep_covers g (runs g order k) ⟨owner,e⟩ (order k) ((all k owner e).mpr present)
  rw [← runs,stop] at h
  exact h

def limit (g : Graph n) := Solver.iterationLimit (slots g.scope).length

private theorem some_pass_stops (g : Graph n) (order : Nat → List (Visit g)) :
    ∃ k ≤ limit g, runs g order (k+1) = runs g order k := by
  classical
  apply Classical.byContradiction
  intro absent
  have changing (k : Nat) (within : k ≤ limit g) (same : runs g order (k+1) = runs g order k) : False :=
    absent ⟨k,within,same⟩
  let rank := fun k => Solver.stateRank (asFacts g.scope (runs g order k))
  have increases (k : Nat) (before : k ≤ limit g) : rank k < rank (k+1) := by
    apply Solver.stateRank_strict_of_ne
    · exact facts_mono _ (sweep_extends g _ _)
    · intro same
      exact changing k before (faithful _ same).symm
  have grows (k : Nat) (before : k ≤ limit g + 1) : k ≤ rank k := by
    induction k with
    | zero => omega
    | succ k ih =>
      have step := increases k (by omega)
      have old := ih (by omega)
      omega
  have endRank := grows (limit g+1) (Nat.le_refl _)
  have bound : rank (limit g+1) ≤ limit g := Solver.stateRank_bounded _
  omega

private theorem runs_mono (g : Graph n) (order : Nat → List (Visit g)) (i j : Nat) (increasing : i ≤ j) :
    Below (runs g order i) (runs g order j) := by
  induction increasing with
  | refl => exact below_refl _
  | step h ih => exact below_trans ih (sweep_extends g _ _)

def Least (g : Graph n) (s : State g.scope) : Prop :=
  Closed g s ∧ ∀ b, Closed g b → Below s b

theorem recursive_known_least (g : Graph n) (order : Nat → List (Visit g)) (all : ∀ k, Complete g (order k)) :
    (∀ k, limit g ≤ k → Least g (runs g order k)) ∧
    (∀ k, runs g order (k+1) = runs g order k → Least g (runs g order k)) := by
  have early (k : Nat) (stop : runs g order (k+1) = runs g order k) : Least g (runs g order k) :=
    ⟨closed_on_stop g order all k stop,fun _ h => runs_below g order all h k⟩
  refine ⟨?_,early⟩
  intro k enough
  obtain ⟨t,within,stop⟩ := some_pass_stops g order
  have first := early t stop
  have eq := below_antisymm (runs_below g order all first.1 k) (runs_mono g order t k (Nat.le_trans within enough))
  rw [eq]
  exact first

theorem recursive_known_order (g : Graph n) (left right : Nat → List (Visit g))
    (leftComplete : ∀ k, Complete g (left k)) (rightComplete : ∀ k, Complete g (right k))
    (i j : Nat) (enoughI : limit g ≤ i) (enoughJ : limit g ≤ j) :
    runs g left i = runs g right j := by
  have a := (recursive_known_least g left leftComplete).1 i enoughI
  have b := (recursive_known_least g right rightComplete).1 j enoughJ
  exact below_antisymm (a.2 _ b.1) (b.2 _ a.1)

def visitsByNode (g : Graph n) (nodes : List (Fin n)) : List (Visit g) :=
  nodes.flatMap fun owner => (g.calls owner).map fun e => ⟨owner,e⟩

theorem complete_declarations (g : Graph n) (nodes : List (Fin n)) (all : ∀ i, i ∈ nodes) :
    Complete g (visitsByNode g nodes) := by
  intro owner e
  constructor
  · intro visited
    obtain ⟨i,_,edge⟩ := List.mem_flatMap.mp visited
    obtain ⟨call,present,same⟩ := List.mem_map.mp edge
    cases same
    exact present
  · intro present
    exact List.mem_flatMap.mpr ⟨owner,all _,List.mem_map.mpr ⟨e,present,rfl⟩⟩

end Xsh.Semantics.Effects.RecursiveSymbolic
