import Xsh.Core.SymbolicEffects
import Xsh.Effects.DiagnosticChain

namespace Xsh.Semantics.Effects.Specialization

open Xsh.Syntax
open Xsh.Core (EffectExpression SymbolicContract)
open Solver.DiagnosticChain (Chain)

structure Summary (parameters : Nat) where
  known : EffectExpression parameters
  diagnostic : Option Chain

def knownArgument : SymbolicContract p → EffectExpression p
  | .unknown => .finite Xsh.Core.EffectSet.empty
  | .known expression => expression

def opaqueArgument (argument : SymbolicContract p) : Bool :=
  match argument with
  | .unknown => true
  | .known _ => false

def specializesUnknown (expression : EffectExpression p) (argument : Fin p → SymbolicContract q) : Bool :=
  (List.finRange p).any fun i => expression.coefficients.get i != Xsh.Core.EffectSet.empty && opaqueArgument (argument i)

def applyArguments (source : Summary p) (argument : Fin p → SymbolicContract q) (owner : String) : Summary q :=
  ⟨source.known.substitute (fun i => knownArgument (argument i)),
   Solver.DiagnosticChain.choose source.diagnostic
     (if specializesUnknown source.known argument then some ⟨owner, []⟩ else none)⟩

def slot (expression : EffectExpression p) : Option (Fin p) → Xsh.Core.EffectSet
  | none => expression.direct
  | some i => expression.coefficients.get i

private theorem slot_union (left right : EffectExpression p) (position : Option (Fin p)) (effect : Effect) :
    (slot (left.union right) position).contains effect =
      ((slot left position).contains effect || (slot right position).contains effect) := by
  cases position <;> simp [slot,EffectExpression.union,Vector.get,Fin.cast]

private theorem slot_masked (expression : EffectExpression p) (mask : Xsh.Core.EffectSet)
    (position : Option (Fin p)) (effect : Effect) :
    (slot (expression.masked mask) position).contains effect =
      ((slot expression position).contains effect && mask.contains effect) := by
  cases position <;> simp [slot,EffectExpression.masked,Vector.get,Fin.cast]

private theorem finite_slot (base : Xsh.Core.EffectSet) (position : Option (Fin p)) (effect : Effect) :
    (slot (EffectExpression.finite base) position).contains effect = (position.isNone && base.contains effect) := by
  cases position <;> simp [slot,EffectExpression.finite,Vector.get,Fin.cast]

private theorem substitution_slots (expression : EffectExpression p) (values : Fin p → EffectExpression q)
    (indices : List (Fin p)) (position : Option (Fin q)) (effect : Effect) :
    (slot (expression.substituteTerms values indices) position).contains effect = true ↔
      (position = none ∧ expression.direct.contains effect = true) ∨
      ∃ i ∈ indices, (expression.coefficients.get i).contains effect = true ∧
        (slot (values i) position).contains effect = true := by
  induction indices with
  | nil => simp [EffectExpression.substituteTerms,finite_slot]
  | cons i rest ih =>
    simp only [EffectExpression.substituteTerms,List.foldr_cons,slot_union,slot_masked,Bool.or_eq_true,
      Bool.and_eq_true]
    rw [← EffectExpression.substituteTerms,ih]
    simp only [List.mem_cons,exists_eq_or_imp]
    grind

theorem known_slot_origin (source : Summary p) (argument : Fin p → SymbolicContract q) (owner : String)
    (position : Option (Fin q)) (effect : Effect) :
    (slot (applyArguments source argument owner).known position).contains effect = true ↔
      (position = none ∧ source.known.direct.contains effect = true) ∨
      ∃ i value, argument i = .known value ∧ (source.known.coefficients.get i).contains effect = true ∧
        (slot value position).contains effect = true := by
  rw [applyArguments,EffectExpression.substitute,substitution_slots]
  simp only [List.mem_finRange,true_and]
  apply or_congr_right
  constructor
  · rintro ⟨i, coefficient, actual⟩
    cases h : argument i with
    | unknown => simp [h,knownArgument,finite_slot] at actual
    | known value => exact ⟨i,value,h,coefficient,by simpa [h,knownArgument] using actual⟩
  · rintro ⟨i,value,h,coefficient,actual⟩
    exact ⟨i,coefficient,by simpa [h,knownArgument] using actual⟩

def addArgument (expression : EffectExpression p) (argument : Fin p → SymbolicContract q) (owner : String)
    (current : Summary q) (i : Fin p) : Summary q :=
  let mask := expression.coefficients.get i
  if mask = Xsh.Core.EffectSet.empty then current else
    match argument i with
    | .unknown => {current with diagnostic := Solver.DiagnosticChain.choose current.diagnostic (some ⟨owner,[]⟩)}
    | .known value => {current with known := current.known.union (value.masked mask)}

