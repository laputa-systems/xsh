import Xsh.IR.PayloadStore

open Xsh.IR.PayloadStore

/-! Every open of a row and every read of a pooled field over two verified
stores, with and without a proof. An id is named by the stores that hold it:
`both`, `long`, `neither`, or `zero` for the id that counts nothing. -/

def bit (b : Bool) : String := if b then "1" else "0"
def stores : List (String × Store) := [("long", longStore), ("short", shortStore)]
def ids (base : Nat) : List (String × Nat) :=
  [("both", base), ("long", base + 1), ("neither", base + 2)] ++ if base = 0 then [] else [("zero", 0)]

def outcome (render : α → String) : Read α → String
  | .value a => render a
  | .refused => "refused"
  | .undefined => "undefined"

def storeOf (pooled : Nat) : String :=
  if longStore.pools .string |>.contains pooled then "long" else "short"
def paired (payload : Payload) : String :=
  s!"{((payload.store.pools .string).head?.map storeOf).getD "?"}:{bit payload.proved}"

def main : IO Unit := do
  let out ← IO.getStdout
  out.putStr "payload-store-v1\n"
  for (name, column) in [("instruction", RowColumn.instruction), ("pattern", .pattern), ("block", .block)] do
    for (held, store) in stores do
      for proved in [true, false] do
        for (id, raw) in ids column.base do
          let answer := (Execution.mk store proved).openRow column raw
          out.putStr s!"O {name} {held} {bit proved} {id} {outcome paired answer}\n"
  for (name, pool) in [("string", Pool.string), ("location", .location)] do
    for (held, store) in stores do
      for proved in [true, false] do
        for (reader, readerStore) in stores do
          for readerProved in [true, false] do
            for (id, raw) in ids 1 do
              let payload : Payload := ⟨store, proved, [raw], [.pool pool]⟩
              let answer := (Context.forPayload ⟨readerStore, readerProved⟩ payload).read pool raw
              out.putStr s!"R {name} {held} {bit proved} {reader} {bit readerProved} {id} {outcome storeOf answer}\n"
