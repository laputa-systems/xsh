import Xsh.Effects.JointSolver

namespace Xsh.Semantics.Effects.JointSolver

open Xsh.Core (EffectExpression SymbolicContract)
open RecursiveSymbolic (Graph Visit Callee Call)
open Solver (NodeRenaming)
open Solver.DiagnosticChain (Chain)

def reindexCall (g : Graph n) (r : NodeRenaming n) (j : Fin n) :
    Call g.scope (r.backward j) → Call (fun i => g.scope (r.backward i)) j
  | ⟨.local t,arg,cap⟩ => ⟨.local (r.forward t),fun k => arg (k.cast (congrArg g.scope (r.backward_forward t))),cap⟩
  | ⟨.external p s,arg,cap⟩ => ⟨.external p s,arg,cap⟩
  | ⟨.declared effects,arg,cap⟩ => ⟨.declared effects,arg,cap⟩

def reindex (g : Graph n) (r : NodeRenaming n) : Graph n where
  scope := fun i => g.scope (r.backward i)
  names := fun i => g.names (r.backward i)
  direct := fun i => g.direct (r.backward i)
  calls := fun i => (g.calls (r.backward i)).map (reindexCall g r i)

def reindexAnswers (g : Graph n) (r : NodeRenaming n) (s : State g) : State (reindex g r) :=
  ⟨fun i => s.known (r.backward i),fun i => s.reasons (r.backward i)⟩

private theorem local_specialization {g : Graph n} (s : State g) {t u : Fin n} (eq : u = t) (owner : String)
    (args : Fin (g.scope t) → SymbolicContract p) (cap : Bool) (diagnostics : Diagnostics n) (name : Fin n → Option String) :
    Specialization.acrossCall
      (Specialization.applyArguments ⟨s.known u,diagnostics u⟩ (fun k => args (k.cast (congrArg g.scope eq))) owner)
      (name u) cap =
    Specialization.acrossCall (Specialization.applyArguments ⟨s.known t,diagnostics t⟩ args owner) (name t) cap := by
  cases eq; rfl

private theorem contributions_reindex (g : Graph n) (r : NodeRenaming n) (s : State g) (j : Fin n)
    (e : Call g.scope (r.backward j)) :
    RecursiveSymbolic.contribution (reindex g r) (reindexAnswers g r s).known (reindexCall g r j e) =
      RecursiveSymbolic.contribution g s.known e ∧
    reason (reindex g r) (reindexAnswers g r s) (reindexCall g r j e) = reason g s e := by
  cases e with
  | mk target arg cap =>
    cases target with
    | external | declared => exact ⟨rfl,rfl⟩
    | «local» t =>
      exact ⟨congrArg Specialization.Summary.known (local_specialization s (r.backward_forward t) _ arg cap (fun _ => none) (fun _ => none)),
        congrArg Specialization.Summary.diagnostic (local_specialization s (r.backward_forward t) _ arg cap s.reasons (fun i => some (g.names i)))⟩

private theorem update_reindex (g : Graph n) (r : NodeRenaming n) (s : State g) (j : Fin n) (e : Call g.scope (r.backward j)) :
    update (reindex g r) (reindexAnswers g r s) ⟨j,reindexCall g r j e⟩ =
      reindexAnswers g r (update g s ⟨r.backward j,e⟩) := by
  have values := contributions_reindex g r s j e
  have keq : ∀ i, (update (reindex g r) (reindexAnswers g r s) ⟨j,reindexCall g r j e⟩).known i =
      (reindexAnswers g r (update g s ⟨r.backward j,e⟩)).known i := by
    intro i
    by_cases h : j = i
    · subst i
      simp [update,RecursiveSymbolic.update,reindexAnswers]
      exact congrArg _ values.1
    · have back : r.backward j ≠ r.backward i := fun eq => h (by simpa [r.forward_backward] using congrArg r.forward eq)
      simp [update,RecursiveSymbolic.update,reindexAnswers,h,back]
      rfl
  have deq : ∀ i, (update (reindex g r) (reindexAnswers g r s) ⟨j,reindexCall g r j e⟩).reasons i =
      (reindexAnswers g r (update g s ⟨r.backward j,e⟩)).reasons i := by
    intro i
    by_cases h : i = j
    · subst i
      simp [update,reindexAnswers]
      exact congrArg _ values.2
    · have back : r.backward i ≠ r.backward j := fun eq => h (by simpa [r.forward_backward] using congrArg r.forward eq)
      simp [update,reindexAnswers,h,back]
  have ext {g : Graph n} (a b : State g) (known : a.known = b.known) (d : a.reasons = b.reasons) : a = b := by
    cases a; cases b; simp_all
  exact ext _ _ (funext keq) (funext deq)

