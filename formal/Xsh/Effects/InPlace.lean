import Xsh.Effects.Solver

namespace Xsh.Semantics.Effects.Solver.InPlace

abbrev Visit (declarations : Nat) := Fin declarations × Edge declarations

def update (graph : Graph declarations) (state : SolverState declarations) (visit : Visit declarations) : SolverState declarations :=
  fun node fact => if node = visit.1 then state node fact || edgeContribution graph state visit.2 fact else state node fact

def sweep (graph : Graph declarations) (state : SolverState declarations) : List (Visit declarations) → SolverState declarations
  | [] => state
  | visit :: rest => sweep graph (update graph state visit) rest

def Complete (graph : Graph declarations) (visits : List (Visit declarations)) : Prop :=
  ∀ node edge, (node, edge) ∈ visits ↔ edge ∈ (graph.node node).edges

def visitsByNode (graph : Graph declarations) (nodes : List (Fin declarations)) : List (Visit declarations) :=
  nodes.flatMap fun node => (graph.node node).edges.map fun edge => (node,edge)

theorem complete_node_traversal (graph : Graph declarations) (nodes : List (Fin declarations))
    (covers : ∀ node, node ∈ nodes) : Complete graph (visitsByNode graph nodes) := by
  intro node edge
  constructor
  · intro present
    obtain ⟨j, _, hj⟩ := List.mem_flatMap.mp present
    obtain ⟨edge, he, same⟩ := List.mem_map.mp hj
    cases same
    exact he
  · intro member
    exact List.mem_flatMap.mpr ⟨node, covers node, List.mem_map.mpr ⟨edge, member, rfl⟩⟩

def runs (graph : Graph declarations) (order : Nat → List (Visit declarations)) : Nat → SolverState declarations
  | 0 => fun node => (graph.node node).direct
  | k + 1 => sweep graph (runs graph order k) (order k)

private theorem update_extends (graph : Graph declarations) (state : SolverState declarations) (visit : Visit declarations) :
    stateLe state (update graph state visit) := by
  intro node fact h
  by_cases same : node = visit.1
  · subst node; simp [update, h]
  · simpa [update, same] using h

private theorem sweep_extends (graph : Graph declarations) (visits : List (Visit declarations)) (state : SolverState declarations) :
    stateLe state (sweep graph state visits) := by
  induction visits generalizing state with
  | nil => exact stateLe_refl _
  | cons visit tail ih => exact stateLe_trans (update_extends graph state visit) (ih _)

private theorem sweep_includes (graph : Graph declarations) (state : SolverState declarations) (visits : List (Visit declarations))
    (node : Fin declarations) (edge : Edge declarations) (included : (node,edge) ∈ visits) :
    factLe (edgeContribution graph state edge) (sweep graph state visits node) := by
  induction visits generalizing state with
  | nil => simp at included
  | cons visit tail ih =>
    rcases List.mem_cons.mp included with same | later
    · subst visit
      intro fact h
      apply sweep_extends graph tail (update graph state (node,edge)) node fact
      simp [update,h]
    · intro fact h
      exact ih (update graph state visit) later fact (edgeContribution_mono graph edge (update_extends graph state visit) fact h)

private theorem sweep_below (graph : Graph declarations) (state : SolverState declarations) (visits : List (Visit declarations))
    (valid : ∀ visit ∈ visits, visit.2 ∈ (graph.node visit.1).edges) (h : stateLe state (solve graph)) :
    stateLe (sweep graph state visits) (solve graph) := by
  induction visits generalizing state with
  | nil => exact h
  | cons visit tail ih =>
    apply ih (update graph state visit) (fun w hw => valid w (List.mem_cons_of_mem _ hw))
    intro node fact present
    by_cases same : node = visit.1
    · subst node
      change (if visit.1 = visit.1 then _ else _) = true at present
      simp only [ite_true] at present
      rcases Bool.or_eq_true_iff.mp present with old | new
      · exact h _ _ old
      · rw [← solve_closed graph]
        apply Bool.or_eq_true_iff.mpr <| Or.inr ?_
        apply Bool.or_eq_true_iff.mpr <| Or.inr ?_
        exact List.any_eq_true.mpr ⟨visit.2, valid visit List.mem_cons_self,
          edgeContribution_mono graph visit.2 h fact new⟩
    · exact h node fact (by simpa [update,same] using present)

