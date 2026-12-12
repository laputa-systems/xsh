/-!
Section 13.3 of the reference: the ordering that `min()`, `max()` and
`reduce-by(min:/max: true)` use, which is not the sort-key ordering of 13.5.

`MinMaxItem` is the check-time predicate on item types. At runtime `validate`
rejects NaN anywhere in an item, even in a one-item input, and `comparable`
rejects two items of different scalar kinds, including in a record field the
two share. `compare` orders what is left; `select` walks the input and keeps
the first of equal extrema.
-/

namespace Xsh.Host.Streams.Extrema

/-- An item type, as far as `MinMaxItem` looks at it. -/
inductive Ty where
  | bool | int | uint | float | duration | str | path
  /-- A record type, fields in field-name order. -/
  | record (fields : List (String × Ty))
  /-- `List`, `Result`, `Any` and every other type that is not admitted. -/
  | other (name : String)

mutual
/-- The `MinMaxItem(T)` predicate. -/
def Ty.minMaxItem : Ty → Bool
  | .bool | .int | .uint | .float | .duration | .str | .path => true
  | .record fields => Ty.fieldsAdmitted fields
  | .other _ => false

/-- Every field type satisfies `MinMaxItem`. -/
def Ty.fieldsAdmitted : List (String × Ty) → Bool
  | [] => true
  | (_, field) :: rest => field.minMaxItem && Ty.fieldsAdmitted rest
end

/-- A float as `min` and `max` see it: `negative` is the sign bit, so `-0.0` is
`finite true 0 _`; a finite value is `magnitude / 10 ^ scale`. -/
inductive FloatValue where
  | nan
  | infinity (negative : Bool)
  | finite (negative : Bool) (magnitude : Nat) (scale : Nat)
  deriving DecidableEq, Repr

/-- A runtime item. -/
inductive Value where
  | bool (value : Bool)
  | int (value : Int)
  | uint (value : Nat)
  | float (value : FloatValue)
  /-- A duration in milliseconds. -/
  | duration (millis : Int)
  | str (value : String)
  | path (bytes : List UInt8)
  /-- A record, fields in field-name order. -/
  | record (fields : List (String × Value))
  /-- Any value of a kind `MinMaxItem` does not admit. -/
  | other (kind : String)
  deriving Repr

/-- Why `min` or `max` failed: the `unordered-extrema` runtime error. -/
structure Unordered where
  deriving DecidableEq, Repr

mutual
/-- NaN anywhere in an item, or a value of a kind that has no order, fails. -/
def validate : Value → Bool
  | .float .nan => false
  | .record fields => validateFields fields
  | .other _ => false
  | _ => true

def validateFields : List (String × Value) → Bool
  | [] => true
  | (_, field) :: rest => validate field && validateFields rest
end

mutual
/-- Two items can be compared: the same scalar kind, or records whose shared
fields can be compared. -/
def comparable : Value → Value → Bool
  | .bool _, .bool _ | .int _, .int _ | .uint _, .uint _ | .float _, .float _
  | .duration _, .duration _ | .str _, .str _ | .path _, .path _ => true
  | .record left, .record right => comparableFields left right
  | _, _ => false

/-- Each field of `left` that `right` also has can be compared with it. -/
def comparableFields : List (String × Value) → List (String × Value) → Bool
  | [], _ => true
  | (name, field) :: rest, right =>
    (match right.lookup name with
      | some other => comparable field other
      | none => true) && comparableFields rest right
end

/-- A finite float as a numerator over `10 ^ scale`. -/
def FloatValue.numerator : FloatValue → Int
  | .finite negative magnitude _ => if negative then -(magnitude : Int) else magnitude
  | _ => 0

def FloatValue.denominator : FloatValue → Nat
  | .finite _ _ scale => 10 ^ scale
  | _ => 1

/-- Numeric order of two floats that are not NaN: infinities at the ends,
signed zeros equal. -/
def FloatValue.compare : FloatValue → FloatValue → Ordering
  | .infinity true, .infinity true | .infinity false, .infinity false => .eq
  | .infinity true, _ | _, .infinity false => .lt
  | .infinity false, _ | _, .infinity true => .gt
  | left, right =>
    Ord.compare (left.numerator * right.denominator) (right.numerator * left.denominator)

/-- Lexicographic order of two lists, a shorter list first when the shared
items are equal. -/
def lexicographic (compare : α → α → Ordering) : List α → List α → Ordering
  | [], [] => .eq
  | [], _ :: _ => .lt
  | _ :: _, [] => .gt
  | left :: lefts, right :: rights =>
    (compare left right).then (lexicographic compare lefts rights)

/-- The order of two comparable, valid items. Records compare field by field,
by name and then by value, in field-name order. -/
def compare : Value → Value → Ordering
  | .bool left, .bool right => Ord.compare left right
  | .int left, .int right => Ord.compare left right
  | .uint left, .uint right => Ord.compare left right
  | .float left, .float right => left.compare right
  | .duration left, .duration right => Ord.compare left right
  | .str left, .str right => Ord.compare left right
  | .path left, .path right => Ord.compare left right
  | .record left, .record right => fieldsCompare left right
  | _, _ => .eq
