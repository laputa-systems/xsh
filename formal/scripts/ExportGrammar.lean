import Xsh.Syntax.Grammar.Productions

/-!
Writes the Rust copies of the grammar from its Lean definition in
`Xsh/Syntax/Grammar/Productions.lean`: `src/syntax/grammar/productions.rs`
(the productions) and `src/syntax/grammar/operators.rs` (the precedences and
the binary-operator table). Run it from the repository root after building
`Xsh.Syntax.Grammar.Productions`. The Cargo test
`syntax::grammar::lean::tests::rust_grammar_is_generated_from_the_lean_definition`
fails until the copies match the definition.
-/

open Xsh.Syntax.Grammar

private def usage :=
  "Usage: lean --run formal/scripts/ExportGrammar.lean [--check]\n" ++
  "Writes src/syntax/grammar/productions.rs and operators.rs from the Lean grammar.\n" ++
  "With --check, writes nothing and exits 1 when either file differs."

private def productionsPath := "src/syntax/grammar/productions.rs"
private def operatorsPath := "src/syntax/grammar/operators.rs"

private def header (what : String) : String :=
  s!"//! {what} of the XSH grammar, generated from\n" ++
  "//! `formal/Xsh/Syntax/Grammar/Productions.lean` by\n" ++
  "//! `formal/scripts/ExportGrammar.lean`. Do not edit: change the Lean\n" ++
  "//! definition and run the script.\n"

private def capitalize (name : String) : String :=
  match name.toList with
  | [] => ""
  | c :: rest => String.ofList (c.toUpper :: rest)

private def hexDigits (n : Nat) : String :=
  String.ofList (Nat.toDigits 16 n)

private def rustString (text : String) : String :=
  let body := text.toList.foldl (init := "") fun out c =>
    if c == '"' then out ++ "\\\""
    else if c == '\\' then out ++ "\\\\"
    else if c == '\n' then out ++ "\\n"
    else if c == '\t' then out ++ "\\t"
    else if c.toNat ≥ 32 && c.toNat < 127 then out.push c
    else out ++ "\\u{" ++ hexDigits c.toNat ++ "}"
  "\"" ++ body ++ "\""

private def rustBool (b : Bool) : String := if b then "true" else "false"

private def tagText (tag : TokenTag) : String := s!"TokenTag::{tag.rustName}"
private def keywordText (keyword : Keyword) : String := s!"Keyword::{keyword.rustName}"

private def classText : Class → String
  | .tag tag => s!"Class::Tag({tagText tag})"
  | .keyword keyword => s!"Class::Keyword({keywordText keyword})"
  | .word word => s!"Class::Word({rustString word})"
  | .name => "Class::Name"
  | .label => "Class::Label"
  | .member => "Class::Member"
  | .quotedKey => "Class::QuotedKey"
  | .wordPart grouped => s!"Class::WordPart({rustBool grouped})"
  | .groupedEnd grouped => s!"Class::GroupedEnd({rustBool grouped})"

private def termText (term : Term) : String :=
  s!"term({classText term.cls}, {rustBool term.glued})"

private def sequencesText (sequences : List (List Term)) : String :=
  let one (sequence : List Term) := "vec![" ++ ", ".intercalate (sequence.map termText) ++ "]"
  "vec![" ++ ", ".intercalate (sequences.map one) ++ "]"

private def nameStatementText : NameStatementForm → String
  | .expression => "NameStatementForm::Expression"
  | .command => "NameStatementForm::Command"
  | .procCommand => "NameStatementForm::ProcCommand"
  | .context => "NameStatementForm::Context"

private def indent (depth : Nat) : String := String.ofList (List.replicate (4 * depth) ' ')

private partial def itemText (depth : Nat) : Item → String
  | .term term => s!"Item::Term({termText term})"
  | .nameStatement form => s!"Item::NameStatement({nameStatementText form})"
  | .wordStart => "Item::WordStart"
  | .notContextScope => "Item::NotContextScope"
  | .rule name => s!"Item::Rule({rustString name})"
  | .seq items => listText "Item::Seq" items
  | .alt items => listText "Item::Alt" items
  | .opt item => boxed "Item::Opt" item
  | .star item => boxed "Item::Star" item
  | .plus item => boxed "Item::Plus" item
  | .list lines minOne item =>
    s!"Item::List \{ item: Box::new({itemText (depth + 1) item}), lines: {rustBool lines}, min_one: {rustBool minOne} }"
  | .not sequences => s!"Item::Not({sequencesText sequences})"
  | .peek sequences => s!"Item::Peek({sequencesText sequences})"
  | .line item => boxed "Item::Line" item
  | .group item => boxed "Item::Group" item
  | .runOption item => boxed "Item::RunOption" item
  | .optionBoundary expected => s!"Item::OptionBoundary({rustBool expected})"
where
  listText (constructor : String) (items : List Item) : String :=
    if items.isEmpty then s!"{constructor}(vec![])" else
    let inner := items.map fun item => indent (depth + 1) ++ itemText (depth + 1) item ++ ",\n"
    s!"{constructor}(vec![\n" ++ String.join inner ++ indent depth ++ "])"
  boxed (constructor : String) (item : Item) : String :=
    s!"{constructor}(Box::new({itemText depth item}))"

