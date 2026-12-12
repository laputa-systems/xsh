import Xsh.Host.Trace

/-!
Section 11.4 of the reference: how XSH values become argv items, and the
command vector of a run form (11.1).

Every argv item is a byte string without NUL. `item` converts one scalar:
`Str` as UTF-8, `Path` as its native bytes, `Int` and `UInt` in decimal,
`Bool` as `true` or `false`. A union value converts as the member it is, so
it has no case of its own. A list contributes items only through `@` or a
standalone interpolation (`standalone`, `splice`), one item per element.
Every other kind of value is rejected (`Kind`): at check time where its type
is known (`check.argv-conversion`), and at run time otherwise. The checker
rejects an unchecked `Any` before it reaches a command (`check.dynamic-boundary`,
5.3), so a checked script meets only the NUL and empty-vector rejections at run
time. Nothing splits, globs or expands a value: `run rm $file` passes exactly
one item whatever `file` holds. Convert other values explicitly (`.utf8()?`,
`.pid`); a `Path` goes as itself, so `.display()` before a sink only replaces
its bytes that are not UTF-8. A `Duration` also converts, to its literal
spelling (`5s`, `1500ms`); that conversion is not modeled here yet.

Every place that hands bytes to the operating system converts this way: the
argv of a run form and `spawn`, the `argv` and `target` of
`process.command_argv`, the name given to `process.which`, the `args` of
`test.run_script` and `test.expect`, the values of an `env` scope overlay,
and the `env` of a command plan or a native test run (`test.run_script`,
`test.run_xsh`, `test.run_xsht_trace`). An argument list built ahead of the
command has type `List[Str]`, `List[Path]` or `List[Union[Str, Path]]`.
-/

namespace Xsh.Host.Argv

open Xsh.Host

/-- The kinds of values that never become an argv item. -/
inductive Kind where
  | null | bytes | record | map | result | status | error | handle | callable | unit
  deriving DecidableEq, Repr

/-- A value as argv conversion sees it. -/
inductive Value where
  | str (text : String)
  | path (bytes : Bytes)
  | int (value : Int)
  | uint (value : Nat)
  | bool (value : Bool)
  | list (items : List Value)
  | rejected (kind : Kind)
  deriving Repr

/-- Why a value did not convert. -/
inductive Rejection where
  /-- A kind of value that has no argv conversion (`check.argv-conversion`). -/
  | kind (kind : Kind)
  /-- A list where one item is needed: in a word, or as an element of a list. -/
  | list
  /-- A splice of a value that is not a list. -/
  | notAList
  /-- The converted bytes contain NUL. -/
  | nul
  /-- A spliced command vector with no element names no program
  (`ProcessError.InvalidTarget`). -/
  | emptyTarget
  deriving DecidableEq, Repr

/-- Bytes with no NUL pass; bytes with NUL are rejected. -/
def checkNul (bytes : Bytes) : Except Rejection Bytes :=
  if 0 ∈ bytes then .error .nul else .ok bytes

/-- The bytes of one scalar value, before the NUL check. -/
def scalarBytes : Value → Except Rejection Bytes
  | .str text => .ok (utf8 text)
  | .path bytes => .ok bytes
  | .int value => .ok (utf8 (toString value))
  | .uint value => .ok (utf8 (toString value))
  | .bool value => .ok (utf8 (if value then "true" else "false"))
  | .list _ => .error .list
  | .rejected kind => .error (.kind kind)

/-- One argv item: a scalar value converted and checked for NUL. -/
def item (value : Value) : Except Rejection Bytes :=
  scalarBytes value >>= checkNul

/-- `@value`: each element of a list becomes one item, in order. -/
def splice : Value → Except Rejection (List Bytes)
  | .list items => items.mapM item
  | _ => .error .notAList

/-- A standalone interpolation: a list splices as `@` does, any other value is one item. -/
def standalone : Value → Except Rejection (List Bytes)
  | .list items => items.mapM item
  | value => (fun bytes => [bytes]) <$> item value

/-- One classified command argument. -/
inductive Arg where
  /-- A word or an interpolation inside a larger word: always exactly one item. -/
  | word (value : Value)
  /-- A standalone interpolation `$name` or `${expr}`. -/
  | standalone (value : Value)
  /-- `@name`, `@(expr)` or `@g"glob"`. -/
  | splice (value : Value)
  deriving Repr

