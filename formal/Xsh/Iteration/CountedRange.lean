/-! Finite item order for a direct `for` over a counted range. This describes
    the mathematical sequence. Allocation, saved range values, and streaming
    consumption are outside this model. -/
namespace Xsh.Iteration.CountedRange

/-- The ordinal-to-value map of a range with an exclusive end. -/
def itemAt (start stop : Int) (ordinal : Nat) : Int :=
  if start ≤ stop then start + (ordinal : Int) else start - (ordinal : Int)

def items (start stop : Int) : List Int :=
  (List.range (stop - start).natAbs).map (itemAt start stop)

theorem equal_bounds (bound : Int) : items bound bound = [] := by
  simp [items]

theorem absolute_distance (start stop : Int) :
    (items start stop).length = (stop - start).natAbs := by
  simp [items]

theorem exclusive_end (start stop : Int) (ordinal : Nat)
    (inRange : ordinal < (stop - start).natAbs) : itemAt start stop ordinal ≠ stop := by
  unfold itemAt
  split <;> omega

end Xsh.Iteration.CountedRange
