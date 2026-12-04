import Xsh.Semantics.Connected.CompleteSourceTable
namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments

def mixedProjectBinder : BinderId := ⟨⟨0, by decide⟩⟩
def mixedCallerBinder : BinderId := ⟨⟨1, by decide⟩⟩
def mixedProjectName : NameId := ⟨⟨5, by decide⟩⟩
def mixedValueName : NameId := ⟨⟨6, by decide⟩⟩
def mixedCallerName : NameId := ⟨⟨8, by decide⟩⟩
def mixedProjectDeclaration : DeclarationId := ⟨mixedProjectBinder⟩
def mixedCallerDeclaration : DeclarationId := ⟨mixedCallerBinder⟩
def mixedVar0 : Variable := ⟨0, .value⟩
def mixedVar1 : Variable := ⟨1, .value⟩
def mixedRecordType : MonoType := .record (.rowField projectionAmount (.primitive .integer)
  (.rowField projectionEnabled (.primitive .boolean) .rowEmpty))
def mixedRuntimeRecord : RuntimeType := .record (.rowField projectionAmount .integer
  (.rowField projectionEnabled .boolean .rowEmpty))
def mixedProjectScheme : Scheme :=
  ⟨[mixedVar0, mixedVar1], .function (.argument (.variable mixedVar0) .argumentsEmpty) (.variable mixedVar1),
    [.field (.variable mixedVar0) projectionAmount (.variable mixedVar1)]⟩
def mixedArguments : List (Variable × MonoType) := [(mixedVar0, mixedRecordType), (mixedVar1, .primitive .integer)]
def mixedRecordNode : Node := .record [(projectionAmount, .integer "7"), (projectionEnabled, .boolean true)]
def mixedCallNode : Node := .call (.read mixedProjectBinder mixedArguments) [mixedRecordNode]
def mixedCallSource : Expr := .call (.ident mixedProjectName)
  [.positional (.record [.named projectionAmount (.literal (.integer "7")),
    .named projectionEnabled (.literal (.bool true))])]
def mixedGlobalBinding : Binding := ⟨mixedProjectName, mixedProjectBinder, .immutable, mixedProjectScheme⟩
def mixedProjectFunction : Function := ⟨[mixedProjectBinder],
  [.evaluated (.field (.read mixedProjectBinder []) projectionAmount)], mixedProjectScheme, identity⟩
def mixedCallerScheme : Scheme := ⟨[], .function .argumentsEmpty (.primitive .integer), []⟩
def mixedCallerFunction : Function := ⟨[], [.evaluated mixedCallNode], mixedCallerScheme, identity⟩

def mixedFunctions : FunctionTable := fun declaration =>
  if declaration = mixedProjectDeclaration then some (.function mixedProjectFunction)
  else if declaration = mixedCallerDeclaration then some (.function mixedCallerFunction) else none

def mixedGlobalCell : CellId := ⟨0, mixedProjectBinder⟩
def mixedGlobalValue : Value := .schemeFunction mixedProjectDeclaration mixedProjectScheme
def mixedGlobalEntry : StoreCell RuntimeType Value StoreTyped :=
  ⟨⟨.schemeFunction, mixedGlobalValue, StoreTyped.of_hasType (by decide)⟩, .immutable⟩
def mixedStore : Store := fun cell => if cell = mixedGlobalCell then some mixedGlobalEntry else none
def mixedGlobals : ActiveCells := bindActive emptyCells mixedProjectBinder mixedGlobalCell

def mixedInitialMachine (base : Machine) : Machine :=
  { booleanInitialMachine base with
    functions := mixedFunctions
    globals := mixedGlobals
    cells := mixedGlobals
    store := mixedStore
    control := .invoke (.instantiatedFunction mixedCallerDeclaration .argumentsEmpty .integer identity []) [] }

