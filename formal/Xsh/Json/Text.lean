import Xsh.Json.Compatibility
import Xsh.Json.Limits

/-!
SPEC 14, the text `json.encode`, `json.write`, `json.encode_lines` and
`json.write_lines` produce, the set boundary of `.require(Set[T])`, and the
path helpers' argument rules.

* Keys of records and maps are written in the shared string key order
  (`Xsh.Json.Compatibility.sortFields`), in compact and in pretty output.
* Compact output has no whitespace. Pretty output (`pretty: true`) puts each
  item and field on its own line, indented two spaces per level, with `": "`
  after a key; an empty array or object stays `[]` or `{}`.
* A set is written as an array of its elements in key order, so a `Set[Str]`
  is a sorted array of distinct strings.
* `encode_lines` writes each value compactly followed by a line feed. It
  takes at most `Limits.sequenceItems` values and its whole output is within
  `Limits.outputBytes`; it builds the whole text first, so any failure
  produces no text.
* `.require(Set[T])` accepts an array of distinct elements; an element that
  repeats an earlier one fails with `schema` at its index.
* A path segment is a `Str` key or a non-negative `Int` index; anything else
  is a `json-path` error. `json.get(value, path, fallback)` is the fallback
  when the path is missing.

How a Float leaf is spelled is `Xsh.Json.Number.FloatTextReadsBack`; here it
is a parameter.
-/

namespace Xsh.Json.Text

open Xsh.Json.Path

inductive Style where
  | compact
  | pretty
  deriving DecidableEq, Repr

private def hexDigit (value : Nat) : Char :=
  Char.ofNat (if value < 10 then 48 + value else 87 + value)

/-- Escape one character of a JSON string. -/
def escapeChar (value : Char) : String :=
  if value == '"' then "\\\""
  else if value == '\\' then "\\\\"
  else if value.toNat == 8 then "\\b"
  else if value.toNat == 9 then "\\t"
  else if value.toNat == 10 then "\\n"
  else if value.toNat == 12 then "\\f"
  else if value.toNat == 13 then "\\r"
  else if value.toNat < 32 then
    "\\u00" ++ String.ofList [hexDigit (value.toNat / 16), hexDigit (value.toNat % 16)]
  else String.ofList [value]

def quote (text : String) : String :=
  "\"" ++ String.join (text.toList.map escapeChar) ++ "\""

def indentText (level : Nat) : String := String.ofList (List.replicate (2 * level) ' ')

/-- Join encoded parts: compact uses `,`; pretty puts each part on its own
line at `level + 1` and the closing bracket at `level`. -/
def joinParts (style : Style) (level : Nat) (open_ close : String) : List String → String
  | [] => open_ ++ close
  | parts =>
      match style with
      | .compact => open_ ++ String.intercalate "," parts ++ close
      | .pretty =>
          open_ ++ "\n" ++
            String.intercalate ",\n" (parts.map (indentText (level + 1) ++ ·)) ++
            "\n" ++ indentText level ++ close

/-- Insert one rendered field into a list in the shared string key order
(the comparator of `Xsh.Json.Compatibility.sortFields`). -/
def insertRendered (field : String × String) : List (String × String) → List (String × String)
  | [] => [field]
  | next :: rest =>
      if Xsh.Json.Compatibility.stringKeyBefore field.1 next.1 then field :: next :: rest
      else next :: insertRendered field rest

/-- Rendered fields in key order; the keys are the ones `sortFields` orders. -/
def sortRendered (fields : List (String × String)) : List (String × String) :=
  fields.foldr insertRendered []

mutual
/-- The text of a value. `floatText` spells Float leaves. -/
def render (floatText : FiniteFloat → String) (style : Style) (level : Nat) : Value → String
  | .null => "null"
  | .boolean value => if value then "true" else "false"
  | .integer value => toString value
  | .string value => quote value
  | .float bits => floatText bits
  | .array items => joinParts style level "[" "]" (renderItems floatText style level items)
  | .record fields =>
      joinParts style level "{" "}"
        ((sortRendered (renderFields floatText style level fields)).map Prod.snd)
  | .map fields =>
      joinParts style level "{" "}"
        ((sortRendered (renderFields floatText style level fields)).map Prod.snd)

def renderItems (floatText : FiniteFloat → String) (style : Style) (level : Nat) :
    List Value → List String
  | [] => []
  | item :: rest => render floatText style (level + 1) item :: renderItems floatText style level rest

/-- Each field as its key and its text `"key": value`, in source order. -/
def renderFields (floatText : FiniteFloat → String) (style : Style) (level : Nat) :
    List (String × Value) → List (String × String)
  | [] => []
  | (key, item) :: rest =>
      (key, quote key ++ (if style = .pretty then ": " else ":") ++
          render floatText style (level + 1) item) ::
        renderFields floatText style level rest
end

/-- `json.encode(value)` and `json.encode(value, pretty: true)` of a value
that is already JSON-compatible. -/
def encode (floatText : FiniteFloat → String) (pretty : Bool) (value : Value) : String :=
  render floatText (if pretty then .pretty else .compact) 0 value

/-- Why a sequence encode fails. -/
inductive LinesFailure where
  | tooManyItems
  | outputTooLarge
  deriving DecidableEq, Repr

/-- `json.encode_lines(values)`: each value compact and followed by a line
feed, or a failure and no text. -/
def encodeLines (floatText : FiniteFloat → String) (values : List Value) :
    Except LinesFailure String := do
  if Xsh.Json.Limits.sequenceItems < values.length then throw .tooManyItems
  let text := String.join (values.map fun value => encode floatText false value ++ "\n")
  if Xsh.Json.Limits.outputBytes < text.utf8ByteSize then throw .outputTooLarge
  return text

