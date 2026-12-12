import Xsh.Json.Path

/-!
SPEC 14, the bounds every codec applies, JSON included. Exceeding any of them
is `CodecError.Limit` (which implements `CaptureLimit`), never a truncated or
partial value.

A value is counted as the event stream the codec reads or writes: one event
per scalar and per object key, and two per container (its start and its end).
Entries are a container's items, or an object's keys. Nesting counts the
containers that are open at once.
-/

namespace Xsh.Json.Limits

open Xsh.Json.Path

def mebibyte : Nat := 1024 * 1024

/-- Supplied text is at most 64 MiB of UTF-8. -/
def inputBytes : Nat := 64 * mebibyte
/-- One scalar string (or byte string) is at most 16 MiB. -/
def scalarBytes : Nat := 16 * mebibyte
/-- At most 128 containers are open at once. -/
def nesting : Nat := 128
/-- One container holds at most 1,000,000 entries. -/
def entries : Nat := 1000000
/-- One value is at most 4,000,000 events. -/
def events : Nat := 4000000
/-- Encoded output is at most 128 MiB. -/
def outputBytes : Nat := 128 * mebibyte
/-- `encode_lines`, `write_lines` and the sequence operations take at most
1,000,000 items. -/
def sequenceItems : Nat := 1000000

/-- Which bound a value or text exceeded. -/
inductive Exceeded where
  | input
  | scalar
  | nesting
  | entries
  | events
  | output
  | sequenceItems
  deriving DecidableEq, Repr

mutual
/-- The events of a value: one per scalar, one per object key, and a start
and an end per container. -/
def valueEvents : Value → Nat
  | .array items => 2 + itemEvents items
  | .record fields => 2 + fieldEvents fields
  | .map fields => 2 + fieldEvents fields
  | _ => 1

def itemEvents : List Value → Nat
  | [] => 0
  | item :: rest => valueEvents item + itemEvents rest

def fieldEvents : List (String × Value) → Nat
  | [] => 0
  | (_, item) :: rest => 1 + valueEvents item + fieldEvents rest
end

mutual
/-- How many containers are open at once at the deepest point. -/
def depth : Value → Nat
  | .array items => 1 + itemsDepth items
  | .record fields => 1 + fieldsDepth fields
  | .map fields => 1 + fieldsDepth fields
  | _ => 0

def itemsDepth : List Value → Nat
  | [] => 0
  | item :: rest => max (depth item) (itemsDepth rest)

def fieldsDepth : List (String × Value) → Nat
  | [] => 0
  | (_, item) :: rest => max (depth item) (fieldsDepth rest)
end

/-- A scalar's size in bytes, for the string bound. -/
def scalarSize (text : String) : Nat := text.utf8ByteSize

/-- Every bound that a single value must meet, as a check. Entries and scalar
sizes are checked by the decoder and encoder as they go; this states the
value-wide ones. -/
def checkValue (value : Value) : Except Exceeded Unit := do
  if nesting < depth value then throw .nesting
  if events < valueEvents value then throw .events

/-- A scalar has no containers and is one event. -/
theorem scalar_is_one_event_at_depth_zero (value : Value)
    (scalar : ∀ items, value ≠ .array items) (notRecord : ∀ fields, value ≠ .record fields)
    (notMap : ∀ fields, value ≠ .map fields) :
    valueEvents value = 1 ∧ depth value = 0 := by
  cases value <;> simp_all [valueEvents, depth]

/-- An empty container is its start and its end, one level deep. -/
theorem empty_array_events : valueEvents (.array []) = 2 ∧ depth (.array []) = 1 := by
  simp [valueEvents, itemEvents, depth, itemsDepth]

/-- Wrapping a value in a one-item array adds one level and two events. -/
theorem wrap_adds_one_level (value : Value) :
    depth (.array [value]) = depth value + 1 ∧
      valueEvents (.array [value]) = valueEvents value + 2 := by
  simp [depth, itemsDepth, valueEvents, itemEvents]
  omega

/-- 128 nested arrays are within the nesting bound and 129 are not. -/
def nested : Nat → Value
  | 0 => .array []
  | n + 1 => .array [nested n]

theorem nested_depth (n : Nat) : depth (nested n) = n + 1 := by
  induction n with
  | zero => simp [nested, depth, itemsDepth]
  | succ n ih => simp [nested, depth, itemsDepth, ih]; omega

theorem nesting_bound_is_exact :
    depth (nested 127) ≤ nesting ∧ nesting < depth (nested 128) := by
  simp [nested_depth, nesting]

end Xsh.Json.Limits
