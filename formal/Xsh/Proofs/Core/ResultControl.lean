import Xsh.Semantics.CoreControl
import Xsh.Results.Propagation

/-! Runtime result-control laws for ordinary expressions. These relate Core
    execution to the small result models at the point where an operand has
    been evaluated. The spec cases separately use production parser trees
    and replay observed values, local write order, and failure kinds. -/

namespace Xsh.Proofs.Core.ResultControl

open Xsh.Core Xsh.Semantics.CoreWorld Xsh.Semantics.CoreEval Xsh.Semantics.CoreControl
open Xsh.Syntax

variable {Declaration Identity Source : Type}
variable {world : World Declaration Identity Source}

local notation "Datum" => Value Declaration Identity Source

section CheckedCore

variable [DecidableEq Declaration]

/-- Once the condition returned true, the exact frame it left continues.
    There is no evaluation of the message on this path. -/
theorem assert_true_skips_message (machine : Machine world) (fuel : Nat) (start next : Frame world)
    (condition : Expr) (message : Option Expr)
    (test : evalExpr machine fuel start condition = .value (.scalar (.boolean true)) next) :
    runStatement machine (fuel + 1) start (.assert condition message) = .normal next := by
  simp [runStatement, test, Outcome.toExec, Value.eraseNominal]

/-- Once the condition returned false, a present message is evaluated from
    its resulting frame, and a successful message leaves the assertion's
    failure in the frame that evaluated it. -/
theorem assert_false_evaluates_message (machine : Machine world) (fuel : Nat)
    (start next last : Frame world) (condition message : Expr) (text : Datum)
    (test : evalExpr machine fuel start condition = .value (.scalar (.boolean false)) next)
    (written : evalExpr machine fuel next message = .value text last) :
    runStatement machine (fuel + 1) start (.assert condition (some message)) =
      .failed (.raised (machine.assertion (some text))) last := by
  simp [runStatement, test, written, Outcome.toExec, Value.eraseNominal]

/-- If the false assertion's message transfers control or fails, the
    evaluator preserves that outcome instead of constructing an assertion. -/
