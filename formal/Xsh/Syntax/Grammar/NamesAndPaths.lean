import Xsh.Syntax.Grammar.Literal

namespace Xsh.Syntax.Grammar

/-- The parser decides the position. A shorthand field declares a binding. -/
inductive NamePosition where
  | binding | label | member
  deriving DecidableEq

def NamePosition.accepts : NamePosition → Tok → Bool
  | .binding => (Class.tag .ident).matches
  | .label => Class.label.matches
  | .member => Class.member.matches

theorem keyword_label (k : Keyword) :
    let token : Tok := ⟨.keyword, some k, k.spelling, false, false⟩
    NamePosition.label.accepts token = true ∧
    NamePosition.member.accepts token = true ∧
    NamePosition.binding.accepts token = false := ⟨rfl, rfl, rfl⟩

/-- At an operand, the path spelling to quote. Command words and infix
division never enter this rule. -/
def barePath? (tail : String) : Option String :=
  if ["/", "./", "../"].any (fun p : String => tail.startsWith p) then
    some (String.ofList (tail.toList.takeWhile fun c =>
      !isUnicodeWhitespace c && !"\"'\\(){}[];,?$|&<>#".toList.contains c))
  else none

/-- The byte range and replacement note of `parse.bare-path-literal`.
`before` ends at the parser's operand position. -/
def barePathDiagnostic? (atOperand : Bool) (before tail : String) : Option (Nat × Nat × String) := do
  guard atOperand
  let path ← barePath? tail
  let lhs := (before.splitOn "\n").getLast?.getD ""
  let rhs := ((tail.drop path.length).toString.splitOn "\n").head?.getD ""
  let line := lhs ++ "p\"" ++ path ++ "\"" ++ rhs
  let trimmed := ((line.toList.dropWhile isUnicodeWhitespace).reverse.dropWhile isUnicodeWhitespace).reverse
  return (before.utf8ByteSize, before.utf8ByteSize + path.utf8ByteSize, "write `" ++ String.ofList trimmed ++ "`")

/-- Applied at a checked binding or alias, with the module inventory and scope supplied by resolution. -/
def shadowsStandardModule (name : String) (standard root : Bool) : Bool :=
  if name == "args" then root else name != "error" && standard

/-- The final segment of a resolved user module determines whether an alias is required. -/
def missingModuleAlias (last : String) (hasAlias : Bool) : Bool :=
  !hasAlias && last.contains '-'

def namesAndPathsRustDigest : String := "c0a4159c5c97ac9306855a338927189a680002f2e8d07216cf63155157844220"

end Xsh.Syntax.Grammar
