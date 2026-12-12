import Xsh.Syntax.Grammar.Lexer
import Xsh.Syntax.Grammar.Literal

/-!
# Documentation blocks

This module defines the documentation comments of a source file and what they
document. A `##!` comment line starts a module documentation line and any
other `##` comment line a declaration documentation line, when only spaces,
tabs and `\r` come before it on its line. `docBlocks` joins consecutive lines
of the same kind into one block. `attachDocs` attaches the blocks: the module
block, the block of each `export` and of each `cli main`, and the blocks that
attach to nothing. `docDiagnostics` gives the diagnostics of a module that
exports something; `docDiagnostics_without_export` proves that a module with
no `export` has none.

These definitions read the comment tokens of `lex` and the source's top-level
statements. The statements come from the parser: until the grammar builds
syntax trees (step 2 of `formal/SPEC-PLAN.md`), a `Statement` gives only the
span and kind of each one.

These definitions are the rule. The Rust parser and checker implement them by
hand (`doc_comments_for_statements` and the functions after it in
`src/syntax/arena.rs`, `module_doc_for` there, and `check_public_docs` in
`src/sema/check.rs`). Two checks keep the two in step:

- The lexer corpus (`formal/scripts/LexerCorpus.lean`) records, for every
  corpus source that the lexer does not refuse, the parser's top-level
  statements, the attachment that Rust computes and the diagnostics of
  `check_public_module_docs_for`, and fails when `attachDocs` or
  `docDiagnostics` gives something else.
- `docBlocksRustDigest` records the BLAKE3 digest of that Rust text. The Cargo
  test `lean_doc_blocks_name_the_current_rust_doc_blocks` fails when the text
  changes, so CI, which has no Lean, makes a change to the Rust revisit this
  module and rerun the corpus.
-/

namespace Xsh.Syntax.Grammar

/-- The BLAKE3 digest of the Rust text that implements this module. -/
def docBlocksRustDigest : String :=
  "a44716b40e5d503645bdb6af558efea286e8031ae85207d39c92083ee656a745"

/-! ## Blocks -/

/-- A run of documentation lines: from the start of its first line to just
after the `\n` that ends its last line, or to the end of the source. -/
structure DocBlock where
  /-- The lines start with `##!`. -/
  module : Bool
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- The offset just after the last `\n` before `i`, or 0. -/
def lineStartBefore (s : Source) : Nat → Nat
  | 0 => 0
  | i + 1 => if isByte s i '\n' then i + 1 else lineStartBefore s i

/-- The offset just after the first `\n` at or after `i`, or the end of the
source. -/
def lineEndAfter (s : Source) (i : Nat) : Nat :=
  if h : i < s.size then
    if s[i] == 10 then i + 1 else lineEndAfter s (i + 1)
  else s.size
termination_by s.size - i

/-- The bytes `[start, stop)` are all spaces, tabs or `\r`. -/
def isIndentation (s : Source) (start stop : Nat) : Bool :=
  (s.extract start stop).toList.all fun b => b == byte ' ' || b == byte '\t' || b == 13

private def hasPrefix (s : Source) (i : Nat) (text : String) : Bool :=
  (List.range text.utf8ByteSize).all fun k => at? s (i + k) == text.toUTF8[k]?

/-- The documentation line that a comment token starts, if it is one: a
comment that begins with `##` and has only indentation before it on its line
(`doc_comment_blocks`). Lines here end only at `\n`: a comment ends at a lone
`\r`, but its documentation line goes on to the next `\n`. -/
def docLine (s : Source) (token : RawToken) : Option DocBlock :=
  if token.tag != .comment then none
  else
    let lineStart := lineStartBefore s token.start
    if !isIndentation s lineStart token.start || !hasPrefix s token.start "##" then none
    else some { module := hasPrefix s token.start "##!", start := lineStart,
                stop := lineEndAfter s token.stop }

/-- The documentation blocks of a source, from its tokens: each documentation
line joins the block before it when that block is of the same kind and ends
where the line starts. -/
def docBlocks (s : Source) (tokens : Array RawToken) : List DocBlock :=
  (tokens.toList.filterMap (docLine s)).foldl (fun blocks line =>
    match blocks.getLast? with
    | some last =>
      if last.module == line.module && last.stop == line.start then
        blocks.dropLast ++ [{ last with stop := line.stop }]
      else blocks ++ [line]
    | none => [line]) []

/-! ## Attachment -/

/-- The kind of a top-level statement, as far as documentation is concerned. -/
inductive StatementKind where
  | exportDecl
  | cliMain
  | other
  deriving DecidableEq, Repr, Inhabited

/-- A top-level statement of the source, with its byte span. -/
structure Statement where
  kind : StatementKind
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- The module block: the first `##!` block that starts and ends before the
first statement, when nothing but whitespace comes before it
(`module_doc_comment`). A `##!` block after any other text, a `#!` line
included, is not the module block. -/
def moduleDoc (s : Source) (statements : List Statement) (blocks : List DocBlock) :
    Option DocBlock := do
  let first ← statements.head?
  let block ← blocks.find? fun b => b.module && b.start < first.start && b.stop ≤ first.start
  let before := ((String.fromUTF8? (s.extract 0 block.start)).map (·.toList)).getD []
  if before.all isUnicodeWhitespace then some block else none

