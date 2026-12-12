import Xsh.Syntax.Core
import Xsh.Syntax.Grammar.Productions

/-!
# Sugar forms

This module defines XSH's sugar forms (SPEC 8.6 and 8.7) by their expansions.
A sugar statement means exactly the core statement its expansion builds:
checking, lowering and execution read only the expansion, which is why
`Xsh.Syntax.Statement.sugar` keeps the form and its expansion and nothing else.

`Form` is the surface record of each form, with the operands the user wrote.
Each `expand*` function is total and builds an `Xsh.Syntax.Statement`; it
mirrors the Rust function of the same form:

| Form | Lean | Rust |
| --- | --- | --- |
| `STMT when COND` | `expandWhen` | `expand_when` in `src/syntax/parser/sugar.rs` |
| `STMT unless COND` | `expandUnless` | `expand_unless` in `src/syntax/parser/sugar.rs` |
| `guard COND else { ... }` | `expandGuard` | `expand_guard` in `src/syntax/parser/sugar.rs` |
| `for INDEX, ITEM in SOURCE { ... }` | `expandForIndex` | `expand_for_index` in `src/syntax/parser/sugar.rs` |
| `fail MESSAGE`, `fail .Variant(...)` | `expandFail` | `expand_fail` in `src/syntax/parser/sugar.rs` |
| `wait until COND within LIMIT [every I \| backoff F..C]` | `expandWaitUntil` | `expand_wait_until` in `src/syntax/parser/wait_until.rs` |
| `atomically replace DEST as NAME { ... }` | `expandAtomically` | `expand_atomically` in `src/syntax/parser/atomically.rs` |

`render` prints a statement as `xsht desugar` prints it. The golden cases at
the end hold a source, its surface tree and the text `xsht desugar` prints for
it, and prove `render (expand surface) = text` by `decide +kernel`. The test
`lean_sugar_cases_are_what_xsht_desugar_prints` in
`crates/xsht/src/sugar_expansion_tests.rs` reads every case from this file and
fails when `xsht desugar` of its source prints anything else, so the Rust
parser and this definition cannot drift on these cases. `sugarRustDigest`
records the BLAKE3 digest of the seven Rust functions; a Cargo test fails when
that code changes, so a change to an expansion is made here too.

What this does not show: that the parser builds the surface tree from the
source (the cases state it, and the Rust test checks only the printed
expansion), and anything about the meaning of the core statements, which
`Semantics/CoreControl` defines. The renderer covers the core forms the cases
use, at unbounded line width, with no comments and no blank lines written by
the author; any other form prints as `<unsupported>`. `Syntax.Core` has no
f-string, format path, run form in expression position or pattern test, so the
cases write their operands without them.
-/

namespace Xsh.Syntax.Sugar

open Xsh.Foundation
open Xsh.Syntax

/-! ## Names -/

/-- The names an expansion writes. `dest`, `delay` and `cap` are hidden
locals: the Rust parser binds them as `%dest`, `%delay` and `%cap`, which no
identifier can spell, so an expansion never captures a name its operands
use. `xsht desugar` prints each under a fresh name the source spells nowhere
(`dest_1`). Every other field is an ordinary name: a module (`error`, `fs`,
`time`), a function or method (`failure`, `temp_sibling`, `remove`, `rename`,
`sleep`), a named argument (`missing_ok`, `to`, `overwrite`), a type (`Path`,
`Duration`), a constructor (`Err`) or a record field (`index`, `value`). -/
structure Names where
  error : RawName
  failure : RawName
  err : RawName
  fs : RawName
  tempSibling : RawName
  path : RawName
  remove : RawName
  missingOk : RawName
  rename : RawName
  to : RawName
  overwrite : RawName
  time : RawName
  sleep : RawName
  duration : RawName
  index : RawName
  value : RawName
  dest : RawName
  delay : RawName
  cap : RawName

/-! ## Surface forms -/

/-- How long `wait until` sleeps between two tests. -/
inductive Pace where
  /-- No `every` or `backoff`: `100ms`. -/
  | default
  /-- `every INTERVAL`. -/
  | every (interval : Expr)
  /-- `backoff FIRST..CAP`. -/
  | backoff (first cap : Expr)

/-- A surface statement: a core statement, or a sugar form with the operands
as written. Blocks hold surface statements, so sugar nests in sugar. -/
inductive Form where
  | core (statement : Statement)
  /-- `PAYLOAD when CONDITION`. -/
  | when (payload : Form) (condition : Expr)
  /-- `PAYLOAD unless CONDITION`. -/
  | unless (payload : Form) (condition : Expr)
  /-- `guard CONDITION else { OTHERWISE }`. -/
  | guard (condition : Expr) (otherwise : List Form)
  /-- `for INDEX, ITEM in SOURCE { BODY }`. -/
  | forIndex (index : RawName) (item : BindingTarget) (source : Expr) (body : List Form)
  /-- `fail FAILURE`: a message, or a leading-dot variant. -/
  | fail (failure : Expr)
  /-- `wait until CONDITION within LIMIT` with its pace. -/
  | waitUntil (condition limit : Expr) (pace : Pace)
  /-- `atomically replace DESTINATION as NAME { BODY }`. -/
  | atomically (destination : Expr) (name : RawName) (body : List Form)

/-! ## Expansions -/

/-- `STMT when CONDITION` is `if CONDITION { STMT }`. -/
def expandWhen (payload : Statement) (condition : Expr) : Statement :=
  .ifStmt [(condition, [payload])] none

/-- `STMT unless CONDITION` is `if CONDITION {} else { STMT }`. The condition
is not negated, so it may be a `Status` and keeps its own diagnostics. -/
def expandUnless (payload : Statement) (condition : Expr) : Statement :=
  .ifStmt [(condition, [])] (some [payload])

/-- `guard CONDITION else { BLOCK }` is `if CONDITION {} else { BLOCK }`. The
checker also requires the block to leave (`check.guard-fallthrough`); that
rule is static and is not part of the expansion. -/
def expandGuard (condition : Expr) (otherwise : List Statement) : Statement :=
  .ifStmt [(condition, [])] (some otherwise)

/-- `for INDEX, ITEM in SOURCE { BODY }` is
`for {index: INDEX, value: ITEM} in SOURCE |> enumerate() { BODY }`: the
`enumerate` stage yields one `{index, value}` record per item, and the record
target binds its fields to the names the user wrote. -/
def expandForIndex (names : Names) (index : RawName) (item : BindingTarget)
    (source : Expr) (body : List Statement) : Statement :=
  .forStmt (.record [(names.index, .name index), (names.value, item)] false)
    (.structuredPipeline source [.stream .enumerate [] none]) body

/-- A leading-dot name, alone or called, is a variant of the error family the
function declares; any other failure is a message. -/
def isVariant : Expr → Bool
  | .dotVariant .. => true
  | .field .item _ => true
  | .call (.field .item _) _ => true
  | _ => false

/-- The error a `fail` returns: the variant itself, or
`error.failure(MESSAGE)`. The call names the module function even where
`error` is a local, as the Rust expansion's interned names do. -/
def failureError (names : Names) (failure : Expr) : Expr :=
  if isVariant failure then failure
  else .call (.field (.ident names.error) names.failure) [.positional failure]

