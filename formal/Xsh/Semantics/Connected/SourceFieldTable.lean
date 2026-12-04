import Xsh.Semantics.Connected.SourceCallerExecution
namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments

structure CheckedFieldPlan where
  declaration : DeclarationId
  parameters : List Binding
  nodes : List StatementNode
  scheme : Scheme
  principal : Substitution

def CheckedFieldPlan.entry (plan : CheckedFieldPlan) : DeclarationId × Function :=
  (plan.declaration, ⟨plan.parameters.map Binding.binder, plan.nodes, plan.scheme, plan.principal⟩)

/-- Build a generic entry from generated source nodes and validated body, field and call evidence. -/
def buildCheckedFieldEntry (fuel : Nat) (unit : SourceUnit) (functions : List FunctionTarget)
    (body : BodyDocument) (call : CallDocument) (declaration : Nat) (variables : VariableResolver)
    (steps : List DerivationStep) (solvedCount : Nat) (binderTypes : BinderTypes) (fields : FieldResults) :
    Except ValidationError CheckedFieldPlan := do
  let some (.function source) := unit.declarations[declaration]? | throw .mismatch
  let some (targetName, targetSite) := targetSourceIdentity unit call.target | throw .mismatch
  if checksSourceFunctions unit functions && decide (call.target ∈ functions) &&
      decide (targetName = source.name) && decide (targetSite = source.bodySite) &&
      decide (targetSite = body.site) then pure () else throw .mismatch
  let some binder := BinderId.decode? call.target.definition | throw .mismatch
  let some names := sourceTypeNames unit | throw .mismatch
  let some parameters := sourceParameterBindings unit body.parameters | throw .mismatch
  let some scheme := schemeFromBody variables body | throw .mismatch
  let some arguments := argumentsFromCall variables body call | throw .mismatch
  let (nodes, state) ← ((block fuel names parameters body.result source.body).run
    (initialBlockState parameters body.result)).mapError generationFailure
  let _ ← validateDecodedFieldInstance fuel (sourceNameResolver unit) variables names parameters []
    body.result source.body state.constraints.reverse steps solvedCount nodes binderTypes call.target body.operations body call
  let principal ← validateQualifiedBodyFactsFor fuel unit source variables names parameters [] body.result
    state.constraints.reverse steps solvedCount nodes binderTypes fields arguments body
  pure ⟨⟨binder⟩, parameters, nodes, scheme, principal⟩


end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

def CheckedFieldPlan.isMixed (plan : CheckedFieldPlan) : Bool :=
  match plan.parameters, plan.nodes with
  | [⟨name, binder, .immutable, ⟨[], .variable typeVariable, []⟩⟩],
      [.evaluated (.field (.read readBinder []) field)] =>
    decide (plan.declaration = mixedProjectDeclaration ∧ name = mixedValueName ∧
      binder = mixedProjectBinder ∧ typeVariable = mixedVar0 ∧ readBinder = binder ∧ field = projectionAmount ∧
      plan.scheme.quantified = mixedProjectScheme.quantified ∧ plan.scheme.body = mixedProjectScheme.body ∧
      plan.scheme.requirements = mixedProjectScheme.requirements)
  | _, _ => false

theorem CheckedFieldPlan.mixed_entry (plan : CheckedFieldPlan) (checked : plan.isMixed = true) :
    plan.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := plan.principal }) := by
  rcases plan with ⟨declaration, parameters, nodes, scheme, principal⟩
  simp only [CheckedFieldPlan.isMixed] at checked
  split at checked <;> simp_all [CheckedFieldPlan.entry, mixedProjectFunction]
  cases scheme <;> simp_all


end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

def buildFieldCallerTable (fuel : Nat) (unit : SourceUnit) (facts : FactsDocument)
    (evidence : CallerEvidence) (bodyIndex callIndex calleeIndex callerIndex : Nat)
    (variables : VariableResolver) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) : Except ValidationError (CheckedFieldPlan × CheckedCallerPlan) := do
  let some body := facts.bodies[bodyIndex]? | throw .mismatch
  let some call := facts.calls[callIndex]? | throw .mismatch
  let field ← buildCheckedFieldEntry fuel unit facts.functions body call calleeIndex variables steps solvedCount binderTypes fields
  let caller ← buildCheckedSingleCall unit facts.functions body call evidence callerIndex field.declaration.binder variables
  if field.declaration = caller.declaration then throw .mismatch else pure (field, caller)

