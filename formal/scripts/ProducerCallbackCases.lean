import Xsh.Effects.ProducerCallback

open Xsh.Syntax
open Xsh.Semantics.Effects.ProducerCallback


private structure Site where
  expression : String
  effects : Xsh.Core.EffectSet
  excluded : List Effect := []

private structure Case where
  name : String
  clause : Xsh.Core.EffectSet
  sites : List Site
  source : String

private def time : Xsh.Core.EffectSet := .ofList [.time]
private def raising : Xsh.Core.EffectSet := .ofList [.error]
private def quiet : Xsh.Core.EffectSet := .empty

private def timedDeclarations :=
  "proc stamped(value: Int) [time] -> Int { value + 2 }\n" ++
  "stream finite() { yield stamped(5) }\n"

private def directCases : List Case :=
  [ ⟨"create_then_pull", time,
      [⟨"finite()", time, []⟩, ⟨"items", pullEffects (.known time) false, [.time]⟩],
      timedDeclarations ++
      "proc exercise() [time] -> Int {\n" ++
      "  let items = finite()\n  var total = 0\n" ++
      "  without time {\n    for value in items { total += value }\n  }\n" ++
      "  total\n}\nassert exercise() == 7"⟩,
    ⟨"creation_requires_time", quiet, [⟨"finite()", time, []⟩],
      timedDeclarations ++ "proc exercise() [] -> Int { let _ = finite(); 0 }"⟩,
    ⟨"creation_inside_without", time, [⟨"finite()", time, [.time]⟩],
      timedDeclarations ++ "proc exercise() [time] -> Int {\n" ++
      "  without time {\n    let _ = finite()\n  }\n  0\n}"⟩,
    ⟨"known_infallible_alias", quiet, [⟨"alias", pullEffects (.known quiet) false, []⟩],
      "stream plain() { yield 7 }\nproc exercise() [] -> Int {\n" ++
      "  let items = plain()\n  let alias = items\n  var total = 0\n" ++
      "  for value in alias { total += value }\n  total\n}\nassert exercise() == 7"⟩,
    ⟨"known_raised_value_captured", raising,
      [⟨"included(failed)", raising, []⟩, ⟨"items", pullEffects (.known raising) true, []⟩],
      "stream included(value: Result[Int]) { yield value? }\n" ++
      "proc exercise() [error] -> Int {\n" ++
      "  let failed: Result[Int] = try { assert false, \"stored\"; 7 }\n" ++
      "  let items = included(failed)\n  let captured: Result[Int] = try {\n" ++
      "    for value in items { let _ = value }\n    0\n  }\n" ++
      "  if let Err(failure) = captured {\n" ++
      "    if \"stored\" in failure.message { 7 } else { 0 }\n" ++
      "  } else {\n    0\n  }\n}\nassert exercise() == 7"⟩ ]

private def opaqueCases : List Case :=
  [ ⟨"parameter_pull_requires_error", quiet, [⟨"items", pullEffects .unproven false, []⟩],
      "proc exercise(items: Stream[Int]) [] -> Result[Int] {\n" ++
      "  var total = 0\n  for value in items { total += value }\n  Ok(total)\n}"⟩,
    ⟨"parameter_pull_captured", quiet, [⟨"items", pullEffects .unproven true, []⟩],
      "stream plain() { yield 7 }\nproc exercise(items: Stream[Int]) [] -> Int {\n" ++
      "  let computed: Result[Int] = try {\n    var total = 0\n" ++
      "    for value in items { total += value }\n    total\n  }\n" ++
      "  computed ?? 0\n}\nassert exercise(plain()) == 7"⟩,
    ⟨"parameter_delegation_requires_error", quiet,
      [⟨"items", pullEffects .unproven false, []⟩],
      "stream delegate(items: Stream[Int]) [] -> Stream[Int] { yield @items }"⟩,
    ⟨"delegated_stream_creation_captured", quiet,
      [⟨"delegate(plain())", raising.without raising, []⟩,
       ⟨"items", pullEffects (.known raising) true, []⟩],
      "stream plain() { yield 7 }\nstream delegate(items: Stream[Int]) -> Stream[Int] { yield @items }\n" ++
      "proc exercise() [] -> Int {\n  let computed: Result[Int] = try {\n" ++
      "    let items = delegate(plain())\n    var total = 0\n" ++
      "    for value in items { total += value }\n    total\n  }\n" ++
      "  computed ?? 0\n}\nassert exercise() == 7"⟩ ]