/-- The bytes between a `##` block and a declaration let the block attach:
`#` comment lines that do not start with `##`, each after optional spaces and
tabs, then only the declaration's indentation of spaces, tabs and `\r`. A
blank line separates them (`doc_gap_attaches`). -/
def docGapAttaches (s : Source) (start stop : Nat) : Bool :=
  let lines := (s.extract start stop).toList.splitOn 10
  let comment (line : List UInt8) : Bool :=
    let text := line.dropWhile fun b => b == byte ' ' || b == byte '\t'
    text.head? == some (byte '#') && text[1]? != some (byte '#')
  match lines.getLast? with
  | none => true
  | some indentation =>
    indentation.all (fun b => b == byte ' ' || b == byte '\t' || b == 13) &&
      lines.dropLast.all comment

/-- `stop`, moved back over the `\r` and `\n` bytes before it. -/
def trimLineBreaks (s : Source) : Nat → Nat
  | 0 => 0
  | i + 1 => if isByte s i '\r' || isByte s i '\n' then trimLineBreaks s i else i + 1

/-- The documentation of a declaration that starts at `start`: the last `##`
block that ends at or before it with a gap that attaches, as the span from
its start to the end of its text (`attached_export_doc_comment`). -/
def declarationDoc (s : Source) (start : Nat) (blocks : List DocBlock) : Option (Nat × Nat) :=
  (blocks.reverse.find? fun b => !b.module && b.stop ≤ start && docGapAttaches s b.stop start).map
    fun b => (b.start, trimLineBreaks s b.stop)

/-- The documentation that the blocks of a source give its statements
(`ArenaDocComments`). Statements are named by their index in the list. -/
structure DocAttachment where
  module : Option DocBlock
  /-- Each documented `export`, with its documentation span. -/
  exports : List (Nat × Nat × Nat)
  /-- Each documented `cli main`, with its documentation span. -/
  cliEntries : List (Nat × Nat × Nat)
  /-- The blocks that document nothing. -/
  orphaned : List DocBlock
  /-- The `##!` blocks other than the module block, when there is one. -/
  duplicateModules : List DocBlock
  deriving DecidableEq, Repr, Inhabited

private def documented (s : Source) (statements : List Statement) (blocks : List DocBlock)
    (kind : StatementKind) : List (Nat × Nat × Nat) :=
  (statements.zipIdx.filter fun (statement, _) => statement.kind == kind).filterMap
    fun (statement, index) =>
      (declarationDoc s statement.start blocks).map fun (start, stop) => (index, start, stop)

/-- Attaches the documentation blocks of a source to its statements
(`doc_comments_for_statements`): a block is attached when it is the module
block or documents an `export` or `cli main`, and an orphan otherwise. -/
def attachDocs (s : Source) (tokens : Array RawToken) (statements : List Statement) :
    DocAttachment :=
  let blocks := docBlocks s tokens
  let module := moduleDoc s statements blocks
  let exports := documented s statements blocks .exportDecl
  let cliEntries := documented s statements blocks .cliMain
  let attached := module.toList.map (·.start) ++ exports.map (·.2.1) ++ cliEntries.map (·.2.1)
  { module, exports, cliEntries
    orphaned := blocks.filter fun b => !attached.contains b.start
    duplicateModules := blocks.filter fun b => b.module && module.isSome && some b != module }

/-! ## Diagnostics -/

/-- A diagnostic code of documentation. -/
inductive DocCode where
  | missingModuleDoc
  | duplicateModuleDoc
  | orphanDocComment
  | missingPublicDoc
  deriving DecidableEq, Repr, Inhabited

/-- The code as diagnostics print it. -/
def DocCode.name : DocCode → String
  | .missingModuleDoc => "check.missing-module-doc"
  | .duplicateModuleDoc => "check.duplicate-module-doc"
  | .orphanDocComment => "check.orphan-doc-comment"
  | .missingPublicDoc => "check.missing-public-doc"

/-- A diagnostic with the byte span of its label. -/
structure DocDiagnostic where
  code : DocCode
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr, Inhabited

/-- The documentation diagnostics of a module (`check_public_docs`). A module
with no `export` has none. Otherwise: its first `export` when it has no
module block; each second `##!` block; each block that documents nothing; and
each `export` without its `##` block. -/
def docDiagnostics (s : Source) (tokens : Array RawToken) (statements : List Statement) :
    List DocDiagnostic :=
  let docs := attachDocs s tokens statements
  let exports := statements.zipIdx.filter fun (statement, _) => statement.kind == .exportDecl
  match exports.head? with
  | none => []
  | some (first, _) =>
    let span (code : DocCode) (start stop : Nat) : DocDiagnostic := { code, start, stop }
    (if docs.module.isNone then [span .missingModuleDoc first.start first.stop] else []) ++
      docs.duplicateModules.map (fun b => span .duplicateModuleDoc b.start b.stop) ++
      docs.orphaned.map (fun b => span .orphanDocComment b.start b.stop) ++
      (exports.filter fun (_, index) => !docs.exports.any (·.1 == index)).map
        fun (statement, _) => span .missingPublicDoc statement.start statement.stop

/-! ## Facts -/

/-- Documentation is checked only in a module that exports something: without
an `export`, no block is an error. -/
theorem docDiagnostics_without_export (s : Source) (tokens : Array RawToken)
    (statements : List Statement) (h : ∀ statement ∈ statements, statement.kind ≠ .exportDecl) :
    docDiagnostics s tokens statements = [] := by
  have : (statements.zipIdx.filter fun (statement, _) => statement.kind == .exportDecl) = [] := by
    rw [List.filter_eq_nil_iff]
    rintro ⟨statement, index⟩ hp
    have hmem := List.mem_zipIdx hp
    have := h statement (hmem.2.2 ▸ List.getElem_mem _)
    simpa using this
  simp only [docDiagnostics, this, List.head?_nil]

end Xsh.Syntax.Grammar