/-- `fail MESSAGE` is `return Err(error.failure(MESSAGE))`, and
`fail .Variant(...)` is `return Err(.Variant(...))`. -/
def expandFail (names : Names) (failure : Expr) : Statement :=
  .returnValue (some (.call (.ident names.err) [.positional (failureError names failure)]))

/-- The interval `wait until` sleeps with no `every` or `backoff`. -/
def defaultInterval : Expr := .literal (.duration "100ms")

/-- The doubling step of a backoff: `%delay = if %delay > %cap / 2 { %cap }
else { %delay * 2 }`. Comparing with half the cap keeps the doubling from
overflowing. -/
def backoffStep (names : Names) : Statement :=
  .assign (.name names.delay) .set
    (.ifExpr
      [(.binary .gt (.ident names.delay)
          (.binary .div (.ident names.cap) (.literal (.integer "2"))),
        .valueBlock [.expression (.ident names.cap)])]
      (.valueBlock [.expression (.binary .mul (.ident names.delay) (.literal (.integer "2")))]))

/-- `wait until CONDITION within LIMIT every INTERVAL` is

```text
{
  let %delay: Duration = INTERVAL
  (within LIMIT {
    loop {
      if CONDITION { break }
      time.sleep(%delay)
    }
  })?
}
```

With no pace the interval is `100ms`. With `backoff FIRST..CAP`, `%delay` is
a `var` that starts at `FIRST`, `let %cap: Duration = CAP` follows it, and the
loop ends with `backoffStep`. The interval and the cap are read once, before
the scope is entered; the `?` makes a passed deadline the statement's
failure. -/
def expandWaitUntil (names : Names) (condition limit : Expr) (pace : Pace) : Statement :=
  let durationType : TypeExpr := .named names.duration
  let (kind, first, capBinding, step) : BindingKind × Expr × List Statement × List Statement :=
    match pace with
    | .default => (.letBinding, defaultInterval, [], [])
    | .every interval => (.letBinding, interval, [], [])
    | .backoff first cap =>
        (.var, first, [.binding .letBinding (.name names.cap) (some durationType) cap],
          [backoffStep names])
  let iteration : List Statement :=
    [.ifStmt [(condition, [.breakStmt none])] none,
     .expression (.call (.field (.ident names.time) names.sleep) [.positional (.ident names.delay)])]
      ++ step
  .expression (.valueBlock
    ([.binding kind (.name names.delay) (some durationType) first] ++ capBinding ++
      [.expression (.tryExpr (.contextScope .within limit [.loopStmt iteration]))]))

/-- `atomically replace DEST as NAME { BODY }` is

```text
{
  let %dest: Path = DEST
  let NAME: Path = fs.temp_sibling(%dest)?
  defer NAME.remove(missing_ok: true)
  { BODY }
  NAME.rename(to: %dest, overwrite: true)?
}
```

The rename is the last statement, so it runs only when the body ran to its
end; the removal is a plain `defer`, so a body that leaves early leaves no
temporary path behind, and after the rename `missing_ok` accepts that nothing
is there. -/
def expandAtomically (names : Names) (destination : Expr) (name : RawName)
    (body : List Statement) : Statement :=
  let pathType : TypeExpr := .named names.path
  let yes : Expr := .literal (.bool true)
  .expression (.valueBlock [
    .binding .letBinding (.name names.dest) (some pathType) destination,
    .binding .letBinding (.name name) (some pathType)
      (.tryExpr (.call (.field (.ident names.fs) names.tempSibling) [.positional (.ident names.dest)])),
    .defer .exit (.call (.field (.ident name) names.remove) [.named names.missingOk yes]),
    .expression (.valueBlock body),
    .expression (.tryExpr (.call (.field (.ident name) names.rename)
      [.named names.to (.ident names.dest), .named names.overwrite yes]))])

mutual
  /-- The core statement a surface statement stands for: a core statement
  is itself, and a sugar form is `Statement.sugar` with its expansion, whose
  blocks hold the lowered statements. -/
  def Form.lower (names : Names) : Form → Statement
    | .core statement => statement
    | .when payload condition =>
        .sugar .whenForm (expandWhen (payload.lower names) condition)
    | .unless payload condition =>
        .sugar .unlessForm (expandUnless (payload.lower names) condition)
    | .guard condition otherwise =>
        .sugar .guardForm (expandGuard condition (Form.lowerAll names otherwise))
    | .forIndex index item source body =>
        .sugar .forIndex (expandForIndex names index item source (Form.lowerAll names body))
    | .fail failure => .sugar .failForm (expandFail names failure)
    | .waitUntil condition limit pace =>
        .sugar .waitUntil (expandWaitUntil names condition limit pace)
    | .atomically destination name body =>
        .sugar .atomically (expandAtomically names destination name (Form.lowerAll names body))

  def Form.lowerAll (names : Names) : List Form → List Statement
    | [] => []
    | form :: rest => form.lower names :: Form.lowerAll names rest
end

/-- The expansion of a surface statement: what a sugar statement means, and a
core statement itself. -/
def Form.expand (names : Names) (form : Form) : Statement :=
  match form.lower names with
  | .sugar _ expansion => expansion
  | statement => statement

/-- The sugar form of a surface statement, if it is one. -/
def Form.sugarForm : Form → Option SugarForm
  | .core _ => none
  | .when .. => some .whenForm
  | .unless .. => some .unlessForm
  | .guard .. => some .guardForm
  | .forIndex .. => some .forIndex
  | .fail .. => some .failForm
  | .waitUntil .. => some .waitUntil
  | .atomically .. => some .atomically

/-- A sugar statement is read through its expansion. -/
theorem lower_is_sugar_of_expand (names : Names) (form : Form) (sugar : SugarForm)
    (h : form.sugarForm = some sugar) :
    form.lower names = .sugar sugar (form.expand names) := by
  cases form <;> simp_all [Form.sugarForm, Form.lower, Form.expand]

/-- The payload of `unless` sits in the `else` branch and the condition is
kept as written, never negated. -/
theorem unless_keeps_its_condition (names : Names) (payload : Form) (condition : Expr) :
    (Form.unless payload condition).expand names =
      .ifStmt [(condition, [])] (some [payload.lower names]) := rfl

/-- `fail` is a `return`, so it leaves the function and not an enclosing
`try` or `retry`. -/
theorem fail_is_a_return (names : Names) (failure : Expr) :
    ∃ value, (Form.fail failure).expand names = .returnValue (some value) := ⟨_, rfl⟩

/-! ## Rendering as `xsht desugar` prints -/