private theorem step_below_sweep (graph : Graph declarations) (state : SolverState declarations) (visits : List (Visit declarations))
    (all : Complete graph visits) (direct : stateLe (fun node => (graph.node node).direct) state) :
    stateLe (step graph state) (sweep graph state visits) := by
  intro node fact h
  rcases Bool.or_eq_true_iff.mp h with old | equation
  · exact sweep_extends graph visits state node fact old
  rcases Bool.or_eq_true_iff.mp equation with localFact | edges
  · exact sweep_extends graph visits state node fact (direct node fact localFact)
  obtain ⟨edge, member, contributes⟩ := List.any_eq_true.mp edges
  exact sweep_includes graph state visits node edge ((all node edge).mpr member) fact contributes

private theorem bounds (graph : Graph declarations) (order : Nat → List (Visit declarations))
    (all : ∀ k, Complete graph (order k)) (k : Nat) :
    stateLe (fun node => (graph.node node).direct) (runs graph order k) ∧
    stateLe (FiniteIteration.iterate (step graph) k (bottomState declarations)) (runs graph order k) ∧
    stateLe (runs graph order k) (solve graph) := by
  induction k with
  | zero =>
    refine ⟨stateLe_refl _, ?_, ?_⟩
    · intro node fact h
      contradiction
    · intro node fact h
      rw [← solve_closed graph]
      exact Bool.or_eq_true_iff.mpr (.inr (Bool.or_eq_true_iff.mpr (.inl h)))
  | succ k ih =>
    exact ⟨stateLe_trans ih.1 (sweep_extends graph _ _),
      stateLe_trans (step_mono graph ih.2.1) (step_below_sweep graph _ _ (all k) ih.1),
      sweep_below graph _ _ (fun visit hv => (all k visit.1 visit.2).mp hv) ih.2.2⟩

theorem complete_sweeps_solve (graph : Graph declarations) (order : Nat → List (Visit declarations))
    (all : ∀ k, Complete graph (order k)) :
    runs graph order (iterationLimit declarations) = solve graph ∧
    ∀ k, runs graph order (k + 1) = runs graph order k → runs graph order k = solve graph := by
  constructor
  · have h := bounds graph order all (iterationLimit declarations)
    funext node fact
    exact Bool.eq_iff_iff.mpr ⟨h.2.2 node fact, h.2.1 node fact⟩
  · intro k stable
    have h := bounds graph order all k
    have closed := step_below_sweep graph _ _ (all k) h.1
    change stateLe _ (runs graph order (k+1)) at closed
    rw [stable] at closed
    funext node fact
    exact Bool.eq_iff_iff.mpr ⟨h.2.2 node fact, solve_least_closed graph _ closed node fact⟩

theorem node_traversal_terminates (graph : Graph declarations) (nodes : Nat → List (Fin declarations))
    (covers : ∀ k node, node ∈ nodes k) :
    let schedule := fun k => visitsByNode graph (nodes k)
    runs graph schedule (iterationLimit declarations + 1) = runs graph schedule (iterationLimit declarations) ∧
    ∀ k, runs graph schedule (k + 1) = runs graph schedule k → runs graph schedule k = solve graph := by
  let schedule := fun k => visitsByNode graph (nodes k)
  have all (k) : Complete graph (schedule k) := complete_node_traversal graph _ (covers k)
  obtain ⟨atLimit, early⟩ := complete_sweeps_solve graph schedule all
  refine ⟨?_, early⟩
  have upper := (bounds graph schedule all (iterationLimit declarations + 1)).2.2
  rw [← atLimit] at upper
  have lower := sweep_extends graph (schedule (iterationLimit declarations)) (runs graph schedule (iterationLimit declarations))
  funext node fact
  exact Bool.eq_iff_iff.mpr ⟨upper node fact, lower node fact⟩

end Xsh.Semantics.Effects.Solver.InPlace
