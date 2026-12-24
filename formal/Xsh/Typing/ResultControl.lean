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
  | tryResult | tryContext | tryError | retryPattern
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
  | .retryPattern => "check.retry-pattern"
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

/-- Every context may propagate. Outside a `Result` return the failure leaves
    the function the way a proc declared `-> T` fails, a pure function
    included, so no context rejects `?` for its return type; only a declared
    effect clause without `error` does (`effectErrors`). -/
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
        ⟨some payload, effect ++ (if incompatible then [.tryError] else [])⟩
  | .optional _ | .primitive .null => ⟨none, context.effectErrors ++ [.tryResult]⟩
  -- `?` on a plain value is the value: it cannot fail.
  | plain => ⟨some plain, []⟩

/-- Control positions propagate only through grouping and the operands of
    logical operators. An ordinary child (including a call argument or a
    comparison operand) is a value position even within a condition. -/
inductive ConditionPosition where
  | control | value
  deriving DecidableEq

inductive ConditionChild where
  | group | logical | ordinary

def ConditionPosition.descend (position : ConditionPosition) : List ConditionChild → ConditionPosition
  | [] => position
  | .group :: rest | .logical :: rest => position.descend rest
  | .ordinary :: rest => ConditionPosition.value.descend rest

/-- This is the implicit propagation pass, before the enclosing condition
    checks its final type. Only a checked Result[Bool] in a control position
    is consumed; a Result in a value position remains data. -/
def conditionPropagates (position : ConditionPosition) (operand : Ty) : Bool :=
  match position, operand with
  | .control, .result (.primitive .boolean) _ => true
  | _, _ => false

def checkImplicitCondition (context : Context) (position : ConditionPosition) (operand : Ty) : Judgment :=
  if conditionPropagates position operand then
    ⟨some (.primitive .boolean), context.effectErrors⟩
  else ⟨some operand, []⟩

theorem ordinary_condition_child_is_data (position : ConditionPosition) :
    position.descend [.ordinary] = .value := rfl

theorem logical_children_keep_control (position : ConditionPosition) :
    position.descend [.group, .logical, .logical] = position := rfl

theorem implicit_condition_result_bool_needs_error (error : Ty) :
    checkImplicitCondition (.procedure false none) .control (.result (.primitive .boolean) error) =
      ⟨some (.primitive .boolean), [.effectViolation]⟩ := rfl

theorem implicit_condition_data_is_unchanged (context : Context) (operand : Ty) :
    checkImplicitCondition context .value operand = ⟨some operand, []⟩ := rfl

theorem implicit_condition_result_status_is_unchanged (context : Context) (error : Ty) :
    checkImplicitCondition context .control (.result (.primitive .status) error) =
      ⟨some (.result (.primitive .status) error), []⟩ := rfl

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
    match left, right with
    -- `source ?? null` keeps the value and puts null in place of the error,
    -- unless the value could already be null or there is no value to keep.
    | .result payload _, .primitive .null =>
      match payload with
      | .optional _ | .primitive .null | .primitive .any | .primitive .unit => ⟨some payload, compare payload right⟩
      | present => ⟨some (.optional present), []⟩
    | .result payload _, _ | .optional payload, _ => ⟨some payload, compare payload right⟩
    | .primitive .any, _ | .primitive .null, _ => ⟨none, [.resultFallback]⟩
    -- A plain value is the value; the fallback is checked but never evaluated.
    | plain, _ => ⟨some plain, compare plain right⟩
  | .handler parameter body =>
    let params := if parameter.accepted then [] else [Diagnostic.fallbackBlockParams]
    -- A projected handler checks a concrete tail expectation and then the
    -- handler result. Unit-like expectations are checked only at the latter.
    let handled (payload : Ty) : Judgment :=
      let resultErrors := compare payload body
      let tailErrors := match payload with
        | .primitive .unit | .result (.primitive .unit) _ => []
        | _ => resultErrors
      ⟨some payload, params ++ tailErrors ++ resultErrors⟩
    match left with
    | .result payload _ => handled payload
    | .optional _ | .primitive .any | .primitive .null => ⟨none, params ++ [.fallbackBlockResult]⟩
    -- A plain value's handler never runs; it is checked as the handler of a
    -- `Result[T, Error]` would be.
    | plain => handled plain

theorem unit_fallback_checks_the_result_once :
    (checkFallback (.result (.primitive .unit) (.primitive .error))
      (.handler (.explicit 1) (.primitive .integer))).diagnostics = [.typeMismatch] := by decide +kernel

theorem wrapped_unit_fallback_checks_the_result_once :
    (checkFallback (.result (.result (.primitive .unit) (.primitive .error)) (.primitive .error))
      (.handler (.explicit 1) (.primitive .integer))).diagnostics = [.typeMismatch] := by decide +kernel

