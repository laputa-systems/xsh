import Xsh.Semantics.Connected.SafetyDerivedInvocation

namespace Xsh.Semantics.Connected

open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

def derivedScopedInvocation : SelectedInvocation :=
  ⟨⟨scopedFixtureInput⟩, .argument .integer .argumentsEmpty, .integer, scopedFixtureInhabitant,
    [LiteralScalar.integer scopedFixtureArgument]⟩

theorem actual_scoped_call_is_derived :
    deriveSelectedInvocation scopedUnit scopedDocument scopedScopes 0 0 = some derivedScopedInvocation := by
  decide +kernel

theorem derived_scoped_machine_is_fixture_machine (base : Machine) (principal : Substitution) :
    invocationMachine base derivedScopedInvocation (scopedFixtureFunction principal) =
      scopedInvocationMachine base principal scopedFixtureArgument := by
  rfl

theorem scoped_document_publishes_fixture_scheme :
    ∀ body, scopedDocument.bodies[0]? = some body →
      schemeFromScopedBody (scopedVariableResolver scopedScopes) body = some (scopedFixtureFunction identity).scheme := by
  intro body found
  have same : body = ⟨scopedBodyDocument, [.store scopedStore]⟩ := by
    simpa [scopedDocument] using found.symm
  subst body
  exact scoped_fixture_scheme_decodes

theorem scoped_function_entry_is_derived (principal : Substitution)
    (accepted : validateSourceScopedDecoded 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureNames
      scopedFixtureParameters [] (.variable scopedFixtureTypeVar) scopedFixtureOrdered [.bindLeft, .reflexive] 2
      scopedFixtureCandidate scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok principal) :
    buildScopedEntry 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureOrdered [.bindLeft, .reflexive] 2
      scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok (scopedFixtureFunction principal) := by
  change (validateSourceScopedDecoded 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureNames
    scopedFixtureParameters [] (.variable scopedFixtureTypeVar) scopedFixtureOrdered [.bindLeft, .reflexive] 2
    scopedFixtureCandidate scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant >>= fun elaboration =>
      .ok (scopedFixtureFunction elaboration)) = _
  rw [accepted]
  rfl

theorem checked_scoped_call_can_return_argument (base : Machine) (input : Xsh.Values.IntValue) (principal : Substitution)
    (accepted : validateSourceScopedDecoded 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureNames
      scopedFixtureParameters [] (.variable scopedFixtureTypeVar) scopedFixtureOrdered [.bindLeft, .reflexive] 2
      scopedFixtureCandidate scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok principal) :
    ∃ final, Execution (scopedInvocationMachine base principal input) (List.replicate 16 .internal) final ∧
      final.control = .value (.scalar (.integer input)) ∧ final.stack = [] := by
  obtain ⟨chosen, checked, fixed, _⟩ := scoped_fixture_all_instances_typed
  rw [accepted] at checked
  cases checked
  have closed := scoped_instantiation_runtime_storage_closed identity scopedFixtureInhabitant _ _ _ principal fixed
    scoped_selected_instantiates
  let initial := scopedInvocationMachine base principal input
  let function := scopedFixtureFunction principal
  let value := Value.scalar (.integer input)
  let passed := ((bindParameters initial.nextActivation function.parameters [value] (.argument .integer .argumentsEmpty)
    initial.store).toOption).get (by rfl)
  let caller := Frame.caller initial.cells initial.activation initial.solution .integer
  let solution := compose identity (compose (schemeSubstitution scopedFixtureScheme (witnessSubstitution scopedFixtureInhabitant)) principal)
  let entered := {initial with
    cells := withGlobals passed.1 initial.globals
    store := passed.2
    activation := initial.nextActivation
    nextActivation := initial.nextActivation + 1
    solution := solution
    stack := [caller]}
  let region := Node.valueBlock (.variable scopedFixtureCompletion) [.assignment scopedFixtureLocal (.read scopedFixtureInput [])]
  let finish := StatementNode.evaluated (.read scopedFixtureLocal [])
  let rest : List StatementNode := [.evaluated region, finish]
  let localCell : Xsh.Semantics.Environments.CellId := ⟨entered.activation, scopedFixtureLocal⟩
  let stored := (allocate entered.store localCell .mutable .integer value).get (by rfl)
  let bound := {entered with cells := bindActive entered.cells scopedFixtureLocal localCell, store := stored}
  let discard := Frame.discard [finish]
  let inner := {bound with stack := .valueBlock bound.cells :: discard :: bound.stack}
  let written := (write inner.store localCell value).storeAfter
  let after := {bound with store := written}
  let final := {after with
    control := .value value
    stack := []
    cells := initial.cells
    activation := initial.activation
    solution := initial.solution}
  refine ⟨final, ?_, rfl, rfl⟩
  refine .next (Step.callFunction initial scopedFixtureDeclaration [value] (.argument .integer .argumentsEmpty) .integer
      identity scopedFixtureInhabitant scopedFixtureInhabitant function passed.1 passed.2 rfl scoped_selected_instantiates rfl (by simp [value, instantiatedContractsMatch])) ?_
  refine .next (Step.bindingStart entered scopedFixtureLocal .mutable (.variable scopedFixtureTypeVar) .integer
      (.read scopedFixtureInput []) rest closed) ?_
  refine .next (Step.read {entered with stack := .bind scopedFixtureLocal .mutable .integer rest :: entered.stack}
      scopedFixtureInput [] value rfl rfl) ?_
  refine .next (Step.bindingCommit entered scopedFixtureLocal .mutable .integer value rest stored rfl rfl) ?_
  refine .next (Step.evaluateAndContinue bound region finish []) ?_
  refine .next (Step.valueBlockStart {bound with stack := discard :: bound.stack} _ _) ?_
  refine .next (Step.assignmentStart inner scopedFixtureLocal (.read scopedFixtureInput []) []) ?_
  refine .next (Step.read {inner with stack := .assign scopedFixtureLocal [] :: inner.stack} scopedFixtureInput [] value rfl rfl) ?_
  refine .next (Step.assignmentCommit inner scopedFixtureLocal value [] localCell written rfl rfl rfl) ?_
  refine .next (Step.blockComplete {inner with store := written}) ?_
  refine .next (Step.valueBlockComplete {after with stack := discard :: bound.stack} .unit bound.cells) ?_
  refine .next (Step.discarded after .unit [finish]) ?_
  refine .next (Step.evaluateTail after (.read scopedFixtureLocal [])) ?_
  refine .next (Step.read {after with stack := .tailValue :: after.stack} scopedFixtureLocal [] value rfl rfl) ?_
  refine .next (Step.tailValue after value) ?_
  exact .next (Step.completedToCaller {after with stack := []} value initial.cells initial.activation initial.solution .integer rfl) (.done _)

