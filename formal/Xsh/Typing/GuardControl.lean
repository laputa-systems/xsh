import Xsh.Typing.Assignability

/-! SPEC §8.6 for concrete guard operands and ordinary lexical transfers.
    Inference and narrowing supply the checked operand type. The flow fragment
    represents sequences, conditional branches, and local transfers. It leaves
    match exhaustiveness, cleanup execution, and stream stages to their own rules. -/
namespace Xsh.Typing.GuardControl

open Xsh.Core
open Xsh.Typing.Assignability (fits)

abbrev Ty := ValueType String

inductive Diagnostic where
  | ifCondition | dynamicBoundary | guardBinding | guardFallthrough
  | blockParams | handlerBlockParams | typeMismatch
  | irrefutablePatternCondition | loopControl | deferControlFlow | returnOutsideCallable | unresolvedName
  deriving DecidableEq

def Diagnostic.code : Diagnostic → String
  | .ifCondition => "check.if-condition"
  | .dynamicBoundary => "check.dynamic-boundary"
  | .guardBinding => "check.guard-binding"
  | .guardFallthrough => "check.guard-fallthrough"
  | .blockParams => "check.block-params"
  | .handlerBlockParams => "check.handler-block-params"
  | .typeMismatch => "check.type-mismatch"
  | .irrefutablePatternCondition => "check.irrefutable-pattern-condition"
  | .loopControl => "check.loop-control"
  | .deferControlFlow => "check.defer-control-flow"
  | .returnOutsideCallable => "check.return-outside-callable"
  | .unresolvedName => "check.unresolved-name"

inductive Scope where
  | block | loop | callable | cleanup
  deriving DecidableEq

/-- Frame index of the nearest loop within the current callable and cleanup. -/
def loopTarget : List Scope → Option Nat
  | [] | .callable :: _ | .cleanup :: _ => none
  | .loop :: _ => some 0
  | .block :: outer => (loopTarget outer).map Nat.succ

/-- Was the first relevant scope a cleanup rather than a loop or callable? -/
def loopBlockedByCleanup : List Scope → Bool
  | .block :: outer => loopBlockedByCleanup outer
  | .cleanup :: _ => true
  | _ => false

/-- Returning can cross blocks and loops, but stops at the nearest callable
    or deferred cleanup. -/
def returnBlockedByCleanup : List Scope → Bool
  | [] | .callable :: _ => false
  | .cleanup :: _ => true
  | .block :: outer | .loop :: outer => returnBlockedByCleanup outer

inductive Transfer where
  | returnValue | breakLoop | continueLoop

def checkTransfer (scopes : List Scope) : Transfer → List Diagnostic
  | .returnValue =>
    (if scopes.contains .callable then [] else [.returnOutsideCallable]) ++
    (if returnBlockedByCleanup scopes then [.deferControlFlow] else [])
  | .breakLoop | .continueLoop =>
    if (loopTarget scopes).isSome then []
    else if loopBlockedByCleanup scopes then [.deferControlFlow] else [.loopControl]

inductive Flow where
  | ordinary
  | exitScript
  | transfer (kind : Transfer)
  | seq (first next : Flow)
  | branch (literal : Option Bool) (yes no : Flow)

def definitelyExits (scopes : List Scope) : Flow → Bool
  | .ordinary => false
  | .exitScript => true
  | .transfer kind => (checkTransfer scopes kind).isEmpty
  | .seq first next => definitelyExits scopes first || definitelyExits scopes next
  | .branch (some true) yes _ => definitelyExits scopes yes
  | .branch (some false) _ no => definitelyExits scopes no
  | .branch none yes no => definitelyExits scopes yes && definitelyExits scopes no

def checkFallthrough (scopes : List Scope) (flow : Flow) : List Diagnostic :=
  if definitelyExits scopes flow then [] else [.guardFallthrough]

/-- The condition type is the checked control operand after any implicit
    propagation. The branch diagnostics belong to ordinary statement checking. -/
def checkGuard (scopes : List Scope) (condition : Ty) (parameters : Nat)
    (failure : Flow) : List Diagnostic :=
  let conditionErrors :=
    match condition with
    | .primitive .boolean | .primitive .status => []
    | .primitive .any => [Diagnostic.dynamicBoundary]
    | _ => [Diagnostic.ifCondition]
  conditionErrors ++ (if parameters == 0 then [] else [.blockParams]) ++
    checkFallthrough scopes failure

