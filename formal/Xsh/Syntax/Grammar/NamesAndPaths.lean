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

/-- A binding or parameter, or a declared type, function, variant or module alias. -/
inductive NameSite where
  | binding | declaration
  deriving DecidableEq

/-- Applied where a name is declared, with the module inventory and scope supplied by resolution.
A binding may take a standard module's name; `readsStandardModule` rejects the reads through it. -/
def shadowsStandardModule (site : NameSite) (name : String) (standard root : Bool) : Bool :=
  if name == "args" then root else site == .declaration && name != "error" && standard

/-- Applied at `name.member` where resolution finds a binding named `name`. `function` says the
standard module `name` defines `member`; every member of `env` is a variable. The rejection
labels the read and the binding. -/
def readsStandardModule (name : String) (function : Bool) : Bool :=
  name != "error" && (name == "env" || function)

/-- The final segment of a resolved user module determines whether an alias is required. -/
def missingModuleAlias (last : String) (hasAlias : Bool) : Bool :=
  !hasAlias && last.contains '-'

def namesAndPathsRustDigest : String := "46b7fb02a415f371c0d3da287ef3b9e92fdc1356b5d8726729f30422940fb69d"

end Xsh.Syntax.Grammar
