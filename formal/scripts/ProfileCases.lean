import Xsh.Proofs.Core.Profile

open Xsh.Proofs.Core.Profile

inductive Action where
  | enter (actor site : Nat)
  | tick (actor amount : Nat)
  | blocked (actor amount : Nat)
  | overlap (actor amount : Nat)
  | exit (actor : Nat)
  | merge (wall : Nat)
  | finish (actor : Nat)
  | seedTime (actor amount : Nat)

structure Actor where
  state : State := {}
  known : List Path := []
  sites : Site → PathStats := fun _ => {}

def addKnown (known : List Path) (path : Path) : List Path :=
  if path ∈ known then known else known ++ [path]

def updateSite (sites : Site → PathStats) (site : Site) (f : PathStats → PathStats) : Site → PathStats :=
  fun current => if current = site then f (sites current) else sites current

def pathText (path : Path) : String :=
  String.intercalate "/" (path.reverse.map fun (site, worker) => s!"{site}{if worker then "w" else "s"}")

def actionText : Action → String
  | .enter actor site => s!"enter {actor} {site}"
  | .tick actor amount => s!"tick {actor} {amount}"
  | .blocked actor amount => s!"blocked {actor} {amount}"
  | .overlap actor amount => s!"overlap {actor} {amount}"
  | .exit actor => s!"exit {actor}"
  | .merge wall => s!"merge {wall}"
  | .finish actor => s!"finish {actor}"
  | .seedTime actor amount => s!"seed {actor} {amount}"

def runAction (actors : Actor × Actor) (action : Action) : Actor × Actor :=
  let applyActor (f : Actor → Actor) (actor : Nat) :=
    if actor = 0 then (f actors.1, actors.2) else (actors.1, f actors.2)
  match action with
  | .enter actor site => applyActor (fun current =>
      let state := enter current.state site
      let sites := updateSite current.sites site fun stats => {stats with calls := stats.calls + 1}
      ⟨state, addKnown current.known (parentPath state.stack), sites⟩) actor
  | .tick actor amount => applyActor (fun current => {current with state := tick current.state amount}) actor
  | .blocked actor amount => applyActor (fun current => {current with state := opaqueBlocked current.state amount}) actor
  | .overlap _ _ => actors
  | .exit actor => applyActor (fun current =>
      let sites := match current.state.stack with
        | [] => current.sites
        | frame :: _ =>
          let elapsed := current.state.clock - frame.start
          let active := elapsed - frame.childNs - frame.blockedNs
          updateSite current.sites frame.site fun stats =>
            {stats with
              inclusiveNs := stats.inclusiveNs + elapsed
              exclusiveNs := stats.exclusiveNs + active
              blockedNs := stats.blockedNs + frame.blockedNs + frame.childBlockedNs}
      {current with state := exit current.state, sites := sites}) actor
  | .finish actor => applyActor (fun current => {current with state := finish current.state}) actor
  | .seedTime actor amount => applyActor (fun current =>
      let path := parentPath current.state.stack
      let paths := updatePath current.state.paths path fun stats =>
        {stats with inclusiveNs := amount, exclusiveNs := amount}
      {current with state := {current.state with paths := paths}}) actor
  | .merge _ =>
    let root := parentPath actors.1.state.stack
    let items := actors.2.known.map fun path => (path, actors.2.state.paths path)
    let known := actors.2.known.foldl (fun acc path => addKnown acc (workerPath root path)) actors.1.known
    let sites := fun site => addStats (actors.1.sites site) (actors.2.sites site)
    (⟨mergeWorker actors.1.state actors.2.state.dropped actors.2.state.stack.length items, known, sites⟩, {})

def maxWord : Nat := 18446744073709551615

def scenarios : List (String × List Action) := [
  ("nested-waits", [.enter 0 0, .tick 0 4, .enter 0 1, .tick 0 5, .blocked 0 3,
    .tick 0 2, .exit 0, .tick 0 4, .overlap 0 70, .exit 0]),
  ("worker-reused", [.enter 0 0, .tick 0 2, .enter 0 1, .tick 0 1, .exit 0,
    .enter 1 1, .tick 1 4, .enter 1 2,
    .tick 1 3, .exit 1, .tick 1 2, .exit 1, .merge 9, .enter 1 1, .tick 1 6,
    .exit 1, .merge 6, .tick 0 1, .exit 0]),
  ("unfinished-worker", [.enter 0 0, .enter 1 1, .tick 1 7, .enter 1 2, .tick 1 4,
    .finish 1, .merge 11, .tick 0 2, .exit 0]),
  ("unfinished-parent", [.enter 0 0, .enter 0 1, .tick 0 7, .finish 0]),
  ("saturated-time", [.enter 0 0, .seedTime 0 (maxWord - 2), .tick 0 5, .exit 0]),
  ("saturated-worker", [.enter 0 0, .enter 1 1, .seedTime 1 (maxWord - 2),
    .tick 1 4, .exit 1, .merge 4, .enter 1 1, .tick 1 6, .exit 1, .merge 6, .exit 0])]

def renderScenario (name : String) (actions : List Action) : String := Id.run do
  let actors := actions.foldl runAction ({}, {})
  let mut output := s!"scenario {name}\n"
  for action in actions do output := output ++ actionText action ++ "\n"
  let sites := actors.1.known.foldl (fun acc path => match path with
    | [] => acc
    | (site, _) :: _ => if site ∈ acc then acc else acc ++ [site]) ([] : List Site)
  output := output ++ s!"expect {actors.1.state.dropped} {actors.1.state.stack.length} {actors.1.known.length} {sites.length}\n"
  for path in actors.1.known do
    let stats := actors.1.state.paths path
    output := output ++ s!"path {pathText path} {stats.calls} {min maxWord stats.inclusiveNs} {min maxWord stats.exclusiveNs}\n"
  for site in sites do
    let stats := actors.1.sites site
    output := output ++ s!"site {site} {stats.calls} {min maxWord stats.inclusiveNs} {min maxWord stats.exclusiveNs} {min maxWord stats.blockedNs}\n"
  return output ++ "end\n"

def main : IO Unit := do
  let stdout ← IO.getStdout
  stdout.putStr "profile-transitions-v1\n"
  for (name, actions) in scenarios do stdout.putStr (renderScenario name actions)
