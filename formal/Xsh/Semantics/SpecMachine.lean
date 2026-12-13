import Xsh.Semantics.CoreControl
import Xsh.Semantics.Conversion
import Xsh.Syntax.Grammar.NumberLiteral

/-! An executable machine for `CoreControl.runScript`, for the spec cases
(`formal/tests/spec/*.xsh`).

The machine is the language's meaning where Lean defines it: literals as the
lexer reads them (SPEC section 2, `Syntax.Grammar.NumberLiteral`), the
runtime errors with their kinds, the case file's own names, and each declared
name in its own cell. Every declared type is `Any`, because the checker's
types are the checker's business (SPEC 5); a case program has already passed
`xsht check`. Forms the machine does not model give the `unsupported` error,
which `SpecCases` reports as a case it cannot judge. -/

namespace Xsh.Semantics.SpecMachine

open Xsh.Foundation
open Xsh.Values
open Xsh.Values.FloatOps
open Xsh.Core
open Xsh.Semantics.Environments
open Xsh.Semantics.CoreWorld
open Xsh.Semantics.CoreWrites
open Xsh.Semantics.CoreStatements
open Xsh.Semantics.CoreEval
open Xsh.Semantics.CoreControl

/-- Declarations are named by their spelling; runtime identities and sources
are not observed by spec cases. -/
abbrev SpecValue := Value String Unit Unit

/-- No values are streams, callables, schemes or generics by contract; every
reference is valid. -/
def world : World String Unit Unit where
  membership := {
    entryFields := fun _ => []
    stream := fun _ _ => False
    callable := fun _ _ => False
    scheme := fun _ _ => False
    generic := fun _ _ => False
  }
  references := fun _ => True

def decisions : Decisions world where
  contracts := {
    stream := fun _ _ => isFalse (fun ⟨_, held, _⟩ => held)
    callable := fun _ _ => isFalse (fun ⟨_, held, _⟩ => held)
    scheme := fun _ _ => instDecidableFalse
    generic := fun _ _ => instDecidableFalse
  }
  references := fun _ => instDecidableTrue

/-! ## Errors -/

/-- A runtime error by its kind and message, as the runtime raises it. -/
def runtimeError (kind message : String) : SpecValue :=
  .error
    { family := "", variant := "", kind := kind, message := message, payload := [],
      facets := [], span := none, contexts := [], cause := none, abort := none }

/-- The assertion failure's nominal identity and user message projection.
    Source-dependent condition and operand details belong to the diagnostic
    renderer. The case machine can observe the user text without those details. -/
def assertionError (message : Option SpecValue) : SpecValue :=
  let text := match message with
    | some (.scalar (.string text)) => text
    | _ => "assertion failed"
  .error
    { family := "AssertionError", variant := "Failed", kind := "AssertionError.Failed",
      message := text, payload := [("message", .scalar (.string text))],
      facets := [], span := none, contexts := [], cause := none, abort := none }

/-- The kind of a form the machine does not model. -/
def unsupportedKind : String := "spec-machine-unsupported"

/-- The error of a form the machine does not model. -/
def unsupported (what : String) : SpecValue := runtimeError unsupportedKind what

/-- The runtime kind and message of an integer fault (`src/runtime`). -/
def integerError : IntegerOps.IntegerFault → SpecValue
  | .overflow => runtimeError "integer-overflow" "integer overflow"
  | .divisionByZero => runtimeError "division-by-zero" "division by zero"

/-- The runtime kind and message of a duration fault
(`DurationArithmeticError::diagnostic` in `src/duration.rs`). -/
def durationError : DurationOps.DurationFault → SpecValue
  | .overflow => runtimeError "duration-overflow" "Duration arithmetic exceeds representable milliseconds"
  | .underflow => runtimeError "duration-underflow" "Duration subtraction would be negative"
  | .negativeFactor => runtimeError "duration-negative-factor" "Duration multiplier must be nonnegative"
  | .nonpositiveDivisor => runtimeError "division-by-zero" "Duration divisor must be positive"
  | .intervalOverflow => runtimeError "integer-overflow" "Duration interval count exceeds Int"

