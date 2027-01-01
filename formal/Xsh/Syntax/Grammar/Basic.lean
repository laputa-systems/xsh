import Xsh.Syntax.Core
import Xsh.Syntax.Grammar.Tokens

/-!
# The notation of the XSH grammar

The XSH grammar is data: `src/syntax/grammar.rs` holds the productions in an
extended BNF, and `Productions.lean` is generated from them. This module
defines that notation and the token stream that the productions read; it is
written by hand and owns the meaning of every form:

* a terminal (`Term`) matches one grammar token by its class and, when glued,
  only when the token is written directly after the previous one;
* the zero-width forms `not`, `peek`, `nameStatement`, `wordStart` and
  `notContextScope` test the tokens that follow without consuming them;
* `line` requires that its tokens contain no `NEWLINE`;
* `group` marks parentheses read as an expression: inside it, word parts may
  not take a `)` and `groupedEnd` terminals may.

`Language.lean` gives the derivation relation over these forms.

The token stream is the lexer's output after the normalization in
`grammar_tokens`: comments dropped, continuation lines joined and every
other run of line breaks one `NEWLINE`. `Lexer.lean` defines the lexer and
that normalization (`lexGrammarTokens`); here a `Tok` is taken as given.
-/

namespace Xsh.Syntax.Grammar

/-- A lexer token as a grammar terminal sees it (`GrammarToken`). -/
structure Tok where
  tag : TokenTag
  keyword : Option Keyword
  text : String
  /-- Written directly after the previous token, or the first token of a
  line that continues the previous one. -/
  glued : Bool
  /-- The next lexer token touches this one. -/
  nextGlued : Bool
  /-- The immediate raw lexer token is a newline or comment. -/
  nextLineBreak : Bool := false
  deriving DecidableEq, Repr, Inhabited

/-- Grouped token classes and the inherited run-option expression context. -/
abbrev ReadMode := Bool × Bool

/-- The parser leaves a spaced grouped run target unconsumed in option expressions. -/
def runOptionGroupedBoundary (mode : ReadMode) (tok : Option Tok) : Bool :=
  mode.2 && (tok.map fun t => t.tag == .lParen && !t.glued && t.nextLineBreak).getD false

/-- The token classes a terminal can match (`Class`). -/
inductive Class where
  | tag (tag : TokenTag)
  | keyword (keyword : Keyword)
  /-- A contextual word: an identifier (or `2` in `2>`) spelled exactly so. -/
  | word (word : String)
  /-- An identifier, which may contain `-` after its first character. -/
  | name
  /-- A field label: an identifier or a keyword. -/
  | label
  /-- A member name after `.`: a label or a hyphenated identifier. -/
  | member
  /-- A quoted record key that is not an identifier or keyword. -/
  | quotedKey
  /-- A token that can be part of a bare command word. -/
  | wordPart (grouped : Bool)
  /-- A closing parenthesis usable as a run boundary inside a group. -/
  | groupedEnd (grouped : Bool)
  deriving DecidableEq, Repr, Inhabited

/-- A grammar terminal (`Term`). -/
structure Term where
  cls : Class
  /-- The token must be written directly after the previous one. -/
  glued : Bool
  deriving DecidableEq, Repr, Inhabited

inductive NameStatementForm where
  | expression
  | command
  | procCommand
  | context
  deriving DecidableEq, Repr, Inhabited

/-- A production body in extended BNF (`Item`). -/
inductive Item where
  | term (term : Term)
  /-- Zero-width: the statement head selects the requested name form. -/
  | nameStatement (form : NameStatementForm)
  /-- Zero-width: an attached call or index does not own this command word. -/
  | wordStart
  /-- Zero-width: this is not the start of a complete `cd (...) { ... }` or
  `env (...) { ... }` scope. -/
  | notContextScope
  | rule (name : String)
  | seq (items : List Item)
  | alt (items : List Item)
  | opt (item : Item)
  | star (item : Item)
  | plus (item : Item)
  /-- `item ("," item)* ","?`; with `lines`, line breaks may surround each
  item and comma; `minOne` requires at least one item. -/
  | list (lines minOne : Bool) (item : Item)
  /-- Zero-width: the following tokens begin with none of these sequences. -/
  | not (sequences : List (List Term))
  /-- Zero-width: the following tokens begin with one of these sequences, or
  the input ends. -/
  | peek (sequences : List (List Term))
  /-- The item is written on one line: it contains no `NEWLINE`. -/
  | line (item : Item)
  /-- Parentheses parsed as an expression own their closing delimiter. -/
  | group (item : Item)
  /-- Run option expressions retain their context through nested groups. -/
  | runOption (item : Item)
  /-- Zero-width: the grouped run target boundary has the requested verdict. -/
  | optionBoundary (expected : Bool)
  deriving Repr, Inhabited

inductive Section where
  | programs
  | declarations
  | statements
  | expressions
  | patterns
  | types
  | commands
  deriving DecidableEq, Repr, Inhabited

structure Rule where
  section_ : Section
  name : String
  body : Item
  deriving Repr, Inhabited

structure Grammar where
  rules : List Rule
  start : String
  deriving Repr, Inhabited

