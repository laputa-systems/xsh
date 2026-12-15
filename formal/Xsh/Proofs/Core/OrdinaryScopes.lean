import Xsh.Conformance.Spec.Trees.OrdinaryScopes
import Xsh.Semantics.SpecMachine

/-! Ordinary cleanup, retry, and capture compose across scope boundaries
in the Core evaluator. The finite witnesses run trees exported by the Rust
parser, with zero retry delays and no host operation. -/
namespace Xsh.Proofs.Core.OrdinaryScopes

open Xsh.Core
open Xsh.Semantics.CoreWorld
open Xsh.Semantics.CoreControl
open Xsh.Semantics.SpecMachine
open Xsh.Conformance.Spec.Case

variable {D I S : Type}

theorem nested_context_order_before_capture {world : World D I S}
    (inner outer : String) (failure : ErrorData D I S) (frame : Frame world) :
    capture (annotate outer (annotate inner (.exec (.failed (.raised (.error failure)) frame)))) =
      .value (.err (.error { failure with contexts :=
        failure.contexts ++ [⟨"ctx", some inner, none⟩, ⟨"ctx", some outer, none⟩] })) frame := by
  simp [annotate, withContext, capture, List.append_assoc]

theorem captured_error_data_stays_nested {world : World D I S}
    (label : String) (failure : Value D I S) (frame : Frame world) :
    capture (annotate label (.value (.err failure) frame)) =
      .value (.ok (.err failure)) frame :=
  rfl

/-- The input is the outcome of a completed attempt scope, so `after` already
contains the writes of its deferred actions. Retrying keeps that frame;
exhaustion returns the same raised error as data. -/
theorem retry_uses_unwound_attempt_frame [DecidableEq D] {world : World D I S}
    (machine : Machine world) (failure delay : Value D I S) (remaining : List (Value D I S))
    (next : Frame world → List (Value D I S) → Valued world) (after : Frame world) :
    retryStep machine.context machine.typeTest none (delay :: remaining) next
      (.exec (.failed (.raised failure) after)) =
        next { after with waited := after.waited ++ [delay] } remaining ∧
    retryStep machine.context machine.typeTest none [] next
      (.exec (.failed (.raised failure) after)) = .value (.err failure) after :=
  ⟨rfl, rfl⟩

structure ErrorObservation where
  family : String
  variant : String
  rawMessage : String
  contexts : List String
  deriving DecidableEq

private def file := Xsh.Conformance.Spec.Trees.OrdinaryScopes.file

private def evaluated : Exec world :=
  run file.spelling 4096 (file.entries.map Entry.statement)

/-- Read the result field of the named scope record. When the Result was
returned as data inside `try`, read exactly one enclosing success. -/
def observe (binding : String) (nested : Bool) : Option ErrorObservation := do
  let index ← file.names.findIdx? (· == binding)
  let .record fields ← bound (n index) evaluated | none
  let value ← fields.lookup "outcome"
  let value ← if nested then
    match value with | .ok payload => some payload | _ => none
    else some value
  let .err (.error data) := value | none
  let contexts ← data.contexts.mapM (fun context => context.message)
  pure ⟨data.family, data.variant, data.message, contexts⟩

set_option maxRecDepth 16384 in
set_option maxHeartbeats 4000000 in
/-- In the parser-exported finite cases, the exhausted retry retains the
last attempt's error and both contexts. The captured Result passed through a
context as data stays nested and unannotated. -/
theorem parsed_scope_observations :
    observe "exhausted_scope" false = some ⟨"AssertionError", "Failed", "last attempt", ["inner", "outer"]⟩ ∧
    observe "nested_scope" true = some ⟨"AssertionError", "Failed", "stored failure", []⟩ := by
  unfold observe evaluated file
  decide +kernel

set_option maxRecDepth 16384 in
set_option maxHeartbeats 4000000 in
/-- Selected exhaustion and early rejection preserve the original error. -/
theorem parsed_retry_selectors_preserve_failure :
    observe "selector_matched" false = some ⟨"AssertionError", "Failed", "selected failure", []⟩ ∧
    observe "selector_missed" false = some ⟨"AssertionError", "Failed", "unselected failure", []⟩ := by
  unfold observe evaluated file
  decide +kernel

end Xsh.Proofs.Core.OrdinaryScopes
