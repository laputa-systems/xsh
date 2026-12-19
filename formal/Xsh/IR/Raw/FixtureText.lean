import Xsh.Conformance.Transport.Json

namespace Xsh.IR.Raw

open Xsh.Conformance.Transport

/-- Replace the first occurrence of `needle` in a code list. -/
def replaceCodes (needle replacement : List Nat) : List Nat → List Nat
  | [] => []
  | code :: rest =>
      if needle.isPrefixOf (code :: rest) then replacement ++ (code :: rest).drop needle.length
      else code :: replaceCodes needle replacement rest

def mutate (needle replacement : String) (codes : ExchangeCodes) : ExchangeCodes :=
  replaceCodes (codesOf needle) (codesOf replacement) codes

end Xsh.IR.Raw