def mixedSourceArtifactMatches : Bool :=
  match admitSource 0 projectionSource with
  | .ok unit =>
    match unit.declarations with
    | [.function callee, .function caller, .statement _ _ _] =>
      match callee.body, caller.body, callee.parameters with
      | [.expression (.field (.ident readName) fieldName)],
        [.expression (.call (.ident called)
          [.positional (.record [.named amount (.literal (.integer text)),
            .named enabled (.literal (.bool flag))])])], [parameter] =>
        decide (callee.name = mixedProjectName ∧ caller.name = mixedCallerName ∧
          readName = mixedValueName ∧ parameter.name = mixedValueName ∧ fieldName = projectionAmount ∧
          called = mixedProjectName ∧ amount = projectionAmount ∧ enabled = projectionEnabled ∧ text = "7" ∧ flag = true ∧
          callee.kind = .pure ∧ caller.kind = .pure ∧ caller.parameters.isEmpty = true) &&
        match caller.result with
        | some (.named name) => decide (name.value = 0)
        | _ => false
      | _, _, _ => false
    | _ => false
  | .error _ => false

set_option maxRecDepth 100000 in
theorem mixed_source_and_checked_call_match : mixedSourceArtifactMatches = true ∧
    directProjectionCallCheck projectionCallFacts = true ∧
    schemeFromBody projectionVariables projectionBodyFacts = some mixedProjectScheme ∧
    argumentsFromCall projectionVariables projectionBodyFacts projectionCallFacts = some mixedArguments := by
  refine ⟨?_, shared_call_entry_authenticates_published_target_and_operations.1, ?_, ?_⟩
  · decide +kernel
  · rfl
  · rfl

set_option maxRecDepth 100000 in
theorem mixed_monomorphic_caller_is_checked :
    validatePublishedCall 64 [mixedGlobalBinding] identity mixedProjectName mixedProjectBinder mixedProjectScheme
      mixedCallSource [mixedRecordNode] mixedArguments = .ok (.primitive .integer) := by
  rfl

def mixedSeven : Value := .scalar (.integer scopedFixtureArgument)
def mixedRecord : Value := .record [(projectionAmount, mixedSeven),
  (projectionEnabled, .scalar (.boolean true))]

theorem mixed_caller_instantiates : instantiateFunction identity mixedCallerScheme [] =
    some (.argumentsEmpty, .integer, []) := by decide +kernel

theorem mixed_project_instantiates : instantiateFunction identity mixedProjectScheme mixedArguments =
    some (.argument mixedRuntimeRecord .argumentsEmpty, .integer, mixedArguments) := by decide +kernel

def mixedProjectFunctionWith (principal : Substitution) : Function :=
  { mixedProjectFunction with elaboration := principal }
def mixedFunctionsWith (principal : Substitution) : FunctionTable := fun declaration =>
  if declaration = mixedProjectDeclaration then some (.function (mixedProjectFunctionWith principal))
  else if declaration = mixedCallerDeclaration then some (.function mixedCallerFunction) else none
def mixedInitialMachineWith (base : Machine) (principal : Substitution) : Machine :=
  { mixedInitialMachine base with functions := mixedFunctionsWith principal }

theorem mixed_initial_store_callables (base : Machine) (principal : Substitution) :
    StoreCallables (mixedInitialMachineWith base principal).functions (mixedInitialMachineWith base principal).store := by
  intro cell entry present
  by_cases same : cell = mixedGlobalCell
  · subst cell
    simp [mixedInitialMachineWith, mixedInitialMachine, mixedStore] at present
    subst entry
    apply ValueCallables.scheme
    apply Or.inl
    refine ⟨mixedProjectFunctionWith principal, ?_, rfl⟩
    simp [mixedInitialMachineWith, mixedFunctionsWith]
  · simp [mixedInitialMachineWith, mixedInitialMachine, mixedStore, same] at present

theorem mixed_record_callables (functions : FunctionTable) : ValueCallables functions mixedRecord := by
  exact .record (.cons .scalar (.cons .scalar .nil))


