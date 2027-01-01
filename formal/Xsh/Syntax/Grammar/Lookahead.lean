import Xsh.Syntax.Grammar.Basic

/-!
# Statement-head lookaheads

Three zero-width grammar forms decide by scanning ahead rather than by a
production: `nameStatement` (does a name-led statement read as an expression
or a command?), `wordStart` (does an attached call or index own this command
word?) and `notContextScope` (is this not a complete `cd (...) { ... }` or
`env (...) { ... }` scope?). This module defines them over the tokens that
follow the current position.

These definitions are the rule. The Rust parser, the Earley recognizer and
the sentence generator call hand-written Rust versions of them, the functions
from `name_has_postfix` to `argument_starts_chain` in
`src/syntax/grammar.rs`. Two checks keep the two in step:

- The grammar corpus (`formal/scripts/GrammarCorpus.lean`) records what the
  Rust lookaheads answer at every position of every part, and fails when one
  of the definitions below answers differently.
- `transcribedRustDigest` records the BLAKE3 digest of that Rust text (the
  operator lookup and the terminal classes through `argument_starts_chain`).
  The Cargo test `lean_lookahead_transcription_names_the_current_rust_rules`
  fails when the text changes, so CI, which has no Lean, makes a change to the
  Rust revisit this module and rerun the corpus.

Every scan is bounded by the number of tokens: `fuel` starts at the length of
the input and each step reads a later token, so a scan never runs out of fuel
before it runs out of tokens.
-/

namespace Xsh.Syntax.Grammar

/-- The BLAKE3 digest of the Rust lookahead text that implements this module. -/
def transcribedRustDigest : String :=
  "67ee5ba1d866a94eca48dc5fd9a3f165d88bfae71f36604efda472ab760fd91e"

variable (operators : List BinaryOperator)

private def tagAt (ts : List Tok) (offset : Nat) : Option TokenTag := (ts[offset]?).map (·.tag)

private def isTag (ts : List Tok) (offset : Nat) (tags : List TokenTag) : Bool :=
  match tagAt ts offset with
  | some tag => tags.contains tag
  | none => false

private def isWord (ts : List Tok) (offset : Nat) (tag : TokenTag) (words : List String) : Bool :=
  match ts[offset]? with
  | some tok => tok.tag == tag && words.contains tok.text
  | none => false

private def keywordAt (ts : List Tok) (offset : Nat) : Option Keyword := (ts[offset]?).bind (·.keyword)

/-- The operator spelled at `offset`, with the keyword after it for `not in`. -/
def operatorAt (ts : List Tok) (offset : Nat) : Option BinaryOperator :=
  match ts[offset]? with
  | some tok => binaryOperatorAt operators tok ts[offset + 1]?
  | none => none

/-- `name_has_postfix`: an attached member, guard, index, call or
propagation follows the name. -/
def nameHasPostfix (ts : List Tok) : Bool :=
  match ts[1]? with
  | some tok => tok.glued && [TokenTag.dot, .question, .lBracket, .lParen].contains tok.tag
  | none => false

private def skipNewlines (ts : List Tok) : Nat → Nat → Nat
  | 0, offset => offset
  | fuel + 1, offset => if isTag ts offset [.newline] then skipNewlines ts fuel (offset + 1) else offset

/-- `name_has_binary`: a binary operator, `is`, `as`, or a `|>` on a later
line follows the name. -/
def nameHasBinary (ts : List Tok) : Bool :=
  let direct := match ts[1]? with
    | some next =>
      (next.tag != .minus &&
          (next.keyword == some .«not» ||
            (binaryOperatorAt operators next ts[2]?).isSome)) ||
        (next.tag == .minus && (next.glued || !next.nextGlued)) ||
        (next.tag == .ident && ["is", "as"].contains next.text)
    | none => false
  direct || isTag ts (skipNewlines ts ts.length 1) [.pipeGt]

private def dottedEnd (ts : List Tok) : Nat → Nat → Nat
  | 0, offset => offset
  | fuel + 1, offset =>
    if (match ts[offset + 1]? with | some tok => tok.tag == .dot && tok.glued | none => false) &&
        isTag ts (offset + 2) [.ident, .procIdent] then
      dottedEnd ts fuel (offset + 2)
    else offset