/-- The spelling of each stream stage, in `StreamStageKind` order, and
whether it takes `()` with no arguments and no block. -/
def stageSpelling : StreamStageKind → String × Bool
  | .whereStage => ("where", false) | .map => ("map", false) | .parMap => ("par-map", false)
  | .each => ("each", false) | .batch => ("batch", false) | .sort => ("sort", false)
  | .sortBy => ("sort-by", false) | .take => ("take", true) | .drop => ("drop", true)
  | .first => ("first", true) | .last => ("last", true) | .uniqueBy => ("unique-by", false)
  | .enumerate => ("enumerate", true) | .zip => ("zip", true) | .range => ("range", true)
  | .repeatStage => ("repeat", true) | .tee => ("tee", false) | .sum => ("sum", false)
  | .min => ("min", false) | .max => ("max", false) | .groupBy => ("group-by", false)
  | .fold => ("fold", true) | .reduce => ("reduce", true) | .flatMap => ("flat-map", false)
  | .any => ("any", false) | .all => ("all", false) | .shuffle => ("shuffle", false)
  | .tablePrint => ("table.print", false) | .textStreamLines => ("text.lines", false)
  | .bytesChunks => ("bytes.chunks", false) | .jsonLines => ("json.lines", false)
  | .jsonStream => ("json.stream", false) | .count => ("count", true)
  | .collect => ("collect", true) | .reduceBy => ("reduce-by", false)

/-- A binary operator's spelling and precedence, from the grammar's operator
table; a left-associative operator parenthesizes an equal right operand. -/
def binarySpelling (op : BinaryOp) : String × Nat × Bool :=
  match Grammar.binaryOperators.find? (fun entry => entry.op == op) with
  | some entry => (entry.spelling, entry.precedence, entry.associativity == .left)
  | none => ("<unsupported>", 0, true)

/-- How tightly an expression binds as an operand: postfix and primary forms
bind tightest, prefix forms at `Grammar.prefixPrecedence`, binary forms at
their table precedence, and block-headed forms and pipelines not at all. -/
def exprPrecedence : Expr → Nat
  | .binary op _ _ => (binarySpelling op).2.1
  | .unary .. => Grammar.prefixPrecedence
  | .structuredPipeline .. | .pipeline .. | .contextScope .. | .ifExpr .. | .matchExpr ..
  | .valueBlock .. | .spawn .. | .wait .. | .convert .. | .require .. => 0
  | _ => 10

def joinWith (separator : String) : List String → String
  | [] => ""
  | [one] => one
  | first :: rest => first ++ separator ++ joinWith separator rest

def indentation : Nat → String
  | 0 => ""
  | depth + 1 => "  " ++ indentation depth

def bindingKeyword : BindingKind → String
  | .const => "const"
  | .letBinding => "let"
  | .var => "var"

def assignSpelling : AssignOp → String
  | .set => "=" | .add => "+=" | .sub => "-=" | .mul => "*=" | .div => "/=" | .rem => "%="

def literalText : Literal → String
  | .null => "null"
  | .bool true => "true"
  | .bool false => "false"
  | .integer lexeme | .float lexeme | .duration lexeme | .path lexeme | .regex lexeme => lexeme
  | .string value => "\"" ++ value ++ "\""
  | .bytes _ => "<unsupported>"

/-- A statement whose layout is a block statement's: a multi-line one is
followed by one blank line. A sugar statement is laid out as its expansion. -/
def isControlFlow : Statement → Bool
  | .ifStmt .. | .whileStmt .. | .forStmt .. | .loopStmt .. | .matchStmt .. => true
  | .sugar _ expansion => isControlFlow expansion
  | _ => false

section Printer

-- `spell` gives the printed spelling of each name.
variable (spell : RawName → String)

def typeText : TypeExpr → String
  | .named name => spell name
  | _ => "<unsupported>"

mutual
  def targetText : Nat → BindingTarget → String
    | 0, _ => "<unsupported>"
    | _ + 1, .name name => spell name
    | _ + 1, .discard => "_"
    | fuel + 1, .record fields hasRest =>
        let shown := fields.map fun (field, target) =>
          match target with
          | .name bound => if bound == field then spell field
              else spell field ++ ": " ++ spell bound
          | other => spell field ++ ": " ++ targetText fuel other
        "{" ++ joinWith ", " (shown ++ if hasRest then ["..."] else []) ++ "}"
end

