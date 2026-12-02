import Xsh.Semantics.Connected.MixedProjectionExecution
import Xsh.Conformance.Connected.CallerDocuments

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Conformance.Transport Xsh.Semantics.Environments

structure CallerEvidence where
  caller : FunctionTarget
  parameterCount : Nat
  result : MonoType
  callExpression : Nat
  callSite : SourceSite
  callResult : MonoType
  callee : FunctionTarget
  deriving DecidableEq

/-- Decode declaration and call sites, their checked types, and selected callee. -/
def decodeCallerEvidence (codes : ExchangeCodes) (functions : List FunctionTarget) : Option CallerEvidence := do
  let .array [.string callerId, .string callerSource, .string callerStart, .string callerLength,
      .string parameters, .string result, .string expression, .string callSource, .string callStart,
      .string callLength, .string callResult, .string calleeId] ← parseCodes codes | none
  let callerId := (← decodeHex32? callerId).val
  let some caller := functions.find? (fun target => target.definition == callerId) | none
  if caller.body = ⟨(← decodeHex32? callerSource).val, (← decodeHex32? callerStart).val,
      (← decodeHex32? callerLength).val⟩ then pure () else none
  let calleeId := (← decodeHex32? calleeId).val
  let some callee := functions.find? (fun target => target.definition == calleeId) | none
  let decodeGround : String → Option MonoType := fun value => match value with
    | "int" => some (.primitive .integer)
    | "bool" => some (.primitive .boolean)
    | "str" => some (.primitive .string)
    | "error" => some (.primitive .error)
    | "unit" => some (.primitive .unit)
    | _ => none
  pure ⟨caller, (← decodeHex32? parameters).val, ← decodeGround result,
    (← decodeHex32? expression).val,
    ⟨(← decodeHex32? callSource).val, (← decodeHex32? callStart).val, (← decodeHex32? callLength).val⟩,
    ← decodeGround callResult, callee⟩

def projectionCallerEvidence : CallerEvidence :=
  ⟨⟨1, "use_project", none, ⟨0, 63, 39⟩⟩, 0, .primitive .integer, 8, ⟨0, 65, 35⟩,
    .primitive .integer, ⟨0, "project", none, ⟨0, 20, 16⟩⟩⟩


set_option maxRecDepth 100000 in
theorem projection_caller_decodes :
    decodeCallerEvidence projectionCallerCodes projectionFunctions = some projectionCallerEvidence := by
  decide +kernel

end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments

structure CheckedCallerPlan where
  declaration : DeclarationId
  binder : BinderId
  arguments : List (Variable × MonoType)
  nodes : List Node
  result : MonoType

def CheckedCallerPlan.entry (plan : CheckedCallerPlan) : DeclarationId × Function :=
  (plan.declaration, ⟨[], [.evaluated (.call (.read plan.binder plan.arguments) plan.nodes)],
    ⟨[], .function .argumentsEmpty plan.result, []⟩, identity⟩)

/-- Build a no-argument caller only after matching its checker identity and
    type to the admitted source and validating its actual body expression. -/
def buildCheckedSingleCall (unit : SourceUnit) (functions : List FunctionTarget)
    (body : BodyDocument) (call : CallDocument) (evidence : CallerEvidence)
    (callerIndex : Nat) (targetBinder : BinderId) (variables : VariableResolver) : Except ValidationError CheckedCallerPlan := do
  let some (.function caller) := unit.declarations[callerIndex]? | throw .mismatch
  let some callerBinder := BinderId.decode? evidence.caller.definition | throw .mismatch
  let some scheme := schemeFromBody variables body | throw .mismatch
  let some arguments := argumentsFromCall variables body call | throw .mismatch
  if checksSourceFunctions unit functions && decide (evidence.caller ∈ functions) &&
      decide (targetSourceIdentity unit evidence.caller = some (caller.name, caller.bodySite)) &&
      decide (BinderId.decode? call.target.definition = some targetBinder) &&
      decide (evidence.callee = call.target) && decide (evidence.callExpression = call.expression) &&
      decide (evidence.callSite = call.site) && decide (evidence.parameterCount = 0) &&
      decide (evidence.result = evidence.callResult) && caller.parameters.isEmpty then pure () else throw .mismatch
  let some intName := sourceName unit.names "Int" | throw .unsupported
  let some boolName := sourceName unit.names "Bool" | throw .unsupported
  let some stringName := sourceName unit.names "Str" | throw .unsupported
  let some resultName := sourceName unit.names "Result" | throw .unsupported
  let some declared := caller.result | throw .unsupported
  if caller.kind = .pure ∧ annotation ⟨intName, boolName, stringName, resultName⟩ declared = some evidence.result
    then pure () else throw .mismatch
  let some targetName := sourceNameResolver unit call.target.body.source call.target.name | throw .mismatch
  let binding : Binding := ⟨targetName, targetBinder, .immutable, scheme⟩
  let result ← validatePublishedUnitCall 64 unit callerIndex functions [binding] identity targetName targetBinder
    scheme variables body call
  if result = evidence.callResult then pure () else throw .mismatch
  let [.expression (.call (.ident bodyName) sourceArguments)] := caller.body | throw .unsupported
  let some nodes := literalCallArguments sourceArguments | throw .unsupported
  let typed ← validatePublishedCall 64 [binding] identity targetName targetBinder scheme
    (.call (.ident bodyName) sourceArguments) nodes arguments
  if typed = evidence.result then pure () else throw .mismatch
  pure ⟨⟨callerBinder⟩, targetBinder, arguments, nodes, evidence.result⟩

end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

