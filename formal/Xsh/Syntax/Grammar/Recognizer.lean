import Std.Data.HashMap
import Xsh.Syntax.Grammar.Language

/-!
# An executable recognizer, sound for `Derives`

`parse` computes, for an item and a start position, a list of end positions.
It memoizes rule results by rule name, mode and position, and marks a rule as
in progress before it expands it, so a left-recursive call returns no ends
instead of looping. Every call spends one unit of `fuel`, which makes the
recursion structural; a run that exhausts its fuel finds fewer ends.

The recognizer reads the input through `Input`, whose functions are proved
equal to the list operations that `Derives` uses, so an executable instance
can use arrays and a hash table of rules.

`parse_sound` shows that every end it reports is derivable, whatever the
fuel and starting from any sound memo table. The recognizer is not shown to
be complete: an accepted program is a sentence, but a rejected one may still
be a sentence (left recursion or too little fuel). The corpus check in
`formal/scripts/GrammarCorpus.lean` reports both outcomes against the Rust
recognizer's verdicts.
-/

namespace Xsh.Syntax.Grammar

open Std

/-- How the recognizer reads the input, with the facts that tie each reader
to the list the derivation relation reads. -/
structure Input (G : Grammar) (ts : List Tok) where
  tok : Nat → Option Tok
  tail : Nat → List Tok
  rule : String → Option Rule
  length : Nat
  tok_eq : ∀ i, tok i = ts[i]?
  tail_eq : ∀ i, tail i = ts.drop i
  rule_eq : ∀ name, rule name = G.rule? name
  length_eq : length = ts.length

abbrev Memo := HashMap (String × ReadMode × Nat) (List Nat)

/-- Adds the ends in `b` that are not already in `a`. -/
def addEnds (a b : List Nat) : List Nat :=
  b.foldl (fun acc e => if acc.contains e then acc else e :: acc) a

theorem mem_addEnds {a b : List Nat} {e : Nat} : e ∈ addEnds a b → e ∈ a ∨ e ∈ b := by
  induction b generalizing a with
  | nil => intro h; exact .inl h
  | cons x xs ih =>
    intro h
    simp only [addEnds, List.foldl_cons] at h
    rcases ih h with h | h
    · split at h
      · exact .inl h
      · rcases List.mem_cons.mp h with rfl | h
        · exact .inr List.mem_cons_self
        · exact .inl h
    · exact .inr (List.mem_cons_of_mem _ h)

section
variable {G : Grammar} {ops : List BinaryOperator} {ts : List Tok}
variable (G ops) (I : Input G ts)

mutual
def parse : Nat → ReadMode → Item → Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | fuel + 1, g, item, i, memo =>
    match item with
    | .term term =>
      (match I.tok i with
       | some tok => if (term.inMode g.1).matches tok then [i + 1] else []
       | none => [], memo)
    | .nameStatement form => (if nameStatementMatches ops form (I.tail i) then [i] else [], memo)
    | .wordStart => (if argumentStartsChain (I.tail i) true then [] else [i], memo)
    | .notContextScope => (if (contextScopeSuffix ops (I.tail i)).isNone then [i] else [], memo)
    | .not sequences =>
      (if sequences.all (fun s => !beginsWith g.1 s (I.tail i)) then [i] else [], memo)
    | .peek sequences =>
      (if sequences.any (fun s => beginsWith g.1 s (I.tail i)) || i == I.length then [i] else [],
        memo)
    | .rule name =>
      match memo[(name, g, i)]? with
      | some ends => (ends, memo)
      | none =>
        match I.rule name with
        | none => ([], memo)
        | some rule =>
          let r := parse fuel g rule.body i (memo.insert (name, g, i) [])
          (r.1, r.2.insert (name, g, i) r.1)
    | .seq items => parseSeq fuel g items i memo
    | .alt items => parseAlt fuel g items i memo
    | .opt item =>
      let r := parse fuel g item i memo
      (addEnds [i] r.1, r.2)
    | .star item => parseStar fuel g item i memo
    | .plus item =>
      let r := parse fuel g item i memo
      parseStarFrom fuel g item r.1 r.2
    | .list lines minOne item => parse fuel g (listExpansion lines minOne item) i memo
    | .line item =>
      let r := parse fuel g item i memo
      (r.1.filter fun j => ((I.tail i).take (j - i)).all (·.tag != .newline), r.2)
    | .group item => parse fuel (true, g.2) item i memo
    | .runOption item => parse fuel (g.1, true) item i memo
    | .optionBoundary expected =>
      (if runOptionGroupedBoundary g (I.tok i) == expected then [i] else [], memo)