mutual
  /-- The one-line rendering of an expression, if it has one. -/
  def flatExpr : Nat → Expr → Option String
    | 0, _ => none
    | fuel + 1, expression => match expression with
      | .literal value => some (literalText value)
      | .ident name => some (spell name)
      | .item => some "."
      | .list elements => do
          let shown ← elements.mapM (flatExpr fuel)
          pure ("[" ++ joinWith ", " shown ++ "]")
      | .record fields => do
          let shown ← fields.mapM (flatRecordField fuel)
          pure ("{" ++ joinWith ", " shown ++ "}")
      | .unary op value => do
          let shown ← flatOperand fuel Grammar.prefixPrecedence value
          pure ((match op with | .not => "! " | .neg => "-") ++ shown)
      | .binary op left right => do
          let (spelling, precedence, leftAssociative) := binarySpelling op
          let leftShown ← flatOperand fuel (if leftAssociative then precedence else precedence + 1) left
          let rightShown ← flatOperand fuel (if leftAssociative then precedence + 1 else precedence) right
          pure (leftShown ++ " " ++ spelling ++ " " ++ rightShown)
      | .call callee arguments => do
          let calleeShown ← flatOperand fuel 10 callee
          let shown ← arguments.mapM (flatArgument fuel)
          pure (calleeShown ++ "(" ++ joinWith ", " shown ++ ")")
      | .field .item name => some ("." ++ spell name)
      | .field base name => do
          let baseShown ← flatOperand fuel 10 base
          pure (baseShown ++ "." ++ spell name)
      | .tryExpr value => do
          let shown ← flatOperand fuel 10 value
          pure (shown ++ "?")
      | .dotVariant _ name none => some ("." ++ spell name)
      | .dotVariant _ name (some arguments) => do
          let shown ← arguments.mapM (flatArgument fuel)
          pure ("." ++ spell name ++ "(" ++ joinWith ", " shown ++ ")")
      | .valueBlock body => flatBlock fuel body
      | .contextScope .within limit body => do
          let limitShown ← flatExpr fuel limit
          let bodyShown ← flatBlock fuel body
          pure ("within " ++ limitShown ++ " " ++ bodyShown)
      | .ifExpr branches otherwise => do
          let shown ← branches.mapM fun (condition, value) => do
            let conditionShown ← flatExpr fuel condition
            let valueShown ← flatBranch fuel value
            pure (conditionShown ++ " " ++ valueShown)
          let otherwiseShown ← flatBranch fuel otherwise
          pure ("if " ++ joinWith " else if " shown ++ " else " ++ otherwiseShown)
      | .structuredPipeline input stages => do
          let inputShown ← flatOperand fuel 1 input
          let shown ← stages.mapM (flatStage fuel)
          pure (joinWith " |> " (inputShown :: shown))
      | _ => none

  /-- An operand, parenthesized when it binds looser than `minimum`. -/
  def flatOperand : Nat → Nat → Expr → Option String
    | 0, _, _ => none
    | fuel + 1, minimum, expression => do
        let shown ← flatExpr fuel expression
        pure (if exprPrecedence expression < minimum then "(" ++ shown ++ ")" else shown)

  def flatArgument : Nat → CallArgument → Option String
    | 0, _ => none
    | fuel + 1, .positional value => flatExpr fuel value
    | fuel + 1, .named name value => do
        let shown ← flatExpr fuel value
        pure (spell name ++ ": " ++ shown)
    | _ + 1, _ => none

  def flatRecordField : Nat → RecordField → Option String
    | 0, _ => none
    | fuel + 1, .named name value => do
        let shown ← flatExpr fuel value
        pure (spell name ++ ": " ++ shown)
    | _ + 1, .shorthand name => some (spell name)
    | _ + 1, _ => none

  /-- An `if` expression's branch value: a block, or a value in braces. -/
  def flatBranch : Nat → Expr → Option String
    | 0, _ => none
    | fuel + 1, .valueBlock body => flatBlock fuel body
    | fuel + 1, value => do
        let shown ← flatExpr fuel value
        pure ("{ " ++ shown ++ " }")

  /-- A stage prints its name, its arguments, and a block of one expression
  as that expression after the name. -/
  def flatStage : Nat → PipeStage → Option String
    | 0, _ => none
    | fuel + 1, .value call => flatExpr fuel call
    | fuel + 1, .stream kind arguments block => do
        let (name, parensWhenEmpty) := stageSpelling kind
        let shown ← arguments.mapM (flatArgument fuel)
        let withArguments :=
          if !arguments.isEmpty || (block.isNone && parensWhenEmpty) then
            name ++ "(" ++ joinWith ", " shown ++ ")"
          else name
        match block with
        | none => pure withArguments
        | some ([], [.expression value]) => do
            let valueShown ← flatExpr fuel value
            pure (withArguments ++ " " ++ valueShown)
        | some ([], body) => do
            let bodyShown ← flatBlock fuel body
            pure (withArguments ++ " " ++ bodyShown)
        | some _ => none

  def flatWord : Nat → WordPart → Option String
    | 0, _ => none
    | _ + 1, .bare text => some text
    | _ + 1, .quoted text => some ("\"" ++ text ++ "\"")
    | fuel + 1, .shorthand value => do
        let shown ← flatExpr fuel value
        pure ("$" ++ shown)
    | fuel + 1, .interpolation value => do
        let shown ← flatExpr fuel value
        pure ("${" ++ shown ++ "}")

  def flatCommandArg : Nat → CommandArg → Option String
    | 0, _ => none
    | fuel + 1, .word parts => do
        let shown ← parts.mapM (flatWord fuel)
        pure (String.join shown)
    | _ + 1, .spliceName name => some ("@" ++ spell name)
    | _ + 1, _ => none

  def flatCommand : Nat → Command → Option String
    | 0, _ => none
    | fuel + 1, .core name arguments => do
        let shown ← arguments.mapM (flatCommandArg fuel)
        let word := match name with | .print => "print" | .eprint => "eprint"
        pure (joinWith " " (word :: shown))
    | fuel + 1, .proc name arguments => do
        let shown ← arguments.mapM (flatCommandArg fuel)
        pure (joinWith " " (spell name :: shown))
    | fuel + 1, .run (.mk [.mk .plain [] [] false target tail] false false) => do
        let targetShown ← flatCommandArg fuel target
        let shown ← tail.mapM fun
          | .argument argument => flatCommandArg fuel argument
          | .redirection _ => none
        pure (joinWith " " ("run" :: targetShown :: shown))
    | _ + 1, _ => none

  /-- The one-line rendering of a statement, if it has one. -/
  def flatStmt : Nat → Statement → Option String
    | 0, _ => none
    | fuel + 1, statement => match statement with
      | .binding kind target annotation initializer => do
          let shown ← flatExpr fuel initializer
          let annotated := match annotation with
            | some type => ": " ++ typeText spell type
            | none => ""
          pure (bindingKeyword kind ++ " " ++ targetText spell fuel target ++ annotated ++ " = " ++ shown)
      | .assign target op value => do
          let targetShown ← flatAssignTarget fuel target
          let shown ← flatExpr fuel value
          pure (targetShown ++ " " ++ assignSpelling op ++ " " ++ shown)
      -- A lone name in statement position prints in parentheses, so it is
      -- not read as a command or a tail name.
      | .expression (.ident name) => some ("(" ++ spell name ++ ")")
      | .expression value => flatExpr fuel value
      | .tailName name => some (spell name)
      | .returnValue none => some "return"
      | .returnValue (some value) => do
          let shown ← flatExpr fuel value
          pure ("return " ++ shown)
      | .yield value => do
          let shown ← flatExpr fuel value
          pure ("yield " ++ shown)
      | .yieldDelegate value => do
          let shown ← flatExpr fuel value
          pure ("yield @" ++ shown)
      | .breakStmt none => some "break"
      | .breakStmt (some value) => do
          let shown ← flatExpr fuel value
          pure ("break " ++ shown)
      | .continueStmt => some "continue"
      | .exit status => do
          let shown ← flatExpr fuel status
          pure ("exit " ++ shown)
      | .defer kind action => do
          let shown ← flatExpr fuel action
          pure ((match kind with | .exit => "defer " | .error => "errdefer ") ++ shown)
      | .ifStmt branches otherwise => do
          let shown ← branches.mapM fun (condition, body) => do
            let conditionShown ← flatExpr fuel condition
            let bodyShown ← flatBlock fuel body
            pure (conditionShown ++ " " ++ bodyShown)
          let otherwiseShown ← match otherwise with
            | none => pure ""
            | some body => do
                let bodyShown ← flatBlock fuel body
                pure (" else " ++ bodyShown)
          pure ("if " ++ joinWith " else if " shown ++ otherwiseShown)
      | .forStmt target iterable body => do
          let iterableShown ← flatExpr fuel iterable
          let bodyShown ← flatBlock fuel body
          pure ("for " ++ targetText spell fuel target ++ " in " ++ iterableShown ++ " " ++ bodyShown)
      | .whileStmt condition body => do
          let conditionShown ← flatExpr fuel condition
          let bodyShown ← flatBlock fuel body
          pure ("while " ++ conditionShown ++ " " ++ bodyShown)
      | .loopStmt body => do
          let bodyShown ← flatBlock fuel body
          pure ("loop " ++ bodyShown)
      | .sugar _ expansion => flatStmt fuel expansion
      | .command command false => flatCommand fuel command
      | _ => none

  def flatAssignTarget : Nat → AssignTarget → Option String
    | 0, _ => none
    | _ + 1, .name name => some (spell name)
    | fuel + 1, .field base name => do
        let shown ← flatAssignTarget fuel base
        pure (shown ++ "." ++ spell name)
    | fuel + 1, .index base index => do
        let shown ← flatAssignTarget fuel base
        let indexShown ← flatExpr fuel index
        pure (shown ++ "[" ++ indexShown ++ "]")
    | _ + 1, .env _ => none

  /-- A block stays on one line only when it holds one statement that does. -/
  def flatBlock : Nat → List Statement → Option String
    | 0, _ => none
    | fuel + 1, [statement] => do
        let shown ← flatStmt fuel statement
        pure ("{ " ++ shown ++ " }")
    | _ + 1, _ => none
end