def CheckedCallerPlan.isMixed (plan : CheckedCallerPlan) : Bool :=
  match plan.nodes with
  | [.record [(field1, .integer value), (field2, .boolean flag)]] =>
    decide (plan.declaration = mixedCallerDeclaration ∧ plan.binder = mixedProjectBinder ∧
      plan.arguments = mixedArguments ∧ field1 = projectionAmount ∧ value = "7" ∧
      field2 = projectionEnabled ∧ flag = true ∧ plan.result = .primitive .integer)
  | _ => false

def mixedCallerBuildCheck : Bool :=
  match admitSource 0 projectionSource, decodeCallerEvidence projectionCallerCodes projectionFunctions with
  | .ok unit, some evidence =>
    match buildCheckedSingleCall unit projectionFunctions projectionBodyFacts projectionCallFacts
        evidence 1 mixedProjectBinder projectionVariables with
    | .ok plan => plan.isMixed
    | _ => false
  | _, _ => false

set_option maxRecDepth 100000 in
theorem builds_mixed_caller_shape : mixedCallerBuildCheck = true := by decide +kernel
theorem CheckedCallerPlan.mixed_entry (plan : CheckedCallerPlan) (checked : plan.isMixed = true) :
    plan.entry = (mixedCallerDeclaration, mixedCallerFunction) := by
  rcases plan with ⟨declaration, binder, arguments, nodes, result⟩
  cases nodes with
  | nil => simp [CheckedCallerPlan.isMixed] at checked
  | cons node rest =>
    cases rest with
    | cons next rest => simp [CheckedCallerPlan.isMixed] at checked
    | nil =>
      cases node with
      | record fields =>
        cases fields with
        | nil => simp [CheckedCallerPlan.isMixed] at checked
        | cons first rest =>
          cases first with
          | mk field1 node1 =>
            cases node1 with
            | integer value =>
              cases rest with
              | nil => simp [CheckedCallerPlan.isMixed] at checked
              | cons second rest =>
                cases second with
                | mk field2 node2 =>
                  cases node2 with
                  | boolean flag =>
                    cases rest with
                    | cons next rest => simp [CheckedCallerPlan.isMixed] at checked
                    | nil =>
                      simp only [CheckedCallerPlan.isMixed, decide_eq_true_eq] at checked
                      rcases checked with ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩
                      rfl
                  | _ => simp [CheckedCallerPlan.isMixed] at checked
            | _ => simp [CheckedCallerPlan.isMixed] at checked
      | _ => simp [CheckedCallerPlan.isMixed] at checked

def tableWithCheckedCaller (plan : CheckedCallerPlan) : FunctionTable := fun declaration =>
  if declaration = mixedProjectDeclaration then some (.function mixedProjectFunction)
  else if declaration = plan.entry.1 then some (.function plan.entry.2) else none

theorem mixed_plan_table (plan : CheckedCallerPlan)
    (entry : plan.entry = (mixedCallerDeclaration, mixedCallerFunction)) :
    tableWithCheckedCaller plan = mixedFunctions := by
  funext declaration
  simp only [tableWithCheckedCaller, mixedFunctions, entry]

theorem extract_checked_caller (admission : Except AdmissionFailure SourceUnit)
    (decoded : Option CallerEvidence) (build : SourceUnit → CallerEvidence → Except ValidationError CheckedCallerPlan)
    (checked : (match admission, decoded with
      | .ok unit, some evidence => match build unit evidence with | .ok plan => plan.isMixed | _ => false
      | _, _ => false) = true) :
    ∃ unit evidence plan, admission = .ok unit ∧ decoded = some evidence ∧
      build unit evidence = .ok plan ∧ plan.entry = (mixedCallerDeclaration, mixedCallerFunction) := by
  cases admission with
  | error failure => simp at checked
  | ok unit =>
    cases decoded with
    | none => simp at checked
    | some evidence =>
      cases built : build unit evidence with
      | error failure => simp [built] at checked
      | ok plan =>
        have shape : plan.isMixed = true := by simpa only [built] using checked
        exact ⟨unit, evidence, plan, rfl, rfl, built, plan.mixed_entry shape⟩

set_option maxRecDepth 100000 in
theorem checked_source_builds_executable_caller (base : Machine) :
    decodedProjectionFacts = some projectionFacts ∧
    ∃ unit evidence plan final,
      admitSource 0 projectionSource = .ok unit ∧
      decodeCallerEvidence projectionCallerCodes projectionFunctions = some evidence ∧
      buildCheckedSingleCall unit projectionFunctions projectionBodyFacts projectionCallFacts
        evidence 1 mixedProjectBinder projectionVariables = .ok plan ∧
      plan.entry = (mixedCallerDeclaration, mixedCallerFunction) ∧
      Execution {mixedInitialMachine base with functions := tableWithCheckedCaller plan}
        (List.replicate 20 .internal) final ∧
      final.control = .value mixedSeven ∧ final.stack = [] := by
  have checked := builds_mixed_caller_shape
  unfold mixedCallerBuildCheck at checked
  obtain ⟨unit, evidence, plan, admitted, decoded, built, entry⟩ :=
    extract_checked_caller (admitSource 0 projectionSource)
      (decodeCallerEvidence projectionCallerCodes projectionFunctions)
      (fun unit evidence => buildCheckedSingleCall unit projectionFunctions projectionBodyFacts projectionCallFacts
        evidence 1 mixedProjectBinder projectionVariables) checked
  obtain ⟨final, execution, value, stack⟩ := mixed_projection_executes base
  have table := mixed_plan_table plan entry
  have connected : Execution {mixedInitialMachine base with functions := tableWithCheckedCaller plan}
      (List.replicate 20 .internal) final := by simpa only [table, mixedInitialMachine] using execution
  exact ⟨rust_field_facts_decode_exactly, unit, evidence, plan, final, admitted, decoded, built, entry, connected, value, stack⟩

end Xsh.Semantics.Connected