theorem assert_false_preserves_message_outcome (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (condition message : Expr) (outcome : Exec world)
    (test : evalExpr machine fuel start condition = .value (.scalar (.boolean false)) next)
    (written : evalExpr machine fuel next message = .exec outcome) :
    runStatement machine (fuel + 1) start (.assert condition (some message)) = outcome := by
  simp [runStatement, test, written, Outcome.toExec, Value.eraseNominal]

/-- The projection covers successful values and raised language errors.
    Runtime faults and control transfers stay outside it. -/
def completion (outcome : Valued world) : Option (Xsh.Results.Fallback.Completion Datum Datum) :=
  match outcome with
  | .value value _ => some (.value value)
  | .exec (.failed (.raised error) _) => some (.propagated error)
  | _ => none

def resultValue : Except Datum Datum → Datum
  | .ok payload => .ok payload
  | .error problem => .err problem

def resultSource : Except Datum Datum → Xsh.Results.Fallback.Source Datum Datum
  | .ok payload => .resultOk payload
  | .error problem => .resultErr problem

/-- A plain call tail agrees with the Result fallback model. A successful
    operand does not depend on the tail. If the operand is an error, the
    tail's own completion, including a raised error, is the completion. -/
theorem result_fallback_completion (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (left callee : Expr) (args : List CallArgument)
    (reply : Except Datum Datum) (tail : Xsh.Results.Fallback.Tail Datum Datum)
    (evaluated : runValue machine fuel start left = .value (resultValue reply) next)
    (tailAgrees : ∀ error, reply = .error error →
      completion (runValue machine fuel next (.call callee args)) =
        some (tail (.originalError error) ()).completion) :
    completion (runValue machine (fuel + 1) start (.binary .resultFallback left (.call callee args))) =
      some (Xsh.Results.Fallback.evalFallback (resultSource reply) tail).completion := by
  cases reply with
  | ok payload =>
    simp [runValue, evaluated, resultValue, resultSource, Outcome.bind, completion,
      Value.eraseNominal, Xsh.Results.Fallback.evalFallback]
  | error problem =>
    simp [runValue, evaluated, resultValue, resultSource, Outcome.bind, Value.eraseNominal,
      Xsh.Results.Fallback.evalFallback, Xsh.Results.Fallback.invoke, tailAgrees problem rfl]

/-- A present integer Optional yields its payload without evaluating the call
    tail. A null Optional takes the tail with the left operand's frame. -/
theorem integer_optional_fallback (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (left callee : Expr) (args : List CallArgument)
    (value : Option Xsh.Values.IntValue)
    (evaluated : runValue machine fuel start left =
      .value (value.map (fun int => .scalar (.integer int)) |>.getD (.scalar .null)) next) :
    runValue machine (fuel + 1) start (.binary .resultFallback left (.call callee args)) =
      match value with
      | some int => .value (.scalar (.integer int)) next
      | none => runValue machine fuel next (.call callee args) := by
  cases value <;> simp [runValue, evaluated, Outcome.bind, Value.eraseNominal]

/-- A successful Result is a fallback boundary even when its payload is null.
    Handler evaluation is skipped and the payload and operand frame survive. -/
theorem successful_result_skips_fallback_handler (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (left : Expr) (payload : Datum)
    (parameter : Option RawName) (body : List Statement)
    (evaluated : runValue machine fuel start left = .value (.ok payload) next) :
    runValue machine (fuel + 1) start (.binary .resultFallback left (.handlerBlock parameter body)) =
      .value payload next := by
  simp [runValue, evaluated, Outcome.bind, Value.eraseNominal]

/-- A handler receives the original error. The named binder and implicit
    item routes both start with the left operand's resulting frame. -/
theorem fallback_handler_error (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (left : Expr) (problem : Datum)
    (parameter : Option RawName) (body : List Statement)
    (evaluated : runValue machine fuel start left = .value (.err problem) next) :
    runValue machine (fuel + 1) start (.binary .resultFallback left (.handlerBlock parameter body)) =
      handlerScope machine fuel next (if parameter.isNone then some problem else next.item)
        (parameter.toList.map fun name => (name, problem)) body := by
  simp [runValue, evaluated, Outcome.bind, Value.eraseNominal]

/-- The ordinary Result operand determines the value sent through `?`
    and an enclosing capture. This law does not include scope cleanup. -/
theorem captured_question_completion (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (operand : Expr) (reply : Except Datum Datum)
    (evaluated : runValue machine fuel start operand = .value (resultValue reply) next) :
    capture (runValue machine (fuel + 1) start (.tryExpr operand)) =
      match Xsh.Results.Propagation.propagateResult
          (.push .tryBlock .topLevel : Xsh.Results.Propagation.BoundaryStack Datum Datum) reply with
      | .value payload _ => .value (.ok payload) next
      | .tryError problem _ => .value (.err problem) next
      | _ => .exec .unsupported := by
  cases reply <;>
    simp [runValue, evaluated, resultValue, Outcome.bind, propagate, fromEval, resultThen, Value.eraseNominal,
      capture, Xsh.Results.Propagation.propagateResult, Xsh.Results.Propagation.questionCompletion,
      Xsh.Results.Propagation.deliverQuestion, Xsh.Results.Propagation.resolveQuestionError,
      Xsh.Results.Propagation.resolveQuestionError.scan]

/-- In an unfiltered retry attempt nested in a try, a direct question-mark
    error belongs to the attempt. A delay continues with the attempt's frame;
    exhaustion returns the original error as Result data. -/
theorem question_retry_attempt_completion (machine : Machine world) (fuel : Nat)
    (start after : Frame world) (operand : Expr) (reply : Except Datum Datum)
    (delays : List Datum) (again : Frame world → List Datum → Valued world)
    (evaluated : runValue machine fuel start operand = .value (resultValue reply) after) :
    retryStep machine.context machine.typeTest none delays again
      (runValue machine (fuel + 1) start (.tryExpr operand)) =
      match Xsh.Results.Propagation.propagateResult
          (.push .retryAttempt (.push .tryBlock .topLevel) :
            Xsh.Results.Propagation.BoundaryStack Datum Datum) reply with
      | .value payload _ => .value (.ok payload) after
      | .retryFailure problem _ =>
        match delays with
        | [] => .value (.err problem) after
        | delay :: rest => again { after with waited := after.waited ++ [delay] } rest
      | _ => .exec .unsupported := by
  cases reply <;> cases delays <;>
    simp [runValue, evaluated, resultValue, Outcome.bind, propagate, fromEval, resultThen,
      Value.eraseNominal, retryStep, retryable, Xsh.Results.Propagation.propagateResult,
      Xsh.Results.Propagation.questionCompletion, Xsh.Results.Propagation.deliverQuestion,
      Xsh.Results.Propagation.resolveQuestionError, Xsh.Results.Propagation.resolveQuestionError.scan]

/-- A failed question-mark in a binding propagates out of the statement
    sequence before binding the result or executing any remaining statement. -/
theorem question_binding_error_skips_remaining_statements (machine : Machine world) (fuel : Nat)
    (start next : Frame world) (target : BindingTarget) (operand : Expr) (problem : Datum)
    (rest : List Statement)
    (evaluated : runValue machine fuel start operand = .value (.err problem) next) :
    runStatements machine (fuel + 3) start (.binding .letBinding target none (.tryExpr operand) :: rest) =
      .failed (.raised problem) next := by
  simp [runStatements, runStatement, expectTarget, runValue, evaluated, Outcome.bind, Outcome.toExec,
    propagate, fromEval, resultThen, Value.eraseNominal, Exec.andThen]

/-- A raised error from `?` becomes the Result function's Err with its
    payload intact. This is the identity-embedding instance of the abstract
    boundary model. It assumes the invocation already has Result return kind. -/
theorem question_result_function_error (machine : Machine world) (fuel : Nat)
    (caller start next : Frame world) (operand : Expr) (problem : Datum)
    (evaluated : runValue machine fuel start operand = .value (.err problem) next) :
    returnTo caller .result
      ((runValue machine (fuel + 1) start (.tryExpr operand)).toExec fun value frame =>
        .returned value frame) =
      match Xsh.Results.Propagation.resolveQuestionError
          (Value := Datum) (.push (.resultFunction ⟨id⟩) .topLevel) problem with
      | .functionError error =>
        .value (.err error)
          { caller with store := keep caller.store next.store, variables := next.variables, streams := next.streams }
      | _ => .exec .unsupported := by
  simp [runValue, evaluated, Outcome.bind, Outcome.toExec, propagate, fromEval, resultThen,
    Value.eraseNominal, returnTo, Xsh.Results.Propagation.resolveQuestionError,
    Xsh.Results.Propagation.resolveQuestionError.scan]

/-- Once a normal `defer` body has raised (for example from a failed
    question-mark binding), replay uses its resulting store. That error is
    primary after normal completion, but is a report when the body had
    already failed. In both cases the remaining actions see an error exit. -/
theorem raised_defer_preserves_primary_failure (machine : Machine world) (fuel : Nat)
    (scope after : Frame world) (entry : Deferred Declaration Identity Source)
    (rest : List (Deferred Declaration Identity Source)) (primary problem : Datum)
    (always : entry.kind = .exit)
    (raised : runBlock machine fuel (entry.frame scope) entry.body =
      .failed (.raised problem) after) :
    runDeferred machine (fuel + 1) (.normal scope) (entry :: rest) =
      runDeferred machine fuel (.failed (.raised problem) { scope with store := after.store }) rest ∧
    runDeferred machine (fuel + 1) (.failed (.raised primary) scope) (entry :: rest) =
      runDeferred machine fuel (.failed (.raised primary)
        { scope with store := after.store, reported := scope.reported ++ [.raised problem] }) rest := by
  constructor <;>
    simp [runDeferred, always, frameOf, raised, cleanupFailed]

/-- A named fallback handler runs its own scope cleanup before forwarding
    a return. It does not turn the returned value into a fallback operand. -/
theorem fallback_handler_return_unwinds (machine : Machine world) (fuel : Nat)
    (start next bound inner : Frame world) (operand : Expr) (problem result : Datum)
    (name : RawName) (body : List Statement)
    (evaluated : runValue machine (fuel + 1) start operand = .value (.err problem) next)
    (captureBound : bindCaptures machine { next.enter with item := next.item } [(name, problem)] =
      .normal bound)
    (tail : runValueTail machine fuel bound body = .exec (.returned result inner)) :
    runValue machine (fuel + 2) start
      (.binary .resultFallback operand (.handlerBlock (some name) body)) =
        .exec (leaveBlock machine fuel next (.returned result inner)) := by
  rw [fallback_handler_error machine (fuel + 1) start next operand problem (some name) body evaluated]
  simp [handlerScope, captureBound, Exec.thenValued, tail, settle]

end CheckedCore

end Xsh.Proofs.Core.ResultControl