private theorem add_known (expression : EffectExpression p) (argument : Fin p → SymbolicContract q) (owner : String)
    (current : Summary q) (i : Fin p) (position : Option (Fin q)) (effect : Effect) :
    (slot (addArgument expression argument owner current i).known position).contains effect = true ↔
      (slot current.known position).contains effect = true ∨
      ∃ value, argument i = .known value ∧ (expression.coefficients.get i).contains effect = true ∧
        (slot value position).contains effect = true := by
  by_cases empty : expression.coefficients.get i = Xsh.Core.EffectSet.empty
  · simp [addArgument,empty]
  · cases h : argument i <;> simp [addArgument,empty,h,slot_union,slot_masked,and_comm]

private theorem add_all_known (expression : EffectExpression p) (argument : Fin p → SymbolicContract q) (owner : String)
    (indices : List (Fin p)) (current : Summary q) (position : Option (Fin q)) (effect : Effect) :
    (slot (indices.foldl (addArgument expression argument owner) current).known position).contains effect = true ↔
      (slot current.known position).contains effect = true ∨ ∃ i ∈ indices, ∃ value, argument i = .known value ∧
        (expression.coefficients.get i).contains effect = true ∧ (slot value position).contains effect = true := by
  induction indices generalizing current with
  | nil => simp
  | cons i rest ih => simp only [List.foldl_cons,ih,add_known,List.mem_cons,exists_eq_or_imp,or_assoc]

private theorem repeat_reason (old : Option Chain) (reason : Chain) :
    Solver.DiagnosticChain.choose (Solver.DiagnosticChain.choose old (some reason)) (some reason) =
      Solver.DiagnosticChain.choose old (some reason) := by
  have self : Solver.DiagnosticChain.Preferred reason reason := .inr ⟨rfl,List.le_refl _⟩
  cases old with
  | none => simp [Solver.DiagnosticChain.choose,self]
  | some prior =>
    by_cases h : Solver.DiagnosticChain.Preferred prior reason <;> simp [Solver.DiagnosticChain.choose,h,self]

private theorem add_all_diagnostics (expression : EffectExpression p) (argument : Fin p → SymbolicContract q)
    (owner : String) (indices : List (Fin p)) (current : Summary q) :
    (indices.foldl (addArgument expression argument owner) current).diagnostic =
      if indices.any (fun i => expression.coefficients.get i != Xsh.Core.EffectSet.empty && opaqueArgument (argument i))
      then Solver.DiagnosticChain.choose current.diagnostic (some ⟨owner,[]⟩) else current.diagnostic := by
  induction indices generalizing current with
  | nil => simp
  | cons i rest ih =>
    simp only [List.foldl_cons,ih,List.any_cons]
    by_cases h : expression.coefficients.get i = Xsh.Core.EffectSet.empty
    · simp [h,addArgument]
    · simp only [addArgument,h,ite_false]
      have alternatives (arg : SymbolicContract q) : arg = .unknown ∨ ∃ value, arg = .known value := by
        cases arg <;> simp
      rcases alternatives (argument i) with a | ⟨value,a⟩
      · simp [a,h,opaqueArgument,repeat_reason]
      · simp [a,opaqueArgument]

theorem checked_argument_fold (source : Summary p) (argument : Fin p → SymbolicContract q) (owner : String)
    (indices : List (Fin p)) (complete : ∀ i, i ∈ indices) :
    indices.foldl (addArgument source.known argument owner) ⟨.finite source.known.direct,source.diagnostic⟩ =
      applyArguments source argument owner := by
  let initial : Summary q := ⟨.finite source.known.direct,source.diagnostic⟩
  let finished := indices.foldl (addArgument source.known argument owner) initial
  have known (position : Option (Fin q)) (effect : Effect) :
      (slot finished.known position).contains effect = (slot (applyArguments source argument owner).known position).contains effect := by
    apply Bool.eq_iff_iff.mpr
    simp only [finished,initial,add_all_known,finite_slot,Bool.and_eq_true,Option.isNone_iff_eq_none,
      complete,true_and,known_slot_origin]
  have diagnostic : finished.diagnostic = (applyArguments source argument owner).diagnostic := by
    let active := fun i => source.known.coefficients.get i != Xsh.Core.EffectSet.empty && opaqueArgument (argument i)
    have same : indices.any active = (List.finRange p).any active := by
      apply Bool.eq_iff_iff.mpr
      simp [List.any_eq_true,complete]
    dsimp only [finished,initial]
    rw [add_all_diagnostics]
    change (if indices.any active then _ else _) = Solver.DiagnosticChain.choose _ (if (List.finRange p).any active then _ else _)
    rw [same]
    cases (List.finRange p).any active <;> cases source.diagnostic <;> rfl
  have schemes : finished.known = (applyArguments source argument owner).known :=
    EffectExpression.ext (Xsh.Core.EffectSet.ext_contains (known none))
      (fun i => Xsh.Core.EffectSet.ext_contains (known (some i)))
  change finished = _
  have ext (a b : Summary q) (k : a.known = b.known) (d : a.diagnostic = b.diagnostic) : a = b := by
    cases a; cases b; simp_all
  exact ext _ _ schemes diagnostic

