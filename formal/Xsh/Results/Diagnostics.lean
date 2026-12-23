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

/-- Runtime text previews are Unicode-scalar bounded, with an ellipsis only
    when some scalar was omitted. The assertion source heading uses a
    separate 512-scalar bound without an ellipsis. -/
def boundedAssertionText (text : String) (limit : Nat) : String :=
  let chars := text.toList
  String.ofList (chars.take limit) ++ (if chars.length > limit then "…" else "")

inductive ComparisonOperator where
  | eq | ne | lt | le | gt | ge | member | notMember

def ComparisonOperator.spelling : ComparisonOperator → String
  | .eq => "=="
  | .ne => "!="
  | .lt => "<"
  | .le => "<="
  | .gt => ">"
  | .ge => ">="
  | .member => "in"
  | .notMember => "not in"

def ComparisonOperator.description : ComparisonOperator → String
  | .eq | .ne => "comparison"
  | .member | .notMember => "membership comparison"
  | _ => "ordering comparison"

/-- The operand values are already rendered. This models the reached
    comparison detail, not operand evaluation or the full value renderer. -/
def comparisonFailure (op : ComparisonOperator) (left right : String) : String :=
  op.description ++ " failed: " ++ boundedAssertionText left 160 ++
    " " ++ op.spelling ++ " " ++ boundedAssertionText right 160

/-- A finite observation tree for an ordinary Bool or a compound assertion.
    Leaf truth values and comparison previews come from checked expressions.
    A direct comparison at the root uses the separate left/right report. -/
inductive ReachedCondition where
  | boolean (passed : Bool)
  | comparison (op : ComparisonOperator) (left right : String) (passed : Bool)
  | conjunction (left right : ReachedCondition)
  | disjunction (left right : ReachedCondition)

structure ReachedObservation where
  passed : Bool
  detail : Option String
  deriving DecidableEq

private def booleanFailure := "boolean assertion failed"

def observeReached : ReachedCondition → ReachedObservation
  | .boolean passed => ⟨passed, none⟩
  | .comparison op left right passed =>
    ⟨passed, if passed then none else some (comparisonFailure op left right)⟩
  | .conjunction left right =>
    let prior := observeReached left
    if prior.passed then observeReached right
    else ⟨false, some (boundedAssertionText
      (prior.detail.getD booleanFailure ++ " (right operand skipped)") 1024)⟩
  | .disjunction left right =>
    let prior := observeReached left
    if prior.passed then prior
    else
      let later := observeReached right
      if later.passed then later
      else match prior.detail with
      | none => later
      | some failure => ⟨false, some (boundedAssertionText
          (failure ++ "; " ++ later.detail.getD booleanFailure) 1024)⟩

/-- Render the failure of a bare Bool or logical expression. The context
    message is supplied only for a failed assertion. A direct root comparison
    is rendered by the existing captured comparison model instead. -/
def reachedAssertionMessage (condition : String) (detail : Option String)
    (observed : ReachedObservation) : Option String :=
  if observed.passed then none
  else
    let heading := assertionFailureMessage (String.ofList (condition.toList.take 512))
      (detail.map (fun text => boundedAssertionText text 1024))
    match observed.detail, detail with
    | some reached, _ => some (heading ++ "\n" ++ reached)
    | none, none => some (heading ++ ": evaluated to false")
    | none, some _ => some heading

theorem false_conjunction_preserves_skipped_operand (right : ReachedCondition) :
    observeReached (.conjunction (.boolean false) right) =
      ⟨false, some (boundedAssertionText "boolean assertion failed (right operand skipped)" 1024)⟩ := rfl

theorem true_disjunction_skips_operand (right : ReachedCondition) :
    observeReached (.disjunction (.boolean true) right) = ⟨true, none⟩ := rfl

theorem failed_disjunction_preserves_both_reached_comparisons :
    observeReached (.disjunction (.comparison .gt "1" "2" false)
      (.comparison .gt "3" "4" false)) =
      ⟨false, some "ordering comparison failed: 1 > 2; ordering comparison failed: 3 > 4"⟩ := by
  decide

theorem plain_assertion_reports_false_only_without_context :
    reachedAssertionMessage "false" none ⟨false, none⟩ =
      some "assertion failed: false: evaluated to false" ∧
    reachedAssertionMessage "false" (some "") ⟨false, none⟩ =
      some "assertion failed: false: " := by decide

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