/-- `name_is_dotted_command`: a qualified name followed by a spaced argument. -/
def nameIsDottedCommand (ts : List Tok) : Bool :=
  let offset := dottedEnd ts ts.length 0
  offset > 0 &&
    match ts[offset + 1]? with
    | some tok =>
      !tok.glued &&
        !([TokenTag.newline, .semicolon, .rBrace, .eof, .pipeGt].contains tok.tag) &&
        (binaryOperatorAt operators tok ts[offset + 2]?).isNone &&
        !(tok.tag == .ident && ["is", "as"].contains tok.text) &&
        !(tok.keyword == some .«when» || tok.keyword == some .«unless»)
    | none => false

private def contextScan (ts : List Tok) : Nat → Nat → Nat → Bool
  | 0, _, _ => false
  | fuel + 1, offset, depth =>
    if depth == 0 && (ts[offset - 1]?.map (·.nextLineBreak)).getD false then false
    else match tagAt ts offset with
    | some .lParen | some .lBracket => contextScan ts fuel (offset + 1) (depth + 1)
    | some .rParen | some .rBracket =>
      if depth > 0 then contextScan ts fuel (offset + 1) (depth - 1)
      else contextScan ts fuel (offset + 1) depth
    | some .lBrace => if depth == 0 then true else contextScan ts fuel (offset + 1) depth
    | some .newline | some .semicolon | some .equals | some .rBrace =>
      if depth == 0 then false else contextScan ts fuel (offset + 1) depth
    | some .dot => if offset == 1 then false else contextScan ts fuel (offset + 1) depth
    | none => false
    | some _ => contextScan ts fuel (offset + 1) depth

/-- `name_starts_context`: `ctx` followed, at bracket depth zero, by a block. -/
def nameStartsContext (ts : List Tok) : Bool :=
  isWord ts 0 .ident ["ctx"] &&
    !(match ts[1]? with | some tok => tok.glued | none => false) &&
    contextScan ts ts.length 1 0

private def skipLayout (ts : List Tok) : Nat → Nat → Nat
  | 0, offset => offset
  | fuel + 1, offset =>
    if isTag ts offset [.newline, .comment] then skipLayout ts fuel (offset + 1) else offset

/-- The offset after the block opening at `offset`, or `none` when the input
ends first. -/
private def blockEnd (ts : List Tok) : Nat → Nat → Nat → Option Nat
  | 0, _, _ => none
  | fuel + 1, offset, braces =>
    match tagAt ts offset with
    | none => none
    | some .lBrace | some .dollarLBrace => blockEnd ts fuel (offset + 1) (braces + 1)
    | some .rBrace => if braces - 1 == 0 then some (offset + 1) else blockEnd ts fuel (offset + 1) (braces - 1)
    | some .eof => none
    | some _ => blockEnd ts fuel (offset + 1) braces

/-- `scope_block_has_expression_suffix`. -/
def scopeBlockHasExpressionSuffix (ts : List Tok) (offset : Nat) : Option Bool := do
  let after ← blockEnd ts (ts.length + 1) offset 0
  let after := if isTag ts after [.question] then after + 1 else after
  let pos := skipLayout ts ts.length after
  match ts[pos]? with
  | none => some false
  | some suffix =>
    some ([TokenTag.pipeGt, .dot, .lBracket, .lParen].contains suffix.tag ||
      (suffix.tag == .ident && ["as", "is"].contains suffix.text) ||
      (binaryOperatorAt operators suffix ts[pos + 1]?).isSome)

private def parenEnd (ts : List Tok) : Nat → Nat → Nat → Option Nat
  | 0, _, _ => none
  | fuel + 1, offset, parens =>
    match tagAt ts offset with
    | none => none
    | some .lParen => parenEnd ts fuel (offset + 1) (parens + 1)
    | some .rParen => if parens - 1 == 0 then some (offset + 1) else parenEnd ts fuel (offset + 1) (parens - 1)
    | some .eof => none
    | some _ => parenEnd ts fuel (offset + 1) parens

/-- `context_scope_suffix_lookahead`: `none` when the input does not start a
complete `cd (...) { ... }` or `env (...) { ... }` form, otherwise whether
that form has an expression suffix. -/
def contextScopeSuffix (ts : List Tok) : Option Bool :=
  if !(isWord ts 0 .ident ["cd", "env"] && isTag ts 1 [.lParen]) then none
  else match parenEnd ts (ts.length + 1) 1 0 with
    | none => none
    | some after =>
      let open_ := skipLayout ts ts.length after
      if isTag ts open_ [.lBrace] then scopeBlockHasExpressionSuffix operators ts open_ else none

