/-!
Which store an unchecked read of indexed IR indexes.

A verified store is read without bounds checks. A payload is the words of one
row; its words name entries of the store that holds the row. The runtime reads
a payload's strings and spans through `DecodeContext::for_payload`, which takes
the store and the permission to skip the checks from the payload. The raw-id
functions `instruction_id`, `pattern` and `block_id` open a row of the
execution's own store and pair the payload with that store and proof.

`Read.undefined` is an unchecked read outside its column. The store has only
the columns those reads index; what `WellFormed` asks of them is the
`PayloadRanges`, `RowIds`, `BlockIds`, `Strings` and `Locations` invariants of
`structure.rs`. An unproved read may refuse for more reasons than the model has
(a row of another owner, a block of another kind).
-/

namespace Xsh.IR.PayloadStore

/-- The columns whose rows hold payloads, one for each raw-id function. -/
inductive RowColumn where
  | instruction | pattern | block
  deriving DecidableEq, Repr

/-- The pools that a payload's string and location words index. -/
inductive Pool where
  | string | location
  deriving DecidableEq, Repr

/-- What the shape of a row's tag declares for one payload word. -/
inductive Role where
  | row (column : RowColumn)
  | pool (pool : Pool)
  | plain
  deriving DecidableEq, Repr

/-- A row: where its payload starts, and the role of each payload word. -/
structure Row where
  start : Nat
  roles : List Role
  deriving DecidableEq, Repr

structure Store where
  words : List Nat
  rows : RowColumn → List Row
  pools : Pool → List Nat

/-- Block ids count from one, and zero names no block. -/
def RowColumn.base : RowColumn → Nat
  | .instruction | .pattern => 0
  | .block => 1

def Store.row? (store : Store) (column : RowColumn) (raw : Nat) : Option Row :=
  if raw < column.base then none else (store.rows column)[raw - column.base]?

/-- String and location ids count from one. -/
def Store.pooled? (store : Store) (pool : Pool) (raw : Nat) : Option Nat :=
  if raw = 0 then none else (store.pools pool)[raw - 1]?

def Store.payload? (store : Store) (row : Row) : Option (List Nat) :=
  if row.start + row.roles.length ≤ store.words.length then
    some ((store.words.drop row.start).take row.roles.length)
  else none

inductive Read (α : Type) where
  | value (result : α)
  | refused
  | undefined
  deriving DecidableEq, Repr

/-- A read with a proof skips its bounds check; a read without one refuses. -/
def Read.of (proved : Bool) : Option α → Read α
  | some result => .value result
  | none => if proved then .undefined else .refused

structure Payload where
  store : Store
  proved : Bool
  words : List Nat
  roles : List Role

structure Execution where
  store : Store
  proved : Bool

/-- The store that a decoder indexes, and whether it skips the checks. -/
structure Context where
  store : Store
  proved : Bool

/-- `instruction_id`, `pattern` and `block_id`. -/
def Execution.openRow (execution : Execution) (column : RowColumn) (raw : Nat) : Read Payload :=
  .of execution.proved do
    let row ← execution.store.row? column raw
    let words ← execution.store.payload? row
    return ⟨execution.store, execution.proved, words, row.roles⟩

/-- `DecodeContext::for_payload`. -/
def Context.forPayload (_ : Execution) (payload : Payload) : Context :=
  ⟨payload.store, payload.proved⟩

/-- The rule that `for_payload` replaced: index the execution's store. -/
def Context.ofExecution (execution : Execution) (_ : Payload) : Context :=
  ⟨execution.store, execution.proved⟩

/-- A string or span field with the id `raw`. -/
def Context.read (context : Context) (pool : Pool) (raw : Nat) : Read Nat :=
  .of context.proved (context.store.pooled? pool raw)

def Store.Holds (store : Store) : Role → Nat → Prop
  | .row column, raw => (store.row? column raw).isSome
  | .pool pool, raw => (store.pooled? pool raw).isSome
  | .plain, _ => True

instance (store : Store) : (role : Role) → (raw : Nat) → Decidable (store.Holds role raw)
  | .row _, _ | .pool _, _ => inferInstanceAs (Decidable (_ = true))
  | .plain, _ => inferInstanceAs (Decidable True)

/-- What verification establishes: every payload lies in the word table, and
every id in it names an entry of the same store. -/
structure Store.WellFormed (store : Store) : Prop where
  ranges : ∀ column, ∀ row ∈ store.rows column, row.start + row.roles.length ≤ store.words.length
  ids : ∀ column, ∀ row ∈ store.rows column, ∀ (index : Nat) role raw,
    row.roles[index]? = some role → store.words[row.start + index]? = some raw → store.Holds role raw

