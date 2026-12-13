import Xsh.Calls.ArgumentOrder
import Xsh.Calls.OrdinaryInvocation

/-! A bounded layout for an ordinary checked call with fixed slots and a final
rest parameter. Record spreads carry their visible checked fields, and the
values and event IDs abstract already evaluated finite data. A bound list
splice needs the rest slot; a written flat list literal can also fill fixed
slots on the ordinary positional route. -/
namespace Xsh.Calls.VariadicLayout

open Xsh.Calls.OrdinaryInvocation (Ty Datum)
open Xsh.Typing.Assignability (fits)

structure Item where
  type : Ty
  value : Datum

structure Fixed where
  name : String
  type : Ty
  defaultValue : Option (Nat × Datum) := none

inductive Source where
  | positional (item : Item)
  | named (label : String) (item : Item)
  | literal (items : List Item)
  | splice (element : Ty) (items : List Datum)
  | spread (visible : List (String × Item))
  | nonList
  | nonRecord

structure Entry where
  event : Nat
  source : Source

inductive Fault where
  | namedArgument
  | namedSpread
  | spliceTarget
  | spliceWithSpread
  | typeMismatch
  deriving DecidableEq, Repr

def Fault.codes : Fault → List String
  | .namedArgument => ["check.named-arg"]
  | .namedSpread => ["check.named-spread"]
  | .spliceTarget => ["check.splice-target"]
  | .spliceWithSpread => ["check.named-arg", "check.call-splice"]
  | .typeMismatch => ["check.type-mismatch"]

structure Layout where
  fixed : List (Nat × Datum) := []
  rest : List Datum := []

private def compatible (input target : Ty) : Bool :=
  fits "ProcessError" input target

private def available (parameters : List Fixed) (layout : Layout) : Option (Fixed × Nat) :=
  parameters.zipIdx.find? (fun (_, slot) => (layout.fixed.lookup slot).isNone)

private def setFixed (target : Fixed × Nat) (item : Item) (layout : Layout) : Except Fault Layout :=
  let (parameter, slot) := target
  if (layout.fixed.lookup slot).isSome then .error .namedArgument
  else if compatible item.type parameter.type then
    .ok { layout with fixed := (slot, item.value) :: layout.fixed }
  else .error .typeMismatch

private def positional (parameters : List Fixed) (restType : Ty) (item : Item)
    (layout : Layout) : Except Fault Layout :=
  match available parameters layout with
  | some target => setFixed target item layout
  | none =>
    if compatible item.type restType then .ok { layout with rest := layout.rest ++ [item.value] }
    else .error .typeMismatch

private def labelled (parameters : List Fixed) (label : String) (item : Item)
    (layout : Layout) : Except Fault Layout :=
  match parameters.zipIdx.find? (fun (parameter, _) => parameter.name == label) with
  | some target => setFixed target item layout
  | none => .error .namedArgument

private def splice (parameters : List Fixed) (restType : Ty) (spreadRoute : Bool)
    (element : Ty) (items : List Datum) (layout : Layout) : Except Fault Layout :=
  if (available parameters layout).isSome then
    .error (if spreadRoute then .spliceWithSpread else .spliceTarget)
  else if compatible element restType then .ok { layout with rest := layout.rest ++ items }
  else .error .typeMismatch

private def place (parameters : List Fixed) (restType : Ty) (spreadRoute : Bool)
    (layout : Layout) : Source → Except Fault Layout
  | .positional item => positional parameters restType item layout
  | .named label item => labelled parameters label item layout
  | .literal items =>
    if spreadRoute && (available parameters layout).isSome then .error .spliceWithSpread
    else items.foldlM (fun layout item => positional parameters restType item layout) layout
  | .splice element items => splice parameters restType spreadRoute element items layout
  | .spread [] => .error .namedSpread
  | .spread visible =>
    visible.foldlM (fun layout (label, item) => labelled parameters label item layout) layout
  | .nonList => .error .spliceTarget
  | .nonRecord => .error .namedSpread

