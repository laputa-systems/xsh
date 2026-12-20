import Xsh.Core.EffectPredicates
import Xsh.Effects.ExpressionBridge
import Xsh.Effects.ModuleOrder

namespace Xsh.Semantics.Effects.Bounds

open Xsh.Syntax
open Xsh.Core (EffectExpression SymbolicContract EffectPredicate)

structure Context (parameters : Nat) where
  clause : Option (EffectExpression parameters)
  excluded : List Effect

def enter (ctx : Context n) (bounds : List Effect) : Option (Context n) :=
  if .error ∈ bounds then none else some {ctx with excluded := ctx.excluded ++ bounds}

def constraints (ctx : Context n) (subject : SymbolicContract n) : List (EffectPredicate n) :=
  (ctx.clause.toList.map fun allowed => .covered subject (.known allowed)) ++
    (ctx.excluded.map fun denied => .excluded subject (Xsh.Core.EffectSet.ofList [denied]))

def Safe (ctx : Context n) (required : EffectExpression n) (assignment : Fin n → FiniteEffectSet) : Prop :=
  ∀ effect, required.denote assignment effect →
    (∀ allowed ∈ ctx.clause, closure (allowed.denote assignment) effect) ∧ ¬ blockedBy ctx.excluded effect

private theorem prohibited_singleton (bound effect : Effect) (valid : bound ≠ .error) :
    (Xsh.Core.EffectSet.ofList [bound]).prohibited.denotation effect ↔ withoutBlocks bound effect := by
  rw [Xsh.Core.EffectSet.prohibited_iff]
  simp only [Xsh.Core.EffectSet.ofList_denotation,ofList,List.mem_singleton]
  cases bound <;> cases effect <;> simp_all [closure,ofList,ioComponent,withoutBlocks]

private theorem blocked_iff (bounds : List Effect) (effect : Effect) :
    blockedBy bounds effect ↔ ∃ bound ∈ bounds, withoutBlocks bound effect := by
  induction bounds with
  | nil => simp [blockedBy]
  | cons b bs ih => simp [blockedBy,ih]

theorem known_constraints (ctx : Context n) (subject : EffectExpression n) (valid : .error ∉ ctx.excluded) :
    (∀ p ∈ constraints ctx (.known subject), p.satisfaction = some true) ↔ ∀ assignment, Safe ctx subject assignment := by
  constructor
  · intro checked assignment effect needed
    constructor
    · intro allowed member
      have permit : (EffectPredicate.covered (.known subject) (.known allowed)).satisfaction = some true :=
        checked _ (List.mem_append_left _ (List.mem_map.mpr ⟨allowed,by simpa using member,rfl⟩))
      exact (EffectPredicate.covered_known _ _).mp permit assignment effect needed
    · rintro blocked
      obtain ⟨bound,inBounds,incompatible⟩ := (blocked_iff _ _).mp blocked
      have deny : (EffectPredicate.excluded (.known subject) (Xsh.Core.EffectSet.ofList [bound])).satisfaction = some true :=
        checked _ (List.mem_append_right _ (List.mem_map.mpr ⟨bound,inBounds,rfl⟩))
      have legal : bound ≠ .error := fun eq => valid (eq ▸ inBounds)
      exact (EffectPredicate.excluded_known _ _).mp deny assignment effect needed ((prohibited_singleton _ _ legal).mpr incompatible)
  · intro safe p member
    rcases List.mem_append.mp member with pos | neg
    · obtain ⟨allowed,within,hp⟩ := List.mem_map.mp pos
      subst p
      exact (EffectPredicate.covered_known _ _).mpr (fun a e needed => (safe a e needed).1 _ (by simpa using within))
    · obtain ⟨bound,inBounds,rfl⟩ := List.mem_map.mp neg
      have legal : bound ≠ .error := fun eq => valid (eq ▸ inBounds)
      apply (EffectPredicate.excluded_known _ _).mpr
      intro assignment effect needed forbidden
      exact (safe assignment effect needed).2 ((blocked_iff _ _).mpr ⟨bound,inBounds,(prohibited_singleton _ _ legal).mp forbidden⟩)

theorem unknown_constraints (ctx : Context n) :
    (∀ p ∈ constraints ctx .unknown, p.satisfaction = some true) ↔ ctx.clause = none ∧ ctx.excluded = [] := by
  cases ctx with
  | mk clause bounds =>
    cases clause <;> cases bounds <;> simp [constraints,EffectPredicate.satisfaction]

