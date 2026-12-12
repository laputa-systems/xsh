import Xsh.Host.Streams.Pull
import Xsh.Host.Streams.Pipeline
import Xsh.Host.Streams.Extrema
import Xsh.Host.Streams.Callbacks
import Xsh.Host.Streams.ParMap
import Xsh.Host.Streams.WorkList
import Xsh.Host.Streams.Sort
import Xsh.Host.ExitStatus
import scripts.HostTrace.Decode

/-!
Section 13 cases. The model's `kind` says which definition the case checks.

`pull` (13.2, and 13.3 for the terminals): a pipeline of `Int` items over a
`stream` producer, as in

    {"kind": "pull", "source": [1, 2, 3],
     "stages": [{"where": {"mod": [2, 1]}}, {"map": {"mul": 10}}, {"take": 2}],
     "terminal": "collect"}

The case prints `pull N` when the producer yields `N`, `end` when it runs past
its last item, and `close` from its `defer`; a stage callback numbered `i`
prints `sI N`, and the body of a `for` loop prints `sK N` where `K` is the
number of stages. Last it prints `result R`. The printed lines must be what
`Xsh.Host.Streams.evaluate` shows, in order.

`extrema` (13.3): `{"kind": "extrema", "pick": "min", "items": [...], "shows":
[...]}`. Items are `{"int": 1}`, `{"float": "-0.0"}`, `{"str": "a"}`,
`{"bool": true}`, `{"duration": 1500}` (milliseconds), `{"record": {...}}` or
`{"list": [...]}`; `shows` is how the runtime prints each item. The case prints
the selected item, or `none` for an empty input; an `unordered-extrema` failure
ends the run with status 3 and a `runtime.error` trace event of that kind. A case may
give the item `type` instead (`"int"`, `{"record": {...}}`, `{"other": "Union"}`):
a type outside `MinMaxItem` must be a `check.dynamic-boundary` rejection.

`callbacks` (13.4): `{"kind": "callbacks", "mode": "collect-all" or
"short-circuit", "items": [...], "fails": test, "fn": function}`. The callback
prints `call N`, fails with `bad N` when the test holds, and otherwise returns
the function's value. Collect all then prints `ok V` or `err bad N` per item;
short circuit prints `result [...]` or `failed bad N`.

`par-map` (13.5): `{"kind": "par-map", "jobs": n, "items", "fails", "fn"}`,
printing `result [...]` or `failed bad N`. With more than one worker the case
may have at most one failing item, so every schedule decides the same.

`work-list` (13.5): `{"kind": "work-list", "jobs": n, "items": [...],
"countdown": bool}`. The body prints `done R` for each result and, with
countdown, pushes `R - 1` while `R > 0`. With one worker results arrive
oldest first; with more, the case pushes nothing and only the multiset of
results is fixed.

`queue-push` (13.5): a push to a drained queue fails with `stream-push`.

`sort` (13.5): `{"kind": "sort", "keys": [...], "desc": bool}`; the case
sorts records `{k: key, n: index}` by `k` and prints the indices as a list.

`batch` (13.5): `{"kind": "batch", "count": n, "items": [...]}` prints the
batches as a JSON list of lists.

`source` and `value-stage` (13.1): a source type or a value stage; one the
rule rejects must be a check failure with its diagnostic code.
-/

namespace HostTrace.Streams

open Lean Xsh.Host.Streams Xsh.Host.ExitStatus

def decodeTest (json : Json) : Except String (Int → Bool) := do
  match json.getObjVal? "mod", json.getObjVal? "eq", json.getObjVal? "gt", json.getObjVal? "lt" with
  | .ok pair, _, _, _ =>
    let pair ← pair.getArr?
    let some modulus := pair[0]? | throw "mod needs two numbers"
    let some rest := pair[1]? | throw "mod needs two numbers"
    let modulus ← modulus.getInt?
    let rest ← rest.getInt?
    return fun item => item % modulus == rest
  | _, .ok value, _, _ => let value ← value.getInt?; return (· == value)
  | _, _, .ok value, _ => let value ← value.getInt?; return (· > value)
  | _, _, _, .ok value => let value ← value.getInt?; return (· < value)
  | _, _, _, _ => throw s!"unknown test {json.compress}"

