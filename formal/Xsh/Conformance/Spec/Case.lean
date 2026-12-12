import Xsh.Syntax.Core

/-! The shape of an exported spec case file (`formal/tests/spec/*.xsh`).
`src/syntax/spec_trees.rs` writes one module per case file under `Trees/`;
each holds its name table and its top-level statements. -/

namespace Xsh.Conformance.Spec.Case

open Xsh.Syntax

/-- The name with index `i` in a case file's name table. -/
def n (i : Nat) : RawName := ⟨⟨i % 4294967296, Nat.mod_lt _ (by decide)⟩⟩

/-- A top-level statement of a case file, with its exact source text. -/
structure Entry where
  text : String
  statement : Statement

/-- A case file: its stem, the spelling of each name its trees use (name `i`
is `names[i]!`), and its top-level statements in order. -/
structure CaseFile where
  stem : String
  names : Array String
  entries : List Entry

/-- The spelling of a name in a case file. -/
def CaseFile.spelling (file : CaseFile) (name : RawName) : String :=
  file.names.getD name.word.val ""

end Xsh.Conformance.Spec.Case