def checkedFold (expression : EffectExpression p) (lookup : Fin p → Option (SymbolicContract q))
    (owner : String) (indices : List (Fin p)) (initial : Summary q) : Option (Summary q) :=
  indices.foldlM (fun current i => do
    if expression.coefficients.get i = Xsh.Core.EffectSet.empty then return current
    let argument ← lookup i
    return addArgument expression (fun _ => argument) owner current i) initial

theorem checked_fold_succeeds (expression : EffectExpression p) (lookup : Fin p → Option (SymbolicContract q))
    (owner : String) (indices : List (Fin p)) (initial : Summary q) :
    (checkedFold expression lookup owner indices initial).isSome = true ↔
      ∀ i ∈ indices, expression.coefficients.get i ≠ Xsh.Core.EffectSet.empty → (lookup i).isSome := by
  induction indices generalizing initial with
  | nil => simp [checkedFold]
  | cons i rest ih =>
    by_cases empty : expression.coefficients.get i = Xsh.Core.EffectSet.empty
    · simpa [checkedFold,List.foldlM_cons,empty] using ih initial
    · cases h : lookup i with
      | none => simp [checkedFold,List.foldlM_cons,empty,h]
      | some actual =>
        simpa [checkedFold,List.foldlM_cons,empty,h] using
          ih (addArgument expression (fun _ => actual) owner initial i)

theorem checked_fold_refines (expression : EffectExpression p) (lookup : Fin p → Option (SymbolicContract q))
    (argument : Fin p → SymbolicContract q) (owner : String) (indices : List (Fin p)) (initial : Summary q)
    (resolved : ∀ i ∈ indices, expression.coefficients.get i ≠ Xsh.Core.EffectSet.empty → lookup i = some (argument i)) :
    checkedFold expression lookup owner indices initial =
      some (indices.foldl (addArgument expression argument owner) initial) := by
  induction indices generalizing initial with
  | nil => rfl
  | cons i rest ih =>
    have tail := fun j (hj : j ∈ rest) => resolved j (List.mem_cons_of_mem _ hj)
    by_cases empty : expression.coefficients.get i = Xsh.Core.EffectSet.empty
    · simpa [checkedFold,List.foldlM_cons,empty,addArgument] using ih initial tail
    · have h := resolved i List.mem_cons_self empty
      simpa [checkedFold,List.foldlM_cons,empty,h,addArgument] using
        ih (addArgument expression argument owner initial i) tail

theorem specializes_unknown_iff (expression : EffectExpression p) (argument : Fin p → SymbolicContract q) :
    specializesUnknown expression argument = true ↔
      ∃ i, expression.coefficients.get i ≠ Xsh.Core.EffectSet.empty ∧ argument i = .unknown := by
  have isOpaque (value : SymbolicContract q) : opaqueArgument value = true ↔ value = .unknown := by
    cases value <;> simp [opaqueArgument]
  simp [specializesUnknown,List.any_eq_true,isOpaque]

def acrossCall (specialized : Summary p) (target : Option String) (capturesError : Bool) : Summary p :=
  let known := if capturesError then specialized.known.masked (Xsh.Core.EffectSet.full.without
    (Xsh.Core.EffectSet.ofList [.error])) else specialized.known
  ⟨known,match target with
    | none => specialized.diagnostic
    | some callee => specialized.diagnostic.map (Chain.prepend callee)⟩

theorem checked_call_transfer (source : Summary p) (lookup : Fin p → Option (SymbolicContract q))
    (argument : Fin p → SymbolicContract q) (owner : String) (indices : List (Fin p))
    (complete : ∀ i, i ∈ indices)
    (resolved : ∀ i, source.known.coefficients.get i ≠ Xsh.Core.EffectSet.empty → lookup i = some (argument i))
    (target : Option String) (capturesError : Bool) :
    let result := checkedFold source.known lookup owner indices ⟨.finite source.known.direct,source.diagnostic⟩
    result.map (fun specialized => acrossCall specialized target capturesError) =
      some (acrossCall (applyArguments source argument owner) target capturesError) ∧
    (∀ position effect,
      (slot (acrossCall (applyArguments source argument owner) target capturesError).known position).contains effect = true ↔
        (capturesError = false ∨ effect ≠ .error) ∧
          ((position = none ∧ source.known.direct.contains effect = true) ∨
           ∃ i value, argument i = .known value ∧ (source.known.coefficients.get i).contains effect = true ∧
             (slot value position).contains effect = true)) := by
  dsimp only
  constructor
  · rw [checked_fold_refines source.known lookup argument owner indices _ (fun i _ => resolved i)]
    rw [checked_argument_fold source argument owner indices complete]
    rfl
  · intro position effect
    cases capturesError with
    | false => simp [acrossCall,known_slot_origin]
    | true => simp [acrossCall,slot_masked,known_slot_origin,Xsh.Core.EffectSet.ofList_contains,and_comm]

end Xsh.Semantics.Effects.Specialization