def nameStartsCollect (ts : List Tok) : Bool :=
  isWord ts 0 .ident ["collect"] && isTag ts 1 [.lBrace]

private def blockScan (ts : List Tok) : Nat → Nat → Nat → Bool
  | 0, _, _ => false
  | fuel + 1, offset, depth =>
    match tagAt ts offset with
    | some .dollarLBrace => blockScan ts fuel (offset + 1) (depth + 1)
    | some .lBrace => if depth > 0 then blockScan ts fuel (offset + 1) (depth + 1) else true
    | some .rBrace =>
      if depth > 0 then blockScan ts fuel (offset + 1) (depth - 1) else false
    | none | some .eof => false
    | some .newline | some .semicolon => if depth == 0 then false else blockScan ts fuel (offset + 1) depth
    | some _ => blockScan ts fuel (offset + 1) depth

/-- `command_line_has_block`: a block on the command's line, outside `${...}`. -/
def commandLineHasBlock (ts : List Tok) : Bool := blockScan ts (ts.length + 1) 1 0

/-- `cd_starts_command`. -/
def cdStartsCommand (ts : List Tok) : Bool :=
  isWord ts 0 .ident ["cd"] &&
    (commandLineHasBlock ts ||
      (isTag ts 1 [.slash, .dot, .pathString, .string, .dollarIdent] && !isTag ts 2 [.equals]))

private def attachedDot (ts : List Tok) (offset : Nat) : Bool :=
  match ts[offset]? with
  | some tok => tok.tag == .dot && tok.glued
  | none => false

/-- `core_command_at`: `print` or `eprint` not followed by an attached dot. -/
def coreCommandAt (ts : List Tok) : Bool :=
  match ts[0]? with
  | some tok => coreCommandNames.contains tok.text && !attachedDot ts 1
  | none => false

/-- `removed_scope_command_at`. -/
def removedScopeCommandAt (ts : List Tok) : Bool :=
  match ts[0]? with
  | some tok =>
    (tok.text == "cd" || tok.text == "env") &&
      !(attachedDot ts 1 || (tok.text == "env" && !commandLineHasBlock ts))
  | none => false

/-- `name_statement_is_expression`. -/
def nameStatementIsExpression (ts : List Tok) : Bool :=
  match ts[0]? with
  | none => true
  | some first =>
    if contextScopeSuffix operators ts == some true then true
    else if cdStartsCommand ts then false
    else
      !([TokenTag.ident, .procIdent].contains first.tag) || nameStartsCollect ts ||
        nameStartsContext ts ||
        (!nameIsDottedCommand operators ts && (nameHasPostfix ts || nameHasBinary operators ts))

/-- `name_statement_matches`. -/
def nameStatementMatches (form : NameStatementForm) (ts : List Tok) : Bool :=
  match form with
  | .expression => nameStatementIsExpression operators ts
  | .command => !nameStatementIsExpression operators ts
  | .procCommand => !nameStatementIsExpression operators ts && !coreCommandAt ts && !removedScopeCommandAt ts
  | .context => nameStartsContext ts

private def chainScan (ts : List Tok) (attached : Bool) : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, offset =>
    match ts[offset]? with
    | none => false
    | some tok =>
      let next := ts[offset + 1]?
      if tok.tag == .question && tok.glued &&
          (match next with
           | some n => n.glued && [TokenTag.dot, .lBracket].contains n.tag
           | none => false) then
        chainScan ts attached fuel (offset + 1)
      else if tok.tag == .dot && (!attached || tok.glued) &&
          (match next with
           | some n => n.glued && Class.label.matches n
           | none => false) then
        chainScan ts attached fuel (offset + 2)
      else if [TokenTag.lParen, .lBracket].contains tok.tag then tok.glued
      else false

/-- `argument_starts_chain`: an identifier or string whose attached receiver
chain ends in a call or index. -/
def argumentStartsChain (ts : List Tok) (attached : Bool) : Bool :=
  isTag ts 0 [.ident, .string] && chainScan ts attached ts.length 1

end Xsh.Syntax.Grammar