/-- A handler's parameter type is the Result's error type, `Error` for a plain
    value. An ordinary expression fallback has no handler binding. -/
def handlerInput (left : Ty) : Option Ty :=
  match left with
  | .result _ error => some error
  | .optional _ | .primitive .any | .primitive .null => none
  | _ => some (.primitive .error)

/-- `?` and `??` on a value that is neither a `Result`, an `Optional`, nor
    dynamic are that value, and accepted in every context. -/
theorem plain_value_is_its_own_success :
    checkQuestion (.pureFunction none) (.primitive .integer) = ⟨some (.primitive .integer), []⟩ ∧
    checkFallback (.primitive .integer) (.expression (.primitive .integer)) =
      ⟨some (.primitive .integer), []⟩ ∧
    (checkFallback (.primitive .integer) (.expression (.primitive .string))).diagnostics = [.typeMismatch] ∧
    checkFallback (.primitive .integer) (.handler (.explicit 1) (.primitive .integer)) =
      ⟨some (.primitive .integer), []⟩ ∧
    (checkQuestion .script (.optional (.primitive .integer))).diagnostics = [.tryResult] := by decide +kernel

/-- `source ?? null` is the value or null, and never loses a null that the
    value already had. -/
theorem null_fallback_keeps_the_value (error : Ty) :
    checkFallback (.result (.primitive .integer) error) (.expression (.primitive .null)) =
      ⟨some (.optional (.primitive .integer)), []⟩ ∧
    (checkFallback (.result (.optional (.primitive .integer)) error) (.expression (.primitive .null))).value =
      some (.optional (.primitive .integer)) ∧
    (checkFallback (.optional (.primitive .integer)) (.expression (.primitive .null))).diagnostics =
      [.typeMismatch] := ⟨rfl, rfl, by decide +kernel⟩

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

/-- The type of an ordinary checked retry after its attempt and error boundary
    are checked. This does not infer or join the attempt's error type. -/
def retryResultType (attemptError tail : Ty) : Ty :=
  match tail with
  | .result .. => tail
  | _ => .result tail attemptError

theorem retry_result_tail_keeps_its_types (attemptError success failure : Ty) :
    retryResultType attemptError (.result success failure) = .result success failure := rfl

theorem retry_plain_tail_uses_attempt_error (attemptError tail : Ty)
    (plain : ∀ success failure, tail ≠ .result success failure) :
    retryResultType attemptError tail = .result tail attemptError := by
  cases tail <;> try rfl
  exact (plain _ _ rfl).elim

/-- A checked try capture adds an outer Result even when its ordinary tail
    is itself a Result value. The boundary's error type is already checked. -/
def captureResultType (boundaryError tail : Ty) : Ty :=
  .result tail boundaryError

theorem capture_result_type (boundaryError tail : Ty) :
    captureResultType boundaryError tail = .result tail boundaryError := rfl

theorem capture_and_retry_result_tail_types (boundaryError success failure : Ty) :
    captureResultType boundaryError (.result success failure) =
      .result (.result success failure) boundaryError ∧
    retryResultType boundaryError (.result success failure) =
      .result success failure := ⟨rfl, rfl⟩

mutual
  /-- The retry selector's shape check, independent of ordinary pattern
      typing and non-binding checks. Report each forbidden outer node; only
      groups and alternatives are traversed by this pass. -/
  def retrySelectionDiagnostics : Xsh.Syntax.Pattern → List Diagnostic
    | .group inner => retrySelectionDiagnostics inner
    | .alternation members => retrySelectionMembers members
    | .literal _ | .record _ _ | .list _ _ | .tuple _ | .constructor _ _ =>
      [.retryPattern]
    | _ => []

  def retrySelectionMembers : List Xsh.Syntax.Pattern → List Diagnostic
    | [] => []
    | member :: rest => retrySelectionDiagnostics member ++ retrySelectionMembers rest
end

theorem retry_selection_group_preserves_findings (inner : Xsh.Syntax.Pattern) :
    retrySelectionDiagnostics (.group inner) = retrySelectionDiagnostics inner := rfl

theorem retry_selection_members_append (first second : List Xsh.Syntax.Pattern) :
    retrySelectionMembers (first ++ second) =
      retrySelectionMembers first ++ retrySelectionMembers second := by
  induction first with
  | nil => rfl
  | cons head tail ih => simp [retrySelectionMembers, ih, List.append_assoc]

theorem retry_selection_alternation_preserves_multiplicity (first second : List Xsh.Syntax.Pattern) :
    retrySelectionDiagnostics (.alternation (first ++ second)) =
      retrySelectionDiagnostics (.alternation first) ++
      retrySelectionDiagnostics (.alternation second) :=
  retry_selection_members_append first second

end Xsh.Typing.ResultControl
