import Xsh.Effects.JointSolver
import Xsh.Effects.Bounds
import Xsh.Effects.PrimitiveClassification

/-!
Writes the effect solver and effect bound corpus that
`src/sema/check/effect_solver_conformance.rs` replays against the Rust checker.

The graphs are generated from a fixed seed, so the output is deterministic and
committed as `formal/corpora/EffectSolverCases.txt`; CI regenerates it and compares.

* `graph` blocks give a finite effect graph (every scope is empty) and the
  solution of `JointSolver`: the sweep over `visitsByNode` from
  `JointSolver.initial`, repeated until a sweep changes nothing. That fixed point
  is `ModuleOrder.FileProblem.solve`, because every later sweep leaves it
  unchanged. A call to a node with a declared clause is
  `Callee.declared`, as `Bounds.declaredCall` reads it.
* `bounds` rows give `Bounds.scopedCheck` for a caller clause, a path of nested
  `without` lists and a callee with a declared clause.
* `form` rows combine `classifyPrimitive` with the same scoped bound check
  for concrete run, spawn, cd and ordinary wait-until source forms.
-/

open Xsh.Core (EffectExpression EffectBound SymbolicContract)
open Xsh.Syntax (Effect)
open Xsh.Semantics.Effects
open RecursiveSymbolic (Graph Callee Call)
open Solver.DiagnosticChain (Chain)

def effects : List Effect := [.fs, .net, .process, .env, .time, .error, .io]

def effectName : Effect → String
  | .fs => "fs" | .net => "net" | .process => "process" | .env => "env"
  | .time => "time" | .error => "error" | .io => "io"

def effectSet (bits : Nat) : Xsh.Core.EffectSet :=
  Xsh.Core.EffectSet.ofList ((effects.zipIdx).filterMap fun (effect, index) =>
    if bits / (2 ^ index) % 2 == 1 then some effect else none)

def bits (set : Xsh.Core.EffectSet) : Nat :=
  (effects.zipIdx).foldl (fun result (effect, index) =>
    if set.contains effect then result + 2 ^ index else result) 0

/-! A 64-bit linear congruential generator; `draw m` is uniform enough below `m`. -/

abbrev Gen := StateM Nat

def draw (m : Nat) : Gen Nat := do
  let s ← get
  let next := (s * 6364136223846793005 + 1442695040888963407) % 2 ^ 64
  set next
  return (next / 2 ^ 33) % m

/-- A sparse effect set: each effect with probability one in `odds`. -/
def sparse (odds : Nat) : Gen Nat := do
  let mut result := 0
  for index in List.range effects.length do
    if (← draw odds) == 0 then result := result + 2 ^ index
  return result

inductive Target where
  | local (node : Nat)
  | external (effects : Nat) (chain : List String)

structure CallSpec where
  owner : Nat
  target : Target
  capture : Bool

structure NodeSpec where
  name : String
  declared : Option Nat
  direct : Nat
  unknown : Option String

structure GraphSpec where
  nodes : Array NodeSpec
  calls : List CallSpec

def nodeNames : Array String := #["a", "b", "c", "d", "e"]

def pick (names : Array String) : Gen String := do
  return names[← draw names.size]!

