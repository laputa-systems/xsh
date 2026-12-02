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

def StoreContracts (functions : FunctionTable) (store : Store) : Prop :=
  ∀ cell entry, store cell = some entry → instantiatedContractsMatch functions entry.contents.value = true

theorem allocate_preserves_store_contracts (functions : FunctionTable) (store next : Store)
    (cell : CellId) (mutability : Mutability) (ty : RuntimeType) (value : Value)
    (prior : StoreContracts functions store) (safe : instantiatedContractsMatch functions value = true)
    (allocated : allocate store cell mutability ty value = some next) : StoreContracts functions next := by
  obtain ⟨current, atCell, _, _, valueEq⟩ :=
    allocate_accepted_at_cell (fun _ _ => inferInstance) store next cell mutability ty value allocated
  intro other entry present
  by_cases same : other = cell
  · subst other
    rw [atCell] at present
    cases present
    simpa [valueEq] using safe
  · rw [allocate_other_cell store next cell other mutability ty value same allocated] at present
    exact prior other entry present


theorem write_preserves_store_contracts (functions : FunctionTable) (store next : Store)
    (cell : CellId) (value : Value) (prior : StoreContracts functions store)
    (safe : instantiatedContractsMatch functions value = true) (written : write store cell value = .accepted next) :
    StoreContracts functions next := by
  obtain ⟨current, present, ⟨replacement, atCell, _, newValue, _⟩, unchanged⟩ :=
    write_accepted_replaces_only_its_cell (fun _ _ => inferInstance) store cell value next written
  intro other entry found
  by_cases same : other = cell
  · subst other
    rw [atCell] at found
    cases found
    rw [newValue]
    exact safe
  · rw [unchanged other same] at found
    exact prior other entry found

theorem parameter_binding_preserves_contracts (functions : FunctionTable) (activation : Nat)
    (binders : List Xsh.Foundation.BinderId) (values : List Value) (types : RuntimeType)
    (store next : Store) (cells : ActiveCells) (prior : StoreContracts functions store)
    (safe : ∀ value ∈ values, instantiatedContractsMatch functions value = true)
    (bound : bindParameters activation binders values types store = .ok (cells, next)) :
    StoreContracts functions next := by
  induction binders generalizing values types store next cells with
  | nil =>
    cases values with
    | nil =>
      cases types with
      | argumentsEmpty => cases bound; exact prior
      | _ => cases bound
    | cons _ _ => cases types <;> cases bound
  | cons binder rest ih =>
    cases values with
    | nil => cases types <;> cases bound
    | cons value values =>
      cases types with
      | argument ty types =>
        have headSafe : instantiatedContractsMatch functions value = true := safe value (by simp)
        have tailSafe : ∀ candidate ∈ values, instantiatedContractsMatch functions candidate = true := by
          intro candidate member
          exact safe candidate (List.mem_cons_of_mem _ member)
        by_cases typed : HasType ty value
        · cases allocated : allocate store ⟨activation, binder⟩ .immutable ty value with
          | none => simp [bindParameters, typed, allocated] at bound
          | some intermediate =>
            simp [bindParameters, typed, allocated, except_bind_ok] at bound
            obtain ⟨priorCells, finalStore, recursive, finished⟩ := bound
            split at finished
            · cases finished
            · cases finished
              exact ih values types intermediate next priorCells
                (allocate_preserves_store_contracts functions store intermediate _ _ ty value prior headSafe allocated) tailSafe recursive
        · simp only [bindParameters, typed, ↓reduceIte] at bound
          cases bound
      | _ => cases bound


theorem step_preserves_store_contracts {before after : Machine} {event : Label}
    (step : Step before event after) (prior : StoreContracts before.functions before.store) :
    StoreContracts after.functions after.store := by
  cases step <;> try exact prior
  case bindingCommit state binder kind ty value rest next allocated authentic =>
    exact allocate_preserves_store_contracts state.functions state.store next _ _ ty value prior authentic allocated
  case assignmentCommit state binder value rest cell next active written authentic =>
    exact write_preserves_store_contracts state.functions state.store next cell value prior authentic written
  case assignmentRejected state binder value rest cell next active rejected =>
    have same := rejected_assignment_does_not_change_store state.store next cell value rejected
    subst next
    exact prior
  case callFunction state declaration arguments parameterTypes resultType captured typeArguments normalized function cells store found signature bound authentic =>
    exact parameter_binding_preserves_contracts state.functions state.nextActivation function.parameters arguments
      parameterTypes state.store store cells prior authentic bound