def decodeFunction (json : Json) : Except String (Int → Int) := do
  match json.getObjVal? "add", json.getObjVal? "mul" with
  | .ok value, _ => let value ← value.getInt?; return (· + value)
  | _, .ok value => let value ← value.getInt?; return (· * value)
  | _, _ => throw s!"unknown function {json.compress}"

def decodeStage (json : Json) : Except String (Stage Int) := do
  match json.getObjVal? "where", json.getObjVal? "map", json.getObjVal? "take",
      json.getObjVal? "drop", json.getObjVal? "sort" with
  | .ok test, _, _, _, _ => return .lazy (.where (← decodeTest test))
  | _, .ok f, _, _, _ => return .lazy (.map (← decodeFunction f))
  | _, _, .ok n, _, _ => return .lazy (.take (← n.getNat?))
  | _, _, _, .ok n, _ => return .lazy (.drop (← n.getNat?))
  | _, _, _, _, .ok _ => return .materialize (·.mergeSort (· ≤ ·))
  | _, _, _, _, _ => throw s!"unknown stage {json.compress}"

def eventLine : Event Int → String
  | .pull item => s!"pull {item}"
  | .visit stage item => s!"s{stage} {item}"
  | .exhausted => "end"
  | .closed => "close"

def listText (items : List Int) : String :=
  "[" ++ ",".intercalate (items.map toString) ++ "]"

def optionText : Option Int → String
  | some item => toString item
  | none => "none"

/-- The lines a `pull` case must print. -/
def expectedPull (model : Json) : Except String (List String) := do
  let source ← (← model.getObjValAs? (Array Int) "source").toList |> pure
  let stages ← (← model.getObjValAs? (Array Json) "stages").toList.mapM decodeStage
  let terminal ← model.getObjVal? "terminal"
  let lines (events : List (Event Int)) := events.map eventLine
  match terminal.getStr? with
  | .ok "collect" =>
    let (events, result) := evaluate Terminal.collect stages source
    return lines events ++ [s!"result {listText result}"]
  | .ok "count" =>
    let (events, result) := evaluate Terminal.count stages source
    return lines events ++ [s!"result {result}"]
  | .ok "sum" =>
    let (events, result) := evaluate (Terminal.fold (0 : Int) (· + ·)) stages source
    return lines events ++ [s!"result {result}"]
  | .ok "first" =>
    let (events, result) := evaluate Terminal.first stages source
    return lines events ++ [s!"result {optionText result}"]
  | .ok "last" =>
    let (events, result) := evaluate Terminal.last stages source
    return lines events ++ [s!"result {optionText result}"]
  | .ok other => throw s!"unknown terminal {other}"
  | .error _ =>
    match terminal.getObjVal? "any", terminal.getObjVal? "all", terminal.getObjVal? "for-break" with
    | .ok test, _, _ =>
      let (events, result) := evaluate (Terminal.any (← decodeTest test)) stages source
      return lines events ++ [s!"result {result}"]
    | _, .ok test, _ =>
      let (events, result) := evaluate (Terminal.all (← decodeTest test)) stages source
      return lines events ++ [s!"result {result}"]
    | _, _, .ok test =>
      let (events, _) := evaluate (Terminal.forBreak (← decodeTest test)) stages source
      return lines events ++ ["result done"]
    | _, _, _ => throw s!"unknown terminal {terminal.compress}"

def stdoutLines (observation : Xsh.Host.Observation) : Except String (List String) := do
  let some text := String.fromUTF8? (ByteArray.mk observation.stdout.toArray)
    | throw "stdout is not UTF-8"
  return (text.splitOn "\n").filter (!·.isEmpty)