theorem actual_derived_scoped_invocation_execution_safe (base : Machine) (response : Xsh.Values.IntValue) :
    ∃ principal selected,
      admitSource 0 actualScopedSource = .ok scopedUnit ∧
      decodeScopedFactsDocument 128 (sourceNameResolver scopedUnit) scopedFactsCodes = some (scopedDocument, scopedScopes) ∧
      deriveSelectedInvocation scopedUnit scopedDocument scopedScopes 0 0 = some selected ∧
      selected.arguments = [LiteralScalar.integer scopedFixtureArgument] ∧
      buildScopedEntry 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureOrdered [.bindLeft, .reflexive] 2
        scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok (scopedFixtureFunction principal) ∧
      generateScopedFunctionBody 128 scopedUnit 0 scopedFixtureNames scopedFixtureParameters
        (.variable scopedFixtureTypeVar) = .ok (scopedFixtureFunction principal).body ∧
      validateSourceScopedDecoded 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureNames
        scopedFixtureParameters [] (.variable scopedFixtureTypeVar) scopedFixtureOrdered [.bindLeft, .reflexive] 2
        scopedFixtureCandidate scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok principal ∧
      TypedMachine [] (fun _ => .ordinary) (fun _ => none)
        (invocationMachine base selected (scopedFixtureFunction principal)) ∧
      (∃ final, Execution (invocationMachine base selected (scopedFixtureFunction principal))
        (List.replicate 16 .internal) final ∧ final.control = .value (.scalar (.integer scopedFixtureArgument)) ∧
        final.stack = []) ∧
      (∀ final events fault, Execution (invocationMachine base selected (scopedFixtureFunction principal)) events final →
        final.control = .fault fault → ∃ issue, fault = .integer issue) ∧
      (∀ final events, Execution (invocationMachine base selected (scopedFixtureFunction principal)) events final →
        MachineTerminal final ∨ ∃ event next, Step final event next ∧ PermittedControl next.control) := by
  obtain ⟨principal, accepted⟩ := scoped_fixture_accepted
  have derived := actual_scoped_call_is_derived
  have published := scoped_document_publishes_fixture_scheme
  have certified := scoped_fixture_function_certified (invocationMachine base derivedScopedInvocation
    (scopedFixtureFunction principal)) principal accepted
  have typed := derived_invocation_machine_typed base scopedUnit scopedDocument scopedScopes 0 0 derivedScopedInvocation
    (scopedFixtureFunction principal) derived published certified
  obtain ⟨faults, progress⟩ := derived_invocation_execution_safe base scopedUnit scopedDocument scopedScopes 0 0
    derivedScopedInvocation (scopedFixtureFunction principal) response derived published certified
  exact ⟨principal, derivedScopedInvocation, actual_scoped_source_is_admitted, scoped_document_decodes, derived, rfl,
    scoped_function_entry_is_derived principal accepted, rfl, accepted, typed,
    checked_scoped_call_can_return_argument base scopedFixtureArgument principal accepted, faults, progress⟩

