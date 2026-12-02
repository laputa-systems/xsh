import Xsh.Semantics.Connected.CoreEmbedding
import Xsh.Typing.Connected.Validate

namespace Xsh.Semantics.Connected

open Xsh.Foundation
open Xsh.Syntax
open Xsh.Syntax.Foundation
open Xsh.Semantics.Environments
open Xsh.Typing.Connected
open Xsh.Values

structure Function where
  parameters : List BinderId
  body : List StatementNode
  scheme : Scheme
  elaboration : Substitution


def runtimeMonotype : RuntimeType → Option MonoType
  | .unit => some (.primitive .unit)
  | .integer => some (.primitive .integer)
  | .boolean => some (.primitive .boolean)
  | .string => some (.primitive .string)
  | .error => some (.primitive .error)
  | .record row => (runtimeMonotype row).map MonoType.record
  | .rowEmpty => some .rowEmpty
  | .rowField name value tail => do
      some (.rowField name (← runtimeMonotype value) (← runtimeMonotype tail))
  | .argumentsEmpty => some .argumentsEmpty
  | .argument value tail => do
      some (.argument (← runtimeMonotype value) (← runtimeMonotype tail))
  | .result value failure => do
      some (.result (← runtimeMonotype value) (← runtimeMonotype failure))
  | .function arguments result => do
      some (.function (← runtimeMonotype arguments) (← runtimeMonotype result))
  | .schemeFunction => none
  | .nominal identity base => (runtimeMonotype base).map (.nominal identity)


def monoRuntime : MonoType → Option RuntimeType
  | .primitive .unit => some .unit
  | .primitive .integer => some .integer
  | .primitive .boolean => some .boolean
  | .primitive .string => some .string
  | .primitive .error => some .error
  | .record row => (monoRuntime row).map RuntimeType.record
  | .rowEmpty => some .rowEmpty
  | .rowField name value tail => do
      some (.rowField name (← monoRuntime value) (← monoRuntime tail))
  | .argumentsEmpty => some .argumentsEmpty
  | .argument value tail => do
      some (.argument (← monoRuntime value) (← monoRuntime tail))
  | .result value failure => do
      some (.result (← monoRuntime value) (← monoRuntime failure))
  | .function arguments result => do
      some (.function (← monoRuntime arguments) (← monoRuntime result))
  | .nominal identity base => (monoRuntime base).map (.nominal identity)
  | _ => none

def instantiateFunction (solution : Substitution) (scheme : Scheme)
    (arguments : List (Variable × MonoType)) :
    Option (RuntimeType × RuntimeType × List (Variable × MonoType)) := do
  if instantiationKeysValid scheme arguments && instantiationSortsValid solution arguments then pure () else none
  let substitution := schemeSubstitution scheme (witnessSubstitution arguments)
  if checksConstraints solution (scheme.requirements.map (mapConstraint substitution)) then pure () else none
  let .function parameters result := substitute solution (substitute substitution scheme.body) | none
  let parameterTypes ← monoRuntime parameters
  let resultType ← monoRuntime result
  some (parameterTypes, resultType, arguments.map fun (id, ty) => (id, substitute solution ty))

def ordinaryValue : Value → Bool
  | .schemeFunction _ _ => false
  | _ => true

def SignatureInstance (scheme : Scheme) (arguments result : RuntimeType) : Prop :=
  ∃ argumentType resultType substitution requirements,
    runtimeMonotype arguments = some argumentType ∧ runtimeMonotype result = some resultType ∧
    Instantiates scheme substitution (.function argumentType resultType) requirements ∧
    Solves requirements identity

inductive Callable where
  | function (body : Function)
  | resultOk
  | resultError
  | timeNow

abbrev FunctionTable := DeclarationId → Option Callable
def SchemeCallable (functions : FunctionTable) (declaration : DeclarationId) (scheme : Scheme) : Prop :=
  (∃ function, functions declaration = some (.function function) ∧ function.scheme = scheme) ∨
  (functions declaration = some .resultOk ∧
    ∀ captured arguments parameters result normalized,
      instantiateFunction captured scheme arguments = some (parameters, result, normalized) →
      ∃ success failure, parameters = .argument success .argumentsEmpty ∧ result = .result success failure) ∨
  (functions declaration = some .resultError ∧
    ∀ captured arguments parameters result normalized,
      instantiateFunction captured scheme arguments = some (parameters, result, normalized) →
      ∃ success failure, parameters = .argument failure .argumentsEmpty ∧ result = .result success failure) ∨
  (functions declaration = some .timeNow ∧
    ∀ captured arguments parameters result normalized,
      instantiateFunction captured scheme arguments = some (parameters, result, normalized) →
      parameters = .argumentsEmpty ∧ result = .integer)