def parseSeq : Nat → ReadMode → List Item → Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | _ + 1, _, [], i, memo => ([i], memo)
  | fuel + 1, g, item :: items, i, memo =>
    let r := parse fuel g item i memo
    parseSeqFrom fuel g items r.1 r.2

def parseSeqFrom : Nat → ReadMode → List Item → List Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | _ + 1, _, _, [], memo => ([], memo)
  | fuel + 1, g, items, k :: ks, memo =>
    let r := parseSeq fuel g items k memo
    let s := parseSeqFrom fuel g items ks r.2
    (addEnds r.1 s.1, s.2)

def parseAlt : Nat → ReadMode → List Item → Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | _ + 1, _, [], _, memo => ([], memo)
  | fuel + 1, g, item :: items, i, memo =>
    let r := parse fuel g item i memo
    let s := parseAlt fuel g items i r.2
    (addEnds r.1 s.1, s.2)

def parseStar : Nat → ReadMode → Item → Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | fuel + 1, g, item, i, memo =>
    let r := parse fuel g item i memo
    let s := parseStarFrom fuel g item (r.1.filter (· > i)) r.2
    (addEnds [i] s.1, s.2)

def parseStarFrom : Nat → ReadMode → Item → List Nat → Memo → List Nat × Memo
  | 0, _, _, _, memo => ([], memo)
  | _ + 1, _, _, [], memo => ([], memo)
  | fuel + 1, g, item, k :: ks, memo =>
    let r := parseStar fuel g item k memo
    let s := parseStarFrom fuel g item ks r.2
    (addEnds r.1 s.1, s.2)
end

end

/-- Every memoized end is derivable from its rule. -/
def MemoSound (G : Grammar) (ops : List BinaryOperator) (ts : List Tok) (memo : Memo) : Prop :=
  ∀ name g i ends, memo[(name, g, i)]? = some ends → ∀ e ∈ ends, Derives G ops ts g (.rule name) i e

section Soundness
variable {G : Grammar} (ops : List BinaryOperator) {ts : List Tok} (I : Input G ts)

theorem memoSound_empty : MemoSound G ops ts (∅ : Memo) := by
  intro name g i ends h
  simp at h

theorem memoSound_insert {memo : Memo} {name g i ends}
    (hm : MemoSound G ops ts memo)
    (he : ∀ e ∈ ends, Derives G ops ts g (.rule name) i e) :
    MemoSound G ops ts (memo.insert (name, g, i) ends) := by
  intro name' g' i' ends' h
  rw [HashMap.getElem?_insert] at h
  split at h
  · rename_i heq
    simp only [beq_iff_eq, Prod.mk.injEq] at heq
    obtain ⟨rfl, rfl, rfl⟩ := heq
    cases h
    exact he
  · exact hm name' g' i' ends' h