def errors : Errors String Unit Unit where
  integer := integerError
  duration := durationError
  indexOutOfRange := runtimeError "index-out-of-range" "index out of range"
  missingField := runtimeError "missing-field" "missing field"
  mapMissing := runtimeError "map-missing" "map has no such key"
  bitset := runtimeError "integer-bitset" "bitset operands must be nonnegative"
  floatConversion := runtimeError "float-conversion" "Float is not an Int"
  parseFloat := runtimeError "parse-float" "not a Float"
  matchNoArm := runtimeError "match-no-arm" "match did not match any arm"
  streamEmpty := runtimeError "stream-empty" "stream was empty"
  listGet := fun index => runtimeError "index-out-of-range" s!"list index {index} is out of bounds"
  mapGet := fun _ => runtimeError "map-missing" "map has no such key"
  textByteSlice := fun message => runtimeError "text-byte-slice" message
  described := runtimeError

/-- The kind of a failure's error, when it has one. -/
def failureKind : Failure String Unit Unit → Option String
  | .runtime (.error data) | .raised (.error data) => some data.kind
  | .runtime (.processError data) | .raised (.processError data) => some data.kind
  | _ => none

/-! ## Literals (SPEC section 2) -/

/-- An `Int` token's value: an integer, or a size's byte count. -/
def integerLiteral (lexeme : String) : Option IntValue :=
  match Xsh.Syntax.Grammar.readInt lexeme.toUTF8.toList with
  | .value (.int value) => some value
  | .value (.size bytes) => some bytes.toInt
  | _ => none

def floatLiteral (lexeme : String) : Option FloatBits :=
  match Xsh.Syntax.Grammar.readFloat lexeme.toUTF8.toList with
  | .value (.float bits) => some bits
  | _ => none

def durationLiteral (lexeme : String) : Option DurationValue :=
  match Xsh.Syntax.Grammar.readDuration lexeme.toUTF8.toList with
  | .value (.duration value) => some value
  | _ => none

def literals : Literals where
  integer := integerLiteral
  float := floatLiteral
  duration := durationLiteral

/-! ## The machine -/

/-- The expression context of a case file whose names are spelled by
`spelling`. Functions come from the statement machine's closures. -/
def context (spelling : Xsh.Syntax.RawName → String) : Context String Unit Unit where
  literals := literals
  errors := errors
  policy := quietNaNPolicy
  spelling := spelling
  functions := fun _ => none
  sameDeclaration := fun left right => left == right
  sameIdentity := fun _ _ => true
  sameSource := fun _ _ => true

/-- The binder of a declared name: the name and its scope depth, which
`check.duplicate-name` makes unique within an activation. -/
def binder (name : Xsh.Syntax.RawName) (depth : Nat) : BinderId :=
  ⟨⟨(name.word.val * 65536 + depth) % 4294967296, Nat.mod_lt _ (by decide)⟩⟩

def resolution (spelling : Xsh.Syntax.RawName → String) : Oracles world where
  spelling := spelling
  evaluate := fun _ store _ => .error (.runtime (unsupported "evaluate oracle"), store)
  selector := fun _ store _ _ => .error (.runtime (unsupported "selector oracle"), store)
  declaration := fun environment declared =>
    let found := binder declared environment.names.length
    some (found, ⟨0, found⟩, .primitive .any)
  argv := fun _ => none

/-- Compound assignment where the evaluator does not define the operator. -/
def fallbackOperate : Operate String Unit Unit := fun _ _ _ => .error (unsupported "compound assignment")