private def forwardingDeclarations :=
  "proc stamped(value: Int) [time] -> Int { value + 2 }\n" ++
  "proc callback(value: Int) -> Int { stamped(value) }\n" ++
  "pure increment(value: Int) -> Int { value + 1 }\n" ++
  "proc invoke(action, value) { action(value) }\n" ++
  "proc relay(action, value) { invoke(action, value)? }\n"

private def callbackCases : List Case :=
  [ ⟨"pure_callback_direct", quiet, [⟨"invoke(increment, 5)", specialize quiet quiet, []⟩],
      forwardingDeclarations ++
      "proc exercise() [] -> Int { let value = invoke(increment, 5); value ?? 0 }\n" ++
      "assert exercise() == 6"⟩,
    ⟨"relay_requires_its_own_error", quiet,
      [⟨"relay(increment, 5)", specialize raising quiet, []⟩],
      forwardingDeclarations ++ "proc exercise() [] -> Int { let _ = relay(increment, 5); 0 }"⟩,
    ⟨"relay_requires_selected_effects", quiet,
      [⟨"relay(callback, 5)", specialize raising time, []⟩],
      forwardingDeclarations ++ "proc exercise() [] -> Int { let _ = relay(callback, 5); 0 }"⟩,
    ⟨"relay_covered", time.union raising,
      [⟨"relay(callback, 5)", specialize raising time, []⟩],
      forwardingDeclarations ++
      "proc exercise() [time, error] -> Int { relay(callback, 5)? }\nassert exercise() == 7"⟩ ]

private def streamCallbackCases : List Case :=
  let declarations :=
    "proc stamped(value: Int) [time] -> Int { value + 2 }\n" ++
    "pure increment(value: Int) -> Int { value + 1 }\n" ++
    "stream forwarded(action, value) { yield action(value) }\n"
  [ ⟨"stream_creation_specializes_callback", quiet,
      [⟨"forwarded(stamped, 5)", specialize quiet time, []⟩],
      declarations ++
      "proc exercise() [] -> Int { let _ = forwarded(stamped, 5); 0 }"⟩,
    ⟨"stream_pull_without_infallible_origin", quiet,
      [⟨"forwarded(increment, 5)", specialize quiet quiet, []⟩,
       ⟨"items", pullEffects .unproven false, []⟩],
      declarations ++
      "proc exercise() [] -> Result[Int] {\n  let items = forwarded(increment, 5)\n" ++
      "  for value in items { let _ = value }\n  Ok(0)\n}"⟩ ]

private def typedDualCallbackCases : List Case :=
  let observed : Xsh.Core.EffectSet := .ofList [.io]
  let declarations :=
    "type Clocked = proc(value: Int) [time] -> Int\n" ++
    "type Announced = proc(value: Int) [io] -> Int\n" ++
    "proc stamped(value: Int) [time] -> Int { value + 2 }\n" ++
    "proc announced(value: Int) [io] -> Int {\n" ++
    "  print f\"seen:{value}\"\n" ++
    "  value * 3\n" ++
    "}\n" ++
    "proc apply_both(first: Clocked, second: Announced, value: Int) -> Int {\n" ++
    "  let intermediate = first(value)\n" ++
    "  second(intermediate)\n" ++
    "}\n"
  let site : Site := ⟨"apply_both(stamped, announced, 5)", specializePair quiet time observed, []⟩
  let exercise := " -> Int { apply_both(stamped, announced, 5) }\nassert exercise() == 21"
  [ ⟨"typed_dual_callbacks_covered", time.union observed, [site],
      declarations ++ "proc exercise() [time, io]" ++ exercise⟩,
    ⟨"typed_dual_callbacks_denies_missing_first", observed, [site],
      declarations ++ "proc exercise() [io]" ++ exercise⟩,
    ⟨"typed_dual_callbacks_denies_missing_second", time, [site],
      declarations ++ "proc exercise() [time]" ++ exercise⟩ ]

