import Xsh.Calls.OrdinaryInvocation

/-! Authored non-Unit Result-returning ordinary function tails. A bare
block or tail branch keeps the function completion rule; a capturing scope
checks its body as data and adds its own Result. This fragment assumes checked
ground expression types and compatible scope error types. Inferred return
types, Unit statement tails and branch joins with incompatible types are
separate judgments. -/
namespace Xsh.Results.AuthoredTail
open Xsh.Calls.OrdinaryInvocation (Ty)
open Xsh.Typing.Assignability (fits fits_refl)
inductive TailSite where
  | direct | bareBlock | branch | capture
  deriving DecidableEq
def completionType (_success failure actual : Ty) : Ty :=
  match actual with
  | .result .. => actual
  | _ => .result actual failure
def scopeType (body failure : Ty) : Ty := .result body failure
/-- Number of failed type checks: capturing scopes first check their body
against the success type, then their captured value against the function's
whole Result. Transparent positions use only the latter test. -/
def mismatchCount (site : TailSite) (success failure actual : Ty) : Nat :=
  let want : Ty := .result success failure
  if site == .capture then
    (if fits "ProcessError" actual success then 0 else 1) +
      (if fits "ProcessError" (scopeType actual failure) want then 0 else 1)
  else
    if fits "ProcessError" (completionType success failure actual) want then 0 else 1
theorem block_keeps_direct_completion (success failure actual : Ty) :
    mismatchCount .bareBlock success failure actual =
      mismatchCount .direct success failure actual := rfl
theorem branch_keeps_direct_completion (success failure actual : Ty) :
    mismatchCount .branch success failure actual =
      mismatchCount .direct success failure actual := rfl
theorem direct_result_is_not_implicitly_nested (success failure outerError : Ty) :
    completionType (.result success failure) outerError (.result success failure) =
      .result success failure := rfl
theorem capture_keeps_body_result_as_data (success failure outerError : Ty) :
    scopeType (.result success failure) outerError =
      .result (.result success failure) outerError := rfl
private def int : Ty := .primitive .integer
private def err : Ty := .primitive .error
theorem raw_result_tail_in_capture_rejected :
    mismatchCount .capture int err (.result int err) = 2 := by
  have bodyWrong : fits "ProcessError" (.result int err) int = false := by
    rw [fits.eq_def]
    simp [int]
  have captureWrong : fits "ProcessError" (.result (.result int err) err) (.result int err) = false := by
    rw [fits.eq_def]
    simp [int, fits_refl]
    simpa [int] using bodyWrong
  simp [mismatchCount, scopeType, bodyWrong, captureWrong]
theorem plain_tail_in_capture_accepted :
    mismatchCount .capture int err int = 0 := by
  simp [mismatchCount, scopeType, fits_refl]
theorem nested_result_tail_in_capture_accepted :
    mismatchCount .capture (.result int err) err (.result int err) = 0 := by
  simp [mismatchCount, scopeType, fits_refl]
end Xsh.Results.AuthoredTail