def expectLines (case : Case) (expected : List String) : Except String Unit := do
  let actual ← stdoutLines case.observation
  unless case.observation.exitCode == 0 do
    throw s!"exit status {case.observation.exitCode}, expected 0"
  unless actual == expected do
    throw s!"printed {actual}, but the definitions give {expected}"

/-- The producer runs, as the trace's `stream.enter` and `stream.exit` show,
exactly when the model closes it: once if it started, never otherwise. -/
def expectProducerRuns (case : Case) (expected : List String) : Except String Unit := do
  let runs := if expected.contains "close" then 1 else 0
  let events := case.observation.events
  let enters := events.countP (· matches .streamEnter)
  let exits := events.countP (· matches .streamExit)
  unless enters == runs && exits == runs do
    throw s!"producer entered {enters} and exited {exits} times, expected {runs}"

def checkPull (case : Case) : Except String Unit := do
  let expected ← expectedPull case.model
  expectLines case expected
  expectProducerRuns case expected

/-! ### 13.3 extrema -/

open Xsh.Host.Streams.Extrema in
/-- `"-0.0"`, `"1.5"`, `"nan"`, `"inf"`, `"-inf"`. -/
def decodeFloat (text : String) : Except String FloatValue := do
  match text with
  | "nan" => return .nan
  | "inf" => return .infinity false
  | "-inf" => return .infinity true
  | _ =>
    let negative := text.startsWith "-"
    let digits := if negative then (text.drop 1).toString else text
    match digits.splitOn "." with
    | [whole, fraction] =>
      let some magnitude := (whole ++ fraction).toNat? | throw s!"bad float {text}"
      return .finite negative magnitude fraction.length
    | [whole] =>
      let some magnitude := whole.toNat? | throw s!"bad float {text}"
      return .finite negative magnitude 0
    | _ => throw s!"bad float {text}"

open Xsh.Host.Streams.Extrema in
partial def decodeValue (json : Json) : Except String Value := do
  match json with
  | .obj fields =>
    match fields.toList with
    | [("int", value)] => return .int (← value.getInt?)
    | [("float", value)] => return .float (← decodeFloat (← value.getStr?))
    | [("str", value)] => return .str (← value.getStr?)
    | [("bool", value)] => return .bool (← value.getBool?)
    | [("duration", value)] => return .duration (← value.getInt?)
    | [("record", .obj record)] =>
      let pairs ← record.toList.mapM fun (name, field) => do return (name, ← decodeValue field)
      return .record (pairs.mergeSort (fun a b => a.1 ≤ b.1))
    | [("list", _)] => return .other "List"
    | _ => throw s!"unknown item {json.compress}"
  | _ => throw s!"unknown item {json.compress}"

open Xsh.Host.Streams.Extrema in
partial def decodeTy (json : Json) : Except String Ty := do
  match json with
  | .str "bool" => return .bool
  | .str "int" => return .int
  | .str "uint" => return .uint
  | .str "float" => return .float
  | .str "duration" => return .duration
  | .str "str" => return .str
  | .str "path" => return .path
  | .obj fields =>
    match fields.toList with
    | [("record", .obj record)] =>
      let pairs ← record.toList.mapM fun (name, field) => do return (name, ← decodeTy field)
      return .record (pairs.mergeSort (fun a b => a.1 ≤ b.1))
    | [("other", name)] => return .other (← name.getStr?)
    | _ => throw s!"unknown type {json.compress}"
  | _ => throw s!"unknown type {json.compress}"

def expectStaticExtrema (case : Case) (ty : Json) : Except String Unit := do
  if (← decodeTy ty).minMaxItem then
    unless case.observation.exitCode == 0 do
      throw s!"exit status {case.observation.exitCode}, but MinMaxItem admits the type"
  else
    unless case.observation.exitCode == Ending.rejected.code do
      throw s!"exit status {case.observation.exitCode}, but MinMaxItem rejects the type"
    unless case.observation.diagnostics.contains "check.dynamic-boundary" do
      throw s!"diagnostics {case.observation.diagnostics}, expected check.dynamic-boundary"

