import Xsh.Effects.Bounds
import Xsh.Effects.Specialization

/-! Finite effect obligations at ordinary callback calls and two sites in a
producer's lifetime. Inputs describe checked contracts and the provenance
available at the pull, rather than reconstructing Rust's provenance analysis. -/
namespace Xsh.Semantics.Effects.ProducerCallback

open Xsh.Syntax Xsh.Core

/-- A resolved direct producer supplies its checked contract. A parameter or
a conservatively classified application may lack a proof of infallibility. -/
inductive Origin where
  | known (body : Xsh.Core.EffectSet)
  | unproven

def Origin.mayRaise : Origin → Bool
  | .known body => body.contains .error
  | .unproven => true

def pullEffects (origin : Origin) (captured : Bool) : Xsh.Core.EffectSet :=
  if !captured && origin.mayRaise then .ofList [.error] else .empty

/-- One resolved unary callback is the only source of symbolic effects in
this fragment. The forwarding body can also have direct effects. -/
def specialize (direct callback : Xsh.Core.EffectSet) : Xsh.Core.EffectSet :=
  let body : EffectExpression 1 := (EffectExpression.finite direct).union (.parameter 0)
  (Specialization.applyArguments ⟨body, none⟩
    (fun _ => (.known (.finite callback) : SymbolicContract 0)) "forwarder").known.direct

def permitsAt (clause : Xsh.Core.EffectSet) (excluded : List Effect) (required : Xsh.Core.EffectSet) : Bool :=
  Bounds.scopedCheck ⟨some (.finite clause), []⟩ [excluded]
    (.known (.finite required) : EffectBound 0)

/-- The creation call is checked with the full resolved body contract. Pulling
only contributes a possible escaping Error at the consumer. -/
def streamPermitted (clause : Xsh.Core.EffectSet) (atCreation atPull : List Effect)
    (body : Xsh.Core.EffectSet) (origin : Origin) (captured : Bool) : Bool :=
  permitsAt clause atCreation body && permitsAt clause atPull (pullEffects origin captured)

theorem pull_effect_is_only_error (origin : Origin) (captured : Bool) (effect : Effect) :
    (pullEffects origin captured).contains effect = true ↔
      captured = false ∧ origin.mayRaise = true ∧ effect = .error := by
  cases captured <;> cases raises : origin.mayRaise <;>
    simp [pullEffects, raises, EffectSet.ofList_contains]

theorem capture_leaves_creation_check (clause body : Xsh.Core.EffectSet)
    (atCreation atPull : List Effect) (origin : Origin) :
    streamPermitted clause atCreation atPull body origin true =
      (permitsAt clause atCreation body && permitsAt clause atPull .empty) :=
  rfl

theorem known_infallible_pull (body : Xsh.Core.EffectSet) (infallible : body.contains .error = false)
    (captured : Bool) : pullEffects (.known body) captured = .empty := by
  simp [pullEffects, Origin.mayRaise, infallible]

theorem unary_callback_specializes_to_union (direct callback : Xsh.Core.EffectSet) :
    specialize direct callback = direct.union callback := by
  apply EffectSet.ext_contains
  intro effect
  have origin := Specialization.known_slot_origin
    (⟨(EffectExpression.finite direct).union (.parameter 0), none⟩ : Specialization.Summary 1)
    (fun _ => (.known (.finite callback) : SymbolicContract 0)) "forwarder" none effect
  simp [Specialization.slot, EffectExpression.finite, EffectExpression.parameter,
    EffectExpression.union, Vector.get, Fin.cast] at origin
  apply Bool.eq_iff_iff.mpr
  rw [EffectSet.contains_union, Bool.or_eq_true]
  simpa [specialize, EffectExpression.finite, EffectExpression.parameter, EffectExpression.union] using origin

/-- Two known finite callable parameter bounds contribute independently.
    This does not reconstruct inference of the parameter contracts. -/
def specializePair (direct first second : Xsh.Core.EffectSet) : Xsh.Core.EffectSet :=
  let body : EffectExpression 2 := ((EffectExpression.finite direct).union (.parameter 0)).union (.parameter 1)
  (Specialization.applyArguments ⟨body, none⟩
    (fun index => (.known (.finite (if index = 0 then first else second)) : SymbolicContract 0))
    "two callbacks").known.direct

theorem both_finite_callback_slots_required :
    let time : Xsh.Core.EffectSet := .ofList [.time]
    let io : Xsh.Core.EffectSet := .ofList [.io]
    let required := specializePair .empty time io
    permitsAt (time.union io) [] required = true ∧
    permitsAt time [] required = false ∧
    permitsAt io [] required = false ∧
    permitsAt time [] (specialize .empty time) = true ∧
    permitsAt io [] (specialize .empty io) = true := by
  decide +kernel

/-- Trace of a finite producer with one deferred observable callback. Creating
and dropping a producer never invokes the callback. When consumed, callback
execution precedes the observations made by the consumer of each yield. -/
def singleCallbackTrace (pulled : Bool) (callback : String) (yielded : List Int) : List String :=
  ["created"] ++
    (if pulled then [callback] ++ yielded.map (fun value => s!"yield:{value}") else []) ++
    ["done"]

theorem single_callback_not_invoked_at_creation (callback : String) (yielded : List Int) :
    singleCallbackTrace false callback yielded = ["created", "done"] := rfl

theorem single_callback_one_yield_in_order :
    singleCallbackTrace true "callback:5" [7] = ["created", "callback:5", "yield:7", "done"] := by
  decide

theorem single_callback_dropped_yield_changes_trace :
    singleCallbackTrace true "callback:5" [] ≠ singleCallbackTrace true "callback:5" [7] := by
  decide

end Xsh.Semantics.Effects.ProducerCallback
