import Xsh.Semantics.CoreControl

/-! Runtime laws for specified guard operands and ordinary loop transfers.
    Type selection and permission to transfer are checked separately. -/
namespace Xsh.Proofs.Core.GuardControl

open Xsh.Core Xsh.Syntax Xsh.Semantics.CoreWorld Xsh.Semantics.CoreControl

variable {Declaration Identity Source : Type}
variable {world : World Declaration Identity Source}

local notation "Datum" => Value Declaration Identity Source

/-- The outer type selects the projection. An Optional of a Result retains
    the entire Result, while a Result of an Optional retains its payload. -/
theorem guard_selects_outer_wrapper (payload error : Datum) :
    guardValue true (.ok payload) = some payload ∧
    guardValue true (.err error) = none ∧
    guardValue false (.scalar .null : Datum) = none ∧
    guardValue false (.ok payload) = some (.ok payload) ∧
    guardValue false (.err error) = some (.err error) :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- A selected value binds immutably in the frame left by the initializer.
    A missing value enters the else block without extending that frame with
    the success binding. -/
theorem guard_binding_continuation [DecidableEq Declaration] (machine : Machine world)
    (fuel : Nat) (start next : Frame world) (target : BindingTarget)
    (annotation : Option TypeExpr) (initializer : Expr) (otherwise : List Statement)
    (subject : Datum)
    (evaluated : runValue machine fuel start initializer = .value subject next) :
    runStatement machine (fuel + 1) start (.guardStmt target annotation initializer otherwise) =
      match guardValue (machine.resultSubject next.environment initializer) subject with
      | some payload => bindTarget machine next .immutable target payload
      | none => guardElse (runBlock machine fuel next otherwise) := by
  simp [runStatement, evaluated, Outcome.toExec] <;> rfl

/-- A named failure handler receives the original Result error. The success
    binding is confined to the other path. -/
theorem guard_handler_original_error [DecidableEq Declaration] (machine : Machine world)
    (fuel : Nat) (start next : Frame world) (target : BindingTarget)
    (annotation : Option TypeExpr) (initializer : Expr) (failure : RawName)
    (otherwise : List Statement) (error : Datum)
    (evaluated : runValue machine fuel start initializer = .value (.err error) next) :
    runStatement machine (fuel + 1) start (.guardHandled target annotation initializer failure otherwise) =
      guardElse (runBound machine fuel next [(failure, error)] otherwise) := by
  simp [runStatement, evaluated, Outcome.toExec, Value.eraseNominal]

/-- An ordinary loop consumes its break, while continue requests the next
    iteration. A value loop consumes its own break payload. -/
theorem loop_consumes_its_transfer (frame : Frame world) (iterate : Frame world → Exec world)
    (valueNext : Frame world → Valued world) :
    (Exec.broke frame).iterate iterate = .normal frame ∧
    (Exec.continued frame).iterate iterate = iterate frame ∧
    loopStep valueNext (.broke frame) =
      .value (frame.breakValue.getD (.scalar .unit)) { frame with breakValue := none } :=
  ⟨rfl, rfl, rfl⟩

end Xsh.Proofs.Core.GuardControl
