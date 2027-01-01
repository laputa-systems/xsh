import Xsh.Syntax.Grammar.Productions
import Xsh.Syntax.Grammar.Language

/-!
# Facts about the XSH grammar

Kernel-checked facts about the generated productions and operator table:
rule names are unique, every referenced rule and the start rule are
defined, every rule is reachable from the start rule, the operator table
has one row per binary operator with a unique spelling, operators of one
family share a precedence (except `and` over `or`), only `??` is right-associative, and binary
operators bind looser than conversion, which binds looser than a prefix.

`Derives.le` holds for every grammar: a derivation never ends before it
starts.

These are facts about the Lean copy of the grammar. The Rust test
`lean_grammar_modules_are_generated_from_the_rust_grammar` keeps that copy
equal to the definition the Rust parser is tested against.
-/

namespace Xsh.Syntax.Grammar

mutual
/-- The rules an item refers to. -/
def Item.refs : Item → List String
  | .rule name => [name]
  | .seq items => Item.refsList items
  | .alt items => Item.refsList items
  | .opt item | .star item | .plus item | .line item | .group item | .runOption item | .list _ _ item => item.refs
  | _ => []

def Item.refsList : List Item → List String
  | [] => []
  | item :: items => item.refs ++ Item.refsList items
end

def Grammar.names (G : Grammar) : List String := G.rules.map (·.name)

/-- Every rule name referenced by a production or as the start rule names a
production. -/
def Grammar.Closed (G : Grammar) : Prop :=
  G.start ∈ G.names ∧ ∀ rule ∈ G.rules, ∀ name ∈ rule.body.refs, name ∈ G.names

/-- The rules reachable from `frontier` in at most `fuel` expansions. -/
def Grammar.reach (G : Grammar) : Nat → List String → List String → List String
  | 0, seen, _ => seen
  | _ + 1, seen, [] => seen
  | fuel + 1, seen, name :: frontier =>
    if name ∈ seen then G.reach fuel seen frontier
    else
      let next := match G.rule? name with
        | some rule => rule.body.refs
        | none => []
      G.reach fuel (name :: seen) (next ++ frontier)

/-- The rules reachable from the start rule. -/
def Grammar.reachable (G : Grammar) : List String :=
  G.reach 100000 [] [G.start]

theorem grammar_rule_names_unique : grammar.names.Nodup := by decide +kernel

theorem grammar_closed : grammar.Closed := by
  unfold Grammar.Closed; decide +kernel

theorem grammar_rules_reachable : ∀ name ∈ grammar.names, name ∈ grammar.reachable := by
  decide +kernel

def allBinaryOps : List Xsh.Syntax.BinaryOp :=
  [.resultFallback, .or, .and, .eq, .ne, .lt, .le, .gt, .ge, .member, .notMember,
    .add, .sub, .mul, .div, .rem, .union, .intersect]

theorem mem_allBinaryOps (op : Xsh.Syntax.BinaryOp) : op ∈ allBinaryOps := by
  cases op <;> decide

/-- Every binary operator has exactly one row in the operator table. -/
theorem binary_operator_rows_unique (op : Xsh.Syntax.BinaryOp) :
    (binaryOperators.filter (·.op = op)).length = 1 := by
  have : ∀ op ∈ allBinaryOps, (binaryOperators.filter (·.op = op)).length = 1 := by
    decide +kernel
  exact this op (mem_allBinaryOps op)

theorem binary_operator_spellings_unique : (binaryOperators.map (·.spelling)).Nodup := by
  decide +kernel

/-- Operators of one family share a precedence, except the logical family,
where `and` binds tighter than `or`. -/
theorem binary_operator_family_precedence :
    (∀ a ∈ binaryOperators, ∀ b ∈ binaryOperators, a.family = b.family →
      a.family ≠ .logical → a.precedence = b.precedence) ∧
    ∀ a ∈ binaryOperators, ∀ b ∈ binaryOperators, a.op = .or → b.op = .and →
      a.precedence < b.precedence := by
  decide +kernel

/-- Only `??` associates to the right. -/
theorem binary_operator_right_associative :
    ∀ a ∈ binaryOperators, a.associativity = .right ↔ a.op = .resultFallback := by
  decide +kernel

/-- Every binary operator binds looser than `as`, which binds looser than a
prefix `!` or `-`, whose operand binds tighter still. -/
theorem binary_operator_precedence_order :
    (∀ a ∈ binaryOperators, a.precedence < conversionPrecedence) ∧
      conversionPrecedence < prefixPrecedence ∧ prefixPrecedence < prefixOperandPrecedence := by
  decide +kernel

/-- A derivation ends at or after its start. -/
theorem Derives.le {G : Grammar} {ops : List BinaryOperator} {ts : List Tok} {g : ReadMode}
    {item : Item} {i j : Nat} (h : Derives G ops ts g item i j) : i ≤ j := by
  induction h <;> omega

end Xsh.Syntax.Grammar