private def name : Effect → String
  | .time => "time"
  | .error => "error"
  | .fs => "fs"
  | .net => "net"
  | .process => "process"
  | .env => "env"
  | .io => "io"

private def denied (clause : Xsh.Core.EffectSet) (site : Site) : List String :=
  if permitsAt clause site.excluded site.effects then [] else
    Xsh.Semantics.Effects.allEffects.filterMap fun effect =>
      if site.effects.contains effect && !permitsAt clause site.excluded (.ofList [effect]) then
        some (name effect ++ "@" ++ site.expression)
      else none

private def lazyStreamSource : String :=
  "proc stamped(value: Int) [io] -> Int { print f\"callback:{value}\"; value + 2 }" ++ "\n" ++
  "stream forwarded(action, value) { yield action(value) }" ++ "\n" ++
  "let _ = forwarded(stamped, 99)" ++ "\n" ++
  "let items = forwarded(stamped, 5)" ++ "\n" ++
  "print \"created\"" ++ "\n" ++
  "for value in items { print f\"yield:{value}\" }" ++ "\n" ++
  "print \"done\""

private def importedModule : String :=
  "##! Typed callback helper.\n## Callback failure.\nexport error Failure = Refused(detail: Str)\n## Relays a typed callback, preserving the family's exact error.\nexport proc relay(f: proc(value: Int) [io, error] -> Result[Int, Failure], value: Int) [io, error] -> Result[Int, Failure] {\n  f(value)?\n}"

private def importedCaller : String :=
  "use helper\nproc callback(value: Int) [io, error] -> Result[Int, helper.Failure] {\n  print $value\n  if value == 0 { return Err(helper.Failure.Refused(detail: \"exact\")) }\n  Ok(value + 1)\n}\nproc call(value: Int) [io, error] -> Result[Int, helper.Failure] {\n  helper.relay(callback, value)\n}\nassert call(4) == Ok(5)\nmatch call(0) {\n  Err(helper.Failure.Refused {detail}) => assert detail == \"exact\"\n  else => assert false\n}\nprint \"done\""

private def writeImportedCases : IO Unit := do
  let observed : Xsh.Core.EffectSet := .ofList [.io]
  let site : Site := ⟨"helper.relay(callback, value)", specialize raising observed, []⟩
  for (label, effectClause, allowed) in
      [("imported_nominal_callback", "io, error", observed.union raising),
       ("imported_callback_missing_io", "error", raising),
       ("imported_callback_missing_error", "io", observed)] do
    let violations := denied allowed site
    let verdict := if violations.isEmpty then "-\t4|0|done" else String.intercalate "|" violations
    let source := importedCaller.replace "proc call(value: Int) [io, error]" s!"proc call(value: Int) [{effectClause}]"
    IO.println s!"\n{label}\t{verdict}\n{source}\n# fixture: helper.xsh\n{importedModule}"

def main : IO Unit := do
  IO.println "# case, denied effect@expression"
  for sample in directCases ++ opaqueCases ++ callbackCases ++ streamCallbackCases ++ typedDualCallbackCases do
    let violations := sample.sites.flatMap (denied sample.clause)
    IO.println ""
    IO.println s!"{sample.name}\t{if violations.isEmpty then "-" else String.intercalate "|" violations}"
    IO.println sample.source
  IO.println ""
  IO.println s!"stream_callback_is_deferred_and_exactly_once\t-\t{String.intercalate "|" (singleCallbackTrace true "callback:5" [7])}"
  IO.println lazyStreamSource
  writeImportedCases
