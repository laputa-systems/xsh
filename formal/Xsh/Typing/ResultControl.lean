import Xsh.Typing.Assignability

/-! Static result-control rules for checked operand types. A lexical capture
    abstracts the common type-checking context of a `try` body or retry
    attempt. This fragment does not select runtime boundaries, infer callable
    signatures, compute a capture's combined error type, or model narrowing. -/
namespace Xsh.Typing.ResultControl

open Xsh.Core
open Xsh.Typing.Assignability (fits)

abbrev Ty := ValueType String

inductive Diagnostic where
  | assertCondition | assertMessage | dynamicBoundary | effectViolation
  | tryResult | tryContext | tryError
  | resultFallback | fallbackBlockResult | fallbackBlockParams | typeMismatch
  deriving DecidableEq, Repr

def Diagnostic.code : Diagnostic → String
  | .assertCondition => "check.assert-condition"
  | .assertMessage => "check.assert-message"
  | .dynamicBoundary => "check.dynamic-boundary"
  | .effectViolation => "check.effect-violation"
  | .tryResult => "check.try-result"
  | .tryContext => "check.try-context"
  | .tryError => "check.try-error"
  | .resultFallback => "check.result-fallback"
  | .fallbackBlockResult => "check.fallback-block-result"
  | .fallbackBlockParams => "check.fallback-block-params"
  | .typeMismatch => "check.type-mismatch"

structure Judgment where
  value : Option Ty
  diagnostics : List Diagnostic
  deriving DecidableEq

/-- A checked callable has a declared result error type if it returns Result.
    For a proc, `allowsError` includes an already resolved inferred grant. -/
inductive Context where
  | script | capture
  | pureFunction (errorType : Option Ty)
  | procedure (allowsError : Bool) (errorType : Option Ty)

def Context.targetError : Context → Option Ty
  | .pureFunction errorType | .procedure _ errorType => errorType
  | _ => none

def Context.effectErrors : Context → List Diagnostic
  | .procedure false _ => [.effectViolation]
  | _ => []

def Context.contextErrors : Context → List Diagnostic
  | .pureFunction none | .procedure false none => [.tryContext]
  | _ => []

def checkQuestion (context : Context) (operand : Ty) : Judgment :=
  match operand with
  | .primitive .any => ⟨none, [.dynamicBoundary]⟩
  | .result payload error =>
    let effect := context.effectErrors
    match context with
    | .capture => ⟨some payload, []⟩
    | _ =>
      let expected := context.targetError.getD (.primitive .error)
      if error == .primitive .any && expected != .primitive .any then
        ⟨some payload, effect ++ [.dynamicBoundary]⟩
      else
        let incompatible := context.targetError.any fun target => !fits "ProcessError" error target
        ⟨some payload, effect ++ context.contextErrors ++ (if incompatible then [.tryError] else [])⟩
  | _ => ⟨none, context.effectErrors ++ [.tryResult]⟩

def checkAssert (context : Context) (condition : Ty) (message : Option Ty) : Judgment :=
  let failure := checkQuestion context (.result (.primitive .unit) (.errorFamily "AssertionError"))
  let conditionErrors :=
    match condition with
    | .primitive .boolean => []
    | .primitive .any => [Diagnostic.dynamicBoundary]
    | _ => [Diagnostic.assertCondition]
  let messageErrors := if message.any (· != .primitive .string) then [.assertMessage] else []
  ⟨some (.primitive .unit), failure.diagnostics ++ conditionErrors ++ messageErrors⟩

inductive HandlerParameter where
  | explicit (count : Nat)
  | implicit (used : Bool)

def HandlerParameter.accepted : HandlerParameter → Bool
  | .explicit count => count == 1
  | .implicit used => used

inductive FallbackTail where
  | expression (type : Ty)
  | handler (parameter : HandlerParameter) (type : Ty)

def checkFallback (left : Ty) (tail : FallbackTail) : Judgment :=
  let compare (payload actual : Ty) : List Diagnostic :=
    if fits "ProcessError" actual payload then [] else [.typeMismatch]
  match tail with
  | .expression right =>
    match left with
    | .result payload _ | .optional payload => ⟨some payload, compare payload right⟩
    | _ => ⟨none, [.resultFallback]⟩
  | .handler parameter body =>
    let params := if parameter.accepted then [] else [Diagnostic.fallbackBlockParams]
    match left with
    | .result payload _ =>
      -- A projected handler checks a concrete tail expectation and then the
      -- handler result. Unit-like expectations are checked only at the latter.
      let resultErrors := compare payload body
      let tailErrors := match payload with
        | .primitive .unit | .result (.primitive .unit) _ => []
        | _ => resultErrors
      ⟨some payload, params ++ tailErrors ++ resultErrors⟩
    | _ => ⟨none, params ++ [.fallbackBlockResult]⟩

/-- A handler's parameter type is the Result's error type. An ordinary
    expression fallback has no handler binding. -/
def handlerInput (left : Ty) : Option Ty :=
  match left with
  | .result _ error => some error
  | _ => none

theorem capture_uses_payload (payload error : Ty) :
    checkQuestion .capture (.result payload error) = ⟨some payload, []⟩ := rfl

theorem concrete_result_control_verdicts :
    (checkAssert .script (.primitive .boolean) none).diagnostics = [] ∧
    (checkAssert .script (.primitive .integer) (some (.primitive .integer))).diagnostics =
      [.assertCondition, .assertMessage] ∧
    (checkFallback (.optional (.primitive .integer))
      (.handler (.explicit 1) (.primitive .integer))).diagnostics = [.fallbackBlockResult] ∧
    (checkFallback (.result (.primitive .integer) (.primitive .error))
      (.handler (.implicit false) (.primitive .integer))).diagnostics = [.fallbackBlockParams] ∧
    (checkQuestion (.pureFunction (some (.primitive .error)))
      (.result (.primitive .integer) (.errorFamily "LocalError"))).diagnostics = [] ∧
    (checkQuestion (.pureFunction (some (.errorFamily "OtherError")))
      (.result (.primitive .integer) (.errorFamily "LocalError"))).diagnostics = [.tryError] := by decide +kernel

end Xsh.Typing.ResultControl