def Grammar.rule? (g : Grammar) (name : String) : Option Rule :=
  g.rules.find? (·.name == name)

/-! ## Binary operators -/

inductive Associativity where
  | left
  | right
  deriving DecidableEq, Repr, Inhabited

/-- Operators of one family chain without grouping, except ordering; ordering
never mixes with equality, membership or pattern tests. -/
inductive OperatorFamily where
  | fallback
  | logical
  | equality
  | ordering
  | membership
  | additive
  | multiplicative
  deriving DecidableEq, Repr, Inhabited

/-- The first token of an operator spelling. -/
inductive OperatorToken where
  | tag (tag : TokenTag)
  | keyword (keyword : Keyword)
  deriving DecidableEq, Repr, Inhabited

/-- One row of the operator table (`BinaryOperator`). -/
structure BinaryOperator where
  op : Xsh.Syntax.BinaryOp
  spelling : String
  first : OperatorToken
  /-- The second keyword of a two-word operator (`not in`). -/
  second : Option Keyword
  precedence : Nat
  associativity : Associativity
  family : OperatorFamily
  /-- A line that begins with this operator continues the previous line. -/
  continuesLine : Bool

def OperatorToken.matches : OperatorToken → Tok → Bool
  | .tag expected, tok => tok.tag == expected
  | .keyword expected, tok => tok.tag == .keyword && tok.keyword == some expected

/-- The operator that a token (and, for `not in`, the keyword after it)
spells (`binary_operator_at`). -/
def binaryOperatorAt (table : List BinaryOperator) (tok : Tok) (next : Option Tok) :
    Option BinaryOperator :=
  table.find? fun operator =>
    operator.first.matches tok &&
      match operator.second with
      | none => true
      | some second => (next.bind (·.keyword)) == some second

/-! ## Terminals -/

/-- Whether a token can be part of a bare command word (`is_word_part`). -/
def isWordPart (tag : TokenTag) (grouped : Bool) : Bool :=
  !([TokenTag.eof, .newline, .comment, .semicolon, .rBrace, .at, .question, .pipe,
      .pipeGt, .amp, .lParen, .string, .dollarIdent, .dollarLBrace].contains tag) &&
    !(grouped && tag == .rParen)

/-- Text that the lexer reads as exactly one identifier or keyword: an ASCII
letter or `_`, then ASCII letters, digits and `_`. -/
def isLabelText (text : List Char) : Bool :=
  match text with
  | [] => false
  | first :: rest =>
    (first.isAlpha || first == '_') && rest.all fun c => c.isAlphanum || c == '_'

/-- The body of a quoted record key: the text inside `"..."` or `"""..."""`,
after one leading `r`. -/
def quotedBody? (text : String) : Option (List Char) :=
  let chars := text.toList
  let chars := match chars with
    | 'r' :: rest => rest
    | _ => chars
  [['"', '"', '"'], ['"']].findSome? fun quote =>
    if quote.isPrefixOf chars && quote.isSuffixOf chars && chars.length ≥ 2 * quote.length then
      some ((chars.drop quote.length).take (chars.length - 2 * quote.length))
    else none

/-- An invalid octal spelling can be word text, but cannot be an integer. -/
private def invalidOctalSpelling (text : String) : Bool :=
  match text.toList with
  | '0' :: 'o' :: digits => digits.isEmpty || !(digits.all fun c => '0' ≤ c && c ≤ '7')
  | _ => false

def Class.matches : Class → Tok → Bool
  | .tag expected, tok => tok.tag == expected &&
      (expected != .int || !invalidOctalSpelling tok.text)
  | .keyword expected, tok => tok.keyword == some expected
  | .word spelling, tok => [TokenTag.ident, .procIdent, .int].contains tok.tag && tok.text == spelling
  | .name, tok => [TokenTag.ident, .procIdent].contains tok.tag
  | .label, tok => [TokenTag.ident, .keyword].contains tok.tag
  | .member, tok => [TokenTag.ident, .procIdent, .keyword].contains tok.tag
  | .quotedKey, tok =>
    tok.tag == .string && !((quotedBody? tok.text).map isLabelText == some true)
  | .wordPart inGroup, tok => isWordPart tok.tag inGroup
  | .groupedEnd inGroup, tok => inGroup && tok.tag == .rParen

def Term.matches (term : Term) (tok : Tok) : Bool :=
  (!term.glued || tok.glued) && term.cls.matches tok

/-- Inside a group, word parts and group ends take their grouped forms. -/
def Term.inMode (grouped : Bool) (term : Term) : Term :=
  if grouped then
    match term.cls with
    | .wordPart _ => { term with cls := .wordPart true }
    | .groupedEnd _ => { term with cls := .groupedEnd true }
    | _ => term
  else term

/-- The following tokens begin with this sequence of terminals. -/
def beginsWith (grouped : Bool) : List Term → List Tok → Bool
  | [], _ => true
  | _ :: _, [] => false
  | term :: terms, tok :: toks => (term.inMode grouped).matches tok && beginsWith grouped terms toks

end Xsh.Syntax.Grammar