theorem nested_scope (ctx : Context n) (bounds : List Effect) (child : Context n) (entered : enter ctx bounds = some child)
    (subject : EffectExpression n) (assignment : Fin n → FiniteEffectSet) :
    child.clause = ctx.clause ∧ (Safe child subject assignment ↔ Safe ctx subject assignment ∧
      ∀ effect, subject.denote assignment effect → ¬ blockedBy bounds effect) := by
  unfold enter at entered
  split at entered
  · contradiction
  · cases entered
    refine ⟨rfl,?_⟩
    simp only [Safe,blocked_iff,List.mem_append]
    grind

def subject : Xsh.Core.EffectBound n → SymbolicContract n
  | .known expression => .known expression
  | .unknown | .unrestricted => .unknown

def Permitted (ctx : Context n) (callee : Xsh.Core.EffectBound n) (assignment : Fin n → FiniteEffectSet) : Prop :=
  clauseCallPermitted (ctx.clause.map (·.denote assignment)) (callee.interpret assignment) ∧
    withoutCallPermitted ctx.excluded (callee.interpret assignment)

private theorem blocked_lattice (bounds : List Effect) (effect : Effect) :
    blockedBy bounds effect ↔ excludedRequirement bounds effect := by
  rw [blocked_iff]
  unfold excludedRequirement
  have same (a b : Effect) : withoutBlocks a b ↔ effectExclusionBlocks a b := by
    cases a <;> cases b <;> simp [withoutBlocks,effectExclusionBlocks,ioComponent]
  simp only [same]

private theorem without_known (bounds : List Effect) (required : FiniteEffectSet) :
    withoutCallPermitted bounds (.checked required) ↔ ∀ effect, required effect → ¬ blockedBy bounds effect := by
  cases bounds with
  | nil => simp [withoutCallPermitted,blockedBy]
  | cons b bs => simp [withoutCallPermitted,blocked_lattice]

private theorem permitted_known (ctx : Context n) (d : EffectExpression n) (a : Fin n → FiniteEffectSet) :
    Permitted ctx (.known d) a ↔ Safe ctx d a := by
  cases ctx with
  | mk clause bounds =>
    cases clause <;> simp [Permitted,Xsh.Core.EffectBound.interpret,clauseCallPermitted,restrictedCallPermitted,
      without_known,Safe,le] <;> grind

theorem bounds_contract (ctx : Context n) (valid : .error ∉ ctx.excluded) (callee : Xsh.Core.EffectBound n) :
    (∀ p ∈ constraints ctx (subject callee), p.satisfaction = some true) ↔ ∀ a, Permitted ctx callee a := by
  cases callee with
  | known d => simpa only [subject,permitted_known] using known_constraints ctx d valid
  | unrestricted | unknown =>
    rw [show subject _ = .unknown by rfl,unknown_constraints]
    cases ctx with
    | mk clause excluded =>
      cases clause <;> cases excluded <;>
        simp [Permitted,Xsh.Core.EffectBound.interpret,clauseCallPermitted,restrictedCallPermitted,withoutCallPermitted]

def specialize (ctx : Context n) (replacements : Fin n → EffectExpression m) : Context m :=
  ⟨ctx.clause.map (·.substitute replacements),ctx.excluded⟩

theorem specialization (ctx : Context n) (callee : Xsh.Core.EffectBound n)
    (replacements : Fin n → EffectExpression m) (a : Fin m → FiniteEffectSet) :
    Permitted (specialize ctx replacements) (callee.substitute (fun i => .known (replacements i))) a ↔
      Permitted ctx callee (fun i => (replacements i).denote a) := by
  unfold Permitted specialize
  rw [Xsh.Core.EffectBound.interpret_known_substitution]
  have same (e : EffectExpression n) : (e.substitute replacements).denote a =
      e.denote (fun i => (replacements i).denote a) := by
    funext eff
    exact propext (EffectExpression.substitution_semantics _ _ _ _)
  cases ctx.clause <;> simp [same]

def check (ctx : Context n) (callee : Xsh.Core.EffectBound n) : Bool :=
  (constraints ctx (subject callee)).all (fun p => p.satisfaction == some true)

theorem check_iff (ctx : Context n) (valid : .error ∉ ctx.excluded) (callee : Xsh.Core.EffectBound n) :
    check ctx callee = true ↔ ∀ a, Permitted ctx callee a := by
  simpa [check,List.all_eq_true] using bounds_contract ctx valid callee