private theorem owner_sweep_reindex (g : Graph n) (r : NodeRenaming n) (s : State g) (j : Fin n) (calls : List (Call g.scope (r.backward j))) :
    sweep (reindex g r) (reindexAnswers g r s) (calls.map (fun e => ⟨j,reindexCall g r j e⟩)) =
    reindexAnswers g r (sweep g s (calls.map (fun e => ⟨r.backward j,e⟩))) := by
  induction calls generalizing s with
  | nil => rfl
  | cons e tail ih =>
    simp only [List.map_cons,sweep,List.foldl_cons,update_reindex]
    exact ih _

private theorem nodes_sweep_reindex (g : Graph n) (r : NodeRenaming n) (s : State g) (js : List (Fin n)) :
    sweep (reindex g r) (reindexAnswers g r s) (RecursiveSymbolic.visitsByNode (reindex g r) js) =
    reindexAnswers g r (sweep g s (RecursiveSymbolic.visitsByNode g (js.map r.backward))) := by
  induction js generalizing s with
  | nil => rfl
  | cons j tail ih =>
    simp only [RecursiveSymbolic.visitsByNode,List.flatMap_cons,List.map_cons,sweep,List.foldl_append]
    have h := owner_sweep_reindex g r s j (g.calls (r.backward j))
    change List.foldl _ (List.foldl _ _ (((g.calls (r.backward j)).map (reindexCall g r j)).map _)) _ = _
    have merged (calls : List (Call g.scope (r.backward j))) :
        ((calls.map (reindexCall g r j)).map (fun e => (⟨j,e⟩ : Visit (reindex g r)))) =
          calls.map (fun e => ⟨j,reindexCall g r j e⟩) := by
      induction calls with
      | nil => rfl
      | cons c cs rec => exact congrArg (List.cons _) rec
    have head := (congrArg (sweep (reindex g r) (reindexAnswers g r s)) (merged _)).trans h
    exact (congrArg (fun state => sweep (reindex g r) state (RecursiveSymbolic.visitsByNode _ tail)) head).trans (ih _)

private theorem runs_reindex (g : Graph n) (r : NodeRenaming n) (seed : Diagnostics n)
    (nodes : Nat → List (Fin n)) (k : Nat) :
    runs (reindex g r) (fun i => seed (r.backward i)) (fun t => RecursiveSymbolic.visitsByNode _ (nodes t)) k =
    reindexAnswers g r (runs g seed (fun t => RecursiveSymbolic.visitsByNode g ((nodes t).map r.backward)) k) := by
  induction k with
  | zero => rfl
  | succ k ih => rw [runs,runs,ih,nodes_sweep_reindex]

theorem renamed_orders_agree (g : Graph n) (r : NodeRenaming n) (seed : Diagnostics n)
    (a : Nat → List (Visit g)) (b : Nat → List (Visit (reindex g r)))
    (ca : ∀ k, RecursiveSymbolic.Complete g (a k))
    (cb : ∀ k, RecursiveSymbolic.Complete (reindex g r) (b k))
    (i j : Nat) (hi : limit g seed ≤ i) (hj : limit (reindex g r) (fun x => seed (r.backward x)) ≤ j) :
    runs (reindex g r) (fun x => seed (r.backward x)) b j = reindexAnswers g r (runs g seed a i) := by
  let nodes := fun (_ : Nat) => List.finRange n
  let k := max i j
  have mapped (x : Fin n) : x ∈ (List.finRange n).map r.backward :=
    List.mem_map.mpr ⟨r.forward x,List.mem_finRange _,r.backward_forward x⟩
  have left := complete_orders_agree (reindex g r) (fun x => seed (r.backward x)) b
    (fun t => RecursiveSymbolic.visitsByNode _ (nodes t)) cb
    (fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange) j k hj (Nat.le_trans hj (Nat.le_max_right _ _))
  rw [left,runs_reindex]
  exact congrArg (reindexAnswers g r) (complete_orders_agree g seed _ a
    (fun _ => RecursiveSymbolic.complete_declarations _ _ mapped) ca k i (Nat.le_trans hi (Nat.le_max_left _ _)) hi)

end Xsh.Semantics.Effects.JointSolver
