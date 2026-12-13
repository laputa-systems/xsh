import Xsh.Typing.Assignability

namespace Xsh.Typing.Union

open Xsh.Core

variable {Declaration : Type} [DecidableEq Declaration] (processError : Declaration)

def memberAllowed : ValueType Declaration → Bool
  | .primitive .any | .primitive .null | .optional _ | .union .. | .stream _
  | .callable _ | .schemeCallable _ => false
  | _ => true

private def nominalOverlap (nominal other : ValueType Declaration) : Bool :=
  match nominal with
  | .nominal _ fields => Assignability.fits processError ((base other).getD other) (.record fields)
  | _ => false

def compatible (left right : ValueType Declaration) : Bool :=
  !(Assignability.fits processError left right || Assignability.fits processError right left ||
    nominalOverlap processError left right || nominalOverlap processError right left)

/-- Admissibility of the written list of resolved member types (SPEC 4.12). -/
def admissible (members : List (ValueType Declaration)) : Bool :=
  decide (2 ≤ members.length) && members.all memberAllowed &&
    decide (members.Pairwise fun left right => compatible processError left right = true)

theorem admissible_iff (members : List (ValueType Declaration)) :
    admissible processError members = true ↔
      2 ≤ members.length ∧ (∀ member ∈ members, memberAllowed member = true) ∧
      members.Pairwise (fun left right => compatible processError left right = true) := by
  simp [admissible, and_assoc]

/-- The statically typed value's first accepting member. Runtime membership
and its first-index theorem are in Xsh.Validation.Core.Union.classify_some_iff. -/
def firstAccepting (members : List (ValueType Declaration)) (actual : ValueType Declaration) :=
  members.find? (Assignability.fits processError actual)

theorem firstAccepting_iff (members : List (ValueType Declaration)) (actual selected : ValueType Declaration) :
    firstAccepting processError members actual = some selected ↔
      Assignability.fits processError actual selected ∧ ∃ before after,
        members = before ++ selected :: after ∧ ∀ earlier ∈ before, !(Assignability.fits processError actual earlier) :=
  List.find?_eq_some_iff_append

end Xsh.Typing.Union
