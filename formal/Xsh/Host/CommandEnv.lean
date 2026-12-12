import Xsh.Host.Scope

/-!
Section 10.5 of the reference: reading and writing the environment.

The environment is evaluator state (`Xsh.Host.Scope.Env`), not a binding.
`e"NAME"`, `env.Str.NAME` and `env.get("NAME")` read the same `Result[Str]`
(`readStr`): `env-missing` for an unset variable and `invalid-utf8` for a
value that is not UTF-8; bytes are never decoded lossily, and children still
inherit such values unchanged. `env.get_or(name, fallback)` falls back only
for an unset variable, where `e"NAME" ?? fallback` falls back on any `Err`
(`get_or_differs_from_fallback_only_on_invalid_utf8`).

The typed readers `env.int`, `env.bool` and `env.path` use their fallback
only for an unset variable and fail on a present value they cannot convert
(`readInt`, `readBool`, `readPath`). `env.Path.NAME` and `env.PathList.NAME`
read native bytes, and a search path is split on `:` as it was joined
(`Xsh.Host.Scope.path_list_round_trips`). `env.list()` and `env.entries()`
return every variable in bytewise name order (`listed`); `env.list()` fails
at the first invalid UTF-8 name or value, checking the name first, and
`env.entries()` keeps the bytes.

`e"NAME" = value` sets a variable. The value converts as an overlay value does
(`Xsh.Host.Scope.envBytes`): `null`, optionals, `Bytes` and lists other than
`List[Path]` are `check.env-value`, and a value with NUL fails at run time.
Only `=` assigns (`check.assign-target` otherwise), and there is no unset. The
write lasts until the innermost enclosing `env` scope ends, and outside any
`env` scope for the rest of the script; a `cd` scope restores only the
directory (`Xsh.Host.Scope.env_scope_undoes_writes`,
`Xsh.Host.Scope.cd_keeps_environment_writes`). Every later child inherits it,
and a `NAME=value` word on a `run` overrides it for that child alone. Reads
and writes need the `env` effect.

`env.PATH` is a view of the `PATH` entries: `prepend` and `append` add an
entry at either end, `pop` removes the last (`env-path-empty` when there is
none), and each writes the joined list back (`pathPrepend`, `pathAppend`,
`pathPop`). Each read captures the entries of that moment.
-/

namespace Xsh.Host.CommandEnv

open Xsh.Host Xsh.Host.Scope

/-- The UTF-8 text of some bytes, if they are valid UTF-8. -/
def decode (bytes : Bytes) : Option String :=
  String.fromUTF8? (ByteArray.mk bytes.toArray)

/-- Why a read failed, by its error kind. -/
inductive ReadError where
  | missing
  | invalidUtf8
  /-- `env.int` found a value that is not an integer (`env-int`). -/
  | notInt
  /-- `env.PATH.pop()` on an empty list (`env-path-empty`). -/
  | pathEmpty
  deriving DecidableEq, Repr

/-- The error kind as the runtime names it. -/
def ReadError.kind : ReadError → String
  | .missing => "env-missing"
  | .invalidUtf8 => "invalid-utf8"
  | .notInt => "env-int"
  | .pathEmpty => "env-path-empty"

/-- `e"NAME"`, `env.Str.NAME` and `env.get("NAME")`. -/
def readStr (env : Env) (name : Bytes) : Except ReadError String :=
  match env.get name with
  | none => .error .missing
  | some value =>
    match decode value with
    | some text => .ok text
    | none => .error .invalidUtf8

/-- `env.get_or(name, fallback)`: the fallback only for an unset variable. -/
def readStrOr (env : Env) (name : Bytes) (fallback : String) : Except ReadError String :=
  match readStr env name with
  | .error .missing => .ok fallback
  | result => result

/-- `e"NAME" ?? fallback`: the fallback for any `Err`. -/
def readStrElse (env : Env) (name : Bytes) (fallback : String) : String :=
  match readStr env name with
  | .ok text => text
  | .error _ => fallback

