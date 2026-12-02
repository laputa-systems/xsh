import Xsh.Semantics.Connected.AuthenticatedMembership
import Xsh.Semantics.Connected.SafetyDerivedInvocation
import Xsh.Semantics.Connected.SourceEntryCertificate

namespace Xsh.Semantics.Connected.AuthenticatedMembership

open Xsh.Foundation
open Xsh.Syntax
open Xsh.Syntax.Foundation
open Xsh.Typing.Connected
open Xsh.Conformance.Connected
open Xsh.Semantics.Environments
open Xsh.Core
open CoreBridge

theorem source_built_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex callIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (derived : deriveSelectedInvocation unit facts scopes bodyIndex callIndex = some selected)
    (certified : FunctionBodyCertified [] (fun _ => .ordinary) (invocationMachine base selected function) function) :
    admitSource sourceId source = .ok unit ∧
    ∀ final events, Execution (invocationMachine base selected function) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  obtain ⟨document, names, parameters, docAt, namesAt, parametersAt, binders, generated, schemeAt, bodies⟩ :=
    built_scoped_entry_types_every_instance fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant function built
  have published : ∀ body, facts.bodies[bodyIndex]? = some body →
      schemeFromScopedBody (scopedVariableResolver scopes) body = some function.scheme := by
    intro body found
    rw [docAt] at found
    cases found
    exact schemeAt
  have typed := derived_invocation_machine_typed base unit facts scopes bodyIndex callIndex selected function derived
    published certified
  refine ⟨admitted, ?_⟩
  intro final events execution cell entry core present embedded
  exact typed_execution_store_membership [] (fun _ => .ordinary) (fun _ => none) response execution typed
    cell entry core present embedded

theorem grounded_source_built_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex callIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (derived : deriveSelectedInvocation unit facts scopes bodyIndex callIndex = some selected)
    (disjoint : ∀ binder ∈ declaredBinders function.body, binder ∉ function.parameters)
    (grounded : ∀ document parameters, facts.bodies[bodyIndex]? = some document →
      sourceParameterBindings unit document.body.parameters = some parameters →
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured function.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        let runtime := compose captured (compose (schemeSubstitution function.scheme (witnessSubstitution arguments)) function.elaboration)
        GroundBlock runtime runtime (fun _ => .ordinary) parameters
          (substitute runtime document.body.result) (some (substitute runtime document.body.result)) function.body) :
    admitSource sourceId source = .ok unit ∧
    ∀ final events, Execution (invocationMachine base selected function) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  apply source_built_invocation_store_membership base unit facts scopes fuel declaration bodyIndex callIndex ordered
    steps solvedCount binderTypes fields inhabitant function selected response sourceId source admitted built derived
  exact built_scoped_entry_certified_of_grounded fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
    binderTypes fields inhabitant function (invocationMachine base selected function) built disjoint grounded

end Xsh.Semantics.Connected.AuthenticatedMembership