set_option maxRecDepth 100000 in
theorem mixed_projection_executes_with_callables (base : Machine) (principal : Substitution) :
    ∃ final, Execution (mixedInitialMachineWith base principal) (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] ∧
      StoreCallables final.functions final.store := by
  let initial := mixedInitialMachineWith base principal
  let callerFrame := Frame.caller initial.cells initial.activation initial.solution .integer
  let outerSolution := compose identity (compose (schemeSubstitution mixedCallerScheme (witnessSubstitution [])) identity)
  let outer := {initial with
    cells := withGlobals emptyCells initial.globals
    activation := initial.nextActivation
    nextActivation := initial.nextActivation + 1
    solution := outerSolution
    stack := [callerFrame]}
  let projectTarget := Value.instantiatedFunction mixedProjectDeclaration
    (.argument mixedRuntimeRecord .argumentsEmpty) .integer outer.solution mixedArguments
  let callState := {outer with stack := .tailValue :: outer.stack}
  let passed := ((bindParameters callState.nextActivation (mixedProjectFunctionWith principal).parameters [mixedRecord]
    (.argument mixedRuntimeRecord .argumentsEmpty) callState.store).toOption).get (by rfl)
  let innerFrame := Frame.caller callState.cells callState.activation callState.solution .integer
  let inner := {callState with
    cells := withGlobals passed.1 callState.globals
    store := passed.2
    activation := callState.nextActivation
    nextActivation := callState.nextActivation + 1
    solution := compose callState.solution (compose (schemeSubstitution mixedProjectScheme
      (witnessSubstitution mixedArguments)) principal)
    stack := innerFrame :: callState.stack}
  let afterProject := {callState with
    store := passed.2
    nextActivation := callState.nextActivation + 1}
  let final := {afterProject with
    cells := initial.cells
    activation := initial.activation
    solution := initial.solution
    control := .value mixedSeven
    stack := []}
  have finalSafe : StoreCallables final.functions final.store := by
    have initialSafe := mixed_initial_store_callables base principal
    have binding : bindParameters callState.nextActivation (mixedProjectFunctionWith principal).parameters [mixedRecord]
        (.argument mixedRuntimeRecord .argumentsEmpty) callState.store = .ok (passed.1, passed.2) := by rfl
    have stored := parameter_binding_preserves_callables (mixedFunctionsWith principal) callState.nextActivation
      (mixedProjectFunctionWith principal).parameters [mixedRecord] (.argument mixedRuntimeRecord .argumentsEmpty)
      callState.store passed.2 passed.1 initialSafe (by
        intro value member
        simp only [List.mem_singleton] at member
        subst value
        exact mixed_record_callables _) binding
    exact stored
  refine ⟨final, ?_, rfl, rfl, finalSafe⟩
  refine .next (Step.callFunction initial mixedCallerDeclaration [] .argumentsEmpty .integer identity [] []
    mixedCallerFunction emptyCells initial.store rfl mixed_caller_instantiates rfl (by simp)) ?_
  refine .next (Step.evaluateTail outer mixedCallNode) ?_
  refine .next (Step.callStart {outer with stack := .tailValue :: outer.stack}
    (.read mixedProjectBinder mixedArguments) [mixedRecordNode]) ?_
  refine .next (Step.readFunction {outer with stack := .callTarget [mixedRecordNode] :: .tailValue :: outer.stack}
    mixedProjectBinder mixedArguments mixedProjectDeclaration mixedProjectScheme
    (.argument mixedRuntimeRecord .argumentsEmpty) .integer mixedArguments rfl mixed_project_instantiates) ?_
  refine .next (Step.callFirstArgument {outer with stack := .tailValue :: outer.stack} projectTarget mixedRecordNode []) ?_
  refine .next (Step.recordStart {outer with stack := Frame.callArguments projectTarget [] [] :: .tailValue :: outer.stack}
    projectionAmount (.integer "7") [(projectionEnabled, .boolean true)]) ?_
  refine .next (Step.integer {outer with stack := (Frame.recordFields [] projectionAmount [(projectionEnabled, .boolean true)] ::
      Frame.callArguments projectTarget [] [] :: Frame.tailValue :: outer.stack)} "7" scopedFixtureArgument (by decide)) ?_
  refine .next (Step.recordNext {outer with stack := Frame.callArguments projectTarget [] [] :: .tailValue :: outer.stack}
    [] projectionAmount projectionEnabled mixedSeven (.boolean true) []) ?_
  refine .next (Step.boolean {outer with stack := (Frame.recordFields [(projectionAmount, mixedSeven)] projectionEnabled [] ::
      Frame.callArguments projectTarget [] [] :: Frame.tailValue :: outer.stack)} true) ?_
  refine .next (Step.recordFinish {outer with stack := Frame.callArguments projectTarget [] [] :: .tailValue :: outer.stack}
    [(projectionAmount, mixedSeven)] projectionEnabled (.scalar (.boolean true))) ?_
  refine .next (Step.callArgumentsComplete callState projectTarget mixedRecord []) ?_
  refine .next (Step.callFunction callState mixedProjectDeclaration [mixedRecord]
    (.argument mixedRuntimeRecord .argumentsEmpty) .integer outer.solution mixedArguments mixedArguments
    (mixedProjectFunctionWith principal) passed.1 passed.2 rfl mixed_project_instantiates rfl (by simp [mixedRecord, mixedSeven, instantiatedContractsMatch, instantiatedFieldContractsMatch])) ?_
  refine .next (Step.evaluateTail inner (.field (.read mixedProjectBinder []) projectionAmount)) ?_
  refine .next (Step.fieldStart {inner with stack := .tailValue :: inner.stack} (.read mixedProjectBinder []) projectionAmount) ?_
  refine .next (Step.read {inner with stack := .field projectionAmount :: .tailValue :: inner.stack}
    mixedProjectBinder [] mixedRecord rfl rfl) ?_
  refine .next (Step.fieldValue {inner with stack := .tailValue :: inner.stack} projectionAmount
    [(projectionAmount, mixedSeven), (projectionEnabled, .scalar (.boolean true))] mixedSeven (by rfl)) ?_
  refine .next (Step.tailValue inner mixedSeven) ?_
  refine .next (Step.completedToCaller {inner with stack := callState.stack} mixedSeven callState.cells callState.activation callState.solution .integer (by decide)) ?_
  refine .next (Step.tailValue {afterProject with stack := outer.stack} mixedSeven) ?_
  exact .next (Step.completedToCaller {afterProject with stack := []} mixedSeven initial.cells initial.activation initial.solution .integer (by decide)) (.done _)

