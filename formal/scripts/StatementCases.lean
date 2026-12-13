import Xsh.Proofs.Core.StatementCases

def main : IO Unit := do
  IO.println Xsh.Proofs.Core.StatementCases.rustDigest
  for (c, index) in Xsh.Proofs.Core.StatementCases.cases.zipIdx do
    if index > 0 then IO.println ""
    IO.println s!"{c.label}\t{c.status}\t{c.log}"
    IO.println "var log = 0"
    IO.println c.source
