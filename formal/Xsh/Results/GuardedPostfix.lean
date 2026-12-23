import Xsh.Results.Propagation

/-! Observable evaluation of an already-checked postfix expression, composing
receiver completion with ordered written argument evaluation. The model
covers ordinary methods, fields, indexing and slicing. Argument event IDs
stand for observable effects; naming an argument does not reorder its event.
A successful operation and the continuation are represented by explicit
events. This is not a method resolver or a resource-ownership model. -/
namespace Xsh.Results.GuardedPostfix

inductive Receiver where
  | present
  | absent
  | error (nominal : String)
  deriving DecidableEq, Repr

/-- A Result-owned method takes the Err value as ordinary data; an ordinary
method reached through an explicit or implicit Result hop propagates it. -/
inductive Mode where
  | optionalHop
  | resultHop
  | ordinary
  deriving DecidableEq, Repr

structure Operand where
  event : Nat
  failure : Option String := none
  deriving DecidableEq, Repr

inductive Completion where
  | value
  | null
  | raised (nominal : String)
  deriving DecidableEq, Repr

structure Observation where
  events : List Nat
  completion : Completion
  deriving DecidableEq, Repr

def evaluateOperands : List Operand → Observation
  | [] => ⟨[], .value⟩
  | operand :: rest =>
    match operand.failure with
    | some error => ⟨[operand.event], .raised error⟩
    | none =>
      let next := evaluateOperands rest
      ⟨operand.event :: next.events, next.completion⟩

def observe (mode : Mode) (receiverEvent : Nat) (receiver : Receiver)
    (operands : List Operand) : Observation :=
  match mode, receiver with
  | .optionalHop, .absent => ⟨[receiverEvent], .null⟩
  | .resultHop, .error error => ⟨[receiverEvent], .raised error⟩
  | _, _ =>
    let next := evaluateOperands operands
    ⟨receiverEvent :: next.events, next.completion⟩

def continueEvents (observation : Observation) (continuation : Nat) : List Nat :=
  match observation.completion with
  | .raised _ => observation.events
  | _ => observation.events ++ [continuation]

/-- A raised nominal error, unlike an ordinary method's returned Result
value, is delivered through the existing propagation-boundary resolver. -/
def resolve (stack : Propagation.BoundaryStack String String)
    (observation : Observation) : Option (Propagation.Exit String Unit String) :=
  match observation.completion with
  | .raised error => some (Propagation.resolveQuestionError stack error)
  | _ => none

theorem failed_receiver_skips_all_operands (event : Nat) (error : String)
    (operands : List Operand) :
    observe .resultHop event (.error error) operands = ⟨[event], .raised error⟩ := rfl

theorem absent_receiver_skips_all_operands (event : Nat) (operands : List Operand) :
    observe .optionalHop event .absent operands = ⟨[event], .null⟩ := rfl

theorem failing_first_operand_stops_after_receiver (receiver argument : Nat)
    (error : String) (rest : List Operand) :
    observe .resultHop receiver .present (⟨argument, some error⟩ :: rest) =
      ⟨[receiver, argument], .raised error⟩ := rfl

theorem success_uses_written_order :
    continueEvents (observe .resultHop 1 .present [⟨3, none⟩, ⟨2, none⟩]) 4 =
      [1, 3, 2, 4] := rfl

theorem owned_result_error_is_data (error : String) :
    continueEvents (observe .ordinary 1 (.error error) [⟨2, none⟩]) 4 =
      [1, 2, 4] := rfl

theorem raised_preserves_nearest_try (error : String) (operands : List Operand) :
    resolve (.push .tryBlock .topLevel) (observe .resultHop 1 (.error error) operands) =
      some (.tryError error .question) := rfl

end Xsh.Results.GuardedPostfix