mutual
  inductive ValueCallables (functions : FunctionTable) : Value → Prop where
    | scalar {value} : ValueCallables functions (.scalar value)
    | unit : ValueCallables functions .unit
    | validationError : ValueCallables functions .validationError
    | record {fields} : FieldCallables functions fields → ValueCallables functions (.record fields)
    | ok {value failureType} : ValueCallables functions value → ValueCallables functions (.ok value failureType)
    | error {value success} : ValueCallables functions value → ValueCallables functions (.error value success)
    | nominal {identity base value} : ValueCallables functions value → ValueCallables functions (.nominal identity base value)
    | scheme {declaration scheme} : SchemeCallable functions declaration scheme →
        ValueCallables functions (.schemeFunction declaration scheme)
    | functionOk {declaration success failure} : functions declaration = some .resultOk →
        ValueCallables functions (.function declaration (.argument success .argumentsEmpty) (.result success failure))
    | functionError {declaration success failure} : functions declaration = some .resultError →
        ValueCallables functions (.function declaration (.argument failure .argumentsEmpty) (.result success failure))
    | functionTime {declaration} : functions declaration = some .timeNow →
        ValueCallables functions (.function declaration .argumentsEmpty .integer)
    | instantiatedFunction {declaration parameters result captured arguments normalized function} :
        functions declaration = some (.function function) → WellSorted captured →
        instantiateFunction captured function.scheme arguments = some (parameters, result, normalized) →
        ValueCallables functions (.instantiatedFunction declaration parameters result captured arguments)
    | instantiatedOk {declaration success failure captured arguments} : functions declaration = some .resultOk →
        ValueCallables functions (.instantiatedFunction declaration (.argument success .argumentsEmpty)
          (.result success failure) captured arguments)
    | instantiatedError {declaration success failure captured arguments} : functions declaration = some .resultError →
        ValueCallables functions (.instantiatedFunction declaration (.argument failure .argumentsEmpty)
          (.result success failure) captured arguments)
    | instantiatedTime {declaration captured arguments} : functions declaration = some .timeNow →
        ValueCallables functions (.instantiatedFunction declaration .argumentsEmpty .integer captured arguments)

  inductive FieldCallables (functions : FunctionTable) : List (NameId × Value) → Prop where
    | nil : FieldCallables functions []
    | cons {name value rest} : ValueCallables functions value → FieldCallables functions rest →
        FieldCallables functions ((name, value) :: rest)
end

def instantiatedContractMatches (functions : FunctionTable) (declaration : DeclarationId)
    (parameters result : RuntimeType) (captured : Substitution) (arguments : List (Variable × MonoType)) : Bool :=
  match functions declaration with
  | some (.function function) =>
    match instantiateFunction captured function.scheme arguments with
    | some (actualParameters, actualResult, _) => decide (parameters = actualParameters ∧ result = actualResult)
    | none => false
  | some .resultOk =>
    match parameters, result with
    | .argument success .argumentsEmpty, .result actual _ => decide (success = actual)
    | _, _ => false
  | some .resultError =>
    match parameters, result with
    | .argument failure .argumentsEmpty, .result _ actual => decide (failure = actual)
    | _, _ => false
  | some .timeNow => decide (parameters = .argumentsEmpty ∧ result = .integer)
  | none => false

mutual
  def instantiatedContractsMatch (functions : FunctionTable) : Value → Bool
    | .record fields => instantiatedFieldContractsMatch functions fields
    | .ok value _ | .error value _ | .nominal _ _ value => instantiatedContractsMatch functions value
    | .instantiatedFunction declaration parameters result captured arguments =>
        instantiatedContractMatches functions declaration parameters result captured arguments
    | _ => true

  def instantiatedFieldContractsMatch (functions : FunctionTable) : List (NameId × Value) → Bool
    | [] => true
    | (_, value) :: rest => instantiatedContractsMatch functions value && instantiatedFieldContractsMatch functions rest
end

theorem instantiated_contract_rejects_wrong_signature (functions : FunctionTable) (declaration : DeclarationId)
    (parameters result : RuntimeType) (captured : Substitution) (arguments : List (Variable × MonoType))
    (function : Function) (actualParameters actualResult : RuntimeType) (normalized : List (Variable × MonoType))
    (found : functions declaration = some (.function function))
    (instantiated : instantiateFunction captured function.scheme arguments = some (actualParameters, actualResult, normalized))
    (wrong : parameters ≠ actualParameters ∨ result ≠ actualResult) :
    instantiatedContractMatches functions declaration parameters result captured arguments = false := by
  simp only [instantiatedContractMatches, found, instantiated, decide_eq_false_iff_not]
  intro both
  exact wrong.elim (fun different => different both.1) (fun different => different both.2)

mutual
  theorem value_callables_match_instantiated_contracts {functions : FunctionTable} {value : Value}
      (safe : ValueCallables functions value) : instantiatedContractsMatch functions value = true := by
    cases safe with
    | scalar | unit | validationError | scheme _ | functionOk _ | functionError _ | functionTime _ => rfl
    | record fields => exact field_callables_match_instantiated_contracts fields
    | ok inner | error inner | nominal inner =>
      simpa only [instantiatedContractsMatch] using value_callables_match_instantiated_contracts inner
    | instantiatedFunction found sorted instantiated =>
      simp [instantiatedContractsMatch, instantiatedContractMatches, found, instantiated]
    | instantiatedOk found | instantiatedError found | instantiatedTime found =>
      simp [instantiatedContractsMatch, instantiatedContractMatches, found]

  theorem field_callables_match_instantiated_contracts {functions : FunctionTable} {fields : List (NameId × Value)}
      (safe : FieldCallables functions fields) : instantiatedFieldContractsMatch functions fields = true := by
    cases safe with
    | nil => rfl
    | cons value rest =>
      simp [instantiatedFieldContractsMatch, value_callables_match_instantiated_contracts value,
        field_callables_match_instantiated_contracts rest]
end

end Xsh.Semantics.Connected