def bindingPayload : Ty → Option Ty
  | .optional payload | .result payload _ => some payload
  | _ => none

def checkGuardLet (scopes : List Scope) (subject : Ty) (annotation : Option Ty)
    (parameters : Nat) (failure : Flow) : List Diagnostic :=
  let payload := bindingPayload subject
  let bindingErrors := if payload.isNone then [Diagnostic.guardBinding] else []
  let actual := payload.getD subject
  let annotationErrors :=
    if annotation.any (fun declared => !fits "ProcessError" actual declared) then [.typeMismatch] else []
  let falls := checkFallthrough scopes failure
  let handlerErrors :=
    match subject with
    | .optional _ => if parameters == 0 then falls else [.blockParams]
    | _ => (if parameters > 1 then [Diagnostic.handlerBlockParams] else []) ++ falls
  bindingErrors ++ annotationErrors ++ handlerErrors

/-- A binding is visible only on its own continuation. A named error
    binding, if present, is local to the failure block. -/
inductive BindingRegion where
  | continuation | failure
  deriving DecidableEq

def checkBindingAccess (bound used : BindingRegion) : List Diagnostic :=
  if bound == used then [] else [.unresolvedName]

theorem guard_bindings_stay_in_own_region :
    checkBindingAccess .continuation .failure = [.unresolvedName] ∧
    checkBindingAccess .failure .continuation = [.unresolvedName] := ⟨rfl, rfl⟩

/-- An irrefutable pattern over an Optional receives the present payload.
    A refutable pattern receives the subject as written. -/
def patternSubject (subject : Ty) (irrefutable : Bool) : Ty :=
  match subject, irrefutable with
  | .optional payload, true => payload
  | _, _ => subject

def checkPattern (subject : Ty) (irrefutable : Bool) : List Diagnostic :=
  match subject, irrefutable with
  | .optional _, _ | _, false => []
  | _, true => [.irrefutablePatternCondition]

theorem loop_target_boundary (outer : List Scope) :
    loopTarget (.block :: .loop :: outer) = some 1 ∧
    loopTarget (.block :: .callable :: outer) = none := ⟨rfl, rfl⟩

theorem cleanup_loop_target_boundary (depth : Nat) (outer : List Scope) :
    let blocks := List.replicate depth Scope.block
    loopTarget (blocks ++ (.cleanup :: outer)) = none ∧
    loopBlockedByCleanup (blocks ++ (.cleanup :: outer)) = true ∧
    loopTarget (blocks ++ (.loop :: .cleanup :: outer)) = some depth ∧
    loopBlockedByCleanup (blocks ++ (.loop :: .cleanup :: outer)) = false := by
  induction depth with
  | zero => exact ⟨rfl, rfl, rfl, rfl⟩
  | succ depth ih =>
    rcases ih with ⟨target, blocked, localTarget, localBlocked⟩
    simp [List.replicate_succ, loopTarget, loopBlockedByCleanup, target, blocked,
      localTarget, localBlocked]

theorem callable_masks_outer_cleanup (outer : List Scope) :
    checkTransfer (.callable :: .cleanup :: outer) .returnValue = [] := rfl

theorem cleanup_adds_return_error (outer : List Scope) :
    checkTransfer (.cleanup :: .callable :: outer) .returnValue = [.deferControlFlow] := rfl

theorem script_return_inside_cleanup_has_both_errors :
    checkTransfer [.block, .cleanup] .returnValue =
      [.returnOutsideCallable, .deferControlFlow] := rfl

theorem guard_exit_statement_has_no_fallthrough (scopes : List Scope) :
    checkFallthrough scopes .exitScript = [] := rfl

theorem guard_exit_branches (scopes : List Scope) (yes no : Flow) :
    definitelyExits scopes (.branch none yes no) =
      (definitelyExits scopes yes && definitelyExits scopes no) ∧
    definitelyExits scopes (.branch (some false) yes no) = definitelyExits scopes no :=
  ⟨rfl, rfl⟩

theorem guard_outermost_binding (payload error : Ty) :
    bindingPayload (.result (.optional payload) error) = some (.optional payload) ∧
    bindingPayload (.optional (.result payload error)) = some (.result payload error) :=
  ⟨rfl, rfl⟩

end Xsh.Typing.GuardControl