theorem typed_machine_store_contracts (globals : Scope) (storage : BindingStorageMap) (types : CellTypes)
    (state : Machine) (typed : TypedMachine globals storage types state) : StoreContracts state.functions state.store := by
  intro cell entry present
  exact value_callables_match_instantiated_contracts (typed.storedValues cell entry present)

theorem execution_preserves_store_contracts {initial final : Machine} {events : List Label}
    (execution : Execution initial events final) (initialContracts : StoreContracts initial.functions initial.store) :
    StoreContracts final.functions final.store := by
  induction execution with
  | done => exact initialContracts
  | next step rest ih => exact ih (step_preserves_store_contracts step initialContracts)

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

theorem checked_function_instantiation_member (functions : FunctionTable) (declaration : DeclarationId)
    (parameters result : RuntimeType) (captured : Substitution) (arguments : List (Variable × MonoType))
    (signature : SignatureType Declaration) (function : Function)
    (found : functions declaration = some (.function function)) (sorted : WellSorted captured)
    (checked : instantiatedContractMatches functions declaration parameters result captured arguments = true)
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world functions) (.callable signature)
      (embedValue (.instantiatedFunction declaration parameters result captured arguments)) := by
  unfold instantiatedContractMatches at checked
  rw [found] at checked
  cases instanceAt : instantiateFunction captured function.scheme arguments with
  | none => simp [instanceAt] at checked
  | some inst =>
    obtain ⟨actualParameters, actualResult, normalized⟩ := inst
    simp [instanceAt] at checked
    obtain ⟨rfl, rfl⟩ := checked
    exact instantiated_member functions declaration parameters result captured arguments signature
      (.instantiatedFunction found sorted instanceAt) embedded

theorem binding_rejects_wrong_instantiated_signature
    (state : Machine) (binder : BinderId) (kind : Xsh.Typing.Connected.BindingKind) (storage : RuntimeType)
    (declaration : DeclarationId) (parameters result : RuntimeType) (captured : Substitution)
    (arguments : List (Variable × MonoType)) (rest : List StatementNode) (function : Function)
    (actualParameters actualResult : RuntimeType) (normalized : List (Variable × MonoType))
    (found : state.functions declaration = some (.function function))
    (instantiated : instantiateFunction captured function.scheme arguments = some (actualParameters, actualResult, normalized))
    (wrong : parameters ≠ actualParameters ∨ result ≠ actualResult) :
    Step { state with control := .value (.instantiatedFunction declaration parameters result captured arguments), stack := .bind binder kind storage rest :: state.stack } .internal
      { state with control := .fault .invalidValue } := by
  apply Step.bindingContractRejected
  exact instantiated_contract_rejects_wrong_signature state.functions declaration parameters result captured arguments
    function actualParameters actualResult normalized found instantiated wrong

theorem execution_checked_function_member {initial final : Machine} {events : List Label}
    (execution : Execution initial events final) (initialContracts : StoreContracts initial.functions initial.store)
    (cell : CellId) (entry : StoreCell RuntimeType Value StoreTyped)
    (declaration : DeclarationId) (parameters result : RuntimeType) (captured : Substitution)
    (arguments : List (Variable × MonoType)) (signature : SignatureType Declaration) (function : Function)
    (present : final.store cell = some entry)
    (value : entry.contents.value = .instantiatedFunction declaration parameters result captured arguments)
    (found : final.functions declaration = some (.function function)) (sorted : WellSorted captured)
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world final.functions) (.callable signature) (embedValue entry.contents.value) := by
  have checked := execution_preserves_store_contracts execution initialContracts cell entry present
  rw [value] at checked ⊢
  exact checked_function_instantiation_member final.functions declaration parameters result captured arguments
    signature function found sorted checked embedded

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
