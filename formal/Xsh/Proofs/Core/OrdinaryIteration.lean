import Xsh.Iteration.Snapshot
import Xsh.Semantics.CoreControl

/-! Core iteration laws for lists, Result-wrapped lists, and direct bounded
    ranges. The checker supplies type and call selection in production.
    Abstract frame laws and finite production cases are separate evidence. -/
namespace Xsh.Proofs.Core.OrdinaryIteration

open Xsh.Core Xsh.Values Xsh.Syntax
open Xsh.Semantics.CoreWorld Xsh.Semantics.CoreControl Xsh.Semantics.Environments

variable {Declaration Identity Source : Type}
variable {world : World Declaration Identity Source}

local notation "Datum" => Value Declaration Identity Source

/-- Both forms select the same ordered list that the abstract snapshot
    model observes. -/
theorem list_snapshot_projection (space : Xsh.Maps.Literal.CheckedKeySpace)
    (items : List Datum) :
    forSnapshot (.list items) = .value items ∧
    forSnapshot (.ok (.list items)) = .value items ∧
    Xsh.Iteration.Snapshot.snapshot space (.list items) =
      items.map Xsh.Iteration.Snapshot.Item.listValue :=
  ⟨rfl, rfl, rfl⟩

/-- Once a named source has evaluated to a Result error, the continuation
    raises that same error without entering an iteration. -/
theorem result_error_skips_iterations [DecidableEq Declaration] (machine : Machine world)
    (fuel : Nat) (start next : Frame world) (target : BindingTarget)
    (name : RawName) (body : List Statement) (error : Datum)
    (evaluated : evalExpr machine fuel start (.ident name) = .value (.err error) next) :
    runStatement machine (fuel + 1) start (.forStmt target (.ident name) body) =
      .failed (.raised error) next := by
  simp [runStatement, evaluated, Outcome.toExec, pendingStream, forSnapshot, Value.eraseNominal,
    fromEval, resultThen]

/-- The success payload is captured in source order before the first body. -/
theorem result_list_iterates_snapshot [DecidableEq Declaration] (machine : Machine world)
    (fuel : Nat) (start next : Frame world) (target : BindingTarget)
    (name : RawName) (body : List Statement) (items : List Datum)
    (evaluated : evalExpr machine fuel start (.ident name) = .value (.ok (.list items)) next) :
    runStatement machine (fuel + 1) start (.forStmt target (.ident name) body) =
      runFor machine fuel next target items body := by
  simp [runStatement, evaluated, Outcome.toExec, pendingStream, forSnapshot, Value.eraseNominal,
    fromEval, resultThen, Xsh.Semantics.CoreWrites.listValues]

/-- Continue uses the saved remainder of the sequence and the frame left
    by the body, even when that frame has changed the old source binding. -/
theorem continue_uses_saved_suffix [DecidableEq Declaration] (machine : Machine world)
    (fuel : Nat) (start next : Frame world) (target : BindingTarget)
    (item : Datum) (rest : List Datum) (body : List Statement)
    (continued : leaveBlock machine fuel start
        ((bindTarget machine start.enter .immutable target item).andThen fun bound =>
          runStatements machine fuel bound body) = .continued next) :
    runFor machine (fuel + 1) start target (item :: rest) body =
      runFor machine fuel next target rest body := by
  simp [runFor, continued, Exec.iterate]

/-- The first bound supplies the frame in which the second is evaluated.
    The resulting finite sequence uses the frame left by both evaluations. -/
theorem counted_range_bounds_thread (limit : Nat) (evaluate : Frame world → Expr → Valued world)
    (start middle next : Frame world) (left right : Expr) (first stop : IntValue)
    (evaluatedLeft : evaluate start left = .value (.scalar (.integer first)) middle)
    (evaluatedRight : evaluate middle right = .value (.scalar (.integer stop)) next) :
    evaluateRangeBounds limit evaluate start [.positional left, .positional right] =
      countedRangeItems limit next first.val stop.val := by
  simp [evaluateRangeBounds, evaluatedLeft, evaluatedRight, Outcome.bind, Value.eraseNominal]

end Xsh.Proofs.Core.OrdinaryIteration
