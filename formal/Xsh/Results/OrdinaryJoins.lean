import Xsh.Calls.OrdinaryInvocation

/-! Joins of ground nominal error domains in ordinary proc completions and
capture. The return source is already selected by checking. Plain formal data
and application success values have separate sources even if their types
agree. In the quantified mixed fragment the formal and the callback's
success payload are ground scalars; a Result callback has the base Error domain. -/
namespace Xsh.Results.OrdinaryJoins

open Xsh.Calls.OrdinaryInvocation (Ty Datum)

inductive Domain where
  | base
  | family (name : String)
  | variant (family name : String)
  deriving DecidableEq, Repr

def Domain.type : Domain → Ty
  | .base => .primitive .error
  | .family name => .errorFamily name
  | .variant owner name => .errorVariant owner name

private def familyOf : Domain → Option String
  | .base => none
  | .family name | .variant name _ => some name

/-- On the nominal fragment, capture and proc completion have the same join.
The type can widen while the selected error value keeps its identity. -/
def join (left right : Domain) : Domain :=
  if left = right then left else
    match familyOf left, familyOf right with
    | some family, some other => if family = other then .family family else .base
    | _, _ => .base

def errorType (errors : List Domain) : Domain :=
  match errors with
  | [] => .base
  | first :: rest => rest.foldl join first

def acceptsError (expected actual : Domain) : Bool :=
  decide (join actual expected = expected)

/-- A failure-only return contributes an error but does not fix the type of a
success. A previously checked Result is distinguished from formal data. -/
inductive Source where
  | data (type : Ty)
  | applicationData (type : Ty)
  | returnedResult (success : Ty) (error : Domain)
  | applicationResult (success : Ty) (error : Domain)
  | failureOnly (error : Domain)

def Source.success : Source → Option Ty
  | .data type | .applicationData type | .returnedResult type _ | .applicationResult type _ => some type
  | .failureOnly _ => none

def Source.error : Source → Option Domain
  | .returnedResult _ error | .applicationResult _ error | .failureOnly error => some error
  | _ => none

private def joinSuccess (left right : Option Ty) : Option Ty :=
  match left, right with
  | none, right => right
  | left, none => left
  | some left, some right => if left = right then some left else none

/-- The finite fragment has an agreed ground success type and considers only
the error contributions of these returns. There is no additional propagation
or scalar-to-Error payload normalization at this boundary. -/
def procType (left right : Source) : Option Ty :=
  (joinSuccess left.success right.success).map fun success =>
    .result success (errorType ([left, right].filterMap Source.error)).type

/-- Capture always wraps the tail as data. Only propagated failures supply its
outer error domain. -/
def captureType (tail : Ty) (propagated : List Domain) : Ty :=
  .result tail (errorType propagated).type

structure NominalError where
  family : String
  variant : String
  message : String
  deriving DecidableEq, Repr

inductive Value where
  | int (value : Int)
  | str (value : String)
  | success (value : Value)
  | failure (value : NominalError)
  deriving Repr

/-- Select the proc completion mode from the return source. A Result-valued
formal is data, whereas a checked Result returned by an application retains
its existing envelope. -/
def completeProc (source : Source) (value : Value) : Option Value :=
  match source, value with
  | .data _, value | .applicationData _, value => some (.success value)
  | .returnedResult .., .success value | .applicationResult .., .success value =>
    some (.success value)
  | .returnedResult .., .failure value | .applicationResult .., .failure value
  | .failureOnly _, .failure value => some (.failure value)
  | _, _ => none

def completeCapture : Except NominalError Value → Value
  | .ok value => .success value
  | .error error => .failure error

/-- Instantiate the shape observed for a quantified proc whose two tails are
a formal and a callback fed by that formal, sharing a plain scalar payload.
Other source combinations are handled by the ground judgments or are outside
this fragment. -/
def mixedScalarType (formal callbackResult : Ty) : Option Ty :=
  match formal with
  | .primitive .integer | .primitive .string =>
    procType (.data formal) (.applicationData callbackResult)
  | _ => none

/-- The checked quantified mixed branch may also return a callback whose
result already has the base Error envelope. The formal is still plain data.
A narrower callback error domain is not covered by this fragment. -/
def mixedBaseResultType (formal callbackSuccess : Ty) : Option Ty :=
  match formal with
  | .primitive .integer | .primitive .string =>
    procType (.data formal) (.applicationResult callbackSuccess .base)
  | _ => none

theorem join_keeps_variant (family name : String) :
    join (.variant family name) (.variant family name) = .variant family name := by
  simp [join]

theorem sibling_errors_join_to_family (family left right : String) (different : left ≠ right) :
    join (.variant family left) (.variant family right) = .family family := by
  simp [join, familyOf, different]

theorem unrelated_errors_join_to_error (left right first second : String) (different : left ≠ right) :
    join (.variant left first) (.variant right second) = .base := by
  simp [join, familyOf, different]

theorem family_contract_accepts_own_variant (family name : String) :
    acceptsError (.family family) (.variant family name) = true := by
  simp [acceptsError, join, familyOf]

theorem plain_return_leaves_application_error (success : Ty) (error : Domain) :
    procType (.data success) (.applicationResult success error) =
      some (.result success error.type) := by
  simp [procType, Source.success, joinSuccess]
  rfl

/-- The formal branch supplies no error, so a nominal callback error remains
the domain of the mixed return. This is the same judgment as the ground join. -/
theorem mixed_scalar_nominal_result_preserves_family (family : String) :
    procType (.data (.primitive .integer))
      (.applicationResult (.primitive .integer) (.family family)) =
      some (.result (.primitive .integer) (.errorFamily family)) :=
  plain_return_leaves_application_error (.primitive .integer) (.family family)

theorem mixed_scalar_base_result_keeps_outer_envelope (error : NominalError) :
    mixedBaseResultType (.primitive .integer) (.primitive .integer) =
      some (.result (.primitive .integer) (.primitive .error)) ∧
    mixedBaseResultType (.primitive .string) (.primitive .string) =
      some (.result (.primitive .string) (.primitive .error)) ∧
    completeProc (.data (.primitive .integer)) (.int 7) = some (.success (.int 7)) ∧
    completeProc (.applicationResult (.primitive .integer) .base) (.failure error) =
      some (.failure error) :=
  ⟨rfl, rfl, rfl, rfl⟩

theorem capture_preserves_nested_success (success : Ty) (error : Domain) (value : NominalError) :
    captureType (.result success error.type) [] =
      .result (.result success error.type) (.primitive .error) ∧
    completeCapture (.ok (.failure value)) = .success (.failure value) ∧
    completeCapture (.error value) = .failure value :=
  ⟨rfl, rfl, rfl⟩

theorem returning_application_preserves_nominal_value (success : Ty) (error : Domain)
    (value : NominalError) :
    completeProc (.applicationResult success error) (.failure value) = some (.failure value) ∧
    completeProc (.data (.result success error.type)) (.failure value) =
      some (.success (.failure value)) :=
  ⟨rfl, rfl⟩

end Xsh.Results.OrdinaryJoins
