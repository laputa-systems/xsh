import Xsh.Proofs.Core.OrdinaryScopes

open Xsh.Proofs.Core.OrdinaryScopes (ErrorObservation observe)

private def checks (indent target : String) (expected : ErrorObservation) : List String :=
  let contextual := expected.rawMessage ++
    String.join (expected.contexts.map fun label => s!" (ctx: {label})")
  let variant := expected.family ++ "." ++ expected.variant
  [ indent ++ "if let Err(failure) = " ++ target ++ " {",
    indent ++ s!"  assert {reprStr contextual} in failure.message",
    indent ++ s!"  assert failure.message.split(\"(ctx:\").len() == {expected.contexts.length + 1}",
    indent ++ "  assert if let " ++ variant ++ " {message} = failure { " ++
      reprStr expected.rawMessage ++ " in message } else { false }",
    indent ++ "} else { assert false, \"expected scope failure\" }" ]

def main : IO Unit := do
  IO.println "# Lean-derived assertions for formal/tests/spec/ordinary_scopes.xsh"
  for (binding, nested) in [("exhausted_scope", false), ("nested_scope", true),
      ("selector_matched", false), ("selector_missed", false)] do
    let some result := observe binding nested
      | throw (IO.userError s!"{binding}: missing scope observation")
    let target := s!"{binding}.outcome"
    if nested then
      IO.println (s!"if let Ok(held) = {target} " ++ "{")
      for check in checks "  " "held" result do IO.println check
      IO.println "} else { assert false, \"expected Result data inside success\" }"
    else
      for check in checks "" target result do IO.println check