mutual
  /-- An expression whose first line starts at a line indented `depth` times:
  on one line when it has a one-line form, and otherwise broken. -/
  def exprText : Nat → Nat → Expr → String
    | 0, _, _ => "<unsupported>"
    | fuel + 1, depth, expression =>
      match flatExpr spell fuel expression with
      | some shown => shown
      | none => match expression with
        | .valueBlock body => brokenBlock fuel depth body
        | .contextScope .within limit body =>
            "within " ++ exprText fuel depth limit ++ " " ++ blockText fuel depth body
        | .tryExpr value =>
            if exprPrecedence value < 10 then "(" ++ exprText fuel depth value ++ ")?"
            else exprText fuel depth value ++ "?"
        | _ => "<unsupported>"

  /-- A block on one line when it can be, and otherwise broken. -/
  def blockText : Nat → Nat → List Statement → String
    | 0, _, _ => "<unsupported>"
    | fuel + 1, depth, body =>
      match flatBlock spell fuel body with
      | some shown => shown
      | none => brokenBlock fuel depth body

  /-- A block broken over lines, its statements one level deeper. An empty
  block is `{}`. -/
  def brokenBlock : Nat → Nat → List Statement → String
    | 0, _, _ => "<unsupported>"
    | _ + 1, _, [] => "{}"
    | fuel + 1, depth, body =>
        "{\n" ++ statementLines fuel (depth + 1) body ++ "\n" ++ indentation depth ++ "}"

  /-- Statements one per line; a multi-line control-flow statement is
  followed by one blank line. -/
  def statementLines : Nat → Nat → List Statement → String
    | 0, _, _ => "<unsupported>"
    | _ + 1, _, [] => ""
    | fuel + 1, depth, [statement] => indentation depth ++ statementText fuel depth statement
    | fuel + 1, depth, statement :: rest =>
        let gap := if isControlFlow statement && (flatStmt spell fuel statement).isNone
          then "\n\n" else "\n"
        indentation depth ++ statementText fuel depth statement ++ gap ++
          statementLines fuel depth rest

  /-- A statement whose first line is indented `depth` times, without that
  indentation. An `if` keeps every branch on one line or breaks every
  branch. -/
  def statementText : Nat → Nat → Statement → String
    | 0, _, _ => "<unsupported>"
    | fuel + 1, depth, statement =>
      match flatStmt spell fuel statement with
      | some shown => shown
      | none => match statement with
        | .binding kind target annotation initializer =>
            let annotated := match annotation with
              | some type => ": " ++ typeText spell type
              | none => ""
            bindingKeyword kind ++ " " ++ targetText spell fuel target ++ annotated ++ " = " ++
              exprText fuel depth initializer
        | .assign target op value =>
            (flatAssignTarget spell fuel target).getD "<unsupported>" ++ " " ++
              assignSpelling op ++ " " ++ exprText fuel depth value
        | .expression value => exprText fuel depth value
        | .returnValue (some value) => "return " ++ exprText fuel depth value
        | .yield value => "yield " ++ exprText fuel depth value
        | .defer .exit action => "defer " ++ exprText fuel depth action
        | .defer .error action => "errdefer " ++ exprText fuel depth action
        | .ifStmt branches otherwise =>
            let shown := branches.map fun (condition, body) =>
              exprText fuel depth condition ++ " " ++ brokenBlock fuel depth body
            let otherwiseShown := match otherwise with
              | none => ""
              | some body => " else " ++ brokenBlock fuel depth body
            "if " ++ joinWith " else if " shown ++ otherwiseShown
        | .forStmt target iterable body =>
            "for " ++ targetText spell fuel target ++ " in " ++ exprText fuel depth iterable ++ " " ++
              blockText fuel depth body
        | .whileStmt condition body =>
            "while " ++ exprText fuel depth condition ++ " " ++ blockText fuel depth body
        | .loopStmt body => "loop " ++ blockText fuel depth body
        | .sugar _ expansion => statementText fuel depth expansion
        | _ => "<unsupported>"
end

/-- A one-statement program as `xsht desugar` prints it. -/
def render (statement : Statement) : String :=
  statementText spell 64 0 statement ++ "\n"

end Printer

/-! ## Golden cases

Each case holds a source of one sugar statement, its surface tree and the
text `xsht desugar` prints for the source. `vocabulary` lists every name the
cases use; a name is its index there. Every source writes a block of one
statement on one line, as the renderer lays it out, and every line fits the
formatter's width. -/

def vocabulary : List String := [
  "error", "failure", "Err", "fs", "temp_sibling", "Path", "remove", "missing_ok",
  "rename", "to", "overwrite", "time", "sleep", "Duration", "index", "value",
  "%dest", "%delay", "%cap",
  "cached", "row", "ready", "done", "total", "verbose", "rows", "len", "tmp", "exists",
  "copied", "src", "entry", "kind", "present", "raw", "name", "trim", "target",
  "is_absolute", "Busy", "Missing", "fail", "Offline", "i", "names", "size", "entries",
  "part", "split", "socket", "limits", "patience", "step", "n", "lease", "image", "partial",
  "fsync", "inner", "as", "replace", "range", "tag", "path"]

/-- The name spelled `text` in `vocabulary`. -/
def v (text : String) : RawName :=
  ⟨⟨vocabulary.idxOf text % 4294967296, Nat.mod_lt _ (by decide)⟩⟩

/-- How `xsht desugar` prints each name: a hidden local under the fresh name
it gives the first one. -/
def spelling (name : RawName) : String :=
  match vocabulary.getD name.value "<unknown>" with
  | "%dest" => "dest_1"
  | "%delay" => "delay_1"
  | "%cap" => "cap_1"
  | text => text

/-- The names the expansions write, in `vocabulary`. -/
def caseNames : Names where
  error := v "error"
  failure := v "failure"
  err := v "Err"
  fs := v "fs"
  tempSibling := v "temp_sibling"
  path := v "Path"
  remove := v "remove"
  missingOk := v "missing_ok"
  rename := v "rename"
  to := v "to"
  overwrite := v "overwrite"
  time := v "time"
  sleep := v "sleep"
  duration := v "Duration"
  index := v "index"
  value := v "value"
  dest := v "%dest"
  delay := v "%delay"
  cap := v "%cap"

/-- A golden case. -/
structure Golden where
  source : String
  surface : Form
  text : String

/-- The expansion of a case's surface tree, as `xsht desugar` prints it. -/
def Golden.rendered (case : Golden) : String :=
  render spelling (case.surface.expand caseNames)

/-! Helpers for writing trees. -/

def id (text : String) : Expr := .ident (v text)
def str (text : String) : Expr := .literal (.string text)
def int (lexeme : String) : Expr := .literal (.integer lexeme)
def dur (lexeme : String) : Expr := .literal (.duration lexeme)
def method (receiver : Expr) (name : String) (arguments : List Expr) : Expr :=
  .call (.field receiver (v name)) (arguments.map .positional)
def bin (op : BinaryOp) (left right : Expr) : Expr := .binary op left right
def word (text : String) : CommandArg := .word [.bare text]
def dollar (text : String) : CommandArg := .word [.shorthand (id text)]
def print (arguments : List CommandArg) : Statement := .command (.core .print arguments) false
def lower (form : Form) : Statement := form.lower caseNames

/-! ### `when` -/

