/-!
# Sorting and batches (SPEC 13.5)

`sort` and `sort-by` order items by a key in the sort-key domain: `Int`,
`Str`, `Bool`, `Path`, and records whose fields are themselves in the domain.
Records compare field by field in field-name order. Any other key type is a
check-time error; an `Any` key must be validated to an orderable type first.
This domain is distinct from the `min`/`max` domain (`Extrema`).

Both stages are stable merge sorts. `desc: true` reverses the comparison, so
items with equal keys keep their input order in both directions.

`batch(count: n)` splits its input into batches of `n` items in input order,
closing a batch when it is full and keeping a final short batch.
-/

namespace Xsh.Host.Streams.Sort

variable {α κ : Type}

/-- A key type, as far as the sort-key domain cares. -/
inductive Ty where
  | int | str | bool | path
  /-- A record type, fields in field-name order. -/
  | record (fields : List (String × Ty))
  /-- `Float`, `Duration`, `List`, `Result`, `Any`, callables, handles, and
  every other type outside the domain. -/
  | other (name : String)

mutual
/-- The sort-key domain. -/
def Ty.orderable : Ty → Bool
  | .int | .str | .bool | .path => true
  | .record fields => Ty.fieldsOrderable fields
  | .other _ => false

def Ty.fieldsOrderable : List (String × Ty) → Bool
  | [] => true
  | (_, ty) :: rest => ty.orderable && Ty.fieldsOrderable rest
end

/-- The comparison a sort uses, from the key order `le`. -/
def comparison (le : κ → κ → Bool) (key : α → κ) (desc : Bool) (a b : α) : Bool :=
  if desc then le (key b) (key a) else le (key a) (key b)

/-- `sort-by(desc: desc) { key }`; `sort` is the identity key. -/
def sortBy (le : κ → κ → Bool) (key : α → κ) (desc : Bool) (items : List α) : List α :=
  items.mergeSort (comparison le key desc)

def batchGo (count : Nat) : Nat → List α → List (List α)
  | 0, _ => []
  | fuel + 1, items =>
    if items.isEmpty then [] else items.take count :: batchGo count fuel (items.drop count)

/-- `batch(count: n)` for a positive `n`. -/
def batch (count : Nat) (items : List α) : List (List α) :=
  batchGo count items.length items

/-! ### Facts -/

section
variable (le : κ → κ → Bool) (trans : ∀ a b c, le a b → le b c → le a c)
  (total : ∀ a b, le a b || le b a) (key : α → κ)

include trans in
theorem comparison_trans (desc : Bool) :
    ∀ a b c : α, comparison le key desc a b → comparison le key desc b c →
      comparison le key desc a c := by
  intro a b c ab bc
  cases desc <;> simp only [comparison, Bool.false_eq_true, ↓reduceIte] at ab bc ⊢
  · exact trans _ _ _ ab bc
  · exact trans _ _ _ bc ab

include total in
theorem comparison_total (desc : Bool) :
    ∀ a b : α, comparison le key desc a b || comparison le key desc b a := by
  intro a b
  cases desc <;> simp only [comparison, Bool.false_eq_true, ↓reduceIte]
  · exact total _ _
  · rw [Bool.or_comm]; exact total _ _

/-- A sort reorders its input and loses no item. -/
theorem sortBy_perm (desc : Bool) (items : List α) : (sortBy le key desc items).Perm items :=
  List.mergeSort_perm items _

include trans total in
/-- The result is ordered by key, ascending or descending. -/
theorem sortBy_sorted (desc : Bool) (items : List α) :
    (sortBy le key desc items).Pairwise (fun a b => comparison le key desc a b = true) :=
  List.pairwise_mergeSort (comparison_trans le trans key desc) (comparison_total le total key desc)
    items

include trans total in
/-- Stability: two items with equal keys keep their input order, ascending or
descending. -/
theorem sortBy_stable (desc : Bool) (items : List α) (a b : α)
    (before : [a, b].Sublist items) (same : le (key a) (key b) ∧ le (key b) (key a)) :
    [a, b].Sublist (sortBy le key desc items) := by
  apply List.pair_sublist_mergeSort (comparison_trans le trans key desc)
    (comparison_total le total key desc) _ before
  cases desc <;> simp [comparison, same.1, same.2]
end

/-- The Int key order the corpus uses is a total preorder. -/
theorem int_le_trans : ∀ a b c : Int, decide (a ≤ b) → decide (b ≤ c) → decide (a ≤ c) := by
  intro a b c ab bc; simp at ab bc ⊢; omega

theorem int_le_total : ∀ a b : Int, (decide (a ≤ b) || decide (b ≤ a)) := by
  intro a b; simp; omega

theorem batchGo_join (count : Nat) (positive : 0 < count) :
    ∀ (fuel : Nat) (items : List α), items.length ≤ fuel →
      (batchGo count fuel items).flatten = items
  | 0, items, short => by simp_all [batchGo]
  | fuel + 1, items, short => by
    rw [batchGo]
    cases items with
    | nil => rfl
    | cons item rest =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte, List.flatten_cons]
      rw [batchGo_join count positive fuel _ (by simp at short ⊢; omega), List.take_append_drop]

/-- Batches keep every item, in input order. -/
theorem batch_join (count : Nat) (positive : 0 < count) (items : List α) :
    (batch count items).flatten = items :=
  batchGo_join count positive _ items (Nat.le_refl _)

theorem batchGo_bounded (count : Nat) :
    ∀ (fuel : Nat) (items : List α), ∀ part ∈ batchGo count fuel items, part.length ≤ count
  | 0, _ => by simp [batchGo]
  | fuel + 1, items => by
    rw [batchGo]
    split
    · simp
    · intro part mem
      rcases List.mem_cons.mp mem with eq | mem
      · subst eq; simp; omega
      · exact batchGo_bounded count fuel _ part mem

/-- No batch holds more than `count` items. -/
theorem batch_bounded (count : Nat) (items : List α) :
    ∀ part ∈ batch count items, part.length ≤ count :=
  batchGo_bounded count _ items

theorem sorted_domain_excludes_floats : (Ty.other "Float").orderable = false := rfl

theorem record_orderable_iff (fields : List (String × Ty)) :
    (Ty.record fields).orderable = Ty.fieldsOrderable fields := by
  simp [Ty.orderable]

end Xsh.Host.Streams.Sort