theorem specialized_check (ctx : Context n) (valid : .error ∉ ctx.excluded) (callee : Xsh.Core.EffectBound n)
    (replacements : Fin n → EffectExpression m) :
    check (specialize ctx replacements) (callee.substitute (fun i => .known (replacements i))) = true ↔
      ∀ (assignment : Fin m → FiniteEffectSet), Permitted ctx callee (fun i => (replacements i).denote assignment) := by
  rw [check_iff (specialize ctx replacements) valid]
  simp only [specialization]

theorem unknown_after_substitution (ctx : Context m) (required : EffectExpression n)
    (args : Fin n → SymbolicContract m) (active : ∃ i, required.coefficients.get i ≠ Xsh.Core.EffectSet.empty ∧ args i = .unknown) :
    check ctx ((Xsh.Core.EffectBound.known required).substitute args) = true ↔ ctx.clause = none ∧ ctx.excluded = [] := by
  rw [(Xsh.Core.EffectBound.substitution_unknown_iff _ _).mpr active]
  simpa [check,subject,List.all_eq_true] using unknown_constraints ctx

theorem enter_valid (ctx : Context n) (bounds : List Effect) (valid : .error ∉ ctx.excluded) :
    (enter ctx bounds = none ↔ .error ∈ bounds) ∧
    ∀ child, enter ctx bounds = some child → .error ∉ child.excluded := by
  by_cases invalid : .error ∈ bounds <;> simp [enter,invalid,valid]

private def noFiles : Context 1 := ⟨none,[.fs]⟩
private def generic : Xsh.Core.EffectBound 1 := .known (.parameter 0)
private def replacement (effects : List Effect) (_ : Fin 1) : SymbolicContract 0 :=
  .finite (Xsh.Core.EffectSet.ofList effects)

example :
    ((constraints noFiles (subject generic)).map EffectPredicate.satisfaction) = [none] ∧
    check (⟨none,[.fs]⟩ : Context 0) (generic.substitute (replacement [.time])) = true ∧
    check (⟨none,[.fs]⟩ : Context 0) (generic.substitute (replacement [.io])) = false ∧
    check (⟨none,[.io]⟩ : Context 0) (generic.substitute (replacement [.fs])) = true ∧
    check (⟨none,[.fs]⟩ : Context 0) (generic.substitute (fun _ => .unknown)) = false := by decide +kernel

open RecursiveSymbolic (Graph Call)
open JointSolver (State)
open Xsh.Core (EffectBound)

def bodyBound {g : Graph n} (s : State g) (i : Fin n) : EffectBound (g.scope i) :=
  if (s.reasons i).isSome then .unknown else .known (s.known i)

def siteBound (g : Graph n) (s : State g) (edge : Call g.scope i) : EffectBound (g.scope i) :=
  if (JointSolver.reason g s edge).isSome then .unknown else .known (RecursiveSymbolic.contribution g s.known edge)

def declaredCall (g : Graph n) (owner : Fin n) (promise : Xsh.Core.EffectSet) (capture : Bool) : Call g.scope owner :=
  ⟨.declared promise,Fin.elim0,capture⟩

theorem declared_call_reads_promise (g : Graph n) (s : State g) (owner : Fin n) (promise : Xsh.Core.EffectSet)
    (capture : Bool) : siteBound g s (declaredCall g owner promise capture) =
      .known (.finite (if capture then promise.without (Xsh.Core.EffectSet.ofList [.error]) else promise)) := by
  cases capture <;> simp [siteBound,declaredCall,JointSolver.reason,JointSolver.readReason,JointSolver.localName,
    RecursiveSymbolic.contribution,RecursiveSymbolic.Callee.expression,Specialization.acrossCall,
    Specialization.applyArguments,Specialization.specializesUnknown,RecursiveSymbolic.Callee.parameters,
    EffectExpression.substitute,EffectExpression.substituteTerms,EffectExpression.finite,
    EffectExpression.masked,Solver.DiagnosticChain.choose]
  apply Xsh.Core.EffectSet.ext_contains
  intro effect
  simp

def acceptsDeclaration (file : ModuleOrder.FileProblem n) (i : Fin n) (promise : Xsh.Core.EffectSet) : Bool :=
  check ⟨some (.finite promise),[]⟩ (bodyBound file.solve i)