def whenReturn : Golden where
  source := "return cached when cached != null\n"
  surface := .when (.core (.returnValue (some (id "cached")))) (bin .ne (id "cached") (.literal .null))
  text := "if cached != null { return cached }\n"
theorem whenReturn_renders : whenReturn.rendered = whenReturn.text := by decide +kernel

def whenBreak : Golden where
  source := "break when row < 0\n"
  surface := .when (.core (.breakStmt none)) (bin .lt (id "row") (int "0"))
  text := "if row < 0 { break }\n"
theorem whenBreak_renders : whenBreak.rendered = whenBreak.text := by decide +kernel

def whenYield : Golden where
  source := "yield [row, row] when row == 0\n"
  surface := .when (.core (.yield (.list [id "row", id "row"]))) (bin .eq (id "row") (int "0"))
  text := "if row == 0 { yield [row, row] }\n"
theorem whenYield_renders : whenYield.rendered = whenYield.text := by decide +kernel

def whenYieldDelegate : Golden where
  source := "yield @[row, row] when row == 0\n"
  surface := .when (.core (.yieldDelegate (.list [id "row", id "row"]))) (bin .eq (id "row") (int "0"))
  text := "if row == 0 { yield @[row, row] }\n"
theorem whenYieldDelegate_renders : whenYieldDelegate.rendered = whenYieldDelegate.text := by
  decide +kernel

def whenBareReturn : Golden where
  source := "return when done\n"
  surface := .when (.core (.returnValue none)) (id "done")
  text := "if done { return }\n"
theorem whenBareReturn_renders : whenBareReturn.rendered = whenBareReturn.text := by decide +kernel

def whenAssign : Golden where
  source := "total += row when row > 0\n"
  surface := .when (.core (.assign (.name (v "total")) .add (id "row"))) (bin .gt (id "row") (int "0"))
  text := "if row > 0 { total += row }\n"
theorem whenAssign_renders : whenAssign.rendered = whenAssign.text := by decide +kernel

def whenExpression : Golden where
  source := "tmp.remove() when tmp.exists()\n"
  surface := .when (.core (.expression (method (id "tmp") "remove" []))) (method (id "tmp") "exists" [])
  text := "if tmp.exists() { tmp.remove() }\n"
theorem whenExpression_renders : whenExpression.rendered = whenExpression.text := by decide +kernel

def whenPathCall : Golden where
  source := "p\"/tmp/x\".remove() when verbose\n"
  surface := .when (.core (.expression (method (.literal (.path "p\"/tmp/x\"")) "remove" []))) (id "verbose")
  text := "if verbose { p\"/tmp/x\".remove() }\n"
theorem whenPathCall_renders : whenPathCall.rendered = whenPathCall.text := by decide +kernel

def whenPrint : Golden where
  source := "print \"copying\" $src when verbose\n"
  surface := .when (.core (print [.word [.quoted "copying"], dollar "src"])) (id "verbose")
  text := "if verbose { print \"copying\" $src }\n"
theorem whenPrint_renders : whenPrint.rendered = whenPrint.text := by decide +kernel

def whenEprint : Golden where
  source := "eprint row $row when verbose\n"
  surface := .when (.core (.command (.core .eprint [word "row", dollar "row"]) false)) (id "verbose")
  text := "if verbose { eprint row $row }\n"
theorem whenEprint_renders : whenEprint.rendered = whenEprint.text := by decide +kernel

def whenEmptyPrint : Golden where
  source := "print when verbose\n"
  surface := .when (.core (print [])) (id "verbose")
  text := "if verbose { print }\n"
theorem whenEmptyPrint_renders : whenEmptyPrint.rendered = whenEmptyPrint.text := by decide +kernel

def whenFail : Golden where
  source := "fail \"negative\" when fail < 0\n"
  surface := .when (.fail (str "negative")) (bin .lt (id "fail") (int "0"))
  text := "if fail < 0 { return Err(error.failure(\"negative\")) }\n"
theorem whenFail_renders : whenFail.rendered = whenFail.text := by decide +kernel

/-! ### `unless` -/

def unlessContinue : Golden where
  source := "continue unless entry.kind == \"file\"\n"
  surface := .unless (.core .continueStmt) (bin .eq (.field (id "entry") (v "kind")) (str "file"))
  text := "if entry.kind == \"file\" {} else {\n  continue\n}\n"
theorem unlessContinue_renders : unlessContinue.rendered = unlessContinue.text := by decide +kernel

def unlessReturn : Golden where
  source := "return \"missing\" unless present\n"
  surface := .unless (.core (.returnValue (some (str "missing")))) (id "present")
  text := "if present {} else {\n  return \"missing\"\n}\n"
theorem unlessReturn_renders : unlessReturn.rendered = unlessReturn.text := by decide +kernel

def unlessAssign : Golden where
  source := "copied = 1 unless src == tmp\n"
  surface := .unless (.core (.assign (.name (v "copied")) .set (int "1"))) (bin .eq (id "src") (id "tmp"))
  text := "if src == tmp {} else {\n  copied = 1\n}\n"
theorem unlessAssign_renders : unlessAssign.rendered = unlessAssign.text := by decide +kernel

def unlessNegative : Golden where
  source := "total = 0 unless row > -10\n"
  surface := .unless (.core (.assign (.name (v "total")) .set (int "0")))
    (bin .gt (id "row") (.unary .neg (int "10")))
  text := "if row > -10 {} else {\n  total = 0\n}\n"
theorem unlessNegative_renders : unlessNegative.rendered = unlessNegative.text := by decide +kernel

def unlessPrint : Golden where
  source := "print \"when\" $row unless verbose\n"
  surface := .unless (.core (print [.word [.quoted "when"], dollar "row"])) (id "verbose")
  text := "if verbose {} else {\n  print \"when\" $row\n}\n"
theorem unlessPrint_renders : unlessPrint.rendered = unlessPrint.text := by decide +kernel

def unlessExpression : Golden where
  source := "rows.len() unless verbose\n"
  surface := .unless (.core (.expression (method (id "rows") "len" []))) (id "verbose")
  text := "if verbose {} else {\n  rows.len()\n}\n"
theorem unlessExpression_renders : unlessExpression.rendered = unlessExpression.text := by decide +kernel

def unlessFail : Golden where
  source := "fail \"odd\" unless fail % 2 == 0\n"
  surface := .unless (.fail (str "odd")) (bin .eq (bin .rem (id "fail") (int "2")) (int "0"))
  text := "if fail % 2 == 0 {} else {\n  return Err(error.failure(\"odd\"))\n}\n"
theorem unlessFail_renders : unlessFail.rendered = unlessFail.text := by decide +kernel

/-! ### `guard` -/

def guardReturn : Golden where
  source := "guard name != null else {\n  return \"anonymous\"\n}\n"
  surface := .guard (bin .ne (id "name") (.literal .null)) [.core (.returnValue (some (str "anonymous")))]
  text := "if name != null {} else {\n  return \"anonymous\"\n}\n"
theorem guardReturn_renders : guardReturn.rendered = guardReturn.text := by decide +kernel

def guardFail : Golden where
  source := "guard raw > 0 else { fail \"not positive\" }\n"
  surface := .guard (bin .gt (id "raw") (int "0")) [.fail (str "not positive")]
  text := "if raw > 0 {} else {\n  return Err(error.failure(\"not positive\"))\n}\n"
