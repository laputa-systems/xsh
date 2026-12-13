import Xsh.Iteration.Snapshot
import Xsh.Typing.ResultControl

/-! Conditions over checked Bool and Status values, and item types for finite
Map, Str, and Bytes sources. Executable collection witnesses use the existing
snapshot model. Status values in the witnesses are synthetic exit data. -/
namespace Xsh.Iteration.FiniteControl

open Xsh.Core
open Xsh.Typing.ResultControl (Context Ty checkQuestion)

inductive ConditionSite where
  | branch | guard | loop | filter | assertion | booleanOperand

def ConditionSite.diagnostic : ConditionSite → String
  | .branch | .guard => "check.if-condition"
  | .loop => "check.while-condition"
  | .filter => "check.listcomp-condition"
  | .assertion => "check.assert-condition"
  | .booleanOperand => "check.type-mismatch"

/-- Checked operand roles, after any explicit propagation. A wrapped Status
    is not itself a control operand. -/
def acceptsCondition (site : ConditionSite) (type : Ty) : Bool :=
  match site, type with
  | _, .primitive .boolean => true
  | .assertion, _ | .booleanOperand, _ => false
  | _, .primitive .status => true
  | _, _ => false

/-- Status truth reads the existing success bit, independently of the exit
    code and other status metadata. -/
def truth {D I S : Type} (value : Value D I S) : Option Bool :=
  match value.eraseNominal with
  | .scalar (.boolean flag) => some flag
  | .status status => some status.success
  | _ => none

/-- A synthetic ordinary exit value, with no process reference or execution. -/
def syntheticExit (code : Xsh.Values.IntValue) : Value Unit Unit Unit :=
  .status ⟨decide (code.val = 0), .exit, some code, []⟩

inductive FiniteType where
  | map (key value : Ty)
  | text
  | bytes

def FiniteType.sourceType : FiniteType → Ty
  | .map key value => .map key value
  | .text => .primitive .string
  | .bytes => .primitive .bytes

def FiniteType.itemType : FiniteType → Ty
  | .map key value => .record (.rowField "key" key (.rowField "value" value .rowEmpty))
  | .text => .primitive .string
  | .bytes => .primitive .integer

def checkSource (context : Context) (finite : FiniteType) (errorType : Option Ty) :
    Ty × List String :=
  let errors := match errorType with
    | none => []
    | some error =>
      (checkQuestion context (.result finite.sourceType error)).diagnostics.map (·.code)
  (finite.itemType, errors)

/-- Exercise actual finite snapshot execution, including source evaluation,
    rebinding the live source, and observing items in order. -/
def replay {space : Xsh.Maps.Literal.CheckedKeySpace} {Payload : Type}
    (input replacement : Snapshot.Source space Payload) :
    Snapshot.ExpressionResult space Payload :=
  Snapshot.executeExpression space { valueAt := fun _ => input }
    (fun frame => (replacement, frame.observed ++ [frame.item])) []

theorem status_truth_uses_success (status : ProcessStatus Unit) :
    truth (.status status : Value Unit Unit Unit) = some status.success :=
  rfl

theorem ordinary_conditions_admit_status (success : Ty) :
    acceptsCondition .branch (.primitive .status) = true ∧
    acceptsCondition .assertion (.primitive .status) = false ∧
    acceptsCondition .booleanOperand (.primitive .status) = false ∧
    acceptsCondition .branch (.result (.primitive .status) success) = false :=
  ⟨rfl, rfl, rfl, rfl⟩

theorem signed_exit_truth (code : Xsh.Values.IntValue) :
    truth (syntheticExit code) = some (decide (code.val = 0)) :=
  rfl

theorem finite_item_projection_survives_result (context : Context) (source : FiniteType)
    (error : Ty) :
    (checkSource context source none).1 = (checkSource context source (some error)).1 :=
  rfl

theorem finite_replay_reads_source_once {space : Xsh.Maps.Literal.CheckedKeySpace} {Payload : Type}
    (input replacement : Snapshot.Source space Payload) :
    (replay input replacement).sourceEvaluationCount = 1 ∧
      (replay input replacement).loop.visited = Snapshot.snapshot space input :=
  (Snapshot.source_evaluates_once space { valueAt := fun _ => input }
    (fun frame => (replacement, frame.observed ++ [frame.item])) []).2

end Xsh.Iteration.FiniteControl