private def sectionText (section_ : Section) : String :=
  let name := match section_ with
    | .programs => "Programs" | .declarations => "Declarations" | .statements => "Statements"
    | .expressions => "Expressions" | .patterns => "Patterns" | .types => "Types"
    | .commands => "Commands"
  s!"Section::{name}"

private def isRustIdentifier (name : String) : Bool :=
  !name.isEmpty && name.all fun c => c.isLower || c.isDigit || c == '_'

private def productionsFile : Except String String := do
  let mut functions := ""
  let mut entries := ""
  for (rule, index) in grammar.rules.zipIdx do
    unless isRustIdentifier rule.name do
      throw s!"rule name {rule.name} is not a lowercase Rust identifier"
    functions := functions ++ s!"\nfn r{index}_{rule.name}() -> Item \{\n    " ++
      itemText 1 rule.body ++ "\n}\n"
    entries := entries ++ s!"        Rule \{ section: {sectionText rule.section_}, name: {rustString rule.name}, body: r{index}_{rule.name}() },\n"
  return header "The productions" ++ "\n" ++
    "use super::{Class, Item, NameStatementForm, Rule, Section, Term};\n" ++
    "use crate::syntax::token::{Keyword, TokenTag};\n\n" ++
    "const fn term(class: Class, glued: bool) -> Term {\n    Term { class, glued }\n}\n\n" ++
    "/// The productions, in the order of the Lean definition.\n" ++
    "pub(super) fn rules() -> Vec<Rule> {\n    vec![\n" ++ entries ++ "    ]\n}\n" ++ functions

private def binaryOpText : Xsh.Syntax.BinaryOp → String
  | .resultFallback => "ResultFallback" | .or => "Or" | .and => "And" | .eq => "Eq" | .ne => "Ne"
  | .lt => "Lt" | .le => "Le" | .gt => "Gt" | .ge => "Ge" | .member => "In" | .notMember => "NotIn"
  | .add => "Add" | .sub => "Sub" | .mul => "Mul" | .div => "Div" | .rem => "Rem"
  | .union => "Union" | .intersect => "Intersect"

private def familyText : OperatorFamily → String
  | .fallback => "Fallback" | .logical => "Logical" | .equality => "Equality"
  | .ordering => "Ordering" | .membership => "Membership" | .additive => "Additive"
  | .multiplicative => "Multiplicative"

private def operatorTokenText : OperatorToken → String
  | .tag tag => s!"OperatorToken::Tag({tagText tag})"
  | .keyword keyword => s!"OperatorToken::Keyword({keywordText keyword})"

private def operatorText (op : BinaryOperator) : String :=
  let second := match op.second with
    | some keyword => s!"Some({keywordText keyword})"
    | none => "None"
  let associativity := match op.associativity with
    | .left => "Associativity::Left"
    | .right => "Associativity::Right"
  "    BinaryOperator {\n" ++
  s!"        op: BinaryOp::{binaryOpText op.op},\n" ++
  s!"        spelling: {rustString op.spelling},\n" ++
  s!"        first: {operatorTokenText op.first},\n" ++
  s!"        second: {second},\n" ++
  s!"        precedence: {op.precedence},\n" ++
  s!"        associativity: {associativity},\n" ++
  s!"        family: OperatorFamily::{familyText op.family},\n" ++
  s!"        continues_line: {rustBool op.continuesLine},\n" ++
  "    },\n"

private def operatorsFile : String :=
  header "The precedences and binary-operator table" ++ "\n" ++
  "use super::{Associativity, BinaryOperator, OperatorFamily, OperatorToken};\n" ++
  "use crate::syntax::node::BinaryOp;\n" ++
  "use crate::syntax::token::{Keyword, TokenTag};\n\n" ++
  "/// Binding power of `!` and unary `-` (`prefixPrecedence`).\n" ++
  s!"pub const PREFIX: u8 = {prefixPrecedence};\n" ++
  "/// Minimum binding power of a prefix operand (`prefixOperandPrecedence`).\n" ++
  s!"pub const PREFIX_OPERAND: u8 = {prefixOperandPrecedence};\n" ++
  "/// Binding power of the conversion `value as TYPE` (`conversionPrecedence`).\n" ++
  s!"pub const CONVERSION: u8 = {conversionPrecedence};\n" ++
  "/// The precedence an `is` operand is built at (`patternTestPrecedence`).\n" ++
  s!"pub const PATTERN_TEST: u8 = {patternTestPrecedence};\n\n" ++
  "/// Every binary operator, loosest first (`binaryOperators`).\n" ++
  s!"pub const BINARY_OPERATORS: [BinaryOperator; {binaryOperators.length}] = [\n" ++
  String.join (binaryOperators.map operatorText) ++ "];\n"

def main (args : List String) : IO UInt32 := do
  let check ← match args with
    | [] => pure false
    | ["--check"] => pure true
    | _ => IO.eprintln usage; return 2
  let productions ← match productionsFile with
    | .ok text => pure text
    | .error message => IO.eprintln message; return 2
  let mut stale := false
  for (path, text) in [(productionsPath, productions), (operatorsPath, operatorsFile)] do
    let current ← (IO.FS.readFile path).toBaseIO
    let same := match current with
      | .ok current => current == text
      | .error _ => false
    if !same then
      stale := true
      if check then IO.println s!"stale: {path}" else IO.FS.writeFile path text
  if check && stale then
    IO.eprintln "regenerate the Rust grammar files with `cargo dev grammar`; after a merge, run it and stage the result"
  return if check && stale then 1 else 0
