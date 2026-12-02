import Xsh.Semantics.Connected.SafetyValueBlockWorld
import Xsh.Semantics.Connected.SafetySourceGrounding
import Xsh.Semantics.Connected.SafetyInitialization

namespace Xsh.Semantics.Connected.AuthenticatedMembership

open Xsh.Foundation
open Xsh.Syntax.Foundation
open Xsh.Typing.Connected
open Xsh.Syntax
open Xsh.Conformance.Connected
open Xsh.Semantics.Environments
open Xsh.Core
open CoreBridge

def world (functions : FunctionTable) : MembershipWorld Declaration CallableIdentity Unit where
  entryFields := fun _ => []
  stream := fun _ _ => False
  callable := fun reference signature =>
    ∃ parameters result captured arguments,
      reference.identity.type = .function parameters result ∧
      ValueCallables functions (.instantiatedFunction reference.identity.declaration parameters result captured arguments) ∧
      embedSignature parameters result = some signature
  scheme := fun _ _ => False
  generic := fun _ _ => False

theorem instantiated_member (functions : FunctionTable) (declaration : DeclarationId)
    (parameters result : RuntimeType) (captured : Substitution) (arguments : List (Variable × MonoType))
    (signature : SignatureType Declaration)
    (safe : ValueCallables functions (.instantiatedFunction declaration parameters result captured arguments))
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world functions) (.callable signature)
      (embedValue (.instantiatedFunction declaration parameters result captured arguments)) := by
  cases signature with
  | «variable» id => nomatch id
  | signature policy args ret =>
    simp only [embedSignature, Option.bind_eq_bind] at embedded
    cases a : embedArguments 0 parameters with
    | none => simp [a] at embedded
    | some args' =>
      cases b : embedType result with
      | none => simp [a, b] at embedded
      | some ret' =>
        simp [a, b] at embedded
        rcases embedded with ⟨rfl, rfl, rfl⟩
        simp only [embedValue, Membership.value, Membership.callable, Xsh.Core.Value.eraseNominal,
          Membership.signatureKind, Xsh.Core.InvocationPolicy.kind, true_and]
        exact ⟨_, ⟨parameters, result, captured, arguments, rfl, safe, by simp [embedSignature, a, b]⟩, .refl _⟩

theorem stored_instantiated_member (functions : FunctionTable) (store : Store)
    (cell : CellId) (entry : StoreCell RuntimeType Value StoreTyped)
    (declaration : DeclarationId) (parameters result : RuntimeType) (captured : Substitution)
    (arguments : List (Variable × MonoType)) (signature : SignatureType Declaration)
    (stored : StoreCallables functions store) (present : store cell = some entry)
    (value : entry.contents.value = .instantiatedFunction declaration parameters result captured arguments)
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world functions) (.callable signature) (embedValue entry.contents.value) := by
  rw [value]
  apply instantiated_member functions declaration parameters result captured arguments signature
  · simpa [value] using stored cell entry present
  · exact embedded

theorem callable_requires_table_entry (functions : FunctionTable) (reference : Reference CallableIdentity .callable)
    (signature : SignatureType Declaration) (contract : (world functions).callable reference signature) :
    ∃ target, functions reference.identity.declaration = some target := by
  obtain ⟨parameters, result, captured, arguments, _, safe, _⟩ := contract
  cases safe <;> first | exact ⟨_, by assumption⟩

theorem step_preserves_stored_instantiated_member {before after : Machine} {event : Label}
    (step : Step before event after) (prior : StoreCallables before.functions before.store)
    (safe : ControlValuesSafe before.functions before.control)
    (cell : CellId) (entry : StoreCell RuntimeType Value StoreTyped)
    (declaration : DeclarationId) (parameters result : RuntimeType) (captured : Substitution)
    (arguments : List (Variable × MonoType)) (signature : SignatureType Declaration)
    (present : after.store cell = some entry)
    (value : entry.contents.value = .instantiatedFunction declaration parameters result captured arguments)
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world after.functions) (.callable signature) (embedValue entry.contents.value) := by
  exact stored_instantiated_member after.functions after.store cell entry declaration parameters result captured
    arguments signature (step_preserves_store_callables step prior safe) present value embedded

theorem execution_preserves_stored_instantiated_member
    (globals : Scope) (storage : BindingStorageMap) (types : CellTypes) (response : Xsh.Values.IntValue)
    {initial final : Machine} {events : List Label}
    (execution : Execution initial events final) (typed : TypedMachine globals storage types initial)
    (cell : CellId) (entry : StoreCell RuntimeType Value StoreTyped)
    (declaration : DeclarationId) (parameters result : RuntimeType) (captured : Substitution)
    (arguments : List (Variable × MonoType)) (signature : SignatureType Declaration)
    (present : final.store cell = some entry)
    (value : entry.contents.value = .instantiatedFunction declaration parameters result captured arguments)
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world final.functions) (.callable signature) (embedValue entry.contents.value) := by
  have finalTyped := typed_machine_execution_preservation globals storage types response execution typed
  exact stored_instantiated_member final.functions final.store cell entry declaration parameters result captured
    arguments signature finalTyped.storedValues present value embedded

theorem source_certified_instantiation_member (fuel : Nat) (unit : SourceUnit)
    (source : SourceFunction) (variables : VariableResolver) (names : TypeNames)
    (parameters globals : List Binding) (result : MonoType) (ordered : List Constraint)
    (steps : List DerivationStep) (solvedCount : Nat) (candidate : List StatementNode)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (document : ScopedBodyDocument) (principal : Substitution) (scheme : Scheme)
    (functions : FunctionTable) (declaration : DeclarationId) (function : Function)
    (captured : Substitution) (arguments normalized : List (Variable × MonoType))
    (runtimeParameters runtimeResult : RuntimeType) (signature : SignatureType Declaration)
    (sourceAt : ∃ index : Nat, unit.declarations[index]? = some (SourceDeclaration.function source))
    (accepted : validateScopedBodyFacts fuel unit source variables names parameters globals result ordered steps
      solvedCount candidate binderTypes fields inhabitant document = .ok principal)
    (decoded : schemeFromScopedBody variables document = some scheme)
    (found : functions declaration = some (.function function))
    (sameScheme : function.scheme = scheme) (sameBody : function.body = candidate)
    (sorted : WellSorted captured)
    (instantiated : instantiateFunction captured function.scheme arguments =
      some (runtimeParameters, runtimeResult, normalized))
    (embedded : embedSignature runtimeParameters runtimeResult = some signature) :
    (∃ index : Nat, unit.declarations[index]? = some (SourceDeclaration.function source)) ∧
    function.scheme = scheme ∧
    Membership.value (world functions) (.callable signature)
      (embedValue (.instantiatedFunction declaration runtimeParameters runtimeResult captured arguments)) ∧
    (∀ later, WellSorted later → Solves scheme.requirements later →
      NodeBlockHasType (compose later principal) (parameters ++ globals)
        (substitute (compose later principal) result) function.body) := by
  obtain ⟨checkedScheme, checked, typed⟩ := validated_scoped_candidate_types_every_solution fuel unit source
    variables names parameters globals result ordered steps solvedCount candidate binderTypes fields inhabitant
    document principal accepted
  rw [decoded] at checked
  cases checked
  refine ⟨sourceAt, sameScheme, ?_, ?_⟩
  · exact instantiated_member functions declaration runtimeParameters runtimeResult captured arguments signature
      (.instantiatedFunction found sorted instantiated) embedded
  · simpa [sameBody] using typed

end Xsh.Semantics.Connected.AuthenticatedMembership