def scopedUnitCalling (argument : CallArgument) : SourceUnit :=
  { scopedUnit with declarations := [.function scopedFunction, .statement (.assert scopedAssert none)
    [(⟨0, 93, 9⟩, .call (.ident scopedFunctionName) [argument])] []] }

def scopedDocumentWith (change : ScopedCallDocument → ScopedCallDocument) : ScopedFactsDocument :=
  { scopedDocument with calls := scopedDocument.calls.map change }

def scopedDocumentTargeting (target : FunctionTarget) : ScopedFactsDocument :=
  { scopedDocument with functions := [target], calls := scopedDocument.calls.map fun call => { call with target := target } }

def literalArgument (text : String) : CallArgument := .positional (.literal (.integer text))

theorem derived_invocation_follows_the_source_literal :
    deriveSelectedInvocation (scopedUnitCalling (literalArgument "9")) scopedDocument scopedScopes 0 0 =
      some { derivedScopedInvocation with arguments := [LiteralScalar.integer ⟨9, by decide⟩] } := by
  decide +kernel

theorem derived_invocation_rejects_source_and_call_forgeries :
    deriveSelectedInvocation (scopedUnitCalling (.positional (.literal (.bool true)))) scopedDocument scopedScopes 0 0 = none ∧
    deriveSelectedInvocation (scopedUnitCalling (.positional (.ident scopedInput))) scopedDocument scopedScopes 0 0 = none ∧
    deriveSelectedInvocation (scopedUnitCalling (.positional (.literal (.string "7")))) scopedDocument scopedScopes 0 0 = none ∧
    deriveSelectedInvocation (scopedUnitCalling (literalArgument "99999999999999999999")) scopedDocument scopedScopes 0 0 = none ∧
    deriveSelectedInvocation (scopedUnitCalling (.named scopedInput (.literal (.integer "7")))) scopedDocument scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentWith fun call => { call with typeArguments := [(0, .primitive .boolean)] })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentWith fun call => { call with typeArguments := [] })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentWith fun call => { call with role := .value })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentWith fun call => { call with site := ⟨0, 93, 14⟩ })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentTargeting { scopedTarget with body := ⟨0, 19, 67⟩ })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentTargeting { scopedTarget with name := "other" })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentTargeting { scopedTarget with definition := 4294967296 })
      scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit (scopedDocumentWith fun call =>
      { call with target := { scopedTarget with definition := 3 } }) scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit { scopedDocument with functions := [] } scopedScopes 0 0 = none ∧
    deriveSelectedInvocation scopedUnit scopedDocument scopedScopes 0 1 = none ∧
    deriveSelectedInvocation scopedUnit scopedDocument scopedScopes 1 0 = none := by
  decide +kernel

theorem derived_invocation_follows_the_selected_target :
    deriveSelectedInvocation scopedUnit (scopedDocumentTargeting { scopedTarget with definition := 3 }) scopedScopes 0 0 =
      some { derivedScopedInvocation with declaration := ⟨⟨⟨3, by decide⟩⟩⟩ } := by
  decide +kernel

def boolInhabitant : List (Variable × MonoType) := [(scopedFixtureTypeVar, .primitive .boolean)]

theorem selection_checks_arity_and_literal_types :
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ scopedFixtureInhabitant [literalArgument "7"] =
      some derivedScopedInvocation ∧
    (selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ boolInhabitant [.positional (.literal (.bool true))]).map
      (fun selected => (selected.parameters, selected.result, selected.arguments)) =
      some (.argument .boolean .argumentsEmpty, .boolean, [LiteralScalar.boolean true]) ∧
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ boolInhabitant [literalArgument "7"] = none ∧
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ scopedFixtureInhabitant
      [.positional (.literal (.bool true))] = none ∧
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ scopedFixtureInhabitant [] = none ∧
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ scopedFixtureInhabitant
      [literalArgument "7", literalArgument "7"] = none ∧
    selectInvocation scopedFixtureScheme ⟨scopedFixtureInput⟩ [] [literalArgument "7"] = none := by
  decide +kernel

end Xsh.Semantics.Connected
