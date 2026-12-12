import Xsh.Host.Streams.Stages

/-!
Section 13.1 of the reference: what a structured pipeline (`source |> stage
|> ... |> stage`) accepts as its source and what it yields.

`sourceView` is the check-time rule for the source: a `List`, `Set` or
`Stream`, optionally inside one outer `Result`; anything else, including a
second `Result` layer, is `check.stream-input`. `Result` values inside the
item type stay item data. `yields` is the pipeline's value by its last stage:
a stream of items is collected as a `List`, a terminal gives its own value.
`valueStage` is the rule for a stage that is not a stream stage: a call, or
`check.pipeline-stage`.
-/

namespace Xsh.Host.Streams.Pipeline

open Stages

inductive Collection where
  | list | set | stream
  deriving DecidableEq, Repr

/-- A source type as the source rule looks at it. -/
inductive SourceType where
  | collection (kind : Collection)
  /-- `Result[T]` around `inner`. -/
  | result (inner : SourceType)
  /-- Any other type. -/
  | other
  deriving DecidableEq, Repr

/-- A check failure of 13.1. -/
inductive Diagnostic where
  /-- `check.stream-input` -/
  | streamInput
  /-- `check.pipeline-stage` -/
  | pipelineStage
  deriving DecidableEq, Repr

def Diagnostic.code : Diagnostic → String
  | .streamInput => "check.stream-input"
  | .pipelineStage => "check.pipeline-stage"

/-- What the pipeline reads, and whether one outer `Result` was removed. -/
structure View where
  kind : Collection
  fallible : Bool
  deriving DecidableEq, Repr

/-- The source view removes at most one outer `Result` layer. -/
def sourceView : SourceType → Except Diagnostic View
  | .collection kind => .ok { kind, fallible := false }
  | .result (.collection kind) => .ok { kind, fallible := true }
  | _ => .error .streamInput

/-- What a pipeline yields. -/
inductive Yield where
  /-- `List[T]` of the items the last stage gives. -/
  | list
  /-- The last stage's own value (13.3). -/
  | terminal (result : Result)
  deriving DecidableEq, Repr

/-- A pipeline yields by its last stage. -/
def yields (stages : List Name) : Yield :=
  match stages.getLast? with
  | none => .list
  | some final =>
    match final.result with
    | .items | .list => .list
    | other => .terminal other

/-- A stage that is not a stream stage. -/
inductive ValueStage where
  /-- A bare method name: the previous value is the receiver. -/
  | method
  /-- A qualified function: the previous value is the first argument, or the
  one argument written `_`. -/
  | function
  /-- Anything else. -/
  | other
  deriving DecidableEq, Repr

def valueStage : ValueStage → Except Diagnostic Unit
  | .method | .function => .ok ()
  | .other => .error .pipelineStage

theorem one_result_layer_is_removed (kind : Collection) :
    sourceView (.result (.collection kind)) = .ok { kind, fallible := true } := rfl

theorem second_result_layer_is_rejected (inner : SourceType) :
    sourceView (.result (.result inner)) = .error .streamInput := rfl

/-- A pipeline that ends in a transformation stage yields a `List`. -/
theorem transformation_collects (stages : List Name) (final : Name)
    (transform : final.result = .items) : yields (stages ++ [final]) = .list := by
  simp [yields, transform]

theorem collect_yields_list (stages : List Name) : yields (stages ++ [.collect]) = .list := by
  simp [yields, Name.result]

/-- A terminal stage yields its own value. -/
theorem terminal_yields_its_value (stages : List Name) (final : Name)
    (terminal : final.terminal = true) (notList : final.result ≠ .list) :
    yields (stages ++ [final]) = .terminal final.result := by
  simp only [Name.terminal, bne_iff_ne, ne_eq] at terminal
  simp only [yields, List.getLast?_append, List.getLast?_singleton, Option.some_or]

end Xsh.Host.Streams.Pipeline