/-- Elements a set can hold: the key types of a `Set[T]` read from JSON. -/
inductive SetKey where
  | int (value : Int)
  | str (value : String)
  | bool (value : Bool)
  deriving DecidableEq, Repr

/-- `.require(Set[T])` over an array whose elements already have type `T`:
the set, or the index of the first element that repeats an earlier one. -/
def requireSet (items : List SetKey) : Except Nat (List SetKey) :=
  let rec go : Nat → List SetKey → List SetKey → Except Nat (List SetKey)
    | _, seen, [] => .ok seen.reverse
    | index, seen, item :: rest =>
        if seen.contains item then .error index else go (index + 1) (item :: seen) rest
  go 0 [] items

/-- A `Set[Str]` in key order, as `json.encode` writes it. -/
def stringSetValue (items : List String) : Value :=
  .array ((Xsh.Json.Compatibility.sortFields (items.map fun item => (item, Value.null))).map
    fun (item, _) => .string item)

/-- A path segment as a script writes it, before it is checked. -/
inductive SegmentArgument where
  | str (value : String)
  | int (value : Int)
  | other
  deriving DecidableEq, Repr

/-- `Str` is a key, a non-negative `Int` an index; anything else is `json-path`. -/
def segment? : SegmentArgument → Option Segment
  | .str key => some (.key key)
  | .int value => indexSegment? value
  | .other => none

def path? (arguments : List SegmentArgument) : Option Path := arguments.mapM segment?

/-- `json.get(value, path, fallback)`. -/
def getOr (value : Value) (path : Path) (fallback : Value) : Value :=
  (getAtPath value path).getD fallback

/-- Every line of `encode_lines` ends with a line feed: the text is the
lines, each followed by `\n`, in order. -/
theorem encode_lines_is_each_value_and_a_newline (floatText : FiniteFloat → String)
    (values : List Value) (text : String) (encoded : encodeLines floatText values = .ok text) :
    text = String.join (values.map fun value => encode floatText false value ++ "\n") := by
  unfold encodeLines at encoded
  by_cases many : Xsh.Json.Limits.sequenceItems < values.length
  · simp [many] at encoded; cases encoded
  · by_cases large : Xsh.Json.Limits.outputBytes <
        (String.join (values.map fun value => encode floatText false value ++ "\n")).utf8ByteSize
    · simp [many, large] at encoded; cases encoded
    · simp [many, large] at encoded
      cases encoded
      rfl

/-- More values than the sequence bound produce no text. -/
theorem encode_lines_rejects_too_many_items (floatText : FiniteFloat → String)
    (values : List Value) (many : Xsh.Json.Limits.sequenceItems < values.length) :
    encodeLines floatText values = .error .tooManyItems := by
  unfold encodeLines; rw [ite_eq_left many]; rfl

/-- An empty container is `[]` or `{}` in both styles. -/
theorem empty_containers_are_bare (floatText : FiniteFloat → String) (style : Style) (level : Nat) :
    render floatText style level (.array []) = "[]" ∧
      render floatText style level (.map []) = "{}" ∧
      render floatText style level (.record []) = "{}" := by
  simp [render, renderItems, renderFields, joinParts, sortRendered]

/-- A key that repeats an earlier element fails at the repeat's index. -/
theorem require_set_rejects_a_repeat (item : SetKey) :
    requireSet [item, item] = .error 1 := by
  simp [requireSet, requireSet.go]

/-- Distinct elements are accepted in their order. -/
theorem require_set_accepts_distinct (items : List SetKey) (distinct : items.Nodup) :
    requireSet items = .ok items := by
  suffices ∀ index seen, (∀ item ∈ items, item ∉ seen) → items.Nodup →
      requireSet.go index seen items = .ok (seen.reverse ++ items) by
    simpa [requireSet] using this 0 [] (by simp) distinct
  clear distinct
  induction items with
  | nil => intro index seen _ _; simp [requireSet.go]
  | cons item rest ih =>
      intro index seen fresh nodup
      have notSeen : item ∉ seen := fresh item (by simp)
      have restFresh : ∀ other ∈ rest, other ∉ item :: seen := by
        intro other member
        simp only [List.mem_cons, not_or]
        refine ⟨?_, fresh other (by simp [member])⟩
        intro same; subst same
        exact (List.nodup_cons.mp nodup).1 member
      have := ih (index + 1) (item :: seen) restFresh (List.nodup_cons.mp nodup).2
      simp [requireSet.go, notSeen, this]

/-- A negative index or a non-key segment makes the whole path a `json-path` error. -/
theorem bad_segment_rejects_the_path (before after : List SegmentArgument) (value : Int)
    (negative : value < 0) :
    path? (before ++ .int value :: after) = none ∧ path? (before ++ .other :: after) = none := by
  have bad : segment? (.int value) = none := by simp [segment?, indexSegment?, negative]
  constructor
  · simp [path?, List.mapM_append, bad]
  · simp [path?, List.mapM_append, segment?]

/-- The fallback is used exactly when the path is missing. -/
theorem get_or_uses_the_fallback_only_when_missing (value fallback : Value) (path : Path) :
    getOr value path fallback = match getAtPath value path with
      | some found => found
      | none => fallback := by
  unfold getOr; cases getAtPath value path <;> rfl

end Xsh.Json.Text