where
  fieldsCompare : List (String × Value) → List (String × Value) → Ordering
    | [], [] => .eq
    | [], _ :: _ => .lt
    | _ :: _, [] => .gt
    | (leftName, leftValue) :: lefts, (rightName, rightValue) :: rights =>
      (Ord.compare leftName rightName).then
        ((compare leftValue rightValue).then (fieldsCompare lefts rights))

/-- Which extremum: `min` keeps an item that compares `.lt` with the one it
holds, `max` one that compares `.gt`. -/
inductive Pick where
  | min | max
  deriving DecidableEq, Repr

def Pick.prefers : Pick → Ordering
  | .min => .lt
  | .max => .gt

/-- Walk the input from the left, holding the position of the extremum so far.
Every item is validated, and each is checked comparable with the one held.
An item replaces the held one only when it is strictly preferred, so equal
extrema keep the first. `none` is an empty input, which the stage reports as
`Err`. -/
def selectIndex (pick : Pick) (items : List Value) : Except Unordered (Option Nat) :=
  go items 0 none
where
  go : List Value → Nat → Option (Nat × Value) → Except Unordered (Option Nat)
    | [], _, held => pure (held.map Prod.fst)
    | item :: rest, position, held =>
      if !validate item then throw {} else
      match held with
      | none => go rest (position + 1) (some (position, item))
      | some (heldPosition, heldItem) =>
        if !comparable heldItem item then throw {}
        else if compare item heldItem == pick.prefers then go rest (position + 1) (some (position, item))
        else go rest (position + 1) (some (heldPosition, heldItem))

/-! ### Facts -/

theorem lists_are_not_admitted (name : String) : (Ty.other name).minMaxItem = false := by
  simp [Ty.minMaxItem]

theorem record_admitted_iff (fields : List (String × Ty)) :
    (Ty.record fields).minMaxItem = true ↔ ∀ field ∈ fields, field.2.minMaxItem = true := by
  simp only [Ty.minMaxItem]
  induction fields with
  | nil => simp [Ty.fieldsAdmitted]
  | cons field rest ih => simp [Ty.fieldsAdmitted, ih]

theorem empty_selection_is_none (pick : Pick) : selectIndex pick [] = .ok none := rfl

theorem nan_singleton_fails (pick : Pick) :
    selectIndex pick [.float .nan] = .error {} := by
  simp [selectIndex, selectIndex.go, validate, throw, throwThe, MonadExceptOf.throw]

theorem signed_zeros_compare_equal (leftScale rightScale : Nat) :
    (FloatValue.finite true 0 leftScale).compare (.finite false 0 rightScale) = .eq := by
  simp [FloatValue.compare, FloatValue.numerator]

theorem different_kinds_fail (pick : Pick) (number : Int) (text : String) :
    selectIndex pick [.int number, .str text] = .error {} := by
  simp [selectIndex, selectIndex.go, validate, comparable, throw, throwThe, MonadExceptOf.throw]

theorem negative_infinity_is_least (other : FloatValue) (notNegInf : other ≠ .infinity true) :
    (FloatValue.infinity true).compare other = .lt := by
  cases other with
  | infinity negative => cases negative <;> simp_all [FloatValue.compare]
  | _ => simp [FloatValue.compare]

/-- Of two equal items, `min` and `max` both keep the first. -/
theorem equal_extrema_keep_first (pick : Pick) (first second : Value)
    (valid₁ : validate first = true) (valid₂ : validate second = true)
    (both : comparable first second = true) (equal : compare second first = .eq) :
    selectIndex pick [first, second] = .ok (some 0) := by
  cases pick <;> simp [selectIndex, selectIndex.go, valid₁, valid₂, both, equal, Pick.prefers] <;> rfl

/-- The selected position, when there is one, is a position of the input. -/
theorem selected_in_range (pick : Pick) (items : List Value) (position : Nat)
    (selected : selectIndex pick items = .ok (some position)) : position < items.length := by
  suffices ∀ rest start held, (∀ h ∈ held, h.1 < start) →
      selectIndex.go pick rest start held = .ok (some position) → position < start + rest.length by
    simpa using this items 0 none (by simp) selected
  intro rest
  induction rest with
  | nil =>
    intro start held bound done
    simp only [selectIndex.go, pure, Except.pure, Except.ok.injEq, Option.map_eq_some_iff] at done
    obtain ⟨⟨p, v⟩, mem, rfl⟩ := done
    simpa using bound _ mem
  | cons item rest ih =>
    intro start held bound step
    simp only [selectIndex.go] at step
    split at step
    · cases step
    · have widen : ∀ h ∈ held, h.1 < start + 1 := fun h mem => Nat.lt_succ_of_lt (bound h mem)
      split at step
      · have := ih (start + 1) _ (by simp) step
        simp at this ⊢; omega
      · split at step
        · cases step
        · split at step
          · have := ih (start + 1) _ (by simp) step
            simp at this ⊢; omega
          · rename_i heldPosition heldItem _ _ _
            have := ih (start + 1) _ (by
              intro h mem
              simp at mem
              subst mem
              exact widen _ (by simp_all)) step
            simp at this ⊢; omega

end Xsh.Host.Streams.Extrema