theorem mixed_projection_executes_with (base : Machine) (principal : Substitution) :
    ∃ final, Execution (mixedInitialMachineWith base principal) (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] := by
  obtain ⟨final, execution, value, stack, _⟩ := mixed_projection_executes_with_callables base principal
  exact ⟨final, execution, value, stack⟩


theorem mixed_projection_executes (base : Machine) :
    ∃ final, Execution (mixedInitialMachine base) (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] := by
  have table : mixedFunctionsWith identity = mixedFunctions := by
    funext declaration
    simp [mixedFunctionsWith, mixedFunctions, mixedProjectFunctionWith, mixedProjectFunction]
  simpa only [mixedInitialMachineWith, mixedInitialMachine, table] using
    mixed_projection_executes_with base identity

theorem mixed_caller_has_source_type :
    ExpressionHasType [mixedGlobalBinding] identity mixedCallSource (.primitive .integer) :=
  validated_published_call_has_source_type 64 [mixedGlobalBinding] identity mixedProjectName
    mixedProjectBinder mixedProjectScheme mixedCallSource [mixedRecordNode] mixedArguments
    (.primitive .integer) mixed_monomorphic_caller_is_checked

theorem mixed_initial_store_contracts (base : Machine) :
    AuthenticatedMembership.StoreContracts (mixedInitialMachine base).functions (mixedInitialMachine base).store := by
  intro cell entry present
  by_cases same : cell = mixedGlobalCell
  · subst cell
    simp [mixedInitialMachine, mixedStore] at present
    subst entry
    rfl
  · simp [mixedInitialMachine, mixedStore, same] at present

theorem checked_mixed_projection_runs (base : Machine) :
    decodedProjectionFacts = some projectionFacts ∧
    projectionSchemeChecksFor projectionFunctions projectionBodyFacts projectionCallFacts = true ∧
    mixedSourceArtifactMatches = true ∧
    schemeFromBody projectionVariables projectionBodyFacts = some mixedProjectScheme ∧
    argumentsFromCall projectionVariables projectionBodyFacts projectionCallFacts = some mixedArguments ∧
    ExpressionHasType [mixedGlobalBinding] identity mixedCallSource (.primitive .integer) ∧
    ∃ final, Execution (mixedInitialMachine base) (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] ∧
      AuthenticatedMembership.StoreContracts final.functions final.store := by
  obtain ⟨final, run, result, stack⟩ := mixed_projection_executes base
  exact ⟨rust_field_facts_decode_exactly, admitted_projection_scheme_matches_rust_facts,
    mixed_source_and_checked_call_match.1, mixed_source_and_checked_call_match.2.2.1,
    mixed_source_and_checked_call_match.2.2.2, mixed_caller_has_source_type,
    final, run, result, stack,
    AuthenticatedMembership.execution_preserves_store_contracts run (mixed_initial_store_contracts base)⟩

end Xsh.Semantics.Connected
