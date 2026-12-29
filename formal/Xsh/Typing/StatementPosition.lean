/-! SPEC §8.1. The inputs are a checked expression's position, type class and
    special form. Parsing, inference, assignability and the typing of the
    enclosing body supply these inputs. This judgment governs consumption of
    the value and the diagnostic when there is no legal consumer. -/
namespace Xsh.Typing.StatementPosition

/-- A script tail is eligible only when an implicit entry call will not follow.
    A tail which constructs or captures the expected Result is a value tail. -/
inductive Site where
  | initializer | argument | operand | payload | condition | valueTail
  | statement | unitTail | resultUnitTail | scriptTail
  deriving DecidableEq, Repr

inductive Form where
  | ordinary | discardableSuccess | inertConstructor | plainRun | statusRun
  deriving DecidableEq, Repr

inductive TypeClass where
  | unit | resultUnit | bool | int | uint | otherResult | other
  deriving DecidableEq, Repr

inductive Verdict where
  | useValue | discard | propagate | exitStatus | assertSuccess
  | boolStatement | ignoredResult | unitMismatch
  deriving DecidableEq, Repr

def classify (site : Site) (ty : TypeClass) (form : Form := .ordinary) : Verdict :=
  match site with
  | .initializer | .argument | .operand | .payload | .condition | .valueTail => .useValue
  | .statement | .unitTail | .resultUnitTail | .scriptTail =>
    match form, ty with
    | .plainRun, _ => .assertSuccess
    | .statusRun, _ => .discard
    | _, .bool => .boolStatement
    | _, .unit => .discard
    | _, .resultUnit => .propagate
    | _, .otherResult =>
      if site == .resultUnitTail then .unitMismatch else .ignoredResult
    | .discardableSuccess, _ | .inertConstructor, _ => .discard
    | _, .int | _, .uint =>
      if site == .scriptTail then .exitStatus
      else if site == .unitTail || site == .resultUnitTail then .unitMismatch
      else .ignoredResult
    | _, .other =>
      if site == .unitTail || site == .resultUnitTail then .unitMismatch else .ignoredResult

def Verdict.diagnostic : Verdict → String
  | .boolStatement => "check.bool-statement"
  | .ignoredResult => "check.ignored-result"
  | .unitMismatch => "check.type-mismatch"
  | _ => "-"

theorem ordinary_statement_verdicts :
    classify .statement .unit = .discard ∧
    classify .statement .resultUnit = .propagate ∧
    classify .statement .bool = .boolStatement ∧
    classify .statement .otherResult = .ignoredResult ∧
    classify .statement .other = .ignoredResult ∧
    classify .statement .int = .ignoredResult ∧
    classify .statement .uint = .ignoredResult ∧
    classify .scriptTail .int = .exitStatus ∧
    classify .scriptTail .uint = .exitStatus ∧
    classify .valueTail .bool = .useValue ∧
    classify .valueTail .resultUnit = .useValue ∧
    classify .statement .other .discardableSuccess = .discard ∧
    classify .statement .otherResult .discardableSuccess = .ignoredResult := by decide

/-- Only ordinary concrete types. Deferred and erroneous inference is outside
    this judgment. -/
inductive AssertionType where
  | bool | str | other
  deriving DecidableEq

def assertionDiagnostics (condition : AssertionType) (message : Option AssertionType) : List String :=
  (if condition == .bool then [] else ["check.assert-condition"]) ++
  (match message with
   | none | some .str => []
   | some _ => ["check.assert-message"])

theorem concrete_assertion_verdicts :
    assertionDiagnostics .other (some .str) = ["check.assert-condition"] ∧
    assertionDiagnostics .bool (some .other) = ["check.assert-message"] ∧
    assertionDiagnostics .bool (some .str) = [] ∧
    assertionDiagnostics .bool none = [] := by decide

end Xsh.Typing.StatementPosition
