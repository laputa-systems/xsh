import Xsh.Effects.Bounds

namespace Xsh.Semantics.Effects.CaptureRoutes

open Xsh.Syntax (Effect)
open RecursiveSymbolic (Graph Callee Call Visit)
open Specialization (slot)
open JointSolver (Diagnostics State)

inductive Supplies (g : Graph n) :
    (t : Callee n) → Option (Fin (t.parameters g.scope)) → Effect → Prop where
  | direct : (slot (g.direct i) pos).contains ef = true → Supplies g (.local i) pos ef
  | imported (summary : Specialization.Summary p) :
      (slot summary.known pos).contains ef = true → Supplies g (.external p summary) pos ef
  | declared : effects.contains ef = true → Supplies g (.declared effects) none ef
  | propagated (e : Call g.scope i) : e ∈ g.calls i → (e.capturesError = false ∨ ef ≠ .error) →
      Supplies g e.target none ef → Supplies g (.local i) none ef
  | substituted (e : Call g.scope i) {j : Fin (e.target.parameters g.scope)} {actual : Xsh.Core.EffectExpression (g.scope i)} : e ∈ g.calls i → (e.capturesError = false ∨ ef ≠ .error) →
      e.argument j = .known actual → Supplies g e.target (some j) ef →
      (slot actual pos).contains ef = true → Supplies g (.local i) pos ef

private def Realizes (g : Graph n) (s : State g) :=
  ∀ i pos ef, (slot (s.known i) pos).contains ef = true → Supplies g (.local i) pos ef

private theorem target_supplies (g : Graph n) (s : State g) (ok : Realizes g s)
    (t : Callee n) (pos : Option (Fin (t.parameters g.scope))) (ef : Effect)
    (member : (slot (t.expression _ s.known) pos).contains ef = true) : Supplies g t pos ef := by
  cases t with
  | «local» i => exact ok _ _ _ member
  | external p summary => exact .imported summary member
  | declared effects =>
    cases pos with
    | none => exact .declared member
    | some j => exact j.elim0

private theorem update_realizes (g : Graph n) (s : State g) (ok : Realizes g s) (v : Visit g)
    (member : v.2 ∈ g.calls v.1) : Realizes g (JointSolver.update g s v) := by
  intro i pos ef atSite
  by_cases same : v.1 = i
  · subst i
    change (slot (RecursiveSymbolic.update g s.known v v.1) pos).contains ef = true at atSite
    simp [RecursiveSymbolic.update,RecursiveSymbolic.union_slot] at atSite
    rcases atSite with old | fresh
    · exact ok _ _ _ old
    obtain ⟨visible,origin⟩ := (RecursiveSymbolic.transfer_slots g s.known v.2 pos ef).mp fresh
    rcases origin with ⟨rfl,direct⟩ | ⟨j,actual,arg,mask,value⟩
    · exact .propagated v.2 member visible (target_supplies g s ok v.2.target none ef direct)
    · exact .substituted v.2 member visible arg (target_supplies g s ok v.2.target (some j) ef mask) value
  · exact ok _ _ _ (by simpa [JointSolver.update,RecursiveSymbolic.update,same] using atSite)

private theorem routes_realized (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) (k : Nat) :
    Realizes g (JointSolver.runs g seed order k) := by
  induction k with
  | zero => exact fun _ _ _ h => .direct h
  | succ k ih =>
    have fold (vs : List (Visit g)) (valid : ∀ v ∈ vs, v.2 ∈ g.calls v.1) (s : State g)
        (ok : Realizes g s) : Realizes g (JointSolver.sweep g s vs) := by
      induction vs generalizing s with
      | nil => exact ok
      | cons v rest next =>
        exact next (fun w hw => valid w (List.mem_cons_of_mem _ hw)) _ (update_realizes g s ok v (valid v List.mem_cons_self))
    exact fold _ (fun v hv => (all k _ _).mp hv) _ ih

