import Xsh.Effects.JointReindex

namespace Xsh.Semantics.Effects.ModuleOrder

structure Module (Key : Type) (Summary : Key → Type) (key : Key) where
  imports : List Key
  check : ((dep : Key) → dep ∈ imports → Summary dep) → Summary key

abbrev Cache (Summary : Key → Type) := (key : Key) → Option (Summary key)

def Extends {Summary : Key → Type} (small large : Cache Summary) : Prop :=
  ∀ key value, small key = some value → large key = some value

variable {Key : Type} [DecidableEq Key] {Summary : Key → Type}
variable (modules : (key : Key) → Module Key Summary key)

def store (cache : Cache Summary) (key : Key) (value : Summary key) : Cache Summary :=
  fun query => if eq : key = query then some (eq ▸ value) else cache query

inductive Publishes : List Key → Cache Summary → Prop where
  | empty : Publishes [] (fun _ => none)
  | module {order cache} (earlier : Publishes order cache) (key : Key)
      (fresh : cache key = none)
      (dependencies : (dep : Key) → dep ∈ (modules key).imports → Summary dep)
      (available : ∀ dep h, cache dep = some (dependencies dep h)) :
      Publishes (key :: order) (store cache key ((modules key).check dependencies))

def Valid (cache : Cache Summary) : Prop :=
  ∀ key value, cache key = some value →
    ∃ dependencies : (dep : Key) → dep ∈ (modules key).imports → Summary dep,
      (∀ dep h, cache dep = some (dependencies dep h)) ∧ (modules key).check dependencies = value

private theorem extends_store {cache : Cache Summary} {key : Key} (fresh : cache key = none) (v : Summary key) :
    Extends cache (store cache key v) := by
  intro query value present
  by_cases eq : key = query
  · subst query; rw [fresh] at present; contradiction
  · simpa [store,eq] using present

theorem published_valid {order cache} (p : Publishes modules order cache) : Valid modules cache := by
  induction p with
  | empty => intro key value present; contradiction
  | module earlier key fresh deps available ih =>
    intro query value present
    by_cases eq : key = query
    · subst query
      exact ⟨deps,fun dep h => extends_store fresh _ dep _ (available dep h), by simpa [store] using present⟩
    · obtain ⟨inputs,found,result⟩ := ih query value (by simpa [store,eq] using present)
      exact ⟨inputs,fun dep h => extends_store fresh _ dep _ (found dep h),result⟩

theorem agrees_with_complete {order cache} (p : Publishes modules order cache) (other : Cache Summary)
    (valid : Valid modules other) (complete : ∀ key, ∃ value, other key = some value) :
    Extends cache other := by
  induction p with
  | empty => intro key value h; contradiction
  | module earlier key fresh deps available ih =>
    intro query value present
    by_cases eq : key = query
    · subst query
      obtain ⟨v,pv⟩ := complete key
      obtain ⟨inputs,found,result⟩ := valid key v pv
      have same : deps = inputs := by
        funext dep h
        exact Option.some.inj ((ih dep _ (available dep h)).symm.trans (found dep h))
      have actual : (modules key).check deps = value := by simpa [store] using present
      rw [same,result] at actual
      exact actual ▸ pv
    · exact ih query value (by simpa [store,eq] using present)

theorem complete_orders_agree {left right a b} (pa : Publishes modules left a) (pb : Publishes modules right b)
    (allA : ∀ key, ∃ v, a key = some v) (allB : ∀ key, ∃ v, b key = some v) : a = b := by
  funext key
  obtain ⟨v,av⟩ := allA key
  exact av.trans ((agrees_with_complete modules pa b (published_valid modules pb) allB key v av).symm)

def Module.reorder (m : Module Key Summary key) (imports : List Key) (order : imports.Perm m.imports) :
    Module Key Summary key where
  imports := imports
  check := fun input => m.check (fun dep h => input dep (order.mem_iff.mpr h))

theorem imports_reordered {order cache} (published : Publishes modules order cache)
    (imports : Key → List Key) (perm : ∀ key, (imports key).Perm (modules key).imports) :
    Publishes (fun key => (modules key).reorder (imports key) (perm key)) order cache := by
  induction published with
  | empty => exact .empty
  | module earlier key fresh inputs available ih =>
    let inputs' := fun dep (h : dep ∈ imports key) => inputs dep ((perm key).mem_iff.mp h)
    exact .module ih key fresh inputs' (fun dep h => available dep ((perm key).mem_iff.mp h))

theorem reordered_imports_and_publication_agree {left right a b} (imports : Key → List Key)
    (perm : ∀ key, (imports key).Perm (modules key).imports) (pa : Publishes modules left a)
    (pb : Publishes (fun key => (modules key).reorder (imports key) (perm key)) right b)
    (allA : ∀ key, ∃ value, a key = some value) (allB : ∀ key, ∃ value, b key = some value) : a = b :=
  complete_orders_agree _ (imports_reordered modules pa imports perm) pb allA allB

open RecursiveSymbolic (Graph Visit)
open JointSolver (Diagnostics State)

structure FileProblem (n : Nat) where
  graph : Graph n
  seed : Diagnostics n

def FileProblem.solve (p : FileProblem n) : State p.graph :=
  JointSolver.runs p.graph p.seed (fun _ => RecursiveSymbolic.visitsByNode p.graph (List.finRange n))
    (JointSolver.limit p.graph p.seed)

theorem FileProblem.solve_reindex (p : FileProblem n) (r : Solver.NodeRenaming n) :
    (FileProblem.mk (JointSolver.reindex p.graph r) (fun i => p.seed (r.backward i))).solve =
      JointSolver.reindexAnswers p.graph r p.solve := by
  apply JointSolver.renamed_orders_agree
  · exact fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange
  · exact fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange
  · exact Nat.le_refl _
  · exact Nat.le_refl _

def effectModule (key : Key) (imports : List Key)
    (file : ((dep : Key) → dep ∈ imports → Summary dep) → FileProblem n)
    (exports : (p : FileProblem n) → State p.graph → Summary key) : Module Key Summary key :=
  ⟨imports,fun inputs => let p := file inputs; exports p p.solve⟩

omit [DecidableEq Key] in
theorem reindexed_effect_module (key : Key) (imports : List Key)
    (file : ((dep : Key) → dep ∈ imports → Summary dep) → FileProblem n)
    (r : Solver.NodeRenaming n)
    (exports : (p : FileProblem n) → State p.graph → Summary key)
    (reorderedExports : (p : FileProblem n) → State p.graph → Summary key)
    (transport : ∀ (inputs : (dep : Key) → dep ∈ imports → Summary dep) (state : State (file inputs).graph),
      let p := file inputs
      reorderedExports ⟨JointSolver.reindex p.graph r,fun i => p.seed (r.backward i)⟩
        (JointSolver.reindexAnswers p.graph r state) = exports p state) :
    effectModule key imports (fun inputs => let p := file inputs;
      ⟨JointSolver.reindex p.graph r,fun i => p.seed (r.backward i)⟩) reorderedExports =
      effectModule key imports file exports := by
  unfold effectModule
  congr
  funext inputs
  exact (congrArg _ ((file inputs).solve_reindex r)).trans (transport inputs _)

end Xsh.Semantics.Effects.ModuleOrder