theorem accepts_declaration_iff (file : ModuleOrder.FileProblem n) (i : Fin n) (promise : Xsh.Core.EffectSet) :
    acceptsDeclaration file i promise = true ↔ file.solve.reasons i = none ∧
      ∀ assignment, le ((file.solve.known i).denote assignment) (closure promise.denotation) := by
  unfold acceptsDeclaration
  rw [check_iff _ (by simp)]
  cases reason : file.solve.reasons i with
  | some diag => simp [Permitted,bodyBound,reason,Xsh.Core.EffectBound.interpret,clauseCallPermitted,restrictedCallPermitted]
  | none =>
    simp [Permitted,bodyBound,reason,Xsh.Core.EffectBound.interpret,clauseCallPermitted,restrictedCallPermitted,
      withoutCallPermitted,le,closure,EffectExpression.denote_finite]

private theorem edge_in_body (file : ModuleOrder.FileProblem n) (owner : Fin n) (edge : Call file.graph.scope owner)
    (member : edge ∈ file.graph.calls owner) :
    RecursiveSymbolic.LeExpr (RecursiveSymbolic.contribution file.graph file.solve.known edge) (file.solve.known owner) ∧
    Solver.DiagnosticChain.NoWorse (file.solve.reasons owner) (JointSolver.reason file.graph file.solve edge) := by
  let visits := fun (_ : Nat) => RecursiveSymbolic.visitsByNode file.graph (List.finRange n)
  have well := (JointSolver.inferred_summary_contract file.graph file.seed visits
    (fun _ => RecursiveSymbolic.complete_declarations _ _ List.mem_finRange)).1
  have fixed := ((JointSolver.closed_iff_respects _ _ _).mpr well).2 ⟨owner,edge⟩ member
  change JointSolver.update file.graph file.solve ⟨owner,edge⟩ = file.solve at fixed
  have known := congrFun (congrArg State.known fixed) owner
  have reason := congrFun (congrArg State.reasons fixed) owner
  simp [JointSolver.update,RecursiveSymbolic.update] at known reason
  constructor
  · intro position effect present
    have includes := (RecursiveSymbolic.union_slot (file.solve.known owner) _ position effect).mpr (Or.inr present)
    rwa [known] at includes
  · have includes := (Solver.DiagnosticChain.choice_bounds (file.solve.reasons owner) (JointSolver.reason file.graph file.solve edge)).2
    rwa [reason] at includes

theorem declared_aggregate_covers_calls (file : ModuleOrder.FileProblem n) (owner : Fin n) (promise : Xsh.Core.EffectSet)
    (accepted : acceptsDeclaration file owner promise = true) (edge : Call file.graph.scope owner)
    (member : edge ∈ file.graph.calls owner) :
    JointSolver.reason file.graph file.solve edge = none ∧ ∀ assignment,
      le ((RecursiveSymbolic.contribution file.graph file.solve.known edge).denote assignment) (closure promise.denotation) := by
  obtain ⟨resolved,covered⟩ := (accepts_declaration_iff file owner promise).mp accepted
  obtain ⟨known,reason⟩ := edge_in_body file owner edge member
  constructor
  · rw [resolved] at reason
    cases h : JointSolver.reason file.graph file.solve edge <;> simp_all [Solver.DiagnosticChain.NoWorse]
  · intro assignment effect present
    apply covered assignment effect
    rcases present with direct | ⟨parameter,mask,actual⟩
    · exact Or.inl (known none effect direct)
    · exact Or.inr ⟨parameter,known (some parameter) effect mask,actual⟩

def scopePath (ctx : Context n) : List (List Effect) → Option (Context n)
  | [] => some ctx
  | next :: rest => (enter ctx next).bind (fun inner => scopePath inner rest)

theorem scope_path_exact (ctx : Context n) (path : List (List Effect)) :
    scopePath ctx path = if .error ∈ path.flatten then none else some ⟨ctx.clause,ctx.excluded ++ path.flatten⟩ := by
  induction path generalizing ctx with
  | nil => simp [scopePath]
  | cons head tail ih =>
    by_cases bad : .error ∈ head <;> simp [scopePath,enter,bad,ih,List.append_assoc]

def scopedCheck (ctx : Context n) (path : List (List Effect)) (callee : EffectBound n) : Bool :=
  ((scopePath ctx path).map (fun atSite => check atSite callee)).getD false