def mixedSourceTableCheck : Bool :=
  match admitSource 0 projectionSource, decodedProjectionFacts,
      decodeCallerEvidence projectionCallerCodes projectionFunctions with
  | .ok unit, some facts, some evidence =>
    match buildFieldCallerTable 64 unit facts evidence 0 0 0 1 projectionVariables [.bindLeft] 1
        (fun _ => none) (fun _ => some projectionBodyFacts.result) with
    | .ok (field, caller) => checksSourceFunctions unit facts.functions && field.isMixed && caller.isMixed
    | _ => false
  | _, _, _ => false

set_option maxRecDepth 100000 in
theorem builds_mixed_source_table : mixedSourceTableCheck = true := by
  unfold mixedSourceTableCheck
  rw [rust_field_facts_decode_exactly, projection_caller_decodes]
  decide +kernel
end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments

def fieldCallerTable (field : CheckedFieldPlan) (caller : CheckedCallerPlan) : FunctionTable :=
  AuthenticatedMembership.sourceTable [field.entry, caller.entry] (fun _ => none)

def sourceFieldCallerMachine (base : Machine) (field : CheckedFieldPlan) (caller : CheckedCallerPlan) : Option Machine := do
  let (calleeDeclaration, callee) := field.entry
  let (callerDeclaration, callerFunction) := caller.entry
  let (parameters, result, _) ← instantiateFunction identity callerFunction.scheme []
  let globalCell : CellId := ⟨0, calleeDeclaration.binder⟩
  let globalValue : Value := .schemeFunction calleeDeclaration callee.scheme
  let globalEntry : StoreCell RuntimeType Value StoreTyped :=
    ⟨⟨.schemeFunction, globalValue, StoreTyped.of_hasType (by rfl)⟩, .immutable⟩
  let store : Store := fun cell => if cell = globalCell then some globalEntry else none
  let globals := bindActive emptyCells calleeDeclaration.binder globalCell
  pure { mixedInitialMachine base with
    functions := fieldCallerTable field caller
    globals := globals
    cells := globals
    store := store
    control := .invoke (.instantiatedFunction callerDeclaration parameters result identity []) [] }

theorem built_field_caller_table (field : CheckedFieldPlan) (caller : CheckedCallerPlan)
    (fieldEntry : field.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := field.principal }))
    (callerEntry : caller.entry = (mixedCallerDeclaration, mixedCallerFunction)) :
    fieldCallerTable field caller = mixedFunctionsWith field.principal := by
  funext declaration
  have distinct : (mixedCallerDeclaration == mixedProjectDeclaration) = false := by decide
  by_cases first : declaration = mixedProjectDeclaration
  · subst declaration
    simp [fieldCallerTable, AuthenticatedMembership.sourceTable, fieldEntry,
      mixedFunctionsWith, mixedProjectFunctionWith, List.lookup]
  · have firstBeq : (declaration == mixedProjectDeclaration) = false := beq_eq_false_iff_ne.mpr first
    by_cases second : declaration = mixedCallerDeclaration
    · subst declaration
      simp [fieldCallerTable, AuthenticatedMembership.sourceTable, fieldEntry, callerEntry,
        mixedFunctionsWith, List.lookup, distinct, first]
    · have secondBeq : (declaration == mixedCallerDeclaration) = false := beq_eq_false_iff_ne.mpr second
      simp [fieldCallerTable, AuthenticatedMembership.sourceTable, fieldEntry, callerEntry,
        mixedFunctionsWith, List.lookup, first, second, firstBeq, secondBeq]

theorem built_field_caller_machine (base : Machine) (field : CheckedFieldPlan) (caller : CheckedCallerPlan)
    (fieldEntry : field.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := field.principal }))
    (callerEntry : caller.entry = (mixedCallerDeclaration, mixedCallerFunction)) :
    sourceFieldCallerMachine base field caller = some (mixedInitialMachineWith base field.principal) := by
  have table := built_field_caller_table field caller fieldEntry callerEntry
  simp [sourceFieldCallerMachine, fieldEntry, callerEntry, mixed_caller_instantiates,
    mixedInitialMachineWith, mixedInitialMachine, mixedGlobalCell, mixedGlobals, table, mixedProjectFunction,
    mixedCallerFunction, mixedProjectDeclaration]
  rfl