def checkExtrema (case : Case) : Except String Unit := do
  if let .ok ty := case.model.getObjVal? "type" then
    return ← expectStaticExtrema case ty
  let pick ← match ← case.model.getObjValAs? String "pick" with
    | "min" => pure Extrema.Pick.min
    | "max" => pure Extrema.Pick.max
    | other => throw s!"unknown pick {other}"
  let items ← (← case.model.getObjValAs? (Array Json) "items").toList.mapM decodeValue
  let shows := (← case.model.getObjValAs? (Array String) "shows").toList
  match Extrema.selectIndex pick items with
  | .error _ =>
    unless case.observation.exitCode == Ending.runtimeFailure.code do
      throw s!"exit status {case.observation.exitCode}, but the items are unordered"
    unless case.observation.events.contains (.runtimeError "unordered-extrema") do
      throw "the trace has no unordered-extrema runtime error"
  | .ok none => expectLines case ["none"]
  | .ok (some position) =>
    let some shown := shows[position]? | throw s!"no shows entry {position}"
    expectLines case [shown]

/-! ### 13.4 and 13.5 callbacks, par-map, work lists, sort, batch -/

def decodeCallback (model : Json) : Except String (Int → Except String Int) := do
  let fails ← decodeTest (← model.getObjVal? "fails")
  let f ← decodeFunction (← model.getObjVal? "fn")
  return fun item => if fails item then .error s!"bad {item}" else .ok (f item)

def resultText : Except String (List Int) → String
  | .ok items => s!"result {listText items}"
  | .error message => s!"failed {message}"

def checkCallbacks (case : Case) : Except String Unit := do
  let items := (← case.model.getObjValAs? (Array Int) "items").toList
  let callback ← decodeCallback case.model
  match ← case.model.getObjValAs? String "mode" with
  | "collect-all" =>
    let (calls, results) := Callbacks.collectAll callback items
    expectLines case (calls.map (s!"call {·}") ++ results.map fun
      | .ok value => s!"ok {value}"
      | .error message => s!"err {message}")
  | "short-circuit" =>
    let (calls, result) := Callbacks.shortCircuit callback items
    expectLines case (calls.map (s!"call {·}") ++ [resultText result])
  | other => throw s!"unknown mode {other}"

def checkParMap (case : Case) : Except String Unit := do
  let items := (← case.model.getObjValAs? (Array Int) "items").toList
  let jobs ← case.model.getObjValAs? Nat "jobs"
  let callback ← decodeCallback case.model
  let outcome (item : Int) : ParMap.Outcome Int String :=
    match callback item with
    | .ok value => .value value
    | .error message => .failure message
  let failing := items.filter fun item => (outcome item).ends
  if jobs > 1 && failing.length > 1 then
    throw "a case with several workers may have at most one failing item"
  -- With at most one failing item every valid run decides alike
  -- (`parMap_eq_map`, `single_failure_reported`), so the one-worker run stands
  -- for every schedule.
  let result := match ParMap.decide (ParMap.sequential outcome items) with
    | .values results => .ok results
    | .failed message => .error message
    | .left => .error "left"
  expectLines case [resultText result]