/-- The specifications of the mutual recognizer functions at one fuel. -/
structure SoundAt (fuel : Nat) : Prop where
  parse : ∀ g item i memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parse G ops I fuel g item i memo).2 ∧
      ∀ e ∈ (parse G ops I fuel g item i memo).1, Derives G ops ts g item i e
  seq : ∀ g items i memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parseSeq G ops I fuel g items i memo).2 ∧
      ∀ e ∈ (parseSeq G ops I fuel g items i memo).1, Derives G ops ts g (.seq items) i e
  seqFrom : ∀ g items ks memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parseSeqFrom G ops I fuel g items ks memo).2 ∧
      ∀ e ∈ (parseSeqFrom G ops I fuel g items ks memo).1,
        ∃ k ∈ ks, Derives G ops ts g (.seq items) k e
  alt : ∀ g items i memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parseAlt G ops I fuel g items i memo).2 ∧
      ∀ e ∈ (parseAlt G ops I fuel g items i memo).1,
        ∃ item ∈ items, Derives G ops ts g item i e
  star : ∀ g item i memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parseStar G ops I fuel g item i memo).2 ∧
      ∀ e ∈ (parseStar G ops I fuel g item i memo).1, Derives G ops ts g (.star item) i e
  starFrom : ∀ g item ks memo, MemoSound G ops ts memo →
    MemoSound G ops ts (parseStarFrom G ops I fuel g item ks memo).2 ∧
      ∀ e ∈ (parseStarFrom G ops I fuel g item ks memo).1,
        ∃ k ∈ ks, Derives G ops ts g (.star item) k e

theorem soundAt_zero : SoundAt ops I 0 where
  parse := by intro g item i memo hm; simp [parse, hm]
  seq := by intro g items i memo hm; simp [parseSeq, hm]
  seqFrom := by intro g items ks memo hm; simp [parseSeqFrom, hm]
  alt := by intro g items i memo hm; simp [parseAlt, hm]
  star := by intro g item i memo hm; simp [parseStar, hm]
  starFrom := by intro g item ks memo hm; simp [parseStarFrom, hm]