end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

theorem mixed_initial_with_contracts (base : Machine) (principal : Substitution) :
    AuthenticatedMembership.StoreContracts (mixedInitialMachineWith base principal).functions
      (mixedInitialMachineWith base principal).store := by
  intro cell entry present
  by_cases same : cell = mixedGlobalCell
  · subst cell
    simp [mixedInitialMachineWith, mixedInitialMachine, mixedStore] at present
    subst entry
    rfl
  · simp [mixedInitialMachineWith, mixedInitialMachine, mixedStore, same] at present

theorem extract_source_table (admission : Except AdmissionFailure SourceUnit)
    (decoded : Option FactsDocument) (callerEvidence : Option CallerEvidence)
    (build : SourceUnit → FactsDocument → CallerEvidence → Except ValidationError (CheckedFieldPlan × CheckedCallerPlan))
    (checked : (match admission, decoded, callerEvidence with
      | .ok unit, some facts, some evidence =>
        match build unit facts evidence with
        | .ok (field, caller) => checksSourceFunctions unit facts.functions && field.isMixed && caller.isMixed
        | _ => false
      | _, _, _ => false) = true) :
    ∃ unit facts evidence field caller, admission = .ok unit ∧ decoded = some facts ∧
      callerEvidence = some evidence ∧ build unit facts evidence = .ok (field, caller) ∧
      checksSourceFunctions unit facts.functions = true ∧
      field.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := field.principal }) ∧
      caller.entry = (mixedCallerDeclaration, mixedCallerFunction) := by
  cases admission with
  | error failure => simp at checked
  | ok unit =>
    cases decoded with
    | none => simp at checked
    | some facts =>
      cases callerEvidence with
      | none => simp at checked
      | some evidence =>
        cases result : build unit facts evidence with
        | error failure => simp [result] at checked
        | ok pair =>
          obtain ⟨field, caller⟩ := pair
          simp only [result, Bool.and_eq_true] at checked
          exact ⟨unit, facts, evidence, field, caller, rfl, rfl, rfl, result, checked.1.1,
            field.mixed_entry checked.1.2, caller.mixed_entry checked.2⟩

set_option maxRecDepth 100000 in
theorem admitted_source_builds_and_executes_field_caller (base : Machine) :
    ∃ unit facts evidence field caller initial final,
      admitSource 0 projectionSource = .ok unit ∧ decodedProjectionFacts = some facts ∧
      decodeCallerEvidence projectionCallerCodes projectionFunctions = some evidence ∧
      buildFieldCallerTable 64 unit facts evidence 0 0 0 1 projectionVariables [.bindLeft] 1
        (fun _ => none) (fun _ => some projectionBodyFacts.result) = .ok (field, caller) ∧
      checksSourceFunctions unit facts.functions = true ∧ facts.functions = projectionFunctions ∧
      facts.functions.length = 2 ∧ field.entry = (mixedProjectDeclaration, { mixedProjectFunction with elaboration := field.principal }) ∧
      caller.entry = (mixedCallerDeclaration, mixedCallerFunction) ∧
      sourceFieldCallerMachine base field caller = some initial ∧
      Execution initial (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] ∧
      AuthenticatedMembership.StoreContracts final.functions final.store := by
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
  have count : facts.functions.length = 2 := by rw [factsEqual]; rfl
  obtain ⟨final, execution, value, stack⟩ := mixed_projection_executes_with base field.principal
  exact ⟨unit, facts, evidence, field, caller, mixedInitialMachineWith base field.principal, final,
    admitted, decoded, evidenceDecoded, built, coverage, rows, count, fieldEntry, callerEntry,
    built_field_caller_machine base field caller fieldEntry callerEntry, execution, value, stack,
    AuthenticatedMembership.execution_preserves_store_contracts execution (mixed_initial_with_contracts base field.principal)⟩

end Xsh.Semantics.Connected