/-- The items one argument contributes. -/
def Arg.items : Arg → Except Rejection (List Bytes)
  | .word value => (fun bytes => [bytes]) <$> item value
  | .standalone value => Argv.standalone value
  | .splice value => Argv.splice value

/-- The items of an argument list, left to right. -/
def args (arguments : List Arg) : Except Rejection (List Bytes) :=
  List.flatten <$> arguments.mapM Arg.items

/-- The target of a run form (11.1). -/
inductive Target where
  /-- A target written in place, or a standalone interpolation: exactly one item. -/
  | single (value : Value)
  /-- `run @argv`: the vector's first element is the target and the rest lead the arguments. -/
  | vector (value : Value)
  deriving Repr

/-- The target and the vector the child receives. The child's `argv[0]` is the
target as written, not the path it resolves to. -/
def command (target : Target) (arguments : List Arg) : Except Rejection (Bytes × List Bytes) := do
  let rest ← args arguments
  match target with
  | .single value =>
    let first ← item value
    return (first, first :: rest)
  | .vector value =>
    match ← splice value with
    | [] => throw .emptyTarget
    | first :: leading => return (first, first :: leading ++ rest)

theorem str_is_one_item_without_splitting (text : String) (noNul : 0 ∉ utf8 text) :
    standalone (.str text) = .ok [utf8 text] := by
  simp [standalone, item, scalarBytes, checkNul, noNul, bind, Except.bind, Functor.map,
    Except.map]

theorem path_is_native_bytes (bytes : Bytes) (noNul : 0 ∉ bytes) :
    item (.path bytes) = .ok bytes := by
  simp [item, scalarBytes, checkNul, noNul, bind, Except.bind]

theorem nul_is_rejected (value : Value) (bytes : Bytes) (converted : scalarBytes value = .ok bytes)
    (hasNul : 0 ∈ bytes) : item value = .error .nul := by
  simp [item, converted, checkNul, hasNul, bind, Except.bind]

theorem rejected_kinds_never_convert (kind : Kind) :
    item (.rejected kind) = .error (.kind kind) ∧ standalone (.rejected kind) = .error (.kind kind) := by
  constructor <;> rfl

theorem list_in_word_is_rejected (items : List Value) :
    Arg.items (.word (.list items)) = .error .list := rfl

theorem standalone_list_splices (items : List Value) :
    standalone (.list items) = splice (.list items) := rfl

private theorem mapM_item_length : ∀ (items : List Value) (bytes : List Bytes),
    items.mapM item = .ok bytes → bytes.length = items.length
  | [], bytes, converted => by
    simp [List.mapM_nil, pure, Except.pure] at converted
    subst converted
    rfl
  | value :: rest, bytes, converted => by
    rw [List.mapM_cons] at converted
    cases hItem : item value with
    | error rejection => simp [hItem, bind, Except.bind] at converted
    | ok first =>
      cases hRest : rest.mapM item with
      | error rejection => simp [hItem, hRest, bind, Except.bind] at converted
      | ok others =>
        simp [hItem, hRest, bind, Except.bind, pure, Except.pure] at converted
        subst converted
        simp [mapM_item_length rest others hRest]

theorem splice_keeps_one_item_per_element (items : List Value) (bytes : List Bytes)
    (converted : splice (.list items) = .ok bytes) : bytes.length = items.length :=
  mapM_item_length items bytes converted

theorem integer_is_decimal (value : Int) :
    item (.int value) = checkNul (utf8 (toString value)) := rfl

theorem empty_vector_names_no_program (arguments : List Arg) :
    command (.vector (.list [])) arguments = .error .emptyTarget ∨
      ∃ rejection, args arguments = .error rejection := by
  unfold command
  cases h : args arguments with
  | error rejection => exact .inr ⟨rejection, rfl⟩
  | ok rest => exact .inl rfl

theorem target_is_argv_zero (value : Value) (arguments : List Arg) (target : Bytes)
    (argv : List Bytes) (built : command (.single value) arguments = .ok (target, argv)) :
    argv.head? = some target := by
  unfold command at built
  cases hArgs : args arguments with
  | error rejection => simp [hArgs, bind, Except.bind] at built
  | ok rest =>
    cases hItem : item value with
    | error rejection => simp [hArgs, hItem, bind, Except.bind] at built
    | ok first =>
      simp [hArgs, hItem, bind, Except.bind, pure, Except.pure] at built
      obtain ⟨rfl, rfl⟩ := built
      rfl

end Xsh.Host.Argv
