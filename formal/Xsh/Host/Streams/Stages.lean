/-!
Sections 13.2 and 13.3 of the reference: the stream stages, what each one
yields, and how each one pulls its input.

`Name` lists the stages in the order of the Rust `STREAM_STAGES` table
(`src/syntax/grammar.rs`); `Name.spelling` is how each is written. `result`
is the 13.3 table, and `pulls` is the laziness of 13.2: per-item stages handle
each live item before the next pull, folding terminals do too and close the
source at the first error, early stages close it once the answer is known,
and materializing stages read their whole input first. `Pull.lean` gives the
per-item and materializing behavior its meaning, and the corpus checks it.
-/

namespace Xsh.Host.Streams.Stages

inductive Name where
  | «where» | map | parMap | each | batch | sort | sortBy | take | drop | first | last
  | uniqueBy | enumerate | zip | range | «repeat» | tee | sum | min | max | groupBy
  | fold | reduce | flatMap | any | all | shuffle | tablePrint | textLines | bytesChunks
  | jsonLines | jsonStream | count | collect | reduceBy
  deriving DecidableEq, Repr

/-- Every stage, in `STREAM_STAGES` order. -/
def Name.every : List Name :=
  [.where, .map, .parMap, .each, .batch, .sort, .sortBy, .take, .drop, .first, .last,
   .uniqueBy, .enumerate, .zip, .range, .repeat, .tee, .sum, .min, .max, .groupBy,
   .fold, .reduce, .flatMap, .any, .all, .shuffle, .tablePrint, .textLines, .bytesChunks,
   .jsonLines, .jsonStream, .count, .collect, .reduceBy]

def Name.spelling : Name → String
  | .where => "where" | .map => "map" | .parMap => "par-map" | .each => "each"
  | .batch => "batch" | .sort => "sort" | .sortBy => "sort-by" | .take => "take"
  | .drop => "drop" | .first => "first" | .last => "last" | .uniqueBy => "unique-by"
  | .enumerate => "enumerate" | .zip => "zip" | .range => "range" | .repeat => "repeat"
  | .tee => "tee" | .sum => "sum" | .min => "min" | .max => "max" | .groupBy => "group-by"
  | .fold => "fold" | .reduce => "reduce" | .flatMap => "flat-map" | .any => "any"
  | .all => "all" | .shuffle => "shuffle" | .tablePrint => "table.print"
  | .textLines => "text.lines" | .bytesChunks => "bytes.chunks" | .jsonLines => "json.lines"
  | .jsonStream => "json.stream" | .count => "count" | .collect => "collect"
  | .reduceBy => "reduce-by"

/-- What a stage yields (13.3). -/
inductive Result where
  /-- A stream of items, collected as a `List` at the pipeline's end. -/
  | items
  /-- `List[T]`. -/
  | list
  /-- `Int`, or with a key block a `Map[Int]` of counts keyed by the key's text. -/
  | count
  /-- `Int`. -/
  | int
  /-- `Result[T]`: an empty input is `Err`. -/
  | resultOfItem
  | bool
  /-- The accumulator's type. -/
  | accumulator
  /-- A `Map` of reduced values. -/
  | reducedMap
  /-- `List` of `{key, items}` groups, in first-seen key order. -/
  | groups
  | unit
  deriving DecidableEq, Repr

def Name.result : Name → Result
  | .where | .map | .flatMap | .tee | .enumerate | .take | .drop | .uniqueBy | .sort
  | .sortBy | .batch | .zip | .repeat | .range | .parMap => .items
  | .textLines | .bytesChunks | .jsonLines | .jsonStream => .items
  | .collect | .shuffle => .list
  | .count => .count
  | .sum => .int
  | .min | .max | .first | .last => .resultOfItem
  | .any | .all => .bool
  | .fold | .reduce => .accumulator
  | .reduceBy => .reducedMap
  | .groupBy => .groups
  | .each | .tablePrint => .unit

/-- How a stage pulls a live input (13.2). -/
inductive Pulls where
  /-- Handles each item before the next is pulled. -/
  | perItem
  /-- A folding terminal: per item, and closes the source at the first error. -/
  | folds
  /-- Stops pulling once its answer is known, and closes the source. -/
  | stopsEarly
  /-- Reads its whole input before the next stage sees an item. -/
  | materializes
  /-- An adapter: valid only as the first stage; reads its whole buffer first. -/
  | adapter
  deriving DecidableEq, Repr

def Name.pulls : Name → Pulls
  | .where | .map | .flatMap | .tee | .enumerate | .drop => .perItem
  | .take | .first | .any | .all => .stopsEarly
  | .count | .sum | .min | .max | .last | .fold | .reduce | .reduceBy | .each
  | .groupBy | .uniqueBy => .folds
  | .sort | .sortBy | .shuffle | .batch | .zip | .parMap | .tablePrint | .collect
  | .range | .repeat => .materializes
  | .textLines | .bytesChunks | .jsonLines | .jsonStream => .adapter

/-- A terminal: its result is not a stream of items. -/
def Name.terminal (name : Name) : Bool := name.result != .items

/-- Stages that take a statically known function in place of a block (13.4). -/
def Name.takesFunction : Name → Bool
  | .map | .where | .flatMap | .each | .tee | .sortBy | .groupBy | .uniqueBy | .any | .all => true
  | _ => false

/-- Stages that reject `jobs:` (13.5). -/
def Name.rejectsJobs : Name → Bool
  | .each | .groupBy | .count => true
  | _ => false

theorem all_complete (name : Name) : name ∈ Name.every := by
  cases name <;> decide

theorem all_length : Name.every.length = 35 := rfl

theorem spellings_distinct : (Name.every.map Name.spelling).Nodup := by decide

/-- Only `take` and terminals stop pulling early. -/
theorem stops_early_is_take_or_terminal (name : Name) (early : name.pulls = .stopsEarly) :
    name = .take ∨ name.terminal = true := by
  cases name <;> simp_all [Name.pulls, Name.terminal, Name.result]

/-- `min`, `max`, `first` and `last` report an empty input as `Err`. -/
theorem extrema_are_results :
    [Name.min, .max, .first, .last].all (·.result == .resultOfItem) = true := rfl

/-- Adapters yield items: the next stage reads them like any source. -/
theorem adapters_yield_items (name : Name) (adapter : name.pulls = .adapter) :
    name.result = .items := by
  cases name <;> simp_all [Name.pulls, Name.result]

end Xsh.Host.Streams.Stages
