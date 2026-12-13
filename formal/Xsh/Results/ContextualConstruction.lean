import Xsh.Results.OrdinaryJoins

/-! Ground Result constructors and a closed-context projection of deferred
constructor evidence. Error normalization models the outer Result of an
inferred ordinary proc after its return type is selected. -/
namespace Xsh.Results.ContextualConstruction

open Xsh.Calls.OrdinaryInvocation (Ty)
open Xsh.Results.OrdinaryJoins (NominalError)
open Xsh.Typing.Assignability (fits)

private def errorType : Ty := .primitive .error

structure ResultContext where
  success : Ty
  failure : Ty

/-- A constructor is present, so an optional Result provides the same context
as its nonoptional member. -/
def resultContext : Ty → Option ResultContext
  | .result success failure | .optional (.result success failure) =>
    some ⟨success, failure⟩
  | _ => none

/-- A deferred constructor uses its resolved shared error type before the
fallback to Error. At this boundary the constraint solver has already combined
the other arguments' evidence into at most one ground type. -/
def errorAfterArguments (resolved : Option Ty) : Ty :=
  resolved.getD errorType

def okType (payload : Ty) (expected : Option Ty) (resolvedError : Option Ty := none) :
    Option Ty :=
  match expected.bind resultContext with
  | some context =>
    if fits "ProcessError" payload context.success then some (.result payload context.failure)
    else none
  | none => some (.result payload (errorAfterArguments resolvedError))

/-- An Err has its supplied payload's error type and the success type of its
context. Context-free success inference is outside this fragment. -/
def errType (payload expected : Ty) : Option Ty := do
  let context ← resultContext expected
  if fits "ProcessError" payload context.failure then some (.result context.success payload)
  else none

/-- Select a leading-dot error variant from the known family in context.
The names come from that checked declaration. -/
def contextualVariant (expected : Ty) (variants : List String) (name : String) : Option Ty := do
  let context ← resultContext expected
  if !variants.contains name then none else
    match context.failure with
    | .errorFamily family => some (.errorVariant family name)
    | .errorVariant family variant =>
      if variant == name then some (.errorVariant family name) else none
    | _ => none

inductive ErrorPayload where
  | text (value : String)
  | integer (value : Int)
  | boolean (value : Bool)
  | record
  | nominal (value : NominalError)
  | diagnostic (kind message : String)

inductive Value where
  | integer (value : Int)
  | unit
  | ok (value : Value)
  | err (payload : ErrorPayload)

inductive Boundary where
  | inferredProc
  | authoredProc
  deriving DecidableEq

def normalizePayload : ErrorPayload → ErrorPayload
  | .text message => .diagnostic "propagated" message
  | .integer value => .diagnostic "propagated" (toString value)
  | .boolean value => .diagnostic "propagated" (toString value)
  | .record => .diagnostic "propagated" "non-Error Record error payload"
  | structured => structured

/-- Only the outer Err of an inferred Result with the general Error domain is
normalized. A nominal or previously structured error remains the same value. -/
def complete (boundary : Boundary) (selected : Ty) (value : Value) : Value :=
  match boundary, selected, value with
  | .inferredProc, .result _ (.primitive .error), .err payload => .err (normalizePayload payload)
  | _, _, _ => value

theorem optional_constructor_uses_present_context (success failure actual : Ty) :
    okType actual (some (.optional (.result success failure))) =
      okType actual (some (.result success failure)) ∧
    errType actual (.optional (.result success failure)) = errType actual (.result success failure) :=
  ⟨rfl, rfl⟩

theorem err_retains_contextual_success (success failure payload : Ty)
    (compatible : fits "ProcessError" payload failure = true) :
    errType payload (.result success failure) = some (.result success payload) := by
  simp [errType, resultContext, compatible, Bind.bind, Option.bind]

theorem resolved_error_precedes_default (payload failure : Ty) :
    okType payload none (some failure) = some (.result payload failure) ∧
    okType payload none none = some (.result payload errorType) :=
  ⟨rfl, rfl⟩

theorem leading_dot_uses_expected_family (success : Ty) (family name : String)
    (variants : List String) (declared : name ∈ variants) :
    contextualVariant (.optional (.result success (.errorFamily family))) variants name =
      some (.errorVariant family name) := by
  simp [contextualVariant, resultContext, declared, Bind.bind, Option.bind]

theorem inferred_outer_error_normalizes (success : Ty) (message : String) :
    complete .inferredProc (.result success errorType) (.err (.text message)) =
      .err (.diagnostic "propagated" message) :=
  rfl

theorem outer_boundary_preserves_typed_and_nested_errors (success : Ty) (message : String) :
    complete .authoredProc (.result success (.primitive .string)) (.err (.text message)) =
      .err (.text message) ∧
    complete .inferredProc (.result success (.primitive .string)) (.err (.text message)) =
      .err (.text message) ∧
    complete .inferredProc (.result (.result success (.primitive .string)) errorType)
      (.ok (.err (.text message))) = .ok (.err (.text message)) :=
  ⟨rfl, rfl, rfl⟩

theorem structured_error_is_preserved (success : Ty) (value : NominalError) (kind message : String) :
    complete .inferredProc (.result success errorType) (.err (.nominal value)) = .err (.nominal value) ∧
    complete .inferredProc (.result success errorType) (.err (.diagnostic kind message)) =
      .err (.diagnostic kind message) :=
  ⟨rfl, rfl⟩

end Xsh.Results.ContextualConstruction