theorem get_or_differs_from_fallback_only_on_invalid_utf8 (env : Env) (name : Bytes)
    (fallback : String) :
    readStrOr env name fallback = .ok (readStrElse env name fallback) ∨
      readStr env name = .error .invalidUtf8 := by
  unfold readStrOr readStrElse
  cases h : readStr env name with
  | ok text => simp
  | error err =>
    cases err with
    | missing => simp
    | invalidUtf8 => exact .inr rfl
    | notInt =>
      simp only [readStr] at h
      split at h <;> (try split at h) <;> simp at h
    | pathEmpty =>
      simp only [readStr] at h
      split at h <;> (try split at h) <;> simp at h

/-- Unicode `White_Space`, which `env.int` and `env.bool` trim from both ends. -/
def isSpace (char : Char) : Bool :=
  let code := char.toNat
  (0x09 ≤ code && code ≤ 0x0D) || code == 0x20 || code == 0x85 || code == 0xA0 ||
    code == 0x1680 || (0x2000 ≤ code && code ≤ 0x200A) || code == 0x2028 ||
    code == 0x2029 || code == 0x202F || code == 0x205F || code == 0x3000

/-- The text without leading and trailing `isSpace` characters. -/
def trimmed (text : String) : List Char :=
  ((text.toList.dropWhile isSpace).reverse.dropWhile isSpace).reverse

/-- ASCII digits as a number, or nothing when the list is empty or holds
anything else. -/
def digits (chars : List Char) : Option Nat :=
  if chars.isEmpty || !chars.all Char.isDigit then none
  else some (chars.foldl (fun value char => value * 10 + (char.toNat - '0'.toNat)) 0)

/-- An `Int` in signed 64-bit range, with an optional `+` or `-` and at least
one ASCII digit. -/
def parseInt (chars : List Char) : Option Int :=
  let (negative, rest) := match chars with
    | '-' :: rest => (true, rest)
    | '+' :: rest => (false, rest)
    | rest => (false, rest)
  match digits rest with
  | none => none
  | some magnitude =>
    let value : Int := if negative then -(magnitude : Int) else magnitude
    if -(2 ^ 63 : Int) ≤ value ∧ value < 2 ^ 63 then some value else none

/-- `env.int(name, fallback)`. -/
def readInt (env : Env) (name : Bytes) (fallback : Int) : Except ReadError Int :=
  match env.get name with
  | none => .ok fallback
  | some value =>
    match decode value with
    | none => .error .invalidUtf8
    | some text =>
      match parseInt (trimmed text) with
      | some number => .ok number
      | none => .error .notInt

/-- `env.bool(name, fallback)`: `1`, `true`, `yes` or `on` in ASCII case and
with surrounding whitespace is true, any other text is false. -/
def readBool (env : Env) (name : Bytes) (fallback : Bool) : Except ReadError Bool :=
  match env.get name with
  | none => .ok fallback
  | some value =>
    match decode value with
    | none => .error .invalidUtf8
    | some text =>
      .ok ((trimmed text).map Char.toLower ∈ ["1", "true", "yes", "on"].map String.toList)

/-- `env.path(name, fallback)` and `env.Path.NAME` with a fallback: native bytes. -/
def readPath (env : Env) (name : Bytes) (fallback : Bytes) : Bytes :=
  (env.get name).getD fallback

/-- `env.PathList.NAME`: the entries of a search path. -/
def readPathList (env : Env) (name : Bytes) : Except ReadError (List Bytes) :=
  match env.get name with
  | none => .error .missing
  | some value => .ok (splitPathList value)

theorem typed_readers_fall_back_only_when_unset (env : Env) (name : Bytes) (number : Int)
    (flag : Bool) (path : Bytes) (unset : env.get name = none) :
    readInt env name number = .ok number ∧ readBool env name flag = .ok flag ∧
      readPath env name path = path := by
  simp [readInt, readBool, readPath, unset]