theorem guardFail_renders : guardFail.rendered = guardFail.text := by decide +kernel

def guardNested : Golden where
  source := "guard raw > 0 else {\n  guard raw < 0 else { continue }\n  break unless raw == 0\n  continue\n}\n"
  surface := .guard (bin .gt (id "raw") (int "0"))
    [.guard (bin .lt (id "raw") (int "0")) [.core .continueStmt],
     .unless (.core (.breakStmt none)) (bin .eq (id "raw") (int "0")),
     .core .continueStmt]
  text := "if raw > 0 {} else {\n  if raw < 0 {} else {\n    continue\n  }\n\n  if raw == 0 {} else {\n    break\n  }\n\n  continue\n}\n"
theorem guardNested_renders : guardNested.rendered = guardNested.text := by decide +kernel

def guardVariant : Golden where
  source := "guard target.is_absolute() else { fail .Missing(path: target) }\n"
  surface := .guard (method (id "target") "is_absolute" [])
    [.fail (.dotVariant none (v "Missing") (some [.named (v "path") (id "target")]))]
  text := "if target.is_absolute() {} else {\n  return Err(.Missing(path: target))\n}\n"
theorem guardVariant_renders : guardVariant.rendered = guardVariant.text := by decide +kernel

def guardCalledVariant : Golden where
  source := "guard target != p\"/\" else { fail .Busy() }\n"
  surface := .guard (bin .ne (id "target") (.literal (.path "p\"/\""))) [.fail (.dotVariant none (v "Busy") (some []))]
  text := "if target != p\"/\" {} else {\n  return Err(.Busy())\n}\n"
theorem guardCalledVariant_renders : guardCalledVariant.rendered = guardCalledVariant.text := by
  decide +kernel

def guardEmptyMessage : Golden where
  source := "guard error == \"\" else { fail \"zero\" }\n"
  surface := .guard (bin .eq (id "error") (str "")) [.fail (str "zero")]
  text := "if error == \"\" {} else {\n  return Err(error.failure(\"zero\"))\n}\n"
theorem guardEmptyMessage_renders : guardEmptyMessage.rendered = guardEmptyMessage.text := by
  decide +kernel

def guardLocalNames : Golden where
  source := "guard fail < 100 else { fail error }\n"
  surface := .guard (bin .lt (id "fail") (int "100")) [.fail (id "error")]
  text := "if fail < 100 {} else {\n  return Err(error.failure(error))\n}\n"
theorem guardLocalNames_renders : guardLocalNames.rendered = guardLocalNames.text := by decide +kernel

/-! ### `fail` -/

def failMessage : Golden where
  source := "fail \"out of range\"\n"
  surface := .fail (str "out of range")
  text := "return Err(error.failure(\"out of range\"))\n"
theorem failMessage_renders : failMessage.rendered = failMessage.text := by decide +kernel

def failCalledVariant : Golden where
  source := "fail .Busy()\n"
  surface := .fail (.dotVariant none (v "Busy") (some []))
  text := "return Err(.Busy())\n"
theorem failCalledVariant_renders : failCalledVariant.rendered = failCalledVariant.text := by decide +kernel

def failBareVariant : Golden where
  source := "fail .Offline\n"
  surface := .fail (.field .item (v "Offline"))
  text := "return Err(.Offline)\n"
theorem failBareVariant_renders : failBareVariant.rendered = failBareVariant.text := by decide +kernel

def failLocalError : Golden where
  source := "fail error\n"
  surface := .fail (id "error")
  text := "return Err(error.failure(error))\n"
theorem failLocalError_renders : failLocalError.rendered = failLocalError.text := by decide +kernel

/-! ### `for INDEX, ITEM in` -/

def forIndexBroken : Golden where
  source := "for i, name in names {\n  print $i\n  print $name\n}\n"
  surface := .forIndex (v "i") (.name (v "name")) (id "names")
    [.core (print [dollar "i"]), .core (print [dollar "name"])]
  text := "for {index: i, value: name} in names |> enumerate() {\n  print $i\n  print $name\n}\n"
theorem forIndexBroken_renders : forIndexBroken.rendered = forIndexBroken.text := by decide +kernel

def forIndexFlat : Golden where
  source := "for i, name in names { print $i $name }\n"
  surface := .forIndex (v "i") (.name (v "name")) (id "names") [.core (print [dollar "i", dollar "name"])]
  text := "for {index: i, value: name} in names |> enumerate() { print $i $name }\n"
theorem forIndexFlat_renders : forIndexFlat.rendered = forIndexFlat.text := by decide +kernel

def forIndexNested : Golden where
  source := "for row, {name, size} in entries {\n  continue when name == \"\"\n  for index, part in name.split(\"/\") |> where { . != \"\" } {\n    break when index > row\n    yield size + part.len()\n  }\n}\n"
  surface := .forIndex (v "row") (.record [(v "name", .name (v "name")), (v "size", .name (v "size"))] false)
    (id "entries")
    [.when (.core .continueStmt) (bin .eq (id "name") (str "")),
     .forIndex (v "index") (.name (v "part"))
       (.structuredPipeline (method (id "name") "split" [str "/"])
         [.stream .whereStage [] (some ([], [.expression (bin .ne .item (str ""))]))])
       [.when (.core (.breakStmt none)) (bin .gt (id "index") (id "row")),
        .core (.yield (bin .add (id "size") (method (id "part") "len" [])))]]
  text := "for {index: row, value: {name, size}} in entries |> enumerate() {\n  if name == \"\" { continue }\n  for {index, value: part} in (name.split(\"/\") |> where . != \"\") |> enumerate() {\n    if index > row { break }\n    yield size + part.len()\n  }\n}\n"
theorem forIndexNested_renders : forIndexNested.rendered = forIndexNested.text := by decide +kernel

/-! ### `wait until` -/

def waitEvery : Golden where
  source := "wait until socket.exists() within 30s every 250ms\n"
  surface := .waitUntil (method (id "socket") "exists" []) (dur "30s") (.every (dur "250ms"))
  text := "{\n  let delay_1: Duration = 250ms\n  (within 30s {\n    loop {\n      if socket.exists() { break }\n      time.sleep(delay_1)\n    }\n  })?\n}\n"
theorem waitEvery_renders : waitEvery.rendered = waitEvery.text := by decide +kernel

def waitDefault : Golden where
  source := "wait until n > 3 within limits.patience\n"
  surface := .waitUntil (bin .gt (id "n") (int "3")) (.field (id "limits") (v "patience")) .default
  text := "{\n  let delay_1: Duration = 100ms\n  (within limits.patience {\n    loop {\n      if n > 3 { break }\n      time.sleep(delay_1)\n    }\n  })?\n}\n"
theorem waitDefault_renders : waitDefault.rendered = waitDefault.text := by decide +kernel

