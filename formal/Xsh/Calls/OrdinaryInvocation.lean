import Xsh.Typing.Assignability

/-! Fixed signatures of directly named ordinary calls, after declaration
checking and type instantiation. Arguments are positional or labelled and have
already been evaluated for the value projection. The completion mode comes
from checking the body, before substituting a formal type. This fragment does
not infer schemes, choose an overload, or evaluate default expressions. -/
namespace Xsh.Calls.OrdinaryInvocation

open Xsh.Core
open Xsh.Typing.Assignability (fits)

abbrev Ty := ValueType String

inductive Datum where
  | int (value : Int)
  | str (value : String)
  | null
  | ok (value : Datum)
  | err (message : String)
  deriving Repr

structure Parameter where
  name : String
  type : Ty
  defaultValue : Option Datum := none

structure Argument where
  label : Option String
  type : Ty
  value : Datum

inductive Fault where
  | arity
  | unknownName (name : String)
  | duplicate (name : String)
  | missing (name : String)
  | typeMismatch
  deriving DecidableEq, Repr

def Fault.code : Fault → String
  | .arity => "check.arity"
  | .typeMismatch => "check.type-mismatch"
  | _ => "check.named-arg"

/-- Locate the first unfilled slot for a positional argument, or the declared
    slot of a label even if it has already been filled. -/
private def place (argument : Argument) : List (Parameter × Option Argument) →
    Except Fault (List (Parameter × Option Argument))
  | [] => .error (argument.label.map Fault.unknownName |>.getD .arity)
  | (parameter, previous) :: rest =>
    if argument.label.map (· == parameter.name) |>.getD previous.isNone then
      if previous.isSome then .error (.duplicate parameter.name)
      else .ok ((parameter, some argument) :: rest)
    else
      (place argument rest).map ((parameter, previous) :: ·)

private def fill : Parameter × Option Argument → Except Fault Datum
  | (parameter, none) =>
    match parameter.defaultValue with
    | some value => .ok value
    | none => .error (.missing parameter.name)
  | (parameter, some argument) =>
    if fits "ProcessError" argument.type parameter.type then .ok argument.value
    else .error .typeMismatch

/-- Fixed-slot invocation without rest, splices, or spreads. The returned
    values are in declaration order; written arguments occupy their slots
    before any omitted slot selects its default. -/
def bind (parameters : List Parameter) (arguments : List Argument) : Except Fault (List Datum) := do
  if arguments.all (·.label.isNone) &&
      (arguments.length > parameters.length ||
        arguments.length < (parameters.filter (·.defaultValue.isNone)).length) then
    throw .arity
  let placed ← arguments.foldlM (fun slots argument => place argument slots)
    (parameters.map (·, none))
  placed.mapM fill

inductive Completion where
  | pureValue
  | procData
  | procResult
  deriving DecidableEq, Repr

/-- The data mode constructs a new outer Result even for a substituted T that
    is itself a Result. This fragment assumes no additional propagated errors. -/
def completionType (mode : Completion) (tail : Ty) : Option Ty :=
  match mode, tail with
  | .pureValue, tail => some tail
  | .procData, tail => some (.result tail (.primitive .error))
  | .procResult, .result success failure => some (.result success failure)
  | .procResult, _ => none

/-- The value projection for already selected ordinary completion modes.
    Error payload conversion and effectful failure are outside this model. -/
def complete (mode : Completion) (value : Datum) : Option Datum :=
  match mode, value with
  | .pureValue, value => some value
  | .procData, value => some (.ok value)
  | .procResult, .ok value => some (.ok value)
  | .procResult, .err message => some (.err message)
  | .procResult, _ => none

theorem missing_slot_uses_default (parameter : Parameter) (value : Datum)
    (defaulted : parameter.defaultValue = some value) :
    bind [parameter] [] = .ok [value] := by
  simp [bind, fill, defaulted, Bind.bind, Pure.pure, Except.bind, Except.pure]

theorem labelled_value_overrides_default (parameter : Parameter) (type : Ty) (value : Datum)
    (compatible : fits "ProcessError" type parameter.type = true) :
    bind [parameter] [⟨some parameter.name, type, value⟩] = .ok [value] := by
  simp [bind, place, fill, compatible, Bind.bind, Pure.pure, Except.bind, Except.pure]

theorem formal_result_remains_data (success failure : Ty) (value : Datum) (message : String) :
    completionType .procData (.result success failure) =
        some (.result (.result success failure) (.primitive .error)) ∧
      complete .procData (.ok value) = some (.ok (.ok value)) ∧
      complete .procData (.err message) = some (.ok (.err message)) :=
  ⟨rfl, rfl, rfl⟩

theorem checked_result_keeps_envelope (success failure : Ty) (value : Datum) (message : String) :
    completionType .procResult (.result success failure) = some (.result success failure) ∧
      complete .procResult (.ok value) = some (.ok value) ∧
      complete .procResult (.err message) = some (.err message) :=
  ⟨rfl, rfl, rfl⟩

end Xsh.Calls.OrdinaryInvocation
