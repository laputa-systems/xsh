/-!
Section 12.2 of the reference: which signals a hook may name.

A hook names its signal as written, with or without `SIG`, in any case:
`usr1`, `SIGUSR1` and `Usr1` are the same signal. Only the nine signals of
`HookName` are allowed; a number, `KILL`, `STOP`, `PIPE`, a job-control
signal or an unknown name is rejected (`Rejection`), at check time as
`check.signal-hook`. Two hooks whose names normalize to the same signal
conflict (`check.duplicate-signal-hook`), so `TERM` and `SIGTERM` conflict.

A hook is declared only at the top level of an entry script, with a
required effect list (`[]` for none) and no block parameters (`Placement`).
It cannot be exported, and `xshi` does not support hooks.

Names are compared as lists of characters so that the facts below are
checked by the kernel; `normalize` reads a `String` the same way.
Numbers are Linux's: the corpus is recorded on Linux.
-/

namespace Xsh.Host.SignalNames

/-- The signals a hook may name. -/
inductive HookName where
  | hup | int | quit | term | usr1 | usr2 | alrm | xcpu | xfsz
  deriving DecidableEq, Repr

/-- Every hook name, in the order the reference lists them. -/
def HookName.all : List HookName := [.hup, .int, .quit, .term, .usr1, .usr2, .alrm, .xcpu, .xfsz]

/-- The canonical spelling: upper case, without `SIG`. -/
def HookName.chars : HookName → List Char
  | .hup => ['H', 'U', 'P']
  | .int => ['I', 'N', 'T']
  | .quit => ['Q', 'U', 'I', 'T']
  | .term => ['T', 'E', 'R', 'M']
  | .usr1 => ['U', 'S', 'R', '1']
  | .usr2 => ['U', 'S', 'R', '2']
  | .alrm => ['A', 'L', 'R', 'M']
  | .xcpu => ['X', 'C', 'P', 'U']
  | .xfsz => ['X', 'F', 'S', 'Z']

def HookName.text (name : HookName) : String := String.ofList name.chars

/-- The Linux signal number. -/
def HookName.number : HookName → Nat
  | .hup => 1
  | .int => 2
  | .quit => 3
  | .usr1 => 10
  | .usr2 => 12
  | .alrm => 14
  | .term => 15
  | .xcpu => 24
  | .xfsz => 25

/-- `INT` and `TERM` are the signals that cancel a run without a hook (12.1). -/
def HookName.cancels : HookName → Bool
  | .int | .term => true
  | _ => false

/-- Why a hook's signal is rejected. -/
inductive Rejection where
  /-- The signal is given as a number. -/
  | numeric
  /-- `KILL` and `STOP` cannot be caught. -/
  | uncatchable
  /-- `CHLD`, `CONT`, `TSTP`, `TTIN` and `TTOU` report events, not shutdown. -/
  | eventLike
  /-- `PIPE` hooks are not supported. -/
  | pipe
  /-- Any other name. -/
  | unknown
  deriving DecidableEq, Repr

/-- A spelling, upper-cased, read as a canonical hook name. -/
def canonical? (chars : List Char) : Option HookName :=
  HookName.all.find? (fun name => name.chars == chars)

/-- The rejection of an upper-cased name without `SIG` that is not a hook name. -/
def rejection (chars : List Char) : Rejection :=
  if chars == ['K', 'I', 'L', 'L'] || chars == ['S', 'T', 'O', 'P'] then .uncatchable
  else if [['C', 'H', 'L', 'D'], ['C', 'O', 'N', 'T'], ['T', 'S', 'T', 'P'],
      ['T', 'T', 'I', 'N'], ['T', 'T', 'O', 'U']].contains chars then .eventLike
  else if chars == ['P', 'I', 'P', 'E'] then .pipe
  else .unknown

/-- Whether a spelling is a decimal number with an optional sign. -/
def isNumeral : List Char → Bool
  | '+' :: digits | '-' :: digits => !digits.isEmpty && digits.all Char.isDigit
  | digits => !digits.isEmpty && digits.all Char.isDigit

/-- Drop one leading `SIG`. -/
def stripSig : List Char → List Char
  | 'S' :: 'I' :: 'G' :: rest => rest
  | chars => chars

/-- Normalize a spelling that is already upper case. -/
def normalizeUpper (chars : List Char) : Except Rejection HookName :=
  if isNumeral chars then .error .numeric
  else
    let name := stripSig chars
    match canonical? name with
    | some hook => .ok hook
    | none => .error (rejection name)

/-- The signal a hook's spelling names, or why it is rejected. -/
def normalizeChars (chars : List Char) : Except Rejection HookName :=
  normalizeUpper (chars.map Char.toUpper)

def normalize (spelling : String) : Except Rejection HookName :=
  normalizeChars spelling.toList

/-- Two hooks conflict when their spellings name the same signal. -/
def conflict (first second : List Char) : Bool :=
  match normalizeChars first, normalizeChars second with
  | .ok a, .ok b => a == b
  | _, _ => false

theorem canonical_chars (name : HookName) : canonical? name.chars = some name := by
  cases name <;> decide

theorem normalizeUpper_chars (name : HookName) : normalizeUpper name.chars = .ok name := by
  cases name <;> rfl

theorem normalizeUpper_sig (name : HookName) :
    normalizeUpper (['S', 'I', 'G'] ++ name.chars) = .ok name := by
  cases name <;> rfl

theorem numbers_distinct (first second : HookName) (same : first.number = second.number) :
    first = second := by
  cases first <;> cases second <;> simp_all [HookName.number]

theorem uncatchable_rejected :
    normalizeUpper ['K', 'I', 'L', 'L'] = .error .uncatchable ∧
    normalizeUpper ['S', 'I', 'G', 'S', 'T', 'O', 'P'] = .error .uncatchable :=
  ⟨rfl, rfl⟩

theorem pipe_rejected : normalizeUpper ['P', 'I', 'P', 'E'] = .error .pipe := rfl

theorem numbers_rejected (chars : List Char) (numeral : isNumeral chars = true) :
    normalizeUpper chars = .error .numeric := by
  simp [normalizeUpper, numeral]

theorem term_and_sigterm_conflict :
    conflict ['T', 'E', 'R', 'M'] ['S', 'I', 'G', 'T', 'E', 'R', 'M'] = true := by
  decide

theorem only_int_and_term_cancel (name : HookName) :
    name.cancels = true ↔ name = .int ∨ name = .term := by
  cases name <;> simp [HookName.cancels]

/-- Where a hook statement stands. -/
inductive Placement where
  /-- At the top level of the entry script. -/
  | entryTopLevel
  /-- Inside a block or a function body of the entry script. -/
  | nested
  /-- In an imported or loaded module. -/
  | module
  /-- Marked for export. -/
  | exported
  deriving DecidableEq, Repr

/-- The check-time diagnostic for a hook's placement, if it is rejected. -/
def Placement.diagnostic : Placement → Option String
  | .entryTopLevel => none
  | .nested | .exported => some "check.signal-hook"
  | .module => some "check.signal-hook-module"

/-- The diagnostic for a rejected name. -/
def Rejection.diagnostic (_ : Rejection) : String := "check.signal-hook"

/-- The diagnostic for a second hook on the same signal. -/
def duplicateDiagnostic : String := "check.duplicate-signal-hook"

theorem only_entry_top_level_allowed (placement : Placement) :
    placement.diagnostic = none ↔ placement = .entryTopLevel := by
  cases placement <;> simp [Placement.diagnostic]

end Xsh.Host.SignalNames
