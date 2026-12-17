import Xsh.Typing.Connected.Types

/-! Nested record destructuring on concrete clients of an inferred callable.
The recursive fragment has fixed, decreasing calls that forward the same row.
It starts with resolved row and result types and does not reconstruct component
discovery, constraint solving, or executable lowering. -/
namespace Xsh.Calls.QuantifiedRows

open Xsh.Foundation Xsh.Typing.Connected

inductive Rejection where
  | unknownField
  | typeMismatch
  deriving DecidableEq

/-- Resolve the two field requirements in order. Closed clients can carry
independent extra fields at either level. -/
def inferPayload (outer payload : NameId) (row : MonoType) : Except Rejection MonoType :=
  match fieldAt? outer row with
  | none => .error .unknownField
  | some (.record inner) =>
    match fieldAt? payload inner with
    | some selected => .ok selected
    | none => .error .typeMismatch
  | some _ => .error .typeMismatch

/-- A fixed two-peer component forwards one row to both bodies. Each peer
requires its own named field, and both base branches return a common type. -/
def inferPeerPayload (outer first second : NameId) (row : MonoType) :
    Except Rejection MonoType := do
  let left ← inferPayload outer first row
  let right ← inferPayload outer second row
  if left == right then .ok left else .error .typeMismatch

def checkResult (inferred : MonoType) (expected : Option MonoType) :
    Except Rejection MonoType :=
  if expected.all (· == inferred) then .ok inferred else .error .typeMismatch

inductive Callable where
  | direct
  | self
  | mutual
  | procSelf
  deriving DecidableEq

def resultType (kind : Callable) (payload : MonoType) : MonoType :=
  match kind with
  | .procSelf => .result payload (.primitive .error)
  | _ => payload

/-- A component has one payload type when every resolved peer requirement
agrees. New instantiations belong to clients of that completed component. -/
def peersAgree (payload : MonoType) (requirements : List MonoType) : Prop :=
  ∀ required ∈ requirements, required = payload

inductive Peer where
  | first
  | second

def nextPeer (kind : Callable) (peer : Peer) : Peer :=
  match kind, peer with
  | .mutual, .first => .second
  | .mutual, .second => .first
  | _, _ => peer

def runFixed (kind : Callable) (atBase : Peer → α) (peer : Peer) : Nat → α
  | 0 => atBase peer
  | count + 1 => runFixed kind atBase (nextPeer kind peer) count

theorem inferred_payload_iff_fields (outer payload : NameId) (row selected : MonoType) :
    inferPayload outer payload row = .ok selected ↔
      ∃ inner, FieldOccurs outer (.record inner) row ∧ FieldOccurs payload selected inner := by
  simp only [field_occurs_iff]
  constructor
  · intro accepted
    cases found : fieldAt? outer row with
    | none => simp [inferPayload, found] at accepted
    | some value =>
      cases value <;> simp [inferPayload, found] at accepted
      case record inner =>
        cases nested : fieldAt? payload inner <;> simp [nested] at accepted
        rename_i actual
        exact ⟨inner, rfl, nested.trans (congrArg some accepted)⟩
  · rintro ⟨inner, outerFound, innerFound⟩
    simp [inferPayload, outerFound, innerFound]

theorem additional_prefix_fields_preserve_payload
    (outer payload outerExtra innerExtra : NameId) (outside inside other selected : MonoType)
    (outerDistinct : outer ≠ outerExtra) (innerDistinct : payload ≠ innerExtra)
    (found : FieldOccurs payload selected inside) :
    inferPayload outer payload
      (.rowField outerExtra other (.rowField outer (.record (.rowField innerExtra other inside)) outside)) =
      .ok selected := by
  apply (inferred_payload_iff_fields ..).mpr
  exact ⟨_, .later outerDistinct .here, .later innerDistinct found⟩

theorem peer_requirements_match_checked_type (payload : MonoType) (requirements : List MonoType) :
    peersAgree payload requirements ↔
      ∀ required ∈ requirements, checkResult payload (some required) = .ok payload := by
  simp [peersAgree, checkResult]

theorem fixed_forwarding_keeps_payload (kind : Callable) (atBase : Peer → α)
    (value : α) (same : ∀ peer, atBase peer = value) (peer : Peer) (count : Nat) :
    runFixed kind atBase peer count = value := by
  induction count generalizing peer with
  | zero => exact same peer
  | succ count ih => exact ih (nextPeer kind peer)

theorem recursive_proc_wraps_selected_type (payload : MonoType) :
    resultType .procSelf payload = .result payload (.primitive .error) :=
  rfl

end Xsh.Calls.QuantifiedRows