/-- Only an execution of a verified store carries the proof. -/
def Execution.Justified (execution : Execution) : Prop :=
  execution.proved = true → execution.store.WellFormed

/-- `raw` is a word of the payload whose shape declares `role` for it. -/
def Payload.Names (payload : Payload) (role : Role) (raw : Nat) : Prop :=
  ∃ index : Nat, payload.roles[index]? = some role ∧ payload.words[index]? = some raw

theorem Read.of_eq_value {proved : Bool} {result : Option α} {a : α}
    (h : Read.of proved result = .value a) : result = some a := by
  cases result with
  | none => cases proved <;> simp [Read.of] at h
  | some b => simpa [Read.of] using h

theorem Read.of_defined {proved : Bool} {result : Option α}
    (h : proved = true → result.isSome) : Read.of proved result ≠ .undefined := by
  cases result with
  | none => cases proved <;> simp_all [Read.of]
  | some b => simp [Read.of]

theorem Store.row?_mem {store : Store} {column : RowColumn} {raw : Nat} {row : Row}
    (h : store.row? column raw = some row) : row ∈ store.rows column := by
  unfold Store.row? at h
  split at h
  · cases h
  · exact List.mem_of_getElem? h

/-- What a read of a payload answers does not depend on the execution it runs under. -/
theorem read_indexes_the_payload_store (execution : Execution) (payload : Payload) (pool : Pool) (raw : Nat) :
    (Context.forPayload execution payload).read pool raw = .of payload.proved (payload.store.pooled? pool raw) :=
  rfl

theorem openRow_eq_value {execution : Execution} {column : RowColumn} {raw : Nat} {payload : Payload}
    (h : execution.openRow column raw = .value payload) :
    ∃ row, execution.store.row? column raw = some row ∧
      execution.store.payload? row = some payload.words ∧ payload.roles = row.roles ∧
      payload.store = execution.store ∧ payload.proved = execution.proved := by
  have opened := Read.of_eq_value h
  cases hrow : execution.store.row? column raw with
  | none => simp [hrow] at opened
  | some row =>
    cases hwords : execution.store.payload? row with
    | none => simp [hrow, hwords] at opened
    | some words =>
      simp [hrow, hwords] at opened
      subst opened
      exact ⟨row, rfl, hwords, rfl, rfl, rfl⟩

/-- A raw-id function pairs the payload with the store it was opened in, and
the payload's proof is that store's. -/
theorem opened_proof_is_of_a_verified_store {execution : Execution} {column : RowColumn} {raw : Nat}
    {payload : Payload} (justified : execution.Justified)
    (h : execution.openRow column raw = .value payload) :
    payload.store = execution.store ∧ (payload.proved = true → payload.store.WellFormed) := by
  obtain ⟨_, _, _, _, store, proved⟩ := openRow_eq_value h
  exact ⟨store, fun flag => store ▸ justified (proved ▸ flag)⟩

theorem opened_ids_are_held {execution : Execution} {column : RowColumn} {raw : Nat} {payload : Payload}
    (justified : execution.Justified) (h : execution.openRow column raw = .value payload)
    (flag : payload.proved = true) {role : Role} {id : Nat} (names : payload.Names role id) :
    payload.store.Holds role id := by
  have wellFormed := (opened_proof_is_of_a_verified_store justified h).2 flag
  obtain ⟨row, hrow, hwords, hroles, hstore, _⟩ := openRow_eq_value h
  obtain ⟨index, hrole, hword⟩ := names
  rw [← hstore] at hrow hwords
  unfold Store.payload? at hwords
  split at hwords
  · rw [hroles] at hrole
    have bound : index < row.roles.length := (List.getElem?_eq_some_iff.mp hrole).1
    rw [← Option.some.inj hwords, List.getElem?_take_of_lt bound, List.getElem?_drop] at hword
    exact wellFormed.ids column row (Store.row?_mem hrow) index role id hrole hword
  · cases hwords

/-- Under any execution, a string or span field of an opened payload is read
inside the payload's own store. -/
theorem opened_payload_reads_are_defined {execution : Execution} {column : RowColumn} {raw : Nat}
    {payload : Payload} (justified : execution.Justified)
    (h : execution.openRow column raw = .value payload) (reader : Execution) {pool : Pool} {id : Nat}
    (names : payload.Names (.pool pool) id) :
    (Context.forPayload reader payload).read pool id ≠ .undefined :=
  Read.of_defined fun flag => opened_ids_are_held justified h flag names

