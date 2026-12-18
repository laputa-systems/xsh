import Xsh.Core.Values

/-! Diagnostic observations for ordinary nominal errors and written Result
signatures. The region range is supplied by source syntax. The existing Core
evaluator's span-free annotation and its witnesses remain a separate model. -/
namespace Xsh.Results.Diagnostics

open Xsh.Core

variable {D I S : Type}

def appendContext (frame : ErrorContext S) (error : ErrorData D I S) : ErrorData D I S :=
  let suffix := match frame.message with
    | none => frame.kind
    | some detail => frame.kind ++ ": " ++ detail
  { error with
    message := if error.message.isEmpty then suffix else error.message ++ " (" ++ suffix ++ ")"
    contexts := error.contexts ++ [frame] }

def resultContext (kind : String) (message : Option String)
    (result : Value D I S) : Value D I S :=
  match result with
  | .err (.error error) => .err (.error (appendContext ⟨kind, message, none⟩ error))
  | other => other

def leaveContext (description : String) (region : SourceSpan S)
    (completion : Except (ErrorData D I S) (Value D I S)) :
    Except (ErrorData D I S) (Value D I S) :=
  match completion with
  | .error error => .error (appendContext ⟨"ctx", some description, some region⟩ error)
  | .ok value => .ok value

theorem result_context_preserves_success (kind : String) (message : Option String)
    (value : Value D I S) : resultContext kind message (.ok value) = .ok value := rfl

theorem context_preserves_nominal_payload_and_cause (frame : ErrorContext S)
    (error : ErrorData D I S) :
    (appendContext frame error).family = error.family ∧
    (appendContext frame error).variant = error.variant ∧
    (appendContext frame error).kind = error.kind ∧
    (appendContext frame error).payload = error.payload ∧
    (appendContext frame error).cause = error.cause :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

theorem nested_ctx_spans_follow_unwind (error : ErrorData D I S)
    (inner outer : SourceSpan S) (first last : String) :
    (appendContext ⟨"ctx", some last, some outer⟩
      (appendContext ⟨"ctx", some first, some inner⟩ error)).contexts =
        error.contexts ++ [⟨"ctx", some first, some inner⟩, ⟨"ctx", some last, some outer⟩] := by
  simp [appendContext, List.append_assoc]

theorem returned_err_retains_existing_frames (region : SourceSpan S) (description : String)
    (error : ErrorData D I S) :
    leaveContext description region (.ok (.err (.error error))) = .ok (.err (.error error)) :=
  rfl

/-- A secondary cleanup diagnostic uses a copy of the failure with its active
    contexts attached innermost-first. The projection does not revise either
    the stored cleanup failure or the primary outcome. -/
def cleanupReportMessage (active : List (ErrorContext S)) (original : ErrorData D I S) : String :=
  if original.abort.isSome then original.message
  else (active.reverse.foldl (fun error context => appendContext context error) original).message

theorem cleanup_report_innermost_first (outer inner : ErrorContext S) (error : ErrorData D I S)
    (ordinary : error.abort = none) :
    cleanupReportMessage [outer, inner] error = (appendContext outer (appendContext inner error)).message := by
  simp [cleanupReportMessage, ordinary]

private def cleanupReportSample : ErrorData String Unit Unit :=
  { family := "AssertionError", variant := "Failed", kind := "AssertionError.Failed"
    message := "assertion failed: false: cleanup failure", payload := [], facets := [], span := none
    contexts := [], cause := none, abort := none }

/-- The native control observes these strings with and without active scopes. -/
theorem cleanup_report_messages :
    cleanupReportMessage [] cleanupReportSample = "assertion failed: false: cleanup failure" ∧
    cleanupReportMessage [⟨"ctx", some "outer", none⟩, ⟨"ctx", some "inner", none⟩] cleanupReportSample =
      "assertion failed: false: cleanup failure (ctx: inner) (ctx: outer)" := by
  decide

/-- The assertion heading records the condition and optional user message;
    reached operand lines can follow it in the complete message. A supplied
    empty string is still a supplied message. -/
def assertionFailureMessage (condition : String) (detail : Option String) : String :=
  "assertion failed: " ++ condition ++ (detail.map (": " ++ ·)).getD ""

theorem comparison_assertion_message_observations :
    assertionFailureMessage "1 + 1 == 3" none = "assertion failed: 1 + 1 == 3" ∧
    assertionFailureMessage "1 + 1 == 3" (some "entrée") = "assertion failed: 1 + 1 == 3: entrée" ∧
    assertionFailureMessage "1 + 1 == 3" (some "") = "assertion failed: 1 + 1 == 3: " := by
  decide

/-- The captured nominal message for the tested integer comparisons includes
    the rendered left and right operands. It has no terminal newline; the
    native witness's print supplies that newline. This does not model string
    diffs, rendered-value bounds, or the reporting envelope. -/
def capturedIntegerComparisonMessage (condition : String) (detail : Option String)
    (left right : String) : String :=
  assertionFailureMessage condition detail ++ "\nleft: " ++ left ++ "\nright: " ++ right

theorem captured_integer_comparison_assertion_messages :
    capturedIntegerComparisonMessage "1 + 1 == 3" none "2" "3" =
      "assertion failed: 1 + 1 == 3\nleft: 2\nright: 3" ∧
    capturedIntegerComparisonMessage "1 + 1 == 3" (some "entrée") "2" "3" =
      "assertion failed: 1 + 1 == 3: entrée\nleft: 2\nright: 3" ∧
    capturedIntegerComparisonMessage "1 + 1 == 3" (some "") "2" "3" =
      "assertion failed: 1 + 1 == 3: \nleft: 2\nright: 3" := by
  decide

inductive Surface where
  | exportedDeclaration
  | moduleContract
  | privateBodyOrSignature

def Surface.isPublic : Surface → Bool
  | .exportedDeclaration | .moduleContract => true
  | .privateBodyOrSignature => false

structure WrittenResult where
  hasErrorType : Bool
  written : Bool
  start : Nat
  stop : Nat
  successEnd : Nat

/-- The source annotation determines the primary range and the insertion point
of the explicit broad Error fix. Inferred or parser-supplied defaults are absent
from this diagnostic. -/
def publicResultDiagnostic (surface : Surface) (site : WrittenResult) :
    Option (Nat × Nat × Nat) :=
  if surface.isPublic && site.written && !site.hasErrorType then
    some (site.start, site.stop, site.successEnd)
  else none

theorem public_result_reports_exact_written_range (surface : Surface) (site : WrittenResult) :
    publicResultDiagnostic surface site = some (site.start, site.stop, site.successEnd) ↔
      surface.isPublic = true ∧ site.written = true ∧ site.hasErrorType = false := by
  simp [publicResultDiagnostic]

end Xsh.Results.Diagnostics