theorem lexical_bounds_contract (ctx : Context n) (valid : .error ∉ ctx.excluded)
    (path : List (List Effect)) (callee : EffectBound n) :
    scopedCheck ctx path callee = true ↔ .error ∉ path.flatten ∧
      ∀ assignment, clauseCallPermitted (ctx.clause.map (·.denote assignment)) (callee.interpret assignment) ∧
        withoutCallPermitted (ctx.excluded ++ path.flatten) (callee.interpret assignment) := by
  rw [scopedCheck,scope_path_exact]
  by_cases invalid : .error ∈ path.flatten
  · simp [invalid]
  · have allValid : .error ∉ ctx.excluded ++ path.flatten := by simp [valid,invalid]
    simpa [invalid,Permitted] using check_iff (⟨ctx.clause,ctx.excluded ++ path.flatten⟩ : Context n) allValid callee

theorem scope_path_append (ctx : Context n) (outer inner : List (List Effect)) (prefixCtx : Context n)
    (entered : scopePath ctx outer = some prefixCtx) :
    scopePath ctx (outer ++ inner) = scopePath prefixCtx inner := by
  induction outer generalizing ctx with
  | nil => simp [scopePath] at entered; subst prefixCtx; rfl
  | cons head tail ih =>
    simp only [List.cons_append,scopePath] at entered ⊢
    cases h : enter ctx head <;> simp [h] at entered ⊢
    exact ih _ entered

inductive Declaration where
  | inferred
  | declared (promise : Xsh.Core.EffectSet)
  | unrestricted

def effective {g : Graph n} (s : State g) (owner : Fin n) : Declaration → EffectBound (g.scope owner)
  | .inferred => bodyBound s owner
  | .declared promise => .known (.finite promise)
  | .unrestricted => .unrestricted

def admissibleDeclaration (file : ModuleOrder.FileProblem n) (owner : Fin n) : Declaration → Bool
  | .declared promise => acceptsDeclaration file owner promise
  | .inferred | .unrestricted => true

/-- The retry form itself adds Time exactly when it has a written delay.
    Effects of evaluating the delays and the attempt body are separate. -/
def retryDelayRequirement (delayCount : Nat) : EffectBound n :=
  .known (.finite (Xsh.Core.EffectSet.ofList (if delayCount == 0 then [] else [.time])))

end Xsh.Semantics.Effects.Bounds

namespace Xsh.Effects.Bounds

open Xsh.Syntax (Effect)
open Xsh.Core (EffectBound)
open Xsh.Semantics.Effects
open Xsh.Semantics.Effects.Bounds

theorem checked_declaration_and_region_bounds (ctx : Context p) (valid : .error ∉ ctx.excluded)
    (regions : List (List Effect)) (callee : EffectBound p)
    (file : ModuleOrder.FileProblem n) (owner : Fin n) (promise : Xsh.Core.EffectSet) :
    (scopedCheck ctx regions callee = true ↔ .error ∉ regions.flatten ∧
      ∀ a, clauseCallPermitted (ctx.clause.map (·.denote a)) (callee.interpret a) ∧
        withoutCallPermitted (ctx.excluded ++ regions.flatten) (callee.interpret a)) ∧
    (admissibleDeclaration file owner (.declared promise) = true ↔ file.solve.reasons owner = none ∧
      ∀ a, le ((file.solve.known owner).denote a) (closure promise.denotation)) ∧
    (admissibleDeclaration file owner (.declared promise) = true →
      ∀ e ∈ file.graph.calls owner, JointSolver.reason file.graph file.solve e = none ∧
        ∀ a, le ((RecursiveSymbolic.contribution file.graph file.solve.known e).denote a) (closure promise.denotation)) ∧
    effective file.solve owner (.inferred) = bodyBound file.solve owner ∧
    effective file.solve owner .unrestricted = .unrestricted ∧
    effective file.solve owner (.declared promise) = .known (.finite promise) ∧
    (∀ caller capture, siteBound file.graph file.solve (declaredCall file.graph caller promise capture) =
      .known (.finite (if capture then promise.without (Xsh.Core.EffectSet.ofList [.error]) else promise))) :=
  ⟨lexical_bounds_contract ctx valid regions callee,accepts_declaration_iff file owner promise,
    declared_aggregate_covers_calls file owner promise,rfl,rfl,rfl,fun caller capture =>
      declared_call_reads_promise file.graph file.solve caller promise capture⟩

end Xsh.Effects.Bounds