private theorem supplied_member (g : Graph n) (seed : Diagnostics n) (answer : State g)
    (ok : JointSolver.Respects g seed answer) (t : Callee n) (pos : Option (Fin (t.parameters g.scope))) (ef : Effect)
    (route : Supplies g t pos ef) : (slot (t.expression _ answer.known) pos).contains ef = true := by
  induction route with
  | direct h => exact ok.1.1 _ _ _ h
  | imported _ h => exact h
  | declared h => exact h
  | propagated e member visible _ ih => exact (ok.2 _ e member).1 _ _ visible (.inl ⟨rfl,ih⟩)
  | substituted e member visible arg _ value ih => exact (ok.2 _ e member).1 _ _ visible (.inr ⟨_,_,arg,ih,value⟩)

theorem solved_slot_iff_supplied (g : Graph n) (seed : Diagnostics n) (order : Nat → List (Visit g))
    (all : ∀ k, RecursiveSymbolic.Complete g (order k)) (t : Callee n)
    (pos : Option (Fin (t.parameters g.scope))) (ef : Effect) :
    let answer := JointSolver.runs g seed order (JointSolver.limit g seed)
    (slot (t.expression _ answer.known) pos).contains ef = true ↔ Supplies g t pos ef :=
  ⟨target_supplies g _ (routes_realized g seed order all _) t pos ef,
    supplied_member g seed _ (JointSolver.inferred_summary_contract g seed order all).1 t pos ef⟩

def withCaptures (g : Graph n) (direct : RecursiveSymbolic.State g.scope) (capture : (i : Fin n) → Call g.scope i → Bool) : Graph n :=
  {g with direct, calls := fun i => (g.calls i).map (fun e => {e with capturesError := capture i e})}

private theorem transfer_routes (g : Graph n) (direct : RecursiveSymbolic.State g.scope) (capture : (i : Fin n) → Call g.scope i → Bool)
    (ef : Effect) (seedLe : ∀ i pos, (slot (g.direct i) pos).contains ef = true → (slot (direct i) pos).contains ef = true)
    (preserve : ∀ i (e : Call g.scope i), e ∈ g.calls i →
      (e.capturesError = false ∨ ef ≠ .error) → (capture i e = false ∨ ef ≠ .error)) :
    ∀ t pos, Supplies g t pos ef → Supplies (withCaptures g direct capture) t pos ef := by
  intro t pos route
  induction route with
  | direct h => exact .direct (seedLe _ _ h)
  | imported val h => exact .imported val h
  | declared h => exact .declared h
  | propagated e mem visible _ ih =>
    exact .propagated {e with capturesError := capture _ e} (List.mem_map.mpr ⟨e,mem,rfl⟩) (preserve _ e mem visible) (ih seedLe preserve)
  | substituted e mem visible arg _ value ih =>
    exact .substituted {e with capturesError := capture _ e} (List.mem_map.mpr ⟨e,mem,rfl⟩) (preserve _ e mem visible) arg (ih seedLe preserve) value

private theorem recover_routes (g : Graph n) (direct : RecursiveSymbolic.State g.scope) (capture : (i : Fin n) → Call g.scope i → Bool)
    (ef : Effect) (seedLe : ∀ i pos, (slot (direct i) pos).contains ef = true → (slot (g.direct i) pos).contains ef = true)
    (preserve : ∀ i (e : Call g.scope i), e ∈ g.calls i →
      (capture i e = false ∨ ef ≠ .error) → (e.capturesError = false ∨ ef ≠ .error)) :
    ∀ t pos, Supplies (withCaptures g direct capture) t pos ef → Supplies g t pos ef := by
  intro t pos route
  induction route with
  | direct h => exact .direct (seedLe _ _ h)
  | imported val h => exact .imported val h
  | declared h => exact .declared h
  | propagated e mem visible _ ih =>
    obtain ⟨original,member,rfl⟩ := List.mem_map.mp mem
    exact .propagated original member (preserve _ original member visible) (ih seedLe preserve)
  | substituted e mem visible arg _ value ih =>
    obtain ⟨original,member,rfl⟩ := List.mem_map.mp mem
    exact .substituted original member (preserve _ original member visible) arg (ih seedLe preserve) value