/-- A raw id that an opened payload names opens in an execution of the
payload's store. The premise `same` is the caller's: a raw id carries no store. -/
theorem named_rows_open_in_their_store {execution : Execution} {column : RowColumn} {raw : Nat}
    {payload : Payload} (justified : execution.Justified)
    (h : execution.openRow column raw = .value payload) (flag : payload.proved = true)
    {reader : Execution} (same : reader.store = payload.store) {inner : RowColumn} {id : Nat}
    (names : payload.Names (.row inner) id) :
    reader.openRow inner id ≠ .undefined := by
  apply Read.of_defined
  intro _
  have held : (payload.store.row? inner id).isSome := opened_ids_are_held justified h flag names
  have wellFormed := (opened_proof_is_of_a_verified_store justified h).2 flag
  obtain ⟨row, hrow⟩ := Option.isSome_iff_exists.mp held
  simp [same, hrow, Store.payload?, wellFormed.ranges inner row (Store.row?_mem hrow)]

/-- A read without a proof is checked. -/
theorem unproved_reads_are_checked (reader execution : Execution) (payload : Payload)
    (unproved : payload.proved = false) (closed : execution.proved = false)
    (column : RowColumn) (pool : Pool) (raw : Nat) :
    (Context.forPayload reader payload).read pool raw ≠ .undefined ∧
      execution.openRow column raw ≠ .undefined :=
  ⟨Read.of_defined (by simp [Context.forPayload, unproved]), Read.of_defined (by simp [closed])⟩

/-! Two verified stores of different sizes. Every id of the short one is an id
of the long one with other contents; the last id of each long column is outside
the short one. A long pool holds 10 and 11 and a short one holds 20. -/

def longStore : Store where
  words := [2, 2, 1, 1, 2]
  rows
    | .instruction => [⟨0, [.pool .string, .pool .location]⟩, ⟨2, [.row .instruction, .row .pattern, .row .block]⟩]
    | .pattern | .block => [⟨0, [.pool .string]⟩, ⟨1, [.pool .location]⟩]
  pools _ := [10, 11]

def shortStore : Store where
  words := [1, 1]
  rows _ := [⟨0, [.pool .string, .pool .location]⟩]
  pools _ := [20]

theorem Store.wellFormed_of_check {store : Store}
    (ranges : ∀ column, ∀ row ∈ store.rows column, row.start + row.roles.length ≤ store.words.length)
    (ids : ∀ column, ∀ row ∈ store.rows column, ∀ entry ∈ row.roles.zip (store.words.drop row.start),
      store.Holds entry.1 entry.2) : store.WellFormed where
  ranges := ranges
  ids column row member index role raw hrole hraw := by
    refine ids column row member (role, raw) (List.mem_of_getElem? (i := index) ?_)
    simp [List.getElem?_zip_eq_some, hrole, hraw]

theorem longStore_wellFormed : longStore.WellFormed := by
  apply Store.wellFormed_of_check <;> intro column <;> cases column <;> decide

theorem shortStore_wellFormed : shortStore.WellFormed := by
  apply Store.wellFormed_of_check <;> intro column <;> cases column <;> decide

/-- Both executions are justified, and the replaced rule reads outside the
short store where `for_payload` answers from the long one. -/
theorem execution_store_rule_is_unsound :
    ∃ (holder reader : Execution) (payload : Payload), holder.Justified ∧ reader.Justified ∧
      holder.openRow .instruction 0 = .value payload ∧ payload.Names (.pool .string) 2 ∧
      (Context.ofExecution reader payload).read .string 2 = .undefined ∧
      (Context.forPayload reader payload).read .string 2 = .value 11 :=
  ⟨⟨longStore, true⟩, ⟨shortStore, true⟩, ⟨longStore, true, [2, 2], [.pool .string, .pool .location]⟩,
    fun _ => longStore_wellFormed, fun _ => shortStore_wellFormed, rfl, ⟨0, rfl, rfl⟩, rfl, rfl⟩

/-- `named_rows_open_in_their_store` needs its premise: a row id of the long
store read in the short one is out of bounds. -/
theorem foreign_raw_id_is_undefined (column : RowColumn) :
    ((Execution.mk longStore true).openRow column (column.base + 1) ≠ .undefined) ∧
      (Execution.mk shortStore true).openRow column (column.base + 1) = .undefined := by
  cases column <;> constructor <;> simp [Execution.openRow, Store.row?, Store.payload?, RowColumn.base, longStore, shortStore, Read.of]

end Xsh.IR.PayloadStore