def checkWorkList (case : Case) : Except String Unit := do
  let items := (← case.model.getObjValAs? (Array Int) "items").toList
  let jobs ← case.model.getObjValAs? Nat "jobs"
  let countdown := (case.model.getObjValAs? Bool "countdown").toOption.getD false
  let body (result : Int) : List Int := if countdown && result > 0 then [result - 1] else []
  let start := WorkList.fill jobs { queue := items, running := [], delivered := [] }
  let final := WorkList.oldestFirst jobs id body 10000 start
  unless final.finished do throw "the model did not finish within its fuel"
  let expected := final.delivered.map (s!"done {·}")
  if jobs == 1 then
    expectLines case expected
  else
    if countdown then throw "a case with several workers pushes nothing"
    -- `finished_delivers_all`: only the multiset of results is fixed.
    let actual ← stdoutLines case.observation
    unless case.observation.exitCode == 0 do
      throw s!"exit status {case.observation.exitCode}, expected 0"
    unless actual.mergeSort (· ≤ ·) == expected.mergeSort (· ≤ ·) do
      throw s!"printed {actual}, which is not a reordering of {expected}"

def checkQueuePush (case : Case) : Except String Unit := do
  let drained : WorkList.Queue Int := (WorkList.Queue.pull { items := [] }).2
  match drained.push 0 with
  | .ok _ => throw "the model accepts the push"
  | .error kind =>
    unless case.observation.exitCode == Ending.runtimeFailure.code do
      throw s!"exit status {case.observation.exitCode}, expected a runtime failure"
    unless case.observation.events.contains (.runtimeError kind) do
      throw s!"the trace has no {kind} runtime error"

def checkSort (case : Case) : Except String Unit := do
  let keys := (← case.model.getObjValAs? (Array Int) "keys").toList
  let desc ← case.model.getObjValAs? Bool "desc"
  let indexed := keys.zipIdx
  let sorted := Sort.sortBy (fun a b : Int => decide (a ≤ b)) Prod.fst desc indexed
  expectLines case [listText (sorted.map fun (_, index) => (index : Int))]

def checkBatch (case : Case) : Except String Unit := do
  let items := (← case.model.getObjValAs? (Array Int) "items").toList
  let count ← case.model.getObjValAs? Nat "count"
  let batches := Sort.batch count items
  expectLines case ["[" ++ ",".intercalate (batches.map listText) ++ "]"]

/-! ### 13.1 sources and value stages -/

open Xsh.Host.Streams.Pipeline in
partial def decodeSource (json : Json) : Except String SourceType := do
  match json with
  | .str "list" => return .collection .list
  | .str "set" => return .collection .set
  | .str "stream" => return .collection .stream
  | .str "other" => return .other
  | _ => return .result (← decodeSource (← json.getObjVal? "result"))

def expectRejection (case : Case) (code : String) : Except String Unit := do
  unless case.observation.exitCode == Ending.rejected.code do
    throw s!"exit status {case.observation.exitCode}, but {code} rejects the case"
  unless case.observation.diagnostics.contains code do
    throw s!"diagnostics {case.observation.diagnostics}, expected {code}"

def checkAccepted (case : Case) : Except String Unit := do
  unless case.observation.exitCode == 0 do
    throw s!"exit status {case.observation.exitCode}, but the rule accepts the case"

open Xsh.Host.Streams.Pipeline in
def check (case : Case) : Except String Unit := do
  match ← case.model.getObjValAs? String "kind" with
  | "pull" => checkPull case
  | "extrema" => checkExtrema case
  | "callbacks" => checkCallbacks case
  | "par-map" => checkParMap case
  | "work-list" => checkWorkList case
  | "queue-push" => checkQueuePush case
  | "sort" => checkSort case
  | "batch" => checkBatch case
  | "source" =>
    match sourceView (← decodeSource (← case.model.getObjVal? "source")) with
    | .ok _ => checkAccepted case
    | .error diagnostic => expectRejection case diagnostic.code
  | "value-stage" =>
    let stage ← match ← case.model.getObjValAs? String "stage" with
      | "method" => pure ValueStage.method
      | "function" => pure ValueStage.function
      | "other" => pure ValueStage.other
      | other => throw s!"unknown value stage {other}"
    match valueStage stage with
    | .ok _ => checkAccepted case
    | .error diagnostic => expectRejection case diagnostic.code
  | other => throw s!"unknown kind {other}"

end HostTrace.Streams