theorem soundAt_succ {fuel : Nat} (ih : SoundAt ops I fuel) : SoundAt ops I (fuel + 1) where
  parse := by
    intro g item i memo hm
    cases item with
    | term term =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i tok htok
        split at he
        · rename_i hmatch
          simp at he
          subst he
          exact .term (by rw [← I.tok_eq]; exact htok) hmatch
        · simp at he
      · simp at he
    | nameStatement form =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i h
        simp at he; subst he
        exact .nameStatement (by rw [← I.tail_eq]; exact h)
      · simp at he
    | wordStart =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · simp at he
      · rename_i h
        simp at he; subst he
        exact .wordStart (by rw [← I.tail_eq]; simpa using h)
    | notContextScope =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i h
        simp at he; subst he
        exact .notContextScope (by rw [← I.tail_eq]; simpa using h)
      · simp at he
    | not sequences =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i h
        simp at he; subst he
        exact .not (by rw [← I.tail_eq]; exact h)
      · simp at he
    | peek sequences =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i h
        simp at he; subst he
        exact .peek (by rw [← I.tail_eq, ← I.length_eq]; exact h)
      · simp at he
    | rule name =>
      simp only [parse]
      split
      · rename_i ends hends
        exact ⟨hm, hm name g i ends hends⟩
      · split
        · exact ⟨hm, by simp⟩
        · rename_i rule hrule
          have hm' := memoSound_insert ops (name := name) (g := g) (i := i) (ends := []) hm (by simp)
          obtain ⟨hs, hd⟩ := ih.parse g rule.body i _ hm'
          have hd' : ∀ e ∈ (parse G ops I fuel g rule.body i
              (memo.insert (name, g, i) [])).1, Derives G ops ts g (.rule name) i e :=
            fun e he => .rule (by rw [← I.rule_eq]; exact hrule) (hd e he)
          exact ⟨memoSound_insert ops hs hd', hd'⟩
    | seq items =>
      simp only [parse]
      exact ih.seq g items i memo hm
    | alt items =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.alt g items i memo hm
      refine ⟨hs, fun e he => ?_⟩
      obtain ⟨item, hmem, hder⟩ := hd e he
      exact .alt hmem hder
    | opt item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
      refine ⟨hs, fun e he => ?_⟩
      rcases mem_addEnds he with h | h
      · simp at h; subst h; exact .optNone
      · exact .optSome (hd e h)
    | star item =>
      simp only [parse]
      exact ih.star g item i memo hm
    | plus item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
      obtain ⟨hs', hd'⟩ := ih.starFrom g item _ _ hs
      refine ⟨hs', fun e he => ?_⟩
      obtain ⟨k, hk, hder⟩ := hd' e he
      exact .plus (hd k hk) hder
    | list lines minOne item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse g (listExpansion lines minOne item) i memo hm
      exact ⟨hs, fun e he => .list (hd e he)⟩
    | line item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
      refine ⟨hs, fun e he => ?_⟩
      rw [List.mem_filter] at he
      obtain ⟨he, hline⟩ := he
      exact .line (hd e he) (by rw [lineSpan, ← I.tail_eq]; exact hline)
    | group item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse (true, g.2) item i memo hm
      exact ⟨hs, fun e he => .group (hd e he)⟩
    | runOption item =>
      simp only [parse]
      obtain ⟨hs, hd⟩ := ih.parse (g.1, true) item i memo hm
      exact ⟨hs, fun e he => .runOption (hd e he)⟩
    | optionBoundary expected =>
      simp only [parse]
      refine ⟨hm, ?_⟩
      intro e he
      split at he
      · rename_i h
        simp at he; subst he
        exact .optionBoundary (by rw [← I.tok_eq]; simpa using h)
      · simp at he
  seq := by
    intro g items i memo hm
    cases items with
    | nil =>
      simp only [parseSeq]
      refine ⟨hm, fun e he => ?_⟩
      simp at he; subst he; exact .seqNil
    | cons item items =>
      simp only [parseSeq]
      obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
      obtain ⟨hs', hd'⟩ := ih.seqFrom g items _ _ hs
      refine ⟨hs', fun e he => ?_⟩
      obtain ⟨k, hk, hder⟩ := hd' e he
      exact .seqCons (hd k hk) hder
  seqFrom := by
    intro g items ks memo hm
    cases ks with
    | nil => simp only [parseSeqFrom]; exact ⟨hm, by simp⟩
    | cons k ks =>
      simp only [parseSeqFrom]
      obtain ⟨hs, hd⟩ := ih.seq g items k memo hm
      obtain ⟨hs', hd'⟩ := ih.seqFrom g items ks _ hs
      refine ⟨hs', fun e he => ?_⟩
      rcases mem_addEnds he with h | h
      · exact ⟨k, List.mem_cons_self, hd e h⟩
      · obtain ⟨k', hk', hder⟩ := hd' e h
        exact ⟨k', List.mem_cons_of_mem _ hk', hder⟩
  alt := by
    intro g items i memo hm
    cases items with
    | nil => simp only [parseAlt]; exact ⟨hm, by simp⟩
    | cons item items =>
      simp only [parseAlt]
      obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
      obtain ⟨hs', hd'⟩ := ih.alt g items i _ hs
      refine ⟨hs', fun e he => ?_⟩
      rcases mem_addEnds he with h | h
      · exact ⟨item, List.mem_cons_self, hd e h⟩
      · obtain ⟨item', hmem, hder⟩ := hd' e h
        exact ⟨item', List.mem_cons_of_mem _ hmem, hder⟩
  star := by
    intro g item i memo hm
    simp only [parseStar]
    obtain ⟨hs, hd⟩ := ih.parse g item i memo hm
    obtain ⟨hs', hd'⟩ := ih.starFrom g item _ _ hs
    refine ⟨hs', fun e he => ?_⟩
    rcases mem_addEnds he with h | h
    · simp at h; subst h; exact .starNil
    · obtain ⟨k, hk, hder⟩ := hd' e h
      rw [List.mem_filter] at hk
      exact .starCons (hd k hk.1) hder
  starFrom := by
    intro g item ks memo hm
    cases ks with
    | nil => simp only [parseStarFrom]; exact ⟨hm, by simp⟩
    | cons k ks =>
      simp only [parseStarFrom]
      obtain ⟨hs, hd⟩ := ih.star g item k memo hm
      obtain ⟨hs', hd'⟩ := ih.starFrom g item ks _ hs
      refine ⟨hs', fun e he => ?_⟩
      rcases mem_addEnds he with h | h
      · exact ⟨k, List.mem_cons_self, hd e h⟩
      · obtain ⟨k', hk', hder⟩ := hd' e h
        exact ⟨k', List.mem_cons_of_mem _ hk', hder⟩