def generate : Gen GraphSpec := do
  let n := 1 + (← draw 5)
  let mut nodes := #[]
  for i in List.range n do
    let declared ← if (← draw 4) == 0 then some <$> sparse 3 else pure none
    let direct ← sparse 4
    let unknown ← if (← draw 5) == 0 then some <$> pick #["p", "q", "r"] else pure none
    nodes := nodes.push ⟨nodeNames[i]!, declared, direct, unknown⟩
  let mut calls := []
  for owner in List.range n do
    for _ in List.range (← draw 4) do
      let target ← if (← draw 4) == 0 then do
          let effects ← sparse 4
          let chain ← if (← draw 2) == 0 then pure [] else do
            let mut chain := []
            for _ in List.range (1 + (← draw 3)) do chain := chain ++ [← pick #["m", "n", "o"]]
            pure chain
          pure (Target.external effects chain)
        else Target.local <$> draw n
      calls := calls ++ [⟨owner, target, (← draw 3) == 0⟩]
  return ⟨nodes, calls⟩

def toCall (spec : GraphSpec) (owner : Fin spec.nodes.size) (call : CallSpec) :
    Option (Call (fun _ : Fin spec.nodes.size => 0) owner) :=
  match call.target with
  | .local j =>
    if h : j < spec.nodes.size then
      match spec.nodes[j].declared with
      | some promise => some ⟨.declared (effectSet promise), Fin.elim0, call.capture⟩
      | none => some ⟨.local ⟨j, h⟩, Fin.elim0, call.capture⟩
    else none
  | .external effects chain =>
    let diagnostic := match chain with
      | [] => none
      | first :: rest => some ⟨first, rest⟩
    some ⟨.external 0 ⟨.finite (effectSet effects), diagnostic⟩, Fin.elim0, call.capture⟩

def build (spec : GraphSpec) : Graph spec.nodes.size where
  scope := fun _ => 0
  names := fun i => spec.nodes[i].name
  direct := fun i => .finite (effectSet spec.nodes[i].direct)
  calls := fun owner => (spec.calls.filter (·.owner == owner.val)).filterMap (toCall spec owner)

def seed (spec : GraphSpec) : JointSolver.Diagnostics spec.nodes.size :=
  fun i => spec.nodes[i].unknown.map (⟨·, []⟩)

def chainText : Option Chain → String
  | none => "-"
  | some chain => "/".intercalate chain.names

def encode {g : Graph n} (s : JointSolver.State g) : List String :=
  (List.finRange n).map fun i => s!"{bits (s.known i).direct} {chainText (s.reasons i)}"

def solve (spec : GraphSpec) : List String :=
  let g := build spec
  let visits := RecursiveSymbolic.visitsByNode g (List.finRange _)
  let rec loop : Nat → JointSolver.State g → List String
    | 0, _ => panic! "the joint solver did not settle"
    | fuel + 1, s =>
      let next := JointSolver.sweep g s visits
      if encode next == encode s then encode s else loop fuel next
  loop 1000 (JointSolver.initial g (seed spec))

def optionText (value : Option Nat) : String := (value.map toString).getD "-"

def targetText : Target → String
  | .local j => s!"local {j}"
  | .external effects [] => s!"external {effects} -"
  | .external effects chain => s!"external {effects} {"/".intercalate chain}"

def graphLines (index : Nat) (spec : GraphSpec) : List String :=
  [s!"graph {index} {spec.nodes.size}"] ++
  (spec.nodes.toList.zipIdx.map fun (node, i) =>
    s!"node {i} {node.name} {optionText node.declared} {node.direct} {node.unknown.getD "-"}") ++
  (spec.calls.map fun call =>
    s!"call {call.owner} {targetText call.target} {if call.capture then 1 else 0}") ++
  ((solve spec).zipIdx.map fun (answer, i) => s!"solved {i} {answer}")

/-! Bound cases: every callee clause without `error`, against a few caller
clauses and `without` paths, including paths that name `error`. -/

def callees : List Nat := (List.range 128).filter (fun b => b / 32 % 2 == 0)

def clauses : List (Option Nat) := [none, some 0, some 1, some 64, some 18, some 12, some 31]

def paths : List (List (List Effect)) :=
  [[], [[.fs]], [[.io]], [[.net], [.time]], [[.process, .env]], [[.error]], [[.fs], [.error]],
   [[.time], [.fs, .net]], [[.io, .time]]]

def pathText (path : List (List Effect)) : String :=
  if path.isEmpty then "-" else "/".intercalate (path.map fun group => ",".intercalate (group.map effectName))

def verdict (clause : Option Nat) (path : List (List Effect)) (callee : Nat) : Bool :=
  Bounds.scopedCheck (⟨clause.map (fun b => .finite (effectSet b)), []⟩ : Bounds.Context 0) path
    (EffectBound.known (.finite (effectSet callee)))

def boundsLines : List String := Id.run do
  let mut lines := []
  for clause in clauses do
    for path in paths do
      for callee in callees do
        lines := lines ++ [s!"bounds {optionText clause} {pathText path} {callee} {if verdict clause path callee then "ok" else "reject"}"]
  return lines

/-! Concrete syntax fixtures use otherwise effect-free operands and bodies.
An ordinary wait-until statement propagates failure to its proc. -/

def forms : List (String × PrimitiveOperation) :=
  [("run-status", .run), ("spawn", .spawn), ("cd", .cdScope),
   ("wait-until", .waitUntilStatement)]

def formClauses : List (Option Nat) :=
  [none, some 0, some 4, some 8, some 16, some 32, some 48, some 64,
   some 112, some 12]

def formPaths : List (List (List Effect)) :=
  [[], [[.process]], [[.env]], [[.time]], [[.io]], [[.fs]],
   [[.net], [.env]], [[.env], [.time]]]

def formLines : List String := Id.run do
  let mut lines := []
  for (name, form) in forms do
    let required := bits (Xsh.Core.EffectSet.ofList (classifyPrimitive form))
    for clause in formClauses do
      for path in formPaths do
        lines := lines ++ [s!"form {name} {optionText clause} {pathText path} {if verdict clause path required then "ok" else "reject"}"]
  return lines

def graphCount : Nat := 400

def main : IO Unit := do
  IO.println "effect-solver-v1"
  let (specs, _) := (List.range graphCount).mapM (fun _ => generate) |>.run 20261212
  for (spec, index) in specs.zipIdx do
    for line in graphLines index spec do IO.println line
  for line in boundsLines do IO.println line
  for line in formLines do IO.println line