theorem host_requirements_ignore_capture (g : Graph n) (direct : RecursiveSymbolic.State g.scope) (capture : (i : Fin n) → Call g.scope i → Bool)
    (ef : Effect) (host : ef ≠ .error) (seeds : ∀ i pos, (slot (direct i) pos).contains ef = (slot (g.direct i) pos).contains ef)
    (t : Callee n) (pos : Option (Fin (t.parameters g.scope))) :
    Supplies (withCaptures g direct capture) t pos ef ↔ Supplies g t pos ef :=
  ⟨recover_routes g direct capture ef (fun i pos => (seeds i pos) ▸ id) (fun _ _ _ _ => .inr host) t pos,
   transfer_routes g direct capture ef (fun i pos => (seeds i pos) ▸ id) (fun _ _ _ _ => .inr host) t pos⟩

open ModuleOrder (FileProblem)

def retag (file : FileProblem n) (direct : RecursiveSymbolic.State file.graph.scope) (capture : (i : Fin n) → Call file.graph.scope i → Bool) : FileProblem n :=
  ⟨withCaptures file.graph direct capture,file.seed⟩

theorem file_slot (file : FileProblem n) (t : Callee n)
    (pos : Option (Fin (t.parameters file.graph.scope))) (ef : Effect) :
    (slot (t.expression _ file.solve.known) pos).contains ef = true ↔ Supplies file.graph t pos ef :=
  solved_slot_iff_supplied _ _ _ (fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange) _ _ _

theorem host_bit_preserved (file : FileProblem n) (direct : RecursiveSymbolic.State file.graph.scope) (capture : (i : Fin n) → Call file.graph.scope i → Bool)
    (i : Fin n) (pos : Option (Fin (file.graph.scope i))) (ef : Effect) (host : ef ≠ .error)
    (seeds : ∀ i pos, (slot (direct i) pos).contains ef = (slot (file.graph.direct i) pos).contains ef) :
    (slot ((retag file direct capture).solve.known i) pos).contains ef =
      (slot (file.solve.known i) pos).contains ef := by
  apply Bool.eq_iff_iff.mpr
  exact (file_slot (retag file direct capture) (.local i) pos ef).trans
    ((host_requirements_ignore_capture file.graph direct capture ef host seeds _ _).trans (file_slot file (.local i) pos ef).symm)

theorem locally_captured_error (file : FileProblem n) (i : Fin n) (pos : Option (Fin (file.graph.scope i)))
    (allCaptured : ∀ e ∈ file.graph.calls i, e.capturesError = true) :
    (slot (file.solve.known i) pos).contains .error = (slot (file.graph.direct i) pos).contains .error := by
  apply Bool.eq_iff_iff.mpr
  rw [show (slot (file.solve.known i) pos).contains .error = true ↔ Supplies file.graph (.local i) pos .error from file_slot file (.local i) pos .error]
  refine ⟨?_,fun h => .direct h⟩
  intro path
  cases path with
  | direct h => exact h
  | propagated e member visible _ => simp [allCaptured e member] at visible
  | substituted e member visible _ _ _ => simp [allCaptured e member] at visible

theorem captured_call (g : Graph n) (s : State g) (e : Call g.scope i) :
    JointSolver.reason g s {e with capturesError := true} = JointSolver.reason g s {e with capturesError := false} ∧
    ∀ pos ef, (slot (RecursiveSymbolic.contribution g s.known {e with capturesError := true}) pos).contains ef = true ↔
      ef ≠ .error ∧ (slot (RecursiveSymbolic.contribution g s.known {e with capturesError := false}) pos).contains ef = true := by
  refine ⟨rfl,?_⟩
  intro pos ef
  simp only [RecursiveSymbolic.transfer_slots,Bool.true_eq_false, false_or, true_or, true_and]

end Xsh.Semantics.Effects.CaptureRoutes