private def conversionTarget (spelling : Xsh.Syntax.RawName → String) :
    Xsh.Syntax.TypeExpr → Option (ValueType String)
  | .named name =>
    match spelling name with
    | "Int" => some (.primitive .integer)
    | "UInt" => some (.primitive .unsignedInteger)
    | "Float" => some (.primitive .float)
    | "Str" => some (.primitive .string)
    | "Path" => some (.primitive .path)
    | _ => none
  | _ => none

/-- The concrete types needed by spec-case signatures and annotations. -/
private def caseType (spelling : Xsh.Syntax.RawName → String) :
    Xsh.Syntax.TypeExpr → Option (ValueType String)
  | .result payload => do
    return .result (← caseType spelling payload) (.primitive .error)
  | .resultWith payload error => do
    return .result (← caseType spelling payload) (← caseType spelling error)
  | .named name =>
    match spelling name with
    | "Bool" => some (.primitive .boolean)
    | "Unit" => some (.primitive .unit)
    | "Error" => some (.primitive .error)
    | _ => conversionTarget spelling (.named name)
  | _ => none

/-- The machine for a case program whose names are spelled by `spelling` and
whose top-level statements are `program`. -/
def machine (spelling : Xsh.Syntax.RawName → String) (program : List Xsh.Syntax.Statement) :
    Machine world where
  context := context spelling
  decisions := decisions
  raises := {
    indexOutOfRange := errors.indexOutOfRange
    missingKey := errors.missingField
    schema := runtimeError "schema" "value does not fit its schema"
    nulArgv := runtimeError "nul-argv" "argument holds a NUL byte"
  }
  operate := operate (context spelling) fallbackOperate
  resolution := resolution spelling
  assertion := assertionError
  activationStep := 1
  conversion := fun value target =>
    (conversionTarget spelling target).bind fun ty =>
      Conversion.convert ⟨world.membership, decisions.contracts, ⟨fun _ => none⟩⟩ "SchemaError" errors value ty
  typeOf := caseType spelling
  resultSubject := fun _ _ => true
  callableReference := fun _ => ⟨()⟩
  callableCell := fun _ => none
  declarations := program
  identity := spelling
  argumentError := fun fault expected found =>
    match fault with
    | .tooMany | .missing _ =>
      runtimeError "argument" s!"expected {expected} arguments, found {found}"
    | .unknownName label => runtimeError "argument" s!"unknown argument {label}"
    | .duplicate label => runtimeError "argument" s!"argument {label} supplied twice"
  uninitialized := fun name => runtimeError "uninitialized" s!"`{spelling name}` is read before it is bound"
  enums := ⟨fun _ => none⟩
  schemaFamily := "SchemaError"
  exitStatus := runtimeError "exit-status" "exit status outside 0 to 255"
  retryClock := fun _ => 0
  streamReference := fun _ => ⟨()⟩
  streamIndex := fun _ => none
  hostVariables := []
  envMissing := fun name => runtimeError "env-missing" s!"environment variable {name} is not set"
  invalidUtf8 := fun name => runtimeError "invalid-utf8" s!"{name} is not UTF-8"
  startDirectory := ⟨[47], by decide⟩
  directoryError := fun _ => some (unsupported "cd")

/-- A frame with nothing bound, at the program's start. -/
def start : Frame world := Frame.ofScope ⟨emptyLexicalEnvironment, []⟩ (fun _ => none) [] none ⟨0, [], none⟩

/-- Runs a case program with `fuel`. -/
def run (spelling : Xsh.Syntax.RawName → String) (fuel : Nat) (program : List Xsh.Syntax.Statement) :
    Exec world :=
  runScript (machine spelling program) fuel start program

/-- The value bound to `name` when a run ends normally. -/
def bound (name : Xsh.Syntax.RawName) : Exec world → Option SpecValue
  | .normal frame =>
    match frame.environment.cellOf name with
    | .ok cell => (frame.store cell).map fun found => found.contents.value
    | .error _ => none
  | _ => none

end Xsh.Semantics.SpecMachine
