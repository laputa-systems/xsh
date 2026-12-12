import Xsh.Host.Argv

/-!
Sections 10.1 and 10.2 of the reference: which statements are commands, and
how the arguments of a command become argv items.

A command statement is a core command (`print`, `eprint`) or a `run` form.
`classify` states, from the name a statement starts with and the token after
it, whether the statement is a command, an expression, or a check failure:
a standard-module API written in command style is `check.module-command-syntax`,
a user `proc` written in command style is `check.proc-command-syntax`, and a
statement whose leading name is followed by `|>` or a binary operator
(including `and`, `or`, `in`, `not in` and `is`) is an expression. Which tokens
form a statement is the grammar's (`Xsh.Syntax.Grammar`); this module starts
from the classified pieces.

Each command argument is a word, a splice or a typed argument (`ArgSyntax`).
A word is adjacent parts with no whitespace between them, and it is always one
argument: nothing splits, globs, tilde-expands or brace-expands it. A word that
is exactly one interpolation is a standalone interpolation, which splices a
`List` as `@` does (`Xsh.Host.Argv.standalone`). An interpolation inside a
larger word contributes its display bytes to that one argument: a `Path` its
native bytes, a scalar its display text, and a list is rejected. A typed
argument (`f"..."`, `p"..."`, `fp"..."`, an unspaced call or index chain, or a
parenthesized expression) passes its value as a standalone interpolation does,
so `(name)` means the same as `$name` (`lint.command-value` reports the
parenthesized spelling as redundant). A `\` line continuation separates two
arguments exactly as a space does (`arguments_append`).
-/

namespace Xsh.Host.Command

open Xsh.Host Xsh.Host.Argv

/-! ## 10.1 Command statements -/

/-- What the name at the start of a statement refers to. -/
inductive Head where
  /-- `print` or `eprint`. These names cannot be redefined (`check.core-command-shadow`). -/
  | coreCommand
  /-- `run` and its forms. -/
  | runForm
  /-- A standard-module API, such as `json.write`. -/
  | moduleApi
  /-- A user `proc`. -/
  | userProc
  /-- Any other name: a binding, a field path, a type. -/
  | other
  deriving DecidableEq, Repr

/-- The token after the leading name, as the statement classification sees it. -/
inductive Next where
  /-- `|>`. -/
  | pipe
  /-- A binary operator, including `and`, `or`, `in`, `not in` and `is`. -/
  | binaryOp
  /-- A word, splice or typed argument: the start of a command's arguments. -/
  | argument
  /-- `(`, an expression call. -/
  | call
  /-- The statement ends after the name. -/
  | statementEnd
  deriving DecidableEq, Repr

/-- What a statement is. -/
inductive Statement where
  | command
  | expression
  /-- Rejected at check time with this diagnostic code. -/
  | rejected (code : String)
  deriving DecidableEq, Repr

/-- The classification of a statement by its leading name and the token after it. -/
def classify : Head → Next → Statement
  | .runForm, _ => .command
  | _, .pipe => .expression
  | _, .binaryOp => .expression
  | .coreCommand, _ => .command
  | .moduleApi, .argument => .rejected "check.module-command-syntax"
  | .userProc, .argument => .rejected "check.proc-command-syntax"
  | _, _ => .expression

/-- A `proc` declaration named like a core command. -/
def declarationCheck (name : String) : Option String :=
  if name = "print" ∨ name = "eprint" then some "check.core-command-shadow" else none

theorem standard_apis_are_never_commands (next : Next) :
    classify .moduleApi next ≠ .command := by
  cases next <;> simp [classify]

theorem procs_are_never_commands (next : Next) :
    classify .userProc next ≠ .command := by
  cases next <;> simp [classify]

theorem operator_after_name_is_expression (head : Head) (next : Next)
    (notRun : head ≠ .runForm) (operator : next = .pipe ∨ next = .binaryOp) :
    classify head next = .expression := by
  cases head <;> rcases operator with rfl | rfl <;> simp_all [classify]

theorem commands_are_core_commands_or_run_forms (head : Head) (next : Next)
    (isCommand : classify head next = .command) : head = .coreCommand ∨ head = .runForm := by
  cases head <;> cases next <;> simp_all [classify]

theorem core_commands_cannot_be_redefined :
    declarationCheck "print" = some "check.core-command-shadow" ∧
      declarationCheck "eprint" = some "check.core-command-shadow" := by
  simp [declarationCheck]

/-! ## 10.2 Command arguments -/

/-- One part of a word. -/
inductive Part where
  /-- Bare text or the bytes of a quoted string. -/
  | text (bytes : Bytes)
  /-- `${expr}`, `$name` or `$name.field`: the value it interpolates. -/
  | interp (value : Value)
  /-- An interpolated value that argv conversion does not take but display
  conversion does, such as a `Float` or `Duration`, as its display text. -/
  | display (text : String)
  deriving Repr

/-- One command argument as written. -/
inductive ArgSyntax where
  /-- Adjacent parts with no whitespace between them. -/
  | word (parts : List Part)
  /-- `@name`, `@(expr)` or `@g"glob"` (the glob's matches as a list of paths). -/
  | splice (value : Value)
  /-- `f"..."`, `p"..."`, `fp"..."`, an unspaced chain with a call or index, or `(expr)`. -/
  | typed (value : Value)
  deriving Repr

/-- The bytes a part contributes inside a larger word: display conversion. -/
def Part.contribution : Part → Except Rejection Bytes
  | .text raw => .ok raw
  | .interp value => scalarBytes value
  | .display shown => .ok (utf8 shown)

/-- The bytes of a word of several parts, concatenated in order. -/
def wordBytes (parts : List Part) : Except Rejection Bytes :=
  List.flatten <$> parts.mapM Part.contribution

/-- How argv conversion sees an argument (`Xsh.Host.Argv.Arg`). A word that is
one interpolation is a standalone interpolation; any other word is one item
holding its bytes. -/
def classifyArg : ArgSyntax → Except Rejection Arg
  | .word [.interp value] => .ok (.standalone value)
  | .word parts => (fun bytes => Arg.word (.path bytes)) <$> wordBytes parts
  | .splice value => .ok (.splice value)
  | .typed value => .ok (.standalone value)

/-- The argv items of an argument list, left to right. -/
def arguments (written : List ArgSyntax) : Except Rejection (List Bytes) := do
  Argv.args (← written.mapM classifyArg)

theorem parenthesized_name_is_dollar_name (value : Value) :
    classifyArg (.typed value) = classifyArg (.word [.interp value]) := rfl

theorem standalone_list_interpolation_splices (items : List Value) :
    (classifyArg (.word [.interp (.list items)]) >>= Arg.items) =
      (classifyArg (.splice (.list items)) >>= Arg.items) := rfl

/-- A word that converts is exactly one argv item, whatever its bytes hold
(spaces, `*`, `~`, `{`): words are never split or expanded. -/
theorem word_is_one_item (parts : List Part) (single : ∀ value, parts ≠ [.interp value])
    (bytes : Bytes) (converted : wordBytes parts = .ok bytes) (noNul : 0 ∉ bytes) :
    (classifyArg (.word parts) >>= Arg.items) = .ok [bytes] := by
  have h : classifyArg (.word parts) = .ok (.word (.path bytes)) := by
    match parts, single with
    | [Part.interp value], single => exact absurd rfl (single value)
    | [], _ => simp_all [classifyArg, Functor.map, Except.map]
    | [Part.text b], _ => simp_all [classifyArg, Functor.map, Except.map]
    | [Part.display t], _ => simp_all [classifyArg, Functor.map, Except.map]
    | _ :: _ :: _, _ => simp_all [classifyArg, Functor.map, Except.map]
  simp [h, bind, Except.bind, Arg.items, item, scalarBytes, checkNul, noNul, Functor.map,
    Except.map]

theorem list_inside_larger_word_is_rejected (items : List Value) :
    Part.contribution (.interp (.list items)) = .error .list := rfl

/-- A path inside a larger word contributes its native bytes. -/
theorem path_part_is_native_bytes (bytes : Bytes) : Part.contribution (.interp (.path bytes)) = .ok bytes := rfl

private theorem mapM_append {α β ε : Type} (f : α → Except ε β) :
    ∀ (xs ys : List α), (xs ++ ys).mapM f = (do
      let a ← xs.mapM f
      let b ← ys.mapM f
      return a ++ b)
  | [], ys => by
    cases h : ys.mapM f <;> simp [h, bind, Except.bind, pure, Except.pure]
  | x :: xs, ys => by
    simp only [List.cons_append, List.mapM_cons, mapM_append f xs ys]
    cases f x <;> cases xs.mapM f <;> cases ys.mapM f <;>
      simp [bind, Except.bind, pure, Except.pure]

/-- Arguments split over lines with `\` are the same list as on one line:
when each run of arguments converts, the two runs together give the items of
each, in order. -/
theorem arguments_append (first second : List ArgSyntax) (a b : List Bytes)
    (firstItems : arguments first = .ok a) (secondItems : arguments second = .ok b) :
    arguments (first ++ second) = .ok (a ++ b) := by
  unfold arguments Argv.args at *
  cases h1 : first.mapM classifyArg with
  | error e => simp [h1, bind, Except.bind] at firstItems
  | ok args1 =>
    cases h2 : second.mapM classifyArg with
    | error e => simp [h2, bind, Except.bind] at secondItems
    | ok args2 =>
      simp only [h1, h2, bind, Except.bind] at firstItems secondItems
      cases h3 : args1.mapM Arg.items with
      | error e => simp [h3, Functor.map, Except.map] at firstItems
      | ok items1 =>
        cases h4 : args2.mapM Arg.items with
        | error e => simp [h4, Functor.map, Except.map] at secondItems
        | ok items2 =>
          simp only [h3, h4, Functor.map, Except.map, Except.ok.injEq] at firstItems secondItems
          subst firstItems secondItems
          rw [mapM_append, h1, h2]
          simp only [bind, Except.bind, pure, Except.pure]
          rw [mapM_append, h3, h4]
          simp [bind, Except.bind, pure, Except.pure, Functor.map, Except.map]

end Xsh.Host.Command
