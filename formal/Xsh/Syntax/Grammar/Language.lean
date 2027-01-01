import Xsh.Syntax.Grammar.Lookahead

/-!
# The language of the XSH grammar

`Derives G ops ts grouped item i j` says that `item` derives the tokens of
`ts` from position `i` up to `j`. The zero-width forms read the tokens from
`i` on, so a derivation is relative to the whole input, not only to the
tokens it consumes. `grouped` is set inside a `group`: there, word parts
leave `)` to the group and `groupedEnd` matches it. A rule referenced inside
a group is read in that mode too.

`Sentence G ops ts` says that the start rule derives all of `ts`. The XSH
grammar is `Productions.grammar` with `Productions.binaryOperators`; the
Rust parser checks programs one top-level part at a time
(`earley::top_level_parts`), so a program is in the language when each of
its parts is a sentence.

This relation is the meaning of the notation that `src/syntax/grammar.rs`
writes and that its Earley recognizer implements; it is stated here
independently of that recognizer.
-/

namespace Xsh.Syntax.Grammar

/-- `list(A)` as plain extended BNF: `A ("," A)* ","?`, with line breaks
around each item and comma when `lines` (`earley::list_items`). -/
def listExpansion (lines minOne : Bool) (item : Item) : Item :=
  let newlines := if lines then Item.star (.term ⟨.tag .newline, false⟩) else Item.seq []
  let comma := Item.term ⟨.tag .comma, false⟩
  let body := Item.seq [item, .star (.seq [newlines, comma, newlines, item]),
    .opt (.seq [newlines, comma])]
  let body := if minOne then body else .opt body
  .seq [newlines, body, newlines]

/-- No token from `i` up to `j` is a `NEWLINE`. -/
def lineSpan (ts : List Tok) (i j : Nat) : Bool :=
  ((ts.drop i).take (j - i)).all (·.tag != .newline)

variable (G : Grammar) (ops : List BinaryOperator) (ts : List Tok)

inductive Derives : ReadMode → Item → Nat → Nat → Prop
  | term {g term i tok} : ts[i]? = some tok → (term.inMode g.1).matches tok = true →
      Derives g (.term term) i (i + 1)
  | nameStatement {g form i} : nameStatementMatches ops form (ts.drop i) = true →
      Derives g (.nameStatement form) i i
  | wordStart {g i} : argumentStartsChain (ts.drop i) true = false → Derives g .wordStart i i
  | notContextScope {g i} : contextScopeSuffix ops (ts.drop i) = none →
      Derives g .notContextScope i i
  | rule {g name rule i j} : G.rule? name = some rule → Derives g rule.body i j →
      Derives g (.rule name) i j
  | seqNil {g i} : Derives g (.seq []) i i
  | seqCons {g item items i k j} : Derives g item i k → Derives g (.seq items) k j →
      Derives g (.seq (item :: items)) i j
  | alt {g item items i j} : item ∈ items → Derives g item i j → Derives g (.alt items) i j
  | optNone {g item i} : Derives g (.opt item) i i
  | optSome {g item i j} : Derives g item i j → Derives g (.opt item) i j
  | starNil {g item i} : Derives g (.star item) i i
  | starCons {g item i k j} : Derives g item i k → Derives g (.star item) k j →
      Derives g (.star item) i j
  | plus {g item i k j} : Derives g item i k → Derives g (.star item) k j →
      Derives g (.plus item) i j
  | list {g lines minOne item i j} : Derives g (listExpansion lines minOne item) i j →
      Derives g (.list lines minOne item) i j
  | not {g sequences i} : sequences.all (fun s => !beginsWith g.1 s (ts.drop i)) = true →
      Derives g (.not sequences) i i
  | peek {g sequences i} :
      (sequences.any (fun s => beginsWith g.1 s (ts.drop i)) || i == ts.length) = true →
      Derives g (.peek sequences) i i
  | line {g item i j} : Derives g item i j → lineSpan ts i j = true →
      Derives g (.line item) i j
  | group {g item i j} : Derives (true, g.2) item i j → Derives g (.group item) i j
  | runOption {g item i j} : Derives (g.1, true) item i j → Derives g (.runOption item) i j
  | optionBoundary {g expected i} : runOptionGroupedBoundary g ts[i]? = expected →
      Derives g (.optionBoundary expected) i i

/-- `ts` is a sentence: the start rule derives all of it. -/
def Sentence : Prop := Derives G ops ts (false, false) (.rule G.start) 0 ts.length

end Xsh.Syntax.Grammar