def waitBackoff : Golden where
  source := "wait until ! lease.exists() within patience backoff 100ms..5s\n"
  surface := .waitUntil (.unary .not (method (id "lease") "exists" [])) (id "patience")
    (.backoff (dur "100ms") (dur "5s"))
  text := "{\n  var delay_1: Duration = 100ms\n  let cap_1: Duration = 5s\n  (within patience {\n    loop {\n      if ! lease.exists() { break }\n      time.sleep(delay_1)\n      delay_1 = if delay_1 > cap_1 / 2 { (cap_1) } else { delay_1 * 2 }\n    }\n  })?\n}\n"
theorem waitBackoff_renders : waitBackoff.rendered = waitBackoff.text := by decide +kernel

def waitBackoffNames : Golden where
  source := "wait until n > 0 within limits.patience backoff limits.step..limits.patience\n"
  surface := .waitUntil (bin .gt (id "n") (int "0")) (.field (id "limits") (v "patience"))
    (.backoff (.field (id "limits") (v "step")) (.field (id "limits") (v "patience")))
  text := "{\n  var delay_1: Duration = limits.step\n  let cap_1: Duration = limits.patience\n  (within limits.patience {\n    loop {\n      if n > 0 { break }\n      time.sleep(delay_1)\n      delay_1 = if delay_1 > cap_1 / 2 { (cap_1) } else { delay_1 * 2 }\n    }\n  })?\n}\n"
theorem waitBackoffNames_renders : waitBackoffNames.rendered = waitBackoffNames.text := by decide +kernel

def waitBlockCondition : Golden where
  source := "wait until { n += 1\n  n > 1 } within 5s every limits.step\n"
  surface := .waitUntil (.valueBlock [.assign (.name (v "n")) .add (int "1"), .expression (bin .gt (id "n") (int "1"))])
    (dur "5s") (.every (.field (id "limits") (v "step")))
  text := "{\n  let delay_1: Duration = limits.step\n  (within 5s {\n    loop {\n      if {\n        n += 1\n        n > 1\n      } {\n        break\n      }\n\n      time.sleep(delay_1)\n    }\n  })?\n}\n"
theorem waitBlockCondition_renders : waitBlockCondition.rendered = waitBlockCondition.text := by decide +kernel

/-! ### `atomically replace` -/

def atomicallyRun : Golden where
  source := "atomically replace image as partial {\n  run docker save --output $partial $tag\n  fs.fsync(partial)\n}\n"
  surface := .atomically (id "image") (v "partial")
    [.core (.command (.run (.mk [.mk .plain [] [] false (word "docker")
        [.argument (word "save"), .argument (word "--output"), .argument (dollar "partial"),
         .argument (dollar "tag")]] false false)) false),
     .core (.expression (method (id "fs") "fsync" [id "partial"]))]
  text := "{\n  let dest_1: Path = image\n  let partial: Path = fs.temp_sibling(dest_1)?\n  defer partial.remove(missing_ok: true)\n  {\n    run docker save --output $partial $tag\n    fs.fsync(partial)\n  }\n  partial.rename(to: dest_1, overwrite: true)?\n}\n"
theorem atomicallyRun_renders : atomicallyRun.rendered = atomicallyRun.text := by decide +kernel

def atomicallyNested : Golden where
  source := "atomically replace p\"/tmp/out\" as partial {\n  defer { print \"outer\" }\n  for _ in range(2) {\n    atomically replace image as inner { break when inner.exists()? }\n  }\n}\n"
  surface := .atomically (.literal (.path "p\"/tmp/out\"")) (v "partial")
    [.core (.defer .exit (.valueBlock [print [.word [.quoted "outer"]]])),
     .core (.forStmt .discard (.call (id "range") [.positional (int "2")])
       [lower (.atomically (id "image") (v "inner")
         [.when (.core (.breakStmt none)) (.tryExpr (method (id "inner") "exists" []))])])]
  text := "{\n  let dest_1: Path = p\"/tmp/out\"\n  let partial: Path = fs.temp_sibling(dest_1)?\n  defer partial.remove(missing_ok: true)\n  {\n    defer { print \"outer\" }\n    for _ in range(2) {\n      {\n        let dest_1: Path = image\n        let inner: Path = fs.temp_sibling(dest_1)?\n        defer inner.remove(missing_ok: true)\n        { if inner.exists()? { break } }\n        inner.rename(to: dest_1, overwrite: true)?\n      }\n    }\n  }\n  partial.rename(to: dest_1, overwrite: true)?\n}\n"
theorem atomicallyNested_renders : atomicallyNested.rendered = atomicallyNested.text := by decide +kernel

def atomicallyWords : Golden where
  source := "atomically replace target as as { print $as }\n"
  surface := .atomically (id "target") (v "as") [.core (print [dollar "as"])]
  text := "{\n  let dest_1: Path = target\n  let as: Path = fs.temp_sibling(dest_1)?\n  defer as.remove(missing_ok: true)\n  { print $as }\n  as.rename(to: dest_1, overwrite: true)?\n}\n"
theorem atomicallyWords_renders : atomicallyWords.rendered = atomicallyWords.text := by decide +kernel

def atomicallyReplaceName : Golden where
  source := "atomically replace replace as replace { print $replace }\n"
  surface := .atomically (id "replace") (v "replace") [.core (print [dollar "replace"])]
  text := "{\n  let dest_1: Path = replace\n  let replace: Path = fs.temp_sibling(dest_1)?\n  defer replace.remove(missing_ok: true)\n  { print $replace }\n  replace.rename(to: dest_1, overwrite: true)?\n}\n"
theorem atomicallyReplaceName_renders : atomicallyReplaceName.rendered = atomicallyReplaceName.text := by
  decide +kernel

/-- Every golden case. -/
def goldens : List Golden := [
  whenReturn, whenBreak, whenYield, whenYieldDelegate, whenBareReturn, whenAssign, whenExpression, whenPathCall,
  whenPrint, whenEprint, whenEmptyPrint, whenFail,
  unlessContinue, unlessReturn, unlessAssign, unlessNegative, unlessPrint, unlessExpression, unlessFail,
  guardReturn, guardFail, guardNested, guardVariant, guardCalledVariant, guardEmptyMessage,
  guardLocalNames,
  failMessage, failCalledVariant, failBareVariant, failLocalError,
  forIndexBroken, forIndexFlat, forIndexNested,
  waitEvery, waitDefault, waitBackoff, waitBackoffNames, waitBlockCondition,
  atomicallyRun, atomicallyNested, atomicallyWords, atomicallyReplaceName]

/-- The cases cover every sugar form. -/
theorem goldens_cover_every_form :
    [SugarForm.whenForm, .unlessForm, .guardForm, .failForm, .atomically, .forIndex, .waitUntil].all
      (fun form => goldens.any (fun case => case.surface.sugarForm == some form)) = true := by
  decide +kernel

/-! ## The Rust this module mirrors -/

/-- The BLAKE3 digest of the seven Rust expansion functions, as
`expansion_digest` in the tests of `src/syntax/parser/sugar.rs` computes it.
The Cargo test `lean_sugar_names_the_current_rust_expansions` fails when that
Rust changes; update the expansions here, then this digest. -/
def sugarRustDigest : String :=
  "e96bd0b8bd91a4756a61deed740a91ee1df6eca34d22d707e0e41c8d923c9e5c"

end Xsh.Syntax.Sugar
