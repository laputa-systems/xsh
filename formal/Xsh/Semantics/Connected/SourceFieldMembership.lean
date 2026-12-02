import Xsh.Semantics.Connected.SourceFieldTable

namespace Xsh.Semantics.Connected.AuthenticatedMembership
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments Xsh.Core CoreBridge

def StoreMembership (state : Machine) : Prop :=
  ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core,
    state.store cell = some entry → embedType entry.contents.typeTag = some core →
      Membership.value (world state.functions) core (embedValue entry.contents.value)

theorem store_callables_imply_membership (state : Machine) (safe : StoreCallables state.functions state.store) :
    StoreMembership state := by
  intro cell entry core present embedded
  exact authenticated_has_type state.functions entry.contents.typeTag entry.contents.value core
    (safe cell entry present) entry.contents.wellTyped.connected embedded

set_option maxRecDepth 100000 in
theorem admitted_source_field_caller_store_membership (base : Machine) :
    ∃ unit facts evidence field caller initial final,
      admitSource 0 projectionSource = .ok unit ∧ decodedProjectionFacts = some facts ∧
      decodeCallerEvidence projectionCallerCodes projectionFunctions = some evidence ∧
      buildFieldCallerTable 64 unit facts evidence 0 0 0 1 projectionVariables [.bindLeft] 1
        (fun _ => none) (fun _ => some projectionBodyFacts.result) = .ok (field, caller) ∧
      checksSourceFunctions unit facts.functions = true ∧ facts.functions = projectionFunctions ∧
      field.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := field.principal }) ∧
      caller.entry = (mixedCallerDeclaration, mixedCallerFunction) ∧
      sourceFieldCallerMachine base field caller = some initial ∧
      Execution initial (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] ∧
      StoreCallables initial.functions initial.store ∧ StoreCallables final.functions final.store ∧
      StoreMembership initial ∧ StoreMembership final := by
  have checked := builds_mixed_source_table
  unfold mixedSourceTableCheck at checked
  obtain ⟨unit, facts, evidence, field, caller, admitted, decoded, evidenceDecoded, built, coverage, fieldEntry, callerEntry⟩ :=
    extract_source_table (admitSource 0 projectionSource) decodedProjectionFacts
      (decodeCallerEvidence projectionCallerCodes projectionFunctions)
      (fun unit facts evidence => buildFieldCallerTable 64 unit facts evidence 0 0 0 1 projectionVariables [.bindLeft] 1
        (fun _ => none) (fun _ => some projectionBodyFacts.result)) checked
  have factsEqual : facts = projectionFacts := by
    rw [rust_field_facts_decode_exactly] at decoded
    exact Option.some.inj decoded.symm
  have rows : facts.functions = projectionFunctions := by rw [factsEqual]; rfl
  obtain ⟨final, execution, value, stack, finalSafe⟩ := mixed_projection_executes_with_callables base field.principal
  have initialSafe := mixed_initial_store_callables base field.principal
  exact ⟨unit, facts, evidence, field, caller, mixedInitialMachineWith base field.principal, final,
    admitted, decoded, evidenceDecoded, built, coverage, rows, fieldEntry, callerEntry,
    built_field_caller_machine base field caller fieldEntry callerEntry, execution, value, stack,
    initialSafe, finalSafe, store_callables_imply_membership _ initialSafe, store_callables_imply_membership _ finalSafe⟩

end Xsh.Semantics.Connected.AuthenticatedMembership