theorem soundAt (fuel : Nat) : SoundAt ops I fuel := by
  induction fuel with
  | zero => exact soundAt_zero ops I
  | succ fuel ih => exact soundAt_succ ops I ih

/-- Every end the recognizer reports is derivable. -/
theorem parse_sound {fuel g item i memo e} (hm : MemoSound G ops ts memo)
    (he : e ∈ (parse G ops I fuel g item i memo).1) : Derives G ops ts g item i e :=
  ((soundAt ops I fuel).parse g item i memo hm).2 e he

/-- Whether the start rule derives the whole input with this fuel. -/
def recognize (fuel : Nat) : Bool :=
  (parse G ops I fuel (false, false) (.rule G.start) 0 ∅).1.contains I.length

/-- An accepted input is a sentence. -/
theorem recognize_sound {fuel} (h : recognize ops I fuel = true) : Sentence G ops ts := by
  unfold recognize at h
  rw [List.contains_iff_mem, I.length_eq] at h
  exact parse_sound ops I (memoSound_empty ops) h

end Soundness

/-! ## An input over arrays -/

/-- `ts.drop i` for every `i ≤ ts.length`, in order. -/
def suffixes : List Tok → List (List Tok)
  | [] => [[]]
  | t :: ts => (t :: ts) :: suffixes ts

theorem suffixes_getElem? : ∀ (ts : List Tok) (i : Nat), i ≤ ts.length →
    (suffixes ts)[i]? = some (ts.drop i)
  | [], 0, _ => rfl
  | [], _ + 1, h => by simp at h
  | _ :: _, 0, _ => rfl
  | _ :: ts, i + 1, h => by
    simp only [suffixes, List.getElem?_cons_succ, List.drop_succ_cons]
    exact suffixes_getElem? ts i (by simpa using h)

theorem suffixes_length : ∀ ts : List Tok, (suffixes ts).length = ts.length + 1
  | [] => rfl
  | _ :: ts => by simp [suffixes, suffixes_length ts]

/-- A rule table that agrees with `Grammar.rule?`: inserting from the back
leaves the first rule of each name. -/
def ruleTable (rules : List Rule) : HashMap String Rule :=
  rules.foldr (fun rule table => table.insert rule.name rule) ∅

theorem ruleTable_getElem? (rules : List Rule) (name : String) :
    (ruleTable rules)[name]? = rules.find? (·.name == name) := by
  induction rules with
  | nil => simp [ruleTable]
  | cons rule rules ih =>
    simp only [ruleTable, List.foldr_cons, List.find?_cons] at ih ⊢
    rw [HashMap.getElem?_insert, ih]
    cases rule.name == name <;> rfl

/-- The input over arrays and a hash table of rules. -/
def Input.ofList (G : Grammar) (ts : List Tok) : Input G ts :=
  let toks := ts.toArray
  let tails := (suffixes ts).toArray
  let table := ruleTable G.rules
  { tok := fun i => toks[i]?
    tail := fun i => (tails[i]?).getD []
    rule := fun name => table[name]?
    length := ts.length
    tok_eq := by intro i; simp [toks]
    tail_eq := by
      intro i
      by_cases h : i ≤ ts.length
      · simp [tails, suffixes_getElem? ts i h]
      · have : (suffixes ts)[i]? = none := by
          apply List.getElem?_eq_none
          have := suffixes_length ts
          omega
        simp [tails, this, List.drop_eq_nil_of_le (by omega : ts.length ≤ i)]
    rule_eq := by intro name; simp [table, ruleTable_getElem?, Grammar.rule?]
    length_eq := rfl }

end Xsh.Syntax.Grammar