theorem present_value_ignores_fallback (env : Env) (name value : Bytes) (number : Int)
    (present : env.get name = some value) (other : Int) :
    readInt env name number = readInt env name other := by
  simp [readInt, present]

/-! ## Listing -/

/-- Bytewise order on names. -/
def byteLess : Bytes → Bytes → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs => if a < b then true else if a = b then byteLess as bs else false

/-- Insert an entry in bytewise name order. -/
def insertSorted (entry : Bytes × Bytes) : List (Bytes × Bytes) → List (Bytes × Bytes)
  | [] => [entry]
  | other :: rest =>
    if byteLess entry.1 other.1 then entry :: other :: rest else other :: insertSorted entry rest

/-- `env.entries()`: every variable with its bytes, in bytewise name order. -/
def listed (env : Env) : List (Bytes × Bytes) :=
  env.foldr insertSorted []

/-- `env.list()`: the same entries as text, failing at the first entry whose
name, then value, is not UTF-8. -/
def listText (env : Env) : Except ReadError (List (String × String)) :=
  (listed env).mapM fun (name, value) =>
    match decode name, decode value with
    | some name, some value => .ok (name, value)
    | _, _ => .error .invalidUtf8

private theorem insertSorted_length (entry : Bytes × Bytes) (entries : List (Bytes × Bytes)) :
    (insertSorted entry entries).length = entries.length + 1 := by
  induction entries with
  | nil => rfl
  | cons other rest ih =>
    simp only [insertSorted]
    split <;> simp [ih]

theorem entries_lists_every_variable (env : Env) : (listed env).length = env.length := by
  induction env with
  | nil => rfl
  | cons entry rest ih => simp [listed, insertSorted_length, ← ih]

/-! ## `env.PATH` -/

/-- The `PATH` entries, as `env.PATH` reads them: none when unset. -/
def pathEntries (env : Env) : List Bytes :=
  match env.get (utf8 "PATH") with
  | none => []
  | some value => splitPathList value

def pathPrepend (env : Env) (entry : Bytes) : Env :=
  env.set (utf8 "PATH") (joinPathList (entry :: pathEntries env))

def pathAppend (env : Env) (entry : Bytes) : Env :=
  env.set (utf8 "PATH") (joinPathList (pathEntries env ++ [entry]))

/-- `env.PATH.pop()`: the last entry, and the environment without it. -/
def pathPop (env : Env) : Except ReadError (Bytes × Env) :=
  match (pathEntries env).getLast? with
  | none => .error .pathEmpty
  | some last => .ok (last, env.set (utf8 "PATH") (joinPathList (pathEntries env).dropLast))

private theorem lookup_set (env : Env) (name value : Bytes) : (env.set name value).get name = some value := by
  unfold Env.set Env.get
  induction env with
  | nil => simp
  | cons head rest ih =>
    obtain ⟨key, old⟩ := head
    rw [List.filter_cons]
    by_cases h : (key != name) = true
    · simp only [h, ↓reduceIte, List.cons_append]
      rw [List.lookup]
      have ne : (name == key) = false := beq_eq_false_iff_ne.mpr (Ne.symm (bne_iff_ne.mp h))
      rw [ne]
      exact ih
    · simp only [Bool.not_eq_true] at h
      simp only [h, Bool.false_eq_true, ↓reduceIte]
      exact ih

/-- A write is read back: `e"NAME" = value` then `e"NAME"` gives the value. -/
theorem assignment_reads_back (env : Env) (name value : Bytes) :
    (env.set name value).get name = some value := lookup_set env name value

theorem prepend_puts_entry_first (env : Env) (entry : Bytes)
    (noSeparator : ∀ item ∈ entry :: pathEntries env, separator ∉ item) :
    pathEntries (pathPrepend env entry) = entry :: pathEntries env := by
  simp only [pathEntries, pathPrepend, lookup_set]
  exact path_list_round_trips _ (by simp) noSeparator

end Xsh.Host.CommandEnv