/-- The old event model chooses defaults from slot presence. The source side of
    the trace is over written entries, so a record or list expansion contributes
    one source event even when it supplies multiple values. -/
def schedule (entries : List Entry) (parameters : List Fixed) (layout : Layout) : List Nat :=
  let declared := parameters.zipIdx.map fun (parameter, slot) =>
    (⟨slot, parameter.defaultValue.map Prod.fst⟩ : ArgumentOrder.Parameter)
  let supplied := layout.fixed.map fun (slot, _) => (⟨slot, none⟩ : ArgumentOrder.SuppliedValue)
  entries.map Entry.event ++ ArgumentOrder.defaultEvents declared supplied

structure Bound where
  fixed : List Datum
  rest : List Datum
  events : List Nat

/-- Bind one ordinary call. A type-checked finite list literal contributes
    individual positions except on the named-spread route, where it occupies
    the rest slot as a splice. The rest slot has no name in the label lookup. -/
def bind (parameters : List Fixed) (restType : Ty) (entries : List Entry) : Except Fault Bound := do
  let spreadRoute := entries.any fun entry =>
    match entry.source with | .spread _ => true | _ => false
  let layout ← entries.foldlM (fun layout entry => place parameters restType spreadRoute layout entry.source) {}
  let fixed ← parameters.zipIdx.mapM fun (parameter, slot) =>
    match layout.fixed.lookup slot, parameter.defaultValue with
    | some value, _ | none, some (_, value) => .ok value
    | none, none => .error .namedArgument
  pure ⟨fixed, layout.rest, schedule entries parameters layout⟩

theorem source_schedule_preserves_written_prefix (entries : List Entry)
    (parameters : List Fixed) (layout : Layout) :
    (schedule entries parameters layout).take entries.length = entries.map Entry.event := by
  simp [schedule]

theorem rest_splice_preserves_existing_then_supplied (parameters : List Fixed) (restType element : Ty)
    (items : List Datum) (layout : Layout) (spreadRoute : Bool)
    (full : available parameters layout = none)
    (fitsItem : compatible element restType = true) :
    splice parameters restType spreadRoute element items layout =
      .ok { layout with rest := layout.rest ++ items } := by
  simp [splice, full, fitsItem]

theorem splice_cannot_fill_a_remaining_fixed_slot (parameters : List Fixed) (restType element : Ty)
    (items : List Datum) (layout : Layout) (target : Fixed × Nat)
    (openSlot : available parameters layout = some target) :
    splice parameters restType false element items layout = .error .spliceTarget ∧
    splice parameters restType true element items layout = .error .spliceWithSpread := by
  simp [splice, openSlot]

theorem supplied_field_skips_default (name : String) (type : Ty) (value fallback : Datum)
    (provided defaultEvent : Nat) :
    schedule [⟨provided, .spread [(name, ⟨type, value⟩)]⟩] [⟨name, type, some (defaultEvent, fallback)⟩]
        { fixed := [(0, value)] } = [provided] := by
  simp [schedule, ArgumentOrder.defaultEvents, ArgumentOrder.selectedDefaultEvent,
    ArgumentOrder.hasSuppliedValue]

theorem flat_literal_fills_fixed_then_rest (first second : Int) (event : Nat) :
    bind [⟨"head", .primitive .integer, none⟩] (.primitive .integer)
      [⟨event, .literal [⟨.primitive .integer, .int first⟩, ⟨.primitive .integer, .int second⟩]⟩] =
      .ok ⟨[.int first], [.int second], [event]⟩ := by
  simp [bind, place, positional, available, setFixed, compatible, schedule, ArgumentOrder.defaultEvents,
    ArgumentOrder.selectedDefaultEvent, ArgumentOrder.hasSuppliedValue, Xsh.Typing.Assignability.fits_refl,
    Bind.bind, Pure.pure, Except.bind, Except.pure]

end Xsh.Calls.VariadicLayout
