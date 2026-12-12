import Xsh.Core.Membership

namespace Xsh.Typing.Optional

open Xsh.Core

/-- The optional branch of the checker's guarded-result construction. -/
def make (type : ValueType D) : ValueType D :=
  match type with
  | .optional inner => .optional inner
  | other => .optional other

theorem make_idempotent (type : ValueType D) : make (make type) = make type := by
  cases type <;> rfl

theorem make_membership (world : MembershipWorld D I S) (type : ValueType D)
    (candidate : Value D I S) :
    Membership.value world (make type) candidate ↔
      Membership.primitive .null candidate ∨ Membership.value world type candidate := by
  cases type <;> simp only [make, Membership.value, or_self_left]

theorem optional_union_null (world : MembershipWorld D I S) (type : ValueType D)
    (candidate : Value D I S) :
    Membership.value world (.optional type) candidate ↔
      Membership.value world (.union type (.primitive .null) .membersEmpty) candidate := by
  simp only [Membership.value, Membership.members, or_false]
  exact or_comm

end Xsh.Typing.Optional
