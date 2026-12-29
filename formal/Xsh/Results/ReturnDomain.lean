import Xsh.Results.OrdinaryJoins

/-! Ordinary nonrecursive, ground return-domain admission. The selected
completion types and resolved errors come from the checker. Unknown or
underdetermined selections have no resolved type. A separate selection
records incompatible successful completions. This fragment does not solve
constraints, infer generalized/opaque callable contracts, select schema
identities, or change authored-tail checking. -/
namespace Xsh.Results.ReturnDomain

open Xsh.Core
open Xsh.Calls.OrdinaryInvocation (Ty Completion Datum)
open Xsh.Results.OrdinaryJoins (Source Domain errorType)

abbrev Ground (kind : TypeKind) := TypeVariableFreeTerm 0 String String kind

/-- Return inference differs from default-parameter anchoring: Null and an
empty structural record are determined return types. None means this type
form is outside the ordinary fragment, not that the production checker
rejects it. -/
def concrete : {kind : TypeKind} → Ground kind → Option Bool
  | _, .primitive .any | _, .primitive .dynamicModule => some false
  | _, .primitive _ => some true
  | _, .list element | _, .optional element | _, .set element | _, .stream element =>
    concrete element
  | _, .map key value | _, .result key value => do
    let keyKnown ← concrete key
    let valueKnown ← concrete value
    pure (keyKnown && valueKnown)
  | _, .record fields => concrete fields
  | _, .rowEmpty => some true
  | _, .rowField _ field rest => do
    let fieldKnown ← concrete field
    let restKnown ← concrete rest
    pure (fieldKnown && restKnown)
  | _, .errorFamily _ | _, .errorVariant _ _ | _, .errorFacet _ => some true
  | _, _ => none

inductive Selection where
  | unresolved
  | conflicting
  | selected (type : Ty)

inductive Callable where
  | pure | procedure | entry
  deriving DecidableEq

inductive Diagnostic where
  | inferReturn | completionMismatch | requiredReturn
  deriving DecidableEq, Repr

def Diagnostic.code : Diagnostic → String
  | .inferReturn => "check.infer-return"
  | .completionMismatch => "check.type-mismatch"
  | .requiredReturn => "check.required-return"

inductive Admission where
  | accepted (type : Ty)
  | rejected (diagnostic : Diagnostic)
  | unmodeled

/-- The entry check precedes underdetermined-type rejection for a value
completion. Failure-only completions do not select a success value. An
explicit annotation has already passed the ordinary written return check. -/
def admit (callable : Callable) (entryValued : Bool) (annotation : Option Ty)
    (selection : Selection) : Admission :=
  match annotation with
  | some type => .accepted type
  | none =>
    match selection with
    | .conflicting =>
      .rejected (if callable == .pure then .inferReturn else .completionMismatch)
    | .unresolved =>
      .rejected (if callable == .entry && entryValued then .requiredReturn else .inferReturn)
    | .selected type =>
      if callable == .entry && entryValued then .rejected .requiredReturn
      else match concrete type with
        | some true => .accepted type
        | some false => .rejected .inferReturn
        | none => .unmodeled

/-- The success domains of ordinary proc completions must agree. Failure-only
Err paths do not fix the success type. With no selected value, Unit is the
success; error domains reuse the existing nominal join. -/
def procSelection (sources : List Source) : Selection :=
  let successes := sources.filterMap Source.success
  let first := successes.head?.getD (.primitive .unit)
  if successes.all (fun type => decide (type = first)) then
    .selected (.result first (errorType (sources.filterMap Source.error)).type)
  else .conflicting

/-- An authored non-Result return, including Optional[Result], is data. This
classification is for the function boundary, not a scope's body tail. -/
def authoredMode : Ty → Completion
  | .result .. => .procResult
  | _ => .pureValue

theorem null_return_is_concrete : concrete (.primitive .null) = some true := rfl
theorem empty_record_return_is_concrete : concrete (.record .rowEmpty) = some true := rfl
theorem nested_any_return_is_not_concrete :
    concrete (.record (.rowField "value" (.list (.primitive .any)) .rowEmpty)) = some false := rfl
theorem typed_collection_return_uses_element_domain (element : Ty) :
    concrete (.list element) = concrete element := rfl
theorem entry_value_requires_written_type_before_resolution :
    admit .entry true none .unresolved = .rejected .requiredReturn := rfl
theorem ordinary_unresolved_return_needs_annotation :
    admit .pure false none .unresolved = .rejected .inferReturn := rfl
theorem explicit_dynamic_return_admitted :
    admit .procedure false (some (.primitive .any)) .unresolved = .accepted (.primitive .any) := rfl
theorem no_proc_value_completes_unit :
    procSelection [] = .selected (.result (.primitive .unit) (.primitive .error)) := rfl
theorem failure_only_completion_uses_unit (failure : Domain) :
    procSelection [.failureOnly failure] = .selected (.result (.primitive .unit) failure.type) := rfl
theorem failure_only_completion_does_not_fix_another_success (failure : Domain) :
    procSelection [.failureOnly failure, .data (.primitive .integer)] =
      .selected (.result (.primitive .integer) failure.type) := by rfl
theorem incompatible_proc_completions :
    procSelection [.data (.primitive .integer), .data (.primitive .string)] = .conflicting := by rfl
theorem authored_optional_result_is_data (success failure : Ty) (message : String) :
    Xsh.Calls.OrdinaryInvocation.complete
      (authoredMode (.optional (.result success failure))) (.err message) =
      some (.err message) := rfl

end Xsh.Results.ReturnDomain
